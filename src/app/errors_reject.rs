//! `omaddons errors reject <FINGERPRINT> --tx <TX> [--clear]`: "this change is not to
//! blame for this error" (regression guard, design 7.3.5, RG-80). It is not a dismissal:
//! the error stays listed and new, and its link's evidence is still shown, but the link
//! is `rejected`, so it offers no way back, and `status`, `history -v` and the widget no
//! longer name the change for it. Every other link is as it was.
//!
//! The decision is the user's, so it is kept beside their dismissals in the state
//! directory (`errors::ack`), by the error's fingerprint and the change's transaction:
//! it holds across sessions and a wiped cache, and `--clear` takes it back. Nothing
//! installed changes and no history line is written: `errors` says when it was made.

use std::collections::BTreeSet;
use std::io::Write;

use schemars::JsonSchema;
use serde::Serialize;

use super::errors::TargetRef;
use super::world::World;
use crate::cli::Context;
use crate::engine::fence;
use crate::engine::journal::{no_saved_variables, recover_under};
use crate::error::{Error, ErrorCode, Result, Suggestion, Warning};
use crate::errors::ack::{self, ErrorsAck, Rejection};
use crate::errors::ledger::{self, Cluster, ErrorsLedger};
use crate::errors::suspect::JudgmentState;
use crate::fsx::{GlobalLock, WriteSession, Writer, ensure_dir_all};
use crate::model::TxId;
use crate::output::{Outcome, Style};

/// `errors reject`'s long help.
pub const REJECT_HELP: &str = "\
Examples:
  omaddons errors reject e:3f9c… --tx 01J…             that change is not to blame
  omaddons errors reject e:3f9c… --tx 01J… --clear     it may be, after all

omaddons errors --json names both: an error's fingerprint, and its after_change.tx.
The error stays listed and stays new: errors dismiss is what marks errors as seen. A
rejection holds for later sessions too, and changes nothing installed.";

/// `errors reject`'s own flags (it takes `-t` and `--dry-run`).
#[derive(Debug, Clone, Default, clap::Args)]
pub struct ErrorsRejectArgs {
    /// The error, by its fingerprint
    #[arg(value_name = "FINGERPRINT")]
    pub fingerprint: String,
    /// The change that is not to blame for it, by its transaction id
    #[arg(long, value_name = "TX")]
    pub tx: String,
    /// Take the rejection back, so the link counts again
    #[arg(long)]
    pub clear: bool,
}

/// `errors reject`'s data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RejectData {
    pub dry_run: bool,
    pub fingerprint: String,
    pub tx: TxId,
    /// The clients that have this link, or had it rejected.
    pub targets: Vec<RejectTarget>,
}

/// What became of the link on one client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RejectTarget {
    pub target: TargetRef,
    pub status: RejectStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RejectStatus {
    /// The link no longer counts (or, with `--dry-run`, would not).
    Rejected,
    /// `--clear`: it counts again (or would).
    Cleared,
    /// It was as asked already.
    Unchanged,
}

/// `errors reject`'s outcome.
#[derive(Debug)]
pub struct RejectOutcome {
    data: RejectData,
    warnings: Vec<Warning>,
}

impl Outcome for RejectOutcome {
    type Data = RejectData;

    fn command(&self) -> &'static str {
        "errors reject"
    }

    fn data(&self) -> &RejectData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn render_human(&self, w: &mut dyn Write, _style: &Style) -> std::io::Result<()> {
        let RejectData {
            dry_run,
            fingerprint,
            tx,
            targets,
        } = &self.data;
        for t in targets {
            let id = &t.target.id;
            match (t.status, dry_run) {
                (RejectStatus::Rejected, false) => {
                    writeln!(w, "{id}: {tx} is no longer linked to this error")?;
                }
                (RejectStatus::Rejected, true) => {
                    writeln!(w, "{id}: {tx} would no longer be linked to this error")?;
                }
                (RejectStatus::Cleared, false) => {
                    writeln!(w, "{id}: {tx} is linked to this error again")?;
                }
                (RejectStatus::Cleared, true) => {
                    writeln!(w, "{id}: {tx} would be linked to this error again")?;
                }
                (RejectStatus::Unchanged, _) => writeln!(w, "{id}: nothing to change")?,
            }
        }
        let rejected = targets.iter().any(|t| t.status == RejectStatus::Rejected);
        if rejected && !dry_run {
            writeln!(
                w,
                "take it back: omaddons errors reject {fingerprint} --tx {tx} --clear"
            )?;
        }
        Ok(())
    }
}

/// The error and the change of one link.
#[derive(Debug, Clone, Copy)]
struct Link<'a> {
    fingerprint: &'a str,
    tx: TxId,
}

impl Link<'_> {
    /// Whether `cluster`'s errors include this one, and were judged to follow this change.
    fn is_of(&self, cluster: &Cluster) -> bool {
        let suspect = cluster
            .judgment
            .as_ref()
            .filter(|v| v.state == JudgmentState::Complete)
            .and_then(|v| v.suspect.as_ref());
        suspect.is_some_and(|s| s.tx == self.tx)
            && cluster.fingerprints.iter().any(|f| f == self.fingerprint)
    }
}

/// Runs `errors reject`.
pub fn run(ctx: &Context, args: &ErrorsRejectArgs) -> Result<RejectOutcome> {
    let tx = args.tx.parse::<TxId>().map_err(|_| {
        Error::new(
            ErrorCode::Usage,
            format!(
                "--tx {} is not a transaction id: give its full id, as errors and history show it",
                args.tx
            ),
            Suggestion::command(["omaddons", "history"]),
        )
    })?;
    let link = Link {
        fingerprint: &args.fingerprint,
        tx,
    };
    let now = crate::clock::now();
    let world = World::load(ctx)?;
    // Each selected client, and what its errors are filed under.
    let clients: Vec<(TargetRef, String)> = world
        .select_many(ctx)?
        .into_iter()
        .map(|d| {
            let t = &d.target;
            let filed_as = t.key.map_or_else(|| t.id.clone(), |k| k.to_string());
            let target = TargetRef {
                id: t.id.clone(),
                key: t.key,
            };
            (target, filed_as)
        })
        .collect();
    // One writer at a time, and what is on disk once this is it.
    let _guard = if ctx.dry_run {
        None
    } else {
        let guard = GlobalLock::acquire(&world.paths, "errors reject")?;
        ctx.notes.warn_all(&recover_under(
            &guard,
            &world.paths,
            &no_saved_variables,
            ctx.command,
            ctx.actor,
        ));
        Some(guard)
    };
    // Dismissals that do not read are never overwritten: refused before anything else.
    let (mut acks, loaded_as) = ack::load_for_write(&world.paths)?;
    let known = ledger::load(&world.paths);
    let targets: Vec<RejectTarget> = clients
        .into_iter()
        .filter_map(|(target, filed_as)| {
            let decided = if args.clear {
                clear(&mut acks, known.as_ref(), &filed_as, link)
            } else {
                reject(&mut acks, known.as_ref(), &filed_as, link, now)
            };
            decided.map(|status| RejectTarget { target, status })
        })
        .collect();
    if targets.is_empty() {
        return Err(Error::new(
            ErrorCode::NotFound,
            format!(
                "no error {:?} here is linked to the change {tx}",
                args.fingerprint
            ),
            Suggestion::command(["omaddons", "errors"]),
        ));
    }
    let changed = targets.iter().any(|t| t.status != RejectStatus::Unchanged);
    if changed && !ctx.dry_run {
        let scopes = fence::table(&world.paths, &[], None)?;
        let mut session = WriteSession::untracked(Writer::Mutating, &scopes, "errors-ack");
        ensure_dir_all(&mut session, world.paths.state_dir())?;
        ack::save(&mut session, &world.paths, &acks, loaded_as.as_ref())?;
        crate::state::doorbell::ring(&world.paths, "errors reject", ctx.actor);
    }
    Ok(RejectOutcome {
        data: RejectData {
            dry_run: ctx.dry_run,
            fingerprint: args.fingerprint.clone(),
            tx,
            targets,
        },
        warnings: world.warnings.clone(),
    })
}

/// The clusters of the client filed as `filed_as` that have `link`.
fn clusters<'a>(
    known: Option<&'a ErrorsLedger>,
    filed_as: &str,
    link: Link<'_>,
) -> Vec<&'a Cluster> {
    known
        .and_then(|l| l.targets.get(filed_as))
        .into_iter()
        .flat_map(|t| t.clusters.values())
        .filter(|c| link.is_of(c))
        .collect()
}

/// Rejects `link` on the client filed as `filed_as`; `None` when it has no such link. One
/// rejected already, through any error that began together with this one, stays as it is.
fn reject(
    acks: &mut ErrorsAck,
    known: Option<&ErrorsLedger>,
    filed_as: &str,
    link: Link<'_>,
    now: jiff::Timestamp,
) -> Option<RejectStatus> {
    let clusters = clusters(known, filed_as, link);
    if clusters.is_empty() {
        return None;
    }
    let held = acks.targets.get(filed_as);
    let open = clusters
        .iter()
        .any(|c| held.is_none_or(|a| a.rejection(&c.fingerprints, link.tx).is_none()));
    if !open {
        return Some(RejectStatus::Unchanged);
    }
    acks.targets
        .entry(filed_as.to_owned())
        .or_default()
        .rejections
        .push(Rejection {
            fingerprint: link.fingerprint.to_owned(),
            tx: link.tx,
            at: now,
        });
    Some(RejectStatus::Rejected)
}

/// Takes back the rejection of `link` on the client filed as `filed_as`, whichever of the
/// errors that began together it was made through; `None` when it has neither the link
/// nor a rejection of it. Without the ledger, the rejection itself is enough.
fn clear(
    acks: &mut ErrorsAck,
    known: Option<&ErrorsLedger>,
    filed_as: &str,
    link: Link<'_>,
) -> Option<RejectStatus> {
    let clusters = clusters(known, filed_as, link);
    let mut members: BTreeSet<&str> = clusters
        .iter()
        .flat_map(|c| c.fingerprints.iter().map(String::as_str))
        .collect();
    members.insert(link.fingerprint);
    let mut cleared = false;
    if let Some(held) = acks.targets.get_mut(filed_as) {
        let before = held.rejections.len();
        held.rejections
            .retain(|r| r.tx != link.tx || !members.contains(r.fingerprint.as_str()));
        cleared = held.rejections.len() != before;
    }
    if cleared {
        Some(RejectStatus::Cleared)
    } else if clusters.is_empty() {
        None
    } else {
        Some(RejectStatus::Unchanged)
    }
}
