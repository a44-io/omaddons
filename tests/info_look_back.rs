//! e2e suite: `info` names the older release a GitHub look-back finds for each client the newest release is not made for, as `install` would take it, from the memo or one look-back that `install` then reuses.
//!
//! A repository that publishes one release per client, as VuhDo does (README, "A
//! release per client (GitHub look-back)"): Titan's release is the newest, then Mists
//! Classic's, then Anniversary's. `info` judges each client by the newest release and,
//! where its metadata names other clients only, runs the look-back `install` runs, so
//! `latest.older_releases` names Mists' and Anniversary's own releases, and nothing for
//! Classic Era, which none serves (omad-8c50i.78). What it found is remembered against
//! the newest tag: a second `info`, `--offline`, and `install --dry-run` ask nothing
//! more of the feed, the `release.json` files or the API.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::home::Home;
use common::http::{RepoMeta, gh_repo};
use common::netlog::{NetLogView, net_log};
use common::tlog::{Ran, TestLog, tlog};
use serde_json::{Value, json};

use crate::install_look_back::support::{BCC, MISTS, REF, TITAN, serve};

/// The repository's description, so `about` is remembered and a second `info` sends
/// nothing at all.
fn describe(home: &Home) {
    gh_repo(
        &home.http,
        &RepoMeta {
            owner: "o",
            name: "vuhdo",
            description: Some("Raid frames, a release for each client"),
            stars: 7,
            pushed_at: "2026-10-27T00:00:00Z",
        },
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

/// The look-back's requests so far: `releases.atom`, older releases' `release.json`, and
/// the API's prerelease check of the release found.
fn look_back_requests(requests: &NetLogView) -> Value {
    let paths = |end: &str| {
        requests
            .entries
            .iter()
            .filter(|e| e.path.contains(end))
            .count()
    };
    json!({
        "feed": requests.count("github.com", "releases-atom"),
        "older_release_json": paths(&format!("/download/{}/release.json", MISTS.0))
            + paths(&format!("/download/{}/release.json", BCC.0)),
        "api_tags": paths("/releases/tags/"),
    })
}

/// `older_releases`' entry for a release of `REF`.
fn older(tag: &str, compat: &str) -> Value {
    json!({"version": tag, "release_id": format!("{REF}@{tag}"), "compat": compat})
}

/// Mists Classic and Anniversary each get their own older release, judged `declared`;
/// Titan's newest is its own, and Classic Era has none. A second `info` sends nothing,
/// `install --dry-run` on Mists Classic plans the release `info` named with no feed or
/// `release.json` request, and the `info` after it reads that plan's verdicts: the
/// newest proved not to load (`blocked`), Mists' own proved to (`verified`).
#[test]
fn info_names_the_release_install_takes_on_each_client_and_install_reuses_its_look_back() {
    let log = tlog!();
    log.step("VuhDo: Titan's release, then Mists Classic's, then Anniversary's");
    let home = Home::new(&[
        "wow_classic_titan",
        "wow_classic",
        "wow_anniversary",
        "wow_classic_era",
    ]);
    serve(&home.http, &[TITAN, MISTS, BCC], &[]);
    describe(&home);
    log.env(&home);

    log.step("info looks back where the newest release names other clients only");
    let ran = json(&log, &home, &["info", REF]);
    ran.ok();
    let latest = &ran.data()["latest"];
    log.json("latest", latest);
    log.assert_eq(
        "the newest release's verdict per client",
        &latest["compat"],
        &json!({
            "anniversary": "unlikely",
            "classic": "unlikely",
            "era": "unlikely",
            "titan": "declared",
        }),
    );
    log.assert_eq(
        "the older release made for each client the newest is not made for",
        &latest["older_releases"],
        &json!({
            "anniversary": older(BCC.0, "declared"),
            "classic": older(MISTS.0, "declared"),
        }),
    );
    log.assert_eq("no warning", &ran.warnings(), &Vec::<String>::new());
    let first = net_log(&home);
    log.json("the look-backs' requests", &look_back_requests(&first));
    log.assert_eq(
        "one prerelease check per release found",
        &look_back_requests(&first)["api_tags"],
        &json!(2),
    );
    let memo: Value = serde_json::from_str(&std::fs::read_to_string(home.memo()).unwrap()).unwrap();
    let remembered: Vec<&String> = memo["look_backs"].as_object().unwrap().keys().collect();
    log.json("the look-backs remembered", &json!(remembered));
    log.assert_eq(
        "one per client family looked back for, nothing found included",
        &remembered.len(),
        &3,
    );

    log.step("info again: everything is remembered, so nothing is asked");
    let again = json(&log, &home, &["info", REF]);
    again.ok();
    log.assert_eq(
        "the same older releases",
        &again.data()["latest"]["older_releases"],
        &latest["older_releases"],
    );
    log.assert_eq("no request", &net_log(&home).len(), &first.len());

    log.step("the human view names each client's older release");
    let human = log.run(&home, &["info", REF]);
    human.ok().assert_private();
    for expected in [
        format!(
            "  on anniversary: {}, an older release made for it · declared",
            BCC.0
        ),
        format!(
            "  on classic: {}, an older release made for it · declared",
            MISTS.0
        ),
    ] {
        assert!(
            human.stdout().contains(&expected),
            "{expected:?} missing: {}",
            human.stdout()
        );
    }
    assert!(!human.stdout().contains("on era:"), "{}", human.stdout());

    log.step("install --dry-run on Mists Classic plans that release from the memo");
    let before = look_back_requests(&net_log(&home));
    // `--json` before `--`, which ends the options.
    let argv = ["install", "-t", "classic", "--dry-run", "--json", "--", REF];
    let preview = log.run(&home, &argv);
    preview.ok().assert_private();
    log.assert_eq(
        "what it would install",
        &preview.data()["approval"]["selection"][0]["to_version"],
        &json!(MISTS.0),
    );
    assert!(
        preview
            .warnings()
            .contains(&"older_release_for_client".to_owned()),
        "{:?}",
        preview.warnings()
    );
    log.assert_eq(
        "no feed, release.json or API request for the look-back",
        &look_back_requests(&net_log(&home)),
        &before,
    );

    log.step("info after the plan: the newest proved not to load, Mists' own to load");
    let proved = json(&log, &home, &["info", REF]);
    proved.ok();
    let latest = &proved.data()["latest"];
    log.assert_eq(
        "Mists Classic's verdicts",
        &json!([
            latest["compat"]["classic"],
            latest["older_releases"]["classic"]
        ]),
        &json!(["blocked", older(MISTS.0, "verified")]),
    );
    log.assert_eq(
        "no look-back request",
        &look_back_requests(&net_log(&home)),
        &before,
    );
}

/// `--offline` reports only what is remembered: nothing before a look-back was made,
/// with no warning about it, and the look-back once an online `info` made it, with no
/// request either time.
#[test]
fn offline_info_reports_only_the_remembered_look_back() {
    let log = tlog!();
    log.step("VuhDo installed on Titan, whose newest release is its own");
    let home = Home::new(&["wow_classic_titan", "wow_classic"]);
    serve(&home.http, &[TITAN, MISTS, BCC], &[]);
    describe(&home);
    log.env(&home);
    let argv = ["install", "-t", "titan", "--json", "--", REF];
    log.run(&home, &argv).ok().assert_private();
    log.assert_eq(
        "no look-back yet",
        &look_back_requests(&net_log(&home)),
        &json!({"feed": 0, "older_release_json": 0, "api_tags": 0}),
    );

    log.step("info --offline: the newest from the memo, and no older release");
    let before = net_log(&home).len();
    let offline = json(&log, &home, &["info", REF, "--offline"]);
    offline.ok();
    let latest = &offline.data()["latest"];
    log.assert_eq(
        "Mists Classic's verdict",
        &latest["compat"]["classic"],
        &json!("unlikely"),
    );
    log.assert_eq("no older release", &latest["older_releases"], &json!({}));
    let warned = offline.warnings();
    assert!(
        !offline.envelope()["warnings"]
            .to_string()
            .contains("look-back"),
        "{warned:?}"
    );
    log.assert_eq("no request", &net_log(&home).len(), &before);

    log.step("info online makes the look-back");
    let online = json(&log, &home, &["info", REF]);
    online.ok();
    log.assert_eq(
        "Mists Classic's own release",
        &online.data()["latest"]["older_releases"],
        &json!({"classic": older(MISTS.0, "declared")}),
    );

    log.step("info --offline now reports it, still asking nothing");
    let before = net_log(&home).len();
    let offline = json(&log, &home, &["info", REF, "--offline"]);
    offline.ok();
    log.assert_eq(
        "the remembered look-back",
        &offline.data()["latest"]["older_releases"],
        &json!({"classic": older(MISTS.0, "declared")}),
    );
    log.assert_eq("no request", &net_log(&home).len(), &before);
}
