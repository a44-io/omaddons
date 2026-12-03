//! Several addons in one transaction, judged against one working view (M2-D6): two
//! releases that ship the same folder conflict (no `--force` can settle it), a folder
//! one addon's update drops and another's install ships is handed over in either
//! argument order and undone byte for byte, a ref asked for twice installs once, and a
//! dry run is deterministic.

use crate::common;

use common::home::Home;
use common::http::gh_release;
use common::trees::tree_hash;
use serde_json::{Value, json};
use support::{A, B, Rel, items};

#[cfg(test)]
mod support {
    use serde_json::Value;

    use super::common::addons::toc;
    use super::common::http::Asset;

    pub const A: &str = "https://github.com/o/a";
    pub const B: &str = "https://github.com/o/b";

    /// A release's one asset `<file>.zip`, one folder per name, each with a TOC.
    pub struct Rel {
        file: String,
        entries: Vec<(String, String)>,
    }

    impl Rel {
        pub fn new(file: &str, tag: &str, folders: &[&str]) -> Self {
            let entries = folders
                .iter()
                .map(|f| {
                    (
                        format!("{f}/{f}.toc"),
                        toc("120105", &[&format!("## Version: {tag}")]),
                    )
                })
                .collect();
            Self {
                file: format!("{file}.zip"),
                entries,
            }
        }

        pub fn assets(&self) -> [Asset<'_>; 1] {
            const MAINLINE: &[(&str, u32)] = &[("mainline", 120_105)];
            [(
                self.file.as_str(),
                MAINLINE,
                self.entries
                    .iter()
                    .map(|(p, t)| (p.as_str(), t.as_str()))
                    .collect(),
            )]
        }
    }

    /// `(request, status)` per item of an install envelope.
    pub fn items(envelope: &Value) -> Vec<(String, String)> {
        envelope["data"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| {
                (
                    i["request"].as_str().unwrap().to_owned(),
                    i["status"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }
}

fn pair(request: &str, status: &str) -> (String, String) {
    (request.to_owned(), status.to_owned())
}

#[test]
fn two_releases_shipping_one_folder_conflict_within_the_transaction() {
    for force in [false, true] {
        let home = Home::new(&["wow"]);
        let (s1, s2) = (
            Rel::new("S1", "v1", &["S1", "Shared"]),
            Rel::new("S2", "v1", &["S2", "Shared"]),
        );
        gh_release(&home.http, "https://github.com/o/s1", "v1", &s1.assets());
        gh_release(&home.http, "https://github.com/o/s2", "v1", &s2.assets());
        let mut args = vec!["install", "gh:o/s1", "gh:o/s2", "-t", "retail"];
        if force {
            args.push("--force");
        }
        let r = home.run(&args);
        let envelope = r.expect(0);
        assert_eq!(
            items(&envelope),
            [pair("gh:o/s1", "installed"), pair("gh:o/s2", "failed")],
            "{}",
            r.context()
        );
        assert_eq!(envelope["partial"], true);
        let error = &envelope["data"]["items"][1]["error"];
        assert_eq!(error["code"], "ownership_conflict");
        assert_eq!(error["details"]["within_transaction"], true);
        let message = error["message"].as_str().unwrap();
        assert!(
            message.contains("S1") && message.contains("S2"),
            "{message}"
        );
        assert_eq!(error["fix_argv"], Value::Null, "no command settles it");
        assert!(home.addons("_retail_").join("Shared").is_dir());
        assert!(!home.addons("_retail_").join("S2").exists());
    }
}

/// Two refs of one command that would be one addon (two repositories shipping the same
/// folder, so both take its name): the second is refused within the transaction, as a
/// preview says and with or without `--force`, and the first installs. Never both
/// "installed" in the preview and both failed, or one's record replacing the other's, in
/// the run.
#[test]
fn two_refs_that_would_be_one_addon_conflict_within_the_transaction() {
    for force in [false, true] {
        let home = Home::new(&["wow"]);
        let (x1, x2) = (
            Rel::new("X1", "v1", &["Same"]),
            Rel::new("X2", "v2", &["Same"]),
        );
        gh_release(&home.http, "https://github.com/o/x1", "v1", &x1.assets());
        gh_release(&home.http, "https://github.com/o/x2", "v2", &x2.assets());
        let mut args = vec!["install", "gh:o/x1", "gh:o/x2", "-t", "retail"];
        if force {
            args.push("--force");
        }
        let mut preview = args.clone();
        preview.push("--dry-run");
        for (run, args) in [("preview", preview), ("run", args)] {
            let r = home.run(&args);
            let envelope = r.expect(0);
            assert_eq!(
                items(&envelope),
                [pair("gh:o/x1", "installed"), pair("gh:o/x2", "failed")],
                "{run}: {}",
                r.context()
            );
            assert_eq!(envelope["partial"], true, "{run}");
            let error = &envelope["data"]["items"][1]["error"];
            assert_eq!(error["code"], "ownership_conflict", "{run}");
            assert_eq!(error["details"]["within_transaction"], true, "{run}");
            let message = error["message"].as_str().unwrap();
            assert!(
                message.contains("gh:o/x1") && message.contains("gh:o/x2"),
                "{run}: {message}"
            );
            assert_eq!(error["fix_argv"], Value::Null, "no command settles it");
        }
        let record = common::state::record(&home, "retail");
        assert_eq!(record.addons.len(), 1);
        let same = &record.addons["same"];
        assert_eq!(
            (same.r#ref.to_string().as_str(), same.version.as_str()),
            ("gh:o/x1", "v1")
        );
        assert!(home.addons("_retail_").join("Same").is_dir());
    }
}

/// A at v1 (folders A and Old) while v2 ships only A, and B (B and Old) published.
fn handover_home() -> Home {
    let mut home = Home::new(&["wow"]);
    let (a1, a2) = (
        Rel::new("A", "v1", &["A", "Old"]),
        Rel::new("A", "v2", &["A"]),
    );
    home.installed_behind(A, ("v1", &a1.assets()), ("v2", &a2.assets()), &["retail"]);
    let b = Rel::new("B", "v1", &["B", "Old"]);
    gh_release(&home.http, B, "v1", &b.assets());
    home
}

#[test]
fn a_dropped_folder_is_handed_over_in_either_order_and_undone_byte_for_byte() {
    for order in [["gh:o/a", "gh:o/b"], ["gh:o/b", "gh:o/a"]] {
        let home = handover_home();
        let before = tree_hash(&home.addons("_retail_"));
        let r = home.run(&["install", order[0], order[1], "-t", "retail"]);
        let envelope = r.expect(0);
        let mut got = items(&envelope);
        got.sort();
        assert_eq!(
            got,
            [pair("gh:o/a", "updated"), pair("gh:o/b", "installed")],
            "{order:?}\n{}",
            r.context()
        );
        assert_eq!(envelope["partial"], false);
        let codes: Vec<&str> = envelope["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|w| w["code"].as_str())
            .collect();
        assert!(!codes.contains(&"ownership_transferred"), "{codes:?}");

        let line = common::state::history(&home).pop().unwrap();
        let old: Vec<_> = line
            .ops
            .iter()
            .filter(|o| o.folder.as_str() == "Old")
            .collect();
        assert_eq!(old.len(), 1, "{:?}", line.ops);
        assert_eq!(
            (old[0].op, old[0].addon.as_str()),
            (omaddons::state::history::FolderOp::Replace, "B")
        );
        let record = common::state::record(&home, "retail");
        let (a, b) = (&record.addons["a"], &record.addons["b"]);
        assert_eq!(a.state, omaddons::model::AddonState::Ok);
        assert_eq!(
            a.folders.iter().map(|f| f.as_str()).collect::<Vec<_>>(),
            ["A"]
        );
        assert!(b.folders.iter().any(|f| f.as_str() == "Old"));

        home.run(&["undo"]).expect(0);
        assert_eq!(tree_hash(&home.addons("_retail_")), before, "{order:?}");
        let record = common::state::record(&home, "retail");
        assert!(!record.addons.contains_key("b"));
        assert!(
            record.addons["a"]
                .folders
                .iter()
                .any(|f| f.as_str() == "Old")
        );
    }
}

/// An update that would drop a folder, but fails, lets go of nothing: a request in the
/// same run shipping that folder, before or after it, is a takeover the owner never
/// agreed to, refused at plan time as its own item, never a silent handover the commit
/// then refuses. The preview and the run agree in either argument order.
#[test]
fn a_failed_update_hands_over_nothing() {
    for order in [["gh:o/a", "gh:o/b"], ["gh:o/b", "gh:o/a"]] {
        let mut home = Home::new(&["wow"]);
        let (a1, a2) = (
            Rel::new("A", "v1", &["A", "Old"]),
            Rel::new("A", "v2", &["A", "ALocales"]),
        );
        home.installed_behind(A, ("v1", &a1.assets()), ("v2", &a2.assets()), &["retail"]);
        let b = Rel::new("B", "v1", &["B", "Old"]);
        gh_release(&home.http, B, "v1", &b.assets());
        // A hand-made folder the update would overwrite: A's update fails.
        let addons = home.addons("_retail_");
        std::fs::create_dir_all(addons.join("ALocales")).unwrap();
        std::fs::write(
            addons.join("ALocales/ALocales.toc"),
            "## Interface: 120105\n",
        )
        .unwrap();
        let before = tree_hash(&addons);
        let code = |request: &str| match request {
            "gh:o/a" => (request.to_owned(), "unmanaged_folder".to_owned()),
            _ => (request.to_owned(), "ownership_conflict".to_owned()),
        };
        let expected: Vec<(String, String)> = order.iter().map(|r| code(r)).collect();
        let run = ["install", order[0], order[1], "-t", "retail"];
        let mut preview = run.to_vec();
        preview.push("--dry-run");
        // The preview says so too: B is never shown taking the folder.
        for (what, args) in [("preview", preview.as_slice()), ("run", run.as_slice())] {
            let r = home.run(args);
            let envelope = r.expect(4);
            let codes: Vec<(String, String)> = envelope["error"]["details"]["items"]
                .as_array()
                .unwrap_or(&Vec::new())
                .iter()
                .map(|i| {
                    (
                        i["request"].as_str().unwrap_or_default().to_owned(),
                        i["error"]["code"].as_str().unwrap_or_default().to_owned(),
                    )
                })
                .collect();
            assert_eq!(codes, expected, "{order:?} {what}\n{}", r.context());
            let refused = envelope["error"]["details"]["items"]
                .as_array()
                .unwrap_or(&Vec::new())
                .iter()
                .find(|i| i["request"] == "gh:o/b")
                .map(|i| i["error"].clone())
                .unwrap_or_default();
            assert_eq!(
                (
                    &refused["message"],
                    &refused["fix_argv"].as_array().unwrap().last()
                ),
                (&json!("Old belongs to A"), &Some(&json!("--force"))),
                "{order:?} {what}: B is refused as a takeover of A's folder\n{}",
                r.context()
            );
        }
        assert_eq!(tree_hash(&addons), before, "{order:?}: nothing moved");
        let record = common::state::record(&home, "retail");
        assert!(
            record.addons["a"]
                .folders
                .iter()
                .any(|f| f.as_str() == "Old")
        );
    }
}

/// The same two cases with the dropped folder gone from disk (omad-xyip6.10). It is A's
/// while A's record lists it: A's update lets it go and B adds it, in either order, and
/// one record lists it afterwards; a failed update of A lets go of nothing, and B is
/// refused as for a folder that is there, never recorded as a second owner.
#[test]
fn a_dropped_folder_gone_from_disk_is_handed_over_and_a_failed_update_hands_over_none() {
    let owners_of_old = |home: &Home| -> Vec<String> {
        common::state::record(home, "retail")
            .addons
            .values()
            .filter(|a| a.folders.iter().any(|f| f.as_str() == "Old"))
            .map(|a| a.name.clone())
            .collect()
    };
    for order in [["gh:o/a", "gh:o/b"], ["gh:o/b", "gh:o/a"]] {
        let home = handover_home();
        let addons = home.addons("_retail_");
        std::fs::remove_dir_all(addons.join("Old")).unwrap();
        let r = home.run(&["install", order[0], order[1], "-t", "retail"]);
        let envelope = r.expect(0);
        let mut got = items(&envelope);
        got.sort();
        assert_eq!(
            got,
            [pair("gh:o/a", "updated"), pair("gh:o/b", "installed")],
            "{order:?}\n{}",
            r.context()
        );
        let codes: Vec<&str> = envelope["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|w| w["code"].as_str())
            .collect();
        assert!(!codes.contains(&"ownership_transferred"), "{codes:?}");
        assert_eq!(owners_of_old(&home), ["B"], "{order:?}");
        let record = common::state::record(&home, "retail");
        assert_eq!(record.addons["a"].state, omaddons::model::AddonState::Ok);
        assert!(addons.join("Old").is_dir());
        home.run(&["undo"]).expect(0);
        assert_eq!(owners_of_old(&home), ["A"], "{order:?}: undone");
        assert!(!addons.join("Old").exists());
    }

    for order in [["gh:o/a", "gh:o/b"], ["gh:o/b", "gh:o/a"]] {
        let mut home = Home::new(&["wow"]);
        let (a1, a2) = (
            Rel::new("A", "v1", &["A", "Old"]),
            Rel::new("A", "v2", &["A", "ALocales"]),
        );
        home.installed_behind(A, ("v1", &a1.assets()), ("v2", &a2.assets()), &["retail"]);
        let b = Rel::new("B", "v1", &["B", "Old"]);
        gh_release(&home.http, B, "v1", &b.assets());
        // A hand-made folder the update would overwrite: A's update fails.
        let addons = home.addons("_retail_");
        std::fs::create_dir_all(addons.join("ALocales")).unwrap();
        std::fs::write(
            addons.join("ALocales/ALocales.toc"),
            "## Interface: 120105\n",
        )
        .unwrap();
        std::fs::remove_dir_all(addons.join("Old")).unwrap();
        let before = tree_hash(&addons);
        let run = ["install", order[0], order[1], "-t", "retail"];
        let mut preview = run.to_vec();
        preview.push("--dry-run");
        for (what, args) in [("preview", preview.as_slice()), ("run", run.as_slice())] {
            let r = home.run(args);
            let envelope = r.expect(4);
            let refused = envelope["error"]["details"]["items"]
                .as_array()
                .unwrap_or(&Vec::new())
                .iter()
                .find(|i| i["request"] == "gh:o/b")
                .map(|i| i["error"].clone())
                .unwrap_or_default();
            assert_eq!(
                (&refused["code"], &refused["message"]),
                (&json!("ownership_conflict"), &json!("Old belongs to A")),
                "{order:?} {what}\n{}",
                r.context()
            );
        }
        assert_eq!(tree_hash(&addons), before, "{order:?}: nothing moved");
        assert_eq!(owners_of_old(&home), ["A"], "{order:?}");
    }
}

#[test]
fn a_ref_asked_for_twice_installs_once() {
    let home = Home::new(&["wow"]);
    let a = Rel::new("A", "v1", &["A"]);
    gh_release(&home.http, A, "v1", &a.assets());
    let r = home.run(&["install", "gh:o/a", "gh:O/A", "-t", "retail"]);
    let envelope = r.expect(0);
    assert_eq!(
        items(&envelope),
        [pair("gh:o/a", "installed"), pair("gh:O/A", "skipped")],
        "{}",
        r.context()
    );
    let duplicate = &envelope["data"]["items"][1];
    assert_eq!(
        (
            &duplicate["skip_reason"],
            &duplicate["duplicate_of"],
            &duplicate["error"]
        ),
        (&json!("duplicate"), &json!("gh:o/a"), &Value::Null)
    );
    assert_eq!(envelope["partial"], false);
    assert_eq!(common::state::history(&home).len(), 1);
}

/// Asked for twice, an addon that fails is still every addon failing: the command fails
/// with that addon's error, as it does asked for once, never as a partial success whose
/// second item was "skipped".
#[test]
fn a_ref_asked_for_twice_that_fails_fails_the_command() {
    // A retail-only release on a Classic Era client: nothing in it loads there.
    let home = Home::new(&["wow_classic_era"]);
    let a = Rel::new("A", "v1", &["A"]);
    gh_release(&home.http, A, "v1", &a.assets());
    let once = home.run(&["install", "gh:o/a", "-t", "era"]);
    let failed = once.envelope();
    assert_eq!(failed["ok"], false, "{}", once.context());
    assert_ne!(once.code, 0, "{}", once.context());

    let twice = home.run(&["install", "gh:o/a", "gh:O/A", "-t", "era"]);
    let envelope = twice.expect(once.code);
    assert_eq!(
        (&envelope["ok"], &envelope["error"]["code"]),
        (&json!(false), &failed["error"]["code"]),
        "{}",
        twice.context()
    );
    assert_eq!(common::state::history(&home).len(), 0);
}

/// Starts the handover install paused after planning, lets `meanwhile` run to
/// completion, and returns the paused command's result.
fn while_planned(home: &Home, meanwhile: &[&str]) -> common::home::Run {
    let argv = ["install", "gh:o/a", "gh:o/b", "-t", "retail"];
    let pause = common::pause::Pause::new(home.env.root());
    let child = home.spawn(
        &argv,
        &[
            ("OMADDONS_FAILPOINTS", "engine.plan.done=pause"),
            pause.env(),
        ],
    );
    pause.reached("engine.plan.done");
    home.run(meanwhile).expect(0);
    pause.resume("engine.plan.done");
    common::home::wait(child, &argv)
}

#[test]
fn a_transaction_landing_between_plan_and_lock_is_replayed_against() {
    // Unrelated: both commit, and the handover is still one replace.
    let home = handover_home();
    let d = Rel::new("D", "v1", &["D"]);
    gh_release(&home.http, "https://github.com/o/d", "v1", &d.assets());
    let r = while_planned(&home, &["install", "gh:o/d", "-t", "retail"]);
    let envelope = r.expect(0);
    assert!(envelope["data"]["tx"].is_string(), "{}", r.context());
    let line = common::state::history(&home).pop().unwrap();
    assert_eq!(
        line.ops
            .iter()
            .filter(|o| o.folder.as_str() == "Old")
            .count(),
        1
    );
    assert!(
        common::state::record(&home, "retail")
            .addons
            .contains_key("d")
    );

    // One that takes a folder B claims: the replay refuses, plan_stale.
    let home = handover_home();
    let c = Rel::new("C", "v1", &["C", "B"]);
    gh_release(&home.http, "https://github.com/o/c", "v1", &c.assets());
    let before = tree_hash(&home.addons("_retail_"));
    let r = while_planned(&home, &["install", "gh:o/c", "-t", "retail"]);
    let text = r.stdout.clone();
    assert!(text.contains("\"plan_stale\""), "{}", r.context());
    assert!(
        text.contains("ownership_conflict"),
        "the cause\n{}",
        r.context()
    );
    assert_ne!(tree_hash(&home.addons("_retail_")), before, "C committed");
    assert!(
        !common::state::record(&home, "retail")
            .addons
            .contains_key("b")
    );
}

#[test]
fn a_dry_run_is_deterministic() {
    let home = handover_home();
    let run = || {
        let r = home.run(&["install", "gh:o/b", "gh:o/a", "-t", "retail", "--dry-run"]);
        let mut envelope = r.expect(0);
        envelope["meta"] = Value::Null;
        envelope.to_string()
    };
    let first = run();
    assert_eq!(run(), first);
    assert!(first.contains("\"replaced\":[\"Old\"]"), "{first}");
}
