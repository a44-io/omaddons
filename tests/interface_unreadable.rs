//! A client whose `Interface/AddOns` cannot be reached because a folder on the way to it
//! cannot be listed (omad-s8vuo): `Interface` a link that leads nowhere, `Interface` a
//! directory this user may not enter, or the client folder one.
//!
//! Such a client is not one that has no AddOns folder yet. What its folder holds is not
//! known, so it is answered for as a client whose `Interface/AddOns` cannot be read is
//! (omad-mvq1w, `tests/status_unreadable.rs`; omad-a6hhf, `tests/errors_unreadable.rs`):
//! the reports flag it `addons_unreadable`, one warning mirrors the `io` error and names
//! the folder that failed, the other clients are answered in full, and every change on it
//! is refused with that error, in a dry run too. No recorded addon is called missing and
//! no reinstall is offered.
#![cfg(test)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::common::addons::{addon_folder, toc};
use crate::common::archives::zip_text;
use crate::common::buggrabber::{BugDb, BugEntry, NOW, TimeKind, Writer, stack_era_c, write_files};
use crate::common::graph::{Folder, Node, release_graph};
use crate::common::home::Home;

/// The client that cannot be read, and the others.
const ERA: &str = "era";
const OTHERS: [&str; 2] = ["classic", "retail"];
const ERA_DIR: &str = "_classic_era_";

/// The client folder of a Battle.net product.
fn dir_of(product: &str) -> &'static str {
    match product {
        "wow" => "_retail_",
        "wow_classic" => "_classic_",
        "wow_classic_era" => ERA_DIR,
        other => panic!("no folder for {other}"),
    }
}

/// Retail, Classic and Classic Era. On each: Foo installed from `dl/Foo-<id>.zip`; `Bar`,
/// put there by hand, which `catalog.d` knows as `gh:o/bar`; `Loose`, which nothing
/// knows; and a BugGrabber file with one error of Foo's, saved long enough ago to be read
/// as a settled state.
fn home() -> Home {
    let home = Home::new(&["wow", "wow_classic", "wow_classic_era"]);
    let catalog_d = home.env.config().join("omaddons/catalog.d");
    fs::create_dir_all(&catalog_d).unwrap();
    fs::write(
        catalog_d.join("50-bar.toml"),
        "schema_version = \"1.0\"\n\n[[addon]]\nname = \"Bar\"\nref = \"gh:o/bar\"\nfolders = [\"Bar\"]\n",
    )
    .unwrap();
    let status = home.run(&["status"]).expect(0);
    let rows = status["data"]["targets"].as_array().unwrap().clone();
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    for row in &rows {
        let id = row["id"].as_str().unwrap();
        let interface = row["interface"].as_u64().unwrap().to_string();
        let zip = dl.join(format!("Foo-{id}.zip"));
        fs::write(&zip, zip_text(&[("Foo/Foo.toc", &toc(&interface, &[]))])).unwrap();
        let path = zip.display().to_string();
        home.run(&["install", "gh:o/foo", "--file", &path, "-t", id])
            .expect(0);
        let dir = dir_of(row["product"].as_str().unwrap());
        for folder in ["Bar", "Loose"] {
            addon_folder(
                &home.addons(dir),
                folder,
                &[(&format!("{folder}.toc"), &toc(&interface, &[]))],
                &[],
            );
        }
        let message = format!(
            "{} attempt to index a nil value",
            stack_era_c("Foo", "core.lua", 12)
        );
        let db =
            BugDb::new(Writer::Modern, 5).entry(BugEntry::new(&message, 5, (TimeKind::Unix, NOW)));
        write_files(&home.client(dir).join("WTF"), &[db.file()]);
    }
    // A file written this instant is not trusted as a settled state.
    std::thread::sleep(std::time::Duration::from_millis(30));
    home
}

/// A way a folder on the way to Era's `Interface/AddOns` fails to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// `Interface` is a link to a directory that is not there (a drive not mounted).
    DeadLink,
    /// `Interface` has mode 000.
    Locked,
    /// The client folder has mode 000.
    ClientLocked,
}

const WAYS: [Way; 3] = [Way::DeadLink, Way::Locked, Way::ClientLocked];

/// Era broken one [`Way`] until dropped: a mode is put back, so the home can be removed.
struct Broken {
    way: Way,
    /// The folder that does not list.
    folder: PathBuf,
    /// Where the dead link points.
    nowhere: PathBuf,
}

impl Broken {
    /// `None` when this user lists the folder anyway (root): the case cannot be made.
    fn new(home: &Home, way: Way) -> Option<Self> {
        let client = home.client(ERA_DIR);
        let interface = client.join("Interface");
        let nowhere = home.env.root().join("unmounted/Interface");
        let lock = |folder: &PathBuf| {
            fs::set_permissions(folder, fs::Permissions::from_mode(0o000)).unwrap();
        };
        let folder = match way {
            Way::DeadLink => {
                // What `Interface` held is kept beside the home's clients.
                fs::rename(&interface, home.env.root().join("Interface.kept")).unwrap();
                symlink(&nowhere, &interface).unwrap();
                interface
            }
            Way::Locked => {
                lock(&interface);
                interface
            }
            Way::ClientLocked => {
                lock(&client);
                client
            }
        };
        let broken = Self {
            way,
            folder,
            nowhere,
        };
        fs::read_dir(&broken.folder).is_err().then_some(broken)
    }

    /// The `io` error's message: it names the folder that failed.
    fn message(&self) -> String {
        let folder = self.folder.display();
        match self.way {
            Way::DeadLink => format!(
                "{folder} is a link that leads nowhere: {} is not there",
                self.nowhere.display()
            ),
            Way::Locked | Way::ClientLocked => {
                format!("{folder}: Permission denied (os error 13)")
            }
        }
    }

    /// Its fix: about where the link points, or about that folder's permissions.
    fn fix(&self) -> String {
        let folder = self.folder.display();
        match self.way {
            Way::DeadLink => format!(
                "restore or mount {}, or make {folder} a real directory",
                self.nowhere.display()
            ),
            Way::Locked | Way::ClientLocked => format!("check the permissions of {folder}"),
        }
    }
}

impl Drop for Broken {
    fn drop(&mut self) {
        if self.way != Way::DeadLink {
            let _ = fs::set_permissions(&self.folder, fs::Permissions::from_mode(0o755));
        }
    }
}

/// The entry of the client `id` in an envelope's `data.targets` (`status` rows carry the
/// id themselves, every other report under `target`).
fn entry<'a>(envelope: &'a Value, id: &str) -> &'a Value {
    envelope["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id || t["target"]["id"] == id)
        .unwrap_or_else(|| panic!("no entry for {id}: {envelope}"))
}

/// What every report about the home with Era broken says: a success, partial, the three
/// clients listed, the other two exactly as `whole` (the same command with every client
/// readable) answered for them, Era flagged, and one warning about Era alone that
/// mirrors the `io` error naming the folder that failed.
fn assert_flagged(envelope: &Value, whole: &Value, broken: &Broken) {
    let way = broken.way;
    assert_eq!(envelope["ok"], true, "{way:?}: {envelope}");
    assert_eq!(envelope["partial"], true, "{way:?}: {envelope}");
    assert_eq!(
        envelope["data"]["targets"].as_array().unwrap().len(),
        3,
        "{way:?}: {envelope}"
    );
    for other in OTHERS {
        assert_eq!(
            entry(envelope, other),
            entry(whole, other),
            "{way:?}: {other}"
        );
    }
    assert_eq!(
        entry(envelope, ERA)["addons_unreadable"],
        true,
        "{way:?}: {envelope}"
    );
    let warnings: Vec<&Value> = envelope["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["code"] == "io")
        .collect();
    assert_eq!(warnings.len(), 1, "{way:?}: {envelope}");
    let warning = warnings[0];
    assert_eq!(warning["targets"], json!([ERA]), "{way:?}: {warning}");
    assert_eq!(warning["message"], broken.message(), "{way:?}: {warning}");
    assert_eq!(warning["fix"], broken.fix(), "{way:?}: {warning}");
}

/// `status` and `list`: the client is flagged, never said to have lost its folders. Its
/// issue is the unreadable folder with the fix for it, and no reinstall is offered.
#[test]
fn status_and_list_flag_the_client_and_call_no_folder_missing() {
    for way in WAYS {
        let home = home();
        let whole_status = home.run(&["status"]).expect(0);
        let whole_list = home.run(&["list"]).expect(0);
        assert_eq!(whole_status["partial"], false, "{whole_status}");
        let Some(broken) = Broken::new(&home, way) else {
            continue;
        };

        let status = home.run(&["status"]).expect(0);
        assert_flagged(&status, &whole_status, &broken);
        let era = entry(&status, ERA);
        assert_eq!(era["missing"], false, "{way:?}: {era}");
        assert_eq!(era["attention"], json!(["addons_unreadable"]), "{way:?}");
        let issues: Vec<(&str, &str)> = era["issues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| {
                (
                    i["id"].as_str().unwrap(),
                    i["remediation"]["command"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            issues,
            [(
                "fm-external_artifacts-addons-unreadable",
                broken.fix().as_str()
            )],
            "{way:?}: {era}"
        );
        // The record is still shown: one addon, none of its folders counted or missing.
        assert_eq!(era["addons"]["total"], 1, "{way:?}: {era}");
        for (class, count) in era["folders"].as_object().unwrap() {
            assert_eq!(count, 0, "{way:?}: folders.{class}");
        }
        let text = status.to_string();
        assert!(!text.contains("--reinstall"), "{way:?}: {status}");
        assert!(!text.contains("folder-missing"), "{way:?}: {status}");

        let list = home.run(&["list"]).expect(0);
        assert_flagged(&list, &whole_list, &broken);
        // One client alone answers the same way.
        let alone = home.run(&["status", "-t", ERA]).expect(0);
        assert_eq!(alone["partial"], true, "{way:?}: {alone}");
        assert_eq!(entry(&alone, ERA), era, "{way:?}");
    }
}

/// `errors` and the `adopt` report read nothing of the client and say so, where they took
/// its folder for an empty one: no error of an addon whose folder is "gone", and no
/// unmanaged folder counted as none.
#[test]
fn errors_and_the_adopt_report_say_the_client_was_not_read() {
    for way in WAYS {
        let home = home();
        let whole_errors = home.run(&["errors"]).expect(0);
        let whole_adopt = home.run(&["adopt", "--no-verify"]).expect(0);
        assert_eq!(entry(&whole_adopt, ERA)["unmanaged"], 2, "{whole_adopt}");
        let Some(broken) = Broken::new(&home, way) else {
            continue;
        };

        let errors = home.run(&["errors"]).expect(0);
        assert_flagged(&errors, &whole_errors, &broken);
        let era = entry(&errors, ERA);
        assert_eq!(era["capture"], "none", "{way:?}: {era}");
        assert_eq!(era["addons"], json!([]), "{way:?}: {era}");

        let adopt = home.run(&["adopt", "--no-verify"]).expect(0);
        assert_flagged(&adopt, &whole_adopt, &broken);
        let era = entry(&adopt, ERA);
        assert_eq!(
            (&era["unmanaged"], &era["groups"]),
            (&json!(0), &json!([])),
            "{way:?}: {era}"
        );
    }
}

/// Every change on the client is refused with the error the reports warn of, in a dry
/// run as in the run, so a preview never passes that its run would refuse. Nothing is
/// created behind the link, and what the client held is untouched.
#[test]
fn a_change_on_the_client_is_refused_in_a_dry_run_too() {
    for way in WAYS {
        let home = home();
        let zip = home.env.root().join("dl/Foo-era.zip").display().to_string();
        let Some(broken) = Broken::new(&home, way) else {
            continue;
        };
        let install = [
            "install",
            "gh:o/foo",
            "--file",
            &zip,
            "-t",
            ERA,
            "--reinstall",
        ];
        let preview = [&install[..], &["--dry-run"]].concat();
        for command in [
            &preview[..],
            &install,
            &["remove", "Foo", "-t", ERA, "--dry-run"],
            &["remove", "Foo", "-t", ERA],
        ] {
            let refused = home.run(command).expect(1);
            let error = &refused["error"];
            assert_eq!(error["code"], "io", "{way:?} {command:?}: {refused}");
            assert_eq!(
                error["message"],
                broken.message(),
                "{way:?} {command:?}: {refused}"
            );
            assert_eq!(error["fix"], broken.fix(), "{way:?} {command:?}");
        }
        assert!(!broken.nowhere.exists(), "{way:?}: made behind the link");
        // The other clients change as ever.
        let zip = home
            .env
            .root()
            .join("dl/Foo-retail.zip")
            .display()
            .to_string();
        home.run(&[
            "install",
            "gh:o/foo",
            "--file",
            &zip,
            "-t",
            "retail",
            "--reinstall",
        ])
        .expect(0);
        // Readable again, the client is as it was: its record kept, its folder there.
        drop(broken);
        if way == Way::DeadLink {
            let interface = home.client(ERA_DIR).join("Interface");
            fs::remove_file(&interface).unwrap();
            fs::rename(home.env.root().join("Interface.kept"), &interface).unwrap();
        }
        let status = home.run(&["status", "-t", ERA]).expect(0);
        assert_eq!(status["partial"], false, "{way:?}: {status}");
        let era = entry(&status, ERA);
        assert_eq!(era["addons_unreadable"], false, "{way:?}: {era}");
        assert_eq!(era["issues"], json!([]), "{way:?}: {era}");
        assert_eq!(era["folders"]["managed"], 1, "{way:?}: {era}");
    }
}

/// A client with no `Interface` at all is still one whose AddOns folder does not exist
/// yet: nothing about it is unreadable, and an install makes the folder.
#[test]
fn a_client_with_no_interface_folder_is_still_one_to_install_into() {
    let home = home();
    let interface = home.client(ERA_DIR).join("Interface");
    fs::rename(&interface, home.env.root().join("Interface.kept")).unwrap();

    let status = home.run(&["status"]).expect(0);
    let era = entry(&status, ERA);
    assert_eq!(era["addons_unreadable"], false, "{era}");
    assert_eq!(status["warnings"], json!([]), "{status}");
    // Its recorded folder is gone, and saying so is right here.
    assert_eq!(era["attention"], json!(["addon_folder_missing"]), "{era}");

    let zip = home.env.root().join("dl/Foo-era.zip").display().to_string();
    home.run(&[
        "install",
        "gh:o/foo",
        "--file",
        &zip,
        "-t",
        ERA,
        "--reinstall",
    ])
    .expect(0);
    assert!(interface.join("AddOns/Foo/Foo.toc").is_file());
}

// ---------------------------------------------------------------------------------------
// The client's marker cannot be read (omad-yt53w).
//
// A preview that finds nothing to change covers every client it selected, by its marker
// among other things. A marker that is there and cannot be read is that client's
// failure, never the run's: the other clients are answered as before, the client's
// entry carries the `io` error, and the token covers it without its marker.

/// What a preview says of a marker it cannot read.
const UNWITNESSED: &str = "Interface/.omaddons/target.json cannot be read (Permission denied (os error 13)), so the target cannot be witnessed for this preview";

/// The ways Era's marker cannot be read: `Interface` or the client folder at mode 000,
/// or (`None`) the marker file itself, with every folder readable.
const UNREAD: [Option<Way>; 3] = [Some(Way::Locked), Some(Way::ClientLocked), None];

/// Era's marker made unreadable one of the [`UNREAD`] ways, until dropped.
struct Unread {
    /// The folder on the way to it that does not list.
    _folder: Option<Broken>,
    /// The marker itself, at mode 000.
    marker: Option<PathBuf>,
}

impl Unread {
    /// `None` when this user reads it anyway (root): the case cannot be made.
    fn new(home: &Home, way: Option<Way>) -> Option<Self> {
        let Some(way) = way else {
            let marker = home.client(ERA_DIR).join("Interface/.omaddons/target.json");
            fs::set_permissions(&marker, fs::Permissions::from_mode(0o000)).unwrap();
            let unread = Self {
                _folder: None,
                marker: Some(marker.clone()),
            };
            return fs::read(&marker).is_err().then_some(unread);
        };
        Broken::new(home, way).map(|folder| Self {
            _folder: Some(folder),
            marker: None,
        })
    }
}

impl Drop for Unread {
    fn drop(&mut self) {
        if let Some(marker) = &self.marker {
            let _ = fs::set_permissions(marker, fs::Permissions::from_mode(0o644));
        }
    }
}

/// The commands whose preview finds nothing to change on any client of [`idle_home`].
const IDLE: [&[&str]; 4] = [
    &["update", "--offline"],
    &["unpin", "Foo"],
    &["unskip", "Foo"],
    &["sync", "--offline"],
];

/// One more, which lists each client's folders first: it reaches the marker only when
/// the folders on the way to it can be read.
const ADOPT: &[&str] = &["adopt", "--apply", "--offline"];

/// [`home`] with a desired set every client matches and `Bar` adopted, so `sync` and
/// `adopt --apply` find nothing to change either.
fn idle_home() -> Home {
    let home = home();
    home.write_desired(
        "[target.\"retail\"]\naddons = []\n\n[target.\"classic\"]\naddons = []\n\n[target.\"era\"]\naddons = []\n",
    );
    home.run(ADOPT).expect(0);
    home
}

/// `argv` and `more`.
fn with<'a>(argv: &[&'a str], more: &[&'a str]) -> Vec<&'a str> {
    argv.iter().chain(more).copied().collect()
}

/// Every entry of an envelope's `data.targets` but Era's.
fn others(envelope: &Value) -> Vec<&Value> {
    envelope["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["target"]["id"] != ERA)
        .collect()
}

/// What a run that changes nothing says while Era's marker cannot be read: a success,
/// partial; every other client exactly as `whole` (the same preview with the marker
/// readable) answered for it; Era's entry with the `io` error and the items `whole`
/// gave it, since nothing was to change there; one warning about Era alone that mirrors
/// the error.
fn assert_unwitnessed(envelope: &Value, whole: &Value, what: &str) {
    assert_eq!(
        (&envelope["ok"], &envelope["partial"]),
        (&json!(true), &json!(true)),
        "{what}: {envelope}"
    );
    assert_eq!(others(envelope), others(whole), "{what}");
    let era = entry(envelope, ERA);
    let error = &era["error"];
    assert_eq!(
        (
            &error["code"],
            &error["message"],
            &error["details"]["reason"],
            &era["tx"],
        ),
        (
            &json!("io"),
            &json!(UNWITNESSED),
            &json!("unindexable"),
            &Value::Null,
        ),
        "{what}: {era}"
    );
    let judged = whole["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"]["id"] == ERA)
        .map_or_else(|| json!([]), |t| t["items"].clone());
    assert_eq!(era["items"], judged, "{what}: {era}");
    let warnings: Vec<&Value> = envelope["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["code"] == "io")
        .collect();
    assert_eq!(warnings.len(), 1, "{what}: {envelope}");
    assert_eq!(
        (&warnings[0]["targets"], &warnings[0]["message"]),
        (&json!([ERA]), &json!(format!("{ERA}: {UNWITNESSED}"))),
        "{what}: {envelope}"
    );
}

/// A preview that finds nothing to change answers for the other clients as it does on a
/// readable home, and fails Era alone. Its token covers Era without the marker: the run
/// bound to it changes nothing and says the same, and once the marker reads again the
/// token is stale. Named alone, Era's failure is the command's, as any refusal on one
/// client is.
#[test]
fn a_preview_with_nothing_to_change_fails_only_the_client_it_cannot_witness() {
    for way in UNREAD {
        let home = idle_home();
        let commands: Vec<&[&str]> = IDLE
            .iter()
            .copied()
            .chain(way.is_none().then_some(ADOPT))
            .collect();
        let whole: Vec<Value> = commands
            .iter()
            .map(|argv| {
                let r = home.run(&with(argv, &["--dry-run"]));
                let envelope = r.expect(0);
                assert_eq!(envelope["partial"], false, "{}", r.context());
                envelope
            })
            .collect();
        let Some(unread) = Unread::new(&home, way) else {
            continue;
        };

        let mut tokens = Vec::new();
        for (argv, whole) in commands.iter().zip(&whole) {
            let what = format!("{way:?}: {argv:?}");
            let r = home.run(&with(argv, &["--dry-run"]));
            assert_unwitnessed(&r.expect(0), whole, &what);
            let token = r.envelope()["data"]["precondition"]
                .as_str()
                .unwrap_or_else(|| panic!("{what}: no token: {}", r.context()))
                .to_owned();
            assert_ne!(json!(token), whole["data"]["precondition"], "{what}");

            let r = home.run(&with(argv, &["--if-match", &token]));
            assert_unwitnessed(&r.expect(0), whole, &format!("{what}, bound"));

            let r = home.run(&with(argv, &["--dry-run", "-t", ERA]));
            let alone = r.expect(1);
            assert_eq!(
                (&alone["error"]["code"], &alone["error"]["message"]),
                (&json!("io"), &json!(UNWITNESSED)),
                "{what}: {}",
                r.context()
            );
            tokens.push(token);
        }
        // For people: Era's line says why, and the others read as they did.
        let human = home.exec(&["update", "--offline", "--dry-run"].map(str::to_owned));
        assert_eq!(human.code, 0, "{way:?}: {}", human.context());
        assert!(
            human
                .stdout
                .contains(&format!("{ERA}: failed: io: {UNWITNESSED}")),
            "{way:?}: {}",
            human.context()
        );

        drop(unread);
        for (argv, token) in commands.iter().zip(&tokens) {
            let r = home.run(&with(argv, &["--if-match", token]));
            let stale = r.expect(1);
            assert_eq!(
                (
                    &stale["error"]["code"],
                    &stale["error"]["details"]["changed"],
                ),
                (&json!("plan_stale"), &json!(["observed"])),
                "{way:?}: {}",
                r.context()
            );
        }
    }
}

/// A preview with work elsewhere witnesses the clients it changes and no other: Era,
/// with nothing to change, is not read, so its marker fails nothing. The run bound to
/// that preview changes the other clients and nothing on Era.
#[test]
fn a_preview_with_work_elsewhere_is_bound_without_the_idle_clients_marker() {
    for way in UNREAD {
        let home = home();
        let status = home.run(&["status"]).expect(0);
        let interfaces: Vec<String> = status["data"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["interface"].as_u64().unwrap().to_string())
            .collect();
        let interfaces = interfaces.join(", ");
        let release = |tag: &str| {
            let all = [Folder {
                name: "All",
                interface: &interfaces,
                deps: &[],
                optional: &[],
            }];
            let node = Node {
                base: "https://github.com/o/all",
                tag,
                folders: &all,
            };
            release_graph(&home.http, &[node]);
        };
        release("v1");
        for other in OTHERS {
            home.run(&["install", "gh:o/all", "-t", other]).expect(0);
        }
        release("v2");
        let Some(_unread) = Unread::new(&home, way) else {
            continue;
        };
        let all_of = |envelope: &Value, id: &str| {
            let items = entry(envelope, id)["items"].as_array().unwrap().clone();
            let all = items.iter().find(|i| i["name"] == "All");
            all.map(|i| (i["status"].clone(), i["to_version"].clone()))
        };
        let updated = Some((json!("updated"), json!("v2")));

        let r = home.run(&["update", "--refresh", "--dry-run"]);
        let preview = r.expect(0);
        assert_eq!(preview["partial"], false, "{way:?}: {}", r.context());
        assert_eq!(entry(&preview, ERA)["error"], Value::Null, "{way:?}");
        for other in OTHERS {
            assert_eq!(all_of(&preview, other), updated, "{way:?}: {}", r.context());
        }
        let token = preview["data"]["precondition"].as_str().unwrap();

        let r = home.run(&["update", "--if-match", token]);
        let bound = r.expect(0);
        assert_eq!(bound["partial"], false, "{way:?}: {}", r.context());
        for other in OTHERS {
            assert_eq!(all_of(&bound, other), updated, "{way:?}: {}", r.context());
            assert!(entry(&bound, other)["tx"].is_string(), "{way:?}: {other}");
        }
        let era = entry(&bound, ERA);
        assert_eq!(
            (&era["tx"], &era["error"], all_of(&bound, ERA)),
            (&Value::Null, &Value::Null, None),
            "{way:?}: {era}"
        );
    }
}
