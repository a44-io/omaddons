//! `omaddons config [get <k> | set <k> <v> | path]`: read and edit
//! `<config>/omaddons/config.toml`. `config set` edits only the named value (comments
//! and order survive), validates the whole result, and writes under the global lock;
//! `--dry-run` writes nothing. `config path` never loads the file, so it works even
//! when the file is broken. Credentials are shown as their references, never resolved.

use std::io::Write;
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Serialize;

use crate::cli::Context;
use crate::engine::fence;
use crate::error::{Error, ErrorCode, Result, Suggestion, Warning};
use crate::fsx::{Content, GlobalLock, Op, WriteSession, Writer, ensure_dir_all, mutate};
use crate::limits::EffectiveLimits;
use crate::output::{Outcome, Style};
use crate::politeness::DEFAULT_CHECK_INTERVAL;
use crate::state::config::{Config, KEYS, closest_key, key_name, lookup, set_value, spec_for};
use crate::state::paths::Paths;

/// `config`'s actions.
#[derive(Debug, Clone, clap::Args)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub action: Option<ConfigAction>,
}

/// What `config` does besides listing.
#[derive(Debug, Clone, clap::Subcommand)]
pub enum ConfigAction {
    /// Show one setting
    Get {
        /// A dotted key, e.g. limits.snapshot_max_bytes
        key: String,
    },
    /// Change one setting, keeping the file's comments and order
    Set {
        /// A dotted key, e.g. sources.github.enabled
        key: String,
        /// The value: a string, number or boolean, or a TOML array or inline table
        value: String,
    },
    /// Show the config file's path
    Path,
}

impl ConfigAction {
    /// The envelope `command`.
    pub fn command(&self) -> &'static str {
        match self {
            Self::Get { .. } => "config get",
            Self::Set { .. } => "config set",
            Self::Path => "config path",
        }
    }
}

/// One setting.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Setting {
    /// The setting's name, as `config get <KEY>` takes it (`limits.download_max_bytes`).
    pub name: String,
    pub value: serde_json::Value,
    pub source: SettingSource,
}

/// Where a setting's value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SettingSource {
    /// `config.toml` sets it.
    File,
    /// Unset: the built-in default.
    Default,
}

/// Bare `config`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ConfigData {
    pub path: PathBuf,
    pub exists: bool,
    /// Sorted by name; patterned names (`sources.<id>.enabled`) appear only when set.
    pub settings: Vec<Setting>,
}

/// `config get`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct GetData {
    /// The setting's name, as given.
    pub name: String,
    pub value: serde_json::Value,
    pub source: SettingSource,
    pub default: serde_json::Value,
}

/// `config set`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct SetData {
    /// The setting's name, as given.
    pub name: String,
    pub value: serde_json::Value,
    pub previous: serde_json::Value,
    pub changed: bool,
    pub dry_run: bool,
}

/// `config path`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct PathData {
    pub path: PathBuf,
    pub exists: bool,
}

/// A `config` outcome.
pub struct Done<D> {
    command: &'static str,
    data: D,
    warnings: Vec<Warning>,
    render: fn(&D, &mut dyn Write) -> std::io::Result<()>,
}

impl<D: Serialize + JsonSchema> Outcome for Done<D> {
    type Data = D;

    fn command(&self) -> &'static str {
        self.command
    }

    fn data(&self) -> &D {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn render_human(&self, w: &mut dyn Write, _: &Style) -> std::io::Result<()> {
        (self.render)(&self.data, w)
    }
}

/// The documented default of a key; `null` when it depends on something else.
fn default_value(key: &str) -> serde_json::Value {
    let limits = EffectiveLimits::default();
    match key {
        "extra_roots" | "git_hosts" => serde_json::json!([]),
        "default_channel" => serde_json::json!("stable"),
        "running_policy" => serde_json::json!("safe"),
        "auto_backup" => serde_json::json!(crate::state::config::AutoBackup::default()),
        "check_interval_hours" => serde_json::json!(DEFAULT_CHECK_INTERVAL.as_secs() / 3600),
        "update_min_age_hours" => serde_json::json!(limits.update_min_age.as_secs() / 3600),
        "limits.archive_max_entries" => serde_json::json!(limits.archive_max_entries),
        "limits.archive_max_uncompressed" => serde_json::json!(limits.archive_max_uncompressed),
        "limits.archive_max_ratio" => serde_json::json!(limits.archive_max_ratio),
        "limits.download_max_bytes" => serde_json::json!(limits.download_max_bytes),
        "limits.tx_retention_count" => serde_json::json!(limits.tx_retention.keep_last),
        "limits.tx_retention_days" => {
            serde_json::json!(limits.tx_retention.window.as_secs() / 86_400)
        }
        "limits.snapshot_max_bytes" => serde_json::json!(limits.snapshot_max_bytes),
        "limits.blob_cache_max_bytes" => serde_json::json!(limits.blob_cache_max_bytes),
        "limits.backup_min_free_mb" => serde_json::json!(limits.backup_min_free >> 20),
        "limits.backup_copy_max_mb" => serde_json::json!(limits.backup_copy_max >> 20),
        "limits.backup_auto_keep_days" => serde_json::json!(limits.backup_auto_keep_days),
        // Every source is on unless turned off (README's configuration table).
        k if k.starts_with("sources.") && k.ends_with(".enabled") => serde_json::json!(true),
        _ => serde_json::Value::Null,
    }
}

fn json(value: &toml::Value) -> serde_json::Value {
    serde_json::to_value(value).unwrap_or(serde_json::Value::Null)
}

/// The file's raw table and the loaded config (with its warnings).
fn read(paths: &Paths) -> Result<(toml::Table, Config, Vec<Warning>, bool)> {
    let loaded = Config::load(paths)?;
    let raw = loaded
        .text
        .as_deref()
        .and_then(|t| toml::from_str(t).ok())
        .unwrap_or_default();
    Ok((raw, loaded.config, loaded.warnings, loaded.exists))
}

/// Bare `config`.
pub fn list() -> Result<Done<ConfigData>> {
    let paths = Paths::from_env()?;
    let (raw, _, warnings, exists) = read(&paths)?;
    let mut settings: Vec<Setting> = KEYS
        .iter()
        .filter(|spec| !spec.key.contains('*'))
        .map(|spec| match lookup(&raw, spec.key) {
            Some(v) => Setting {
                name: spec.key.to_owned(),
                value: json(v),
                source: SettingSource::File,
            },
            None => Setting {
                name: spec.key.to_owned(),
                value: default_value(spec.key),
                source: SettingSource::Default,
            },
        })
        .collect();
    for (section, value) in &raw {
        let Some(table) = value
            .as_table()
            .filter(|_| matches!(section.as_str(), "sources" | "targets" | "client_rules"))
        else {
            continue;
        };
        for (name, inner) in table {
            for (field, v) in inner.as_table().into_iter().flatten() {
                let key = key_name(&[section, name, field]);
                if spec_for(&key).is_some() {
                    settings.push(Setting {
                        name: key,
                        value: json(v),
                        source: SettingSource::File,
                    });
                }
            }
        }
    }
    settings.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Done {
        command: "config",
        data: ConfigData {
            path: paths.config_file(),
            exists,
            settings,
        },
        warnings,
        render: |data, w| {
            writeln!(
                w,
                "# {}{}",
                data.path.display(),
                if data.exists {
                    ""
                } else {
                    " (not created yet)"
                }
            )?;
            for s in &data.settings {
                let note = match s.source {
                    SettingSource::Default => "  # default",
                    SettingSource::File => "",
                };
                writeln!(w, "{} = {}{note}", s.name, s.value)?;
            }
            Ok(())
        },
    })
}

/// `usage` for an unknown key: the same `config <action>` with the closest key, `rest`
/// (a value) after it, else the listing of every key.
fn unknown_key(key: &str, action: &str, rest: &[&str]) -> Error {
    let fix = closest_key(key).map_or_else(
        || Suggestion::command(["omaddons", "config"]),
        |c| {
            let mut argv = vec!["omaddons".to_owned(), "config".into(), action.into(), c];
            argv.extend(rest.iter().map(|a| (*a).to_owned()));
            Suggestion::command(argv)
        },
    );
    Error::new(ErrorCode::Usage, format!("{key} is not a config key"), fix)
}

/// `config get <key>`.
pub fn get(key: &str) -> Result<Done<GetData>> {
    if spec_for(key).is_none() {
        return Err(unknown_key(key, "get", &[]));
    }
    let paths = Paths::from_env()?;
    let (raw, _, warnings, _) = read(&paths)?;
    let default = default_value(key);
    let (value, source) = lookup(&raw, key).map_or_else(
        || (default.clone(), SettingSource::Default),
        |v| (json(v), SettingSource::File),
    );
    Ok(Done {
        command: "config get",
        data: GetData {
            name: key.to_owned(),
            value,
            source,
            default,
        },
        warnings,
        render: |data, w| writeln!(w, "{} = {}", data.name, data.value),
    })
}

/// `config set <key> <value>`.
pub fn set(ctx: &Context, key: &str, raw_value: &str) -> Result<Done<SetData>> {
    if spec_for(key).is_none() {
        return Err(unknown_key(key, "set", &[raw_value]));
    }
    let paths = Paths::from_env()?;
    let guard = if ctx.dry_run {
        None
    } else {
        Some(GlobalLock::acquire(&paths, "config set")?)
    };
    if let Some(guard) = &guard {
        use crate::engine::journal::{no_saved_variables, recover_under};
        ctx.notes.warn_all(&recover_under(
            guard,
            &paths,
            &no_saved_variables,
            ctx.command,
            ctx.actor,
        ));
    }
    let path = paths.config_file();
    let text = read_text(&path)?;
    // What the file says about itself (an unknown key) stands whether or not the value
    // is accepted; a file that does not parse is set_value's error.
    if let Ok((_, warnings)) = Config::parse(&text, &path) {
        ctx.notes.warn_all(&warnings);
    }
    let before: toml::Table = toml::from_str(&text).unwrap_or_default();
    let updated = set_value(&text, &path, key, raw_value)?;
    let after: toml::Table = toml::from_str(&updated).unwrap_or_default();
    let previous = lookup(&before, key).map_or(serde_json::Value::Null, json);
    let value = lookup(&after, key).map_or(serde_json::Value::Null, json);
    let changed = updated != text;
    if changed && !ctx.dry_run {
        write_text(ctx, &paths, &updated, None)?;
    }
    drop(guard);
    Ok(Done {
        command: "config set",
        data: SetData {
            name: key.to_owned(),
            value,
            previous,
            changed,
            dry_run: ctx.dry_run,
        },
        warnings: Vec::new(),
        render: |data, w| {
            let verb = match (data.dry_run, data.changed) {
                (_, false) => "unchanged:",
                (true, true) => "would set",
                (false, true) => "set",
            };
            writeln!(w, "{verb} {} = {}", data.name, data.value)
        },
    })
}

/// config.toml's text as it is on disk, empty when there is no file.
pub(super) fn read_text(path: &std::path::Path) -> Result<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        // ubs:ignore — an io::ErrorKind, not a secret
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(err) => Err(Error::io(
            path,
            &err,
            Suggestion::text(format!("check {}", path.display())),
        )),
    }
}

/// Writes `updated` as config.toml, through src/fsx/, under the global lock the caller
/// holds, and records the settings change (about `target`, when it is one client's) in
/// history: `config set`'s write, and `ignore`'s and `unignore`'s. `updated` is a text
/// [`set_value`] made, so the whole file has been validated.
pub(super) fn write_text(
    ctx: &Context,
    paths: &Paths,
    updated: &str,
    target: Option<crate::model::TargetKey>,
) -> Result<()> {
    let scopes = fence::table(paths, &[], None)?;
    let mut s = WriteSession::untracked(Writer::Config, &scopes, "config.toml");
    ensure_dir_all(&mut s, paths.config_dir())?;
    let op = Op::WriteFile {
        content: Content::Bytes(updated.as_bytes()),
        mode: Some(0o644),
    };
    mutate(&mut s, &paths.config_file(), op)?;
    super::record_setting(ctx, &mut s, paths, crate::model::TxKind::Config, target);
    Ok(())
}

/// `config path`: never loads the file.
pub fn path() -> Result<Done<PathData>> {
    let paths = Paths::from_env()?;
    let path = paths.config_file();
    Ok(Done {
        command: "config path",
        data: PathData {
            exists: path.is_file(),
            path,
        },
        warnings: Vec::new(),
        render: |data, w| writeln!(w, "{}", data.path.display()),
    })
}
