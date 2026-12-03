//! Two clients sharing one AddOns directory (an `Interface/AddOns` symlinked between a
//! Classic Era and an Anniversary client): a folder one client's records own is
//! `shared` on the other, which may not record it too, not even with `--force`, so
//! one folder never has two owners. Records doubled before this was refused still
//! change, with a `target_addons_shared` warning.

use crate::common;

use std::fs;

use common::home::{Run, wait};
use serde_json::Value;
use support::{Shared, argv_of, assert_owned_on, assert_owned_on_era, codes};

#[cfg(test)]
mod support {
    use std::path::PathBuf;

    use super::*;
    use common::addons::toc;
    use common::home::Home;

    /// Era and Anniversary in one Battle.net root, Anniversary's AddOns a symlink to
    /// Era's, and an addon folder `Both` that loads on both.
    pub struct Shared {
        pub home: Home,
        pub both: PathBuf,
    }

    impl Shared {
        pub fn new() -> Self {
            let home = Home::new(&["wow_classic_era", "wow_anniversary"]);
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
