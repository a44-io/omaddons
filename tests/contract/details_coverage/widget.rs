//! Details coverage rows: the bar widget's install (omad-widget-plugin-3bcbh.9). Omarchy's
//! plugin add failing to clone the widget's repository (`download_failed`), a folder in
//! the widget's place that omaddons did not install (`file_exists`), and an add bringing a
//! plugin that is not the widget (`download_failed`, omad-widget-plugin-3bcbh.16).

use std::fs;

use omaddons::error::ErrorCode;

use super::super::support::check;
use super::Row;
use crate::common::home::Home;
use crate::common::omarchy::{WIDGET_REPO_ENV, stub_desk};
use crate::common::privacy::assert_private_all;

pub const ROWS: &[Row] = &[INSTALL_REFUSED, NOT_THE_WIDGET];

const NOT_THE_WIDGET: Row = Row {
    id: "the_bar_widgets_install_brings_what_is_not_the_widget",
    keys: &[
        (ErrorCode::DownloadFailed, "entry_points"),
        (ErrorCode::DownloadFailed, "plugin"),
        (ErrorCode::DownloadFailed, "reason"),
        (ErrorCode::DownloadFailed, "url"),
        (ErrorCode::DownloadFailed, "version"),
    ],
    run: || {
        let home = Home::new(&["wow"]);
        let desk = stub_desk(&home.env);
        // The retired setup button: the widget's id and a bar widget only, no service.
        let repo = home.env.root().join("setup-repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(
            repo.join("manifest.json"),
            r#"{"schemaVersion": 1, "id": "a44.omaddons", "version": "0.1.0", "kinds": ["bar-widget"], "entryPoints": {"barWidget": "BarWidget.qml"}}"#,
        )
        .unwrap();
        let env: Vec<(&str, String)> = desk
            .env()
            .iter()
            .map(|(key, value)| {
                let value = if *key == WIDGET_REPO_ENV {
                    &repo
                } else {
                    value
                };
                (*key, value.display().to_string())
            })
            .collect();
        let pairs: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let argv = ["omarchy", "install", "--json"].map(str::to_owned);
        let checked = check(home.exec_with(&argv, &pairs), 1);
        assert_private_all(&checked.run.stdout, &checked.run.stderr);
        vec![checked]
    },
};

const INSTALL_REFUSED: Row = Row {
    id: "the_bar_widgets_install_fails_or_refuses",
    keys: &[
        (ErrorCode::DownloadFailed, "reason"),
        (ErrorCode::DownloadFailed, "said"),
        (ErrorCode::DownloadFailed, "url"),
        (ErrorCode::FileExists, "file"),
        (ErrorCode::FileExists, "reason"),
    ],
    run: || {
        let home = Home::new(&["wow"]);
        let desk = stub_desk(&home.env);
        let env: Vec<(&str, String)> = desk
            .env()
            .iter()
            .map(|(key, value)| (*key, value.display().to_string()))
            .collect();
        let pairs: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let install = |code| {
            let argv = ["omarchy", "install", "--json"].map(str::to_owned);
            let checked = check(home.exec_with(&argv, &pairs), code);
            assert_private_all(&checked.run.stdout, &checked.run.stderr);
            checked
        };
        let mode = home.env.root().join("add-mode");
        fs::write(&mode, "fail").unwrap();
        let failed = install(1);
        fs::remove_file(&mode).unwrap();
        fs::create_dir_all(desk.plugin()).unwrap();
        fs::write(
            desk.plugin().join("manifest.json"),
            r#"{"schemaVersion": 1, "id": "a44.omaddons"}"#,
        )
        .unwrap();
        let foreign = install(4);
        vec![failed, foreign]
    },
};
