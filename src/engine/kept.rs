//! One addon's release as an earlier transaction's snapshot still holds it (design 7.4.1,
//! RG-81): where a rollback's files come from when their archive is neither in the blob
//! cache nor to be had again from its source.
//!
//! A transaction moves the folders it replaces into `Interface/.omaddons/snapshots/<tx>/`
//! and copies the client's record and files index into `<state>/omaddons/snapshots/<tx>/`.
//! Together they are a release: the record says which one, the index what its files were,
//! and the folders are the files. [`kept`] finds one addon's, and only a whole and
//! unchanged one: a folder that is gone, or one file that is not as it was installed, and
//! there is none, and undoing the whole transaction is what is left to offer.
//!
//! What is found installs as an archive does ([`Kept::candidate`]): its folders are copied
//! into the stage, the ordinary checks judge them, and the transaction has its own
//! snapshot and history line. Nothing here writes, and the snapshot stays as it was.
//! `rollback_tests.rs` tests it, through the engine.

use std::path::Path;

use super::inspect::{ArchiveLimits, Inspected, inspect_folders};
use super::retention::{snapshot_of, state_snapshot_of};
use crate::drift::{DriftMode, check_folder};
use crate::error::{Error, ErrorCode, Result, Suggestion};
use crate::fsx::TreeDigest;
use crate::model::{
    AddonRecord, Asset, AssetLocation, Candidate, Channel, InstalledRelease, KeptFolder,
    LeftOutFolder, RankReason, ReleaseKey, TargetKey, TxId,
};
use crate::rules::RulesTable;
use crate::state::files_index::FilesIndex;
use crate::state::paths::{ClientPaths, Paths};
use crate::state::records::TargetRecord;
use crate::state::store::{self, Versioned};

/// One addon's release in a transaction's snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// The transaction whose snapshot it is.
    pub tx: TxId,
    release_id: String,
    version: String,
    revision: Option<u32>,
    /// The folders of the release that its install left out, which the snapshot never
    /// held: the record a rollback writes keeps saying so.
    pub left_out: Vec<LeftOutFolder>,
    location: AssetLocation,
}

impl Kept {
    /// What the planner installs it from. Its rank is not recorded, as a cached
    /// archive's is not.
    pub fn candidate(&self, channel: Channel) -> Candidate {
        Candidate {
            release_id: self.release_id.clone(),
            version: self.version.clone(),
            channel,
            asset: Asset {
                filename: format!("the snapshot of {}", self.tx),
                location: self.location.clone(),
                size: None,
                expected_hash: None,
                flavors: Vec::new(),
                name_flavors: Vec::new(),
                nolib: false,
            },
            rank: RankReason::Unannotated,
            revision: self.revision,
        }
    }
}

/// `addon` at `release`, as the snapshot of `tx` holds it on the client `key` in
/// `client`: `None` unless the snapshot's record has the addon at that very release, one
/// its source names ([`ReleaseKey`]), and every folder of it is in the snapshot with the
/// files its index recorded, no more and no fewer. Stat first, as a drift check: a
/// folder moves into the snapshot with its times, so an untouched one is not read. Reads
/// only.
pub fn kept(
    paths: &Paths,
    client: &ClientPaths,
    key: &TargetKey,
    tx: &TxId,
    addon: &str,
    release: &InstalledRelease,
) -> Option<Kept> {
    let before: TargetRecord = snapshot_state(paths, tx, &paths.target_record(key))?;
    let addon = before.addons.get(&TargetRecord::addon_key(addon))?;
    if before.key != *key || !is_release(addon, release) {
        return None;
    }
    let index: FilesIndex = snapshot_state(paths, tx, &paths.files_index(key))?;
    let dir = snapshot_of(client, tx).join("AddOns");
    let folders = addon
        .folders
        .iter()
        .map(|folder| {
            let entry = index.folders.get(folder.key())?;
            // Its spelling on disk, and nothing else: it is joined to a path.
            if !entry.name.eq_ignore_ascii_case(folder.as_str()) {
                return None;
            }
            let at = index.recorded_at_ns(entry);
            let found = check_folder(&dir, folder, Some(entry), at, DriftMode::Stat).drift;
            let whole = found.present && found.indexed && found.changed == 0;
            (whole && is_real_dir(&dir.join(&entry.name))).then(|| KeptFolder {
                name: folder.clone(),
                spelled: entry.name.clone(),
                tree: entry.tree.clone(),
            })
        })
        .collect::<Option<Vec<_>>>()
        .filter(|folders| !folders.is_empty())?;
    Some(Kept {
        tx: *tx,
        release_id: addon.release_id.clone()?,
        version: addon.version.clone(),
        revision: addon.revision,
        left_out: addon.left_out.clone(),
        location: AssetLocation::Snapshot { dir, folders },
    })
}

/// Whether `addon`, as a snapshot recorded it, is at `release`, and that release is one
/// its source names.
fn is_release(addon: &AddonRecord, release: &InstalledRelease) -> bool {
    ReleaseKey::of_record(addon).is_some() && InstalledRelease::of(addon).same_artifact(release)
}

/// The copy of the state file `live` in `tx`'s state snapshot; `None` when it is absent or
/// cannot be read.
fn snapshot_state<T: Versioned>(paths: &Paths, tx: &TxId, live: &Path) -> Option<T> {
    let copy = state_snapshot_of(paths, tx).join(live.file_name()?);
    Some(store::load::<T>(&copy).ok().flatten()?.value)
}

/// A real directory, not a symlink to one.
fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// Inspects the folders `folders` of the snapshot directory `dir` as an archive's are, and
/// holds every byte of each to what was recorded when it was installed: `not_found` for a
/// folder that is not that any more.
pub(super) fn inspect(
    dir: &Path,
    folders: &[KeptFolder],
    limits: &ArchiveLimits,
    table: &RulesTable,
) -> Result<Inspected> {
    if let Some(gone) = folders.iter().find(|f| !is_real_dir(&dir.join(&f.spelled))) {
        return Err(changed(gone));
    }
    let names: Vec<&str> = folders.iter().map(|f| f.spelled.as_str()).collect();
    let inspected = inspect_folders(dir, &names, limits, table)?;
    for folder in folders {
        let same = inspected
            .folders
            .iter()
            .find(|f| f.name == folder.name)
            .is_some_and(|f| {
                let files = f
                    .files
                    .iter()
                    .map(|f| (f.rel_path.clone(), f.size, f.sha256.as_str()));
                TreeDigest::from_hex_entries(files).to_string() == folder.tree
            });
        if !same {
            return Err(changed(folder));
        }
    }
    Ok(inspected)
}

/// `not_found`: the snapshot's copy of a folder is not what was installed.
fn changed(folder: &KeptFolder) -> Error {
    let name = folder.name.as_str();
    Error::new(
        ErrorCode::NotFound,
        format!(
            "the snapshot's copy of {name} is no longer the files that were installed, so going back would not be going back to them"
        ),
        Suggestion::command(["omaddons", "history"]),
    )
    .details(serde_json::json!({ "folder": name, "reason": "snapshot_changed" }))
}
