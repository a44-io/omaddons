//! e2e suite: the errors ledger's light read around every change (RG-12)
//!
//! Design 7.1.8: every command that may move code or put settings back looks at the
//! client's BugGrabber files before the engine call and records what it saw after it,
//! with a change mark naming the run. A dry run and a request made only of record edits
//! leave the ledger byte for byte; an evidence lock another process holds costs the
//! change its mark and never fails or noticeably delays it; a restore ends the lifetime
//! of the databases it replaced, and a look made inside its commit window, a change's
//! or `errors`', stands for neither lifetime (omad-hceya). The tables of the pure parts
//! are unit tests in `src/app/errors_ledger.rs`; RG-13 proves the ledger end to end.
#![cfg(test)]

use crate::common;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use common::buggrabber::{BugDb, BugEntry, NOW, TimeKind, Writer, stack_era_c, write_files};
use common::engine::Scene;
use common::pause::Pause;
use common::tlog::{Running, TestLog};
use omaddons::errors::ledger::{BaselineReason, ErrorsLedger, FamilyFirst, TargetLedger};
use omaddons::fsx::ScopeTable;
use omaddons::limits::LEDGER_LOCK_TIMEOUT;
use omaddons::state::paths::Paths;
use serde_json::Value;

/// The scene's paths, as the binary computes them from the scene's environment.
fn paths(scene: &Scene) -> Paths {
    let env = &scene.home.env;
    Paths::with_roots(env.home(), env.config(), env.state(), env.cache())
}

fn ledger_file(scene: &Scene) -> PathBuf {
    paths(scene).errors_ledger()
}

/// Retail's one database in the ledger, by the client's key.
fn retail(scene: &Scene) -> TargetLedger {
    let bytes = fs::read(ledger_file(scene)).unwrap();
    let ledger: ErrorsLedger = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(ledger.targets.len(), 1, "one client: {ledger:?}");
    ledger.targets.into_values().next().unwrap()
}

/// FAKEACCT's `!BugGrabber.lua` saved in `session` with one error, then past the
/// timestamp slack, so the next look reads it as a proved state.
fn save(scene: &Scene, session: u32) {
    let message = format!(
        "{} attempt to index a nil value",
        stack_era_c("Foo", "core.lua", 12)
    );
    let db = BugDb::new(Writer::Modern, session).entry(BugEntry::new(
        &message,
        session,
        (TimeKind::Unix, NOW),
    ));
    write_files(&scene.home.client("_retail_").join("WTF"), &[db.file()]);
    std::thread::sleep(Duration::from_millis(30));
}

/// The `run` of the newest history line.
fn last_run(scene: &Scene) -> String {
    let text = fs::read_to_string(scene.home.state().join("history.jsonl")).unwrap();
    let last: Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    last["run"].as_str().unwrap().to_owned()
}

/// Foo installed (which registers retail), then its BugGrabber file saved.
fn scene() -> Scene {
    let scene = Scene::new();
    scene.install("gh:o/foo", "v1");
    save(&scene, 5);
    scene
}

#[test]
fn an_install_and_its_undo_each_leave_a_mark_naming_their_run() {
    let log = common::tlog::tlog!();
    let scene = scene();
    log.env(&scene);

    log.step("bar installed from a local zip");
    log.cmd(&scene, &scene.install_args("gh:o/bar", "bar"))
        .run()
        .ok();
    let install = last_run(&scene);
    let ledger = retail(&scene);
    log.json("the ledger's retail", &ledger);
    let db = ledger.databases.values().next().unwrap();
    let mark = db.marks.last().unwrap();
    log.assert_eq(
        "the mark: its run, generation, stamp, session, settled",
        &(
            mark.run.to_string(),
            &mark.generation,
            &mark.stamp,
            mark.session,
            mark.settled,
        ),
        &(
            install,
            &db.generation,
            &db.reads.last().unwrap().stamp,
            Some(5),
            true,
        ),
    );
    log.assert_eq(
        "running: the scene's game never runs",
        &mark.running,
        &Some(false),
    );

    log.step("the install undone");
    log.cmd(&scene, &scene.args(&["undo"])).run().ok();
    let undo = last_run(&scene);
    let ledger = retail(&scene);
    let db = ledger.databases.values().next().unwrap();
    log.assert_eq(
        "one more mark, the undo's",
        &db.marks
            .iter()
            .skip(1)
            .map(|m| m.run.to_string())
            .collect::<Vec<_>>(),
        &vec![undo],
    );
}

#[test]
fn the_change_that_registers_a_client_files_its_mark_under_the_key_it_was_given() {
    let log = common::tlog::tlog!();
    let scene = Scene::new();
    log.env(&scene);
    save(&scene, 5);

    log.step("foo installed on retail, unregistered until this commit");
    log.cmd(&scene, &scene.install_args("gh:o/foo", "v1"))
        .run()
        .ok();
    let key = omaddons::discover::registry::read_marker(&scene.home.client("_retail_")).unwrap();
    let bytes = fs::read(ledger_file(&scene)).unwrap();
    let ledger: ErrorsLedger = serde_json::from_slice(&bytes).unwrap();
    log.assert_eq(
        "the ledger's clients: retail's key alone",
        &ledger.targets.keys().cloned().collect::<Vec<_>>(),
        &vec![key.to_string()],
    );
    let db = ledger.targets[&key.to_string()]
        .databases
        .values()
        .next()
        .unwrap()
        .clone();
    log.assert_eq(
        "its one mark names the install",
        &db.marks
            .iter()
            .map(|m| m.run.to_string())
            .collect::<Vec<_>>(),
        &vec![last_run(&scene)],
    );
}

#[test]
fn a_dry_run_and_a_request_made_only_of_record_edits_leave_the_ledger_byte_for_byte() {
    let log = common::tlog::tlog!();
    let scene = scene();
    log.env(&scene);
    log.cmd(&scene, &scene.install_args("gh:o/bar", "bar"))
        .run()
        .ok();
    let before = fs::read(ledger_file(&scene)).unwrap();

    log.step("an install's dry run: foo's next release");
    let mut dry = scene.install_args("gh:o/foo", "v2");
    dry.push("--dry-run".to_owned());
    log.cmd(&scene, &dry).run().ok();
    log.assert_eq(
        "the ledger after the dry run",
        &fs::read(ledger_file(&scene)).unwrap(),
        &before,
    );

    log.step("a plain pin, and its unpin");
    log.cmd(&scene, &scene.args(&["pin", "foo"])).run().ok();
    log.cmd(&scene, &scene.args(&["unpin", "foo"])).run().ok();
    log.assert_eq(
        "the ledger after the pin and the unpin",
        &fs::read(ledger_file(&scene)).unwrap(),
        &before,
    );
}

#[test]
fn an_evidence_lock_another_process_holds_costs_the_change_only_its_mark() {
    let log = common::tlog::tlog!();
    let scene = scene();
    log.env(&scene);
    log.cmd(&scene, &scene.install_args("gh:o/bar", "bar"))
        .run()
        .ok();
    log.cmd(&scene, &scene.args(&["remove", "bar"])).run().ok();
    let before = fs::read(ledger_file(&scene)).unwrap();

    log.step("bar installed again, unhindered");
    let started = Instant::now();
    let unhindered = log
        .cmd(&scene, &scene.install_args("gh:o/bar", "bar"))
        .run();
    let free = started.elapsed();
    unhindered.ok();
    log.cmd(&scene, &scene.args(&["remove", "bar"])).run().ok();
    let marked = fs::read(ledger_file(&scene)).unwrap();
    assert_ne!(marked, before, "the free runs left their marks");

    log.step("bar installed again while this test holds the evidence lock");
    let paths = paths(&scene);
    let scopes = ScopeTable::new(&paths, &[], None).unwrap();
    let held = omaddons::errors::ledger::open(&paths, &scopes, "the test").unwrap();
    let started = Instant::now();
    let ran = log
        .cmd(&scene, &scene.install_args("gh:o/bar", "bar"))
        .run();
    let busy = started.elapsed();
    drop(held);
    ran.ok();
    log.assert_eq(
        "the same warnings as unhindered: none for the lost mark",
        &ran.envelope()["warnings"],
        &unhindered.envelope()["warnings"],
    );
    log.assert_eq(
        "the ledger, as the free runs left it",
        &fs::read(ledger_file(&scene)).unwrap(),
        &marked,
    );
    log.json(
        "the two installs' times (ms)",
        &(free.as_millis(), busy.as_millis()),
    );
    assert!(
        busy < free + LEDGER_LOCK_TIMEOUT + Duration::from_secs(2),
        "the held lock cost {busy:?} against {free:?}"
    );
}

#[test]
fn a_restore_ends_the_lifetime_of_the_databases_it_replaced() {
    let log = common::tlog::tlog!();
    let scene = scene();
    log.env(&scene);
    log.cmd(&scene, &scene.install_args("gh:o/bar", "bar"))
        .run()
        .ok();

    log.step("a backup of WTF/, then a later session");
    let created = log.cmd(&scene, &scene.args(&["backup", "create"])).run();
    created.ok();
    let id = created.data()["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let before = retail(&scene).databases.into_values().next().unwrap();
    save(&scene, 6);

    log.step("the backup restored: its light read finds its own history line");
    log.cmd(&scene, &scene.args(&["backup", "restore", &id]))
        .run()
        .ok();
    let after = retail(&scene).databases.into_values().next().unwrap();
    log.json("the database after the restore", &after);
    assert!(
        after.invalidated_at.is_some() || after.generation != before.generation,
        "the restore ended the lifetime: {after:?}"
    );
    log.assert_eq(
        "no mark of the restore: the file it looked at was replaced",
        &after.marks.len(),
        &before.marks.len(),
    );
}

/// A second account's `!BugGrabber.lua` saved in `session`, with one error of Bar's
/// when `with_error`, then past the timestamp slack.
fn save_second(scene: &Scene, session: u32, with_error: bool) {
    let mut db = BugDb::new(Writer::Modern, session);
    if with_error {
        let message = format!(
            "{} attempt to call a nil value",
            stack_era_c("Bar", "init.lua", 7)
        );
        db = db.entry(BugEntry::new(&message, session, (TimeKind::Unix, NOW)));
    }
    write_files(
        &scene.home.client("_retail_").join("WTF"),
        &[db.file_of("SECONDACCT")],
    );
    std::thread::sleep(Duration::from_millis(30));
}

/// omad-1ztwb: the errors memo lists the databases the last `errors` run found. An
/// account created since is in no memo, and the light read looks at its standard file
/// all the same: the change is its first read, so an error that appears there later was
/// watched to appear, with the change's look as the read before it.
#[test]
fn a_database_the_errors_memo_does_not_list_is_looked_at_by_the_next_change() {
    let log = common::tlog::tlog!();
    let scene = scene();
    log.env(&scene);

    log.step("errors runs: its memo lists the one account's database");
    log.cmd(&scene, &scene.args(&["errors"])).run().ok();
    log.assert_eq(
        "the ledger's databases",
        &retail(&scene).databases.len(),
        &1,
    );

    log.step("a second account is created, then bar is installed");
    save_second(&scene, 2, false);
    let mut install = scene.install_args("gh:o/bar", "bar");
    install.push("-vv".to_owned());
    let ran = log.cmd(&scene, &install).run();
    ran.ok();
    let run = last_run(&scene);
    assert!(
        ran.stderr().contains(
            "errors ledger: retail: 1 of 2 database files looked at are not in the errors memo"
        ),
        "{}",
        ran.stderr()
    );
    let ledger = retail(&scene);
    log.json("the ledger's retail", &ledger);
    log.assert_eq(
        "both databases, each marked by the install",
        &ledger
            .databases
            .values()
            .map(|db| db.marks.iter().any(|m| m.run.to_string() == run))
            .collect::<Vec<_>>(),
        &vec![true, true],
    );

    log.step("the second account's game saves an error of Bar's; errors reads it");
    save_second(&scene, 3, true);
    let ran = log.cmd(&scene, &scene.args(&["errors"])).run();
    ran.ok();
    let error = ran.data()["targets"][0]["addons"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|a| a["errors"].as_array().unwrap().clone())
        .find(|e| {
            e["location"]
                .as_str()
                .is_some_and(|l| l.ends_with("Bar/init.lua:7"))
        });
    log.json("the error", &error);
    let error = error.unwrap();
    log.assert_eq(
        "watched to appear, not a first read's baseline",
        &error["first_seen"]["basis"],
        &Value::from("observed"),
    );
    let ledger = retail(&scene);
    let clusters: Vec<_> = ledger.clusters.values().collect();
    assert_eq!(clusters.len(), 1, "{ledger:?}");
    let appearance = &clusters[0].appearance;
    let mark = ledger.databases[&appearance.database]
        .marks
        .iter()
        .find(|m| m.run.to_string() == run)
        .unwrap();
    log.assert_eq(
        "the read before it is the install's look, in the lifetime that look started",
        &(&appearance.before.stamp, &appearance.generation),
        &(&mark.stamp, &mark.generation),
    );
    assert!(clusters[0].judgment.is_some(), "judged: {:?}", clusters[0]);
}

/// `account`'s `!BugGrabber.lua` saved in `session`, holding Foo's error and, when
/// `with_bar`, one of Bar's; its write time set to `written`, then past the timestamp
/// slack, as `save` waits.
fn save_at(scene: &Scene, account: &str, session: u32, with_bar: bool, written: SystemTime) {
    let foo = format!(
        "{} attempt to index a nil value",
        stack_era_c("Foo", "core.lua", 12)
    );
    let mut db =
        BugDb::new(Writer::Modern, session).entry(BugEntry::new(&foo, 5, (TimeKind::Unix, NOW)));
    if with_bar {
        let bar = format!(
            "{} attempt to call a nil value",
            stack_era_c("Bar", "init.lua", 7)
        );
        db = db.entry(BugEntry::new(&bar, session, (TimeKind::Unix, NOW)));
    }
    let file = db.file_of(account);
    let wtf = scene.home.client("_retail_").join("WTF");
    let path = wtf.join(&file.rel);
    write_files(&wtf, &[file]);
    let handle = fs::File::options().write(true).open(&path).unwrap();
    handle.set_modified(written).unwrap();
    std::thread::sleep(Duration::from_millis(30));
}

/// The stage of omad-hceya's race, on each of `accounts`: the ledger has read the file
/// in session 5; a backup holds a later session (7) with an error of Bar's the ledger
/// has never seen; the live file is an earlier session (6) without it, written before
/// the backed-up one. The restored file's counter is then not lower, and its file not
/// older, than anything a look at the live file shows: only the restore's history line
/// can end the lifetime. Returns the ledger after its one read, and the backup's id.
fn a_backup_holding_an_error_the_ledger_never_saw(
    log: &TestLog,
    scene: &Scene,
    accounts: &[&str],
) -> (TargetLedger, String) {
    let now = SystemTime::now();
    let ago = |seconds: u64| now - Duration::from_secs(seconds);
    log.step("the ledger reads each file once, in session 5");
    for account in accounts {
        save_at(scene, account, 5, false, ago(3000));
    }
    log.cmd(scene, &scene.args(&["errors"])).run().ok();
    let read = retail(scene);
    log.json("the ledger after its one read", &read);
    assert_eq!(read.databases.len(), accounts.len(), "{read:?}");

    log.step("session 7 with an error of Bar's, which only the backup keeps");
    for account in accounts {
        save_at(scene, account, 7, true, ago(1000));
    }
    let created = log.cmd(scene, &scene.args(&["backup", "create"])).run();
    created.ok();
    let id = created.data()["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    log.step("the live files: session 6 without it, written before the backed-up ones");
    for account in accounts {
        save_at(scene, account, 6, false, ago(2000));
    }
    (read, id)
}

/// `backup restore <id>` started and held at `engine.journal.prepared`: after the time
/// its history line will carry, before its swap, the transaction lock in its hand.
fn a_restore_held_before_its_swap(log: &TestLog, scene: &Scene, id: &str) -> (Pause, Running) {
    let pause = Pause::new(scene.home.env.root());
    let restore = log
        .cmd(scene, &scene.args(&["backup", "restore", id]))
        .failpoints("engine.journal.prepared=pause")
        .pause(&pause)
        .spawn();
    pause.reached("engine.journal.prepared");
    (pause, restore)
}

/// What a look that proves nothing leaves alone in retail's one database: its
/// generation, its proved reads, whether it ended, and its marks. Its counter and file
/// time rise with any look.
fn lifetime(ledger: &TargetLedger) -> Value {
    let db = ledger.databases.values().next().unwrap();
    serde_json::json!({
        "generation": db.generation,
        "reads": db.reads,
        "invalidated_at": db.invalidated_at,
        "marks": db.marks,
    })
}

/// The next `errors` run after the restore: every database's lifetime starts at the
/// restored file (session 7), what that file holds are baselines (Bar's error of the
/// new lifetime), and nothing appeared.
fn the_next_read_starts_from_the_restored_files(log: &TestLog, scene: &Scene, read: &TargetLedger) {
    log.step("errors reads the restored files");
    log.cmd(scene, &scene.args(&["errors"])).run().ok();
    let ledger = retail(scene);
    log.json("the ledger after the read of the restored files", &ledger);
    for (key, db) in &ledger.databases {
        assert_ne!(
            db.generation, read.databases[key].generation,
            "{key}: the restore ended the lifetime the first read started"
        );
        log.assert_eq(
            &format!("{key}: the new lifetime's one read is the restored file's"),
            &db.reads.iter().map(|r| r.session).collect::<Vec<_>>(),
            &vec![Some(7)],
        );
        assert_eq!(db.invalidated_at, None, "{key}: {db:?}");
    }
    let firsts: Vec<Option<BaselineReason>> = ledger
        .families
        .values()
        .map(|family| match &family.first {
            FamilyFirst::Baseline { reason, .. } => Some(*reason),
            _ => None,
        })
        .collect();
    log.assert_eq(
        "Foo's error is the first read's baseline, Bar's the new lifetime's",
        &firsts.iter().copied().collect::<BTreeSet<_>>(),
        &BTreeSet::from([
            Some(BaselineReason::FirstRead),
            Some(BaselineReason::NewGeneration),
        ]),
    );
    log.assert_eq("two families", &ledger.families.len(), &2);
    log.assert_eq("nothing appeared", &ledger.clusters.len(), &0);
}

/// omad-hceya: a restore takes the time its history line carries before it swaps the
/// files, and `errors` takes no transaction lock. A full read made in between sees the
/// file that is about to be replaced and is dated after the restore; recorded as a
/// proved read, it would keep the restore from ever ending the lifetime (the line is
/// older than the newest state), and the backup's errors would read as newly appeared.
/// The read finds the transaction lock held after its look, so it proves nothing: it
/// answers all the same, and the restore ends the lifetime.
#[test]
fn a_full_read_inside_a_restores_commit_window_is_no_read_of_either_lifetime() {
    let log = common::tlog::tlog!();
    let scene = scene();
    log.env(&scene);
    let (read, id) = a_backup_holding_an_error_the_ledger_never_saw(&log, &scene, &["FAKEACCT"]);
    let (pause, restore) = a_restore_held_before_its_swap(&log, &scene, &id);

    log.step("errors, between the restore's history time and its swap");
    let inside = log.cmd(&scene, &scene.args(&["errors", "-vv"])).run();
    inside.ok();
    log.assert_eq(
        "it answers: the live file's one error",
        &inside.data()["targets"][0]["summary"]["entries"],
        &serde_json::json!(1),
    );
    assert!(
        inside
            .stderr()
            .contains("retail: 1 of 1 looks are not recorded as reads: another omaddons process held the transaction lock"),
        "one -vv line says so: {}",
        inside.stderr()
    );
    let ledger = retail(&scene);
    log.json("the ledger after the look in the window", &ledger);
    log.assert_eq(
        "the lifetime's reads are as the first read left them: nothing overtakes the restore",
        &lifetime(&ledger),
        &lifetime(&read),
    );

    pause.resume("engine.journal.prepared");
    restore.wait().ok();
    the_next_read_starts_from_the_restored_files(&log, &scene, &read);
}

/// omad-hceya, the other order: `errors` reads one account's file inside the window,
/// and reaches its ledger session only after the restore has swapped the files,
/// appended its line and let the lock go. The lock is free then, and the line is in the
/// history the read finds: dated after it, the look at the replaced file would start
/// the new lifetime from what the restore replaced. The second stamp of the file tells:
/// it is no longer the file that was read. The other account's file, read after the
/// swap, is the restored one and starts its lifetime in this same run.
#[test]
fn a_full_read_that_a_restore_overtakes_does_not_start_the_lifetime_from_the_replaced_file() {
    let log = common::tlog::tlog!();
    let scene = scene();
    log.env(&scene);
    let accounts = ["FAKEACCT", "SECONDACCT"];
    let (read, id) = a_backup_holding_an_error_the_ledger_never_saw(&log, &scene, &accounts);
    let (pause, restore) = a_restore_held_before_its_swap(&log, &scene, &id);

    log.step("errors reads the first file in the window, and stops before the second");
    let reader = Pause::new(scene.home.env.root());
    let errors = log
        .cmd(&scene, &scene.args(&["errors", "-vv"]))
        .failpoints("errors.read.located=pause@2")
        .pause(&reader)
        .spawn();
    reader.reached("errors.read.located");

    log.step("the restore finishes; then errors goes on");
    pause.resume("engine.journal.prepared");
    restore.wait().ok();
    reader.resume("errors.read.located");
    let errors = errors.wait();
    errors.ok();
    assert!(
        errors
            .stderr()
            .contains("retail: 1 of 2 looks are not recorded as reads: the files were no longer as they were looked at"),
        "one -vv line says so: {}",
        errors.stderr()
    );
    let ledger = retail(&scene);
    log.json("the ledger after the overtaken read", &ledger);
    log.assert_eq(
        "no read of the replaced file: session 6 is in no lifetime",
        &ledger
            .databases
            .values()
            .flat_map(|db| db.reads.iter().map(|r| r.session))
            .filter(|session| *session == Some(6))
            .count(),
        &0,
    );
    log.assert_eq("nothing appeared", &ledger.clusters.len(), &0);

    the_next_read_starts_from_the_restored_files(&log, &scene, &read);
}

/// omad-hceya, a change's light read: an install whose capture looks inside the window,
/// and whose own commit and ledger session come after the restore's line. Its look at
/// the file about to be replaced is dated after the restore, so with the line found it
/// would start the new lifetime from the replaced file, and carry the install's mark.
/// The capture finds the transaction lock held, so the look proves nothing and the
/// install has no mark; the change itself is untouched.
#[test]
fn a_changes_look_inside_a_restores_commit_window_leaves_no_read_and_no_mark() {
    let log = common::tlog::tlog!();
    let scene = scene();
    log.env(&scene);
    let (read, id) = a_backup_holding_an_error_the_ledger_never_saw(&log, &scene, &["FAKEACCT"]);
    let (pause, restore) = a_restore_held_before_its_swap(&log, &scene, &id);

    log.step("bar's install looks in the window, and stops before it asks for the lock");
    let installer = Pause::new(scene.home.env.root());
    let mut args = scene.install_args("gh:o/bar", "bar");
    args.push("-vv".to_owned());
    let install = log
        .cmd(&scene, &args)
        .failpoints("engine.snapshot.prestaged=pause")
        .pause(&installer)
        .spawn();
    installer.reached("engine.snapshot.prestaged");

    log.step("the restore finishes; then the install commits and records its look");
    pause.resume("engine.journal.prepared");
    restore.wait().ok();
    installer.resume("engine.snapshot.prestaged");
    let install = install.wait();
    install.ok();
    assert!(
        install
            .stderr()
            .contains("retail: 1 of 1 looks are not recorded as reads: another omaddons process held the transaction lock"),
        "one -vv line says so: {}",
        install.stderr()
    );
    let run = last_run(&scene);
    let ledger = retail(&scene);
    log.json("the ledger after the install", &ledger);
    let db = ledger.databases.values().next().unwrap();
    log.assert_eq(
        "no read of the replaced file: the first read's is still the newest",
        &db.reads.iter().map(|r| r.session).collect::<Vec<_>>(),
        &vec![Some(5)],
    );
    assert!(
        db.marks.iter().all(|mark| mark.run.to_string() != run),
        "the install left no mark: {:?}",
        db.marks
    );
    assert!(db.invalidated_at.is_some(), "the restore ended it: {db:?}");

    the_next_read_starts_from_the_restored_files(&log, &scene, &read);
}

/// `backup restore <id>` killed at `failpoint`, inside its commit window: its lock let
/// go, its journal left for the next changing command to recover. Then `errors`, which
/// recovers nothing: it answers with the `entries` the live file holds, warns of the
/// journal, and records no proved read (omad-y3fd8), saying why in one `-vv` line.
fn a_restore_dies_and_errors_reads_before_recovery(
    log: &TestLog,
    scene: &Scene,
    read: &TargetLedger,
    id: &str,
    failpoint: &str,
    entries: u64,
) {
    log.step(&format!("the restore dies at {failpoint}"));
    log.cmd(scene, &scene.args(&["backup", "restore", id]))
        .failpoints(&format!("{failpoint}=abort"))
        .run()
        .aborted();

    log.step("errors reads while the journal waits");
    let waiting = log.cmd(scene, &scene.args(&["errors", "-vv"])).run();
    waiting.ok();
    log.assert_eq(
        "it answers with what the live file holds",
        &waiting.data()["targets"][0]["summary"]["entries"],
        &serde_json::json!(entries),
    );
    log.assert_eq(
        "it warns of the journal",
        &waiting.warnings(),
        &vec!["journal_pending".to_owned()],
    );
    assert!(
        waiting
            .stderr()
            .contains("which puts settings back, died and is not recovered yet"),
        "one -vv line says so: {}",
        waiting.stderr()
    );
    let ledger = retail(scene);
    log.json("the ledger after the look before recovery", &ledger);
    log.assert_eq(
        "the lifetime's reads are as the first read left them",
        &lifetime(&ledger),
        &lifetime(read),
    );
}

/// Bar's install: its capture looks before its engine call recovers the dead restore,
/// so that look proves nothing either and the install has no mark. Returns the kinds of
/// the history's lines.
fn an_install_recovers_the_restore(log: &TestLog, scene: &Scene) -> Vec<String> {
    log.step("bar's install recovers the restore, then commits");
    log.cmd(scene, &scene.install_args("gh:o/bar", "bar"))
        .run()
        .ok();
    let run = last_run(scene);
    let ledger = retail(scene);
    log.json("the ledger after the install", &ledger);
    let db = ledger.databases.values().next().unwrap();
    log.assert_eq(
        "no read of the file the capture looked at: the first read's is still the newest",
        &db.reads.iter().map(|r| r.session).collect::<Vec<_>>(),
        &vec![Some(5)],
    );
    assert!(
        db.marks.iter().all(|mark| mark.run.to_string() != run),
        "the install left no mark: {:?}",
        db.marks
    );
    let text = fs::read_to_string(scene.home.state().join("history.jsonl")).unwrap();
    text.lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .map(|line| line["kind"].as_str().unwrap().to_owned())
        .collect()
}

/// omad-y3fd8: a restore that dies after its swap leaves the restored file live, and no
/// history line until a changing command recovers it; the line is then dated when the
/// dead restore took its time. A read in between, recorded as proved, would continue
/// the old lifetime (the backup's errors newly appeared), and the line, older than that
/// read, would never end it. The journal tells: until it is recovered, looks at that
/// client prove nothing, and the recovered restore ends the lifetime.
#[test]
fn a_restore_that_died_after_its_swap_ends_the_lifetime_once_it_is_recovered() {
    let log = common::tlog::tlog!();
    let scene = scene();
    log.env(&scene);
    let (read, id) = a_backup_holding_an_error_the_ledger_never_saw(&log, &scene, &["FAKEACCT"]);
    a_restore_dies_and_errors_reads_before_recovery(&log, &scene, &read, &id, "engine.swapped", 2);

    let kinds = an_install_recovers_the_restore(&log, &scene);
    log.assert_eq(
        "recovery rolled the restore forward: its line is in the history",
        &kinds.iter().filter(|kind| *kind == "restore").count(),
        &1,
    );
    let db = retail(&scene).databases.into_values().next().unwrap();
    assert!(db.invalidated_at.is_some(), "its line ended it: {db:?}");

    the_next_read_starts_from_the_restored_files(&log, &scene, &read);
}

/// omad-y3fd8, rolled back: a restore that dies inside its swap leaves the restored
/// file live until recovery puts the replaced one back. A read in between, recorded as
/// proved, would have watched the backup's errors appear in a file that was never this
/// client's. It proves nothing; after the rollback the file is the replaced one again,
/// read as a lifetime of its own (its counter is lower than the look's), and nothing
/// appeared.
#[test]
fn a_restore_that_died_inside_its_swap_and_is_rolled_back_leaves_no_appearance() {
    let log = common::tlog::tlog!();
    let scene = scene();
    log.env(&scene);
    let (read, id) = a_backup_holding_an_error_the_ledger_never_saw(&log, &scene, &["FAKEACCT"]);
    let died_at = "engine.restore.exchanged";
    a_restore_dies_and_errors_reads_before_recovery(&log, &scene, &read, &id, died_at, 2);

    let kinds = an_install_recovers_the_restore(&log, &scene);
    log.assert_eq(
        "recovery rolled the restore back: the history has no line of it",
        &kinds.iter().filter(|kind| *kind == "restore").count(),
        &0,
    );

    log.step("errors reads the file the rollback put back");
    let after = log.cmd(&scene, &scene.args(&["errors"])).run();
    after.ok();
    log.assert_eq(
        "the replaced file is live again: its one error",
        &after.data()["targets"][0]["summary"]["entries"],
        &serde_json::json!(1),
    );
    let ledger = retail(&scene);
    log.json("the ledger after the rollback", &ledger);
    let db = ledger.databases.values().next().unwrap();
    log.assert_eq(
        "its one read is session 6's",
        &db.reads.iter().map(|r| r.session).collect::<Vec<_>>(),
        &vec![Some(6)],
    );
    assert!(
        ledger
            .families
            .values()
            .all(|family| matches!(family.first, FamilyFirst::Baseline { .. })),
        "every error is a baseline: {:?}",
        ledger.families
    );
    log.assert_eq("nothing appeared", &ledger.clusters.len(), &0);
}

/// omad-y3fd8, nothing swapped: a restore that dies before its swap is rolled back with
/// nothing to undo. Looks in between prove nothing, and after recovery the lifetime
/// goes on as if the restore had never begun.
#[test]
fn a_restore_that_died_before_its_swap_leaves_the_lifetime_to_go_on() {
    let log = common::tlog::tlog!();
    let scene = scene();
    log.env(&scene);
    let (read, id) = a_backup_holding_an_error_the_ledger_never_saw(&log, &scene, &["FAKEACCT"]);
    let died_at = "engine.journal.prepared";
    a_restore_dies_and_errors_reads_before_recovery(&log, &scene, &read, &id, died_at, 1);

    let kinds = an_install_recovers_the_restore(&log, &scene);
    log.assert_eq(
        "the history has no line of the restore",
        &kinds.iter().filter(|kind| *kind == "restore").count(),
        &0,
    );

    log.step("errors reads the file, which nothing replaced");
    log.cmd(&scene, &scene.args(&["errors"])).run().ok();
    let ledger = retail(&scene);
    log.json("the ledger after recovery", &ledger);
    let db = ledger.databases.values().next().unwrap();
    let first = read.databases.values().next().unwrap();
    assert_eq!(db.generation, first.generation, "one lifetime: {db:?}");
    log.assert_eq(
        "the read after recovery is a proved read of it",
        &db.reads.iter().map(|r| r.session).collect::<Vec<_>>(),
        &vec![Some(5), Some(6)],
    );
    log.assert_eq("nothing appeared", &ledger.clusters.len(), &0);
}
