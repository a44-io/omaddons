//! `omaddons omarchy [status|install|remove]` (M3-D8): the bar widget on the Omarchy
//! desktop. Bare `omarchy` is `omarchy status`. The work is `crate::omarchy`'s:
//! `status` reads, `install` adds the widget's repository through Omarchy's plugin add
//! (moving a widget an older omaddons rendered out first) and places it on the bar unless
//! it is there already, and `remove` takes it off the bar and deletes it.

use std::io::Write;
use std::path::PathBuf;

use clap::{Args, Subcommand};
use schemars::JsonSchema;
use serde::Serialize;

use crate::cli::Context;
use crate::error::{CommandHint, Result, Warning};
use crate::omarchy::install::{
    self, Enabled, Installed, Options, PluginInfo, Section, SectionChoice, Stale,
};
use crate::omarchy::remove;
use crate::omarchy::status::{self, OmarchyInfo, Validation};
use crate::output::{Outcome, Style};

/// `omarchy`'s arguments.
#[derive(Debug, Clone, Args)]
pub struct OmarchyArgs {
    #[command(subcommand)]
    pub action: Option<OmarchyAction>,
}

/// What `omarchy` does.
#[derive(Debug, Clone, Subcommand)]
pub enum OmarchyAction {
    /// Show whether the bar widget is installed and current
    ///
    /// Installed, current and on the bar. Bare omarchy runs this.
    Status,
    /// Install the bar widget and put it on the bar
    ///
    /// Add its repository through omarchy plugin add, moving an older widget out first,
    /// and place it on the bar. A checkout already there is left as it is.
    Install {
        /// Install the files and leave the bar as it is
        #[arg(long)]
        no_enable: bool,
        /// Where on the bar a widget not there yet goes
        ///
        /// A widget already on the bar stays where it is.
        #[arg(long, value_enum, default_value_t = SectionChoice::Right)]
        section: SectionChoice,
    },
    /// Take the bar widget off the bar and delete it
    ///
    /// Omarchy drops its bar settings with it.
    Remove,
}

impl OmarchyAction {
    /// The command path, as the envelope names it.
    pub const fn command(&self) -> &'static str {
        match self {
            Self::Status => "omarchy status",
            Self::Install { .. } => "omarchy install",
            Self::Remove => "omarchy remove",
        }
    }
}

/// "the omaddons widget (a44.omaddons 0.1.0)".
fn widget(plugin: &PluginInfo) -> String {
    match &plugin.version {
        Some(version) => format!("the omaddons widget ({} {version})", plugin.id),
        None => format!("the omaddons widget ({})", plugin.id),
    }
}

// ---------------------------------------------------------------------------------------
// Status.

/// `omarchy status`'s data.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct StatusData {
    pub omarchy: OmarchyInfo,
    pub plugin: PluginInfo,
    /// omaddons' port of Omarchy's validator over the installed widget; `null` when
    /// none is installed.
    pub validation: Option<Validation>,
}

/// `omarchy status`'s outcome.
#[derive(Debug)]
pub struct StatusOutcome {
    data: StatusData,
    commands: Vec<CommandHint>,
}

impl Outcome for StatusOutcome {
    type Data = StatusData;

    fn command(&self) -> &'static str {
        "omarchy status"
    }

    fn data(&self) -> &StatusData {
        &self.data
    }

    fn commands(&self) -> &[CommandHint] {
        &self.commands
    }

    /// A headline with the verdict, then one indented `label: value` line per fact, as
    /// `info` and `status` print theirs, and the fix as `→ <command>`.
    fn render_human(&self, w: &mut dyn Write, _style: &Style) -> std::io::Result<()> {
        let d = &self.data;
        let p = &d.plugin;
        if p.installed {
            // A widget serving other HOME or XDG directories (a render's Build.js, or the
            // checkout's desktop session, says so): it serves that state, and nothing is
            // recommended from here. One whose context cannot be read serves none, and its
            // reinstall is recommended.
            let foreign = p.context_known && !p.context_matches;
            let state = if p.outdated { "outdated" } else { "current" };
            let place = match p.section {
                Some(section) => format!("on the bar's {} section", section.layout_key()),
                None => "not on the bar".to_owned(),
            };
            writeln!(w, "{}: {state}, {place}", widget(p))?;
            writeln!(w, "  path: {}", p.path.display())?;
            if p.checkout {
                let commit = p.commit.as_deref().unwrap_or("unknown commit");
                writeln!(
                    w,
                    "  checkout: {commit} (updates: omarchy plugin update {})",
                    p.id
                )?;
            }
            if let Some(binary) = &p.binary {
                writeln!(w, "  runs: {}", binary.display())?;
            }
            let wanted = p.contract_min.as_deref().unwrap_or("?");
            let speaks = crate::output::SCHEMA_VERSION;
            match p.stale {
                Some(Stale::Rendered) => writeln!(
                    w,
                    "  outdated: an older omaddons rendered it; omarchy install replaces it with the widget's checkout"
                )?,
                Some(Stale::WidgetOlder) => writeln!(
                    w,
                    "  outdated: it reads contract {wanted} and this omaddons speaks {speaks}; update it → omarchy plugin update {}",
                    p.id
                )?,
                Some(Stale::OmaddonsOlder) => writeln!(
                    w,
                    "  outdated: it needs contract {wanted} and this omaddons speaks {speaks}; upgrade omaddons (with mise: mise upgrade github:a44-io/omaddons)"
                )?,
                None => {}
            }
            if foreign {
                let why = if p.checkout {
                    "its desktop session's HOME or XDG directories are not this run's"
                } else {
                    "other HOME or XDG directories; installing from here would point it at this one"
                };
                writeln!(w, "  note: it serves another omaddons state ({why})")?;
            }
            if let Some(validation) = d.validation.as_ref().filter(|v| !v.ok) {
                writeln!(w, "  not a valid plugin:")?;
                for error in &validation.errors {
                    writeln!(w, "    {error}")?;
                }
            }
            // As the recommendations: a render's replacement, or a current widget's place on
            // the bar; a checkout of another contract has its fix above.
            let rendered = p.stale == Some(Stale::Rendered);
            if !foreign && (rendered || !p.outdated && p.section.is_none()) {
                writeln!(w, "  → omaddons omarchy install")?;
            }
        } else {
            writeln!(w, "{}: not installed", widget(p))?;
            writeln!(w, "  → omaddons omarchy install")?;
        }
        let o = &d.omarchy;
        writeln!(
            w,
            "Omarchy: {} · shell {} · omarchy-plugin-validate {}",
            if o.present { "present" } else { "not found" },
            if o.shell_running {
                "running"
            } else {
                "not running"
            },
            if o.validator {
                "on PATH"
            } else {
                "not on PATH"
            }
        )
    }
}

/// `omarchy [status]`.
pub fn status() -> Result<StatusOutcome> {
    let report = status::status()?;
    Ok(StatusOutcome {
        data: StatusData {
            omarchy: report.omarchy,
            plugin: report.plugin,
            validation: report.validation,
        },
        commands: report.commands,
    })
}

// ---------------------------------------------------------------------------------------
// Install.

/// `omarchy install`'s data.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct InstallData {
    pub dry_run: bool,
    pub installed: Installed,
    pub enabled: Enabled,
    /// The section asked for (`--section`).
    pub section: SectionChoice,
    /// The widget as it is after the run (under `--dry-run`, as it is now).
    pub plugin: PluginInfo,
}

/// `omarchy install`'s outcome.
#[derive(Debug)]
pub struct InstallOutcome {
    data: InstallData,
    /// The repository the widget is added from, for a dry run's headline (not in `data`).
    repository: String,
    warnings: Vec<Warning>,
    /// `-v` notes: what Omarchy's add brought.
    notes: Vec<String>,
}

impl super::SideEvents for InstallOutcome {
    fn notes(&self) -> &[String] {
        &self.notes
    }
}

/// `omarchy install`'s headline. A dry run's `plugin` is the folder as it is now, so any
/// version it holds is the installed widget's, and the one the clone will bring is not
/// known yet: the preview of an add names where it comes from instead, and the preview of
/// a replacement names the widget it moves out as the older one.
fn install_headline(d: &InstallData, repository: &str) -> String {
    let id = &d.plugin.id;
    // A checkout this binary cannot serve as it is never reads as current (the warning
    // names the side to update).
    let outdated = d.plugin.outdated;
    match (d.dry_run, d.installed) {
        (_, Installed::Unchanged) if outdated => {
            format!("{} is installed, but outdated", widget(&d.plugin))
        }
        (_, Installed::Unchanged) => format!("{} is installed and current", widget(&d.plugin)),
        (true, Installed::Fresh) => {
            format!("would add the omaddons widget ({id}) from {repository}")
        }
        (true, Installed::Replaced) => {
            let older = match &d.plugin.version {
                Some(version) => format!("{id} {version}"),
                None => id.clone(),
            };
            format!(
                "would replace the older omaddons widget ({older}) with the one from {repository}"
            )
        }
        (false, Installed::Fresh | Installed::Replaced) if outdated => {
            format!("installed {}, but it is outdated", widget(&d.plugin))
        }
        (false, Installed::Fresh | Installed::Replaced) => {
            format!("installed {}", widget(&d.plugin))
        }
    }
}

impl Outcome for InstallOutcome {
    type Data = InstallData;

    fn command(&self) -> &'static str {
        "omarchy install"
    }

    fn data(&self) -> &InstallData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// What it did as a headline, then one indented `label: value` line per fact, as
    /// `omarchy status` prints them.
    fn render_human(&self, w: &mut dyn Write, _style: &Style) -> std::io::Result<()> {
        let d = &self.data;
        writeln!(w, "{}", install_headline(d, &self.repository))?;
        writeln!(w, "  path: {}", d.plugin.path.display())?;
        // Where it is, by Omarchy's own name for the section (`centerBegin`), else where
        // it was asked to go.
        let section = d
            .plugin
            .section
            .unwrap_or(Section::from(d.section))
            .layout_key();
        match d.enabled {
            Enabled::Yes if d.dry_run => {
                writeln!(w, "  bar: would be added to the {section} section")?
            }
            Enabled::Yes => writeln!(w, "  bar: added to the {section} section")?,
            Enabled::Already => writeln!(w, "  bar: already in the {section} section")?,
            Enabled::Skipped => writeln!(w, "  bar: left as it is (--no-enable)")?,
            Enabled::Failed => writeln!(w, "  bar: could not put it there (see the warning)")?,
        }
        // A preview of an add or a replacement describes the checkout the run would add,
        // not the folder as it is now (`plugin`, an older render's binary included): the
        // checkout finds omaddons itself, and Omarchy updates it (omad-pn8oi).
        let adds = d.dry_run && d.installed != Installed::Unchanged;
        if let Some(binary) = d.plugin.binary.as_ref().filter(|_| !adds) {
            writeln!(
                w,
                "  runs: {} (with this session's omaddons directories)",
                binary.display()
            )?;
        }
        // The checkout finds omaddons itself; Omarchy updates it.
        if d.plugin.checkout || adds {
            writeln!(w, "  updates: omarchy plugin update {}", d.plugin.id)?;
        }
        // What to do next, once it is on the bar (1n2p.35): where, how to move it, and
        // the line that gives it a key (the widget's own first-run tip offers the same).
        if !d.dry_run && matches!(d.enabled, Enabled::Yes | Enabled::Already) {
            let id = &d.plugin.id;
            writeln!(w, "next:")?;
            writeln!(
                w,
                "  find it: the gamepad in the bar's {section} section; a click opens its panel"
            )?;
            writeln!(
                w,
                "  move it: omarchy bar move {id} --section <left|centerBegin|center|centerEnd|right>"
            )?;
            writeln!(
                w,
                "  a key for it, in ~/.config/hypr/bindings.lua: o.bind(\"{KEY_HINT_KEY}\", \"WoW addons\", {{ panel = \"{id}\" }})"
            )?;
        }
        Ok(())
    }
}

/// The key `omarchy install`'s next steps suggest for the panel: one free in Omarchy's
/// defaults, the widget's own first-run tip's (`KEY_HINT_KEY` in `omarchy/Model.js`, held
/// equal by `tests/omarchy_widget.rs`).
pub const KEY_HINT_KEY: &str = "SUPER + ALT + W";

/// `omarchy install`.
pub fn install(ctx: &Context, enable: bool, section: SectionChoice) -> Result<InstallOutcome> {
    let report = install::install(ctx, Options { enable, section })?;
    Ok(InstallOutcome {
        data: InstallData {
            dry_run: ctx.dry_run,
            installed: report.installed,
            enabled: report.enabled,
            section,
            plugin: report.plugin,
        },
        repository: report.repository,
        warnings: report.warnings,
        notes: report.notes,
    })
}

// ---------------------------------------------------------------------------------------
// Remove.

/// `omarchy remove`'s data.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct RemoveData {
    pub dry_run: bool,
    /// The widget's folder is gone (under `--dry-run`, would be).
    pub removed: bool,
    /// The widget is off the bar: it was on no section, or Omarchy took it off.
    pub disabled: bool,
    /// Omarchy dropped the widget's bar settings (`binary`, `panelWidth`, …) with its
    /// layout entry.
    pub settings_dropped: bool,
}

/// `omarchy remove`'s outcome.
#[derive(Debug)]
pub struct RemoveOutcome {
    data: RemoveData,
    path: PathBuf,
    warnings: Vec<Warning>,
}

impl Outcome for RemoveOutcome {
    type Data = RemoveData;

    fn command(&self) -> &'static str {
        "omarchy remove"
    }

    fn data(&self) -> &RemoveData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn render_human(&self, w: &mut dyn Write, _style: &Style) -> std::io::Result<()> {
        let d = &self.data;
        let path = self.path.display();
        if d.dry_run {
            writeln!(w, "would remove the omaddons widget from {path}")?;
            if d.settings_dropped {
                writeln!(
                    w,
                    "warning: Omarchy would remove the widget's bar settings with it"
                )?;
            }
            return Ok(());
        }
        writeln!(w, "removed the omaddons widget from {path}")?;
        if !d.disabled {
            writeln!(w, "it is still in Omarchy's bar layout (see the warning)")?;
        }
        if d.settings_dropped {
            writeln!(
                w,
                "warning: the widget's bar settings were removed by Omarchy with it"
            )?;
        }
        Ok(())
    }
}

/// `omarchy remove`.
pub fn remove(ctx: &Context) -> Result<RemoveOutcome> {
    let removal = remove::remove(ctx)?;
    Ok(RemoveOutcome {
        data: RemoveData {
            dry_run: ctx.dry_run,
            removed: true,
            disabled: removal.disabled,
            settings_dropped: removal.settings_dropped,
        },
        path: removal.path,
        warnings: removal.warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPO: &str = "https://github.com/a44-io/omaddons-omarchy.git";

    /// The widget's folder as `describe` reads it: `version` its manifest's, if any.
    fn plugin(version: Option<&str>) -> PluginInfo {
        PluginInfo {
            installed: version.is_some(),
            path: PathBuf::from("/plugins/a44.omaddons"),
            id: "a44.omaddons".to_owned(),
            version: version.map(str::to_owned),
            binary: None,
            outdated: false,
            enabled: false,
            section: None,
            context_matches: version.is_some(),
            checkout: false,
            commit: None,
            context_known: false,
            stale: None,
            contract_min: None,
        }
    }

    /// The first line `omarchy install` prints. A dry run names no version it cannot know
    /// (the binary's own least of all): the preview of an add says where the widget comes
    /// from, and that of a replacement calls the version it sees the older one's. A real
    /// run names the manifest it added.
    #[test]
    fn the_install_headline_names_only_a_version_it_knows() {
        let cases: [(&str, bool, Installed, Option<&str>, String); 6] = [
            (
                "dry run, nothing installed",
                true,
                Installed::Fresh,
                None,
                format!("would add the omaddons widget (a44.omaddons) from {REPO}"),
            ),
            (
                "dry run, an older widget to replace",
                true,
                Installed::Replaced,
                Some("0.2.1"),
                format!(
                    "would replace the older omaddons widget (a44.omaddons 0.2.1) with the one from {REPO}"
                ),
            ),
            (
                "dry run, an older widget with no version",
                true,
                Installed::Replaced,
                None,
                format!(
                    "would replace the older omaddons widget (a44.omaddons) with the one from {REPO}"
                ),
            ),
            (
                "dry run, the checkout there",
                true,
                Installed::Unchanged,
                Some("0.3.0"),
                "the omaddons widget (a44.omaddons 0.3.0) is installed and current".to_owned(),
            ),
            (
                "real, added",
                false,
                Installed::Fresh,
                Some("0.0.0-unstamped"),
                "installed the omaddons widget (a44.omaddons 0.0.0-unstamped)".to_owned(),
            ),
            (
                "real, replaced",
                false,
                Installed::Replaced,
                Some("0.3.0"),
                "installed the omaddons widget (a44.omaddons 0.3.0)".to_owned(),
            ),
        ];
        for (name, dry_run, installed, version, expected) in cases {
            let outcome = InstallOutcome {
                data: InstallData {
                    dry_run,
                    installed,
                    enabled: Enabled::Yes,
                    section: SectionChoice::Right,
                    plugin: plugin(version),
                },
                repository: REPO.to_owned(),
                warnings: Vec::new(),
                notes: Vec::new(),
            };
            let mut out = Vec::new();
            outcome.render_human(&mut out, &Style::default()).unwrap();
            let text = String::from_utf8(out).unwrap();
            let headline = text.lines().next().unwrap_or_default();
            assert_eq!(headline, expected, "{name}: {text}");
            assert!(
                !headline.contains(env!("CARGO_PKG_VERSION")) || version.is_some(),
                "{name}: the binary's version in {headline:?}"
            );
        }
    }

    /// The lines under the headline. A preview that adds or replaces the widget describes
    /// the checkout it would add (no `runs:`, which an older render's `Build.js` gives;
    /// `updates:` as after the install); the checkout already there, and a real run,
    /// describe the folder as it is (omad-pn8oi).
    #[test]
    fn an_install_preview_describes_the_checkout_it_would_add() {
        let render = PluginInfo {
            binary: Some(PathBuf::from("/opt/omaddons-0.2.1/omaddons")),
            ..plugin(Some("0.2.1"))
        };
        let checkout = PluginInfo {
            checkout: true,
            ..plugin(Some("0.3.0"))
        };
        let runs =
            "  runs: /opt/omaddons-0.2.1/omaddons (with this session's omaddons directories)";
        let updates = "  updates: omarchy plugin update a44.omaddons";
        // (name, dry run, installed, plugin, a runs: line, an updates: line)
        let cases: [(&str, bool, Installed, &PluginInfo, bool, bool); 5] = [
            (
                "dry run, a render to replace",
                true,
                Installed::Replaced,
                &render,
                false,
                true,
            ),
            (
                "dry run, nothing installed",
                true,
                Installed::Fresh,
                &plugin(None),
                false,
                true,
            ),
            (
                "dry run, the checkout there",
                true,
                Installed::Unchanged,
                &checkout,
                false,
                true,
            ),
            (
                "real, replaced by the checkout",
                false,
                Installed::Replaced,
                &checkout,
                false,
                true,
            ),
            // A real run's plugin is the folder after it: a render there still runs its
            // binary (not a state the install leaves, but the line stays truthful).
            (
                "real, a render left",
                false,
                Installed::Unchanged,
                &render,
                true,
                false,
            ),
        ];
        for (name, dry_run, installed, plugin, has_runs, has_updates) in cases {
            let outcome = InstallOutcome {
                data: InstallData {
                    dry_run,
                    installed,
                    enabled: Enabled::Already,
                    section: SectionChoice::Right,
                    plugin: plugin.clone(),
                },
                repository: REPO.to_owned(),
                warnings: Vec::new(),
                notes: Vec::new(),
            };
            let mut out = Vec::new();
            outcome.render_human(&mut out, &Style::default()).unwrap();
            let text = String::from_utf8(out).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            assert_eq!(lines.contains(&runs), has_runs, "{name}: {text}");
            assert_eq!(lines.contains(&updates), has_updates, "{name}: {text}");
        }
    }

    /// A checkout this binary cannot serve as it is (another contract) is never called
    /// current, after an add or when it was there already (omad-widget-plugin-3bcbh.16).
    #[test]
    fn the_install_headline_never_calls_an_outdated_checkout_current() {
        let outdated = PluginInfo {
            checkout: true,
            outdated: true,
            stale: Some(Stale::OmaddonsOlder),
            contract_min: Some("9.0".to_owned()),
            ..plugin(Some("0.3.0"))
        };
        // (name, dry run, installed, headline)
        let cases: [(&str, bool, Installed, &str); 3] = [
            (
                "real, added",
                false,
                Installed::Fresh,
                "installed the omaddons widget (a44.omaddons 0.3.0), but it is outdated",
            ),
            (
                "real, there already",
                false,
                Installed::Unchanged,
                "the omaddons widget (a44.omaddons 0.3.0) is installed, but outdated",
            ),
            (
                "dry run, there already",
                true,
                Installed::Unchanged,
                "the omaddons widget (a44.omaddons 0.3.0) is installed, but outdated",
            ),
        ];
        for (name, dry_run, installed, expected) in cases {
            let outcome = InstallOutcome {
                data: InstallData {
                    dry_run,
                    installed,
                    enabled: Enabled::Already,
                    section: SectionChoice::Right,
                    plugin: outdated.clone(),
                },
                repository: REPO.to_owned(),
                warnings: Vec::new(),
                notes: Vec::new(),
            };
            let mut out = Vec::new();
            outcome.render_human(&mut out, &Style::default()).unwrap();
            let text = String::from_utf8(out).unwrap();
            assert_eq!(text.lines().next(), Some(expected), "{name}: {text}");
        }
    }

    /// A widget already in any section of the bar is said to be there by Omarchy's own
    /// name for it (`centerBegin`, the one `omarchy bar move` takes), never by the
    /// section `--section` asked for, in `omarchy install` and `omarchy status` alike
    /// (omad-8c50i.30).
    #[test]
    fn a_placed_widget_is_named_in_its_section_by_omarchys_name() {
        for section in Section::ALL {
            let key = section.layout_key();
            let placed = PluginInfo {
                checkout: true,
                enabled: true,
                section: Some(section),
                ..plugin(Some("0.3.0"))
            };
            let outcome = InstallOutcome {
                data: InstallData {
                    dry_run: false,
                    installed: Installed::Unchanged,
                    enabled: Enabled::Already,
                    section: SectionChoice::Right,
                    plugin: placed.clone(),
                },
                repository: REPO.to_owned(),
                warnings: Vec::new(),
                notes: Vec::new(),
            };
            let mut out = Vec::new();
            outcome.render_human(&mut out, &Style::default()).unwrap();
            let text = String::from_utf8(out).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            assert!(
                lines.contains(&format!("  bar: already in the {key} section").as_str()),
                "{key}: {text}"
            );
            assert!(
                lines.contains(
                    &format!(
                        "  find it: the gamepad in the bar's {key} section; a click opens its panel"
                    )
                    .as_str()
                ),
                "{key}: {text}"
            );

            let status = StatusOutcome {
                data: StatusData {
                    omarchy: OmarchyInfo {
                        present: true,
                        shell_running: true,
                        validator: true,
                    },
                    plugin: placed,
                    validation: None,
                },
                commands: Vec::new(),
            };
            let mut out = Vec::new();
            status.render_human(&mut out, &Style::default()).unwrap();
            let text = String::from_utf8(out).unwrap();
            assert_eq!(
                text.lines().next(),
                Some(
                    format!(
                        "the omaddons widget (a44.omaddons 0.3.0): current, on the bar's {key} section"
                    )
                    .as_str()
                ),
                "{key}: {text}"
            );
            assert!(
                !text.contains("→ omaddons omarchy install"),
                "{key}: {text}"
            );
        }
    }
}
