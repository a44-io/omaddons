//! `omaddons search <query…> [-t T] [--source …]… [--limit N] [--refresh]` (alias
//! `find`): addons by name across the catalog, the WoWInterface index, the Tukui list and
//! GitHub, ranked (`resolve::search`), each with a compatibility hint per selected client
//! and an install command for the best few. Only GitHub receives the query (M2-D21): the
//! catalog is built in, and the WoWInterface index and Tukui list are whole lists,
//! fetched and searched here. Compatibility is a hint; `install` verifies every TOC.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use jiff::Timestamp;
use schemars::JsonSchema;
use serde::Serialize;

use super::engine::Engine;
use super::world::World;
use crate::cli::Context;
use crate::contract::actions::Action;
use crate::discover::DiscoveredTarget;
use crate::error::{CommandHint, Error, ErrorCode, Result, Suggestion, Warning};
use crate::model::Ref;
use crate::output::{Outcome, Phase, Style, Subject};
use crate::politeness::SOURCE_RECHECK_MIN_INTERVAL;
use crate::resolve::cache::Freshness;
use crate::resolve::search::{
    Compat, CompatBasis, Hit, HitSource, Popularity, cap_summary, compat, rank,
};
use crate::rules::{ClientVersion, Family, InstallKind, RulesTable, TargetKind};
use crate::sources::github_search::GithubSearch;
use crate::sources::wowi::index::{IndexPolicy, WowiIndex};
use crate::sources::{SourceId, SourceSkipReason, SourceSkipped};
use crate::state::memo::TukuiList;

/// The results listed when `--limit` is not given.
const DEFAULT_LIMIT: usize = 20;
/// The install commands suggested at most.
const INSTALL_HINTS: usize = 3;

/// Which source to consult (`--source`, repeatable; all by default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, clap::ValueEnum)]
pub enum SourceFilter {
    Catalog,
    Wowi,
    Tukui,
    Github,
}

/// `search`'s own arguments.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct SearchArgs {
    /// What to look for: words of the addon's name or folders
    ///
    /// Words of its name, folders, author or description. Required, except with
    /// --catalog.
    #[arg(value_name = "QUERY")]
    pub query: Vec<String>,
    /// Browse the built-in catalog alone, offline
    ///
    /// No source is asked and nothing is fetched. Without words, every catalog entry that
    /// fits at least one selected client, by name, with no cap unless --limit sets one;
    /// with words, the catalog's matches, best first. Each row is what a search gives for
    /// that entry. Only --source catalog goes with it.
    #[arg(long)]
    pub catalog: bool,
    /// Consult only this source (repeatable): catalog, wowi, tukui or github
    #[arg(long = "source", value_enum, value_name = "SOURCE")]
    pub sources: Vec<SourceFilter>,
    /// Most results to list (default 20, at most 50)
    #[arg(long)]
    pub limit: Option<usize>,
    /// Fetch the WoWInterface index and the Tukui list now
    ///
    /// Even inside the windows in which their stored copies are reused.
    #[arg(long)]
    pub refresh: bool,
}

/// `search`'s data.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct SearchData {
    pub query: String,
    /// Best first.
    pub results: Vec<SearchResult>,
    /// Sources not consulted, and why (never those `--source` left out).
    pub sources_skipped: Vec<SourceSkipped>,
}

/// One addon found.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct SearchResult {
    pub name: String,
    #[serde(rename = "ref")]
    pub r#ref: Ref,
    pub source: HitSource,
    pub author: Option<String>,
    /// What the addon does: a catalog entry's summary (one sentence from its publisher's
    /// own description, never the catalog's maintainer notes) or GitHub's description;
    /// `null` for WoWInterface and Tukui, and for a catalog entry without a summary.
    pub summary: Option<String>,
    /// `{downloads}` (WoWInterface) or `{stars}` (GitHub); `null` otherwise.
    pub popularity: Option<Popularity>,
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub updated_at: Option<Timestamp>,
    /// A hint per selected client, by target id; `install` verifies.
    pub compat: BTreeMap<String, Compat>,
    /// For a catalog name with a build per client family (M3-D16), the build each
    /// selected client installs, by target id: the ref `install <name> -t <id>` resolves
    /// to. A client no build covers is left out. `null` for every other result.
    pub builds: Option<BTreeMap<String, Ref>>,
}

/// `search`'s outcome.
#[derive(Debug)]
pub struct SearchOutcome {
    data: SearchData,
    warnings: Vec<Warning>,
    commands: Vec<CommandHint>,
    partial: bool,
    /// For `-v` log lines.
    pub notes: Vec<String>,
}

impl Outcome for SearchOutcome {
    type Data = SearchData;

    fn command(&self) -> &'static str {
        "search"
    }

    fn data(&self) -> &SearchData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn commands(&self) -> &[CommandHint] {
        &self.commands
    }

    fn partial(&self) -> bool {
        self.partial
    }

    fn render_human(&self, w: &mut dyn Write, style: &Style) -> std::io::Result<()> {
        let d = &self.data;
        if d.results.is_empty() && d.query.is_empty() {
            writeln!(w, "No catalog entry fits these clients.")?;
        } else if d.results.is_empty() {
            writeln!(w, "No addon matches \"{}\".", d.query)?;
        }
        let width = |f: fn(&SearchResult) -> String| {
            d.results
                .iter()
                .map(|r| f(r).chars().count())
                .max()
                .unwrap_or(0)
        };
        let (name_w, ref_w) = (width(|r| r.name.clone()), width(|r| r.r#ref.to_string()));
        for r in &d.results {
            let mut facts = vec![source_label(r.source).to_owned()];
            facts.extend(r.popularity.map(popularity_text));
            // The year where the player is, as `info` says the day (omad-xyip6.15).
            facts.extend(r.updated_at.map(|t| {
                let year = t.to_zoned(jiff::tz::TimeZone::system()).strftime("%Y");
                format!("updated {year}")
            }));
            let compat: Vec<String> = r
                .compat
                .iter()
                .map(|(id, c)| format!("{id}: {}", compat_text(*c)))
                .collect();
            if !compat.is_empty() {
                facts.push(compat.join(", "));
            }
            writeln!(
                w,
                "  {:<name_w$}  {:<ref_w$}  {}",
                r.name,
                r.r#ref.to_string(),
                facts.join(" · ")
            )?;
        }
        for s in &d.sources_skipped {
            let why = match s.reason {
                SourceSkipReason::Offline => "offline".to_owned(),
                SourceSkipReason::Disabled => "disabled".to_owned(),
                SourceSkipReason::NoIndex => "no index yet".to_owned(),
                SourceSkipReason::RateLimited => s.reset_at.map_or_else(
                    || "rate limited".to_owned(),
                    |t| {
                        let tz = jiff::tz::TimeZone::system();
                        let until = super::outcome::time_of_day(t, jiff::Timestamp::now(), &tz);
                        format!("rate limited until {until}")
                    },
                ),
            };
            writeln!(
                w,
                "{}",
                style.dim(&format!("{}: not searched ({why})", source_name(s.source)))
            )?;
        }
        match self.commands.first() {
            Some(hint) if hint.action() == Action::Info => {
                writeln!(w, "Details: {}        (judges each client)", hint.command())?
            }
            Some(hint) => writeln!(
                w,
                "Install: {}        (a hint: install verifies each addon's TOC)",
                hint.command()
            )?,
            None if !d.results.is_empty() => writeln!(
                w,
                "No install suggested: no result is known to load on a selected client."
            )?,
            None => {}
        }
        Ok(())
    }
}

fn source_label(source: HitSource) -> &'static str {
    match source {
        HitSource::Catalog => "catalog",
        HitSource::Wowi => "WoWInterface",
        HitSource::Tukui => "Tukui",
        HitSource::Github => "GitHub",
    }
}

fn source_name(source: SourceId) -> String {
    match source {
        SourceId::Github => "GitHub".to_owned(),
        SourceId::Wowi => "WoWInterface".to_owned(),
        SourceId::Tukui => "Tukui".to_owned(),
        other => format!("{other:?}").to_lowercase(),
    }
}

/// `2.1M downloads`, `★412`: shared with `info`'s `about` line.
pub(crate) fn popularity_text(p: Popularity) -> String {
    let short = |n: u64| -> String {
        match n {
            0..1_000 => n.to_string(),
            1_000..1_000_000 => format!("{}k", n / 1_000),
            _ => format!("{:.1}M", n as f64 / 1_000_000.0),
        }
    };
    match p {
        Popularity::Downloads(n) => format!("{} downloads", short(n)),
        Popularity::Stars(n) => format!("★{}", short(n)),
    }
}

fn compat_text(c: Compat) -> &'static str {
    match c {
        Compat::Yes => "yes",
        Compat::Likely => "likely",
        Compat::Unknown => "unknown",
        Compat::Unlikely => "unlikely",
        Compat::No => "no",
        Compat::Abandoned => "abandoned",
    }
}

/// The family a declared client version (`11.2.0`, `1.15.7`) belongs to.
fn family_of(table: &RulesTable, version: &str) -> Option<Family> {
    let version: ClientVersion = version.trim().parse().ok()?;
    Some(table.family_for(&version, InstallKind::Battlenet)).filter(|f| *f != Family::Unknown)
}

/// `usage` for a `--limit` outside 1..=`SEARCH_MAX_RESULTS`; the fix uses the bound.
fn check_limit(args: &SearchArgs) -> Result<usize> {
    use crate::limits::SEARCH_MAX_RESULTS;
    let limit = args.limit.unwrap_or(DEFAULT_LIMIT);
    if (1..=SEARCH_MAX_RESULTS).contains(&limit) {
        return Ok(limit);
    }
    let bound = if limit == 0 { 1 } else { SEARCH_MAX_RESULTS };
    let mut argv = vec!["omaddons".to_owned(), "search".to_owned()];
    argv.extend(args.query.iter().cloned());
    argv.extend(["--limit".to_owned(), bound.to_string()]);
    Err(Error::new(
        ErrorCode::Usage,
        format!("--limit takes 1 to {SEARCH_MAX_RESULTS}, not {limit}"),
        Suggestion::command(argv),
    ))
}

/// `usage` for no words without `--catalog` (the words are optional only there, so clap
/// takes none; the fix is search's help), and for `--catalog` with a `--source` other
/// than the catalog, which it never asks (the fix drops the `--source` flags). Checked
/// before anything is read.
fn check_catalog_sources(args: &SearchArgs) -> Result<()> {
    if args.query.is_empty() && !args.catalog {
        return Err(Error::new(
            ErrorCode::Usage,
            "search needs words to look for (or --catalog, which lists the built-in catalog)",
            Suggestion::command(["omaddons", "help", "search"]),
        ));
    }
    if !args.catalog || args.sources.iter().all(|s| *s == SourceFilter::Catalog) {
        return Ok(());
    }
    let mut argv = vec![
        "omaddons".to_owned(),
        "search".to_owned(),
        "--catalog".to_owned(),
    ];
    if !args.query.is_empty() {
        argv.push("--".to_owned());
        argv.extend(args.query.iter().cloned());
    }
    Err(Error::new(
        ErrorCode::Usage,
        "--catalog searches the built-in catalog alone; it takes no other --source",
        Suggestion::command(argv),
    ))
}

/// Whether a selected client might load `r`: any hint but `no` (and, with no client
/// selected, every entry).
fn fits_a_client(r: &SearchResult) -> bool {
    r.compat.is_empty() || r.compat.values().any(|c| *c != Compat::No)
}

/// The warning for a source the run could not read, when that is a failure (the run is
/// `partial`): anything but `offline`, which the user asked for, and `disabled`, which
/// config says. `what` names the source in the message ("the Tukui list").
fn source_failure(what: &str, skipped: &SourceSkipped, error: &Error) -> Option<Warning> {
    if matches!(
        skipped.reason,
        SourceSkipReason::Offline | SourceSkipReason::Disabled
    ) {
        return None;
    }
    let mut warning = Warning::item(error);
    warning.message = format!("{what}: {}", error.message);
    Some(warning)
}

/// Runs `search`.
pub fn run(ctx: &Context, args: &SearchArgs) -> Result<SearchOutcome> {
    check_catalog_sources(args)?;
    // `--catalog` lists the whole catalog unless `--limit` caps it.
    let limit = if args.catalog && args.limit.is_none() {
        usize::MAX
    } else {
        check_limit(args)?
    };
    let query = args.query.join(" ");
    let world = World::load(ctx)?;
    let mut warnings = world.warnings.clone();
    let mut notes: Vec<String> = Vec::new();
    let mut partial = false;
    let mut targets = world.select_many(ctx)?;
    targets.sort_by(|a, b| a.target.id.cmp(&b.target.id));
    let engine = Engine::new(ctx, &world, "search")?;
    let enabled = engine.enabled_sources();
    let wants = |s: SourceFilter| {
        if args.catalog {
            s == SourceFilter::Catalog
        } else {
            args.sources.is_empty() || args.sources.contains(&s)
        }
    };
    let freshness = if ctx.offline {
        Freshness::OfflineOnly
    } else if args.refresh {
        Freshness::Refresh
    } else {
        Freshness::Window(SOURCE_RECHECK_MIN_INTERVAL)
    };
    let cache = engine.cache(freshness);
    let mut sources_skipped: Vec<SourceSkipped> = Vec::new();
    let mut skip = |source, reason, reset_at| {
        sources_skipped.push(SourceSkipped {
            source,
            reason,
            reset_at,
        });
    };
    let consulted: Vec<(SourceFilter, SourceId)> = [
        (SourceFilter::Wowi, SourceId::Wowi),
        (SourceFilter::Tukui, SourceId::Tukui),
        (SourceFilter::Github, SourceId::Github),
    ]
    .into_iter()
    .filter(|(f, _)| wants(*f))
    .collect();
    for (_, id) in consulted.iter().filter(|(_, id)| !enabled.contains(id)) {
        skip(*id, SourceSkipReason::Disabled, None);
    }
    let fetched = consulted
        .iter()
        .filter(|(_, id)| enabled.contains(id))
        .count() as u64;
    // A source's index, about no one client or ref.
    let progress = |what: &str| {
        ctx.progress
            .event(Phase::Fetch, fetched, what, Subject::NONE);
    };
    let mut hits: Vec<Hit> = Vec::new();
    // Catalog names with a build per family: an install hint names them, not one ref.
    let mut variants: BTreeSet<String> = BTreeSet::new();
    // Each such name's build on each selected client, by target id, with its variant
    // (omad-8c50i.58): one hit stands for them all, so its result says which is whose.
    let mut own_builds: BTreeMap<String, BTreeMap<String, (Ref, Option<String>)>> = BTreeMap::new();

    // The catalog: offline, built in (with catalog.d).
    if wants(SourceFilter::Catalog) {
        let (catalog, loaded) = world.catalog(ctx);
        warnings.extend(loaded);
        // One hit per name, its default variant's; each client is judged by the variant
        // it would get, so the families are every variant's.
        let mut names: Vec<&str> = Vec::new();
        for e in catalog.entries() {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(&e.name)) {
                names.push(&e.name);
            }
        }
        variants.extend(
            names
                .iter()
                .filter(|name| catalog.has_variants(name))
                .map(|name| (*name).to_owned()),
        );
        for name in &variants {
            let clients = targets
                .iter()
                .map(|d| (d.target.id.as_str(), d.target.family));
            if let Some(builds) = catalog.builds(name, clients) {
                let builds = builds
                    .into_iter()
                    .map(|(id, e)| (id, (e.r#ref.clone(), e.variant.clone())))
                    .collect();
                own_builds.insert(name.clone(), builds);
            }
        }
        // One client selected: a name with variants is that client's build, as `install
        // <name>` resolves it (M3-D16); else (or when no build is that client's) the
        // default one.
        let family = match targets.as_slice() {
            [only] => Some(only.target.family),
            _ => None,
        };
        hits.extend(names.into_iter().filter_map(|name| {
            let e = family
                .and_then(|f| catalog.resolve(name, Some(f)))
                .or_else(|| catalog.resolve(name, None))?;
            let mut families = Vec::new();
            for f in catalog.variants(name).iter().flat_map(|v| &v.families) {
                if !families.contains(f) {
                    families.push(*f);
                }
            }
            Some(Hit {
                name: e.name.clone(),
                r#ref: e.r#ref.clone(),
                source: HitSource::Catalog,
                author: None,
                // The entry's player-facing summary; its notes are the maintainer's.
                summary: e.summary.as_deref().map(cap_summary),
                aliases: e.aliases.clone(),
                folders: e.folders.iter().map(|f| f.as_str().to_owned()).collect(),
                popularity: None,
                updated_at: None,
                basis: CompatBasis::Catalog(families),
            })
        }));
    }

    // The WoWInterface index: the whole file list, searched here.
    if wants(SourceFilter::Wowi) && enabled.contains(&SourceId::Wowi) {
        match WowiIndex::load_or_refresh(&world.paths, engine.http(), IndexPolicy::from(freshness))
        {
            Ok(load) => {
                warnings.extend(load.warnings.iter().cloned());
                notes.extend(load.diagnostics.iter().cloned());
                // A stored index used after a failed refresh is no failure: its
                // `stale_check` says so.
                if let Some(s) = load.skipped() {
                    let failed = load.failure.as_ref();
                    if let Some(warning) =
                        failed.and_then(|e| source_failure("the WoWInterface index", &s, e))
                    {
                        partial = true;
                        warnings.push(warning);
                    }
                    skip(s.source, s.reason, s.reset_at);
                }
                if let Some(index) = &load.index {
                    hits.extend(index.entries().iter().map(|e| {
                        let families = e
                            .compat
                            .iter()
                            .filter_map(|c| family_of(&world.table, &c.version))
                            .collect();
                        let date = i64::try_from(e.date_ms)
                            .ok()
                            .and_then(|ms| Timestamp::from_millisecond(ms).ok());
                        Hit {
                            name: e.name.clone(),
                            r#ref: Ref::Wowi { id: e.uid },
                            source: HitSource::Wowi,
                            author: Some(e.author.clone()).filter(|a| !a.is_empty()),
                            summary: None,
                            aliases: Vec::new(),
                            folders: e.dirs.iter().map(|f| f.as_str().to_owned()).collect(),
                            popularity: Some(Popularity::Downloads(e.downloads)),
                            updated_at: date,
                            basis: CompatBasis::Wowi(families, date),
                        }
                    }));
                }
            }
            Err(error) => {
                let s = SourceSkipped::for_error(SourceId::Wowi, &error);
                if let Some(warning) = source_failure("the WoWInterface index", &s, &error) {
                    partial = true;
                    warnings.push(warning);
                }
                skip(s.source, s.reason, s.reset_at);
            }
        }
        progress("the WoWInterface index");
    }

    // The Tukui list: from the memo inside its window.
    if wants(SourceFilter::Tukui) && enabled.contains(&SourceId::Tukui) {
        match cache.tukui_list() {
            Ok(list) => hits.extend(tukui_hits(&list, &world.table)),
            Err(error) => {
                let s = SourceSkipped::for_error(SourceId::Tukui, &error);
                if let Some(warning) = source_failure("the Tukui list", &s, &error) {
                    partial = true;
                    warnings.push(warning);
                }
                skip(s.source, s.reason, s.reset_at);
            }
        }
        progress("the Tukui list");
    }

    // GitHub: the only request that carries the query.
    if wants(SourceFilter::Github) && enabled.contains(&SourceId::Github) {
        if ctx.offline {
            skip(SourceId::Github, SourceSkipReason::Offline, None);
        } else {
            let search =
                GithubSearch::with_github_token(std::sync::Arc::clone(&world.github_token))
                    .offline(ctx.offline);
            match search.search(&query, engine.http()) {
                Ok(found) => {
                    if found.dropped > 0 {
                        notes.push(format!(
                            "GitHub: {} repositories without a WoW marker dropped",
                            found.dropped
                        ));
                    }
                    hits.extend(found.repos.into_iter().map(|r| Hit {
                        name: r.name,
                        r#ref: r.r#ref,
                        source: HitSource::Github,
                        author: Some(r.owner),
                        summary: r.description.as_deref().map(cap_summary),
                        aliases: Vec::new(),
                        folders: Vec::new(),
                        popularity: Some(Popularity::Stars(r.stars)),
                        updated_at: r.pushed_at,
                        basis: CompatBasis::Github,
                    }));
                }
                Err(error) => match error.code {
                    // Not a failure: said, with when it lifts.
                    ErrorCode::RateLimited | ErrorCode::Offline => {
                        let s = SourceSkipped::for_error(SourceId::Github, &error);
                        skip(s.source, s.reason, s.reset_at);
                    }
                    _ => {
                        partial = true;
                        let mut warning = Warning::item(&error);
                        warning.message = format!("GitHub's search: {}", error.message);
                        warnings.push(warning);
                        skip(SourceId::Github, SourceSkipReason::NoIndex, None);
                    }
                },
            }
        }
        progress("GitHub's search");
    }

    let now = Timestamp::now();
    // `--catalog` without words: the whole catalog by name (stable, for a list a cursor
    // walks); otherwise best first.
    let ordered: Vec<Hit> = if args.catalog && query.trim().is_empty() {
        let mut all = hits;
        all.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name))
        });
        all
    } else {
        rank(&query, hits).into_iter().map(|r| r.hit).collect()
    };
    let judge = |hit: Hit| {
        // A GitHub or WoWInterface hit nothing judges: the release memo's newest
        // stable release, as `info` would judge it, at no request.
        let remembered = matches!(hit.source, HitSource::Github | HitSource::Wowi);
        let compat = targets
            .iter()
            .map(|d| {
                let judged = compat(&hit.basis, d.target.family, now);
                let judged = if judged == Compat::Unknown && remembered {
                    memo_compat(&cache, &hit.r#ref, &d.target).unwrap_or(judged)
                } else {
                    judged
                };
                (d.target.id.clone(), judged)
            })
            .collect();
        // Only the catalog's own hit is a name: another source's hit of the same name
        // is one ref, whatever the client.
        let builds = (hit.source == HitSource::Catalog)
            .then(|| own_builds.get(&hit.name))
            .flatten()
            .map(|builds| {
                builds
                    .iter()
                    .map(|(id, (r, _))| (id.clone(), r.clone()))
                    .collect()
            });
        SearchResult {
            name: hit.name,
            r#ref: hit.r#ref,
            source: hit.source,
            author: hit.author,
            summary: hit.summary,
            popularity: hit.popularity,
            updated_at: hit.updated_at,
            compat,
            builds,
        }
    };
    // `--catalog` lists what fits: an entry no selected client could load (every hint
    // `no`) is left out.
    let results: Vec<SearchResult> = if args.catalog {
        ordered
            .into_iter()
            .map(judge)
            .filter(fits_a_client)
            .take(limit)
            .collect()
    } else {
        ordered.into_iter().take(limit).map(judge).collect()
    };
    // For `-v`: each client given another build than the result's ref.
    for r in results.iter().filter(|r| r.builds.is_some()) {
        let Some(builds) = own_builds.get(&r.name) else {
            continue;
        };
        notes.extend(
            builds
                .iter()
                .filter(|(_, (own, _))| *own != r.r#ref)
                .map(|(id, (own, variant))| own_build_note(&r.name, id, own, variant.as_deref())),
        );
    }
    let commands = install_hints(&results, &hint_preference(ctx, &world, &targets), &variants);
    sources_skipped.sort_by_key(|s| s.source);
    // One memo write per command: the Tukui list it fetched, for the next run.
    let remembered = cache.remember(&[]);
    warnings.extend(remembered.warnings);
    notes.extend(remembered.notes);
    Ok(SearchOutcome {
        data: SearchData {
            query,
            results,
            sources_skipped,
        },
        warnings,
        commands,
        partial,
        notes,
    })
}

/// The `-v` note for a client whose build of the catalog name `name` is another than the
/// one a result or `info` shows (omad-8c50i.58): "BugGrabber: wotlk's own build is
/// wowace:bug-grabber#r152 (variant r152)".
pub(crate) fn own_build_note(name: &str, target: &str, own: &Ref, variant: Option<&str>) -> String {
    let variant = variant.map_or_else(String::new, |v| format!(" (variant {v})"));
    format!("{name}: {target}'s own build is {own}{variant}")
}

/// What the release memo remembers of `r` for `target`, without a request: its newest
/// stable release judged as `info` judges it ([`remembered`]). `None` when the memo holds
/// no release set for it.
fn memo_compat(
    cache: &crate::resolve::cache::ReleaseCache<'_>,
    r: &Ref,
    target: &crate::model::Target,
) -> Option<Compat> {
    let set = cache
        .entry(r, crate::model::Channel::Stable)?
        .result()
        .ok()?;
    Some(remembered(super::info::judge(
        &set,
        target,
        cache.facts(),
        &[],
    )))
}

/// `info`'s verdict on a remembered release as a search hint, from evidence only: the
/// release's metadata or a plan's verification for the client is `likely` (never `yes`:
/// the entry may be days old, and `install` verifies every TOC), its metadata naming
/// other clients only, or a plan's verifying none loads, is `unlikely`. `info`'s `likely`
/// says only that nothing says otherwise (an asset with no flavor metadata, as every
/// WoWInterface and plain GitHub asset is, or a file-name guess), so it stays `unknown`.
fn remembered(hint: super::info::LoadHint) -> Compat {
    use super::info::LoadHint;
    match hint {
        LoadHint::Verified | LoadHint::Declared => Compat::Likely,
        LoadHint::Likely => Compat::Unknown,
        LoadHint::Unlikely | LoadHint::Blocked => Compat::Unlikely,
    }
}

/// The Tukui projects as hits.
fn tukui_hits<'a>(list: &'a TukuiList, table: &'a RulesTable) -> impl Iterator<Item = Hit> + 'a {
    list.entries.iter().filter_map(move |e| {
        let r#ref: Ref = format!("tukui:{}", e.slug).parse().ok()?;
        let families = e.patch.iter().filter_map(|p| family_of(table, p)).collect();
        // A memo from before this build kept the text as sent: made safe here too.
        let safe = crate::sources::tukui::safe;
        Some(Hit {
            name: safe(&e.name),
            r#ref,
            source: HitSource::Tukui,
            author: Some(safe(&e.author)).filter(|a| !a.is_empty()),
            summary: None,
            aliases: Vec::new(),
            folders: e.directories.clone(),
            popularity: None,
            updated_at: parse_time(&e.last_update),
            basis: CompatBasis::Tukui(families),
        })
    })
}

/// Tukui's `last_update`: RFC 3339, or a civil date and time taken as UTC.
fn parse_time(s: &str) -> Option<Timestamp> {
    s.parse::<Timestamp>().ok().or_else(|| {
        s.parse::<jiff::civil::DateTime>()
            .ok()
            .or_else(|| {
                s.parse::<jiff::civil::Date>()
                    .ok()
                    .map(|d| d.to_datetime(jiff::civil::Time::midnight()))
            })
            .and_then(|dt| dt.to_zoned(jiff::tz::TimeZone::UTC).ok())
            .map(|z| z.timestamp())
    })
}

/// The selected clients' ids in the order an install hint prefers them among equal
/// hints: the install default target, a live client before a test one, the one with the
/// most managed addons (the one played), retail, then by id. A default that names no
/// client is `install`'s to report, and a record that cannot be read counts no addons.
fn hint_preference(ctx: &Context, world: &World, targets: &[&DiscoveredTarget]) -> Vec<String> {
    let default = world
        .default_target(&ctx.argv)
        .and_then(Result::ok)
        .map(|d| d.target.id.clone());
    let records = world.records().unwrap_or_default();
    let mut ordered = targets.to_vec();
    ordered.sort_by_key(|d| {
        let t = &d.target;
        (
            default.as_ref() != Some(&t.id),
            t.kind != TargetKind::Live,
            std::cmp::Reverse(records.get(&t.id).map_or(0, |r| r.addons.len())),
            t.family != Family::Mainline,
            t.id.clone(),
        )
    });
    ordered.into_iter().map(|d| d.target.id.clone()).collect()
}

/// Up to three next steps for the results, best first:
///
/// - `install <ref> -t <target>` for a result some selected client has evidence for
///   (`yes`, then `likely`), on that client, the first in `preference` among equals
///   ([`hint_preference`]);
/// - `info <ref>` for a result every selected client is `unknown` on: it judges each
///   client from the newest release, where search would only guess one (bmcx.6);
/// - nothing for a result whose evidence says it does not load (`no`, `unlikely`,
///   `abandoned`).
///
/// A catalog name in `variants` is named by its name, which picks the build of that
/// client's family (its hint judged that build); its `ref` is the default build's only.
fn install_hints(
    results: &[SearchResult],
    preference: &[String],
    variants: &BTreeSet<String>,
) -> Vec<CommandHint> {
    let rank = |id: &String| {
        preference
            .iter()
            .position(|p| p == id)
            .unwrap_or(usize::MAX)
    };
    results
        .iter()
        .filter_map(|r| {
            let by_name = r.source == HitSource::Catalog && variants.contains(&r.name);
            let named = if by_name {
                r.name.clone()
            } else {
                r.r#ref.to_string()
            };
            let best = r
                .compat
                .iter()
                .filter(|(_, c)| c.suggestible())
                .min_by_key(|(id, c)| (**c, rank(id), (*id).clone()));
            if let Some((target, _)) = best {
                return Some(CommandHint::new(
                    Action::Install,
                    [
                        "omaddons".to_owned(),
                        "install".to_owned(),
                        named,
                        "-t".to_owned(),
                        target.clone(),
                    ],
                ));
            }
            let all_unknown =
                !r.compat.is_empty() && r.compat.values().all(|c| *c == Compat::Unknown);
            all_unknown.then(|| {
                CommandHint::new(
                    Action::Info,
                    ["omaddons".to_owned(), "info".to_owned(), named],
                )
            })
        })
        .take(INSTALL_HINTS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(r: &str, compat: &[(&str, Compat)]) -> SearchResult {
        SearchResult {
            name: r.to_owned(),
            r#ref: r.parse().unwrap(),
            source: HitSource::Catalog,
            author: None,
            summary: None,
            popularity: None,
            updated_at: None,
            compat: compat
                .iter()
                .map(|(id, c)| ((*id).to_owned(), *c))
                .collect(),
            builds: None,
        }
    }

    /// The `-t` of each hint.
    fn hinted(results: &[SearchResult], preference: &[&str]) -> Vec<String> {
        let preference: Vec<String> = preference.iter().map(|p| (*p).to_owned()).collect();
        install_hints(results, &preference, &BTreeSet::new())
            .iter()
            .filter_map(|h| h.argv().last().cloned())
            .collect()
    }

    /// A catalog name with a build per family is installed by name, so the client gets
    /// its own build, never the default build's ref.
    #[test]
    fn a_name_with_variants_is_hinted_by_name() {
        let mut bg = result("wowace:buggrabber", &[("wrath", Compat::Yes)]);
        bg.name = "BugGrabber".into();
        let plain = result("gh:o/plain", &[("wrath", Compat::Yes)]);
        let variants = BTreeSet::from(["BugGrabber".to_owned()]);
        let argv: Vec<Vec<String>> = install_hints(&[bg, plain], &[], &variants)
            .iter()
            .map(|h| h.argv().to_vec())
            .collect();
        assert_eq!(
            argv,
            [
                ["omaddons", "install", "BugGrabber", "-t", "wrath"],
                ["omaddons", "install", "gh:o/plain", "-t", "wrath"],
            ]
        );
    }

    /// `--catalog` lists what a selected client might load: any hint but `no`, and every
    /// entry when no client is selected.
    /// A case: its name, a row's hints, whether it fits.
    type FitCase<'a> = (&'a str, &'a [(&'a str, Compat)], bool);

    #[test]
    fn catalog_rows_fit_a_client_unless_every_hint_is_no() {
        let cases: &[FitCase<'_>] = &[
            ("no_client", &[], true),
            ("one_yes", &[("retail", Compat::Yes)], true),
            ("unknown", &[("retail", Compat::Unknown)], true),
            ("abandoned", &[("retail", Compat::Abandoned)], true),
            ("one_no", &[("retail", Compat::No)], false),
            (
                "no_and_likely",
                &[("era", Compat::No), ("retail", Compat::Likely)],
                true,
            ),
            (
                "every_no",
                &[("era", Compat::No), ("retail", Compat::No)],
                false,
            ),
        ];
        for (name, compat, fits) in cases {
            let row = result("gh:o/x", compat);
            assert_eq!((name, fits_a_client(&row)), (name, *fits));
        }
    }

    /// No words is a usage error unless `--catalog`; `--catalog` takes no `--source`
    /// but the catalog, and its fix drops the others.
    #[test]
    fn catalog_and_words_and_sources_are_checked_first() {
        let args = |query: &[&str], catalog: bool, sources: &[SourceFilter]| SearchArgs {
            query: query.iter().map(|q| (*q).to_owned()).collect(),
            sources: sources.to_vec(),
            limit: None,
            refresh: false,
            catalog,
        };
        let fix = |a: &SearchArgs| {
            check_catalog_sources(a).err().map(|e| {
                let body = crate::error::ErrorBody::from(e);
                (body.code, body.fix_argv)
            })
        };
        let cases = [
            ("words", args(&["dbm"], false, &[]), None),
            ("catalog_alone", args(&[], true, &[]), None),
            (
                "catalog_and_its_source",
                args(&[], true, &[SourceFilter::Catalog]),
                None,
            ),
            (
                "no_words",
                args(&[], false, &[]),
                Some((
                    ErrorCode::Usage,
                    Some(vec!["omaddons".into(), "help".into(), "search".into()]),
                )),
            ),
            (
                "catalog_and_github",
                args(
                    &["dbm"],
                    true,
                    &[SourceFilter::Catalog, SourceFilter::Github],
                ),
                Some((
                    ErrorCode::Usage,
                    Some(
                        ["omaddons", "search", "--catalog", "--", "dbm"]
                            .map(str::to_owned)
                            .to_vec(),
                    ),
                )),
            ),
        ];
        for (name, a, expected) in cases {
            assert_eq!((name, fix(&a)), (name, expected));
        }
    }

    #[test]
    fn a_hint_takes_the_strongest_compat_then_the_preferred_client() {
        let tie = result(
            "gh:o/tie",
            &[("anniversary", Compat::Yes), ("retail", Compat::Yes)],
        );
        let stronger = result(
            "gh:o/strong",
            &[("retail", Compat::Unknown), ("era", Compat::Likely)],
        );
        let none = result(
            "gh:o/none",
            &[("retail", Compat::No), ("era", Compat::Unlikely)],
        );
        assert_eq!(
            hinted(
                &[tie.clone(), stronger, none],
                &["retail", "era", "anniversary"]
            ),
            ["retail", "era"],
            "the preferred among equals; a stronger hint wins; nothing for no or unlikely"
        );
        assert_eq!(
            hinted(std::slice::from_ref(&tie), &["anniversary", "retail"]),
            ["anniversary"]
        );
        // Clients outside the preference come last, by id.
        assert_eq!(hinted(std::slice::from_ref(&tie), &[]), ["anniversary"]);
        let many: Vec<SearchResult> = (0..5)
            .map(|i| result(&format!("gh:o/r{i}"), &[("retail", Compat::Yes)]))
            .collect();
        assert_eq!(hinted(&many, &["retail"]).len(), INSTALL_HINTS);
    }

    /// A remembered release counts only as evidence: metadata or a verification for the
    /// client is `likely`, never `yes`; nothing either way stays `unknown`.
    #[test]
    fn a_remembered_verdict_is_evidence_or_unknown() {
        use super::super::info::LoadHint;
        let cases = [
            (LoadHint::Verified, Compat::Likely),
            (LoadHint::Declared, Compat::Likely),
            (LoadHint::Likely, Compat::Unknown),
            (LoadHint::Unlikely, Compat::Unlikely),
            (LoadHint::Blocked, Compat::Unlikely),
        ];
        for (hint, want) in cases {
            assert_eq!(remembered(hint), want, "{hint:?}");
        }
    }

    /// No client is guessed from no evidence (bmcx.6): a result `unknown` on every
    /// client gets `info`, which judges each; `unknown` beside evidence never picks the
    /// client; evidence against gets nothing.
    #[test]
    fn unknown_everywhere_gets_info_never_a_guessed_client() {
        let unknown = result(
            "gh:o/unknown",
            &[("forever", Compat::Unknown), ("retail", Compat::Unknown)],
        );
        let mixed = result(
            "gh:o/mixed",
            &[("forever", Compat::Unknown), ("retail", Compat::Likely)],
        );
        let against = result(
            "gh:o/against",
            &[("forever", Compat::Unknown), ("retail", Compat::No)],
        );
        let hints = install_hints(
            &[unknown, mixed, against],
            &["forever".to_owned(), "retail".to_owned()],
            &BTreeSet::new(),
        );
        let got: Vec<(Action, Vec<String>)> = hints
            .iter()
            .map(|h| (h.action(), h.argv().to_vec()))
            .collect();
        let argv = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            got,
            [
                (Action::Info, argv(&["omaddons", "info", "gh:o/unknown"])),
                (
                    Action::Install,
                    argv(&["omaddons", "install", "gh:o/mixed", "-t", "retail"])
                ),
            ],
            "unknown everywhere: info; likely beats the preferred unknown; no and unknown: nothing"
        );
    }
}
