//! A change on a client one of whose `WTF` folders is there and cannot be listed
//! (omad-a8xig).
//!
//! Before a change moves an addon's folders it snapshots that addon's SavedVariables and
//! records each candidate file with its SHA-256, or as absent. A folder that did not list
//! was taken for an empty one, so the settings in it were recorded as absent, the change
//! went ahead without a word, and its undo then took those settings for files the new
//! version created and moved them out of `WTF/`, reporting success.
//!
//! Such a folder now stops the change with `io` before anything moves, as a settings file
//! that cannot be copied always did. The error names the client's `WTF` folder and never
//! the folder that failed, whose path holds account, realm and character names.
//!
//! A change's dry run is refused the same way, so a preview never passes what its run
//! refuses, and `status` and `doctor` name the client's unreadable `WTF` folder before a
//! change meets it (omad-w4bx2). A change to records alone moves no folder, has no
//! settings to tell apart, and is never refused for it.
#![cfg(test)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::common::addons::toc;
use crate::common::archives::zip_text;
use crate::common::graph::{Folder, Node, release_graph};
use crate::common::home::Home;

const ERA_DIR: &str = "_classic_era_";
const ACCOUNT: &str = "WTF/Account/ACC4711";
const CHARACTER: &str = "WTF/Account/ACC4711/Stormrage/Thrallina";
const SETTINGS: &str = "FooDB = { settings = \"mine\" }\n";

/// The folders of the walk, from the client folder's `WTF` down, each of which is locked
/// in turn.
const FOLDERS: [&str; 7] = [
    "WTF",
    "WTF/Account",
    ACCOUNT,
    "WTF/Account/ACC4711/SavedVariables",
    "WTF/Account/ACC4711/Stormrage",
    CHARACTER,
    "WTF/Account/ACC4711/Stormrage/Thrallina/SavedVariables",
];

/// One client with Foo at v1, installed from an archive, and Foo's settings for the
/// account and for one character. `v2` is the archive an update installs.
struct Fixture {
    home: Home,
    id: String,
    v2: String,
}

impl Fixture {
    fn new() -> Self {
        let home = Home::new(&["wow_classic_era"]);
        let status = home.run(&["status"]).expect(0);
        let row = &status["data"]["targets"][0];
        let id = row["id"].as_str().unwrap().to_owned();
        let interface = row["interface"].as_u64().unwrap().to_string();
        let dl = home.env.root().join("dl");
        fs::create_dir_all(&dl).unwrap();
        let zip = |tag: &str| {
            let path = dl.join(format!("Foo-{tag}.zip"));
            let version = format!("## Version: {tag}");
            let toc = toc(&interface, &[&version, "## SavedVariables: FooDB"]);
            let core = format!("-- {tag}\n");
            fs::write(
                &path,
                zip_text(&[("Foo/Foo.toc", &toc), ("Foo/core.lua", &core)]),
            )
            .unwrap();
            path.display().to_string()
        };
        let (v1, v2) = (zip("v1"), zip("v2"));
        home.run(&["install", "gh:o/foo", "--file", &v1, "-t", &id])
            .expect(0);
        let fixture = Self { home, id, v2 };
        for dir in [ACCOUNT, CHARACTER] {
            let sv = fixture.client().join(dir).join("SavedVariables");
            fs::create_dir_all(&sv).unwrap();
            fs::write(sv.join("Foo.lua"), SETTINGS).unwrap();
            fs::write(sv.join("Other.lua"), "OtherDB = {}\n").unwrap();
        }
        // A file written this instant is not trusted as a settled state.
        std::thread::sleep(std::time::Duration::from_millis(30));
        fixture
    }

    fn client(&self) -> PathBuf {
        self.home.client(ERA_DIR)
    }

    /// The update to v2, with `more` appended.
    fn update(&self, more: &[&str]) -> Vec<String> {
        let mut argv = vec![
            "install",
            "gh:o/foo",
            "--file",
            &self.v2,
            "-t",
            &self.id,
            "--reinstall",
        ];
        argv.extend(more);
        argv.into_iter().map(str::to_owned).collect()
    }

    /// Foo's live code file: which version is installed.
    fn installed(&self) -> String {
        fs::read_to_string(self.home.addons(ERA_DIR).join("Foo/core.lua")).unwrap()
    }

    /// Every file under `WTF/` with its content, by path relative to the client.
    fn settings(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        tree(&self.client(), &self.client().join("WTF"), &mut out);
        out.sort();
        out
    }

    /// How many transactions the history holds.
    fn transactions(&self) -> usize {
        let history = self.home.run(&["history"]).expect(0);
        history["data"]["entries"].as_array().unwrap().len()
    }

    fn run(&self, argv: &[String]) -> crate::common::home::Run {
        let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
        self.home.run(&argv)
    }
}

fn tree(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            tree(root, &path, out);
        } else {
            let rel = path.strip_prefix(root).unwrap().display().to_string();
            out.push((rel, fs::read_to_string(&path).unwrap()));
        }
    }
}

/// A folder at mode 000 until dropped, so the home can be removed.
struct Locked(PathBuf);

impl Locked {
    /// `None` when this user lists the folder anyway (root): the case cannot be made.
    fn new(folder: PathBuf) -> Option<Self> {
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
        let listable = fs::read_dir(&folder).is_ok();
        let locked = Self(folder);
        (!listable).then_some(locked)
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
}

/// The refusal: `io`, the client's `WTF` folder named, and no account, realm or
/// character anywhere in the envelope.
fn assert_refused(fixture: &Fixture, envelope: &Value, what: &str) {
    let wtf = fixture.client().join("WTF").display().to_string();
    let error = &envelope["error"];
    assert_eq!(error["code"], "io", "{what}: {envelope}");
    assert_eq!(
        error["message"],
        format!(
            "{wtf}: a folder on the way to its SavedVariables cannot be listed (Permission denied (os error 13)), so the files there cannot be told from missing ones"
        ),
        "{what}"
    );
    assert_eq!(
        error["fix"],
        format!(
            "make every folder under {wtf} listable again (for a permission problem, `chmod -R u+rX` on it), then run the command again"
        ),
        "{what}"
    );
    assert_eq!(error["details"]["path"], json!(wtf), "{what}");
    let text = envelope.to_string();
    for private in ["ACC4711", "Stormrage", "Thrallina"] {
        assert!(!text.contains(private), "{what}: {envelope}");
    }
}

/// The update is refused while a folder of the walk does not list: nothing moved, no
/// transaction recorded, the settings where they were. Once the folder lists again the
/// same update goes through, and its undo leaves every settings file byte for byte,
/// where it moved the ones it could not see out of `WTF/`.
#[test]
fn an_update_is_refused_while_a_wtf_folder_cannot_be_listed() {
    for folder in FOLDERS {
        let fixture = Fixture::new();
        let before = fixture.settings();
        let transactions = fixture.transactions();
        let Some(locked) = Locked::new(fixture.client().join(folder)) else {
            return;
        };
        let refused = fixture.run(&fixture.update(&[])).expect(1);
        assert_refused(&fixture, &refused, folder);
        assert_eq!(fixture.installed(), "-- v1\n", "{folder}: Foo moved");
        drop(locked);
        assert_eq!(fixture.settings(), before, "{folder}");
        assert_eq!(fixture.transactions(), transactions, "{folder}");

        fixture.run(&fixture.update(&[])).expect(0);
        assert_eq!(fixture.installed(), "-- v2\n", "{folder}");
        let undo = fixture.home.run(&["undo"]).expect(0);
        assert_eq!(fixture.installed(), "-- v1\n", "{folder}");
        assert_eq!(fixture.settings(), before, "{folder}: {undo}");
        assert_eq!(
            undo["data"]["saved_variables"]["restored"], 0,
            "{folder}: {undo}"
        );
    }
}

/// An undo snapshots the same files for its own undo, and compares them with the ones
/// its transaction recorded: it is refused the same way, in a dry run too, and goes
/// through once the folder lists again.
#[test]
fn an_undo_is_refused_while_a_wtf_folder_cannot_be_listed() {
    for folder in [ACCOUNT, "WTF/Account/ACC4711/SavedVariables", CHARACTER] {
        let fixture = Fixture::new();
        fixture.run(&fixture.update(&[])).expect(0);
        let before = fixture.settings();
        let Some(locked) = Locked::new(fixture.client().join(folder)) else {
            return;
        };
        for command in [&["undo", "--dry-run"][..], &["undo"]] {
            let refused = fixture.home.run(command).expect(1);
            assert_refused(&fixture, &refused, &format!("{folder} {command:?}"));
            assert_eq!(fixture.installed(), "-- v2\n", "{folder} {command:?}");
        }
        drop(locked);
        assert_eq!(fixture.settings(), before, "{folder}");
        fixture.home.run(&["undo"]).expect(0);
        assert_eq!(fixture.installed(), "-- v1\n", "{folder}");
        assert_eq!(fixture.settings(), before, "{folder}");
    }
}

/// Nothing there to list refuses nothing: a character with no `SavedVariables` folder
/// yet, one whose `SavedVariables` is a link that leads nowhere, and one where it is a
/// plain file. The update goes through and its undo leaves the account's settings alone.
#[test]
fn a_saved_variables_folder_that_is_not_there_refuses_nothing() {
    for case in ["absent", "dead link", "plain file"] {
        let fixture = Fixture::new();
        let sv = fixture.client().join(CHARACTER).join("SavedVariables");
        fs::remove_dir_all(&sv).unwrap();
        match case {
            "dead link" => {
                std::os::unix::fs::symlink(fixture.home.env.root().join("unmounted"), &sv).unwrap();
            }
            "plain file" => fs::write(&sv, "").unwrap(),
            _ => {}
        }
        let account = fixture
            .client()
            .join(ACCOUNT)
            .join("SavedVariables/Foo.lua");
        fixture.run(&fixture.update(&[])).expect(0);
        assert_eq!(fixture.installed(), "-- v2\n", "{case}");
        fixture.home.run(&["undo"]).expect(0);
        assert_eq!(fixture.installed(), "-- v1\n", "{case}");
        assert_eq!(fs::read_to_string(&account).unwrap(), SETTINGS, "{case}");
    }
}

/// A partial restore compares the backup's files with the live ones through the same
/// walk: it is refused the same way, in a dry run too, and the settings stay as played.
/// Once the folder lists again it brings the backed-up settings back.
#[test]
fn a_partial_restore_is_refused_while_a_wtf_folder_cannot_be_listed() {
    let fixture = Fixture::new();
    let created = fixture
        .home
        .run(&["backup", "create", "-t", &fixture.id])
        .expect(0);
    let backup = created["data"]["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // A play session since the backup.
    let sv = fixture.client().join(ACCOUNT).join("SavedVariables");
    fs::write(sv.join("Foo.lua"), "FooDB = { settings = \"played\" }\n").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    let before = fixture.settings();
    let restore = [
        "backup",
        "restore",
        &backup,
        "-t",
        &fixture.id,
        "--addon",
        "Foo",
    ];
    let preview = [&restore[..], &["--dry-run"]].concat();
    let Some(locked) = Locked::new(sv.clone()) else {
        return;
    };
    for command in [&preview[..], &restore] {
        let refused = fixture.home.run(command).expect(1);
        assert_refused(&fixture, &refused, &format!("{command:?}"));
    }
    drop(locked);
    assert_eq!(fixture.settings(), before);
    fixture.home.run(&restore).expect(0);
    assert_eq!(fs::read_to_string(sv.join("Foo.lua")).unwrap(), SETTINGS);
}

const ERA: &str = "era";
const RETAIL: &str = "retail";
const UNREADABLE: &str = "fm-external_artifacts-saved-variables-unreadable";

/// Retail and Era, each with `All` (gh:o/all) at v1, `Other` (gh:o/other) on Retail
/// alone, and All's settings on Era for the account and one character; All's v2 is out.
/// The desired file asks for Other on Era too, so `sync` would install it there.
struct Pair {
    home: Home,
}

impl Pair {
    fn new() -> Self {
        let home = Home::new(&["wow", "wow_classic_era"]);
        let status = home.run(&["status"]).expect(0);
        let interfaces: Vec<String> = status["data"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["interface"].as_u64().unwrap().to_string())
            .collect();
        let interfaces = interfaces.join(", ");
        let release = |name: &str, base: &str, tag: &str| {
            let folders = [Folder {
                name,
                interface: &interfaces,
                deps: &[],
                optional: &[],
            }];
            let node = Node {
                base,
                tag,
                folders: &folders,
            };
            release_graph(&home.http, &[node]);
        };
        release("All", "https://github.com/o/all", "v1");
        release("Other", "https://github.com/o/other", "v1");
        for id in [ERA, RETAIL] {
            home.run(&["install", "gh:o/all", "-t", id]).expect(0);
        }
        home.run(&["install", "gh:o/other", "-t", RETAIL]).expect(0);
        release("All", "https://github.com/o/all", "v2");
        home.write_desired(
            "[target.\"era\"]\naddons = [\"gh:o/all\", \"gh:o/other\"]\n\n[target.\"retail\"]\naddons = [\"gh:o/all\", \"gh:o/other\"]\n",
        );
        let pair = Self { home };
        for dir in [ACCOUNT, CHARACTER] {
            let sv = pair.era().join(dir).join("SavedVariables");
            fs::create_dir_all(&sv).unwrap();
            fs::write(sv.join("All.lua"), SETTINGS).unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
        pair
    }

    fn era(&self) -> PathBuf {
        self.home.client(ERA_DIR)
    }

    /// The version of All installed on `dir`.
    fn all(&self, dir: &str) -> String {
        let toc = fs::read_to_string(self.home.addons(dir).join("All/All.toc")).unwrap();
        let line = toc.lines().find(|l| l.starts_with("## Version:")).unwrap();
        line.trim_start_matches("## Version:").trim().to_owned()
    }
}

/// The entry of client `id` in an envelope's `data.targets`.
fn entry<'a>(envelope: &'a Value, id: &str) -> &'a Value {
    envelope["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"]["id"] == id || t["id"] == id)
        .unwrap_or_else(|| panic!("no entry for {id}: {envelope}"))
}

/// Era's error in an envelope: the envelope's own when the command failed as a whole (a
/// change on Era alone), else Era's entry's (`sync` and `copy` fail an item, not the run).
fn era_error(envelope: &Value) -> &Value {
    match &envelope["error"] {
        Value::Null => &entry(envelope, ERA)["error"],
        error => error,
    }
}

/// `assert_refused` for the Era client of a [`Pair`].
fn assert_era_refused(pair: &Pair, envelope: &Value, what: &str) {
    let wtf = pair.era().join("WTF").display().to_string();
    let error = era_error(envelope);
    assert_eq!(error["code"], "io", "{what}: {envelope}");
    assert_eq!(
        error["message"],
        format!(
            "{wtf}: a folder on the way to its SavedVariables cannot be listed (Permission denied (os error 13)), so the files there cannot be told from missing ones"
        ),
        "{what}"
    );
    assert_eq!(error["details"]["path"], json!(wtf), "{what}");
    let text = envelope.to_string();
    for private in ["ACC4711", "Stormrage", "Thrallina"] {
        assert!(!text.contains(private), "{what}: {envelope}");
    }
}

/// Every change that would move a folder on Era is refused in its dry run with the error
/// its run is refused with, for a locked account folder and a locked `SavedVariables`:
/// an update, a reinstall, a removal, a sync that installs there and a copy to it.
/// Nothing moves either way. The same commands go through once the folder lists again.
#[test]
fn a_dry_run_is_refused_as_its_run_is_while_a_wtf_folder_cannot_be_listed() {
    for folder in [ACCOUNT, "WTF/Account/ACC4711/SavedVariables"] {
        let pair = Pair::new();
        let synced = pair.home.env.config().join("omaddons/addons.toml");
        let synced = synced.display().to_string();
        let changes: [&[&str]; 5] = [
            &["update", "-t", ERA, "--refresh"],
            &["install", "gh:o/all", "-t", ERA, "--reinstall"],
            &["remove", "All", "-t", ERA],
            &["sync", &synced, "-t", ERA],
            &["copy", "--from", RETAIL, "--to", ERA],
        ];
        let Some(locked) = Locked::new(pair.era().join(folder)) else {
            return;
        };
        for change in changes {
            let preview = [change, &["--dry-run"]].concat();
            let r = pair.home.run(&preview);
            let refused = r.envelope();
            assert_era_refused(&pair, &refused, &format!("{folder} {}", r.context()));
            let ran = pair.home.run(change);
            assert_eq!(
                (r.code, era_error(&refused)),
                (ran.code, era_error(&ran.envelope())),
                "{folder} {change:?}: the preview and its run disagree\n{}",
                ran.context()
            );
        }
        assert_eq!(pair.all(ERA_DIR), "v1", "{folder}: All moved");
        assert!(
            !pair.home.addons(ERA_DIR).join("Other").exists(),
            "{folder}: Other moved in"
        );
        drop(locked);
        for change in changes {
            let preview = [change, &["--dry-run"]].concat();
            pair.home.run(&preview).expect(0);
        }
    }
}

/// Over every client the unreadable one is that client's failure: the dry run of an
/// update of both answers for Retail in full, as its run then does, and fails Era with
/// the run's error, `partial`.
#[test]
fn over_every_client_only_the_unreadable_one_is_refused() {
    let pair = Pair::new();
    let Some(_locked) = Locked::new(pair.era().join(ACCOUNT)) else {
        return;
    };
    let r = pair.home.run(&["update", "--refresh", "--dry-run"]);
    let preview = r.envelope();
    assert_eq!(preview["partial"], true, "{}", r.context());
    let ran = pair.home.run(&["update", "--refresh"]);
    let run = ran.envelope();
    assert_eq!(r.code, ran.code, "{}\n{}", r.context(), ran.context());
    assert_eq!(run["partial"], true, "{}", ran.context());
    let era = entry(&preview, ERA);
    assert_eq!(era["error"]["code"], "io", "{era}");
    assert_eq!(era["error"], entry(&run, ERA)["error"], "{}", ran.context());
    let to = |envelope: &Value| {
        let items = entry(envelope, RETAIL)["items"].as_array().unwrap().clone();
        let all = items.iter().find(|i| i["name"] == "All").cloned().unwrap();
        (all["status"].clone(), all["to_version"].clone())
    };
    assert_eq!(
        to(&preview),
        (json!("updated"), json!("v2")),
        "{}",
        r.context()
    );
    assert_eq!(
        to(&run),
        (json!("updated"), json!("v2")),
        "{}",
        ran.context()
    );
    assert_eq!(pair.all("_retail_"), "v2");
    assert_eq!(pair.all(ERA_DIR), "v1");
}

/// A change that moves no folder has no settings to tell apart: a pin, its dry run, and
/// a dry run with nothing to do go through while a folder of the walk cannot be listed.
#[test]
fn a_change_that_moves_no_folder_is_not_refused() {
    let pair = Pair::new();
    let Some(_locked) = Locked::new(pair.era().join(ACCOUNT)) else {
        return;
    };
    pair.home
        .run(&["pin", "All", "-t", ERA, "--dry-run"])
        .expect(0);
    pair.home.run(&["pin", "All", "-t", ERA]).expect(0);
    let r = pair
        .home
        .run(&["install", "gh:o/all", "-t", ERA, "--dry-run"]);
    let unchanged = r.expect(0);
    assert_eq!(unchanged["error"], Value::Null, "{}", r.context());
    pair.home.run(&["unpin", "All", "-t", ERA]).expect(0);
}

/// `status` and `doctor` name the client whose `WTF` folder cannot be listed, with the
/// fix the refused change gives and no account, realm or character, and say nothing of
/// the other client. Once the folder lists again the issue is gone.
#[test]
fn status_and_doctor_name_the_unreadable_wtf_folder() {
    let pair = Pair::new();
    let wtf = pair.era().join("WTF").display().to_string();
    let fix = format!(
        "make every folder under {wtf} listable again (for a permission problem, `chmod -R u+rX` on it)"
    );
    let ids = |row: &Value| -> Vec<String> {
        row["issues"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let whole = pair.home.run(&["status"]).expect(0);
    assert!(
        !ids(entry(&whole, ERA)).contains(&UNREADABLE.to_owned()),
        "{whole}"
    );
    for folder in [
        CHARACTER,
        "WTF/Account/ACC4711/Stormrage/Thrallina/SavedVariables",
    ] {
        let Some(locked) = Locked::new(pair.era().join(folder)) else {
            return;
        };
        let r = pair.home.run(&["status"]);
        let status = r.envelope();
        let era = entry(&status, ERA);
        let issue = era["issues"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == UNREADABLE)
            .unwrap_or_else(|| panic!("{folder}: {}", r.context()));
        assert_eq!(
            (
                &issue["severity"],
                &issue["remediation"]["command"],
                &issue["remediation"]["argv"]
            ),
            (&json!("P1"), &json!(fix), &Value::Null),
            "{folder}: {issue}"
        );
        assert_eq!(
            ids(entry(&status, RETAIL)),
            ids(entry(&whole, RETAIL)),
            "{folder}"
        );
        let r = pair.home.run(&["doctor"]);
        let doctor = r.envelope();
        let found: Vec<&Value> = doctor["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["id"] == UNREADABLE)
            .collect();
        assert_eq!(found.len(), 1, "{folder}: {}", r.context());
        assert_eq!(found[0]["target"]["id"], ERA, "{folder}");
        assert_eq!(
            found[0]["evidence"],
            json!({ "path": wtf, "reason": "unreadable" }),
            "{folder}"
        );
        for envelope in [&status, &doctor] {
            let text = envelope.to_string();
            for private in ["ACC4711", "Stormrage", "Thrallina"] {
                assert!(!text.contains(private), "{folder}: {envelope}");
            }
        }
        drop(locked);
        let status = pair.home.run(&["status"]).expect(0);
        assert!(
            !ids(entry(&status, ERA)).contains(&UNREADABLE.to_owned()),
            "{folder}: {status}"
        );
    }
    let explained = pair.home.run(&["doctor", "explain", UNREADABLE]).envelope();
    let text = explained.to_string();
    assert!(
        text.contains("a folder under a client's WTF cannot be listed")
            && text.contains(UNREADABLE),
        "{explained}"
    );
}
