//! Folder inventory: classifies each `AddOns/<Name>` directory as protected, managed,
//! linked or unmanaged by its case-folded key, with TOC metadata.
//!
//! The read-only view that ownership checks, `list` and `status` build on (vision §5.1).
//! Classes, in precedence order: `invalid` (not a folder name, e.g. `.git`), `protected`
//! (`Blizzard_*`, even as a symlink: private-server packs ship them), `linked` (a
//! symlink, e.g. a developer's working copy; never read or followed), `managed` (owned
//! by an addon record), `shared` (in an AddOns directory another client shares, owned by
//! that client's record only) and `unmanaged`. Keys are ASCII case-folded, because Wine
//! resolves names case-insensitively. The inventory reports conflicts and case
//! duplicates; it never decides what may be mutated, and it never writes (not even
//! `AddOns/`).

// The inventory reads whatever AddOns holds: no index or slice here may panic
// (omad-36lxn).
#![cfg_attr(not(test), deny(clippy::indexing_slicing))]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Serialize;

use crate::discover::{find_child, find_path};
use crate::error::{Error, ErrorCode, Result, Suggestion};
use crate::model::{FolderName, Target};
use crate::rules::{ClientRules, RulesTable};
use crate::state::paths::Paths;
use crate::state::records::{TargetRecord, load_record};
use crate::toc::{DiskFolder, LoadedToc, VerdictReport, judge, loaded_toc};

/// How much to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// Names and classes only; no TOC is opened (`status --cached`).
    Classes,
    /// Also each folder's loaded TOC, its verdict and link targets.
    Full,
}

/// Everything in a target's `AddOns/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Inventory {
    /// `AddOns/` does not exist (it is never created here).
    pub addons_dir_missing: bool,
    /// Sorted by key, then name.
    pub folders: Vec<FolderEntry>,
    /// Record folders with no entry on disk: this client's record's, and those of the
    /// records of the clients sharing its AddOns directory, each naming its client
    /// ([`MissingFolder::target`]).
    pub missing: Vec<MissingFolder>,
    pub counts: Counts,
    /// Regular files (and other non-folders) directly in `AddOns/`, by name as on disk
    /// (lossy for non-UTF-8 names), sorted.
    pub stray_files: Vec<String>,
}

/// One entry of `AddOns/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FolderEntry {
    /// As on disk (lossy for non-UTF-8 names).
    pub name: String,
    /// ASCII case-folded.
    pub key: String,
    pub class: FolderClass,
    /// Every addon record claiming the key, sorted.
    pub owners: Vec<String>,
    /// Another entry has the same key.
    pub case_duplicate: bool,
    /// More than one record claims the key (corrupt state).
    pub ownership_conflict: bool,
    /// The folder or its TOC could not be read.
    pub unreadable: bool,
    pub toc: Option<TocSummary>,
    pub verdict: Option<VerdictReport>,
    /// A linked entry's target, at [`Depth::Full`] only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_target: Option<String>,
    /// The other clients sharing this AddOns directory whose records claim the key.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub owned_on: Vec<OwnedOn>,
}

/// An addon of another client, sharing the AddOns directory, that claims a folder.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
pub struct OwnedOn {
    /// That client's target id.
    pub target: String,
    pub addon: String,
}

/// What an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FolderClass {
    Protected,
    Managed,
    /// Owned by another client's record, in an AddOns directory the two share.
    Shared,
    Linked,
    Unmanaged,
    Invalid,
}

/// The loaded TOC of a folder, as listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TocSummary {
    pub file: String,
    /// The title this client shows: a conditional `Title` variant that admits it, else
    /// the plain `## Title`.
    pub title: Option<String>,
    /// The title without colour codes, textures and atlases (`toc::plain_title`).
    pub title_plain: Option<String>,
    /// `## Notes`, as this client reads it, raw.
    pub notes: Option<String>,
    pub version: Option<String>,
    pub author: Option<String>,
    pub interfaces: Vec<u32>,
    /// The source-identifying `X-…ID` fields (curse, wowi, wago, tukui), by key.
    pub x_ids: BTreeMap<String, String>,
    /// `X-Website`, raw.
    pub website: Option<String>,
    /// What the TOC requires on this client (conditional variants evaluated).
    pub dependencies: Vec<String>,
    /// `OptionalDeps` on this client.
    pub optional_deps: Vec<String>,
    /// `X-Tukui-ProjectFolders`.
    pub tukui_project_folders: Vec<String>,
    /// The account-wide `## SavedVariables` globals (where `errors` finds an embedded
    /// `BugGrabberDB`, M3-D44). Not on the wire.
    #[serde(skip)]
    #[schemars(skip)]
    pub saved_variables: Vec<String>,
}

/// A folder a record lists that is not on disk. It stays its addon's while the record
/// says so: gone from disk, it is no more free to take than a live one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
pub struct MissingFolder {
    pub addon: String,
    pub folder: String,
    /// The target id of the client whose record lists it, when that is another client
    /// sharing this AddOns directory (what [`FolderEntry::owned_on`] says of a live
    /// folder); `None` for this client's own record.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

impl MissingFolder {
    /// The sharing client's claim, as a live entry's `owned_on` would hold it.
    pub fn owned_on(&self) -> Option<OwnedOn> {
        self.target.as_ref().map(|target| OwnedOn {
            target: target.clone(),
            addon: self.addon.clone(),
        })
    }
}

/// Entries per class.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Counts {
    pub protected: u32,
    pub managed: u32,
    pub shared: u32,
    pub linked: u32,
    pub unmanaged: u32,
    pub invalid: u32,
}

/// The inventory of `target`'s `AddOns/` (found ignoring the case of `Interface` and
/// `AddOns`). `record` supplies managed ownership. An `AddOns/` that exists but cannot
/// be listed is error `io`; anything wrong with one entry stays on that entry.
pub fn inventory(
    target: &Target,
    record: Option<&TargetRecord>,
    table: &RulesTable,
    depth: Depth,
) -> Result<Inventory> {
    inventory_shared(target, record, &[], table, depth)
}

/// [`inventory`] of an AddOns directory other clients share: `shared` holds each such
/// client's target id and record (`discover::shared::siblings`). A folder only they
/// claim is `shared`; every claim of theirs is listed in the entry's `owned_on`, and one
/// of a folder gone from disk in `missing`, under their target id.
pub fn inventory_shared(
    target: &Target,
    record: Option<&TargetRecord>,
    shared: &[(String, TargetRecord)],
    table: &RulesTable,
    depth: Depth,
) -> Result<Inventory> {
    let Some(listing) = listing(target).map_err(|cause| cause.error())? else {
        return Ok(Inventory::missing_dir());
    };

    let owners = ownership(record);
    let mut stray_files = Vec::new();
    let mut folders = Vec::new();
    for entry in listing.filter_map(std::result::Result::ok) {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if !kind.is_dir() && !kind.is_symlink() {
            stray_files.push(entry.file_name().to_string_lossy().into_owned());
            continue;
        }
        let raw = entry.file_name();
        let folder = raw.to_str().and_then(|n| FolderName::new(n).ok());
        let name = raw.to_string_lossy().into_owned();
        let key = folder
            .as_ref()
            .map_or_else(|| name.to_ascii_lowercase(), |f| f.key().to_owned());
        let claimed: Vec<String> = owners.get(&key).cloned().unwrap_or_default();
        let owned_on = shared_owners(shared, &key);
        let class = match &folder {
            None => FolderClass::Invalid,
            Some(f) if f.is_protected() => FolderClass::Protected,
            Some(_) if kind.is_symlink() => FolderClass::Linked,
            Some(_) if !claimed.is_empty() => FolderClass::Managed,
            Some(_) if !owned_on.is_empty() => FolderClass::Shared,
            Some(_) => FolderClass::Unmanaged,
        };
        let mut folder_entry = FolderEntry {
            name,
            key,
            class,
            ownership_conflict: claimed.len() > 1,
            owners: claimed,
            case_duplicate: false,
            unreadable: false,
            toc: None,
            verdict: None,
            link_target: None,
            owned_on,
        };
        if depth == Depth::Full {
            read_details(
                &mut folder_entry,
                &entry.path(),
                kind.is_symlink(),
                target,
                table,
            );
        }
        folders.push(folder_entry);
    }
    folders.sort_by(|a, b| (&a.key, &a.name).cmp(&(&b.key, &b.name)));
    let duplicate_keys: Vec<String> = folders
        .windows(2)
        .filter_map(|pair| match pair {
            [a, b] if a.key == b.key => Some(a.key.clone()),
            _ => None,
        })
        .collect();
    for entry in &mut folders {
        entry.case_duplicate = duplicate_keys.contains(&entry.key);
    }

    // This client's record, then each sharing client's: a folder theirs lists is theirs
    // gone from disk too (omad-xyip6.20).
    let records = record
        .into_iter()
        .map(|r| (None, r))
        .chain(shared.iter().map(|(target, r)| (Some(target), r)));
    let mut missing: Vec<MissingFolder> = records
        .flat_map(|(target, r)| r.addons.values().map(move |addon| (target, addon)))
        .flat_map(|(target, addon)| addon.folders.iter().map(move |f| (target, addon, f)))
        .filter(|(_, _, f)| !folders.iter().any(|e| e.key == f.key()))
        .map(|(target, addon, f)| MissingFolder {
            addon: addon.name.clone(),
            folder: f.as_str().to_owned(),
            target: target.cloned(),
        })
        .collect();
    missing.sort();
    missing.dedup();
    stray_files.sort();

    Ok(Inventory {
        addons_dir_missing: false,
        counts: Counts::of(&folders),
        folders,
        missing,
        stray_files,
    })
}

/// The listing of `target`'s `Interface/AddOns`, found ignoring case; `None` when it does
/// not exist. One that is there and cannot be listed is [`Unlistable`], and so is a
/// folder on the way to it (`Interface`, the client folder): what a folder that cannot be
/// listed holds is not known, so its `AddOns` is never taken for one that does not exist
/// yet, which would call every recorded folder missing (omad-s8vuo).
fn listing(target: &Target) -> std::result::Result<Option<std::fs::ReadDir>, Unlistable> {
    let mut at = target.client_dir.clone();
    for part in ["Interface", "AddOns"] {
        if let Some(child) = find_child(&at, part) {
            at = child;
            continue;
        }
        // Not found in a folder that lists: it does not exist.
        return match std::fs::read_dir(&at) {
            Ok(_) => Ok(None),
            // The client folder itself is gone: discovery reports that client missing.
            Err(err) if at == target.client_dir && err.kind() == std::io::ErrorKind::NotFound => {
                Ok(None)
            }
            Err(err) => Err(Unlistable::of(&at, &err)),
        };
    }
    std::fs::read_dir(&at)
        .map(Some)
        .map_err(|err| Unlistable::of(&at, &err))
}

/// Whether `target`'s folders can be told at all: why not, when its `Interface/AddOns`
/// is there and cannot be listed, or a folder on the way to it cannot ([`inventory`]
/// fails with [`Unlistable::error`]). A reader that asks folder by folder (drift) would
/// take every folder of such a directory for gone.
pub fn listable(target: &Target) -> std::result::Result<(), Unlistable> {
    listing(target).map(|_| ())
}

/// Why an `Interface/AddOns` that is there could not be listed, or the folder on the way
/// to it that could not (and the same of a client's `WTF`, which a backup reads:
/// `backup::create::wtf`). A link whose destination is gone (deleted, or on a drive that
/// is not mounted) is told from every other cause: its message names the link and where
/// it points, and its fix is about that place, not about permissions. Nothing is ever
/// created behind such a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unlistable {
    /// The folder that could not be listed, as found in the client: `Interface/AddOns`,
    /// or `Interface` or the client folder when the failure is there.
    pub path: PathBuf,
    /// Where it points, as the link says it, when it is a link that leads nowhere;
    /// `None` for every other cause.
    pub leads_to: Option<PathBuf>,
    /// The system's words for the failure (`Permission denied (os error 13)`).
    cause: String,
    /// Its kind, which names no path: what a trace line says.
    kind: std::io::ErrorKind,
}

impl Unlistable {
    /// `folder` could not be listed or looked into, failing with `err`.
    pub(crate) fn of(folder: &Path, err: &std::io::Error) -> Self {
        let leads_to = (err.kind() == std::io::ErrorKind::NotFound)
            .then(|| std::fs::read_link(folder).ok())
            .flatten();
        Self {
            path: folder.to_path_buf(),
            leads_to,
            cause: err.to_string(),
            kind: err.kind(),
        }
    }

    /// The failure's kind (`permission denied`), which names no path.
    pub fn kind(&self) -> std::io::ErrorKind {
        self.kind
    }

    /// What to do about it, in words that name the paths: one wording for the `io`
    /// error's fix and for the doctor's remediation.
    pub fn fix(&self) -> String {
        unlistable_fix(&self.path, self.leads_to.as_deref())
    }

    /// The `io` error a command that needs the listing fails with. `details.path`
    /// carries the path.
    pub fn error(&self) -> Error {
        let path = self.path.display();
        let message = match &self.leads_to {
            Some(to) => format!(
                "{path} is a link that leads nowhere: {} is not there",
                to.display()
            ),
            None => format!("{path}: {}", self.cause),
        };
        Error::new(ErrorCode::Io, message, Suggestion::text(self.fix()))
            .details(serde_json::json!({ "path": path.to_string() }))
    }
}

/// [`Unlistable::fix`] from its parts, as a finding's evidence keeps them: the path, and
/// where it leads when it is a link that leads nowhere.
pub fn unlistable_fix(path: &Path, leads_to: Option<&Path>) -> String {
    let path = path.display();
    match leads_to {
        Some(to) => format!(
            "restore or mount {}, or make {path} a real directory",
            to.display()
        ),
        None => format!("check the permissions of {path}"),
    }
}

impl Inventory {
    fn missing_dir() -> Self {
        Self {
            addons_dir_missing: true,
            ..Self::unread()
        }
    }

    /// What a report holds for an `Interface/AddOns` that is there and could not be
    /// listed, when the failure is one client's and the report goes on: no folder, no
    /// count and nothing missing. It is not a directory that does not exist yet
    /// (`addons_dir_missing`), which a first install would create.
    pub fn unread() -> Self {
        Self {
            addons_dir_missing: false,
            folders: Vec::new(),
            missing: Vec::new(),
            counts: Counts::default(),
            stray_files: Vec::new(),
        }
    }

    /// The non-folder directly in `AddOns/` that holds `folder`'s name, ignoring ASCII
    /// case as the commit's own check for a free name does: an install of `folder` would
    /// find its name taken.
    pub fn stray_named(&self, folder: &str) -> Option<&str> {
        self.stray_files
            .iter()
            .map(String::as_str)
            .find(|name| name.eq_ignore_ascii_case(folder))
    }
}

impl Counts {
    fn of(folders: &[FolderEntry]) -> Self {
        let mut counts = Self::default();
        for entry in folders {
            let slot = match entry.class {
                FolderClass::Protected => &mut counts.protected,
                FolderClass::Managed => &mut counts.managed,
                FolderClass::Shared => &mut counts.shared,
                FolderClass::Linked => &mut counts.linked,
                FolderClass::Unmanaged => &mut counts.unmanaged,
                FolderClass::Invalid => &mut counts.invalid,
            };
            *slot = slot.saturating_add(1);
        }
        counts
    }
}

/// The records of `target`'s registered siblings among `all` (the clients sharing its
/// AddOns directory, `discover::shared::siblings`), by target id: the `shared` input of
/// [`inventory_shared`]. A sibling discovered unregistered is looked up by its marker,
/// which registration writes under the global lock: one registered since discovery
/// counts too. An unregistered sibling has no records.
pub fn sibling_records<'a>(
    paths: &Paths,
    target: &Target,
    all: impl IntoIterator<Item = &'a Target>,
) -> Result<Vec<(String, TargetRecord)>> {
    crate::discover::shared::siblings(target, all)
        .into_iter()
        .filter_map(|t| {
            let key = t
                .key
                .or_else(|| crate::discover::registry::read_marker(&t.client_dir))?;
            Some((t.id.clone(), key))
        })
        .map(|(id, key)| Ok((id, load_record(paths, &key)?.value)))
        .collect()
}

/// Every addon of the clients in `shared` that claims the folder `key`, sorted.
pub(crate) fn shared_owners(shared: &[(String, TargetRecord)], key: &str) -> Vec<OwnedOn> {
    let mut owned_on: Vec<OwnedOn> = shared
        .iter()
        .flat_map(|(target, record)| {
            record
                .addons
                .values()
                .filter(|addon| addon.folders.iter().any(|f| f.key() == key))
                .map(|addon| OwnedOn {
                    target: target.clone(),
                    addon: addon.name.clone(),
                })
        })
        .collect();
    owned_on.sort();
    owned_on.dedup();
    owned_on
}

/// Folder key → the sorted names of every addon claiming it.
fn ownership(record: Option<&TargetRecord>) -> BTreeMap<String, Vec<String>> {
    let mut owners: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for addon in record.into_iter().flat_map(|r| r.addons.values()) {
        for folder in &addon.folders {
            let names = owners.entry(folder.key().to_owned()).or_default();
            if !names.contains(&addon.name) {
                names.push(addon.name.clone());
            }
        }
    }
    for names in owners.values_mut() {
        names.sort();
    }
    owners
}

/// The TOC, verdict and link target of one entry. Links and invalid names are never
/// read.
fn read_details(
    entry: &mut FolderEntry,
    path: &Path,
    is_link: bool,
    target: &Target,
    table: &RulesTable,
) {
    if is_link {
        entry.link_target = std::fs::read_link(path)
            .ok()
            .map(|t: PathBuf| t.display().to_string());
        return;
    }
    if entry.class == FolderClass::Invalid {
        return;
    }
    let Ok(view) = DiskFolder::new(path) else {
        entry.unreadable = true;
        return;
    };
    match loaded_toc(&view, &target.rules) {
        Ok(loaded) => {
            entry.toc = loaded.as_ref().map(|l| summary(l, &target.rules));
            entry.verdict = Some(judge(
                &entry.name,
                loaded.as_ref(),
                &target.rules,
                target.family,
                target.interface,
                table,
            ));
        }
        Err(_) => entry.unreadable = true,
    }
}

/// The TOC the client of `rules` loads from a folder, as listed: its fields as that
/// client reads them, as written (the caller makes them safe to show).
fn summary(l: &LoadedToc, rules: &ClientRules) -> TocSummary {
    let title = l.toc.title_for(rules).map(str::to_owned);
    let deps = l.toc.dependencies_for(rules);
    let strings = |names: &[FolderName]| names.iter().map(|n| n.as_str().to_owned()).collect();
    TocSummary {
        file: l.file.clone(),
        title_plain: title.as_deref().map(crate::toc::plain_title),
        title,
        notes: l.toc.notes.clone(),
        version: l.toc.version.clone(),
        author: l.toc.author.clone(),
        interfaces: l.toc.interfaces.clone(),
        x_ids: l
            .toc
            .x_fields
            .iter()
            .filter(|(k, _)| k.to_ascii_lowercase().ends_with("id"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        website: l.toc.website().map(str::to_owned),
        dependencies: strings(&deps.required),
        optional_deps: strings(&deps.optional),
        tukui_project_folders: l.toc.tukui_project_folders(),
        saved_variables: l.toc.saved_variables.clone(),
    }
}

/// The TOC `target`'s client loads from its AddOns folder `folder` (both found ignoring
/// case, as Wine does), as [`inventory`] lists it: `None` when the folder is missing, is
/// a symlink (never read or followed) or cannot be read, or holds no TOC the client
/// loads. `info` reads an installed addon's own folder this way, and `status` each
/// unmanaged folder's at [`Depth::Classes`], to count what adoption identifies
/// (omad-3oru).
pub fn folder_toc(target: &Target, folder: &FolderName) -> Option<TocSummary> {
    let loaded = folder_loaded(target, folder)?;
    Some(summary(&loaded, &target.rules))
}

/// What the TOC [`folder_toc`] finds requires on `target`'s client (`## Dependencies`,
/// `## RequiredDeps`, conditional variants evaluated); nothing where it finds none. The
/// planner reads an installed addon's requirements this way when a folder comes under
/// another record (omad-mia5g).
pub fn folder_requires(target: &Target, folder: &FolderName) -> Vec<FolderName> {
    folder_loaded(target, folder)
        .map(|loaded| loaded.toc.dependencies_for(&target.rules).required)
        .unwrap_or_default()
}

/// The TOC `target`'s client loads from its AddOns folder `folder`, under the rules of
/// [`folder_toc`].
fn folder_loaded(target: &Target, folder: &FolderName) -> Option<LoadedToc> {
    let path = find_path(
        &target.client_dir,
        &["Interface", "AddOns", folder.as_str()],
    )?;
    if !std::fs::symlink_metadata(&path).ok()?.is_dir() {
        return None;
    }
    let view = DiskFolder::new(&path).ok()?;
    loaded_toc(&view, &target.rules).ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the planner reads for an addon already installed: the required lines of the
    /// TOC the client loads, found ignoring case; a folder that is not there, or that
    /// loads no TOC, requires nothing.
    #[test]
    fn a_folder_on_disk_requires_what_its_loaded_toc_does() {
        let dir = tempfile::tempdir().unwrap();
        let client = dir.path().join("_retail_");
        let addons = client.join("Interface/AddOns");
        let toc = "## Interface: 120105\n## Dependencies: BigWigs, Ace3\n## OptionalDeps: Masque\n";
        std::fs::create_dir_all(addons.join("LittleWigs")).unwrap();
        std::fs::write(addons.join("LittleWigs/LittleWigs.toc"), toc).unwrap();
        std::fs::create_dir_all(addons.join("NoToc")).unwrap();
        let target = crate::engine::testing::target(&client);
        let requires = |folder: &str| -> Vec<String> {
            folder_requires(&target, &FolderName::new(folder).unwrap())
                .iter()
                .map(|f| f.as_str().to_owned())
                .collect()
        };
        assert_eq!(requires("littlewigs"), ["BigWigs", "Ace3"]);
        assert_eq!(requires("NoToc"), [] as [&str; 0]);
        assert_eq!(requires("Absent"), [] as [&str; 0]);
    }

    /// The inventory of the client in `client`, with no record.
    fn read(client: &Path) -> Result<Inventory> {
        let target = crate::engine::testing::target(client);
        inventory(&target, None, &RulesTable::builtin(), Depth::Classes)
    }

    /// A link whose destination is gone is not a permission problem: the error names the
    /// link and where it points, its fix is about that place, and nothing is made there.
    #[test]
    fn an_addons_link_that_leads_nowhere_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let client = dir.path().join("_retail_");
        std::fs::create_dir_all(client.join("Interface")).unwrap();
        let link = client.join("Interface/AddOns");
        let nowhere = dir.path().join("unmounted/AddOns");
        std::os::unix::fs::symlink(&nowhere, &link).unwrap();

        let err = read(&client).unwrap_err();
        assert_eq!(err.code, ErrorCode::Io);
        let (link_text, to) = (link.display().to_string(), nowhere.display().to_string());
        assert_eq!(
            err.message,
            format!("{link_text} is a link that leads nowhere: {to} is not there")
        );
        assert_eq!(
            err.fix,
            Suggestion::text(format!(
                "restore or mount {to}, or make {link_text} a real directory"
            ))
        );
        assert_eq!(err.details, serde_json::json!({ "path": link_text }));
        assert!(!nowhere.exists(), "nothing is created behind the link");

        // Once what it points to is back, the same read lists it.
        std::fs::create_dir_all(nowhere.join("Foo")).unwrap();
        let inv = read(&client).unwrap();
        assert_eq!(inv.folders.len(), 1);
        assert!(!inv.addons_dir_missing);
    }

    /// Every other failure keeps the wording about permissions: a directory this user may
    /// not list, and a link to one.
    #[test]
    fn an_addons_directory_that_cannot_be_listed_keeps_the_permission_wording() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("_retail_");
        let held = own.join("Interface/AddOns");
        std::fs::create_dir_all(&held).unwrap();
        let linked = dir.path().join("_classic_");
        std::fs::create_dir_all(linked.join("Interface")).unwrap();
        std::os::unix::fs::symlink(&held, linked.join("Interface/AddOns")).unwrap();
        let mode = |mode| std::fs::set_permissions(&held, std::fs::Permissions::from_mode(mode));
        mode(0o000).unwrap();
        // Root lists it anyway: the case cannot be made.
        if std::fs::read_dir(&held).is_ok() {
            mode(0o755).unwrap();
            return;
        }

        for client in [&own, &linked] {
            let addons = client.join("Interface/AddOns").display().to_string();
            let err = read(client).unwrap_err();
            assert_eq!(err.code, ErrorCode::Io);
            assert!(
                err.message.starts_with(&addons) && err.message.contains("Permission denied"),
                "{}",
                err.message
            );
            assert_eq!(
                err.fix,
                Suggestion::text(format!("check the permissions of {addons}"))
            );
        }
        mode(0o755).unwrap();
    }

    /// A folder on the way to `Interface/AddOns` that cannot be listed is not an `AddOns`
    /// that does not exist yet: the error names that folder, as it does for `AddOns`
    /// itself. A folder that lists and does not hold the next one still reads as "not
    /// there yet", and so does a client folder that is gone.
    #[test]
    fn an_interface_link_that_leads_nowhere_is_not_a_missing_addons_folder() {
        let dir = tempfile::tempdir().unwrap();
        // Never launched: no `Interface`, then an `Interface` holding no `AddOns`.
        let fresh = dir.path().join("_classic_");
        std::fs::create_dir_all(&fresh).unwrap();
        assert!(read(&fresh).unwrap().addons_dir_missing);
        std::fs::create_dir_all(fresh.join("Interface")).unwrap();
        assert!(read(&fresh).unwrap().addons_dir_missing);
        // Gone altogether, or a link to nowhere itself: discovery's to report.
        assert!(read(&dir.path().join("_gone_")).unwrap().addons_dir_missing);
        let unmounted = dir.path().join("_classic_era_");
        std::os::unix::fs::symlink(dir.path().join("unmounted/era"), &unmounted).unwrap();
        assert!(read(&unmounted).unwrap().addons_dir_missing);

        let client = dir.path().join("_retail_");
        std::fs::create_dir_all(&client).unwrap();
        let link = client.join("Interface");
        let nowhere = dir.path().join("unmounted/Interface");
        std::os::unix::fs::symlink(&nowhere, &link).unwrap();

        let err = read(&client).unwrap_err();
        assert_eq!(err.code, ErrorCode::Io);
        let (link_text, to) = (link.display().to_string(), nowhere.display().to_string());
        assert_eq!(
            err.message,
            format!("{link_text} is a link that leads nowhere: {to} is not there")
        );
        assert_eq!(
            err.fix,
            Suggestion::text(format!(
                "restore or mount {to}, or make {link_text} a real directory"
            ))
        );
        assert_eq!(err.details, serde_json::json!({ "path": link_text }));
        assert!(!nowhere.exists(), "nothing is created behind the link");

        // Once what it points to is back, the same read lists its `AddOns`; with no
        // `AddOns` there, it is the folder a first install makes.
        std::fs::create_dir_all(&nowhere).unwrap();
        assert!(read(&client).unwrap().addons_dir_missing);
        std::fs::create_dir_all(nowhere.join("AddOns/Foo")).unwrap();
        let inv = read(&client).unwrap();
        assert_eq!(inv.folders.len(), 1);
        assert!(!inv.addons_dir_missing);
    }

    /// `Interface`, or the client folder, that this user may not enter: the same failure
    /// in the permission wording, naming that folder.
    #[test]
    fn a_folder_on_the_way_that_cannot_be_entered_keeps_the_permission_wording() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let client = dir.path().join("_retail_");
        std::fs::create_dir_all(client.join("Interface/AddOns/Foo")).unwrap();
        for locked in [client.join("Interface"), client.clone()] {
            let mode =
                |mode| std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(mode));
            mode(0o000).unwrap();
            // Root enters it anyway: the case cannot be made.
            if std::fs::read_dir(&locked).is_ok() {
                mode(0o755).unwrap();
                return;
            }
            let answer = read(&client);
            mode(0o755).unwrap();
            let err = answer.unwrap_err();
            let path = locked.display().to_string();
            assert_eq!(err.code, ErrorCode::Io);
            assert!(
                err.message.starts_with(&format!("{path}: "))
                    && err.message.contains("Permission denied"),
                "{}",
                err.message
            );
            assert_eq!(
                err.fix,
                Suggestion::text(format!("check the permissions of {path}"))
            );
            assert_eq!(err.details, serde_json::json!({ "path": path }));
        }
        // Entered again, it lists.
        assert_eq!(read(&client).unwrap().folders.len(), 1);
    }

    #[test]
    fn counts_per_class() {
        let entry = |class| FolderEntry {
            name: "x".into(),
            key: "x".into(),
            class,
            owners: Vec::new(),
            case_duplicate: false,
            ownership_conflict: false,
            unreadable: false,
            toc: None,
            verdict: None,
            link_target: None,
            owned_on: Vec::new(),
        };
        let counts = Counts::of(&[
            entry(FolderClass::Protected),
            entry(FolderClass::Protected),
            entry(FolderClass::Managed),
            entry(FolderClass::Shared),
            entry(FolderClass::Linked),
            entry(FolderClass::Unmanaged),
            entry(FolderClass::Invalid),
        ]);
        assert_eq!(
            counts,
            Counts {
                protected: 2,
                managed: 1,
                shared: 1,
                linked: 1,
                unmanaged: 1,
                invalid: 1
            }
        );
    }
}
