//! Network and filesystem-scan politeness constants. Change a value here or nowhere.
//!
//! These are the vision §5.13 `src/politeness.rs` table (D22), plus `MAX_REDIRECTS`
//! (decided with the net-core bead). Changing a default means updating that table in a
//! comment on the vision bead. Only `DEFAULT_CHECK_INTERVAL` may be overridden from
//! config; see [`crate::limits::EffectiveLimits`].

use std::time::Duration;

use crate::limits::{LimitInfo, LimitUnit, LimitValue, limit, ms};

/// Sent with every request.
pub const USER_AGENT: &str = concat!("omaddons/", env!("CARGO_PKG_VERSION"));
/// Size of the global request worker pool.
pub const MAX_CONCURRENT_REQUESTS: usize = 6;
/// Concurrent requests per host; also protects the github.com web endpoints'
/// undocumented secondary limits.
pub const MAX_CONCURRENT_PER_HOST: usize = 3;
/// TCP and TLS connect timeout.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Timeout for a whole JSON API call: DNS, connect, headers and body (ureq's
/// `timeout_global`).
pub const API_READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Timeout for a whole archive download.
pub const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
/// Retries for idempotent GETs only, on 429, 5xx, timeout or connection reset.
pub const MAX_RETRIES: u32 = 3;
/// First backoff step; exponential ×2 with full jitter.
pub const BACKOFF_BASE: Duration = Duration::from_millis(500);
/// Largest backoff step.
pub const BACKOFF_MAX: Duration = Duration::from_secs(8);
/// A longer `Retry-After` fails with `rate_limited` and the reset time.
pub const RETRY_AFTER_CAP: Duration = Duration::from_secs(60);
/// `outdated` reuses the last per-source result inside this window unless `--refresh`.
pub const SOURCE_RECHECK_MIN_INTERVAL: Duration = Duration::from_secs(15 * 60);
/// `info`'s `about` reuses what a source said of a project inside this window unless
/// `--refresh`: a description, author or star count moves slowly, and a page opened
/// again costs no request (one GitHub REST request per repository a day at most).
pub const ABOUT_RECHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// Widget background check interval. (config)
pub const DEFAULT_CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// Minimum age of the WoWInterface file list before a refetch, or the server's
/// `max-age`, whichever is larger.
pub const WOWI_FILELIST_MIN_AGE: Duration = Duration::from_secs(60 * 60);
/// For the REST-only GitHub paths (beta/alpha, repos without `release.json`, search):
/// at or below this `X-RateLimit-Remaining`, stop and return `rate_limited` with the
/// reset time.
pub const GITHUB_REST_RESERVE: u32 = 5;
/// `POST /v1/mods` ids per request (server maximum UNVERIFIED).
pub const CURSEFORGE_BATCH_SIZE: usize = 50;
/// WoWInterface `filedetails` ids per request (server maximum UNVERIFIED).
pub const WOWI_DETAILS_BATCH_SIZE: usize = 50;
/// Scan depth under each `drive_c` and under `~/Games`.
pub const DISCOVERY_MAX_DEPTH: usize = 4;
/// Directories skipped under `drive_c`, matched case-insensitively.
/// `ProgramData/Battle.net/Agent/product.db` is read directly as a hint.
pub const DISCOVERY_SKIP_DIRS: &[&str] = &["windows", "users", "ProgramData"];
/// Directories visited per scan before stopping with a warning.
pub const DISCOVERY_MAX_DIRS: usize = 50_000;
/// Redirect hops followed per request before failing with `network`; every hop is
/// checked against the host allowlist.
pub const MAX_REDIRECTS: usize = 5;
/// Repositories one `search` asks GitHub's search API for (one request per run).
pub const GITHUB_SEARCH_PER_PAGE: usize = 20;
/// Releases a GitHub look-back reads, newest first, for one whose `release.json` declares
/// the client: what `releases.atom` holds. One `release.json` request each, sequential,
/// stopping at the first match.
pub const LOOK_BACK_MAX_RELEASES: usize = 10;
/// Consecutive older releases whose `release.json` declares the same clients, none of
/// them this one, after which a look-back stops: the repository publishes one track.
pub const LOOK_BACK_SAME_TRACK: usize = 3;
/// Listed GitHub releases whose `release.json` one `info --releases` reads to judge them
/// (omad-8c50i.79), newest first, among those the release memo does not hold: one
/// github.com download each, no REST request. The rest are judged without, and a later
/// listing reads the next ones.
pub const INFO_RELEASES_METADATA_MAX: usize = 5;

/// Every politeness constant, in table order.
pub const REGISTRY: &[LimitInfo] = &[
    limit(
        "USER_AGENT",
        LimitValue::Text(USER_AGENT),
        LimitUnit::Text,
        None,
        "All requests",
    ),
    limit(
        "MAX_CONCURRENT_REQUESTS",
        LimitValue::Count(MAX_CONCURRENT_REQUESTS as u64),
        LimitUnit::Count,
        None,
        "Global worker pool",
    ),
    limit(
        "MAX_CONCURRENT_PER_HOST",
        LimitValue::Count(MAX_CONCURRENT_PER_HOST as u64),
        LimitUnit::Count,
        None,
        "Also protects github.com web endpoints' undocumented secondary limits",
    ),
    limit(
        "CONNECT_TIMEOUT",
        LimitValue::Millis(ms(CONNECT_TIMEOUT)),
        LimitUnit::Ms,
        None,
        "Connect timeout",
    ),
    limit(
        "API_READ_TIMEOUT",
        LimitValue::Millis(ms(API_READ_TIMEOUT)),
        LimitUnit::Ms,
        None,
        "JSON API calls",
    ),
    limit(
        "DOWNLOAD_TIMEOUT",
        LimitValue::Millis(ms(DOWNLOAD_TIMEOUT)),
        LimitUnit::Ms,
        None,
        "Whole archive download",
    ),
    limit(
        "MAX_RETRIES",
        LimitValue::Count(MAX_RETRIES as u64),
        LimitUnit::Count,
        None,
        "Idempotent GET only; 429, 5xx, timeout or connection reset",
    ),
    limit(
        "BACKOFF_BASE",
        LimitValue::Millis(ms(BACKOFF_BASE)),
        LimitUnit::Ms,
        None,
        "Exponential x2, full jitter",
    ),
    limit(
        "BACKOFF_MAX",
        LimitValue::Millis(ms(BACKOFF_MAX)),
        LimitUnit::Ms,
        None,
        "Largest backoff step",
    ),
    limit(
        "RETRY_AFTER_CAP",
        LimitValue::Millis(ms(RETRY_AFTER_CAP)),
        LimitUnit::Ms,
        None,
        "A longer Retry-After fails with rate_limited and the reset time",
    ),
    limit(
        "SOURCE_RECHECK_MIN_INTERVAL",
        LimitValue::Millis(ms(SOURCE_RECHECK_MIN_INTERVAL)),
        LimitUnit::Ms,
        None,
        "outdated reuses the last per-source result inside the window unless --refresh",
    ),
    limit(
        "ABOUT_RECHECK_INTERVAL",
        LimitValue::Millis(ms(ABOUT_RECHECK_INTERVAL)),
        LimitUnit::Ms,
        None,
        "info's about reuses what a source said of a project inside the window unless --refresh",
    ),
    limit(
        "DEFAULT_CHECK_INTERVAL",
        LimitValue::Millis(ms(DEFAULT_CHECK_INTERVAL)),
        LimitUnit::Ms,
        Some("default_check_interval"),
        "Widget background check (config.toml: check_interval_hours)",
    ),
    limit(
        "WOWI_FILELIST_MIN_AGE",
        LimitValue::Millis(ms(WOWI_FILELIST_MIN_AGE)),
        LimitUnit::Ms,
        None,
        "Or the server's max-age, whichever is larger",
    ),
    limit(
        "GITHUB_REST_RESERVE",
        LimitValue::Count(GITHUB_REST_RESERVE as u64),
        LimitUnit::Count,
        None,
        "REST-only paths stop at or below this X-RateLimit-Remaining with rate_limited",
    ),
    limit(
        "CURSEFORGE_BATCH_SIZE",
        LimitValue::Count(CURSEFORGE_BATCH_SIZE as u64),
        LimitUnit::Count,
        None,
        "POST /v1/mods ids per request (server maximum UNVERIFIED)",
    ),
    limit(
        "WOWI_DETAILS_BATCH_SIZE",
        LimitValue::Count(WOWI_DETAILS_BATCH_SIZE as u64),
        LimitUnit::Count,
        None,
        "filedetails ids per request (server maximum UNVERIFIED)",
    ),
    limit(
        "DISCOVERY_MAX_DEPTH",
        LimitValue::Count(DISCOVERY_MAX_DEPTH as u64),
        LimitUnit::Count,
        None,
        "Under each drive_c and under ~/Games",
    ),
    limit(
        "DISCOVERY_SKIP_DIRS",
        LimitValue::List(DISCOVERY_SKIP_DIRS),
        LimitUnit::List,
        None,
        "Under drive_c, case-insensitive; product.db is read directly as a hint",
    ),
    limit(
        "DISCOVERY_MAX_DIRS",
        LimitValue::Count(DISCOVERY_MAX_DIRS as u64),
        LimitUnit::Count,
        None,
        "Directories visited per scan before stopping with a warning",
    ),
    limit(
        "MAX_REDIRECTS",
        LimitValue::Count(MAX_REDIRECTS as u64),
        LimitUnit::Count,
        None,
        "Hops followed per request; every hop is checked against the allowlist",
    ),
    limit(
        "GITHUB_SEARCH_PER_PAGE",
        LimitValue::Count(GITHUB_SEARCH_PER_PAGE as u64),
        LimitUnit::Count,
        None,
        "Repositories one search asks GitHub's search API for (10 requests a minute unauthenticated)",
    ),
    limit(
        "LOOK_BACK_MAX_RELEASES",
        LimitValue::Count(LOOK_BACK_MAX_RELEASES as u64),
        LimitUnit::Count,
        None,
        "Releases a GitHub look-back reads for this client's newest build (one release.json request each, stopping at the first)",
    ),
    limit(
        "LOOK_BACK_SAME_TRACK",
        LimitValue::Count(LOOK_BACK_SAME_TRACK as u64),
        LimitUnit::Count,
        None,
        "Consecutive releases declaring the same other clients after which a look-back stops (one track)",
    ),
    limit(
        "INFO_RELEASES_METADATA_MAX",
        LimitValue::Count(INFO_RELEASES_METADATA_MAX as u64),
        LimitUnit::Count,
        None,
        "Listed GitHub releases whose release.json one info --releases reads to judge them, among those not remembered (one download each)",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_agent_names_the_crate_version() {
        assert_eq!(
            USER_AGENT.strip_prefix("omaddons/"),
            Some(env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn spot_check_values() {
        assert_eq!(BACKOFF_BASE.as_millis(), 500);
        assert_eq!(DEFAULT_CHECK_INTERVAL.as_secs(), 6 * 3600);
        assert_eq!(SOURCE_RECHECK_MIN_INTERVAL.as_secs(), 15 * 60);
        assert_eq!(DISCOVERY_SKIP_DIRS, ["windows", "users", "ProgramData"]);
        assert_eq!(MAX_CONCURRENT_REQUESTS, 6);
        assert_eq!(MAX_CONCURRENT_PER_HOST, 3);
    }
}
