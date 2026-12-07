// The journey log (omad-8c50i.68): the demultiplexer (tests/journey_log.js) over canned
// qmltestrunner text, and the QML library (tests/qml/JourneyLog.js) run under bun with
// a fake TestCase, registry and frame. The real thing, qmltestrunner included, is the
// QML step's self-test (tests/journey_log/selftest.js); these need no Qt.

const { describe, expect, test } = require("bun:test")
const fs = require("fs")
const os = require("os")
const path = require("path")
const vm = require("vm")
const J = require("./journey_log.js")

const REPO = path.join(__dirname, "..", "..")
// A token-shaped value, built from pieces so that no token-shaped literal is in the tree.
const TOKEN = "gh" + "p_" + "Ab3Cd4".repeat(6)

function tmp() {
  return fs.mkdtempSync(path.join(os.tmpdir(), "journey-log-"))
}

// qmltestrunner's lines, as a real run prints them.
const BANNER = "********* Start testing of qmltestrunner *********"
const CONFIG = "Config: Using QtTest library 6.12.1, Qt 6.12.1 (x86_64-little_endian-lp64 shared (dynamic) release build; by GCC 16.2.1 20260810), omarchy 4.6.0"
const TOTALS = "Totals: 4 passed, 1 failed, 0 skipped, 0 blacklisted, 12ms"
const FINISHED = "********* Finished testing of qmltestrunner *********"

function line(level, fn, text) {
  const pad = (level + "      ").slice(0, 6)
  return pad + " : qmltestrunner::Journeys::" + fn + "()" + (text === undefined ? "" : " " + text)
}

function rec(fn, record) {
  return line("QDEBUG", fn, "qml: JOURNEY_LOG " + JSON.stringify(record))
}

function journey(fn, extra) {
  return [
    rec(fn, { "kind": "journey", "step": null, "journey": "J1 before a raid", "width": 540, "mouse": false, "zoom": 1 }),
    rec(fn, { "kind": "step", "step": "Updates", "index": 1, "label": "Updates", "at_ms": 3, "at": "tests/qml/tst_journeys.qml:301 (journeyBeforeRaid)" }),
    rec(fn, { "kind": "input", "step": "Updates", "how": "key", "target": "1" }),
    rec(fn, { "kind": "ran", "step": "Updates", "argv": ["omaddons", "--json", "status", "--cached"], "environment": {}, "stdin": false }),
    rec(fn, { "kind": "assert", "step": "Updates", "label": "three updates", "actual": 3, "expected": 3, "equal": true, "at": "tests/qml/tst_journeys.qml:305 (journeyBeforeRaid)" }),
  ].concat(extra || [])
}

// A run of two tests that log, the second failing, and one that never logs.
function twoTests() {
  return [
    BANNER, CONFIG,
    line("PASS", "initTestCase"),
    line("QWARN", "test_pass", "qml: an early warning"),
  ].concat(journey("test_pass"), [
    rec("test_pass", { "kind": "close", "step": "Updates", "steps": 1 }),
    line("PASS", "test_pass"),
    line("QDEBUG", "test_quiet", "qml: never logs"),
    line("PASS", "test_quiet"),
  ], journey("test_fail", [
    rec("test_fail", { "kind": "failure", "step": "Updates", "message": "step 1 \"Updates\": three updates (tests/qml/tst_journeys.qml:305 (journeyBeforeRaid))", "at": "tests/qml/tst_journeys.qml:305 (journeyBeforeRaid)" }),
    line("FAIL!", "test_fail", "step 1 \"Updates\": three updates (tests/qml/tst_journeys.qml:305 (journeyBeforeRaid))"),
    "   Actual   (): 2",
    "   Expected (): 3",
    "   Loc: [/plug/tests/qml/JourneyLog.js(140)]",
    rec("test_fail", { "kind": "close", "step": "Updates", "steps": 1 }),
  ]), [
    line("PASS", "cleanupTestCase"),
    TOTALS, FINISHED,
  ])
}

function readLog(root, test) {
  const dir = path.join(root, test)
  const steps = fs.readFileSync(path.join(dir, "steps.jsonl"), "utf8").trim().split("\n").map((l) => JSON.parse(l))
  const transcript = fs.readFileSync(path.join(dir, "transcript.md"), "utf8")
  return { steps, transcript }
}

function run(lines, opts) {
  const root = (opts && opts.root) || path.join(tmp(), "logs")
  const result = J.demux(lines.join("\n") + "\n", Object.assign({ "root": root, "cwd": path.dirname(root) }, opts))
  return Object.assign(result, { root })
}

// ---- the demultiplexer

describe("parseLine reads qmltestrunner's lines", () => {
  const cases = [
    ["a record", rec("test_a", { "kind": "note", "step": null, "text": "x" }),
      { "type": "test", "level": "QDEBUG", "test": "Journeys.test_a", "record": { "kind": "note", "step": null, "text": "x" } }],
    ["a data-tagged row's record", "QDEBUG : qmltestrunner::Journeys::test_x(second one) qml: JOURNEY_LOG {\"kind\":\"note\"}",
      { "type": "test", "level": "QDEBUG", "test": "Journeys.test_x.second_one", "tag": "second one", "record": { "kind": "note" } }],
    ["a warning", line("QWARN", "test_a", "qml: careful"), { "type": "test", "level": "QWARN", "test": "Journeys.test_a", "text": "qml: careful" }],
    ["a debug line", line("QDEBUG", "test_a", "qml: hello"), { "type": "test", "level": "QDEBUG", "text": "qml: hello" }],
    ["an info line", line("QINFO", "test_a", "qml: fyi"), { "type": "test", "level": "QINFO", "text": "qml: fyi" }],
    ["a pass", line("PASS", "test_a"), { "type": "test", "level": "PASS", "test": "Journeys.test_a", "text": "" }],
    ["a failure", line("FAIL!", "test_a", "it broke"), { "type": "test", "level": "FAIL!", "text": "it broke" }],
    ["a skip", line("SKIP", "test_a", "not here"), { "type": "test", "level": "SKIP", "text": "not here" }],
    ["an expected failure", line("XFAIL", "test_a", "known"), { "type": "test", "level": "XFAIL", "text": "known" }],
    ["Actual", "   Actual   (): 1", { "type": "continuation" }],
    ["Loc", "   Loc: [/x/JourneyLog.js(4)]", { "type": "continuation" }],
    ["Config", CONFIG, { "type": "other" }],
    ["Totals", TOTALS, { "type": "other" }],
    ["the banner", BANNER, { "type": "other" }],
    ["a record that is not JSON", line("QDEBUG", "test_a", "qml: JOURNEY_LOG {not json"), { "type": "test", "malformed": true }],
  ]
  for (const [name, text, want] of cases) {
    test(name, () => {
      expect(J.parseLine(text)).toMatchObject(want)
    })
  }
})

describe("a stream with two tests that log, one failing", () => {
  const out = run(twoTests())
  const pass = readLog(out.root, "Journeys.test_pass")
  const fail = readLog(out.root, "Journeys.test_fail")

  test("each test that logs gets its own directory, a test that does not gets none", () => {
    expect(fs.readdirSync(out.root).sort()).toEqual(["Journeys.test_fail", "Journeys.test_pass"])
  })

  test("header first and end last, seq contiguous, kind first and seq second", () => {
    for (const log of [pass, fail]) {
      expect(log.steps[0].kind).toBe("header")
      expect(log.steps[0]).toMatchObject({ "format": 1, "suite": "widget", "mode": "files" })
      expect(log.steps[log.steps.length - 1].kind).toBe("end")
      expect(log.steps.map((r) => r.seq)).toEqual(log.steps.map((_, i) => i + 1))
      for (const record of log.steps) expect(Object.keys(record).slice(0, 2)).toEqual(["kind", "seq"])
    }
  })

  test("a line the test printed before its first record is a qt record after the header", () => {
    expect(pass.steps[1]).toMatchObject({ "kind": "qt", "level": "QWARN", "text": "qml: an early warning" })
  })

  test("the outcomes", () => {
    expect(pass.steps[pass.steps.length - 1]).toMatchObject({ "outcome": "passed", "records": pass.steps.length, "dropped": 0 })
    expect(fail.steps[fail.steps.length - 1]).toMatchObject({ "outcome": "failed", "records": fail.steps.length })
  })

  test("the FAIL! line is a result record with its Actual, Expected and Loc lines, and its step", () => {
    const result = fail.steps.find((r) => r.kind === "result")
    expect(result).toMatchObject({ "result": "FAIL!", "step": "Updates", "lines": ["   Actual   (): 2", "   Expected (): 3", "   Loc: [/plug/tests/qml/JourneyLog.js(140)]"] })
    expect(result.message).toContain("step 1 \"Updates\"")
  })

  test("cleanup's records after FAIL! stay in the failed test's log", () => {
    const kinds = fail.steps.map((r) => r.kind)
    expect(kinds.indexOf("close")).toBeGreaterThan(kinds.indexOf("result"))
  })

  test("everything but the records passes through unchanged", () => {
    const want = twoTests().filter((l) => l.indexOf("JOURNEY_LOG ") === -1)
    expect(out.stdout).toBe(want.join("\n") + "\n")
  })

  test("standard error holds exactly the failed test's tail, ending in its end", () => {
    const lines = out.stderr.trimEnd().split("\n")
    expect(lines[0]).toBe("journey log: " + path.join("logs", "Journeys.test_fail", "transcript.md"))
    expect(lines[1]).toBe("last " + fail.steps.length + " of " + fail.steps.length + " records:")
    expect(lines.length - 2).toBeLessThanOrEqual(J.LAST_SHOWN)
    expect(lines[lines.length - 1]).toBe("  #" + fail.steps.length + " end: failed")
    expect(out.stderr).not.toContain("test_pass")
    expect(out.code).toBe(0)
  })

  test("the transcript reads as tlog's", () => {
    expect(fail.transcript.startsWith("# widget :: Journeys.test_fail\n\n- started ")).toBe(true)
    expect(fail.transcript).toContain("\n## J1 before a raid · 540 px · by keys · text zoom 1\n")
    expect(fail.transcript).toContain("\n### 1. Updates  (tests/qml/tst_journeys.qml:301 (journeyBeforeRaid))\n")
    expect(fail.transcript).toContain("- ran `omaddons --json status --cached`\n")
    expect(fail.transcript).toContain("- assert `three updates`: equal (`3`)\n")
    expect(fail.transcript).toContain("**failure** in step \"Updates\" (tests/qml/tst_journeys.qml:305 (journeyBeforeRaid)):")
    expect(fail.transcript).toContain("**qmltestrunner FAIL!** in step \"Updates\":\n\n```text\nFAIL!  : qmltestrunner::Journeys::test_fail()")
    expect(fail.transcript).toMatch(/\n---\n\nend: failed · \d+ records · [\d,]+ bytes · \d+\.\d s\n$/)
  })
})

test("a stream that stops mid-test ends that log incomplete, and prints its tail", () => {
  const out = run([BANNER].concat(journey("test_killed")))
  const log = readLog(out.root, "Journeys.test_killed")
  expect(log.steps[log.steps.length - 1]).toMatchObject({ "kind": "end", "outcome": "incomplete" })
  expect(out.stderr).toContain("journey log: " + path.join("logs", "Journeys.test_killed", "transcript.md"))
  expect(out.stderr.trimEnd().endsWith("end: incomplete")).toBe(true)
})

test("a rerun replaces a test's directory", () => {
  const first = run(journey("test_a").concat([line("PASS", "test_a")]))
  fs.writeFileSync(path.join(first.root, "Journeys.test_a", "stale"), "from an earlier run")
  run([rec("test_a", { "kind": "note", "step": null, "text": "again" }), line("PASS", "test_a")], { "root": first.root })
  expect(fs.readdirSync(path.join(first.root, "Journeys.test_a")).sort()).toEqual(["steps.jsonl", "transcript.md"])
  expect(readLog(first.root, "Journeys.test_a").steps.map((r) => r.kind)).toEqual(["header", "note", "end"])
})

describe("modes", () => {
  const stream = journey("test_a").concat([line("PASS", "test_a")])
  const cases = [
    ["unset writes the files only", undefined],
    ["empty writes the files only", ""],
  ]
  for (const [name, mode] of cases) {
    test(name, () => {
      const out = run(stream, { "mode": mode })
      expect(out.stderr).toBe("")
      expect(readLog(out.root, "Journeys.test_a").steps[0].mode).toBe("files")
    })
  }

  test("verbose echoes every record's summary on standard error, in order", () => {
    const out = run(stream, { "mode": "verbose" })
    const log = readLog(out.root, "Journeys.test_a")
    const echoed = out.stderr.trimEnd().split("\n")
    expect(echoed.length).toBe(log.steps.length)
    expect(echoed[0]).toBe("[journey widget::Journeys.test_a #1] header widget::Journeys.test_a (mode verbose)")
    expect(echoed.map((l) => /#(\d+)\]/.exec(l)[1]).map(Number)).toEqual(log.steps.map((r) => r.seq))
    expect(echoed[echoed.length - 1]).toBe("[journey widget::Journeys.test_a #" + log.steps.length + "] end: passed")
  })

  test("any other value names the values, passes every line through, writes nothing and exits 2", () => {
    const out = run(stream, { "mode": "loud" })
    expect(out.stderr).toBe("OMADDONS_TEST_LOG=loud is not a log mode: use `verbose`, or leave it unset\n")
    expect(out.stdout).toBe(stream.join("\n") + "\n")
    expect(fs.existsSync(out.root)).toBe(false)
    expect(out.code).toBe(2)
  })
})

test("a root that is a file: one error line, every line still passed through, exit 0", () => {
  const dir = tmp()
  const root = path.join(dir, "logs")
  fs.writeFileSync(root, "not a directory")
  const stream = journey("test_a").concat([line("PASS", "test_a")], journey("test_b"), [line("PASS", "test_b")])
  const out = J.demux(stream.join("\n") + "\n", { "root": root, "cwd": dir })
  expect(out.stderr.trimEnd().split("\n").length).toBe(1)
  expect(out.stderr).toContain("journey log: cannot write " + root)
  expect(out.stdout).toBe(stream.filter((l) => l.indexOf("JOURNEY_LOG ") === -1).join("\n") + "\n")
  expect(out.code).toBe(0)
})

describe("rewriting", () => {
  const dirs = { "plugin": "/w/out/plugin", "out": "/w/out", "repo": "/src/omaddons" }
  const rewrite = J.rewriter(dirs)
  const cases = [
    ["the plugin copy", "/w/out/plugin/tests/qml/x.qml", "<plugin>/tests/qml/x.qml"],
    ["the plugin copy as a URL", "file:///w/out/plugin/Model.js", "file://<plugin>/Model.js"],
    ["the output directory", "/w/out/fixtures/a.json", "<out>/fixtures/a.json"],
    ["the repository", "/src/omaddons/omarchy", "<repo>/omarchy"],
    ["a path that only starts the same", "/w/out/plugin-other/x", "<out>/plugin-other/x"],
    ["a name that continues", "/src/omaddons_old", "/src/omaddons_old"],
    ["a token", "token " + TOKEN + " here", "token <redacted> here"],
    ["a fine-grained token", "github_pat_" + "A1_b2".repeat(6), "<redacted>"],
  ]
  for (const [name, text, want] of cases) {
    test(name, () => {
      expect(rewrite(text)).toBe(want)
    })
  }

  test("a token is redacted in records, passed-through lines and tails; paths in records and tails only", () => {
    const stream = [
      rec("test_t", { "kind": "note", "step": null, "text": "typed " + TOKEN + " into /w/out/plugin/x" }),
      line("FAIL!", "test_t", "Actual " + TOKEN),
      "   Actual   (): " + TOKEN,
      "   Loc: [/w/out/plugin/tests/qml/JourneyLog.js(140)]",
    ]
    const out = run(stream, dirs)
    const log = readLog(out.root, "Journeys.test_t")
    const everything = out.stdout + out.stderr + JSON.stringify(log.steps) + log.transcript
    expect(everything).not.toContain(TOKEN)
    expect(log.steps[1].text).toBe("typed <redacted> into <plugin>/x")
    expect(out.stdout).toContain("   Loc: [/w/out/plugin/tests/qml/JourneyLog.js(140)]")
    expect(log.steps.find((r) => r.kind === "result").lines[1]).toBe("   Loc: [<plugin>/tests/qml/JourneyLog.js(140)]")
    expect(out.stderr).toContain("typed <redacted> into <plugin>/x")
  })
})

test("past the cap: one capped record, then only end, with the dropped ones counted", () => {
  const notes = []
  for (let i = 0; i < 50; i++) notes.push(rec("test_big", { "kind": "note", "step": null, "text": "note " + i + " " + "x".repeat(100) }))
  const out = run(notes.concat([line("PASS", "test_big")]), { "capBytes": 4096 })
  const log = readLog(out.root, "Journeys.test_big")
  const kinds = log.steps.map((r) => r.kind)
  expect(kinds.filter((k) => k === "capped").length).toBe(1)
  expect(kinds.slice(kinds.indexOf("capped") + 1)).toEqual(["end"])
  const end = log.steps[log.steps.length - 1]
  expect(end.outcome).toBe("passed")
  expect(end.dropped).toBe(50 - kinds.filter((k) => k === "note").length)
  expect(end.dropped).toBeGreaterThan(0)
  const size = fs.statSync(path.join(out.root, "Journeys.test_big", "steps.jsonl")).size +
    fs.statSync(path.join(out.root, "Journeys.test_big", "transcript.md")).size
  expect(size).toBeLessThanOrEqual(4096 + 1024)
})

test("bad arguments name the usage, pass every line through and exit 2", () => {
  expect(J.parseArgs(["--root"])).toHaveProperty("usage")
  expect(J.parseArgs(["--nope", "x"])).toHaveProperty("usage")
  expect(J.parseArgs(["--root", "/r", "--plugin", "/p"])).toEqual({ "root": "/r", "plugin": "/p" })
  const out = J.demux("a\nb\n", { "usage": "journey log: bad arguments" })
  expect([out.stdout, out.stderr, out.code]).toEqual(["a\nb\n", "journey log: bad arguments\n", 2])
})

test("scripts/widget-test.sh's qml_run runs qmltestrunner as the self-test does", () => {
  const script = fs.readFileSync(path.join(REPO, "scripts", "widget-test.sh"), "utf8")
  const body = /\nqml_run\(\) \{\n([\s\S]*?)\n\}\n/.exec(script)
  expect(body).not.toBeNull()
  for (const [name, value] of Object.entries(J.QML_RUN.env)) expect(body[1]).toContain(name + "=" + value)
  expect(body[1]).toContain(J.QML_RUN.args.join(" "))
  expect(body[1]).toContain("bun omarchy/tests/journey_log.js")
})

// ---- JourneyLog.js under bun

const LIB = path.join(__dirname, "qml", "JourneyLog.js")

// JourneyLog.js run as QML runs a `.pragma library` file: its `.pragma` line blanked (so
// line numbers stay), Qt.resolvedUrl answering the plugin root, console.log captured.
function library() {
  const lines = []
  const src = fs.readFileSync(LIB, "utf8").replace(/^\.pragma library$/m, "")
  const context = vm.createContext({
    "Qt": { "resolvedUrl": (rel) => (rel === "../.." ? "file:///plug/" : "file:///plug/tests/qml/" + rel) },
    "console": { "log": (text) => lines.push(String(text)) },
  })
  vm.runInContext(src, context, { "filename": LIB })
  context.lines = lines
  context.records = () => lines.map((l) => {
    expect(l.startsWith("JOURNEY_LOG ")).toBe(true)
    return JSON.parse(l.slice("JOURNEY_LOG ".length))
  })
  return context
}

// A frame tree item.
function item(props, children) {
  return Object.assign({ "visible": true, "objectName": "", "children": children || [] }, props)
}

function findChild(parent, name) {
  if (!parent) return null
  for (const c of parent.children || []) {
    if (c.objectName === name) return c
    const found = findChild(c, name)
    if (found) return found
  }
  return null
}

// A TestCase that records what it was asked and fails as QtTest does, by throwing.
function testCase() {
  const calls = []
  const same = (a, b) => JSON.stringify(a) === JSON.stringify(b)
  return {
    calls,
    "qtest_compareInternal": same,
    "findChild": findChild,
    "compare": (a, b, m) => { calls.push(["compare", m]); if (!same(a, b)) throw new Error("QtQuickTest::fail") },
    "verify": (c, m) => { calls.push(["verify", m]); if (!c) throw new Error("QtQuickTest::fail") },
    "tryVerify": (fn, t, m) => { calls.push(["tryVerify", m]); if (!fn()) throw new Error("QtQuickTest::fail") },
    "tryCompare": (o, p, v, t, m) => { calls.push(["tryCompare", m]); if (!same(o[p], v)) throw new Error("QtQuickTest::fail") },
  }
}

function fakeFrame() {
  const rows = [
    item({}, [item({ "text": "DBM" }), item({ "text": "\u{F0150}" }), item({ "text": "12.1.14 → 12.1.15" }), item({ "text": "DBM" })]),
    item({ "visible": false }, [item({ "text": "hidden row" })]),
    item({}, [item({ "text": "Plater" }), item({ "objectName": "githubToken", "text": TOKEN, "echoMode": 2, "cursorPosition": 0 })]),
  ]
  const view = item({ "rowCount": 3, "rowItem": (i) => rows[i] || null }, rows)
  const toastLine = item({ "objectName": "toastLine", "text": "Updated 3 addons on 2 clients" })
  const toastUndo = item({ "objectName": "toastUndo", "text": "Undo" })
  const errorCard = item({ "objectName": "errorCard" }, [item({ "objectName": "errorTitle", "text": "Couldn't update" }),
    item({ "objectName": "errorSentence", "text": "The network is down." }), item({ "objectName": "errorMessage", "visible": false, "text": "raw" })])
  const activityLine = item({ "objectName": "activityLine", "text": "Updating DBM…" })
  return item({ "view": "updates", "phase": "ok", "topPage": null, "current": view, "rowCount": 3, "cursor": 2, "cursorActive": true,
    "confirming": true, "confirm": { "sheet": { "title": "Update 3 addons?", "confirmLabel": "Update", "items": [{ "header": "Retail", "name": "DBM", "detail": "12.1.14 → 12.1.15" }],
      "effects": [{ "text": "Also installs LibFoo." }] } }, "toastView": { "kind": "result", "text": "Updated 3 addons on 2 clients" },
    "lastError": { "code": "network", "message": "raw" }, "errorDetailsOpen": false, "card": null, "settingsOpen": false },
  [view, toastLine, toastUndo, errorCard, activityLine])
}

function openLog(lib, extra) {
  const registry = { "launches": [], "detached": [] }
  const quickshell = { "detachedCommands": [] }
  const tc = testCase()
  const frame = fakeFrame()
  const focus = item({ "objectName": "", "text": "advanced", "cursorPosition": 0, "parent": item({ "objectName": "searchField" }) })
  const log = lib.open(tc, Object.assign({ "journey": "J1 before a raid", "width": 540, "mouse": true, "zoom": 1.5, "registry": registry,
    "quickshell": quickshell, "home": "/home/fixture", "window": { "activeFocusItem": focus }, "frame": () => frame }, extra))
  return { log, registry, quickshell, tc, frame }
}

describe("JourneyLog.js", () => {
  test("its records, in order, with their fields", () => {
    const lib = library()
    const { log, registry, quickshell } = openLog(lib)
    log.step("Updates")
    log.input("key", "1")
    const process = { "written": "", "stdinClosed": false }
    registry.launches = registry.launches.concat([{ "process": process, "command": ["omaddons", "--json", "sync", "-", "/home/fixture/x"],
      "environment": { "GITHUB_TOKEN": TOKEN, "LANG": "C" }, "stdinEnabled": true }])
    process.written = "Dominos\n"
    log.answered(["sync", "-"], "plan-sync", 0)
    process.stdinClosed = true
    quickshell.detachedCommands = quickshell.detachedCommands.concat([["xdg-open", "/home/fixture/Games"]])
    log.note("a note")
    log.sees("the Updates view")
    log.close()
    log.note("after close: never recorded")
    const records = lib.records()
    expect(records.map((r) => r.kind)).toEqual(["journey", "step", "input", "ran", "stdin", "answered", "ran", "stdin", "note", "sees", "sees", "close"])
    for (const r of records) expect(Object.keys(r).slice(0, 2)).toEqual(["kind", "step"])
    expect(records[0]).toEqual({ "kind": "journey", "step": null, "journey": "J1 before a raid", "width": 540, "mouse": true, "zoom": 1.5 })
    expect(records[1]).toMatchObject({ "step": "Updates", "index": 1, "label": "Updates" })
    expect(typeof records[1].at_ms).toBe("number")
    expect(records[2]).toEqual({ "kind": "input", "step": "Updates", "how": "key", "target": "1" })
    expect(records[3]).toEqual({ "kind": "ran", "step": "Updates", "argv": ["omaddons", "--json", "sync", "-", "<home>/x"],
      "environment": { "GITHUB_TOKEN": "<redacted>", "LANG": "C" }, "stdin": true })
    expect(records[4]).toEqual({ "kind": "stdin", "step": "Updates", "argv0": "omaddons", "bytes": 8, "closed": false })
    expect(records[5]).toEqual({ "kind": "answered", "step": "Updates", "words": ["sync", "-"], "fixture": "plan-sync", "exit": 0 })
    expect(records[6]).toEqual({ "kind": "ran", "step": "Updates", "argv": ["xdg-open", "<home>/Games"], "environment": {}, "stdin": false, "detached": true })
    expect(records[7]).toMatchObject({ "kind": "stdin", "bytes": 8, "closed": true })
    expect(JSON.stringify(records)).not.toContain("Dominos")
    expect(records[11]).toEqual({ "kind": "close", "step": "Updates", "steps": 1 })
  })

  test("sees reads the frame: rows without glyphs or repeats, the cursor, the sheet, the toast, the failure card", () => {
    const lib = library()
    const { log } = openLog(lib)
    log.sees("look")
    const sees = lib.records()[1]
    expect(sees).toMatchObject({ "label": "look", "view": "updates", "phase": "ok" })
    expect(sees.rows).toEqual({ "count": 3, "shown": [{ "index": 0, "texts": ["DBM", "12.1.14 → 12.1.15"] },
      { "index": 2, "texts": ["Plater", "<hidden field: 40 chars>"] }] })
    expect(sees.cursor).toEqual({ "index": 2, "active": true })
    expect(sees.sheet).toEqual({ "title": "Update 3 addons?", "confirm": "Update", "items": [{ "header": "Retail", "text": "DBM · 12.1.14 → 12.1.15" }],
      "effects": ["Also installs LibFoo."] })
    expect(sees.toast).toEqual({ "type": "result", "line": "Updated 3 addons on 2 clients", "undo": true })
    expect(sees.activity).toBe("Updating DBM…")
    expect(sees.failure).toEqual({ "code": "network", "title": "Couldn't update", "sentence": "The network is down." })
    // An unnamed focus item is named by its nearest named ancestor.
    expect(sees.focus).toEqual({ "object": "object in searchField", "text": "advanced" })
    expect(sees.page).toBeUndefined()
    expect(sees.card).toBeUndefined()
    expect(JSON.stringify(sees)).not.toContain("kind\":\"result")
  })

  test("a field's text: its length when its name says secret, hidden when its echoMode hides it", () => {
    const lib = library()
    const cases = [
      ["typed into a token field", (log) => log.input("type", "githubToken", TOKEN), { "how": "type", "target": "githubToken", "length": 40 }],
      ["typed into a password field", (log) => log.input("type", "passwordField", "hunter22hunter"), { "length": 14 }],
      ["typed into a search field", (log) => log.input("type", "searchField", "advanced"), { "text": "advanced" }],
    ]
    for (const [name, act, want] of cases) {
      const before = lib.lines.length
      const { log } = openLog(lib)
      act(log)
      const records = lib.records().slice(before)
      expect({ name, "record": records[1] }).toMatchObject({ name, "record": want })
    }
    expect(lib.lines.join("\n")).not.toContain(TOKEN)
    expect(lib.lines.join("\n")).not.toContain("hunter22")

    const fields = [
      ["echoMode Password", { "text": "s3cret-value", "echoMode": 2, "cursorPosition": 0 }],
      ["the kit's password: true", { "text": "s3cret-value", "password": true, "cursorPosition": 0 }],
    ]
    for (const [name, props] of fields) {
      expect({ name, "texts": lib.texts(item({}, [item(props)]), 12) }).toEqual({ name, "texts": ["<hidden field: 12 chars>"] })
    }
  })

  test("a secret of 8 characters or more is redacted everywhere after, the longest first", () => {
    const lib = library()
    const { log } = openLog(lib)
    log.secret("short")
    log.secret("abcdefgh")
    log.secret("abcdefgh-longer")
    log.note("short abcdefgh abcdefgh-longer")
    const note = lib.records()[1]
    expect(note.text).toBe("short <redacted> <redacted>")
  })

  test("a failing compare writes assert, failure and the frame, then fails through compare naming its step", () => {
    const lib = library()
    const { log, tc } = openLog(lib)
    log.step("the undo, previewed")
    expect(() => log.compare(["update"], ["undo"], "the preview is an undo")).toThrow("QtQuickTest::fail")
    const records = lib.records()
    expect(records.slice(2).map((r) => r.kind)).toEqual(["assert", "failure", "sees"])
    expect(records[2]).toMatchObject({ "label": "the preview is an undo", "actual": ["update"], "expected": ["undo"], "equal": false })
    expect(records[3].message).toBe("step 1 \"the undo, previewed\": the preview is an undo (" + records[2].at + ")")
    expect(records[4].label).toBe("at the failure")
    expect(tc.calls).toEqual([["compare", records[3].message]])
  })

  test("a failing compare that holds a secret fails through verify, so no Actual line can show it", () => {
    const lib = library()
    const { log, tc } = openLog(lib)
    log.secret(TOKEN)
    expect(() => log.compare("x" + TOKEN, "y", "the token")).toThrow("QtQuickTest::fail")
    expect(tc.calls.map((c) => c[0])).toEqual(["verify"])
    expect(lib.lines.join("\n")).not.toContain(TOKEN)
  })

  test("passing assertions write assert and pass through the TestCase", () => {
    const lib = library()
    const { log, tc } = openLog(lib)
    log.compare(3, 3, "three")
    log.verify(true, "yes")
    expect(lib.records().slice(1).map((r) => [r.kind, r.label, r.equal])).toEqual([["assert", "three", true], ["assert", "yes", true]])
    expect(tc.calls.map((c) => c[0])).toEqual(["compare", "verify"])
    expect(tc.calls[0][1]).toMatch(/^before any step: three \(/)
  })

  test("tryVerify and tryCompare: waited when they hold; failure and the frame, then QtTest's failure again", () => {
    const lib = library()
    const { log } = openLog(lib)
    log.tryVerify(() => true, 100, "it shows")
    log.tryCompare({ "text": "a" }, "text", "a", 100, "it reads a")
    expect(() => log.tryVerify(() => false, 100, "it never shows")).toThrow("QtQuickTest::fail")
    const records = lib.records().slice(1)
    expect(records.map((r) => r.kind)).toEqual(["waited", "waited", "failure", "sees"])
    expect(records[0]).toMatchObject({ "label": "it shows" })
    expect(typeof records[2].waited_ms).toBe("number")
    expect(records[2].error).toBeUndefined()
  })

  test("the cursor follows ProcessRegistry.reset()'s new array", () => {
    const lib = library()
    const { log, registry } = openLog(lib)
    const launch = (word) => ({ "process": null, "command": ["omaddons", word], "environment": {}, "stdinEnabled": false })
    registry.launches = registry.launches.concat([launch("one"), launch("two")])
    log.note("a")
    registry.launches = [launch("three")]
    log.note("b")
    registry.launches = []
    registry.launches = registry.launches.concat([launch("four"), launch("five"), launch("six")])
    log.note("c")
    const ran = lib.records().filter((r) => r.kind === "ran").map((r) => r.argv[1])
    expect(ran).toEqual(["one", "two", "three", "four", "five", "six"])
  })

  test("what ran before the log opened is not the journey's", () => {
    const lib = library()
    const registry = { "launches": [{ "process": null, "command": ["omaddons", "before"], "environment": {}, "stdinEnabled": false }], "detached": [] }
    const log = lib.open(testCase(), { "registry": registry })
    log.note("x")
    expect(lib.records().filter((r) => r.kind === "ran")).toEqual([])
  })

  describe("locate() picks the first frame outside JourneyLog.js", () => {
    const lib = library()
    const cases = [
      ["a journey's own compare", "compare@file:///w/plugin/tests/qml/JourneyLog.js:140\njourneyUndoYesterday@file:///w/plugin/tests/qml/tst_journeys.qml:541\n" +
        "test_j4_undo_yesterday_by_keys_540@file:///w/plugin/tests/qml/tst_journeys.qml:560\nqtest_runInternal@qrc:/qt-project.org/imports/QtTest/TestCase.qml:1946",
        { "fn": "journeyUndoYesterday", "url": "file:///w/plugin/tests/qml/tst_journeys.qml", "line": 541 }],
      ["from an anonymous function", "here@file:///w/plugin/tests/qml/JourneyLog.js:300\n@file:///w/plugin/tests/qml/tst_journeys.qml:99",
        { "fn": "", "url": "file:///w/plugin/tests/qml/tst_journeys.qml", "line": 99 }],
      ["a name with spaces", "expression for onTriggered@qrc:/qt-project.org/imports/QtTest/TestSchedule.qml:24",
        { "fn": "expression for onTriggered", "line": 24 }],
      ["only this file", "compare@file:///w/plugin/tests/qml/JourneyLog.js:140", null],
      ["no stack", "", null],
    ]
    for (const [name, stack, want] of cases) {
      test(name, () => {
        const got = lib.locate(stack)
        if (want === null) expect(got).toBeNull()
        else expect(got).toMatchObject(want)
      })
    }
  })

  test("a record past 64 KiB keeps its kind, its step and a prefix, with what was kept", () => {
    const lib = library()
    const { log } = openLog(lib)
    log.note("x".repeat(100 * 1024))
    const capped = lib.records()[1]
    expect(capped).toMatchObject({ "kind": "note", "step": null })
    expect(capped.truncated.total).toBeGreaterThan(100 * 1024)
    expect(capped.truncated.kept).toBeLessThanOrEqual(64 * 1024)
    expect(lib.lines[1].length).toBeLessThanOrEqual(64 * 1024 + "JOURNEY_LOG ".length)
  })

  test("names no plugin id and no token-shaped literal", () => {
    const manifest = JSON.parse(fs.readFileSync(path.join(__dirname, "..", "manifest.json"), "utf8"))
    for (const file of [LIB, path.join(__dirname, "journey_log.js")]) {
      const src = fs.readFileSync(file, "utf8")
      expect({ file, "id": src.includes(manifest.id) }).toEqual({ file, "id": false })
      expect({ file, "token": J.redactTokens(src) === src }).toEqual({ file, "token": true })
    }
  })
})
