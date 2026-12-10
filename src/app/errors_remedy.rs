//! The ways back from the change before a new error (regression guard, design 7.4.1,
//! RG-40). A link without a way back is a diagnosis without a treatment, so a qualifying
//! link carries the commands that act on it, and the command stays true to the link it
//! came from: the rollback names the transaction it goes back from (`skip --back --tx`),
//! and refuses if the addon has moved on since.
//!
//! A link qualifies when it is `current`, `high` or `medium`, on an error that is new,
//! and its first changed addon is still at the release that change left it at. A `low`
//! link never gets one (decision RG-D9): a weak link is not a reason to change anything.
//! A link that carries one carries last the command for whoever knows better: that this
//! change is not to blame (`errors reject`, RG-80).

use std::cell::OnceCell;
use std::path::Path;

use crate::app::errors::{AfterChange, LinkState};
use crate::app::errors_ledger::still_installed;
use crate::app::history_items::others_of;
use crate::app::list::Latest;
use crate::contract::actions::Action;
use crate::engine::blobs::BlobCache;
use crate::engine::plan::{Restorable, restorable};
use crate::error::CommandHint;
use crate::errors::attribute::Confidence;
use crate::errors::ledger::ChangeMark;
use crate::model::{InstalledRelease, TransitionChange, TxId};
use crate::resolve::updates::StatusKind;
use crate::state::history::{HistoryEntry, HistoryFilter};
use crate::state::paths::{ClientPaths, Paths};
use crate::state::records::TargetRecord;

/// One way back, in the order they are offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// A release newer than the one the change installed: the author's fix first.
    Update,
    /// The one addon back to the files installed before the change.
    Rollback,
    /// The whole transaction undone, which its snapshot can do.
    Undo,
}

/// What the ways back from one link are decided from (design 7.4.1's table).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    /// A release newer than the one the change installed is available for the addon.
    pub newer: bool,
    /// What the change did to the addon: `updated`, `installed` (nothing before it), or
    /// `reverted` (the change was itself an undo).
    pub change: TransitionChange,
    /// Whether the files before can be had again exactly (`No` when there were none).
    pub restorable: Restorable,
    /// Whether the transaction could be undone now.
    pub undoable: bool,
}

/// The ways back, best first (design 7.4.1): `update` when a newer release is out; then
/// the rollback of an update whose earlier files can be had, from wherever they can; else
/// the transaction's undo while it can run (an update whose files are gone, a first
/// install, or an undo, whose own undo is the redo); else nothing more.
pub fn decide(f: Facts) -> Vec<Step> {
    let mut steps = Vec::new();
    if f.newer {
        steps.push(Step::Update);
    }
    match f.change {
        TransitionChange::Updated if f.restorable.can() => steps.push(Step::Rollback),
        TransitionChange::Updated | TransitionChange::Installed | TransitionChange::Reverted
            if f.undoable =>
        {
            steps.push(Step::Undo);
        }
        _ => {}
    }
    steps
}

/// Whether `link`, on an error that is `new` or not, may carry a way back at all.
pub fn qualifies(link: &AfterChange, new: bool) -> bool {
    new && link.state == LinkState::Current
        && matches!(link.confidence, Confidence::High | Confidence::Medium)
        && link.changed.first().is_some_and(|c| c.still_installed)
}

/// Whether `link`, on an error that is `new` or not, may say that going back did not help
/// (RG-42): as [`qualifies`], but its first changed addon has moved on.
fn moved_on(link: &AfterChange, new: bool) -> bool {
    new && link.state == LinkState::Current
        && matches!(link.confidence, Confidence::High | Confidence::Medium)
        && link.changed.first().is_some_and(|c| !c.still_installed)
}

/// What this read and the ledger show of an error since its change (RG-42): the marks of
/// the changes made while its database was the one it appeared in, and the newest session
/// that one of its appearance's errors occurred in, as the file has it now.
#[derive(Debug, Clone)]
pub struct Recurrence<'a> {
    pub marks: Vec<&'a ChangeMark>,
    pub session: u32,
}

/// The rollback of `link`'s change that did not help (RG-42, design 7.4.2): its
/// transaction, when all four hold.
///
/// 1. It is later, and took the link's first addon from the release the change left it at
///    to the one before, by the release keys.
/// 2. The addon is still where it left it, and the mark that passes over the release gone
///    back from is its own.
/// 3. omaddons looked at the error's database at that rollback: a settled look, its
///    session and whether the client ran both known.
/// 4. The error occurred in a session that began after it, so one that loaded the earlier
///    release from its start: at least the session after the one looked at, and one more
///    when the client was running.
///
/// It counts against the link and proves nothing: the error may have two causes, and
/// settings the newer release rewrote may still be in place.
fn recurred(
    link: &AfterChange,
    record: &TargetRecord,
    history: &[HistoryEntry],
    again: &Recurrence<'_>,
) -> Option<TxId> {
    let changed = link.changed.first()?;
    let before = changed.from_release.as_ref()?;
    let left = changed.to_release.as_ref()?;
    let addon = record
        .addons
        .get(&TargetRecord::addon_key(&changed.addon))?;
    let skipped = addon
        .skipped_releases
        .iter()
        .find(|s| s.release.as_ref() == Some(left))?;
    let rollback = history
        .iter()
        .find(|e| e.tx == skipped.tx && e.at > link.at)?;
    let back = rollback
        .transitions
        .iter()
        .find(|t| t.addon.eq_ignore_ascii_case(&changed.addon))?;
    let key = |r: &'_ Option<InstalledRelease>| r.as_ref().and_then(|r| r.release.clone());
    if key(&back.from).as_ref() != Some(left)
        || key(&back.to).as_ref() != Some(before)
        || !still_installed(Some(record), back, rollback.tx)
    {
        return None;
    }
    let run = rollback.run?;
    let mark = again.marks.iter().find(|m| m.run == run && m.settled)?;
    let first = mark.session?.checked_add(1 + u32::from(mark.running?))?;
    (again.session >= first).then_some(rollback.tx)
}

/// What one client's ways back are worked out against. History is read once, and only
/// when a link needs to know whether its transaction can be undone, or was gone back from.
pub struct Remedies<'a> {
    paths: &'a Paths,
    client_dir: &'a Path,
    target: &'a str,
    record: Option<&'a TargetRecord>,
    blobs: BlobCache,
    history: OnceCell<Option<Vec<HistoryEntry>>>,
}

impl<'a> Remedies<'a> {
    pub fn new(
        paths: &'a Paths,
        client_dir: &'a Path,
        target: &'a str,
        record: Option<&'a TargetRecord>,
    ) -> Self {
        Self {
            paths,
            client_dir,
            target,
            record,
            blobs: BlobCache::new(paths),
            history: OnceCell::new(),
        }
    }

    /// Every readable line of history; `None` when it cannot be read, so nothing is
    /// offered that needs it.
    fn history(&self) -> Option<&[HistoryEntry]> {
        self.history
            .get_or_init(|| {
                crate::state::history::read(self.paths, &HistoryFilter::default())
                    .ok()
                    .map(|read| read.entries)
            })
            .as_deref()
    }

    /// Whether `tx` could be undone now, and the other addons its undo would move back.
    fn undo_of(&self, tx: TxId, addon: &str) -> (bool, Vec<String>) {
        let Some(entries) = self.history() else {
            return (false, Vec::new());
        };
        let Some((at, entry)) = entries.iter().enumerate().find(|(_, e)| e.tx == tx) else {
            return (false, Vec::new());
        };
        let undoable = crate::engine::undo::undoable_now(self.paths, self.client_dir, entries, at);
        (undoable, others_of(entry, addon))
    }

    /// Whether the snapshot of `tx` still holds `addon` at `release`, the one it had
    /// before that change (RG-81).
    fn kept(&self, tx: TxId, addon: &str, release: &InstalledRelease) -> bool {
        let client = ClientPaths::new(self.client_dir);
        self.record.is_some_and(|record| {
            crate::engine::kept::kept(self.paths, &client, &record.key, &tx, addon, release)
                .is_some()
        })
    }

    /// Fills `link.commands` (and `link.undo_also`) with its ways back
    /// ([`Self::ways_back`]), then, when it has any, with the command that says the change
    /// is not to blame for the error `fingerprint` (RG-80): a link that offers nothing is
    /// in nobody's way.
    pub fn fill(
        &self,
        link: &mut AfterChange,
        fingerprint: &str,
        new: bool,
        latest: &dyn Fn(&str) -> Option<(String, Latest)>,
        again: &dyn Fn() -> Option<Recurrence<'a>>,
    ) {
        self.ways_back(link, new, latest, again);
        if !link.commands.is_empty() {
            let reject = reject(fingerprint, link.tx, self.target);
            link.commands.push(reject);
        }
    }

    /// Fills `link.commands` (and `link.undo_also`) with its ways back, best first;
    /// nothing when it does not qualify (`new`: the error is new). `latest` is what the
    /// release memo says is newest for an addon. A link gone back from already, whose
    /// error came back all the same (`again`), gets the one command that offers its
    /// release again.
    fn ways_back(
        &self,
        link: &mut AfterChange,
        new: bool,
        latest: &dyn Fn(&str) -> Option<(String, Latest)>,
        again: &dyn Fn() -> Option<Recurrence<'a>>,
    ) {
        link.commands.clear();
        if moved_on(link, new) {
            let rollback = again().and_then(|a| recurred(link, self.record?, self.history()?, &a));
            link.commands
                .extend(rollback.map(|tx| offer_again(tx, self.target)));
            return;
        }
        if !qualifies(link, new) {
            return;
        }
        let Some(changed) = link.changed.first() else {
            return;
        };
        let Some(a) = self
            .record
            .and_then(|r| r.addons.get(&TargetRecord::addon_key(&changed.addon)))
        else {
            return;
        };
        let newer = latest(&a.name).is_some_and(|(_, l)| l.status == StatusKind::UpdateAvailable);
        let restorable = changed
            .from_artifact
            .as_ref()
            .filter(|_| changed.change == TransitionChange::Updated)
            .map_or(Restorable::No, |from| {
                restorable(&a.r#ref, from, &self.blobs, || {
                    self.kept(link.tx, &a.name, from)
                })
            });
        // History is read only when the undo is what would be offered.
        let (undoable, others) = if restorable.can() {
            (false, Vec::new())
        } else {
            self.undo_of(link.tx, &a.name)
        };
        let steps = decide(Facts {
            newer,
            change: changed.change,
            restorable,
            undoable,
        });
        link.commands = steps
            .iter()
            .map(|step| way_back(*step, &a.name, link.tx, self.target))
            .collect();
        link.undo_also = if steps.contains(&Step::Undo) {
            others
        } else {
            Vec::new()
        };
    }
}

/// The command that takes `step` for `addon` on `target`, back from `tx`: `update <addon>`,
/// `skip <addon> --back --tx <tx>` or `undo <tx>`. An addon named like a flag (`-Foo`)
/// comes last, after `--`.
fn way_back(step: Step, addon: &str, tx: TxId, target: &str) -> CommandHint {
    let tx = tx.to_string();
    let with_addon =
        |path: &[&str], flags: &[&str]| crate::cli::with_operands(path, &[addon], flags);
    match step {
        Step::Update => CommandHint::new(
            Action::Update,
            with_addon(&["omaddons", "update"], &["-t", target]),
        ),
        Step::Rollback => CommandHint::new(
            Action::Rollback,
            with_addon(
                &["omaddons", "skip"],
                &["--back", "--tx", &tx, "-t", target],
            ),
        ),
        Step::Undo => CommandHint::new(Action::Undo, ["omaddons", "undo", tx.as_str()]),
    }
}

/// The command that says `tx` is not to blame for the error `fingerprint` on `target`
/// (RG-80): `errors reject <fingerprint> --tx <tx>`. It changes nothing installed.
fn reject(fingerprint: &str, tx: TxId, target: &str) -> CommandHint {
    let tx = tx.to_string();
    let argv = crate::cli::with_operands(
        &["omaddons", "errors", "reject"],
        &[fingerprint],
        &["--tx", tx.as_str(), "-t", target],
    );
    CommandHint::new(Action::RejectLink, argv)
}

/// The command that clears the marks the rollback `tx` made on `target`, and no others:
/// `unskip --tx <tx>`.
fn offer_again(tx: TxId, target: &str) -> CommandHint {
    CommandHint::new(
        Action::Unskip,
        [
            "omaddons",
            "unskip",
            "--tx",
            tx.to_string().as_str(),
            "-t",
            target,
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::errors::ChangedNow;
    use crate::errors::suspect::{Evidence, Relation};
    use crate::model::{
        Actor, AddonRecord, ReleaseKey, ReleaseTransition, SkipOrigin, SkippedRelease, TxKind,
    };

    /// A link of `confidence` in `state`, its first addon still installed or not.
    fn link(confidence: Confidence, state: LinkState, still_installed: bool) -> AfterChange {
        AfterChange {
            tx: TxId::new(),
            run: None,
            kind: TxKind::Update,
            at: jiff::Timestamp::UNIX_EPOCH,
            actor: Actor::Human,
            relation: Relation::Own,
            confidence,
            state,
            algorithm: 1,
            judged_at: jiff::Timestamp::UNIX_EPOCH,
            changed: vec![ChangedNow {
                addon: "Foo".to_owned(),
                change: TransitionChange::Updated,
                from_version: Some("1".to_owned()),
                to_version: Some("2".to_owned()),
                from_release: None,
                to_release: None,
                still_installed,
                from_artifact: None,
            }],
            evidence: Evidence {
                gap_s: 0,
                exact: false,
                same_session: Some(false),
                clean_sessions: Some(0),
                client_update: None,
                other_changes: 0,
                unknowns: Vec::new(),
            },
            commands: Vec::new(),
            undo_also: Vec::new(),
            rejected_at: None,
        }
    }

    /// Only a `current` `high` or `medium` link on a new error, its addon still at the
    /// release the change installed, qualifies: every combination of the four.
    #[test]
    fn a_link_qualifies_only_when_strong_current_new_and_still_installed() {
        use Confidence::{High, Low, Medium};
        use LinkState::{Current, DatabaseReplaced, Expired};
        for confidence in [High, Medium, Low] {
            for state in [Current, Expired, DatabaseReplaced] {
                for new in [false, true] {
                    for still in [false, true] {
                        let strong = new && state == Current && confidence != Low;
                        let link = link(confidence, state, still);
                        assert_eq!(
                            (qualifies(&link, new), moved_on(&link, new)),
                            (strong && still, strong && !still),
                            "{confidence:?} {state:?} new={new} still={still}"
                        );
                    }
                }
            }
        }
        let mut none = link(High, Current, true);
        none.changed.clear();
        assert!(!qualifies(&none, true), "a link that names no addon");
        assert!(!moved_on(&none, true), "a link that names no addon");
    }

    /// Foo's record at `version`, installed by `tx`.
    fn foo(version: &str, tx: TxId) -> AddonRecord {
        AddonRecord {
            r#ref: "gh:o/foo".parse().unwrap(),
            name: "Foo".into(),
            version: version.into(),
            version_confidence: crate::model::VersionConfidence::Release,
            release_id: Some(format!("gh:o/foo@{version}")),
            channel: crate::model::Channel::Stable,
            pinned: false,
            reason: crate::model::AddonReason::Explicit,
            required_by: vec![],
            folders: vec![crate::model::FolderName::new("Foo").unwrap()],
            state: crate::model::AddonState::Ok,
            installed_at: at(0),
            tx_id: tx,
            blob_sha256: None,
            revision: None,
            left_out: Vec::new(),
            any_flavor: false,
            skipped_releases: Vec::new(),
        }
    }

    fn at(seconds: i64) -> jiff::Timestamp {
        jiff::Timestamp::from_second(seconds).unwrap()
    }

    /// What `recurred` decides from, with every condition of design 7.4.2 met: Foo's
    /// update 1 → 2 (the link, at 100), gone back from at 200 with the client closed,
    /// session 5 in the file; the error is in session 6.
    struct Scene {
        link: AfterChange,
        record: TargetRecord,
        history: Vec<HistoryEntry>,
        mark: ChangeMark,
        session: u32,
    }

    impl Scene {
        fn new() -> Self {
            let (change, back, run) = (TxId::new(), TxId::new(), crate::model::RunId::new());
            let (one, two) = (foo("1", change), foo("2", change));
            let mut link = link(Confidence::High, LinkState::Current, false);
            link.tx = change;
            link.at = at(100);
            link.changed[0].from_release = ReleaseKey::of_record(&one);
            link.changed[0].to_release = ReleaseKey::of_record(&two);
            let mut now = foo("1", back);
            now.skipped_releases = vec![SkippedRelease {
                at: at(200),
                tx: back,
                ..SkippedRelease::pending(
                    ReleaseKey::of_record(&two),
                    "2".to_owned(),
                    SkipOrigin::Rollback,
                )
            }];
            let key = "01JB8Q2V9W0000000000000000";
            let mut record = TargetRecord::empty(key.parse().unwrap());
            record.addons.insert(TargetRecord::addon_key("Foo"), now);
            let mut rollback: HistoryEntry = serde_json::from_value(serde_json::json!({
                "schema_version": crate::state::history::CURRENT, "tx": back, "kind": "skip",
                "at": at(200).to_string(), "target": key, "actor": "human",
                "argv": ["omaddons"], "ops": [], "result": "committed", "run": run,
            }))
            .unwrap();
            rollback.transitions = vec![ReleaseTransition {
                addon: "Foo".to_owned(),
                change: TransitionChange::Updated,
                from: Some(InstalledRelease::of(&two)),
                to: Some(InstalledRelease::of(&one)),
            }];
            Self {
                link,
                record,
                history: vec![rollback],
                mark: ChangeMark {
                    run,
                    at: at(199),
                    generation: crate::errors::ledger::DbGeneration("g".to_owned()),
                    stamp: "s".to_owned(),
                    session: Some(5),
                    running: Some(false),
                    settled: true,
                },
                session: 6,
            }
        }

        fn foo(&mut self) -> &mut AddonRecord {
            self.record.addons.get_mut("foo").unwrap()
        }

        fn back(&mut self) -> &mut ReleaseTransition {
            &mut self.history[0].transitions[0]
        }

        fn recurred(&self) -> Option<TxId> {
            let again = Recurrence {
                marks: vec![&self.mark],
                session: self.session,
            };
            recurred(&self.link, &self.record, &self.history, &again)
        }
    }

    /// Design 7.4.2: the error came back after going back only when all four conditions
    /// hold, and then it names the rollback. Each row breaks or keeps one.
    #[test]
    fn going_back_did_not_help_only_when_all_four_conditions_hold() {
        type Edit = fn(&mut Scene);
        let cases: &[(&str, Edit, bool)] = &[
            ("all four hold", |_| {}, true),
            // 1. A later rollback of exactly this change.
            ("no such line", |s| s.history.clear(), false),
            (
                "a rollback from before the change",
                |s| s.history[0].at = at(100),
                false,
            ),
            (
                "it went back from another release",
                |s| s.back().from = Some(InstalledRelease::of(&foo("3", TxId::new()))),
                false,
            ),
            (
                "it went back to another release",
                |s| s.back().to = Some(InstalledRelease::of(&foo("0", TxId::new()))),
                false,
            ),
            ("it removed the addon", |s| s.back().to = None, false),
            (
                "it moved another addon",
                |s| s.back().addon = "Bar".to_owned(),
                false,
            ),
            (
                "a link whose release has no key",
                |s| s.link.changed[0].to_release = None,
                false,
            ),
            (
                "a link whose earlier release has no key",
                |s| s.link.changed[0].from_release = None,
                false,
            ),
            // 2. Still where it left the addon, with its own mark.
            (
                "the addon moved on since",
                |s| {
                    let skipped = s.foo().skipped_releases.clone();
                    *s.foo() = foo("3", TxId::new());
                    s.foo().skipped_releases = skipped;
                },
                false,
            ),
            (
                "the addon removed since",
                |s| s.record.addons.clear(),
                false,
            ),
            (
                "no mark: offered again already",
                |s| s.foo().skipped_releases.clear(),
                false,
            ),
            (
                "another transaction's mark",
                |s| s.foo().skipped_releases[0].tx = TxId::new(),
                false,
            ),
            (
                "a mark on another release",
                |s| {
                    s.foo().skipped_releases[0].release =
                        ReleaseKey::of_record(&foo("3", TxId::new()))
                },
                false,
            ),
            // 3. A settled look at the database at that rollback, all of it known.
            (
                "a line with no run to find its mark by",
                |s| s.history[0].run = None,
                false,
            ),
            (
                "a look at another change",
                |s| s.mark.run = crate::model::RunId::new(),
                false,
            ),
            (
                "a look that did not settle",
                |s| s.mark.settled = false,
                false,
            ),
            ("no session there", |s| s.mark.session = None, false),
            (
                "whether the client ran unknown",
                |s| s.mark.running = None,
                false,
            ),
            // 4. A session that loaded the earlier release from its start.
            ("the session looked at", |s| s.session = 5, false),
            ("a later one still", |s| s.session = 9, true),
            (
                "the one that was running, saved after it",
                |s| s.mark.running = Some(true),
                false,
            ),
            (
                "the one after the one that was running",
                |s| {
                    s.mark.running = Some(true);
                    s.session = 7;
                },
                true,
            ),
            (
                "a session number at its very end",
                |s| s.mark.session = Some(u32::MAX),
                false,
            ),
        ];
        for (case, edit, holds) in cases {
            let mut scene = Scene::new();
            edit(&mut scene);
            let want = holds.then(|| scene.history[0].tx);
            assert_eq!(scene.recurred(), want, "{case}");
        }
    }

    /// The one command it offers clears that rollback's marks on that client.
    #[test]
    fn offering_a_release_again_names_the_rollback() {
        use clap::Parser;

        use crate::cli::{Cli, Command};
        let tx = TxId::new();
        let got = offer_again(tx, "retail");
        assert_eq!((got.action(), got.destructive()), (Action::Unskip, false));
        assert_eq!(
            got.argv(),
            [
                "omaddons",
                "unskip",
                "--tx",
                &tx.to_string(),
                "-t",
                "retail"
            ]
        );
        match Cli::try_parse_from(got.argv()).map(|cli| cli.command) {
            Ok(Some(Command::Unskip(args))) => {
                assert_eq!((args.tx, args.addons), (Some(tx.to_string()), Vec::new()));
            }
            other => panic!("{other:?}"), // ubs:ignore — the test's own failure
        }
    }

    /// Design 7.4.1's table over every combination of its inputs.
    #[test]
    fn the_ways_back_follow_the_table() {
        use Restorable::{Cached, Fetchable, No, Snapshot};
        use Step::{Rollback, Undo, Update};
        use TransitionChange::{Installed, Removed, Reverted, Updated};
        for newer in [false, true] {
            for change in [Updated, Installed, Reverted, Removed] {
                for restorable in [Cached, Fetchable, Snapshot, No] {
                    for undoable in [false, true] {
                        let got = decide(Facts {
                            newer,
                            change,
                            restorable,
                            undoable,
                        });
                        let mut want = Vec::new();
                        if newer {
                            want.push(Update);
                        }
                        let can_restore = restorable != No;
                        match change {
                            Updated if can_restore => want.push(Rollback),
                            Updated | Installed | Reverted if undoable => want.push(Undo),
                            _ => {}
                        }
                        assert_eq!(got, want, "{newer} {change:?} {restorable:?} {undoable}");
                        // Update first, then at most one of the others.
                        assert!(got.iter().skip(1).all(|s| *s != Update));
                        assert!(got.iter().filter(|s| **s != Update).count() <= 1);
                    }
                }
            }
        }
        assert_eq!(
            decide(Facts {
                newer: false,
                change: Installed,
                restorable: Cached,
                undoable: false,
            }),
            [],
            "a first install has no files before it, however its archive is cached"
        );
    }

    /// Each way back parses as the command it names, acting on the addon: an ordinary name
    /// where it always stood, one like a flag after `--`.
    #[test]
    fn each_way_back_names_its_addon_as_the_parser_reads_it() {
        use clap::Parser;

        use crate::cli::{Cli, Command};
        let tx = TxId::new();
        let text = tx.to_string();
        let t = text.as_str();
        for (addon, update, rollback) in [
            (
                "Foo",
                vec!["omaddons", "update", "Foo", "-t", "retail"],
                vec![
                    "omaddons", "skip", "Foo", "--back", "--tx", t, "-t", "retail",
                ],
            ),
            (
                "-Foo",
                vec!["omaddons", "update", "-t", "retail", "--", "-Foo"],
                vec![
                    "omaddons", "skip", "--back", "--tx", t, "-t", "retail", "--", "-Foo",
                ],
            ),
            (
                "--all",
                vec!["omaddons", "update", "-t", "retail", "--", "--all"],
                vec![
                    "omaddons", "skip", "--back", "--tx", t, "-t", "retail", "--", "--all",
                ],
            ),
        ] {
            let got = way_back(Step::Update, addon, tx, "retail");
            assert_eq!(got.action(), Action::Update);
            assert_eq!(got.argv(), update);
            match Cli::try_parse_from(got.argv()).map(|cli| cli.command) {
                Ok(Some(Command::Update(args))) => {
                    assert_eq!((args.addons, args.all), (vec![addon.to_owned()], false));
                }
                other => panic!("{addon}: {other:?}"), // ubs:ignore — the test's own failure
            }
            let got = way_back(Step::Rollback, addon, tx, "retail");
            assert_eq!(got.action(), Action::Rollback);
            assert_eq!(got.argv(), rollback);
            match Cli::try_parse_from(got.argv()).map(|cli| cli.command) {
                Ok(Some(Command::Skip(args))) => {
                    assert_eq!((args.addons, args.back), (vec![addon.to_owned()], true));
                }
                other => panic!("{addon}: {other:?}"), // ubs:ignore — the test's own failure
            }
            let got = way_back(Step::Undo, addon, tx, "retail");
            assert_eq!(got.argv(), ["omaddons", "undo", t]);
        }
    }
}
