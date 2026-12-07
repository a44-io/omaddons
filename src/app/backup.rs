//! `omaddons backup [list] [ID] [--limit N]`: each client's `WTF/` backups, newest
//! capture first, with what each proves, the apparent space they take and the space
//! free beside them. Bare `backup` is `backup list`. It reads `backup.json` files and
//! checks each manifest exists, never a tree (M3-D47); its only write is the backup
//! inventory projection, a derived cache it rebuilds when stale.
//!
//! `omaddons backup create [-t T] [--verify]` copies each selected client's `WTF/`
//! without the global lock (M3-D23), then takes the lock only to register the client
//! and append the backup's history line (M3-D33). Without `-t` it backs up every live
//! client that has a `WTF/` (M3-D43), one backup each, all under one run. Each backup is
//! followed by the retention pass on its client's backups (M3-D32).
//!
//! `omaddons backup prune [ID…] [-t T] [--keep N] [--older-than D]` runs that pass on
//! demand, reaching the user's own backups with `--keep` or `--older-than`, or deletes
//! exactly the backups named; its preview binds the real run (M3-D46).

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use jiff::Timestamp;
use schemars::JsonSchema;
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::approval::Approval;
use super::intent::{
    self, IntentTarget, Preview, Storable, StorableArgs, StoredIntent, TargetScope,
};
use super::outcome::{ItemError, TargetRef};
use super::precondition::{
    Precondition, PrunePart, RestoreBinding, RestorePart, check, of_prune, of_restore, preview_argv,
};
use super::world::World;
use crate::backup::auto::{self, AutoResult, AutoRun, Decision, Skip};
use crate::backup::create::{self as capture, CreateRequest, Created};
use crate::backup::export::{self, VerifiedAgainst};
use crate::backup::fs::CloneHint;
use crate::backup::import;
use crate::backup::inventory::{self, AutoLast, Capability, Inventory, Ring};
use crate::backup::prune::{self, PruneOpts, PruneReport, Pruned};
use crate::backup::settings::Held;
use crate::backup::{
    self, BackupKind, BackupMeta, BackupRef, Baseline, Consistency, ID_PREFIX_MIN, ImportSource,
    Integrity, Reflinked, Trigger,
};
use crate::cli::Context;
use crate::contract::actions::Action;
use crate::discover::DiscoveredTarget;
use crate::discover::registry::LockedRegistry;
use crate::discover::running::{RunningScan, detect_running};
use crate::engine::Binding;
use crate::engine::fence;
use crate::engine::journal::{no_saved_variables, recover_under};
use crate::engine::restore::{self, Exchange, RestoreFiles, RestoreRequest};
use crate::error::{CommandHint, Error, ErrorCode, Result, Suggestion, Warning, WarningCode};
use crate::fsx::{ClonePolicy, GlobalLock, ScopeTable, WriteSession, Writer, ensure_dir_all};
use crate::limits::{
    BACKUP_STALE_AFTER, BACKUP_TREE_MAX_DEPTH, BACKUP_TREE_MAX_ENTRIES, EffectiveLimits,
};
use crate::model::{
    Actor, BackupId, FolderName, PlanId, ReloadRequired, RunId, Target, TargetKey, TxId, TxKind,
};
use crate::output::{Outcome, Phase, ProgressSink, Style, table, trace};
use crate::privacy::WtfPathRedactor;
use crate::rules::TargetKind;
use crate::state::config::AutoBackup;
use crate::state::doorbell;
use crate::state::history::{self, BackupNote, HistoryEntry, TxResult};
use crate::state::paths::{ClientPaths, Paths};
use crate::state::records::load_record;
use crate::state::registry::RegistryEntry;

/// `backup`'s actions.
#[derive(Debug, Clone, clap::Args)]
pub struct BackupArgs {
    #[command(subcommand)]
    pub action: Option<BackupAction>,
}

/// What `backup` does.
#[derive(Debug, Clone, clap::Subcommand)]
pub enum BackupAction {
    /// List each client's WTF/ backups, newest first
    ///
    /// Changes nothing.
    #[command(after_long_help = LIST_HELP)]
    List(BackupListArgs),
    /// Back up WTF/: every live client's, or the clients -t names
    #[command(after_long_help = CREATE_HELP)]
    Create(BackupCreateArgs),
    /// Restore WTF/, or one addon's settings, from a backup
    ///
    /// The whole WTF/ (keybindings, macros, every addon's settings), or with --addon one
    /// addon's settings only. Undoable.
    #[command(after_long_help = RESTORE_HELP)]
    Restore(BackupRestoreArgs),
    /// Delete old backups, or the ones named
    ///
    /// It cannot be undone.
    #[command(after_long_help = PRUNE_HELP)]
    Prune(BackupPruneArgs),
    /// Write a backup to a .tar.zst file off this disk
    ///
    /// It never replaces a file.
    #[command(after_long_help = EXPORT_HELP)]
    Export(BackupExportArgs),
    /// Bring back a backup that backup export wrote
    ///
    /// As a backup of the client -t names.
    #[command(after_long_help = IMPORT_HELP)]
    Import(BackupImportArgs),
    /// Check backups against their recorded hashes
    ///
    /// A backup without hashes gets a first baseline recorded instead.
    #[command(after_long_help = super::backup_verify::HELP)]
    Verify(super::backup_verify::BackupVerifyArgs),
}

impl BackupAction {
    /// The envelope `command`.
    pub fn command(&self) -> &'static str {
        match self {
            Self::List(_) => "backup list",
            Self::Create(_) => "backup create",
            Self::Restore(_) => RESTORE_COMMAND,
            Self::Prune(_) => PRUNE_COMMAND,
            Self::Export(_) => EXPORT_COMMAND,
            Self::Import(_) => IMPORT_COMMAND,
            Self::Verify(_) => super::backup_verify::COMMAND,
        }
    }
}

const EXPORT_COMMAND: &str = "backup export";
const IMPORT_COMMAND: &str = "backup import";

const IMPORT_HELP: &str = "\
Examples:
  omaddons backup import /run/media/me/usb/retail-wtf.tar.zst -t retail
  omaddons backup import retail-wtf.tar.zst -t retail --dry-run   check it, write nothing
  omaddons backup restore 01M7A3XC -t retail                      then put it back

Reads an archive backup export wrote and adds it as an imported backup of the client
-t names, verified against every hash it carries, with its original capture time. It
accepts only an exact, unmodified export: anything else (a link that leaves WTF/, a file
the manifest does not list, a damaged file) is refused before it is kept. A backup from
another kind of client is refused unless --force. An imported backup never counts as
today's automatic checkpoint, and pruning never deletes it on its own.";

/// `backup import`'s arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct BackupImportArgs {
    /// The archive backup export wrote
    #[arg(value_name = "FILE")]
    pub file: std::path::PathBuf,
    /// Import a backup from a client of another kind than this one
    #[arg(long)]
    pub force: bool,
}

const EXPORT_HELP: &str = "\
Examples:
  omaddons backup export 01M6Q2VA /run/media/me/usb/retail-wtf.tar.zst
  omaddons backup export 01M6Q2VA wtf.tar.zst --dry-run   what it would write

Writes one backup as a zstd-compressed tar: its description, its WTF/ with the modes
it recorded, and every file's SHA-256, checked against the backup's own hashes when it
has them. The same backup always exports to the same bytes. It never replaces a file,
writes nothing anywhere else, and refuses a destination inside a game client, a Wine
prefix or omaddons' own folders. It also reaches the backups of a client that is no
longer installed, so one can be kept before targets rm --purge deletes them. The
archive holds account and character names, as WTF/ does: keep it private.";

/// `backup export`'s arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct BackupExportArgs {
    /// The backup: its id, or a prefix of 8 or more characters
    #[arg(value_name = "ID")]
    pub id: String,
    /// The file to write (a new one, in a folder that exists)
    #[arg(value_name = "FILE")]
    pub file: std::path::PathBuf,
}

const RESTORE_HELP: &str = "\
Examples:
  omaddons backup restore 01M6Q2VA --dry-run   what it would put back, and its token
  omaddons backup restore 01M6Q2VA -t retail
  omaddons backup restore 01M6Q2VA -t retail --addon WeakAuras   one addon's settings
  omaddons undo                                put back what it replaced

Restores the whole WTF/ (keybindings, macros, chat and every addon's settings) as the
backup holds them; use --addon for one addon: only the SavedVariables of the folders it
had when the backup was taken, under every account and character. It refuses while the
game runs (or may be running), and where files cannot be replaced in one atomic step; it
checks the copy against the backup's hashes when it has them. Before a whole restore,
where the filesystem clones files, it keeps the current WTF/ as a backup (before
restore), and undo puts back what a restore replaced either way.
--if-match <token> restores exactly what that --dry-run showed.";

/// `backup restore`'s arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct BackupRestoreArgs {
    /// The backup: its id, or a prefix of 8 or more characters
    #[arg(value_name = "ID")]
    pub id: String,
    /// Only this addon's settings: its name, ref or a folder (repeatable)
    ///
    /// folder:<F> names one folder alone.
    #[arg(long = "addon", value_name = "ADDON")]
    pub addon: Vec<String>,
}

const CREATE_HELP: &str = "\
Examples:
  omaddons backup create                 every live client that has a WTF/
  omaddons backup create -t retail --reason \"before the raid\"
  omaddons backup create -t era --verify also hash every file it copied
  omaddons backup create --dry-run       how much it would copy, and the space free
  omaddons backup create --auto -t retail   an automatic checkpoint, only when due

A backup is a copy of WTF/ in Interface/.omaddons/backups/, made without stopping
other changes. On btrfs and xfs it shares its data with WTF/ until either changes.
Stable means WTF/ was observed not to change while it was copied (not a filesystem
snapshot); best effort means it changed even on a second try. --auto follows
auto_backup: it makes none while the game runs, when WTF/ is unchanged since the last
checkpoint, or (with daily) where the filesystem cannot clone files.";

/// `backup create`'s flags.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct BackupCreateArgs {
    /// Hash every file copied, so the backup records its content
    ///
    /// The backup's integrity is then verified.
    #[arg(long)]
    pub verify: bool,
    /// Make the after-play checkpoint, only when one is due
    ///
    /// Skipped (exit 0, with the reason) when WTF/ is unchanged since the last
    /// checkpoint.
    #[arg(long, conflicts_with = "verify")]
    pub auto: bool,
}

const LIST_HELP: &str = "\
Examples:
  omaddons backup list
  omaddons backup list -t retail --limit 5
  omaddons backup list 01M6Q2VA -v      one backup, with whose settings it holds

Sizes are apparent: on btrfs and xfs a backup initially shares its data with the
live WTF/, so the free space beside them says what is really left. -t naming a client
that is no longer installed lists its backups too, so they can be exported before
targets rm --purge deletes them.";

const PRUNE_HELP: &str = "\
Examples:
  omaddons backup prune                      the retention pass, on every client
  omaddons backup prune -t retail --keep 3   also the newest 3 of each kind only
  omaddons backup prune --older-than 30d     also your own backups from before 30 days ago
  omaddons backup prune -t retail -- 01M6Q2VA   exactly that backup
  omaddons backup prune --dry-run            what it would delete, and its token

Retention keeps every backup younger than a day, each client's newest checkpoint, its
manual, imported and recovered backups, and for each of the newest
limits.backup_auto_keep_days days its first pre-change and last post-session automatic
backup and every before-restore one. --keep and --older-than reach your own backups
too, but never one younger than a day nor the newest checkpoint; naming a backup lifts
only the day. A backup a restore or an export is reading is skipped as busy. Pruning
cannot be undone: --if-match <token> deletes exactly what that --dry-run showed.";

/// `backup prune`'s flags.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct BackupPruneArgs {
    /// Only these backups: ids, or prefixes of 8 or more characters
    #[arg(value_name = "ID")]
    pub ids: Vec<String>,
    /// Also prune every backup beyond the newest N of its kind
    #[arg(long, value_name = "N", conflicts_with = "ids")]
    pub keep: Option<usize>,
    /// Also prune your own backups older than D: 12h, 30d, 2w or a time
    ///
    /// Manual, imported and recovered backups; a time is RFC 3339.
    #[arg(long, value_name = "D", conflicts_with = "ids")]
    pub older_than: Option<String>,
}

/// `backup list`'s flags.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct BackupListArgs {
    /// Only this backup: its id, or a prefix of 8 or more characters
    pub id: Option<String>,
    /// Show at most N backups per client, newest first
    #[arg(long, value_name = "N")]
    pub limit: Option<usize>,
}

/// `backup list`'s data.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BackupListData {
    /// Each client with backups (or each selected one), by id.
    pub targets: Vec<BackupTarget>,
}

/// One client's backups.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BackupTarget {
    pub target: TargetRef,
    pub auto: AutoView,
    /// Newest capture first.
    pub backups: Vec<BackupItem>,
    /// The backups' apparent size: on a copy-on-write filesystem they initially share
    /// their data with the live tree.
    pub bytes: u64,
    /// The apparent size of undo's `WTF.previous` trees.
    pub snapshot_bytes: u64,
    /// Free space for unprivileged users on the filesystem holding the backups.
    pub free_bytes: u64,
    pub shown: u64,
    pub total: u64,
    /// Why its backups could not be listed (`io`): the backups folder, or a folder on the
    /// way to it, is there and cannot be listed. `backups` is then empty and the counts
    /// are 0, though backups may be there; `null` when they were listed.
    pub error: Option<ItemError>,
}

/// Automatic backups on one client: the configured mode and what attempts observed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AutoView {
    pub mode: AutoBackup,
    pub capability: Capability,
    pub last: Option<AutoLast>,
}

/// One backup. The fields its metadata gives are `null` when `backup.json` cannot be
/// read (it is then not restorable).
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BackupItem {
    pub id: BackupId,
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub created_at: Option<Timestamp>,
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub captured_at: Option<Timestamp>,
    pub kind: Option<BackupKind>,
    pub trigger: Option<Trigger>,
    pub actor: Option<Actor>,
    #[schemars(schema_with = "crate::contract::schema::reason_text")]
    pub reason: Option<String>,
    pub files: Option<u64>,
    pub bytes: Option<u64>,
    pub reflinked: Option<Reflinked>,
    pub client_running: Option<bool>,
    pub unsettled: Option<u64>,
    pub consistency: Option<Consistency>,
    pub integrity: Option<Integrity>,
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub verified_at: Option<Timestamp>,
    pub baseline: Option<Baseline>,
    pub restorable: bool,
    /// It counts as a checkpoint (M3-D31).
    pub qualifying: bool,
    /// A restore, export or verify held it when listed.
    pub busy: bool,
    /// With `-v`: the addons omaddons managed when it was captured, whether or not it
    /// holds their settings (`settings` says whose it holds).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub addons: Option<Vec<AddonView>>,
    /// With `-v`: whose SavedVariables it holds, every addon and folder, each as `backup
    /// restore --addon` resolves its name; `null` when its manifest cannot be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Option<Vec<SettingsView>>>,
}

/// An addon a backup's capture recorded.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct AddonView {
    pub name: String,
    pub folders: Vec<FolderName>,
    pub version: Option<String>,
}

/// An addon or folder whose SavedVariables a backup holds (omad-8c50i.61): `backup
/// restore <id> --addon <addon>` puts them back, with `folder:` before the name when
/// `folders_from` is `folder`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SettingsView {
    /// The name `--addon` resolves to: the addon's, or a folder's own name for a folder
    /// listed alone.
    pub addon: String,
    /// The folders that name resolves to whose SavedVariables files the backup holds.
    pub folders: Vec<FolderName>,
    /// Where those folders came from: `backup` (the addon as the backup recorded it),
    /// `installed` (managed now, not in the backup's record), or `folder` (a folder
    /// listed alone).
    pub folders_from: FoldersFrom,
    /// The version that wrote them, when the backup recorded that addon (for a folder
    /// listed alone, its recorded owner's).
    pub captured_version: Option<String>,
}

/// `backup list`'s outcome.
#[derive(Debug)]
pub struct BackupListOutcome {
    data: BackupListData,
    warnings: Vec<Warning>,
    /// `backup create -t <id>` for each listed client with SavedVariables and no
    /// qualifying backup captured in the last [`BACKUP_STALE_AFTER`].
    commands: Vec<CommandHint>,
    /// Each target's label for human output: `retail (12.1.5, mainline)`.
    labels: Vec<String>,
    /// One backup was asked for (`backup list <id>`): the others are not "older", and
    /// `--limit` shows no more of them.
    one: bool,
    /// A client's backups could not be listed.
    partial: bool,
}

impl Outcome for BackupListOutcome {
    type Data = BackupListData;

    fn command(&self) -> &'static str {
        "backup list"
    }

    fn data(&self) -> &BackupListData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn commands(&self) -> &[CommandHint] {
        &self.commands
    }

    fn partial(&self) -> bool {
        self.partial
    }

    fn render_human(&self, w: &mut dyn Write, style: &Style) -> std::io::Result<()> {
        if self.data.targets.is_empty() {
            return writeln!(w, "No backups.");
        }
        let now = crate::clock::now();
        for (target, label) in self.data.targets.iter().zip(&self.labels) {
            if target.error.is_some() {
                // The warning says why and how to fix it.
                writeln!(w, "{} · backups cannot be read", style.bold(label))?;
                continue;
            }
            let mut header = vec![style.bold(label)];
            header.push(match target.total {
                0 => "no backups".to_owned(),
                1 => "1 backup".to_owned(),
                n => format!("{n} backups"),
            });
            if target.total > 0 {
                let shared = target
                    .backups
                    .iter()
                    // ubs:ignore — comparing how a copy was made, not secrets
                    .any(|b| b.reflinked.is_some_and(|r| r != Reflinked::None));
                header.push(if shared {
                    format!(
                        "{} apparent, initially shared copy-on-write",
                        size(target.bytes)
                    )
                } else {
                    format!("{} apparent", size(target.bytes))
                });
            }
            header.push(format!("{} free", size(target.free_bytes)));
            writeln!(w, "{}", header.join(" · "))?;
            let rows: Vec<Vec<String>> = target.backups.iter().map(|b| row(b, now)).collect();
            for line in table(&rows).lines() {
                writeln!(w, "  {line}")?;
            }
            if !self.one && target.shown < target.total {
                writeln!(
                    w,
                    "  … {} older (--limit shows more)",
                    target.total - target.shown
                )?;
            }
            for item in &target.backups {
                let id = super::history::short_id(&item.id.to_string());
                if let Some(addons) = &item.addons {
                    let names: Vec<String> = addons
                        .iter()
                        .map(|a| match &a.version {
                            Some(v) => format!("{} {v}", a.name),
                            None => a.name.clone(),
                        })
                        .collect();
                    if !names.is_empty() {
                        writeln!(w, "  {id} addons: {}", names.join(", "))?;
                    }
                }
                if let Some(settings) = &item.settings {
                    writeln!(
                        w,
                        "  {id} addon settings: {}",
                        settings_line(settings.as_deref())
                    )?;
                }
            }
        }
        Ok(())
    }
}

/// A backup's kind as human output says it.
fn kind_label(kind: BackupKind, trigger: Option<Trigger>) -> &'static str {
    match (kind, trigger) {
        (BackupKind::Auto, Some(Trigger::PreChange)) => "auto (before change)",
        (BackupKind::Auto, Some(Trigger::PostSession)) => "auto (after play)",
        (BackupKind::Auto, None) => "auto",
        (BackupKind::Manual, _) => "manual",
        (BackupKind::BeforeRestore, _) => "before restore",
        (BackupKind::Imported, _) => "imported",
        (BackupKind::Recovered, _) => "recovered",
    }
}

/// One backup's human line.
fn row(b: &BackupItem, now: Timestamp) -> Vec<String> {
    let id = super::history::short_id(&b.id.to_string());
    let Some(kind) = b.kind else {
        return vec![id, "unreadable: backup.json cannot be read".to_owned()];
    };
    let when = b.captured_at.map_or_else(String::new, |at| when(at, now));
    let kind = kind_label(kind, b.trigger);
    let files = b.files.map_or_else(String::new, |n| match n {
        1 => "1 file".to_owned(),
        n => format!("{n} files"),
    });
    let mut state = vec![match b.consistency {
        Some(Consistency::Stable) => "stable",
        _ => "best effort",
    }];
    // Never "verified" without what its hashes were recorded at (M3-D47).
    match (b.integrity, b.baseline) {
        (Some(Integrity::Verified), Some(Baseline::Capture)) => state.push("verified (capture)"),
        (Some(Integrity::Verified), Some(Baseline::Import)) => state.push("verified (import)"),
        (Some(Integrity::Verified), _) => state.push("verified (later)"),
        (Some(Integrity::Damaged), _) => state.push("damaged"),
        _ => {}
    }
    // ubs:ignore — comparing integrity states, not secrets
    if !b.restorable && b.integrity != Some(Integrity::Damaged) {
        state.push("not restorable");
    }
    if b.busy {
        state.push("in use");
    }
    let mut row = vec![
        id,
        when,
        kind.to_owned(),
        files,
        b.bytes.map_or_else(String::new, size),
        state.join(" · "),
    ];
    if let Some(reason) = &b.reason {
        row.push(format!("{reason:?}"));
    }
    row
}

/// `today 18:02`, else `2026-10-18 21:15`, in the local time zone.
pub(super) fn when(at: Timestamp, now: Timestamp) -> String {
    when_in(at, now, &jiff::tz::TimeZone::system())
}

fn when_in(at: Timestamp, now: Timestamp, tz: &jiff::tz::TimeZone) -> String {
    let (local, today) = (at.to_zoned(tz.clone()), now.to_zoned(tz.clone()));
    if local.date() == today.date() {
        format!("today {}", local.strftime("%H:%M"))
    } else {
        local.strftime("%Y-%m-%d %H:%M").to_string()
    }
}

/// `15.2 MB`, `61.0 MB`, `212 GB`: decimal units, as disks are sold, one decimal below
/// 100.
pub(super) fn size(bytes: u64) -> String {
    let units = [(1e12, "TB"), (1e9, "GB"), (1e6, "MB"), (1e3, "kB")];
    let value = bytes as f64;
    for (scale, unit) in units {
        if value >= scale {
            let n = value / scale;
            return if n >= 100.0 {
                format!("{n:.0} {unit}")
            } else {
                format!("{n:.1} {unit}")
            };
        }
    }
    format!("{bytes} B")
}

/// Whose backups a command reads: a client discovery found, or a registered one it no
/// longer finds (its directory gone, or Battle.net uninstalled it). Only the read-only
/// `backup list -t` and `backup export` reach the second (omad-hz6h), so a purge's
/// backups can be kept first; nothing writes into its folder.
#[derive(Debug, Clone, Copy)]
pub(super) enum Owner<'w> {
    Found(&'w DiscoveredTarget),
    Missing(&'w RegistryEntry),
}

impl<'w> Owner<'w> {
    fn id(self) -> &'w str {
        match self {
            Self::Found(d) => &d.target.id,
            Self::Missing(e) => &e.id,
        }
    }

    fn key(self) -> Option<TargetKey> {
        match self {
            Self::Found(d) => d.target.key,
            Self::Missing(e) => Some(e.key),
        }
    }

    fn client_dir(self) -> &'w std::path::Path {
        match self {
            Self::Found(d) => &d.target.client_dir,
            Self::Missing(e) => &e.client_dir,
        }
    }

    fn target_ref(self) -> TargetRef {
        TargetRef {
            id: self.id().to_owned(),
            key: self.key(),
            mode: None,
        }
    }

    /// The human view's name for it: `retail (12.1.5, mainline)`, or `classic (no longer
    /// installed)`.
    fn label(self) -> String {
        match self {
            Self::Found(d) => format!(
                "{} ({}, {})",
                d.target.id,
                d.target.version,
                family_name(d.target.family)
            ),
            Self::Missing(e) => format!("{} (no longer installed)", e.id),
        }
    }

    /// The same client: by key, else by directory.
    fn same(self, other: Owner<'_>) -> bool {
        match (self.key(), other.key()) {
            // ubs:ignore — comparing target keys (ULIDs), not secrets
            (Some(a), Some(b)) => a == b,
            _ => self.client_dir() == other.client_dir(),
        }
    }
}

/// A client whose backups are listed, as [`only`] names it.
pub(super) trait Holder {
    fn holder_id(&self) -> &str;
}

impl Holder for &DiscoveredTarget {
    fn holder_id(&self) -> &str {
        &self.target.id
    }
}

impl Holder for Owner<'_> {
    fn holder_id(&self) -> &str {
        self.id()
    }
}

/// Runs `backup list` (and bare `backup`).
pub fn list(ctx: &Context, args: &BackupListArgs) -> Result<BackupListOutcome> {
    let world = World::load(ctx)?;
    let mut warnings = world.warnings.clone();
    let mode = world.config.auto_backup.unwrap_or_default();
    let verbose = ctx.output.style.detail();
    let mut listed = readable(ctx, &world, &mut warnings)?;
    let mut show = None;
    if let Some(prefix) = &args.id {
        let (client, id) = only_listed(&listed, prefix, ctx.target.as_deref())?;
        // ubs:ignore — comparing target ids, not secrets
        listed.retain(|(o, _)| o.id() == client);
        show = Some(id);
    }
    let mut targets = Vec::new();
    let mut labels = Vec::new();
    let mut commands = Vec::new();
    let mut partial = false;
    let ring = Ring {
        command: ctx.command,
        actor: ctx.actor,
    };
    // `-v` alone reads and writes the settings cache: a plain listing opens no manifest
    // (M3-D47).
    let mut held = verbose.then(|| Held::load(&world.paths));
    for (owner, backups) in listed {
        labels.push(owner.label());
        let backups = match backups {
            Ok(backups) => backups,
            // Its entry says why, the warning how to fix it; no backup is recommended
            // for it on the strength of a listing that failed.
            Err(error) => {
                let mut warning = Warning::item(&error).about([owner.id().to_owned()]);
                warning.message = format!("{}: {}", owner.id(), error.message);
                warnings.push(warning);
                targets.push(unread_target(&world.paths, owner, &error, mode));
                partial = true;
                continue;
            }
        };
        let view = View {
            mode,
            limit: args.limit,
            show,
            verbose,
        };
        targets.push(target(
            &world.paths,
            owner,
            &backups,
            &view,
            ring,
            held.as_mut(),
        ));
        // A client no longer installed takes no new backup.
        if let Owner::Found(d) = owner
            && stale(d, &backups, crate::clock::now())
        {
            commands.push(CommandHint::new(
                Action::BackupCreate,
                ["omaddons", "backup", "create", "-t", d.target.id.as_str()],
            ));
        }
    }
    if let Some(held) = held {
        held.write(&world.paths);
    }
    Ok(BackupListOutcome {
        data: BackupListData { targets },
        warnings,
        commands,
        labels,
        one: show.is_some(),
        partial,
    })
}

/// The entry of a client whose backups folder cannot be listed: its error, no backup,
/// nothing counted, and what its projection last knew of automatic backups. The
/// projection is never rebuilt from a listing that failed, which would make it empty.
fn unread_target(paths: &Paths, owner: Owner<'_>, error: &Error, mode: AutoBackup) -> BackupTarget {
    let client = ClientPaths::new(owner.client_dir());
    let projection =
        owner.key().and_then(
            |key| match inventory::load_validated(paths, &client, &key) {
                Inventory::Fresh(p) | Inventory::Stale(p, _) => Some(p),
                Inventory::Missing(_) => None,
            },
        );
    let auto = projection
        .as_ref()
        .map(|p| p.auto.clone())
        .unwrap_or_default();
    BackupTarget {
        target: owner.target_ref(),
        auto: AutoView {
            mode,
            capability: auto.capability,
            last: auto.last,
        },
        backups: Vec::new(),
        bytes: 0,
        snapshot_bytes: projection.map_or(0, |p| p.snapshot_bytes),
        free_bytes: backup::fs::free_bytes(&client.backups()),
        shown: 0,
        total: 0,
        error: Some(ItemError::from(error)),
    }
}

/// [`listed`] for the read-only `backup list`: when `-t` names, by key or id, a
/// registered client discovery no longer finds, that client alone (omad-hz6h). Its
/// directory may be gone entirely: it then lists no backup.
fn readable<'w>(
    ctx: &Context,
    world: &'w World,
    warnings: &mut Vec<Warning>,
) -> Result<Vec<(Owner<'w>, Listed)>> {
    if let Some(entry) = world.missing_selected(ctx) {
        let backups = read_backups(&entry.id, &entry.client_dir, warnings);
        return Ok(vec![(
            Owner::Missing(entry),
            backups.map(Option::unwrap_or_default),
        )]);
    }
    Ok(listed(ctx, world, warnings)?
        .into_iter()
        .map(|(d, backups)| (Owner::Found(d), backups))
        .collect())
}

/// One client's backups as a command that reports them or looks one up reads them: its
/// listing, or the `io` error of a backups folder that is there and cannot be listed,
/// which is that client's failure and never a client without backups (omad-ohnbz).
pub(super) type Listed = Result<Vec<BackupRef>>;

/// [`backup::listing`] of the client `id` at `client_dir`, its warnings kept; `None`
/// when it has no backups folder.
fn read_backups(
    id: &str,
    client_dir: &std::path::Path,
    warnings: &mut Vec<Warning>,
) -> Result<Option<Vec<BackupRef>>> {
    match backup::listing(&ClientPaths::new(client_dir)) {
        Ok(listing) => Ok(listing.map(|(backups, found)| {
            warnings.extend(found);
            backups
        })),
        Err(unlistable) => {
            let error = unlistable.error();
            trace::emit(|| {
                format!(
                    "backup: {id}: its backups cannot be listed: {}",
                    error.message
                )
            });
            Err(error)
        }
    }
}

/// Each client `-t` selects, else each that has a `backups/` dir or one that cannot be
/// listed, with its backups, by id. The warnings are `backup.json` files of another
/// version.
pub(super) fn listed<'w>(
    ctx: &Context,
    world: &'w World,
    warnings: &mut Vec<Warning>,
) -> Result<Vec<(&'w DiscoveredTarget, Listed)>> {
    let selected = ctx.target.is_some();
    let candidates: Vec<&DiscoveredTarget> = match ctx.target {
        Some(_) => world.select_many(ctx)?,
        None => world.resolved.targets.iter().collect(),
    };
    let mut listed: Vec<(&DiscoveredTarget, Listed)> = Vec::new();
    for d in candidates {
        match read_backups(&d.target.id, &d.target.client_dir, warnings) {
            Ok(Some(backups)) => listed.push((d, Ok(backups))),
            Ok(None) if selected => listed.push((d, Ok(Vec::new()))),
            Ok(None) => {}
            Err(error) => listed.push((d, Err(error))),
        }
    }
    listed.sort_by(|a, b| a.0.target.id.cmp(&b.0.target.id));
    Ok(listed)
}

/// The clients of `listed` whose backups were listed, with them.
pub(super) fn readable_only<H: Copy>(listed: &[(H, Listed)]) -> Vec<(H, Vec<BackupRef>)> {
    listed
        .iter()
        .filter_map(|(h, backups)| backups.as_ref().ok().map(|b| (*h, b.clone())))
        .collect()
}

/// [`only`] over listings some of which failed: an id none of the listed clients holds
/// may be in one whose backups folder could not be listed, so that client's `io` error
/// stands instead of `not_found` (omad-ohnbz).
pub(super) fn only_listed<H: Holder + Copy>(
    listed: &[(H, Listed)],
    prefix: &str,
    selector: Option<&str>,
) -> Result<(String, BackupId)> {
    match only(&readable_only(listed), prefix, selector) {
        Err(error) if error.code == ErrorCode::NotFound => {
            match listed.iter().find_map(|(_, b)| b.as_ref().err()) {
                Some(unread) => Err(unread.clone()),
                None => Err(error),
            }
        }
        found => found,
    }
}

/// Whether `d`'s `WTF/` holds SavedVariables and none of `backups` is a qualifying one
/// captured in the last [`BACKUP_STALE_AFTER`] before `now`.
fn stale(d: &DiscoveredTarget, backups: &[BackupRef], now: Timestamp) -> bool {
    let window = i64::try_from(BACKUP_STALE_AFTER.as_secs()).unwrap_or(i64::MAX);
    let fresh = |b: &BackupRef| {
        b.qualifying
            && b.captured_at()
                .is_some_and(|at| now.as_second().saturating_sub(at.as_second()) < window)
    };
    !backups.iter().any(fresh)
        && backup::has_saved_variables(&ClientPaths::new(&d.target.client_dir).wtf())
}

/// The client and id of the one backup in `listed` whose id starts with `prefix`.
pub(super) fn only<H: Holder>(
    listed: &[(H, Vec<BackupRef>)],
    prefix: &str,
    selector: Option<&str>,
) -> Result<(String, BackupId)> {
    let list_fix = || match selector {
        Some(t) => Suggestion::command(["omaddons", "backup", "list", "-t", t]),
        None => Suggestion::command(["omaddons", "backup", "list"]),
    };
    backup::check_prefix(prefix, list_fix())?;
    let mut found: Vec<(&H, BackupRef)> = Vec::new();
    for (holder, backups) in listed {
        for b in backup::matching(backups, prefix) {
            found.push((holder, b.clone()));
        }
    }
    match found.as_slice() {
        [(holder, b)] => Ok((holder.holder_id().to_owned(), b.id)),
        [] => {
            let mut newest: Vec<BackupRef> = listed.iter().flat_map(|(_, b)| b.clone()).collect();
            newest.sort_by_key(|b| std::cmp::Reverse(b.captured_at()));
            Err(backup::not_found(prefix, &newest, selector))
        }
        _ => Err(backup::ambiguous(
            prefix,
            found
                .iter()
                .map(|(holder, b)| (b.id, holder.holder_id()))
                .collect(),
        )),
    }
}

/// What a listing shows.
struct View {
    mode: AutoBackup,
    limit: Option<usize>,
    /// Only this backup (`backup list <id>`); the totals still count every one.
    show: Option<BackupId>,
    verbose: bool,
}

/// One target's listing; `snapshot_bytes` and `auto` from the validated inventory
/// projection (rebuilt when stale, which rings the doorbell for `ring`). With `-v`,
/// `held` (the settings cache) gives each shown backup's `settings`.
fn target(
    paths: &Paths,
    owner: Owner<'_>,
    backups: &[BackupRef],
    view: &View,
    ring: Ring<'_>,
    held: Option<&mut Held>,
) -> BackupTarget {
    let client = ClientPaths::new(owner.client_dir());
    let projection = owner.key().map(
        |key| match inventory::load_validated(paths, &client, &key) {
            Inventory::Fresh(inventory) => inventory,
            Inventory::Stale(..) | Inventory::Missing(_) => {
                inventory::rebuild(paths, &client, &key, ring).inventory
            }
        },
    );
    let total = backups.len() as u64;
    let bytes = backups
        .iter()
        .filter_map(|b| b.meta.as_ref().map(|m| m.bytes))
        .sum();
    let mut shown: Vec<BackupItem> = Vec::new();
    let mut held = held;
    let key = owner.key();
    // Whose settings `--addon` resolves against: the client's record now.
    let record = held
        .is_some()
        .then(|| key.and_then(|k| load_record(paths, &k).ok()))
        .flatten()
        .map(|loaded| loaded.value);
    for b in backups
        .iter()
        // ubs:ignore — comparing backup ids, not secrets
        .filter(|b| view.show.is_none_or(|id| id == b.id))
        .take(view.limit.unwrap_or(usize::MAX))
    {
        let mut entry = item(b);
        if view.verbose {
            let captured = b.addons();
            entry.addons = Some(addon_views(captured.as_ref()));
            if let Some(held) = held.as_deref_mut() {
                entry.settings = Some(held.of(key.as_ref(), b).map(|folders| {
                    super::restore_addons::settings_of(captured, folders, record.as_ref())
                }));
            }
        }
        shown.push(entry);
    }
    if let (Some(held), Some(key)) = (held, key) {
        held.listed(key, backups.iter().map(|b| b.id));
    }
    let auto = projection
        .as_ref()
        .map(|p| p.auto.clone())
        .unwrap_or_default();
    BackupTarget {
        target: owner.target_ref(),
        auto: AutoView {
            mode: view.mode,
            capability: auto.capability,
            last: auto.last,
        },
        shown: shown.len() as u64,
        backups: shown,
        bytes,
        snapshot_bytes: projection.map_or(0, |p| p.snapshot_bytes),
        free_bytes: backup::fs::free_bytes(&client.backups()),
        total,
        error: None,
    }
}

/// The addons a backup's record names (`-v`'s `addons`); none when it has no record.
fn addon_views(file: Option<&backup::AddonsFile>) -> Vec<AddonView> {
    file.map(|file| {
        file.addons
            .iter()
            .map(|a| AddonView {
                name: a.name.clone(),
                folders: a.folders.clone(),
                version: a.version.clone(),
            })
            .collect()
    })
    .unwrap_or_default()
}

/// A backup as `backup list` shows it without `-v`.
fn item(b: &BackupRef) -> BackupItem {
    let m = b.meta.as_ref();
    BackupItem {
        id: b.id,
        created_at: m.map(|m| m.created_at),
        captured_at: m.map(|m| m.captured_at),
        kind: m.map(|m| m.kind),
        trigger: m.and_then(|m| m.trigger),
        actor: m.map(|m| m.actor),
        reason: m.and_then(|m| m.reason.clone()),
        files: m.map(|m| m.files),
        bytes: m.map(|m| m.bytes),
        reflinked: m.map(|m| m.reflinked),
        client_running: m.map(|m| m.client_running),
        unsettled: m.map(|m| m.unsettled),
        consistency: m.map(|m| m.consistency),
        integrity: m.map(|m| m.integrity),
        verified_at: m.and_then(|m| m.verified_at),
        baseline: m.and_then(|m| m.baseline),
        restorable: b.restorable,
        qualifying: b.qualifying,
        busy: b.busy,
        addons: None,
        settings: None,
    }
}

/// A backup's `settings` in the human view: each name (a folder listed alone marked
/// "(folder)", an addon with the version that wrote them), `none`, or `unreadable` when
/// its manifest could not be read.
fn settings_line(settings: Option<&[SettingsView]>) -> String {
    match settings {
        None => "unreadable".to_owned(),
        Some([]) => "none".to_owned(),
        Some(entries) => entries
            .iter()
            .map(|s| match (&s.folders_from, &s.captured_version) {
                (FoldersFrom::Folder, _) => format!("{} (folder)", s.addon),
                (_, Some(v)) => format!("{} {v}", s.addon),
                (_, None) => s.addon.clone(),
            })
            .collect::<Vec<_>>()
            .join(", "),
    }
}

fn family_name(family: crate::rules::Family) -> String {
    serde_json::to_value(family)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------
// `backup create`.

/// `backup create`'s data.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BackupCreateData {
    pub dry_run: bool,
    /// The run every backup's history line shares; `null` under `--dry-run`.
    pub run: Option<RunId>,
    /// One per selected client, by id.
    pub targets: Vec<BackupCreateTarget>,
}

/// One client's backup.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BackupCreateTarget {
    pub target: TargetRef,
    /// The backup published, as `backup list` shows it.
    pub backup: Option<BackupItem>,
    /// Its history line; `null` when that could not be written (`history_not_recorded`).
    pub tx: Option<TxId>,
    /// Why no backup was made although nothing failed; `null` for a manual backup.
    pub skipped: Option<BackupSkip>,
    pub error: Option<ItemError>,
    /// `--dry-run`: what it would copy. Omitted without `--dry-run`, and for a client
    /// `--auto` skips or that failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub would: Option<WouldCopy>,
}

/// Why an automatic backup made none.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BackupSkip {
    pub reason: Skip,
}

/// What a backup would copy, from a stat walk of `WTF/`.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct WouldCopy {
    pub files: u64,
    /// The files' apparent size.
    pub bytes: u64,
    /// Whether the filesystem holding the backups clones files (a hint: whether a clone
    /// works is seen when it is tried).
    pub copy: CopyHint,
    /// Free space for unprivileged users beside the backups.
    pub free_bytes: u64,
}

/// How a backup's files would be copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CopyHint {
    /// Cloned: the copy shares its data with `WTF/` until either changes.
    CopyOnWrite,
    ByteCopy,
}

/// `backup create`'s outcome.
#[derive(Debug)]
pub struct BackupCreateOutcome {
    data: BackupCreateData,
    warnings: Vec<Warning>,
    partial: bool,
}

impl Outcome for BackupCreateOutcome {
    type Data = BackupCreateData;

    fn command(&self) -> &'static str {
        "backup create"
    }

    fn data(&self) -> &BackupCreateData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn partial(&self) -> bool {
        self.partial
    }

    fn render_human(&self, w: &mut dyn Write, _style: &Style) -> std::io::Result<()> {
        for t in &self.data.targets {
            let id = &t.target.id;
            if let Some(would) = &t.would {
                let copy = match would.copy {
                    CopyHint::CopyOnWrite => "copy-on-write",
                    CopyHint::ByteCopy => "byte copy",
                };
                writeln!(
                    w,
                    "{id}: would back up {} ({}), {copy} · {} free",
                    files(would.files),
                    size(would.bytes),
                    size(would.free_bytes)
                )?;
            } else if let Some(b) = &t.backup {
                let mut how = vec![files(b.files.unwrap_or(0)), size(b.bytes.unwrap_or(0))];
                how.push(
                    match b.reflinked {
                        Some(Reflinked::All) => "copy-on-write",
                        Some(Reflinked::Some) => "partly copy-on-write",
                        _ => "byte copy",
                    }
                    .to_owned(),
                );
                how.push(
                    match b.consistency {
                        Some(Consistency::Stable) => "stable",
                        _ => "best effort",
                    }
                    .to_owned(),
                );
                // Never "verified" alone (M3-D47): a capture's hashes are its baseline.
                // ubs:ignore — comparing integrity states, not secrets
                if b.integrity == Some(Integrity::Verified) {
                    how.push("verified (capture)".to_owned());
                }
                writeln!(
                    w,
                    "{id}: backed up WTF/ as {} ({})",
                    super::history::short_id(&b.id.to_string()),
                    how.join(", ")
                )?;
            } else if let Some(error) = &t.error {
                writeln!(w, "{id}: not backed up: {}", error.message)?;
            } else if let Some(skipped) = &t.skipped {
                writeln!(w, "{id}: no automatic backup: {}", why(skipped.reason))?;
            }
        }
        Ok(())
    }
}

/// A skip's reason as human output says it.
fn why(reason: Skip) -> &'static str {
    match reason {
        Skip::Off => "auto_backup is off",
        Skip::NoWtf => "there is no WTF/ yet",
        Skip::Running => "the game is running (it writes WTF/ when it exits)",
        Skip::DoneToday => "today's checkpoint was made",
        Skip::Unchanged => "WTF/ is unchanged since the last checkpoint",
        Skip::NoReflink => "the filesystem cannot clone files (auto_backup = \"daily\")",
        Skip::SpaceLow => "too little space, even after pruning old automatic backups",
        Skip::InProgress => "another automatic backup of this client is running",
    }
}

/// `412 files`, `1 file`.
pub(super) fn files(n: u64) -> String {
    crate::output::count(usize::try_from(n).unwrap_or(usize::MAX), "file")
}

const CREATE_COMMAND: &str = "backup create";

/// Runs `backup create`.
pub fn create(ctx: &Context, args: &BackupCreateArgs) -> Result<BackupCreateOutcome> {
    let world = World::load(ctx)?;
    let mut warnings = world.warnings.clone();
    let selected = if args.auto {
        auto_selection(ctx, &world)?
    } else {
        create_selection(ctx, &world, args)?
    };
    let limits = world.config.effective_limits().unwrap_or_default();
    // An automatic backup's decision reads it, a dry run's too.
    let running = if ctx.dry_run && !args.auto {
        RunningScan::default()
    } else {
        let targets: Vec<Target> = selected.iter().map(|d| d.target.clone()).collect();
        detect_running(&targets)
    };
    warnings.extend(running.warning());
    let mode = world.config.auto_backup.unwrap_or_default();
    let run = (!ctx.dry_run).then(RunId::new);
    let mut ones: Vec<One<'_>> = selected
        .iter()
        .map(|d| One {
            ctx,
            world: &world,
            d,
            verify: args.verify,
            min_free: limits.backup_min_free,
            keep_days: limits.backup_auto_keep_days,
            progress: ctx.progress.clone(),
        })
        .collect();
    // Several clients copied in one run count as one: each client's files from where
    // the clients before it end, of a total taken by stat walks before anything is
    // copied. One client reports as it always has.
    if run.is_some() && ones.len() > 1 {
        let auto = args.auto.then_some((&running, mode, &limits));
        let files: Vec<u64> = ones.iter().map(|one| one.files_to_copy(auto)).collect();
        let total: u64 = files.iter().sum();
        if total > 0 {
            ctx.progress
                .announce(Phase::Copy, total, backup::tree::COPY_LABEL);
            let mut base = 0;
            for (one, n) in ones.iter_mut().zip(files) {
                one.progress = ctx.progress.offset(base, total);
                base += n;
            }
        }
    }
    let mut targets = Vec::new();
    let mut first_error = None;
    let mut succeeded = false;
    for one in &ones {
        let d = one.d;
        let done = match run {
            None if args.auto => one.auto_dry_run(&running, mode, &limits),
            None => one.dry_run().map(|(would, found)| {
                let item = BackupCreateTarget {
                    would: Some(would),
                    ..empty_item(d)
                };
                (item, found)
            }),
            Some(run) if args.auto => one.auto(run, &running, mode, &limits),
            Some(run) => one
                .create(run, &running)
                .map(|done| (made_item(&done.created, done.tx), done.warnings)),
        };
        match done {
            Ok((item, found)) => {
                warnings.extend(found);
                succeeded = true;
                targets.push(item);
            }
            Err(error) => {
                let mut warning = Warning::item(&error).about([d.target.id.clone()]);
                warning.message = format!("{}: {}", d.target.id, error.message);
                warnings.push(warning);
                targets.push(BackupCreateTarget {
                    error: Some(ItemError::from(&error)),
                    ..empty_item(d)
                });
                first_error.get_or_insert(error);
            }
        }
    }
    // A client that is played but never changed has no commit whose retention reaches
    // its undo snapshots: after a backup, the pass over every client (at most once a day)
    // does, the ones just backed up included.
    if run.is_some() && targets.iter().any(|t| t.backup.is_some()) {
        let known: Vec<Target> = world
            .resolved
            .targets
            .iter()
            .map(|d| d.target.clone())
            .collect();
        let swept = crate::engine::retention::sweep(
            &world.paths,
            Writer::Backup,
            &known,
            None,
            &crate::engine::retention::RetentionLimits::from(&limits),
            Timestamp::now(),
        );
        warnings.extend(swept.warnings);
    }
    if !succeeded && let Some(error) = first_error {
        return Err(error);
    }
    Ok(BackupCreateOutcome {
        partial: first_error.is_some(),
        data: BackupCreateData {
            dry_run: ctx.dry_run,
            run,
            targets,
        },
        warnings,
    })
}

/// `d`'s item before anything is said about it.
fn empty_item(d: &DiscoveredTarget) -> BackupCreateTarget {
    BackupCreateTarget {
        target: target_ref(d),
        backup: None,
        tx: None,
        skipped: None,
        error: None,
        would: None,
    }
}

/// The item of a backup `created`, its history line `tx`.
fn made_item(created: &Created, tx: Option<TxId>) -> BackupCreateTarget {
    BackupCreateTarget {
        target: TargetRef {
            key: Some(created.meta.target),
            id: created.meta.target_id.clone(),
            mode: None,
        },
        backup: Some(published(created)),
        tx,
        skipped: None,
        error: None,
        would: None,
    }
}

/// The clients `backup create --auto` considers: those `-t` names, else every live
/// client, by id (one without a `WTF/` is skipped `no_wtf`, never an error).
fn auto_selection<'w>(ctx: &Context, world: &'w World) -> Result<Vec<&'w DiscoveredTarget>> {
    if ctx.target.is_some() {
        return world.select_many(ctx);
    }
    let mut live: Vec<&DiscoveredTarget> = world
        .resolved
        .targets
        .iter()
        // ubs:ignore — comparing target kinds, not secrets
        .filter(|d| d.target.kind == TargetKind::Live)
        .collect();
    live.sort_by(|a, b| a.target.id.cmp(&b.target.id));
    Ok(live)
}

/// The clients `backup create` backs up (M3-D43): those `-t` names, else every live
/// client that has a `WTF/`, by id. Without `-t`, none is `target_not_found` (only test
/// clients have one: one fix each, with `-t`) or `not_found` (no client has one). A
/// `WTF` that is there and cannot be looked into counts as one (omad-snvqk): its client
/// is kept, to fail on its own with the `io` error, never left out without a word.
fn create_selection<'w>(
    ctx: &Context,
    world: &'w World,
    args: &BackupCreateArgs,
) -> Result<Vec<&'w DiscoveredTarget>> {
    if ctx.target.is_some() {
        return world.select_many(ctx);
    }
    let has_wtf = |d: &&DiscoveredTarget| match capture::wtf(&ClientPaths::new(
        &d.target.client_dir,
    )) {
        capture::Wtf::There(_) => true,
        capture::Wtf::Absent => false,
        capture::Wtf::Unreadable { kind, .. } => {
            trace::emit(|| {
                format!(
                    "backup create: {}: its WTF cannot be looked into ({kind:?}); kept, to fail on its own",
                    d.target.id
                )
            });
            true
        }
    };
    let mut with_wtf: Vec<&DiscoveredTarget> =
        world.resolved.targets.iter().filter(has_wtf).collect();
    with_wtf.sort_by(|a, b| a.target.id.cmp(&b.target.id));
    let live: Vec<&DiscoveredTarget> = with_wtf
        .iter()
        .copied()
        // ubs:ignore — comparing target kinds, not secrets
        .filter(|d| d.target.kind == TargetKind::Live)
        .collect();
    if !live.is_empty() {
        return Ok(live);
    }
    if world.resolved.targets.is_empty() {
        return Err(Error::new(
            ErrorCode::TargetNotFound,
            "no WoW client was found on this machine",
            Suggestion::text("omaddons targets add <path>"),
        ));
    }
    let argv = |id: &str| {
        let mut argv = vec!["omaddons", "backup", "create", "-t", id];
        if args.verify {
            argv.push("--verify");
        }
        Suggestion::command(argv)
    };
    let Some((first, rest)) = with_wtf.split_first() else {
        return Err(Error::new(
            ErrorCode::NotFound,
            "no client has a WTF/ to back up yet: none has been launched",
            Suggestion::text("launch a client once; it creates WTF/"),
        ));
    };
    let ids: Vec<&str> = with_wtf.iter().map(|d| d.target.id.as_str()).collect();
    let mut error = Error::new(
        ErrorCode::TargetNotFound,
        format!(
            "only test clients have a WTF/ ({}); name one with -t",
            ids.join(", ")
        ),
        argv(&first.target.id),
    )
    .details(serde_json::json!({ "candidates": ids }));
    for d in rest {
        error = error.alternative(argv(&d.target.id));
    }
    Err(error)
}

/// One client's backup, made or planned.
struct One<'a> {
    ctx: &'a Context,
    world: &'a World,
    d: &'a DiscoveredTarget,
    verify: bool,
    /// `limits.backup_min_free_mb` in bytes; 0 turns the warning off.
    min_free: u64,
    /// `limits.backup_auto_keep_days`, for the retention pass after the backup.
    keep_days: usize,
    /// The run's progress, as this client's share of it when the run copies several.
    progress: ProgressSink,
}

/// A backup made, its history line (when written) and what it warned.
struct Done {
    created: Created,
    tx: Option<TxId>,
    warnings: Vec<Warning>,
}

impl One<'_> {
    fn client(&self) -> ClientPaths {
        ClientPaths::new(&self.d.target.client_dir)
    }

    /// The free space beside the client's backups, and `backup_space_low` when it is
    /// below the configured minimum. A manual backup goes ahead anyway: it was asked for
    /// (M3-D48).
    fn space(&self) -> (u64, Option<Warning>) {
        let free = backup::fs::free_bytes(&self.client().backups());
        let low = (self.min_free > 0 && free < self.min_free).then(|| {
            Warning::new(
                WarningCode::BackupSpaceLow,
                format!(
                    "{}: only {} is free beside its backups, below limits.backup_min_free_mb ({} MiB)",
                    self.d.target.id,
                    size(free),
                    self.min_free >> 20
                ),
            )
            .with_fix(Suggestion::text(
                "free some space, or lower limits.backup_min_free_mb in config.toml",
            ))
        });
        (free, low)
    }

    /// `--dry-run`: what a backup would copy, from a read-only stat walk. Writes nothing.
    fn dry_run(&self) -> Result<(WouldCopy, Vec<Warning>)> {
        let client = self.client();
        let (files, bytes) = self.walked()?;
        let (free_bytes, low) = self.space();
        let copy = match backup::fs::clone_hint(&client.meta_dir()) {
            CloneHint::Capable => CopyHint::CopyOnWrite,
            CloneHint::Incapable => CopyHint::ByteCopy,
        };
        let would = WouldCopy {
            files,
            bytes,
            copy,
            free_bytes,
        };
        Ok((would, low.into_iter().collect()))
    }

    /// The regular files in the client's `WTF/`, and their bytes, from a read-only stat
    /// walk (no lock).
    fn walked(&self) -> Result<(u64, u64)> {
        let client = self.client();
        let source = capture::locate(&client, &self.d.target.id)?;
        let walked =
            backup::tree::walk(&source.root, BACKUP_TREE_MAX_ENTRIES, BACKUP_TREE_MAX_DEPTH)
                .map_err(|e| e.error(&WtfPathRedactor::for_client(&client)))?;
        let files: Vec<&backup::ManifestEntry> = walked
            .entries
            .iter()
            // ubs:ignore — comparing entry kinds, not secrets
            .filter(|e| e.kind == backup::EntryKind::File)
            .collect();
        Ok((files.len() as u64, files.iter().map(|e| e.size).sum()))
    }

    /// How many files this client's backup will copy, for the run's progress total: 0
    /// when its `WTF/` cannot be walked (the copy reports why) or, under `--auto`, when
    /// no backup is due. A hint taken before copying: a file added since only makes the
    /// count reach the total sooner, which the sink caps.
    fn files_to_copy(&self, auto: Option<(&RunningScan, AutoBackup, &EffectiveLimits)>) -> u64 {
        if let Some((running, mode, limits)) = auto {
            let Ok(scopes) = fence::table(
                &self.world.paths,
                std::slice::from_ref(&self.d.target.client_dir),
                None,
            ) else {
                return 0;
            };
            let req = self.auto_run(&scopes, running, mode, limits);
            if matches!(auto::due(&req, &self.client()), Decision::Skip(_)) {
                return 0;
            }
        }
        self.walked().map_or(0, |(files, _)| files)
    }

    /// Registers the client if needed, copies its `WTF/` (no lock held), then appends
    /// the backup's history line under the lock, rings the doorbell and runs retention.
    fn create(&self, run: RunId, running: &RunningScan) -> Result<Done> {
        let client = self.client();
        capture::locate(&client, &self.d.target.id)?;
        let (_, low) = self.space();
        let scopes = fence::table(
            &self.world.paths,
            std::slice::from_ref(&self.d.target.client_dir),
            None,
        )?;
        let target = registered(self.ctx, self.world, self.d, &scopes, CREATE_COMMAND)?;
        let client_running = running.unavailable.is_some()
            || running.clients.contains_key(&self.d.target.client_dir);
        let req = CreateRequest {
            target: &target,
            kind: BackupKind::Manual,
            trigger: None,
            actor: self.ctx.actor,
            reason: self.ctx.reason.clone(),
            // A manual backup byte-copies where it cannot clone.
            policy: ClonePolicy::Preferred,
            verify: self.verify,
            client_running,
            command: CREATE_COMMAND,
        };
        let created = capture::create(&self.world.paths, &scopes, &req, &self.progress)
            .map_err(capture::CreateError::into_error)?;
        let mut warnings: Vec<Warning> = low.into_iter().collect();
        warnings.extend(created.warnings.iter().cloned());
        let tx = match self.record(&scopes, &created, run) {
            Ok(()) => Some(created.tx),
            Err(error) => {
                warnings.push(not_recorded(&self.world.paths, &target.id, &error));
                None
            }
        };
        doorbell::ring(&self.world.paths, CREATE_COMMAND, self.ctx.actor);
        warnings.extend(self.retain(&scopes, &target));
        Ok(Done {
            created,
            tx,
            warnings,
        })
    }

    /// `--auto`: the after-play checkpoint (M3-D31), made only when due; a skip is a
    /// success with its reason. A backup made gets its history line, the doorbell and
    /// retention, as one asked for does.
    fn auto(
        &self,
        run: RunId,
        running: &RunningScan,
        mode: AutoBackup,
        limits: &EffectiveLimits,
    ) -> Result<(BackupCreateTarget, Vec<Warning>)> {
        let scopes = fence::table(
            &self.world.paths,
            std::slice::from_ref(&self.d.target.client_dir),
            None,
        )?;
        let req = self.auto_run(&scopes, running, mode, limits);
        let register = || registered(self.ctx, self.world, self.d, &scopes, CREATE_COMMAND);
        let outcome = auto::run(&req, &register);
        let mut warnings = outcome.warnings;
        match outcome.result {
            AutoResult::Skipped(skip) => {
                let item = BackupCreateTarget {
                    skipped: Some(BackupSkip { reason: skip }),
                    ..empty_item(self.d)
                };
                Ok((item, warnings))
            }
            AutoResult::Failed(error) => Err(error),
            AutoResult::Created(created) => {
                let target = outcome.target.unwrap_or_else(|| self.d.target.clone());
                warnings.extend(created.warnings.iter().cloned());
                let tx = match self.record(&scopes, &created, run) {
                    Ok(()) => Some(created.tx),
                    Err(error) => {
                        warnings.push(not_recorded(&self.world.paths, &target.id, &error));
                        None
                    }
                };
                doorbell::ring(&self.world.paths, CREATE_COMMAND, self.ctx.actor);
                warnings.extend(self.retain(&scopes, &target));
                Ok((made_item(&created, tx), warnings))
            }
        }
    }

    /// `--auto --dry-run`: whether one is due, and what it would copy; writes nothing.
    fn auto_dry_run(
        &self,
        running: &RunningScan,
        mode: AutoBackup,
        limits: &EffectiveLimits,
    ) -> Result<(BackupCreateTarget, Vec<Warning>)> {
        let scopes = fence::table(
            &self.world.paths,
            std::slice::from_ref(&self.d.target.client_dir),
            None,
        )?;
        let req = self.auto_run(&scopes, running, mode, limits);
        match auto::due(&req, &self.client()) {
            Decision::Skip(skip) => {
                let item = BackupCreateTarget {
                    skipped: Some(BackupSkip { reason: skip }),
                    ..empty_item(self.d)
                };
                Ok((item, Vec::new()))
            }
            Decision::Go(_) => self.dry_run().map(|(would, found)| {
                let item = BackupCreateTarget {
                    would: Some(would),
                    ..empty_item(self.d)
                };
                (item, found)
            }),
        }
    }

    /// The after-play attempt on this client.
    fn auto_run<'s>(
        &'s self,
        scopes: &'s ScopeTable,
        running: &RunningScan,
        mode: AutoBackup,
        limits: &'s EffectiveLimits,
    ) -> AutoRun<'s> {
        AutoRun {
            paths: &self.world.paths,
            scopes,
            target: self.d,
            trigger: Trigger::PostSession,
            mode,
            limits,
            running: running.unavailable.is_some()
                || running.clients.contains_key(&self.d.target.client_dir),
            actor: self.ctx.actor,
            reason: self.ctx.reason.clone(),
            command: CREATE_COMMAND,
            progress: &self.progress,
            record_skips: true,
        }
    }

    /// The retention pass on the client's backups after a backup (M3-D32), outside the
    /// lock. A failure is only `retention_failed`: the backup stands.
    fn retain(&self, scopes: &ScopeTable, target: &Target) -> Option<Warning> {
        let ring = Ring {
            command: CREATE_COMMAND,
            actor: self.ctx.actor,
        };
        let opts = PruneOpts::default();
        let client = self.client();
        let pass = prune::retain(
            &self.world.paths,
            scopes,
            &client,
            target.key.as_ref(),
            self.keep_days,
            &opts,
            ring,
        );
        let error = pass.err()?;
        Some(
            Warning::new(
                WarningCode::RetentionFailed,
                format!(
                    "{}: pruning old backups after the backup failed: {}",
                    target.id, error.message
                ),
            )
            .with_fix(Suggestion::command([
                "omaddons",
                "backup",
                "prune",
                "-t",
                target.id.as_str(),
            ]))
            .about([target.id.as_str()]),
        )
    }

    /// Appends `created`'s history line (M3-D33) under the global lock, recovering first.
    fn record(&self, scopes: &ScopeTable, created: &Created, run: RunId) -> Result<()> {
        record_line(
            self.ctx,
            &self.world.paths,
            scopes,
            created,
            (run, CREATE_COMMAND),
        )
    }
}

/// Appends `created`'s history line (M3-D33) under the global lock, recovering first,
/// for `command`.
fn record_line(
    ctx: &Context,
    paths: &Paths,
    scopes: &ScopeTable,
    created: &Created,
    (run, command): (RunId, &'static str),
) -> Result<()> {
    let entry = backup_line(ctx, created, run);
    let guard = GlobalLock::acquire(paths, command)?;
    ctx.notes.warn_all(&recover_under(
        &guard,
        paths,
        &no_saved_variables,
        command,
        ctx.actor,
    ));
    let mut s = WriteSession::untracked(Writer::Backup, scopes, "history");
    ensure_dir_all(&mut s, paths.state_dir())?;
    history::append(&mut s, paths, &entry)?;
    drop(guard);
    Ok(())
}

/// `created`'s history line (M3-D33), of `run`.
fn backup_line(ctx: &Context, created: &Created, run: RunId) -> HistoryEntry {
    let meta = &created.meta;
    HistoryEntry {
        schema_version: history::CURRENT,
        tx: created.tx,
        kind: TxKind::Backup,
        at: crate::clock::now(),
        target: Some(meta.target),
        targets: Vec::new(),
        actor: ctx.actor,
        reason: ctx.reason.clone(),
        argv: ctx.argv.clone(),
        ops: Vec::new(),
        result: TxResult::Committed,
        reverts: None,
        sv_deferred: false,
        sv_restored: None,
        created_addons_dir: false,
        run: Some(run),
        backup: Some(BackupNote {
            id: meta.id,
            kind: meta.kind,
            files: meta.files,
            bytes: meta.bytes,
        }),
        // A backup is never applied from a stored plan.
        plan: None,
        doctor_run_id: None,
        repairs: Vec::new(),
        // A backup moves no release.
        transitions: Vec::new(),
    }
}

/// `d`'s client as registered: under the global lock (recovering first, as every change
/// does) when it was not yet, so a backup of it can name its key.
fn registered(
    ctx: &Context,
    world: &World,
    d: &DiscoveredTarget,
    scopes: &ScopeTable,
    command: &'static str,
) -> Result<Target> {
    let paths = &world.paths;
    let mut target = d.target.clone();
    if target.key.is_some() {
        return Ok(target);
    }
    let guard = GlobalLock::acquire(paths, command)?;
    ctx.notes.warn_all(&recover_under(
        &guard,
        paths,
        &no_saved_variables,
        command,
        ctx.actor,
    ));
    let mut s = WriteSession::untracked(Writer::Backup, scopes, "registry");
    let mut registry = LockedRegistry::load(&guard, paths)?;
    let key = registry.ensure_registered(&mut s, d)?;
    if let Some(entry) = registry.registry().entry(&key) {
        target.id.clone_from(&entry.id);
    }
    target.key = Some(key);
    Ok(target)
}

/// `history_not_recorded`: the backup stands, without its history line.
fn not_recorded(paths: &Paths, target_id: &str, error: &Error) -> Warning {
    Warning::new(
        WarningCode::HistoryNotRecorded,
        format!(
            "{target_id}: the backup was made, but its history line could not be written: {}",
            error.message
        ),
    )
    .with_fix(Suggestion::text(format!(
        "check that {} is writable and no other omaddons command is stuck",
        paths.state_dir().display()
    )))
}

/// A published backup as `backup list` shows it.
fn published(created: &Created) -> BackupItem {
    let meta: &BackupMeta = &created.meta;
    let b = BackupRef {
        id: meta.id,
        meta: Some(meta.clone()),
        dir: created.dir.clone(),
        // ubs:ignore — comparing integrity states, not secrets
        restorable: meta.integrity != Integrity::Damaged && !meta.wtf_outside_client,
        qualifying: backup::qualifying(meta),
        busy: false,
        manifest_stamp: None,
    };
    item(&b)
}

// ---------------------------------------------------------------------------------------
// `backup restore`.

const RESTORE_COMMAND: &str = "backup restore";

/// What `backup restore` puts back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RestoreMode {
    /// The whole `WTF/`.
    Whole,
    /// Single addons' SavedVariables (`--addon`).
    Addons,
}

/// `backup restore`'s data.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BackupRestoreData {
    pub dry_run: bool,
    pub target: TargetRef,
    /// The restore's transaction, which `undo` reverts; `null` under `--dry-run`.
    pub tx: Option<TxId>,
    /// `restore`.
    pub kind: TxKind,
    pub mode: RestoreMode,
    pub backup: RestoreSource,
    /// A whole restore's files; `null` for `--addon`, whose files `addons` counts.
    pub files: Option<RestoreFiles>,
    /// The current `WTF/`, kept as a backup first; `null` under `--dry-run`, when none
    /// was made (`before_restore_skipped`), and for `--addon`.
    pub before_restore: Option<KeptBackup>,
    /// `none`: a restore is refused while the client runs, so nothing needs a reload or a
    /// restart (the client reads `WTF/` when it starts).
    pub reload_required: ReloadRequired,
    /// `--dry-run`: the token `--if-match` takes to restore exactly this (M3-D46); `null`
    /// for a real run.
    pub precondition: Option<String>,
    /// The stored preview's id; `null` on a real run or when storage declined.
    pub plan_id: Option<PlanId>,
    /// The stored preview's expiry; `null` when no plan was stored.
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub plan_expires_at: Option<Timestamp>,
    /// What approving this dry run covers; `null` on a real run.
    pub approval: Option<Approval>,
    /// `verified` when the exchange was probed where it runs; `unverified` under
    /// `--dry-run`, which does not probe it.
    pub exchange: Exchange,
    /// `--addon`: each addon whose settings come back; `null` for a whole restore.
    pub addons: Option<Vec<AddonRestore>>,
}

/// One addon a `--addon` restore puts settings back for.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct AddonRestore {
    /// Its name, as the backup's addon record, the target's record, or the folder named.
    pub addon: String,
    /// The folders whose SavedVariables come back.
    pub folders: Vec<FolderName>,
    /// Where those folders came from: `backup` (what it owned when the backup was taken),
    /// `installed` (not in the backup's addon record: what it owns now), or `folder` (a
    /// bare folder of the backup).
    pub folders_from: FoldersFrom,
    /// The version that wrote those settings, when the backup recorded it.
    pub captured_version: Option<String>,
    /// The version installed now, when it is managed.
    pub installed_version: Option<String>,
    /// Folders it owns now that it did not when the backup was taken, so the backup holds
    /// no settings of theirs: left as they are.
    pub new_folders: Vec<FolderName>,
    pub files: crate::engine::restore_addons::AddonFiles,
}

/// Where a `--addon` restore's folders came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FoldersFrom {
    Backup,
    Installed,
    Folder,
}

/// The backup a restore puts back.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct RestoreSource {
    pub id: BackupId,
    #[schemars(schema_with = "crate::contract::schema::timestamp")]
    pub captured_at: Timestamp,
    pub kind: BackupKind,
    /// What its content is proved to be (M3-D47): `verified` only when the copy put back
    /// matched its recorded hashes (under `--dry-run`, when it has hashes a restore will
    /// check), else `metadata_only`.
    pub integrity: Integrity,
}

/// The `before_restore` backup a restore kept.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct KeptBackup {
    pub id: BackupId,
}

/// `backup restore`'s outcome.
#[derive(Debug)]
pub struct BackupRestoreOutcome {
    pub(super) data: BackupRestoreData,
    pub(super) preview: Option<Box<Preview>>,
    pub(super) warnings: Vec<Warning>,
    /// `undo <tx>` after a real run.
    pub(super) commands: Vec<CommandHint>,
    /// For human output: the source's trigger and hashes' baseline, and whether a dry run
    /// would keep the current `WTF/` as a backup.
    pub(super) trigger: Option<Trigger>,
    pub(super) baseline: Option<Baseline>,
    pub(super) would_keep: bool,
    /// How long the commit held the global lock, for the `-v` log line.
    pub lock_held_ms: Option<u64>,
}

impl Storable for BackupRestoreOutcome {
    fn take_preview(&mut self) -> Option<Preview> {
        self.preview.take().map(|preview| *preview)
    }

    fn record_plan(&mut self, plan_id: PlanId, expires_at: Timestamp, hint: CommandHint) {
        self.data.plan_id = Some(plan_id);
        self.data.plan_expires_at = Some(expires_at);
        self.commands.insert(0, hint);
    }
}

/// Keeps a command's original M3 precondition, without changing its binding rules.
/// A normalization failure declines storage while the preview and its approval stand.
pub(super) fn bound_preview(
    ctx: &Context,
    args: &StorableArgs<'_>,
    precondition: Precondition,
    approval: Approval,
    changes: bool,
) -> Option<Box<Preview>> {
    if !changes {
        return None;
    }
    match StoredIntent::from_args(ctx, args) {
        Ok(intent) => Some(Box::new(Preview {
            intent,
            precondition,
            releases: Vec::new(),
            approval,
            changes,
        })),
        Err(error) => {
            ctx.notes.warn(intent::plan_not_stored(
                &crate::state::plans::NotStored::Io(format!(
                    "this preview cannot be stored: {}",
                    error.message
                )),
            ));
            None
        }
    }
}

impl Outcome for BackupRestoreOutcome {
    type Data = BackupRestoreData;

    fn command(&self) -> &'static str {
        RESTORE_COMMAND
    }

    fn data(&self) -> &BackupRestoreData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn commands(&self) -> &[CommandHint] {
        &self.commands
    }

    fn render_human(&self, w: &mut dyn Write, _style: &Style) -> std::io::Result<()> {
        let d = &self.data;
        let (id, b) = (&d.target.id, &d.backup);
        let f = &d.files.unwrap_or_default();
        let short = |id: &str| super::history::short_id(id);
        let from = format!(
            "backup {} ({}, {})",
            short(&b.id.to_string()),
            when(b.captured_at, crate::clock::now()),
            kind_label(b.kind, self.trigger)
        );
        if let Some(addons) = &d.addons {
            render_addons(w, d, addons, &from)?;
        } else if d.dry_run {
            writeln!(
                w,
                "{id}: would restore WTF/ from {from}: {}, {} differed, {} created since",
                files(f.restored),
                f.differed,
                f.created_since
            )?;
            if self.would_keep {
                writeln!(
                    w,
                    "  would keep the current WTF/ as a backup (before restore)"
                )?;
            }
        } else {
            writeln!(
                w,
                "{id}: restored WTF/ from {from}: {}, {} differed",
                files(f.restored),
                f.differed
            )?;
            if let Some(kept) = &d.before_restore {
                writeln!(
                    w,
                    "  kept the current WTF/ as backup {} (before restore)",
                    short(&kept.id.to_string())
                )?;
            }
        }
        writeln!(w, "  {}", proved(b.integrity, self.baseline, d.dry_run))?;
        if let Some(tx) = &d.tx {
            let tx = tx.to_string();
            writeln!(w, "tx {} · undo: omaddons undo {tx}", short(&tx))?;
        }
        if let Some(token) = &d.precondition {
            writeln!(w, "Run it bound to this preview: --if-match {token}")?;
        }
        intent::render_plan_line(w, d.plan_id.as_ref(), d.plan_expires_at.as_ref())
    }
}

/// A `--addon` restore's lines: what comes back and from where, each addon's version note
/// and its files, by what happens to them. Addon names and counts only, never a path.
fn render_addons(
    w: &mut dyn Write,
    d: &BackupRestoreData,
    addons: &[AddonRestore],
    from: &str,
) -> std::io::Result<()> {
    let id = &d.target.id;
    let whose: Vec<String> = addons
        .iter()
        .map(|a| crate::output::possessive(&a.addon))
        .collect();
    let whose = whose.join(" and ");
    let total: u64 = addons
        .iter()
        .map(|a| a.files.replaced + a.files.restored + a.files.created_since)
        .sum();
    if d.dry_run {
        writeln!(w, "{id}: would restore {whose} SavedVariables from {from}")?;
    } else {
        writeln!(
            w,
            "{id}: restored {whose} SavedVariables from {from}: {}",
            files(total)
        )?;
    }
    for a in addons {
        let name = &a.addon;
        match (&a.captured_version, &a.installed_version) {
            (Some(then), Some(now)) => {
                writeln!(
                    w,
                    "  settings written by {name} {then}; installed now: {now}"
                )?;
            }
            (Some(then), None) => {
                writeln!(w, "  settings written by {name} {then}; not installed now")?;
            }
            (None, Some(now)) => writeln!(
                w,
                "  the version of {name} that wrote them is not recorded; installed now: {now}"
            )?,
            (None, None) => {}
        }
        if matches!(a.folders_from, FoldersFrom::Installed) {
            writeln!(
                w,
                "  {name} is not in this backup's addon record; using today's folders"
            )?;
        }
        if !a.new_folders.is_empty() {
            let left: Vec<&str> = a.new_folders.iter().map(FolderName::as_str).collect();
            writeln!(
                w,
                "  not in this backup; left as it is: {}",
                left.join(", ")
            )?;
        }
        if d.dry_run {
            let n = &a.files;
            let prefix = if addons.len() > 1 {
                format!("{name}: ")
            } else {
                String::new()
            };
            writeln!(
                w,
                "  {prefix}{}: {} replaced, {} restored (absent now), {} created since (moved aside)",
                files(n.replaced + n.restored + n.created_since),
                n.replaced,
                n.restored,
                n.created_since
            )?;
        }
    }
    Ok(())
}

/// What a restore says its content is proved to be (M3-D47): never "verified" for a
/// backup whose content no hash checked.
fn proved(integrity: Integrity, baseline: Option<Baseline>, dry_run: bool) -> String {
    // No baseline beside hashes: a `backup verify` stopped between its two writes, so
    // they were recorded later, as `backup list` says.
    let hashes = match baseline {
        Some(Baseline::Import) => "import-time hashes",
        Some(Baseline::Later) | None => "hashes recorded later (unchanged since then)",
        Some(Baseline::Capture) => "capture-time hashes",
    };
    match (integrity, dry_run) {
        (Integrity::Verified, false) => format!("verified against {hashes}"),
        (Integrity::Verified, true) => format!("its files will be checked against {hashes}"),
        _ => "metadata checked; content not verified".to_owned(),
    }
}

/// Runs `backup restore` in M3-D24's order, so a refusal never costs a copy: resolve and
/// reserve the backup (M3-D48); refuse a partial one, a newer state and a running client;
/// plan; under `--dry-run`, stop there with the token; compare `--if-match`; begin (the
/// exchange probed where it will run); keep the current `WTF/` as a backup (M3-D26); and
/// restore. Then backup retention runs once, the source pinned.
pub fn restore_backup(ctx: &Context, args: &BackupRestoreArgs) -> Result<BackupRestoreOutcome> {
    if !args.addon.is_empty() {
        return super::restore_addons::run(ctx, args);
    }
    let world = World::load(ctx)?;
    let mut warnings = world.warnings.clone();
    let (d, backup) = named_backup(ctx, &world, &args.id, "a restore", &mut warnings)?;
    let reservation = restore::reserve(&backup)?;
    if backup.meta.as_ref().is_some_and(|m| m.partial) {
        return Err(partial(&backup, &d.target.id));
    }
    let engine = super::engine::Engine::new(ctx, &world, RESTORE_COMMAND)?;
    engine.refuse_restore(&d.target, backup.meta.as_ref().map_or(0, |m| m.files))?;
    let plan = restore::plan(&world.paths, &d.target, &backup)?;
    let meta = backup
        .meta
        .clone()
        .ok_or_else(|| Error::internal("a restorable backup has its metadata"))?;
    let client = ClientPaths::new(&d.target.client_dir);
    let bound = of_restore(&RestorePart {
        key: d.target.key,
        generation: plan.generation,
        backup: backup.id,
        files: &plan.files,
        backup_json: meta_digest(&backup),
        wtf: plan.observed.map(|stamp| stamp.to_string()),
    });
    let mut data = BackupRestoreData {
        dry_run: ctx.dry_run,
        target: target_ref(d),
        tx: None,
        kind: TxKind::Restore,
        mode: RestoreMode::Whole,
        backup: RestoreSource {
            id: backup.id,
            captured_at: meta.captured_at,
            kind: meta.kind,
            integrity: meta.integrity,
        },
        files: Some(plan.files),
        before_restore: None,
        // No restore runs while its client does (`refuse_restore` above, and the commit
        // window again), so there is no game to reload or restart.
        reload_required: ReloadRequired::None,
        precondition: None,
        plan_id: None,
        plan_expires_at: None,
        approval: None,
        exchange: Exchange::Unverified,
        addons: None,
    };
    if ctx.dry_run {
        // The mount checks only: no probe, nothing written. A token given with it
        // previews afresh.
        let topology = restore::preflight(&client, &backup.wtf(), None)?;
        let clones = matches!(
            backup::fs::clone_hint(&client.meta_dir()),
            CloneHint::Capable
        );
        // What the run will do about the current `WTF/`, by the rule `keep_current`
        // follows: said here as the run says it, so a preview (the widget's plan sheet
        // reads this warning) never promises a backup the run then does not make.
        let would_keep = topology.wtf.is_some() && clones;
        if !would_keep {
            warnings.push(before_restore_skipped(&d.target.id, true));
        }
        data.precondition = Some(bound.token());
        let approval = Approval::of_restore(d.target.key, &d.target.id, backup.id, &[]);
        data.approval = Some(approval.clone());
        let preview = bound_preview(
            ctx,
            &StorableArgs::BackupRestore {
                args,
                backup: backup.id,
                target: IntentTarget::of(&d.target),
            },
            bound,
            approval,
            true,
        );
        return Ok(BackupRestoreOutcome {
            data,
            preview,
            warnings,
            commands: Vec::new(),
            trigger: meta.trigger,
            baseline: meta.baseline,
            would_keep,
            lock_held_ms: None,
        });
    }
    let preview = preview_argv(&ctx.argv);
    check(ctx.if_match.as_deref(), &bound, &preview)?;
    // The errors ledger's light read: before the reservation's locks, and recorded after
    // the restore returns, which finds the restore's own history line and ends the
    // lifetime of the databases it replaced.
    let captured = engine.light_capture(&[&d.target]);
    let begun = restore::begin(&world.paths, &client, &backup)?;
    let run = RunId::new();
    let kept = match keep_current(ctx, &world, d, &begun.topology) {
        Ok(kept) => kept,
        Err(error) => {
            begun.abandon(&world.paths, &client);
            return Err(error);
        }
    };
    let before_restore = match &kept {
        Some(created) => {
            warnings.extend(created.warnings.iter().cloned());
            Some(backup_line(ctx, created, run))
        }
        None => {
            warnings.push(before_restore_skipped(&d.target.id, false));
            None
        }
    };
    let binding = ctx.if_match.as_ref().map(|_| RestoreBinding { preview });
    let restore::Begun {
        tx,
        inflight,
        topology,
    } = begun;
    let req = RestoreRequest {
        target: d,
        backup: &backup,
        reservation,
        topology,
        tx,
        inflight,
        plan: &plan,
        before_restore,
        reason: ctx.reason.clone(),
        run,
    };
    let done = engine.restore(req, binding.as_ref().map(|b| b as &dyn Binding));
    engine.light_commit(captured, run);
    let done = done?;
    warnings.extend(done.warnings.iter().cloned());
    warnings.extend(retain_source(ctx, &world, d, done.key, backup.id));
    data.tx = Some(done.tx);
    data.target.key = Some(done.key);
    data.backup.integrity = done.integrity;
    data.files = Some(done.files);
    data.before_restore = kept.map(|created| KeptBackup {
        id: created.meta.id,
    });
    data.exchange = done.exchange;
    let tx = done.tx.to_string();
    Ok(BackupRestoreOutcome {
        data,
        preview: None,
        warnings,
        commands: vec![CommandHint::new(
            Action::Undo,
            ["omaddons", "undo", tx.as_str()],
        )],
        trigger: meta.trigger,
        baseline: meta.baseline,
        would_keep: false,
        lock_held_ms: Some(done.lock_held_ms),
    })
}

/// The client and the backup `prefix` names (`restore`, `export`): on the one client `-t`
/// selects, else on whichever has it. A backup on another client than `-t`'s is
/// `not_found`, with a fix naming its own. `what` names the command in a refusal of
/// several clients (`a restore`).
pub(super) fn named_backup<'w>(
    ctx: &Context,
    world: &'w World,
    prefix: &str,
    what: &str,
    warnings: &mut Vec<Warning>,
) -> Result<(&'w DiscoveredTarget, BackupRef)> {
    match named(ctx, world, prefix, what, warnings, Reach::Found)? {
        (Owner::Found(d), b) => Ok((d, b)),
        (Owner::Missing(_), _) => Err(Error::internal(
            "a backup of a client no longer installed was named for a change",
        )),
    }
}

/// Which clients' backups [`named`] looks among.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// The clients discovery found: a command that may write to the backup's client.
    Found,
    /// Also the registered clients it no longer finds, for `backup export`, which only
    /// reads them (omad-hz6h).
    AlsoMissing,
}

/// [`named_backup`] over the clients `reach` admits.
fn named<'w>(
    ctx: &Context,
    world: &'w World,
    prefix: &str,
    what: &str,
    warnings: &mut Vec<Warning>,
    reach: Reach,
) -> Result<(Owner<'w>, BackupRef)> {
    let missing: &[RegistryEntry] = match reach {
        Reach::Found => &[],
        Reach::AlsoMissing => &world.resolved.missing,
    };
    let owners =
        (world.resolved.targets.iter().map(Owner::Found)).chain(missing.iter().map(Owner::Missing));
    let mut all: Vec<(Owner<'w>, Listed)> = Vec::new();
    for owner in owners {
        let backups = read_backups(owner.id(), owner.client_dir(), warnings);
        all.push((owner, backups.map(Option::unwrap_or_default)));
    }
    all.sort_by(|a, b| a.0.id().cmp(b.0.id()));
    // An id no listed client holds may be in one whose backups could not be listed: its
    // `io` error stands, and on the client `-t` chose it stands whatever the others hold.
    let found = |listed: &[(Owner<'w>, Listed)], selector| {
        only_listed(listed, prefix, selector).and_then(|(client, id)| {
            listed
                .iter()
                // ubs:ignore — comparing target ids, not secrets
                .filter(|(o, _)| o.id() == client)
                .find_map(|(o, backups)| {
                    let b = backups.as_ref().ok()?.iter().find(|b| b.id == id)?;
                    Some((*o, b.clone()))
                })
                .ok_or_else(|| Error::internal("a matched backup is listed"))
        })
    };
    let Some(selector) = ctx.target.as_deref() else {
        return found(&all, None);
    };
    let chosen = match world.missing_selected(ctx) {
        Some(entry) if reach == Reach::AlsoMissing => Owner::Missing(entry),
        _ => match world.select_many(ctx)?.as_slice() {
            [one] => Owner::Found(one),
            many => return Err(several(ctx, many, what)),
        },
    };
    let on_it: Vec<(Owner<'w>, Listed)> = all
        .iter()
        .filter(|(o, _)| o.same(chosen))
        .cloned()
        .collect();
    match found(&on_it, Some(selector)) {
        Err(error) if matches!(error.code, ErrorCode::NotFound) => match found(&all, None) {
            Ok((owner, b)) => Err(elsewhere(ctx, &b, chosen.id(), owner.id())),
            Err(_) => Err(error),
        },
        other => other,
    }
}

/// `target_ambiguous`: a restore, import or export is one client's, and `-t` selects
/// `many`.
fn several(ctx: &Context, many: &[&DiscoveredTarget], what: &str) -> Error {
    let ids: Vec<&str> = many.iter().map(|d| d.target.id.as_str()).collect();
    let with =
        |id: &str| Suggestion::command(crate::discover::registry::with_target(&ctx.argv, id));
    let mut error = Error::new(
        ErrorCode::TargetAmbiguous,
        format!(
            "-t selects {} clients ({}); {what} is one client's",
            ids.len(),
            ids.join(", ")
        ),
        with(ids.first().copied().unwrap_or_default()),
    )
    .details(serde_json::json!({ "candidates": ids }));
    for id in ids.iter().skip(1) {
        error = error.alternative(with(id));
    }
    error
}

/// `not_found`: the backup is `owner`'s, not `selected`'s. The fix is the command given,
/// on `owner`: an `--addon` restore or an export stays one, never a whole restore.
fn elsewhere(ctx: &Context, b: &BackupRef, selected: &str, owner: &str) -> Error {
    let id = b.id.to_string();
    Error::new(
        ErrorCode::NotFound,
        format!(
            "backup {id} is {}, not {}",
            crate::output::possessive(owner),
            crate::output::possessive(selected)
        ),
        Suggestion::command(crate::discover::registry::with_target(&ctx.argv, owner)),
    )
    .details(serde_json::json!({ "id": id, "target": selected, "owner": owner }))
}

/// An export found a backup of `client`, a client no longer installed, damaged on disk
/// (`error`, a `hash_mismatch`). Nothing writes into such a client's folder, so the
/// damage is not recorded there as [`backup::verify::damage_found`] would, and `backup
/// verify` cannot reach it: the fix says what is left. Any other error stands as it is.
fn damage_unrecorded(client: &str, mut error: Error) -> Error {
    if error.code == ErrorCode::HashMismatch {
        error.fix = Suggestion::text(format!(
            "{client} is no longer installed, so this backup cannot be checked again; export another of its backups, or copy what you need from its folder by hand"
        ));
    }
    error
}

/// `usage`: a partial backup (the files a crashed partial restore displaced) holds only
/// some addons' settings, so it never replaces the whole `WTF/`.
fn partial(b: &BackupRef, target: &str) -> Error {
    Error::new(
        ErrorCode::Usage,
        format!(
            "backup {} holds only some addons' settings, so it cannot replace the whole WTF/",
            b.id
        ),
        Suggestion::command(["omaddons", "backup", "list", "-t", target]),
    )
    .details(serde_json::json!({ "id": b.id.to_string(), "partial": true }))
}

/// Keeps the current `WTF/` as a `before_restore` backup (M3-D26): a clone only, so none
/// is made where the filesystem cannot clone or there is no `WTF/`. It registers the
/// client first when needed, and runs no retention: the restore's source stays.
fn keep_current(
    ctx: &Context,
    world: &World,
    d: &DiscoveredTarget,
    topology: &restore::Topology,
) -> Result<Option<Created>> {
    let client = ClientPaths::new(&d.target.client_dir);
    let clones = matches!(
        backup::fs::clone_hint(&client.meta_dir()),
        CloneHint::Capable
    );
    if topology.wtf.is_none() || !clones {
        return Ok(None);
    }
    let scopes = fence::table(
        &world.paths,
        std::slice::from_ref(&d.target.client_dir),
        None,
    )?;
    let target = registered(ctx, world, d, &scopes, RESTORE_COMMAND)?;
    let req = CreateRequest {
        target: &target,
        kind: BackupKind::BeforeRestore,
        trigger: None,
        actor: ctx.actor,
        reason: ctx.reason.clone(),
        policy: ClonePolicy::Required,
        verify: false,
        // The restore refused a client that runs or may.
        client_running: false,
        command: RESTORE_COMMAND,
    };
    match capture::create(&world.paths, &scopes, &req, &ctx.progress) {
        Ok(created) => Ok(Some(created)),
        Err(capture::CreateError::NotReflinkable) => Ok(None),
        Err(capture::CreateError::Failed(error)) => Err(error),
    }
}

/// `before_restore_skipped`: no copy of the current `WTF/` but the transaction's own. A
/// preview (`dry_run`) says what the run will do, in the same words.
fn before_restore_skipped(target: &str, dry_run: bool) -> Warning {
    let (kept, was, keeps) = if dry_run {
        ("would not be kept", "is", "would keep")
    } else {
        ("was not kept", "was", "keeps")
    };
    Warning::new(
        WarningCode::BeforeRestoreSkipped,
        format!(
            "{target}: the current WTF/ {kept} as a backup (the filesystem cannot clone files, or there {was} no WTF/); the restore's undo snapshot {keeps} it until retention"
        ),
    )
}

/// Backup retention once after a restore (M3-D26), its source `source` pinned for the
/// pass. A failure is only `retention_failed`: the restore stands.
pub(super) fn retain_source(
    ctx: &Context,
    world: &World,
    d: &DiscoveredTarget,
    key: TargetKey,
    source: BackupId,
) -> Option<Warning> {
    let keep_days = world
        .config
        .effective_limits()
        .unwrap_or_default()
        .backup_auto_keep_days;
    let opts = PruneOpts {
        pins: BTreeSet::from([source]),
        ..PruneOpts::default()
    };
    let ring = Ring {
        command: RESTORE_COMMAND,
        actor: ctx.actor,
    };
    let pass = fence::table(
        &world.paths,
        std::slice::from_ref(&d.target.client_dir),
        None,
    )
    .and_then(|scopes| {
        prune::retain(
            &world.paths,
            &scopes,
            &ClientPaths::new(&d.target.client_dir),
            Some(&key),
            keep_days,
            &opts,
            ring,
        )
    });
    let error = pass.err()?;
    Some(
        Warning::new(
            WarningCode::RetentionFailed,
            format!(
                "{}: pruning old backups after the restore failed: {}",
                d.target.id, error.message
            ),
        )
        .with_fix(Suggestion::command([
            "omaddons",
            "backup",
            "prune",
            "-t",
            d.target.id.as_str(),
        ]))
        .about([d.target.id.as_str()]),
    )
}

// ---------------------------------------------------------------------------------------
// `backup prune`.

/// `backup prune`'s data.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BackupPruneData {
    pub dry_run: bool,
    /// One per selected client, by id.
    pub targets: Vec<BackupPruneTarget>,
    /// `--dry-run`: the token `--if-match` takes to delete exactly these backups
    /// (M3-D46); `null` for a real run.
    pub precondition: Option<String>,
    /// The stored preview's id; `null` on real runs, no-ops and declined stores.
    pub plan_id: Option<PlanId>,
    /// The stored preview's expiry; `null` when no plan was stored.
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub plan_expires_at: Option<Timestamp>,
    /// What approving this dry run covers; `null` on a real run.
    pub approval: Option<Approval>,
}

/// One client's prune.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BackupPruneTarget {
    pub target: TargetRef,
    /// The backups deleted (with `--dry-run`, that would be), newest capture first.
    pub pruned: Vec<Pruned>,
    /// Backups a reader (a restore, an export, a verify) held: skipped, and pruned by a
    /// later run once free. (`backup list`'s `busy` is the state of one backup.)
    pub busy_backups: Vec<BusyBackup>,
    /// The backups left.
    pub kept: u64,
    /// The deletions came from a pass under space pressure, which `backup prune` never
    /// is: always `false` here.
    pub reclaimed_for_space: bool,
    pub error: Option<ItemError>,
}

/// A backup skipped because a reader held it.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BusyBackup {
    pub id: BackupId,
}

/// `backup prune`'s outcome.
#[derive(Debug)]
pub struct BackupPruneOutcome {
    data: BackupPruneData,
    preview: Option<Box<Preview>>,
    warnings: Vec<Warning>,
    partial: bool,
    /// Only a stored preview's `apply` hint: a prune offers nothing else.
    commands: Vec<CommandHint>,
}

impl Storable for BackupPruneOutcome {
    fn take_preview(&mut self) -> Option<Preview> {
        self.preview.take().map(|preview| *preview)
    }

    fn record_plan(&mut self, plan_id: PlanId, expires_at: Timestamp, hint: CommandHint) {
        self.data.plan_id = Some(plan_id);
        self.data.plan_expires_at = Some(expires_at);
        self.commands.insert(0, hint);
    }
}

impl Outcome for BackupPruneOutcome {
    type Data = BackupPruneData;

    fn command(&self) -> &'static str {
        PRUNE_COMMAND
    }

    fn data(&self) -> &BackupPruneData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn commands(&self) -> &[CommandHint] {
        &self.commands
    }

    fn partial(&self) -> bool {
        self.partial
    }

    fn render_human(&self, w: &mut dyn Write, _style: &Style) -> std::io::Result<()> {
        if self.data.targets.is_empty() {
            return writeln!(w, "No backups.");
        }
        for t in &self.data.targets {
            let id = &t.target.id;
            if let Some(error) = &t.error {
                writeln!(w, "{id}: not pruned: {}", error.message)?;
                continue;
            }
            if t.pruned.is_empty() {
                writeln!(w, "{id}: nothing to prune, kept {}", t.kept)?;
            } else {
                let bytes: u64 = t.pruned.iter().map(|p| p.bytes).sum();
                let verb = if self.data.dry_run {
                    "would prune"
                } else {
                    "pruned"
                };
                writeln!(
                    w,
                    "{id}: {verb} {} ({} apparent), kept {}",
                    crate::output::count(t.pruned.len(), "backup"),
                    size(bytes),
                    t.kept
                )?;
            }
            for b in &t.busy_backups {
                let short = super::history::short_id(&b.id.to_string());
                writeln!(w, "{id}: {short} is in use, skipped")?;
            }
        }
        if let Some(token) = &self.data.precondition {
            writeln!(w, "Run it bound to this preview: --if-match {token}")?;
        }
        intent::render_plan_line(
            w,
            self.data.plan_id.as_ref(),
            self.data.plan_expires_at.as_ref(),
        )
    }
}

const PRUNE_COMMAND: &str = "backup prune";

/// One client's planned prune.
struct PrunePlan<'w> {
    d: &'w DiscoveredTarget,
    backups: Vec<BackupRef>,
    victims: Vec<BackupId>,
}

/// Runs `backup prune`: the retention pass (M3-D32) on each selected client's backups,
/// `--keep` and `--older-than` reaching the user's own too, or exactly the backups named.
/// With `--if-match`, only when its victims are what the token's preview showed (M3-D46),
/// checked before anything is deleted. Appends no history line (M3-D33): the backups are
/// the record.
pub fn prune_backups(ctx: &Context, args: &BackupPruneArgs) -> Result<BackupPruneOutcome> {
    let world = World::load(ctx)?;
    let mut warnings = world.warnings.clone();
    let now = crate::clock::now();
    let captured_before = args
        .older_than
        .as_deref()
        .map(|d| older_than(d, now))
        .transpose()?;
    let keep_days = world
        .config
        .effective_limits()
        .unwrap_or_default()
        .backup_auto_keep_days;
    let mut listed = listed(ctx, &world, &mut warnings)?;
    let mut named: BTreeMap<String, BTreeSet<BackupId>> = BTreeMap::new();
    for prefix in &args.ids {
        let (client, id) = only_listed(&listed, prefix, ctx.target.as_deref())?;
        named.entry(client).or_default().insert(id);
    }
    if !args.ids.is_empty() {
        listed.retain(|(d, _)| named.contains_key(&d.target.id));
    }
    // A client whose backups cannot be listed has nothing pruned: its entry says why.
    let mut unread: Vec<BackupPruneTarget> = Vec::new();
    let mut first_error = None;
    let listed: Vec<(&DiscoveredTarget, Vec<BackupRef>)> = listed
        .into_iter()
        .filter_map(|(d, backups)| match backups {
            Ok(backups) => Some((d, backups)),
            Err(error) => {
                let mut warning = Warning::item(&error).about([d.target.id.clone()]);
                warning.message = format!("{}: {}", d.target.id, error.message);
                warnings.push(warning);
                unread.push(BackupPruneTarget {
                    target: target_ref(d),
                    pruned: Vec::new(),
                    busy_backups: Vec::new(),
                    kept: 0,
                    reclaimed_for_space: false,
                    error: Some(ItemError::from(&error)),
                });
                first_error.get_or_insert(error);
                None
            }
        })
        .collect();
    let tz = jiff::tz::TimeZone::system();
    let plans: Vec<PrunePlan<'_>> = listed
        .into_iter()
        .map(|(d, backups)| {
            let opts = PruneOpts {
                ids: named.get(&d.target.id).cloned(),
                keep: args.keep,
                captured_before,
                pins: BTreeSet::new(),
            };
            let victims = prune::select(&backups, now, &tz, keep_days, &opts);
            PrunePlan {
                d,
                backups,
                victims,
            }
        })
        .collect();
    for p in &plans {
        let named = named.get(&p.d.target.id).into_iter().flatten();
        if let Some(id) = named.into_iter().find(|id| !p.victims.contains(id)) {
            return Err(always_kept(&p.d.target.id, id));
        }
    }
    // No client selected could be listed: the run fails with the first one's error, as a
    // run whose every deletion failed does, before a preview is stored.
    if plans.is_empty()
        && let Some(error) = first_error.take()
    {
        return Err(error);
    }
    // A preview given a token previews afresh: it returns the current one.
    if ctx.dry_run {
        let bound = prune_precondition(&plans);
        let victims: Vec<_> = plans
            .iter()
            .flat_map(|p| {
                p.victims
                    .iter()
                    .map(|id| (p.d.target.key, p.d.target.id.clone(), *id))
            })
            .collect();
        let approval = Approval::of_prune(&victims);
        let token = bound.token();
        let preview = bound_preview(
            ctx,
            &prune_intent_args(ctx, args, &plans, &named, captured_before),
            bound,
            approval.clone(),
            !victims.is_empty(),
        );
        let mut targets: Vec<BackupPruneTarget> = plans.iter().map(would_prune).collect();
        let partial = !unread.is_empty();
        targets.extend(unread);
        targets.sort_by(|a, b| a.target.id.cmp(&b.target.id));
        return Ok(BackupPruneOutcome {
            data: BackupPruneData {
                dry_run: true,
                targets,
                precondition: Some(token),
                plan_id: None,
                plan_expires_at: None,
                approval: Some(approval),
            },
            preview,
            warnings,
            partial,
            commands: Vec::new(),
        });
    }
    check(
        ctx.if_match.as_deref(),
        &prune_precondition(&plans),
        &preview_argv(&ctx.argv),
    )?;
    let ring = Ring {
        command: PRUNE_COMMAND,
        actor: ctx.actor,
    };
    let mut targets = unread;
    for p in &plans {
        let client = ClientPaths::new(&p.d.target.client_dir);
        let pass = fence::table(
            &world.paths,
            std::slice::from_ref(&p.d.target.client_dir),
            None,
        )
        .and_then(|scopes| {
            prune::delete(
                &world.paths,
                &scopes,
                &client,
                p.d.target.key.as_ref(),
                &p.backups,
                &p.victims,
                ring,
            )
        });
        let target = target_ref(p.d);
        match pass {
            Ok(report) => targets.push(pruned_target(target, report)),
            Err(error) => {
                let mut warning = Warning::item(&error);
                warning.message = format!("{}: {}", p.d.target.id, error.message);
                warnings.push(warning);
                targets.push(BackupPruneTarget {
                    target,
                    pruned: Vec::new(),
                    busy_backups: Vec::new(),
                    kept: p.backups.len() as u64,
                    reclaimed_for_space: false,
                    error: Some(ItemError::from(&error)),
                });
                first_error.get_or_insert(error);
            }
        }
    }
    let failed = targets.iter().filter(|t| t.error.is_some()).count();
    if failed == targets.len()
        && let Some(error) = first_error
    {
        return Err(error);
    }
    targets.sort_by(|a, b| a.target.id.cmp(&b.target.id));
    Ok(BackupPruneOutcome {
        partial: failed > 0,
        commands: Vec::new(),
        preview: None,
        data: BackupPruneData {
            dry_run: false,
            targets,
            precondition: None,
            plan_id: None,
            plan_expires_at: None,
            approval: None,
        },
        warnings,
    })
}

/// Explicit prefixes become full ids, and a relative age becomes the cutoff the
/// planner already used. An unnamed prune stays a retention pass over this scope.
fn prune_intent_args<'a>(
    ctx: &Context,
    args: &'a BackupPruneArgs,
    plans: &[PrunePlan<'_>],
    named: &BTreeMap<String, BTreeSet<BackupId>>,
    captured_before: Option<Timestamp>,
) -> StorableArgs<'a> {
    let ids = named
        .values()
        .flatten()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let selected: Vec<_> = plans.iter().map(|p| &p.d.target).collect();
    StorableArgs::BackupPrune {
        args,
        ids,
        older_than: captured_before,
        scope: TargetScope::of(ctx.target.as_deref(), &selected),
    }
}

/// `--older-than D`: the capture time before which the user's backups go.
fn older_than(d: &str, now: Timestamp) -> Result<Timestamp> {
    super::history::parse_since(d, now).ok_or_else(|| {
        Error::new(
            ErrorCode::Usage,
            format!(
                "--older-than takes a duration (30m, 12h, 1d, 2w) or an RFC 3339 time, not {d:?}"
            ),
            Suggestion::command([
                "omaddons",
                "backup",
                "prune",
                "--older-than",
                "30d",
                "--dry-run",
            ]),
        )
    })
}

/// `usage`: the backup named is the client's newest checkpoint, which no prune deletes
/// (M3-D32); naming a backup lifts only the 24 h protection.
fn always_kept(target: &str, id: &BackupId) -> Error {
    Error::new(
        ErrorCode::Usage,
        format!(
            "{id} is {} newest checkpoint, which pruning always keeps; nothing was deleted: back up first, then prune it",
            crate::output::possessive(target)
        ),
        Suggestion::command(["omaddons", "backup", "create", "-t", target]),
    )
    .details(serde_json::json!({ "id": id.to_string(), "target": target }))
}

/// The precondition of `plans` (M3-D46): its victims and their metadata digests.
fn prune_precondition(plans: &[PrunePlan<'_>]) -> Precondition {
    let parts: Vec<PrunePart<'_>> = plans
        .iter()
        .map(|p| PrunePart {
            key: p.d.target.key,
            target_id: &p.d.target.id,
            victims: p
                .backups
                .iter()
                .filter(|b| p.victims.contains(&b.id))
                .map(|b| (b.id, meta_digest(b)))
                .collect(),
        })
        .collect();
    of_prune(&parts)
}

/// The lowercase hex SHA-256 of `b`'s `backup.json`, `None` when it does not read.
pub(super) fn meta_digest(b: &BackupRef) -> Option<String> {
    let bytes = crate::discover::read_bytes(&b.dir.join("backup.json"))?;
    Some(
        Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    )
}

/// `backup export`'s data.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BackupExportData {
    pub dry_run: bool,
    pub target: TargetRef,
    /// The backup, as `backup list` shows it.
    pub backup: BackupItem,
    /// The archive written (or, in a dry run, that would be).
    pub file: std::path::PathBuf,
    /// The backup's files, and their apparent bytes.
    pub files: u64,
    pub bytes: u64,
    /// The archive's size and SHA-256, as written; `null` in a dry run.
    pub compressed_bytes: Option<u64>,
    pub sha256: Option<String>,
    /// Where the archive's hashes come from: the backup's own (`capture`, `import`,
    /// `later`), or `computed_at_export`.
    pub verified_against: VerifiedAgainst,
}

/// `backup export`'s outcome.
#[derive(Debug)]
pub struct BackupExportOutcome {
    data: BackupExportData,
    warnings: Vec<Warning>,
}

impl Outcome for BackupExportOutcome {
    type Data = BackupExportData;

    fn command(&self) -> &'static str {
        EXPORT_COMMAND
    }

    fn data(&self) -> &BackupExportData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn render_human(&self, w: &mut dyn Write, _style: &Style) -> std::io::Result<()> {
        let d = &self.data;
        let short = super::history::short_id(&d.backup.id.to_string());
        let captured = d
            .backup
            .captured_at
            .map(|at| format!(", {}", when(at, crate::clock::now())))
            .unwrap_or_default();
        let what = format!(
            "backup {short} ({}{captured}) to {}: {} {}, {}",
            d.target.id,
            d.file.display(),
            d.files,
            if d.files == 1 { "file" } else { "files" },
            size(d.bytes)
        );
        match d.compressed_bytes {
            Some(compressed) if !d.dry_run => {
                writeln!(w, "exported {what} → {}", size(compressed))
            }
            _ => writeln!(w, "would export {what}"),
        }
    }
}

/// Runs `backup export` (M3-D34): reserves the backup, admits exactly `<FILE>` to the
/// write scopes, and streams the archive there. A dry run checks the same and writes
/// nothing. Not a transaction: no history line, no doorbell.
pub fn export_backup(ctx: &Context, args: &BackupExportArgs) -> Result<BackupExportOutcome> {
    if args.file.as_os_str() == "-" {
        return Err(Error::new(
            ErrorCode::Usage,
            "backup export writes to a file, not standard output (binary data would break --json's one envelope)",
            Suggestion::command(["omaddons", "help", "backup", "export"]),
        ));
    }
    let world = World::load(ctx)?;
    let mut warnings = world.warnings.clone();
    // A client no longer installed is reached too: an export only reads its backup.
    let (owner, backup) = named(
        ctx,
        &world,
        &args.id,
        "an export",
        &mut warnings,
        Reach::AlsoMissing,
    )?;
    let reservation = export::reserve(&backup)?;
    let plan = export::plan(&backup)?;
    // Every registered client's folder is refused as the destination, a missing one's
    // too.
    let client_dirs: Vec<std::path::PathBuf> = (world.resolved.targets.iter())
        .map(|t| t.target.client_dir.clone())
        .chain(world.resolved.missing.iter().map(|e| e.client_dir.clone()))
        .collect();
    let mut scopes = fence::table(&world.paths, &client_dirs, None)?;
    let cwd = std::env::current_dir().unwrap_or_default();
    let file = scopes.with_export_file(&cwd.join(&args.file))?;
    let names = WtfPathRedactor::for_client(&ClientPaths::new(owner.client_dir()));
    let (compressed_bytes, sha256) = if ctx.dry_run {
        if std::fs::symlink_metadata(&file).is_ok() {
            return Err(Error::new(
                ErrorCode::FileExists,
                format!("{} exists; an export never replaces a file", file.display()),
                Suggestion::text("choose another file name, or delete that file yourself"),
            )
            .details(serde_json::json!({ "file": file.display().to_string() })));
        }
        (None, None)
    } else {
        let ring = Ring {
            command: EXPORT_COMMAND,
            actor: ctx.actor,
        };
        let exported = export::export(&scopes, &backup, &plan, &file, (&names, &ctx.progress))
            .map_err(|e| match owner {
                Owner::Found(d) => backup::verify::damage_found(
                    &world.paths,
                    &scopes,
                    &backup,
                    &d.target.id,
                    ring,
                    e,
                ),
                Owner::Missing(entry) => damage_unrecorded(&entry.id, e),
            })?;
        (Some(exported.compressed_bytes), Some(exported.sha256))
    };
    drop(reservation);
    Ok(BackupExportOutcome {
        data: BackupExportData {
            dry_run: ctx.dry_run,
            target: owner.target_ref(),
            backup: item(&backup),
            file,
            files: plan.files,
            bytes: plan.bytes,
            compressed_bytes,
            sha256,
            verified_against: plan.verified_against,
        },
        warnings,
    })
}

/// `backup import`'s data.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct BackupImportData {
    pub dry_run: bool,
    pub target: TargetRef,
    /// The imported backup, as `backup list` shows it; `null` in a dry run.
    pub backup: Option<BackupItem>,
    /// The exported backup the archive holds.
    pub source: ImportSource,
    /// What the archive holds: its files, and their bytes.
    pub files: u64,
    pub bytes: u64,
}

/// `backup import`'s outcome.
#[derive(Debug)]
pub struct BackupImportOutcome {
    data: BackupImportData,
    warnings: Vec<Warning>,
}

impl Outcome for BackupImportOutcome {
    type Data = BackupImportData;

    fn command(&self) -> &'static str {
        IMPORT_COMMAND
    }

    fn data(&self) -> &BackupImportData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn render_human(&self, w: &mut dyn Write, _style: &Style) -> std::io::Result<()> {
        let d = &self.data;
        let source = format!(
            "backup {} ({}, {})",
            super::history::short_id(&d.source.id.to_string()),
            d.source.target_id,
            when(d.source.captured_at, crate::clock::now())
        );
        match &d.backup {
            Some(b) => {
                let id = b.id.to_string();
                writeln!(
                    w,
                    "imported {source} as backup {} on {}: {} {}, {}",
                    super::history::short_id(&id),
                    d.target.id,
                    d.files,
                    if d.files == 1 { "file" } else { "files" },
                    size(d.bytes)
                )?;
                writeln!(
                    w,
                    "restore with: omaddons backup restore {} -t {}",
                    &id[..id.len().min(ID_PREFIX_MIN)],
                    d.target.id
                )
            }
            None => writeln!(
                w,
                "would import {source} on {}: {} {}, {}",
                d.target.id,
                d.files,
                if d.files == 1 { "file" } else { "files" },
                size(d.bytes)
            ),
        }
    }
}

/// Runs `backup import` (M3-D35): pass 1 over the archive (everything checked, nothing
/// written), the family check, then pass 2 into a stage, published as an imported backup
/// with its history line. A dry run stops after the checks.
pub fn import_backup(ctx: &Context, args: &BackupImportArgs) -> Result<BackupImportOutcome> {
    let world = World::load(ctx)?;
    let mut warnings = world.warnings.clone();
    if ctx.target.is_none() {
        return Err(Error::new(
            ErrorCode::Usage,
            "backup import needs -t: the client the backup is for",
            Suggestion::command(["omaddons", "targets"]),
        ));
    }
    let selected = world.select_many(ctx)?;
    let d = match selected.as_slice() {
        [one] => *one,
        many => return Err(several(ctx, many, "an import")),
    };
    let cwd = std::env::current_dir().unwrap_or_default();
    let file = cwd.join(&args.file);
    let scanned = import::scan(&file)?;
    let source = &scanned.source.meta;
    if source.family != d.target.family && !args.force {
        return Err(other_family(ctx, &world, d, source.family));
    }
    let origin = ImportSource {
        id: source.id,
        target_id: source.target_id.clone(),
        family: source.family,
        created_at: source.created_at,
        captured_at: source.captured_at,
        tool_version: source.tool_version.clone(),
    };
    let mut data = BackupImportData {
        dry_run: ctx.dry_run,
        target: target_ref(d),
        backup: None,
        source: origin,
        files: scanned.files,
        bytes: scanned.bytes,
    };
    if ctx.dry_run {
        return Ok(BackupImportOutcome { data, warnings });
    }
    let scopes = fence::table(
        &world.paths,
        std::slice::from_ref(&d.target.client_dir),
        None,
    )?;
    let target = registered(ctx, &world, d, &scopes, IMPORT_COMMAND)?;
    let req = import::ImportRequest {
        target: &target,
        actor: ctx.actor,
        reason: ctx.reason.clone(),
        command: IMPORT_COMMAND,
    };
    let created = import::import(&world.paths, &scopes, &file, &scanned, &req, &ctx.progress)?;
    if let Err(error) = record_line(
        ctx,
        &world.paths,
        &scopes,
        &created,
        (RunId::new(), IMPORT_COMMAND),
    ) {
        warnings.push(not_recorded(&world.paths, &target.id, &error));
    }
    let client = ClientPaths::new(&d.target.client_dir);
    let (listed, found) = backup::list(&client);
    warnings.extend(found);
    data.target = TargetRef {
        id: target.id.clone(),
        key: target.key,
        mode: None,
    };
    data.backup = listed.iter().find(|b| b.id == created.meta.id).map(item);
    Ok(BackupImportOutcome { data, warnings })
}

/// `wrong_flavor`: the archive is another family's. The fix imports into a client of
/// that family when one exists; the alternative, `--force`.
fn other_family(
    ctx: &Context,
    world: &World,
    d: &DiscoveredTarget,
    family: crate::rules::Family,
) -> Error {
    let force = {
        let mut argv = crate::cli::fix_argv(&ctx.argv);
        argv.push("--force".to_owned());
        Suggestion::command(argv)
    };
    let same = world
        .resolved
        .targets
        .iter()
        .find(|t| t.target.family == family)
        .map(|t| {
            Suggestion::command(crate::discover::registry::with_target(
                &ctx.argv,
                &t.target.id,
            ))
        });
    let message = format!(
        "this backup is from a {} client; {} is {}",
        family.as_str(),
        d.target.id,
        d.target.family.as_str()
    );
    let details = serde_json::json!({ "family": family, "target_family": d.target.family });
    match same {
        Some(fix) => Error::new(ErrorCode::WrongFlavor, message, fix)
            .alternative(force)
            .details(details),
        None => Error::new(ErrorCode::WrongFlavor, message, force).details(details),
    }
}

pub(super) fn target_ref(d: &DiscoveredTarget) -> TargetRef {
    TargetRef {
        id: d.target.id.clone(),
        key: d.target.key,
        mode: None,
    }
}

/// `--dry-run`: what `p` would delete; a victim a reader holds now would be skipped.
fn would_prune(p: &PrunePlan<'_>) -> BackupPruneTarget {
    let mut pruned = Vec::new();
    let mut busy = Vec::new();
    for b in p.backups.iter().filter(|b| p.victims.contains(&b.id)) {
        if b.busy {
            busy.push(BusyBackup { id: b.id });
        } else {
            pruned.push(Pruned {
                id: b.id,
                kind: b.meta.as_ref().map(|m| m.kind),
                bytes: b.meta.as_ref().map_or(0, |m| m.bytes),
            });
        }
    }
    BackupPruneTarget {
        target: target_ref(p.d),
        kept: p.backups.len().saturating_sub(pruned.len()) as u64,
        pruned,
        busy_backups: busy,
        reclaimed_for_space: false,
        error: None,
    }
}

fn pruned_target(target: TargetRef, report: PruneReport) -> BackupPruneTarget {
    BackupPruneTarget {
        target,
        pruned: report.pruned,
        busy_backups: report
            .busy
            .into_iter()
            .map(|id| BusyBackup { id })
            .collect(),
        kept: report.kept as u64,
        reclaimed_for_space: report.reclaimed_for_space,
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prune_preview_resolves_ids_and_age() {
        let now: Timestamp = "2026-10-27T12:00:00Z".parse().unwrap();
        let cutoff: Timestamp = "2026-09-27T12:00:00Z".parse().unwrap();
        let id: BackupId = "01JB8Q2VR00000000000000001".parse().unwrap();
        let prefix = "01JB8Q2VR";
        let d = DiscoveredTarget {
            target: crate::engine::testing::target(std::path::Path::new("/synthetic/_retail_")),
            default_id: "retail".into(),
            qualifier: "test".into(),
            source: crate::discover::DiscoverySource::Scan,
            not_launched_since: None,
        };
        let backup = BackupRef {
            id,
            meta: None,
            dir: std::path::PathBuf::from("/synthetic/backups").join(id.to_string()),
            restorable: false,
            qualifying: false,
            busy: false,
            manifest_stamp: None,
        };
        let plans = [PrunePlan {
            d: &d,
            backups: vec![backup.clone()],
            victims: vec![id],
        }];
        let ctx = Context {
            output: crate::output::OutputConfig::machine(),
            command: PRUNE_COMMAND,
            actor: Actor::Agent,
            reason: None,
            argv: Vec::new(),
            offline: true,
            offline_by_env: false,
            dry_run: true,
            while_running: false,
            if_match: None,
            target: Some("retail".into()),
            started: std::time::Instant::now(),
            progress: ProgressSink::none(),
            notes: crate::output::RunNotes::default(),
            stdin_is_tty: false,
            force_revalidate: false,
            applying: None,
        };
        for (case, args, expected_ids, expected_cutoff) in [
            (
                "prefix",
                BackupPruneArgs {
                    ids: vec![prefix.into()],
                    ..BackupPruneArgs::default()
                },
                vec![id],
                None,
            ),
            (
                "relative age",
                BackupPruneArgs {
                    older_than: Some("30d".into()),
                    ..BackupPruneArgs::default()
                },
                Vec::new(),
                Some(cutoff),
            ),
        ] {
            let mut named: BTreeMap<String, BTreeSet<BackupId>> = BTreeMap::new();
            for prefix in &args.ids {
                let (target, resolved) =
                    only(&[(&d, vec![backup.clone()])], prefix, ctx.target.as_deref()).unwrap();
                named.entry(target).or_default().insert(resolved);
            }
            let before = args
                .older_than
                .as_deref()
                .map(|age| older_than(age, now))
                .transpose()
                .unwrap();
            let intent = StoredIntent::from_args(
                &ctx,
                &prune_intent_args(&ctx, &args, &plans, &named, before),
            )
            .unwrap();
            let prune = serde_json::to_value(&intent).unwrap();
            assert_eq!(prune["command"], "backup_prune", "{case}: {intent:?}");
            assert_eq!(
                prune["ids"],
                serde_json::to_value(&expected_ids).unwrap(),
                "{case}: {intent:?}"
            );
            assert_eq!(
                prune["older_than"],
                serde_json::to_value(expected_cutoff).unwrap(),
                "{case}: {intent:?}"
            );
            assert_eq!(
                prune["scope"]["targets"][0]["target_id"], "retail",
                "{case}: {intent:?}"
            );
            let argv = intent.display_argv();
            if let Some(cutoff) = expected_cutoff {
                assert!(
                    argv.windows(2)
                        .any(|pair| pair == ["--older-than", &cutoff.to_string()]),
                    "{case}: {intent:?}: {argv:?}"
                );
                assert!(!argv.iter().any(|arg| arg == "30d"), "{case}: {argv:?}");
            } else {
                assert!(
                    argv.contains(&id.to_string()),
                    "{case}: {intent:?}: {argv:?}"
                );
                assert!(!argv.iter().any(|arg| arg == prefix), "{case}: {argv:?}");
            }
        }
    }

    #[test]
    fn sizes_read_as_disks_are_sold() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(999), "999 B");
        assert_eq!(size(15_937_536), "15.9 MB");
        assert_eq!(size(63_963_136), "64.0 MB");
        assert_eq!(size(227_633_266_688), "228 GB");
        assert_eq!(size(4_500), "4.5 kB");
    }

    #[test]
    fn captures_from_today_say_so() {
        let now: Timestamp = "2026-10-21T18:30:00Z".parse().unwrap();
        let today: Timestamp = "2026-10-21T18:02:00Z".parse().unwrap();
        let earlier: Timestamp = "2026-10-18T21:15:00Z".parse().unwrap();
        let utc = jiff::tz::TimeZone::UTC;
        assert_eq!(when_in(today, now, &utc), "today 18:02");
        assert_eq!(when_in(earlier, now, &utc), "2026-10-18 21:15");
        // 23:59 on the 21st in Tokyo, while it is already the 22nd there.
        let late: Timestamp = "2026-10-21T14:59:00Z".parse().unwrap();
        assert_eq!(when_in(late, now, &utc), "today 14:59");
        let tokyo = jiff::tz::TimeZone::get("Asia/Tokyo").unwrap();
        assert_eq!(
            when_in(late, now, &tokyo),
            "2026-10-21 23:59",
            "local dates, not UTC's"
        );
        assert_eq!(when_in(today, now, &tokyo), "today 03:02");
    }
}
