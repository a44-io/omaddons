//! `omaddons omarchy install` (M3-D6, M3-D8, M3-D38, omad-widget-plugin-3bcbh.9): puts the
//! bar widget on this desktop through Omarchy's own plugin command, from the widget's
//! repository ([`WIDGET_REPOSITORY`], or `OMADDONS_WIDGET_REPO`), and places it on the
//! bar. omaddons never writes the widget's code: `omarchy plugin add` clones the reviewed
//! repository, and `omarchy plugin update` updates it.
//!
//! What the widget's folder, `<plugins>/a44.omaddons`, holds decides the rest:
//!
//! - nothing: `omarchy-plugin-add <url> --yes` adds it (installed `fresh`);
//! - a git checkout of the widget, or a symlink (a developer's own link): nothing under
//!   it is written (`unchanged`); it is placed on the bar if it is on none;
//! - a widget an older omaddons rendered, or the setup button that installed one (a
//!   checkout of the widget's id with no service): moved out first, because Omarchy
//!   refuses an id in use, then added (`replaced`), and a `widget` history line
//!   recorded. If the add fails the older widget is moved back, and nothing is recorded;
//! - anything else: refused, and never moved.
//!
//! Omarchy's add and `omarchy-bar put` need the desktop session's environment. A run that
//! would start either asks the shell first (`omarchy-shell shell ping`), dry runs too, and
//! when it does not answer refuses before anything is moved, cloned, recorded or rung
//! (`not_found`, `omarchy_shell_unreachable`, omad-widget-plugin-3bcbh.14). A tool that
//! fails after a ping that answered still warns, because the shell can exit meanwhile.
//!
//! Moving out works as `remove` does: owning an operation under an in-flight lock, one
//! rename under the global lock to a hidden `<plugins>/.a44.omaddons.old-<id>`, which
//! Omarchy's registry ignores, pruned after the add. Each moved-out folder's id has an
//! in-flight lock of its own, held until the folder is pruned or back: another install
//! running meanwhile prunes only what a dead run left, never a folder this run may still
//! move back. A widget a build before omad-o8g4 left in `<plugins>/omaddons` would claim
//! the id beside the new one, so it is moved out the same way.

use std::io::Read;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use super::context::Context as WidgetContext;
use super::{legacy, shell};
use crate::cli::Context;
use crate::engine::fence;
use crate::error::{Error, ErrorCode, Result, Suggestion, Warning};
use crate::fsx::{
    self, FsxError, GlobalLock, InflightLock, LockUse, Op, PruneReason, RenameMode, ScopeTable,
    WriteSession, Writer, failpoint, mutate,
};
use crate::limits::OMARCHY_SHELL_JSON_MAX_BYTES;
use crate::model::{TxId, TxKind};
use crate::state::history::{self, SettingEntry};
use crate::state::paths::Paths;

/// The widget's repository, which the Omarchy plugin marketplace reviews.
pub const WIDGET_REPOSITORY: &str = "https://github.com/a44-io/omaddons-omarchy.git";
/// The variable whose git URL or local path stands for [`WIDGET_REPOSITORY`]: a local
/// export, for development builds, tests and real-machine steps. Read by its literal
/// name, as every variable is (the registry's scan).
const WIDGET_REPO_ENV: &str = "OMADDONS_WIDGET_REPO";

/// A section of Omarchy's bar layout (`bar.layout` in its `shell.json`), every one
/// Omarchy's `omarchy-bar` accepts: `centerBegin` and `centerEnd` hang off the edges of
/// the center box (where Omarchy says to put a widget beside the clock), and `tray` is
/// the tray's drawer (omad-8c50i.30). On the wire in snake case (`center_begin`); in
/// words, by Omarchy's own name ([`Section::layout_key`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    Left,
    CenterBegin,
    Center,
    CenterEnd,
    Tray,
    Right,
}

impl Section {
    /// Every section, in the order `omarchy-bar`'s `validate_section` names them.
    pub const ALL: [Self; 6] = [
        Self::Left,
        Self::CenterBegin,
        Self::Center,
        Self::CenterEnd,
        Self::Tray,
        Self::Right,
    ];

    /// Its key in Omarchy's bar layout, which is also the name Omarchy's commands take
    /// (`omarchy bar move <id> --section centerBegin`) and the one the human output says.
    pub const fn layout_key(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::CenterBegin => "centerBegin",
            Self::Center => "center",
            Self::CenterEnd => "centerEnd",
            Self::Tray => "tray",
            Self::Right => "right",
        }
    }
}

/// Where `omarchy install --section` puts a widget on no section yet: the three it has
/// always offered. Moving a placed widget, to any section, is `omarchy bar move`'s job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema, clap::ValueEnum, Default)]
#[serde(rename_all = "lowercase")]
pub enum SectionChoice {
    Left,
    Center,
    #[default]
    Right,
}

impl From<SectionChoice> for Section {
    fn from(choice: SectionChoice) -> Self {
        match choice {
            SectionChoice::Left => Self::Left,
            SectionChoice::Center => Self::Center,
            SectionChoice::Right => Self::Right,
        }
    }
}

/// What the install did to the plugin folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Installed {
    /// There was none: Omarchy added the widget's repository.
    Fresh,
    /// A widget an older omaddons rendered, or its setup button, was moved out first.
    Replaced,
    /// The widget's checkout is there already; nothing under it was written.
    Unchanged,
}

/// What the install did about the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Enabled {
    /// Placed now.
    Yes,
    /// It was in a section of the bar already, and stays where it is.
    Already,
    /// `--no-enable`.
    Skipped,
    /// Omarchy's shell could not be told (`omarchy_shell_unreachable`).
    Failed,
}

/// The installed widget, as `omarchy install` reports it and `omarchy status` reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PluginInfo {
    pub installed: bool,
    pub path: PathBuf,
    pub id: String,
    /// The installed manifest's `version`; `null` when none is installed.
    pub version: Option<String>,
    /// The binary a widget an older omaddons rendered runs; `null` for the widget's
    /// checkout, which finds omaddons itself, and when none is installed.
    pub binary: Option<PathBuf>,
    /// It cannot serve this binary as it is: a widget an older omaddons rendered, or its
    /// setup button, which `omarchy install` replaces with the widget's checkout; or a
    /// checkout whose manifest's minimum contract is not this binary's (one side is to
    /// update, [`Stale`]).
    pub outdated: bool,
    /// It is in a section of the bar.
    pub enabled: bool,
    pub section: Option<Section>,
    /// It serves this run's `HOME` and XDG directories: a widget an older omaddons
    /// rendered by what its `Build.js` records; the checkout by what its desktop session
    /// says (`omarchy status` asks it), else taken to be this run's.
    pub context_matches: bool,
    /// The folder is a git checkout (the widget's repository, which Omarchy's plugin
    /// commands add and update), and the commit it holds when its `.git` says (a full
    /// hex id; `null` otherwise).
    pub checkout: bool,
    pub commit: Option<String>,
    /// Whose directories it serves is known: a rendered widget's `Build.js`, or the
    /// checkout's session answering (not on the wire).
    #[serde(skip)]
    pub context_known: bool,
    /// Why it is outdated (not on the wire).
    #[serde(skip)]
    pub stale: Option<Stale>,
    /// The checkout's manifest's `omaddons.contract_min`, as written (not on the wire).
    #[serde(skip)]
    pub contract_min: Option<String>,
}

/// Why an installed widget cannot serve this binary as it is, which says what fixes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stale {
    /// A widget an older omaddons rendered, or its setup button: `omarchy install`
    /// replaces it with the widget's checkout.
    Rendered,
    /// The checkout reads an older major of the contract than this binary speaks: Omarchy
    /// updates the widget (`omarchy plugin update`).
    WidgetOlder,
    /// The checkout needs a later contract than this binary speaks: omaddons is to be
    /// upgraded.
    OmaddonsOlder,
}

impl Stale {
    /// What fixes it: `omarchy install`, which replaces a render; in words, Omarchy's
    /// plugin update for a checkout older than this binary's contract, or an omaddons
    /// upgrade for one that needs a later contract. `omarchy status`, `status` and the
    /// install's own warning say it alike.
    pub fn fix(self) -> Suggestion {
        match self {
            Self::Rendered => Suggestion::command(["omaddons", "omarchy", "install"]),
            Self::WidgetOlder => Suggestion::text(
                "update the widget through Omarchy: omarchy plugin update a44.omaddons",
            ),
            Self::OmaddonsOlder => Suggestion::text(
                "upgrade omaddons to a build that speaks the contract the widget needs (with mise: mise upgrade github:a44-io/omaddons)",
            ),
        }
    }
}

/// What a checkout's manifest says of this binary: its `omaddons.contract_min` against
/// this binary's contract ([`crate::output::SCHEMA_VERSION`]). A manifest that names no
/// minimum, or none that reads as `M.N`, is taken to read this contract.
fn stale_checkout(manifest: &Value) -> Option<Stale> {
    let parse = |text: &str| -> Option<(u32, u32)> {
        let (major, minor) = text.split_once('.')?;
        Some((major.parse().ok()?, minor.parse().ok()?))
    };
    let wanted = manifest.get("omaddons")?.get("contract_min")?.as_str()?;
    let (want_major, want_minor) = parse(wanted)?;
    let (major, minor) = parse(crate::output::SCHEMA_VERSION)?;
    if want_major < major {
        Some(Stale::WidgetOlder)
    } else if want_major > major || want_minor > minor {
        Some(Stale::OmaddonsOlder)
    } else {
        None
    }
}

/// The commit a checkout at `dir` holds, from its `.git` files (no git run): `HEAD`'s
/// id, or the id its branch names, loose or packed. `None` when they cannot say.
fn head_commit(dir: &Path) -> Option<String> {
    let git = dir.join(".git");
    let read = |path: &Path| -> Option<String> {
        let file = std::fs::File::open(path).ok()?;
        let mut text = String::new();
        file.take(crate::limits::WIDGET_READBACK_MAX_BYTES)
            .read_to_string(&mut text)
            .ok()?;
        Some(text)
    };
    let hex =
        |s: &str| (s.len() == 40 || s.len() == 64) && s.bytes().all(|b| b.is_ascii_hexdigit());
    let head = read(&git.join("HEAD"))?;
    let head = head.trim();
    let Some(branch) = head.strip_prefix("ref: ") else {
        return hex(head).then(|| head.to_ascii_lowercase());
    };
    if branch
        .split('/')
        .any(|part| part.is_empty() || part == "..")
    {
        return None;
    }
    if let Some(loose) = read(&git.join(branch)) {
        let loose = loose.trim();
        return hex(loose).then(|| loose.to_ascii_lowercase());
    }
    read(&git.join("packed-refs"))?.lines().find_map(|line| {
        let (id, name) = line.split_once(' ')?;
        (name == branch && hex(id)).then(|| id.to_ascii_lowercase())
    })
}

/// What to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Put the widget on the bar unless it is there already.
    pub enable: bool,
    pub section: SectionChoice,
}

/// What happened.
#[derive(Debug, Clone)]
pub struct Report {
    pub installed: Installed,
    pub enabled: Enabled,
    pub plugin: PluginInfo,
    pub warnings: Vec<Warning>,
    /// The repository the widget is added from ([`WIDGET_REPOSITORY`], or
    /// `OMADDONS_WIDGET_REPO`), which a dry run names: before the clone, no version is
    /// known. For the human output only, never in the envelope.
    pub repository: String,
    /// `-v` notes: what Omarchy's add brought (its id, version and entry points).
    pub notes: Vec<String>,
}

/// What the widget's folder holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Folder {
    Absent,
    /// A git checkout of the widget: a `.git` and a manifest with a service.
    Checkout,
    /// A symlink, a developer's own link: never touched.
    Link,
    /// A widget an older omaddons rendered, or the setup button (a checkout with the
    /// widget's id and no service): moved out for the checkout.
    Older,
    /// Anything else: refused.
    Foreign,
}

/// What `dir`, the widget `id`'s folder, holds.
fn folder(dir: &Path, id: &str) -> Folder {
    let Ok(meta) = std::fs::symlink_metadata(dir) else {
        return Folder::Absent;
    };
    if meta.file_type().is_symlink() {
        return Folder::Link;
    }
    if !meta.is_dir() {
        return Folder::Foreign;
    }
    let manifest = legacy::installed_manifest(dir);
    let ours = manifest
        .as_ref()
        .and_then(|m| m.get("id"))
        .and_then(Value::as_str)
        == Some(id);
    let service = manifest
        .as_ref()
        .and_then(|m| m.get("entryPoints"))
        .and_then(|e| e.get("service"))
        .is_some();
    if std::fs::symlink_metadata(dir.join(".git")).is_ok() {
        return match (ours, service) {
            (_, true) => Folder::Checkout,
            (true, false) => Folder::Older,
            (false, false) => Folder::Foreign,
        };
    }
    if ours && legacy::is_rendered(dir) {
        Folder::Older
    } else {
        Folder::Foreign
    }
}

/// Installs the widget; see the module docs.
pub fn install(ctx: &Context, opts: Options) -> Result<Report> {
    let paths = Paths::from_env()?;
    require_omarchy(&paths)?;
    let id = paths.omarchy_plugin_id();
    let plugin_dir = paths.omarchy_plugin_dir();
    let state = folder(&plugin_dir, &id);
    if state == Folder::Foreign {
        return Err(foreign(&plugin_dir));
    }
    let current = matches!(state, Folder::Checkout | Folder::Link);
    let legacy = legacy_widget(&paths);
    let placed = placed_in(&paths, &id);
    let enabled_now = |placed: Option<Section>| match (opts.enable, placed) {
        (false, _) => Enabled::Skipped,
        (true, Some(_)) => Enabled::Already,
        (true, None) => Enabled::Yes,
    };
    let installed = match state {
        Folder::Absent => Installed::Fresh,
        Folder::Older => Installed::Replaced,
        _ => Installed::Unchanged,
    };
    let url = repository()?;
    if !current && ctx.offline {
        return Err(Error::new(
            ErrorCode::Offline,
            format!("offline: not adding the widget from {url}, which omarchy plugin add clones"),
            Suggestion::text("run without --offline and with OMADDONS_OFFLINE unset"),
        )
        .details(json!({ "reason": "plugin_add_offline" })));
    }
    // Omarchy's add (no checkout yet, or an older widget to replace) and the bar's put (a
    // widget on no section) need the session: asked first, so a run from outside it
    // changes nothing instead of stopping halfway.
    let adds = !current;
    let puts = opts.enable && placed.is_none();
    if (adds || puts) && !shell::ping() {
        return Err(shell_unreachable());
    }
    if ctx.dry_run || (current && legacy.is_none() && (!opts.enable || placed.is_some())) {
        let plugin = describe(&paths);
        return Ok(Report {
            installed,
            enabled: enabled_now(placed),
            warnings: outdated_checkout(&plugin).into_iter().collect(),
            plugin,
            repository: url,
            notes: Vec::new(),
        });
    }

    let mut warnings = Vec::new();
    let mut notes = Vec::new();
    let mut older = Vec::new();
    if state == Folder::Older {
        older.push(plugin_dir.clone());
    }
    older.extend(legacy);
    if !older.is_empty() || !current {
        replace(
            ctx,
            &paths,
            &older,
            (!current).then_some(url.as_str()),
            &mut warnings,
            &mut notes,
        )?;
        crate::state::doorbell::ring(&paths, ctx.command, ctx.actor);
        if current {
            // Only the legacy folder went: Omarchy's add, which rescans, did not run.
            shell::rescan();
        }
    }
    let placed = placed_in(&paths, &id);
    let enabled = match enabled_now(placed) {
        Enabled::Yes => match shell::put(&id, Section::from(opts.section).layout_key()) {
            shell::Placed::Yes => Enabled::Yes,
            shell::Placed::Unreachable(why) => {
                warnings.push(
                    Warning::new(
                        crate::error::WarningCode::OmarchyShellUnreachable,
                        format!(
                            "the widget is installed, but Omarchy's shell could not put it on the bar ({why}); run it from the desktop session"
                        ),
                    )
                    .with_fix(Suggestion::command(["omaddons", "omarchy", "install"])),
                );
                Enabled::Failed
            }
        },
        other => other,
    };
    let plugin = describe(&paths);
    warnings.extend(outdated_checkout(&plugin));
    Ok(Report {
        installed,
        enabled,
        plugin,
        warnings,
        repository: url,
        notes,
    })
}

/// `widget_outdated` for the widget's checkout (or a developer's link) that this binary
/// cannot serve as it is, its manifest's minimum contract another than this binary's: it
/// stays installed, and the warning names the side to update, as `omarchy status` does.
/// A render is replaced by the install itself, so it never gets one here.
fn outdated_checkout(plugin: &PluginInfo) -> Option<Warning> {
    let stale = plugin
        .stale
        .filter(|stale| matches!(stale, Stale::WidgetOlder | Stale::OmaddonsOlder))?;
    let wanted = plugin.contract_min.as_deref().unwrap_or("?");
    let speaks = crate::output::SCHEMA_VERSION;
    let side = if stale == Stale::OmaddonsOlder {
        "needs"
    } else {
        "reads"
    };
    Some(
        Warning::new(
            crate::error::WarningCode::WidgetOutdated,
            format!(
                "the widget is installed, but it {side} contract {wanted} and this omaddons speaks {speaks}, so it stays read-only"
            ),
        )
        .with_fix(stale.fix()),
    )
}

/// The repository to add: `OMADDONS_WIDGET_REPO` when set, else [`WIDGET_REPOSITORY`].
/// One that is empty or reads as an option is refused (`usage`) before anything runs.
fn repository() -> Result<String> {
    let Some(given) = std::env::var_os("OMADDONS_WIDGET_REPO") else {
        return Ok(WIDGET_REPOSITORY.to_owned());
    };
    match given.to_str() {
        Some(url) if !url.is_empty() && !url.starts_with('-') => Ok(url.to_owned()),
        _ => Err(Error::new(
            ErrorCode::Usage,
            format!("{WIDGET_REPO_ENV} is not a git URL or path"),
            Suggestion::text(format!(
                "set {WIDGET_REPO_ENV} to a git URL or a local path, or unset it to add {WIDGET_REPOSITORY}"
            )),
        )),
    }
}

/// Moves `older` out (one rename each under the global lock), then, when given, adds
/// the repository at `add` through Omarchy and records a `widget` history line; if the
/// add fails, the older widgets go back where they were and nothing is recorded. An add
/// that leaves no widget's checkout in its place fails too, whatever Omarchy's exit: what
/// it put there is not the widget, and is taken back out first (omad-widget-plugin-3bcbh.16).
/// With nothing to add (the checkout is there; only a legacy folder went), the history
/// line is recorded with the move.
fn replace(
    ctx: &Context,
    paths: &Paths,
    older: &[PathBuf],
    add: Option<&str>,
    warnings: &mut Vec<Warning>,
    notes: &mut Vec<String>,
) -> Result<()> {
    let op = TxId::new();
    let inflight = InflightLock::create(paths, &op)?;
    let scopes = fence::table(paths, &[], None)?;
    reclaim(paths, &scopes, &op);
    let parked = match park(ctx, paths, &scopes, older, &op, add.is_none(), warnings) {
        Ok(parked) => parked,
        Err(err) => {
            prune_own(&scopes, &[], &inflight, paths, &op);
            return Err(err);
        }
    };
    if let Some(url) = add {
        // An injected error stands for an add that failed before it cloned anything.
        let added = failpoint::hit(ADDING)
            .map_err(|err| err.to_string())
            .and_then(|()| shell::plugin_add(url));
        // What stands in the widget's place now, this run's add put there: the place was
        // empty, the older widgets moved out.
        let id = paths.omarchy_plugin_id();
        let dir = paths.omarchy_plugin_dir();
        let landed = folder(&dir, &id);
        let manifest = legacy::installed_manifest(&dir);
        match (added, landed) {
            // A tool that failed after moving the checkout into place (its rescan) added it.
            (Err(said), Folder::Checkout) => warnings.push(Warning::new(
                crate::error::WarningCode::OmarchyShellUnreachable,
                format!("the widget was added, but Omarchy's plugin add then failed ({said})"),
            )),
            // The widget's checkout, or a developer's link that appeared meanwhile (never
            // touched).
            (Ok(()), Folder::Checkout | Folder::Link) => {}
            (added, landed) => {
                // Not the widget: taken back out (a link aside), and the older widgets back.
                let taken = matches!(landed, Folder::Older | Folder::Foreign)
                    .then(|| take_out(ctx, paths, &scopes, &op));
                let back = unpark(ctx, paths, &scopes, &parked);
                // Omarchy's add rescanned with the older widgets moved out, and loaded what
                // it added: the shell looks again.
                if added.is_ok() || taken.is_some() {
                    shell::rescan();
                }
                release(&scopes, paths, parked.iter().map(|p| &p.lock));
                let leftovers: Vec<PathBuf> = taken
                    .iter()
                    .filter_map(|t| t.as_ref().ok())
                    .cloned()
                    .collect();
                prune_own(&scopes, &leftovers, &inflight, paths, &op);
                if let Some(Err(err)) = taken {
                    return Err(err);
                }
                back?;
                return Err(match (added, landed) {
                    (Err(said), Folder::Absent | Folder::Link) => add_failed(url, &said),
                    // Omarchy added it, but under another id: it is not the widget.
                    (_, Folder::Absent) => not_widget(url, &id, None),
                    _ => not_widget(url, &id, manifest.as_ref()),
                });
            }
        }
        notes.push(brought(&dir, manifest.as_ref()));
        if let Err(err) = record(ctx, paths, &scopes, &op, warnings) {
            release(&scopes, paths, parked.iter().map(|p| &p.lock));
            prune_own(&scopes, &[], &inflight, paths, &op);
            return Err(err);
        }
    }
    // The folders first, while their locks still say a live run owns them.
    let leftovers: Vec<PathBuf> = parked.iter().map(|p| p.to.clone()).collect();
    prune_own(&scopes, &leftovers, &inflight, paths, &op);
    release(&scopes, paths, parked.iter().map(|p| &p.lock));
    Ok(())
}

/// Debug-only failpoint (DEC-7): between moving the older widgets out and Omarchy's
/// add, for the two-installs test.
const ADDING: &str = "omarchy.adding";

/// An older widget moved out: where it was, the hidden name it is parked under, and the
/// in-flight lock of that name's id, held for as long as the folder may be moved back.
/// Another run's [`reclaim`] leaves a parked folder whose lock is held; without one the
/// folder reads as a dead run's leftover and is pruned while this run's add still runs.
struct Parked {
    from: PathBuf,
    to: PathBuf,
    lock: InflightLock,
}

/// Renames each of `older` to a hidden `.old-<id>` name under the global lock, each id
/// its own, with its in-flight lock taken before the rename, recording the history line
/// there too when `record_now`. A failed rename moves back those already parked.
fn park(
    ctx: &Context,
    paths: &Paths,
    scopes: &ScopeTable,
    older: &[PathBuf],
    op: &TxId,
    record_now: bool,
    warnings: &mut Vec<Warning>,
) -> Result<Vec<Parked>> {
    let guard = GlobalLock::acquire(paths, ctx.command)?;
    {
        use crate::engine::journal::{no_saved_variables, recover_under};
        ctx.notes.warn_all(&recover_under(
            &guard,
            paths,
            &no_saved_variables,
            ctx.command,
            ctx.actor,
        ));
    }
    let mut s = WriteSession::untracked(Writer::Omarchy, scopes, ctx.command);
    let mut parked: Vec<Parked> = Vec::new();
    // The error, and the lock of the folder it stopped at when that one was taken.
    let mut failed: Option<(Error, Option<InflightLock>)> = None;
    for dir in older {
        let id = TxId::new();
        let lock = match InflightLock::create(paths, &id) {
            Ok(lock) => lock,
            Err(err) => {
                failed = Some((err, None));
                break;
            }
        };
        let to = paths.omarchy_old(&id);
        if let Err(err) = rename_onto_absent(&mut s, dir, &to) {
            failed = Some((err, Some(lock)));
            break;
        }
        parked.push(Parked {
            from: dir.clone(),
            to,
            lock,
        });
    }
    if let Some((err, unused)) = failed {
        for p in parked.iter().rev() {
            let _ = rename_onto_absent(&mut s, &p.to, &p.from);
        }
        drop(s);
        drop(guard);
        release(scopes, paths, parked.iter().map(|p| &p.lock).chain(&unused));
        return Err(err);
    }
    if record_now {
        history_line(ctx, paths, &mut s, op, warnings);
    }
    drop(s);
    drop(guard);
    Ok(parked)
}

/// Moves parked widgets back where they were, under the global lock, unless something
/// took a place since.
fn unpark(ctx: &Context, paths: &Paths, scopes: &ScopeTable, parked: &[Parked]) -> Result<()> {
    let guard = GlobalLock::acquire(paths, ctx.command)?;
    let mut s = WriteSession::untracked(Writer::Omarchy, scopes, ctx.command);
    for p in parked.iter().rev() {
        if std::fs::symlink_metadata(&p.from).is_err() {
            rename_onto_absent(&mut s, &p.to, &p.from)?;
        }
    }
    drop(s);
    drop(guard);
    Ok(())
}

/// Prunes the in-flight lock files of parked folders, each under its own lock, once the
/// folders are back, pruned, or left for the next install to reclaim. Best effort, as
/// [`prune_own`]: the next install reclaims a lock file with its folder.
fn release<'a>(
    scopes: &ScopeTable,
    paths: &Paths,
    locks: impl IntoIterator<Item = &'a InflightLock>,
) {
    for lock in locks {
        let _ = fsx::prune(
            scopes,
            PruneReason::PostCommitCleanup,
            &[paths.inflight_lock(&lock.tx())],
            LockUse::Own(lock),
        );
    }
}

/// The `widget` history line, under the global lock.
fn record(
    ctx: &Context,
    paths: &Paths,
    scopes: &ScopeTable,
    op: &TxId,
    warnings: &mut Vec<Warning>,
) -> Result<()> {
    let guard = GlobalLock::acquire(paths, ctx.command)?;
    let mut s = WriteSession::untracked(Writer::Omarchy, scopes, ctx.command);
    history_line(ctx, paths, &mut s, op, warnings);
    drop(s);
    drop(guard);
    Ok(())
}

fn history_line(
    ctx: &Context,
    paths: &Paths,
    s: &mut WriteSession<'_>,
    op: &TxId,
    warnings: &mut Vec<Warning>,
) {
    let mut entry = SettingEntry::now(
        TxKind::Widget,
        None,
        ctx.actor,
        ctx.reason.clone(),
        ctx.argv.clone(),
    );
    entry.tx = *op;
    if let Some(warning) = history::record_setting(s, paths, &entry) {
        warnings.push(warning);
    }
}

/// `omarchy plugin add` failed, and the older widget, if any, is back.
fn add_failed(url: &str, said: &str) -> Error {
    Error::new(
        ErrorCode::DownloadFailed,
        format!("Omarchy could not add the widget from {url}: {said}"),
        Suggestion::command(["omaddons", "omarchy", "install"]),
    )
    .details(json!({ "reason": "plugin_add_failed", "url": url, "said": said }))
}

/// Takes what this run's add put in the widget's place back out: one rename under the
/// global lock to the run's own hidden name, which its in-flight lock keeps from another
/// install's reclaim until [`prune_own`] prunes it.
fn take_out(ctx: &Context, paths: &Paths, scopes: &ScopeTable, op: &TxId) -> Result<PathBuf> {
    let guard = GlobalLock::acquire(paths, ctx.command)?;
    let mut s = WriteSession::untracked(Writer::Omarchy, scopes, ctx.command);
    let to = paths.omarchy_old(op);
    let moved = rename_onto_absent(&mut s, &paths.omarchy_plugin_dir(), &to);
    drop(s);
    drop(guard);
    moved.map(|()| to)
}

/// Omarchy's add put no widget's checkout in the widget's place, and exited 0: the
/// repository holds a plugin of the widget's id that is not the widget (no service: the
/// retired setup button, say), which was taken back out, or, with no `manifest`, a plugin
/// of another id, which Omarchy added under that id, and which stays. Any older widget is
/// back. `download_failed` as an add that fails, with what the manifest names.
fn not_widget(url: &str, id: &str, manifest: Option<&Value>) -> Error {
    let field = |key: &str| manifest.and_then(|m| m.get(key)).and_then(Value::as_str);
    let mut details = serde_json::Map::new();
    details.insert("reason".to_owned(), json!("plugin_not_widget"));
    details.insert("url".to_owned(), json!(url));
    if let Some(plugin) = field("id") {
        details.insert("plugin".to_owned(), json!(plugin));
    }
    if let Some(version) = field("version") {
        details.insert("version".to_owned(), json!(version));
    }
    let message = if let Some(manifest) = manifest {
        let entry_points: Vec<&str> = manifest
            .get("entryPoints")
            .and_then(Value::as_object)
            .map(|points| points.keys().map(String::as_str).collect())
            .unwrap_or_default();
        details.insert("entry_points".to_owned(), json!(entry_points));
        let what = match (field("id"), field("version")) {
            (Some(plugin), Some(version)) => format!("{plugin} {version}"),
            (Some(plugin), None) => plugin.to_owned(),
            _ => "a plugin".to_owned(),
        };
        format!(
            "the repository at {url} holds {what}, which is not the omaddons widget (it has no service), so it was taken back out"
        )
    } else {
        format!(
            "Omarchy added the plugin at {url}, but not as {id}: that repository holds another plugin, which Omarchy keeps under its own id"
        )
    };
    Error::new(
        ErrorCode::DownloadFailed,
        message,
        Suggestion::text(format!(
            "point {WIDGET_REPO_ENV} at a repository that holds the omaddons widget (its manifest has a service), then install again"
        )),
    )
    .details(Value::Object(details))
}

/// The `-v` note of what Omarchy's add brought into `dir`.
fn brought(dir: &Path, manifest: Option<&Value>) -> String {
    let field = |key: &str| {
        manifest
            .and_then(|m| m.get(key))
            .and_then(Value::as_str)
            .unwrap_or("?")
    };
    let entry_points: Vec<&str> = manifest
        .and_then(|m| m.get("entryPoints"))
        .and_then(Value::as_object)
        .map(|points| points.keys().map(String::as_str).collect())
        .unwrap_or_default();
    format!(
        "Omarchy's add brought {} {} into {}, entry points: {}",
        field("id"),
        field("version"),
        dir.display(),
        if entry_points.is_empty() {
            "none".to_owned()
        } else {
            entry_points.join(", ")
        }
    )
}

/// Omarchy's shell does not answer the ping, so its add and the bar's put would fail:
/// a shell outside the desktop session (SSH, a cron job) or not running.
fn shell_unreachable() -> Error {
    Error::new(
        ErrorCode::NotFound,
        "Omarchy's shell does not answer from here, so the widget cannot be added or placed",
        Suggestion::text("run it from a terminal in the desktop session"),
    )
    .details(json!({ "reason": "omarchy_shell_unreachable" }))
}

/// The widget's folder holds something omaddons did not install.
fn foreign(dir: &Path) -> Error {
    Error::new(
        ErrorCode::FileExists,
        format!(
            "{} holds a plugin that is neither the widget's checkout nor one omaddons rendered, so it is left alone",
            dir.display()
        ),
        Suggestion::text(
            "remove that plugin with Omarchy's plugin remove, or move the folder aside, then install again",
        ),
    )
    .details(json!({ "reason": "plugin_folder_foreign", "file": dir }))
}

/// The widget a build before omad-o8g4 installed in `<plugins>/omaddons`: that folder
/// when it is a real directory whose manifest has this widget's id. A folder there with
/// another id is another plugin's, and a symlink is a developer's own link: neither is
/// touched.
pub(super) fn legacy_widget(paths: &Paths) -> Option<PathBuf> {
    let dir = paths.omarchy_legacy_plugin_dir();
    if !std::fs::symlink_metadata(&dir).is_ok_and(|meta| meta.is_dir()) {
        return None;
    }
    let manifest = legacy::installed_manifest(&dir)?;
    let id = manifest.get("id")?.as_str()?;
    (id == paths.omarchy_plugin_id()).then_some(dir)
}

/// Renames `from` to `to`, which must not exist: `RENAME_NOREPLACE`, or, on a filesystem
/// without renameat2 flags, a plain rename once `to` is confirmed absent (under the
/// global lock, and every name here is this widget's own, so nothing can appear there).
pub(super) fn rename_onto_absent(s: &mut WriteSession<'_>, from: &Path, to: &Path) -> Result<()> {
    let rename = |mode| Op::Rename { to, mode };
    match mutate(s, from, rename(RenameMode::NoReplace)) {
        Ok(_) => Ok(()),
        Err(FsxError::Unsupported) if std::fs::symlink_metadata(to).is_err() => {
            mutate(s, from, rename(RenameMode::Replace))?;
            Ok(())
        }
        Err(err) => Err(err.into()),
    }
}

/// Prunes what this run leaves (the widgets it moved out) and its in-flight lock file,
/// then drops the lock. Best effort: the next install reclaims.
pub(super) fn prune_own(
    scopes: &ScopeTable,
    leftovers: &[PathBuf],
    inflight: &InflightLock,
    paths: &Paths,
    op: &TxId,
) {
    let leftovers: Vec<PathBuf> = leftovers.iter().filter(|p| p.exists()).cloned().collect();
    if !leftovers.is_empty() {
        let _ = fsx::prune(
            scopes,
            PruneReason::WidgetStage,
            &leftovers,
            LockUse::Acquire,
        );
    }
    let _ = fsx::prune(
        scopes,
        PruneReason::PostCommitCleanup,
        &[paths.inflight_lock(op)],
        LockUse::Own(inflight),
    );
}

/// Prunes the stages (an older omaddons rendered into them) and moved-out widgets of
/// runs whose process is gone (their in-flight lock free or missing), with their lock
/// files. A live one is never touched, whatever its age.
pub(super) fn reclaim(paths: &Paths, scopes: &ScopeTable, own: &TxId) {
    let Ok(entries) = std::fs::read_dir(paths.omarchy_plugins_dir()) else {
        return;
    };
    let mut victims = Vec::new();
    let mut locks = Vec::new();
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some(op) = paths
            .omarchy_stage_op(&name)
            .or_else(|| paths.omarchy_old_op(&name))
        else {
            continue;
        };
        if op == *own || InflightLock::is_live(paths, &op).unwrap_or(true) {
            continue;
        }
        victims.push(entry.path());
        locks.push(paths.inflight_lock(&op));
    }
    if !victims.is_empty() {
        let _ = fsx::prune(scopes, PruneReason::WidgetStage, &victims, LockUse::Acquire);
    }
    locks.retain(|lock| lock.exists());
    if !locks.is_empty() {
        let _ = fsx::prune(
            scopes,
            PruneReason::PostCommitCleanup,
            &locks,
            LockUse::Acquire,
        );
    }
}

/// The section of Omarchy's bar layout that holds the widget `id`, read from
/// `shell.json` (bounded); `None` when it is in none, or the file cannot be read.
pub fn placed_in(paths: &Paths, id: &str) -> Option<Section> {
    layout_entry(paths, id).map(|(section, _)| section)
}

/// The widget's entry in Omarchy's bar layout (`{"id": …}` and its inline settings, or
/// a bare id) and its section, as [`placed_in`] reads them. Every section Omarchy has is
/// read ([`Section::ALL`]); a key it may add later reads as no section.
pub fn layout_entry(paths: &Paths, id: &str) -> Option<(Section, Value)> {
    let file = std::fs::File::open(paths.omarchy_shell_json()).ok()?;
    let mut bytes = Vec::new();
    file.take(OMARCHY_SHELL_JSON_MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > OMARCHY_SHELL_JSON_MAX_BYTES {
        return None;
    }
    let config: Value = serde_json::from_slice(&bytes).ok()?;
    let layout = config.get("bar")?.get("layout")?;
    Section::ALL.into_iter().find_map(|section| {
        let entries = layout.get(section.layout_key())?.as_array()?;
        entries
            .iter()
            .find(|entry| {
                entry.as_str() == Some(id) || entry.get("id").and_then(Value::as_str) == Some(id)
            })
            .map(|entry| (section, entry.clone()))
    })
}

/// The installed widget as this run sees it. File reads only, all bounded, and no
/// subprocess: `status` reads it on every call (E4). A widget an older omaddons rendered
/// is outdated (`omarchy install` replaces it), and its `Build.js` says which binary it
/// runs and whose directories it serves. The widget's checkout finds omaddons itself in
/// its desktop session, so its files say neither (omad-widget-plugin-3bcbh.10 gives
/// `status` the rest).
pub fn describe(paths: &Paths) -> PluginInfo {
    let dir = paths.omarchy_plugin_dir();
    let id = paths.omarchy_plugin_id();
    let manifest = legacy::installed_manifest(&dir);
    let installed = manifest.is_some();
    let context = legacy::installed_context(&dir);
    let section = placed_in(paths, &id);
    let shape = folder(&dir, &id);
    let checkout = installed && shape == Folder::Checkout;
    let stale = match (installed, shape) {
        (false, _) => None,
        (true, Folder::Older) => Some(Stale::Rendered),
        (true, Folder::Checkout | Folder::Link) => manifest.as_ref().and_then(stale_checkout),
        (true, _) => None,
    };
    PluginInfo {
        installed,
        version: manifest
            .as_ref()
            .and_then(|m| m.get("version"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        binary: legacy::installed_binary(&dir),
        outdated: stale.is_some(),
        enabled: section.is_some(),
        section,
        context_matches: installed
            && (!legacy::is_rendered(&dir) || context == Some(WidgetContext::of(paths))),
        commit: if checkout { head_commit(&dir) } else { None },
        checkout,
        context_known: installed && context.is_some(),
        stale,
        contract_min: manifest
            .as_ref()
            .and_then(|m| m.get("omaddons")?.get("contract_min")?.as_str())
            .map(str::to_owned),
        path: dir,
        id,
    }
}

/// Omarchy is here: its config dir, and its shell (`omarchy-shell` on `PATH`, or
/// `$OMARCHY_PATH/shell`).
pub fn present(paths: &Paths) -> bool {
    let shell_installed = shell::on_path(shell::SHELL)
        || std::env::var_os("OMARCHY_PATH")
            .is_some_and(|root| Path::new(&root).join("shell").is_dir());
    paths.omarchy_config_dir().is_dir() && shell_installed
}

/// [`present`], or `not_found` (`omarchy_missing`).
fn require_omarchy(paths: &Paths) -> Result<()> {
    if present(paths) {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::NotFound,
        "Omarchy is not installed here, so there is no bar for the widget",
        Suggestion::text(
            "this needs the Omarchy desktop (omarchy.org); everything else works without it",
        ),
    )
    .details(json!({ "reason": "omarchy_missing" })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(root: &Path) -> Paths {
        Paths::with_roots(
            root.join("home"),
            root.join("config"),
            root.join("state"),
            root.join("cache"),
        )
    }

    fn shell_json(paths: &Paths, bytes: &[u8]) {
        std::fs::create_dir_all(paths.omarchy_config_dir()).unwrap();
        std::fs::write(paths.omarchy_shell_json(), bytes).unwrap();
    }

    /// Both entry shapes count, in any section; anything unreadable, malformed or past
    /// the bound is "not placed".
    #[test]
    fn the_bar_layout_says_where_the_widget_is() {
        let dir = tempfile::tempdir().unwrap();
        let p = paths(dir.path());
        let id = "a44.omaddons";
        assert_eq!(placed_in(&p, id), None);
        shell_json(
            &p,
            br#"{"bar":{"layout":{"left":[{"id":"omarchy.menu"}],"center":[{"id":"a44.omaddons"}],"right":[]}}}"#,
        );
        assert_eq!(placed_in(&p, id), Some(Section::Center));
        assert_eq!(placed_in(&p, "a44.omaddons-checkpoint"), None);
        shell_json(
            &p,
            br#"{"bar":{"layout":{"right":["omarchy.clock","a44.omaddons"]}}}"#,
        );
        assert_eq!(placed_in(&p, id), Some(Section::Right));
        // Every section Omarchy has counts, by its layout key, in both entry shapes, with
        // other widgets around it (omad-8c50i.30: centerBegin, centerEnd and the tray's
        // drawer were "not on the bar").
        for section in Section::ALL {
            let key = section.layout_key();
            for entry in [
                format!(r#""{id}""#),
                format!(r#"{{"id":"{id}","binary":""}}"#),
            ] {
                shell_json(
                    &p,
                    format!(
                        r#"{{"bar":{{"layout":{{"left":["omarchy.menu"],"center":["omarchy.clock"],"{key}":["omarchy.weather",{entry}]}}}}}}"#
                    )
                    .as_bytes(),
                );
                let found = layout_entry(&p, id);
                assert_eq!(
                    found.as_ref().map(|(s, _)| *s),
                    Some(section),
                    "{key} {entry}"
                );
                let expected: Value = serde_json::from_str(&entry).unwrap();
                assert_eq!(found.map(|(_, e)| e), Some(expected), "{key} {entry}");
            }
        }
        // A layout holding every section but not the widget, and a key Omarchy has not got.
        shell_json(
            &p,
            br#"{"bar":{"layout":{"left":[],"centerBegin":["omarchy.weather"],"center":["omarchy.clock"],"centerEnd":[],"tray":["omarchy.bluetooth"],"right":["omarchy.tray"],"middle":["a44.omaddons"]}}}"#,
        );
        assert_eq!(layout_entry(&p, id), None);
        for refused in [
            &b"{not json"[..],
            br#"{"bar":{}}"#,
            br#"{"bar":{"layout":{"right":"a44.omaddons"}}}"#,
            br#"{"layout":{"right":["a44.omaddons"]}}"#,
        ] {
            shell_json(&p, refused);
            assert_eq!(
                placed_in(&p, id),
                None,
                "{}",
                String::from_utf8_lossy(refused)
            );
        }
        let mut big = br#"{"bar":{"layout":{"right":["a44.omaddons"]}},"pad":""#.to_vec();
        big.resize(usize::try_from(OMARCHY_SHELL_JSON_MAX_BYTES).unwrap(), b' ');
        big.extend_from_slice(br#""}"#);
        shell_json(&p, &big);
        assert_eq!(placed_in(&p, id), None);
    }

    /// What the folder holds: a checkout of the widget, the setup button, a render, a
    /// link, nothing, or another plugin's files.
    #[test]
    fn the_folder_says_what_install_does() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("a44.omaddons");
        let id = "a44.omaddons";
        let manifest = |text: &str| {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("manifest.json"), text).unwrap();
        };
        assert_eq!(folder(&dir, id), Folder::Absent);
        // The widget's checkout: a service, a .git.
        manifest(
            r#"{"id":"a44.omaddons","entryPoints":{"service":"Service.qml","barWidget":"BarWidget.qml"}}"#,
        );
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        assert_eq!(folder(&dir, id), Folder::Checkout);
        // The setup button: a checkout of the same id with a bar widget only.
        manifest(r#"{"id":"a44.omaddons","entryPoints":{"barWidget":"BarWidget.qml"}}"#);
        assert_eq!(folder(&dir, id), Folder::Older);
        // Another plugin's checkout with no service, in this folder: never moved.
        manifest(r#"{"id":"someone.else","entryPoints":{"barWidget":"BarWidget.qml"}}"#);
        assert_eq!(folder(&dir, id), Folder::Foreign);
        // Files copied by hand, no .git and no Build.js: never moved either.
        std::fs::remove_dir_all(dir.join(".git")).unwrap();
        manifest(r#"{"id":"a44.omaddons","entryPoints":{"service":"Service.qml"}}"#);
        assert_eq!(folder(&dir, id), Folder::Foreign);
        // A render: its service in a code folder beside a Build.js.
        manifest(
            r#"{"id":"a44.omaddons","entryPoints":{"service":"r-0123456789abcdef/Service.qml"}}"#,
        );
        std::fs::create_dir_all(dir.join("r-0123456789abcdef")).unwrap();
        std::fs::write(
            dir.join("r-0123456789abcdef/Build.js"),
            "var BINARY = \"/o\"\n",
        )
        .unwrap();
        assert_eq!(folder(&dir, id), Folder::Older);
        // A symlink is a developer's own link, whatever it points at.
        let link = root.path().join("linked");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert_eq!(folder(&link, id), Folder::Link);
        // A plain file is no plugin.
        let file = root.path().join("file");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(folder(&file, id), Folder::Foreign);
    }

    /// A checkout's minimum contract against this binary's (1.2 here): an older major is
    /// the widget behind, a later contract omaddons behind; any 1.x minimum up to this
    /// one reads, and a missing or unreadable one is taken to read.
    #[test]
    fn a_checkouts_minimum_contract_says_which_side_is_behind() {
        let with = |min: Value| json!({ "omaddons": { "contract_min": min } });
        let (major, minor) = crate::output::SCHEMA_VERSION.split_once('.').unwrap();
        let (major, minor): (u32, u32) = (major.parse().unwrap(), minor.parse().unwrap());
        assert_eq!(
            stale_checkout(&with(json!(format!("{major}.{minor}")))),
            None
        );
        assert_eq!(stale_checkout(&with(json!(format!("{major}.0")))), None);
        assert_eq!(
            stale_checkout(&with(json!(format!("{major}.{}", minor + 1)))),
            Some(Stale::OmaddonsOlder)
        );
        assert_eq!(
            stale_checkout(&with(json!(format!("{}.0", major + 1)))),
            Some(Stale::OmaddonsOlder)
        );
        assert_eq!(
            stale_checkout(&with(json!(format!("{}.9", major - 1)))),
            Some(Stale::WidgetOlder)
        );
        for unread in [json!("1"), json!("one.two"), json!(1.2), json!(null)] {
            assert_eq!(stale_checkout(&with(unread.clone())), None, "{unread}");
        }
        assert_eq!(stale_checkout(&json!({"id": "a44.omaddons"})), None);
    }

    /// The commit a checkout holds, from its `.git` files alone: a detached `HEAD`, a
    /// branch's loose ref, or its packed one; nothing for a ref that escapes `.git` or an
    /// id that is not one.
    #[test]
    fn a_checkouts_commit_is_read_from_its_git_files() {
        let dir = tempfile::tempdir().unwrap();
        let git = dir.path().join(".git");
        std::fs::create_dir_all(git.join("refs/heads")).unwrap();
        let id = "0123456789abcdef0123456789abcdef01234567";
        let other = "89abcdef0123456789abcdef0123456789abcdef";
        assert_eq!(head_commit(dir.path()), None, "no HEAD");
        std::fs::write(git.join("HEAD"), format!("{}\n", id.to_uppercase())).unwrap();
        assert_eq!(head_commit(dir.path()).as_deref(), Some(id), "detached");
        std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(head_commit(dir.path()), None, "a branch with no ref");
        std::fs::write(
            git.join("packed-refs"),
            format!("# pack-refs with: peeled\n{other} refs/heads/other\n{id} refs/heads/main\n"),
        )
        .unwrap();
        assert_eq!(head_commit(dir.path()).as_deref(), Some(id), "packed");
        std::fs::write(git.join("refs/heads/main"), format!("{other}\n")).unwrap();
        assert_eq!(
            head_commit(dir.path()).as_deref(),
            Some(other),
            "loose wins"
        );
        std::fs::write(git.join("refs/heads/main"), "not an id\n").unwrap();
        assert_eq!(head_commit(dir.path()), None, "not an id");
        std::fs::write(git.join("HEAD"), "ref: refs/../../escape\n").unwrap();
        assert_eq!(head_commit(dir.path()), None, "escapes .git");
    }
}
