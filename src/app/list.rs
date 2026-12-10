//! `omaddons list [-t T] [--unmanaged] [--protected] [--deep]`: the managed addons of
//! each target and counts of every folder class; on request the unmanaged (plus shared,
//! linked and invalid) and protected folders, and the addons the unmanaged ones make,
//! grouped as `status` groups them. With `-v` (stat-first) or `--deep` (every file
//! re-hashed), each addon's drift; with `-v`, whose settings each client's backups hold
//! and whose it has now. Read-only on addons and records: no lock, no network; with `-v`,
//! it may write the backup settings cache (a derived file), never ringing the doorbell.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Serialize;

use super::backup::FoldersFrom;
use super::drift::DriftSummary;
use super::info::toc_text;
use super::remembered::Remembered;
use super::status::{UnmanagedGroup, unmanaged_groups};
use super::world::World;
use crate::backup::settings::{Held, Owners, sv_file_name};
use crate::backup::{self, AddonsFile};
use crate::cli::Context;
use crate::discover::DiscoveredTarget;
use crate::drift::{DriftMode, DriftState};
use crate::engine::swap::sv_candidates_io;
use crate::error::{Result, Warning};
use crate::inventory::{Depth, FolderClass, FolderEntry, Inventory, OwnedOn, inventory_shared};
use crate::model::{
    AddonReason, AddonRecord, AddonState, Channel, FolderName, LeftOutFolder, Ref, SkippedRelease,
    TargetKey, VersionConfidence,
};
use crate::output::{Outcome, Style, table, trace};
use crate::resolve::catalog::FolderRefs;
use crate::resolve::updates::{AutoClock, AutoRelease, StatusKind, UpdateStatus};
use crate::rules::{ClientVersion, Family, RulesTable};
use crate::sources::SourceId;
use crate::state::paths::ClientPaths;
use crate::state::records::{TargetRecord, load_record};
use crate::toc::Verdict;

/// `list`'s own flags.
#[derive(Debug, Clone, Copy, Default, clap::Args)]
pub struct ListArgs {
    /// Also list unmanaged, shared, linked and invalid folders, with their TOC
    #[arg(long)]
    pub unmanaged: bool,
    /// Also list protected (Blizzard_*) folders
    #[arg(long)]
    pub protected: bool,
    /// Check each managed addon's files by content, not size and time
    ///
    /// Shows each addon's drift: its files changed on disk.
    #[arg(long)]
    pub deep: bool,
}

/// `list`'s data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ListData {
    /// Sorted by id.
    pub targets: Vec<ListTarget>,
}

/// One target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ListTarget {
    pub id: String,
    /// `null` until the target is registered.
    pub key: Option<TargetKey>,
    pub version: ClientVersion,
    pub family: Family,
    /// The target's label (`targets.<id>.label`, else discovery's); omitted when none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// `-v` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_dir: Option<PathBuf>,
    /// `Interface/AddOns` does not exist yet.
    pub addons_dir_missing: bool,
    /// `Interface/AddOns` is there and cannot be read (a warning about this client
    /// carries the `io` error and its fix): `addons` is what its record holds, with no
    /// folder called missing and no drift checked; `counts` counts nothing, and
    /// `unmanaged` and `protected` list nothing.
    pub addons_unreadable: bool,
    /// Sorted by name, ignoring case.
    pub addons: Vec<ListAddon>,
    pub counts: ListCounts,
    /// With `--unmanaged`: unmanaged, shared, linked and invalid folders by key; else
    /// `null`.
    pub unmanaged: Option<Vec<FolderInfo>>,
    /// With `--unmanaged`: the addons its `unmanaged` folders make, grouped offline as
    /// `status` counts `adoptable_addons`, sorted by name ignoring case; a managed
    /// addon's leftover folders make none. Else `null`.
    pub unmanaged_addons: Option<Vec<UnmanagedAddon>>,
    /// With `--protected`; else `null`.
    pub protected: Option<Vec<ProtectedFolder>>,
    /// With `-v`: how many restorable backups the client has; `null` when its backups
    /// folder cannot be listed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restorable_backups: Option<Option<u64>>,
    /// With `-v`: the folders whose SavedVariables at least one restorable backup holds,
    /// each one `backup restore --addon folder:<F>` puts back from it, sorted ignoring
    /// case; `null` when its backups folder cannot be listed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backed_up_folders: Option<Option<Vec<FolderName>>>,
}

/// One managed addon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ListAddon {
    pub name: String,
    pub version: String,
    pub version_confidence: VersionConfidence,
    #[serde(rename = "ref")]
    pub source_ref: String,
    pub channel: Channel,
    pub pinned: bool,
    pub state: AddonState,
    /// `explicit` when a user asked for it, `dependency` when only the resolver did.
    pub reason: AddonReason,
    /// The addons that require it, sorted.
    pub required_by: Vec<String>,
    /// A dependency nothing requires any more.
    pub orphan: bool,
    /// Installed under `--any-flavor` on this client.
    pub any_flavor: bool,
    /// When the installed release was installed (or the addon adopted): the bar
    /// widget's "recently updated" order.
    #[schemars(schema_with = "crate::contract::schema::timestamp")]
    pub installed_at: jiff::Timestamp,
    /// The newest release the release memo knows, as `outdated` judges it (no request).
    pub latest: Latest,
    /// A count; with `-v` the folder names.
    pub folders: Folders,
    /// Record folders that are not on disk.
    pub missing_folders: Vec<String>,
    /// `-v` or `--deep`: whether its files changed on disk, with paths under `-v`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drift: Option<DriftSummary>,
    /// `-v`: each folder's TOC.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_tocs: Option<Vec<FolderInfo>>,
    /// `-v`: the release's folders this client does not load, left out of the install,
    /// with why (as `folders.skipped` showed them).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_out: Option<Vec<LeftOutFolder>>,
    /// `-v`: the releases `update` passes over on this client (its skip marks), as the
    /// record keeps them, oldest first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped_releases: Option<Vec<SkippedRelease>>,
    /// With `-v`: a restorable backup of its client holds its settings, as `backup
    /// restore --addon` finds them (that backup's `settings` in `backup list -v` names
    /// it); `null` when the client's backups folder cannot be listed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings_backed_up: Option<Option<bool>>,
    /// With `-v`: the client has its settings now, a SavedVariables file of one of its
    /// folders, account-wide or per character, as a restore of it would see them; `null`
    /// when a folder under the client's `WTF/` cannot be listed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings_saved: Option<Option<bool>>,
}

/// What the release memo says is newest for an addon, and which release that is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Latest {
    /// The newest release's version, when the status names one.
    pub version: Option<String>,
    pub status: StatusKind,
    /// The source the status was judged from (the record's ref's), when it names a
    /// release.
    pub source: Option<SourceId>,
    /// That release's id, when the status names one.
    pub release_id: Option<String>,
    /// That release's source revision, when its source numbers revisions (WowAce: the
    /// tag's revision, which a re-tag moves); `null` otherwise. With `release_id`, it
    /// names the release exactly (`skip --release <id> --revision <n>`).
    pub revision: Option<u32>,
    /// The file of that release the status was judged on (the one `update` tries
    /// first), when it names one.
    pub asset: Option<String>,
    /// When that release was published, when its source says (GitHub's keyless path
    /// does not: its `release.json` carries no date); `null` otherwise. What the bar
    /// widget's "2 days old" is read from (1n2p.21).
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub published_at: Option<jiff::Timestamp>,
    /// When this machine first saw that release, the clock of an automatic update's wait
    /// (design 7.6.1); `null` when the release memo has no sight of it.
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub first_seen_at: Option<jiff::Timestamp>,
    /// When `update --auto` would take this update, as `outdated` says (design 7.6.5);
    /// `null` when it would take it now, or the status is no update.
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub auto_eligible_at: Option<jiff::Timestamp>,
    /// The release `update --auto` would take now instead, as `outdated` says (RG-82).
    /// Omitted when it would take none in this one's place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_release: Option<AutoRelease>,
}

/// `list`'s update entry for an addon of `r#ref` whose status is `status` (`None`: no
/// status row, so `unchecked`): the release identity is the one the status names, as
/// `update`'s approval reports it, or `null` throughout when it names none; the wait of
/// an automatic update judged by `clock`.
pub(super) fn latest_of(status: Option<&UpdateStatus>, r#ref: &Ref, clock: &AutoClock) -> Latest {
    let release = status.and_then(UpdateStatus::latest);
    Latest {
        auto_eligible_at: status.and_then(|s| clock.eligible_at(s)),
        auto_release: status
            .and_then(|s| clock.takes_instead(s))
            .map(AutoRelease::from),
        version: release.map(|l| l.version.clone()),
        status: status.map_or(StatusKind::Unchecked, UpdateStatus::kind),
        source: release.map(|_| SourceId::of(r#ref)),
        release_id: release.map(|l| l.release_id.clone()),
        revision: release.and_then(|l| l.revision),
        asset: release.and_then(|l| l.asset.clone()),
        published_at: release.and_then(|l| l.published_at),
        first_seen_at: release.and_then(|l| l.first_seen_at),
    }
}

/// A folder count, or the names with `-v`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Folders {
    Count(usize),
    Names(Vec<String>),
}

/// Folders per class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ListCounts {
    pub managed: u32,
    pub unmanaged: u32,
    /// Managed by another client sharing this AddOns directory.
    pub shared: u32,
    pub protected: u32,
    pub linked: u32,
    pub invalid: u32,
    /// The `unmanaged` folders the player leaves alone (`omaddons ignore`, omad-take-
    /// over-follow-ups-hh9z7.2): every folder of an addon one of whose folders the
    /// client's `ignore` list names. Counted in `unmanaged` too.
    pub ignored: u32,
}

/// An addon a take-over would make of unmanaged folders, as far as is known offline
/// (omad-take-over-follow-ups-hh9z7.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct UnmanagedAddon {
    /// The catalog's name for it, else its primary folder's TOC title without colour
    /// codes, else that folder's name.
    pub name: String,
    /// Its folders, the primary one first: `adopt` and `ignore` take any of them.
    pub folders: Vec<String>,
    /// What `adopt --apply` would adopt it as; `null` when nothing identifies it offline.
    #[serde(rename = "ref")]
    pub r#ref: Option<Ref>,
    /// Whether `adopt --apply` would adopt it, as far as is known offline: those that are
    /// and are not `ignored` are the client's `adoptable_addons` in `status`.
    pub identified: bool,
    /// The player leaves it alone (`omaddons ignore`), so a take-over never offers it.
    pub ignored: bool,
}

impl UnmanagedAddon {
    fn of(
        group: &UnmanagedGroup,
        inv: &Inventory,
        catalog: &FolderRefs,
        ignored: &BTreeSet<String>,
    ) -> Self {
        let named = group.r#ref.as_ref().and_then(|r| catalog.name_of(r));
        let folders = group.primary_first(named.as_deref());
        let primary = folders.first().cloned().unwrap_or_default();
        let title = || {
            let toc = inv.folders.iter().find(|e| e.name == primary)?.toc.as_ref();
            toc_text(toc?.title.as_deref())
        };
        Self {
            name: named.or_else(title).unwrap_or(primary),
            folders,
            r#ref: group.r#ref.clone(),
            identified: group.r#ref.is_some(),
            ignored: group.left_alone(ignored),
        }
    }
}

/// A folder and what its TOC says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FolderInfo {
    pub folder: String,
    pub class: FolderClass,
    pub title: Option<String>,
    pub version: Option<String>,
    /// The TOC's Interface for this client: the highest in the family's range, else the
    /// first listed.
    pub interface: Option<u32>,
    pub verdict: Option<VerdictKind>,
    pub case_duplicate: bool,
    /// A `shared` folder's owners on the clients sharing this AddOns directory.
    /// Omitted when no other client's record claims the folder.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub owned_on: Vec<OwnedOn>,
    /// Under `--unmanaged`: the player leaves this folder's addon alone, so a take-over
    /// never offers it (`ListCounts::ignored`). Omitted elsewhere (`-v`'s TOCs of
    /// managed folders).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ignored: Option<bool>,
}

/// The TOC-load verdict, flattened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VerdictKind {
    Compatible,
    OutOfDate,
    WrongFlavor,
    NoToc,
}

/// A protected folder: its name only (a client pack can hold dozens).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ProtectedFolder {
    pub folder: String,
}

/// `list`'s outcome.
#[derive(Debug)]
pub struct ListOutcome {
    data: ListData,
    warnings: Vec<Warning>,
}

impl Outcome for ListOutcome {
    type Data = ListData;

    fn command(&self) -> &'static str {
        "list"
    }

    fn data(&self) -> &ListData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// A client whose addons could not be read is a failed item of a run that answered.
    fn partial(&self) -> bool {
        self.data.targets.iter().any(|t| t.addons_unreadable)
    }

    fn render_human(&self, w: &mut dyn Write, style: &Style) -> std::io::Result<()> {
        if self.data.targets.is_empty() {
            return writeln!(
                w,
                "No WoW client found. Add one with: omaddons targets add <path>"
            );
        }
        for t in &self.data.targets {
            render_target(w, style, t)?;
        }
        Ok(())
    }
}

/// Runs `list`.
pub fn run(ctx: &Context, args: ListArgs) -> Result<ListOutcome> {
    let world = World::load(ctx)?;
    let verbose = ctx.output.style.detail();
    let depth = if args.unmanaged || verbose {
        Depth::Full
    } else {
        Depth::Classes
    };
    let mut warnings = world.warnings.clone();
    let remembered = Remembered::load(&world);
    let clock = AutoClock {
        now: jiff::Timestamp::now(),
        min_age: world.config.update_min_age(),
    };
    let mut targets = Vec::new();
    // `-v` alone reads and writes the backup settings cache, as `backup list -v` does.
    let mut held = verbose.then(|| Held::load(&world.paths));
    // The catalog's folder index, once a client's unmanaged folders are grouped.
    let mut folder_refs: Option<FolderRefs> = None;
    for d in world.select_many(ctx)? {
        let record = match d.target.key {
            Some(key) => {
                let loaded = load_record(&world.paths, &key)?;
                let warning = loaded.warning(&world.paths.target_record(&key));
                ctx.notes.warn_all(warning.as_slice());
                warnings.extend(warning);
                Some(loaded.value)
            }
            None => None,
        };
        let shared = world.sibling_records(&d.target)?;
        // An `Interface/AddOns` that is there and cannot be read is this client's failure,
        // never the run's (as `status` reports it): the other clients are listed as they
        // are, and this one by its record alone.
        let read = inventory_shared(&d.target, record.as_ref(), &shared, &world.table, depth);
        let unreadable = read.is_err();
        let inv = read.unwrap_or_else(|err| {
            warnings.push(Warning::item(&err).about([d.target.id.clone()]));
            Inventory::unread()
        });
        let rows = record
            .as_ref()
            .map(|r| remembered.statuses(&d.target, r, &world.table))
            .unwrap_or_default();
        let latest = |a: &AddonRecord| {
            let status = rows
                .iter()
                .find(|r| r.addon.eq_ignore_ascii_case(&a.name))
                .map(|r| &r.status);
            latest_of(status, &a.r#ref, &clock)
        };
        // The unmanaged folders in the addons they make, as `status` groups them, and the
        // folders of those left alone; nothing read while neither is asked for.
        let ignored = world.config.ignored(&d.target.id, d.target.key.as_ref());
        let mut alone = BTreeSet::new();
        let mut unmanaged_addons = args.unmanaged.then(Vec::new);
        if inv.counts.unmanaged > 0 && (args.unmanaged || !ignored.is_empty()) {
            let refs = folder_refs.get_or_insert_with(|| FolderRefs::load(&world.paths).0);
            for group in unmanaged_groups(&inv, &d.target, record.as_ref(), refs) {
                if let Some(addons) = unmanaged_addons.as_mut()
                    && !group.leftover
                {
                    addons.push(UnmanagedAddon::of(&group, &inv, refs, &ignored));
                }
                if group.left_alone(&ignored) {
                    alone.extend(group.folders.into_keys());
                }
            }
        }
        if let Some(addons) = unmanaged_addons.as_mut() {
            addons.sort_by_cached_key(|a| (a.name.to_lowercase(), a.folders.clone()));
        }
        let mut listed = list_target(
            d,
            record
                .as_ref()
                .map(|r| r.addons.values().collect())
                .unwrap_or_default(),
            &latest,
            &inv,
            &alone,
            args,
            verbose,
            &world.table,
        );
        listed.unmanaged_addons = unmanaged_addons;
        if unreadable {
            // No folder was looked for, so none is known to be missing.
            listed.addons_unreadable = true;
            for a in &mut listed.addons {
                a.missing_folders.clear();
            }
        }
        // Drift only on request: a plain `list` stays as cheap as the inventory. None in
        // a directory that cannot be read, where every file would read as gone.
        if let (true, false, Some(record)) = (verbose || args.deep, unreadable, &record) {
            let mode = if args.deep {
                DriftMode::Deep
            } else {
                DriftMode::Stat
            };
            let report = super::drift::report(&world.paths, &d.target, record, mode);
            for a in &mut listed.addons {
                a.drift = report
                    .addons
                    .iter()
                    .find(|r| r.addon.eq_ignore_ascii_case(&a.name))
                    .map(|r| DriftSummary::of(r, verbose));
            }
        }
        if let Some(held) = held.as_mut() {
            let facts = read_settings(d, record.as_ref(), held);
            for a in &mut listed.addons {
                let (backed_up, saved) = facts.addon(&a.name);
                a.settings_backed_up = Some(backed_up);
                a.settings_saved = Some(saved);
            }
            listed.restorable_backups = Some(facts.restorable_backups);
            listed.backed_up_folders = Some(facts.backed_up_folders);
        }
        targets.push(listed);
    }
    if let Some(held) = held {
        held.write(&world.paths);
    }
    Ok(ListOutcome {
        data: ListData { targets },
        warnings,
    })
}

/// Assembles one target from its record's addons and its inventory; `alone` holds the
/// keys of the unmanaged folders the player leaves alone.
#[allow(clippy::too_many_arguments)]
fn list_target(
    d: &DiscoveredTarget,
    addons: Vec<&AddonRecord>,
    latest: &dyn Fn(&AddonRecord) -> Latest,
    inv: &Inventory,
    alone: &BTreeSet<String>,
    args: ListArgs,
    verbose: bool,
    table: &RulesTable,
) -> ListTarget {
    let t = &d.target;
    let info = |e: &FolderEntry| folder_info(e, t.family, table);
    let mut listed: Vec<ListAddon> = addons
        .into_iter()
        .map(|a| {
            let keys: Vec<&str> = a.folders.iter().map(|f| f.key()).collect();
            let on_disk = |key: &str| inv.folders.iter().find(|e| e.key == key);
            ListAddon {
                name: a.name.clone(),
                version: a.version.clone(),
                version_confidence: a.version_confidence,
                source_ref: a.r#ref.to_string(),
                channel: a.channel,
                pinned: a.pinned,
                state: a.state,
                reason: a.reason,
                required_by: a.required_by.clone(),
                orphan: a.is_orphan(),
                any_flavor: a.any_flavor,
                installed_at: a.installed_at,
                latest: latest(a),
                folders: if verbose {
                    Folders::Names(a.folders.iter().map(|f| f.as_str().to_owned()).collect())
                } else {
                    Folders::Count(a.folders.len())
                },
                missing_folders: a
                    .folders
                    .iter()
                    .filter(|f| on_disk(f.key()).is_none())
                    .map(|f| f.as_str().to_owned())
                    .collect(),
                drift: None,
                folder_tocs: verbose
                    .then(|| keys.iter().filter_map(|k| on_disk(k)).map(info).collect()),
                left_out: verbose.then(|| a.left_out.clone()),
                skipped_releases: verbose.then(|| a.skipped_releases.clone()),
                settings_backed_up: None,
                settings_saved: None,
            }
        })
        .collect();
    listed.sort_by_key(|a| a.name.to_ascii_lowercase());
    let of = |classes| of_class(inv, classes);
    ListTarget {
        id: t.id.clone(),
        key: t.key,
        version: t.version,
        family: t.family,
        label: t.label.clone(),
        client_dir: verbose.then(|| t.client_dir.clone()),
        addons_dir_missing: inv.addons_dir_missing,
        addons_unreadable: false,
        addons: listed,
        counts: ListCounts {
            managed: inv.counts.managed,
            unmanaged: inv.counts.unmanaged,
            shared: inv.counts.shared,
            protected: inv.counts.protected,
            linked: inv.counts.linked,
            invalid: inv.counts.invalid,
            ignored: u32::try_from(alone.len()).unwrap_or(u32::MAX),
        },
        unmanaged: args.unmanaged.then(|| {
            of(&[
                FolderClass::Unmanaged,
                FolderClass::Shared,
                FolderClass::Linked,
                FolderClass::Invalid,
            ])
            .map(|e| FolderInfo {
                ignored: Some(alone.contains(&e.key)),
                ..info(e)
            })
            .collect()
        }),
        unmanaged_addons: None,
        protected: args.protected.then(|| {
            of(&[FolderClass::Protected])
                .map(|e| ProtectedFolder {
                    folder: e.name.clone(),
                })
                .collect()
        }),
        restorable_backups: None,
        backed_up_folders: None,
    }
}

/// A backup as `list -v`'s settings facts read it.
#[derive(Debug, Clone, Default)]
struct BackupSettings {
    restorable: bool,
    /// Its `addons.json`, when readable.
    captured: Option<AddonsFile>,
    /// The folders its manifest holds SavedVariables of; `None` when it cannot be read.
    held: Option<BTreeMap<String, FolderName>>,
}

/// What `list -v` says of one client's settings (omad-8c50i.73): whose its backups hold,
/// and whose it has now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct SettingsFacts {
    /// How many restorable backups it has; `None` when its backups folder cannot be
    /// listed, as for the two below.
    restorable_backups: Option<u64>,
    /// The folders whose settings at least one of them holds, sorted ignoring ASCII
    /// case, each spelled as the newest backup holding it spells it.
    backed_up_folders: Option<Vec<FolderName>>,
    /// The names (lowercase) an entry of some restorable backup's `settings` gives to an
    /// addon (`folders_from` `backup` or `installed`).
    backed_up: Option<BTreeSet<String>>,
    /// The record's addons (lowercase names) with a SavedVariables file now; `None` when
    /// a folder under `WTF/` cannot be listed.
    saved: Option<BTreeSet<String>>,
}

impl SettingsFacts {
    /// `backups` is the client's listing, newest first (`None`: its backups folder cannot
    /// be listed); `record`, its record now, against which `backup restore --addon`
    /// resolves a name; `present`, the paths (relative to `WTF/`) of its managed folders'
    /// SavedVariables files that are there now (`None`: a folder on the way cannot be
    /// listed).
    fn of(
        backups: Option<&[BackupSettings]>,
        record: Option<&TargetRecord>,
        present: Option<&[String]>,
    ) -> Self {
        let restorable: Option<Vec<&BackupSettings>> =
            backups.map(|all| all.iter().filter(|b| b.restorable).collect());
        let backed_up_folders = restorable.as_ref().map(|backups| {
            let mut union: BTreeMap<String, FolderName> = BTreeMap::new();
            for held in backups.iter().filter_map(|b| b.held.as_ref()) {
                for (key, folder) in held {
                    union.entry(key.clone()).or_insert_with(|| folder.clone());
                }
            }
            union.into_values().collect()
        });
        // Each backup's `settings` as `backup list -v` gives them: the same builder, so
        // the two cannot disagree.
        let backed_up = restorable.as_ref().map(|backups| {
            backups
                .iter()
                .filter_map(|b| {
                    b.held.as_ref().map(|held| {
                        super::restore_addons::settings_of(b.captured.clone(), held.clone(), record)
                    })
                })
                .flatten()
                .filter(|s| s.folders_from != FoldersFrom::Folder)
                .map(|s| s.addon.to_ascii_lowercase())
                .collect()
        });
        let saved = present.map(|files| {
            let addons: Vec<&AddonRecord> = record
                .map(|r| r.addons.values().collect())
                .unwrap_or_default();
            let owners = Owners::new(addons.iter().map(|a| a.folders.as_slice()));
            files
                .iter()
                .filter_map(|path| sv_file_name(path))
                .filter_map(|name| owners.of(name))
                .filter_map(|(at, _)| addons.get(at))
                .map(|a| a.name.to_ascii_lowercase())
                .collect()
        });
        Self {
            restorable_backups: restorable.map(|r| r.len() as u64),
            backed_up_folders,
            backed_up,
            saved,
        }
    }

    /// The addon `name`'s `settings_backed_up` and `settings_saved`.
    fn addon(&self, name: &str) -> (Option<bool>, Option<bool>) {
        let key = name.to_ascii_lowercase();
        (
            self.backed_up.as_ref().map(|names| names.contains(&key)),
            self.saved.as_ref().map(|names| names.contains(&key)),
        )
    }
}

/// The [`SettingsFacts`] of the client `d`, whose record is `record`: one listing of its
/// backups, as plain `backup list` reads it; each restorable one's held folders through
/// the settings cache `held` (its manifest read only when the cache has no entry that
/// still holds) and its `addons.json`; and one walk of its SavedVariables, the one a
/// change's dry run makes. Never fails: what cannot be listed is unknown.
fn read_settings(
    d: &DiscoveredTarget,
    record: Option<&TargetRecord>,
    held: &mut Held,
) -> SettingsFacts {
    let id = d.target.id.as_str();
    let key = d.target.key;
    let client = ClientPaths::new(&d.target.client_dir);
    let backups: Option<Vec<BackupSettings>> = match backup::listing(&client) {
        Ok(listing) => {
            let found = listing.map(|(found, _)| found).unwrap_or_default();
            if let Some(key) = key {
                held.listed(key, found.iter().map(|b| b.id));
            }
            Some(
                found
                    .iter()
                    .map(|b| BackupSettings {
                        restorable: b.restorable,
                        captured: b.restorable.then(|| b.addons()).flatten(),
                        held: b.restorable.then(|| held.of(key.as_ref(), b)).flatten(),
                    })
                    .collect(),
            )
        }
        Err(unlistable) => {
            trace::emit(|| {
                format!(
                    "list settings: {id}: backups folder not listable ({})",
                    unlistable.kind()
                )
            });
            None
        }
    };
    let folders: Vec<FolderName> = record
        .map(|r| {
            r.addons
                .values()
                .flat_map(|a| a.folders.iter().cloned())
                .collect()
        })
        .unwrap_or_default();
    let present: Option<Vec<String>> = match sv_candidates_io(&client, &folders) {
        Ok(found) => Some(
            found
                .files
                .into_iter()
                .filter(|(_, file)| file.is_some())
                .map(|(path, _)| path)
                .collect(),
        ),
        Err(err) => {
            trace::emit(|| {
                format!(
                    "list settings: {id}: SavedVariables not listable ({})",
                    err.kind()
                )
            });
            None
        }
    };
    let facts = SettingsFacts::of(backups.as_deref(), record, present.as_deref());
    if let (Some(n), Some(folders)) = (facts.restorable_backups, &facts.backed_up_folders) {
        trace::emit(|| {
            format!(
                "list settings: {id}: {n} restorable backups, {} folders backed up",
                folders.len()
            )
        });
    }
    facts
}

/// The inventory's entries of the given classes, in inventory order.
fn of_class<'a>(
    inv: &'a Inventory,
    classes: &'static [FolderClass],
) -> impl Iterator<Item = &'a FolderEntry> {
    inv.folders
        .iter()
        .filter(move |e| classes.contains(&e.class))
}

fn folder_info(e: &FolderEntry, family: Family, table: &RulesTable) -> FolderInfo {
    let range = table.family_range(family);
    let interface = e.toc.as_ref().and_then(|toc| {
        range
            .and_then(|r| {
                toc.interfaces
                    .iter()
                    .copied()
                    .filter(|i| r.contains(*i))
                    .max()
            })
            .or_else(|| toc.interfaces.first().copied())
    });
    FolderInfo {
        folder: e.name.clone(),
        class: e.class,
        title: e.toc.as_ref().and_then(|t| t.title.clone()),
        version: e.toc.as_ref().and_then(|t| t.version.clone()),
        interface,
        verdict: e.verdict.as_ref().map(|v| match v.verdict {
            Verdict::Compatible { out_of_date: false } => VerdictKind::Compatible,
            Verdict::Compatible { out_of_date: true } => VerdictKind::OutOfDate,
            Verdict::WrongFlavor { .. } => VerdictKind::WrongFlavor,
            Verdict::NoToc => VerdictKind::NoToc,
        }),
        case_duplicate: e.case_duplicate,
        owned_on: e.owned_on.clone(),
        ignored: None,
    }
}

/// The wire name of a serializable enum value.
fn wire<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn render_target(w: &mut dyn Write, style: &Style, t: &ListTarget) -> std::io::Result<()> {
    let mut head = vec![t.version.to_string(), wire(&t.family)];
    head.extend(
        t.label
            .clone()
            .filter(|l| *l != format!("{} (battlenet)", t.id)),
    );
    writeln!(w, "{} ({})", style.bold(&t.id), head.join(", "))?;
    if style.detail()
        && let Some(dir) = &t.client_dir
    {
        writeln!(w, "  {}", style.dim(&dir.display().to_string()))?;
    }
    let rows: Vec<Vec<String>> = t
        .addons
        .iter()
        .map(|a| {
            let mut flags = vec![wire(&a.channel)];
            if a.pinned {
                flags.push("pinned".into());
            }
            if a.any_flavor {
                flags.push(style.warn("any-flavor"));
            }
            if a.orphan {
                flags.push(style.warn("orphan"));
            } else if a.reason == AddonReason::Dependency {
                flags.push(if style.detail() && !a.required_by.is_empty() {
                    format!("dependency of {}", a.required_by.join(", "))
                } else {
                    "dep".into()
                });
            }
            if a.state != AddonState::Ok {
                flags.push(style.warn(&wire(&a.state)));
            }
            if !a.missing_folders.is_empty() {
                flags.push(style.warn(&format!("missing {}", a.missing_folders.join(", "))));
            }
            match a.drift.as_ref().map(|d| (d.state, d.files)) {
                Some((DriftState::Modified, n)) => {
                    let files = if n == 1 { "file" } else { "files" };
                    flags.push(style.warn(&format!("{n} {files} changed")));
                }
                Some((DriftState::Unindexed, _)) => flags.push("not indexed".into()),
                _ => {}
            }
            let latest = latest_cell(&a.latest);
            vec![
                format!("  {}", a.name),
                a.version.clone(),
                latest,
                a.source_ref.clone(),
                flags.join("  "),
            ]
        })
        .collect();
    w.write_all(table(&rows).as_bytes())?;
    for a in &t.addons {
        if let Some(left) = a.left_out.as_ref().filter(|l| !l.is_empty()) {
            let left: Vec<String> = left.iter().map(LeftOutFolder::describe).collect();
            writeln!(w, "  {} left out: {}", a.name, left.join(", "))?;
        }
    }
    if let Some(folders) = &t.unmanaged {
        let rows: Vec<Vec<String>> = folders
            .iter()
            .map(|f| {
                let verdict = match f.owned_on.first() {
                    Some(owned) if f.class == FolderClass::Shared => {
                        format!("shared (managed on {})", owned.target)
                    }
                    _ => f
                        .verdict
                        .map(|v| wire(&v))
                        .unwrap_or_else(|| wire(&f.class)),
                };
                let verdict = if f.ignored == Some(true) {
                    format!("{verdict} · ignored")
                } else {
                    verdict
                };
                vec![
                    format!("  {}", f.folder),
                    f.title.clone().unwrap_or_default(),
                    f.version.clone().unwrap_or_default(),
                    verdict,
                ]
            })
            .collect();
        if !rows.is_empty() {
            writeln!(w, "  {}", style.dim("unmanaged:"))?;
            w.write_all(table(&rows).as_bytes())?;
        }
    }
    if let Some(folders) = &t.protected
        && !folders.is_empty()
    {
        let names: Vec<&str> = folders.iter().map(|f| f.folder.as_str()).collect();
        writeln!(w, "  {} {}", style.dim("protected:"), names.join(", "))?;
    }
    let c = t.counts;
    if t.addons_unreadable {
        // No folder was counted: what its record holds, and why no more.
        let counts = format!(
            "  {} recorded · AddOns cannot be read",
            crate::output::count(t.addons.len(), "addon")
        );
        return writeln!(w, "{}", style.dim(&counts));
    }
    // Addons and folders both named: a folder count alone reads as addons.
    let mut counts = format!(
        "  {} · {} unmanaged · {} protected · {}",
        crate::output::addons_in_folders(t.addons.len(), c.managed),
        c.unmanaged,
        c.protected,
        crate::output::count(c.linked as usize, "linked folder")
    );
    if c.shared > 0 {
        counts.push_str(&format!(" · {} shared", c.shared));
    }
    if c.invalid > 0 {
        counts.push_str(&format!(" · {} invalid", c.invalid));
    }
    if c.ignored > 0 {
        counts.push_str(&format!(" · {} ignored", c.ignored));
    }
    if t.addons_dir_missing {
        counts.push_str(" · no AddOns folder yet");
    }
    writeln!(w, "{}", style.dim(&counts))
}

/// The latest column: a newer release when one is known (pinned: the flags say why it
/// waits), blank otherwise, since a current addon's version would only repeat the
/// installed one.
fn latest_cell(latest: &Latest) -> String {
    let newer = || format!("→ {}", latest.version.as_deref().unwrap_or("?"));
    match latest.status {
        StatusKind::UpdateAvailable | StatusKind::Pinned => newer(),
        StatusKind::SkippedRelease => format!("{} (skipped)", newer()),
        StatusKind::Blocked => format!("{} (blocked)", newer()),
        StatusKind::Failed => "check failed".to_owned(),
        StatusKind::Current | StatusKind::Ahead | StatusKind::Unchecked | StatusKind::Static => {
            String::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::{AddonProvenance, SourceNote};
    use crate::model::TxId;

    fn folders(names: &[&str]) -> Vec<FolderName> {
        names.iter().map(|f| FolderName::new(f).unwrap()).collect()
    }

    /// A client's record now: each addon (name, folders).
    fn record(addons: &[(&str, &[&str])]) -> TargetRecord {
        let mut record = TargetRecord::empty(TargetKey::new());
        for (name, f) in addons {
            record.addons.insert(
                TargetRecord::addon_key(name),
                AddonRecord {
                    r#ref: format!("gh:o/{}", name.trim_start_matches('!'))
                        .parse()
                        .unwrap(),
                    name: (*name).into(),
                    version: "2".into(),
                    version_confidence: VersionConfidence::Release,
                    release_id: None,
                    channel: Channel::Stable,
                    pinned: false,
                    reason: AddonReason::Explicit,
                    required_by: vec![],
                    folders: folders(f),
                    state: AddonState::Ok,
                    blob_sha256: None,
                    revision: None,
                    left_out: Vec::new(),
                    any_flavor: false,
                    skipped_releases: Vec::new(),
                    installed_at: "2026-10-14T00:00:00Z".parse().unwrap(),
                    tx_id: TxId::new(),
                },
            );
        }
        record
    }

    /// A listed backup: restorable or not, the addons its record names (name, folders;
    /// `None`: no `addons.json`), and the folders its manifest holds settings of (`None`:
    /// unreadable).
    fn listed(
        restorable: bool,
        captured: Option<&[(&str, &[&str])]>,
        held: Option<&[&str]>,
    ) -> BackupSettings {
        BackupSettings {
            restorable,
            captured: captured.map(|addons| AddonsFile {
                addons: addons
                    .iter()
                    .map(|(name, f)| AddonProvenance {
                        name: (*name).to_owned(),
                        folders: folders(f),
                        version: Some("1".to_owned()),
                        source: SourceNote {
                            kind: "github".to_owned(),
                            r#ref: format!("gh:o/{}", name.trim_start_matches('!')),
                            release_id: None,
                        },
                    })
                    .collect(),
            }),
            held: held.map(|names| {
                folders(names)
                    .into_iter()
                    .map(|f| (f.key().to_owned(), f))
                    .collect()
            }),
        }
    }

    /// An account-wide SavedVariables file of `file`, as the walk gives its path.
    fn account(file: &str) -> String {
        format!("Account/FAKEACCT/SavedVariables/{file}")
    }

    const WA: (&str, &[&str]) = ("WeakAuras", &["WeakAuras", "WeakAurasOptions"]);
    const BG: (&str, &[&str]) = ("!BugGrabber", &["!BugGrabber"]);

    /// The per-addon answer, a pure function of the listed backups' `settings` (each
    /// built by `backup list -v`'s builder), the record now and the files there now.
    #[test]
    fn whether_an_addon_s_settings_are_backed_up_or_saved() {
        type Case<'a> = (
            &'a str,
            Option<Vec<BackupSettings>>,
            Vec<(&'a str, &'a [&'a str])>,
            Option<Vec<String>>,
            &'a str,
            (Option<bool>, Option<bool>),
        );
        let cases: Vec<Case> = vec![
            (
                "held_and_saved",
                Some(vec![listed(true, Some(&[WA, BG]), Some(&["WeakAuras"]))]),
                vec![WA, BG],
                Some(vec![account("WeakAuras.lua")]),
                "WeakAuras",
                (Some(true), Some(true)),
            ),
            (
                "held_not_saved",
                Some(vec![listed(true, Some(&[WA, BG]), Some(&["WeakAuras"]))]),
                vec![WA, BG],
                Some(vec![]),
                "WeakAuras",
                (Some(true), Some(false)),
            ),
            (
                "saved_not_held",
                Some(vec![listed(true, Some(&[WA, BG]), Some(&["WeakAuras"]))]),
                vec![WA, BG],
                Some(vec![account("!BugGrabber.lua")]),
                "!BugGrabber",
                (Some(false), Some(true)),
            ),
            (
                "neither",
                Some(vec![listed(true, Some(&[WA, BG]), Some(&["WeakAuras"]))]),
                vec![WA, BG],
                Some(vec![account("WeakAuras.lua")]),
                "!BugGrabber",
                (Some(false), Some(false)),
            ),
            (
                "held_only_by_a_damaged_backup",
                Some(vec![listed(false, Some(&[WA]), Some(&["WeakAuras"]))]),
                vec![WA],
                Some(vec![]),
                "WeakAuras",
                (Some(false), Some(false)),
            ),
            (
                "held_by_an_older_backup_only",
                Some(vec![
                    listed(true, Some(&[WA]), Some(&[])),
                    listed(true, Some(&[WA]), Some(&["WeakAuras"])),
                ]),
                vec![WA],
                Some(vec![]),
                "WeakAuras",
                (Some(true), Some(false)),
            ),
            (
                "held_only_by_a_backup_whose_manifest_cannot_be_read",
                Some(vec![listed(true, Some(&[WA]), None)]),
                vec![WA],
                Some(vec![]),
                "WeakAuras",
                (Some(false), Some(false)),
            ),
            // `--addon WeakAuras` resolves to the folders it owned then: the old one,
            // which the backup holds.
            (
                "recorded_under_other_folders_then",
                Some(vec![listed(
                    true,
                    Some(&[("WeakAuras", &["WeakAuras", "WeakAurasOld"])]),
                    Some(&["WeakAurasOld"]),
                )]),
                vec![WA],
                Some(vec![]),
                "WeakAuras",
                (Some(true), Some(false)),
            ),
            // ...and not to a folder it owns now and did not then: that one is listed
            // alone (`folder:WeakAurasOptions`).
            (
                "owns_a_held_folder_it_did_not_own_then",
                Some(vec![listed(
                    true,
                    Some(&[("WeakAuras", &["WeakAuras"])]),
                    Some(&["WeakAurasOptions"]),
                )]),
                vec![WA],
                Some(vec![account("WeakAurasOptions.lua")]),
                "WeakAuras",
                (Some(false), Some(true)),
            ),
            (
                "taken_over_since",
                Some(vec![listed(true, Some(&[BG]), Some(&["Plater"]))]),
                vec![("Plater", &["Plater"])],
                Some(vec![]),
                "Plater",
                (Some(true), Some(false)),
            ),
            (
                "a_backup_without_its_addon_record",
                Some(vec![listed(true, None, Some(&["WeakAuras"]))]),
                vec![WA],
                Some(vec![]),
                "WeakAuras",
                (Some(true), Some(false)),
            ),
            (
                "name_case_differs",
                Some(vec![listed(
                    true,
                    Some(&[("weakauras", &["WeakAuras"])]),
                    Some(&["weakauras"]),
                )]),
                vec![WA],
                Some(vec![account("WEAKAURAS.LUA")]),
                "WeakAuras",
                (Some(true), Some(true)),
            ),
            (
                "no_backup",
                Some(vec![]),
                vec![WA],
                Some(vec![account("WeakAuras.lua")]),
                "WeakAuras",
                (Some(false), Some(true)),
            ),
            (
                "backups_folder_unlistable",
                None,
                vec![WA],
                Some(vec![account("WeakAuras.lua")]),
                "WeakAuras",
                (None, Some(true)),
            ),
            (
                "saved_variables_unlistable",
                Some(vec![listed(true, Some(&[WA]), Some(&["WeakAuras"]))]),
                vec![WA],
                None,
                "WeakAuras",
                (Some(true), None),
            ),
        ];
        for (case, backups, now, present, addon, expected) in cases {
            let now = record(&now);
            let facts = SettingsFacts::of(backups.as_deref(), Some(&now), present.as_deref());
            assert_eq!(facts.addon(addon), expected, "{case}");
        }
    }

    #[test]
    fn backed_up_folders_are_the_union_over_restorable_backups() {
        let names = |facts: &SettingsFacts| -> Option<Vec<String>> {
            facts
                .backed_up_folders
                .as_ref()
                .map(|f| f.iter().map(|f| f.as_str().to_owned()).collect())
        };
        let backups = vec![
            listed(true, None, Some(&["Details", "Blizzard_Console"])),
            listed(false, None, Some(&["Zeta"])),
            listed(true, None, None),
            listed(true, None, Some(&["details", "alpha"])),
        ];
        let facts = SettingsFacts::of(Some(&backups), None, Some(&[]));
        assert_eq!(facts.restorable_backups, Some(3));
        // Sorted ignoring case, the newest backup's spelling, the damaged one left out.
        assert_eq!(
            names(&facts),
            Some(vec![
                "alpha".to_owned(),
                "Blizzard_Console".to_owned(),
                "Details".to_owned()
            ])
        );
        let none = SettingsFacts::of(Some(&[]), None, Some(&[]));
        assert_eq!(
            (none.restorable_backups, names(&none)),
            (Some(0), Some(vec![]))
        );
        let damaged = [listed(false, None, Some(&["Zeta"]))];
        let only_damaged = SettingsFacts::of(Some(&damaged), None, Some(&[]));
        assert_eq!(
            (only_damaged.restorable_backups, names(&only_damaged)),
            (Some(0), Some(vec![]))
        );
        let unlistable = SettingsFacts::of(None, None, Some(&[]));
        assert_eq!(
            (unlistable.restorable_backups, names(&unlistable)),
            (None, None)
        );
    }

    #[test]
    fn settings_saved_counts_every_file_a_restore_sees() {
        let now = record(&[WA, BG]);
        let saved = |present: Option<Vec<String>>| -> Vec<(&str, Option<bool>)> {
            let facts = SettingsFacts::of(Some(&[]), Some(&now), present.as_deref());
            ["WeakAuras", "!BugGrabber"]
                .into_iter()
                .map(|a| (a, facts.addon(a).1))
                .collect()
        };
        /// A case: its name, the files there now, and WeakAuras's and BugGrabber's answer.
        type Case<'a> = (&'a str, Option<Vec<String>>, [Option<bool>; 2]);
        let cases: Vec<Case> = vec![
            (
                "per_character_only",
                Some(vec![
                    "Account/FAKEACCT/Realm/Char/SavedVariables/WeakAuras.lua".to_owned(),
                ]),
                [Some(true), Some(false)],
            ),
            (
                "a_lua_bak_only",
                Some(vec![account("!BugGrabber.lua.bak")]),
                [Some(false), Some(true)],
            ),
            (
                "the_other_folder_of_an_addon",
                Some(vec![account("WeakAurasOptions.lua")]),
                [Some(true), Some(false)],
            ),
            (
                "not_where_the_game_reads_them",
                Some(vec!["Account/FAKEACCT/WeakAuras.lua".to_owned()]),
                [Some(false), Some(false)],
            ),
            ("no_wtf_at_all", Some(vec![]), [Some(false), Some(false)]),
            ("a_folder_unlistable", None, [None, None]),
        ];
        for (case, present, [wa, bg]) in cases {
            assert_eq!(
                saved(present),
                vec![("WeakAuras", wa), ("!BugGrabber", bg)],
                "{case}"
            );
        }
    }

    #[test]
    fn the_latest_column_shows_only_a_newer_release() {
        for (status, cell) in [
            (StatusKind::UpdateAvailable, "→ 1.2"),
            (StatusKind::Pinned, "→ 1.2"),
            (StatusKind::SkippedRelease, "→ 1.2 (skipped)"),
            (StatusKind::Blocked, "→ 1.2 (blocked)"),
            (StatusKind::Failed, "check failed"),
            (StatusKind::Current, ""),
            (StatusKind::Ahead, ""),
            (StatusKind::Unchecked, ""),
            (StatusKind::Static, ""),
        ] {
            let latest = Latest {
                version: Some("1.2".to_owned()),
                status,
                source: Some(SourceId::Github),
                release_id: Some("gh:o/foo@1.2".to_owned()),
                revision: None,
                asset: Some("Foo.zip".to_owned()),
                published_at: None,
                first_seen_at: None,
                auto_eligible_at: None,
                auto_release: None,
            };
            assert_eq!(latest_cell(&latest), cell, "{status:?}");
        }
    }

    #[test]
    fn latest_names_the_release_its_status_was_judged_on() {
        use crate::error::{Error, ErrorCode, Suggestion};
        use crate::resolve::updates::{BlockedReason, Confidence, ReleaseBrief, UncheckedReason};

        let brief = |r: &str| ReleaseBrief {
            version: "v2".into(),
            release_id: format!("{r}@v2"),
            published_at: None,
            first_seen_at: None,
            channel: Channel::Stable,
            revision: None,
            retagged: false,
            asset: Some("Foo.zip".into()),
            older: Vec::new(),
        };
        let gh = "gh:o/foo";
        let named = |status, source, r: &str| Latest {
            version: Some("v2".into()),
            status,
            source: Some(source),
            release_id: Some(format!("{r}@v2")),
            revision: None,
            asset: Some("Foo.zip".into()),
            published_at: None,
            first_seen_at: None,
            auto_eligible_at: None,
            auto_release: None,
        };
        let unnamed = |status| Latest {
            version: None,
            status,
            source: None,
            release_id: None,
            revision: None,
            asset: None,
            published_at: None,
            first_seen_at: None,
            auto_eligible_at: None,
            auto_release: None,
        };
        // No wait: nothing is too new, so the table speaks of the release alone.
        let clock = AutoClock {
            now: jiff::Timestamp::now(),
            min_age: std::time::Duration::ZERO,
        };
        let failed = Error::new(ErrorCode::NotFound, "gone", Suggestion::text("x"));
        let cases: Vec<(&str, Option<UpdateStatus>, &str, Latest)> = vec![
            (
                "update_available",
                Some(UpdateStatus::UpdateAvailable {
                    latest: brief(gh),
                    confidence: Confidence::Declared,
                }),
                gh,
                named(StatusKind::UpdateAvailable, SourceId::Github, gh),
            ),
            (
                "current",
                Some(UpdateStatus::Current { latest: brief(gh) }),
                gh,
                named(StatusKind::Current, SourceId::Github, gh),
            ),
            (
                "ahead",
                Some(UpdateStatus::Ahead { latest: brief(gh) }),
                gh,
                named(StatusKind::Ahead, SourceId::Github, gh),
            ),
            (
                "blocked",
                Some(UpdateStatus::Blocked {
                    latest: brief(gh),
                    reason: BlockedReason::VerifiedNotLoading,
                }),
                gh,
                named(StatusKind::Blocked, SourceId::Github, gh),
            ),
            (
                "pinned_with_newer",
                Some(UpdateStatus::Pinned {
                    latest: Some(brief(gh)),
                }),
                gh,
                named(StatusKind::Pinned, SourceId::Github, gh),
            ),
            (
                "pinned_without_newer",
                Some(UpdateStatus::Pinned { latest: None }),
                gh,
                unnamed(StatusKind::Pinned),
            ),
            (
                "unchecked",
                Some(UpdateStatus::Unchecked {
                    reason: UncheckedReason::NeverChecked,
                }),
                gh,
                unnamed(StatusKind::Unchecked),
            ),
            (
                "failed",
                Some(UpdateStatus::Failed {
                    error: failed.into(),
                }),
                gh,
                unnamed(StatusKind::Failed),
            ),
            (
                "static",
                Some(UpdateStatus::Static),
                "file:/nonexistent/Foo.zip",
                unnamed(StatusKind::Static),
            ),
            ("no_row", None, gh, unnamed(StatusKind::Unchecked)),
            (
                "wowi_ref",
                Some(UpdateStatus::UpdateAvailable {
                    latest: brief("wowi:12345"),
                    confidence: Confidence::Declared,
                }),
                "wowi:12345",
                named(StatusKind::UpdateAvailable, SourceId::Wowi, "wowi:12345"),
            ),
        ];
        for (case, status, r, want) in cases {
            let parsed: Ref = r.parse().unwrap();
            let got = latest_of(status.as_ref(), &parsed, &clock);
            assert_eq!(got, want, "{case}: {status:?} on {r}");
        }
        // The release's date, when its source gave one (the widget's release age).
        let at: jiff::Timestamp = "2026-11-07T12:00:00Z".parse().unwrap();
        let dated = UpdateStatus::UpdateAvailable {
            latest: ReleaseBrief {
                published_at: Some(at),
                ..brief(gh)
            },
            confidence: Confidence::Declared,
        };
        assert_eq!(
            latest_of(Some(&dated), &gh.parse().unwrap(), &clock).published_at,
            Some(at)
        );
        // A WowAce re-tag names its revision (the widget's exact `--revision`).
        let wowace = "wowace:bug-grabber";
        let retag = UpdateStatus::UpdateAvailable {
            latest: ReleaseBrief {
                revision: Some(1402),
                retagged: true,
                ..brief(wowace)
            },
            confidence: Confidence::Declared,
        };
        let got = latest_of(Some(&retag), &wowace.parse().unwrap(), &clock);
        assert_eq!(
            (got.release_id.as_deref(), got.revision),
            (Some("wowace:bug-grabber@v2"), Some(1402))
        );
        // RG-53: with the default wait, an update first seen an hour ago says when an
        // automatic update takes it, as `outdated` does; a pinned one never does.
        let seen: jiff::Timestamp = "2026-11-14T18:52:00Z".parse().unwrap();
        let waiting = AutoClock {
            now: seen + jiff::SignedDuration::from_hours(1),
            min_age: crate::limits::DEFAULT_UPDATE_MIN_AGE,
        };
        let young = ReleaseBrief {
            first_seen_at: Some(seen),
            ..brief(gh)
        };
        let update = UpdateStatus::UpdateAvailable {
            latest: young.clone(),
            confidence: Confidence::Declared,
        };
        assert_eq!(
            latest_of(Some(&update), &gh.parse().unwrap(), &waiting).auto_eligible_at,
            Some(seen + jiff::SignedDuration::from_hours(6))
        );
        // RG-82: and which release before it an automatic update takes meanwhile.
        let older = crate::resolve::updates::OlderRelease {
            release_id: "gh:o/foo@v1.9".into(),
            version: "v1.9".into(),
            revision: None,
            first_seen_at: seen - jiff::SignedDuration::from_hours(24),
        };
        let meanwhile = UpdateStatus::UpdateAvailable {
            latest: ReleaseBrief {
                older: vec![older.clone()],
                ..young.clone()
            },
            confidence: Confidence::Declared,
        };
        let got = latest_of(Some(&meanwhile), &gh.parse().unwrap(), &waiting);
        assert_eq!(got.auto_release, Some(AutoRelease::from(&older)));
        assert_eq!(
            got.version.as_deref(),
            Some("v2"),
            "the newest all the same"
        );
        let pinned = UpdateStatus::Pinned {
            latest: Some(young),
        };
        let got = latest_of(Some(&pinned), &gh.parse().unwrap(), &waiting);
        assert_eq!(got.auto_eligible_at, None);
    }
}
