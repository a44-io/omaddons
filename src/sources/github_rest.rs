//! The GitHub REST API path behind [`GithubRestFallback`] (vision §5.4): the beta and alpha
//! channels, which need a release's `prerelease` flag, and releases without a usable
//! `release.json`, whose zip assets only the API lists.
//!
//! - `beta` takes the newest non-draft release, prerelease or not; GitHub has no separate
//!   alpha, so `alpha` is the same. `stable` would take the newest non-prerelease.
//! - A chosen release with a `release.json` asset is read from github.com like the web
//!   path. Otherwise its `.zip` assets are candidates, annotated with flavor hints from
//!   their names; TOC verification decides compatibility.
//! - Unauthenticated REST allows 60 requests an hour, so a run stops sending once
//!   `X-RateLimit-Remaining` is at or below [`GITHUB_REST_RESERVE`] and returns
//!   `rate_limited` with the reset time. The first request of a run is always sent.
//! - `OMADDONS_GITHUB_TOKEN`, when set, is sent as a bearer token to the API host only;
//!   `GITHUB_TOKEN` is never read (D12). The net layer logs no headers.

// GitHub's answers are outside input: no index or slice here may panic (omad-36lxn).
#![cfg_attr(not(test), deny(clippy::indexing_slicing))]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::Wanted;
use super::github::{GithubRestFallback, ListedRelease, RestReason, encode_segment, release_set};
use super::github_search::{RepoHit, decode_repo};
use super::github_token::{GithubToken, TokenSource};
use super::release_json;
use crate::error::{Error, ErrorCode, Result, Suggestion};
use crate::model::{
    Asset, AssetLocation, Channel, ExpectedHash, FlavorHint, Ref, Release, ReleaseSet,
};
use crate::net::{Http, Request, Response};
use crate::politeness::GITHUB_REST_RESERVE;

const API: &str = "https://api.github.com";
/// The only variable a token is read from.
// ubs:ignore — the variable's name, not a secret value
pub const TOKEN_VAR: &str = "OMADDONS_GITHUB_TOKEN";
/// Releases listed per request; a stable release older than this many prereleases is
/// not found.
const PER_PAGE: u32 = 20;

/// The REST fallback; one per run, so its rate-limit budget is shared by every fetch.
pub struct GithubRest {
    token: Arc<GithubToken>,
    budget: Mutex<Budget>,
    /// Held across each request, so the next one sees the budget this one's answer
    /// left (parallel fetches would otherwise all pass an unknown budget).
    gate: Mutex<()>,
    /// `--offline`: every request is refused before the token is resolved.
    offline: bool,
    /// This command's release listings, by ref identity: a beta or alpha look-back
    /// walks the listing the fetch already made, with no second request.
    listed: Mutex<BTreeMap<String, Vec<ApiRelease>>>,
}

impl std::fmt::Debug for GithubRest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GithubRest")
            .field("token", &self.token.source())
            .finish_non_exhaustive()
    }
}

/// The last rate-limit state the API reported.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Budget {
    pub remaining: Option<u32>,
    pub reset: Option<Timestamp>,
}

impl Budget {
    /// Whether another request may be sent; unknown means yes.
    pub fn allows(&self) -> bool {
        self.remaining.is_none_or(|n| n > GITHUB_REST_RESERVE)
    }

    /// Takes `X-RateLimit-Remaining` and `X-RateLimit-Reset` (epoch seconds) when present.
    pub fn update(&mut self, resp: &Response) {
        if let Some(n) = resp
            .header("x-ratelimit-remaining")
            .and_then(|v| v.trim().parse().ok())
        {
            self.remaining = Some(n);
        }
        if let Some(t) = resp
            .header("x-ratelimit-reset")
            .and_then(|v| v.trim().parse::<i64>().ok())
            .and_then(|s| Timestamp::from_second(s).ok())
        {
            self.reset = Some(t);
        }
    }
}

/// GitHub's core REST budget, as `/rate_limit` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RateLimit {
    pub limit: u64,
    pub remaining: u64,
    #[schemars(schema_with = "crate::contract::schema::timestamp")]
    pub reset_at: Timestamp,
}

/// A GET of `/rate_limit` on the API host, with the API headers and no token (the caller
/// adds one): it costs none of the budget it reports. `auth github status` and the
/// doctor's online checks send it, each with its own `purpose`.
pub fn rate_limit_request(purpose: &'static str) -> Request {
    api_get("/rate_limit", purpose)
}

/// A GET of `path` on the API host with the API headers, logged as `purpose`, and no
/// token (the caller adds one).
fn api_get(path: &str, purpose: &'static str) -> Request {
    Request::get(format!("{API}{path}"), purpose)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
}

/// The core budget a `/rate_limit` answer's body reports (`resources.core`): `None` for
/// a body that is not JSON or lacks a number it needs.
pub fn parse_rate_limit(body: &[u8]) -> Option<RateLimit> {
    let json: serde_json::Value = serde_json::from_slice(body).ok()?;
    let core = json.get("resources")?.get("core")?;
    let number = |key: &str| core.get(key).and_then(serde_json::Value::as_u64);
    Some(RateLimit {
        limit: number("limit")?,
        remaining: number("remaining")?,
        reset_at: Timestamp::from_second(core.get("reset")?.as_i64()?).ok()?,
    })
}

impl GithubRest {
    /// With `token` as if from the environment (tests).
    pub fn with_token(token: Option<String>) -> Self {
        let source = if token.is_some() {
            TokenSource::Env
        } else {
            TokenSource::None
        };
        Self::with_github_token(GithubToken::fixed(source, token))
    }

    /// With the command's resolved token.
    pub fn with_github_token(token: Arc<GithubToken>) -> Self {
        Self {
            token,
            budget: Mutex::new(Budget::default()),
            gate: Mutex::new(()),
            offline: false,
            listed: Mutex::new(BTreeMap::new()),
        }
    }

    /// For a command run `--offline` (or not).
    #[must_use]
    pub fn offline(mut self, offline: bool) -> Self {
        self.offline = offline;
        self
    }

    /// The budget as last reported.
    pub fn budget(&self) -> Budget {
        self.budget.lock().map_or_else(|p| *p.into_inner(), |b| *b)
    }

    /// A GET of `path` on the API host, with the API headers, logged as `rest-releases`;
    /// the token is added only as it is sent ([`GithubRest::authorized`]).
    pub fn api_request(&self, path: &str) -> Request {
        api_get(path, "rest-releases")
    }

    /// What GitHub says of a repository (`/repos/{owner}/{repo}`, logged as `rest-repo`):
    /// one conditional request against the same budget as the release path, so a 304
    /// costs none of it. `Ok(None)` when GitHub answers 404 (no such repository, or a
    /// private one). `info`'s `about` reads it.
    pub fn repository(&self, owner: &str, repo: &str, http: &dyn Http) -> Result<Option<RepoHit>> {
        let path = format!("/repos/{}/{}", encode_segment(owner), encode_segment(repo));
        let mut req = api_get(&path, "rest-repo");
        req.validators = true;
        let resp = self.send(req, http)?;
        if resp.status == 404 {
            return Ok(None);
        }
        let body = resp.error_for_status("GitHub's API")?.bytes()?;
        decode_repo(&body).map(Some)
    }

    /// `req` with the token, resolved now (a credential command runs on the first
    /// request that needs it); `Err` when a configured credential cannot be had.
    pub(crate) fn authorized(&self, req: Request) -> Result<(Request, bool)> {
        let Some(token) = self.token.value()? else {
            return Ok((req, false));
        };
        // ubs:ignore — an outbound request header; github_token::valid rejects controls and spaces
        Ok((req.header("Authorization", format!("Bearer {token}")), true))
    }

    /// Sends an API request unless offline or the budget is spent, then records the new
    /// budget (a 304's own rate-limit headers, which `Validating` merges into the
    /// cached answer's). One request at a time. Offline, nothing is resolved: a
    /// credential command never runs.
    fn send(&self, req: Request, http: &dyn Http) -> Result<Response> {
        let _gate = self
            .gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.offline {
            return Err(crate::net::offline_refusal(&req.url));
        }
        let budget = self.budget();
        if !budget.allows() {
            let reset = budget.reset.unwrap_or_else(Timestamp::now);
            return Err(Error::rate_limited(
                reset,
                format!(
                    "GitHub's API allows {} more requests before {reset}; omaddons keeps the last {GITHUB_REST_RESERVE} in reserve",
                    budget.remaining.unwrap_or(0)
                ),
                Suggestion::text(format!(
                    "wait until {reset}, or store a GitHub token with omaddons auth github set for 5000 requests an hour"
                )),
            ));
        }
        // A configured credential that cannot be resolved stops the first REST request.
        let (req, authorized) = self.authorized(req)?;
        let resp = match http.send(req) {
            Ok(resp) => resp,
            // The retry layer answered a spent budget for us: remember it is spent, so
            // the run stops sending.
            Err(error) if error.code == ErrorCode::RateLimited => {
                if let Ok(mut b) = self.budget.lock() {
                    b.remaining = Some(0);
                    b.reset = error
                        .details
                        .get("reset_at")
                        .and_then(serde_json::Value::as_str)
                        .and_then(|t| t.parse().ok())
                        .or(b.reset);
                }
                return Err(error);
            }
            Err(error) => return Err(error),
        };
        if let Ok(mut b) = self.budget.lock() {
            b.update(&resp);
        }
        if resp.status == 401 && authorized {
            return Err(self.token.rejected());
        }
        Ok(resp)
    }

    /// The repository's [`PER_PAGE`] newest releases (one conditional request), kept for
    /// the command's look-backs.
    fn listing(
        &self,
        w: &Wanted,
        owner: &str,
        repo: &str,
        http: &dyn Http,
    ) -> Result<Vec<ApiRelease>> {
        let mut req = self.api_request(&format!(
            "/repos/{owner}/{repo}/releases?per_page={PER_PAGE}"
        ));
        req.validators = true;
        let resp = self.send(req, http)?;
        if resp.status == 404 {
            return Err(Error::new(
                ErrorCode::NotFound,
                format!("{} does not exist on GitHub, or it is private", w.r#ref),
                Suggestion::command(["omaddons", "help", "install"]),
            ));
        }
        let body = resp.error_for_status("GitHub's releases API")?.bytes()?;
        let releases: Vec<ApiRelease> = from_json(&body, &w.r#ref)?;
        if let Ok(mut listed) = self.listed.lock() {
            listed.insert(w.r#ref.identity(), releases.clone());
        }
        Ok(releases)
    }

    fn list(&self, w: &Wanted, owner: &str, repo: &str, http: &dyn Http) -> Result<ReleaseSet> {
        let releases = self.listing(w, owner, repo, http)?;
        // No channel helps an empty list: the repository publishes no releases.
        if releases.is_empty() {
            return Err(Error::new(
                ErrorCode::NoCompatibleRelease,
                format!("{} has no published releases", w.r#ref),
                Suggestion::command([
                    "omaddons".to_owned(),
                    "install".to_owned(),
                    format!("git:https://github.com/{owner}/{repo}"),
                ]),
            ));
        }
        // Only a beta or alpha run lists releases, so no channel helps here either: the
        // newest are all drafts or untagged.
        let Some(release) = choose(&releases, w.channel) else {
            return Err(Error::new(
                ErrorCode::NoCompatibleRelease,
                format!(
                    "{}: no published {} release among the newest {PER_PAGE}",
                    w.r#ref,
                    channel_name(w.channel)
                ),
                Suggestion::command([
                    "omaddons".to_owned(),
                    "install".to_owned(),
                    format!("git:https://github.com/{owner}/{repo}"),
                ]),
            ));
        };
        self.release(w, owner, repo, release, true, http)
    }

    fn tagged(
        &self,
        w: &Wanted,
        owner: &str,
        repo: &str,
        tag: &str,
        http: &dyn Http,
    ) -> Result<ReleaseSet> {
        let release = self.api_tagged(w, owner, repo, tag, http)?;
        // The web path already found no usable release.json for this tag.
        self.release(w, owner, repo, &release, false, http)
    }

    /// The API's release tagged `tag` (one request).
    fn api_tagged(
        &self,
        w: &Wanted,
        owner: &str,
        repo: &str,
        tag: &str,
        http: &dyn Http,
    ) -> Result<ApiRelease> {
        let path = format!("/repos/{owner}/{repo}/releases/tags/{}", encode_path(tag));
        let resp = self.send(self.api_request(&path), http)?;
        if resp.status == 404 {
            return Err(Error::new(
                ErrorCode::NotFound,
                format!("{} has no release tagged {tag:?}", w.r#ref),
                Suggestion::command(["omaddons", "install", &w.r#ref.to_string()]),
            ));
        }
        let body = resp.error_for_status("GitHub's releases API")?.bytes()?;
        from_json(&body, &w.r#ref)
    }

    /// One release: from its `release.json` when it has one (and `manifest` allows),
    /// else from its zip assets.
    fn release(
        &self,
        w: &Wanted,
        owner: &str,
        repo: &str,
        release: &ApiRelease,
        manifest: bool,
        http: &dyn Http,
    ) -> Result<ReleaseSet> {
        let channel = if release.prerelease {
            Channel::Beta
        } else {
            Channel::Stable
        };
        let published_at = release.published_at.as_deref().and_then(|s| s.parse().ok());
        let json = release
            .assets
            .iter()
            .find(|a| a.name.eq("release.json"))
            .filter(|_| manifest);
        if let Some(json) = json
            && let Some(parsed) = manifest_at(&json.browser_download_url, http)?
        {
            let base = format!("https://github.com/{owner}/{repo}");
            let mut set = release_set(w, &base, &release.tag_name, &parsed);
            for r in &mut set.releases {
                r.channel = channel;
                r.published_at = published_at;
            }
            return Ok(set);
        }
        let assets: Vec<Asset> = release.assets.iter().filter_map(zip_asset).collect();
        if assets.is_empty() {
            return Err(Error::new(
                ErrorCode::NoCompatibleRelease,
                format!(
                    "{}@{} has no zip assets and no release.json",
                    w.r#ref, release.tag_name
                ),
                Suggestion::text("download the addon, then: omaddons install <path>"),
            )
            .alternative(Suggestion::command([
                "omaddons".to_owned(),
                "install".to_owned(),
                format!("git:https://github.com/{owner}/{repo}#{}", release.tag_name),
            ])));
        }
        Ok(ReleaseSet {
            r#ref: w.r#ref.clone(),
            releases: vec![Release {
                release_id: format!("{}@{}", w.r#ref, release.tag_name),
                version: release.tag_name.clone(),
                channel,
                published_at,
                assets,
                changelog_url: release.html_url.clone(),
                notes: None,
                name_hint: None,
                revision: None,
            }],
        })
    }
}

impl GithubRestFallback for GithubRest {
    fn fetch(&self, w: &Wanted, reason: &RestReason, http: &dyn Http) -> Result<ReleaseSet> {
        let Ref::GitHub { owner, repo } = &w.r#ref else {
            return Err(Error::internal(format!("the GitHub API got {}", w.r#ref)));
        };
        match reason {
            RestReason::Prerelease => self.list(w, owner, repo, http),
            RestReason::NoReleaseJson { tag, .. } => self.tagged(w, owner, repo, tag, http),
        }
    }

    fn is_prerelease(&self, w: &Wanted, tag: &str, http: &dyn Http) -> Result<bool> {
        let Ref::GitHub { owner, repo } = &w.r#ref else {
            return Err(Error::internal(format!("the GitHub API got {}", w.r#ref)));
        };
        let release = self.api_tagged(w, owner, repo, tag, http)?;
        Ok(release.prerelease || release.draft)
    }

    fn recent_releases(&self, w: &Wanted, http: &dyn Http) -> Result<Vec<ListedRelease>> {
        let Ref::GitHub { owner, repo } = &w.r#ref else {
            return Err(Error::internal(format!("the GitHub API got {}", w.r#ref)));
        };
        let kept = self
            .listed
            .lock()
            .ok()
            .and_then(|listed| listed.get(&w.r#ref.identity()).cloned());
        let releases = match kept {
            Some(releases) => releases,
            None => self.listing(w, owner, repo, http)?,
        };
        let when = |r: &ApiRelease| {
            r.published_at
                .as_deref()
                .and_then(|s| s.parse::<Timestamp>().ok())
        };
        let mut listed: Vec<&ApiRelease> = releases
            .iter()
            .filter(|r| !r.draft && !r.tag_name.is_empty())
            .collect();
        // Newest first, as `choose` picks the newest (undated last, in listing order).
        listed.sort_by_key(|r| std::cmp::Reverse(when(r)));
        Ok(listed
            .into_iter()
            .map(|r| ListedRelease {
                tag: r.tag_name.clone(),
                prerelease: r.prerelease,
                published_at: when(r),
                release_json: r.assets.iter().any(|a| a.name.eq("release.json")),
                assets: r.assets.iter().filter_map(zip_asset).collect(),
            })
            .collect())
    }
}

/// `OMADDONS_GITHUB_TOKEN` as set, when it is not blank: the token the user meant, valid
/// or not. Nothing else is ever read. Whether a header can carry it (a CR or LF would
/// split the request header) is `github_token::valid`'s to say, so a malformed variable
/// is an error naming it, never read as unset with another token in its place.
pub fn token_var(lookup: impl Fn(&str) -> Option<String>) -> Option<String> {
    lookup(TOKEN_VAR).filter(|t| !t.trim().is_empty())
}

/// A release as the API lists it; unknown fields are ignored and missing ones default.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ApiRelease {
    pub tag_name: String,
    pub prerelease: bool,
    pub draft: bool,
    /// RFC 3339.
    pub published_at: Option<String>,
    pub html_url: Option<String>,
    pub assets: Vec<ApiAsset>,
}

/// A release asset as the API lists it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ApiAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: Option<u64>,
    /// `sha256:<hex>` on assets uploaded since mid-2025.
    pub digest: Option<String>,
}

fn from_json<T: serde::de::DeserializeOwned>(body: &[u8], r: &Ref) -> Result<T> {
    serde_json::from_slice(body).map_err(|e| {
        Error::new(
            ErrorCode::Network,
            format!("{r}: GitHub's releases API answered something unreadable ({e})"),
            Suggestion::text("retry later; if it persists, GitHub changed its API"),
        )
        .retryable(true)
    })
}

/// The newest release `channel` admits, skipping drafts: by `published_at` when it can
/// be read, else the API's order (newest first).
pub fn choose(releases: &[ApiRelease], channel: Channel) -> Option<&ApiRelease> {
    let when = |r: &ApiRelease| {
        r.published_at
            .as_deref()
            .and_then(|s| s.parse::<Timestamp>().ok())
    };
    let mut best: Option<&ApiRelease> = None;
    for r in releases {
        let stable_only = matches!(channel, Channel::Stable);
        if r.draft || (stable_only && r.prerelease) || r.tag_name.is_empty() {
            continue;
        }
        if best.is_none_or(|b| when(r) > when(b)) {
            best = Some(r);
        }
    }
    best
}

/// A release's `release.json`, read from its github.com download URL (no REST); `None`
/// when it is missing or unusable, so the zips are used instead.
fn manifest_at(url: &str, http: &dyn Http) -> Result<Option<release_json::Manifest>> {
    let resp = http.send(Request::get(url, "release-json"))?;
    if resp.status == 404 {
        return Ok(None);
    }
    let body = resp.error_for_status("release.json")?.bytes()?;
    Ok(release_json::parse(&body).ok())
}

/// A `.zip` asset as a candidate, with the hints its name carries.
fn zip_asset(a: &ApiAsset) -> Option<Asset> {
    if !a.name.to_ascii_lowercase().ends_with(".zip") || a.browser_download_url.is_empty() {
        return None;
    }
    let (name_flavors, nolib) = name_hints(&a.name);
    Some(Asset {
        filename: a.name.clone(),
        location: AssetLocation::Url(a.browser_download_url.clone()),
        size: a.size,
        expected_hash: a
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            .and_then(ExpectedHash::sha256),
        flavors: Vec::new(),
        name_flavors,
        nolib,
    })
}

/// The words that name a flavor in a file name, matched whole. The packager's own
/// suffixes (`-classic`, `-bcc`, `-wrath`, `-cata`, `-mists`, `-titan`, `-forever`;
/// BigWigsMods/packager `release.sh`) and the names publishers spell out or tag with:
/// Pawn's `BurningCrusade`, `Cataclysm` and `Pandaria`, VuhDo's `catac` (its tag already
/// held `-cata`, so the packager added no suffix), `tbcc`, `mopc`, Forever's `camelot`.
const FLAVOR_WORDS: &[(FlavorHint, &[&str])] = &[
    (FlavorHint::Mainline, &["mainline", "retail"]),
    (FlavorHint::Classic, &["vanilla", "era"]),
    (FlavorHint::Bcc, &["bcc", "tbc", "tbcc", "burningcrusade"]),
    (FlavorHint::Wrath, &["wrath", "wotlk"]),
    (FlavorHint::Cata, &["cata", "catac", "cataclysm"]),
    (FlavorHint::Mists, &["mists", "mop", "mopc", "pandaria"]),
    (FlavorHint::Titan, &["titan"]),
    (FlavorHint::Forever, &["forever", "camelot"]),
];

/// Legacy client versions a file name may carry, as `version_in` finds them.
const LEGACY_VERSIONS: &[(FlavorHint, &str)] = &[
    (FlavorHint::VanillaLegacy, "1.12"),
    (FlavorHint::TbcLegacy, "2.4.3"),
    (FlavorHint::WrathLegacy, "3.3.5"),
    (FlavorHint::CataLegacy, "4.3.4"),
    (FlavorHint::MistsLegacy, "5.4.8"),
];

/// Flavor hints and the nolib flag from an asset's file name. Words are matched whole
/// (`Foo-classic`, `Foo_tbc`, `Foo-nolib`); client versions (`3.3.5`, `335`, `1.12`) map
/// to legacy families. `classic` alone, without a more specific word, is any classic.
pub fn name_hints(file_name: &str) -> (Vec<FlavorHint>, bool) {
    hints_of(file_name, &[])
}

/// The hints of `file_name` that are evidence of which clients it was built for: its
/// [`name_hints`], leaving out every word (and legacy version) that is also part of
/// one of the addon's `own_names` (its top-level folders, its repository or project).
/// `Foo_Classic-1.0.zip` shipping `Foo_Classic`, or `Titan-Panel-9.3.5.zip` shipping
/// `Titan`, says nothing about the client. Ranking keeps the raw hints.
pub fn evidence_hints(file_name: &str, own_names: &[&str]) -> Vec<FlavorHint> {
    let own: Vec<String> = own_names.iter().map(|n| n.to_ascii_lowercase()).collect();
    hints_of(file_name, &own).0
}

/// The words of a lowercase name, split as file names are.
fn words_of(lower: &str) -> impl Iterator<Item = &str> {
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
}

/// [`name_hints`] of `file_name`, ignoring the words and versions found in `own`
/// (lowercase names).
fn hints_of(file_name: &str, own: &[String]) -> (Vec<FlavorHint>, bool) {
    let lower = file_name.to_ascii_lowercase();
    let stem = lower.strip_suffix(".zip").unwrap_or(&lower);
    let own_words: Vec<&str> = own.iter().flat_map(|n| words_of(n)).collect();
    let words: Vec<&str> = words_of(stem).filter(|w| !own_words.contains(w)).collect();
    let has = |names: &[&str]| words.iter().any(|w| names.contains(w));
    let version = |v: &str| version_in(stem, &[v]) && !own.iter().any(|n| version_in(n, &[v]));
    let mut hints = Vec::new();
    let mut add = |hint: FlavorHint, yes: bool| {
        if yes && !hints.contains(&hint) {
            hints.push(hint);
        }
    };
    for (hint, names) in FLAVOR_WORDS {
        add(*hint, has(names));
    }
    for (hint, v) in LEGACY_VERSIONS {
        let word = *hint == FlavorHint::WrathLegacy && has(&["335", "335a"]);
        add(*hint, version(v) || word);
    }
    let specific_classic = hints.iter().any(|h| {
        matches!(
            h,
            FlavorHint::Classic
                | FlavorHint::Bcc
                | FlavorHint::Wrath
                | FlavorHint::Cata
                | FlavorHint::Mists
                | FlavorHint::Titan
                | FlavorHint::Forever
        )
    });
    if has(&["classic"]) && !specific_classic {
        hints.push(FlavorHint::ClassicAny);
    }
    (hints, has(&["nolib"]))
}

/// Whether `version` occurs in `stem` not inside a longer number (`3.3.5` in `v3.3.5a`,
/// not `1.12` in `11.12.0` or `1.120`).
fn version_in(stem: &str, versions: &[&str]) -> bool {
    versions.iter().any(|v| {
        stem.match_indices(v).any(|(i, _)| {
            let before = stem[..i].chars().next_back();
            let after = stem[i + v.len()..].chars().next();
            !before.is_some_and(|c| c.is_ascii_digit() || c == '.')
                && !after.is_some_and(|c| c.is_ascii_digit())
        })
    })
}

/// A tag's path segments, each percent-encoded.
fn encode_path(tag: &str) -> String {
    tag.split('/')
        .map(encode_segment)
        .collect::<Vec<_>>()
        .join("/")
}

const fn channel_name(channel: Channel) -> &'static str {
    match channel {
        Channel::Stable => "stable",
        Channel::Beta => "beta",
        Channel::Alpha => "alpha",
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn release(tag: &str, prerelease: bool, draft: bool, published: Option<&str>) -> ApiRelease {
        ApiRelease {
            tag_name: tag.to_owned(),
            prerelease,
            draft,
            published_at: published.map(str::to_owned),
            ..ApiRelease::default()
        }
    }

    #[test]
    fn rate_limit_request_has_the_api_headers() {
        let req = rate_limit_request("doctor-probe");
        assert_eq!(req.url, "https://api.github.com/rate_limit");
        assert_eq!(req.purpose, "doctor-probe");
        assert_eq!(
            req.headers,
            [
                (
                    "Accept".to_owned(),
                    "application/vnd.github+json".to_owned()
                ),
                ("X-GitHub-Api-Version".to_owned(), "2022-11-28".to_owned()),
            ],
            "no Authorization: the caller adds the token"
        );
        assert_eq!(
            (req.method, req.redirect, req.deadline),
            (
                crate::net::Method::Get,
                crate::net::RedirectMode::Follow,
                None
            )
        );
    }

    #[test]
    fn parse_rate_limit_cases() {
        let reset = Timestamp::from_second(1_793_600_000).unwrap();
        let cases: [(&str, &[u8], Option<RateLimit>); 6] = [
            (
                "the recorded shape",
                br#"{"resources":{"core":{"limit":60,"remaining":57,"reset":1793600000,"used":3},"search":{"limit":10,"remaining":10,"reset":1793596460}},"rate":{"limit":60,"remaining":57,"reset":1793600000}}"#,
                Some(RateLimit {
                    limit: 60,
                    remaining: 57,
                    reset_at: reset,
                }),
            ),
            (
                "remaining missing",
                br#"{"resources":{"core":{"limit":60,"reset":1793600000}}}"#,
                None,
            ),
            (
                "reset not a number",
                br#"{"resources":{"core":{"limit":60,"remaining":1,"reset":"soon"}}}"#,
                None,
            ),
            (
                "no core budget",
                br#"{"resources":{"search":{"limit":10,"remaining":10,"reset":1}}}"#,
                None,
            ),
            ("not JSON", b"not json", None),
            ("empty", b"", None),
        ];
        for (case, body, expected) in cases {
            assert_eq!(
                parse_rate_limit(body),
                expected,
                "{case}: {}",
                String::from_utf8_lossy(body)
            );
        }
    }

    /// Answers every request `200 []`, counting them.
    struct Empty(std::sync::atomic::AtomicUsize);

    impl Http for Empty {
        fn send(&self, req: Request) -> Result<Response> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(Response::new(
                200,
                Vec::new(),
                req.url,
                Box::new(std::io::Cursor::new(b"[]".to_vec())),
            ))
        }
    }

    /// Offline, a request is refused before its credential is resolved, so a command
    /// credential never runs; online it runs once, on the first request.
    #[test]
    fn offline_never_runs_a_credential_command() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("ran");
        let command = vec![
            "sh".to_owned(),
            "-c".to_owned(),
            format!("echo x >> '{}'; echo ghp_ok", marker.display()),
        ];
        let http = Empty(std::sync::atomic::AtomicUsize::new(0));
        let offline =
            GithubRest::with_github_token(GithubToken::command(command.clone())).offline(true);
        let err = offline
            .send(offline.api_request("/repos/o/r/releases"), &http)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Offline);
        assert_eq!(
            err.message,
            "offline: not requesting https://api.github.com/repos/o/r/releases"
        );
        assert!(!marker.exists(), "the command ran offline");
        assert_eq!(http.0.load(std::sync::atomic::Ordering::Relaxed), 0);

        let online = GithubRest::with_github_token(GithubToken::command(command));
        for _ in 0..2 {
            online
                .send(online.api_request("/repos/o/r/releases"), &http)
                .unwrap();
        }
        let runs = std::fs::read_to_string(&marker).unwrap();
        assert_eq!(runs.lines().count(), 1, "once per command");
    }

    /// A repository with no published releases (Bagnon, 2026-10-20): `--channel beta`
    /// cannot help, so the fix is its `git:` ref, never the beta channel again.
    #[test]
    fn an_empty_release_list_points_at_git() {
        let http = Empty(std::sync::atomic::AtomicUsize::new(0));
        let wanted = Wanted {
            r#ref: "gh:o/r".parse().unwrap(),
            channel: Channel::Beta,
            version: None,
        };
        let err = GithubRest::with_token(None)
            .fetch(&wanted, &RestReason::Prerelease, &http)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::NoCompatibleRelease);
        assert_eq!(err.message, "gh:o/r has no published releases");
        assert_eq!(
            err.fix.argv().unwrap(),
            ["omaddons", "install", "git:https://github.com/o/r"]
        );
        assert_eq!(http.0.load(std::sync::atomic::Ordering::Relaxed), 1);
    }

    #[test]
    fn channel_selection() {
        let list = [
            release("v3-draft", false, true, Some("2026-10-05T00:00:00Z")),
            release("v3-beta", true, false, Some("2026-10-04T00:00:00Z")),
            release("v2", false, false, Some("2026-10-01T00:00:00Z")),
            release("v1", false, false, Some("2026-09-01T00:00:00Z")),
        ];
        let tag = |c| choose(&list, c).map(|r| r.tag_name.as_str());
        assert_eq!(tag(Channel::Stable), Some("v2"));
        assert_eq!(tag(Channel::Beta), Some("v3-beta"));
        assert_eq!(tag(Channel::Alpha), Some("v3-beta"));
        // A stable release published after the prerelease wins beta too.
        let later = [
            release("v4", false, false, Some("2026-10-06T00:00:00Z")),
            release("v3-beta", true, false, Some("2026-10-04T00:00:00Z")),
        ];
        assert_eq!(
            choose(&later, Channel::Beta).map(|r| r.tag_name.as_str()),
            Some("v4")
        );
        // Without dates, the API's order decides.
        let undated = [
            release("b", true, false, None),
            release("a", false, false, None),
        ];
        assert_eq!(
            choose(&undated, Channel::Beta).map(|r| r.tag_name.as_str()),
            Some("b")
        );
        assert_eq!(
            choose(&undated, Channel::Stable).map(|r| r.tag_name.as_str()),
            Some("a")
        );
        let drafts = [release("d", false, true, None)];
        assert!(choose(&drafts, Channel::Beta).is_none());
    }

    #[test]
    fn asset_name_heuristics() {
        use FlavorHint::*;
        #[rustfmt::skip]
        let cases: &[(&str, &[FlavorHint], bool)] = &[
            ("ElvUI-3.3.5.zip",                 &[WrathLegacy],              false),
            ("ElvUI_v3.3.5a.zip",               &[WrathLegacy],              false),
            ("pfQuest-wotlk-335.zip",           &[Wrath, WrathLegacy],       false),
            ("Foo-1.12.1.zip",                  &[VanillaLegacy],            false),
            ("Foo-11.12.0.zip",                 &[],                         false),
            ("Foo-1.120.zip",                   &[],                         false),
            ("Foo-2.4.3.zip",                   &[TbcLegacy],                false),
            ("Foo-4.3.4.zip",                   &[CataLegacy],               false),
            ("Foo-5.4.8.zip",                   &[MistsLegacy],              false),
            ("Foo-classic.zip",                 &[ClassicAny],               false),
            ("Foo-Classic-Era.zip",             &[Classic],                  false),
            ("Foo-vanilla.zip",                 &[Classic],                  false),
            ("Foo-bcc-nolib.zip",               &[Bcc],                      true),
            ("Foo_TBC.zip",                     &[Bcc],                      false),
            ("Foo-Mainline.zip",                &[Mainline],                 false),
            ("Foo-retail-nolib.zip",            &[Mainline],                 true),
            ("Foo-wrath.zip",                   &[Wrath],                    false),
            ("Foo-cata.zip",                    &[Cata],                     false),
            ("Foo-catalog.zip",                 &[],                         false),
            ("Foo-mists.zip",                   &[Mists],                    false),
            ("Foo-MoP.zip",                     &[Mists],                    false),
            ("Foo-titan.zip",                   &[Titan],                    false),
            ("Foo-forever.zip",                 &[Forever],                  false),
            ("Foo_v1.2.zip",                    &[],                         false),
            ("Foo-camera.zip",                  &[],                         false),
            ("Foo-classic-tbc.zip",             &[Bcc],                      false),
            ("Foo-1.2.3-classic-nolib.zip",     &[ClassicAny],               true),
            ("Foo-12.1.5.zip",                  &[],                         false),
            ("GroupBulletinBoard-1.2.3.zip",    &[],                         false),
            ("FOO-NOLIB.ZIP",                   &[],                         true),
        ];
        for (name, hints, nolib) in cases {
            assert_eq!(name_hints(name), (hints.to_vec(), *nolib), "{name}");
        }
    }

    /// The flavor words publishers spell out or tag with, from real per-flavor releases
    /// (Pawn, HearKitty, VuhDo), matched whole: a project named with one inside a
    /// longer word gives none.
    #[test]
    fn spelled_out_and_tagged_flavor_words() {
        use FlavorHint::*;
        #[rustfmt::skip]
        let cases: &[(&str, &[FlavorHint])] = &[
            ("VuhDo-v3.218-catac.zip",          &[Cata]),
            ("Pawn-2.9.0-Pandaria.zip",         &[Mists]),
            ("Pawn-2.9.0-BurningCrusade.zip",   &[Bcc]),
            ("Pawn-2.9.0-Cataclysm.zip",        &[Cata]),
            ("Foo-mopc.zip",                    &[Mists]),
            ("Foo-tbcc.zip",                    &[Bcc]),
            ("Foo-camelot.zip",                 &[Forever]),
            ("ClassicCastbars-1.0.zip",         &[]),
            ("TitanPanel-9.3.5.zip",            &[]),
        ];
        for (name, hints) in cases {
            assert_eq!(name_hints(name), (hints.to_vec(), false), "{name}");
        }
    }

    /// Evidence leaves out the words of the addon's own names: its folders, its
    /// repository or project.
    #[test]
    fn evidence_leaves_out_the_addons_own_names() {
        assert_eq!(evidence_hints("Foo_Classic-1.0.zip", &["Foo_Classic"]), []);
        assert_eq!(evidence_hints("Titan-Panel-9.3.5.zip", &["Titan"]), []);
        assert_eq!(
            evidence_hints("classic-foo-1.0.zip", &["classic-foo", "ClassicFoo"]),
            []
        );
        assert_eq!(
            evidence_hints("Foo-1.0-retail.zip", &["Foo"]),
            [FlavorHint::Mainline]
        );
        assert_eq!(
            evidence_hints("Foo_Classic-1.0-tbc.zip", &["Foo_Classic"]),
            [FlavorHint::Bcc],
            "the folder's word goes, the file's own flavor stays"
        );
        assert_eq!(
            evidence_hints("ElvUI-3.3.5.zip", &["ElvUI"]),
            [FlavorHint::WrathLegacy]
        );
        assert_eq!(
            evidence_hints("Foo-3.3.5-1.0.zip", &["Foo-3.3.5"]),
            [],
            "a version in the addon's own name"
        );
    }

    #[test]
    fn only_zips_become_candidates_with_their_digests() {
        let digest = format!("sha256:{}", "AB".repeat(32));
        let asset = |name: &str| ApiAsset {
            name: name.to_owned(),
            browser_download_url: format!("https://github.com/o/r/releases/download/v1/{name}"),
            size: Some(3),
            digest: Some(digest.clone()),
        };
        let zip = zip_asset(&asset("Foo-1.0.zip")).unwrap();
        assert_eq!(
            zip.expected_hash,
            Some(ExpectedHash::Sha256("ab".repeat(32)))
        );
        assert_eq!(zip.size, Some(3));
        assert!(zip_asset(&asset("Foo.AppImage")).is_none());
        assert!(zip_asset(&asset("Foo.zip.blockmap")).is_none());
    }

    fn response(headers: &[(&str, &str)]) -> Response {
        let headers = headers
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Response::new(200, headers, format!("{API}/x"), Box::new(std::io::empty()))
    }

    #[test]
    fn budget_states() {
        let mut b = Budget::default();
        assert!(b.allows(), "unknown allows the first request");
        b.update(&response(&[
            ("X-RateLimit-Remaining", "6"),
            ("X-RateLimit-Reset", "1800000000"),
        ]));
        assert!(b.allows());
        assert_eq!(b.reset, Timestamp::from_second(1_800_000_000).ok());
        b.update(&response(&[("x-ratelimit-remaining", "5")]));
        assert!(!b.allows(), "the reserve is kept");
        assert_eq!(
            b.reset,
            Timestamp::from_second(1_800_000_000).ok(),
            "reset carried"
        );
        b.update(&response(&[]));
        assert_eq!(
            b.remaining,
            Some(5),
            "a response without the headers changes nothing"
        );
    }

    #[test]
    fn the_token_comes_only_from_its_own_variable_and_goes_only_to_the_api() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    // ubs:ignore — comparing variable names, not secrets
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| (*v).to_owned())
            }
        };
        assert_eq!(token_var(env(&[("GITHUB_TOKEN", "ghp_x")])), None);
        assert_eq!(token_var(env(&[(TOKEN_VAR, "  ")])), None);
        assert_eq!(
            token_var(env(&[(TOKEN_VAR, "ghp_y")])).as_deref(),
            Some("ghp_y")
        );
        // One that would split the request header is read, to be refused by name: never
        // sent, and never read as unset.
        let splitting = token_var(env(&[(TOKEN_VAR, "a\r\nX-Evil: 1")])).unwrap();
        assert!(!crate::sources::github_token::valid(splitting.trim()));

        let auth = |rest: &GithubRest| {
            let bare = rest.api_request("/repos/o/r/releases");
            assert!(bare.url.starts_with("https://api.github.com/"));
            assert!(
                !bare
                    .headers
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("authorization")),
                "the token is added only as it is sent"
            );
            let (req, _) = rest.authorized(bare).unwrap();
            req.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
                .map(|(_, v)| v.clone())
        };
        let anonymous = GithubRest::with_token(token_var(env(&[("GITHUB_TOKEN", "ghp_x")])));
        assert_eq!(auth(&anonymous), None);
        let authed = GithubRest::with_token(Some("ghp_y".into()));
        assert_eq!(auth(&authed).as_deref(), Some("Bearer ghp_y"));
        assert!(
            !format!("{authed:?}").contains("ghp_y"),
            "Debug hides the token"
        );
    }

    proptest! {
        #[test]
        fn any_name_gives_hints(name in ".{0,64}") {
            let _ = name_hints(&name);
        }

        /// A word of the addon's own folder names, added to its file name, never adds
        /// evidence.
        #[test]
        fn a_folder_word_never_adds_evidence(
            base in prop::collection::vec(word(), 1..4),
            folder in prop::collection::vec(word(), 1..3),
            pick in any::<prop::sample::Index>(),
        ) {
            let folder = folder.join("_");
            let added = pick.get(&folder.split('_').collect::<Vec<_>>()).to_owned();
            let name = format!("{}.zip", base.join("-"));
            let with = format!("{}-{added}.zip", base.join("-"));
            let before = evidence_hints(&name, &[&folder]);
            let after = evidence_hints(&with, &[&folder]);
            prop_assert!(
                after.iter().all(|h| before.contains(h)),
                "{name} {before:?} -> {with} {after:?} (folder {folder})"
            );
        }
    }

    /// File-name words: flavor words, version-like numbers and plain names.
    fn word() -> impl Strategy<Value = String> {
        prop_oneof![
            prop::sample::select(
                FLAVOR_WORDS
                    .iter()
                    .flat_map(|(_, w)| w.iter())
                    .chain(&["classic", "nolib", "335", "335a", "foo", "panel"])
                    .map(|w| (*w).to_owned())
                    .collect::<Vec<_>>()
            ),
            "[a-z]{1,8}",
            "[0-9]{1,3}",
        ]
    }
}
