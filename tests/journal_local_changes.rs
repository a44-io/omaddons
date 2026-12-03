//! A change planned over a transaction a crash interrupted mid-swap (omad-9ypdx).
//!
//! The crash leaves the client's `Interface/AddOns` holding that transaction's
//! half-swapped folders until the next change recovers it under the lock. Those folders
//! differ from the files index, but nobody changed them by hand: they are the
//! transaction's. So the next change never warns `local_changes_replaced` for them, in
//! its run or in its preview's approval. It judges them again after recovery has put
//! them back, which still reports a file the player changed by hand before the
//! interrupted transaction. A hand edit with no journal pending is reported as ever.
//!
//! Debug builds only: the crash is a real `abort` at a failpoint (DEC-7).
#![cfg(test)]
#![cfg(debug_assertions)]

use std::fs;

use serde_json::Value;

use crate::common::engine::{Scene, warning_codes};

/// The update of Foo from 1 to 2 aborted after its first exchange: `Foo` holds Foo 2's
/// files while the record and the files index still say Foo 1. Recovery rolls it back.
const MID_SWAP: &str = "engine.swap.after_exchange=abort";

/// Every point the update can stop at around its swap: before its first rename (the
/// folders untouched), mid-swap, and once swapped (recovery rolls it forward).
const CRASHES: [&str; 3] = [
    "engine.swap.before_rename=abort",
    MID_SWAP,
    "engine.swapped=abort",
];

/// Foo 1 installed, then its update to Foo 2 aborted mid-swap. `edit` runs after Foo 1
/// is installed and before the update. Returns the scene and the update's argv.
fn interrupted(edit: impl FnOnce(&Scene)) -> (Scene, Vec<String>) {
    interrupted_at(MID_SWAP, edit)
}

/// [`interrupted`] at the failpoint `spec`.
fn interrupted_at(spec: &str, edit: impl FnOnce(&Scene)) -> (Scene, Vec<String>) {
    let s = Scene::new();
    s.install("gh:o/foo", "v1");
    edit(&s);
    let args = s.install_args("gh:o/foo", "v2");
    let crashed = s.run(&args, spec);
    assert_eq!(
        crashed.code,
        -1,
        "{spec}: the update aborts: {}",
        crashed.context()
    );
    assert_eq!(s.journals().len(), 1, "{spec}: one journal is pending");
    (s, args)
}

/// `args` with `extra` before `--json`.
fn with(args: &[String], extra: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = args.iter().filter(|a| *a != "--json").cloned().collect();
    out.extend(extra.iter().map(|a| (*a).to_owned()));
    out.push("--json".to_owned());
    out
}

/// The `local_changes_replaced` warnings' messages.
fn local_changes(envelope: &Value) -> Vec<String> {
    envelope["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["code"] == "local_changes_replaced")
        .map(|w| w["message"].as_str().unwrap().to_owned())
        .collect()
}

/// Whether the dry run's approval names local changes, by reason or by scope.
fn approval_names_local_changes(dry: &Value) -> bool {
    let approval = &dry["data"]["approval"];
    let reason = approval["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r == "local_changes_replaced");
    reason || approval["scope"]["local_changes_replaced"]["count"] != 0
}

/// Edits Foo 1's `core.lua` by hand.
fn hand_edit(s: &Scene) {
    fs::write(s.addons().join("Foo/core.lua"), "-- edited by hand\n").unwrap();
}

#[test]
fn an_interrupted_update_is_not_called_a_local_change() {
    let (s, args) = interrupted(|_| {});
    let dry = s.run(&with(&args, &["--dry-run"]), "").expect(0);
    let codes = warning_codes(&dry);
    assert!(codes.iter().any(|c| c == "journal_pending"), "{dry:#}");
    assert!(local_changes(&dry).is_empty(), "{dry:#}");
    assert!(!approval_names_local_changes(&dry), "{dry:#}");
    // `-v` says why those folders were not judged yet.
    let verbose = s.run(&with(&args, &["--dry-run", "-v"]), "");
    assert!(
        verbose.stderr.contains(
            "Foo: local changes judged after recovery: an unfinished transaction holds it"
        ),
        "{}",
        verbose.context()
    );

    let run = s.run(&args, "").expect(0);
    let codes = warning_codes(&run);
    assert!(codes.iter().any(|c| c == "journal_recovered"), "{run:#}");
    assert!(local_changes(&run).is_empty(), "{run:#}");
    assert!(s.journals().is_empty(), "recovered and committed");
    let core = fs::read_to_string(s.addons().join("Foo/core.lua")).unwrap();
    assert_eq!(core, "-- v2\n");
}

/// Wherever the update stopped, the next one recovers it and calls nothing of Foo a
/// local change, in its preview or its run, and Foo ends as Foo 2.
#[test]
fn no_crash_point_of_the_update_makes_a_local_change() {
    for spec in CRASHES {
        let (s, args) = interrupted_at(spec, |_| {});
        let dry = s.run(&with(&args, &["--dry-run"]), "").expect(0);
        assert!(local_changes(&dry).is_empty(), "{spec}: {dry:#}");
        assert!(!approval_names_local_changes(&dry), "{spec}: {dry:#}");
        let run = s.run(&args, "").expect(0);
        let codes = warning_codes(&run);
        assert!(
            codes.iter().any(|c| c == "journal_recovered"),
            "{spec}: {run:#}"
        );
        assert!(local_changes(&run).is_empty(), "{spec}: {run:#}");
        let core = fs::read_to_string(s.addons().join("Foo/core.lua")).unwrap();
        assert_eq!(core, "-- v2\n", "{spec}");
    }
}

#[test]
fn a_hand_edit_with_no_journal_pending_is_still_reported() {
    let s = Scene::new();
    s.install("gh:o/foo", "v1");
    hand_edit(&s);
    let args = s.install_args("gh:o/foo", "v2");
    let dry = s.run(&with(&args, &["--dry-run"]), "").expect(0);
    assert!(approval_names_local_changes(&dry), "{dry:#}");
    let run = s.run(&args, "").expect(0);
    let found = local_changes(&run);
    assert_eq!(found.len(), 1, "{run:#}");
    assert!(found[0].contains("Foo/core.lua"), "{found:?}");
}

#[test]
fn a_hand_edit_from_before_the_interrupted_update_is_reported_after_recovery() {
    let (s, args) = interrupted(hand_edit);
    let run = s.run(&args, "").expect(0);
    let codes = warning_codes(&run);
    assert!(codes.iter().any(|c| c == "journal_recovered"), "{run:#}");
    let found = local_changes(&run);
    assert_eq!(found.len(), 1, "{run:#}");
    assert!(
        found[0].starts_with("Foo: replaced 1 locally changed file (Foo/core.lua)"),
        "{found:?}"
    );
    let core = fs::read_to_string(s.addons().join("Foo/core.lua")).unwrap();
    assert_eq!(core, "-- v2\n");
}
