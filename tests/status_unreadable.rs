//! `omaddons status` when one client's `Interface/AddOns` cannot be read (omad-mvq1w): a
//! link that leads nowhere, or a directory that cannot be listed.
//!
//! The failure is that client's, never the run's. Three clients in one Battle.net root,
//! Classic Era the unreadable one: the other two are reported in full; Era keeps the row
//! its record gives it and says its folders are unknown (`addons_unreadable`); one warning
//! about it mirrors the `io` error, with the fix its cause needs; the envelope is a
//! success with `partial: true`.
//! `--cached` and `-t` on the unreadable client answer the same way, `--check` fails as
//! for any client that needs attention, `list` follows the same rule, `doctor` calls no
//! folder of the client gone, and a change on that client is still refused, with the same
//! message and fix in the preview and the run.

use std::fs;

use serde_json::Value;
use support::{
    Unlistable, assert_others_reported, assert_unreadable_row, dangle, home, install, install_with,
    issue, row, warning,
};

const ERA: &str = "wow_classic_era";
const ERA_DIR: &str = "_classic_era_";
/// The doctor's failure mode for a client whose AddOns folder cannot be read.
const UNREADABLE: &str = "fm-external_artifacts-addons-unreadable";

#[cfg(test)]
mod support {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;

    use serde_json::Value;

    use super::{ERA, ERA_DIR, UNREADABLE};
    use crate::common::addons::toc;
    use crate::common::archives::zip_text;
    use crate::common::home::Home;

    /// Retail, Classic and Classic Era, with one addon installed on each.
    pub fn home() -> Home {
        let home = Home::new(&["wow", "wow_classic", ERA]);
        let status = home.run(&["status"]).expect(0);
        let rows = status["data"]["targets"].as_array().unwrap().clone();
        assert_eq!(rows.len(), 3, "{status}");
        for row in &rows {
            install(&home, row, 0);
        }
        home
    }

    /// The row of `product` in a status envelope.
    pub fn row<'a>(envelope: &'a Value, product: &str) -> &'a Value {
        envelope["data"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["product"] == product)
            .unwrap_or_else(|| panic!("no row for {product}: {envelope}"))
    }

    /// `install` of a one-folder addon built for `row`'s client, expecting `code`.
    pub fn install(home: &Home, row: &Value, code: i32) -> Value {
        install_with(home, row, &[], code)
    }

    pub fn install_with(home: &Home, row: &Value, flags: &[&str], code: i32) -> Value {
        let id = row["id"].as_str().unwrap();
        let dl = home.env.root().join("dl");
        fs::create_dir_all(&dl).unwrap();
        let zip = dl.join(format!("Foo-{id}.zip"));
        let interface = row["interface"].as_u64().unwrap().to_string();
        fs::write(&zip, zip_text(&[("Foo/Foo.toc", &toc(&interface, &[]))])).unwrap();
        let path = zip.display().to_string();
        let mut argv = vec!["install", "gh:o/foo", "--file", &path, "-t", id];
        argv.extend_from_slice(flags);
        home.run(&argv).expect(code)
    }

    /// Era's `Interface/AddOns` replaced by a link to a directory that does not exist;
    /// the directory it held is kept beside it. Returns where the link points.
    pub fn dangle(home: &Home) -> PathBuf {
        let addons = home.addons(ERA_DIR);
        fs::rename(&addons, addons.with_file_name("AddOns.kept")).unwrap();
        let nowhere = home.env.root().join("unmounted/AddOns");
        symlink(&nowhere, &addons).unwrap();
        nowhere
    }

    /// Era's `Interface/AddOns` with mode 000 until dropped (so the home can be removed).
    pub struct Unlistable(PathBuf);

    impl Unlistable {
        /// `None` when this user lists it anyway (root): the case cannot be made.
        pub fn new(home: &Home) -> Option<Self> {
            let addons = home.addons(ERA_DIR);
            fs::set_permissions(&addons, fs::Permissions::from_mode(0o000)).unwrap();
            let guard = Self(addons);
            fs::read_dir(&guard.0).is_err().then_some(guard)
        }
    }

    impl Drop for Unlistable {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
        }
    }

    /// The one warning that mirrors the client's `io` error, as a partial success's
    /// failed item is mirrored.
    pub fn warning(envelope: &Value) -> Value {
        let found: Vec<&Value> = envelope["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|w| w["code"] == "io")
            .collect();
        assert_eq!(found.len(), 1, "one warning about the client: {envelope}");
        found[0].clone()
    }

    /// What every answer about the home says: a success, partial, the other clients in
    /// full and Era's row from its record with its folders unknown.
    pub fn assert_others_reported(envelope: &Value) {
        assert_eq!(envelope["ok"], true, "{envelope}");
        assert_eq!(envelope["partial"], true, "{envelope}");
        assert_eq!(
            envelope["data"]["targets"].as_array().unwrap().len(),
            3,
            "{envelope}"
        );
        for product in ["wow", "wow_classic"] {
            let other = row(envelope, product);
            assert_eq!(other["addons_unreadable"], false, "{other}");
            assert_eq!(other["folders"]["managed"], 1, "{other}");
            assert_eq!(other["addons"]["total"], 1, "{other}");
            let attention = other["attention"].as_array().unwrap();
            assert!(attention.is_empty(), "{other}");
            assert_eq!(other["issues"], serde_json::json!([]), "{other}");
        }
        assert_unreadable_row(row(envelope, ERA));
        // The one issue is what the summary counts, and it is urgent.
        let summary = &envelope["data"]["summary"];
        assert_eq!(summary["issues"]["p1"], 1, "{summary}");
        assert_eq!(summary["state"], "attention", "{summary}");
    }

    /// The one issue of an unreadable row: the doctor's `addons-unreadable` finding.
    pub fn issue(era: &Value) -> &Value {
        let issues = era["issues"].as_array().unwrap();
        assert_eq!(
            issues.len(),
            1,
            "one issue, and no folder called gone: {era}"
        );
        let issue = &issues[0];
        assert_eq!(issue["id"], UNREADABLE, "{issue}");
        assert_eq!(issue["severity"], "P1", "{issue}");
        assert_eq!(
            issue["title"], "The AddOns folder cannot be read",
            "{issue}"
        );
        assert_eq!(issue["auto_fixable"], false, "{issue}");
        assert_eq!(issue["remediation"]["argv"], Value::Null, "{issue}");
        issue
    }

    pub fn assert_unreadable_row(era: &Value) {
        assert_eq!(era["addons_unreadable"], true, "{era}");
        assert_eq!(era["missing"], false, "{era}");
        assert_eq!(era["addons"]["total"], 1, "its record still counts: {era}");
        for class in [
            "protected",
            "managed",
            "shared",
            "linked",
            "unmanaged",
            "invalid",
        ] {
            assert_eq!(era["folders"][class], 0, "no folder is counted: {era}");
        }
        assert_eq!(
            era["attention"],
            serde_json::json!(["addons_unreadable"]),
            "{era}"
        );
        assert_eq!(
            era["drift"],
            serde_json::json!([]),
            "nothing is called missing: {era}"
        );
        // The doctor's rows `status` runs say why, once, and call no folder of it gone.
        issue(era);
    }
}

#[test]
fn a_link_that_leads_nowhere_is_that_clients_failure_alone() {
    let home = home();
    let nowhere = dangle(&home);
    for args in [&["status"][..], &["status", "--cached"][..]] {
        let envelope = home.run(args).expect(0);
        assert_others_reported(&envelope);
        let era = row(&envelope, ERA);
        let warning = warning(&envelope);
        assert_eq!(
            warning["targets"],
            serde_json::json!([era["id"]]),
            "{warning}"
        );
        let message = warning["message"].as_str().unwrap();
        assert!(
            message.contains("Interface/AddOns")
                && message.contains("leads nowhere")
                && message.contains(&nowhere.display().to_string()),
            "the link and where it points: {message}"
        );
        let fix = warning["fix"].as_str().unwrap();
        assert!(
            fix.contains("restore or mount") && !fix.contains("permissions"),
            "the fix of a link that leads nowhere: {fix}"
        );
        // The issue advises the same, in the same words.
        assert_eq!(issue(era)["remediation"]["command"], fix, "{era}");
    }
}

#[test]
fn a_directory_that_cannot_be_listed_is_that_clients_failure_alone() {
    let home = home();
    let Some(_unlistable) = Unlistable::new(&home) else {
        return;
    };
    for args in [&["status"][..], &["status", "--cached"][..]] {
        let envelope = home.run(args).expect(0);
        assert_others_reported(&envelope);
        let warning = warning(&envelope);
        let message = warning["message"].as_str().unwrap();
        assert!(
            message.contains("Interface/AddOns") && message.contains("Permission denied"),
            "{message}"
        );
        let fix = warning["fix"].as_str().unwrap();
        assert!(fix.contains("check the permissions of"), "{fix}");
        let era = row(&envelope, ERA);
        assert_eq!(issue(era)["remediation"]["command"], fix, "{era}");
    }
}

#[test]
fn the_unreadable_client_alone_still_answers() {
    let home = home();
    let era_id = {
        let status = home.run(&["status"]).expect(0);
        row(&status, ERA)["id"].as_str().unwrap().to_owned()
    };
    dangle(&home);
    let envelope = home.run(&["status", "-t", &era_id]).expect(0);
    assert_eq!(envelope["ok"], true, "{envelope}");
    assert_eq!(envelope["partial"], true, "{envelope}");
    let rows = envelope["data"]["targets"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{envelope}");
    assert_unreadable_row(&rows[0]);
    warning(&envelope);
}

#[test]
fn check_fails_for_the_unreadable_client_and_keeps_every_row() {
    let home = home();
    dangle(&home);
    let envelope = home.run(&["status", "--check"]).expect(6);
    assert_eq!(envelope["error"]["code"], "check_failed", "{envelope}");
    assert_eq!(
        envelope["data"]["targets"].as_array().unwrap().len(),
        3,
        "{envelope}"
    );
    assert_unreadable_row(row(&envelope, ERA));
}

#[test]
fn the_human_report_names_the_unreadable_client_once() {
    let home = home();
    let status = home.run(&["status"]).expect(0);
    let id = |product: &str| row(&status, product)["id"].as_str().unwrap().to_owned();
    let (retail, classic, era) = (id("wow"), id("wow_classic"), id(ERA));
    dangle(&home);
    let run = home.exec(&["status".to_owned()]);
    assert_eq!(run.code, 0, "{}", run.context());
    let lines: Vec<&str> = run.stdout.lines().collect();
    // The first line never says that nothing needs doing: it counts the client's issue.
    assert_eq!(lines[0], "1 issue (P1)", "{}", run.context());
    let line_of = |id: &str| {
        lines
            .iter()
            .find(|line| line.split_whitespace().next() == Some(id))
            .unwrap_or_else(|| panic!("no row for {id}: {}", run.context()))
    };
    for other in [&retail, &classic] {
        assert!(
            line_of(other).contains("1 addon in 1 folder"),
            "{}",
            run.context()
        );
    }
    assert!(
        line_of(&era).ends_with("1 addon recorded · AddOns cannot be read"),
        "{}",
        run.context()
    );
    // Its issue is under its row, with what to do about the link.
    assert!(
        lines
            .iter()
            .any(|line| line
                .starts_with("  P1 The AddOns folder cannot be read → restore or mount ")),
        "{}",
        run.context()
    );
    // No folder of it is called gone, and no reinstall is recommended.
    assert!(
        !run.stdout.contains("folder is gone") && !run.stdout.contains("--reinstall"),
        "{}",
        run.context()
    );
    let said =
        run.stdout.matches("leads nowhere").count() + run.stderr.matches("leads nowhere").count();
    assert_eq!(said, 1, "the cause, once: {}", run.context());
}

/// `doctor` reads the same directory: with it unreadable, one finding on the client says
/// so, with the fix its cause needs; no folder of the client is known to be gone, so no
/// finding says one is (its fix would be a reinstall, which is refused); and the checks
/// that list the directory say they did not run, advising the same fix, never to check
/// the permissions of a link that leads nowhere. With the directory back and empty, the
/// folder that is truly gone is found and the finding is gone.
#[test]
fn doctor_names_the_unreadable_client_once_and_calls_no_folder_gone() {
    let home = home();
    let status = home.run(&["status"]).expect(0);
    let era_id = row(&status, ERA)["id"].as_str().unwrap().to_owned();
    let findings = |report: &Value| -> Vec<Value> {
        report["findings"]
            .as_array()
            .unwrap_or_else(|| panic!("no findings: {report}"))
            .clone()
    };
    let with_id = |found: &[Value], slug: &str| -> Vec<Value> {
        let of = |f: &&Value| f["id"].as_str().unwrap().ends_with(slug);
        found.iter().filter(of).cloned().collect()
    };
    let healthy = home.run(&["doctor"]).envelope();
    assert_eq!(findings(&healthy), [] as [Value; 0], "{healthy}");

    let nowhere = dangle(&home);
    let dangling = home.run(&["doctor"]).envelope();
    let found = findings(&dangling);
    assert!(
        with_id(&found, "record-folder-missing").is_empty(),
        "{dangling}"
    );
    let unreadable = with_id(&found, "addons-unreadable");
    assert_eq!(unreadable.len(), 1, "once: {dangling}");
    let finding = &unreadable[0];
    assert_eq!(finding["id"], UNREADABLE, "{finding}");
    assert_eq!(finding["severity"], "P1", "{finding}");
    assert_eq!(finding["target"]["id"], era_id.as_str(), "{finding}");
    let evidence = &finding["evidence"];
    assert_eq!(evidence["reason"], "link_leads_nowhere", "{finding}");
    assert_eq!(
        evidence["path"],
        home.addons(ERA_DIR).display().to_string(),
        "{finding}"
    );
    assert_eq!(
        evidence["observed"],
        nowhere.display().to_string(),
        "{finding}"
    );
    let fix = finding["remediation"]["command"].as_str().unwrap();
    assert!(
        fix.starts_with("restore or mount ") && fix.contains(&nowhere.display().to_string()),
        "{fix}"
    );
    // The checks that list the directory did not run, and advise the same.
    let incomplete = with_id(&found, "check-incomplete");
    assert_eq!(
        found.len(),
        incomplete.len() + 1,
        "nothing else: {dangling}"
    );
    assert!(!incomplete.is_empty(), "{dangling}");
    for skipped in &incomplete {
        let advice = skipped["remediation"]["command"].as_str().unwrap();
        assert_eq!(
            advice,
            format!("{fix}, then run the check again"),
            "{skipped}"
        );
    }

    fs::create_dir_all(&nowhere).unwrap();
    let mounted = home.run(&["doctor"]).envelope();
    let found = findings(&mounted);
    assert_eq!(
        with_id(&found, "record-folder-missing").len(),
        1,
        "{mounted}"
    );
    assert!(with_id(&found, "addons-unreadable").is_empty(), "{mounted}");
    assert!(with_id(&found, "check-incomplete").is_empty(), "{mounted}");
}

/// A directory this user may not list is the same finding with the other reason, and the
/// checks that did not run keep their advice about permissions. `doctor explain` knows
/// the failure mode.
#[test]
fn doctor_says_unreadable_for_a_directory_that_cannot_be_listed() {
    let home = home();
    let Some(_unlistable) = Unlistable::new(&home) else {
        return;
    };
    let report = home.run(&["doctor"]).envelope();
    let found: Vec<&Value> = report["findings"].as_array().unwrap().iter().collect();
    let unreadable: Vec<&&Value> = found.iter().filter(|f| f["id"] == UNREADABLE).collect();
    assert_eq!(unreadable.len(), 1, "{report}");
    let evidence = &unreadable[0]["evidence"];
    assert_eq!(evidence["reason"], "unreadable", "{report}");
    assert!(evidence.get("observed").is_none(), "{report}");
    let addons = home.addons(ERA_DIR).display().to_string();
    assert_eq!(
        unreadable[0]["remediation"]["command"],
        format!("check the permissions of {addons}"),
        "{report}"
    );
    for skipped in found.iter().filter(|f| f["id"] != UNREADABLE) {
        let advice = skipped["remediation"]["command"].as_str().unwrap();
        assert!(advice.contains("check its permissions"), "{skipped}");
    }

    let explained = home.run(&["doctor", "explain", UNREADABLE]).envelope();
    let text = explained.to_string();
    assert!(
        text.contains("a client's AddOns folder cannot be read") && text.contains(UNREADABLE),
        "{explained}"
    );
}

/// `list` follows the same rule, whatever it was asked to show: the other clients are
/// listed as they are, the unreadable one by its record alone, with no folder counted,
/// none called missing and no drift checked.
#[test]
fn list_keeps_every_client_and_lists_the_unreadable_one_by_its_record() {
    let home = home();
    let status = home.run(&["status"]).expect(0);
    let era_id = row(&status, ERA)["id"].as_str().unwrap().to_owned();
    dangle(&home);
    let unread = |entry: &Value| {
        assert_eq!(entry["addons_unreadable"], true, "{entry}");
        assert_eq!(entry["addons_dir_missing"], false, "{entry}");
        let addons = entry["addons"].as_array().unwrap();
        assert_eq!(addons.len(), 1, "its record's addon: {entry}");
        assert_eq!(addons[0]["name"], "Foo", "{entry}");
        assert_eq!(
            addons[0]["missing_folders"],
            serde_json::json!([]),
            "{entry}"
        );
        assert!(
            addons[0].get("drift").is_none(),
            "no drift is checked: {entry}"
        );
        for (class, count) in entry["counts"].as_object().unwrap() {
            assert_eq!(count, 0, "{class}: {entry}");
        }
    };
    for args in [
        &["list"][..],
        &["list", "-v"][..],
        &["list", "--deep"][..],
        &["list", "--unmanaged", "--protected"][..],
    ] {
        let envelope = home.run(args).expect(0);
        assert_eq!(envelope["ok"], true, "{envelope}");
        assert_eq!(envelope["partial"], true, "{envelope}");
        let entries = envelope["data"]["targets"].as_array().unwrap();
        assert_eq!(entries.len(), 3, "{envelope}");
        for entry in entries {
            if entry["id"] == era_id.as_str() {
                unread(entry);
                continue;
            }
            assert_eq!(entry["addons_unreadable"], false, "{entry}");
            assert_eq!(entry["counts"]["managed"], 1, "{entry}");
            assert_eq!(entry["addons"].as_array().unwrap().len(), 1, "{entry}");
        }
        let warning = warning(&envelope);
        assert_eq!(warning["targets"], serde_json::json!([era_id]), "{warning}");
        let message = warning["message"].as_str().unwrap();
        assert!(message.contains("leads nowhere"), "{message}");
    }

    // Asked for alone, it answers in the same shape.
    let alone = home.run(&["list", "-t", &era_id]).expect(0);
    assert_eq!(alone["partial"], true, "{alone}");
    let entries = alone["data"]["targets"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{alone}");
    unread(&entries[0]);
    warning(&alone);

    let run = home.exec(&["list".to_owned()]);
    assert_eq!(run.code, 0, "{}", run.context());
    assert!(
        run.stdout
            .contains("1 addon recorded · AddOns cannot be read")
            && run.stdout.matches("1 addon in 1 folder").count() == 2
            && !run.stdout.contains("missing"),
        "{}",
        run.context()
    );
}

#[test]
fn a_change_on_the_unreadable_client_is_refused_alike_in_preview_and_run() {
    let home = home();
    let status = home.run(&["status"]).expect(0);
    let era = row(&status, ERA).clone();
    let nowhere = dangle(&home);
    let preview = install_with(&home, &era, &["--dry-run"], 1);
    let run = install(&home, &era, 1);
    for refused in [&preview, &run] {
        assert_eq!(refused["ok"], false, "{refused}");
        assert_eq!(refused["error"]["code"], "io", "{refused}");
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("leads nowhere") && message.contains(&nowhere.display().to_string()),
            "{message}"
        );
        let fix = refused["error"]["fix"].as_str().unwrap();
        assert!(fix.contains("restore or mount"), "{fix}");
    }
    assert_eq!(
        preview["error"]["message"], run["error"]["message"],
        "the preview and the run say the same"
    );
    assert_eq!(preview["error"]["fix"], run["error"]["fix"]);
    // Nothing was made behind the link, and the link is as it was.
    assert!(!nowhere.exists(), "no directory is created behind the link");
    assert!(
        fs::symlink_metadata(home.addons(ERA_DIR))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

/// `info` follows the same rule (omad-gs0pr). The unreadable client's entry is kept from
/// its record and says so (`addons_unreadable`), with no drift checked, so no folder of
/// it is called missing; the other clients' entries are as they are; one warning about
/// the client carries the `io` error and the fix its cause needs, and the answer is a
/// partial success.
#[test]
fn info_keeps_the_unreadable_clients_entry_and_calls_no_folder_missing() {
    let home = home();
    let status = home.run(&["status"]).expect(0);
    let era_id = row(&status, ERA)["id"].as_str().unwrap().to_owned();
    let info = ["info", "gh:o/foo", "--offline"];
    let entries = |envelope: &Value| envelope["data"]["installed"].as_array().unwrap().clone();
    let healthy = home.run(&info).expect(0);
    assert_eq!(healthy["partial"], false, "{healthy}");
    assert_eq!(entries(&healthy).len(), 3, "{healthy}");
    for entry in entries(&healthy) {
        assert_eq!(entry["addons_unreadable"], false, "{entry}");
        assert_eq!(entry["drift"]["state"], "clean", "{entry}");
    }

    let nowhere = dangle(&home);
    let envelope = home.run(&info).expect(0);
    assert_eq!(
        (&envelope["ok"], &envelope["partial"]),
        (&Value::Bool(true), &Value::Bool(true)),
        "{envelope}"
    );
    let installed = entries(&envelope);
    assert_eq!(installed.len(), 3, "{envelope}");
    for entry in &installed {
        let unreadable = entry["target"]["id"] == era_id.as_str();
        assert_eq!(entry["addons_unreadable"], unreadable, "{entry}");
        // The record's own word is kept either way.
        assert_eq!(entry["folders"], serde_json::json!(["Foo"]), "{entry}");
        assert_eq!(entry["state"], "ok", "{entry}");
        // No drift is checked on the unreadable client, so its entry reports none: the
        // field is never `null` in the 1.x contract, and `addons_unreadable` says why.
        assert_eq!(
            entry["drift"],
            serde_json::json!({"state": "clean", "files": 0}),
            "{entry}"
        );
        assert_eq!(entry["toc"].is_object(), !unreadable, "{entry}");
    }
    let warning = warning(&envelope);
    assert_eq!(warning["targets"], serde_json::json!([era_id]), "{warning}");
    let message = warning["message"].as_str().unwrap();
    assert!(
        message.contains("leads nowhere") && message.contains(&nowhere.display().to_string()),
        "{message}"
    );
    let fix = warning["fix"].as_str().unwrap();
    assert!(
        fix.contains("restore or mount") && !fix.contains("permissions"),
        "{fix}"
    );

    // The human report: the client's line says why nothing more is known, once.
    let argv: Vec<String> = info.iter().map(|a| (*a).to_owned()).collect();
    let run = home.exec(&argv);
    assert_eq!(run.code, 0, "{}", run.context());
    assert!(!run.stdout.contains("missing"), "{}", run.context());
    let line = run
        .stdout
        .lines()
        .find(|line| line.trim_start().starts_with(&format!("{era_id}:")))
        .unwrap_or_else(|| panic!("no line for {era_id}: {}", run.context()));
    assert!(
        line.ends_with(" · AddOns cannot be read"),
        "{}",
        run.context()
    );
    let said =
        run.stdout.matches("leads nowhere").count() + run.stderr.matches("leads nowhere").count();
    assert_eq!(said, 1, "the cause, once: {}", run.context());
}

/// A directory that cannot be listed is the same answer from `info`, with the fix about
/// its permissions.
#[test]
fn info_says_the_same_for_a_directory_that_cannot_be_listed() {
    let home = home();
    let status = home.run(&["status"]).expect(0);
    let era_id = row(&status, ERA)["id"].as_str().unwrap().to_owned();
    let Some(_unlistable) = Unlistable::new(&home) else {
        return;
    };
    let envelope = home.run(&["info", "gh:o/foo", "--offline"]).expect(0);
    assert_eq!(envelope["partial"], true, "{envelope}");
    let installed = envelope["data"]["installed"].as_array().unwrap();
    let unreadable: Vec<&Value> = installed
        .iter()
        .filter(|entry| entry["addons_unreadable"] == true)
        .collect();
    assert_eq!(unreadable.len(), 1, "{envelope}");
    assert_eq!(unreadable[0]["target"]["id"], era_id.as_str(), "{envelope}");
    assert_eq!(
        unreadable[0]["drift"],
        serde_json::json!({"state": "clean", "files": 0}),
        "{envelope}"
    );
    assert_eq!(unreadable[0]["toc"], Value::Null, "{envelope}");
    assert_eq!(
        unreadable[0]["folders"],
        serde_json::json!(["Foo"]),
        "{envelope}"
    );
    let warning = warning(&envelope);
    assert_eq!(warning["targets"], serde_json::json!([era_id]), "{warning}");
    let fix = warning["fix"].as_str().unwrap();
    assert!(fix.contains("check the permissions of"), "{fix}");
}
