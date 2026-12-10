//! `omaddons list` end to end: the binary over a synthetic home with registered
//! targets and records written as install will write them.
//! e2e suite: `list`'s update entry names the release its status was judged on, as `update`'s approval does.

use crate::common;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use common::addons::{addon_folder, toc};
use common::env::TestEnv;
use common::trees::{BattlenetRoot, CustomRoot, Prefix, tree_hash};
use omaddons::discover::registry::{LockedRegistry, reconcile};
use omaddons::discover::{DiscoveryInput, discover};
use omaddons::fsx::{GlobalLock, ScopeTable, WriteSession, Writer};
use omaddons::model::TargetKey;
use omaddons::rules::RulesTable;
use omaddons::state::paths::Paths;
use omaddons::state::records::TargetRecord;
use omaddons::state::registry::load_registry;
use serde_json::Value;
use support::{list, retail};

#[cfg(test)]
mod support {
    use super::*;
    use omaddons::model::{
        AddonReason, AddonRecord, AddonState, Channel, FolderName, VersionConfidence,
    };

    pub fn paths(env: &TestEnv) -> Paths {
        Paths::with_roots(env.home(), env.config(), env.state(), env.cache())
    }

    /// Registers every discovered target; returns id → key.
    pub fn register_all(env: &TestEnv) -> Vec<(String, TargetKey)> {
        let paths = paths(env);
        let table = RulesTable::builtin();
        let input = DiscoveryInput {
            home: env.home(),
            ..DiscoveryInput::default()
        };
        let found = discover(&input, &table);
        let resolved = reconcile(&load_registry(&paths).unwrap().value, &found.targets);
        let lock = GlobalLock::acquire(&paths, "test").unwrap();
        let dirs: Vec<_> = resolved
            .targets
            .iter()
            .map(|t| t.target.client_dir.clone())
            .collect();
        let scopes = ScopeTable::new(&paths, &dirs, None).unwrap();
        let mut s = WriteSession::untracked(Writer::Mutating, &scopes, "test");
        let mut registry = LockedRegistry::load(&lock, &paths).unwrap();
        resolved
            .targets
            .iter()
            .map(|t| {
                (
                    t.target.id.clone(),
                    registry.ensure_registered(&mut s, t).unwrap(),
                )
            })
            .collect()
    }

    /// Writes `<state>/omaddons/targets/<key>.json` with addons (name, version, ref,
    /// folders).
    pub fn write_record(env: &TestEnv, key: TargetKey, addons: &[(&str, &str, &str, &[&str])]) {
        let mut record = TargetRecord::empty(key);
        for (name, version, source, folders) in addons {
            record.addons.insert(
                TargetRecord::addon_key(name),
                AddonRecord {
                    r#ref: source.parse().unwrap(),
                    name: (*name).into(),
                    version: (*version).into(),
                    version_confidence: VersionConfidence::Release,
                    release_id: None,
                    channel: Channel::Stable,
                    pinned: false,
                    reason: AddonReason::Explicit,
                    required_by: vec![],
                    folders: folders
                        .iter()
                        .map(|f| FolderName::new(f).unwrap())
                        .collect(),
                    state: AddonState::Ok,
                    installed_at: "2026-10-14T21:00:00Z".parse().unwrap(),
                    tx_id: "01JB8Q2VA00000000000000000".parse().unwrap(),
                    blob_sha256: None,
                    revision: None,
                    left_out: Vec::new(),
                    any_flavor: false,
                    skipped_releases: Vec::new(),
                },
            );
        }
        let path = paths(env).target_record(&key);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, omaddons::state::store::encode(&record).unwrap()).unwrap();
    }

    /// Runs `omaddons list <args> --json` and returns (exit code, envelope).
    pub fn list(env: &TestEnv, args: &[&str]) -> (i32, Value) {
        let output = env
            .command()
            .arg("list")
            .args(args)
            .arg("--json")
            .output()
            .unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert_eq!(stdout.lines().count(), 1, "one envelope\n{stdout}");
        (
            output.status.code().unwrap(),
            serde_json::from_str(&stdout).unwrap(),
        )
    }

    /// A retail target with WeakAuras (two folders) and Details installed, one
    /// unmanaged folder and one linked folder; returns its AddOns dir.
    pub fn retail(env: &TestEnv) -> std::path::PathBuf {
        let prefix = Prefix::new(env, "battlenet");
        let root = BattlenetRoot::at(prefix.wow_root()).product("wow").build();
        let addons = root.join("_retail_/Interface/AddOns");
        let t = toc("120105", &["## Title: X"]);
        addon_folder(&addons, "WeakAuras", &[("WeakAuras.toc", &t)], &[]);
        addon_folder(
            &addons,
            "WeakAurasOptions",
            &[("WeakAurasOptions.toc", &t)],
            &[],
        );
        addon_folder(&addons, "Details", &[("Details.toc", &t)], &[]);
        addon_folder(
            &addons,
            "OldAddon",
            &[(
                "OldAddon.toc",
                &toc("120000", &["## Title: Old Addon", "## Version: 0.9"]),
            )],
            &[],
        );
        let working_copy = env.root().join("dev/MyAddon");
        addon_folder(&working_copy, "", &[], &[]);
        symlink(&working_copy, addons.join("MyAddon")).unwrap();
        let keys = register_all(env);
        write_record(
            env,
            keys[0].1,
            &[
                (
                    "WeakAuras",
                    "5.19.10",
                    "gh:WeakAuras/WeakAuras2",
                    &["WeakAuras", "WeakAurasOptions"],
                ),
                (
                    "Details",
                    "2.3.1",
                    "gh:Tercioo/Details-Damage-Meter",
                    &["Details"],
                ),
            ],
        );
        addons
    }
}

fn target<'a>(envelope: &'a Value, id: &str) -> &'a Value {
    envelope["data"]["targets"]
        .as_array()
        .and_then(|ts| ts.iter().find(|t| t["id"] == id))
        .unwrap_or(&Value::Null)
}

#[test]
fn managed_addons_and_counts() {
    let env = TestEnv::new();
    retail(&env);
    let (code, envelope) = list(&env, &[]);
    assert_eq!(code, 0, "{envelope}");
    let t = target(&envelope, "retail");
    let names: Vec<&str> = t["addons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Details", "WeakAuras"], "sorted by name");
    let wa = &t["addons"][1];
    assert_eq!(
        (&wa["version"], &wa["ref"], &wa["channel"]),
        (
            &Value::from("5.19.10"),
            &Value::from("gh:WeakAuras/WeakAuras2"),
            &Value::from("stable")
        )
    );
    assert_eq!(wa["folders"], 2);
    assert_eq!(
        t["counts"],
        serde_json::json!({"managed": 3, "unmanaged": 1, "shared": 0, "protected": 0, "linked": 1, "invalid": 0, "ignored": 0})
    );
    assert!(t["unmanaged"].is_null() && t["protected"].is_null());
    assert!(t["key"].is_string());
}

#[test]
fn unmanaged_folders_carry_their_toc() {
    let env = TestEnv::new();
    retail(&env);
    let (_, envelope) = list(&env, &["--unmanaged"]);
    let unmanaged = target(&envelope, "retail")["unmanaged"]
        .as_array()
        .unwrap()
        .clone();
    let old = unmanaged
        .iter()
        .find(|f| f["folder"] == "OldAddon")
        .unwrap();
    assert_eq!(
        (
            &old["class"],
            &old["title"],
            &old["version"],
            &old["interface"],
            &old["verdict"]
        ),
        (
            &Value::from("unmanaged"),
            &Value::from("Old Addon"),
            &Value::from("0.9"),
            &Value::from(120_000),
            &Value::from("out_of_date")
        )
    );
    let linked = unmanaged.iter().find(|f| f["folder"] == "MyAddon").unwrap();
    assert_eq!(linked["class"], "linked");
    assert!(linked["verdict"].is_null(), "links are never read");
}

/// Retail 12.0 and later load no Mainline TOC below 120000, whatever the player
/// enables: such a folder on disk does not load, and nothing suggests enabling
/// out-of-date addons for it.
#[test]
fn an_unmanaged_folder_below_the_client_floor_does_not_load() {
    let env = TestEnv::new();
    let addons = retail(&env);
    addon_folder(
        &addons,
        "Ancient",
        &[("Ancient.toc", &toc("110207", &["## Title: Ancient"]))],
        &[],
    );
    let (code, envelope) = list(&env, &["--unmanaged"]);
    assert_eq!(code, 0, "{envelope}");
    let ancient = target(&envelope, "retail")["unmanaged"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["folder"] == "Ancient")
        .cloned()
        .unwrap();
    assert_eq!(ancient["verdict"], "wrong_flavor", "{ancient}");
    assert!(
        !envelope.to_string().contains("Load out of date"),
        "{envelope}"
    );
    let human = env
        .command()
        .args(["list", "--unmanaged"])
        .output()
        .unwrap();
    let text = String::from_utf8(human.stdout).unwrap();
    assert!(
        text.lines()
            .any(|l| l.contains("Ancient") && l.contains("wrong_flavor")),
        "{text}"
    );
}

/// omad-take-over-follow-ups-hh9z7.3: `--unmanaged` gives the addons a client's unmanaged
/// folders make, grouped offline as a take-over would group them: a catalog entry's
/// folders, then those a TOC identifies, then those nothing identifies. Linked and
/// invalid folders, and a managed addon's leftovers, are only in the per-folder list.
#[test]
fn unmanaged_folders_are_grouped_into_the_addons_they_make() {
    let env = TestEnv::new();
    let addons = retail(&env);
    let folder = |name: &str, lines: &[&str]| {
        addon_folder(
            &addons,
            name,
            &[(&format!("{name}.toc"), &toc("120105", lines))],
            &[],
        );
    };
    // The catalog's DBM, whose name outranks its folders' titles.
    folder("DBM-Core", &["## Title: Deadly Boss Mods Core"]);
    folder("DBM-StatusBarTimers", &[]);
    // The catalog's Plater, whose TOC names another addon: the catalog wins.
    folder("Plater", &["## X-Website: https://github.com/o/not-plater"]);
    // Identified by its TOC, its options joining it by their dependency.
    folder(
        "MyMod",
        &[
            "## Title: |cff00ff00My|r Mod",
            "## X-Website: https://github.com/o/mymod",
        ],
    );
    folder("MyMod_Options", &["## Dependencies: MyMod"]);
    // Identified by nothing: one addon of two folders, and one alone.
    folder("Loose", &["## Title: Loose Ends"]);
    folder("Loose_Config", &["## Dependencies: Loose"]);
    // Leftovers: the catalog's WeakAuras and the Details this TOC names are managed here.
    folder("WeakAurasTemplates", &[]);
    folder(
        "DetailsCopy",
        &["## X-Website: https://github.com/tercioo/details-damage-meter"],
    );
    // A name no addon folder can have: an invalid folder.
    fs::create_dir_all(addons.join("Not\\AnAddon")).unwrap();

    let (code, envelope) = list(&env, &["--unmanaged"]);
    assert_eq!(code, 0, "{envelope}");
    let t = target(&envelope, "retail");
    let entry = |name: &str, folders: &[&str], source: Option<&str>, ignored: bool| {
        serde_json::json!({
            "name": name,
            "folders": folders,
            "ref": source,
            "identified": source.is_some(),
            "ignored": ignored,
        })
    };
    let expected = |ignored: bool| {
        serde_json::json!([
            entry(
                "DBM",
                &["DBM-Core", "DBM-StatusBarTimers"],
                Some("gh:DeadlyBossMods/DeadlyBossMods"),
                false
            ),
            entry("Loose Ends", &["Loose", "Loose_Config"], None, false),
            entry(
                "My Mod",
                &["MyMod", "MyMod_Options"],
                Some("gh:o/mymod"),
                ignored
            ),
            entry("Old Addon", &["OldAddon"], None, false),
            entry(
                "Plater",
                &["Plater"],
                Some("gh:Tercioo/Plater-Nameplates"),
                false
            ),
        ])
    };
    assert_eq!(t["unmanaged_addons"], expected(false), "{t}");
    let listed = |t: &Value| -> Vec<String> {
        t["unmanaged"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["folder"].as_str().unwrap().to_owned())
            .collect()
    };
    for only_listed in [
        "WeakAurasTemplates",
        "DetailsCopy",
        "MyAddon",
        "Not\\AnAddon",
    ] {
        assert!(
            listed(t).contains(&only_listed.to_owned()),
            "{only_listed}: {t}"
        );
    }

    // `status` counts the same addons.
    let adoptable_addons = || {
        let output = env
            .command()
            .args(["status", "--cached", "--json"])
            .output()
            .unwrap();
        let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
        target(&envelope, "retail")["adoptable_addons"].clone()
    };
    assert_eq!(adoptable_addons(), 3);

    // Left alone by one of its folders: the addon and both its folders.
    let ignore = env
        .command()
        .args(["ignore", "MyMod_Options", "-t", "retail", "--json"])
        .output()
        .unwrap();
    assert!(ignore.status.success(), "{ignore:?}");
    let (_, envelope) = list(&env, &["--unmanaged"]);
    let t = target(&envelope, "retail");
    assert_eq!(t["unmanaged_addons"], expected(true), "{t}");
    let left_alone: Vec<&Value> = t["unmanaged"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["ignored"] == true)
        .map(|f| &f["folder"])
        .collect();
    assert_eq!(left_alone, ["MyMod", "MyMod_Options"], "{t}");
    assert_eq!(adoptable_addons(), 2);

    // Only on request.
    for args in [&[][..], &["-v"][..]] {
        let (_, envelope) = list(&env, args);
        let t = target(&envelope, "retail");
        assert!(t["unmanaged_addons"].is_null(), "{args:?}: {t}");
    }
}

#[test]
fn protected_folders_on_a_private_server_client() {
    let env = TestEnv::new();
    let root = CustomRoot::at(env.home().join("Games/wotlk"))
        .blizzard_folders(23)
        .build();
    fs::create_dir_all(root.join("Interface/AddOns/blizzard_custom")).unwrap();
    let (code, envelope) = list(&env, &["--protected"]);
    assert_eq!(code, 0);
    let t = target(&envelope, "wotlk");
    assert_eq!(t["protected"].as_array().unwrap().len(), 24, "{t}");
    assert_eq!(t["counts"]["protected"], 24);
    assert!(t["key"].is_null(), "unregistered targets are listed too");
}

#[test]
fn duplicates_and_missing_folders() {
    let env = TestEnv::new();
    let addons = retail(&env);
    addon_folder(&addons, "Foo", &[], &[]);
    addon_folder(&addons, "foo", &[], &[]);
    fs::remove_dir_all(addons.join("WeakAurasOptions")).unwrap();
    let (_, envelope) = list(&env, &["--unmanaged"]);
    let t = target(&envelope, "retail");
    let foos: Vec<&Value> = t["unmanaged"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["folder"].as_str().unwrap().eq_ignore_ascii_case("foo"))
        .collect();
    assert_eq!(foos.len(), 2);
    assert!(foos.iter().all(|f| f["case_duplicate"] == true));
    let wa = t["addons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "WeakAuras")
        .unwrap();
    assert_eq!(
        wa["missing_folders"],
        serde_json::json!(["WeakAurasOptions"])
    );
}

#[test]
fn verbose_lists_folders_and_paths() {
    let env = TestEnv::new();
    retail(&env);
    let output = env
        .command()
        .args(["list", "--json", "-v"])
        .output()
        .unwrap();
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    let t = target(&envelope, "retail");
    assert!(t["client_dir"].as_str().unwrap().ends_with("_retail_"));
    let wa = t["addons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "WeakAuras")
        .unwrap();
    assert_eq!(
        wa["folders"],
        serde_json::json!(["WeakAuras", "WeakAurasOptions"])
    );
    assert_eq!(wa["folder_tocs"][0]["verdict"], "compatible");
    // omad-8c50i.73: no backup and no `WTF/`, so nothing backed up and nothing saved.
    assert_eq!(
        (
            &t["restorable_backups"],
            &t["backed_up_folders"],
            &wa["settings_backed_up"],
            &wa["settings_saved"]
        ),
        (
            &serde_json::json!(0),
            &serde_json::json!([]),
            &serde_json::json!(false),
            &serde_json::json!(false)
        )
    );
    let plain = env.command().args(["list", "--json"]).output().unwrap();
    let plain: Value = serde_json::from_slice(&plain.stdout).unwrap();
    let t = target(&plain, "retail");
    let wa = t["addons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "WeakAuras")
        .unwrap();
    for (key, holder) in [
        ("restorable_backups", t),
        ("backed_up_folders", t),
        ("settings_backed_up", wa),
        ("settings_saved", wa),
    ] {
        assert!(holder.get(key).is_none(), "{key} without -v: {holder:#}");
    }

    let human = env.command().arg("list").output().unwrap();
    let text = String::from_utf8(human.stdout).unwrap();
    assert!(
        text.starts_with("retail (12.1.5.70391, mainline)\n"),
        "{text}"
    );
    assert!(
        text.contains("WeakAuras")
            && text.contains("2 addons in 3 folders · 1 unmanaged · 0 protected · 1 linked folder"),
        "{text}"
    );
}

#[test]
/// Only the derived discovery cache may be written (any command may refresh it); state,
/// config and client dirs are untouched.
fn list_writes_nothing() {
    let env = TestEnv::new();
    retail(&env);
    let hashes = || {
        (
            tree_hash(&env.home()),
            tree_hash(&env.state()),
            tree_hash(&env.config()),
        )
    };
    let before = hashes();
    for args in [&[][..], &["--unmanaged", "--protected"][..], &["-v"][..]] {
        assert_eq!(list(&env, args).0, 0);
    }
    assert_eq!(hashes(), before, "state, config and client dirs unchanged");
    assert!(!Path::new(&env.state().join("omaddons/net.log")).exists());
    assert!(
        env.cache().join("omaddons/discovery.json").is_file(),
        "the cache is derived data"
    );
}

#[test]
/// A leftover journal is reported, never recovered, by a read command.
fn a_pending_journal_is_reported_not_recovered() {
    let env = TestEnv::new();
    retail(&env);
    let tx = omaddons::model::TxId::new();
    let journal = support::paths(&env).journal(&tx);
    fs::create_dir_all(journal.parent().unwrap()).unwrap();
    fs::write(&journal, "{\"type\":\"swapped\"}\n").unwrap();
    let before = tree_hash(&env.state());
    let (code, envelope) = list(&env, &[]);
    assert_eq!(code, 0);
    let warnings = envelope["warnings"].as_array().unwrap();
    let pending = warnings.iter().find(|w| w["code"] == "journal_pending");
    assert!(pending.is_some(), "{warnings:?}");
    let pending = pending.unwrap();
    let message = pending["message"].as_str().unwrap();
    assert!(message.contains(&tx.to_string()), "{message}");
    // A `swapped` line without a `prepared` one is a journal no build can tell the
    // story of (M3-D45): left for manual repair, never taken for "nothing ran".
    assert!(message.contains("journal_unreadable"), "{message}");
    // Its fix is the doctor's explanation of that state (M4-D53); no `-t`: no target
    // reads from a journal without its `prepared` line.
    assert_eq!(
        pending["fix_argv"],
        serde_json::json!([
            "omaddons",
            "doctor",
            "explain",
            "fm-concurrency_primitives-journal-unreadable"
        ])
    );
    assert!(journal.exists(), "readers never recover");
    assert_eq!(tree_hash(&env.state()), before);
}

#[test]
fn an_unknown_target_is_not_found() {
    let env = TestEnv::new();
    retail(&env);
    let (code, envelope) = list(&env, &["-t", "nowhere"]);
    assert_eq!(code, 3);
    assert_eq!(envelope["error"]["code"], "target_not_found");
    assert_eq!(
        envelope["error"]["fix_argv"],
        serde_json::json!(["omaddons", "targets"])
    );
    let (code, envelope) = list(&env, &["-t", "retail"]);
    assert_eq!(
        (code, envelope["data"]["targets"].as_array().map(Vec::len)),
        (0, Some(1))
    );
}

/// `list`'s update entry (`latest`) names the release its status was judged on in the
/// vocabulary `update`'s approval uses (M4-D28), so the widget can compare an Updates
/// row with a plan field by field; an addon with no release to name carries `null`s.
#[test]
fn latest_carries_the_release_identity_the_plan_reports() {
    use common::home::Home;
    use common::tlog::tlog;
    use serde_json::json;

    const FOO: &str = "https://github.com/o/foo";
    const FLAVORS: &[(&str, u32)] = &[("mainline", 120_105)];
    let foo = |version: &'static str| {
        [(
            "Foo.zip",
            FLAVORS,
            vec![(
                "Foo/Foo.toc",
                if version == "v1" {
                    "## Interface: 120105\n## Version: v1\n"
                } else {
                    "## Interface: 120105\n## Version: v2\n"
                },
            )],
        )]
    };
    let log = tlog!();
    let run = |home: &Home, args: &[&str]| {
        let mut argv = args.to_vec();
        argv.push("--json");
        let ran = log.run(home, &argv);
        ran.ok();
        ran
    };
    let foo_of = |listed: &Value| -> Value {
        listed["targets"][0]["addons"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|a| a["name"] == "Foo")
            .cloned()
            .unwrap_or(Value::Null)
    };

    log.step("install v1");
    let mut home = Home::new(&["wow"]);
    log.env(&home);

    log.step("publish v2 and check");
    home.installed_behind(FOO, ("v1", &foo("v1")), ("v2", &foo("v2")), &["retail"]);
    run(&home, &["outdated"]);

    log.step("list");
    let listed = run(&home, &["list", "-t", "retail"]);
    let entry = foo_of(listed.data());
    let mut latest = entry["latest"].clone();
    // RG-50: when this machine first saw v2, which the release memo keeps.
    let first_seen = latest
        .as_object_mut()
        .and_then(|l| l.remove("first_seen_at"))
        .unwrap_or_default();
    let memo: Value = serde_json::from_slice(&fs::read(home.memo()).unwrap()).unwrap();
    let seen = memo["entries"]["gh:o/foo|stable"]["seen_releases"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|s| s["release"]["tag"] == "v2")
        .map(|s| s["first_seen_at"].clone())
        .unwrap_or_default();
    log.assert_eq("first seen, as the memo has it", &first_seen, &seen);
    assert!(first_seen.is_string(), "{first_seen}");
    // RG-53: first seen just now, an automatic update takes it six hours later.
    let eligible = latest
        .as_object_mut()
        .and_then(|l| l.remove("auto_eligible_at"))
        .unwrap_or_default();
    let at = |v: &Value| v.as_str().unwrap().parse::<jiff::Timestamp>().unwrap();
    log.assert_eq(
        "an automatic update's time",
        &at(&eligible),
        &(at(&first_seen) + jiff::SignedDuration::from_hours(6)),
    );
    log.assert_eq(
        "Foo's latest",
        &latest,
        &json!({
            "version": "v2",
            "status": "update_available",
            "source": "github",
            "release_id": "gh:o/foo@v2",
            // GitHub numbers no revisions.
            "revision": null,
            "asset": "Foo.zip",
            // GitHub's keyless path (`release.json`) carries no date.
            "published_at": null,
        }),
    );

    log.step("outdated");
    let outdated = run(&home, &["outdated", "-t", "retail"]);
    let release = outdated.data()["targets"][0]["items"][0]["latest"].clone();
    log.json("outdated's release", &release);
    log.assert_eq(
        "the same release id",
        &release["release_id"],
        &latest["release_id"],
    );
    log.assert_eq(
        "no asset on outdated's wire",
        &release.get("asset").is_some(),
        &false,
    );
    log.assert_eq(
        "outdated names the same first sight",
        &release["first_seen_at"],
        &first_seen,
    );

    log.step("preview");
    let preview = run(&home, &["update", "foo", "-t", "retail", "--dry-run"]);
    let selected = preview.data()["approval"]["selection"][0].clone();
    let pick = |v: &Value, keys: &[&str]| -> Value {
        keys.iter()
            .map(|k| ((*k).to_owned(), v[*k].clone()))
            .collect()
    };
    log.json(
        "parity",
        &json!({"list": latest, "approval": selected, "list_version": entry["version"]}),
    );
    log.assert_eq(
        "the approval names the same release",
        &pick(&selected, &["source", "release_id", "asset", "to_version"]),
        &json!({
            "source": latest["source"],
            "release_id": latest["release_id"],
            "asset": latest["asset"],
            "to_version": latest["version"],
        }),
    );
    log.assert_eq(
        "from the installed version, on the listed client",
        &pick(&selected, &["from_version", "target_key"]),
        &json!({
            "from_version": entry["version"],
            "target_key": listed.data()["targets"][0]["key"],
        }),
    );

    log.step("a static addon");
    let zip = home.env.root().join("Bar.zip");
    fs::write(
        &zip,
        common::archives::zip_text(&[("Bar/Bar.toc", "## Interface: 120105\n")]),
    )
    .unwrap();
    run(
        &home,
        &[
            "install",
            &format!("file:{}", zip.display()),
            "-t",
            "retail",
        ],
    );
    let listed = run(&home, &["list", "-t", "retail"]);
    let bar = listed.data()["targets"][0]["addons"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["name"] == "Bar")
        .map(|a| a["latest"].clone())
        .unwrap_or(Value::Null);
    log.assert_eq(
        "Bar's latest",
        &bar,
        &json!({"version": null, "status": "static", "source": null, "release_id": null,
            "revision": null, "asset": null, "published_at": null, "first_seen_at": null,
            "auto_eligible_at": null}),
    );

    log.step("never checked");
    let mut other = Home::new(&["wow"]);
    log.env(&other);
    other.installed_behind(FOO, ("v1", &foo("v1")), ("v2", &foo("v2")), &["retail"]);
    other.seed_memo(&omaddons::state::memo::ReleaseMemo::default());
    let listed = run(&other, &["list", "-t", "retail"]);
    log.assert_eq(
        "Foo's latest, never checked",
        &foo_of(listed.data())["latest"],
        &json!({"version": null, "status": "unchecked", "source": null, "release_id": null,
            "revision": null, "asset": null, "published_at": null, "first_seen_at": null,
            "auto_eligible_at": null}),
    );
}
