//! `install --any-flavor` end to end (omad-author-built-loading-5po6.5): a per-addon,
//! per-client setting that installs builds the publisher did not make for the client.
//! It persists exactly where it should (the record, `update`, `sync`, `export`) and
//! clears when asked, and it never installs what the client itself refuses: a game-type
//! gate, TOCs the client never reads, retail 12's interface floor.

use crate::common;

use std::fs;

use common::addons::toc;
use common::home::Home;
use common::http::gh_release;
use serde_json::{Value, json};
use support::{FOO, addon, codes, listed, pinned_at, release};

#[cfg(test)]
mod support {
    use super::*;
    use common::http::Asset;

    pub const FOO: &str = "https://github.com/o/foo";

    /// `name/name.toc` with `interfaces` and `extra` lines, and a Lua file.
    pub fn addon(name: &str, interfaces: &str, extra: &[&str]) -> Vec<(String, String)> {
        vec![
            (format!("{name}/{name}.toc"), toc(interfaces, extra)),
            (format!("{name}/{name}.lua"), format!("-- {name}\n")),
        ]
    }

    /// Serves `files` as `base`'s release `tag`, its one asset `Foo.zip` listed in
    /// `release.json` with `flavors` (none: an unannotated asset).
    pub fn release(
        scenario: &std::path::Path,
        base: &str,
        tag: &str,
        flavors: &[(&str, u32)],
        files: &[(String, String)],
    ) {
        let entries: Vec<(&str, &str)> = files
            .iter()
            .map(|(p, t)| (p.as_str(), t.as_str()))
            .collect();
        let assets: [Asset<'_>; 1] = [("Foo.zip", flavors, entries)];
        gh_release(scenario, base, tag, &assets);
    }

    /// The warning codes of an envelope.
    pub fn codes(envelope: &Value) -> Vec<String> {
        envelope["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["code"].as_str().unwrap().to_owned())
            .collect()
    }

    /// `list -t <id>`'s first addon.
    pub fn listed(home: &Home, id: &str) -> Value {
        let list = home.run(&["list", "-t", id]).expect(0);
        list["data"]["targets"][0]["addons"][0].clone()
    }

    /// Mists Classic's first addon as `(pinned, version, any_flavor)`.
    pub fn pinned_at(home: &Home) -> (Value, Value, Value) {
        let a = listed(home, "classic");
        (
            a["pinned"].clone(),
            a["version"].clone(),
            a["any_flavor"].clone(),
        )
    }
}

/// A retail-only addon on Mists Classic: refused, offering the setting only among the
/// alternatives; installed with it; kept by update, export and sync; cleared by
/// `--no-any-flavor`, after which the next update refuses.
#[test]
fn the_setting_installs_a_retail_only_addon_and_persists_until_cleared() {
    let mut home = Home::new(&["wow_classic"]);
    release(
        &home.http,
        FOO,
        "v1",
        &[],
        &addon("Foo", "120105", &["## Version: 1"]),
    );

    let r = home.run(&["install", "gh:o/foo", "-t", "classic"]);
    let envelope = r.expect(3);
    let error = &envelope["error"];
    assert_eq!(error["code"], "no_compatible_release", "{}", r.context());
    let retry = json!([
        "omaddons",
        "install",
        "gh:o/foo",
        "-t",
        "classic",
        "--any-flavor"
    ]);
    let alternatives: Vec<&Value> = error["alternatives"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| &a["argv"])
        .collect();
    assert!(alternatives.contains(&&retry), "{}", r.context());
    assert!(
        !error["fix_argv"].to_string().contains("--any-flavor"),
        "never the fix: {}",
        r.context()
    );

    let r = home.run(&["install", "gh:o/foo", "-t", "classic", "--any-flavor"]);
    let envelope = r.expect(0);
    assert_eq!(
        envelope["data"]["items"][0]["status"],
        "installed",
        "{}",
        r.context()
    );
    let warned = codes(&envelope);
    assert!(
        warned.contains(&"out_of_date".to_owned()) && warned.contains(&"any_flavor".to_owned()),
        "{}",
        r.context()
    );
    assert_eq!(listed(&home, "classic")["any_flavor"], true);
    let info = home
        .run(&["info", "gh:o/foo", "-t", "classic", "--offline"])
        .expect(0);
    assert_eq!(info["data"]["installed"][0]["any_flavor"], true, "{info}");
    let status = home.run(&["status"]).expect(0);
    assert_eq!(
        status["data"]["targets"][0]["any_flavor_addons"],
        json!(["Foo"]),
        "{status}"
    );
    let human = home.exec(&["status".into()]);
    assert!(human.stdout.contains("any flavor: Foo"), "{}", human.stdout);
    home.run(&["status", "--check"]).expect(0);

    // A newer release updates under the setting.
    let scenario = home.scenario("v2");
    release(
        &scenario,
        FOO,
        "v2",
        &[],
        &addon("Foo", "120105", &["## Version: 2"]),
    );
    let r = home.run(&["update", "-t", "classic", "--refresh"]);
    let envelope = r.expect(0);
    let item = &envelope["data"]["targets"][0]["items"][0];
    assert_eq!(item["status"], "updated", "{}", r.context());
    assert_eq!(listed(&home, "classic")["any_flavor"], true);

    // export writes it, and sync from that file installs it again.
    let exported = home.run(&["export"]).expect(0);
    let content = exported["data"]["content"].as_str().unwrap().to_owned();
    assert!(content.contains("any_flavor = true"), "{content}");
    home.run(&["remove", "Foo", "-t", "classic"]).expect(0);
    let file = home.env.root().join("exported.toml");
    fs::write(&file, &content).unwrap();
    let r = home.run(&["sync", file.to_str().unwrap()]);
    r.expect(0);
    assert_eq!(
        listed(&home, "classic")["any_flavor"],
        true,
        "{}",
        r.context()
    );

    // --no-any-flavor clears it, and the next update refuses.
    let r = home.run(&["install", "gh:o/foo", "-t", "classic", "--no-any-flavor"]);
    let envelope = r.expect(0);
    let item = &envelope["data"]["items"][0];
    assert_eq!(
        (&item["status"], &item["fields"]),
        (&json!("edited"), &json!(["any_flavor"])),
        "{}",
        r.context()
    );
    assert_eq!(listed(&home, "classic")["any_flavor"], false);
    let scenario = home.scenario("v3");
    release(
        &scenario,
        FOO,
        "v3",
        &[],
        &addon("Foo", "120105", &["## Version: 3"]),
    );
    let r = home.run(&["update", "-t", "classic", "--refresh"]);
    let envelope = r.expect(0);
    let item = &envelope["data"]["targets"][0]["items"][0];
    assert!(
        item["status"] == "skipped" || item["status"] == "failed",
        "refused without the setting: {}",
        r.context()
    );
    assert_eq!(listed(&home, "classic")["version"], "v2", "{}", r.context());
}

/// Under the setting a file whose `release.json` lists only mainline installs on Mists
/// Classic, and the warning names what it allowed.
#[test]
fn the_setting_ignores_release_json_evidence_and_names_it() {
    let home = Home::new(&["wow_classic"]);
    release(
        &home.http,
        FOO,
        "v1",
        &[("mainline", 120_105)],
        &addon("Foo", "120105, 50504", &[]),
    );
    home.run(&["install", "gh:o/foo", "-t", "classic"])
        .expect(3);
    let r = home.run(&["install", "gh:o/foo", "-t", "classic", "--any-flavor"]);
    let envelope = r.expect(0);
    let warning = envelope["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "any_flavor")
        .cloned()
        .unwrap_or_default();
    assert!(
        warning["message"]
            .as_str()
            .is_some_and(|m| m.contains("release.json lists Foo.zip for mainline only")),
        "{}",
        r.context()
    );
}

/// What the client itself refuses stays refused under the setting: a game-type gate is
/// left out, a folder whose only TOC is for another client refuses the addon, and retail
/// 12 refuses an interface below its floor. None offers the setting.
#[test]
fn the_setting_never_installs_what_the_client_refuses() {
    let mut home = Home::new(&["wow_classic", "wow"]);
    let mut gated = addon("Foo", "120105", &[]);
    gated.extend(addon(
        "FooRetail",
        "120105",
        &["## AllowLoadGameType: standard"],
    ));
    release(&home.http, FOO, "v1", &[], &gated);
    let r = home.run(&["install", "gh:o/foo", "-t", "classic", "--any-flavor"]);
    let envelope = r.expect(0);
    let folders = &envelope["data"]["items"][0]["folders"];
    assert_eq!(folders["added"], json!(["Foo"]), "{}", r.context());
    assert_eq!(
        folders["skipped"][0]["reason"],
        "game_type_excluded",
        "{}",
        r.context()
    );

    let scenario = home.scenario("mainline-toc-only");
    release(
        &scenario,
        "https://github.com/o/bar",
        "v1",
        &[],
        &[
            ("Bar/Bar_Mainline.toc".to_owned(), toc("120105", &[])),
            ("Bar/Bar.lua".to_owned(), "-- Bar\n".to_owned()),
        ],
    );
    let r = home.run(&["install", "gh:o/bar", "-t", "classic", "--any-flavor"]);
    let error = &r.expect(3)["error"];
    assert!(
        error["details"]["tried"][0]["message"]
            .as_str()
            .is_some_and(|t| t.contains("no_loadable_toc")),
        "{}",
        r.context()
    );

    let scenario = home.scenario("below-the-floor");
    release(
        &scenario,
        "https://github.com/o/old",
        "v1",
        &[],
        &addon("Old", "110207", &[]),
    );
    let r = home.run(&["install", "gh:o/old", "-t", "retail", "--any-flavor"]);
    let envelope = r.expect(3);
    let error = &envelope["error"];
    assert!(
        error["details"]["tried"][0]["message"]
            .as_str()
            .is_some_and(|t| t.contains("below_client_floor")),
        "{}",
        r.context()
    );
    let r = home.run(&["install", "gh:o/old", "-t", "retail"]);
    let envelope = r.expect(3);
    assert!(
        !envelope["error"]["alternatives"]
            .to_string()
            .contains("--any-flavor"),
        "the floor is not the publisher's word: {}",
        r.context()
    );
}

/// Setting it on an installed addon is a records-only change, which undo takes back;
/// `copy` never carries it to another client.
#[test]
fn undo_takes_the_setting_back_and_copy_never_carries_it() {
    let home = Home::new(&["wow_classic", "wow_classic_era"]);
    release(
        &home.http,
        FOO,
        "v1",
        &[],
        &addon("Foo", "50504, 120105", &[]),
    );
    home.run(&["install", "gh:o/foo", "-t", "classic"])
        .expect(0);
    let r = home.run(&["install", "gh:o/foo", "-t", "classic", "--any-flavor"]);
    let envelope = r.expect(0);
    assert_eq!(
        envelope["data"]["items"][0]["fields"],
        json!(["any_flavor"]),
        "{}",
        r.context()
    );
    assert_eq!(listed(&home, "classic")["any_flavor"], true);
    home.run(&["undo"]).expect(0);
    assert_eq!(listed(&home, "classic")["any_flavor"], false);

    home.run(&["install", "gh:o/foo", "-t", "classic", "--any-flavor"])
        .expect(0);
    let r = home.run(&["copy", "--from", "classic", "--to", "era"]);
    let envelope = r.expect(0);
    let item = &envelope["data"]["targets"][0]["items"][0];
    assert_eq!(
        (&item["status"], &item["skip_reason"]),
        (&json!("skipped"), &json!("no_build_for_target")),
        "{}",
        r.context()
    );
}

/// omad-u3fw9: the setting asked for on an addon already at the release the command
/// would choose still installs what it admits. A folder of that release the client's
/// rules had left out for its interfaces comes in, as out of date, in the transaction
/// that records the setting, and one undo takes both back; a folder the client itself
/// refuses stays out.
#[test]
fn the_setting_on_a_current_release_installs_the_folders_it_admits() {
    let home = Home::new(&["wow_classic"]);
    let mut files = addon("Foo", "50504", &[]);
    files.extend(addon("Foo_Extra", "120105", &[]));
    files.extend(addon(
        "Foo_Retail",
        "120105",
        &["## AllowLoadGameType: standard"],
    ));
    release(&home.http, FOO, "v1", &[], &files);
    home.run(&["install", "gh:o/foo", "-t", "classic"])
        .expect(0);
    let addons = home.addons("_classic_");
    let on_disk = || {
        (
            addons.join("Foo_Extra").is_dir(),
            addons.join("Foo_Retail").exists(),
        )
    };
    assert_eq!(on_disk(), (false, false));

    let r = home.run(&["install", "gh:o/foo", "-t", "classic", "--any-flavor"]);
    let envelope = r.expect(0);
    let item = &envelope["data"]["items"][0];
    assert_eq!(
        (
            &item["status"],
            &item["folders"]["added"],
            &item["folders"]["skipped"][0]["name"],
            codes(&envelope).contains(&"any_flavor".to_owned()),
            on_disk(),
            &listed(&home, "classic")["any_flavor"],
        ),
        (
            &json!("updated"),
            &json!(["Foo_Extra"]),
            &json!("Foo_Retail"),
            true,
            (true, false),
            &json!(true)
        ),
        "{}",
        r.context()
    );

    // Asked again, it is installed as the setting has it: nothing changes.
    let again = home.run(&["install", "gh:o/foo", "-t", "classic", "--any-flavor"]);
    assert_eq!(
        again.expect(0)["data"]["items"][0]["status"],
        "unchanged",
        "{}",
        again.context()
    );

    home.run(&["undo"]).expect(0);
    assert_eq!(
        (on_disk(), &listed(&home, "classic")["any_flavor"]),
        ((false, false), &json!(false))
    );
}

/// The other side of omad-u3fw9: when every folder the client's rules left out is one
/// the client itself refuses, the setting admits nothing more, and recording it stays
/// the records-only change it was: the release is not judged again (its archive, gone
/// from the cache here, is not downloaded) and no folder is touched.
#[test]
fn the_setting_on_a_current_release_that_admits_nothing_more_only_records_it() {
    let home = Home::new(&["wow_classic"]);
    let mut files = addon("Foo", "50504", &[]);
    files.extend(addon(
        "Foo_Retail",
        "120105",
        &["## AllowLoadGameType: standard"],
    ));
    release(&home.http, FOO, "v1", &[], &files);
    home.run(&["install", "gh:o/foo", "-t", "classic"])
        .expect(0);
    for entry in fs::read_dir(home.env.cache().join("omaddons/blobs")).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name().len() == 64 {
            fs::remove_file(entry.path()).unwrap();
        }
    }
    let downloads = || common::netlog::net_log(&home).count_purpose("asset");
    let before = downloads();
    assert_eq!(before, 1);

    let r = home.run(&["install", "gh:o/foo", "-t", "classic", "--any-flavor"]);
    let envelope = r.expect(0);
    let item = &envelope["data"]["items"][0];
    assert_eq!(
        (
            &item["status"],
            &item["fields"],
            home.addons("_classic_").join("Foo_Retail").exists(),
            downloads() - before,
        ),
        (&json!("edited"), &json!(["any_flavor"]), false, 0),
        "{}",
        r.context()
    );
}

/// `sync` comes out as `install` does (omad-u3fw9): a file that sets the setting on an
/// addon whose installed release left out a folder it admits installs that folder.
#[test]
fn sync_with_the_setting_installs_the_folders_it_admits_too() {
    let home = Home::new(&["wow_classic"]);
    let mut files = addon("Foo", "50504", &[]);
    files.extend(addon("Foo_Extra", "120105", &[]));
    release(&home.http, FOO, "v1", &[], &files);
    home.run(&["install", "gh:o/foo", "-t", "classic"])
        .expect(0);
    let exported = home.run(&["export"]).expect(0);
    let content = exported["data"]["content"].as_str().unwrap();
    let with_setting = content.replace(
        "ref = \"gh:o/foo\"",
        "ref = \"gh:o/foo\"\nany_flavor = true",
    );
    assert_ne!(with_setting, content, "{content}");
    let file = home.env.root().join("desired.toml");
    fs::write(&file, &with_setting).unwrap();

    let r = home.run(&["sync", file.to_str().unwrap()]);
    r.expect(0);
    assert_eq!(
        (
            home.addons("_classic_").join("Foo_Extra").is_dir(),
            &listed(&home, "classic")["any_flavor"],
        ),
        (true, &json!(true)),
        "{}",
        r.context()
    );
}

/// omad-plsm0: a pinned addon is no exception. The setting asked for on it judges the
/// release it is pinned at again, so the folder that release left out for its interfaces
/// comes in with the setting. The pin and the release stay, with a newer release
/// published, and one undo takes the folder and the setting back.
#[test]
fn the_setting_on_a_pinned_addon_installs_the_folders_its_release_admits() {
    let home = Home::new(&["wow_classic"]);
    let mut files = addon("Foo", "50504", &[]);
    files.extend(addon("Foo_Extra", "120105", &[]));
    release(&home.http, FOO, "v1", &[], &files);
    let pin = ["install", "gh:o/foo", "--version", "v1", "-t", "classic"];
    home.run(&pin).expect(0);
    // A newer release, which the pin keeps the addon from.
    release(&home.http, FOO, "v2", &[], &files);
    let extra = home.addons("_classic_").join("Foo_Extra");
    assert_eq!(pinned_at(&home), (json!(true), json!("v1"), json!(false)));
    assert!(!extra.exists());
    let downloads = || common::netlog::net_log(&home).count_purpose("asset");
    let before = downloads();

    let r = home.run(&["install", "gh:o/foo", "-t", "classic", "--any-flavor"]);
    let envelope = r.expect(0);
    let item = &envelope["data"]["items"][0];
    assert_eq!(
        (
            &item["status"],
            &item["folders"]["added"],
            codes(&envelope).contains(&"any_flavor".to_owned()),
            extra.is_dir(),
            pinned_at(&home),
            // The archive it was installed from is still in the download cache.
            downloads() - before,
        ),
        (
            &json!("updated"),
            &json!(["Foo_Extra"]),
            true,
            true,
            (json!(true), json!("v1"), json!(true)),
            0,
        ),
        "{}",
        r.context()
    );

    // Asked again, it is installed as the setting has it: nothing changes.
    let again = home.run(&["install", "gh:o/foo", "-t", "classic", "--any-flavor"]);
    assert_eq!(
        again.expect(0)["data"]["items"][0]["status"],
        "unchanged",
        "{}",
        again.context()
    );

    home.run(&["undo"]).expect(0);
    assert_eq!(
        (extra.exists(), pinned_at(&home)),
        (false, (json!(true), json!("v1"), json!(false)))
    );
}

/// The other side of omad-plsm0: a pinned addon whose left-out folders the client itself
/// refuses stays the change of records it was. Its release is not judged again (its
/// archive, gone from the cache here, is not downloaded) and no folder is touched.
#[test]
fn the_setting_on_a_pinned_addon_that_admits_nothing_more_only_records_it() {
    let home = Home::new(&["wow_classic"]);
    let mut files = addon("Foo", "50504", &[]);
    files.extend(addon(
        "Foo_Retail",
        "120105",
        &["## AllowLoadGameType: standard"],
    ));
    release(&home.http, FOO, "v1", &[], &files);
    let pin = ["install", "gh:o/foo", "--version", "v1", "-t", "classic"];
    home.run(&pin).expect(0);
    release(&home.http, FOO, "v2", &[], &files);
    for entry in fs::read_dir(home.env.cache().join("omaddons/blobs")).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name().len() == 64 {
            fs::remove_file(entry.path()).unwrap();
        }
    }
    let downloads = || common::netlog::net_log(&home).count_purpose("asset");
    let before = downloads();

    let r = home.run(&["install", "gh:o/foo", "-t", "classic", "--any-flavor"]);
    let envelope = r.expect(0);
    let item = &envelope["data"]["items"][0];
    assert_eq!(
        (
            &item["status"],
            &item["fields"],
            home.addons("_classic_").join("Foo_Retail").exists(),
            downloads() - before,
            pinned_at(&home),
        ),
        (
            &json!("edited"),
            &json!(["any_flavor"]),
            false,
            0,
            (json!(true), json!("v1"), json!(true)),
        ),
        "{}",
        r.context()
    );
}

/// `sync` comes out as `install` does (omad-plsm0): a file that pins an addon and sets
/// the setting at once installs the folder its release left out and the setting admits,
/// at the release it is installed at.
#[test]
fn sync_that_pins_and_sets_the_setting_at_once_installs_the_folders_it_admits() {
    let home = Home::new(&["wow_classic"]);
    let mut files = addon("Foo", "50504", &[]);
    files.extend(addon("Foo_Extra", "120105", &[]));
    release(&home.http, FOO, "v1", &[], &files);
    home.run(&["install", "gh:o/foo", "-t", "classic"])
        .expect(0);
    assert_eq!(pinned_at(&home), (json!(false), json!("v1"), json!(false)));
    let exported = home.run(&["export"]).expect(0);
    let content = exported["data"]["content"].as_str().unwrap();
    let both = content.replace(
        "ref = \"gh:o/foo\"",
        "ref = \"gh:o/foo\"\npinned = true\nany_flavor = true",
    );
    assert_ne!(both, content, "{content}");
    let file = home.env.root().join("desired.toml");
    fs::write(&file, &both).unwrap();
    release(&home.http, FOO, "v2", &[], &files);

    let r = home.run(&["sync", file.to_str().unwrap()]);
    r.expect(0);
    assert_eq!(
        (
            home.addons("_classic_").join("Foo_Extra").is_dir(),
            pinned_at(&home),
        ),
        (true, (json!(true), json!("v1"), json!(true))),
        "{}",
        r.context()
    );
}

/// The two other files that reach a pinned addon (omad-plsm0). One keeps it pinned,
/// names no version and sets the setting; one unpins it and sets the setting at once.
/// Both install the folder its release left out, at that release, with a newer one
/// published: neither names another release, so neither moves the addon.
#[test]
fn sync_with_the_setting_on_a_pinned_addon_keeps_its_release() {
    for unpin in [false, true] {
        let home = Home::new(&["wow_classic"]);
        let mut files = addon("Foo", "50504", &[]);
        files.extend(addon("Foo_Extra", "120105", &[]));
        release(&home.http, FOO, "v1", &[], &files);
        let pin = ["install", "gh:o/foo", "--version", "v1", "-t", "classic"];
        home.run(&pin).expect(0);
        let exported = home.run(&["export"]).expect(0);
        let content = exported["data"]["content"].as_str().unwrap();
        assert!(content.contains("pinned = true"), "{content}");
        // The entry without its version, with the setting, pinned or not.
        let desired: Vec<String> = content
            .lines()
            .filter(|line| !line.starts_with("version = "))
            .filter(|line| !(unpin && line.starts_with("pinned = ")))
            .map(|line| {
                if line.starts_with("ref = ") {
                    format!("{line}\nany_flavor = true")
                } else {
                    line.to_owned()
                }
            })
            .collect();
        assert!(
            desired.len() < content.lines().count()
                && desired.iter().any(|l| l.ends_with("any_flavor = true")),
            "{content}"
        );
        let desired = desired.join("\n");
        let file = home.env.root().join("desired.toml");
        fs::write(&file, &desired).unwrap();
        release(&home.http, FOO, "v2", &[], &files);

        let r = home.run(&["sync", file.to_str().unwrap()]);
        r.expect(0);
        assert_eq!(
            (
                home.addons("_classic_").join("Foo_Extra").is_dir(),
                pinned_at(&home),
            ),
            (true, (json!(!unpin), json!("v1"), json!(true))),
            "unpin {unpin}: {desired}\n{}",
            r.context()
        );
    }
}

/// A pinned release whose archive the download cache no longer holds is fetched again
/// for it, as its version is asked for: one download, and the folder is installed.
#[test]
fn the_setting_on_a_pinned_addon_fetches_its_release_when_the_cache_lost_it() {
    let home = Home::new(&["wow_classic"]);
    let mut files = addon("Foo", "50504", &[]);
    files.extend(addon("Foo_Extra", "120105", &[]));
    release(&home.http, FOO, "v1", &[], &files);
    let pin = ["install", "gh:o/foo", "--version", "v1", "-t", "classic"];
    home.run(&pin).expect(0);
    release(&home.http, FOO, "v2", &[], &files);
    for entry in fs::read_dir(home.env.cache().join("omaddons/blobs")).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name().len() == 64 {
            fs::remove_file(entry.path()).unwrap();
        }
    }
    let downloads = || common::netlog::net_log(&home).count_purpose("asset");
    let before = downloads();

    let r = home.run(&["install", "gh:o/foo", "-t", "classic", "--any-flavor"]);
    r.expect(0);
    assert_eq!(
        (
            home.addons("_classic_").join("Foo_Extra").is_dir(),
            downloads() - before,
            pinned_at(&home),
        ),
        (true, 1, (json!(true), json!("v1"), json!(true))),
        "{}",
        r.context()
    );
}

/// A dependency of an addon with the setting is judged without it: a retail-only
/// library is not installed for it on Mists Classic, and is reported as today.
#[test]
fn a_dependency_is_judged_without_the_setting() {
    let mut home = Home::new(&["wow_classic"]);
    let dir = home.env.config().join("omaddons/catalog.d");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("50-libx.toml"),
        "schema_version = \"1.0\"\n\n[[addon]]\nname = \"LibX\"\nref = \"gh:o/libx\"\nfolders = [\"LibX\"]\n",
    )
    .unwrap();
    release(
        &home.http,
        FOO,
        "v1",
        &[],
        &addon("Foo", "120105", &["## Dependencies: LibX"]),
    );
    let scenario = home.scenario("with-libx");
    release(
        &scenario,
        FOO,
        "v1",
        &[],
        &addon("Foo", "120105", &["## Dependencies: LibX"]),
    );
    release(
        &scenario,
        "https://github.com/o/libx",
        "v1",
        &[],
        &addon("LibX", "120105", &[]),
    );
    let r = home.run(&["install", "gh:o/foo", "-t", "classic", "--any-flavor"]);
    let envelope = r.expect(0);
    let names: Vec<&str> = envelope["data"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["status"] == "installed")
        .filter_map(|i| i["name"].as_str())
        .collect();
    assert_eq!(names, ["Foo"], "{}", r.context());
    assert!(
        codes(&envelope)
            .iter()
            .any(|c| c == "missing_dependency" || c == "no_compatible_release"),
        "{}",
        r.context()
    );
}
