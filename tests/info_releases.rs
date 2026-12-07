//! e2e suite: `info --releases`: an addon's recent releases from one listing request, each with its date, channel, release id, archives and a verdict per client, each installable as listed.
//!
//! A GitHub repository publishes a beta, a stable release for retail and Mists Classic
//! (its latest) and an older stable release for Mists Classic only; GitHub's REST
//! listing names them. `info --releases` lists them newest first from that one request,
//! judges each on each client as `latest.compat` judges the latest, caps the list at
//! `--limit`, and every listed version previews with `install --version` under the same
//! release id. WowAce lists its stable tags from its recorded tag list. Sources that
//! serve only their latest release, `--offline` and a bad `--limit` each say so.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use std::path::Path;

use common::addons::toc;
use common::home::Home;
use common::http::{Asset, fixture, gh_feed, gh_latest, gh_release_v};
use common::netlog::net_log;
use common::tlog::{Ran, TestLog, tlog};
use serde_json::{Value, json};

const FOO: &str = "https://github.com/o/foo";
const REF: &str = "gh:o/foo";

/// One release: its tag, whether GitHub marks it a prerelease, when it was published
/// (minutes after midnight), its zip's name and the flavors its `release.json` declares.
struct Rel {
    tag: &'static str,
    prerelease: bool,
    minutes: u32,
    zip: &'static str,
    flavors: &'static [(&'static str, u32)],
}

const RELEASES: [Rel; 3] = [
    Rel {
        tag: "v3",
        prerelease: true,
        minutes: 180,
        zip: "Foo-v3.zip",
        flavors: &[("mainline", 120_105)],
    },
    Rel {
        tag: "v2",
        prerelease: false,
        minutes: 120,
        zip: "Foo-v2.zip",
        flavors: &[("mainline", 120_105), ("mists", 50_504)],
    },
    Rel {
        tag: "v1",
        prerelease: false,
        minutes: 60,
        zip: "Foo-v1-mists.zip",
        flavors: &[("mists", 50_504)],
    },
];

/// Serves every release's `release.json` and zip, `v2` as the latest, and the REST
/// listing naming all three.
fn publish(scenario: &Path) {
    for r in &RELEASES {
        let interfaces: Vec<String> = r.flavors.iter().map(|(_, i)| i.to_string()).collect();
        let text = toc(&interfaces.join(", "), &[&format!("## Version: {}", r.tag)]);
        let assets: [Asset<'_>; 1] = [(r.zip, r.flavors, vec![("Foo/Foo.toc", text.as_str())])];
        gh_release_v(scenario, FOO, r.tag, &assets);
    }
    gh_latest(scenario, FOO, "v2");
    listing(scenario, "o/foo");
}

/// GitHub's REST listing of every release, served for `repo` as it is spelled there.
fn listing(scenario: &Path, repo: &str) {
    let listed: Vec<Value> = RELEASES
        .iter()
        .map(|r| {
            let download = format!("{FOO}/releases/download/{}", r.tag);
            json!({
                "tag_name": r.tag,
                "prerelease": r.prerelease,
                "draft": false,
                "published_at": format!("2026-11-01T{:02}:{:02}:00Z", r.minutes / 60, r.minutes % 60),
                "assets": [
                    {"name": "release.json", "browser_download_url": format!("{download}/release.json")},
                    {"name": r.zip, "browser_download_url": format!("{download}/{}", r.zip)},
                ],
            })
        })
        .collect();
    fixture(
        scenario,
        &format!("rest-listing-{}", repo.replace('/', "-")),
        &format!("https://api.github.com/repos/{repo}/releases?per_page=20"),
        200,
        &[("x-ratelimit-remaining", "59")],
        Some(&Value::from(listed).to_string()),
    );
}

/// `omaddons <args> --json`, both streams checked for private names.
fn json(log: &TestLog, home: &Home, args: &[&str]) -> Ran {
    let mut argv = args.to_vec();
    argv.push("--json");
    let ran = log.run(home, &argv);
    ran.assert_private();
    ran
}

/// `install -t <client> --version <version> --dry-run -- <r>` as JSON: the release id its
/// plan names (`--json` before `--`, which ends the options).
fn previewed_release_id(log: &TestLog, home: &Home, client: &str, version: &str, r: &str) -> Value {
    let argv = [
        "install",
        "-t",
        client,
        "--version",
        version,
        "--dry-run",
        "--json",
        "--",
        r,
    ];
    let ran = log.run(home, &argv);
    ran.ok().assert_private();
    ran.data()["approval"]["selection"][0]["release_id"].clone()
}

/// The tags whose `release.json` the home has downloaded so far, in order.
fn release_jsons(home: &Home) -> Value {
    json!(
        net_log(home)
            .entries
            .iter()
            .filter(|e| e.path.ends_with("/release.json"))
            .filter_map(|e| e.path.rsplit('/').nth(1).map(str::to_owned))
            .collect::<Vec<_>>()
    )
}

/// What `releases` lists, as `(version, channel, release id, assets, compat)`.
fn listed(data: &Value) -> Vec<Value> {
    data["releases"]
        .as_array()
        .unwrap_or_else(|| panic!("releases is a list: {data}")) // ubs:ignore — the test's own failure
        .iter()
        .map(|r| {
            json!([
                r["version"],
                r["channel"],
                r["release_id"],
                r["assets"],
                r["compat"]
            ])
        })
        .collect()
}

#[test]
fn github_releases_are_listed_from_one_request_judged_per_client_and_installable_as_listed() {
    let log = tlog!();
    log.step("home");
    let home = Home::new(&["wow", "wow_classic"]);
    publish(&home.http);

    log.step("info --releases");
    let ran = json(&log, &home, &["info", REF, "--releases"]);
    ran.ok();
    let data = ran.data();
    log.json("releases", &data["releases"]);
    log.assert_eq(
        "latest's own judgment",
        &data["latest"]["compat"],
        &json!({"classic": "declared", "retail": "declared"}),
    );
    // The beta and the older build are judged by their own release.json (omad-8c50i.79).
    log.assert_eq(
        "newest first: the beta for retail, the latest with latest's judgment, the older mists build",
        &json!(listed(data)),
        &json!([
            ["v3", "beta", "gh:o/foo@v3", ["Foo-v3.zip"], {"classic": "unlikely", "retail": "declared"}],
            ["v2", "stable", "gh:o/foo@v2", ["Foo-v2.zip"], {"classic": "declared", "retail": "declared"}],
            ["v1", "stable", "gh:o/foo@v1", ["Foo-v1-mists.zip"], {"classic": "declared", "retail": "unlikely"}],
        ]),
    );
    log.assert_eq(
        "dates",
        &json!(
            data["releases"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["published_at"].clone())
                .collect::<Vec<_>>()
        ),
        &json!([
            "2026-11-01T03:00:00Z",
            "2026-11-01T02:00:00Z",
            "2026-11-01T01:00:00Z"
        ]),
    );
    assert!(data.get("releases_unavailable").is_none(), "{data}");
    let requests = net_log(&home);
    log.assert_eq(
        "one listing request; the latest's release.json, then v3's and v1's",
        &json!([
            requests.count("api.github.com", "rest-releases"),
            release_jsons(&home),
        ]),
        &json!([1, ["v2", "v3", "v1"]]),
    );

    log.step("listed again: what each release.json said is remembered");
    let again = json(&log, &home, &["info", REF, "--releases"]);
    again.ok();
    log.assert_eq(
        "the same verdicts",
        &json!(listed(again.data())),
        &json!(listed(data)),
    );
    log.assert_eq(
        "no release.json read again",
        &release_jsons(&home),
        &json!(["v2", "v3", "v1"]),
    );

    log.step("info without --releases leaves both keys out");
    let plain = json(&log, &home, &["info", REF]);
    plain.ok();
    for key in ["releases", "releases_unavailable"] {
        assert!(plain.data().get(key).is_none(), "{key}: {}", plain.data());
    }

    log.step("--limit caps the list");
    let capped = json(&log, &home, &["info", REF, "--releases", "--limit", "2"]);
    capped.ok();
    let versions: Vec<&Value> = capped.data()["releases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["version"])
        .collect();
    log.assert_eq("two, newest first", &json!(versions), &json!(["v3", "v2"]));

    log.step("each listed release previews under its own release id");
    for (version, client) in [("v3", "retail"), ("v2", "retail"), ("v1", "classic")] {
        log.assert_eq(
            &format!("{version} on {client}"),
            &previewed_release_id(&log, &home, client, version, REF),
            &json!(format!("{REF}@{version}")),
        );
    }

    log.step("the human view");
    let human = log.run(&home, &["info", REF, "--releases"]);
    human.ok().assert_private();
    for expected in [
        "  releases:",
        "v3  2026-11-01",
        "beta",
        "likely on classic, retail",
        "likely on classic · not on retail",
    ] {
        assert!(
            human.stdout().contains(expected),
            "{expected:?} missing: {}",
            human.stdout()
        );
    }

    log.step("--offline asks nothing");
    let before = net_log(&home).len();
    let offline = json(&log, &home, &["info", REF, "--releases", "--offline"]);
    offline.ok();
    log.assert_eq("releases", &offline.data()["releases"], &Value::Null);
    log.assert_eq(
        "why",
        &offline.data()["releases_unavailable"],
        &json!({"reason": "offline"}),
    );
    log.assert_eq("no request", &net_log(&home).len(), &before);
}

/// The release memo holds the latest under the spelling that first asked for it; a ref
/// typed in another case lists its releases under its own, and the newest still keeps
/// latest's judgment.
#[test]
fn the_newest_release_keeps_latest_s_judgment_whatever_case_the_ref_is_typed_in() {
    let log = tlog!();
    log.step("home: the memo filled by gh:o/foo");
    let home = Home::new(&["wow", "wow_classic"]);
    publish(&home.http);
    listing(&home.http, "O/Foo");
    json(&log, &home, &["info", REF]).ok();

    log.step("info gh:O/Foo --releases, inside the memo's window");
    let ran = json(&log, &home, &["info", "gh:O/Foo", "--releases"]);
    ran.ok();
    let data = ran.data();
    log.json("releases", &data["releases"]);
    let newest = data["releases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["channel"] == "stable")
        .cloned()
        .unwrap_or(Value::Null);
    log.assert_eq(
        "(latest's id, the newest stable row's id)",
        &(&data["latest"]["release_id"], &newest["release_id"]),
        &(&json!("gh:o/foo@v2"), &json!("gh:O/Foo@v2")),
    );
    log.assert_eq(
        "the newest stable row keeps latest's judgment",
        &newest["compat"],
        &data["latest"]["compat"],
    );
    log.assert_eq(
        "latest's judgment",
        &data["latest"]["compat"],
        &json!({"classic": "declared", "retail": "declared"}),
    );
}

#[test]
fn sources_that_serve_their_latest_only_and_bad_limits_say_so() {
    let log = tlog!();
    let home = Home::new(&["wow"]);
    // A git branch (on GitHub, read through its commits feed with no git binary) and a
    // WowAce directory at a revision list nothing either (omad-8c50i.49): the widget
    // offers no Versions there (RELEASE_LISTINGS, tests/omarchy_widget.rs).
    for r in [
        "wowi:7032",
        "tukui:elvui",
        "url:https://github.com/o/foo/releases/download/v1/Foo.zip",
        "git:https://github.com/o/foo#main",
        "wowace:bug-grabber#r43:tmp/trunk/!BugGrabber",
    ] {
        log.step(r);
        let ran = json(&log, &home, &["info", r, "--releases", "--offline"]);
        ran.ok();
        log.assert_eq(
            &format!("{r}: latest only, whatever the network"),
            &ran.data()["releases_unavailable"],
            &json!({"reason": "source_lists_latest_only"}),
        );
        log.assert_eq(
            &format!("{r}: releases"),
            &ran.data()["releases"],
            &Value::Null,
        );
    }
    log.assert_eq(
        "none of them asked for a listing, or anything",
        &net_log(&home).len(),
        &0,
    );

    log.step("a disabled source");
    let set = json(
        &log,
        &home,
        &["config", "set", "sources.github.enabled", "false"],
    );
    set.ok();
    let ran = json(&log, &home, &["info", REF, "--releases", "--offline"]);
    ran.ok();
    log.assert_eq(
        "github off",
        &ran.data()["releases_unavailable"],
        &json!({"reason": "source_disabled"}),
    );

    log.step("--limit");
    for (limit, bound) in [("0", "1"), ("21", "20")] {
        let ran = json(&log, &home, &["info", REF, "--releases", "--limit", limit]);
        ran.fails(2, "usage");
        log.assert_eq(
            &format!("--limit {limit}: the fix uses the bound"),
            &ran.envelope()["error"]["fix_argv"],
            &json!(["omaddons", "info", REF, "--releases", "--limit", bound]),
        );
    }
    let ran = json(&log, &home, &["info", REF, "--limit", "5"]);
    ran.fails(2, "usage");
}

#[test]
fn wowace_lists_its_stable_tags_newest_first_each_installable_as_listed() {
    let log = tlog!();
    log.step("home");
    let home = Home::new(&["wow"]);
    common::wowace::serve_recorded(&home);

    log.step("info --releases");
    let ran = json(
        &log,
        &home,
        &["info", "wowace:bug-grabber", "--releases", "--limit", "3"],
    );
    ran.ok();
    let data = ran.data();
    log.json("releases", &data["releases"]);
    let releases = data["releases"].as_array().unwrap();
    log.assert_eq("three", &releases.len(), &3);
    log.assert_eq(
        "the first is the latest",
        &releases[0]["release_id"],
        &data["latest"]["release_id"],
    );
    for r in releases {
        log.assert_eq("stable", &r["channel"], &json!("stable"));
        log.assert_eq("undated", &r["published_at"], &Value::Null);
        assert!(
            r["release_id"]
                .as_str()
                .unwrap()
                .starts_with("wowace:bug-grabber@"),
            "{r}"
        );
    }
    log.assert_eq(
        "one tag list",
        &net_log(&home).count("repos.wowace.com", "wowace-tags"),
        &1,
    );

    log.step("the second previews under its own release id");
    let version = releases[1]["version"].as_str().unwrap();
    log.assert_eq(
        "release id",
        &previewed_release_id(&log, &home, "retail", version, "wowace:bug-grabber"),
        &releases[1]["release_id"],
    );

    log.step("a revision peg names one tree");
    let pegged = json(
        &log,
        &home,
        &["info", "wowace:bug-grabber#r152", "--releases", "--offline"],
    );
    pegged.ok();
    log.assert_eq(
        "latest only",
        &pegged.data()["releases_unavailable"],
        &json!({"reason": "source_lists_latest_only"}),
    );
}

const VUH: &str = "https://github.com/o/vuh";

/// Serves `gh:o/vuh`'s `releases`, newest first, as `(tag, flavor, interface)`: each
/// release's zip and `release.json` (none, a 404, for a flavor of `""`), the first as
/// the latest, and GitHub's REST listing of them all.
fn publish_vuh(scenario: &Path, releases: &[(&str, &str, u32)]) {
    let mut listed = Vec::new();
    for (i, (tag, flavor, interface)) in releases.iter().enumerate() {
        let download = format!("{VUH}/releases/download/{tag}");
        if flavor.is_empty() {
            fixture(
                scenario,
                &format!("no-release-json-{tag}"),
                &format!("{download}/release.json"),
                404,
                &[],
                None,
            );
        } else {
            let text = toc(&interface.to_string(), &[&format!("## Version: {tag}")]);
            let flavors = [(*flavor, *interface)];
            let assets: [Asset<'_>; 1] =
                [("Vuh.zip", &flavors, vec![("Vuh/Vuh.toc", text.as_str())])];
            gh_release_v(scenario, VUH, tag, &assets);
        }
        listed.push(json!({
            "tag_name": tag,
            "prerelease": false,
            "draft": false,
            "published_at": format!("2026-11-{:02}T00:00:00Z", 20 - i),
            "assets": [
                {"name": "release.json", "browser_download_url": format!("{download}/release.json")},
                {"name": "Vuh.zip", "browser_download_url": format!("{download}/Vuh.zip")},
            ],
        }));
    }
    gh_latest(scenario, VUH, releases[0].0);
    fixture(
        scenario,
        "rest-listing-o-vuh",
        "https://api.github.com/repos/o/vuh/releases?per_page=20",
        200,
        &[("x-ratelimit-remaining", "59")],
        Some(&Value::from(listed).to_string()),
    );
}

/// Each listed release's verdict on every client, as `(version, compat)`.
fn verdicts(data: &Value) -> Value {
    json!(
        data["releases"]
            .as_array()
            .unwrap_or_else(|| panic!("releases is a list: {data}")) // ubs:ignore — the test's own failure
            .iter()
            .map(|r| json!([r["version"], r["compat"]]))
            .collect::<Vec<_>>()
    )
}

/// omad-8c50i.79: on Retail, Classic Era and a 4.3.4 server, `gh:o/vuh`'s v2 (its newest,
/// for retail) keeps latest's judgment and v1 is judged by its own release.json, which
/// declares Classic Era alone; the look-back `info` makes for Classic Era read it, so
/// listing reads it no more, and a second listing reads nothing. `--offline` lists
/// nothing, as before, with no warning and no request.
#[test]
fn an_older_github_release_is_judged_on_each_client_by_its_own_release_json() {
    let log = tlog!();
    log.step("home: Retail, Classic Era and a 4.3.4 server; v2 for retail, v1 for Classic Era");
    let mut home = Home::new(&["wow", "wow_classic_era"]);
    let cata = common::home::legacy(&mut home, "wow-434", (4, 3, 4, 15_595));
    log.assert_eq("the 4.3.4 client", &cata.as_str(), &"cata");
    publish_vuh(
        &home.http,
        &[("v2", "mainline", 120_105), ("v1", "classic", 11_509)],
    );
    // The look-back info makes on Classic Era: the feed, then v1's prerelease check.
    gh_feed(
        &home.http,
        VUH,
        &[
            ("v2", "<p>For retail.</p>"),
            ("v1", "<p>For Classic Era.</p>"),
        ],
        None,
    );
    fixture(
        &home.http,
        "rest-o-vuh-v1",
        "https://api.github.com/repos/o/vuh/releases/tags/v1",
        200,
        &[("x-ratelimit-remaining", "58")],
        Some(
            &json!({"tag_name": "v1", "prerelease": false, "draft": false, "assets": []})
                .to_string(),
        ),
    );

    log.step("info --releases");
    let ran = json(&log, &home, &["info", "gh:o/vuh", "--releases"]);
    ran.ok();
    log.json("releases", &ran.data()["releases"]);
    log.assert_eq(
        "v2 as latest judges it; v1 declared on Classic Era alone",
        &verdicts(ran.data()),
        &json!([
            ["v2", {"cata": "unlikely", "era": "unlikely", "retail": "declared"}],
            ["v1", {"cata": "unlikely", "era": "declared", "retail": "unlikely"}],
        ]),
    );
    log.assert_eq("no warning", &ran.warnings(), &Vec::<String>::new());
    log.assert_eq(
        "v2's release.json for latest, v1's once, by the look-back",
        &release_jsons(&home),
        &json!(["v2", "v1"]),
    );

    log.step("listed again: nothing read");
    let before = net_log(&home).len();
    let again = json(&log, &home, &["info", "gh:o/vuh", "--releases"]);
    again.ok();
    log.assert_eq(
        "the same verdicts",
        &verdicts(again.data()),
        &verdicts(ran.data()),
    );
    let looked: Vec<String> = net_log(&home).entries[before..]
        .iter()
        .map(|e| e.path.clone())
        .filter(|p| {
            p.ends_with("/release.json")
                || p.ends_with("releases.atom")
                || p.contains("/releases/tags/")
        })
        .collect();
    log.assert_eq(
        "no release.json, feed or tag check: the listing's verdicts from the memo",
        &looked,
        &Vec::<String>::new(),
    );

    log.step("--offline lists nothing, as before");
    let before = net_log(&home).len();
    let offline = json(
        &log,
        &home,
        &["info", "gh:o/vuh", "--releases", "--offline"],
    );
    offline.ok();
    // The one warning is any offline info's: `latest` answered from the memo.
    log.assert_eq(
        "releases, why, warnings",
        &json!([
            &offline.data()["releases"],
            &offline.data()["releases_unavailable"],
            offline.warnings()
        ]),
        &json!([null, {"reason": "offline"}, ["stale_check"]]),
    );
    log.assert_eq("no request", &net_log(&home).len(), &before);
}

/// omad-8c50i.79: a listing reads at most `INFO_RELEASES_METADATA_MAX` (5) release.json
/// files, newest first among those not remembered; the rest are judged as listed, and the
/// next listing reads them. A release that publishes none (a 404) is judged as listed,
/// remembered, and not asked again; `--refresh` reads again, as many.
#[test]
fn a_listing_reads_at_most_five_release_jsons_newest_first_and_the_next_reads_on() {
    let log = tlog!();
    log.step("home: Retail; v8 newest, v7 to v1 older, all for retail, v5 with no release.json");
    let home = Home::new(&["wow"]);
    let mut releases = vec![];
    for n in (1..=8).rev() {
        let tag: &'static str = Box::leak(format!("v{n}").into_boxed_str());
        releases.push((tag, if n == 5 { "" } else { "mainline" }, 120_105_u32));
    }
    publish_vuh(&home.http, &releases);
    let compat = |hint: &str| json!({"retail": hint});

    log.step("the first listing reads v7 to v3");
    let first = json(&log, &home, &["info", "gh:o/vuh", "--releases"]);
    first.ok();
    log.assert_eq(
        "v8 as latest judges it; v7, v6, v4 and v3 by their own; v5, v2 and v1 as listed",
        &verdicts(first.data()),
        &json!([
            ["v8", compat("declared")],
            ["v7", compat("declared")],
            ["v6", compat("declared")],
            ["v5", compat("likely")],
            ["v4", compat("declared")],
            ["v3", compat("declared")],
            ["v2", compat("likely")],
            ["v1", compat("likely")],
        ]),
    );
    log.assert_eq("no warning", &first.warnings(), &Vec::<String>::new());
    log.assert_eq(
        "the latest's, then five, newest first",
        &release_jsons(&home),
        &json!(["v8", "v7", "v6", "v5", "v4", "v3"]),
    );

    log.step("the next listing reads v2 and v1, nothing it read before");
    let second = json(&log, &home, &["info", "gh:o/vuh", "--releases"]);
    second.ok();
    let all = json!([
        ["v8", compat("declared")],
        ["v7", compat("declared")],
        ["v6", compat("declared")],
        ["v5", compat("likely")],
        ["v4", compat("declared")],
        ["v3", compat("declared")],
        ["v2", compat("declared")],
        ["v1", compat("declared")],
    ]);
    log.assert_eq("every one judged but v5", &verdicts(second.data()), &all);
    log.assert_eq(
        "v2 and v1 only",
        &release_jsons(&home),
        &json!(["v8", "v7", "v6", "v5", "v4", "v3", "v2", "v1"]),
    );

    log.step("a third listing reads nothing");
    let third = json(&log, &home, &["info", "gh:o/vuh", "--releases"]);
    third.ok();
    log.assert_eq("the same", &verdicts(third.data()), &all);
    log.assert_eq(
        "no release.json",
        &release_jsons(&home),
        &json!(["v8", "v7", "v6", "v5", "v4", "v3", "v2", "v1"]),
    );

    log.step("--refresh reads again, five at most");
    let refreshed = json(
        &log,
        &home,
        &["info", "gh:o/vuh", "--releases", "--refresh"],
    );
    refreshed.ok();
    log.assert_eq(
        "the latest's again, then v7 to v3",
        &release_jsons(&home),
        &json!([
            "v8", "v7", "v6", "v5", "v4", "v3", "v2", "v1", "v8", "v7", "v6", "v5", "v4", "v3"
        ]),
    );
    log.assert_eq(
        "v2 and v1 as remembered: --refresh reads what it may and keeps the rest",
        &verdicts(refreshed.data()),
        &all,
    );
}
