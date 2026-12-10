//! `ignore` and `unignore` (omad-take-over-follow-ups-hh9z7.2), end to end: an unmanaged
//! addon left alone for good is recorded for its client in config.toml, whole, and
//! `status`, `adopt`'s report, `adopt --apply` and `list` keep to it; naming one of its
//! folders to `adopt` still adopts it and drops it from the list.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::common;
use common::addons::{addon_folder, toc};
use common::graph::{Folder, Node, release_graph};
use common::home::Home;

/// A file a person wrote: its comment and key must stay as they are.
const WRITTEN: &str = "# mine: keep this\ncheck_interval_hours = 6\n";

/// A retail folder requiring nothing.
const fn folder(name: &str) -> Folder<'_> {
    Folder {
        name,
        interface: "120105",
        deps: &[],
        optional: &[],
    }
}

/// Retail with two addons installed by hand that a take-over would adopt: Dbm (the
/// catalog's `gh:o/dbm`, two folders, DBM-Core and DBM-StatusBarTimers) and Bar
/// (`gh:o/bar`, one). config.toml holds [`WRITTEN`].
fn two_addons() -> Home {
    let home = Home::new(&["wow"]);
    let node = |base, folders| Node {
        base,
        tag: "v1",
        folders,
    };
    release_graph(
        &home.http,
        &[
            node(
                "https://github.com/o/dbm",
                &[folder("DBM-Core"), folder("DBM-StatusBarTimers")],
            ),
            node("https://github.com/o/bar", &[folder("Bar")]),
        ],
    );
    let omaddons = home.env.config().join("omaddons");
    let catalog_d = omaddons.join("catalog.d");
    fs::create_dir_all(&catalog_d).unwrap();
    fs::write(
        catalog_d.join("50-mine.toml"),
        "schema_version = \"1.0\"\n\n\
         [[addon]]\nname = \"Dbm\"\nref = \"gh:o/dbm\"\nfolders = [\"DBM-Core\", \"DBM-StatusBarTimers\"]\n\n\
         [[addon]]\nname = \"Bar\"\nref = \"gh:o/bar\"\nfolders = [\"Bar\"]\n",
    )
    .unwrap();
    fs::write(omaddons.join("config.toml"), WRITTEN).unwrap();
    let addons = home.addons("_retail_");
    for name in ["DBM-Core", "DBM-StatusBarTimers", "Bar"] {
        addon_folder(
            &addons,
            name,
            &[(&format!("{name}.toc"), &toc("120105", &[]))],
            &[("mine.lua", b"x")],
        );
    }
    home.run(&["status"]).expect(0);
    home
}

fn config_file(home: &Home) -> PathBuf {
    home.env.config().join("omaddons/config.toml")
}

fn config_text(home: &Home) -> String {
    fs::read_to_string(config_file(home)).unwrap()
}

/// `status --json`'s entry for retail.
fn retail_status(home: &Home) -> Value {
    let envelope = home.run(&["status"]).expect(0);
    envelope["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "retail")
        .cloned()
        .unwrap()
}

/// The argv of an envelope's commands, each joined by spaces.
fn commands(envelope: &Value) -> Vec<String> {
    envelope["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            c["argv"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a.as_str().unwrap())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

/// The folders of a list of `{folder, named}`.
fn folders(changes: &Value) -> Vec<&str> {
    changes
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["folder"].as_str().unwrap())
        .collect()
}

/// The names of retail's recorded addons, sorted.
fn recorded(home: &Home) -> Vec<String> {
    let mut names: Vec<String> = common::state::record(home, "retail")
        .addons
        .values()
        .map(|a| a.name.clone())
        .collect();
    names.sort();
    names
}

#[test]
fn ignore_records_the_whole_addon_and_status_stops_offering_it() {
    let home = two_addons();
    let before = retail_status(&home);
    assert_eq!(
        (
            &before["adoptable"],
            &before["adoptable_addons"],
            &before["ignored"]
        ),
        (&json!(3), &json!(2), &json!(0)),
        "{before}"
    );

    let envelope = home.run(&["ignore", "DBM-Core", "-t", "retail"]).expect(0);
    let t = &envelope["data"]["targets"][0];
    assert_eq!(t["target"]["id"], "retail");
    assert_eq!(folders(&t["added"]), ["DBM-Core", "DBM-StatusBarTimers"]);
    assert!(
        t["added"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["named"] == "DBM-Core")
    );
    assert_eq!(
        t["entries"],
        json!([
            { "folder": "DBM-Core", "present": true },
            { "folder": "DBM-StatusBarTimers", "present": true },
        ])
    );
    // The person's comment and key stay, the list goes under the client's table.
    let text = config_text(&home);
    assert!(text.starts_with(WRITTEN), "{text}");
    assert!(
        text.contains("[targets.retail]\nignore = [\"DBM-Core\", \"DBM-StatusBarTimers\"]"),
        "{text}"
    );

    // Unmanaged still, never adoptable, and said.
    let after = retail_status(&home);
    assert_eq!(
        (
            &after["adoptable"],
            &after["adoptable_addons"],
            &after["ignored"],
            &after["folders"]["unmanaged"]
        ),
        (
            &json!(1),
            &json!(1),
            &json!(2),
            &before["folders"]["unmanaged"]
        ),
        "{after}"
    );
    let human = home.exec(&["status".to_owned()]);
    assert!(human.stdout.contains("· 2 ignored"), "{}", human.context());
    // `list` says the same of the two addons, named as the player's own catalog names them.
    let listed = home.run(&["list", "--unmanaged", "-t", "retail"]).expect(0);
    let addons: Vec<Value> = listed["data"]["targets"][0]["unmanaged_addons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| json!([a["name"], a["identified"], a["ignored"]]))
        .collect();
    assert_eq!(
        addons,
        [json!(["Bar", true, false]), json!(["Dbm", true, true])],
        "{listed}"
    );

    // Asked again: nothing changes, and the file is not rewritten.
    let again = home
        .run(&["ignore", "DBM-StatusBarTimers", "-t", "retail"])
        .expect(0);
    let t = &again["data"]["targets"][0];
    assert_eq!(t["added"], json!([]));
    assert_eq!(
        folders(&t["unchanged"]),
        ["DBM-StatusBarTimers", "DBM-Core"]
    );
    assert_eq!(config_text(&home), text);

    // The way back: one folder named removes the addon's every entry.
    let envelope = home
        .run(&["unignore", "DBM-Core", "-t", "retail"])
        .expect(0);
    let t = &envelope["data"]["targets"][0];
    assert_eq!(folders(&t["removed"]), ["DBM-Core", "DBM-StatusBarTimers"]);
    assert_eq!(t["entries"], json!([]));
    let text = config_text(&home);
    assert!(text.starts_with(WRITTEN), "{text}");
    assert!(text.contains("ignore = []"), "{text}");
    let back = retail_status(&home);
    assert_eq!(
        (&back["adoptable_addons"], &back["ignored"]),
        (&json!(2), &json!(0)),
        "{back}"
    );
}

#[test]
fn a_client_whose_only_take_over_is_left_alone_gets_no_adopt_hint() {
    let home = two_addons();
    let adopt_hint = "omaddons adopt -t retail";
    assert!(
        commands(&home.run(&["status"]).expect(0))
            .iter()
            .any(|c| c == adopt_hint)
    );
    home.run(&["ignore", "DBM-Core", "Bar", "-t", "retail"])
        .expect(0);
    let envelope = home.run(&["status"]).expect(0);
    let given = commands(&envelope);
    assert!(
        !given.iter().any(|c| c.starts_with("omaddons adopt")),
        "{given:?}"
    );
    // Nothing else is unmanaged there, so there is nothing to look at either.
    assert!(
        !given.iter().any(|c| c.contains("--unmanaged")),
        "{given:?}"
    );
    let t = retail_status(&home);
    assert_eq!(
        (&t["adoptable"], &t["adoptable_addons"], &t["ignored"]),
        (&json!(0), &json!(0), &json!(3)),
        "{t}"
    );
}

#[test]
fn adopt_reports_the_addon_left_alone_and_apply_leaves_it() {
    let home = two_addons();
    // A member named records its addon: the catalog's Dbm is both folders.
    let envelope = home.run(&["ignore", "DBM-StatusBarTimers"]).expect(0);
    assert_eq!(
        folders(&envelope["data"]["targets"][0]["added"]),
        ["DBM-StatusBarTimers", "DBM-Core"]
    );

    let report = home.run(&["adopt", "-t", "retail"]).expect(0);
    let t = &report["data"]["targets"][0];
    let groups: Vec<&str> = t["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["name"].as_str().unwrap())
        .collect();
    assert_eq!(groups, ["Bar"], "{report}");
    assert_eq!(
        t["left_unmanaged"],
        json!([{
            "folders": ["DBM-Core", "DBM-StatusBarTimers"],
            "primary": "DBM-Core",
            "reason": "ignored",
        }]),
        "{report}"
    );
    assert!(
        commands(&report)
            .iter()
            .any(|c| c == "omaddons adopt --apply -t retail")
    );
    let human = home.exec(&["adopt".to_owned(), "-t".to_owned(), "retail".to_owned()]);
    assert!(
        human
            .stdout
            .contains("ignored; omaddons unignore DBM-Core -t retail offers it again"),
        "{}",
        human.context()
    );

    // With and without -t, --apply adopts Bar and never Dbm.
    let applied = home.run(&["adopt", "--apply"]).expect(0);
    let t = &applied["data"]["targets"][0];
    assert!(
        t["left_unmanaged"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["reason"] == "ignored" && l["primary"] == "DBM-Core"),
        "{applied}"
    );
    assert_eq!(recorded(&home), ["Bar"]);
    home.run(&["adopt", "--apply", "-t", "retail"]).expect(0);
    assert_eq!(recorded(&home), ["Bar"]);
}

#[test]
fn adopting_a_folder_by_name_drops_its_addon_from_the_list_and_undo_keeps_it_dropped() {
    let home = two_addons();
    home.run(&["ignore", "DBM-Core", "-t", "retail"]).expect(0);

    // A dry run says what it would drop, and drops nothing.
    let preview = home
        .run(&["adopt", "DBM-Core", "-t", "retail", "--dry-run"])
        .expect(0);
    assert_eq!(
        preview["data"]["targets"][0]["unignored"],
        json!(["DBM-Core", "DBM-StatusBarTimers"]),
        "{preview}"
    );
    assert!(config_text(&home).contains("ignore = [\"DBM-Core\", \"DBM-StatusBarTimers\"]"));

    let envelope = home.run(&["adopt", "DBM-Core", "-t", "retail"]).expect(0);
    assert_eq!(
        envelope["data"]["targets"][0]["unignored"],
        json!(["DBM-Core", "DBM-StatusBarTimers"]),
        "{envelope}"
    );
    assert_eq!(recorded(&home), ["Dbm"]);
    let text = config_text(&home);
    assert!(text.contains("ignore = []"), "{text}");
    assert!(text.starts_with(WRITTEN), "{text}");

    // Undo restores the records, never config.toml: unmanaged and offered again.
    home.run(&["undo", "-t", "retail"]).expect(0);
    assert_eq!(recorded(&home), Vec::<String>::new());
    let t = retail_status(&home);
    assert_eq!(
        (&t["adoptable_addons"], &t["ignored"]),
        (&json!(2), &json!(0)),
        "{t}"
    );
}

#[test]
fn list_marks_the_folders_left_alone() {
    let home = two_addons();
    home.run(&["ignore", "DBM-Core", "-t", "retail"]).expect(0);
    let envelope = home.run(&["list", "-t", "retail", "--unmanaged"]).expect(0);
    let t = &envelope["data"]["targets"][0];
    assert_eq!(t["counts"]["ignored"], 2, "{envelope}");
    assert_eq!(t["counts"]["unmanaged"], 3, "{envelope}");
    let marks: Vec<(&str, &Value)> = t["unmanaged"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["folder"].as_str().unwrap(), &f["ignored"]))
        .collect();
    assert_eq!(
        marks,
        [
            ("Bar", &json!(false)),
            ("DBM-Core", &json!(true)),
            ("DBM-StatusBarTimers", &json!(true)),
        ]
    );
    // Without --unmanaged, no folder rows; the count stays.
    let plain = home.run(&["list", "-t", "retail"]).expect(0);
    assert_eq!(plain["data"]["targets"][0]["counts"]["ignored"], 2);
}

#[test]
fn bare_ignore_lists_each_clients_entries_and_one_that_is_not_there() {
    let home = two_addons();
    let empty = home.run(&["ignore"]).expect(0);
    assert_eq!(empty["data"]["targets"][0]["entries"], json!([]));
    let human = home.exec(&["ignore".to_owned()]);
    assert!(
        human.stdout.contains("No client leaves an addon alone."),
        "{}",
        human.context()
    );

    home.run(&["ignore", "Bar", "-t", "retail"]).expect(0);
    fs::remove_dir_all(home.addons("_retail_").join("Bar")).unwrap();
    let listed = home.run(&["ignore"]).expect(0);
    assert_eq!(
        listed["data"]["targets"][0]["entries"],
        json!([{ "folder": "Bar", "present": false }])
    );
    let human = home.exec(&["ignore".to_owned()]);
    assert!(
        human.stdout.contains("retail: Bar (not there)"),
        "{}",
        human.context()
    );

    // Gone from every AddOns, it is still found by the list that names it.
    let envelope = home.run(&["unignore", "Bar"]).expect(0);
    assert_eq!(folders(&envelope["data"]["targets"][0]["removed"]), ["Bar"]);
}

#[test]
fn a_dry_run_records_nothing() {
    let home = two_addons();
    let envelope = home
        .run(&["ignore", "DBM-Core", "-t", "retail", "--dry-run"])
        .expect(0);
    assert_eq!(envelope["data"]["dry_run"], true);
    assert_eq!(
        folders(&envelope["data"]["targets"][0]["added"]),
        ["DBM-Core", "DBM-StatusBarTimers"]
    );
    assert_eq!(config_text(&home), WRITTEN);
}

#[test]
fn ignore_refuses_what_a_take_over_never_offers_and_records_nothing() {
    let home = two_addons();
    let addons = home.addons("_retail_");
    addon_folder(
        &addons,
        "Blizzard_Mine",
        &[("Blizzard_Mine.toc", &toc("120105", &[]))],
        &[],
    );
    let work = home.env.root().join("work/Linked");
    addon_folder(
        &home.env.root().join("work"),
        "Linked",
        &[("Linked.toc", &toc("120105", &[]))],
        &[],
    );
    std::os::unix::fs::symlink(&work, addons.join("Linked")).unwrap();
    home.run(&["adopt", "Bar", "-t", "retail"]).expect(0);

    for (folder, exit, code) in [
        ("Bar", 4, "ownership_conflict"),
        ("Linked", 4, "unmanaged_folder"),
        ("Blizzard_Mine", 4, "protected_folder"),
        ("Nowhere", 3, "not_found"),
    ] {
        // Named with a folder it would record: one refused, none recorded.
        let envelope = home
            .run(&["ignore", "DBM-Core", folder, "-t", "retail"])
            .expect(exit);
        assert_eq!(envelope["error"]["code"], code, "{envelope}");
        assert_eq!(config_text(&home), WRITTEN, "{folder}");
    }
    let managed = home.run(&["ignore", "Bar", "-t", "retail"]).expect(4);
    assert!(
        managed["error"]["message"]
            .as_str()
            .unwrap()
            .contains("managed on retail"),
        "{managed}"
    );
    // A name that cannot be a folder is the command line's error.
    let bad = home.run(&["ignore", "a/b", "-t", "retail"]).expect(2);
    assert_eq!(bad["error"]["code"], "usage");
}

#[test]
fn a_folder_on_two_clients_needs_its_client_named() {
    let home = Home::new(&["wow", "wow_classic"]);
    for client in ["_retail_", "_classic_"] {
        addon_folder(
            &home.addons(client),
            "Both",
            &[("Both.toc", &toc("120105, 50504", &[]))],
            &[],
        );
    }
    home.run(&["status"]).expect(0);
    let envelope = home.run(&["ignore", "Both"]).expect(3);
    assert_eq!(envelope["error"]["code"], "target_ambiguous");
    assert_eq!(
        envelope["error"]["details"]["candidates"],
        json!(["classic", "retail"])
    );
    let envelope = home.run(&["ignore", "Both", "-t", "classic"]).expect(0);
    assert_eq!(envelope["data"]["targets"][0]["target"]["id"], "classic");
    let text = config_text(&home);
    assert!(
        text.contains("[targets.classic]\nignore = [\"Both\"]"),
        "{text}"
    );
}

#[test]
fn a_hand_written_entry_that_cannot_be_a_folder_is_a_config_error_with_its_place() {
    let home = two_addons();
    fs::write(
        config_file(&home),
        "[targets.retail]\nignore = [\"Fine\", \"a/b\"]\n",
    )
    .unwrap();
    let envelope = home.run(&["status"]).expect(1);
    assert_eq!(envelope["error"]["code"], "state_corrupt", "{envelope}");
    assert_eq!(envelope["error"]["details"]["line"], 2, "{envelope}");
    assert!(
        envelope["error"]["message"]
            .as_str()
            .unwrap()
            .contains("line 2"),
        "{envelope}"
    );
}

#[test]
fn entries_match_ignoring_case() {
    let home = two_addons();
    fs::write(
        config_file(&home),
        format!("{WRITTEN}\n[targets.retail]\nignore = [\"bar\"]\n"),
    )
    .unwrap();
    let t = retail_status(&home);
    assert_eq!(
        (&t["adoptable_addons"], &t["ignored"]),
        (&json!(1), &json!(1)),
        "{t}"
    );
    let envelope = home.run(&["ignore", "BAR", "-t", "retail"]).expect(0);
    assert_eq!(envelope["data"]["targets"][0]["added"], json!([]));
}
