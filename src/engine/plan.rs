//! Planning (vision §5.5 step 1, DEC-15): every requested change resolved, without the
//! lock, into concrete folder operations against a snapshot that records each target's
//! `generation` (D24: the commit revalidates under the lock).
//!
//! Resolution is the fetch/select/verify split (§5.4, D28): each distinct ref is
//! fetched once across all targets, candidates are selected per target, downloaded
//! into the blob cache, inspected and verified with the client's own load rules (D5);
//! the first that verifies wins. Then ownership and the running policy judge the
//! folder operations, so every refusal surfaces before anything is staged. Downloads
//! are the only writes, and only under `<cache>`, so `--dry-run` returns this plan
//! as-is and warms the cache.
//!
//! A failure for one change on one target is recorded in `failures` and the rest still
//! plans; the command layer turns that into `partial` (or `--strict` exit 6).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use jiff::Timestamp;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use super::blobs::{
    BlobCache, BlobRef, DamagedBlob, DownloadTarget, Fetched, Storage, damaged_instead, is_sha256,
};
use super::edit::{
    EditField, RecordEdit, RecordGuard, apply_edit, apply_edits, changed_fields, effective_edits,
    sorted_names,
};
use super::indexes::{DepIndexes, IndexLookups};
use super::inspect::{
    ArchiveLimits, FolderVerdict, Grade, Inspected, SkippedFolder, grade, inspect, inspect_dir,
    partition, verify,
};
use super::ownership::{self, AllowedOp, FolderChange, Transfer, WorkingView};
use super::retention::RetentionLimits;
use super::running::{self, PolicyContext, PolicyOp};
use super::swap::SwapOp;
use super::witness::{self, ApprovalWitness, InputWitness, WitnessCtx, WitnessScope};
use crate::error::{Error, ErrorBody, ErrorCode, Result, Suggestion, Warning, WarningCode};
use crate::fsx::{ScopeTable, TreeDigest, WriteSession, Writer, ensure_dir_all, failpoint};
use crate::inventory::{
    Depth, FolderClass, Inventory, MissingFolder, OwnedOn, inventory_shared, sibling_records,
};
use crate::limits::{DEPENDENCY_MAX_ADDONS, DEPENDENCY_MAX_DEPTH};
use crate::model::{
    Actor, AddonReason, AddonRecord, AddonState, AssetLocation, Candidate, Channel, ExpectedHash,
    FlavorHint, FolderName, InstalledRelease, MutableFolderName, RankReason, Ref, ReleaseKey,
    ReleaseSet, ReloadRequired, SkipIdentity, SkippedRelease, Target, TargetKey, TxId, TxKind,
    VersionConfidence,
};
use crate::net::Http;
use crate::output::{Phase, ProgressSink, Subject};
use crate::resolve::cache::ReleaseCache;
use crate::resolve::catalog::Catalog;
use crate::resolve::deps::{
    AmbiguityReason, BridgeDependency, DepLookups, DepResolution, DepView, Leaving, Left,
    MissingReason, Satisfier, Standing, TukuiDirs, ViewFolder, WowiDirs, bridge_dependencies,
    edges_gained, is_satisfied, needed_folders, requirements_left, resolve,
};
use crate::resolve::select::{EmptyReason, NameEvidence, declares_client, name_evidence, select};
use crate::resolve::updates::is_static;
use crate::rules::{Family, RulesTable};
use crate::sources::github_rest::evidence_hints;
use crate::sources::{SourceId, SourceRegistry, Wanted, wowace};
use crate::state::config::RunningPolicy;
use crate::state::files_index::{FilesIndex, FolderIndex};
use crate::state::memo::{CandidateFact, VerdictFact, merge_fact};
use crate::state::paths::{ClientPaths, Paths};
use crate::state::records::{TargetRecord, load_record};
use crate::state::store;
use crate::toc::{DiskFolder, TocLevel, Verdict, WrongFlavorReason, loaded_toc};

/// The plan format's version.
pub const SCHEMA_VERSION: &str = "1.0";

/// What a command asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRequest {
    pub targets: Vec<TargetRequest>,
    pub force: bool,
    pub while_running: bool,
    pub dry_run: bool,
    /// The transaction kind, whatever the changes are (`adopt`, `pin`, `sync`).
    pub kind: Option<TxKind>,
    /// `--no-deps`: install only what was asked for; what the TOCs require is still
    /// checked and warned about.
    pub no_deps: bool,
    /// Collect an approval witness per target while planning (`Plan.witnesses`), with
    /// what it covers beyond the plan; `None` collects none.
    pub witness: Option<WitnessScope>,
    /// Whom the plan answers to: a person (every command but `update --auto`), or nobody,
    /// for whom every release the planner settles must have stood for a while.
    pub policy: UpdatePolicy,
}

/// Whom a plan answers to (design 7.6). `Attended`: a person, who installs what was
/// asked. `Unattended`: nobody watches (`update --auto`), so every release the planner
/// finally settles for a request that names no version (the first choice, a look-back's,
/// a new dependency's) must have stood `min_age` since this machine first saw it, as of
/// `now`; one that has not is held ([`Held`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UpdatePolicy {
    #[default]
    Attended,
    Unattended {
        min_age: std::time::Duration,
        now: Timestamp,
    },
}

/// The changes for one target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetRequest {
    pub target: Target,
    pub changes: Vec<RequestedChange>,
    /// What the command means when only records change (see [`target_kind`]).
    pub default_kind: TxKind,
    /// Versions to fetch for dependencies that resolve to these refs (by identity);
    /// a lock never pins.
    pub dependency_locks: BTreeMap<Ref, String>,
}

/// One requested change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestedChange {
    Install {
        r#ref: Ref,
        /// Resolved by the app: `--channel`, else the recorded channel, else
        /// `default_channel`, else stable.
        channel: Channel,
        /// `--channel` (or a desired-state entry) chose `channel`, not the record or a
        /// default.
        channel_explicit: bool,
        /// `--version`, or a release URL's tag.
        version: Option<String>,
        /// `--file <zip>`: this archive instead of the release's assets.
        file: Option<PathBuf>,
        /// The name a new addon is recorded under (the catalog's); `None` derives it
        /// from the archive's folders. An installed addon keeps its own.
        name: Option<String>,
        /// What happens to an installed addon's pin.
        pin: PinIntent,
        /// `Explicit` for a user's request (it promotes a dependency); `update` and
        /// `pin --version` pass the recorded reason.
        reason: AddonReason,
        /// Install the chosen release even when it is the installed one. A pinned addon
        /// is reinstalled at its pinned release.
        reinstall: bool,
        /// `sync --locked`: the archive the desired state recorded (its `sha256`), used
        /// from the blob cache while it is there and still hashes to it. Internal.
        blob_sha256: Option<String>,
        /// A pasted release-asset link's file name: that asset or nothing.
        asset: Option<String>,
        /// With `version`: the release's source revision the desired state recorded
        /// (WowAce), so exactly that tree is installed, whatever the tag says now.
        revision: Option<u32>,
        /// `--any-flavor` / `--no-any-flavor`, or a desired-state entry's `any_flavor`.
        any_flavor: AnyFlavorIntent,
        /// `skip --back`: this install goes back from the installed release, which it
        /// marks skipped (design 7.5.4). `None` for every other install. Boxed: the
        /// expected release would make every other change as large.
        rollback: Option<Box<RollbackOf>>,
    },
    Remove {
        addon: String,
    },
    /// `sync --prune`: remove an installed addon the desired state no longer lists,
    /// unless an addon this transaction installs or updates requires one of its folders,
    /// or one kept that way requires it through the record: then it stays as it is
    /// ([`kept_prunes`]). A listed addon that is new has no record yet for the command to
    /// read its requirements from, so what it requires is decided here, from its archive,
    /// before anything is removed.
    Prune {
        addon: String,
    },
    /// The newest compatible release of an installed addon, keeping its pin, channel
    /// and reason: a pinned addon stays where it is (`addon_pinned`).
    Update {
        addon: String,
        /// For a record versioned by its TOC (an identified adoption): the installed
        /// primary folder's in-family interface. A candidate below it, or out of date on
        /// this client, is refused (M2-D42), so an adopted newer build is never replaced
        /// by an older one.
        installed_primary_interface: Option<u32>,
    },
    /// A change to the record alone (an adoption names its addon in its spec).
    Edit {
        addon: String,
        edit: RecordEdit,
    },
}

/// What a change does to an installed addon's pin. A pin intent never moves the
/// release by itself: only a version, or a newer release under `Keep`, does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PinIntent {
    /// The recorded pin stays; a new addon is unpinned.
    #[default]
    Keep,
    Pin,
    Unpin,
}

/// What a change does to an installed addon's `--any-flavor` setting
/// ([`AddonRecord::any_flavor`]): kept as recorded unless a request sets or clears it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AnyFlavorIntent {
    /// The recorded setting stays; a new addon has none.
    #[default]
    Keep,
    Set,
    Clear,
}

impl AnyFlavorIntent {
    /// Whether an install under this intent judges builds with the setting, given the
    /// installed record.
    pub fn applies(self, existing: Option<&AddonRecord>) -> bool {
        match self {
            Self::Keep => existing.is_some_and(|e| e.any_flavor),
            Self::Set => true,
            Self::Clear => false,
        }
    }
}

/// The intent of an install, kept on its work so that [`carry_over`] runs again under
/// the lock against the record as it is then: a pin committed between planning and the
/// lock survives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallIntent {
    pub channel: Channel,
    pub channel_explicit: bool,
    pub version: Option<String>,
    pub pin: PinIntent,
    pub reason: AddonReason,
    pub reinstall: bool,
    /// Requesters the planner itself adds: the dependency resolver's requester on its
    /// own installs. Empty for user requests.
    pub required_by_add: BTreeSet<String>,
    pub required_by_remove: BTreeSet<String>,
    /// The floor a candidate must reach (`Update.installed_primary_interface`).
    pub floor_interface: Option<u32>,
    /// A reinstall's installed release as planned against (`Some(release_id)`): under the
    /// lock, a record that moved since (a concurrent update) refuses the reinstall
    /// instead of rolling it back. `None` for every other install.
    pub reinstall_of: Option<Option<String>>,
    /// The one asset to install, by file name (a pasted release-asset link): never
    /// another asset of the release.
    pub asset: Option<String>,
    /// `--any-flavor` / `--no-any-flavor`; the resolver's installs always `Keep`.
    pub any_flavor: AnyFlavorIntent,
    /// Set on the second pass of a GitHub look-back. A look-back never looks back again.
    pub looked_back: Option<LookedBack>,
    /// Set when an unattended run tries a release that has settled in place of the newest,
    /// which has not (RG-82). Its release is fetched by its tag, and everything else holds
    /// as for a request that names no version: the gate, the skip marks, the pin. It never
    /// looks back, and never tries another.
    pub settled: bool,
    /// A rollback's duties (`RequestedChange::Install.rollback`), checked again under
    /// the lock against the record as it is then.
    pub rollback: Option<RollbackOf>,
    /// The ref of the addon of this install's name that the same transaction prunes (an
    /// `addons.toml` entry moved to another source; [`replaced_prunes`]): the install
    /// replaces it as an update, without `--force`, under the lock too while the record
    /// still holds it from that ref.
    pub replaces: Option<Ref>,
}

/// What makes an install a rollback (design 7.5.4, decision RG-D25): it goes back from
/// the installed release and marks that release skipped (`origin: rollback`), in the
/// same commit. Both duties hold at planning and again under the commit lock, against
/// the record as it is then, so a command copied from an old `errors` run can neither
/// roll back a release it was never about nor mark one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollbackOf {
    /// The release the addon must be at (the suspect transaction's `to`): a record that
    /// is not [`InstalledRelease::same_artifact`] as it, or no record, refuses with
    /// `plan_stale` and nothing is written. `None` for the label form (`--to V` on an
    /// addon whose installed release has no key), which only marks.
    pub expect: Option<InstalledRelease>,
    /// The release id of the release going back to, for its archive in the blob cache:
    /// an offline rollback needs no release memo fact to name it.
    pub restore_release_id: Option<String>,
    /// The release going back to as a transaction's snapshot holds it, when its archive
    /// cannot be had: it installs from there, and no source is asked (RG-81).
    pub kept: Option<super::kept::Kept>,
}

/// The `plan_stale` of a rollback whose addon is not at the release it goes back from:
/// moved on (`existing`), or gone. Not retryable: the same command refuses again.
fn rollback_moved(
    addon: &str,
    existing: Option<&AddonRecord>,
    expect: &InstalledRelease,
    target: &str,
) -> Error {
    let message = match existing {
        Some(e) => format!(
            "{} is at {}, not at {}, the release this rollback goes back from",
            e.name, e.version, expect.version
        ),
        None => format!(
            "{addon} is not installed on {target}; this rollback went back from {}",
            expect.version
        ),
    };
    Error::plan_stale(
        crate::error::PlanStaleSource::Moved,
        &[crate::error::StalePart::Targets],
        message,
        Suggestion::command(["omaddons", "list", "-t", target]),
    )
}

/// Refuses a rollback whose addon is not at the release it goes back from (see
/// [`RollbackOf::expect`]): at planning, and under the lock against the record then.
fn rollback_holds(
    intent: &InstallIntent,
    addon: &str,
    existing: Option<&AddonRecord>,
    target: &str,
) -> Result<()> {
    let Some(expect) = intent.rollback.as_ref().and_then(|r| r.expect.as_ref()) else {
        return Ok(());
    };
    match existing {
        Some(e) if InstalledRelease::of(e).same_artifact(expect) => Ok(()),
        _ => Err(rollback_moved(addon, existing, expect, target)),
    }
}

/// The mark a rollback leaves on the release it goes back from (`origin: rollback`),
/// added to `record` (the record the install leaves) through the one way marks are
/// added, so a full list fails the change before it commits. Nothing for another
/// install, or one with no installed release to leave.
fn mark_rollback(
    intent: &InstallIntent,
    existing: Option<&AddonRecord>,
    record: &mut AddonRecord,
    target: &str,
) -> Result<()> {
    let (Some(_), Some(left)) = (&intent.rollback, existing) else {
        return Ok(());
    };
    let mark = SkippedRelease::pending(
        ReleaseKey::of_record(left),
        left.version.clone(),
        crate::model::SkipOrigin::Rollback,
    );
    record
        .add_skip(mark)
        .map(|_| ())
        .map_err(|full| super::edit::skips_full(&full, target))
}

/// The second pass of a GitHub look-back: the newest release's tag, which had no build
/// for this client, and when the release found was published (from the feed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookedBack {
    pub newest: String,
    pub published: Option<Timestamp>,
}

impl InstallIntent {
    /// The intent of a user's request.
    fn requested(
        channel: Channel,
        channel_explicit: bool,
        version: Option<String>,
        pin: PinIntent,
        reason: AddonReason,
        reinstall: bool,
    ) -> Self {
        Self {
            channel,
            channel_explicit,
            version,
            pin,
            reason,
            reinstall,
            required_by_add: BTreeSet::new(),
            required_by_remove: BTreeSet::new(),
            floor_interface: None,
            reinstall_of: None,
            asset: None,
            any_flavor: AnyFlavorIntent::Keep,
            looked_back: None,
            settled: false,
            rollback: None,
            replaces: None,
        }
    }

    /// The dependency resolver's own install: reason `dependency` with its requester. A
    /// user request never names a requester, so an `update` of a dependency, which
    /// passes the recorded reason, is still a user request.
    pub fn from_resolver(&self) -> bool {
        self.reason == AddonReason::Dependency && !self.required_by_add.is_empty()
    }

    /// Leaves the pinned `existing` where it is: no version moves it, and nothing asks
    /// for a reinstall.
    pub fn pinned_noop(&self, existing: &AddonRecord) -> bool {
        existing.pinned
            && self.pin == PinIntent::Keep
            && self.version.is_none()
            && !self.reinstall
            && self.any_flavor == AnyFlavorIntent::Keep
    }

    /// Sets or clears `--any-flavor` on the pinned `existing` and names no release.
    fn setting_on_pinned(&self, existing: &AddonRecord) -> bool {
        existing.pinned
            && self.pin == PinIntent::Keep
            && self.version.is_none()
            && !self.reinstall
            && self.any_flavor != AnyFlavorIntent::Keep
    }

    /// Sets or clears `--any-flavor` on the pinned `existing` without touching a file:
    /// its release stays, and only the record changes. Not when the setting admits a
    /// folder that release left out ([`Self::judges_installed`]).
    pub fn pinned_setting_only(&self, existing: &AddonRecord) -> bool {
        self.setting_on_pinned(existing) && !self.judges_installed(existing)
    }

    /// Never selects another release for an installed addon: a pin intent without a
    /// version, or the resolver (an installed dependency already satisfies it).
    pub fn keeps_release(&self) -> bool {
        (self.pin != PinIntent::Keep && self.version.is_none()) || self.from_resolver()
    }

    /// `--any-flavor` asked for on `existing`, by a request that names no release, where
    /// the installed release left out a folder the setting admits
    /// ([`left_out_admissible`]): that release is judged again under the setting, so the
    /// folder comes in with the transaction that records it (omad-u3fw9, omad-ln5j6).
    /// Never a reinstall, which judges again anyway, nor the resolver's install, which
    /// is judged without the setting.
    pub fn judges_installed(&self, existing: &AddonRecord) -> bool {
        self.version.is_none()
            && !self.reinstall
            && !self.from_resolver()
            && self.any_flavor == AnyFlavorIntent::Set
            && left_out_admissible(existing)
    }

    /// Settled from the record of `existing` alone, with no candidate looked at and no
    /// source asked: a request that keeps its release ([`Self::keeps_release`]) or only
    /// sets `--any-flavor` on a pinned addon, unless that setting has the installed
    /// release judged again.
    pub fn settles_unseen(&self, existing: &AddonRecord) -> bool {
        (self.keeps_release() || self.setting_on_pinned(existing))
            && !self.judges_installed(existing)
    }

    /// Asks for the release `existing` is recorded at, exactly, its cached archive
    /// first: a reinstall without a version, and a request that has the installed
    /// release judged again while its pin holds it there (a pinned addon, or a pin
    /// intent of its own). An unpinned addon judged again takes the release the command
    /// chooses. The intent names no version either way, so the pin stays as recorded and
    /// no skip mark is lifted.
    pub fn wants_recorded(&self, existing: &AddonRecord) -> bool {
        self.version.is_none()
            && (self.reinstall
                || (self.judges_installed(existing)
                    && (existing.pinned || self.pin != PinIntent::Keep)))
    }

    /// The skip mark of the installed `existing` that keeps this request from landing on
    /// the release `key` (labelled `version`), if any (design 7.5.2): a request that names
    /// no version never installs a skipped release, whichever release the planner finally
    /// chose, the look-back's included. A named version lifts its marks instead
    /// ([`skips_lifted`]); a reinstall asks for the recorded release, as does a request
    /// that has it judged again where a pin holds it ([`Self::wants_recorded`]); the
    /// resolver keeps the record's release; and a local or URL install has no releases
    /// to pass over.
    pub fn skip_holding<'r>(
        &self,
        existing: &'r AddonRecord,
        key: Option<&ReleaseKey>,
        version: &str,
    ) -> Option<&'r SkippedRelease> {
        if self.version.is_some()
            || self.wants_recorded(existing)
            || self.from_resolver()
            || matches!(existing.r#ref, Ref::File { .. } | Ref::Url { .. })
        {
            return None;
        }
        crate::resolve::updates::skip_covering(existing, key, version)
    }
}

/// The record an install leaves (M2-D29, M2-D33): the release from `chosen` (ref,
/// version, `release_id`, blob, folders), the rest carried over from `existing` as the
/// intent says.
///
/// | Field | New addon | Installed, user request | Installed, resolver |
/// |---|---|---|---|
/// | `pinned` | `Pin` | `Pin` true, `Unpin` false, `Keep` as recorded | as recorded |
/// | `any_flavor` | `Set` | `Set` true, `Clear` false, `Keep` as recorded | as recorded |
/// | `channel` | as passed | as passed | as recorded |
/// | `reason` | as passed | as passed | as recorded |
/// | `required_by` | additions | recorded ∪ additions − removals | recorded ∪ additions − removals |
/// | `name` | `chosen`'s | as recorded | as recorded |
/// | `skipped_releases` | none | as recorded, less [`skips_lifted`] | as recorded |
///
/// `required_by` comes out sorted and de-duplicated, and `state` is `ok`.
pub fn carry_over(
    existing: Option<&AddonRecord>,
    intent: &InstallIntent,
    chosen: &AddonRecord,
) -> AddonRecord {
    let mut record = chosen.clone();
    record.state = AddonState::Ok;
    let recorded = existing.map(|e| e.required_by.clone()).unwrap_or_default();
    let removed: BTreeSet<String> = intent
        .required_by_remove
        .iter()
        .map(|n| TargetRecord::addon_key(n))
        .collect();
    record.required_by = sorted_names(recorded.into_iter().chain(intent.required_by_add.clone()))
        .into_iter()
        .filter(|n| !removed.contains(&TargetRecord::addon_key(n)))
        .collect();
    record.any_flavor = intent.any_flavor.applies(existing);
    match existing {
        None => {
            record.pinned = matches!(intent.pin, PinIntent::Pin);
            record.channel = intent.channel;
            record.reason = intent.reason;
        }
        Some(existing) => {
            record.name.clone_from(&existing.name);
            if intent.from_resolver() {
                record.pinned = existing.pinned;
                record.channel = existing.channel;
                record.reason = existing.reason;
                record.any_flavor = existing.any_flavor;
            } else {
                record.pinned = match intent.pin {
                    PinIntent::Keep => existing.pinned,
                    PinIntent::Pin => true,
                    PinIntent::Unpin => false,
                };
                record.channel = intent.channel;
                record.reason = intent.reason;
            }
        }
    }
    // Skip marks are decisions about this addon on this client: every install keeps
    // them from the record (never from `chosen`), except the ones a named version lifts.
    let lifted = skips_lifted(existing, intent, &record);
    record.skipped_releases = existing
        .map(|e| {
            e.skipped_releases
                .iter()
                .filter(|mark| !lifted.contains(mark))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    record
}

/// The record an install leaves when it replaces `other`, an addon of its name from
/// another ref that the same transaction prunes ([`InstallIntent::replaces`]): the
/// fields the request gives an addon new here (`other`'s pin, channel and skip marks
/// were decisions about its own source), with `other`'s name and the addons that
/// require it.
fn replacement(other: &AddonRecord, intent: &InstallIntent, chosen: &AddonRecord) -> AddonRecord {
    let updated = carry_over(Some(other), intent, chosen);
    AddonRecord {
        name: updated.name,
        required_by: updated.required_by,
        ..carry_over(None, intent, chosen)
    }
}

/// The skip marks of `existing` that an install lifts: those covering the release it
/// lands on (`installed`, the record [`carry_over`] builds), when the request named a
/// version (`install --version`, `pin --version`, a version an `addons.toml` entry
/// names). That release was asked for, so it is not skipped; each one is reported as
/// `skip_lifted`. An install without a version never lands on a covered release, so it
/// lifts none, and neither does the resolver's install of a dependency, which keeps the
/// record's other decisions too.
pub fn skips_lifted(
    existing: Option<&AddonRecord>,
    intent: &InstallIntent,
    installed: &AddonRecord,
) -> Vec<SkippedRelease> {
    let Some(existing) = existing else {
        return Vec::new();
    };
    if intent.version.is_none() || intent.from_resolver() {
        return Vec::new();
    }
    let key = ReleaseKey::of_record(installed);
    existing
        .skipped_releases
        .iter()
        .filter(|mark| crate::resolve::updates::skip_covers(mark, key.as_ref(), &installed.version))
        .cloned()
        .collect()
}

/// The fields among `pinned`, `channel` and `reason` that `carried` changes in
/// `existing`, sorted: what a request that chose the installed release would still
/// record. `required_by` is never carried by a request.
pub fn record_differences(existing: &AddonRecord, carried: &AddonRecord) -> Vec<EditField> {
    changed_fields(Some(existing), Some(carried))
        .into_iter()
        .filter(|f| {
            matches!(
                f,
                EditField::Pinned | EditField::Channel | EditField::Reason | EditField::AnyFlavor
            )
        })
        .collect()
}

/// The edits that record [`record_differences`]: one per differing field, in field
/// order.
pub fn record_edits(existing: &AddonRecord, carried: &AddonRecord) -> Vec<RecordEdit> {
    record_differences(existing, carried)
        .into_iter()
        .filter_map(|field| match field {
            EditField::Pinned => Some(RecordEdit::SetPinned(carried.pinned)),
            EditField::Channel => Some(RecordEdit::SetChannel(carried.channel)),
            EditField::Reason => Some(RecordEdit::SetReason(carried.reason)),
            EditField::AnyFlavor => Some(RecordEdit::SetAnyFlavor(carried.any_flavor)),
            EditField::Ref | EditField::RequiredBy | EditField::SkippedReleases => None,
        })
        .collect()
}

/// `release_skipped`: the release a request without a version would install, `version`
/// as the release id `release_id` at `revision`, is skipped on `target`, so it was passed
/// over (design 7.5.2). Its fix offers that one release again and no other mark
/// (RG-D14): `unskip --release`, with `--revision` where the source numbers them.
pub fn release_skipped(
    addon: &str,
    version: &str,
    release_id: &str,
    revision: Option<u32>,
    target: &str,
) -> Warning {
    let mut argv = vec![
        "omaddons".to_owned(),
        "unskip".to_owned(),
        addon.to_owned(),
        "--release".to_owned(),
        release_id.to_owned(),
    ];
    if let Some(revision) = revision {
        argv.extend(["--revision".to_owned(), revision.to_string()]);
    }
    argv.extend(["-t".to_owned(), target.to_owned()]);
    Warning::new(
        WarningCode::ReleaseSkipped,
        format!(
            "{addon} {version} is skipped on {target}, so it was passed over; updates resume at the next release"
        ),
    )
    .with_fix(Suggestion::command(argv))
    .about([target])
}

/// `skip_lifted`: one skip mark of `addon` on `target` that an install dropped, because
/// the release it covers was named and installed (`installed`, its version). The fix
/// undoes that install, which puts the record back with its mark; before the commit
/// (`tx` `None`) it says so in words.
pub fn skip_lifted(
    addon: &str,
    mark: &SkippedRelease,
    installed: &str,
    target: &str,
    tx: Option<TxId>,
) -> Warning {
    let what = match &mark.release {
        Some(_) => mark.version.clone(),
        None => format!("every release labelled {}", mark.version),
    };
    let fix = match tx {
        Some(tx) => Suggestion::command(["omaddons".to_owned(), "undo".to_owned(), tx.to_string()]),
        None => Suggestion::text("undoing this install, once it commits, puts the mark back"),
    };
    Warning::new(
        WarningCode::SkipLifted,
        format!(
            "{addon} on {target}: the skip mark on {what} is gone, since {installed} was installed by name"
        ),
    )
    .with_fix(fix)
    .about([target])
}

/// One [`skip_lifted`] per mark the folder `works` drop from `record`, `target`'s record
/// before them ([`skips_lifted`] against each work's intent): a dry run shows them, and
/// a commit raises them again with its transaction.
pub fn skip_lifted_warnings(
    record: &TargetRecord,
    works: &[AddonWork],
    target: &str,
    tx: Option<TxId>,
) -> Vec<Warning> {
    let mut warnings = Vec::new();
    for work in works {
        let WorkMode::Folders(f) = &work.mode else {
            continue;
        };
        let (Some(after), Some(intent)) = (&f.record, &f.intent) else {
            continue;
        };
        let before = record.addons.values().find(|a| a.r#ref == after.r#ref);
        for mark in skips_lifted(before, intent, after) {
            warnings.push(skip_lifted(&after.name, &mark, &after.version, target, tx));
        }
    }
    warnings
}

/// `addon_pinned`: a pinned addon was left where it is. Its fix unpins it there.
pub fn addon_pinned(existing: &AddonRecord, target: &str) -> Warning {
    Warning::new(
        WarningCode::AddonPinned,
        format!(
            "{} is pinned at {} on {target}; nothing was installed. Pass --version to move it",
            existing.name, existing.version
        ),
    )
    .with_fix(Suggestion::command([
        "omaddons",
        "unpin",
        existing.name.as_str(),
        "-t",
        target,
    ]))
}

/// What planning reads.
pub struct PlanCtx<'a> {
    pub paths: &'a Paths,
    pub scopes: &'a ScopeTable,
    pub http: &'a dyn Http,
    pub registry: &'a SourceRegistry,
    /// Release metadata: every fetch goes through it, once per wish per command.
    pub cache: &'a ReleaseCache<'a>,
    /// Where fetch, download and verify progress goes.
    pub progress: &'a ProgressSink,
    pub blobs: &'a BlobCache,
    pub table: &'a RulesTable,
    /// The transaction whose in-flight lock the caller holds (temp downloads).
    pub tx: TxId,
    /// Client dirs whose game client runs now: every one when the process table could
    /// not be read.
    pub running: &'a BTreeSet<PathBuf>,
    /// Why the process table could not be read, when it could not.
    pub running_unknown: Option<&'a str>,
    /// Every target the command discovered: the clients sharing a target's AddOns
    /// directory are found among them.
    pub known_targets: &'a [Target],
    pub policy: RunningPolicy,
    pub limits: ArchiveLimits,
    /// How long snapshots are kept, which warnings promising an undo state.
    pub retention: RetentionLimits,
    pub actor: Actor,
    pub argv: &'a [String],
    /// Where dependencies resolve (with the Tukui and WoWInterface indexes once they
    /// exist).
    pub catalog: &'a Catalog,
    /// The channel dependencies install from (config `default_channel`, else stable;
    /// never the requester's, M2-D33).
    pub default_channel: Channel,
    /// What the command downloaded so far, shared by its plans (M2-D28).
    pub downloads: &'a DownloadMemo,
    /// Where dependencies resolve after the catalog; `None`: the catalog only.
    pub indexes: Option<&'a super::indexes::DepIndexes>,
}

/// What a command downloaded, by `(release_id, asset file name)`: the blob, or the
/// error, so its later plans and targets never download one archive twice (M2-D28).
/// It lives in memory for one command (`install`'s probe and real run share it), so a
/// new command tries a failed download again. Local and git assets never enter it.
#[derive(Debug, Default)]
pub struct DownloadMemo {
    entries: std::sync::Mutex<BTreeMap<(String, String), Result<Downloaded>>>,
}

impl DownloadMemo {
    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<(String, String), Result<Downloaded>>> {
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn get(&self, key: &(String, String)) -> Option<Result<Downloaded>> {
        self.lock().get(key).cloned()
    }

    fn put(&self, key: (String, String), result: Result<Downloaded>) {
        self.lock().insert(key, result);
    }

    /// How many assets the command downloaded or failed to.
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A downloaded asset: its blob, and a deferred asset's canonical URL (`None` when it
/// came from the cache without resolving).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Downloaded {
    pub blob: BlobRef,
    pub canonical_url: Option<String>,
    /// Why the download was not checked against the hash its source normally
    /// publishes (`download_unverified`); `None` when it was, or there is none.
    pub unverified: Option<String>,
}

/// The plan: what `--dry-run` returns and the commit executes.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Plan {
    pub schema_version: &'static str,
    /// Stored plans arrive in M4.
    pub plan_id: Option<String>,
    #[schemars(schema_with = "crate::contract::schema::timestamp")]
    pub created_at: Timestamp,
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub expires_at: Option<Timestamp>,
    pub argv: Vec<String>,
    pub actor: Actor,
    pub dry_run: bool,
    /// Target key (or provisional id) → generation at planning time.
    pub generations: BTreeMap<String, u64>,
    pub targets: Vec<TargetPlan>,
    pub failures: Vec<PlanFailure>,
    /// What downloading candidates taught, one fact per release and asset, for the
    /// release memo (dry runs included: their downloads are real).
    #[serde(skip)]
    pub facts: Vec<CandidateFact>,
    /// One approval witness per target, in `targets` order, when the request asked for
    /// them; empty otherwise. Only its digest leaves the engine.
    #[serde(skip)]
    pub witnesses: Vec<ApprovalWitness>,
}

impl Plan {
    /// Whether any target has something to do.
    pub fn has_ops(&self) -> bool {
        self.targets
            .iter()
            .any(|t| !t.ops.is_empty() || !t.work.is_empty())
    }

    /// The plan of a run that changes nothing on `targets`, each with the record
    /// generation it was judged at: one empty `TargetPlan` per target (no ops, changes,
    /// releases, warnings or work; `creates_addons_dir: false`), no failures and no
    /// witnesses. A no-op path's token is computed over it.
    pub fn idle(targets: &[(&Target, u64)], argv: &[String], actor: Actor) -> Self {
        let mut generations = BTreeMap::new();
        let targets = targets
            .iter()
            .map(|(target, generation)| {
                let key = target
                    .key
                    .map_or_else(|| target.id.clone(), |k| k.to_string());
                generations.insert(key, *generation);
                TargetPlan {
                    target: target.id.clone(),
                    key: target.key,
                    kind: None,
                    changes: Vec::new(),
                    ops: Vec::new(),
                    releases: Vec::new(),
                    reload_required: ReloadRequired::None,
                    warnings: Vec::new(),
                    creates_addons_dir: false,
                    generation: *generation,
                    work: Vec::new(),
                    unchanged_warnings: Vec::new(),
                    notes: Vec::new(),
                    default_kind: TxKind::Install,
                    dependencies: BTreeMap::new(),
                    held: Vec::new(),
                    waiting: Vec::new(),
                }
            })
            .collect();
        Self {
            schema_version: SCHEMA_VERSION,
            plan_id: None,
            created_at: Timestamp::now(),
            expires_at: None,
            argv: argv.to_vec(),
            actor,
            dry_run: true,
            generations,
            targets,
            failures: Vec::new(),
            facts: Vec::new(),
            witnesses: Vec::new(),
        }
    }
}

/// One target's part of the plan.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TargetPlan {
    pub target: String,
    pub key: Option<TargetKey>,
    /// `None` when nothing changes.
    pub kind: Option<TxKind>,
    pub changes: Vec<Change>,
    pub ops: Vec<PlannedOp>,
    pub releases: Vec<PlannedRelease>,
    pub reload_required: ReloadRequired,
    pub warnings: Vec<Warning>,
    /// The client has no `Interface/AddOns` yet (it creates one on its first launch),
    /// so the transaction creates it.
    pub creates_addons_dir: bool,
    /// The record generation planned against.
    #[serde(skip)]
    pub generation: u64,
    /// What the commit stages, swaps and records.
    #[serde(skip)]
    pub work: Vec<AddonWork>,
    /// The warnings of addons planning left unchanged (`addon_pinned`), also in
    /// `warnings`: the commit re-plans only `work`, so it carries these over.
    #[serde(skip)]
    pub unchanged_warnings: Vec<Warning>,
    /// `-v` notes on addons left unchanged, such as record fields a request would
    /// change although its release is current.
    #[serde(skip)]
    pub notes: Vec<String>,
    /// The command's kind when only records change (see [`target_kind`]).
    #[serde(skip)]
    pub default_kind: TxKind,
    /// What each requester's dependencies came to, by requester name.
    #[serde(skip)]
    pub dependencies: BTreeMap<String, DepReport>,
    /// What the unattended policy left out of this run (design 7.6), for the command
    /// to report; empty under `Attended`.
    #[serde(skip)]
    pub held: Vec<Held>,
    /// The newest releases the unattended policy passed over for one that has settled
    /// (RG-82), each too new, for the command to name beside the one it took; empty under
    /// `Attended`. An addon here may still not be taken (its build was refused, or a
    /// second plan held it).
    #[serde(skip)]
    pub waiting: Vec<Held>,
}

/// One addon the unattended policy left where it is for this run (design 7.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub addon: String,
    pub r#ref: Ref,
    /// The release the planner settled for it, which it did not take.
    pub release_id: String,
    pub version: String,
    pub revision: Option<u32>,
    pub reason: HeldReason,
    /// When it may be taken: its own release's (`too_new`) or the held dependency's
    /// (`dependency_held`); `None` when the whole client's update is held for this run.
    pub eligible_at: Option<Timestamp>,
}

/// Why an addon was held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeldReason {
    /// Its release has not stood `min_age` since this machine first saw it.
    TooNew,
    /// It requires, directly or through other new dependencies, the release of
    /// `dependency`, which is held.
    DependencyHeld { dependency: String },
    /// A second plan without the held addons still settled a held release, so the
    /// client's whole update waits for this run.
    ClientHeld,
}

/// What one addon's required dependencies came to on a target.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DepReport {
    /// Installed with it: (the folder it required, the dependency's addon).
    pub installs: Vec<(FolderName, String)>,
    /// Present but unmanaged: nothing installed, a hint to look.
    pub unmanaged: Vec<FolderName>,
    /// Not installed, and why (with up to three candidates).
    pub unresolved: Vec<Unresolved>,
    /// Resolved, but the dependency failed to plan: (folder, its ref).
    pub failed: Vec<(FolderName, Ref)>,
    /// What its other folders (bridges, plugins) require and nothing provides once the
    /// transaction is done: reported, never installed (M2-D7). Sorted.
    pub bridge_dependencies: Vec<BridgeDependency>,
    /// The target had no addon with this ref before the transaction.
    pub first_install: bool,
}

/// A required folder nothing was installed for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Unresolved {
    pub folder: FolderName,
    pub reason: UnresolvedReason,
    pub candidates: Vec<Ref>,
    /// The addon whose record lists the folder, which its reinstall brings back;
    /// present only when `reason` is `managed_folder_missing`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// The id of the client that records `owner`, where the folder is reinstalled and
    /// never here; present only when that is another client sharing this AddOns
    /// directory.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_target: Option<String>,
}

/// Why a required folder was not installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UnresolvedReason {
    NoSource,
    ManagedFolderMissing,
    SeveralCatalogEntries,
    WowiAmbiguous,
    WowiAbandoned,
    UnknownCondition,
    /// The candidate's build is out of date for this client.
    OutOfDate,
    /// Past `DEPENDENCY_MAX_DEPTH` or `DEPENDENCY_MAX_ADDONS`.
    LimitReached,
    /// `--no-deps`.
    NotRequested,
    /// The resolved project's archive does not ship the folder for this client.
    NotShipped,
}

/// What an install's folders require and how they verified, for the dependency rounds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DepFacts {
    /// The required dependencies of its needed folders (the primary and the folders of
    /// its own archive it requires, transitively), each once, in folder order. Optional
    /// dependencies are never here.
    pub requires: Vec<FolderName>,
    /// What those folders require under a condition of a kind this build does not
    /// read: reported `unknown_condition`, never installed.
    pub unknown_condition: Vec<FolderName>,
    /// Installed folders that verified out of date on this client.
    pub out_of_date: BTreeSet<FolderName>,
    /// What the other installed folders require outside the archive, before anything is
    /// judged satisfied.
    pub bridges: Vec<BridgeDependency>,
    /// The needed folders' `OptionalDeps`, each once, in folder order: shown under `-v`,
    /// never installed or warned about.
    pub optional: Vec<FolderName>,
}

/// One addon changing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Change {
    pub addon: String,
    #[serde(rename = "ref")]
    pub r#ref: Ref,
    pub kind: ChangeKind,
    /// The record fields an `edit` changes, sorted; omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<EditField>,
    pub from_version: Option<String>,
    pub to_version: Option<String>,
    pub folders: FolderSummary,
    /// What the change does to policy on the record. A preview's token binds it
    /// (`precondition::change_value`); it is never on the wire.
    #[serde(skip)]
    pub policy: PolicyDelta,
}

/// What a change does to policy on the record, in canonical form (design 7.5.6). A
/// records-only skip names no release and changes no version, so without this two
/// previews that would mark different releases would have one token.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PolicyDelta {
    /// The marks it adds, as the record will hold them, sorted by what each selects. Their
    /// `at` and `tx` are the commit's, so they are never part of a token.
    pub skips_added: Vec<SkippedRelease>,
    /// The marks it removes, sorted by what each selects.
    pub skips_removed: Vec<SkippedRelease>,
    /// The release that must be installed for the change to mean what was shown: its
    /// key, and its archive hash when one is known. Set when the change adds a mark,
    /// which is decided against the installed release.
    pub expect_installed: Option<InstalledRelease>,
}

impl PolicyDelta {
    /// The delta between an addon's record `before` and `after` a records-only edit: the
    /// marks only one side selects ([`SkippedRelease::selects`]), a set difference, so a
    /// mark removed and another added in one edit are both there. Nothing when the record
    /// appears or goes (an adoption, a forget): that change's kind says it.
    pub fn between(before: Option<&AddonRecord>, after: Option<&AddonRecord>) -> Self {
        let (Some(before), Some(after)) = (before, after) else {
            return Self::default();
        };
        let only = |of: &AddonRecord, other: &AddonRecord| {
            let theirs: BTreeSet<SkipIdentity> = other
                .skipped_releases
                .iter()
                .map(SkippedRelease::selects)
                .collect();
            let mut marks: Vec<SkippedRelease> = of
                .skipped_releases
                .iter()
                .filter(|m| !theirs.contains(&m.selects()))
                .cloned()
                .collect();
            marks.sort_by_key(SkippedRelease::selects);
            marks
        };
        let skips_added = only(after, before);
        let skips_removed = only(before, after);
        let expect_installed = (!skips_added.is_empty()).then(|| InstalledRelease::of(before));
        Self {
            skips_added,
            skips_removed,
            expect_installed,
        }
    }

    /// Whether it changes no policy.
    pub fn is_empty(&self) -> bool {
        self.skips_added.is_empty()
            && self.skips_removed.is_empty()
            && self.expect_installed.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Install,
    Update,
    Remove,
    /// Unmanaged folders brought under management, unchanged.
    Adopt,
    /// The record alone changed (`fields` names what).
    Edit,
}

/// Folders by what happens to them (live spellings for replaced and removed ones).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FolderSummary {
    pub added: Vec<FolderName>,
    pub replaced: Vec<FolderName>,
    pub removed: Vec<FolderName>,
    /// Folders of the archive this client does not load: never written or recorded.
    pub skipped: Vec<SkippedFolder>,
    /// Folders whose record changed without a swap (a pin, an adoption, a forgotten
    /// addon whose folders were gone).
    pub recorded: Vec<FolderName>,
}

/// One folder operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PlannedOp {
    pub op: OpKind,
    pub folder: FolderName,
    pub addon: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OpKind {
    Add,
    Replace,
    Remove,
}

/// A release the plan installs from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PlannedRelease {
    pub release_id: String,
    pub url: Option<String>,
    /// `{"sha256": …}` or `{"md5": …}`; `null` when the source declares none.
    pub expected_hash: Option<ExpectedHash>,
    pub blob_sha256: Option<String>,
    /// A deferred asset's source and key: its URL is resolved only for a fresh
    /// download, so a token keys the release by these instead (`precondition::of_plan`).
    #[serde(skip)]
    pub deferred: Option<DeferredAsset>,
    /// The downloaded asset's file name, for the approval summary (M4-D28); no part of a
    /// token.
    #[serde(skip)]
    pub asset: Option<String>,
}

/// A release whose download URL a source resolves right before each attempt (Tukui).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeferredAsset {
    pub source: crate::sources::SourceId,
    pub key: String,
}

impl DeferredAsset {
    /// The deferred asset `location` names, if it is one.
    fn of(location: &AssetLocation) -> Option<Self> {
        match location {
            AssetLocation::Deferred { source, key } => Some(Self {
                source: *source,
                key: key.clone(),
            }),
            _ => None,
        }
    }
}

/// A change that could not be planned.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct PlanFailure {
    #[serde(rename = "ref")]
    pub r#ref: Option<Ref>,
    pub addon: Option<String>,
    pub target: String,
    pub error: ErrorBody,
    /// The error itself, for exit codes.
    #[serde(skip)]
    pub cause: Option<Error>,
}

/// Everything the commit needs for one addon. A transaction has one work per addon: a
/// second change to the same addon is folded into the first ([`Planned::merge_into`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddonWork {
    pub addon: String,
    pub mode: WorkMode,
}

/// What a work changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkMode {
    /// Folders staged and swapped: an install, update or remove.
    Folders(Box<FolderWork>),
    /// The record alone: nothing is staged or swapped, the running policy does not
    /// apply, and the client may run.
    Records(Box<RecordsWork>),
}

/// An install, update or remove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderWork {
    /// The record after the change; `None` when the addon is removed.
    pub record: Option<AddonRecord>,
    /// The zip staging reads; `None` for directory inputs (their files name sources).
    pub blob: Option<PathBuf>,
    /// The folders that install: the archive's folders this client loads.
    pub inspected: Option<Inspected>,
    /// The archive's folders this client does not load.
    pub skipped: Vec<SkippedFolder>,
    pub swap: Vec<SwapOp>,
    pub transfers: Vec<Transfer>,
    /// Addon keys that become degraded.
    pub degraded: Vec<String>,
    /// The install's intent, which the commit applies again to the current record;
    /// `None` for removes.
    pub intent: Option<InstallIntent>,
    /// Records-only edits folded into this work, applied after [`carry_over`] at plan
    /// time and again under the lock.
    pub edits: Vec<RecordEdit>,
    /// Folders this addon stopped shipping that another work of the transaction took
    /// over (a handover): their removal is that work's replacement.
    pub handed_over: Vec<FolderName>,
    /// What the installed folders require (empty for removes).
    pub deps: DepFacts,
    /// Files of the folders it replaces that changed on disk since they were indexed,
    /// found at plan time (M2-D17): the commit warns `local_changes_replaced`.
    pub local_changes: Option<LocalChanges>,
    /// Folders it replaces that an unfinished transaction's journal named at plan time,
    /// so their files were that transaction's and were not judged: the commit judges
    /// them once recovery, under the lock, has settled them (omad-9ypdx).
    pub after_recovery: Vec<FolderName>,
    /// What checking its archive warned at plan time: the verdicts of the folders that
    /// install (`out_of_date`, `toc_comma_on_legacy`) and `download_unverified`. The
    /// commit inspects and downloads nothing, so it warns again from the work.
    pub archive_warnings: Vec<Warning>,
    /// The local input it installs from (a `--file` zip or directory, a git checkout),
    /// for the approval witness; `None` for downloads, cached blobs and removes.
    pub input: Option<InputWitness>,
}

/// Changed files of the folders a work replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalChanges {
    /// `Folder/relative/path`, sorted, at most `LOCAL_CHANGES_SHOWN`.
    pub paths: Vec<String>,
    /// Every changed file: modified, deleted or added.
    pub count: u64,
    /// The replaced folders that changed, by key.
    pub folders: Vec<FolderName>,
}

/// Changed paths a `local_changes_replaced` warning names.
const LOCAL_CHANGES_SHOWN: usize = 10;

/// The live folders `swap` replaces that are among `held`, by key, in swap order.
fn replaced_among(swap: &[SwapOp], held: &BTreeSet<FolderName>) -> Vec<FolderName> {
    swap.iter()
        .filter_map(|op| match op {
            SwapOp::Replace { live, .. } if held.contains(live.as_folder()) => {
                Some(live.as_folder().clone())
            }
            _ => None,
        })
        .collect()
}

/// Folders a `snapshot_only_copy` warning names.
const ONLY_COPY_SHOWN: usize = 10;

/// `local_changes_replaced` for `addon`: its replaced folders held files changed by
/// hand. Committed as `tx`, the fix is `omaddons undo <tx>`; planned only (a dry run),
/// where the files are kept. The message states how long `retention` keeps them.
pub fn local_changes_warning(
    addon: &str,
    changes: &LocalChanges,
    tx: Option<TxId>,
    retention: &RetentionLimits,
) -> Warning {
    let n = changes.count;
    let files = if n == 1 { "file" } else { "files" };
    let more = if (changes.paths.len() as u64) < n {
        ", …"
    } else {
        ""
    };
    let message = format!(
        "{addon}: replaced {n} locally changed {files} ({}{more}); undo brings them back until retention prunes the snapshot ({})",
        changes.paths.join(", "),
        retention_bound(retention)
    );
    let fix = match tx {
        Some(tx) => Suggestion::command(["omaddons".to_owned(), "undo".to_owned(), tx.to_string()]),
        None => Suggestion::text(
            "the replaced files are kept in the transaction snapshot; `omaddons undo` restores them",
        ),
    };
    Warning::new(WarningCode::LocalChangesReplaced, message).with_fix(fix)
}

/// Whether a folder a transaction moves into its snapshot (replaced or removed) exists
/// nowhere else, judged by `owner`, the addon that recorded it before: none (an
/// unmanaged folder replaced under `--force`), or one with no cached archive that no
/// source gives again (adopted as it was, or from a local archive or directory).
pub fn only_copy(owner: Option<&AddonRecord>) -> bool {
    owner.is_none_or(|o| o.blob_sha256.is_none() && (o.release_id.is_none() || is_static(o)))
}

/// The live folder `op` moves into the snapshot when that is its only copy
/// ([`only_copy`], the owner taken from `record`, the target's record before).
pub fn moves_only_copy<'s>(record: &TargetRecord, op: &'s SwapOp) -> Option<&'s MutableFolderName> {
    let live = match op {
        SwapOp::Replace { live, .. } | SwapOp::Remove { live, .. } => live,
        SwapOp::Add { .. } => return None,
    };
    let owner = record
        .addons
        .values()
        .find(|a| a.folders.iter().any(|f| f.key() == live.key()));
    only_copy(owner).then_some(live)
}

/// The folders `works` move into the snapshot that exist nowhere else, by key, once
/// each, judged against `record` (the target's record before). A folder whose files
/// changed by hand is `local_changes_replaced`'s; one replaced by the same bytes (its
/// indexed digest equals the incoming folder's) loses nothing.
pub fn only_copies(record: &TargetRecord, works: &[AddonWork]) -> Vec<FolderName> {
    let mut found: Vec<FolderName> = Vec::new();
    for work in works {
        let WorkMode::Folders(f) = &work.mode else {
            continue;
        };
        let changed = f
            .local_changes
            .as_ref()
            .map_or(&[][..], |local| &local.folders[..]);
        for op in &f.swap {
            let Some(live) = moves_only_copy(record, op) else {
                continue;
            };
            // ubs:ignore — comparing folder name keys, not secrets
            let listed = |among: &[FolderName]| among.iter().any(|x| x.key() == live.key());
            if listed(changed) || listed(&found) || same_bytes(op, f.inspected.as_ref()) {
                continue;
            }
            found.push(live.as_folder().clone());
        }
    }
    found.sort_by(|a, b| a.key().cmp(b.key()));
    found
}

/// Whether `op` replaces its live folder with the same bytes: the live folder's indexed
/// digest equals the incoming folder's in `inspected`.
fn same_bytes(op: &SwapOp, inspected: Option<&Inspected>) -> bool {
    let SwapOp::Replace {
        name: staged,
        old_tree: Some(live_tree),
        ..
    } = op
    else {
        return false;
    };
    let Some(folder) =
        inspected.and_then(|i| i.folders.iter().find(|x| x.name.key() == staged.key()))
    else {
        return false;
    };
    let staged_tree = TreeDigest::from_hex_entries(
        folder
            .files
            .iter()
            .map(|e| (e.rel_path.as_str(), e.size, &e.sha256)),
    );
    // ubs:ignore — tree digests of addon files, public content, not secrets
    staged_tree == *live_tree
}

/// `snapshot_only_copy` naming `folders` (the first `ONLY_COPY_SHOWN`, then a count)
/// on `target`: committed as `tx`, its snapshot holds their only copy and the fix is
/// `omaddons undo <tx>`; planned only (a dry run), a reminder. `None` for no folders.
pub fn only_copy_warning(
    target: &str,
    folders: &[FolderName],
    tx: Option<TxId>,
    retention: &RetentionLimits,
) -> Option<Warning> {
    if folders.is_empty() {
        return None;
    }
    let shown: Vec<&str> = folders
        .iter()
        .take(ONLY_COPY_SHOWN)
        .map(FolderName::as_str)
        .collect();
    let list = match folders.len() - shown.len() {
        0 => shown.join(", "),
        more => format!("{} and {more} more", shown.join(", ")),
    };
    let bound = retention_bound(retention);
    let (message, fix) = match tx {
        Some(tx) => (
            format!(
                "On {target}, {tx}'s snapshot holds the only copy of {list}: `omaddons undo {tx}` brings them back until retention prunes it ({bound})"
            ),
            Suggestion::command(["omaddons".to_owned(), "undo".to_owned(), tx.to_string()]),
        ),
        None => (
            format!(
                "On {target}, the transaction's snapshot will hold the only copy of {list}: undo brings them back until retention prunes it ({bound})"
            ),
            Suggestion::text(
                "nothing is moved under --dry-run; after the run, its snapshot holds the only copy until retention prunes it",
            ),
        ),
    };
    Some(Warning::new(WarningCode::SnapshotOnlyCopy, message).with_fix(fix))
}

/// How long `retention` keeps a transaction's snapshot, in words.
fn retention_bound(retention: &RetentionLimits) -> String {
    format!(
        "kept at least {}; then pruned once {} newer transactions on this client exist, after {}, or past the {} snapshot cap",
        span(retention.tx.min_age),
        retention.tx.keep_last,
        span(retention.tx.window),
        size(retention.snapshot_max_bytes)
    )
}

/// `d` in the largest whole unit up to days (hours below two days: "24 hours").
fn span(d: std::time::Duration) -> String {
    let s = d.as_secs();
    let (n, unit) = if s >= 2 * 86_400 && s.is_multiple_of(86_400) {
        (s / 86_400, "day")
    } else if s >= 3_600 && s.is_multiple_of(3_600) {
        (s / 3_600, "hour")
    } else if s >= 60 && s.is_multiple_of(60) {
        (s / 60, "minute")
    } else {
        (s, "second")
    };
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

/// `bytes` in the largest binary unit that divides it.
fn size(bytes: u64) -> String {
    for (unit, n) in [("GiB", 1u64 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10)] {
        if bytes >= n && bytes.is_multiple_of(n) {
            return format!("{} {unit}", bytes / n);
        }
    }
    format!("{bytes} bytes")
}

/// The warnings dependency bookkeeping raises for `works` on `target`, whose record
/// before the transaction is `record`:
/// - `still_required` for each removed addon that addons staying still require (the
///   remove goes ahead); committed as `tx`, its fix is `omaddons undo <tx>`;
/// - one `orphaned_dependency` naming every dependency the transaction left required by
///   nothing, with one `omaddons remove` for all of them as its fix.
pub fn bookkeeping_warnings(
    record: &TargetRecord,
    works: &[AddonWork],
    target: &str,
    tx: Option<TxId>,
) -> Vec<Warning> {
    let key = |name: &str| TargetRecord::addon_key(name);
    let removed: BTreeSet<String> = works
        .iter()
        .filter(|w| w.record().is_none())
        .map(|w| key(&w.addon))
        .collect();
    let stays = |name: &str| {
        let k = key(name);
        !removed.contains(&k)
            && (record.addons.contains_key(&k)
                || works
                    .iter()
                    .any(|w| w.record().is_some_and(|r| key(&r.name) == k)))
    };
    let mut warnings = Vec::new();
    for w in works.iter().filter(|w| w.record().is_none()) {
        let Some(gone) = record.addons.get(&key(&w.addon)) else {
            continue;
        };
        let dependents: Vec<&str> = gone
            .required_by
            .iter()
            .filter(|n| stays(n))
            .map(String::as_str)
            .collect();
        warnings.extend(still_required(target, &gone.name, &dependents, tx));
    }
    let orphans = sorted_names(works.iter().filter_map(|w| {
        let after = w.record()?;
        let before = record.addons.get(&key(&w.addon))?;
        (!before.is_orphan() && after.is_orphan()).then(|| after.name.clone())
    }));
    warnings.extend(orphaned(target, orphans));
    warnings
}

/// [`bookkeeping_warnings`] for a change of `target`'s record from `before` to `after`
/// (an undo, which restores records rather than planning works). `still_required` takes
/// each removed addon's requesters from `before`, so a requester recorded only by a
/// later in-place edit counts.
pub fn record_change_warnings(
    before: &TargetRecord,
    after: &TargetRecord,
    target: &str,
    tx: Option<TxId>,
) -> Vec<Warning> {
    let stays = |name: &str| after.addons.contains_key(&TargetRecord::addon_key(name));
    let mut warnings = Vec::new();
    for (key, gone) in &before.addons {
        if after.addons.contains_key(key) {
            continue;
        }
        let dependents: Vec<&str> = gone
            .required_by
            .iter()
            .filter(|n| stays(n))
            .map(String::as_str)
            .collect();
        warnings.extend(still_required(target, &gone.name, &dependents, tx));
    }
    let orphans = sorted_names(after.addons.iter().filter_map(|(key, now)| {
        let then = before.addons.get(key)?;
        (!then.is_orphan() && now.is_orphan()).then(|| now.name.clone())
    }));
    warnings.extend(orphaned(target, orphans));
    warnings
}

/// `still_required` for `gone` on `target` while `dependents` stay (none: no warning).
/// Committed as `tx`, its fix is `omaddons undo <tx>`.
fn still_required(
    target: &str,
    gone: &str,
    dependents: &[&str],
    tx: Option<TxId>,
) -> Option<Warning> {
    if dependents.is_empty() {
        return None;
    }
    let message = format!(
        "On {target}, {gone} is required by {}, which will not load without it",
        dependents.join(", ")
    );
    let fix = match tx {
        Some(tx) => Suggestion::command(["omaddons".to_owned(), "undo".to_owned(), tx.to_string()]),
        None => Suggestion::text(
            "nothing is removed under --dry-run; after the remove, `omaddons undo <tx>` restores it",
        ),
    };
    Some(Warning::new(WarningCode::StillRequired, message).with_fix(fix))
}

/// One `orphaned_dependency` naming every one of `orphans` (none: no warning), with one
/// `omaddons remove` for all of them as its fix.
fn orphaned(target: &str, orphans: Vec<String>) -> Option<Warning> {
    let message = match orphans.as_slice() {
        [] => return None,
        [one] => format!(
            "On {target}, {one} was installed as a dependency, and nothing requires it any more"
        ),
        many => format!(
            "On {target}, {} were installed as dependencies, and nothing requires them any more",
            many.join(", ")
        ),
    };
    let argv = ["omaddons", "remove"]
        .into_iter()
        .map(str::to_owned)
        .chain(orphans)
        .chain(["-t".to_owned(), target.to_owned()]);
    Some(
        Warning::new(WarningCode::OrphanedDependency, message)
            .with_fix(Suggestion::command(argv.collect::<Vec<_>>())),
    )
}

/// A change to the record alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordsWork {
    /// The record as planned against; `None` for an adoption.
    pub before: Option<AddonRecord>,
    /// The record after `edits`; `None` when it is forgotten.
    pub after: Option<AddonRecord>,
    /// Applied again under the lock to the record as it is then, so a concurrent change
    /// to another field survives.
    pub edits: Vec<RecordEdit>,
    /// Files index entries the edits add (an adoption's folders).
    pub index_upserts: Vec<(FolderName, FolderIndex)>,
    /// Files index entries the edits drop (a forgotten addon's folders).
    pub index_removals: Vec<FolderName>,
    pub guard: RecordGuard,
}

impl AddonWork {
    /// The record after the change; `None` when the addon goes.
    pub fn record(&self) -> Option<&AddonRecord> {
        match &self.mode {
            WorkMode::Folders(f) => f.record.as_ref(),
            WorkMode::Records(r) => r.after.as_ref(),
        }
    }

    /// The archive's folders to stage, for an install or update.
    pub fn inspected(&self) -> Option<&Inspected> {
        match &self.mode {
            WorkMode::Folders(f) => f.inspected.as_ref(),
            WorkMode::Records(_) => None,
        }
    }

    /// The zip staging reads.
    pub fn blob(&self) -> Option<&std::path::Path> {
        match &self.mode {
            WorkMode::Folders(f) => f.blob.as_deref(),
            WorkMode::Records(_) => None,
        }
    }

    /// The folder renames.
    pub fn swap(&self) -> &[SwapOp] {
        match &self.mode {
            WorkMode::Folders(f) => &f.swap,
            WorkMode::Records(_) => &[],
        }
    }

    /// Files changed by hand in the folders it replaces.
    pub fn local_changes(&self) -> Option<&LocalChanges> {
        match &self.mode {
            WorkMode::Folders(f) => f.local_changes.as_ref(),
            WorkMode::Records(_) => None,
        }
    }

    /// The local input it installs from, for the approval witness.
    pub fn input(&self) -> Option<&InputWitness> {
        match &self.mode {
            WorkMode::Folders(f) => f.input.as_ref(),
            WorkMode::Records(_) => None,
        }
    }

    /// Folders taken from other addons (`--force`).
    pub fn transfers(&self) -> &[Transfer] {
        match &self.mode {
            WorkMode::Folders(f) => &f.transfers,
            WorkMode::Records(_) => &[],
        }
    }

    /// Addon keys that become degraded.
    pub fn degraded(&self) -> &[String] {
        match &self.mode {
            WorkMode::Folders(f) => &f.degraded,
            WorkMode::Records(_) => &[],
        }
    }
}

/// A change after its ref is known, before fetching.
#[derive(Clone)]
enum Want {
    Install {
        /// The installed addon's name, for an update.
        name: Option<String>,
        wanted: Wanted,
        file: Option<PathBuf>,
        intent: Box<InstallIntent>,
        /// A reinstall's recorded release from the blob cache ([`local_blob_candidate`]):
        /// the source is not asked.
        local: Option<Box<Candidate>>,
        /// A locked install's recorded archive hash (`RequestedChange::Install.blob_sha256`).
        cached: Option<String>,
        /// The recorded source revision of the release `wanted.version` names: a lock's
        /// (`RequestedChange::Install.revision`), or the installed one's on an exact
        /// reinstall.
        revision: Option<u32>,
    },
    Remove {
        addon: String,
        /// A prune ([`RequestedChange::Prune`]): it yields to what the transaction's
        /// installs require.
        prune: bool,
    },
    Edit {
        addon: String,
        edit: RecordEdit,
    },
    Failed {
        r#ref: Option<Ref>,
        addon: Option<String>,
        error: Error,
    },
}

/// The record an earlier work of this transaction plans under the name `template` would
/// take, from another ref: two refs that would be one addon. The folder claims alone miss
/// it, since a work's claims are its addon's own (an update with a records change is one
/// addon twice): the second archive would be staged over the first, or its record would
/// replace the first's and leave that one's folders unmanaged.
fn namesake_in_transaction<'w>(
    work: &'w [AddonWork],
    template: &AddonRecord,
) -> Option<&'w AddonRecord> {
    let key = TargetRecord::addon_key(&template.name);
    work.iter()
        // ubs:ignore — comparing addon keys, not secrets
        .filter(|w| TargetRecord::addon_key(&w.addon) == key)
        .filter_map(AddonWork::record)
        .find(|planned| planned.r#ref.identity() != template.r#ref.identity())
}

/// `ownership_conflict` within the transaction for `build`, whose addon `first` (another
/// ref's, planned earlier in it) is already to be installed as.
fn same_name_in_transaction(first: &AddonRecord, build: &PendingBuild) -> Error {
    let (a, b, name) = (&first.r#ref, &build.template.r#ref, &first.name);
    let folders: Vec<serde_json::Value> = build
        .loadable
        .inspected
        .folders
        .iter()
        .map(|f| json!({ "folder": f.name.as_str(), "owner": name }))
        .collect();
    Error::new(
        ErrorCode::OwnershipConflict,
        format!(
            "{a} and {b} would both be installed as {name} in this transaction: an addon is installed from one ref at a time"
        ),
        Suggestion::text(format!("choose one of {a} and {b}: both are {name}")),
    )
    .details(json!({ "within_transaction": true, "folders": folders }))
}

/// The prunes that stay installed, by addon key: `--prune` never removes what an addon
/// that stays requires. Each pruned addon owning a folder that one of the transaction's
/// verified installs or updates (`steps`' builds) requires, also under a condition this
/// build cannot read, and then, to a fixpoint, each pruned addon the record says a kept
/// one requires. The command keeps what installed addons require from their records
/// (`sync`'s keep set); this adds what the addons installed now require, known only once
/// their archives are read.
fn kept_prunes(prunes: &[String], steps: &[Step], record: &TargetRecord) -> BTreeSet<String> {
    let required: Vec<&FolderName> = steps
        .iter()
        .filter_map(|step| match step {
            Step::Build(_, _, build) => Some(&build.deps),
            _ => None,
        })
        .flat_map(|deps| deps.requires.iter().chain(&deps.unknown_condition))
        .collect();
    prunes_requiring(prunes, &required, record)
}

/// [`kept_prunes`] for what the planned works require, the dependencies the rounds
/// installed among them: a dependency's own requirements are known only once the rounds
/// have read its archive, after the prunes were judged (omad-xyip6.14).
fn prunes_works_require(
    prunes: &[String],
    works: &[AddonWork],
    record: &TargetRecord,
) -> BTreeSet<String> {
    let required: Vec<&FolderName> = works
        .iter()
        .filter_map(|w| match &w.mode {
            WorkMode::Folders(f) => Some(&f.deps),
            WorkMode::Records(_) => None,
        })
        .flat_map(|deps| deps.requires.iter().chain(&deps.unknown_condition))
        .collect();
    prunes_requiring(prunes, &required, record)
}

/// The addons of `prunes`, by key, that own one of the `required` folders, and then, to
/// a fixpoint, each the record says one of those requires.
fn prunes_requiring(
    prunes: &[String],
    required: &[&FolderName],
    record: &TargetRecord,
) -> BTreeSet<String> {
    let pruned: Vec<&AddonRecord> = prunes
        .iter()
        .filter_map(|addon| record.addons.get(&TargetRecord::addon_key(addon)))
        .collect();
    let key = |a: &AddonRecord| TargetRecord::addon_key(&a.name);
    let mut kept: BTreeSet<String> = pruned
        .iter()
        .filter(|a| a.folders.iter().any(|f| required.contains(&f)))
        .map(|a| key(a))
        .collect();
    loop {
        let more: Vec<String> = pruned
            .iter()
            .filter(|a| !kept.contains(&key(a)))
            .filter(|a| {
                a.required_by
                    .iter()
                    .any(|by| kept.contains(&TargetRecord::addon_key(by)))
            })
            .map(|a| key(a))
            .collect();
        if more.is_empty() {
            return kept;
        }
        kept.extend(more);
    }
}

/// The prunes an install of this transaction replaces, by addon key: each pruned addon
/// recorded under the name of a verified install of another ref (`steps`' builds of an
/// addon new here), as when an `addons.toml` entry moves to another source. That install
/// is told so ([`InstallIntent::replaces`]) and replaces the pruned addon as an update,
/// in one work: the prune yields to it. The first such install of a name takes it; a
/// second is refused as the same addon twice.
fn replaced_prunes(
    prunes: &[String],
    steps: &mut [Step],
    record: &TargetRecord,
) -> BTreeSet<String> {
    let pruned: BTreeSet<String> = prunes
        .iter()
        .map(|addon| TargetRecord::addon_key(addon))
        .collect();
    let mut replaced = BTreeSet::new();
    for step in steps.iter_mut() {
        let Step::Build(_, _, build) = step else {
            continue;
        };
        let key = TargetRecord::addon_key(&build.template.name);
        if build.existing.is_some() || !pruned.contains(&key) || replaced.contains(&key) {
            continue;
        }
        if let Some(namesake) = record.addons.get(&key)
            && namesake.r#ref != build.template.r#ref
        {
            build.intent.replaces = Some(namesake.r#ref.clone());
            replaced.insert(key);
        }
    }
    replaced
}

/// Plans `req`. Fails as a whole only for errors that apply to every change.
pub fn plan(req: &PlanRequest, ctx: &PlanCtx<'_>) -> Result<Plan> {
    let created_at = Timestamp::now();
    let mut generations = BTreeMap::new();
    let mut prepared = Vec::with_capacity(req.targets.len());
    for tr in &req.targets {
        // A target whose record or files index does not read fails its own changes, each
        // under its own ref and addon; the other targets plan on.
        let (record, index, unreadable) = match target_state(ctx.paths, &tr.target) {
            Ok((record, index)) => (record, index, None),
            Err(error) => (
                TargetRecord::empty(TargetKey::from_ulid(ulid::Ulid::nil())),
                None,
                Some(error),
            ),
        };
        let generation_key = tr
            .target
            .key
            .map_or_else(|| tr.target.id.clone(), |k| k.to_string());
        generations.insert(generation_key, record.generation);
        let mut wants: Vec<Want> = tr
            .changes
            .iter()
            .map(|c| match &unreadable {
                Some(error) => unreadable_want(c, error),
                None => want(c, &record),
            })
            .collect();
        // A request for the recorded release (a reinstall, `--any-flavor` judging a held
        // release again) whose archive is still cached needs no source.
        for w in &mut wants {
            if let Want::Install {
                wanted,
                file: None,
                intent,
                local,
                ..
            } = w
                && let Some(installed) = record.addons.values().find(|a| a.r#ref == wanted.r#ref)
                && intent.wants_recorded(installed)
                && let (Some(release_id), Some(sha)) =
                    (&installed.release_id, &installed.blob_sha256)
            {
                *local = local_blob_candidate(
                    ctx.blobs,
                    ctx.scopes,
                    release_id,
                    &installed.version,
                    installed.channel,
                    sha,
                    installed.revision,
                )
                .map(Box::new);
            }
        }
        // A locked install whose archive the cache holds, and whose release the request
        // names (a rollback) or a fact names by that archive's hash, needs no source
        // either: a rollback's offline way back survives a wiped release memo.
        for w in &mut wants {
            if let Want::Install {
                wanted,
                file: None,
                intent,
                local: local @ None,
                cached: Some(sha),
                revision,
                ..
            } = w
                && let Some(version) = &wanted.version
                && let Some(release_id) = intent
                    .rollback
                    .as_ref()
                    .and_then(|r| r.restore_release_id.as_deref())
                    .or_else(|| ctx.cache.facts().release_of(sha))
            {
                *local = local_blob_candidate(
                    ctx.blobs,
                    ctx.scopes,
                    release_id,
                    version,
                    wanted.channel,
                    sha,
                    *revision,
                )
                .map(Box::new);
            }
        }
        // A rollback to the folders a transaction's snapshot holds (RG-81).
        for w in &mut wants {
            if let Want::Install {
                wanted,
                intent,
                local: local @ None,
                ..
            } = w
                && let Some(kept) = intent.rollback.as_ref().and_then(|r| r.kept.as_ref())
            {
                *local = Some(Box::new(kept.candidate(wanted.channel)));
            }
        }
        // A WowAce release recorded at its revision (a lock, an exact reinstall) whose
        // archive is not cached: that tree at that revision, never the tag as it is now,
        // and no tag list asked for.
        for w in &mut wants {
            if let Want::Install {
                wanted,
                file: None,
                local: local @ None,
                revision: Some(revision),
                ..
            } = w
                && let Ref::WowAce { slug, rev } = &wanted.r#ref
                && let Some(version) = &wanted.version
            {
                *local = wowace::recorded_candidate(
                    slug,
                    rev.as_ref(),
                    version,
                    *revision,
                    wanted.channel,
                )
                .map(Box::new);
            }
        }
        prepared.push((tr, record, index, wants));
    }

    let to_fetch: Vec<Wanted> = prepared
        .iter()
        .flat_map(|(_, record, _, wants)| wants.iter().map(move |w| (record, w)))
        .filter_map(|(record, w)| match w {
            Want::Install {
                wanted,
                file: None,
                intent,
                local: None,
                ..
            } if !keeps_installed(record, &wanted.r#ref, intent) => Some(wanted.clone()),
            _ => None,
        })
        .collect();
    // The cache reports each ref it asks of a source as it answers (`fetch` progress).
    let fetched = ctx.cache.get(&to_fetch);
    failpoint::hit("engine.plan.fetched").map_err(|e| fail(ctx, &e))?;
    // Each install wish is verified, and downloaded, at most once per target.
    let candidate_items = prepared
        .iter()
        .flat_map(|(_, record, _, wants)| wants.iter().map(move |w| (record, w)))
        .filter(|(record, w)| match w {
            Want::Install { wanted, intent, .. } => !keeps_installed(record, &wanted.r#ref, intent),
            _ => false,
        })
        .count() as u64;

    // One client's plan from its wants: its target plan, its failures, its witness and
    // what downloading taught. Called once per client, and once more under the
    // unattended policy when it held a release (design 7.6, [`replan_held`]).
    let plan_client = |tr: &TargetRequest,
                       record: TargetRecord,
                       index: Option<FilesIndex>,
                       wants: Vec<Want>|
     -> ClientPlan {
        let mut failures = Vec::new();
        let mut facts = Vec::new();
        let mut witnesses = Vec::new();
        let target = &tr.target;
        let mut tp = TargetPlan {
            target: target.id.clone(),
            key: target.key,
            kind: None,
            changes: Vec::new(),
            ops: Vec::new(),
            releases: Vec::new(),
            reload_required: ReloadRequired::None,
            warnings: Vec::new(),
            creates_addons_dir: false,
            generation: record.generation,
            work: Vec::new(),
            unchanged_warnings: Vec::new(),
            notes: Vec::new(),
            default_kind: tr.default_kind,
            dependencies: BTreeMap::new(),
            held: Vec::new(),
            waiting: Vec::new(),
        };
        let live = match live_inventory(ctx, target, &record) {
            Ok(live) => live,
            Err(error) => {
                // Every change on the target fails with it, each under its own ref and
                // addon, so the command reports each item failed rather than unchanged.
                for w in wants {
                    let (r, addon, error) = match w {
                        Want::Failed {
                            r#ref,
                            addon,
                            error,
                        } => (r#ref, addon, error),
                        Want::Install { name, wanted, .. } => {
                            (Some(wanted.r#ref), name, error.clone())
                        }
                        Want::Remove { addon, .. } | Want::Edit { addon, .. } => {
                            (None, Some(addon), error.clone())
                        }
                    };
                    failures.push(failure(r, addon, target, error));
                }
                if req.witness.is_some() {
                    witnesses.push(bare_witness(target));
                }
                return ClientPlan {
                    tp,
                    failures,
                    witnesses,
                    facts,
                };
            }
        };
        let planner = TargetPlanner {
            req,
            ctx,
            target,
            record: &record,
            index: index.as_ref(),
            live: &live,
            created_at,
            facts: RefCell::new(Vec::new()),
            candidate_items,
            view: RefCell::new(WorkingView::default()),
            notes: RefCell::new(Vec::new()),
            held: RefCell::new(Vec::new()),
            waiting: RefCell::new(Vec::new()),
            held_for: RefCell::new(Vec::new()),
        };
        // First pass, in argument order: inspect every install; a second request for a
        // ref collapses into the first (the command reports it as a duplicate).
        let mut seen: Vec<String> = Vec::new();
        let mut steps = Vec::with_capacity(wants.len());
        // The removals that are prunes, which yield to what the installs require.
        let mut prunes: Vec<String> = Vec::new();
        for w in wants {
            steps.push(match w {
                Want::Failed {
                    r#ref,
                    addon,
                    error,
                } => Step::Ready(r#ref, addon, Err(error)),
                Want::Install {
                    name,
                    wanted,
                    file,
                    intent,
                    local,
                    cached,
                    // Already a recorded tree's candidate in `local`.
                    revision: _,
                } => {
                    let identity = wanted.r#ref.identity();
                    if seen.contains(&identity) {
                        continue;
                    }
                    seen.push(identity);
                    // A pinned addon, one whose release is kept, or an install from the
                    // blob cache was not fetched.
                    let set = match (&file, &local) {
                        (None, None) => fetched.get(&wanted).map(|f| f.set.clone()),
                        _ => None,
                    };
                    let r = Some(wanted.r#ref.clone());
                    match planner.prepare_install(
                        name.as_deref(),
                        &wanted,
                        CandidateSource {
                            file: file.as_deref(),
                            local: local.as_deref(),
                            set,
                            cached: cached.as_deref(),
                            lock: cached.as_deref(),
                        },
                        &intent,
                    ) {
                        Ok(Prepared::Build(build)) => Step::Build(r, name, build),
                        Ok(Prepared::Done(planned)) => Step::Ready(r, name, Ok(planned)),
                        Err(error) => Step::Ready(r, name, Err(error)),
                    }
                }
                Want::Remove { addon, prune } => {
                    if prune {
                        prunes.push(addon.clone());
                    }
                    Step::Remove(addon)
                }
                Want::Edit { addon, edit } => Step::Edit(addon, edit),
            });
        }
        // A prune of what an install here requires changes nothing: the addon stays, and
        // the dependency rounds find it installed. Nor does a prune of what an install
        // here replaces under its name: that install's update removes what it no longer
        // ships.
        if !prunes.is_empty() {
            let kept = kept_prunes(&prunes, &steps, &record);
            let open: Vec<String> = prunes
                .iter()
                .filter(|addon| !kept.contains(&TargetRecord::addon_key(addon)))
                .cloned()
                .collect();
            let replaced = replaced_prunes(&open, &mut steps, &record);
            for step in &mut steps {
                if let Step::Remove(addon) = step
                    && prunes.contains(addon)
                    && [&kept, &replaced]
                        .iter()
                        .any(|keys| keys.contains(&TargetRecord::addon_key(addon)))
                {
                    *step = Step::Ready(None, Some(addon.clone()), Ok(Planned::nothing()));
                }
            }
        }
        // The addons, by key, whose folders no claim may take as handed over: their own
        // update or remove failed after a claim of one of them was judged. The steps are
        // judged again without their releases, so that claim is the takeover it is, as
        // when it is judged after the failure, and never a handover the commit refuses.
        let mut withheld: BTreeSet<String> = BTreeSet::new();
        let (blank, judged_from) = (tp.clone(), failures.len());
        // What the dependency rounds held back so far: rounds run again start from here.
        let held_from = (planner.held.borrow().len(), planner.held_for.borrow().len());
        loop {
            // Before any claim is judged: the folders an owner's own work stops shipping.
            *planner.view.borrow_mut() = WorkingView::default();
            for step in &steps {
                let mut view = planner.view.borrow_mut();
                for (folder, owner) in step_releases(step, &record) {
                    if !withheld.contains(&TargetRecord::addon_key(&owner)) {
                        view.release(&folder, &owner);
                    }
                }
            }
            // Second pass, in argument order: judge each against the working view.
            for step in steps.clone() {
                // What the step released in the first pass, withdrawn should it fail: a
                // failed update or remove lets go of nothing, so a later claim of one of
                // those folders is judged as a takeover, never a silent handover.
                let releases = step_releases(&step, &record);
                let (r, addon, result) = match step {
                    Step::Ready(r, addon, result) => (r, addon, result),
                    Step::Build(r, addon, build) => {
                        // An addon is installed from one ref at a time: a second ref of
                        // this transaction that would be recorded under an earlier one's
                        // name is refused before it is judged, which `--force` never
                        // settles.
                        let result = match namesake_in_transaction(&tp.work, &build.template) {
                            Some(first) => Err(same_name_in_transaction(first, &build)),
                            None => planner.build(*build).map(Planned::change),
                        };
                        (r, addon, result)
                    }
                    Step::Remove(addon) => {
                        let result = planner.remove(&addon).map(Planned::change);
                        (None, Some(addon), result)
                    }
                    Step::Edit(addon, edit) => {
                        let result = planner.edit(&addon, &edit, &tp.work);
                        (None, Some(addon), result)
                    }
                };
                match &result {
                    Ok(Planned::Change(p)) => claim_work(&mut planner.view.borrow_mut(), &p.work),
                    Err(_) => {
                        let mut view = planner.view.borrow_mut();
                        for (folder, owner) in &releases {
                            view.withdraw(folder, owner);
                        }
                    }
                    Ok(_) => {}
                }
                match result.and_then(|planned| planned.merge_into(&mut tp, &target.id)) {
                    Ok(()) => {}
                    Err(error) => failures.push(failure(r, addon, target, error)),
                }
            }
            let unagreed = unagreed_handovers(&tp.work);
            if unagreed.is_empty() {
                settle_handovers(&mut tp.work, &mut tp.changes, Some(&mut tp.ops));
                planner.dependency_rounds(&mut tp, &mut failures, &tr.dependency_locks);
                // A prune of what a dependency installed by these rounds requires changes
                // nothing either, and is known only now that its archive is read: the
                // steps are judged again with that addon kept, so the rounds find it
                // installed (omad-xyip6.14). Each pass keeps more, so this ends.
                let still: Vec<String> = steps
                    .iter()
                    .filter_map(|step| match step {
                        Step::Remove(addon) if prunes.contains(addon) => Some(addon.clone()),
                        _ => None,
                    })
                    .collect();
                let needed = prunes_works_require(&still, &tp.work, &record);
                if needed.is_empty() {
                    break;
                }
                for step in &mut steps {
                    if let Step::Remove(addon) = step
                        && prunes.contains(addon)
                        && needed.contains(&TargetRecord::addon_key(addon))
                    {
                        *step = Step::Ready(None, Some(addon.clone()), Ok(Planned::nothing()));
                    }
                }
                planner.held.borrow_mut().truncate(held_from.0);
                planner.held_for.borrow_mut().truncate(held_from.1);
            } else {
                // Each pass withholds more addons, so this ends.
                withheld.extend(unagreed);
            }
            tp = blank.clone();
            failures.truncate(judged_from);
        }
        settle_handovers(&mut tp.work, &mut tp.changes, Some(&mut tp.ops));
        planner.require_on_disk(&mut tp, &mut failures);
        planner.unrequire(&mut tp, &mut failures);
        planner.bridges(&mut tp);
        // A dry run shows them; a commit raises them again with its transaction.
        let bookkept = bookkeeping_warnings(&record, &tp.work, &target.id, None);
        push_new(&mut tp.warnings, bookkept);
        let lifted = skip_lifted_warnings(&record, &tp.work, &target.id, None);
        push_new(&mut tp.warnings, lifted);
        let only = only_copies(&record, &tp.work);
        let only = only_copy_warning(&target.id, &only, None, &ctx.retention);
        push_new(&mut tp.warnings, only.into_iter().collect());
        tp.kind = target_kind(&tp.changes, req.kind, tp.default_kind);
        tp.creates_addons_dir =
            live.addons_dir_missing && tp.work.iter().any(|w| w.inspected().is_some());
        tp.notes.extend(planner.notes.take());
        // A transaction that would write through a link out of the client: nothing of
        // this target commits, which a preview says as the run does. A change of
        // records alone plans no folder op, and goes through unless the link is the
        // client's `Interface`.
        let moves_folders = !tp.ops.is_empty();
        if !tp.work.is_empty()
            && let Some(refusal) =
                super::fence::linked_out(target, ctx.known_targets, moves_folders)
        {
            unwitnessed(&mut tp, &mut failures, target, &refusal);
        }
        let planned: Vec<&AddonRecord> = tp.work.iter().filter_map(AddonWork::record).collect();
        tp.waiting = planner.waiting.take();
        tp.held = spread_holds(
            planner.held.take(),
            &planner.held_for.take(),
            &tp.dependencies,
            &planned,
        );
        if let Some(scope) = &req.witness {
            let wctx = WitnessCtx {
                paths: ctx.paths,
                target,
                index: index.as_ref(),
                scope,
                limits: ctx.limits,
            };
            match witness::collect(&tp, &wctx) {
                Ok(witnessed) => witnesses.push(witnessed),
                Err(error) => {
                    unwitnessed(&mut tp, &mut failures, target, &error);
                    witnesses.push(bare_witness(target));
                }
            }
        }
        for fact in planner.facts.into_inner() {
            merge_fact(&mut facts, fact);
        }
        ClientPlan {
            tp,
            failures,
            witnesses,
            facts,
        }
    };

    let mut targets = Vec::with_capacity(prepared.len());
    let mut failures = Vec::new();
    let mut facts = Vec::new();
    let mut witnesses = Vec::new();
    for (tr, record, index, wants) in prepared {
        let first = plan_client(tr, record.clone(), index.clone(), wants.clone());
        let client = if first.tp.held.is_empty() {
            first
        } else {
            replan_held(first, wants, |wants| {
                plan_client(tr, record.clone(), index.clone(), wants)
            })
        };
        targets.push(client.tp);
        failures.extend(client.failures);
        witnesses.extend(client.witnesses);
        for fact in client.facts {
            merge_fact(&mut facts, fact);
        }
    }
    failpoint::hit("engine.plan.done").map_err(|e| fail(ctx, &e))?;
    Ok(Plan {
        schema_version: SCHEMA_VERSION,
        plan_id: None,
        created_at,
        expires_at: None,
        argv: ctx.argv.to_vec(),
        actor: ctx.actor,
        dry_run: req.dry_run,
        generations,
        targets,
        failures,
        facts,
        witnesses,
    })
}

/// One client's part of a plan: what `plan`'s `plan_client` returns.
struct ClientPlan {
    tp: TargetPlan,
    failures: Vec<PlanFailure>,
    witnesses: Vec<ApprovalWitness>,
    facts: Vec<CandidateFact>,
}

/// The unattended policy's one re-plan of a client whose plan `first` held a release
/// (design 7.6): every held addon (its holds already spread, [`spread_holds`]) is left
/// out of `wants`, and the client is planned once more without them. When that plan
/// still settles a held release, the client's whole update waits for this run: it is
/// planned with no change at all, and each addon the second plan would have changed is
/// held too (`client_held`). Never a second re-plan; what every plan downloaded is kept.
fn replan_held(
    first: ClientPlan,
    wants: Vec<Want>,
    plan_client: impl Fn(Vec<Want>) -> ClientPlan,
) -> ClientPlan {
    let mut held = first.tp.held;
    let kept: Vec<Want> = wants.into_iter().filter(|w| !held_want(w, &held)).collect();
    let mut second = plan_client(kept);
    let mut facts = first.facts;
    facts.append(&mut second.facts);
    if second.tp.held.is_empty() {
        second.tp.held = held;
        second.facts = facts;
        return second;
    }
    let mut whole = plan_client(Vec::new());
    for h in std::mem::take(&mut second.tp.held) {
        if !held
            .iter()
            .any(|kept| kept.addon.eq_ignore_ascii_case(&h.addon))
        {
            held.push(h);
        }
    }
    for record in second.tp.work.iter().filter_map(AddonWork::record) {
        if !held
            .iter()
            .any(|h| h.addon.eq_ignore_ascii_case(&record.name))
        {
            held.push(Held {
                addon: record.name.clone(),
                r#ref: record.r#ref.clone(),
                release_id: record.release_id.clone().unwrap_or_default(),
                version: record.version.clone(),
                revision: record.revision,
                reason: HeldReason::ClientHeld,
                eligible_at: None,
            });
        }
    }
    whole.tp.held = held;
    facts.append(&mut whole.facts);
    whole.facts = facts;
    whole
}

/// Whether `want` installs an addon `held` names, by name or by ref.
fn held_want(want: &Want, held: &[Held]) -> bool {
    let Want::Install { name, wanted, .. } = want else {
        return false;
    };
    held.iter().any(|h| {
        h.r#ref == wanted.r#ref
            || name
                .as_deref()
                .is_some_and(|n| n.eq_ignore_ascii_case(&h.addon))
    })
}

/// A client plan's holds with what they spread to (design 7.6): each requester of a
/// held dependency (`held_for`, (requester, dependency)) is held, and so is every addon
/// whose new release installs one held addon with it (`dependencies`, by requester), so
/// a chain of new dependencies holds back to its first requester. Each spread hold is
/// `dependency_held`, eligible when the release that started it is, and names that
/// release's addon; its own release comes from the records the plan would write
/// (`records`). A requester the plan does not change is not held: it waits on nothing.
fn spread_holds(
    mut held: Vec<Held>,
    held_for: &[(String, String)],
    dependencies: &BTreeMap<String, DepReport>,
    records: &[&AddonRecord],
) -> Vec<Held> {
    let hold = |held: &mut Vec<Held>, requester: &str, cause: &Held| {
        if held.iter().any(|h| h.addon.eq_ignore_ascii_case(requester)) {
            return false;
        }
        let Some(record) = records
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(requester))
        else {
            return false;
        };
        let dependency = match &cause.reason {
            HeldReason::DependencyHeld { dependency } => dependency.clone(),
            HeldReason::TooNew | HeldReason::ClientHeld => cause.addon.clone(),
        };
        held.push(Held {
            addon: record.name.clone(),
            r#ref: record.r#ref.clone(),
            release_id: record.release_id.clone().unwrap_or_default(),
            version: record.version.clone(),
            revision: record.revision,
            reason: HeldReason::DependencyHeld { dependency },
            eligible_at: cause.eligible_at,
        });
        true
    };
    for (requester, dependency) in held_for {
        let cause = held
            .iter()
            .find(|h| h.addon.eq_ignore_ascii_case(dependency))
            .cloned();
        if let Some(cause) = cause {
            hold(&mut held, requester, &cause);
        }
    }
    loop {
        let mut grew = false;
        for (requester, report) in dependencies {
            let cause = report.installs.iter().find_map(|(_, installed)| {
                held.iter()
                    .find(|h| h.addon.eq_ignore_ascii_case(installed))
                    .cloned()
            });
            if let Some(cause) = cause {
                grew |= hold(&mut held, requester, &cause);
            }
        }
        if !grew {
            return held;
        }
    }
}

/// A target's bare witness (its marker and judge), else one without a marker when even
/// that cannot be read (its changes have failed already): the token pairs a witness
/// with every target.
fn bare_witness(target: &Target) -> ApprovalWitness {
    witness::bare(target).unwrap_or_else(|_| witness::unmarked(target))
}

/// A target whose witness could not be collected: nothing of it can commit. Each change
/// it planned fails with `error` under its own ref and addon, as when its AddOns cannot
/// be listed; only the warnings of addons it left unchanged remain.
fn unwitnessed(
    tp: &mut TargetPlan,
    failures: &mut Vec<PlanFailure>,
    target: &Target,
    error: &Error,
) {
    for change in std::mem::take(&mut tp.changes) {
        failures.push(failure(
            Some(change.r#ref),
            Some(change.addon),
            target,
            error.clone(),
        ));
    }
    tp.work.clear();
    tp.ops.clear();
    tp.releases.clear();
    tp.dependencies.clear();
    tp.warnings.clone_from(&tp.unchanged_warnings);
    tp.reload_required = ReloadRequired::None;
    tp.kind = None;
    tp.creates_addons_dir = false;
}

/// The target as dependency checks see it while planning: what this transaction's
/// works claim, then AddOns as it is.
struct PlanView<'a> {
    view: &'a WorkingView,
    live: &'a Inventory,
}

impl DepView for PlanView<'_> {
    fn folder(&self, dep: &FolderName) -> Option<ViewFolder> {
        if let Some(addon) = self.view.owner_of(dep) {
            return Some(ViewFolder::Planned {
                addon: addon.to_owned(),
            });
        }
        // Its owner's work in this transaction stops shipping it.
        if self.view.released_by(dep).is_some() {
            return None;
        }
        let entry = self.live.folders.iter().find(|e| e.key == dep.key())?;
        Some(ViewFolder::Present {
            class: entry.class,
            owner: entry.owners.first().cloned(),
        })
    }
}

/// The limits' names, as `limit_reached` warnings say them.
const MAX_DEPTH: &str = "DEPENDENCY_MAX_DEPTH";
const MAX_ADDONS: &str = "DEPENDENCY_MAX_ADDONS";

/// `missing_dependency`: `requester` needs `folder`, and nothing was installed for it.
/// `detail` is the sources that could not be consulted for `no_source` and the limit's
/// name for `limit_reached`. `committing` is the requester's ref when the run commits: what
/// `--no-deps` left out is then asked for by installing the requester again.
fn missing_dependency(
    target: &Target,
    requester: &str,
    unresolved: &Unresolved,
    detail: Option<&str>,
    argv: &[String],
    committing: Option<&Ref>,
) -> Warning {
    let folder = unresolved.folder.as_str();
    let id = target.id.as_str();
    let top = unresolved.candidates.first();
    // Without a candidate to install, what ships the folder is the next question.
    let search = || Suggestion::command(["omaddons", "search", folder]);
    let install_top = |r: &Ref| {
        Suggestion::command([
            "omaddons".to_owned(),
            "install".to_owned(),
            r.to_string(),
            "-t".to_owned(),
            id.to_owned(),
        ])
    };
    let listed: Vec<String> = unresolved
        .candidates
        .iter()
        .map(ToString::to_string)
        .collect();
    let (why, fix) = match unresolved.reason {
        UnresolvedReason::NoSource => (
            match detail {
                // The sources that could not be consulted, and why.
                Some(skipped) => format!(
                    "no keyless source consulted ships it (not consulted: {skipped}); it may only be on CurseForge or Wago, which arrive in M5"
                ),
                None => "no keyless source ships it; it may only be on CurseForge or Wago, which arrive in M5"
                    .to_owned(),
            },
            Suggestion::command(["omaddons", "search", folder]),
        ),
        UnresolvedReason::ManagedFolderMissing => {
            let owner = unresolved.owner.as_deref();
            // The client whose record lists it: this one, or one sharing this AddOns
            // directory, where the folder is that addon's and only it brings it back
            // (omad-yjzag).
            let on = unresolved.owner_target.as_deref();
            (
                match (owner, on) {
                    (Some(owner), Some(on)) => format!(
                        "it is missing from {} folders on {on}",
                        crate::output::possessive(owner)
                    ),
                    (Some(owner), None) => format!(
                        "it is missing from {} folders",
                        crate::output::possessive(owner)
                    ),
                    (None, _) => "it is missing from an installed addon's folders".to_owned(),
                },
                // Reinstalling its owner brings it back, at the recorded release.
                owner.map_or_else(
                    || Suggestion::command(["omaddons", "list", "-t", id, "-v"]),
                    |owner| {
                        Suggestion::command([
                            "omaddons",
                            "install",
                            owner,
                            "--reinstall",
                            "-t",
                            on.unwrap_or(id),
                        ])
                    },
                ),
            )
        }
        UnresolvedReason::SeveralCatalogEntries | UnresolvedReason::WowiAmbiguous => (
            format!("several projects ship it ({})", listed.join(", ")),
            top.map_or_else(search, install_top),
        ),
        UnresolvedReason::WowiAbandoned => (
            format!(
                "the project that ships it ({}) has not changed in two years",
                listed.join(", ")
            ),
            top.map_or_else(search, install_top),
        ),
        UnresolvedReason::OutOfDate => (
            format!(
                "its build ({}) is out of date for this client",
                listed.join(", ")
            ),
            top.map_or_else(search, install_top),
        ),
        UnresolvedReason::LimitReached => (
            if detail == Some(MAX_ADDONS) {
                format!(
                    "it is past {MAX_ADDONS} ({DEPENDENCY_MAX_ADDONS} dependency installs per target)"
                )
            } else {
                format!("it is past {MAX_DEPTH} ({DEPENDENCY_MAX_DEPTH} dependency rounds)")
            },
            top.map_or_else(search, install_top),
        ),
        UnresolvedReason::NotRequested => (
            "--no-deps installs only what was named".to_owned(),
            match committing {
                // Once the run commits, the requester is installed and current: the same
                // command would stop there, before any dependency is read. Installing
                // its recorded release again reads them.
                Some(requester) => Suggestion::command([
                    "omaddons".to_owned(),
                    "install".to_owned(),
                    requester.to_string(),
                    "--reinstall".to_owned(),
                    "-t".to_owned(),
                    id.to_owned(),
                ]),
                // A preview installed nothing: the same command with its dependencies.
                None => Suggestion::command(crate::cli::fix_argv(&crate::cli::without_switch(
                    argv,
                    "--no-deps",
                ))),
            },
        ),
        UnresolvedReason::NotShipped => (
            format!("{} does not ship it for this client", listed.join(", ")),
            search(),
        ),
        UnresolvedReason::UnknownCondition => (
            "its TOC requires it only under a condition omaddons cannot decide offline (a text locale, say)".to_owned(),
            search(),
        ),
    };
    Warning::new(
        WarningCode::MissingDependency,
        format!("{requester} on {id} requires {folder}, which was not installed: {why}"),
    )
    .with_fix(fix)
}

/// The resolver's reasons, as the report says them.
impl From<AmbiguityReason> for UnresolvedReason {
    fn from(reason: AmbiguityReason) -> Self {
        match reason {
            AmbiguityReason::SeveralCatalogEntries => Self::SeveralCatalogEntries,
            AmbiguityReason::WowiAmbiguous => Self::WowiAmbiguous,
            AmbiguityReason::WowiAbandoned => Self::WowiAbandoned,
        }
    }
}

impl From<MissingReason> for UnresolvedReason {
    fn from(reason: MissingReason) -> Self {
        match reason {
            MissingReason::NoSource => Self::NoSource,
            MissingReason::ManagedFolderMissing => Self::ManagedFolderMissing,
        }
    }
}

/// One dependency a round plans: its ref, the name it resolved under, the folder it
/// provides and who requires it.
struct RoundDep {
    r#ref: Ref,
    name: Option<String>,
    folder: FolderName,
    requesters: BTreeSet<String>,
    /// Other folders that resolved to the same ref in this round, each with who requires
    /// it: checked against what the release ships, each reported on its own.
    others: Vec<(FolderName, BTreeSet<String>)>,
    /// From a catalog entry not declaring this client's family: a release that does not
    /// load here is `not_shipped`, no failure.
    undeclared: bool,
}

impl RoundDep {
    /// Every requester, of every folder.
    fn all_requesters(&self) -> BTreeSet<String> {
        let mut all = self.requesters.clone();
        for (_, requesters) in &self.others {
            all.extend(requesters.iter().cloned());
        }
        all
    }

    /// Each folder with its requesters, the first one's first.
    fn needs(&self) -> impl Iterator<Item = (&FolderName, &BTreeSet<String>)> {
        std::iter::once((&self.folder, &self.requesters)).chain(
            self.others
                .iter()
                .map(|(folder, requesters)| (folder, requesters)),
        )
    }
}

/// What a ref the rounds met came to, for a later requester resolving to it.
#[derive(Debug, Clone, Copy)]
enum Settled {
    /// Planned, by a request or a round: a folder it does not provide is not shipped.
    Planned,
    /// Failed to plan: the failure names the requesters that asked first.
    Failed,
    /// Not installed, for this reason (and the limit's name, for `limit_reached`).
    Skipped(UnresolvedReason, Option<&'static str>),
}

/// The dependency rounds' running state on one target.
struct Rounds<'l> {
    lookups: DepLookups<'l>,
    locks: &'l BTreeMap<Ref, String>,
    /// Requesters whose dependencies are collected, by addon key.
    collected: BTreeSet<String>,
    /// Every ref met, by identity.
    settled: BTreeMap<String, Settled>,
    /// The next round's refs, by identity.
    wanted: BTreeMap<String, RoundDep>,
    /// Dependency installs planned so far.
    installed: usize,
}

impl TargetPlanner<'_> {
    /// Dependency rounds (M2-D7..D9): each planned install's needed folders' required
    /// dependencies are satisfied (the client's, its own archive's, a present or planned
    /// folder; a managed or planned owner gains the requester), else resolved and
    /// planned as `dependency` installs from the default channel, one fetch per round,
    /// until nothing new is wanted or a limit is reached. What resolves to nothing is a
    /// `missing_dependency` warning; a dependency that fails to plan is a failure with
    /// `details.required_by`, and the requester still installs.
    fn dependency_rounds(
        &self,
        tp: &mut TargetPlan,
        failures: &mut Vec<PlanFailure>,
        locks: &BTreeMap<Ref, String>,
    ) {
        let planned = tp
            .work
            .iter()
            .filter_map(AddonWork::record)
            .map(|r| (r.r#ref.identity(), Settled::Planned));
        let failed = failures
            .iter()
            .filter(|f| f.target == self.target.id)
            .filter_map(|f| f.r#ref.as_ref())
            .map(|r| (r.identity(), Settled::Failed));
        // After the catalog: Tukui's list, then WoWInterface's index, each loaded only
        // when a lookup reaches it.
        let indexes = self.ctx.indexes.map(|indexes| IndexLookups {
            indexes,
            ctx: self.ctx,
        });
        let released = |f: &FolderName| self.view.borrow().released_by(f).is_some();
        let lost_on_shared = |f: &FolderName| self.lost_on_shared(f);
        let mut rounds = Rounds {
            lookups: DepLookups {
                managed: self.record,
                released: &released,
                lost_on_shared: &lost_on_shared,
                catalog: self.ctx.catalog,
                tukui: indexes.as_ref().map(|l| l as &dyn TukuiDirs),
                wowi: indexes.as_ref().map(|l| l as &dyn WowiDirs),
                now: Timestamp::now(),
            },
            locks,
            collected: BTreeSet::new(),
            settled: failed.chain(planned).collect(),
            wanted: BTreeMap::new(),
            installed: 0,
        };
        // A folder that leaves its record under an addon on disk that requires it
        // (omad-3zikh): the owner stops listing an addon it provides nothing for any
        // more, and what that addon is left without is taken up as an installed addon's
        // requirement is in its round (resolved and installed, else warned).
        let left = self.left_on_disk(tp);
        for (owner, requester) in &left.edges {
            let edit = RecordEdit::RemoveRequiredBy(requester.clone());
            self.bookkeep(tp, failures, owner, &edit);
        }
        for (requester, folder) in left.unmet {
            let key = TargetRecord::addon_key(&requester);
            let own: Vec<FolderName> = tp
                .work
                .iter()
                .filter_map(AddonWork::record)
                .chain(self.record.addons.values())
                .find(|r| TargetRecord::addon_key(&r.name) == key)
                .map(|r| r.folders.clone())
                .unwrap_or_default();
            self.collect_one(tp, failures, &mut rounds, &requester, &own, folder);
        }
        for round in 1.. {
            self.collect_round(tp, failures, &mut rounds);
            let mut now: Vec<RoundDep> = std::mem::take(&mut rounds.wanted).into_values().collect();
            let (room, limit) = if round > DEPENDENCY_MAX_DEPTH {
                (0, MAX_DEPTH)
            } else {
                let room = DEPENDENCY_MAX_ADDONS.saturating_sub(rounds.installed);
                (room, MAX_ADDONS)
            };
            for over in now.split_off(room.min(now.len())) {
                let reason = UnresolvedReason::LimitReached;
                let skipped = Settled::Skipped(reason, Some(limit));
                rounds.settled.insert(over.r#ref.identity(), skipped);
                self.skip(tp, &over, reason, Some(limit));
            }
            if now.is_empty() {
                break;
            }
            self.plan_round(tp, failures, &mut rounds, now);
        }
    }

    /// Collects the required dependencies of every planned install not collected yet:
    /// the satisfied ones record their requester or a note, the rest resolve into
    /// `rounds.wanted` (or a warning).
    fn collect_round(
        &self,
        tp: &mut TargetPlan,
        failures: &mut Vec<PlanFailure>,
        rounds: &mut Rounds<'_>,
    ) {
        type Pending = (String, Vec<FolderName>, Vec<FolderName>, Vec<FolderName>);
        let pending: Vec<Pending> = tp
            .work
            .iter()
            .filter_map(|w| {
                let WorkMode::Folders(f) = &w.mode else {
                    return None;
                };
                let inspected = f.inspected.as_ref()?;
                let archive = inspected.folders.iter().map(|x| x.name.clone()).collect();
                let key = TargetRecord::addon_key(&w.addon);
                (!rounds.collected.contains(&key)).then(|| {
                    (
                        w.addon.clone(),
                        archive,
                        f.deps.requires.clone(),
                        f.deps.unknown_condition.clone(),
                    )
                })
            })
            .collect();
        for (requester, archive, requires, unknown) in pending {
            rounds.collected.insert(TargetRecord::addon_key(&requester));
            for dep in requires {
                self.collect_one(tp, failures, rounds, &requester, &archive, dep);
            }
            // Required under a condition this build cannot read: reported unless
            // something already provides it, never resolved or installed.
            for dep in unknown {
                let satisfied = {
                    let view = self.view.borrow();
                    let plan_view = PlanView {
                        view: &view,
                        live: self.live,
                    };
                    is_satisfied(&dep, &archive, &plan_view)
                };
                if satisfied.is_none() {
                    let u = Unresolved {
                        folder: dep,
                        reason: UnresolvedReason::UnknownCondition,
                        candidates: Vec::new(),
                        owner: None,
                        owner_target: None,
                    };
                    self.unresolved(tp, &requester, u, None);
                }
            }
        }
    }

    /// One required folder `dep` of `requester`, whose own archive is `archive`.
    fn collect_one(
        &self,
        tp: &mut TargetPlan,
        failures: &mut Vec<PlanFailure>,
        rounds: &mut Rounds<'_>,
        requester: &str,
        archive: &[FolderName],
        dep: FolderName,
    ) {
        let satisfied = {
            let view = self.view.borrow();
            let plan_view = PlanView {
                view: &view,
                live: self.live,
            };
            is_satisfied(&dep, archive, &plan_view)
        };
        let unresolved = |reason, candidates| Unresolved {
            folder: dep.clone(),
            reason,
            candidates,
            owner: None,
            owner_target: None,
        };
        match satisfied {
            Some(Satisfier::Managed(owner) | Satisfier::Planned(owner)) => {
                // ubs:ignore — comparing addon keys, not secrets
                if TargetRecord::addon_key(&owner) != TargetRecord::addon_key(requester) {
                    self.require(tp, failures, &owner, requester);
                }
            }
            Some(Satisfier::Present(FolderClass::Unmanaged)) => {
                let report = tp.dependencies.entry(requester.to_owned()).or_default();
                if !report.unmanaged.contains(&dep) {
                    report.unmanaged.push(dep);
                }
            }
            Some(_) => {}
            None if self.req.no_deps => {
                let u = unresolved(UnresolvedReason::NotRequested, Vec::new());
                self.unresolved(tp, requester, u, None);
            }
            None => self.resolved(tp, failures, rounds, requester, dep),
        }
    }

    /// Plans the resolution of `dep`, a folder `requester` requires that nothing here has.
    fn resolved(
        &self,
        tp: &mut TargetPlan,
        failures: &mut [PlanFailure],
        rounds: &mut Rounds<'_>,
        requester: &str,
        dep: FolderName,
    ) {
        let unresolved = |reason, candidates| Unresolved {
            folder: dep.clone(),
            reason,
            candidates,
            owner: None,
            owner_target: None,
        };
        let resolution = resolve(&dep, self.target, &rounds.lookups);
        // An index read from what is stored says so (`stale_check`), once per command.
        if let Some(indexes) = self.ctx.indexes {
            let warnings = indexes.take_warnings();
            push_new(&mut tp.warnings, warnings.clone());
            push_new(&mut tp.unchanged_warnings, warnings);
        }
        match resolution {
            DepResolution::Resolved {
                r#ref,
                name,
                undeclared,
                ..
            } => {
                let id = r#ref.identity();
                // Its source is an addon this transaction replaces with another project
                // (a takeover, omad-3zikh): the addon stays, from the project the user
                // chose, and that one is what does not ship the folder.
                let taken_over = self
                    .record
                    .addons
                    .values()
                    .find(|a| a.r#ref.identity() == id)
                    .and_then(|old| {
                        let key = TargetRecord::addon_key(&old.name);
                        tp.work
                            .iter()
                            .filter_map(AddonWork::record)
                            .find(|new| TargetRecord::addon_key(&new.name) == key)
                            .filter(|new| new.r#ref.identity() != id)
                            .map(|new| new.r#ref.clone())
                    });
                if let Some(now) = taken_over {
                    let u = unresolved(UnresolvedReason::NotShipped, vec![now]);
                    self.unresolved(tp, requester, u, None);
                    return;
                }
                if let Some(wanted) = rounds.wanted.get_mut(&id) {
                    // The same ref for another folder: that folder is checked and reported
                    // on its own once the ref is planned.
                    if wanted.folder == dep {
                        wanted.requesters.insert(requester.to_owned());
                    } else if let Some((_, requesters)) =
                        wanted.others.iter_mut().find(|(folder, _)| *folder == dep)
                    {
                        requesters.insert(requester.to_owned());
                    } else {
                        wanted
                            .others
                            .push((dep.clone(), BTreeSet::from([requester.to_owned()])));
                    }
                    return;
                }
                match rounds.settled.get(&id) {
                    // Planned already, yet the folder is not there.
                    Some(Settled::Planned) => {
                        let u = unresolved(UnresolvedReason::NotShipped, vec![r#ref]);
                        self.unresolved(tp, requester, u, None);
                    }
                    Some(Settled::Skipped(reason, detail)) => {
                        let u = unresolved(*reason, vec![r#ref]);
                        self.unresolved(tp, requester, u, *detail);
                    }
                    Some(Settled::Failed) => {
                        name_requester(failures, &r#ref, &self.target.id, requester);
                        let report = tp.dependencies.entry(requester.to_owned()).or_default();
                        report.failed.push((dep, r#ref));
                    }
                    None => {
                        let wanted = RoundDep {
                            r#ref,
                            name,
                            folder: dep.clone(),
                            requesters: BTreeSet::from([requester.to_owned()]),
                            others: Vec::new(),
                            undeclared,
                        };
                        rounds.wanted.insert(id, wanted);
                    }
                }
            }
            DepResolution::Ambiguous { candidates, reason } => {
                let top = candidates.iter().take(3).map(|c| c.r#ref.clone()).collect();
                let u = unresolved(reason.into(), top);
                self.unresolved(tp, requester, u, None);
            }
            DepResolution::Missing {
                reason,
                owner,
                owner_target,
            } => {
                // No source has it: say which could not be consulted.
                let skipped = self.ctx.indexes.and_then(DepIndexes::skipped_note);
                let u = Unresolved {
                    owner,
                    owner_target,
                    ..unresolved(reason.into(), Vec::new())
                };
                self.unresolved(tp, requester, u, skipped.as_deref());
            }
        }
    }

    /// Plans one round's dependencies after one fetch for all of them.
    fn plan_round(
        &self,
        tp: &mut TargetPlan,
        failures: &mut Vec<PlanFailure>,
        rounds: &mut Rounds<'_>,
        now: Vec<RoundDep>,
    ) {
        let ctx = self.ctx;
        let lock = |r: &Ref| {
            rounds
                .locks
                .iter()
                .find(|(k, _)| k.identity() == r.identity())
                .map(|(_, v)| v.clone())
        };
        let wants: Vec<Wanted> = now
            .iter()
            .map(|d| Wanted {
                r#ref: d.r#ref.clone(),
                channel: ctx.default_channel,
                version: lock(&d.r#ref),
            })
            .collect();
        // The round's fetches join the run's progress as the cache asks them (it grows
        // the phase); its downloads and verifications here.
        let answers = ctx.cache.get(&wants);
        ctx.progress.grow(Phase::Download, now.len() as u64);
        ctx.progress.grow(Phase::Verify, now.len() as u64);
        for (dep, w) in now.into_iter().zip(wants) {
            let id = dep.r#ref.identity();
            let set = answers.get(&w).map(|f| f.set.clone());
            match self.plan_dependency(&dep, &w, set) {
                Ok(Ok(planned)) => {
                    let addon = planned.work.addon.clone();
                    let shipped: Vec<FolderName> = planned
                        .work
                        .inspected()
                        .map(|i| i.folders.iter().map(|f| f.name.clone()).collect())
                        .unwrap_or_default();
                    // Merged before anything is said of it (omad-yu7nd): a dependency
                    // the transaction cannot take in (its addon is already changed
                    // there) is one that failed, and leaves no claim, count or
                    // `installs` entry for the rest of the plan to read.
                    if let Err(error) = Planned::Change(planned).merge_into(tp, &self.target.id) {
                        rounds.settled.insert(id, Settled::Failed);
                        self.dependency_failed(tp, failures, &dep, error);
                        continue;
                    }
                    let key = TargetRecord::addon_key(&addon);
                    if let Some(work) = tp
                        .work
                        .iter()
                        .find(|w| TargetRecord::addon_key(&w.addon) == key)
                    {
                        claim_work(&mut self.view.borrow_mut(), work);
                    }
                    rounds.installed += 1;
                    for (folder, requesters) in dep.needs() {
                        for requester in requesters {
                            if shipped.contains(folder) {
                                let report = tp.dependencies.entry(requester.clone()).or_default();
                                report.installs.push((folder.clone(), addon.clone()));
                            } else {
                                // The release the first folder chose does not ship this
                                // one here.
                                let u = Unresolved {
                                    folder: folder.clone(),
                                    reason: UnresolvedReason::NotShipped,
                                    candidates: vec![dep.r#ref.clone()],
                                    owner: None,
                                    owner_target: None,
                                };
                                self.unresolved(tp, requester, u, None);
                            }
                        }
                    }
                    rounds.settled.insert(id, Settled::Planned);
                }
                Ok(Err(reason)) => {
                    rounds.settled.insert(id, Settled::Skipped(reason, None));
                    self.skip(tp, &dep, reason, None);
                }
                Err(error) => {
                    rounds.settled.insert(id, Settled::Failed);
                    self.dependency_failed(tp, failures, &dep, error);
                }
            }
        }
    }

    /// Plans one dependency install from the default channel (judged without
    /// `--force`), or says why it is not installed: its folder verified out of date
    /// for this client (the guard), or its archive does not ship the folder here.
    fn plan_dependency(
        &self,
        dep: &RoundDep,
        wanted: &Wanted,
        set: Option<Result<ReleaseSet>>,
    ) -> Result<std::result::Result<Box<PlannedAddon>, UnresolvedReason>> {
        let intent = InstallIntent {
            required_by_add: dep.all_requesters(),
            ..InstallIntent::requested(
                self.ctx.default_channel,
                false,
                wanted.version.clone(),
                PinIntent::Keep,
                AddonReason::Dependency,
                false,
            )
        };
        let source = CandidateSource {
            file: None,
            local: None,
            set,
            cached: None,
            lock: None,
        };
        let held_before = self.held.borrow().len();
        let build = match self.prepare_install(dep.name.as_deref(), wanted, source, &intent) {
            Ok(Prepared::Build(build)) => build,
            // Held by the unattended policy: every addon that requires it waits too
            // (design 7.6). The client is then planned again without them, so this
            // plan's report of the dependency is never shown.
            Ok(Prepared::Done(_)) if self.held.borrow().len() > held_before => {
                let held = self.held.borrow().last().map(|h| h.addon.clone());
                if let Some(held) = held {
                    let mut held_for = self.held_for.borrow_mut();
                    for requester in dep.all_requesters() {
                        held_for.push((requester, held.clone()));
                    }
                }
                return Ok(Err(UnresolvedReason::NotShipped));
            }
            // Installed and kept as it is, yet the folder is not there.
            Ok(Prepared::Done(_)) => return Ok(Err(UnresolvedReason::NotShipped)),
            // An entry not declaring this client was a guess its TOCs settled.
            Err(e)
                if dep.undeclared
                    && matches!(
                        e.code,
                        ErrorCode::NoCompatibleRelease | ErrorCode::WrongFlavor
                    ) =>
            {
                return Ok(Err(UnresolvedReason::NotShipped));
            }
            Err(e) => return Err(e),
        };
        if build.deps.out_of_date.contains(&dep.folder) {
            return Ok(Err(UnresolvedReason::OutOfDate));
        }
        if !build
            .loadable
            .inspected
            .folders
            .iter()
            .any(|f| f.name == dep.folder)
        {
            return Ok(Err(UnresolvedReason::NotShipped));
        }
        let releases: Vec<(FolderName, String)> = build
            .existing
            .iter()
            .flat_map(|e| build.released().into_iter().map(|f| (f, e.name.clone())))
            .collect();
        {
            let mut view = self.view.borrow_mut();
            for (folder, owner) in &releases {
                view.release(folder, owner);
            }
        }
        let built = self.build(*build);
        // Failed: it lets go of nothing after all.
        if built.is_err() {
            let mut view = self.view.borrow_mut();
            for (folder, owner) in &releases {
                view.withdraw(folder, owner);
            }
        }
        built.map(Box::new).map(Ok)
    }

    /// `dep` is not installed, for `reason`: each of its requesters is told.
    fn skip(
        &self,
        tp: &mut TargetPlan,
        dep: &RoundDep,
        reason: UnresolvedReason,
        detail: Option<&str>,
    ) {
        for (folder, requesters) in dep.needs() {
            for requester in requesters {
                let unresolved = Unresolved {
                    folder: folder.clone(),
                    reason,
                    candidates: vec![dep.r#ref.clone()],
                    owner: None,
                    owner_target: None,
                };
                self.unresolved(tp, requester, unresolved, detail);
            }
        }
    }

    /// The bridge pass, after the last round: each planned install's bridge requirements
    /// that the final working view leaves unsatisfied (not the client's, not its own
    /// archive's, not in AddOns in any class, not installed by this transaction) go on
    /// its report with `first_install`. Nothing is resolved, fetched or installed.
    fn bridges(&self, tp: &mut TargetPlan) {
        let view = self.view.borrow();
        let plan_view = PlanView {
            view: &view,
            live: self.live,
        };
        let mut warnings: Vec<Warning> = Vec::new();
        for w in &tp.work {
            let WorkMode::Folders(f) = &w.mode else {
                continue;
            };
            let (Some(inspected), Some(record)) = (&f.inspected, &f.record) else {
                continue;
            };
            let archive: Vec<FolderName> =
                inspected.folders.iter().map(|x| x.name.clone()).collect();
            let open: Vec<BridgeDependency> = f
                .deps
                .bridges
                .iter()
                .filter(|b| is_satisfied(&b.requires, &archive, &plan_view).is_none())
                .cloned()
                .collect();
            let reported = tp.dependencies.contains_key(&w.addon);
            if open.is_empty() && !reported {
                continue;
            }
            let first_install = !self
                .record
                .addons
                .values()
                .any(|a| a.r#ref.identity() == record.r#ref.identity());
            // Said once, when the addon arrives; an update keeps the item field only.
            if first_install {
                warnings.extend(open.iter().map(|b| self.bridge_warning(b)));
            }
            let report = tp.dependencies.entry(w.addon.clone()).or_default();
            report.bridge_dependencies = open;
            report.first_install = first_install;
        }
        // Tied to no work, so the commit keeps them as it keeps an unchanged addon's.
        push_new(&mut tp.warnings, warnings.clone());
        push_new(&mut tp.unchanged_warnings, warnings);
    }

    /// `bridge_dependency`: a folder of a newly installed addon works with `requires`,
    /// which is not installed. The fix installs it by its catalog name, else by the ref
    /// the resolver finds; with neither, it searches for it.
    fn bridge_warning(&self, bridge: &BridgeDependency) -> Warning {
        let id = self.target.id.as_str();
        let requires = bridge.requires.as_str();
        let install = |arg: String| {
            Suggestion::command([
                "omaddons".to_owned(),
                "install".to_owned(),
                arg,
                "-t".to_owned(),
                id.to_owned(),
            ])
        };
        // A catalog name with variants only where one covers this client's family.
        let catalogued = self
            .ctx
            .catalog
            .resolve(requires, Some(self.target.family))
            .is_some();
        let fix = if catalogued {
            install(requires.to_owned())
        } else {
            let indexes = self.ctx.indexes.map(|indexes| IndexLookups {
                indexes,
                ctx: self.ctx,
            });
            let released = |f: &FolderName| self.view.borrow().released_by(f).is_some();
            let lost_on_shared = |f: &FolderName| self.lost_on_shared(f);
            let lookups = DepLookups {
                managed: self.record,
                released: &released,
                lost_on_shared: &lost_on_shared,
                catalog: self.ctx.catalog,
                tukui: indexes.as_ref().map(|l| l as &dyn TukuiDirs),
                wowi: indexes.as_ref().map(|l| l as &dyn WowiDirs),
                now: Timestamp::now(),
            };
            match resolve(&bridge.requires, self.target, &lookups) {
                DepResolution::Resolved { r#ref, .. } => install(r#ref.to_string()),
                _ => Suggestion::command(["omaddons", "search", requires]),
            }
        };
        Warning::new(
            WarningCode::BridgeDependency,
            format!(
                "{} works with {requires}, which is not installed on {id}",
                bridge.folder.as_str()
            ),
        )
        .with_fix(fix)
    }

    /// `owner`'s record gains `requester` in `required_by` (folded into its work when
    /// it has one; nothing when it already lists it).
    fn require(
        &self,
        tp: &mut TargetPlan,
        failures: &mut Vec<PlanFailure>,
        owner: &str,
        requester: &str,
    ) {
        let edit = RecordEdit::AddRequiredBy(requester.to_owned());
        self.bookkeep(tp, failures, owner, &edit);
    }

    /// The owner's side of `required_by` (omad-mia5g). A dependency round runs for the
    /// addon a transaction installs or updates, so an addon whose folders stay on disk as
    /// they are has none: one installed before its owner arrived, or taken over by
    /// `adopt`. What those require is read from their folders, and each owner that now
    /// holds a required folder gains its requester ([`edges_gained`] says which). No
    /// folder is read unless the transaction brings one under a record.
    fn require_on_disk(&self, tp: &mut TargetPlan, failures: &mut Vec<PlanFailure>) {
        let key = |name: &str| TargetRecord::addon_key(name);
        let edges = {
            // Every addon as the transaction leaves it: its work's record, else its own.
            let worked: BTreeSet<String> = tp.work.iter().map(|w| key(&w.addon)).collect();
            let unchanged = self
                .record
                .addons
                .values()
                .filter(|a| !worked.contains(&key(&a.name)))
                .map(|a| (a, true));
            let standing: Vec<Standing<'_>> = tp
                .work
                .iter()
                .filter_map(|w| Some((w.record()?, w.inspected().is_none())))
                .chain(unchanged)
                .map(|(after, on_disk)| {
                    let before = self.record.addons.get(&key(&after.name));
                    Standing {
                        name: &after.name,
                        folders: &after.folders,
                        arrived: after
                            .folders
                            .iter()
                            .filter(|f| before.is_none_or(|b| !b.folders.contains(f)))
                            .cloned()
                            .collect(),
                        new: before.is_none(),
                        on_disk,
                    }
                })
                .collect();
            edges_gained(&standing, &|folder| {
                crate::inventory::folder_requires(self.target, folder)
            })
        };
        for (owner, requester) in edges {
            self.require(tp, failures, &owner, &requester);
        }
    }

    /// The addon of another client sharing this AddOns directory whose record lists
    /// `folder` while it is gone from disk: that client's to bring back (omad-yjzag).
    /// Several such records name the first, as the ownership refusal does.
    fn lost_on_shared(&self, folder: &FolderName) -> Option<OwnedOn> {
        self.live
            .missing
            .iter()
            .filter(|m| m.folder.eq_ignore_ascii_case(folder.as_str()))
            .find_map(MissingFolder::owned_on)
    }

    /// What the folders this transaction takes from records that stay cost the addons
    /// whose folders stay on disk as they are (omad-3zikh): [`requirements_left`] says
    /// which `required_by` edges end and which requirements are left unmet. No folder is
    /// read unless a record that stays loses one.
    fn left_on_disk(&self, tp: &TargetPlan) -> Left {
        let key = |name: &str| TargetRecord::addon_key(name);
        let leaving: Vec<Leaving<'_>> = tp
            .work
            .iter()
            .filter_map(|w| {
                let after = w.record()?;
                let before = self.record.addons.get(&key(&after.name))?;
                Some(Leaving {
                    owner: &after.name,
                    keeps: &after.folders,
                    left: before
                        .folders
                        .iter()
                        .filter(|f| !after.folders.contains(f))
                        .cloned()
                        .collect(),
                    required_by: &after.required_by,
                })
            })
            .collect();
        if leaving.iter().all(|l| l.left.is_empty()) {
            return Left::default();
        }
        // Every record as the transaction leaves it, and whether its folders stay on
        // disk as they are (no work, or one that installs nothing).
        let worked: BTreeSet<String> = tp.work.iter().map(|w| key(&w.addon)).collect();
        let unchanged = self
            .record
            .addons
            .values()
            .filter(|a| !worked.contains(&key(&a.name)))
            .map(|a| (a, true));
        let after: Vec<(&AddonRecord, bool)> = tp
            .work
            .iter()
            .filter_map(|w| Some((w.record()?, w.inspected().is_none())))
            .chain(unchanged)
            .collect();
        let on_disk: Vec<(&str, &[FolderName])> = after
            .iter()
            .filter(|(_, stays)| *stays)
            .map(|(r, _)| (r.name.as_str(), r.folders.as_slice()))
            .collect();
        let held = |folder: &FolderName| after.iter().any(|(r, _)| r.folders.contains(folder));
        requirements_left(&leaving, &on_disk, &held, &|folder| {
            crate::inventory::folder_requires(self.target, folder)
        })
    }

    /// Keeps `required_by` true once the requests and dependency rounds are planned
    /// (C6): a record listing an addon this transaction removes drops it, and one listing
    /// an updated requester whose new release's needed folders no longer require any of
    /// its folders drops that requester. A record the transaction removes gets nothing;
    /// a requester with no work (current, pinned) changes nothing. Planned under
    /// `--no-deps` too: bookkeeping installs nothing.
    fn unrequire(&self, tp: &mut TargetPlan, failures: &mut Vec<PlanFailure>) {
        let key = |name: &str| TargetRecord::addon_key(name);
        let removed: BTreeSet<String> = tp
            .work
            .iter()
            .filter(|w| w.record().is_none())
            .map(|w| key(&w.addon))
            .collect();
        // An owner's folders as its own work leaves them, else as recorded.
        let folders_of = |owner: &AddonRecord| -> Vec<FolderName> {
            tp.work
                .iter()
                .find(|w| key(&w.addon) == key(&owner.name))
                .and_then(AddonWork::record)
                .map_or_else(|| owner.folders.clone(), |r| r.folders.clone())
        };
        let mut drops: Vec<(String, String)> = Vec::new();
        for w in &tp.work {
            let requester = key(&w.addon);
            // `None` for a removed requester: it requires nothing any more.
            let requires: Option<&[FolderName]> = match &w.mode {
                _ if removed.contains(&requester) => None,
                WorkMode::Folders(f)
                    if f.inspected.is_some() && self.record.addons.contains_key(&requester) =>
                {
                    Some(&f.deps.requires)
                }
                _ => continue,
            };
            for owner in self.record.addons.values() {
                let owner_key = key(&owner.name);
                if owner_key == requester
                    || removed.contains(&owner_key)
                    || !owner.required_by.iter().any(|n| key(n) == requester)
                {
                    continue;
                }
                let still = requires
                    .is_some_and(|requires| folders_of(owner).iter().any(|f| requires.contains(f)));
                if !still {
                    drops.push((owner.name.clone(), w.addon.clone()));
                }
            }
        }
        for (owner, requester) in drops {
            self.bookkeep(
                tp,
                failures,
                &owner,
                &RecordEdit::RemoveRequiredBy(requester),
            );
        }
    }

    /// Plans a `required_by` `edit` of `owner`, folded into its work when it has one. A
    /// failure is reported under the owner's ref.
    fn bookkeep(
        &self,
        tp: &mut TargetPlan,
        failures: &mut Vec<PlanFailure>,
        owner: &str,
        edit: &RecordEdit,
    ) {
        let planned = self.edit(owner, edit, &tp.work);
        if let Err(error) = planned.and_then(|p| p.merge_into(tp, &self.target.id)) {
            // Under the owner's ref: a failure without one is the target's.
            let key = TargetRecord::addon_key(owner);
            let r#ref = tp
                .work
                .iter()
                .filter_map(AddonWork::record)
                .chain(self.record.addons.values())
                .find(|r| TargetRecord::addon_key(&r.name) == key)
                .map(|r| r.r#ref.clone());
            failures.push(failure(r#ref, Some(owner.to_owned()), self.target, error));
        }
    }

    /// Records `unresolved` for `requester` and warns.
    fn unresolved(
        &self,
        tp: &mut TargetPlan,
        requester: &str,
        unresolved: Unresolved,
        detail: Option<&str>,
    ) {
        // A run that commits leaves the requester installed, so its fix names it by the
        // ref its work records; a preview's fix is the command itself.
        let committing = (!self.req.dry_run)
            .then(|| {
                let key = TargetRecord::addon_key(requester);
                // A requester with no work is one on disk whose folder left its owner's
                // record (omad-3zikh): its recorded ref.
                tp.work
                    .iter()
                    .filter_map(AddonWork::record)
                    .chain(self.record.addons.values())
                    .find(|r| TargetRecord::addon_key(&r.name) == key)
                    .map(|r| r.r#ref.clone())
            })
            .flatten();
        // Tied to no work, so the commit keeps it as it keeps an unchanged addon's.
        let warning = missing_dependency(
            self.target,
            requester,
            &unresolved,
            detail,
            self.ctx.argv,
            committing.as_ref(),
        );
        push_new(&mut tp.warnings, vec![warning.clone()]);
        push_new(&mut tp.unchanged_warnings, vec![warning]);
        let report = tp.dependencies.entry(requester.to_owned()).or_default();
        if !report.unresolved.contains(&unresolved) {
            report.unresolved.push(unresolved);
        }
    }

    /// A resolved dependency that could not be planned: a failure under its ref, naming
    /// who requires it.
    fn dependency_failed(
        &self,
        tp: &mut TargetPlan,
        failures: &mut Vec<PlanFailure>,
        dep: &RoundDep,
        error: Error,
    ) {
        let requesters: Vec<String> = dep.all_requesters().into_iter().collect();
        let mut details = error.details.clone();
        match details.as_object_mut() {
            Some(map) => {
                map.insert("required_by".into(), json!(requesters));
            }
            None => details = json!({ "required_by": requesters }),
        }
        let error = error.details(details);
        for (folder, requesters) in dep.needs() {
            for requester in requesters {
                tp.dependencies
                    .entry(requester.clone())
                    .or_default()
                    .failed
                    .push((folder.clone(), dep.r#ref.clone()));
            }
        }
        failures.push(failure(Some(dep.r#ref.clone()), None, self.target, error));
    }
}

/// Names `requester` on the failure of the dependency `r#ref` on `target`, the one
/// [`TargetPlanner::dependency_failed`] made: an addon that comes to a failed dependency in a
/// later round requires it like the first ones, and the failed item and its warning list
/// who does. A requested ref's own failure names no requester and stays as it is.
fn name_requester(failures: &mut [PlanFailure], r#ref: &Ref, target: &str, requester: &str) {
    let id = r#ref.identity();
    let add = |details: &mut Value| {
        let Some(listed) = details.get_mut("required_by") else {
            return;
        };
        let mut names: BTreeSet<String> = listed
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|n| n.as_str().map(str::to_owned))
            .collect();
        names.insert(requester.to_owned());
        *listed = json!(names);
    };
    for failure in failures
        .iter_mut()
        .filter(|f| f.target == target && f.r#ref.as_ref().is_some_and(|r| r.identity() == id))
    {
        add(&mut failure.error.details);
        if let Some(cause) = &mut failure.cause {
            add(&mut cause.details);
        }
    }
}

/// One request of a target after the first planning pass.
#[derive(Clone)]
enum Step {
    /// Settled (pinned, kept, failed): (ref, addon, result).
    Ready(Option<Ref>, Option<String>, Result<Planned>),
    /// A verified install to judge.
    Build(Option<Ref>, Option<String>, Box<PendingBuild>),
    Remove(String),
    Edit(String, RecordEdit),
}

/// The folders `step`'s addon stops shipping, each with that addon's recorded name: an
/// update's drops, every folder of a remove.
fn step_releases(step: &Step, record: &TargetRecord) -> Vec<(FolderName, String)> {
    match step {
        Step::Build(_, _, build) => {
            // The record the build replaces: its own (an update), or that of the addon of
            // the same name from another ref, which it takes over with the folders that
            // addon had and this release does not ship (omad-3zikh). A takeover that is
            // refused fails its step, which withdraws them.
            let replaced = build.existing.as_ref().or_else(|| {
                record
                    .addons
                    .get(&TargetRecord::addon_key(&build.template.name))
                    .filter(|a| a.r#ref != build.template.r#ref)
            });
            replaced
                .iter()
                .flat_map(|e| {
                    build
                        .released_from(e)
                        .into_iter()
                        .map(|f| (f, e.name.clone()))
                })
                .collect()
        }
        Step::Remove(addon) => record
            .addons
            .get(&TargetRecord::addon_key(addon))
            .map(|i| {
                i.folders
                    .iter()
                    .map(|f| (f.clone(), i.name.clone()))
                    .collect()
            })
            .unwrap_or_default(),
        Step::Ready(..) | Step::Edit(..) => Vec::new(),
    }
}

/// Whether a work's record after its change (`None`: the addon is removed) still lists
/// `folder`.
fn lists(record: Option<&AddonRecord>, folder: &FolderName) -> bool {
    record.is_some_and(|r| r.folders.iter().any(|f| f.key() == folder.key()))
}

/// The addons, by key, that `works` take a folder from as handed over while no work of
/// theirs removes it: their own work failed after the claim was judged, so they never
/// let it go; under the lock, their work re-judged unchanged or dropped
/// (omad-bug-hunt-0shtt.43). Read before [`settle_handovers`] takes each removal handed
/// over out of its work; a removal it already took counts (`handed_over`), and so does
/// a folder gone from disk that the work's record stops listing: there is no removal to
/// plan for it (omad-xyip6.10).
pub(crate) fn unagreed_handovers(works: &[AddonWork]) -> BTreeSet<String> {
    let key = |addon: &str| TargetRecord::addon_key(addon);
    let removes = |from: &str, folder: &FolderName| {
        works.iter().any(|w| {
            key(&w.addon) == key(from)
                && (w.swap().iter().any(
                    |op| matches!(op, SwapOp::Remove { live, .. } if live.key() == folder.key()),
                ) || matches!(&w.mode, WorkMode::Folders(f)
                        if f.handed_over.iter().any(|h| h.key() == folder.key())
                            || !lists(f.record.as_ref(), folder)))
        })
    };
    works
        .iter()
        .flat_map(AddonWork::transfers)
        .filter(|t| t.handover && !removes(&t.from, &t.folder))
        .map(|t| key(&t.from))
        .collect()
}

/// Claims in `view` the folders `work` installs, under its addon.
fn claim_work(view: &mut WorkingView, work: &AddonWork) {
    for op in work.swap() {
        match op {
            SwapOp::Add { name } | SwapOp::Replace { name, .. } => {
                view.claim(name.as_folder(), &work.addon);
            }
            SwapOp::Remove { .. } => {}
        }
    }
}

/// Releases in `view` the folders `work` stops shipping, under its addon.
fn release_work(view: &mut WorkingView, work: &AddonWork) {
    if let WorkMode::Folders(f) = &work.mode {
        for op in &f.swap {
            if let SwapOp::Remove { live, .. } = op {
                view.release(live.as_folder(), &work.addon);
            }
        }
        for folder in &f.handed_over {
            view.release(folder, &work.addon);
        }
    }
}

/// Merges each handover (M2-D6): the claimant's replacement takes the folder, so the
/// releasing addon's removal of it goes from its swap ops, its planned ops and its
/// change's folder summary, and is remembered as handed over.
pub fn settle_handovers(
    works: &mut [AddonWork],
    changes: &mut [Change],
    mut ops: Option<&mut Vec<PlannedOp>>,
) {
    let handovers: Vec<(FolderName, String)> = works
        .iter()
        .flat_map(|w| w.transfers().iter())
        .filter(|t| t.handover)
        .map(|t| (t.folder.clone(), TargetRecord::addon_key(&t.from)))
        .collect();
    for (folder, from) in handovers {
        let gone = |key: &str| key == folder.key();
        for w in works
            .iter_mut()
            .filter(|w| TargetRecord::addon_key(&w.addon) == from)
        {
            if let WorkMode::Folders(f) = &mut w.mode {
                let before = f.swap.len();
                f.swap
                    .retain(|op| !matches!(op, SwapOp::Remove { live, .. } if gone(live.key())));
                // A folder gone from disk has no removal to take, and is let go all the
                // same once its addon's record stops listing it (omad-xyip6.10).
                let let_go = f.swap.len() != before || !lists(f.record.as_ref(), &folder);
                if let_go && !f.handed_over.contains(&folder) {
                    f.handed_over.push(folder.clone());
                }
            }
        }
        if let Some(ops) = ops.as_deref_mut() {
            ops.retain(|o| {
                !(o.op == OpKind::Remove
                    && gone(o.folder.key())
                    && TargetRecord::addon_key(&o.addon) == from)
            });
        }
        for c in changes
            .iter_mut()
            .filter(|c| TargetRecord::addon_key(&c.addon) == from)
        {
            c.folders.removed.retain(|f| !gone(f.key()));
        }
    }
}

/// A target as it is now: its record, files index and AddOns inventory.
#[derive(Debug, Clone)]
pub struct TargetState {
    pub record: TargetRecord,
    pub index: Option<FilesIndex>,
    pub live: Inventory,
}

impl TargetState {
    /// Reads `target` now.
    pub fn now(ctx: &PlanCtx<'_>, target: &Target) -> Result<Self> {
        let (record, index) = target_state(ctx.paths, target)?;
        let live = live_inventory(ctx, target, &record)?;
        Ok(Self {
            record,
            index,
            live,
        })
    }
}

/// `target`'s inventory under `record`, with the records of the clients sharing its
/// AddOns directory: a folder only they record is `shared`, never ours to take. Under
/// the lock this reads their records as they are now.
fn live_inventory(ctx: &PlanCtx<'_>, target: &Target, record: &TargetRecord) -> Result<Inventory> {
    let shared = sibling_records(ctx.paths, target, ctx.known_targets)?;
    inventory_shared(target, Some(record), &shared, ctx.table, Depth::Classes)
}

/// The view a replay of `works` starts from: every folder their addons stop shipping.
pub fn released_view(works: &[AddonWork]) -> WorkingView {
    released_view_keeping(works, &BTreeSet::new())
}

/// [`released_view`] without the releases of the addons in `keeping` (by key): those
/// whose work no longer releases under the lock (omad-bug-hunt-0shtt.43).
pub fn released_view_keeping(works: &[AddonWork], keeping: &BTreeSet<String>) -> WorkingView {
    let mut view = WorkingView::default();
    for w in works
        .iter()
        .filter(|w| !keeping.contains(&TargetRecord::addon_key(&w.addon)))
    {
        release_work(&mut view, w);
    }
    view
}

/// Claims `work`'s folders in `view` (the replay's step after each rejudged work).
pub fn claim(view: &mut WorkingView, work: &AddonWork) {
    claim_work(view, work);
}

/// A target's record and files index; an unregistered target has an empty record.
fn target_state(paths: &Paths, target: &Target) -> Result<(TargetRecord, Option<FilesIndex>)> {
    Ok(match target.key {
        Some(key) => {
            let record = load_record(paths, &key)?.value;
            let index = store::load::<FilesIndex>(&paths.files_index(&key))?.map(|l| l.value);
            (record, index)
        }
        None => (
            TargetRecord::empty(TargetKey::from_ulid(ulid::Ulid::nil())),
            None,
        ),
    })
}

/// The newest release of a ref judged on a target as installing it would, without
/// ownership, the running policy, staging or the lock: adoption's exactness check.
#[derive(Debug, Clone)]
pub struct ReleaseCheck {
    pub release_id: String,
    pub version: String,
    /// The folders the client loads, as inspected (each with its files).
    pub install: Vec<crate::engine::inspect::InspectedFolder>,
    /// The archive's folders the client does not load.
    pub skipped: Vec<SkippedFolder>,
    /// The archive's SHA-256; `None` for a directory.
    pub blob_sha256: Option<String>,
}

/// What checking one release found.
#[derive(Debug, Clone)]
pub enum Checked {
    /// A candidate loads here.
    Loads(ReleaseCheck),
    /// None loads here, or there is none: why.
    Refused(String),
}

/// What [`check_release`] learned beside its answer.
#[derive(Debug, Default)]
pub struct CheckNotes {
    /// Candidate facts, for the release memo.
    pub facts: Vec<CandidateFact>,
    /// `-v` notes from downloading.
    pub notes: Vec<String>,
    /// `download_unverified` for each release checked from an unchecked download.
    pub warnings: Vec<Warning>,
}

/// Selects `set`'s release for `wanted` on `target` and tries its candidates in order,
/// downloading, inspecting and verifying each as an install would ([`TargetPlanner`]'s
/// candidate step), until one loads. Judges no ownership, policy or dependencies and
/// writes nothing but downloads. `Err` when no candidate could even be read and none was
/// judged.
pub fn check_release(
    ctx: &PlanCtx<'_>,
    target: &Target,
    wanted: &Wanted,
    set: &ReleaseSet,
    name_hint: Option<&str>,
    out: &mut CheckNotes,
) -> Result<Checked> {
    let req = PlanRequest {
        targets: Vec::new(),
        force: false,
        while_running: true,
        dry_run: true,
        kind: None,
        no_deps: true,
        witness: None,
        policy: UpdatePolicy::Attended,
    };
    let record = TargetRecord::empty(TargetKey::from_ulid(ulid::Ulid::nil()));
    let live = Inventory {
        addons_dir_missing: false,
        folders: Vec::new(),
        missing: Vec::new(),
        counts: crate::inventory::Counts::default(),
        stray_files: Vec::new(),
    };
    let planner = TargetPlanner {
        req: &req,
        ctx,
        target,
        record: &record,
        index: None,
        live: &live,
        created_at: Timestamp::now(),
        facts: RefCell::new(Vec::new()),
        candidate_items: 1,
        view: RefCell::new(WorkingView::default()),
        notes: RefCell::new(Vec::new()),
        held: RefCell::new(Vec::new()),
        waiting: RefCell::new(Vec::new()),
        held_for: RefCell::new(Vec::new()),
    };
    let selection = select(set, target, wanted.channel, wanted.version.as_deref());
    let result = match selection.empty_reason {
        Some(reason) => Ok(Checked::Refused(reason_text(reason).to_owned())),
        None => {
            let mut refused: Vec<String> = Vec::new();
            let mut unreadable: Option<Error> = None;
            // As install chooses: the first clean candidate, else the first that leaves
            // out folders built for other clients.
            let mut clean = None;
            let mut left_out = None;
            for candidate in &selection.candidates {
                match planner.try_candidate(&wanted.r#ref, candidate, name_hint, None, false, None)
                {
                    Ok(Ok(winner)) if winner.grade == Grade::Clean => {
                        clean = Some(winner);
                        break;
                    }
                    Ok(Ok(winner)) => {
                        left_out.get_or_insert(winner);
                    }
                    Ok(Err(refusal)) => {
                        refused.push(format!("{}: {}", candidate.asset.filename, refusal.line()))
                    }
                    Err(error) => {
                        unreadable.get_or_insert(error);
                    }
                }
            }
            let found = clean.or(left_out).map(|winner| {
                let unverified = winner
                    .warnings
                    .iter()
                    .filter(|w| matches!(w.code, WarningCode::DownloadUnverified));
                push_new(&mut out.warnings, unverified.cloned().collect());
                ReleaseCheck {
                    release_id: winner.candidate.release_id,
                    version: winner.candidate.version,
                    blob_sha256: winner.loadable.inspected.blob_sha256,
                    install: winner.loadable.inspected.folders,
                    skipped: winner.loadable.skipped,
                }
            });
            match (found, unreadable) {
                (Some(check), _) => Ok(Checked::Loads(check)),
                (None, Some(error)) if refused.is_empty() => Err(error),
                (None, _) => Ok(Checked::Refused(if refused.is_empty() {
                    "no candidate loads on this client".to_owned()
                } else {
                    refused.join("; ")
                })),
            }
        }
    };
    out.facts.extend(planner.facts.into_inner());
    out.notes.extend(planner.notes.into_inner());
    result
}

/// What [`rejudge`] holds a records-only work's failed guard against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Against {
    /// The target's record generation when the run planned.
    pub generation: u64,
    /// The run is bound to its preview (`--if-match`): its binding compares the
    /// operations re-judged with the approved ones, so a work that no longer applies is
    /// dropped for it to refuse (`selection`), never failed here.
    pub bound: bool,
}

/// Re-checks one planned addon under the lock against the target's current record,
/// files index, inventory and running state (`ctx.running`), without network: the
/// archive is already inspected and staged. The install's intent and folded edits are
/// applied again to the current record ([`carry_over`]). [`Planned::Unchanged`] when the
/// change is no longer needed: a concurrent transaction installed the same release,
/// removed the addon, or pinned it (with `addon_pinned`, never `plan_stale`), or skipped
/// the release. The `required_by` bookkeeping the work carries ([`bookkeeping`]) still
/// records then, as a records-only change, unless the record has it already. A refusal
/// is the caller's `plan_stale`.
///
/// A records-only work re-checks its [`RecordGuard`]. When it fails, an adoption is
/// `plan_stale` whatever the generation; another edit is the caller's `plan_stale` when
/// the record's generation moved since `against.generation` (planning's). When it did
/// not, a forget whose folder was put back by hand no longer applies: a retryable
/// `plan_stale` naming the folder, since running the command again would remove it, or,
/// in a run bound to its preview, dropped, so the binding refuses the operations that
/// differ (omad-z60g). Any other edit is dropped as no longer needed.
///
/// The works of a target are replayed in planning order over one [`TargetState`], read
/// once under the lock, and one `view` of what the earlier works claim and release, so a
/// handover is judged again and a concurrent transaction is seen the same way.
pub fn rejudge(
    req: &PlanRequest,
    ctx: &PlanCtx<'_>,
    target: &Target,
    state: &TargetState,
    work: &AddonWork,
    against: Against,
    view: &WorkingView,
) -> Result<Planned> {
    let record = &state.record;
    let planner = TargetPlanner {
        req,
        ctx,
        target,
        record,
        index: state.index.as_ref(),
        live: &state.live,
        created_at: Timestamp::now(),
        // Re-judging downloads nothing, so it learns and reports nothing.
        facts: RefCell::new(Vec::new()),
        candidate_items: 0,
        view: RefCell::new(view.clone()),
        notes: RefCell::new(Vec::new()),
        held: RefCell::new(Vec::new()),
        waiting: RefCell::new(Vec::new()),
        held_for: RefCell::new(Vec::new()),
    };
    let folders = match &work.mode {
        WorkMode::Folders(folders) => folders,
        WorkMode::Records(records) => {
            // ubs:ignore — comparing record generations, not secrets
            let changed = record.generation != against.generation;
            return planner.rejudge_records(&work.addon, records, changed, against.bound);
        }
    };
    match (&folders.record, &folders.inspected) {
        (Some(template), Some(inspected)) => {
            let Some(intent) = &folders.intent else {
                return Err(Error::internal(format!(
                    "{} was planned without its intent",
                    work.addon
                )));
            };
            let existing = record.addons.values().find(|a| a.r#ref == template.r#ref);
            // Against the record as it is now: a rollback whose addon moved on, or went,
            // since planning is refused whatever else holds.
            rollback_holds(intent, &work.addon, existing, &target.id)?;
            if let Some(existing) = existing {
                // Whatever becomes of the release, the `required_by` bookkeeping the work
                // carries for the transaction's other works still records.
                let bookkept = bookkeeping(folders, intent);
                if intent.pinned_noop(existing) {
                    let pinned = Planned::pinned(existing, &target.id);
                    return planner.records_only(existing, bookkept, pinned);
                }
                // A mark committed since planning holds too: against the record as it is
                // now, never installing a release it covers.
                if let Some(release_id) = template.release_id.as_deref()
                    && intent
                        .skip_holding(
                            existing,
                            ReleaseKey::of_record(template).as_ref(),
                            &template.version,
                        )
                        .is_some()
                {
                    let skipped = Planned::skipped_release(
                        existing,
                        &template.version,
                        release_id,
                        template.revision,
                        &target.id,
                    );
                    return planner.records_only(existing, bookkept, skipped);
                }
                // A reinstall planned against a release the record has left (a
                // concurrent update): refused, never rolled back (`plan_stale` with the
                // generation moved).
                if let Some(planned) = &intent.reinstall_of
                    && existing.release_id != *planned
                {
                    return Err(Error::new(
                        ErrorCode::NotFound,
                        format!(
                            "{} is now at {}, not the release this reinstall was planned for",
                            existing.name, existing.version
                        ),
                        Suggestion::command(["omaddons", "list", "-t", target.id.as_str()]),
                    ));
                }
                // Installed meanwhile: its pin, channel or reason difference and its
                // bookkeeping still record, as a records-only change. A reinstall installs
                // again, and so does a work planned to bring in folders of that release
                // the record lacks (`--any-flavor` asked for on it, omad-u3fw9).
                let same_release = existing.release_id == template.release_id
                    && existing.revision == template.revision;
                // Where a pin or a pin intent holds the addon, the planned release
                // installs only as the record's own, judged again (omad-ln5j6): never
                // over a release the record moved to, or was pinned at, since planning.
                let held = intent.keeps_release() || intent.setting_on_pinned(existing);
                if (held && !(same_release && intent.judges_installed(existing)))
                    || (!intent.reinstall
                        && same_release
                        && planner.all_present(existing)
                        && same_folders(&existing.folders, &template.folders))
                {
                    return planner.current(existing, intent, bookkept);
                }
            }
            // The archive was checked once, at plan time: its warnings come first, as
            // planning gave them.
            let mut rebuilt = planner.build_install(
                existing,
                template.clone(),
                intent,
                &folders.edits,
                Loadable {
                    inspected: inspected.clone(),
                    skipped: folders.skipped.clone(),
                },
                folders.blob.clone(),
                None,
                folders.archive_warnings.clone(),
            )?;
            if let WorkMode::Folders(f) = &mut rebuilt.work.mode {
                f.deps = folders.deps.clone();
                // What planning found changed, while the work still replaces it.
                let replaced = |folder: &FolderName| {
                    f.swap.iter().any(
                        |op| matches!(op, SwapOp::Replace { live, .. } if live.key() == folder.key()),
                    )
                };
                f.local_changes = folders
                    .local_changes
                    .clone()
                    .filter(|c| c.folders.iter().any(replaced));
                // A folder an unfinished transaction held at plan time is judged now that
                // recovery has settled it: what is changed there is the player's, such as
                // an edit made before that transaction (omad-9ypdx). Only after a crash,
                // so the walk rarely runs under the lock.
                if folders.after_recovery.iter().any(replaced) {
                    f.local_changes = planner.local_changes(&f.swap, &[]);
                }
                f.archive_warnings = folders.archive_warnings.clone();
            }
            Ok(Planned::change(rebuilt))
        }
        _ if !record
            .addons
            .contains_key(&TargetRecord::addon_key(&work.addon)) =>
        {
            Ok(Planned::nothing())
        }
        _ => planner.remove(&work.addon).map(Planned::change),
    }
}

/// The `required_by` bookkeeping a folder work carries for the transaction's other
/// works: a resolver install's requesters, then the `required_by` edits folded into it.
fn bookkeeping(folders: &FolderWork, intent: &InstallIntent) -> Vec<RecordEdit> {
    let requesters = intent
        .from_resolver()
        .then_some(&intent.required_by_add)
        .into_iter()
        .flatten()
        .map(|by| RecordEdit::AddRequiredBy(by.clone()));
    let folded = folders
        .edits
        .iter()
        .filter(|e| {
            matches!(
                e,
                RecordEdit::AddRequiredBy(_) | RecordEdit::RemoveRequiredBy(_)
            )
        })
        .cloned();
    requesters.chain(folded).collect()
}

/// A requested change with its ref resolved against the target's record.
/// `change` failed with `error`, its target's state unreadable: under its own ref and
/// addon, as an item failure.
fn unreadable_want(change: &RequestedChange, error: &Error) -> Want {
    let (r#ref, addon) = match change {
        RequestedChange::Install { r#ref, name, .. } => (Some(r#ref.clone()), name.clone()),
        RequestedChange::Remove { addon }
        | RequestedChange::Prune { addon }
        | RequestedChange::Update { addon, .. }
        | RequestedChange::Edit { addon, .. } => (None, Some(addon.clone())),
    };
    Want::Failed {
        r#ref,
        addon,
        error: error.clone(),
    }
}

fn want(change: &RequestedChange, record: &TargetRecord) -> Want {
    match change {
        RequestedChange::Install {
            r#ref,
            channel,
            channel_explicit,
            version,
            file,
            name,
            pin,
            reason,
            reinstall,
            blob_sha256,
            asset,
            revision,
            any_flavor,
            rollback,
        } => {
            let intent = InstallIntent {
                asset: asset.clone(),
                any_flavor: *any_flavor,
                rollback: rollback.as_deref().cloned(),
                ..InstallIntent::requested(
                    *channel,
                    *channel_explicit,
                    version.clone(),
                    *pin,
                    *reason,
                    *reinstall,
                )
            };
            // A reinstall without a version asks for the recorded release exactly, and so
            // does `--any-flavor` on an addon a pin holds at a release that left out a
            // folder the setting admits; the intent keeps no version, so the pin stays as
            // recorded.
            let installed = record.addons.values().find(|a| a.r#ref == *r#ref);
            let exact_of = installed.filter(|a| intent.wants_recorded(a));
            let exact = exact_of.and_then(exact_version);
            let revision = match &exact {
                Some(_) => exact_of.and_then(|a| a.revision),
                None => revision.filter(|_| version.is_some()),
            };
            Want::Install {
                name: name.clone(),
                wanted: Wanted {
                    r#ref: r#ref.clone(),
                    channel: *channel,
                    version: version.clone().or(exact),
                },
                file: file.clone(),
                intent: Box::new(intent),
                local: None,
                cached: blob_sha256.clone(),
                revision,
            }
        }
        RequestedChange::Remove { addon } => Want::Remove {
            addon: addon.clone(),
            prune: false,
        },
        RequestedChange::Prune { addon } => Want::Remove {
            addon: addon.clone(),
            prune: true,
        },
        RequestedChange::Edit { addon, edit } => Want::Edit {
            addon: addon.clone(),
            edit: edit.clone(),
        },
        RequestedChange::Update {
            addon,
            installed_primary_interface,
        } => {
            match record.addons.get(&TargetRecord::addon_key(addon)) {
                // No version: a pinned addon is the pinned no-op.
                Some(installed) => Want::Install {
                    name: Some(installed.name.clone()),
                    wanted: Wanted {
                        r#ref: installed.r#ref.clone(),
                        channel: installed.channel,
                        version: None,
                    },
                    file: None,
                    intent: Box::new(InstallIntent {
                        floor_interface: *installed_primary_interface,
                        ..InstallIntent::requested(
                            installed.channel,
                            false,
                            None,
                            PinIntent::Keep,
                            installed.reason,
                            false,
                        )
                    }),
                    local: None,
                    cached: None,
                    revision: None,
                },
                None => Want::Failed {
                    r#ref: None,
                    addon: Some(addon.clone()),
                    error: not_managed(addon),
                },
            }
        }
    }
}

/// Whether `intent` leaves the installed addon of `r#ref` where it is (pinned, or its
/// release kept), so its releases need no fetching.
fn keeps_installed(record: &TargetRecord, r#ref: &Ref, intent: &InstallIntent) -> bool {
    record
        .addons
        .values()
        .find(|a| a.r#ref == *r#ref)
        .is_some_and(|e| intent.pinned_noop(e) || intent.settles_unseen(e))
}

/// A local archive or directory (`file:`): a newer one of the same addon replaces it.
fn is_local(r: &Ref) -> bool {
    matches!(r, Ref::File { .. })
}

/// The release has no asset `named` (a pasted asset link): `not_found`, naming the assets
/// it has, fixed by installing that release and letting the client's TOCs choose.
fn asset_not_found(wanted: &Wanted, release: Option<&crate::model::Release>, named: &str) -> Error {
    let assets: Vec<&str> = release
        .into_iter()
        .flat_map(|r| &r.assets)
        .map(|a| a.filename.as_str())
        .collect();
    let version = release.map_or("its newest release", |r| r.version.as_str());
    let mut fix = vec![
        "omaddons".to_owned(),
        "install".to_owned(),
        wanted.r#ref.to_string(),
    ];
    if let Some(r) = release {
        fix.extend(["--version".to_owned(), r.version.clone()]);
    }
    Error::new(
        ErrorCode::NotFound,
        format!(
            "{} {version} has no asset {named}; it has {}",
            wanted.r#ref,
            if assets.is_empty() {
                "none".to_owned()
            } else {
                assets.join(", ")
            }
        ),
        Suggestion::command(fix),
    )
    .details(json!({ "asset": named, "assets": assets }))
}

/// Installing `new` would replace `other`, an addon of the same name from another ref:
/// `ownership_conflict`, fixed by the same command with `--force`, or by removing it.
fn takeover_refused(other: &AddonRecord, new: &Ref, argv: &[String], target: &str) -> Error {
    // Runnable as is: without the failing run's presentation flags.
    let mut forced = crate::cli::fix_argv(argv);
    forced.push("--force".to_owned());
    let folders: Vec<Value> = other
        .folders
        .iter()
        .map(|f| {
            json!({
                "folder": f.as_str(),
                "code": ErrorCode::OwnershipConflict.wire(),
                "reason": "same_name_other_ref",
                "owner": other.name,
                "ref": other.r#ref.to_string(),
            })
        })
        .collect();
    Error::new(
        ErrorCode::OwnershipConflict,
        format!(
            "{} on {target} comes from {}; installing {new} would replace it",
            other.name, other.r#ref
        ),
        Suggestion::command(forced),
    )
    .alternative(Suggestion::command([
        "omaddons",
        "remove",
        other.name.as_str(),
        "-t",
        target,
    ]))
    .details(json!({ "folders": folders }))
}

/// `ownership_transferred` for a forced install of `new` over `other`, an addon of the
/// same name from another ref: it now comes from `new` (undo brings `other` back).
fn takeover_warning(other: &AddonRecord, new: &Ref, target: &str) -> Warning {
    Warning::new(
        WarningCode::OwnershipTransferred,
        format!(
            "{} on {target} now comes from {new} instead of {}",
            other.name, other.r#ref
        ),
    )
    .with_fix(Suggestion::command([
        "omaddons",
        "list",
        "-t",
        target,
        "--verbose",
    ]))
}

fn not_managed(addon: &str) -> Error {
    Error::new(
        ErrorCode::NotManaged,
        format!("{addon} is not installed by omaddons on this target"),
        Suggestion::command(["omaddons", "list"]),
    )
}

fn failure(
    r#ref: Option<Ref>,
    addon: Option<String>,
    target: &Target,
    error: Error,
) -> PlanFailure {
    PlanFailure {
        r#ref,
        addon,
        target: target.id.clone(),
        error: ErrorBody::from(error.clone()),
        cause: Some(error),
    }
}

fn fail(ctx: &PlanCtx<'_>, e: &std::io::Error) -> Error {
    Error::io(
        ctx.paths.state_dir(),
        e,
        Suggestion::command(["omaddons", "status"]),
    )
}

/// The transaction kind for a target's changes, in order:
/// 1. no changes, no transaction;
/// 2. the command's override (`adopt`, `pin`, `skip`, `sync`) wins;
/// 3. edits that change only `pinned` are a `pin`, and edits that change only
///    `skipped_releases` a `skip`;
/// 4. edits and adoptions alone are what the command means (`default_kind`);
/// 5. otherwise edits and adoptions are ignored, and the folder changes decide: all
///    removes are a `remove` (a remove plus a `RemoveRequiredBy` on another addon
///    too), any update an `update`, else an `install`.
pub fn target_kind(
    changes: &[Change],
    kind: Option<TxKind>,
    default_kind: TxKind,
) -> Option<TxKind> {
    let records_only = |c: &&Change| matches!(c.kind, ChangeKind::Edit | ChangeKind::Adopt);
    let folders: Vec<&Change> = changes.iter().filter(|c| !records_only(c)).collect();
    if changes.is_empty() {
        None
    } else if kind.is_some() {
        kind
    } else if changes
        .iter()
        .all(|c| c.kind == ChangeKind::Edit && c.fields == [EditField::Pinned])
    {
        Some(TxKind::Pin)
    } else if changes
        .iter()
        .all(|c| c.kind == ChangeKind::Edit && c.fields == [EditField::SkippedReleases])
    {
        Some(TxKind::Skip)
    } else if folders.is_empty() {
        Some(default_kind)
    } else if folders.iter().all(|c| c.kind == ChangeKind::Remove) {
        Some(TxKind::Remove)
    } else if folders.iter().any(|c| c.kind == ChangeKind::Update) {
        Some(TxKind::Update)
    } else {
        Some(TxKind::Install)
    }
}

/// One addon's planned part.
#[derive(Debug, Clone)]
pub struct PlannedAddon {
    pub change: Change,
    pub ops: Vec<PlannedOp>,
    pub release: Option<PlannedRelease>,
    pub reload_required: ReloadRequired,
    pub warnings: Vec<Warning>,
    pub work: AddonWork,
}

/// One addon's result, from planning or from [`rejudge`].
#[derive(Debug, Clone)]
pub enum Planned {
    Change(Box<PlannedAddon>),
    /// Nothing to commit: the release is current (`notes` names record fields the
    /// request would still change, for `-v`, until records-only work records them),
    /// the addon is gone, or it is pinned (`addon_pinned` in `warnings`). Not a refusal.
    Unchanged {
        warnings: Vec<Warning>,
        notes: Vec<String>,
    },
}

impl Planned {
    fn change(planned: PlannedAddon) -> Self {
        Self::Change(Box::new(planned))
    }

    /// Unchanged, with nothing to say.
    pub fn nothing() -> Self {
        Self::Unchanged {
            warnings: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// The pinned no-op on `target`.
    fn pinned(existing: &AddonRecord, target: &str) -> Self {
        Self::Unchanged {
            warnings: vec![addon_pinned(existing, target)],
            notes: Vec::new(),
        }
    }

    /// An addon the unattended policy left where it is for this run (design 7.6): the
    /// command reports `held` itself.
    fn held(held: &Held, target: &str) -> Self {
        Self::Unchanged {
            warnings: Vec::new(),
            notes: vec![format!(
                "{target}: {} unchanged: {} has not stood the wait for an automatic update",
                held.addon, held.version
            )],
        }
    }

    /// The installed `existing` left where it is because the release a request without a
    /// version finally chose (`release_id` at `revision`, labelled `version`) is skipped.
    fn skipped_release(
        existing: &AddonRecord,
        version: &str,
        release_id: &str,
        revision: Option<u32>,
        target: &str,
    ) -> Self {
        Self::Unchanged {
            warnings: vec![release_skipped(
                &existing.name,
                version,
                release_id,
                revision,
                target,
            )],
            notes: vec![format!(
                "{target}: {} unchanged: {version} is skipped here",
                existing.name
            )],
        }
    }

    /// Adds this addon's result to its target's plan, folding it into the work the addon
    /// already has there, so a transaction keeps one work per addon:
    /// - edits join a folder work, applied after its carry-over (moot on a remove);
    /// - a folder work absorbs the edits planned before it and replaces their work;
    /// - edits join earlier edits, under both guards.
    ///
    /// Folding is order-independent. A second folder work for one addon is refused
    /// ([`changed_twice`]): both would swap its folders and write its record.
    fn merge_into(self, tp: &mut TargetPlan, target: &str) -> Result<()> {
        let planned = match self {
            Self::Unchanged { warnings, notes } => {
                push_new(&mut tp.warnings, warnings.clone());
                push_new(&mut tp.unchanged_warnings, warnings);
                tp.notes.extend(notes);
                return Ok(());
            }
            Self::Change(planned) => *planned,
        };
        let key = TargetRecord::addon_key(&planned.work.addon);
        let at = tp
            .work
            .iter()
            .position(|w| TargetRecord::addon_key(&w.addon) == key);
        let Some(at) = at else {
            planned.push(tp);
            return Ok(());
        };
        // `changes` and `work` are pushed together, so they share indices.
        let Some(existing) = tp.work.get_mut(at) else {
            return Err(Error::internal(format!(
                "work {at} of {} found and gone",
                tp.work.len()
            )));
        };
        let addon = existing.addon.clone();
        match (&mut existing.mode, planned.work.mode) {
            (WorkMode::Folders(_), WorkMode::Folders(_)) => return Err(changed_twice(&addon)),
            (WorkMode::Folders(folders), WorkMode::Records(records)) => {
                folders.fold(records.edits, &addon, target)?;
            }
            (WorkMode::Records(records), WorkMode::Folders(mut folders)) => {
                folders.fold(records.edits.clone(), &addon, target)?;
                tp.work.remove(at);
                tp.changes.remove(at);
                PlannedAddon {
                    work: AddonWork {
                        addon: planned.work.addon,
                        mode: WorkMode::Folders(folders),
                    },
                    ..planned
                }
                .push(tp);
            }
            (WorkMode::Records(earlier), WorkMode::Records(later)) => {
                let after = apply_edits(earlier.after.clone(), &later.edits, &addon, target)?;
                let mut edits = earlier.edits.clone();
                edits.extend(later.edits);
                let guard = earlier.guard.clone().and(later.guard);
                let before = earlier.before.clone();
                tp.work.remove(at);
                tp.changes.remove(at);
                if let Some(merged) = records_change(&addon, before, after, edits, guard) {
                    merged.push(tp);
                }
            }
        }
        Ok(())
    }
}

/// `ownership_conflict` within the transaction: `addon` already has a work that installs,
/// updates or removes it, and a second one would swap its folders and write its record
/// again. No `--force` settles it.
fn changed_twice(addon: &str) -> Error {
    Error::new(
        ErrorCode::OwnershipConflict,
        format!("{addon} would be changed twice in this transaction"),
        Suggestion::text(format!("change {addon} once: in a command of its own")),
    )
    .details(json!({ "within_transaction": true }))
}

impl PlannedAddon {
    fn push(self, tp: &mut TargetPlan) {
        tp.changes.push(self.change);
        tp.ops.extend(self.ops);
        tp.releases.extend(self.release);
        tp.reload_required = tp.reload_required.max(self.reload_required);
        push_new(&mut tp.warnings, self.warnings);
        tp.work.push(self.work);
    }
}

impl FolderWork {
    /// Folds records-only `edits` into this work: applied to its record after the
    /// carry-over, and again under the lock. A remove makes them moot.
    fn fold(&mut self, edits: Vec<RecordEdit>, addon: &str, target: &str) -> Result<()> {
        if self.record.is_none() {
            return Ok(());
        }
        let after = apply_edits(self.record.clone(), &edits, addon, target)?;
        if after.is_none() {
            return Err(Error::new(
                ErrorCode::Usage,
                format!("{addon} cannot be forgotten by the command that installs it"),
                Suggestion::command(["omaddons", "list", "-t", target]),
            ));
        }
        self.record = after;
        self.edits.extend(edits);
        Ok(())
    }
}

/// A records-only change of `addon` from `before` to `after` through `edits`, or `None`
/// when nothing changes. Its change is an `adopt` when a record appears, a `remove`
/// when one goes (its index entries go too), else an `edit` naming its `fields`; every
/// folder of either record is `recorded`.
pub fn records_change(
    addon: &str,
    before: Option<AddonRecord>,
    after: Option<AddonRecord>,
    edits: Vec<RecordEdit>,
    guard: RecordGuard,
) -> Option<PlannedAddon> {
    if before == after {
        return None;
    }
    let shown = after.as_ref().or(before.as_ref())?;
    let kind = match (&before, &after) {
        (None, _) => ChangeKind::Adopt,
        (_, None) => ChangeKind::Remove,
        _ => ChangeKind::Edit,
    };
    let mut recorded: Vec<FolderName> = Vec::new();
    for folder in before.iter().chain(after.iter()).flat_map(|r| &r.folders) {
        if !recorded.contains(folder) {
            recorded.push(folder.clone());
        }
    }
    recorded.sort_by(|a, b| a.key().cmp(b.key()));
    let index_upserts = edits
        .iter()
        .filter_map(|e| match e {
            RecordEdit::Adopt(spec) => Some(spec.folders.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    let index_removals = match (&before, &after) {
        (Some(before), None) => before.folders.clone(),
        _ => Vec::new(),
    };
    let change = Change {
        addon: shown.name.clone(),
        r#ref: shown.r#ref.clone(),
        kind,
        fields: changed_fields(before.as_ref(), after.as_ref()),
        from_version: before.as_ref().map(|r| r.version.clone()),
        to_version: after.as_ref().map(|r| r.version.clone()),
        folders: FolderSummary {
            recorded,
            ..FolderSummary::default()
        },
        policy: PolicyDelta::between(before.as_ref(), after.as_ref()),
    };
    Some(PlannedAddon {
        change,
        ops: Vec::new(),
        release: None,
        reload_required: ReloadRequired::None,
        warnings: Vec::new(),
        work: AddonWork {
            addon: addon.to_owned(),
            mode: WorkMode::Records(Box::new(RecordsWork {
                before,
                after,
                edits,
                index_upserts,
                index_removals,
                guard,
            })),
        },
    })
}

/// Appends the warnings `list` does not have yet.
pub fn push_new(list: &mut Vec<Warning>, warnings: Vec<Warning>) {
    for warning in warnings {
        if !list.contains(&warning) {
            list.push(warning);
        }
    }
}

/// Planning for one target.
struct TargetPlanner<'a> {
    req: &'a PlanRequest,
    ctx: &'a PlanCtx<'a>,
    target: &'a Target,
    record: &'a TargetRecord,
    index: Option<&'a FilesIndex>,
    live: &'a Inventory,
    created_at: Timestamp,
    /// What downloading candidates for this target taught.
    facts: RefCell<Vec<CandidateFact>>,
    /// Install wishes across the plan that try candidates: the download and verify
    /// progress total.
    candidate_items: u64,
    /// What the works judged so far in this transaction claim and release (M2-D6).
    view: RefCell<WorkingView>,
    /// `-v` notes from downloading (a header hash that could not be checked).
    notes: RefCell<Vec<String>>,
    /// What the unattended policy held so far on this target ([`TargetPlan::held`]).
    held: RefCell<Vec<Held>>,
    /// The newest releases passed over for one that has settled ([`TargetPlan::waiting`]).
    waiting: RefCell<Vec<Held>>,
    /// (requester, held dependency): each addon whose new release requires a dependency
    /// the policy held, for [`spread_holds`].
    held_for: RefCell<Vec<(String, String)>>,
}

/// What ownership and the running policy allow.
struct Judged {
    allowed: Vec<AllowedOp>,
    transfers: Vec<Transfer>,
    degraded: Vec<String>,
    reload_required: ReloadRequired,
    warnings: Vec<Warning>,
}

/// A candidate that verified.
struct Winner {
    candidate: Candidate,
    /// [`Grade::Clean`], or [`Grade::LeftOut`] with a `folder_left_out` warning per
    /// folder left out.
    grade: Grade,
    loadable: Loadable,
    /// The name a new addon takes from the archive.
    name: String,
    blob: Option<PathBuf>,
    /// A deferred asset's stable metadata URL, which plans show instead of its token.
    canonical_url: Option<String>,
    warnings: Vec<Warning>,
    deps: DepFacts,
}

/// A candidate that does not install here.
struct Refusal {
    /// Its `tried[]` code: `wrong_flavor`, `older_than_installed` or
    /// `packaging_unsupported`.
    code: &'static str,
    /// Its `tried[]` message: what refused it, folder by folder or by evidence.
    detail: String,
    /// Why, in words, for the refusal's message.
    why: String,
    /// `--any-flavor` would lift it: evidence against, or folders built for other clients
    /// only (never a game-type gate, TOCs the client never reads, or the floor).
    overridable: bool,
    /// It does not load on this client (`wrong_flavor`), so an older release may: what a
    /// GitHub look-back needs. Never for a packaging refusal or an adopted build's floor.
    wrong_flavor: bool,
}

impl Refusal {
    /// A refusal whose `tried[]` message also says it in words.
    fn new(code: &'static str, detail: String) -> Self {
        Self {
            code,
            why: detail.clone(),
            detail,
            overridable: false,
            wrong_flavor: false,
        }
    }

    /// Its `tried[]` entry for `asset` (rule 6: `{asset, code, message}`).
    fn tried(&self, asset: &str) -> Value {
        json!({ "asset": asset, "code": self.code, "message": self.detail })
    }

    /// `<code>: <message>`, as a line of a refusal's own message.
    fn line(&self) -> String {
        format!("{}: {}", self.code, self.detail)
    }
}

/// A `tried[]` entry for an asset that could not be judged, or a look-back that could
/// not be made: the error's code and message.
fn tried_error(asset: &str, error: &Error) -> Value {
    json!({ "asset": asset, "code": error.code.wire(), "message": error.message })
}

/// `details.reason` of a [`lock_mismatch`].
const LOCK_MISMATCH: &str = "lock_mismatch";

/// `sync --locked`'s archive check failed for `asset` of `r#ref`: its SHA-256 is
/// `actual`, not the `lock` the entry records (`declared`: the source's own digest says
/// so, before any download), or it installs no archive at all (`actual` `None`: a folder,
/// a git checkout), so no byte can be checked. Never retryable: the source serves the
/// same bytes again. `sync` gives it its fix (the run without `--locked`).
fn lock_mismatch(
    r#ref: &Ref,
    asset: &str,
    lock: &str,
    actual: Option<&str>,
    declared: bool,
) -> Error {
    let short = |sha: &str| format!("{}…", sha.get(..12).unwrap_or(sha));
    let message = match actual {
        Some(actual) if declared => format!(
            "{ref}: the source declares {asset} as {}, not the archive {} the lock records",
            short(actual),
            short(lock)
        ),
        // Downloaded now, or found in the download cache: the bytes are the same either way.
        Some(actual) => format!(
            "{ref}: {asset} is the archive {}, not the archive {} the lock records",
            short(actual),
            short(lock)
        ),
        None => format!(
            "{ref}: {asset} is no archive, so the lock's sha256 {} cannot be checked; remove `sha256` from its entry",
            short(lock)
        ),
    };
    let mut details = json!({ "reason": LOCK_MISMATCH, "expected": lock });
    if let (Some(actual), Some(map)) = (actual, details.as_object_mut()) {
        map.insert("actual".into(), json!(actual));
    }
    Error::hash_mismatch(
        2,
        message,
        Suggestion::text(
            "sync without --locked to accept what the source serves now, then export the file again to lock it",
        ),
    )
    .details(details)
}

/// Whether `error` is a [`lock_mismatch`].
fn is_lock_mismatch(error: &Error) -> bool {
    error.code == ErrorCode::HashMismatch
        && error.details.get("reason").and_then(Value::as_str) == Some(LOCK_MISMATCH)
}

impl WrongFlavorReason {
    /// A folder `--any-flavor` installs anyway, as out of date: one whose TOC the client
    /// reads but whose interfaces are off its range or missing.
    fn admitted_by_any_flavor(&self) -> bool {
        matches!(self, Self::InterfaceNotInFamily { .. } | Self::NoInterface)
    }
}

/// The reasons [`WrongFlavorReason::admitted_by_any_flavor`] admits, as a record's
/// `left_out[].reason` names them.
const ADMITTED_BY_ANY_FLAVOR: [&str; 2] = ["interface_not_in_family", "no_interface"];

/// Whether `a` and `b` name the same folders, in any order.
fn same_folders(a: &[FolderName], b: &[FolderName]) -> bool {
    a.len() == b.len() && a.iter().all(|folder| b.contains(folder))
}

/// Whether the release `existing` is installed at left out a folder `--any-flavor`
/// installs. A folder left out for requiring another one follows that one, which is
/// listed with its own reason. Setting it on such an addon is then an install that judges
/// the release again, and a change of records alone otherwise (omad-u3fw9).
pub fn left_out_admissible(existing: &AddonRecord) -> bool {
    existing
        .left_out
        .iter()
        .any(|left| ADMITTED_BY_ANY_FLAVOR.contains(&left.reason.as_str()))
}

/// An inspected archive cut down to the folders the target's client loads, and the
/// folders left out.
#[derive(Clone)]
struct Loadable {
    inspected: Inspected,
    skipped: Vec<SkippedFolder>,
}

/// Where an install's candidates come from, first match wins: the `--file` archive, a
/// reinstall's cached archive, else the release set the source answered.
struct CandidateSource<'a> {
    file: Option<&'a std::path::Path>,
    local: Option<&'a Candidate>,
    set: Option<Result<ReleaseSet>>,
    /// A locked install's recorded archive hash: the set's release is tried from the
    /// blob cache first, when the cache still holds that archive.
    cached: Option<&'a str>,
    /// A locked install's recorded archive hash (`sync --locked`'s `sha256`): only an
    /// archive with this SHA-256 installs ([`lock_mismatch`]). Kept when a re-plan drops
    /// `cached`, so no path around the cache installs other bytes.
    lock: Option<&'a str>,
}

/// An install after its first pass: settled, or a verified winner still to judge
/// against the working view.
enum Prepared {
    Done(Planned),
    Build(Box<PendingBuild>),
}

/// A verified release of an addon, not yet judged for ownership and policy.
#[derive(Clone)]
struct PendingBuild {
    existing: Option<AddonRecord>,
    template: AddonRecord,
    intent: InstallIntent,
    loadable: Loadable,
    blob: Option<PathBuf>,
    release: Option<PlannedRelease>,
    warnings: Vec<Warning>,
    deps: DepFacts,
    input: Option<InputWitness>,
}

impl PendingBuild {
    /// The installed folders this release no longer ships (an update's drops).
    fn released(&self) -> Vec<FolderName> {
        self.existing
            .iter()
            .flat_map(|e| self.released_from(e))
            .collect()
    }

    /// The folders of `replaced`, the record this build takes the place of, that this
    /// release does not ship.
    fn released_from(&self, replaced: &AddonRecord) -> Vec<FolderName> {
        let new: Vec<&FolderName> = self
            .loadable
            .inspected
            .folders
            .iter()
            .map(|f| &f.name)
            .collect();
        replaced
            .folders
            .iter()
            .filter(|f| !new.contains(f))
            .cloned()
            .collect()
    }
}

impl TargetPlanner<'_> {
    /// The first pass of an install: resolve, select, download, inspect and verify,
    /// without judging ownership.
    fn prepare_install(
        &self,
        name: Option<&str>,
        wanted: &Wanted,
        source: CandidateSource<'_>,
        intent: &InstallIntent,
    ) -> Result<Prepared> {
        one_addons_dir(&ClientPaths::new(&self.target.client_dir))?;
        // An archive the user named, or a recorded one from the blob cache, is no release
        // the planner chose: the unattended gate never asks about it.
        let chosen = source.file.is_none() && source.local.is_none();
        let CandidateSource {
            file,
            local,
            set,
            cached,
            lock,
        } = source;
        let existing = self
            .record
            .addons
            .values()
            .find(|a| a.r#ref == wanted.r#ref);
        // A rollback goes back only from the release it was made for.
        let addon = name.map_or_else(|| wanted.r#ref.to_string(), str::to_owned);
        rollback_holds(intent, &addon, existing, &self.target.id)?;
        // Before any candidate is looked at: these never move an installed release.
        match existing {
            Some(existing) => {
                if intent.pinned_noop(existing) {
                    return Ok(Prepared::Done(Planned::pinned(existing, &self.target.id)));
                }
                // A supplied archive is no word on the installed release: with one, a
                // request its record settles stays a change of records, whatever the
                // setting admits.
                if intent.settles_unseen(existing)
                    || (file.is_some()
                        && (intent.keeps_release() || intent.setting_on_pinned(existing)))
                {
                    return self
                        .current(existing, intent, Vec::new())
                        .map(Prepared::Done);
                }
            }
            // Only what is installed can be installed again.
            None if intent.reinstall => {
                return Err(super::edit::not_managed(
                    &wanted.r#ref.to_string(),
                    &self.target.id,
                ));
            }
            None => {}
        }
        // The release a reinstall repairs, for the race check under the lock.
        let intent = &InstallIntent {
            reinstall_of: existing
                .filter(|_| intent.reinstall)
                .map(|e| e.release_id.clone()),
            ..intent.clone()
        };
        // The source's name for the addon (WoWInterface's `UIName`), when no catalog
        // name applies.
        let mut source_name: Option<String> = None;
        // The tag of the release the candidates come from, for a look-back, and whether
        // its own `release.json` declares a build for this client (then a refusal is of
        // that build, and an older release would only fail the same way).
        let mut newest_tag: Option<String> = None;
        let mut newest_declares = false;
        // A release a pin holds, judged again under `--any-flavor` (omad-ln5j6): it comes
        // in as that release or not at all. When neither the cache nor its source still
        // has it, the setting alone is recorded and the addon stays where it is.
        let held = existing.filter(|e| !intent.reinstall && intent.wants_recorded(e));
        let candidates = match (file, local, set) {
            (Some(file), _, _) => vec![file_candidate(file, wanted)],
            (None, Some(local), _) => vec![local.clone()],
            (None, None, Some(set)) => {
                if let (Some(held), Err(gone)) = (held, &set)
                    && gone.code == ErrorCode::NotFound
                {
                    return self.current(held, intent, Vec::new()).map(Prepared::Done);
                }
                let damaged = self.recorded_damage(existing, intent, cached);
                let set = set.map_err(|e| {
                    // A damaged cached archive that cannot be fetched again is that damage;
                    // anything else is as before (an absent one offline: `not_cached`).
                    let code = e.code;
                    let e = damaged_instead(e, damaged.as_ref());
                    if e.code == code {
                        self.not_cached(e, wanted, intent)
                    } else {
                        e
                    }
                })?;
                // A git source already resolved `--version` as the rev it fetched.
                let pin = match wanted.r#ref {
                    Ref::Git { .. } => None,
                    _ => wanted.version.as_deref(),
                };
                let selection = select(&set, self.target, wanted.channel, pin);
                match selection.empty_reason {
                    Some(EmptyReason::PinnedVersionNotFound) => {
                        // A source that serves only its current file has the held
                        // release no more.
                        if let Some(held) = held {
                            return self.current(held, intent, Vec::new()).map(Prepared::Done);
                        }
                        let not_found = Error::new(
                            ErrorCode::NotFound,
                            format!(
                                "{} has no release {}",
                                wanted.r#ref,
                                wanted.version.as_deref().unwrap_or_default()
                            ),
                            Suggestion::command([
                                "omaddons".to_owned(),
                                "install".to_owned(),
                                wanted.r#ref.to_string(),
                            ]),
                        );
                        return Err(damaged_instead(not_found, damaged.as_ref()));
                    }
                    Some(reason) => return Err(self.no_release(wanted, &[], reason_text(reason))),
                    None => {
                        let release = selection.candidates.first().and_then(|c| {
                            // ubs:ignore — matching release ids, not secrets
                            set.releases.iter().find(|r| r.release_id == c.release_id)
                        });
                        source_name = release.and_then(|r| r.name_hint.clone());
                        newest_tag = release.and_then(|r| tag_of(wanted, &r.release_id));
                        let family = self.target.family;
                        let range = self.ctx.table.family_range(family);
                        newest_declares = release.is_some_and(|r| {
                            r.assets
                                .iter()
                                .flat_map(|a| &a.flavors)
                                .any(|f| declares_client(f, family, range))
                        });
                        let mut candidates = selection.candidates;
                        // A named asset (a pasted asset link): that one or nothing; the
                        // TOCs still judge whether it loads here.
                        if let Some(named) = &intent.asset {
                            candidates.retain(|c| c.asset.filename == *named);
                            if candidates.is_empty() {
                                return Err(asset_not_found(wanted, release, named));
                            }
                        }
                        candidates
                    }
                }
            }
            (None, None, None) => {
                return Err(Error::internal(format!("{} was not fetched", wanted.r#ref)));
            }
        };
        // `--any-flavor` on this addon here (a dependency is judged without it).
        let any_flavor = intent.any_flavor.applies(existing) && !intent.from_resolver();
        // The installed release, with every folder in place: a request for it without
        // `--reinstall` changes records at most.
        let installed = |release_id: &str, revision: Option<u32>| {
            existing.is_some_and(|e| {
                !intent.reinstall
                    && e.release_id
                        .as_deref()
                        .is_some_and(|id| crate::resolve::updates::same_release(id, release_id))
                    // A re-tagged WowAce tag keeps its release id at another revision.
                    && e.revision == revision
                    && self.all_present(e)
            })
        };
        // A held release whose place another one took at its source (a local archive
        // that changed since) is not that release: the setting alone is recorded.
        if let (Some(held), Some(first)) = (held, candidates.first())
            && !(held
                .release_id
                .as_deref()
                .is_some_and(|id| crate::resolve::updates::same_release(id, &first.release_id))
                && held.revision == first.revision)
        {
            return self.current(held, intent, Vec::new()).map(Prepared::Done);
        }
        // Unless the setting admits a folder that release left out (omad-u3fw9): the
        // release is then judged again under it, and installs what it admits.
        let admits_more = any_flavor && existing.is_some_and(left_out_admissible);
        if let (Some(existing), Some(first)) = (existing, candidates.first())
            && !admits_more
            && installed(&first.release_id, first.revision)
        {
            return self
                .current(existing, intent, Vec::new())
                .map(Prepared::Done);
        }
        // An unattended update whose newest release is too new, kept waiting by ever newer
        // ones: the newest that has settled instead, when there is one (RG-82). Before any
        // download, which the newest then never needs: its own could only make it newer.
        if chosen
            && let (Some(existing), Some(first)) = (existing, candidates.first())
            && let Some(held) = self.too_new(wanted, first, intent, &existing.name)
        {
            let older = self.settled_releases(wanted, existing, first, intent);
            if !older.is_empty() {
                if let Some(build) = self.take_settled(name, wanted, &older, intent)? {
                    self.waiting.borrow_mut().push(held);
                    return Ok(Prepared::Build(build));
                }
                let planned = Planned::held(&held, &self.target.id);
                self.held.borrow_mut().push(held);
                return Ok(Prepared::Done(planned));
            }
        }
        // A locked install whose recorded archive the cache still holds: the selected
        // release from there first, with no download (its candidates follow).
        let mut candidates = candidates;
        let mut cached_first = false;
        if let (None, None, Some(sha), Some(first)) = (file, local, cached, candidates.first())
            && let Some(from_cache) = local_blob_candidate(
                self.ctx.blobs,
                self.ctx.scopes,
                &first.release_id,
                &first.version,
                first.channel,
                sha,
                first.revision,
            )
        {
            candidates.insert(0, from_cache);
            cached_first = true;
        }
        // A WowAce release recorded at a revision is that tree whatever its rank: the
        // source could only answer the tag as it is now.
        let recorded_tree = matches!(wanted.r#ref, Ref::WowAce { .. })
            && local.is_some_and(|l| l.revision.is_some());
        let from_snapshot = intent.rollback.as_ref().is_some_and(|r| r.kept.is_some());
        // A cached archive carries no rank (a reinstall's, a locked sync's): it wins only
        // clean, so the source's metadata weighs a build that leaves folders out.
        let rankless = |at: usize| (local.is_some() && !recorded_tree) || (cached_first && at == 0);

        let user_supplied =
            file.is_some() || matches!(wanted.r#ref, Ref::File { .. } | Ref::Url { .. });
        let mut tried: Vec<Value> = Vec::new();
        let mut winner = None;
        // The first candidate that leaves out folders built for other clients: it wins
        // when no clean candidate follows.
        let mut left_out = None;
        let mut unreadable: Option<Error> = None;
        // Some candidate was judged and does not load (as opposed to failing to arrive).
        let mut refused = false;
        // Some candidate does not load on this client at all (not merely older than an
        // adopted build): an older release may, so a GitHub look-back is worth it.
        let mut wrong_flavor = false;
        // Why the best-ranked candidate judged did not install: (its file, why).
        let mut first_why: Option<(String, String)> = None;
        let hint = name.or(source_name.as_deref());
        // A refusal the setting would lift, so the error can offer it.
        let mut overridable = false;
        for (at, candidate) in candidates.into_iter().enumerate() {
            let tried_here = self.try_candidate(
                &wanted.r#ref,
                &candidate,
                hint,
                intent.floor_interface,
                any_flavor,
                lock,
            );
            match tried_here {
                Ok(Ok(won)) if won.grade == Grade::Clean => {
                    winner = Some(won);
                    break;
                }
                Ok(Ok(won)) => {
                    if !rankless(at) && left_out.is_none() {
                        left_out = Some(won);
                    }
                }
                Ok(Err(refusal)) => {
                    refused = true;
                    overridable |= refusal.overridable;
                    wrong_flavor |= refusal.wrong_flavor;
                    tried.push(refusal.tried(&candidate.asset.filename));
                    first_why.get_or_insert((candidate.asset.filename.clone(), refusal.why));
                }
                // A stuck journal's fence refused writing the download (E14): no verdict
                // on this candidate, nor on the next. The run fails with that journal's
                // stop, and nothing is remembered as not loading.
                Err(error) if error.fenced.is_some() => return Err(error),
                Err(error) => {
                    tried.push(tried_error(&candidate.asset.filename, &error));
                    // An archive that could not be read may be the locked one, so what
                    // stopped it outranks another archive's lock mismatch.
                    match &unreadable {
                        Some(first) if is_lock_mismatch(first) && !is_lock_mismatch(&error) => {
                            unreadable = Some(error);
                        }
                        _ => {
                            unreadable.get_or_insert(error);
                        }
                    }
                }
            }
        }
        let Some(winner) = winner.or(left_out) else {
            // A reinstall's cached archive carries no rank, so a release that loads only
            // as its publisher declares it, or only leaving folders out, is refused: ask
            // the source for the exact release (its blob is still found through the
            // facts). Offline, the memo answers or the refusal stands as `offline`. A
            // snapshot's folders are no archive, and no source has them.
            if local.is_some() && !recorded_tree && !from_snapshot {
                let fetched = self.ctx.cache.get(std::slice::from_ref(wanted));
                let source = CandidateSource {
                    file: None,
                    local: None,
                    set: fetched.get(wanted).map(|f| f.set.clone()),
                    cached: None,
                    // A locked sync's archive, asked of the source this time: the bytes
                    // the source serves install only when they are the locked ones.
                    lock,
                };
                return self.prepare_install(name, wanted, source, intent);
            }
            if user_supplied {
                // The user's own archive: why it cannot be read, else it does not load.
                if let Some(error) = unreadable {
                    return Err(error);
                }
                let why = first_why
                    .as_ref()
                    .map(|(_, why)| format!(": {why}"))
                    .unwrap_or_default();
                let error = Error::new(
                    ErrorCode::WrongFlavor,
                    format!("{} does not load on {} ({:?}){why}", wanted.r#ref, self.target.id, self.target.family),
                    Suggestion::text("use an archive built for this client"),
                )
                .details(json!({ "ref": wanted.r#ref.to_string(), "target": self.target.id, "tried": tried }));
                return Err(self.offer_any_flavor(error, wanted, overridable));
            }
            // A repository that publishes one release per client: its newest may be
            // another client's, so look back for the newest that declares this one. Not
            // when the newest declares this client already: its build does not load.
            if wrong_flavor
                && !newest_declares
                && intent.looked_back.is_none()
                && !intent.settled
                && intent.asset.is_none()
                && wanted.version.is_none()
                && let Some(newest) = &newest_tag
                && let Some(looked) = self.look_back(wanted, newest)
            {
                match looked {
                    Ok(look_back) => match look_back.found {
                        Some(found) => {
                            return self.install_looked_back(
                                name,
                                wanted,
                                existing,
                                found,
                                &look_back.order,
                                newest,
                                intent,
                            );
                        }
                        None => tried.extend(look_back.ruled_out.iter().map(|(tag, why)| {
                            json!({ "asset": format!("{tag}/release.json"), "code": "look_back", "message": why })
                        })),
                    },
                    // A look-back that could not be made, as a download that failed is.
                    Err(error) => tried.push(tried_error("look_back", &error)),
                }
            }
            // Every candidate failed its published hash, or a locked sync's (no archive
            // was the locked one), and none was judged: the download is the problem, not
            // the client (retryable as the download left it; a lock's never is).
            if !refused
                && let Some(error) = unreadable
                    .as_ref()
                    .filter(|e| e.code == ErrorCode::HashMismatch)
            {
                let mut details = error.details.clone();
                if let Some(map) = details.as_object_mut() {
                    map.insert("tried".into(), json!(tried));
                }
                return Err(error.clone().details(details));
            }
            // Likewise when no candidate could be downloaded at all and none was judged (a
            // connection that failed after its retries, a web page served instead of the
            // file): the download is the problem, and saying "no candidate loads" would
            // send the user looking at the client. `network` carries no details of its own.
            // The same holds for an archive that cannot be read back from the cache (it
            // was removed since its download, the disk failed): a local file is the
            // problem, and `io` names it in its message and `details.path` (omad-ju349).
            if !refused
                && let Some(error) = unreadable
                    .as_ref()
                    .filter(|e| matches!(e.code, ErrorCode::Network | ErrorCode::Io))
            {
                return Err(error.clone());
            }
            // A release that does not exist at all (a git rev naming nothing), or one
            // whose archive cannot be downloaded offline, is not a question of flavor;
            // nor is a WowAce tree that cannot be assembled (a collision, a bound).
            let tree = matches!(wanted.r#ref, Ref::WowAce { .. });
            if let Some(error) = unreadable.filter(|e| {
                matches!(e.code, ErrorCode::NotFound | ErrorCode::Offline)
                    || (tree
                        && matches!(e.code, ErrorCode::BadArchive | ErrorCode::ArchiveTooLarge))
            }) {
                return Err(error);
            }
            let why = match first_why {
                Some((file, why)) => format!("no candidate loads on this client: {file}: {why}"),
                None => "no candidate loads on this client".to_owned(),
            };
            let error = self.no_release(wanted, &tried, &why);
            return Err(self.offer_any_flavor(error, wanted, overridable));
        };

        // Judged again for the setting, and it installs the folders already there after
        // all: recording the setting is the whole change.
        if admits_more
            && let Some(existing) = existing
            && installed(&winner.candidate.release_id, winner.candidate.revision)
            && winner.loadable.inspected.folders.len() == existing.folders.len()
            && winner
                .loadable
                .inspected
                .folders
                .iter()
                .all(|f| existing.folders.contains(&f.name))
        {
            return self
                .current(existing, intent, Vec::new())
                .map(Prepared::Done);
        }

        // A request that names no version never installs a skipped release: the release
        // finally chosen, a look-back's included, is passed over (design 7.5.2).
        if let Some(existing) = existing
            && intent
                .skip_holding(
                    existing,
                    ReleaseKey::of_candidate(&winner.candidate).as_ref(),
                    &winner.candidate.version,
                )
                .is_some()
        {
            return Ok(Prepared::Done(Planned::skipped_release(
                existing,
                &winner.candidate.version,
                &winner.candidate.release_id,
                winner.candidate.revision,
                &self.target.id,
            )));
        }
        // An unattended run takes no release that has not stood its wait since this
        // machine first saw it, whichever the planner finally chose: the first choice, a
        // look-back's, a new dependency's (design 7.6). Checked after the download, so
        // bytes replaced under the tag count as new.
        if chosen
            && let Some(held) = self.too_new(
                wanted,
                &winner.candidate,
                intent,
                existing.map_or(winner.name.as_str(), |e| e.name.as_str()),
            )
        {
            let planned = Planned::held(&held, &self.target.id);
            self.held.borrow_mut().push(held);
            return Ok(Prepared::Done(planned));
        }
        let mut winner = winner;
        if let Some(looked) = &intent.looked_back {
            let tag = tag_of(wanted, &winner.candidate.release_id)
                .unwrap_or_else(|| winner.candidate.version.clone());
            let date = looked
                .published
                .map(|at| format!(" ({})", at.strftime("%Y-%m-%d")))
                .unwrap_or_default();
            winner.warnings.push(Warning::new(
                WarningCode::OlderReleaseForClient,
                format!(
                    "{}: the newest release {} has no build for {} ({}); installed {tag}{date}, the newest that has",
                    name.unwrap_or(&winner.name),
                    looked.newest,
                    self.target.id,
                    family_name(self.target)
                ),
            ));
        }
        // An installed addon keeps its name: it is the record's identity. A hint that
        // names another ref's addon is ignored (a folder-derived name that clashes
        // shares a folder too, which ownership refuses).
        let taken = |n: &str| {
            self.record
                .addons
                .get(&TargetRecord::addon_key(n))
                .is_some_and(|a| a.r#ref != wanted.r#ref)
        };
        let addon = existing
            .map(|e| e.name.clone())
            .or_else(|| name.filter(|n| !taken(n)).map(str::to_owned))
            .unwrap_or_else(|| winner.name.clone());
        // The release; `carry_over` decides the rest of the record.
        let template = AddonRecord {
            r#ref: wanted.r#ref.clone(),
            name: addon,
            version: winner.candidate.version.clone(),
            version_confidence: VersionConfidence::Release,
            release_id: Some(winner.candidate.release_id.clone()),
            channel: intent.channel,
            pinned: false,
            reason: intent.reason,
            required_by: Vec::new(),
            folders: Vec::new(),
            state: AddonState::Ok,
            installed_at: self.created_at,
            tx_id: self.ctx.tx,
            // Content-addressed: a cached blob's file name is its SHA-256.
            blob_sha256: winner
                .blob
                .as_ref()
                .filter(|b| b.starts_with(self.ctx.paths.blobs_dir()))
                .and_then(|b| b.file_name())
                .map(|n| n.to_string_lossy().into_owned()),
            revision: winner.candidate.revision,
            left_out: match intent.rollback.as_ref().and_then(|r| r.kept.as_ref()) {
                // What the release's own install left out, a snapshot never held.
                Some(kept) => kept.left_out.clone(),
                None => winner
                    .loadable
                    .skipped
                    .iter()
                    .map(SkippedFolder::left_out)
                    .collect(),
            },
            any_flavor: false,
            // `carry_over` keeps the installed record's marks.
            skipped_releases: Vec::new(),
        };
        // A deferred asset's token URL is never stored: the plan shows its canonical URL.
        let (url, expected_hash) = match &winner.candidate.asset.location {
            AssetLocation::Url(url) => (
                Some(url.clone()),
                winner.candidate.asset.expected_hash.clone(),
            ),
            AssetLocation::Deferred { .. } => (
                winner.canonical_url.clone(),
                winner.candidate.asset.expected_hash.clone(),
            ),
            // The pinned tree the archive was assembled from.
            AssetLocation::WowAceTree { base, .. } => (Some(base.clone()), None),
            _ => (None, None),
        };
        let release = PlannedRelease {
            release_id: winner.candidate.release_id.clone(),
            url,
            expected_hash,
            blob_sha256: winner.loadable.inspected.blob_sha256.clone(),
            deferred: DeferredAsset::of(&winner.candidate.asset.location),
            // A snapshot's folders are no file.
            asset: (!from_snapshot).then(|| winner.candidate.asset.filename.clone()),
        };
        let input = super::witness::input_of(
            &winner.candidate.asset.location,
            winner.loadable.inspected.blob_sha256.as_deref(),
            &self.ctx.paths.blobs_dir(),
        );
        Ok(Prepared::Build(Box::new(PendingBuild {
            existing: existing.cloned(),
            template,
            intent: intent.clone(),
            loadable: winner.loadable,
            blob: winner.blob,
            release: Some(release),
            warnings: winner.warnings,
            deps: winner.deps,
            input,
        })))
    }

    /// The second pass of an install: ownership and policy against the working view.
    fn build(&self, b: PendingBuild) -> Result<PlannedAddon> {
        // The commit inspects and downloads nothing: it warns from the work.
        let archive_warnings = b.warnings.clone();
        let mut planned = self.build_install(
            b.existing.as_ref(),
            b.template,
            &b.intent,
            &[],
            b.loadable,
            b.blob,
            b.release,
            b.warnings,
        )?;
        if let WorkMode::Folders(f) = &mut planned.work.mode {
            f.deps = b.deps;
            f.input = b.input;
            f.archive_warnings = archive_warnings;
            // Here, never in `build_install`: the walk stays out of the commit window
            // that `rejudge` holds the lock for. A folder an unfinished transaction
            // holds is that transaction's until recovery settles it, so the commit
            // judges it then (omad-9ypdx).
            let held = super::journal::pending_folders(self.ctx.paths, &self.target.client_dir);
            f.after_recovery = replaced_among(&f.swap, &held);
            for folder in &f.after_recovery {
                self.notes.borrow_mut().push(format!(
                    "{}: local changes judged after recovery: an unfinished transaction holds it",
                    folder.as_str()
                ));
            }
            f.local_changes = self.local_changes(&f.swap, &f.after_recovery);
            if let Some(changes) = &f.local_changes {
                planned.warnings.push(local_changes_warning(
                    &planned.work.addon,
                    changes,
                    None,
                    &self.ctx.retention,
                ));
            }
        }
        Ok(planned)
    }

    /// The files of the folders `swap` replaces that changed on disk since they were
    /// indexed (a stat-first drift check of each), but for those in `held`; `None` when
    /// none did. An unindexed folder has nothing to compare.
    fn local_changes(&self, swap: &[SwapOp], held: &[FolderName]) -> Option<LocalChanges> {
        let index = self.index?;
        let addons = self.target.addons_dir();
        let mut changes = LocalChanges {
            paths: Vec::new(),
            count: 0,
            folders: Vec::new(),
        };
        for op in swap {
            let SwapOp::Replace { live, .. } = op else {
                continue;
            };
            // ubs:ignore — comparing folder name keys, not secrets
            if held.iter().any(|h| h.key() == live.key()) {
                continue;
            }
            let Some(entry) = index.folders.get(live.key()) else {
                continue;
            };
            let walked = crate::drift::check_folder(
                &addons,
                live.as_folder(),
                Some(entry),
                index.recorded_at_ns(entry),
                crate::drift::DriftMode::Stat,
            );
            let d = walked.drift;
            if d.changed == 0 {
                continue;
            }
            changes.count += d.changed;
            changes.folders.push(live.as_folder().clone());
            changes.paths.extend(
                d.modified
                    .iter()
                    .chain(&d.deleted)
                    .chain(&d.added)
                    .map(|p| format!("{}/{p}", live.as_str())),
            );
        }
        if changes.count == 0 {
            return None;
        }
        changes.paths.sort();
        changes.paths.truncate(LOCAL_CHANGES_SHOWN);
        changes.folders.sort_by(|a, b| a.key().cmp(b.key()));
        Some(changes)
    }

    /// `folder` has an entry in AddOns.
    fn present(&self, folder: &FolderName) -> bool {
        self.live.folders.iter().any(|e| e.key == folder.key())
    }

    /// Every folder `existing` records is in AddOns.
    fn all_present(&self, existing: &AddonRecord) -> bool {
        existing.folders.iter().all(|f| self.present(f))
    }

    /// A records-only edit of `addon` (an adoption's addon is its spec's), against the
    /// record as the works already planned on this target leave it, else as recorded.
    /// An edit that changes nothing plans nothing.
    fn edit(&self, addon: &str, edit: &RecordEdit, planned: &[AddonWork]) -> Result<Planned> {
        let target = &self.target.id;
        let name = match edit {
            RecordEdit::Adopt(spec) => spec.record.name.as_str(),
            _ => addon,
        };
        let key = TargetRecord::addon_key(name);
        let base = match planned
            .iter()
            .find(|w| TargetRecord::addon_key(&w.addon) == key)
        {
            Some(work) => work.record().cloned(),
            None => self.record.addons.get(&key).cloned(),
        };
        if let (RecordEdit::Forget, Some(recorded)) = (edit, &base)
            && let Some(here) = recorded.folders.iter().find(|f| self.present(f))
        {
            return Err(Error::new(
                ErrorCode::Usage,
                format!(
                    "{} is still in AddOns, so {} cannot be forgotten; remove it instead",
                    here.as_str(),
                    recorded.name
                ),
                Suggestion::command(["omaddons", "remove", recorded.name.as_str(), "-t", target]),
            ));
        }
        let guard = edit.guard(base.as_ref());
        if guard.adopt {
            guard
                .check(
                    name,
                    target,
                    base.as_ref(),
                    self.live,
                    &self.target.addons_dir(),
                    std::slice::from_ref(edit),
                )
                .map_err(|f| f.cause)?;
        }
        let after = apply_edit(base.clone(), edit, name, target)?;
        Ok(records_change(name, base, after, vec![edit.clone()], guard)
            .map_or_else(Planned::nothing, Planned::change))
    }

    /// Re-checks a records-only work under the lock (see [`rejudge`]), then applies its
    /// edits to the record as it is now.
    fn rejudge_records(
        &self,
        addon: &str,
        work: &RecordsWork,
        changed: bool,
        bound: bool,
    ) -> Result<Planned> {
        let target = &self.target.id;
        let current = self.record.addons.get(&TargetRecord::addon_key(addon));
        let checked = work.guard.check(
            addon,
            target,
            current,
            self.live,
            &self.target.addons_dir(),
            &work.edits,
        );
        match checked {
            Err(failure) if failure.adopt => Err(super::tx::stale(&failure.cause)),
            Err(failure) if changed => Err(failure.cause),
            // A forget whose folder is back no longer applies, and running the command
            // again would remove that folder (omad-z60g): never "someone else did it".
            Err(failure) if failure.back && !bound => Err(super::tx::stale(&failure.cause)),
            Err(_) => Ok(Planned::nothing()),
            Ok(()) => {
                // Only what still changes the record as it is now: an edit another
                // commit made meanwhile is not this transaction's to log or undo.
                let edits = effective_edits(current.cloned(), &work.edits, addon, target)?;
                let after = apply_edits(current.cloned(), &edits, addon, target)?;
                let before = current.cloned();
                let guard = work.guard.clone();
                Ok(records_change(addon, before, after, edits, guard)
                    .map_or_else(Planned::nothing, Planned::change))
            }
        }
    }

    /// An installed addon that keeps its release. A request that would still change its
    /// `pinned`, `channel` or `reason` records that: a records-only work with one edit
    /// per field under the same-release guard (`install X --version <installed>` pins,
    /// an install promotes a dependency), then the `required_by` edits `bookkept` (a
    /// work's [`bookkeeping`] under the lock, none at plan time). With a folder missing
    /// only `bookkept` records, else it is unchanged, with a `-v` note: repairing it is a
    /// reinstall, not an edit.
    fn current(
        &self,
        existing: &AddonRecord,
        intent: &InstallIntent,
        bookkept: Vec<RecordEdit>,
    ) -> Result<Planned> {
        let (target, name) = (&self.target.id, &existing.name);
        if !self.all_present(existing) {
            let unchanged = Planned::Unchanged {
                warnings: Vec::new(),
                notes: vec![format!(
                    "{target}: {name} unchanged: this request keeps its release, and some of its folders are missing"
                )],
            };
            return self.records_only(existing, bookkept, unchanged);
        }
        let mut edits = record_edits(existing, &carry_over(Some(existing), intent, existing));
        edits.extend(bookkept);
        self.records_only(existing, edits, Planned::nothing())
    }

    /// The records-only change of `existing` by `edits`, under their guards, with the
    /// warnings of `unchanged`, which stands when they change nothing. A `required_by`
    /// edit the record already has is left out ([`effective_edits`]): another commit
    /// made it.
    fn records_only(
        &self,
        existing: &AddonRecord,
        edits: Vec<RecordEdit>,
        unchanged: Planned,
    ) -> Result<Planned> {
        let (target, name) = (&self.target.id, &existing.name);
        let edits = effective_edits(Some(existing.clone()), &edits, name, target)?;
        let guard = edits.iter().fold(RecordGuard::default(), |guard, edit| {
            guard.and(edit.guard(Some(existing)))
        });
        let after = apply_edits(Some(existing.clone()), &edits, name, target)?;
        let Some(mut planned) = records_change(name, Some(existing.clone()), after, edits, guard)
        else {
            return Ok(unchanged);
        };
        if let Planned::Unchanged { warnings, .. } = unchanged {
            planned.warnings = warnings;
        }
        Ok(Planned::change(planned))
    }

    /// Folder changes, ownership, policy and swap ops for installing the loadable
    /// folders as the release `template`, whose record fields [`carry_over`] decides
    /// from `existing` and `intent` and whose folders are filled in here. A folder an
    /// earlier release installed that this one no longer has, or that this client no
    /// longer loads, is removed.
    #[expect(
        clippy::too_many_arguments,
        reason = "the plan-time path and rejudge share it with different sources for each part"
    )]
    fn build_install(
        &self,
        existing: Option<&AddonRecord>,
        template: AddonRecord,
        intent: &InstallIntent,
        edits: &[RecordEdit],
        loadable: Loadable,
        blob: Option<PathBuf>,
        release: Option<PlannedRelease>,
        mut warnings: Vec<Warning>,
    ) -> Result<PlannedAddon> {
        // An addon of the same name from another ref is its record's to keep: a newer
        // local archive of a local install replaces it as an update; one the transaction
        // prunes is replaced as an update that warns, and any other ref takes it over
        // only with `--force`, as an update that warns.
        let namesake = existing
            .is_none()
            .then(|| {
                self.record
                    .addons
                    .get(&TargetRecord::addon_key(&template.name))
            })
            .flatten()
            .filter(|a| a.r#ref != template.r#ref);
        // `--force` is for what the user named: a dependency the resolver chose is judged
        // without it, so its archive never replaces a folder it would otherwise refuse.
        let force = self.req.force && !intent.from_resolver();
        let mut replacing = None;
        let existing = match namesake {
            Some(other) if is_local(&other.r#ref) && is_local(&template.r#ref) => Some(other),
            Some(other) if intent.replaces.as_ref() == Some(&other.r#ref) => {
                warnings.push(takeover_warning(other, &template.r#ref, &self.target.id));
                replacing = Some(other);
                Some(other)
            }
            Some(other) if !force => {
                return Err(takeover_refused(
                    other,
                    &template.r#ref,
                    self.ctx.argv,
                    &self.target.id,
                ));
            }
            Some(other) => {
                warnings.push(takeover_warning(other, &template.r#ref, &self.target.id));
                Some(other)
            }
            None => existing,
        };
        // Against whatever `existing` holds now: the snapshot at plan time, the current
        // record under the lock. Folded edits apply after the carry-over.
        let mut carried = match replacing {
            Some(other) => replacement(other, intent, &template),
            None => carry_over(existing, intent, &template),
        };
        mark_rollback(intent, existing, &mut carried, &self.target.id)?;
        let name = carried.name.clone();
        let Some(mut template) = apply_edits(Some(carried), edits, &name, &self.target.id)? else {
            return Err(Error::internal(format!(
                "a folded edit dropped the record of {name}"
            )));
        };
        let Loadable { inspected, skipped } = loadable;
        let new_folders: Vec<FolderName> =
            inspected.folders.iter().map(|f| f.name.clone()).collect();
        let dropped: Vec<FolderName> = existing
            .map(|e| {
                e.folders
                    .iter()
                    // FolderName equality is the case-folded key.
                    .filter(|old| !new_folders.contains(old))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let changes: Vec<FolderChange> = new_folders
            .iter()
            .cloned()
            .map(FolderChange::Install)
            .chain(dropped.iter().cloned().map(FolderChange::Remove))
            .collect();
        let toc_after = |name: &FolderName| -> BTreeSet<String> {
            inspected
                .folders
                .iter()
                .find(|f| f.name == *name)
                .map(|f| f.toc_files().into_iter().collect())
                .unwrap_or_default()
        };
        let new_ref = existing.is_none().then_some(&template.r#ref);
        let judged = self.judge(&template.name, &changes, toc_after, new_ref, force)?;
        warnings.extend(judged.warnings);
        let mut summary = FolderSummary {
            skipped: skipped.clone(),
            ..FolderSummary::default()
        };
        let ops = self.ops(&template.name, &judged.allowed, &mut summary);
        let kind = if existing.is_some() {
            ChangeKind::Update
        } else {
            ChangeKind::Install
        };
        template.folders = new_folders;
        if template.version.is_empty() {
            // file: and url: releases carry no version: the TOC's ## Version is it.
            template.version = toc_version(&inspected, &template.name, &self.target.rules)
                .unwrap_or_else(|| "unknown".to_owned());
            template.version_confidence = VersionConfidence::Toc;
        }
        Ok(PlannedAddon {
            change: Change {
                addon: template.name.clone(),
                r#ref: template.r#ref.clone(),
                kind,
                fields: Vec::new(),
                from_version: existing.map(|e| e.version.clone()),
                to_version: Some(template.version.clone()),
                folders: summary,
                // The marks an install keeps or lifts follow from the record (its
                // generation) and the version asked for, which the token binds already.
                // A rollback's mark is a decision of its own: the token binds it, with
                // the release it was decided against (design 7.5.6, RG-34c).
                policy: if intent.rollback.is_some() {
                    PolicyDelta::between(existing, Some(&template))
                } else {
                    PolicyDelta::default()
                },
            },
            ops,
            release,
            reload_required: judged.reload_required,
            warnings,
            work: AddonWork {
                addon: template.name.clone(),
                mode: WorkMode::Folders(Box::new(FolderWork {
                    record: Some(template),
                    blob,
                    swap: self.swap_ops(&judged.allowed),
                    inspected: Some(inspected),
                    skipped,
                    transfers: judged.transfers,
                    degraded: judged.degraded,
                    intent: Some(intent.clone()),
                    edits: edits.to_vec(),
                    handed_over: Vec::new(),
                    deps: DepFacts::default(),
                    local_changes: None,
                    after_recovery: Vec::new(),
                    archive_warnings: Vec::new(),
                    input: None,
                })),
            },
        })
    }

    /// Removes an installed addon's folders. When every one of them is already gone
    /// from AddOns, only its record and index entries go: a records-only work, which
    /// the running policy does not judge.
    fn remove(&self, addon: &str) -> Result<PlannedAddon> {
        let Some(installed) = self.record.addons.get(&TargetRecord::addon_key(addon)) else {
            return Err(not_managed(addon));
        };
        if installed.folders.iter().all(|f| !self.present(f)) {
            let forget = RecordEdit::Forget;
            let guard = forget.guard(Some(installed));
            return records_change(
                &installed.name,
                Some(installed.clone()),
                None,
                vec![forget],
                guard,
            )
            .ok_or_else(|| Error::internal("forgetting a record changed nothing"));
        }
        let changes: Vec<FolderChange> = installed
            .folders
            .iter()
            .cloned()
            .map(FolderChange::Remove)
            .collect();
        let judged = self.judge(
            &installed.name,
            &changes,
            |_| BTreeSet::new(),
            None,
            self.req.force,
        )?;
        let mut summary = FolderSummary::default();
        let ops = self.ops(&installed.name, &judged.allowed, &mut summary);
        Ok(PlannedAddon {
            change: Change {
                addon: installed.name.clone(),
                r#ref: installed.r#ref.clone(),
                kind: ChangeKind::Remove,
                fields: Vec::new(),
                from_version: Some(installed.version.clone()),
                to_version: None,
                folders: summary,
                policy: PolicyDelta::default(),
            },
            ops,
            release: None,
            reload_required: judged.reload_required,
            warnings: judged.warnings,
            work: AddonWork {
                addon: installed.name.clone(),
                mode: WorkMode::Folders(Box::new(FolderWork {
                    record: None,
                    blob: None,
                    inspected: None,
                    skipped: Vec::new(),
                    swap: self.swap_ops(&judged.allowed),
                    transfers: judged.transfers,
                    degraded: judged.degraded,
                    intent: None,
                    edits: Vec::new(),
                    handed_over: Vec::new(),
                    deps: DepFacts::default(),
                    local_changes: None,
                    after_recovery: Vec::new(),
                    archive_warnings: Vec::new(),
                    input: None,
                })),
            },
        })
    }

    /// Ownership, then the running policy.
    /// `new_ref` is the ref of an addon with no record on the target: an unmanaged folder
    /// it ships is adopted under it rather than overwritten. `force` is `--force` where it
    /// applies (never to a dependency the resolver chose).
    fn judge(
        &self,
        addon: &str,
        changes: &[FolderChange],
        toc_after: impl Fn(&FolderName) -> BTreeSet<String>,
        new_ref: Option<&Ref>,
        force: bool,
    ) -> Result<Judged> {
        let ctx = self.ctx;
        let adopt = new_ref.map(|r| ownership::AdoptFix {
            target: &self.target.id,
            r#ref: r,
        });
        let owned = ownership::check_in(
            changes,
            self.live,
            addon,
            force,
            ctx.argv,
            &self.view.borrow(),
            adopt,
        )?;
        let addons_dir = self.target.addons_dir();
        // Every client that sees these folders judges them: this one, and each running
        // client sharing its AddOns directory (a symlink between Classic clients), by
        // the TOCs it loads itself.
        let mut clients: Vec<&Target> = vec![self.target];
        clients.extend(
            crate::discover::shared::siblings(self.target, ctx.known_targets.iter())
                .into_iter()
                .filter(|t| ctx.running.contains(&t.client_dir)),
        );
        let mut reload_required = ReloadRequired::None;
        // A folder both sharing clients recorded is about this client too (omad-5cg5).
        let mut warnings: Vec<Warning> = owned
            .warnings
            .into_iter()
            .map(|w| match w.code {
                WarningCode::TargetAddonsShared => w.about([self.target.id.as_str()]),
                _ => w,
            })
            .collect();
        for client in clients {
            let loaded = |live: &MutableFolderName| {
                DiskFolder::new(addons_dir.join(live.as_str()))
                    .ok()
                    .and_then(|view| loaded_toc(&view, &client.rules).ok().flatten())
                    .map(|l| l.file)
            };
            let policy_ops: Vec<PolicyOp> = owned
                .allowed
                .iter()
                .map(|op| match op {
                    AllowedOp::Add { name } => PolicyOp::AddFolder {
                        folder: name.as_folder().clone(),
                    },
                    AllowedOp::Replace { name, live, .. } => PolicyOp::ReplaceFolder {
                        folder: live.as_folder().clone(),
                        loaded_toc_before: loaded(live),
                        toc_names_after: toc_after(name.as_folder()),
                    },
                    AllowedOp::Remove { live } => PolicyOp::RemoveFolder {
                        folder: live.as_folder().clone(),
                        loaded_toc_before: loaded(live),
                    },
                })
                .collect();
            let running = ctx.running.contains(&client.client_dir);
            let policy_ctx = PolicyContext {
                target_id: &client.id,
                argv: ctx.argv,
                running_unknown: ctx.running_unknown,
            };
            let policy = running::evaluate(
                &policy_ctx,
                ctx.policy,
                running,
                &client.rules,
                &policy_ops,
                self.req.while_running,
            )?;
            reload_required = reload_required.max(policy.reload_required);
            for warning in policy.warnings {
                if !warnings.contains(&warning) {
                    warnings.push(warning);
                }
            }
        }
        Ok(Judged {
            allowed: owned.allowed,
            transfers: owned.transfers,
            degraded: owned.degraded,
            reload_required,
            warnings,
        })
    }

    fn ops(
        &self,
        addon: &str,
        allowed: &[AllowedOp],
        summary: &mut FolderSummary,
    ) -> Vec<PlannedOp> {
        allowed
            .iter()
            .map(|op| {
                let (kind, folder) = match op {
                    AllowedOp::Add { name } => {
                        summary.added.push(name.as_folder().clone());
                        (OpKind::Add, name.as_folder().clone())
                    }
                    AllowedOp::Replace { live, .. } => {
                        summary.replaced.push(live.as_folder().clone());
                        (OpKind::Replace, live.as_folder().clone())
                    }
                    AllowedOp::Remove { live } => {
                        summary.removed.push(live.as_folder().clone());
                        (OpKind::Remove, live.as_folder().clone())
                    }
                };
                PlannedOp {
                    op: kind,
                    folder,
                    addon: addon.to_owned(),
                }
            })
            .collect()
    }

    /// The swap's view of the allowed ops, with old digests from the files index.
    fn swap_ops(&self, allowed: &[AllowedOp]) -> Vec<SwapOp> {
        let old = |live: &MutableFolderName| -> Option<TreeDigest> {
            self.index?
                .folders
                .get(live.key())
                .map(crate::state::files_index::FolderIndex::digest)
        };
        allowed
            .iter()
            .map(|op| match op {
                AllowedOp::Add { name } => SwapOp::Add { name: name.clone() },
                AllowedOp::Replace { name, live, .. } => SwapOp::Replace {
                    name: name.clone(),
                    live: live.clone(),
                    old_tree: old(live),
                },
                AllowedOp::Remove { live } => SwapOp::Remove {
                    live: live.clone(),
                    old_tree: old(live),
                },
            })
            .collect()
    }

    /// Downloads, inspects and verifies one candidate of `r#ref`: `Ok(Err(reason))` when
    /// it does not load on this client, or (with a `floor`) is older than the installed
    /// build; `Err` when it cannot even be read (download, archive). A winner keeps only
    /// the folders this client loads (see [`grade`]). `name_hint` names the primary
    /// folder (see [`primary_folder`]). Under `any_flavor` the publisher's word is
    /// ignored and folders built for other clients install as out of date; what the
    /// candidate teaches the memo is still judged by the client's own rules.
    fn try_candidate(
        &self,
        r#ref: &Ref,
        candidate: &Candidate,
        name_hint: Option<&str>,
        floor: Option<u32>,
        any_flavor: bool,
        lock: Option<&str>,
    ) -> Result<std::result::Result<Winner, Refusal>> {
        let ctx = self.ctx;
        let asset = &candidate.asset.filename;
        // A locked sync installs exactly the archive its lock names: a candidate whose
        // source declares another SHA-256 is not it (and is not downloaded), and a folder
        // or a git checkout is no archive at all.
        if let Some(lock) = lock {
            match &candidate.asset.location {
                AssetLocation::LocalDir(_)
                | AssetLocation::GitCheckout { .. }
                | AssetLocation::Snapshot { .. } => {
                    return Err(lock_mismatch(r#ref, asset, lock, None, false));
                }
                _ => {}
            }
            if let Some(ExpectedHash::Sha256(declared)) = &candidate.asset.expected_hash
                && !declared.eq_ignore_ascii_case(lock)
            {
                return Err(lock_mismatch(r#ref, asset, lock, Some(declared), true));
            }
        }
        let mut downloaded = None;
        let mut canonical_url = None;
        let mut unverified = None;
        let (inspected, blob) = match &candidate.asset.location {
            AssetLocation::Url(_)
            | AssetLocation::Deferred { .. }
            | AssetLocation::WowAceTree { .. } => {
                let done = match self.download(r#ref, &candidate.release_id, &candidate.asset) {
                    Ok(done) => done,
                    // A WowAce project that needs the packager is refused by name, as
                    // one that does not load here is.
                    Err(e) if let Some(named) = wowace::packaging_refusal(&e) => {
                        return Ok(Err(Refusal::new(wowace::PACKAGING_UNSUPPORTED, named)));
                    }
                    Err(e) => {
                        return Err(match &candidate.asset.location {
                            AssetLocation::Url(url) => missing_git_rev(e, candidate, url),
                            _ => e,
                        });
                    }
                };
                // The bytes the source served (or the cache held for it) against the
                // lock, before anything is read from them.
                if let Some(lock) = lock
                    && !done.blob.sha256.eq_ignore_ascii_case(lock)
                {
                    return Err(lock_mismatch(
                        r#ref,
                        asset,
                        lock,
                        Some(&done.blob.sha256),
                        false,
                    ));
                }
                let inspected = inspect(&done.blob.path, &ctx.limits, ctx.table)?;
                let path = done.blob.path.clone();
                canonical_url = done.canonical_url;
                unverified = done.unverified;
                downloaded = Some(done.blob);
                (inspected, Some(path))
            }
            AssetLocation::LocalZip(path) => {
                // A recorded release's cached archive, reused as it is.
                if let Some(ExpectedHash::Sha256(sha)) = &candidate.asset.expected_hash {
                    unverified = self.reused_unverified(&candidate.release_id, sha);
                }
                let inspected = inspect(path, &ctx.limits, ctx.table)?;
                // The archive as inspection hashed it, against the lock.
                if let Some(lock) = lock {
                    let actual = inspected.blob_sha256.as_deref();
                    if actual.is_none_or(|a| !a.eq_ignore_ascii_case(lock)) {
                        return Err(lock_mismatch(r#ref, asset, lock, actual, false));
                    }
                }
                (inspected, Some(path.clone()))
            }
            AssetLocation::LocalDir(path) => (inspect_dir(path, &ctx.limits, ctx.table)?, None),
            AssetLocation::GitCheckout { url, rev, sha } => {
                let dir = self.checkout(&candidate.asset.filename, url, rev, sha)?;
                (inspect_dir(&dir, &ctx.limits, ctx.table)?, None)
            }
            AssetLocation::Snapshot { dir, folders } => (
                super::kept::inspect(dir, folders, &ctx.limits, ctx.table)?,
                None,
            ),
        };
        let verdicts = verify(&inspected, self.target, ctx.table)?;
        let named = r#ref.to_string();
        let item = format!("{named} on {}", self.target.id);
        ctx.progress.event(
            Phase::Verify,
            self.candidate_items,
            &item,
            Subject::on(&named, &self.target.id),
        );
        let split = partition(&verdicts);
        let all: Vec<FolderName> = inspected.folders.iter().map(|f| f.name.clone()).collect();
        let primary = primary_folder(r#ref, &all, name_hint);
        // The publisher's release.json names this client for this very file.
        // A source's list (Tukui's patches) only ranks: the folders are judged strictly.
        let declared = matches!(
            candidate.rank,
            RankReason::MetadataInterface | RankReason::MetadataFlavor
        ) && candidate
            .asset
            .flavors
            .iter()
            .any(|f| f.source.is_release_json());
        let grade = primary.map_or(Grade::Refused, |p| grade(&split, declared, p));
        // The addon's own folder carries a TOC named for this client (a game or family
        // suffix of its row) at an in-range interface: the author built it for this
        // client, whatever the metadata says (Raider.IO's `_Classic` and `_Vanilla`
        // TOCs under a release.json naming mainline only).
        let range = ctx.table.family_range(self.target.family);
        let own_toc = verdicts
            .iter()
            .find(|v| Some(&v.folder) == primary)
            .is_some_and(|v| {
                matches!(v.report.verdict, Verdict::Compatible { .. })
                    && v.report
                        .loaded
                        .as_ref()
                        .is_some_and(|l| l.level != TocLevel::Plain)
                    && v.interface
                        .is_some_and(|i| range.is_some_and(|r| r.contains(i)))
            });
        // The publisher labelled this very file for other clients only.
        let against = (grade != Grade::Refused && !own_toc)
            .then(|| self.evidence_against(r#ref, candidate, &all))
            .flatten();
        // What install would do with it here, for the next checks to know.
        let wins = grade != Grade::Refused && against.is_none();
        if let Some(blob) = &downloaded {
            let verdict = verdicts.iter().find(|v| Some(&v.folder) == primary);
            self.learn(candidate, blob, unverified.is_some(), wins, verdict);
        }
        // `--any-flavor`: the publisher's word is ignored, and a folder whose TOC the
        // client reads, off its range, installs as out of date, as the client lists it.
        let mut allowed: Vec<String> = Vec::new();
        let (verdicts, split, grade, against) = if any_flavor {
            allowed.extend(against);
            let admitted: Vec<FolderVerdict> = verdicts
                .into_iter()
                .map(|mut v| {
                    if let Verdict::WrongFlavor { reason } = &v.report.verdict
                        && reason.admitted_by_any_flavor()
                    {
                        let said = self.describe(&v.folder, reason);
                        v.report.warnings.push(self.admitted_out_of_date(&said));
                        allowed.push(said);
                        v.report.verdict = Verdict::Compatible { out_of_date: true };
                    }
                    v
                })
                .collect();
            let split = partition(&admitted);
            let grade = primary.map_or(Grade::Refused, |p| {
                super::inspect::grade(&split, declared, p)
            });
            (admitted, split, grade, None)
        } else {
            (verdicts, split, grade, against)
        };
        if grade == Grade::Refused {
            let reasons: Vec<String> = verdicts
                .iter()
                .map(|v| {
                    // ubs:ignore — comparing folder names, not secrets
                    let verdict = match split.skip.iter().find(|s| s.name == v.folder) {
                        Some(skipped) => serde_json::to_value(Verdict::WrongFlavor {
                            reason: skipped.reason.clone(),
                        }),
                        None => serde_json::to_value(&v.report.verdict),
                    };
                    format!(
                        "{}: {}",
                        v.folder.as_str(),
                        verdict.map(|j| j.to_string()).unwrap_or_default()
                    )
                })
                .collect();
            // The addon's own folder when it is skipped, else the folder that refuses.
            let deciding = split
                .skip
                .iter()
                // ubs:ignore — comparing folder names, not secrets
                .find(|s| Some(&s.name) == primary)
                .or_else(|| {
                    split
                        .skip
                        .iter()
                        .find(|s| !s.reason.rules_itself_out() && !s.reason.built_for_others())
                })
                .or_else(|| split.skip.first());
            let why = deciding.map_or_else(
                || "no folder loads on this client".to_owned(),
                |s| self.describe(&s.name, &s.reason),
            );
            return Ok(Err(Refusal {
                code: "wrong_flavor",
                detail: reasons.join("; "),
                why,
                overridable: !any_flavor
                    && deciding.is_some_and(|s| s.reason.admitted_by_any_flavor()),
                wrong_flavor: true,
            }));
        }
        if let Some(evidence) = against {
            return Ok(Err(Refusal {
                code: "wrong_flavor",
                detail: evidence.clone(),
                why: evidence,
                overridable: true,
                wrong_flavor: true,
            }));
        }
        // M2-D42: an adopted build is never replaced by an older one. The fact above is
        // kept, so the next check shows the candidate blocked.
        if let Some(floor) = floor {
            let verdict = verdicts.iter().find(|v| Some(&v.folder) == primary);
            let out_of_date = verdict.is_some_and(|v| {
                matches!(v.report.verdict, Verdict::Compatible { out_of_date: true })
            });
            let below = verdict.and_then(|v| v.interface).filter(|i| *i < floor);
            if out_of_date || below.is_some() {
                let why = below.map_or_else(
                    || "it is out of date on this client".to_owned(),
                    |i| format!("its interface {i} is below the installed {floor}"),
                );
                return Ok(Err(Refusal::new("older_than_installed", why)));
            }
        }
        let mut inspected = inspected;
        inspected
            .folders
            .retain(|f| split.install.contains(&f.name));
        // Named as on every client, unless that folder is one this client skips.
        let name = primary
            .filter(|p| split.install.contains(p))
            .map_or_else(|| addon_name(r#ref, &inspected), |p| p.as_str().to_owned());
        // What the needed folders require, for the dependency rounds (M2-D7).
        let installed: Vec<FolderVerdict> = verdicts
            .iter()
            .filter(|v| split.install.contains(&v.folder))
            .cloned()
            .collect();
        let needed = match primary.filter(|p| split.install.contains(p)) {
            Some(primary) => needed_folders(primary, &installed),
            // No primary: every folder installed is the addon.
            None => installed.iter().map(|v| v.folder.clone()).collect(),
        };
        let mut requires: Vec<FolderName> = Vec::new();
        let mut unknown_condition: Vec<FolderName> = Vec::new();
        let mut optional: Vec<FolderName> = Vec::new();
        for v in installed.iter().filter(|v| needed.contains(&v.folder)) {
            for dep in &v.dependencies.required {
                if !requires.contains(dep) {
                    requires.push(dep.clone());
                }
            }
            for dep in &v.dependencies.unknown_condition {
                if !unknown_condition.contains(dep) {
                    unknown_condition.push(dep.clone());
                }
            }
            for dep in &v.dependencies.optional {
                if !optional.contains(dep) {
                    optional.push(dep.clone());
                }
            }
        }
        unknown_condition.retain(|dep| !requires.contains(dep));
        optional.retain(|dep| !requires.contains(dep) && !needed.contains(dep));
        let deps = DepFacts {
            optional,
            requires,
            unknown_condition,
            bridges: bridge_dependencies(&needed, &installed),
            out_of_date: installed
                .iter()
                .filter(|v| matches!(v.report.verdict, Verdict::Compatible { out_of_date: true }))
                .map(|v| v.folder.clone())
                .collect(),
        };
        let mut warnings: Vec<Warning> = verdicts
            .into_iter()
            .filter(|v| split.install.contains(&v.folder))
            .flat_map(|v| v.report.warnings)
            .collect();
        if grade == Grade::LeftOut {
            for left in split.skip.iter().filter(|s| s.reason.built_for_others()) {
                warnings.push(self.left_out(&name, left));
            }
        }
        if !allowed.is_empty() {
            warnings.push(Warning::new(
                WarningCode::AnyFlavor,
                format!(
                    "{name}: installed under --any-flavor on {}, although {}",
                    self.target.id,
                    allowed.join("; ")
                ),
            ));
        }
        // TLS protected the transfer and the TOCs verified, but not the source's hash.
        if let Some(reason) = unverified {
            warnings.push(Warning::new(
                WarningCode::DownloadUnverified,
                format!(
                    "{name} {}: its download was not checked: {reason}",
                    candidate.version
                ),
            ));
        }
        Ok(Ok(Winner {
            candidate: candidate.clone(),
            grade,
            loadable: Loadable {
                inspected,
                skipped: split.skip,
            },
            name,
            blob,
            canonical_url,
            warnings,
            deps,
        }))
    }

    /// A git checkout of `sha` in a fresh directory under the transaction's temp dir,
    /// created here through fsx and removed with it after the transaction. The directory
    /// is named like the asset (`<repo>-<sha>`) so a repository-root addon is named by
    /// its TOC.
    fn checkout(&self, name: &str, url: &str, rev: &str, sha: &str) -> Result<PathBuf> {
        let ctx = self.ctx;
        let Some(git) = ctx.registry.git() else {
            return Err(Error::new(
                ErrorCode::SourceDisabled,
                format!("{url} needs a git checkout, which this command does not run"),
                Suggestion::command(["omaddons", "help", "install"]),
            ));
        };
        let base = ctx.paths.cache_tmp(&ctx.tx).join("git");
        let dir = (0u32..)
            .map(|n| base.join(n.to_string()).join(name))
            .find(|d| !d.exists())
            .unwrap_or_else(|| base.join(name));
        let mut s = WriteSession::untracked(Writer::Derived, ctx.scopes, "git");
        ensure_dir_all(&mut s, &dir)?;
        git.materialize(url, rev, sha, &dir)?;
        Ok(dir)
    }

    /// Remembers what downloading `candidate` (into `blob`) taught: its hash, and whether
    /// it `loads` on this client, judged by its primary folder's `verdict`.
    fn learn(
        &self,
        candidate: &Candidate,
        blob: &BlobRef,
        unverified: bool,
        loads: bool,
        verdict: Option<&FolderVerdict>,
    ) {
        let out_of_date = verdict
            .is_some_and(|v| matches!(v.report.verdict, Verdict::Compatible { out_of_date: true }));
        let fact = CandidateFact {
            release_id: candidate.release_id.clone(),
            asset: candidate.asset.filename.clone(),
            sha256: blob.sha256.clone(),
            size: blob.size,
            verdicts: vec![VerdictFact {
                rules: self.target.rules.name.clone(),
                interface: self.target.interface,
                loads,
                out_of_date: loads && out_of_date,
                primary_interface: verdict.and_then(|v| v.interface),
                at: Timestamp::now(),
                judge: Some(self.target.judge.clone()),
            }],
            unverified,
        };
        merge_fact(&mut self.facts.borrow_mut(), fact);
    }

    /// The blob of `asset` of `release_id` (a release of `r#ref`): what this command
    /// already downloaded (or failed to: the same error again), else
    /// [`TargetPlanner::fetch_blob`], remembered for the command's later plans and
    /// targets. A remembered blob evicted since is fetched again.
    fn download(
        &self,
        r#ref: &Ref,
        release_id: &str,
        asset: &crate::model::Asset,
    ) -> Result<Downloaded> {
        let ctx = self.ctx;
        let key = (release_id.to_owned(), asset.filename.clone());
        match ctx.downloads.get(&key) {
            Some(Ok(done)) => {
                if let Some(blob) = ctx.blobs.get(ctx.scopes, &done.blob.sha256)? {
                    return Ok(Downloaded { blob, ..done });
                }
            }
            Some(Err(error)) => return Err(error),
            None => {}
        }
        let result = self.fetch_blob(r#ref, release_id, asset);
        ctx.downloads.put(key, result.clone());
        result
    }

    /// The blob of `asset` of `release_id`, in this order: the cached blob of its
    /// expected hash; the cached blob of the hash an earlier download remembered, unless
    /// the source now declares another hash or size (a fact never stands in for the
    /// blob: eviction makes facts stale); else a download, retried once on a hash
    /// mismatch. A `Deferred` location is resolved by its source right before each
    /// attempt, and a 403 or 404 is retried once after resolving again. Its `download`
    /// progress event names `r#ref` and this client.
    fn fetch_blob(
        &self,
        r#ref: &Ref,
        release_id: &str,
        asset: &crate::model::Asset,
    ) -> Result<Downloaded> {
        let ctx = self.ctx;
        let expected = asset.expected_hash.as_ref();
        // A WoWInterface file published without its MD5 is not checked.
        let unpublished = crate::sources::wowi::unpublished_md5(release_id, expected);
        // The blob cache is keyed by SHA-256: an MD5 source's fast path is its facts.
        let expected_sha = match expected {
            Some(ExpectedHash::Sha256(sha)) => Some(sha.to_ascii_lowercase()),
            Some(ExpectedHash::Md5(_)) | None => None,
        };
        let cached = |blob, unverified| Downloaded {
            blob,
            canonical_url: None,
            unverified,
        };
        if let Some(sha) = &expected_sha
            && let Some(blob) = ctx.blobs.get(ctx.scopes, sha)?
        {
            return Ok(cached(blob, None));
        }
        let remembered: Option<String> = ctx
            .cache
            .facts()
            .hash(release_id, &asset.filename)
            .filter(|&(sha, size)| {
                // ubs:ignore — comparing archive hashes, not secrets
                expected_sha.as_deref().is_none_or(|e| e == sha)
                    && asset.size.is_none_or(|declared| declared == size)
            })
            .map(|(sha, _)| sha.to_owned());
        if let Some(sha) = &remembered
            && let Some(blob) = ctx.blobs.get(ctx.scopes, sha)?
        {
            let unverified = self.reused_unverified(release_id, &blob.sha256);
            return Ok(cached(blob, unverified));
        }
        // A cached hit that declined because its blob is damaged: the download replaces
        // it, and a download that cannot (offline, or no longer served) fails as the
        // damage it is (M4-D52).
        let damaged = [&expected_sha, &remembered]
            .into_iter()
            .flatten()
            .find_map(|sha| ctx.blobs.found_damaged(sha));
        let instead = |e: Error| damaged_instead(e, damaged.as_ref());
        let mut canonical_url = None;
        let fetched = match &asset.location {
            AssetLocation::Deferred { source, key } => {
                let Some(source) = ctx.registry.get(*source) else {
                    return Err(ctx.registry.unavailable(*source, release_id));
                };
                let mut resolve = || {
                    let resolved = source.resolve_asset(key, ctx.http)?;
                    canonical_url = resolved.canonical_url;
                    Ok(DownloadTarget {
                        url: resolved.url,
                        declared: resolved.expected_hash.or_else(|| expected.cloned()),
                        from_header: resolved.hash_from_header,
                    })
                };
                ctx.blobs
                    .download_resolving(ctx.scopes, &ctx.tx, ctx.http, &mut resolve, true)
                    .map_err(instead)?
            }
            AssetLocation::Url(url) => ctx
                .blobs
                .download(ctx.scopes, &ctx.tx, ctx.http, url, expected, None)
                .map_err(instead)?,
            // Assembled at its pinned revision and packed; no hash comes from the
            // server, so the TOCs and TLS are the check, as on GitHub's no-REST path.
            AssetLocation::WowAceTree { base, revision } => {
                if ctx.registry.get(SourceId::Wowace).is_none() {
                    return Err(ctx.registry.unavailable(SourceId::Wowace, release_id));
                }
                let zip = wowace::assemble(ctx.http, base, *revision, ctx.limits.max_download)
                    .map_err(instead)?;
                let blob = ctx
                    .blobs
                    .store_stream(
                        ctx.scopes,
                        &ctx.tx,
                        std::io::Cursor::new(zip),
                        None,
                        &Storage::Cache,
                    )
                    .map_err(instead)?;
                Fetched {
                    blob,
                    unverified: None,
                }
            }
            AssetLocation::LocalZip(_)
            | AssetLocation::LocalDir(_)
            | AssetLocation::GitCheckout { .. }
            | AssetLocation::Snapshot { .. } => {
                return Err(Error::internal(format!(
                    "{release_id}: {} is not downloaded",
                    asset.filename
                )));
            }
        };
        failpoint::hit("engine.plan.downloaded").map_err(|e| fail(ctx, &e))?;
        if let Some(damaged) = &damaged {
            let short = damaged.sha256.get(..12).unwrap_or(&damaged.sha256);
            self.notes.borrow_mut().push(format!(
                "{release_id}: the cached archive {short}… did not match its name; downloaded it again"
            ));
        }
        let item = format!("{release_id} on {}", self.target.id);
        let named = r#ref.to_string();
        ctx.progress.event(
            Phase::Download,
            self.candidate_items,
            &item,
            Subject::on(&named, &self.target.id),
        );
        Ok(Downloaded {
            blob: fetched.blob,
            canonical_url,
            unverified: fetched.unverified.or(unpublished),
        })
    }

    /// Why reusing the cached archive `sha256` of `release_id` goes unchecked: its
    /// download was not checked against a published hash (the release memo says so). The
    /// cache proves only that the blob still holds the bytes that were downloaded, not
    /// that they matched a published hash, so the `unverified` reason stands.
    fn reused_unverified(&self, release_id: &str, sha256: &str) -> Option<String> {
        self.ctx
            .cache
            .facts()
            .unverified_blob(release_id, sha256)
            .then(|| {
                crate::sources::wowi::unpublished_md5(release_id, None)
                    .unwrap_or_else(|| "the cached download it reuses was never checked".to_owned())
            })
    }

    /// The damage this command found in the cached archive a reinstall or a locked
    /// install would have used: the installed record's blob for a reinstall, else the
    /// locked hash (`cached`).
    fn recorded_damage(
        &self,
        existing: Option<&AddonRecord>,
        intent: &InstallIntent,
        cached: Option<&str>,
    ) -> Option<DamagedBlob> {
        let sha = if intent.reinstall {
            existing.and_then(|e| e.blob_sha256.as_deref())
        } else {
            cached
        };
        sha.and_then(|sha| self.ctx.blobs.found_damaged(sha))
    }

    /// A reinstall that needs its source while offline: its archive is not in the blob
    /// cache. Any other error stays as it is.
    fn not_cached(&self, error: Error, wanted: &Wanted, intent: &InstallIntent) -> Error {
        // ubs:ignore — comparing error codes, not secrets
        if !intent.reinstall || error.code != ErrorCode::Offline {
            return error;
        }
        let name = self
            .record
            .addons
            .values()
            .find(|a| a.r#ref == wanted.r#ref)
            .map_or_else(|| wanted.r#ref.to_string(), |a| a.name.clone());
        // The command boundary makes it the same command online when `--offline` alone
        // kept the run offline.
        Error::new(
            ErrorCode::Offline,
            format!(
                "{name}: its archive is not in the blob cache, and getting it again needs the network"
            ),
            Suggestion::text("run without --offline and with OMADDONS_OFFLINE unset"),
        )
        .details(json!({ "ref": wanted.r#ref.to_string(), "reason": "not_cached" }))
    }

    /// Under `Unattended`, the hold of `candidate` (addon `addon`), the release settled for
    /// a request that names no version, when it has not stood the wait since this
    /// machine first saw it ([`crate::resolve::updates::auto_gate`]). `None` under
    /// `Attended`, and for a named version, a reinstall, or a local or URL install, which
    /// choose no release.
    fn too_new(
        &self,
        wanted: &Wanted,
        candidate: &crate::model::Candidate,
        intent: &InstallIntent,
        addon: &str,
    ) -> Option<Held> {
        let UpdatePolicy::Unattended { min_age, now } = self.req.policy else {
            return None;
        };
        if intent.version.is_some() || intent.reinstall || is_local(&wanted.r#ref) {
            return None;
        }
        let first_seen = self.first_seen(wanted, candidate, intent);
        match crate::resolve::updates::auto_gate(now, min_age, first_seen) {
            crate::resolve::updates::AutoGate::Take => None,
            crate::resolve::updates::AutoGate::TooNew { eligible_at } => Some(Held {
                addon: addon.to_owned(),
                r#ref: wanted.r#ref.clone(),
                release_id: candidate.release_id.clone(),
                version: candidate.version.clone(),
                revision: candidate.revision,
                reason: HeldReason::TooNew,
                eligible_at: Some(eligible_at),
            }),
        }
    }

    /// The releases an unattended run may take for `existing` while `newest` is too new
    /// (RG-82), the newest first: [`crate::resolve::updates::between`]'s that have settled.
    /// Empty under `Attended`, for a switch to another channel, whose newest is what was
    /// asked for, and while one of them or a look-back's choice is being tried.
    fn settled_releases(
        &self,
        wanted: &Wanted,
        existing: &AddonRecord,
        newest: &crate::model::Candidate,
        intent: &InstallIntent,
    ) -> Vec<crate::resolve::updates::OlderRelease> {
        use crate::resolve::updates::{AutoClock, between};
        let UpdatePolicy::Unattended { min_age, now } = self.req.policy else {
            return Vec::new();
        };
        if intent.settled || intent.looked_back.is_some() || existing.channel != wanted.channel {
            return Vec::new();
        }
        let Some(entry) = self.ctx.cache.entry(&wanted.r#ref, wanted.channel) else {
            return Vec::new();
        };
        let older = between(
            existing,
            &entry,
            newest,
            self.ctx.cache.facts(),
            self.target,
        );
        AutoClock { now, min_age }
            .settled(&older)
            .cloned()
            .collect()
    }

    /// The install of the first of `older` ([`Self::settled_releases`]) that its source
    /// still serves by its tag, that loads here, and that the gate and the skip marks let
    /// through, as they do any release an unattended run takes. `None` when none is: a
    /// release that was pulled is one its source no longer serves, and is never an error
    /// of the run's. The one error is a stuck journal's fence, which stops the run.
    fn take_settled(
        &self,
        name: Option<&str>,
        wanted: &Wanted,
        older: &[crate::resolve::updates::OlderRelease],
        intent: &InstallIntent,
    ) -> Result<Option<Box<PendingBuild>>> {
        let intent = InstallIntent {
            settled: true,
            ..intent.clone()
        };
        for release in older {
            let by_tag = Wanted {
                version: Some(release.version.clone()),
                ..wanted.clone()
            };
            let answers = self.ctx.cache.get(std::slice::from_ref(&by_tag));
            let Some(Ok(set)) = answers.get(&by_tag).map(|f| f.set.clone()) else {
                continue;
            };
            let source = CandidateSource {
                file: None,
                local: None,
                set: Some(Ok(set)),
                cached: None,
                lock: None,
            };
            // What trying it holds is not this run's news: the newest, which waits, is.
            let held = self.held.borrow().len();
            let tried = self.prepare_install(name, wanted, source, &intent);
            self.held.borrow_mut().truncate(held);
            match tried {
                Ok(Prepared::Build(build)) => return Ok(Some(build)),
                Err(error) if error.fenced.is_some() => return Err(error),
                Ok(Prepared::Done(_)) | Err(_) => {}
            }
        }
        Ok(None)
    }

    /// When this machine first saw `candidate`'s release (design 7.6.1): its memo
    /// entry's sighting; for a release a look-back found, when that look-back was made.
    /// `None`, which the gate takes as first seen now, when nothing remembers it, or when
    /// this run downloaded its archive with bytes other than those the memo knew for it
    /// (content replaced under its tag, RG-50).
    fn first_seen(
        &self,
        wanted: &Wanted,
        candidate: &crate::model::Candidate,
        intent: &InstallIntent,
    ) -> Option<Timestamp> {
        let replaced = self.facts.borrow().iter().any(|fact| {
            fact.release_id == candidate.release_id
                && fact.asset == candidate.asset.filename
                && self
                    .ctx
                    .cache
                    .facts()
                    .hash(&fact.release_id, &fact.asset)
                    .is_some_and(|(known, _)| known != fact.sha256)
        });
        if replaced {
            return None;
        }
        let key = ReleaseKey::of_candidate(candidate)?;
        self.ctx
            .cache
            .entry(&wanted.r#ref, wanted.channel)
            .and_then(|entry| crate::state::memo::first_seen(&entry, &key))
            .or_else(|| {
                let looked = intent.looked_back.as_ref()?;
                self.ctx
                    .cache
                    .remembered_look_back(
                        &wanted.r#ref,
                        wanted.channel,
                        self.target.family,
                        &looked.newest,
                    )
                    .map(|(_, at)| at)
            })
    }

    /// A GitHub look-back for this client, from `newest` (a tag), on any channel: the
    /// feed on stable, the REST listing on beta and alpha. Only on a client a
    /// `release.json` can name. `info` asks the same ([`ReleaseCache::client_look_back`]).
    fn look_back(&self, wanted: &Wanted, newest: &str) -> Option<Result<crate::sources::LookBack>> {
        let family = self.target.family;
        let range = self.ctx.table.family_range(family);
        self.ctx
            .cache
            .client_look_back(wanted, newest, family, range)
    }

    /// The second pass of a look-back: `found`, older than `newest`, installs unless the
    /// installed release is it or newer, by `order` (the feed's tags, newest first) or
    /// else by dotted version, or the two cannot be ordered at all: a look-back never
    /// downgrades ([`crate::resolve::updates::older_than_found`]).
    #[expect(
        clippy::too_many_arguments,
        reason = "what the look-back found, with the request of the first pass"
    )]
    fn install_looked_back(
        &self,
        name: Option<&str>,
        wanted: &Wanted,
        existing: Option<&AddonRecord>,
        found: ReleaseSet,
        order: &[String],
        newest: &str,
        intent: &InstallIntent,
    ) -> Result<Prepared> {
        let release = found.releases.first();
        let found_tag = release.and_then(|r| tag_of(wanted, &r.release_id));
        let published = release.and_then(|r| r.published_at);
        if let Some(existing) = existing {
            let installed = existing
                .release_id
                .as_deref()
                .and_then(|id| tag_of(wanted, id));
            let older =
                installed
                    .as_deref()
                    .zip(found_tag.as_deref())
                    .is_some_and(|(installed, found)| {
                        crate::resolve::updates::older_than_found(order, installed, found)
                    });
            if !older {
                return self
                    .current(existing, intent, Vec::new())
                    .map(Prepared::Done);
            }
        }
        let intent = InstallIntent {
            looked_back: Some(LookedBack {
                newest: newest.to_owned(),
                published,
            }),
            ..intent.clone()
        };
        let source = CandidateSource {
            file: None,
            local: None,
            set: Some(Ok(found)),
            cached: None,
            // A look-back answers only an install that names no version, which no lock is.
            lock: None,
        };
        self.prepare_install(name, wanted, source, &intent)
    }

    /// `error` with the `--any-flavor` retry among its alternatives when the setting would
    /// lift the refusal (`overridable`): never its fix, which an agent may run unread.
    fn offer_any_flavor(&self, error: Error, wanted: &Wanted, overridable: bool) -> Error {
        if !overridable {
            return error;
        }
        error.alternative(Suggestion::command([
            "omaddons".to_owned(),
            "install".to_owned(),
            wanted.r#ref.to_string(),
            "-t".to_owned(),
            self.target.id.clone(),
            "--any-flavor".to_owned(),
        ]))
    }

    /// Why a candidate below the client's interface `floor` never loads, for refusals.
    fn floor_note(&self, floor: u32) -> String {
        format!(
            "{} never loads an addon whose interface is below {floor}, whatever the player enables",
            self.target.id
        )
    }

    /// The publisher's word that `candidate` was built for other clients only, in words:
    /// its `release.json` entries name no client of this family (said only on a client a
    /// `release.json` can name), else its file name's evidence ([`evidence_hints`],
    /// without the words of the archive's `folders` or the repository's name) names only
    /// other clients. A source's own list (Tukui's patches) is never evidence, and a file
    /// name only where the source gives it meaning (a GitHub asset's).
    fn evidence_against(
        &self,
        r#ref: &Ref,
        candidate: &Candidate,
        folders: &[FolderName],
    ) -> Option<String> {
        let asset = &candidate.asset;
        let family = self.target.family;
        let listed: Vec<_> = asset
            .flavors
            .iter()
            .filter(|f| f.source.is_release_json())
            .collect();
        if !listed.is_empty() {
            family.release_flavor()?;
            let range = self.ctx.table.family_range(family);
            if listed.iter().any(|f| declares_client(f, family, range)) {
                return None;
            }
            let mut flavors: Vec<&str> = Vec::new();
            for f in &listed {
                if !flavors.contains(&f.flavor.as_str()) {
                    flavors.push(&f.flavor);
                }
            }
            return Some(format!(
                "release.json lists {} for {} only",
                asset.filename,
                flavors.join(", ")
            ));
        }
        if asset.name_flavors.is_empty() {
            return None;
        }
        let mut own: Vec<&str> = folders.iter().map(FolderName::as_str).collect();
        if let Ref::GitHub { repo, .. } = r#ref {
            own.push(repo);
        }
        let hints = evidence_hints(&asset.filename, &own);
        if name_evidence(&hints, family) != NameEvidence::Against {
            return None;
        }
        let named: Vec<&str> = hints.iter().map(|h| hint_label(*h)).collect();
        Some(format!(
            "its file name {} names {} only",
            asset.filename,
            named.join(", ")
        ))
    }

    /// One folder's verdict on this client, in words.
    fn describe(&self, folder: &FolderName, reason: &WrongFlavorReason) -> String {
        let f = folder.as_str();
        match reason {
            WrongFlavorReason::GameTypeExcluded => {
                format!("{f} is gated to other game types (AllowLoadGameType, ExcludeLoadGameType)")
            }
            WrongFlavorReason::NoInterface => {
                format!(
                    "{} TOC has no Interface this client reads",
                    crate::output::possessive(f)
                )
            }
            WrongFlavorReason::InterfaceNotInFamily { interfaces, .. } => format!(
                "{f} lists only {} ({})",
                interface_list(interfaces),
                self.families_of(interfaces)
            ),
            WrongFlavorReason::BelowClientFloor { interfaces, floor } => format!(
                "{f} targets {}, and {}",
                interface_list(interfaces),
                self.floor_note(*floor)
            ),
            WrongFlavorReason::TargetInterfaceUnknown => {
                format!("{f} cannot be judged: this client's interface is unknown")
            }
            WrongFlavorReason::NoLoadableToc => format!("{f} has no TOC this client loads"),
            WrongFlavorReason::DependencySkipped { folder: needed } => format!(
                "{f} requires {}, which this client does not load",
                needed.as_str()
            ),
        }
    }

    /// The families whose range holds `interfaces`, by name, each once.
    fn families_of(&self, interfaces: &[u32]) -> String {
        let mut names: Vec<&str> = Vec::new();
        for i in interfaces {
            let family = Family::ALL.into_iter().find(|f| {
                self.ctx
                    .table
                    .family_range(*f)
                    .is_some_and(|r| r.contains(*i))
            });
            let name = family.map_or("no known client", Family::as_str);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names.join(", ")
    }

    /// The `out_of_date` warning of a folder `--any-flavor` installs anyway (`said`: its
    /// verdict in words), as the client lists it.
    fn admitted_out_of_date(&self, said: &str) -> Warning {
        Warning::new(
            WarningCode::OutOfDate,
            format!(
                "{said}: installed under --any-flavor; {} lists it as out of date and loads it only with out-of-date addons enabled",
                self.target.id
            ),
        )
        .with_fix(Suggestion::text(
            "update the addon, or enable \"Load out of date AddOns\" in the client",
        ))
    }

    /// The `folder_left_out` warning for `left`, a folder of `addon` built for other
    /// clients only, which the install leaves out.
    fn left_out(&self, addon: &str, left: &SkippedFolder) -> Warning {
        let tail = match left.reason {
            WrongFlavorReason::InterfaceNotInFamily { .. } => {
                format!(" ({} would list it as out of date)", self.target.id)
            }
            _ => String::new(),
        };
        Warning::new(
            WarningCode::FolderLeftOut,
            format!(
                "{addon}: {}, built for other clients, so it is left out{tail}",
                self.describe(&left.name, &left.reason)
            ),
        )
    }

    /// The refusal of `wanted` on this client, with what was `tried` and `why` none of it
    /// loads. Its fix is prose, unless `wanted` is one build of a catalog name with a
    /// build per client family and another build is this client's (omad-8c50i.58): then
    /// the fix installs that build, the one `install <name>` picks here. `info` on the
    /// asked ref stays its first alternative.
    fn no_release(&self, wanted: &Wanted, tried: &[Value], why: &str) -> Error {
        Error::new(
            ErrorCode::NoCompatibleRelease,
            format!(
                "{}: {why} ({} on {})",
                wanted.r#ref,
                self.target.id,
                family_name(self.target)
            ),
            no_release_fix(self.ctx.catalog, &wanted.r#ref, self.target),
        )
        // What the addon says it supports, read-only.
        .alternative(Suggestion::command([
            "omaddons".to_owned(),
            "info".to_owned(),
            wanted.r#ref.to_string(),
            "-t".to_owned(),
            self.target.id.clone(),
        ]))
        .details(
            json!({ "ref": wanted.r#ref.to_string(), "target": self.target.id, "tried": tried }),
        )
    }
}

/// The fix of a `no_compatible_release` refusal of `wanted` on `target`. Prose, unless
/// `wanted` is one build of a catalog name with a build per client family and another
/// build is this client's (omad-8c50i.58): then the command that installs that build,
/// the one `install <name>` picks there. A client no build covers, a build asked for on
/// its own client and every other ref keep the prose.
fn no_release_fix(catalog: &Catalog, wanted: &Ref, target: &Target) -> Suggestion {
    let own_build = catalog
        .build_for(wanted, target.family)
        .filter(|entry| &entry.r#ref != wanted);
    match own_build {
        Some(entry) => Suggestion::command([
            "omaddons".to_owned(),
            "install".to_owned(),
            entry.r#ref.to_string(),
            "-t".to_owned(),
            target.id.clone(),
        ]),
        None => Suggestion::text(
            "check that the addon supports this client, or pin another release with --version",
        ),
    }
}

/// Refuses a client with two spellings of `Interface` or of `Interface/AddOns` that
/// differ only in case: Wine resolves names ignoring case, so the game reads one of
/// them and an addon installed into the other may never load.
pub(super) fn one_addons_dir(client: &ClientPaths) -> Result<()> {
    let variants = client.addons_case_variants();
    if variants.len() < 2 {
        return Ok(());
    }
    let listed: Vec<String> = variants.iter().map(|p| p.display().to_string()).collect();
    Err(Error::new(
        ErrorCode::CaseCollision,
        format!(
            "{} differ only in case; the game reads only one of them, so omaddons installs into neither",
            listed.join(" and ")
        ),
        Suggestion::text(
            "move everything into one Interface/AddOns folder and delete the other spelling, then retry",
        ),
    )
    .details(json!({ "paths": listed })))
}

fn reason_text(reason: EmptyReason) -> &'static str {
    match reason {
        EmptyReason::NoEligibleRelease => "no release on this channel",
        EmptyReason::NoAssets => "the release has no installable archive",
        EmptyReason::PinnedVersionNotFound => "no such release",
    }
}

/// A git ref fetched as a tag by name (its commits feed did not serve the rev) whose
/// codeload archive is a 404: the rev names nothing there, or the repository is private.
/// Any other download error is returned as it is.
fn missing_git_rev(err: Error, candidate: &Candidate, url: &str) -> Error {
    let by_name = url
        .strip_prefix("https://codeload.github.com/")
        .and_then(|rest| rest.split_once("/zip/refs/tags/"));
    let Some((_, tag)) = by_name else {
        return err;
    };
    if err.code != ErrorCode::HttpStatus
        || err.details.get("status").and_then(Value::as_u64) != Some(404)
        || !candidate.release_id.starts_with("git:")
    {
        return err;
    }
    let repo = candidate
        .release_id
        .trim_start_matches("git:")
        .rsplit_once('@')
        .map_or("", |(repo, _)| repo);
    let rev = crate::sources::github::percent_unescape(tag);
    Error::new(
        ErrorCode::NotFound,
        format!(
            "{repo} has no branch, tag or commit named {rev}, or it is private (private repositories are not supported)"
        ),
        Suggestion::text("check the name after #, or give a commit sha"),
    )
    .details(json!({ "repository": repo, "rev": rev }))
}

/// The tag of a GitHub `release_id` (`gh:o/r@<tag>`) of `wanted`'s ref. An id keeps the
/// spelling of whichever request fetched it, while the run's cache and the release memo
/// are shared by identity (a GitHub owner and repo read in any case): the ref spelled
/// another way is the same ref, as [`crate::resolve::updates::same_release`] reads it.
fn tag_of(wanted: &Wanted, release_id: &str) -> Option<String> {
    if let Some(tag) = release_id.strip_prefix(&format!("{}@", wanted.r#ref)) {
        return Some(tag.to_owned());
    }
    // No GitHub owner or repository holds an `@`: the first one ends the ref.
    let (spelled, tag) = release_id.split_once('@')?;
    spelled
        .parse::<Ref>()
        .is_ok_and(|r| r.identity() == wanted.r#ref.identity())
        .then(|| tag.to_owned())
}

/// `interface 120105`, or `interfaces 11509, 16001`.
fn interface_list(interfaces: &[u32]) -> String {
    let listed: Vec<String> = interfaces.iter().map(u32::to_string).collect();
    match listed.len() {
        1 => format!("interface {}", listed.join("")),
        _ => format!("interfaces {}", listed.join(", ")),
    }
}

/// A file-name flavor hint as messages name it: the family, or the legacy version.
const fn hint_label(hint: FlavorHint) -> &'static str {
    match hint {
        FlavorHint::Mainline => "mainline",
        FlavorHint::Classic => "vanilla",
        FlavorHint::Bcc => "tbc",
        FlavorHint::Wrath => "wrath",
        FlavorHint::Cata => "cata",
        FlavorHint::Mists => "mists",
        FlavorHint::Titan => "titan",
        FlavorHint::Forever => "forever",
        FlavorHint::ClassicAny => "classic",
        FlavorHint::VanillaLegacy => "1.12",
        FlavorHint::TbcLegacy => "2.4.3",
        FlavorHint::WrathLegacy => "3.3.5",
        FlavorHint::CataLegacy => "4.3.4",
        FlavorHint::MistsLegacy => "5.4.8",
    }
}

fn family_name(target: &Target) -> String {
    serde_json::to_value(target.family)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The version that asks a source for `installed`'s release exactly: its tag, a git
/// ref's revision (from its `release_id`), and nothing for a URL or a local path, whose
/// one release is the archive itself.
fn exact_version(installed: &AddonRecord) -> Option<String> {
    match &installed.r#ref {
        Ref::Url { .. } | Ref::File { .. } => None,
        Ref::Git { .. } => installed
            .release_id
            .as_deref()
            .and_then(|id| id.rsplit_once('@'))
            .map(|(_, rev)| rev.to_owned()),
        _ => Some(installed.version.clone()),
    }
}

/// The cached archive of a recorded release as an install candidate, carrying that
/// release's identity (`release_id`, `version`) rather than a local file's: `None` when
/// the blob `sha256` is not in the cache, or no longer hashes to it (`BlobCache::get`
/// verifies it, and records the damage). Its rank is not recorded, so it is
/// `Unannotated`. Reinstalls use it, and `sync --locked` will.
/// `revision` is the release's source revision, which the archive was built at.
pub fn local_blob_candidate(
    blobs: &BlobCache,
    scopes: &ScopeTable,
    release_id: &str,
    version: &str,
    channel: Channel,
    sha256: &str,
    revision: Option<u32>,
) -> Option<Candidate> {
    let blob = blobs.get(scopes, sha256).ok().flatten()?;
    let size = blob.size;
    Some(Candidate {
        release_id: release_id.to_owned(),
        version: version.to_owned(),
        channel,
        asset: crate::model::Asset {
            filename: format!("{}.zip", blob.sha256),
            location: AssetLocation::LocalZip(blob.path),
            size: Some(size),
            expected_hash: Some(ExpectedHash::Sha256(blob.sha256)),
            flavors: Vec::new(),
            name_flavors: Vec::new(),
            nolib: false,
        },
        rank: crate::model::RankReason::Unannotated,
        revision,
    })
}

/// Whether the exact files of a release an addon had installed can be had again
/// (design 7.4.1, decision RG-D12): going back means the same files, never the same
/// label, since tags move and assets are replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restorable {
    /// The archive it was installed from is still in the blob cache and hashes to its
    /// name. Works offline, whatever the source.
    Cached,
    /// Its source can be asked for that release, and the witness can hold the answer to
    /// the same files: an archive hash to verify against, a WowAce revision, or a git
    /// commit. A prediction: the fetch is held to the witness and may still answer
    /// `hash_mismatch` if the source now serves other bytes.
    Fetchable,
    /// The snapshot of the transaction that replaced it still holds its folders, as they
    /// were installed ([`super::kept`]). Works offline.
    Snapshot,
    /// None of these.
    No,
}

impl Restorable {
    /// Whether there is a way back to those files.
    pub fn can(self) -> bool {
        self != Self::No
    }
}

/// Whether `prior`, a release the addon whose ref is now `r` had installed, can be had
/// again exactly. Reads only: it asks no source and writes nothing (not even the blob
/// index's use time, unlike [`BlobCache::get`]). `kept` answers whether the snapshot of
/// the transaction that replaced it holds it whole ([`super::kept::kept`]), and is asked
/// only when nothing else has it.
///
/// - `Cached` when its recorded archive hash names a cached blob that still hashes to it.
/// - `Fetchable` when its key names which release to ask for, from a source of `r`'s
///   kind (an addon re-pointed to another kind of source has no way back to it here),
///   and the source's [`OlderReleases`] can be held to the witness: GitHub by the
///   archive hash, WowAce by the recorded revision or the hash, git by a full commit.
/// - `Snapshot` when its key names a release from a source of `r`'s kind, and `kept`:
///   WoWInterface and Tukui serve only their current file, and a transition recorded
///   before witnesses has none to hold a source to.
/// - `No` otherwise: the snapshot is gone or changed too, or the release has no key
///   (`url:` and `file:`, whose addons have no versions).
///
/// [`OlderReleases`]: crate::sources::OlderReleases
pub fn restorable(
    r: &Ref,
    prior: &InstalledRelease,
    blobs: &BlobCache,
    kept: impl FnOnce() -> bool,
) -> Restorable {
    use crate::sources::OlderReleases;
    let witness = &prior.witness;
    let hash = witness.blob_sha256.as_deref().filter(|h| is_sha256(h));
    if hash.is_some_and(|h| blobs.holds(h)) {
        return Restorable::Cached;
    }
    let source = SourceId::of(r);
    let Some(key) = prior.release.as_ref().filter(|key| {
        key.source
            .parse::<Ref>()
            .is_ok_and(|from| SourceId::of(&from) == source)
    }) else {
        return Restorable::No;
    };
    let held = match source.older_releases() {
        OlderReleases::ByTag => hash.is_some(),
        OlderReleases::ByRevision => key.revision.is_some() || hash.is_some(),
        OlderReleases::ByCommit => witness.commit.is_some(),
        OlderReleases::No => false,
    };
    if held {
        Restorable::Fetchable
    } else if kept() {
        Restorable::Snapshot
    } else {
        Restorable::No
    }
}

/// `--file <zip>`: the archive itself, as the only candidate of the ref.
fn file_candidate(file: &std::path::Path, wanted: &Wanted) -> Candidate {
    let location = if file.is_dir() {
        AssetLocation::LocalDir(file.to_path_buf())
    } else {
        AssetLocation::LocalZip(file.to_path_buf())
    };
    // Without --version the TOC's ## Version fills it in once the archive is inspected.
    let version = wanted.version.clone().unwrap_or_default();
    Candidate {
        // A zip is identified by its content and a directory by its listing, so an
        // unchanged one is current and a changed one an update.
        release_id: format!("{}@{}", wanted.r#ref, local_identity(file)),
        version,
        channel: wanted.channel,
        asset: crate::model::Asset {
            filename: file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            location,
            size: None,
            expected_hash: None,
            flavors: Vec::new(),
            name_flavors: Vec::new(),
            nolib: false,
        },
        rank: crate::model::RankReason::Unannotated,
        revision: None,
    }
}

/// The `## Version` of the addon's own folder (named like it, else the first), as the
/// client would load its TOC.
fn toc_version(
    inspected: &Inspected,
    addon: &str,
    rules: &crate::rules::ClientRules,
) -> Option<String> {
    let folder = inspected
        .folders
        .iter()
        .find(|f| f.name.as_str().eq_ignore_ascii_case(addon))
        .or_else(|| inspected.folders.first())?;
    loaded_toc(&folder.view(), rules)
        .ok()
        .flatten()
        .and_then(|loaded| loaded.toc.version)
        .filter(|v| !v.trim().is_empty())
}

/// `sha256:<hex>` of a local zip; `listing:<hash>` of a directory, as a `file:`
/// directory ref is identified (M4-D19), so two previews of an unchanged one agree; a
/// fresh `dir:<ulid>` for anything else, which fails inspection before its id can reach
/// a record or a token.
fn local_identity(file: &std::path::Path) -> String {
    use sha2::{Digest, Sha256};
    if file.is_dir() {
        return format!("listing:{}", crate::sources::local::listing_hash(file));
    }
    let hashed = std::fs::read(file)
        .ok()
        .filter(|_| file.is_file())
        .map(|bytes| {
            Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        });
    match hashed {
        Some(hex) => format!("sha256:{hex}"),
        None => format!("dir:{}", ulid::Ulid::generate()),
    }
}

/// A new addon's name: its [`primary_folder`], else the ref.
pub fn addon_name(r#ref: &Ref, inspected: &Inspected) -> String {
    let folders: Vec<FolderName> = inspected.folders.iter().map(|f| f.name.clone()).collect();
    primary_folder(r#ref, &folders, None)
        .map_or_else(|| r#ref.to_string(), |f| f.as_str().to_owned())
}

/// The folder an archive is the addon of: the folder named like `name_hint` (a catalog
/// name, a WoWInterface `UIName` or a Tukui slug; normalised), else the folder named
/// like the repository, else the folder its names point at ([`primary_by_shape`]).
pub fn primary_folder<'a>(
    r#ref: &Ref,
    folders: &'a [FolderName],
    name_hint: Option<&str>,
) -> Option<&'a FolderName> {
    if let Some(hint) = name_hint.map(crate::resolve::deps::normalized)
        && let Some(named) = folders
            .iter()
            .find(|f| crate::resolve::deps::normalized(f.as_str()) == hint)
    {
        return Some(named);
    }
    if let Ref::GitHub { repo, .. } = r#ref
        && let Some(same) = folders
            .iter()
            .find(|f| f.as_str().eq_ignore_ascii_case(repo))
    {
        return Some(same);
    }
    primary_by_shape(folders)
}

/// The primary folder by the folders' names alone (no ref, no hint): the folder the
/// others extend (`WeakAuras` for `WeakAurasOptions`), unless it is a module beside the
/// one core folder (`DBM-Test`, extended by `DBM-Test-WarWithin`, beside `DBM-Core`),
/// else the one core folder (`DBM-Core` beside `DBM-GUI`), else the shortest.
pub fn primary_by_shape(folders: &[FolderName]) -> Option<&FolderName> {
    let extended = |n: &FolderName| {
        let n = n.as_str();
        folders
            .iter()
            .map(FolderName::as_str)
            .filter(|o| {
                o.len() > n.len() && o.to_ascii_lowercase().starts_with(&n.to_ascii_lowercase())
            })
            .count()
    };
    let mut ranked: Vec<&FolderName> = folders.iter().collect();
    ranked.sort_by(|a, b| {
        extended(b)
            .cmp(&extended(a))
            .then(a.as_str().len().cmp(&b.as_str().len()))
            .then(a.as_str().cmp(b.as_str()))
    });
    let core = |n: &&FolderName| {
        let n = n.as_str().to_ascii_lowercase();
        n.ends_with("-core") || n.ends_with("_core")
    };
    // `DBM-Test` shares `DBM-Core`'s stem; `BigWigs` is the stem `BigWigs_Core` extends.
    let beside = |top: &FolderName, core: &FolderName| {
        let (top, core) = (
            top.as_str().to_ascii_lowercase(),
            core.as_str().to_ascii_lowercase(),
        );
        let stem = core
            .strip_suffix("-core")
            .or_else(|| core.strip_suffix("_core"))
            .unwrap_or(&core);
        top.strip_prefix(stem)
            .is_some_and(|rest| rest.starts_with(['-', '_']))
    };
    let top = ranked.first().copied();
    if let Some(top) = top
        && let [only] = folders.iter().filter(core).collect::<Vec<_>>().as_slice()
        && (extended(top) == 0 || beside(top, only))
    {
        return Some(only);
    }
    top
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record's `left_out` names each reason by its wire tag. The tags that make
    /// `--any-flavor` on an installed release an install (omad-u3fw9) are those of the
    /// reasons the judge admits under the setting, and no other.
    #[test]
    fn the_left_out_reasons_the_setting_admits_are_the_ones_the_judge_admits() {
        let folder = FolderName::new("Foo").unwrap();
        let reasons = [
            WrongFlavorReason::GameTypeExcluded,
            WrongFlavorReason::NoInterface,
            WrongFlavorReason::InterfaceNotInFamily {
                interfaces: vec![120_105],
                family: crate::rules::Family::Mists,
            },
            WrongFlavorReason::BelowClientFloor {
                interfaces: vec![110_207],
                floor: 120_000,
            },
            WrongFlavorReason::TargetInterfaceUnknown,
            WrongFlavorReason::NoLoadableToc,
            WrongFlavorReason::DependencySkipped {
                folder: folder.clone(),
            },
        ];
        let foo = || installed("v1", false, Channel::Stable, AddonReason::Explicit);
        let mut admitted = 0;
        for reason in reasons {
            let left = SkippedFolder {
                name: folder.clone(),
                reason: reason.clone(),
            }
            .left_out();
            let record = AddonRecord {
                left_out: vec![left.clone()],
                ..foo()
            };
            assert_eq!(
                left_out_admissible(&record),
                reason.admitted_by_any_flavor(),
                "{}",
                left.reason
            );
            admitted += usize::from(reason.admitted_by_any_flavor());
        }
        assert_eq!(admitted, ADMITTED_BY_ANY_FLAVOR.len());
        assert!(!left_out_admissible(&foo()), "nothing left out");
    }

    /// omad-8c50i.58: a refused build of a catalog name with a build per client family
    /// names this client's own build as its fix; every other refusal keeps the prose.
    #[test]
    fn a_refused_catalog_build_names_the_clients_own_build_as_its_fix() {
        const MODERN: &str = "wowace:bug-grabber";
        const R152: &str = "wowace:bug-grabber#r152";
        const R43: &str = "wowace:bug-grabber#r43:tmp/trunk/!BugGrabber";
        let catalog = Catalog::builtin().unwrap();
        // (case, the ref asked for, the client's id and family, the build its fix installs)
        let cases: [(&str, &str, &str, Family, Option<&str>); 8] = [
            (
                "modern_on_wrath_legacy",
                MODERN,
                "wotlk",
                Family::WrathLegacy,
                Some(R152),
            ),
            (
                "modern_on_vanilla_legacy",
                MODERN,
                "vanilla",
                Family::VanillaLegacy,
                Some(R43),
            ),
            (
                "r152_on_mainline",
                R152,
                "retail",
                Family::Mainline,
                Some(MODERN),
            ),
            (
                "r152_on_tbc_legacy",
                R152,
                "tbc",
                Family::TbcLegacy,
                Some("wowace:bug-grabber#r130"),
            ),
            (
                "r152_on_its_own_client",
                R152,
                "wotlk",
                Family::WrathLegacy,
                None,
            ),
            (
                "modern_on_a_client_no_build_covers",
                MODERN,
                "cata",
                Family::CataLegacy,
                None,
            ),
            (
                "a_catalog_ref_without_variants",
                "gh:WeakAuras/WeakAuras2",
                "wotlk",
                Family::WrathLegacy,
                None,
            ),
            (
                "a_ref_the_catalog_does_not_know",
                "gh:o/qux",
                "wotlk",
                Family::WrathLegacy,
                None,
            ),
        ];
        for (case, asked, id, family, own) in cases {
            let mut target = crate::engine::testing::target(std::path::Path::new("/c/client"));
            target.id = id.to_owned();
            target.family = family;
            let fix = no_release_fix(&catalog, &asked.parse().unwrap(), &target);
            let argv = fix.argv().map(<[String]>::to_vec);
            let expected = own.map(|own| {
                ["omaddons", "install", own, "-t", id]
                    .map(str::to_owned)
                    .to_vec()
            });
            assert_eq!(argv, expected, "{case}");
            if own.is_none() {
                assert_eq!(
                    fix,
                    Suggestion::text(
                        "check that the addon supports this client, or pin another release with --version"
                    ),
                    "{case}: the prose, as before"
                );
            }
        }
    }

    /// A release id keeps the spelling of the request that fetched it, and one fetch
    /// answers every client: a client whose record spells the repository in another case
    /// still reads the tag (or its look-back is skipped), another repository's id never.
    #[test]
    fn the_tag_of_a_release_id_ignores_how_its_ref_is_spelled() {
        let wanted = |r: &str| Wanted {
            r#ref: r.parse().unwrap(),
            channel: Channel::Stable,
            version: None,
        };
        let cases = [
            ("gh:Vuhdo-IO/VuhDo", "gh:Vuhdo-IO/VuhDo@v1.2", Some("v1.2")),
            ("gh:vuhdo-io/vuhdo", "gh:Vuhdo-IO/VuhDo@v1.2", Some("v1.2")),
            ("gh:Vuhdo-IO/VuhDo", "gh:vuhdo-io/vuhdo@v1.2", Some("v1.2")),
            // A tag may hold an `@` of its own.
            ("gh:o/mono", "gh:O/Mono@addon@2.0", Some("addon@2.0")),
            ("gh:o/r", "gh:o/other@v1.2", None),
            ("gh:o/r", "gh:o/r", None),
            ("gh:o/r", "not a release id@v1", None),
        ];
        for (r, id, tag) in cases {
            assert_eq!(tag_of(&wanted(r), id).as_deref(), tag, "{r} · {id}");
        }
    }

    #[test]
    fn a_cached_blob_is_the_recorded_release_while_it_hashes_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let paths = Paths::with_roots(root, root.join("c"), root.join("s"), root.join("k"));
        let scopes = ScopeTable::new(&paths, &[], None).unwrap();
        let memo = Box::leak(Box::new(crate::engine::blobs::VerifyMemo::new()));
        let blobs = BlobCache::new(&paths).with_memo(memo);
        let bytes = b"PK fake archive";
        let sha: String = {
            use sha2::{Digest, Sha256};
            Sha256::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect()
        };
        let build = || {
            local_blob_candidate(
                &blobs,
                &scopes,
                "gh:o/foo@v1",
                "v1",
                Channel::Beta,
                &sha,
                None,
            )
        };
        assert!(build().is_none(), "not cached");

        std::fs::create_dir_all(paths.blobs_dir()).unwrap();
        std::fs::write(paths.blob(&sha), bytes).unwrap();
        let candidate = build().unwrap();
        assert_eq!(
            (
                candidate.release_id.as_str(),
                candidate.version.as_str(),
                candidate.channel
            ),
            ("gh:o/foo@v1", "v1", Channel::Beta),
            "the recorded identity, not a local file's"
        );
        let local = match &candidate.asset.location {
            AssetLocation::LocalZip(path) => Some(path.clone()),
            _ => None,
        };
        assert_eq!(local, Some(paths.blob(&sha)), "the cached blob itself");
        assert_eq!(candidate.rank, crate::model::RankReason::Unannotated);

        std::fs::write(paths.blob(&sha), b"changed since").unwrap();
        assert!(build().is_none(), "a blob that no longer hashes to it");
        assert!(
            blobs.found_damaged(&sha).is_some(),
            "the cache recorded the damage"
        );
    }

    /// RG-34a: whether a prior release's exact files can be had again, from the blob
    /// cache and the recorded witness, never from the source's kind alone; and asking
    /// writes nothing (no request can be made: it is given no `Http`).
    #[test]
    fn restorable_follows_the_cache_and_the_witness() {
        use Restorable::{Cached, Fetchable, No, Snapshot};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let paths = Paths::with_roots(root, root.join("c"), root.join("s"), root.join("k"));
        let memo = Box::leak(Box::new(crate::engine::blobs::VerifyMemo::new()));
        let blobs = BlobCache::new(&paths).with_memo(memo);
        let sha_of = |bytes: &[u8]| -> String {
            use sha2::{Digest, Sha256};
            Sha256::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect()
        };
        let cached = sha_of(b"PK the archive v1 came from");
        let damaged = sha_of(b"PK an archive since overwritten");
        let evicted = sha_of(b"PK an archive evicted since");
        std::fs::create_dir_all(paths.blobs_dir()).unwrap();
        std::fs::write(paths.blob(&cached), b"PK the archive v1 came from").unwrap();
        std::fs::write(paths.blob(&damaged), b"other bytes under its name").unwrap();
        let prior = |id: &str, revision: Option<u32>, hash: Option<&str>| InstalledRelease {
            version: "v1".to_owned(),
            release: ReleaseKey::parse(id, revision),
            witness: crate::model::ArtifactWitness {
                blob_sha256: hash.map(str::to_owned),
                commit: None,
            },
        };
        // A git record's witness, as the record makes it: a commit only for a full id.
        let git = |tag: &str, hash: Option<&str>| {
            let mut record = installed("v1", false, Channel::Stable, AddonReason::Explicit);
            record.r#ref = "git:https://example.org/o/foo#main".parse().unwrap();
            record.release_id = Some(format!("git:https://example.org/o/foo#main@{tag}"));
            record.blob_sha256 = hash.map(str::to_owned);
            InstalledRelease::of(&record)
        };
        let full = "0123456789abcdef0123456789abcdef01234567";
        let r = |s: &str| -> Ref { s.parse().unwrap() };
        let cases: Vec<(&str, Ref, InstalledRelease, Restorable)> = vec![
            (
                "cached, hashing to its name",
                r("gh:o/foo"),
                prior("gh:o/foo@v1", None, Some(&cached)),
                Cached,
            ),
            (
                "cached under its name, other bytes: fetched again, held to the hash",
                r("gh:o/foo"),
                prior("gh:o/foo@v1", None, Some(&damaged)),
                Fetchable,
            ),
            (
                "evicted, a source that serves old tags, a recorded hash",
                r("gh:o/foo"),
                prior("gh:o/foo@v1", None, Some(&evicted)),
                Fetchable,
            ),
            (
                "a GitHub tag with no hash to hold it to",
                r("gh:o/foo"),
                prior("gh:o/foo@v1", None, None),
                No,
            ),
            (
                "WowAce with its revision",
                r("wowace:foo"),
                prior("wowace:foo@v1", Some(1402), None),
                Fetchable,
            ),
            (
                "WowAce with only the hash",
                r("wowace:foo"),
                prior("wowace:foo@v1", None, Some(&evicted)),
                Fetchable,
            ),
            (
                "WowAce with neither",
                r("wowace:foo"),
                prior("wowace:foo@v1", None, None),
                No,
            ),
            (
                "git at a full commit",
                r("git:https://example.org/o/foo#main"),
                git(full, None),
                Fetchable,
            ),
            (
                "git at a short id, evicted",
                r("git:https://example.org/o/foo#main"),
                git("0123456", Some(&evicted)),
                No,
            ),
            (
                "git at a short id, cached",
                r("git:https://example.org/o/foo#main"),
                git("0123456", Some(&cached)),
                Cached,
            ),
            (
                "WoWInterface serves only its current file",
                r("wowi:5108"),
                prior("wowi:5108@abc", None, Some(&evicted)),
                No,
            ),
            (
                "WoWInterface, cached",
                r("wowi:5108"),
                prior("wowi:5108@abc", None, Some(&cached)),
                Cached,
            ),
            (
                "Tukui serves only its current file",
                r("tukui:elvui"),
                prior("tukui:elvui@13.80", None, Some(&evicted)),
                No,
            ),
            (
                "a URL has no versions",
                r("url:https://example.org/foo.zip"),
                prior("url:https://example.org/foo.zip", None, Some(&evicted)),
                No,
            ),
            (
                "re-pointed: the release was another kind of source's",
                r("gh:o/foo"),
                prior("wowi:5108@abc", None, Some(&evicted)),
                No,
            ),
            (
                "a transition from before witnesses",
                r("gh:o/foo"),
                prior("gh:o/foo@v1", None, None),
                No,
            ),
            (
                "a hash that is no hash",
                r("gh:o/foo"),
                prior("gh:o/foo@v1", None, Some("aa")),
                No,
            ),
        ];
        for (why, r, prior, want) in cases {
            assert_eq!(restorable(&r, &prior, &blobs, || false), want, "{why}");
            // RG-81: a whole snapshot is the last resort, asked about only then, of a
            // release that the addon's own kind of source names.
            let asked = std::cell::Cell::new(false);
            let found = restorable(&r, &prior, &blobs, || {
                asked.set(true);
                true
            });
            let ours = prior.release.as_ref().is_some_and(|key| {
                SourceId::of(&key.source.parse::<Ref>().unwrap()) == SourceId::of(&r)
            });
            let kept = want == No && ours;
            let with_snapshot = if kept { Snapshot } else { want };
            assert_eq!((found, asked.get()), (with_snapshot, kept), "{why}, kept");
        }
        assert!(
            !paths.blobs_dir().join("index.json").exists(),
            "asking marked no blob used"
        );
        let mut left: Vec<_> = std::fs::read_dir(paths.blobs_dir())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        left.sort();
        let mut want: Vec<std::ffi::OsString> = vec![cached.clone().into(), damaged.clone().into()];
        want.sort();
        assert_eq!(left, want, "nothing written, nothing removed");
    }

    fn inspected(names: &[&str]) -> Inspected {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Repo-main");
        for name in names {
            std::fs::create_dir_all(root.join(name)).unwrap();
            std::fs::write(
                root.join(name).join(format!("{name}.toc")),
                "## Interface: 120105\n",
            )
            .unwrap();
        }
        inspect_dir(&root, &ArchiveLimits::default(), &RulesTable::builtin()).unwrap()
    }

    #[test]
    fn addon_names() {
        let wa = inspected(&[
            "WeakAurasOptions",
            "WeakAuras",
            "WeakAurasArchive",
            "WeakAurasTemplates",
        ]);
        assert_eq!(
            addon_name(&"gh:WeakAuras/WeakAuras2".parse().unwrap(), &wa),
            "WeakAuras"
        );
        let bt = inspected(&["Bartender4"]);
        assert_eq!(
            addon_name(&"gh:Nevcairiel/Bartender4".parse().unwrap(), &bt),
            "Bartender4"
        );
        let dbm = inspected(&["DBM-StatusBarTimers", "DBM-Core", "DBM-GUI"]);
        assert_eq!(
            addon_name(&"gh:DeadlyBossMods/DeadlyBossMods".parse().unwrap(), &dbm),
            "DBM-Core",
            "no folder extends another: the one core folder"
        );
        let bw = inspected(&["BigWigs_Core", "BigWigs", "BigWigs_Options"]);
        assert_eq!(
            addon_name(&"gh:o/bw".parse().unwrap(), &bw),
            "BigWigs",
            "the extended folder beats the core folder"
        );
        // WoWInterface's DBM 11.2.15 (no release.json, so no repository name to match).
        let dbm_wowi = inspected(&[
            "DBM-Affixes",
            "DBM-Brawlers",
            "DBM-Core",
            "DBM-GUI",
            "DBM-KhazAlgar",
            "DBM-Raids-WarWithin",
            "DBM-StatusBarTimers",
            "DBM-Test",
            "DBM-Test-WarWithin",
            "DBM-VPVEM",
        ]);
        assert_eq!(
            addon_name(&"wowi:8814".parse().unwrap(), &dbm_wowi),
            "DBM-Core",
            "a module family beside the core folder does not take its place"
        );
        let plain = inspected(&["Zeta", "Alpha"]);
        assert_eq!(
            addon_name(&"gh:o/pack".parse().unwrap(), &plain),
            "Zeta",
            "no core folder: the shortest, then by name"
        );
    }

    #[test]
    fn a_name_hint_names_the_primary_folder() {
        let folders = |names: &[&str]| -> Vec<FolderName> {
            names.iter().map(|n| FolderName::new(n).unwrap()).collect()
        };
        let pick = |names: &[&str], hint: Option<&str>| {
            let list = folders(names);
            primary_folder(&"wowi:1".parse().unwrap(), &list, hint).map(|f| f.as_str().to_owned())
        };
        assert_eq!(
            pick(&["BugSack", "BugSack_Extras"], Some("BugSack")),
            Some("BugSack".into())
        );
        assert_eq!(
            pick(&["Lib", "MyAddon"], None),
            Some("Lib".into()),
            "the shortest"
        );
        assert_eq!(
            pick(&["Lib", "MyAddon"], Some("My Addon")),
            Some("MyAddon".into()),
            "a hint, normalised, overrides the order"
        );
        assert_eq!(pick(&["Lib", "MyAddon"], Some("Other")), Some("Lib".into()));
    }

    fn names(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|n| (*n).to_owned()).collect()
    }

    /// An installed record of gh:o/foo at `release`.
    fn installed(
        release: &str,
        pinned: bool,
        channel: Channel,
        reason: AddonReason,
    ) -> AddonRecord {
        AddonRecord {
            r#ref: "gh:o/foo".parse().unwrap(),
            name: "Foo".into(),
            version: release.into(),
            version_confidence: VersionConfidence::Release,
            release_id: Some(format!("gh:o/foo@{release}")),
            channel,
            pinned,
            reason,
            required_by: vec!["Zed".into(), "Bar".into()],
            folders: vec![FolderName::new("Foo").unwrap()],
            state: AddonState::Degraded,
            installed_at: "2026-10-01T00:00:00Z".parse().unwrap(),
            tx_id: TxId::new(),
            blob_sha256: Some("aa".into()),
            revision: None,
            left_out: Vec::new(),
            any_flavor: false,
            skipped_releases: Vec::new(),
        }
    }

    /// `name`'s record with `reason`, required by `by`.
    fn requiring(name: &str, reason: AddonReason, by: &[&str]) -> AddonRecord {
        AddonRecord {
            r#ref: format!("gh:o/{}", name.to_ascii_lowercase())
                .parse()
                .unwrap(),
            name: name.into(),
            required_by: by.iter().map(|b| (*b).to_owned()).collect(),
            folders: vec![FolderName::new(name).unwrap()],
            ..installed("1", false, Channel::Stable, reason)
        }
    }

    #[test]
    fn bookkeeping_warns_once_per_still_required_removal_and_once_for_every_orphan() {
        use AddonReason::{Dependency, Explicit};
        let mut record = TargetRecord::empty(TargetKey::new());
        for r in [
            requiring("Little", Explicit, &[]),
            requiring("Big", Dependency, &["Little", "Plater"]),
            requiring("Lib", Dependency, &["Little"]),
            requiring("Ace", Dependency, &["little"]),
            requiring("Promoted", Explicit, &["Little"]),
            requiring("Plater", Explicit, &[]),
        ] {
            record.addons.insert(TargetRecord::addon_key(&r.name), r);
        }
        let forget = |name: &str| {
            let before = record.addons[&TargetRecord::addon_key(name)].clone();
            records_change(
                name,
                Some(before),
                None,
                vec![RecordEdit::Forget],
                RecordGuard::default(),
            )
            .unwrap()
            .work
        };
        let unrequire = |name: &str, by: &str| {
            let before = record.addons[&TargetRecord::addon_key(name)].clone();
            let edit = RecordEdit::RemoveRequiredBy(by.into());
            let after = apply_edit(Some(before.clone()), &edit, name, "retail").unwrap();
            records_change(
                name,
                Some(before),
                after,
                vec![edit],
                RecordGuard::default(),
            )
            .unwrap()
            .work
        };
        let codes = |warnings: &[Warning]| -> Vec<WarningCode> {
            warnings.iter().map(|w| w.code).collect()
        };

        // Little goes: nothing required it; Lib and Ace are left to nothing, Big keeps
        // Plater, and Promoted was asked for.
        let works = [
            forget("Little"),
            unrequire("Big", "Little"),
            unrequire("Lib", "Little"),
            unrequire("Ace", "Little"),
            unrequire("Promoted", "Little"),
        ];
        let warnings = bookkeeping_warnings(&record, &works, "retail", None);
        assert_eq!(codes(&warnings), [WarningCode::OrphanedDependency]);
        let fix = warnings[0].fix.as_ref().unwrap();
        assert_eq!(
            fix.argv().unwrap(),
            ["omaddons", "remove", "Ace", "Lib", "-t", "retail"]
        );
        assert!(
            warnings[0]
                .message
                .contains("Ace, Lib were installed as dependencies")
        );

        // Big goes while Little stays: still required by Little alone (Plater goes too).
        let tx = TxId::new();
        let works = [forget("Big"), forget("Plater")];
        let warnings = bookkeeping_warnings(&record, &works, "retail", Some(tx));
        assert_eq!(codes(&warnings), [WarningCode::StillRequired]);
        assert_eq!(
            warnings[0].message,
            "On retail, Big is required by Little, which will not load without it"
        );
        let undo = ["omaddons".to_owned(), "undo".to_owned(), tx.to_string()];
        assert_eq!(warnings[0].fix.as_ref().unwrap().argv().unwrap(), undo);
        // Planned only, the fix is text.
        let planned = bookkeeping_warnings(&record, &works, "retail", None);
        assert!(planned[0].fix.as_ref().unwrap().argv().is_none());

        // Removed with everything that requires it: nothing to say.
        let works = [forget("Big"), forget("Plater"), forget("Little")];
        assert!(bookkeeping_warnings(&record, &works, "retail", None).is_empty());
    }

    /// The same warnings from two records, as an undo raises them.
    #[test]
    fn record_changes_warn_as_bookkeeping_does() {
        use AddonReason::{Dependency, Explicit};
        let of = |records: &[AddonRecord]| {
            let mut record = TargetRecord::empty(TargetKey::new());
            for r in records {
                record
                    .addons
                    .insert(TargetRecord::addon_key(&r.name), r.clone());
            }
            record
        };
        let little = requiring("Little", Explicit, &[]);
        let other = requiring("Other", Explicit, &[]);
        let big = requiring("Big", Dependency, &["Little", "Other"]);
        let before = of(&[little.clone(), other.clone(), big.clone()]);
        let codes = |warnings: &[Warning]| -> Vec<WarningCode> {
            warnings.iter().map(|w| w.code).collect()
        };

        // Big goes with Little, while Other stays.
        let tx = TxId::new();
        let stays = of(std::slice::from_ref(&other));
        let warnings = record_change_warnings(&before, &stays, "retail", Some(tx));
        assert_eq!(codes(&warnings), [WarningCode::StillRequired]);
        assert_eq!(
            warnings[0].message,
            "On retail, Big is required by Other, which will not load without it"
        );
        let undo = ["omaddons".to_owned(), "undo".to_owned(), tx.to_string()];
        assert_eq!(warnings[0].fix.as_ref().unwrap().argv().unwrap(), undo);
        let planned = record_change_warnings(&before, &stays, "retail", None);
        assert!(planned[0].fix.as_ref().unwrap().argv().is_none());

        // Big goes with everything that requires it: nothing to say.
        assert!(record_change_warnings(&before, &of(&[]), "retail", None).is_empty());

        // Big stays, required by nothing now.
        let alone = of(&[requiring("Big", Dependency, &[])]);
        let warnings = record_change_warnings(&before, &alone, "retail", None);
        assert_eq!(codes(&warnings), [WarningCode::OrphanedDependency]);
        assert_eq!(
            warnings[0].fix.as_ref().unwrap().argv().unwrap(),
            ["omaddons", "remove", "Big", "-t", "retail"]
        );
        // Already an orphan before: not news.
        assert!(record_change_warnings(&alone, &alone, "retail", None).is_empty());
    }

    /// An owner of `Foo` installed from `r` as `release_id`, with `blob`.
    fn owned(r: &str, release_id: Option<&str>, blob: Option<&str>) -> AddonRecord {
        AddonRecord {
            r#ref: r.parse().unwrap(),
            release_id: release_id.map(str::to_owned),
            blob_sha256: blob.map(str::to_owned),
            ..requiring("Foo", AddonReason::Explicit, &[])
        }
    }

    #[test]
    fn an_idle_plan_has_no_ops_and_keeps_each_generation() {
        let tmp = tempfile::tempdir().unwrap();
        let mut retail = crate::engine::testing::target(&tmp.path().join("retail"));
        let key = TargetKey::new();
        retail.key = Some(key);
        let mut classic = crate::engine::testing::target(&tmp.path().join("classic"));
        classic.id = "classic".into();
        let plan = Plan::idle(&[(&retail, 7), (&classic, 0)], &[], Actor::Agent);
        assert!(!plan.has_ops());
        assert!(plan.failures.is_empty() && plan.witnesses.is_empty());
        let shown: Vec<(&str, Option<TargetKey>, u64)> = plan
            .targets
            .iter()
            .map(|t| (t.target.as_str(), t.key, t.generation))
            .collect();
        assert_eq!(shown, [("retail", Some(key), 7), ("classic", None, 0)]);
        assert!(plan.targets.iter().all(|t| t.changes.is_empty()
            && t.releases.is_empty()
            && t.work.is_empty()
            && !t.creates_addons_dir));
        assert_eq!(
            plan.generations,
            BTreeMap::from([(key.to_string(), 7), ("classic".to_owned(), 0)])
        );
    }

    #[test]
    fn a_deferred_location_marks_its_release() {
        let deferred = AssetLocation::Deferred {
            source: crate::sources::SourceId::Tukui,
            key: "elvui".into(),
        };
        assert_eq!(
            DeferredAsset::of(&deferred),
            Some(DeferredAsset {
                source: crate::sources::SourceId::Tukui,
                key: "elvui".into(),
            })
        );
        let direct = AssetLocation::Url("https://example.com/Foo.zip".into());
        assert_eq!(DeferredAsset::of(&direct), None);
    }

    #[test]
    fn a_directory_input_is_identified_by_its_listing() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Foo");
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join("Foo.toc"), "## Interface: 120105\n").unwrap();
        let first = local_identity(&dir);
        assert!(first.starts_with("listing:"), "unchanged: {first}");
        let again = local_identity(&dir);
        assert_eq!(first, again, "unchanged: {first} vs {again}");
        type Change = fn(&std::path::Path);
        let rows: [(&str, Change, bool); 3] = [
            (
                ".git/HEAD written",
                |dir| std::fs::write(dir.join(".git/HEAD"), "ref: main\n").unwrap(),
                false,
            ),
            (
                "file edited",
                |dir| std::fs::write(dir.join("Foo.toc"), "## Interface: 120106\n\n").unwrap(),
                true,
            ),
            (
                "file added",
                |dir| std::fs::write(dir.join("Foo.lua"), "-- foo\n").unwrap(),
                true,
            ),
        ];
        for (row, change, moves) in rows {
            let before = local_identity(&dir);
            change(&dir);
            let after = local_identity(&dir);
            assert_eq!(before != after, moves, "{row}: {before} vs {after}");
        }
        let zip = tmp.path().join("Foo.zip");
        std::fs::write(&zip, b"PK\x05\x06").unwrap();
        let zipped = local_identity(&zip);
        assert!(zipped.starts_with("sha256:"), "a zip: {zipped}");
        let missing = local_identity(&tmp.path().join("nothing"));
        assert!(missing.starts_with("dir:"), "a missing path: {missing}");
    }

    #[test]
    fn only_copies_are_what_no_source_gives_again() {
        for (case, owner, expected) in [
            ("unmanaged", None, true),
            (
                "adopted as it is",
                Some(owned("gh:o/foo", None, None)),
                true,
            ),
            (
                "a local archive",
                Some(owned("gh:o/foo", Some("gh:o/foo@sha256:ab"), None)),
                true,
            ),
            (
                "a local directory",
                Some(owned("gh:o/foo", Some("gh:o/foo@dir:ab"), None)),
                true,
            ),
            (
                "a local directory by listing",
                Some(owned("gh:o/foo", Some("gh:o/foo@listing:ab"), None)),
                true,
            ),
            (
                "a file: ref",
                Some(owned("file:/dl/Foo.zip", Some("x"), None)),
                true,
            ),
            (
                "a release with its archive",
                Some(owned("gh:o/foo", Some("gh:o/foo@1"), Some("aa"))),
                false,
            ),
            (
                "a release whose archive was evicted",
                Some(owned("gh:o/foo", Some("gh:o/foo@1"), None)),
                false,
            ),
        ] {
            assert_eq!(only_copy(owner.as_ref()), expected, "{case}");
        }
    }

    /// The folders a work replaces that an unfinished journal holds are set aside from
    /// its local changes, in any case; one it adds or removes has none to judge, and
    /// with no journal pending none is set aside (omad-9ypdx).
    #[test]
    fn a_replaced_folder_an_unfinished_journal_holds_is_set_aside() {
        let folder = |n: &str| FolderName::new(n).unwrap().into_mutable().unwrap();
        let replace = |n: &str| SwapOp::Replace {
            name: folder(n),
            live: folder(n),
            old_tree: None,
        };
        let swap = [
            replace("Foo"),
            replace("FooOptions"),
            SwapOp::Add {
                name: folder("New"),
            },
            SwapOp::Remove {
                live: folder("Old"),
                old_tree: None,
            },
        ];
        let held: BTreeSet<FolderName> = ["foo", "New", "Old"]
            .iter()
            .map(|n| FolderName::new(n).unwrap())
            .collect();
        let names = |found: Vec<FolderName>| -> Vec<String> {
            found.iter().map(|f| f.as_str().to_owned()).collect()
        };
        assert_eq!(names(replaced_among(&swap, &held)), ["Foo"]);
        assert!(replaced_among(&swap, &BTreeSet::new()).is_empty());
    }

    #[test]
    fn only_copies_skip_what_the_transaction_keeps_or_another_warning_names() {
        let dir = tempfile::tempdir().unwrap();
        let foo = dir.path().join("Foo");
        std::fs::create_dir_all(&foo).unwrap();
        std::fs::write(foo.join("Foo.toc"), "## Interface: 120105\n").unwrap();
        let inspected = inspect_dir(
            dir.path(),
            &ArchiveLimits::default(),
            &RulesTable::builtin(),
        )
        .unwrap();
        let identical = TreeDigest::compute(&foo).unwrap();
        let other = TreeDigest::from_hex_entries([("Foo.toc", 1, "00")]);
        let foo_folder = || FolderName::new("Foo").unwrap().into_mutable().unwrap();
        let work = |op: SwapOp, local: bool| AddonWork {
            addon: "Foo".into(),
            mode: WorkMode::Folders(Box::new(FolderWork {
                record: None,
                blob: None,
                inspected: Some(inspected.clone()),
                skipped: Vec::new(),
                swap: vec![op],
                transfers: Vec::new(),
                degraded: Vec::new(),
                intent: None,
                edits: Vec::new(),
                handed_over: Vec::new(),
                deps: DepFacts::default(),
                local_changes: local.then(|| LocalChanges {
                    paths: vec!["Foo/Foo.lua".into()],
                    count: 1,
                    folders: vec![FolderName::new("Foo").unwrap()],
                }),
                after_recovery: Vec::new(),
                archive_warnings: Vec::new(),
                input: None,
            })),
        };
        let replace = |indexed: Option<TreeDigest>| SwapOp::Replace {
            name: foo_folder(),
            live: foo_folder(),
            old_tree: indexed,
        };
        let mut record = TargetRecord::empty(TargetKey::new());
        let local = owned("gh:o/foo", Some("gh:o/foo@dir:ab"), None);
        record.addons.insert("foo".into(), local);
        let foo_only = |record: &TargetRecord, works: &[AddonWork]| -> Vec<String> {
            only_copies(record, works)
                .iter()
                .map(|f| f.as_str().to_owned())
                .collect()
        };
        let changed = [work(replace(Some(other)), false)];
        assert_eq!(foo_only(&record, &changed), ["Foo"]);
        let unindexed = [work(replace(None), false)];
        assert_eq!(foo_only(&record, &unindexed), ["Foo"]);
        let removed = SwapOp::Remove {
            live: foo_folder(),
            old_tree: None,
        };
        assert_eq!(foo_only(&record, &[work(removed.clone(), false)]), ["Foo"]);
        // Once, however many works move it.
        let twice = [work(removed.clone(), false), work(removed, false)];
        assert_eq!(foo_only(&record, &twice), ["Foo"]);
        // The same bytes come back: nothing is lost.
        assert!(foo_only(&record, &[work(replace(Some(identical)), false)]).is_empty());
        // Changed by hand: `local_changes_replaced` says it.
        assert!(foo_only(&record, &[work(replace(Some(other)), true)]).is_empty());
        // Added only: nothing moves.
        let added = SwapOp::Add { name: foo_folder() };
        assert!(foo_only(&record, &[work(added, false)]).is_empty());
        // A release's archive is cached: not the only copy.
        record.addons.insert(
            "foo".into(),
            owned("gh:o/foo", Some("gh:o/foo@1"), Some("aa")),
        );
        assert!(foo_only(&record, &changed).is_empty());
    }

    #[test]
    fn the_only_copy_warning_states_the_configured_retention() {
        let retention = RetentionLimits {
            tx: crate::limits::TxRetention {
                min_age: std::time::Duration::from_secs(86_400),
                keep_last: 3,
                window: std::time::Duration::from_secs(14 * 86_400),
            },
            snapshot_max_bytes: 512 << 20,
            ..RetentionLimits::default()
        };
        let twelve: Vec<FolderName> = (0..12)
            .map(|i| FolderName::new(&format!("F{i:02}")).unwrap())
            .collect();
        let tx = TxId::new();
        let w = only_copy_warning("retail", &twelve, Some(tx), &retention).unwrap();
        assert!(matches!(w.code, WarningCode::SnapshotOnlyCopy));
        assert!(
            w.message.starts_with(&format!(
                "On retail, {tx}'s snapshot holds the only copy of F00, F01,"
            )),
            "{}",
            w.message
        );
        assert!(w.message.contains("F09 and 2 more:"), "{}", w.message);
        assert!(
            w.message.ends_with(
                "(kept at least 24 hours; then pruned once 3 newer transactions on this client exist, after 14 days, or past the 512 MiB snapshot cap)"
            ),
            "{}",
            w.message
        );
        let undo = ["omaddons".to_owned(), "undo".to_owned(), tx.to_string()];
        assert_eq!(w.fix.as_ref().unwrap().argv().unwrap(), undo);
        let planned = only_copy_warning("retail", &twelve[..1], None, &retention).unwrap();
        assert!(planned.fix.as_ref().unwrap().argv().is_none());
        assert!(only_copy_warning("retail", &[], Some(tx), &retention).is_none());
        // The default limits, as README states them.
        let edited = LocalChanges {
            paths: vec!["Foo/a.lua".into()],
            count: 1,
            folders: Vec::new(),
        };
        let local = local_changes_warning("Foo", &edited, None, &RetentionLimits::default());
        assert!(
            local.message.contains(
                "until retention prunes the snapshot (kept at least 24 hours; then pruned once 10 newer transactions on this client exist, after 7 days, or past the 2 GiB snapshot cap)"
            ),
            "{}",
            local.message
        );
    }

    /// The release a request chose: what the planner's template holds.
    fn chosen() -> AddonRecord {
        let mut chosen = installed("2.0", false, Channel::Stable, AddonReason::Explicit);
        chosen.name = "FooFromArchive".into();
        chosen.required_by = Vec::new();
        chosen.state = AddonState::Ok;
        chosen.blob_sha256 = Some("bb".into());
        chosen
    }

    fn user(pin: PinIntent, channel: Channel, reason: AddonReason) -> InstallIntent {
        InstallIntent::requested(channel, false, None, pin, reason, false)
    }

    fn resolver(requester: &str) -> InstallIntent {
        let mut intent = user(PinIntent::Keep, Channel::Stable, AddonReason::Dependency);
        intent.required_by_add = names(&[requester]);
        intent
    }

    #[test]
    fn carry_over_new_addons_take_the_intent() {
        let chosen = chosen();
        for (pin, pinned) in [
            (PinIntent::Keep, false),
            (PinIntent::Pin, true),
            (PinIntent::Unpin, false),
        ] {
            let r = carry_over(
                None,
                &user(pin, Channel::Beta, AddonReason::Explicit),
                &chosen,
            );
            assert_eq!(r.pinned, pinned, "{pin:?}");
            assert_eq!(
                (r.channel, r.reason),
                (Channel::Beta, AddonReason::Explicit)
            );
            assert_eq!(
                r.name, "FooFromArchive",
                "a new addon takes the chosen name"
            );
            assert!(r.required_by.is_empty());
        }
        let r = carry_over(None, &resolver("Bar"), &chosen);
        assert_eq!(
            (r.pinned, r.channel, r.reason, r.required_by.clone()),
            (
                false,
                Channel::Stable,
                AddonReason::Dependency,
                vec!["Bar".to_owned()]
            ),
            "a new dependency is required by its requester"
        );
        // The release always comes from the chosen one.
        assert_eq!(
            (
                r.version.as_str(),
                r.release_id.as_deref(),
                r.blob_sha256.as_deref(),
                r.state
            ),
            ("2.0", Some("gh:o/foo@2.0"), Some("bb"), AddonState::Ok)
        );
    }

    #[test]
    fn carry_over_user_requests_on_installed_addons() {
        let chosen = chosen();
        for existing_pinned in [false, true] {
            let existing = installed(
                "1.0",
                existing_pinned,
                Channel::Alpha,
                AddonReason::Dependency,
            );
            for (pin, pinned) in [
                (PinIntent::Keep, existing_pinned),
                (PinIntent::Pin, true),
                (PinIntent::Unpin, false),
            ] {
                let intent = user(pin, Channel::Beta, AddonReason::Explicit);
                let r = carry_over(Some(&existing), &intent, &chosen);
                assert_eq!(r.pinned, pinned, "{existing_pinned} {pin:?}");
                assert_eq!(r.channel, Channel::Beta, "as passed");
                assert_eq!(r.reason, AddonReason::Explicit, "install promotes");
                assert_eq!(r.name, "Foo", "the record keeps its name");
                assert_eq!(r.required_by, ["Bar", "Zed"], "sorted");
                assert_eq!(
                    (r.version.as_str(), r.blob_sha256.as_deref(), r.state),
                    ("2.0", Some("bb"), AddonState::Ok)
                );
            }
        }
        // An update passes the recorded reason, which stays.
        let existing = installed("1.0", false, Channel::Alpha, AddonReason::Dependency);
        let update = user(PinIntent::Keep, Channel::Alpha, AddonReason::Dependency);
        assert!(!update.from_resolver(), "an update is a user request");
        let r = carry_over(Some(&existing), &update, &chosen);
        assert_eq!(
            (r.reason, r.channel),
            (AddonReason::Dependency, Channel::Alpha)
        );
    }

    #[test]
    fn carry_over_the_resolver_keeps_the_record() {
        let existing = installed("1.0", true, Channel::Beta, AddonReason::Explicit);
        let r = carry_over(Some(&existing), &resolver("Bar"), &chosen());
        assert_eq!(
            (r.pinned, r.channel, r.reason, r.name.as_str()),
            (true, Channel::Beta, AddonReason::Explicit, "Foo"),
            "every field as recorded"
        );
        assert_eq!(
            r.required_by,
            ["Bar", "Zed"],
            "already listed: no duplicate"
        );
        let r = carry_over(Some(&existing), &resolver("Alpha"), &chosen());
        assert_eq!(r.required_by, ["Alpha", "Bar", "Zed"]);
    }

    #[test]
    fn carry_over_required_by_adds_removes_and_deduplicates() {
        let mut existing = installed("1.0", false, Channel::Stable, AddonReason::Dependency);
        existing.required_by = vec!["Zed".into(), "Bar".into(), "Zed".into()];
        let mut intent = user(PinIntent::Keep, Channel::Stable, AddonReason::Dependency);
        let r = carry_over(Some(&existing), &intent, &chosen());
        assert_eq!(
            r.required_by,
            ["Bar", "Zed"],
            "survives an update, sorted and unique"
        );
        intent.required_by_add = names(&["Mid", "Bar"]);
        intent.required_by_remove = names(&["Zed", "Nobody"]);
        let r = carry_over(Some(&existing), &intent, &chosen());
        assert_eq!(
            r.required_by,
            ["Bar", "Mid"],
            "existing ∪ additions − removals"
        );
    }

    /// A skip mark: exact on `gh:o/foo@<tag>`, or a label mark when `tag` is `None`.
    fn skip(tag: Option<&str>, version: &str) -> SkippedRelease {
        SkippedRelease {
            release: tag.map(|t| ReleaseKey::parse(&format!("gh:o/foo@{t}"), None).unwrap()),
            version: version.into(),
            at: "2026-11-01T00:00:00Z".parse().unwrap(),
            origin: crate::model::SkipOrigin::Undo,
            tx: TxId::new(),
        }
    }

    /// RG-31: a request that names no version never lands on a skipped release, a
    /// channel switch's included; a named version, a reinstall, the resolver and a local
    /// install are not held.
    #[test]
    fn skip_holding_holds_only_a_request_without_a_version() {
        let mut existing = installed("1.0", false, Channel::Stable, AddonReason::Explicit);
        existing.skipped_releases = vec![skip(Some("2.0"), "2.0"), skip(None, "3.0")];
        let keep = user(PinIntent::Keep, Channel::Stable, AddonReason::Explicit);
        let key = |tag: &str| ReleaseKey::parse(&format!("gh:o/foo@{tag}"), None);
        let local = {
            let mut local = existing.clone();
            local.r#ref = "file:/home/me/Foo-2.0.zip".parse().unwrap();
            local
        };
        // (case, the installed record, the intent, the release chosen, held)
        let cases = [
            (
                "an update to the exact mark",
                &existing,
                keep.clone(),
                "2.0",
                true,
            ),
            (
                "an update to a labelled release",
                &existing,
                keep.clone(),
                "3.0",
                true,
            ),
            (
                "an update to an unmarked release",
                &existing,
                keep.clone(),
                "4.0",
                false,
            ),
            (
                "a channel switch to the exact mark",
                &existing,
                InstallIntent {
                    channel: Channel::Beta,
                    channel_explicit: true,
                    ..keep.clone()
                },
                "2.0",
                true,
            ),
            (
                "a named version",
                &existing,
                InstallIntent {
                    version: Some("2.0".into()),
                    ..keep.clone()
                },
                "2.0",
                false,
            ),
            (
                "a reinstall",
                &existing,
                InstallIntent {
                    reinstall: true,
                    ..keep.clone()
                },
                "2.0",
                false,
            ),
            ("the resolver", &existing, resolver("Bar"), "2.0", false),
            ("a local install", &local, keep.clone(), "2.0", false),
        ];
        for (case, installed, intent, tag, held) in cases {
            let mark = intent.skip_holding(installed, key(tag).as_ref(), tag);
            assert_eq!(mark.is_some(), held, "{case}: {mark:?}");
        }
    }

    #[test]
    fn carry_over_keeps_skip_marks_and_a_named_version_lifts_its_own() {
        let marks = vec![
            skip(Some("2.0"), "2.0"),
            skip(None, "3.0"),
            skip(Some("4.0"), "4.0"),
        ];
        let with_marks = || {
            let mut e = installed("1.0", false, Channel::Stable, AddonReason::Explicit);
            e.skipped_releases.clone_from(&marks);
            e
        };
        let keep = user(PinIntent::Keep, Channel::Stable, AddonReason::Explicit);
        let named = |version: &str| InstallIntent {
            version: Some(version.into()),
            ..keep.clone()
        };
        let at = |version: &str| {
            let mut chosen = chosen();
            chosen.version = version.into();
            chosen.release_id = Some(format!("gh:o/foo@{version}"));
            chosen.skipped_releases = vec![skip(None, "from the template")];
            chosen
        };
        // (case, existing, intent, the release installed, the marks kept, the marks lifted)
        let cases = [
            (
                "an update to another release keeps every mark",
                Some(with_marks()),
                keep.clone(),
                at("5.0"),
                marks.clone(),
                vec![],
            ),
            (
                "a named version lifts the exact mark covering it, and keeps the others",
                Some(with_marks()),
                named("2.0"),
                at("2.0"),
                vec![marks[1].clone(), marks[2].clone()],
                vec![marks[0].clone()],
            ),
            (
                "a named version lifts the label mark covering it",
                Some(with_marks()),
                named("v3.0"),
                at("v3.0"),
                vec![marks[0].clone(), marks[2].clone()],
                vec![marks[1].clone()],
            ),
            (
                "a named version that no mark covers lifts none",
                Some(with_marks()),
                named("5.0"),
                at("5.0"),
                marks.clone(),
                vec![],
            ),
            (
                "without a version, none is dropped, even at a covered release",
                Some(with_marks()),
                keep.clone(),
                at("2.0"),
                marks.clone(),
                vec![],
            ),
            (
                "the resolver's install of a dependency lifts none",
                Some(with_marks()),
                InstallIntent {
                    version: Some("2.0".into()),
                    ..resolver("Bar")
                },
                at("2.0"),
                marks.clone(),
                vec![],
            ),
            (
                "a first install has none, whatever the template holds",
                None,
                named("2.0"),
                at("2.0"),
                vec![],
                vec![],
            ),
        ];
        for (case, existing, intent, chosen, kept, lifted) in cases {
            let carried = carry_over(existing.as_ref(), &intent, &chosen);
            assert_eq!(carried.skipped_releases, kept, "{case}");
            assert_eq!(
                skips_lifted(existing.as_ref(), &intent, &carried),
                lifted,
                "{case}: skips_lifted reports what was dropped"
            );
        }
    }

    #[test]
    fn twenty_marks_survive_twenty_updates() {
        let mut record = installed("1.0", false, Channel::Stable, AddonReason::Explicit);
        for n in 0..20 {
            record
                .add_skip(skip(Some(&format!("0.{n}")), &format!("0.{n}")))
                .unwrap();
        }
        let marks = record.skipped_releases.clone();
        let update = user(PinIntent::Keep, Channel::Stable, AddonReason::Explicit);
        for n in 1..=20 {
            let mut next = chosen();
            next.version = format!("{n}.0");
            next.release_id = Some(format!("gh:o/foo@{n}.0"));
            record = carry_over(Some(&record), &update, &next);
            assert_eq!(record.skipped_releases, marks, "after update {n}");
        }
        assert_eq!(record.version, "20.0");
    }

    #[test]
    fn pin_intents_alone_keep_the_release_and_reinstall_skips_the_pinned_no_op() {
        let pinned = installed("1.0", true, Channel::Stable, AddonReason::Explicit);
        let unpinned = installed("1.0", false, Channel::Stable, AddonReason::Explicit);
        let keep = user(PinIntent::Keep, Channel::Stable, AddonReason::Explicit);
        assert!(keep.pinned_noop(&pinned) && !keep.pinned_noop(&unpinned));
        assert!(!keep.keeps_release(), "Keep looks for a newer release");

        let mut versioned = keep.clone();
        versioned.version = Some("2.0".into());
        assert!(
            !versioned.pinned_noop(&pinned),
            "a version moves a pinned addon"
        );
        let mut reinstall = keep.clone();
        reinstall.reinstall = true;
        assert!(
            !reinstall.pinned_noop(&pinned),
            "a reinstall repairs a pinned addon"
        );

        for pin in [PinIntent::Pin, PinIntent::Unpin] {
            let mut intent = user(pin, Channel::Stable, AddonReason::Explicit);
            assert!(
                intent.keeps_release(),
                "{pin:?} alone never moves the release"
            );
            assert!(!intent.pinned_noop(&pinned));
            intent.version = Some("2.0".into());
            assert!(!intent.keeps_release(), "{pin:?} with a version does");
        }
        assert!(
            resolver("Bar").keeps_release(),
            "an installed dependency satisfies"
        );
    }

    /// A record of `Foo` at 1.0, pinned or not, whose release left out a folder
    /// `--any-flavor` admits (`admits`) or nothing.
    fn left_out(pinned: bool, admits: bool) -> AddonRecord {
        let extra = SkippedFolder {
            name: FolderName::new("Foo_Extra").unwrap(),
            reason: WrongFlavorReason::InterfaceNotInFamily {
                interfaces: vec![120_105],
                family: crate::rules::Family::Mists,
            },
        };
        AddonRecord {
            left_out: admits.then(|| extra.left_out()).into_iter().collect(),
            ..installed("1.0", pinned, Channel::Stable, AddonReason::Explicit)
        }
    }

    /// `--any-flavor` asked for on an addon whose installed release left out a folder
    /// the setting admits has that release judged again (omad-u3fw9, omad-ln5j6): a
    /// request its record would settle is then settled by no record alone, and the
    /// recorded release is asked for exactly wherever a pin holds the addon at it.
    #[test]
    fn any_flavor_has_a_release_that_left_out_an_admitted_folder_judged_again() {
        let set = |pin| InstallIntent {
            any_flavor: AnyFlavorIntent::Set,
            ..user(pin, Channel::Stable, AddonReason::Explicit)
        };
        // (case, pinned, admits, the intent, judged again, settled unseen, asked exactly)
        let cases = [
            (
                "pinned",
                true,
                true,
                set(PinIntent::Keep),
                true,
                false,
                true,
            ),
            (
                "unpinned: the release the command chooses",
                false,
                true,
                set(PinIntent::Keep),
                true,
                false,
                false,
            ),
            (
                "with a pin",
                false,
                true,
                set(PinIntent::Pin),
                true,
                false,
                true,
            ),
            (
                "with an unpin",
                true,
                true,
                set(PinIntent::Unpin),
                true,
                false,
                true,
            ),
            (
                "pinned, nothing admissible left out",
                true,
                false,
                set(PinIntent::Keep),
                false,
                true,
                false,
            ),
            (
                "with a pin, nothing admissible left out",
                false,
                false,
                set(PinIntent::Pin),
                false,
                true,
                false,
            ),
            (
                "the setting cleared",
                true,
                true,
                InstallIntent {
                    any_flavor: AnyFlavorIntent::Clear,
                    ..set(PinIntent::Keep)
                },
                false,
                true,
                false,
            ),
            (
                "a named version",
                true,
                true,
                InstallIntent {
                    version: Some("1.0".into()),
                    ..set(PinIntent::Pin)
                },
                false,
                false,
                false,
            ),
            (
                "a reinstall judges again anyway",
                true,
                true,
                InstallIntent {
                    reinstall: true,
                    ..set(PinIntent::Keep)
                },
                false,
                false,
                true,
            ),
            (
                "the resolver's install is judged without the setting",
                false,
                true,
                InstallIntent {
                    any_flavor: AnyFlavorIntent::Set,
                    ..resolver("Bar")
                },
                false,
                true,
                false,
            ),
        ];
        for (case, pinned, admits, intent, judged, unseen, exactly) in cases {
            let record = left_out(pinned, admits);
            assert_eq!(intent.judges_installed(&record), judged, "{case}: judged");
            assert_eq!(intent.settles_unseen(&record), unseen, "{case}: unseen");
            assert_eq!(intent.wants_recorded(&record), exactly, "{case}: exactly");
            assert!(!intent.pinned_noop(&record), "{case}");
            assert_eq!(
                intent.pinned_setting_only(&record),
                pinned && unseen && intent.pin == PinIntent::Keep && intent.version.is_none(),
                "{case}: the setting alone"
            );
        }
        // Without the setting asked for, a pinned addon stays the no-op it was.
        let keep = user(PinIntent::Keep, Channel::Stable, AddonReason::Explicit);
        assert!(keep.pinned_noop(&left_out(true, true)));
        assert!(!keep.judges_installed(&left_out(true, true)));
        // A mark on the release a pin holds it at never keeps it from being judged
        // again there, as it keeps no reinstall.
        let mut marked = left_out(true, true);
        marked.skipped_releases = vec![skip(Some("1.0"), "1.0")];
        let key = ReleaseKey::parse("gh:o/foo@1.0", None);
        assert!(
            set(PinIntent::Keep)
                .skip_holding(&marked, key.as_ref(), "1.0")
                .is_none()
        );
        marked.pinned = false;
        assert!(
            set(PinIntent::Keep)
                .skip_holding(&marked, key.as_ref(), "1.0")
                .is_some(),
            "an unpinned addon's request still passes over a skipped release"
        );
    }

    /// The request-to-want step asks for the recorded release by its exact version, at
    /// its recorded revision, for a reinstall and for a held release judged again, and
    /// the intent names no version either way, so the pin stays as recorded.
    #[test]
    fn a_held_release_judged_again_is_wanted_at_its_recorded_version() {
        let request = |pin, reinstall| RequestedChange::Install {
            r#ref: "gh:o/foo".parse().unwrap(),
            channel: Channel::Stable,
            channel_explicit: false,
            version: None,
            file: None,
            name: None,
            pin,
            reason: AddonReason::Explicit,
            reinstall,
            blob_sha256: None,
            asset: None,
            revision: None,
            any_flavor: AnyFlavorIntent::Set,
            rollback: None,
        };
        // (case, pinned, admits, the pin intent, a reinstall, the version wanted)
        let cases = [
            ("pinned", true, true, PinIntent::Keep, false, Some("1.0")),
            ("unpinned", false, true, PinIntent::Keep, false, None),
            (
                "with a pin",
                false,
                true,
                PinIntent::Pin,
                false,
                Some("1.0"),
            ),
            (
                "nothing admissible left out",
                true,
                false,
                PinIntent::Keep,
                false,
                None,
            ),
            (
                "a reinstall",
                false,
                false,
                PinIntent::Keep,
                true,
                Some("1.0"),
            ),
        ];
        for (case, pinned, admits, pin, reinstall, expected) in cases {
            let mut addon = left_out(pinned, admits);
            addon.revision = Some(7);
            let mut record = TargetRecord::empty(TargetKey::new());
            record
                .addons
                .insert(TargetRecord::addon_key(&addon.name), addon);
            let Want::Install {
                wanted,
                intent,
                revision,
                ..
            } = want(&request(pin, reinstall), &record)
            else {
                panic!("{case}: an install is wanted");
            };
            assert_eq!(wanted.version.as_deref(), expected, "{case}");
            assert_eq!(revision, expected.map(|_| 7), "{case}: its revision");
            assert_eq!(intent.version, None, "{case}: the intent names none");
        }
    }

    #[test]
    fn record_differences_name_each_changed_field() {
        let existing = installed("1.0", false, Channel::Stable, AddonReason::Dependency);
        let carried = |pin, channel, reason| {
            carry_over(Some(&existing), &user(pin, channel, reason), &existing)
        };
        let same = carried(PinIntent::Keep, Channel::Stable, AddonReason::Dependency);
        assert!(record_differences(&existing, &same).is_empty());
        for (record, field) in [
            (
                carried(PinIntent::Pin, Channel::Stable, AddonReason::Dependency),
                EditField::Pinned,
            ),
            (
                carried(PinIntent::Keep, Channel::Beta, AddonReason::Dependency),
                EditField::Channel,
            ),
            (
                carried(PinIntent::Keep, Channel::Stable, AddonReason::Explicit),
                EditField::Reason,
            ),
        ] {
            assert_eq!(record_differences(&existing, &record), [field]);
        }
        let all = carried(PinIntent::Pin, Channel::Alpha, AddonReason::Explicit);
        assert_eq!(
            record_differences(&existing, &all),
            [EditField::Channel, EditField::Pinned, EditField::Reason],
            "sorted by wire name"
        );
        assert_eq!(
            serde_json::to_value(EditField::RequiredBy).unwrap(),
            EditField::RequiredBy.wire()
        );
    }

    #[test]
    fn record_edits_cover_every_combination_of_differing_fields() {
        let existing = installed("1.0", false, Channel::Stable, AddonReason::Dependency);
        for pinned in [false, true] {
            for channel in [Channel::Stable, Channel::Beta] {
                for reason in [AddonReason::Dependency, AddonReason::Explicit] {
                    let mut carried = existing.clone();
                    (carried.pinned, carried.channel, carried.reason) = (pinned, channel, reason);
                    let mut edits = Vec::new();
                    let mut fields = Vec::new();
                    if channel != existing.channel {
                        edits.push(RecordEdit::SetChannel(channel));
                        fields.push(EditField::Channel);
                    }
                    if pinned != existing.pinned {
                        edits.push(RecordEdit::SetPinned(pinned));
                        fields.push(EditField::Pinned);
                    }
                    if reason != existing.reason {
                        edits.push(RecordEdit::SetReason(reason));
                        fields.push(EditField::Reason);
                    }
                    let case = format!("{pinned} {channel:?} {reason:?}");
                    assert_eq!(record_edits(&existing, &carried), edits, "{case}");
                    assert_eq!(record_differences(&existing, &carried), fields, "{case}");
                    let after = apply_edits(Some(existing.clone()), &edits, "Foo", "retail")
                        .unwrap()
                        .unwrap();
                    assert_eq!(
                        (after.pinned, after.channel, after.reason),
                        (pinned, channel, reason),
                        "{case}"
                    );
                }
            }
        }
        let mut other = existing.clone();
        other.required_by = vec!["Bar".into()];
        other.r#ref = "gh:o/other".parse().unwrap();
        assert!(
            record_edits(&existing, &other).is_empty(),
            "only pinned, channel and reason count"
        );
    }

    #[test]
    fn the_pinned_warning_names_the_release_and_a_runnable_fix() {
        let pinned = installed("1.0", true, Channel::Stable, AddonReason::Explicit);
        let warning = addon_pinned(&pinned, "retail");
        assert_eq!(warning.code, WarningCode::AddonPinned);
        assert_eq!(
            warning.message,
            "Foo is pinned at 1.0 on retail; nothing was installed. Pass --version to move it"
        );
        assert_eq!(
            warning.fix.as_ref().and_then(|f| f.argv()),
            Some(&["omaddons", "unpin", "Foo", "-t", "retail"].map(String::from)[..])
        );
    }

    /// Planning `changes` on `scene`'s target, as the commit's re-judging sees it.
    fn with_plan<R>(
        scene: &crate::engine::testing::TxScene,
        changes: Vec<RequestedChange>,
        f: impl FnOnce(&PlanRequest, &PlanCtx<'_>, &Plan) -> R,
    ) -> R {
        let target = scene.current_target().target;
        let scopes =
            ScopeTable::new(&scene.paths, std::slice::from_ref(&target.client_dir), None).unwrap();
        let blobs = BlobCache::new(&scene.paths);
        let registry = SourceRegistry::new();
        let table = RulesTable::builtin();
        let argv = ["omaddons".to_owned(), "install".to_owned()];
        let cache = ReleaseCache::transient(&crate::engine::testing::NoNetwork, &registry);
        let catalog = Catalog::default();
        let downloads = DownloadMemo::default();
        let ctx = PlanCtx {
            paths: &scene.paths,
            scopes: &scopes,
            http: &crate::engine::testing::NoNetwork,
            registry: &registry,
            cache: &cache,
            progress: &ProgressSink::none(),
            blobs: &blobs,
            table: &table,
            tx: TxId::new(),
            running: &scene.running,
            running_unknown: None,
            known_targets: &[],
            policy: RunningPolicy::Safe,
            limits: ArchiveLimits::default(),
            retention: RetentionLimits::default(),
            actor: Actor::Agent,
            argv: &argv,
            catalog: &catalog,
            default_channel: Channel::Stable,
            downloads: &downloads,
            indexes: None,
        };
        let req = PlanRequest {
            targets: vec![TargetRequest {
                target,
                changes,
                default_kind: TxKind::Install,
                dependency_locks: BTreeMap::new(),
            }],
            force: false,
            while_running: false,
            dry_run: false,
            kind: None,
            no_deps: false,
            witness: None,
            policy: UpdatePolicy::Attended,
        };
        let plan = plan(&req, &ctx).unwrap();
        f(&req, &ctx, &plan)
    }

    #[test]
    fn a_pin_committed_after_planning_drops_the_update_under_the_lock() {
        let scene = crate::engine::testing::TxScene::new();
        let foo = |n: &str| {
            [(
                "Foo/Foo.toc",
                format!("## Interface: 120105\n## Version: {n}\n"),
            )]
        };
        let zip = |n: &str| {
            let entries = foo(n);
            let refs: Vec<(&str, &str)> = entries.iter().map(|(p, t)| (*p, t.as_str())).collect();
            scene.zip(&format!("v{n}.zip"), &refs)
        };
        let (v1, v2, v3) = (zip("1"), zip("2"), zip("3"));
        let done = scene.run(vec![scene.install("gh:o/foo", &v1)]).unwrap();
        assert!(done.failures.is_empty(), "{:?}", done.failures);

        with_plan(
            &scene,
            vec![scene.install("gh:o/foo", &v2)],
            |req, ctx, plan| {
                let work = &plan.targets[0].work[0];
                let intent = match &work.mode {
                    WorkMode::Folders(f) => f.intent.as_ref().map(|i| i.pin),
                    WorkMode::Records(_) => None,
                };
                assert_eq!(intent, Some(PinIntent::Keep));
                // Meanwhile: pinned at 3.
                let pinned = scene
                    .run(vec![scene.install_pinned("gh:o/foo", &v3, "3")])
                    .unwrap();
                assert!(pinned.failures.is_empty(), "{:?}", pinned.failures);
                let target = scene.current_target().target;
                let generation = plan.targets[0].generation;
                let state = TargetState::now(ctx, &target).unwrap();
                let view = released_view(std::slice::from_ref(work));
                let against = Against {
                    generation,
                    bound: false,
                };
                let rejudged = rejudge(req, ctx, &target, &state, work, against, &view).unwrap();
                assert!(
                    matches!(rejudged, Planned::Unchanged { .. }),
                    "the update survived the pin: {rejudged:?}"
                );
                if let Planned::Unchanged { warnings, notes } = rejudged {
                    let codes: Vec<WarningCode> = warnings.iter().map(|w| w.code).collect();
                    assert_eq!(codes, [WarningCode::AddonPinned]);
                    assert!(warnings[0].message.contains("pinned at 3"), "{warnings:?}");
                    assert!(notes.is_empty());
                }
            },
        );
    }

    /// omad-z60g: a forget re-judged under the lock. With every folder still gone it
    /// commits. With a folder put back on an unchanged generation it no longer applies:
    /// unbound, a retryable `plan_stale` naming the folder (running the command again
    /// removes it); bound, dropped, for the binding to refuse. On a moved generation the
    /// guard's own error stands, which the caller makes `plan_stale`.
    #[test]
    fn a_forget_whose_folder_is_back_no_longer_applies() {
        let scene = crate::engine::testing::TxScene::new();
        let v1 = scene.zip("v1.zip", &[("Foo/Foo.toc", "## Interface: 120105\n")]);
        let done = scene.run(vec![scene.install("gh:o/foo", &v1)]).unwrap();
        assert!(done.failures.is_empty(), "{:?}", done.failures);
        let foo = scene.client.addons().join("Foo");
        std::fs::remove_dir_all(&foo).unwrap();

        with_plan(&scene, vec![scene.remove("Foo")], |req, ctx, plan| {
            let work = &plan.targets[0].work[0];
            assert!(
                matches!(work.mode, WorkMode::Records(_)),
                "Foo is forgotten"
            );
            let target = scene.current_target().target;
            let generation = plan.targets[0].generation;
            let view = released_view(std::slice::from_ref(work));
            let judge = |generation, bound| {
                let state = TargetState::now(ctx, &target).unwrap();
                let against = Against { generation, bound };
                rejudge(req, ctx, &target, &state, work, against, &view)
            };
            let still_gone = judge(generation, false);
            assert!(
                matches!(still_gone, Ok(Planned::Change(_))),
                "case still gone: {still_gone:?}"
            );

            std::fs::create_dir_all(&foo).unwrap();
            std::fs::write(foo.join("Foo.toc"), "## Interface: 120105\n").unwrap();
            let unbound = judge(generation, false).unwrap_err();
            assert_eq!(unbound.code, ErrorCode::PlanStale, "case unbound");
            assert!(unbound.retryable, "case unbound: {unbound:?}");
            assert!(
                unbound.message.contains("Foo is in AddOns again"),
                "case unbound: {}",
                unbound.message
            );
            let bound = judge(generation, true);
            assert!(
                matches!(bound, Ok(Planned::Unchanged { .. })),
                "case bound: {bound:?}"
            );
            let moved = judge(generation + 1, false).unwrap_err();
            assert_eq!(
                moved.code,
                ErrorCode::UnmanagedFolder,
                "case moved: {moved:?}"
            );
        });
    }

    /// A claim judged before the update that drops its folder, when that update fails:
    /// the owner never let the folder go, so no work keeps a handover from it and the
    /// claim fails as the takeover it is, as it does when the update is judged first.
    #[test]
    fn a_claim_whose_releaser_fails_after_it_is_no_handover() {
        let scene = crate::engine::testing::TxScene::new();
        let toc = "## Interface: 120105\n";
        let a1 = scene.zip("a1.zip", &[("A/A.toc", toc), ("Old/Old.toc", toc)]);
        let a2 = scene.zip(
            "a2.zip",
            &[("A/A.toc", toc), ("ALocales/ALocales.toc", toc)],
        );
        let b = scene.zip("b.zip", &[("B/B.toc", toc), ("Old/Old.toc", toc)]);
        let done = scene.run(vec![scene.install("gh:o/a", &a1)]).unwrap();
        assert!(done.failures.is_empty(), "{:?}", done.failures);
        // A hand-made folder A's update would overwrite: the update fails.
        crate::engine::testing::folder(&scene.client.addons().join("ALocales"), "mine");

        let changes = vec![scene.install("gh:o/b", &b), scene.install("gh:o/a", &a2)];
        with_plan(&scene, changes, |_, _, plan| {
            let tp = &plan.targets[0];
            let key = TargetRecord::addon_key;
            let dangling: Vec<&Transfer> = tp
                .work
                .iter()
                .flat_map(AddonWork::transfers)
                .filter(|t| t.handover)
                .filter(|t| !tp.work.iter().any(|w| key(&w.addon) == key(&t.from)))
                .collect();
            assert!(dangling.is_empty(), "{dangling:?}");
            let failed: Vec<(Option<String>, ErrorCode)> = plan
                .failures
                .iter()
                .map(|f| (f.r#ref.as_ref().map(ToString::to_string), f.error.code))
                .collect();
            assert_eq!(
                failed,
                [
                    (Some("gh:o/b".to_owned()), ErrorCode::OwnershipConflict),
                    (Some("gh:o/a".to_owned()), ErrorCode::UnmanagedFolder),
                ]
            );
            assert_eq!(
                plan.failures[0].error.details["folders"][0]["reason"],
                "owned_by_another"
            );
            assert!(tp.work.is_empty() && tp.ops.is_empty() && tp.changes.is_empty());
        });
    }

    /// A prune of an addon that an install of another ref takes the name of (an entry
    /// moved to another source) yields to it: one folder work, an update of that addon to
    /// the new ref that removes what the new archive no longer ships, and no failure. A
    /// second folder work for that addon is refused.
    #[test]
    fn a_pruned_namesake_is_replaced_by_one_update() {
        let scene = crate::engine::testing::TxScene::new();
        let toc = "## Interface: 120105\n## Version: 1\n";
        let old = scene.zip(
            "old.zip",
            &[("Foo/Foo.toc", toc), ("FooOptions/FooOptions.toc", toc)],
        );
        let new = scene.zip(
            "new.zip",
            &[("Foo/Foo.toc", "## Interface: 120105\n## Version: 2\n")],
        );
        let pinned = scene
            .run(vec![scene.install_pinned("gh:o/foo", &old, "1")])
            .unwrap();
        assert!(pinned.failures.is_empty(), "{:?}", pinned.failures);
        let prune = RequestedChange::Prune {
            addon: "Foo".to_owned(),
        };
        with_plan(
            &scene,
            vec![scene.install("gh:p/foo", &new), prune],
            |_, _, plan| {
                assert!(plan.failures.is_empty(), "{:?}", plan.failures);
                let tp = &plan.targets[0];
                assert_eq!(tp.work.len(), 1, "{:?}", tp.changes);
                let (change, work) = (&tp.changes[0], &tp.work[0]);
                assert_eq!(
                    (change.kind, change.r#ref.to_string().as_str()),
                    (ChangeKind::Update, "gh:p/foo")
                );
                let swap: Vec<(&str, &str)> = work
                    .swap()
                    .iter()
                    .map(|op| match op {
                        SwapOp::Add { name } => ("add", name.as_str()),
                        SwapOp::Replace { live, .. } => ("replace", live.as_str()),
                        SwapOp::Remove { live, .. } => ("remove", live.as_str()),
                    })
                    .collect();
                assert_eq!(swap, [("replace", "Foo"), ("remove", "FooOptions")]);
                // The request's pin, as for an addon new here.
                let record = work.record().unwrap();
                assert_eq!((record.name.as_str(), record.pinned), ("Foo", false));

                let mut tp = tp.clone();
                let again = PlannedAddon {
                    change: tp.changes[0].clone(),
                    ops: Vec::new(),
                    release: None,
                    reload_required: ReloadRequired::None,
                    warnings: Vec::new(),
                    work: tp.work[0].clone(),
                };
                let error = Planned::change(again)
                    .merge_into(&mut tp, "retail")
                    .unwrap_err();
                assert_eq!(
                    (error.code, &error.details["within_transaction"]),
                    (ErrorCode::OwnershipConflict, &json!(true))
                );
                assert_eq!(tp.work.len(), 1);
            },
        );
    }

    /// An update the lock finds no longer needed (its release installed, the addon pinned
    /// or the release skipped meanwhile) still records the `required_by` bookkeeping it
    /// carries, as a records-only change: the edits folded into it, and a resolver
    /// install's requesters. Its warning stays.
    #[test]
    fn bookkeeping_outlives_an_update_the_lock_finds_unneeded() {
        let scene = crate::engine::testing::TxScene::new();
        let zip = |n: &str| {
            let toc = format!("## Interface: 120105\n## Version: {n}\n");
            scene.zip(&format!("v{n}.zip"), &[("Foo/Foo.toc", toc.as_str())])
        };
        let (v1, v2) = (zip("1"), zip("2"));
        let done = scene.run(vec![scene.install("gh:o/foo", &v1)]).unwrap();
        assert!(done.failures.is_empty(), "{:?}", done.failures);
        let requires = |by: &str| RecordEdit::AddRequiredBy(by.to_owned());
        let changes = vec![
            scene.install("gh:o/foo", &v2),
            scene.edit("Foo", requires("Bar")),
        ];
        with_plan(&scene, changes, |req, ctx, plan| {
            let work = &plan.targets[0].work[0];
            let WorkMode::Folders(folders) = &work.mode else {
                panic!("an update: {work:?}");
            };
            assert_eq!(folders.edits, [requires("Bar")]);
            // The resolver's own install of Foo, for Baz.
            let mut resolver = work.clone();
            if let WorkMode::Folders(f) = &mut resolver.mode {
                f.edits.clear();
                f.intent = f.intent.clone().map(|intent| InstallIntent {
                    reason: AddonReason::Dependency,
                    required_by_add: BTreeSet::from(["Baz".to_owned()]),
                    ..intent
                });
            }
            let target = scene.current_target().target;
            let judge = |work: &AddonWork| {
                let state = TargetState::now(ctx, &target).unwrap();
                let view = released_view(std::slice::from_ref(work));
                let against = Against {
                    generation: plan.targets[0].generation,
                    bound: false,
                };
                rejudge(req, ctx, &target, &state, work, against, &view).unwrap()
            };
            let records = |planned: Planned| match planned {
                Planned::Change(p) => match p.work.mode {
                    WorkMode::Records(r) => {
                        let codes: Vec<WarningCode> = p.warnings.iter().map(|w| w.code).collect();
                        (r.edits, r.after.map(|a| a.required_by), codes)
                    }
                    WorkMode::Folders(_) => panic!("a folder change: {:?}", p.change),
                },
                Planned::Unchanged { warnings, .. } => panic!("unchanged: {warnings:?}"),
            };
            let skip = folders.record.as_ref().map(|template| RecordEdit::Skip {
                release: ReleaseKey::of_record(template),
                version: template.version.clone(),
            });

            // Meanwhile: the same release.
            scene.run(vec![scene.install("gh:o/foo", &v2)]).unwrap();
            assert_eq!(
                records(judge(work)),
                (vec![requires("Bar")], Some(vec!["Bar".to_owned()]), vec![]),
                "current"
            );
            assert_eq!(
                records(judge(&resolver)),
                (vec![requires("Baz")], Some(vec!["Baz".to_owned()]), vec![]),
                "the resolver's install, current"
            );
            // Back at v1, and then pinned there.
            scene.run(vec![scene.install("gh:o/foo", &v1)]).unwrap();
            let pin = scene.edit("Foo", RecordEdit::SetPinned(true));
            scene.run(vec![pin]).unwrap();
            assert_eq!(
                records(judge(work)),
                (
                    vec![requires("Bar")],
                    Some(vec!["Bar".to_owned()]),
                    vec![WarningCode::AddonPinned]
                ),
                "pinned"
            );
            // Unpinned, and v2 skipped.
            let unpin = scene.edit("Foo", RecordEdit::SetPinned(false));
            scene
                .run(vec![unpin, scene.edit("Foo", skip.unwrap())])
                .unwrap();
            assert_eq!(
                records(judge(work)),
                (
                    vec![requires("Bar")],
                    Some(vec!["Bar".to_owned()]),
                    vec![WarningCode::ReleaseSkipped]
                ),
                "skipped"
            );
            // Bookkeeping another commit already made is not this one's.
            scene.run(vec![scene.edit("Foo", requires("Bar"))]).unwrap();
            assert!(
                matches!(judge(work), Planned::Unchanged { .. }),
                "made meanwhile"
            );
        });
    }

    #[test]
    fn a_policy_delta_is_the_set_difference_of_what_the_marks_select() {
        let mark = |tag: Option<&str>, version: &str| SkippedRelease {
            release: tag.and_then(|t| ReleaseKey::parse(&format!("gh:o/foo@{t}"), None)),
            version: version.into(),
            at: "2026-11-01T00:00:00Z".parse().unwrap(),
            origin: crate::model::SkipOrigin::Manual,
            tx: TxId::new(),
        };
        let with = |marks: Vec<SkippedRelease>| AddonRecord {
            skipped_releases: marks,
            ..chosen()
        };
        let selects = |marks: &[SkippedRelease]| -> Vec<SkipIdentity> {
            marks.iter().map(SkippedRelease::selects).collect()
        };
        let v2 = || mark(Some("v2"), "v2");
        let v3 = || mark(Some("v3"), "v3");
        // (case, before, after, added, removed, the installed release expected)
        let cases = [
            (
                "nothing moves",
                vec![v2()],
                vec![v2()],
                vec![],
                vec![],
                false,
            ),
            ("one added", vec![], vec![v2()], vec![v2()], vec![], true),
            ("one removed", vec![v2()], vec![], vec![], vec![v2()], false),
            (
                "one removed and another added: both, whatever the lengths",
                vec![v2()],
                vec![v3()],
                vec![v3()],
                vec![v2()],
                true,
            ),
            (
                "the same selection made again",
                vec![mark(None, "v4")],
                vec![mark(None, "4")],
                vec![],
                vec![],
                false,
            ),
        ];
        for (case, before, after, added, removed, installed) in cases {
            let (b, a) = (with(before), with(after));
            let delta = PolicyDelta::between(Some(&b), Some(&a));
            assert_eq!(selects(&delta.skips_added), selects(&added), "{case}");
            assert_eq!(selects(&delta.skips_removed), selects(&removed), "{case}");
            assert_eq!(
                delta.expect_installed,
                installed.then(|| InstalledRelease::of(&b)),
                "{case}"
            );
        }
        let b = with(vec![v2()]);
        assert!(
            PolicyDelta::between(None, Some(&b)).is_empty()
                && PolicyDelta::between(Some(&b), None).is_empty(),
            "a record that appears or goes moves no policy: its change kind says it"
        );
    }

    #[test]
    fn target_kinds() {
        let change = |kind, fields: &[EditField]| Change {
            addon: "a".into(),
            r#ref: "gh:o/r".parse().unwrap(),
            kind,
            fields: fields.to_vec(),
            from_version: None,
            to_version: None,
            folders: FolderSummary::default(),
            policy: PolicyDelta::default(),
        };
        use ChangeKind::{Adopt, Edit, Install, Remove, Update};
        let kind = |changes: &[Change], over: Option<TxKind>, default: TxKind| {
            target_kind(changes, over, default)
        };
        let pin = change(Edit, &[EditField::Pinned]);
        let required = change(Edit, &[EditField::RequiredBy]);
        let both = change(Edit, &[EditField::Channel, EditField::Pinned]);
        let skip = change(Edit, &[EditField::SkippedReleases]);
        /// Changes, the override, the default kind, and the kind expected.
        type Case = (Vec<Change>, Option<TxKind>, TxKind, Option<TxKind>);
        let cases: [Case; 16] = [
            // 1. nothing changes
            (vec![], Some(TxKind::Pin), TxKind::Install, None),
            // 2. an override wins
            (
                vec![change(Install, &[])],
                Some(TxKind::Sync),
                TxKind::Install,
                Some(TxKind::Sync),
            ),
            (
                vec![change(Adopt, &[])],
                Some(TxKind::Adopt),
                TxKind::Install,
                Some(TxKind::Adopt),
            ),
            // 3. pinned-only edits are a pin, marks-only edits a skip
            (vec![pin.clone()], None, TxKind::Install, Some(TxKind::Pin)),
            (
                vec![pin.clone(), pin.clone()],
                None,
                TxKind::Update,
                Some(TxKind::Pin),
            ),
            (
                vec![skip.clone()],
                None,
                TxKind::Install,
                Some(TxKind::Skip),
            ),
            (
                vec![skip.clone(), skip.clone()],
                None,
                TxKind::Update,
                Some(TxKind::Skip),
            ),
            // A pin and a skip in one transaction are the command's kind.
            (
                vec![pin.clone(), skip.clone()],
                None,
                TxKind::Update,
                Some(TxKind::Update),
            ),
            // 4. edits and adoptions alone are the command's kind
            (
                vec![both.clone()],
                None,
                TxKind::Update,
                Some(TxKind::Update),
            ),
            (
                vec![pin.clone(), required.clone()],
                None,
                TxKind::Install,
                Some(TxKind::Install),
            ),
            (
                vec![change(Adopt, &[])],
                None,
                TxKind::Install,
                Some(TxKind::Install),
            ),
            // 5. otherwise the folder changes decide
            (
                vec![change(Remove, &[]), required.clone()],
                None,
                TxKind::Remove,
                Some(TxKind::Remove),
            ),
            (
                vec![change(Remove, &[]), pin.clone()],
                None,
                TxKind::Install,
                Some(TxKind::Remove),
            ),
            (
                vec![change(Install, &[]), change(Remove, &[])],
                None,
                TxKind::Install,
                Some(TxKind::Install),
            ),
            (
                vec![change(Install, &[]), change(Update, &[]), pin],
                None,
                TxKind::Install,
                Some(TxKind::Update),
            ),
            (
                vec![change(Remove, &[])],
                None,
                TxKind::Install,
                Some(TxKind::Remove),
            ),
        ];
        for (changes, over, default, expected) in cases {
            let kinds: Vec<ChangeKind> = changes.iter().map(|c| c.kind).collect();
            assert_eq!(
                kind(&changes, over, default),
                expected,
                "{kinds:?} {over:?} {default:?}"
            );
        }
    }

    /// The approval summary names the asset a release installs from; the plan's wire form
    /// (and so `tests/plan.rs`'s snapshot) does not carry it.
    #[test]
    fn a_planned_release_knows_its_asset_name() {
        let scene = crate::engine::testing::TxScene::new();
        let zip = scene.zip(
            "Foo-1.0.zip",
            &[("Foo/Foo.toc", "## Interface: 120105\n## Version: 1.0\n")],
        );
        let mut req = scene.request(vec![scene.install("gh:o/foo", &zip)], None, TxKind::Install);
        req.dry_run = true;
        let done = scene
            .with_ctx("install", |ctx| super::super::tx::run(&req, ctx))
            .unwrap();
        let releases = &done.plan.targets[0].releases;
        assert_eq!(
            releases
                .iter()
                .map(|r| r.asset.as_deref())
                .collect::<Vec<_>>(),
            [Some("Foo-1.0.zip")],
            "{releases:?}"
        );
        let wire = serde_json::to_value(&releases[0]).unwrap();
        assert!(wire.get("asset").is_none(), "{wire}");
    }

    // ---- The unattended policy's holds (RG-52c)

    fn held(addon: &str, reason: HeldReason) -> Held {
        let lower = addon.to_ascii_lowercase();
        Held {
            addon: addon.into(),
            r#ref: format!("gh:o/{lower}").parse().unwrap(),
            release_id: format!("gh:o/{lower}@2"),
            version: "2".into(),
            revision: None,
            reason,
            eligible_at: Some("2026-11-14T18:00:00Z".parse().unwrap()),
        }
    }

    /// A table over small dependency graphs: who a held release holds back.
    #[test]
    fn a_hold_spreads_to_every_requester_of_the_held_release_and_no_further() {
        let records: Vec<AddonRecord> = ["Foo", "Bar", "Lib1", "Baz"]
            .iter()
            .map(|n| requiring(n, AddonReason::Explicit, &[]))
            .collect();
        let planned: Vec<&AddonRecord> = records.iter().collect();
        let installs = |deps: &[&str]| DepReport {
            installs: deps
                .iter()
                .map(|d| (FolderName::new(d).unwrap(), (*d).to_owned()))
                .collect(),
            ..DepReport::default()
        };
        let by = |pairs: &[(&str, &[&str])]| -> BTreeMap<String, DepReport> {
            pairs
                .iter()
                .map(|(requester, deps)| ((*requester).to_owned(), installs(deps)))
                .collect()
        };
        let pairs = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect()
        };
        let on = |dependency: &str| HeldReason::DependencyHeld {
            dependency: dependency.into(),
        };
        // (case, held, (requester, held dependency), installed with each requester, holds)
        type Case<'a> = (
            &'a str,
            &'a str,
            Vec<(String, String)>,
            BTreeMap<String, DepReport>,
            Vec<(&'a str, HeldReason)>,
        );
        let cases: Vec<Case<'_>> = vec![
            (
                "a held update alone",
                "Foo",
                pairs(&[]),
                by(&[("Bar", &["Other"])]),
                vec![("Foo", HeldReason::TooNew)],
            ),
            (
                "a held new dependency holds its requester; an unrelated update goes",
                "Lib",
                pairs(&[("Foo", "Lib")]),
                by(&[("Baz", &["Other"])]),
                vec![("Lib", HeldReason::TooNew), ("Foo", on("Lib"))],
            ),
            (
                "a shared dependency holds both its requesters",
                "Lib",
                pairs(&[("Foo", "Lib"), ("Bar", "Lib")]),
                by(&[]),
                vec![
                    ("Lib", HeldReason::TooNew),
                    ("Foo", on("Lib")),
                    ("Bar", on("Lib")),
                ],
            ),
            (
                "a chain of two new dependencies holds back to its first requester",
                "Lib2",
                pairs(&[("Lib1", "Lib2")]),
                by(&[("Foo", &["Lib1"])]),
                vec![
                    ("Lib2", HeldReason::TooNew),
                    ("Lib1", on("Lib2")),
                    ("Foo", on("Lib2")),
                ],
            ),
            (
                "a requester the plan does not change waits on nothing",
                "Lib",
                pairs(&[("Zed", "Lib")]),
                by(&[]),
                vec![("Lib", HeldReason::TooNew)],
            ),
        ];
        for (case, root, held_for, dependencies, want) in cases {
            let got = spread_holds(
                vec![held(root, HeldReason::TooNew)],
                &held_for,
                &dependencies,
                &planned,
            );
            let got: Vec<(&str, HeldReason)> = got
                .iter()
                .map(|h| (h.addon.as_str(), h.reason.clone()))
                .collect();
            assert_eq!(got, want, "{case}");
        }
        // A spread hold waits as long as the release that started it.
        let spread = spread_holds(
            vec![held("Lib", HeldReason::TooNew)],
            &pairs(&[("Foo", "Lib")]),
            &by(&[]),
            &planned,
        );
        assert_eq!(spread[1].eligible_at, spread[0].eligible_at);
        assert_eq!(spread[1].release_id, records[0].release_id.clone().unwrap());
    }

    fn client_plan(held: Vec<Held>) -> ClientPlan {
        ClientPlan {
            tp: TargetPlan {
                target: "retail".into(),
                key: None,
                kind: None,
                changes: Vec::new(),
                ops: Vec::new(),
                releases: Vec::new(),
                reload_required: ReloadRequired::None,
                warnings: Vec::new(),
                creates_addons_dir: false,
                generation: 0,
                work: Vec::new(),
                unchanged_warnings: Vec::new(),
                notes: Vec::new(),
                default_kind: TxKind::Update,
                dependencies: BTreeMap::new(),
                held,
                waiting: Vec::new(),
            },
            failures: Vec::new(),
            witnesses: Vec::new(),
            facts: Vec::new(),
        }
    }

    fn update_of(addon: &str) -> Want {
        Want::Install {
            name: Some(addon.into()),
            wanted: Wanted::stable(
                format!("gh:o/{}", addon.to_ascii_lowercase())
                    .parse()
                    .unwrap(),
            ),
            file: None,
            intent: Box::new(InstallIntent::requested(
                Channel::Stable,
                false,
                None,
                PinIntent::Keep,
                AddonReason::Explicit,
                false,
            )),
            local: None,
            cached: None,
            revision: None,
        }
    }

    fn wanted_names(wants: &[Want]) -> Vec<String> {
        wants
            .iter()
            .filter_map(|w| match w {
                Want::Install { name, .. } => name.clone(),
                _ => None,
            })
            .collect()
    }

    /// The client is planned again once, without what was held; when that plan holds
    /// again, the client's whole update waits (an empty plan), and nothing re-plans a
    /// third time.
    #[test]
    fn a_held_release_replans_the_client_once_and_a_second_hold_holds_it_all() {
        let wants = vec![update_of("Foo"), update_of("Bar")];
        let calls: RefCell<Vec<Vec<String>>> = RefCell::new(Vec::new());
        let settled = replan_held(
            client_plan(vec![held("Foo", HeldReason::TooNew)]),
            wants.clone(),
            |wants| {
                calls.borrow_mut().push(wanted_names(&wants));
                client_plan(Vec::new())
            },
        );
        assert_eq!(
            calls.take(),
            [vec!["Bar".to_owned()]],
            "one re-plan, without Foo"
        );
        assert_eq!(settled.tp.held, [held("Foo", HeldReason::TooNew)]);

        let settled = replan_held(
            client_plan(vec![held("Foo", HeldReason::TooNew)]),
            wants,
            |wants| {
                let first = calls.borrow().is_empty();
                calls.borrow_mut().push(wanted_names(&wants));
                client_plan(if first {
                    vec![held("Bar", HeldReason::TooNew)]
                } else {
                    Vec::new()
                })
            },
        );
        assert_eq!(
            calls.take(),
            [vec!["Bar".to_owned()], Vec::new()],
            "the re-plan, then the client planned with no change at all"
        );
        let held: Vec<&str> = settled.tp.held.iter().map(|h| h.addon.as_str()).collect();
        assert_eq!(held, ["Foo", "Bar"]);
    }
}
