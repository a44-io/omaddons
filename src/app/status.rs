//! `omaddons status [-t T] [--cached] [--check]`: offline triage, the first call for
//! orientation (vision §5.8). Every target with its client, live running state, folder
//! classes and addon counts; unfinished transactions; what needs attention and the
//! commands that address it. Read-only: never writes, never takes the lock, no network.
//!
//! `--cached` (the widget's authority from M3) never scans: it re-stats the discovery
//! cache's roots, or without a cache parses only the registered roots and recommends a
//! full `omaddons status`. Running state is live either way. `--check` turns any
//! attention into exit 6 (`check_failed`) with the data still there.
//!
//! Lua errors (M3-D20): plain `status` reads BugGrabber's files as `errors` does;
//! `--cached` recounts the errors memo and only stats files to tell it is stale. Neither
//! writes the memo.
//!
//! Backups (M3-D37): both modes read each client's block from the backup inventory,
//! validated by listing, and never rebuild it; a client without a recent checkpoint is
//! offered `backup create` whatever `auto_backup` says.
//!
//! Issues (F8, M4-D29): the doctor's own detector loop over every `cached` row
//! (`--cached`) or every `cached` and `quick` row, on a view seeded with what `status`
//! read itself (its world, journals, lock, widget and drift), so nothing is discovered
//! or checked twice and `status` and `doctor` never disagree.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use schemars::JsonSchema;
use serde::Serialize;

use super::backups_status::{self, BackupSummary, UndoSnapshots};
use super::drift::{DriftItem, needs_reinstall, reinstall_hint};
use super::errors::CoverageState;
use super::errors_status::{self, TargetErrors};
use super::history::ChangeCounts;
use super::issues::{self, Issue, JOURNAL_ROWS, SeverityCounts, ids};
use super::remembered::Remembered;
use super::world::World;
use crate::backup::inventory;
use crate::cli::Context;
use crate::contract::actions::Action;
use crate::discover::DiscoveredTarget;
use crate::discover::cache::{CacheStats, DiscoveryMode};
use crate::discover::running::detect_running;
use crate::discover::shared::{SharedAddons, shared_addons};
use crate::doctor;
use crate::doctor::registry::Tier;
use crate::doctor::selection::{Selection, Skipped};
use crate::doctor::view::{DoctorView, Journals, Seed, ViewDiscovery, ViewOptions, read_record};
use crate::drift::{AddonDrift, DriftMode, DriftReport, DriftState};
use crate::engine::journal;
use crate::engine::plan::{primary_by_shape, primary_folder};
use crate::engine::retention::{self, RetentionLimits};
use crate::error::{CommandHint, Error, ErrorCode, Result, Suggestion, Warning, WarningCode};
use crate::errors::observe::{Observe, read_target};
use crate::errors::{ack, memo};
use crate::fsx::{LockState, probe_global};
use crate::inventory::{Counts, Depth, FolderClass, Inventory, folder_toc, inventory_shared};
use crate::limits::{DOCTOR_SCAN_MAX_ENTRIES, ERRORS_MAX_TOTAL_BYTES};
use crate::model::{Actor, AddonState, FolderName, Ref, RunId, Target, TargetKey, TxKind};
use crate::omarchy::status::{self as omarchy_status, WidgetInfo};
use crate::output::{Outcome, Style, table, trace};
use crate::politeness::DEFAULT_CHECK_INTERVAL;
use crate::resolve::adopt::{
    AdoptLookups, CandidateFolder, NoCatalog, Tier as AdoptTier, identify,
};
use crate::resolve::catalog::{Catalog, FolderRefs};
use crate::resolve::updates::{AutoClock, StatusKind, UncheckedReason, UpdateStatus};
use crate::rules::{ClientVersion, Family, InstallKind, ModeName, RulesTable, TargetKind};
use crate::sources::github_token::{GithubToken, TokenSource};
use crate::state::history::{
    self, ChainEnd, HistoryEntry, HistoryFilter, HistoryRead, OriginalChange, Reach,
};
use crate::state::history_tail::{self, Answer, HistoryTail};
use crate::state::paths::{ClientPaths, Paths};
use crate::state::records::{TargetRecord, load_record};
use crate::state::registry::RegistryEntry;
use crate::state::store::{Loaded, VersionStatus};

/// `status`'s own flags.
#[derive(Debug, Clone, Copy, Default, clap::Args)]
pub struct StatusArgs {
    /// Local state only, no scan (fast; the widget's view)
    #[arg(long)]
    pub cached: bool,
    /// Exit 6 when anything needs attention
    #[arg(long)]
    pub check: bool,
    /// Re-hash every managed file, not only those whose size or time changed
    #[arg(long, conflicts_with = "cached")]
    pub deep: bool,
}

/// Reinstall recommendations at most, across targets.
const REINSTALL_HINTS_MAX: usize = 5;
/// Changed paths a human line names per addon, unless `-v`.
const DRIFT_PATHS_SHOWN: usize = 5;

/// `status`'s data.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct StatusData {
    pub cached: bool,
    /// Sorted by id.
    pub targets: Vec<StatusTarget>,
    pub journal: JournalState,
    pub needs_attention: bool,
    /// Every target at a glance: the bar's badge and urgency (M3-D37).
    pub summary: Summary,
    /// What bare `undo` would revert now; `null` when nothing is undoable, or, with
    /// `last_change_state: "unknown"`, when `--cached` cannot tell (never "nothing").
    pub last_change: Option<LastChange>,
    pub last_change_state: LastChangeState,
    /// The bar widget (E4): installed, on the bar, from this build; `null` without
    /// Omarchy's config directory.
    pub widget: Option<WidgetInfo>,
    /// The GitHub token, as `auth github --offline` sees it.
    pub github: GithubState,
    /// Issues of no client: the machine's own (today, an outdated bar widget's).
    pub issues: Vec<Issue>,
}

/// The GitHub token as `auth github --offline` sees it (the widget's settings sheet,
/// omad-r0to): whether one is configured and where it comes from, resolved with no
/// request and no credential command run (a `command` credential counts as configured
/// unrun), never the token itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct GithubState {
    pub configured: bool,
    pub source: TokenSource,
}

impl GithubState {
    /// The token `paths` and `sources` configure, by `GithubToken::resolve`'s order.
    fn of(
        paths: &crate::state::paths::Paths,
        sources: &BTreeMap<String, crate::state::config::SourceConfig>,
    ) -> Self {
        let token = GithubToken::resolve(paths, sources);
        Self {
            configured: token.configured(),
            source: token.source(),
        }
    }
}

/// Every target at a glance.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Summary {
    pub targets: usize,
    /// The ids of the clients running now.
    pub running: Vec<String>,
    pub updates: SummaryUpdates,
    pub issues: SeverityCounts,
    pub errors: SummaryErrors,
    /// `commands` holds `check_updates`: a check is due.
    pub check_due: bool,
    /// The bar widget serving this omaddons state cannot serve this binary as it is:
    /// `widget`'s `outdated`, on an Omarchy desktop, unless it serves other `HOME` or XDG
    /// directories.
    pub widget_outdated: bool,
    pub state: SummaryState,
}

/// Pending updates across the targets.
#[derive(Debug, Clone, Default, Serialize, JsonSchema)]
pub struct SummaryUpdates {
    pub available: usize,
    /// How many of `available` `update --auto` is expected to take now, all clients:
    /// those not `too_new` (design 7.6.5). What `status` expects from the memo alone;
    /// `update --auto --dry-run` decides, and may hold more (a look-back's choice, a new
    /// dependency), never fewer.
    pub auto_ready: usize,
    /// The ids of the targets with updates.
    pub targets: Vec<String>,
}

/// New local Lua errors across the targets (received ones never count).
#[derive(Debug, Clone, Default, Serialize, JsonSchema)]
pub struct SummaryErrors {
    pub new: usize,
    /// The ids of the targets with new errors.
    pub targets: Vec<String>,
}

/// The most pressing state, in this order: a P0 or P1 issue, new Lua errors, updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SummaryState {
    Attention,
    Errors,
    Updates,
    Idle,
}

/// The run bare `undo` would revert.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct LastChange {
    /// `null` for a transaction from before M2 (a run by itself).
    pub run: Option<RunId>,
    /// Its newest transaction's kind (`undo` for an undo, which the widget calls a redo).
    pub kind: TxKind,
    /// The change at the end of its newest transaction's chain of undos (omad-8c50i.83):
    /// that transaction itself when it is no undo. `null` when the history, or under
    /// `--cached` its projection, no longer holds a line of the chain.
    pub original: Option<OriginalChange>,
    /// Whether `undo` now would redo `original` (an odd number of undo lines in the
    /// chain) rather than undo it; `null` with `original`.
    pub redo: Option<bool>,
    #[schemars(schema_with = "crate::contract::schema::timestamp")]
    pub at: Timestamp,
    pub actor: Actor,
    #[schemars(schema_with = "crate::contract::schema::reason_text")]
    pub reason: Option<String>,
    /// The ids of the targets it changed, sorted.
    pub targets: Vec<String>,
    pub changes: LastChanges,
    /// The undo that reverts exactly this run, whatever commits after it.
    pub undo: UndoCommand,
}

/// Folders (and, for a restore, files) a run changed, summed over its transactions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LastChanges {
    pub added: usize,
    pub replaced: usize,
    pub removed: usize,
    pub recorded: usize,
    /// Files a restore brought back (none until restores exist).
    pub restored: usize,
}

/// A command and its argv.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct UndoCommand {
    pub command: String,
    pub argv: Vec<String>,
}

/// Whether `last_change` is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LastChangeState {
    Ok,
    /// `--cached`: the history projection is missing, stale or too short to tell.
    Unknown,
}

/// One target.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct StatusTarget {
    pub id: String,
    /// The name a player knows the client by ("Classic Era", "Wrath 3.3.5a private
    /// server"): `targets.<id>.name` from config.toml, else omaddons' rule; unique in the
    /// envelope (a shared one adds the id). `-t` still takes the id.
    pub display_name: String,
    /// `null` until the target is registered.
    pub key: Option<TargetKey>,
    pub registered: bool,
    pub default: bool,
    pub family: Family,
    pub kind: TargetKind,
    pub install_kind: InstallKind,
    pub product: Option<String>,
    /// The game modes the client runs, which share its AddOns folder (Classic Era,
    /// Hardcore and Season of Discovery); `-t` takes their ids.
    pub modes: Vec<ModeName>,
    pub version: ClientVersion,
    pub interface: u32,
    pub label: Option<String>,
    /// `null` when the process table could not be read (`running_unknown`).
    pub running: Option<bool>,
    /// Registered, but its client dir is gone.
    pub missing: bool,
    /// Its `Interface/AddOns` is there and cannot be read (`attention` holds
    /// `addons_unreadable`, and a warning about this client carries the `io` error and
    /// its fix): `folders` counts nothing, `drift` and `adoptable` are not checked, and
    /// the rest of the row is what its record, the release memo and its backups say.
    pub addons_unreadable: bool,
    /// Why, and what to do about it: the warning's words, for `--check`.
    #[serde(skip)]
    pub unreadable: Option<(String, Suggestion)>,
    pub folders: Counts,
    pub addons: AddonCounts,
    /// Pending updates, from the release memo (no request).
    pub updates: UpdateCounts,
    /// Managed addons whose files changed on disk, whose folders are gone, or that are
    /// not indexed, by name ignoring case (`--cached`: missing folders only).
    pub drift: Vec<DriftItem>,
    /// Unmanaged folders `adopt --apply` would take over, as far as is known offline: those
    /// a catalog entry not installed here names, and those whose own TOC identifies them
    /// (a Tukui id, an `X-Website` naming a source, a WoWInterface id) as an addon not
    /// installed here.
    pub adoptable: usize,
    /// The addons those `adoptable` folders make, as `adopt` groups them (omad-8c50i.8):
    /// a catalog entry's folders are one addon, and so are the folders their TOCs
    /// identify as one ref. What a take-over promises, at least: `adopt`'s network
    /// lookups may identify more.
    pub adoptable_addons: usize,
    /// Unmanaged folders the player leaves alone (`omaddons ignore`, omad-take-over-
    /// follow-ups-hh9z7.2): every folder of an addon one of whose folders the client's
    /// `ignore` list names. Never in `adoptable` or `adoptable_addons`; still in
    /// `folders.unmanaged`.
    pub ignored: usize,
    /// Addons installed as dependencies that nothing requires any more (from the
    /// record, `--cached` too). Reported and recommended, never removed by themselves.
    pub orphans: usize,
    /// Their names, sorted ignoring case, for the `remove_orphans` recommendation.
    #[serde(skip)]
    pub orphan_names: Vec<String>,
    /// Addons installed here under `--any-flavor` (builds their publisher did not make
    /// for this client), sorted ignoring case. A standing choice, never attention, so
    /// `status --check` stays a health check. (`list`'s and `info`'s `any_flavor` is the
    /// state of one addon.)
    pub any_flavor_addons: Vec<String>,
    pub attention: Vec<Attention>,
    /// The attention as ranked findings (M3-D37): vision D20 failure-mode ids, P0–P3
    /// severities and a remediation each. `--cached` checks drift by presence only, so a
    /// modified addon is not among them there.
    pub issues: Vec<Issue>,
    /// Its Lua errors, from BugGrabber: read live, or under `--cached` recounted from what
    /// `errors` last read (M3-D20).
    pub errors: TargetErrors,
    /// Its `WTF/` backups, from the inventory projection (M3-D37); `null` for a client
    /// whose directory is gone.
    pub backups: Option<BackupSummary>,
    /// Its undo snapshots, as retention counts them, sized under `-v`; `null` under
    /// `--cached` (which reads no history), when the history cannot be read, and for a
    /// client whose directory is gone.
    pub undo_snapshots: Option<UndoSnapshots>,
    /// `-v` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_dir: Option<PathBuf>,
    /// `-v` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_root: Option<PathBuf>,
    /// `-v` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exe_name: Option<String>,
}

/// Managed addons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AddonCounts {
    pub total: usize,
    pub degraded: usize,
}

/// What the release memo says about a target's addons (M2-D1): never fetched by
/// `status`, and never attention (M2-D27).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct UpdateCounts {
    /// Updates `update` would install; a skipped release is never counted here.
    pub available: usize,
    /// Of `available`, those `update --auto` waits on: the release was first seen less
    /// than `update_min_age_hours` ago (design 7.6.5), and none before it has settled that
    /// it would take instead (`list`'s `auto_release`). A prediction from the memo; the
    /// dry run decides.
    pub too_new: usize,
    pub pinned: usize,
    /// Addons whose newest release is skipped on this client (a skip mark): `update`
    /// passes over them.
    pub skipped: usize,
    pub blocked: usize,
    pub failed: usize,
    pub unchecked: usize,
    /// The oldest check of its checkable addons; `null` when one was never checked.
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub checked_at: Option<Timestamp>,
    /// `checked_at` is older than `check_interval_hours` (or in the future).
    pub stale: bool,
}

/// Why a target needs attention (M1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Attention {
    /// An unrecovered transaction touches it (the lock is free).
    JournalPending,
    /// Its record is newer than this binary, so writes are refused.
    StateVersionNewer,
    /// Registered, but the client dir is gone.
    TargetMissing,
    /// An addon lost a folder to another (`--force`).
    AddonDegraded,
    /// A managed addon's files changed on disk.
    AddonModified,
    /// A managed addon's folder is gone (or replaced by a symlink).
    AddonFolderMissing,
    /// Its `Interface/AddOns` is there and cannot be read: a link that leads nowhere, or
    /// a directory this user may not list. Nothing in it is counted or called missing.
    AddonsUnreadable,
}

/// Unfinished transactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct JournalState {
    pub pending: usize,
    /// Another omaddons process holds the lock right now.
    pub in_progress: bool,
}

/// `status`'s outcome.
#[derive(Debug)]
pub struct StatusOutcome {
    data: StatusData,
    warnings: Vec<Warning>,
    commands: Vec<CommandHint>,
    check: bool,
    /// The first attention item's fix, for `--check`.
    first_fix: Option<(String, Suggestion)>,
    /// One human line per drifted addon, with its paths.
    drift_lines: Vec<String>,
    /// What discovery did, for the `-v` log line.
    pub discovery: CacheStats,
    /// For `-v` log lines (a release memo that could not be read).
    pub notes: Vec<String>,
}

impl StatusOutcome {
    /// The human lines of the machine's issues (`data.issues`), in order, but the bar
    /// widget's, which has its own `bar widget:` line.
    fn machine_issue_lines(&self) -> Vec<String> {
        self.data
            .issues
            .iter()
            .filter(|issue| issue.id != ids::WIDGET_VERSION_DRIFT)
            .map(issue_line)
            .collect()
    }
}

impl Outcome for StatusOutcome {
    type Data = StatusData;

    fn command(&self) -> &'static str {
        "status"
    }

    fn data(&self) -> &StatusData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn commands(&self) -> &[CommandHint] {
        &self.commands
    }

    /// A client whose addons or backups could not be read is a failed item of a run that
    /// answered.
    fn partial(&self) -> bool {
        self.data
            .targets
            .iter()
            .any(|t| t.addons_unreadable || t.backups.as_ref().is_some_and(|b| b.unreadable))
    }

    fn assertion_failure(&self) -> Option<Error> {
        if !(self.check && self.data.needs_attention) {
            return None;
        }
        let (message, fix) = self.first_fix.clone().unwrap_or_else(|| {
            (
                "a target needs attention".to_owned(),
                Suggestion::command(["omaddons", "status"]),
            )
        });
        Some(Error::new(ErrorCode::CheckFailed, message, fix))
    }

    fn render_human(&self, w: &mut dyn Write, _style: &Style) -> std::io::Result<()> {
        if self.data.targets.is_empty() {
            writeln!(
                w,
                "No WoW client found. Add one with: omaddons targets add <path>"
            )?;
            for line in self.machine_issue_lines() {
                writeln!(w, "{line}")?;
            }
            if let Some(line) = widget_line(self.data.widget.as_ref()) {
                writeln!(w, "{line}")?;
            }
            // Its recommendations all the same: `status --cached` without a cache yet
            // knows no client, and its next step is a scan.
            for c in &self.commands {
                writeln!(w, "Next: {}", c.command())?;
            }
            return Ok(());
        }
        // "first seen after an update" only when a `high` link counts (design 7.3.2).
        let after_update = self.data.targets.iter().any(|t| {
            t.errors.top_addons.iter().any(|a| {
                a.after_change
                    .as_ref()
                    .is_some_and(|b| b.confidence == crate::errors::attribute::Confidence::High)
            })
        });
        writeln!(
            w,
            "{}",
            first_line(&self.data.summary, &self.data.targets, after_update)
        )?;
        let rows: Vec<Vec<String>> = self
            .data
            .targets
            .iter()
            .map(|t| {
                let state = match (t.missing, t.running) {
                    (true, _) => "missing".to_owned(),
                    (false, Some(true)) => "running".to_owned(),
                    (false, None) => "running?".to_owned(),
                    (false, Some(false)) => t.label.clone().unwrap_or_else(|| "-".to_owned()),
                };
                let f = &t.folders;
                // Addons and folders both named: a folder count alone reads as addons.
                let mut counts = if t.addons_unreadable {
                    // No folder was counted: what its record holds, and why no more.
                    format!(
                        "{} recorded · AddOns cannot be read",
                        crate::output::count(t.addons.total, "addon")
                    )
                } else {
                    format!(
                        "{} · {} unmanaged · {}",
                        crate::output::addons_in_folders(t.addons.total, f.managed),
                        f.unmanaged,
                        crate::output::count(f.protected as usize, "protected folder")
                    )
                };
                if f.shared > 0 {
                    counts.push_str(&format!(" · {} shared", f.shared));
                }
                if t.updates.available > 0 {
                    let n = t.updates.available;
                    let s = if n == 1 { "" } else { "s" };
                    counts.push_str(&format!(" · {n} update{s}"));
                    // Design 7.6.5: `2 updates (1 waits to settle)`.
                    match t.updates.too_new {
                        0 => {}
                        1 => counts.push_str(" (1 waits to settle)"),
                        waiting => counts.push_str(&format!(" ({waiting} wait to settle)")),
                    }
                }
                // A skip mark is never out of sight (design 5.3).
                if t.updates.skipped > 0 {
                    counts.push_str(&format!(" · {} skipped", t.updates.skipped));
                }
                // In addons, as `adopt` groups them and the widget's Take over counts
                // them, never folders (omad-8c50i.25).
                if t.adoptable_addons > 0 {
                    counts.push_str(" · ");
                    counts.push_str(&crate::output::count(t.adoptable_addons, "adoptable addon"));
                }
                // Folders left alone are said, so the count of unmanaged ones adds up.
                if t.ignored > 0 {
                    counts.push_str(&format!(" · {} ignored", t.ignored));
                }
                if t.orphans > 0 {
                    let n = t.orphans;
                    let s = if n == 1 { "" } else { "s" };
                    counts.push_str(&format!(" · {n} orphan{s}"));
                }
                vec![
                    t.id.clone(),
                    modes_or_family(&t.modes, t.family),
                    t.version.to_string(),
                    wire(t.kind),
                    state,
                    counts,
                ]
            })
            .collect();
        // Each target's row, then its issues, its Lua errors and its backups under it.
        let text = table(&rows);
        let now = crate::clock::now();
        for (row, t) in text.lines().zip(&self.data.targets) {
            writeln!(w, "{row}")?;
            for issue in &t.issues {
                writeln!(w, "{}", issue_line(issue))?;
            }
            if let Some(line) = errors_status::human_line(&t.id, &t.errors, now) {
                writeln!(w, "{line}")?;
            }
            if let Some(backups) = &t.backups {
                let undo = t
                    .undo_snapshots
                    .as_ref()
                    .and_then(|u| backups_status::undo_phrase(u, Timestamp::now()))
                    .unwrap_or_default();
                writeln!(w, "{}{undo}", backups_status::human_line(backups, now))?;
            }
            if !t.any_flavor_addons.is_empty() {
                writeln!(
                    w,
                    "  any flavor: {} (builds not made for this client, by --any-flavor)",
                    t.any_flavor_addons.join(", ")
                )?;
            }
        }
        // The issues of no client, after every client's block.
        for line in self.machine_issue_lines() {
            writeln!(w, "{line}")?;
        }
        for line in &self.drift_lines {
            writeln!(w, "{line}")?;
        }
        if let Some(line) = widget_line(self.data.widget.as_ref()) {
            writeln!(w, "{line}")?;
        }
        match (&self.data.last_change, self.data.last_change_state) {
            (_, LastChangeState::Unknown) => {
                writeln!(w, "last change: unknown (run omaddons status for it)")?
            }
            // A repair outside every client names no target.
            (Some(c), LastChangeState::Ok) if c.targets.is_empty() => writeln!(
                w,
                "last change: {} by {} ({}) · undo: {}",
                wire(c.kind),
                c.actor.as_str(),
                super::history::local_time(c.at),
                c.undo.command
            )?,
            (Some(c), LastChangeState::Ok) => writeln!(
                w,
                "last change: {} on {} by {} ({}) · undo: {}",
                wire(c.kind),
                c.targets.join(", "),
                c.actor.as_str(),
                super::history::local_time(c.at),
                c.undo.command
            )?,
            (None, LastChangeState::Ok) => {}
        }
        for c in &self.commands {
            writeln!(w, "Next: {}", c.command())?;
        }
        Ok(())
    }
}

/// The first line: `3 updates on 2 clients · 1 issue (P2) · 4 new Lua errors on 1 client
/// · retail running`. `after_update` adds `first seen after an update` to the errors,
/// when a `high` link counts (design 7.3.2).
fn summary_line(s: &Summary, after_update: bool) -> String {
    let plural = |n: usize, one: &str, many: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {many}")
        }
    };
    let mut parts = Vec::new();
    if s.updates.available > 0 {
        parts.push(format!(
            "{} on {}",
            plural(s.updates.available, "update", "updates"),
            plural(s.updates.targets.len(), "client", "clients")
        ));
    }
    let total = s.issues.total();
    if total > 0 {
        let severities: Vec<&str> = [
            (s.issues.p0, "P0"),
            (s.issues.p1, "P1"),
            (s.issues.p2, "P2"),
            (s.issues.p3, "P3"),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(_, name)| name)
        .collect();
        parts.push(format!(
            "{} ({})",
            plural(total, "issue", "issues"),
            severities.join(", ")
        ));
    }
    if s.errors.new > 0 {
        parts.push(format!(
            "{} on {}",
            plural(s.errors.new, "new Lua error", "new Lua errors"),
            plural(s.errors.targets.len(), "client", "clients")
        ));
        if after_update {
            parts.push("first seen after an update".to_owned());
        }
    }
    if !s.running.is_empty() {
        parts.push(format!("{} running", s.running.join(", ")));
    }
    if parts.is_empty() {
        NOTHING.to_owned()
    } else {
        parts.join(" · ")
    }
}

/// [`summary_line`] when no part of it applies.
const NOTHING: &str = "Nothing needs doing";

/// The first line of the report: [`summary_line`], led by the clients whose addons could
/// not be read and that carry no issue saying so (`AddOns of era cannot be read · 1
/// update on 1 client`). The doctor's `addons-unreadable` finding is on registered
/// clients only, and counted among the issues; a client omaddons never registered has
/// none, and a run with one is still never "Nothing needs doing".
fn first_line(summary: &Summary, targets: &[StatusTarget], after_update: bool) -> String {
    let line = summary_line(summary, after_update);
    let unreadable: Vec<&str> = targets
        .iter()
        .filter(|t| t.addons_unreadable)
        .filter(|t| !t.issues.iter().any(|i| i.id == ids::ADDONS_UNREADABLE))
        .map(|t| t.id.as_str())
        .collect();
    if unreadable.is_empty() {
        return line;
    }
    let lead = format!("AddOns of {} cannot be read", unreadable.join(", "));
    if line == NOTHING {
        lead
    } else {
        format!("{lead} · {line}")
    }
}

/// `  Plater on retail: 2 files changed (Plater/Plater.lua, …)`: what drifted, with at
/// most `DRIFT_PATHS_SHOWN` paths unless `verbose`.
fn drift_line(target: &str, addon: &AddonDrift, verbose: bool) -> String {
    let name = &addon.addon;
    match addon.state {
        DriftState::Missing => {
            let gone: Vec<&str> = addon
                .folders
                .iter()
                .filter(|f| !f.present)
                .map(|f| f.folder.as_str())
                .collect();
            format!("  {name} on {target}: missing {}", gone.join(", "))
        }
        DriftState::Unindexed => format!("  {name} on {target}: not indexed, so not checked"),
        DriftState::Modified | DriftState::Clean => {
            let n = super::drift::files(addon);
            let mut paths: Vec<String> = addon
                .folders
                .iter()
                .flat_map(|f| {
                    f.modified
                        .iter()
                        .chain(&f.deleted)
                        .chain(&f.added)
                        .map(move |p| format!("{}/{p}", f.folder.as_str()))
                })
                .collect();
            paths.sort();
            let more = if !verbose && paths.len() > DRIFT_PATHS_SHOWN {
                paths.truncate(DRIFT_PATHS_SHOWN);
                ", …"
            } else {
                ""
            };
            let files = if n == 1 { "file" } else { "files" };
            format!(
                "  {name} on {target}: {n} {files} changed ({}{more})",
                paths.join(", ")
            )
        }
    }
}

/// The bar widget's human line, when there is something to say: an outdated widget, with
/// its fix, or one serving another omaddons state, as a note with no command (M3-D7).
fn widget_line(widget: Option<&WidgetInfo>) -> Option<String> {
    let widget = widget.filter(|w| w.installed)?;
    if widget.needs_reinstall() {
        return Some(
            "bar widget: from another omaddons build → omaddons omarchy install".to_owned(),
        );
    }
    // A checkout of another contract: the side to update, in words.
    if widget.outdated_here() {
        return Some(format!(
            "bar widget: cannot serve this omaddons: {}",
            widget.fix()
        ));
    }
    if widget.context_matches == Some(false) {
        let build = if widget.outdated {
            ", from another omaddons build"
        } else {
            ""
        };
        return Some(format!(
            "bar widget: serves another omaddons state (installed under other HOME or XDG \
             directories){build}"
        ));
    }
    None
}

/// `key`'s record, read once (omad-7mw6): as the doctor's Records layer reads it, kept in
/// `seed` for that layer; else (too large for the layer's bound, unreadable, not
/// decodable) as `status` always read it, failing with its own error, and left for the
/// layer to read and report itself.
fn record_of(
    paths: &Paths,
    key: &TargetKey,
    seed: &mut BTreeMap<TargetKey, Loaded<TargetRecord>>,
) -> Result<Loaded<TargetRecord>> {
    match read_record(paths, key) {
        Some(loaded) => {
            seed.insert(*key, loaded.clone());
            Ok(loaded)
        }
        None => load_record(paths, key),
    }
}

/// `target_addons_shared` for one group of targets sharing an AddOns directory.
fn shared_warning(group: &SharedAddons) -> Warning {
    let names = match group.targets.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => group.targets.join(""),
    };
    let first = group.targets.first().map_or("", String::as_str);
    Warning::new(
        WarningCode::TargetAddonsShared,
        format!(
            "{names} share one AddOns directory ({}): each keeps its own records, so a \
             folder one of them records is `shared` on the others, which never adopt, \
             replace or remove it",
            group.path.display()
        ),
    )
    .with_fix(Suggestion::text(format!(
        "manage these addons from one client (-t {first}), or stop sharing the directory"
    )))
    .about(group.targets.iter().map(String::as_str))
}

/// Runs `status`.
pub fn run(ctx: &Context, args: StatusArgs) -> Result<StatusOutcome> {
    let mode = if args.cached {
        DiscoveryMode::NoScan
    } else {
        DiscoveryMode::Full
    };
    // Shared with the doctor's view below, which reads it as its Discovery layer.
    let world = Rc::new(World::load_with(ctx, mode)?);
    let verbose = ctx.output.style.detail();
    let mut warnings = world.warnings.clone();

    let selected: Vec<&DiscoveredTarget> = world.select_many(ctx)?;
    // Registered clients whose dir is gone: listed without -t and with -t all.
    let missing: Vec<&RegistryEntry> = match &ctx.target {
        Some(_) if !world.selects_all(ctx) => Vec::new(),
        _ => world.resolved.missing.iter().collect(),
    };
    let found: Vec<Target> = selected.iter().map(|d| d.target.clone()).collect();
    let running = detect_running(&found);
    warnings.extend(running.warning());
    let pending = journal::pending(&world.paths)?;
    let lock = probe_global(&world.paths)?;
    // What the journal and lock rows read (F1), seeded into the doctor's view: every
    // client's journals diagnosed, a settings restore's game judged by the selected
    // clients' running state (an unselected client's counts as possibly running).
    let mut client_dirs: Vec<PathBuf> = world
        .resolved
        .targets
        .iter()
        .map(|d| d.target.client_dir.clone())
        .chain(world.resolved.missing.iter().map(|e| e.client_dir.clone()))
        .collect();
    client_dirs.sort();
    client_dirs.dedup();
    let sv_writable = |dir: &Path| {
        running.unavailable.is_none()
            && found.iter().any(|t| t.client_dir == dir)
            && !running.clients.contains_key(dir)
    };
    let journals = Journals::read(
        &world.paths,
        &client_dirs,
        &sv_writable,
        DOCTOR_SCAN_MAX_ENTRIES,
    )?;
    // Read once: what earlier commands learned about releases.
    let remembered = Remembered::load(&world);
    let mut notes: Vec<String> = remembered.note.iter().cloned().collect();
    // Read once too, and never written: what `errors` last read, and the dismissals.
    let (errors_memo, _) = memo::load(&world.paths);
    let (acks, ack_note) = ack::read(&world.paths);
    notes.extend(ack_note);
    // `--cached` reads the history projection once: for the restores a memo link must
    // not have met, its last change, and the Skill layer (the folders it lists). Plain
    // `status` reads the whole history instead.
    let tail = args.cached.then(|| history_tail::fresh(&world.paths));
    // Read once too, never rebuilt here: what the backups add up to, per client.
    let backup_inventory = inventory::load_file(&world.paths);
    let auto_mode = world.config.auto_backup.unwrap_or_default();
    // Lua errors' ages and backups' are told by the one clock.
    let errors_now = crate::clock::now();
    // Plain `status` reads BugGrabber's files, as `errors` does (local-time strings in
    // this machine's zone, within one run's byte budget).
    let live_errors = (!args.cached).then(TimeZone::system);
    let mut errors_budget = ERRORS_MAX_TOTAL_BYTES;
    let interval = world
        .config
        .effective_limits()
        .map_or(DEFAULT_CHECK_INTERVAL, |l| l.default_check_interval);
    let now = Timestamp::now();
    // Plain `status` reads the whole history once: for each client's undo snapshots, the
    // last change, and the doctor's view. `--cached` reads none of it.
    let history = if args.cached {
        None
    } else {
        history::read(&world.paths, &HistoryFilter::default()).ok()
    };
    let pinned = history
        .as_ref()
        .map(|h| retention::pinned_by(&h.entries))
        .unwrap_or_default();
    let retention_limits = world.config.effective_limits().map_or_else(
        |_| RetentionLimits::default(),
        |l| RetentionLimits::from(&l),
    );
    let mut catalog: Option<FolderRefs> = None;
    let mut check_due = false;
    // `--cached` stays a presence check (M2-D15); plain `status` checks stat-first.
    let drift_mode = if args.cached {
        DriftMode::Presence
    } else if args.deep {
        DriftMode::Deep
    } else {
        DriftMode::Stat
    };
    let mut drift_lines = Vec::new();

    // Targets sharing one AddOns directory, every group with a selected target in it.
    let discovered = world.resolved.targets.iter().map(|d| &d.target);
    for group in shared_addons(discovered) {
        if group
            .targets
            .iter()
            .any(|id| found.iter().any(|t| t.id == *id))
        {
            warnings.push(shared_warning(&group));
        }
    }

    let mut targets = Vec::new();
    // Each registered client's drift report, for the doctor's view to answer from: its
    // drift rows then check no file again, and `drift[]` and the issues agree.
    let mut drift_seed: BTreeMap<TargetKey, DriftReport> = BTreeMap::new();
    // Each record read here, for the view's Records layer: decoded once (omad-7mw6).
    let mut records_seed: BTreeMap<TargetKey, Loaded<TargetRecord>> = BTreeMap::new();
    for d in &selected {
        let t = &d.target;
        let record = match t.key {
            Some(key) => {
                let loaded = record_of(&world.paths, &key, &mut records_seed)?;
                let warning = loaded.warning(&world.paths.target_record(&key));
                ctx.notes.warn_all(warning.as_slice());
                warnings.extend(warning);
                Some(loaded)
            }
            None => None,
        };
        // Plain `status` reads the loaded TOCs too: an addon that embeds BugGrabber's
        // database says so in its TOC.
        let depth = if args.cached {
            Depth::Classes
        } else {
            Depth::Full
        };
        let siblings = world.sibling_records(t)?;
        // An `Interface/AddOns` that is there and cannot be read (a link that leads
        // nowhere, a directory this user may not list) is this client's failure, never
        // the run's: the other clients are reported as they are, and this one keeps the
        // row its record gives it, with nothing counted and nothing called missing.
        let (inv, unreadable) = match inventory_shared(
            t,
            record.as_ref().map(|l| &l.value),
            &siblings,
            &world.table,
            depth,
        ) {
            Ok(inv) => (inv, None),
            // The failed item of a partial success: its error mirrored as a warning
            // about this client, with the error's own code, words and fix.
            Err(err) => {
                warnings.push(Warning::item(&err).about([t.id.clone()]));
                let message = format!(
                    "{} addons cannot be read: {}",
                    crate::output::possessive(&t.id),
                    err.message
                );
                (Inventory::unread(), Some((message, err.fix.clone())))
            }
        };
        let addons = record
            .as_ref()
            .map_or_else(AddonCounts::default, |l| counts(&l.value));
        // `journal_pending` comes first, from the journal rows' findings (below).
        let mut attention = Vec::new();
        if record
            .as_ref()
            .is_some_and(|l| l.status == VersionStatus::Newer)
        {
            attention.push(Attention::StateVersionNewer);
        }
        if unreadable.is_some() {
            attention.push(Attention::AddonsUnreadable);
        }
        if addons.degraded > 0 {
            attention.push(Attention::AddonDegraded);
        }
        // No drift is checked in a directory that cannot be read: every folder would
        // read as gone. The doctor's own drift rows pass over the client the same way
        // (`DoctorView::drift`).
        let report = record
            .as_ref()
            .filter(|_| unreadable.is_none())
            .map(|l| super::drift::report(&world.paths, t, &l.value, drift_mode));
        let drifted: Vec<&AddonDrift> = report
            .iter()
            .flat_map(|r| &r.addons)
            .filter(|a| match drift_mode {
                DriftMode::Presence => a.state == DriftState::Missing,
                _ => a.state != DriftState::Clean,
            })
            .collect();
        if drifted.iter().any(|a| a.state == DriftState::Modified) {
            attention.push(Attention::AddonModified);
        }
        if drifted.iter().any(|a| a.state == DriftState::Missing) {
            attention.push(Attention::AddonFolderMissing);
        }
        drift_lines.extend(drifted.iter().map(|a| drift_line(&t.id, a, verbose)));
        let drift: Vec<DriftItem> = drifted.iter().map(|a| DriftItem::of(a, verbose)).collect();
        let (updates, due) = record
            .as_ref()
            .map_or((UpdateCounts::default(), false), |l| {
                update_counts(
                    &remembered,
                    t,
                    &l.value,
                    &world.table,
                    now,
                    interval,
                    world.config.update_min_age(),
                )
            });
        check_due |= due;
        let adoptable = if inv.counts.unmanaged > 0 {
            // With no `catalog.d` file, the built-in index answers, and no catalog TOML is
            // parsed (omad-7mw6); else the catalog with its overrides, warnings and all.
            let catalog = catalog.get_or_insert_with(|| {
                if Catalog::has_overrides(&world.paths) {
                    let (catalog, loaded) = world.catalog(ctx);
                    warnings.extend(loaded);
                    FolderRefs::Loaded(catalog)
                } else {
                    FolderRefs::Builtin
                }
            });
            let ignored = world.config.ignored(&t.id, t.key.as_ref());
            adoptable(
                &inv,
                t,
                record.as_ref().map(|l| &l.value),
                catalog,
                &ignored,
            )
        } else {
            Adoptable::default()
        };
        let orphan_names = record
            .as_ref()
            .map(|l| orphans(&l.value))
            .unwrap_or_default();
        let filed_as = t.key.map_or_else(|| t.id.clone(), |k| k.to_string());
        let client = ClientPaths::new(&t.client_dir);
        // The restores a memo link must not have met: those since its projection.
        let target_memo = errors_memo.targets.get(&filed_as);
        let restores = target_memo
            .and_then(|m| m.projected_at)
            .and_then(|since| match &tail {
                Some(tail) => super::errors_ledger::restores_in_projection(tail.as_ref(), t, since),
                None => super::errors_ledger::restores_since(&world.paths, t, since),
            });
        let check = errors_status::LinkCheck {
            restores: restores.as_deref(),
            ack: acks.targets.get(&filed_as),
            now: errors_now,
        };
        let errors = match &live_errors {
            // Whether it captures errors cannot be told, and a client loads no addon
            // from a directory that cannot be read.
            _ if unreadable.is_some() => TargetErrors::uncaptured(CoverageState::Complete),
            Some(tz) => {
                let owner = |folder: &str| {
                    super::errors::owner_of(record.as_ref().map(|l| &l.value), folder)
                };
                let observation = read_target(
                    &Observe {
                        target: &t.id,
                        client: &client,
                        inventory: &inv,
                        owner: &owner,
                        memo: errors_memo.targets.get(&filed_as),
                        ack: acks.targets.get(&filed_as),
                        now: errors_now,
                        tz,
                    },
                    &mut errors_budget,
                );
                errors_status::live(&observation, target_memo, &check)
            }
            None => {
                let installed = |folder: &str| {
                    inv.folders
                        .iter()
                        .any(|f| f.name.eq_ignore_ascii_case(folder))
                };
                errors_status::cached(
                    &client,
                    &installed,
                    target_memo,
                    acks.targets.get(&filed_as),
                    errors_now,
                    restores.as_deref(),
                )
            }
        };
        // A backups folder that is there and cannot be listed is this client's failure,
        // never a client without backups (omad-ohnbz): a warning about it carries the
        // `io` error and its fix, unless the warning about its AddOns already names the
        // same folder (an `Interface` that leads nowhere hides both).
        let backups_unread = match crate::backup::folder(&client) {
            Ok(_) => false,
            Err(unlistable) => {
                let err = unlistable.error();
                trace::emit(|| {
                    format!(
                        "status: {}: its backups cannot be listed: {}",
                        t.id, err.message
                    )
                });
                if !warnings.iter().any(|w| w.message == err.message) {
                    warnings.push(Warning::item(&err).about([t.id.clone()]));
                }
                true
            }
        };
        let backups = backups_status::summary(
            &backup_inventory,
            &client,
            t.key.as_ref(),
            auto_mode,
            errors_now,
            backups_unread,
        );
        // Retention's clock: the system's, as its snapshot ages are.
        let undo_snapshots = history.as_ref().map(|h| match t.key {
            Some(key) => backups_status::undo_snapshots(
                &world.paths,
                &client,
                key,
                &h.entries,
                &pinned,
                &retention_limits,
                now,
                verbose,
            ),
            // Nothing committed on an unregistered client.
            None => UndoSnapshots {
                count: 0,
                oldest_at: None,
                prunable: 0,
                bytes: verbose.then_some(0),
                truncated: false,
            },
        });
        let modes = world.table.mode_names(t.product.as_deref());
        let target = StatusTarget {
            id: t.id.clone(),
            display_name: super::naming::display_name(&super::naming::Client {
                id: &t.id,
                family: t.family,
                kind: t.kind,
                install_kind: t.install_kind,
                product: t.product.as_deref(),
                modes: &modes,
                version: t.version,
                legacy: t.rules.legacy,
                chosen: super::naming::chosen(&world.config, &t.id, t.key.as_ref()),
            }),
            key: t.key,
            registered: t.key.is_some(),
            // ubs:ignore — a target key is a public ULID identifier, not a secret
            default: t.key.is_some() && t.key == world.registry.default,
            family: t.family,
            kind: t.kind,
            install_kind: t.install_kind,
            product: t.product.clone(),
            modes,
            version: t.version,
            interface: t.interface,
            label: t.label.clone(),
            running: running
                .unavailable
                .is_none()
                .then(|| running.clients.contains_key(&t.client_dir)),
            missing: false,
            addons_unreadable: unreadable.is_some(),
            unreadable,
            folders: inv.counts,
            addons,
            updates,
            drift,
            adoptable: adoptable.folders,
            adoptable_addons: adoptable.addons,
            ignored: adoptable.ignored,
            orphans: orphan_names.len(),
            orphan_names,
            any_flavor_addons: record
                .as_ref()
                .map(|l| any_flavor(&l.value))
                .unwrap_or_default(),
            attention,
            issues: Vec::new(),
            errors,
            backups: Some(backups),
            undo_snapshots,
            client_dir: verbose.then(|| t.client_dir.clone()),
            install_root: verbose.then(|| t.install_root.clone()),
            exe_name: if verbose { t.exe_name.clone() } else { None },
        };
        if let (Some(key), Some(report)) = (target.key, report) {
            drift_seed.insert(key, report);
        }
        targets.push(target);
    }
    for e in &missing {
        let record = record_of(&world.paths, &e.key, &mut records_seed)?.value;
        let attention = vec![Attention::TargetMissing];
        let install_kind = if e.flavor_dir.is_some() {
            InstallKind::Battlenet
        } else {
            InstallKind::Custom
        };
        let modes = world.table.mode_names(e.product.as_deref());
        let target = StatusTarget {
            id: e.id.clone(),
            // A missing client's family is unknown: its product's mode names it, else
            // its id does.
            display_name: super::naming::display_name(&super::naming::Client {
                id: &e.id,
                family: Family::Unknown,
                kind: TargetKind::Live,
                install_kind,
                product: e.product.as_deref(),
                modes: &modes,
                version: ClientVersion::new(0, 0, 0),
                legacy: false,
                chosen: super::naming::chosen(&world.config, &e.id, Some(&e.key)),
            }),
            key: Some(e.key),
            registered: true,
            // ubs:ignore — a target key is a public ULID identifier, not a secret
            default: world.registry.default == Some(e.key),
            family: Family::Unknown,
            kind: TargetKind::Live,
            install_kind,
            product: e.product.clone(),
            modes,
            version: ClientVersion::new(0, 0, 0),
            interface: 0,
            label: None,
            running: Some(false),
            missing: true,
            addons_unreadable: false,
            unreadable: None,
            folders: Counts::default(),
            addons: counts(&record),
            // A missing client's fix is `targets rm`, not an update or a reinstall.
            updates: UpdateCounts::default(),
            drift: Vec::new(),
            adoptable: 0,
            adoptable_addons: 0,
            ignored: 0,
            orphans: 0,
            orphan_names: Vec::new(),
            any_flavor_addons: any_flavor(&record),
            attention,
            issues: Vec::new(),
            // Nothing to read: the directory is gone.
            errors: TargetErrors::uncaptured(CoverageState::Complete),
            backups: None,
            undo_snapshots: None,
            client_dir: verbose.then(|| e.client_dir.clone()),
            install_root: verbose.then(|| e.install_root.clone()),
            exe_name: None,
        };
        targets.push(target);
    }
    targets.sort_by(|a, b| a.id.cmp(&b.id));
    // Display names are unique in one envelope: a shared one adds the client's id.
    let mut names: Vec<(String, String)> = targets
        .iter()
        .map(|t| (t.id.clone(), t.display_name.clone()))
        .collect();
    super::naming::disambiguate(&mut names);
    for (target, (_, name)) in targets.iter_mut().zip(names) {
        target.display_name = name;
    }

    // The bar widget: file reads only, no subprocess (E4).
    let widget = omarchy_status::widget(&world.paths);
    let widget_outdated = widget.as_ref().is_some_and(WidgetInfo::outdated_here);
    if let Some(widget) = widget.as_ref().filter(|w| w.outdated_here()) {
        warnings.push(
            Warning::new(
                WarningCode::WidgetOutdated,
                "the bar widget cannot serve this omaddons as it is, so it stays read-only",
            )
            .with_fix(widget.fix()),
        );
    }
    let widget_reinstall = widget.as_ref().is_some_and(WidgetInfo::needs_reinstall);
    // Each issue is a finding of the failure-mode registry (F8, M4-D29): the doctor's own
    // detector loop over its `cached` rows (`--cached`) or its `cached` and `quick` rows,
    // on a view seeded with what `status` read above, so nothing is discovered or checked
    // twice. `-t` narrows the per-client rows as `doctor -t` does; `-t all` lists every
    // client, a vanished one too, as no `-t` does.
    let in_progress = matches!(lock, LockState::Held { .. });
    let view = DoctorView::seeded(
        ViewOptions {
            discovery: if args.cached {
                ViewDiscovery::Cached
            } else {
                ViewDiscovery::Scan
            },
            ..ViewOptions::default()
        },
        Seed {
            world: Rc::clone(&world),
            journals,
            lock,
            widget: widget.clone(),
            drift: drift_seed,
            history,
            skill_dirs: tail
                .as_ref()
                .map(|tail| tail.as_ref().and_then(|t| t.skill_dirs.clone())),
            records: records_seed,
        },
    );
    let scope = if world.selects_all(ctx) {
        None
    } else {
        ctx.target.as_deref()
    };
    let found = doctor::detect(
        &view,
        &Selection::parse(scope, &[], &[], &[])?,
        status_tiers(&args),
    )?;
    // A check `status` could not make is the doctor's `skipped[]`; here a `-v` note.
    notes.extend(skipped_notes(&found.skipped));
    let listed: BTreeSet<TargetKey> = targets.iter().filter_map(|t| t.key).collect();
    // Scoped as the doctor was: `-t all` lists every client, as no `-t` does, so a
    // finding about a client it does not list stays the machine's.
    let (mut per_client, issues) = issues::assign(&found.findings, &listed, scope.is_some());
    for t in &mut targets {
        t.issues = t
            .key
            .and_then(|key| per_client.remove(&key))
            .unwrap_or_default();
        // An interrupted change on the client: its first attention item.
        if t.issues.iter().any(|i| JOURNAL_ROWS.contains(&i.id)) {
            t.attention.insert(0, Attention::JournalPending);
        }
    }
    // An interrupted change no listed client carries is attention too.
    let unattributed = issues.iter().any(|i| JOURNAL_ROWS.contains(&i.id));

    let (mut commands, attention_fix) = recommendations(&targets, check_due, widget_reinstall);
    let first_fix = check_fix(&targets, &issues, attention_fix);
    if let Some(selector) = ctx.target.as_deref() {
        scope_hints(&mut commands, selector);
    }
    if args.cached && !world.paths.discovery_cache().exists() {
        commands.push(CommandHint::new(Action::Status, ["omaddons", "status"]));
    }
    let needs_attention = needs_attention(&targets, &issues, unattributed);
    let summary = summary(&targets, &issues, &commands, widget_outdated);
    let read = if args.cached { None } else { view.history() };
    let (last_change, last_change_state) = last_change(&world, tail.as_ref(), read);
    Ok(StatusOutcome {
        data: StatusData {
            cached: args.cached,
            targets,
            journal: JournalState {
                pending: pending.len(),
                in_progress,
            },
            needs_attention,
            summary,
            last_change,
            last_change_state,
            widget,
            github: GithubState::of(&world.paths, &world.config.sources),
            issues,
        },
        warnings,
        commands,
        check: args.check,
        first_fix,
        drift_lines,
        discovery: world.discovery,
        notes,
    })
}

/// A target's update counts, and whether it is due a check: it has checkable addons
/// (neither static nor from a source this build lacks) and one of them was never
/// checked, or the oldest check is stale.
fn update_counts(
    remembered: &Remembered,
    target: &Target,
    record: &TargetRecord,
    table: &RulesTable,
    now: Timestamp,
    interval: Duration,
    min_age: Duration,
) -> (UpdateCounts, bool) {
    let mut counts = UpdateCounts::default();
    let (mut checkable, mut never) = (false, false);
    let mut oldest: Option<Timestamp> = None;
    let clock = AutoClock { now, min_age };
    for row in remembered.statuses(target, record, table) {
        match row.status.kind() {
            StatusKind::UpdateAvailable => {
                counts.available += 1;
                // Not where a release before it has settled: `update --auto` takes that
                // one (RG-82).
                counts.too_new += usize::from(
                    clock.eligible_at(&row.status).is_some()
                        && clock.takes_instead(&row.status).is_none(),
                );
            }
            StatusKind::Pinned => counts.pinned += 1,
            // Never `available`: a skipped release is the person's decision, so it keeps
            // no badge lit (design 7.5.2).
            StatusKind::SkippedRelease => counts.skipped += 1,
            StatusKind::Blocked => counts.blocked += 1,
            StatusKind::Failed => counts.failed += 1,
            StatusKind::Unchecked => counts.unchecked += 1,
            StatusKind::Current | StatusKind::Ahead | StatusKind::Static => {}
        }
        let disabled = matches!(
            row.status,
            UpdateStatus::Unchecked {
                reason: UncheckedReason::SourceDisabled
            }
        );
        if disabled || row.status.kind() == StatusKind::Static {
            continue;
        }
        let Some(a) = record.addons.get(&TargetRecord::addon_key(&row.addon)) else {
            continue;
        };
        checkable = true;
        match remembered.fetched_at(a) {
            Some(at) => oldest = Some(oldest.map_or(at, |o| o.min(at))),
            None => never = true,
        }
    }
    counts.checked_at = oldest.filter(|_| !never);
    counts.stale = is_stale(counts.checked_at, now, interval);
    (counts, checkable && (never || counts.stale))
}

/// Whether a check made at `checked_at` is too old at `now`: older than `interval`, or
/// in the future (clock skew). Never stale without a check.
fn is_stale(checked_at: Option<Timestamp>, now: Timestamp, interval: Duration) -> bool {
    checked_at.is_some_and(|at| at > now || now.duration_since(at).unsigned_abs() > interval)
}

/// The unmanaged folders a catalog entry names whose ref has no record on the target:
/// leftovers of addons managed here, and unknown folders, never count.
/// The `adopt` recommendation for one target: the report of what its unmanaged folders
/// are, which changes nothing.
pub(crate) fn adopt_hint(target: &str) -> CommandHint {
    CommandHint::new(Action::Adopt, ["omaddons", "adopt", "-t", target])
}

/// `outdated`'s and `update`'s `adopt` hints, for the targets of `targets` that manage
/// nothing yet and have an [`adoptable`] folder, folded as `status` folds them
/// ([`folded_adopt_hints`]) and scoped to `selector` ([`scope_hints`]). A target whose
/// AddOns cannot be inventoried keeps each hint named. Offline, one class-depth
/// inventory per such target, the catalog loaded only when one has an unmanaged folder.
pub(crate) fn adopt_hints(
    world: &World,
    targets: &[&DiscoveredTarget],
    records: &BTreeMap<String, TargetRecord>,
    selector: Option<&str>,
) -> Vec<CommandHint> {
    let mut catalog: Option<FolderRefs> = None;
    let mut with_takeovers: Vec<&str> = Vec::new();
    let mut unreadable = false;
    for d in targets {
        let record = records.get(&d.target.id);
        if record.is_some_and(|r| !r.addons.is_empty()) {
            continue;
        }
        let shared = world.sibling_records(&d.target).unwrap_or_default();
        let Ok(inv) = inventory_shared(&d.target, record, &shared, &world.table, Depth::Classes)
        else {
            unreadable = true;
            continue;
        };
        if inv.counts.unmanaged == 0 {
            continue;
        }
        let catalog = catalog.get_or_insert_with(|| FolderRefs::load(&world.paths).0);
        let ignored = world.config.ignored(&d.target.id, d.target.key.as_ref());
        if adoptable(&inv, &d.target, record, catalog, &ignored).folders > 0 {
            with_takeovers.push(&d.target.id);
        }
    }
    let mut hints = folded_adopt_hints(&with_takeovers, unreadable);
    if let Some(selector) = selector {
        scope_hints(&mut hints, selector);
    }
    hints
}

/// What a take-over would adopt on a target, as far as is known offline ([`adoptable`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Adoptable {
    /// The unmanaged folders it would take over.
    pub folders: usize,
    /// The addons they make: one per ref they are adopted as.
    pub addons: usize,
    /// The unmanaged folders the player leaves alone: every folder of an addon one of
    /// whose folders `[targets.<id>] ignore` names (omad-take-over-follow-ups-hh9z7.2).
    pub ignored: usize,
}

/// The unmanaged folders of `inv` that `adopt --apply` would take over, as far as is
/// known offline ([`unmanaged_groups`]), but for the addons the player leaves alone:
/// any of whose folders `ignored` holds, by key. Those are counted apart, whole.
pub(crate) fn adoptable(
    inv: &Inventory,
    target: &Target,
    record: Option<&TargetRecord>,
    catalog: &FolderRefs,
    ignored: &BTreeSet<String>,
) -> Adoptable {
    let mut out = Adoptable::default();
    for group in unmanaged_groups(inv, target, record, catalog) {
        if group.left_alone(ignored) {
            out.ignored += group.folders.len();
        } else if group.r#ref.is_some() {
            out.folders += group.folders.len();
            out.addons += 1;
        }
    }
    out
}

/// The keys of the unmanaged folders a target leaves alone: every folder of each
/// [`unmanaged_groups`] addon one of whose folders `ignored` names. Empty, and nothing
/// read, when it names none.
pub(crate) fn left_alone(
    inv: &Inventory,
    target: &Target,
    record: Option<&TargetRecord>,
    catalog: &FolderRefs,
    ignored: &BTreeSet<String>,
) -> BTreeSet<String> {
    if ignored.is_empty() || inv.counts.unmanaged == 0 {
        return BTreeSet::new();
    }
    unmanaged_groups(inv, target, record, catalog)
        .into_iter()
        .filter(|g| g.left_alone(ignored))
        .flat_map(|g| g.folders.into_keys())
        .collect()
}

/// An addon a take-over would make of a target's unmanaged folders, as far as is known
/// offline ([`unmanaged_groups`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnmanagedGroup {
    /// Its folders by key, each as its AddOns folder spells it.
    pub folders: BTreeMap<String, String>,
    /// The ref `adopt --apply` would adopt it as; `None` when nothing identifies it
    /// offline, and `adopt --apply` leaves it.
    pub r#ref: Option<Ref>,
    /// A managed addon's leftover (`adopt` reports it `already_managed`): the catalog
    /// entry naming one of its folders, or the addon its TOC names, is installed here.
    /// Never one a ref adopts.
    pub leftover: bool,
}

impl UnmanagedGroup {
    /// Its folders as its AddOns folder spells them, the primary first, as [`identify`]
    /// picks it: the folder named like the catalog's `name` for it or its repository,
    /// else the one the folders' own names point at.
    pub(crate) fn primary_first(&self, name: Option<&str>) -> Vec<String> {
        let folders: Vec<FolderName> = self
            .folders
            .values()
            .filter_map(|f| FolderName::try_from(f.clone()).ok())
            .collect();
        let primary = match &self.r#ref {
            Some(r) => primary_folder(r, &folders, name),
            None => primary_by_shape(&folders),
        }
        .map(|f| f.key());
        let (first, rest): (Vec<_>, Vec<_>) = self
            .folders
            .iter()
            .partition(|(key, _)| Some(key.as_str()) == primary);
        first
            .into_iter()
            .chain(rest)
            .map(|(_, folder)| folder.clone())
            .collect()
    }

    /// Whether the player leaves it alone: `ignored` names one of its folders.
    pub(crate) fn left_alone(&self, ignored: &BTreeSet<String>) -> bool {
        self.folders.keys().any(|k| ignored.contains(k))
    }
}

/// Every unmanaged folder of `inv` in the addon a take-over would make of it, as far as
/// is known offline: those a catalog entry not installed here names, and those
/// adoption's own [`identify`] calls `identified` from their TOCs alone (a Tukui id, an
/// `X-Website` naming a source, a WoWInterface id) as an addon not installed here
/// (omad-3oru), with the ref `adopt --apply` would adopt them as. A managed addon's
/// leftovers never have one. No network and no source list: a folder only the
/// WoWInterface index or the Tukui list knows is not identified. The TOCs are read for
/// the unmanaged folders alone, also at [`Depth::Classes`].
///
/// They are grouped as `adopt` groups them (omad-8c50i.8): a catalog-named folder goes
/// to the entry covering most of the target's named folders, as `identify`'s catalog
/// round settles it, ties to the lowest ref; a folder no catalog entry names goes to its
/// TOC group's ref; each distinct ref is one addon. A folder nothing identifies stays in
/// the group `identify` puts it in by its TOC (`MyAddon` with `MyAddon_Options`), else
/// alone (omad-take-over-follow-ups-hh9z7.2).
pub(crate) fn unmanaged_groups(
    inv: &Inventory,
    target: &Target,
    record: Option<&TargetRecord>,
    catalog: &FolderRefs,
) -> Vec<UnmanagedGroup> {
    let installed = |r: &Ref| {
        record.is_some_and(|rec| {
            rec.addons
                .values()
                .any(|a| a.r#ref.identity() == r.identity())
        })
    };
    // Each unmanaged folder a catalog entry not installed here names, with those refs.
    let named: Vec<(String, Vec<Ref>)> = inv
        .folders
        .iter()
        .filter(|e| e.class == FolderClass::Unmanaged)
        .filter_map(|e| {
            let name = FolderName::try_from(e.name.clone()).ok()?;
            let refs: Vec<Ref> = catalog
                .naming(&name)
                .into_iter()
                .filter(|r| !installed(r))
                .collect();
            (!refs.is_empty()).then(|| (e.key.clone(), refs))
        })
        .collect();
    let mut coverage: BTreeMap<&Ref, usize> = BTreeMap::new();
    for (_, refs) in &named {
        for r in refs {
            *coverage.entry(r).or_default() += 1;
        }
    }
    // Each folder adopted, by key, with the ref it is adopted as.
    let mut adopted: BTreeMap<String, Ref> = named
        .iter()
        .filter_map(|(key, refs)| {
            let widest = refs.iter().min_by(|a, b| {
                let (ca, cb) = (coverage.get(a), coverage.get(b));
                cb.cmp(&ca).then_with(|| a.cmp(b))
            })?;
            Some((key.clone(), widest.clone()))
        })
        .collect();
    let candidates: Vec<CandidateFolder> = inv
        .folders
        .iter()
        .filter_map(|e| {
            CandidateFolder::from_entry(e).map(|mut c| {
                if c.toc.is_none() && !e.unreadable {
                    c.toc = folder_toc(target, &c.folder);
                }
                c
            })
        })
        .filter(|c| c.toc.is_some())
        .collect();
    // The folders only entries installed here name: leftovers, whatever their TOCs say.
    let spare: BTreeSet<&str> = inv
        .folders
        .iter()
        .filter(|e| e.class == FolderClass::Unmanaged)
        .filter(|e| {
            FolderName::try_from(e.name.clone()).is_ok_and(|name| {
                let refs = catalog.naming(&name);
                !refs.is_empty() && refs.iter().all(installed)
            })
        })
        .map(|e| e.key.as_str())
        .collect();
    // The TOC groups nothing identifies, by key, each with whether its TOC names an addon
    // installed here.
    let mut unidentified: Vec<(Vec<String>, bool)> = Vec::new();
    if !candidates.is_empty() {
        let lookups = AdoptLookups {
            family: target.family,
            legacy: match target.family {
                Family::Unknown => target.rules.legacy,
                family => family.is_legacy(),
            },
            catalog: &NoCatalog,
            tukui: None,
            wowi: None,
        };
        for group in identify(&candidates, &lookups) {
            let claimed = group.claim.as_ref().and_then(|c| c.r#ref.as_ref());
            if group.tier == AdoptTier::Identified
                && let Some(r) = claimed.filter(|r| !installed(r))
            {
                // A catalog-named folder stays its entry's: the catalog outranks a TOC.
                for f in &group.folders {
                    adopted
                        .entry(f.key().to_owned())
                        .or_insert_with(|| r.clone());
                }
            } else {
                unidentified.push((
                    group.folders.iter().map(|f| f.key().to_owned()).collect(),
                    claimed.is_some_and(installed),
                ));
            }
        }
    }
    let names: BTreeMap<&str, &str> = inv
        .folders
        .iter()
        .filter(|e| e.class == FolderClass::Unmanaged)
        .map(|e| (e.key.as_str(), e.name.as_str()))
        .collect();
    let spelled = |key: &str| {
        (
            key.to_owned(),
            names
                .get(key)
                .map_or_else(|| key.to_owned(), |n| (*n).to_owned()),
        )
    };
    let mut by_ref: BTreeMap<&Ref, BTreeMap<String, String>> = BTreeMap::new();
    for (key, r) in &adopted {
        let (key, name) = spelled(key);
        by_ref.entry(r).or_default().insert(key, name);
    }
    let mut placed: BTreeSet<&str> = adopted.keys().map(String::as_str).collect();
    let mut out: Vec<UnmanagedGroup> = by_ref
        .into_iter()
        .map(|(r, folders)| UnmanagedGroup {
            folders,
            r#ref: Some(r.clone()),
            leftover: false,
        })
        .collect();
    let is_spare =
        |folders: &BTreeMap<String, String>| folders.keys().any(|k| spare.contains(k.as_str()));
    for (keys, named_here) in &unidentified {
        let folders: BTreeMap<String, String> = keys
            .iter()
            .filter(|k| placed.insert(k.as_str()))
            .map(|k| spelled(k.as_str()))
            .collect();
        if !folders.is_empty() {
            out.push(UnmanagedGroup {
                leftover: *named_here || is_spare(&folders),
                folders,
                r#ref: None,
            });
        }
    }
    // A folder with no TOC to group it by, or one of a case pair: alone.
    for &key in names.keys() {
        if placed.insert(key) {
            let folders = BTreeMap::from([spelled(key)]);
            out.push(UnmanagedGroup {
                leftover: is_spare(&folders),
                folders,
                r#ref: None,
            });
        }
    }
    out
}

/// Every target at a glance, from the targets, the machine's own issues and the
/// recommendations.
fn summary(
    targets: &[StatusTarget],
    machine: &[Issue],
    commands: &[CommandHint],
    widget_outdated: bool,
) -> Summary {
    let mut issues = SeverityCounts::default();
    for t in targets {
        issues.add(&t.issues);
    }
    issues.add(machine);
    let with_updates: Vec<&StatusTarget> =
        targets.iter().filter(|t| t.updates.available > 0).collect();
    let updates = SummaryUpdates {
        available: with_updates.iter().map(|t| t.updates.available).sum(),
        auto_ready: with_updates
            .iter()
            .map(|t| t.updates.available.saturating_sub(t.updates.too_new))
            .sum(),
        targets: with_updates.iter().map(|t| t.id.clone()).collect(),
    };
    let with_errors: Vec<&StatusTarget> = targets.iter().filter(|t| t.errors.new > 0).collect();
    let errors = SummaryErrors {
        new: with_errors.iter().map(|t| t.errors.new).sum(),
        targets: with_errors.iter().map(|t| t.id.clone()).collect(),
    };
    let state = summary_state(&issues, errors.new, updates.available);
    Summary {
        targets: targets.len(),
        running: targets
            .iter()
            .filter(|t| t.running == Some(true))
            .map(|t| t.id.clone())
            .collect(),
        updates,
        issues,
        errors,
        check_due: commands.iter().any(|c| c.action() == Action::CheckUpdates),
        widget_outdated,
        state,
    }
}

/// The most pressing state: a P0 or P1 issue, then new Lua errors, then updates.
fn summary_state(issues: &SeverityCounts, new_errors: usize, updates: usize) -> SummaryState {
    if issues.urgent() {
        SummaryState::Attention
    } else if new_errors > 0 {
        SummaryState::Errors
    } else if updates > 0 {
        SummaryState::Updates
    } else {
        SummaryState::Idle
    }
}

/// What bare `undo` would revert now. `--cached` asks the history projection (`tail`:
/// `Some`, holding it when it is fresh) and says `unknown` when it cannot tell (M3-D37);
/// plain `status` reads the whole history. Neither writes anything.
fn last_change(
    world: &World,
    tail: Option<&Option<HistoryTail>>,
    read: Option<&HistoryRead>,
) -> (Option<LastChange>, LastChangeState) {
    let empty = match std::fs::metadata(world.paths.history_file()) {
        Ok(meta) => meta.len() == 0,
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    };
    if empty {
        // No history (a fresh home): nothing to undo, known without a projection.
        return (None, LastChangeState::Ok);
    }
    if let Some(tail) = tail {
        return match tail.as_ref().map(|t| (t, t.answer())) {
            Some((tail, Answer::Found(run))) => {
                let entries: Vec<&HistoryEntry> = run.iter().collect();
                let chain = entries.first().map(|e| tail.chain_of(e));
                (
                    Some(change_of(world, &entries, chain.unwrap_or_default())),
                    LastChangeState::Ok,
                )
            }
            Some((_, Answer::Nothing { complete: true })) => (None, LastChangeState::Ok),
            _ => (None, LastChangeState::Unknown),
        };
    }
    let Some(read) = read else {
        return (None, LastChangeState::Unknown);
    };
    match history::newest_run(&read.entries, None, None) {
        Some(found) => {
            let chain = found
                .entries
                .first()
                .map(|e| history::chain_in(&read.entries, e));
            (
                Some(change_of(world, &found.entries, chain.unwrap_or_default())),
                LastChangeState::Ok,
            )
        }
        None => (None, LastChangeState::Ok),
    }
}

/// The last change a run's transactions (`entries`, newest first) make up; `chain` is
/// where its newest transaction's chain of undos leads.
fn change_of(world: &World, entries: &[&HistoryEntry], chain: ChainEnd) -> LastChange {
    let mut changes = LastChanges::default();
    let mut targets: Vec<String> = Vec::new();
    for e in entries {
        let c = ChangeCounts::of(&e.ops);
        changes.added += c.added;
        changes.replaced += c.replaced;
        changes.removed += c.removed;
        changes.recorded += c.recorded;
        changes.restored += c.restored;
        // A repair names the clients it touched, or, having touched a client's files
        // without naming it, every registered one.
        let ids: Vec<String> = match e.reach() {
            Reach::Targets(keys) => keys.into_iter().map(|key| world.target_id(key)).collect(),
            Reach::Every => world
                .registry
                .targets
                .iter()
                .map(|t| t.id.clone())
                .collect(),
        };
        for id in ids {
            if !targets.contains(&id) {
                targets.push(id);
            }
        }
    }
    targets.sort();
    let newest = entries.first();
    let run = newest.and_then(|e| e.run);
    let argv: Vec<String> = match (run, newest) {
        (Some(run), _) => ["omaddons", "undo", "--run"]
            .map(str::to_owned)
            .into_iter()
            .chain([run.to_string()])
            .collect(),
        (None, Some(e)) => vec!["omaddons".into(), "undo".into(), e.tx.to_string()],
        (None, None) => vec!["omaddons".into(), "undo".into()],
    };
    LastChange {
        run,
        kind: newest.map_or(TxKind::Undo, |e| e.kind),
        original: chain.original,
        redo: chain.redo,
        at: newest.map_or_else(crate::clock::now, |e| e.at),
        actor: newest.map_or(Actor::Human, |e| e.actor),
        reason: newest.and_then(|e| e.reason.clone()),
        targets,
        changes,
        undo: UndoCommand {
            command: shell_words::join(&argv),
            argv,
        },
    }
}

/// The tiers `status` runs (M4-D29): the `cached` rows under `--cached`, else the
/// `cached` and `quick` rows. `--deep` runs the same rows: its depth reaches the issues
/// through the drift report it seeds.
pub(crate) fn status_tiers(args: &StatusArgs) -> &'static [Tier] {
    if args.cached {
        &[Tier::Cached]
    } else {
        &[Tier::Cached, Tier::Quick]
    }
}

/// Each check `status` could not make (a layer it reads could not be loaded), as a `-v`
/// note: `status: <fm id> not checked (<reason>)`, with ` on <client>` for one client.
/// Never a data key or an issue: `doctor` reports each in `skipped[]` (§8.1 rule 2).
pub(crate) fn skipped_notes(skipped: &[Skipped]) -> Vec<String> {
    skipped
        .iter()
        .map(|s| {
            let mut note = format!("status: {} not checked ({})", s.id, wire(s.reason));
            if let Some(target) = &s.target {
                note.push_str(&format!(" on {}", target.id));
            }
            note
        })
        .collect()
}

/// One issue as the human view prints it, under its client or after them all:
/// `  P2 <title> → <remediation>`. A forced repair shows its explain command first, so a
/// person reads the evidence before consenting (M4-D38): `  P0 <title> → <explain> (read
/// it before the forced repair: <remediation>)`.
fn issue_line(issue: &Issue) -> String {
    let mut line = format!("  {} {}", wire(issue.severity), issue.title);
    match &issue.remediation.command {
        Some(command) if issue.remediation.forced() => line.push_str(&format!(
            " → {} (read it before the forced repair: {command})",
            issue.explain.command
        )),
        Some(command) => line.push_str(&format!(" → {command}")),
        None => {}
    }
    line
}

/// Whether `status --check` fails (M4-D53): an attention item on a client, an interrupted
/// change no listed client carries (`unattributed`), or a P0 or P1 issue, a client's or
/// the machine's. P2 and P3 issues alone never do: `--check` stays a health check.
/// `data.needs_attention` is this value, so it holds whenever `summary.state` is
/// `attention` for an urgent issue.
fn needs_attention(targets: &[StatusTarget], machine: &[Issue], unattributed: bool) -> bool {
    unattributed
        || targets
            .iter()
            .any(|t| !t.attention.is_empty() || t.issues.iter().any(Issue::urgent))
        || machine.iter().any(Issue::urgent)
}

/// The `--check` failure's message and fix, the first that applies: the first attention
/// item's (`attention`, as [`recommendations`] gives it), then the interrupted change no
/// listed client carries ([`journal_fix`]), then the most urgent P0 or P1 issue's
/// ([`urgent_fix`]).
fn check_fix(
    targets: &[StatusTarget],
    machine: &[Issue],
    attention: Option<(String, Suggestion)>,
) -> Option<(String, Suggestion)> {
    attention
        .or_else(|| journal_fix(machine, None))
        .or_else(|| urgent_fix(targets, machine))
}

/// The most urgent P0 or P1 issue's `--check` message and fix: by severity, then the
/// clients in `status`'s order with the machine's issues last, then the issue's id. A
/// client's issue reads `<client id>: <title>`, the machine's `<title>`; its fix is
/// [`issue_fix`].
fn urgent_fix(targets: &[StatusTarget], machine: &[Issue]) -> Option<(String, Suggestion)> {
    let on_clients = targets.iter().enumerate().flat_map(|(at, t)| {
        t.issues
            .iter()
            .map(move |issue| (at, Some(t.id.as_str()), issue))
    });
    let on_machine = machine.iter().map(|issue| (targets.len(), None, issue));
    let (_, client, issue) = on_clients
        .chain(on_machine)
        .filter(|(_, _, issue)| issue.urgent())
        .min_by_key(|(at, _, issue)| (issue.severity, *at, issue.id))?;
    let message = match client {
        Some(id) => format!("{id}: {}", issue.title),
        None => issue.title.clone(),
    };
    Some((message, issue_fix(issue)))
}

/// An issue's `--check` fix: its remediation's argv, or its advice. A forced repair is
/// read before it is consented to (M4-D38): its `doctor explain`, never an argv with
/// `--force --yes` that a caller might run as is.
fn issue_fix(issue: &Issue) -> Suggestion {
    match &issue.remediation.argv {
        Some(_) if issue.remediation.forced() => Suggestion::command(issue.explain.argv.clone()),
        Some(argv) => Suggestion::command(argv.clone()),
        None => Suggestion::text(issue.remediation.command.clone().unwrap_or_default()),
    }
}

/// The `--check` fix for a scope's interrupted changes: its most blocking journal issue
/// (by severity, `journal-pending` last within one), with that issue's own fix
/// (`issue_fix`), the one `status` prints beside it (omad-8c50i.34). A settleable change
/// keeps its message and offers its runnable `doctor fix`; a stuck one names its state,
/// with its `doctor explain` (or its advice). `target` is the client's id; `None` for the
/// machine's.
fn journal_fix(issues: &[Issue], target: Option<&str>) -> Option<(String, Suggestion)> {
    let issue = issues
        .iter()
        .filter(|i| JOURNAL_ROWS.contains(&i.id))
        .min_by_key(|i| (i.severity, i.id == ids::JOURNAL_PENDING))?;
    // A stuck journal's set-aside is forced: its `doctor explain`.
    let fix = issue_fix(issue);
    if issue.id == ids::JOURNAL_PENDING
        && let Some(id) = target
    {
        return Some((
            format!("an interrupted transaction for {id} awaits recovery"),
            fix,
        ));
    }
    let message = match target {
        Some(id) => format!("{id}: {}", issue.title),
        None => issue.title.clone(),
    };
    Some((message, fix))
}

/// `targets rm <id>`, the fix for a client whose directory is gone.
pub(crate) fn forget_target_hint(target: &str) -> CommandHint {
    CommandHint::new(Action::ForgetTarget, ["omaddons", "targets", "rm", target])
}

/// `list -t <id> -v`, the look at a target's degraded addons.
pub(crate) fn inspect_hint(target: &str) -> CommandHint {
    CommandHint::new(Action::Inspect, ["omaddons", "list", "-t", target, "-v"])
}

/// The bare `update` and `adopt` hints (several clients have updates, or addons to take
/// over) under `-t <selector>`: a hint is never wider than the selection it answers, and
/// a bare one reaches every client.
pub(super) fn scope_hints(commands: &mut [CommandHint], selector: &str) {
    for hint in commands.iter_mut() {
        let action = hint.action();
        let path = match action {
            Action::Update => "update",
            Action::Adopt => "adopt",
            _ => continue,
        };
        if hint.argv() == ["omaddons", path] {
            *hint = CommandHint::new(action, ["omaddons", path, "-t", selector]);
        }
    }
}

/// The `adopt` hints for the clients `with` something to take over, folded as `update`'s
/// are (omad-take-over-follow-ups-hh9z7.1): none, `adopt -t <id>` for one, one bare
/// `adopt` for several. When a client of the selection cannot be read (`unreadable`),
/// each client is named instead: `adopt --apply` over a selection holding one is refused
/// whole, so a bare take-over of them all would lead nowhere.
fn folded_adopt_hints(with: &[&str], unreadable: bool) -> Vec<CommandHint> {
    match with {
        [] => Vec::new(),
        [one] => vec![adopt_hint(one)],
        several if unreadable => several.iter().map(|id| adopt_hint(id)).collect(),
        _ => vec![CommandHint::new(Action::Adopt, ["omaddons", "adopt"])],
    }
}

/// The commands `status` recommends, in M2's order: (1) journal and state fixes (none
/// have a command), (2) `reinstall` (E3), (3) `update`, one for all targets with
/// updates or `-t` when only one has them, (4) `adopt` (E5.3), folded the same way
/// ([`folded_adopt_hints`]), (5) `check_updates` when `check_due`, then
/// `check_errors` when a target's Lua errors are stale or unchecked, each target's
/// backup hints, and `reinstall_widget` for an outdated bar widget (M3), (6)
/// `remove_orphans` (C6), (7) the attention fixes (target order, then item order); then
/// a look at unmanaged folders. Also the first attention item's message and fix, for
/// `--check`.
///
/// `widget_reinstall`: a widget an older omaddons rendered, serving this state, which
/// `omarchy install` replaces (a checkout of another contract has no command here).
fn recommendations(
    targets: &[StatusTarget],
    check_due: bool,
    widget_reinstall: bool,
) -> (Vec<CommandHint>, Option<(String, Suggestion)>) {
    let (fixes, first) = attention_fixes(targets);
    let mut commands: Vec<CommandHint> = targets
        .iter()
        .flat_map(|t| {
            t.drift
                .iter()
                .filter(|d| needs_reinstall(d.state))
                .map(|d| reinstall_hint(&d.addon, &t.id))
        })
        .take(REINSTALL_HINTS_MAX)
        .collect();
    let with_updates: Vec<&StatusTarget> =
        targets.iter().filter(|t| t.updates.available > 0).collect();
    match with_updates.as_slice() {
        [] => {}
        [one] => commands.push(CommandHint::new(
            Action::Update,
            ["omaddons", "update", "-t", one.id.as_str()],
        )),
        _ => commands.push(CommandHint::new(Action::Update, ["omaddons", "update"])),
    }
    // A catalog addon found unmanaged: the adopt report says what it is, one for every
    // client with some as for updates. Unknown-only folders keep the plain look below.
    let with_takeovers: Vec<&str> = targets
        .iter()
        .filter(|t| t.adoptable > 0)
        .map(|t| t.id.as_str())
        .collect();
    commands.extend(folded_adopt_hints(
        &with_takeovers,
        targets.iter().any(|t| t.addons_unreadable),
    ));
    if check_due {
        commands.push(CommandHint::new(
            Action::CheckUpdates,
            ["omaddons", "outdated"],
        ));
    }
    // Never for a read that was incomplete: reading it again would not complete it.
    if targets.iter().any(|t| t.errors.worth_checking()) {
        commands.push(CommandHint::new(
            Action::CheckErrors,
            ["omaddons", "errors"],
        ));
    }
    for t in targets {
        if let Some(backups) = &t.backups {
            commands.extend(backups_status::hints(&t.id, backups));
        }
    }
    if widget_reinstall {
        commands.push(omarchy_status::reinstall_hint());
    }
    for t in targets.iter().filter(|t| !t.orphan_names.is_empty()) {
        let argv =
            crate::cli::with_operands(&["omaddons", "remove"], &t.orphan_names, &["-t", &t.id]);
        commands.push(CommandHint::new(Action::RemoveOrphans, argv));
    }
    commands.extend(fixes);
    // Only folders the player has not left alone: the look is for deciding about them.
    for t in targets
        .iter()
        .filter(|t| t.folders.unmanaged as usize > t.ignored && t.adoptable == 0)
    {
        commands.push(CommandHint::new(
            Action::ListUnmanaged,
            ["omaddons", "list", "-t", t.id.as_str(), "--unmanaged"],
        ));
    }
    (commands, first)
}

/// The commands that address each target's attention items (target order, then item
/// order), and the first item's message and fix.
fn attention_fixes(targets: &[StatusTarget]) -> (Vec<CommandHint>, Option<(String, Suggestion)>) {
    let mut commands = Vec::new();
    let mut first: Option<(String, Suggestion)> = None;
    for t in targets {
        for a in &t.attention {
            let (message, fix, hint) = match a {
                Attention::JournalPending => {
                    let (message, fix) = journal_fix(&t.issues, Some(&t.id)).unwrap_or_else(|| {
                        (
                            format!("an interrupted transaction for {} awaits recovery", t.id),
                            Suggestion::text(
                                "run any omaddons command that changes addons (install, remove, undo); it recovers the transaction first",
                            ),
                        )
                    });
                    (message, fix, None)
                }
                Attention::StateVersionNewer => (
                    format!(
                        "{} record was written by a newer omaddons",
                        crate::output::possessive(&t.id)
                    ),
                    Suggestion::text("upgrade omaddons"),
                    None,
                ),
                Attention::TargetMissing => {
                    let hint = forget_target_hint(&t.id);
                    (
                        format!(
                            "{} client is gone or no longer installed",
                            crate::output::possessive(&t.id)
                        ),
                        Suggestion::command(hint.argv().to_vec()),
                        Some(hint),
                    )
                }
                Attention::AddonDegraded => {
                    let hint = inspect_hint(&t.id);
                    (
                        format!("{} has {} degraded addon(s)", t.id, t.addons.degraded),
                        Suggestion::command(hint.argv().to_vec()),
                        Some(hint),
                    )
                }
                // The warning's own words and fix: what to do depends on the cause.
                Attention::AddonsUnreadable => {
                    let (message, fix) = t.unreadable.clone().unwrap_or_else(|| {
                        (
                            format!("{} addons cannot be read", crate::output::possessive(&t.id)),
                            Suggestion::command(["omaddons", "status", "-t", t.id.as_str()]),
                        )
                    });
                    (message, fix, None)
                }
                // Their `reinstall` hints come first among the recommendations.
                Attention::AddonModified | Attention::AddonFolderMissing => {
                    let (state, what) = if matches!(a, Attention::AddonModified) {
                        (DriftState::Modified, "modified")
                    } else {
                        (DriftState::Missing, "missing folders")
                    };
                    let drifted: Vec<&DriftItem> =
                        t.drift.iter().filter(|d| d.state == state).collect();
                    let fix = drifted.first().map_or_else(
                        || Suggestion::command(["omaddons", "status", "-t", t.id.as_str()]),
                        |d| Suggestion::command(reinstall_hint(&d.addon, &t.id).argv().to_vec()),
                    );
                    (
                        format!("{}: {} addon(s) {what}", t.id, drifted.len()),
                        fix,
                        None,
                    )
                }
            };
            if first.is_none() {
                first = Some((message, fix));
            }
            commands.extend(hint);
        }
    }
    (commands, first)
}

/// The names of `record`'s orphans, sorted ignoring case.
fn orphans(record: &TargetRecord) -> Vec<String> {
    let names = record.addons.values().filter(|a| a.is_orphan());
    crate::engine::edit::sorted_names(names.map(|a| a.name.clone()))
}

/// The addons installed under `--any-flavor`, sorted ignoring case.
fn any_flavor(record: &TargetRecord) -> Vec<String> {
    let names = record.addons.values().filter(|a| a.any_flavor);
    crate::engine::edit::sorted_names(names.map(|a| a.name.clone()))
}

fn counts(record: &TargetRecord) -> AddonCounts {
    AddonCounts {
        total: record.addons.len(),
        degraded: record
            .addons
            .values()
            .filter(|a| a.state == AddonState::Degraded)
            .count(),
    }
}

/// A unit enum's wire name.
fn wire<T: Serialize>(value: T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// What a client is, as a column: the names of its game modes when it runs several
/// (`Classic Era · Hardcore · Season of Discovery`), else its family.
pub(super) fn modes_or_family(modes: &[ModeName], family: Family) -> String {
    if modes.len() > 1 {
        let names: Vec<&str> = modes.iter().map(|m| m.name.as_str()).collect();
        return names.join(" · ");
    }
    wire(family)
}

/// A retail-like target with `available` updates, `attention` and `unmanaged` folders,
/// for unit tests.
#[cfg(test)]
pub(crate) fn test_target(
    id: &str,
    available: usize,
    attention: &[Attention],
    unmanaged: u32,
) -> StatusTarget {
    StatusTarget {
        id: id.to_owned(),
        display_name: "Retail".to_owned(),
        key: None,
        registered: true,
        default: false,
        family: Family::Mainline,
        kind: TargetKind::Live,
        install_kind: InstallKind::Battlenet,
        product: None,
        modes: Vec::new(),
        version: ClientVersion::new(12, 1, 5),
        interface: 120_105,
        label: None,
        running: Some(false),
        missing: attention.contains(&Attention::TargetMissing),
        addons_unreadable: attention.contains(&Attention::AddonsUnreadable),
        unreadable: None,
        folders: Counts {
            unmanaged,
            ..Counts::default()
        },
        addons: AddonCounts {
            total: 1,
            degraded: usize::from(attention.contains(&Attention::AddonDegraded)),
        },
        updates: UpdateCounts {
            available,
            ..UpdateCounts::default()
        },
        drift: Vec::new(),
        adoptable: 0,
        adoptable_addons: 0,
        ignored: 0,
        orphans: 0,
        orphan_names: Vec::new(),
        any_flavor_addons: Vec::new(),
        attention: attention.to_vec(),
        issues: Vec::new(),
        errors: TargetErrors::uncaptured(CoverageState::Complete),
        backups: None,
        undo_snapshots: None,
        client_dir: None,
        install_root: None,
        exe_name: None,
    }
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;

    use super::test_target as target;
    use super::*;

    #[test]
    fn the_summary_state_takes_the_most_pressing() {
        let counts = |p0, p1, p2| SeverityCounts { p0, p1, p2, p3: 0 };
        assert_eq!(
            summary_state(&counts(1, 0, 0), 2, 3),
            SummaryState::Attention
        );
        assert_eq!(
            summary_state(&counts(0, 1, 0), 0, 0),
            SummaryState::Attention
        );
        assert_eq!(
            summary_state(&counts(0, 0, 4), 2, 3),
            SummaryState::Errors,
            "a P2 issue is not urgent"
        );
        assert_eq!(summary_state(&counts(0, 0, 0), 0, 3), SummaryState::Updates);
        assert_eq!(summary_state(&counts(0, 0, 1), 0, 0), SummaryState::Idle);
    }

    #[test]
    fn the_summary_counts_every_target() {
        let mut gone = target("gone", 0, &[Attention::TargetMissing], 0);
        gone.issues = crate::app::issues::tests::registry_issues(&gone, &[], false);
        let mut retail = target("retail", 2, &[], 0);
        retail.running = Some(true);
        let classic = target("classic", 1, &[], 0);
        let check = CommandHint::new(Action::CheckUpdates, ["omaddons", "outdated"]);
        let s = summary(&[classic, gone, retail], &[], &[check], false);
        assert_eq!(s.targets, 3);
        assert_eq!(s.running, ["retail"]);
        assert_eq!(
            (s.updates.available, s.updates.targets.clone()),
            (3, vec!["classic".to_owned(), "retail".to_owned()])
        );
        assert_eq!((s.issues.p2, s.issues.total()), (1, 1));
        assert!(s.check_due);
        assert_eq!(s.state, SummaryState::Updates);
        assert_eq!(
            summary_line(&s, false),
            "3 updates on 2 clients · 1 issue (P2) · retail running"
        );
        assert_eq!(
            summary_line(
                &summary(&[target("retail", 0, &[], 0)], &[], &[], false),
                false
            ),
            "Nothing needs doing"
        );
    }

    /// A target's errors block with `new` new and `received` received errors.
    fn lua(state: errors_status::ErrorsState, new: usize, received: usize) -> TargetErrors {
        TargetErrors {
            capture: crate::app::errors::CaptureState::Buggrabber,
            state,
            new,
            total: new + 1,
            received,
            ..TargetErrors::uncaptured(CoverageState::Complete)
        }
    }

    #[test]
    fn new_local_errors_count_and_received_ones_never_do() {
        use errors_status::ErrorsState;
        let mut retail = target("retail", 2, &[], 0);
        retail.errors = lua(ErrorsState::Ok, 4, 0);
        let mut classic = target("classic", 0, &[], 0);
        classic.errors = lua(ErrorsState::Ok, 0, 3);
        let s = summary(&[classic.clone(), retail], &[], &[], false);
        assert_eq!(
            (s.errors.new, s.errors.targets.clone()),
            (4, vec!["retail".to_owned()])
        );
        assert_eq!(s.state, SummaryState::Errors, "errors outrank updates");
        assert_eq!(
            summary_line(&s, false),
            "2 updates on 1 client · 4 new Lua errors on 1 client"
        );
        let s = summary(&[classic], &[], &[], false);
        assert_eq!((s.errors.new, s.state), (0, SummaryState::Idle));
        assert_eq!(summary_line(&s, false), "Nothing needs doing");
    }

    /// A client whose addons could not be read leads the first line, which then never
    /// says that nothing needs doing; the row flag follows the attention item.
    #[test]
    fn an_unreadable_client_leads_the_first_line() {
        let era = target("era", 0, &[Attention::AddonsUnreadable], 0);
        assert!(era.addons_unreadable);
        let fine = target("classic", 0, &[], 0);
        let rows = [fine.clone(), era.clone()];
        let s = summary(&rows, &[], &[], false);
        assert_eq!(first_line(&s, &rows, false), "AddOns of era cannot be read");
        assert!(needs_attention(&rows, &[], false));

        let rows = [target("retail", 2, &[], 0), era.clone()];
        let s = summary(&rows, &[], &[], false);
        assert_eq!(
            first_line(&s, &rows, false),
            "AddOns of era cannot be read · 2 updates on 1 client"
        );
        // A registered client carries the doctor's finding, which the issues count: the
        // line does not say it twice.
        let mut found = era;
        found.issues = vec![issue_with(
            ids::ADDONS_UNREADABLE,
            issues::Severity::P1,
            "The AddOns folder cannot be read",
            None,
        )];
        let rows = [fine.clone(), found];
        let s = summary(&rows, &[], &[], false);
        assert_eq!(s.state, SummaryState::Attention);
        assert_eq!(first_line(&s, &rows, false), "1 issue (P1)");
        let rows = [fine];
        let s = summary(&rows, &[], &[], false);
        assert_eq!(first_line(&s, &rows, false), "Nothing needs doing");
        assert!(!needs_attention(&rows, &[], false));
    }

    /// `--check` fails with the unreadable client's own cause and fix, and a row built
    /// without one (a test's) still names the client.
    #[test]
    fn the_check_fix_of_an_unreadable_client_is_its_cause() {
        let mut era = target("era", 0, &[Attention::AddonsUnreadable], 0);
        let (_, first) = attention_fixes(std::slice::from_ref(&era));
        assert_eq!(
            first,
            Some((
                "era's addons cannot be read".to_owned(),
                Suggestion::command(["omaddons", "status", "-t", "era"])
            ))
        );
        let cause = (
            "era's addons cannot be read: AddOns is a link that leads nowhere".to_owned(),
            Suggestion::text("restore or mount the drive"),
        );
        era.unreadable = Some(cause.clone());
        let (commands, first) = attention_fixes(&[era]);
        assert_eq!(first, Some(cause));
        assert!(commands.is_empty());
    }

    #[test]
    fn errors_are_checked_again_only_when_stale_or_unchecked() {
        use errors_status::ErrorsState;
        let with = |state| {
            let mut t = target("retail", 0, &[], 0);
            t.errors = lua(state, 1, 0);
            recommendations(&[t], true, false).0
        };
        for state in [ErrorsState::Stale, ErrorsState::Unchecked] {
            let commands = with(state);
            assert_eq!(
                actions(&commands),
                ["check_updates", "check_errors"],
                "{state:?}"
            );
            assert_eq!(commands[1].argv(), ["omaddons", "errors"]);
            assert_eq!(
                serde_json::to_value(&commands[1]).unwrap()["destructive"],
                false
            );
        }
        for state in [
            ErrorsState::Ok,
            ErrorsState::Partial,
            ErrorsState::Unreadable,
        ] {
            assert_eq!(actions(&with(state)), ["check_updates"], "{state:?}");
        }
    }

    #[test]
    fn staleness_is_age_past_the_interval_or_a_future_check() {
        let now = Timestamp::now();
        let six_hours = Duration::from_secs(6 * 3600);
        let ago = |hours: i64| now - SignedDuration::from_hours(hours);
        assert!(
            !is_stale(None, now, six_hours),
            "never checked is not stale"
        );
        assert!(!is_stale(Some(ago(1)), now, six_hours));
        assert!(is_stale(Some(ago(7)), now, six_hours));
        assert!(!is_stale(Some(ago(7)), now, Duration::from_secs(48 * 3600)));
        assert!(is_stale(
            Some(now + SignedDuration::from_mins(5)),
            now,
            six_hours
        ));
    }

    fn actions(commands: &[CommandHint]) -> Vec<String> {
        commands
            .iter()
            .map(|c| c.action().wire().to_owned())
            .collect()
    }

    /// Under `-t`, the update and take-over hints for several clients name the same
    /// selector; one already naming its client, and any other hint, is left as it is.
    #[test]
    fn the_update_and_adopt_hints_are_never_wider_than_the_selection() {
        let mut commands = vec![
            CommandHint::new(Action::Update, ["omaddons", "update"]),
            CommandHint::new(Action::Update, ["omaddons", "update", "-t", "era"]),
            CommandHint::new(Action::Adopt, ["omaddons", "adopt"]),
            CommandHint::new(Action::Adopt, ["omaddons", "adopt", "-t", "era"]),
            CommandHint::new(Action::CheckUpdates, ["omaddons", "outdated"]),
        ];
        scope_hints(&mut commands, "vanilla");
        let argvs: Vec<Vec<String>> = commands.iter().map(|c| c.argv().to_vec()).collect();
        assert_eq!(
            argvs,
            [
                vec!["omaddons", "update", "-t", "vanilla"],
                vec!["omaddons", "update", "-t", "era"],
                vec!["omaddons", "adopt", "-t", "vanilla"],
                vec!["omaddons", "adopt", "-t", "era"],
                vec!["omaddons", "outdated"],
            ]
            .map(|argv| argv.into_iter().map(str::to_owned).collect::<Vec<_>>())
        );
    }

    /// omad-take-over-follow-ups-hh9z7.1: take-overs fold as updates do. No client with
    /// something to take over, no hint; one, `adopt -t <id>`; several, one bare `adopt`;
    /// several with a client that cannot be read, each named, since `adopt --apply` over
    /// a selection holding it is refused whole.
    #[test]
    fn take_over_hints_fold_into_one_unless_a_client_cannot_be_read() {
        let adopts = |targets: &[StatusTarget]| -> Vec<Vec<String>> {
            recommendations(targets, false, false)
                .0
                .iter()
                .filter(|c| c.action() == Action::Adopt)
                .map(|c| c.argv().to_vec())
                .collect()
        };
        let owned = |argv: &[&str]| argv.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        let offering = |id: &str, n: usize| {
            let mut t = target(id, 0, &[], 2);
            t.adoptable = n;
            t.adoptable_addons = n;
            t
        };
        assert!(adopts(&[target("retail", 0, &[], 2)]).is_empty());
        assert_eq!(
            adopts(&[offering("retail", 2), target("era", 0, &[], 0)]),
            [owned(&["omaddons", "adopt", "-t", "retail"])]
        );
        let three = [
            offering("retail", 2),
            offering("classic", 1),
            offering("era", 1),
        ];
        assert_eq!(adopts(&three), [owned(&["omaddons", "adopt"])]);
        let mut unreadable = target("ptr", 0, &[Attention::AddonsUnreadable], 0);
        unreadable.addons_unreadable = true;
        let mut with_unreadable = three.to_vec();
        with_unreadable.push(unreadable);
        assert_eq!(
            adopts(&with_unreadable),
            [
                owned(&["omaddons", "adopt", "-t", "retail"]),
                owned(&["omaddons", "adopt", "-t", "classic"]),
                owned(&["omaddons", "adopt", "-t", "era"]),
            ]
        );
        // In M2's order: after the updates, before the check.
        let mut first = offering("retail", 2);
        first.updates.available = 1;
        let (commands, _) = recommendations(&[first, offering("era", 1)], true, false);
        assert_eq!(actions(&commands), ["update", "adopt", "check_updates"]);
    }

    #[test]
    fn recommendations_come_in_m2_order() {
        let targets = [
            target("classic", 1, &[Attention::AddonDegraded], 2),
            target("gone", 0, &[Attention::TargetMissing], 0),
            target("retail", 3, &[], 1),
        ];
        let (commands, first) = recommendations(&targets, true, false);
        assert_eq!(
            actions(&commands),
            [
                "update",
                "check_updates",
                "inspect",
                "forget_target",
                "list_unmanaged",
                "list_unmanaged"
            ]
        );
        assert_eq!(commands[0].argv(), ["omaddons", "update"], "every target");
        assert!(
            first.is_some_and(|(m, _)| m.contains("classic")),
            "first fix from attention"
        );

        // One target with updates is named; no check due, no check hint.
        let (commands, _) = recommendations(&[target("retail", 2, &[], 0)], false, false);
        assert_eq!(actions(&commands), ["update"]);
        assert_eq!(commands[0].argv(), ["omaddons", "update", "-t", "retail"]);
        assert_eq!(
            serde_json::to_value(&commands[0]).unwrap()["destructive"],
            false
        );
        let (commands, first) = recommendations(&[target("retail", 0, &[], 0)], false, false);
        assert!(commands.is_empty() && first.is_none());
    }

    /// omad-take-over-follow-ups-hh9z7.3: an unmanaged addon's folders come primary
    /// first: the one its catalog name or repository names, else the one the others
    /// extend, then the rest by key.
    #[test]
    fn an_unmanaged_addon_lists_its_primary_folder_first() {
        let group = |folders: &[&str], source: Option<&str>| UnmanagedGroup {
            folders: folders
                .iter()
                .map(|f| (f.to_ascii_lowercase(), (*f).to_owned()))
                .collect(),
            r#ref: source.map(|r| r.parse().unwrap()),
            leftover: false,
        };
        let repository = group(&["Addon", "Zed", "Zed_Core"], Some("gh:o/zed"));
        assert_eq!(repository.primary_first(None), ["Zed", "Addon", "Zed_Core"]);
        assert_eq!(
            repository.primary_first(Some("Addon")),
            ["Addon", "Zed", "Zed_Core"],
            "the catalog's name outranks the repository's"
        );
        assert_eq!(
            group(&["Mod_Config", "Mod"], None).primary_first(None),
            ["Mod", "Mod_Config"]
        );
        assert_eq!(group(&["Alone"], None).primary_first(None), ["Alone"]);
    }

    /// omad-take-over-follow-ups-hh9z7.2: folders left alone earn no take-over and no
    /// look: `adoptable` never counts them, and `list_unmanaged` waits for an unmanaged
    /// folder that is not left alone.
    #[test]
    fn folders_left_alone_earn_no_take_over_and_no_look() {
        let mut retail = target("retail", 0, &[], 3);
        retail.ignored = 3;
        let (commands, _) = recommendations(&[retail.clone()], false, false);
        assert!(commands.is_empty(), "{:?}", actions(&commands));
        retail.folders.unmanaged = 4;
        let (commands, _) = recommendations(&[retail.clone()], false, false);
        assert_eq!(actions(&commands), ["list_unmanaged"]);
        retail.adoptable = 1;
        retail.adoptable_addons = 1;
        let (commands, _) = recommendations(&[retail], false, false);
        assert_eq!(actions(&commands), ["adopt"]);
    }

    #[test]
    fn an_outdated_widget_is_recommended_after_the_checks_and_counted_once() {
        let mut retail = target("retail", 1, &[Attention::AddonDegraded], 0);
        retail.orphans = 1;
        retail.orphan_names = vec!["Ace".into()];
        let (commands, _) = recommendations(&[retail.clone()], true, true);
        assert_eq!(
            actions(&commands),
            [
                "update",
                "check_updates",
                "reinstall_widget",
                "remove_orphans",
                "inspect"
            ]
        );
        let widget = omarchy_status::WidgetInfo {
            omarchy: true,
            installed: true,
            enabled: true,
            version: Some("0.0.0".into()),
            outdated: true,
            context_matches: Some(true),
            binary: None,
            doorbell_dir: std::path::PathBuf::from("/cache/omaddons"),
            stale: Some(crate::omarchy::install::Stale::Rendered),
            checkout: false,
            contract_min: None,
        };
        use crate::app::issues::tests::registry_machine_issues;
        let machine = registry_machine_issues(Some(&widget), &[]);
        let s = summary(std::slice::from_ref(&retail), &machine, &commands, true);
        assert_eq!((s.issues.p3, s.widget_outdated), (1, true));
        assert_eq!(s.state, SummaryState::Updates, "a P3 never makes it urgent");
        assert!(registry_machine_issues(None, &[]).is_empty());
        // A pending journal no client can carry is the machine's, and urgent.
        let unreadable = (
            "01M7A1B2C3D4E5F6G7H8J9K0MN".parse().unwrap(),
            Some(journal::Unrecoverable::Unreadable),
        );
        let machine = registry_machine_issues(None, &[unreadable]);
        assert_eq!(machine[0].severity, crate::app::issues::Severity::P0);
        let s = summary(&[retail], &machine, &commands, false);
        assert_eq!(s.state, SummaryState::Attention);
    }

    #[test]
    fn orphans_are_recommended_after_the_update_check_and_before_attention() {
        let mut retail = target("retail", 1, &[Attention::AddonDegraded], 0);
        retail.orphans = 2;
        retail.orphan_names = vec!["Ace".into(), "BigWigs".into()];
        let (commands, _) = recommendations(&[retail], true, false);
        assert_eq!(
            actions(&commands),
            ["update", "check_updates", "remove_orphans", "inspect"]
        );
        assert_eq!(
            commands[2].argv(),
            ["omaddons", "remove", "Ace", "BigWigs", "-t", "retail"]
        );
        assert_eq!(
            serde_json::to_value(&commands[2]).unwrap()["destructive"],
            true
        );
        let none = target("retail", 0, &[], 0);
        assert!(recommendations(&[none], false, false).0.is_empty());
    }

    /// An orphan named like a flag comes after `--`, with the others, so the removal
    /// parses as the removal of exactly those addons.
    #[test]
    fn an_orphan_named_like_a_flag_is_removed_after_the_flags() {
        use clap::Parser;
        let mut retail = target("retail", 0, &[], 0);
        retail.orphans = 2;
        retail.orphan_names = vec!["-Ace".into(), "BigWigs".into()];
        let (commands, _) = recommendations(&[retail], false, false);
        assert_eq!(actions(&commands), ["remove_orphans"]);
        assert_eq!(
            commands[0].argv(),
            [
                "omaddons", "remove", "-t", "retail", "--", "-Ace", "BigWigs"
            ]
        );
        match crate::cli::Cli::try_parse_from(commands[0].argv()).map(|cli| cli.command) {
            Ok(Some(crate::cli::Command::Remove(args))) => {
                assert_eq!(args.addons, ["-Ace", "BigWigs"]);
            }
            other => panic!("{other:?}"), // ubs:ignore — the test's own failure
        }
    }

    #[test]
    fn reinstalls_come_first_and_at_most_five() {
        let item = |addon: &str, state| DriftItem {
            addon: addon.to_owned(),
            state,
            files: 1,
            folders: None,
        };
        let mut retail = target("retail", 1, &[Attention::AddonModified], 0);
        retail.drift = (0..6)
            .map(|i| item(&format!("A{i}"), DriftState::Modified))
            .chain([item("Z", DriftState::Unindexed)])
            .collect();
        let (commands, first) = recommendations(&[retail], false, false);
        assert_eq!(
            actions(&commands),
            [
                "reinstall",
                "reinstall",
                "reinstall",
                "reinstall",
                "reinstall",
                "update"
            ]
        );
        assert_eq!(
            commands[0].argv(),
            ["omaddons", "install", "A0", "-t", "retail", "--reinstall"]
        );
        let (message, fix) = first.unwrap();
        assert_eq!(message, "retail: 6 addon(s) modified");
        assert_eq!(fix.argv().unwrap(), commands[0].argv());
    }

    /// A `status` outcome of `targets` and the machine's own issues, nothing else:
    /// no warning, recommendation, drift line, last change or widget. `needs_attention`
    /// and the `--check` fix are `run`'s own rules over them.
    fn outcome_for(targets: Vec<StatusTarget>, machine: Vec<Issue>) -> StatusOutcome {
        let summary = summary(&targets, &machine, &[], false);
        let unattributed = machine.iter().any(|i| JOURNAL_ROWS.contains(&i.id));
        let needs_attention = needs_attention(&targets, &machine, unattributed);
        let first_fix = check_fix(
            &targets,
            &machine,
            recommendations(&targets, false, false).1,
        );
        StatusOutcome {
            data: StatusData {
                cached: false,
                targets,
                journal: JournalState {
                    pending: 0,
                    in_progress: false,
                },
                needs_attention,
                summary,
                last_change: None,
                last_change_state: LastChangeState::Ok,
                widget: None,
                github: GithubState {
                    configured: false,
                    source: TokenSource::None,
                },
                issues: machine,
            },
            warnings: Vec::new(),
            commands: Vec::new(),
            check: false,
            first_fix,
            drift_lines: Vec::new(),
            discovery: CacheStats::default(),
            notes: Vec::new(),
        }
    }

    /// `omaddons doctor explain <id> [-t <target>]`, as the doctor builds it.
    fn explain_of(id: &str, target: Option<&str>) -> issues::ExplainCommand {
        let mut argv: Vec<String> = ["omaddons", "doctor", "explain", id]
            .map(str::to_owned)
            .to_vec();
        if let Some(target) = target {
            argv.extend(["-t".to_owned(), target.to_owned()]);
        }
        issues::ExplainCommand {
            command: argv.join(" "),
            argv,
        }
    }

    /// An issue of `id` remediated by `argv`, or by advice when it has none; on retail.
    fn issue_with(
        id: &'static str,
        severity: issues::Severity,
        title: &str,
        argv: Option<&[&str]>,
    ) -> Issue {
        Issue {
            id,
            severity,
            title: title.to_owned(),
            addon: None,
            remediation: issues::Remediation {
                command: Some(argv.map_or_else(|| "advice".to_owned(), |a| a.join(" "))),
                argv: argv.map(|a| a.iter().map(|w| (*w).to_owned()).collect()),
                destructive: false,
            },
            auto_fixable: false,
            explain: explain_of(id, Some("retail")),
        }
    }

    /// `--check`'s journal fix takes the most blocking state: a stuck one names itself and
    /// gives its `doctor explain`; a settleable one keeps its message and gives the
    /// issue's own runnable `doctor fix`, the fix `status` prints beside it
    /// (omad-8c50i.34); the game-waiting one gives its advice; the machine's names its
    /// title.
    #[test]
    fn check_fix_prefers_the_blocking_state() {
        let issue = issue_with;
        let pending_argv = [
            "omaddons",
            "doctor",
            "fix",
            "--only",
            ids::JOURNAL_PENDING,
            "-t",
            "retail",
        ];
        let pending = issue(
            ids::JOURNAL_PENDING,
            issues::Severity::P0,
            "An interrupted change waits to be finished",
            Some(&pending_argv),
        );
        let too_new_argv = [
            "omaddons",
            "doctor",
            "explain",
            ids::JOURNAL_TOO_NEW,
            "-t",
            "retail",
        ];
        let too_new = issue(
            ids::JOURNAL_TOO_NEW,
            issues::Severity::P0,
            "An interrupted change was started by a newer omaddons",
            Some(&too_new_argv),
        );
        let waits = issue(
            ids::JOURNAL_WAITS_FOR_GAME,
            issues::Severity::P2,
            "An interrupted change to WTF/ waits for the game to exit",
            None,
        );
        let (message, fix) =
            journal_fix(&[pending.clone(), too_new.clone()], Some("retail")).unwrap();
        assert_eq!(
            message,
            "retail: An interrupted change was started by a newer omaddons"
        );
        assert_eq!(fix.argv().unwrap(), too_new_argv);
        let (message, fix) = journal_fix(std::slice::from_ref(&pending), Some("retail")).unwrap();
        assert_eq!(
            message,
            "an interrupted transaction for retail awaits recovery"
        );
        assert_eq!(fix.argv().unwrap(), pending_argv);
        assert_eq!(fix.display(), pending_argv.join(" "));
        let (message, fix) = journal_fix(&[waits], Some("retail")).unwrap();
        assert_eq!(
            message,
            "retail: An interrupted change to WTF/ waits for the game to exit"
        );
        assert_eq!((fix.display(), fix.argv()), ("advice", None));
        let unattributed_argv = ["omaddons", "doctor", "explain", ids::JOURNAL_UNATTRIBUTED];
        let unattributed = issue(
            ids::JOURNAL_UNATTRIBUTED,
            issues::Severity::P0,
            "An interrupted change cannot be attributed to any client, so every change is refused",
            Some(&unattributed_argv),
        );
        let (message, fix) = journal_fix(&[unattributed], None).unwrap();
        assert_eq!(
            message,
            "An interrupted change cannot be attributed to any client, so every change is refused"
        );
        assert_eq!(fix.argv().unwrap(), unattributed_argv);
        assert!(journal_fix(&[], Some("retail")).is_none());
    }

    #[test]
    fn status_tiers_by_flags() {
        let args = |cached, deep| StatusArgs {
            cached,
            check: false,
            deep,
        };
        for (case, flags, tiers) in [
            ("cached", args(true, false), &[Tier::Cached][..]),
            (
                "plain",
                args(false, false),
                &[Tier::Cached, Tier::Quick][..],
            ),
            ("deep", args(false, true), &[Tier::Cached, Tier::Quick][..]),
        ] {
            assert_eq!(status_tiers(&flags), tiers, "{case}: {flags:?}");
        }
    }

    /// omad-8c50i.25: the counts line says how many addons a take-over would adopt, as the
    /// widget's Take over does, never the folders they span.
    #[test]
    fn the_counts_line_says_adoptable_addons_not_folders() {
        let render = |adoptable: usize, addons: usize| {
            let mut retail = target("retail", 0, &[], 14);
            retail.adoptable = adoptable;
            retail.adoptable_addons = addons;
            let mut out = Vec::new();
            outcome_for(vec![retail], Vec::new())
                .render_human(&mut out, &Style::default())
                .unwrap();
            String::from_utf8(out).unwrap()
        };
        let three = render(10, 3);
        assert!(three.contains(" · 3 adoptable addons"), "{three}");
        assert!(!three.contains("10 adoptable"), "{three}");
        let one = render(8, 1);
        assert!(one.contains(" · 1 adoptable addon"), "{one}");
        assert!(!one.contains("1 adoptable addons"), "{one}");
        let none = render(0, 0);
        assert!(!none.contains("adoptable"), "{none}");
    }

    /// The machine's issues print after every client's block, the widget's not doubled
    /// (it has its `bar widget:` line); with no client, after the "No WoW client" line.
    #[test]
    fn machine_issues_print_after_the_clients() {
        let credential = issue_with(
            ids::CREDENTIAL_FILE_MODE,
            issues::Severity::P2,
            "the GitHub token file is readable by other users",
            Some(&[
                "omaddons",
                "doctor",
                "fix",
                "--only",
                ids::CREDENTIAL_FILE_MODE,
            ]),
        );
        let drift = issue_with(
            ids::WIDGET_VERSION_DRIFT,
            issues::Severity::P3,
            "The bar widget is from another omaddons build",
            Some(&["omaddons", "omarchy", "install"]),
        );
        let line = "  P2 the GitHub token file is readable by other users → omaddons doctor fix --only fm-secrets-credential-file-mode";
        let render = |outcome: StatusOutcome| {
            let mut out = Vec::new();
            outcome.render_human(&mut out, &Style::default()).unwrap();
            String::from_utf8(out).unwrap()
        };
        let mut retail = target("retail", 0, &[Attention::AddonDegraded], 0);
        retail.issues = vec![Issue {
            title: "1 addon lost a folder to another addon".to_owned(),
            id: ids::OWNERSHIP_TRANSFERRED,
            ..credential.clone()
        }];
        let text = render(outcome_for(
            vec![retail],
            vec![credential.clone(), drift.clone()],
        ));
        let lines: Vec<&str> = text.lines().collect();
        let client = lines
            .iter()
            .position(|l| l.contains("lost a folder"))
            .unwrap();
        // ubs:ignore — compares a rendered human line in a test, not a secret
        let machine = lines.iter().position(|l| *l == line).unwrap();
        assert!(client < machine, "with_clients: {text}");
        assert!(
            !text.contains("The bar widget is from another omaddons build"),
            "with_clients: the widget's issue keeps its own line: {text}"
        );

        let text = render(outcome_for(Vec::new(), vec![credential, drift]));
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[0].starts_with("No WoW client found"),
            "no_client: {text}"
        );
        assert_eq!(lines[1], line, "no_client: {text}");
    }

    /// A forced repair's line shows its explain command first and the forced command after
    /// it; an auto-fixable and a manual one show their remediation. The machine's lines
    /// follow the same rule.
    #[test]
    fn a_forced_remediation_prints_the_explain_command_first() {
        let forced_argv = [
            "omaddons",
            "doctor",
            "fix",
            "--only",
            ids::JOURNAL_TOO_NEW,
            "-t",
            "retail",
            "--force",
            "--yes",
        ];
        let forced = issue_with(
            ids::JOURNAL_TOO_NEW,
            issues::Severity::P0,
            "An interrupted change was started by a newer omaddons",
            Some(&forced_argv),
        );
        let fixable = Issue {
            auto_fixable: true,
            ..issue_with(
                ids::CREDENTIAL_FILE_MODE,
                issues::Severity::P2,
                "The GitHub token file is readable by other users",
                Some(&[
                    "omaddons",
                    "doctor",
                    "fix",
                    "--only",
                    ids::CREDENTIAL_FILE_MODE,
                ]),
            )
        };
        let manual = issue_with(
            ids::RECORD_FOLDER_MISSING,
            issues::Severity::P1,
            "Details's folder is gone",
            Some(&[
                "omaddons",
                "install",
                "Details",
                "-t",
                "retail",
                "--reinstall",
            ]),
        );
        // `--force` after `--` is an argument, never the flag.
        let argument = issue_with(
            ids::RECORD_FOLDER_MISSING,
            issues::Severity::P1,
            "--force's folder is gone",
            Some(&["omaddons", "install", "-t", "retail", "--", "--force"]),
        );
        for (case, issue, line) in [
            (
                "forced",
                &forced,
                "  P0 An interrupted change was started by a newer omaddons → omaddons doctor explain fm-concurrency_primitives-journal-too-new -t retail (read it before the forced repair: omaddons doctor fix --only fm-concurrency_primitives-journal-too-new -t retail --force --yes)",
            ),
            (
                "auto_fixable",
                &fixable,
                "  P2 The GitHub token file is readable by other users → omaddons doctor fix --only fm-secrets-credential-file-mode",
            ),
            (
                "manual",
                &manual,
                "  P1 Details's folder is gone → omaddons install Details -t retail --reinstall",
            ),
            (
                "force_as_an_argument",
                &argument,
                "  P1 --force's folder is gone → omaddons install -t retail -- --force",
            ),
        ] {
            assert_eq!(issue_line(issue), line, "{case}: {issue:?}");
        }
        let outcome = outcome_for(Vec::new(), vec![forced.clone()]);
        assert_eq!(
            outcome.machine_issue_lines(),
            [issue_line(&forced)],
            "machine"
        );
    }

    // ---- `--check` on the registry's issues (F8 part 3, M4-D53).

    /// The `--check` outcome of `targets` and the machine's issues.
    fn checked(targets: Vec<StatusTarget>, machine: Vec<Issue>) -> StatusOutcome {
        StatusOutcome {
            check: true,
            ..outcome_for(targets, machine)
        }
    }

    /// An issue of no client: its explain command has no `-t`.
    fn machine_issue(
        id: &'static str,
        severity: issues::Severity,
        title: &str,
        argv: Option<&[&str]>,
    ) -> Issue {
        Issue {
            explain: explain_of(id, None),
            ..issue_with(id, severity, title, argv)
        }
    }

    /// `id` on `attention`, carrying `issues`.
    fn client_with(id: &str, attention: &[Attention], issues: Vec<Issue>) -> StatusTarget {
        let mut t = target(id, 0, attention, 0);
        t.issues = issues;
        t
    }

    /// A crashed check: P1, about the machine, with advice.
    fn crashed() -> Issue {
        machine_issue(
            ids::DETECTOR_CRASHED,
            issues::Severity::P1,
            "A check stopped with an internal error: a check's title",
            None,
        )
    }

    /// What a `--check` failure says: its message, its fix's display and its argv.
    type Failure = (String, String, Option<Vec<String>>);

    fn failure_of(outcome: &StatusOutcome) -> Option<Failure> {
        outcome.assertion_failure().map(|error| {
            assert_eq!(error.code, ErrorCode::CheckFailed);
            (
                error.message.clone(),
                error.fix.display().to_owned(),
                error.fix.argv().map(<[String]>::to_vec),
            )
        })
    }

    /// (case, targets, the machine's issues, the failure, or `None` for a pass)
    type CheckCase = (&'static str, Vec<StatusTarget>, Vec<Issue>, Option<Failure>);

    fn check_cases() -> Vec<CheckCase> {
        use issues::Severity::{P0, P2, P3};
        let words = |argv: &[&str]| Some(argv.iter().map(|w| (*w).to_owned()).collect());
        let fails = |message: &str, display: &str, argv: Option<Vec<String>>| {
            Some((message.to_owned(), display.to_owned(), argv))
        };
        let newer = issue_with(
            ids::STATE_VERSION_NEWER,
            P0,
            "State was written by a newer omaddons",
            None,
        );
        let quiet = vec![
            machine_issue(
                ids::CREDENTIAL_FILE_MODE,
                P2,
                "The GitHub token file is readable by other users",
                Some(&[
                    "omaddons",
                    "doctor",
                    "fix",
                    "--only",
                    ids::CREDENTIAL_FILE_MODE,
                ]),
            ),
            machine_issue(
                ids::SKILL_VERSION_DRIFT,
                P3,
                "The agent skill is from another omaddons build",
                Some(&["omaddons", "robot-docs", "install-skill"]),
            ),
        ];
        let unattributed_argv = [
            "omaddons",
            "doctor",
            "fix",
            "--only",
            ids::JOURNAL_UNATTRIBUTED,
            "--force",
            "--yes",
        ];
        let unattributed = machine_issue(
            ids::JOURNAL_UNATTRIBUTED,
            P0,
            "An interrupted change cannot be attributed to any client, so every change is refused",
            Some(&unattributed_argv),
        );
        let retail_rm = ["omaddons", "targets", "rm", "retail"];
        vec![
            (
                "nothing",
                vec![client_with("retail", &[], vec![])],
                vec![],
                None,
            ),
            (
                "p2_attention_only",
                vec![client_with("retail", &[Attention::TargetMissing], vec![])],
                vec![],
                fails(
                    "retail's client is gone or no longer installed",
                    "omaddons targets rm retail",
                    words(&retail_rm),
                ),
            ),
            (
                "p0_issue_without_attention",
                vec![client_with("retail", &[], vec![newer.clone()])],
                vec![],
                fails(
                    "retail: State was written by a newer omaddons",
                    "advice",
                    None,
                ),
            ),
            (
                "p1_machine_issue",
                vec![client_with("retail", &[], vec![])],
                vec![crashed()],
                fails(
                    "A check stopped with an internal error: a check's title",
                    "advice",
                    None,
                ),
            ),
            (
                "p2_and_p3_issues_only",
                vec![client_with(
                    "retail",
                    &[],
                    vec![issue_with(
                        ids::OWNERSHIP_TRANSFERRED,
                        P2,
                        "1 addon lost a folder to another addon",
                        Some(&["omaddons", "list", "-t", "retail", "-v"]),
                    )],
                )],
                quiet.clone(),
                None,
            ),
            (
                "attention_and_p0_issue",
                vec![client_with("retail", &[Attention::TargetMissing], vec![])],
                vec![Issue {
                    explain: explain_of(ids::STATE_VERSION_NEWER, None),
                    ..newer
                }],
                fails(
                    "retail's client is gone or no longer installed",
                    "omaddons targets rm retail",
                    words(&retail_rm),
                ),
            ),
            (
                "unattributed_and_p1_issue",
                vec![client_with("retail", &[], vec![])],
                vec![unattributed, crashed()],
                fails(
                    "An interrupted change cannot be attributed to any client, so every change is refused",
                    &format!("omaddons doctor explain {}", ids::JOURNAL_UNATTRIBUTED),
                    words(&["omaddons", "doctor", "explain", ids::JOURNAL_UNATTRIBUTED]),
                ),
            ),
            (
                "detector_crashed",
                vec![client_with("retail", &[], vec![])],
                [quiet, vec![crashed()]].concat(),
                fails(
                    "A check stopped with an internal error: a check's title",
                    "advice",
                    None,
                ),
            ),
        ]
    }

    /// `--check` fails on every attention reason as before, and also on any P0 or P1
    /// issue, a client's or the machine's; P2 and P3 issues alone pass. An attention item's
    /// fix comes first, then the unattributed journal's, then the urgent issue's.
    #[test]
    fn check_fails_on_attention_or_an_urgent_issue() {
        for (case, targets, machine, expected) in check_cases() {
            let outcome = checked(targets, machine);
            let got = failure_of(&outcome);
            assert_eq!(
                got, expected,
                "{case}: needs_attention {}, targets {:?}, machine {:?}",
                outcome.data.needs_attention, outcome.data.targets, outcome.data.issues
            );
        }
    }

    /// `data.needs_attention` is the `--check` rule itself.
    #[test]
    fn needs_attention_equals_the_check_rule() {
        for (case, targets, machine, expected) in check_cases() {
            let outcome = checked(targets, machine);
            assert_eq!(
                outcome.data.needs_attention,
                outcome.assertion_failure().is_some(),
                "{case}: needs_attention {}, expected {}; error {:?}",
                outcome.data.needs_attention,
                expected.is_some(),
                outcome.assertion_failure()
            );
        }
    }

    /// The fix of the most urgent issue: by severity, then client order with the
    /// machine's last, then id; its argv as a command, its advice as text, a forced
    /// repair's explain command.
    #[test]
    fn the_first_fix_of_an_issue() {
        use issues::Severity::{P0, P1};
        let reinstall = [
            "omaddons",
            "install",
            "Details",
            "-t",
            "retail",
            "--reinstall",
        ];
        let missing = |client: &str| {
            issue_with(
                ids::RECORD_FOLDER_MISSING,
                P1,
                "Details's folder is gone",
                Some(&[
                    "omaddons",
                    "install",
                    "Details",
                    "-t",
                    client,
                    "--reinstall",
                ]),
            )
        };
        let newer_machine = machine_issue(
            ids::STATE_VERSION_NEWER,
            P0,
            "The target registry was written by a newer omaddons",
            None,
        );
        let forced_argv = [
            "omaddons",
            "doctor",
            "fix",
            "--only",
            ids::JOURNAL_TOO_NEW,
            "-t",
            "retail",
            "--force",
            "--yes",
        ];
        let forced = issue_with(
            ids::JOURNAL_TOO_NEW,
            P0,
            "An interrupted change was started by a newer omaddons",
            Some(&forced_argv),
        );
        let words = |argv: &[&str]| argv.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        // (case, targets, the machine's issues, the message, the fix's argv)
        type FixCase = (
            &'static str,
            Vec<StatusTarget>,
            Vec<Issue>,
            &'static str,
            Option<Vec<String>>,
        );
        let cases: Vec<FixCase> = vec![
            (
                "client_argv",
                vec![client_with("retail", &[], vec![missing("retail")])],
                vec![],
                "retail: Details's folder is gone",
                Some(words(&reinstall)),
            ),
            (
                "client_prose",
                vec![client_with(
                    "retail",
                    &[],
                    vec![issue_with(
                        ids::STATE_VERSION_NEWER,
                        P0,
                        "State was written by a newer omaddons",
                        None,
                    )],
                )],
                vec![],
                "retail: State was written by a newer omaddons",
                None,
            ),
            (
                "machine_title_only",
                vec![],
                vec![newer_machine.clone()],
                "The target registry was written by a newer omaddons",
                None,
            ),
            (
                "severity_then_client_then_id",
                vec![
                    client_with("classic", &[], vec![missing("classic")]),
                    client_with("retail", &[], vec![missing("retail")]),
                ],
                vec![newer_machine],
                "The target registry was written by a newer omaddons",
                None,
            ),
            (
                "client_before_client_before_machine",
                vec![
                    client_with("classic", &[], vec![missing("classic")]),
                    client_with("retail", &[], vec![missing("retail")]),
                ],
                vec![crashed()],
                "classic: Details's folder is gone",
                Some(words(&[
                    "omaddons",
                    "install",
                    "Details",
                    "-t",
                    "classic",
                    "--reinstall",
                ])),
            ),
            (
                "forced_is_explained_first",
                vec![client_with("retail", &[], vec![forced])],
                vec![],
                "retail: An interrupted change was started by a newer omaddons",
                Some(words(&[
                    "omaddons",
                    "doctor",
                    "explain",
                    ids::JOURNAL_TOO_NEW,
                    "-t",
                    "retail",
                ])),
            ),
        ];
        for (case, targets, machine, message, argv) in cases {
            let got = urgent_fix(&targets, &machine);
            let (got_message, fix) = got.clone().unwrap_or_else(|| panic!("{case}: no fix"));
            assert_eq!(
                (got_message.as_str(), fix.argv().map(<[String]>::to_vec)),
                (message, argv.clone()),
                "{case}: {targets:?} {machine:?} gave {got:?}"
            );
            if argv.is_none() {
                assert_eq!(fix.display(), "advice", "{case}: prose as text");
            }
        }
        assert!(
            urgent_fix(&[client_with("retail", &[], vec![])], &[]).is_none(),
            "no urgent issue, no fix"
        );
    }

    /// `summary.issues` counts every issue `status` lists, once: a client's journals of
    /// one row are one issue, and a finding on a client `status` does not list is counted
    /// in the machine's list only.
    #[test]
    fn summary_counts_every_listed_issue_once() {
        use crate::doctor::finding::{Confidence, Evidence, Observation, Subject};
        use crate::model::{TargetKey, TxId};
        let listed: TargetKey = "01M5ZQ7Y3KJ8V9W2X4C6B0N1RT".parse().unwrap();
        let unlisted: TargetKey = "01M7A1B2C3D4E5F6G7H8J9K0MN".parse().unwrap();
        let finding = |id: &str, subject: Subject| {
            crate::doctor::registry::row(id)
                .unwrap()
                .finding(Observation {
                    subject,
                    title: "t".to_owned(),
                    confidence: Confidence::High,
                    addon: None,
                    folder: None,
                    evidence: Evidence::default(),
                })
        };
        let journal = |n: u8| {
            let tx: TxId = format!("01M7A1B2C3D4E5F6G7H8J9K0M{}", char::from(b'0' + n))
                .parse()
                .unwrap();
            finding(
                ids::JOURNAL_PENDING,
                Subject::target("retail", listed).tx(tx),
            )
        };
        let findings = vec![
            journal(1),
            journal(2),
            journal(3),
            finding(ids::LOCK_HELD_LONG, Subject::machine()),
            finding(ids::TARGET_VANISHED, Subject::target("gone", unlisted)),
        ];
        let (mut clients, machine) = issues::assign(&findings, &BTreeSet::from([listed]), false);
        let mut retail = target("retail", 0, &[], 0);
        retail.key = Some(listed);
        retail.issues = clients.remove(&listed).unwrap_or_default();
        assert_eq!(
            retail.issues.len(),
            1,
            "one journal issue: {:?}",
            retail.issues
        );
        assert_eq!(
            machine.len(),
            2,
            "the lock and the unlisted client: {machine:?}"
        );
        let counts = summary(&[retail], &machine, &[], false).issues;
        assert_eq!(
            (counts.p0, counts.p1, counts.p2, counts.p3, counts.total()),
            (1, 0, 2, 0, 3),
            "{counts:?}"
        );
    }

    /// A check `status` could not make becomes one `-v` note, naming its client when it
    /// was skipped for one.
    #[test]
    fn skipped_rows_become_verbose_notes() {
        use crate::doctor::selection::{SkipReason, SkippedTarget};
        let skipped = [
            Skipped {
                id: ids::CREDENTIAL_FILE_MODE,
                reason: SkipReason::CredentialsUnavailable,
                target: None,
            },
            Skipped {
                id: ids::RECORD_FOLDER_MISSING,
                reason: SkipReason::RecordsUnavailable,
                target: Some(SkippedTarget {
                    id: "retail".to_owned(),
                    key: None,
                }),
            },
        ];
        assert_eq!(
            skipped_notes(&skipped),
            [
                "status: fm-secrets-credential-file-mode not checked (credentials_unavailable)",
                "status: fm-state_files-record-folder-missing not checked (records_unavailable) on retail",
            ]
        );
    }

    /// the failure-mode registry: each target's issues come from `issues_of_case`, so this
    /// snapshot moves with the adapter.
    #[test]
    fn status_issue_lines_are_pinned() {
        use crate::app::issues::tests::{
            issues_of_case, machine_issues_of_case, machine_named, named,
        };
        let target_of = |id: &str, case: &str| {
            let mut case = named(case);
            case.target.id = id.to_owned();
            let mut t = case.target.clone();
            t.issues = issues_of_case(&case);
            t
        };
        let targets = vec![
            target_of("classic", "degraded_one"),
            target_of("gone", "vanished_with_journal"),
            target_of("retail", "everything"),
        ];
        let machine = machine_issues_of_case(&machine_named("machine_both"));
        let outcome = outcome_for(targets, machine);
        let mut out = Vec::new();
        outcome.render_human(&mut out, &Style::default()).unwrap();
        let text = String::from_utf8(out).unwrap();
        insta::assert_snapshot!("status_issue_lines", text);
    }
}
