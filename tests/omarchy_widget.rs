//! The bar widget's contract with the CLI (M3-D2, M3-D41): `omarchy/Model.js`'s
//! template table and path registry against the binary's own, the widget constants
//! against `politeness.rs` and `limits.rs`, and the two pipeline steps around bun's
//! tests. `write_widget_fixtures` writes real envelopes for bun's reducers;
//! `validate_built_argv` parses exactly the argv bun built. Both are `#[ignore]`: the
//! widget pipeline (`scripts/gate.sh`, `argc widget-test`) runs them in order, with a
//! fresh `$OMADDONS_WIDGET_OUT`.
//! e2e suite: the widget's contract with the CLI, and the plan runner's scenes (M4-D28) as the real binary answers them.

use crate::common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use common::home::Home;
use common::http::{gh_feed, gh_latest, gh_latest_status, gh_release, github_search};
use common::tlog::{TestLog, tlog};
use common::tukui::{elvui, tukui_list};
use common::wowi::{FileEntry, wowi_filelist};
use omaddons::app::intent::StoredIntent;
use omaddons::app::precondition::BINDING_COMMANDS;
use omaddons::app::{self, command_name};
use omaddons::cli::Cli;
use serde_json::Value;
use support::{
    DESTRUCTIVE, Rel, behind, cli_paths, constant, fill, leading_path, model_js, out_dir, parse,
    positional_and_option_values, strings, templates, widget_flags, write_fixture,
};

/// The only argv elements a slot may sit inside: `config set`'s key for a client's own
/// setting, the client named by its key (the settings sheet's Clients, 1n2p.31).
const KEYED_SETTINGS: [&str; 2] = ["targets.{target}.name", "targets.{target}.family"];

/// `CLI_PATHS` has one row per registry path, with the registry's `mutates`, the
/// destructive paths and the binding paths (A4's `BINDING_COMMANDS`).
#[test]
fn cli_paths_mirror_the_registry() {
    let rows = cli_paths();
    let registry: BTreeSet<&str> = app::COMMANDS.iter().map(|c| c.name).collect();
    let listed: BTreeSet<&str> = rows.keys().map(String::as_str).collect();
    assert_eq!(listed, registry, "CLI_PATHS rows differ from app::COMMANDS");
    for (path, row) in &rows {
        assert_eq!(row["mutates"], app::mutates(path), "{path}: mutates");
        assert_eq!(
            row["destructive"],
            DESTRUCTIVE.contains(&path.as_str()),
            "{path}: destructive"
        );
        assert_eq!(
            row["binds"],
            BINDING_COMMANDS.contains(&path.as_str()),
            "{path}: binds"
        );
    }
    for path in DESTRUCTIVE.iter().chain(BINDING_COMMANDS) {
        assert!(registry.contains(path), "{path} is no registry path");
    }
}

/// `PLAN_PATHS` lists exactly the registry paths whose dry runs store a plan (M4-D22),
/// each once: the paths whose previewed actions the widget confirms through their plan.
#[test]
fn plan_paths_mirror_the_registry() {
    let listed: Vec<String> = serde_json::from_value(support::block(&model_js(), "PLAN_PATHS"))
        .expect("PLAN_PATHS is a list of strings");
    let unique: BTreeSet<&str> = listed.iter().map(String::as_str).collect();
    assert_eq!(
        unique.len(),
        listed.len(),
        "PLAN_PATHS repeats a path: {listed:?}"
    );
    let storing: BTreeSet<&str> = app::COMMANDS
        .iter()
        .filter(|c| c.stores_plan)
        .map(|c| c.name)
        .collect();
    assert_eq!(
        unique, storing,
        "PLAN_PATHS differs from app::COMMANDS' stores_plan"
    );
    let registry: BTreeSet<&str> = app::COMMANDS.iter().map(|c| c.name).collect();
    for path in &unique {
        assert!(registry.contains(path), "{path} is no registry path");
    }
}

/// README's key table, between `<!-- BEGIN KEYMAP` and `<!-- END KEYMAP -->` in the
/// `omarchy` section, is `KEYMAP`'s rows in order (design doc §3): each row's keys, the
/// title of its context (`KEY_CONTEXTS`) and its label. One table drives the widget's
/// dispatcher, its key reference and its tooltips, and this keeps README in step.
#[test]
fn readme_key_table_is_the_keymap() {
    let source = support::view_js();
    let rows = support::block(&source, "KEYMAP");
    let contexts = support::block(&source, "KEY_CONTEXTS");
    let titles: BTreeMap<&str, &str> = contexts
        .as_array()
        .expect("KEY_CONTEXTS is a list")
        .iter()
        .map(|c| (c["id"].as_str().unwrap(), c["title"].as_str().unwrap()))
        .collect();
    let mut expected = vec![
        "| Keys | Where | Does |".to_owned(),
        "|---|---|---|".to_owned(),
    ];
    for row in rows.as_array().expect("KEYMAP is a list") {
        let keys: Vec<String> = row["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| format!("`{}`", k.as_str().unwrap()))
            .collect();
        let context = row["context"].as_str().unwrap();
        let title = titles.get(context);
        assert!(
            title.is_some(),
            "KEYMAP context {context} has no KEY_CONTEXTS title"
        );
        expected.push(format!(
            "| {} | {} | {} |",
            keys.join(" "),
            title.copied().unwrap_or_default(),
            row["label"].as_str().unwrap()
        ));
    }
    let readme =
        fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md"))
            .expect("README.md reads");
    let begin = readme.find("<!-- BEGIN KEYMAP");
    let end = readme.find("<!-- END KEYMAP -->");
    assert!(
        begin.is_some() && end > begin,
        "README.md has no <!-- BEGIN KEYMAP --> … <!-- END KEYMAP --> table"
    );
    let (begin, end) = (begin.unwrap_or_default(), end.unwrap_or_default());
    let table: Vec<&str> = readme[begin..end]
        .lines()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .collect();
    assert_eq!(
        table,
        expected,
        "README's key table differs from KEYMAP in omarchy/View.js; it should read:\n{}",
        expected.join("\n")
    );
}

/// The widget offers Versions on an addon page's client line only where `info
/// --releases` lists releases (omad-8c50i.49): `RELEASE_LISTINGS` in omarchy/View.js, by
/// source kind, and `listsReleases`' rule that a WowAce ref pinned to a revision lists
/// nothing. For one ref of each source kind, the widget's own read (`addon_releases`)
/// lists releases exactly where the table says. A ref it says lists is read online with
/// its source's answers served; one it says does not is read offline, where only a
/// source that lists nothing answers `source_lists_latest_only` (any other is `offline`).
#[test]
fn the_widgets_release_listings_are_what_info_lists() {
    use common::http::{fixture, gh_release};
    use serde_json::json;

    let t = templates();
    let listings = support::block(&support::view_js(), "RELEASE_LISTINGS");
    let listings = listings.as_object().expect("RELEASE_LISTINGS is an object");
    let log = tlog!();
    log.step("a home where gh:o/foo and wowace:bug-grabber answer");
    let home = Home::new(&["wow"]);
    log.env(&home);
    gh_release(
        &home.http,
        support::FOO,
        "v1",
        &Rel::new("Foo", "v1").assets(),
    );
    let download = format!("{}/releases/download/v1", support::FOO);
    let listed = json!([{
        "tag_name": "v1", "prerelease": false, "draft": false, "published_at": "2026-11-01T01:00:00Z",
        "assets": [{"name": "Foo.zip", "browser_download_url": format!("{download}/Foo.zip")}],
    }]);
    fixture(
        &home.http,
        "rest-listing",
        "https://api.github.com/repos/o/foo/releases?per_page=20",
        200,
        &[("x-ratelimit-remaining", "59")],
        Some(&listed.to_string()),
    );
    common::wowace::serve_recorded(&home);
    let local = home.env.root().join("src/Foo");
    fs::create_dir_all(&local).unwrap();
    fs::write(
        local.join("Foo.toc"),
        common::addons::toc("120105", &["## Title: Foo", "## Version: 1.0"]),
    )
    .unwrap();
    let file = format!("file:{}", local.display());

    // (ref, its source kind as View.js's sourceKind names it)
    let refs = [
        ("gh:o/foo", "gh"),
        ("wowace:bug-grabber", "wowace"),
        ("wowace:bug-grabber#r152", "wowace"),
        ("wowace:bug-grabber#r43:tmp/trunk/!BugGrabber", "wowace"),
        ("wowi:7032", "wowi"),
        ("tukui:elvui", "tukui"),
        ("git:https://github.com/o/foo#main", "git"),
        (
            "url:https://github.com/o/foo/releases/download/v1/Foo.zip",
            "file",
        ),
        (file.as_str(), "file"),
    ];
    let kinds: BTreeSet<&str> = refs.iter().map(|(_, kind)| *kind).collect();
    for kind in listings.keys() {
        assert!(
            kinds.contains(kind.as_str()),
            "RELEASE_LISTINGS names {kind}, which no ref here checks"
        );
    }
    for (r, kind) in refs {
        log.step(r);
        // listsReleases: the table, then no WowAce revision peg (`#r<rev>`, `#r<rev>:<dir>`).
        let pegged = kind == "wowace"
            && r.split_once("#r").is_some_and(|(_, rest)| {
                let digits = rest.split(':').next().unwrap_or_default();
                !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
            });
        let widget = listings.get(kind) == Some(&Value::Bool(true)) && !pegged;
        let mut argv = fill(&t, "addon_releases", &[("ref", r)]);
        if !widget {
            argv.insert(0, "--offline".to_owned());
        }
        let ran = log.run(&home, &argv);
        ran.ok();
        let data = ran.data();
        let answer = (
            data["releases"].as_array().map(Vec::len),
            &data["releases_unavailable"],
        );
        log.json("the answer", &json!({"releases": data["releases"], "releases_unavailable": data["releases_unavailable"]}));
        if widget {
            assert!(
                matches!(answer, (Some(n), Value::Null) if n > 0),
                "{r}: the widget offers Versions, but info --releases lists none: {answer:?}"
            );
        } else {
            log.assert_eq(
                &format!("{r}: the widget offers no Versions, and info --releases says its source lists only its newest"),
                &(data["releases"].clone(), data["releases_unavailable"].clone()),
                &(Value::Null, json!({"reason": "source_lists_latest_only"})),
            );
        }
    }
}

/// An addon page never lists its own addon under NEEDS (omad-8c50i.90), and dropping it
/// is the widget's: `info` reports the TOC's own dependency list raw, even where it names
/// another folder of the same addon, as DBM-Core's names DBM-StatusBarTimers.
#[test]
fn info_keeps_a_toc_requiring_its_own_addons_folder_raw() {
    use common::http::gh_release;
    use serde_json::json;
    use support::CustomRel;

    let t = templates();
    let log = tlog!();
    log.step("a home where gh:o/foo ships Foo, whose TOC requires Foo_Options, and Foo_Options");
    let home = Home::new(&["wow"]);
    log.env(&home);
    let rel = CustomRel::new(
        "Foo.zip",
        "v1",
        &[
            ("Foo", &["## Dependencies: Foo_Options"]),
            ("Foo_Options", &[]),
        ],
    );
    gh_release(&home.http, support::FOO, "v1", &rel.assets());
    log.step("install it on retail");
    log.run(&home, &["install", "-t", "retail", "gh:o/foo"])
        .ok();
    log.step("the widget's read of its page, offline");
    let mut argv = fill(&t, "addon_info", &[("ref", "gh:o/foo")]);
    argv.insert(0, "--offline".to_owned());
    let ran = log.run(&home, &argv);
    ran.ok();
    let installed = &ran.data()["installed"];
    log.assert_eq(
        "one record of both folders, whose TOC's dependencies are the TOC's own list",
        &(
            installed[0]["folders"].clone(),
            installed[0]["toc"]["folder"].clone(),
            installed[0]["toc"]["dependencies"].clone(),
            installed.as_array().map(Vec::len),
        ),
        &(
            json!(["Foo", "Foo_Options"]),
            json!("Foo"),
            json!(["Foo_Options"]),
            Some(1),
        ),
    );
}

/// An addon page takes the TOC's title only from the folder named like the addon
/// (omad-8c50i.92), so it reads which folder's TOC `info` read: `toc.folder`, the first
/// folder's when no folder is named like the addon, as DBM's is DBM-Core's.
#[test]
fn info_says_whose_toc_it_read_when_no_folder_is_named_like_the_addon() {
    use common::http::gh_release;
    use serde_json::json;
    use support::CustomRel;

    let t = templates();
    let log = tlog!();
    log.step("a home whose catalog.d names FooPack: gh:o/foo, folders Foo-Core and Foo-GUI");
    let home = Home::new(&["wow"]);
    log.env(&home);
    let catalog_d = home.env.config().join("omaddons/catalog.d");
    fs::create_dir_all(&catalog_d).unwrap();
    fs::write(
        catalog_d.join("50-foopack.toml"),
        "schema_version = \"1.0\"\n\n[[addon]]\nname = \"FooPack\"\nref = \"gh:o/foo\"\nfolders = [\"Foo-Core\", \"Foo-GUI\"]\n",
    )
    .unwrap();
    let rel = CustomRel::new("Foo.zip", "v1", &[("Foo-Core", &[]), ("Foo-GUI", &[])]);
    gh_release(&home.http, support::FOO, "v1", &rel.assets());
    log.step("install FooPack on retail");
    log.run(&home, &["install", "-t", "retail", "FooPack"]).ok();
    log.step("the widget's read of its page, offline");
    let mut argv = fill(&t, "addon_info", &[("ref", "gh:o/foo")]);
    argv.insert(0, "--offline".to_owned());
    let ran = log.run(&home, &argv);
    ran.ok();
    let data = ran.data();
    let toc = &data["installed"][0]["toc"];
    log.assert_eq(
        "FooPack, of two folders, whose TOC read is its first folder's",
        &(
            data["name"].clone(),
            data["installed"][0]["folders"].clone(),
            toc["folder"].clone(),
            toc["title_plain"].clone(),
        ),
        &(
            json!("FooPack"),
            json!(["Foo-Core", "Foo-GUI"]),
            json!("Foo-Core"),
            json!("Foo-Core"),
        ),
    );
}

/// The plan scenarios (`omarchy/tests/qml/tst_plans.qml`, over the Fixtures.js the
/// pipeline generates) read only fixtures step 1 writes, and keep their thirteen
/// scenarios; the slice-2 demo asserts the first three by name.
#[test]
fn the_plan_scenarios_read_only_fixtures_the_binary_writes() {
    const SCENARIOS: &[&str] = &[
        "test_a_routine_matching_update_applies_with_no_dialog",
        "test_a_matching_update_that_adds_a_dependency_opens_the_dialog_naming_it",
        "test_a_moved_release_opens_the_dialog_with_changed_since_you_looked",
        "test_a_matching_update_that_replaces_local_edits_opens_the_dialog",
        "test_a_matching_update_with_extra_removals_opens_the_dialog",
        "test_equal_versions_from_another_asset_open_the_dialog",
        "test_a_stale_apply_previews_again_and_never_reruns_apply",
        "test_an_expired_plan_previews_again",
        "test_a_missing_plan_previews_again",
        "test_a_no_op_preview_refreshes_and_runs_nothing",
        "test_update_all_applies_when_every_row_matches",
        "test_a_removal_confirms_and_runs_apply_of_its_preview",
        "test_undo_last_confirms_through_apply",
    ];
    let qml = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("omarchy/tests/qml/tst_plans.qml"),
    )
    .unwrap();
    // Every quoted name that is a plan fixture's (the file holds no escaped quote).
    let named: BTreeSet<&str> = qml
        .split('"')
        .skip(1)
        .step_by(2)
        .filter(|s| s.starts_with("plan-"))
        .collect();
    assert!(!named.is_empty(), "tst_plans.qml names no plan fixture");
    for name in &named {
        assert!(
            support::PLAN_FIXTURES.contains(name),
            "tst_plans.qml reads {name}, which plans_fixtures does not write"
        );
    }
    for scenario in SCENARIOS {
        assert!(
            qml.contains(&format!("function {scenario}()")),
            "tst_plans.qml has no {scenario}"
        );
    }
}

/// The repair scenarios (`omarchy/tests/qml/tst_repairs.qml`, over the generated
/// Fixtures.js) read only fixtures `repair_fixtures` writes, and keep their six scenarios.
#[test]
fn the_repair_scenarios_read_only_fixtures_the_binary_writes() {
    const SCENARIOS: &[&str] = &[
        "test_a_credential_fix_from_issues_is_undone_with_undo_last_through_a_stored_plan",
        "test_a_set_aside_row_offers_no_fix_and_shows_its_explanation_and_command",
        "test_undo_last_reverts_a_repair_through_its_stored_plan",
        "test_a_credential_fix_previews_then_runs_bound_to_its_token",
        "test_a_stale_credential_fix_previews_again_and_runs_nothing_twice",
        "test_a_credential_fix_finished_after_the_panel_closed_notifies_once",
    ];
    let qml = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("omarchy/tests/qml/tst_repairs.qml"),
    )
    .unwrap();
    // Every quoted name that is a repair fixture's (the file holds no escaped quote).
    let named: BTreeSet<&str> = qml
        .split('"')
        .skip(1)
        .step_by(2)
        .filter(|s| s.starts_with("repair-") || s.starts_with("setaside-"))
        .collect();
    assert!(!named.is_empty(), "tst_repairs.qml names no repair fixture");
    for name in &named {
        assert!(
            support::REPAIR_FIXTURES.contains(name),
            "tst_repairs.qml reads {name}, which repair_fixtures does not write"
        );
    }
    for scenario in SCENARIOS {
        assert!(
            qml.contains(&format!("function {scenario}()")),
            "tst_repairs.qml has no {scenario}"
        );
    }
}

/// Stored previews use the same destructive policy as the widget's confirmation
/// dialogs; the widget's other destructive path (`targets rm`) stores no plan.
#[test]
fn stored_intents_are_destructive_where_the_widget_confirms() {
    let rows = cli_paths();
    for (path, destructive) in StoredIntent::PATHS {
        assert_eq!(
            destructive,
            DESTRUCTIVE.contains(&path),
            "{path}: stored intent and confirmation policy differ"
        );
        assert!(rows.contains_key(path), "{path}: no widget CLI_PATHS row");
        let row = &rows[path];
        assert_eq!(
            row["destructive"], destructive,
            "{path}: stored intent and widget CLI_PATHS disagree: {row}"
        );
    }
}

/// Every template is a registry command whose `mutates` is the registry's, previews
/// what is destructive (and asks first, `preview: confirm`), previews only on a path that
/// stores a plan (M4-D28), sets no flag the widget owns, and keeps every slot one argv
/// element where a hostile value cannot become a flag (M3-D2).
#[test]
fn every_template_is_a_registry_command_with_safe_slots() {
    let owned = widget_flags();
    let plan_paths: Vec<String> =
        serde_json::from_value(support::block(&model_js(), "PLAN_PATHS")).unwrap();
    for (name, template) in templates() {
        let argv = strings(&template["argv"]);
        let path = leading_path(&argv);
        assert!(path.is_some(), "{name}: no command path");
        let path = path.unwrap_or_default();
        let mutates = template["mutates"] == true;
        // An export copies a set (1n2p.37): without `--write` it writes nothing (README
        // `export`), so its template is a read, and it never names `--write`.
        if path == "export" {
            assert!(
                !mutates && !argv.iter().any(|a| a == "--write" || a == "--overwrite"),
                "{name}: an export template reads, and never writes a file"
            );
        } else {
            assert_eq!(mutates, app::mutates(&path), "{name}: mutates");
        }
        // Standard input (1n2p.37): a pasted list, for `sync -`'s confirmed preview alone.
        if let Some(stdin) = template.get("stdin") {
            assert!(
                stdin == "list"
                    && path == "sync"
                    && argv.iter().any(|a| a == "-")
                    && template.get("preview").is_some_and(|p| p == "confirm"),
                "{name}: standard input other than sync -'s confirmed preview"
            );
        }
        // Naming no actor (`actor: false`) is for `history`'s read alone, which reads an
        // explicit `--actor` as a filter: a change always records who made it.
        if let Some(actor) = template.get("actor") {
            assert!(
                actor == false && !mutates && path == "history",
                "{name}: actor is only ever false, on history's read"
            );
        }
        assert!(
            template.get("confirm").is_none(),
            "{name}: the confirm key is gone; a preview: confirm template asks first"
        );
        let preview = template.get("preview");
        if let Some(preview) = preview {
            assert!(
                preview == "match" || preview == "confirm" || preview == "bind",
                "{name}: preview is match, confirm or bind, not {preview}"
            );
            if preview == "bind" {
                // G2: a bound preview's Yes is its own argv with the preview's token, on a
                // path that binds and stores no plan (M4-D44), never a destructive one.
                assert!(
                    BINDING_COMMANDS.contains(&path.as_str()),
                    "{name}: bind on {path}, which takes no --if-match"
                );
                assert!(
                    !plan_paths.contains(&path),
                    "{name}: bind on {path}, a path that stores plans"
                );
                assert!(
                    !DESTRUCTIVE.contains(&path.as_str()),
                    "{name}: bind on the destructive {path}"
                );
            } else {
                assert!(
                    plan_paths.contains(&path),
                    "{name}: a preview on {path}, which stores no plan"
                );
            }
        }
        // Consent is a terminal's (M4-D38), and gc and doctor undo are never the widget's.
        assert!(
            path != "doctor gc" && path != "doctor undo",
            "{name}: a template on {path}"
        );
        if DESTRUCTIVE.contains(&path.as_str()) {
            assert!(
                preview.is_some_and(|p| p == "confirm"),
                "{name}: {path} needs preview: confirm"
            );
        }
        if mutates {
            assert!(
                template.get("lane").is_none(),
                "{name}: a mutation has no lane"
            );
        } else {
            assert!(
                template["lane"] == "local" || template["lane"] == "network",
                "{name}: lane"
            );
        }
        let separator = argv.iter().position(|a| a == "--");
        for (i, part) in argv.iter().enumerate() {
            let after = separator.is_some_and(|s| i > s);
            let flag = part.split('=').next().unwrap_or(part);
            if part.starts_with('-') && Some(i) != separator {
                assert!(!after, "{name}: flag {part} after --");
                assert!(
                    !owned.contains(&flag.to_owned()) && flag != "--dry-run",
                    "{name}: {flag} is the widget's"
                );
            }
            assert!(
                flag != "--force" && flag != "--yes",
                "{name}: {flag} gives consent, which only a terminal gives"
            );
            let Some(open) = part.find('{') else { continue };
            // A client's own setting (the settings sheet's Clients, 1n2p.31): `config set`'s
            // key names the client by its key, the one slot inside an element.
            if KEYED_SETTINGS.contains(&part.as_str()) {
                assert!(
                    path == "config set" && i == 2 && !after,
                    "{name}: {part} outside config set's key"
                );
                continue;
            }
            let slot = &part[open + 1..part.len() - 1];
            assert!(part.ends_with('}'), "{name}: malformed slot {part}");
            assert!(
                [
                    "target",
                    "addon",
                    "ref",
                    "backup",
                    "query",
                    "fm",
                    "path",
                    "run",
                    "value",
                    "name",
                    "version",
                    "channel",
                    "release_id",
                    "revision",
                    "folder"
                ]
                .contains(&slot),
                "{name}: unknown slot {part}"
            );
            // An addon omaddons doesn't manage, by its folder (the Addons view's Take over,
            // Don't ask again and Ask again, omad-take-over-follow-ups-hh9z7.4): the one
            // positional of `adopt`, `ignore` and `unignore`, after --, on one client.
            if slot == "folder" {
                assert!(
                    part == "{folder}"
                        && ["adopt", "ignore", "unignore"].contains(&path.as_str())
                        && argv[1..] == ["-t", "{target}", "--", "{folder}"],
                    "{name}: {{folder}} outside an unmanaged addon's change ({part} on {path})"
                );
            }
            // A release (RG-36) is `skip --release=` or `unskip --release=` and its revision
            // their `--revision=`: Skip this release and Offer again, nothing else's.
            if slot == "release_id" || slot == "revision" {
                let flag = if slot == "release_id" {
                    "--release"
                } else {
                    "--revision"
                };
                assert!(
                    *part == format!("{flag}={{{slot}}}") && (path == "skip" || path == "unskip"),
                    "{name}: {{{slot}}} outside {flag} on skip or unskip ({part} on {path})"
                );
            }
            // A release's version (an addon page's Versions, 1n2p.24) is `install
            // --version=`, which pins it; nothing else's.
            if slot == "version" {
                assert!(
                    part == "--version={version}" && path == "install",
                    "{name}: {{version}} outside --version on install ({part} on {path})"
                );
            }
            // A channel to follow (1n2p.24) is `update --channel=`, nothing else's.
            if slot == "channel" {
                assert!(
                    part == "--channel={channel}" && path == "update",
                    "{name}: {{channel}} outside --channel on update ({part} on {path})"
                );
            }
            // A setting's value (the settings sheet, 1n2p.31) is the one positional of
            // `config set`, after -- and after the key its template names: never a key,
            // never anything else's. A key holding a slot is a client's own setting.
            if slot == "value" {
                assert!(
                    part == "{value}"
                        && path == "config set"
                        && after
                        && i == argv.len() - 1
                        && argv.len() == 5
                        && (!argv[2].contains('{') || KEYED_SETTINGS.contains(&argv[2].as_str())),
                    "{name}: {{value}} outside config set's value ({part} on {path})"
                );
            }
            // A client's name, the one free text a change takes: the value of `config set
            // targets.{target}.name`, after --, nothing else's.
            if slot == "name" {
                assert!(
                    part == "{name}"
                        && path == "config set"
                        && after
                        && i == argv.len() - 1
                        && argv.len() == 5
                        && argv[2] == "targets.{target}.name",
                    "{name}: {{name}} outside a client's name ({part} on {path})"
                );
            }
            // A run's id is History's undo of one run (1n2p.30): `undo --run=`, nothing else.
            if slot == "run" {
                assert!(
                    part == "--run={run}" && path == "undo",
                    "{name}: {{run}} outside --run on undo ({part} on {path})"
                );
            }
            // A client folder the player types (1n2p.32) is the one positional of
            // `targets add`, after --, never anything else's.
            if slot == "path" {
                assert!(
                    part == "{path}" && path == "targets add" && after,
                    "{name}: {{path}} outside targets add's positional ({part} on {path})"
                );
            }
            // A failure-mode id is one `--only=` element of `doctor fix`, never a list.
            if slot == "fm" {
                assert!(
                    part == "--only={fm}" && path == "doctor fix",
                    "{name}: {{fm}} outside --only on doctor fix ({part} on {path})"
                );
            }
            if slot == "query" {
                assert!(!mutates, "{name}: free text in a mutation");
            }
            if open == 0 {
                let target_value =
                    slot == "target" && i > 0 && (argv[i - 1] == "-t" || argv[i - 1] == "--target");
                assert!(after || target_value, "{name}: positional {part} before --");
            } else {
                assert!(
                    part.starts_with("--") && part[..open].ends_with('=') && !after,
                    "{name}: {part} is not --opt={{slot}} before --"
                );
            }
        }
    }
}

/// `omarchy install`'s next steps suggest the key the widget's own first-run tip does
/// (1n2p.35): one constant on each side, held equal here.
#[test]
fn the_install_suggests_the_widgets_own_key() {
    let source = support::model_js();
    let line = source
        .lines()
        .find(|l| l.starts_with("var KEY_HINT_KEY = "))
        .unwrap_or_default();
    assert_eq!(
        line,
        format!(
            "var KEY_HINT_KEY = {:?}",
            omaddons::app::omarchy::KEY_HINT_KEY
        )
    );
}

/// `omarchy/manifest.json` is exactly the planned manifest (F1, M3-D5, M3-D10); E1 stamps
/// its `version` at install.
#[test]
fn the_manifest_is_the_planned_one() {
    let manifest: Value = serde_json::from_str(
        &fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("omarchy/manifest.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let expected = serde_json::json!({
      "schemaVersion": 1,
      "id": "a44.omaddons",
      "name": "omaddons",
      "version": "0.0.0-unstamped",
      "author": "A44 Labs",
      "license": "MIT",
      "description": "World of Warcraft addons on every client: updates, Lua errors and WTF backups, from the omaddons CLI.",
      "kinds": ["service", "bar-widget"],
      "entryPoints": { "service": "Service.qml", "barWidget": "BarWidget.qml" },
      "barWidget": {
        "displayName": "omaddons",
        "description": "One gamepad for every WoW client: a badge for pending addon updates, urgent when something is broken or an addon threw Lua errors, and a keyboard panel to update, undo, back up and restore. Every action is an omaddons command line, recorded and undoable.",
        "category": "Games",
        "aliases": ["omaddons", "wow", "warcraft", "addons"],
        "allowMultiple": false,
        "defaultSection": "right",
        "defaults": { "binary": "", "panelWidth": 600, "autoCheck": "On", "notifyUpdates": "Off", "notifyErrors": "On", "notifyWhilePlaying": "Off", "refreshIntervalSec": 300, "keyHint": "On", "takeOverHint": "On", "autoUpdate": "Off" },
        "schema": [
          { "key": "binary", "type": "path", "label": "omaddons binary", "defaultValue": "", "description": "Empty runs the omaddons on your PATH, then the path it reports. Set a path to run another build." },
          { "key": "panelWidth", "type": "integer", "label": "Panel width", "min": 400, "max": 800, "step": 20, "defaultValue": 600, "description": "How wide the panel opens, from 400 to 800 px; z in the panel fills the screen." },
          { "key": "autoCheck", "type": "enum", "label": "Check for updates when due", "options": ["On", "Off"], "defaultValue": "On", "description": "Run omaddons outdated in the background when a client's last check is older than check_interval_hours in omaddons' config.toml." },
          { "key": "autoUpdate", "type": "enum", "label": "Update addons by themselves", "options": ["On", "Off"], "defaultValue": "Off", "description": "After a background check, while no game runs, routine updates (exactly what the Updates view shows: nothing new, replaced or moved) install by themselves, and a notification offers Undo in History. A failure turns this Off. Off: updates wait for you." },
          { "key": "notifyUpdates", "type": "enum", "label": "Notify about new updates", "options": ["On", "Off"], "defaultValue": "Off", "description": "A notification when a check finds updates that weren't there before." },
          { "key": "notifyErrors", "type": "enum", "label": "Notify about Lua errors after a session", "options": ["On", "Off"], "defaultValue": "On", "description": "A notification once you quit, if the session left new Lua errors." },
          { "key": "notifyWhilePlaying", "type": "enum", "label": "Notify while a game runs", "options": ["On", "Off"], "defaultValue": "Off", "description": "Off keeps notifications quiet while a World of Warcraft client runs (or might), and says what came up in one notification when the last one stops." },
          { "key": "refreshIntervalSec", "type": "integer", "label": "Fallback refresh (seconds)", "min": 30, "max": 3600, "step": 30, "defaultValue": 300, "description": "Safety-net refresh behind the doorbell; 15 s while the panel is open." },
          { "key": "keyHint", "type": "enum", "label": "Show the keybinding tip", "options": ["On", "Off"], "defaultValue": "On", "description": "After the panel is first opened by mouse, the Issues view suggests the line that binds a key to it. Its Copy the line and Not now turn this Off." },
          { "key": "takeOverHint", "type": "enum", "label": "Offer the addons already there", "options": ["On", "Off"], "defaultValue": "On", "description": "While no client manages an addon, the Updates and Addons views offer the addons already there to take over and lead to the Issues view, which lists each client's take-over. Their Not now turns this Off; Issues keeps its take-overs." }
        ]
      },
      // The oldest contract the widget reads (omad-widget-plugin-3bcbh.4): Model.js's
      // CONTRACT_MIN, which this may raise and never lower. 1.3: Versions installs with
      // install --no-pin (omad-8c50i.87).
      "omaddons": { "contract_min": "1.3" }
    });
    assert_eq!(manifest, expected);
}

/// The widget's id is a literal in manifest.json and, once, in Model.js's `PLUGIN_ID`
/// (omad-widget-plugin-3bcbh.3); every other use goes through `Model.PLUGIN_ID`, so E1's
/// debug id seam, which stamps both, yields a separate widget (F7 check 8). It scans every
/// QML and JS file under `omarchy/`, tests included, and must find a planted
/// `serviceFor("<id>")`.
#[test]
fn the_plugin_id_is_a_literal_in_the_manifest_and_model_js_only() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("omarchy");
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(root.join("manifest.json")).unwrap()).unwrap();
    let id = manifest["id"].as_str().unwrap();
    let mut files = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "qml" || e == "js") {
                let name = path.strip_prefix(&root).unwrap().display().to_string();
                files.push((name, fs::read_to_string(&path).unwrap()));
            }
        }
    }
    assert!(!files.is_empty(), "no QML or JS under omarchy/");
    let model = &files.iter().find(|(name, _)| name == "Model.js").unwrap().1;
    let declared = format!("\nvar PLUGIN_ID = \"{id}\"\n");
    let line = model
        .find(&declared)
        .map(|at| model[..=at].matches('\n').count() + 1);
    assert_eq!(
        model.matches(&declared).count(),
        1,
        "Model.js declares its id once"
    );
    let only = vec![format!("Model.js:{}", line.unwrap())];
    assert_eq!(id_literals(&files, id), only);

    let bar = files
        .iter_mut()
        .find(|(name, _)| name == "BarWidget.qml")
        .unwrap();
    assert!(bar.1.contains("serviceFor(Model.PLUGIN_ID)"));
    bar.1 = bar.1.replacen(
        "serviceFor(Model.PLUGIN_ID)",
        &format!("serviceFor(\"{id}\")"),
        1,
    );
    let found = id_literals(&files, id);
    assert!(
        found.len() == 2
            && found.contains(&only[0])
            && found.iter().any(|f| f.starts_with("BarWidget.qml:")),
        "{found:?}"
    );
}

/// The widget lists `status`'s issues generically and matches no failure-mode id by name
/// (M4-D48), so an id the CLI narrows or splits changes nothing it decides. It scans every
/// production QML and JS file under `omarchy/` (its tests aside) for `fm-` before a
/// lowercase letter and for each id of the doctor's registry, and must find an id planted
/// in a copy of `Model.js`.
#[test]
fn the_widget_matches_no_issue_id_by_name() {
    use omaddons::doctor::registry::FAILURE_MODES;

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("omarchy");
    let mut files = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(&root).unwrap().display().to_string();
            if path.is_dir() {
                if name != "tests" {
                    stack.push(path);
                }
            } else if path.extension().is_some_and(|e| e == "qml" || e == "js") {
                files.push((name, fs::read_to_string(&path).unwrap()));
            }
        }
    }
    assert!(
        files.iter().any(|(name, _)| name == "Model.js"),
        "no Model.js under omarchy/"
    );
    // `name:line` of every `fm-` followed by a lowercase ASCII letter.
    let ids_named = |files: &[(String, String)]| -> Vec<String> {
        let mut out = Vec::new();
        for (name, text) in files {
            for (at, _) in text.match_indices("fm-") {
                let next = text[at + 3..].chars().next();
                if next.is_some_and(|c| c.is_ascii_lowercase()) {
                    out.push(format!("{name}:{}", text[..at].matches('\n').count() + 1));
                }
            }
        }
        out
    };
    assert_eq!(ids_named(&files), Vec::<String>::new());
    for row in FAILURE_MODES {
        assert_eq!(
            id_literals(&files, row.id),
            Vec::<String>::new(),
            "{}",
            row.id
        );
    }

    let planted = "fm-concurrency_primitives-journal-pending";
    let model = files
        .iter_mut()
        .find(|(name, _)| name == "Model.js")
        .unwrap();
    let line = model.1.lines().count() + 1;
    model
        .1
        .push_str(&format!("const planted = \"{planted}\";\n"));
    let at = format!("Model.js:{line}");
    assert_eq!(ids_named(&files), std::slice::from_ref(&at));
    assert_eq!(id_literals(&files, planted), [at]);
}

/// `name:line` of every file that names `id`. An id that merely starts with it
/// (`a44.omaddons-fixture`) is another id.
#[cfg(test)]
fn id_literals(files: &[(String, String)], id: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (name, text) in files {
        for (at, _) in text.match_indices(id) {
            let next = text[at + id.len()..].chars().next();
            if !next.is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_') {
                out.push(format!("{name}:{}", text[..at].matches('\n').count() + 1));
            }
        }
    }
    out
}

/// The flags the widget owns and puts first are the binary's global flags, so a clap
/// rename fails here and in `validate_built_argv`.
#[test]
fn the_widget_flags_are_global_flags_of_the_binary() {
    use clap::CommandFactory;
    let cli = Cli::command();
    let globals: BTreeSet<String> = cli
        .get_arguments()
        .filter(|a| a.is_global_set())
        .filter_map(|a| a.get_long().map(|l| format!("--{l}")))
        .collect();
    for flag in widget_flags()
        .iter()
        .map(String::as_str)
        .chain(["--dry-run"])
    {
        assert!(
            globals.contains(flag),
            "{flag} is no global flag of omaddons"
        );
    }
}

/// A network read's inactivity deadline outlasts the longest request politeness.rs
/// allows: every attempt timing out, and every retry waiting the longest Retry-After.
#[test]
fn the_network_deadline_outlasts_the_longest_polite_request() {
    use omaddons::politeness::{API_READ_TIMEOUT, MAX_RETRIES, RETRY_AFTER_CAP};
    let deadline = constant(&model_js(), "WIDGET_NETWORK_DEADLINE_SEC");
    let longest = u64::from(MAX_RETRIES + 1) * API_READ_TIMEOUT.as_secs()
        + u64::from(MAX_RETRIES) * RETRY_AFTER_CAP.as_secs();
    assert!(
        deadline >= longest,
        "WIDGET_NETWORK_DEADLINE_SEC {deadline} < {longest}"
    );
}

/// A pasted addon list (1n2p.37) is refused in the widget exactly past what `sync -`
/// reads from standard input, so the panel never sends a list the CLI would refuse for
/// its size, nor refuses one the CLI would read.
#[test]
fn the_paste_cap_is_what_sync_reads_from_standard_input() {
    assert_eq!(
        constant(&model_js(), "PASTE_MAX_BYTES"),
        omaddons::limits::SYNC_STDIN_MAX_BYTES
    );
}

/// Every template's worst-case output stays under `WIDGET_OUTPUT_MAX_BYTES`. The worst
/// case is every Battle.net flavor plus two custom clients, 400 addons each, all with
/// an update. Templates that list every addon are measured at 10 and 30 addons and
/// extrapolated per addon; one-addon templates are bounded by one client's share at
/// one addon; `search` and the changelog by their limits.
#[test]
fn the_output_cap_bounds_every_template() {
    use omaddons::limits::{
        CHANGELOG_MAX_CHARS, CHANGELOG_MAX_ENTRIES, ERRORS_LOCALS_MAX_CHARS,
        ERRORS_MESSAGE_MAX_CHARS, ERRORS_SHOWN_PER_ADDON, ERRORS_STACK_LINES_VERBOSE,
        SEARCH_MAX_RESULTS, SEARCH_SUMMARY_MAX_CHARS,
    };
    // A raw stack frame's characters (a path and a function name).
    const FRAME: u64 = 512;
    // A template's `--limit` value.
    let limit_of = |template: &Value| -> u64 {
        let args = template["argv"].as_array().unwrap();
        let at = args.iter().position(|a| a == "--limit").unwrap();
        args[at + 1].as_str().unwrap().parse().unwrap()
    };
    const CLIENTS: u64 = 12;
    const ADDONS: u64 = 400;
    // Room per row for what the limits do not cap (names, refs, dates), and per answer.
    const ROW: u64 = 4096;
    const ANSWER: u64 = 64 * 1024;
    let cap = constant(&model_js(), "WIDGET_OUTPUT_MAX_BYTES");
    let t = templates();
    let measured = [
        "status",
        "status_full",
        "list",
        "check",
        "update_all",
        "export_all",
    ];
    let sizes = |n: usize| -> BTreeMap<&str, u64> {
        let home = behind(n);
        let mut out = BTreeMap::new();
        for name in measured {
            let run = home.exec(&fill(&t, name, &[]));
            run.expect(0);
            out.insert(name, run.stdout.len() as u64);
        }
        out
    };
    let (small, large) = (sizes(10), sizes(30));
    let mut per_client = BTreeMap::new();
    for name in measured {
        // These list every addon; a flat answer means the homes did not differ.
        if matches!(name, "list" | "check" | "update_all" | "export_all") {
            assert!(large[name] > small[name], "{name}: {small:?} {large:?}");
        }
        let slope = large[name].saturating_sub(small[name]).div_ceil(20);
        let base = small[name].saturating_sub(10 * slope);
        per_client.insert(name, (base, slope));
        let worst = CLIENTS * (base + ADDONS * slope);
        assert!(worst < cap, "{name}: worst case {worst} bytes ≥ {cap}");
    }
    // The previewed Update all (M4-D28) and the apply of its plan, each on homes of
    // its own so the measurements above are unaffected.
    let plan_sizes = |n: usize| -> (u64, u64) {
        let home = behind(n);
        let preview = home.exec(&support::preview_of(fill(&t, "update_all", &[])));
        let id = support::planned(&preview.expect(0));
        let apply = home.exec(&support::apply_of(&id));
        apply.expect(0);
        (preview.stdout.len() as u64, apply.stdout.len() as u64)
    };
    let (small_plan, large_plan) = (plan_sizes(10), plan_sizes(30));
    for (name, small, large) in [
        ("update_all_preview", small_plan.0, large_plan.0),
        ("apply", small_plan.1, large_plan.1),
    ] {
        assert!(large > small, "{name}: {small} {large}");
        let slope = (large - small).div_ceil(20);
        let base = small.saturating_sub(10 * slope);
        let worst = CLIENTS * (base + ADDONS * slope);
        assert!(worst < cap, "{name}: worst case {worst} bytes ≥ {cap}");
    }
    let (base, slope) = per_client["update_all"];
    let (export_base, export_slope) = per_client["export_all"];
    // History (1n2p.30): `--limit` lines of `history -v`, each one client's transaction,
    // listing an item and an op per addon it changed: at worst every addon there. The
    // per-addon cost of one line is measured over homes of 10 and of 30 addons, each
    // installed and then updated: two lines, the install and the update, that each name
    // every addon.
    let history_slope = {
        let size = |n: usize| -> u64 {
            let home = behind(n);
            home.exec(&fill(&t, "update_all", &[])).expect(0);
            let run = home.exec(&fill(&t, "history", &[]));
            let envelope = run.expect(0);
            let kinds: Vec<&str> = envelope["data"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["kind"].as_str().unwrap())
                .collect();
            assert_eq!(kinds, ["update", "install"], "history: {envelope}");
            run.stdout.len() as u64
        };
        let (small, large) = (size(10), size(30));
        assert!(large > small, "history: {small} {large}");
        (large - small).div_ceil(20 * 2)
    };
    for (name, template) in &t {
        let argv = template["argv"].to_string();
        let bound = if measured.contains(&name.as_str()) {
            continue;
        } else if name == "update_target" || name == "adopt_target" {
            // One client's preview: an item and an approval row per addon (a take-over
            // adopts at most every folder there, 1n2p.32).
            Some(base + ADDONS * slope)
        } else if name == "adopt_all" {
            // Every client's take-over at once (omad-take-over-follow-ups-hh9z7.1): that
            // preview on each client, as Update all's is.
            Some(CLIENTS * (base + ADDONS * slope))
        } else if argv.contains("{query}") {
            Some(SEARCH_MAX_RESULTS as u64 * (SEARCH_SUMMARY_MAX_CHARS as u64 * 6 + ROW) + ANSWER)
        } else if argv.contains("--catalog") {
            // `search --catalog` has no cap: the built-in catalog's 66 entries beside up
            // to ~900 of a player's own (`catalog.d`), each row a hint per client. A
            // catalog past that fails the read as oversized, and Search's empty box then
            // says what to type (1n2p.26).
            const CATALOG_ENTRIES: u64 = 1_000;
            Some(
                CATALOG_ENTRIES * (SEARCH_SUMMARY_MAX_CHARS as u64 * 6 + ROW + CLIENTS * 32)
                    + ANSWER,
            )
        } else if argv.contains("--changelog") {
            Some(CHANGELOG_MAX_ENTRIES as u64 * (CHANGELOG_MAX_CHARS as u64 * 6 + ROW) + ANSWER)
        } else if argv.contains("--releases") {
            // An addon page's Versions (1n2p.24): at most INFO_RELEASES_MAX releases, each
            // with its archives' names and a hint per client, beside the addon's record on
            // each client.
            Some(
                omaddons::limits::INFO_RELEASES_MAX as u64 * (ROW + CLIENTS * 64)
                    + CLIENTS * ROW
                    + ANSWER,
            )
        } else if name == "errors" {
            // `--limit` addons per client, each listing at most ERRORS_SHOWN_PER_ADDON
            // strict errors.
            Some(CLIENTS * (limit_of(template) * ERRORS_SHOWN_PER_ADDON as u64 * ROW + ANSWER))
        } else if name == "errors_target" {
            // The same, for one client.
            Some(limit_of(template) * ERRORS_SHOWN_PER_ADDON as u64 * ROW + ANSWER)
        } else if name == "backups" {
            // `--limit` backups per client.
            Some(CLIENTS * (limit_of(template) * ROW + ANSWER))
        } else if name == "backups_detail" {
            // One client's `--limit` backups, each with the addons that wrote it.
            Some(limit_of(template) * (ROW + ADDONS * 256) + ANSWER)
        } else if matches!(
            name.as_str(),
            "backup_target" | "backup_all" | "backup_auto" | "restore" | "prune_backup"
        ) {
            // A record per client: ids and counts, never a list of files.
            Some(CLIENTS * ROW + ANSWER)
        } else if name == "targets_add" {
            // The clients the folder held (a Battle.net root holds several), one record
            // each (1n2p.32).
            Some(CLIENTS * ROW + ANSWER)
        } else if name == "errors_raw" {
            // One client, one addon, each error with its raw message, locals and the
            // verbose stack beside the strict one.
            let raw = (ERRORS_MESSAGE_MAX_CHARS + ERRORS_LOCALS_MAX_CHARS) as u64 * 6
                + 2 * ERRORS_STACK_LINES_VERBOSE as u64 * FRAME * 6;
            Some(ERRORS_SHOWN_PER_ADDON as u64 * (raw + ROW) + ANSWER)
        } else if name == "dismiss_errors" {
            // Counts per client, never a list of errors.
            Some(CLIENTS * ROW + ANSWER)
        } else if name == "config" {
            // Every setting omaddons knows (a fixed table of a few dozen) and each
            // client's overrides, a name, a value and its source each (1n2p.31): never a
            // list that grows with addons.
            Some((64 + CLIENTS * 3) * ROW + ANSWER)
        } else if name.starts_with("auth_") {
            // The token's state after storing or forgetting it (omad-r0to): never a list.
            Some(ROW + ANSWER)
        } else if name.starts_with("config_") || name == "targets_default" {
            // One setting (its name, its value and the one before it), or the one client
            // made the default.
            Some(ROW + ANSWER)
        } else if name == "history" {
            Some(limit_of(template) * (ROW + ADDONS * history_slope) + ANSWER)
        } else if name == "update_all_auto" {
            // The automatic update (RG-63): `update_all`'s items, a release that waits
            // being a skipped item in its place, on every client.
            Some(CLIENTS * (base + ADDONS * slope))
        } else if name == "undo_run" {
            // A run's undo puts back what it changed, a transaction per client: at worst
            // what an update of every addon on every client lists.
            Some(CLIENTS * (base + ADDONS * slope))
        } else if name == "undo_run_target" {
            // The same, on one client.
            Some(base + ADDONS * slope)
        } else if name == "export_target" {
            // One client's set, as `export_all` lists each (1n2p.37).
            Some(export_base + ADDONS * export_slope)
        } else if name == "sync_all" {
            // A pasted list's preview (1n2p.37): an item and an approval row per addon on
            // every client, as an update of every addon lists them.
            Some(CLIENTS * (base + ADDONS * slope))
        } else if name == "sync_target" {
            // The same, on one client.
            Some(base + ADDONS * slope)
        } else if matches!(name.as_str(), "doctor_fix" | "doctor_fix_target") {
            // A repair's report (G2): at most DOCTOR_FIX_MAX_ACTIONS planned primitives
            // (a larger plan is refused before it is reported), and every client's
            // findings.
            Some(
                omaddons::limits::DOCTOR_FIX_MAX_ACTIONS as u64 * support::ACTION_ROW
                    + CLIENTS * ADDONS * support::FINDING_ROW
                    + ANSWER,
            )
        } else if matches!(name.as_str(), "ignore" | "unignore") {
            // One client's list of folders left alone, at worst every folder there, and
            // the folders the run added or removed (omad-take-over-follow-ups-hh9z7.4).
            Some(2 * ADDONS * ROW + ANSWER)
        } else if name == "adopt_folder" || argv.contains("{addon}") || argv.contains("{ref}") {
            // One addon's change; a take-over's is one addon too, whatever its folders.
            Some(base + slope)
        } else {
            None
        };
        assert!(bound.is_some(), "{name}: bound its output in this test");
        assert!(
            bound.is_some_and(|b| b < cap),
            "{name}: worst case {bound:?} bytes ≥ {cap}"
        );
    }
    // The CLI reads the widget runs from CLI argv, not from a template (G2): a row's
    // `doctor explain`, every client's findings at worst.
    let explain = CLIENTS * ADDONS * support::FINDING_ROW + ANSWER;
    assert!(
        explain < cap,
        "doctor explain: worst case {explain} bytes ≥ {cap}"
    );
}

/// Pipeline step 3: every argv bun built (`built-argv.json`) parses with the binary's
/// clap as the command it was built for, with the widget's flags first and every
/// hostile slot value arriving whole as its positional or option value; every CLI argv
/// the classifier accepted parses as the path it reported, and every one it refused is
/// refused for the stated reason. Nothing is substituted here.
#[test]
#[ignore = "run by the widget pipeline after bun wrote built-argv.json"]
fn validate_built_argv() {
    let doc: Value =
        serde_json::from_str(&fs::read_to_string(out_dir().join("built-argv.json")).unwrap())
            .unwrap();
    let built = doc["built"].as_array().unwrap();
    assert!(!built.is_empty(), "bun built nothing");
    let names: BTreeSet<&str> = built
        .iter()
        .filter_map(|e| e["template"].as_str())
        .collect();
    let shipped = templates();
    assert_eq!(
        names,
        shipped.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        "bun skipped a template"
    );
    for entry in built {
        let argv = strings(&entry["argv"]);
        let cli = parse(&argv);
        assert_eq!(argv[0], doc["binary"], "{argv:?}");
        // A read whose template names no actor (`history`, which filters by an explicit
        // `--actor`) has every standard flag but that one.
        let anonymous = shipped
            .get(entry["template"].as_str().unwrap_or_default())
            .is_some_and(|t| t["actor"] == false);
        let standard: &[&str] = if anonymous {
            &["--json", "--reason"]
        } else {
            &["--json", "--actor", "widget", "--reason"]
        };
        assert_eq!(
            argv[1..=standard.len()],
            *standard,
            "{argv:?}: the standard flags come first"
        );
        // Past `--` clap reads a flag as one more positional, and parsing still works:
        // only slot values may follow it.
        let slots: Vec<&str> = entry["slots"]
            .as_object()
            .unwrap()
            .values()
            .filter_map(Value::as_str)
            .collect();
        if let Some(separator) = argv.iter().position(|a| a == "--") {
            for part in &argv[separator + 1..] {
                assert!(
                    slots.contains(&part.as_str()),
                    "{argv:?}: {part:?} after -- is no slot value"
                );
            }
        }
        assert!(cli.global.json, "{argv:?}: --json");
        assert_eq!(
            cli.global.actor.as_deref(),
            (!anonymous).then_some("widget"),
            "{argv:?}"
        );
        assert!(
            cli.global
                .reason
                .as_deref()
                .is_some_and(|r| r.ends_with(" (bar widget)")),
            "{argv:?}: --reason"
        );
        let path = command_name(cli.command.as_ref());
        assert_eq!(path, entry["path"], "{argv:?}");
        // An export without `--write` writes nothing (1n2p.37): the widget's are reads.
        if path == "export" {
            assert!(
                entry["mutates"] == false
                    && !argv.iter().any(|a| a == "--write" || a == "--overwrite"),
                "{argv:?}: an export the widget runs reads"
            );
        } else {
            assert_eq!(entry["mutates"], app::mutates(path), "{argv:?}");
        }
        assert_eq!(cli.global.dry_run, entry["preview"] == true, "{argv:?}");
        assert_eq!(
            cli.global.if_match.as_deref().unwrap_or(""),
            entry["token"].as_str().unwrap(),
            "{argv:?}"
        );
        let template = strings(&shipped[entry["template"].as_str().unwrap()]["argv"]);
        let values = positional_and_option_values(&argv);
        for (slot, value) in entry["slots"].as_object().unwrap() {
            let value = value.as_str().unwrap();
            // A client's own setting names it inside `config set`'s key (1n2p.31): the
            // key arrives whole, the client in it.
            let keyed = template
                .iter()
                .find(|p| KEYED_SETTINGS.contains(&p.as_str()));
            if let Some(keyed) = keyed
                && slot == "target"
            {
                let key = keyed.replace("{target}", value);
                assert!(argv.contains(&key), "{argv:?}: no {key:?}");
                continue;
            }
            // `-t {target}` is the global target; `targets default -- {target}` is
            // the command's own positional, below.
            if slot == "target" && template.iter().any(|p| p == "-t") {
                assert_eq!(cli.global.target.as_deref(), Some(value), "{argv:?}");
                continue;
            }
            let element = template
                .iter()
                .find(|p| p.ends_with(&format!("{{{slot}}}")));
            let expected = match element.and_then(|p| p.strip_suffix(&format!("={{{slot}}}"))) {
                Some(option) => (option.trim_start_matches('-').to_owned(), value.to_owned()),
                None => (String::new(), value.to_owned()),
            };
            assert!(
                values.contains(&expected),
                "{argv:?}: {{{slot}}} = {value:?} did not arrive as {expected:?} ({values:?})"
            );
        }
    }

    let owned = widget_flags();
    for entry in doc["classified"].as_array().unwrap() {
        let argv = strings(&entry["argv"]);
        let verdict = &entry["verdict"];
        let end = argv.iter().position(|a| a == "--").unwrap_or(argv.len());
        if verdict["ok"] == true {
            let reported = verdict["path"].as_str().unwrap();
            assert_eq!(
                leading_path(&argv[1..]).as_deref(),
                Some(reported),
                "{argv:?}"
            );
            assert_eq!(verdict["mutates"], app::mutates(reported), "{argv:?}");
            assert_eq!(
                verdict["destructive"],
                DESTRUCTIVE.contains(&reported),
                "{argv:?}"
            );
            assert_eq!(
                verdict["binds"],
                BINDING_COMMANDS.contains(&reported),
                "{argv:?}"
            );
            let runnable = strings(&entry["runnable"]);
            let cli = parse(&runnable);
            let path = command_name(cli.command.as_ref());
            assert!(
                path == reported || (reported == "backup" && path == "backup list"),
                "{runnable:?} parses as {path}, not {reported}"
            );
            assert_eq!(cli.global.actor.as_deref(), Some("widget"), "{runnable:?}");
            if entry["refusal"] == "destructive_without_preview" {
                assert!(
                    DESTRUCTIVE.contains(&reported) && !argv[..end].contains(&"--dry-run".into()),
                    "{argv:?}"
                );
                assert!(cli.global.dry_run, "{runnable:?} runs as a preview");
            } else {
                assert_eq!(entry["refusal"], "", "{argv:?}");
                assert!(
                    !DESTRUCTIVE.contains(&reported) || cli.global.dry_run,
                    "{runnable:?}: a destructive run without its preview"
                );
            }
            continue;
        }
        let reason = verdict["reason"].as_str().unwrap_or_default();
        assert!(
            [
                "widget_flag",
                "unknown_path",
                "not_omaddons",
                "malformed",
                "apply_outside_plan",
                "irreversible",
                "consent_flag",
                "doctor_gc",
                "own_flow_only"
            ]
            .contains(&reason),
            "{argv:?}: unknown reason {reason:?}"
        );
        // G2: the first two words before a flag, as the classifier reads them.
        let words: Vec<&str> = argv[1..end]
            .iter()
            .take_while(|a| !a.is_empty() && !a.starts_with('-'))
            .take(2)
            .map(String::as_str)
            .collect();
        match reason {
            "consent_flag" => assert!(
                argv[1..]
                    .iter()
                    .any(|a| matches!(a.split('=').next(), Some("--force" | "--yes"))),
                "{argv:?}: consent_flag without --force or --yes"
            ),
            "doctor_gc" => assert_eq!(words, ["doctor", "gc"], "{argv:?}"),
            "own_flow_only" => assert!(
                words == ["doctor", "fix"] || words == ["doctor", "undo"],
                "{argv:?}: own_flow_only on {words:?}"
            ),
            "irreversible" => assert!(
                argv[1..end]
                    .iter()
                    .any(|a| a.split('=').next() == Some("--purge")),
                "{argv:?}: irreversible without --purge"
            ),
            "widget_flag" => assert!(
                argv[1..end]
                    .iter()
                    .any(|a| owned.contains(&a.split('=').next().unwrap_or(a).to_owned())),
                "{argv:?}"
            ),
            "unknown_path" => assert_eq!(leading_path(&argv[1..end]), None, "{argv:?}"),
            "not_omaddons" => assert_ne!(argv[0], "omaddons", "{argv:?}"),
            "apply_outside_plan" => assert_eq!(
                leading_path(&argv[1..end]).as_deref(),
                Some("apply"),
                "{argv:?}: apply_outside_plan refuses an apply only"
            ),
            _ => assert!(argv.len() < 2, "{argv:?}"),
        }
    }

    // The apply a preview's plan runs (M4-D28): the plan's id, as offered, with the
    // widget's flags and nothing else; never a preview, never bound.
    let planned = doc["planned"].as_array().unwrap();
    assert!(!planned.is_empty(), "bun built no plan's apply");
    for entry in planned {
        let argv = strings(&entry["argv"]);
        let cli = parse(&argv);
        assert_eq!(argv[0], doc["binary"], "{argv:?}");
        assert_eq!(
            command_name(cli.command.as_ref()),
            "apply",
            "{argv:?}: apply …"
        );
        assert!(!cli.global.dry_run, "{argv:?}: apply … is no preview");
        assert_eq!(
            cli.global.if_match, None,
            "{argv:?}: apply … carries its plan's token"
        );
        assert_eq!(cli.global.actor.as_deref(), Some("widget"), "{argv:?}");
        assert!(
            cli.global
                .reason
                .as_deref()
                .is_some_and(|r| r.ends_with(" (bar widget)")),
            "{argv:?}: --reason"
        );
        let plan_id = match cli.command {
            Some(omaddons::cli::Command::Apply(args)) => Some(args.plan_id),
            _ => None,
        };
        assert_eq!(
            plan_id.as_deref(),
            entry["plan_id"].as_str(),
            "{argv:?}: apply … runs its plan's id"
        );
    }
}

#[cfg(test)]
mod support {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};

    use omaddons::cli::Cli;
    use serde_json::Value;

    use super::common::addons::toc;
    use super::common::home::{Home, Run};
    use super::common::http::{Asset, gh_latest, gh_release_v, paths};

    /// One planned repair primitive in a `doctor fix` report: two predicates, its
    /// paths, its backup and its size (G2). `repair_fixtures` measures the binary's
    /// rows against it: the credential chmod's is 352 bytes.
    pub const ACTION_ROW: u64 = 1024;
    /// One finding: its instance, label, evidence, remediation and explain argv. Measured
    /// by `repair_fixtures`: a `doctor fix` preview's finding is 922 bytes and a set-aside
    /// journal's `doctor explain` instance 1,378 (its journal path and attribution
    /// evidence), so 1,500; the doctor_fix bound of the_output_cap_bounds_every_template
    /// then stays below WIDGET_OUTPUT_MAX_BYTES (it allows up to about 1,520).
    pub const FINDING_ROW: u64 = 1500;

    /// The paths whose runs always go through a preview (M3-D9). `skip`, for its rollback
    /// (`skip --back`, design 7.7): previewed and confirmed like an undo.
    pub const DESTRUCTIVE: &[&str] = &[
        "remove",
        "skip",
        "undo",
        "doctor undo",
        "doctor gc",
        "backup restore",
        "backup prune",
        "targets rm",
    ];

    /// `omarchy/Model.js`.
    pub fn model_js() -> String {
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("omarchy/Model.js")).unwrap()
    }

    /// `omarchy/View.js`, which holds the key map (omad-widget-plugin-3bcbh.1).
    pub fn view_js() -> String {
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("omarchy/View.js")).unwrap()
    }

    /// The JSON literal of `var <name> = …` between `// BEGIN <name>` and `// END <name>`.
    pub fn block(source: &str, name: &str) -> Value {
        let begin = source.find(&format!("// BEGIN {name}"));
        let end = begin.and_then(|b| source[b..].find(&format!("// END {name}")).map(|e| e + b));
        let assignment = format!("var {name} = ");
        let start = begin.zip(end).and_then(|(b, e)| {
            source[b..e]
                .find(&assignment)
                .map(|s| s + b + assignment.len())
        });
        assert!(
            start.is_some(),
            "Model.js has no `{assignment}` between // BEGIN {name} and // END {name}"
        );
        let (start, end) = (start.unwrap_or_default(), end.unwrap_or_default());
        let parsed: Result<Value, _> = serde_json::from_str(source[start..end].trim());
        assert!(parsed.is_ok(), "{name} is not a JSON literal: {parsed:?}");
        parsed.unwrap_or_default()
    }

    /// The template table.
    pub fn templates() -> BTreeMap<String, Value> {
        serde_json::from_value(block(&model_js(), "COMMANDS")).unwrap()
    }

    /// The widget's path registry.
    pub fn cli_paths() -> BTreeMap<String, Value> {
        serde_json::from_value(block(&model_js(), "CLI_PATHS")).unwrap()
    }

    /// `var WIDGET_FLAGS = [...]`: the flags the widget owns.
    pub fn widget_flags() -> Vec<String> {
        let source = model_js();
        let line = source
            .lines()
            .find(|l| l.starts_with("var WIDGET_FLAGS = "))
            .expect("Model.js defines WIDGET_FLAGS on one line");
        serde_json::from_str(line.split_once(" = ").unwrap().1).unwrap()
    }

    pub fn strings(value: &Value) -> Vec<String> {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect()
    }

    /// The registry path an argument list (no program name) starts with: the longest
    /// one its first one or two words form before any flag. The classifier's rule,
    /// written again here so the two implementations can disagree.
    pub fn leading_path(args: &[String]) -> Option<String> {
        let words: Vec<&str> = args
            .iter()
            .take_while(|a| !a.is_empty() && !a.starts_with('-'))
            .take(2)
            .map(String::as_str)
            .collect();
        let known = |path: &str| omaddons::app::COMMANDS.iter().any(|c| c.name == path);
        if let [first, second] = words[..] {
            let two = format!("{first} {second}");
            if known(&two) {
                return Some(two);
            }
        }
        words.first().filter(|w| known(w)).map(|w| (*w).to_owned())
    }

    /// `argv` parsed by the binary's own clap.
    pub fn parse(argv: &[String]) -> Cli {
        use clap::Parser;
        let parsed = Cli::try_parse_from(argv);
        assert!(
            parsed.is_ok(),
            "{argv:?} does not parse: {}",
            parsed
                .as_ref()
                .err()
                .map(ToString::to_string)
                .unwrap_or_default()
        );
        parsed.expect("parsed above")
    }

    /// Every value the innermost subcommand of `argv` received: `("", value)` for a
    /// positional, `(long, value)` for an option.
    pub fn positional_and_option_values(argv: &[String]) -> Vec<(String, String)> {
        use clap::CommandFactory;
        let mut command = Cli::command();
        command.build();
        let mut matches = command.clone().try_get_matches_from(argv).unwrap();
        loop {
            let Some((name, sub)) = matches
                .subcommand()
                .map(|(name, sub)| (name.to_owned(), sub.clone()))
            else {
                break;
            };
            command = command.find_subcommand(&name).unwrap().clone();
            matches = sub;
        }
        let mut out = Vec::new();
        for arg in command.get_arguments() {
            let key = if arg.is_positional() {
                String::new()
            } else if let Some(long) = arg.get_long() {
                long.to_owned()
            } else {
                continue;
            };
            if let Ok(Some(raw)) = matches.try_get_raw(arg.get_id().as_str()) {
                out.extend(raw.map(|v| (key.clone(), v.to_string_lossy().into_owned())));
            }
        }
        out
    }

    /// One retail client with `n` addons one release behind: installed in one
    /// transaction, then a scenario where v2 is every addon's latest, with the release
    /// memo aged a day so the next check asks again.
    pub fn behind(n: usize) -> Home {
        let mut home = Home::new(&["wow"]);
        let names: Vec<String> = (0..n).map(|i| format!("addon{i:03}")).collect();
        let base = |name: &str| format!("https://github.com/o/{name}");
        for name in &names {
            gh_release_v(
                &home.http,
                &base(name),
                "v1",
                &Rel::new(name, "v1").assets(),
            );
            gh_latest(&home.http, &base(name), "v1");
        }
        let mut args = vec!["install".to_owned()];
        args.extend(names.iter().map(|name| format!("gh:o/{name}")));
        args.extend(["-t", "retail", "--json"].map(str::to_owned));
        home.exec(&args).expect(0);
        let latest = home.scenario("http-latest");
        for name in &names {
            gh_release_v(&latest, &base(name), "v2", &Rel::new(name, "v2").assets());
            gh_latest(&latest, &base(name), "v2");
        }
        let (mut memo, _) = omaddons::state::memo::load(&paths(&home.env));
        for entry in memo.entries.values_mut() {
            entry.fetched_at -= jiff::SignedDuration::from_hours(24);
        }
        home.seed_memo(&memo);
        home
    }

    /// The numeric value of `var <name> = <expr>` in Model.js, where `<expr>` is a
    /// number or a product of numbers.
    pub fn constant(source: &str, name: &str) -> u64 {
        let line = source
            .lines()
            .find(|l| l.starts_with(&format!("var {name} = ")));
        assert!(line.is_some(), "Model.js defines no {name}");
        let expr = line
            .and_then(|l| l.split_once(" = "))
            .map(|(_, e)| e)
            .unwrap_or_default();
        expr.split('*')
            .map(|f| f.trim().parse::<u64>().unwrap())
            .product()
    }

    /// `$OMADDONS_WIDGET_OUT`, the pipeline's fresh output directory.
    pub fn out_dir() -> PathBuf {
        PathBuf::from(
            std::env::var_os("OMADDONS_WIDGET_OUT")
                .expect("OMADDONS_WIDGET_OUT is set by the widget pipeline"),
        )
    }

    /// The flags the widget puts before every command (`--progress json` for the runs
    /// that report it).
    pub fn standard(progress: bool) -> Vec<String> {
        let mut argv: Vec<String> = ["--json", "--actor", "widget", "--reason"]
            .map(str::to_owned)
            .to_vec();
        argv.push("Fixture (bar widget)".to_owned());
        if progress {
            argv.extend(["--progress".to_owned(), "json".to_owned()]);
        }
        argv
    }

    /// Template `name` with its slots filled, after [`standard`]'s flags. Fixtures only:
    /// `validate_built_argv` never fills a slot itself.
    pub fn fill(
        templates: &BTreeMap<String, Value>,
        name: &str,
        slots: &[(&str, &str)],
    ) -> Vec<String> {
        let template = &templates[name];
        // As Model.buildArgv: every change, and every read on the network lane.
        let mut argv = standard(template["mutates"] == true || template["lane"] == "network");
        // A read that names no actor (`actor: false`: `history`, which reads `--actor` as
        // a filter).
        if template["actor"] == false {
            argv.drain(1..3);
        }
        for part in template["argv"].as_array().unwrap() {
            let mut part = part.as_str().unwrap().to_owned();
            for (slot, value) in slots {
                part = part.replace(&format!("{{{slot}}}"), value);
            }
            assert!(!part.contains('{'), "{name}: unfilled slot in {part}");
            argv.push(part);
        }
        argv
    }

    /// Every release `home`'s memo has seen, first seen a day earlier (`fetched_at`
    /// kept): a check just fetched them, and these scenes' updates have stood the
    /// automatic update's wait (RG-63), as a background check's usually have.
    pub fn settled(home: &Home) {
        let (mut memo, _) = omaddons::state::memo::load(&paths(&home.env));
        for entry in memo.entries.values_mut() {
            for seen in &mut entry.seen_releases {
                seen.first_seen_at -= jiff::SignedDuration::from_hours(24);
            }
        }
        home.seed_memo(&memo);
    }

    /// Writes a run's envelope to `<dir>/<name>.json` and its stderr (NDJSON) to
    /// `<name>.stderr.ndjson`, after checking the exit code and the envelope.
    pub fn write_fixture(dir: &Path, name: &str, run: &Run, code: i32) -> Value {
        let envelope = run.expect(code);
        fs::write(dir.join(format!("{name}.json")), &run.stdout).unwrap();
        if !run.stderr.is_empty() {
            fs::write(dir.join(format!("{name}.stderr.ndjson")), &run.stderr).unwrap();
        }
        envelope
    }

    pub const FOO: &str = "https://github.com/o/foo";
    pub const BAR: &str = "https://github.com/o/bar";
    pub const BAZ: &str = "https://github.com/o/baz";
    pub const LIBFOO: &str = "https://github.com/o/libfoo";
    pub const QUX: &str = "https://github.com/o/qux";

    /// Every fixture `plans_fixtures` writes (M4-D28): the plan runner's scenes, as the
    /// real binary answers them.
    pub const PLAN_FIXTURES: &[&str] = &[
        "plan-list",
        "plan-update-routine",
        "plan-update-routine-apply",
        "plan-update-noop",
        "plan-list-after",
        "plan-update-all",
        "plan-update-all-apply",
        "plan-history",
        "plan-undo",
        "plan-undo-apply",
        "plan-remove",
        "plan-remove-apply",
        "plan-moved-list",
        "plan-update-moved",
        "plan-apply-stale",
        "plan-update-v4",
        "plan-apply-expired",
        "plan-apply-not-found",
        "plan-asset-list",
        "plan-update-asset",
        "plan-dependency-list",
        "plan-update-dependency",
        "plan-install-dependency",
        "plan-local-edits-list",
        "plan-update-local-edits",
        "plan-removal-list",
        "plan-update-removal",
        "plan-install-two-retail",
        "plan-install-two-era",
        "plan-install-two-retail-apply",
        "plan-install-two-era-apply",
        "plan-install-one-retail",
        "plan-install-one-retail-apply",
    ];

    /// Every fixture `repair_fixtures` writes (G2): the doctor's repairs as the real
    /// binary answers the widget's argv, with the context their paths shorten against
    /// and the argv that ran.
    pub const REPAIR_FIXTURES: &[&str] = &[
        "repair-context",
        "repair-argv",
        "repair-status",
        "repair-preview",
        "repair-run",
        "repair-status-after",
        "repair-undo-preview",
        "repair-undo-apply",
        "repair-stale",
        "setaside-status",
        "setaside-explain",
    ];

    /// `argv` (a filled template) as its preview: `--dry-run` after the standard flags.
    pub fn preview_of(mut argv: Vec<String>) -> Vec<String> {
        argv.insert(standard(true).len(), "--dry-run".to_owned());
        argv
    }

    /// The widget's `apply` of plan `id`.
    pub fn apply_of(id: &str) -> Vec<String> {
        let mut argv = standard(true);
        argv.extend(["apply".to_owned(), id.to_owned()]);
        argv
    }

    /// A preview's stored plan: its id, a ULID, offered exactly once as
    /// `omaddons apply <id>`.
    pub fn planned(env: &Value) -> String {
        let id = env["data"]["plan_id"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        assert!(
            id.len() == 26
                && id
                    .chars()
                    .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase()),
            "a plan id: {env}"
        );
        let offers: Vec<&Value> = env["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["action"] == "apply")
            .collect();
        assert_eq!(offers.len(), 1, "one apply offer: {env}");
        assert_eq!(
            offers[0]["argv"],
            serde_json::json!(["omaddons", "apply", id]),
            "{env}"
        );
        id
    }

    /// A release asset `file` holding each folder's TOC (with `lines` beyond its title
    /// and version) and a `core.lua` per tag: for scenes that need another file name,
    /// several folders, or a TOC that requires something.
    pub struct CustomRel {
        file: String,
        entries: Vec<(String, String)>,
    }

    impl CustomRel {
        pub fn new(file: &str, tag: &str, folders: &[(&str, &[&str])]) -> Self {
            let mut entries = Vec::new();
            for (folder, lines) in folders {
                let title = format!("## Title: {folder}");
                let version = format!("## Version: {tag}");
                let mut all = vec![title.as_str(), version.as_str()];
                all.extend(lines.iter());
                entries.push((format!("{folder}/{folder}.toc"), toc(INTERFACES, &all)));
                entries.push((format!("{folder}/core.lua"), format!("-- {folder} {tag}")));
            }
            Self {
                file: file.to_owned(),
                entries,
            }
        }

        pub fn assets(&self) -> [Asset<'_>; 1] {
            [(
                self.file.as_str(),
                FLAVORS,
                self.entries
                    .iter()
                    .map(|(p, t)| (p.as_str(), t.as_str()))
                    .collect(),
            )]
        }
    }

    /// Retail and Classic Era.
    pub const INTERFACES: &str = "11509, 120105";
    pub const FLAVORS: &[(&str, u32)] = &[("mainline", 120_105), ("classic", 11_509)];

    /// A release's one asset: `<Name>.zip` with `<Name>/<Name>.toc` and a `core.lua`
    /// that differs per tag.
    pub struct Rel {
        file: String,
        toc_path: String,
        toc: String,
        core_path: String,
        core: String,
    }

    impl Rel {
        pub fn new(name: &str, tag: &str) -> Self {
            let title = format!("## Title: {name}");
            let version = format!("## Version: {tag}");
            Self {
                file: format!("{name}.zip"),
                toc_path: format!("{name}/{name}.toc"),
                toc: toc(INTERFACES, &[&title, &version]),
                core_path: format!("{name}/core.lua"),
                core: format!("-- {name} {tag}"),
            }
        }

        /// [`Rel::new`] whose TOC also holds `line` (an `## X-Website:` naming its
        /// repository, for `adopt`'s evidence).
        pub fn with_line(name: &str, tag: &str, line: &str) -> Self {
            let mut rel = Self::new(name, tag);
            let (title, version) = (format!("## Title: {name}"), format!("## Version: {tag}"));
            rel.toc = toc(INTERFACES, &[&title, &version, line]);
            rel
        }

        /// Puts the release's folder into `addons` by hand, as another manager or an
        /// unzip would (`core` replaces its `core.lua` when given: edited files).
        pub fn place(&self, addons: &std::path::Path, core: Option<&str>) {
            let toc_path = addons.join(&self.toc_path);
            fs::create_dir_all(toc_path.parent().unwrap()).unwrap();
            fs::write(&toc_path, &self.toc).unwrap();
            fs::write(addons.join(&self.core_path), core.unwrap_or(&self.core)).unwrap();
        }

        pub fn assets(&self) -> [Asset<'_>; 1] {
            [(
                self.file.as_str(),
                FLAVORS,
                vec![
                    (self.toc_path.as_str(), self.toc.as_str()),
                    (self.core_path.as_str(), self.core.as_str()),
                ],
            )]
        }
    }
}

/// Runs `argv` on `home` through the log, writes its envelope as fixture `name`
/// (expecting exit `code`), logs it, and returns it.
#[cfg(test)]
fn plan_fixture(
    log: &TestLog,
    home: &Home,
    dir: &std::path::Path,
    name: &str,
    argv: &[String],
    code: i32,
) -> Value {
    let ran = log.run(home, argv);
    let envelope = write_fixture(dir, name, &ran.run, code);
    log.json(name, &envelope);
    envelope
}

/// The addon `name`'s row on client `id` in a `list` envelope.
#[cfg(test)]
fn list_row<'a>(list: &'a Value, id: &str, name: &str) -> &'a Value {
    let target = list["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id);
    let row = target.and_then(|t| {
        t["addons"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == name)
    });
    assert!(row.is_some(), "no {name} on {id}: {list}");
    row.unwrap_or(&Value::Null)
}

/// The plan runner's scenes (M4-D28), from the real binary, for the bun and QML
/// scenarios: previews, their `apply`, and `apply`'s refusals. Each fixture's shape is
/// asserted before it is written; `PLAN_FIXTURES` lists exactly what is written.
#[cfg(test)]
fn plans_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::http::gh_release_v;
    use support::{CustomRel, PLAN_FIXTURES, apply_of, planned, preview_of};

    let log = tlog!();
    let foo = |tag: &str| Rel::new("Foo", tag);
    let update_foo = || {
        preview_of(fill(
            t,
            "update_addon",
            &[("target", "retail"), ("addon", "Foo")],
        ))
    };

    log.step("scene A: routine, Update all, undo and remove through apply");
    let mut home = Home::new(&["wow", "wow_classic_era"]);
    for (base, name) in [(support::FOO, "Foo"), (support::BAR, "Bar")] {
        let (old, new) = (Rel::new(name, "v1"), Rel::new(name, "v2"));
        home.installed_behind(
            base,
            ("v1", &old.assets()),
            ("v2", &new.assets()),
            &["retail", "era"],
        );
    }
    log.run(&home, &fill(t, "check", &[])).ok();
    support::settled(&home);
    let list = plan_fixture(&log, &home, dir, "plan-list", &fill(t, "list", &[]), 0);
    let latest = &list_row(&list, "retail", "Foo")["latest"];
    assert_eq!(
        (&latest["source"], &latest["release_id"], &latest["asset"]),
        (&"github".into(), &"gh:o/foo@v2".into(), &"Foo.zip".into()),
        "the row names its release: {list}"
    );
    let preview = plan_fixture(&log, &home, dir, "plan-update-routine", &update_foo(), 0);
    assert_eq!(preview["data"]["approval"]["routine"], true, "{preview}");
    let id = planned(&preview);
    log.note("plan-update-routine: approval.routine true, one apply offer");
    let applied = plan_fixture(
        &log,
        &home,
        dir,
        "plan-update-routine-apply",
        &apply_of(&id),
        0,
    );
    assert_eq!(applied["data"]["applied"]["command"], "update", "{applied}");
    assert_eq!(
        applied["data"]["outcomes"][0]["status"], "committed",
        "{applied}"
    );
    let noop = plan_fixture(&log, &home, dir, "plan-update-noop", &update_foo(), 0);
    assert!(noop["data"]["plan_id"].is_null(), "{noop}");
    assert_eq!(
        noop["data"]["approval"]["selection"],
        serde_json::json!([]),
        "{noop}"
    );
    assert!(
        noop["commands"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["action"] != "apply"),
        "no apply offer: {noop}"
    );
    plan_fixture(
        &log,
        &home,
        dir,
        "plan-list-after",
        &fill(t, "list", &[]),
        0,
    );
    let all = plan_fixture(
        &log,
        &home,
        dir,
        "plan-update-all",
        &preview_of(fill(t, "update_all", &[])),
        0,
    );
    assert_eq!(all["data"]["approval"]["routine"], true, "{all}");
    assert_eq!(
        all["data"]["approval"]["selection"]
            .as_array()
            .unwrap()
            .len(),
        3,
        "{all}"
    );
    let id = planned(&all);
    let applied = plan_fixture(&log, &home, dir, "plan-update-all-apply", &apply_of(&id), 0);
    let outcomes = applied["data"]["outcomes"].as_array().unwrap();
    assert!(
        outcomes.len() == 2 && outcomes.iter().all(|o| o["status"] == "committed"),
        "a committed outcome per client: {applied}"
    );
    let status = log.run(&home, &fill(t, "status", &[]));
    let status = status.ok().envelope().clone();
    let mut undo = support::standard(true);
    undo.push("--dry-run".to_owned());
    undo.extend(
        support::strings(&status["data"]["last_change"]["undo"]["argv"])
            .into_iter()
            .skip(1),
    );
    // What the undo's sheet names (omad-8c50i.65): History, read as the panel reads it
    // right after the change.
    log.step("History after Update all");
    let run = undo.last().cloned().unwrap_or_default();
    let history = plan_fixture(
        &log,
        &home,
        dir,
        "plan-history",
        &fill(t, "history", &[]),
        0,
    );
    let lines = history["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["run"] == run.as_str() && e["kind"] == "update")
        .count();
    assert_eq!(
        lines, 2,
        "both lines of the Update all run {run}: {history}"
    );
    log.note("plan-history holds both lines of the Update all run, one per client");
    let preview = plan_fixture(&log, &home, dir, "plan-undo", &undo, 0);
    let id = planned(&preview);
    assert_eq!(preview["commands"][0]["destructive"], true, "{preview}");
    let applied = plan_fixture(&log, &home, dir, "plan-undo-apply", &apply_of(&id), 0);
    assert_eq!(applied["data"]["applied"]["command"], "undo", "{applied}");
    let remove = preview_of(fill(t, "remove", &[("target", "retail"), ("addon", "Bar")]));
    let preview = plan_fixture(&log, &home, dir, "plan-remove", &remove, 0);
    let id = planned(&preview);
    assert_eq!(preview["commands"][0]["destructive"], true, "{preview}");
    plan_fixture(&log, &home, dir, "plan-remove-apply", &apply_of(&id), 0);

    log.step("scene B: a release that moves; a stale, an expired and a missing plan");
    let mut home = Home::new(&["wow"]);
    home.installed_behind(
        support::FOO,
        ("v1", &foo("v1").assets()),
        ("v2", &foo("v2").assets()),
        &["retail"],
    );
    log.run(&home, &fill(t, "check", &[])).ok();
    plan_fixture(
        &log,
        &home,
        dir,
        "plan-moved-list",
        &fill(t, "list", &[]),
        0,
    );
    let landed = home.next_scenario();
    gh_release_v(&landed, support::FOO, "v3", &foo("v3").assets());
    gh_latest(&landed, support::FOO, "v3");
    // The update's dry run answers from the memo for 15 minutes: refresh it.
    log.run(&home, &["outdated", "--refresh", "--json"]).ok();
    let moved = plan_fixture(&log, &home, dir, "plan-update-moved", &update_foo(), 0);
    assert_eq!(
        moved["data"]["approval"]["selection"][0]["to_version"], "v3",
        "{moved}"
    );
    let id = planned(&moved);
    let landed = home.next_scenario();
    gh_release_v(&landed, support::FOO, "v4", &foo("v4").assets());
    gh_latest(&landed, support::FOO, "v4");
    let stale = plan_fixture(&log, &home, dir, "plan-apply-stale", &apply_of(&id), 1);
    assert_eq!(stale["error"]["code"], "plan_stale", "{stale}");
    assert!(
        support::strings(&stale["error"]["details"]["changed"]).contains(&"selection".to_owned()),
        "{stale}"
    );
    let v4 = plan_fixture(&log, &home, dir, "plan-update-v4", &update_foo(), 0);
    assert_eq!(
        v4["data"]["approval"]["selection"][0]["to_version"], "v4",
        "{v4}"
    );
    let id = planned(&v4);
    // 25 hours after the preview: an hour past the plan's expiry.
    let expires: jiff::Timestamp = v4["data"]["plan_expires_at"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let later = expires + jiff::SignedDuration::from_hours(1);
    let ran = log
        .cmd(&home, &apply_of(&id))
        .env("OMADDONS_NOW", later.to_string())
        .run();
    let expired = write_fixture(dir, "plan-apply-expired", &ran.run, 1);
    log.json("plan-apply-expired", &expired);
    assert_eq!(
        (
            &expired["error"]["code"],
            &expired["error"]["details"]["reason"]
        ),
        (&"plan_stale".into(), &"expired".into()),
        "{expired}"
    );
    let missing = plan_fixture(
        &log,
        &home,
        dir,
        "plan-apply-not-found",
        &apply_of("01ZZZZZZZZZZZZZZZZZZZZZZZZ"),
        3,
    );
    assert_eq!(missing["error"]["code"], "plan_not_found", "{missing}");

    log.step("scene C: equal versions, another asset");
    let mut home = Home::new(&["wow"]);
    home.installed_behind(
        support::FOO,
        ("v1", &foo("v1").assets()),
        ("v2", &foo("v2").assets()),
        &["retail"],
    );
    log.run(&home, &fill(t, "check", &[])).ok();
    plan_fixture(
        &log,
        &home,
        dir,
        "plan-asset-list",
        &fill(t, "list", &[]),
        0,
    );
    let reuploaded = home.next_scenario();
    let retail = CustomRel::new("Foo-retail.zip", "v2", &[("Foo", &[])]);
    gh_release_v(&reuploaded, support::FOO, "v2", &retail.assets());
    gh_latest(&reuploaded, support::FOO, "v2");
    log.run(&home, &["outdated", "--refresh", "--json"]).ok();
    let asset = plan_fixture(&log, &home, dir, "plan-update-asset", &update_foo(), 0);
    let item = &asset["data"]["approval"]["selection"][0];
    assert_eq!(
        (&item["to_version"], &item["release_id"], &item["asset"]),
        (
            &"v2".into(),
            &"gh:o/foo@v2".into(),
            &"Foo-retail.zip".into()
        ),
        "{asset}"
    );
    planned(&asset);

    log.step("scene D: a dependency added");
    let mut home = Home::new(&["wow"]);
    let catalog = home.env.config().join("omaddons/catalog.d");
    fs::create_dir_all(&catalog).unwrap();
    fs::write(
        catalog.join("libs.toml"),
        "schema_version = \"1.0\"\n\n[[addon]]\nname = \"LibFoo\"\nref = \"gh:o/libfoo\"\nfolders = [\"LibFoo\"]\n",
    )
    .unwrap();
    let requiring = CustomRel::new("Foo.zip", "v2", &[("Foo", &["## Dependencies: LibFoo"])]);
    let behind = home.installed_behind(
        support::FOO,
        ("v1", &foo("v1").assets()),
        ("v2", &requiring.assets()),
        &["retail"],
    );
    let lib = CustomRel::new("LibFoo.zip", "1.0", &[("LibFoo", &[])]);
    gh_release_v(&behind, support::LIBFOO, "1.0", &lib.assets());
    gh_latest(&behind, support::LIBFOO, "1.0");
    log.run(&home, &fill(t, "check", &[])).ok();
    plan_fixture(
        &log,
        &home,
        dir,
        "plan-dependency-list",
        &fill(t, "list", &[]),
        0,
    );
    let dependency = plan_fixture(&log, &home, dir, "plan-update-dependency", &update_foo(), 0);
    let approval = &dependency["data"]["approval"];
    assert!(
        approval["routine"] == false
            && support::strings(&approval["reasons"]).contains(&"dependency_added".to_owned())
            && support::strings(&approval["scope"]["dependencies_added"]) == ["LibFoo"],
        "{dependency}"
    );
    planned(&dependency);
    // An install from Search or an addon page (1n2p.25): Bar is new here, and its TOC
    // requires LibFoo, which the preview adds.
    let bar = CustomRel::new("Bar.zip", "v1", &[("Bar", &["## Dependencies: LibFoo"])]);
    gh_release_v(&behind, support::BAR, "v1", &bar.assets());
    gh_latest(&behind, support::BAR, "v1");
    let install = plan_fixture(
        &log,
        &home,
        dir,
        "plan-install-dependency",
        &preview_of(fill(
            t,
            "install",
            &[("target", "retail"), ("ref", "gh:o/bar")],
        )),
        0,
    );
    let approval = &install["data"]["approval"];
    assert!(
        support::strings(&approval["reasons"]).contains(&"dependency_added".to_owned())
            && support::strings(&approval["scope"]["dependencies_added"]) == ["LibFoo"],
        "{install}"
    );
    planned(&install);

    log.step("scene E: local edits replaced");
    let mut home = Home::new(&["wow"]);
    home.installed_behind(
        support::FOO,
        ("v1", &foo("v1").assets()),
        ("v2", &foo("v2").assets()),
        &["retail"],
    );
    fs::write(
        home.addons("_retail_").join("Foo/core.lua"),
        "-- edited by hand\n",
    )
    .unwrap();
    log.run(&home, &fill(t, "check", &[])).ok();
    plan_fixture(
        &log,
        &home,
        dir,
        "plan-local-edits-list",
        &fill(t, "list", &[]),
        0,
    );
    let edits = plan_fixture(
        &log,
        &home,
        dir,
        "plan-update-local-edits",
        &update_foo(),
        0,
    );
    let scope = &edits["data"]["approval"]["scope"]["local_changes_replaced"];
    assert!(
        support::strings(&edits["data"]["approval"]["reasons"])
            .contains(&"local_changes_replaced".to_owned())
            && scope["count"].as_u64().unwrap_or(0) >= 1
            && support::strings(&scope["folders"]).contains(&"Foo".to_owned()),
        "{edits}"
    );
    planned(&edits);

    log.step("scene F: a folder the update removes");
    let mut home = Home::new(&["wow"]);
    let two = CustomRel::new("Foo.zip", "v1", &[("Foo", &[]), ("Foo_Options", &[])]);
    let one = CustomRel::new("Foo.zip", "v2", &[("Foo", &[])]);
    home.installed_behind(
        support::FOO,
        ("v1", &two.assets()),
        ("v2", &one.assets()),
        &["retail"],
    );
    log.run(&home, &fill(t, "check", &[])).ok();
    plan_fixture(
        &log,
        &home,
        dir,
        "plan-removal-list",
        &fill(t, "list", &[]),
        0,
    );
    let removal = plan_fixture(&log, &home, dir, "plan-update-removal", &update_foo(), 0);
    let approval = &removal["data"]["approval"];
    assert!(
        support::strings(&approval["reasons"]).contains(&"folders_removed".to_owned())
            && support::strings(&approval["scope"]["folders_removed"])
                .contains(&"Foo_Options".to_owned()),
        "{removal}"
    );
    planned(&removal);

    // Scene F (omad-3rre): an install on every client it works on, as Search's chooser
    // runs it. Each client's preview in turn, then each plan applied in turn: a client's
    // plan stays good after another client's apply.
    log.step("scene F: an install on two clients");
    let home = Home::new(&["wow", "wow_classic_era"]);
    // Qux needs LibFoo, which the catalog names: each client's install adds it (the
    // journeys' J3 sheet names it, .41).
    let catalog = home.env.config().join("omaddons/catalog.d");
    fs::create_dir_all(&catalog).unwrap();
    fs::write(
        catalog.join("libs.toml"),
        "schema_version = \"1.0\"\n\n[[addon]]\nname = \"LibFoo\"\nref = \"gh:o/libfoo\"\nfolders = [\"LibFoo\"]\n",
    )
    .unwrap();
    let qux = CustomRel::new("Qux.zip", "v1", &[("Qux", &["## Dependencies: LibFoo"])]);
    gh_release_v(&home.http, support::QUX, "v1", &qux.assets());
    gh_latest(&home.http, support::QUX, "v1");
    let lib = CustomRel::new("LibFoo.zip", "1.0", &[("LibFoo", &[])]);
    gh_release_v(&home.http, support::LIBFOO, "1.0", &lib.assets());
    gh_latest(&home.http, support::LIBFOO, "1.0");
    let previews: Vec<(String, String)> = ["retail", "era"]
        .iter()
        .map(|client| {
            let preview = plan_fixture(
                &log,
                &home,
                dir,
                &format!("plan-install-two-{client}"),
                &preview_of(fill(
                    t,
                    "install",
                    &[("target", client), ("ref", "gh:o/qux")],
                )),
                0,
            );
            ((*client).to_owned(), planned(&preview))
        })
        .collect();
    for (client, id) in &previews {
        let applied = plan_fixture(
            &log,
            &home,
            dir,
            &format!("plan-install-two-{client}-apply"),
            &apply_of(id),
            0,
        );
        assert_eq!(
            applied["data"]["outcomes"][0]["status"], "committed",
            "{client}'s plan, applied after the other's: {applied}"
        );
    }

    // Scene G (omad-8c50i.60): an install only one client can take, as Search runs it
    // under All with no chooser. Bar's catalog entry declares mainline alone and its
    // release is built for Retail alone, so it works on Retail and not on Classic Era:
    // + goes straight to Retail's preview, then its apply.
    log.step("scene G: an install on the one client it works on");
    let home = Home::new(&["wow", "wow_classic_era"]);
    let catalog = home.env.config().join("omaddons/catalog.d");
    fs::create_dir_all(&catalog).unwrap();
    fs::write(
        catalog.join("bar.toml"),
        "schema_version = \"1.0\"\n\n[[addon]]\nname = \"Bar\"\nref = \"gh:o/bar\"\nfamilies = [\"mainline\"]\nfolders = [\"Bar\"]\n",
    )
    .unwrap();
    let retail_only: &[(&str, u32)] = &[("mainline", 120_105)];
    let bar_toc = "## Interface: 120105\n## Title: Bar\n## Version: v1\n";
    gh_release_v(
        &home.http,
        support::BAR,
        "v1",
        &[(
            "Bar.zip",
            retail_only,
            vec![("Bar/Bar.toc", bar_toc), ("Bar/core.lua", "-- Bar v1")],
        )],
    );
    gh_latest(&home.http, support::BAR, "v1");
    wowi_filelist(&home.http, &[]);
    tukui_list(&home.http, &[]);
    github_search(&home.http, "bar", &[]);
    let found = log.run(&home, &fill(t, "search_all", &[("query", "bar")]));
    let found = write_fixture(dir, "search-one-client", &found.run, 0);
    log.json("search-one-client", &found);
    let bar = found["data"]["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "Bar");
    assert_eq!(
        bar.map(|r| (r["ref"].clone(), r["compat"].clone())),
        Some((
            "gh:o/bar".into(),
            serde_json::json!({"era": "no", "retail": "yes"})
        )),
        "Bar works on Retail alone: {found}"
    );
    // What the panel reads before the install, for journey J17 (omad-8c50i.50): the list,
    // Bar on neither client, and Bar's page's own read.
    gh_feed(&home.http, support::BAR, &[("v1", "<p>First.</p>")], None);
    let read = |name: &str, argv: Vec<String>| plan_fixture(&log, &home, dir, name, &argv, 0);
    // Bar's version on `client` in a `list -v` envelope, if it is there.
    let bar_on = |list: &Value, client: &str| {
        list["data"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["id"] == client)
            .flat_map(|t| t["addons"].as_array().unwrap().iter())
            .find(|a| a["name"] == "Bar")
            .map(|a| a["version"].clone())
    };
    let list = read("page-install-list", fill(t, "list", &[]));
    assert_eq!(
        (bar_on(&list, "retail"), bar_on(&list, "era")),
        (None, None),
        "Bar on neither client yet: {list}"
    );
    let info = read(
        "page-install-info",
        fill(t, "addon_info", &[("ref", "gh:o/bar")]),
    );
    assert_eq!(info["ok"], true, "{info}");
    let preview = plan_fixture(
        &log,
        &home,
        dir,
        "plan-install-one-retail",
        &preview_of(fill(
            t,
            "install",
            &[("target", "retail"), ("ref", "gh:o/bar")],
        )),
        0,
    );
    let applied = plan_fixture(
        &log,
        &home,
        dir,
        "plan-install-one-retail-apply",
        &apply_of(&planned(&preview)),
        0,
    );
    assert_eq!(
        applied["data"]["outcomes"][0]["status"], "committed",
        "Bar on Retail: {applied}"
    );
    // After the apply, what the panel reads again by itself with Bar's page open over
    // Search (omad-8c50i.50, journey J17): status, the list, the Lua errors, History and
    // the page's addon. Then the install undone, as the toast's Undo and Ctrl+Z make it
    // (the status names its run), and the list and History after the undo.
    let status = read("page-install-status-after", fill(t, "status", &[]));
    let last = &status["data"]["last_change"];
    assert_eq!(last["kind"], "install", "{status}");
    let run = last["run"].as_str().unwrap().to_owned();
    let list = read("page-install-list-after", fill(t, "list", &[]));
    assert_eq!(
        (bar_on(&list, "retail"), bar_on(&list, "era")),
        (Some("v1".into()), None),
        "Bar v1 on Retail alone: {list}"
    );
    read("page-install-errors-after", fill(t, "errors", &[]));
    let history = read("page-install-history-after", fill(t, "history", &[]));
    assert!(
        history["data"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["run"] == run.as_str()),
        "History holds the install: {history}"
    );
    let info = read(
        "page-install-info-after",
        fill(t, "addon_info", &[("ref", "gh:o/bar")]),
    );
    assert_eq!(info["ok"], true, "{info}");
    let undo = read(
        "page-install-undo-preview",
        preview_of(fill(t, "undo_run", &[("run", &run)])),
    );
    let undone = read("page-install-undo-apply", apply_of(&planned(&undo)));
    assert_eq!(
        undone["data"]["outcomes"][0]["status"], "committed",
        "{undone}"
    );
    let list = read("page-install-list-undone", fill(t, "list", &[]));
    assert_eq!(
        (bar_on(&list, "retail"), bar_on(&list, "era")),
        (None, None),
        "Bar on neither client after the undo: {list}"
    );
    read("page-install-history-undone", fill(t, "history", &[]));

    let mut written: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("plan-") && n.ends_with(".json"))
        .map(|n| n.trim_end_matches(".json").to_owned())
        .collect();
    written.sort();
    let mut listed: Vec<String> = PLAN_FIXTURES.iter().map(|n| (*n).to_owned()).collect();
    listed.sort();
    assert_eq!(
        written, listed,
        "plans_fixtures writes exactly PLAN_FIXTURES"
    );
}

/// The doctor's repairs as the widget runs them (G2), from the real binary, for the bun
/// cases and `tst_repairs.qml`: the credential repair previewed, run bound to its token
/// and undone through `undo`'s stored plan (scene A); the same repair gone stale (scene
/// B); and a set-aside row with its explanation (scene C). Every argv is the one the
/// widget builds. The failure modes are planted by the doctor's own fixtures.
/// `REPAIR_FIXTURES` lists exactly what is written.
#[cfg(test)]
fn repair_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use std::os::unix::fs::PermissionsExt;

    use common::doctor::{check_envelope, plant};
    use serde_json::json;
    use support::{REPAIR_FIXTURES, apply_of, planned, preview_of, standard};

    // ubs:ignore — failure-mode ids, not secrets
    const CREDENTIAL: &str = "fm-secrets-credential-file-mode";
    const SET_ASIDE: &str = "fm-concurrency_primitives-journal-too-new";

    let log = tlog!();
    let mode_of =
        |path: &std::path::Path| fs::metadata(path).unwrap().permissions().mode() & 0o7777;
    // A doctor run: its envelope checked against the doctor's contract, then written.
    let doctor_fixture = |home: &Home, name: &str, argv: &[String], code: i32| -> Value {
        let ran = log.run(home, argv);
        check_envelope(ran.stdout(), ran.stderr(), ran.run.code);
        let envelope = write_fixture(dir, name, &ran.run, code);
        log.json(name, &envelope);
        envelope
    };
    // The widget's bound run of a filled template: its token right after the flags.
    let bound_of = |argv: &[String], token: &str| -> Vec<String> {
        let mut argv = argv.to_vec();
        let at = standard(true).len();
        argv.splice(at..at, ["--if-match".to_owned(), token.to_owned()]);
        argv
    };
    let token_of = |preview: &Value| -> String {
        let token = preview["precondition"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        assert!(
            token.len() == 68
                && token.starts_with("pc1:")
                && token[4..]
                    .chars()
                    .all(|c| matches!(c, '0'..='9' | 'a'..='f')),
            "a preview token: {preview}"
        );
        token
    };
    let issue_in = |list: &Value, id: &str| -> Value {
        let found = list
            .as_array()
            .into_iter()
            .flatten()
            .find(|i| i["id"] == id)
            .cloned();
        assert!(found.is_some(), "no {id} in {list}");
        found.unwrap_or(Value::Null)
    };

    log.step("repair: plant");
    let home = Home::new(&["wow"]);
    log.env(&home);
    // The client discovered (and the discovery cache written), as a widget sees it.
    log.run(&home, &fill(t, "status_full", &[])).ok();
    let file = plant::credential_file_mode(&home);
    let config = home.env.config();
    log.tree("config", &config);
    log.note(format!("credential mode {:04o}", mode_of(&file)));
    assert_eq!(mode_of(&file), 0o644);
    let context = json!({
        "HOME": home.env.home(), "XDG_CONFIG_HOME": config, "XDG_STATE_HOME": home.env.state(),
        "XDG_CACHE_HOME": home.env.cache(), "XDG_DATA_HOME": home.env.data(),
    });
    fs::write(dir.join("repair-context.json"), context.to_string()).unwrap();

    log.step("repair: status");
    let status = plan_fixture(
        &log,
        &home,
        dir,
        "repair-status",
        &fill(t, "status", &[]),
        0,
    );
    let issue = issue_in(&status["data"]["issues"], CREDENTIAL);
    assert_eq!(issue["auto_fixable"], true, "{issue}");
    assert_eq!(
        issue["remediation"]["argv"],
        json!(["omaddons", "doctor", "fix", "--only", CREDENTIAL]),
        "{issue}"
    );
    assert_eq!(
        issue["explain"]["argv"],
        json!(["omaddons", "doctor", "explain", CREDENTIAL]),
        "{issue}"
    );

    log.step("repair: preview");
    let fix = fill(t, "doctor_fix", &[("fm", CREDENTIAL)]);
    let preview_argv = preview_of(fix.clone());
    let preview = doctor_fixture(&home, "repair-preview", &preview_argv, 1);
    assert_eq!(
        (&preview["dry_run"], &preview["state"], &preview["tx"]),
        (&json!(true), &json!("DONE_FINDINGS"), &Value::Null),
        "{preview}"
    );
    let actions = preview["actions_planned"].as_array().unwrap();
    assert_eq!(actions.len(), 1, "one planned action: {preview}");
    assert_eq!(
        (
            &actions[0]["op"],
            &actions[0]["mode"],
            &actions[0]["pre"]["mode"],
            &actions[0]["fm"]
        ),
        (
            &json!("chmod"),
            &json!("0600"),
            &json!("0644"),
            &json!(CREDENTIAL)
        ),
        "{preview}"
    );
    let token = token_of(&preview);
    log.assert_unchanged("config", &config);

    log.step("repair: bound run");
    let bound_argv = bound_of(&fix, &token);
    let run = doctor_fixture(&home, "repair-run", &bound_argv, 0);
    assert_eq!(run["state"], "DONE_OK", "{run}");
    assert!(run["tx"].is_string(), "{run}");
    assert_eq!(run["actions"][0]["ok"], true, "{run}");
    assert!(run["undo_argv"].is_array(), "{run}");
    log.note(format!("credential mode {:04o}", mode_of(&file)));
    assert_eq!(mode_of(&file), 0o600);
    // What ran, without the binary: bun builds the same from the same `fix`.
    let ran = json!({ "preview": preview_argv, "bound": bound_argv });
    fs::write(dir.join("repair-argv.json"), ran.to_string()).unwrap();

    log.step("repair: status after");
    let after = plan_fixture(
        &log,
        &home,
        dir,
        "repair-status-after",
        &fill(t, "status", &[]),
        0,
    );
    assert!(
        after["data"]["issues"]
            .as_array()
            .into_iter()
            .flatten()
            .all(|i| i["id"] != CREDENTIAL), // ubs:ignore — a failure-mode id, not a secret
        "repaired: {after}"
    );
    let change = &after["data"]["last_change"];
    assert_eq!(
        (&change["kind"], &after["data"]["last_change_state"]),
        (&json!("repair"), &json!("ok")),
        "{after}"
    );
    let undo = strings(&change["undo"]["argv"]);
    assert_eq!(&undo[..3], ["omaddons", "undo", "--run"], "{after}");

    log.step("repair: undo preview");
    let mut undo_preview = standard(true);
    undo_preview.push("--dry-run".to_owned());
    undo_preview.extend(undo.into_iter().skip(1));
    let undo_env = plan_fixture(&log, &home, dir, "repair-undo-preview", &undo_preview, 0);
    let reverts = &undo_env["data"]["repairs"][0];
    assert_eq!(
        (
            &undo_env["data"]["kind"],
            &reverts["op"],
            &reverts["octal_mode"]
        ),
        (&json!("repair"), &json!("chmod"), &json!("0644")),
        "{undo_env}"
    );
    assert!(undo_env["data"]["approval"].is_object(), "{undo_env}");
    let id = planned(&undo_env);

    log.step("repair: apply");
    let applied = plan_fixture(&log, &home, dir, "repair-undo-apply", &apply_of(&id), 0);
    assert_eq!(applied["data"]["applied"]["command"], "undo", "{applied}");
    log.note(format!("credential mode {:04o}", mode_of(&file)));
    assert_eq!(mode_of(&file), 0o644);
    log.assert_unchanged("config", &config);

    // Scene B: the same home, the file 0644 again; it changes between preview and Yes.
    log.step("stale: preview");
    let first = log.run(&home, &preview_of(fix.clone()));
    let first = check_envelope(first.stdout(), first.stderr(), first.run.code);
    assert_eq!(first["exit_code"], 1, "{first}");
    let token = token_of(&first);
    log.note(format!("stale: previewed with {token}"));

    log.step("stale: the file changes");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    log.note(format!(
        "credential mode {:04o} (a dotfiles sync)",
        mode_of(&file)
    ));

    log.step("stale: bound run");
    let stale = doctor_fixture(&home, "repair-stale", &bound_of(&fix, &token), 4);
    let error = &stale["error"];
    assert_eq!(
        (&error["code"], &error["retryable"]),
        (&json!("plan_stale"), &json!(false)),
        "{stale}"
    );
    assert!(
        strings(&error["details"]["changed"]).contains(&"observed".to_owned()),
        "{stale}"
    );
    assert!(
        strings(&error["fix_argv"]).contains(&"--dry-run".to_owned()),
        "the fix previews again: {stale}"
    );
    assert_eq!(mode_of(&file), 0o640, "nothing ran");

    // Scene C: retail's interrupted change from a newer omaddons, last, in the same home
    // (it refuses every later change on retail; nothing changes after it), so its paths
    // shorten against the same `repair-context`. The token file is made private by
    // hand first, so its status lists the set-aside alone.
    log.step("set-aside: plant");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    log.note(format!(
        "credential mode {:04o} (made private by hand)",
        mode_of(&file)
    ));
    let fixtures = crate::fixture::fixtures::all();
    let too_new = fixtures.iter().find(|f| f.id() == SET_ASIDE);
    assert!(too_new.is_some(), "the doctor's {SET_ASIDE} fixture");
    too_new.unwrap().corrupt(&home);
    let client = home.client("_retail_");
    log.tree("state", &home.state());
    log.tree("client", &client);

    log.step("set-aside: status");
    let status = plan_fixture(
        &log,
        &home,
        dir,
        "setaside-status",
        &fill(t, "status", &[]),
        0,
    );
    let retail = status["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "retail")
        .cloned()
        .unwrap_or(Value::Null);
    let issue = issue_in(&retail["issues"], SET_ASIDE);
    let forced = [
        "omaddons", "doctor", "fix", "--only", SET_ASIDE, "-t", "retail", "--force", "--yes",
    ];
    assert_eq!(
        (
            &issue["severity"],
            &issue["auto_fixable"],
            &issue["remediation"]["argv"]
        ),
        (&json!("P0"), &json!(false), &json!(forced)),
        "{issue}"
    );

    log.step("set-aside: explain");
    let mut explain = standard(false);
    explain.extend(strings(&issue["explain"]["argv"]).into_iter().skip(1));
    let explained = doctor_fixture(&home, "setaside-explain", &explain, 0);
    assert_eq!(explained["failure_mode"]["id"], SET_ASIDE, "{explained}");
    assert_eq!(
        explained["instances"][0]["remediation"]["command"],
        forced.join(" "),
        "{explained}"
    );
    assert!(
        !explained["instances"].to_string().contains("/WTF/"),
        "no evidence below WTF/: {explained}"
    );
    log.assert_unchanged("state", &home.state());
    log.assert_unchanged("client", &client);

    // The rows the widget's output-cap bound assumes (the_output_cap_bounds_every_template).
    log.step("row sizes");
    let largest = |list: &Value| -> u64 {
        list.as_array()
            .into_iter()
            .flatten()
            .map(|row| row.to_string().len() as u64)
            .max()
            .unwrap_or(0)
    };
    let sizes = json!({
        "action": largest(&preview["actions_planned"]),
        "finding": largest(&preview["findings"]),
        "instance": largest(&explained["instances"]),
    });
    log.json("row sizes", &sizes);
    assert!(
        sizes["action"].as_u64() <= Some(support::ACTION_ROW),
        "an action row past ACTION_ROW: {sizes}"
    );
    for key in ["finding", "instance"] {
        assert!(
            sizes[key].as_u64() <= Some(support::FINDING_ROW),
            "a {key} row past FINDING_ROW: {sizes}"
        );
    }

    let mut written: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| {
            (n.starts_with("repair-") || n.starts_with("setaside-")) && n.ends_with(".json")
        })
        .map(|n| n.trim_end_matches(".json").to_owned())
        .collect();
    written.sort();
    let mut listed: Vec<String> = REPAIR_FIXTURES.iter().map(|n| (*n).to_owned()).collect();
    listed.sort();
    assert_eq!(
        written, listed,
        "repair_fixtures writes exactly REPAIR_FIXTURES"
    );
}

/// Envelopes from the real binary for bun's reducer tests, written to
/// Installs `r` at `version` on retail from a local zip shipping `folders`.
#[cfg(test)]
fn install_zip(home: &Home, r: &str, version: &str, folders: &[&str]) {
    use common::addons::toc;
    use common::archives::zip_text;

    let dl = home.env.root().join("dl");
    fs::create_dir_all(&dl).unwrap();
    let zip = dl.join(format!("{}-{version}.zip", r.replace([':', '/'], "-")));
    let line = format!("## Version: {version}");
    let tocs: Vec<(String, String)> = folders
        .iter()
        .map(|f| (format!("{f}/{f}.toc"), toc("120105", &[&line])))
        .collect();
    let entries: Vec<(&str, &str)> = tocs.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    fs::write(&zip, zip_text(&entries)).unwrap();
    let zip = zip.display().to_string();
    home.run(&["install", r, "--file", &zip, "-t", "retail"])
        .expect(0);
}

/// Retail's `WTF/` (WeakAuras's and Foo's settings, `Config.wtf`) backed up through the
/// widget's `backup_target` with WeakAuras 5.19.2 and BugGrabber installed, then
/// WeakAuras updated to 5.20.0 and a session played (both settings files rewritten).
/// BugGrabber never loaded, so the backup records it and holds none of its settings; Foo
/// is a folder no addon omaddons manages owns (omad-8c50i.62). The home, its `WTF/` and
/// the backup's id.
#[cfg(test)]
fn restore_scene(t: &BTreeMap<String, Value>) -> (Home, std::path::PathBuf, String) {
    restore_scene_in(Home::new(&["wow"]), t)
}

/// [`restore_scene`] on `home`'s Retail.
#[cfg(test)]
fn restore_scene_in(home: Home, t: &BTreeMap<String, Value>) -> (Home, std::path::PathBuf, String) {
    use common::wtf::Wtf;

    let wtf = Wtf::at(home.client("_retail_"))
        .config_wtf("SET locale \"enUS\"\n")
        .saved_variables("WeakAuras", 400)
        .saved_variables("Foo", 200)
        .build();
    install_zip(
        &home,
        "gh:o/WeakAuras",
        "5.19.2",
        &["WeakAuras", "WeakAurasOptions"],
    );
    install_zip(&home, "gh:o/BugGrabber", "v12.1.3", &["!BugGrabber"]);
    let created = home
        .exec(&fill(t, "backup_target", &[("target", "retail")]))
        .expect(0);
    let id = created["data"]["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    install_zip(
        &home,
        "gh:o/WeakAuras",
        "5.20.0",
        &["WeakAuras", "WeakAurasOptions"],
    );
    let account = wtf.join("Account/FAKEACCT/SavedVariables");
    fs::write(
        account.join("WeakAuras.lua"),
        "WeakAurasDB = { played = 1 }\n",
    )
    .unwrap();
    fs::write(account.join("Foo.lua"), "FooDB = { played = true }\n").unwrap();
    (home, wtf, id)
}

/// The chooser's "<addon>'s settings" end to end on a fixture home: the `restore_addon`
/// template's dry run, then the run bound to its token. WeakAuras's settings come back;
/// Foo's file and `Config.wtf` stay exactly as they were.
#[test]
fn the_choosers_addon_restore_leaves_every_other_setting_alone() {
    let t = templates();
    let (home, wtf, id) = restore_scene(&t);
    let account = wtf.join("Account/FAKEACCT/SavedVariables");
    let played = b"WeakAurasDB = { played = 1 }\n".to_vec();
    let foo = fs::read(account.join("Foo.lua")).unwrap();
    let config = fs::read(wtf.join("Config.wtf")).unwrap();
    let slots = [
        ("target", "retail"),
        ("addon", "WeakAuras"),
        ("backup", id.as_str()),
    ];
    let mut preview = fill(&t, "restore_addon", &slots);
    let at = preview.iter().position(|a| a == "backup").unwrap();
    preview.insert(at, "--dry-run".to_owned());
    let dry = home.exec(&preview).expect(0);
    let token = dry["data"]["precondition"].as_str().unwrap().to_owned();
    assert_eq!(fs::read(account.join("WeakAuras.lua")).unwrap(), played);
    let mut real = fill(&t, "restore_addon", &slots);
    let at = real.iter().position(|a| a == "backup").unwrap();
    real.splice(at..at, ["--if-match".to_owned(), token]);
    let done = home.exec(&real).expect(0);
    assert_eq!(done["data"]["mode"], "addons", "{done}");
    let restored = fs::read(account.join("WeakAuras.lua")).unwrap();
    assert!(restored.starts_with(b"WeakAurasDB = { [\""), "{restored:?}");
    assert_eq!(fs::read(account.join("Foo.lua")).unwrap(), foo);
    assert_eq!(fs::read(wtf.join("Config.wtf")).unwrap(), config);
}

/// The Backups view's and the restore chooser's envelopes: retail's `WTF/` (WeakAuras's
/// and Foo's settings, `Config.wtf`) backed up with WeakAuras 5.19.2 installed, then
/// The views' states (`omad-widget-user-first-1n2p.19`): a check that could not reach
/// GitHub for Foo, after one that could (Bar answers both times), and a search whose
/// online sources were skipped (`--offline`, the shape a rate-limited or turned-off
/// source gives too).
#[cfg(test)]
fn states_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    let mut home = Home::new(&["wow"]);
    for (base, name) in [(support::FOO, "Foo"), (support::BAR, "Bar")] {
        let (old, new) = (Rel::new(name, "v1"), Rel::new(name, "v2"));
        home.installed_behind(
            base,
            ("v1", &old.assets()),
            ("v2", &new.assets()),
            &["retail"],
        );
    }
    home.exec(&fill(t, "check", &[])).expect(0);
    gh_latest_status(&home.http, support::FOO, 503);
    let mut check = fill(t, "check", &[]);
    check.push("--refresh".to_owned());
    let unreachable = write_fixture(dir, "check-unreachable", &home.exec(&check), 0);
    assert_eq!(unreachable["partial"], true, "{unreachable}");

    let mut search = fill(
        t,
        "search",
        &[("target", "retail"), ("query", "damage meter")],
    );
    search.insert(search.len() - 2, "--offline".to_owned());
    let skipped = write_fixture(dir, "search-skipped", &home.exec(&search), 0);
    assert!(
        !skipped["data"]["sources_skipped"]
            .as_array()
            .unwrap()
            .is_empty(),
        "{skipped}"
    );
}

/// The take-over flow (1n2p.32): folders put into Retail's AddOns by hand, as another
/// manager leaves them. Foo is exactly what its newest GitHub release installs (its TOC
/// names the repository), Bar is named by its TOC but has a file changed, and Loose has
/// nothing that identifies it. Then `status` (they are adoptable), the widget's take-over
/// preview (`adopt --apply --dry-run`, a stored plan), its `apply`, and `status` after.
#[cfg(test)]
fn adopt_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use support::{apply_of, planned, preview_of};

    let log = tlog!();
    let home = Home::new(&["wow"]);
    let addons = home.addons("_retail_");
    let foo = Rel::with_line("Foo", "v1", "## X-Website: https://github.com/o/foo");
    let bar = Rel::with_line("Bar", "v1", "## X-Website: https://github.com/o/bar");
    for (base, rel) in [(support::FOO, &foo), (support::BAR, &bar)] {
        gh_release(&home.http, base, "v1", &rel.assets());
        gh_latest(&home.http, base, "v1");
    }
    foo.place(&addons, None);
    bar.place(&addons, Some("-- Bar v1, edited by hand"));
    let loose = addons.join("Loose");
    fs::create_dir_all(&loose).unwrap();
    fs::write(
        loose.join("Loose.toc"),
        "## Interface: 120105\n## Title: Loose\n",
    )
    .unwrap();
    // Known only to CurseForge (omad-kbtn): the take-over leaves it, and says why.
    let curse = addons.join("Curse");
    fs::create_dir_all(&curse).unwrap();
    fs::write(
        curse.join("Curse.toc"),
        "## Interface: 120105\n## Title: Curse\n## X-Curse-Project-ID: 12345\n",
    )
    .unwrap();
    home.run(&["status"]).expect(0);
    let status = write_fixture(
        dir,
        "status-adoptable",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    let retail = &status["data"]["targets"][0];
    assert_eq!(
        (
            &retail["adoptable"],
            &retail["adoptable_addons"],
            &retail["addons"]["total"]
        ),
        (
            &serde_json::json!(2),
            &serde_json::json!(2),
            &serde_json::json!(0)
        ),
        "Foo and Bar name their repositories in their TOCs (omad-3oru), one folder each, \
         and nothing is managed yet: {status}"
    );
    // The take-over is what `status` recommends for them, never the plain look.
    let actions: Vec<&str> = status["commands"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["action"].as_str())
        .collect();
    assert!(
        actions.contains(&"adopt") && !actions.contains(&"list_unmanaged"),
        "{status}"
    );
    // The first run's card reads the list too.
    let list = write_fixture(dir, "list-adoptable", &home.exec(&fill(t, "list", &[])), 0);
    assert_eq!(
        list["data"]["targets"][0]["counts"]["unmanaged"],
        serde_json::json!(4),
        "{list}"
    );
    let preview = plan_fixture(
        &log,
        &home,
        dir,
        "adopt-preview",
        &preview_of(fill(t, "adopt_target", &[("target", "retail")])),
        0,
    );
    let selection: Vec<(&str, &str)> = preview["data"]["approval"]["selection"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["addon"].as_str().unwrap(), s["op"].as_str().unwrap()))
        .collect();
    assert_eq!(selection, [("Bar", "adopt"), ("Foo", "adopt")], "{preview}");
    // How sure it is of each, and what it leaves (omad-kbtn): the take-over sheet's words.
    let target = &preview["data"]["targets"][0];
    let identified: Vec<(&str, &str, &Value)> = target["identifications"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["addon"].as_str().unwrap(),
                i["tier"].as_str().unwrap(),
                &i["reason"],
            )
        })
        .collect();
    assert_eq!(
        identified,
        [
            ("Bar", "identified", &serde_json::json!("files_differ")),
            ("Foo", "exact", &Value::Null)
        ],
        "{preview}"
    );
    let left: Vec<(&str, &str)> = target["left_unmanaged"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| {
            (
                g["primary"].as_str().unwrap(),
                g["reason"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        left,
        [("Curse", "cf_only"), ("Loose", "unknown")],
        "{preview}"
    );
    let id = planned(&preview);
    plan_fixture(&log, &home, dir, "adopt-apply", &apply_of(&id), 0);
    let after = write_fixture(
        dir,
        "status-adopted",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    assert_eq!(
        after["data"]["targets"][0]["addons"]["total"],
        serde_json::json!(2),
        "Foo and Bar are managed, Loose is not: {after}"
    );
    assert!(loose.join("Loose.toc").is_file(), "Loose stays as it was");
}

/// Every client's take-over at once (omad-take-over-follow-ups-hh9z7.1): Retail with Foo
/// and Bar put there by hand, Classic Era with Foo, each naming its repository in its
/// TOC, and nothing managed on either. `status` folds the two take-overs into one bare
/// `adopt`, the widget's Take over all previews `adopt --apply` with no client (one
/// stored plan, both clients), its `apply` adopts on both, and `status` and `list` after.
#[cfg(test)]
fn adopt_clients_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use support::{apply_of, planned, preview_of};

    let log = tlog!();
    let home = Home::new(&["wow", "wow_classic_era"]);
    let foo = Rel::with_line("Foo", "v1", "## X-Website: https://github.com/o/foo");
    let bar = Rel::with_line("Bar", "v1", "## X-Website: https://github.com/o/bar");
    for (base, rel) in [(support::FOO, &foo), (support::BAR, &bar)] {
        gh_release(&home.http, base, "v1", &rel.assets());
        gh_latest(&home.http, base, "v1");
    }
    foo.place(&home.addons("_retail_"), None);
    bar.place(&home.addons("_retail_"), None);
    foo.place(&home.addons("_classic_era_"), None);
    home.run(&["status"]).expect(0);
    let status = write_fixture(
        dir,
        "status-adoptable-clients",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    let adoptable: Vec<(&str, &Value)> = status["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["id"].as_str().unwrap(), &c["adoptable_addons"]))
        .collect();
    assert_eq!(
        adoptable,
        [
            ("era", &serde_json::json!(1)),
            ("retail", &serde_json::json!(2))
        ],
        "{status}"
    );
    // One take-over of both, as `update` is one for several clients.
    let adopts: Vec<&Value> = status["commands"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["action"] == "adopt")
        .map(|c| &c["argv"])
        .collect();
    assert_eq!(
        adopts,
        [&serde_json::json!(["omaddons", "adopt"])],
        "{status}"
    );
    write_fixture(
        dir,
        "list-adoptable-clients",
        &home.exec(&fill(t, "list", &[])),
        0,
    );
    let preview = plan_fixture(
        &log,
        &home,
        dir,
        "adopt-all-preview",
        &preview_of(fill(t, "adopt_all", &[])),
        0,
    );
    let selection: Vec<(&str, &str, &str)> = preview["data"]["approval"]["selection"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["target_id"].as_str().unwrap(),
                s["addon"].as_str().unwrap(),
                s["op"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        selection,
        [
            ("era", "Foo", "adopt"),
            ("retail", "Bar", "adopt"),
            ("retail", "Foo", "adopt")
        ],
        "{preview}"
    );
    let id = planned(&preview);
    let applied = plan_fixture(&log, &home, dir, "adopt-all-apply", &apply_of(&id), 0);
    // `apply` carries the take-over's own outcome as its `result`.
    let committed = applied["data"]["result"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["tx"].is_string())
        .count();
    assert_eq!(committed, 2, "one transaction per client: {applied}");
    let after = write_fixture(
        dir,
        "status-adopted-clients",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    let totals: Vec<&Value> = after["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["addons"]["total"])
        .collect();
    assert_eq!(
        totals,
        [&serde_json::json!(1), &serde_json::json!(2)],
        "{after}"
    );
    write_fixture(
        dir,
        "list-adopted-clients",
        &home.exec(&fill(t, "list", &[])),
        0,
    );
}

/// Addons omaddons does not manage, beside one it does (omad-take-over-follow-ups-hh9z7.4).
/// Retail has Baz installed and, put there by hand, the catalog's DBM (two folders),
/// MyAddon (its TOC names its repository, its options depend on it) and Loose, which
/// nothing identifies; Classic Era manages nothing and has Foo. `list` and `status` as
/// the Addons and Issues views read them, then MyAddon left alone (the widget's
/// `ignore`), asked about again (`unignore`), and taken over alone (`adopt_folder`).
#[cfg(test)]
fn unmanaged_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::addons::{addon_folder, toc};
    use support::{apply_of, planned, preview_of};

    const MYADDON: &str = "https://github.com/o/myaddon";
    let log = tlog!();
    let home = Home::new(&["wow", "wow_classic_era"]);
    let baz = Rel::new("Baz", "v1");
    let mine = Rel::with_line(
        "MyAddon",
        "v1",
        "## X-Website: https://github.com/o/myaddon",
    );
    for (base, rel) in [(support::BAZ, &baz), (MYADDON, &mine)] {
        gh_release(&home.http, base, "v1", &rel.assets());
        gh_latest(&home.http, base, "v1");
    }
    home.run(&["install", "gh:o/baz", "-t", "retail"]).expect(0);
    let retail = home.addons("_retail_");
    mine.place(&retail, None);
    for (name, line) in [
        ("MyAddon_Options", "## Dependencies: MyAddon"),
        ("DBM-Core", "## Title: Deadly Boss Mods Core"),
        ("DBM-StatusBarTimers", "## Title: DBM Bars"),
        ("Loose", "## Title: Loose"),
    ] {
        addon_folder(
            &retail,
            name,
            &[(&format!("{name}.toc"), &toc("120105", &[line]))],
            &[],
        );
    }
    Rel::with_line("Foo", "v1", "## X-Website: https://github.com/o/foo")
        .place(&home.addons("_classic_era_"), None);
    home.run(&["status"]).expect(0);

    // What each client's `list` says of them, as `(name, folders, identified, ignored)`.
    type Listed = Vec<(String, Vec<String>, bool, bool)>;
    let listed = |list: &Value, id: &str| -> Listed {
        let target = list["data"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap();
        target["unmanaged_addons"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                let folders = a["folders"].as_array().unwrap();
                (
                    a["name"].as_str().unwrap().to_owned(),
                    folders
                        .iter()
                        .map(|f| f.as_str().unwrap().to_owned())
                        .collect(),
                    a["identified"].as_bool().unwrap(),
                    a["ignored"].as_bool().unwrap(),
                )
            })
            .collect()
    };
    let addon = |name: &str, folders: &[&str], identified: bool, ignored: bool| {
        (
            name.to_owned(),
            folders.iter().map(|f| (*f).to_owned()).collect(),
            identified,
            ignored,
        )
    };
    // The widget's two reads as fixtures `list-<scene>` and `status-<scene>`: Retail's
    // addons as listed, and how many `status` counts to take over on each client.
    let read = |scene: &str, ignored: bool, adoptable: [u64; 2]| {
        let list = write_fixture(
            dir,
            &format!("list-{scene}"),
            &home.exec(&fill(t, "list", &[])),
            0,
        );
        assert_eq!(
            listed(&list, "retail"),
            [
                addon("DBM", &["DBM-Core", "DBM-StatusBarTimers"], true, false),
                addon("Loose", &["Loose"], false, false),
                addon("MyAddon", &["MyAddon", "MyAddon_Options"], true, ignored),
            ],
            "{scene}: {list}"
        );
        assert_eq!(
            listed(&list, "era"),
            [addon("Foo", &["Foo"], true, false)],
            "{scene}: {list}"
        );
        let status = write_fixture(
            dir,
            &format!("status-{scene}"),
            &home.exec(&fill(t, "status", &[])),
            0,
        );
        let counts: Vec<u64> = status["data"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["adoptable_addons"].as_u64().unwrap())
            .collect();
        assert_eq!(counts, adoptable, "{scene}, era then retail: {status}");
    };
    read("unmanaged", false, [1, 2]);

    // Don't ask again on MyAddon, then Ask again: the widget's own runs.
    let mine_on_retail = [("target", "retail"), ("folder", "MyAddon")];
    let folders = |envelope: &Value, part: &str| -> Vec<String> {
        envelope["data"]["targets"][0][part]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["folder"].as_str().unwrap().to_owned())
            .collect()
    };
    let ignored = write_fixture(
        dir,
        "unmanaged-ignore",
        &home.exec(&fill(t, "ignore", &mine_on_retail)),
        0,
    );
    assert_eq!(
        folders(&ignored, "added"),
        ["MyAddon", "MyAddon_Options"],
        "{ignored}"
    );
    read("left-alone", true, [1, 1]);
    let asked = write_fixture(
        dir,
        "unmanaged-unignore",
        &home.exec(&fill(t, "unignore", &mine_on_retail)),
        0,
    );
    assert_eq!(
        folders(&asked, "removed"),
        ["MyAddon", "MyAddon_Options"],
        "{asked}"
    );

    // Take over on MyAddon: that addon alone, and nothing said of the ones it leaves.
    let preview = plan_fixture(
        &log,
        &home,
        dir,
        "adopt-one-preview",
        &preview_of(fill(t, "adopt_folder", &mine_on_retail)),
        0,
    );
    let selection: Vec<(&str, &str, &str)> = preview["data"]["approval"]["selection"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["target_id"].as_str().unwrap(),
                s["addon"].as_str().unwrap(),
                s["op"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(selection, [("retail", "MyAddon", "adopt")], "{preview}");
    assert!(
        preview["data"]["targets"][0]
            .get("left_unmanaged")
            .is_none(),
        "{preview}"
    );
    let id = planned(&preview);
    plan_fixture(&log, &home, dir, "adopt-one-apply", &apply_of(&id), 0);
    let list = write_fixture(
        dir,
        "list-adopted-one",
        &home.exec(&fill(t, "list", &[])),
        0,
    );
    list_row(&list, "retail", "MyAddon");
    assert_eq!(
        listed(&list, "retail"),
        [
            addon("DBM", &["DBM-Core", "DBM-StatusBarTimers"], true, false),
            addon("Loose", &["Loose"], false, false),
        ],
        "{list}"
    );
    write_fixture(
        dir,
        "status-adopted-one",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
}

/// A list someone shared (1n2p.37): Foo as retail has it, Bar pinned at its release, Qux
/// (which ships the LibFoo folder retail has from LibFoo's own repository) and Baz, new
/// on retail and on Classic Era, and a section for a client this home does not have.
#[cfg(test)]
const SHARED_LIST: &str = r#"# shared by a guildmate
schema_version = "1.0"

[family.mainline]
addons = [
  "gh:o/foo",
  "gh:o/baz",
  "gh:o/qux",
]

[[family.mainline.addon]]
ref = "gh:o/bar"
version = "v1"
pinned = true

[family.vanilla]
addons = ["gh:o/baz"]

[target."ptr"]
addons = ["gh:o/foo"]
"#;

/// Sharing an addon set (1n2p.37), in a home of its own: retail with Foo, Bar and LibFoo,
/// Classic Era with nothing. The copy's `export` of retail, of every client and of Classic
/// Era (nothing to copy); a pasted list's preview (`sync -`, the list on standard input)
/// on every client and on retail alone, and the apply of the first; a list everything
/// already matches; and one the CLI refuses (a family it does not know).
#[cfg(test)]
fn share_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use support::{apply_of, planned, preview_of};

    let log = tlog!();
    let home = Home::new(&["wow", "wow_classic_era"]);
    let libfoo = Rel::new("LibFoo", "v1");
    for (base, rel) in [
        (support::FOO, Rel::new("Foo", "v1")),
        (support::BAR, Rel::new("Bar", "v1")),
        (support::BAZ, Rel::new("Baz", "v1")),
        (support::LIBFOO, Rel::new("LibFoo", "v1")),
    ] {
        gh_release(&home.http, base, "v1", &rel.assets());
        gh_latest(&home.http, base, "v1");
    }
    // Qux ships the LibFoo folder too: another source for an addon retail has.
    gh_release(&home.http, support::QUX, "v1", &libfoo.assets());
    gh_latest(&home.http, support::QUX, "v1");
    home.run(&[
        "install",
        "gh:o/foo",
        "gh:o/bar",
        "gh:o/libfoo",
        "-t",
        "retail",
    ])
    .expect(0);
    write_fixture(dir, "share-status", &home.exec(&fill(t, "status", &[])), 0);
    write_fixture(dir, "share-list", &home.exec(&fill(t, "list", &[])), 0);
    let retail = write_fixture(
        dir,
        "share-export-retail",
        &home.exec(&fill(t, "export_target", &[("target", "retail")])),
        0,
    );
    assert_eq!(retail["data"]["entries"], 3, "{retail}");
    let content = retail["data"]["content"].as_str().unwrap_or_default();
    assert!(
        content.contains("gh:o/foo") && content.contains("schema_version"),
        "{retail}"
    );
    write_fixture(
        dir,
        "share-export-all",
        &home.exec(&fill(t, "export_all", &[])),
        0,
    );
    let era = write_fixture(
        dir,
        "share-export-era",
        &home.exec(&fill(t, "export_target", &[("target", "era")])),
        0,
    );
    assert_eq!(era["data"]["entries"], 0, "nothing to copy on era: {era}");

    // The pasted list's preview on every client, then on retail alone.
    let paste = |name: &str, argv: Vec<String>, text: &str, code: i32| -> Value {
        let run = home.exec_input(&argv, &[], text.as_bytes());
        let envelope = write_fixture(dir, name, &run, code);
        log.json(name, &envelope);
        envelope
    };
    let preview = paste(
        "share-sync-preview",
        preview_of(fill(t, "sync_all", &[])),
        SHARED_LIST,
        0,
    );
    let statuses = |env: &Value, id: &str| -> Vec<(String, String)> {
        let target = env["data"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["target"]["id"] == id)
            .cloned()
            .unwrap_or_default();
        target["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|i| {
                        let name = i["name"].as_str().or(i["request"].as_str());
                        (
                            name.unwrap_or_default().to_owned(),
                            i["status"].as_str().unwrap_or_default().to_owned(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut on_retail = statuses(&preview, "retail");
    on_retail.sort();
    log.json("retail statuses", &serde_json::json!(on_retail));
    for (name, status) in [
        ("Bar", "pinned"),
        ("Baz", "installed"),
        ("Foo", "unchanged"),
    ] {
        assert!(
            on_retail.contains(&(name.to_owned(), status.to_owned())),
            "{name} {status} on retail: {on_retail:?}"
        );
    }
    assert!(
        on_retail.iter().any(|(_, s)| s == "failed"),
        "Qux's LibFoo is another source's: {on_retail:?}"
    );
    assert_eq!(
        statuses(&preview, "era"),
        [("Baz".to_owned(), "installed".to_owned())],
        "{preview}"
    );
    assert!(
        preview["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "desired_unknown_target"),
        "the ptr section names no client here: {preview}"
    );
    let id = planned(&preview);
    paste(
        "share-sync-preview-retail",
        preview_of(fill(t, "sync_target", &[("target", "retail")])),
        SHARED_LIST,
        0,
    );
    plan_fixture(&log, &home, dir, "share-sync-apply", &apply_of(&id), 0);
    // After it, a list everything already matches: nothing to do, no plan.
    let nothing = paste(
        "share-sync-nothing",
        preview_of(fill(t, "sync_target", &[("target", "retail")])),
        "schema_version = \"1.0\"\n\n[family.mainline]\naddons = [\"gh:o/foo\"]\n",
        0,
    );
    assert!(nothing["data"]["plan_id"].is_null(), "{nothing}");
    let invalid = paste(
        "share-sync-invalid",
        preview_of(fill(t, "sync_all", &[])),
        "schema_version = \"1.0\"\n\n[family.mainlien]\naddons = [\"gh:o/foo\"]\n",
        2,
    );
    assert_eq!(
        invalid["error"]["code"], "desired_state_invalid",
        "{invalid}"
    );
}

/// The settings sheet (1n2p.31), in a home of its own: omaddons' settings read whole
/// (`config`), one changed through its template, read again, and a value the key refuses.
#[cfg(test)]
fn settings_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    // ubs:ignore — a canary to find leaks, not a credential
    const TOKEN: &str = "ghp_fixture0123456789";
    let log = tlog!();
    // The canary never reaches the step log or its transcript.
    log.secret(TOKEN);
    let home = Home::new(&["wow", "wow_classic_era"]);
    let setting = |env: &Value, key: &str| {
        env["data"]["settings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == key)
            .cloned()
            .unwrap_or(Value::Null)
    };

    log.step("omaddons' settings");
    let config = plan_fixture(&log, &home, dir, "config", &fill(t, "config", &[]), 0);
    log.assert_eq(
        "auto_backup's source before",
        &setting(&config, "auto_backup")["source"],
        &Value::from("default"),
    );
    let set = plan_fixture(
        &log,
        &home,
        dir,
        "config-set",
        &fill(t, "config_backups", &[("value", "daily-copy")]),
        0,
    );
    log.assert_eq(
        "config set's name and value",
        &(&set["data"]["name"], &set["data"]["value"]),
        &(&Value::from("auto_backup"), &Value::from("daily-copy")),
    );
    let after = plan_fixture(&log, &home, dir, "config-after", &fill(t, "config", &[]), 0);
    log.assert_eq(
        "auto_backup after",
        &(
            &setting(&after, "auto_backup")["value"],
            &setting(&after, "auto_backup")["source"],
        ),
        &(&Value::from("daily-copy"), &Value::from("file")),
    );
    // A value the key refuses is the CLI's to judge: a usage error, nothing written.
    let refused = plan_fixture(
        &log,
        &home,
        dir,
        "config-set-refused",
        &fill(t, "config_interval", &[("value", "99")]),
        2,
    );
    log.assert_eq(
        "a refused value's code",
        &refused["error"]["code"],
        &Value::from("usage"),
    );

    // The Clients section: a client renamed by its key, its built-in name back, and the
    // default client chosen.
    log.step("a client's name");
    let status = plan_fixture(
        &log,
        &home,
        dir,
        "status-settings",
        &fill(t, "status_full", &[]),
        0,
    );
    let retail = status["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "retail")
        .cloned()
        .unwrap();
    // Its key once registered, else its id: `targets.<id or key>` both name it.
    let key = retail["key"].as_str().unwrap_or("retail").to_owned();
    let renamed = plan_fixture(
        &log,
        &home,
        dir,
        "config-client-name",
        &fill(
            t,
            "config_client_name",
            &[("target", &key), ("name", "My main")],
        ),
        0,
    );
    log.assert_eq(
        "the name set",
        &renamed["data"]["value"],
        &Value::from("My main"),
    );
    let status = plan_fixture(
        &log,
        &home,
        dir,
        "status-renamed",
        &fill(t, "status", &[]),
        0,
    );
    let shown: Vec<&str> = status["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["display_name"].as_str().unwrap())
        .collect();
    log.assert_eq(
        "status shows the new name",
        &shown.contains(&"My main"),
        &true,
    );
    let builtin = plan_fixture(
        &log,
        &home,
        dir,
        "config-client-name-builtin",
        &fill(t, "config_client_name", &[("target", &key), ("name", "")]),
        0,
    );
    log.assert_eq(
        "the built-in name back",
        &builtin["data"]["value"],
        &Value::from(""),
    );
    let chosen = plan_fixture(
        &log,
        &home,
        dir,
        "targets-default",
        &fill(t, "targets_default", &[("target", "era")]),
        0,
    );
    log.assert_eq("the default chosen", &chosen["ok"], &Value::Bool(true));

    // The GitHub section (omad-r0to, omad-8c50i.54): Use the gh login with no gh on
    // PATH, with a gh logged out, and with one that prints no token; then the gh login's
    // token stored through a fake `gh`, the state `status` then reports, the token
    // forgotten, and the state after. The token itself is in none of them.
    log.step("GitHub through gh");
    let fake = |name: &str, script: &str| {
        let bin = home.env.root().join(name);
        fs::create_dir_all(&bin).unwrap();
        if !script.is_empty() {
            common::exec::write_executable(&bin.join("gh"), script);
        }
        bin.display().to_string()
    };
    let from_gh = |name: &str, path: &str, code: i32| {
        let ran = log
            .cmd(&home, &fill(t, "auth_from_gh", &[]))
            .env("PATH", path)
            .run();
        let envelope = write_fixture(dir, name, &ran.run, code);
        log.json(name, &envelope);
        envelope
    };
    let refusals = [
        (
            "auth-from-gh-missing",
            fake("no-gh", ""),
            1,
            "auth_required",
        ),
        (
            "auth-from-gh-logged-out",
            fake("gh-logged-out", "#!/bin/sh\nexit 1\n"),
            1,
            "auth_required",
        ),
        (
            "auth-from-gh-not-a-token",
            fake("gh-not-a-token", "#!/bin/sh\nprintf 'two words\\n'\n"),
            2,
            "usage",
        ),
    ];
    for (name, path, code, error) in &refusals {
        let refused = from_gh(name, path, *code);
        log.assert_eq(
            &format!("{name}: its code"),
            &refused["error"]["code"],
            &Value::from(*error),
        );
    }
    let path = fake(
        "fake-bin",
        &format!("#!/bin/sh\nprintf '%s\\n' '{TOKEN}'\n"),
    );
    let stored = from_gh("auth-from-gh", &path, 0);
    log.assert_eq(
        "the gh login's token stored",
        &(&stored["data"]["configured"], &stored["data"]["source"]),
        &(&Value::Bool(true), &Value::from("file")),
    );
    let status = plan_fixture(
        &log,
        &home,
        dir,
        "status-github-file",
        &fill(t, "status", &[]),
        0,
    );
    log.assert_eq(
        "status's token source once stored",
        &status["data"]["github"]["source"],
        &Value::from("file"),
    );
    let cleared = plan_fixture(
        &log,
        &home,
        dir,
        "auth-clear",
        &fill(t, "auth_clear", &[]),
        0,
    );
    log.assert_eq(
        "configured once cleared",
        &cleared["data"]["configured"],
        &Value::Bool(false),
    );
    let status = plan_fixture(
        &log,
        &home,
        dir,
        "status-github-none",
        &fill(t, "status", &[]),
        0,
    );
    log.assert_eq(
        "status's token source once cleared",
        &status["data"]["github"]["source"],
        &Value::from("none"),
    );
    for name in [
        "auth-from-gh-missing",
        "auth-from-gh-logged-out",
        "auth-from-gh-not-a-token",
        "auth-from-gh",
        "status-github-file",
        "auth-clear",
        "status-github-none",
    ] {
        let text = fs::read_to_string(dir.join(format!("{name}.json"))).unwrap();
        log.assert_eq(
            &format!("{name} holds the token"),
            &text.contains(TOKEN),
            &false,
        );
    }
}

/// A WowAce addon's page, read as the panel reads it (`addon_info`) before anything
/// installs it (omad-8c50i.53): WowAce describes no project, so `about` holds only what
/// the ref gives (its project page) and says why (`not_supported`), and no installed TOC
/// gives a description or an author.
#[cfg(test)]
fn addon_info_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    let home = Home::new(&["wow"]);
    common::wowace::serve_recorded(&home);
    let read = fill(t, "addon_info", &[("ref", "wowace:bug-grabber")]);
    let info = write_fixture(dir, "info-wowace", &home.exec(&read), 0);
    let d = &info["data"];
    assert_eq!(
        (
            &d["name"],
            &d["ref"],
            &d["about"]["summary"],
            &d["about"]["author"]
        ),
        (
            &serde_json::json!("BugGrabber"),
            &serde_json::json!("wowace:bug-grabber"),
            &Value::Null,
            &Value::Null
        ),
        "{info}"
    );
    assert_eq!(
        (&d["about_unavailable"]["reason"], &d["installed"]),
        (&serde_json::json!("not_supported"), &serde_json::json!([])),
        "{info}"
    );
}

/// An addon page's What's new with nothing newer (omad-8c50i.52): Foo installed at v2, its
/// newest release, on Retail, read as the page reads it (`addon_info`). `changelog` has no
/// entries and v2's tag page; `installed_changelog` holds v2's own notes, from the feed.
/// The same home's status and list (`current-status`, `current-list`) show Foo up to date.
#[cfg(test)]
fn current_notes_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    let home = Home::new(&["wow"]);
    gh_release(
        &home.http,
        support::FOO,
        "v2",
        &Rel::new("Foo", "v2").assets(),
    );
    gh_latest(&home.http, support::FOO, "v2");
    home.run(&["install", "gh:o/foo", "-t", "retail"]).expect(0);
    write_fixture(
        dir,
        "current-status",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    let list = write_fixture(dir, "current-list", &home.exec(&fill(t, "list", &[])), 0);
    let foo = &list["data"]["targets"][0]["addons"][0];
    assert_eq!(
        (&foo["name"], &foo["version"], &foo["latest"]["status"]),
        (
            &serde_json::json!("Foo"),
            &serde_json::json!("v2"),
            &serde_json::json!("current"),
        ),
        "{list}"
    );
    // Two paragraphs, so the page folds v2's note to its first line.
    gh_feed(
        &home.http,
        support::FOO,
        &[
            (
                "v2",
                "<p>Fixes the <b>pull</b> timer.</p><p>Bars load faster.</p>",
            ),
            ("v1", "<p>First.</p>"),
        ],
        None,
    );
    let read = fill(t, "addon_info", &[("ref", "gh:o/foo")]);
    let info = write_fixture(dir, "changelog-current", &home.exec(&read), 0);
    let d = &info["data"];
    assert_eq!(
        (
            &d["changelog"]["entries"],
            &d["installed_changelog"]["entries"][0]["version"],
            &d["installed_changelog"]["entries"][0]["text"],
            &d["changelog"]["more_url"],
            &d["installed_changelog"]["more_url"],
        ),
        (
            &serde_json::json!([]),
            &serde_json::json!("v2"),
            &serde_json::json!("Fixes the pull timer.\nBars load faster."),
            &serde_json::json!("https://github.com/o/foo/releases/tag/v2"),
            &serde_json::json!("https://github.com/o/foo/releases"),
        ),
        "{info}"
    );
}

/// An undo's sheet (omad-8c50i.65): History right after an install of Foo v1 on a fresh
/// home with one client, as the panel reads it, and the preview of that install's undo,
/// which removes Foo's folder.
#[cfg(test)]
fn undo_sheet_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    let log = tlog!();
    log.step("install Foo v1 on a fresh home with one client");
    let home = Home::new(&["wow"]);
    gh_release(
        &home.http,
        support::FOO,
        "v1",
        &Rel::new("Foo", "v1").assets(),
    );
    gh_latest(&home.http, support::FOO, "v1");
    log.run(&home, &["install", "gh:o/foo", "-t", "retail"])
        .ok();

    log.step("History right after the install");
    let history = plan_fixture(
        &log,
        &home,
        dir,
        "undo-install-history",
        &fill(t, "history", &[]),
        0,
    );
    let install = history["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "install")
        .unwrap_or_else(|| panic!("no install line: {history}"));
    let run = install["run"].as_str().unwrap().to_owned();
    log.note(format!(
        "undo-install-history: the install's line, run {run}"
    ));

    log.step("the install's undo, previewed");
    let undo = support::preview_of(fill(t, "undo_run", &[("run", &run)]));
    let preview = plan_fixture(&log, &home, dir, "undo-install-preview", &undo, 0);
    let reasons = preview["data"]["approval"]["reasons"].as_array().unwrap();
    assert!(
        reasons.iter().any(|r| r == "folders_removed"),
        "the approval names the folder it removes: {preview}"
    );
    assert_eq!(
        preview["data"]["folders"]["removed"],
        serde_json::json!(["Foo"]),
        "{preview}"
    );
    log.note("undo-install-preview: folders_removed, and data.folders.removed is [\"Foo\"]");

    // The undo of a redo undoes the install again: the install undone, that undo undone
    // (the redo), then History, which holds the chain, and the redo's undo.
    log.step("the install undone, and that undo undone (a redo)");
    log.run(&home, &fill(t, "undo_run", &[("run", &run)])).ok();
    let undo_run = newest_run(&log, &home, t, "undo");
    // omad-8c50i.83: the redo's own preview says it redoes the install.
    let original = serde_json::json!({"tx": install["tx"], "kind": "install"});
    let ran = log.run(
        &home,
        &support::preview_of(fill(t, "undo_run", &[("run", &undo_run)])),
    );
    let redo_preview = ran.run.expect(0);
    let reverted = &redo_preview["data"]["reverted"];
    assert_eq!(
        (&reverted["redo"], &reverted["original"]),
        (&serde_json::json!(true), &original),
        "the redo's preview redoes the install: {redo_preview}"
    );
    log.note(format!(
        "the redo's preview: reverted.redo {}, reverted.original.kind {}",
        reverted["redo"], reverted["original"]["kind"]
    ));
    log.run(&home, &fill(t, "undo_run", &[("run", &undo_run)]))
        .ok();
    log.step("status after the redo: undo now would undo the install again");
    let status = plan_fixture(
        &log,
        &home,
        dir,
        "status-after-redo",
        &fill(t, "status", &[]),
        0,
    );
    let last = &status["data"]["last_change"];
    assert_eq!(
        (&last["kind"], &last["redo"], &last["original"]),
        (
            &serde_json::json!("undo"),
            &serde_json::json!(false),
            &original
        ),
        "{status}"
    );
    log.note(format!(
        "status-after-redo: last_change.kind undo, redo {}, original.kind {}",
        last["redo"], last["original"]["kind"]
    ));
    log.step("History after the redo");
    let history = plan_fixture(
        &log,
        &home,
        dir,
        "redo-chain-history",
        &fill(t, "history", &[]),
        0,
    );
    let lines: Vec<&Value> = history["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .collect();
    let redo = lines
        .iter()
        .find(|e| e["kind"] == "undo" && e["run"] != undo_run.as_str())
        .unwrap_or_else(|| panic!("no redo line: {history}"));
    let undone = lines
        .iter()
        .find(|e| e["run"] == undo_run.as_str())
        .unwrap_or_else(|| panic!("no undo line: {history}"));
    assert_eq!(
        redo["reverts"], undone["tx"],
        "the redo reverts the undo: {history}"
    );
    assert_eq!(
        undone["reverts"], install["tx"],
        "the undo reverts the install: {history}"
    );
    let redo_run = redo["run"].as_str().unwrap().to_owned();
    log.note(format!(
        "redo-chain-history: install {run}, its undo {undo_run}, the redo {redo_run}"
    ));

    log.step("the redo's undo, previewed and applied");
    let undo = support::preview_of(fill(t, "undo_run", &[("run", &redo_run)]));
    let preview = plan_fixture(&log, &home, dir, "undo-redo-preview", &undo, 0);
    assert_eq!(preview["data"]["reverted"]["kind"], "undo", "{preview}");
    assert_eq!(
        preview["data"]["folders"]["removed"],
        serde_json::json!(["Foo"]),
        "it removes Foo again: {preview}"
    );
    // omad-8c50i.83: no redo, whatever its kind: it undoes the install.
    let reverted = &preview["data"]["reverted"];
    assert_eq!(
        (&reverted["redo"], &reverted["original"]),
        (&serde_json::json!(false), &original),
        "the redo's undo undoes the install: {preview}"
    );
    log.note(format!(
        "undo-redo-preview: reverted.redo {}, reverted.original.kind {}",
        reverted["redo"], reverted["original"]["kind"]
    ));
    // Applied through its stored plan, as the panel's Yes runs it.
    let id = support::planned(&preview);
    let applied = plan_fixture(
        &log,
        &home,
        dir,
        "undo-redo-applied",
        &support::apply_of(&id),
        0,
    );
    assert_eq!(applied["data"]["applied"]["command"], "undo", "{applied}");
    log.note(
        "undo-redo-preview: reverted.kind undo, Foo's folder removed; undo-redo-applied: its apply",
    );
}

/// An addon of four folders removed, then that undone (omad-8c50i.88, the owner's finding
/// with DBM): what the panel reads before, between and after, and each step's preview and
/// apply, for the journey whose two sheets look alike.
#[cfg(test)]
fn removal_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    const FOUR: [&str; 4] = ["DBM-Core", "DBM-GUI", "DBM-StatusBarTimers", "DBM-Test"];
    let log = tlog!();
    log.step("install DBM 12.1.26, four folders, on a fresh home with one client");
    let home = Home::new(&["wow"]);
    let catalog = home.env.config().join("omaddons/catalog.d");
    fs::create_dir_all(&catalog).unwrap();
    fs::write(
        catalog.join("bosses.toml"),
        "schema_version = \"1.0\"\n\n[[addon]]\nname = \"DBM\"\nref = \"gh:o/dbm\"\nfolders = [\"DBM-Core\"]\n",
    )
    .unwrap();
    let base = "https://github.com/o/dbm";
    let release = support::CustomRel::new("DBM.zip", "12.1.26", &FOUR.map(|f| (f, &[][..])));
    gh_release(&home.http, base, "12.1.26", &release.assets());
    gh_latest(&home.http, base, "12.1.26");
    log.run(&home, &["install", "gh:o/dbm", "-t", "retail"])
        .ok();
    let read = |name: &str, template: &str| {
        plan_fixture(&log, &home, dir, name, &fill(t, template, &[]), 0)
    };
    log.run(&home, &fill(t, "check", &[])).ok();
    read("removal-status", "status");
    let list = read("removal-list", "list");
    assert_eq!(
        list["data"]["targets"][0]["addons"][0]["name"], "DBM",
        "{list}"
    );

    log.step("the removal: its preview, then that plan applied");
    let remove = fill(t, "remove", &[("target", "retail"), ("addon", "DBM")]);
    let remove = support::preview_of(remove);
    let preview = plan_fixture(&log, &home, dir, "removal-preview", &remove, 0);
    assert_eq!(
        preview["data"]["approval"]["scope"]["folders_removed"],
        serde_json::json!(FOUR),
        "{preview}"
    );
    let apply = support::apply_of(&support::planned(&preview));
    plan_fixture(&log, &home, dir, "removal-apply", &apply, 0);
    read("removal-status-after", "status");
    read("removal-list-after", "list");
    read("removal-history", "history");

    log.step("its undo: its preview, then that plan applied");
    let run = newest_run(&log, &home, t, "remove");
    let undo = support::preview_of(fill(t, "undo_run", &[("run", &run)]));
    let preview = plan_fixture(&log, &home, dir, "removal-undo-preview", &undo, 0);
    assert_eq!(
        preview["data"]["folders"]["restored"],
        serde_json::json!(FOUR),
        "{preview}"
    );
    let apply = support::apply_of(&support::planned(&preview));
    plan_fixture(&log, &home, dir, "removal-undo-apply", &apply, 0);
    read("removal-undone-status", "status");
    read("removal-undone-list", "list");
    read("removal-undone-history", "history");
    for folder in FOUR {
        assert!(home.addons("_retail_").join(folder).is_dir(), "{folder}");
    }
    log.note("removal-*: DBM's four folders removed, then put back");
}

/// The run of the newest History line of `kind` on `home`.
#[cfg(test)]
fn newest_run(log: &TestLog, home: &Home, t: &BTreeMap<String, Value>, kind: &str) -> String {
    let ran = log.run(home, &fill(t, "history", &[]));
    let history = ran.run.expect(0);
    let line = history["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == kind)
        .unwrap_or_else(|| panic!("no {kind} line: {history}"));
    line["run"].as_str().unwrap().to_owned()
}

/// A catalog name with a build per client family (omad-8c50i.58), on a retail client and
/// a 3.3.5a one with the recorded WowAce answers: the catalog and the addon page say
/// which build each client gets (`builds`), and the modern build's install on the 3.3.5a
/// client is refused with that client's own build as its fix. Written for the Search
/// page and the addon page of omad-8c50i.59.
#[cfg(test)]
fn variant_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use serde_json::json;

    const MODERN: &str = "wowace:bug-grabber";
    const R152: &str = "wowace:bug-grabber#r152";
    let mut home = Home::new(&["wow"]);
    let wotlk = common::home::legacy(&mut home, "wow-335", (3, 3, 5, 12_340));
    common::wowace::serve_recorded(&home);
    let own = json!({ "retail": MODERN, &wotlk: R152 });

    let catalog = write_fixture(
        dir,
        "search-catalog-variants",
        &home.exec(&fill(t, "catalog", &[])),
        0,
    );
    let bug = catalog["data"]["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "BugGrabber")
        .unwrap_or_else(|| panic!("no BugGrabber: {catalog}"));
    assert_eq!(
        (&bug["ref"], &bug["builds"]),
        (&json!(MODERN), &own),
        "{catalog}"
    );

    for (name, asked, version) in [
        ("info-variants", MODERN, "v12.1.1"),
        ("info-variants-r152", R152, "r152"),
    ] {
        let read = fill(t, "addon_info", &[("ref", asked)]);
        let info = write_fixture(dir, name, &home.exec(&read), 0);
        let d = &info["data"];
        assert_eq!(
            (
                &d["ref"],
                &d["latest"]["version"],
                &d["builds"]["retail"]["ref"],
                &d["builds"][&wotlk]["ref"]
            ),
            (&json!(asked), &json!(version), &json!(MODERN), &json!(R152)),
            "{info}"
        );
        assert!(
            d["builds"]["retail"]["compat"].is_string()
                && d["builds"][&wotlk]["compat"].is_string(),
            "each client's own build is judged: {info}"
        );
    }

    let refused = write_fixture(
        dir,
        "install-variant-refused",
        &home.exec(&support::preview_of(fill(
            t,
            "install",
            &[("target", &wotlk), ("ref", MODERN)],
        ))),
        3,
    );
    let error = &refused["error"];
    let alternatives: Vec<&Value> = error["alternatives"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| &a["argv"])
        .collect();
    assert_eq!(
        (&error["code"], &error["fix_argv"]),
        (
            &json!("no_compatible_release"),
            &json!(["omaddons", "install", R152, "-t", wotlk])
        ),
        "{refused}"
    );
    assert_eq!(
        alternatives,
        [
            &json!(["omaddons", "info", MODERN, "-t", wotlk]),
            &json!(["omaddons", "install", MODERN, "-t", wotlk, "--any-flavor"])
        ],
        "{refused}"
    );

    // omad-8c50i.59: the scenes of each client's own build, for journey J3c. Not named
    // `plan-*`, which plans_fixtures keeps to its own list.
    let status = write_fixture(
        dir,
        "status-variants",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    let ids: Vec<&Value> = status["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["id"])
        .collect();
    assert_eq!(ids, [&json!("retail"), &json!(wotlk)], "{status}");
    let releases = write_fixture(
        dir,
        "info-releases-modern",
        &home.exec(&fill(t, "addon_releases", &[("ref", MODERN)])),
        0,
    );
    let listed = releases["data"]["releases"].as_array();
    assert!(
        releases["data"]["ref"] == MODERN
            && listed.is_some_and(
                |r| !r.is_empty() && r.iter().all(|r| r["compat"]["retail"].is_string())
            ),
        "the modern build's tags, each judged on retail: {releases}"
    );
    // Both previews, then both applies, as "Every client it works on" runs them.
    let plans: Vec<(&str, String)> = [("retail", MODERN), ("wotlk", R152)]
        .iter()
        .map(|(id, build)| {
            assert!(*id == "retail" || *id == wotlk, "{id}");
            let preview = write_fixture(
                dir,
                &format!("install-variants-{id}"),
                &home.exec(&support::preview_of(fill(
                    t,
                    "install",
                    &[("target", id), ("ref", build)],
                ))),
                0,
            );
            assert_eq!(
                (
                    &preview["data"]["dry_run"],
                    &preview["data"]["target"]["id"],
                    &preview["data"]["items"][0]["ref"]
                ),
                (&json!(true), &json!(id), &json!(build)),
                "{preview}"
            );
            (*id, support::planned(&preview))
        })
        .collect();
    for (id, plan) in &plans {
        let applied = write_fixture(
            dir,
            &format!("install-variants-{id}-apply"),
            &home.exec(&support::apply_of(plan)),
            0,
        );
        assert_eq!(
            applied["data"]["outcomes"][0]["status"], "committed",
            "{id}'s own build, applied after the other's preview: {applied}"
        );
    }
    let list = write_fixture(dir, "list-variants", &home.exec(&fill(t, "list", &[])), 0);
    for (id, build) in [("retail", MODERN), ("wotlk", R152)] {
        assert_eq!(
            list_row(&list, id, "BugGrabber")["ref"],
            json!(build),
            "{id} holds its own build: {list}"
        );
    }
}

/// omad-8c50i.71: an addon a client's rules refuse, and Install anyway. Baz's catalog.d
/// entry declares vanilla, so Search says it works on Classic Era, but its one release
/// is built for Retail alone. Its install on Classic Era is refused with the
/// `--any-flavor` install among its alternatives, and that install, run as the panel runs
/// an alternative, previews with the `any_flavor` warning and applies. Not named
/// `plan-*`, which plans_fixtures keeps to its own list.
#[cfg(test)]
fn wrong_flavor_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::http::gh_release_v;
    use serde_json::json;
    use support::{apply_of, planned, preview_of};

    let home = Home::new(&["wow", "wow_classic_era"]);
    let catalog = home.env.config().join("omaddons/catalog.d");
    fs::create_dir_all(&catalog).unwrap();
    fs::write(
        catalog.join("baz.toml"),
        "schema_version = \"1.0\"\n\n[[addon]]\nname = \"Baz\"\nref = \"gh:o/baz\"\nfamilies = [\"vanilla\"]\nfolders = [\"Baz\"]\n",
    )
    .unwrap();
    let retail_only: &[(&str, u32)] = &[("mainline", 120_001)];
    gh_release_v(
        &home.http,
        support::BAZ,
        "v1",
        &[(
            "Baz.zip",
            retail_only,
            vec![
                (
                    "Baz/Baz.toc",
                    "## Interface: 120001\n## Title: Baz\n## Version: v1\n",
                ),
                ("Baz/core.lua", "-- Baz v1"),
            ],
        )],
    );
    gh_latest(&home.http, support::BAZ, "v1");
    // The feed the refusal looks back through for an older release made for the client.
    gh_feed(&home.http, support::BAZ, &[("v1", "<p>First.</p>")], None);
    wowi_filelist(&home.http, &[]);
    tukui_list(&home.http, &[]);
    github_search(&home.http, "baz", &[]);

    // The scan's status (the cached one lists no client before a scan).
    let status = write_fixture(
        dir,
        "status-wrong-flavor",
        &home.exec(&fill(t, "status_full", &[])),
        0,
    );
    assert_eq!(
        clients_listed(&status).len(),
        2,
        "Retail and Classic Era: {status}"
    );
    let found = write_fixture(
        dir,
        "search-wrong-flavor",
        &home.exec(&fill(t, "search_all", &[("query", "baz")])),
        0,
    );
    let baz = found["data"]["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "Baz");
    assert_eq!(
        baz.map(|r| r["compat"]["era"].clone()),
        Some(json!("yes")),
        "the catalog says Baz works on Classic Era: {found}"
    );

    let refused = write_fixture(
        dir,
        "install-wrong-flavor",
        &home.exec(&preview_of(fill(
            t,
            "install",
            &[("target", "era"), ("ref", "gh:o/baz")],
        ))),
        3,
    );
    let error = &refused["error"];
    let alternatives: Vec<&Value> = error["alternatives"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| &a["argv"])
        .collect();
    let anyway = json!([
        "omaddons",
        "install",
        "gh:o/baz",
        "-t",
        "era",
        "--any-flavor"
    ]);
    assert_eq!(error["code"], json!("no_compatible_release"), "{refused}");
    assert!(
        error["details"]["tried"]
            .as_array()
            .unwrap()
            .iter()
            .all(|tried| tried["code"] != "internal"),
        "every attempt is the client's rules, none the scene's: {refused}"
    );
    assert_eq!(
        alternatives.last(),
        Some(&&anyway),
        "the --any-flavor install, last among the alternatives: {refused}"
    );

    // The alternative as the panel runs it: its argv after the standard flags, previewed.
    let mut argv = support::standard(true);
    argv.extend(
        anyway.as_array().unwrap()[1..]
            .iter()
            .map(|w| w.as_str().unwrap().to_owned()),
    );
    let preview = write_fixture(dir, "any-flavor-preview", &home.exec(&preview_of(argv)), 0);
    let codes: Vec<&Value> = preview["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| &w["code"])
        .collect();
    assert!(
        codes.contains(&&json!("any_flavor")),
        "the preview warns it is not made for Classic Era: {preview}"
    );
    let applied = write_fixture(
        dir,
        "any-flavor-apply",
        &home.exec(&apply_of(&planned(&preview))),
        0,
    );
    assert_eq!(
        applied["data"]["outcomes"][0]["status"], "committed",
        "Baz on Classic Era, anyway: {applied}"
    );
}

/// The player names of the clients a `status` or `targets add` envelope lists, with
/// whether each is missing, in the envelope's order.
#[cfg(test)]
fn clients_listed(envelope: &Value) -> Vec<(String, bool)> {
    envelope["data"]["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            (
                c["display_name"].as_str().unwrap_or_default().to_owned(),
                c["missing"] == true,
            )
        })
        .collect()
}

/// The widget's `targets add -- <path>`, as its path box builds it.
#[cfg(test)]
fn targets_add(t: &BTreeMap<String, Value>, path: &std::path::Path) -> Vec<String> {
    fill(t, "targets_add", &[("path", &path.display().to_string())])
}

/// The first run (1n2p.32): a home where discovery finds no client, `targets add` refused
/// for a folder that holds none, then accepted for a 3.3.5a private server discovery does
/// not reach, and `status` with its scan once it is added. Then the same add from
/// Settings on a home that has Retail already (omad-8c50i.55): `status` before it, the
/// add, and `status` listing the private server beside Retail.
#[cfg(test)]
fn first_run_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::trees::CustomRoot;

    let log = tlog!();
    log.step("a home where discovery finds no client");
    let home = Home::new(&[]);
    // A scan first, as the panel's opening makes: the discovery cache then exists.
    log.run(&home, &["status", "--json"]).ok();
    let status = plan_fixture(&log, &home, dir, "status-none", &fill(t, "status", &[]), 0);
    log.assert_eq(
        "status lists no client",
        &status["data"]["targets"],
        &serde_json::json!([]),
    );

    log.step("a folder that holds no client is refused");
    let empty = home.env.root().join("empty");
    fs::create_dir_all(&empty).unwrap();
    let refused = plan_fixture(
        &log,
        &home,
        dir,
        "targets-add-none",
        &targets_add(t, &empty),
        3,
    );
    log.assert_eq(
        "the refusal's code, and the path it names",
        &(
            &refused["error"]["code"],
            &refused["error"]["details"]["path"],
        ),
        &(
            &Value::from("target_not_found"),
            &Value::from(empty.display().to_string()),
        ),
    );

    log.step("a private server's folder is added");
    let server = CustomRoot::at(home.env.root().join("pserver")).build();
    let added = plan_fixture(&log, &home, dir, "targets-add", &targets_add(t, &server), 0);
    log.assert_eq(
        "targets add added it",
        &(&added["command"], &added["data"]["changed"]),
        &(&Value::from("targets add"), &Value::Bool(true)),
    );
    // The widget's cached read lists the client added since the last scan, live
    // (omad-jp9k): the discovery cache written before the add does not hold it.
    let status = plan_fixture(&log, &home, dir, "status-added", &fill(t, "status", &[]), 0);
    log.assert_eq(
        "the cached status lists it",
        &clients_listed(&status),
        &vec![("Wrath 3.3.5a private server".to_owned(), false)],
    );

    log.step("the same add from Settings, beside a client already here");
    let home = Home::new(&["wow"]);
    log.run(&home, &["status", "--json"]).ok();
    let before = plan_fixture(
        &log,
        &home,
        dir,
        "status-before-add",
        &fill(t, "status", &[]),
        0,
    );
    log.assert_eq(
        "status lists Retail alone",
        &clients_listed(&before),
        &vec![("Retail".to_owned(), false)],
    );
    let server = CustomRoot::at(home.env.root().join("pserver")).build();
    let added = plan_fixture(
        &log,
        &home,
        dir,
        "targets-add-beside",
        &targets_add(t, &server),
        0,
    );
    log.assert_eq(
        "targets add added the private server",
        &(clients_listed(&added), &added["data"]["changed"]),
        &(
            vec![("Wrath 3.3.5a private server".to_owned(), false)],
            &Value::Bool(true),
        ),
    );
    let after = plan_fixture(
        &log,
        &home,
        dir,
        "status-added-beside",
        &fill(t, "status", &[]),
        0,
    );
    let mut listed = clients_listed(&after);
    listed.sort();
    log.assert_eq(
        "status lists it beside Retail",
        &listed,
        &vec![
            ("Retail".to_owned(), false),
            ("Wrath 3.3.5a private server".to_owned(), false),
        ],
    );
}

/// The folder forms the widget's path box sends (omad-8c50i.55): `targets add -- <path>`
/// exactly as `Model.buildArgv` builds it, for each folder a player may name. A Battle.net
/// root adds every flavor in it and its flavor folder that flavor alone; a custom client
/// is added by its root, its `Interface` or its `Interface/AddOns`; a path with a space
/// (what `Model.clientPath` decodes `%20` to) is one argument after `--`. A folder that
/// does not exist and one that holds no client are both `target_not_found`, naming the
/// path; a client added again changes nothing.
#[test]
fn targets_add_takes_each_folder_form_the_widget_sends() {
    use common::trees::{BattlenetRoot, CustomRoot};

    let t = templates();
    let log = tlog!();
    // Each form on a home of its own, where discovery finds no client by itself, so what
    // the add reports is that folder's alone.
    let fresh = |label: &str| -> Home {
        log.step(label);
        let home = Home::new(&[]);
        let status = log.run(&home, &fill(&t, "status_full", &[]));
        status.ok();
        log.assert_eq(
            "discovery finds no client by itself",
            &status.data()["targets"],
            &serde_json::json!([]),
        );
        home
    };
    let added = |home: &Home, path: &std::path::Path| -> Vec<String> {
        let ran = log.run(home, &targets_add(&t, path));
        ran.ok();
        ran.assert_private();
        log.assert_eq(
            "the add changed something",
            &ran.data()["changed"],
            &Value::Bool(true),
        );
        let mut ids: Vec<String> = ran.data()["targets"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| c["id"].as_str().unwrap_or_default().to_owned())
            .collect();
        ids.sort();
        ids
    };
    let ids = |list: &[&str]| -> Vec<String> { list.iter().map(|id| (*id).to_owned()).collect() };

    let home = fresh("a Battle.net root holding _retail_ and _classic_era_");
    let root = BattlenetRoot::at(home.env.root().join("bnet/World of Warcraft"))
        .product("wow")
        .product("wow_classic_era")
        .build();
    log.assert_eq(
        "both flavors added",
        &added(&home, &root),
        &ids(&["era", "retail"]),
    );

    let home = fresh("a Battle.net root's _retail_ folder");
    let root = BattlenetRoot::at(home.env.root().join("bnet/World of Warcraft"))
        .product("wow")
        .product("wow_classic_era")
        .build();
    log.assert_eq(
        "that flavor alone",
        &added(&home, &root.join("_retail_")),
        &ids(&["retail"]),
    );

    let home = fresh("a custom client's root");
    let server = CustomRoot::at(home.env.root().join("pserver")).build();
    log.assert_eq(
        "the private server",
        &added(&home, &server),
        &ids(&["wotlk"]),
    );

    let home = fresh("a custom client's Interface folder");
    let server = CustomRoot::at(home.env.root().join("pserver")).build();
    log.assert_eq(
        "the private server",
        &added(&home, &server.join("Interface")),
        &ids(&["wotlk"]),
    );

    let home = fresh("a custom client's Interface/AddOns folder");
    let server = CustomRoot::at(home.env.root().join("pserver")).build();
    log.assert_eq(
        "the private server",
        &added(&home, &server.join("Interface/AddOns")),
        &ids(&["wotlk"]),
    );

    let home = fresh("a path with a space, as the box decodes %20");
    let server = CustomRoot::at(home.env.root().join("Games/World of Warcraft")).build();
    let argv = targets_add(&t, &server);
    log.assert_eq(
        "the path is one argument after --",
        &argv[argv.len() - 2..].to_vec(),
        &vec!["--".to_owned(), server.display().to_string()],
    );
    log.assert_eq(
        "the private server",
        &added(&home, &server),
        &ids(&["wotlk"]),
    );

    let home = fresh("a folder that does not exist");
    let absent = home.env.root().join("Games/nowhere");
    let ran = log.run(&home, &targets_add(&t, &absent));
    ran.fails(3, "target_not_found");
    ran.assert_private();
    log.assert_eq(
        "the refusal names the path",
        &ran.envelope()["error"]["details"]["path"],
        &Value::from(absent.display().to_string()),
    );

    let home = fresh("an empty folder");
    let empty = home.env.root().join("Games/empty");
    fs::create_dir_all(&empty).unwrap();
    let ran = log.run(&home, &targets_add(&t, &empty));
    ran.fails(3, "target_not_found");
    ran.assert_private();
    log.assert_eq(
        "the refusal names the path",
        &ran.envelope()["error"]["details"]["path"],
        &Value::from(empty.display().to_string()),
    );
    let after = log.run(&home, &fill(&t, "status_full", &[]));
    after.ok();
    log.assert_eq(
        "a refused add registers nothing",
        &after.data()["targets"],
        &serde_json::json!([]),
    );

    let home = fresh("a client added twice");
    let server = CustomRoot::at(home.env.root().join("pserver")).build();
    log.assert_eq("the first add", &added(&home, &server), &ids(&["wotlk"]));
    let again = log.run(&home, &targets_add(&t, &server));
    again.ok();
    again.assert_private();
    log.assert_eq(
        "the second add changes nothing",
        &again.data()["changed"],
        &Value::Bool(false),
    );
}

/// The client switcher's home (omad-widget-user-first-1n2p.20), laid out like the
/// development machine: Retail, Mists Classic, Classic Era, Anniversary and WoW: Forever
/// in one Battle.net root, and a 3.3.5a private-server client beside it. Foo is one
/// release behind on Retail and Classic Era, Mists Classic runs, and Anniversary was
/// uninstalled through Battle.net after it was registered, so `status` reports it
/// missing, with its plain `targets rm` remediation.
#[cfg(test)]
fn clients_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::trees::CustomRoot;

    let mut home = Home::new(&[
        "wow",
        "wow_classic",
        "wow_classic_era",
        "wow_anniversary",
        "wowf",
    ]);
    let pserver = home.env.root().join("pserver");
    home.with_custom(CustomRoot::at(pserver));
    let (old, new) = (Rel::new("Foo", "v1"), Rel::new("Foo", "v2"));
    home.installed_behind(
        support::FOO,
        ("v1", &old.assets()),
        ("v2", &new.assets()),
        &["retail", "era"],
    );
    home.exec(&fill(t, "check", &[])).expect(0);
    // Registered (a default is a registration), then the default back on Retail.
    home.run(&["targets", "default", "anniversary"]).expect(0);
    home.run(&["targets", "default", "retail"]).expect(0);
    home.uninstall("_anniversary_", "wow_anniversary");
    home.client_running("_classic_", "WoWClassic.exe");
    // A scan, so the cached clients `status --cached` reads know Anniversary is gone.
    home.run(&["status"]).expect(0);
    let status = write_fixture(
        dir,
        "status-clients",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    let clients: Vec<(&str, &str, bool, bool)> = status["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["id"].as_str().unwrap(),
                c["display_name"].as_str().unwrap(),
                c["missing"] == true,
                c["running"] == true,
            )
        })
        .collect();
    assert_eq!(clients.len(), 6, "{status}");
    for (id, missing, running) in [
        ("anniversary", true, false),
        ("classic", false, true),
        ("era", false, false),
        ("forever", false, false),
        ("retail", false, false),
        ("wotlk", false, false),
    ] {
        assert!(
            clients
                .iter()
                .any(|c| c.0 == id && c.2 == missing && c.3 == running),
            "{id}: {clients:?}"
        );
    }
    write_fixture(dir, "list-clients", &home.exec(&fill(t, "list", &[])), 0);

    // The settings sheet's Clients rows (omad-8c50i.54): the missing client forgotten
    // through its own problem's `targets rm` (Model.forgetAction), as the panel runs it,
    // its dry run then the run bound to it; a scan that finds nothing new; and one that
    // finds a client put in place since.
    use common::trees::BattlenetRoot;
    use support::{preview_of, standard};
    let log = tlog!();
    log.step("forget a missing client and scan");
    let ids = |env: &Value| -> Vec<String> {
        let mut ids: Vec<String> = env["data"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap().to_owned())
            .collect();
        ids.sort();
        ids
    };
    let missing = plan_fixture(
        &log,
        &home,
        dir,
        "status-clients-missing",
        &fill(t, "status", &[]),
        0,
    );
    let gone = missing["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["missing"] == true)
        .cloned()
        .unwrap();
    let forget: Vec<String> = gone["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["remediation"]["argv"].as_array())
        .map(|argv| {
            argv.iter()
                .map(|a| a.as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        })
        .find(|argv| argv.len() == 4 && argv[1] == "targets" && argv[2] == "rm")
        .unwrap_or_default();
    log.assert_eq(
        "the missing client's forget",
        &forget,
        &vec![
            "omaddons".to_owned(),
            "targets".to_owned(),
            "rm".to_owned(),
            gone["id"].as_str().unwrap().to_owned(),
        ],
    );
    // As Model.cliArgv builds them: the standard flags with progress, then the dry run's
    // flag, or the preview's token.
    let mut cli = standard(true);
    cli.extend(forget[1..].iter().cloned());
    let preview = plan_fixture(
        &log,
        &home,
        dir,
        "targets-rm-preview",
        &preview_of(cli.clone()),
        0,
    );
    let token = preview["data"]["precondition"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    log.assert_eq(
        "the preview is a dry run with a precondition",
        &(&preview["data"]["dry_run"], token.starts_with("pc1:")),
        &(&Value::Bool(true), true),
    );
    let at = standard(true).len();
    let mut bound = cli;
    bound.splice(at..at, ["--if-match".to_owned(), token]);
    let forgot = plan_fixture(&log, &home, dir, "targets-rm", &bound, 0);
    log.assert_eq(
        "targets rm forgot it",
        &(&forgot["data"]["id"], &forgot["data"]["dry_run"]),
        &(&gone["id"], &Value::Bool(false)),
    );
    let full = plan_fixture(
        &log,
        &home,
        dir,
        "status-clients-full",
        &fill(t, "status_full", &[]),
        0,
    );
    let known: Vec<String> = ids(&missing)
        .into_iter()
        .filter(|id| gone["id"] != id.as_str())
        .collect();
    log.assert_eq("a scan finds nothing new", &ids(&full), &known);
    // A PTR installed through Battle.net since: its `.build.info` row and its folder.
    BattlenetRoot::at(home.root.clone())
        .product("wow")
        .product("wow_classic")
        .product("wow_classic_era")
        .product("wowf")
        .product("wowt")
        .build();
    let found = plan_fixture(
        &log,
        &home,
        dir,
        "status-clients-found",
        &fill(t, "status_full", &[]),
        0,
    );
    let new: Vec<(String, bool)> = found["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| !known.iter().any(|id| c["id"] == id.as_str()))
        .map(|c| (c["id"].as_str().unwrap().to_owned(), c["missing"] == true))
        .collect();
    log.assert_eq(
        "a scan finds the PTR",
        &new.iter().map(|c| c.1).collect::<Vec<_>>(),
        &vec![false],
    );
    log.note(format!(
        "status-clients-found lists {new:?} beside {known:?}"
    ));
}

/// Retail, Mists Classic and Classic Era, Foo one release behind on Retail and Era, and
/// Era's `Interface/AddOns` a link whose destination is gone (omad-mvq1w): `status` and
/// `list` as the panel reads them still answer, with Retail and Classic as they are and
/// Era by its record alone. Then `errors` on the same home (omad-a6hhf): Retail's and
/// Classic's errors, and Era's entry saying nothing of it was read.
#[cfg(test)]
fn unreadable_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::buggrabber::{self, BugDb, BugEntry, NOW, TimeKind, write_files};
    let mut home = Home::new(&["wow", "wow_classic", "wow_classic_era"]);
    let (old, new) = (Rel::new("Foo", "v1"), Rel::new("Foo", "v2"));
    home.installed_behind(
        support::FOO,
        ("v1", &old.assets()),
        ("v2", &new.assets()),
        &["retail", "era"],
    );
    home.exec(&fill(t, "check", &[])).expect(0);
    let addons = home.addons("_classic_era_");
    fs::rename(&addons, addons.with_file_name("AddOns.kept")).unwrap();
    std::os::unix::fs::symlink(home.env.root().join("unmounted/AddOns"), &addons).unwrap();
    let status = write_fixture(
        dir,
        "status-unreadable",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    let list = write_fixture(dir, "list-unreadable", &home.exec(&fill(t, "list", &[])), 0);
    for envelope in [&status, &list] {
        assert_eq!(envelope["partial"], true, "{envelope}");
        let unreadable: Vec<&str> = envelope["data"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["addons_unreadable"] == true)
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        assert_eq!(unreadable, ["era"], "{envelope}");
    }
    // `errors` as the Errors view reads it (omad-a6hhf): each client has a BugGrabber
    // file with one error of Foo's. Retail's and Classic's are read; Era's is not, since
    // nothing of a client is read without its AddOns folder.
    for client in ["_retail_", "_classic_", "_classic_era_"] {
        let message = format!(
            "{} attempt to index a nil value",
            buggrabber::stack_era_c("Foo", "core.lua", 12)
        );
        let db = BugDb::new(buggrabber::Writer::Modern, 5).entry(BugEntry::new(
            &message,
            5,
            (TimeKind::Unix, NOW - 60),
        ));
        write_files(&home.client(client).join("WTF"), &[db.file()]);
    }
    // A file written this instant is not trusted as a settled state.
    std::thread::sleep(std::time::Duration::from_millis(60));
    let now = [("OMADDONS_NOW", "2026-10-15T18:30:00Z")];
    let errors = home.exec_with(&fill(t, "errors", &[]), &now);
    let errors = write_fixture(dir, "errors-unreadable", &errors, 0);
    assert_eq!(errors["partial"], true, "{errors}");
    let read: Vec<(&str, bool, u64)> = errors["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["target"]["id"].as_str().unwrap(),
                c["addons_unreadable"].as_bool().unwrap(),
                c["summary"]["entries"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        read,
        [
            ("classic", false, 1),
            ("era", true, 0),
            ("retail", false, 1)
        ],
        "{errors}"
    );
    // The same read with Classic's `WTF` a link that leads nowhere (omad-lt1c6): its
    // BugGrabber file was not looked for, which is not a client without BugGrabber.
    let wtf = home.client("_classic_").join("WTF");
    fs::rename(&wtf, wtf.with_file_name("WTF.kept")).unwrap();
    std::os::unix::fs::symlink(home.env.root().join("unmounted/WTF"), &wtf).unwrap();
    let errors = home.exec_with(&fill(t, "errors", &[]), &now);
    let errors = write_fixture(dir, "errors-unlisted", &errors, 0);
    let classic = errors["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["target"]["id"] == "classic")
        .unwrap();
    assert_eq!(
        (
            classic["capture"].as_str(),
            classic["files"]["skipped"]["unlistable"].as_u64()
        ),
        (Some("none"), Some(1)),
        "{errors}"
    );
}

/// `errors-restore` (omad-8c50i.74): `errors` of a fresh restore scene with a BugGrabber
/// database planted, one error each of WeakAuras (managed), Foo (a folder no addon owns,
/// whose settings the backup holds), Bar (one no backup holds) and the game's own code.
/// A fresh home, so the other restore fixtures never see the database's file.
#[cfg(test)]
fn errors_restore_fixture(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::buggrabber::{self, BugDb, BugEntry, NOW, TimeKind, write_files};

    let (home, wtf, _) = restore_scene(t);
    let error = |folder: &str, age: i64| {
        let at = buggrabber::stack_era_c(folder, &format!("{folder}.lua"), 12);
        BugEntry::new(
            &format!("{at} attempt to index a nil value"),
            5,
            (TimeKind::Unix, NOW - age),
        )
    };
    let db = BugDb::new(buggrabber::Writer::Modern, 5)
        .entry(error("WeakAuras", 40))
        .entry(error("Foo", 30))
        .entry(error("Bar", 20))
        .entry(error("Blizzard_CombatLog", 10));
    write_files(&wtf, &[db.file()]);
    // A file written this instant is not trusted as a settled state.
    std::thread::sleep(std::time::Duration::from_millis(60));
    let now = [("OMADDONS_NOW", "2026-10-15T18:30:00Z")];
    let errors = home.exec_with(&fill(t, "errors", &[]), &now);
    let errors = write_fixture(dir, "errors-restore", &errors, 0);
    let mut groups: Vec<(&str, bool, &str)> = errors["data"]["targets"][0]["addons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            (
                a["addon"].as_str().unwrap(),
                a["managed"].as_bool().unwrap(),
                a["kind"].as_str().unwrap(),
            )
        })
        .collect();
    groups.sort_unstable();
    assert_eq!(
        groups,
        [
            ("Bar", false, "addon"),
            ("Blizzard", false, "blizzard"),
            ("Foo", false, "addon"),
            ("WeakAuras", true, "addon"),
        ],
        "{errors}"
    );
}

/// WeakAuras updated to 5.20.0 and a session played. `backup list` (plain and `-v`), an
/// `--addon` and a whole dry run, a stale token, a running client, and an ambiguous
/// addon after WeakAurasOptions moved to another addon.
#[cfg(test)]
fn backups_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    let (mut home, _wtf, id) = restore_scene(t);
    // The status the panel shows this scene's Backups view over (journey J4b).
    write_fixture(
        dir,
        "restore-status",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    write_fixture(dir, "backups", &home.exec(&fill(t, "backups", &[])), 0);
    let detail = fill(t, "backups_detail", &[("target", "retail")]);
    write_fixture(dir, "backups-detail", &home.exec(&detail), 0);
    // The rows' Restore its settings (omad-8c50i.74): this scene's `list -v`, WeakAuras
    // backed up and saved, !BugGrabber neither, Foo's folder held by the backup.
    let list = write_fixture(dir, "list-restore", &home.exec(&fill(t, "list", &[])), 0);
    let retail = &list["data"]["targets"][0];
    let facts: Vec<(&str, &Value, &Value)> = retail["addons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            (
                a["name"].as_str().unwrap(),
                &a["settings_backed_up"],
                &a["settings_saved"],
            )
        })
        .collect();
    let (yes, no) = (Value::Bool(true), Value::Bool(false));
    assert_eq!(
        facts,
        [("!BugGrabber", &no, &no), ("WeakAuras", &yes, &yes)],
        "{list}"
    );
    assert_eq!(
        (&retail["restorable_backups"], &retail["backed_up_folders"]),
        (&Value::from(1), &Value::from(vec!["Foo", "WeakAuras"])),
        "{list}"
    );
    errors_restore_fixture(dir, t);
    let preview = |name: &str, slots: &[(&str, &str)]| {
        let mut argv = fill(t, name, slots);
        let at = argv.iter().position(|a| a == "backup").unwrap();
        argv.insert(at, "--dry-run".to_owned());
        argv
    };
    let addon = [
        ("target", "retail"),
        ("addon", "WeakAuras"),
        ("backup", id.as_str()),
    ];
    let whole = [("target", "retail"), ("backup", id.as_str())];
    // Foo's settings by its folder, which no addon owns (omad-8c50i.74's journey).
    let folder = [
        ("target", "retail"),
        ("addon", "folder:Foo"),
        ("backup", id.as_str()),
    ];
    let foo = write_fixture(
        dir,
        "restore-folder-preview",
        &home.exec(&preview("restore_addon", &folder)),
        0,
    );
    assert_eq!(foo["data"]["addons"][0]["addon"], "Foo", "{foo}");
    assert_eq!(
        foo["data"]["addons"][0]["folders"],
        Value::from(vec!["Foo"]),
        "{foo}"
    );
    let done = write_fixture(
        dir,
        "restore-addon-preview",
        &home.exec(&preview("restore_addon", &addon)),
        0,
    );
    assert!(done["data"]["precondition"].is_string(), "{done}");
    let done = write_fixture(
        dir,
        "restore-preview",
        &home.exec(&preview("restore", &whole)),
        0,
    );
    assert!(done["data"]["precondition"].is_string(), "{done}");
    // No restore runs while its client does, so neither the restore nor its undo has a
    // game to restart (omad-8c50i.57): the preview, its plan applied, the status the
    // panel reads after it (its last change is the restore), then that restore's undo
    // previewed and applied, as the result's Undo and Ctrl+Z make it (journey J4b). The
    // undo leaves `WTF/` as the preview found it, for the scenes below.
    assert_eq!(done["data"]["reload_required"], "none", "{done}");
    let applied = write_fixture(
        dir,
        "restore-apply",
        &home.exec(&support::apply_of(&support::planned(&done))),
        0,
    );
    assert_eq!(
        applied["data"]["outcomes"][0]["status"], "committed",
        "{applied}"
    );
    assert_eq!(
        applied["data"]["result"]["reload_required"], "none",
        "{applied}"
    );
    let status = write_fixture(
        dir,
        "restore-applied-status",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    let last = &status["data"]["last_change"];
    assert_eq!(last["kind"], "restore", "{status}");
    let run = last["run"].as_str().unwrap().to_owned();
    // History then, which the restore's undo reads before its sheet opens
    // (omad-8c50i.65): it holds the restore's line.
    let history = write_fixture(
        dir,
        "restore-history",
        &home.exec(&fill(t, "history", &[])),
        0,
    );
    assert!(
        history["data"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["run"] == run.as_str() && e["kind"] == "restore"),
        "{history}"
    );
    let undo = write_fixture(
        dir,
        "restore-undo-preview",
        &home.exec(&support::preview_of(fill(t, "undo_run", &[("run", &run)]))),
        0,
    );
    assert_eq!(undo["data"]["reload_required"], "none", "{undo}");
    let undone = write_fixture(
        dir,
        "restore-undo-apply",
        &home.exec(&support::apply_of(&support::planned(&undo))),
        0,
    );
    assert_eq!(
        undone["data"]["outcomes"][0]["status"], "committed",
        "{undone}"
    );
    assert_eq!(
        undone["data"]["result"]["reload_required"], "none",
        "{undone}"
    );
    // The newest checkpoint is never pruned: a newer backup first.
    home.exec(&fill(t, "backup_target", &[("target", "retail")]))
        .expect(0);
    let pruned = write_fixture(
        dir,
        "prune-preview",
        &home.exec(&preview("prune_backup", &whole)),
        0,
    );
    assert!(pruned["data"]["precondition"].is_string(), "{pruned}");
    let mut stale = fill(t, "restore", &whole);
    let at = stale.iter().position(|a| a == "backup").unwrap();
    stale.splice(
        at..at,
        ["--if-match".to_owned(), format!("pc1:{}", "0".repeat(64))],
    );
    let stale = write_fixture(dir, "restore-stale", &home.exec(&stale), 1);
    assert_eq!(stale["error"]["code"], "plan_stale", "{stale}");
    home.retail_running();
    let running = home.exec(&preview("restore_addon", &addon));
    let running = write_fixture(dir, "restore-running", &running, running.code);
    assert_eq!(running["error"]["code"], "game_running", "{running}");
    home.nothing_running();
    // WeakAurasOptions moved to another addon since the backup.
    install_zip(&home, "gh:o/WeakAuras", "5.21.0", &["WeakAuras"]);
    install_zip(&home, "gh:o/Opts", "1.0", &["WeakAurasOptions"]);
    let ambiguous = write_fixture(
        dir,
        "restore-ambiguous",
        &home.exec(&preview("restore_addon", &addon)),
        3,
    );
    assert_eq!(ambiguous["error"]["code"], "ref_ambiguous", "{ambiguous}");
    // Retail's backups folder a link to a drive that is not mounted (omad-ohnbz): the
    // list keeps its entry with the `io` error, and `status` says they cannot be read.
    let backups = home.client("_retail_").join("Interface/.omaddons/backups");
    let drive = home.env.root().join("drive");
    fs::create_dir_all(&drive).unwrap();
    fs::rename(&backups, drive.join("backups")).unwrap();
    std::os::unix::fs::symlink(drive.join("backups"), &backups).unwrap();
    fs::rename(&drive, home.env.root().join("unmounted")).unwrap();
    let listed = home.exec(&fill(t, "backups", &[]));
    let listed = write_fixture(dir, "backups-unreadable", &listed, 0);
    assert_eq!(listed["partial"], true, "{listed}");
    assert_eq!(
        listed["data"]["targets"][0]["error"]["code"], "io",
        "{listed}"
    );
    let status = home.exec(&fill(t, "status", &[]));
    let status = write_fixture(dir, "status-backups-unreadable", &status, 0);
    assert_eq!(
        status["data"]["targets"][0]["backups"]["unreadable"], true,
        "{status}"
    );
}

/// What a restore or an undo the panel asks for answers when it cannot be done
/// (omad-8c50i.63), on a scene of its own so the restore scenes above stay as they are.
/// Each fails `not_found` with the fix the CLI offers. `restore-addon-nothing` is
/// !BugGrabber's restore, which the backup recorded with no settings on either side
/// (fix `backup list -t retail -v`). `restore-gone` is a whole restore of a backup pruned
/// since the panel read it (`details.prefix`). `undo-a-backup` and `undo-a-setting` undo
/// a backup's transaction (fix `backup list`) and a setting's (fix `history`), as
/// `undo <tx>`.
#[cfg(test)]
fn restore_failure_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    let (home, _wtf, id) = restore_scene(t);
    let preview = |name: &str, slots: &[(&str, &str)]| support::preview_of(fill(t, name, slots));
    let fix_of = |env: &Value| env["error"]["fix_argv"].clone();
    let nothing = home.exec(&preview(
        "restore_addon",
        &[
            ("target", "retail"),
            ("addon", "!BugGrabber"),
            ("backup", id.as_str()),
        ],
    ));
    let nothing = write_fixture(dir, "restore-addon-nothing", &nothing, 3);
    assert_eq!(nothing["error"]["code"], "not_found", "{nothing}");
    assert_eq!(
        fix_of(&nothing),
        serde_json::json!(["omaddons", "backup", "list", "-t", "retail", "-v"]),
        "{nothing}"
    );
    // A backup's transaction, then a setting's: `undo <tx>` of each.
    let history = home.exec(&fill(t, "history", &[])).expect(0);
    let backup_tx = history["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "backup")
        .map(|e| e["tx"].as_str().unwrap().to_owned())
        .unwrap();
    let undo = |tx: &str| {
        let mut argv = support::standard(true);
        argv.extend(["undo".to_owned(), tx.to_owned()]);
        support::preview_of(argv)
    };
    let backup = write_fixture(dir, "undo-a-backup", &home.exec(&undo(&backup_tx)), 3);
    assert_eq!(backup["error"]["code"], "not_found", "{backup}");
    assert_eq!(
        fix_of(&backup),
        serde_json::json!(["omaddons", "backup", "list"]),
        "{backup}"
    );
    home.exec(&fill(t, "config_interval", &[("value", "6")]))
        .expect(0);
    let history = home.exec(&fill(t, "history", &[])).expect(0);
    let setting_tx = history["data"]["entries"][0]["tx"]
        .as_str()
        .unwrap()
        .to_owned();
    let setting = write_fixture(dir, "undo-a-setting", &home.exec(&undo(&setting_tx)), 3);
    assert_eq!(setting["error"]["code"], "not_found", "{setting}");
    assert_eq!(
        fix_of(&setting),
        serde_json::json!(["omaddons", "history"]),
        "{setting}"
    );
    // The newest checkpoint is never pruned: a newer backup first, then the prune of
    // the one the panel read, applied, and that backup's whole restore.
    home.exec(&fill(t, "backup_target", &[("target", "retail")]))
        .expect(0);
    let whole = [("target", "retail"), ("backup", id.as_str())];
    let prune = home.exec(&preview("prune_backup", &whole)).expect(0);
    home.exec(&support::apply_of(&support::planned(&prune)))
        .expect(0);
    let gone = write_fixture(
        dir,
        "restore-gone",
        &home.exec(&preview("restore", &whole)),
        3,
    );
    assert_eq!(gone["error"]["code"], "not_found", "{gone}");
    assert!(gone["error"]["details"]["prefix"].is_string(), "{gone}");
}

/// The restore chooser's scene (omad-8c50i.62) on one home of two clients: Retail as
/// [`restore_scene`] leaves it, and Classic Era, whose `WTF/` holds only `Config.wtf` (the
/// game's own settings and no addon's: the owner's finding 12), backed up too. Status,
/// both clients' backups and each one's `-v` read: Retail's backup holds WeakAuras's
/// settings and Foo's folder, records BugGrabber and holds none of its settings; Era's
/// holds no addon's. Then Era's whole restore previewed, WeakAuras's previewed and
/// applied, and, once BugGrabber has written settings in play, its restore from that
/// backup previewed: a clear.
#[cfg(test)]
fn chooser_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::wtf::Wtf;

    let (home, wtf, id) = restore_scene_in(Home::new(&["wow", "wow_classic_era"]), t);
    Wtf::at(home.client("_classic_era_"))
        .config_wtf("SET locale \"enUS\"\n")
        .build();
    let era = home
        .exec(&fill(t, "backup_target", &[("target", "era")]))
        .expect(0);
    let era_id = era["data"]["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    write_fixture(
        dir,
        "chooser-status",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    let backups = write_fixture(
        dir,
        "chooser-backups",
        &home.exec(&fill(t, "backups", &[])),
        0,
    );
    let ids: Vec<&str> = backups["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["target"]["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 2, "{backups}");
    let detail = |target: &str| fill(t, "backups_detail", &[("target", target)]);
    let retail = write_fixture(
        dir,
        "chooser-backups-detail",
        &home.exec(&detail("retail")),
        0,
    );
    let held = &retail["data"]["targets"][0]["backups"][0];
    assert_eq!(held["id"], id.as_str(), "{retail}");
    let names = |key: &str, field: &str| -> Vec<String> {
        held[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a[field].as_str().unwrap().to_owned())
            .collect()
    };
    // Recorded, never loaded: in `addons`, not in `settings` (finding 16).
    assert!(
        names("addons", "name").contains(&"!BugGrabber".to_owned()),
        "{retail}"
    );
    assert_eq!(names("settings", "addon"), ["Foo", "WeakAuras"], "{retail}");
    assert_eq!(
        names("settings", "folders_from"),
        ["folder", "backup"],
        "{retail}"
    );
    let game_only = write_fixture(
        dir,
        "backup-game-only-detail",
        &home.exec(&detail("era")),
        0,
    );
    let only = &game_only["data"]["targets"][0]["backups"][0];
    assert_eq!(
        (
            only["id"].as_str(),
            only["files"].as_u64(),
            &only["settings"]
        ),
        (Some(era_id.as_str()), Some(1), &serde_json::json!([])),
        "{game_only}"
    );
    let preview = |name: &str, slots: &[(&str, &str)]| {
        let mut argv = fill(t, name, slots);
        let at = argv.iter().position(|a| a == "backup").unwrap();
        argv.insert(at, "--dry-run".to_owned());
        argv
    };
    let whole = write_fixture(
        dir,
        "restore-game-only-preview",
        &home.exec(&preview(
            "restore",
            &[("target", "era"), ("backup", era_id.as_str())],
        )),
        0,
    );
    assert!(whole["data"]["precondition"].is_string(), "{whole}");
    let addon = write_fixture(
        dir,
        "chooser-addon-preview",
        &home.exec(&preview(
            "restore_addon",
            &[
                ("target", "retail"),
                ("addon", "WeakAuras"),
                ("backup", id.as_str()),
            ],
        )),
        0,
    );
    let applied = write_fixture(
        dir,
        "chooser-addon-apply",
        &home.exec(&support::apply_of(&support::planned(&addon))),
        0,
    );
    assert_eq!(
        applied["data"]["outcomes"][0]["status"], "committed",
        "{applied}"
    );
    // BugGrabber loaded once since: its settings are live, and the backup has none.
    fs::write(
        wtf.join("Account/FAKEACCT/SavedVariables/!BugGrabber.lua"),
        "BugGrabberDB = { session = 1 }\n",
    )
    .unwrap();
    let clear = write_fixture(
        dir,
        "restore-addon-clear-preview",
        &home.exec(&preview(
            "restore_addon",
            &[
                ("target", "retail"),
                ("addon", "!BugGrabber"),
                ("backup", id.as_str()),
            ],
        )),
        0,
    );
    let files = &clear["data"]["addons"][0]["files"];
    assert_eq!(
        (files["replaced"].as_u64(), files["restored"].as_u64()),
        (Some(0), Some(0)),
        "{clear}"
    );
    assert!(files["created_since"].as_u64().unwrap() > 0, "{clear}");
}

/// History's envelopes (1n2p.30): `history -v` of a home that changed nothing, then of
/// one with every kind of row History words: an update of two clients from the panel,
/// a removal an agent made with its reason and a person's undo of it, a backup, a
/// settings change, another removal by the agent and a person's whole restore. Then, as
/// the panel would make them and newest first (so each is the newest change on what it
/// puts back), the preview and the apply of the undo of the restore, of that removal and
/// of the update, and the preview of the update's undo on one client.
///
/// `history` is written with its lines' times moved so its newest change is at
/// [`HISTORY_NEWEST_AT`] ([`pin_history_times`]): the bun and QML tests read the scene's
/// day and ages half an hour after it, under `TZ=UTC` (`scripts/widget-test.sh`), so
/// "Today" and "30 min ago" hold whenever the gate runs (omad-jsa0).
#[cfg(test)]
fn history_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::addons::{addon_folder, toc};
    use common::buggrabber::{self, BugDb, BugEntry, NOW, TimeKind, write_files};
    use common::wtf::Wtf;

    let mut home = Home::new(&["wow", "wow_classic_era"]);
    write_fixture(
        dir,
        "history-empty",
        &home.exec(&fill(t, "history", &[])),
        0,
    );
    Wtf::at(home.client("_retail_"))
        .saved_variables("Foo", 200)
        .build();
    for (base, name) in [(support::FOO, "Foo"), (support::BAR, "Bar")] {
        let (old, new) = (Rel::new(name, "v1"), Rel::new(name, "v2"));
        home.installed_behind(
            base,
            ("v1", &old.assets()),
            ("v2", &new.assets()),
            &["retail", "era"],
        );
    }
    // Before the update (omad-8c50i.64): the addon list saved (`export --write`, no
    // client), and one Lua error on retail marked as seen (`errors dismiss`).
    home.run(&["export", "--write", "--actor", "human"])
        .expect(0);
    let bug_toc = toc("120105", &["## SavedVariables: BugGrabberDB"]);
    addon_folder(
        &home.addons("_retail_"),
        "!BugGrabber",
        &[("!BugGrabber.toc", &bug_toc)],
        &[],
    );
    let error = BugEntry::new(
        &format!(
            "{} attempt to index a nil value",
            buggrabber::stack_era_c("Foo", "core.lua", 12)
        ),
        10,
        (TimeKind::Unix, NOW - 60),
    );
    let db = BugDb::new(buggrabber::Writer::Modern, 10).entry(error);
    write_files(&home.client("_retail_").join("WTF"), &[db.file()]);
    let dismissed = home
        .exec(&fill(t, "dismiss_errors", &[("target", "retail")]))
        .expect(0);
    assert!(
        dismissed["data"]["targets"][0]["errors"]
            .as_u64()
            .is_some_and(|n| n > 0),
        "{dismissed}"
    );
    home.exec(&fill(t, "update_all", &[])).expect(0);
    let agent = [
        "remove",
        "Bar",
        "-t",
        "retail",
        "--actor",
        "agent",
        "--reason",
        "Bar conflicts with ElvUI",
    ];
    home.run(&agent).expect(0);
    home.run(&["undo", "--actor", "human"]).expect(0);
    let backed = home
        .exec(&fill(t, "backup_target", &[("target", "retail")]))
        .expect(0);
    let backup = backed["data"]["targets"][0]["backup"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    home.run(&[
        "config",
        "set",
        "check_interval_hours",
        "6",
        "--actor",
        "human",
    ])
    .expect(0);
    let again = [
        "remove",
        "Foo",
        "-t",
        "era",
        "--actor",
        "agent",
        "--reason",
        "Foo breaks the bags on Classic Era",
    ];
    home.run(&again).expect(0);
    home.run(&[
        "backup", "restore", &backup, "-t", "retail", "--actor", "human",
    ])
    .expect(0);
    let read = home.exec(&fill(t, "history", &[]));
    let history = write_fixture(dir, "history", &read, 0);
    pin_history_times(dir, "history", &read.stdout, HISTORY_NEWEST_AT);
    let entries = history["data"]["entries"].as_array().unwrap();
    let kinds: BTreeSet<&str> = entries
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    for kind in [
        "install", "update", "remove", "undo", "backup", "config", "restore", "export", "dismiss",
    ] {
        assert!(kinds.contains(kind), "{kind}: {history}");
    }
    // Backups' read of the same home, so the backup run's backup is one it lists.
    let backups = write_fixture(
        dir,
        "history-backups",
        &home.exec(&fill(t, "backups", &[])),
        0,
    );
    let made = entries
        .iter()
        .find(|e| e["kind"] == "backup" && e["backup"]["kind"] == "manual")
        .and_then(|e| e["backup"]["id"].as_str())
        .unwrap();
    assert!(backups.to_string().contains(made), "{made}: {backups}");
    let detail = fill(t, "backups_detail", &[("target", "retail")]);
    let detail = write_fixture(dir, "history-backups-detail", &home.exec(&detail), 0);
    assert!(detail.to_string().contains(made), "{made}: {detail}");
    let run_of = |kind: &str| -> String {
        let line = entries.iter().find(|e| e["kind"] == kind).unwrap();
        line["run"].as_str().unwrap().to_owned()
    };
    // The update's run: one transaction on each client.
    let update = run_of("update");
    let on_both = entries
        .iter()
        .filter(|e| e["run"] == update.as_str())
        .count();
    assert_eq!(on_both, 2, "{history}");
    // Each undo the panel makes: its preview (a stored plan), then that plan applied.
    let preview = |name: &str, template: &str, slots: &[(&str, &str)]| -> String {
        let preview = write_fixture(
            dir,
            name,
            &home.exec(&support::preview_of(fill(t, template, slots))),
            0,
        );
        assert!(preview["data"]["precondition"].is_string(), "{preview}");
        assert!(!preview["partial"].as_bool().unwrap(), "{name}: {preview}");
        support::planned(&preview)
    };
    for (kind, name) in [("restore", "restore"), ("remove", "remove")] {
        let run = run_of(kind);
        let plan = preview(
            &format!("history-undo-{name}-preview"),
            "undo_run",
            &[("run", &run)],
        );
        let applied = write_fixture(
            dir,
            &format!("history-undo-{name}-apply"),
            &home.exec(&support::apply_of(&plan)),
            0,
        );
        assert_eq!(
            applied["data"]["outcomes"][0]["status"], "committed",
            "{applied}"
        );
        // Nothing here runs while a client does, the undo of the restore least of all
        // (omad-8c50i.57): no game to reload or restart.
        assert_eq!(
            applied["data"]["result"]["reload_required"], "none",
            "{name}: {applied}"
        );
    }
    // The redo of the undo of Bar's removal, the one undo `history` lists (omad-8c50i.66:
    // its page's button), once the restore's undo has put WTF/ back (a redo under a later
    // restore conflicts) and before the update's undo changes Bar's folder.
    let bar_undo = run_of("undo");
    preview(
        "history-redo-remove-preview",
        "undo_run",
        &[("run", &bar_undo)],
    );
    preview(
        "history-undo-target-preview",
        "undo_run_target",
        &[("run", &update), ("target", "era")],
    );
    let plan = preview("history-undo-preview", "undo_run", &[("run", &update)]);
    // Each client's own folders (omad-8c50i.82): Bar and Foo go back on both, where
    // data.folders names the first client's alone.
    let undo_preview: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("history-undo-preview.json")).unwrap())
            .unwrap();
    let own: Vec<(&str, &Value)> = undo_preview["data"]["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["target"]["id"].as_str().unwrap(),
                &t["folders"]["restored"],
            )
        })
        .collect();
    let both = serde_json::json!(["Bar", "Foo"]);
    assert_eq!(own, [("era", &both), ("retail", &both)], "{undo_preview}");
    let applied = write_fixture(
        dir,
        "history-undo-apply",
        &home.exec(&support::apply_of(&plan)),
        0,
    );
    let committed: Vec<&Value> = applied["data"]["outcomes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| &o["status"])
        .collect();
    assert_eq!(committed, ["committed", "committed"], "{applied}");

    // After the undo (omad-8c50i.66, journey J4's steps 6 to 9): History lists it, and its
    // own undo, the redo of the update, previews.
    let log = tlog!();
    log.step("History after the undo of the update");
    let read = home.exec(&fill(t, "history", &[]));
    let after = write_fixture(dir, "history-after-undo", &read, 0);
    pin_history_times(dir, "history-after-undo", &read.stdout, HISTORY_NEWEST_AT);
    let lines = after["data"]["entries"].as_array().unwrap();
    let undo_run = lines[0]["run"].as_str().unwrap().to_owned();
    let mut reverts = BTreeSet::new();
    for line in lines.iter().filter(|e| e["run"] == undo_run.as_str()) {
        log.assert_eq(
            "each line of the newest run is an undo",
            &line["kind"],
            &Value::from("undo"),
        );
        reverts.insert(line["reverts"].as_str().unwrap_or_default().to_owned());
    }
    let update_lines: BTreeSet<String> = entries
        .iter()
        .filter(|e| e["run"] == update.as_str())
        .map(|e| e["tx"].as_str().unwrap().to_owned())
        .collect();
    log.assert_eq(
        "the undo reverts both of the update's lines",
        &reverts,
        &update_lines,
    );
    log.note("history-after-undo: its newest run undoes the update on both clients");
    log.step("the redo of the update, previewed");
    let redo = write_fixture(
        dir,
        "history-redo-preview",
        &home.exec(&support::preview_of(fill(
            t,
            "undo_run",
            &[("run", &undo_run)],
        ))),
        0,
    );
    log.assert_eq(
        "it reverts an undo",
        &redo["data"]["reverted"]["kind"],
        &Value::from("undo"),
    );
    support::planned(&redo);
    log.note("history-redo-preview: the redo's plan is stored, offered as one apply");
}

/// RG-36: a release that was left, as the panel meets it (journey J6, the Updates view's
/// Skip this release and Offer again). Foo v1 on retail with v2 out: the automatic
/// update's preview applied, History and the update's undo (previewed, applied), the
/// reads after it (v2 skipped: no update to take), Offer again (previewed, applied) and
/// the reads after it (an update row again), then Skip this release from there; and a
/// WowAce re-tag, whose row names its revision.
#[cfg(test)]
fn skip_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use support::{apply_of, planned, preview_of};

    let log = tlog!();
    log.step("Foo v1 on retail, v2 out; the automatic update takes it");
    let mut home = Home::new(&["wow"]);
    log.env(&home);
    let (old, new) = (Rel::new("Foo", "v1"), Rel::new("Foo", "v2"));
    home.installed_behind(
        support::FOO,
        ("v1", &old.assets()),
        ("v2", &new.assets()),
        &["retail"],
    );
    // The reads of one state: `status` (with its scan, so `--cached` would read the same),
    // `list -v` and the background check. Returns the list.
    let reads = |name: &str| -> Value {
        write_fixture(
            dir,
            &format!("{name}-status"),
            &home.exec(&fill(t, "status_full", &[])),
            0,
        );
        write_fixture(
            dir,
            &format!("{name}-check"),
            &home.exec(&fill(t, "check", &[])),
            0,
        );
        write_fixture(
            dir,
            &format!("{name}-list"),
            &home.exec(&fill(t, "list", &[])),
            0,
        )
    };
    let foo = |list: &Value| list["data"]["targets"][0]["addons"][0]["latest"].clone();
    home.exec(&fill(t, "check", &[])).expect(0);
    let update = home.exec(&preview_of(fill(t, "update_all", &[]))).expect(0);
    home.exec(&apply_of(&planned(&update))).expect(0);
    let list = reads("skip-updated");
    log.assert_eq(
        "v2 installed",
        &foo(&list)["status"],
        &serde_json::json!("current"),
    );

    log.step("History, and the update's undo");
    let read = home.exec(&fill(t, "history", &[]));
    let history = write_fixture(dir, "skip-history", &read, 0);
    pin_history_times(dir, "skip-history", &read.stdout, HISTORY_NEWEST_AT);
    let run = history["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "update")
        .and_then(|e| e["run"].as_str())
        .unwrap()
        .to_owned();
    let undo = write_fixture(
        dir,
        "skip-undo-preview",
        &home.exec(&preview_of(fill(t, "undo_run", &[("run", &run)]))),
        0,
    );
    let applied = write_fixture(
        dir,
        "skip-undo-apply",
        &home.exec(&apply_of(&planned(&undo))),
        0,
    );
    assert_eq!(
        applied["data"]["outcomes"][0]["status"], "committed",
        "{applied}"
    );

    log.step("after the undo: v2 is skipped, and no update is waiting");
    let list = reads("skip-undone");
    log.assert_eq(
        "skipped",
        &(&foo(&list)["status"], &foo(&list)["release_id"]),
        &(
            &serde_json::json!("skipped_release"),
            &serde_json::json!("gh:o/foo@v2"),
        ),
    );
    let status: Value =
        serde_json::from_slice(&fs::read(dir.join("skip-undone-status.json")).unwrap()).unwrap();
    let updates = &status["data"]["targets"][0]["updates"];
    log.assert_eq(
        "available, skipped",
        &(&updates["available"], &updates["skipped"]),
        &(&serde_json::json!(0), &serde_json::json!(1)),
    );

    let release = [
        ("target", "retail"),
        ("addon", "Foo"),
        ("release_id", "gh:o/foo@v2"),
    ];
    log.step("Offer again: previewed, applied");
    let offer = write_fixture(
        dir,
        "skip-unskip-preview",
        &home.exec(&preview_of(fill(t, "unskip_release", &release))),
        0,
    );
    write_fixture(
        dir,
        "skip-unskip-apply",
        &home.exec(&apply_of(&planned(&offer))),
        0,
    );
    let list = reads("skip-offered");
    log.assert_eq(
        "an update again",
        &foo(&list)["status"],
        &serde_json::json!("update_available"),
    );

    log.step("Skip this release: previewed, applied");
    let skip = write_fixture(
        dir,
        "skip-skip-preview",
        &home.exec(&preview_of(fill(t, "skip_release", &release))),
        0,
    );
    write_fixture(
        dir,
        "skip-skip-apply",
        &home.exec(&apply_of(&planned(&skip))),
        0,
    );
    let list = write_fixture(
        dir,
        "skip-skipped-list",
        &home.exec(&fill(t, "list", &[])),
        0,
    );
    log.assert_eq(
        "skipped by hand",
        &list["data"]["targets"][0]["addons"][0]["skipped_releases"][0]["origin"],
        &serde_json::json!("manual"),
    );

    log.step("History after it: the skip, and the offer-again before it (omad-xyip6.3)");
    let read = home.exec(&fill(t, "history", &[]));
    let history = write_fixture(dir, "skip-skipped-history", &read, 0);
    pin_history_times(dir, "skip-skipped-history", &read.stdout, HISTORY_NEWEST_AT);
    let marks: Vec<(&str, &str)> = history["data"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "skip")
        .map(|e| {
            let item = &e["items"][0];
            let change = item["change"].as_str().unwrap();
            let notes = if change == "skip_marked" {
                &item["skips_marked"]
            } else {
                &item["skips_cleared"]
            };
            (change, notes[0]["version"].as_str().unwrap())
        })
        .collect();
    assert_eq!(
        marks,
        [("skip_marked", "v2"), ("skip_cleared", "v2")],
        "{history}"
    );

    log.step("a WowAce re-tag: its row names revision 1402");
    let mut ace = Home::new(&["wow"]);
    log.env(&ace);
    common::wowace::serve_recorded(&ace);
    common::wowace::tag_at(&ace.http, 1390);
    ace.run(&["install", "wowace:bug-grabber", "-t", "retail"])
        .expect(0);
    let retag = ace.scenario("revision-1402");
    common::wowace::serve_recorded(&ace);
    common::wowace::tag_at(&retag, 1402);
    common::binding::age_release_memo(&ace, jiff::SignedDuration::from_hours(24));
    ace.exec(&fill(t, "check", &[])).expect(0);
    let list = write_fixture(dir, "skip-rev-list", &ace.exec(&fill(t, "list", &[])), 0);
    let addon = &list["data"]["targets"][0]["addons"][0];
    log.assert_eq(
        "the re-tag's release and revision",
        &(&addon["latest"]["release_id"], &addon["latest"]["revision"]),
        &(
            &serde_json::json!("wowace:bug-grabber@v12.1.1"),
            &serde_json::json!(1402),
        ),
    );
    let name = addon["name"].as_str().unwrap().to_owned();
    write_fixture(
        dir,
        "skip-rev-skip-preview",
        &ace.exec(&preview_of(fill(
            t,
            "skip_release_rev",
            &[
                ("target", "retail"),
                ("addon", &name),
                ("release_id", "wowace:bug-grabber@v12.1.1"),
                ("revision", "1402"),
            ],
        ))),
        0,
    );
}

/// Where the `history` fixture's newest change sits: midday UTC, far from any midnight
/// its tests' clock (half an hour later, in UTC) could cross.
#[cfg(test)]
const HISTORY_NEWEST_AT: &str = "2026-10-15T12:00:00Z";

/// RG-63's automatic update (design 7.7): Foo, Bar and LittleWigs at v1 on retail, each
/// v2 out, LittleWigs' newly needing BigWigs (in the catalog, never installed). Every v2
/// first seen by one check: `update --auto`'s preview takes nothing
/// (`auto-preview-nothing`). Then Bar's and LittleWigs' v2 have stood the wait and Foo's
/// has not: the reads (`auto-status`, `auto-list`) and the preview (`auto-preview`: Bar
/// updated, Foo `too_new`, LittleWigs `dependency_held`, BigWigs being first seen as the
/// planner fetches it) and its apply (`auto-apply`). Last, Foo's and Bar's v3 just out
/// (RG-82): the automatic update takes Foo's settled v2 meanwhile, and Bar, at v2, waits
/// (`auto-older-list`, `auto-older-preview`).
#[cfg(test)]
fn auto_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::epoch::Epoch;
    use support::{apply_of, planned, preview_of};

    let log = tlog!();
    log.step("Foo, Bar and LittleWigs v1 on retail; each v2 out");
    let home = Home::new(&["wow"]);
    log.env(&home);
    let catalog = home.env.config().join("omaddons/catalog.d");
    fs::create_dir_all(&catalog).unwrap();
    fs::write(
        catalog.join("50-auto.toml"),
        "schema_version = \"1.0\"\n\n[[addon]]\nname = \"BigWigs\"\nref = \"gh:o/bigwigs\"\nfolders = [\"BigWigs\"]\n",
    )
    .unwrap();
    let base = |name: &str| format!("https://github.com/o/{}", name.to_lowercase());
    gh_release(
        &home.http,
        &base("BigWigs"),
        "v1",
        &Rel::new("BigWigs", "v1").assets(),
    );
    for name in ["Foo", "Bar", "LittleWigs"] {
        gh_release(
            &home.http,
            &base(name),
            "v1",
            &Rel::new(name, "v1").assets(),
        );
        let r = format!("gh:o/{}", name.to_lowercase());
        log.run(&home, &["install", r.as_str(), "-t", "retail", "--json"])
            .ok();
    }
    for name in ["Foo", "Bar", "LittleWigs"] {
        let v2 = if name == "LittleWigs" {
            Rel::with_line(name, "v2", "## Dependencies: BigWigs")
        } else {
            Rel::new(name, "v2")
        };
        gh_release(&home.http, &base(name), "v2", &v2.assets());
    }
    log.run(&home, &["outdated", "--refresh", "--json"]).ok();

    log.step("every v2 first seen just now: the automatic preview takes nothing");
    let nothing = write_fixture(
        dir,
        "auto-preview-nothing",
        &home.exec(&preview_of(fill(t, "update_all_auto", &[]))),
        0,
    );
    log.assert_eq(
        "no plan, nothing selected",
        &(
            &nothing["data"]["plan_id"],
            &nothing["data"]["approval"]["selection"],
        ),
        &(&Value::Null, &serde_json::json!([])),
    );

    log.step("Bar's and LittleWigs' v2 settled, Foo's not");
    let epoch = Epoch::ago(jiff::SignedDuration::from_hours(30));
    for r in ["gh:o/bar", "gh:o/littlewigs"] {
        epoch.seen(&home, r, "v2", jiff::SignedDuration::ZERO);
    }
    let status = write_fixture(
        dir,
        "auto-status",
        &home.exec(&fill(t, "status_full", &[])),
        0,
    );
    log.assert_eq(
        "available, too_new, auto_ready",
        &(
            &status["data"]["targets"][0]["updates"]["available"],
            &status["data"]["targets"][0]["updates"]["too_new"],
            &status["data"]["summary"]["updates"]["auto_ready"],
        ),
        &(
            &serde_json::json!(3),
            &serde_json::json!(1),
            &serde_json::json!(2),
        ),
    );
    write_fixture(dir, "auto-list", &home.exec(&fill(t, "list", &[])), 0);
    let preview = write_fixture(
        dir,
        "auto-preview",
        &home.exec(&preview_of(fill(t, "update_all_auto", &[]))),
        0,
    );
    let reasons: Vec<(String, String)> = preview["data"]["targets"][0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["name"].as_str().unwrap_or("").to_owned(),
                i["skip_reason"]
                    .as_str()
                    .unwrap_or(i["status"].as_str().unwrap())
                    .to_owned(),
            )
        })
        .collect();
    log.assert_eq(
        "Bar taken, Foo too new, LittleWigs held for BigWigs",
        &reasons,
        &vec![
            ("Bar".to_owned(), "updated".to_owned()),
            ("Foo".to_owned(), "too_new".to_owned()),
            ("LittleWigs".to_owned(), "dependency_held".to_owned()),
        ],
    );
    write_fixture(
        dir,
        "auto-apply",
        &home.exec(&apply_of(&planned(&preview))),
        0,
    );

    log.step("Foo at v3 a moment after that check, its v2 settled; Bar at v3 only");
    log.run(&home, &["remove", "LittleWigs", "-t", "retail", "--json"])
        .ok();
    for name in ["Foo", "Bar"] {
        let v3 = Rel::new(name, "v3");
        gh_release(&home.http, &base(name), "v3", &v3.assets());
    }
    log.run(&home, &["outdated", "--refresh", "--json"]).ok();
    epoch.seen(&home, "gh:o/foo", "v2", jiff::SignedDuration::ZERO);
    let list = write_fixture(dir, "auto-older-list", &home.exec(&fill(t, "list", &[])), 0);
    let preview = write_fixture(
        dir,
        "auto-older-preview",
        &home.exec(&preview_of(fill(t, "update_all_auto", &[]))),
        0,
    );
    let offered: Vec<&Value> = list["data"]["targets"][0]["addons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| &a["latest"]["auto_release"]["release_id"])
        .collect();
    let taken: Vec<&Value> = preview["data"]["approval"]["selection"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| &i["release_id"])
        .collect();
    let older = Value::from("gh:o/foo@v2");
    log.assert_eq(
        "Bar's v3 waits, and Foo's v2 goes meanwhile",
        &(offered, taken),
        &(vec![&Value::Null, &older], vec![&older]),
    );
}

/// Rewrites the fixture `<dir>/<name>.json` from `stdout`, a `history` envelope, with
/// every line's `at` moved by one shift that puts the newest at `newest`. The engine
/// stamps history lines with the wall clock, which `OMADDONS_NOW` does not freeze
/// (`src/clock.rs` covers M3's time rules), so a scene recorded in the half hour before
/// midnight read its newest change as "Yesterday" half an hour later. Each line keeps its
/// distance from the newest to the nanosecond, and every other byte stays as the binary
/// wrote it: the rewrite is checked against the envelope it started from.
#[cfg(test)]
fn pin_history_times(dir: &std::path::Path, name: &str, stdout: &str, newest: &str) {
    let mut expected: Value = serde_json::from_str(stdout).unwrap();
    let entries = expected["data"]["entries"].as_array_mut().unwrap();
    let at = |entry: &Value| -> jiff::Timestamp { entry["at"].as_str().unwrap().parse().unwrap() };
    let newest: jiff::Timestamp = newest.parse().unwrap();
    let shift = newest.duration_since(at(&entries[0]));
    let mut text = stdout.to_owned();
    for entry in entries.iter_mut() {
        let old = entry["at"].as_str().unwrap().to_owned();
        let moved = (at(entry) + shift).to_string();
        // Lines of one instant share their text, so the first replaces them all.
        text = text.replace(&format!("\"at\":\"{old}\""), &format!("\"at\":\"{moved}\""));
        entry["at"] = Value::String(moved);
    }
    let rewritten: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(rewritten, expected, "only the lines' times moved in {name}");
    assert_eq!(
        rewritten["data"]["entries"][0]["at"].as_str(),
        Some(newest.to_string().as_str()),
        "{name}'s newest line"
    );
    fs::write(dir.join(format!("{name}.json")), text).unwrap();
}

/// The Issues view's envelopes: on retail, Foo (one release behind) with a Lua runtime
/// error and a custom message naming a character, a report received from another
/// player, and BugGrabber present; era without BugGrabber. `errors` strict, the same
/// file cut short (partial), Foo's raw details, a dismissal with a stale token, and
/// `status` in the `errors` state.
#[cfg(test)]
fn errors_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::addons::{addon_folder, toc};
    use common::buggrabber::{self, BugDb, BugEntry, NOW, TimeKind, write_files};

    let mut home = Home::new(&["wow", "wow_classic_era"]);
    let (old, new) = (Rel::new("Foo", "v1"), Rel::new("Foo", "v2"));
    home.installed_behind(
        support::FOO,
        ("v1", &old.assets()),
        ("v2", &new.assets()),
        &["retail"],
    );
    home.exec(&fill(t, "check", &[])).expect(0);
    let bug_toc = toc("120105", &["## SavedVariables: BugGrabberDB"]);
    addon_folder(
        &home.addons("_retail_"),
        "!BugGrabber",
        &[("!BugGrabber.toc", &bug_toc)],
        &[],
    );
    let at = |file: &str, line| buggrabber::stack_era_c("Foo", file, line);
    let db = BugDb::new(buggrabber::Writer::Modern, 10)
        .entry(BugEntry::new(
            &format!("{} FakeChar pulled too early", at("boss.lua", 3)),
            10,
            (TimeKind::Unix, NOW - 120),
        ))
        .entry(
            BugEntry::new(
                &format!(
                    "{} attempt to index a nil value (field 'x')",
                    at("core.lua", 12)
                ),
                10,
                (TimeKind::Unix, NOW - 60),
            )
            .stack(&[
                format!("{} in function 'Refresh'", at("core.lua", 12)),
                "[C]: in function 'xpcall'".to_owned(),
            ])
            .counter(4),
        )
        .entry(
            BugEntry::new(
                &format!("{} attempt to call a nil value", at("x.lua", 1)),
                10,
                (TimeKind::Unix, NOW - 30),
            )
            .source("FakeSender"),
        );
    let wtf = home.client("_retail_").join("WTF");
    let mut file = db.file();
    write_files(&wtf, std::slice::from_ref(&file));
    let now = [("OMADDONS_NOW", "2026-10-15T18:30:00Z")];
    // The service's errors refresh (F8) reads `stale` and `unchecked`, never `partial`.
    let errors_state = |name: &str| {
        let status = home.exec_with(&fill(t, "status", &[]), &now);
        let status = write_fixture(dir, name, &status, 0);
        let retail = status["data"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "retail")
            .unwrap();
        retail["errors"]["state"].as_str().unwrap().to_owned()
    };
    assert_eq!(errors_state("status-errors-unchecked"), "unchecked");
    let errors = home.exec_with(&fill(t, "errors", &[]), &now);
    let errors = write_fixture(dir, "errors", &errors, 0);
    assert_eq!(
        errors["data"]["targets"].as_array().unwrap().len(),
        2,
        "{errors}"
    );
    let raw = fill(t, "errors_raw", &[("target", "retail"), ("addon", "Foo")]);
    write_fixture(dir, "errors-raw", &home.exec_with(&raw, &now), 0);
    let status = write_fixture(
        dir,
        "status-errors",
        &home.exec_with(&fill(t, "status", &[]), &now),
        0,
    );
    assert_eq!(status["data"]["summary"]["state"], "errors", "{status}");
    let mut stale = fill(t, "dismiss_errors", &[("target", "retail")]);
    let at = stale.iter().position(|a| a == "errors").unwrap();
    stale.splice(
        at..at,
        ["--if-match".to_owned(), format!("pc1:{}", "0".repeat(64))],
    );
    let stale = write_fixture(dir, "dismiss-stale", &home.exec_with(&stale, &now), 1);
    assert_eq!(stale["error"]["code"], "plan_stale", "{stale}");
    // A dismissal that ran: its result line counts the errors it cleared.
    let dismiss = fill(t, "dismiss_errors", &[("target", "retail")]);
    let dismissed = write_fixture(dir, "dismiss", &home.exec_with(&dismiss, &now), 0);
    assert!(
        dismissed["data"]["targets"][0]["errors"]
            .as_u64()
            .is_some_and(|n| n > 0),
        "{dismissed}"
    );
    // The game still writing: a file cut short.
    let cut = file.bytes.len() - 20;
    file.bytes.truncate(cut);
    write_files(&wtf, &[file]);
    assert_eq!(errors_state("status-errors-stale"), "stale");
    write_fixture(
        dir,
        "errors-partial",
        &home.exec_with(&fill(t, "errors", &[]), &now),
        0,
    );
    assert_eq!(errors_state("status-errors-partial"), "partial");
    // Never checked (the update memo gone): the service's automatic check is due.
    fs::remove_file(home.memo()).unwrap();
    let due = write_fixture(
        dir,
        "status-check-due",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    assert_eq!(due["data"]["summary"]["check_due"], true, "{due}");
}

/// The error page's envelopes (RG-60), from changes made here and now (no frozen clock:
/// the judge reads real times). Foo installed three weeks ago with an error already in
/// its file (a `baseline`), updated, then a new error in its first session (a `current`
/// `high` link carrying its rollback, then one the player rejected) and, a session later,
/// the same message at another line (`related`); `status` with the top addon's link brief; a file holding an entry
/// that does not decode (`unknown`); and an update while whether the game ran could not
/// be told (a link with `unknowns`).
#[cfg(test)]
fn error_link_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::buggrabber::{BugDb, BugEntry, TimeKind, Writer, stack_era_c, write_files};
    use common::engine::{Scene, folder};
    use serde_json::json;
    let save = |s: &Scene, db: &BugDb| {
        write_files(&s.home.client("_retail_").join("WTF"), &[db.file()]);
        std::thread::sleep(std::time::Duration::from_millis(60));
    };
    // A unix second after every change so far, 50 ms in (file times trail the clock).
    let later = || {
        let next = jiff::Timestamp::now().as_second() + 1;
        let settled =
            jiff::Timestamp::from_second(next).unwrap() + jiff::SignedDuration::from_millis(50);
        while jiff::Timestamp::now() < settled {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        next
    };
    let nil = |file: &str, line: u32, session: u32, when: i64| {
        let message = format!(
            "{} attempt to index a nil value",
            stack_era_c("Foo", file, line)
        );
        BugEntry::new(&message, session, (TimeKind::Unix, when))
    };
    // Foo installed, its history moved three weeks back: past the judge's window.
    let installed = || {
        let s = Scene::new();
        s.release("foo", "v1", &[folder("Foo", &[])]);
        s.ok(&["install", "gh:o/foo", "-t", "retail"]);
        let path = s.home.state().join("history.jsonl");
        let mut aged = String::new();
        for line in fs::read_to_string(&path).unwrap().lines() {
            let mut entry: Value = serde_json::from_str(line).unwrap();
            let at: jiff::Timestamp = entry["at"].as_str().unwrap().parse().unwrap();
            entry["at"] = json!((at - jiff::SignedDuration::from_hours(21 * 24)).to_string());
            aged.push_str(&serde_json::to_string(&entry).unwrap());
            aged.push('\n');
        }
        fs::write(&path, aged).unwrap();
        s
    };
    let errors = |s: &Scene| s.home.exec(&fill(t, "errors", &[]));
    let first = |v: &Value, file: &str| -> Value {
        v["data"]["targets"][0]["addons"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|a| a["errors"].as_array().unwrap().clone())
            .find(|e| e["location"].as_str().is_some_and(|l| l.contains(file)))
            .unwrap()
    };

    let s = installed();
    let old = nil("boss.lua", 3, 5, later());
    save(&s, &BugDb::new(Writer::Modern, 5).entry(old.clone()));
    errors(&s).expect(0);
    s.release("foo", "v2", &[folder("Foo", &[])]);
    s.ok(&["update", "-t", "retail", "--refresh"]);
    let regression = nil("core.lua", 12, 6, later()).counter(7);
    save(
        &s,
        &BugDb::new(Writer::Modern, 6)
            .entry(old.clone())
            .entry(regression.clone()),
    );
    let link = write_fixture(dir, "errors-link", &errors(&s), 0);
    let linked = first(&link, "core.lua:12");
    assert_eq!(
        (
            &linked["after_change"]["confidence"],
            &linked["after_change"]["commands"][0]["action"]
        ),
        (&json!("high"), &json!("rollback")),
        "{linked}"
    );
    assert_eq!(
        first(&link, "boss.lua:3")["first_seen"]["basis"],
        "baseline"
    );
    let status = write_fixture(
        dir,
        "status-errors-link",
        &s.home.exec(&fill(t, "status", &[])),
        0,
    );
    assert!(
        status["data"]["targets"][0]["errors"]["top_addons"][0]["after_change"].is_object(),
        "{status}"
    );
    // The update marked in History (RG-64), by what `errors` just recorded.
    let history = write_fixture(
        dir,
        "history-linked",
        &s.home.exec(&fill(t, "history", &[])),
        0,
    );
    assert_eq!(
        history["data"]["entries"][0]["linked_errors"],
        json!([{ "addon": "Foo", "errors": 1, "confidence": "high" }]),
        "{history}"
    );
    // Not this update (RG-80), as the page runs it, and the page after; then taken back.
    let mut reject = standard(true);
    reject.extend(
        linked["after_change"]["commands"][1]["argv"]
            .as_array()
            .unwrap()
            .iter()
            .skip(1)
            .map(|w| w.as_str().unwrap().to_owned()),
    );
    let done = write_fixture(dir, "errors-reject", &s.home.exec(&reject), 0);
    assert_eq!(done["data"]["targets"][0]["status"], "rejected", "{done}");
    let rejected = write_fixture(dir, "errors-rejected", &errors(&s), 0);
    assert_eq!(
        first(&rejected, "core.lua:12")["after_change"]["state"],
        "rejected",
        "{rejected}"
    );
    reject.push("--clear".to_owned());
    s.home.exec(&reject).expect(0);
    let related = nil("core.lua", 14, 7, later());
    save(
        &s,
        &BugDb::new(Writer::Modern, 7)
            .entry(old)
            .entry(regression)
            .entry(related),
    );
    let related = write_fixture(dir, "errors-related", &errors(&s), 0);
    assert_eq!(
        first(&related, "core.lua:14")["first_seen"]["basis"],
        "related"
    );
    // The rollback the page offers, previewed as the widget previews it (RG-61), then the
    // same argv once Foo moved on: `plan_stale` at the preview.
    let mut back: Vec<String> = linked["after_change"]["commands"][0]["argv"]
        .as_array()
        .unwrap()
        .iter()
        .skip(1)
        .map(|w| w.as_str().unwrap().to_owned())
        .collect();
    back.extend(["--dry-run".to_owned(), "--json".to_owned()]);
    let preview = write_fixture(dir, "skip-back-preview", &s.home.exec(&back), 0);
    assert!(preview["data"]["plan_id"].is_string(), "{preview}");
    s.release("foo", "v3", &[folder("Foo", &[])]);
    s.ok(&["update", "-t", "retail", "--refresh"]);
    let stale = write_fixture(dir, "skip-back-stale", &s.home.exec(&back), 1);
    assert_eq!(stale["error"]["code"], "plan_stale", "{stale}");

    // Gone back from with the client closed, and the error is in the next session all the
    // same (RG-42): the link says so, and offers the release again.
    let s = installed();
    save(&s, &BugDb::new(Writer::Modern, 5));
    errors(&s).expect(0);
    s.release("foo", "v2", &[folder("Foo", &[])]);
    s.ok(&["update", "-t", "retail", "--refresh"]);
    let regression = nil("core.lua", 12, 6, later());
    save(&s, &BugDb::new(Writer::Modern, 6).entry(regression));
    let linked = s.ok(&["errors", "-t", "retail"]);
    let tx = first(&linked, "core.lua:12")["after_change"]["tx"]
        .as_str()
        .unwrap()
        .to_owned();
    s.ok(&["skip", "Foo", "--back", "--tx", &tx, "-t", "retail"]);
    let again = nil("core.lua", 12, 7, later()).counter(2);
    save(&s, &BugDb::new(Writer::Modern, 7).entry(again));
    let returned = write_fixture(dir, "errors-returned", &errors(&s), 0);
    let commands = &first(&returned, "core.lua:12")["after_change"]["commands"];
    let actions = [0, 1, 2].map(|i| commands[i]["action"].clone());
    assert_eq!(
        actions,
        [json!("unskip"), json!("reject_link"), Value::Null],
        "{returned}"
    );

    // Read whole once first: on a file's first read, what a degraded read meets is a
    // baseline, not unknown.
    let s = installed();
    save(&s, &BugDb::new(Writer::Modern, 5));
    errors(&s).expect(0);
    let mut unread = BugDb::new(Writer::Modern, 6).entry(nil("core.lua", 12, 6, later()));
    unread.tail.push(common::lua::Value::str("not an entry"));
    save(&s, &unread);
    let unknown = write_fixture(dir, "errors-unknown", &errors(&s), 0);
    assert_eq!(
        first(&unknown, "core.lua:12")["first_seen"]["basis"],
        "unknown"
    );

    let mut s = installed();
    save(&s, &BugDb::new(Writer::Modern, 5));
    errors(&s).expect(0);
    s.home.running_unknown();
    s.release("foo", "v2", &[folder("Foo", &[])]);
    s.ok(&["update", "-t", "retail", "--refresh"]);
    s.home.nothing_running();
    save(
        &s,
        &BugDb::new(Writer::Modern, 7).entry(nil("core.lua", 12, 7, later())),
    );
    let unknowns = write_fixture(dir, "errors-link-unknowns", &errors(&s), 0);
    assert_eq!(
        first(&unknowns, "core.lua:12")["after_change"]["evidence"]["unknowns"],
        json!(["running"])
    );

    // Journey J7 (RG-65), one scene from the regression to the release offered again: the
    // reads of each state the journey shows (`status`, `errors`, `list`), the rollback the
    // error page offers, previewed and applied with the widget's flags, then Offer again.
    use support::{apply_of, planned, preview_of, standard};
    let s = installed();
    let old = nil("boss.lua", 3, 5, later());
    save(&s, &BugDb::new(Writer::Modern, 5).entry(old.clone()));
    errors(&s).expect(0);
    s.release("foo", "v2", &[folder("Foo", &[])]);
    s.ok(&["update", "-t", "retail", "--refresh"]);
    save(
        &s,
        &BugDb::new(Writer::Modern, 6)
            .entry(old)
            .entry(nil("core.lua", 12, 6, later()).counter(7)),
    );
    let reads = |name: &str| -> (Value, Value) {
        write_fixture(
            dir,
            &format!("{name}-status"),
            &s.home.exec(&fill(t, "status_full", &[])),
            0,
        );
        let errors = write_fixture(dir, &format!("{name}-errors"), &errors(&s), 0);
        let list = write_fixture(
            dir,
            &format!("{name}-list"),
            &s.home.exec(&fill(t, "list", &[])),
            0,
        );
        (errors, list)
    };
    let latest = |list: &Value| list["data"]["targets"][0]["addons"][0]["latest"].clone();
    let (linked, _) = reads("rollback");
    let mut back = standard(true);
    back.extend(
        first(&linked, "core.lua:12")["after_change"]["commands"][0]["argv"]
            .as_array()
            .unwrap()
            .iter()
            .skip(1)
            .map(|w| w.as_str().unwrap().to_owned()),
    );
    assert_eq!(back[standard(true).len()..][..3], ["skip", "Foo", "--back"]);
    let preview = write_fixture(dir, "rollback-preview", &s.home.exec(&preview_of(back)), 0);
    let applied = write_fixture(
        dir,
        "rollback-apply",
        &s.home.exec(&apply_of(&planned(&preview))),
        0,
    );
    assert_eq!(
        applied["data"]["outcomes"][0]["status"], "committed",
        "{applied}"
    );
    let (_, list) = reads("rollback-skipped");
    assert_eq!(
        (&latest(&list)["status"], &latest(&list)["release_id"]),
        (&json!("skipped_release"), &json!("gh:o/foo@v2")),
        "{list}"
    );
    let release = [
        ("target", "retail"),
        ("addon", "Foo"),
        ("release_id", "gh:o/foo@v2"),
    ];
    let offer = write_fixture(
        dir,
        "rollback-unskip-preview",
        &s.home
            .exec(&preview_of(fill(t, "unskip_release", &release))),
        0,
    );
    write_fixture(
        dir,
        "rollback-unskip-apply",
        &s.home.exec(&apply_of(&planned(&offer))),
        0,
    );
    let (_, list) = reads("rollback-offered");
    assert_eq!(latest(&list)["status"], "update_available", "{list}");
}

/// An addon page's Versions (1n2p.24), from the real binary, for the bun cases and
/// `tst_versions.qml`: Foo publishes v1, v2 (its latest) and the beta v3, and v2 is
/// installed on retail. Its releases as the page lists them; the switch to the beta
/// channel previewed and applied, with `list -v` after; then v1 installed as a fixed
/// version (a downgrade, which pins it) previewed and applied, with `list -v` and
/// `history -v` after. Every argv is the one the widget builds.
#[cfg(test)]
fn versions_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::http::{fixture, gh_release_v};
    use support::{apply_of, planned, preview_of};

    let log = tlog!();
    log.step("Foo v1, v2 (latest) and the beta v3; v2 on retail");
    let home = Home::new(&["wow"]);
    log.env(&home);
    let mut listed = Vec::new();
    for (tag, prerelease, hour) in [("v3", true, 3), ("v2", false, 2), ("v1", false, 1)] {
        gh_release_v(
            &home.http,
            support::FOO,
            tag,
            &Rel::new("Foo", tag).assets(),
        );
        let download = format!("{}/releases/download/{tag}", support::FOO);
        listed.push(serde_json::json!({
            "tag_name": tag,
            "prerelease": prerelease,
            "draft": false,
            "published_at": format!("2026-11-01T{hour:02}:00:00Z"),
            "assets": [
                {"name": "release.json", "browser_download_url": format!("{download}/release.json")},
                {"name": "Foo.zip", "browser_download_url": format!("{download}/Foo.zip")},
            ],
        }));
    }
    gh_latest(&home.http, support::FOO, "v2");
    fixture(
        &home.http,
        "rest-listing",
        "https://api.github.com/repos/o/foo/releases?per_page=20",
        200,
        &[("x-ratelimit-remaining", "59")],
        Some(&Value::from(listed).to_string()),
    );
    home.run(&["install", "gh:o/foo", "-t", "retail"]).expect(0);
    write_fixture(
        dir,
        "versions-status",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    let list = write_fixture(
        dir,
        "versions-list-stable",
        &home.exec(&fill(t, "list", &[])),
        0,
    );
    let foo = list_row(&list, "retail", "Foo");
    assert_eq!(
        (&foo["version"], &foo["channel"]),
        (&Value::from("v2"), &Value::from("stable")),
        "{list}"
    );
    let releases = plan_fixture(
        &log,
        &home,
        dir,
        "versions-releases",
        &fill(t, "addon_releases", &[("ref", "gh:o/foo")]),
        0,
    );
    let tags: Vec<&str> = releases["data"]["releases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["version"].as_str().unwrap())
        .collect();
    assert_eq!(tags, ["v3", "v2", "v1"], "newest first: {releases}");
    assert_eq!(
        releases["data"]["releases"][0]["channel"], "beta",
        "{releases}"
    );

    log.step("the beta channel, previewed and applied");
    let channel = plan_fixture(
        &log,
        &home,
        dir,
        "versions-channel-preview",
        &preview_of(fill(
            t,
            "update_channel",
            &[("target", "retail"), ("channel", "beta"), ("addon", "Foo")],
        )),
        0,
    );
    let applied = plan_fixture(
        &log,
        &home,
        dir,
        "versions-channel-apply",
        &apply_of(&planned(&channel)),
        0,
    );
    assert_eq!(
        applied["data"]["outcomes"][0]["status"], "committed",
        "{applied}"
    );
    let list = write_fixture(
        dir,
        "versions-list-beta",
        &home.exec(&fill(t, "list", &[])),
        0,
    );
    let foo = list_row(&list, "retail", "Foo");
    assert_eq!(
        (&foo["version"], &foo["channel"]),
        (&Value::from("v3"), &Value::from("beta")),
        "{list}"
    );

    // Versions installs a version unpinned, then asks whether to pin it (omad-8c50i.87).
    log.step("v1 installed from Versions: a downgrade, unpinned (--no-pin)");
    let version = plan_fixture(
        &log,
        &home,
        dir,
        "versions-install-preview",
        &preview_of(fill(
            t,
            "install_version",
            &[("target", "retail"), ("version", "v1"), ("ref", "gh:o/foo")],
        )),
        0,
    );
    let applied = plan_fixture(
        &log,
        &home,
        dir,
        "versions-install-apply",
        &apply_of(&planned(&version)),
        0,
    );
    assert_eq!(
        applied["data"]["outcomes"][0]["status"], "committed",
        "{applied}"
    );
    let list = write_fixture(
        dir,
        "versions-list-unpinned",
        &home.exec(&fill(t, "list", &[])),
        0,
    );
    let foo = list_row(&list, "retail", "Foo");
    assert_eq!(
        (&foo["version"], &foo["pinned"]),
        (&Value::from("v1"), &Value::Bool(false)),
        "{list}"
    );
    // History with that update last: read beside versions-list-fixed, it is also what
    // the CLI's own pinned `install --version` leaves ("installed as a fixed version").
    write_fixture(
        dir,
        "versions-history",
        &home.exec(&fill(t, "history", &[])),
        0,
    );

    // Not now: unpinned, the next check finds the newest on its channel (beta: v3)
    // waiting, which a plain update would bring back.
    log.step("Not now: the next check finds v3 waiting");
    let checked = write_fixture(dir, "versions-check", &home.exec(&fill(t, "check", &[])), 0);
    let status = write_fixture(
        dir,
        "versions-status-behind",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    assert_eq!(
        status["data"]["summary"]["updates"]["available"], 1,
        "{status}\n{checked}"
    );
    // Updates' rows: the list after that check.
    let list = write_fixture(
        dir,
        "versions-list-behind",
        &home.exec(&fill(t, "list", &[])),
        0,
    );
    let foo = list_row(&list, "retail", "Foo");
    assert_eq!(
        (&foo["version"], &foo["pinned"]),
        (&Value::from("v1"), &Value::Bool(false)),
        "{list}"
    );

    log.step("Pin it, the question after the install: v1 pinned");
    let pinned = write_fixture(
        dir,
        "versions-pin",
        &home.exec(&fill(t, "pin", &[("target", "retail"), ("addon", "Foo")])),
        0,
    );
    assert_eq!(pinned["data"]["summary"]["changed"], 1, "{pinned}");
    let list = write_fixture(
        dir,
        "versions-list-fixed",
        &home.exec(&fill(t, "list", &[])),
        0,
    );
    let foo = list_row(&list, "retail", "Foo");
    assert_eq!(
        (&foo["version"], &foo["pinned"]),
        (&Value::from("v1"), &Value::Bool(true)),
        "{list}"
    );
    // History with that pin last: the page says "pinned by you".
    write_fixture(
        dir,
        "versions-history-pinned",
        &home.exec(&fill(t, "history", &[])),
        0,
    );
}

/// One GitHub release per client (README "A release per client (GitHub look-back)") and
/// a WowAce addon with no build for 4.3.4, on a home with Retail, Classic Era and a 4.3.4
/// private-server client (omad-8c50i.49): an addon page offers Versions on a client line
/// only where it holds something to choose. `gh:o/vuh`'s newest release, v2, is made for
/// retail only and its v1 for Classic Era, so its page reads "not made for this client" on
/// Classic Era, where Versions finds v1. Written for journey J12.
#[cfg(test)]
fn per_client_fixtures(dir: &std::path::Path, t: &BTreeMap<String, Value>) {
    use common::http::{RepoMeta, fixture, gh_release_v, gh_repo};
    use serde_json::json;
    use support::preview_of;

    const VUH: &str = "https://github.com/o/vuh";
    let log = tlog!();
    log.step("gh:o/vuh: v2, the newest, for retail only; v1 for Classic Era");
    let mut home = Home::new(&["wow", "wow_classic_era"]);
    let cata = common::home::legacy(&mut home, "wow-434", (4, 3, 4, 15_595));
    log.env(&home);
    let mut listed = Vec::new();
    for (tag, flavor, interface, hour) in [
        ("v2", "mainline", 120_105_u32, 2),
        ("v1", "classic", 11_509, 1),
    ] {
        let toc = common::addons::toc(
            &interface.to_string(),
            &["## Title: Vuh", &format!("## Version: {tag}")],
        );
        let core = format!("-- Vuh {tag}");
        let flavors = [(flavor, interface)];
        gh_release_v(
            &home.http,
            VUH,
            tag,
            &[(
                "Vuh.zip",
                &flavors,
                vec![
                    ("Vuh/Vuh.toc", toc.as_str()),
                    ("Vuh/core.lua", core.as_str()),
                ],
            )],
        );
        let download = format!("{VUH}/releases/download/{tag}");
        listed.push(json!({
            "tag_name": tag,
            "prerelease": false,
            "draft": false,
            "published_at": format!("2026-11-01T{hour:02}:00:00Z"),
            "assets": [
                {"name": "release.json", "browser_download_url": format!("{download}/release.json")},
                {"name": "Vuh.zip", "browser_download_url": format!("{download}/Vuh.zip")},
            ],
        }));
    }
    gh_latest(&home.http, VUH, "v2");
    fixture(
        &home.http,
        "rest-listing-o-vuh",
        "https://api.github.com/repos/o/vuh/releases?per_page=20",
        200,
        &[("x-ratelimit-remaining", "59")],
        Some(&Value::from(listed).to_string()),
    );
    // The look-back's one API request: v1, the release it finds for Classic Era, is no
    // prerelease (omad-8c50i.78).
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
    gh_repo(
        &home.http,
        &RepoMeta {
            owner: "o",
            name: "vuh",
            description: Some("Raid frames addon, a release for each client"),
            stars: 42,
            pushed_at: "2026-11-01T02:00:00Z",
        },
    );
    gh_feed(
        &home.http,
        VUH,
        &[
            ("v2", "<p>For retail.</p>"),
            ("v1", "<p>For Classic Era.</p>"),
        ],
        None,
    );
    common::wowace::serve_recorded(&home);
    let status = write_fixture(
        dir,
        "per-client-status",
        &home.exec(&fill(t, "status", &[])),
        0,
    );
    let ids: Vec<&str> = status["data"]["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["cata", "era", "retail"], "{status}");
    assert_eq!(cata, "cata", "{status}");
    let list = write_fixture(dir, "per-client-list", &home.exec(&fill(t, "list", &[])), 0);
    assert!(
        list["data"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["addons"] == serde_json::json!([])),
        "nothing installed anywhere: {list}"
    );

    log.step("Search under All clients finds it on GitHub");
    wowi_filelist(&home.http, &[]);
    tukui_list(&home.http, &[]);
    github_search(
        &home.http,
        "vuh",
        &[(
            "o",
            "vuh",
            "Raid frames addon, a release for each client",
            42,
            "2026-11-01T02:00:00Z",
        )],
    );
    let search = plan_fixture(
        &log,
        &home,
        dir,
        "per-client-search",
        &fill(t, "search_all", &[("query", "vuh")]),
        0,
    );
    let hit: Vec<_> = search["data"]["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["ref"] == "gh:o/vuh")
        .map(|r| r["name"].clone())
        .collect();
    log.assert_eq(
        "one result, gh:o/vuh, named by its repository",
        &hit,
        &vec![json!("vuh")],
    );

    log.step("its page: retail declared, Classic Era's own older release, 4.3.4 not made for");
    let info = plan_fixture(
        &log,
        &home,
        dir,
        "info-gh-per-client",
        &fill(t, "addon_info", &[("ref", "gh:o/vuh")]),
        0,
    );
    log.assert_eq(
        "the newest release's verdict per client",
        &info["data"]["latest"]["compat"],
        &json!({"cata": "unlikely", "era": "unlikely", "retail": "declared"}),
    );
    // The look-back install makes on Classic Era finds v1; 4.3.4 has no look-back.
    log.assert_eq(
        "the older release made for each client the newest is not made for",
        &info["data"]["latest"]["older_releases"],
        &json!({"era": {"version": "v1", "release_id": "gh:o/vuh@v1", "compat": "declared"}}),
    );

    // A listed release other than the newest is judged by its own release.json
    // (omad-8c50i.79): v1's, which info's look-back read and remembered, so the listing
    // asks for nothing more and v1 is made for Classic Era.
    log.step("its releases: v1, judged by its own release.json, made for Classic Era");
    let releases = plan_fixture(
        &log,
        &home,
        dir,
        "releases-gh-per-client",
        &fill(t, "addon_releases", &[("ref", "gh:o/vuh")]),
        0,
    );
    let judged: Vec<(&str, &Value)> = releases["data"]["releases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["version"].as_str().unwrap(), &r["compat"]["era"]))
        .collect();
    log.assert_eq(
        "each release's verdict on Classic Era",
        &json!(judged),
        &json!([["v2", "unlikely"], ["v1", "declared"]]),
    );

    log.step("v1 on Classic Era, previewed");
    let preview = plan_fixture(
        &log,
        &home,
        dir,
        "per-client-install-preview",
        &preview_of(fill(
            t,
            "install_version",
            &[("target", "era"), ("version", "v1"), ("ref", "gh:o/vuh")],
        )),
        0,
    );
    log.assert_eq(
        "what it would install",
        &preview["data"]["approval"]["selection"][0]["to_version"],
        &json!("v1"),
    );

    // Install here on Classic Era, its line's button where the page names the older
    // release made for it (omad-8c50i.78): no version named, and the look-back the page's
    // read remembered picks v1.
    log.step("Install here on Classic Era, previewed: v1, the older release made for it");
    // A look-back's requests: the feed, an older release's release.json, the API's check.
    let look_backs = || {
        let requests = common::netlog::net_log(&home);
        requests.count("github.com", "releases-atom")
            + requests
                .entries
                .iter()
                .filter(|e| {
                    e.path.contains("/download/v1/release.json")
                        || e.path.contains("/releases/tags/")
                })
                .count()
    };
    let before = look_backs();
    let here = plan_fixture(
        &log,
        &home,
        dir,
        "per-client-install-here-preview",
        &preview_of(fill(
            t,
            "install",
            &[("target", "era"), ("ref", "gh:o/vuh")],
        )),
        0,
    );
    log.assert_eq(
        "what it would install, and the warning that says why",
        &json!([
            &here["data"]["approval"]["selection"][0]["to_version"],
            here["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .map(|w| &w["code"])
                .collect::<Vec<_>>(),
        ]),
        &json!(["v1", ["older_release_for_client"]]),
    );
    log.assert_eq(
        "the look-back the page's read remembered, not made again",
        &look_backs(),
        &before,
    );

    log.step("BugGrabber's page: no build of it is made for 4.3.4");
    let wowace = plan_fixture(
        &log,
        &home,
        dir,
        "info-wowace-per-client",
        &fill(t, "addon_info", &[("ref", "wowace:bug-grabber")]),
        0,
    );
    log.assert_eq(
        "BugGrabber's verdict on 4.3.4",
        &wowace["data"]["latest"]["compat"]["cata"],
        &json!("unlikely"),
    );
}

/// `$OMADDONS_WIDGET_OUT/fixtures/`: `status` in the `updates`, `idle` and `attention`
/// states, `list`, `search`, the `check` and `update_all` results (with their progress
/// lines), a `remove` preview, a `remove` whose token went stale, and a failure.
#[test]
#[ignore = "run by the widget pipeline, which sets OMADDONS_WIDGET_OUT"]
fn write_widget_fixtures() {
    let dir = out_dir().join("fixtures");
    fs::create_dir_all(&dir).unwrap();
    let t = templates();

    // Updates: Foo and Bar one release behind on retail and era, Baz current on retail.
    let mut home = Home::new(&["wow", "wow_classic_era"]);
    let baz = Rel::new("Baz", "v1");
    gh_release(&home.http, support::BAZ, "v1", &baz.assets());
    gh_latest(&home.http, support::BAZ, "v1");
    home.run(&["install", "gh:o/baz", "-t", "retail"]).expect(0);
    for (base, name) in [(support::FOO, "Foo"), (support::BAR, "Bar")] {
        let (old, new) = (Rel::new(name, "v1"), Rel::new(name, "v2"));
        home.installed_behind(
            base,
            ("v1", &old.assets()),
            ("v2", &new.assets()),
            &["retail", "era"],
        );
    }
    // A folder omaddons does not manage, for `list`.
    let loose = home.addons("_retail_").join("Loose");
    fs::create_dir_all(&loose).unwrap();
    fs::write(
        loose.join("Loose.toc"),
        "## Interface: 120105\n## Title: Loose\n",
    )
    .unwrap();
    write_fixture(&dir, "check", &home.exec(&fill(&t, "check", &[])), 0);
    support::settled(&home);
    // An addon page's Install it of a name no source is known for (omad-z5il): `install`
    // reads it as it reads any name, finds none, sends no request, and its fix searches.
    let unknown = write_fixture(
        &dir,
        "install-unknown-name",
        &home.exec(&support::preview_of(fill(
            &t,
            "install",
            &[("target", "retail"), ("ref", "LibNowhere")],
        ))),
        3,
    );
    assert_eq!(
        (&unknown["error"]["code"], &unknown["error"]["fix_argv"]),
        (
            &serde_json::json!("not_found"),
            &serde_json::json!(["omaddons", "search", "LibNowhere"])
        ),
        "{unknown}"
    );
    let status = write_fixture(
        &dir,
        "status-updates",
        &home.exec(&fill(&t, "status", &[])),
        0,
    );
    assert_eq!(status["data"]["summary"]["state"], "updates", "{status}");
    home.retail_running();
    let status = write_fixture(
        &dir,
        "status-running",
        &home.exec(&fill(&t, "status", &[])),
        0,
    );
    assert_eq!(
        status["data"]["summary"]["running"][0], "retail",
        "{status}"
    );
    home.nothing_running();
    write_fixture(&dir, "list", &home.exec(&fill(&t, "list", &[])), 0);
    let mut preview = fill(&t, "remove", &[("target", "retail"), ("addon", "Baz")]);
    preview.insert(preview.len() - 5, "--dry-run".to_owned());
    let preview = write_fixture(&dir, "remove-preview", &home.exec(&preview), 0);
    assert!(preview["data"]["precondition"].is_string(), "{preview}");
    let mut stale = fill(&t, "remove", &[("target", "retail"), ("addon", "Baz")]);
    stale.splice(
        stale.len() - 5..stale.len() - 5,
        ["--if-match".to_owned(), format!("pc1:{}", "0".repeat(64))],
    );
    let stale = write_fixture(&dir, "remove-stale", &home.exec(&stale), 1);
    assert_eq!(stale["error"]["code"], "plan_stale", "{stale}");
    write_fixture(&dir, "update", &home.exec(&fill(&t, "update_all", &[])), 0);
    let status = write_fixture(
        &dir,
        "status-after-update",
        &home.exec(&fill(&t, "status", &[])),
        0,
    );
    // The full read (`status -v`, never `--cached`) after a change: each client's undo
    // data (bmcx.4), which the Backups card states (1n2p.29).
    let full = write_fixture(
        &dir,
        "status-full",
        &home.exec(&fill(&t, "status_full", &[])),
        0,
    );
    assert!(
        full["data"]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["undo_snapshots"]["count"].as_u64().unwrap_or(0) > 0),
        "{full}"
    );
    // "Undo last" previews the CLI's own undo argv.
    let undo: Vec<String> = status["data"]["last_change"]["undo"]["argv"]
        .as_array()
        .unwrap()
        .iter()
        .skip(1)
        .map(|a| a.as_str().unwrap().to_owned())
        .collect();
    let mut preview = support::standard(true);
    preview.push("--dry-run".to_owned());
    preview.extend(undo.iter().cloned());
    let preview = write_fixture(&dir, "undo-preview", &home.exec(&preview), 0);
    assert!(preview["data"]["precondition"].is_string(), "{preview}");
    let failure = write_fixture(
        &dir,
        "failure",
        &home.exec(&fill(&t, "update_target", &[("target", "nosuch")])),
        3,
    );
    assert_eq!(failure["error"]["code"], "target_not_found", "{failure}");
    // The same undo, run: its result line names what it reverted.
    let mut run = support::standard(true);
    run.extend(undo);
    let undone = write_fixture(&dir, "undo", &home.exec(&run), 0);
    assert!(undone["data"]["reverted"]["kind"].is_string(), "{undone}");

    // The Installed view's markers: Foo edited by hand, Bar's folder gone, Baz pinned
    // behind its latest; and Foo's release notes, which the Updates view's `i` reads.
    let mut home = Home::new(&["wow"]);
    for (base, name) in [
        (support::FOO, "Foo"),
        (support::BAR, "Bar"),
        (support::BAZ, "Baz"),
    ] {
        let (old, new) = (Rel::new(name, "v1"), Rel::new(name, "v2"));
        home.installed_behind(
            base,
            ("v1", &old.assets()),
            ("v2", &new.assets()),
            &["retail"],
        );
    }
    home.exec(&fill(&t, "check", &[])).expect(0);
    support::settled(&home);
    home.exec(&fill(&t, "pin", &[("target", "retail"), ("addon", "Baz")]))
        .expect(0);
    let toc = home.addons("_retail_").join("Foo/Foo.toc");
    fs::write(&toc, "## Interface: 120105\n## Title: edited by hand\n").unwrap();
    fs::remove_dir_all(home.addons("_retail_").join("Bar")).unwrap();
    let markers = write_fixture(&dir, "list-markers", &home.exec(&fill(&t, "list", &[])), 0);
    let drift: Vec<(&str, &str, &str)> = markers["data"]["targets"][0]["addons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            (
                a["name"].as_str().unwrap(),
                a["drift"]["state"].as_str().unwrap(),
                a["latest"]["status"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        drift,
        [
            ("Bar", "missing", "update_available"),
            ("Baz", "clean", "pinned"),
            ("Foo", "modified", "update_available"),
        ],
        "{markers}"
    );
    gh_feed(
        &home.http,
        support::FOO,
        &[
            ("v2", "<p>Fixes the <b>pull</b> timer.</p>"),
            ("v1", "<p>First.</p>"),
        ],
        None,
    );
    let changelog = fill(&t, "changelog", &[("target", "retail"), ("addon", "Foo")]);
    write_fixture(&dir, "changelog", &home.exec(&changelog), 0);
    addon_info_fixtures(&dir, &t);
    current_notes_fixtures(&dir, &t);
    variant_fixtures(&dir, &t);
    wrong_flavor_fixtures(&dir, &t);
    per_client_fixtures(&dir, &t);

    errors_fixtures(&dir, &t);
    error_link_fixtures(&dir, &t);
    backups_fixtures(&dir, &t);
    restore_failure_fixtures(&dir, &t);
    chooser_fixtures(&dir, &t);
    history_fixtures(&dir, &t);
    plans_fixtures(&dir, &t);
    undo_sheet_fixtures(&dir, &t);
    removal_fixtures(&dir, &t);
    repair_fixtures(&dir, &t);
    clients_fixtures(&dir, &t);
    unreadable_fixtures(&dir, &t);
    first_run_fixtures(&dir, &t);
    adopt_fixtures(&dir, &t);
    adopt_clients_fixtures(&dir, &t);
    unmanaged_fixtures(&dir, &t);
    settings_fixtures(&dir, &t);
    versions_fixtures(&dir, &t);
    share_fixtures(&dir, &t);
    skip_fixtures(&dir, &t);
    auto_fixtures(&dir, &t);

    // Idle: Baz current on retail, checked just now.
    let home = Home::new(&["wow"]);
    gh_release(&home.http, support::BAZ, "v1", &baz.assets());
    gh_latest(&home.http, support::BAZ, "v1");
    home.run(&["install", "gh:o/baz", "-t", "retail"]).expect(0);
    home.exec(&fill(&t, "check", &[])).expect(0);
    let status = write_fixture(&dir, "status-idle", &home.exec(&fill(&t, "status", &[])), 0);
    assert_eq!(status["data"]["summary"]["state"], "idle", "{status}");

    // Attention: Baz's folder deleted behind omaddons' back (a P1 issue).
    fs::remove_dir_all(home.addons("_retail_").join("Baz")).unwrap();
    let status = write_fixture(
        &dir,
        "status-attention",
        &home.exec(&fill(&t, "status", &[])),
        0,
    );
    assert_eq!(status["data"]["summary"]["state"], "attention", "{status}");

    // Search: Details! and Recount on WoWInterface, Skada on GitHub, ElvUI on Tukui.
    let home = Home::new(&["wow"]);
    let mut details = FileEntry::new(23056, "Details! Damage Meter", &["Details"]);
    details.downloads = 515_870;
    let mut recount = FileEntry::new(7000, "Recount Damage Meter", &["Recount"]);
    recount.downloads = 2_100_000;
    recount.compat = vec![("12.0.5".into(), "Midnight".into())];
    wowi_filelist(&home.http, &[details, recount]);
    tukui_list(&home.http, &[elvui()]);
    github_search(
        &home.http,
        "damage meter",
        &[(
            "Skada-Damage-Meter",
            "Skada",
            "A modular damage meter for World of Warcraft",
            412,
            "2026-09-01T00:00:00Z",
        )],
    );
    let search = fill(
        &t,
        "search",
        &[("target", "retail"), ("query", "damage meter")],
    );
    let search = write_fixture(&dir, "search", &home.exec(&search), 0);
    assert!(
        !search["data"]["results"].as_array().unwrap().is_empty(),
        "{search}"
    );
    // Skada's page from its pasted source (omad-8c50i.75): a repository neither installed
    // nor in the catalog, so `info` names no addon and says what GitHub calls it.
    {
        use common::http::{RepoMeta, gh_repo};
        const SKADA: &str = "https://github.com/Skada-Damage-Meter/Skada";
        let toc = "## Interface: 120105\n## Title: Skada\n## Version: 2.0\n";
        let flavors = [("mainline", 120_105_u32)];
        gh_release(
            &home.http,
            SKADA,
            "2.0",
            &[("Skada-2.0.zip", &flavors, vec![("Skada/Skada.toc", toc)])],
        );
        gh_repo(
            &home.http,
            &RepoMeta {
                owner: "Skada-Damage-Meter",
                name: "Skada",
                description: Some("A modular damage meter for World of Warcraft"),
                stars: 412,
                pushed_at: "2026-09-01T00:00:00Z",
            },
        );
        gh_feed(&home.http, SKADA, &[("2.0", "<p>Modules.</p>")], None);
        let read = fill(&t, "addon_info", &[("ref", "gh:Skada-Damage-Meter/Skada")]);
        let info = write_fixture(&dir, "info-unnamed", &home.exec(&read), 0);
        assert_eq!(
            (&info["data"]["name"], &info["data"]["about"]["title"]),
            (&Value::Null, &Value::from("Skada")),
            "named by nobody, titled by GitHub: {info}"
        );
    }

    // Search under All (1n2p.25): a retail and a Classic Era client. Questie's catalog
    // entry declares vanilla and not mainline, so it is `yes` on era and `no` on retail;
    // a GitHub hit nothing has evidence for is `unknown` on both.
    let home = Home::new(&["wow", "wow_classic_era"]);
    wowi_filelist(&home.http, &[]);
    tukui_list(&home.http, &[]);
    github_search(
        &home.http,
        "questie",
        &[(
            "someone",
            "QuestieExtras",
            "A World of Warcraft addon: more quests for Questie",
            12,
            "2026-09-01T00:00:00Z",
        )],
    );
    let search_all = fill(&t, "search_all", &[("query", "questie")]);
    let search_all = write_fixture(&dir, "search-all", &home.exec(&search_all), 0);
    let results = search_all["data"]["results"].as_array().unwrap();
    let compat = |name: &str| {
        results
            .iter()
            .find(|r| r["name"] == name)
            .map(|r| r["compat"].clone())
    };
    assert_eq!(
        compat("Questie"),
        Some(serde_json::json!({"era": "yes", "retail": "no"})),
        "{search_all}"
    );
    assert_eq!(
        compat("QuestieExtras"),
        Some(serde_json::json!({"era": "unknown", "retail": "unknown"})),
        "{search_all}"
    );
    // The catalog an empty Search box shows (1n2p.26): local and offline, for All and
    // for one client; neither read reaches the network.
    let requests = common::netlog::net_log(&home).len();
    let catalog = write_fixture(
        &dir,
        "search-catalog",
        &home.exec(&fill(&t, "catalog", &[])),
        0,
    );
    let era = write_fixture(
        &dir,
        "search-catalog-era",
        &home.exec(&fill(&t, "catalog_target", &[("target", "era")])),
        0,
    );
    assert_eq!(
        common::netlog::net_log(&home).len(),
        requests,
        "the catalog asks no source"
    );
    for (envelope, client) in [(&catalog, "retail"), (&era, "era")] {
        let questie = envelope["data"]["results"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == "Questie")
            .map(|r| r["compat"][client].clone());
        assert_eq!(
            questie,
            Some(if client == "era" {
                "yes".into()
            } else {
                "no".into()
            }),
            "{envelope}"
        );
    }

    states_fixtures(&dir, &t);

    // The published contract: the inputs of omarchy/tests/contract-reads.test.js, which
    // holds every key the widget reads to a key these schemas declare (H1's guard). Not
    // reducer fixtures; `errors.json` is already the Lua errors envelope.
    let schemas = write_fixture(
        &dir,
        "contract-schemas",
        &home.run(&["robot-docs", "schema"]),
        0,
    );
    assert!(
        schemas["data"]["commands"].is_object() && schemas["data"]["envelope"].is_object(),
        "{schemas}"
    );
    let errors = write_fixture(
        &dir,
        "contract-errors",
        &home.run(&["robot-docs", "errors"]),
        0,
    );
    assert!(
        errors["data"]["error_codes"].is_array() && errors["data"]["warning_codes"].is_array(),
        "{errors}"
    );
}
