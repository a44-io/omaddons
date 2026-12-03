//! Two clients sharing one AddOns directory (an `Interface/AddOns` symlinked between a
//! Classic Era and an Anniversary client): a folder one client's records own is
//! `shared` on the other, which may not record it too, not even with `--force`, so
//! one folder never has two owners. Records doubled before this was refused still
//! change, with a `target_addons_shared` warning.

use crate::common;

use std::fs;

use common::home::{Run, wait};
use common::http::Asset;
use serde_json::Value;
use support::{
    Shared, argv_of, assert_owned_on, assert_owned_on_era, assert_undo_conflict, codes, copied,
    history_len, missing_dependencies, release_for_every_client, shared_with_a_dependency,
    statuses, tx_of,
};

#[cfg(test)]
mod support {
    use std::path::{Path, PathBuf};

    use super::*;
    use common::addons::toc;
    use common::graph::{Folder, Node, release_graph};
    use common::home::Home;

    /// Era and Anniversary in one Battle.net root, Anniversary's AddOns a symlink to
    /// Era's, and an addon folder `Both` that loads on both.
    pub struct Shared {
        pub home: Home,
        pub both: PathBuf,
    }

    impl Shared {
        pub fn new() -> Self {
            Self::with(&["wow_classic_era", "wow_anniversary"])
        }

        /// [`Shared::new`] in a root that holds these products (Era and Anniversary
        /// among them).
        pub fn with(products: &[&str]) -> Self {
            let home = Home::new(products);
            let both = home.env.root().join("src/Both");
            fs::create_dir_all(&both).unwrap();
            fs::write(
                both.join("Both.toc"),
                toc("11509, 20506", &["## Version: 1.0"]),
            )
            .unwrap();
            fs::write(both.join("b.lua"), "-- both").unwrap();
            let s = Self { home, both };
            s.link();
            s
        }

        /// Anniversary's AddOns becomes a symlink to Era's.
        pub fn link(&self) {
            let era = self.home.addons("_classic_era_");
            let anniversary = self.home.addons("_anniversary_");
            fs::create_dir_all(&era).unwrap();
            if anniversary.exists() {
                fs::remove_dir_all(&anniversary).unwrap();
            }
            std::os::unix::fs::symlink(&era, &anniversary).unwrap();
        }

        pub fn file_ref(&self) -> String {
            format!("file:{}", self.both.display())
        }

        pub fn run(&self, args: &[&str]) -> Run {
            self.home.run(args)
        }

        /// Copies `Both` into `folder` by hand and adopts it on Anniversary, which writes
        /// only the record. Returns that transaction.
        pub fn adopt_by_hand(&self, folder: &Path) -> String {
            fs::create_dir_all(folder).unwrap();
            for file in ["Both.toc", "b.lua"] {
                fs::copy(self.both.join(file), folder.join(file)).unwrap();
            }
            let file_ref = self.file_ref();
            tx_of(&self.run(&[
                "adopt",
                "Both",
                "-t",
                "anniversary",
                "--ref",
                &file_ref,
                "--no-verify",
            ]))
        }

        /// The addon names `list` shows on `target`.
        pub fn listed(&self, target: &str) -> Vec<String> {
            let envelope = self.run(&["list", "-t", target]).expect(0);
            envelope["data"]["targets"][0]["addons"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a["name"].as_str().unwrap().to_owned())
                .collect()
        }
    }

    /// The transaction a successful run committed on its one client.
    pub fn tx_of(r: &Run) -> String {
        let data = &r.expect(0)["data"];
        let tx = data["tx"].as_str().or(data["targets"][0]["tx"].as_str());
        tx.unwrap_or_else(|| panic!("no transaction: {}", r.context()))
            .to_owned()
    }

    /// History lines on both clients.
    pub fn history_len(s: &Shared) -> usize {
        ["era", "anniversary"]
            .iter()
            .map(|target| {
                let envelope = s.run(&["history", "-t", target]).expect(0);
                envelope["data"]["entries"].as_array().unwrap().len()
            })
            .sum()
    }

    /// `undo <tx>` (on Era) is refused because Anniversary's `newer` transaction changed
    /// `Both` since: `undo_conflict` naming the folder, that client and that
    /// transaction. Returns the fix.
    pub fn assert_undo_conflict(s: &Shared, tx: &str, newer: &str, dry_run: bool) -> Vec<String> {
        let mut args = vec!["undo", tx];
        if dry_run {
            args.push("--dry-run");
        }
        let r = s.run(&args);
        let envelope = r.expect(4);
        let error = &envelope["error"];
        assert_eq!(error["code"], "undo_conflict", "{}", r.context());
        assert_eq!(
            error["details"],
            serde_json::json!({
                "tx": tx,
                "folder": "Both",
                "target": "anniversary",
                "conflicting": [{ "tx": newer, "kind": "adopt", "folders": ["Both"] }],
            }),
            "{}",
            r.context()
        );
        argv_of(&error["fix_argv"])
    }

    pub fn argv_of(value: &Value) -> Vec<String> {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_owned())
            .collect()
    }

    pub fn codes(envelope: &Value) -> Vec<String> {
        envelope["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["code"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The refusal names the owner and its client, and its fix is the same command there.
    pub fn assert_owned_on_era(r: &Run) {
        assert_owned_on(r, "era");
    }

    /// [`assert_owned_on_era`], for `Both` recorded on the client `target`.
    pub fn assert_owned_on(r: &Run, target: &str) {
        let envelope = r.expect(4);
        let error = &envelope["error"];
        assert_eq!(error["code"], "ownership_conflict", "{}", r.context());
        let details = if error["details"]["folders"].is_array() {
            &error["details"]["folders"][0]
        } else {
            &error["details"]
        };
        assert_eq!(
            (
                &details["owner"],
                &details["owner_target"],
                &details["reason"]
            ),
            (
                &Value::from("Both"),
                &Value::from(target),
                &Value::from("owned_on_shared_target")
            ),
            "{}",
            r.context()
        );
        let fix = argv_of(&error["fix_argv"]);
        let t = fix.iter().position(|a| a == "-t").unwrap();
        assert_eq!(fix[t + 1], target, "{fix:?}");
    }

    /// [`Shared::new`] with two GitHub releases the catalog names: `gh:o/dep` (the
    /// folder `Dep`) and `gh:o/req` (the folder `Req`, whose TOC requires `Dep`). Both
    /// load on both clients.
    pub fn shared_with_a_dependency() -> Shared {
        let s = Shared::new();
        let interface = "11509, 20506";
        let dep = [Folder {
            name: "Dep",
            interface,
            deps: &[],
            optional: &[],
        }];
        let req = [Folder {
            name: "Req",
            interface,
            deps: &["Dep"],
            optional: &[],
        }];
        release_graph(
            &s.home.http,
            &[
                Node {
                    base: "https://github.com/o/dep",
                    tag: "v1",
                    folders: &dep,
                },
                Node {
                    base: "https://github.com/o/req",
                    tag: "v1",
                    folders: &req,
                },
            ],
        );
        let dir = s.home.env.config().join("omaddons/catalog.d");
        fs::create_dir_all(&dir).unwrap();
        let entry = |name: &str, repo: &str| {
            format!("\n[[addon]]\nname = {name:?}\nref = \"gh:o/{repo}\"\nfolders = [{name:?}]\n")
        };
        let text = format!(
            "schema_version = \"1.0\"\n{}{}",
            entry("Dep", "dep"),
            entry("Req", "req")
        );
        fs::write(dir.join("50-deps.toml"), text).unwrap();
        s
    }

    /// One GitHub release, `gh:o/all` (the folder `All`), which loads on retail too.
    pub fn release_for_every_client(s: &Shared) {
        let all = [Folder {
            name: "All",
            interface: "11509, 20506, 120105",
            deps: &[],
            optional: &[],
        }];
        release_graph(
            &s.home.http,
            &[Node {
                base: "https://github.com/o/all",
                tag: "v1",
                folders: &all,
            }],
        );
    }

    /// Each item of a `copy` as `(name, status, skip_reason)`.
    pub fn copied(envelope: &Value) -> Vec<(String, String, Option<String>)> {
        envelope["data"]["targets"][0]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| {
                (
                    i["name"].as_str().unwrap_or_default().to_owned(),
                    i["status"].as_str().unwrap_or_default().to_owned(),
                    i["skip_reason"].as_str().map(str::to_owned),
                )
            })
            .collect()
    }

    /// The `missing_dependency` warnings of a run.
    pub fn missing_dependencies(envelope: &Value) -> Vec<Value> {
        envelope["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|w| w["code"] == "missing_dependency")
            .cloned()
            .collect()
    }

    /// Each item of a one-client change as `(name, status)`.
    pub fn statuses(envelope: &Value) -> Vec<(String, String)> {
        envelope["data"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| {
                (
                    i["name"].as_str().unwrap_or_default().to_owned(),
                    i["status"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect()
    }
}

#[test]
fn a_folder_one_client_records_is_never_recorded_by_the_other() {
    let s = Shared::new();
    let both = s.both.display().to_string();
    s.run(&["install", &both, "-t", "era"]).expect(0);

    // Anniversary sees it as shared, not unmanaged, and nothing to adopt.
    let status = s.run(&["status", "-t", "anniversary"]).expect(0);
    let t = &status["data"]["targets"][0];
    assert_eq!(
        (
            &t["folders"]["shared"],
            &t["folders"]["unmanaged"],
            &t["adoptable"]
        ),
        (&Value::from(1), &Value::from(0), &Value::from(0)),
        "{status}"
    );
    let unmanaged = s
        .run(&["list", "-t", "anniversary", "--unmanaged"])
        .expect(0);
    let folder = &unmanaged["data"]["targets"][0]["unmanaged"][0];
    assert_eq!(
        (&folder["class"], &folder["owned_on"][0]["target"]),
        (&Value::from("shared"), &Value::from("era")),
        "{unmanaged}"
    );

    // Adopting or installing it there is refused, --force included.
    let file_ref = s.file_ref();
    assert_owned_on_era(&s.run(&[
        "adopt",
        "Both",
        "-t",
        "anniversary",
        "--ref",
        &file_ref,
        "--no-verify",
    ]));
    assert_owned_on_era(&s.run(&["install", &both, "-t", "anniversary"]));
    assert_owned_on_era(&s.run(&["install", &both, "-t", "anniversary", "--force"]));

    // The bulk adopt over every client records nothing more.
    s.run(&["adopt", "--apply", "--no-verify"]).expect(0);
    assert_eq!(s.listed("era"), ["Both"]);
    assert!(s.listed("anniversary").is_empty());

    // Era still changes it as before.
    let r = s.run(&["remove", "Both", "-t", "era"]);
    let envelope = r.expect(0);
    assert!(
        !codes(&envelope).contains(&"target_addons_shared".to_owned()),
        "{}",
        r.context()
    );
    assert!(!s.home.addons("_classic_era_").join("Both").exists());
}

/// Records made on both clients before sharing was checked stay doubled: a change
/// through one goes ahead and says the other sees it too.
#[test]
fn doubled_records_change_with_a_warning() {
    let s = Shared::new();
    // Record Both on each client while their AddOns are apart.
    let anniversary = s.home.addons("_anniversary_");
    fs::remove_file(&anniversary).unwrap();
    fs::create_dir_all(&anniversary).unwrap();
    let both = s.both.display().to_string();
    s.run(&["install", &both, "-t", "era"]).expect(0);
    s.run(&["install", &both, "-t", "anniversary"]).expect(0);
    fs::remove_dir_all(&anniversary).unwrap();
    s.link();
    assert_eq!(
        (s.listed("era"), s.listed("anniversary")),
        (vec!["Both".to_owned()], vec!["Both".to_owned()])
    );

    let r = s.run(&["remove", "Both", "-t", "era"]);
    let envelope = r.expect(0);
    let warning = envelope["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "target_addons_shared");
    assert!(warning.is_some(), "{}", r.context());
    let warning = warning.unwrap();
    assert!(
        warning["message"].as_str().unwrap().contains("anniversary"),
        "{warning}"
    );
    assert_eq!(
        argv_of(&warning["fix_argv"]),
        ["omaddons", "status", "-t", "anniversary"]
    );
    // This client and the one that also recorded it (omad-5cg5).
    assert_eq!(
        warning["targets"],
        serde_json::json!(["anniversary", "era"]),
        "{warning}"
    );
}

/// A folder the other client's record lists is that client's while the record says so,
/// gone from disk or not (omad-xyip6.20, the shared-directory side of omad-xyip6.10).
/// `Both` is deleted by hand: installing it from Anniversary, or another addon there
/// that ships it, is refused as for a folder that is there, `--force` included. Without
/// that it was a plain add, both records listed it, and removing the addon on either
/// client deleted the folder the other one loads. The refusal's fix, the same command on
/// the owning client, puts the folder back.
#[test]
fn a_recorded_folder_gone_from_disk_is_still_the_other_clients() {
    let s = Shared::new();
    let both = s.both.display().to_string();
    s.run(&["install", &both, "-t", "era"]).expect(0);
    let folder = s.home.addons("_classic_era_").join("Both");
    fs::remove_dir_all(&folder).unwrap();

    // A second addon that ships the folder beside its own.
    let text = common::addons::toc("11509, 20506", &[]);
    let pack = s.home.env.root().join("Pack.zip");
    fs::write(
        &pack,
        common::archives::zip_text(&[("Pack/Pack.toc", &text), ("Both/Both.toc", &text)]),
    )
    .unwrap();
    let pack = pack.display().to_string();

    let same = ["install", both.as_str(), "-t", "anniversary"];
    let other = [
        "install",
        "gh:o/pack",
        "--file",
        pack.as_str(),
        "-t",
        "anniversary",
    ];
    for args in [&same[..], &other[..]] {
        for force in [false, true] {
            let mut args = args.to_vec();
            if force {
                args.push("--force");
            }
            assert_owned_on_era(&s.run(&args));
            assert!(!folder.exists(), "{args:?}: nothing was installed");
        }
    }
    let records = |s: &Shared| (s.listed("era"), s.listed("anniversary"));
    assert_eq!(records(&s), (vec!["Both".to_owned()], Vec::new()));

    // A preview is refused as the run is, and the run's fix puts the folder back.
    let mut preview = same.to_vec();
    preview.push("--dry-run");
    assert_owned_on_era(&s.run(&preview));
    let refused = s.run(&same);
    assert_owned_on_era(&refused);
    let fix = argv_of(&refused.envelope()["error"]["fix_argv"]);
    let fix: Vec<&str> = fix[1..].iter().map(String::as_str).collect();
    s.run(&fix).expect(0);
    assert!(folder.join("Both.toc").is_file(), "{fix:?} put it back");
    assert_eq!(records(&s), (vec!["Both".to_owned()], Vec::new()));
    // There again, it is refused as before.
    assert_owned_on_era(&s.run(&same));
}

/// The other way round, the defect as it was found: the record is the linking client's
/// (Anniversary adopted the folder), the folder is deleted by hand, and Era, whose
/// directory it is, installs it. That was a plain add, and both records listed `Both`.
#[test]
fn a_folder_the_linking_client_records_is_not_added_by_the_other_once_gone() {
    let s = Shared::new();
    let both = s.both.display().to_string();
    let folder = s.home.addons("_classic_era_").join("Both");
    fs::create_dir_all(&folder).unwrap();
    for file in ["Both.toc", "b.lua"] {
        fs::copy(s.both.join(file), folder.join(file)).unwrap();
    }
    let file_ref = s.file_ref();
    s.run(&[
        "adopt",
        "Both",
        "-t",
        "anniversary",
        "--ref",
        &file_ref,
        "--no-verify",
    ])
    .expect(0);
    let records = |s: &Shared| (s.listed("era"), s.listed("anniversary"));
    assert_eq!(records(&s), (Vec::new(), vec!["Both".to_owned()]));
    fs::remove_dir_all(&folder).unwrap();

    for force in [false, true] {
        let mut args = vec!["install", both.as_str(), "-t", "era"];
        if force {
            args.push("--force");
        }
        assert_owned_on(&s.run(&args), "anniversary");
        assert!(!folder.exists(), "{args:?}: nothing was installed");
        assert_eq!(records(&s), (Vec::new(), vec!["Both".to_owned()]));
    }
}

/// Either client manages the directory (omad-6p8q2). Through Anniversary, whose AddOns is
/// the link, an install, a reinstall of changed files, a removal and its undo move the
/// folder in Era's directory, and the preview agrees with the run. Before, the writer
/// refused the linked directory at commit (`scope_denied`) after the preview had passed.
/// Anniversary's bookkeeping stays in its own client: nothing of it is in Era's but the
/// folder, which Era lists as `shared`.
#[test]
fn the_linking_client_changes_the_shared_directory() {
    let s = Shared::new();
    let both = s.both.display().to_string();
    let folder = s.home.addons("_classic_era_").join("Both");
    let install = ["install", both.as_str(), "-t", "anniversary"];
    let mut preview = install.to_vec();
    preview.push("--dry-run");
    s.run(&preview).expect(0);
    assert!(!folder.exists(), "a preview");
    s.run(&install).expect(0);
    assert!(folder.join("Both.toc").is_file());
    let records = |s: &Shared| (s.listed("era"), s.listed("anniversary"));
    let anniversary_only = (Vec::new(), vec!["Both".to_owned()]);
    assert_eq!(records(&s), anniversary_only);
    let era = s.run(&["list", "-t", "era"]).expect(0);
    assert_eq!(era["data"]["targets"][0]["counts"]["shared"], 1);

    fs::write(s.both.join("b.lua"), "-- both, again").unwrap();
    let mut again = install.to_vec();
    again.push("--reinstall");
    s.run(&again).expect(0);
    let lua = || fs::read_to_string(folder.join("b.lua")).unwrap();
    assert_eq!(lua(), "-- both, again");

    let removed = tx_of(&s.run(&["remove", "Both", "-t", "anniversary"]));
    assert!(!folder.exists());
    assert_eq!(records(&s), (Vec::new(), Vec::new()));
    s.run(&["undo", &removed]).expect(0);
    assert_eq!(lua(), "-- both, again");
    assert_eq!(records(&s), anniversary_only);

    let meta = |client: &str| {
        let addons = s.home.addons(client);
        addons.parent().unwrap().join(".omaddons")
    };
    assert!(meta("_anniversary_").join("snapshots").is_dir());
    for kept in ["snapshots", "stage", "trash"] {
        let theirs = meta("_classic_era_").join(kept);
        assert!(!theirs.exists(), "{} in Era's client", theirs.display());
    }
}

/// `update` on the linking client replaces the folder where the link leads, as its preview
/// said it would.
#[test]
fn the_linking_client_updates_an_addon_in_the_shared_directory() {
    let mut s = Shared::new();
    let toc = |v: &str| common::addons::toc("11509, 20506", &[&format!("## Version: {v}")]);
    let (t1, t2) = (toc("v1"), toc("v2"));
    let a1: [Asset<'_>; 1] = [("Foo.zip", &[], vec![("Foo/Foo.toc", t1.as_str())])];
    let a2: [Asset<'_>; 1] = [("Foo.zip", &[], vec![("Foo/Foo.toc", t2.as_str())])];
    let base = "https://github.com/o/foo";
    s.home
        .installed_behind(base, ("v1", &a1), ("v2", &a2), &["anniversary"]);
    let toc_file = s.home.addons("_classic_era_").join("Foo/Foo.toc");
    let version = || {
        let text = fs::read_to_string(&toc_file).unwrap();
        let line = text.lines().find(|l| l.starts_with("## Version:"));
        line.unwrap().to_owned()
    };
    assert_eq!(version(), "## Version: v1");
    // Each of Anniversary's addons with its status and versions.
    let updates = |r: &Run| -> Vec<Value> {
        let data = r.expect(0)["data"].clone();
        let targets = data["targets"].as_array().unwrap().iter();
        let anniversary = targets
            .filter(|t| t["target"]["id"] == "anniversary")
            .flat_map(|t| t["items"].as_array().unwrap().clone());
        anniversary
            .map(|i| serde_json::json!([i["status"], i["from_version"], i["to_version"]]))
            .collect()
    };
    let updated = [serde_json::json!(["updated", "v1", "v2"])];
    let preview = s.run(&["update", "-t", "anniversary", "--dry-run"]);
    assert_eq!(updates(&preview), updated, "{}", preview.context());
    assert_eq!(version(), "## Version: v1", "a preview");
    // Over every client, as `update` runs by default: one table for both of them.
    let r = s.run(&["update"]);
    assert_eq!(updates(&r), updated, "{}", r.context());
    assert_eq!(version(), "## Version: v2");
    assert_eq!(
        (s.listed("era"), s.listed("anniversary").len()),
        (Vec::new(), 1)
    );
}

/// A link that leads out of every client is never written through, and the change that
/// would move a folder there is refused when it is planned: the preview and the run say
/// the same `scope_denied`, with nothing staged, journaled or recorded. Before, the
/// preview passed and the run failed at its swap with "outside every write scope". A
/// change of records alone goes through, and so does the refused one once the directory
/// is the client's own again, which is the fix it names.
#[test]
fn a_link_out_of_every_client_is_refused_when_the_change_is_planned() {
    let s = Shared::new();
    let both = s.both.display().to_string();
    // Anniversary on its own directory first, where `Both` is installed.
    let addons = s.home.addons("_anniversary_");
    fs::remove_file(&addons).unwrap();
    fs::create_dir_all(&addons).unwrap();
    let installed = tx_of(&s.run(&["install", &both, "-t", "anniversary"]));
    // Then the directory is moved out of the client, a link in its place.
    let elsewhere = s.home.env.root().join("elsewhere");
    fs::rename(&addons, &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &addons).unwrap();
    let elsewhere = fs::canonicalize(&elsewhere).unwrap();

    let solo = s.home.env.root().join("src/Solo");
    fs::create_dir_all(&solo).unwrap();
    fs::write(
        solo.join("Solo.toc"),
        common::addons::toc("11509, 20506", &[]),
    )
    .unwrap();
    let solo = solo.display().to_string();
    let stage = s
        .home
        .client("_anniversary_")
        .join("Interface/.omaddons/stage");
    let left = |s: &Shared| {
        let count = |dir: std::path::PathBuf| fs::read_dir(dir).map_or(0, Iterator::count);
        (
            count(stage.clone()),
            count(s.home.state().join("journal")),
            history_len(s),
            count(elsewhere.clone()),
            fs::read_to_string(elsewhere.join("Both/b.lua")).unwrap(),
        )
    };
    let before = left(&s);
    let changes: [&[&str]; 4] = [
        &["install", &solo, "-t", "anniversary"],
        &["install", &both, "-t", "anniversary", "--reinstall"],
        &["remove", "Both", "-t", "anniversary"],
        &["undo", &installed],
    ];
    for change in changes {
        for dry_run in [true, false] {
            let mut args = change.to_vec();
            if dry_run {
                args.push("--dry-run");
            }
            let r = s.run(&args);
            let error = &r.expect(4)["error"];
            assert_eq!(error["code"], "scope_denied", "{}", r.context());
            let details = &error["details"];
            assert_eq!(details["reason"], "addons_symlinked", "{}", r.context());
            assert_eq!(
                (details["path"].as_str(), details["link_target"].as_str()),
                (addons.to_str(), elsewhere.to_str()),
                "{}",
                r.context()
            );
            let fix = "make Interface/AddOns a real directory in the client, then retry";
            assert_eq!(error["fix"], fix, "{}", r.context());
            assert!(error["fix_argv"].is_null(), "{}", r.context());
            assert_eq!(left(&s), before, "{args:?} left something");
        }
    }
    // Records alone: nothing is written where the link leads.
    s.run(&["pin", "Both", "-t", "anniversary"]).expect(0);
    s.run(&["unpin", "Both", "-t", "anniversary"]).expect(0);

    // The fix, then the same removal.
    fs::remove_file(&addons).unwrap();
    fs::rename(&elsewhere, &addons).unwrap();
    s.run(&["remove", "Both", "-t", "anniversary"]).expect(0);
    assert!(!addons.join("Both").exists());
}

/// With `Interface` itself a link, the client's bookkeeping (`Interface/.omaddons/`) would
/// be written through it, by a change of records alone as by any other. Every change is
/// refused when it is planned, the preview included, even when the link leads to the
/// other client's `Interface`. Before, an `adopt` there previewed fine and then failed at
/// its first write with "outside every write scope".
#[test]
fn a_linked_interface_refuses_every_change_when_it_is_planned() {
    let s = Shared::new();
    let interface = s.home.client("_anniversary_").join("Interface");
    let eras = s.home.client("_classic_era_").join("Interface");
    fs::remove_dir_all(&interface).unwrap();
    std::os::unix::fs::symlink(&eras, &interface).unwrap();
    let eras = fs::canonicalize(&eras).unwrap();
    // `Both` put there by hand, to adopt; `Solo` to install.
    let folder = eras.join("AddOns/Both");
    fs::create_dir_all(&folder).unwrap();
    for file in ["Both.toc", "b.lua"] {
        fs::copy(s.both.join(file), folder.join(file)).unwrap();
    }
    let solo = s.home.env.root().join("src/Solo");
    fs::create_dir_all(&solo).unwrap();
    fs::write(
        solo.join("Solo.toc"),
        common::addons::toc("11509, 20506", &[]),
    )
    .unwrap();
    let solo = solo.display().to_string();
    let file_ref = s.file_ref();
    let adopt = [
        "adopt",
        "Both",
        "-t",
        "anniversary",
        "--ref",
        file_ref.as_str(),
        "--no-verify",
    ];
    let changes: [&[&str]; 2] = [&adopt, &["install", &solo, "-t", "anniversary"]];
    for change in changes {
        for dry_run in [true, false] {
            let mut args = change.to_vec();
            if dry_run {
                args.push("--dry-run");
            }
            let r = s.run(&args);
            let error = &r.expect(4)["error"];
            assert_eq!(error["code"], "scope_denied", "{}", r.context());
            let details = &error["details"];
            assert_eq!(details["reason"], "addons_symlinked", "{}", r.context());
            assert_eq!(
                (details["path"].as_str(), details["link_target"].as_str()),
                (interface.to_str(), eras.to_str()),
                "{}",
                r.context()
            );
            let fix = "make Interface a real directory in the client, then retry";
            assert_eq!(error["fix"], fix, "{}", r.context());
            // Nothing of Anniversary's reached Era's client: no marker, stage or snapshot.
            assert!(!eras.join(".omaddons").exists(), "{args:?}");
            assert!(!eras.join("AddOns/Solo").exists(), "{args:?}");
            assert_eq!(history_len(&s), 0, "{args:?}");
        }
    }
    // Era itself is untouched by all this and changes its own directory.
    s.run(&["install", &solo, "-t", "era"]).expect(0);
    assert!(eras.join("AddOns/Solo/Solo.toc").is_file());
}

/// An addon the linking client records with its folder on disk (adopted there) is removed
/// there. Before, no client could: here the writer refused the linked directory, and on
/// Era the folder is `shared`. That removal is the alternative the refusals in this suite
/// name.
#[test]
fn an_addon_the_linking_client_adopted_is_removed_there() {
    let s = Shared::new();
    let folder = s.home.addons("_classic_era_").join("Both");
    s.adopt_by_hand(&folder);
    assert_eq!(s.listed("anniversary"), ["Both"]);
    s.run(&["remove", "Both", "-t", "anniversary"]).expect(0);
    assert!(!folder.exists());
    assert!(s.listed("era").is_empty() && s.listed("anniversary").is_empty());
}

/// A change through the link that died in its swap is settled by the next change, on
/// whichever client. A reinstall dies after it exchanged the folder and before it said
/// so, which recovery rolls back by moving the folder in Era's directory again: it
/// admits that directory for Anniversary's journal as the transaction did. From a third
/// client that is by Era's target marker, which registering Era wrote.
#[test]
fn a_change_through_the_link_that_died_is_settled_from_any_client() {
    for settle_on in ["anniversary", "era", "retail"] {
        let s = Shared::with(&["wow_classic_era", "wow_anniversary", "wow"]);
        let both = s.both.display().to_string();
        let solo = s.home.env.root().join("src/Solo");
        fs::create_dir_all(&solo).unwrap();
        let everywhere = common::addons::toc("11509, 20506, 120105", &[]);
        fs::write(solo.join("Solo.toc"), everywhere).unwrap();
        let solo = solo.display().to_string();
        // Era is a registered client: its marker is there.
        let first = s.home.env.root().join("src/First");
        fs::create_dir_all(&first).unwrap();
        fs::write(
            first.join("First.toc"),
            common::addons::toc("11509, 20506", &[]),
        )
        .unwrap();
        let first = first.display().to_string();
        s.run(&["install", &first, "-t", "era"]).expect(0);

        s.run(&["install", &both, "-t", "anniversary"]).expect(0);
        fs::write(s.both.join("b.lua"), "-- both, again").unwrap();
        let argv = [
            "install",
            both.as_str(),
            "-t",
            "anniversary",
            "--reinstall",
            "--json",
        ];
        let died = s.home.exec_with(
            &argv.map(str::to_owned),
            &[("OMADDONS_FAILPOINTS", "engine.swap.after_exchange=abort")],
        );
        assert_eq!(died.code, -1, "{}", died.context());
        let folder = s.home.addons("_classic_era_").join("Both");
        let lua = || fs::read_to_string(folder.join("b.lua")).unwrap();
        assert_eq!(lua(), "-- both, again", "exchanged before it died");

        let next = s.run(&["install", &solo, "-t", settle_on]);
        let envelope = next.expect(0);
        assert!(
            codes(&envelope).contains(&"journal_recovered".to_owned()),
            "{settle_on}: {}",
            next.context()
        );
        assert_eq!(lua(), "-- both", "{settle_on}: rolled back");
        assert!(
            s.listed("anniversary").contains(&"Both".to_owned()),
            "{settle_on}"
        );
    }
}

/// Wherever a change through the link dies, the next change on either client settles it:
/// no journal is left waiting (`journal_pending`, which before read "outside every write
/// scope"), the folder is whole as it was or as it was meant to be, and Anniversary's
/// record agrees with it.
#[test]
fn a_change_through_the_link_that_died_anywhere_is_settled_from_either_client() {
    const AT: [&str; 11] = [
        "engine.journal.prepared",
        "engine.snapshot.prestaged",
        "engine.snapshot.state",
        "engine.snapshot.sv",
        "engine.swap.before_rename",
        "engine.swap.after_exchange",
        "engine.swapped",
        "engine.record.written",
        "engine.history.appended",
        "engine.committed",
        "engine.cleanup.done",
    ];
    let mut died = 0;
    for (at, removing, settle_on) in AT
        .into_iter()
        .flat_map(|at| [(at, false), (at, true)])
        .flat_map(|(at, removing)| [(at, removing, "era"), (at, removing, "anniversary")])
    {
        let case = format!("{at}, removing: {removing}, settled on {settle_on}");
        let s = Shared::new();
        let both = s.both.display().to_string();
        let other = s.home.env.root().join("src/Other");
        fs::create_dir_all(&other).unwrap();
        fs::write(
            other.join("Other.toc"),
            common::addons::toc("11509, 20506", &[]),
        )
        .unwrap();
        let other = other.display().to_string();
        s.run(&["install", &both, "-t", "anniversary"]).expect(0);
        fs::write(s.both.join("b.lua"), "-- both, again").unwrap();

        let change: &[&str] = if removing {
            &["remove", "Both", "-t", "anniversary", "--json"]
        } else {
            &[
                "install",
                &both,
                "-t",
                "anniversary",
                "--reinstall",
                "--json",
            ]
        };
        let argv: Vec<String> = change.iter().map(|a| (*a).to_owned()).collect();
        let spec = format!("{at}=abort");
        let run = s.home.exec_with(&argv, &[("OMADDONS_FAILPOINTS", &spec)]);
        // A failpoint this change never reaches lets it finish.
        assert!([-1, 0].contains(&run.code), "{case}: {}", run.context());
        died += usize::from(run.code == -1);

        let next = s.run(&["install", &other, "-t", settle_on]);
        let warned = codes(&next.expect(0));
        assert!(
            !warned.contains(&"journal_pending".to_owned()),
            "{case}: {}",
            next.context()
        );
        let journals = fs::read_dir(s.home.state().join("journal")).map_or(0, Iterator::count);
        assert_eq!(journals, 0, "{case}: a journal is left");
        let folder = s.home.addons("_classic_era_").join("Both");
        let lua = fs::read_to_string(folder.join("b.lua")).ok();
        let recorded = s.listed("anniversary").contains(&"Both".to_owned());
        assert_eq!(recorded, lua.is_some(), "{case}: the record and the folder");
        let whole: &[Option<&str>] = if removing {
            &[Some("-- both"), None]
        } else {
            &[Some("-- both"), Some("-- both, again")]
        };
        assert!(whole.contains(&lua.as_deref()), "{case}: {lua:?}");
        assert!(folder.with_file_name("Other").is_dir(), "{case}");
    }
    // Most of them are reached by both changes.
    assert!(died >= 32, "only {died} of 44 runs died");
}

/// An undo goes through no ownership check, so what it would give back to an addon here
/// is looked up in the other client's record (omad-gijd9). Era removed `Both`, Anniversary
/// adopted a copy put there by hand, and the folder is gone again: undoing the removal
/// put it back and both records listed it. It is a conflict with Anniversary's newer
/// transaction, as with a newer one of Era's own, and undoing that one first clears it.
#[test]
fn an_undo_never_gives_back_a_folder_the_other_client_recorded_since() {
    let s = Shared::new();
    let both = s.both.display().to_string();
    let folder = s.home.addons("_classic_era_").join("Both");
    s.run(&["install", &both, "-t", "era"]).expect(0);
    let removed = tx_of(&s.run(&["remove", "Both", "-t", "era"]));
    let adopted = s.adopt_by_hand(&folder);
    fs::remove_dir_all(&folder).unwrap();
    let records = |s: &Shared| (s.listed("era"), s.listed("anniversary"));
    let lines = history_len(&s);

    for dry_run in [true, false] {
        let fix = assert_undo_conflict(&s, &removed, &adopted, dry_run);
        assert_eq!(fix, ["omaddons", "undo", adopted.as_str()]);
        assert!(!folder.exists(), "nothing was put back");
        assert_eq!(records(&s), (Vec::new(), vec!["Both".to_owned()]));
        assert_eq!(history_len(&s), lines, "and nothing was recorded");
    }
    // The fix, then the undo: the folder is Era's again, and only Era's.
    s.run(&["undo", &adopted]).expect(0);
    let undone = s.run(&["undo", &removed]);
    let warned = codes(&undone.expect(0));
    assert!(
        !warned.iter().any(|code| code == "target_addons_shared"),
        "{warned:?}: only Era records it"
    );
    assert!(folder.join("Both.toc").is_file());
    assert_eq!(records(&s), (vec!["Both".to_owned()], Vec::new()));
}

/// The same when only the record would come back. Era's install of `Both` was undone
/// with the folder already gone, so that undo dropped the record and moved nothing;
/// undoing it in turn gives the record back, and must not while Anniversary records the
/// folder (there again, adopted). The refusal's alternative, removing the addon on
/// Anniversary, is the way out for a transaction that can no longer be undone.
#[test]
fn an_undo_never_gives_back_a_record_the_other_client_holds_since() {
    let s = Shared::new();
    let both = s.both.display().to_string();
    let folder = s.home.addons("_classic_era_").join("Both");
    let installed = tx_of(&s.run(&["install", &both, "-t", "era"]));
    fs::remove_dir_all(&folder).unwrap();
    let dropped = tx_of(&s.run(&["undo", &installed]));
    let adopted = s.adopt_by_hand(&folder);
    let records = |s: &Shared| (s.listed("era"), s.listed("anniversary"));
    let lines = history_len(&s);

    for dry_run in [true, false] {
        assert_undo_conflict(&s, &dropped, &adopted, dry_run);
        assert!(folder.join("Both.toc").is_file(), "the folder stays");
        assert_eq!(records(&s), (Vec::new(), vec!["Both".to_owned()]));
        assert_eq!(history_len(&s), lines);
    }
    let refused = s.run(&["undo", &dropped]);
    let alternative = argv_of(&refused.envelope()["error"]["alternatives"][0]["argv"]);
    assert_eq!(
        alternative,
        ["omaddons", "remove", "Both", "-t", "anniversary"]
    );
}

/// A folder both records listed before that was refused: Era's removal of it is undone
/// as any newest change is, back to both listing it, and says the other client sees it.
/// No transaction of Anniversary's changed the folder since, so nothing conflicts.
#[test]
fn an_undo_goes_back_to_a_folder_both_recorded_with_the_warning() {
    let s = Shared::new();
    let both = s.both.display().to_string();
    // Recorded on both while the directories were apart, then linked.
    let anniversary = s.home.addons("_anniversary_");
    fs::remove_file(&anniversary).unwrap();
    fs::create_dir_all(&anniversary).unwrap();
    s.run(&["install", &both, "-t", "era"]).expect(0);
    s.run(&["install", &both, "-t", "anniversary"]).expect(0);
    fs::remove_dir_all(&anniversary).unwrap();
    s.link();
    let removed = tx_of(&s.run(&["remove", "Both", "-t", "era"]));
    let folder = s.home.addons("_classic_era_").join("Both");
    assert!(!folder.exists());

    let undone = s.run(&["undo", &removed]);
    let envelope = undone.expect(0);
    let warning = envelope["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "target_addons_shared");
    assert!(warning.is_some(), "{}", undone.context());
    let warning = warning.unwrap();
    assert_eq!(
        argv_of(&warning["targets"]),
        ["anniversary", "era"],
        "{warning}"
    );
    assert_eq!(
        argv_of(&warning["fix_argv"]),
        ["omaddons", "status", "-t", "anniversary"]
    );
    assert!(folder.join("Both.toc").is_file());
    let both_listed = (vec!["Both".to_owned()], vec!["Both".to_owned()]);
    assert_eq!((s.listed("era"), s.listed("anniversary")), both_listed);
}

/// A client that records the folder while the other is planning, registering itself
/// on the way, is seen under the lock: the second install is refused even with
/// `--force`, and one record remains.
#[test]
fn a_sibling_that_records_it_meanwhile_is_seen_under_the_lock() {
    let s = Shared::new();
    let both = s.both.display().to_string();
    let args = ["install", both.as_str(), "-t", "anniversary", "--force"];
    let pause = common::pause::Pause::new(s.home.env.root());
    let slow = s.home.spawn(
        &args,
        &[
            ("OMADDONS_FAILPOINTS", "engine.plan.done=pause"),
            pause.env(),
        ],
    );
    pause.reached("engine.plan.done");
    s.run(&["install", &both, "-t", "era"]).expect(0);
    pause.resume("engine.plan.done");
    let r = wait(slow, &args);
    let envelope = r.envelope();
    assert_eq!(envelope["ok"], false, "{}", r.context());
    assert_eq!(
        envelope["error"]["code"],
        "ownership_conflict",
        "{}",
        r.context()
    );
    assert_eq!(s.listed("era"), ["Both"]);
    assert!(s.listed("anniversary").is_empty());
}

/// A required folder the other client records and that was deleted by hand is missing
/// from that client's addon (omad-yjzag): nothing is installed for it here, where it
/// could only be refused, and the fix reinstalls its owner where it is recorded. A dry
/// run says the same. The fix brings the folder back, and nothing is missing after it.
#[test]
fn a_dependency_the_other_client_records_and_lost_is_missing_there() {
    for dry_run in [true, false] {
        let s = shared_with_a_dependency();
        s.run(&["install", "gh:o/dep", "-t", "era"]).expect(0);
        let dep = s.home.addons("_classic_era_").join("Dep");
        fs::remove_dir_all(&dep).unwrap();

        let mut argv = vec!["install", "gh:o/req", "-t", "anniversary"];
        if dry_run {
            argv.push("--dry-run");
        }
        let r = s.run(&argv);
        let envelope = r.expect(0);
        let missing = missing_dependencies(&envelope);
        assert_eq!(missing.len(), 1, "dry run: {dry_run}\n{}", r.context());
        let message = missing[0]["message"].as_str().unwrap();
        assert!(
            message.contains("Req") && message.contains("missing from Dep's folders on era"),
            "{message}"
        );
        let fix = argv_of(&missing[0]["fix_argv"]);
        assert_eq!(
            (fix.as_slice(), statuses(&envelope), &envelope["partial"],),
            (
                ["omaddons", "install", "Dep", "--reinstall", "-t", "era"]
                    .map(String::from)
                    .as_slice(),
                vec![("Req".to_owned(), "installed".to_owned())],
                &Value::from(false),
            ),
            "dry run: {dry_run}\n{}",
            r.context()
        );
        // The item says it typed: the owner, and the client that records it.
        assert_eq!(
            envelope["data"]["items"][0]["unresolved"],
            serde_json::json!([{
                "folder": "Dep",
                "reason": "managed_folder_missing",
                "candidates": [],
                "owner": "Dep",
                "owner_target": "era",
            }]),
            "dry run: {dry_run}\n{}",
            r.context()
        );
        if dry_run {
            assert!(s.listed("anniversary").is_empty());
            continue;
        }
        assert_eq!(
            (s.listed("era"), s.listed("anniversary")),
            (vec!["Dep".to_owned()], vec!["Req".to_owned()])
        );

        // The fix is the whole answer: the folder is back, and Req misses nothing.
        let fix: Vec<&str> = fix[1..].iter().map(String::as_str).collect();
        s.run(&fix).expect(0);
        assert!(dep.is_dir());
        // Asked again as it was, and with its release read again.
        for more in [&[][..], &["--reinstall"][..]] {
            let mut argv = vec!["install", "gh:o/req", "-t", "anniversary"];
            argv.extend(more);
            let again = s.run(&argv);
            assert!(
                missing_dependencies(&again.expect(0)).is_empty(),
                "{}",
                again.context()
            );
        }
    }
}

/// The control: with the other client's folder on disk the requirement is met, so the
/// install has one item and warns nothing.
#[test]
fn a_dependency_the_other_client_provides_installs_nothing() {
    let s = shared_with_a_dependency();
    s.run(&["install", "gh:o/dep", "-t", "era"]).expect(0);
    let r = s.run(&["install", "gh:o/req", "-t", "anniversary"]);
    let envelope = r.expect(0);
    assert_eq!(
        (statuses(&envelope), codes(&envelope)),
        (
            vec![("Req".to_owned(), "installed".to_owned())],
            Vec::<String>::new()
        ),
        "{}",
        r.context()
    );
}

/// A copy between two clients that share one AddOns directory has nothing to copy
/// (omad-6c27v): every addon of `--from` is in `--to`'s directory already and stays
/// `--from`'s, so each is skipped, never failed with a fix that installs it where it is.
/// Nothing is planned, in a preview or a run, and `--strict` counts no skip.
#[test]
fn a_copy_between_the_two_clients_skips_what_they_share() {
    let s = shared_with_a_dependency();
    s.run(&["install", "gh:o/dep", "gh:o/req", "-t", "era"])
        .expect(0);
    let before = history_len(&s);
    for more in [&["--dry-run"][..], &[][..], &["--strict"][..]] {
        let mut argv = vec!["copy", "--from", "era", "--to", "anniversary"];
        argv.extend(more);
        let r = s.run(&argv);
        let envelope = r.expect(0);
        let shared = |name: &str| {
            (
                name.to_owned(),
                "skipped".to_owned(),
                Some("addons_shared".to_owned()),
            )
        };
        assert_eq!(
            (
                copied(&envelope),
                &envelope["data"]["targets"][0]["tx"],
                &envelope["data"]["summary"]["skipped"],
                &envelope["partial"],
            ),
            (
                vec![shared("Dep"), shared("Req")],
                &Value::Null,
                &Value::from(2),
                &Value::from(false),
            ),
            "{more:?}\n{}",
            r.context()
        );
    }
    assert_eq!(history_len(&s), before, "nothing was committed");
    assert!(s.listed("anniversary").is_empty());

    // For people: why there is nothing to copy.
    let human = s
        .home
        .exec(&["copy", "--from", "era", "--to", "anniversary"].map(str::to_owned));
    assert_eq!(human.code, 0, "{}", human.context());
    assert!(
        human
            .stdout
            .contains("Dep is in the AddOns directory both clients share"),
        "{}",
        human.context()
    );
}

/// An addon both clients record (doubled before that was refused) is on `--to` as any
/// installed addon is: `already_installed`, as before.
#[test]
fn a_copy_between_the_two_clients_knows_what_both_record() {
    let s = Shared::new();
    // Record Both on each client while their AddOns are apart.
    let anniversary = s.home.addons("_anniversary_");
    fs::remove_file(&anniversary).unwrap();
    fs::create_dir_all(&anniversary).unwrap();
    let both = s.both.display().to_string();
    s.run(&["install", &both, "-t", "era"]).expect(0);
    s.run(&["install", &both, "-t", "anniversary"]).expect(0);
    fs::remove_dir_all(&anniversary).unwrap();
    s.link();
    assert_eq!(s.listed("anniversary"), ["Both"]);

    let r = s.run(&["copy", "--from", "era", "--to", "anniversary"]);
    assert_eq!(
        copied(&r.expect(0)),
        [(
            "Both".to_owned(),
            "skipped".to_owned(),
            Some("already_installed".to_owned())
        )],
        "{}",
        r.context()
    );
}

/// A copy from a third client is the install it always was: a folder the client
/// sharing `--to`'s directory records is that client's, and the refusal says so.
#[test]
fn a_copy_from_a_third_client_is_still_refused_what_the_sibling_records() {
    let s = Shared::with(&["wow_classic_era", "wow_anniversary", "wow"]);
    release_for_every_client(&s);
    s.run(&["install", "gh:o/all", "-t", "era"]).expect(0);
    s.run(&["install", "gh:o/all", "-t", "retail"]).expect(0);

    let r = s.run(&["copy", "--from", "retail", "--to", "anniversary"]);
    let envelope = r.expect(4);
    let folder = &envelope["error"]["details"]["folders"][0];
    assert_eq!(
        (
            &envelope["error"]["code"],
            &folder["reason"],
            &folder["owner_target"],
        ),
        (
            &Value::from("ownership_conflict"),
            &Value::from("owned_on_shared_target"),
            &Value::from("era"),
        ),
        "{}",
        r.context()
    );
    assert!(s.listed("anniversary").is_empty());
}
