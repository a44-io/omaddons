//! e2e suite: a catalog name with a build per client family: search and info name each client's own build, info lists every build's installs, a refusal of another family's build names this client's own as its fix with --any-flavor still offered, and running that fix installs it
//!
//! BugGrabber is one catalog name with four builds (omad-8c50i.58): the modern tags, r152
//! for 3.3.5a, r130 for 2.4.3 and r43 for 1.12.1, and none for 4.3.4. Under every client
//! `search` and `info` hand out one ref, so each says which build each client gets
//! (`builds`); `info` lists the installs of every build whichever one was asked; and
//! installing one family's build on a client another build covers is still refused, with
//! that client's own build as the fix. Synthetic homes and the recorded WowAce answers
//! only.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use std::fs;

use serde_json::{Value, json};

use common::addons::toc;
use common::home::{Home, legacy};
use common::http::{Asset, Resp, fixture_method, gh_release};
use common::tlog::{Ran, TestLog, tlog};

const MODERN: &str = "wowace:bug-grabber";
const R152: &str = "wowace:bug-grabber#r152";
const R130: &str = "wowace:bug-grabber#r130";
const R43: &str = "wowace:bug-grabber#r43:tmp/trunk/!BugGrabber";

/// `omaddons <args> --json`, its output private.
fn run(log: &TestLog, home: &Home, args: &[&str]) -> Ran {
    let mut argv: Vec<&str> = args.to_vec();
    argv.push("--json");
    let ran = log.run(home, &argv);
    ran.assert_private();
    ran
}

/// A home with a retail client and four private-server clients, and the recorded WowAce
/// answers for BugGrabber's builds.
struct Scene {
    home: Home,
    /// 3.3.5a: the r152 build's client.
    wotlk: String,
    /// 2.4.3: r130's.
    tbc: String,
    /// 1.12.1: r43's.
    vanilla: String,
    /// 4.3.4: no build covers it.
    cata: String,
}

impl Scene {
    fn new(log: &TestLog) -> Self {
        let mut home = Home::new(&["wow"]);
        let wotlk = legacy(&mut home, "wow-335", (3, 3, 5, 12_340));
        let tbc = legacy(&mut home, "wow-243", (2, 4, 3, 8606));
        let vanilla = legacy(&mut home, "wow-1121", (1, 12, 1, 5875));
        let cata = legacy(&mut home, "wow-434", (4, 3, 4, 15595));
        home.serve_recorded("wowace-bug-grabber");
        log.env(&home);
        log.json(
            "the clients",
            &json!({ "retail": "mainline", &wotlk: "wrath-legacy", &tbc: "tbc-legacy", &vanilla: "vanilla-legacy", &cata: "cata-legacy" }),
        );
        Self {
            home,
            wotlk,
            tbc,
            vanilla,
            cata,
        }
    }

    /// Each covered client's own build, as `builds` names it.
    fn own_builds(&self) -> Value {
        json!({ "retail": MODERN, &self.wotlk: R152, &self.tbc: R130, &self.vanilla: R43 })
    }
}

/// The result named `name` among a search's results.
fn result<'a>(data: &'a Value, name: &str) -> &'a Value {
    data["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap_or_else(|| panic!("no result named {name}"))
}

/// `builds` as target id → ref, without each build's `compat`.
fn build_refs(builds: &Value) -> Value {
    Value::Object(
        builds
            .as_object()
            .unwrap()
            .iter()
            .map(|(id, b)| (id.clone(), b["ref"].clone()))
            .collect(),
    )
}

/// The `-v` debug lines of a run, as its stderr events carry them.
fn debug_lines(ran: &Ran) -> Vec<String> {
    ran.events()
        .iter()
        .filter(|e| e["level"] == "debug")
        .filter_map(|e| e["message"].as_str().map(str::to_owned))
        .collect()
}

/// The argv of each of an error's alternatives, in order.
fn alternatives(error: &Value) -> Vec<Value> {
    error["alternatives"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["argv"].clone())
        .collect()
}

/// `list --json` of every client, for "nothing changed".
fn listed(log: &TestLog, scene: &Scene) -> Value {
    run(log, &scene.home, &["list"]).ok().data().clone()
}

#[test]
fn search_under_all_names_each_clients_own_build() {
    let log = tlog!();
    let scene = Scene::new(&log);

    log.step("search");
    let ran = run(&log, &scene.home, &["search", "--catalog"]);
    ran.ok();
    let bug = result(ran.data(), "BugGrabber");
    log.assert_eq(
        "each covered client's own build, the 4.3.4 client left out",
        &bug["builds"],
        &scene.own_builds(),
    );
    log.assert_eq(
        "the result's ref is the default build's",
        &bug["ref"],
        &json!(MODERN),
    );
    log.assert_eq(
        "compat is as before: yes where a build covers the client, no where none does",
        &bug["compat"],
        &json!({ "retail": "yes", &scene.wotlk: "yes", &scene.tbc: "yes", &scene.vanilla: "yes", &scene.cata: "no" }),
    );
    let others: Vec<&Value> = ran.data()["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["name"] != "BugGrabber")
        .collect();
    assert!(others.len() > 10, "the rest of the catalog is listed");
    let with_builds: Vec<&Value> = others
        .iter()
        .filter(|r| !r["builds"].is_null())
        .map(|r| &r["name"])
        .collect();
    log.assert_eq(
        "every other result has builds null",
        &with_builds,
        &Vec::<&Value>::new(),
    );
    assert!(
        others
            .iter()
            .all(|r| r.as_object().unwrap().contains_key("builds")),
        "the key is always there"
    );

    log.step("search one client");
    let ran = run(
        &log,
        &scene.home,
        &["search", "--catalog", "-t", &scene.wotlk],
    );
    ran.ok();
    let bug = result(ran.data(), "BugGrabber");
    log.assert_eq("its ref is that client's build", &bug["ref"], &json!(R152));
    log.assert_eq(
        "builds holds that one client",
        &bug["builds"],
        &json!({ &scene.wotlk: R152 }),
    );

    log.step("search -v");
    let ran = run(&log, &scene.home, &["search", "--catalog", "-v"]);
    ran.ok();
    let notes: Vec<String> = debug_lines(&ran)
        .into_iter()
        .filter(|m| m.starts_with("BugGrabber: "))
        .collect();
    log.assert_eq(
        "one debug note per client given another build than the result's ref",
        &notes,
        &vec![
            format!(
                "BugGrabber: {}'s own build is {R130} (variant r130)",
                scene.tbc
            ),
            format!(
                "BugGrabber: {}'s own build is {R43} (variant r43)",
                scene.vanilla
            ),
            format!(
                "BugGrabber: {}'s own build is {R152} (variant r152)",
                scene.wotlk
            ),
        ],
    );
}

#[test]
fn info_by_name_or_any_build_names_every_clients_build() {
    let log = tlog!();
    let scene = Scene::new(&log);
    for (asked, version) in [
        ("buggrabber", "v12.1.1"),
        (MODERN, "v12.1.1"),
        (R152, "r152"),
    ] {
        log.step(&format!("info {asked}"));
        let ran = run(&log, &scene.home, &["info", asked]);
        ran.ok();
        let data = ran.data();
        log.assert_eq(
            "each covered client's own build",
            &build_refs(&data["builds"]),
            &scene.own_builds(),
        );
        let hint = data["builds"][&scene.wotlk]["compat"]
            .as_str()
            .unwrap_or("null");
        log.assert_eq(
            "the 3.3.5a client is likely to load its own build",
            &["verified", "declared", "likely"].contains(&hint),
            &true,
        );
        let hint = data["builds"]["retail"]["compat"]
            .as_str()
            .unwrap_or("null");
        log.assert_eq(
            "retail is likely to load its own",
            &["verified", "declared", "likely"].contains(&hint),
            &true,
        );
        log.assert_eq(
            "latest is the asked build's",
            &data["latest"]["version"],
            &json!(version),
        );
        assert!(data["warnings"].is_null(), "data carries no warnings");
        log.assert_eq("no warning", &ran.warnings(), &Vec::<String>::new());
    }

    log.step("info of a name without variants");
    let ran = run(&log, &scene.home, &["info", "weakauras", "--offline"]);
    ran.ok();
    log.assert_eq("builds is null", &ran.data()["builds"], &Value::Null);

    log.step("info, as a person reads it");
    let on_lines = |ran: &Ran| -> Vec<String> {
        ran.stdout()
            .lines()
            .filter(|l| l.trim_start().starts_with("on "))
            .map(str::to_owned)
            .collect()
    };
    let ran = log.run(&scene.home, &["info", MODERN]);
    ran.assert_private().ok();
    insta::assert_snapshot!("info_builds_human", ran.stdout());
    log.assert_eq(
        "one line per client whose build is another",
        &on_lines(&ran),
        &vec![
            format!("  on {}: its own build {R130} · likely", scene.tbc),
            format!("  on {}: its own build {R43} · likely", scene.vanilla),
            format!("  on {}: its own build {R152} · likely", scene.wotlk),
        ],
    );
    let ran = log.run(&scene.home, &["info", R152, "-t", &scene.wotlk]);
    ran.assert_private().ok();
    log.assert_eq(
        "none for a client asked about its own build",
        &on_lines(&ran),
        &Vec::<String>::new(),
    );
    let ran = log.run(&scene.home, &["info", "weakauras", "--offline"]);
    ran.assert_private().ok();
    log.assert_eq(
        "none for a name without variants",
        &on_lines(&ran),
        &Vec::<String>::new(),
    );

    log.step("info -v");
    let ran = run(&log, &scene.home, &["info", R152, "-v"]);
    ran.ok();
    let notes: Vec<String> = debug_lines(&ran)
        .into_iter()
        .filter(|m| m.starts_with("BugGrabber: "))
        .collect();
    log.assert_eq(
        "one debug note per client given another build than the asked one",
        &notes,
        &vec![
            format!("BugGrabber: retail's own build is {MODERN} (variant modern)"),
            format!(
                "BugGrabber: {}'s own build is {R130} (variant r130)",
                scene.tbc
            ),
            format!(
                "BugGrabber: {}'s own build is {R43} (variant r43)",
                scene.vanilla
            ),
        ],
    );
}

#[test]
fn info_lists_every_builds_installs() {
    let log = tlog!();
    let scene = Scene::new(&log);

    log.step("install by name");
    let ran = run(
        &log,
        &scene.home,
        &["install", "buggrabber", "-t", &scene.wotlk],
    );
    ran.ok();
    log.assert_eq(
        "the 3.3.5a client gets r152",
        &ran.data()["items"][0]["ref"],
        &json!(R152),
    );

    for asked in [MODERN, R130, "buggrabber"] {
        log.step(&format!("info by {asked}"));
        let ran = run(&log, &scene.home, &["info", asked]);
        ran.ok();
        let installed: Vec<Value> = ran.data()["installed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| json!([i["target"]["id"], i["version"]]))
            .collect();
        log.assert_eq(
            "the r152 install on the 3.3.5a client is listed",
            &installed,
            &vec![json!([scene.wotlk, "r152"])],
        );
    }
}

#[test]
fn an_unreadable_build_is_null() {
    let log = tlog!();
    let scene = Scene::new(&log);
    let compat_of = |data: &Value| -> Value {
        Value::Object(
            data["builds"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(id, b)| (id.clone(), b["compat"].clone()))
                .collect(),
        )
    };
    // A revision is one fixed build, known with no request: only the modern build's tag
    // list is ever read, so only retail's build can go unread.
    let fixed = json!({ "retail": null, &scene.wotlk: "likely", &scene.tbc: "likely", &scene.vanilla: "likely" });

    log.step("info offline, nothing remembered");
    let ran = run(&log, &scene.home, &["info", MODERN, "--offline"]);
    ran.ok();
    log.assert_eq(
        "every covered client is there",
        &build_refs(&ran.data()["builds"]),
        &scene.own_builds(),
    );
    log.assert_eq(
        "the modern build is unread, so its client's compat is null",
        &compat_of(ran.data()),
        &fixed,
    );
    log.assert_eq("latest is null too", &ran.data()["latest"], &Value::Null);
    log.assert_eq("and nothing warns", &ran.warnings(), &Vec::<String>::new());
    log.assert_eq(
        "nor is the run partial",
        &ran.envelope()["partial"],
        &json!(false),
    );

    log.step("info of another build offline, nothing remembered");
    let ran = run(&log, &scene.home, &["info", R152, "--offline"]);
    ran.ok();
    log.assert_eq(
        "the asked build is read, retail's is not",
        &json!([ran.data()["latest"]["version"], compat_of(ran.data())]),
        &json!(["r152", fixed]),
    );
    // The run before remembered the fixed builds: an offline answer from memory says so,
    // as it always does, and nothing warns about a build.
    log.assert_eq(
        "only the remembered answer's own warning",
        &ran.warnings(),
        &vec!["stale_check".to_owned()],
    );

    log.step("info online");
    let ran = run(&log, &scene.home, &["info", MODERN]);
    ran.ok();
    let online = compat_of(ran.data());
    assert!(
        online.as_object().unwrap().values().all(Value::is_string),
        "each build is judged: {online}"
    );

    log.step("info offline again");
    let ran = run(&log, &scene.home, &["info", R152, "--offline"]);
    ran.ok();
    log.assert_eq("the remembered judgments", &compat_of(ran.data()), &online);

    log.step("a build that fails");
    // A fresh home, so nothing is remembered, whose tag list answers 500: the modern
    // build cannot be read, asked here by the 3.3.5a build's ref.
    let broken = Scene::new(&log);
    fixture_method(
        &broken.home.http,
        "propfind-wow-bug-grabber-tags-c96c3ea4",
        "PROPFIND",
        "https://repos.wowace.com/wow/bug-grabber/tags/",
        &[Resp::status(500)],
    );
    let ran = run(&log, &broken.home, &["info", R152]);
    ran.ok();
    let data = ran.data();
    log.assert_eq(
        "retail's build is named, unjudged",
        &data["builds"]["retail"],
        &json!({ "ref": MODERN, "compat": null }),
    );
    log.assert_eq(
        "the other clients are judged",
        &json!([
            data["builds"][&broken.wotlk]["compat"],
            data["builds"][&broken.tbc]["compat"],
            data["builds"][&broken.vanilla]["compat"]
        ]),
        &json!(["likely", "likely", "likely"]),
    );
    let warnings = ran.envelope()["warnings"].as_array().unwrap().clone();
    log.assert_eq("one warning", &warnings.len(), &1);
    log.assert_eq(
        "about the client whose build it is",
        &warnings[0]["targets"],
        &json!(["retail"]),
    );
    assert!(
        warnings[0]["message"].as_str().unwrap().contains(MODERN),
        "it names the build: {}",
        warnings[0]
    );
    log.assert_eq(
        "the run is partial",
        &ran.envelope()["partial"],
        &json!(true),
    );
    log.assert_eq(
        "latest is the asked build's, read",
        &data["latest"]["version"],
        &json!("r152"),
    );
}

#[test]
fn another_familys_build_is_refused_with_the_clients_own_as_fix() {
    let log = tlog!();
    let scene = Scene::new(&log);
    let before = listed(&log, &scene);
    let wotlk = scene.wotlk.as_str();
    let cata = scene.cata.as_str();
    let prose = "check that the addon supports this client, or pin another release with --version";

    for (step, dry) in [
        ("modern on wotlk", false),
        ("modern on wotlk, dry run", true),
    ] {
        log.step(step);
        let mut args = vec!["install", MODERN, "-t", wotlk];
        if dry {
            args.push("--dry-run");
        }
        let ran = run(&log, &scene.home, &args);
        ran.fails(3, "no_compatible_release");
        let error = &ran.envelope()["error"];
        log.assert_eq(
            "the fix installs the client's own build",
            &error["fix_argv"],
            &json!(["omaddons", "install", R152, "-t", wotlk]),
        );
        log.assert_eq(
            "the fix, as a line",
            &error["fix"],
            &json!(format!("omaddons install '{R152}' -t {wotlk}")),
        );
        log.assert_eq(
            "info, then --any-flavor, in that order",
            &alternatives(error),
            &vec![
                json!(["omaddons", "info", MODERN, "-t", wotlk]),
                json!(["omaddons", "install", MODERN, "-t", wotlk, "--any-flavor"]),
            ],
        );
        log.assert_eq(
            "details name the asked ref and the client",
            &json!([error["details"]["ref"], error["details"]["target"]]),
            &json!([MODERN, wotlk]),
        );
    }

    log.step("r152 on retail");
    let ran = run(&log, &scene.home, &["install", R152, "-t", "retail"]);
    ran.fails(3, "no_compatible_release");
    let error = &ran.envelope()["error"];
    log.assert_eq(
        "the fix installs the modern build there",
        &error["fix_argv"],
        &json!(["omaddons", "install", MODERN, "-t", "retail"]),
    );
    log.assert_eq(
        "info first among the alternatives",
        &alternatives(error)[0],
        &json!(["omaddons", "info", R152, "-t", "retail"]),
    );

    log.step("modern on 4.3.4");
    let ran = run(&log, &scene.home, &["install", MODERN, "-t", cata]);
    ran.fails(3, "no_compatible_release");
    let error = &ran.envelope()["error"];
    log.assert_eq("the prose fix, as before", &error["fix"], &json!(prose));
    log.assert_eq("with no command", &error["fix_argv"], &Value::Null);
    log.assert_eq(
        "info, then --any-flavor",
        &alternatives(error),
        &vec![
            json!(["omaddons", "info", MODERN, "-t", cata]),
            json!(["omaddons", "install", MODERN, "-t", cata, "--any-flavor"]),
        ],
    );

    log.step("nothing changed");
    log.assert_eq(
        "every client's list is as before",
        &listed(&log, &scene),
        &before,
    );
}

#[test]
fn the_fix_installs_the_clients_own_build() {
    let log = tlog!();
    let scene = Scene::new(&log);
    let wotlk = scene.wotlk.as_str();

    log.step("refused");
    let ran = run(&log, &scene.home, &["install", MODERN, "-t", wotlk]);
    ran.fails(3, "no_compatible_release");
    let fix: Vec<String> = ran.envelope()["error"]["fix_argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().to_owned())
        .collect();

    log.step("run the fix");
    // The fix verbatim, without the binary's name.
    let args: Vec<&str> = fix.iter().skip(1).map(String::as_str).collect();
    let ran = run(&log, &scene.home, &args);
    ran.ok();
    log.assert_eq(
        "r152 is installed",
        &json!([
            ran.data()["items"][0]["ref"],
            ran.data()["items"][0]["status"]
        ]),
        &json!([R152, "installed"]),
    );

    log.step("list");
    let ran = run(&log, &scene.home, &["list", "-t", wotlk]);
    ran.ok();
    let addons: Vec<Value> = ran.data()["targets"][0]["addons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| json!([a["name"], a["ref"]]))
        .collect();
    log.assert_eq(
        "BugGrabber r152",
        &addons,
        &vec![json!(["BugGrabber", R152])],
    );

    log.step("undo");
    run(&log, &scene.home, &["undo"]).ok();
    let ran = run(&log, &scene.home, &["list", "-t", wotlk]);
    ran.ok();
    log.assert_eq(
        "the record is gone",
        &ran.data()["targets"][0]["addons"],
        &json!([]),
    );
}

#[test]
fn a_ref_without_variants_is_refused_as_today() {
    let log = tlog!();
    let home = Home::new(&["wow", "wow_classic_era"]);
    log.env(&home);
    // A GitHub addon whose one archive is built for retail alone.
    let toc_text = toc("120105", &["## Title: Qux"]);
    let assets: [Asset<'_>; 1] = [(
        "Qux.zip",
        &[("mainline", 120_105)],
        vec![("Qux/Qux.toc", toc_text.as_str())],
    )];
    gh_release(&home.http, "https://github.com/o/qux", "v1", &assets);

    log.step("a retail-only addon on an era client");
    let ran = run(&log, &home, &["install", "gh:o/qux", "-t", "era"]);
    ran.fails(3, "no_compatible_release");
    let error = &ran.envelope()["error"];
    log.assert_eq(
        "the prose fix",
        &error["fix"],
        &json!("check that the addon supports this client, or pin another release with --version"),
    );
    log.assert_eq("with no command", &error["fix_argv"], &Value::Null);
    log.assert_eq(
        "info, then --any-flavor",
        &alternatives(error),
        &vec![
            json!(["omaddons", "info", "gh:o/qux", "-t", "era"]),
            json!([
                "omaddons",
                "install",
                "gh:o/qux",
                "-t",
                "era",
                "--any-flavor"
            ]),
        ],
    );

    log.step("its search and info carry no builds");
    let ran = run(&log, &home, &["info", "gh:o/qux"]);
    ran.ok();
    log.assert_eq("info's builds is null", &ran.data()["builds"], &Value::Null);
}

#[test]
fn a_catalog_override_that_drops_a_build_falls_back() {
    let log = tlog!();
    let scene = Scene::new(&log);
    let wotlk = scene.wotlk.as_str();

    log.step("override");
    let dir = scene.home.env.config().join("omaddons/catalog.d");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("10-no-r152.toml"),
        "schema_version = \"1.0\"\n\n[[addon]]\nname = \"BugGrabber\"\nvariant = \"r152\"\nremove = true\n",
    )
    .unwrap();
    let without = json!({ "retail": MODERN, &scene.tbc: R130, &scene.vanilla: R43 });

    log.step("search");
    let ran = run(&log, &scene.home, &["search", "--catalog"]);
    ran.ok();
    log.assert_eq(
        "the 3.3.5a client has no build now",
        &result(ran.data(), "BugGrabber")["builds"],
        &without,
    );

    log.step("refused");
    let ran = run(&log, &scene.home, &["install", MODERN, "-t", wotlk]);
    ran.fails(3, "no_compatible_release");
    let error = &ran.envelope()["error"];
    log.assert_eq(
        "the prose fix, as before",
        &json!([error["fix"], error["fix_argv"]]),
        &json!([
            "check that the addon supports this client, or pin another release with --version",
            null
        ]),
    );

    log.step("info");
    let ran = run(&log, &scene.home, &["info", MODERN]);
    ran.ok();
    log.assert_eq(
        "the 3.3.5a client is absent from builds",
        &build_refs(&ran.data()["builds"]),
        &without,
    );
}

#[test]
fn copy_gives_each_client_its_own_build() {
    let log = tlog!();
    let scene = Scene::new(&log);

    log.step("install by name on retail");
    let ran = run(
        &log,
        &scene.home,
        &["install", "buggrabber", "-t", "retail"],
    );
    ran.ok();
    log.assert_eq(
        "retail gets the modern build",
        &ran.data()["items"][0]["ref"],
        &json!(MODERN),
    );

    log.step("copy to the 3.3.5a client");
    let ran = run(
        &log,
        &scene.home,
        &["copy", "--from", "retail", "--to", &scene.wotlk],
    );
    ran.ok();
    let items: Vec<Value> = ran.data()["targets"][0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| json!([i["ref"], i["status"]]))
        .collect();
    log.assert_eq(
        "it installs that client's own build",
        &items,
        &vec![json!([R152, "installed"])],
    );

    log.step("copy to the 4.3.4 client");
    let ran = run(
        &log,
        &scene.home,
        &["copy", "--from", "retail", "--to", &scene.cata],
    );
    let items: Vec<Value> = ran.envelope()["data"]["targets"][0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| json!([i["status"], i["skip_reason"]]))
        .collect();
    log.assert_eq(
        "skipped: no build covers it",
        &items,
        &vec![json!(["skipped", "no_build_for_target"])],
    );
}
