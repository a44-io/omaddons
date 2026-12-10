//! RG-34b: an install that is a rollback (`RollbackOf`) goes back only from the release
//! it was made for, and marks that release skipped (`origin: rollback`) in the same
//! commit, at planning and again under the commit lock.
//!
//! Each case installs Foo from two archives (`v1`, then `v2`) through `TxScene`, puts
//! v1's archive in the blob cache, and asks for the locked install of v1 that
//! `skip --back` builds: its version, its archive hash and its release id. The scene has
//! no network, no sources and no release memo, so a rollback that commits made no
//! request. The race under the lock is `tests/engine_concurrency.rs`'s, the crash matrix
//! `tests/engine_crash.rs`'s.

#![cfg(test)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use super::kept::{Kept, kept};
use super::plan::{AnyFlavorIntent, PinIntent, RequestedChange, RollbackOf};
use super::retention::{snapshot_of, state_snapshot_of};
use super::testing::{TreeEntry, TxScene, tree_snapshot};
use super::undo::{SvPolicy, UndoSelector};
use crate::error::{ErrorBody, ErrorCode};
use crate::model::{
    AddonReason, AddonRecord, Channel, InstalledRelease, ReleaseKey, SkipOrigin, SkippedRelease,
    TxId,
};

const V1: &[(&str, &str)] = &[
    ("Foo/Foo.toc", "## Interface: 120105\n## Version: 1\n"),
    ("Foo/core.lua", "v1"),
];
const V2: &[(&str, &str)] = &[
    ("Foo/Foo.toc", "## Interface: 120105\n## Version: 2\n"),
    ("Foo/core.lua", "v2"),
];

fn sha256_of(path: &std::path::Path) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(std::fs::read(path).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `f` applied to Foo's entry in the stored record, its envelope kept.
fn edit_foo(scene: &TxScene, f: impl FnOnce(&mut serde_json::Value)) {
    let key = crate::discover::registry::read_marker(scene.client.client_dir()).unwrap();
    let path = scene.paths.target_record(&key);
    let mut record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    f(&mut record["addons"]["foo"]);
    std::fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
}

/// Foo installed from v1, then updated to v2, with v1's archive in the blob cache: the
/// scene, and Foo's record as v1 left it. Both records carry their archive's hash, as an
/// install from a source records it (one from a local file, as here, has none).
fn at_v2() -> (TxScene, AddonRecord) {
    let scene = TxScene::new();
    let v1 = scene.zip("v1.zip", V1);
    scene.run(vec![scene.install("gh:o/foo", &v1)]).unwrap();
    let mut before = scene.record().addons["foo"].clone();
    let sha = sha256_of(&v1);
    before.blob_sha256 = Some(sha.clone());
    std::fs::create_dir_all(scene.paths.blobs_dir()).unwrap();
    std::fs::copy(&v1, scene.paths.blob(&sha)).unwrap();
    let v2 = scene.zip("v2.zip", V2);
    scene.run(vec![scene.install("gh:o/foo", &v2)]).unwrap();
    let v2_sha = sha256_of(&v2);
    edit_foo(&scene, |foo| foo["blob_sha256"] = serde_json::json!(v2_sha));
    (scene, before)
}

/// The locked install of `back` that `skip --back` builds, expecting `expect`.
fn rollback(
    back: &AddonRecord,
    expect: Option<InstalledRelease>,
    release_id: bool,
) -> RequestedChange {
    RequestedChange::Install {
        r#ref: back.r#ref.clone(),
        channel: Channel::Stable,
        channel_explicit: false,
        version: Some(back.version.clone()),
        file: None,
        name: None,
        pin: PinIntent::Keep,
        reason: AddonReason::Explicit,
        reinstall: false,
        blob_sha256: back.blob_sha256.clone(),
        asset: None,
        revision: back.revision,
        any_flavor: AnyFlavorIntent::Keep,
        rollback: Some(Box::new(RollbackOf {
            expect,
            restore_release_id: back.release_id.clone().filter(|_| release_id),
            kept: None,
        })),
    }
}

/// [`rollback`] as `skip --back` builds it when v1's archive is gone: from the snapshot
/// of the update to v2 (RG-81).
fn rollback_from(kept: Kept, back: &AddonRecord, expect: InstalledRelease) -> RequestedChange {
    let mut change = rollback(back, Some(expect), false);
    if let RequestedChange::Install {
        blob_sha256,
        rollback: Some(rollback),
        ..
    } = &mut change
    {
        *blob_sha256 = None;
        rollback.kept = Some(kept);
    }
    change
}

/// Foo's v1 in the snapshot of the update to v2, the scene's newest transaction.
fn kept_v1(scene: &TxScene, v1: &AddonRecord) -> Option<Kept> {
    let key = crate::discover::registry::read_marker(scene.client.client_dir()).unwrap();
    kept(
        &scene.paths,
        &scene.client,
        &key,
        &foo(scene).tx_id,
        "Foo",
        &InstalledRelease::of(v1),
    )
}

/// The snapshot of the update to v2: its client half, and its state half.
fn snapshots(scene: &TxScene) -> (PathBuf, PathBuf) {
    let tx = foo(scene).tx_id;
    (
        snapshot_of(&scene.client, &tx),
        state_snapshot_of(&scene.paths, &tx),
    )
}

/// [`at_v2`] with v1's archive evicted.
fn at_v2_evicted() -> (TxScene, AddonRecord) {
    let (scene, v1) = at_v2();
    std::fs::remove_file(scene.paths.blob(v1.blob_sha256.as_deref().unwrap())).unwrap();
    (scene, v1)
}

fn foo(scene: &TxScene) -> AddonRecord {
    scene.record().addons["foo"].clone()
}

/// Runs `change`, which must be refused as the run's one item and commit nothing: the
/// refusal.
fn refused(scene: &TxScene, change: RequestedChange) -> ErrorBody {
    let done = scene.run(vec![change]).unwrap();
    assert!(done.outcomes.iter().all(|o| o.tx.is_none()), "{done:?}");
    assert_eq!(done.failures.len(), 1, "{:?}", done.failures);
    done.failures[0].error.clone()
}

/// The record file's bytes, the AddOns tree and the history's length: what a refused
/// change must leave as it was.
fn untouched(scene: &TxScene) -> (Vec<u8>, Vec<TreeEntry>, usize) {
    let key = crate::discover::registry::read_marker(scene.client.client_dir()).unwrap();
    let record = std::fs::read(scene.paths.target_record(&key)).unwrap();
    let history = std::fs::read_to_string(scene.paths.history_file())
        .map(|h| h.lines().count())
        .unwrap_or(0);
    (record, scene.addons(), history)
}

#[test]
fn a_rollback_from_the_expected_release_installs_the_old_one_and_marks_the_one_left() {
    let (scene, v1) = at_v2();
    let v2 = foo(&scene);
    let done = scene
        .run(vec![rollback(&v1, Some(InstalledRelease::of(&v2)), true)])
        .unwrap();
    assert!(done.failures.is_empty(), "{:?}", done.failures);
    let tx = done.outcomes[0].tx.unwrap();
    let after = foo(&scene);
    assert_eq!(
        (&after.version, &after.release_id, &after.blob_sha256),
        (&v1.version, &v1.release_id, &v1.blob_sha256),
        "v1's exact files, from the cache: no source asked"
    );
    assert_eq!(
        std::fs::read_to_string(scene.client.addons().join("Foo/core.lua")).unwrap(),
        "v1"
    );
    let marks = &after.skipped_releases;
    assert_eq!(marks.len(), 1, "{marks:?}");
    let mark = &marks[0];
    assert_eq!(
        (&mark.release, mark.version.as_str(), mark.origin, mark.tx),
        (&ReleaseKey::of_record(&v2), "2", SkipOrigin::Rollback, tx),
        "the release left, stamped by the rollback's own commit"
    );
    assert_eq!(after.pinned, v2.pinned, "the pin stays as it was");
}

#[test]
fn a_rollback_planned_against_another_release_is_plan_stale_and_writes_nothing() {
    let (scene, v1) = at_v2();
    let v2 = foo(&scene);
    let other_revision = {
        let mut r = InstalledRelease::of(&v2);
        r.release.as_mut().unwrap().revision = Some(7);
        r
    };
    let other_bytes = {
        let mut r = InstalledRelease::of(&v2);
        r.witness.blob_sha256 = Some("0".repeat(64));
        r
    };
    for (why, expect) in [
        ("another release", InstalledRelease::of(&v1)),
        ("another revision of the same tag", other_revision),
        ("the same tag with another hash", other_bytes),
    ] {
        let before = untouched(&scene);
        let refused = refused(&scene, rollback(&v1, Some(expect), true));
        assert_eq!(
            (refused.code, refused.retryable),
            (ErrorCode::PlanStale, false),
            "{why}: {refused:?}"
        );
        assert_eq!(
            refused.details["changed"],
            serde_json::json!(["targets"]),
            "{why}"
        );
        assert_eq!(untouched(&scene), before, "{why}: nothing written or moved");
        assert!(foo(&scene).skipped_releases.is_empty(), "{why}: no mark");
    }

    // The addon gone since: refused the same way.
    scene.run(vec![scene.remove("Foo")]).unwrap();
    let before = untouched(&scene);
    let refused = refused(&scene, rollback(&v1, Some(InstalledRelease::of(&v2)), true));
    assert_eq!(refused.code, ErrorCode::PlanStale, "{refused:?}");
    assert_eq!(untouched(&scene), before);
}

#[test]
fn a_rollback_past_the_mark_limit_fails_before_it_commits() {
    let (scene, v1) = at_v2();
    let v2 = foo(&scene);
    let marks: Vec<SkippedRelease> = (0..crate::limits::SKIPS_PER_ADDON_MAX)
        .map(|n| {
            let mut mark = SkippedRelease::pending(None, format!("9.{n}"), SkipOrigin::Manual);
            mark.tx = TxId::new();
            mark
        })
        .collect();
    edit_foo(&scene, |foo| {
        foo["skipped_releases"] = serde_json::to_value(&marks).unwrap();
    });
    assert_eq!(
        foo(&scene).skipped_releases.len(),
        crate::limits::SKIPS_PER_ADDON_MAX
    );
    let before = untouched(&scene);
    let refused = refused(&scene, rollback(&v1, Some(InstalledRelease::of(&v2)), true));
    assert_eq!(refused.code, ErrorCode::Usage, "{refused:?}");
    assert!(
        refused.message.contains("skipped releases"),
        "{}",
        refused.message
    );
    assert_eq!(
        untouched(&scene),
        before,
        "nothing installed, nothing marked"
    );
}

#[test]
fn an_offline_rollback_names_its_release_itself() {
    // No release memo here at all: without the request's release id, nothing names
    // the cached archive's release, and the install would have to ask a source.
    let (scene, v1) = at_v2();
    let v2 = foo(&scene);
    let without = scene
        .run(vec![rollback(&v1, Some(InstalledRelease::of(&v2)), false)])
        .unwrap();
    assert!(
        !without.failures.is_empty() && without.outcomes.iter().all(|o| o.tx.is_none()),
        "it needed a source: {without:?}"
    );
    assert_eq!(foo(&scene).version, "2");
    let with = scene
        .run(vec![rollback(&v1, Some(InstalledRelease::of(&v2)), true)])
        .unwrap();
    assert!(with.failures.is_empty(), "{:?}", with.failures);
    assert_eq!(foo(&scene).version, "1", "from the cache, with no request");
}

#[test]
fn the_label_form_marks_without_an_expectation() {
    let (scene, v1) = at_v2();
    let v2 = foo(&scene);
    let done = scene.run(vec![rollback(&v1, None, true)]).unwrap();
    assert!(done.failures.is_empty(), "{:?}", done.failures);
    let after = foo(&scene);
    assert_eq!(after.version, "1");
    assert_eq!(
        after
            .skipped_releases
            .iter()
            .map(|m| (m.release.clone(), m.origin))
            .collect::<Vec<_>>(),
        [(ReleaseKey::of_record(&v2), SkipOrigin::Rollback)]
    );
}

/// Under the lock: an update that commits after the rollback planned, before it takes
/// the lock (paused at `engine.stage.synced`, as `tests/engine_concurrency.rs`'s runs
/// pause), leaves the rollback `plan_stale` and moves no folder.
#[cfg(debug_assertions)]
#[test]
fn an_update_committed_while_a_rollback_planned_makes_it_plan_stale() {
    use super::testing::Pause;
    use crate::fsx::failpoint;
    const V3: &[(&str, &str)] = &[
        ("Foo/Foo.toc", "## Interface: 120105\n## Version: 3\n"),
        ("Foo/core.lua", "v3"),
    ];
    let (scene, v1) = at_v2();
    let expect = InstalledRelease::of(&foo(&scene));
    let v3 = scene.zip("v3.zip", V3);
    let pause = Pause::new();
    std::thread::scope(|s| {
        let slow = s.spawn(|| {
            failpoint::with_spec_in(pause.dir(), "engine.stage.synced=pause", || {
                scene.run(vec![rollback(&v1, Some(expect.clone()), true)])
            })
        });
        pause.reached("engine.stage.synced");
        let fast = scene.run(vec![scene.install("gh:o/foo", &v3)]).unwrap();
        assert!(fast.failures.is_empty(), "{:?}", fast.failures);
        let moved = untouched(&scene);
        pause.resume("engine.stage.synced");
        let slow = slow.join().unwrap();
        let refused = match slow {
            Err(e) => e.code,
            Ok(done) => {
                assert!(done.outcomes.iter().all(|o| o.tx.is_none()), "{done:?}");
                done.failures[0].error.code
            }
        };
        assert_eq!(refused, ErrorCode::PlanStale);
        assert_eq!(untouched(&scene), moved, "no folder moved, no mark");
    });
    let after = foo(&scene);
    assert_eq!(after.version, "3");
    assert!(after.skipped_releases.is_empty());
}

/// A rollback stopped at each engine failpoint (an error there, then the next command,
/// which recovers): the record is at the newer release without the mark or at the older
/// one with it, never the older without the mark nor the newer with it. The process
/// crash at each failpoint is `tests/engine_crash.rs`'s matrix over the same steps.
#[cfg(debug_assertions)]
#[test]
fn a_rollback_stopped_anywhere_keeps_the_release_and_its_mark_together() {
    use crate::fsx::failpoint;
    let consistent = |scene: &TxScene, when: &str, name: &str| -> String {
        let foo = foo(scene);
        let marked = foo
            .skipped_releases
            .iter()
            .any(|m| m.origin == SkipOrigin::Rollback);
        assert!(
            matches!((foo.version.as_str(), marked), ("2", false) | ("1", true)),
            "{name}, {when}: at {} with a rollback mark: {marked}",
            foo.version
        );
        foo.version
    };
    // From the archive, and from the snapshot that kept the folders (RG-81).
    let from_archive = || {
        let (scene, v1) = at_v2();
        let expect = InstalledRelease::of(&foo(&scene));
        (scene, rollback(&v1, Some(expect), true))
    };
    let from_snapshot = || {
        let (scene, v1) = at_v2_evicted();
        let expect = InstalledRelease::of(&foo(&scene));
        let kept = kept_v1(&scene, &v1).unwrap();
        (scene, rollback_from(kept, &v1, expect))
    };
    type Make<'a> = &'a dyn Fn() -> (TxScene, RequestedChange);
    for (from, make) in [
        ("the archive", &from_archive as Make<'_>),
        ("the snapshot", &from_snapshot),
    ] {
        let mut seen = std::collections::BTreeSet::new();
        for name in super::tx::FAILPOINTS {
            let (scene, change) = make();
            let (folders, state) = snapshots(&scene);
            let held = (tree_snapshot(&folders), tree_snapshot(&state));
            let _ = failpoint::with_spec(&format!("{name}=error"), || scene.run(vec![change]));
            let when = format!("{name}, from {from}");
            seen.insert(consistent(&scene, "after the error", &when));
            // The next command recovers whatever was left.
            let _ = scene.run(vec![
                scene.edit("Foo", super::edit::RecordEdit::SetPinned(false)),
            ]);
            consistent(&scene, "after recovery", &when);
            assert_eq!(
                (tree_snapshot(&folders), tree_snapshot(&state)),
                held,
                "{when}: the update's snapshot is as it was"
            );
        }
        assert_eq!(
            seen,
            ["1".to_owned(), "2".to_owned()].into(),
            "from {from}: failpoints both before and after the commit"
        );
    }
}

/// RG-81: v1's archive gone, the update's snapshot still has its folders. They install as
/// an ordinary update does, with no source asked; the record says which release it is and
/// names no archive, for there is none; the update's snapshot is as it was; and the
/// rollback is undone like any other.
#[test]
fn a_rollback_from_the_snapshot_installs_what_it_kept() {
    let (scene, v1) = at_v2_evicted();
    let v2 = foo(&scene);
    let (folders, state) = snapshots(&scene);
    let held = (tree_snapshot(&folders), tree_snapshot(&state));
    let kept = kept_v1(&scene, &v1).expect("the snapshot has v1 whole");
    let done = scene
        .run(vec![rollback_from(kept, &v1, InstalledRelease::of(&v2))])
        .unwrap();
    assert!(done.failures.is_empty(), "{:?}", done.failures);
    let tx = done.outcomes[0].tx.unwrap();
    let after = foo(&scene);
    assert_eq!(
        (&after.version, &after.release_id, &after.blob_sha256),
        (&v1.version, &v1.release_id, &None),
        "v1, with no archive to name"
    );
    assert_eq!(
        std::fs::read_to_string(scene.client.addons().join("Foo/core.lua")).unwrap(),
        "v1"
    );
    assert_eq!(
        after
            .skipped_releases
            .iter()
            .map(|m| (m.release.clone(), m.origin, m.tx))
            .collect::<Vec<_>>(),
        [(ReleaseKey::of_record(&v2), SkipOrigin::Rollback, tx)]
    );
    assert_eq!(
        (tree_snapshot(&folders), tree_snapshot(&state)),
        held,
        "the update's snapshot keeps its folders: they were copied"
    );
    let entries = crate::state::history::read(
        &scene.paths,
        &crate::state::history::HistoryFilter::default(),
    )
    .unwrap()
    .entries;
    let line = entries.last().unwrap();
    assert_eq!(
        (line.tx, line.reverts),
        (tx, None),
        "an update, not an undo"
    );
    assert_eq!(line.transitions.len(), 1, "{:?}", line.transitions);

    scene.undo(UndoSelector::Tx(tx), SvPolicy::Auto).unwrap();
    let undone = foo(&scene);
    assert_eq!(
        (undone.version.as_str(), undone.skipped_releases.len()),
        ("2", 0)
    );
}

/// What the snapshot must hold for a rollback from it: the addon at that very release,
/// and every folder of it as it was installed. Anything else, and it has nothing.
#[test]
fn a_snapshot_that_is_not_whole_has_nothing_to_go_back_to() {
    type Spoil<'a> = &'a dyn Fn(&std::path::Path, &std::path::Path);
    let foo_dir = |folders: &std::path::Path| folders.join("AddOns/Foo");
    // The client's files index, and beside it its record; the registry is there too.
    let index = |state: &std::path::Path| {
        std::fs::read_dir(state)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.to_string_lossy().ends_with(".files.json"))
            .unwrap()
    };
    let record = |state: &std::path::Path| index(state).with_extension("").with_extension("json");
    let cases: [(&str, Spoil<'_>, bool); 10] = [
        ("as it was left", &|_, _| {}, true),
        (
            "its folder gone",
            &|folders, _| std::fs::remove_dir_all(foo_dir(folders)).unwrap(),
            false,
        ),
        (
            "its folder a link to one",
            &|folders, _| {
                let aside = folders.join("aside");
                std::fs::rename(foo_dir(folders), &aside).unwrap();
                std::os::unix::fs::symlink(&aside, foo_dir(folders)).unwrap();
            },
            false,
        ),
        (
            "a file changed",
            &|folders, _| {
                std::fs::write(foo_dir(folders).join("core.lua"), "the player's own").unwrap();
            },
            false,
        ),
        (
            "a file gone",
            &|folders, _| std::fs::remove_file(foo_dir(folders).join("core.lua")).unwrap(),
            false,
        ),
        (
            "a file too many",
            &|folders, _| {
                std::fs::write(foo_dir(folders).join("mine.lua"), "the player's own").unwrap();
            },
            false,
        ),
        (
            "the same file again, its time alone changed",
            &|folders, _| std::fs::write(foo_dir(folders).join("core.lua"), "v1").unwrap(),
            true,
        ),
        (
            "no files index",
            &|_, state| std::fs::remove_file(index(state)).unwrap(),
            false,
        ),
        (
            "no record",
            &|_, state| std::fs::remove_file(record(state)).unwrap(),
            false,
        ),
        (
            "both halves pruned",
            &|folders, state| {
                std::fs::remove_dir_all(folders).unwrap();
                std::fs::remove_dir_all(state).unwrap();
            },
            false,
        ),
    ];
    for (what, spoil, whole) in cases {
        let (scene, v1) = at_v2_evicted();
        let (folders, state) = snapshots(&scene);
        spoil(&folders, &state);
        assert_eq!(kept_v1(&scene, &v1).is_some(), whole, "{what}");
    }

    // Asked for anything but the release the snapshot recorded.
    let (scene, v1) = at_v2_evicted();
    let v2 = foo(&scene);
    assert!(kept_v1(&scene, &v2).is_none(), "another release");
    let mut other_bytes = v1.clone();
    other_bytes.release_id = Some("gh:o/foo@another".to_owned());
    assert!(kept_v1(&scene, &other_bytes).is_none(), "another tag");
    let key = crate::discover::registry::read_marker(scene.client.client_dir()).unwrap();
    let of = |key: &crate::model::TargetKey, tx: &TxId, addon: &str| {
        kept(
            &scene.paths,
            &scene.client,
            key,
            tx,
            addon,
            &InstalledRelease::of(&v1),
        )
        .is_some()
    };
    assert!(of(&key, &v2.tx_id, "fOO"), "its name in any case");
    assert!(!of(&key, &v2.tx_id, "Bar"), "another addon");
    assert!(!of(&key, &TxId::new(), "Foo"), "another transaction");
    assert!(
        !of(&crate::model::TargetKey::new(), &v2.tx_id, "Foo"),
        "another client"
    );
}

/// The offer only compares sizes and times; the install reads every byte. A file that
/// changed under the same size and time is `not_found`, and nothing is written or moved.
#[test]
fn a_snapshot_changed_behind_its_times_is_refused_before_anything_moves() {
    let (scene, v1) = at_v2_evicted();
    let v2 = foo(&scene);
    let (folders, _) = snapshots(&scene);
    let file = folders.join("AddOns/Foo/core.lua");
    let at = std::fs::metadata(&file).unwrap().modified().unwrap();
    std::fs::write(&file, "v9").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(at)
        .unwrap();
    let kept = kept_v1(&scene, &v1).expect("its sizes and times are the recorded ones");
    let before = untouched(&scene);
    let refused = refused(&scene, rollback_from(kept, &v1, InstalledRelease::of(&v2)));
    assert_eq!(
        (refused.code, &refused.details["reason"]),
        (ErrorCode::NotFound, &serde_json::json!("snapshot_changed")),
        "{refused:?}"
    );
    assert_eq!(untouched(&scene), before, "nothing written or moved");
}
