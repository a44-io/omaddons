//! e2e suite: `omaddons install` through the binary, `--file <dir>` among it (D1).
//!
//! `omaddons install` end to end: the binary over synthetic clients in a Wine prefix,
//! GitHub releases replayed from synthetic fixtures (`OMADDONS_HTTP_FIXTURES`) and, for
//! running clients, a synthetic `/proc` (`OMADDONS_PROC_ROOT`).

use crate::common;

use std::fs;
use std::path::Path;

use common::addons::{addon_folder, toc};
use common::archives::zip_text;
use common::home::{Home, Run};
use common::http::{Asset, gh_release};
use common::netlog::net_log;
use common::procfs::FakeProc;
use common::trees::{CustomRoot, listing, tree_hash};
use omaddons::discover::registry::marker_path;
use serde_json::Value;
use support::{
    argv_of, foo_release, items, mainline, state_files, warning_codes, warning_events, warnings_of,
};

#[cfg(test)]
mod support {
    use super::*;

    pub const FOO: &str = "https://github.com/o/foo";
    pub const BAR: &str = "https://github.com/o/bar";

    /// One asset of gh:o/foo whose TOC loads on `interfaces` (a TOC Interface value).
    pub fn foo_release(scenario: &Path, tag: &str, flavors: &[(&str, u32)], interfaces: &str) {
        let version = format!("## Version: {}", tag.trim_start_matches('v'));
        let toc_text = toc(interfaces, &["## Title: Foo", &version]);
        let options = toc(interfaces, &["## Title: Foo Options"]);
        let assets: [Asset<'_>; 1] = [(
            "Foo.zip",
            flavors,
            vec![
                ("Foo/Foo.toc", toc_text.as_str()),
                ("Foo/core.lua", tag),
                ("FooOptions/FooOptions.toc", options.as_str()),
            ],
        )];
        gh_release(scenario, FOO, tag, &assets);
    }

    /// Every file under `<state>/omaddons` except the request log, which records even
    /// a dry run's downloads (D13). Directories are left out: planning holds its
    /// in-flight lock under `inflight/` (vision §5.5) and removes only the file.
    pub fn state_files(home: &Home) -> Vec<String> {
        listing(&home.state())
            .lines()
            .filter(|p| !p.starts_with("net.log") && !p.is_empty())
            .filter(|p| home.state().join(p).is_file())
            .map(str::to_owned)
            .collect()
    }

    /// The envelope with its volatile values replaced, for snapshots. A dry run's token
    /// holds the build id, so it is never snapshotted raw.
    pub fn stable(envelope: &Value) -> Value {
        let mut text = envelope.to_string();
        for (value, placeholder) in [
            (&envelope["data"]["tx"], "<tx>"),
            (&envelope["data"]["target"]["key"], "<key>"),
            (&envelope["data"]["precondition"], "<precondition>"),
            (&envelope["data"]["plan_id"], "<plan>"),
            (&envelope["data"]["plan_expires_at"], "<expires>"),
        ] {
            if let Some(v) = value.as_str() {
                text = text.replace(v, placeholder);
            }
        }
        let mut stable: Value = serde_json::from_str(&text).unwrap();
        stable["meta"] = Value::from("<meta>");
        stable["tool_version"] = Value::from("<version>");
        stable
    }

    pub fn mainline() -> &'static [(&'static str, u32)] {
        &[("mainline", 120_105)]
    }

    pub fn items(envelope: &Value) -> &Vec<Value> {
        envelope["data"]["items"].as_array().unwrap()
    }

    pub fn warning_codes(envelope: &Value) -> Vec<&str> {
        envelope["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|w| w["code"].as_str())
            .collect()
    }

    pub fn argv_of(value: &Value) -> Vec<String> {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_owned())
            .collect()
    }

    /// The only target record's file.
    pub fn record_file(home: &Home) -> std::path::PathBuf {
        fs::read_dir(home.state().join("targets"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                let name = p.file_name().unwrap().to_string_lossy();
                name.ends_with(".json") && !name.ends_with(".files.json")
            })
            .unwrap()
    }

    /// The record of addon `key` (its lowercase name).
    pub fn addon_record(home: &Home, key: &str) -> Value {
        let record: Value = serde_json::from_slice(&fs::read(record_file(home)).unwrap()).unwrap();
        record["addons"][key].clone()
    }

    /// The stderr NDJSON events of `r`.
    pub fn events(r: &Run) -> Vec<Value> {
        r.stderr
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    /// The warnings of `code` in an envelope.
    pub fn warnings_of(envelope: &Value, code: &str) -> Vec<Value> {
        envelope["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|w| w["code"] == code)
            .cloned()
            .collect()
    }

    /// The `(code, message)` of each stderr `warning` event of `code`.
    pub fn warning_events(r: &Run, code: &str) -> Vec<(String, String)> {
        events(r)
            .into_iter()
            .filter(|e| e["event"] == "warning" && e["code"] == code)
            .map(|e| (code.to_owned(), e["message"].as_str().unwrap().to_owned()))
            .collect()
    }

    /// A zip of gh:o/foo at `version` in `dir`.
    pub fn foo_zip(dir: &Path, version: &str) -> String {
        let text = toc("120105", &[&format!("## Version: {version}")]);
        let path = dir.join(format!("Foo-{version}.zip"));
        fs::write(
            &path,
            zip_text(&[("Foo/Foo.toc", &text), ("Foo/core.lua", version)]),
        )
        .unwrap();
        path.display().to_string()
    }

    /// The one archive in the blob cache, removed: what a cache emptied by hand, or by
    /// another process, leaves a run that has downloaded and not yet read it.
    pub fn remove_the_cached_archive(home: &Home) {
        let archives: Vec<_> = fs::read_dir(home.env.cache().join("omaddons/blobs"))
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().len() == 64)
            .collect();
        assert_eq!(archives.len(), 1, "{archives:?}");
        fs::remove_file(archives[0].path()).unwrap();
    }
}

#[test]
fn install_then_unchanged_then_update() {
    let mut home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");

    let r = home.run(&["install", "gh:o/foo", "-t", "retail"]);
    let envelope = r.expect(0);
    assert_eq!(envelope["ok"], true, "{}", r.context());
    let tx = envelope["data"]["tx"].as_str().unwrap().to_owned();
    let item = &items(&envelope)[0];
    assert_eq!(
        (
            &item["status"],
            &item["to_version"],
            &item["version_confidence"]
        ),
        (
            &Value::from("installed"),
            &Value::from("v1.0.0"),
            &Value::from("release")
        ),
        "{}",
        r.context()
    );
    assert_eq!(envelope["data"]["kind"], "install");
    for folder in ["Foo", "FooOptions"] {
        assert!(
            home.addons("_retail_").join(folder).is_dir(),
            "{folder}\n{}",
            listing(&home.addons("_retail_"))
        );
    }
    assert_eq!(
        envelope["commands"][0]["argv"],
        serde_json::json!(["omaddons", "undo", tx]),
        "{}",
        r.context()
    );
    insta::assert_json_snapshot!("install_success", support::stable(&envelope));
    // Snapshots sort keys; the wire keeps the documented order.
    for keys in [
        &[
            "\"dry_run\"",
            "\"target\"",
            "\"tx\"",
            "\"kind\"",
            "\"items\"",
            "\"reload_required\"",
            "\"atomic_swap\"",
        ][..],
        &[
            "\"request\"",
            "\"ref\"",
            "\"name\"",
            "\"status\"",
            "\"from_version\"",
            "\"to_version\"",
            "\"version_confidence\"",
            "\"channel\"",
            "\"folders\"",
            "\"error\"",
        ][..],
    ] {
        let at: Vec<usize> = keys.iter().map(|k| r.stdout.find(k).unwrap()).collect();
        assert!(at.is_sorted(), "{keys:?} out of order\n{}", r.stdout);
    }

    // Again: nothing to do, nothing written.
    let addons = tree_hash(&home.client("_retail_"));
    let state = tree_hash(&home.state().join("targets"));
    let r = home.run(&["install", "gh:o/foo", "-t", "retail"]);
    let envelope = r.expect(0);
    assert_eq!(
        (&envelope["data"]["tx"], &items(&envelope)[0]["status"]),
        (&Value::Null, &Value::from("unchanged")),
        "{}",
        r.context()
    );
    assert!(envelope["commands"].as_array().is_none_or(Vec::is_empty));
    assert_eq!(tree_hash(&home.client("_retail_")), addons);
    assert_eq!(tree_hash(&home.state().join("targets")), state);
    insta::assert_json_snapshot!("install_unchanged", support::stable(&envelope));

    // A newer release: installing by the installed name updates it.
    let next = home.scenario("http-v2");
    foo_release(&next, "v2.0.0", mainline(), "120105");
    let r = home.run(&["install", "Foo", "-t", "retail"]);
    let envelope = r.expect(0);
    let item = &items(&envelope)[0];
    assert_eq!(
        (
            &envelope["data"]["kind"],
            &item["status"],
            &item["from_version"],
            &item["to_version"],
            &item["ref"]
        ),
        (
            &Value::from("update"),
            &Value::from("updated"),
            &Value::from("v1.0.0"),
            &Value::from("v2.0.0"),
            &Value::from("gh:o/foo")
        ),
        "{}",
        r.context()
    );
    let core = fs::read_to_string(home.addons("_retail_").join("Foo/core.lua")).unwrap();
    assert_eq!(core, "v2.0.0");
}

#[test]
fn the_first_install_registers_the_target() {
    let home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let client = home.client("_retail_");
    assert!(!marker_path(&client).exists());

    let envelope = home.run(&["install", "gh:o/foo", "-t", "retail"]).expect(0);
    let key = envelope["data"]["target"]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let marker = fs::read_to_string(marker_path(&client)).unwrap();
    assert!(marker.contains(&key), "{marker}");

    let targets = home.run(&["targets"]).expect(0);
    let retail = targets["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "retail")
        .unwrap()
        .clone();
    assert_eq!(retail["key"], key.as_str());

    let again = home.run(&["install", "gh:o/foo", "-t", "retail"]).expect(0);
    assert_eq!(
        again["data"]["target"],
        serde_json::json!({"id": "retail", "key": key})
    );
}

#[test]
fn two_compatible_live_targets_are_ambiguous_and_each_fix_works() {
    let home = Home::new(&["wow", "wow_classic"]);
    foo_release(
        &home.http,
        "v1.0.0",
        &[("mainline", 120_105), ("mists", 50_504)],
        "120105, 50504",
    );
    let r = home.run(&["install", "gh:o/foo"]);
    let envelope = r.expect(3);
    let error = &envelope["error"];
    assert_eq!(error["code"], "target_ambiguous", "{}", r.context());
    assert_eq!(
        argv_of(&error["fix_argv"]),
        ["omaddons", "install", "gh:o/foo", "-t", "classic"]
    );
    let alternatives = error["alternatives"].as_array().unwrap();
    assert_eq!(alternatives.len(), 1, "{}", r.context());
    assert_eq!(
        argv_of(&alternatives[0]["argv"]),
        ["omaddons", "install", "gh:o/foo", "-t", "retail"]
    );
    insta::assert_json_snapshot!("install_ambiguous", support::stable(&envelope));
    assert!(
        !home.addons("_classic_").join("Foo").exists()
            && !home.addons("_retail_").join("Foo").exists()
    );

    let fix: Vec<String> = argv_of(&error["fix_argv"])[1..].to_vec();
    let r = home.exec(&[fix, vec!["--json".to_owned()]].concat());
    let envelope = r.expect(0);
    assert_eq!(
        envelope["data"]["target"]["id"],
        "classic",
        "{}",
        r.context()
    );
    assert!(home.addons("_classic_").join("Foo").is_dir());
}

#[test]
fn the_single_compatible_live_target_is_chosen() {
    let home = Home::new(&["wow", "wow_classic"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let r = home.run(&["install", "gh:o/foo"]);
    let envelope = r.expect(0);
    assert_eq!(
        envelope["data"]["target"]["id"],
        "retail",
        "{}",
        r.context()
    );
    assert!(home.addons("_retail_").join("Foo").is_dir());
    assert!(!home.addons("_classic_").join("Foo").exists());
    // The probe tried the zip on both clients and the real run installed it: one
    // download (M2-D28).
    let log = net_log(&home);
    assert_eq!(log.count_purpose("asset"), 1, "{}", log.context());
}

/// The probe that chooses a client plans with the run's `--force`: an unmanaged folder
/// `--force` replaces fails no client, so the fix the refusal names works.
#[test]
fn force_reaches_the_probe_that_chooses_the_client() {
    let home = Home::new(&["wow", "wow_classic"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let unmanaged = home.addons("_retail_").join("Foo");
    fs::create_dir_all(&unmanaged).unwrap();
    fs::write(unmanaged.join("Foo.toc"), "## Interface: 120105\n").unwrap();
    let r = home.run(&["install", "gh:o/foo"]);
    let envelope = r.expect(4);
    assert_eq!(
        envelope["error"]["code"],
        "unmanaged_folder",
        "{}",
        r.context()
    );
    let r = home.run(&["install", "gh:o/foo", "--force"]);
    let envelope = r.expect(0);
    assert_eq!(
        envelope["data"]["target"]["id"],
        "retail",
        "{}",
        r.context()
    );
}

#[test]
fn test_clients_are_only_chosen_with_t() {
    let home = Home::new(&["wow", "wowt"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105, 120100");
    let envelope = home.run(&["install", "gh:o/foo"]).expect(0);
    assert_eq!(envelope["data"]["target"]["id"], "retail");

    let home = Home::new(&["wowt"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105, 120100");
    let r = home.run(&["install", "gh:o/foo"]);
    let envelope = r.expect(3);
    assert_eq!(
        envelope["error"]["code"],
        "target_not_found",
        "{}",
        r.context()
    );
    let fix = argv_of(&envelope["error"]["fix_argv"]);
    assert_eq!(fix, ["omaddons", "install", "gh:o/foo", "-t", "ptr"]);
    let r = home.exec(&[fix[1..].to_vec(), vec!["--json".to_owned()]].concat());
    assert_eq!(
        r.expect(0)["data"]["target"]["id"],
        "ptr",
        "{}",
        r.context()
    );
}

#[test]
fn some_items_failing_is_partial_and_strict_makes_it_exit_6() {
    let home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let vanilla = toc("11509", &["## Title: Bar"]);
    let assets: [Asset<'_>; 1] = [(
        "Bar.zip",
        &[("vanilla", 11_509)],
        vec![("Bar/Bar_Vanilla.toc", vanilla.as_str())],
    )];
    gh_release(&home.http, support::BAR, "v1", &assets);

    let r = home.run(&["install", "gh:o/foo", "gh:o/bar", "-t", "retail"]);
    let envelope = r.expect(0);
    assert_eq!(
        (&envelope["ok"], &envelope["partial"]),
        (&Value::Bool(true), &Value::Bool(true)),
        "{}",
        r.context()
    );
    assert_eq!(items(&envelope).len(), 2, "{}", r.context());
    let (foo, bar) = (&items(&envelope)[0], &items(&envelope)[1]);
    assert_eq!(foo["status"], "installed");
    assert_eq!(
        (&bar["status"], &bar["error"]["code"]),
        (
            &Value::from("failed"),
            &Value::from("no_compatible_release")
        ),
        "{}",
        r.context()
    );
    assert!(
        warning_codes(&envelope).contains(&"no_compatible_release"),
        "{}",
        r.context()
    );
    insta::assert_json_snapshot!("install_partial", support::stable(&envelope));

    let r = home.run(&[
        "install", "gh:o/foo", "gh:o/bar", "-t", "retail", "--strict",
    ]);
    let envelope = r.expect(6);
    assert_eq!(
        (&envelope["ok"], &envelope["error"]["code"]),
        (&Value::Bool(false), &Value::from("check_failed")),
        "{}",
        r.context()
    );
    assert_eq!(items(&envelope).len(), 2, "data stays populated");
}

#[test]
fn every_item_failing_is_the_first_items_error() {
    let home = Home::new(&["wow"]);
    let vanilla = toc("11509", &[]);
    let assets: [Asset<'_>; 1] = [(
        "Bar.zip",
        &[("vanilla", 11_509)],
        vec![("Bar/Bar_Vanilla.toc", vanilla.as_str())],
    )];
    gh_release(&home.http, support::BAR, "v1", &assets);

    let r = home.run(&["install", "gh:o/bar", "gh:", "-t", "retail"]);
    let envelope = r.expect(3);
    assert_eq!(
        envelope["error"]["code"],
        "no_compatible_release",
        "{}",
        r.context()
    );
    let listed: Vec<&str> = envelope["error"]["details"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["request"].as_str().unwrap())
        .collect();
    assert_eq!(listed, ["gh:o/bar", "gh:"]);

    let r = home.run(&["install", "gh:", "gh:o/bar", "-t", "retail"]);
    let envelope = r.expect(2);
    assert_eq!(envelope["error"]["code"], "ref_invalid", "{}", r.context());
}

#[test]
fn a_dry_run_writes_nothing_and_registers_nothing() {
    let home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let client = tree_hash(&home.client("_retail_"));
    let state = state_files(&home);

    let r = home.run(&["install", "gh:o/foo", "-t", "retail", "--dry-run"]);
    let envelope = r.expect(0);
    let data = &envelope["data"];
    assert_eq!(
        (&data["dry_run"], &data["tx"], &data["target"]["key"]),
        (&Value::Bool(true), &Value::Null, &Value::Null),
        "{}",
        r.context()
    );
    let item = &items(&envelope)[0];
    assert_eq!(item["status"], "installed", "the same schema as a real run");
    assert_eq!(
        item["folders"]["added"],
        serde_json::json!(["Foo", "FooOptions"])
    );
    assert_eq!(
        tree_hash(&home.client("_retail_")),
        client,
        "the client dir is untouched"
    );
    assert_eq!(state_files(&home), state, "{}", listing(&home.state()));
    assert!(!marker_path(&home.client("_retail_")).exists());
    assert!(!home.state().join("registry.json").exists());
}

#[test]
fn a_downloaded_archive_installs_under_the_given_ref() {
    let home = Home::new(&["wow"]);
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let zip = dl.join("Foo-3.1.4.zip");
    let text = toc("120105", &["## Version: 3.1.4"]);
    fs::write(&zip, zip_text(&[("Foo/Foo.toc", &text)])).unwrap();
    let path = zip.display().to_string();

    let r = home.run(&["install", "gh:o/foo", "--file", &path, "-t", "retail"]);
    let envelope = r.expect(0);
    let item = &items(&envelope)[0];
    assert_eq!(
        (
            &item["ref"],
            &item["to_version"],
            &item["version_confidence"]
        ),
        (
            &Value::from("gh:o/foo"),
            &Value::from("3.1.4"),
            &Value::from("toc")
        ),
        "{}",
        r.context()
    );
    assert!(home.addons("_retail_").join("Foo/Foo.toc").is_file());

    let r = home.run(&["install", "gh:o/foo", "gh:o/bar", "--file", &path]);
    assert_eq!(r.expect(2)["error"]["code"], "usage", "{}", r.context());
    let r = home.run(&["install", &path, "--version", "1.0", "-t", "retail"]);
    assert_eq!(r.expect(2)["error"]["code"], "usage", "{}", r.context());
}

/// A folder an addon's record lists is that addon's while the record says so, on disk or
/// not. Sack ships `Sack` and the library `Lib`; `Lib` is deleted by hand; another addon
/// that ships `Lib` is then refused as for a folder that is there, and takes it over only
/// with `--force`. Without that, both records listed `Lib`, and removing Sack deleted
/// the other addon's folder (omad-xyip6.10).
#[test]
fn a_recorded_folder_gone_from_disk_is_still_its_owners() {
    let home = Home::new(&["wow"]);
    let addons = home.addons("_retail_");
    let text = toc("120105", &[]);
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let archive = |name: &str, entries: &[(&str, &str)]| {
        let path = dl.join(name);
        fs::write(&path, zip_text(entries)).unwrap();
        path.display().to_string()
    };
    let sack = archive(
        "Sack.zip",
        &[("Sack/Sack.toc", &text), ("Lib/Lib.toc", &text)],
    );
    let lib = archive("Lib.zip", &[("Lib/Lib.toc", &text)]);
    home.run(&["install", "gh:o/sack", "--file", &sack, "-t", "retail"])
        .expect(0);
    fs::remove_dir_all(addons.join("Lib")).unwrap();

    let install = ["install", "gh:o/lib", "--file", &lib, "-t", "retail"];
    let r = home.run(&install);
    let envelope = r.expect(4);
    assert_eq!(
        envelope["error"]["code"],
        "ownership_conflict",
        "{}",
        r.context()
    );
    assert!(!addons.join("Lib").exists(), "nothing was installed");

    let mut forced = install.to_vec();
    forced.push("--force");
    let r = home.run(&forced);
    let envelope = r.expect(0);
    assert!(
        warning_codes(&envelope).contains(&"ownership_transferred"),
        "{}",
        r.context()
    );
    // One record lists the folder now: removing Sack leaves the library alone.
    home.run(&["remove", "Sack", "-t", "retail"]).expect(0);
    assert!(addons.join("Lib/Lib.toc").is_file(), "Lib is the other's");
    assert!(!addons.join("Sack").exists());
}

#[test]
fn refusals_exit_4_and_force_resolves_only_ownership_and_unmanaged() {
    let mut home = Home::new(&["wow"]);
    let addons = home.addons("_retail_");
    let retail_toc = toc("120105", &[]);
    addon_folder(
        &addons,
        "Foo",
        &[("Foo.toc", &retail_toc)],
        &[("mine.lua", b"x")],
    );
    addon_folder(&addons, "baz", &[("baz.toc", &retail_toc)], &[]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let archive = |name: &str, entries: &[(&str, &str)]| {
        let path = dl.join(name);
        fs::write(&path, zip_text(entries)).unwrap();
        path.display().to_string()
    };
    let refused = |r: &Run, code: &str| {
        let envelope = r.expect(4);
        assert_eq!(envelope["error"]["code"], code, "{}", r.context());
        assert!(
            envelope["error"]["fix"]
                .as_str()
                .is_some_and(|f| !f.is_empty()),
            "{}",
            r.context()
        );
        envelope
    };

    // unmanaged_folder: adopt it (see below), or --force replaces it.
    let envelope = refused(
        &home.run(&["install", "gh:o/foo", "-t", "retail"]),
        "unmanaged_folder",
    );
    assert_eq!(
        argv_of(&envelope["error"]["fix_argv"]),
        [
            "omaddons", "adopt", "Foo", "--ref", "gh:o/foo", "-t", "retail"
        ]
    );
    assert_eq!(
        argv_of(&envelope["error"]["alternatives"][0]["argv"])
            .last()
            .unwrap(),
        "--force"
    );
    assert!(addons.join("Foo/mine.lua").exists());
    home.run(&["install", "gh:o/foo", "-t", "retail", "--force"])
        .expect(0);
    assert!(!addons.join("Foo/mine.lua").exists());

    // ownership_conflict, then --force transfers the folder.
    let bar = toc("120105", &[]);
    let path = archive(
        "Bar.zip",
        &[("Bar/Bar.toc", &bar), ("FooOptions/FooOptions.toc", &bar)],
    );
    refused(
        &home.run(&["install", "gh:o/bar", "--file", &path, "-t", "retail"]),
        "ownership_conflict",
    );
    let r = home.run(&[
        "install", "gh:o/bar", "--file", &path, "-t", "retail", "--force",
    ]);
    let envelope = r.expect(0);
    assert!(
        warning_codes(&envelope).contains(&"ownership_transferred"),
        "{}",
        r.context()
    );

    // case_collision and protected_folder, with or without --force.
    let path = archive("Baz.zip", &[("Baz/Baz.toc", &retail_toc)]);
    for force in [false, true] {
        let mut args = vec!["install", "gh:o/baz", "--file", &path, "-t", "retail"];
        if force {
            args.push("--force");
        }
        refused(&home.run(&args), "case_collision");
    }
    let path = archive(
        "Blizz.zip",
        &[("Blizzard_AuctionUI/Blizzard_AuctionUI.toc", &retail_toc)],
    );
    for force in [false, true] {
        let mut args = vec!["install", "gh:o/blizz", "--file", &path, "-t", "retail"];
        if force {
            args.push("--force");
        }
        refused(&home.run(&args), "protected_folder");
    }
    assert!(addons.join("baz").is_dir() && !addons.join("Baz").exists());

    // wrong_flavor: an archive whose only TOC is for another client.
    let path = archive("Old.zip", &[("Old/Old_Vanilla.toc", &toc("11509", &[]))]);
    refused(
        &home.run(&["install", "gh:o/old", "--file", &path, "-t", "retail"]),
        "wrong_flavor",
    );

    // game_running: a running 3.3.5a client takes no change under the safe policy.
    let legacy = CustomRoot::at(home.env.home().join("Games/wow-335"))
        .version(3, 3, 5, 12_340)
        .build();
    let added = home.run(&[
        "targets",
        "add",
        &legacy.display().to_string(),
        "--name",
        "wotlk",
    ]);
    added.expect(0);
    let exe = legacy.join("Wow.exe").display().to_string();
    let proc = FakeProc::new(home.env.root().join("proc")).process(
        9,
        true,
        "Wow.exe",
        &["/usr/bin/wine", &exe],
        &[],
    );
    home.proc = Some(proc.root().to_path_buf());
    let path = archive("Legacy.zip", &[("Legacy/Legacy.toc", &toc("30300", &[]))]);
    let envelope = refused(
        &home.run(&["install", "gh:o/legacy", "--file", &path, "-t", "wotlk"]),
        "game_running",
    );
    assert_eq!(
        argv_of(&envelope["error"]["fix_argv"]).last().unwrap(),
        "--while-running"
    );
}

/// A file in AddOns named like a folder the release ships, in any case, is refused at
/// plan time, the dry run as the run and even forced, naming the file and what to do,
/// with nothing staged; moved away, the same install goes through (omad-4h0d.14). It
/// was planned as a new folder, and the commit found the name taken and called it a
/// retryable `plan_stale`, every time. A symlink to a file is a linked entry, refused
/// at plan time too.
#[test]
fn a_file_named_like_an_incoming_folder_is_refused_at_plan_time() {
    let home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let addons = home.addons("_retail_");
    fs::write(addons.join("foo"), "not an addon").unwrap();
    let before = tree_hash(&addons);
    let stage = home.client("_retail_").join("Interface/.omaddons/stage");
    for extra in [&["--dry-run"][..], &[], &["--force"]] {
        let mut args = vec!["install", "gh:o/foo", "-t", "retail"];
        args.extend_from_slice(extra);
        let r = home.run(&args);
        let envelope = r.expect(4);
        let error = &envelope["error"];
        assert_eq!(
            (&error["code"], &error["retryable"]),
            (&Value::from("unmanaged_folder"), &Value::Bool(false)),
            "{extra:?}: {}",
            r.context()
        );
        assert_eq!(
            error["message"],
            "foo in AddOns is not a folder, and Foo needs its name"
        );
        assert_eq!(
            (&error["fix"], &error["fix_argv"]),
            (
                &Value::from("move foo out of AddOns, then run the command again"),
                &Value::Null
            )
        );
        let folder = &error["details"]["folders"][0];
        assert_eq!(
            (&folder["reason"], &folder["class"], &folder["existing"]),
            (
                &Value::from("not_a_folder"),
                &Value::from("invalid"),
                &Value::from("foo")
            ),
            "{}",
            error["details"]
        );
        assert_eq!(tree_hash(&addons), before, "{extra:?}: AddOns untouched");
        assert!(
            fs::read_dir(&stage).map_or(true, |mut d| d.next().is_none()),
            "{extra:?}: nothing staged"
        );
    }
    fs::rename(addons.join("foo"), home.env.root().join("foo")).unwrap();
    home.run(&["install", "gh:o/foo", "-t", "retail"]).expect(0);
    assert!(addons.join("Foo/Foo.toc").is_file());

    // A symlink to a file: linked, at plan time, also forced.
    let home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let addons = home.addons("_retail_");
    let file = home.env.root().join("a-file");
    fs::write(&file, "x").unwrap();
    std::os::unix::fs::symlink(&file, addons.join("FooOptions")).unwrap();
    for extra in [&["--dry-run"][..], &[], &["--force"]] {
        let mut args = vec!["install", "gh:o/foo", "-t", "retail"];
        args.extend_from_slice(extra);
        let r = home.run(&args);
        let envelope = r.expect(4);
        assert_eq!(
            (
                &envelope["error"]["code"],
                &envelope["error"]["details"]["folders"][0]["reason"]
            ),
            (&Value::from("unmanaged_folder"), &Value::from("linked")),
            "{extra:?}: {}",
            r.context()
        );
    }
}

#[test]
fn installing_over_an_unmanaged_folder_offers_adopt_which_records_it_as_it_is() {
    let home = Home::new(&["wow"]);
    let addons = home.addons("_retail_");
    let retail_toc = toc("120105", &[]);
    addon_folder(
        &addons,
        "Foo",
        &[("Foo.toc", &retail_toc)],
        &[("mine.lua", b"x")],
    );
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let tree = tree_hash(&addons);
    let r = home.run(&["install", "gh:o/foo", "-t", "retail"]);
    let fix = argv_of(&r.expect(4)["error"]["fix_argv"]);
    let r = home.exec(&[&fix[1..], &["--json".to_owned()]].concat());
    r.expect(0);
    assert_eq!(tree_hash(&addons), tree, "adopted as it is");
    let record = common::state::record(&home, "retail");
    let foo = record.addons.values().find(|a| a.name == "Foo");
    assert_eq!(
        foo.map(|a| a.r#ref.to_string()).as_deref(),
        Some("gh:o/foo"),
        "{}",
        r.context()
    );
}

#[test]
fn an_addon_of_the_same_name_from_another_ref_is_replaced_only_as_its_rule_says() {
    let home = Home::new(&["wow"]);
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let zip = |version: &str| {
        let path = dl.join(format!("Bar-{version}.zip"));
        let toc = format!("## Interface: 120105\n## Version: {version}\n");
        fs::write(&path, zip_text(&[("Bar/Bar.toc", &toc)])).unwrap();
        path.display().to_string()
    };
    let (old, new) = (zip("2.1.0"), zip("2.2.0"));
    let addons = home.addons("_retail_");
    let bar = |home: &Home| {
        common::state::record(home, "retail")
            .addons
            .get("bar")
            .map(|a| (a.r#ref.to_string(), a.version.clone()))
    };
    home.run(&["install", &old, "-t", "retail"]).expect(0);
    let first = bar(&home);
    let tree = tree_hash(&addons);

    // A newer local archive of a local install: the same addon, updated.
    let r = home.run(&["install", &new, "-t", "retail"]);
    let envelope = r.expect(0);
    let item = &items(&envelope)[0];
    assert_eq!(
        (
            &item["status"],
            &item["from_version"],
            &item["to_version"],
            &item["folders"]["replaced"]
        ),
        (
            &Value::from("updated"),
            &Value::from("2.1.0"),
            &Value::from("2.2.0"),
            &serde_json::json!(["Bar"])
        ),
        "{}",
        r.context()
    );
    // The replaced Bar came from a local archive: its snapshot holds the only copy.
    assert_eq!(
        warning_codes(&envelope),
        ["snapshot_only_copy"],
        "{}",
        r.context()
    );
    assert_eq!(
        bar(&home),
        Some((format!("file:{new}"), "2.2.0".to_owned()))
    );
    home.run(&["undo"]).expect(0);
    assert_eq!(
        (bar(&home), tree_hash(&addons)),
        (first.clone(), tree.clone())
    );

    // Another (not local) ref of the same name: a takeover, only with --force.
    let takeover = [
        "install",
        "gh:demo/bar",
        "--file",
        &new,
        "-t",
        "retail",
        "--offline",
    ];
    let r = home.run(&takeover);
    let envelope = r.expect(4);
    let error = &envelope["error"];
    assert_eq!(error["code"], "ownership_conflict", "{}", r.context());
    assert_eq!(argv_of(&error["fix_argv"]).last().unwrap(), "--force");
    assert_eq!(
        argv_of(&error["alternatives"][0]["argv"]),
        ["omaddons", "remove", "Bar", "-t", "retail"]
    );
    assert_eq!(
        (bar(&home), tree_hash(&addons)),
        (first.clone(), tree.clone())
    );

    let forced: Vec<&str> = takeover.iter().copied().chain(["--force"]).collect();
    let r = home.run(&forced);
    let envelope = r.expect(0);
    let item = &items(&envelope)[0];
    assert_eq!(
        (
            &item["status"],
            &item["from_version"],
            &item["folders"]["replaced"]
        ),
        (
            &Value::from("updated"),
            &Value::from("2.1.0"),
            &serde_json::json!(["Bar"])
        ),
        "{}",
        r.context()
    );
    assert!(
        warning_codes(&envelope).contains(&"ownership_transferred"),
        "{}",
        r.context()
    );
    assert_eq!(bar(&home).map(|(r, _)| r).as_deref(), Some("gh:demo/bar"));

    // Undo restores the original record, ref and folder.
    home.run(&["undo"]).expect(0);
    assert_eq!((bar(&home), tree_hash(&addons)), (first, tree));
}

/// A new addon lands on a running modern client, then asks for a restart: no client was
/// ever observed loading a folder added while it ran on `/reload` (bmcx.5).
#[test]
fn a_new_addon_on_a_running_client_needs_a_restart() {
    let mut home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    home.retail_running();
    let r = home.run(&["install", "gh:o/foo", "-t", "retail"]);
    let envelope = r.expect(0);
    assert_eq!(
        envelope["data"]["reload_required"],
        "restart",
        "{}",
        r.context()
    );
    let warning = envelope["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "reload_required");
    assert!(warning.is_some(), "{}", r.context());
    let warning = warning.unwrap();
    assert_eq!(
        (&warning["fix"], &warning["fix_argv"]),
        (&Value::from("restart the game client"), &Value::Null)
    );
}

#[test]
fn human_output_and_the_lock_log() {
    let home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let args: Vec<String> = ["install", "gh:o/foo", "-t", "retail", "-v"]
        .iter()
        .map(|a| (*a).to_owned())
        .collect();
    let r = home.exec(&args);
    assert_eq!(r.code, 0, "{}", r.context());
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(
        lines[0],
        "retail: installed Foo v1.0.0 (2 folders)",
        "{}",
        r.context()
    );
    assert!(
        lines[1].starts_with("tx ") && lines[1].contains(" · undo: omaddons undo "),
        "{}",
        r.context()
    );
    assert!(r.stderr.contains("lock released"), "{}", r.context());
}

/// A name neither installed nor in the catalog is refused before any request, and the
/// fix is the search that finds its ref.
#[test]
fn an_unknown_name_is_refused_offline_with_search_as_the_fix() {
    let home = Home::new(&["wow"]);
    let r = home.run(&["install", "nosuchaddon", "-t", "retail"]);
    let envelope = r.expect(3);
    assert_eq!(envelope["error"]["code"], "not_found", "{}", r.context());
    assert_eq!(
        envelope["error"]["fix_argv"],
        serde_json::json!(["omaddons", "search", "nosuchaddon"])
    );
    let args: Vec<String> = ["install", "nosuchaddon", "-t", "retail"]
        .iter()
        .map(|a| (*a).to_owned())
        .collect();
    let r = home.exec(&args);
    assert_eq!(r.code, 3, "{}", r.context());
    assert!(
        r.stderr.contains("omaddons search nosuchaddon"),
        "{}",
        r.context()
    );
    assert_eq!(net_log(&home).len(), 0, "no request");
}

#[test]
fn a_catalog_addon_is_recorded_under_the_catalog_name() {
    let catalog = "schema_version = \"1.0\"\n\n[[addon]]\nname = \"FooSuite\"\naliases = [\"fs\"]\nref = \"gh:o/foo\"\n";
    for request in ["fs", "gh:o/foo", "https://github.com/o/foo"] {
        let home = Home::new(&["wow"]);
        let dir = home.env.config().join("omaddons/catalog.d");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("mine.toml"), catalog).unwrap();
        foo_release(&home.http, "v1.0.0", mainline(), "120105");
        let r = home.run(&["install", request, "-t", "retail"]);
        let envelope = r.expect(0);
        assert_eq!(
            (&items(&envelope)[0]["name"], &items(&envelope)[0]["ref"]),
            (&Value::from("FooSuite"), &Value::from("gh:o/foo")),
            "{}",
            r.context()
        );
    }
}

#[test]
fn verbose_adds_the_client_dir_and_asset_url() {
    let home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let r = home.run(&["install", "gh:o/foo", "-t", "retail", "--dry-run"]);
    let envelope = r.expect(0);
    assert!(
        envelope["data"].get("client_dir").is_none()
            && items(&envelope)[0].get("asset_url").is_none(),
        "token-frugal by default\n{}",
        r.context()
    );
    let r = home.run(&["install", "gh:o/foo", "-t", "retail", "-v"]);
    let envelope = r.expect(0);
    assert_eq!(
        envelope["data"]["client_dir"],
        home.client("_retail_").display().to_string(),
        "{}",
        r.context()
    );
    assert_eq!(
        items(&envelope)[0]["asset_url"],
        format!("{}/releases/download/v1.0.0/Foo.zip", support::FOO)
    );
}

/// A pasted release-asset link installs that asset or nothing: never another asset of
/// the release, even one that ranks first and loads.
#[test]
fn an_asset_link_installs_that_asset_or_nothing() {
    let home = Home::new(&["wow"]);
    let retail = toc("120105", &["## Title: Foo"]);
    let classic = toc("11509", &["## Title: Foo"]);
    let assets: [Asset<'_>; 3] = [
        (
            "Foo.zip",
            mainline(),
            vec![("Foo/Foo.toc", retail.as_str()), ("Foo/which.txt", "full")],
        ),
        (
            "Foo-nolib.zip",
            mainline(),
            vec![("Foo/Foo.toc", retail.as_str()), ("Foo/which.txt", "nolib")],
        ),
        (
            "Foo-classic.zip",
            &[("classic", 11_509)],
            vec![
                ("Foo/Foo.toc", classic.as_str()),
                ("Foo/which.txt", "classic"),
            ],
        ),
    ];
    gh_release(&home.http, support::FOO, "v1.0.0", &assets);
    let link = |file: &str| format!("{}/releases/download/v1.0.0/{file}", support::FOO);

    // Not in the release: not_found naming what is.
    let r = home.run(&["install", &link("Nope.zip"), "-t", "retail"]);
    let envelope = r.expect(3);
    assert_eq!(envelope["error"]["code"], "not_found", "{}", r.context());
    assert_eq!(
        envelope["error"]["details"]["assets"],
        serde_json::json!(["Foo.zip", "Foo-nolib.zip", "Foo-classic.zip"])
    );
    // Another flavor's build: refused as install refuses any build that does not load
    // here, with that asset the only one tried; never swapped for one that loads.
    let r = home.run(&["install", &link("Foo-classic.zip"), "-t", "retail"]);
    let envelope = r.expect(3);
    assert_eq!(
        envelope["error"]["code"],
        "no_compatible_release",
        "{}",
        r.context()
    );
    let tried: Vec<&str> = envelope["error"]["details"]["tried"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["asset"].as_str())
        .collect();
    assert_eq!(tried, ["Foo-classic.zip"]);
    assert!(!home.addons("_retail_").join("Foo").exists());
    // The lower-ranked asset that loads: exactly it.
    let r = home.run(&["install", &link("Foo-nolib.zip"), "-t", "retail"]);
    r.expect(0);
    assert_eq!(
        fs::read_to_string(home.addons("_retail_").join("Foo/which.txt")).unwrap(),
        "nolib",
        "{}",
        r.context()
    );
}

/// A target whose AddOns cannot be read fails every item with the reason; nothing is
/// reported unchanged.
#[test]
fn an_unreadable_addons_folder_fails_every_item() {
    let home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let bar = toc("120105", &["## Title: Bar"]);
    let assets: [Asset<'_>; 1] = [("Bar.zip", mainline(), vec![("Bar/Bar.toc", bar.as_str())])];
    gh_release(&home.http, support::BAR, "v1", &assets);
    let addons = home.addons("_retail_");
    fs::remove_dir_all(&addons).unwrap();
    fs::write(&addons, "not a folder").unwrap();

    let r = home.run(&["install", "gh:o/foo", "-t", "retail"]);
    let envelope = r.expect(1);
    assert_eq!(
        (&envelope["ok"], &envelope["error"]["code"]),
        (&Value::Bool(false), &Value::from("io")),
        "{}",
        r.context()
    );

    let r = home.run(&["install", "gh:o/foo", "gh:o/bar", "-t", "retail"]);
    let envelope = r.expect(1);
    let listed: Vec<(&str, &str)> = envelope["error"]["details"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["request"].as_str().unwrap(),
                i["error"]["code"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [("gh:o/foo", "io"), ("gh:o/bar", "io")],
        "{}",
        r.context()
    );
    assert_eq!(fs::read_to_string(&addons).unwrap(), "not a folder");
}

/// An AddOns that is a mount point of its own on the client's filesystem (a bind mount,
/// so its device number is the stage's) cannot take the swap's rename: the install is
/// refused while it stages, before anything reaches AddOns, and leaves no journal, no
/// stage, no in-flight lock and no history line. Without the mount the same install
/// succeeds.
#[test]
fn an_addons_folder_on_a_mount_of_its_own_is_refused_before_the_swap() {
    let home = Home::new(&["wow"]);
    let zip = support::foo_zip(home.env.root(), "1.0.0");
    let args = ["install", &zip, "-t", "retail", "--json"].map(str::to_owned);
    // Registered first, so the run under the mount has nothing to write but the install.
    home.run(&["targets", "default", "retail"]).expect(0);
    let addons = home.addons("_retail_");
    let left = [
        home.state().join("journal"),
        home.state().join("inflight"),
        home.client("_retail_").join("Interface/.omaddons/stage"),
    ];
    let lines = common::state::history(&home).len();

    let Some(r) = common::mounts::bound(&home, &addons, &args) else {
        common::checkpoint::skip(
            "an_addons_folder_on_a_mount_of_its_own_is_refused_before_the_swap",
            "no unprivileged bind mount here",
        );
        return;
    };
    let envelope = r.expect(1);
    assert_eq!(envelope["error"]["code"], "io", "{}", r.context());
    assert!(
        envelope["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Interface/AddOns are on different filesystems"),
        "{}",
        r.context()
    );
    assert_eq!(listing(&addons), "", "nothing reached AddOns");
    for dir in &left {
        assert_eq!(listing(dir), "", "{} is left as it was", dir.display());
    }
    assert_eq!(
        common::state::history(&home).len(),
        lines,
        "no history line"
    );

    // The control: the same install, AddOns on its filesystem's own mount.
    let envelope = home.exec(&args).expect(0);
    assert_eq!(items(&envelope)[0]["status"], "installed", "{envelope:#}");
    assert!(addons.join("Foo/Foo.toc").is_file());
}

#[test]
fn a_pinned_addon_stays_until_a_version_moves_it() {
    let mut home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let r = home.run(&["install", "gh:o/foo", "--version", "v1.0.0", "-t", "retail"]);
    let envelope = r.expect(0);
    assert_eq!(
        items(&envelope)[0]["status"],
        "installed",
        "{}",
        r.context()
    );
    assert_eq!(support::addon_record(&home, "foo")["pinned"], true);

    // A newer release: a plain install of the pinned addon changes nothing.
    let next = home.scenario("http-v2");
    foo_release(&next, "v2.0.0", mainline(), "120105");
    let tree = tree_hash(&home.client("_retail_"));
    let record = fs::read(support::record_file(&home)).unwrap();
    let requests = || {
        fs::read_to_string(home.state().join("net.log"))
            .unwrap_or_default()
            .lines()
            .count()
    };
    let before = requests();
    let r = home.run(&["install", "Foo", "-t", "retail"]);
    let envelope = r.expect(0);
    let item = &items(&envelope)[0];
    assert_eq!(
        (
            &envelope["data"]["tx"],
            &item["status"],
            &item["to_version"]
        ),
        (
            &Value::Null,
            &Value::from("unchanged"),
            &Value::from("v1.0.0")
        ),
        "{}",
        r.context()
    );
    let warning = envelope["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "addon_pinned");
    assert!(warning.is_some(), "no addon_pinned\n{}", r.context());
    let warning = warning.unwrap().clone();
    assert_eq!(
        warning["message"],
        "Foo is pinned at v1.0.0 on retail; nothing was installed. Pass --version to move it"
    );
    let fix = argv_of(&warning["fix_argv"]);
    assert_eq!(fix, ["omaddons", "unpin", "Foo", "-t", "retail"]);
    let mirrored = support::events(&r)
        .into_iter()
        .find(|e| e["event"] == "warning" && e["code"] == "addon_pinned");
    assert_eq!(
        mirrored.map(|e| e["fix_argv"].clone()),
        Some(warning["fix_argv"].clone()),
        "mirrored on stderr with its argv\n{}",
        r.context()
    );
    assert_eq!(tree_hash(&home.client("_retail_")), tree, "files untouched");
    assert_eq!(
        fs::read(support::record_file(&home)).unwrap(),
        record,
        "record untouched"
    );
    assert!(before > 0, "the first install was logged");
    assert_eq!(
        requests(),
        before,
        "a pinned addon's releases are not fetched"
    );
    let r = home.exec(&[fix[1..].to_vec(), vec!["--json".to_owned()]].concat());
    r.expect(0);

    // --version moves it, and it stays pinned.
    let r = home.run(&["install", "Foo", "--version", "v2.0.0", "-t", "retail"]);
    let envelope = r.expect(0);
    let item = &items(&envelope)[0];
    assert_eq!(
        (&item["status"], &item["from_version"], &item["to_version"]),
        (
            &Value::from("updated"),
            &Value::from("v1.0.0"),
            &Value::from("v2.0.0")
        ),
        "{}",
        r.context()
    );
    let record = support::addon_record(&home, "foo");
    assert_eq!(
        (&record["pinned"], &record["version"]),
        (&Value::Bool(true), &Value::from("v2.0.0"))
    );
    let core = fs::read_to_string(home.addons("_retail_").join("Foo/core.lua")).unwrap();
    assert_eq!(core, "v2.0.0");
}

/// `--version V --no-pin` installs V and leaves it unpinned, so `outdated` reports the
/// newer release; a pinned addon ends unpinned, with no file moved when V is the release
/// it holds, and an update to V unpins it too; without the flag `--version` still pins
/// (M2-D29). `--no-pin` with no release named is a usage error that changes nothing
/// (omad-8c50i.87).
#[test]
fn no_pin_installs_the_named_release_unpinned() {
    let home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    foo_release(&home.http, "v2.0.0", mainline(), "120105");
    let pinned = || support::addon_record(&home, "foo")["pinned"].clone();

    // No release named: refused, nothing written.
    let before = tree_hash(&home.client("_retail_"));
    let r = home.run(&["install", "gh:o/foo", "--no-pin", "-t", "retail"]);
    let envelope = r.expect(2);
    assert_eq!(envelope["error"]["code"], "usage", "{}", r.context());
    assert_eq!(
        envelope["error"]["message"],
        "--no-pin leaves the release --version names unpinned, and gh:o/foo names none: add --version, or drop --no-pin",
        "{}",
        r.context()
    );
    assert_eq!(
        argv_of(&envelope["error"]["fix_argv"]),
        ["omaddons", "help", "install"]
    );
    assert_eq!(
        tree_hash(&home.client("_retail_")),
        before,
        "nothing written"
    );

    // A new addon at the older release, unpinned: outdated offers the newer one.
    let r = home.run(&[
        "install",
        "gh:o/foo",
        "--version",
        "v1.0.0",
        "--no-pin",
        "-t",
        "retail",
    ]);
    let envelope = r.expect(0);
    let item = &items(&envelope)[0];
    assert_eq!(
        (&item["status"], &item["to_version"]),
        (&Value::from("installed"), &Value::from("v1.0.0")),
        "{}",
        r.context()
    );
    assert_eq!(pinned(), false, "{}", r.context());
    let r = home.run(&["outdated", "-t", "retail"]);
    let outdated = r.expect(0);
    let item = &outdated["data"]["targets"][0]["items"][0];
    assert_eq!(
        (
            &item["status"],
            &item["installed"]["version"],
            &item["latest"]["version"]
        ),
        (
            &Value::from("update_available"),
            &Value::from("v1.0.0"),
            &Value::from("v2.0.0")
        ),
        "{}",
        r.context()
    );

    // Without the flag, --version still pins.
    let r = home.run(&["install", "Foo", "--version", "v1.0.0", "-t", "retail"]);
    let envelope = r.expect(0);
    assert_eq!(items(&envelope)[0]["status"], "pinned", "{}", r.context());
    assert_eq!(pinned(), true);

    // The release it is pinned at, with --no-pin: a records-only unpin, no file moved.
    let tree = tree_hash(&home.addons("_retail_"));
    let r = home.run(&[
        "install",
        "Foo",
        "--version",
        "v1.0.0",
        "--no-pin",
        "-t",
        "retail",
    ]);
    let envelope = r.expect(0);
    assert_eq!(
        (&envelope["data"]["kind"], &items(&envelope)[0]["status"]),
        (&Value::from("pin"), &Value::from("unpinned")),
        "{}",
        r.context()
    );
    assert_eq!(pinned(), false);
    assert_eq!(tree_hash(&home.addons("_retail_")), tree, "byte-identical");

    // Pinned again, then moved to another release with --no-pin: updated and unpinned.
    home.run(&["install", "Foo", "--version", "v1.0.0", "-t", "retail"])
        .expect(0);
    assert_eq!(pinned(), true);
    let r = home.run(&[
        "install",
        "Foo",
        "--version",
        "v2.0.0",
        "--no-pin",
        "-t",
        "retail",
    ]);
    let envelope = r.expect(0);
    let item = &items(&envelope)[0];
    assert_eq!(
        (&item["status"], &item["from_version"], &item["to_version"]),
        (
            &Value::from("updated"),
            &Value::from("v1.0.0"),
            &Value::from("v2.0.0")
        ),
        "{}",
        r.context()
    );
    let record = support::addon_record(&home, "foo");
    assert_eq!(
        (&record["pinned"], &record["version"]),
        (&Value::Bool(false), &Value::from("v2.0.0"))
    );

    // A stored preview of --no-pin applies unpinned: the plan carries the flag.
    let r = home.run(&[
        "install",
        "Foo",
        "--version",
        "v1.0.0",
        "--no-pin",
        "-t",
        "retail",
        "--dry-run",
    ]);
    let preview = r.expect(0);
    assert_eq!(pinned(), false, "a preview changes nothing");
    let id = preview["data"]["plan_id"].as_str().unwrap().to_owned();
    let r = home.run(&["plans", "show", &id]);
    let shown = r.expect(0);
    assert!(
        argv_of(&shown["data"]["intent"]["display_argv"])
            .iter()
            .any(|a| a == "--no-pin"),
        "{}",
        r.context()
    );
    let r = home.run(&["apply", &id]);
    let applied = r.expect(0);
    assert_eq!(
        applied["data"]["result"]["items"][0]["to_version"],
        "v1.0.0",
        "{}",
        r.context()
    );
    let record = support::addon_record(&home, "foo");
    assert_eq!(
        (&record["pinned"], &record["version"]),
        (&Value::Bool(false), &Value::from("v1.0.0"))
    );
}

#[test]
fn the_recorded_channel_survives_an_update() {
    let home = Home::new(&["wow"]);
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let (v1, v2) = (support::foo_zip(&dl, "1.0"), support::foo_zip(&dl, "2.0"));
    let install = |zip: &str, extra: &[&str]| {
        let mut args = vec![
            "install",
            "gh:o/foo",
            "--file",
            zip,
            "-t",
            "retail",
            "--offline",
        ];
        args.extend_from_slice(extra);
        home.run(&args)
    };
    let r = install(&v1, &["--channel", "beta"]);
    assert_eq!(items(&r.expect(0))[0]["channel"], "beta", "{}", r.context());
    let r = install(&v2, &[]);
    let envelope = r.expect(0);
    assert_eq!(
        (
            &items(&envelope)[0]["status"],
            &items(&envelope)[0]["channel"]
        ),
        (&Value::from("updated"), &Value::from("beta")),
        "{}",
        r.context()
    );
    let record = support::addon_record(&home, "foo");
    assert_eq!(
        (&record["channel"], &record["pinned"], &record["version"]),
        (
            &Value::from("beta"),
            &Value::Bool(false),
            &Value::from("2.0")
        )
    );
}

#[test]
fn installing_a_dependency_by_name_makes_it_explicit() {
    let home = Home::new(&["wow"]);
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let (v1, v2) = (support::foo_zip(&dl, "1.0"), support::foo_zip(&dl, "2.0"));
    let install = |zip: &str| {
        home.exec(
            &[
                "install",
                "gh:o/foo",
                "--file",
                zip,
                "-t",
                "retail",
                "--offline",
                "--json",
                "-v",
            ]
            .map(String::from),
        )
    };
    install(&v1).expect(0);
    // Foo became a dependency of Bar (as the resolver will record it).
    let file = support::record_file(&home);
    let demote = || {
        let mut record: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        record["addons"]["foo"]["reason"] = "dependency".into();
        record["addons"]["foo"]["required_by"] = serde_json::json!(["Bar"]);
        fs::write(&file, record.to_string()).unwrap();
    };
    demote();

    // The same release: a records-only install that promotes it.
    let tree = tree_hash(&home.addons("_retail_"));
    let r = install(&v1);
    let envelope = r.expect(0);
    let item = &items(&envelope)[0];
    assert_eq!(
        (
            &envelope["data"]["kind"],
            &item["status"],
            &item["fields"],
            &item["folders"]["recorded"]
        ),
        (
            &Value::from("install"),
            &Value::from("edited"),
            &serde_json::json!(["reason"]),
            &serde_json::json!(["Foo"])
        ),
        "{}",
        r.context()
    );
    assert!(envelope["data"]["tx"].is_string(), "{}", r.context());
    let record = support::addon_record(&home, "foo");
    assert_eq!(
        (
            &record["reason"],
            &record["required_by"],
            &record["version"]
        ),
        (
            &Value::from("explicit"),
            &serde_json::json!(["Bar"]),
            &Value::from("1.0")
        )
    );
    assert_eq!(tree_hash(&home.addons("_retail_")), tree, "no folder moved");
    let again = install(&v1).expect(0);
    assert_eq!(
        (&again["data"]["tx"], &items(&again)[0]["status"]),
        (&Value::Null, &Value::from("unchanged")),
        "a repeat changes nothing"
    );

    // A newer release: installed, promoted, still required by Bar.
    demote();
    let r = install(&v2);
    assert_eq!(
        items(&r.expect(0))[0]["status"],
        "updated",
        "{}",
        r.context()
    );
    let record = support::addon_record(&home, "foo");
    assert_eq!(
        (&record["reason"], &record["required_by"]),
        (&Value::from("explicit"), &serde_json::json!(["Bar"]))
    );
}

/// `install gh:o/foo --file <zip> -t retail --offline` plus `extra`, under `--json`.
fn file_install(home: &Home, zip: &str, extra: &[&str]) -> Run {
    let mut args = vec![
        "install",
        "gh:o/foo",
        "--file",
        zip,
        "-t",
        "retail",
        "--offline",
    ];
    args.extend_from_slice(extra);
    home.run(&args)
}

#[test]
fn installing_the_installed_release_with_a_version_pins_it_as_a_pin_transaction() {
    let home = Home::new(&["wow"]);
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let v1 = support::foo_zip(&dl, "1.0");
    file_install(&home, &v1, &[]).expect(0);
    let tree = tree_hash(&home.addons("_retail_"));

    let r = file_install(&home, &v1, &["--version", "1.0"]);
    let envelope = r.expect(0);
    let item = &items(&envelope)[0];
    assert_eq!(
        (
            &envelope["data"]["kind"],
            &item["status"],
            &item["from_version"],
            &item["to_version"],
            &item["folders"]["recorded"]
        ),
        (
            &Value::from("pin"),
            &Value::from("pinned"),
            &Value::from("1.0"),
            &Value::from("1.0"),
            &serde_json::json!(["Foo"])
        ),
        "{}",
        r.context()
    );
    assert!(item.get("fields").is_none(), "{}", r.context());
    let tx = envelope["data"]["tx"].as_str().unwrap().to_owned();
    assert_eq!(
        argv_of(&envelope["commands"][0]["argv"]),
        ["omaddons", "undo", tx.as_str()]
    );
    assert_eq!(support::addon_record(&home, "foo")["pinned"], true);
    assert_eq!(tree_hash(&home.addons("_retail_")), tree, "byte-identical");
    let r = home.run(&["history", "-v"]);
    let entry = &r.expect(0)["data"]["entries"][0];
    assert_eq!(
        (&entry["kind"], &entry["ops"]),
        (
            &Value::from("pin"),
            &serde_json::json!([{"op": "record", "folder": "Foo", "addon": "Foo"}])
        ),
        "{}",
        r.context()
    );
    // Pinned already: nothing to do.
    let again = file_install(&home, &v1, &["--version", "1.0"]).expect(0);
    assert_eq!(
        (&again["data"]["tx"], &items(&again)[0]["status"]),
        (&Value::Null, &Value::from("unchanged"))
    );

    // Undo unpins it, folders untouched.
    let r = home.run(&["undo", &tx]);
    r.expect(0);
    assert_eq!(support::addon_record(&home, "foo")["pinned"], false);
    assert_eq!(tree_hash(&home.addons("_retail_")), tree);
}

#[test]
fn a_channel_switch_whose_release_is_installed_records_the_channel() {
    let home = Home::new(&["wow"]);
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let v1 = support::foo_zip(&dl, "1.0");
    file_install(&home, &v1, &[]).expect(0);

    let r = file_install(&home, &v1, &["--channel", "beta"]);
    let envelope = r.expect(0);
    let item = &items(&envelope)[0];
    assert_eq!(
        (
            &envelope["data"]["kind"],
            &item["status"],
            &item["fields"],
            &item["channel"]
        ),
        (
            &Value::from("install"),
            &Value::from("edited"),
            &serde_json::json!(["channel"]),
            &Value::from("beta")
        ),
        "{}",
        r.context()
    );
    assert_eq!(support::addon_record(&home, "foo")["channel"], "beta");
    let again = file_install(&home, &v1, &["--channel", "beta"]).expect(0);
    assert_eq!(
        (&again["data"]["tx"], &items(&again)[0]["status"]),
        (&Value::Null, &Value::from("unchanged")),
        "an immediate repeat creates no transaction"
    );
}

/// The `progress` events of a run, as `(phase, message, current, total)`.
fn progress(r: &Run) -> Vec<(String, String, u64, u64)> {
    support::events(r)
        .into_iter()
        .filter(|e| e["event"] == "progress")
        .map(|e| {
            (
                e["phase"].as_str().unwrap_or_default().to_owned(),
                e["message"].as_str().unwrap_or_default().to_owned(),
                e["current"].as_u64().unwrap_or_default(),
                e["total"].as_u64().unwrap_or_default(),
            )
        })
        .collect()
}

#[test]
fn a_long_install_reports_progress_only_when_asked() {
    let home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", mainline(), "120105");
    let bar = toc("120105", &["## Title: Bar"]);
    let assets: [Asset<'_>; 1] = [("Bar.zip", mainline(), vec![("Bar/Bar.toc", bar.as_str())])];
    gh_release(&home.http, support::BAR, "v1", &assets);

    let r = home.run(&[
        "install",
        "gh:o/foo",
        "gh:o/bar",
        "-t",
        "retail",
        "--progress",
        "json",
    ]);
    let envelope = r.expect(0);
    assert_eq!(envelope["data"]["kind"], "install", "{}", r.context());
    assert!(
        r.stderr
            .lines()
            .all(|l| serde_json::from_str::<Value>(l).is_ok_and(|e| e["event"].is_string())),
        "stderr is NDJSON events only\n{}",
        r.context()
    );
    let events = progress(&r);
    let phases: std::collections::BTreeSet<&str> =
        events.iter().map(|(p, ..)| p.as_str()).collect();
    assert_eq!(
        phases,
        ["commit", "download", "fetch", "stage", "verify"].into(),
        "{}",
        r.context()
    );
    for phase in &phases {
        let of: Vec<&(String, String, u64, u64)> =
            events.iter().filter(|(p, ..)| p == phase).collect();
        let total = of[0].3;
        let mut items = std::collections::BTreeSet::new();
        for (n, (_, item, current, t)) in of.iter().enumerate() {
            assert_eq!(
                (*current, *t),
                (n as u64 + 1, total),
                "{phase}: monotonic, fixed total"
            );
            assert!(*current <= total, "{phase}");
            assert!(items.insert(item.clone()), "{phase}: {item} twice");
        }
    }
    // Reported as each ref answers: completion order, so compared as a set.
    let fetched: std::collections::BTreeSet<&str> = events
        .iter()
        .filter(|(p, ..)| p == "fetch")
        .map(|(_, item, ..)| item.as_str())
        .collect();
    assert_eq!(fetched, ["gh:o/bar", "gh:o/foo"].into());

    // Not asked for: --json alone, or --quiet even with --progress json.
    let next = home.run(&["remove", "Foo", "Bar", "-t", "retail"]);
    next.expect(0);
    for extra in [&[][..], &["--quiet", "--progress", "json"][..]] {
        let mut args = vec!["install", "gh:o/foo", "-t", "retail"];
        args.extend_from_slice(extra);
        let r = home.run(&args);
        r.expect(0);
        assert!(progress(&r).is_empty(), "{extra:?}\n{}", r.context());
        home.run(&["remove", "Foo", "-t", "retail"]).expect(0);
    }
    // Human output with a stderr that is not a terminal (every test run): no progress.
    let argv: Vec<String> = ["install", "gh:o/bar", "-t", "retail"]
        .map(str::to_owned)
        .to_vec();
    let r = home.exec(&argv);
    assert_eq!(r.code, 0, "{}", r.context());
    assert!(
        progress(&r).is_empty() && !r.stderr.contains('\r'),
        "{}",
        r.context()
    );
}

/// Retail with gh:o/foo v1 installed; returns the Foo folder.
fn installed_foo() -> (Home, std::path::PathBuf) {
    let home = Home::new(&["wow"]);
    foo_release(&home.http, "v1", mainline(), "120105");
    home.run(&["install", "gh:o/foo", "-t", "retail"]).expect(0);
    let folder = home.addons("_retail_").join("Foo");
    (home, folder)
}

#[test]
fn reinstall_repairs_from_the_blob_cache_with_no_request_and_undo_brings_the_edit_back() {
    let (home, foo) = installed_foo();
    let fresh = tree_hash(&foo);
    let before = support::addon_record(&home, "foo");
    fs::write(foo.join("core.lua"), "-- edited by hand").unwrap();
    let requests = net_log(&home).len();

    let r = home.run(&["install", "gh:o/foo", "-t", "retail", "--reinstall"]);
    let envelope = r.expect(0);
    let item = &items(&envelope)[0];
    assert_eq!(
        (
            &item["status"],
            &item["from_version"],
            &item["to_version"],
            &envelope["data"]["kind"]
        ),
        (
            &Value::from("updated"),
            &Value::from("v1"),
            &Value::from("v1"),
            &Value::from("update")
        ),
        "{}",
        r.context()
    );
    assert_eq!(
        item["folders"]["replaced"],
        serde_json::json!(["Foo", "FooOptions"])
    );
    assert_eq!(net_log(&home).len(), requests, "no request");
    assert_eq!(tree_hash(&foo), fresh, "repaired");
    let after = support::addon_record(&home, "foo");
    assert_eq!(
        (&after["release_id"], &after["blob_sha256"]),
        (&before["release_id"], &before["blob_sha256"])
    );
    assert_ne!(after["tx_id"], before["tx_id"], "restamped");

    home.run(&["undo"]).expect(0);
    assert_eq!(
        fs::read_to_string(foo.join("core.lua")).unwrap(),
        "-- edited by hand",
        "undo brings the edit back"
    );

    // Said as a reinstall from the local cache.
    let human = home.exec(&argv_of(&serde_json::json!([
        "install",
        "gh:o/foo",
        "-t",
        "retail",
        "--reinstall"
    ])));
    assert_eq!(human.code, 0, "{}", human.context());
    assert!(
        human
            .stdout
            .contains("retail: reinstalled Foo v1 from the local cache"),
        "{}",
        human.context()
    );
}

#[test]
fn reinstall_keeps_the_pin_and_the_recorded_release() {
    let (home, foo) = installed_foo();
    home.run(&["pin", "Foo"]).expect(0);
    // A newer release exists; the folder is gone.
    foo_release(&home.http, "v2", mainline(), "120105");
    fs::remove_dir_all(&foo).unwrap();
    let requests = net_log(&home).len();
    let r = home.run(&["install", "gh:o/foo", "-t", "retail", "--reinstall"]);
    let envelope = r.expect(0);
    assert_eq!(items(&envelope)[0]["to_version"], "v1", "{}", r.context());
    assert!(foo.join("Foo.toc").is_file(), "the folder is back");
    let record = support::addon_record(&home, "foo");
    assert_eq!(
        (&record["version"], &record["pinned"]),
        (&Value::from("v1"), &Value::Bool(true))
    );
    assert_eq!(net_log(&home).len(), requests, "from the cache");
}

#[test]
fn without_its_blob_a_reinstall_fetches_the_recorded_release() {
    let (home, foo) = installed_foo();
    let record = support::addon_record(&home, "foo");
    let blob = home
        .env
        .cache()
        .join("omaddons/blobs")
        .join(record["blob_sha256"].as_str().unwrap());
    fs::remove_file(&blob).unwrap();
    foo_release(&home.http, "v2", mainline(), "120105");
    fs::write(foo.join("core.lua"), "-- edited").unwrap();

    // Offline: nothing to install it from.
    let r = home.run(&[
        "install",
        "gh:o/foo",
        "-t",
        "retail",
        "--reinstall",
        "--offline",
    ]);
    let envelope = r.expect(1);
    assert_eq!(envelope["error"]["code"], "offline", "{}", r.context());
    assert!(
        envelope["error"]["message"]
            .as_str()
            .unwrap()
            .contains("not in the blob cache"),
        "{}",
        r.context()
    );
    assert_eq!(
        argv_of(&envelope["error"]["fix_argv"]),
        [
            "omaddons",
            "install",
            "gh:o/foo",
            "-t",
            "retail",
            "--reinstall"
        ]
    );

    let assets = net_log(&home).count_purpose("asset");
    let r = home.run(&["install", "gh:o/foo", "-t", "retail", "--reinstall"]);
    let envelope = r.expect(0);
    assert_eq!(items(&envelope)[0]["to_version"], "v1", "{}", r.context());
    assert_eq!(
        net_log(&home).count_purpose("asset"),
        assets + 1,
        "downloaded again"
    );
    assert!(blob.is_file(), "and cached again");
    assert_eq!(fs::read_to_string(foo.join("core.lua")).unwrap(), "v1");

    // Offline with the blob back: no request.
    let requests = net_log(&home).len();
    home.run(&[
        "install",
        "gh:o/foo",
        "-t",
        "retail",
        "--reinstall",
        "--offline",
    ])
    .expect(0);
    assert_eq!(net_log(&home).len(), requests);
}

#[test]
fn reinstall_needs_an_installed_addon_and_a_version_pins_it() {
    let (home, _) = installed_foo();
    let r = home.run(&["install", "gh:o/bar", "-t", "retail", "--reinstall"]);
    let envelope = r.expect(3);
    assert_eq!(envelope["error"]["code"], "not_managed", "{}", r.context());
    assert_eq!(
        argv_of(&envelope["error"]["fix_argv"]),
        ["omaddons", "install", "gh:o/bar", "-t", "retail"]
    );

    foo_release(&home.http, "v2", mainline(), "120105");
    let r = home.run(&[
        "install",
        "gh:o/foo",
        "-t",
        "retail",
        "--reinstall",
        "--version",
        "v2",
    ]);
    let envelope = r.expect(0);
    assert_eq!(items(&envelope)[0]["to_version"], "v2", "{}", r.context());
    let record = support::addon_record(&home, "foo");
    assert_eq!(
        (&record["version"], &record["pinned"]),
        (&Value::from("v2"), &Value::Bool(true))
    );
}

/// Without `-t`, a reinstall goes to the client the addon is installed on: one it is
/// not installed on is no candidate, and an addon installed on none is `not_managed`
/// with the install as its fix.
#[test]
fn a_reinstall_without_t_finds_the_client_it_is_installed_on() {
    let home = Home::new(&["wow", "wow_classic"]);
    foo_release(
        &home.http,
        "v1.0.0",
        &[("mainline", 120_105), ("mists", 50_504)],
        "120105, 50504",
    );
    home.run(&["install", "gh:o/foo", "-t", "retail"]).expect(0);
    let r = home.run(&["install", "gh:o/foo", "--reinstall"]);
    let envelope = r.expect(0);
    assert_eq!(
        envelope["data"]["target"]["id"],
        "retail",
        "{}",
        r.context()
    );
    assert!(!home.addons("_classic_").join("Foo").exists());

    let r = home.run(&["install", "gh:o/bar", "--reinstall"]);
    let envelope = r.expect(3);
    assert_eq!(envelope["error"]["code"], "not_managed", "{}", r.context());
    assert_eq!(
        argv_of(&envelope["error"]["fix_argv"]),
        ["omaddons", "install", "gh:o/bar"]
    );
}

#[test]
fn a_reinstalled_dependency_stays_a_dependency() {
    let (home, foo) = installed_foo();
    let path = support::record_file(&home);
    let mut record: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    record["addons"]["foo"]["reason"] = Value::from("dependency");
    fs::write(&path, serde_json::to_vec_pretty(&record).unwrap()).unwrap();
    fs::write(foo.join("core.lua"), "-- edited").unwrap();
    home.run(&["install", "gh:o/foo", "-t", "retail", "--reinstall"])
        .expect(0);
    assert_eq!(support::addon_record(&home, "foo")["reason"], "dependency");
}

/// A download that fails while its body streams in is the network's failure, never an
/// io error on the cache's temp file: past the configured cap (no `Content-Length` to
/// refuse it early) it is `archive_too_large`, and a `net.log` line that cannot be
/// written is that file's own `io` error.
#[test]
fn a_download_that_fails_midway_names_the_real_cause() {
    let mut home = Home::new(&["wow"]);
    let scenario = home.scenario("big");
    let url = "https://cdn.wowinterface.com/downloads/big.zip";
    common::http::fixture_bytes(&scenario, "big", url, 200, &[], Some(&[0u8; 5_000]));
    let config = home.env.config().join("omaddons/config.toml");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&config, "[limits]\ndownload_max_bytes = 1000\n").unwrap();
    let r = home.run(&[
        "install",
        &format!("url:{url}"),
        "-t",
        "retail",
        "--dry-run",
    ]);
    let envelope = r.expect(4);
    let error = &envelope["error"];
    assert_eq!(error["code"], "archive_too_large", "{}", r.context());
    assert_eq!(
        (&error["details"]["limit"], &error["details"]["config_key"]),
        (
            &Value::from(1000),
            &Value::from("limits.download_max_bytes")
        )
    );
    assert!(!error.to_string().contains("omaddons/tmp"), "{error}");

    fs::remove_file(&config).unwrap();
    let net_log = home.state().join("net.log");
    let _ = fs::remove_file(&net_log);
    fs::create_dir_all(&net_log).unwrap();
    let r = home.run(&[
        "install",
        &format!("url:{url}"),
        "-t",
        "retail",
        "--dry-run",
    ]);
    let envelope = r.expect(1);
    let error = &envelope["error"];
    assert_eq!(error["code"], "io", "{}", r.context());
    let message = error["message"].as_str().unwrap();
    assert!(
        message.starts_with(&format!("{}: ", net_log.display())),
        "{}",
        r.context()
    );
    assert!(!error.to_string().contains("omaddons/tmp"), "{error}");
}

#[test]
fn the_reinstall_verb_is_install_with_reinstall() {
    let (home, foo) = installed_foo();
    fs::write(foo.join("core.lua"), "-- edited").unwrap();
    let r = home.run(&["reinstall", "gh:o/foo", "-t", "retail"]);
    let envelope = r.expect(2);
    let fix = argv_of(&envelope["error"]["fix_argv"]);
    assert_eq!(
        fix,
        [
            "omaddons",
            "install",
            "gh:o/foo",
            "-t",
            "retail",
            "--reinstall"
        ],
        "{}",
        r.context()
    );
    let args: Vec<&str> = fix[1..].iter().map(String::as_str).collect();
    home.run(&args).expect(0);
    assert_eq!(fs::read_to_string(foo.join("core.lua")).unwrap(), "v1");
}

#[test]
fn a_release_that_loads_only_as_declared_is_reinstalled_from_its_source_metadata() {
    // Its publisher declares retail, and it ships a folder only Classic Era loads: the
    // cached archive alone (no rank) is refused, so the exact release is asked for, and
    // its archive still comes from the cache.
    let home = Home::new(&["wow"]);
    let foo = toc("120105", &["## Version: 1"]);
    let era = toc("11507", &[]);
    let assets: [Asset<'_>; 1] = [(
        "Foo.zip",
        mainline(),
        vec![
            ("Foo/Foo.toc", foo.as_str()),
            ("FooEra/FooEra.toc", era.as_str()),
        ],
    )];
    gh_release(&home.http, support::FOO, "v1", &assets);
    home.run(&["install", "gh:o/foo", "-t", "retail"]).expect(0);
    let addons = home.addons("_retail_");
    fs::write(addons.join("Foo/Foo.toc"), "-- edited").unwrap();
    let downloads = net_log(&home).count_purpose("asset");
    let requests = net_log(&home).len();

    let r = home.run(&["install", "gh:o/foo", "-t", "retail", "--reinstall"]);
    let envelope = r.expect(0);
    assert_eq!(items(&envelope)[0]["status"], "updated", "{}", r.context());
    assert_eq!(fs::read_to_string(addons.join("Foo/Foo.toc")).unwrap(), foo);
    assert_eq!(
        net_log(&home).count_purpose("asset"),
        downloads,
        "the archive came from the cache"
    );
    assert!(
        net_log(&home).len() > requests,
        "the release was asked for: the cached archive alone was refused"
    );
}

/// Turtle WoW's client stamps its exe 1.18.1 (build 7272) over the 1.12 client: it is
/// `vanilla-legacy` at interface 11200, so a 1.12 addon installs, with no `out_of_date`,
/// and a Classic Era build of it is refused.
#[test]
fn a_1_12_addon_installs_on_a_client_stamped_1_18_1() {
    let mut home = Home::new(&[]);
    let root = CustomRoot::at(home.env.home().join("Games/turtle")).version(1, 18, 1, 7272);
    let client = home.with_custom(root);
    let targets = home.run(&["targets"]).expect(0);
    let target = &targets["data"]["targets"][0];
    assert_eq!(
        (&target["id"], &target["family"], &target["interface"]),
        (
            &Value::from("vanilla"),
            &Value::from("vanilla-legacy"),
            &Value::from(11_200)
        ),
        "{targets}"
    );

    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let archive = |name: &str, entries: &[(&str, &str)]| {
        let path = dl.join(name);
        fs::write(&path, zip_text(entries)).unwrap();
        path.display().to_string()
    };
    let legacy = archive("Legacy.zip", &[("Legacy/Legacy.toc", &toc("11200", &[]))]);
    let r = home.run(&["install", "gh:o/legacy", "--file", &legacy, "-t", "vanilla"]);
    let envelope = r.expect(0);
    assert_eq!(
        items(&envelope)[0]["status"],
        "installed",
        "{}",
        r.context()
    );
    assert!(
        !warning_codes(&envelope).contains(&"out_of_date"),
        "{}",
        r.context()
    );
    assert!(client.join("Interface/AddOns/Legacy").is_dir());

    let era = archive("Era.zip", &[("Era/Era.toc", &toc("11509", &[]))]);
    let r = home.run(&["install", "gh:o/era", "--file", &era, "-t", "vanilla"]);
    assert_eq!(
        r.expect(4)["error"]["code"],
        "wrong_flavor",
        "{}",
        r.context()
    );

    // A config rule can pin another interface, and is tried first.
    let config = home.env.config().join("omaddons/config.toml");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    let rule = "[[rules.version_families]]\ninstall_kind = \"custom\"\n\
                major = { min = 1, max = 1 }\nminor = { min = 18, max = 18 }\n\
                family = \"vanilla-legacy\"\ninterface = 11201\n";
    fs::write(&config, rule).unwrap();
    let targets = home.run(&["targets"]).expect(0);
    assert_eq!(
        targets["data"]["targets"][0]["interface"], 11_201,
        "{targets}"
    );
}

/// `--force` over a folder no addon manager installed: what it replaces lives on only
/// in the transaction's snapshot, which a dry run and the commit both say, in JSON and
/// to a human; undo brings it back.
#[test]
fn forcing_over_an_unmanaged_folder_says_the_snapshot_holds_its_only_copy() {
    let scene = || {
        let home = Home::new(&["wow"]);
        let hand = home.addons("_retail_").join("Hand");
        fs::create_dir_all(&hand).unwrap();
        fs::write(hand.join("Hand.toc"), toc("120105", &[])).unwrap();
        fs::write(hand.join("Hand.lua"), "-- mine\n").unwrap();
        let dl = home.env.root().join("dl");
        fs::create_dir_all(&dl).unwrap();
        let zip = dl.join("Hand.zip");
        let text = toc("120105", &["## Version: 2"]);
        fs::write(&zip, zip_text(&[("Hand/Hand.toc", text.as_str())])).unwrap();
        let args: Vec<String> = [
            "install",
            "gh:o/hand",
            "--file",
            &zip.display().to_string(),
            "-t",
            "retail",
            "--force",
        ]
        .iter()
        .map(|a| (*a).to_owned())
        .collect();
        (home, args)
    };
    let with = |args: &[String], extra: &[&str]| -> Vec<String> {
        args.iter()
            .cloned()
            .chain(extra.iter().map(|a| (*a).to_owned()))
            .collect()
    };
    let only = |envelope: &Value| -> Value {
        envelope["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["code"] == "snapshot_only_copy")
            .cloned()
            .unwrap_or(Value::Null)
    };

    let (home, args) = scene();
    let r = home.exec(&with(&args, &["--dry-run", "--json"]));
    let planned = only(&r.expect(0));
    assert_eq!(planned["fix_argv"], Value::Null, "{}", r.context());
    assert!(
        planned["fix"]
            .as_str()
            .is_some_and(|f| f.starts_with("nothing is moved under --dry-run")),
        "{}",
        r.context()
    );
    let human = home.exec(&with(&args, &["--dry-run"]));
    assert_eq!(human.code, 0, "{}", human.context());
    assert!(
        human.stderr.contains("will hold the only copy of Hand"),
        "{}",
        human.context()
    );

    let r = home.exec(&with(&args, &["--json"]));
    let envelope = r.expect(0);
    let tx = envelope["data"]["tx"].as_str().unwrap().to_owned();
    let warned = only(&envelope);
    assert!(
        warned["message"]
            .as_str()
            .is_some_and(|m| m.contains(&format!("{tx}'s snapshot holds the only copy of Hand:"))),
        "{}",
        r.context()
    );
    assert_eq!(
        warned["fix_argv"],
        serde_json::json!(["omaddons", "undo", tx])
    );
    home.run(&["undo", &tx]).expect(0);
    let lua = home.addons("_retail_").join("Hand/Hand.lua");
    assert_eq!(fs::read_to_string(lua).unwrap(), "-- mine\n");

    let (home, args) = scene();
    let human = home.exec(&args);
    assert_eq!(human.code, 0, "{}", human.context());
    assert!(
        human
            .stderr
            .contains("snapshot holds the only copy of Hand"),
        "{}",
        human.context()
    );
}

/// HTTP and the git binary never share a host: a `git:` ref to one of HTTP's hosts is
/// refused without running git, and an HTTP redirect to a configured git host is refused
/// on its hop.
#[test]
fn git_and_http_reach_disjoint_hosts() {
    // A stand-in git first on PATH records any run.
    let home = Home::new(&["wow"]);
    let bin = home.env.root().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let ran = home.env.root().join("git-ran");
    let git = bin.join("git");
    common::exec::write_executable(
        &git,
        &format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\n[ \"$1\" = --version ] && echo 'git version 2.51.0'\nexit 128\n",
            ran.display()
        ),
    );
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    for r in [
        "git:https://api.tukui.org/v1/x",
        "git:https://cdn.wowinterface.com/x",
        "git:https://codeload.github.com/x",
    ] {
        let argv: Vec<String> = ["install", r, "-t", "retail", "--dry-run", "--json"]
            .iter()
            .map(|a| (*a).to_owned())
            .collect();
        let run = home.exec_with(&argv, &[("PATH", path.as_str())]);
        let envelope = run.expect(4);
        assert_eq!(
            envelope["error"]["code"],
            "host_blocked",
            "{}",
            run.context()
        );
        assert!(
            envelope["error"]["message"]
                .as_str()
                .unwrap()
                .contains("never with the git binary"),
            "{}",
            run.context()
        );
        // Its fix never adds that host to git_hosts (D13).
        assert!(envelope["error"]["fix_argv"].is_null(), "{}", run.context());
    }
    assert!(!ran.exists(), "git ran: {:?}", fs::read_to_string(&ran));
    assert!(net_log(&home).is_empty(), "refusals are not logged");
    // Nor can it be listed: config refuses it, and config.toml is unchanged.
    let config = home.env.config().join("omaddons/config.toml");
    let before = fs::read(&config).ok();
    let set = home.run(&["config", "set", "git_hosts", "[\"api.mmoui.com\"]"]);
    let err = set.expect(2);
    assert_eq!(err["error"]["code"], "usage", "{err}");
    assert!(
        err["error"]["message"]
            .as_str()
            .unwrap()
            .contains("\"api.mmoui.com\""),
        "{err}"
    );
    assert_eq!(fs::read(&config).ok(), before);

    // git_hosts lists codeberg.org; a WoWInterface download redirects there.
    let home = Home::new(&["wow"]);
    home.run(&["config", "set", "git_hosts", "[\"codeberg.org\"]"])
        .expect(0);
    common::http::fixture(
        &home.http,
        "wowi-to-codeberg",
        "https://cdn.wowinterface.com/downloads/x.zip",
        302,
        &[("location", "https://codeberg.org/x.zip")],
        None,
    );
    common::http::fixture(
        &home.http,
        "codeberg-zip",
        "https://codeberg.org/x.zip",
        200,
        &[],
        Some("never"),
    );
    let r = home.run(&[
        "install",
        "url:https://cdn.wowinterface.com/downloads/x.zip",
        "-t",
        "retail",
        "--dry-run",
    ]);
    let envelope = r.expect(4);
    let message = envelope["error"]["message"].as_str().unwrap_or_default();
    assert_eq!(envelope["error"]["code"], "host_blocked", "{}", r.context());
    assert!(message.contains("redirect hop 1"), "{}", r.context());
    let log = net_log(&home);
    assert!(
        log.entries.iter().all(|e| e.host != "codeberg.org"),
        "{}",
        log.context()
    );
}

/// Reinstalling a local directory byte for byte replaces nothing that is lost.
#[test]
fn a_byte_identical_reinstall_of_a_directory_is_no_only_copy() {
    let home = Home::new(&["wow"]);
    let src = home.env.root().join("src");
    addon_folder(
        &src,
        "Dir",
        &[("Dir.toc", &toc("120105", &[]))],
        &[("a.lua", b"--\n")],
    );
    let dir = src.join("Dir").display().to_string();
    home.run(&["install", "gh:o/dir", "--file", &dir, "-t", "retail"])
        .expect(0);
    let r = home.run(&[
        "install",
        "gh:o/dir",
        "--file",
        &dir,
        "-t",
        "retail",
        "--reinstall",
    ]);
    let envelope = r.expect(0);
    assert_eq!(
        items(&envelope)[0]["folders"]["replaced"],
        serde_json::json!(["Dir"]),
        "{}",
        r.context()
    );
    assert!(
        !warning_codes(&envelope).contains(&"snapshot_only_copy"),
        "{}",
        r.context()
    );
}

/// An http ref is refused, and its fix is never an https URL that is then blocked: for
/// a host omaddons does not download from, the fix is to download the file; a fetchable
/// https form is suggested, aimed at the running command.
#[test]
fn an_http_ref_never_suggests_a_url_that_is_then_blocked() {
    let home = Home::new(&["wow"]);
    let error = |args: &[&str]| -> serde_json::Value {
        let r = home.run(args);
        r.expect(2)["error"].clone()
    };
    for args in [
        &["install", "http://example.com/a.zip", "-t", "retail"][..],
        &["install", "url:http://example.com/a.zip", "-t", "retail"][..],
        &["info", "http://example.com/a.zip"][..],
    ] {
        let e = error(args);
        assert_eq!(
            (&e["code"], &e["fix_argv"], &e["details"]["host"]),
            (
                &serde_json::json!("ref_invalid"),
                &serde_json::Value::Null,
                &serde_json::json!("example.com")
            ),
            "{args:?}: {e}"
        );
        assert!(
            e["fix"]
                .as_str()
                .is_some_and(|f| f.starts_with("download the file in a browser")),
            "{e}"
        );
    }
    let e = error(&["install", "http://github.com/o/r", "-t", "retail"]);
    assert_eq!(
        e["fix_argv"],
        serde_json::json!([
            "omaddons",
            "install",
            "https://github.com/o/r",
            "-t",
            "retail"
        ])
    );
}

/// Retail 12.0 and later load no Mainline TOC below 120000, whatever the player
/// enables: an archive built for 11.x is refused naming the floor, with nothing written
/// and no word of out-of-date addons, and a release of it finds no candidate, saying
/// the same.
#[test]
fn retail_twelve_refuses_an_addon_below_its_interface_floor() {
    let home = Home::new(&["wow"]);
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let zip = dl.join("Foo.zip");
    fs::write(
        &zip,
        zip_text(&[("Foo/Foo.toc", &toc("110207", &["## Title: Foo"]))]),
    )
    .unwrap();
    let zip = zip.display().to_string();
    let client = tree_hash(&home.client("_retail_"));
    let state = state_files(&home);
    let floor = "retail never loads an addon whose interface is below 120000";

    let r = home.run(&["install", &zip, "-t", "retail"]);
    let envelope = r.expect(4);
    let error = &envelope["error"];
    assert_eq!(error["code"], "wrong_flavor", "{}", r.context());
    assert!(
        error["message"].as_str().unwrap().contains(floor),
        "{}",
        r.context()
    );
    let tried = &error["details"]["tried"][0]["message"];
    assert!(
        tried.as_str().unwrap().contains("\"below_client_floor\""),
        "{}",
        r.context()
    );
    assert!(
        !envelope.to_string().contains("Load out of date"),
        "{}",
        r.context()
    );
    assert_eq!(
        tree_hash(&home.client("_retail_")),
        client,
        "nothing written"
    );
    assert_eq!(state_files(&home), state, "{}", listing(&home.state()));

    foo_release(&home.http, "v1.0.0", &[("mainline", 110_207)], "110207");
    let r = home.run(&["install", "gh:o/foo", "-t", "retail"]);
    let envelope = r.expect(3);
    let error = &envelope["error"];
    assert_eq!(error["code"], "no_compatible_release", "{}", r.context());
    assert!(
        error["message"].as_str().unwrap().contains(floor),
        "{}",
        r.context()
    );
    assert_eq!(
        tree_hash(&home.client("_retail_")),
        client,
        "nothing written"
    );
}

/// A side folder below retail's floor is an old build of this client's own family,
/// not another client's: the addon installs and the folder is left out, saying why.
#[test]
fn a_side_folder_below_the_floor_is_left_out() {
    let home = Home::new(&["wow"]);
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let zip = dl.join("Foo.zip");
    fs::write(
        &zip,
        zip_text(&[
            ("Foo/Foo.toc", &toc("120105", &["## Title: Foo"])),
            (
                "Foo_Old/Foo_Old.toc",
                &toc("110207", &["## Title: Foo Old"]),
            ),
        ]),
    )
    .unwrap();
    let zip = zip.display().to_string();
    let r = home.run(&["install", &zip, "-t", "retail"]);
    let envelope = r.expect(0);
    let item = &items(&envelope)[0];
    assert_eq!(item["status"], "installed", "{}", r.context());
    assert_eq!(item["folders"]["added"], serde_json::json!(["Foo"]));
    assert_eq!(
        item["folders"]["skipped"],
        serde_json::json!([{
            "name": "Foo_Old",
            "reason": "below_client_floor",
            "interfaces": [110_207],
            "floor": 120_000,
        }]),
        "{}",
        r.context()
    );
    assert!(
        !warning_codes(&envelope).contains(&"out_of_date"),
        "{}",
        r.context()
    );
    let left_out = warnings_of(&envelope, "folder_left_out");
    assert_eq!(left_out.len(), 1, "{}", r.context());
    assert!(
        left_out[0]["message"]
            .as_str()
            .unwrap()
            .contains("retail never loads an addon whose interface is below 120000"),
        "{}",
        r.context()
    );
    assert!(!home.addons("_retail_").join("Foo_Old").exists());
}

/// A TOC older than the client (above its 120000 floor) loads only with out-of-date
/// addons enabled, so a committed install says so as its dry run does: once per folder
/// it adds, in the envelope and in a human run's stderr.
#[test]
fn a_committed_install_warns_out_of_date_as_its_dry_run_does() {
    let home = Home::new(&["wow"]);
    foo_release(&home.http, "v1.0.0", &[("mainline", 120_000)], "120000");
    let dry = home.run(&["install", "gh:o/foo", "-t", "retail", "--dry-run"]);
    let planned = warnings_of(&dry.expect(0), "out_of_date");
    assert_eq!(planned.len(), 2, "Foo and FooOptions\n{}", dry.context());

    let r = home.run(&["install", "gh:o/foo", "-t", "retail"]);
    let envelope = r.expect(0);
    assert!(envelope["data"]["tx"].is_string(), "{}", r.context());
    assert_eq!(
        warnings_of(&envelope, "out_of_date"),
        planned,
        "{}",
        r.context()
    );

    home.run(&["undo"]).expect(0);
    let args: Vec<String> = ["install", "gh:o/foo", "-t", "retail"]
        .iter()
        .map(|a| (*a).to_owned())
        .collect();
    let human = home.exec(&args);
    assert_eq!(human.code, 0, "{}", human.context());
    let shown: Vec<(String, String)> = planned
        .iter()
        .map(|w| {
            let message = w["message"].as_str().unwrap().to_owned();
            ("out_of_date".to_owned(), message)
        })
        .collect();
    assert_eq!(
        warning_events(&human, "out_of_date"),
        shown,
        "{}",
        human.context()
    );
}

/// The real 3.3.5a client re-read a loaded addon's TOC on `/reload` but saw a new folder
/// only after a restart (2026-10-20): while it runs, `safe` lets a replacement that keeps
/// its loaded TOC land with `/reload`, and refuses a new addon.
#[test]
fn a_running_3_3_5a_client_takes_a_replacement_on_reload_but_not_a_new_addon() {
    let mut home = Home::new(&[]);
    let client = home.with_custom(CustomRoot::at(home.env.root().join("pserver")));
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let archive = |name: &str, folder: &str, version: &str| {
        let path = dl.join(name);
        let text = toc("30300", &[&format!("## Version: {version}")]);
        let toc_path = format!("{folder}/{folder}.toc");
        let lua = format!("{folder}/core.lua");
        fs::write(&path, zip_text(&[(&toc_path, &text), (&lua, version)])).unwrap();
        path.display().to_string()
    };
    let (probe1, probe2) = (
        archive("Probe-1.zip", "Probe", "1"),
        archive("Probe-2.zip", "Probe", "2"),
    );
    let other = archive("Other-1.zip", "Other", "1");
    home.run(&["install", &probe1, "-t", "wotlk"]).expect(0);

    let exe = client.join("Wow.exe").display().to_string();
    let proc = FakeProc::new(home.env.root().join("proc")).process(
        9,
        true,
        "Wow.exe",
        &["/usr/bin/wine", &exe],
        &[],
    );
    home.proc = Some(proc.root().to_path_buf());
    let r = home.run(&["install", &probe2, "-t", "wotlk"]);
    let envelope = r.expect(0);
    assert_eq!(
        (
            &items(&envelope)[0]["status"],
            &envelope["data"]["reload_required"]
        ),
        (&Value::from("updated"), &Value::from("reload")),
        "{}",
        r.context()
    );
    let core = client.join("Interface/AddOns/Probe/core.lua");
    assert_eq!(fs::read_to_string(core).unwrap(), "2");

    let r = home.run(&["install", &other, "-t", "wotlk"]);
    let error = &r.expect(4)["error"];
    assert_eq!(
        (&error["code"], &error["details"]["reason"]),
        (&Value::from("game_running"), &Value::from("legacy_client")),
        "{}",
        r.context()
    );
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("needs a restart to see a new addon folder (Other)"),
        "{}",
        r.context()
    );
    assert!(!client.join("Interface/AddOns/Other").exists());
}

/// A 3.3.5a client reads only the first number of a comma Interface list, so a
/// committed install warns `toc_comma_on_legacy` as its dry run does.
#[test]
fn a_committed_legacy_install_warns_toc_comma_on_legacy_as_its_dry_run_does() {
    let mut home = Home::new(&[]);
    home.with_custom(CustomRoot::at(home.env.root().join("pserver")));
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let zip = dl.join("Probe.zip");
    let text = toc("30300, 30400", &["## Version: 1"]);
    fs::write(&zip, zip_text(&[("Probe/Probe.toc", &text)])).unwrap();
    let zip = zip.display().to_string();

    let dry = home.run(&["install", &zip, "-t", "wotlk", "--dry-run"]);
    let planned = warnings_of(&dry.expect(0), "toc_comma_on_legacy");
    assert_eq!(planned.len(), 1, "{}", dry.context());
    let r = home.run(&["install", &zip, "-t", "wotlk"]);
    let envelope = r.expect(0);
    assert!(envelope["data"]["tx"].is_string(), "{}", r.context());
    assert_eq!(
        warnings_of(&envelope, "toc_comma_on_legacy"),
        planned,
        "{}",
        r.context()
    );
}

/// A `wowace:` ref's `--version` must agree with its `#`, and be a tag or a trunk
/// revision, before anything is fetched. (Installs: `tests/sources_wowace.rs`.)
#[test]
fn a_wowace_refs_version_must_agree_with_it() {
    let home = Home::new(&["wow"]);
    let run = home.run(&[
        "install",
        "wowace:bug-grabber#v12.1.0",
        "--version",
        "v12.0.9",
        "-t",
        "retail",
    ]);
    let envelope = run.expect(2);
    assert_eq!(envelope["error"]["code"], "usage");
    assert_eq!(
        envelope["error"]["fix_argv"],
        serde_json::json!([
            "omaddons",
            "install",
            "wowace:bug-grabber#v12.1.0",
            "-t",
            "retail"
        ])
    );
    let run = home.run(&[
        "install",
        "wowace:bug-grabber",
        "--version",
        "v1/2",
        "-t",
        "retail",
    ]);
    assert_eq!(run.expect(2)["error"]["code"], "usage");
    let run = home.run(&["install", "wowace:Bug_Grabber", "-t", "retail"]);
    assert_eq!(run.expect(2)["error"]["code"], "ref_invalid");
}

/// `install --file <dir>` is identified by the folder's listing (M4-D19): an unchanged
/// folder installs once, an edited one updates, `--reinstall` installs it again, and
/// `update` never replaces it from upstream.
#[test]
fn an_unchanged_file_directory_installs_once() {
    let log = common::tlog::tlog!();
    let home = Home::new(&["wow"]);
    log.env(&home);
    log.step("seed home");
    let dir = home.env.root().join("src/Mine");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("Mine.toc"), toc("120105", &[])).unwrap();
    let dir_arg = dir.display().to_string();
    let install = |extra: &[&str]| {
        let mut argv = vec!["install", "gh:o/mine", "--file", &dir_arg, "-t", "retail"];
        argv.extend_from_slice(extra);
        argv.push("--json");
        let ran = log.run(&home, &argv);
        ran.ok();
        ran
    };
    let item = |ran: &common::tlog::Ran| ran.data()["items"][0].clone();

    log.step("install");
    let ran = install(&[]);
    log.assert_eq("status", &item(&ran)["status"], &Value::from("installed"));
    let release_id = common::state::record(&home, "retail")
        .addons
        .into_values()
        .next()
        .and_then(|a| a.release_id)
        .unwrap_or_default();
    log.json("record release_id", &release_id);
    log.assert_eq(
        "a listing id",
        &release_id.starts_with("gh:o/mine@listing:"),
        &true,
    );

    log.step("again, unchanged");
    let addons = home.addons("_retail_");
    log.tree("addons", &addons);
    let ran = install(&[]);
    log.assert_eq("status", &item(&ran)["status"], &Value::from("unchanged"));
    log.assert_unchanged("addons", &addons);

    log.step("an edited folder");
    fs::write(dir.join("Mine.toc"), toc("120105", &["## Version: 2"])).unwrap();
    let ran = install(&[]);
    log.assert_eq("status", &item(&ran)["status"], &Value::from("updated"));

    log.step("--reinstall");
    let ran = install(&["--reinstall"]);
    let reinstalled = item(&ran);
    log.assert_eq("status", &reinstalled["status"], &Value::from("updated"));
    log.assert_eq(
        "the same release again",
        &reinstalled["from_version"],
        &reinstalled["to_version"],
    );

    log.step("update leaves it alone");
    let before = net_log(&home).len();
    let ran = log.run(&home, &["update", "-t", "retail", "--dry-run", "--json"]);
    ran.ok();
    // `update` lists items per target.
    let mine = ran.data()["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["items"].as_array())
        .flatten()
        .find(|i| i["name"] == "Mine")
        .cloned()
        .unwrap_or_default();
    log.assert_eq("status", &mine["status"], &Value::from("skipped"));
    log.assert_eq("skip_reason", &mine["skip_reason"], &Value::from("static"));
    log.assert_eq("requests", &(net_log(&home).len() - before), &0);
}

/// `install gh:o/foo -t retail`, held after its first download, the archive removed
/// from the cache, then let go.
fn install_with_its_first_download_lost(home: &Home) -> Run {
    let argv = ["install", "gh:o/foo", "-t", "retail"];
    let pause = common::pause::Pause::new(home.env.root());
    let child = home.spawn(
        &argv,
        &[
            ("OMADDONS_FAILPOINTS", "engine.plan.downloaded=pause"),
            pause.env(),
        ],
    );
    pause.reached("engine.plan.downloaded");
    support::remove_the_cached_archive(home);
    pause.resume("engine.plan.downloaded");
    common::home::wait(child, &argv)
}

/// omad-ju349: an archive that cannot be read back from the cache is a problem with a
/// local file and is reported as one, naming the file. "No candidate loads on this
/// client" would send the user to check which clients the addon supports.
#[test]
fn an_archive_lost_from_the_cache_before_it_is_read_is_an_io_error() {
    let home = Home::new(&["wow"]);
    foo_release(&home.http, "v1", mainline(), "120105");
    let r = install_with_its_first_download_lost(&home);
    let envelope = r.expect(1);
    let error = &envelope["error"];
    let names_the_file = |v: &Value| v.as_str().is_some_and(|s| s.contains("/omaddons/blobs/"));
    assert_eq!(
        (
            &error["code"],
            names_the_file(&error["message"]),
            names_the_file(&error["details"]["path"]),
        ),
        (&Value::from("io"), true, true),
        "{}",
        r.context()
    );
    assert!(!home.addons("_retail_").join("Foo").exists());
}

/// The other side of omad-ju349: when a candidate was judged and refused, the release
/// is still `no_compatible_release`, and the unreadable archive is one of the tried.
#[test]
fn an_archive_lost_beside_a_refused_candidate_is_still_no_compatible_release() {
    let home = Home::new(&["wow"]);
    let loads = toc("120105", &["## Title: Foo", "## Version: 1"]);
    let other = toc("11509", &["## Title: Foo", "## Version: 1"]);
    let assets: [Asset<'_>; 2] = [
        ("Foo.zip", mainline(), vec![("Foo/Foo.toc", loads.as_str())]),
        (
            "Foo-era.zip",
            mainline(),
            vec![("Foo/Foo.toc", other.as_str())],
        ),
    ];
    gh_release(&home.http, support::FOO, "v1", &assets);
    let r = install_with_its_first_download_lost(&home);
    let envelope = r.expect(3);
    let tried: Vec<&str> = envelope["error"]["details"]["tried"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["code"].as_str())
        .collect();
    assert_eq!(
        (
            &envelope["error"]["code"],
            tried.len(),
            tried.contains(&"io")
        ),
        (&Value::from("no_compatible_release"), 2, true),
        "{}",
        r.context()
    );
}
