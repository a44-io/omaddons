//! What users type to name an addon, turned into a canonical [`Ref`] (vision §5.4):
//! canonical refs, pasted URLs, local paths, `owner/repo` shorthand, installed addon
//! names and catalog names. An input that could mean several things fails with every
//! candidate as an exact command, never a guess. The only side effect is checking
//! whether a path exists and what it is.

// A ref is typed or pasted: no index or slice here may panic (omad-36lxn).
#![cfg_attr(not(test), deny(clippy::indexing_slicing))]

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Serialize;

use crate::error::{Error, ErrorCode, Result, Suggestion};
use crate::model::{Ref, RefKind, WowAceRev, is_wowace_slug, is_wowace_tree_path};
use crate::sources::github::{percent_unescape, valid_tag};

/// A parsed user ref and the hints its URL carried.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ParsedRef {
    #[serde(rename = "ref")]
    pub r#ref: Ref,
    /// A release tag from a release URL; install treats it like `--version`.
    pub version_hint: Option<String>,
    /// An asset file name from a release-download URL.
    pub asset_hint: Option<String>,
    pub matched_by: MatchKind,
    /// A catalog name with variants (M3-D16): `ref` is its default variant's, and each
    /// client resolves its own (`app::resolve_args::for_family`).
    #[serde(skip)]
    pub catalog_variants: Option<String>,
}

/// How an input was recognized.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MatchKind {
    Canonical,
    Url,
    Path,
    Installed,
    Catalog,
    Shorthand,
}

/// An installed addon a bare name matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledMatch {
    pub name: String,
    pub r#ref: Ref,
    pub target_id: String,
}

/// A catalog entry a bare name matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogMatch {
    pub name: String,
    pub r#ref: Ref,
    /// Every variant's ref when the name has variants (empty otherwise): an addon
    /// installed from any of them is this name, not another candidate.
    pub variants: Vec<Ref>,
}

/// What the parser may consult besides the input: the working directory, configured
/// git hosts, and lookups the command layer wires to state records and the catalog.
pub struct RefContext<'a> {
    pub cwd: PathBuf,
    pub git_hosts: &'a [String],
    /// Case-insensitive on record name and folder key.
    pub installed: &'a dyn Fn(&str) -> Vec<InstalledMatch>,
    /// Case-insensitive on name and aliases.
    pub catalog: &'a dyn Fn(&str) -> Option<CatalogMatch>,
}

/// Parses user input into a canonical ref. Errors: `ref_invalid` (2), `ref_ambiguous`
/// (3), `not_found` (3), `source_disabled` (1).
pub fn parse_user_ref(input: &str, ctx: &RefContext<'_>) -> Result<ParsedRef> {
    let input = input.trim();
    if input.is_empty() {
        return Err(invalid(input, "it is empty"));
    }
    // A pasted link's scheme reads in any case (`Https://github.com/…`, as a keyboard
    // that capitalizes writes it): never a local path.
    let lowered = lowercase_scheme(input);
    let input = lowered.as_ref();
    // `http://`, bare or as a `url:` or `git:` ref, is refused: omaddons fetches over
    // https only.
    for http in ["http://", "url:http://", "git:http://"] {
        if input.starts_with(http) {
            return Err(not_https(input, ctx));
        }
    }
    if let Some(prefix) = input.split_once(':').map(|(p, _)| p)
        && RefKind::ALL.iter().any(|k| k.prefix() == prefix)
    {
        return canonical(input, ctx);
    }
    if let Some(rest) = input.strip_prefix("https://") {
        return url(input, rest, ctx);
    }
    local_or_name(input, ctx)
}

/// `input` with a bare link's scheme in lowercase (`HTTPS://…` and `Http://…` are
/// `https://…` and `http://…`: a URL's scheme ignores case); any other input as it is.
pub(crate) fn lowercase_scheme(input: &str) -> std::borrow::Cow<'_, str> {
    for scheme in ["https://", "http://"] {
        if let (Some(head), Some(rest)) = (input.get(..scheme.len()), input.get(scheme.len()..))
            && head != scheme
            && head.eq_ignore_ascii_case(scheme)
        {
            return std::borrow::Cow::Owned(format!("{scheme}{rest}"));
        }
    }
    std::borrow::Cow::Borrowed(input)
}

/// `ref_invalid` for an `http://` input. Its https form is the fix only when omaddons
/// can fetch it: for a URL on a host it does not download from, or a git host not in
/// `git_hosts`, the fix is what the source would say. When the https form is malformed
/// too, its own problem is the error.
fn not_https(input: &str, ctx: &RefContext<'_>) -> Error {
    let https = input.replacen("http://", "https://", 1);
    let not = format!("{input:?} is not https");
    let blocked = |host: &str, fix: Suggestion| {
        Error::new(
            ErrorCode::RefInvalid,
            format!("{not}, and {host} is not a host omaddons downloads from"),
            fix,
        )
        .details(serde_json::json!({ "host": host }))
    };
    match parse_user_ref(&https, ctx) {
        Ok(parsed) => match &parsed.r#ref {
            Ref::Url { url } => match super::url::url_host_allowed(url) {
                (_, true) => suggest_https(&not, &https),
                (host, false) => blocked(
                    &host,
                    Suggestion::text(
                        "download the file in a browser, then: omaddons install <path>",
                    ),
                ),
            },
            Ref::Git { url, .. } => {
                let host = super::url::url_host(url);
                let listed = host == "github.com"
                    || ctx.git_hosts.iter().any(|h| h.eq_ignore_ascii_case(&host));
                if listed {
                    suggest_https(&not, &https)
                } else if crate::net::allowlist::is_http_host(&host) {
                    // Never one to add to git_hosts (D13).
                    Error::new(
                        ErrorCode::RefInvalid,
                        format!("{not}, and {host} is reached over HTTPS only, never with the git binary"),
                        Suggestion::text(super::git_hosts::HTTP_HOST_FIX),
                    )
                    .details(serde_json::json!({ "host": host }))
                } else {
                    // Adds it to git_hosts, keeping the hosts listed now.
                    let hosts = crate::net::allowlist::GitHosts::new(ctx.git_hosts);
                    blocked(
                        &host,
                        Suggestion::command([
                            "omaddons".to_owned(),
                            "config".to_owned(),
                            "set".to_owned(),
                            "git_hosts".to_owned(),
                            hosts.toml_with(&host),
                        ]),
                    )
                }
            }
            _ => suggest_https(&not, &https),
        },
        Err(mut e) => {
            e.message = format!("{not}; and with https: {}", e.message);
            e
        }
    }
}

fn suggest_https(not: &str, https: &str) -> Error {
    Error::new(
        ErrorCode::RefInvalid,
        format!("{not}; omaddons fetches over https only"),
        Suggestion::command(["omaddons", "install", https]),
    )
}

fn parsed(r#ref: Ref, matched_by: MatchKind) -> ParsedRef {
    ParsedRef {
        r#ref,
        version_hint: None,
        asset_hint: None,
        matched_by,
        catalog_variants: None,
    }
}

fn invalid(input: &str, why: &str) -> Error {
    Error::new(
        ErrorCode::RefInvalid,
        format!("{input:?} is not a valid addon ref: {why}"),
        Suggestion::command(["omaddons", "help", "install"]),
    )
}

// ---------------------------------------------------------------------------------------
// Canonical refs.

fn canonical(input: &str, ctx: &RefContext<'_>) -> Result<ParsedRef> {
    let r: Ref = input
        .parse()
        .map_err(|e: crate::model::RefParseError| invalid(input, &e.to_string()))?;
    let r = match r {
        Ref::GitHub { owner, repo } => {
            check_github(input, &owner, &repo)?;
            Ref::GitHub { owner, repo }
        }
        Ref::Tukui { slug } => {
            // Slugs compare ignoring case, as the link forms do: `tukui:ElvUI` is
            // `tukui:elvui`.
            let slug = slug.to_ascii_lowercase();
            if !is_slug(&slug) {
                return Err(invalid(input, "a tukui slug is letters, digits and '-'"));
            }
            Ref::Tukui { slug }
        }
        Ref::File { path } => Ref::File {
            path: absolute(&ctx.cwd, &path),
        },
        other => other,
    };
    Ok(parsed(r, MatchKind::Canonical))
}

/// GitHub's charset: owners `[A-Za-z0-9-]`, repos `[A-Za-z0-9._-]` but never `.`/`..`.
fn check_github(input: &str, owner: &str, repo: &str) -> Result<()> {
    let owner_ok = !owner.is_empty()
        && owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let repo_ok = !repo.is_empty()
        && repo != "."
        && repo != ".."
        && repo
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    if owner_ok && repo_ok {
        Ok(())
    } else {
        Err(invalid(
            input,
            "a GitHub owner is letters, digits and '-'; a repo also allows '.' and '_'",
        ))
    }
}

pub(crate) fn is_github_owner(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub(crate) fn is_github_repo(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub(crate) fn is_slug(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `path` against `cwd`, without `.` components (`./Bar.zip` → `<cwd>/Bar.zip`). A `..`
/// left is resolved through the filesystem, never lexically, which would be wrong past a
/// symlink: the directory holding the last component is canonicalized, so the path still
/// names the entry it named, a symlink included. When that directory does not resolve,
/// the joined path is kept, and whatever reads it fails naming it. Every local path a
/// command plans with comes from here, as the one a stored plan keeps does
/// (`AbsPath::resolve`), so a preview's token and the run `apply` makes agree.
pub(crate) fn absolute(cwd: &Path, path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let lexical: PathBuf = joined.components().collect();
    if !lexical
        .components()
        .any(|c| c == std::path::Component::ParentDir)
    {
        return lexical;
    }
    let resolved = match (lexical.parent(), lexical.file_name()) {
        (Some(dir), Some(name)) => std::fs::canonicalize(dir).map(|dir| dir.join(name)),
        _ => std::fs::canonicalize(&lexical),
    };
    resolved.unwrap_or(lexical)
}

// ---------------------------------------------------------------------------------------
// URLs.

fn url(input: &str, rest: &str, ctx: &RefContext<'_>) -> Result<ParsedRef> {
    let (without_fragment, fragment) = match rest.split_once('#') {
        Some((url, rev)) => (url, Some(rev)),
        None => (rest, None),
    };
    let (authority, path_and_query) = without_fragment
        .split_once('/')
        .unwrap_or((without_fragment, ""));
    let raw_host = authority
        .rsplit('@')
        .next()
        .unwrap_or(authority)
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    // `www.` only for the known sites below; `git_hosts` names the host git reaches.
    let host = raw_host
        .strip_prefix("www.")
        .unwrap_or(&raw_host)
        .to_owned();
    let (path, query) = path_and_query
        .split_once('?')
        .unwrap_or((path_and_query, ""));
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let with_url = |r: Ref| parsed(r, MatchKind::Url);

    match host.as_str() {
        "github.com" if segments.len() < 2 => {
            return Err(invalid(
                input,
                "a GitHub link names a repository: https://github.com/<owner>/<repo>",
            ));
        }
        "github.com" => {
            // Each segment decoded after the split, so an encoded `/` stays inside its
            // segment; GitHub writes a tag's own slashes literally (`bundle/v1.0+x`).
            let decoded: Vec<String> = segments.iter().map(|s| percent_unescape(s)).collect();
            let [owner, repo, rest @ ..] = decoded.as_slice() else {
                return Err(invalid(
                    input,
                    "a GitHub link names a repository: https://github.com/<owner>/<repo>",
                ));
            };
            let owner = owner.as_str();
            let repo = repo.strip_suffix(".git").unwrap_or(repo);
            if !is_github_owner(owner) || !is_github_repo(repo) {
                return Err(invalid(input, "the GitHub owner or repo is not valid"));
            }
            let gh = || Ref::GitHub {
                owner: owner.to_owned(),
                repo: repo.to_owned(),
            };
            let tag = |tag: &[&str]| {
                let tag = tag.join("/");
                if valid_tag(&tag) {
                    Ok(tag)
                } else {
                    Err(invalid(input, "the release tag is not valid"))
                }
            };
            let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
            return Ok(match rest.as_slice() {
                ["releases", "tag", t @ ..] if !t.is_empty() => ParsedRef {
                    version_hint: Some(tag(t)?),
                    ..with_url(gh())
                },
                // The tag is every segment but the last, which is the file.
                ["releases", "download", t @ .., file] if !t.is_empty() => {
                    if file.is_empty() || file.contains('/') || file.chars().any(char::is_control) {
                        return Err(invalid(input, "the release file name is not valid"));
                    }
                    ParsedRef {
                        version_hint: Some(tag(t)?),
                        asset_hint: Some((*file).to_owned()),
                        ..with_url(gh())
                    }
                }
                ["releases", "download", ..] => {
                    return Err(invalid(
                        input,
                        "a release download link names a tag and a file",
                    ));
                }
                ["tree", branch @ ..] if !branch.is_empty() => {
                    let rev = branch.join("/");
                    let git = format!("git:https://github.com/{owner}/{repo}#{rev}");
                    with_url(
                        git.parse()
                            .map_err(|_| invalid(input, "the branch is not a valid rev"))?,
                    )
                }
                _ => with_url(gh()),
            });
        }
        // The site's pages, and the CDN link `UIDownload` and browsers produce.
        "wowinterface.com" | "cdn.wowinterface.com" => {
            let id = segments.last().and_then(|page| match *page {
                "fileinfo.php" | "getfile.php" => query
                    .split('&')
                    .find_map(|kv| kv.strip_prefix("id="))?
                    .parse::<u64>()
                    .ok(),
                _ => {
                    let digits = page
                        .strip_prefix("info")
                        .or_else(|| page.strip_prefix("download"))?;
                    digits.split(['-', '.']).next()?.parse::<u64>().ok()
                }
            });
            return match id {
                Some(id) => Ok(with_url(Ref::Wowi { id })),
                None => Err(invalid(
                    input,
                    "a WoWInterface link names info<id>-<name>.html or fileinfo.php?id=<id>",
                )),
            };
        }
        "tukui.org" => {
            let slug = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("ui="))
                .or_else(|| match segments.as_slice() {
                    ["addon", slug] | ["addons", slug] | [slug] if !slug.contains('.') => {
                        Some(*slug)
                    }
                    _ => None,
                })
                .map(str::to_ascii_lowercase);
            return match slug.filter(|s| is_slug(s)) {
                Some(slug) => Ok(with_url(Ref::Tukui { slug })),
                None => Err(invalid(
                    input,
                    "a Tukui link names the addon, e.g. tukui.org/addon/elvui",
                )),
            };
        }
        "repos.wowace.com" | "wowace.com" => {
            return wowace_link(input, &host, &segments).map(with_url);
        }
        "curseforge.com" | "addons.wago.io" => {
            let name = if host == "curseforge.com" {
                "CurseForge"
            } else {
                "Wago"
            };
            return Err(Error::new(
                ErrorCode::SourceDisabled,
                format!("{name} links are not supported yet: {name} arrives in M5"),
                Suggestion::command(["omaddons", "help", "install"]),
            ));
        }
        _ => {}
    }
    let base = format!("https://{without_fragment}");
    let git_host = ctx
        .git_hosts
        .iter()
        .any(|h| h.eq_ignore_ascii_case(&raw_host));
    if git_host || path.ends_with(".git") {
        let git = match fragment {
            Some(rev) => format!("git:{base}#{rev}"),
            None => format!("git:{base}"),
        };
        return Ok(with_url(git.parse().map_err(
            |e: crate::model::RefParseError| invalid(input, &e.to_string()),
        )?));
    }
    let url = format!("url:https://{rest}");
    Ok(with_url(url.parse().map_err(
        |e: crate::model::RefParseError| invalid(input, &e.to_string()),
    )?))
}

/// A WowAce link's ref. The SVN repository's project root or trunk is the newest stable
/// tag (an unpinned trunk path names no revision to pin); a tag directory, or a path
/// below one, is that tag, also at a peg revision (the tag's own last-changed revision is
/// what a fetch pins, not where the browser was); a peg revision of trunk is that
/// revision, and of any other directory that directory at that revision (`#r<rev>:<path>`).
/// The website's project pages are the project.
fn wowace_link(input: &str, host: &str, segments: &[&str]) -> Result<Ref> {
    let project = |slug: &str, rev: Option<WowAceRev>| {
        let slug = percent_unescape(slug).to_ascii_lowercase();
        if is_wowace_slug(&slug) {
            Ok(Ref::WowAce { slug, rev })
        } else {
            Err(invalid(input, "the WowAce project name is not valid"))
        }
    };
    let tag = |tag: &str| match WowAceRev::parse(&percent_unescape(tag)) {
        Some(WowAceRev::Tag(tag)) => Ok(Some(WowAceRev::Tag(tag))),
        // A tag named like a revision would read back as one.
        _ => Err(invalid(input, "the WowAce tag is not valid")),
    };
    if host == "wowace.com" {
        return match segments {
            ["projects", slug, ..] => project(slug, None),
            _ => Err(invalid(
                input,
                "a WowAce link names a project: https://www.wowace.com/projects/<name>",
            )),
        };
    }
    match segments {
        ["wow", slug] | ["wow", slug, "trunk", ..] => project(slug, None),
        ["wow", slug, "tags", t, ..] | ["wow", slug, "!svn", "bc", _, "tags", t, ..] => {
            project(slug, tag(t)?)
        }
        ["wow", slug, "!svn", "bc", rev, "trunk", ..] => {
            let rev = rev
                .parse::<u32>()
                .map_err(|_| invalid(input, "the WowAce revision is not a number"))?;
            project(slug, Some(WowAceRev::Revision(rev)))
        }
        // Another directory at a peg revision: that directory is the addon.
        ["wow", slug, "!svn", "bc", rev, path @ ..] if !path.is_empty() => {
            let rev = rev
                .parse::<u32>()
                .map_err(|_| invalid(input, "the WowAce revision is not a number"))?;
            let path: Vec<String> = path.iter().map(|s| percent_unescape(s)).collect();
            let path = path.join("/");
            if !is_wowace_tree_path(&path) {
                return Err(invalid(input, "the WowAce directory is not valid"));
            }
            project(slug, Some(WowAceRev::Path { rev, path }))
        }
        _ => Err(invalid(
            input,
            "a WowAce link names a project: https://repos.wowace.com/wow/<name>/, a tag below its tags/, a revision of its trunk, or a directory at a revision",
        )),
    }
}

// ---------------------------------------------------------------------------------------
// Paths, shorthand and names.

/// The `file:` ref the request `input` would be were its path there: for a request that
/// reads as a local path (it starts with `/`, `./` or `../`, or holds a `/`, and names no
/// source or link), the ref [`parse_user_ref`] gives the same path once it exists, relative
/// to `cwd`. `None` for a bare name, a canonical ref or a link. A request that failed
/// because its path is gone still names the addon installed from that path (`sync
/// --prune` keeps it).
pub fn local_path_ref(input: &str, cwd: &Path) -> Option<Ref> {
    let input = input.trim();
    let sourced = input
        .split_once(':')
        .is_some_and(|(prefix, _)| RefKind::ALL.iter().any(|k| k.prefix() == prefix))
        || ["https://", "http://"].iter().any(|scheme| {
            input
                .get(..scheme.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
        });
    (!sourced && input.contains('/')).then(|| Ref::File {
        path: absolute(cwd, Path::new(input)),
    })
}

fn local_or_name(input: &str, ctx: &RefContext<'_>) -> Result<ParsedRef> {
    let explicit = input.starts_with('/') || input.starts_with("./") || input.starts_with("../");
    let path = absolute(&ctx.cwd, Path::new(input));
    let exists = std::fs::symlink_metadata(&path).is_ok();
    if explicit {
        return if exists {
            local(input, &path)
        } else {
            Err(Error::new(
                ErrorCode::NotFound,
                format!("{input} does not exist"),
                Suggestion::command(["omaddons", "help", "install"]),
            ))
        };
    }

    let shorthand = match input.split_once('/') {
        Some((owner, repo))
            if !repo.contains('/') && is_github_owner(owner) && is_github_repo(repo) =>
        {
            Some(Ref::GitHub {
                owner: owner.to_owned(),
                repo: repo.to_owned(),
            })
        }
        _ => None,
    };
    if let Some(gh) = shorthand {
        if exists {
            let file = local(input, &path)?.r#ref;
            return Err(ambiguous(
                input,
                &[(file, "a local path".to_owned()), (gh, "GitHub".to_owned())],
            ));
        }
        return Ok(parsed(gh, MatchKind::Shorthand));
    }
    if input.contains('/') {
        return if exists {
            local(input, &path)
        } else {
            Err(Error::new(
                ErrorCode::NotFound,
                format!("{input} does not exist"),
                Suggestion::command(["omaddons", "help", "install"]),
            ))
        };
    }

    // A bare name: installed addons, the catalog, and a local entry of that name.
    let catalog = (ctx.catalog)(input);
    let mut found: Vec<(Ref, String, MatchKind)> = Vec::new();
    for m in (ctx.installed)(input) {
        // An addon installed from one of a catalog name's variants is that name, which
        // each client resolves for itself.
        if catalog
            .as_ref()
            .is_some_and(|c| c.variants.contains(&m.r#ref))
        {
            continue;
        }
        found.push((
            m.r#ref,
            format!("installed as {} on {}", m.name, m.target_id),
            MatchKind::Installed,
        ));
    }
    if let Some(m) = &catalog {
        found.push((
            m.r#ref.clone(),
            format!("the catalog entry {}", m.name),
            MatchKind::Catalog,
        ));
    }
    if exists && let Ok(p) = local(input, &path) {
        found.push((p.r#ref, "a local path".to_owned(), MatchKind::Path));
    }
    let mut distinct: Vec<&Ref> = found.iter().map(|(r, _, _)| r).collect();
    distinct.sort();
    distinct.dedup();
    match (distinct.len(), found.first()) {
        (0, _) | (_, None) => Err(Error::new(
            ErrorCode::NotFound,
            format!("no installed addon or catalog entry is named {input:?}"),
            // Most addons are not in the catalog; search finds their refs. Searching here
            // would send the query to GitHub from a plan-time refusal.
            Suggestion::command(["omaddons", "search", input]),
        )
        .alternative(Suggestion::command(["omaddons", "help", "install"]))),
        (1, Some((r, _, kind))) => {
            let mut p = parsed(r.clone(), *kind);
            if matches!(kind, MatchKind::Catalog) {
                p.catalog_variants = catalog.filter(|c| !c.variants.is_empty()).map(|c| c.name);
            }
            Ok(p)
        }
        _ => {
            let mut candidates: Vec<(Ref, String)> = Vec::new();
            for (r, from, _) in found {
                if !candidates.iter().any(|(c, _)| *c == r) {
                    candidates.push((r, from));
                }
            }
            Err(ambiguous(input, &candidates))
        }
    }
}

/// A local zip file or directory as a `file:` ref.
fn local(input: &str, path: &Path) -> Result<ParsedRef> {
    let is_zip = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
        && path.is_file();
    if is_zip || path.is_dir() {
        return Ok(parsed(
            Ref::File {
                path: path.to_path_buf(),
            },
            MatchKind::Path,
        ));
    }
    Err(invalid(
        input,
        "a local addon is a .zip file or a directory",
    ))
}

/// `ref_ambiguous` with every candidate as an exact `omaddons install` command.
fn ambiguous(input: &str, candidates: &[(Ref, String)]) -> Error {
    let install =
        |r: &Ref| Suggestion::command(["omaddons".to_owned(), "install".to_owned(), r.to_string()]);
    let Some(((first, _), rest)) = candidates.split_first() else {
        return invalid(input, "it matches nothing");
    };
    let listed: Vec<String> = candidates
        .iter()
        .map(|(r, from)| format!("{r} ({from})"))
        .collect();
    let mut error = Error::new(
        ErrorCode::RefAmbiguous,
        format!("{input:?} could mean {}: {}", candidates.len(), listed.join(", ")),
        install(first),
    )
    // `candidates` are what the user can pass instead, as at every other site of the
    // code (rule 6: one shape per key); where each came from is `matches`.
    .details(serde_json::json!({
        "input": input,
        "candidates": candidates.iter().map(|(r, _)| r.to_string()).collect::<Vec<_>>(),
        "matches": candidates.iter().map(|(r, from)| serde_json::json!({ "ref": r.to_string(), "from": from })).collect::<Vec<_>>(),
    }));
    for (r, _) in rest {
        error = error.alternative(install(r));
    }
    error
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn gh(owner: &str, repo: &str) -> Ref {
        Ref::GitHub {
            owner: owner.into(),
            repo: repo.into(),
        }
    }

    /// A path without `..` is joined lexically; a `..` resolves through the filesystem,
    /// keeping the last component (a symlink stays itself); one whose directory does not
    /// resolve is kept as joined.
    #[test]
    fn a_local_path_is_absolute_and_its_dot_dot_resolved() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let a = root.join("a");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(root.join("zips")).unwrap();
        std::fs::write(root.join("zips/foo.zip"), b"zip").unwrap();
        std::os::unix::fs::symlink(root.join("zips/foo.zip"), root.join("zips/link.zip")).unwrap();
        for (case, input, expected) in [
            ("dot", "./Bar.zip", a.join("Bar.zip")),
            ("plain", "Bar.zip", a.join("Bar.zip")),
            ("absolute", "/x/./y.zip", PathBuf::from("/x/y.zip")),
            ("dot dot", "../zips/foo.zip", root.join("zips/foo.zip")),
            (
                "dot dot, a symlink kept",
                "../zips/link.zip",
                root.join("zips/link.zip"),
            ),
            (
                "dot dot, a missing directory",
                "../nowhere/x.zip",
                a.join("../nowhere/x.zip"),
            ),
            ("dot dot last", "../zips/..", root.clone()),
        ] {
            assert_eq!(absolute(&a, Path::new(input)), expected, "{case}: {input}");
        }
    }

    fn with_ctx<T>(cwd: &Path, f: impl FnOnce(&RefContext<'_>) -> T) -> T {
        let installed = |name: &str| -> Vec<InstalledMatch> {
            match name.to_ascii_lowercase().as_str() {
                "weakauras" => vec![InstalledMatch {
                    name: "WeakAuras".into(),
                    r#ref: gh("WeakAuras", "WeakAuras2"),
                    target_id: "retail".into(),
                }],
                "details" => vec![InstalledMatch {
                    name: "Details".into(),
                    r#ref: gh("Tercioo", "Details-Damage-Meter"),
                    target_id: "retail".into(),
                }],
                // The 3.3.5a variant, installed on one client.
                "buggrabber" => vec![InstalledMatch {
                    name: "BugGrabber".into(),
                    r#ref: "wowace:bug-grabber#r152".parse().unwrap(),
                    target_id: "wotlk".into(),
                }],
                _ => Vec::new(),
            }
        };
        let catalog = |name: &str| -> Option<CatalogMatch> {
            match name.to_ascii_lowercase().as_str() {
                "weakauras" => Some(CatalogMatch {
                    name: "weakauras".into(),
                    r#ref: gh("weakauras", "weakauras2"),
                    variants: Vec::new(),
                }),
                "details" => Some(CatalogMatch {
                    name: "details".into(),
                    r#ref: Ref::Wowi { id: 23_534 },
                    variants: Vec::new(),
                }),
                "elvui" => Some(CatalogMatch {
                    name: "elvui".into(),
                    r#ref: Ref::Tukui {
                        slug: "elvui".into(),
                    },
                    variants: Vec::new(),
                }),
                "buggrabber" => Some(CatalogMatch {
                    name: "BugGrabber".into(),
                    r#ref: "wowace:bug-grabber".parse().unwrap(),
                    variants: vec![
                        "wowace:bug-grabber".parse().unwrap(),
                        "wowace:bug-grabber#r152".parse().unwrap(),
                    ],
                }),
                _ => None,
            }
        };
        let hosts = vec!["codeberg.org".to_owned()];
        let ctx = RefContext {
            cwd: cwd.to_path_buf(),
            git_hosts: &hosts,
            installed: &installed,
            catalog: &catalog,
        };
        f(&ctx)
    }

    /// (input, canonical ref or error code, matched_by, version hint, asset hint)
    type Case = (
        &'static str,
        &'static str,
        Option<MatchKind>,
        Option<&'static str>,
        Option<&'static str>,
    );

    #[rustfmt::skip]
    const CASES: &[Case] = &[
        ("gh:WeakAuras/WeakAuras2", "gh:WeakAuras/WeakAuras2", Some(MatchKind::Canonical), None, None),
        ("  gh:a-b/c.d_e  ", "gh:a-b/c.d_e", Some(MatchKind::Canonical), None, None),
        ("gh:a_b/c", "ref_invalid", None, None, None),
        ("gh:a/..", "ref_invalid", None, None, None),
        ("gh:a", "ref_invalid", None, None, None),
        ("wowi:5108", "wowi:5108", Some(MatchKind::Canonical), None, None),
        ("wowi:abc", "ref_invalid", None, None, None),
        ("cf:61284", "cf:61284", Some(MatchKind::Canonical), None, None),
        ("tukui:elvui", "tukui:elvui", Some(MatchKind::Canonical), None, None),
        ("tukui:ElvUI", "tukui:elvui", Some(MatchKind::Canonical), None, None),
        ("tukui:elv_ui", "ref_invalid", None, None, None),
        ("wago:abcd", "wago:abcd", Some(MatchKind::Canonical), None, None),
        // WowAce: the newest stable tag, a pinned tag, a trunk revision.
        ("wowace:bug-grabber", "wowace:bug-grabber", Some(MatchKind::Canonical), None, None),
        ("wowace:bug-grabber#v12.1.0", "wowace:bug-grabber#v12.1.0", Some(MatchKind::Canonical), None, None),
        ("wowace:bug-grabber#r152", "wowace:bug-grabber#r152", Some(MatchKind::Canonical), None, None),
        ("wowace:Bug_Grabber", "ref_invalid", None, None, None),
        ("wowace:-x", "ref_invalid", None, None, None),
        ("wowace:x#v1/2", "ref_invalid", None, None, None),
        ("wowace:x#", "ref_invalid", None, None, None),
        ("wowace:x#r99999999999", "ref_invalid", None, None, None),
        // A directory outside trunk and tags at a revision; trunk and tags have their forms.
        ("wowace:bug-grabber#r43:tmp/trunk/!BugGrabber", "wowace:bug-grabber#r43:tmp/trunk/!BugGrabber", Some(MatchKind::Canonical), None, None),
        ("wowace:x#r43:trunk/Sub", "ref_invalid", None, None, None),
        ("wowace:x#r43:tags/v1", "ref_invalid", None, None, None),
        ("wowace:x#r43:tmp/../x", "ref_invalid", None, None, None),
        ("wowace:x#r43:", "ref_invalid", None, None, None),
        ("wowace:x#r43:/tmp", "ref_invalid", None, None, None),
        ("wowace:x#rx:tmp", "ref_invalid", None, None, None),
        ("https://repos.wowace.com/wow/bug-grabber/!svn/bc/43/tmp/trunk/!BugGrabber/", "wowace:bug-grabber#r43:tmp/trunk/!BugGrabber", Some(MatchKind::Url), None, None),
        ("https://repos.wowace.com/wow/bug-grabber/", "wowace:bug-grabber", Some(MatchKind::Url), None, None),
        ("https://repos.wowace.com/wow/bug-grabber", "wowace:bug-grabber", Some(MatchKind::Url), None, None),
        ("https://repos.wowace.com/wow/bug-grabber/trunk/BugGrabber.lua", "wowace:bug-grabber", Some(MatchKind::Url), None, None),
        ("https://repos.wowace.com/wow/bug-grabber/tags/v12.1.0/", "wowace:bug-grabber#v12.1.0", Some(MatchKind::Url), None, None),
        ("https://repos.wowace.com/wow/bug-grabber/tags/v12.1.0/load.xml", "wowace:bug-grabber#v12.1.0", Some(MatchKind::Url), None, None),
        ("https://repos.wowace.com/wow/bug-grabber/!svn/bc/401/tags/v12.1.0/", "wowace:bug-grabber#v12.1.0", Some(MatchKind::Url), None, None),
        ("https://repos.wowace.com/wow/bug-grabber/!svn/bc/152/trunk/", "wowace:bug-grabber#r152", Some(MatchKind::Url), None, None),
        ("https://repos.wowace.com/wow/bug-grabber/!svn/bc/152/trunk/BugGrabber.lua", "wowace:bug-grabber#r152", Some(MatchKind::Url), None, None),
        ("https://www.wowace.com/projects/bug-grabber", "wowace:bug-grabber", Some(MatchKind::Url), None, None),
        ("https://www.wowace.com/projects/bug-grabber/files", "wowace:bug-grabber", Some(MatchKind::Url), None, None),
        ("https://repos.wowace.com/wow/bug-grabber/tags/r5/", "ref_invalid", None, None, None),
        ("https://repos.wowace.com/wow/bug-grabber/!svn/bc/x/trunk/", "ref_invalid", None, None, None),
        ("https://repos.wowace.com/svn/", "ref_invalid", None, None, None),
        ("https://www.wowace.com/addons", "ref_invalid", None, None, None),
        ("http://repos.wowace.com/wow/bug-grabber/", "ref_invalid", None, None, None),
        ("git:https://codeberg.org/a/b.git#main", "git:https://codeberg.org/a/b.git#main", Some(MatchKind::Canonical), None, None),
        ("git:https://codeberg.org/a/b.git#", "ref_invalid", None, None, None),
        ("git:http://codeberg.org/a/b.git", "ref_invalid", None, None, None),
        ("url:https://example.org/a.zip", "url:https://example.org/a.zip", Some(MatchKind::Canonical), None, None),
        ("url:http://example.org/a.zip", "ref_invalid", None, None, None),
        ("https://github.com/WeakAuras/WeakAuras2", "gh:WeakAuras/WeakAuras2", Some(MatchKind::Url), None, None),
        ("https://www.github.com/WeakAuras/WeakAuras2/", "gh:WeakAuras/WeakAuras2", Some(MatchKind::Url), None, None),
        ("https://github.com/WeakAuras/WeakAuras2.git", "gh:WeakAuras/WeakAuras2", Some(MatchKind::Url), None, None),
        ("https://github.com/WeakAuras/WeakAuras2/releases/tag/5.19.10", "gh:WeakAuras/WeakAuras2", Some(MatchKind::Url), Some("5.19.10"), None),
        ("https://github.com/WeakAuras/WeakAuras2/releases/download/5.19.10/WeakAuras-5.19.10.zip", "gh:WeakAuras/WeakAuras2", Some(MatchKind::Url), Some("5.19.10"), Some("WeakAuras-5.19.10.zip")),
        ("https://github.com/WeakAuras/WeakAuras2/tree/main", "git:https://github.com/WeakAuras/WeakAuras2#main", Some(MatchKind::Url), None, None),
        ("https://github.com/a/b/tree/feature/x", "git:https://github.com/a/b#feature/x", Some(MatchKind::Url), None, None),
        ("https://github.com/WeakAuras/WeakAuras2/issues/12", "gh:WeakAuras/WeakAuras2", Some(MatchKind::Url), None, None),
        // GitHub's own release links, slash tags and `+` encoded or not, decoded once.
        ("https://github.com/Questie/Questie/releases/tag/bundle/v12.1.0%2Bv1.0.6", "gh:Questie/Questie", Some(MatchKind::Url), Some("bundle/v12.1.0+v1.0.6"), None),
        ("https://github.com/Questie/Questie/releases/tag/bundle/v12.1.0+v1.0.6", "gh:Questie/Questie", Some(MatchKind::Url), Some("bundle/v12.1.0+v1.0.6"), None),
        ("https://github.com/Questie/Questie/releases/download/bundle/v12.1.0%2Bv1.0.6/Questie-v12.1.0.zip", "gh:Questie/Questie", Some(MatchKind::Url), Some("bundle/v12.1.0+v1.0.6"), Some("Questie-v12.1.0.zip")),
        ("https://github.com/o/r/releases/download/v1/My%20Addon.zip", "gh:o/r", Some(MatchKind::Url), Some("v1"), Some("My Addon.zip")),
        ("https://github.com/o/r/releases/tag/v1.0%2Bbuild", "gh:o/r", Some(MatchKind::Url), Some("v1.0+build"), None),
        ("https://github.com/o/r/releases/tag/v1.0%252Bbuild", "gh:o/r", Some(MatchKind::Url), Some("v1.0%2Bbuild"), None),
        ("https://github.com/o/r/releases/download/v1", "ref_invalid", None, None, None),
        ("https://github.com/o/r/releases/download/", "ref_invalid", None, None, None),
        ("https://github.com/o/r/releases/tag/a/../b", "ref_invalid", None, None, None),
        ("https://github.com/o/r/releases/tag/a%2F..%2Fb", "ref_invalid", None, None, None),
        ("https://github.com/o/r/releases/tag/v1%0A", "ref_invalid", None, None, None),
        ("https://github.com/o/r/releases/download/v1/a%2Fb.zip", "ref_invalid", None, None, None),
        ("https://github.com/o/r/tree/feature%2Bx", "git:https://github.com/o/r#feature+x", Some(MatchKind::Url), None, None),
        ("https://github.com/o%2Fx/r", "ref_invalid", None, None, None),
        // A github.com link names a repository.
        ("https://github.com/WeakAuras", "ref_invalid", None, None, None),
        ("https://github.com/", "ref_invalid", None, None, None),
        ("https://www.github.com/WeakAuras/", "ref_invalid", None, None, None),
        ("https://www.wowinterface.com/downloads/info5108-Clique.html", "wowi:5108", Some(MatchKind::Url), None, None),
        ("https://www.wowinterface.com/downloads/download5108-Clique", "wowi:5108", Some(MatchKind::Url), None, None),
        ("https://www.wowinterface.com/forums/", "ref_invalid", None, None, None),
        ("https://www.wowinterface.com/downloads/fileinfo.php?id=5995", "wowi:5995", Some(MatchKind::Url), None, None),
        ("https://wowinterface.com/downloads/fileinfo.php?s=abc&id=5995#comments", "wowi:5995", Some(MatchKind::Url), None, None),
        ("https://www.wowinterface.com/downloads/getfile.php?id=5995", "wowi:5995", Some(MatchKind::Url), None, None),
        ("https://cdn.wowinterface.com/downloads/getfile.php?id=5995&d=1791824100&minion", "wowi:5995", Some(MatchKind::Url), None, None),
        ("https://cdn.wowinterface.com/downloads/fileinfo.php?id=5995", "wowi:5995", Some(MatchKind::Url), None, None),
        ("https://www.wowinterface.com/downloads/fileinfo.php", "ref_invalid", None, None, None),
        ("https://www.wowinterface.com/downloads/fileinfo.php?id=59x5", "ref_invalid", None, None, None),
        ("https://cdn.wowinterface.com/downloads/getfile.php?d=1791824100", "ref_invalid", None, None, None),
        ("https://cdn.wowinterface.com/", "ref_invalid", None, None, None),
        ("https://www.tukui.org/addon/elvui", "tukui:elvui", Some(MatchKind::Url), None, None),
        ("https://tukui.org/download.php?ui=ElvUI", "tukui:elvui", Some(MatchKind::Url), None, None),
        ("https://www.curseforge.com/wow/addons/details", "source_disabled", None, None, None),
        ("https://addons.wago.io/addons/plater", "source_disabled", None, None, None),
        ("http://github.com/a/b", "ref_invalid", None, None, None),
        // A link's scheme reads in any case: a link, never a local path.
        ("Https://github.com/WeakAuras/WeakAuras2", "gh:WeakAuras/WeakAuras2", Some(MatchKind::Url), None, None),
        ("HTTPS://www.wowinterface.com/downloads/info5108-Clique.html", "wowi:5108", Some(MatchKind::Url), None, None),
        ("HTTPS://example.org/files/Addon-1.0.zip", "url:https://example.org/files/Addon-1.0.zip", Some(MatchKind::Url), None, None),
        ("HTTP://github.com/a/b", "ref_invalid", None, None, None),
        ("Http://example.org/a.zip", "ref_invalid", None, None, None),
        ("https://codeberg.org/a/b", "git:https://codeberg.org/a/b", Some(MatchKind::Url), None, None),
        // `git_hosts` names hosts exactly: `www.` is not stripped for them.
        ("https://www.codeberg.org/a/b", "url:https://www.codeberg.org/a/b", Some(MatchKind::Url), None, None),
        ("https://example.org/repo.git#v2", "git:https://example.org/repo.git#v2", Some(MatchKind::Url), None, None),
        ("https://example.org/files/Addon-1.0.zip", "url:https://example.org/files/Addon-1.0.zip", Some(MatchKind::Url), None, None),
        ("https://example.org/dl?id=7", "url:https://example.org/dl?id=7", Some(MatchKind::Url), None, None),
        ("WeakAuras/WeakAuras2", "gh:WeakAuras/WeakAuras2", Some(MatchKind::Shorthand), None, None),
        ("a/b/c", "not_found", None, None, None),
        ("./missing.zip", "not_found", None, None, None),
        ("/definitely/not/here", "not_found", None, None, None),
        // Installed and catalog name the same repository (GitHub identity ignores case).
        ("weakauras", "gh:WeakAuras/WeakAuras2", Some(MatchKind::Installed), None, None),
        ("WEAKAURAS", "gh:WeakAuras/WeakAuras2", Some(MatchKind::Installed), None, None),
        ("details", "ref_ambiguous", None, None, None),
        ("elvui", "tukui:elvui", Some(MatchKind::Catalog), None, None),
        ("nonexistent-addon", "not_found", None, None, None),
        ("", "ref_invalid", None, None, None),
    ];

    /// An http input is `ref_invalid`, and its fix is its https form only when that can
    /// be fetched: a host omaddons does not download from (or a git host not in
    /// `git_hosts`) gets the source's own advice, and a malformed https form its error.
    /// No suggested argv names a `url:` on a blocked host.
    #[test]
    fn an_http_ref_suggests_https_only_when_it_can_be_fetched() {
        let dir = tempfile::tempdir().unwrap();
        with_ctx(dir.path(), |ctx| {
            for (input, fix, host) in [
                (
                    "http://github.com/o/r",
                    Some("https://github.com/o/r"),
                    None,
                ),
                (
                    "http://www.wowinterface.com/downloads/info123-x.html",
                    Some("https://www.wowinterface.com/downloads/info123-x.html"),
                    None,
                ),
                (
                    "http://repos.wowace.com/wow/bug-grabber/tags/v12.1.0/",
                    Some("https://repos.wowace.com/wow/bug-grabber/tags/v12.1.0/"),
                    None,
                ),
                ("http://example.com/a.zip", None, Some("example.com")),
                ("url:http://example.com/a.zip", None, Some("example.com")),
                (
                    "url:http://github.com/o/r/archive/x.zip",
                    Some("url:https://github.com/o/r/archive/x.zip"),
                    None,
                ),
                (
                    "git:http://github.com/o/r",
                    Some("git:https://github.com/o/r"),
                    None,
                ),
                (
                    "git:http://codeberg.org/a/b.git",
                    Some("git:https://codeberg.org/a/b.git"),
                    None,
                ),
                // Adding the git host to git_hosts, keeping codeberg.org.
                (
                    "git:http://git.example.org/a.git",
                    Some("[\"codeberg.org\", \"git.example.org\"]"),
                    Some("git.example.org"),
                ),
                // An HTTP host is never added (D13): a prose fix.
                (
                    "git:http://codeload.github.com/o/r",
                    None,
                    Some("codeload.github.com"),
                ),
            ] {
                let e = parse_user_ref(input, ctx).unwrap_err();
                assert_eq!(e.code, ErrorCode::RefInvalid, "{input}");
                let argv = e.fix.argv().map(<[String]>::to_vec);
                assert_eq!(
                    argv.as_ref().and_then(|a| a.last()).map(String::as_str),
                    fix,
                    "{input}: {}",
                    e.fix.display()
                );
                assert_eq!(e.details["host"].as_str(), host, "{input}");
                let install = argv
                    .as_ref()
                    .filter(|a| a.get(1).is_some_and(|c| c == "install"));
                if let Some(fixed) = install.and_then(|a| a.last()) {
                    let r = parse_user_ref(fixed, ctx).unwrap().r#ref;
                    if let Ref::Url { url } = &r {
                        assert!(super::super::url::url_host_allowed(url).1, "{fixed}");
                    }
                }
            }
            let e = parse_user_ref("http://github.com/a_b/c", ctx).unwrap_err();
            assert!(e.message.contains("and with https:"), "{}", e.message);
        });
    }

    /// Each `wowace:` form parses, displays and parses back the same, through serde too.
    #[test]
    fn wowace_refs_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        with_ctx(dir.path(), |ctx| {
            for input in [
                "wowace:bug-grabber",
                "wowace:bug-grabber#v12.1.0",
                "wowace:bug-grabber#r152",
                "wowace:bug-grabber#r43:tmp/trunk/!BugGrabber",
            ] {
                let r = parse_user_ref(input, ctx).unwrap().r#ref;
                assert_eq!(r.to_string(), input);
                assert_eq!(parse_user_ref(&r.to_string(), ctx).unwrap().r#ref, r);
                let json = serde_json::to_string(&r).unwrap();
                assert_eq!(serde_json::from_str::<Ref>(&json).unwrap(), r);
                assert_eq!(r.kind(), RefKind::WowAce);
            }
            let rev = parse_user_ref("wowace:x#r152", ctx).unwrap().r#ref;
            assert!(matches!(
                rev,
                Ref::WowAce {
                    rev: Some(WowAceRev::Revision(152)),
                    ..
                }
            ));
            let path = parse_user_ref("wowace:x#r43:tmp/trunk/!BugGrabber", ctx)
                .unwrap()
                .r#ref;
            assert_eq!(
                path,
                Ref::WowAce {
                    slug: "x".into(),
                    rev: Some(WowAceRev::Path {
                        rev: 43,
                        path: "tmp/trunk/!BugGrabber".into()
                    }),
                }
            );
            let slug = format!("wowace:{}", "a".repeat(64));
            assert!(parse_user_ref(&slug, ctx).is_ok());
            let long = format!("wowace:{}", "a".repeat(65));
            let e = parse_user_ref(&long, ctx).unwrap_err();
            assert_eq!(e.code, ErrorCode::RefInvalid);
        });
    }

    #[test]
    fn every_input_class() {
        let dir = tempfile::tempdir().unwrap();
        with_ctx(dir.path(), |ctx| {
            for &(input, expected, kind, version, asset) in CASES {
                match parse_user_ref(input, ctx) {
                    Ok(p) => {
                        assert_eq!(p.r#ref.to_string(), expected, "{input:?}");
                        assert_eq!(
                            (
                                Some(p.matched_by),
                                p.version_hint.as_deref(),
                                p.asset_hint.as_deref()
                            ),
                            (kind, version, asset),
                            "{input:?}"
                        );
                    }
                    Err(e) => assert_eq!(e.code.wire(), expected, "{input:?}: {}", e.message),
                }
            }
        });
    }

    /// A name nothing knows is looked up with search, which finds what the catalog lacks
    /// (Outfitter is `wowi:5467`); the name stays one argument, spaces and all.
    #[test]
    fn an_unknown_name_points_at_search() {
        let dir = tempfile::tempdir().unwrap();
        with_ctx(dir.path(), |ctx| {
            for name in ["outfitter", "Scrolling Combat Text"] {
                let err = parse_user_ref(name, ctx).unwrap_err();
                assert_eq!(err.code, ErrorCode::NotFound, "{name}");
                assert_eq!(
                    err.message,
                    format!("no installed addon or catalog entry is named {name:?}")
                );
                assert_eq!(err.fix.argv().unwrap(), ["omaddons", "search", name]);
                assert_eq!(
                    err.alternatives[0].argv().unwrap(),
                    ["omaddons", "help", "install"]
                );
            }
        });
    }

    #[test]
    fn local_paths_and_collisions() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Addon.zip"), "PK").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "x").unwrap();
        std::fs::create_dir_all(dir.path().join("owner/repo")).unwrap();
        std::fs::create_dir_all(dir.path().join("elvui")).unwrap();
        with_ctx(dir.path(), |ctx| {
            let zip = parse_user_ref("./Addon.zip", ctx).unwrap();
            // No `.` component in the ref, as written or shown.
            assert_eq!(
                zip.r#ref.to_string(),
                format!("file:{}", dir.path().join("Addon.zip").display())
            );
            assert_eq!(
                (zip.r#ref, zip.matched_by),
                (
                    Ref::File {
                        path: dir.path().join("./Addon.zip")
                    },
                    MatchKind::Path
                )
            );
            for written in ["././Addon.zip", "owner/./../Addon.zip"] {
                let r = parse_user_ref(written, ctx).unwrap().r#ref.to_string();
                assert!(!r.contains("/./"), "{written}: {r}");
            }
            // `..` resolves through the filesystem, never lexically (that would be wrong
            // past a symlink), as the path a stored plan keeps does.
            let up = parse_user_ref("owner/../Addon.zip", ctx).unwrap().r#ref;
            assert_eq!(
                up,
                Ref::File {
                    path: std::fs::canonicalize(dir.path()).unwrap().join("Addon.zip")
                }
            );
            let abs = parse_user_ref(&dir.path().join("owner").display().to_string(), ctx).unwrap();
            assert_eq!(abs.matched_by, MatchKind::Path);
            assert_eq!(
                parse_user_ref("./notes.txt", ctx).unwrap_err().code,
                ErrorCode::RefInvalid
            );
            let canonical = parse_user_ref("file:Addon.zip", ctx).unwrap();
            assert_eq!(
                canonical.r#ref,
                Ref::File {
                    path: dir.path().join("Addon.zip")
                }
            );

            let err = parse_user_ref("owner/repo", ctx).unwrap_err();
            assert_eq!((err.code, err.exit().code()), (ErrorCode::RefAmbiguous, 3));
            assert_eq!(err.details["candidates"].as_array().unwrap().len(), 2);
            assert_eq!(err.fix.argv().unwrap()[1], "install");
            assert_eq!(err.alternatives[0].argv().unwrap()[2], "gh:owner/repo");

            let err = parse_user_ref("elvui", ctx).unwrap_err();
            assert_eq!(
                err.code,
                ErrorCode::RefAmbiguous,
                "a local folder and the catalog disagree"
            );
        });
    }

    #[test]
    fn ambiguity_lists_every_candidate_as_a_command() {
        let dir = tempfile::tempdir().unwrap();
        with_ctx(dir.path(), |ctx| {
            let err = parse_user_ref("details", ctx).unwrap_err();
            // `candidates` are the refs to pass instead, `matches` where each came from.
            let candidates = err.details["candidates"].as_array().unwrap();
            assert_eq!(candidates.len(), 2);
            assert_eq!(candidates[0], "gh:Tercioo/Details-Damage-Meter");
            let matches = err.details["matches"].as_array().unwrap();
            assert_eq!(matches.len(), 2);
            assert_eq!(matches[0]["ref"], candidates[0]);
            assert!(matches[0]["from"].as_str().unwrap().contains("installed"));
            assert_eq!(
                err.fix.argv().unwrap(),
                ["omaddons", "install", "gh:Tercioo/Details-Damage-Meter"]
            );
            assert_eq!(err.alternatives.len(), 1);
            assert_eq!(
                err.alternatives[0].argv().unwrap(),
                ["omaddons", "install", "wowi:23534"]
            );
        });
    }

    /// A catalog name with variants is that name even where one of its variants is
    /// installed: never ambiguous with itself, and marked for each client to resolve.
    #[test]
    fn an_installed_variant_is_its_catalog_name() {
        let dir = tempfile::tempdir().unwrap();
        with_ctx(dir.path(), |ctx| {
            let p = parse_user_ref("BugGrabber", ctx).unwrap();
            assert_eq!(
                (p.r#ref.to_string().as_str(), p.matched_by),
                ("wowace:bug-grabber", MatchKind::Catalog)
            );
            assert_eq!(p.catalog_variants.as_deref(), Some("BugGrabber"));
            let plain = parse_user_ref("weakauras", ctx).unwrap();
            assert_eq!(plain.catalog_variants, None, "a name without variants");
            assert!(
                serde_json::to_value(&p)
                    .unwrap()
                    .get("catalog_variants")
                    .is_none(),
                "never on the wire"
            );
        });
    }

    proptest! {
        #[test]
        fn never_panics_and_canonical_refs_round_trip(input in "\\PC{0,80}") {
            let dir = std::env::temp_dir();
            with_ctx(&dir, |ctx| {
                if let Ok(p) = parse_user_ref(&input, ctx) {
                    let text = p.r#ref.to_string();
                    let back: Ref = text.parse().unwrap();
                    assert_eq!(back, p.r#ref, "{input:?}");
                }
            });
        }

        #[test]
        fn url_shaped_input_never_panics(path in "[a-zA-Z0-9/._#?=&-]{0,60}") {
            let dir = std::env::temp_dir();
            with_ctx(&dir, |ctx| {
                for host in ["github.com", "www.wowinterface.com", "cdn.wowinterface.com", "tukui.org", "codeberg.org", "example.org"] {
                    let _ = parse_user_ref(&format!("https://{host}/{path}"), ctx);
                }
            });
        }
    }
}
