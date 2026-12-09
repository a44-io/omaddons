//! `ignore` and `unignore`: the unmanaged addons a player leaves alone for good, one
//! list per client in config.toml (`[targets.<id or key>] ignore`, omad-take-over-
//! follow-ups-hh9z7.2).
//!
//! A take-over never offers an addon any of whose folders the list names: `status` does
//! not count it adoptable, `adopt`'s report lists it as left alone, `adopt --apply`
//! leaves it, and only naming one of its folders adopts it. The unit is the addon: one
//! folder named records every unmanaged folder of the addon a take-over would make of it,
//! as `status` groups them offline, so `MyAddon_Options` is never adopted without
//! `MyAddon`. The list is a standing choice a person may edit by hand, so it lives in
//! config.toml, written the way `config set` writes it. No transaction and no undo:
//! `unignore` is the way back.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::json;

use super::config::{read_text, write_text};
use super::outcome::TargetRef;
use super::status::unmanaged_groups;
use super::world::World;
use crate::cli::Context;
use crate::discover::DiscoveredTarget;
use crate::discover::registry::{resolve_one_in, with_target};
use crate::error::{Error, ErrorCode, Result, Suggestion};
use crate::fsx::GlobalLock;
use crate::inventory::{Depth, FolderClass, Inventory, inventory_shared};
use crate::model::FolderName;
use crate::output::{Outcome, Style};
use crate::resolve::catalog::FolderRefs;
use crate::state::config::{Config, key_name, set_value};
use crate::state::paths::Paths;

/// `ignore`'s arguments.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct IgnoreArgs {
    /// Unmanaged folders whose addons take-overs never offer again
    ///
    /// Each records every folder of its addon. With none, lists each client's.
    #[arg(value_name = "FOLDER")]
    pub folders: Vec<String>,
}

/// `unignore`'s arguments.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct UnignoreArgs {
    /// Folders whose addons take-overs offer again
    ///
    /// Each removes every folder of its addon from the list.
    #[arg(value_name = "FOLDER", required = true)]
    pub folders: Vec<String>,
}

/// What `ignore` and `unignore` did, or with no folder, what each client leaves alone.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct IgnoreData {
    pub dry_run: bool,
    /// By id: each client a folder named is on, or with no folder, every client
    /// selected.
    pub targets: Vec<IgnoreTarget>,
}

/// One client's list, and what the command did to it.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct IgnoreTarget {
    pub target: TargetRef,
    /// Folders the command added to the list (in a dry run, would add), in the order
    /// named, each addon's folders by key.
    pub added: Vec<IgnoreChange>,
    /// Folders `unignore` removed from it (in a dry run, would remove).
    pub removed: Vec<IgnoreChange>,
    /// Folders already as asked: on the list for `ignore`, off it for `unignore`.
    pub unchanged: Vec<IgnoreChange>,
    /// The list as the command leaves it, in the file's order.
    pub entries: Vec<IgnoreEntry>,
}

/// A folder the command recorded, removed or found as asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct IgnoreChange {
    pub folder: FolderName,
    /// The folder named on the command line whose addon this folder is in: the
    /// addon it came with.
    pub named: String,
}

/// One entry of a client's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct IgnoreEntry {
    pub folder: FolderName,
    /// The client's AddOns holds an unmanaged folder of this name (ignoring case).
    /// `false` for one deleted, renamed or since managed: the entry then does nothing,
    /// and stays until `unignore` removes it.
    pub present: bool,
}

/// What the command does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Ignore,
    Unignore,
}

/// `ignore [FOLDER]...`.
pub fn ignore(ctx: &Context, args: &IgnoreArgs) -> Result<IgnoreOutcome> {
    if args.folders.is_empty() {
        return list(ctx);
    }
    change(ctx, &args.folders, Mode::Ignore)
}

/// `unignore FOLDER...`.
pub fn unignore(ctx: &Context, args: &UnignoreArgs) -> Result<IgnoreOutcome> {
    change(ctx, &args.folders, Mode::Unignore)
}

/// Bare `ignore`: every selected client's list, each entry marked when its folder is
/// not there.
fn list(ctx: &Context) -> Result<IgnoreOutcome> {
    let world = World::load(ctx)?;
    let records = world.records()?;
    let mut targets = Vec::new();
    for d in world.select_many(ctx)? {
        let inv = read(&world, &records, d)?;
        let listed = listed(&world.config, d);
        targets.push(IgnoreTarget {
            target: target_ref(d),
            added: Vec::new(),
            removed: Vec::new(),
            unchanged: Vec::new(),
            entries: entries(&listed, &inv),
        });
    }
    Ok(done(
        "ignore",
        IgnoreData {
            dry_run: ctx.dry_run,
            targets,
        },
    ))
}

/// `ignore` or `unignore` of `names`: each folder's addon recorded on, or removed from,
/// the list of the client it is on. Every name is checked before anything is written:
/// one refused records nothing.
fn change(ctx: &Context, names: &[String], mode: Mode) -> Result<IgnoreOutcome> {
    let command = match mode {
        Mode::Ignore => "ignore",
        Mode::Unignore => "unignore",
    };
    let folders: Vec<FolderName> = names
        .iter()
        .map(|name| {
            FolderName::new(name).map_err(|why| {
                Error::new(
                    ErrorCode::Usage,
                    format!("{name:?} cannot be an AddOns folder: {why}"),
                    Suggestion::command(["omaddons", "list", "--unmanaged"]),
                )
            })
        })
        .collect::<Result<_>>()?;
    let world = World::load(ctx)?;
    let records = world.records()?;
    let refs = FolderRefs::load(&world.paths).0;

    // Each folder's client, then what it brings in: its addon's folders.
    let mut by_target: BTreeMap<String, Work<'_>> = BTreeMap::new();
    for (name, folder) in names.iter().zip(&folders) {
        let d = target_of(ctx, &world, folder, mode)?;
        let work = match by_target.entry(d.target.id.clone()) {
            std::collections::btree_map::Entry::Occupied(slot) => slot.into_mut(),
            std::collections::btree_map::Entry::Vacant(slot) => {
                let inv = read(&world, &records, d)?;
                let record = records.get(&d.target.id);
                let groups = if inv.counts.unmanaged > 0 {
                    unmanaged_groups(&inv, &d.target, record, &refs)
                        .into_iter()
                        .map(|g| g.folders.into_values().collect::<Vec<_>>())
                        .collect()
                } else {
                    Vec::new()
                };
                slot.insert(Work {
                    discovered: d,
                    inv,
                    groups,
                    asked: Vec::new(),
                })
            }
        };
        if mode == Mode::Ignore {
            refuse_unless_unmanaged(&work.inv, work.discovered, folder)?;
        }
        for member in work.addon_of(folder) {
            work.asked.push(IgnoreChange {
                folder: member,
                named: name.clone(),
            });
        }
    }

    // Under the lock, from the file as it is now: what each list becomes.
    let paths = Paths::from_env()?;
    let guard = if ctx.dry_run {
        None
    } else {
        Some(GlobalLock::acquire(&paths, command)?)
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
    let mut text = read_text(&path)?;
    let mut targets = Vec::new();
    for work in by_target.values() {
        let config = Config::parse(&text, &path)?.0;
        let d = work.discovered;
        let before = listed(&config, d);
        let mut after = before.clone();
        let mut out = IgnoreTarget {
            target: target_ref(d),
            added: Vec::new(),
            removed: Vec::new(),
            unchanged: Vec::new(),
            entries: Vec::new(),
        };
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for asked in &work.asked {
            if !seen.insert(asked.folder.key().to_owned()) {
                continue;
            }
            let holds = after.iter().position(|f| f.key() == asked.folder.key());
            match (mode, holds) {
                (Mode::Ignore, None) => {
                    after.push(asked.folder.clone());
                    out.added.push(asked.clone());
                }
                (Mode::Unignore, Some(at)) => {
                    let entry = after.remove(at);
                    out.removed.push(IgnoreChange {
                        folder: entry,
                        named: asked.named.clone(),
                    });
                }
                _ => out.unchanged.push(asked.clone()),
            }
        }
        if after != before {
            let table = config
                .target_override(&d.target.id, d.target.key.as_ref())
                .map_or_else(|| d.target.id.clone(), |(name, _)| name.to_owned());
            let key = key_name(&["targets", table.as_str(), "ignore"]);
            let updated = set_value(&text, &path, &key, &array(&after))?;
            if !ctx.dry_run {
                write_text(ctx, &paths, &updated, d.target.key)?;
            }
            text = updated;
        }
        out.entries = entries(&after, &work.inv);
        targets.push(out);
    }
    drop(guard);
    Ok(done(
        command,
        IgnoreData {
            dry_run: ctx.dry_run,
            targets,
        },
    ))
}

/// Drops from `target`'s list the entries naming `folders` (by key), for `adopt`
/// naming a folder of an addon left alone: once adopted, it is managed, and the
/// entries would only say "not there". Returns the entries dropped, in the file's
/// order. Called with the transaction committed and its lock released; it takes the
/// lock again for the write, as `config set` does. A dry run drops nothing and says
/// what it would drop.
pub(crate) fn drop_adopted(
    ctx: &Context,
    discovered: &DiscoveredTarget,
    folders: &BTreeSet<String>,
) -> Result<Vec<FolderName>> {
    let paths = Paths::from_env()?;
    let guard = if ctx.dry_run {
        None
    } else {
        Some(GlobalLock::acquire(&paths, ctx.command)?)
    };
    let path = paths.config_file();
    let text = read_text(&path)?;
    let config = Config::parse(&text, &path)?.0;
    let Some((table, o)) =
        config.target_override(&discovered.target.id, discovered.target.key.as_ref())
    else {
        return Ok(Vec::new());
    };
    let (dropped, kept): (Vec<FolderName>, Vec<FolderName>) = o
        .ignore
        .iter()
        .cloned()
        .partition(|f| folders.contains(f.key()));
    if dropped.is_empty() {
        return Ok(dropped);
    }
    let key = key_name(&["targets", table, "ignore"]);
    let updated = set_value(&text, &path, &key, &array(&kept))?;
    if !ctx.dry_run {
        write_text(ctx, &paths, &updated, discovered.target.key)?;
    }
    drop(guard);
    Ok(dropped)
}

/// One client the command changes: its inventory, its addons as `status` groups them,
/// and the folders asked about there.
struct Work<'w> {
    discovered: &'w DiscoveredTarget,
    inv: Inventory,
    /// Each addon's folders, as its AddOns folder spells them.
    groups: Vec<Vec<String>>,
    asked: Vec<IgnoreChange>,
}

impl Work<'_> {
    /// Every folder of the addon `folder` is in: the folder first, as named, then the
    /// others by key. A folder in no addon (one not there, for `unignore`) is alone.
    fn addon_of(&self, folder: &FolderName) -> Vec<FolderName> {
        let mut out = vec![folder.clone()];
        let group = self
            .groups
            .iter()
            .find(|g| g.iter().any(|f| f.eq_ignore_ascii_case(folder.as_str())));
        for name in group.into_iter().flatten() {
            if !name.eq_ignore_ascii_case(folder.as_str())
                && let Ok(member) = FolderName::new(name)
            {
                out.push(member);
            }
        }
        out
    }
}

/// The client `folder` is on: `-t`'s, else the one client whose AddOns holds it (for
/// `unignore`, also the one whose list does). Several: `target_ambiguous`; none:
/// `not_found`.
fn target_of<'w>(
    ctx: &Context,
    world: &'w World,
    folder: &FolderName,
    mode: Mode,
) -> Result<&'w DiscoveredTarget> {
    if let Some(selector) = &ctx.target {
        return resolve_one_in(selector, &world.resolved, &world.table, &ctx.argv);
    }
    let mut having: Vec<&DiscoveredTarget> = world
        .resolved
        .targets
        .iter()
        .filter(|d| {
            holds(&d.target.addons_dir(), folder.as_str())
                || (mode == Mode::Unignore
                    && listed(&world.config, d)
                        .iter()
                        .any(|f| f.key() == folder.key()))
        })
        .collect();
    having.sort_by(|a, b| a.target.id.cmp(&b.target.id));
    match having.as_slice() {
        [one] => Ok(one),
        [] => Err(Error::new(
            ErrorCode::NotFound,
            match mode {
                Mode::Ignore => format!("{folder} is in no client's AddOns"),
                Mode::Unignore => {
                    format!("{folder} is in no client's AddOns, and no client leaves it alone")
                }
            },
            match mode {
                Mode::Ignore => Suggestion::command(["omaddons", "list", "--unmanaged"]),
                Mode::Unignore => Suggestion::command(["omaddons", "ignore"]),
            },
        )),
        [first, rest @ ..] => {
            let ids: Vec<&str> = having.iter().map(|d| d.target.id.as_str()).collect();
            let mut error = Error::new(
                ErrorCode::TargetAmbiguous,
                format!("{folder} is on {} clients: {}", ids.len(), ids.join(", ")),
                Suggestion::command(with_target(&ctx.argv, &first.target.id)),
            )
            .details(json!({ "folder": folder.as_str(), "candidates": ids }));
            for d in rest {
                error =
                    error.alternative(Suggestion::command(with_target(&ctx.argv, &d.target.id)));
            }
            Err(error)
        }
    }
}

/// `addons` has an entry named `folder`, ignoring ASCII case.
fn holds(addons: &std::path::Path, folder: &str) -> bool {
    std::fs::read_dir(addons).is_ok_and(|listing| {
        listing
            .flatten()
            .any(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(folder))
    })
}

/// Refuses, with why, a folder `ignore` cannot leave alone: one not there, one omaddons
/// manages here or on a client sharing this AddOns directory, a link, the game's own,
/// one that is no addon folder, or one of several differing only in case.
fn refuse_unless_unmanaged(
    inv: &Inventory,
    d: &DiscoveredTarget,
    folder: &FolderName,
) -> Result<()> {
    let id = d.target.id.as_str();
    let list = |flag: &str| Suggestion::command(["omaddons", "list", "-t", id, flag]);
    let Some(entry) = inv.folders.iter().find(|e| e.key == folder.key()) else {
        return Err(Error::new(
            ErrorCode::NotFound,
            format!("{folder} is not in AddOns on {id}"),
            list("--unmanaged"),
        ));
    };
    let name = entry.name.as_str();
    let not_addon = |what: &str, class: &str| {
        Err(Error::new(
            ErrorCode::UnmanagedFolder,
            format!(
                "{name} is {what}; a take-over never offers it, so there is nothing to leave alone"
            ),
            list("--unmanaged"),
        )
        .details(json!({ "folder": name, "class": class })))
    };
    match entry.class {
        FolderClass::Unmanaged if entry.case_duplicate => Err(Error::new(
            ErrorCode::UnmanagedFolder,
            format!("{name} is one of several folders differing only in case; rename or remove the others first"),
            list("--unmanaged"),
        )
        .details(json!({ "folder": name, "class": "unmanaged" }))),
        FolderClass::Unmanaged => Ok(()),
        FolderClass::Protected => Err(Error::new(
            ErrorCode::ProtectedFolder,
            format!("{name} belongs to the game client; a take-over never offers it"),
            list("--protected"),
        )),
        FolderClass::Linked => not_addon("a symlink, a developer's working copy", "linked"),
        FolderClass::Invalid => not_addon("not an addon folder", "invalid"),
        FolderClass::Managed => {
            let owner = entry.owners.first().map_or(name, String::as_str);
            Err(Error::new(
                ErrorCode::OwnershipConflict,
                format!("{name} is managed on {id}, as part of {owner}; ignore leaves alone only folders omaddons does not manage"),
                Suggestion::command(["omaddons", "pin", owner, "-t", id]),
            )
            .alternative(Suggestion::command(["omaddons", "remove", owner, "-t", id]))
            .details(json!({ "folder": name, "owner": owner })))
        }
        FolderClass::Shared => {
            let owned = entry.owned_on.first();
            let (owner, there) = owned.map_or((name, id), |o| (o.addon.as_str(), o.target.as_str()));
            Err(Error::new(
                ErrorCode::OwnershipConflict,
                format!("{name} belongs to {owner} on {there}, which shares this AddOns directory; ignore leaves alone only folders omaddons does not manage"),
                Suggestion::command(["omaddons", "pin", owner, "-t", there]),
            )
            .alternative(Suggestion::command(["omaddons", "remove", owner, "-t", there]))
            .details(json!({
                "folder": name,
                "reason": "owned_on_shared_target",
                "owner": owner,
                "owner_target": there,
            })))
        }
    }
}

/// The client's AddOns at the depth classes need, with the records of clients sharing
/// it.
fn read(
    world: &World,
    records: &BTreeMap<String, crate::state::records::TargetRecord>,
    d: &DiscoveredTarget,
) -> Result<Inventory> {
    let record = records.get(&d.target.id);
    let shared = world.sibling_records(&d.target)?;
    inventory_shared(&d.target, record, &shared, &world.table, Depth::Classes)
}

/// The client's list in `config`, in the file's order.
fn listed(config: &Config, d: &DiscoveredTarget) -> Vec<FolderName> {
    config
        .target_override(&d.target.id, d.target.key.as_ref())
        .map(|(_, o)| o.ignore.clone())
        .unwrap_or_default()
}

/// Each entry of `listed`, marked by whether `inv` holds it unmanaged.
fn entries(listed: &[FolderName], inv: &Inventory) -> Vec<IgnoreEntry> {
    let unmanaged: BTreeSet<&str> = inv
        .folders
        .iter()
        .filter(|e| e.class == FolderClass::Unmanaged)
        .map(|e| e.key.as_str())
        .collect();
    listed
        .iter()
        .map(|f| IgnoreEntry {
            folder: f.clone(),
            present: unmanaged.contains(f.key()),
        })
        .collect()
}

/// `folders` as a TOML array, for [`set_value`].
fn array(folders: &[FolderName]) -> String {
    let mut array = toml_edit::Array::new();
    for f in folders {
        array.push(f.as_str());
    }
    toml_edit::Value::Array(array).to_string()
}

fn target_ref(d: &DiscoveredTarget) -> TargetRef {
    TargetRef {
        id: d.target.id.clone(),
        key: d.target.key,
        mode: None,
    }
}

const fn done(command: &'static str, data: IgnoreData) -> IgnoreOutcome {
    IgnoreOutcome { command, data }
}

/// An `ignore` or `unignore` outcome.
pub struct IgnoreOutcome {
    command: &'static str,
    data: IgnoreData,
}

impl Outcome for IgnoreOutcome {
    type Data = IgnoreData;

    fn command(&self) -> &'static str {
        self.command
    }

    fn data(&self) -> &IgnoreData {
        &self.data
    }

    fn render_human(&self, w: &mut dyn Write, _style: &Style) -> std::io::Result<()> {
        render(&self.data, w)
    }
}

/// The human lines: what was recorded or removed on each client, and that a take-over
/// will not offer it again; with no folder, each client's list.
fn render(data: &IgnoreData, w: &mut dyn Write) -> std::io::Result<()> {
    let names = |changes: &[IgnoreChange]| {
        changes
            .iter()
            .map(|c| c.folder.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let would = if data.dry_run { "would " } else { "" };
    let listing = data
        .targets
        .iter()
        .all(|t| t.added.is_empty() && t.removed.is_empty() && t.unchanged.is_empty());
    if listing {
        let mut any = false;
        for t in data.targets.iter().filter(|t| !t.entries.is_empty()) {
            any = true;
            let entries: Vec<String> = t
                .entries
                .iter()
                .map(|e| {
                    if e.present {
                        e.folder.as_str().to_owned()
                    } else {
                        format!("{} (not there)", e.folder)
                    }
                })
                .collect();
            writeln!(w, "{}: {}", t.target.id, entries.join(", "))?;
        }
        if !any {
            writeln!(w, "No client leaves an addon alone.")?;
        }
        return Ok(());
    }
    for t in &data.targets {
        let id = t.target.id.as_str();
        if let Some(first) = t.added.first() {
            writeln!(w, "{id}: {would}leave alone {}", names(&t.added))?;
            writeln!(
                w,
                "  Take-overs will not offer it again; omaddons unignore {} -t {id} undoes this.",
                first.named
            )?;
        }
        if !t.removed.is_empty() {
            writeln!(w, "{id}: {would}offer again {}", names(&t.removed))?;
        }
        // As asked already: on the list for `ignore`, off it for `unignore`.
        let (on, off): (Vec<IgnoreChange>, Vec<IgnoreChange>) = t
            .unchanged
            .iter()
            .cloned()
            .partition(|u| t.entries.iter().any(|e| e.folder.key() == u.folder.key()));
        if !on.is_empty() {
            writeln!(w, "{id}: already left alone: {}", names(&on))?;
        }
        if !off.is_empty() {
            writeln!(w, "{id}: not left alone: {}", names(&off))?;
        }
    }
    Ok(())
}
