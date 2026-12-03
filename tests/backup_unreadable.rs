//! `omaddons backup create` when one client's `WTF` is there and cannot be looked into
//! (omad-snvqk): a link that leads nowhere (a drive that is not mounted), or a client
//! folder this user may not list.
//!
//! Such a client is not one that was never launched. Over every client it is kept, as
//! `status_unreadable.rs` and `errors_unreadable.rs` keep theirs: the other clients are
//! backed up exactly as they would be, the client's entry carries the `io` error naming
//! the folder that failed, one warning about it mirrors that error with its fix, and the
//! run is a success with `partial: true`. Named alone with `-t`, it fails with that error,
//! never with `not_found` and the advice to launch it. A client with no `WTF` at all is
//! still left out without a word. The after-play checkpoint (`--auto`) fails on it the
//! same way, where it skipped it as `no_wtf`.
#![cfg(test)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::common::home::{Home, Run};
use crate::common::privacy::assert_private_all;
use crate::common::wtf::Wtf;

/// The client that cannot be looked into, and the others.
const ERA: &str = "era";
const OTHERS: [&str; 2] = ["classic", "retail"];
const ERA_DIR: &str = "_classic_era_";

/// Retail, Classic and Classic Era, each with one addon's settings in its `WTF/`.
fn home() -> Home {
    let home = Home::new(&["wow", "wow_classic", "wow_classic_era"]);
    for dir in ["_retail_", "_classic_", ERA_DIR] {
        Wtf::at(home.client(dir)).saved_variables("Foo", 64).build();
    }
    home
}

/// `omaddons <args> --json`, with the free space pinned, private on both streams.
fn run(home: &Home, args: &[&str]) -> Run {
    let mut argv: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    argv.push("--json".to_owned());
    human(home, &argv)
}

/// `omaddons <argv>` as given, with the free space pinned above every floor, private on
/// both streams.
fn human(home: &Home, argv: &[String]) -> Run {
    let r = home.exec_with(argv, &[("OMADDONS_FS_FREE_MB", "8192")]);
    assert_private_all(&r.stdout, &r.stderr);
    r
}

/// A way Era's `WTF` cannot be looked into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// `WTF` is a link to a directory that is not there (a drive not mounted).
    DeadLink,
    /// The client folder has mode 000.
    ClientLocked,
}

const WAYS: [Way; 2] = [Way::DeadLink, Way::ClientLocked];

/// Era broken one [`Way`] until dropped: what was moved comes back and a mode is put
/// back, so the home can be removed.
struct Broken {
    way: Way,
    /// The folder the error names.
    folder: PathBuf,
    /// Where the dead link points.
    nowhere: PathBuf,
    /// Where Era's `WTF` is kept while the link stands in for it.
    kept: PathBuf,
}

impl Broken {
    /// `None` when this user lists the folder anyway (root): the case cannot be made.
    fn new(home: &Home, way: Way) -> Option<Self> {
        let client = home.client(ERA_DIR);
        let wtf = client.join("WTF");
        let nowhere = home.env.root().join("unmounted/WTF");
        let kept = home.env.root().join("WTF.kept");
        let folder = match way {
            Way::DeadLink => {
                fs::rename(&wtf, &kept).unwrap();
                symlink(&nowhere, &wtf).unwrap();
                wtf
            }
            Way::ClientLocked => {
                fs::set_permissions(&client, fs::Permissions::from_mode(0o000)).unwrap();
                client
            }
        };
        let broken = Self {
            way,
            folder,
            nowhere,
            kept,
        };
        let unlistable = match way {
            Way::DeadLink => true,
            Way::ClientLocked => fs::read_dir(&broken.folder).is_err(),
        };
        unlistable.then_some(broken)
    }

    /// What a report must say of it: the `io` error's message, which names the folder
    /// that failed, and its fix, about where the link points or that folder's
    /// permissions.
    fn expected(&self) -> Expected {
        let folder = self.folder.display();
        let (message, fix) = match self.way {
            Way::DeadLink => (
                format!(
                    "{folder} is a link that leads nowhere: {} is not there",
                    self.nowhere.display()
                ),
                format!(
                    "restore or mount {}, or make {folder} a real directory",
                    self.nowhere.display()
                ),
            ),
            Way::ClientLocked => (
                format!("{folder}: Permission denied (os error 13)"),
                format!("check the permissions of {folder}"),
            ),
        };
        Expected {
            way: self.way,
            path: self.folder.display().to_string(),
            message,
            fix,
        }
    }
}

impl Drop for Broken {
    fn drop(&mut self) {
        match self.way {
            Way::DeadLink => {
                let _ = fs::remove_file(&self.folder);
                let _ = fs::rename(&self.kept, &self.folder);
            }
            Way::ClientLocked => {
                let _ = fs::set_permissions(&self.folder, fs::Permissions::from_mode(0o755));
            }
        }
    }
}

/// [`Broken::expected`].
struct Expected {
    way: Way,
    /// The folder that failed, as `details.path` gives it.
    path: String,
    message: String,
    fix: String,
}

/// The entry of the client `id` in an envelope's `data.targets`.
fn entry<'a>(envelope: &'a Value, id: &str) -> &'a Value {
    envelope["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"]["id"] == id)
        .unwrap_or_else(|| panic!("no entry for {id}: {envelope}"))
}

/// The ids of an envelope's entries, in order.
fn ids(envelope: &Value) -> Vec<&str> {
    envelope["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["target"]["id"].as_str().unwrap())
        .collect()
}

/// The warnings about `id`.
fn about<'a>(envelope: &'a Value, id: &str) -> Vec<&'a Value> {
    envelope["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["targets"].as_array().unwrap().iter().any(|t| t == id))
        .collect()
}

/// What a run over every client says of Era: a success, partial, all three listed, Era's
/// entry failed with the `io` error naming the folder, and one warning about Era alone
/// that mirrors it with the error's fix.
fn assert_era_failed(envelope: &Value, want: &Expected) {
    let way = want.way;
    assert_eq!(envelope["ok"], true, "{way:?}: {envelope}");
    assert_eq!(envelope["partial"], true, "{way:?}: {envelope}");
    assert_eq!(
        ids(envelope),
        ["classic", ERA, "retail"],
        "{way:?}: {envelope}"
    );
    let era = entry(envelope, ERA);
    assert_eq!(era["error"]["code"], "io", "{way:?}: {envelope}");
    assert_eq!(era["error"]["message"], want.message.as_str(), "{way:?}");
    assert_eq!(
        (&era["backup"], &era["would"], &era["skipped"]),
        (&Value::Null, &Value::Null, &Value::Null),
        "{way:?}: {envelope}"
    );
    let warnings = about(envelope, ERA);
    assert_eq!(warnings.len(), 1, "{way:?}: {envelope}");
    let warning = warnings[0];
    assert_eq!(warning["code"], "io", "{way:?}: {envelope}");
    assert_eq!(warning["targets"], json!([ERA]), "{way:?}");
    assert_eq!(
        warning["message"],
        format!("{ERA}: {}", want.message),
        "{way:?}"
    );
    assert_eq!(warning["fix"], want.fix.as_str(), "{way:?}");
    assert_eq!(warning["fix_argv"], Value::Null, "{way:?}: a prose fix");
}

/// Nothing was made or recorded for Era: no backups folder, no history line naming it.
fn assert_nothing_for_era(home: &Home, way: Way) {
    assert!(
        !home
            .client(ERA_DIR)
            .join("Interface/.omaddons/backups")
            .exists(),
        "{way:?}"
    );
    let history = fs::read_to_string(home.state().join("history.jsonl")).unwrap_or_default();
    let era_key = run(home, &["targets"]).expect(0)["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == ERA)
        .map(|t| t["key"].clone())
        .unwrap();
    assert!(
        era_key.is_null() || !history.contains(era_key.as_str().unwrap()),
        "{way:?}: {history}"
    );
}

#[test]
fn a_dry_run_over_every_client_names_the_one_whose_wtf_cannot_be_looked_into() {
    for way in WAYS {
        let home = home();
        let whole = run(&home, &["backup", "create", "--dry-run"]).expect(0);
        assert_eq!(ids(&whole), ["classic", ERA, "retail"], "{whole}");
        assert_eq!(whole["partial"], false, "{whole}");
        let Some(broken) = Broken::new(&home, way) else {
            return;
        };
        let want = broken.expected();
        let r = run(&home, &["backup", "create", "--dry-run"]);
        let text = human(
            &home,
            &["backup".into(), "create".into(), "--dry-run".into()],
        );
        drop(broken);
        let envelope = r.expect(0);
        assert_era_failed(&envelope, &want);
        for id in OTHERS {
            assert_eq!(entry(&envelope, id), entry(&whole, id), "{way:?}: {id}");
        }
        assert!(
            text.stdout
                .contains(&format!("{ERA}: not backed up: {}", want.message)),
            "{way:?}: {}",
            text.context()
        );
        assert_nothing_for_era(&home, way);
    }
}

#[test]
fn a_backup_of_every_client_backs_up_the_others_and_says_which_it_could_not() {
    for way in WAYS {
        let home = home();
        let Some(broken) = Broken::new(&home, way) else {
            return;
        };
        let want = broken.expected();
        let r = run(&home, &["backup", "create"]);
        drop(broken);
        let envelope = r.expect(0);
        assert_era_failed(&envelope, &want);
        for id in OTHERS {
            let made = &entry(&envelope, id)["backup"];
            assert_eq!(
                (&made["kind"], &made["files"]),
                (&json!("manual"), &json!(2)),
                "{way:?}: {id}: {envelope}"
            );
        }
        assert_nothing_for_era(&home, way);
        // Once it can be looked into again, it is backed up as any client is.
        let envelope = run(&home, &["backup", "create", "-t", ERA]).expect(0);
        assert_eq!(entry(&envelope, ERA)["backup"]["files"], 2, "{way:?}");
    }
}

#[test]
fn named_alone_it_fails_with_the_folder_that_cannot_be_looked_into() {
    for way in WAYS {
        let home = home();
        let Some(broken) = Broken::new(&home, way) else {
            return;
        };
        let want = broken.expected();
        let dry = run(&home, &["backup", "create", "-t", ERA, "--dry-run"]);
        let real = run(&home, &["backup", "create", "-t", ERA]);
        drop(broken);
        for r in [dry, real] {
            let envelope = r.expect(1);
            let error = &envelope["error"];
            assert_eq!(error["code"], "io", "{way:?}: {envelope}");
            assert_eq!(error["message"], want.message.as_str(), "{way:?}");
            assert_eq!(error["fix"], want.fix.as_str(), "{way:?}");
            assert_eq!(error["fix_argv"], Value::Null, "{way:?}");
            assert_eq!(
                error["details"]["path"],
                want.path.as_str(),
                "{way:?}: {envelope}"
            );
        }
        assert_nothing_for_era(&home, way);
    }
}

#[test]
fn a_client_with_no_wtf_is_still_left_out_without_a_word() {
    let home = home();
    fs::remove_dir_all(home.client(ERA_DIR).join("WTF")).unwrap();
    for args in [
        &["backup", "create", "--dry-run"][..],
        &["backup", "create"][..],
    ] {
        let envelope = run(&home, args).expect(0);
        assert_eq!(ids(&envelope), OTHERS, "{args:?}: {envelope}");
        assert_eq!(envelope["partial"], false, "{args:?}: {envelope}");
        assert!(about(&envelope, ERA).is_empty(), "{args:?}: {envelope}");
    }
    let envelope = run(&home, &["backup", "create", "-t", ERA]).expect(3);
    assert_eq!(envelope["error"]["code"], "not_found", "{envelope}");
    assert_eq!(
        envelope["error"]["message"],
        "era has no WTF/ yet: it has not been launched"
    );
}

/// The after-play checkpoint fails on such a client, recorded as failed, where it
/// skipped it as one with no `WTF` (`no_wtf`); the others are checkpointed.
#[test]
fn the_after_play_checkpoint_fails_on_it_rather_than_skip_it() {
    for way in WAYS {
        let home = home();
        run(&home, &["config", "set", "auto_backup", "daily-copy"]).expect(0);
        let Some(broken) = Broken::new(&home, way) else {
            return;
        };
        let want = broken.expected();
        let dry = run(&home, &["backup", "create", "--auto", "--dry-run"]);
        let real = run(&home, &["backup", "create", "--auto"]);
        drop(broken);
        for (r, made) in [(dry, "would"), (real, "backup")] {
            let envelope = r.expect(0);
            assert_era_failed(&envelope, &want);
            for id in OTHERS {
                assert!(
                    entry(&envelope, id)[made].is_object(),
                    "{way:?}: {id}: {envelope}"
                );
            }
        }
        assert_nothing_for_era(&home, way);
    }
}
