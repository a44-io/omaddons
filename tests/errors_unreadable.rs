//! `omaddons errors`, `errors dismiss` and the `adopt` report over every client when one
//! client's `Interface/AddOns` cannot be read (omad-a6hhf): a link that leads nowhere, or
//! a directory that cannot be listed.
//!
//! The rule is omad-mvq1w's, as `status` and `list` follow it (`tests/status_unreadable.rs`):
//! the failure is that client's, never the run's. Three clients in one Battle.net root,
//! Classic Era the unreadable one. The other two are answered for in full; Era keeps an
//! entry that says nothing of it was read (`addons_unreadable`); one warning about it
//! mirrors the `io` error, with the fix its cause needs; the envelope is a success with
//! `partial: true`. Nothing the errors ledger or memo held of Era is touched, so once the
//! directory reads again its errors are what they were. A run that would adopt is still
//! refused, so the report names the clients it can adopt on one by one.
#![cfg(test)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use jiff::{SignedDuration, Timestamp};
use omaddons::errors::ledger::ErrorsLedger;
use omaddons::errors::memo::ErrorsMemo;
use omaddons::state::store;
use serde_json::{Value, json};

use crate::common::addons::{addon_folder, toc};
use crate::common::archives::zip_text;
use crate::common::buggrabber::{BugDb, BugEntry, NOW, TimeKind, Writer, stack_era_c, write_files};
use crate::common::epoch::Epoch;
use crate::common::home::{Home, Run};
use crate::common::http::paths;

/// The unreadable client's id, and the others'.
const ERA: &str = "era";
const OTHERS: [&str; 2] = ["classic", "retail"];
const ERA_DIR: &str = "_classic_era_";

/// The client folder of a Battle.net product.
fn dir_of(product: &str) -> &'static str {
    match product {
        "wow" => "_retail_",
        "wow_classic" => "_classic_",
        "wow_classic_era" => ERA_DIR,
        other => panic!("no folder for {other}"),
    }
}

/// Retail, Classic and Classic Era. On each: Foo installed; `Bar`, put there by hand,
/// which `catalog.d` knows as `gh:o/bar`; `Loose`, which nothing knows; and a BugGrabber
/// file with one error of Foo's, saved long enough ago to be read as a settled state.
fn home() -> Home {
    let home = Home::new(&["wow", "wow_classic", "wow_classic_era"]);
    let catalog_d = home.env.config().join("omaddons/catalog.d");
    fs::create_dir_all(&catalog_d).unwrap();
    fs::write(
        catalog_d.join("50-bar.toml"),
        "schema_version = \"1.0\"\n\n[[addon]]\nname = \"Bar\"\nref = \"gh:o/bar\"\nfolders = [\"Bar\"]\n",
    )
    .unwrap();
    let status = home.run(&["status"]).expect(0);
    let rows = status["data"]["targets"].as_array().unwrap().clone();
    let mut ids: Vec<&str> = rows.iter().map(|r| r["id"].as_str().unwrap()).collect();
    ids.sort_unstable();
    assert_eq!(ids, ["classic", ERA, "retail"], "{status}");
    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    for row in &rows {
        let id = row["id"].as_str().unwrap();
        let interface = row["interface"].as_u64().unwrap().to_string();
        let zip = dl.join(format!("Foo-{id}.zip"));
        fs::write(&zip, zip_text(&[("Foo/Foo.toc", &toc(&interface, &[]))])).unwrap();
        let path = zip.display().to_string();
        home.run(&["install", "gh:o/foo", "--file", &path, "-t", id])
            .expect(0);
        let dir = dir_of(row["product"].as_str().unwrap());
        for folder in ["Bar", "Loose"] {
            addon_folder(
                &home.addons(dir),
                folder,
                &[(&format!("{folder}.toc"), &toc(&interface, &[]))],
                &[],
            );
        }
        let message = format!(
            "{} attempt to index a nil value",
            stack_era_c("Foo", "core.lua", 12)
        );
        let db =
            BugDb::new(Writer::Modern, 5).entry(BugEntry::new(&message, 5, (TimeKind::Unix, NOW)));
        write_files(&home.client(dir).join("WTF"), &[db.file()]);
    }
    // A file written this instant is not trusted as a settled state.
    std::thread::sleep(std::time::Duration::from_millis(30));
    home
}

/// Era's `Interface/AddOns` replaced by a link to a directory that does not exist; the
/// directory it held is kept beside it. Returns where the link points.
fn dangle(home: &Home) -> PathBuf {
    let addons = home.addons(ERA_DIR);
    fs::rename(&addons, addons.with_file_name("AddOns.kept")).unwrap();
    let nowhere = home.env.root().join("unmounted/AddOns");
    symlink(&nowhere, &addons).unwrap();
    nowhere
}

/// Undoes [`dangle`]: the directory Era's `Interface/AddOns` was is there again.
fn mend(home: &Home) {
    let addons = home.addons(ERA_DIR);
    fs::remove_file(&addons).unwrap();
    fs::rename(addons.with_file_name("AddOns.kept"), &addons).unwrap();
}

/// Era's `Interface/AddOns` with mode 000 until dropped (so the home can be removed).
struct Unlistable(PathBuf);

impl Unlistable {
    /// `None` when this user lists it anyway (root): the case cannot be made.
    fn new(home: &Home) -> Option<Self> {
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

/// The entry of the client `id` in an envelope's `data.targets`.
fn entry<'a>(envelope: &'a Value, id: &str) -> &'a Value {
    envelope["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"]["id"] == id)
        .unwrap_or_else(|| panic!("no entry for {id}: {envelope}"))
}

/// The one warning that mirrors Era's `io` error, as a partial success's failed item is
/// mirrored: about Era alone.
fn warning(envelope: &Value) -> &Value {
    let found: Vec<&Value> = envelope["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["code"] == "io")
        .collect();
    assert_eq!(found.len(), 1, "one warning about the client: {envelope}");
    assert_eq!(found[0]["targets"], json!([ERA]), "{envelope}");
    found[0]
}

/// `(action, argv)` of an envelope's commands.
fn commands_of(envelope: &Value) -> Vec<(String, Vec<String>)> {
    envelope["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let argv = c["argv"].as_array().unwrap().iter();
            (
                c["action"].as_str().unwrap().to_owned(),
                argv.map(|a| a.as_str().unwrap().to_owned()).collect(),
            )
        })
        .collect()
}

/// What every answer about the home with Era unreadable says: a success, partial, the
/// three clients listed, the other two exactly as `whole` (the same command with every
/// client readable) answered for them, Era flagged, and one warning about Era.
fn assert_others_answered(envelope: &Value, whole: &Value) {
    assert_eq!(envelope["ok"], true, "{envelope}");
    assert_eq!(envelope["partial"], true, "{envelope}");
    assert_eq!(
        envelope["data"]["targets"].as_array().unwrap().len(),
        3,
        "{envelope}"
    );
    for other in OTHERS {
        assert_eq!(entry(envelope, other)["addons_unreadable"], false);
        assert_eq!(entry(envelope, other), entry(whole, other), "{other}");
    }
    assert_eq!(entry(envelope, ERA)["addons_unreadable"], true);
    warning(envelope);
    // Nothing is offered on the client that was not read.
    for (action, argv) in commands_of(envelope) {
        assert!(
            !argv.iter().any(|a| a == ERA),
            "{action} is offered on {ERA}: {argv:?}"
        );
    }
}

/// Era's entry in `errors`: nothing of it was read, so it counts and offers nothing.
fn assert_errors_unread(era: &Value) {
    assert_eq!(era["addons_unreadable"], true, "{era}");
    assert_eq!(era["capture"], "none", "{era}");
    assert_eq!(era.get("capture_note"), None, "{era}");
    assert_eq!(era["databases"], json!([]), "{era}");
    assert_eq!(era["addons"], json!([]), "{era}");
    assert_eq!(era["dismiss"]["databases"], 0, "{era}");
    assert_eq!(era["dismissed_at"], Value::Null, "{era}");
    assert_eq!(
        era["files"],
        json!({"read": 0, "accounts": 0, "partial": 0,
               "skipped": {"symlinked": 0, "two_spellings": 0, "unlistable": 0}}),
        "{era}"
    );
    for (count, value) in era["summary"].as_object().unwrap() {
        assert_eq!(value, 0, "summary.{count}: {era}");
    }
}

/// What the errors ledger and the errors memo hold of the client filed under `key`
/// (`null` for a file that holds nothing of it).
fn remembered(home: &Home, key: &str) -> (Value, Value) {
    let paths = paths(&home.env);
    let ledger: ErrorsLedger = store::load(&paths.errors_ledger()).unwrap().unwrap().value;
    let memo: ErrorsMemo = store::load(&paths.errors_memo()).unwrap().unwrap().value;
    let of = |file: Value| file["targets"][key].clone();
    (
        of(serde_json::to_value(&ledger).unwrap()),
        of(serde_json::to_value(&memo).unwrap()),
    )
}

/// [`remembered`] after a read of the client: both files hold something of it.
fn remembered_after_a_read(home: &Home, key: &str) -> (Value, Value) {
    let held = remembered(home, key);
    assert!(held.0.is_object() && held.1.is_object(), "{held:?}");
    held
}

/// The human answer of `omaddons <args>`: its lines, and the run for a failure's context.
fn human(home: &Home, args: &[&str]) -> (Vec<String>, Run) {
    let argv: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let run = home.exec(&argv);
    assert_eq!(run.code, 0, "{}", run.context());
    (run.stdout.lines().map(str::to_owned).collect(), run)
}

/// The line of a human answer that starts with the client `id`.
fn line_of<'a>(lines: &'a [String], id: &str, run: &Run) -> &'a str {
    lines
        .iter()
        .find(|line| line.split([' ', ':']).next() == Some(id))
        .unwrap_or_else(|| panic!("no line for {id}: {}", run.context()))
}

#[test]
fn errors_reads_the_other_clients_and_keeps_what_it_knew_of_the_unreadable_one() {
    let home = home();
    let whole = home.run(&["errors"]).expect(0);
    assert_eq!(whole["partial"], false, "{whole}");
    for id in ["classic", ERA, "retail"] {
        let read = entry(&whole, id);
        assert_eq!(read["capture"], "buggrabber", "{read}");
        assert_eq!(read["summary"]["new"], 1, "{read}");
    }
    let key = entry(&whole, ERA)["target"]["key"].as_str().unwrap();
    let held = remembered_after_a_read(&home, key);

    let nowhere = dangle(&home);
    let partial = home.run(&["errors"]).expect(0);
    assert_others_answered(&partial, &whole);
    assert_errors_unread(entry(&partial, ERA));
    let said = warning(&partial);
    let message = said["message"].as_str().unwrap();
    assert!(message.contains("is a link that leads nowhere"), "{said}");
    let fix = said["fix"].as_str().unwrap();
    assert!(
        fix.starts_with(&format!("restore or mount {}", nowhere.display())),
        "{said}"
    );
    // The client's own counts are out of the totals; the others' are in.
    let summary = &partial["data"]["summary"];
    assert_eq!(summary["targets"], 3, "{summary}");
    assert_eq!(summary["new"], 2, "{summary}");
    // Neither file learned anything of Era: no read that saw no file, no errors gone.
    assert_eq!(remembered(&home, key), held);

    // The directory reads again: Era's errors are what they were, the same error still
    // new and first seen when it was, and the run is whole.
    mend(&home);
    let again = home.run(&["errors"]).expect(0);
    assert_eq!(again["partial"], false, "{again}");
    assert_eq!(again["warnings"], json!([]), "{again}");
    for id in ["classic", ERA, "retail"] {
        assert_eq!(entry(&again, id), entry(&whole, id), "{id}");
    }
}

/// The ledger forgets an error gone from every file of its client for 90 days, when a
/// read that covered the client does not find it. A run that could not read the client
/// covered nothing of it: with every time the ledger holds 100 days old, that run forgets
/// nothing, and the error is still the one first seen back then when the client reads
/// again, never one met anew.
#[test]
fn a_run_that_could_not_read_the_client_forgets_nothing_the_ledger_knew_of_it() {
    let home = home();
    let first = home.run(&["errors"]).expect(0);
    let key = entry(&first, ERA)["target"]["key"].as_str().unwrap();
    let first_seen = |envelope: &Value| -> Timestamp {
        let seen = &entry(envelope, ERA)["addons"][0]["errors"][0]["first_seen"];
        assert_eq!(seen["basis"], "baseline", "{seen}");
        seen["at"].as_str().unwrap().parse().unwrap()
    };
    let long = SignedDuration::from_hours(100 * 24);
    Epoch::ago(SignedDuration::ZERO).age_ledger(&home, long);
    let held = remembered_after_a_read(&home, key).0;
    // It knows the error (its families are filed in groups) and the file it was in.
    assert_eq!(held["families"].as_array().unwrap().len(), 1, "{held}");
    assert_eq!(held["databases"].as_object().unwrap().len(), 1, "{held}");

    dangle(&home);
    home.run(&["errors"]).expect(0);
    assert_eq!(remembered(&home, key).0, held);

    mend(&home);
    let again = home.run(&["errors"]).expect(0);
    assert_eq!(first_seen(&again), first_seen(&first) - long, "{again}");
}

#[test]
fn a_directory_that_cannot_be_listed_is_that_clients_failure_alone() {
    let home = home();
    let errors = home.run(&["errors"]).expect(0);
    let adopt = home.run(&["adopt", "--no-verify"]).expect(0);
    let Some(guard) = Unlistable::new(&home) else {
        return;
    };
    let partial = home.run(&["errors"]).expect(0);
    assert_others_answered(&partial, &errors);
    assert_errors_unread(entry(&partial, ERA));
    let said = warning(&partial);
    assert!(
        !said["message"].as_str().unwrap().contains("leads nowhere"),
        "{said}"
    );
    let report = home.run(&["adopt", "--no-verify"]).expect(0);
    assert_eq!(report["partial"], true, "{report}");
    for other in OTHERS {
        assert_eq!(entry(&report, other), entry(&adopt, other), "{other}");
    }
    assert_eq!(entry(&report, ERA)["addons_unreadable"], true, "{report}");
    assert_eq!(warning(&report), said, "the same error, mirrored alike");
    drop(guard);
    let again = home.run(&["errors"]).expect(0);
    assert_eq!(again["partial"], false, "{again}");
    assert_eq!(entry(&again, ERA), entry(&errors, ERA), "{again}");
}

#[test]
fn the_unreadable_client_alone_still_answers() {
    let home = home();
    home.run(&["errors"]).expect(0);
    dangle(&home);
    for command in [
        &["errors", "-t", ERA][..],
        &["errors", "--addon", "Foo", "-t", ERA],
        &["errors", "dismiss", "-t", ERA],
        &["errors", "dismiss", "--dry-run", "-t", ERA],
        &["adopt", "-t", ERA],
        &["adopt", "--dry-run", "-t", ERA],
    ] {
        let envelope = home.run(command).expect(0);
        assert_eq!(envelope["ok"], true, "{command:?}: {envelope}");
        assert_eq!(envelope["partial"], true, "{command:?}: {envelope}");
        let targets = envelope["data"]["targets"].as_array().unwrap();
        assert_eq!(targets.len(), 1, "{command:?}: {envelope}");
        assert_eq!(targets[0]["addons_unreadable"], true, "{command:?}");
        assert_eq!(envelope["commands"], json!([]), "{command:?}: {envelope}");
        warning(&envelope);
    }
}

#[test]
fn check_fails_on_a_client_it_could_not_read_and_keeps_every_entry() {
    let home = home();
    // Nothing is new anywhere, so the check passes while every client reads.
    home.run(&["errors", "dismiss"]).expect(0);
    let passing = home.run(&["errors", "--check"]).expect(0);
    assert_eq!(passing["ok"], true, "{passing}");

    dangle(&home);
    let failed = home.run(&["errors", "--check"]).expect(6);
    assert_eq!(failed["ok"], false, "{failed}");
    assert_eq!(failed["partial"], true, "{failed}");
    let error = &failed["error"];
    assert_eq!(error["code"], "check_failed", "{failed}");
    assert_eq!(
        error["details"],
        json!({"reason": "incomplete", "target": ERA}),
        "{failed}"
    );
    let message = error["message"].as_str().unwrap();
    assert!(
        message.starts_with("era's addons cannot be read, so its Lua errors were not read: "),
        "{failed}"
    );
    // The way out is the directory's, not another read.
    let said = warning(&failed);
    assert_eq!(error["fix"], said["fix"], "{failed}");
    assert_eq!(error["fix_argv"], Value::Null, "{failed}");
    assert_eq!(failed["data"]["targets"].as_array().unwrap().len(), 3);
    assert_errors_unread(entry(&failed, ERA));
    // Without the check it is the partial success.
    home.run(&["errors"]).expect(0);
}

#[test]
fn the_human_answers_name_the_unreadable_client_once() {
    let home = home();
    home.run(&["errors"]).expect(0);
    dangle(&home);

    let (lines, run) = human(&home, &["errors"]);
    for other in OTHERS {
        let line = line_of(&lines, other, &run);
        assert!(
            line.contains(" · BugGrabber · 1 error from 1 addon"),
            "{}",
            run.context()
        );
    }
    assert!(
        line_of(&lines, ERA, &run)
            .ends_with(" · Lua errors not read: its AddOns folder cannot be read"),
        "{}",
        run.context()
    );
    // BugGrabber is not offered where nothing says it is missing, nor a dismissal where
    // nothing was read.
    assert!(
        !run.stdout.contains("no Lua errors are captured")
            && !run.stdout.contains("Capture Lua errors")
            && !run.stdout.contains("errors dismiss -t era"),
        "{}",
        run.context()
    );
    let said = |run: &Run| {
        run.stdout.matches("leads nowhere").count() + run.stderr.matches("leads nowhere").count()
    };
    assert_eq!(said(&run), 1, "the cause, once: {}", run.context());

    let (lines, run) = human(&home, &["adopt", "--no-verify"]);
    for other in OTHERS {
        assert!(
            line_of(&lines, other, &run).ends_with(": 2 unmanaged"),
            "{}",
            run.context()
        );
    }
    assert!(
        line_of(&lines, ERA, &run).ends_with(": not read: its AddOns folder cannot be read"),
        "{}",
        run.context()
    );
    assert_eq!(said(&run), 1, "the cause, once: {}", run.context());

    let (lines, run) = human(&home, &["errors", "dismiss"]);
    for other in OTHERS {
        assert!(
            line_of(&lines, other, &run).contains(": dismissed 1 new error in 1 database"),
            "{}",
            run.context()
        );
    }
    assert_eq!(
        line_of(&lines, ERA, &run),
        "era: nothing dismissed: its AddOns folder cannot be read",
        "{}",
        run.context()
    );
    assert_eq!(said(&run), 1, "the cause, once: {}", run.context());
}

#[test]
fn a_dismissal_acknowledges_the_other_clients_and_nothing_of_the_unreadable_one() {
    let home = home();
    let whole = home.run(&["errors"]).expect(0);
    let key = entry(&whole, ERA)["target"]["key"].as_str().unwrap();
    let held = remembered_after_a_read(&home, key);
    dangle(&home);

    let preview = home.run(&["errors", "dismiss", "--dry-run"]).expect(0);
    let dismissed = home.run(&["errors", "dismiss"]).expect(0);
    for envelope in [&preview, &dismissed] {
        assert_eq!(envelope["partial"], true, "{envelope}");
        for other in OTHERS {
            let done = entry(envelope, other);
            assert_eq!(done["addons_unreadable"], false, "{done}");
            assert_eq!(done["acknowledged"].as_array().unwrap().len(), 1);
            assert_eq!(done["errors"], 1, "{done}");
        }
        let era = entry(envelope, ERA);
        assert_eq!(
            (
                &era["addons_unreadable"],
                &era["acknowledged"],
                &era["skipped"],
                &era["errors"]
            ),
            (&json!(true), &json!([]), &json!([]), &json!(0)),
            "{era}"
        );
        warning(envelope);
    }
    assert_eq!(remembered(&home, key), held);

    // Era reads again: its error was never acknowledged, the others' were.
    mend(&home);
    let after = home.run(&["errors"]).expect(0);
    assert_eq!(after["partial"], false, "{after}");
    assert_eq!(entry(&after, ERA), entry(&whole, ERA), "{after}");
    for other in OTHERS {
        let read = entry(&after, other);
        assert_eq!(read["summary"]["new"], 0, "{read}");
        assert!(read["dismissed_at"].is_string(), "{read}");
    }
}

#[test]
fn the_adopt_report_lists_the_other_clients_folders_and_names_each_client_to_adopt_on() {
    let home = home();
    let apply = |args: &[&str]| -> (String, Vec<String>) {
        let argv = [&["omaddons", "adopt", "--apply"], args].concat();
        (
            "adopt".to_owned(),
            argv.into_iter().map(str::to_owned).collect(),
        )
    };
    let adopts = |envelope: &Value| -> Vec<(String, Vec<String>)> {
        let all = commands_of(envelope).into_iter();
        all.filter(|(action, _)| action == "adopt").collect()
    };
    let whole = home.run(&["adopt", "--no-verify"]).expect(0);
    assert_eq!(whole["partial"], false, "{whole}");
    for id in ["classic", ERA, "retail"] {
        let found = entry(&whole, id);
        assert_eq!(found["unmanaged"], 2, "{found}");
        let tiers: Vec<(&str, &str)> = found["groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| (g["name"].as_str().unwrap(), g["tier"].as_str().unwrap()))
            .collect();
        assert_eq!(tiers, [("Bar", "identified"), ("Loose", "unknown")]);
    }
    // Every client has something to adopt: one command for all of them.
    assert_eq!(adopts(&whole), [apply(&[])], "{whole}");

    dangle(&home);
    for command in [
        &["adopt", "--no-verify"][..],
        &["adopt", "--no-verify", "--dry-run"],
    ] {
        let report = home.run(command).expect(0);
        assert_others_answered(&report, &whole);
        let era = entry(&report, ERA);
        assert_eq!(
            (&era["unmanaged"], &era["groups"], &era["failed"]),
            (&json!(0), &json!([]), &json!([])),
            "{era}"
        );
        // The command for all of them would be refused (below), so each client there is
        // something to adopt on is named.
        assert_eq!(
            adopts(&report),
            [apply(&["-t", "classic"]), apply(&["-t", "retail"])],
            "{report}"
        );
    }

    // A run that would adopt is a change the unreadable client cannot be worked out for:
    // refused whole, with that client's error, and nothing adopted anywhere.
    let refused = home.run(&["adopt", "--apply", "--no-verify"]).expect(1);
    assert_eq!(refused["error"]["code"], "io", "{refused}");
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("is a link that leads nowhere"),
        "{refused}"
    );
    let list = home.run(&["list", "-t", "retail"]).expect(0);
    let managed = list["data"]["targets"][0]["addons"].as_array().unwrap();
    assert_eq!(managed.len(), 1, "{list}");
    // Each command the report gave runs.
    for (_, argv) in [apply(&["-t", "classic"]), apply(&["-t", "retail"])] {
        let mut args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
        args.push("--no-verify");
        let adopted = home.run(&args).expect(0);
        assert_eq!(adopted["data"]["summary"]["failed"], 0, "{adopted}");
        assert_eq!(adopted["data"]["summary"]["changed"], 1, "{adopted}");
    }
}

// ---------------------------------------------------------------------------------------
// A folder of the client's `WTF` that cannot be listed (omad-lt1c6): BugGrabber's files
// behind it were not looked for, so the read did not cover the client.

/// The folders the walk for BugGrabber's files lists on Era, outermost first: its `WTF`,
/// `Account`, the account folder and its `SavedVariables`.
fn wtf_folders(home: &Home) -> [(&'static str, PathBuf); 4] {
    let wtf = home.client(ERA_DIR).join("WTF");
    let accounts = wtf.join("Account");
    let account = fs::read_dir(&accounts)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let saved = account.join("SavedVariables");
    [
        ("WTF", wtf),
        ("Account", accounts),
        ("the account folder", account),
        ("SavedVariables", saved),
    ]
}

/// A folder with mode 000 until dropped (so the home can be removed).
struct Closed(PathBuf);

impl Closed {
    /// `None` when this user lists it anyway (root): the case cannot be made.
    fn new(dir: &std::path::Path) -> Option<Self> {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o000)).unwrap();
        let guard = Self(dir.to_path_buf());
        fs::read_dir(&guard.0).is_err().then_some(guard)
    }
}

impl Drop for Closed {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
}

/// The one warning about a client whose `WTF` could not be listed whole: about Era alone,
/// counting the folders, and naming no account.
fn unlisted_warning<'a>(envelope: &'a Value, account: &str) -> &'a Value {
    let found: Vec<&Value> = envelope["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["code"] == "errors_partial")
        .collect();
    assert_eq!(found.len(), 1, "one warning about the client: {envelope}");
    assert_eq!(found[0]["targets"], json!([ERA]), "{envelope}");
    let message = found[0]["message"].as_str().unwrap();
    assert!(
        message.contains("1 folder") && message.contains(ERA) && !message.contains(account),
        "{message}"
    );
    found[0]
}

/// Era's `errors` block in `status`.
fn status_errors(home: &Home, args: &[&str]) -> Value {
    let status = home.run(args).expect(0);
    status["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == ERA)
        .unwrap_or_else(|| panic!("no row for {ERA}: {status}"))["errors"]
        .clone()
}

/// Each folder on the way to BugGrabber's files, closed alone: `errors` answers for the
/// other clients as before; Era's entry counts the folder it could not list, reports no
/// error and offers no BugGrabber install on the strength of a folder it did not look
/// into; one `errors_partial` warning says so without an account's name; `status` calls
/// the client's errors unreadable, live and cached; and once the folder lists again the
/// answer is the one from before, the same error still new.
#[test]
fn a_wtf_folder_that_cannot_be_listed_is_not_read_as_no_errors() {
    for at in 0..4 {
        let home = home();
        let whole = home.run(&["errors"]).expect(0);
        assert_eq!(entry(&whole, ERA)["summary"]["new"], 1, "{whole}");
        assert_eq!(
            entry(&whole, ERA)["files"]["skipped"]["unlistable"],
            0,
            "{whole}"
        );
        let (what, dir) = wtf_folders(&home)[at].clone();
        let account = wtf_folders(&home)[2]
            .1
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let Some(guard) = Closed::new(&dir) else {
            return;
        };

        let partial = home.run(&["errors"]).expect(0);
        for other in OTHERS {
            assert_eq!(entry(&partial, other), entry(&whole, other), "{what}");
        }
        let era = entry(&partial, ERA);
        assert_eq!(era["addons_unreadable"], false, "{what}: {era}");
        assert_eq!(
            era["files"]["skipped"],
            json!({"symlinked": 0, "two_spellings": 0, "unlistable": 1}),
            "{what}: {era}"
        );
        assert_eq!(
            (&era["files"]["read"], &era["summary"]["entries"]),
            (&json!(0), &json!(0)),
            "{what}: {era}"
        );
        unlisted_warning(&partial, &account);
        for (action, argv) in commands_of(&partial) {
            assert!(
                !(action == "install_buggrabber" && argv.iter().any(|a| a == ERA)),
                "{what}: BugGrabber is offered on {ERA}: {argv:?}"
            );
        }
        // Unreadable, never a clean zero that reads as "no errors": live and cached.
        for args in [&["status"][..], &["status", "--cached"]] {
            let errors = status_errors(&home, args);
            assert_eq!(errors["state"], "unreadable", "{what} {args:?}: {errors}");
            assert_eq!(errors["new"], 0, "{what} {args:?}: {errors}");
        }

        drop(guard);
        let again = home.run(&["errors"]).expect(0);
        assert_eq!(again["warnings"], json!([]), "{what}: {again}");
        for id in ["classic", ERA, "retail"] {
            assert_eq!(entry(&again, id), entry(&whole, id), "{what}: {id}");
        }
    }
}

/// `--check` cannot certify a client whose `WTF` it could not look into: with nothing new
/// anywhere it fails on that client as an incomplete read, and passes again once the
/// folder lists.
#[test]
fn check_fails_on_a_client_whose_wtf_could_not_be_listed() {
    let home = home();
    home.run(&["errors", "dismiss"]).expect(0);
    home.run(&["errors", "--check"]).expect(0);
    let (_, wtf) = wtf_folders(&home)[0].clone();
    let Some(guard) = Closed::new(&wtf) else {
        return;
    };
    let failed = home.run(&["errors", "--check"]).expect(6);
    let error = &failed["error"];
    assert_eq!(error["code"], "check_failed", "{failed}");
    assert_eq!(
        error["details"],
        json!({"reason": "incomplete", "target": ERA}),
        "{failed}"
    );
    assert_eq!(failed["data"]["targets"].as_array().unwrap().len(), 3);
    drop(guard);
    home.run(&["errors", "--check"]).expect(0);
}

/// A walk that could not list a folder covered less than the client: with every time the
/// ledger holds 100 days old, such a run forgets nothing of it, and the error is still
/// the one first seen back then when the folder lists again.
#[test]
fn a_run_that_could_not_list_a_wtf_folder_forgets_nothing_the_ledger_knew() {
    for at in [0, 3] {
        let home = home();
        let first = home.run(&["errors"]).expect(0);
        let key = entry(&first, ERA)["target"]["key"].as_str().unwrap();
        let first_seen = |envelope: &Value| -> Timestamp {
            let seen = &entry(envelope, ERA)["addons"][0]["errors"][0]["first_seen"];
            assert_eq!(seen["basis"], "baseline", "{seen}");
            seen["at"].as_str().unwrap().parse().unwrap()
        };
        let long = SignedDuration::from_hours(100 * 24);
        Epoch::ago(SignedDuration::ZERO).age_ledger(&home, long);
        let known = |home: &Home| {
            let held = remembered_after_a_read(home, key);
            (
                held.0["families"].as_array().unwrap().len(),
                held.0["databases"].as_object().unwrap().len(),
                held.1["databases"].as_array().unwrap().len(),
            )
        };
        assert_eq!(known(&home), (1, 1, 1));

        let (what, dir) = wtf_folders(&home)[at].clone();
        let Some(guard) = Closed::new(&dir) else {
            return;
        };
        home.run(&["errors"]).expect(0);
        assert_eq!(known(&home), (1, 1, 1), "{what}");

        drop(guard);
        let again = home.run(&["errors"]).expect(0);
        assert_eq!(
            first_seen(&again),
            first_seen(&first) - long,
            "{what}: {again}"
        );
        assert_eq!(entry(&again, ERA)["summary"]["new"], 1, "{what}: {again}");
    }
}

/// A folder that is not there is not one that could not be listed: a client with no
/// `WTF` at all, or an account that never saved a variable, is read whole, with nothing
/// to report and no warning. A `WTF` that is a link leading nowhere is there and cannot
/// be looked into, and counts.
#[test]
fn a_wtf_folder_that_is_not_there_reads_whole_and_a_dead_link_does_not() {
    for (case, unlistable) in [("no WTF", 0), ("no SavedVariables", 0), ("a dead link", 1)] {
        let home = home();
        let [(_, wtf), _, _, (_, saved)] = wtf_folders(&home);
        match case {
            "no WTF" => fs::remove_dir_all(&wtf).unwrap(),
            "no SavedVariables" => fs::remove_dir_all(&saved).unwrap(),
            _ => {
                fs::rename(&wtf, wtf.with_file_name("WTF.kept")).unwrap();
                symlink(home.env.root().join("unmounted/WTF"), &wtf).unwrap();
            }
        }
        let envelope = home.run(&["errors"]).expect(0);
        let era = entry(&envelope, ERA);
        assert_eq!(
            (&era["capture"], &era["files"]["skipped"]["unlistable"]),
            (&json!("none"), &json!(unlistable)),
            "{case}: {era}"
        );
        let warned = envelope["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|w| w["code"] == "errors_partial")
            .count();
        assert_eq!(warned, unlistable, "{case}: {envelope}");
        let offered = commands_of(&envelope)
            .iter()
            .any(|(action, argv)| action == "install_buggrabber" && argv.iter().any(|a| a == ERA));
        assert_eq!(offered, unlistable == 0, "{case}: {envelope}");
        let state = &status_errors(&home, &["status"])["state"];
        let expected = if unlistable == 0 { "ok" } else { "unreadable" };
        assert_eq!(state, expected, "{case}");
    }
}
