//! `<cache>/omaddons/history_tail.json`, the history projection (M3-D37): the end of
//! `history.jsonl`, from the first line of the oldest of its newest [`HISTORY_TAIL_RUNS`]
//! runs with an undoable transaction, verbatim and in file order, so that `status
//! --cached` learns what bare `undo` would revert without reading a history of any size.
//! Runs with nothing undoable (backups, settings changes) are kept when they fall inside
//! but never count, so they cannot push the last undoable run out. Past
//! [`HISTORY_TAIL_MAX_BYTES`] the oldest lines go.
//!
//! Lines from concurrent runs interleave in the history, so a cut may fall inside a run:
//! `partial` names every run with lines before the cut, and a selection landing on one
//! needs older lines ([`Answer::NeedsOlder`]), which `status --cached` reports as unknown,
//! never as a guess.
//!
//! It is derived, never trusted: it covers the history up to `covers.bytes`, and
//! [`fresh`] believes it only while `history.jsonl` is exactly that long and ends with its
//! last line. `history::append` keeps it current under the appender's lock ([`appended`]);
//! anything it cannot follow marks it stale (`covers.bytes: null`), and the command
//! rebuilds it from the whole history after releasing the lock ([`rebuild_if_stale`]).
//! Writes are best effort: a projection that cannot be written costs one "unknown".
//!
//! It also keeps `skill_dirs`, the folders `robot-docs install-skill` wrote, newest first
//! (M4-D50): a skill line leaves `lines` like any other, so the list is kept apart, and
//! every installed skill stays known however old its line.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::history::{self, HistoryEntry, LineFacts, RunKey, line_facts, skill_dir_of};
use super::paths::Paths;
use super::store::{self, SchemaVersion, VersionStatus, Versioned};
use crate::error::Result;
use crate::fsx::{Content, Op, ScopeTable, WriteSession, Writer, ensure_dir_all, mutate};
use crate::limits::{HISTORY_TAIL_MAX_BYTES, HISTORY_TAIL_RUNS, SKILL_DIRS_MAX};
use crate::model::{Actor, TxId};

/// The projection file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HistoryTail {
    pub covers: Covers,
    /// Runs with lines before `covers.from` (run ids): never selected from here.
    #[serde(default)]
    pub partial: Vec<String>,
    /// When the newest line before `covers.from` was written: a run started later has no
    /// line before it.
    #[serde(default)]
    #[schemars(schema_with = "crate::contract::schema::timestamp_opt")]
    pub dropped_at: Option<jiff::Timestamp>,
    /// The folders `skill` history lines name, newest first, each once, at most
    /// [`SKILL_DIRS_MAX`]: every installed skill the skill drift check follows, however
    /// long ago its line left `lines`. `null` (or absent) when the projection was last
    /// written by a build that does not track them; [`rebuild_if_stale`] then rebuilds it.
    #[serde(default)]
    pub skill_dirs: Option<Vec<PathBuf>>,
    /// Every line from `covers.from` on, without its newline, in file order.
    #[serde(default)]
    pub lines: Vec<String>,
}

impl Versioned for HistoryTail {
    const KIND: &'static str = "history_tail";
    const CURRENT: SchemaVersion = SchemaVersion::new(1, 0);
}

/// What part of the history a projection holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Covers {
    /// The byte offset of its first line in `history.jsonl`.
    pub from: u64,
    /// The history's length it covers; `null` when it is stale.
    pub bytes: Option<u64>,
}

/// What bare `undo` would revert, as the projection can tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Every transaction of the run, newest first (as [`history::newest_run`] gives them).
    Found(Vec<HistoryEntry>),
    /// Nothing undoable in what it holds: nothing at all when `complete` (it holds the
    /// whole history), else unknown.
    Nothing { complete: bool },
    /// The run selected has lines older than the projection.
    NeedsOlder,
}

impl HistoryTail {
    /// What bare `undo` would revert, from the lines held. The newest undoable line is
    /// found by each line's facts (its ops skipped) and only its run's lines are read
    /// whole: what [`history::newest_run`] over every line gives, without building the
    /// ops of every run held. A line whose facts read but which does not read whole is
    /// skipped, as reading every line would skip it.
    pub fn answer(&self) -> Answer {
        let facts = facts_of(&self.lines);
        // The run of an undoable line.
        let undoable =
            |fact: &Option<LineFacts>| fact.as_ref().filter(|f| f.undoable).map(|f| f.run);
        let key = self
            .lines
            .iter()
            .zip(&facts)
            .rev()
            .filter_map(|(line, fact)| Some((line, undoable(fact)?)))
            .find(|(line, _)| !whole(std::iter::once(*line)).is_empty())
            .map(|(_, run)| run);
        let run_lines = self
            .lines
            .iter()
            .zip(&facts)
            .filter(|(_, fact)| key.is_some() && undoable(fact) == key)
            .map(|(line, _)| line);
        let entries = whole(run_lines);
        let Some(found) = history::newest_run(&entries, None, None) else {
            return Answer::Nothing {
                complete: self.covers.from == 0,
            };
        };
        let partial = found
            .run
            .is_some_and(|run| self.partial.contains(&run.to_string()));
        if partial {
            return Answer::NeedsOlder;
        }
        Answer::Found(found.entries.into_iter().cloned().collect())
    }

    /// [`history::chain_end`] of `entry` over the lines held (omad-8c50i.83), each read
    /// newest first for the three fields a link needs, never its ops. A line of the chain
    /// older than the projection ends the walk as a line the history lost does: nothing
    /// known, never a guess.
    pub fn chain_of(&self, entry: &HistoryEntry) -> history::ChainEnd {
        let find = |tx: TxId| {
            self.lines
                .iter()
                .rev()
                .filter_map(|line| history::line_link(line))
                .find(|(at, _)| *at == tx)
                .map(|(_, link)| link)
        };
        history::chain_end(
            entry.tx,
            (entry.kind, entry.reverts),
            find,
            self.lines.len(),
        )
    }

    /// The history length it covers when complete: `from` plus every line and its newline.
    fn end(&self) -> u64 {
        self.covers.from + self.lines.iter().map(|l| l.len() as u64 + 1).sum::<u64>()
    }

    /// The folders `skill` lines installed into, newest first; `None` when this projection
    /// does not track them (an older build wrote it), so only `Paths::skill_dir()` is known.
    pub fn skill_dirs(&self) -> Option<&[PathBuf]> {
        self.skill_dirs.as_deref()
    }
}

/// The projection when it matches `history.jsonl` now: one `stat` of the history and,
/// when it holds lines, one read of its last line's length at the end.
pub fn fresh(paths: &Paths) -> Option<HistoryTail> {
    let tail = load(paths)?;
    let bytes = tail.covers.bytes?;
    let len = std::fs::metadata(paths.history_file()).map_or(0, |m| m.len());
    // ubs:ignore — comparing file lengths, not secrets
    (len == bytes && tail.end() == bytes && ends_with_last(paths, &tail, bytes)).then_some(tail)
}

/// Whether the history's bytes before `at` end with `tail`'s last line and a newline (an
/// empty projection holds nothing to compare).
fn ends_with_last(paths: &Paths, tail: &HistoryTail, at: u64) -> bool {
    let Some(last) = tail.lines.last() else {
        return true;
    };
    let len = last.len() as u64 + 1;
    let Some(start) = at.checked_sub(len) else {
        return false;
    };
    let Ok(mut file) = std::fs::File::open(paths.history_file()) else {
        return false;
    };
    let mut bytes = vec![0; usize::try_from(len).unwrap_or(usize::MAX)];
    file.seek(SeekFrom::Start(start)).is_ok()
        && file.read_exact(&mut bytes).is_ok()
        && bytes.strip_suffix(b"\n") == Some(last.as_bytes())
}

/// Follows one append to `history.jsonl` (`appended`: the bytes written at `before`,
/// one line and its newline, after a newline closing a cut-short line when there was
/// one), under the appender's lock. A projection that covered exactly the history before
/// takes the line and drops what it no longer needs; any other is marked stale. Best
/// effort, never the append's failure.
pub fn appended(paths: &Paths, before: u64, appended: &[u8]) {
    let Some(mut tail) = load(paths) else {
        // None yet, or unreadable: the command rebuilds it after its lock.
        return;
    };
    let line = appended
        .strip_suffix(b"\n")
        .filter(|l| !l.contains(&b'\n'))
        .and_then(|l| std::str::from_utf8(l).ok());
    // ubs:ignore — comparing file lengths, not secrets
    let covered = tail.covers.bytes == Some(before);
    // ubs:ignore — comparing file lengths, not secrets
    let follows = covered && tail.end() == before && ends_with_last(paths, &tail, before);
    match line {
        Some(line) if follows => {
            follow(&mut tail, line);
            tail.covers.bytes = Some(tail.end());
        }
        _ if tail.covers.bytes.is_none() => return,
        _ => tail.covers.bytes = None,
    }
    let _ = write(paths, &tail);
}

/// Adds `line` (appended at the projection's end) to `tail`, then [`trim`]s it, reading
/// each line held once. A run it has not seen that started before the newest line it
/// dropped may have lines before it, so it is partial (conservative: a false "partial"
/// costs one rebuild, never a wrong answer). A `skill` line's folder moves to the front of
/// `skill_dirs` when the projection tracks them; one that does not stays untracked until
/// a rebuild. [`trim`] never touches `skill_dirs`.
fn follow(tail: &mut HistoryTail, line: &str) {
    let mut facts = facts_of(&tail.lines);
    let new = line_facts(line);
    if let Some(RunKey::Run(run)) = new.map(|f| f.run) {
        let id = run.to_string();
        let seen = facts.iter().flatten().any(|f| f.run == RunKey::Run(run));
        // A line of it before the projection was written after the run started and no
        // later than `dropped_at`; a run commits nothing within its first millisecond.
        let older = tail.dropped_at.is_some_and(|at| {
            i128::from(run.ulid().timestamp_ms()) < i128::from(at.as_millisecond())
        });
        if !seen && older && !tail.partial.contains(&id) {
            tail.partial.push(id);
        }
    }
    tail.lines.push(line.to_owned());
    facts.push(new);
    if let (Some(dir), Some(dirs)) = (skill_dir_of(line), tail.skill_dirs.as_mut()) {
        dirs.retain(|known| *known != dir);
        dirs.insert(0, dir);
        dirs.truncate(SKILL_DIRS_MAX);
    }
    trim(tail, &facts);
}

/// The folders the `skill` lines among `lines` (in file order) name: newest first, each
/// once, at most [`SKILL_DIRS_MAX`]. The list [`follow`] keeps over the same lines, since
/// both are the most recently installed distinct folders.
fn skill_dirs_of(lines: &[String]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for dir in lines.iter().rev().filter_map(|line| skill_dir_of(line)) {
        if dirs.len() == SKILL_DIRS_MAX {
            break;
        }
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Every line's facts, in order.
fn facts_of(lines: &[String]) -> Vec<Option<LineFacts>> {
    lines.iter().map(|l| line_facts(l)).collect()
}

/// The transactions `lines` (without their newlines, in file order) read whole.
fn whole<'l>(lines: impl Iterator<Item = &'l String>) -> Vec<HistoryEntry> {
    let mut text = String::new();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    history::parse(&text, &history::HistoryFilter::default()).entries
}

/// Drops `tail`'s lines (whose `facts` these are) before the first line of the oldest of
/// its newest [`HISTORY_TAIL_RUNS`] runs with an undoable transaction, then the oldest
/// lines while it holds more than [`HISTORY_TAIL_MAX_BYTES`]; a run cut there becomes
/// partial.
fn trim(tail: &mut HistoryTail, facts: &[Option<LineFacts>]) {
    let mut first: BTreeMap<RunKey, usize> = BTreeMap::new();
    for (i, f) in facts.iter().enumerate() {
        if let Some(f) = f {
            first.entry(f.run).or_insert(i);
        }
    }
    // The newest undoable runs, by their newest undoable line.
    let mut newest: Vec<RunKey> = Vec::new();
    for f in facts.iter().rev().flatten() {
        if f.undoable && !newest.contains(&f.run) {
            newest.push(f.run);
            if newest.len() == HISTORY_TAIL_RUNS {
                break;
            }
        }
    }
    let mut start = if newest.len() < HISTORY_TAIL_RUNS {
        0
    } else {
        newest
            .iter()
            .filter_map(|r| first.get(r))
            .copied()
            .min()
            .unwrap_or(0)
    };
    let mut held: u64 = tail
        .lines
        .get(start..)
        .unwrap_or_default()
        .iter()
        .map(|l| l.len() as u64 + 1)
        .sum();
    while held > HISTORY_TAIL_MAX_BYTES
        && let Some(line) = tail.lines.get(start)
    {
        held -= line.len() as u64 + 1;
        start += 1;
    }
    if start == 0 {
        return;
    }
    // `facts` are the lines' own, one a line, so both split at `start`; were they not,
    // nothing is dropped.
    let (Some((before, after)), Some(cut)) =
        (facts.split_at_checked(start), tail.lines.get(..start))
    else {
        return;
    };
    let cut_bytes: u64 = cut.iter().map(|l| l.len() as u64 + 1).sum();
    let dropped: BTreeSet<RunKey> = before.iter().flatten().map(|f| f.run).collect();
    let kept: BTreeSet<RunKey> = after.iter().flatten().map(|f| f.run).collect();
    let mut partial: BTreeSet<String> = tail
        .partial
        .iter()
        .filter(|id| {
            kept.iter()
                .any(|r| run_id(*r).as_deref() == Some(id.as_str()))
        })
        .cloned()
        .collect();
    partial.extend(dropped.intersection(&kept).filter_map(|r| run_id(*r)));
    let newest_dropped = before.iter().flatten().map(|f| f.at).max();
    tail.dropped_at = tail.dropped_at.max(newest_dropped);
    tail.covers.from += cut_bytes;
    tail.lines.drain(..start);
    tail.partial = partial.into_iter().collect();
}

/// A run key's id; a transaction from before M2 is a run by itself and has none.
fn run_id(run: RunKey) -> Option<String> {
    match run {
        RunKey::Run(id) => Some(id.to_string()),
        RunKey::Single(_) => None,
    }
}

/// The projection built from the whole history (its complete lines).
pub fn build(paths: &Paths) -> Result<HistoryTail> {
    Ok(HistoryTail::from_bytes(&history::bytes(paths)?))
}

impl HistoryTail {
    /// [`HistoryTail::from_bytes`] of a history that is text.
    #[cfg(test)]
    fn from_text(text: &str) -> Self {
        Self::from_bytes(text.as_bytes())
    }

    /// The projection of a whole history's `bytes`, its skill folders read from every
    /// complete line before any is dropped.
    ///
    /// The offsets (`covers`, [`HistoryTail::end`]) count the file's own bytes, so each
    /// line is held exactly as written: split at `\n` alone (a `\r` before it stays in
    /// its line). A line that is not UTF-8 (one a crash cut inside a character, closed
    /// off by the next append) cannot be held as text: decoded with replacement
    /// characters it would be longer than it is on disk, and the projection would never
    /// again match the history's length. No reader takes such a line anyway, so the
    /// projection starts after the last one, as if [`trim`] had dropped what came before.
    fn from_bytes(bytes: &[u8]) -> Self {
        // A last line without its newline is not covered: the next append closes it off.
        let complete = bytes
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |at| at + 1);
        let mut raw: Vec<&[u8]> = bytes
            .get(..complete)
            .unwrap_or_default()
            .split(|b| *b == b'\n')
            .collect();
        // What follows the last newline: nothing.
        raw.pop();
        let cut = raw
            .iter()
            .rposition(|line| std::str::from_utf8(line).is_err())
            .map_or(0, |at| at + 1);
        let (before, held) = raw.split_at(cut);
        let text = |line: &&[u8]| String::from_utf8_lossy(line).into_owned();
        let before: Vec<String> = before.iter().map(text).collect();
        let lines: Vec<String> = held.iter().map(text).collect();
        let every: Vec<String> = before.iter().chain(&lines).cloned().collect();
        let mut tail = Self {
            skill_dirs: Some(skill_dirs_of(&every)),
            lines,
            ..Self::default()
        };
        if cut > 0 {
            // What `trim` records of the lines it drops: where the projection starts,
            // the runs with lines on both sides, and when the newest dropped line was
            // written.
            let dropped = facts_of(&before);
            let kept: BTreeSet<RunKey> = facts_of(&tail.lines)
                .iter()
                .flatten()
                .map(|f| f.run)
                .collect();
            tail.covers.from = raw
                .get(..cut)
                .unwrap_or_default()
                .iter()
                .map(|line| line.len() as u64 + 1)
                .sum();
            tail.partial = dropped
                .iter()
                .flatten()
                .map(|f| f.run)
                .filter(|run| kept.contains(run))
                .filter_map(run_id)
                .collect::<BTreeSet<String>>()
                .into_iter()
                .collect();
            tail.dropped_at = dropped.iter().flatten().map(|f| f.at).max();
        }
        let facts = facts_of(&tail.lines);
        trim(&mut tail, &facts);
        tail.covers.bytes = Some(tail.end());
        tail
    }
}

/// Rebuilds the projection when it is missing, stale, cannot answer (the run it would
/// select has lines older than it) or does not track the skill folders (an older build
/// rewrote it), and rings the doorbell when that rewrote it: `status --cached` then
/// reports a last change it could not before (M3-D4). Run by a command that changes
/// something, after it released the global lock; one `stat` and one small read while the
/// projection is fresh. Best effort.
pub fn rebuild_if_stale(paths: &Paths, command: &str, actor: Actor) {
    // ubs:ignore — comparing an enum variant, not a secret
    if fresh(paths).is_some_and(|t| t.answer() != Answer::NeedsOlder && t.skill_dirs.is_some()) {
        return;
    }
    let Ok(tail) = build(paths) else {
        return;
    };
    // ubs:ignore — comparing projections, not secrets
    if load(paths).as_ref() != Some(&tail) && write(paths, &tail).is_ok_and(|wrote| wrote) {
        super::doorbell::ring(paths, command, actor);
    }
}

/// The projection file; missing, corrupt or newer reads as none.
fn load(paths: &Paths) -> Option<HistoryTail> {
    match store::load::<HistoryTail>(&paths.history_tail()) {
        Ok(Some(loaded)) if loaded.status != VersionStatus::Newer => Some(loaded.value),
        _ => None,
    }
}

/// Writes the projection unless a newer omaddons wrote it; whether it wrote.
fn write(paths: &Paths, tail: &HistoryTail) -> Result<bool> {
    let path = paths.history_tail();
    if store::newer_on_disk::<HistoryTail>(&path) {
        return Ok(false);
    }
    let json = store::encode(tail)?;
    let scopes = ScopeTable::new(paths, &[], None)?;
    let mut s = WriteSession::untracked(Writer::Derived, &scopes, "history-tail");
    ensure_dir_all(&mut s, paths.cache_dir())?;
    let op = Op::WriteFile {
        content: Content::Bytes(&json),
        mode: Some(0o644),
    };
    mutate(&mut s, &path, op)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use ulid::Ulid;

    use super::*;
    use crate::fsx::{ScopeTable, WriteSession, Writer};
    use crate::model::{FolderName, RunId, TargetKey, TxId, TxKind};
    use crate::state::history::{
        FolderOp, HistoryEntry, HistoryFilter, HistoryOp, SettingEntry, TxResult, newest_run,
    };

    const TARGET: &str = "01JB8Q2V9W0000000000000000";

    struct Fixture {
        _dir: tempfile::TempDir,
        paths: Paths,
        scopes: ScopeTable,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let paths = Paths::with_roots(&root, root.join("c"), root.join("s"), root.join("k"));
        std::fs::create_dir_all(paths.state_dir()).unwrap();
        let scopes = ScopeTable::new(&paths, &[], None).unwrap();
        Fixture {
            _dir: dir,
            paths,
            scopes,
        }
    }

    impl Fixture {
        fn append(&self, entry: &HistoryEntry) {
            let mut s = WriteSession::untracked(Writer::Mutating, &self.scopes, "test");
            history::append(&mut s, &self.paths, entry).unwrap();
        }

        fn setting(&self) {
            let mut s = WriteSession::untracked(Writer::Mutating, &self.scopes, "test");
            let entry = SettingEntry::now(
                TxKind::Config,
                None,
                Actor::Human,
                None,
                vec!["omaddons".into(), "config".into(), "set".into()],
            );
            history::append_setting(&mut s, &self.paths, &entry).unwrap();
        }

        /// `robot-docs install-skill --dir <dir>`'s line.
        fn skill(&self, dir: &str) {
            let mut s = WriteSession::untracked(Writer::Mutating, &self.scopes, "test");
            history::append_setting(&mut s, &self.paths, &skill_entry(dir)).unwrap();
        }

        /// What bare `undo` reverts over the whole history, by transaction.
        fn full(&self) -> Option<Vec<TxId>> {
            let entries = history::read(&self.paths, &HistoryFilter::default())
                .unwrap()
                .entries;
            newest_run(&entries, None, None).map(|r| r.entries.iter().map(|e| e.tx).collect())
        }

        fn rebuild(&self) {
            rebuild_if_stale(&self.paths, "test", Actor::Human);
        }
    }

    /// A transaction of `run` with `ops` folder ops.
    fn entry(kind: TxKind, run: RunId, ops: usize) -> HistoryEntry {
        HistoryEntry {
            schema_version: history::CURRENT,
            tx: TxId::new(),
            kind,
            at: crate::clock::now(),
            target: Some(TARGET.parse::<TargetKey>().unwrap()),
            targets: Vec::new(),
            actor: Actor::Agent,
            reason: None,
            argv: vec!["omaddons".into(), "install".into()],
            ops: (0..ops)
                .map(|i| HistoryOp {
                    op: FolderOp::Add,
                    folder: FolderName::new(&format!("Folder{i:06}")).unwrap(),
                    addon: "Big".into(),
                    edit: None,
                    backup: None,
                    from: None,
                    files: None,
                })
                .collect(),
            result: TxResult::Committed,
            reverts: None,
            sv_deferred: false,
            sv_restored: None,
            created_addons_dir: false,
            run: Some(run),
            backup: None,
            plan: None,
            doctor_run_id: None,
            repairs: Vec::new(),
            transitions: Vec::new(),
        }
    }

    /// A repair of `run` (M4-D31): target-less, its client in `targets`, no folder ops.
    fn repair(run: RunId) -> HistoryEntry {
        HistoryEntry {
            kind: TxKind::Repair,
            target: None,
            targets: vec![TARGET.parse::<TargetKey>().unwrap()],
            argv: vec!["omaddons".into(), "doctor".into(), "fix".into()],
            doctor_run_id: Some("2026-10-25T12:00:00Z__01M9Z00000000000000000000".into()),
            ..entry(TxKind::Repair, run, 0)
        }
    }

    /// A `skill` line naming `dir`.
    fn skill_entry(dir: &str) -> SettingEntry {
        SettingEntry {
            dir: Some(PathBuf::from(dir)),
            ..SettingEntry::now(
                TxKind::Skill,
                None,
                Actor::Human,
                None,
                vec![
                    "omaddons".into(),
                    "robot-docs".into(),
                    "install-skill".into(),
                ],
            )
        }
    }

    fn paths_of(dirs: &[&str]) -> Vec<PathBuf> {
        dirs.iter().map(PathBuf::from).collect()
    }

    fn found(tail: &HistoryTail) -> Option<Vec<TxId>> {
        match tail.answer() {
            Answer::Found(run) => Some(run.iter().map(|e| e.tx).collect()),
            _ => None,
        }
    }

    #[test]
    fn a_repair_line_is_the_last_change_the_projection_answers() {
        let f = fixture();
        f.rebuild();
        f.append(&entry(TxKind::Install, RunId::new(), 1));
        let fix = repair(RunId::new());
        f.append(&fix);
        let tail = fresh(&f.paths).expect("kept current by every append");
        assert_eq!(
            found(&tail),
            Some(vec![fix.tx]),
            "the repair is the last change"
        );
        assert_eq!(found(&tail), f.full(), "as the whole history says");
        let line = serde_json::to_string(&fix).unwrap();
        assert!(
            tail.lines.contains(&line),
            "held verbatim: {:?}",
            tail.lines
        );
    }

    /// An install with a `null` target reads by its facts but not whole: skipped, as
    /// reading every line skips it, so the run before it is chosen.
    #[test]
    fn a_target_less_line_of_another_kind_is_skipped_as_reading_every_line_skips_it() {
        let (older, newer) = (RunId::new(), RunId::new());
        let good = line_at(TxKind::Install, older, 1_790_000_000_000);
        let mut broken: serde_json::Value =
            serde_json::from_str(&line_at(TxKind::Install, newer, 1_790_000_001_000)).unwrap();
        broken["target"] = serde_json::Value::Null;
        let broken = broken.to_string();
        assert!(
            line_facts(&broken).is_some_and(|f| f.undoable),
            "its facts read"
        );
        let text = format!("{good}\n{broken}\n");
        let entries = history::parse(&text, &HistoryFilter::default()).entries;
        assert_eq!(entries.len(), 1, "it does not read whole");
        let full = newest_run(&entries, None, None)
            .map(|r| r.entries.iter().map(|e| e.tx).collect::<Vec<TxId>>());
        let projected = match HistoryTail::from_text(&text).answer() {
            Answer::Found(run) => Some(run.iter().map(|e| e.tx).collect()),
            _ => None,
        };
        assert!(full.is_some());
        assert_eq!(projected, full);
    }

    #[test]
    fn a_projection_follows_every_append_and_equals_a_rebuild() {
        let f = fixture();
        f.rebuild();
        let (a, b) = (RunId::new(), RunId::new());
        f.append(&entry(TxKind::Install, a, 1));
        f.append(&entry(TxKind::Update, b, 1));
        f.setting();
        f.append(&entry(TxKind::Install, a, 1));
        let tail = fresh(&f.paths).expect("kept current by every append");
        assert_eq!(tail.covers.from, 0, "the whole history while it is short");
        assert_eq!(tail, build(&f.paths).unwrap());
        assert_eq!(found(&tail), f.full());
        assert_eq!(found(&tail).unwrap().len(), 2, "run a's two lines");
    }

    #[test]
    fn sixteen_undoable_runs_stay_whole_and_backups_and_settings_never_count() {
        let f = fixture();
        f.rebuild();
        let update = RunId::new();
        f.append(&entry(TxKind::Update, update, 1));
        // A run's later line, after 40 backups and 20 settings changes.
        for _ in 0..40 {
            f.append(&entry(TxKind::Backup, RunId::new(), 0));
        }
        for _ in 0..20 {
            f.setting();
        }
        let tail = fresh(&f.paths).unwrap();
        assert_eq!(
            tail.covers.from, 0,
            "nothing undoable pushed the update out"
        );
        assert_eq!(found(&tail), f.full());
        // Twenty more undoable runs, each started as its command starts: only the newest
        // sixteen stay, whole.
        let mut runs = Vec::new();
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(2));
            let run = RunId::new();
            f.append(&entry(TxKind::Install, run, 1));
            runs.push(run);
        }
        // The oldest run held commits again: the newest now, with both its lines.
        f.append(&entry(TxKind::Install, runs[4], 1));
        let tail = fresh(&f.paths).unwrap();
        assert!(tail.covers.from > 0);
        let held: BTreeSet<RunKey> = tail
            .lines
            .iter()
            .filter_map(|l| line_facts(l))
            .filter(|f| f.undoable)
            .map(|f| f.run)
            .collect();
        assert_eq!(held.len(), HISTORY_TAIL_RUNS, "{held:?}");
        assert_eq!(found(&tail), f.full());
        assert_eq!(found(&tail).unwrap().len(), 2);
        assert_eq!(tail, build(&f.paths).unwrap(), "a rebuild agrees");
    }

    #[test]
    fn the_byte_cap_drops_the_oldest_lines_and_marks_a_run_it_cuts() {
        let f = fixture();
        f.rebuild();
        let straddling = RunId::new();
        std::thread::sleep(std::time::Duration::from_millis(2));
        f.append(&entry(TxKind::Install, straddling, 1));
        // About 100 KB a line: twelve of them pass the cap, within sixteen runs.
        for _ in 0..12 {
            f.append(&entry(TxKind::Install, RunId::new(), 2_000));
        }
        f.append(&entry(TxKind::Update, straddling, 1));
        let tail = fresh(&f.paths).unwrap();
        let held: u64 = tail.lines.iter().map(|l| l.len() as u64 + 1).sum();
        assert!(held <= HISTORY_TAIL_MAX_BYTES, "{held}");
        assert!(tail.covers.from > 0);
        assert_eq!(tail.partial, [straddling.to_string()]);
        assert_eq!(tail.answer(), Answer::NeedsOlder, "never a guess");
        assert_eq!(tail, build(&f.paths).unwrap(), "a rebuild cuts the same");
    }

    /// omad-8c50i.83: the projection follows the last change's chain of undos (an install,
    /// its undo, the redo) through the lines it holds, to what the whole history gives;
    /// an install the byte cap dropped leaves both unknown there, never a guess.
    #[test]
    fn a_chain_of_undos_is_followed_through_the_lines_held_and_unknown_past_them() {
        // (case, the install's folder ops, whether the projection still holds it)
        for (case, ops, held) in [("held", 1, true), ("dropped by the cap", 8_000, false)] {
            let f = fixture();
            f.rebuild();
            let install = entry(TxKind::Install, RunId::new(), ops);
            let mut undo = entry(TxKind::Undo, RunId::new(), 1);
            undo.reverts = Some(install.tx);
            let mut redo = entry(TxKind::Undo, RunId::new(), 1);
            redo.reverts = Some(undo.tx);
            for line in [&install, &undo, &redo] {
                f.append(line);
            }
            let tail = fresh(&f.paths).unwrap();
            assert_eq!(found(&tail), Some(vec![redo.tx]), "{case}");
            let entries = history::read(&f.paths, &HistoryFilter::default())
                .unwrap()
                .entries;
            let whole = history::chain_in(&entries, &redo);
            assert_eq!(
                whole,
                history::ChainEnd {
                    original: Some(history::OriginalChange {
                        tx: install.tx,
                        kind: TxKind::Install,
                    }),
                    redo: Some(false),
                },
                "{case}: the whole history reaches the install"
            );
            let want = if held {
                whole
            } else {
                history::ChainEnd::default()
            };
            assert_eq!(tail.chain_of(&redo), want, "{case}");
        }
    }

    #[test]
    fn a_new_run_started_before_the_newest_line_dropped_may_have_older_lines() {
        let early = RunId::new();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let first = serde_json::to_string(&entry(TxKind::Install, RunId::new(), 1)).unwrap();
        let mut tail = HistoryTail {
            covers: Covers {
                from: 1_000,
                bytes: None,
            },
            dropped_at: Some(crate::clock::now()),
            lines: vec![first],
            ..HistoryTail::default()
        };
        std::thread::sleep(std::time::Duration::from_millis(5));
        let later = serde_json::to_string(&entry(TxKind::Install, early, 1)).unwrap();
        follow(&mut tail, &later);
        assert_eq!(tail.partial, [early.to_string()]);
        let newer = serde_json::to_string(&entry(TxKind::Install, RunId::new(), 1)).unwrap();
        follow(&mut tail, &newer);
        assert_eq!(tail.partial.len(), 1, "a run started after it is new");
        // Nothing dropped yet: no run can have older lines.
        let mut whole = HistoryTail::default();
        follow(&mut whole, &later);
        assert!(whole.partial.is_empty());
    }

    #[test]
    fn a_projection_is_believed_only_while_it_matches_the_history() {
        let f = fixture();
        assert_eq!(fresh(&f.paths), None, "missing");
        f.rebuild();
        let tail = fresh(&f.paths).unwrap();
        assert_eq!(tail.answer(), Answer::Nothing { complete: true });
        f.append(&entry(TxKind::Install, RunId::new(), 1));
        assert!(fresh(&f.paths).is_some());

        // A line written behind its back.
        let line = serde_json::to_string(&entry(TxKind::Install, RunId::new(), 1)).unwrap();
        let mut text = std::fs::read_to_string(f.paths.history_file()).unwrap();
        text.push_str(&line);
        text.push('\n');
        std::fs::write(f.paths.history_file(), text).unwrap();
        assert_eq!(fresh(&f.paths), None);
        // The next append cannot follow it: stale until a rebuild.
        f.append(&entry(TxKind::Install, RunId::new(), 1));
        assert_eq!(load(&f.paths).unwrap().covers.bytes, None);
        assert_eq!(fresh(&f.paths), None);
        f.rebuild();
        let tail = fresh(&f.paths).unwrap();
        assert_eq!(found(&tail), f.full());

        // Corrupt, or deleted: never believed.
        std::fs::write(f.paths.history_tail(), b"{ not json").unwrap();
        assert_eq!(fresh(&f.paths), None);
        std::fs::remove_file(f.paths.history_tail()).unwrap();
        assert_eq!(fresh(&f.paths), None);
        f.append(&entry(TxKind::Install, RunId::new(), 1));
        assert!(
            !f.paths.history_tail().exists(),
            "an append never builds one"
        );
        f.rebuild();
        assert!(fresh(&f.paths).is_some());
    }

    #[test]
    fn a_rebuild_rings_only_when_it_rewrote_the_projection() {
        let f = fixture();
        let bell = f.paths.doorbell_file();
        f.rebuild();
        assert!(bell.exists());
        std::fs::remove_file(&bell).unwrap();
        f.rebuild();
        assert!(!bell.exists(), "a fresh projection is left alone");
    }

    /// The projection counts the history's own bytes. A line that is not UTF-8 (a crash
    /// cut it inside a character, and the next append closed it off) and a line ending in
    /// CRLF (a hand edit) are both longer or shorter as decoded text than on disk: built
    /// from text, the projection would never match the history's length again, and every
    /// command would rebuild it to the same wrong numbers. Built from bytes it is fresh
    /// after one rebuild, answers as the whole history does, and follows later appends.
    #[test]
    fn a_projection_matches_a_history_holding_bytes_that_are_not_its_text() {
        use std::io::Write as _;
        let raw_append = |f: &Fixture, bytes: &[u8]| {
            std::fs::OpenOptions::new()
                .append(true)
                .open(f.paths.history_file())
                .unwrap()
                .write_all(bytes)
                .unwrap();
        };
        let len = |f: &Fixture| std::fs::metadata(f.paths.history_file()).unwrap().len();

        // A line cut inside a two-byte character, closed off by the next append.
        let f = fixture();
        f.append(&entry(TxKind::Install, RunId::new(), 1));
        raw_append(
            &f,
            b"{\"tx\":\"01M7A1B2C3D4E5F6G7H8J9K0MN\",\"reason\":\"caf\xc3",
        );
        f.append(&entry(TxKind::Install, RunId::new(), 2));
        assert_eq!(fresh(&f.paths), None, "an append it could not follow");
        f.rebuild();
        let tail = fresh(&f.paths).expect("fresh after one rebuild");
        assert_eq!(tail.covers.bytes, Some(len(&f)));
        assert!(
            tail.covers.from > 0,
            "it starts after the line it cannot hold"
        );
        assert_eq!(found(&tail), f.full());
        f.append(&entry(TxKind::Install, RunId::new(), 3));
        let tail = fresh(&f.paths).expect("it follows the next append");
        assert_eq!((tail.covers.bytes, found(&tail)), (Some(len(&f)), f.full()));

        // A line ending in CRLF.
        let f = fixture();
        f.append(&entry(TxKind::Install, RunId::new(), 1));
        let mut line = serde_json::to_vec(&entry(TxKind::Install, RunId::new(), 2)).unwrap();
        line.extend_from_slice(b"\r\n");
        raw_append(&f, &line);
        f.rebuild();
        let tail = fresh(&f.paths).expect("fresh after one rebuild");
        assert_eq!(
            (tail.covers, found(&tail)),
            (
                Covers {
                    from: 0,
                    bytes: Some(len(&f))
                },
                f.full()
            )
        );
        f.append(&entry(TxKind::Install, RunId::new(), 3));
        assert!(fresh(&f.paths).is_some());
    }

    /// A projection a newer omaddons wrote is never overwritten, whether this build still
    /// decodes it or not (a newer major may reshape a field): a rebuild and an append
    /// both leave its bytes alone.
    #[test]
    fn a_newer_projection_is_never_overwritten_decoded_or_not() {
        for newer in [
            r#"{"schema_version":"9.0","covers":{"from":0,"bytes":null}}"#,
            r#"{"schema_version":"9.0","covers":"a shape this build cannot decode","lines":[]}"#,
        ] {
            let f = fixture();
            f.append(&entry(TxKind::Install, RunId::new(), 1));
            std::fs::create_dir_all(f.paths.cache_dir()).unwrap();
            std::fs::write(f.paths.history_tail(), newer).unwrap();
            f.rebuild();
            f.append(&entry(TxKind::Install, RunId::new(), 2));
            f.rebuild();
            assert_eq!(
                std::fs::read_to_string(f.paths.history_tail()).unwrap(),
                newer
            );
        }
    }

    #[test]
    fn a_projection_that_cannot_be_written_never_fails_an_append() {
        let f = fixture();
        std::fs::create_dir_all(f.paths.cache_dir().parent().unwrap()).unwrap();
        std::fs::write(f.paths.cache_dir(), b"a file where the cache dir belongs").unwrap();
        f.rebuild();
        f.append(&entry(TxKind::Install, RunId::new(), 1));
        assert_eq!(fresh(&f.paths), None);
    }

    /// A small deterministic generator for the interleavings.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self, below: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % below
        }

        fn pick<T: Copy>(&mut self, from: &[T]) -> T {
            from[usize::try_from(self.next(from.len() as u64)).unwrap()]
        }
    }

    /// A history line of `kind` by `run`, written at `ms`; a `skill` line names one of 11
    /// folders, by `ms`, so folders repeat and outnumber [`SKILL_DIRS_MAX`].
    fn line_at(kind: TxKind, run: RunId, ms: i64) -> String {
        let at = jiff::Timestamp::from_millisecond(ms).unwrap();
        if kind.is_setting() {
            let mut setting =
                SettingEntry::now(kind, None, Actor::Human, None, vec!["omaddons".into()]);
            setting.run = run;
            setting.at = at;
            if kind == TxKind::Skill {
                setting.dir = Some(PathBuf::from(format!("/skills/{}", ms % 11)));
            }
            serde_json::to_string(&setting).unwrap()
        } else if kind == TxKind::Repair {
            serde_json::to_string(&HistoryEntry { at, ..repair(run) }).unwrap()
        } else {
            serde_json::to_string(&HistoryEntry {
                at,
                ..entry(kind, run, 1)
            })
            .unwrap()
        }
    }

    #[test]
    fn the_projection_selects_what_the_whole_history_does_over_random_interleavings() {
        let kinds = [
            TxKind::Install,
            TxKind::Update,
            TxKind::Remove,
            TxKind::Undo,
            TxKind::Backup,
            TxKind::Config,
            TxKind::Repair,
            TxKind::Skill,
        ];
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let (mut found, mut needs_older) = (0, 0);
        for case in 0..1_000 {
            // Commands start on a clock, a few at a time, and commit their transactions
            // later, interleaved; one that is done commits nothing more.
            let mut ms: i64 = 1_790_000_000_000;
            let mut running: Vec<RunId> = Vec::new();
            let mut tail = HistoryTail {
                skill_dirs: Some(Vec::new()),
                ..HistoryTail::default()
            };
            let mut text = String::new();
            for _ in 0..=rng.next(80) {
                ms += i64::try_from(rng.next(50)).unwrap() + 2;
                if running.is_empty() || (running.len() < 4 && rng.next(3) == 0) {
                    let started = u64::try_from(ms - 1).unwrap();
                    running.push(RunId::from_ulid(Ulid::from_parts(
                        started,
                        u128::from(rng.next(u64::MAX)),
                    )));
                }
                let run = rng.pick(&running);
                let line = line_at(rng.pick(&kinds), run, ms);
                follow(&mut tail, &line);
                text.push_str(&line);
                text.push('\n');
                if rng.next(3) == 0 {
                    running.retain(|r| *r != run);
                }
            }
            assert_eq!(
                tail.skill_dirs,
                HistoryTail::from_text(&text).skill_dirs,
                "case {case}: the followed skill folders are the rebuilt ones"
            );
            let entries = history::parse(&text, &HistoryFilter::default()).entries;
            let full = newest_run(&entries, None, None)
                .map(|r| r.entries.iter().map(|e| e.tx).collect::<Vec<TxId>>());
            match tail.answer() {
                Answer::Found(run) => {
                    found += 1;
                    let txs: Vec<TxId> = run.iter().map(|e| e.tx).collect();
                    assert_eq!(Some(txs), full, "case {case}");
                }
                Answer::Nothing { .. } => assert_eq!(full, None, "case {case}"),
                // Unknown, never a wrong run: the command's rebuild answers it.
                Answer::NeedsOlder => {
                    needs_older += 1;
                    let rebuilt = match HistoryTail::from_text(&text).answer() {
                        Answer::Found(run) => Some(run.iter().map(|e| e.tx).collect()),
                        _ => None,
                    };
                    assert_eq!(rebuilt, full, "case {case}: the rebuild answers");
                    assert!(rebuilt.is_some(), "case {case}");
                }
            }
        }
        // A run outlives sixteen others only rarely.
        assert!(
            needs_older * 20 < found,
            "{found} found, {needs_older} needing older lines"
        );
    }

    /// The newest undoable line reads by its facts but not whole (a folder name the format
    /// refuses): skipped, as reading every line skips it, so the run before it is chosen.
    #[test]
    fn a_line_that_reads_only_by_its_facts_is_skipped_as_reading_every_line_skips_it() {
        let (older, newer) = (RunId::new(), RunId::new());
        let good = line_at(TxKind::Install, older, 1_790_000_000_000);
        let mut broken: serde_json::Value =
            serde_json::from_str(&line_at(TxKind::Update, newer, 1_790_000_001_000)).unwrap();
        broken["ops"][0]["folder"] = serde_json::json!("../Escape");
        let broken = broken.to_string();
        assert!(
            line_facts(&broken).is_some_and(|f| f.undoable),
            "its facts read"
        );
        let text = format!("{good}\n{broken}\n");
        let entries = history::parse(&text, &HistoryFilter::default()).entries;
        assert_eq!(entries.len(), 1, "it does not read whole");
        let full = newest_run(&entries, None, None)
            .map(|r| r.entries.iter().map(|e| e.tx).collect::<Vec<TxId>>());
        let projected = match HistoryTail::from_text(&text).answer() {
            Answer::Found(run) => Some(run.iter().map(|e| e.tx).collect()),
            _ => None,
        };
        assert!(full.is_some());
        assert_eq!(projected, full);
    }

    #[test]
    fn commands_one_after_another_never_need_a_rebuild() {
        let mut rng = Rng(7);
        let mut ms: i64 = 1_790_000_000_000;
        let mut tail = HistoryTail::default();
        for _ in 0..200 {
            ms += 1_000;
            let run = RunId::from_ulid(Ulid::from_parts(
                u64::try_from(ms).unwrap(),
                u128::from(rng.next(u64::MAX)),
            ));
            for _ in 0..=rng.next(3) {
                ms += 10;
                follow(&mut tail, &line_at(TxKind::Update, run, ms));
            }
            assert!(tail.partial.is_empty());
            assert!(matches!(tail.answer(), Answer::Found(_)));
        }
    }

    // -----------------------------------------------------------------------------------
    // Skill folders (M4-D50).

    #[test]
    fn skill_dirs_follow_appends_newest_first_and_equal_a_rebuild() {
        let f = fixture();
        f.rebuild();
        f.skill("/a/skills/omaddons");
        f.append(&entry(TxKind::Install, RunId::new(), 1));
        f.skill("/b/skills/omaddons");
        f.setting();
        f.skill("/c/skills/omaddons");
        let tail = fresh(&f.paths).expect("kept current by every append");
        let expected = paths_of(&[
            "/c/skills/omaddons",
            "/b/skills/omaddons",
            "/a/skills/omaddons",
        ]);
        assert_eq!(tail.skill_dirs, Some(expected.clone()), "{tail:?}");
        assert_eq!(tail.skill_dirs(), Some(expected.as_slice()));
        assert_eq!(tail, build(&f.paths).unwrap(), "a rebuild agrees");
        assert_eq!(
            found(&tail),
            f.full(),
            "a skill line is no run undo selects"
        );
    }

    #[test]
    fn skill_dirs_keep_at_most_skill_dirs_max_and_move_a_reinstalled_dir_to_the_front() {
        let numbered =
            |from: u32, to: u32| -> Vec<String> { (from..=to).map(|n| format!("d{n}")).collect() };
        let mut nine_then_first = numbered(1, 9);
        nine_then_first.push("d1".into());
        let words =
            |text: &str| -> Vec<String> { text.split_whitespace().map(str::to_owned).collect() };
        let cases: Vec<(&str, Vec<String>, Vec<String>)> = vec![
            ("three", words("a b c"), words("c b a")),
            ("a_reinstall", words("a b a"), words("a b")),
            ("a_middle_reinstall", words("a b c b"), words("b c a")),
            (
                "ten",
                numbered(1, 10),
                numbered(3, 10).into_iter().rev().collect(),
            ),
            (
                "nine_then_the_first",
                nine_then_first,
                words("d1 d9 d8 d7 d6 d5 d4 d3"),
            ),
            ("none", Vec::new(), Vec::new()),
        ];
        assert_eq!(SKILL_DIRS_MAX, 8, "the cases are written for 8");
        for (case, installs, expected) in cases {
            let expected: Vec<PathBuf> = expected.iter().map(PathBuf::from).collect();
            let mut followed = HistoryTail {
                skill_dirs: Some(Vec::new()),
                ..HistoryTail::default()
            };
            let mut text = String::new();
            for dir in &installs {
                // A transaction between installs, so the run logic has something to do.
                let install = line_at(TxKind::Install, RunId::new(), 1_790_000_000_000);
                for line in [install, serde_json::to_string(&skill_entry(dir)).unwrap()] {
                    follow(&mut followed, &line);
                    text.push_str(&line);
                    text.push('\n');
                }
            }
            let rebuilt = HistoryTail::from_text(&text).skill_dirs;
            assert_eq!(
                followed.skill_dirs.as_ref(),
                Some(&expected),
                "{case}: installs {installs:?}, followed {:?}, rebuilt {rebuilt:?}",
                followed.skill_dirs
            );
            assert_eq!(
                rebuilt.as_ref(),
                Some(&expected),
                "{case}: installs {installs:?}, followed {:?}, rebuilt {rebuilt:?}",
                followed.skill_dirs
            );
        }
    }

    #[test]
    fn skill_dirs_survive_their_lines_being_trimmed() {
        let f = fixture();
        f.rebuild();
        let a = "/a/skills/omaddons";
        f.skill(a);
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(2));
            f.append(&entry(TxKind::Install, RunId::new(), 1));
        }
        let tail = fresh(&f.paths).unwrap();
        assert!(tail.covers.from > 0, "the skill line was trimmed");
        assert!(
            tail.lines.iter().all(|line| !line.contains(a)),
            "no held line names {a}"
        );
        assert_eq!(
            tail.skill_dirs,
            Some(paths_of(&[a])),
            "{:?}",
            tail.skill_dirs
        );
        assert_eq!(tail, build(&f.paths).unwrap(), "a rebuild agrees");
    }

    /// An older build rewrites the projection without the key it does not know: it reads
    /// as untracked (`None`), stays so through appends, and the next rebuild restores it.
    #[test]
    fn a_projection_without_skill_dirs_is_rebuilt() {
        let f = fixture();
        f.rebuild();
        f.skill("/a/skills/omaddons");
        let file = f.paths.history_tail();
        let mut json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert!(json.as_object_mut().unwrap().remove("skill_dirs").is_some());
        std::fs::write(&file, serde_json::to_string_pretty(&json).unwrap()).unwrap();
        let loaded = fresh(&f.paths).expect("still matches the history");
        assert_eq!(loaded.skill_dirs, None);
        assert_eq!(loaded.skill_dirs(), None);

        f.skill("/b/skills/omaddons");
        let followed = fresh(&f.paths).expect("followed the append");
        assert_eq!(followed.skill_dirs, None, "an append never starts tracking");

        let bell = f.paths.doorbell_file();
        let _ = std::fs::remove_file(&bell);
        f.rebuild();
        let rebuilt = fresh(&f.paths).unwrap();
        assert_eq!(
            rebuilt.skill_dirs,
            Some(paths_of(&["/b/skills/omaddons", "/a/skills/omaddons"]))
        );
        assert!(bell.exists(), "the rewrite rang the doorbell");
        std::fs::remove_file(&bell).unwrap();
        f.rebuild();
        assert!(!bell.exists(), "a tracking projection is fresh");
    }

    #[test]
    fn only_skill_lines_name_skill_dirs() {
        let run = RunId::new();
        let at = 1_790_000_000_000;
        let config_with_dir = {
            let mut config: serde_json::Value =
                serde_json::from_str(&line_at(TxKind::Config, run, at)).unwrap();
            config["argv"] = serde_json::json!(["omaddons", "config", "--dir", "/x"]);
            config.to_string()
        };
        let skill_without_dir = {
            let mut skill: serde_json::Value =
                serde_json::to_value(skill_entry("/x/skills/omaddons")).unwrap();
            skill.as_object_mut().unwrap().remove("dir");
            skill.to_string()
        };
        let reason_naming_the_kind = {
            let mut config: serde_json::Value =
                serde_json::from_str(&line_at(TxKind::Config, run, at)).unwrap();
            config["reason"] = serde_json::json!("\"kind\":\"skill\",\"dir\":\"/x\"");
            config["dir"] = serde_json::json!("/x");
            config.to_string()
        };
        let unknown_kind = serde_json::to_string(&skill_entry("/x/skills/omaddons"))
            .unwrap()
            .replace("\"kind\":\"skill\"", "\"kind\":\"skillz\"");
        let unreadable = "not json \"kind\":\"skill\",\"dir\":\"/x\"".to_owned();
        let skill = serde_json::to_string(&skill_entry("/x/skills/omaddons")).unwrap();
        let cases: Vec<(&str, String)> = vec![
            (
                "a_config_line_with_a_dir_argument",
                format!("{config_with_dir}\n"),
            ),
            ("a_skill_line_without_dir", format!("{skill_without_dir}\n")),
            (
                "a_reason_naming_the_kind",
                format!("{reason_naming_the_kind}\n"),
            ),
            ("an_unknown_kind", format!("{unknown_kind}\n")),
            ("an_unreadable_line", format!("{unreadable}\n")),
            ("a_torn_last_line", skill),
        ];
        for (case, text) in cases {
            let mut followed = HistoryTail {
                skill_dirs: Some(Vec::new()),
                ..HistoryTail::default()
            };
            // Only complete lines are ever followed.
            for line in text.split_inclusive('\n').filter(|l| l.ends_with('\n')) {
                follow(&mut followed, line.trim_end_matches('\n'));
            }
            assert_eq!(followed.skill_dirs, Some(Vec::new()), "{case}: {text}");
            assert_eq!(
                HistoryTail::from_text(&text).skill_dirs,
                Some(Vec::new()),
                "{case}: {text}"
            );
        }
    }

    #[test]
    fn a_merged_skill_line_is_salvaged() {
        let skill = serde_json::to_string(&skill_entry("/x/skills/omaddons")).unwrap();
        let fragment = &line_at(TxKind::Install, RunId::new(), 1_790_000_000_000)[..40];
        let merged = format!("{fragment}{skill}");
        assert_eq!(
            skill_dir_of(&merged),
            Some(PathBuf::from("/x/skills/omaddons")),
            "{merged}"
        );
        let mut followed = HistoryTail {
            skill_dirs: Some(Vec::new()),
            ..HistoryTail::default()
        };
        follow(&mut followed, &merged);
        let expected = Some(paths_of(&["/x/skills/omaddons"]));
        assert_eq!(followed.skill_dirs, expected);
        assert_eq!(
            HistoryTail::from_text(&format!("{merged}\n")).skill_dirs,
            expected
        );
        // A cut skill line with another kind's line after it names nothing.
        let other = line_at(TxKind::Config, RunId::new(), 1_790_000_000_000);
        let merged = format!("{}{other}", &skill[..skill.len() - 10]);
        assert_eq!(skill_dir_of(&merged), None, "{merged}");
    }
}
