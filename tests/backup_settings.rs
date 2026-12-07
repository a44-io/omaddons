//! e2e suite: which addons' and folders' settings each backup holds, as backup list -v says and backup restore --addon agrees, and what list -v says of them per addon
//!
//! `backup list -v`'s `settings` end to end (omad-8c50i.61): every addon and folder
//! whose SavedVariables a backup holds, each as `backup restore --addon` resolves its
//! name (a recorded addon, one managed since, a folder no addon owns, a `Blizzard_*`
//! folder), and nothing it holds none of; every entry's restore puts files back on exactly
//! its folders, and a recorded addon that is not an entry puts none back. The derived
//! cache (`<cache>/omaddons/backup_settings.json`) reads each manifest once: a capture
//! writes its own entry, `backup verify` makes a backup read once more, a pruned backup's
//! entry goes, and a cache that cannot be written, is corrupt or was written by a newer
//! omaddons changes no answer. A plain listing opens no manifest and writes no cache.
//!
//! `list -v` (omad-8c50i.73) says per addon whether a restorable backup holds its
//! settings (`settings_backed_up`, as those `settings` name it) and whether the client
//! has them now (`settings_saved`), and per client how many restorable backups it has and
//! which folders' settings they hold; each `null` when its folder cannot be listed. Its
//! answers agree with `backup list -v` and with what each restore's preview puts back or
//! clears; it reads each manifest once through the same cache, rings no doorbell, and a
//! plain `list` writes nothing new. Synthetic homes only.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use common::addons::toc;
use common::archives::zip_text;
use common::home::Home;
use common::procfs::running_as_root;
use common::tlog::{Ran, TestLog, tlog};
use common::wtf::Wtf;

/// Where account-wide SavedVariables live, as `Wtf` lays them.
const ACCOUNT_SV: &str = "Account/FAKEACCT/SavedVariables";
/// BugGrabber's name: a synthetic install names an addon after its folder.
const BUGGRABBER: &str = "!BugGrabber";

/// `omaddons <args> --json`, its output private.
fn run(log: &TestLog, home: &Home, args: &[&str]) -> Ran {
    let mut argv: Vec<&str> = args.to_vec();
    argv.push("--json");
    let ran = log.run(home, &argv);
    ran.assert_private();
    ran
}

/// Installs `r` at `version` on retail, shipping `folders`, from a local zip.
fn install(log: &TestLog, home: &Home, r: &str, version: &str, folders: &[&str]) {
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let zip = dl.join(format!("{}-{version}.zip", r.replace([':', '/'], "-")));
    let line = format!("## Version: {version}");
    let tocs: Vec<(String, String)> = folders
        .iter()
        .map(|f| (format!("{f}/{f}.toc"), toc("120105", &[&line])))
        .collect();
    let entries: Vec<(&str, &str)> = tocs.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    fs::write(&zip, zip_text(&entries)).unwrap();
    let zip = zip.display().to_string();
    run(log, home, &["install", r, "--file", &zip, "-t", "retail"]).ok();
}

/// A retail client whose `WTF/` holds WeakAuras's settings (of its two folders, only
/// `WeakAuras.lua`), Details's (a folder no addon owns) and `Config.wtf`, with WeakAuras
/// 5.19.2 (WeakAuras, WeakAurasOptions) and BugGrabber 1.0 (`!BugGrabber`, never loaded:
/// no settings) installed. `more` adds files first.
fn scene(log: &TestLog, more: impl FnOnce(Wtf) -> Wtf) -> (Home, PathBuf) {
    let home = Home::new(&["wow"]);
    log.env(&home);
    let wtf = more(
        Wtf::at(home.client("_retail_"))
            .config_wtf("SET locale \"enUS\"\n")
            .saved_variables("WeakAuras", 400)
            .saved_variables("Details", 200),
    )
    .build();
    install(
        log,
        &home,
        "gh:o/WeakAuras",
        "5.19.2",
        &["WeakAuras", "WeakAurasOptions"],
    );
    install(log, &home, "gh:o/BugGrabber", "1.0", &["!BugGrabber"]);
    (home, wtf)
}

/// `backup create -t retail`: the new backup's id.
fn create(log: &TestLog, home: &Home) -> String {
    let created = run(log, home, &["backup", "create", "-t", "retail"]);
    created.ok();
    created.data()["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// `backup list -t retail` with `more`.
fn listing(log: &TestLog, home: &Home, more: &[&str]) -> Ran {
    let mut args = vec!["backup", "list", "-t", "retail"];
    args.extend_from_slice(more);
    let ran = run(log, home, &args);
    ran.ok();
    ran
}

/// The listed backup `id` of `data`.
fn backup_in<'a>(data: &'a Value, id: &str) -> &'a Value {
    data["targets"][0]["backups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == id)
        .unwrap_or_else(|| panic!("backup {id} not listed: {data:#}"))
}

/// The backups' directory of retail.
fn backups_dir(home: &Home) -> PathBuf {
    home.client("_retail_").join("Interface/.omaddons/backups")
}

fn manifest_of(home: &Home, id: &str) -> PathBuf {
    backups_dir(home).join(id).join("manifest.json")
}

/// The backup ids on disk, sorted.
fn ids_on_disk(home: &Home) -> Vec<String> {
    let mut ids: Vec<String> = fs::read_dir(backups_dir(home))
        .map(|dir| {
            dir.filter_map(Result::ok)
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|name| !name.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids
}

fn cache_file(home: &Home) -> PathBuf {
    home.env
        .cache()
        .join("omaddons")
        .join("backup_settings.json")
}

/// The backup ids the cache names for any client.
fn cached_ids(home: &Home) -> Vec<String> {
    let Ok(bytes) = fs::read(cache_file(home)) else {
        return Vec::new();
    };
    let file: Value = serde_json::from_slice(&bytes).unwrap();
    let mut ids: Vec<String> = file["targets"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|t| t.as_object().unwrap().keys().cloned())
        .collect();
    ids.sort();
    ids
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// `settings` for the scene's first backup, as the bead states it.
fn scene_settings() -> Value {
    json!([
        {"addon": "Details", "folders": ["Details"], "folders_from": "folder", "captured_version": null},
        {"addon": "WeakAuras", "folders": ["WeakAuras"], "folders_from": "backup", "captured_version": "5.19.2"},
    ])
}

/// Human `backup list -t retail -v`: backup `id`'s `addon settings:` line, after its
/// shortened id.
fn settings_line(log: &TestLog, home: &Home, id: &str) -> Option<String> {
    let human = log.run(home, &["backup", "list", "-t", "retail", "-v"]);
    human.ok();
    let short = format!("{}…", &id[..16]);
    human
        .stdout()
        .lines()
        .filter_map(|l| l.trim().split_once(" addon settings: "))
        .find(|(at, _)| *at == short)
        .map(|(_, names)| names.to_owned())
}

#[test]
fn settings_name_every_addon_and_folder_with_files() {
    let log = tlog!();
    log.step("a client with settings of a managed addon and an unmanaged folder");
    let (home, _) = scene(&log, |w| w);
    let id = create(&log, &home);

    log.step("backup list -v");
    let listed = listing(&log, &home, &["-v"]);
    let backup = backup_in(listed.data(), &id);
    log.assert_eq("settings", &backup["settings"], &scene_settings());
    let addons: Vec<&str> = backup["addons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    // A synthetic install names an addon after its folder.
    log.assert_eq(
        "addons: what was managed, settings or not",
        &addons,
        &vec!["!BugGrabber", "WeakAuras"],
    );

    log.step("without -v, neither");
    let plain = listing(&log, &home, &[]);
    let backup = backup_in(plain.data(), &id);
    log.assert_eq(
        "no addons and no settings keys",
        &(
            backup.get("addons").is_none(),
            backup.get("settings").is_none(),
        ),
        &(true, true),
    );

    log.step("the human view");
    log.assert_eq(
        "its addon settings line",
        &settings_line(&log, &home, &id).as_deref(),
        &Some("Details (folder), WeakAuras 5.19.2"),
    );
}

/// The human `-v` listing as a snapshot: a backup with settings, one with none, and one
/// whose manifest cannot be read. The clock and free space are frozen, and each shortened
/// id is replaced by what the backup is.
#[test]
fn the_human_listing_names_whose_settings_each_backup_holds() {
    let log = tlog!();
    let (home, wtf) = scene(&log, |w| w);
    let create_at = |now: &str| -> String {
        let ran = log
            .cmd(&home, &["backup", "create", "-t", "retail", "--json"])
            .env("OMADDONS_NOW", now)
            .run();
        ran.ok();
        ran.assert_private();
        ran.data()["targets"][0]["backup"]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    log.step("a backup with settings");
    let with = create_at("2026-12-01T10:00:00Z");

    log.step("every SavedVariables file gone: a backup with none, and one then damaged");
    fs::remove_dir_all(wtf.join("Account")).unwrap();
    let none = create_at("2026-12-01T11:00:00Z");
    let damaged = create_at("2026-12-01T12:00:00Z");
    fs::write(manifest_of(&home, &damaged), "{ not json").unwrap();

    log.step("backup list -v, in words");
    let human = log
        .cmd(&home, &["backup", "list", "-t", "retail", "-v"])
        .env("OMADDONS_NOW", "2026-12-01T13:00:00Z")
        .env("OMADDONS_FS_FREE_MB", "8192")
        .run();
    human.ok();
    human.assert_private();
    let mut text = human.stdout().to_owned();
    for (id, label) in [
        (&with, "<with settings>"),
        (&none, "<with none>"),
        (&damaged, "<damaged>"),
    ] {
        text = text.replace(&format!("{}…", &id[..16]), label);
    }
    insta::assert_snapshot!("backup_list_v_human", text);
}

#[test]
fn no_settings_is_none_and_an_unreadable_manifest_null() {
    let log = tlog!();
    log.step("a backup of a WTF/ with no SavedVariables at all");
    let home = Home::new(&["wow"]);
    log.env(&home);
    Wtf::at(home.client("_retail_"))
        .config_wtf("SET locale \"enUS\"\n")
        .build();
    install(&log, &home, "gh:o/WeakAuras", "5.19.2", &["WeakAuras"]);
    let id = create(&log, &home);
    let listed = listing(&log, &home, &["-v"]);
    log.assert_eq(
        "settings",
        &backup_in(listed.data(), &id)["settings"],
        &json!([]),
    );
    log.assert_eq(
        "the human line",
        &settings_line(&log, &home, &id).as_deref(),
        &Some("none"),
    );

    log.step("its manifest damaged: settings null");
    fs::write(manifest_of(&home, &id), "{ not json").unwrap();
    let listed = listing(&log, &home, &["-v"]);
    log.assert_eq(
        "settings",
        &backup_in(listed.data(), &id)["settings"],
        &Value::Null,
    );
    log.assert_eq(
        "the human line",
        &settings_line(&log, &home, &id).as_deref(),
        &Some("unreadable"),
    );
    let plain = listing(&log, &home, &[]);
    log.assert_eq(
        "without -v, no settings key",
        &backup_in(plain.data(), &id).get("settings").is_none(),
        &true,
    );
}

#[test]
fn a_new_backup_after_play_holds_the_new_settings() {
    let log = tlog!();
    log.step("a backup before BugGrabber ever wrote its settings");
    let (home, wtf) = scene(&log, |w| w);
    let before = create(&log, &home);

    log.step("BugGrabber writes its file; another backup");
    fs::write(
        wtf.join(format!("{ACCOUNT_SV}/!BugGrabber.lua")),
        "BugGrabberDB = {}\n",
    )
    .unwrap();
    let after = create(&log, &home);

    log.step("backup list -v");
    let listed = listing(&log, &home, &["-v"]);
    let names = |id: &str| -> Vec<(String, Value)> {
        backup_in(listed.data(), id)["settings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                (
                    s["addon"].as_str().unwrap().to_owned(),
                    s["captured_version"].clone(),
                )
            })
            .collect()
    };
    log.assert_eq(
        "the new backup names BugGrabber with its recorded version",
        &names(&after).contains(&(BUGGRABBER.to_owned(), json!("1.0"))),
        &true,
    );
    log.assert_eq(
        "the older one does not",
        &names(&before).iter().any(|(n, _)| n == BUGGRABBER),
        &false,
    );
}

#[test]
fn taken_over_after_the_backup() {
    let log = tlog!();
    log.step("a backup holding Details's settings while no addon owns the folder");
    let (home, _) = scene(&log, |w| w);
    let id = create(&log, &home);

    log.step("Details installed since");
    install(&log, &home, "gh:o/Details", "2.0", &["Details"]);
    let listed = listing(&log, &home, &["-v"]);
    let details = backup_in(listed.data(), &id)["settings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["addon"] == "Details")
        .cloned();
    log.assert_eq(
        "Details is installed, not a folder alone",
        &details,
        &Some(json!({"addon": "Details", "folders": ["Details"], "folders_from": "installed", "captured_version": null})),
    );
}

#[test]
fn an_owner_change_lists_the_new_owner_and_the_old_folder_alone() {
    let log = tlog!();
    log.step("a backup holding both WeakAuras folders' settings");
    let (home, _) = scene(&log, |w| w.saved_variables("WeakAurasOptions", 100));
    let id = create(&log, &home);

    log.step("WeakAurasOptions moves to Opts");
    install(&log, &home, "gh:o/WeakAuras", "5.20.0", &["WeakAuras"]);
    install(
        &log,
        &home,
        "gh:o/Opts",
        "1.0",
        &["Opts", "WeakAurasOptions"],
    );
    let listed = listing(&log, &home, &["-v"]);
    let settings = backup_in(listed.data(), &id)["settings"].clone();
    // WeakAuras is refused by name (its recorded WeakAurasOptions is Opts's now), so its
    // own folder is listed alone; Opts is managed now, cut to the folder the backup holds.
    log.assert_eq(
        "settings",
        &settings,
        &json!([
            {"addon": "Details", "folders": ["Details"], "folders_from": "folder", "captured_version": null},
            {"addon": "Opts", "folders": ["WeakAurasOptions"], "folders_from": "installed", "captured_version": null},
            {"addon": "WeakAuras", "folders": ["WeakAuras"], "folders_from": "folder", "captured_version": "5.19.2"},
        ]),
    );

    log.step("--addon agrees");
    let refused = run(
        &log,
        &home,
        &[
            "backup",
            "restore",
            &id,
            "-t",
            "retail",
            "--addon",
            "WeakAuras",
            "--dry-run",
        ],
    );
    refused.fails(3, "ref_ambiguous");
    let opts = run(
        &log,
        &home,
        &[
            "backup",
            "restore",
            &id,
            "-t",
            "retail",
            "--addon",
            "Opts",
            "--dry-run",
        ],
    );
    opts.ok();
    let files = &opts.data()["addons"][0]["files"];
    log.assert_eq(
        "Opts puts WeakAurasOptions's two files back",
        &(files["replaced"].as_u64().unwrap() + files["restored"].as_u64().unwrap()),
        &2,
    );
}

#[test]
fn a_new_owner_named_like_the_folder_lists_both_folders_alone() {
    let log = tlog!();
    log.step("a backup holding both WeakAuras folders' settings");
    let (home, _) = scene(&log, |w| w.saved_variables("WeakAurasOptions", 100));
    let id = create(&log, &home);

    log.step("WeakAurasOptions moves to an addon named after it");
    install(&log, &home, "gh:o/WeakAuras", "5.20.0", &["WeakAuras"]);
    install(&log, &home, "gh:o/Opts", "1.0", &["WeakAurasOptions"]);
    let listed = listing(&log, &home, &["-v"]);
    let settings = backup_in(listed.data(), &id)["settings"].clone();
    // WeakAuras is refused by name (its recorded WeakAurasOptions is another addon's
    // now), and so is the new owner, which a synthetic install names after its folder:
    // that name finds the recorded WeakAuras by folder. Each held folder is listed alone,
    // with the version that wrote it.
    log.assert_eq(
        "settings",
        &settings,
        &json!([
            {"addon": "Details", "folders": ["Details"], "folders_from": "folder", "captured_version": null},
            {"addon": "WeakAuras", "folders": ["WeakAuras"], "folders_from": "folder", "captured_version": "5.19.2"},
            {"addon": "WeakAurasOptions", "folders": ["WeakAurasOptions"], "folders_from": "folder", "captured_version": "5.19.2"},
        ]),
    );

    log.step("--addon agrees: both names refused, each folder alone restores");
    for name in ["WeakAuras", "WeakAurasOptions"] {
        let refused = run(
            &log,
            &home,
            &[
                "backup",
                "restore",
                &id,
                "-t",
                "retail",
                "--addon",
                name,
                "--dry-run",
            ],
        );
        refused.fails(3, "ref_ambiguous");
        let alone = format!("folder:{name}");
        let dry = run(
            &log,
            &home,
            &[
                "backup",
                "restore",
                &id,
                "-t",
                "retail",
                "--addon",
                &alone,
                "--dry-run",
            ],
        );
        dry.ok();
        log.assert_eq(
            &format!("{alone} restores {name}"),
            &dry.data()["addons"][0]["folders"],
            &json!([name]),
        );
    }
}

#[test]
fn every_entry_restores_and_nothing_else_does() {
    let log = tlog!();
    log.step("the scene, with Blizzard's own folder's settings too");
    let (home, wtf) = scene(&log, |w| {
        w.file(
            &format!("{ACCOUNT_SV}/Blizzard_CombatLog.lua"),
            b"Blizzard_CombatLogDB = {}\n",
        )
    });
    let id = create(&log, &home);
    let listed = listing(&log, &home, &["-v"]);
    let settings = backup_in(listed.data(), &id)["settings"]
        .as_array()
        .unwrap()
        .clone();
    let names: Vec<(&str, &str)> = settings
        .iter()
        .map(|s| {
            (
                s["addon"].as_str().unwrap(),
                s["folders_from"].as_str().unwrap(),
            )
        })
        .collect();
    log.assert_eq(
        "a Blizzard folder is listed alone",
        &names,
        &vec![
            ("Blizzard_CombatLog", "folder"),
            ("Details", "folder"),
            ("WeakAuras", "backup"),
        ],
    );
    // Every folder the backup holds settings of: a restore's `folders` also names those
    // it resolved and holds none of (their live files would be reset, none put back).
    let held: Vec<Value> = settings
        .iter()
        .flat_map(|s| s["folders"].as_array().unwrap().clone())
        .collect();
    log.json("held folders", &held);
    log.tree("WTF", &wtf);

    for entry in &settings {
        let name = entry["addon"].as_str().unwrap();
        let request = if entry["folders_from"] == "folder" {
            format!("folder:{name}")
        } else {
            name.to_owned()
        };
        log.step(&format!("--addon {request}"));
        let dry = run(
            &log,
            &home,
            &[
                "backup",
                "restore",
                &id,
                "-t",
                "retail",
                "--addon",
                &request,
                "--dry-run",
            ],
        );
        dry.ok();
        let addon = &dry.data()["addons"][0];
        let files = &addon["files"];
        let back = files["replaced"].as_u64().unwrap() + files["restored"].as_u64().unwrap();
        log.assert_eq(&format!("{request} puts files back"), &(back > 0), &true);
        let restored: Vec<Value> = addon["folders"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| held.contains(f))
            .cloned()
            .collect();
        log.assert_eq(
            &format!("{request}'s held folders are exactly the entry's"),
            &json!(restored),
            &entry["folders"],
        );
        log.assert_unchanged("WTF", &wtf);
    }

    log.step("BugGrabber, recorded and not an entry: nothing to put back");
    let none = run(
        &log,
        &home,
        &[
            "backup",
            "restore",
            &id,
            "-t",
            "retail",
            "--addon",
            BUGGRABBER,
            "--dry-run",
        ],
    );
    none.fails(3, "not_found");

    log.step("a live BugGrabber file since: the restore resets it, and puts nothing back");
    fs::write(
        wtf.join(format!("{ACCOUNT_SV}/!BugGrabber.lua")),
        "BugGrabberDB = {}\n",
    )
    .unwrap();
    let reset = run(
        &log,
        &home,
        &[
            "backup",
            "restore",
            &id,
            "-t",
            "retail",
            "--addon",
            BUGGRABBER,
            "--dry-run",
        ],
    );
    reset.ok();
    let files = &reset.data()["addons"][0]["files"];
    log.assert_eq(
        "created_since 1, replaced and restored 0",
        &(
            files["created_since"].clone(),
            files["replaced"].clone(),
            files["restored"].clone(),
        ),
        &(json!(1), json!(0), json!(0)),
    );
}

#[test]
fn each_manifest_is_read_once() {
    let log = tlog!();
    if running_as_root() {
        log.note("skipped: root reads a mode-000 file");
        return;
    }
    let (home, wtf) = scene(&log, |w| w);
    let first = create(&log, &home);
    fs::write(wtf.join(format!("{ACCOUNT_SV}/!BugGrabber.lua")), "x = 1\n").unwrap();
    let second = create(&log, &home);
    let ids = [first.clone(), second.clone()];

    log.step("backups an older omaddons made: no cache yet, so each manifest is read");
    fs::remove_file(cache_file(&home)).unwrap();
    let read = listing(&log, &home, &["-v", "-vv"]);
    for id in &ids {
        log.assert_eq(
            &format!("{id} read from its manifest"),
            &read
                .stderr()
                .contains(&format!("backup settings: {id} read from its manifest")),
            &true,
        );
    }

    log.step("the manifests unreadable: the same answer, from the cache");
    let modes: Vec<u32> = ids
        .iter()
        .map(|id| {
            fs::metadata(manifest_of(&home, id))
                .unwrap()
                .permissions()
                .mode()
        })
        .collect();
    for id in &ids {
        set_mode(&manifest_of(&home, id), 0o000);
    }
    let cached = listing(&log, &home, &["-v", "-vv"]);
    for id in &ids {
        log.assert_eq(
            &format!("{id}'s settings"),
            &backup_in(cached.data(), id)["settings"],
            &backup_in(read.data(), id)["settings"],
        );
        log.assert_eq(
            &format!("{id} from the cache"),
            &cached
                .stderr()
                .contains(&format!("backup settings: {id} from the cache")),
            &true,
        );
    }
    for (id, mode) in ids.iter().zip(&modes) {
        set_mode(&manifest_of(&home, id), *mode);
    }

    log.step("backup verify rewrites one manifest: that one is read once more");
    run(&log, &home, &["backup", "verify", &first, "-t", "retail"]).ok();
    let again = listing(&log, &home, &["-v", "-vv"]);
    log.assert_eq(
        "the verified one read again, the other from the cache",
        &(
            again
                .stderr()
                .contains(&format!("backup settings: {first} read from its manifest")),
            again
                .stderr()
                .contains(&format!("backup settings: {second} from the cache")),
        ),
        &(true, true),
    );

    log.step("a pruned backup's entry goes at the next -v listing");
    run(&log, &home, &["backup", "prune", &first, "-t", "retail"]).ok();
    listing(&log, &home, &["-v"]);
    log.assert_eq(
        "the cache names the other only",
        &cached_ids(&home),
        &vec![second],
    );
}

#[test]
fn a_capture_fills_its_own_entry() {
    let log = tlog!();
    if running_as_root() {
        log.note("skipped: root reads a mode-000 file");
        return;
    }
    let (home, _) = scene(&log, |w| w);

    log.step("an automatic backup");
    run(&log, &home, &["config", "set", "auto_backup", "daily-copy"]).ok();
    let before = ids_on_disk(&home);
    let auto = log
        .cmd(
            &home,
            &["backup", "create", "--auto", "-t", "retail", "--json"],
        )
        .env("OMADDONS_FS_FREE_MB", "8192")
        .run();
    auto.ok();
    auto.assert_private();
    let made = |before: &[String]| -> String {
        let now = ids_on_disk(&home);
        let new: Vec<&String> = now.iter().filter(|id| !before.contains(id)).collect();
        assert_eq!(new.len(), 1, "one new backup: {now:?}");
        new[0].clone()
    };
    let auto_id = made(&before);

    log.step("a manual backup");
    let manual_id = create(&log, &home);

    log.step("an imported backup");
    let usb = home.env.root().join("usb");
    fs::create_dir_all(&usb).unwrap();
    let file = usb.join("retail.tar.zst").display().to_string();
    run(&log, &home, &["backup", "export", &manual_id, &file]).ok();
    let before = ids_on_disk(&home);
    run(&log, &home, &["backup", "import", &file, "-t", "retail"]).ok();
    let imported_id = made(&before);

    log.step("every manifest unreadable before any listing: each listed from its capture's entry");
    let ids = [auto_id, manual_id, imported_id];
    for id in &ids {
        set_mode(&manifest_of(&home, id), 0o000);
    }
    let listed = listing(&log, &home, &["-v", "-vv"]);
    for id in &ids {
        log.assert_eq(
            &format!("{id}'s settings"),
            &backup_in(listed.data(), id)["settings"],
            &scene_settings(),
        );
    }
    log.assert_eq(
        "no manifest read",
        &listed.stderr().contains("read from its manifest"),
        &false,
    );
    for id in &ids {
        set_mode(&manifest_of(&home, id), 0o644);
    }
}

#[test]
fn the_cache_never_changes_an_answer() {
    let log = tlog!();
    let (home, _) = scene(&log, |w| w);
    let id = create(&log, &home);
    let cache = cache_file(&home);
    let doorbell = home.env.cache().join("omaddons").join("doorbell.json");
    let settings_now = |ran: &Ran| backup_in(ran.data(), &id)["settings"].clone();

    log.step("a -v listing rings no doorbell");
    let rung = fs::read(&doorbell).ok();
    let first = listing(&log, &home, &["-v"]);
    log.assert_eq("doorbell.json unchanged", &fs::read(&doorbell).ok(), &rung);
    log.assert_eq("settings", &settings_now(&first), &scene_settings());

    log.step("a corrupt cache file");
    fs::write(&cache, "{ not json").unwrap();
    let corrupt = listing(&log, &home, &["-v"]);
    log.assert_eq("same settings", &settings_now(&corrupt), &scene_settings());

    log.step("a cache a newer omaddons wrote: read, never written");
    let newer = json!({"schema_version": "9.0", "targets": {}}).to_string();
    fs::write(&cache, &newer).unwrap();
    let newer_run = listing(&log, &home, &["-v"]);
    log.assert_eq(
        "same settings",
        &settings_now(&newer_run),
        &scene_settings(),
    );
    log.assert_eq(
        "the file is as it was, byte for byte",
        &fs::read_to_string(&cache).unwrap(),
        &newer,
    );

    if running_as_root() {
        log.note("the read-only cache directory is skipped: root writes it anyway");
        return;
    }
    log.step("a cache directory that cannot be written");
    fs::remove_file(&cache).unwrap();
    let dir = cache.parent().unwrap().to_path_buf();
    set_mode(&dir, 0o555);
    let readonly = listing(&log, &home, &["-v"]);
    set_mode(&dir, 0o755);
    log.assert_eq("same settings", &settings_now(&readonly), &scene_settings());
    log.assert_eq("nothing written", &cache.exists(), &false);
}

#[test]
fn plain_listing_stays_metadata_only() {
    let log = tlog!();
    let home = Home::new(&["wow"]);
    log.env(&home);
    let client = home.client("_retail_");
    Wtf::at(&client).saved_variables("Foo", 100).build();
    let ids = common::backups::seed_many(&client, 200);
    if !running_as_root() {
        for id in &ids {
            set_mode(
                &backups_dir(&home)
                    .join(id.to_string())
                    .join("manifest.json"),
                0o000,
            );
        }
    }

    log.step("plain backup list: every backup, no manifest opened, no cache written");
    let plain = listing(&log, &home, &[]);
    log.assert_eq(
        "200 listed",
        &plain.data()["targets"][0]["total"],
        &json!(200),
    );
    log.assert_eq(
        "no backup_settings.json",
        &cache_file(&home).exists(),
        &false,
    );

    log.step("status --cached ignores a planted corrupt cache file");
    let without = run(&log, &home, &["status", "--cached"]);
    without.ok();
    fs::create_dir_all(cache_file(&home).parent().unwrap()).unwrap();
    fs::write(cache_file(&home), "{ not json").unwrap();
    let with = run(&log, &home, &["status", "--cached"]);
    with.ok();
    log.assert_eq("the same data", &with.data(), &without.data());
    if !running_as_root() {
        for id in &ids {
            set_mode(
                &backups_dir(&home)
                    .join(id.to_string())
                    .join("manifest.json"),
                0o644,
            );
        }
    }
}

// ---- `list -v`: per addon whether its settings are backed up or saved (omad-8c50i.73)

/// `list -v` with `more`, exit 0.
fn list_v(log: &TestLog, home: &Home, more: &[&str]) -> Ran {
    let mut args = vec!["list", "-v"];
    args.extend_from_slice(more);
    let ran = run(log, home, &args);
    ran.ok();
    ran
}

/// The listed client `id` of `data`.
fn client_in<'a>(data: &'a Value, id: &str) -> &'a Value {
    data["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id)
        .unwrap_or_else(|| panic!("client {id} not listed: {data:#}"))
}

/// Retail's addon `name` in a `list` answer.
fn addon_of<'a>(data: &'a Value, name: &str) -> &'a Value {
    client_in(data, "retail")["addons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == name)
        .unwrap_or_else(|| panic!("addon {name} not listed: {data:#}"))
}

/// Logs and asserts `name`'s `settings_backed_up` and `settings_saved` in `data`.
fn assert_addon(log: &TestLog, data: &Value, name: &str, backed_up: &Value, saved: &Value) {
    let addon = addon_of(data, name);
    log.assert_eq(
        &format!("{name}: settings_backed_up"),
        &addon["settings_backed_up"],
        backed_up,
    );
    log.assert_eq(
        &format!("{name}: settings_saved"),
        &addon["settings_saved"],
        saved,
    );
}

/// Logs and asserts client `id`'s `restorable_backups` and `backed_up_folders`.
fn assert_client(log: &TestLog, data: &Value, id: &str, count: &Value, folders: &Value) {
    let client = client_in(data, id);
    log.assert_eq(
        &format!("{id}: restorable_backups"),
        &client["restorable_backups"],
        count,
    );
    log.assert_eq(
        &format!("{id}: backed_up_folders"),
        &client["backed_up_folders"],
        folders,
    );
}

#[test]
fn list_v_says_per_addon_whether_its_settings_are_backed_up_or_saved() {
    let log = tlog!();
    log.step("WeakAuras with settings, BugGrabber never loaded, Details a folder alone");
    let (home, _) = scene(&log, |w| w);
    create(&log, &home);

    log.step("list -v");
    let listed = list_v(&log, &home, &[]);
    let data = listed.data();
    assert_addon(&log, data, "WeakAuras", &json!(true), &json!(true));
    assert_addon(&log, data, BUGGRABBER, &json!(false), &json!(false));
    assert_client(
        &log,
        data,
        "retail",
        &json!(1),
        &json!(["Details", "WeakAuras"]),
    );
}

#[test]
fn play_then_back_up() {
    let log = tlog!();
    let (home, wtf) = scene(&log, |w| w);
    create(&log, &home);

    log.step("BugGrabber writes its settings after the backup");
    fs::write(
        wtf.join(format!("{ACCOUNT_SV}/!BugGrabber.lua")),
        "BugGrabberDB = {}\n",
    )
    .unwrap();
    let played = list_v(&log, &home, &[]);
    assert_addon(&log, played.data(), BUGGRABBER, &json!(false), &json!(true));

    log.step("a new backup holds them");
    create(&log, &home);
    let backed = list_v(&log, &home, &[]);
    assert_addon(&log, backed.data(), BUGGRABBER, &json!(true), &json!(true));
    assert_client(
        &log,
        backed.data(),
        "retail",
        &json!(2),
        &json!(["!BugGrabber", "Details", "WeakAuras"]),
    );
}

#[test]
fn no_backup_then_a_damaged_one() {
    let log = tlog!();
    log.step("a client with addons and no WTF at all");
    let home = Home::new(&["wow"]);
    log.env(&home);
    install(&log, &home, "gh:o/WeakAuras", "5.19.2", &["WeakAuras"]);
    let bare = list_v(&log, &home, &[]);
    assert_addon(&log, bare.data(), "WeakAuras", &json!(false), &json!(false));
    assert_client(&log, bare.data(), "retail", &json!(0), &json!([]));

    log.step("settings, and no backup yet");
    Wtf::at(home.client("_retail_"))
        .saved_variables("WeakAuras", 300)
        .build();
    let fresh = list_v(&log, &home, &[]);
    assert_addon(&log, fresh.data(), "WeakAuras", &json!(false), &json!(true));
    assert_client(&log, fresh.data(), "retail", &json!(0), &json!([]));

    log.step("one backup, verified, then a byte flipped that backup verify finds");
    let id = create(&log, &home);
    let held = list_v(&log, &home, &[]);
    assert_addon(&log, held.data(), "WeakAuras", &json!(true), &json!(true));
    assert_client(
        &log,
        held.data(),
        "retail",
        &json!(1),
        &json!(["WeakAuras"]),
    );
    run(&log, &home, &["backup", "verify", &id, "-t", "retail"]).ok();
    let path = backups_dir(&home)
        .join(&id)
        .join(format!("WTF/{ACCOUNT_SV}/WeakAuras.lua"));
    let mtime = fs::metadata(&path).unwrap().modified().unwrap();
    let mut bytes = fs::read(&path).unwrap();
    bytes[0] ^= 0x20;
    fs::write(&path, bytes).unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    let verified = run(&log, &home, &["backup", "verify", &id, "-t", "retail"]);
    log.assert_eq(
        "backup verify finds it damaged",
        &verified.data()["targets"][0]["backups"][0]["integrity"],
        &json!("damaged"),
    );
    let damaged = list_v(&log, &home, &[]);
    assert_addon(
        &log,
        damaged.data(),
        "WeakAuras",
        &json!(false),
        &json!(true),
    );
    assert_client(&log, damaged.data(), "retail", &json!(0), &json!([]));
}

#[test]
fn unlistable_folders_are_unknown() {
    let log = tlog!();
    if running_as_root() {
        log.note("skipped: root lists a mode-000 folder");
        return;
    }
    log.step("retail backed up as in the scene; Classic Era backed up with its game settings");
    let home = Home::new(&["wow", "wow_classic_era"]);
    log.env(&home);
    let wtf = Wtf::at(home.client("_retail_"))
        .config_wtf("SET locale \"enUS\"\n")
        .saved_variables("WeakAuras", 400)
        .saved_variables("Details", 200)
        .build();
    install(
        &log,
        &home,
        "gh:o/WeakAuras",
        "5.19.2",
        &["WeakAuras", "WeakAurasOptions"],
    );
    install(&log, &home, "gh:o/BugGrabber", "1.0", &["!BugGrabber"]);
    create(&log, &home);
    Wtf::at(home.client("_classic_era_"))
        .config_wtf("SET locale \"enUS\"\n")
        .build();
    run(&log, &home, &["backup", "create", "-t", "era"]).ok();

    log.step("retail's backups folder cannot be listed");
    log.tree("retail", &home.client("_retail_"));
    let backups = backups_dir(&home);
    set_mode(&backups, 0o000);
    let unlistable = log.run(&home, &["list", "-v", "--json", "-vv"]);
    set_mode(&backups, 0o755);
    unlistable.ok();
    unlistable.assert_private();
    let data = unlistable.data();
    for name in ["WeakAuras", BUGGRABBER] {
        log.assert_eq(
            &format!("{name}: settings_backed_up unknown"),
            &addon_of(data, name)["settings_backed_up"],
            &Value::Null,
        );
    }
    assert_addon(&log, data, "WeakAuras", &Value::Null, &json!(true));
    assert_client(&log, data, "retail", &Value::Null, &Value::Null);
    assert_client(&log, data, "era", &json!(1), &json!([]));
    log.assert_eq(
        "the trace says why",
        &unlistable
            .stderr()
            .contains("list settings: retail: backups folder not listable (permission denied)"),
        &true,
    );

    log.step("a character's SavedVariables cannot be listed");
    let character = wtf.join("Account/FAKEACCT/FakeRealm/FakeChar/SavedVariables");
    log.tree("WTF", &wtf);
    set_mode(&character, 0o000);
    let walked = log.run(&home, &["list", "-v", "--json", "-vv"]);
    set_mode(&character, 0o755);
    walked.ok();
    walked.assert_private();
    let data = walked.data();
    assert_addon(&log, data, "WeakAuras", &json!(true), &Value::Null);
    assert_addon(&log, data, BUGGRABBER, &json!(false), &Value::Null);
    assert_client(
        &log,
        data,
        "retail",
        &json!(1),
        &json!(["Details", "WeakAuras"]),
    );
    log.assert_eq(
        "the trace says why, naming no path below WTF/",
        &(
            walked
                .stderr()
                .contains("list settings: retail: SavedVariables not listable (permission denied)"),
            walked.stderr().contains("FakeChar"),
        ),
        &(true, false),
    );
    log.assert_unchanged("WTF", &wtf);
}

#[test]
fn list_agrees_with_backup_list_and_restore() {
    let log = tlog!();
    log.step("two backups, then an addon that writes settings no backup holds");
    let (home, wtf) = scene(&log, |w| w);
    create(&log, &home);
    fs::write(
        wtf.join(format!("{ACCOUNT_SV}/!BugGrabber.lua")),
        "BugGrabberDB = {}\n",
    )
    .unwrap();
    create(&log, &home);
    install(&log, &home, "gh:o/Plater", "1.0", &["Plater"]);
    fs::write(
        wtf.join(format!("{ACCOUNT_SV}/Plater.lua")),
        "PlaterDB = {}\n",
    )
    .unwrap();
    install(&log, &home, "gh:o/Bartender4", "4.0", &["Bartender4"]);
    log.tree("WTF", &wtf);

    let listed = list_v(&log, &home, &[]);
    let backups = listing(&log, &home, &["-v"]);
    let restorable: Vec<&Value> = backups.data()["targets"][0]["backups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["restorable"] == true)
        .collect();
    let dry = |id: &str, request: &str| -> Ran {
        run(
            &log,
            &home,
            &[
                "backup",
                "restore",
                id,
                "-t",
                "retail",
                "--addon",
                request,
                "--dry-run",
            ],
        )
    };
    let files = |ran: &Ran, key: &str| ran.data()["addons"][0]["files"][key].as_u64().unwrap();

    for addon in client_in(listed.data(), "retail")["addons"]
        .as_array()
        .unwrap()
    {
        let name = addon["name"].as_str().unwrap();
        log.step(&format!(
            "{name}: list -v against backup list -v and restore"
        ));
        let named = restorable.iter().any(|b| {
            b["settings"].as_array().unwrap().iter().any(|s| {
                s["folders_from"] != "folder"
                    && s["addon"].as_str().unwrap().eq_ignore_ascii_case(name)
            })
        });
        log.assert_eq(
            &format!("{name}: settings_backed_up is whether a backup's settings name it"),
            &addon["settings_backed_up"],
            &json!(named),
        );
        // From the newest backup: put back, cleared (moved aside), or nothing to do.
        let newest = restorable[0]["id"].as_str().unwrap();
        let ran = dry(newest, name);
        match (named, addon["settings_saved"].as_bool().unwrap()) {
            (true, _) => {
                ran.ok();
                log.assert_eq(
                    &format!("{name}: its restore puts files back"),
                    &(files(&ran, "replaced") + files(&ran, "restored") > 0),
                    &true,
                );
            }
            (false, true) => {
                ran.ok();
                log.assert_eq(
                    &format!("{name}: its restore clears what is there now"),
                    &(
                        files(&ran, "replaced") + files(&ran, "restored"),
                        files(&ran, "created_since") > 0,
                    ),
                    &(0, true),
                );
            }
            (false, false) => log.assert_eq(
                &format!("{name}: nothing to restore or clear"),
                &ran.error_code(),
                &Some("not_found"),
            ),
        }
    }

    log.step("every folder backed up is put back by folder:<F> from some backup");
    let folders = client_in(listed.data(), "retail")["backed_up_folders"]
        .as_array()
        .unwrap()
        .clone();
    let union: std::collections::BTreeSet<String> = restorable
        .iter()
        .flat_map(|b| b["settings"].as_array().unwrap().clone())
        .flat_map(|s| s["folders"].as_array().unwrap().clone())
        .map(|f| f.as_str().unwrap().to_ascii_lowercase())
        .collect();
    let listed_keys: std::collections::BTreeSet<String> = folders
        .iter()
        .map(|f| f.as_str().unwrap().to_ascii_lowercase())
        .collect();
    log.assert_eq(
        "backed_up_folders: the folders of every restorable backup's settings",
        &listed_keys,
        &union,
    );
    for folder in &folders {
        let request = format!("folder:{}", folder.as_str().unwrap());
        let back = restorable.iter().any(|b| {
            let ran = dry(b["id"].as_str().unwrap(), &request);
            ran.error_code().is_none() && files(&ran, "replaced") + files(&ran, "restored") > 0
        });
        log.assert_eq(&format!("{request} puts files back"), &back, &true);
    }
    log.assert_unchanged("WTF", &wtf);
}

#[test]
fn list_v_reads_each_manifest_once_and_never_rings() {
    let log = tlog!();
    log.step("retail and Classic Era, each backed up by an older omaddons: no cache");
    let (home, _) = {
        let home = Home::new(&["wow", "wow_classic_era"]);
        log.env(&home);
        let wtf = Wtf::at(home.client("_retail_"))
            .saved_variables("WeakAuras", 400)
            .saved_variables("Details", 200)
            .build();
        install(&log, &home, "gh:o/WeakAuras", "5.19.2", &["WeakAuras"]);
        (home, wtf)
    };
    let retail = create(&log, &home);
    Wtf::at(home.client("_classic_era_"))
        .saved_variables("Questie", 100)
        .build();
    let era = run(&log, &home, &["backup", "create", "-t", "era"]);
    era.ok();
    let era = era.data()["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    fs::remove_file(cache_file(&home)).unwrap();
    let doorbell = home.env.cache().join("omaddons").join("doorbell.json");
    let rung = fs::read(&doorbell).ok();

    log.step("the first list -v reads each manifest");
    let first = list_v(&log, &home, &["-vv"]);
    for id in [&retail, &era] {
        log.assert_eq(
            &format!("{id} read from its manifest"),
            &first
                .stderr()
                .contains(&format!("backup settings: {id} read from its manifest")),
            &true,
        );
    }
    log.assert_eq(
        "the per-client line",
        &first
            .stderr()
            .contains("list settings: retail: 1 restorable backups, 2 folders backed up"),
        &true,
    );

    log.step("the second reads none");
    let second = list_v(&log, &home, &["-vv"]);
    log.assert_eq(
        "no manifest read",
        &second.stderr().contains("read from its manifest"),
        &false,
    );
    for id in [&retail, &era] {
        log.assert_eq(
            &format!("{id} from the cache"),
            &second
                .stderr()
                .contains(&format!("backup settings: {id} from the cache")),
            &true,
        );
    }
    log.assert_eq("the same answer", &second.data(), &first.data());
    log.assert_eq(
        "doorbell.json unchanged across both",
        &fs::read(&doorbell).ok(),
        &rung,
    );

    log.step("list -v -t retail keeps Classic Era's entries");
    list_v(&log, &home, &["-t", "retail"]);
    let mut both = vec![retail, era];
    both.sort();
    log.assert_eq("the cache names both backups", &cached_ids(&home), &both);
}

#[test]
fn plain_list_is_unchanged() {
    let log = tlog!();
    let (home, _) = scene(&log, |w| w);
    create(&log, &home);
    fs::remove_file(cache_file(&home)).unwrap();
    // Any command may refresh the discovery cache: one plain listing first.
    run(&log, &home, &["list"]).ok();
    let cache = home.env.cache().join("omaddons");
    log.tree("cache", &cache);

    log.step("list, without -v");
    let plain = run(&log, &home, &["list"]);
    plain.ok();
    let client = client_in(plain.data(), "retail");
    log.assert_eq(
        "no per-client key",
        &(
            client.get("restorable_backups").is_none(),
            client.get("backed_up_folders").is_none(),
        ),
        &(true, true),
    );
    for addon in client["addons"].as_array().unwrap() {
        log.assert_eq(
            &format!("{}: no per-addon key", addon["name"]),
            &(
                addon.get("settings_backed_up").is_none(),
                addon.get("settings_saved").is_none(),
            ),
            &(true, true),
        );
    }
    log.assert_unchanged("cache", &cache);
    log.assert_eq(
        "no backup_settings.json",
        &cache_file(&home).exists(),
        &false,
    );
}
