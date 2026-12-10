//! `omaddons info <ref|addon> [-t T]`: what an addon is and what installing it would
//! get. The installed records across targets, the catalog entry, and the newest stable
//! release with how likely it is to load on each target (what plans proved, its
//! metadata, the catalog's families: nothing is downloaded or verified; `install`
//! verifies). `--changelog` adds the release notes of
//! every release newer than the oldest installed one (`sources::changelog`), and, when
//! every installed copy is the newest, that release's own notes.
//!
//! Release metadata comes through the release memo: a check from the last 15 minutes is
//! reused (`--refresh` fetches anyway). `--offline` answers from the memo whatever its
//! age, with `stale_check`, or with `latest: null` when nothing is remembered; it never
//! makes a request. A failed fetch for an addon known locally is a partial success; for
//! one known nowhere, the command's error.
//!
//! A client whose `Interface/AddOns` is there and cannot be read keeps the entry its
//! record gives it (`addons_unreadable`, with no drift checked and `toc` `null`):
//! nothing there was compared, so no folder is called missing. One warning about the
//! client mirrors the `io` error and its fix, and the answer is partial, as in `status`
//! (omad-gs0pr).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Serialize;

use super::drift::DriftSummary;
use super::history::TargetRef;
use super::resolve_args::{aimed_at, for_family, parse_ref};
use super::world::World;
use crate::cli::Context;
use crate::discover::DiscoveredTarget;
use crate::drift::{DriftMode, DriftState};
use crate::error::{Error, ErrorCode, Result, Suggestion, Warning};
use crate::limits::{ABOUT_MEMO_MAX_ENTRIES, INFO_RELEASES_MAX, TOC_TEXT_MAX_CHARS};
use crate::model::{
    AddonReason, AddonState, Channel, FolderName, LeftOutFolder, Ref, Release, ReleaseSet,
    SkippedRelease, Target, TxId, VersionConfidence, split_release_id,
};
use crate::net::{Http, NetConfig, NetLog, stack};
use crate::output::{Outcome, Style};
use crate::politeness::{ABOUT_RECHECK_INTERVAL, SOURCE_RECHECK_MIN_INTERVAL};
use crate::resolve::cache::{Freshness, ReleaseCache};
use crate::resolve::search::Popularity;
use crate::resolve::select::{declares_client, newest, select};
use crate::resolve::updates::{Confidence, rank_confidence, same_release};
use crate::rules::{Family, NumRange, RulesTable};
use crate::sources::about::{self, Project};
use crate::sources::changelog::{
    Changelog, ChangelogUnavailable, Installed, changelog_for, human_lines,
    installed_changelog_for, oldest_since,
};
use crate::sources::git_hosts::GitRunner;
use crate::sources::{SourceId, SourceRegistry, Wanted};
use crate::state::about_memo::{self, AboutEntry};
use crate::state::memo::FactIndex;
use crate::text::{Entities, source_line};

/// `info`'s own arguments.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct InfoArgs {
    /// The addon: a catalog name, an installed addon's name, or a ref or link
    #[arg(value_name = "REF")]
    pub query: String,
    /// Fetch the newest release and the about again, even if checked recently
    #[arg(long)]
    pub refresh: bool,
    /// Add the notes of every release newer than the oldest installed
    #[arg(long)]
    pub changelog: bool,
    /// Add the recent releases, with how likely each loads on each client
    #[arg(long)]
    pub releases: bool,
    /// How many releases --releases lists (default 10, at most 20)
    #[arg(long, value_name = "N", requires = "releases")]
    pub limit: Option<usize>,
}

/// The releases `--releases` lists when `--limit` is not given.
const DEFAULT_RELEASES: usize = 10;

/// `info`'s data.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct InfoData {
    /// The argument exactly as given.
    pub query: String,
    #[serde(rename = "ref")]
    pub r#ref: Ref,
    pub name: Option<String>,
    pub catalog: Option<CatalogInfo>,
    /// Where it is installed. For a catalog name with a build per client family, every
    /// build's records, whichever build or name was asked.
    pub installed: Vec<InstalledInfo>,
    pub latest: Option<Latest>,
    /// For a catalog name with a build per client family (M3-D16), each selected
    /// client's own build, by target id, whichever build or name was asked; a client no
    /// build covers is left out. `null` for every other addon.
    pub builds: Option<BTreeMap<String, ClientBuild>>,
    /// What the addon is, as its source describes it, with its project page; `null` when
    /// the ref names no project on GitHub, WoWInterface, Tukui or WowAce.
    pub about: Option<About>,
    /// Why `about` is `null`, or holds only what the ref gives (`homepage`); `null` when
    /// the source answered (now, or within `ABOUT_RECHECK_INTERVAL`).
    pub about_unavailable: Option<AboutUnavailable>,
    pub offline: bool,
    /// `--changelog` only: the notes of the releases newer than the oldest installed one
    /// (the latest's alone when none records a release), or `null`. Omitted without
    /// `--changelog`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changelog: Option<Option<Changelog>>,
    /// Why `changelog` is `null`; omitted when `changelog` is absent or holds notes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changelog_unavailable: Option<ChangelogUnavailable>,
    /// `--changelog` only: the installed release's own notes when every installed copy is
    /// the newest stable release (so `changelog` lists none), else `null`. Omitted
    /// without `--changelog`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installed_changelog: Option<Option<Changelog>>,
    /// `--releases` only: the source's recent releases, newest first, at most `--limit`,
    /// from one listing request; `null` when it lists none (`releases_unavailable` says
    /// why). Omitted without `--releases`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub releases: Option<Option<Vec<ListedRelease>>>,
    /// Why `releases` is `null`; omitted when `releases` is absent or lists releases.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub releases_unavailable: Option<ReleasesUnavailable>,
}

/// One client's own build of a catalog name with a build per client family.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ClientBuild {
    /// The ref `install <name> -t <id>` resolves to on this client.
    #[serde(rename = "ref")]
    pub r#ref: Ref,
    /// How likely this build's newest stable release is to load on this client, judged
    /// as `latest.compat` is, with this build's own catalog families. `null` when its
    /// releases could not be read: offline with nothing remembered, or a failed fetch,
    /// which `warnings` reports.
    pub compat: Option<LoadHint>,
}

/// One release `--releases` lists: what `install --version <version>` installs.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ListedRelease {
    pub version: String,
    /// When its source published it; `null` when the listing gives no date (WowAce).
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub published_at: Option<jiff::Timestamp>,
    /// `beta` for a GitHub prerelease; WowAce lists its stable tags only.
    pub channel: Channel,
    /// The release id a plan of `install --version <version>` names.
    pub release_id: String,
    /// Its archives by file name, as the listing names them (WowAce: the tree omaddons
    /// packs).
    pub assets: Vec<String>,
    /// For each selected client, how likely it is to load: `latest.compat`'s judgment
    /// (the newest stable release's own, when it is listed), from what plans proved, the
    /// release's own metadata, the archives' names and the catalog's families. Another
    /// GitHub release's `release.json` is read where the memo does not hold it, at most
    /// `INFO_RELEASES_METADATA_MAX` a listing, newest first, so it may be `declared`; a
    /// release past that is judged without it. A hint only: `install` verifies every TOC.
    pub compat: std::collections::BTreeMap<String, LoadHint>,
}

/// Why `--releases` lists nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ReleasesUnavailable {
    pub reason: ReleasesUnavailableReason,
}

/// What kept a source from listing its releases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReleasesUnavailableReason {
    /// The source serves only its latest release (WoWInterface, Tukui, `url:`, `git:`,
    /// a local archive or folder), or the ref names one fixed build (a WowAce revision).
    SourceListsLatestOnly,
    /// The source is turned off in config.toml, or not in this build (CurseForge, Wago).
    SourceDisabled,
    /// `--offline`: no listing is ever kept, so nothing is asked.
    Offline,
    /// The source knows no such project.
    NotFound,
    /// GitHub's REST budget is spent.
    RateLimited,
    /// The request failed.
    FetchFailed,
}

impl ReleasesUnavailableReason {
    fn of(error: &Error) -> Self {
        match error.code {
            ErrorCode::Offline => Self::Offline,
            ErrorCode::RateLimited => Self::RateLimited,
            ErrorCode::NotFound => Self::NotFound,
            ErrorCode::SourceDisabled => Self::SourceDisabled,
            _ => Self::FetchFailed,
        }
    }

    /// The human view's words.
    fn words(self) -> &'static str {
        match self {
            Self::SourceListsLatestOnly => "its source serves only its latest release",
            Self::SourceDisabled => "not listed (its source is disabled)",
            Self::Offline => "not listed (offline)",
            Self::NotFound => "its source knows no such project",
            Self::RateLimited => "not listed (GitHub's API budget is spent)",
            Self::FetchFailed => "its source did not answer",
        }
    }
}

/// What an addon is, as its source describes it (`sources::about`), made safe to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct About {
    /// What its source calls the project: GitHub's repository name, WoWInterface's
    /// title, Tukui's name; `null` when it says none, and for WowAce, which describes no
    /// project. Display text from a third party, never the addon's `name`: an install
    /// and a match go by `name` and `ref` alone, and a TOC's title may differ.
    pub title: Option<String>,
    /// One line about it: GitHub's description, Tukui's `small_desc`. WoWInterface's
    /// description is a page, not a line, so it gives none.
    pub summary: Option<String>,
    pub author: Option<String>,
    /// The project's page, built from the ref alone (never from a TOC's `X-Website`), on
    /// `github.com`, `www.wowinterface.com`, `tukui.org` or `www.wowace.com`.
    pub homepage: Option<String>,
    /// When it last changed, as its source says: GitHub's last push, WoWInterface's
    /// file date, Tukui's last update.
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub updated_at: Option<jiff::Timestamp>,
    /// WoWInterface's downloads or GitHub's stars.
    pub popularity: Option<Popularity>,
}

/// Why `about` is missing, or holds only its `homepage`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AboutUnavailable {
    pub reason: AboutUnavailableReason,
}

/// What kept a source's description from `about`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AboutUnavailableReason {
    /// The ref names no project page: `url:`, `file:`, `git:` off GitHub, CurseForge or
    /// Wago (`about` is `null`).
    SourceHasNoMetadata,
    /// The source describes no project (WowAce): the page alone.
    NotSupported,
    /// The source is turned off in config.toml.
    SourceDisabled,
    /// `--offline`, and nothing is remembered.
    Offline,
    /// The source knows no such project (a deleted or private repository).
    NotFound,
    /// GitHub's REST budget is spent.
    RateLimited,
    /// The request failed, and nothing is remembered.
    FetchFailed,
}

impl AboutUnavailableReason {
    fn of(error: &Error) -> Self {
        match error.code {
            ErrorCode::Offline => Self::Offline,
            ErrorCode::RateLimited => Self::RateLimited,
            ErrorCode::SourceDisabled => Self::SourceDisabled,
            _ => Self::FetchFailed,
        }
    }

    /// The human view's words; `None` when `about`'s absence says it already.
    fn words(self) -> Option<&'static str> {
        match self {
            Self::SourceHasNoMetadata | Self::NotSupported => None,
            Self::SourceDisabled => Some("not checked (its source is disabled)"),
            Self::Offline => Some("not checked (offline)"),
            Self::NotFound => Some("its source knows no such project"),
            Self::RateLimited => Some("not checked (GitHub's API budget is spent)"),
            Self::FetchFailed => Some("its source did not answer"),
        }
    }
}

/// The TOC an installed addon's own folder loads on its client, as the client reads it
/// (conditional lines evaluated), made safe to show: UI escapes, control characters and
/// characters that hide text removed, each string cut at `TOC_TEXT_MAX_CHARS` (then `…`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct InstalledToc {
    /// The folder read: the one named like the addon, else its first.
    pub folder: FolderName,
    /// `## Title`, as this client shows it, plain.
    pub title_plain: Option<String>,
    /// `## Notes`, plain.
    pub notes: Option<String>,
    pub author: Option<String>,
    pub version: Option<String>,
    pub interfaces: Vec<u32>,
    /// `X-Website` as the author wrote it: text to show, never a link omaddons
    /// follows or offers (`about.homepage` is the project's page).
    pub website: Option<String>,
    /// The folders it requires on this client.
    pub dependencies: Vec<String>,
    /// `## OptionalDeps` on this client.
    pub optional_deps: Vec<String>,
}

impl InstalledToc {
    /// `toc`, read from `folder`, made safe.
    fn of(folder: FolderName, toc: crate::inventory::TocSummary) -> Self {
        Self {
            folder,
            title_plain: toc_text(toc.title.as_deref()),
            notes: toc_text(toc.notes.as_deref()),
            author: toc_text(toc.author.as_deref()),
            version: toc_text(toc.version.as_deref()),
            interfaces: toc.interfaces,
            website: toc
                .website
                .as_deref()
                .map(|w| source_line(w, TOC_TEXT_MAX_CHARS, Entities::Keep))
                .filter(|w| !w.is_empty()),
            dependencies: toc.dependencies,
            optional_deps: toc.optional_deps,
        }
    }
}

/// One TOC field, written by the addon's author: its UI escapes (colour codes, textures,
/// atlases, links) removed, then made one safe line cut at `TOC_TEXT_MAX_CHARS` (then
/// `…`); `None` when nothing is left.
pub(super) fn toc_text(raw: Option<&str>) -> Option<String> {
    raw.map(|r| {
        source_line(
            &crate::text::strip_ui_escapes(r),
            TOC_TEXT_MAX_CHARS,
            Entities::Keep,
        )
    })
    .filter(|s| !s.is_empty())
}

/// The TOC of `addon`'s own folder on `target`: the folder named like it (ignoring
/// case), else its first, as the engine picks it for an adopted version.
fn installed_toc(target: &Target, addon: &str, folders: &[FolderName]) -> Option<InstalledToc> {
    let folder = folders
        .iter()
        .find(|f| f.as_str().eq_ignore_ascii_case(addon))
        .or_else(|| folders.first())?;
    crate::inventory::folder_toc(target, folder).map(|toc| InstalledToc::of(folder.clone(), toc))
}

/// The catalog entry.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct CatalogInfo {
    pub name: String,
    /// The variant shown, when the name has several (M3-D16). Omitted for an entry
    /// without a variant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    pub aliases: Vec<String>,
    pub families: Vec<Family>,
    pub folders: Vec<FolderName>,
    pub notes: Option<String>,
    /// The name's other variants, and the families each is for; omitted when none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<CatalogVariant>,
}

/// Another variant of a catalog name.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct CatalogVariant {
    pub variant: String,
    pub families: Vec<Family>,
}

/// One installed record.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct InstalledInfo {
    pub target: TargetRef,
    pub version: String,
    pub version_confidence: VersionConfidence,
    pub channel: Channel,
    pub pinned: bool,
    pub state: AddonState,
    /// `explicit` when a user asked for it, `dependency` when only the resolver did.
    pub reason: AddonReason,
    /// The addons that require it here, sorted.
    pub required_by: Vec<String>,
    /// A dependency nothing requires any more.
    pub orphan: bool,
    /// Installed under `--any-flavor` on this client.
    pub any_flavor: bool,
    pub folders: Vec<FolderName>,
    /// The release's folders this client does not load, left out of the install, with
    /// why (as `folders.skipped` showed them).
    pub left_out: Vec<LeftOutFolder>,
    /// The releases `update` passes over here (its skip marks), oldest first; empty when
    /// none is skipped.
    pub skipped_releases: Vec<SkippedRelease>,
    /// The client's `Interface/AddOns` is there and cannot be read (a link that leads
    /// nowhere, a directory this user may not list): the entry is its record's own,
    /// `drift` reports nothing because nothing was compared, `toc` is `null`, and a
    /// warning about the client carries the `io` error and its fix, as in `status`.
    pub addons_unreadable: bool,
    /// Whether its files changed on disk (stat-first, local), with paths under `-v`.
    /// Not checked when `addons_unreadable`: it then reports no change (`clean`, no
    /// files), which says nothing about the folders, and no folder is called missing.
    pub drift: DriftSummary,
    /// The TOC its own folder loads here; `null` when that folder is missing, is a
    /// symlink or cannot be read, or holds no TOC this client loads.
    pub toc: Option<InstalledToc>,
    #[schemars(schema_with = "crate::contract::schema::timestamp")]
    pub installed_at: jiff::Timestamp,
    pub tx: TxId,
    /// `-v` only: the record file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_path: Option<PathBuf>,
}

/// The newest stable release.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Latest {
    pub version: String,
    pub release_id: String,
    pub channel: Channel,
    /// release.json flavor names, when the release has them.
    pub flavors: Vec<String>,
    /// The selected targets it is `verified`, `declared` or `likely` to load on, sorted.
    pub targets: Vec<String>,
    /// For each selected target, how likely it is to load ([`judge`]). A hint only:
    /// `install` verifies every TOC.
    pub compat: std::collections::BTreeMap<String, LoadHint>,
    /// By target id, for each selected client this release is not made for, the older
    /// release a GitHub look-back finds made for it: what `install` takes there (README,
    /// "A release per client (GitHub look-back)"). Only where `install` would look back:
    /// a `gh:` ref whose newest release declares no build for the client, and whose
    /// metadata names other clients only (`compat` `unlikely`) or which a plan proved
    /// does not load there (`blocked`). The look-back remembered against this release is
    /// used with no request; else, online and only for `unlikely`, one look-back is made
    /// and remembered, so `install` reuses it. `--offline` reports what is remembered. A
    /// client with no such release is left out, so the map is empty off GitHub.
    pub older_releases: BTreeMap<String, OlderRelease>,
    /// `-v` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_urls: Option<Vec<String>>,
}

/// An older release made for one client the newest release is not made for
/// ([`Latest::older_releases`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct OlderRelease {
    pub version: String,
    pub release_id: String,
    /// How likely it is to load on that client ([`judge`]): `declared` by its own
    /// `release.json`, `verified` once a plan proved it.
    pub compat: LoadHint,
}

/// How likely the newest release is to load on one client: `outdated`'s words, plus
/// `blocked` for what a plan proved does not load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LoadHint {
    /// A plan verified a candidate loads here.
    Verified,
    /// Its release metadata names this client.
    Declared,
    /// Nothing says otherwise.
    Likely,
    /// The metadata names other clients only, or the catalog none of its families.
    Unlikely,
    /// A plan verified that no candidate loads here.
    Blocked,
}

impl LoadHint {
    fn likely(self) -> bool {
        matches!(self, Self::Verified | Self::Declared | Self::Likely)
    }
}

/// `set`'s newest stable release on `target`, by the first rule that says something:
/// what plans proved (`facts`); else what its best candidate's metadata says (it
/// describes this very release); else the catalog's `families`, when it lists any (a
/// `git:` or `url:` release carries no metadata); else likely.
pub(crate) fn judge(
    set: &ReleaseSet,
    target: &Target,
    facts: &FactIndex,
    families: &[Family],
) -> LoadHint {
    let candidates = select(set, target, Channel::Stable, None).candidates;
    let Some(best) = candidates.first() else {
        return LoadHint::Unlikely;
    };
    let verdicts: Vec<_> = candidates
        .iter()
        .map(|c| facts.verdict(&c.release_id, &c.asset.filename, target))
        .collect();
    if verdicts.iter().flatten().any(|v| v.loads) {
        return LoadHint::Verified;
    }
    if verdicts.iter().all(|v| v.is_some_and(|v| !v.loads)) {
        return LoadHint::Blocked;
    }
    match rank_confidence(best.rank) {
        Confidence::Declared => LoadHint::Declared,
        Confidence::Unlikely => LoadHint::Unlikely,
        Confidence::Verified | Confidence::Likely if families.is_empty() => LoadHint::Likely,
        Confidence::Verified | Confidence::Likely if families.contains(&target.family) => {
            LoadHint::Likely
        }
        Confidence::Verified | Confidence::Likely => LoadHint::Unlikely,
    }
}

/// How `info` may find a client's older release ([`look_back_way`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LookBackWay {
    /// The look-back remembered against the newest release, and no request: a plan
    /// proved the newest does not load here, and the look-back that plan made says what
    /// does. A verdict alone is no reason to ask.
    Remembered,
    /// The remembered look-back, else (online) one look-back, which is remembered: the
    /// newest's metadata names other clients only, so `install` would look back.
    Asked,
}

/// Whether `info` looks back for `target` from `set`'s newest stable release, and how:
/// the tag a look-back is made against (the newest's), and the way. `None` where
/// `install` would not look back either: a ref that is not GitHub's, a client no
/// `release.json` can name, a newest release declaring a build for the client (that
/// build is the answer, loading or not), or a verdict neither `unlikely` from the
/// newest's metadata nor `blocked`.
fn look_back_way(
    set: &ReleaseSet,
    target: &Target,
    facts: &FactIndex,
    families: &[Family],
    range: Option<NumRange>,
) -> Option<(String, LookBackWay)> {
    if !matches!(set.r#ref, Ref::GitHub { .. }) {
        return None;
    }
    target.family.release_flavor()?;
    let best = select(set, target, Channel::Stable, None)
        .candidates
        .into_iter()
        .next()?;
    let release = set
        .releases
        .iter()
        .find(|r| r.release_id == best.release_id)?;
    let declared = release
        .assets
        .iter()
        .flat_map(|a| &a.flavors)
        .any(|f| declares_client(f, target.family, range));
    if declared {
        return None;
    }
    let way = match judge(set, target, facts, families) {
        LoadHint::Blocked => LookBackWay::Remembered,
        LoadHint::Unlikely if matches!(rank_confidence(best.rank), Confidence::Unlikely) => {
            LookBackWay::Asked
        }
        LoadHint::Verified | LoadHint::Declared | LoadHint::Likely | LoadHint::Unlikely => {
            return None;
        }
    };
    let (_, tag) = split_release_id(&best.release_id)?;
    Some((tag.to_owned(), way))
}

/// The release a look-back found (`found`, one release) as `older_releases` gives it on
/// `target`: its best candidate's version and release id, judged as `latest` is. `None`
/// when it found nothing, or nothing `target` could install.
fn older_release(
    found: Option<&ReleaseSet>,
    target: &Target,
    facts: &FactIndex,
    families: &[Family],
) -> Option<OlderRelease> {
    let found = found?;
    let best = select(found, target, Channel::Stable, None)
        .candidates
        .into_iter()
        .next()?;
    Some(OlderRelease {
        version: best.version,
        release_id: best.release_id,
        compat: judge(found, target, facts, families),
    })
}

/// What [`older_releases`] looks back from.
struct OlderAsk<'a> {
    /// The asked ref, on the stable channel.
    wanted: &'a Wanted,
    /// Its release set, the newest release first among its stable ones.
    set: &'a ReleaseSet,
    targets: &'a [&'a DiscoveredTarget],
    facts: &'a FactIndex,
    families: &'a [Family],
    table: &'a RulesTable,
    /// `--offline`: what is remembered, and no request.
    offline: bool,
}

/// [`Latest::older_releases`]: for each selected client [`look_back_way`] admits, the
/// look-back `install` makes there, through the same cache (the memo first, and what it
/// finds remembered for the next `install`, `outdated` or `info`). Clients of one family
/// share one look-back. A look-back that could not be made reports nothing for its
/// client and leaves a `-v` note: it is no warning, as `about` is none.
fn older_releases(
    cache: &ReleaseCache,
    ask: &OlderAsk<'_>,
    notes: &mut Vec<String>,
) -> BTreeMap<String, OlderRelease> {
    let mut older = BTreeMap::new();
    for d in ask.targets {
        let family = d.target.family;
        let range = ask.table.family_range(family);
        let Some((newest, way)) = look_back_way(ask.set, &d.target, ask.facts, ask.families, range)
        else {
            continue;
        };
        let looked = match (way, ask.offline) {
            (LookBackWay::Asked, false) => {
                cache.client_look_back(ask.wanted, &newest, family, range)
            }
            (LookBackWay::Asked, true) | (LookBackWay::Remembered, _) => cache
                .remembered_look_back(&ask.wanted.r#ref, ask.wanted.channel, family, &newest)
                .map(|(look_back, _)| Ok(look_back)),
        };
        match looked {
            Some(Ok(look_back)) => {
                let found = look_back.found.as_ref();
                if let Some(release) = older_release(found, &d.target, ask.facts, ask.families) {
                    older.insert(d.target.id.clone(), release);
                }
            }
            Some(Err(error)) => notes.push(format!(
                "look-back for {} from {newest}: {}",
                d.target.id, error.message
            )),
            None => {}
        }
    }
    older
}

/// `info`'s outcome.
#[derive(Debug)]
pub struct InfoOutcome {
    data: InfoData,
    warnings: Vec<Warning>,
    /// The fetch failed for an addon known locally.
    partial: bool,
    /// For `-v` log lines: the release memo ignored or not written.
    pub notes: Vec<String>,
}

impl Outcome for InfoOutcome {
    type Data = InfoData;

    fn command(&self) -> &'static str {
        "info"
    }

    fn data(&self) -> &InfoData {
        &self.data
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn partial(&self) -> bool {
        self.partial || self.data.installed.iter().any(|i| i.addons_unreadable)
    }

    fn render_human(&self, w: &mut dyn Write, style: &Style) -> std::io::Result<()> {
        let d = &self.data;
        let name = d.name.as_deref().unwrap_or(&d.query);
        writeln!(w, "{name}  {}", d.r#ref)?;
        if let Some(about) = &d.about {
            if let Some(summary) = &about.summary {
                writeln!(w, "  {summary}")?;
            }
            let mut facts: Vec<String> = Vec::new();
            facts.extend(about.author.as_ref().map(|a| format!("by {a}")));
            facts.extend(about.popularity.map(super::search::popularity_text));
            facts.extend(about.updated_at.map(|t| {
                let day = t
                    .to_zoned(jiff::tz::TimeZone::system())
                    .strftime("%Y-%m-%d");
                format!("updated {day}")
            }));
            facts.extend(about.homepage.clone());
            if !facts.is_empty() {
                writeln!(w, "  {}", facts.join(" · "))?;
            }
        }
        if let Some(words) = d.about_unavailable.and_then(|u| u.reason.words()) {
            writeln!(w, "  about: {words}")?;
        }
        if let Some(c) = &d.catalog {
            let folders: Vec<&str> = c.folders.iter().map(FolderName::as_str).collect();
            let families = |list: &[Family]| -> String {
                list.iter()
                    .map(|f| f.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let variant = c
                .variant
                .as_ref()
                .map(|v| format!(" ({v})"))
                .unwrap_or_default();
            writeln!(
                w,
                "  catalog{variant}: folders {} · families {}",
                folders.join(", "),
                families(&c.families)
            )?;
            for other in &c.variants {
                writeln!(
                    w,
                    "  other build ({}): families {}",
                    other.variant,
                    families(&other.families)
                )?;
            }
        }
        for i in &d.installed {
            let confidence = serde_json::to_value(i.version_confidence)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            let channel = serde_json::to_value(i.channel)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            let drift = match i.drift.state {
                // Nothing was compared: no folder is called missing, and none clean.
                _ if i.addons_unreadable => " · AddOns cannot be read".to_owned(),
                DriftState::Modified => {
                    let files = if i.drift.files == 1 { "file" } else { "files" };
                    format!(" · {} {files} changed on disk", i.drift.files)
                }
                DriftState::Missing => " · a folder is missing".to_owned(),
                DriftState::Unindexed => " · not indexed".to_owned(),
                DriftState::Clean => String::new(),
            };
            let dependency = if i.orphan {
                " · a dependency nothing requires".to_owned()
            } else if i.reason == AddonReason::Dependency {
                format!(" · dependency of {}", i.required_by.join(", "))
            } else {
                String::new()
            };
            let any_flavor = if i.any_flavor {
                " · any flavor (--any-flavor)"
            } else {
                ""
            };
            writeln!(
                w,
                "  {}: {} ({confidence}, {channel}) installed {}{drift}{dependency}{any_flavor}",
                i.target.id,
                i.version,
                super::history::local_time(i.installed_at)
            )?;
            if !i.left_out.is_empty() {
                let left: Vec<String> = i.left_out.iter().map(LeftOutFolder::describe).collect();
                writeln!(w, "    left out: {}", left.join(", "))?;
            }
            // `    skipped: 6.2.5, every release labelled 7.0`: what update passes over.
            if !i.skipped_releases.is_empty() {
                let marks: Vec<String> = i
                    .skipped_releases
                    .iter()
                    .map(|m| match &m.release {
                        Some(_) => m.version.clone(),
                        None => format!("every release labelled {}", m.version),
                    })
                    .collect();
                writeln!(
                    w,
                    "    skipped: {} (update passes over them)",
                    marks.join(", ")
                )?;
            }
        }
        match (&d.latest, d.offline) {
            (Some(l), _) => {
                let not: Vec<&str> = l
                    .compat
                    .iter()
                    .filter(|(_, hint)| !hint.likely())
                    .map(|(id, _)| id.as_str())
                    .collect();
                let likely = l.targets.join(", ");
                let line = match (l.targets.is_empty(), not.is_empty()) {
                    (true, _) => format!(
                        "latest: {} · not likely to load on any client here",
                        l.version
                    ),
                    (false, true) => format!("latest: {} · likely to load on {likely}", l.version),
                    (false, false) => format!(
                        "latest: {} · likely to load on {likely} · not on {}",
                        l.version,
                        not.join(", ")
                    ),
                };
                writeln!(w, "  {line}")?;
                if style.detail() {
                    for (id, hint) in &l.compat {
                        let hint = serde_json::to_value(hint).unwrap_or_default();
                        writeln!(w, "    {id}: {}", hint.as_str().unwrap_or_default())?;
                    }
                }
                // A client an older release is made for: `on era: v1, an older release
                // made for it · declared`.
                for (id, older) in &l.older_releases {
                    let hint = serde_json::to_value(older.compat).unwrap_or_default();
                    writeln!(
                        w,
                        "  on {id}: {}, an older release made for it · {}",
                        older.version,
                        hint.as_str().unwrap_or_default()
                    )?;
                }
            }
            (None, true) => writeln!(w, "  latest: not checked (offline)")?,
            (None, false) => writeln!(w, "  latest: unavailable")?,
        }
        // A client whose build of this name is another one: `on wotlk: its own build
        // wowace:bug-grabber#r152 · likely`.
        for (id, build) in d
            .builds
            .iter()
            .flatten()
            .filter(|(_, b)| b.r#ref != d.r#ref)
        {
            let hint = match build.compat {
                Some(hint) => serde_json::to_value(hint)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default(),
                None if d.offline => "not checked (offline)".to_owned(),
                None => "unavailable".to_owned(),
            };
            writeln!(w, "  on {id}: its own build {} · {hint}", build.r#ref)?;
        }
        match (&d.releases, d.releases_unavailable) {
            (Some(Some(list)), _) if list.is_empty() => writeln!(w, "  releases: none")?,
            (Some(Some(list)), _) => {
                writeln!(w, "  releases:")?;
                let rows: Vec<Vec<String>> = list.iter().map(release_row).collect();
                for line in crate::output::table(&rows).lines() {
                    writeln!(w, "    {line}")?;
                }
            }
            (Some(None), unavailable) => writeln!(
                w,
                "  releases: {}",
                unavailable.map_or("unavailable", |u| u.reason.words())
            )?,
            (None, _) => {}
        }
        if let Some(changelog) = &d.changelog {
            writeln!(w, "  changelog:")?;
            for line in human_lines(changelog.as_ref(), d.changelog_unavailable) {
                writeln!(w, "    {line}")?;
            }
            // Nothing newer: the installed release's own notes, when it is the newest.
            if let Some(Some(own)) = &d.installed_changelog
                && !own.entries.is_empty()
            {
                writeln!(w, "    installed:")?;
                for line in human_lines(Some(own), None) {
                    writeln!(w, "      {line}")?;
                }
            }
        }
        Ok(())
    }
}

/// Runs `info`.
pub fn run(ctx: &Context, args: &InfoArgs) -> Result<InfoOutcome> {
    let limit = check_limit(args)?;
    let world = World::load(ctx)?;
    let verbose = ctx.output.style.detail();
    let mut warnings = world.warnings.clone();
    let (catalog, catalog_warnings) = world.catalog(ctx);
    warnings.extend(catalog_warnings);
    let records = world.records()?;
    let cwd = std::env::current_dir().unwrap_or_default();
    let parsed = parse_ref(
        &world.config.git_hosts,
        &records,
        &catalog,
        &cwd,
        &args.query,
    )
    .map_err(|e| {
        let mut e = aimed_at(e, &ctx.argv, &args.query);
        // A name nothing knows, said as `info` reads it (an installed name counts too),
        // with the parser's fix (`search`); a path that does not exist says so itself.
        let unknown_name = e
            .fix
            .argv()
            .is_some_and(|a| a.get(1).is_some_and(|c| c == "search"));
        if e.code == ErrorCode::NotFound && unknown_name {
            e.message = format!(
                "{} is not installed, not in the catalog, and not a ref",
                args.query
            );
        }
        e
    })?;
    let targets: Vec<&DiscoveredTarget> = world.select_many(ctx)?;
    // A catalog name with variants means the selected client's (one `-t`, else the
    // default target), else its default variant.
    let family = match targets.as_slice() {
        [one] => Some(one.target.family),
        _ => world
            .default_target(&ctx.argv)
            .and_then(Result::ok)
            .map(|d| d.target.family),
    };
    // The one client asked about without a build is `not_found`, as `install` says; the
    // default target's family without one shows the default build.
    let one_client = matches!(targets.as_slice(), [_]);
    let parsed = match family {
        Some(family) => match for_family(&parsed, &catalog, family, &args.query) {
            Ok(own) => own,
            Err(_) if !one_client => parsed,
            Err(error) => return Err(error),
        },
        None => parsed,
    };
    let r = parsed.r#ref.clone();
    // The catalog name with a build per client family this addon is, asked by its name
    // or by any of its builds' refs (omad-8c50i.58).
    let variant_name: Option<String> = parsed
        .catalog_variants
        .clone()
        .or_else(|| catalog.variant_of(&r).map(|e| e.name.clone()));
    // Each selected client's own build of it, by target id.
    let own_builds = variant_name.as_deref().and_then(|name| {
        let clients = targets
            .iter()
            .map(|d| (d.target.id.as_str(), d.target.family));
        catalog.builds(name, clients)
    });
    // Every installed build of a name with variants is this addon, on every target.
    let refs: Vec<Ref> = match &variant_name {
        Some(name) => catalog
            .variants(name)
            .iter()
            .map(|e| e.r#ref.clone())
            .collect(),
        None => vec![r.clone()],
    };

    let mut installed = Vec::new();
    // Each installed release, for the changelog's oldest.
    let mut releases: Vec<Installed<'_>> = Vec::new();
    for d in &targets {
        let Some(record) = records.get(&d.target.id) else {
            continue;
        };
        let Some(key) = d.target.key else { continue };
        let mut report = None;
        // Asked once, of a client that records the addon: an `Interface/AddOns` that
        // cannot be listed leaves its entries the record's own, with no drift checked
        // and so no folder called missing, and one warning about the client that
        // mirrors the `io` error, as `status` and `list` report it (omad-gs0pr).
        let mut unreadable = None;
        for a in record.addons.values().filter(|a| refs.contains(&a.r#ref)) {
            // The changelog is the shown build's: another build's release is no `since`.
            if let Some(release_id) = a.release_id.as_ref().filter(|_| a.r#ref == r) {
                releases.push(Installed {
                    release_id,
                    version: &a.version,
                    installed_at: a.installed_at,
                });
            }
            let addons_unreadable =
                *unreadable.get_or_insert_with(|| match crate::inventory::listable(&d.target) {
                    Ok(()) => false,
                    Err(cause) => {
                        let about = [d.target.id.clone()];
                        warnings.push(Warning::item(&cause.error()).about(about));
                        true
                    }
                });
            // Nothing to report: also what an unreadable client's entry carries, where
            // nothing was compared (`drift` is never `null` in the 1.x contract).
            let unreported = DriftSummary {
                state: DriftState::Clean,
                files: 0,
                folders: None,
            };
            let drift = if addons_unreadable {
                unreported
            } else {
                let report = report.get_or_insert_with(|| {
                    super::drift::report(&world.paths, &d.target, record, DriftMode::Stat)
                });
                report
                    .addons
                    .iter()
                    .find(|r| r.addon.eq_ignore_ascii_case(&a.name))
                    .map_or(unreported, |r| DriftSummary::of(r, verbose))
            };
            installed.push(InstalledInfo {
                target: TargetRef {
                    id: d.target.id.clone(),
                    key,
                },
                version: a.version.clone(),
                version_confidence: a.version_confidence,
                channel: a.channel,
                pinned: a.pinned,
                state: a.state,
                reason: a.reason,
                required_by: a.required_by.clone(),
                orphan: a.is_orphan(),
                any_flavor: a.any_flavor,
                folders: a.folders.clone(),
                left_out: a.left_out.clone(),
                skipped_releases: a.skipped_releases.clone(),
                addons_unreadable,
                drift,
                toc: (!addons_unreadable)
                    .then(|| installed_toc(&d.target, &a.name, &a.folders))
                    .flatten(),
                installed_at: a.installed_at,
                tx: a.tx_id,
                record_path: verbose.then(|| world.paths.target_record(&key)),
            });
        }
    }
    let entry = catalog
        .entries()
        .iter()
        .find(|e| e.r#ref == r)
        .or_else(|| catalog.resolve(&args.query, family));
    let catalog_info = entry.map(|e| CatalogInfo {
        name: e.name.clone(),
        variant: e.variant.clone(),
        aliases: e.aliases.clone(),
        families: e.families.clone(),
        folders: e.folders.clone(),
        notes: e.notes.clone(),
        variants: catalog
            .variants(&e.name)
            .into_iter()
            .filter(|other| other.identity() != e.identity())
            .filter_map(|other| {
                Some(CatalogVariant {
                    variant: other.variant.clone()?,
                    families: other.families.clone(),
                })
            })
            .collect(),
    });
    let name = installed
        .first()
        .and_then(|i| {
            records
                .get(&i.target.id)?
                .addons
                .values()
                .find(|a| refs.contains(&a.r#ref))
                .map(|a| a.name.clone())
        })
        .or_else(|| catalog_info.as_ref().map(|c| c.name.clone()));

    let known_locally = !installed.is_empty() || catalog_info.is_some();
    let net = NetConfig {
        offline: ctx.offline,
        git_hosts: world.config.git_hosts.clone(),
        ..NetConfig::default()
    };
    let log = NetLog::new(&world.paths)?;
    let http = stack(&net, log.clone(), &world.paths);
    let sources = world.sources().with_offline(ctx.offline);
    let registry =
        SourceRegistry::builtin(&sources).with_git(GitRunner::new(&net, log, &world.paths));
    // Read-only: an answer from the last 15 minutes is good enough.
    let freshness = if ctx.offline {
        Freshness::OfflineOnly
    } else if args.refresh {
        Freshness::Refresh
    } else {
        Freshness::Window(SOURCE_RECHECK_MIN_INTERVAL)
    };
    let cache = ReleaseCache::new(
        &world.paths,
        http.as_ref(),
        &registry,
        freshness,
        ctx.command,
        ctx.actor,
    );
    let wanted = Wanted::stable(r.clone());
    // The other builds the selected clients get, read in the asked ref's batch: the
    // freshness window and `--offline` apply to them as to it.
    let mut asks = vec![wanted.clone()];
    for entry in own_builds.iter().flat_map(BTreeMap::values) {
        let other = Wanted::stable(entry.r#ref.clone());
        if !asks.contains(&other) {
            asks.push(other);
        }
    }
    let mut answers = cache.get(&asks);
    let mut answer = |w: &Wanted| {
        answers.remove(w).map_or_else(
            || Err(Error::internal("the fetch returned nothing for the ref")),
            |f| f.set,
        )
    };
    let fetched = answer(&wanted);
    let other_sets: BTreeMap<Ref, Result<ReleaseSet>> = asks
        .iter()
        .skip(1)
        .map(|w| (w.r#ref.clone(), answer(w)))
        .collect();
    // What plans learned, for judging each client (taken before the cache is spent).
    let facts = cache.facts().clone();
    let families = catalog_info
        .as_ref()
        .map_or(&[][..], |c| c.families.as_slice());
    // The look-back `install` makes on each client the newest release is not made for
    // (omad-8c50i.78), before the cache is spent, so what it finds is remembered.
    let mut look_back_notes = Vec::new();
    let older = match &fetched {
        Ok(set) => {
            let ask = OlderAsk {
                wanted: &wanted,
                set,
                targets: &targets,
                facts: &facts,
                families,
                table: &world.table,
                offline: ctx.offline,
            };
            older_releases(&cache, &ask, &mut look_back_notes)
        }
        Err(_) => BTreeMap::new(),
    };
    // `--releases`: one listing request, then the `release.json` of the listed releases
    // but the newest stable one, which `latest` judges (omad-8c50i.79), read before the
    // cache is spent so what is read is remembered.
    let listing = args
        .releases
        .then(|| listed_releases(&registry, &r, http.as_ref()));
    let mut metadata_notes = Vec::new();
    let metadata = match (&listing, &fetched) {
        (Some(Ok(list)), fetched) => {
            let newest_id = fetched
                .as_ref()
                .ok()
                .and_then(|set| newest(set, Channel::Stable))
                .map(|n| n.release_id.clone());
            let others: Vec<&Release> = list
                .iter()
                .take(limit)
                .filter(|l| {
                    newest_id
                        .as_deref()
                        .is_none_or(|id| !same_release(id, &l.release_id))
                })
                .collect();
            cache.release_metadata(&r, &others, &mut metadata_notes)
        }
        _ => BTreeMap::new(),
    };
    // Before any error return: a remembered failure is worth keeping too.
    let remembered = cache.remember(&[]);
    warnings.extend(remembered.warnings);
    let (latest, partial, set) = match fetched {
        Ok(set) => {
            let found = latest(&set, &targets, verbose, &facts, families, older);
            (Some(found), false, Some(set))
        }
        // Offline with nothing remembered: the local part only, as in M1.
        Err(_) if ctx.offline => (None, false, None),
        Err(error) if known_locally => {
            warnings.push(Warning::item(&error));
            (None, true, None)
        }
        Err(error) => return Err(error),
    };
    let latest = latest.flatten();
    let mut notes = remembered.notes;
    notes.extend(look_back_notes);
    // Another build's failure never fails the command: its clients' `compat` is `null`,
    // and (unless offline, where `latest` says nothing either) a warning says why.
    let mut builds_unread = false;
    let builds = own_builds.as_ref().map(|own| {
        let read = ReadBuilds {
            asked: &r,
            latest: latest.as_ref(),
            others: &other_sets,
            facts: &facts,
        };
        if !ctx.offline {
            let unread = read.unread(own);
            builds_unread = !unread.is_empty();
            warnings.extend(unread);
        }
        if let Some(name) = &variant_name {
            notes.extend(own.iter().filter(|(_, e)| e.r#ref != r).map(|(id, e)| {
                super::search::own_build_note(name, id, &e.r#ref, e.variant.as_deref())
            }));
        }
        read.builds(own, &targets)
    });
    // `--releases`: the listing, judged client by client as `latest` is.
    let (listed, listed_unavailable) = match listing {
        Some(Ok(list)) => {
            let judged = Judged {
                r: &r,
                targets: &targets,
                facts: &facts,
                families,
                latest: latest.as_ref(),
                metadata: &metadata,
            };
            (
                Some(Some(
                    list.into_iter()
                        .take(limit)
                        .map(|release| judged.listed(release))
                        .collect(),
                )),
                None,
            )
        }
        Some(Err((reason, error))) => {
            notes.extend(error.map(|e| format!("releases: {}", e.message)));
            (Some(None), Some(ReleasesUnavailable { reason }))
        }
        None => (None, None),
    };
    notes.extend(metadata_notes);
    // `--changelog`: the releases newer than the oldest installed one, and the installed
    // release's own notes when that is the newest (so the first lists none).
    let (changelog, changelog_unavailable, installed_changelog) = if args.changelog {
        let newest_stable = set
            .as_ref()
            .and_then(|s| newest(s, Channel::Stable).map(|r| (s, r)));
        match newest_stable {
            Some((set, release)) => {
                let since = oldest_since(&releases, set);
                let found = changelog_for(&registry, set, release, since.as_deref(), http.as_ref());
                notes.extend(found.diagnostic);
                let own = installed_changelog_for(
                    &registry,
                    set,
                    release,
                    since.as_deref(),
                    http.as_ref(),
                );
                notes.extend(own.diagnostic);
                (
                    Some(found.changelog),
                    found.unavailable,
                    Some(own.changelog),
                )
            }
            None if ctx.offline => (Some(None), Some(ChangelogUnavailable::Offline), Some(None)),
            None if partial => (
                Some(None),
                Some(ChangelogUnavailable::FetchFailed),
                Some(None),
            ),
            None => (
                Some(None),
                Some(ChangelogUnavailable::NoReleases),
                Some(None),
            ),
        }
    } else {
        (None, None, None)
    };
    let asked = AboutAsk {
        offline: ctx.offline,
        refresh: args.refresh,
    };
    let (about, about_unavailable) = about_of(
        &r,
        &registry,
        http.as_ref(),
        &world.paths,
        asked,
        &mut notes,
    );
    Ok(InfoOutcome {
        data: InfoData {
            query: args.query.clone(),
            r#ref: r,
            name,
            catalog: catalog_info,
            installed,
            latest,
            builds,
            about,
            about_unavailable,
            offline: ctx.offline,
            changelog,
            changelog_unavailable,
            installed_changelog,
            releases: listed,
            releases_unavailable: listed_unavailable,
        },
        warnings,
        partial: partial || builds_unread,
        notes,
    })
}

/// What `info` read of a catalog name's builds, for `builds` (omad-8c50i.58): the asked
/// build's `latest`, and the release sets of the other builds its clients get.
struct ReadBuilds<'a> {
    asked: &'a Ref,
    latest: Option<&'a Latest>,
    others: &'a BTreeMap<Ref, Result<ReleaseSet>>,
    facts: &'a FactIndex,
}

impl ReadBuilds<'_> {
    /// Each of `targets` with a build in `own`, by target id: its build's ref, and how
    /// likely that build's newest stable release is to load there. The asked build's
    /// clients keep `latest.compat`'s judgment; another build is judged the same way
    /// from its own release set and its own catalog families. `compat` is `None` for a
    /// build that could not be read, or that has no stable release.
    fn builds(
        &self,
        own: &BTreeMap<String, &crate::resolve::catalog::Entry>,
        targets: &[&DiscoveredTarget],
    ) -> BTreeMap<String, ClientBuild> {
        targets
            .iter()
            .filter_map(|d| {
                let id = &d.target.id;
                let entry = own.get(id)?;
                let compat = if &entry.r#ref == self.asked {
                    self.latest.and_then(|l| l.compat.get(id).copied())
                } else {
                    match self.others.get(&entry.r#ref) {
                        Some(Ok(set)) => newest(set, Channel::Stable)
                            .map(|_| judge(set, &d.target, self.facts, &entry.families)),
                        _ => None,
                    }
                };
                let build = ClientBuild {
                    r#ref: entry.r#ref.clone(),
                    compat,
                };
                Some((id.clone(), build))
            })
            .collect()
    }

    /// One warning for each other build whose fetch failed, about the clients it is for:
    /// the fetch's own error, as `latest`'s failure is reported.
    fn unread(&self, own: &BTreeMap<String, &crate::resolve::catalog::Entry>) -> Vec<Warning> {
        self.others
            .iter()
            .filter_map(|(build, set)| {
                let error = set.as_ref().err()?;
                let about: Vec<String> = own
                    .iter()
                    .filter(|(_, e)| &e.r#ref == build)
                    .map(|(id, _)| id.clone())
                    .collect();
                let mut warning = Warning::item(error).about(about);
                if !warning.message.contains(&build.to_string()) {
                    warning.message = format!("{build}: {}", warning.message);
                }
                Some(warning)
            })
            .collect()
    }
}

/// One listed release in the human view: its version, day, channel and where it is
/// likely to load (`v2  2026-10-28  stable  likely on retail · not on classic`).
fn release_row(l: &ListedRelease) -> Vec<String> {
    let day = l.published_at.map_or_else(
        || "-".to_owned(),
        |t| {
            t.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d")
                .to_string()
        },
    );
    let channel = serde_json::to_value(l.channel)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    let (likely, not): (Vec<_>, Vec<_>) = l.compat.iter().partition(|(_, hint)| hint.likely());
    let ids = |list: Vec<(&String, &LoadHint)>| -> String {
        list.into_iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let fits = match (likely.is_empty(), not.is_empty()) {
        (true, true) => String::new(),
        (true, false) => "not likely to load on any client here".to_owned(),
        (false, true) => format!("likely on {}", ids(likely)),
        (false, false) => format!("likely on {} · not on {}", ids(likely), ids(not)),
    };
    vec![l.version.clone(), day, channel, fits]
}

/// `--limit` within 1..=`INFO_RELEASES_MAX` (`usage` otherwise, before anything is read,
/// the fix using the bound), or the default.
fn check_limit(args: &InfoArgs) -> Result<usize> {
    let limit = args.limit.unwrap_or(DEFAULT_RELEASES);
    if (1..=INFO_RELEASES_MAX).contains(&limit) {
        return Ok(limit);
    }
    let bound = if limit == 0 { 1 } else { INFO_RELEASES_MAX };
    Err(Error::new(
        ErrorCode::Usage,
        format!("--limit takes 1 to {INFO_RELEASES_MAX}, not {limit}"),
        Suggestion::command([
            "omaddons".to_owned(),
            "info".to_owned(),
            args.query.clone(),
            "--releases".to_owned(),
            "--limit".to_owned(),
            bound.to_string(),
        ]),
    ))
}

/// `r`'s recent releases from its source, newest first: the reason they are not listed
/// otherwise, with the error behind it when there was one.
fn listed_releases(
    registry: &SourceRegistry,
    r: &Ref,
    http: &dyn Http,
) -> std::result::Result<Vec<Release>, (ReleasesUnavailableReason, Option<Error>)> {
    let Some(source) = registry.get(SourceId::of(r)) else {
        return Err((ReleasesUnavailableReason::SourceDisabled, None));
    };
    match source.releases(r, http) {
        None => Err((ReleasesUnavailableReason::SourceListsLatestOnly, None)),
        Some(Ok(list)) => Ok(list),
        Some(Err(error)) => Err((ReleasesUnavailableReason::of(&error), Some(error))),
    }
}

/// What judges each listed release on each selected client.
struct Judged<'a> {
    r: &'a Ref,
    targets: &'a [&'a DiscoveredTarget],
    facts: &'a FactIndex,
    families: &'a [Family],
    /// The newest stable release, judged from its own metadata.
    latest: Option<&'a Latest>,
    /// Other listed releases as their own metadata describes them, by release id
    /// ([`ReleaseCache::release_metadata`]).
    metadata: &'a BTreeMap<String, Release>,
}

impl Judged<'_> {
    /// `release` as `--releases` lists it. The newest stable release keeps `latest`'s
    /// judgment, which read its metadata; any other is judged alone, as a stable release,
    /// since how likely it is to load does not depend on its channel: by its own metadata
    /// where it is known (omad-8c50i.79), else by what the listing names.
    fn listed(&self, release: Release) -> ListedRelease {
        let newest = self
            .latest
            .filter(|l| same_release(&l.release_id, &release.release_id));
        let described = self.metadata.get(&release.release_id).unwrap_or(&release);
        let alone = ReleaseSet {
            r#ref: self.r.clone(),
            releases: vec![Release {
                channel: Channel::Stable,
                ..described.clone()
            }],
        };
        let compat = self
            .targets
            .iter()
            .map(|d| {
                let hint = newest
                    .and_then(|l| l.compat.get(&d.target.id).copied())
                    .unwrap_or_else(|| judge(&alone, &d.target, self.facts, self.families));
                (d.target.id.clone(), hint)
            })
            .collect();
        ListedRelease {
            assets: release.assets.iter().map(|a| a.filename.clone()).collect(),
            version: release.version,
            published_at: release.published_at,
            channel: release.channel,
            release_id: release.release_id,
            compat,
        }
    }
}

/// How `info` may ask a source about a project.
#[derive(Debug, Clone, Copy)]
struct AboutAsk {
    /// `--offline`: the memo's answer, whatever its age, or nothing.
    offline: bool,
    /// `--refresh`: ask even inside `ABOUT_RECHECK_INTERVAL`.
    refresh: bool,
}

/// `about` and `about_unavailable` for `r`. The page comes from the ref; the rest from
/// the about memo inside `ABOUT_RECHECK_INTERVAL` (any age offline), else from one
/// request to the project's source, which the memo then keeps (a project the source
/// does not know too). A failed request falls back to the memo's older answer when it
/// has one. Never a warning and never partial: what is missing says why, and `-v` notes
/// the failure.
fn about_of(
    r: &Ref,
    registry: &SourceRegistry,
    http: &dyn crate::net::Http,
    paths: &crate::state::paths::Paths,
    ask: AboutAsk,
    notes: &mut Vec<String>,
) -> (Option<About>, Option<AboutUnavailable>) {
    let unavailable = |reason| Some(AboutUnavailable { reason });
    let Some(project) = Project::of(r) else {
        return (
            None,
            unavailable(AboutUnavailableReason::SourceHasNoMetadata),
        );
    };
    let page_only = About {
        title: None,
        summary: None,
        author: None,
        homepage: project.homepage(),
        updated_at: None,
        popularity: None,
    };
    if !project.described() {
        return (
            Some(page_only),
            unavailable(AboutUnavailableReason::NotSupported),
        );
    }
    if !registry.enabled().contains(&project.source()) {
        return (
            Some(page_only),
            unavailable(AboutUnavailableReason::SourceDisabled),
        );
    }
    let (memo, note) = about_memo::load(paths);
    notes.extend(note);
    let key = project.key();
    let remembered = memo.entries.get(&key);
    let now = jiff::Timestamp::now();
    let fresh = remembered
        .filter(|e| ask.offline || (!ask.refresh && e.fresh(now, ABOUT_RECHECK_INTERVAL)));
    let entry = match (fresh, ask.offline) {
        (Some(entry), _) => entry.clone(),
        (None, true) => {
            return (
                Some(page_only),
                unavailable(AboutUnavailableReason::Offline),
            );
        }
        (None, false) => match about::fetch(project, registry, http) {
            Ok(found) => {
                let entry = AboutEntry {
                    fetched_at: now,
                    found,
                };
                notes.extend(about_memo::record(
                    paths,
                    &key,
                    entry.clone(),
                    ABOUT_MEMO_MAX_ENTRIES,
                ));
                entry
            }
            Err(error) => {
                notes.push(format!("about {key}: {}", error.message));
                match remembered {
                    Some(older) => older.clone(),
                    None => {
                        return (
                            Some(page_only),
                            unavailable(AboutUnavailableReason::of(&error)),
                        );
                    }
                }
            }
        },
    };
    match entry.found {
        Some(facts) => (
            Some(About {
                title: facts.title,
                summary: facts.summary,
                author: facts.author,
                updated_at: facts.updated_at,
                popularity: facts.popularity,
                ..page_only
            }),
            None,
        ),
        None => (
            Some(page_only),
            unavailable(AboutUnavailableReason::NotFound),
        ),
    }
}

/// The newest stable release and the targets with a candidate for it, with the older
/// releases look-backs found for other clients (`older`, [`older_releases`]); `None`
/// when the source lists no stable release.
fn latest(
    set: &ReleaseSet,
    targets: &[&DiscoveredTarget],
    verbose: bool,
    facts: &FactIndex,
    families: &[Family],
    older: BTreeMap<String, OlderRelease>,
) -> Option<Latest> {
    let release = newest(set, Channel::Stable)?;
    let mut flavors: Vec<String> = release
        .assets
        .iter()
        .flat_map(|a| a.flavors.iter().map(|f| f.flavor.clone()))
        .collect();
    flavors.sort();
    flavors.dedup();
    let compat: std::collections::BTreeMap<String, LoadHint> = targets
        .iter()
        .map(|d| (d.target.id.clone(), judge(set, &d.target, facts, families)))
        .collect();
    let likely: Vec<String> = compat
        .iter()
        .filter(|(_, hint)| hint.likely())
        .map(|(id, _)| id.clone())
        .collect();
    let urls = verbose.then(|| {
        release
            .assets
            .iter()
            .filter_map(|a| match &a.location {
                crate::model::AssetLocation::Url(url) => Some(url.clone()),
                // A token URL exists only at download time: show where it comes from.
                crate::model::AssetLocation::Deferred {
                    source: crate::sources::SourceId::Tukui,
                    key,
                } => Some(crate::sources::tukui::canonical_url(key)),
                _ => None,
            })
            .collect()
    });
    Some(Latest {
        version: release.version.clone(),
        release_id: release.release_id.clone(),
        channel: release.channel,
        flavors,
        targets: likely,
        compat,
        older_releases: older,
        asset_urls: urls,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `--changelog` with nothing newer: "no newer release notes", then the installed
    /// release's own notes under "installed:"; with no notes at all, as before.
    #[test]
    fn the_human_view_names_the_installed_notes() {
        use crate::sources::SourceId;
        use crate::sources::changelog::ChangelogEntry;
        let changelog = |entries: Vec<ChangelogEntry>| Changelog {
            source: SourceId::Github,
            entries,
            truncated: false,
            more_url: Some("https://github.com/o/foo/releases/tag/v2".to_owned()),
        };
        let outcome = |changelog, changelog_unavailable, installed_changelog| InfoOutcome {
            data: InfoData {
                query: "foo".to_owned(),
                r#ref: "gh:o/foo".parse().unwrap(),
                name: Some("Foo".to_owned()),
                catalog: None,
                installed: Vec::new(),
                latest: None,
                builds: None,
                about: None,
                about_unavailable: None,
                offline: false,
                changelog,
                changelog_unavailable,
                installed_changelog,
                releases: None,
                releases_unavailable: None,
            },
            warnings: Vec::new(),
            partial: false,
            notes: Vec::new(),
        };
        let rendered = |o: InfoOutcome| {
            let mut out = Vec::new();
            o.render_human(&mut out, &Style::default()).unwrap();
            String::from_utf8(out).unwrap()
        };
        let own = ChangelogEntry {
            version: "v2".to_owned(),
            published_at: Some("2026-11-02T00:00:00Z".parse().unwrap()),
            text: "Fixed the bar.\nFaster.".to_owned(),
        };
        insta::assert_snapshot!(
            "info_installed_notes",
            rendered(outcome(
                Some(Some(changelog(Vec::new()))),
                None,
                Some(Some(changelog(vec![own]))),
            ))
        );
        insta::assert_snapshot!(
            "info_no_notes",
            rendered(outcome(
                Some(None),
                Some(ChangelogUnavailable::NotSupported),
                Some(None),
            ))
        );
    }

    /// A TOC field is the author's text: one safe line, its UI escapes, controls and
    /// hidden characters gone, cut at the cap, and nothing when nothing is left.
    #[test]
    fn a_toc_field_is_one_safe_line() {
        let long = "x".repeat(TOC_TEXT_MAX_CHARS + 50);
        let cut = format!("{}…", "x".repeat(TOC_TEXT_MAX_CHARS));
        let cases: &[(&str, Option<&str>)] = &[
            (
                "|cff33ff99Details!|r Damage Meter",
                Some("Details! Damage Meter"),
            ),
            ("Says\u{202e} hi\u{7}\nthere", Some("Says hi there")),
            ("|TInterface\\Icons\\x:16|t", None),
            ("   ", None),
            ("", None),
            ("a || b", Some("a | b")),
            (&long, Some(&cut)),
        ];
        for (raw, want) in cases {
            assert_eq!(toc_text(Some(raw)).as_deref(), *want, "{raw:?}");
        }
        assert_eq!(toc_text(None), None);
    }

    /// omad-8c50i.58: `builds` over fixed release sets. The asked build's clients keep
    /// `latest.compat`; another build is judged from its own set with its own families;
    /// a build that could not be read is `None` with one warning about its clients; a
    /// client no build covers is left out.
    #[test]
    fn builds_judges_each_client_by_its_own_build() {
        use crate::model::{Asset, AssetLocation};
        use crate::resolve::catalog::Catalog;

        const MODERN: &str = "wowace:bug-grabber";
        const R152: &str = "wowace:bug-grabber#r152";
        const R130: &str = "wowace:bug-grabber#r130";
        let client = |id: &str, family: Family| {
            let mut target = crate::engine::testing::target(&PathBuf::from(format!("/c/{id}")));
            target.id = id.to_owned();
            target.family = family;
            DiscoveredTarget {
                target,
                default_id: id.to_owned(),
                qualifier: "test".into(),
                source: crate::discover::DiscoverySource::Scan,
                not_launched_since: None,
            }
        };
        let clients = [
            client("retail", Family::Mainline),
            client("wotlk", Family::WrathLegacy),
            client("tbc", Family::TbcLegacy),
            client("cata", Family::CataLegacy),
        ];
        let targets: Vec<&DiscoveredTarget> = clients.iter().collect();
        let catalog = Catalog::builtin().unwrap();
        let own = catalog
            .builds(
                "buggrabber",
                targets
                    .iter()
                    .map(|d| (d.target.id.as_str(), d.target.family)),
            )
            .unwrap();
        // One stable release with one archive that says nothing of its clients.
        let set = |r: &str| ReleaseSet {
            r#ref: r.parse().unwrap(),
            releases: vec![Release {
                release_id: format!("{r}@1"),
                version: "1".into(),
                channel: Channel::Stable,
                published_at: None,
                assets: vec![Asset {
                    filename: "tree.zip".into(),
                    location: AssetLocation::Url("https://example.invalid/tree.zip".into()),
                    size: None,
                    expected_hash: None,
                    flavors: Vec::new(),
                    name_flavors: Vec::new(),
                    nolib: false,
                }],
                changelog_url: None,
                notes: None,
                name_hint: None,
                revision: None,
            }],
        };
        let no_releases = |r: &str| ReleaseSet {
            r#ref: r.parse().unwrap(),
            releases: Vec::new(),
        };
        let failed = || Error::new(ErrorCode::Network, "HTTP 500", Suggestion::text("retry"));
        let facts = FactIndex::default();
        let latest = Latest {
            version: "v12".into(),
            release_id: format!("{MODERN}@v12"),
            channel: Channel::Stable,
            flavors: Vec::new(),
            targets: vec!["retail".into()],
            compat: [
                ("retail".to_owned(), LoadHint::Verified),
                ("wotlk".to_owned(), LoadHint::Unlikely),
                ("tbc".to_owned(), LoadHint::Unlikely),
                ("cata".to_owned(), LoadHint::Unlikely),
            ]
            .into(),
            older_releases: BTreeMap::new(),
            asset_urls: None,
        };
        let build = |r: &str, compat: Option<LoadHint>| ClientBuild {
            r#ref: r.parse().unwrap(),
            compat,
        };
        let key = |r: &str| -> Ref { r.parse().unwrap() };
        // (case, the ref asked, latest, the other builds' sets, each client's build, the
        // clients warned about)
        type Others = BTreeMap<Ref, Result<ReleaseSet>>;
        type Case<'a> = (
            &'a str,
            &'a str,
            Option<&'a Latest>,
            Others,
            Vec<(&'a str, ClientBuild)>,
            Vec<Vec<&'a str>>,
        );
        let cases: Vec<Case<'_>> = vec![
            (
                "asked_by_the_modern_build",
                MODERN,
                Some(&latest),
                [(key(R152), Ok(set(R152))), (key(R130), Ok(set(R130)))].into(),
                vec![
                    ("retail", build(MODERN, Some(LoadHint::Verified))),
                    ("tbc", build(R130, Some(LoadHint::Likely))),
                    ("wotlk", build(R152, Some(LoadHint::Likely))),
                ],
                Vec::new(),
            ),
            (
                "a_build_whose_fetch_failed",
                MODERN,
                Some(&latest),
                [(key(R152), Err(failed())), (key(R130), Ok(set(R130)))].into(),
                vec![
                    ("retail", build(MODERN, Some(LoadHint::Verified))),
                    ("tbc", build(R130, Some(LoadHint::Likely))),
                    ("wotlk", build(R152, None)),
                ],
                vec![vec!["wotlk"]],
            ),
            (
                "a_build_with_no_stable_release",
                MODERN,
                Some(&latest),
                [
                    (key(R152), Ok(no_releases(R152))),
                    (key(R130), Ok(set(R130))),
                ]
                .into(),
                vec![
                    ("retail", build(MODERN, Some(LoadHint::Verified))),
                    ("tbc", build(R130, Some(LoadHint::Likely))),
                    ("wotlk", build(R152, None)),
                ],
                Vec::new(),
            ),
            (
                "the_asked_build_unread",
                MODERN,
                None,
                [(key(R152), Ok(set(R152))), (key(R130), Ok(set(R130)))].into(),
                vec![
                    ("retail", build(MODERN, None)),
                    ("tbc", build(R130, Some(LoadHint::Likely))),
                    ("wotlk", build(R152, Some(LoadHint::Likely))),
                ],
                Vec::new(),
            ),
        ];
        for (case, asked, latest, others, expected, warned) in cases {
            let asked = key(asked);
            let read = ReadBuilds {
                asked: &asked,
                latest,
                others: &others,
                facts: &facts,
            };
            let expected: BTreeMap<String, ClientBuild> = expected
                .into_iter()
                .map(|(id, b)| (id.to_owned(), b))
                .collect();
            assert_eq!(read.builds(&own, &targets), expected, "{case}");
            let warnings = read.unread(&own);
            let about: Vec<Vec<&str>> = warnings
                .iter()
                .map(|w| w.targets.iter().map(String::as_str).collect())
                .collect();
            assert_eq!(about, warned, "{case}");
            for w in &warnings {
                assert!(w.message.starts_with(R152), "{case}: {}", w.message);
            }
        }
        // Asked by the 3.3.5a build: its client keeps `latest`'s word, retail is judged
        // from the modern build's own set.
        let asked = key(R152);
        let latest_r152 = Latest {
            release_id: format!("{R152}@r152"),
            compat: [("wotlk".to_owned(), LoadHint::Declared)].into(),
            ..latest.clone()
        };
        let others: Others = [(key(MODERN), Ok(set(MODERN))), (key(R130), Ok(set(R130)))].into();
        let read = ReadBuilds {
            asked: &asked,
            latest: Some(&latest_r152),
            others: &others,
            facts: &facts,
        };
        let builds = read.builds(&own, &targets);
        assert_eq!(
            (builds["wotlk"].compat, builds["retail"].compat),
            (Some(LoadHint::Declared), Some(LoadHint::Likely))
        );
        assert_eq!(builds["retail"].r#ref.to_string(), MODERN);
        assert!(!builds.contains_key("cata"), "no build covers 4.3.4");
    }

    /// omad-8c50i.78: `info` looks back for a client only where `install` would: a
    /// `gh:` ref whose newest release declares no build for a client a `release.json`
    /// can name, and whose metadata names other clients only (asked: the memo, else one
    /// look-back) or which a plan proved does not load there (the memo only). What the
    /// look-back found is reported with its own verdict.
    #[test]
    fn info_looks_back_only_where_install_would() {
        use crate::model::{Asset, AssetFlavor, AssetLocation, FlavorHint, FlavorSource};
        use crate::state::memo::{CandidateFact, VerdictFact};

        let client = |id: &str, family: Family, version: &str, interface: u32| {
            let mut target = crate::engine::testing::target(&PathBuf::from(format!("/c/{id}")));
            target.id = id.to_owned();
            target.family = family;
            target.version = version.parse().unwrap();
            target.interface = interface;
            target.refresh_rules(&RulesTable::builtin());
            target
        };
        let retail = client("retail", Family::Mainline, "12.1.5.70391", 120_105);
        let era = client("era", Family::Vanilla, "1.15.9.70003", 11_509);
        let cata = client("cata", Family::CataLegacy, "4.3.4.15595", 40_300);
        let declared = |flavors: &[(&str, u32)]| -> Vec<AssetFlavor> {
            flavors
                .iter()
                .map(|(flavor, interface)| AssetFlavor {
                    flavor: (*flavor).to_owned(),
                    interface: Some(*interface),
                    source: FlavorSource::ReleaseJson,
                })
                .collect()
        };
        // Release `tag` of `r` with one archive, `zip`, its metadata and name hints.
        let set =
            |r: &str, tag: &str, zip: &str, flavors: Vec<AssetFlavor>, hints: Vec<FlavorHint>| {
                ReleaseSet {
                    r#ref: r.parse().unwrap(),
                    releases: vec![Release {
                        release_id: format!("{r}@{tag}"),
                        version: tag.into(),
                        channel: Channel::Stable,
                        published_at: None,
                        assets: vec![Asset {
                            filename: zip.into(),
                            location: AssetLocation::Url(format!("https://example.invalid/{zip}")),
                            size: None,
                            expected_hash: None,
                            flavors,
                            name_flavors: hints,
                            nolib: false,
                        }],
                        changelog_url: None,
                        notes: None,
                        name_hint: None,
                        revision: None,
                    }],
                }
            };
        const VUH: &str = "gh:o/vuh";
        let retail_only = set(
            VUH,
            "v2",
            "Vuh.zip",
            declared(&[("mainline", 120_105)]),
            vec![],
        );
        let both = set(
            VUH,
            "v2",
            "Vuh.zip",
            declared(&[("mainline", 120_105), ("classic", 11_509)]),
            vec![],
        );
        let silent = set(VUH, "v2", "Vuh.zip", Vec::new(), Vec::new());
        let named = set(
            VUH,
            "v2",
            "Vuh-retail.zip",
            Vec::new(),
            vec![FlavorHint::Mainline],
        );
        let wowi = set(
            "wowi:25068",
            "v2",
            "Vuh.zip",
            declared(&[("mainline", 120_105)]),
            vec![],
        );
        // What a plan proved of `zip` of v2 on Classic Era.
        let proved = |zip: &str, loads: bool| {
            FactIndex::new(&[CandidateFact {
                release_id: format!("{VUH}@v2"),
                asset: zip.into(),
                sha256: "aa".into(),
                size: 1,
                verdicts: vec![VerdictFact {
                    rules: era.rules.name.clone(),
                    interface: era.interface,
                    loads,
                    out_of_date: false,
                    primary_interface: None,
                    at: "2026-12-07T00:00:00Z".parse().unwrap(),
                    judge: Some(era.judge.clone()),
                }],
                unverified: false,
            }])
        };
        let none = FactIndex::default();
        let mainline_only = [Family::Mainline];
        let asked = Some(("v2".to_owned(), LookBackWay::Asked));
        let remembered = Some(("v2".to_owned(), LookBackWay::Remembered));
        // (case, the release set, the client, what plans proved, catalog families, the way)
        type Case<'a> = (
            &'a str,
            &'a ReleaseSet,
            &'a Target,
            FactIndex,
            &'a [Family],
            Option<(String, LookBackWay)>,
        );
        let cases: Vec<Case<'_>> = vec![
            (
                "declared_for_the_client",
                &retail_only,
                &retail,
                none.clone(),
                &[],
                None,
            ),
            (
                "metadata_names_others_only",
                &retail_only,
                &era,
                none.clone(),
                &[],
                asked.clone(),
            ),
            (
                "a_file_name_names_others_only",
                &named,
                &era,
                none.clone(),
                &[],
                asked.clone(),
            ),
            (
                "proved_not_to_load",
                &retail_only,
                &era,
                proved("Vuh.zip", false),
                &[],
                remembered.clone(),
            ),
            (
                "silent_and_proved_not_to_load",
                &silent,
                &era,
                proved("Vuh.zip", false),
                &[],
                remembered,
            ),
            (
                "proved_to_load",
                &retail_only,
                &era,
                proved("Vuh.zip", true),
                &[],
                None,
            ),
            (
                "declared_but_proved_not_to_load",
                &both,
                &era,
                proved("Vuh.zip", false),
                &[],
                None,
            ),
            ("metadata_silent", &silent, &era, none.clone(), &[], None),
            (
                "the_catalog_names_others_only",
                &silent,
                &era,
                none.clone(),
                &mainline_only,
                None,
            ),
            (
                "a_client_no_release_json_names",
                &retail_only,
                &cata,
                none.clone(),
                &[],
                None,
            ),
            ("not_github", &wowi, &era, none.clone(), &[], None),
        ];
        for (case, set, target, facts, families, expected) in cases {
            let range = RulesTable::builtin().family_range(target.family);
            assert_eq!(
                look_back_way(set, target, &facts, families, range),
                expected,
                "{case}"
            );
        }

        // What a look-back found, with its own verdict; nothing when it found nothing.
        let v1 = set(
            VUH,
            "v1",
            "Vuh-v1.zip",
            declared(&[("classic", 11_509)]),
            vec![],
        );
        assert_eq!(
            older_release(Some(&v1), &era, &none, &[]),
            Some(OlderRelease {
                version: "v1".into(),
                release_id: format!("{VUH}@v1"),
                compat: LoadHint::Declared,
            })
        );
        assert_eq!(older_release(None, &era, &none, &[]), None);
    }

    /// `--limit` is 1 to `INFO_RELEASES_MAX`, 10 when absent; out of range it is
    /// `usage`, its fix the same command at the bound.
    #[test]
    fn the_release_limit_is_bounded() {
        let args = |limit: Option<usize>| InfoArgs {
            query: "dbm".into(),
            releases: true,
            limit,
            ..InfoArgs::default()
        };
        for (limit, want) in [
            (None, Ok(DEFAULT_RELEASES)),
            (Some(1), Ok(1)),
            (Some(INFO_RELEASES_MAX), Ok(INFO_RELEASES_MAX)),
            (Some(0), Err("1")),
            (Some(INFO_RELEASES_MAX + 1), Err("20")),
        ] {
            let got = check_limit(&args(limit)).map_err(|e| {
                assert_eq!(e.code, ErrorCode::Usage, "{limit:?}");
                let argv = e.fix.argv().unwrap_or_default().to_vec();
                assert_eq!(
                    argv[..5],
                    ["omaddons", "info", "dbm", "--releases", "--limit"]
                );
                argv[5].clone()
            });
            assert_eq!(got, want.map_err(str::to_owned), "{limit:?}");
        }
    }

    /// The newest listed release keeps `latest`'s judgment whatever case either id spells
    /// its ref in; an older one is judged alone; each keeps the listing's id.
    #[test]
    fn the_newest_listed_release_keeps_latest_s_judgment_in_any_spelling() {
        let d = DiscoveredTarget {
            target: crate::engine::testing::target(&PathBuf::from("/c/retail")),
            default_id: "retail".into(),
            qualifier: "test".into(),
            source: crate::discover::DiscoverySource::Scan,
            not_launched_since: None,
        };
        let id = d.target.id.clone();
        let targets = [&d];
        let facts = FactIndex::default();
        let latest = Latest {
            version: "v2".into(),
            release_id: "gh:O/R@v2".into(),
            channel: Channel::Stable,
            flavors: Vec::new(),
            targets: vec![id.clone()],
            compat: [(id.clone(), LoadHint::Declared)].into(),
            older_releases: BTreeMap::new(),
            asset_urls: None,
        };
        let r: Ref = "gh:o/r".parse().unwrap();
        let metadata = BTreeMap::new();
        let judged = Judged {
            r: &r,
            targets: &targets,
            facts: &facts,
            families: &[],
            latest: Some(&latest),
            metadata: &metadata,
        };
        let release = |tag: &str| Release {
            release_id: format!("gh:o/r@{tag}"),
            version: tag.into(),
            channel: Channel::Stable,
            published_at: None,
            assets: Vec::new(),
            changelog_url: None,
            notes: None,
            name_hint: None,
            revision: None,
        };
        let alone = |tag: &str| {
            let set = ReleaseSet {
                r#ref: r.clone(),
                releases: vec![release(tag)],
            };
            judge(&set, &d.target, &facts, &[])
        };
        assert_ne!(alone("v2"), LoadHint::Declared, "alone it says otherwise");
        for (tag, want) in [("v2", LoadHint::Declared), ("v1", alone("v1"))] {
            let listed = judged.listed(release(tag));
            assert_eq!(
                (listed.release_id.as_str(), listed.compat[&id]),
                (format!("gh:o/r@{tag}").as_str(), want),
                "{tag}"
            );
        }
    }

    /// omad-8c50i.79: an older listed release is judged by its own `release.json` where
    /// it is known, `declared` where it names the client and `unlikely` elsewhere; without
    /// it, as the listing names it; and the newest keeps `latest`'s judgment either way.
    #[test]
    fn an_older_listed_release_is_judged_by_its_own_metadata_where_it_is_known() {
        use crate::model::{Asset, AssetFlavor, AssetLocation, FlavorSource};

        let client = |id: &str, family: Family, version: &str, interface: u32| {
            let mut target = crate::engine::testing::target(&PathBuf::from(format!("/c/{id}")));
            target.id = id.to_owned();
            target.family = family;
            target.version = version.parse().unwrap();
            target.interface = interface;
            target.refresh_rules(&RulesTable::builtin());
            DiscoveredTarget {
                target,
                default_id: id.into(),
                qualifier: "test".into(),
                source: crate::discover::DiscoverySource::Scan,
                not_launched_since: None,
            }
        };
        let retail = client("retail", Family::Mainline, "12.1.5.70391", 120_105);
        let era = client("era", Family::Vanilla, "1.15.9.70003", 11_509);
        let cata = client("cata", Family::CataLegacy, "4.3.4.15595", 40_300);
        let targets = [&cata, &era, &retail];
        let facts = FactIndex::default();
        let r: Ref = "gh:o/vuh".parse().unwrap();
        // Release `tag` with one archive, Vuh.zip, declaring `flavors` (none: as listed).
        let release = |tag: &str, flavors: &[(&str, u32)]| Release {
            release_id: format!("gh:o/vuh@{tag}"),
            version: tag.into(),
            channel: Channel::Stable,
            published_at: None,
            assets: vec![Asset {
                filename: "Vuh.zip".into(),
                location: AssetLocation::Url("https://example.invalid/Vuh.zip".into()),
                size: None,
                expected_hash: None,
                flavors: flavors
                    .iter()
                    .map(|(flavor, interface)| AssetFlavor {
                        flavor: (*flavor).to_owned(),
                        interface: Some(*interface),
                        source: FlavorSource::ReleaseJson,
                    })
                    .collect(),
                name_flavors: Vec::new(),
                nolib: false,
            }],
            changelog_url: None,
            notes: None,
            name_hint: None,
            revision: None,
        };
        let latest = Latest {
            version: "v3".into(),
            release_id: "gh:o/vuh@v3".into(),
            channel: Channel::Stable,
            flavors: Vec::new(),
            targets: vec!["retail".into()],
            // A plan proved it does not load on cata: no metadata says so.
            compat: [
                ("cata".to_owned(), LoadHint::Blocked),
                ("era".to_owned(), LoadHint::Unlikely),
                ("retail".to_owned(), LoadHint::Declared),
            ]
            .into(),
            older_releases: BTreeMap::new(),
            asset_urls: None,
        };
        let metadata: BTreeMap<String, Release> = [
            (
                "gh:o/vuh@v2".to_owned(),
                release("v2", &[("classic", 11_509)]),
            ),
            (
                "gh:o/vuh@v1".to_owned(),
                release("v1", &[("mainline", 110_002)]),
            ),
        ]
        .into();
        let judged = Judged {
            r: &r,
            targets: &targets,
            facts: &facts,
            families: &[],
            latest: Some(&latest),
            metadata: &metadata,
        };
        let verdicts = |tag: &str| {
            let listed = judged.listed(release(tag, &[]));
            (
                listed.assets,
                ["cata", "era", "retail"].map(|id| listed.compat.get(id).copied()),
            )
        };
        let hint = |h: LoadHint| Some(h);
        let (u, d, l) = (LoadHint::Unlikely, LoadHint::Declared, LoadHint::Likely);
        // [tag, what it is, its verdicts on cata, era and retail]
        let cases = [
            (
                "v3",
                "the newest: latest's judgment",
                [hint(LoadHint::Blocked), hint(u), hint(d)],
            ),
            (
                "v2",
                "its release.json names Classic Era alone",
                [hint(u), hint(d), hint(u)],
            ),
            (
                "v1",
                "its release.json names retail alone",
                [hint(u), hint(u), hint(d)],
            ),
            ("v0", "none known: as listed", [hint(l), hint(l), hint(l)]),
        ];
        for (tag, what, want) in cases {
            assert_eq!(
                verdicts(tag),
                (vec!["Vuh.zip".to_owned()], want),
                "{tag}: {what}"
            );
        }
    }
}
