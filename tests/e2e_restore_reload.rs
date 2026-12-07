//! e2e suite: a restore never asks for a restart: no restore runs while its client does, so a whole restore, its undo and its redo report reload_required none, while an install on a running client still says restart
//!
//! `reload_required` on every path that puts settings back (omad-8c50i.57). The value
//! says what a running client needs after a change, and no restore runs while its client
//! does: `backup restore` (its dry run and `apply` too), the undo of a whole restore and
//! the undo of that are refused with `game_running`, with nothing written, whatever
//! `--while-running` says and also when `/proc` cannot be read. So each of them reports
//! `none`, and its human output names no restart. `--addon` restores were `none` already
//! and stay so, and their undo with the client running leaves the SavedVariables for
//! later (`saved_variables_deferred`). The words stay where they are true: a new addon
//! installed while the client runs still reports `restart`. Synthetic homes only.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use common::addons::toc;
use common::archives::zip_text;
use common::home::Home;
use common::tlog::{Ran, TestLog, tlog};
use common::wtf::Wtf;

/// WeakAuras's account-wide SavedVariables file, as `Wtf::saved_variables` lays it.
const WA_ACCOUNT: &str = "Account/FAKEACCT/SavedVariables/WeakAuras.lua";

/// `omaddons <args> --json`, its output private.
fn run(log: &TestLog, home: &Home, args: &[&str]) -> Ran {
    let mut argv: Vec<&str> = args.to_vec();
    argv.push("--json");
    let ran = log.run(home, &argv);
    ran.assert_private();
    ran
}

/// `omaddons <args>` as a person reads it, its output private.
fn human(log: &TestLog, home: &Home, args: &[&str]) -> Ran {
    let ran = log.run(home, args);
    ran.assert_private();
    ran
}

/// Writes a one-folder `name` at `version` as a local zip, and returns its path.
fn zip_of(home: &Home, name: &str, version: &str) -> String {
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let zip = dl.join(format!("{name}-{version}.zip"));
    let line = format!("## Version: {version}");
    let path = format!("{name}/{name}.toc");
    let text = toc("120105", &[&line]);
    fs::write(&zip, zip_text(&[(path.as_str(), text.as_str())])).unwrap();
    zip.display().to_string()
}

/// A retail client that is not running, whose `WTF/` holds `Config.wtf` and WeakAuras's
/// and Foo's settings, with WeakAuras 5.19.2 installed and one manual backup of that
/// `WTF/`: the home, its `WTF/` and the backup's id.
fn scene(log: &TestLog) -> (Home, PathBuf, String) {
    let home = Home::new(&["wow"]);
    log.env(&home);
    let wtf = Wtf::at(home.client("_retail_"))
        .config_wtf("SET locale \"enUS\"\n")
        .saved_variables("WeakAuras", 400)
        .saved_variables("Foo", 200)
        .build();
    let zip = zip_of(&home, "WeakAuras", "5.19.2");
    run(
        log,
        &home,
        &["install", "gh:o/WeakAuras", "--file", &zip, "-t", "retail"],
    )
    .ok();
    let created = run(log, &home, &["backup", "create", "-t", "retail"]);
    created.ok();
    let id = created.data()["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    (home, wtf, id)
}

/// A play session since the last change: WeakAuras's settings and the game's own options
/// rewritten, each marked `mark` so no two sessions leave the same bytes.
fn play(wtf: &Path, mark: &str) {
    fs::write(
        wtf.join(WA_ACCOUNT),
        format!("WeakAurasDB = {{ played = \"{mark}\" }}\n"),
    )
    .unwrap();
    fs::write(wtf.join("Config.wtf"), format!("SET played \"{mark}\"\n")).unwrap();
}

/// The transaction `ran` committed.
fn tx_of(ran: &Ran) -> String {
    ran.data()["tx"]
        .as_str()
        .unwrap_or_else(|| panic!("no tx: {:#}", ran.envelope()))
        .to_owned()
}

/// `value` (a `reload_required`) is `none`, recorded under `label`.
fn assert_none(log: &TestLog, label: &str, value: &Value) {
    log.assert_eq(label, value, &json!("none"));
}

/// `ran`'s human output names no restart and no reload, recorded under `label`.
fn assert_no_restart_said(log: &TestLog, label: &str, ran: &Ran) {
    let said: Vec<&str> = ["restart", "/reload"]
        .into_iter()
        .filter(|word| ran.stdout().contains(word) || ran.stderr().contains(word))
        .collect();
    log.assert_eq(label, &said, &Vec::new());
}

/// What a refused restore could leave behind: the client's stage and the in-flight locks.
fn leftovers(home: &Home) -> Vec<PathBuf> {
    [
        home.client("_retail_").join("Interface/.omaddons/stage"),
        home.state().join("inflight"),
    ]
    .iter()
    .flat_map(|dir| {
        fs::read_dir(dir)
            .map(|listing| listing.map(|e| e.unwrap().path()).collect::<Vec<_>>())
            .unwrap_or_default()
    })
    .collect()
}

#[test]
fn whole_restore_reports_no_restart() {
    let log = tlog!();
    let (home, wtf, id) = scene(&log);

    log.step("dry run");
    play(&wtf, "before the preview");
    let preview = run(
        &log,
        &home,
        &["backup", "restore", &id, "-t", "retail", "--dry-run"],
    );
    preview.ok();
    assert_none(
        &log,
        "the preview's reload_required",
        &preview.data()["reload_required"],
    );
    let plan = preview.data()["plan_id"].as_str().unwrap().to_owned();

    // The preview's plan first: a restore in between would make it stale.
    log.step("apply");
    let applied = run(&log, &home, &["apply", &plan]);
    applied.ok();
    log.assert_eq(
        "apply committed the restore",
        &applied.data()["outcomes"][0]["status"],
        &json!("committed"),
    );
    assert_none(
        &log,
        "the applied restore's reload_required",
        &applied.data()["result"]["reload_required"],
    );

    log.step("restore");
    play(&wtf, "before the restore");
    let restored = run(&log, &home, &["backup", "restore", &id, "-t", "retail"]);
    restored.ok();
    log.assert_eq("a whole restore", &restored.data()["mode"], &json!("whole"));
    assert_none(
        &log,
        "the restore's reload_required",
        &restored.data()["reload_required"],
    );
    log.assert_eq(
        "no reload_required warning",
        &restored
            .warnings()
            .iter()
            .any(|code| code == "reload_required"),
        &false,
    );

    log.step("restore, as a person reads it");
    play(&wtf, "before the restore a person reads");
    let said = human(&log, &home, &["backup", "restore", &id, "-t", "retail"]);
    said.ok();
    log.assert_eq(
        "the restore said what it did",
        &said.stdout().contains("retail: restored WTF/ from backup"),
        &true,
    );
    assert_no_restart_said(&log, "the restore's words name no restart", &said);
}

#[test]
fn undo_and_redo_of_a_whole_restore_report_no_restart() {
    let log = tlog!();
    let (home, wtf, id) = scene(&log);

    log.step("restore");
    play(&wtf, "before the restore");
    let restored = run(&log, &home, &["backup", "restore", &id, "-t", "retail"]);
    restored.ok();
    let restore = tx_of(&restored);

    log.step("undo dry run");
    let preview = run(&log, &home, &["undo", &restore, "--dry-run"]);
    preview.ok();
    assert_none(
        &log,
        "the undo's preview's reload_required",
        &preview.data()["reload_required"],
    );

    log.step("undo");
    let undone = run(&log, &home, &["undo", &restore]);
    undone.ok();
    assert_none(
        &log,
        "the undo's reload_required",
        &undone.data()["reload_required"],
    );
    let undo = tx_of(&undone);

    log.step("redo");
    let redone = run(&log, &home, &["undo", &undo]);
    redone.ok();
    assert_none(
        &log,
        "the redo's reload_required",
        &redone.data()["reload_required"],
    );
    let redo_run = redone.data()["run"].as_str().unwrap().to_owned();

    log.step("undo --run");
    let by_run = run(&log, &home, &["undo", "--run", &redo_run]);
    by_run.ok();
    assert_none(
        &log,
        "undo --run's reload_required",
        &by_run.data()["reload_required"],
    );
    let last = tx_of(&by_run);

    log.step("undo, as a person reads it");
    let said = human(&log, &home, &["undo", &last]);
    said.ok();
    log.assert_eq(
        "the undo's last line names its tx and its own undo",
        &said.stdout().contains("undo this: omaddons undo "),
        &true,
    );
    assert_no_restart_said(&log, "the undo's words name no restart", &said);
}

#[test]
fn addon_restore_and_its_undo_report_none() {
    let log = tlog!();
    let (home, wtf, id) = scene(&log);
    play(&wtf, "before the restore");

    log.step("restore --addon");
    let restored = run(
        &log,
        &home,
        &[
            "backup",
            "restore",
            &id,
            "--addon",
            "WeakAuras",
            "-t",
            "retail",
        ],
    );
    restored.ok();
    log.assert_eq(
        "one addon's settings",
        &restored.data()["mode"],
        &json!("addons"),
    );
    assert_none(
        &log,
        "the --addon restore's reload_required",
        &restored.data()["reload_required"],
    );

    log.step("undo");
    let undone = run(&log, &home, &["undo", &tx_of(&restored)]);
    undone.ok();
    assert_none(
        &log,
        "its undo's reload_required",
        &undone.data()["reload_required"],
    );
}

#[test]
fn every_restore_path_is_refused_while_the_client_runs() {
    let log = tlog!();
    let (mut home, wtf, id) = scene(&log);

    log.step("restore, while nothing runs");
    play(&wtf, "before the restore");
    let restored = run(&log, &home, &["backup", "restore", &id, "-t", "retail"]);
    restored.ok();
    let restore = tx_of(&restored);
    play(&wtf, "since the restore");
    log.tree("WTF", &wtf);

    let paths: [(&str, Vec<&str>); 6] = [
        ("backup restore", vec!["backup", "restore", &id]),
        (
            "backup restore --while-running",
            vec!["backup", "restore", &id, "--while-running"],
        ),
        (
            "backup restore --dry-run",
            vec!["backup", "restore", &id, "--dry-run"],
        ),
        (
            "backup restore --addon",
            vec!["backup", "restore", &id, "--addon", "WeakAuras"],
        ),
        ("undo of the whole restore", vec!["undo", &restore]),
        (
            "undo of the whole restore --dry-run",
            vec!["undo", &restore, "--dry-run"],
        ),
    ];
    for running in ["the client runs", "whether it runs cannot be told"] {
        if running == "the client runs" {
            home.retail_running();
        } else {
            home.running_unknown();
        }
        for (name, args) in &paths {
            log.step(&format!("{name}, while {running}"));
            let mut argv = args.clone();
            argv.extend(["-t", "retail"]);
            let refused = run(&log, &home, &argv);
            refused.fails(4, "game_running");
            log.assert_eq(
                "refused for the SavedVariables it would write",
                &refused.envelope()["error"]["details"]["reason"],
                &json!("saved_variables"),
            );
            log.assert_unchanged("WTF", &wtf);
            log.assert_eq("nothing left behind", &leftovers(&home), &Vec::new());
        }
    }
}

#[test]
fn undo_of_an_addon_restore_while_running_defers_and_reports_none() {
    let log = tlog!();
    let (mut home, wtf, id) = scene(&log);

    log.step("restore --addon, while nothing runs");
    play(&wtf, "before the restore");
    let restored = run(
        &log,
        &home,
        &[
            "backup",
            "restore",
            &id,
            "--addon",
            "WeakAuras",
            "-t",
            "retail",
        ],
    );
    restored.ok();
    let restore = tx_of(&restored);
    let settings = fs::read(wtf.join(WA_ACCOUNT)).unwrap();

    log.step("undo, while the client runs");
    home.retail_running();
    let undone = run(&log, &home, &["undo", &restore]);
    undone.ok();
    log.assert_eq(
        "the SavedVariables restore waits for the game to exit",
        &undone
            .warnings()
            .iter()
            .any(|code| code == "saved_variables_deferred"),
        &true,
    );
    assert_none(
        &log,
        "the deferred undo's reload_required",
        &undone.data()["reload_required"],
    );
    log.assert_eq(
        "the settings the restore put back are untouched",
        &fs::read(wtf.join(WA_ACCOUNT)).unwrap(),
        &settings,
    );
}

/// The kept behaviour, pinned beside the change: where a client does run, a change that
/// it sees only after a restart still says so.
#[test]
fn an_install_on_a_running_client_still_says_restart() {
    let log = tlog!();
    let (mut home, _wtf, _id) = scene(&log);
    let zip = zip_of(&home, "Bar", "2.1.0");

    log.step("install, while the client runs");
    home.retail_running();
    let installed = run(
        &log,
        &home,
        &["install", "gh:o/Bar", "--file", &zip, "-t", "retail"],
    );
    installed.ok();
    log.assert_eq(
        "a new folder is seen only after a restart",
        &installed.data()["reload_required"],
        &json!("restart"),
    );
    let fixes: Vec<&Value> = installed.envelope()["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|warning| warning["code"] == "reload_required")
        .map(|warning| &warning["fix"])
        .collect();
    log.assert_eq(
        "the reload_required warning's fix",
        &fixes,
        &vec![&json!("restart the game client")],
    );

    log.step("install, as a person reads it");
    let zip = zip_of(&home, "Baz", "1.0.0");
    let said = human(
        &log,
        &home,
        &["install", "gh:o/Baz", "--file", &zip, "-t", "retail"],
    );
    said.ok();
    log.assert_eq(
        "the install's words still name the restart",
        &said.stdout().contains("restart the game client"),
        &true,
    );
}
