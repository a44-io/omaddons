//! One client's Lua errors, observed (M3-D19, M3-D20): every BugGrabber database
//! [`locate`] finds, read within the run's byte budget, parsed, decoded and attributed,
//! each local entry judged new or not against its database's first-read baseline. The
//! errors memo, the counts, `--check` and `status` derive from this whole observation;
//! filters (`--since`, `--addon`, `--limit`) apply only to the view afterwards, so a
//! filtered read can never make the bar think an addon is clean.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::ack::{Ack, TargetAck, db_key};
use super::attribute::{Attributed, Attribution, FolderSet, attribute};
use super::buggrabber::{
    BugDb, BugEntry, DbShape, EntryType, Origin, TimeEvidence, Tri, decode, evidence,
};
use super::locate::{Capture, Coverage as WalkCoverage, GLOBAL, Listing, Skipped, locate};
use super::memo::TargetMemo;
use super::sanitize::{fingerprint, normalized, strict_message};
use crate::error::{Suggestion, Warning, WarningCode};
use crate::fsx::FileStamp;
use crate::inventory::Inventory;
use crate::limits::ERRORS_NEW_MAX_AGE;
use crate::lua::{is_too_large, parse_saved_variables, read_bounded_stamped};
use crate::state::paths::ClientPaths;

/// What an error group is attributed to (the wire's `kind`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Addon,
    /// Only a library embedded in the folder.
    Library,
    Blizzard,
    Unknown,
}

/// How a database's file was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReadState {
    Complete,
    /// The input ended inside a value (a file being written), or damage cut the database
    /// short: what came before is kept.
    Partial,
    /// Over `SAVEDVARIABLES_MAX_BYTES`, or past the run's byte budget: not read.
    OverBudget,
    /// It could not be read.
    Unreadable,
}

impl ReadState {
    /// Whether what was read is all there is.
    pub fn complete(self) -> bool {
        self == Self::Complete
    }
}

/// What one read of one database can vouch for (regression guard, design 7.1.3): kept
/// apart from [`ReadState`], which stays on the wire as it is. Internal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    /// An error not in this read was absent when the game wrote the file.
    Proved,
    /// What it holds is real; an error not in it may still exist.
    Degraded(Gap),
}

/// Why a read cannot vouch for an error's absence: the first of [`read_stable`]'s
/// conditions it failed, or what the ledger's readers found around the look
/// ([`Gap::Contended`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    /// Not a regular file reached through the rules `locate` applies.
    NotAFile,
    /// It could not be read, or is over the size or the run's budget.
    Unread,
    /// The file changed while it was read, or was written too recently to trust its
    /// stamp.
    Unstable,
    /// The input ended inside a value, damage cut the database short, or the parser hit
    /// one of its own limits inside it.
    Truncated,
    /// No `BugGrabberDB` global, or it is not a table, or its `errors` is not a table.
    Unrecognized,
    /// At least one entry was skipped: malformed, or past the entry cap.
    Dropped,
    /// Read whole, but another omaddons process held the transaction lock just after the
    /// look, or the file was no longer in that state then: the look may be of a file a
    /// restore was replacing, so it vouches for no lifetime (omad-hceya). Never
    /// [`read_stable`]'s: the ledger's readers set it, after their looks.
    Contended,
}

/// One BugGrabber database: one file of one account (or one embedding addon's).
#[derive(Debug, Clone)]
pub struct Database {
    /// `db-<n>`, in the order `locate` found them.
    pub id: String,
    /// The account's ordinal (`account N`), never its name.
    pub account: usize,
    /// `!BugGrabber` or the embedding addon's folder.
    pub provider: String,
    pub shape: DbShape,
    /// The DB's current session, when read.
    pub session: Option<u32>,
    pub state: ReadState,
    /// What this read can vouch for: only a `Proved` read may show an error absent.
    pub coverage: Coverage,
    /// Sessions above it are new (M3-D19).
    pub baseline: u32,
    /// The user's dismissal, while it is valid (not above the current session).
    pub acknowledged: Option<Ack>,
    /// Relative to the client folder: for the memo only, never shown.
    pub path: String,
    /// The file's stamp just before it was read: it names the state the entries, the
    /// session and `written_at` are of.
    pub stamp: FileStamp,
    /// When the client last wrote the file.
    pub written_at: Option<Timestamp>,
    /// When this read looked at the file: the clock just before its first stamp, never
    /// the run's start. The ledger orders two reads of one database by it (design
    /// 7.1.5), and a run can start long before it reaches a file.
    pub observed_at: Timestamp,
}

/// One entry of a database, attributed.
#[derive(Debug, Clone)]
pub struct Observed {
    /// Its database's index in [`Observation::databases`].
    pub database: usize,
    pub entry: BugEntry,
    pub attribution: Attribution,
    /// Its group: the managed addon, else the folder, else `Blizzard` or `unknown`.
    pub name: String,
    pub managed: bool,
    pub kind: SourceKind,
    /// The folder attribution named, when it named one.
    pub folder: Option<String>,
    pub new: bool,
    pub evidence: TimeEvidence,
    pub fingerprint: String,
}

/// Everything read on one client, before any filter.
#[derive(Debug, Clone)]
pub struct Observation {
    pub capture: Capture,
    /// How much of the client the walk saw (each database's own read is
    /// [`Database::coverage`]).
    pub coverage: WalkCoverage,
    pub skipped: Skipped,
    pub listings: Vec<Listing>,
    /// Account folders examined.
    pub accounts: usize,
    pub databases: Vec<Database>,
    /// Every entry, local and received, in database order.
    pub entries: Vec<Observed>,
    pub warnings: Vec<Warning>,
}

impl Observation {
    /// Whether everything that may hold errors was read whole: no database partial,
    /// over budget or unreadable, no bound hit, and no folder left unlisted.
    pub fn complete(&self) -> bool {
        self.walked() && self.databases.iter().all(|d| d.state.complete())
    }

    /// Whether the walk looked into every folder that may hold a database
    /// (`Located::covered`): only then is a database it did not find gone.
    pub fn walked(&self) -> bool {
        self.coverage == WalkCoverage::Complete && self.skipped.unlistable == 0
    }

    pub fn local(&self) -> impl Iterator<Item = &Observed> {
        self.entries
            .iter()
            .filter(|e| e.entry.origin == Origin::Local)
    }

    pub fn received(&self) -> impl Iterator<Item = &Observed> {
        self.entries
            .iter()
            .filter(|e| e.entry.origin == Origin::Received)
    }
}

/// What reading one client needs.
pub struct Observe<'a> {
    /// The target's id, for warnings' fixes.
    pub target: &'a str,
    pub client: &'a ClientPaths,
    /// At `Depth::Full`: its folders and their loaded TOCs.
    pub inventory: &'a Inventory,
    /// The managed addon that records a folder.
    pub owner: &'a dyn Fn(&str) -> Option<String>,
    /// What the last run observed on this client.
    pub memo: Option<&'a TargetMemo>,
    /// The user's dismissals on this client.
    pub ack: Option<&'a TargetAck>,
    pub now: Timestamp,
    /// Where local-time strings are read.
    pub tz: &'a TimeZone,
}

/// Reads one client's errors, taking what it reads from `budget` (bytes left for this
/// run, every client together).
pub fn read_target(cx: &Observe<'_>, budget: &mut u64) -> Observation {
    let located = locate(cx.client, cx.inventory);
    let folders = FolderSet::new(cx.inventory.folders.iter().map(|f| f.name.as_str()));
    let mut observation = Observation {
        capture: located.capture,
        coverage: located.coverage,
        skipped: located.skipped,
        listings: located.listings,
        accounts: located.accounts,
        databases: Vec::new(),
        entries: Vec::new(),
        warnings: Vec::new(),
    };
    if observation.skipped.unlistable > 0 {
        let warning = unlisted_warning(cx.target, observation.skipped.unlistable);
        observation.warnings.push(warning);
    }
    for (at, file) in located.files.iter().enumerate() {
        let path = file
            .path
            .strip_prefix(cx.client.client_dir())
            .unwrap_or(&file.path)
            .to_string_lossy()
            .into_owned();
        // A memo entry that never saw a session (its first read failed) baselines nothing:
        // the first-read rule still applies, or every old error would read as new.
        let previous = cx
            .memo
            .and_then(|m| m.databases.iter().find(|d| d.path == path))
            .filter(|p| p.session.is_some());
        // A test saves the file again here: found in one state, read in the next.
        let _ = crate::fsx::failpoint::hit("errors.read.located");
        // Not `cx.now` either: a change's light read may look at this file after the run
        // started and before this line, and the state it saw is then the older one.
        let observed_at = crate::clock::now();
        // The wall clock, not `cx.now`: it is compared with the file's `ctime`.
        let (state, coverage, db, read_stamp) =
            read_stable(&file.path, budget, Timestamp::now().as_nanosecond());
        let session = db.session.or_else(|| {
            // Not read: what the last run saw stays.
            (!state.complete() && state != ReadState::Partial)
                .then(|| previous.and_then(|p| p.session))
                .flatten()
        });
        let ack = cx
            .ack
            .and_then(|a| a.databases.get(&db_key(&path)))
            .copied();
        // A read that ends early may stop before the `session` key: its entries' newest
        // session stands in for the first-read rule, or every old error would read as new.
        let seen = session.or_else(|| db.entries.iter().filter_map(|e| e.session).max());
        let baseline = match previous {
            // Reset (or replaced): a session counter only grows, so one below the
            // baseline or the session last seen is not this database's history.
            Some(p)
                if session.is_some_and(|s| s < p.baseline || p.session.is_some_and(|l| s < l)) =>
            {
                0
            }
            Some(p) => p.baseline,
            // A first read starts from the dismissal when there is one, so wiping the
            // cache never resurrects dismissed errors nor hides undismissed ones.
            None => match ack.filter(|a| seen.is_none_or(|s| a.acked_session <= s)) {
                Some(a) => a.acked_session,
                None => seen.map_or(0, |s| s.saturating_sub(1)),
            },
        };
        let written_at = std::fs::metadata(&file.path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| Timestamp::try_from(t).ok());
        let state_of = DbState {
            session,
            baseline,
            written_at,
        };
        if !state.complete() {
            observation
                .warnings
                .push(partial_warning(cx.target, file.account, state));
        }
        let index = observation.databases.len();
        let legacy = db.shape == DbShape::Legacy;
        let first = observation.entries.len();
        for entry in db.entries {
            let at = evidence(entry.time.as_ref(), cx.tz);
            let attribution = attribute(
                &entry.message,
                entry.stack.as_deref(),
                entry.entry_type == EntryType::Event,
                &folders,
                legacy,
            );
            let (name, managed, kind, folder) = group_of(&attribution.target, cx.owner);
            observation.entries.push(Observed {
                database: index,
                fingerprint: identity(&entry.message),
                evidence: at,
                attribution,
                name,
                managed,
                kind,
                folder,
                new: false,
                entry,
            });
        }
        mark_new(
            observation.entries.get_mut(first..).unwrap_or_default(),
            &state_of,
            ack.as_ref(),
            cx.now,
        );
        observation.databases.push(Database {
            id: format!("db-{}", at + 1),
            account: file.account,
            provider: file.folder.clone(),
            shape: db.shape,
            session,
            state,
            coverage,
            baseline,
            acknowledged: ack.filter(|a| session.is_none_or(|s| a.acked_session <= s)),
            path,
            // The stamp the read took, so the state is named by what was read: the game
            // may have saved since the walk found the file (omad-83xqv). The walk's when
            // the read found nothing there.
            stamp: read_stamp.unwrap_or(file.stamp),
            written_at,
            observed_at,
        });
    }
    observation
}

/// What deciding newness needs of a database, from a read or from the memo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DbState {
    /// Its current session.
    pub session: Option<u32>,
    /// The first-read baseline.
    pub baseline: u32,
    /// When the client last wrote the file.
    pub written_at: Option<Timestamp>,
}

/// Whether a database's errors of `session` are new (M3-D19), its file written within
/// [`ERRORS_NEW_MAX_AGE`] of `now`: the session is above the larger of the first-read
/// baseline and the acknowledged session (each void while above the database's current
/// session, which a reset or a replaced file explains), or, after a dismissal, its
/// newest time (`newest`) proves it occurred after `acked_at`. One rule for `errors`,
/// `status` and the memo, so their counts agree.
pub fn session_is_new(
    db: &DbState,
    session: u32,
    newest: Option<&TimeEvidence>,
    ack: Option<&Ack>,
    now: Timestamp,
) -> bool {
    if !db
        .written_at
        .is_some_and(|at| within(at, now, ERRORS_NEW_MAX_AGE))
    {
        return false;
    }
    let valid = |mark: u32| {
        if db.session.is_some_and(|s| mark > s) {
            0
        } else {
            mark
        }
    };
    let baseline = valid(db.baseline).max(ack.map_or(0, |a| valid(a.acked_session)));
    session > baseline
        || ack.is_some_and(|a| newest.is_some_and(|t| t.at_or_after(a.acked_at) == Tri::Yes))
}

/// Marks each entry of one database (`entries`, all of it) new or not (M3-D19): a local
/// entry's session judged by [`session_is_new`], with that session's newest time among
/// the database's local entries. An entry without a session, or received from another
/// player, is never new.
pub fn mark_new(entries: &mut [Observed], db: &DbState, ack: Option<&Ack>, now: Timestamp) {
    let mut newest: std::collections::BTreeMap<u32, TimeEvidence> =
        std::collections::BTreeMap::new();
    for e in entries.iter() {
        if let (Origin::Local, Some(s)) = (e.entry.origin, e.entry.session) {
            newest
                .entry(s)
                .and_modify(|n| *n = TimeEvidence::weakest(n, &e.evidence))
                .or_insert(e.evidence);
        }
    }
    for e in entries {
        e.new = e.entry.origin == Origin::Local
            && e.entry
                .session
                .is_some_and(|s| session_is_new(db, s, newest.get(&s), ack, now));
    }
}

/// An error's fingerprint: its message and location, both normalized, so a library
/// version suffix of BugGrabber ≤ v12.0.2 data reads alike either way.
fn identity(message: &str) -> String {
    let location = strict_message(message).location.map(|l| normalized(&l));
    fingerprint(&normalized(message), location.as_deref())
}

/// Whether `at` is no older than `age` at `now` (a time ahead of the clock counts).
fn within(at: Timestamp, now: Timestamp, age: Duration) -> bool {
    at >= now || now.duration_since(at).unsigned_abs() <= age
}

/// One file's database within `budget`: how it was read ([`ReadState`], as before), what
/// the read can vouch for ([`Coverage`]), what it decoded, and the path's stamp before
/// the read (`None` when nothing was there). `now_ns` is the wall clock when it is
/// called, which the first stamp must be settled at.
///
/// A read is [`Coverage::Proved`] only when all of these hold, checked in this order,
/// the first that fails naming the [`Gap`] (design 7.1.3):
///
/// 1. a regular file at the path (`locate` reached it by its rules), within the budget
///    and readable;
/// 2. stable bytes: the path's stamps before and after the read are equal, the handle
///    that was read names the same device and inode, and the first stamp was settled;
/// 3. the whole value: the parser finished and did not cut the database short, its own
///    node and depth limits included;
/// 4. a recognized database ([`BugDb::recognized`]);
/// 5. every entry decoded (`BugDb::dropped` is 0).
///
/// It never waits or retries: a file the game is writing is read properly by the next
/// read, and whatever a degraded read decoded is returned all the same.
pub fn read_stable(
    path: &Path,
    budget: &mut u64,
    now_ns: i128,
) -> (ReadState, Coverage, BugDb, Option<FileStamp>) {
    // ubs:ignore — BugGrabber's SavedVariables, not a token
    let empty = || decode(&crate::lua::Value::Nil);
    let degraded = Coverage::Degraded;
    let first = match FileStamp::read(path) {
        Ok(Some(stamp)) => stamp,
        Ok(None) | Err(_) => {
            return (ReadState::Unreadable, degraded(Gap::Unread), empty(), None);
        }
    };
    // Not followed or read: `locate` admitted only a regular file here, so anything else
    // is another file than the one it found.
    if !first.is_file() {
        return (
            ReadState::Unreadable,
            degraded(Gap::NotAFile),
            empty(),
            Some(first),
        );
    }
    if first.size() > *budget {
        return (
            ReadState::OverBudget,
            degraded(Gap::Unread),
            empty(),
            Some(first),
        );
    }
    let (bytes, handle) = match read_bounded_stamped(path) {
        Ok(read) => read,
        Err(err) if is_too_large(&err) => {
            return (
                ReadState::OverBudget,
                degraded(Gap::Unread),
                empty(),
                Some(first),
            );
        }
        Err(_) => {
            return (
                ReadState::Unreadable,
                degraded(Gap::Unread),
                empty(),
                Some(first),
            );
        }
    };
    *budget = budget.saturating_sub(bytes.len() as u64);
    // A test replaces the file here; an armed `error` counts as a change.
    let unbroken = crate::fsx::failpoint::hit("errors.read.between").is_ok();
    let second = FileStamp::read(path).ok().flatten();
    let stable = unbroken
        && second == Some(first)
        && handle.dev() == first.dev()
        && handle.ino() == first.ino()
        && first.settled(now_ns);
    let parsed = parse_saved_variables(&bytes, &[GLOBAL]);
    // Cut short two ways: the input ended inside a value (`complete` is false), or damage
    // inside the database's own value stopped it there while the file went on (`partial`
    // names it, `complete` stays true). Either way errors after the cut were not read.
    let whole = parsed.complete && !parsed.partial.contains(GLOBAL);
    let state = if whole {
        ReadState::Complete
    } else {
        ReadState::Partial
    };
    let db = parsed.globals.get(GLOBAL).map_or_else(empty, decode);
    let coverage = if !stable {
        degraded(Gap::Unstable)
    } else if !whole {
        degraded(Gap::Truncated)
    } else if !db.recognized {
        degraded(Gap::Unrecognized)
    } else if db.dropped > 0 {
        degraded(Gap::Dropped)
    } else {
        Coverage::Proved
    };
    (state, coverage, db, Some(first))
}

/// Folders on the way to BugGrabber's files that are there and could not be listed
/// (omad-lt1c6): how many, never which, since an account folder's name is personal data.
/// The read did not cover the client, and says so about that client.
fn unlisted_warning(target: &str, folders: usize) -> Warning {
    let (count, them) = if folders == 1 {
        ("1 folder".to_owned(), "it")
    } else {
        (format!("{folders} folders"), "them")
    };
    Warning::new(
        WarningCode::ErrorsPartial,
        format!(
            "{count} under WTF on {target} could not be listed, so BugGrabber's files in {them} were not read. Counts are from what was read; check the permissions under WTF and that a linked folder's drive is mounted"
        ),
    )
    .with_fix(Suggestion::command(["omaddons", "errors", "-t", target]))
    .about([target])
}

fn partial_warning(target: &str, account: usize, state: ReadState) -> Warning {
    let why = match state {
        ReadState::Partial => "it ends early or is damaged (the game may be writing it)",
        ReadState::OverBudget => "it is over the size this run may read",
        ReadState::Unreadable => "it could not be read",
        ReadState::Complete => "",
    };
    Warning::new(
        WarningCode::ErrorsPartial,
        format!(
            "A BugGrabber file of account {account} on {target} could not be read completely: {why}. Counts are from what was read"
        ),
    )
    .with_fix(Suggestion::command(["omaddons", "errors", "-t", target]))
}

/// An attribution's group: the managed addon recording its folder, else the folder;
/// whether it is managed; its kind; and the folder.
fn group_of(
    target: &Attributed,
    owner: &dyn Fn(&str) -> Option<String>,
) -> (String, bool, SourceKind, Option<String>) {
    let named = |folder: &String, kind| match owner(folder) {
        Some(addon) => (addon, true, kind, Some(folder.clone())),
        None => (folder.clone(), false, kind, Some(folder.clone())),
    };
    match target {
        Attributed::Addon(folder) => named(folder, SourceKind::Addon),
        Attributed::Library(folder) => named(folder, SourceKind::Library),
        Attributed::Blizzard => ("Blizzard".to_owned(), false, SourceKind::Blizzard, None),
        Attributed::Unknown => ("unknown".to_owned(), false, SourceKind::Unknown, None),
    }
}

// ---------------------------------------------------------------------------------------
// Groups.

/// One error: entries of one database with the same fingerprint, merged.
#[derive(Debug, Clone)]
pub struct ErrorGroup<'o> {
    /// The newest of its entries, which is what is shown.
    pub shown: &'o Observed,
    pub count: u64,
    /// The sessions it occurred in.
    pub sessions: BTreeSet<Option<u32>>,
    pub new: bool,
    /// The weakest of what its entries' times prove ([`shown_time`] for the wire).
    pub last_seen: TimeEvidence,
    pub entries: usize,
}

/// One addon's (or folder's) errors, of one origin.
#[derive(Debug, Clone)]
pub struct AddonErrors<'o> {
    pub name: String,
    pub managed: bool,
    pub kind: SourceKind,
    pub origin: Origin,
    pub folders: Vec<String>,
    pub errors: Vec<ErrorGroup<'o>>,
    /// Occurrences: the entries' counters, summed.
    pub count: u64,
    /// Entries that are new.
    pub new: usize,
    pub entries: usize,
    /// The weakest of what its entries' times prove ([`shown_time`] for the wire).
    pub last_seen: TimeEvidence,
}

/// An aggregate time as shown: `None` when no entry had a usable time.
pub fn shown_time(aggregate: TimeEvidence) -> Option<TimeEvidence> {
    aggregate.at.map(|_| aggregate)
}

/// `entries` grouped by addon and kind (and origin), each group's entries merged by
/// database and fingerprint; addons by new entries, then occurrences, then name, then
/// kind (so `status`' recount from the memo lists them alike).
pub fn group<'o>(entries: &[&'o Observed]) -> Vec<AddonErrors<'o>> {
    let mut addons: Vec<AddonErrors<'o>> = Vec::new();
    let mut addon_at: std::collections::BTreeMap<(String, SourceKind, bool), usize> =
        std::collections::BTreeMap::new();
    let mut error_at: std::collections::BTreeMap<(usize, usize, &'o str), usize> =
        std::collections::BTreeMap::new();
    for &e in entries {
        let received = e.entry.origin == Origin::Received;
        let key = (e.name.to_ascii_lowercase(), e.kind, received);
        let a = *addon_at.entry(key).or_insert_with(|| {
            addons.push(AddonErrors {
                name: e.name.clone(),
                managed: e.managed,
                kind: e.kind,
                origin: e.entry.origin,
                folders: Vec::new(),
                errors: Vec::new(),
                count: 0,
                new: 0,
                entries: 0,
                last_seen: e.evidence,
            });
            addons.len() - 1
        });
        // `a` is a position in `addons`: found in `addon_at`, which holds only positions
        // already pushed, or the one just pushed.
        #[allow(clippy::indexing_slicing)]
        let addon = &mut addons[a];
        if let Some(folder) = &e.folder
            && !addon.folders.iter().any(|f| f.eq_ignore_ascii_case(folder))
        {
            addon.folders.push(folder.clone());
        }
        let counter = u64::from(e.entry.counter);
        addon.count += counter;
        addon.entries += 1;
        addon.new += usize::from(e.new);
        addon.last_seen = TimeEvidence::weakest(&addon.last_seen, &e.evidence);
        match error_at.get(&(a, e.database, e.fingerprint.as_str())) {
            Some(&g) => {
                // `error_at` names a group of this addon's `errors` as it is pushed, and
                // groups are only sorted after the loop.
                #[allow(clippy::indexing_slicing)]
                let g = &mut addon.errors[g];
                g.count += counter;
                g.entries += 1;
                g.new |= e.new;
                g.sessions.insert(e.entry.session);
                g.last_seen = TimeEvidence::weakest(&g.last_seen, &e.evidence);
                // Later entries are newer: repeats move to the end.
                g.shown = e;
            }
            None => {
                error_at.insert((a, e.database, e.fingerprint.as_str()), addon.errors.len());
                addon.errors.push(ErrorGroup {
                    shown: e,
                    count: counter,
                    sessions: BTreeSet::from([e.entry.session]),
                    new: e.new,
                    last_seen: e.evidence,
                    entries: 1,
                });
            }
        }
    }
    for addon in &mut addons {
        addon.errors.sort_by(|a, b| {
            (b.new, b.count, &a.shown.fingerprint).cmp(&(a.new, a.count, &b.shown.fingerprint))
        });
        addon.folders.sort_by_key(|f| f.to_ascii_lowercase());
    }
    addons.sort_by(|a, b| {
        (b.new, b.count)
            .cmp(&(a.new, a.count))
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
            .then(a.kind.cmp(&b.kind))
    });
    addons
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::attribute::{Confidence, Method};
    use crate::errors::buggrabber::{TimeMeaning, TzEvidence};

    fn observed(
        database: usize,
        name: &str,
        message: &str,
        session: u32,
        counter: u32,
        new: bool,
    ) -> Observed {
        Observed {
            database,
            entry: BugEntry {
                message: message.to_owned(),
                stack: None,
                locals: None,
                session: Some(session),
                time: None,
                counter,
                entry_type: EntryType::Error,
                origin: Origin::Local,
            },
            attribution: Attribution {
                target: Attributed::Addon(name.to_owned()),
                method: Method::FirstAddonFrame,
                confidence: Confidence::High,
            },
            name: name.to_owned(),
            managed: true,
            kind: SourceKind::Addon,
            folder: Some(name.to_owned()),
            new,
            evidence: TimeEvidence {
                at: None,
                meaning: TimeMeaning::Unknown,
                tz: TzEvidence::SystemAssumed,
            },
            fingerprint: identity(message),
        }
    }

    #[test]
    fn duplicates_merge_within_a_database_and_never_across() {
        let message = "Foo-1.2\\core.lua:12: attempt to index a nil value";
        let entries = [
            // r152 writes one entry per session and duplicate.
            observed(0, "Foo", message, 5, 2, false),
            observed(0, "Foo", message, 6, 1, true),
            // The same error in another database is another error.
            observed(1, "Foo", message, 6, 1, true),
            // ≤ v12.0.2 library suffixes read alike.
            observed(
                0,
                "Foo",
                "AceAddon-3.0-13 (Foo):5: stack overflow",
                6,
                1,
                false,
            ),
            observed(
                0,
                "Foo",
                "AceAddon-3.0 (Foo):5: stack overflow",
                6,
                1,
                false,
            ),
            observed(0, "Bar", "Bar\\x.lua:1: stack overflow", 6, 9, false),
        ];
        let refs: Vec<&Observed> = entries.iter().collect();
        let groups = group(&refs);
        let names: Vec<(&str, u64, usize, usize)> = groups
            .iter()
            .map(|g| (g.name.as_str(), g.count, g.new, g.entries))
            .collect();
        assert_eq!(names, [("Foo", 6, 2, 5), ("Bar", 9, 0, 1)], "new first");
        let foo: Vec<(usize, u64, usize, bool)> = groups[0]
            .errors
            .iter()
            .map(|e| (e.shown.database, e.count, e.sessions.len(), e.new))
            .collect();
        assert_eq!(foo, [(0, 3, 2, true), (1, 1, 1, true), (0, 2, 1, false)]);
    }

    #[test]
    fn received_entries_group_apart() {
        let mut received = observed(0, "Foo", "Foo\\a.lua:1: stack overflow", 3, 1, false);
        received.entry.origin = Origin::Received;
        let local = observed(0, "Foo", "Foo\\a.lua:1: stack overflow", 3, 1, true);
        let groups = group(&[&local, &received]);
        let origins: Vec<Origin> = groups.iter().map(|g| g.origin).collect();
        assert_eq!(origins, [Origin::Local, Origin::Received]);
    }

    #[test]
    fn an_age_ahead_of_the_clock_counts_as_fresh() {
        let now: Timestamp = "2026-10-15T18:30:00Z".parse().unwrap();
        let day = Duration::from_secs(86_400);
        assert!(within(now, now, day));
        assert!(within("2026-10-20T00:00:00Z".parse().unwrap(), now, day));
        assert!(within("2026-10-14T18:30:00Z".parse().unwrap(), now, day));
        assert!(!within("2026-10-14T18:29:59Z".parse().unwrap(), now, day));
    }

    mod new {
        use super::*;

        const NOW: &str = "2026-10-15T18:30:00Z";

        fn at(s: &str) -> Timestamp {
            s.parse().unwrap()
        }

        fn db(session: u32, baseline: u32) -> DbState {
            DbState {
                session: Some(session),
                baseline,
                written_at: Some(at(NOW)),
            }
        }

        fn ack(session: u32, when: &str) -> Ack {
            Ack {
                acked_session: session,
                acked_at: at(when),
            }
        }

        fn seen(when: &str, meaning: TimeMeaning) -> TimeEvidence {
            TimeEvidence {
                at: Some(at(when)),
                meaning,
                tz: TzEvidence::Explicit,
            }
        }

        #[test]
        fn sessions_above_the_baseline_are_new_while_the_file_is_fresh() {
            let now = at(NOW);
            assert!(session_is_new(&db(3, 0), 3, None, None, now));
            assert!(!session_is_new(&db(5, 5), 5, None, None, now));
            assert!(session_is_new(&db(6, 5), 6, None, None, now));
            let stale = DbState {
                written_at: Some(at("2026-10-01T00:00:00Z")),
                ..db(6, 0)
            };
            assert!(!session_is_new(&stale, 6, None, None, now));
            let unknown = DbState {
                written_at: None,
                ..db(6, 0)
            };
            assert!(!session_is_new(&unknown, 6, None, None, now));
        }

        #[test]
        fn a_dismissal_covers_its_session_and_no_later_one() {
            let now = at(NOW);
            let a = ack(10, "2026-10-15T18:00:00Z");
            assert!(!session_is_new(&db(10, 0), 10, None, Some(&a), now));
            assert!(!session_is_new(&db(11, 0), 9, None, Some(&a), now));
            assert!(session_is_new(&db(11, 0), 11, None, Some(&a), now));
        }

        #[test]
        fn a_reset_voids_the_dismissal_until_the_session_passes_it_again() {
            let now = at(NOW);
            let a = ack(48, "2026-10-15T18:00:00Z");
            // `/bugsack reset`: 48 is above the database's session, so it means nothing.
            assert!(session_is_new(&db(1, 0), 1, None, Some(&a), now));
            // Past 48 again: session 2 is below it, but its time is after the dismissal.
            let after = seen("2026-10-15T18:10:00Z", TimeMeaning::Last);
            assert!(session_is_new(&db(50, 0), 2, Some(&after), Some(&a), now));
            // Before it, or not known to be after it: covered.
            let before = seen("2026-10-15T17:00:00Z", TimeMeaning::Last);
            assert!(!session_is_new(&db(50, 0), 2, Some(&before), Some(&a), now));
            let unsure = seen("2026-10-15T17:00:00Z", TimeMeaning::FirstOrLast);
            assert!(!session_is_new(&db(50, 0), 2, Some(&unsure), Some(&a), now));
            assert!(!session_is_new(&db(50, 0), 2, None, Some(&a), now));
        }

        #[test]
        fn a_baseline_above_the_session_is_void_too() {
            let now = at(NOW);
            assert!(session_is_new(&db(2, 30), 2, None, None, now));
        }
    }

    /// A database is read whole only when the input reached its end and nothing cut the
    /// database's own value short. Damage inside it (a line break inside a string, bytes
    /// that are no Lua) stops the read there while the file goes on: the errors after it
    /// were not read, so the read is partial, as one that ends early is. Damage in another
    /// global of the same file takes nothing from the database.
    #[test]
    fn a_database_cut_short_by_damage_is_read_partially() {
        let entry = |n: u32| {
            format!(
                "{{\n[\"message\"] = \"Foo\\\\core.lua:{n}: boom\",\n[\"session\"] = 10,\n[\"counter\"] = 1,\n}},\n"
            )
        };
        let whole = format!(
            "\nBugGrabberDB = {{\n[\"session\"] = 10,\n[\"errors\"] = {{\n{}{}{}}},\n}}\n",
            entry(1),
            entry(2),
            entry(3)
        );
        // The second entry's key is cut by bytes that are no Lua, to the end of the file.
        let nul = format!(
            "\nBugGrabberDB = {{\n[\"session\"] = 10,\n[\"errors\"] = {{\n{}{{\n[\"mess{}",
            entry(1),
            "\0".repeat(64)
        );
        // A structural error partway: the database's value is cut, and the file goes on
        // to another global, so the input does not end inside a value.
        let cut = format!(
            "\nBugGrabberDB = {{\n[\"session\"] = 10,\n[\"errors\"] = {{\n{}{{ = oops\n{}}},\n}}\nOther = 1\n",
            entry(1),
            entry(3)
        );
        // The file ends inside the database: the game is writing it.
        let early = whole[..whole.len() / 2].to_owned();
        // Damage in another global only.
        let elsewhere = format!("{whole}Other = {{ = oops\nMore = 2\n");

        let dir = tempfile::tempdir().unwrap();
        let cases = [
            ("whole", &whole, ReadState::Complete, 3),
            ("bytes that are no Lua", &nul, ReadState::Partial, 1),
            ("a structural error partway", &cut, ReadState::Partial, 1),
            ("it ends early", &early, ReadState::Partial, 1),
            (
                "damage in another global",
                &elsewhere,
                ReadState::Complete,
                3,
            ),
        ];
        for (case, text, want, entries) in cases {
            let path = dir.path().join("!BugGrabber.lua");
            std::fs::write(&path, text).unwrap();
            let mut budget = u64::MAX;
            let (state, _, db, _) = read_stable(&path, &mut budget, settled_at(&path));
            assert_eq!(state, want, "case {case}");
            assert_eq!(db.entries.len(), entries, "case {case}");
        }
    }

    // ---- Proved reads (regression guard, 7.1.3) ---------------------------------------

    /// A wall-clock moment at which `path`'s stamp is settled, on any clock.
    fn settled_at(path: &Path) -> i128 {
        FileStamp::read(path).unwrap().unwrap().ctime_ns() + crate::limits::RACY_SLACK_COARSE_NS + 1
    }

    /// One entry of session 10 at line `n`.
    fn entry(n: usize) -> String {
        format!(
            "{{\n[\"message\"] = \"Foo\\\\core.lua:{n}: boom\",\n[\"session\"] = 10,\n[\"counter\"] = 1,\n}},\n"
        )
    }

    /// A database of session 10 holding `entries` as its `errors`, then `extra` inside the
    /// global.
    fn database(entries: &str, extra: &str) -> String {
        format!(
            "\nBugGrabberDB = {{\n[\"session\"] = 10,\n[\"errors\"] = {{\n{entries}}},\n{extra}}}\n"
        )
    }

    /// Writes `text` as `!BugGrabber.lua` in `dir`.
    fn written(dir: &Path, text: &str) -> std::path::PathBuf {
        let path = dir.join("!BugGrabber.lua");
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn a_read_proves_absence_only_when_whole_recognized_and_complete() {
        let three = format!("{}{}{}", entry(1), entry(2), entry(3));
        let whole = database(&three, "");
        let malformed = database(
            &format!(
                "{}{{\n[\"session\"] = 10,\n}},\n\"not an entry\",\n{}",
                entry(1),
                entry(3)
            ),
            "",
        );
        let past_cap: String = (1..=crate::limits::BUGGRABBER_MAX_ENTRIES + 1)
            .map(entry)
            .collect();
        let deep = format!(
            "[\"deep\"] = {}{},\n",
            "{".repeat(crate::limits::LUA_MAX_DEPTH + 1),
            "}".repeat(crate::limits::LUA_MAX_DEPTH + 1)
        );
        let nodes = format!(
            "[\"filler\"] = {{ {} }},\n",
            "1, ".repeat(usize::try_from(crate::limits::LUA_MAX_NODES).unwrap() + 1)
        );
        // (case, the file, its read state, what it vouches for, entries returned)
        let cases: Vec<(&str, String, ReadState, Coverage, usize)> = vec![
            (
                "a whole database",
                whole.clone(),
                ReadState::Complete,
                Coverage::Proved,
                3,
            ),
            (
                "a complete file with no BugGrabberDB global",
                "\nOther = {\n[\"errors\"] = {\n},\n}\n".to_owned(),
                ReadState::Complete,
                Coverage::Degraded(Gap::Unrecognized),
                0,
            ),
            (
                "a global that is a string",
                "\nBugGrabberDB = \"errors\"\n".to_owned(),
                ReadState::Complete,
                Coverage::Degraded(Gap::Unrecognized),
                0,
            ),
            (
                "a global whose errors is a number",
                "\nBugGrabberDB = {\n[\"session\"] = 10,\n[\"errors\"] = 5,\n}\n".to_owned(),
                ReadState::Complete,
                Coverage::Degraded(Gap::Unrecognized),
                0,
            ),
            (
                "a global whose errors is an empty table",
                database("", ""),
                ReadState::Complete,
                Coverage::Proved,
                0,
            ),
            (
                "malformed entries among good ones",
                malformed,
                ReadState::Complete,
                Coverage::Degraded(Gap::Dropped),
                2,
            ),
            (
                "more entries than BUGGRABBER_MAX_ENTRIES",
                database(&past_cap, ""),
                ReadState::Complete,
                Coverage::Degraded(Gap::Dropped),
                crate::limits::BUGGRABBER_MAX_ENTRIES,
            ),
            (
                "input that ends inside a value",
                whole[..whole.len() / 2].to_owned(),
                ReadState::Partial,
                Coverage::Degraded(Gap::Truncated),
                1,
            ),
            (
                "damage inside the global",
                format!(
                    "\nBugGrabberDB = {{\n[\"session\"] = 10,\n[\"errors\"] = {{\n{}{{ = oops\n{}}},\n}}\nOther = 1\n",
                    entry(1),
                    entry(3)
                ),
                ReadState::Partial,
                Coverage::Degraded(Gap::Truncated),
                1,
            ),
            (
                "a global nested past the parser's depth limit",
                database(&entry(1), &deep),
                ReadState::Partial,
                Coverage::Degraded(Gap::Truncated),
                1,
            ),
            (
                "a global with more values than the parser's node limit",
                database(&entry(1), &nodes),
                ReadState::Partial,
                Coverage::Degraded(Gap::Truncated),
                1,
            ),
        ];
        let dir = tempfile::tempdir().unwrap();
        for (case, text, state, coverage, entries) in cases {
            let path = written(dir.path(), &text);
            let mut budget = u64::MAX;
            let (read, covered, db, stamp) = read_stable(&path, &mut budget, settled_at(&path));
            assert_eq!(
                (read, covered, db.entries.len()),
                (state, coverage, entries),
                "{case}"
            );
            assert_eq!(stamp, FileStamp::read(&path).unwrap(), "{case}: the stamp");
            assert_eq!(budget, u64::MAX - text.len() as u64, "{case}: the budget");
        }
    }

    #[test]
    fn a_file_over_the_budget_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = written(dir.path(), &database(&entry(1), ""));
        let mut budget = 10;
        let (state, coverage, db, _) = read_stable(&path, &mut budget, settled_at(&path));
        assert_eq!(
            (state, coverage, db.entries.len(), budget),
            (
                ReadState::OverBudget,
                Coverage::Degraded(Gap::Unread),
                0,
                10
            )
        );
        let gone = dir.path().join("gone.lua");
        let mut budget = u64::MAX;
        let (state, coverage, _, stamp) = read_stable(&gone, &mut budget, 0);
        assert_eq!(
            (state, coverage, stamp),
            (ReadState::Unreadable, Coverage::Degraded(Gap::Unread), None),
            "a file that vanished since the walk"
        );
    }

    #[test]
    fn a_symlink_or_a_directory_at_the_path_is_not_a_file_and_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.lua");
        std::fs::write(&real, database(&entry(1), "")).unwrap();
        let link = dir.path().join("link.lua");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let folder = dir.path().join("folder.lua");
        std::fs::create_dir(&folder).unwrap();
        for (case, path) in [("a symlink", &link), ("a directory", &folder)] {
            let mut budget = u64::MAX;
            let (state, coverage, db, _) = read_stable(path, &mut budget, settled_at(&real));
            assert_eq!(
                (state, coverage, db.entries.len(), budget),
                (
                    ReadState::Unreadable,
                    Coverage::Degraded(Gap::NotAFile),
                    0,
                    u64::MAX
                ),
                "{case}"
            );
        }
    }

    /// A file written a moment ago cannot vouch for its stamp: a write in the same tick
    /// of the timestamp clock would not move it. The same file read again once its
    /// `ctime` is past the slack proves absence. Nothing in the path waits: the fastest
    /// of a few unstable reads takes well under a millisecond.
    #[test]
    fn a_file_written_a_moment_ago_is_unstable_until_its_stamp_settles() {
        let dir = tempfile::tempdir().unwrap();
        let path = written(dir.path(), &database(&entry(1), ""));
        let ctime = FileStamp::read(&path).unwrap().unwrap().ctime_ns();
        let fastest = (0..5)
            .map(|_| {
                let mut budget = u64::MAX;
                let started = std::time::Instant::now();
                let (state, coverage, db, _) = read_stable(&path, &mut budget, ctime + 1_000_000);
                let took = started.elapsed();
                assert_eq!(
                    (state, coverage, db.entries.len()),
                    (ReadState::Complete, Coverage::Degraded(Gap::Unstable), 1),
                    "1 ms after its write: what it read is returned, nothing vouched for"
                );
                took
            })
            .min()
            .unwrap();
        assert!(
            fastest < std::time::Duration::from_millis(1),
            "an unstable read returns at once: {fastest:?}"
        );
        let mut budget = u64::MAX;
        let (_, coverage, _, _) = read_stable(&path, &mut budget, settled_at(&path));
        assert_eq!(coverage, Coverage::Proved, "read again after the slack");
    }

    /// The file is replaced (renamed over) between the read and the second stamp: the
    /// bytes read are returned, and the read vouches for nothing.
    #[cfg(debug_assertions)]
    #[test]
    fn a_file_replaced_during_the_read_is_unstable() {
        const POINT: &str = "errors.read.between";
        let dir = tempfile::tempdir().unwrap();
        let marks = tempfile::tempdir().unwrap();
        let three = format!("{}{}{}", entry(1), entry(2), entry(3));
        let path = written(dir.path(), &database(&three, ""));
        let now = settled_at(&path);
        let reader = {
            let (path, marks) = (path.clone(), marks.path().to_path_buf());
            std::thread::spawn(move || {
                crate::fsx::with_spec_in(&marks, &format!("{POINT}=pause"), || {
                    let mut budget = u64::MAX;
                    read_stable(&path, &mut budget, now)
                })
            })
        };
        let reached = marks.path().join(format!("{POINT}.reached"));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !reached.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "the read never reached {POINT}"
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let replacement = dir.path().join("replacement.lua");
        std::fs::write(&replacement, database(&entry(9), "")).unwrap();
        std::fs::rename(&replacement, &path).unwrap();
        std::fs::write(marks.path().join(format!("{POINT}.resume")), "").unwrap();
        let (state, coverage, db, _) = reader.join().unwrap();
        assert_eq!(
            (state, coverage, db.entries.len()),
            (ReadState::Complete, Coverage::Degraded(Gap::Unstable), 3),
            "the replaced file's old bytes are returned, and vouch for nothing"
        );
    }

    /// The game saves again after the walk found the file and before it is read
    /// (omad-83xqv): the database is named by the state that was read, not by the one
    /// that was found.
    #[cfg(debug_assertions)]
    #[test]
    fn a_database_is_named_by_the_stamp_of_the_state_that_was_read() {
        const POINT: &str = "errors.read.located";
        let dir = tempfile::tempdir().unwrap();
        let marks = tempfile::tempdir().unwrap();
        let client_dir = dir.path().join("_retail_");
        let sv = client_dir.join("WTF/Account/ACCOUNT/SavedVariables");
        std::fs::create_dir_all(&sv).unwrap();
        let path = written(&sv, &database(&entry(1), ""));
        let found = FileStamp::read(&path).unwrap().unwrap();
        let reader = {
            let marks = marks.path().to_path_buf();
            std::thread::spawn(move || {
                crate::fsx::with_spec_in(&marks, &format!("{POINT}=pause"), || {
                    let inventory = Inventory {
                        addons_dir_missing: true,
                        folders: Vec::new(),
                        missing: Vec::new(),
                        counts: crate::inventory::Counts::default(),
                        stray_files: Vec::new(),
                    };
                    let mut budget = u64::MAX;
                    read_target(
                        &Observe {
                            target: "retail",
                            client: &ClientPaths::new(&client_dir),
                            inventory: &inventory,
                            owner: &|_| None,
                            memo: None,
                            ack: None,
                            now: Timestamp::now(),
                            tz: &TimeZone::UTC,
                        },
                        &mut budget,
                    )
                })
            })
        };
        let reached = marks.path().join(format!("{POINT}.reached"));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !reached.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "the read never reached {POINT}"
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        // Saved again, then past the timestamp slack, so the read that goes on is proved.
        let three = format!("{}{}{}", entry(7), entry(8), entry(9));
        let replacement = dir.path().join("replacement.lua");
        std::fs::write(&replacement, database(&three, "")).unwrap();
        std::fs::rename(&replacement, &path).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        let saved = FileStamp::read(&path).unwrap().unwrap();
        assert_ne!(saved, found);
        std::fs::write(marks.path().join(format!("{POINT}.resume")), "").unwrap();
        let observation = reader.join().unwrap();
        assert_eq!(observation.databases.len(), 1, "{observation:?}");
        let db = &observation.databases[0];
        assert_eq!(
            (db.stamp, db.coverage, observation.entries.len()),
            (saved, Coverage::Proved, 3),
            "named by the state whose three entries were read"
        );
    }
}
