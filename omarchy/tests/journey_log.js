// The journey log's demultiplexer (omad-8c50i.68): qmltestrunner's `-o -,txt` output on
// standard input, each test's journey records (the QDEBUG lines JourneyLog.js prints,
// `JOURNEY_LOG {json}`) written to that test's log, every other line passed through.
//
//   qmltestrunner … -o -,txt | bun omarchy/tests/journey_log.js --root <dir> \
//     --plugin <dir> --out <dir> --repo <dir>
//
// For each test that logs (`<TestCase>.<function>[.<tag>]`, made safe as one path
// component as tests/common/tlog.rs's sanitize_component does), it writes
// `<root>/<test>/steps.jsonl` (one record per line, `kind` first and `seq` second, a
// `header` first and an `end` last, `format: 1`) and `<root>/<test>/transcript.md`, the
// same records readable, replacing an earlier run's directory. A test that never logs
// gets no directory. qmltestrunner's other lines of a test that logs are its `qt`
// records, and its FAIL!, XPASS, SKIP and XFAIL lines (with their Actual, Expected and
// Loc lines) its `result` records. A test's log ends when a line of another test
// arrives, or the input ends: its `end` record's outcome is `passed`, `failed`,
// `skipped`, or `incomplete` when no result line came (a crash or a kill).
//
// When a test that logs fails or is incomplete, standard error gets tlog's guard:
// `journey log: <transcript, relative to the working directory>`, then the last 20
// records' one-line summaries. Nothing is printed for a passing test.
//
// Modes, as tlog's OMADDONS_TEST_LOG: unset or empty writes the files only; `verbose`
// also prints every record's summary on standard error as it arrives; anything else
// prints one line naming the values, passes every line through, writes nothing and
// exits 2 once the input ends.
//
// It never stops reading: a writer that exits early would kill qmltestrunner with
// SIGPIPE. A file it cannot write prints one line and turns that log's writes off, as
// tlog does; the log is a diagnostic and never fails a test itself. The exit status is
// 0 (2 for a bad mode or bad arguments), so the pipeline's is qmltestrunner's.
//
// Privacy: GitHub token shapes become `<redacted>` in records, in passed-through lines
// and in tails, and --plugin, --out and --repo become `<plugin>`, `<out>` and `<repo>`
// (longest first, at path-component boundaries) in records and tails; passed-through
// lines keep their paths. Each test writes at most 16 MiB to both files together: past
// it come one `capped` record, then only `end`.
//
// The pure parts are exported for omarchy/tests/journey_log.test.js.

const fs = require("fs")
const path = require("path")

const FORMAT = 1
const SUITE = "widget"
const PREFIX = "JOURNEY_LOG "
const MODE_VAR = "OMADDONS_TEST_LOG"
// The records a failed test's tail shows (tlog's LAST_STEPS_SHOWN).
const LAST_SHOWN = 20
// The most bytes one test writes to both files together.
const TEST_CAP_BYTES = 16 << 20
// Room kept for the one `capped` record.
const CAPPED_RESERVE_BYTES = 256
// The longest one-line summary of a text, and of an argv.
const SUMMARY_CHARS = 120
const SUMMARY_ARGV_CHARS = 60
// The longest value an assert's bullet shows inline.
const INLINE_VALUE_CHARS = 80
const REDACTED = "<redacted>"
// GitHub's token shapes: the backstop for a token no journey registered.
const TOKEN_SHAPES = [/gh[pousr]_[A-Za-z0-9]{20,}/g, /github_pat_[A-Za-z0-9_]{20,}/g]
// qmltestrunner's line: `<TYPE> : [<prefix>::]<Case>::<function>(<tag>)[ <text>]`.
const LINE = /^(\S+)\s*: (?:[^:\s]+::)?([^:\s]+)::([^(\s]+)\((.*?)\)(?: (.*))?$/
// The result lines that become `result` records, and what each makes of the test.
const RESULTS = { "FAIL!": "failed", "XPASS": "failed", "SKIP": "skipped", "XFAIL": null }
const MESSAGES = ["QDEBUG", "QWARN", "QINFO", "QCRITICAL", "QFATAL", "QSYSTEM"]
const USAGE = "usage: bun omarchy/tests/journey_log.js --root <dir> [--plugin <dir>] [--out <dir>] [--repo <dir>]"
// How scripts/widget-test.sh's qml_run runs qmltestrunner: the environment and the
// flags after its imports. The self-test runs its subject the same way, and
// journey_log.test.js holds the script to these.
const QML_RUN = {
  "env": { "TZ": "UTC", "QT_QPA_PLATFORM": "offscreen", "QT_QUICK_BACKEND": "software", "QML_XHR_ALLOW_FILE_READ": "1" },
  "args": ["-maxwarnings", "0", "-o", "-,txt"],
}

// ---- pure parts

// The mode an OMADDONS_TEST_LOG value asks for: `{mode}` or `{error}`.
function parseMode(value) {
  if (value === undefined || value === null || value === "") return { "mode": "files" }
  if (value === "verbose") return { "mode": "verbose" }
  return { "error": MODE_VAR + "=" + value + " is not a log mode: use `verbose`, or leave it unset" }
}

// tlog's sanitize_component: every character outside [A-Za-z0-9_.-] becomes `_`, and a
// name of dots only (or none) is `_`.
function sanitize(name) {
  const out = String(name).replace(/[^A-Za-z0-9_.-]/g, "_")
  return /^\.*$/.test(out) ? "_" : out
}

// One line of qmltestrunner's output:
//   {type: "test", level, test, testCase, fn, tag, text, record?, malformed?}
//   {type: "continuation", text}   an indented line under a result (Actual, Loc: …)
//   {type: "other", text}          Config:, Totals:, the banners, anything else
function parseLine(line) {
  const text = String(line)
  const match = LINE.exec(text)
  if (match) {
    const [, level, testCase, fn, tag, rest] = match
    const parsed = { "type": "test", "level": level, "test": sanitize(testCase + "." + fn + (tag ? "." + tag : "")),
      "testCase": testCase, "fn": fn, "tag": tag, "text": rest === undefined ? "" : rest }
    const at = parsed.text.indexOf(PREFIX)
    if (level === "QDEBUG" && at !== -1) {
      let record = null
      try {
        record = JSON.parse(parsed.text.slice(at + PREFIX.length))
      } catch (e) {
        record = null
      }
      if (record && typeof record === "object" && !Array.isArray(record) && typeof record.kind === "string") parsed.record = record
      else parsed.malformed = true
    }
    return parsed
  }
  if (/^\s+\S/.test(text)) return { "type": "continuation", "text": text }
  return { "type": "other", "text": text }
}

// `text` with every GitHub token shape redacted.
function redactTokens(text) {
  let out = String(text)
  for (const shape of TOKEN_SHAPES) out = out.replace(shape, REDACTED)
  return out
}

// tlog's replace_at_boundary: each `prefix` not followed by a character that continues
// a file name.
function replaceAtBoundary(text, prefix, placeholder) {
  let out = ""
  let rest = String(text)
  for (;;) {
    const at = rest.indexOf(prefix)
    if (at === -1) break
    const next = rest.charAt(at + prefix.length)
    out += rest.slice(0, at) + (next !== "" && /[A-Za-z0-9_-]/.test(next) ? prefix : placeholder)
    rest = rest.slice(at + prefix.length)
  }
  return out + rest
}

// The rewrite of records and tails: token shapes redacted, then each of `dirs`
// ({plugin, out, repo}) and its canonical form replaced by its placeholder, longest
// first.
function rewriter(dirs) {
  const prefixes = []
  for (const name of ["plugin", "out", "repo"]) {
    const dir = dirs && dirs[name]
    if (!dir) continue
    const forms = [dir]
    try {
      const real = fs.realpathSync(dir)
      if (real !== dir) forms.push(real)
    } catch (e) {
      // A directory that is not there is rewritten as given.
    }
    for (const form of forms) {
      const prefix = String(form).replace(/\/+$/, "")
      if (prefix.length >= 2 && !prefixes.some(([known]) => known === prefix)) prefixes.push([prefix, "<" + name + ">"])
    }
  }
  prefixes.sort((a, b) => b[0].length - a[0].length || (a[0] < b[0] ? -1 : 1))
  return function rewrite(text) {
    let out = redactTokens(text)
    for (const [prefix, placeholder] of prefixes) if (out.includes(prefix)) out = replaceAtBoundary(out, prefix, placeholder)
    return out
  }
}

function cleanValue(value, rewrite) {
  if (typeof value === "string") return rewrite(value)
  if (Array.isArray(value)) return value.map((item) => cleanValue(item, rewrite))
  if (value && typeof value === "object") {
    const out = {}
    for (const key of Object.keys(value)) out[rewrite(key)] = cleanValue(value[key], rewrite)
    return out
  }
  return value
}

// `record` with `kind` first and `seq` second.
function numbered(record, seq) {
  const out = { "kind": record.kind, "seq": seq }
  for (const key of Object.keys(record)) if (key !== "kind" && key !== "seq") out[key] = record[key]
  return out
}

function thousands(n) {
  return String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ",")
}

// The first line of `text`, at most SUMMARY_CHARS characters, with `…` when more was cut.
function oneLine(text) {
  const lines = String(text).split("\n")
  const first = lines[0]
  const chars = Array.from(first)
  let line = chars.slice(0, SUMMARY_CHARS).join("")
  if (chars.length > SUMMARY_CHARS || lines.length > 1) line += "…"
  return line
}

function longestBacktickRun(text) {
  let longest = 0
  let run = 0
  for (const c of String(text)) {
    run = c === "`" ? run + 1 : 0
    longest = Math.max(longest, run)
  }
  return longest
}

// `body` in a fenced block no backtick run inside it can close (tlog's `fenced`).
function fenced(body, lang) {
  const fence = "`".repeat(Math.max(longestBacktickRun(body), 2) + 1)
  return fence + lang + "\n" + body + (String(body).endsWith("\n") ? "" : "\n") + fence + "\n"
}

// `text` as inline code (tlog's `inline_code`).
function code(text) {
  const value = String(text)
  const longest = longestBacktickRun(value)
  if (longest === 0) return "`" + value + "`"
  const ticks = "`".repeat(longest + 1)
  return ticks + " " + value + " " + ticks
}

function pretty(value) {
  return JSON.stringify(value === undefined ? null : value, null, 2)
}

function inStep(step) {
  return step ? "in step \"" + step + "\"" : "before any step"
}

function zoomOf(record) {
  return typeof record.zoom === "number" ? record.zoom : 1
}

function keysOrMouse(record) {
  return record.mouse ? "by mouse" : "by keys"
}

// The one line the tail and the verbose echo show.
function summary(record) {
  switch (record.kind) {
    case "header":
      return "header " + SUITE + "::" + record.test + " (mode " + record.mode + ")"
    case "journey":
      return "journey " + record.journey + " · " + (record.width === null ? "?" : record.width) + " px · " + keysOrMouse(record) +
        " · text zoom " + zoomOf(record)
    case "step":
      return "step " + record.index + ": " + oneLine(record.label)
    case "input": {
      const shown = record.text !== undefined ? " " + JSON.stringify(record.text) : record.length !== undefined ? " (" + record.length + " chars)" : ""
      return oneLine("input " + record.how + " " + record.target + shown)
    }
    case "ran": {
      const argv = (record.argv || []).join(" ")
      const chars = Array.from(argv)
      const shown = chars.slice(0, SUMMARY_ARGV_CHARS).join("") + (chars.length > SUMMARY_ARGV_CHARS ? "…" : "")
      return "ran " + shown + (record.detached ? " (detached)" : "")
    }
    case "stdin":
      return "stdin " + record.argv0 + ": " + thousands(record.bytes) + " bytes" + (record.closed ? ", closed" : "")
    case "answered":
      return oneLine("answered " + (record.words || []).join(" ") + " with " + record.fixture + " (exit " + record.exit + ")")
    case "note":
      return "note: " + oneLine(record.text)
    case "assert":
      return oneLine("assert " + record.label + ": " + (record.equal ? "equal" : "differs"))
    case "failure":
      return "failure: " + oneLine(record.message)
    case "waited":
      return oneLine("waited " + record.label + ": " + record.ms + " ms")
    case "sees": {
      if (record.frame === "none") return oneLine("sees " + record.label + ": no frame")
      const parts = [record.view]
      if (record.page !== undefined) parts.push("page " + JSON.stringify(record.page))
      if (record.sheet) parts.push("sheet " + JSON.stringify(record.sheet.title || record.sheet.chooser || record.sheet.settings || ""))
      if (record.rows) parts.push(record.rows.count + " rows")
      if (record.failure) parts.push("failure " + record.failure.code)
      return oneLine("sees " + record.label + ": " + parts.join(" · "))
    }
    case "close":
      return "close"
    case "qt":
      return "qt " + record.level + ": " + oneLine(record.text)
    case "result":
      return "result " + record.result + ": " + oneLine(record.message)
    case "capped":
      return "capped: the log reached " + thousands(record.test_bytes) + " bytes; later records are not written"
    case "end":
      return "end: " + record.outcome
    default:
      return oneLine(record.kind + (record.truncated ? " (truncated)" : ""))
  }
}

function seesBlock(record) {
  if (record.frame === "none") return "\n**sees** " + record.label + ": no frame\n"
  const head = ["view " + code(record.view), "phase " + code(record.phase)]
  if (record.focus) {
    let focus = "focus " + code(record.focus.object)
    if (record.focus.field !== undefined) focus += " " + record.focus.field
    else if (record.focus.length !== undefined) focus += " (" + record.focus.length + " chars)"
    else if (record.focus.text !== undefined) focus += " holding " + code(record.focus.text)
    head.push(focus)
  }
  const lines = []
  if (record.page !== undefined) lines.push("- page: " + (record.page === "" ? "(no title)" : record.page))
  const sheet = record.sheet
  if (sheet && sheet.title !== undefined) {
    lines.push("- plan sheet: " + sheet.title + " · confirm " + code(sheet.confirm) + (sheet.stale ? " · stale: " + sheet.stale : ""))
    for (const item of sheet.items || []) lines.push("  - item: " + [item.header, item.text].filter((part) => !!part).join(" — "))
    if (sheet.items_total) lines.push("  - … " + (sheet.items_total - (sheet.items || []).length) + " more items")
    for (const effect of sheet.effects || []) lines.push("  - effect: " + effect)
  } else if (sheet) {
    lines.push("- " + (sheet.chooser !== undefined ? "chooser: " + sheet.chooser : "settings: " + sheet.settings))
    for (const line of sheet.lines || []) lines.push("  - " + line)
  }
  if (record.rows) {
    const cursor = record.cursor && record.cursor.active ? record.cursor.index : -1
    lines.push("- rows (" + record.rows.count + (record.rows.shown && record.rows.shown.length < record.rows.count
      ? ", " + record.rows.shown.length + " built" : "") + ")" + (record.rows.shown && record.rows.shown.length ? ":" : ""))
    for (const row of record.rows.shown || []) {
      lines.push("  - " + (row.index === cursor ? "▸ " : "") + row.index + ": " + (row.texts || []).join(" · "))
    }
  }
  if (record.cursor && !record.rows) lines.push("- cursor: " + record.cursor.index + (record.cursor.active ? "" : " (inactive)"))
  if (record.toast) lines.push("- toast (" + record.toast.type + "): " + record.toast.line + (record.toast.undo ? " · Undo" : ""))
  if (record.activity !== undefined) lines.push("- activity: " + record.activity)
  if (record.failure) {
    lines.push("- failure card: " + [code(record.failure.code), record.failure.title, record.failure.sentence, record.failure.message]
      .filter((part) => part !== undefined && part !== "").join(" · "))
  }
  if (record.card !== undefined) lines.push("- card: " + record.card)
  for (const key of Object.keys(record)) {
    const known = ["kind", "seq", "step", "label", "view", "phase", "focus", "page", "sheet", "rows", "cursor", "toast", "activity",
      "failure", "card", "frame"]
    if (known.indexOf(key) === -1) lines.push("- " + key + ": " + code(JSON.stringify(record[key])))
  }
  return "\n**sees** " + record.label + ": " + head.join(" · ") + "\n\n" + lines.map((line) => line + "\n").join("")
}

// The record's part of transcript.md.
function render(record) {
  switch (record.kind) {
    case "header":
      return "# " + SUITE + " :: " + record.test + "\n\n- started " + record.started_at + " · mode " + record.mode +
        " · steps.jsonl beside this file\n"
    case "journey":
      return "\n## " + record.journey + " · " + (record.width === null ? "?" : record.width) + " px · " + keysOrMouse(record) +
        " · text zoom " + zoomOf(record) + "\n"
    case "step":
      return "\n### " + record.index + ". " + record.label + "  (" + record.at + ")\n\n"
    case "input": {
      let tail = ""
      if (record.how === "type" && record.length !== undefined) tail = ": " + record.length + " chars, not shown"
      else if (record.text !== undefined) tail = (record.how === "type" ? ": " : " ") + code(record.text)
      return "- input " + record.how + " " + code(record.target) + tail + "\n"
    }
    case "ran": {
      const env = record.environment && Object.keys(record.environment).length > 0
        ? " · env " + code(Object.keys(record.environment).map((k) => k + "=" + record.environment[k]).join(" ")) : ""
      return "- ran " + code((record.argv || []).join(" ")) + (record.detached ? " (detached)" : "") +
        (record.stdin ? " · stdin open" : "") + env + "\n"
    }
    case "stdin":
      return "- stdin to " + code(record.argv0) + ": " + thousands(record.bytes) + " bytes" + (record.closed ? ", closed" : "") + "\n"
    case "answered":
      return "- answered " + code((record.words || []).join(" ")) + " with " + code(record.fixture) + " (exit " + record.exit + ")\n"
    case "note":
      return String(record.text).includes("\n") ? "\nnote:\n\n" + fenced(record.text, "text") : "- note: " + record.text + "\n"
    case "assert": {
      const compact = JSON.stringify(record.actual === undefined ? null : record.actual)
      if (record.equal) {
        return "- assert " + code(record.label) + ": equal" + (Array.from(compact).length <= INLINE_VALUE_CHARS ? " (" + code(compact) + ")" : "") + "\n"
      }
      return "\n**assert " + code(record.label) + ": differs** (" + record.at + ")\n\nexpected:\n\n" + fenced(pretty(record.expected), "json") +
        "\nactual:\n\n" + fenced(pretty(record.actual), "json")
    }
    case "failure": {
      const waited = record.waited_ms !== undefined ? " after waiting " + thousands(record.waited_ms) + " ms" : ""
      const body = record.message + (record.error ? "\n" + record.error : "")
      return "\n**failure** " + inStep(record.step) + " (" + record.at + ")" + waited + ":\n\n" + fenced(body, "text")
    }
    case "waited":
      return "- waited for " + code(record.label) + ": " + thousands(record.ms) + " ms\n"
    case "sees":
      return seesBlock(record)
    case "close":
      return "- close after " + record.steps + " steps\n"
    case "qt":
      return "- qt " + record.level + (record.malformed ? " (a malformed record)" : "") + ": " + code(record.text) + "\n"
    case "result":
      return "\n**qmltestrunner " + record.result + "** " + inStep(record.step) + ":\n\n" + fenced([record.line].concat(record.lines || []).join("\n"), "text")
    case "capped":
      return "\nlog capped at " + thousands(record.test_bytes) + " bytes: the records after this one are not written\n"
    case "end": {
      const dropped = record.dropped > 0 ? " · " + thousands(record.dropped) + " records dropped by the cap" : ""
      return "\n---\n\nend: " + record.outcome + " · " + thousands(record.records) + " records · " + thousands(record.bytes) +
        " bytes · " + (record.elapsed_ms / 1000).toFixed(1) + " s" + dropped + "\n"
    }
    default:
      if (record.truncated) {
        return "- " + record.kind + " (truncated: kept " + thousands(record.truncated.kept) + " of " + thousands(record.truncated.total) + " bytes)\n"
      }
      return "- " + record.kind + ": " + code(JSON.stringify(record)) + "\n"
  }
}

// ---- the demultiplexer

// Writes `text` whole to file descriptor `fd`, waiting out a full non-blocking pipe.
function writeAll(fd, text) {
  const buffer = Buffer.from(String(text), "utf8")
  let offset = 0
  while (offset < buffer.length) {
    try {
      offset += fs.writeSync(fd, buffer, offset, buffer.length - offset)
    } catch (e) {
      if (e.code !== "EAGAIN") throw e
      sleep(2)
    }
  }
}

function sleep(ms) {
  if (typeof Bun !== "undefined" && typeof Bun.sleepSync === "function") Bun.sleepSync(ms)
  else Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms)
}

class Demux {
  // `opts`: root, plugin, out, repo, mode (OMADDONS_TEST_LOG's value), capBytes, cwd,
  // now (ms), stdout and stderr (functions of a text; standard output and error by
  // default).
  constructor(opts) {
    const o = opts || {}
    this.root = o.root ? path.resolve(o.root) : ""
    this.cwd = o.cwd || process.cwd()
    this.capBytes = o.capBytes || TEST_CAP_BYTES
    this.now = o.now || (() => Date.now())
    this.rewrite = rewriter({ "plugin": o.plugin, "out": o.out, "repo": o.repo })
    this.stdoutOpen = true
    this.stderrOpen = true
    this.writeOut = o.stdout || ((text) => this.toFd(1, text))
    this.writeErr = o.stderr || ((text) => this.toFd(2, text))
    this.rootReady = false
    this.rootBroken = false
    this.current = null
    this.pendingResult = null
    // Whether the line being handled has been passed through yet.
    this.passed = false
    this.code = 0
    this.problems = []
    // Refused (mode null): nothing is written, every line passes through.
    const mode = parseMode(o.mode)
    this.mode = mode.mode || null
    if (mode.error) this.refuse(mode.error)
    else if (o.usage) this.refuse(o.usage)
    else if (this.root === "") this.refuse("journey log: no --root (" + USAGE + ")")
  }

  toFd(fd, text) {
    if ((fd === 1 && !this.stdoutOpen) || (fd === 2 && !this.stderrOpen)) return
    try {
      writeAll(fd, text)
    } catch (e) {
      // A reader that went away (EPIPE) gets nothing more; reading goes on.
      if (fd === 1) this.stdoutOpen = false
      else this.stderrOpen = false
    }
  }

  refuse(message) {
    this.writeErr(message + "\n")
    this.mode = null
    this.code = 2
  }

  // One line of qmltestrunner's output, without its newline.
  line(text) {
    this.passed = false
    try {
      this.handle(String(text))
    } catch (e) {
      // A bug here must never stop the pipeline: the line passes through as it came,
      // unless it already has.
      if (!this.passed) this.pass(String(text))
      if (this.problems.length === 0) this.writeErr("journey log: " + (e && e.stack ? e.stack.split("\n")[0] : e) + "\n")
      this.problems.push(e)
    }
  }

  // `text` to standard output, its token shapes redacted.
  pass(text) {
    this.passed = true
    this.writeOut(redactTokens(text) + "\n")
  }

  handle(text) {
    if (!this.mode) {
      this.pass(text)
      return
    }
    const parsed = parseLine(text)
    if (parsed.type === "continuation") {
      if (this.pendingResult) this.pendingResult.record.lines.push(text)
      this.pass(text)
      return
    }
    this.flushResult()
    if (parsed.type === "other") {
      this.pass(text)
      return
    }
    if (!this.current || this.current.test !== parsed.test) {
      this.finish()
      this.current = { "test": parsed.test, "log": null, "early": [] }
    }
    const current = this.current
    if (parsed.record) {
      if (!current.log) this.open(current)
      this.emit(current.log, parsed.record)
      return
    }
    this.pass(text)
    if (MESSAGES.indexOf(parsed.level) !== -1) {
      const qt = { "kind": "qt", "step": null, "level": parsed.level, "text": parsed.text }
      if (parsed.malformed) qt.malformed = true
      if (current.log) {
        qt.step = current.log.step
        this.emit(current.log, qt)
      } else current.early.push(qt)
      return
    }
    if (!current.log) return
    if (parsed.level === "PASS") current.log.passed = true
    if (RESULTS.hasOwnProperty(parsed.level)) {
      const made = RESULTS[parsed.level]
      if (made === "failed") current.log.failed = true
      if (made === "skipped") current.log.skipped = true
      this.pendingResult = { "log": current.log, "record": { "kind": "result", "step": current.log.step,
        "result": parsed.level, "message": parsed.text, "line": text, "lines": [] } }
    }
  }

  flushResult() {
    if (!this.pendingResult) return
    const { log, record } = this.pendingResult
    this.pendingResult = null
    this.emit(log, record)
  }

  // The input ended: every log finished. Returns the exit status.
  end() {
    try {
      this.flushResult()
      this.finish()
    } catch (e) {
      this.writeErr("journey log: " + (e && e.message ? e.message : e) + "\n")
    }
    return this.code
  }

  // A test's log, opened at its first record: a fresh directory, the header, then the
  // test's earlier lines.
  open(current) {
    const dir = path.join(this.root, current.test)
    const log = { "test": current.test, "dir": dir, "steps": path.join(dir, "steps.jsonl"),
      "transcript": path.join(dir, "transcript.md"), "files": null, "seq": 0, "written": 0, "bytes": 0, "budget": 0,
      "dropped": 0, "capped": false, "step": null, "ring": [], "started": this.now(), "passed": false, "failed": false,
      "skipped": false }
    current.log = log
    log.files = this.prepare(log)
    this.emit(log, { "kind": "header", "format": FORMAT, "suite": SUITE, "test": current.test,
      "started_at": new Date(log.started).toISOString(), "mode": this.mode })
    for (const qt of current.early) this.emit(log, qt)
    current.early = []
  }

  prepare(log) {
    if (this.rootBroken) return null
    if (!this.rootReady) {
      try {
        fs.mkdirSync(this.root, { "recursive": true })
        this.rootReady = true
      } catch (e) {
        this.rootBroken = true
        this.writeErr("journey log: cannot write " + this.root + ": " + e.message + "\n")
        return null
      }
    }
    let at = log.dir
    try {
      fs.rmSync(log.dir, { "recursive": true, "force": true })
      fs.mkdirSync(log.dir, { "recursive": true })
      at = log.steps
      const steps = fs.openSync(log.steps, "wx")
      at = log.transcript
      const transcript = fs.openSync(log.transcript, "wx")
      return { "steps": steps, "transcript": transcript }
    } catch (e) {
      this.writeErr("journey log: cannot write " + at + ": " + e.message + "\n")
      return null
    }
  }

  // Records `record` in `log`: numbered, rewritten, its summary in the ring (and on
  // standard error when verbose), and both files while the cap admits it.
  emit(log, raw) {
    const record = numbered(cleanValue(raw, this.rewrite), ++log.seq)
    if (record.kind === "step") log.step = record.label
    this.show(log, record)
    if (!log.files) return
    if (log.capped && record.kind !== "end") {
      log.dropped += 1
      return
    }
    const line = JSON.stringify(record) + "\n"
    const text = render(record)
    const bytes = Buffer.byteLength(line) + Buffer.byteLength(text)
    if (record.kind === "end" || log.budget + bytes + CAPPED_RESERVE_BYTES <= this.capBytes) {
      log.budget += bytes
      this.write(log, line, text)
      return
    }
    log.dropped += 1
    log.capped = true
    const capped = numbered({ "kind": "capped", "test_bytes": this.capBytes }, record.seq)
    this.show(log, capped)
    const cappedLine = JSON.stringify(capped) + "\n"
    const cappedText = render(capped)
    log.budget += Buffer.byteLength(cappedLine) + Buffer.byteLength(cappedText)
    this.write(log, cappedLine, cappedText)
  }

  show(log, record) {
    const line = summary(record)
    if (this.mode === "verbose") this.writeErr("[journey " + SUITE + "::" + log.test + " #" + record.seq + "] " + line + "\n")
    if (log.ring.length === LAST_SHOWN) log.ring.shift()
    log.ring.push("#" + record.seq + " " + line)
  }

  write(log, line, text) {
    if (!log.files) return
    let at = log.steps
    try {
      fs.writeSync(log.files.steps, line)
      at = log.transcript
      fs.writeSync(log.files.transcript, text)
      log.written += 1
      log.bytes += Buffer.byteLength(line) + Buffer.byteLength(text)
    } catch (e) {
      this.writeErr("journey log: cannot write " + at + ": " + e.message + "\n")
      this.close(log)
    }
  }

  close(log) {
    if (!log.files) return
    for (const fd of [log.files.steps, log.files.transcript]) {
      try {
        fs.closeSync(fd)
      } catch (e) {
        // Already gone: nothing more is written either way.
      }
    }
    log.files = null
  }

  // The current test's log, ended: `end`, then the tail when it failed.
  finish() {
    const current = this.current
    this.current = null
    if (!current || !current.log) return
    const log = current.log
    const outcome = log.failed ? "failed" : log.skipped ? "skipped" : log.passed ? "passed" : "incomplete"
    this.emit(log, { "kind": "end", "outcome": outcome, "records": log.written + 1, "bytes": log.bytes, "dropped": log.dropped,
      "elapsed_ms": Math.max(0, this.now() - log.started) })
    this.close(log)
    if (outcome === "failed" || outcome === "incomplete") {
      const lines = ["journey log: " + path.relative(this.cwd, log.transcript), "last " + log.ring.length + " of " + log.seq + " records:"]
        .concat(log.ring.map((line) => "  " + line))
      this.writeErr(lines.join("\n") + "\n")
    }
  }
}

// Runs `input` (qmltestrunner's whole output) through a Demux with `opts`, capturing
// both streams: `{code, stdout, stderr}`.
function demux(input, opts) {
  let stdout = ""
  let stderr = ""
  const d = new Demux(Object.assign({}, opts, { "stdout": (text) => { stdout += text }, "stderr": (text) => { stderr += text } }))
  const text = String(input)
  const lines = text.split("\n")
  if (lines.length > 0 && lines[lines.length - 1] === "") lines.pop()
  for (const line of lines) d.line(line)
  const code = d.end()
  return { "code": code, "stdout": stdout, "stderr": stderr }
}

// `--root <dir> --plugin <dir> --out <dir> --repo <dir>`: `{root, plugin, out, repo}`, or
// `{usage}` naming what is wrong.
function parseArgs(argv) {
  const out = {}
  for (let i = 0; i < argv.length; i++) {
    const name = /^--(root|plugin|out|repo)$/.exec(argv[i])
    if (!name || i + 1 >= argv.length || argv[i + 1] === "") return { "usage": "journey log: bad arguments (" + USAGE + ")" }
    out[name[1]] = argv[i + 1]
    i += 1
  }
  return out
}

function main(argv, env) {
  const args = parseArgs(argv)
  const d = new Demux(Object.assign({}, args, { "mode": env[MODE_VAR] }))
  const decoder = new TextDecoder("utf-8")
  const buffer = Buffer.alloc(64 * 1024)
  let pending = ""
  for (;;) {
    let n = 0
    try {
      n = fs.readSync(0, buffer, 0, buffer.length, null)
    } catch (e) {
      if (e.code === "EAGAIN") {
        sleep(5)
        continue
      }
      // Standard input that cannot be read is its end.
      if (e.code !== "EOF") process.stderr.write("journey log: cannot read standard input: " + e.message + "\n")
      break
    }
    if (n === 0) break
    pending += decoder.decode(buffer.subarray(0, n), { "stream": true })
    let at = pending.indexOf("\n")
    while (at !== -1) {
      d.line(pending.slice(0, at))
      pending = pending.slice(at + 1)
      at = pending.indexOf("\n")
    }
  }
  pending += decoder.decode()
  if (pending !== "") d.line(pending)
  return d.end()
}

module.exports = { parseLine, parseMode, sanitize, summary, render, rewriter, redactTokens, replaceAtBoundary, demux, Demux, parseArgs,
  FORMAT, LAST_SHOWN, TEST_CAP_BYTES, PREFIX, QML_RUN }

if (require.main === module) process.exit(main(process.argv.slice(2), process.env))
