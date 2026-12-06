//! The doctor's runtime (E3; M4-D32, M4-D33, M4-D43, §6.12): a run's id and directory,
//! every selected check run isolated from panics and within its budget, and the run's
//! record. A run is `STARTING` (its directory staged and published), `DIAGNOSING`, then
//! `DONE_OK` or `DONE_FINDINGS` (its report written, `latest` moved, its record files
//! hardened).
//!
//! Every write goes through one logged untracked fsx session, so `runtime.jsonl` names
//! each. The runtime writes nothing outside `<state>/doctor/`, takes no lock, makes no
//! request, never prunes and never waits for the clock. Checks take `&DoctorView`, which
//! has no write methods.
//!
//! A `doctor fix` run adds its own states, its lock and its repair on top of these
//! (`fix_runtime`, whose entry points are re-exported here).

pub use super::fix_runtime::{
    DiffOutcome, DiffRequest, FixOutcome, FixRequest, run_diff, run_diff_at, run_fix, run_fix_at,
};

use std::collections::BTreeSet;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use jiff::Timestamp;
use schemars::JsonSchema;
use serde::Serialize;
use ulid::Ulid;

use super::budget::{self, Budget};
use super::finding::{
    Confidence, Detected, DiscriminatorKind, Evidence, Finding, Incomplete, IncompleteLimit,
    InstanceKey, Observation, ParsedScope, Severity, Subject,
};
use super::fix::{estimated_actions, remediation_of};
use super::registry::{self, DetectFn, FailureMode, FixerSpec, Layer, Tier, ids};
use super::selection::{Scope, Selection, Skipped, partition, target_skips, visible_failures};
use super::view::{DoctorView, merge_findings};
use crate::error::{Error, ErrorCode, Result, Suggestion};
use crate::fsx::{self, FsxError, Op, RenameMode, ScopeTable, WriteSession, Writer};
use crate::limits::{DOCTOR_SCAN_MAX_ENTRIES, RUN_ID_RETRY};
use crate::model::TargetKey;
use crate::output::DoctorFailure;
use crate::state::paths::Paths;

// The isolation of a panicking check needs unwinding: a profile that aborts on panic
// would end the whole run at the first one.
const _: () = assert!(cfg!(panic = "unwind"));

/// The runtime's own log, in the run directory: one actions line per write it made.
pub const RUNTIME_LOG: &str = "runtime.jsonl";
/// The run's report, in the run directory: the envelope's record form.
pub const REPORT_FILE: &str = "report.json";

/// A doctor run's id (M4-D33): its UTC start time to the second, `__`, and a fresh ULID,
/// as `2026-10-30T18-03-40Z__01M8S…`. Ordered by start time, then ULID. Not
/// [`crate::model::RunId`], which names one invocation's transactions.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(transparent)]
pub struct DoctorRunId(String);

/// The time part's shape, `d` for a digit.
const TIME_SHAPE: &str = "dddd-dd-ddTdd-dd-ddZ";

impl DoctorRunId {
    pub fn new(at: Timestamp, ulid: Ulid) -> Self {
        Self(format!("{}__{ulid}", at.strftime("%Y-%m-%dT%H-%M-%SZ")))
    }

    /// Exactly that shape: the time with dashes, `__`, and an uppercase ULID.
    pub fn parse(s: &str) -> Option<Self> {
        let (time, ulid) = s.split_once("__")?;
        let time_ok = time.len() == TIME_SHAPE.len()
            && TIME_SHAPE
                .bytes()
                .zip(time.bytes())
                .all(|(want, have)| match want {
                    b'd' => have.is_ascii_digit(),
                    _ => want == have,
                });
        let ulid_ok = Ulid::from_string(ulid).is_ok_and(|parsed| parsed.to_string() == ulid);
        (time_ok && ulid_ok).then(|| Self(s.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// How a run's checks are budgeted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Budgets {
    /// Each check its tier's ([`Budget::for_tier`]).
    TierDefaults,
    /// `--budget`: the run's whole time, shared by the checks' declared costs, each at
    /// most what is left of the run's; the entry cap as by default.
    Run(Duration),
    /// Every check exactly this budget.
    Each {
        deadline: Duration,
        max_entries: u64,
    },
}

/// What a run's checks found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnosis {
    /// The view's failures, the checks' findings and the runtime's own, merged and
    /// ordered, within the run's `-t` scope.
    pub findings: Vec<Finding>,
    pub skipped: Vec<Skipped>,
    /// The checks a limit cut short.
    pub incomplete: u32,
    /// The checks that started, crashed ones included.
    pub checks_run: u32,
    pub started_at: Timestamp,
    pub finished_at: Timestamp,
    pub duration_ms: u64,
    /// What the run looked at, for `--since`.
    pub looked: Looked,
}

impl Diagnosis {
    /// `--severity`: the findings less severe than `max` are left out of the report,
    /// those of a view's failure included (a row past `max` never ran). The runtime's own
    /// findings stay whatever they say: incomplete coverage must not read as healthy.
    /// `doctor` and `doctor fix` report alike.
    pub fn at_most(&mut self, max: Option<Severity>) {
        if let Some(max) = max {
            self.findings.retain(|f| {
                f.severity <= max || f.id == ids::CHECK_INCOMPLETE || f.id == ids::DETECTOR_CRASHED
            });
        }
        self.looked.max_severity = max;
    }
}

/// What a run looked at: the checks that ran to their end and the clients they covered.
/// `--since` calls an earlier instance resolved only when the run looked for it and did
/// not find it; one outside its tiers, `--only`, `--skip`, `--severity` or `-t`, or whose
/// check was skipped, cut short, crashed or never reached its client (gone), was not
/// looked for, so its absence says nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Looked {
    /// The failure modes whose check ran to its end.
    ran: BTreeSet<&'static str>,
    scope: Scope,
    /// The checks that ran but were skipped for one client, or never reached it, by its
    /// key.
    skipped_for: BTreeSet<(&'static str, TargetKey)>,
    /// `--severity`: findings past it are left out of the report.
    max_severity: Option<Severity>,
}

impl Looked {
    /// A run whose checks `ran` to their end over `scope`, `skipped_for` the clients a
    /// check was skipped for or never reached.
    pub(crate) fn new(
        ran: impl IntoIterator<Item = &'static str>,
        scope: Scope,
        skipped_for: impl IntoIterator<Item = (&'static str, TargetKey)>,
    ) -> Self {
        Self {
            ran: ran.into_iter().collect(),
            scope,
            skipped_for: skipped_for.into_iter().collect(),
            max_severity: None,
        }
    }

    /// These, with `--severity`'s cut ([`Diagnosis::at_most`]): what the report hides it
    /// did not look for either.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn at_most(mut self, max: Option<Severity>) -> Self {
        self.max_severity = max;
        self
    }

    /// Whether the run looked for the finding `instance` names (an instance key): its
    /// check ran to its end, for its client, and the report would show it. One of the
    /// runtime's own findings is about the check its key names. A key that does not
    /// parse was not looked for.
    pub fn covers(&self, instance: &str) -> bool {
        let Ok(parsed) = InstanceKey::parse(instance) else {
            return false;
        };
        let own = parsed.fm == ids::CHECK_INCOMPLETE || parsed.fm == ids::DETECTOR_CRASHED;
        let check = match &parsed.discriminator {
            Some((DiscriminatorKind::Detector, of)) if own => of.as_str(),
            _ if own => return false,
            _ => parsed.fm.as_str(),
        };
        if !self.ran.contains(check) {
            return false;
        }
        // The runtime's own findings are never hidden by `--severity`.
        let hidden = !own
            && self
                .max_severity
                .is_some_and(|max| registry::row(check).is_none_or(|row| row.severity > max));
        if hidden {
            return false;
        }
        match parsed.scope {
            ParsedScope::Machine => true,
            ParsedScope::Target(key) => {
                self.scope.includes_client(Some(key), "")
                    && !self.skipped_for.contains(&(check, key))
            }
        }
    }
}

/// What became of `latest` when a run finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Latest {
    /// It now names this run.
    Moved,
    /// The run's state never moves it (a fix that refused, lost the lock or failed).
    Skipped,
    /// It names a newer run, which stays the newest.
    Kept,
    /// Something not a symlink is there; it was left alone.
    NotALink,
}

/// A finished run: its directory, and what became of `latest`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub dir: PathBuf,
    pub latest: Latest,
}

/// One doctor run, from its published directory to its hardened record.
pub struct Runtime<'a> {
    paths: Paths,
    session: WriteSession<'a>,
    id: DoctorRunId,
}

impl<'a> Runtime<'a> {
    /// `STARTING`: the run's id from `at` and a fresh ULID, its directory staged at 0700
    /// and published. A failure is `cannot_create` (exit 73).
    pub fn start(
        paths: &Paths,
        scopes: &'a ScopeTable,
        at: Timestamp,
    ) -> std::result::Result<Self, DoctorFailure> {
        Self::start_with(paths, scopes, at, &mut Ulid::generate)
    }

    /// [`Runtime::start`] drawing ULIDs from `next_ulid`. A name another run took draws
    /// a fresh ULID, at most [`RUN_ID_RETRY`] times; nothing waits for the clock.
    pub fn start_with(
        paths: &Paths,
        scopes: &'a ScopeTable,
        at: Timestamp,
        next_ulid: &mut dyn FnMut() -> Ulid,
    ) -> std::result::Result<Self, DoctorFailure> {
        let mut retries = 0;
        let mut id = DoctorRunId::new(at, next_ulid());
        // A stage name already there (only a repeated ULID makes one) is a collision
        // too, checked before the session would log into it.
        while paths.doctor_run_stage(&id).exists() {
            retries += 1;
            if retries > RUN_ID_RETRY {
                return Err(cannot_create(
                    &paths.doctor_run_stage(&id),
                    "its name is taken",
                ));
            }
            id = DoctorRunId::new(at, next_ulid());
        }
        let stage = paths.doctor_run_stage(&id);
        let mut session = WriteSession::untracked_logged(
            Writer::Doctor,
            scopes,
            "doctor runtime",
            stage.join(RUNTIME_LOG),
        );
        let fail = |path: &Path, err: FsxError| cannot_create(path, &err.to_string());
        let runs = paths.doctor_runs_dir();
        fsx::ensure_dir_all(&mut session, &runs).map_err(|e| fail(&runs, e))?;
        fsx::mutate(&mut session, &stage, Op::CreateDir).map_err(|e| fail(&stage, e))?;
        fsx::mutate(&mut session, &stage, Op::Chmod { mode: 0o700 })
            .map_err(|e| fail(&stage, e))?;
        fsx::failpoint::hit("doctor.run.staged")
            .map_err(|e| cannot_create(&stage, &e.to_string()))?;
        loop {
            let run = paths.doctor_run(&id);
            let published = fsx::mutate(
                &mut session,
                &stage,
                Op::Rename {
                    to: &run,
                    mode: RenameMode::NoReplace,
                },
            );
            match published {
                Ok(_) => break,
                Err(FsxError::Precondition(_)) if run.exists() && retries < RUN_ID_RETRY => {
                    // The stage keeps its name; only the published one changes.
                    retries += 1;
                    id = DoctorRunId::new(at, next_ulid());
                }
                Err(FsxError::Precondition(_)) if run.exists() => {
                    return Err(cannot_create(&run, "its name is taken"));
                }
                Err(err) => return Err(fail(&run, err)),
            }
        }
        let run = paths.doctor_run(&id);
        fsx::failpoint::hit("doctor.run.published")
            .map_err(|e| cannot_create(&run, &e.to_string()))?;
        Ok(Self {
            paths: paths.clone(),
            session,
            id,
        })
    }

    pub fn id(&self) -> &DoctorRunId {
        &self.id
    }

    /// The run's directory, published.
    pub fn dir(&self) -> PathBuf {
        self.paths.doctor_run(&self.id)
    }

    /// `DIAGNOSING`, as [`diagnose`] does it.
    pub fn diagnose(
        &self,
        registry: &[FailureMode],
        view: &DoctorView,
        selection: &Selection,
        tiers: &[Tier],
        budgets: Budgets,
    ) -> Result<Diagnosis> {
        diagnose(registry, view, selection, tiers, budgets)
    }

    /// The terminal writes, in order: `report.json` (0600) holding `record`, `latest`
    /// moved forward to this run, `report.json` then `runtime.jsonl` made 0400 (the log's
    /// own line goes out through its open descriptor). The run directory stays 0700.
    /// A failure is `io` (exit 74), naming the path; the caller keeps its report.
    pub fn finish(self, record: &[u8]) -> std::result::Result<Finished, DoctorFailure> {
        self.finish_with(record, true, &[])
    }

    /// [`Runtime::finish`] of a run whose state may not move `latest` (`moves_latest`),
    /// also giving each of `harden` (a file of the run directory, by name) its mode
    /// before `report.json` and the log are hardened. Directories, `backups/` and
    /// `quarantine/` are never hardened.
    pub fn finish_with(
        mut self,
        record: &[u8],
        moves_latest: bool,
        harden: &[(&str, u32)],
    ) -> std::result::Result<Finished, DoctorFailure> {
        let dir = self.dir();
        let report = dir.join(REPORT_FILE);
        let mut record_line = record.to_vec();
        if !record_line.ends_with(b"\n") {
            record_line.push(b'\n');
        }
        fsx::mutate(
            &mut self.session,
            &report,
            Op::WriteFile {
                content: fsx::Content::Bytes(&record_line),
                mode: Some(0o600),
            },
        )
        .map_err(|e| record_failure(&report, e))?;
        let latest = if moves_latest {
            self.move_latest()
                .map_err(|e| record_failure(&self.paths.doctor_latest(), e))?
        } else {
            Latest::Skipped
        };
        for (name, mode) in harden {
            let path = dir.join(name);
            fsx::mutate(&mut self.session, &path, Op::Chmod { mode: *mode })
                .map_err(|e| record_failure(&path, e))?;
        }
        fsx::mutate(&mut self.session, &report, Op::Chmod { mode: 0o400 })
            .map_err(|e| record_failure(&report, e))?;
        let log = dir.join(RUNTIME_LOG);
        fsx::mutate(&mut self.session, &log, Op::Chmod { mode: 0o400 })
            .map_err(|e| record_failure(&log, e))?;
        Ok(Finished { dir, latest })
    }

    /// Writes `name` in the run directory, whole, at `mode` (a fix run's `undo.sh`),
    /// logged in `runtime.jsonl` like every write the runtime makes.
    pub fn write_file(
        &mut self,
        name: &str,
        content: &[u8],
        mode: u32,
    ) -> std::result::Result<PathBuf, DoctorFailure> {
        let path = self.dir().join(name);
        fsx::mutate(
            &mut self.session,
            &path,
            Op::WriteFile {
                content: fsx::Content::Bytes(content),
                mode: Some(mode),
            },
        )
        .map_err(|e| record_failure(&path, e))?;
        Ok(path)
    }

    /// Points `latest` at this run when it is missing, dangling, points outside `runs/`
    /// or names an older run, as a relative link (`runs/<id>`), so a moved state
    /// directory keeps it and it names no home path. A newer run keeps it: a slow run
    /// finishing late never moves it back.
    fn move_latest(&mut self) -> std::result::Result<Latest, FsxError> {
        let latest = self.paths.doctor_latest();
        let current = match fs::symlink_metadata(&latest) {
            Err(_) => None,
            Ok(meta) if meta.file_type().is_symlink() => fs::read_link(&latest).ok(),
            Ok(_) => return Ok(Latest::NotALink),
        };
        let newer = current.as_deref().is_some_and(|link| {
            let names_newer = link
                .strip_prefix("runs")
                .ok()
                .and_then(Path::to_str)
                .and_then(DoctorRunId::parse)
                .is_some_and(|other| other > self.id);
            // `exists` follows the link: false when it dangles.
            names_newer && latest.exists()
        });
        if newer {
            return Ok(Latest::Kept);
        }
        let target = Path::new("runs").join(self.id.as_str());
        fsx::mutate(
            &mut self.session,
            &latest,
            Op::SymlinkAtomic { target: &target },
        )?;
        Ok(Latest::Moved)
    }
}

/// A run's record could not be written: `io` (exit 74), naming `path`.
fn record_failure(path: &Path, err: FsxError) -> DoctorFailure {
    DoctorFailure::from(
        Error::new(
            ErrorCode::Io,
            format!("could not record the doctor's run: {err}"),
            Suggestion::text(
                "check that the state directory is writable and has space, then run the doctor again",
            ),
        )
        .details(serde_json::json!({ "path": path.display().to_string() })),
    )
}

/// `DIAGNOSING`: [`detect`], then each fixer-backed finding's estimate
/// (`fix::estimated_actions`, which asks the fixer to plan). Fails only when `-t` cannot
/// be resolved. Writes nothing, so `doctor diff` diagnoses without a run directory.
pub fn diagnose(
    registry: &[FailureMode],
    view: &DoctorView,
    selection: &Selection,
    tiers: &[Tier],
    budgets: Budgets,
) -> Result<Diagnosis> {
    detect(registry, view, selection, tiers, budgets)
        .map(|diagnosis| with_estimates(registry, view, diagnosis))
}

/// The one detector loop (M4-D29), which `status` runs too (`doctor::detect`): every row
/// of `registry` the selection includes, of `tiers`, whose layers are available, in
/// registry order, each isolated from panics and held to its budget. A check that panics
/// is a `detector-crashed` finding and one a limit cut short a `check-incomplete` finding;
/// the run goes on either way. The view's failures the selection shows are findings too,
/// and only findings within `-t`'s scope are kept. Each finding whose failure mode has a
/// fixer gets that fixer's remediation (`fix::remediation_of`), keeping the user's `-t`;
/// no fixer is asked to plan. Fails only when `-t` cannot be resolved. Writes nothing.
pub fn detect(
    registry: &[FailureMode],
    view: &DoctorView,
    selection: &Selection,
    tiers: &[Tier],
    budgets: Budgets,
) -> Result<Diagnosis> {
    let started_at = crate::clock::now();
    let clock = Instant::now();
    // Resolving the scope and the layers each row requires loads them, so a lazy
    // layer load never counts against a check's deadline.
    let part = partition(view, selection, registry, tiers)?;
    let shares = match budgets {
        Budgets::Run(total) => {
            let costs: Vec<u32> = part.run.iter().map(|row| row.cost_ms).collect();
            budget::shares(total, &costs)
        }
        Budgets::TierDefaults | Budgets::Each { .. } => Vec::new(),
    };
    let mut detected = Vec::new();
    let mut incomplete = 0;
    let mut checks_run = 0;
    let mut ran = BTreeSet::new();
    for (at, row) in part.run.iter().enumerate() {
        let Some(detect) = row.detect else {
            continue;
        };
        checks_run += 1;
        // Under a run's `--budget`, the check's share of it, as planned.
        let mut share = None;
        let mut budget = match budgets {
            Budgets::TierDefaults => Budget::for_tier(row.tier),
            Budgets::Run(total) => {
                let left = total.saturating_sub(clock.elapsed());
                let planned = shares.get(at).copied().unwrap_or(left);
                share = Some(planned);
                Budget::new(planned.min(left), DOCTOR_SCAN_MAX_ENTRIES)
            }
            Budgets::Each {
                deadline,
                max_entries,
            } => Budget::new(deadline, max_entries),
        };
        match run_check(row, detect, view, selection, &mut budget) {
            Checked::Ran { findings, cut } => {
                detected.extend(findings);
                if cut.is_none() {
                    ran.insert(row.id);
                }
                if let Some(mut cut) = cut {
                    // The share, never what was left of it when the check started:
                    // two runs over one state record the same deadline.
                    if let (Some(share), IncompleteLimit::Deadline) = (share, cut.limit) {
                        cut.deadline_ms =
                            Some(u64::try_from(share.as_millis()).unwrap_or(u64::MAX));
                    }
                    incomplete += 1;
                    detected.extend(runtime_finding(ids::CHECK_INCOMPLETE, |subject| {
                        incomplete_observation(subject, row, cut)
                    }));
                }
            }
            Checked::Crashed(location) => detected.extend(crashed(row, location)),
        }
    }
    let mut skipped = part.skipped.clone();
    skipped.extend(target_skips(view, &part));
    // A check skipped for an input no failure describes (a cache or a client's AddOns
    // that cannot be listed) is never reported clean: it is incomplete, naming what it
    // could not read (omad-4h0d.12). A layer whose failure is a finding of the report (a
    // config, a state file) stands for its skips, as before; one the report leaves out
    // (named by `--skip`, about a client outside `-t`, or past `--severity`, which
    // `Diagnosis::at_most` cuts later: omad-bug-hunt-0shtt.41) explains nothing.
    let explained: BTreeSet<_> = view
        .failures()
        .iter()
        .filter(|f| {
            !selection.skips(f.fm)
                && f.target
                    .is_none_or(|key| part.scope.includes_client(Some(key), ""))
                && selection
                    .severity
                    .is_none_or(|max| registry::row(f.fm).is_none_or(|row| row.severity <= max))
        })
        .map(|f| f.layer)
        .collect();
    for skip in &skipped {
        if skip.reason.layer().is_some_and(|l| !explained.contains(&l)) {
            incomplete += 1;
            detected.extend(unreadable(view, skip));
        }
    }
    let failures = visible_failures(view, selection, &part, &skipped);
    let mut findings: Vec<Finding> = merge_findings(failures, detected)
        .into_iter()
        .filter(|f| part.scope.includes(f.target.as_ref()))
        .collect();
    with_fixer_remediations(registry, selection, &mut findings);
    // A registered client whose directory is gone, as discovery found it (never loaded
    // here for this).
    let vanished: Vec<TargetKey> = if view.loaded_layers().contains(&Layer::Discovery) {
        view.world()
            .map(|world| world.resolved.missing.iter().map(|e| e.key).collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let passed_over = part
        .run
        .iter()
        .filter(|row| passes_over_vanished(row))
        .flat_map(|row| vanished.iter().map(move |key| (row.id, *key)));
    let looked = Looked::new(
        ran,
        part.scope.clone(),
        skipped
            .iter()
            .filter_map(|s| Some((s.id, s.target.as_ref()?.key?)))
            .chain(passed_over),
    );
    Ok(Diagnosis {
        findings,
        skipped,
        incomplete,
        checks_run,
        started_at,
        finished_at: crate::clock::now(),
        duration_ms: u64::try_from(clock.elapsed().as_millis()).unwrap_or(u64::MAX),
        looked,
    })
}

/// Whether `row`'s check never looks at a registered client whose directory is gone:
/// those that walk the discovered clients, and `ownership-transferred`, which leaves such
/// a client to `target-vanished`. `target-vanished` looks at exactly those clients, and a
/// check that reads only records reads theirs too.
fn passes_over_vanished(row: &FailureMode) -> bool {
    row.id == ids::OWNERSHIP_TRANSFERRED
        || (row.requires.contains(&Layer::Discovery) && row.id != ids::TARGET_VANISHED)
}

/// The fixer of `finding`'s failure mode, when it has one.
fn fixer_of<'r>(registry: &'r [FailureMode], finding: &Finding) -> Option<&'r FixerSpec> {
    registry
        .iter()
        .find(|row| row.id == finding.id)
        .and_then(|row| row.fix.as_ref())
}

/// Each finding whose failure mode has a fixer given that fixer's remediation, `-t` as
/// the user typed it, else the finding's client. Never plans.
fn with_fixer_remediations(
    registry: &[FailureMode],
    selection: &Selection,
    findings: &mut [Finding],
) {
    for finding in findings {
        let Some(spec) = fixer_of(registry, finding) else {
            continue;
        };
        // `-t` only for a target it resolves: a registered id (an unregistered key's id
        // is the key itself, which `-t` does not take).
        let target = selection.target.clone().or_else(|| {
            finding
                .target
                .as_ref()
                .filter(|t| t.id != t.key.to_string())
                .map(|t| t.id.clone())
        });
        finding.remediation = remediation_of(finding, spec, target.as_deref());
    }
}

/// `diagnosis` with each fixer-backed finding's estimate, which its fixer's plan gives.
fn with_estimates(
    registry: &[FailureMode],
    view: &DoctorView,
    mut diagnosis: Diagnosis,
) -> Diagnosis {
    for finding in &mut diagnosis.findings {
        if let Some(spec) = fixer_of(registry, finding) {
            finding.remediation.estimated_actions = estimated_actions(view, finding, spec);
        }
    }
    diagnosis
}

/// What one check gave.
#[derive(Debug)]
pub enum Checked {
    /// It ran: its findings, and the limit that stopped it short, if one did.
    Ran {
        findings: Vec<Finding>,
        cut: Option<Incomplete>,
    },
    /// It panicked, at the place in omaddons' source when the panic hook saw it, or a
    /// failpoint failed it: it did not run.
    Crashed(Option<String>),
}

/// `row`'s check, `detect`, isolated from panics and held to `budget`. A budget spent
/// before it starts (a slow failpoint, or a run's `--budget` used up) leaves it never
/// started: incomplete, never a pass.
pub fn run_check(
    row: &FailureMode,
    detect: DetectFn,
    view: &DoctorView,
    selection: &Selection,
    budget: &mut Budget,
) -> Checked {
    let ran = catch_unwind(AssertUnwindSafe(|| -> std::io::Result<Detected> {
        fsx::failpoint::hit("doctor.detector.panic")?;
        if budget.check().is_err() {
            return Ok(Detected::cut_short(Vec::new(), budget));
        }
        Ok(detect(view, selection, budget))
    }));
    match ran {
        Ok(Ok(found)) => Checked::Ran {
            findings: found
                .found
                .into_iter()
                .map(|obs| row.finding(obs))
                .collect(),
            cut: found.incomplete,
        },
        Ok(Err(_)) => Checked::Crashed(None),
        Err(_) => Checked::Crashed(crate::cli::take_caught_panic()),
    }
}

/// The run's directory could not be made: exit 73, naming `path`.
fn cannot_create(path: &Path, why: &str) -> DoctorFailure {
    DoctorFailure::cannot_create(
        Error::new(
            ErrorCode::Io,
            format!("could not create the doctor's run directory: {why}"),
            Suggestion::text(
                "check that the state directory is writable, then run the doctor again",
            ),
        )
        .details(serde_json::json!({ "path": path.display().to_string() })),
    )
}

/// The runtime's own finding of the row `id`, about the check `subject` names. Its rows
/// are in the registry (an invariant test holds it), so this is never empty.
fn runtime_finding(
    id: &'static str,
    observe: impl FnOnce(Subject) -> Observation,
) -> Option<Finding> {
    registry::row(id).map(|row| row.finding(observe(Subject::machine())))
}

/// `detector-crashed` for `row`, at `location` when the panic hook saw it.
fn crashed(row: &FailureMode, location: Option<String>) -> Option<Finding> {
    runtime_finding(ids::DETECTOR_CRASHED, |subject| Observation {
        subject: subject.detector(row.id),
        // The check by its title; its id stays in `evidence.detector` (omad-8c50i.26).
        title: format!("A check stopped with an internal error: {}", row.title),
        confidence: Confidence::High,
        addon: None,
        folder: None,
        evidence: Evidence {
            detector: Some(row.id),
            location,
            ..Evidence::default()
        },
    })
}

/// `check-incomplete` for `skip`, a check its input kept from running with no failure
/// to say why: on its client when it has one, naming the folder it could not read (the
/// download cache, or the client's AddOns) when that is known. An AddOns folder that is a
/// link leading nowhere carries where it points (`evidence.observed`), so the remediation
/// is about that place and not about permissions.
fn unreadable(view: &DoctorView, skip: &Skipped) -> Option<Finding> {
    let layer = skip.reason.layer()?;
    let client = skip.target.as_ref().and_then(|t| {
        let world = view.world()?;
        let d = world.resolved.targets.iter().find(|d| match t.key {
            Some(key) => d.target.key == Some(key),
            None => d.target.id == t.id,
        })?;
        Some(&d.target)
    });
    // Why the client's AddOns cannot be listed, as the inventory's own read tells it.
    let cause = client
        .filter(|_| layer == Layer::Inventory)
        .and_then(|target| crate::inventory::listable(target).err());
    let path = match layer {
        Layer::Caches => Some(view.paths().blobs_dir()),
        Layer::Inventory => cause
            .as_ref()
            .map(|cause| cause.path.clone())
            .or_else(|| client.map(|t| t.client_dir.join("Interface").join("AddOns"))),
        _ => None,
    };
    let leads_to = cause
        .and_then(|cause| cause.leads_to)
        .map(|to| to.display().to_string());
    let what = match layer {
        Layer::Caches => "the download cache".to_owned(),
        Layer::Inventory => match &skip.target {
            Some(t) => format!("{} AddOns folder", crate::output::possessive(&t.id)),
            None => "a client's AddOns folder".to_owned(),
        },
        _ => "what it reads".to_owned(),
    };
    let row = registry::row(ids::CHECK_INCOMPLETE)?;
    let subject = match skip
        .target
        .as_ref()
        .and_then(|t| Some((t.id.as_str(), t.key?)))
    {
        Some((id, key)) => Subject::target(id, key),
        None => Subject::machine(),
    };
    Some(row.finding(Observation {
        subject: subject.detector(skip.id),
        // The check by its title, never its id, which stays in `evidence.detector`
        // (omad-8c50i.26).
        title: format!(
            "A check did not run because {what} could not be read: {}",
            check_title(skip.id)
        ),
        confidence: Confidence::High,
        addon: None,
        folder: None,
        evidence: Evidence {
            detector: Some(skip.id),
            reason: Some(IncompleteLimit::Unreadable.as_str()),
            path,
            observed: leads_to,
            ..Evidence::default()
        },
    }))
}

/// A check as `status` and the widget's Issues name it: its row's title, never its id
/// (omad-8c50i.26); the id itself for one the registry does not hold.
fn check_title(id: &str) -> &str {
    registry::row(id).map_or(id, |row| row.title)
}

/// `check-incomplete` for `row`, cut short by `cut`: the limit and the value it was set
/// to, nothing that varies between two runs of one state.
fn incomplete_observation(subject: Subject, row: &FailureMode, cut: Incomplete) -> Observation {
    let limit = cut.limit.as_str();
    // A sentence that reads as the other issues do: what stopped, in words, then the
    // check's title. The id and the limit's code stay in `evidence` (omad-8c50i.26).
    let title = format!("A check {}: {}", cut.limit.words(), row.title);
    Observation {
        subject: subject.detector(row.id),
        title,
        confidence: Confidence::High,
        addon: None,
        folder: None,
        evidence: Evidence {
            detector: Some(row.id),
            reason: Some(limit),
            deadline_ms: cut.deadline_ms,
            max_entries: cut.max_entries,
            ..Evidence::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::os::unix::fs::PermissionsExt;

    use tempfile::TempDir;

    use super::*;
    use crate::doctor::finding::{Remediation, Severity, Subsystem};
    use crate::doctor::registry::{Layer, Manual};
    use crate::doctor::view::ViewOptions;
    use crate::fsx::ActionRecord;

    const AT: &str = "2026-10-30T18:03:40Z";
    const A: &str = "fm-state_files-test-a";
    const B: &str = "fm-state_files-test-b";
    const C: &str = "fm-state_files-test-c";

    /// A home under a tempdir with its state directory, as a doctor run finds it.
    struct Home {
        _dir: TempDir,
        paths: Paths,
        scopes: ScopeTable,
    }

    fn home() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let home = root.join("home");
        let paths = Paths::with_roots(
            &home,
            home.join(".config"),
            home.join(".local/state"),
            home.join(".cache"),
        );
        fs::create_dir_all(paths.state_dir()).unwrap();
        let scopes = ScopeTable::new(&paths, &[], None).unwrap();
        Home {
            _dir: dir,
            paths,
            scopes,
        }
    }

    fn at() -> Timestamp {
        AT.parse().unwrap()
    }

    fn ulid(n: u128) -> Ulid {
        Ulid::from(n)
    }

    /// Yields `ulids` in turn.
    fn sequence(ulids: Vec<Ulid>) -> impl FnMut() -> Ulid {
        let mut ulids = ulids.into_iter();
        move || ulids.next().unwrap()
    }

    fn start<'a>(h: &'a Home, ulids: Vec<Ulid>) -> Runtime<'a> {
        Runtime::start_with(&h.paths, &h.scopes, at(), &mut sequence(ulids)).unwrap()
    }

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
    }

    /// `runtime.jsonl`'s lines.
    fn log_of(dir: &Path) -> Vec<ActionRecord> {
        fs::read_to_string(dir.join(RUNTIME_LOG))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn manual(_: &Finding) -> Remediation {
        Remediation {
            command: "look by hand".to_owned(),
            ..Remediation::default()
        }
    }

    fn row(id: &'static str, detect: super::super::registry::DetectFn) -> FailureMode {
        FailureMode {
            id,
            subsystem: Subsystem::StateFiles,
            severity: Severity::P2,
            title: "a test check",
            description: "A test check.",
            why: "It tests the runtime.",
            tier: Tier::Default,
            online: false,
            cost_ms: 1,
            requires: &[],
            detect: Some(detect),
            fix: None,
            manual: Some(Manual {
                instruction: "look by hand",
                why: "a test",
                remediation: manual,
            }),
        }
    }

    fn observation() -> Observation {
        Observation {
            subject: Subject::machine(),
            title: "one".to_owned(),
            confidence: Confidence::High,
            addon: None,
            folder: None,
            evidence: Evidence::default(),
        }
    }

    fn finds_nothing(_: &DoctorView, _: &Selection, _: &mut Budget) -> Detected {
        Detected::complete(Vec::new())
    }

    fn finds_one(_: &DoctorView, _: &Selection, _: &mut Budget) -> Detected {
        Detected::complete(vec![observation()])
    }

    fn panics(_: &DoctorView, _: &Selection, _: &mut Budget) -> Detected {
        panic!("a check that fails"); // ubs:ignore — the panicking check the runtime isolates
    }

    thread_local! {
        /// What [`walks`] walks, and whether it was called.
        static WALK_ROOT: RefCell<PathBuf> = const { RefCell::new(PathBuf::new()) };
        static CALLED: Cell<bool> = const { Cell::new(false) };
    }

    /// Walks [`WALK_ROOT`], finding one instance, cut short when its budget runs out.
    fn walks(_: &DoctorView, _: &Selection, budget: &mut Budget) -> Detected {
        CALLED.with(|called| called.set(true));
        let root = WALK_ROOT.with(|root| root.borrow().clone());
        let walked = budget::walk(&root, 1, budget, |_| budget::WalkStep::Continue);
        if walked.complete {
            Detected::complete(vec![observation()])
        } else {
            Detected::cut_short(vec![observation()], budget)
        }
    }

    /// A view over `h` that has loaded nothing.
    fn view_of(h: &Home) -> DoctorView {
        DoctorView::load_at(h.paths.clone(), ViewOptions::default())
    }

    fn diagnose(h: &Home, rows: &[FailureMode], budgets: Budgets) -> Diagnosis {
        let runtime = start(h, vec![ulid(1)]);
        runtime
            .diagnose(
                rows,
                &view_of(h),
                &Selection::all(),
                &[Tier::Default],
                budgets,
            )
            .unwrap()
    }

    fn ids_of(diagnosis: &Diagnosis) -> Vec<&'static str> {
        diagnosis.findings.iter().map(|f| f.id).collect()
    }

    #[test]
    fn run_ids_have_the_documented_shape() {
        let id = DoctorRunId::new(at(), ulid(1));
        let expected = format!("2026-10-30T18-03-40Z__{}", ulid(1));
        assert_eq!(id.as_str(), expected);
        assert_eq!(DoctorRunId::parse(&expected), Some(id.clone()));
        assert_eq!(
            serde_json::to_value(&id).unwrap(),
            serde_json::Value::from(expected.clone())
        );
        // Letters, so that lowercasing it changes it.
        let ulid = "01M8S7XQKZ0000000000000ABC";
        assert!(DoctorRunId::parse(&format!("2026-10-30T18-03-40Z__{ulid}")).is_some());
        for (case, bad) in [
            ("no __", format!("2026-10-30T18-03-40Z{ulid}")),
            (
                "a lowercase ulid",
                format!("2026-10-30T18-03-40Z__{}", ulid.to_lowercase()),
            ),
            (
                "colons in the time",
                format!("2026-10-30T18:03:40Z__{ulid}"),
            ),
            (
                "a 25-character ulid",
                format!("2026-10-30T18-03-40Z__{}", &ulid[1..]),
            ),
            ("latest", "latest".to_owned()),
            ("a stage", format!(".2026-10-30T18-03-40Z__{ulid}.tmp")),
        ] {
            assert_eq!(DoctorRunId::parse(&bad), None, "{case}: {bad}");
        }
    }

    #[test]
    fn run_ids_sort_by_time_then_ulid() {
        let early: Timestamp = "2026-10-30T18:03:39Z".parse().unwrap();
        let mut ids = vec![
            DoctorRunId::new(at(), ulid(2)),
            DoctorRunId::new(early, ulid(9)),
            DoctorRunId::new(at(), ulid(1)),
        ];
        ids.sort();
        assert_eq!(
            ids,
            [
                DoctorRunId::new(early, ulid(9)),
                DoctorRunId::new(at(), ulid(1)),
                DoctorRunId::new(at(), ulid(2)),
            ]
        );
    }

    #[test]
    fn starting_stages_then_publishes() {
        let h = home();
        let runtime = start(&h, vec![ulid(1)]);
        let dir = runtime.dir();
        assert_eq!(dir, h.paths.doctor_run(&DoctorRunId::new(at(), ulid(1))));
        assert_eq!(mode(&dir), 0o700, "the run directory");
        let left: Vec<String> = fs::read_dir(h.paths.doctor_runs_dir())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, [runtime.id().as_str()], "no stage left");
    }

    #[test]
    fn a_collision_draws_a_fresh_ulid() {
        let h = home();
        let taken = h.paths.doctor_run(&DoctorRunId::new(at(), ulid(1)));
        fs::create_dir_all(&taken).unwrap();
        let runtime = start(&h, vec![ulid(1), ulid(2)]);
        assert_eq!(runtime.id(), &DoctorRunId::new(at(), ulid(2)));
        assert!(
            !h.paths
                .doctor_run_stage(&DoctorRunId::new(at(), ulid(1)))
                .exists()
        );
        let renames: Vec<ActionRecord> = log_of(&runtime.dir())
            .into_iter()
            .filter(|line| line.op == "rename_noreplace")
            .collect();
        assert_eq!(
            renames.len(),
            1,
            "the refused attempt logs nothing: {renames:?}"
        );
        assert_eq!(
            renames[0].to.as_deref(),
            Some(runtime.dir().to_string_lossy().as_ref())
        );
    }

    #[test]
    fn three_collisions_are_cannot_create() {
        let h = home();
        for n in 1..=3 {
            fs::create_dir_all(h.paths.doctor_run(&DoctorRunId::new(at(), ulid(n)))).unwrap();
        }
        let failed = Runtime::start_with(
            &h.paths,
            &h.scopes,
            at(),
            &mut sequence(vec![ulid(1), ulid(2), ulid(3)]),
        );
        let failure = failed.err().unwrap();
        assert_eq!(
            (failure.exit, failure.error.code),
            (crate::doctor::exit::Exit::CannotCreate, ErrorCode::Io)
        );
        let path = failure.error.details["path"].as_str().unwrap_or_default();
        assert!(
            path.ends_with(DoctorRunId::new(at(), ulid(3)).as_str()),
            "{path}"
        );
    }

    #[test]
    fn an_unwritable_runs_directory_is_cannot_create() {
        if rustix::process::geteuid().is_root() {
            return; // root writes a 0500 directory anyway
        }
        let h = home();
        let runs = h.paths.doctor_runs_dir();
        fs::create_dir_all(&runs).unwrap();
        fs::set_permissions(&runs, fs::Permissions::from_mode(0o500)).unwrap();
        let failed = Runtime::start_with(&h.paths, &h.scopes, at(), &mut sequence(vec![ulid(1)]));
        fs::set_permissions(&runs, fs::Permissions::from_mode(0o700)).unwrap();
        let failure = failed.err().unwrap();
        assert_eq!(failure.exit, crate::doctor::exit::Exit::CannotCreate);
        assert!(
            failure.error.details["path"].is_string(),
            "{:?}",
            failure.error
        );
    }

    #[test]
    fn a_panicking_detector_is_isolated() {
        crate::cli::record_panic_locations();
        let h = home();
        let rows = [row(A, finds_nothing), row(B, panics), row(C, finds_one)];
        let diagnosis = diagnose(&h, &rows, Budgets::TierDefaults);
        assert_eq!(
            ids_of(&diagnosis),
            [ids::DETECTOR_CRASHED, C],
            "{diagnosis:#?}"
        );
        let crashed = &diagnosis.findings[0];
        assert_eq!(crashed.evidence.detector, Some(B));
        let location = crashed.evidence.location.as_deref().unwrap_or_default();
        assert!(location.starts_with("src/doctor/runtime.rs:"), "{location}");
        assert_eq!(
            crashed.instance.as_str(),
            format!("{}@machine:detector={B}", ids::DETECTOR_CRASHED)
        );
        assert_eq!(crate::cli::take_caught_panic(), None, "the slot was taken");
        assert_eq!(diagnosis.checks_run, 3);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_failpoint_panics_the_nth_detector() {
        crate::cli::record_panic_locations();
        let h = home();
        let rows = [row(A, finds_one), row(B, finds_one)];
        let diagnosis = fsx::with_spec("doctor.detector.panic=panic@2", || {
            diagnose(&h, &rows, Budgets::TierDefaults)
        });
        let found: Vec<(&str, Option<&str>)> = diagnosis
            .findings
            .iter()
            .map(|f| (f.id, f.evidence.detector))
            .collect();
        assert_eq!(found, [(ids::DETECTOR_CRASHED, Some(B)), (A, None)]);
    }

    /// omad-8c50i.26: an incomplete or crashed check is named by its row's title, and
    /// its limit in words; the id and the limit's wire name stay in `evidence`.
    #[test]
    fn a_cut_check_is_named_by_its_title_and_its_limit_in_words() {
        let row = registry::row(ids::BLOB_HASH_MISMATCH).unwrap();
        for limit in IncompleteLimit::ALL {
            let cut = Incomplete {
                limit,
                deadline_ms: None,
                max_entries: None,
            };
            let o = incomplete_observation(Subject::machine(), row, cut);
            assert_eq!(
                o.title,
                format!("A check {}: {}", limit.words(), row.title),
                "{limit:?}"
            );
            assert!(!o.title.contains("fm-"), "{}", o.title);
            for code in ["deadline", "entries", "online_requests"] {
                assert!(!o.title.contains(code), "{}", o.title);
            }
            assert_eq!(
                (o.evidence.detector, o.evidence.reason),
                (Some(ids::BLOB_HASH_MISMATCH), Some(limit.as_str()))
            );
        }
        let crashed = crashed(row, None).unwrap();
        assert_eq!(
            crashed.title,
            format!("A check stopped with an internal error: {}", row.title)
        );
        assert_eq!(crashed.evidence.detector, Some(ids::BLOB_HASH_MISMATCH));
    }

    #[test]
    fn a_one_entry_budget_is_incomplete() {
        let h = home();
        let tree = tempfile::tempdir().unwrap();
        for n in 0..5 {
            fs::write(tree.path().join(format!("f{n}")), b"").unwrap();
        }
        WALK_ROOT.with(|root| *root.borrow_mut() = tree.path().to_path_buf());
        let rows = [row(A, walks)];
        let budgets = Budgets::Each {
            deadline: Duration::from_secs(60),
            max_entries: 1,
        };
        let diagnosis = diagnose(&h, &rows, budgets);
        assert_eq!(
            ids_of(&diagnosis),
            [A, ids::CHECK_INCOMPLETE],
            "{diagnosis:#?}"
        );
        let evidence = &diagnosis.findings[1].evidence;
        assert_eq!(
            (
                evidence.detector,
                evidence.reason,
                evidence.deadline_ms,
                evidence.max_entries
            ),
            (Some(A), Some("entries"), None, Some(1))
        );
        assert_eq!(diagnosis.incomplete, 1);
        assert_eq!(
            crate::doctor::report::RunState::of(&diagnosis.findings),
            crate::doctor::report::RunState::DoneFindings
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_one_ms_deadline_is_incomplete() {
        let h = home();
        WALK_ROOT.with(|root| *root.borrow_mut() = h.paths.state_dir().to_path_buf());
        let rows = [row(A, walks)];
        let budgets = Budgets::Each {
            deadline: Duration::from_millis(1),
            max_entries: 20_000,
        };
        let diagnosis = fsx::with_spec("doctor.detector.panic=sleep:20", || {
            diagnose(&h, &rows, budgets)
        });
        assert_eq!(
            ids_of(&diagnosis),
            [ids::CHECK_INCOMPLETE],
            "{diagnosis:#?}"
        );
        let evidence = &diagnosis.findings[0].evidence;
        assert_eq!(
            (evidence.reason, evidence.deadline_ms, evidence.max_entries),
            (Some("deadline"), Some(1), None)
        );
        let remediation = &diagnosis.findings[0].remediation;
        assert_eq!(
            remediation.argv.as_deref(),
            Some(
                ["omaddons", "doctor", "--only", A, "--budget", "10ms"]
                    .map(str::to_owned)
                    .as_slice()
            ),
            "a deadline's remediation runs the check alone with ten times as long"
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn an_expired_budget_skips_the_call() {
        let h = home();
        CALLED.with(|called| called.set(false));
        WALK_ROOT.with(|root| *root.borrow_mut() = h.paths.state_dir().to_path_buf());
        let rows = [row(A, walks)];
        let budgets = Budgets::Each {
            deadline: Duration::from_millis(1),
            max_entries: 20_000,
        };
        let diagnosis = fsx::with_spec("doctor.detector.panic=sleep:20", || {
            diagnose(&h, &rows, budgets)
        });
        assert!(!CALLED.with(Cell::get), "the check never started");
        assert_eq!(diagnosis.incomplete, 1, "{diagnosis:#?}");
    }

    #[test]
    fn a_row_needing_an_unavailable_layer_is_skipped_not_run() {
        let h = home();
        fs::create_dir_all(h.paths.config_dir()).unwrap();
        fs::write(h.paths.config_dir().join("config.toml"), "not = [valid").unwrap();
        let mut needs_config = row(A, finds_one);
        needs_config.requires = &[Layer::Config];
        let diagnosis = diagnose(&h, &[needs_config], Budgets::TierDefaults);
        assert_eq!(diagnosis.checks_run, 0);
        assert_eq!(diagnosis.skipped.len(), 1, "{diagnosis:#?}");
        assert_eq!(
            ids_of(&diagnosis),
            [ids::CONFIG_PARSE_ERROR],
            "the layer's own finding"
        );
    }

    /// A skip explained only by a failure `--severity` leaves out of the report is a
    /// `check-incomplete`, so the run is never healthy (omad-bug-hunt-0shtt.41). The
    /// config's failure is P1: under `--severity P0` it explains nothing a P0 check
    /// skipped; in the report (P1, or no cut), it stands for the skip, as before. No
    /// registered P0 check needs the config today, so the check here is a planted one.
    #[test]
    fn a_skip_explained_only_by_a_failure_past_the_severity_cut_is_incomplete() {
        use crate::doctor::report::RunState;
        let h = home();
        fs::create_dir_all(h.paths.config_dir()).unwrap();
        fs::write(h.paths.config_dir().join("config.toml"), "not = [valid").unwrap();
        let mut needs_config = row(A, finds_one);
        needs_config.requires = &[Layer::Config];
        needs_config.severity = Severity::P0;
        let run = |severity: Option<Severity>| {
            let mut diagnosis = detect(
                std::slice::from_ref(&needs_config),
                &view_of(&h),
                &Selection {
                    severity,
                    ..Selection::all()
                },
                &[Tier::Default],
                Budgets::TierDefaults,
            )
            .unwrap();
            diagnosis.at_most(severity);
            diagnosis
        };

        let cut = run(Some(Severity::P0));
        assert_eq!(cut.skipped.len(), 1, "{cut:#?}");
        assert_eq!(unreadable_checks(&cut), [(Some(A), None)], "{cut:#?}");
        assert_eq!(ids_of(&cut), [ids::CHECK_INCOMPLETE], "{cut:#?}");
        assert_eq!(RunState::of(&cut.findings), RunState::DoneFindings);

        for severity in [Some(Severity::P1), None] {
            let shown = run(severity);
            assert_eq!(shown.skipped.len(), 1, "{shown:#?}");
            assert_eq!(unreadable_checks(&shown), [], "{severity:?}: {shown:#?}");
            assert_eq!(ids_of(&shown), [ids::CONFIG_PARSE_ERROR], "{severity:?}");
        }
    }

    /// The four rows that read a client's inventory.
    const INVENTORY_ROWS: [&str; 4] = [
        ids::CASE_COLLISION,
        ids::OUT_OF_DATE_TOC,
        ids::OWNERSHIP_CONFLICT,
        ids::WRONG_FLAVOR,
    ];

    /// `(detector, client id)` of each `check-incomplete` saying its input could not be
    /// read.
    fn unreadable_checks(diagnosis: &Diagnosis) -> Vec<(Option<&'static str>, Option<String>)> {
        diagnosis
            .findings
            .iter()
            .filter(|f| f.id == ids::CHECK_INCOMPLETE && f.evidence.reason == Some("unreadable"))
            .map(|f| (f.evidence.detector, f.target.as_ref().map(|t| t.id.clone())))
            .collect()
    }

    /// Retail and retail@wine share one AddOns directory, and retail@wine's record does
    /// not decode: retail's inventory cannot be classified, so the inventory rows are
    /// skipped for it. With `-t retail` the record's failure is out of scope and not
    /// shown, so each skip is a `check-incomplete` of its own and the run is never
    /// healthy; without `-t` the failure is shown and stands for its skips.
    #[test]
    fn a_skip_explained_only_by_an_out_of_scope_failure_is_incomplete() {
        use crate::doctor::view::tests::{
            K, K2, client, key, records_of, registry_bytes, world_of,
        };
        use crate::doctor::view::{LayerFailure, LayerState, Preloaded};

        let h = home();
        // Named as findings name them: by the registry.
        fs::write(
            h.paths.registry_file(),
            registry_bytes(&[(K, "retail"), (K2, "retail@wine")]),
        )
        .unwrap();
        let first = h.paths.home().join("Games/wow/_retail_");
        let addons = first.join("Interface/AddOns");
        fs::create_dir_all(addons.join("Foo")).unwrap();
        fs::write(addons.join("Foo/Foo.toc"), b"## Interface: 120105\n").unwrap();
        let second = h.paths.home().join("Games/wow1/_retail_");
        fs::create_dir_all(second.join("Interface")).unwrap();
        std::os::unix::fs::symlink(&addons, second.join("Interface/AddOns")).unwrap();
        let view = || {
            DoctorView::preloaded(
                h.paths.clone(),
                Preloaded {
                    records: Some(LayerState::Available(records_of(vec![
                        (K, true),
                        (K2, false),
                    ]))),
                    world: Some(LayerState::Available(world_of(
                        &h.paths,
                        vec![
                            client("retail", &first, Some(K)),
                            client("retail@wine", &second, Some(K2)),
                        ],
                    ))),
                    failures: vec![LayerFailure {
                        layer: Layer::Records,
                        fm: ids::STATE_CORRUPT,
                        target: Some(key(K2)),
                        path: h.paths.target_record(&key(K2)),
                        evidence: Evidence::default(),
                        title: "retail@wine's record does not decode".to_owned(),
                    }],
                    ..Preloaded::default()
                },
            )
        };
        let selection = |target: Option<&str>| Selection {
            target: target.map(str::to_owned),
            ..Selection::only(&INVENTORY_ROWS)
        };
        let run = |target: Option<&str>| {
            detect(
                registry::failure_modes(),
                &view(),
                &selection(target),
                &[Tier::Default],
                Budgets::TierDefaults,
            )
            .unwrap()
        };

        let scoped = run(Some("retail"));
        let skipped: Vec<(&str, Option<String>)> = scoped
            .skipped
            .iter()
            .map(|s| (s.id, s.target.as_ref().map(|t| t.id.clone())))
            .collect();
        let on_retail: Vec<(&str, Option<String>)> = INVENTORY_ROWS
            .iter()
            .map(|id| (*id, Some("retail".to_owned())))
            .collect();
        assert_eq!(skipped, on_retail, "{scoped:#?}");
        assert_eq!(
            unreadable_checks(&scoped),
            INVENTORY_ROWS
                .iter()
                .map(|id| (Some(*id), Some("retail".to_owned())))
                .collect::<Vec<_>>(),
            "one check-incomplete per skipped row, on retail: {scoped:#?}"
        );
        assert_eq!(
            crate::doctor::report::RunState::of(&scoped.findings),
            crate::doctor::report::RunState::DoneFindings
        );

        let whole = run(None);
        assert!(!whole.skipped.is_empty(), "{whole:#?}");
        assert_eq!(
            unreadable_checks(&whole),
            [],
            "the shown failure stands for its skips: {whole:#?}"
        );
        assert!(
            whole.findings.iter().any(|f| f.id == ids::STATE_CORRUPT),
            "{whole:#?}"
        );
    }

    /// A registry that does not decode skips every check that needs discovery. With its
    /// failure named by `--skip`, nothing in the report explains those skips, so each is
    /// a `check-incomplete`; shown, the failure stands for them.
    #[test]
    fn a_skip_explained_only_by_a_skipped_failure_is_incomplete() {
        let h = home();
        fs::write(h.paths.registry_file(), b"{").unwrap();
        let tiers = [Tier::Cached, Tier::Quick, Tier::Default];
        let run = |skip: Vec<super::super::selection::Pick>| {
            detect(
                registry::failure_modes(),
                &view_of(&h),
                &Selection {
                    skip,
                    ..Selection::all()
                },
                &tiers,
                Budgets::TierDefaults,
            )
            .unwrap()
        };
        let by_registry = |diagnosis: &Diagnosis| -> Vec<&'static str> {
            diagnosis
                .skipped
                .iter()
                .filter(|s| s.reason == super::super::selection::SkipReason::RegistryUnavailable)
                .map(|s| s.id)
                .collect()
        };

        let hidden = run(vec![super::super::selection::Pick::Mode(
            ids::STATE_CORRUPT,
        )]);
        let skipped = by_registry(&hidden);
        assert!(!skipped.is_empty(), "{hidden:#?}");
        assert!(
            !hidden.findings.iter().any(|f| f.id == ids::STATE_CORRUPT),
            "--skip hides the failure: {hidden:#?}"
        );
        assert_eq!(
            unreadable_checks(&hidden),
            skipped
                .iter()
                .map(|id| (Some(*id), None))
                .collect::<Vec<_>>(),
            "{hidden:#?}"
        );
        assert_eq!(
            crate::doctor::report::RunState::of(&hidden.findings),
            crate::doctor::report::RunState::DoneFindings
        );

        let shown = run(Vec::new());
        assert_eq!(by_registry(&shown), skipped, "{shown:#?}");
        assert!(
            shown.findings.iter().any(|f| f.id == ids::STATE_CORRUPT),
            "{shown:#?}"
        );
        assert_eq!(unreadable_checks(&shown), [], "{shown:#?}");
    }

    /// Retail is discovered and `gone` is registered with its directory gone. The checks
    /// that walk the discovered clients, and `ownership-transferred`, which leaves a gone
    /// client to `target-vanished`, never looked at `gone`: `--since` calls none of their
    /// instances there resolved. `target-vanished` looked at it, and so did the checks
    /// that read only its record; retail was looked at as before.
    #[test]
    fn a_vanished_client_was_not_looked_at_by_the_checks_that_never_reach_it() {
        use crate::doctor::view::tests::{K, K2, client, key, world_of};
        use crate::doctor::view::{LayerState, Preloaded};
        use crate::state::registry::{Origin, RegistryEntry};

        let h = home();
        let mut world = world_of(
            &h.paths,
            vec![client(
                "retail",
                &h.paths.home().join("Games/wow/_retail_"),
                Some(K),
            )],
        );
        world.resolved.missing = vec![RegistryEntry {
            key: key(K2),
            id: "gone".to_owned(),
            install_root: h.paths.home().join("gone"),
            client_dir: h.paths.home().join("gone/_retail_"),
            flavor_dir: Some("_retail_".to_owned()),
            product: Some("wow".to_owned()),
            qualifier: "test".to_owned(),
            origin: Origin::Discovered,
            registered_at: "2026-10-14T12:00:00Z".parse().unwrap(),
        }];
        let view = DoctorView::preloaded(
            h.paths.clone(),
            Preloaded {
                world: Some(LayerState::Available(world)),
                ..Preloaded::default()
            },
        );
        let rows = [
            ids::RECORD_FOLDER_MISSING,
            ids::MANAGED_FILES_MODIFIED,
            ids::SNAPSHOTS_PAST_RETENTION,
            ids::OWNERSHIP_TRANSFERRED,
            ids::TARGET_VANISHED,
            ids::STATE_VERSION_NEWER,
        ];
        let diagnosis = detect(
            registry::failure_modes(),
            &view,
            &Selection::only(&rows),
            &[Tier::Cached, Tier::Quick, Tier::Default],
            Budgets::TierDefaults,
        )
        .unwrap();
        let cases = [
            (
                "a walk of the discovered clients, on the gone client",
                format!("{}@{K2}:addon=foo", ids::MANAGED_FILES_MODIFIED),
                false,
            ),
            (
                "a missing folder, on the gone client",
                format!("{}@{K2}:addon=foo", ids::RECORD_FOLDER_MISSING),
                false,
            ),
            (
                "retention, on the gone client",
                format!("{}@{K2}", ids::SNAPSHOTS_PAST_RETENTION),
                false,
            ),
            (
                "ownership-transferred leaves the gone client to target-vanished",
                format!("{}@{K2}", ids::OWNERSHIP_TRANSFERRED),
                false,
            ),
            (
                "target-vanished looks at exactly the gone clients",
                format!("{}@{K2}", ids::TARGET_VANISHED),
                true,
            ),
            (
                "a check of records reads the gone client's",
                format!("{}@{K2}", ids::STATE_VERSION_NEWER),
                true,
            ),
            (
                "a walk of the discovered clients, on a discovered client",
                format!("{}@{K}:addon=foo", ids::MANAGED_FILES_MODIFIED),
                true,
            ),
        ];
        for (case, instance, covered) in cases {
            assert_eq!(
                diagnosis.looked.covers(&instance),
                covered,
                "case {case}: {instance}: {diagnosis:#?}"
            );
        }
    }

    /// Finishes a run of `ulid` with a small record; returns its directory.
    fn finished(h: &Home, n: u128) -> Finished {
        start(h, vec![ulid(n)]).finish(br#"{"ok":true}"#).unwrap()
    }

    #[test]
    fn hardening_modes() {
        let h = home();
        let done = finished(&h, 1);
        assert_eq!(
            (
                mode(&done.dir),
                mode(&done.dir.join(REPORT_FILE)),
                mode(&done.dir.join(RUNTIME_LOG))
            ),
            (0o700, 0o400, 0o400)
        );
        assert_eq!(
            fs::read(done.dir.join(REPORT_FILE)).unwrap(),
            b"{\"ok\":true}\n",
            "the record, one line"
        );
    }

    #[test]
    fn runtime_jsonl_names_every_write() {
        let h = home();
        let done = finished(&h, 1);
        let lines = log_of(&done.dir);
        let seqs: Vec<u64> = lines.iter().map(|line| line.seq).collect();
        let expected: Vec<u64> = (1..=u64::try_from(lines.len()).unwrap()).collect();
        assert_eq!(seqs, expected, "consecutive from 1");
        let ops: Vec<&str> = lines.iter().map(|line| line.op.as_str()).collect();
        let dirs = ops.iter().take_while(|op| **op == "create_dir").count();
        assert!(
            dirs >= 2,
            "doctor/, runs/ and the stage, as needed: {ops:?}"
        );
        assert_eq!(
            &ops[dirs..],
            [
                "chmod",
                "rename_noreplace",
                "write_file",
                "symlink_atomic",
                "chmod",
                "chmod"
            ]
        );
        let doctor = h.paths.doctor_dir();
        for line in &lines {
            assert!(
                Path::new(&line.path).starts_with(&doctor),
                "outside <state>/doctor/: {line:?}"
            );
        }
    }

    #[test]
    fn latest_moves_only_forward() {
        let link = |h: &Home| fs::read_link(h.paths.doctor_latest()).ok();
        let to = |n: u128| Path::new("runs").join(DoctorRunId::new(at(), ulid(n)).as_str());

        let h = home();
        assert_eq!(finished(&h, 2).latest, Latest::Moved, "missing: set");
        assert_eq!(link(&h), Some(to(2)));
        assert_eq!(finished(&h, 1).latest, Latest::Kept, "a newer one stays");
        assert_eq!(link(&h), Some(to(2)));
        assert_eq!(finished(&h, 3).latest, Latest::Moved, "an older one moves");
        assert_eq!(link(&h), Some(to(3)));

        let dangling = home();
        fs::create_dir_all(dangling.paths.doctor_dir()).unwrap();
        std::os::unix::fs::symlink(to(9), dangling.paths.doctor_latest()).unwrap();
        assert_eq!(
            finished(&dangling, 1).latest,
            Latest::Moved,
            "dangling: set"
        );
        assert_eq!(link(&dangling), Some(to(1)));

        let file = home();
        fs::create_dir_all(file.paths.doctor_dir()).unwrap();
        fs::write(file.paths.doctor_latest(), b"mine").unwrap();
        assert_eq!(
            finished(&file, 1).latest,
            Latest::NotALink,
            "a file: left alone"
        );
        assert_eq!(fs::read(file.paths.doctor_latest()).unwrap(), b"mine");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_hardening_failure_is_io_and_keeps_the_report() {
        let h = home();
        let runtime = start(&h, vec![ulid(1)]);
        let dir = runtime.dir();
        let failed = fsx::with_spec("fsx.write_atomic.before=error", || {
            runtime.finish(br#"{"ok":true}"#)
        });
        let failure = failed.err().unwrap();
        assert_eq!(
            (failure.exit, failure.error.code),
            (crate::doctor::exit::Exit::IoError, ErrorCode::Io)
        );
        let path = failure.error.details["path"].as_str().unwrap_or_default();
        assert!(path.ends_with(REPORT_FILE), "{path}");
        assert!(
            dir.is_dir(),
            "the run directory stays for the caller's report"
        );
    }
}
