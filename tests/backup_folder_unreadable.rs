//! A client whose backups folder (`Interface/.omaddons/backups`) is there and cannot be
//! listed (omad-ohnbz): a folder this user may not list, or a link to a drive that is not
//! mounted.
//!
//! Its backups are still on disk, so it is never read as a client without backups. Over
//! every client, `backup list` answers for the others in full and keeps its entry with
//! the `io` error naming the folder that failed; one warning about it gives the fix, and
//! the run is a success with `partial: true`. `status` says its backups cannot be read
//! (`backups.unreadable`) and recommends no backup on the strength of a listing it could
//! not read. A backup of it named by id is that `io` error, never `not_found`. `backup
//! prune` deletes nothing of it and says why in its entry. A client never backed up still
//! has no backups and no warning.
#![cfg(test)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::common::home::{Home, Run};
use crate::common::privacy::assert_private_all;
use crate::common::wtf::Wtf;

/// The client whose backups cannot be listed, and the other.
const RETAIL: &str = "retail";
const CLASSIC: &str = "classic";
const RETAIL_DIR: &str = "_retail_";

/// Retail and Classic, each with one addon's settings in its `WTF/` and one backup.
fn home() -> Home {
    let home = Home::new(&["wow", "wow_classic"]);
    for dir in [RETAIL_DIR, "_classic_"] {
        Wtf::at(home.client(dir)).saved_variables("Foo", 64).build();
    }
    run(&home, &["backup", "create"]).expect(0);
    home
}

/// `omaddons <args> --json`, with the free space pinned, private on both streams.
fn run(home: &Home, args: &[&str]) -> Run {
    let mut argv: Vec<&str> = args.to_vec();
    argv.push("--json");
    human(home, &argv)
}

/// `omaddons <args>` as given, with the free space pinned above every floor, private on
/// both streams.
fn human(home: &Home, args: &[&str]) -> Run {
    let argv: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let r = home.exec_with(&argv, &[("OMADDONS_FS_FREE_MB", "8192")]);
    assert_private_all(&r.stdout, &r.stderr);
    r
}

/// A way Retail's backups folder cannot be listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// The folder has mode 000.
    Locked,
    /// The folder is a link to a drive that is not mounted.
    DeadLink,
}

const WAYS: [Way; 2] = [Way::Locked, Way::DeadLink];

/// Retail's backups folder broken one [`Way`] until dropped: the mode is put back, or
/// the drive comes back and the folder with it, so the home can be removed.
struct Broken {
    way: Way,
    /// Retail's backups folder, which the error names.
    folder: PathBuf,
    /// Where the link points while the drive is mounted.
    drive: PathBuf,
    /// Where the drive is while it is not.
    unmounted: PathBuf,
}

impl Broken {
    /// `None` when this user lists the folder anyway (root): the case cannot be made.
    fn new(home: &Home, way: Way) -> Option<Self> {
        let folder = home.client(RETAIL_DIR).join("Interface/.omaddons/backups");
        let drive = home.env.root().join("drive/backups");
        let unmounted = home.env.root().join("unmounted");
        let broken = Self {
            way,
            folder,
            drive,
            unmounted,
        };
        match way {
            Way::Locked => {
                fs::set_permissions(&broken.folder, fs::Permissions::from_mode(0o000)).unwrap();
            }
            Way::DeadLink => {
                fs::create_dir_all(broken.drive_root()).unwrap();
                fs::rename(&broken.folder, &broken.drive).unwrap();
                symlink(&broken.drive, &broken.folder).unwrap();
                fs::rename(broken.drive_root(), &broken.unmounted).unwrap();
            }
        }
        fs::read_dir(&broken.folder).is_err().then_some(broken)
    }

    fn drive_root(&self) -> PathBuf {
        self.drive.parent().unwrap().to_path_buf()
    }

    /// What a report must say of it: the `io` error's message, which names the folder,
    /// and its fix, about where the link points or the folder's permissions.
    fn expected(&self) -> Expected {
        let folder = self.folder.display();
        let (message, fix) = match self.way {
            Way::Locked => (
                format!("{folder}: Permission denied (os error 13)"),
                format!("check the permissions of {folder}"),
            ),
            Way::DeadLink => (
                format!(
                    "{folder} is a link that leads nowhere: {} is not there",
                    self.drive.display()
                ),
                format!(
                    "restore or mount {}, or make {folder} a real directory",
                    self.drive.display()
                ),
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
            Way::Locked => {
                let _ = fs::set_permissions(&self.folder, fs::Permissions::from_mode(0o755));
            }
            Way::DeadLink => {
                let _ = fs::rename(&self.unmounted, self.drive_root());
                let _ = fs::remove_file(&self.folder);
                let _ = fs::rename(&self.drive, &self.folder);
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

/// The entry of the client `id` in a `backup` envelope's `data.targets`.
fn entry<'a>(envelope: &'a Value, id: &str) -> &'a Value {
    envelope["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"]["id"] == id)
        .unwrap_or_else(|| panic!("no entry for {id}: {envelope}"))
}

/// The ids of a `backup` envelope's entries, in order.
fn ids(envelope: &Value) -> Vec<&str> {
    envelope["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["target"]["id"].as_str().unwrap())
        .collect()
}

/// The row of the client `id` in a `status` envelope.
fn row<'a>(envelope: &'a Value, id: &str) -> &'a Value {
    envelope["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id)
        .unwrap_or_else(|| panic!("no row for {id}: {envelope}"))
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

/// The one warning about Retail: the `io` error's code and words (`prefix` before them),
/// and its fix in prose.
fn assert_one_warning(envelope: &Value, want: &Expected, prefix: &str) {
    let way = want.way;
    let warnings = about(envelope, RETAIL);
    assert_eq!(warnings.len(), 1, "{way:?}: {envelope}");
    let warning = warnings[0];
    assert_eq!(warning["code"], "io", "{way:?}: {envelope}");
    assert_eq!(warning["targets"], json!([RETAIL]), "{way:?}");
    assert_eq!(
        warning["message"],
        format!("{prefix}{}", want.message),
        "{way:?}"
    );
    assert_eq!(warning["fix"], want.fix.as_str(), "{way:?}");
    assert_eq!(warning["fix_argv"], Value::Null, "{way:?}: a prose fix");
}

/// The entry's `error`: the `io` error naming the folder.
fn assert_io(error: &Value, want: &Expected) {
    let way = want.way;
    assert_eq!(error["code"], "io", "{way:?}: {error}");
    assert_eq!(error["message"], want.message.as_str(), "{way:?}");
}

/// Whether `envelope` recommends `action` for Retail.
fn recommends(envelope: &Value, action: &str) -> bool {
    envelope["commands"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["action"] == action && c["argv"].as_array().unwrap().iter().any(|a| a == RETAIL))
}

/// Retail's backups, listed once its folder can be read again: the one it had.
fn assert_retail_backup_kept(home: &Home, way: Way) {
    let envelope = run(home, &["backup", "list", "-t", RETAIL]).expect(0);
    assert_eq!(entry(&envelope, RETAIL)["total"], 1, "{way:?}: {envelope}");
}

#[test]
fn backup_list_answers_for_the_other_client_and_keeps_the_unreadable_one() {
    for way in WAYS {
        let home = home();
        let whole = run(&home, &["backup", "list"]).expect(0);
        assert_eq!(ids(&whole), [CLASSIC, RETAIL], "{whole}");
        assert_eq!(whole["partial"], false, "{whole}");
        let Some(broken) = Broken::new(&home, way) else {
            return;
        };
        let want = broken.expected();
        let r = run(&home, &["backup", "list"]);
        let named = run(&home, &["backup", "list", "-t", RETAIL]);
        let text = human(&home, &["backup", "list", "-vv"]);
        drop(broken);
        for envelope in [r.expect(0), named.expect(0)] {
            assert_eq!(envelope["ok"], true, "{way:?}: {envelope}");
            assert_eq!(envelope["partial"], true, "{way:?}: {envelope}");
            let retail = entry(&envelope, RETAIL);
            assert_io(&retail["error"], &want);
            assert_eq!(
                (&retail["backups"], &retail["total"], &retail["shown"]),
                (&json!([]), &json!(0), &json!(0)),
                "{way:?}: {envelope}"
            );
            assert_one_warning(&envelope, &want, "retail: ");
            assert!(
                !recommends(&envelope, "backup_create"),
                "{way:?}: no backup is recommended on a listing that failed: {envelope}"
            );
        }
        let envelope = r.expect(0);
        assert_eq!(ids(&envelope), [CLASSIC, RETAIL], "{way:?}: {envelope}");
        assert_eq!(
            entry(&envelope, CLASSIC),
            entry(&whole, CLASSIC),
            "{way:?}: the other client is answered in full"
        );
        assert!(
            text.stdout.contains(" · backups cannot be read"),
            "{way:?}: {}",
            text.context()
        );
        assert!(
            !text.stdout.contains("no backups"),
            "{way:?}: {}",
            text.context()
        );
        assert!(
            text.stderr
                .contains("backup: retail: its backups cannot be listed"),
            "{way:?}: a -vv trace line names the client: {}",
            text.context()
        );
        assert_retail_backup_kept(&home, way);
        // Its projection was never rebuilt empty: status reads it fresh again.
        let status = run(&home, &["status"]).expect(0);
        let backups = &row(&status, RETAIL)["backups"];
        assert_eq!(
            (&backups["count"], &backups["stale"], &backups["unreadable"]),
            (&json!(1), &json!(false), &json!(false)),
            "{way:?}: {status}"
        );
    }
}

#[test]
fn status_says_the_backups_cannot_be_read_and_recommends_no_backup() {
    for way in WAYS {
        let home = home();
        let whole = run(&home, &["status"]).expect(0);
        assert_eq!(
            row(&whole, RETAIL)["backups"]["unreadable"],
            false,
            "{whole}"
        );
        let Some(broken) = Broken::new(&home, way) else {
            return;
        };
        let want = broken.expected();
        let r = run(&home, &["status"]);
        let text = human(&home, &["status", "-vv"]);
        drop(broken);
        let envelope = r.expect(0);
        assert_eq!(envelope["ok"], true, "{way:?}: {envelope}");
        assert_eq!(envelope["partial"], true, "{way:?}: {envelope}");
        let backups = &row(&envelope, RETAIL)["backups"];
        assert_eq!(backups["unreadable"], true, "{way:?}: {envelope}");
        // What its projection last knew stands, never refreshed and never out of date.
        assert_eq!(
            (&backups["count"], &backups["stale"]),
            (&json!(1), &json!(false)),
            "{way:?}: {envelope}"
        );
        assert_eq!(
            row(&envelope, CLASSIC)["backups"],
            row(&whole, CLASSIC)["backups"],
            "{way:?}"
        );
        assert_one_warning(&envelope, &want, "");
        for action in ["backup_create", "refresh_backups"] {
            assert!(
                !recommends(&envelope, action),
                "{way:?}: {action}: {envelope}"
            );
        }
        assert!(
            text.stdout.contains("  backups: cannot be read · "),
            "{way:?}: {}",
            text.context()
        );
        assert!(
            text.stderr
                .contains("status: retail: its backups cannot be listed"),
            "{way:?}: {}",
            text.context()
        );
    }
}

#[test]
fn a_backup_of_it_named_by_id_is_the_io_error_never_not_found() {
    for way in WAYS {
        let home = home();
        let id_of = |client: &str| {
            let envelope = run(&home, &["backup", "list", "-t", client]).expect(0);
            entry(&envelope, client)["backups"][0]["id"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let (retail, classic) = (id_of(RETAIL), id_of(CLASSIC));
        let file = home.env.root().join("retail-export.tar.zst");
        let file = file.display().to_string();
        let Some(broken) = Broken::new(&home, way) else {
            return;
        };
        let want = broken.expected();
        let refused: Vec<(Vec<&str>, Run)> = [
            vec!["backup", "list", &retail],
            vec!["backup", "restore", &retail, "--dry-run"],
            vec!["backup", "restore", &retail, "-t", RETAIL, "--dry-run"],
            vec!["backup", "export", &retail, &file],
            vec!["backup", "verify", &retail],
            vec!["backup", "prune", &retail, "--dry-run"],
        ]
        .into_iter()
        .map(|args| {
            let r = run(&home, &args);
            (args, r)
        })
        .collect();
        // Classic's are found as ever.
        let found = [
            run(&home, &["backup", "list", &classic]),
            run(&home, &["backup", "verify", &classic]),
        ];
        drop(broken);
        for (args, r) in refused {
            let envelope = r.expect(1);
            let error = &envelope["error"];
            assert_io(error, &want);
            assert_eq!(error["fix"], want.fix.as_str(), "{way:?}: {args:?}");
            assert_eq!(
                error["details"]["path"],
                want.path.as_str(),
                "{way:?}: {args:?}: {envelope}"
            );
        }
        for r in found {
            r.expect(0);
        }
        assert!(!std::path::Path::new(&file).exists(), "{way:?}");
        assert_retail_backup_kept(&home, way);
    }
}

#[test]
fn prune_deletes_nothing_of_it_and_says_why_in_its_entry() {
    for way in WAYS {
        let home = home();
        let whole = run(&home, &["backup", "prune", "--dry-run"]).expect(0);
        let Some(broken) = Broken::new(&home, way) else {
            return;
        };
        let want = broken.expected();
        let dry = run(&home, &["backup", "prune", "--dry-run"]);
        let real = run(&home, &["backup", "prune"]);
        let alone = [
            run(&home, &["backup", "prune", "-t", RETAIL, "--dry-run"]),
            run(&home, &["backup", "prune", "-t", RETAIL]),
        ];
        drop(broken);
        for (r, dry_run) in [(dry, true), (real, false)] {
            let envelope = r.expect(0);
            assert_eq!(envelope["partial"], true, "{way:?}: {envelope}");
            assert_eq!(ids(&envelope), [CLASSIC, RETAIL], "{way:?}: {envelope}");
            let retail = entry(&envelope, RETAIL);
            assert_io(&retail["error"], &want);
            assert_eq!(
                (&retail["pruned"], &retail["kept"]),
                (&json!([]), &json!(0)),
                "{way:?}: {envelope}"
            );
            assert_one_warning(&envelope, &want, "retail: ");
            let classic = entry(&envelope, CLASSIC);
            assert_eq!(classic["error"], Value::Null, "{way:?}: {envelope}");
            if dry_run {
                assert_eq!(classic, entry(&whole, CLASSIC), "{way:?}");
            }
        }
        // Named alone, it fails with the error.
        for r in alone {
            let envelope = r.expect(1);
            assert_io(&envelope["error"], &want);
        }
        assert_retail_backup_kept(&home, way);
    }
}

#[test]
fn a_client_never_backed_up_has_no_backups_and_no_warning() {
    let home = Home::new(&["wow"]);
    Wtf::at(home.client(RETAIL_DIR))
        .saved_variables("Foo", 64)
        .build();
    let envelope = run(&home, &["backup", "list"]).expect(0);
    assert_eq!(envelope["partial"], false, "{envelope}");
    assert_eq!(envelope["data"]["targets"], json!([]), "{envelope}");
    let envelope = run(&home, &["backup", "list", "-t", RETAIL]).expect(0);
    assert_eq!(envelope["partial"], false, "{envelope}");
    let retail = entry(&envelope, RETAIL);
    assert_eq!(
        (&retail["error"], &retail["total"]),
        (&Value::Null, &json!(0)),
        "{envelope}"
    );
    assert!(about(&envelope, RETAIL).is_empty(), "{envelope}");
    let status = run(&home, &["status"]).expect(0);
    assert_eq!(status["partial"], false, "{status}");
    let backups = &row(&status, RETAIL)["backups"];
    assert_eq!(
        (&backups["count"], &backups["unreadable"]),
        (&json!(0), &json!(false)),
        "{status}"
    );
    assert!(about(&status, RETAIL).is_empty(), "{status}");
    assert!(
        recommends(&status, "backup_create"),
        "a client never backed up is still told to back up: {status}"
    );
}
