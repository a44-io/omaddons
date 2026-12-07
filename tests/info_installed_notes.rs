//! e2e suite: info --changelog gives the installed release's own notes when it is the newest, from at most one request, and null otherwise.
//!
//! `changelog` lists the releases newer than the oldest installed one, so an addon whose
//! every copy is the newest release gets none there. `installed_changelog` (omad-8c50i.72)
//! is that release's own notes: GitHub's from one `releases.atom` request and never the
//! REST API, WoWInterface's from the release itself with no request, Tukui's from one
//! changelog request, WowAce's and a local archive's none. Behind, installed nowhere, one
//! client behind, or installed at a prerelease newer than the newest stable release:
//! `null`. Offline and a failed feed: `null`, quietly. Without `--changelog`, and in
//! `outdated`, the key is absent. Each command's requests are logged as their own step.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use std::path::Path;

use common::addons::toc;
use common::archives::zip_text;
use common::home::Home;
use common::http::{Asset, Resp, fixture_seq, gh_feed, gh_latest, gh_release_v, paths};
use common::netlog::{assert_no_github_rest_beside_about, net_log};
use common::tlog::{Ran, TestLog, tlog};
use common::tukui::{
    elvui, elvui_zip, etag, tukui_addon, tukui_changelog, tukui_download, tukui_list,
};
use common::wowace::serve_recorded;
use common::wowi::{details, wowi_details, wowi_file};
use serde_json::{Value, json};

const FOO: &str = "https://github.com/o/foo";
const REF: &str = "gh:o/foo";

/// Release `tag` of Foo, for retail and Classic Era: one asset with `Foo/Foo.toc`.
fn release(scenario: &Path, tag: &str) {
    let version = format!("## Version: {tag}");
    let text = toc("120105, 11509", &["## Title: Foo", &version]);
    let core = format!("-- Foo {tag}");
    let files = vec![
        ("Foo/Foo.toc", text.as_str()),
        ("Foo/core.lua", core.as_str()),
    ];
    let assets: [Asset<'_>; 1] = [(
        "Foo.zip",
        &[("mainline", 120_105), ("classic", 11_509)],
        files,
    )];
    gh_release_v(scenario, FOO, tag, &assets);
}

/// Release `tag` of Foo as its latest.
fn publish(scenario: &Path, tag: &str) {
    release(scenario, tag);
    gh_latest(scenario, FOO, tag);
}

/// Foo's `releases.atom`: v2, then v1, each with its notes.
fn feed(scenario: &Path) {
    gh_feed(
        scenario,
        FOO,
        &[
            ("v2", "<p>Fixed the <b>bar</b>.</p>"),
            ("v1", "<p>First release.</p>"),
        ],
        None,
    );
}

/// Ages every remembered check by a day, so the next run asks the source again.
fn age_memo(home: &Home) {
    let (mut memo, _) = omaddons::state::memo::load(&paths(&home.env));
    for entry in memo.entries.values_mut() {
        entry.fetched_at -= jiff::SignedDuration::from_hours(24);
    }
    home.seed_memo(&memo);
}

/// `install <r> -t <client>` through the log.
fn install(log: &TestLog, home: &Home, r: &str, client: &str) {
    let ran = log.run(home, &["install", r, "-t", client, "--json"]);
    ran.ok();
}

/// `omaddons <args>` through the log (`--json` unless `human`), both streams checked
/// for private names; then the requests it made, logged as their own step.
fn run(log: &TestLog, home: &Home, args: &[&str], human: bool) -> (Ran, Vec<Value>) {
    let before = net_log(home).len();
    let mut argv = args.to_vec();
    if !human {
        argv.push("--json");
    }
    let ran = log.run(home, &argv);
    ran.assert_private();
    let requests: Vec<Value> = net_log(home)
        .entries
        .iter()
        .skip(before)
        .map(|e| json!({ "host": e.host, "path": e.path, "purpose": e.purpose }))
        .collect();
    log.step(&format!("{}: its requests", args.join(" ")));
    log.json("net.log", &requests);
    (ran, requests)
}

/// How many of `requests` are for `purpose`.
fn with_purpose(requests: &[Value], purpose: &str) -> usize {
    requests.iter().filter(|r| r["purpose"] == purpose).count()
}

/// The versions of a changelog object, or `null` for none.
fn versions(changelog: &Value) -> Value {
    match changelog["entries"].as_array() {
        Some(entries) => entries.iter().map(|e| e["version"].clone()).collect(),
        None => Value::Null,
    }
}

/// The first entry's text of a changelog object, when it contains every one of
/// `parts` and no markup left from its source (`<`, `[b]`).
fn text_holds(changelog: &Value, parts: &[&str]) -> bool {
    changelog["entries"][0]["text"].as_str().is_some_and(|t| {
        parts.iter().all(|p| t.contains(p)) && !t.contains('<') && !t.contains("[b]")
    })
}

#[test]
fn github_installed_at_the_newest_gives_its_own_notes_from_the_feed() {
    let log = tlog!();
    log.step("Foo v2 installed on retail, the feed listing v2 and v1");
    let home = Home::new(&["wow"]);
    publish(&home.http, "v2");
    feed(&home.http);
    install(&log, &home, REF, "retail");

    log.step("info --changelog");
    let (ran, requests) = run(&log, &home, &["info", REF, "--changelog"], false);
    ran.ok();
    let data = ran.data();
    let own = &data["installed_changelog"];
    log.assert_eq(
        "changelog lists nothing newer",
        &versions(&data["changelog"]),
        &json!([]),
    );
    log.assert_eq(
        "installed_changelog holds v2's own notes",
        &json!([
            versions(own),
            own["entries"][0]["text"],
            own["source"],
            own["truncated"]
        ]),
        &json!([["v2"], "Fixed the bar.", "github", false]),
    );
    log.assert_eq(
        "v2's date, from the feed",
        &own["entries"][0]["published_at"].is_string(),
        &true,
    );
    log.assert_eq(
        "one releases.atom request",
        &with_purpose(&requests, "releases-atom"),
        &1,
    );
    assert_no_github_rest_beside_about(&net_log(&home).entries);
    log.assert_eq("no warning", &ran.warnings(), &Vec::<String>::new());
    log.assert_eq("whole", &ran.envelope()["partial"], &json!(false));
}

#[test]
fn github_installed_behind_gives_the_newer_notes_only() {
    let log = tlog!();
    log.step("Foo v1 installed on retail, then v2 published");
    let home = Home::new(&["wow"]);
    publish(&home.http, "v1");
    install(&log, &home, REF, "retail");
    publish(&home.http, "v2");
    feed(&home.http);
    age_memo(&home);

    log.step("info --changelog");
    let (ran, requests) = run(&log, &home, &["info", REF, "--changelog"], false);
    ran.ok();
    let data = ran.data();
    log.assert_eq(
        "changelog has v2; installed_changelog is null",
        &json!([versions(&data["changelog"]), data["installed_changelog"]]),
        &json!([["v2"], null]),
    );
    log.assert_eq(
        "one releases.atom request",
        &with_purpose(&requests, "releases-atom"),
        &1,
    );
}

#[test]
fn installed_nowhere_gives_the_newest_notes_only() {
    let log = tlog!();
    log.step("Foo v2 published, installed nowhere");
    let home = Home::new(&["wow"]);
    publish(&home.http, "v2");
    feed(&home.http);

    log.step("info --changelog");
    let (ran, requests) = run(&log, &home, &["info", REF, "--changelog"], false);
    ran.ok();
    let data = ran.data();
    log.assert_eq(
        "changelog has the newest alone; installed_changelog is null",
        &json!([versions(&data["changelog"]), data["installed_changelog"]]),
        &json!([["v2"], null]),
    );
    log.assert_eq(
        "one releases.atom request",
        &with_purpose(&requests, "releases-atom"),
        &1,
    );
}

#[test]
fn one_client_behind_gives_the_newer_notes_only() {
    let log = tlog!();
    log.step("Foo v1 on Classic Era, then v2 on retail");
    let home = Home::new(&["wow", "wow_classic_era"]);
    publish(&home.http, "v1");
    install(&log, &home, REF, "era");
    publish(&home.http, "v2");
    age_memo(&home);
    install(&log, &home, REF, "retail");
    feed(&home.http);

    log.step("info --changelog");
    let (ran, _) = run(&log, &home, &["info", REF, "--changelog"], false);
    ran.ok();
    let data = ran.data();
    log.assert_eq(
        "changelog has v2 for Classic Era; installed_changelog is null",
        &json!([versions(&data["changelog"]), data["installed_changelog"]]),
        &json!([["v2"], null]),
    );
}

#[test]
fn a_prerelease_newer_than_the_newest_stable_gives_none() {
    let log = tlog!();
    log.step("Foo v2 the newest stable release, v3-beta installed on retail");
    let home = Home::new(&["wow"]);
    publish(&home.http, "v2");
    release(&home.http, "v3-beta");
    feed(&home.http);
    let argv = [
        "install",
        "-t",
        "retail",
        "--version",
        "v3-beta",
        "--json",
        "--",
        REF,
    ];
    log.run(&home, &argv).ok();

    log.step("info --changelog");
    let (ran, _) = run(&log, &home, &["info", REF, "--changelog"], false);
    ran.ok();
    let data = ran.data();
    log.assert_eq(
        "installed at v3-beta",
        &data["installed"][0]["version"],
        &json!("v3-beta"),
    );
    log.assert_eq(
        "installed_changelog is null",
        &data["installed_changelog"],
        &Value::Null,
    );
    log.json("changelog, as today", &data["changelog"]);
}

#[test]
fn wowinterface_at_the_newest_costs_no_request() {
    let log = tlog!();
    log.step("BugSack 1.0 from WoWInterface installed on retail");
    let home = Home::new(&["wow"]);
    let text = toc("120105", &["## Title: BugSack", "## Version: 1.0"]);
    let zip = zip_text(&[
        ("BugSack/BugSack.toc", &text),
        ("BugSack/core.lua", "-- BugSack"),
    ]);
    let md5 = wowi_file(&home.http, 5995, &zip);
    let current = details(5995, "BugSack", "1.0", &md5);
    wowi_details(&home.http, &[5995], &[current]);
    install(&log, &home, "wowi:5995", "retail");

    // The first read also asks what the project is (`about`), remembered after it.
    log.step("info once, then info and info --changelog, each after the memo ages");
    run(&log, &home, &["info", "wowi:5995"], false).0.ok();
    age_memo(&home);
    let (plain, plain_requests) = run(&log, &home, &["info", "wowi:5995"], false);
    plain.ok();
    age_memo(&home);
    let (ran, requests) = run(&log, &home, &["info", "wowi:5995", "--changelog"], false);
    ran.ok();
    let own = &ran.data()["installed_changelog"];
    log.assert_eq(
        "installed_changelog holds 1.0's notes",
        &json!([
            versions(own),
            own["source"],
            text_holds(own, &["1.0: fixed things"])
        ]),
        &json!([["1.0"], "wowi", true]),
    );
    log.assert_eq("the notes cost no request", &requests, &plain_requests);
}

#[test]
fn tukui_at_the_newest_reads_its_changelog_once() {
    let log = tlog!();
    log.step("ElvUI 16.00 from Tukui installed on retail");
    let home = Home::new(&["wow"]);
    let zip = elvui_zip("16.00");
    tukui_list(&home.http, &[elvui()]);
    tukui_addon(&home.http, &elvui(), &["TOKEN-A", "TOKEN-B"]);
    tukui_download(&home.http, "elvui", "TOKEN-A", &zip, Some(&etag(&zip)));
    tukui_changelog(
        &home.http,
        "elvui",
        "<h3>16.00</h3><ul><li>Fixed the <strong>bags</strong></li></ul>",
    );
    install(&log, &home, "tukui:elvui", "retail");

    log.step("info --changelog");
    let args = ["info", "tukui:elvui", "--changelog"];
    let (ran, requests) = run(&log, &home, &args, false);
    ran.ok();
    let data = ran.data();
    let own = &data["installed_changelog"];
    log.assert_eq(
        "changelog lists nothing newer; installed_changelog holds 16.00's notes",
        &json!([
            versions(&data["changelog"]),
            versions(own),
            text_holds(own, &["Fixed the bags"])
        ]),
        &json!([[], ["16.00"], true]),
    );
    log.assert_eq(
        "one changelog request",
        &with_purpose(&requests, "tukui-changelog"),
        &1,
    );
}

#[test]
fn wowace_has_none() {
    let log = tlog!();
    log.step("BugGrabber from WowAce, installed nowhere");
    let home = Home::new(&["wow"]);
    serve_recorded(&home);
    let args = ["info", "wowace:bug-grabber", "--changelog"];
    let (ran, _) = run(&log, &home, &args, false);
    ran.ok();
    let data = ran.data();
    log.assert_eq(
        "no changelog, its source has none; no installed notes",
        &json!([
            data["changelog"],
            data["changelog_unavailable"],
            data["installed_changelog"]
        ]),
        &json!([null, "not_supported", null]),
    );

    // Installed at its newest, `changelog` lists nothing newer without asking.
    log.step("installed at its newest on retail");
    install(&log, &home, "wowace:bug-grabber", "retail");
    let (plain, plain_requests) = run(&log, &home, &["info", "wowace:bug-grabber"], false);
    plain.ok();
    let (ran, requests) = run(&log, &home, &args, false);
    ran.ok();
    let data = ran.data();
    log.assert_eq(
        "nothing newer, and no installed notes",
        &json!([versions(&data["changelog"]), data["installed_changelog"]]),
        &json!([[], null]),
    );
    log.assert_eq("no request added", &requests, &plain_requests);
}

#[test]
fn a_local_archive_has_none_without_a_request() {
    let log = tlog!();
    log.step("Loc from a local archive installed on retail");
    let home = Home::new(&["wow"]);
    let text = toc("120105", &["## Title: Loc"]);
    let zip = home.env.root().join("Loc.zip");
    std::fs::write(&zip, zip_text(&[("Loc/Loc.toc", &text)])).unwrap();
    let file = format!("file:{}", zip.display());
    install(&log, &home, &file, "retail");

    log.step("info --changelog");
    // Installed at its newest, `changelog` lists nothing newer before asking the source.
    let (ran, requests) = run(&log, &home, &["info", &file, "--changelog"], false);
    ran.ok();
    let data = ran.data();
    log.assert_eq(
        "nothing newer; its source has no notes, so none installed",
        &json!([
            versions(&data["changelog"]),
            data["changelog"]["source"],
            data["installed_changelog"]
        ]),
        &json!([[], "local", null]),
    );
    log.assert_eq("no request", &requests, &Vec::<Value>::new());
}

#[test]
fn offline_gives_none_without_a_request() {
    let log = tlog!();
    log.step("Foo v2 installed on retail");
    let home = Home::new(&["wow"]);
    publish(&home.http, "v2");
    feed(&home.http);
    install(&log, &home, REF, "retail");

    // Offline, `info` warns that its check is from the memo (`stale_check`) either way.
    log.step("info --offline, then info --changelog --offline");
    let (plain, _) = run(&log, &home, &["info", REF, "--offline"], false);
    plain.ok();
    let args = ["info", REF, "--changelog", "--offline"];
    let (ran, requests) = run(&log, &home, &args, false);
    ran.ok();
    log.assert_eq(
        "installed_changelog is null",
        &ran.data()["installed_changelog"],
        &Value::Null,
    );
    log.assert_eq("no request", &requests, &Vec::<Value>::new());
    log.assert_eq(
        "no warning beyond the run without --changelog",
        &ran.warnings(),
        &plain.warnings(),
    );
}

#[test]
fn a_failed_feed_gives_none_and_a_verbose_note() {
    let log = tlog!();
    log.step("Foo v2 installed on retail, its feed answering 500");
    let home = Home::new(&["wow"]);
    publish(&home.http, "v2");
    install(&log, &home, REF, "retail");
    fixture_seq(
        &home.http,
        "feed-broken",
        &format!("{FOO}/releases.atom"),
        &[Resp::status(500)],
    );

    log.step("info --changelog");
    let (ran, requests) = run(&log, &home, &["info", REF, "--changelog"], false);
    ran.ok();
    let envelope = ran.envelope();
    log.assert_eq(
        "installed_changelog is null, the run whole and quiet",
        &json!([
            envelope["data"]["installed_changelog"],
            envelope["partial"],
            envelope["warnings"]
        ]),
        &json!([null, false, []]),
    );
    // A 500 is retried as every request is (politeness); no other source is asked.
    let asked = with_purpose(&requests, "releases-atom");
    log.note(format!("releases.atom asked {asked} times"));
    log.assert_eq("the feed was asked", &(asked > 0), &true);

    log.step("info --changelog -v, human");
    let (human, _) = run(&log, &home, &["info", REF, "--changelog", "-v"], true);
    human.ok();
    log.assert_eq(
        "the diagnostic names the ref",
        &human.run.stderr.contains("gh:o/foo: the changelog:"),
        &true,
    );
}

#[test]
fn the_key_is_absent_without_changelog_and_in_outdated() {
    let log = tlog!();
    log.step("Foo v2 installed on retail");
    let home = Home::new(&["wow"]);
    publish(&home.http, "v2");
    feed(&home.http);
    install(&log, &home, REF, "retail");

    log.step("info without --changelog");
    let (ran, _) = run(&log, &home, &["info", REF], false);
    ran.ok();
    log.assert_eq(
        "no installed_changelog key",
        &ran.data().get("installed_changelog").is_some(),
        &false,
    );

    log.step("outdated --changelog");
    let (ran, _) = run(&log, &home, &["outdated", "--changelog"], false);
    ran.ok();
    log.assert_eq(
        "no installed_changelog anywhere",
        &ran.run.stdout.contains("installed_changelog"),
        &false,
    );
}

#[test]
fn the_human_view_names_the_installed_notes() {
    let log = tlog!();
    log.step("Foo v2 installed on retail");
    let home = Home::new(&["wow"]);
    publish(&home.http, "v2");
    feed(&home.http);
    install(&log, &home, REF, "retail");

    log.step("info --changelog, human");
    let (ran, _) = run(&log, &home, &["info", REF, "--changelog"], true);
    ran.ok();
    let lines: Vec<&str> = ran
        .run
        .stdout
        .lines()
        .skip_while(|l| l.trim() != "changelog:")
        .collect();
    log.json("from changelog:", &lines);
    log.assert_eq(
        "nothing newer, then the installed release's notes",
        &json!([
            lines.get(1),
            lines.get(2),
            lines.get(3).is_some_and(|l| l.starts_with("      v2 (")),
            lines.get(4)
        ]),
        &json!([
            "    no newer release notes",
            "    installed:",
            true,
            "        Fixed the bar."
        ]),
    );
}
