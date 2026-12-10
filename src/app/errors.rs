//! `omaddons errors [-t T] [--since D] [--addon A] [--limit N] [--received]
//! [--raw-details] [--check]`: which addon most likely throws Lua errors, how often,
//! since when, and whether an update may fix it, from BugGrabber's SavedVariables on
//! every client. A Look command: it reads, and writes only the derived errors memo in
//! the cache (M3-D20).
//!
//! Per client, one observation is built first from every entry. The memo, the counts and
//! `--check` derive from it; only then do `--since`, `--addon` and `--limit` shape the
//! view, so a filtered read never makes the bar think an addon is clean (M3-D19,
//! M3-D22). Default and `-v` output hold only code-derived text; free text needs
//! `--raw-details` (M3-D21).

use std::io::Write;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use schemars::JsonSchema;
use serde::Serialize;

use super::errors_ledger::{self, ClientLedger, FullClient, Installed};
use super::errors_remedy::Remedies;
use super::history::{local_time, parse_since};
use super::list::Latest;
use super::precondition::{DismissPart, check, of_dismiss, preview_argv};
use super::remembered::Remembered;
use super::world::World;
use crate::cli::Context;
use crate::contract::actions::Action;
use crate::discover::running::detect_running;
use crate::engine::fence;
use crate::engine::journal::{no_saved_variables, recover_under};
use crate::error::{CommandHint, Error, ErrorCode, Result, Suggestion, Warning};
use crate::errors::ack::{self, Ack, ErrorsAck, db_key};
use crate::errors::attribute::{Attributed, Confidence, Method};
use crate::errors::buggrabber::{DbShape, EntryType, Origin, TimeEvidence, TimeMeaning, Tri};
use crate::errors::locate::{Capture, Coverage};
use crate::errors::memo::{self, ErrorsMemo, target_memo};
use crate::errors::observe::{
    AddonErrors, Observation, Observe, Observed, ReadState, SourceKind, group, read_target,
    shown_time,
};
use crate::errors::sanitize::{
    MessageKind, family_key, raw_details, strict_frames, strict_message_on,
};
use crate::errors::suspect::{Evidence, JudgmentGap, Relation, Unknown, grade};
use crate::fsx::{FileStamp, GlobalLock, WriteSession, Writer, ensure_dir_all};
use crate::inventory::{Depth, Inventory, inventory_shared};
use crate::limits::{ERRORS_MAX_TOTAL_BYTES, ERRORS_SHOWN_PER_ADDON};
use crate::model::{Actor, ReleaseKey, RunId, Target, TargetKey, TransitionChange, TxId, TxKind};
use crate::output::{Outcome, Style, trace};
use crate::privacy::WtfPathRedactor;
use crate::resolve::catalog::Catalog;
use crate::resolve::updates::{AutoClock, StatusKind};
use crate::state::history::{self, Dismissed, SettingEntry};
use crate::state::paths::ClientPaths;
use crate::state::records::{TargetRecord, load_record};

/// The default `--limit`: addons shown per client.
const DEFAULT_LIMIT: usize = 10;

/// `errors`' own flags.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct ErrorsArgs {
    #[command(subcommand)]
    pub action: Option<ErrorsAction>,
    /// Only errors seen since then: 30m, 12h, 1d, 2w, or an RFC 3339 time
    #[arg(long, value_name = "WHEN")]
    pub since: Option<String>,
    /// Only one addon's errors (by addon or folder name)
    #[arg(long, value_name = "ADDON")]
    pub addon: Option<String>,
    /// Addons shown per client [default: 10]
    #[arg(long, value_name = "N")]
    pub limit: Option<usize>,
    /// Also list the errors other players sent through BugSack, apart
    #[arg(long)]
    pub received: bool,
    /// Also show messages, locals and code as written (they may hold names)
    #[arg(long)]
    pub raw_details: bool,
    /// Exit 6 when a client has new errors, or could not be read completely
    #[arg(long)]
    pub check: bool,
}

/// What `errors` does besides reading.
#[derive(Debug, Clone, clap::Subcommand)]
pub enum ErrorsAction {
    /// Mark the Lua errors read as seen
    ///
    /// Every client's, or those -t selects: they stop being new. It cannot be undone.
    #[command(after_long_help = DISMISS_HELP)]
    Dismiss(ErrorsDismissArgs),
    /// Say that a change is not to blame for an error
    ///
    /// The link from the error to that change stops counting: no way back is offered for
    /// it, and status no longer names it.
    #[command(after_long_help = super::errors_reject::REJECT_HELP)]
    Reject(super::errors_reject::ErrorsRejectArgs),
}

/// `errors dismiss`' long help.
const DISMISS_HELP: &str = "\
Examples:
  omaddons errors dismiss -t retail
  omaddons errors dismiss -t retail --if-match pc1:…   only what that read showed

A dismissal only removes the \"new\" mark: the errors stay listed, and errors from
later sessions are new again. It cannot be undone. --if-match takes the token of an
errors read (targets[].dismiss.precondition) and acknowledges exactly what that read
showed, or refuses with plan_stale when a session ended since.";

/// `errors dismiss`' own flags (it takes `-t`, `--dry-run` and `--if-match`).
#[derive(Debug, Clone, Default, clap::Args)]
pub struct ErrorsDismissArgs {}

/// `errors dismiss`' data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DismissData {
    pub dry_run: bool,
    pub targets: Vec<DismissTarget>,
    /// `--dry-run`: the token `--if-match` takes to bind the real run to this preview
    /// (M3-D46); `null` for a real run.
    pub precondition: Option<String>,
}

/// One client's dismissal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DismissTarget {
    pub target: TargetRef,
    /// `Interface/AddOns` is there and cannot be read (a warning about this client
    /// carries the `io` error and its fix), so the client's errors were not read and
    /// nothing of it is acknowledged.
    pub addons_unreadable: bool,
    /// The databases acknowledged (or, with `--dry-run`, that would be), with the
    /// session acknowledged.
    pub acknowledged: Vec<AcknowledgedDb>,
    /// Databases read in part, over budget or unreadable: never acknowledged.
    pub skipped: Vec<SkippedDb>,
    /// New local errors that stop being new.
    pub errors: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AcknowledgedDb {
    pub database: String,
    pub session: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SkippedDb {
    pub database: String,
    pub reason: ReadState,
}

/// `errors dismiss`' outcome.
#[derive(Debug)]
pub struct DismissOutcome {
    data: DismissData,
    warnings: Vec<Warning>,
}

impl Outcome for DismissOutcome {
    type Data = DismissData;

    fn command(&self) -> &'static str {
        "errors dismiss"
    }

    fn data(&self) -> &DismissData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// A database that was not read whole, or a client that was not read at all, is a
    /// failed item of a run that answered.
    fn partial(&self) -> bool {
        self.data
            .targets
            .iter()
            .any(|t| !t.skipped.is_empty() || t.addons_unreadable)
    }

    fn render_human(&self, w: &mut dyn Write, _style: &Style) -> std::io::Result<()> {
        let verb = if self.data.dry_run {
            "would dismiss"
        } else {
            "dismissed"
        };
        for t in &self.data.targets {
            let n = t.acknowledged.len();
            if t.addons_unreadable {
                // The warning about the client says why, with its fix.
                writeln!(
                    w,
                    "{}: nothing dismissed: its AddOns folder cannot be read",
                    t.target.id
                )?;
                continue;
            }
            if n == 0 && t.skipped.is_empty() {
                writeln!(w, "{}: no BugGrabber data to dismiss", t.target.id)?;
                continue;
            }
            if n > 0 {
                writeln!(
                    w,
                    "{}: {verb} {} new {} in {n} {}",
                    t.target.id,
                    t.errors,
                    plural(t.errors, "error", "errors"),
                    plural(n, "database", "databases")
                )?;
            }
            for s in &t.skipped {
                writeln!(
                    w,
                    "{}: {} was not read whole ({}); its errors stay as they are",
                    t.target.id,
                    s.database,
                    serde_json::to_value(s.reason)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned))
                        .unwrap_or_default()
                )?;
            }
        }
        if let Some(token) = &self.data.precondition {
            writeln!(w, "Run it bound to this preview: --if-match {token}")?;
        }
        Ok(())
    }
}

/// Runs `errors dismiss`: acknowledges each selected client's databases read whole at
/// their current session (M3-D19). With `--if-match`, only when that is exactly what the
/// token's read showed (M3-D46); checked before anything is written, and again under the
/// lock when a file moved.
pub fn dismiss(ctx: &Context) -> Result<DismissOutcome> {
    let now = crate::clock::now();
    let world = World::load(ctx)?;
    let mut warnings = world.warnings.clone();
    // A file that does not read is never overwritten: refused before anything else.
    let (acks, _) = ack::load_for_write(&world.paths)?;
    let (mut memo, writable) = memo::load(&world.paths);
    let preview = preview_argv(&ctx.argv);
    // The read's own warnings follow the read the dismissal binds to.
    let before_read = warnings.len();
    let mut seen = observe(ctx, &world, &mut memo, &acks, now, &mut warnings)?;
    let bound = |seen: &[Seen<'_>]| {
        let parts: Vec<DismissPart<'_>> = seen
            .iter()
            .map(|s| DismissPart {
                key: s.target.key,
                filed_as: &s.filed_as,
                observation: &s.observation,
            })
            .collect();
        of_dismiss(&parts)
    };
    // A dry run previews afresh, whatever token it is given: the current one is its
    // answer (README "Previews and --if-match").
    if ctx.dry_run {
        let token = bound(&seen).token();
        return Ok(DismissOutcome {
            data: DismissData {
                dry_run: true,
                targets: seen.iter().map(dismissal).collect(),
                precondition: Some(token),
            },
            warnings,
        });
    }
    check(ctx.if_match.as_deref(), &bound(&seen), &preview)?;
    crate::fsx::failpoint::hit("errors.dismiss.observed").map_err(|e| {
        Error::io(
            world.paths.state_dir(),
            &e,
            Suggestion::command(["omaddons", "status"]),
        )
    })?;
    let guard = GlobalLock::acquire(&world.paths, "errors dismiss")?;
    ctx.notes.warn_all(&recover_under(
        &guard,
        &world.paths,
        &no_saved_variables,
        ctx.command,
        ctx.actor,
    ));
    // A session that ended since the first look (the game wrote a file): look again,
    // under the lock, and bind to that.
    let moved = seen.iter().any(|s| {
        s.observation.databases.iter().any(|d| {
            FileStamp::read(&s.client.client_dir().join(&d.path))
                .ok()
                .flatten()
                != Some(d.stamp)
        })
    });
    if moved {
        // The first read's warnings no longer describe the run, in the notes either; the
        // run's own from before it stay.
        let (kept, first) = warnings.split_at(before_read);
        let superseded: Vec<Warning> = first
            .iter()
            .filter(|w| !kept.contains(w))
            .cloned()
            .collect();
        ctx.notes.withdraw(&superseded);
        warnings.truncate(before_read);
        seen = observe(ctx, &world, &mut memo, &acks, now, &mut warnings)?;
        check(ctx.if_match.as_deref(), &bound(&seen), &preview)?;
    }
    // Another dismissal may have written while this one waited for the lock: add to
    // what is on disk now, never to what was read before.
    let (mut acks, loaded_as) = ack::load_for_write(&world.paths)?;
    let targets: Vec<DismissTarget> = seen.iter().map(dismissal).collect();
    for s in &seen {
        for db in s
            .observation
            .databases
            .iter()
            .filter(|d| d.state.complete())
        {
            acks.targets
                .entry(s.filed_as.clone())
                .or_default()
                .databases
                .insert(
                    db_key(&db.path),
                    Ack {
                        acked_session: db.session.unwrap_or(0),
                        acked_at: now,
                    },
                );
        }
    }
    if targets.iter().any(|t| !t.acknowledged.is_empty()) {
        let scopes = fence::table(&world.paths, &[], None)?;
        let mut session = WriteSession::untracked(Writer::Mutating, &scopes, "errors-ack");
        ensure_dir_all(&mut session, world.paths.state_dir())?;
        ack::save(&mut session, &world.paths, &acks, loaded_as.as_ref())?;
        for (s, t) in seen.iter().zip(&targets) {
            if t.acknowledged.is_empty() {
                continue;
            }
            let entry = SettingEntry {
                dismissed: Some(Dismissed {
                    databases: t.acknowledged.len() as u64,
                    errors: t.errors as u64,
                }),
                ..SettingEntry::now(
                    TxKind::Dismiss,
                    s.target.key,
                    ctx.actor,
                    ctx.reason.clone(),
                    ctx.argv.clone(),
                )
            };
            if let Some(warning) = history::record_setting(&mut session, &world.paths, &entry) {
                ctx.notes.warn(warning.clone());
                warnings.push(warning);
            }
        }
        drop(guard);
        if writable {
            memo::store(&world.paths, &memo, ctx.actor);
        }
        crate::state::doorbell::ring(&world.paths, "errors dismiss", ctx.actor);
    }
    Ok(DismissOutcome {
        data: DismissData {
            dry_run: false,
            targets,
            precondition: None,
        },
        warnings,
    })
}

/// What a dismissal acknowledges on one client: its databases read whole, at their
/// current session, and the new errors that stop being new.
fn dismissal(s: &Seen<'_>) -> DismissTarget {
    let databases = &s.observation.databases;
    DismissTarget {
        target: TargetRef {
            id: s.target.id.clone(),
            key: s.target.key,
        },
        addons_unreadable: !s.read(),
        acknowledged: databases
            .iter()
            .filter(|d| d.state.complete())
            .map(|d| AcknowledgedDb {
                database: d.id.clone(),
                session: d.session,
            })
            .collect(),
        skipped: databases
            .iter()
            .filter(|d| !d.state.complete())
            .map(|d| SkippedDb {
                database: d.id.clone(),
                reason: d.state,
            })
            .collect(),
        errors: s
            .observation
            .local()
            .filter(|e| {
                e.new
                    && databases
                        .get(e.database)
                        .is_some_and(|db| db.state.complete())
            })
            .count(),
    }
}

/// `errors`' data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ErrorsData {
    /// `--raw-details`: each error carries its free text (`raw`).
    pub raw_details: bool,
    pub targets: Vec<ErrorsTarget>,
    pub summary: ErrorsSummary,
}

/// Every client together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ErrorsSummary {
    pub targets: usize,
    /// New local errors.
    pub new: usize,
    /// Addons (and folders) with local errors.
    pub addons: usize,
    /// Errors `--since` could not place before or after its cutoff.
    pub uncertain: usize,
    pub received: usize,
}

/// One client's errors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ErrorsTarget {
    pub target: TargetRef,
    /// `Interface/AddOns` is there and cannot be read (a warning about this client
    /// carries the `io` error and its fix), so none of the client's errors were read:
    /// `capture` is `none` whether or not BugGrabber is there, every count is zero, and
    /// nothing is offered. What an earlier read remembered of the client is kept.
    pub addons_unreadable: bool,
    /// `buggrabber` when Lua errors are captured; `none` without BugGrabber, and for a
    /// client that was not read (`addons_unreadable`).
    pub capture: CaptureState,
    /// Without BugGrabber, when the catalog knows no build of it for this client (so no
    /// `install_buggrabber` command is offered): why. Omitted otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture_note: Option<String>,
    /// `truncated` when a bound cut the walk for BugGrabber's files.
    pub coverage: CoverageState,
    pub files: Files,
    pub databases: Vec<DatabaseInfo>,
    pub summary: TargetSummary,
    /// By new errors, then occurrences, then name.
    pub addons: Vec<AddonInfo>,
    /// What `errors dismiss -t <id>` would acknowledge of what this read shows, and the
    /// token that binds it to this read (`--if-match`).
    pub dismiss: DismissInfo,
    /// When the newest of this client's valid dismissals was made; `null` when none.
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub dismissed_at: Option<Timestamp>,
}

/// A dismissal's preview, from the read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DismissInfo {
    /// `errors dismiss -t <id> --if-match <precondition>` acknowledges exactly what was
    /// read, or refuses with `plan_stale`.
    pub precondition: String,
    /// Databases read whole, which a dismissal would acknowledge.
    pub databases: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TargetRef {
    pub id: String,
    pub key: Option<TargetKey>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CaptureState {
    Buggrabber,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CoverageState {
    Complete,
    Truncated,
}

/// The BugGrabber files found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Files {
    /// Read whole.
    pub read: usize,
    /// Account folders examined.
    pub accounts: usize,
    /// Read only in part, over budget, or unreadable.
    pub partial: usize,
    pub skipped: SkippedDirs,
}

/// `SavedVariables/` folders left alone, as undo leaves them, and folders on the way to
/// them that could not be looked into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SkippedDirs {
    pub symlinked: usize,
    pub two_spellings: usize,
    /// Folders under the client's `WTF` that are there and could not be listed (no
    /// permission, a link that leads nowhere, an I/O error): BugGrabber's files in them
    /// were not looked for, so the read did not cover the client. An `errors_partial`
    /// warning about the client says so, no BugGrabber install is offered on it, and
    /// `--check` fails on it.
    pub unlistable: usize,
}

/// One BugGrabber database (one file of one account, or of an embedding addon).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DatabaseInfo {
    /// `db-<n>`: `errors[].database` names it.
    pub id: String,
    /// `account N`, never the folder name.
    pub account: String,
    /// `!BugGrabber`, or the addon that embeds the database.
    pub provider: String,
    pub shape: DbShape,
    pub session: Option<u32>,
    pub state: ReadState,
    /// Errors of later sessions are new.
    pub baseline: u32,
    /// The acknowledged session (`errors dismiss`); `null` when none.
    pub acknowledged: Option<u32>,
    /// `-v`: the file, relative to the client folder, its account as `account N`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// One client's counts. Totals come from every local error; `matched` and `shown` say
/// what the view's filters and `--limit` kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TargetSummary {
    pub entries: usize,
    pub occurrences: u64,
    pub addons: usize,
    pub new: usize,
    pub matched: usize,
    pub shown: usize,
    pub uncertain: usize,
    pub no_time: usize,
    pub received: usize,
}

/// One addon's (or folder's) errors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AddonInfo {
    /// The managed addon, else the folder, else `Blizzard` or `unknown`.
    pub addon: String,
    pub managed: bool,
    pub folders: Vec<String>,
    pub kind: SourceKind,
    pub origin: Origin,
    /// A managed addon's version; `null` otherwise.
    pub version: Option<String>,
    /// What the release memo says is newest (no request); `null` when unmanaged.
    pub latest: Option<Latest>,
    pub count: u64,
    pub new: usize,
    pub entries: usize,
    pub last_seen: Option<TimeEvidence>,
    pub errors: Vec<ErrorInfo>,
    /// The strongest `current` `high` or `medium` link among this addon's new errors
    /// (the higher grade, then the newer change); `null` when none has one.
    pub after_change: Option<AfterChangeBrief>,
}

/// One error (entries of one database with one fingerprint).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ErrorInfo {
    pub fingerprint: String,
    pub database: String,
    pub origin: Origin,
    pub message_kind: MessageKind,
    /// A recognized template's text; `null` for a custom message.
    pub message: Option<String>,
    /// A custom message's length in characters; omitted for any other `message_kind`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_chars: Option<usize>,
    pub location: Option<String>,
    pub attribution: AttributionInfo,
    pub stack: Vec<String>,
    pub count: u64,
    pub sessions: usize,
    pub new: bool,
    pub last_seen: Option<TimeEvidence>,
    #[serde(rename = "type")]
    pub entry_type: EntryType,
    /// `--raw-details`: the free text, made as safe as can be.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<RawInfo>,
    /// What omaddons knows about when this error began on this client, from the errors
    /// ledger (regression guard, design 7.3.1).
    pub first_seen: FirstSeenInfo,
    /// The change that most plausibly preceded this error's first appearance; `null`
    /// for an error omaddons did not watch appear, when no change qualifies, or while
    /// the judgment is still owed (`judgment`).
    pub after_change: Option<AfterChange>,
    /// Where the judgment of an `observed` error stands; `null` unless
    /// `first_seen.basis` is `observed`.
    pub judgment: Option<JudgmentInfo>,
}

/// What omaddons knows about when an error began on its client (design 7.3.1). Only an
/// error omaddons watched appear (`observed`) has bounds; every other basis says why it
/// has none, and none of them ever ties an error to a change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FirstSeenInfo {
    /// The one time to show beside `basis`: for `observed`, `onset_by_at`; for
    /// `baseline` and `related`, when the family was first recorded; `null` for
    /// `unknown`. A display value: the fields below tell an observation from a bound on
    /// when the error began.
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub at: Option<Timestamp>,
    pub basis: FirstSeenBasis,
    /// Why the basis is what it is; `null` for `observed` and `related`.
    pub reason: Option<FirstSeenReason>,
    /// `observed`: when omaddons' own read first held the error; `null` otherwise.
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub observed_at: Option<Timestamp>,
    /// `observed`: the error was absent from the file the game wrote at this moment;
    /// `null` when that write time is unknown, and for every other basis.
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub onset_after_at: Option<Timestamp>,
    /// `observed`: the error had occurred by this moment; `null` otherwise.
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub onset_by_at: Option<Timestamp>,
    /// `related`: the fingerprint of the error of the same shape that was known first;
    /// `null` otherwise.
    pub related_fingerprint: Option<String>,
    /// `observed`, one occurrence at a trusted time: `onset_by_at` is when it occurred.
    /// For the human line only; not on the wire.
    #[serde(skip)]
    pub exact: bool,
}

/// The line under a new error saying what is known of when it began (design 7.3.1);
/// `None` for an error that is not new.
fn first_seen_line(e: &ErrorInfo) -> Option<String> {
    if !e.new || e.origin != Origin::Local {
        return None;
    }
    let f = &e.first_seen;
    let date = |at: Option<Timestamp>| at.map_or_else(String::new, local_time);
    Some(match (f.basis, f.reason) {
        (FirstSeenBasis::Observed, _) => match (f.exact, f.onset_after_at) {
            (true, _) => format!("first occurred {}", date(f.onset_by_at)),
            (false, Some(after)) => format!(
                "appeared between {} and {}",
                local_time(after),
                date(f.onset_by_at)
            ),
            (false, None) => format!("appeared by {}", date(f.onset_by_at)),
        },
        (FirstSeenBasis::Related, _) => format!(
            "like {}, known since {}: not treated as newly appeared",
            f.related_fingerprint
                .as_deref()
                .unwrap_or("an earlier error"),
            date(f.at)
        ),
        (FirstSeenBasis::Baseline, Some(FirstSeenReason::NewGeneration)) => format!(
            "already there when this file was reset or put back ({}): its age is unknown",
            date(f.at)
        ),
        (FirstSeenBasis::Baseline, Some(FirstSeenReason::CoverageIncomplete)) => format!(
            "first found while a file could not be read whole ({}): omaddons cannot say it is new",
            date(f.at)
        ),
        (FirstSeenBasis::Baseline, _) => format!(
            "already there when omaddons first read this file ({}): its age is unknown",
            date(f.at)
        ),
        (FirstSeenBasis::Unknown, Some(FirstSeenReason::AbsenceUnproven)) => {
            "this file could not be read completely, so omaddons cannot tell when this began"
                .to_owned()
        }
        (FirstSeenBasis::Unknown, _) => {
            "omaddons could not record this read, so it cannot tell when this began".to_owned()
        }
    })
}

/// The lines under a new error (design 7.3.1): when it began, then the change before it
/// with what weakens the link, or where its judgment stands. Nothing under an error that
/// is not new.
fn error_lines(e: &ErrorInfo) -> Vec<String> {
    let Some(began) = first_seen_line(e) else {
        return Vec::new();
    };
    if let Some(link) = &e.after_change {
        return link_lines(e, link, began);
    }
    let (state, gap) = match e.judgment {
        Some(j) => (j.state, j.gap),
        None => return vec![began],
    };
    match (state, gap) {
        (JudgmentStanding::Deferred, _) => vec![
            began,
            "omaddons could not read its history just now; it looks for the change before this at the next read".to_owned(),
        ],
        (JudgmentStanding::Unsupported, Some(JudgmentGap::ProviderChanged)) => vec![
            "BugGrabber itself changed in between, so omaddons cannot tell whether this is new"
                .to_owned(),
        ],
        (JudgmentStanding::Unsupported, _) => vec![
            began,
            "this file was reset or put back before omaddons could look for the change before this".to_owned(),
        ],
        (JudgmentStanding::Pending | JudgmentStanding::Complete, _) => vec![began],
    }
}

/// The lines of an error's link (design 5.1, 5.6, 5.7, 5.9 and 7.3.1).
fn link_lines(e: &ErrorInfo, link: &AfterChange, began: String) -> Vec<String> {
    let kind = super::history::kind_name(link.kind);
    let change = format!("{kind} {} ({})", link.tx, local_time(link.at));
    let evidence = &link.evidence;
    let mut lines = Vec::new();
    if evidence.same_session == Some(true) {
        let last = e
            .last_seen
            .and_then(|seen| seen.at)
            .map(|at| format!("last seen {}, ", local_time(at)))
            .unwrap_or_default();
        lines.push(format!(
            "{last}in the session that was running during {change}"
        ));
    } else {
        let after = match evidence.clean_sessions {
            Some(0) => "in the first session after".to_owned(),
            Some(1) => "1 session after".to_owned(),
            Some(n) => format!("{n} sessions after"),
            None => "after".to_owned(),
        };
        lines.push(format!("{began}, {after} {change}"));
    }
    lines.push(format!(
        "that {kind} {} · {}",
        what_changed(link),
        confidence_word(link.confidence)
    ));
    if let Some(update) = &evidence.client_update {
        lines.push(format!(
            "the game also updated since this file was last seen without the error ({} → {})",
            update.from_version, update.to_version
        ));
    }
    if evidence.same_session == Some(true) && !evidence.exact {
        lines.push(format!("it may have begun before the {kind}"));
    }
    lines.extend(evidence.unknowns.iter().map(|u| unknown_line(*u, &kind)));
    // Its ways back (design 7.4.1), when it qualifies for one: what an undo would also
    // move back, or that none is available here.
    if super::errors_remedy::qualifies(link, e.new) {
        let back = link
            .commands
            .iter()
            .any(|c| matches!(c.action(), Action::Rollback | Action::Undo));
        if !link.undo_also.is_empty() {
            lines.push(format!(
                "undoing that {kind} also moves back {}",
                link.undo_also.join(", ")
            ));
        } else if !back {
            let installed = link
                .changed
                .first()
                .is_some_and(|c| c.change == TransitionChange::Updated);
            lines.push(if installed {
                format!("the files installed before that {kind} are not available here")
            } else {
                format!("that {kind} cannot be undone here")
            });
        }
    }
    // Gone back from, and the error came back all the same (RG-42, design 5.8).
    if let Some(x) = link.changed.first().filter(|_| offers_again(link)) {
        lines.push(format!(
            "also observed after returning to {}: {} may not be the cause",
            x.from_version.as_deref().unwrap_or("the release before"),
            x.to_version.as_deref().unwrap_or("that release")
        ));
    }
    match link.state {
        LinkState::Current => {}
        LinkState::DatabaseReplaced => lines.push(format!(
            "recorded {}; this file has been replaced since",
            local_time(link.judged_at)
        )),
        LinkState::Expired => lines.push(format!(
            "recorded {}, more than 30 days ago",
            local_time(link.judged_at)
        )),
        LinkState::Rejected => lines.push(match link.rejected_at {
            Some(at) => format!("you rejected this link {}", local_time(at)),
            None => "you rejected this link".to_owned(),
        }),
    }
    lines
}

/// Whether a link's command acts on the change: any but the one that rejects the link.
fn is_way_back(c: &CommandHint) -> bool {
    c.action() != Action::RejectLink
}

/// Whether a link's command offers its release again: going back from it did not help.
fn offers_again(link: &AfterChange) -> bool {
    link.commands.iter().any(|c| c.action() == Action::Unskip)
}

/// What a link's change did, and how it connects to the error when not by its own addon.
fn what_changed(link: &AfterChange) -> String {
    let version = |v: &Option<String>| v.clone().unwrap_or_else(|| "?".to_owned());
    let moves: Vec<String> = link
        .changed
        .iter()
        .map(|c| {
            let (from, to) = (version(&c.from_version), version(&c.to_version));
            match c.change {
                TransitionChange::Installed => format!("installed {} {to}", c.addon),
                TransitionChange::Updated if from == to && c.from_release != c.to_release => {
                    format!("replaced {} {from} with another build of it", c.addon)
                }
                TransitionChange::Updated => format!("replaced {} {from} → {to}", c.addon),
                TransitionChange::Removed => format!("removed {} {from}", c.addon),
                TransitionChange::Reverted => format!("put back {} {from} → {to}", c.addon),
            }
        })
        .collect();
    let moved = if moves.is_empty() {
        "changed it".to_owned()
    } else {
        moves.join(", ")
    };
    let how = match link.relation {
        Relation::Own => "",
        Relation::InStack => " (its code is in this error's stack)",
        Relation::Dependency => " (one of them requires the other)",
        Relation::None => " (only the order in time connects them)",
    };
    format!("{moved}{how}")
}

/// A grade, in the words of the design's section 5.
pub(super) fn confidence_word(c: Confidence) -> &'static str {
    match c {
        Confidence::High => "likely",
        Confidence::Medium => "possible",
        Confidence::Low => "weak",
    }
}

/// What one thing the judgment could not establish means for the reader.
fn unknown_line(unknown: Unknown, kind: &str) -> String {
    match unknown {
        Unknown::Mark => format!(
            "omaddons did not look at this file at that {kind}, so it cannot count the sessions between"
        ),
        Unknown::Sessions => {
            "the session numbers do not fit together, so omaddons cannot count the sessions between"
                .to_owned()
        }
        Unknown::Running => {
            format!("omaddons could not tell whether the game was running during that {kind}")
        }
        Unknown::Accounts => {
            format!("omaddons could not tell which account was playing during that {kind}")
        }
        Unknown::Time => "this error's own time is not one omaddons can trust".to_owned(),
        Unknown::ClientVersion => {
            "the game's version at one of the two reads is unknown".to_owned()
        }
        Unknown::Dependencies => {
            "a folder on a dependency changed again since, so omaddons did not count that link"
                .to_owned()
        }
        Unknown::Transition => format!("the versions that {kind} moved are no longer known"),
    }
}

/// How an error's beginning is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FirstSeenBasis {
    /// omaddons read the file without it, then with it: it appeared between the two.
    Observed,
    /// It was there when omaddons first read the file (or a reset one): its age is
    /// unknown.
    Baseline,
    /// Another error of its shape was watched appear before: it is not treated as new.
    Related,
    /// omaddons cannot tell: `reason` says why.
    Unknown,
}

/// Why an error's beginning is known only as `baseline`, or not at all (`unknown`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FirstSeenReason {
    /// `baseline`: in the file at omaddons' first complete read of it.
    FirstRead,
    /// `baseline`: in the file at the first complete read after it was reset or put back.
    NewGeneration,
    /// `baseline`: first found while one of the client's files could not be read whole
    /// (another account's, or this one, which then no longer held it), so "new on this
    /// client" could not be established.
    CoverageIncomplete,
    /// `unknown`: no complete read of the file has vouched for its absence yet (the file
    /// was being written, held an entry that does not decode, or was cut at a bound), or
    /// it was sent by another player, whose errors omaddons never records.
    AbsenceUnproven,
    /// `unknown`: another process held the errors ledger, so this read was not recorded.
    LedgerBusy,
    /// `unknown`: the errors ledger could not be read or written (a newer omaddons wrote
    /// it, or an I/O error), or it did not take this read (the file was written after
    /// the read looked, as a clock set back makes it).
    LedgerUnavailable,
    /// `unknown`: the errors ledger is full for this client.
    LedgerFull,
}

/// Where the judgment of an `observed` error stands (design 7.3.1), so that a `null`
/// `after_change` can be told apart: nothing qualified, not judged yet, or it cannot be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct JudgmentInfo {
    pub state: JudgmentStanding,
    /// Why it is `deferred` or `unsupported`; `null` otherwise.
    pub gap: Option<JudgmentGap>,
}

/// The stored judgment's state, or `pending` while none is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JudgmentStanding {
    /// No judgment is stored yet: the next `errors` run makes it.
    Pending,
    /// Judged: `after_change` names the change, or is `null` when none qualified. Kept
    /// as made.
    Complete,
    /// An input was missing (`gap`); the next `errors` run tries again.
    Deferred,
    /// It can never be judged (`gap`).
    Unsupported,
}

/// The change that most plausibly preceded an error's first appearance (design 7.3.1):
/// the stored verdict, plus what is true now. Evidence that the change came first, never
/// proof that it caused the error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AfterChange {
    pub tx: TxId,
    pub run: Option<RunId>,
    pub kind: TxKind,
    #[schemars(schema_with = "crate::contract::schema::timestamp")]
    pub at: Timestamp,
    pub actor: Actor,
    /// How the change connects to the error: `own` (it replaced the erroring addon),
    /// `in_stack` (a folder in the error's stack), `dependency` (a folder the erroring
    /// one requires, or one requiring it), `none` (only the order in time).
    pub relation: Relation,
    /// How strongly the evidence links the two: `high`, `medium` or `low`.
    pub confidence: Confidence,
    /// Whether this link still stands for attention and action.
    pub state: LinkState,
    /// The version of the judging rules that made it.
    pub algorithm: u32,
    /// When it was judged: the evidence below is as of then.
    #[schemars(schema_with = "crate::contract::schema::timestamp")]
    pub judged_at: Timestamp,
    /// What the change did to the addons that make the relation (for `none`, to every
    /// addon it changed, at most 5), as its history line recorded it.
    pub changed: Vec<ChangedNow>,
    pub evidence: Evidence,
    /// The ways back from this change, best first (design 7.4.1): `update` when a newer
    /// release is out, then the rollback (`skip --back --tx`) or the transaction's `undo`.
    /// Empty for a link that does not qualify: not `current`, `low`, on an error that is
    /// not new, or whose first changed addon has moved on. After them, for whoever knows
    /// better, the command that says this change is not to blame (`reject_link`).
    pub commands: Vec<CommandHint>,
    /// The other addons this link's `undo` would move back too, for the human line;
    /// empty unless it offers one. Not on the wire.
    #[serde(skip)]
    pub undo_also: Vec<String>,
    /// When the user rejected it, for the human line. Not on the wire.
    #[serde(skip)]
    pub rejected_at: Option<Timestamp>,
}

/// Whether a link still stands for attention and action (design 7.3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinkState {
    /// Eligible for the addon's brief.
    Current,
    /// The error has been known for longer than a link stays news (30 days after
    /// `first_seen.onset_by_at`): shown as history only.
    Expired,
    /// The BugGrabber file was reset or put back since: shown as history only.
    DatabaseReplaced,
    /// The user said this change is not to blame (`errors reject`): its evidence is
    /// still shown, and it offers nothing.
    Rejected,
}

/// What a change did to one addon, and whether that is still what is installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ChangedNow {
    pub addon: String,
    pub change: TransitionChange,
    pub from_version: Option<String>,
    pub to_version: Option<String>,
    /// The two releases by their key, so that a re-tag, which has one version label on
    /// both sides, still reads as two releases; `null` where the history line recorded
    /// none.
    pub from_release: Option<ReleaseKey>,
    pub to_release: Option<ReleaseKey>,
    /// The addon is still at the release that change left it at: the same release key,
    /// revision included, and the same archive where both sides know its hash.
    pub still_installed: bool,
    /// The release before, with what proves its bytes, as the history line recorded it:
    /// what a way back is decided from (`engine::plan::restorable`). Not on the wire.
    #[serde(skip)]
    pub from_artifact: Option<crate::model::InstalledRelease>,
}

/// An addon's strongest current link, for its row (design 7.3.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AfterChangeBrief {
    pub tx: TxId,
    pub kind: TxKind,
    #[schemars(schema_with = "crate::contract::schema::timestamp")]
    pub at: Timestamp,
    /// The first addon the change moved, else the addon the error is filed under.
    pub addon: String,
    pub relation: Relation,
    pub confidence: Confidence,
}

impl AfterChange {
    /// The brief of a `current` `high` or `medium` link; `None` for any other.
    fn brief(&self, filed_under: &str) -> Option<AfterChangeBrief> {
        let strong = matches!(self.confidence, Confidence::High | Confidence::Medium);
        (self.state == LinkState::Current && strong).then(|| AfterChangeBrief {
            tx: self.tx,
            kind: self.kind,
            at: self.at,
            addon: self
                .changed
                .first()
                .map_or_else(|| filed_under.to_owned(), |c| c.addon.clone()),
            relation: self.relation,
            confidence: self.confidence,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AttributionInfo {
    pub method: Method,
    pub confidence: Confidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RawInfo {
    pub message: String,
    pub stack: Vec<String>,
    pub locals: Option<String>,
    pub chunks: Vec<String>,
}

/// `errors`' outcome.
#[derive(Debug)]
pub struct ErrorsOutcome {
    data: ErrorsData,
    warnings: Vec<Warning>,
    commands: Vec<CommandHint>,
    failure: Option<Error>,
    /// Per target, for human output: `retail (12.1.5, mainline)`.
    labels: Vec<String>,
    running: Vec<String>,
    since: bool,
    /// For `-v`: why no dismissal applies, when the file does not read.
    pub notes: Vec<String>,
}

impl Outcome for ErrorsOutcome {
    type Data = ErrorsData;

    fn command(&self) -> &'static str {
        "errors"
    }

    fn data(&self) -> &ErrorsData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn commands(&self) -> &[CommandHint] {
        &self.commands
    }

    /// A client whose addons could not be read is a failed item of a run that answered.
    fn partial(&self) -> bool {
        self.data.targets.iter().any(|t| t.addons_unreadable)
    }

    fn assertion_failure(&self) -> Option<Error> {
        self.failure.clone()
    }

    fn render_human(&self, w: &mut dyn Write, _style: &Style) -> std::io::Result<()> {
        if self.data.targets.is_empty() {
            return writeln!(
                w,
                "No WoW client found. Add one with: omaddons targets add <path>"
            );
        }
        if self.data.raw_details {
            writeln!(
                w,
                "raw details may contain other players' names and your own code; share with care"
            )?;
        }
        for (t, label) in self.data.targets.iter().zip(&self.labels) {
            render_target(w, t, label)?;
        }
        if self.since {
            let (uncertain, no_time): (usize, usize) =
                self.data.targets.iter().fold((0, 0), |(u, n), t| {
                    (u + t.summary.uncertain, n + t.summary.no_time)
                });
            if uncertain + no_time > 0 {
                let mut parts = Vec::new();
                if uncertain > 0 {
                    parts.push(format!(
                        "{uncertain} older first-seen {} may have recurred since then (string times cannot tell)",
                        plural(uncertain, "error", "errors")
                    ));
                }
                if no_time > 0 {
                    // With its noun, as the part before it has (omad-8c50i.26).
                    parts.push(format!(
                        "{no_time} {} no time recorded",
                        if no_time == 1 {
                            "error has"
                        } else {
                            "errors have"
                        }
                    ));
                }
                writeln!(w, "{}", parts.join("; "))?;
            }
        }
        for id in &self.running {
            writeln!(
                w,
                "{id} is running: errors since the last /reload are not on disk yet"
            )?;
        }
        let updates: Vec<String> = self
            .commands
            .iter()
            .filter(|c| c.action() == Action::Update)
            .map(|c| c.command().to_owned())
            .collect();
        if !updates.is_empty() {
            writeln!(w, "Update them: {}", updates.join(" · "))?;
        }
        // The strongest link's way back on each client (design 5.1), and each release gone
        // back from in vain (5.8), with what it does.
        for c in self
            .commands
            .iter()
            .filter(|c| matches!(c.action(), Action::Rollback | Action::Undo | Action::Unskip))
        {
            let link = self
                .data
                .targets
                .iter()
                .flat_map(|t| &t.addons)
                .flat_map(|a| &a.errors)
                .filter_map(|e| e.after_change.as_ref())
                .find(|l| l.commands.iter().any(|own| own.argv() == c.argv()));
            let what = link.map(|l| match (c.action(), l.changed.first()) {
                (Action::Rollback, Some(x)) => format!(
                    "go back to {}, and pass over {}",
                    x.from_version.as_deref().unwrap_or("the release before"),
                    x.to_version.as_deref().unwrap_or("this one")
                ),
                (Action::Unskip, Some(x)) => format!(
                    "offer {} again",
                    x.to_version.as_deref().unwrap_or("that release")
                ),
                _ if l.undo_also.is_empty() => {
                    format!("undo that {}", super::history::kind_name(l.kind))
                }
                _ => format!(
                    "undo that {}, which also moves back {}",
                    super::history::kind_name(l.kind),
                    l.undo_also.join(", ")
                ),
            });
            match what {
                Some(what) => writeln!(w, "Next: {}    # {what}", c.command())?,
                None => writeln!(w, "Next: {}", c.command())?,
            }
        }
        // Acknowledging what was read, per client with new errors (design 5.1 and 5.2):
        // after the ways back, so an old error with no link still ends with a next step.
        for c in self
            .commands
            .iter()
            .filter(|c| c.action() == Action::DismissErrors)
        {
            writeln!(w, "Next: {}", c.command())?;
        }
        for c in self
            .commands
            .iter()
            .filter(|c| c.action() == Action::InstallBuggrabber)
        {
            writeln!(w, "Capture Lua errors: {}", c.command())?;
        }
        Ok(())
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        one.to_owned()
    } else {
        many.to_owned()
    }
}

/// Why a client without BugGrabber is offered no install.
const NO_BUGGRABBER_BUILD: &str = "no BugGrabber build for this client is known";

fn render_target(w: &mut dyn Write, t: &ErrorsTarget, label: &str) -> std::io::Result<()> {
    if t.addons_unreadable {
        // The warning about the client says why, with its fix.
        return writeln!(
            w,
            "{label} · Lua errors not read: its AddOns folder cannot be read"
        );
    }
    if t.capture == CaptureState::None && t.files.skipped.unlistable > 0 {
        // The warning about the client says how many folders, with what to check.
        return writeln!(
            w,
            "{label} · Lua errors not read: a folder under its WTF cannot be listed"
        );
    }
    if t.capture == CaptureState::None {
        let why = t
            .capture_note
            .as_deref()
            .unwrap_or("BugGrabber is not installed");
        return writeln!(w, "{label} · no Lua errors are captured: {why}");
    }
    let s = &t.summary;
    let mut head = vec![label.to_owned(), "BugGrabber".to_owned()];
    if s.entries == 0 {
        head.push("no errors".to_owned());
    } else {
        head.push(format!(
            "{} {} from {} {}",
            s.entries,
            plural(s.entries, "error", "errors"),
            s.addons,
            plural(s.addons, "addon", "addons")
        ));
        if s.new > 0 {
            head.push(format!("{} new", s.new));
        }
    }
    if s.received > 0 {
        head.push(format!("{} received (not counted)", s.received));
    }
    if t.coverage == CoverageState::Truncated
        || t.files.partial > 0
        || t.files.skipped.unlistable > 0
    {
        head.push("read in part".to_owned());
    }
    writeln!(w, "{}", head.join(" · "))?;
    let width = t
        .addons
        .iter()
        .map(|a| a.addon.chars().count())
        .max()
        .unwrap_or(0);
    for a in &t.addons {
        let mut line = format!("  {:<width$}  {}×", a.addon, a.count);
        if a.origin == Origin::Received {
            line.push_str("  received");
        } else if a.new > 0 {
            line.push_str(&format!("  {} new", a.new));
        }
        if let Some(seen) = &a.last_seen {
            line.push_str(&format!("  {}", seen_text(seen)));
        }
        line.push_str(&format!("  {}", source_text(a)));
        if let Some(latest) = latest_text(a) {
            line.push_str(&format!("  {latest}"));
        }
        writeln!(w, "{line}")?;
        for e in &a.errors {
            let message = match &e.message {
                Some(text) => text.clone(),
                None => format!(
                    "custom error message ({} characters; --raw-details shows it)",
                    e.message_chars.unwrap_or(0)
                ),
            };
            match &e.location {
                Some(at) => writeln!(w, "    {at}: {message}")?,
                None => writeln!(w, "    {message}")?,
            }
            for line in error_lines(e) {
                writeln!(w, "      {line}")?;
            }
            for frame in &e.stack {
                writeln!(w, "      {frame}")?;
            }
            if let Some(raw) = &e.raw {
                writeln!(w, "      raw: {}", raw.message)?;
                for line in &raw.stack {
                    writeln!(w, "        {line}")?;
                }
                if let Some(locals) = &raw.locals {
                    for line in locals.lines() {
                        writeln!(w, "        {line}")?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// When an error was last seen, no more precise than its evidence: a string time is
/// only a lower bound, read in this machine's zone.
fn seen_text(seen: &TimeEvidence) -> String {
    let Some(at) = seen.at else {
        return String::new();
    };
    match seen.meaning {
        TimeMeaning::Last => format!("last {}", local_time(at)),
        TimeMeaning::FirstOrLast | TimeMeaning::Unknown => format!("last ≥ {}", local_time(at)),
    }
}

/// The attribution, worded as a likelihood (M3-D18).
fn source_text(a: &AddonInfo) -> &'static str {
    let top = a.errors.first();
    match top.map(|e| e.attribution.method) {
        Some(Method::ProtectedCall) => "blocked call from",
        // The client's taint report named it; taint spreads, so still a likelihood.
        Some(Method::Taint) if a.kind == SourceKind::Addon => "likely source (taint)",
        // Where the error surfaced, never a caller further down: an addon's own frame
        // there is the source even when custom code called it.
        _ if top.is_some_and(|e| {
            let site = e.stack.iter().find(|f| !f.starts_with("… ("));
            e.location
                .as_deref()
                .is_some_and(|l| l.starts_with("[custom code]"))
                || site.is_some_and(|f| f == "[custom code]")
        }) =>
        {
            "likely source (custom code)"
        }
        _ if a.kind == SourceKind::Library => "likely source (a library it embeds)",
        _ => "likely source",
    }
}

/// An update offered as something that may fix it, never a promise.
fn latest_text(a: &AddonInfo) -> Option<String> {
    let latest = a.latest.as_ref()?;
    match latest.status {
        StatusKind::UpdateAvailable => Some(format!(
            "{} → {} available (may fix it)",
            a.version.as_deref().unwrap_or("?"),
            latest.version.as_deref().unwrap_or("?")
        )),
        StatusKind::Current => Some("current".to_owned()),
        _ => None,
    }
}

/// Runs `errors`.
pub fn run(ctx: &Context, args: &ErrorsArgs) -> Result<ErrorsOutcome> {
    let now = crate::clock::now();
    let since = args
        .since
        .as_deref()
        .map(|s| {
            parse_since(s, now).ok_or_else(|| {
                Error::new(
                    ErrorCode::Usage,
                    format!(
                        "--since takes a duration (30m, 12h, 1d, 2w) or an RFC 3339 time, not {s:?}"
                    ),
                    Suggestion::command(["omaddons", "errors", "--since", "1d"]),
                )
            })
        })
        .transpose()?;
    let limit = args.limit.unwrap_or(DEFAULT_LIMIT);
    if limit == 0 {
        return Err(Error::new(
            ErrorCode::Usage,
            "--limit must be at least 1",
            Suggestion::command(["omaddons", "errors", "--limit", "10"]),
        ));
    }
    let world = World::load(ctx)?;
    let verbose = ctx.output.style.detail();
    let mut warnings = world.warnings.clone();
    let remembered = Remembered::load(&world);
    let (mut memo, writable) = memo::load(&world.paths);
    // As loaded: what each client's projected memo entry carries over from.
    let previous = memo.clone();
    let (acks, ack_note) = ack::read(&world.paths);
    let seen = observe(ctx, &world, &mut memo, &acks, now, &mut warnings)?;
    // A registered client's entries still filed under its id are read no more
    // (omad-ky3a0): its memo entry under the key is this read's, so the id's goes; its
    // dismissals follow its ledger entry below. Never an id another client of this run
    // is filed under.
    let registered_ids: Vec<(&str, &str)> = seen
        .iter()
        .filter(|s| s.read())
        .filter(|s| s.filed_as != s.target.id && !seen.iter().any(|o| o.filed_as == s.target.id))
        .map(|s| (s.target.id.as_str(), s.filed_as.as_str()))
        .collect();
    for (id, _) in &registered_ids {
        memo.targets.remove(*id);
    }
    // The ledger learns from the whole observation, never the filtered view (7.1.7), and
    // nothing of a client that was not read: a read that saw no file there would call
    // every error it knows gone.
    let clients: Vec<FullClient<'_>> = seen
        .iter()
        .filter(|s| s.read())
        .map(|s| FullClient {
            target: s.target,
            filed_as: &s.filed_as,
            observation: &s.observation,
            installed: &s.installed,
        })
        .collect();
    // The memo's links are projected from the ledger the full read stored, and written
    // while its evidence lock is still held, unless the memo on disk was projected from a
    // newer revision (design 7.3.2). Without that ledger, the memo is written below with
    // the links of unchanged files carried over.
    let mut projected = false;
    let ledger = errors_ledger::full_read(&world.paths, &clients, now, "errors", &mut |stored| {
        projected = true;
        if !writable {
            return;
        }
        let mut next = memo.clone();
        for s in seen.iter().filter(|s| s.read()) {
            let projection = errors_ledger::project(
                stored.targets.get(&s.filed_as),
                &s.observation,
                acks.targets.get(&s.filed_as),
                now,
            );
            let mut entry = target_memo(
                &s.observation,
                previous.targets.get(&s.filed_as),
                Some(&projection),
            );
            entry.ledger_revision = Some(stored.revision);
            entry.projected_at = Some(now);
            next.targets.insert(s.filed_as.clone(), entry);
        }
        let (on_disk, _) = memo::load(&world.paths);
        let newer = on_disk
            .targets
            .values()
            .any(|t| t.ledger_revision.is_some_and(|r| r > stored.revision));
        if newer {
            trace::emit(|| {
                "errors memo: not written: one projected from a newer ledger is on disk".to_owned()
            });
        } else {
            // A restore since a client's previous projection: `status` hid its links
            // behind it, and this projection, dated after it, shows them again.
            let restored = seen.iter().filter(|s| s.read()).any(|s| {
                on_disk
                    .targets
                    .get(&s.filed_as)
                    .and_then(|t| t.projected_at)
                    .and_then(|since| errors_ledger::restores_since(&world.paths, s.target, since))
                    .is_some_and(|restores| !restores.is_empty())
            });
            memo::store_projection(&world.paths, &next, ctx.actor, restored);
        }
    });
    // Their dismissals: moved to the key when the stored read carried the ledger entry,
    // else dropped; when the read was not stored, left for the next one.
    if ledger.missing.is_none() {
        let carried: Vec<errors_ledger::Carried> = registered_ids
            .iter()
            .filter(|(id, _)| acks.targets.contains_key(*id))
            .map(|(id, key)| errors_ledger::Carried {
                id: (*id).to_owned(),
                key: (*key).to_owned(),
                moved: ledger.carried.iter().any(|c| c.id == *id && c.moved),
            })
            .collect();
        errors_ledger::carry_acks(&world.paths, &carried, "errors");
    }
    let found: Vec<Target> = seen.iter().map(|s| s.target.clone()).collect();
    let running_scan = detect_running(&found);
    let (catalog, catalog_warnings) = world.catalog(ctx);
    warnings.extend(catalog_warnings);
    let mut view = View {
        since,
        addon: args.addon.as_deref(),
        limit,
        received: args.received,
        raw_details: args.raw_details,
        check: args.check,
        verbose,
        catalog: &catalog,
        commands: Vec::new(),
        failure: None,
    };
    let mut targets = Vec::new();
    let mut labels = Vec::new();
    let mut running = Vec::new();
    let clock = AutoClock {
        now,
        min_age: world.config.update_min_age(),
    };
    for s in &seen {
        let t = s.target;
        labels.push(format!("{} ({}, {})", t.id, t.version, t.family));
        if let Some(err) = &s.unread {
            targets.push(view.unread(t, &s.filed_as, &s.observation, err));
            continue;
        }
        let record = s.record.as_ref();
        let latest = |addon: &str| latest_of(&remembered, t, record, &world.table, addon, &clock);
        let names = WtfPathRedactor::for_client(&s.client);
        let known = ClientLedger {
            rejections: acks.targets.get(&s.filed_as),
            ..ledger.client(&s.filed_as, now, s.record.as_ref())
        };
        let remedies = Remedies::new(&world.paths, &t.client_dir, &t.id, s.record.as_ref());
        targets.push(view.target(
            t,
            &s.filed_as,
            &s.observation,
            &latest,
            &names,
            known,
            &remedies,
        ));
        if running_scan
            .clients
            .get(&t.client_dir)
            .is_some_and(|r| !r.is_empty())
        {
            running.push(t.id.clone());
        }
    }
    if writable && !projected {
        memo::store(&world.paths, &memo, ctx.actor);
    }
    // A client that was not read may capture them: the answer is then the partial one.
    if let Some(addon) = &args.addon
        && !targets
            .iter()
            .any(|t| t.capture == CaptureState::Buggrabber || t.addons_unreadable)
    {
        return Err(Error::new(
            ErrorCode::NotFound,
            format!("no selected client captures Lua errors, so {addon:?} has none to show"),
            Suggestion::command(["omaddons", "search", "buggrabber"]),
        ));
    }
    let summary = ErrorsSummary {
        targets: targets.len(),
        new: targets.iter().map(|t| t.summary.new).sum(),
        addons: targets.iter().map(|t| t.summary.addons).sum(),
        uncertain: targets.iter().map(|t| t.summary.uncertain).sum(),
        received: targets.iter().map(|t| t.summary.received).sum(),
    };
    Ok(ErrorsOutcome {
        data: ErrorsData {
            raw_details: args.raw_details,
            targets,
            summary,
        },
        warnings,
        commands: view.commands,
        failure: view.failure,
        labels,
        running,
        since: args.since.is_some(),
        notes: ack_note.into_iter().collect(),
    })
}

/// One client as `errors` saw it.
struct Seen<'w> {
    target: &'w Target,
    /// Where its memo and dismissals are filed: its key, or its id until registered.
    filed_as: String,
    client: ClientPaths,
    record: Option<TargetRecord>,
    observation: Observation,
    /// Its folders and their dependencies, for the judge (design 7.1.7, phase 1).
    installed: Installed,
    /// Its `Interface/AddOns` is there and could not be read (omad-a6hhf): the error that
    /// said so. Nothing of the client was read then: `observation` holds nothing, and
    /// neither the errors memo nor the ledger learns anything of the client from this
    /// run. The failure is the client's, mirrored as a warning about it, never the run's.
    unread: Option<Error>,
}

impl Seen<'_> {
    /// Whether the client was read.
    fn read(&self) -> bool {
        self.unread.is_none()
    }
}

/// What `errors` holds of a client whose `Interface/AddOns` could not be read: nothing.
/// Without its folders no database an addon embeds can be found and no error attributed,
/// so its files are not opened; the entry is the one `status` gives it (no capture known,
/// no file read).
fn nothing_read() -> Observation {
    Observation {
        capture: Capture::None,
        coverage: Coverage::Complete,
        skipped: crate::errors::locate::Skipped::default(),
        listings: Vec::new(),
        accounts: 0,
        databases: Vec::new(),
        entries: Vec::new(),
        warnings: Vec::new(),
    }
}

/// Every selected client's errors, observed whole (before any view filter), each one's
/// memo entry replaced by what was seen.
fn observe<'w>(
    ctx: &Context,
    world: &'w World,
    memo: &mut ErrorsMemo,
    acks: &ErrorsAck,
    now: Timestamp,
    warnings: &mut Vec<Warning>,
) -> Result<Vec<Seen<'w>>> {
    let tz = TimeZone::system();
    let mut budget = ERRORS_MAX_TOTAL_BYTES;
    let mut seen = Vec::new();
    for d in world.select_many(ctx)? {
        let t = &d.target;
        let client = ClientPaths::new(&t.client_dir);
        let record = match t.key {
            Some(key) => {
                let loaded = load_record(&world.paths, &key)?;
                let warning = loaded.warning(&world.paths.target_record(&key));
                ctx.notes.warn_all(warning.as_slice());
                warnings.extend(warning);
                Some(loaded.value)
            }
            None => None,
        };
        let shared = world.sibling_records(t)?;
        let filed_as = t.key.map_or_else(|| t.id.clone(), |k| k.to_string());
        // An `Interface/AddOns` that is there and cannot be read is this client's failure,
        // never the run's (as `status` and `list` report it, omad-mvq1w): the other
        // clients are read as they are, and of this one nothing is read or remembered.
        let inventory =
            match inventory_shared(t, record.as_ref(), &shared, &world.table, Depth::Full) {
                Ok(inventory) => inventory,
                Err(err) => {
                    let warning = Warning::item(&err).about([t.id.clone()]);
                    ctx.notes.warn(warning.clone());
                    warnings.push(warning);
                    seen.push(Seen {
                        target: t,
                        filed_as,
                        client,
                        record,
                        observation: nothing_read(),
                        installed: Installed::of(&Inventory::unread()),
                        unread: Some(err),
                    });
                    continue;
                }
            };
        let owner = |folder: &str| owner_of(record.as_ref(), folder);
        let observation = read_target(
            &Observe {
                target: &t.id,
                client: &client,
                inventory: &inventory,
                owner: &owner,
                memo: memo.targets.get(&filed_as),
                ack: acks.targets.get(&filed_as),
                now,
                tz: &tz,
            },
            &mut budget,
        );
        // Without the ledger's projection: links carried over where a file is unchanged.
        // `run` projects them under the evidence lock when it has the ledger.
        let fresh = target_memo(&observation, memo.targets.get(&filed_as), None);
        memo.targets.insert(filed_as.clone(), fresh);
        ctx.notes.warn_all(&observation.warnings);
        warnings.extend(observation.warnings.iter().cloned());
        seen.push(Seen {
            target: t,
            filed_as,
            client,
            record,
            observation,
            installed: Installed::of(&inventory),
            unread: None,
        });
    }
    Ok(seen)
}

/// The managed addon whose record lists `folder`.
pub(crate) fn owner_of(record: Option<&TargetRecord>, folder: &str) -> Option<String> {
    let key = folder.to_ascii_lowercase();
    record?
        .addons
        .values()
        .find(|a| a.folders.iter().any(|f| f.key() == key))
        .map(|a| a.name.clone())
}

/// A managed addon's version and what the release memo says is newest.
fn latest_of(
    remembered: &Remembered,
    target: &Target,
    record: Option<&TargetRecord>,
    table: &crate::rules::RulesTable,
    addon: &str,
    clock: &AutoClock,
) -> Option<(String, Latest)> {
    let record = record?;
    let a = record.addons.get(&TargetRecord::addon_key(addon))?;
    let rows = remembered.statuses(target, record, table);
    let status = rows
        .iter()
        .find(|r| r.addon.eq_ignore_ascii_case(addon))
        .map(|r| &r.status);
    Some((
        a.version.clone(),
        super::list::latest_of(status, &a.r#ref, clock),
    ))
}

/// The view's filters, and what it accumulates across targets.
struct View<'a> {
    since: Option<jiff::Timestamp>,
    addon: Option<&'a str>,
    limit: usize,
    received: bool,
    raw_details: bool,
    check: bool,
    verbose: bool,
    /// Where BugGrabber comes from on each client (M3-D16).
    catalog: &'a Catalog,
    commands: Vec<CommandHint>,
    failure: Option<Error>,
}

/// Where an entry falls against `--since`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Since {
    Matched,
    Uncertain,
    NoTime,
    Before,
}

impl View<'_> {
    fn chosen(&self, e: &Observed) -> bool {
        self.addon.is_none_or(|addon| {
            e.name.eq_ignore_ascii_case(addon)
                || e.folder
                    .as_deref()
                    .is_some_and(|f| f.eq_ignore_ascii_case(addon))
        })
    }

    fn since(&self, e: &Observed) -> Since {
        let Some(cutoff) = self.since else {
            return Since::Matched;
        };
        match e.evidence.at_or_after(cutoff) {
            Tri::Yes => Since::Matched,
            Tri::No => Since::Before,
            Tri::Uncertain if e.evidence.at.is_some() => Since::Uncertain,
            Tri::Uncertain => Since::NoTime,
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one client's view threads its observation, ledger, names, release memo and ways back; a struct would only rename them"
    )]
    fn target(
        &mut self,
        t: &Target,
        filed_as: &str,
        observation: &Observation,
        latest: &dyn Fn(&str) -> Option<(String, Latest)>,
        names: &WtfPathRedactor,
        known: ClientLedger<'_>,
        remedies: &Remedies<'_>,
    ) -> ErrorsTarget {
        let local: Vec<&Observed> = observation.local().collect();
        let chosen: Vec<&Observed> = local.iter().copied().filter(|e| self.chosen(e)).collect();
        let placed: Vec<(&Observed, Since)> = chosen.iter().map(|e| (*e, self.since(e))).collect();
        let matched: Vec<&Observed> = placed
            .iter()
            .filter(|(_, s)| *s == Since::Matched)
            .map(|(e, _)| *e)
            .collect();
        let count = |which: Since| placed.iter().filter(|(_, s)| *s == which).count();
        let mut groups = group(&matched);
        groups.truncate(self.limit);
        if self.received {
            let received: Vec<&Observed> = observation
                .received()
                .filter(|e| self.chosen(e))
                .filter(|e| self.since(e) != Since::Before)
                .collect();
            let mut received = group(&received);
            received.truncate(self.limit);
            groups.extend(received);
        }
        let shown = groups
            .iter()
            .filter(|g| g.origin == Origin::Local)
            .map(|g| g.entries)
            .sum();
        let new_local = local.iter().filter(|e| e.new).count();
        // The check: new errors among those the selection keeps (an uncertain time
        // counts, M3-D22), or a read it cannot certify; never `--limit`.
        if self.check && self.failure.is_none() {
            let new_selected = placed
                .iter()
                .filter(|(e, s)| {
                    e.new && matches!(s, Since::Matched | Since::Uncertain | Since::NoTime)
                })
                .count();
            let fix = Suggestion::command(["omaddons", "errors", "-t", t.id.as_str()]);
            if !observation.complete() {
                self.failure = Some(
                    Error::new(
                        ErrorCode::CheckFailed,
                        format!("{}: BugGrabber's data could not be read completely", t.id),
                        fix,
                    )
                    .details(serde_json::json!({"reason": "incomplete", "target": t.id})),
                );
            } else if new_selected > 0 {
                self.failure = Some(
                    Error::new(
                        ErrorCode::CheckFailed,
                        format!(
                            "{} has {new_selected} new Lua {}",
                            t.id,
                            plural(new_selected, "error", "errors")
                        ),
                        fix,
                    )
                    .details(serde_json::json!({"reason": "new_errors", "target": t.id})),
                );
            }
        }
        let addons: Vec<AddonInfo> = groups
            .iter()
            .map(|g| self.addon_info(g, observation, latest, names, known, remedies))
            .collect();
        // The ways back of the client's strongest link come first (design 7.4.1): the
        // higher grade, then the newer change. Each link keeps its own; only this one is
        // copied here, so eight broken addons do not print eight rollbacks.
        let links = || {
            addons
                .iter()
                .flat_map(|a| &a.errors)
                .filter_map(|e| e.after_change.as_ref())
                .filter(|l| !l.commands.is_empty())
        };
        let strongest = links()
            .filter(|l| !offers_again(l))
            .max_by_key(|l| (grade(l.confidence), l.at));
        let mut updated_by_link: Option<&str> = None;
        if let Some(link) = strongest {
            // Not its rejection, which is about this one link and no way back.
            for c in link.commands.iter().filter(|c| is_way_back(c)) {
                if c.action() == Action::Update {
                    updated_by_link = link.changed.first().map(|c| c.addon.as_str());
                }
                self.commands.push(c.clone());
            }
        }
        // A release gone back from in vain is no way back, so it never stands in for one:
        // each is offered again after it, once.
        for c in links()
            .filter(|l| offers_again(l))
            .flat_map(|l| &l.commands)
            .filter(|c| is_way_back(c))
        {
            if !self.commands.contains(c) {
                self.commands.push(c.clone());
            }
        }
        // Updates that may fix new errors: managed addons with new local errors and a
        // newer release known (received errors never count), but the one the link's own
        // update names already.
        let mut to_update: Vec<String> = Vec::new();
        for g in group(&chosen) {
            if g.managed
                && g.new > 0
                && let Some((_, l)) = latest(&g.name)
                && l.status == StatusKind::UpdateAvailable
                && !to_update.iter().any(|u| u.eq_ignore_ascii_case(&g.name))
                && !updated_by_link.is_some_and(|u| u.eq_ignore_ascii_case(&g.name))
            {
                to_update.push(g.name.clone());
            }
        }
        if !to_update.is_empty() {
            let argv =
                crate::cli::with_operands(&["omaddons", "update"], &to_update, &["-t", &t.id]);
            self.commands.push(CommandHint::new(Action::Update, argv));
        }
        // A dismissal acknowledges only databases read whole: offered when it would clear
        // something.
        let dismissable = local.iter().any(|e| {
            e.new
                && observation
                    .databases
                    .get(e.database)
                    .is_some_and(|db| db.state.complete())
        });
        if dismissable {
            self.commands.push(CommandHint::new(
                Action::DismissErrors,
                ["omaddons", "errors", "dismiss", "-t", t.id.as_str()],
            ));
        }
        // Without BugGrabber: the catalog's build for this client, or none known (never
        // another family's). Not on the strength of a folder that was not looked into
        // (omad-lt1c6): a database may be behind it.
        let mut capture_note = None;
        if observation.capture == Capture::None && observation.skipped.unlistable == 0 {
            if self.catalog.resolve("buggrabber", Some(t.family)).is_some() {
                self.commands.push(CommandHint::new(
                    Action::InstallBuggrabber,
                    ["omaddons", "install", "buggrabber", "-t", t.id.as_str()],
                ));
            } else {
                capture_note = Some(NO_BUGGRABBER_BUILD.to_owned());
            }
        }
        let dismiss = DismissInfo {
            precondition: of_dismiss(&[DismissPart {
                key: t.key,
                filed_as,
                observation,
            }])
            .token(),
            databases: observation
                .databases
                .iter()
                .filter(|d| d.state.complete())
                .count(),
        };
        let dismissed = observation
            .databases
            .iter()
            .filter_map(|d| d.acknowledged.map(|a| a.acked_at))
            .max();
        let databases = observation
            .databases
            .iter()
            .map(|db| DatabaseInfo {
                id: db.id.clone(),
                account: format!("account {}", db.account),
                provider: db.provider.clone(),
                shape: db.shape,
                session: db.session,
                state: db.state,
                baseline: db.baseline,
                acknowledged: db.acknowledged.map(|a| a.acked_session),
                path: self.verbose.then(|| names.rel(&db.path)),
            })
            .collect();
        ErrorsTarget {
            target: TargetRef {
                id: t.id.clone(),
                key: t.key,
            },
            addons_unreadable: false,
            capture: match observation.capture {
                Capture::BugGrabber => CaptureState::Buggrabber,
                Capture::None => CaptureState::None,
            },
            capture_note,
            coverage: match observation.coverage {
                Coverage::Complete => CoverageState::Complete,
                Coverage::Truncated { .. } => CoverageState::Truncated,
            },
            files: Files {
                read: observation
                    .databases
                    .iter()
                    .filter(|d| d.state == ReadState::Complete)
                    .count(),
                // Every account folder examined, `SavedVariables/` or not.
                accounts: observation.accounts,
                partial: observation
                    .databases
                    .iter()
                    .filter(|d| d.state != ReadState::Complete)
                    .count(),
                skipped: SkippedDirs {
                    symlinked: observation.skipped.symlinked,
                    two_spellings: observation.skipped.two_spellings,
                    unlistable: observation.skipped.unlistable,
                },
            },
            databases,
            summary: TargetSummary {
                entries: local.len(),
                occurrences: local.iter().map(|e| u64::from(e.entry.counter)).sum(),
                addons: group(&local).len(),
                new: new_local,
                matched: matched.len(),
                shown,
                uncertain: count(Since::Uncertain),
                no_time: count(Since::NoTime),
                received: observation.received().count(),
            },
            addons,
            dismiss,
            dismissed_at: dismissed,
        }
    }

    /// The entry of a client whose `Interface/AddOns` could not be read (omad-a6hhf):
    /// nothing of it was read, so the entry counts nothing, offers nothing (no BugGrabber
    /// to install, nothing to dismiss) and says why (`addons_unreadable`). `--check`
    /// fails on it, with the error's own fix: a client that was not read cannot be
    /// certified free of new errors.
    fn unread(
        &mut self,
        t: &Target,
        filed_as: &str,
        observation: &Observation,
        err: &Error,
    ) -> ErrorsTarget {
        if self.check && self.failure.is_none() {
            self.failure = Some(
                Error::new(
                    ErrorCode::CheckFailed,
                    format!(
                        "{} addons cannot be read, so its Lua errors were not read: {}",
                        crate::output::possessive(&t.id),
                        err.message
                    ),
                    err.fix.clone(),
                )
                .details(serde_json::json!({"reason": "incomplete", "target": t.id})),
            );
        }
        ErrorsTarget {
            target: TargetRef {
                id: t.id.clone(),
                key: t.key,
            },
            addons_unreadable: true,
            capture: CaptureState::None,
            capture_note: None,
            coverage: CoverageState::Complete,
            files: Files {
                read: 0,
                accounts: 0,
                partial: 0,
                skipped: SkippedDirs {
                    symlinked: 0,
                    two_spellings: 0,
                    unlistable: 0,
                },
            },
            databases: Vec::new(),
            summary: TargetSummary {
                entries: 0,
                occurrences: 0,
                addons: 0,
                new: 0,
                matched: 0,
                shown: 0,
                uncertain: 0,
                no_time: 0,
                received: 0,
            },
            addons: Vec::new(),
            dismiss: DismissInfo {
                precondition: of_dismiss(&[DismissPart {
                    key: t.key,
                    filed_as,
                    observation,
                }])
                .token(),
                databases: 0,
            },
            dismissed_at: None,
        }
    }

    fn addon_info(
        &self,
        g: &AddonErrors<'_>,
        observation: &Observation,
        latest: &dyn Fn(&str) -> Option<(String, Latest)>,
        names: &WtfPathRedactor,
        known: ClientLedger<'_>,
        remedies: &Remedies<'_>,
    ) -> AddonInfo {
        // Errors other players sent are never behind an update hint.
        let local = g.managed && g.origin == Origin::Local;
        // What the memo says is newest, for any addon a link names (the shadowing below is
        // this addon's own).
        let newest_of = latest;
        let (version, latest) = match local.then(|| latest(&g.name)).flatten() {
            Some((version, latest)) => (Some(version), Some(latest)),
            None => (None, None),
        };
        // The change before a local error, only through its exact fingerprint (7.1.2).
        let link_of = |e: &Observed| match e.entry.origin {
            Origin::Local => observation
                .databases
                .get(e.database)
                .map_or((None, None), |db| {
                    known.after_change(&db_key(&db.path), &e.fingerprint)
                }),
            Origin::Received => (None, None),
        };
        // Among all of the addon's new errors, shown or not: the higher grade, then the
        // newer change.
        let brief = g
            .errors
            .iter()
            .filter(|e| e.new)
            .filter_map(|e| link_of(e.shown).0?.brief(&g.name))
            .max_by_key(|b| (grade(b.confidence), b.at));
        AddonInfo {
            addon: g.name.clone(),
            managed: g.managed,
            folders: g.folders.clone(),
            kind: g.kind,
            origin: g.origin,
            version,
            latest,
            count: g.count,
            new: g.new,
            entries: g.entries,
            last_seen: shown_time(g.last_seen),
            // New first, then the most frequent (`group`'s order); `entries` counts all.
            errors: g
                .errors
                .iter()
                .take(ERRORS_SHOWN_PER_ADDON)
                .filter_map(|e| {
                    let entry = &e.shown.entry;
                    // Observing gives each error the index of the database it read it
                    // from, so one is always there.
                    let db = observation.databases.get(e.shown.database)?;
                    // A taint report's text shows only when it named a folder installed
                    // here: attribution looked it up, and blamed it by that report.
                    let attribution = &e.shown.attribution;
                    let tainted_here = |_: &str| {
                        attribution.method == Method::Taint
                            && matches!(attribution.target, Attributed::Addon(_))
                    };
                    let strict = strict_message_on(
                        &entry.message,
                        db.shape == DbShape::Legacy,
                        &tainted_here,
                    );
                    let mut link = link_of(e.shown);
                    // Each qualifying link carries its own ways back (design 7.4.1).
                    if let Some(after) = link.0.as_mut() {
                        remedies.fill(after, &e.shown.fingerprint, e.new, newest_of, &|| {
                            known.recurrence(
                                &db_key(&db.path),
                                &e.shown.fingerprint,
                                observation,
                                e.shown.database,
                            )
                        });
                    }
                    // r152 keeps its frames in the message, after the first line; a
                    // warning embeds them after `Stack:`, as attribution reads them.
                    let own = entry.stack.as_deref().filter(|s| !s.trim().is_empty());
                    let stack = match (own, db.shape) {
                        (Some(stack), _) => stack,
                        (None, DbShape::Legacy) => {
                            entry.message.split_once('\n').map_or("", |(_, rest)| rest)
                        }
                        (None, DbShape::Modern) => entry
                            .message
                            .split_once("|cffffd200Stack:|r")
                            .map_or("", |(_, rest)| rest),
                    };
                    Some(ErrorInfo {
                        fingerprint: e.shown.fingerprint.clone(),
                        database: db.id.clone(),
                        origin: entry.origin,
                        message_kind: strict.kind,
                        message_chars: (strict.kind == MessageKind::Custom).then_some(strict.chars),
                        message: strict.text,
                        location: strict.location,
                        attribution: AttributionInfo {
                            method: e.shown.attribution.method,
                            confidence: e.shown.attribution.confidence,
                        },
                        stack: strict_frames(stack, self.verbose),
                        count: e.count,
                        sessions: e.sessions.len(),
                        new: e.new,
                        last_seen: shown_time(e.last_seen),
                        entry_type: entry.entry_type,
                        raw: self.raw_details.then(|| {
                            let raw = raw_details(entry, db.shape == DbShape::Legacy, names);
                            RawInfo {
                                message: raw.message,
                                stack: raw.stack,
                                locals: raw.locals,
                                chunks: raw.chunks,
                            }
                        }),
                        // Errors other players sent are never sighted: omaddons never
                        // vouches for when one began.
                        first_seen: match entry.origin {
                            Origin::Local => known.first_seen(
                                &db_key(&db.path),
                                errors_ledger::proved(observation, e.shown.database),
                                &e.shown.fingerprint,
                                &family_key(&entry.message),
                            ),
                            Origin::Received => {
                                errors_ledger::unknown(FirstSeenReason::AbsenceUnproven)
                            }
                        },
                        after_change: link.0,
                        judgment: link.1,
                    })
                })
                .collect(),
            after_change: brief,
        }
    }
}
