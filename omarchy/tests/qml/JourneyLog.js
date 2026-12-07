.pragma library

// The journey step log (omad-8c50i.68): what a player journey in tst_journeys.qml did,
// step by step, so a failing journey can be diagnosed from its log alone. The QML side
// of tests/common/tlog.rs's TestLog.
//
// Each record is one console line, `JOURNEY_LOG {json}`, which qmltestrunner prints as a
// QDEBUG line naming the test it came from; omarchy/tests/journey_log.js (the
// demultiplexer scripts/widget-test.sh pipes qmltestrunner through) numbers the records
// and writes each test's steps.jsonl and transcript.md under
// target/tmp/test-logs/widget/<TestCase>.<function>[.<tag>]/. Nothing here writes a
// file, and nothing needs enabling: QtTest flushes each line, so a runner that crashes
// or is killed has still delivered every record before it.
//
//   var log = JourneyLog.open(testCase, { "journey": "J1 before a raid", "width": 540,
//     "mouse": false, "zoom": 1.0, "registry": ProcessRegistry, "quickshell": Quickshell,
//     "home": Quickshell.env("HOME"), "window": testCase.Window.window,
//     "frame": function() { return testCase.frame } })
//   log.step("Updates")              // later records carry the step
//   log.input("key", "1")            // what the player did
//   log.sees("the Updates view")     // what the player sees, read from the frame
//   log.compare(rows, 3, "three rows")  // an assertion that names its step when it fails
//   log.close()                      // from cleanup(): the frame as the test left it
//
// Every method first records what ran since the last record (`ran`, `stdin`), so
// launches sit where they happened. A failing assertion made through the log writes
// `assert`, `failure` and a `sees` of the frame, then fails through the TestCase with
// `step N "<step>": <label> (<file:line (function)>)`, so qmltestrunner's own FAIL!
// line names the step. Its `Loc:` names this file; the message names the journey's.
//
// Privacy (tlog's rules, plus a field that hides its text): a value given to secret()
// is `<redacted>` in every later record, keys included; text typed into a field whose
// name says token, secret, credential or password is recorded by its length only, as
// is the text of a field whose echoMode hides it (or the kit TextField's
// `password: true`); an environment variable so named is `<redacted>`; standard input
// is its byte count only. The home given is `<home>` and the plugin's root `<plugin>`,
// at path-component boundaries. A failed comparison that holds a secret fails through
// verify(), so qmltestrunner prints no Actual/Expected line with it.
//
// omarchy/tests/qml/README.md documents the records and the conventions.

// A text read from the frame or typed: at most this many characters, then "…".
var TEXT_CAP = 240
// A `sees` record lists at most this many rows, each with at most ROW_TEXTS texts, and
// at most SHEET_LINES lines of an open chooser or settings sheet.
var ROWS_SHOWN = 40
var ROW_TEXTS = 12
var SHEET_LINES = 40
// The most rows a `sees` looks through for built ones.
var ROWS_SCANNED = 2000
// A record's JSON past this many bytes is replaced by its prefix and `truncated`.
var RECORD_CAP_BYTES = 64 * 1024
// The shortest secret scrubbed (tlog's SCRUB_MIN_LEN): a shorter one would destroy
// unrelated text.
var SECRET_MIN_CHARS = 8
// What qmltestrunner's QDEBUG line carries before the record.
var PREFIX = "JOURNEY_LOG "
var REDACTED = "<redacted>"
// A field or variable whose name says it holds a secret (tlog's three words, and
// password).
var SECRET_NAME = /token|secret|credential|password/i
// This file, skipped when finding where an assertion was made.
var SELF = /(^|\/)JourneyLog\.js$/

// A new log for one journey of `testCase` (see the header for `opts`).
function open(testCase, opts) {
  return new Log(testCase, opts || {})
}

function Log(testCase, opts) {
  this.tc = testCase
  this.registry = opts.registry || null
  this.quickshell = opts.quickshell || null
  this.window = opts.window || null
  this.frameOf = typeof opts.frame === "function" ? opts.frame : function() { return null }
  this.secrets = []
  this.paths = []
  this.started = Date.now()
  this.index = 0
  this.label = null
  this.closed = false
  this.launchCursor = { "seen": 0, "last": null }
  this.detachedCursor = { "seen": 0, "last": null }
  this.commandCursor = { "seen": 0, "last": null }
  this.stdinWatch = []
  if (typeof opts.home === "string") this.addPath(opts.home, "<home>")
  var root = pluginRoot()
  if (root !== "") {
    this.addPath(root, "<plugin>")
    if (root.indexOf("file://") === 0) this.addPath(root.slice("file://".length), "<plugin>")
  }
  this.root = root
  // What ran before the journey is not the journey's.
  this.skipTo(this.launchCursor, this.registry ? this.registry.launches : null)
  this.skipTo(this.detachedCursor, this.registry ? this.registry.detached : null)
  this.skipTo(this.commandCursor, this.quickshell ? this.quickshell.detachedCommands : null)
  this.emit("journey", { "journey": String(opts.journey || ""), "width": numberOr(opts.width, null),
    "mouse": opts.mouse === true, "zoom": numberOr(opts.zoom, 1) })
}

// ---- the journey's own records

// A phase of the journey: later records carry its label.
Log.prototype.step = function(label) {
  this.flush()
  this.index += 1
  this.label = String(label)
  this.emit("step", { "index": this.index, "label": this.label, "at_ms": Date.now() - this.started, "at": this.here() })
}

// What the player did: `how` is key, keys, click, type, wheel or signal, and `target`
// a key name or an item's objectName. Typed text is recorded, capped, unless the
// target's name says it holds a secret: then only its length.
Log.prototype.input = function(how, target, text) {
  this.flush()
  var fields = { "how": String(how), "target": String(target === undefined || target === null ? "" : target) }
  if (text !== undefined && text !== null) {
    var value = String(text)
    if (how === "type" && SECRET_NAME.test(fields.target)) fields.length = value.length
    else fields.text = cap(value)
  }
  this.emit("input", fields)
}

// What the player sees, read from the frame: its view and phase, the top page, an open
// sheet, the built rows, the cursor, the focus, the toast, the activity bar, the
// failure card and the phase card. Each part is left out when there is none.
Log.prototype.sees = function(label) {
  this.flush()
  this.emit("sees", this.snapshot(String(label === undefined ? "" : label)))
}

// Which fixture answered which command (the journey's settle() and answerChange()).
Log.prototype.answered = function(words, fixture, exit) {
  this.flush()
  this.emit("answered", { "words": Array.isArray(words) ? words.map(String) : [String(words)], "fixture": String(fixture),
    "exit": numberOr(exit, 0) })
}

Log.prototype.note = function(text) {
  this.flush()
  this.emit("note", { "text": String(text) })
}

// `value`, at least SECRET_MIN_CHARS long, is `<redacted>` in every later record.
Log.prototype.secret = function(value) {
  var text = String(value === undefined || value === null ? "" : value)
  if (text.length < SECRET_MIN_CHARS || this.secrets.indexOf(text) !== -1) return
  this.secrets.push(text)
  this.secrets.sort(function(a, b) { return b.length - a.length || (a < b ? -1 : a > b ? 1 : 0) })
}

// ---- assertions that name their step

Log.prototype.compare = function(actual, expected, label) {
  this.flush()
  var at = this.here()
  var equal = this.equalValues(actual, expected)
  this.emit("assert", { "label": String(label), "actual": jsonable(actual), "expected": jsonable(expected), "equal": equal, "at": at })
  var message = this.message(label, at)
  if (!equal) this.failed(message, at, null)
  if (!equal && (this.holdsSecret(actual) || this.holdsSecret(expected))) this.tc.verify(false, this.scrub(message))
  else this.tc.compare(actual, expected, this.scrub(message))
}

Log.prototype.verify = function(condition, label) {
  this.flush()
  var at = this.here()
  var equal = !!condition
  this.emit("assert", { "label": String(label), "actual": equal, "expected": true, "equal": equal, "at": at })
  var message = this.message(label, at)
  if (!equal) this.failed(message, at, null)
  this.tc.verify(condition, this.scrub(message))
}

// The TestCase's tryVerify, timed: `waited` when it holds, else `failure` (with how long
// it waited) and the frame, then QtTest's failure again.
Log.prototype.tryVerify = function(fn, timeout, label) {
  this.flush()
  var at = this.here()
  var message = this.message(label, at)
  var began = Date.now()
  try {
    this.tc.tryVerify(fn, timeout, this.scrub(message))
  } catch (e) {
    this.flush()
    this.failed(message, at, Date.now() - began, e)
    throw e
  }
  this.flush()
  this.emit("waited", { "label": String(label), "ms": Date.now() - began })
}

Log.prototype.tryCompare = function(obj, prop, value, timeout, label) {
  this.flush()
  var at = this.here()
  var message = this.message(label, at)
  var began = Date.now()
  try {
    this.tc.tryCompare(obj, prop, value, timeout, this.scrub(message))
  } catch (e) {
    this.flush()
    this.failed(message, at, Date.now() - began, e)
    throw e
  }
  this.flush()
  this.emit("waited", { "label": String(label), "ms": Date.now() - began })
}

// From the test's cleanup(), which runs after a failure too: the frame as the test left
// it, then `close`. A closed log records nothing more.
Log.prototype.close = function() {
  if (this.closed) return
  this.flush()
  this.emit("sees", this.snapshot("at the end"))
  this.emit("close", { "steps": this.index })
  this.closed = true
}

// ---- what ran

// A `ran` record for each launch since the last record, each detached start and each
// execDetached; a `stdin` record when a launch's standard input grew or closed.
Log.prototype.ran = function() {
  this.flush()
}

Log.prototype.flush = function() {
  if (this.closed) return
  var registry = this.registry
  var self = this
  if (registry) {
    this.follow(this.launchCursor, registry.launches, function(launch) {
      self.emit("ran", { "argv": argvOf(launch.command), "environment": self.environment(launch.environment),
        "stdin": launch.stdinEnabled === true })
      if (launch.stdinEnabled === true) self.stdinWatch.push({ "launch": launch, "bytes": 0, "closed": false })
    }, function() { self.stdinWatch = [] })
    this.follow(this.detachedCursor, registry.detached, function(start) {
      self.emit("ran", { "argv": argvOf(start.command), "environment": self.environment(start.environment), "stdin": false,
        "detached": true })
    }, null)
  }
  if (this.quickshell) {
    this.follow(this.commandCursor, this.quickshell.detachedCommands, function(command) {
      self.emit("ran", { "argv": argvOf(command), "environment": {}, "stdin": false, "detached": true })
    }, null)
  }
  for (var i = 0; i < this.stdinWatch.length; i++) {
    var watch = this.stdinWatch[i]
    var process = null
    var written = ""
    var closed = false
    try {
      process = watch.launch.process
      written = process ? String(process.written || "") : ""
      closed = !!process && process.stdinClosed === true
    } catch (e) {
      continue
    }
    if (!process) continue
    var bytes = utf8Length(written)
    if (bytes === watch.bytes && closed === watch.closed) continue
    watch.bytes = bytes
    watch.closed = closed
    var argv = argvOf(watch.launch.command)
    this.emit("stdin", { "argv0": argv.length > 0 ? argv[0] : "", "bytes": bytes, "closed": closed })
  }
}

// Calls `each` for every entry of `list` past the cursor. A list that no longer holds
// the entry last seen was reset (ProcessRegistry.reset(), resetDetachedCommands()): the
// cursor starts again from its first entry, and `onReset` runs.
Log.prototype.follow = function(cursor, list, each, onReset) {
  var entries = Array.isArray(list) ? list : []
  if (cursor.seen > 0 && (entries.length < cursor.seen || entries[cursor.seen - 1] !== cursor.last)) {
    cursor.seen = 0
    cursor.last = null
    if (onReset) onReset()
  }
  for (var i = cursor.seen; i < entries.length; i++) each(entries[i])
  cursor.seen = entries.length
  cursor.last = entries.length > 0 ? entries[entries.length - 1] : null
}

Log.prototype.skipTo = function(cursor, list) {
  var entries = Array.isArray(list) ? list : []
  cursor.seen = entries.length
  cursor.last = entries.length > 0 ? entries[entries.length - 1] : null
}

// A launch's environment, each variable whose name says it holds a secret redacted.
Log.prototype.environment = function(environment) {
  var out = {}
  if (!environment || typeof environment !== "object") return out
  var names = Object.keys(environment).sort()
  for (var i = 0; i < names.length; i++) {
    out[names[i]] = SECRET_NAME.test(names[i]) ? REDACTED : String(environment[names[i]])
  }
  return out
}

// ---- what the player sees

Log.prototype.snapshot = function(label) {
  var out = { "label": label }
  var frame = null
  try {
    frame = this.frameOf()
  } catch (e) {
    frame = null
  }
  if (!frame) {
    out.frame = "none"
    return out
  }
  out.view = String(frame.view)
  out.phase = String(frame.phase)
  var parts = ["page", "sheet", "rows", "cursor", "focus", "toast", "activity", "failure", "card"]
  for (var i = 0; i < parts.length; i++) {
    var value
    try {
      value = this["seen_" + parts[i]](frame)
    } catch (e) {
      value = { "unreadable": String(e && e.message ? e.message : e) }
    }
    if (value !== null && value !== undefined) out[parts[i]] = value
  }
  return out
}

Log.prototype.find = function(parent, name) {
  if (!parent) return null
  return this.tc.findChild(parent, name)
}

Log.prototype.seen_page = function(frame) {
  if (!frame.topPage) return null
  var title = this.find(frame.current, "pageTitle")
  return title && title.visible ? cap(String(title.text)) : ""
}

Log.prototype.seen_sheet = function(frame) {
  if (frame.confirming && frame.confirm && frame.confirm.sheet) {
    var sheet = frame.confirm.sheet
    var items = Array.isArray(sheet.items) ? sheet.items : []
    var effects = Array.isArray(sheet.effects) ? sheet.effects : []
    var out = { "title": cap(String(sheet.title || "")), "confirm": cap(String(sheet.confirmLabel || "")),
      "items": items.slice(0, ROWS_SHOWN).map(function(item) {
        var line = { "header": cap(String(item.header || "")), "text": cap(String(item.text || [item.name, item.detail]
          .filter(function(part) { return !!part }).join(" · "))) }
        return line
      }),
      "effects": effects.slice(0, ROWS_SHOWN).map(function(effect) { return cap(String(effect.text || "")) }) }
    if (items.length > ROWS_SHOWN) out.items_total = items.length
    if (sheet.stale) out.stale = cap(String(sheet.stale))
    return out
  }
  var chooser = this.find(frame, "chooser")
  if (chooser && chooser.opened) {
    return { "chooser": cap(String(chooser.title || "")), "lines": texts(chooser, SHEET_LINES) }
  }
  if (frame.settingsOpen) {
    var settings = this.find(frame, "settings")
    return { "settings": cap(String(settings ? settings.title : "")), "lines": settings ? texts(settings, SHEET_LINES) : [] }
  }
  return null
}

Log.prototype.seen_rows = function(frame) {
  var current = frame.current
  var count = typeof frame.rowCount === "number" ? frame.rowCount : 0
  var out = { "count": count, "shown": [] }
  if (!current || typeof current.rowItem !== "function") return out
  for (var i = 0; i < count && i < ROWS_SCANNED && out.shown.length < ROWS_SHOWN; i++) {
    var item = current.rowItem(i)
    if (!item || item.visible === false) continue
    out.shown.push({ "index": i, "texts": texts(item, ROW_TEXTS) })
  }
  return out
}

Log.prototype.seen_cursor = function(frame) {
  return { "index": numberOr(frame.cursor, 0), "active": frame.cursorActive === true }
}

Log.prototype.seen_focus = function(frame) {
  var item = this.window ? this.window.activeFocusItem : null
  if (!item) return null
  var out = { "object": nameOf(item) }
  if (isField(item)) {
    var text = String(item.text)
    if (hides(item)) out.field = "<hidden field: " + text.length + " chars>"
    else if (SECRET_NAME.test(out.object)) out.length = text.length
    else out.text = cap(text)
  }
  return out
}

Log.prototype.seen_toast = function(frame) {
  var view = frame.toastView
  if (!view) return null
  var line = this.find(frame, "toastLine")
  var undo = this.find(frame, "toastUndo")
  return { "type": String(view.kind || ""), "line": cap(String(line ? line.text : view.text || "")),
    "undo": !!undo && undo.visible === true }
}

Log.prototype.seen_activity = function(frame) {
  var line = this.find(frame, "activityLine")
  if (!line || !line.visible || String(line.text) === "") return null
  return cap(String(line.text))
}

Log.prototype.seen_failure = function(frame) {
  var error = frame.lastError
  var card = this.find(frame, "errorCard")
  if (!error || !card || !card.visible) return null
  var out = { "code": String(error.code || "") }
  var title = this.find(frame, "errorTitle")
  var sentence = this.find(frame, "errorSentence")
  var message = this.find(frame, "errorMessage")
  if (title && title.visible) out.title = cap(String(title.text))
  if (sentence && sentence.visible) out.sentence = cap(String(sentence.text))
  if ((message && message.visible) || frame.errorDetailsOpen === true) out.message = cap(String(error.message || ""))
  return out
}

Log.prototype.seen_card = function(frame) {
  return frame.card ? cap(String(frame.card.title || "")) : null
}

// ---- records

Log.prototype.emit = function(kind, fields) {
  if (this.closed) return
  var record = { "kind": kind, "step": this.label }
  var names = Object.keys(fields)
  for (var i = 0; i < names.length; i++) record[names[i]] = fields[names[i]]
  var line = JSON.stringify(this.clean(record))
  var total = utf8Length(line)
  if (total > RECORD_CAP_BYTES) line = JSON.stringify(cappedRecord(kind, this.clean(this.label), line, total))
  console.log(PREFIX + line)
}

// A failing assertion's `failure` record and the frame at the failure.
Log.prototype.failed = function(message, at, waitedMs, error) {
  var fields = { "message": String(message), "at": at }
  if (waitedMs !== null && waitedMs !== undefined) fields.waited_ms = waitedMs
  if (error && String(error.message || error) !== "QtQuickTest::fail") fields.error = String(error.message || error)
  this.emit("failure", fields)
  this.emit("sees", this.snapshot("at the failure"))
}

// `step N "<step>": <label> (<file:line (function)>)`, or `before any step: …`.
Log.prototype.message = function(label, at) {
  var where = this.index > 0 ? "step " + this.index + " \"" + this.label + "\"" : "before any step"
  return where + ": " + String(label) + " (" + at + ")"
}

// Where the journey is: the first frame of the stack outside this file, as
// `<file relative to the plugin>:<line> (<function>)`.
Log.prototype.here = function() {
  var frame = locate(new Error().stack)
  if (!frame) return "unknown"
  var file = frame.url
  var root = this.root.replace(/\/$/, "")
  if (root !== "" && file.indexOf(root + "/") === 0) file = file.slice(root.length + 1)
  else if (file.indexOf("file://") === 0) file = file.slice("file://".length)
  return file + ":" + frame.line + " (" + (frame.fn || "anonymous") + ")"
}

// Whether QtTest's compare would call them equal.
Log.prototype.equalValues = function(actual, expected) {
  if (this.tc && typeof this.tc.qtest_compareInternal === "function") return this.tc.qtest_compareInternal(actual, expected) === true
  return JSON.stringify(jsonable(actual)) === JSON.stringify(jsonable(expected))
}

Log.prototype.holdsSecret = function(value) {
  if (this.secrets.length === 0) return false
  var text
  try {
    text = typeof value === "string" ? value : JSON.stringify(jsonable(value))
  } catch (e) {
    text = String(value)
  }
  for (var i = 0; i < this.secrets.length; i++) if (String(text).indexOf(this.secrets[i]) !== -1) return true
  return false
}

Log.prototype.addPath = function(path, placeholder) {
  var prefix = String(path).replace(/\/+$/, "")
  if (prefix.length < 2) return
  for (var i = 0; i < this.paths.length; i++) if (this.paths[i][0] === prefix) return
  this.paths.push([prefix, placeholder])
  this.paths.sort(function(a, b) { return b[0].length - a[0].length || (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0) })
}

// `text` as a record may hold it: secrets scrubbed, then paths rewritten.
Log.prototype.scrub = function(text) {
  var out = String(text)
  for (var i = 0; i < this.secrets.length; i++) out = out.split(this.secrets[i]).join(REDACTED)
  for (var j = 0; j < this.paths.length; j++) out = replaceAtBoundary(out, this.paths[j][0], this.paths[j][1])
  return out
}

// `value` with every string and key scrubbed.
Log.prototype.clean = function(value) {
  if (typeof value === "string") return this.scrub(value)
  if (Array.isArray(value)) {
    var self = this
    return value.map(function(item) { return self.clean(item) })
  }
  if (value && typeof value === "object") {
    var out = {}
    var names = Object.keys(value)
    for (var i = 0; i < names.length; i++) out[this.scrub(names[i])] = this.clean(value[names[i]])
    return out
  }
  return value
}

// ---- pure helpers (unit tested under bun: omarchy/tests/journey_log.test.js)

// The first frame of a V4 stack (`function@url:line` per line) outside this file:
// `{fn, url, line}`, or null.
function locate(stack) {
  var lines = String(stack || "").split("\n")
  for (var i = 0; i < lines.length; i++) {
    var match = /^(.*?)@(.+):(\d+)$/.exec(lines[i].trim())
    if (!match || SELF.test(match[2])) continue
    return { "fn": match[1], "url": match[2], "line": Number(match[3]) }
  }
  return null
}

// The plugin's root as a URL: two folders up from this file (tests/qml/).
function pluginRoot() {
  try {
    return String(Qt.resolvedUrl("../..")).replace(/\/+$/, "")
  } catch (e) {
    return ""
  }
}

// `text` with each `prefix` that ends a path component (not followed by a letter, a
// digit, `_` or `-`) replaced by `placeholder`, as tlog's Relativizer does.
function replaceAtBoundary(text, prefix, placeholder) {
  var out = ""
  var rest = String(text)
  for (;;) {
    var at = rest.indexOf(prefix)
    if (at === -1) break
    var next = rest.charAt(at + prefix.length)
    var continues = next !== "" && /[A-Za-z0-9_-]/.test(next)
    out += rest.slice(0, at) + (continues ? prefix : placeholder)
    rest = rest.slice(at + prefix.length)
  }
  return out + rest
}

function cap(text) {
  var value = String(text)
  return value.length > TEXT_CAP ? value.slice(0, TEXT_CAP) + "…" : value
}

function numberOr(value, fallback) {
  return typeof value === "number" && isFinite(value) ? value : fallback
}

function argvOf(command) {
  return Array.isArray(command) ? command.map(String) : []
}

// The bytes of `text` in UTF-8.
function utf8Length(text) {
  var bytes = 0
  var value = String(text)
  for (var i = 0; i < value.length; i++) {
    var code = value.charCodeAt(i)
    if (code < 0x80) bytes += 1
    else if (code < 0x800) bytes += 2
    else if (code >= 0xd800 && code <= 0xdbff && i + 1 < value.length) {
      var low = value.charCodeAt(i + 1)
      if (low >= 0xdc00 && low <= 0xdfff) {
        bytes += 4
        i += 1
      } else bytes += 3
    } else bytes += 3
  }
  return bytes
}

// A record whose JSON passed RECORD_CAP_BYTES: its kind and step, and as much of the
// JSON as fits, with what was kept.
function cappedRecord(kind, step, line, total) {
  var room = RECORD_CAP_BYTES - 512
  var kept = line.slice(0, room)
  while (utf8Length(kept) > room) kept = kept.slice(0, Math.floor(kept.length * 0.9))
  return { "kind": kind, "step": step, "truncated": { "kept": utf8Length(kept), "total": total }, "json": kept }
}

// `value` as JSON can hold it: undefined, functions and QML objects named, cycles cut.
function jsonable(value) {
  if (value === undefined) return "<undefined>"
  if (typeof value === "function") return "<function>"
  if (value === null || typeof value !== "object") return value
  if (typeof value.objectName === "string") return "<" + qmlName(value) + ">"
  try {
    return JSON.parse(JSON.stringify(value))
  } catch (e) {
    return String(value)
  }
}

// A QML object's type and name: `AddonRow` or `Button "updateAll"`.
function qmlName(item) {
  var type = (/^([A-Za-z][A-Za-z0-9]*?)(?:_QMLTYPE_\d+|_QML_\d+)?(?:\(|$)/.exec(String(item)) || ["", "object"])[1]
  return item.objectName ? type + " \"" + item.objectName + "\"" : type
}

// An item's objectName, else its type in the nearest named ancestor's.
function nameOf(item) {
  if (!item) return ""
  if (item.objectName) return String(item.objectName)
  var type = qmlName(item)
  var up = item.parent
  for (var depth = 0; up && depth < 12; depth++, up = up.parent) {
    if (up.objectName) return type + " in " + up.objectName
  }
  return type
}

function isField(item) {
  return typeof item.text === "string" && (item.echoMode !== undefined || item.cursorPosition !== undefined)
}

// Whether a field shows dots, not its text: a non-Normal echoMode (TextInput.Normal is
// 0), or the kit TextField's `password: true`.
function hides(item) {
  return item.password === true || (typeof item.echoMode === "number" && item.echoMode !== 0)
}

// Whether `text` holds only private-use code points (the icon font's glyphs) and space.
function glyphOnly(text) {
  var value = String(text)
  var any = false
  for (var i = 0; i < value.length; i++) {
    var code = value.codePointAt(i)
    if (code > 0xffff) i += 1
    if (/\s/.test(String.fromCodePoint(code))) continue
    var privateUse = (code >= 0xe000 && code <= 0xf8ff) || (code >= 0xf0000 && code <= 0xffffd) || (code >= 0x100000 && code <= 0x10fffd)
    if (!privateUse) return false
    any = true
  }
  return any
}

// The visible texts under `item`, depth first, at most `limit`: glyph-only strings and
// repeats left out, a field that hides its text as `<hidden field: N chars>`.
function texts(item, limit) {
  var out = []
  collectTexts(item, out, limit)
  return out
}

function collectTexts(item, out, limit) {
  if (!item || out.length >= limit || item.visible === false) return
  if (isField(item) && hides(item)) {
    out.push("<hidden field: " + String(item.text).length + " chars>")
    return
  }
  if (typeof item.text === "string") {
    var text = item.text.trim()
    if (text !== "" && !glyphOnly(text)) {
      var capped = cap(text.replace(/\s+/g, " "))
      if (out.indexOf(capped) === -1) out.push(capped)
    }
  }
  var children = item.children || []
  for (var i = 0; i < children.length && out.length < limit; i++) collectTexts(children[i], out, limit)
}
