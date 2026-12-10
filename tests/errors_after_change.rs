//! e2e suite: `errors` judges each newly appeared error and names the change before it (RG-16)
//!
//! Design 7.1.7 (phases 3 and 4) and 7.3.1: after recording what it read, `errors` judges
//! every watched appearance still owed a judgment, outside any lock, reading history once
//! and only when one is owed, and stores each verdict in a second session. An error then
//! carries `after_change` (the change, its grade, its evidence and what is true now) and
//! `judgment` (where the judgment stands); its addon carries the strongest current
//! `high` or `medium` link. A complete judgment is kept as made; a deferred one is tried
//! again. A verdict reaches only the exact fingerprints of its cluster.
//!
//! The changes run here and now, so the game's writes are real ones made after them, and
//! each error's own unix time is a whole second after the change (`a_second_later`). The
//! judge's tables are unit tests in `src/errors/suspect/judge_tests.rs`; the adapter's
//! and the view's are in `src/app/errors_ledger.rs`; RG-19 owns the scenario suite.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;
use crate::validate;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use common::addons::{addon_folder, toc};
use common::buggrabber::{BugDb, BugEntry, TimeKind, Writer, stack_era_c, write_files};
use common::engine::{Scene, folder};
use common::epoch::Epoch;
use common::home::Run;
use jiff::{SignedDuration, Timestamp};
use omaddons::errors::ledger::{ErrorsLedger, TargetLedger};
use omaddons::errors::sanitize::{self, normalized, strict_message};
use omaddons::state::paths::{ClientPaths, Paths};
use serde_json::{Value, json};

fn paths(s: &Scene) -> Paths {
    let env = &s.home.env;
    Paths::with_roots(env.home(), env.config(), env.state(), env.cache())
}

/// The client's one ledger entry.
fn retail(s: &Scene) -> TargetLedger {
    let bytes = fs::read(paths(s).errors_ledger()).unwrap();
    let ledger: ErrorsLedger = serde_json::from_slice(&bytes).unwrap();
    ledger.targets.into_values().next().unwrap()
}

/// The game saves `db`; the file is then left past the ledger's racy slack.
fn save(s: &Scene, db: &BugDb) {
    write_files(&s.home.client("_retail_").join("WTF"), &[db.file()]);
    std::thread::sleep(Duration::from_millis(60));
}

/// A unix second after every change made so far: an error's own time, which BugGrabber
/// keeps in whole seconds, must not fall before the change that preceded it. It returns
/// 50 ms into that second, so the file the game then writes is stamped after it too:
/// file times come from a coarse clock that can trail the precise one by milliseconds.
fn a_second_later() -> i64 {
    let next = Timestamp::now().as_second() + 1;
    let settled = Timestamp::from_second(next).unwrap() + SignedDuration::from_millis(50);
    while Timestamp::now() < settled {
        std::thread::sleep(Duration::from_millis(10));
    }
    next
}

/// `attempt to index a nil value` at `folder`'s `core.lua:<line>`, last in `session` at
/// the unix time `when`, `counter` times.
fn error(folder: &str, line: u32, session: u32, when: i64, counter: u32) -> BugEntry {
    let message = format!(
        "{} attempt to index a nil value",
        stack_era_c(folder, "core.lua", line)
    );
    BugEntry::new(&message, session, (TimeKind::Unix, when)).counter(counter)
}

/// `omaddons errors -t retail <extra> --json`, which must succeed with an envelope valid
/// against its schemas.
pub(crate) fn errors(s: &Scene, extra: &[&str]) -> (Value, Run) {
    let mut argv = vec!["errors", "-t", "retail"];
    argv.extend_from_slice(extra);
    let run = s.home.run(&argv);
    let envelope = run.expect(0);
    if let Err(failures) = validate::validate_envelope(&envelope, &run.stderr) {
        panic!("errors' envelope does not validate:\n{failures}"); // ubs:ignore — the test's own failure
    }
    (envelope, run)
}

/// The human output of `omaddons errors -t retail`.
fn human(s: &Scene) -> String {
    let argv: Vec<String> = ["errors", "-t", "retail"].map(str::to_owned).to_vec();
    let run = s.home.exec(&argv);
    assert_eq!(run.code, 0, "{}", run.stderr);
    run.stdout
}

fn addons(envelope: &Value) -> Vec<Value> {
    envelope["data"]["targets"][0]["addons"]
        .as_array()
        .unwrap()
        .clone()
}

/// The error at `folder`'s `core.lua:<line>`.
fn at_line(envelope: &Value, folder: &str, line: u32) -> Value {
    let want = format!("{folder}/core.lua:{line}");
    addons(envelope)
        .iter()
        .flat_map(|a| a["errors"].as_array().unwrap().clone())
        .find(|e| e["location"].as_str().is_some_and(|l| l.ends_with(&want)))
        .unwrap_or_else(|| panic!("no error at {want}: {envelope}")) // ubs:ignore — the test's own failure
}

/// The row of `addon`.
pub(crate) fn addon(envelope: &Value, name: &str) -> Value {
    addons(envelope)
        .into_iter()
        .find(|a| a["addon"] == name)
        .unwrap_or_else(|| panic!("no addon {name}: {envelope}")) // ubs:ignore — the test's own failure
}

/// The tx of the newest history line of `kind`.
fn last_tx(s: &Scene, kind: &str) -> String {
    let text = fs::read_to_string(s.home.state().join("history.jsonl")).unwrap();
    text.lines()
        .rev()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .find(|l| l["kind"] == kind)
        .unwrap()["tx"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Moves every history line's time back by `by`: changes made that long ago.
fn age_history(s: &Scene, by: SignedDuration) {
    let path = s.home.state().join("history.jsonl");
    let text = fs::read_to_string(&path).unwrap();
    let mut aged = String::new();
    for line in text.lines() {
        let mut entry: Value = serde_json::from_str(line).unwrap();
        let at: Timestamp = entry["at"].as_str().unwrap().parse().unwrap();
        entry["at"] = json!((at - by).to_string());
        aged.push_str(&serde_json::to_string(&entry).unwrap());
        aged.push('\n');
    }
    fs::write(&path, aged).unwrap();
}

/// Foo 1 installed from its release three weeks ago, past the judge's window; then
/// BugGrabber's file saved in session 5 with nothing in it and read by a first `errors`:
/// the ledger's first read.
pub(crate) fn foo_installed() -> Scene {
    let s = Scene::new();
    s.release("foo", "v1", &[folder("Foo", &[])]);
    s.ok(&["install", "gh:o/foo", "-t", "retail"]);
    age_history(&s, SignedDuration::from_hours(21 * 24));
    save(&s, &BugDb::new(Writer::Modern, 5));
    errors(&s, &[]);
    s
}

/// `update` takes Foo to `tag`, its light read leaving a mark of session 5.
fn update_foo(s: &Scene, tag: &str) {
    s.release("foo", tag, &[folder("Foo", &[])]);
    s.ok(&["update", "-t", "retail", "--refresh"]);
}

/// Foo updated to v2 with the game closed, then an error Foo never threw, seven times in
/// the first session after: design 5.1. Returns the error's own time.
pub(crate) fn regression(s: &Scene) -> i64 {
    update_foo(s, "v2");
    let when = a_second_later();
    save(
        s,
        &BugDb::new(Writer::Modern, 6).entry(error("Foo", 12, 6, when, 7)),
    );
    when
}

/// `link` with what changes from run to run in place of its values.
fn shape(link: &Value) -> Value {
    let mut link = link.clone();
    for key in ["tx", "run", "at", "judged_at"] {
        if link[key].is_string() {
            link[key] = json!(format!("<{key}>"));
        }
    }
    if link["evidence"]["gap_s"].is_u64() {
        link["evidence"]["gap_s"] = json!("<gap_s>");
    }
    link
}

#[test]
fn a_direct_update_followed_by_a_new_error_names_the_update_and_keeps_the_judgment() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    log.step("Foo updated to v2, then a new error in its first session (design 5.1)");
    let when = regression(&s);
    let update = last_tx(&s, "update");
    let (first, _) = errors(&s, &[]);
    let e = at_line(&first, "Foo", 12);
    log.json("the error", &e);
    assert_eq!(e["first_seen"]["basis"], "observed");
    assert_eq!(
        e["first_seen"]["onset_by_at"],
        json!(Timestamp::from_second(when).unwrap().to_string())
    );
    assert_eq!(e["judgment"], json!({"state": "complete", "gap": null}));
    let link = &e["after_change"];
    let fingerprint = e["fingerprint"].as_str().unwrap();
    assert_eq!(link["tx"], update.as_str());
    assert_eq!(
        shape(link),
        json!({
            "tx": "<tx>", "run": "<run>", "kind": "update", "at": "<at>", "actor": "agent",
            "relation": "own", "confidence": "high", "state": "current", "algorithm": 1,
            "judged_at": "<judged_at>",
            "changed": [{
                "addon": "Foo", "change": "updated", "from_version": "v1", "to_version": "v2",
                "from_release": {"source": "gh:o/foo", "tag": "v1"},
                "to_release": {"source": "gh:o/foo", "tag": "v2"},
                "still_installed": true,
            }],
            "evidence": {
                "gap_s": "<gap_s>", "exact": false, "same_session": false, "clean_sessions": 0,
                "client_update": null, "other_changes": 0, "unknowns": [],
            },
            // RG-40: the way back, naming the transaction it goes back from; RG-80: the
            // word that the link is wrong, last.
            "commands": [{
                "action": "rollback",
                "argv": ["omaddons", "skip", "Foo", "--back", "--tx", update, "-t", "retail"],
                "command": format!("omaddons skip Foo --back --tx {update} -t retail"),
                "destructive": true,
            }, {
                "action": "reject_link",
                "argv": ["omaddons", "errors", "reject", fingerprint, "--tx", update, "-t", "retail"],
                "command": format!("omaddons errors reject {fingerprint} --tx {update} -t retail"),
                "destructive": false,
            }],
        }),
        "design 5.1's shape"
    );
    assert_eq!(
        addon(&first, "Foo")["after_change"],
        json!({
            "tx": update, "kind": "update", "at": link["at"], "addon": "Foo",
            "relation": "own", "confidence": "high",
        })
    );
    let text = human(&s);
    log.json("human", &text);
    for want in [
        format!("in the first session after update {update}"),
        "that update replaced Foo v1 → v2 · likely".to_owned(),
    ] {
        assert!(text.contains(&want), "{want:?} in:\n{text}");
    }

    log.step("a second run reads no history and returns the same link");
    let (second, run) = errors(&s, &["-vv"]);
    assert!(
        run.stderr.contains("errors ledger: judged 0"),
        "{}",
        run.stderr
    );
    assert_eq!(at_line(&second, "Foo", 12)["after_change"], *link);

    log.step("Foo moves on to v3: the link stays, its release is no longer installed");
    update_foo(&s, "v3");
    let (moved, _) = errors(&s, &[]);
    let kept = &at_line(&moved, "Foo", 12)["after_change"];
    assert_eq!(
        (&kept["judged_at"], &kept["changed"][0]["still_installed"]),
        (&link["judged_at"], &json!(false))
    );
}

#[test]
fn an_error_no_change_preceded_has_no_link() {
    let log = common::tlog::tlog!();
    let s = Scene::new();
    log.env(&s);
    addon_folder(&s.addons(), "Foo", &[("Foo.toc", &toc("120105", &[]))], &[]);
    save(&s, &BugDb::new(Writer::Modern, 5));
    errors(&s, &[]);
    let when = a_second_later();
    save(
        &s,
        &BugDb::new(Writer::Modern, 6).entry(error("Foo", 12, 6, when, 1)),
    );
    let (v, _) = errors(&s, &[]);
    let e = at_line(&v, "Foo", 12);
    log.json("the error", &e);
    assert_eq!(e["first_seen"]["basis"], "observed");
    assert_eq!(e["judgment"], json!({"state": "complete", "gap": null}));
    assert_eq!(e["after_change"], Value::Null);
    assert_eq!(addon(&v, "Foo")["after_change"], Value::Null);
}

#[test]
fn a_judgment_waits_for_an_unreadable_history_and_outlives_a_pruned_snapshot() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    regression(&s);
    let update = last_tx(&s, "update");
    log.step("Bar installed after the error: its light read records the appearance");
    s.run(&s.install_args("gh:o/bar", "bar"), "").expect(0);
    let cluster = retail(&s).clusters.into_values().next().unwrap();
    assert!(cluster.judgment.is_none(), "{cluster:?}");

    log.step("history.jsonl unreadable: the judgment is deferred, the run succeeds");
    let history = s.home.state().join("history.jsonl");
    fs::set_permissions(&history, fs::Permissions::from_mode(0o000)).unwrap();
    let (deferred, _) = errors(&s, &[]);
    let text = human(&s);
    fs::set_permissions(&history, fs::Permissions::from_mode(0o644)).unwrap();
    let e = at_line(&deferred, "Foo", 12);
    log.json("the error", &e);
    assert_eq!(
        (&e["judgment"], &e["after_change"]),
        (
            &json!({"state": "deferred", "gap": "history_unreadable"}),
            &Value::Null
        )
    );
    assert!(
        text.contains("it looks for the change before this at the next read"),
        "{text}"
    );

    log.step("the update's snapshot pruned; history readable again: judged from its line");
    let snapshots = ClientPaths::new(s.home.client("_retail_")).snapshots_dir();
    let mut pruned = 0;
    for dir in fs::read_dir(&snapshots).unwrap() {
        let dir = dir.unwrap().path();
        if dir.to_string_lossy().contains(&update) {
            fs::remove_dir_all(&dir).unwrap();
            pruned += 1;
        }
    }
    assert_eq!(
        pruned,
        1,
        "the update's snapshot in {}",
        snapshots.display()
    );
    let (judged, _) = errors(&s, &[]);
    let link = &at_line(&judged, "Foo", 12)["after_change"];
    log.json("the link", link);
    assert_eq!(
        (&link["tx"], &link["confidence"]),
        (&json!(update), &json!("high"))
    );
    assert_eq!(
        (
            &link["changed"][0]["from_version"],
            &link["changed"][0]["to_version"]
        ),
        (&json!("v1"), &json!("v2")),
        "the versions the update's history line recorded"
    );
}

/// Foo requires Lib; both installed at v1, then the file's first read; then Lib updated
/// to v2 and a new error in Foo in the first session after.
fn library_regression() -> Scene {
    let s = Scene::new();
    s.release("lib", "v1", &[folder("Lib", &[])]);
    s.release("foo", "v1", &[folder("Foo", &["Lib"])]);
    s.ok(&["install", "gh:o/lib", "gh:o/foo", "-t", "retail"]);
    // Installed three weeks ago, past the judge's window, as `foo_installed`: an install
    // with no mark inside it might itself have been the change (RG-40's rival rule).
    age_history(&s, SignedDuration::from_hours(21 * 24));
    save(&s, &BugDb::new(Writer::Modern, 5));
    errors(&s, &[]);
    s.release("lib", "v2", &[folder("Lib", &[])]);
    s.ok(&["update", "-t", "retail", "--refresh"]);
    let when = a_second_later();
    save(
        &s,
        &BugDb::new(Writer::Modern, 6).entry(error("Foo", 12, 6, when, 3)),
    );
    s
}

#[test]
fn a_dependency_updated_again_since_is_not_asserted_from_the_inventory_now() {
    let log = common::tlog::tlog!();
    log.step("control: Lib's update is the dependency Foo's error followed");
    let control = library_regression();
    log.env(&control);
    let (v, _) = errors(&control, &[]);
    let link = &at_line(&v, "Foo", 12)["after_change"];
    log.json("the link", link);
    assert_eq!(
        (
            &link["relation"],
            &link["confidence"],
            &link["changed"][0]["addon"]
        ),
        (&json!("dependency"), &json!("medium"), &json!("Lib"))
    );

    log.step("Lib updated again before the first errors run: the edge is not asserted");
    let s = library_regression();
    s.release("lib", "v3", &[folder("Lib", &[])]);
    s.ok(&["update", "-t", "retail", "--refresh"]);
    let (v, _) = errors(&s, &[]);
    let link = &at_line(&v, "Foo", 12)["after_change"];
    log.json("the link", link);
    assert_ne!(link["relation"], "dependency");
    let unknowns: BTreeSet<&str> = link["evidence"]["unknowns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u.as_str().unwrap())
        .collect();
    assert!(unknowns.contains("dependencies"), "{unknowns:?}");
}

/// LibX installed; then Foo throws an error; then, before any read finds it, an update
/// gives Foo a TOC that requires LibX. The TOC on disk is not the one loaded when the
/// error began, so the install of LibX is never named through it.
#[test]
fn a_dependency_read_from_a_toc_installed_after_the_error_is_not_asserted() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    log.step("LibX installed: the only change before the error");
    s.release("libx", "v1", &[folder("LibX", &[])]);
    s.ok(&["install", "gh:o/libx", "-t", "retail"]);
    let when = a_second_later();
    log.step("after the error, Foo updated to a release whose TOC requires LibX");
    s.release("foo", "v2", &[folder("Foo", &["LibX"])]);
    s.ok(&["update", "-t", "retail", "--refresh"]);
    log.step("the game saves the error, timed before the update");
    save(
        &s,
        &BugDb::new(Writer::Modern, 6).entry(error("Foo", 12, 6, when, 1)),
    );
    let (v, _) = errors(&s, &[]);
    let e = at_line(&v, "Foo", 12);
    log.json("the error", &e);
    assert_eq!(
        e["first_seen"]["onset_by_at"],
        json!(Timestamp::from_second(when).unwrap().to_string())
    );
    let link = &e["after_change"];
    assert_ne!(link["relation"], "dependency", "{link}");
    assert!(
        link.is_null() || link["confidence"] == "low",
        "no link above low: {link}"
    );
    if !link.is_null() {
        let unknowns: BTreeSet<&str> = link["evidence"]["unknowns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| u.as_str().unwrap())
            .collect();
        assert!(unknowns.contains("dependencies"), "{unknowns:?}");
        assert_eq!(ways_back(&v), vec![]);
    }
    assert_eq!(addon(&v, "Foo")["after_change"], Value::Null);
}

#[test]
fn another_error_of_the_shape_inherits_nothing() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    let when = regression(&s);
    errors(&s, &[]);
    log.step("the same bug two lines down: one family, another fingerprint");
    save(
        &s,
        &BugDb::new(Writer::Modern, 7)
            .entry(error("Foo", 12, 6, when, 7))
            .entry(error("Foo", 14, 7, a_second_later(), 1)),
    );
    let (v, _) = errors(&s, &[]);
    let (a, b) = (at_line(&v, "Foo", 12), at_line(&v, "Foo", 14));
    log.json("the second error", &b);
    assert_eq!(b["first_seen"]["basis"], "related");
    assert_eq!(b["first_seen"]["related_fingerprint"], a["fingerprint"]);
    assert_eq!(
        (&b["after_change"], &b["judgment"]),
        (&Value::Null, &Value::Null)
    );
    assert!(a["after_change"].is_object());
}

#[test]
fn a_cluster_does_not_stretch_past_its_members() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    update_foo(&s, "v2");
    log.step("seventeen errors of one family appear at once");
    // A cluster keeps the first sixteen fingerprints in sorted order: the one left out is
    // the greatest. It occurs most often, so the view (ten per addon, most frequent
    // first) shows it. Its fingerprint is worked out as `observe` makes one.
    let fingerprint = |line: u32| {
        let entry = error("Foo", line, 6, 0, 1);
        let message = &entry.message;
        let location = strict_message(message).location.map(|l| normalized(&l));
        sanitize::fingerprint(&normalized(message), location.as_deref())
    };
    let left_out = (1..=17).max_by_key(|line| fingerprint(*line)).unwrap();
    let when = a_second_later();
    let mut db = BugDb::new(Writer::Modern, 6);
    for line in 1..=17 {
        let counter = if line == left_out { 9 } else { 1 };
        db = db.entry(error("Foo", line, 6, when, counter));
    }
    save(&s, &db);
    let (v, _) = errors(&s, &[]);
    let cluster = retail(&s).clusters.into_values().next().unwrap();
    assert_eq!((cluster.fingerprints.len(), cluster.overflowed), (16, true));
    let shown: Vec<Value> = addon(&v, "Foo")["errors"].as_array().unwrap().clone();
    let (members, others): (Vec<&Value>, Vec<&Value>) = shown.iter().partition(|e| {
        cluster
            .fingerprints
            .iter()
            .any(|f| e["fingerprint"] == f.as_str())
    });
    log.json("the errors not in the cluster", &others);
    assert_eq!(
        others.len(),
        1,
        "the seventeenth is among the {} shown",
        shown.len()
    );
    for e in members {
        assert_eq!(e["after_change"]["confidence"], "high", "{e}");
    }
    for e in &others {
        assert_eq!(e["first_seen"]["basis"], "related", "{e}");
        assert_eq!(
            (&e["after_change"], &e["judgment"]),
            (&Value::Null, &Value::Null)
        );
    }
}

#[test]
fn a_link_past_its_freshness_or_its_file_is_history_only() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    regression(&s);
    errors(&s, &[]);

    log.step("the ledger aged 31 days: the link is expired, and off the addon's row");
    Epoch::ago(SignedDuration::ZERO).age_ledger(&s.home, SignedDuration::from_hours(31 * 24));
    let (v, _) = errors(&s, &[]);
    let e = at_line(&v, "Foo", 12);
    assert_eq!(e["after_change"]["state"], "expired");
    assert_eq!(addon(&v, "Foo")["after_change"], Value::Null);
    assert!(human(&s).contains("more than 30 days ago"));
}

#[test]
fn a_link_whose_file_was_put_back_is_history_only() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    regression(&s);
    errors(&s, &[]);
    log.step("WTF/ backed up, then put back: the file's lifetime ends");
    let created = s.ok(&["backup", "create", "-t", "retail"]);
    let id = created["data"]["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    s.ok(&["backup", "restore", &id, "-t", "retail"]);
    let (v, _) = errors(&s, &[]);
    let e = at_line(&v, "Foo", 12);
    log.json("the error", &e);
    assert_eq!(e["after_change"]["state"], "database_replaced");
    assert_eq!(addon(&v, "Foo")["after_change"], Value::Null);
}

/// A restore waits out the racy slack for the files it puts back before it commits, as
/// an install does (M2-D16), so a read right after it, whatever the machine's speed,
/// proves the restored file and starts its new lifetime. Before, a fast machine read the
/// file within the slack: the read proved nothing, the replaced file's link stayed
/// `current`, and what the file brought back was not a baseline (omad-1e7ka). This holds
/// the guarantee itself; a slow machine passed the read-after tests without it.
#[test]
fn a_restore_settles_the_files_it_puts_back_before_it_commits() {
    use std::os::unix::fs::MetadataExt;
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    regression(&s);
    errors(&s, &[]);
    let started_before = retail(&s).databases.values().next().unwrap().started_at;
    let created = s.ok(&["backup", "create", "-t", "retail"]);
    let id = created["data"]["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    log.step("restored, and nothing read after it yet");
    s.ok(&["backup", "restore", &id, "-t", "retail"]);
    let history = fs::read_to_string(paths(&s).history_file()).unwrap();
    let line: Value = serde_json::from_str(history.lines().last().unwrap()).unwrap();
    assert_eq!(line["kind"], "restore");
    let committed: Timestamp = line["at"].as_str().unwrap().parse().unwrap();
    let rel = BugDb::new(Writer::Modern, 6).file().rel;
    let restored = s.home.client("_retail_").join("WTF").join(rel);
    let meta = fs::metadata(&restored).unwrap();
    let ctime_ns = i128::from(meta.ctime()) * 1_000_000_000 + i128::from(meta.ctime_nsec());
    log.json(
        "the restored file and the commit",
        &json!({"ctime_ns": ctime_ns.to_string(), "committed": committed.to_string()}),
    );
    assert!(
        ctime_ns + omaddons::limits::RACY_SLACK_NS <= committed.as_nanosecond(),
        "the file put back was settled when the restore committed"
    );
    let (v, _) = errors(&s, &[]);
    let db = retail(&s).databases.values().next().unwrap().clone();
    assert!(
        db.started_at > started_before,
        "the read right after the restore started the restored file's lifetime"
    );
    assert_eq!(db.unproved_stamp, None, "and proved it");
    assert_eq!(
        at_line(&v, "Foo", 12)["after_change"]["state"],
        "database_replaced"
    );
}

#[test]
fn a_weak_link_stays_off_the_addon_s_row() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    addon_folder(&s.addons(), "Bar", &[("Bar.toc", &toc("120105", &[]))], &[]);
    errors(&s, &[]);
    update_foo(&s, "v2");
    log.step("an error in Bar, which no change touched, right after Foo's update");
    let when = a_second_later();
    save(
        &s,
        &BugDb::new(Writer::Modern, 6).entry(error("Bar", 3, 6, when, 1)),
    );
    let (v, _) = errors(&s, &[]);
    let link = &at_line(&v, "Bar", 3)["after_change"];
    log.json("the link", link);
    assert_eq!(
        (&link["relation"], &link["confidence"]),
        (&json!("none"), &json!("low"))
    );
    assert_eq!(addon(&v, "Bar")["after_change"], Value::Null);
    let text = human(&s);
    assert!(
        text.contains("(only the order in time connects them) · weak"),
        "{text}"
    );
}

// ---------------------------------------------------------------------------------------
// `status` shows a link from the errors memo, checked before it shows (RG-17, design
// 7.3.2). Here rather than in `tests/status_errors.rs`, whose frozen clock cannot run a
// change before an error the ledger judges.

/// `omaddons status <extra> --json`, valid against its schemas.
fn status(s: &Scene, extra: &[&str]) -> Value {
    let mut argv = vec!["status"];
    argv.extend_from_slice(extra);
    let run = s.home.run(&argv);
    let envelope = run.expect(0);
    if let Err(failures) = validate::validate_envelope(&envelope, &run.stderr) {
        panic!("status's envelope does not validate:\n{failures}"); // ubs:ignore — the test's own failure
    }
    envelope
}

/// The link `status` shows for `name` on the first client, `Null` for none.
fn shown(envelope: &Value, name: &str) -> Value {
    envelope["data"]["targets"][0]["errors"]["top_addons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["addon"] == name)
        .map_or(Value::Null, |a| a["after_change"].clone())
}

/// What both forms of `status` show for `name`: `(cached, plain)`.
fn both(s: &Scene, name: &str) -> (Value, Value) {
    (
        shown(&status(s, &["--cached"]), name),
        shown(&status(s, &[]), name),
    )
}

fn status_human(s: &Scene, extra: &[&str]) -> String {
    let mut argv: Vec<String> = vec!["status".to_owned()];
    argv.extend(extra.iter().map(|a| (*a).to_owned()));
    let run = s.home.exec(&argv);
    assert_eq!(run.code, 0, "{}", run.stderr);
    run.stdout
}

fn memo(s: &Scene) -> Value {
    serde_json::from_slice(&fs::read(paths(s).errors_memo()).unwrap()).unwrap()
}

/// Every link the memo holds, per database (in its order), for `addon`.
fn memo_links(s: &Scene, addon: &str) -> Vec<usize> {
    let memo = memo(s);
    let target = memo["targets"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap()
        .clone();
    target["databases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|db| {
            db["addons"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|a| a["addon"] == addon)
                .map(|a| a["links"].as_array().map_or(0, Vec::len))
                .sum()
        })
        .collect()
}

#[test]
fn status_shows_a_strong_link_in_both_forms_and_says_so_in_words() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    regression(&s);
    let update = last_tx(&s, "update");
    errors(&s, &[]);
    log.step("both forms of status show the update, the cached one from the memo alone");
    let (cached, plain) = both(&s, "Foo");
    log.json("cached", &cached);
    assert_eq!(cached, plain);
    assert_eq!(
        (
            &cached["tx"],
            &cached["kind"],
            &cached["relation"],
            &cached["confidence"],
            &cached["addon"]
        ),
        (
            &json!(update),
            &json!("update"),
            &json!("own"),
            &json!("high"),
            &json!("Foo")
        )
    );
    let text = status_human(&s, &["--cached"]);
    log.json("human", &text);
    assert!(text.contains("first seen after an update"), "{text}");
    assert!(
        text.contains("Foo 1, likely since its update today"),
        "{text}"
    );
}

#[test]
fn a_medium_link_shows_without_the_headline_and_a_low_one_never_shows() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    log.step("Foo's error once in its second session after the update: medium");
    update_foo(&s, "v2");
    let when = a_second_later();
    save(
        &s,
        &BugDb::new(Writer::Modern, 7).entry(error("Foo", 12, 7, when, 1)),
    );
    errors(&s, &[]);
    let (cached, plain) = both(&s, "Foo");
    assert_eq!(
        (&cached["confidence"], &plain["confidence"]),
        (&json!("medium"), &json!("medium"))
    );
    let text = status_human(&s, &[]);
    assert!(!text.contains("first seen after an update"), "{text}");
    assert!(text.contains("possible since its update"), "{text}");

    log.step("an error in Bar, which nothing touched: a low link, kept out of status");
    let s = foo_installed();
    addon_folder(&s.addons(), "Bar", &[("Bar.toc", &toc("120105", &[]))], &[]);
    errors(&s, &[]);
    update_foo(&s, "v2");
    let when = a_second_later();
    save(
        &s,
        &BugDb::new(Writer::Modern, 6).entry(error("Bar", 3, 6, when, 1)),
    );
    let (v, _) = errors(&s, &[]);
    assert_eq!(at_line(&v, "Bar", 3)["after_change"]["confidence"], "low");
    assert_eq!(both(&s, "Bar"), (Value::Null, Value::Null));
    assert_eq!(
        memo_links(&s, "Bar"),
        vec![0],
        "a low link is never projected"
    );
}

#[test]
fn a_dismissal_hides_the_link_at_once_and_keeps_it_in_the_memo() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    regression(&s);
    errors(&s, &[]);
    log.step("errors dismiss: no errors run after it");
    s.ok(&["errors", "dismiss", "-t", "retail"]);
    assert_eq!(
        memo_links(&s, "Foo"),
        vec![1],
        "the dismissal kept the unchanged file's link"
    );
    assert_eq!(shown(&status(&s, &["--cached"]), "Foo"), Value::Null);
    log.step("a later errors run does not bring it back while the error is not new");
    errors(&s, &[]);
    assert_eq!(both(&s, "Foo"), (Value::Null, Value::Null));
}

#[test]
fn a_reset_file_shows_no_link_in_either_form_before_any_errors_run() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    regression(&s);
    errors(&s, &[]);
    assert!(shown(&status(&s, &["--cached"]), "Foo").is_object());
    log.step("BugGrabber's file reset: session 1, the error again");
    save(
        &s,
        &BugDb::new(Writer::Modern, 1).entry(error("Foo", 12, 1, a_second_later(), 1)),
    );
    assert_eq!(both(&s, "Foo"), (Value::Null, Value::Null));
}

#[test]
fn a_restore_whose_light_read_never_committed_still_hides_the_link() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    regression(&s);
    errors(&s, &[]);
    log.step("a backup holding the error in a later session");
    save(
        &s,
        &BugDb::new(Writer::Modern, 9).entry(error("Foo", 12, 9, a_second_later(), 2)),
    );
    let created = s.ok(&["backup", "create", "-t", "retail"]);
    let id = created["data"]["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    log.step("restored while another process holds the evidence lock");
    let scopes = omaddons::fsx::ScopeTable::new(&paths(&s), &[], None).unwrap();
    let held = omaddons::errors::ledger::open(&paths(&s), &scopes, "test").unwrap();
    s.ok(&["backup", "restore", &id, "-t", "retail"]);
    drop(held);
    assert_eq!(
        memo_links(&s, "Foo"),
        vec![1],
        "the light read never committed"
    );
    assert_eq!(both(&s, "Foo"), (Value::Null, Value::Null));
}

#[test]
fn two_accounts_at_one_session_show_the_link_once_from_its_own_database() {
    let log = common::tlog::tlog!();
    let s = Scene::new();
    log.env(&s);
    s.release("foo", "v1", &[folder("Foo", &[])]);
    s.ok(&["install", "gh:o/foo", "-t", "retail"]);
    age_history(&s, SignedDuration::from_hours(21 * 24));
    // Foo's known error: another file and text, so another family than the new one.
    let known = |session: u32, when: i64| {
        let message = format!(
            "{} attempt to call a nil value",
            stack_era_c("Foo", "util.lua", 40)
        );
        BugEntry::new(&message, session, (TimeKind::Unix, when))
    };
    let old = known(5, a_second_later());
    let second = |db: &BugDb| {
        write_files(
            &s.home.client("_retail_").join("WTF"),
            &[db.file_of("SECONDACCT")],
        );
        std::thread::sleep(Duration::from_millis(60));
    };
    save(&s, &BugDb::new(Writer::Modern, 5).entry(old.clone()));
    second(&BugDb::new(Writer::Modern, 5));
    errors(&s, &[]);
    update_foo(&s, "v2");
    log.step("account 1: a new error; account 2, also at session 6: Foo's known one");
    let when = a_second_later();
    save(
        &s,
        &BugDb::new(Writer::Modern, 6)
            .entry(old.clone())
            .entry(error("Foo", 12, 6, when, 1)),
    );
    second(&BugDb::new(Writer::Modern, 6).entry(known(6, when)));
    errors(&s, &[]);
    let links = memo_links(&s, "Foo");
    log.json("links per database", &links);
    assert_eq!(
        links.iter().sum::<usize>(),
        1,
        "one link, in one database: {links:?}"
    );
    let (cached, plain) = both(&s, "Foo");
    assert_eq!(
        (&cached["confidence"], &plain["confidence"]),
        (&json!("high"), &json!("high"))
    );
}

#[test]
fn a_memo_projected_from_a_newer_ledger_is_never_overwritten() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    regression(&s);
    errors(&s, &[]);
    log.step("the memo on disk says it was projected from a far newer revision");
    let mut newer = memo(&s);
    for target in newer["targets"].as_object_mut().unwrap().values_mut() {
        target["ledger_revision"] = json!(1_000_000);
    }
    let bytes = serde_json::to_vec_pretty(&newer).unwrap();
    fs::write(paths(&s).errors_memo(), &bytes).unwrap();
    errors(&s, &[]);
    assert_eq!(fs::read(paths(&s).errors_memo()).unwrap(), bytes);
}

#[test]
fn a_link_whose_error_is_gone_is_not_lent_to_another_new_error() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    regression(&s);
    errors(&s, &[]);
    log.step("the linked error is gone; Foo has another new error in the next session");
    let message = format!(
        "{} attempt to call a nil value",
        stack_era_c("Foo", "util.lua", 40)
    );
    let other = BugEntry::new(&message, 7, (TimeKind::Unix, a_second_later()));
    save(&s, &BugDb::new(Writer::Modern, 7).entry(other));
    let plain = status(&s, &[]);
    let foo = plain["data"]["targets"][0]["errors"]["top_addons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["addon"] == "Foo")
        .unwrap()
        .clone();
    log.json("Foo in plain status", &foo);
    assert_eq!(
        (&foo["new"], &foo["after_change"]),
        (&json!(1), &Value::Null)
    );
}

#[test]
fn a_restore_s_light_read_removes_the_links_of_the_file_it_replaced() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    regression(&s);
    errors(&s, &[]);
    assert_eq!(memo_links(&s, "Foo"), vec![1]);
    let created = s.ok(&["backup", "create", "-t", "retail"]);
    let id = created["data"]["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    log.step("restored: its light read ends the file's lifetime and drops its links");
    s.ok(&["backup", "restore", &id, "-t", "retail"]);
    assert_eq!(memo_links(&s, "Foo"), vec![0]);
    let bell: Value = serde_json::from_slice(
        &fs::read(s.home.env.cache().join("omaddons/doorbell.json")).unwrap(),
    )
    .unwrap();
    log.json("the doorbell", &bell);
    assert!(bell["at"].is_string(), "the memo write rang it");
    assert_eq!(both(&s, "Foo"), (Value::Null, Value::Null));
    // The first projection after the restore rings (the restore came after the previous
    // projection, which `status` dates links against); the one after it, which saw
    // nothing new, does not (omad-6u54g). No wait first: the restore left the file it
    // put back settled (omad-1e7ka), so the first read proves it.
    let bell = s.home.env.cache().join("omaddons/doorbell.json");
    for (read, rings) in [("after the restore", true), ("again", false)] {
        fs::remove_file(&bell).unwrap_or_default();
        errors(&s, &[]);
        assert_eq!(bell.exists(), rings, "the full read {read}");
    }
    assert_eq!(both(&s, "Foo"), (Value::Null, Value::Null));
}

// ---------------------------------------------------------------------------------------
// RG-40: the ways back a qualifying link carries (design 7.4.1).

/// The commands of the error at `folder`'s line 12's link, but for the last: what says
/// the link is wrong (RG-80), which a link has wherever it has a way back and only there.
fn link_commands(v: &Value, folder: &str) -> Vec<Value> {
    let mut commands = at_line(v, folder, 12)["after_change"]["commands"]
        .as_array()
        .unwrap()
        .clone();
    if let Some(last) = commands.pop() {
        assert_eq!(last["action"], "reject_link", "{last}");
        assert!(!commands.is_empty(), "a rejection alone: {last}");
    }
    assert!(
        commands.iter().all(|c| c["action"] != "reject_link"),
        "{commands:?}"
    );
    commands
}

/// The error at Foo's line 12's `after_change.commands`, as `(action, argv)`
/// ([`link_commands`]).
fn ways_back(v: &Value) -> Vec<(String, Vec<String>)> {
    link_commands(v, "Foo")
        .iter()
        .map(|c| {
            let argv = c["argv"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a.as_str().unwrap().to_owned())
                .collect();
            (c["action"].as_str().unwrap().to_owned(), argv)
        })
        .collect()
}

/// The envelope's top-level commands' actions, in order.
fn top_actions(v: &Value) -> Vec<String> {
    v["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["action"].as_str().unwrap().to_owned())
        .collect()
}

fn rollback_argv(tx: &str) -> Vec<String> {
    [
        "omaddons", "skip", "Foo", "--back", "--tx", tx, "-t", "retail",
    ]
    .map(str::to_owned)
    .to_vec()
}

#[test]
fn a_regression_offers_the_rollback_first_and_it_runs() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    log.step("design 5.1: Foo to v2, a new error in its first session");
    regression(&s);
    let update = last_tx(&s, "update");
    let (v, _) = errors(&s, &[]);
    let rollback = ("rollback".to_owned(), rollback_argv(&update));
    assert_eq!(ways_back(&v), vec![rollback.clone()]);
    assert_eq!(
        top_actions(&v),
        ["rollback", "dismiss_errors"],
        "the rollback first, before the dismissal"
    );
    assert_eq!(v["commands"][0]["destructive"], true);
    let text = human(&s);
    let next = format!(
        "Next: omaddons skip Foo --back --tx {update} -t retail    # go back to v1, and pass over v2"
    );
    assert!(text.contains(&next), "{next:?} in:\n{text}");

    log.step("the argv runs as given: Foo back at v1, v2 marked");
    let run = s.run(&rollback.1[1..], "");
    assert_eq!(run.code, 0, "{}", run.stderr);
    let foo = s.record("foo");
    assert_eq!(foo["version"], "v1");
    assert_eq!(foo["skipped_releases"][0]["origin"], "rollback");
    assert_eq!(foo["skipped_releases"][0]["release"]["tag"], "v2");
}

#[test]
fn an_old_rollback_is_refused_once_the_addon_moved_on() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    regression(&s);
    let (v, _) = errors(&s, &[]);
    let (_, argv) = ways_back(&v).remove(0);
    log.step("v3 installed by hand, then the captured rollback");
    update_foo(&s, "v3");
    let run = s.run(&argv[1..], "");
    assert_ne!(run.code, 0);
    assert!(
        run.stdout.contains("plan_stale") || run.stderr.contains("plan_stale"),
        "{}\n{}",
        run.stdout,
        run.stderr
    );
    let foo = s.record("foo");
    assert_eq!(foo["version"], "v3");
    assert!(
        foo["skipped_releases"].as_array().is_none_or(Vec::is_empty),
        "{foo}"
    );
    log.step("a fresh errors run offers no rollback: v2 is no longer installed");
    let (v, _) = errors(&s, &[]);
    assert_eq!(ways_back(&v), vec![]);
}

#[test]
fn a_low_link_an_old_error_and_a_replaced_file_offer_nothing() {
    let log = common::tlog::tlog!();
    log.step("low: an update while the game ran, the error in that session");
    let mut s = foo_installed();
    log.env(&s);
    s.home.retail_running();
    update_foo(&s, "v2");
    s.home.nothing_running();
    let when = a_second_later();
    save(
        &s,
        &BugDb::new(Writer::Modern, 6).entry(error("Foo", 12, 6, when, 3)),
    );
    let (v, _) = errors(&s, &[]);
    assert_eq!(at_line(&v, "Foo", 12)["after_change"]["confidence"], "low");
    assert_eq!(ways_back(&v), vec![]);

    log.step("not new: the error dismissed");
    let s = foo_installed();
    regression(&s);
    errors(&s, &[]);
    s.ok(&["errors", "dismiss", "-t", "retail"]);
    let (v, _) = errors(&s, &[]);
    assert_eq!(at_line(&v, "Foo", 12)["new"], false);
    assert_eq!(ways_back(&v), vec![]);

    log.step("not current: the file put back by a restore since");
    let s = foo_installed();
    regression(&s);
    errors(&s, &[]);
    let made = s.ok(&["backup", "create", "-t", "retail"]);
    let id = made["data"]["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    s.ok(&["backup", "restore", &id, "-t", "retail"]);
    let (v, _) = errors(&s, &[]);
    assert_eq!(
        at_line(&v, "Foo", 12)["after_change"]["state"],
        "database_replaced"
    );
    assert_eq!(ways_back(&v), vec![]);
}

/// The ways back of the error at `folder`'s line 12 ([`link_commands`]).
fn ways_back_of(v: &Value, folder: &str) -> Vec<String> {
    link_commands(v, folder)
        .iter()
        .map(|c| c["command"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_change_with_no_known_transition_offers_no_rollback() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    log.step("Foo to v2 by a line from before transitions were recorded, snapshots pruned");
    update_foo(&s, "v2");
    let update = last_tx(&s, "update");
    let path = s.home.state().join("history.jsonl");
    let mut rewritten = String::new();
    for line in fs::read_to_string(&path).unwrap().lines() {
        let mut entry: Value = serde_json::from_str(line).unwrap();
        if entry["tx"] == update.as_str() {
            entry.as_object_mut().unwrap().remove("transitions");
        }
        rewritten.push_str(&serde_json::to_string(&entry).unwrap());
        rewritten.push('\n');
    }
    fs::write(&path, rewritten).unwrap();
    fs::remove_dir_all(s.home.state().join("snapshots").join(&update)).unwrap();
    fs::remove_dir_all(
        s.home
            .client("_retail_")
            .join("Interface/.omaddons/snapshots")
            .join(&update),
    )
    .unwrap();
    let when = a_second_later();
    save(
        &s,
        &BugDb::new(Writer::Modern, 6).entry(error("Foo", 12, 6, when, 7)),
    );
    let (v, _) = errors(&s, &[]);
    assert_eq!(
        at_line(&v, "Foo", 12)["after_change"]["tx"],
        update.as_str()
    );
    assert_eq!(ways_back_of(&v, "Foo"), Vec::<String>::new());
}

#[test]
fn a_first_install_and_an_undo_are_offered_their_undo() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    log.step("Bar installed after the first read, then an error in it");
    s.release("bar", "v1", &[folder("Bar", &[])]);
    s.ok(&["install", "gh:o/bar", "-t", "retail"]);
    let install = last_tx(&s, "install");
    let when = a_second_later();
    save(
        &s,
        &BugDb::new(Writer::Modern, 6).entry(error("Bar", 12, 6, when, 2)),
    );
    let (v, _) = errors(&s, &[]);
    assert_eq!(
        ways_back_of(&v, "Bar"),
        [format!("omaddons undo {install}")]
    );

    log.step("Foo updated and undone, then an error: the undo's own undo (the redo)");
    let s = foo_installed();
    update_foo(&s, "v2");
    s.ok(&["undo"]);
    let undo = last_tx(&s, "undo");
    let when = a_second_later();
    save(
        &s,
        &BugDb::new(Writer::Modern, 6).entry(error("Foo", 12, 6, when, 2)),
    );
    let (v, _) = errors(&s, &[]);
    assert_eq!(at_line(&v, "Foo", 12)["after_change"]["kind"], "undo");
    assert_eq!(ways_back_of(&v, "Foo"), [format!("omaddons undo {undo}")]);
}

#[test]
fn a_newer_release_is_offered_before_the_rollback() {
    let log = common::tlog::tlog!();
    let s = foo_installed();
    log.env(&s);
    regression(&s);
    let update = last_tx(&s, "update");
    log.step("v3 out, and outdated has seen it");
    s.release("foo", "v3", &[folder("Foo", &[])]);
    s.ok(&["outdated", "-t", "retail", "--refresh"]);
    let (v, _) = errors(&s, &[]);
    assert_eq!(
        ways_back_of(&v, "Foo"),
        [
            "omaddons update Foo -t retail".to_owned(),
            format!("omaddons skip Foo --back --tx {update} -t retail"),
        ]
    );
    assert_eq!(top_actions(&v), ["update", "rollback", "dismiss_errors"]);
}

/// The argv of the first of `commands` whose action is `action`; empty when none is.
fn argv_of(commands: &Value, action: &str) -> Vec<String> {
    commands
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["action"] == action)
        .map(|c| serde_json::from_value(c["argv"].clone()).unwrap())
        .unwrap_or_default()
}

/// An addon whose folder starts with '-': the update that may fix its new error and the
/// way back from a change before one name it after `--`, and each runs as given.
#[test]
fn an_addon_named_like_a_flag_is_offered_commands_that_run() {
    let log = common::tlog::tlog!();
    let s = Scene::new();
    log.env(&s);
    log.step("-Foo v1, installed three weeks ago; the ledger's first read");
    s.release("foo", "v1", &[folder("-Foo", &[])]);
    s.ok(&["install", "gh:o/foo", "-t", "retail"]);
    age_history(&s, SignedDuration::from_hours(21 * 24));
    save(&s, &BugDb::new(Writer::Modern, 5));
    errors(&s, &[]);

    log.step("v2 known; a new error no change preceded: the update hint");
    s.release("foo", "v2", &[folder("-Foo", &[])]);
    s.ok(&["outdated", "-t", "retail", "--refresh"]);
    let first = a_second_later();
    save(
        &s,
        &BugDb::new(Writer::Modern, 6).entry(error("-Foo", 11, 6, first, 2)),
    );
    let (v, _) = errors(&s, &[]);
    let update = argv_of(&v["commands"], "update");
    assert_eq!(
        update,
        ["omaddons", "update", "-t", "retail", "--", "-Foo"],
        "{v:#}"
    );
    let run = s.run(&update[1..], "");
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(s.record("-foo")["version"], "v2");

    log.step("an error of another shape after that update: the rollback");
    let tx = last_tx(&s, "update");
    let when = a_second_later();
    let message = format!(
        "{} attempt to call a nil value",
        stack_era_c("-Foo", "core.lua", 12)
    );
    save(
        &s,
        &BugDb::new(Writer::Modern, 7)
            .entry(error("-Foo", 11, 6, first, 2))
            .entry(BugEntry::new(&message, 7, (TimeKind::Unix, when)).counter(7)),
    );
    let (v, _) = errors(&s, &[]);
    let rollback = argv_of(
        &at_line(&v, "-Foo", 12)["after_change"]["commands"],
        "rollback",
    );
    assert_eq!(
        rollback,
        [
            "omaddons",
            "skip",
            "--back",
            "--tx",
            tx.as_str(),
            "-t",
            "retail",
            "--",
            "-Foo"
        ],
        "{v:#}"
    );
    let run = s.run(&rollback[1..], "");
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(s.record("-foo")["version"], "v1");
}

#[test]
fn each_link_carries_its_own_and_the_top_level_list_only_the_strongest() {
    let log = common::tlog::tlog!();
    let s = Scene::new();
    log.env(&s);
    log.step("Foo and Bar installed three weeks ago, both updated, both erroring");
    s.release("foo", "v1", &[folder("Foo", &[])]);
    s.release("bar", "v1", &[folder("Bar", &[])]);
    s.ok(&["install", "gh:o/foo", "gh:o/bar", "-t", "retail"]);
    age_history(&s, SignedDuration::from_hours(21 * 24));
    save(&s, &BugDb::new(Writer::Modern, 5));
    errors(&s, &[]);
    s.release("foo", "v2", &[folder("Foo", &[])]);
    s.release("bar", "v2", &[folder("Bar", &[])]);
    s.ok(&["update", "-t", "retail", "--refresh"]);
    let update = last_tx(&s, "update");
    let when = a_second_later();
    save(
        &s,
        &BugDb::new(Writer::Modern, 6)
            .entry(error("Foo", 12, 6, when, 2))
            .entry(error("Bar", 12, 6, when, 2)),
    );
    let (v, _) = errors(&s, &[]);
    assert_eq!(
        ways_back_of(&v, "Foo"),
        [format!("omaddons skip Foo --back --tx {update} -t retail")]
    );
    assert_eq!(
        ways_back_of(&v, "Bar"),
        [format!("omaddons skip Bar --back --tx {update} -t retail")]
    );
    let rollbacks = top_actions(&v).iter().filter(|a| *a == "rollback").count();
    assert_eq!(rollbacks, 1, "once per client: {:?}", top_actions(&v));
}

#[test]
fn a_wowinterface_addon_goes_back_from_the_cache_then_the_snapshot_else_undoes() {
    use common::wowi::{details, wowi_details, wowi_file};
    let log = common::tlog::tlog!();
    let mut s = Scene::new();
    log.env(&s);
    let bugsack = |scenario: &std::path::Path, version: &str| {
        let toc = toc(
            "120105",
            &["## Title: BugSack", &format!("## Version: {version}")],
        );
        let core = format!("-- BugSack {version}");
        let zip = common::archives::zip_text(&[
            ("BugSack/BugSack.toc", &toc),
            ("BugSack/core.lua", &core),
        ]);
        let md5 = wowi_file(scenario, 5995, &zip);
        wowi_details(
            scenario,
            &[5995],
            &[details(5995, "BugSack", version, &md5)],
        );
    };
    log.step("BugSack 1.0 installed three weeks ago, read, then 1.1 and a new error");
    bugsack(&s.home.http, "1.0");
    s.ok(&["install", "wowi:5995", "-t", "retail"]);
    let earlier = s.record("bugsack")["blob_sha256"]
        .as_str()
        .unwrap()
        .to_owned();
    age_history(&s, SignedDuration::from_hours(21 * 24));
    save(&s, &BugDb::new(Writer::Modern, 5));
    errors(&s, &[]);
    let newer = s.home.scenario("newer");
    bugsack(&newer, "1.1");
    common::binding::age_release_memo(&s.home, SignedDuration::from_hours(24));
    s.ok(&["update", "-t", "retail"]);
    let update = last_tx(&s, "update");
    let when = a_second_later();
    save(
        &s,
        &BugDb::new(Writer::Modern, 6).entry(error("BugSack", 12, 6, when, 2)),
    );
    let back = [format!(
        "omaddons skip BugSack --back --tx {update} -t retail"
    )];
    let (v, _) = errors(&s, &[]);
    assert_eq!(
        ways_back_of(&v, "BugSack"),
        back,
        "its earlier archive is cached"
    );

    log.step("the archive evicted: the folder is in the update's snapshot still");
    fs::remove_file(s.home.env.cache().join("omaddons/blobs").join(&earlier)).unwrap();
    let (v, _) = errors(&s, &[]);
    assert_eq!(ways_back_of(&v, "BugSack"), back);

    log.step("the snapshot's copy is not what was installed: the update's undo");
    let snapshot = s
        .home
        .client("_retail_")
        .join("Interface/.omaddons/snapshots")
        .join(&update);
    fs::write(snapshot.join("AddOns/BugSack/mine.lua"), "-- mine").unwrap();
    let (v, _) = errors(&s, &[]);
    assert_eq!(
        ways_back_of(&v, "BugSack"),
        [format!("omaddons undo {update}")]
    );

    log.step("the snapshot pruned: nothing, and the line says so");
    fs::remove_dir_all(&snapshot).unwrap();
    let (v, _) = errors(&s, &[]);
    assert_eq!(ways_back_of(&v, "BugSack"), Vec::<String>::new());
    let text = human(&s);
    assert!(
        text.contains("the files installed before that update are not available here"),
        "{text}"
    );
}
