//! The error and warning code registries and the `Error` type. Each code carries its
//! exit code and whether it is retryable.
//!
//! Every failure is a typed [`Error`] with a stable snake_case code, a message, a fix
//! that is never empty, and the argv that runs the fix (vision §5.9, D17, D18, D31).
//! Programs execute argv only; display strings are shell-quoted for humans and are
//! never parsed back. The process exit status is only ever derived from a
//! [`ProcessExit`]: an [`Exit`], or the doctor tree's own.

#[cfg(feature = "schemas")]
use std::borrow::Cow;
use std::fmt;
use std::path::Path;
use std::process::ExitCode;

use schemars::JsonSchema;
#[cfg(feature = "schemas")]
use schemars::{Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};

use crate::contract::actions::Action;

mod detail_spec;
pub use detail_spec::{DetailSpec, Field, Mismatch, Nullability, Presence};
mod fix_pattern;
mod specs;

// ---------------------------------------------------------------------------------------
// The general exit dictionary.

/// The general exit dictionary, used by every command except the `doctor` tree.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Exit {
    Ok,
    Failed,
    Usage,
    NotFound,
    Refused,
    Locked,
    CheckFailed,
}

impl Exit {
    pub const ALL: &[Exit] = &[
        Self::Ok,
        Self::Failed,
        Self::Usage,
        Self::NotFound,
        Self::Refused,
        Self::Locked,
        Self::CheckFailed,
    ];

    /// The process exit status.
    pub const fn code(self) -> u8 {
        match self {
            Self::Ok => 0,
            Self::Failed => 1,
            Self::Usage => 2,
            Self::NotFound => 3,
            Self::Refused => 4,
            Self::Locked => 5,
            Self::CheckFailed => 6,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Failed => "failed",
            Self::Usage => "usage",
            Self::NotFound => "not_found",
            Self::Refused => "refused",
            Self::Locked => "locked",
            Self::CheckFailed => "check_failed",
        }
    }

    /// Whether retrying can help: `None` for success, and for `failed`, where
    /// `error.retryable` decides per error.
    pub const fn retryable(self) -> Option<bool> {
        match self {
            Self::Ok | Self::Failed => None,
            Self::Locked => Some(true),
            Self::Usage | Self::NotFound | Self::Refused | Self::CheckFailed => Some(false),
        }
    }

    pub const fn meaning(self) -> &'static str {
        match self {
            Self::Ok => {
                "Success, including partial success: per-item failures are listed in data, \
                 mirrored in warnings, and flagged partial: true"
            }
            Self::Failed => {
                "Runtime failure: network, source, archive integrity, I/O, state, internal"
            }
            Self::Usage => "Unknown command or flag, bad argument, bad ref syntax",
            Self::NotFound => "Target, ref, addon, plan or transaction not found, or ambiguous",
            Self::Refused => {
                "Safety refusal: running client, protected folder, ownership or case conflict, \
                 unsafe archive, wrong flavor, undo conflict, blocked host"
            }
            Self::Locked => "Another omaddons process held the lock past the acquire timeout",
            Self::CheckFailed => "An opt-in assertion failed (--check, --strict)",
        }
    }
}

impl From<Exit> for ExitCode {
    fn from(exit: Exit) -> Self {
        ExitCode::from(exit.code())
    }
}

/// A process exit in either dictionary: the general one, or the doctor tree's own
/// (M4-D40). Every exit the process takes is one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessExit {
    General(Exit),
    Doctor(crate::doctor::exit::Exit),
}

impl ProcessExit {
    /// The process exit status.
    pub const fn code(self) -> u8 {
        match self {
            Self::General(exit) => exit.code(),
            Self::Doctor(exit) => exit.code(),
        }
    }
}

impl From<Exit> for ProcessExit {
    fn from(exit: Exit) -> Self {
        Self::General(exit)
    }
}

impl From<crate::doctor::exit::Exit> for ProcessExit {
    fn from(exit: crate::doctor::exit::Exit) -> Self {
        Self::Doctor(exit)
    }
}

impl From<ProcessExit> for ExitCode {
    fn from(exit: ProcessExit) -> Self {
        ExitCode::from(exit.code())
    }
}

// ---------------------------------------------------------------------------------------
// Error codes.

macro_rules! error_codes {
    ($($(#[$doc:meta])* $variant:ident = $wire:literal, $exit:ident, $retryable:literal, $meaning:literal, $spec:path;)+) => {
        /// A stable error code. Each maps to one [`Exit`] and a default retryability.
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
            JsonSchema,
        )]
        pub enum ErrorCode {
            $($(#[$doc])* #[serde(rename = $wire)] $variant,)+
        }

        impl ErrorCode {
            pub const ALL: &[ErrorCode] = &[$(Self::$variant,)+];

            /// The snake_case wire name.
            pub const fn wire(self) -> &'static str {
                match self {
                    $(Self::$variant => $wire,)+
                }
            }

            pub const fn exit(self) -> Exit {
                match self {
                    $(Self::$variant => Exit::$exit,)+
                }
            }

            /// The retryability an [`Error`] starts with. `http_status`, `plan_stale`
            /// and `hash_mismatch` depend on context; their constructors decide.
            pub const fn default_retryable(self) -> bool {
                match self {
                    $(Self::$variant => $retryable,)+
                }
            }

            /// What the code reports, in one sentence, for the CLI's self-descriptions.
            pub const fn meaning(self) -> &'static str {
                match self {
                    $(Self::$variant => $meaning,)+
                }
            }

            /// This code's own details, without the shared wrapper keys.
            pub const fn detail_spec(self) -> &'static DetailSpec {
                match self { $(Self::$variant => &$spec,)+ }
            }
        }
    };
}

#[rustfmt::skip]
error_codes! {
    Usage               = "usage",                 Usage,       false,
        "The command line was not accepted: an unknown command or flag, a bad value or id, or a missing or relative `HOME`.", specs::USAGE;
    RefInvalid          = "ref_invalid",           Usage,       false,
        "An addon reference has invalid syntax or uses a protocol omaddons does not accept.", specs::REF_INVALID;
    /// `addons.toml` cannot be read as desired state.
    DesiredStateInvalid = "desired_state_invalid", Usage,       false,
        "The desired-state file or export request is invalid, ambiguous, newer than supported, or would replace unapproved content.", specs::DESIRED_STATE_INVALID;
    TargetNotFound      = "target_not_found",      NotFound,    false,
        "No client matches the selection, a required client is unavailable, or the chosen path contains no client.", specs::TARGET_NOT_FOUND;
    TargetAmbiguous     = "target_ambiguous",      NotFound,    false,
        "The selection matches several clients where exactly one is required.", specs::TARGET_AMBIGUOUS;
    RefAmbiguous        = "ref_ambiguous",         NotFound,    false,
        "An addon, source or backup selection has several possible matches.", specs::REF_AMBIGUOUS;
    NotFound            = "not_found",             NotFound,    false,
        "A requested addon, release, path, transaction, run, backup or undo snapshot was not found or cannot serve that request.", specs::NOT_FOUND;
    NotManaged          = "not_managed",           NotFound,    false,
        "The requested addon or folder is not managed by omaddons on the selected client.", specs::NOT_MANAGED;
    PlanNotFound        = "plan_not_found",        NotFound,    false,
        "No readable stored plan answers to the given id, or its file exceeds the size limit.", specs::PLAN_NOT_FOUND;
    NoCompatibleRelease = "no_compatible_release", NotFound,    false,
        "No available release or archive candidate loads on the selected client or belongs to the requested release channel.", specs::NO_COMPATIBLE_RELEASE;
    GameRunning         = "game_running",          Refused,     false,
        "The client's running state or running policy forbids the requested change.", specs::GAME_RUNNING;
    ProtectedFolder     = "protected_folder",      Refused,     false,
        "A requested change would touch a protected `Blizzard_*` folder.", specs::PROTECTED_FOLDER;
    OwnershipConflict   = "ownership_conflict",    Refused,     false,
        "A folder or addon belongs to another managed addon or to another client sharing its AddOns directory.", specs::OWNERSHIP_CONFLICT;
    UnmanagedFolder     = "unmanaged_folder",      Refused,     false,
        "A requested destination folder exists outside omaddons management or is a symlink that cannot be replaced.", specs::UNMANAGED_FOLDER;
    CaseCollision       = "case_collision",        Refused,     false,
        "A client has paths whose names collide when case is ignored, or a requested folder would create such a collision.", specs::CASE_COLLISION;
    WrongFlavor         = "wrong_flavor",          Refused,     false,
        "The supplied archive does not load on this client, an adopted group has no loadable folder, or an imported backup belongs to another family.", specs::WRONG_FLAVOR;
    UnsafeArchive       = "unsafe_archive",        Refused,     false,
        "An archive or local tree failed a safety check, or a backup archive does not match the export format.", specs::UNSAFE_ARCHIVE;
    ArchiveTooLarge     = "archive_too_large",     Refused,     false,
        "An archive, download, checkout, input or tree exceeded a configured or fixed safety limit.", specs::ARCHIVE_TOO_LARGE;
    UndoConflict        = "undo_conflict",         Refused,     false,
        "The transaction was already undone, or later changes or unreadable history prevent its reversal.", specs::UNDO_CONFLICT;
    HostBlocked         = "host_blocked",          Refused,     false,
        "An HTTP request, redirect or git reference names a host outside its allowlist.", specs::HOST_BLOCKED;
    /// fsx refused a write outside the write-scope table or onto the deny-list (other
    /// than a protected folder, which stays `protected_folder`).
    ScopeDenied         = "scope_denied",          Refused,     false,
        "The filesystem writer refused an out-of-scope path, a denied target, or a journal whose client identity no longer matches.", specs::SCOPE_DENIED;
    /// A state file's `schema_version` is newer than this binary; writes are refused.
    StateTooNew         = "state_too_new",         Refused,     false,
        "Persisted state or an interrupted transaction uses a schema version this binary cannot safely change or recover.", specs::STATE_TOO_NEW;
    /// A restore needs `WTF/` to be a plain directory on the client's mount, on a
    /// filesystem with atomic exchange (M3-D24).
    FilesystemUnsupported = "filesystem_unsupported", Refused,  false,
        "The client or its settings paths are on mounts or a filesystem that cannot perform the restore's required atomic exchange.", specs::FILESYSTEM_UNSUPPORTED;
    /// A file omaddons would create already exists (at the start, or created by another
    /// process meanwhile); it is never replaced (`backup export`, M3-D34). Also a shell
    /// completion file `install-completions` did not write, replaced only with `--force`.
    FileExists          = "file_exists",           Refused,     false,
        "A destination that must be newly created already exists, a completion file omaddons did not write is there, or the bar widget's folder holds a plugin omaddons did not install.", specs::FILE_EXISTS;
    Locked              = "locked",                Locked,      true,
        "Another omaddons process held the lock past the acquire timeout.", specs::LOCKED;
    CheckFailed         = "check_failed",          CheckFailed, false,
        "An explicitly requested health, update, error or completeness assertion failed.", specs::CHECK_FAILED;
    Network             = "network",               Failed,      true,
        "A request failed at the network or decoding layer, or a git subprocess timed out or failed outside download; an instance is retryable except after too many redirects or an undecodable encoding.", specs::NETWORK;
    /// The host's request budget or rate-limit retries were exhausted.
    RateLimited         = "rate_limited",          Failed,      true,
        "A host exhausted its request budget or kept refusing requests beyond the allowed rate-limit retries.", specs::RATE_LIMITED;
    DownloadFailed      = "download_failed",       Failed,      false,
        "The git subprocess could not clone or fetch the requested repository or revision, or Omarchy's plugin add could not add the bar widget's repository or added a plugin that is not the widget.", specs::DOWNLOAD_FAILED;
    /// Retryable for 5xx only; see [`Error::http_status`].
    HttpStatus          = "http_status",           Failed,      false,
        "A host answered with an unexpected HTTP status; an instance is retryable for a 5xx status only.", specs::HTTP_STATUS;
    /// Retryable once; see [`Error::hash_mismatch`].
    HashMismatch        = "hash_mismatch",         Failed,      true,
        "Bytes did not match their expected or recorded hash (a download, a backup's file, a cached archive's name); retryable on a download's first attempt or a damaged cached archive, never a backup.", specs::HASH_MISMATCH;
    /// Retryable when raised by re-planning, not by `apply`; see [`Error::plan_stale`].
    PlanStale           = "plan_stale",            Failed,      true,
        "What a command planned or previewed no longer matches the state it would change; an instance is retryable when re-planning raised it, never under `--if-match`.", specs::PLAN_STALE;
    Offline             = "offline",               Failed,      false,
        "Offline mode refused an operation that would contact the network.", specs::OFFLINE;
    BadArchive          = "bad_archive",           Failed,      false,
        "An archive is malformed, encrypted, truncated, corrupt or uses unsupported compression.", specs::BAD_ARCHIVE;
    DistributionDisabled = "distribution_disabled", Failed,     false,
        "A source declined to distribute a file to third-party clients; reserved: no command raises it yet.", specs::DISTRIBUTION_DISABLED;
    SourceDisabled      = "source_disabled",       Failed,      false,
        "The requested source is disabled, unavailable in this build, or requires a git binary this command cannot use.", specs::SOURCE_DISABLED;
    AuthRequired        = "auth_required",         Failed,      false,
        "A configured credential cannot be read or used, or a requested credential provider is unavailable.", specs::AUTH_REQUIRED;
    AuthRejected        = "auth_rejected",         Failed,      false,
        "A service rejected the credential, or the configured credential command failed.", specs::AUTH_REJECTED;
    StateCorrupt        = "state_corrupt",         Failed,      false,
        "A configuration, state file, snapshot or journal is unreadable, inconsistent or cannot be safely recovered.", specs::STATE_CORRUPT;
    Io                  = "io",                    Failed,      false,
        "A filesystem operation failed, or files changed too often to finish a consistent backup; an instance is retryable only when `WTF/` changed while a backup copied it.", specs::IO;
    Internal            = "internal",              Failed,      false,
        "An internal invariant, unexpected recovery state or panic stopped the command.", specs::INTERNAL;
    /// `doctor --only` names only checks that need the network, without `--online`
    /// (doctor exit 6).
    OnlineRequired      = "online_required",       Failed,      false,
        "A doctor selection needs the network and `--online` was not given.", specs::ONLINE_REQUIRED;
    /// A doctor run refused before changing anything (doctor exit 4, M4-D40).
    DoctorRefused       = "doctor_refused",        Refused,     false,
        "The doctor refused before changing anything: a missing `--force`, a conflict, too many actions, an over-budget selection or another safety precondition.", specs::DOCTOR_REFUSED;
}

impl ErrorCode {
    /// An open JSON Schema fragment of the own and shared details keys.
    pub fn details_schema(self) -> serde_json::Value {
        specs::details_schema(self)
    }

    /// Match own and shared keys strictly, rejecting undeclared details.
    pub fn check_details(self, details: &serde_json::Value) -> std::result::Result<(), Mismatch> {
        specs::check_details(self, details)
    }

    /// Sorted key positions from the own specification and shared wrappers.
    pub fn declared_detail_paths(self) -> Vec<String> {
        specs::declared_detail_paths(self)
    }

    /// The codes whose construction sites decide retryability per instance: each one's
    /// meaning says when an instance is retryable.
    pub const CONDITIONALLY_RETRYABLE: &[ErrorCode] = &[
        ErrorCode::Network,
        ErrorCode::HttpStatus,
        ErrorCode::HashMismatch,
        ErrorCode::PlanStale,
        ErrorCode::Io,
    ];

    /// The code's retryability as the registry publishes it: `Conditional` for
    /// [`Self::CONDITIONALLY_RETRYABLE`], else `Fixed` at the code's default. An error
    /// instance keeps its own boolean `retryable`.
    pub const fn retryability(self) -> Retryability {
        let mut index = 0;
        while index < Self::CONDITIONALLY_RETRYABLE.len() {
            if Self::CONDITIONALLY_RETRYABLE[index] as u8 == self as u8 {
                return Retryability::Conditional(ConditionalTag::Conditional);
            }
            index += 1;
        }
        Retryability::Fixed(self.default_retryable())
    }
}

/// Whether a code's errors can be retried, as the registry publishes it (`capabilities`,
/// `robot-docs errors`, the manifest): `true`, `false`, or `"conditional"` where each
/// instance decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Retryability {
    Fixed(bool),
    Conditional(ConditionalTag),
}

/// The one string of [`Retryability::Conditional`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConditionalTag {
    Conditional,
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.wire())
    }
}

// ---------------------------------------------------------------------------------------
// Warning codes.

macro_rules! warning_codes {
    ($($(#[$doc:meta])* $variant:ident = $wire:literal, $meaning:literal;)+) => {
        /// A stable warning code.
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
            JsonSchema,
        )]
        pub enum WarningCode {
            $($(#[$doc])* #[serde(rename = $wire)] $variant,)+
            /// A per-item failure mirrored into `warnings` during partial success. Its
            /// wire name is the error's.
            #[serde(untagged)]
            Item(ErrorCode),
        }

        impl WarningCode {
            /// The plain warning codes (every variant except [`WarningCode::Item`]).
            pub const ALL: &[WarningCode] = &[$(Self::$variant,)+];

            /// The snake_case wire name.
            pub const fn wire(self) -> &'static str {
                match self {
                    $(Self::$variant => $wire,)+
                    Self::Item(code) => code.wire(),
                }
            }

            /// What the code reports, in one sentence; item warnings use their error's meaning.
            pub const fn meaning(self) -> &'static str {
                match self {
                    $(Self::$variant => $meaning,)+
                    Self::Item(code) => code.meaning(),
                }
            }
        }
    };
}

#[rustfmt::skip]
warning_codes! {
    JournalRecovered            = "journal_recovered",
        "An interrupted transaction was finished or rolled back.";
    DelegatedRecovery           = "delegated_recovery",
        "A doctor fix finished an interrupted transaction through the engine's own recovery, as its preview disclosed.";
    JournalPending              = "journal_pending",
        "An interrupted transaction waits for the next change command, or cannot be recovered by this omaddons and is left as it is.";
    TxInProgress                = "tx_in_progress",
        "Another omaddons process is committing a transaction.";
    AtomicSwapUnavailable       = "atomic_swap_unavailable",
        "The filesystem lacks atomic exchange, so the change used two journaled renames.";
    ReloadRequired              = "reload_required",
        "The running client picks the change up only after a `/reload` (a replacement that keeps its loaded TOC) or a restart (anything else, a new addon folder included); the fix says which.";
    SavedVariablesDeferred      = "saved_variables_deferred",
        "SavedVariables could not be restored because the client was running, its state was unknown, or recovery could not finish the write.";
    /// SavedVariables in a `WTF/` reached through a symlink outside the client
    /// directory: never snapshotted or written.
    SavedVariablesOutOfScope    = "saved_variables_out_of_scope",
        "SavedVariables are outside the client through a symlink or under paths with conflicting case, so they were neither snapshotted nor written.";
    /// The process table could not be read, so every client is treated as running.
    RunningUnknown              = "running_unknown",
        "The process table could not be read reliably, so every client is treated as running.";
    SnapshotCapExceeded         = "snapshot_cap_exceeded",
        "Protected transaction snapshots alone exceed the configured size cap.";
    /// Retention after a commit failed; the transaction itself stands.
    RetentionFailed             = "retention_failed",
        "Retention failed after a committed change or a completed backup, which still stands.";
    OutOfDate                   = "out_of_date",
        "The addon loads only with out-of-date addons enabled because its interface is old or its client-specific game type admits an off-range interface.";
    /// An archive's folder built for other clients only was left out of an install
    /// whose addon is built for this client.
    FolderLeftOut               = "folder_left_out",
        "An install left out an archive folder built only for other clients while installing the addon itself.";
    /// An addon installed under `--any-flavor` although its publisher labeled the file
    /// for other clients, or its folders target other clients; the message names what.
    AnyFlavor                   = "any_flavor",
        "The install used `--any-flavor` to accept publisher metadata or interfaces that did not target this client.";
    /// A GitHub repository's newest release had no build for this client, so an older
    /// one, the newest that declares it, was installed.
    OlderReleaseForClient       = "older_release_for_client",
        "The newest GitHub release had no build for this client, so an older release that declares it was installed.";
    MissingDependency           = "missing_dependency",
        "A required addon folder was not installed because it could not be resolved or installed within the dependency policy.";
    TocCommaOnLegacy            = "toc_comma_on_legacy",
        "A legacy client reads only the leading number of a comma-separated interface list.";
    ClientNotLaunchedSincePatch = "client_not_launched_since_patch",
        "The client's `Config.wtf` predates its current patch.";
    WidgetOutdated              = "widget_outdated",
        "The bar widget serving this omaddons state was built from different code and remains read-only.";
    /// State is migrated forward on the next write.
    StateVersionOlder           = "state_version_older",
        "A persisted state file uses an older schema and will migrate on its next write.";
    /// Writes are refused until omaddons is upgraded.
    StateVersionNewer           = "state_version_newer",
        "A persisted state file uses a newer schema, so this binary refuses to write it.";
    ConfigUnknownKey            = "config_unknown_key",
        "The configuration contains an unknown key that was ignored.";
    UnknownFlavor               = "unknown_flavor",
        "A discovered client has an unrecognized flavor or family and no family override.";
    DiscoveryTruncated          = "discovery_truncated",
        "Discovery reached its directory budget before scanning every candidate location.";
    TargetKeyDuplicate          = "target_key_duplicate",
        "Two clients carry the same identity marker.";
    CatalogOverrideInvalid      = "catalog_override_invalid",
        "A catalog override file was invalid and was skipped as a whole.";
    OwnershipTransferred        = "ownership_transferred",
        "A folder or addon passed from its previous managed owner to another: `--force` transferred it, or `sync --prune` replaced an addon whose entry names another source.";
    /// A credential file other users can read.
    CredentialFileMode          = "credential_file_mode",
        "A credential file is readable by users other than its owner.";
    /// A pinned addon was left at its pinned release; nothing was installed.
    AddonPinned                 = "addon_pinned",
        "A pinned addon was left at its recorded release instead of being updated.";
    /// A skipped release (a skip mark on the addon's client) was passed over; the fix
    /// offers that one release again.
    ReleaseSkipped              = "release_skipped",
        "A skipped release was passed over; the fix offers it again.";
    /// A skipped release was installed because a request named its version, so the
    /// marks that covered it are gone; undoing that install puts them back.
    SkipLifted                  = "skip_lifted",
        "A skipped release was installed because it was named, so its skip mark is gone.";
    /// An answer came from remembered release metadata, not from the source now.
    StaleCheck                  = "stale_check",
        "An answer came from stored metadata rather than a fresh source response.";
    /// `addons.toml` has a key omaddons does not know; it is ignored.
    DesiredUnknownKey           = "desired_unknown_key",
        "The desired-state file contains an unknown key that was ignored.";
    /// An `addons.toml` `[target.<id>]` section names no known client; it is skipped.
    DesiredUnknownTarget        = "desired_unknown_target",
        "A desired-state target section names no known client, so its entries were skipped.";
    /// An adopted addon's name was taken on its target: it is recorded as
    /// `<name> (<primary folder>)`.
    AdoptNameChanged            = "adopt_name_changed",
        "An adopted addon was recorded under a qualified name because another addon already had its name.";
    /// `export`: a registered client whose dir is gone was exported from its records.
    ExportMissingTarget         = "export_missing_target",
        "A registered client whose directory is unavailable was exported from its stored records.";
    /// `export`: an addon from a local file or directory was not exported.
    ExportLocalSource           = "export_local_source",
        "An addon installed from a local file or folder was left out of the desired-state export.";
    /// Files of a replaced folder had changed on disk; undo brings them back.
    LocalChangesReplaced        = "local_changes_replaced",
        "An install or update replaced locally changed files and kept them in its undo snapshot.";
    /// A transaction moved folders that exist nowhere else into its snapshot: undo can
    /// restore them only until retention prunes it.
    SnapshotOnlyCopy            = "snapshot_only_copy",
        "A transaction snapshot holds the only remaining copy of replaced or removed folders until retention prunes it.";
    /// `sync --locked`: entries with neither a version nor an archive hash installed their
    /// newest release.
    NotLocked                   = "not_locked",
        "A locked synchronization installed the newest release for entries that recorded neither a version nor an archive hash.";
    /// A removed addon is still required by addons that stay; undo brings it back.
    StillRequired               = "still_required",
        "A removed or reverted addon is still required by addons that remain installed.";
    /// Addons installed as dependencies that nothing requires any more.
    OrphanedDependency          = "orphaned_dependency",
        "An addon installed as a dependency is no longer required by any installed addon.";
    /// A newly installed addon's other folder (a bridge or plugin) works with an addon
    /// that is not installed; nothing is installed for it.
    BridgeDependency            = "bridge_dependency",
        "A newly installed addon's bridge or plugin expects another addon that is not installed.";
    /// Two or more targets share one AddOns directory (a symlink): each keeps its own
    /// records, so a folder one of them records is class `shared` on the others.
    TargetAddonsShared          = "target_addons_shared",
        "Several clients share one AddOns directory while keeping separate management records.";
    /// Lines of `history.jsonl` that are not cut-short writes did not read: their
    /// transactions are lost to `history` and `undo`.
    HistoryLinesSkipped         = "history_lines_skipped",
        "Unreadable complete history lines were skipped, so their transactions cannot be listed or undone.";
    /// A download installed without the hash its source normally publishes; TLS
    /// protected the transfer, and the TOCs were verified.
    DownloadUnverified          = "download_unverified",
        "A download installed without a usable source hash; TLS protected the transfer and its TOCs were verified.";
    /// A settings change was made, but its history line could not be written.
    HistoryNotRecorded          = "history_not_recorded",
        "A settings change or backup completed but its history line could not be written.";
    /// A backup's files were byte-copied, some or all: the filesystem could not clone
    /// them, so they take their full size on disk.
    BackupCopied                = "backup_copied",
        "Some or all backup files were byte-copied because the filesystem could not clone them.";
    /// `WTF/` changed while it was copied, again on a second capture: the backup is
    /// `best_effort`.
    BackupUnsettled             = "backup_unsettled",
        "`WTF/` changed during both capture attempts, so the backup is best effort rather than a stable checkpoint.";
    /// The free space beside a client's backups is below `limits.backup_min_free_mb`.
    BackupSpaceLow              = "backup_space_low",
        "A client's backups have less than the required free space, or automatic byte copies would exceed their budget.";
    /// A BugGrabber file could not be read completely (being written, over a cap or
    /// bound, or damaged): counts are from what was read.
    ErrorsPartial               = "errors_partial",
        "A BugGrabber file could not be read completely, so the reported counts cover only the data read.";
    /// An interrupted restore was rolled back; what it had displaced, which no other copy
    /// held, is kept as a `recovered` backup.
    RestoreRolledBack           = "restore_rolled_back",
        "An interrupted settings restore was rolled back and uniquely held displaced data was preserved as a recovered backup.";
    /// A restore kept no `before_restore` backup (the filesystem cannot clone, or there
    /// was no `WTF/`): the transaction's snapshot keeps the old `WTF/` until retention.
    BeforeRestoreSkipped        = "before_restore_skipped",
        "A restore made no before-restore backup because cloning was unavailable or no live `WTF/` existed.";
    /// An automatic backup failed; the change went ahead without it.
    AutoBackupFailed            = "auto_backup_failed",
        "The automatic backup before a change failed, but the change proceeded without it.";
    /// The widget is installed, but Omarchy's shell could not be told to put it on the
    /// bar (no desktop session, or the shell is not running).
    OmarchyShellUnreachable     = "omarchy_shell_unreachable",
        "The widget's files changed, but Omarchy's shell could not update its placement on the bar.";
    /// `-t all` selected the client whose id is `all`, not every client: the id wins over
    /// the keyword.
    TargetIdReserved            = "target_id_reserved",
        "`-t all` selected a client whose id is `all` because a client id takes precedence over the keyword.";
    /// A dry run did not store its plan; the preview and its binding token stand.
    PlanNotStored               = "plan_not_stored",
        "A dry run could not store its plan, but its preview and binding token remain valid.";
}

impl fmt::Display for WarningCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.wire())
    }
}

#[cfg(test)]
pub(crate) mod sentence;

// ---------------------------------------------------------------------------------------
// Suggestions and command hints.

/// The default fix of an `internal` error: the doctor, which isolates every check and
/// names what is broken (M4-D53, which retires DEC-5's `omaddons status`).
pub fn internal_fix() -> Suggestion {
    Suggestion::command(["omaddons", "doctor"])
}

/// What an internal error says when no command is left to suggest.
const BUG_REPORT: &str =
    "this is a bug in omaddons: report the message above with the output of omaddons --version";

/// The fix for an internal error raised while `command` ran with `argv`, never the
/// failing command itself (M4-D53):
/// - `status` → `status --cached` (no discovery, no network); `status --cached` → a report;
/// - every `doctor` path → `status --cached`, which runs the doctor's cheap checks without
///   a run directory (`doctor health`, which M4-D53 named, was dropped);
/// - any other command, and a panic before the command is known → `omaddons doctor`.
///
/// Following the fixes always ends in a report, within three hops, and never repeats an
/// argv: `list` → `doctor` → `status --cached` → the report.
pub fn internal_fix_for(command: &str, argv: &[String]) -> Suggestion {
    let cached = || Suggestion::command(["omaddons", "status", "--cached"]);
    match command {
        "status" if !argv.iter().any(|a| a == "--cached") => cached(),
        "status" => Suggestion::text(BUG_REPORT),
        c if c == "doctor" || c.starts_with("doctor ") => cached(),
        _ => internal_fix(),
    }
}

/// An executable suggestion: a shell-quoted display string plus the argv that runs it,
/// or a non-CLI instruction (`/reload in game`) with no argv. The display is never
/// empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Suggestion {
    display: String,
    argv: Option<Vec<String>>,
}

impl Suggestion {
    /// An `omaddons …` command. The display is `shell_words::join(argv)`.
    pub fn command<I, S>(argv: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let argv: Vec<String> = argv.into_iter().map(Into::into).collect();
        debug_assert!(
            argv.first().is_some_and(|a| a == "omaddons"),
            "suggested argv must start with omaddons: {argv:?}"
        );
        if argv.is_empty() {
            return internal_fix();
        }
        Self {
            display: shell_words::join(&argv),
            argv: Some(argv),
        }
    }

    /// A non-CLI fix such as `/reload in game`. An empty display falls back to
    /// [`internal_fix`].
    pub fn text(display: impl Into<String>) -> Self {
        let display = display.into();
        if display.trim().is_empty() {
            return internal_fix();
        }
        Self {
            display,
            argv: None,
        }
    }

    pub fn display(&self) -> &str {
        &self.display
    }

    /// `None` for non-CLI fixes.
    pub fn argv(&self) -> Option<&[String]> {
        self.argv.as_deref()
    }
}

impl fmt::Display for Suggestion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display)
    }
}

/// A recommended next command in an envelope's `commands` list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CommandHint {
    action: Action,
    command: String,
    argv: Vec<String>,
    destructive: bool,
}

impl CommandHint {
    /// `argv` must start with `omaddons`; `command` is its shell-quoted display and
    /// `destructive` the action's default.
    pub fn new<I, S>(action: Action, argv: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let argv: Vec<String> = argv.into_iter().map(Into::into).collect();
        debug_assert!(
            argv.first().is_some_and(|a| a == "omaddons"),
            "command argv must start with omaddons: {argv:?}"
        );
        Self {
            action,
            command: shell_words::join(&argv),
            argv,
            destructive: action.destructive(),
        }
    }

    /// The hint with `destructive` set for this instance: an `apply` hint is as
    /// destructive as the plan's command.
    #[must_use]
    pub fn with_destructive(mut self, destructive: bool) -> Self {
        self.destructive = destructive;
        self
    }

    pub fn action(&self) -> Action {
        self.action
    }

    pub fn command(&self) -> &str {
        &self.command
    }

    pub fn argv(&self) -> &[String] {
        &self.argv
    }

    pub fn destructive(&self) -> bool {
        self.destructive
    }
}

// ---------------------------------------------------------------------------------------
// Errors.

pub type Result<T> = std::result::Result<T, Error>;

/// A typed failure. Serialized through [`ErrorBody`].
///
/// The data is boxed so `Result<T>` stays one pointer wide (clippy's
/// `result_large_err`); its fields are reached through `Deref`, as in `err.code`.
///
/// There is deliberately no `From<std::io::Error>`: every I/O failure goes through
/// [`Error::io`] with its path and a fix.
#[derive(Debug, Clone, PartialEq, thiserror::Error, Serialize)]
#[serde(into = "ErrorBody")]
#[error("error[{}]: {}", .0.code, .0.message)]
pub struct Error(Box<ErrorData>);

/// The fields of an [`Error`].
#[derive(Debug, Clone, PartialEq)]
pub struct ErrorData {
    pub code: ErrorCode,
    pub message: String,
    pub fix: Suggestion,
    pub alternatives: Vec<Suggestion>,
    pub retryable: bool,
    /// A JSON object; `{}` when there is nothing to add.
    pub details: serde_json::Value,
    /// How a usage fix relates to the typed command. Not serialized.
    pub usage_fix: UsageFix,
    /// The words closest to a selector that named no client. Not serialized.
    pub closest_selectors: Option<ClosestSelectors>,
    /// A stuck journal's fence refused the write (E14): the error is that journal's stop,
    /// never a verdict on what was being written, so no caller may record it as one (a
    /// release candidate that "does not load"). Not serialized.
    pub fenced: Option<Fencing>,
}

/// How a stuck journal's fence refused a write (E14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fencing {
    /// The journal protects what was written: that write alone is refused.
    Path,
    /// The journal's resources cannot be known: every write is refused.
    Closed,
}

impl std::ops::Deref for Error {
    type Target = ErrorData;

    fn deref(&self) -> &ErrorData {
        &self.0
    }
}

impl std::ops::DerefMut for Error {
    fn deref_mut(&mut self) -> &mut ErrorData {
        &mut self.0
    }
}

/// A part of what a run planned, or of its preview's token, that moved: the names
/// every `plan_stale` carries in `details.changed` (rule 6). In token order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StalePart {
    /// The token is another command's.
    Command,
    /// A client's records changed (their generation), or the client registered.
    Targets,
    /// The run would change something else: another release, another set of changes.
    Selection,
    /// What the run saw changed: live folders, files, SavedVariables, a marker, a local
    /// input, the rules or the build.
    Observed,
}

impl StalePart {
    pub const ALL: [Self; 4] = [
        Self::Command,
        Self::Targets,
        Self::Selection,
        Self::Observed,
    ];

    /// The name `details.changed` uses.
    pub const fn wire(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Targets => "targets",
            Self::Selection => "selection",
            Self::Observed => "observed",
        }
    }
}

/// Who raised `plan_stale`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanStaleSource {
    /// Engine step 6 re-planning: retrying replans against the new state.
    Replan,
    /// `apply <plan_id>`: the stored plan can never apply; the fix is its dry-run argv.
    Apply,
    /// The installed release a change was made for is no longer installed (a rollback
    /// whose addon moved on): the same command refuses again, so it is not retryable.
    Moved,
}

/// How a usage fix relates to the command the user typed (M4-D12). Not on the wire:
/// `cli::usage_error` and the tests read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UsageFix {
    /// May name another command (the closest name, a synonym, `help`); a guessed command
    /// that changes something is offered as its help (`subcommand_fix`).
    #[default]
    Guess,
    /// The user's own command, kept: only a client word moved into -t (M4-D12) or a
    /// selector corrected (M4-D14). Never demoted to help; it must still parse.
    UserVerb,
}

/// The words closest to a selector that named no client (M4-D14), best first, for the
/// command boundary to put into the user's argv
/// (`discover::registry::fix_with_closest_selector`). In process only: `ErrorBody` does
/// not copy it, so it never reaches the wire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosestSelectors {
    /// The selector exactly as given (the raw `-t`, `--from` or `--to` value).
    pub typed: String,
    /// Never empty.
    pub closest: Vec<String>,
}

impl Error {
    pub fn new(code: ErrorCode, message: impl Into<String>, fix: Suggestion) -> Self {
        Self(Box::new(ErrorData {
            code,
            message: message.into(),
            fix,
            alternatives: Vec::new(),
            retryable: code.default_retryable(),
            details: serde_json::Value::Object(serde_json::Map::new()),
            usage_fix: UsageFix::Guess,
            closest_selectors: None,
            fenced: None,
        }))
    }

    /// Marks the error as a fence's refusal ([`ErrorData::fenced`]).
    #[must_use]
    pub fn fenced(mut self, how: Fencing) -> Self {
        self.0.fenced = Some(how);
        self
    }

    /// Marks the fix as the user's own command, kept ([`UsageFix::UserVerb`]).
    #[must_use]
    pub fn user_verb(mut self) -> Self {
        self.usage_fix = UsageFix::UserVerb;
        self
    }

    /// Records the words closest to `typed` ([`ClosestSelectors`]); nothing when `closest`
    /// is empty.
    #[must_use]
    pub fn closest_selectors(mut self, typed: &str, closest: Vec<String>) -> Self {
        self.closest_selectors = (!closest.is_empty()).then(|| ClosestSelectors {
            typed: typed.to_owned(),
            closest,
        });
        self
    }

    #[must_use]
    pub fn alternative(mut self, suggestion: Suggestion) -> Self {
        self.alternatives.push(suggestion);
        self
    }

    #[must_use]
    pub fn details(mut self, details: serde_json::Value) -> Self {
        self.details = details;
        self
    }

    #[must_use]
    pub fn retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    /// A bug or an impossible state. The fix is [`internal_fix`].
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message, internal_fix())
    }

    /// An I/O failure on `path`. `details.path` carries the path.
    pub fn io(path: &Path, err: &std::io::Error, fix: Suggestion) -> Self {
        Self::new(ErrorCode::Io, format!("{}: {err}", path.display()), fix)
            .details(serde_json::json!({ "path": path.display().to_string() }))
    }

    /// An unexpected HTTP status; retryable for 5xx only. `details.status` carries it.
    pub fn http_status(status: u16, message: impl Into<String>, fix: Suggestion) -> Self {
        Self::new(ErrorCode::HttpStatus, message, fix)
            .retryable(status >= 500)
            .details(serde_json::json!({ "status": status }))
    }

    /// Retryable when raised by re-planning, not when raised by `apply`. `changed` names
    /// the parts that moved, `details.changed` on every `plan_stale` (rule 6); it is
    /// empty only for a stored plan refused for itself (`details.reason`).
    pub fn plan_stale(
        source: PlanStaleSource,
        changed: &[StalePart],
        message: impl Into<String>,
        fix: Suggestion,
    ) -> Self {
        let names: Vec<&str> = changed.iter().map(|part| part.wire()).collect();
        Self::new(ErrorCode::PlanStale, message, fix)
            .retryable(source == PlanStaleSource::Replan)
            .details(serde_json::json!({ "changed": names }))
    }

    /// `details` with `extra`'s keys added (both objects), keeping the keys already set:
    /// what a constructor that sets its own key (`plan_stale`'s `changed`) is given more by.
    #[must_use]
    pub fn extend_details(mut self, extra: serde_json::Value) -> Self {
        match (self.details.as_object_mut(), extra) {
            (Some(details), serde_json::Value::Object(extra)) => {
                for (key, value) in extra {
                    details.entry(key).or_insert(value);
                }
            }
            (_, extra) => self.details = extra,
        }
        self
    }

    /// A downloaded file did not match its expected hash; retryable on the first
    /// attempt (counting from 1) only.
    pub fn hash_mismatch(attempt: u8, message: impl Into<String>, fix: Suggestion) -> Self {
        Self::new(ErrorCode::HashMismatch, message, fix).retryable(attempt <= 1)
    }

    /// A rate limit with a known reset time, carried as `details.reset_at` (RFC 3339).
    pub fn rate_limited(
        reset_at: jiff::Timestamp,
        message: impl Into<String>,
        fix: Suggestion,
    ) -> Self {
        Self::new(ErrorCode::RateLimited, message, fix)
            .details(serde_json::json!({ "reset_at": reset_at.to_string() }))
    }

    pub fn exit(&self) -> Exit {
        self.code.exit()
    }
}

/// The wire form of an [`Error`]: `fix` is the display string and `fix_argv` its argv.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ErrorBody {
    pub code: ErrorCode,
    pub message: String,
    pub fix: String,
    pub fix_argv: Option<Vec<String>>,
    pub alternatives: Vec<Suggestion>,
    pub retryable: bool,
    pub details: serde_json::Value,
}

impl From<Error> for ErrorBody {
    fn from(error: Error) -> Self {
        let error = *error.0;
        Self {
            code: error.code,
            message: error.message,
            fix: error.fix.display,
            fix_argv: error.fix.argv,
            alternatives: error.alternatives,
            retryable: error.retryable,
            details: error.details,
        }
    }
}

/// An error's schema: one variant per code, discriminated by `code`, each with that code's
/// typed `details` (M4-D10). Every `ErrorBody` (the envelope's `error`, a
/// `TargetResult.error` inside `data`) and every `Error` (through its impl below) carries
/// it.
#[cfg(feature = "schemas")]
impl JsonSchema for ErrorBody {
    fn schema_name() -> Cow<'static, str> {
        "ErrorBody".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let alternatives = generator.subschema_for::<Vec<Suggestion>>();
        let variants: Vec<serde_json::Value> = ErrorCode::ALL
            .iter()
            .map(|code| error_variant_value(*code, &alternatives))
            .collect();
        schemars::json_schema!({ "oneOf": variants })
    }
}

/// One code's variant of the error union; `alternatives` is the schema of the
/// suggestions list, as the generator that holds `Suggestion` renders it.
#[cfg(feature = "schemas")]
pub fn error_variant_value(code: ErrorCode, alternatives: &Schema) -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "description": code.meaning(),
        "properties": {
            "code": {"type": "string", "const": code.wire()},
            "message": {"type": "string"},
            "fix": {"type": "string"},
            "fix_argv": {"type": ["array", "null"], "items": {"type": "string"}},
            "alternatives": alternatives,
            "retryable": {"type": "boolean"},
            "details": code.details_schema(),
        },
        "required": ["code", "message", "fix", "fix_argv", "alternatives", "retryable", "details"],
    })
}

/// An `Error`'s schema is its wire body's. Written by hand because schemars derives the
/// deserialize contract by default, which `#[serde(into)]` does not affect.
#[cfg(feature = "schemas")]
impl JsonSchema for Error {
    fn schema_name() -> Cow<'static, str> {
        "Error".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        ErrorBody::json_schema(generator)
    }
}

// ---------------------------------------------------------------------------------------
// Warnings.

/// A non-fatal finding attached to an outcome. Serialized through [`WarningBody`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(into = "WarningBody", from = "WarningBody")]
pub struct Warning {
    pub code: WarningCode,
    pub message: String,
    pub fix: Option<Suggestion>,
    /// The ids of the clients it is about, sorted and unique; empty when it names none.
    pub targets: Vec<String>,
}

impl Warning {
    pub fn new(code: WarningCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            fix: None,
            targets: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_fix(mut self, fix: Suggestion) -> Self {
        self.fix = Some(fix);
        self
    }

    /// The clients it is about, by id (omad-5cg5): what lets a reader place it without
    /// reading its message. Sorted and unique.
    #[must_use]
    pub fn about<S: Into<String>>(mut self, ids: impl IntoIterator<Item = S>) -> Self {
        self.targets.extend(ids.into_iter().map(Into::into));
        self.targets.sort();
        self.targets.dedup();
        self
    }

    /// A per-item failure mirrored into `warnings` during partial success: the error's
    /// code, message and fix.
    pub fn item(error: &Error) -> Self {
        Self {
            code: WarningCode::Item(error.code),
            message: error.message.clone(),
            fix: Some(error.fix.clone()),
            targets: Vec::new(),
        }
    }
}

/// The wire form of a [`Warning`]. `fix` and `fix_argv` are always present, `null`
/// when absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WarningBody {
    pub code: WarningCode,
    pub message: String,
    pub fix: Option<String>,
    pub fix_argv: Option<Vec<String>>,
    /// The ids of the clients it is about (`unknown_flavor`'s client, both clients of a
    /// `target_key_duplicate`, every client sharing an AddOns folder, …), sorted; empty
    /// when it names none. A file an older omaddons wrote reads as empty.
    #[serde(default)]
    pub targets: Vec<String>,
}

impl From<Warning> for WarningBody {
    fn from(warning: Warning) -> Self {
        let (fix, fix_argv) = match warning.fix {
            Some(fix) => (Some(fix.display), fix.argv),
            None => (None, None),
        };
        Self {
            code: warning.code,
            message: warning.message,
            fix,
            fix_argv,
            targets: warning.targets,
        }
    }
}

impl From<WarningBody> for Warning {
    /// A blank `fix` loads as no fix, so a loaded warning never carries an empty display.
    fn from(body: WarningBody) -> Self {
        let fix = body
            .fix
            .filter(|display| !display.trim().is_empty())
            .map(|display| Suggestion {
                display,
                argv: body.fix_argv,
            });
        Self {
            code: body.code,
            message: body.message,
            fix,
            targets: body.targets,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::collections::{BTreeMap, HashSet};

    #[test]
    fn process_exit_codes() {
        for &exit in Exit::ALL {
            assert_eq!(
                ProcessExit::General(exit).code(),
                exit.code(),
                "general {}",
                exit.name()
            );
            assert_eq!(ProcessExit::from(exit), ProcessExit::General(exit));
        }
        for &exit in crate::doctor::exit::Exit::ALL {
            assert_eq!(
                ProcessExit::Doctor(exit).code(),
                exit.code(),
                "doctor {}",
                exit.name()
            );
            assert_eq!(ProcessExit::from(exit), ProcessExit::Doctor(exit));
        }
    }

    #[test]
    fn every_code_has_a_one_sentence_meaning() {
        let meanings = ErrorCode::ALL
            .iter()
            .map(|code| (code.wire(), code.meaning()))
            .chain(
                WarningCode::ALL
                    .iter()
                    .map(|code| (code.wire(), code.meaning())),
            );
        for (wire, meaning) in meanings {
            let result = sentence::check(meaning);
            assert_eq!(
                result,
                Ok(()),
                "{wire}: {meaning:?} breaks the meaning style: {result:?}"
            );
        }
    }

    #[test]
    fn meanings_are_distinct() {
        let meanings = ErrorCode::ALL
            .iter()
            .map(|code| (code.wire(), code.meaning()))
            .chain(
                WarningCode::ALL
                    .iter()
                    .map(|code| (code.wire(), code.meaning())),
            );
        let mut seen = BTreeMap::new();
        for (wire, meaning) in meanings {
            let previous = seen.insert(meaning, wire);
            assert!(
                previous.is_none(),
                "{wire} and {previous:?} share the meaning {meaning:?}"
            );
        }
    }

    #[test]
    fn item_warnings_take_their_error_meaning() {
        for code in ErrorCode::ALL {
            assert_eq!(
                WarningCode::Item(*code).meaning(),
                code.meaning(),
                "{}: item warning meaning",
                code.wire()
            );
        }
    }

    #[test]
    fn conditional_codes_say_when_in_their_meaning() {
        for code in ErrorCode::CONDITIONALLY_RETRYABLE {
            assert!(
                code.meaning().contains("retryable"),
                "{}: conditional retryability absent from {:?}",
                code.wire(),
                code.meaning()
            );
        }
    }

    #[test]
    fn action_descriptions_are_one_sentence() {
        for action in Action::ALL {
            // A2 separately enforces descriptions without trailing punctuation; test
            // their sentence content with its terminator without changing that API.
            let sentence = format!("{}.", action.description());
            let result = sentence::check(&sentence);
            assert_eq!(
                result,
                Ok(()),
                "{action:?}: {sentence:?} breaks the sentence style: {result:?}"
            );
        }
    }

    #[test]
    fn readme_warning_count_matches_registry() {
        let header = format!(
            "<summary><strong>Every warning code ({})</strong></summary>",
            WarningCode::ALL.len()
        );
        assert!(
            include_str!("../README.md")
                .lines()
                .any(|line| line == header),
            "README must describe the current warning count: {header}"
        );
    }

    /// A hand-written copy of the bead's table: wire name, exit code, default retryable.
    #[rustfmt::skip]
    const EXPECTED: &[(&str, u8, bool)] = &[
        ("usage", 2, false), ("ref_invalid", 2, false), ("desired_state_invalid", 2, false),
        ("target_not_found", 3, false), ("target_ambiguous", 3, false),
        ("ref_ambiguous", 3, false), ("not_found", 3, false), ("not_managed", 3, false),
        ("plan_not_found", 3, false), ("no_compatible_release", 3, false),
        ("game_running", 4, false), ("protected_folder", 4, false),
        ("ownership_conflict", 4, false), ("unmanaged_folder", 4, false),
        ("case_collision", 4, false), ("wrong_flavor", 4, false), ("unsafe_archive", 4, false),
        ("archive_too_large", 4, false), ("undo_conflict", 4, false), ("host_blocked", 4, false),
        ("scope_denied", 4, false), ("state_too_new", 4, false),
        ("filesystem_unsupported", 4, false), ("file_exists", 4, false),
        ("locked", 5, true),
        ("check_failed", 6, false),
        ("network", 1, true), ("rate_limited", 1, true), ("download_failed", 1, false),
        ("http_status", 1, false), ("hash_mismatch", 1, true), ("plan_stale", 1, true),
        ("offline", 1, false), ("bad_archive", 1, false), ("distribution_disabled", 1, false),
        ("source_disabled", 1, false), ("auth_required", 1, false), ("auth_rejected", 1, false),
        ("state_corrupt", 1, false), ("io", 1, false), ("internal", 1, false),
        ("online_required", 1, false), ("doctor_refused", 4, false),
    ];

    /// The top-level keys of a JSON object in serialized order. `serde_json::Value`
    /// sorts keys (no `preserve_order`), so order checks must read the text.
    fn top_level_keys(text: &str) -> Vec<String> {
        struct Keys(Vec<String>);
        impl<'de> Deserialize<'de> for Keys {
            fn deserialize<D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> std::result::Result<Self, D::Error> {
                struct Visitor;
                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = Keys;
                    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                        f.write_str("a JSON object")
                    }
                    fn visit_map<A: serde::de::MapAccess<'de>>(
                        self,
                        mut map: A,
                    ) -> std::result::Result<Keys, A::Error> {
                        let mut keys = Vec::new();
                        while let Some((key, serde::de::IgnoredAny)) = map.next_entry()? {
                            keys.push(key);
                        }
                        Ok(Keys(keys))
                    }
                }
                deserializer.deserialize_map(Visitor)
            }
        }
        serde_json::from_str::<Keys>(text).unwrap().0
    }

    fn is_wire_name(s: &str) -> bool {
        s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    }

    #[test]
    fn error_registry_matches_the_table() {
        assert_eq!(ErrorCode::ALL.len(), 43);
        assert_eq!(EXPECTED.len(), 43);
        for (code, &(wire, exit, retryable)) in ErrorCode::ALL.iter().zip(EXPECTED) {
            assert_eq!(code.wire(), wire);
            assert_eq!(code.exit().code(), exit, "{wire}");
            assert_eq!(code.default_retryable(), retryable, "{wire}");
            assert_eq!(serde_json::to_value(code).unwrap(), wire);
            assert_eq!(
                serde_json::from_value::<ErrorCode>(wire.into()).unwrap(),
                *code
            );
        }
    }

    #[test]
    fn exit_dictionary_is_zero_to_six() {
        let names: Vec<(u8, &str)> = Exit::ALL.iter().map(|e| (e.code(), e.name())).collect();
        assert_eq!(
            names,
            [
                (0, "ok"),
                (1, "failed"),
                (2, "usage"),
                (3, "not_found"),
                (4, "refused"),
                (5, "locked"),
                (6, "check_failed"),
            ]
        );
        for exit in Exit::ALL {
            assert_eq!(serde_json::to_value(exit).unwrap(), exit.name());
            assert!(!exit.meaning().is_empty());
        }
    }

    #[test]
    fn wire_names_are_unique_and_snake_case() {
        let mut seen = HashSet::new();
        let errors = ErrorCode::ALL.iter().map(|c| c.wire());
        let warnings = WarningCode::ALL.iter().map(|c| c.wire());
        for wire in errors.chain(warnings) {
            assert!(is_wire_name(wire), "{wire}");
            assert!(seen.insert(wire), "duplicate wire name {wire}");
        }
        assert_eq!(WarningCode::ALL.len(), 57);
        assert_eq!(WarningCode::TargetIdReserved.wire(), "target_id_reserved");
        for code in WarningCode::ALL {
            assert_eq!(serde_json::to_value(code).unwrap(), code.wire());
        }
    }

    #[test]
    fn item_warnings_use_the_error_wire_name() {
        let item = WarningCode::Item(ErrorCode::NoCompatibleRelease);
        assert_eq!(item.wire(), "no_compatible_release");
        assert_eq!(serde_json::to_value(item).unwrap(), "no_compatible_release");
        let back: WarningCode = serde_json::from_value("no_compatible_release".into()).unwrap();
        assert_eq!(back, item);
        let plain: WarningCode = serde_json::from_value("reload_required".into()).unwrap();
        assert_eq!(plain, WarningCode::ReloadRequired);

        let error = Error::new(
            ErrorCode::NoCompatibleRelease,
            "b has no release for retail",
            Suggestion::command(["omaddons", "info", "b"]),
        );
        let warning = Warning::item(&error);
        assert_eq!(warning.code.wire(), "no_compatible_release");
        assert_eq!(
            warning.fix.as_ref().map(Suggestion::display),
            Some("omaddons info b")
        );
    }

    #[test]
    fn context_dependent_retryability() {
        let fix = || Suggestion::command(["omaddons", "status"]);
        assert!(Error::http_status(503, "x", fix()).retryable);
        assert!(Error::http_status(500, "x", fix()).retryable);
        assert!(!Error::http_status(404, "x", fix()).retryable);
        let observed = [StalePart::Observed];
        assert!(Error::plan_stale(PlanStaleSource::Replan, &observed, "x", fix()).retryable);
        assert!(!Error::plan_stale(PlanStaleSource::Apply, &observed, "x", fix()).retryable);
        assert!(Error::hash_mismatch(1, "x", fix()).retryable);
        assert!(!Error::hash_mismatch(2, "x", fix()).retryable);
        assert!(Error::new(ErrorCode::Locked, "x", fix()).retryable);
        assert!(!Error::new(ErrorCode::Usage, "x", fix()).retryable);
        assert_eq!(Error::http_status(503, "x", fix()).details["status"], 503);
    }

    #[test]
    fn closest_selectors_stay_in_process() {
        let error = || {
            Error::new(
                ErrorCode::TargetNotFound,
                "m",
                Suggestion::command(["omaddons", "targets"]),
            )
        };
        let marked = error().closest_selectors("retial", vec!["retail".into()]);
        assert_eq!(
            serde_json::to_string(&marked).unwrap(),
            serde_json::to_string(&error()).unwrap()
        );
        assert_eq!(
            marked.closest_selectors,
            Some(ClosestSelectors {
                typed: "retial".into(),
                closest: vec!["retail".into()],
            })
        );
        assert_eq!(
            error().closest_selectors("x", vec![]).closest_selectors,
            None
        );
    }

    #[test]
    fn user_verb_marks_the_error_and_never_reaches_the_wire() {
        let error = || {
            Error::new(
                ErrorCode::Usage,
                "'retail' is a client, not a command; the client goes in -t",
                Suggestion::command(["omaddons", "update", "-t", "retail"]),
            )
            .details(serde_json::json!({ "target": "retail", "command": "update" }))
        };
        let (guess, kept) = (error(), error().user_verb());
        assert_eq!(guess.usage_fix, UsageFix::Guess);
        assert_eq!(kept.usage_fix, UsageFix::UserVerb);
        assert_eq!(
            serde_json::to_string(&kept).unwrap(),
            serde_json::to_string(&guess).unwrap()
        );
    }

    #[test]
    fn suggestions_are_shell_quoted_and_round_trip() {
        let fix = Suggestion::command(["omaddons", "install", "my addon", "-t", "retail"]);
        assert_eq!(fix.display(), "omaddons install 'my addon' -t retail");
        let hostile = [
            "omaddons",
            "install",
            "a b",
            "$(rm -rf x)",
            "it's",
            "!x",
            "back\\slash",
            "\"dq\"",
            "",
        ];
        let fix = Suggestion::command(hostile);
        assert_eq!(shell_words::split(fix.display()).unwrap(), hostile);
        assert_eq!(fix.argv().unwrap(), hostile);
    }

    #[test]
    fn an_internal_fix_never_reruns_the_failing_command() {
        let words =
            |text: &str| -> Vec<String> { text.split_whitespace().map(str::to_owned).collect() };
        // (case, command, argv, the fix's argv, or `None` for the bug-report prose)
        let cases: [(&str, &str, &str, Option<&str>); 13] = [
            (
                "status_plain",
                "status",
                "omaddons status",
                Some("omaddons status --cached"),
            ),
            (
                "status_with_flags",
                "status",
                "omaddons status --check -t retail",
                Some("omaddons status --cached"),
            ),
            ("status_cached", "status", "omaddons status --cached", None),
            (
                "doctor_bare",
                "doctor",
                "omaddons doctor",
                Some("omaddons status --cached"),
            ),
            (
                "doctor_diagnose",
                "doctor diagnose",
                "omaddons doctor diagnose",
                Some("omaddons status --cached"),
            ),
            (
                "doctor_explain",
                "doctor explain",
                "omaddons doctor explain fm-x",
                Some("omaddons status --cached"),
            ),
            (
                "doctor_fix",
                "doctor fix",
                "omaddons doctor fix --dry-run",
                Some("omaddons status --cached"),
            ),
            (
                "doctor_undo",
                "doctor undo",
                "omaddons doctor undo",
                Some("omaddons status --cached"),
            ),
            ("list", "list", "omaddons list", Some("omaddons doctor")),
            (
                "install",
                "install",
                "omaddons install dbm -t retail",
                Some("omaddons doctor"),
            ),
            ("help", "help", "omaddons --json", Some("omaddons doctor")),
            (
                "before_the_command_is_known",
                "omaddons",
                "",
                Some("omaddons doctor"),
            ),
            (
                "doctor_without_a_space",
                "doctors",
                "omaddons doctors",
                Some("omaddons doctor"),
            ),
        ];
        for (case, command, argv, expected) in cases {
            let got = internal_fix_for(command, &words(argv));
            assert_eq!(
                got.argv().map(<[String]>::to_vec),
                expected.map(words),
                "{case}: internal_fix_for({command:?}, {argv:?}) gave {got:?}, expected {expected:?}"
            );
            if expected.is_none() {
                assert_eq!(got.display(), BUG_REPORT, "{case}");
            }
        }
    }

    /// From every command, following the internal fix reaches the bug-report prose within
    /// three hops, each fix parses, none repeats an argv, and the first is never the
    /// command that failed.
    #[test]
    fn following_internal_fixes_reaches_a_report() {
        use clap::Parser;
        for entry in crate::app::COMMANDS {
            let start: Vec<String> = std::iter::once("omaddons")
                .chain(entry.name.split(' '))
                .map(str::to_owned)
                .collect();
            let mut chain = vec![start.clone()];
            let (mut name, mut argv) = (entry.name, start.clone());
            let mut ended = false;
            for _ in 0..3 {
                let fix = internal_fix_for(name, &argv);
                let Some(next) = fix.argv().map(<[String]>::to_vec) else {
                    ended = true;
                    break;
                };
                let parsed = crate::cli::Cli::try_parse_from(&next);
                assert!(
                    parsed.is_ok(),
                    "{}: {next:?} does not parse; {chain:?}",
                    entry.name
                );
                assert!(
                    !chain.contains(&next),
                    "{}: {next:?} repeats; {chain:?}",
                    entry.name
                );
                name = crate::app::command_name(parsed.ok().and_then(|cli| cli.command).as_ref());
                chain.push(next.clone());
                argv = next;
            }
            assert!(
                ended,
                "{}: no report within three hops: {chain:?}",
                entry.name
            );
            assert_ne!(chain.get(1), Some(&start), "{}: reruns itself", entry.name);
        }
    }

    #[test]
    fn suggestions_never_have_an_empty_display() {
        for blank in ["", "   "] {
            let fix = Suggestion::text(blank);
            assert_eq!(fix, internal_fix());
        }
        let reload = Suggestion::text("/reload in game");
        assert_eq!(reload.display(), "/reload in game");
        assert_eq!(reload.argv(), None);
    }

    /// An internal error's default fix is the doctor (M4-D53).
    #[test]
    fn the_internal_default_is_the_doctor() {
        let internal = Error::internal("boom");
        assert_eq!(internal.fix.display(), "omaddons doctor");
        assert_eq!(internal.fix.argv().unwrap(), ["omaddons", "doctor"]);
        assert_eq!(internal.exit(), Exit::Failed);
        assert_eq!(internal.to_string(), "error[internal]: boom");
    }

    /// The `Error::new(ErrorCode::Internal, …)` constructions in `code` whose fix is a
    /// command: the command boundary replaces only [`internal_fix`] itself, so such a fix
    /// would reach the user unchecked. Whitespace and literals do not count.
    fn internal_with_a_command(code: &str) -> Vec<String> {
        let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        let mut found = Vec::new();
        for opening in [
            "Error::new(ErrorCode::Internal,",
            "Error::new(crate::error::ErrorCode::Internal,",
        ] {
            for (at, _) in code.match_indices(opening) {
                let args = &code[at + "Error::new(".len()..];
                let mut depth = 1usize;
                let end = args
                    .char_indices()
                    .find(|&(_, c)| {
                        match c {
                            '(' | '[' | '{' => depth += 1,
                            ')' | ']' | '}' => depth = depth.saturating_sub(1),
                            _ => {}
                        }
                        depth == 0
                    })
                    .map_or(args.len(), |(end, _)| end);
                if args[..end].contains("Suggestion::command(") {
                    found.push(args[..end].to_owned());
                }
            }
        }
        found
    }

    /// Every production `internal` error is built by `Error::internal`, gets its fix from
    /// recovery (a stop), or carries prose: never a command the boundary would not check
    /// (the replay transport's "no fixture" error was one).
    #[test]
    fn internal_errors_are_built_by_error_internal() {
        use crate::source_scan::{Literals, production_code, sources};
        let planted = "fn f() -> Error {\n    Error::new(\n        ErrorCode::Internal,\n        \"x\",\n        Suggestion::command([\"omaddons\", \"status\"]),\n    )\n}";
        let planted = production_code(planted, Literals::Blank).unwrap_or_default();
        assert_eq!(
            internal_with_a_command(&planted).len(),
            1,
            "the scan sees one"
        );
        let prose = "Error::new(ErrorCode::Internal, \"x\", Suggestion::text(\"report it\"))";
        assert!(internal_with_a_command(prose).is_empty(), "prose is fine");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut offending = Vec::new();
        for (path, text) in sources(&root.join("src")) {
            let code = production_code(&text, Literals::Blank).unwrap_or_default();
            for found in internal_with_a_command(&code) {
                offending.push(format!("{}: {found}", path.display()));
            }
        }
        assert!(
            offending.is_empty(),
            "internal errors with a command fix:\n{}",
            offending.join("\n")
        );
    }

    proptest! {
        #[test]
        fn any_argv_round_trips_through_its_display(args in proptest::collection::vec(any::<String>(), 0..6)) {
            let mut argv = vec!["omaddons".to_owned()];
            argv.extend(args);
            let fix = Suggestion::command(argv.clone());
            prop_assert_eq!(shell_words::split(fix.display()).unwrap(), argv);
        }
    }

    #[test]
    fn command_hints_carry_argv_and_display() {
        let hint = CommandHint::new(
            Action::Undo,
            ["omaddons", "undo", "01JB8Q2VA00000000000000000"],
        );
        assert_eq!(
            serde_json::to_string(&hint).unwrap(),
            r#"{"action":"undo","command":"omaddons undo 01JB8Q2VA00000000000000000","argv":["omaddons","undo","01JB8Q2VA00000000000000000"],"destructive":true}"#
        );
    }

    #[test]
    fn a_hint_takes_its_destructiveness_from_its_action() {
        let cases = [
            (
                Action::RemoveOrphans,
                vec!["omaddons", "remove", "Foo", "-t", "retail"],
                true,
            ),
            (
                Action::ForgetTarget,
                vec!["omaddons", "targets", "rm", "classic"],
                true,
            ),
            (Action::Undo, vec!["omaddons", "undo"], true),
            (Action::Install, vec!["omaddons", "install", "Foo"], false),
        ];
        for (action, argv, expected) in cases {
            let hint = CommandHint::new(action, argv);
            assert_eq!(hint.action(), action, "{action:?}: action accessor");
            assert_eq!(
                hint.destructive(),
                expected,
                "{action:?}: default in {hint:?}"
            );
        }
    }

    #[test]
    fn error_and_warning_wire_order() {
        let error = Error::new(
            ErrorCode::TargetAmbiguous,
            "weakauras is compatible with 2 targets",
            Suggestion::command(["omaddons", "install", "weakauras", "-t", "retail"]),
        )
        .alternative(Suggestion::command([
            "omaddons",
            "install",
            "weakauras",
            "-t",
            "forever",
        ]))
        .details(serde_json::json!({ "candidates": ["retail", "forever"] }));
        assert_eq!(
            top_level_keys(&serde_json::to_string(&error).unwrap()),
            [
                "code",
                "message",
                "fix",
                "fix_argv",
                "alternatives",
                "retryable",
                "details"
            ]
        );
        insta::assert_json_snapshot!("target_ambiguous_error", error);

        let warning = Warning::new(WarningCode::ReloadRequired, "retail needs a /reload")
            .with_fix(Suggestion::text("/reload in game"));
        assert_eq!(
            top_level_keys(&serde_json::to_string(&warning).unwrap()),
            ["code", "message", "fix", "fix_argv", "targets"]
        );
        let json = serde_json::to_value(&warning).unwrap();
        assert_eq!(json["fix_argv"], serde_json::Value::Null);
        insta::assert_json_snapshot!("reload_required_warning", warning);

        let bare = serde_json::to_value(Warning::new(WarningCode::UnknownFlavor, "x")).unwrap();
        assert_eq!(bare["fix"], serde_json::Value::Null);
        assert_eq!(bare["fix_argv"], serde_json::Value::Null);
        assert_eq!(bare["targets"], serde_json::json!([]));
        // The clients it is about, sorted and unique (omad-5cg5).
        let about = Warning::new(WarningCode::TargetKeyDuplicate, "x").about([
            "retail@steam",
            "retail",
            "retail",
        ]);
        assert_eq!(
            serde_json::to_value(&about).unwrap()["targets"],
            serde_json::json!(["retail", "retail@steam"])
        );
    }

    /// A warning an older omaddons wrote (a discovery cache, a doctor report) reads with
    /// no clients.
    #[test]
    fn a_warning_without_targets_reads_as_about_none() {
        let old = r#"{"code":"unknown_flavor","message":"x","fix":null,"fix_argv":null}"#;
        let warning: Warning = serde_json::from_str(old).unwrap();
        assert!(warning.targets.is_empty(), "{warning:?}");
    }

    #[test]
    fn warnings_round_trip_and_blank_fixes_load_as_none() {
        let warning = Warning::new(WarningCode::JournalPending, "a journal is pending")
            .with_fix(Suggestion::command(["omaddons", "status"]));
        let back: Warning =
            serde_json::from_value(serde_json::to_value(&warning).unwrap()).unwrap();
        assert_eq!(back, warning);
        let blank: Warning = serde_json::from_value(serde_json::json!({
            "code": "unknown_flavor", "message": "x", "fix": " ", "fix_argv": null
        }))
        .unwrap();
        assert_eq!(blank.fix, None);
    }

    #[test]
    fn errors_stay_one_pointer_wide() {
        assert_eq!(std::mem::size_of::<Error>(), std::mem::size_of::<usize>());
        let mut err = Error::internal("x");
        err.message.push('y');
        assert_eq!(err.message, "xy");
    }

    #[test]
    fn helper_constructors_fill_details() {
        let err = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        let io = Error::io(
            Path::new("/x/AddOns"),
            &err,
            Suggestion::text("check permissions"),
        );
        assert_eq!(io.code, ErrorCode::Io);
        assert_eq!(io.details["path"], "/x/AddOns");
        assert!(io.message.starts_with("/x/AddOns: "), "{}", io.message);

        let reset: jiff::Timestamp = "2026-10-14T22:00:00Z".parse().unwrap();
        let limited = Error::rate_limited(reset, "GitHub rate limit", Suggestion::text("wait"));
        assert_eq!(limited.details["reset_at"], "2026-10-14T22:00:00Z");
        assert!(limited.retryable);
        assert_eq!(
            Error::new(ErrorCode::Usage, "x", internal_fix()).details,
            serde_json::json!({})
        );
    }

    #[test]
    fn error_schema_is_the_wire_body() {
        let schema = serde_json::to_value(schemars::schema_for!(Error)).unwrap();
        for variant in schema["oneOf"].as_array().unwrap() {
            let props = variant["properties"].as_object().unwrap();
            assert!(props.contains_key("fix_argv"), "{variant}");
            assert!(!props.contains_key("argv"), "{variant}");
        }
        let warning = serde_json::to_value(schemars::schema_for!(Warning)).unwrap();
        assert!(
            warning["properties"]
                .as_object()
                .unwrap()
                .contains_key("fix_argv")
        );
    }

    #[test]
    fn error_union_has_one_variant_per_code() {
        let schema = crate::contract::schema::error_schema().to_value();
        let variants = schema["oneOf"].as_array().unwrap();
        assert_eq!(
            variants.len(),
            ErrorCode::ALL.len(),
            "one variant per code: {:?}",
            ErrorCode::ALL
        );
        for (variant, code) in variants.iter().zip(ErrorCode::ALL) {
            let properties = &variant["properties"];
            assert_eq!(
                properties["code"],
                serde_json::json!({"type": "string", "const": code.wire()}),
                "{code}: discriminator: {variant:#}"
            );
            assert_eq!(
                properties["details"],
                code.details_schema(),
                "{code}: details: {variant:#}"
            );
            assert_eq!(
                variant["description"],
                code.meaning(),
                "{code}: meaning: {variant:#}"
            );
        }
    }

    #[test]
    fn error_variant_properties_equal_the_serialized_body() {
        use std::collections::BTreeSet;
        let keys = |value: &serde_json::Value| -> BTreeSet<String> {
            value.as_object().unwrap().keys().cloned().collect()
        };
        let alternatives = Schema::from(true);
        for code in ErrorCode::ALL {
            let body = serde_json::to_value(ErrorBody::from(Error::new(
                *code,
                "m",
                Suggestion::text("f"),
            )))
            .unwrap();
            let variant = error_variant_value(*code, &alternatives);
            let required: BTreeSet<String> = variant["required"]
                .as_array()
                .unwrap()
                .iter()
                .map(|key| key.as_str().unwrap().to_owned())
                .collect();
            assert_eq!(
                keys(&variant["properties"]),
                keys(&body),
                "{code}: properties against the body {body}"
            );
            assert_eq!(
                required,
                keys(&body),
                "{code}: required against the body {body}"
            );
        }
    }

    #[test]
    fn target_result_error_uses_the_union() {
        use crate::contract::schema::{Visit, command_schema, walk};
        // `update`'s data is `TargetsData`; `install`'s names one target, with no `targets`.
        let schema = command_schema(crate::app::command_entry("update").unwrap()).to_value();
        let mut nodes = Vec::new();
        walk(&schema, &mut |visit| {
            if let Visit::Position { path, node } = visit
                && *path == "targets[].error"
            {
                nodes.push((*node).clone());
            }
        });
        assert!(
            nodes.iter().any(|node| node["$ref"] == "#/$defs/ErrorBody"),
            "targets[].error names ErrorBody: {nodes:#?}"
        );
        assert!(
            nodes.iter().any(|node| node["oneOf"]
                .as_array()
                .is_some_and(|variants| variants.len() == ErrorCode::ALL.len())),
            "targets[].error reaches the union: {nodes:#?}"
        );
    }

    #[test]
    fn retryability_is_true_false_or_conditional() {
        for code in ErrorCode::ALL {
            let expected = if ErrorCode::CONDITIONALLY_RETRYABLE.contains(code) {
                serde_json::json!("conditional")
            } else {
                serde_json::json!(code.default_retryable())
            };
            assert_eq!(
                serde_json::to_value(code.retryability()).unwrap(),
                expected,
                "{code}"
            );
        }
        let schema = crate::contract::schema::generator()
            .root_schema_for::<Retryability>()
            .to_value();
        let branches = schema["anyOf"].as_array().unwrap();
        let mut kinds: Vec<String> = branches
            .iter()
            .map(|branch| {
                let branch = branch
                    .get("$ref")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|r| schema.pointer(&r[1..]))
                    .unwrap_or(branch);
                branch["enum"]
                    .as_array()
                    .map(|values| format!("{values:?}"))
                    .or_else(|| branch["type"].as_str().map(str::to_owned))
                    .unwrap_or_else(|| branch.to_string())
            })
            .collect();
        kinds.sort();
        assert_eq!(
            kinds,
            [r#"[String("conditional")]"#, "boolean"],
            "a boolean or the one closed string: {schema:#}"
        );
    }

    /// Run-level writes of an error's retryability that no code's construction makes, as
    /// `(file, the write, why)`.
    const RUN_LEVEL_OVERRIDES: &[(&str, &str, &str)] = &[
        (
            "src/app/outcome.rs",
            ".retryable(body.retryable)",
            "an error rebuilt from its own wire body keeps the retryability its instance had",
        ),
        (
            "src/engine/tx.rs",
            "error.retryable = false",
            "an error whose in-process recovery failed too is final, whatever its code",
        ),
        (
            "src/engine/repair/commit.rs",
            "cause.retryable = false",
            "a repair whose failure after `done` could not be rolled forward is final, whatever its code",
        ),
        (
            "src/error.rs",
            "self.retryable = retryable",
            "the setter itself",
        ),
    ];

    /// The code whose error a `.retryable(…)` call at `at` sets: the nearest `ErrorCode`
    /// variant or named constructor before it in its statement.
    fn attributed(code: &str, at: usize) -> Option<ErrorCode> {
        const CONSTRUCTORS: &[(&str, ErrorCode)] = &[
            ("Error::http_status(", ErrorCode::HttpStatus),
            ("Error::plan_stale(", ErrorCode::PlanStale),
            ("Error::hash_mismatch(", ErrorCode::HashMismatch),
            ("Error::io(", ErrorCode::Io),
            ("Error::internal(", ErrorCode::Internal),
            ("Error::rate_limited(", ErrorCode::RateLimited),
        ];
        let bytes = code.as_bytes();
        let mut depth = 0usize;
        let mut index = at;
        while index > 0 {
            index -= 1;
            match bytes[index] {
                b')' | b']' | b'}' => depth += 1,
                b'(' | b'[' => depth = depth.saturating_sub(1),
                b'{' if depth == 0 => return None,
                b'{' => depth -= 1,
                b';' if depth == 0 => return None,
                _ => {}
            }
            let rest = &code[index..];
            if let Some(variant) = rest.strip_prefix("ErrorCode::") {
                let name: String = variant
                    .chars()
                    .take_while(char::is_ascii_alphanumeric)
                    .collect();
                if let Some(found) = ErrorCode::ALL.iter().find(|c| format!("{c:?}") == name) {
                    return Some(*found);
                }
            }
            if let Some((_, found)) = CONSTRUCTORS.iter().find(|(c, _)| rest.starts_with(c)) {
                return Some(*found);
            }
        }
        None
    }

    #[test]
    fn retryable_overrides_are_on_conditional_codes() {
        use crate::source_scan::{Literals, production_code, sources};
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut problems = Vec::new();
        let mut listed_seen = vec![false; RUN_LEVEL_OVERRIDES.len()];
        for (path, text) in sources(&root.join("src")) {
            let Some(code) = production_code(&text, Literals::Blank) else {
                continue;
            };
            let file = path.strip_prefix(root).unwrap().display().to_string();
            let line_of = |at: usize| code[..at].matches('\n').count() + 1;
            let listed = |write: &str| {
                RUN_LEVEL_OVERRIDES
                    .iter()
                    .position(|(f, w, _)| *f == file && write.starts_with(w))
            };
            // Assignments: only the run-level list may write `retryable` directly.
            for (at, _) in code.match_indices("retryable = ") {
                let start = code[..at]
                    .rfind(|c: char| c.is_whitespace())
                    .map_or(0, |s| s + 1);
                let write = code[start..].lines().next().unwrap_or_default().trim();
                if !write.contains(".retryable = ") {
                    continue;
                }
                match listed(write) {
                    Some(index) => listed_seen[index] = true,
                    None => problems.push(format!(
                        "{file}:{}: `{write}` writes retryability directly: list it in \
                         RUN_LEVEL_OVERRIDES with why",
                        line_of(at)
                    )),
                }
            }
            for (at, _) in code.match_indices(".retryable(") {
                let rest = &code[at + ".retryable(".len()..];
                let Some(close) = rest.find(')') else {
                    continue;
                };
                let argument = rest[..close].trim();
                if argument.is_empty() {
                    continue;
                }
                let write = format!(".retryable({argument})");
                if let Some(index) = listed(&write) {
                    listed_seen[index] = true;
                    continue;
                }
                let Some(error) = attributed(&code, at) else {
                    problems.push(format!(
                        "{file}:{}: `{write}` belongs to no code this scan can name: list it \
                         in RUN_LEVEL_OVERRIDES with why",
                        line_of(at)
                    ));
                    continue;
                };
                let no_op = argument == error.default_retryable().to_string();
                if !no_op && !ErrorCode::CONDITIONALLY_RETRYABLE.contains(&error) {
                    problems.push(format!(
                        "{file}:{} sets {error} {write}; {error}'s default is {}: add it to \
                         ErrorCode::CONDITIONALLY_RETRYABLE and say when in its meaning",
                        line_of(at),
                        error.default_retryable()
                    ));
                }
            }
        }
        for ((file, write, _), seen) in RUN_LEVEL_OVERRIDES.iter().zip(listed_seen) {
            if !seen {
                problems.push(format!(
                    "RUN_LEVEL_OVERRIDES lists `{write}` in {file}, which no longer exists"
                ));
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn the_retryability_scan_attributes_each_shape() {
        let cases = [
            (
                "a_constructor_then_the_call",
                "Error::new(ErrorCode::Network, m, f).retryable(false)",
                Some(ErrorCode::Network),
            ),
            (
                "details_between",
                "Error::new(ErrorCode::Io, m, f).details(json!({ \"a\": 1 })).retryable(true)",
                Some(ErrorCode::Io),
            ),
            (
                "a_named_constructor",
                "Error::http_status(500, m, f).retryable(x)",
                Some(ErrorCode::HttpStatus),
            ),
            (
                "a_match_guard",
                "Err(e) if e.code == ErrorCode::HashMismatch => return Err(e.retryable(false)),",
                Some(ErrorCode::HashMismatch),
            ),
            (
                "another_statement_does_not_count",
                "let a = ErrorCode::Io; f(e).retryable(true)",
                None,
            ),
            (
                "an_enclosing_block_stops_it",
                "{ ErrorCode::Io } { e.retryable(true) }",
                None,
            ),
        ];
        for (name, code, expected) in cases {
            let at = code.find(".retryable(").unwrap();
            assert_eq!(attributed(code, at), expected, "case {name}: {code}");
        }
    }
}
