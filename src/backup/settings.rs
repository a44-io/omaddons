//! Whose settings a backup holds (omad-8c50i.61): the one matcher that says which
//! addon folders' SavedVariables files a manifest holds, used by restore planning,
//! `backup restore --addon`'s name resolution and `backup list -v`'s `settings`, so all
//! three count the same files.
//!
//! A SavedVariables file is `<Folder>.lua` or `<Folder>.lua.bak` (any case) where the
//! game reads them: `Account/<account>/SavedVariables/` (account-wide) or
//! `Account/<account>/<realm>/<character>/SavedVariables/` (per character), `Account`
//! and `SavedVariables` in any case. Blizzard's own `SavedVariables.lua` is never one.
//!
//! A manifest lists every entry under `WTF/`, so reading one is costly, and what it holds
//! never changes for the life of its backup id (`backup verify` adds hashes, never
//! paths). `<cache>/omaddons/backup_settings.json` ([`HeldFile`]) keeps each backup's
//! held folders with the manifest's size and mtime when it was read; an entry counts only
//! while they still hold. A capture writes its own entry ([`record`]); `backup list -v`
//! fills what is missing or stale and drops the ids of a client it listed that are gone
//! ([`Held`]). Derived and best effort, like the inventory projection: no lock (two
//! writers can only lose each other's entries, never write a wrong one), a failed write
//! or an unreadable file changes no answer, a file a newer omaddons wrote is read and
//! never written, and nothing rings the doorbell: `status --cached` never reads it.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::Instant;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{BackupRef, EntryKind, Manifest};
use crate::error::Result;
use crate::fsx::{Content, Op, ScopeTable, WriteSession, Writer, ensure_dir_all, mutate};
use crate::model::{BackupId, FolderName, TargetKey};
use crate::output::trace;
use crate::state::paths::Paths;
use crate::state::store::{self, SchemaVersion, VersionStatus, Versioned};

/// The suffixes of a folder's SavedVariables files, the longer first.
const SUFFIXES: [&str; 2] = [".lua.bak", ".lua"];

/// Blizzard's own file's folder key: never an addon's.
const BLIZZARD_OWN: &str = "savedvariables";

/// The file name of `path` (relative to `WTF/`) when it is a SavedVariables file where
/// the game keeps them: `Account/<account>/SavedVariables/<file>` or
/// `Account/<account>/<realm>/<character>/SavedVariables/<file>` (`Account` and
/// `SavedVariables` in any case).
pub(crate) fn sv_file_name(path: &str) -> Option<&str> {
    let parts: Vec<&str> = path.split('/').collect();
    let sv = |name: &str| name.eq_ignore_ascii_case("SavedVariables");
    let shaped = match parts.as_slice() {
        [account, _, dir, _] => account.eq_ignore_ascii_case("Account") && sv(dir),
        [account, _, realm, _, dir, _] => {
            account.eq_ignore_ascii_case("Account") && !sv(realm) && sv(dir)
        }
        _ => false,
    };
    shaped
        .then(|| parts.last().copied())
        .flatten()
        .filter(|name| !name.is_empty())
}

/// The folder a SavedVariables file `name` (`<Folder>.lua[.bak]`, any case) belongs to,
/// spelled as the file is; `None` for any other name, Blizzard's own file, or a stem no
/// folder can be called.
pub(crate) fn folder_of(name: &str) -> Option<FolderName> {
    let lower = name.to_ascii_lowercase();
    let stem = SUFFIXES
        .into_iter()
        .find_map(|suffix| lower.strip_suffix(suffix).map(str::len))?;
    let folder = name.get(..stem).and_then(|s| FolderName::new(s).ok())?;
    (folder.key() != BLIZZARD_OWN).then_some(folder)
}

/// The folders whose SavedVariables files `manifest` holds where the game reads them, by
/// lowercase key, each spelled as its first file is.
pub(crate) fn held_folders(manifest: &Manifest) -> BTreeMap<String, FolderName> {
    let mut folders = BTreeMap::new();
    for entry in manifest
        .entries
        .iter()
        .filter(|e| e.kind == EntryKind::File)
    {
        let Some(folder) = sv_file_name(&entry.path).and_then(folder_of) else {
            continue;
        };
        folders.entry(folder.key().to_owned()).or_insert(folder);
    }
    folders
}

/// Which addon (its index) and folder a SavedVariables file name (`<Folder>.lua[.bak]`,
/// any case) belongs to; the first addon that names the folder wins. Blizzard's own
/// `SavedVariables.lua` is never one.
pub(crate) struct Owners<'a>(BTreeMap<String, (usize, &'a FolderName)>);

impl<'a> Owners<'a> {
    /// The owners of `addons`' folders, each addon its folders, by index.
    pub(crate) fn new<I>(addons: I) -> Self
    where
        I: IntoIterator<Item = &'a [FolderName]>,
    {
        let mut owners = BTreeMap::new();
        for (at, folders) in addons.into_iter().enumerate() {
            for folder in folders {
                for suffix in SUFFIXES {
                    let name = format!("{}{suffix}", folder.as_str()).to_ascii_lowercase();
                    owners.entry(name).or_insert((at, folder));
                }
            }
        }
        for suffix in SUFFIXES {
            owners.remove(&format!("{BLIZZARD_OWN}{suffix}"));
        }
        Self(owners)
    }

    /// The addon (its index) and folder `name` belongs to.
    pub(crate) fn of(&self, name: &str) -> Option<(usize, FolderName)> {
        self.0
            .get(&name.to_ascii_lowercase())
            .map(|(at, folder)| (*at, (*folder).clone()))
    }
}

/// A manifest's size and mtime, as listing stats it: a cache entry counts only while
/// they are the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ManifestStamp {
    pub bytes: u64,
    pub mtime_ns: i64,
}

impl ManifestStamp {
    pub fn of(meta: &std::fs::Metadata) -> Self {
        Self {
            bytes: meta.len(),
            mtime_ns: meta
                .mtime()
                .saturating_mul(1_000_000_000)
                .saturating_add(meta.mtime_nsec()),
        }
    }
}

/// `<cache>/omaddons/backup_settings.json`: per target, the folders whose SavedVariables
/// each backup holds, read from its manifest once.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HeldFile {
    #[serde(default)]
    pub targets: BTreeMap<TargetKey, BTreeMap<BackupId, HeldEntry>>,
}

impl Versioned for HeldFile {
    const KIND: &'static str = "backup_settings";
    const CURRENT: SchemaVersion = SchemaVersion::new(1, 0);
}

/// One backup's held folders, and the manifest they were read from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HeldEntry {
    /// The manifest's size when it was read.
    pub manifest_bytes: u64,
    /// The manifest's mtime when it was read, in nanoseconds since the epoch.
    pub manifest_mtime_ns: i64,
    /// [`held_folders`] of it, by key order.
    pub folders: Vec<FolderName>,
}

impl HeldEntry {
    fn new(stamp: ManifestStamp, folders: &BTreeMap<String, FolderName>) -> Self {
        Self {
            manifest_bytes: stamp.bytes,
            manifest_mtime_ns: stamp.mtime_ns,
            folders: folders.values().cloned().collect(),
        }
    }

    fn holds(&self, stamp: ManifestStamp) -> bool {
        self.manifest_bytes == stamp.bytes && self.manifest_mtime_ns == stamp.mtime_ns
    }

    fn folders(&self) -> BTreeMap<String, FolderName> {
        self.folders
            .iter()
            .map(|f| (f.key().to_owned(), f.clone()))
            .collect()
    }
}

/// One listing's use of the cache: loaded once, filled as backups are listed, written
/// once at the end ([`Held::write`]).
#[derive(Debug, Default)]
pub struct Held {
    /// As loaded.
    file: HeldFile,
    /// A newer omaddons wrote it: read, never written.
    newer: bool,
    /// The entries this run read from manifests.
    fresh: BTreeMap<TargetKey, BTreeMap<BackupId, HeldEntry>>,
    /// The clients this run listed in full: every backup id each has.
    listed: BTreeMap<TargetKey, BTreeSet<BackupId>>,
}

impl Held {
    pub fn load(paths: &Paths) -> Self {
        let (file, newer) = load(paths);
        Self {
            file,
            newer,
            ..Self::default()
        }
    }

    /// The folders `backup` (of the target `key`, when registered) holds SavedVariables
    /// of: its cache entry while the manifest's stamp is the one it was read at, else read
    /// from its manifest (and kept for the write). `None` when the manifest cannot be read.
    pub fn of(
        &mut self,
        key: Option<&TargetKey>,
        backup: &BackupRef,
    ) -> Option<BTreeMap<String, FolderName>> {
        let id = backup.id;
        let Some(stamp) = backup.manifest_stamp else {
            trace::emit(|| format!("backup settings: {id} manifest unreadable (not a file)"));
            return None;
        };
        let known = key.and_then(|key| {
            self.fresh
                .get(key)
                .and_then(|entries| entries.get(&id))
                .or_else(|| self.file.targets.get(key).and_then(|e| e.get(&id)))
        });
        if let Some(entry) = known.filter(|entry| entry.holds(stamp)) {
            trace::emit(|| format!("backup settings: {id} from the cache"));
            return Some(entry.folders());
        }
        let started = Instant::now();
        let path = backup.dir.join("manifest.json");
        let manifest = match std::fs::read(&path) {
            Ok(bytes) => {
                store::load_bytes::<Manifest>(&path, &bytes).map_err(|_| "undecodable".to_owned())
            }
            Err(err) => Err(err.kind().to_string()),
        };
        let manifest = match manifest {
            Ok(loaded) => loaded.value,
            Err(why) => {
                trace::emit(|| format!("backup settings: {id} manifest unreadable ({why})"));
                return None;
            }
        };
        let held = held_folders(&manifest);
        trace::emit(|| {
            format!(
                "backup settings: {id} read from its manifest ({} entries, {} ms)",
                manifest.entries.len(),
                started.elapsed().as_millis()
            )
        });
        if let Some(key) = key {
            self.fresh
                .entry(*key)
                .or_default()
                .insert(id, HeldEntry::new(stamp, &held));
        }
        Some(held)
    }

    /// Every backup `key` has is among `ids`: the write drops its entries of any other.
    pub fn listed(&mut self, key: TargetKey, ids: impl IntoIterator<Item = BackupId>) {
        self.listed.entry(key).or_default().extend(ids);
    }

    /// Writes what this run learned, merged into the file as it is now (another writer's
    /// entries since the load are kept), when that changes it. Best effort: a failure is
    /// a trace line, never an error.
    pub fn write(self, paths: &Paths) {
        if self.fresh.is_empty() && self.listed.is_empty() {
            return;
        }
        if self.newer {
            trace::emit(|| "backup settings: not written (a newer omaddons wrote it)".to_owned());
            return;
        }
        let (mut file, newer) = load(paths);
        if newer {
            trace::emit(|| "backup settings: not written (a newer omaddons wrote it)".to_owned());
            return;
        }
        let before = file.clone();
        for (key, ids) in &self.listed {
            if let Some(entries) = file.targets.get_mut(key) {
                entries.retain(|id, _| ids.contains(id));
            }
        }
        for (key, entries) in self.fresh {
            file.targets.entry(key).or_default().extend(entries);
        }
        file.targets.retain(|_, entries| !entries.is_empty());
        if file == before {
            return;
        }
        match save(paths, &file) {
            Ok(()) => trace::emit(|| {
                format!(
                    "backup settings: wrote {} entries for {} clients",
                    file.targets.values().map(BTreeMap::len).sum::<usize>(),
                    file.targets.len()
                )
            }),
            Err(err) => trace::emit(|| format!("backup settings: not written ({})", err.code)),
        }
    }
}

/// A capture published `id` (of the target `key`) in `dir` from `manifest`: its entry,
/// stamped with the published manifest's size and mtime, so no listing reads it again.
pub fn record(paths: &Paths, key: &TargetKey, id: BackupId, manifest: &Manifest, dir: &Path) {
    let stamp = match std::fs::symlink_metadata(dir.join("manifest.json")) {
        Ok(meta) if meta.is_file() => ManifestStamp::of(&meta),
        _ => {
            trace::emit(|| {
                format!("backup settings: {id} not recorded (its manifest is not a file)")
            });
            return;
        }
    };
    let mut held = Held::load(paths);
    held.fresh
        .entry(*key)
        .or_default()
        .insert(id, HeldEntry::new(stamp, &held_folders(manifest)));
    held.write(paths);
}

/// The file, and whether a newer omaddons wrote it; empty when missing or unreadable.
fn load(paths: &Paths) -> (HeldFile, bool) {
    let path = paths.backup_settings();
    match store::load::<HeldFile>(&path) {
        Ok(Some(loaded)) => (loaded.value, loaded.status == VersionStatus::Newer),
        Ok(None) => (HeldFile::default(), false),
        Err(_) => (HeldFile::default(), store::newer_on_disk::<HeldFile>(&path)),
    }
}

fn save(paths: &Paths, file: &HeldFile) -> Result<()> {
    let json = store::encode(file)?;
    let scopes = ScopeTable::new(paths, &[], None)?;
    let mut s = WriteSession::untracked(Writer::Derived, &scopes, "backup-settings");
    ensure_dir_all(&mut s, paths.cache_dir())?;
    let op = Op::WriteFile {
        content: Content::Bytes(&json),
        mode: Some(0o644),
    };
    mutate(&mut s, &paths.backup_settings(), op)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::ManifestEntry;

    fn entry(path: &str, kind: EntryKind) -> ManifestEntry {
        ManifestEntry {
            path: path.to_owned(),
            kind,
            size: 1,
            mode: 0o644,
            mtime_ns: 0,
            link: None,
            sha256: None,
        }
    }

    fn manifest(paths: &[&str]) -> Manifest {
        Manifest {
            entries: paths.iter().map(|p| entry(p, EntryKind::File)).collect(),
        }
    }

    fn held(paths: &[&str]) -> Vec<String> {
        held_folders(&manifest(paths))
            .values()
            .map(|f| f.as_str().to_owned())
            .collect()
    }

    #[test]
    fn the_matcher_finds_a_folder_only_where_the_game_reads_its_settings() {
        // (case, paths, the folders held, spelled as their first file is)
        let cases: &[(&str, &[&str], &[&str])] = &[
            (
                "account_wide",
                &["Account/A/SavedVariables/WeakAuras.lua"],
                &["WeakAuras"],
            ),
            (
                "per_character",
                &["Account/A/Realm/Char/SavedVariables/WeakAuras.lua"],
                &["WeakAuras"],
            ),
            (
                "bak_file",
                &["Account/A/SavedVariables/WeakAuras.lua.bak"],
                &["WeakAuras"],
            ),
            (
                "mixed_case_dirs",
                &["account/A/savedvariables/Foo.LUA"],
                &["Foo"],
            ),
            (
                "bang_folder",
                &["Account/A/SavedVariables/!BugGrabber.lua"],
                &["!BugGrabber"],
            ),
            (
                "blizzard_own",
                &[
                    "Account/A/SavedVariables/SavedVariables.lua",
                    "Account/A/SavedVariables/SavedVariables.lua.bak",
                    "Account/A/Realm/Char/SavedVariables/savedvariables.LUA",
                ],
                &[],
            ),
            (
                "deeper_dir",
                &["Account/A/Backup/SavedVariables/X.lua"],
                &[],
            ),
            ("bare_savedvariables", &["SavedVariables/X.lua"], &[]),
            (
                "realm_named_savedvariables",
                &["Account/A/SavedVariables/Char/SavedVariables/X.lua"],
                &[],
            ),
            ("not_account", &["Accounts/A/SavedVariables/X.lua"], &[]),
            ("not_lua", &["Account/A/SavedVariables/Foo.txt"], &[]),
            ("lua_only", &["Account/A/SavedVariables/.lua"], &[]),
            (
                "invalid_folder_name",
                &["Account/A/SavedVariables/.Hidden.lua"],
                &[],
            ),
            (
                "two_spellings",
                &[
                    "Account/A/SavedVariables/Foo.lua",
                    "Account/A/R/C/SavedVariables/foo.lua",
                ],
                &["Foo"],
            ),
            (
                "several",
                &[
                    "Account/A/SavedVariables/Details.lua",
                    "Account/A/SavedVariables/Blizzard_CombatLog.lua",
                    "Account/A/R/C/SavedVariables/WeakAuras.lua.bak",
                    "Account/A/SavedVariables/config-cache.wtf",
                    "Config.wtf",
                ],
                &["Blizzard_CombatLog", "Details", "WeakAuras"],
            ),
        ];
        for (case, paths, want) in cases {
            assert_eq!(held(paths), *want, "{case}");
        }
    }

    #[test]
    fn only_files_count() {
        // (case, kind, held)
        let cases = [
            ("file", EntryKind::File, true),
            ("dir", EntryKind::Dir, false),
            ("symlink", EntryKind::Symlink, false),
        ];
        for (case, kind, want) in cases {
            let m = Manifest {
                entries: vec![entry("Account/A/SavedVariables/Foo.lua", kind)],
            };
            assert_eq!(!held_folders(&m).is_empty(), want, "{case}");
        }
    }

    #[test]
    fn owners_map_each_file_name_to_its_first_addon() {
        let folder = |name: &str| FolderName::new(name).unwrap();
        let first = [folder("WeakAuras"), folder("WeakAurasOptions")];
        let second = [folder("weakauras"), folder("SavedVariables")];
        let owners = Owners::new([first.as_slice(), second.as_slice()]);
        // (case, file name, owner index and folder)
        let cases = [
            ("lua", "WeakAuras.lua", Some((0, "WeakAuras"))),
            (
                "bak, any case",
                "WEAKAURASOPTIONS.LUA.BAK",
                Some((0, "WeakAurasOptions")),
            ),
            (
                "the first addon wins",
                "weakauras.lua",
                Some((0, "WeakAuras")),
            ),
            ("blizzard_own", "SavedVariables.lua", None),
            ("unowned", "Details.lua", None),
        ];
        for (case, name, want) in cases {
            let got = owners.of(name);
            assert_eq!(
                got.as_ref().map(|(at, f)| (*at, f.as_str())),
                want,
                "{case}"
            );
        }
    }

    // The cache.

    fn paths_in(root: &Path) -> Paths {
        Paths::with_roots(
            root,
            root.join(".config"),
            root.join(".local/state"),
            root.join(".cache"),
        )
    }

    /// The account-wide SavedVariables files of `folders`, as a manifest's paths.
    fn sv(folders: &[&str]) -> Vec<String> {
        folders
            .iter()
            .map(|f| format!("Account/A/SavedVariables/{f}.lua"))
            .collect()
    }

    /// A backup under `root` whose manifest holds `files`, stamped as listing stats it.
    fn backup(root: &Path, files: &[String]) -> BackupRef {
        let id = BackupId::new();
        let dir = root.join("backups").join(id.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        let paths: Vec<&str> = files.iter().map(String::as_str).collect();
        let path = dir.join("manifest.json");
        std::fs::write(&path, store::encode(&manifest(&paths)).unwrap()).unwrap();
        let manifest_stamp = Some(ManifestStamp::of(&std::fs::metadata(&path).unwrap()));
        BackupRef {
            id,
            meta: None,
            dir,
            restorable: true,
            qualifying: false,
            busy: false,
            manifest_stamp,
        }
    }

    fn names(folders: &BTreeMap<String, FolderName>) -> Vec<&str> {
        folders.values().map(FolderName::as_str).collect()
    }

    /// What `backup_settings.json` holds, by target and id: each entry's folders.
    fn on_disk(paths: &Paths) -> BTreeMap<TargetKey, BTreeMap<BackupId, Vec<String>>> {
        let (file, _) = load(paths);
        file.targets
            .into_iter()
            .map(|(key, entries)| {
                let entries = entries
                    .into_iter()
                    .map(|(id, e)| {
                        (
                            id,
                            e.folders.iter().map(|f| f.as_str().to_owned()).collect(),
                        )
                    })
                    .collect();
                (key, entries)
            })
            .collect()
    }

    /// A cache file that says `b` (of `key`) holds `folders`, at `stamp`.
    fn plant(paths: &Paths, key: TargetKey, b: &BackupRef, stamp: ManifestStamp, folders: &[&str]) {
        let held: BTreeMap<String, FolderName> = folders
            .iter()
            .map(|f| (f.to_ascii_lowercase(), FolderName::new(f).unwrap()))
            .collect();
        let mut file = HeldFile::default();
        file.targets
            .entry(key)
            .or_default()
            .insert(b.id, HeldEntry::new(stamp, &held));
        save(paths, &file).unwrap();
    }

    /// One listing of `backups` (of `key`): their held folders, then the write.
    fn list(paths: &Paths, key: TargetKey, backups: &[&BackupRef]) -> Vec<Option<Vec<String>>> {
        let mut held = Held::load(paths);
        let got = backups
            .iter()
            .map(|b| {
                held.of(Some(&key), b)
                    .map(|f| names(&f).into_iter().map(str::to_owned).collect())
            })
            .collect();
        held.listed(key, backups.iter().map(|b| b.id));
        held.write(paths);
        got
    }

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| (*n).to_owned()).collect()
    }

    #[test]
    fn fills_a_new_id() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths_in(root.path());
        let key = TargetKey::new();
        let b = backup(root.path(), &sv(&["WeakAuras", "Details"]));
        let (got, lines) = trace::capture(|| list(&paths, key, &[&b]));
        assert_eq!(got, [Some(strings(&["Details", "WeakAuras"]))]);
        assert!(
            lines[0].starts_with(&format!(
                "backup settings: {} read from its manifest (2 entries, ",
                b.id
            )),
            "{lines:?}"
        );
        assert_eq!(lines[1], "backup settings: wrote 1 entries for 1 clients");
        let root_text = root.path().display().to_string();
        assert!(
            !lines.iter().any(|l| l.contains(&root_text)),
            "no path: {lines:?}"
        );
        let (file, _) = load(&paths);
        let entry = &file.targets[&key][&b.id];
        assert_eq!(
            Some(ManifestStamp {
                bytes: entry.manifest_bytes,
                mtime_ns: entry.manifest_mtime_ns
            }),
            b.manifest_stamp
        );
        // The second listing reads no manifest and writes nothing.
        let (again, lines) = trace::capture(|| list(&paths, key, &[&b]));
        assert_eq!(again, got);
        assert_eq!(lines, [format!("backup settings: {} from the cache", b.id)]);
    }

    /// An entry counts while the manifest's stamp is the one it was read at: the planted
    /// entry's folders (which the manifest does not hold) prove which was used.
    #[test]
    fn an_entry_counts_while_its_stamp_holds() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths_in(root.path());
        let key = TargetKey::new();
        let b = backup(root.path(), &sv(&["WeakAuras"]));
        let stamp = b.manifest_stamp.unwrap();
        // (case, the planted entry's stamp, the cache used)
        let cases = [
            ("keeps_a_known_id_with_the_same_stamp", stamp, true),
            (
                "rereads_when_mtime_changes",
                ManifestStamp {
                    mtime_ns: stamp.mtime_ns - 1,
                    ..stamp
                },
                false,
            ),
            (
                "rereads_when_size_changes",
                ManifestStamp {
                    bytes: stamp.bytes + 1,
                    ..stamp
                },
                false,
            ),
        ];
        for (case, planted, cached) in cases {
            plant(&paths, key, &b, planted, &["Planted"]);
            let got = list(&paths, key, &[&b]);
            let want = if cached { "Planted" } else { "WeakAuras" };
            assert_eq!(got, [Some(strings(&[want]))], "{case}");
            // A stale entry is replaced by what was read, at the true stamp.
            let (file, _) = load(&paths);
            let entry = &file.targets[&key][&b.id];
            assert_eq!(
                (
                    entry.manifest_bytes,
                    entry.manifest_mtime_ns,
                    entry.folders[0].as_str()
                ),
                if cached {
                    (planted.bytes, planted.mtime_ns, "Planted")
                } else {
                    (stamp.bytes, stamp.mtime_ns, "WeakAuras")
                },
                "{case}"
            );
        }
    }

    #[test]
    fn drops_gone_ids_of_a_listed_client_and_keeps_other_clients_entries() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths_in(root.path());
        let (mine, other) = (TargetKey::new(), TargetKey::new());
        let kept = backup(root.path(), &sv(&["Kept"]));
        let gone = backup(root.path(), &sv(&["Gone"]));
        let theirs = backup(root.path(), &sv(&["Theirs"]));
        list(&paths, mine, &[&kept, &gone]);
        list(&paths, other, &[&theirs]);
        list(&paths, mine, &[&kept]);
        let disk = on_disk(&paths);
        assert_eq!(
            disk,
            BTreeMap::from([
                (mine, BTreeMap::from([(kept.id, strings(&["Kept"]))])),
                (other, BTreeMap::from([(theirs.id, strings(&["Theirs"]))])),
            ])
        );
        // A client with none left is dropped from the file.
        list(&paths, other, &[]);
        assert_eq!(on_disk(&paths).keys().collect::<Vec<_>>(), [&mine]);
    }

    #[test]
    fn unreadable_manifest_not_cached() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths_in(root.path());
        let key = TargetKey::new();
        let b = backup(root.path(), &sv(&["WeakAuras"]));
        std::fs::write(b.dir.join("manifest.json"), "{ not json").unwrap();
        let undecodable = BackupRef {
            manifest_stamp: Some(ManifestStamp::of(
                &std::fs::metadata(b.dir.join("manifest.json")).unwrap(),
            )),
            ..b.clone()
        };
        let (got, lines) = trace::capture(|| list(&paths, key, &[&undecodable]));
        assert_eq!(got, [None]);
        assert_eq!(
            lines,
            [format!(
                "backup settings: {} manifest unreadable (undecodable)",
                b.id
            )]
        );
        let not_a_file = BackupRef {
            manifest_stamp: None,
            ..b.clone()
        };
        let (got, lines) = trace::capture(|| list(&paths, key, &[&not_a_file]));
        assert_eq!(got, [None]);
        assert_eq!(
            lines,
            [format!(
                "backup settings: {} manifest unreadable (not a file)",
                b.id
            )]
        );
        std::fs::remove_file(b.dir.join("manifest.json")).unwrap();
        let (got, lines) = trace::capture(|| list(&paths, key, &[&undecodable]));
        assert_eq!(got, [None]);
        assert_eq!(
            lines,
            [format!(
                "backup settings: {} manifest unreadable (entity not found)",
                b.id
            )]
        );
        assert!(!paths.backup_settings().exists(), "nothing to write");
    }

    #[test]
    fn corrupt_file_ignored() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths_in(root.path());
        let key = TargetKey::new();
        let b = backup(root.path(), &sv(&["WeakAuras"]));
        std::fs::create_dir_all(paths.cache_dir()).unwrap();
        std::fs::write(paths.backup_settings(), "{ not json").unwrap();
        assert_eq!(list(&paths, key, &[&b]), [Some(strings(&["WeakAuras"]))]);
        assert_eq!(on_disk(&paths)[&key][&b.id], strings(&["WeakAuras"]));
    }

    #[test]
    fn newer_version_read_never_written() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths_in(root.path());
        let key = TargetKey::new();
        let b = backup(root.path(), &sv(&["WeakAuras"]));
        let fresh = backup(root.path(), &sv(&["Details"]));
        plant(&paths, key, &b, b.manifest_stamp.unwrap(), &["Planted"]);
        let text = std::fs::read_to_string(paths.backup_settings())
            .unwrap()
            .replacen("\"1.0\"", "\"1.9\"", 1);
        std::fs::write(paths.backup_settings(), &text).unwrap();
        let (got, lines) = trace::capture(|| list(&paths, key, &[&b, &fresh]));
        assert_eq!(
            got,
            [Some(strings(&["Planted"])), Some(strings(&["Details"]))]
        );
        assert_eq!(
            lines.last().map(String::as_str),
            Some("backup settings: not written (a newer omaddons wrote it)")
        );
        assert_eq!(
            std::fs::read_to_string(paths.backup_settings()).unwrap(),
            text
        );
        // A capture's entry is not written either.
        record(&paths, &key, fresh.id, &manifest(&[]), &fresh.dir);
        assert_eq!(
            std::fs::read_to_string(paths.backup_settings()).unwrap(),
            text
        );
    }

    /// The write merges into the file as it is then: an entry a capture wrote after this
    /// listing loaded the file is kept.
    #[test]
    fn merge_keeps_an_entry_written_since_load() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths_in(root.path());
        let key = TargetKey::new();
        let listed = backup(root.path(), &sv(&["WeakAuras"]));
        let captured = backup(root.path(), &sv(&["Details"]));
        let mut held = Held::load(&paths);
        assert!(held.of(Some(&key), &listed).is_some());
        let details = sv(&["Details"]);
        let details: Vec<&str> = details.iter().map(String::as_str).collect();
        record(
            &paths,
            &key,
            captured.id,
            &manifest(&details),
            &captured.dir,
        );
        held.write(&paths);
        assert_eq!(
            on_disk(&paths)[&key],
            BTreeMap::from([
                (listed.id, strings(&["WeakAuras"])),
                (captured.id, strings(&["Details"])),
            ])
        );
        // The capture's entry is stamped as the published manifest is: no listing reads it.
        let (got, lines) = trace::capture(|| list(&paths, key, &[&listed, &captured]));
        assert_eq!(got[1], Some(strings(&["Details"])));
        assert!(
            lines.iter().all(|l| l.ends_with("from the cache")),
            "{lines:?}"
        );
    }

    /// Without a registered key nothing is kept: the folders are read every time.
    #[test]
    fn an_unregistered_client_reads_and_keeps_nothing() {
        let root = tempfile::tempdir().unwrap();
        let paths = paths_in(root.path());
        let b = backup(root.path(), &sv(&["WeakAuras"]));
        let mut held = Held::load(&paths);
        assert_eq!(
            held.of(None, &b).as_ref().map(names),
            Some(vec!["WeakAuras"])
        );
        held.write(&paths);
        assert!(!paths.backup_settings().exists());
    }
}
