// The journey log's self-test (omad-8c50i.68), run by scripts/widget-test.sh after the
// QML suite:
//
//   (cd omarchy && QML_TEST_RUNNER=<runner> TZ=UTC bun test ./tests/journey_log/selftest.js)
//
// Not *.test.js, so step 2's `bun test tests` never runs it: it needs qmltestrunner and
// the plugin copy under $OMADDONS_WIDGET_OUT (with Fixtures.js written). It runs the
// planted subject (tst_planted.qml beside it) with qml_run's environment and flags
// (journey_log.js's QML_RUN, which journey_log.test.js holds scripts/widget-test.sh to)
// through the demultiplexer, into a fresh <target>/tmp/test-logs/widget_selftest_child/
// (never a real suite's name), one folder per run, which it keeps for reading. It also
// runs the subject raw, to show what the demultiplexer removes, and reads back the
// suite's own journey logs, so a change that stops the journeys logging fails the gate.

const { beforeAll, describe, expect, test } = require("bun:test")
const fs = require("fs")
const path = require("path")
const { spawn, spawnSync } = require("child_process")
const J = require("../journey_log.js")

const OMARCHY = path.join(__dirname, "..", "..")
const REPO = path.join(OMARCHY, "..")
const DEMUX = path.join(OMARCHY, "tests", "journey_log.js")
const OUT = process.env.OMADDONS_WIDGET_OUT || ""
const RUNNER = process.env.QML_TEST_RUNNER || ""
const PLUGIN = path.join(OUT, "plugin")
const SUBJECT = path.join(PLUGIN, "tests", "journey_log", "tst_planted.qml")
const IMPORTS = path.join(PLUGIN, "tests", "qml", "imports")
// tst_planted.qml's token, built the same way.
const TOKEN = "gh" + "p_" + "Pl4nted0".repeat(4) + "Tok3"
const FAILING = "Planted.test_planted_failing_step"
const SECRET = "Planted.test_a_secret_never_reaches_the_runner_output"
const PASSING = "Planted.test_a_passing_subject"
const BUDGET = "Planted.test_more_records_than_the_budget"
const KILLED = "Planted.test_killed"
// Every function but test_killed, for the first run.
const FIRST = [FAILING, SECRET, PASSING, BUDGET]
// The kinds JourneyLog.js writes, as against the demultiplexer's own.
const DEMUX_KINDS = ["header", "qt", "result", "capped", "end"]
// The suite's converted journeys: their steps, in order.
// J1's undo, J4's Details and J6 are omad-8c50i.65's.
// J1's rows, spinners and done, J3 and J5 are omad-8c50i.47's.
// J1's and J5's bar steps are omad-8c50i.48's.
const J1_UPDATE = ["the panel opens on two clients behind", "the bar counts the updates", "Updates", "the rows, no glyph",
  "Update all, previewed", "while Update all runs", "applied as the rows showed it", "done", "after Update all, the bar",
  "its Undo, previewed"]
const J1 = J1_UPDATE.concat(["History answers: the sheet names the addons", "Cancel"])
const J1F = J1_UPDATE.concat(["History fails: the sheet says what it can", "Cancel"])
// omad-kzger.
const J2 = ["the panel opens on Errors: new Lua errors", "Foo's error: its page", "Copy report: the report on the clipboard",
  "back to Errors", "Dismiss: the new errors marked as seen"]
const J3 = ["Search", "advanced, searched", "results, no check mark", "Install: the chooser",
  "every client it works on: previewed, then one sheet", "Yes: installed on both"]
// omad-kzger.
const J3U = ["Install LibNowhere on Retail: no such addon", "the card offers Search for it, and its other fix as an alternative",
  "Search for it: Search on LibNowhere, searched at once"]
// omad-8c50i.60.
const J3B = ["open Search", "find Bar: it works on Retail alone", "Bartender4, which both can take: the chooser, then Esc",
  "install Bar: straight to Retail's preview, no chooser", "the sheet names Retail", "Yes: installed on Retail"]
const J5 =["the panel opens on no client: the welcome card", "no WoW yet: the bar", "Add a client folder",
  "a folder with no client: the failure card", "~/pserver: added", "a client added, nothing managed: the bar",
  "the take-over sentence names its keys in tooltips", "Updates leads to Issues", "Issues' take-over row, no mark", "Take over: previewed, then applied",
  "Errors: Classic Era's section offers BugGrabber", "Install BugGrabber: previewed"]
const J4 = ["the panel opens", "History", "the change's page", "its undo, previewed in the plan sheet", "Details, then back",
  "Yes: the undo applied", "History lists the undo", "the undo's page", "an addon line opens its page, and Back returns",
  "Redo, previewed"]
const J6 = ["the panel opens: automatic updates took Foo v2", "History: the update's page", "its undo, previewed in the plan sheet",
  "Yes: the undo applied", "the next automatic check: no update starts", "Updates: Foo v2, passed over",
  "Offer again, previewed in the plan sheet", "Yes: Foo v2 offered again"]
// omad-kzger.
const J7 = ["the bar asks for attention: new Lua errors since Foo's update", "Errors: Foo's row says it came after an update",
  "the error's page: what changed before it, and Go back", "Go back: previewed, then the plan sheet", "Yes: Foo back at v1",
  "Updates: Foo's v2 skipped, with Offer again", "Offer again: Foo's update is an update row again"]
// omad-8c50i.59.
const J3C = ["open Search", "find BugGrabber: a build of its own for each client", "its page: each client's line judged by its own build",
  "nothing to choose on the 3.3.5a line", "Versions on Retail's line: the modern build's tags",
  "Install here on the 3.3.5a line: r152, previewed, then Cancel", "back to Search",
  "Install under All: Every client it works on, each its own build", "Yes: each client's plan applied"]
// omad-8c50i.57.
const J4B =["the panel opens", "Backups", "Restore settings: all of them", "the restore, previewed in the plan sheet",
  "Yes: the restore applied", "its undo, previewed in the plan sheet", "Yes: the undo applied"]
// omad-8c50i.62.
const J14 = ["the panel opens", "Backups", "the game-only backup's restore", "Esc", "Retail's backup: one addon's settings",
  "WeakAuras, previewed", "confirmed"]
// omad-8c50i.74.
const J15 = ["the panel opens", "Addons", "r on BugGrabber", "WeakAuras: Restore its settings", "previewed", "Esc", "Errors",
  "r on Blizzard", "Foo by folder"]
// omad-8c50i.64.
const J16 = ["the panel opens", "Backups", "History", "Ctrl+Z on the backup", "its page", "the backup it made", "back to History",
  "Ctrl+Z on the setting"]
// omad-8c50i.45.
const J8 = ["the panel opens on Updates", "Settings: Open config.toml", "the panel reopens on its view",
  "the editor's launcher missing: the panel stays to say so", "an addon's page: its web page in the browser",
  "the panel reopens on the same page", "back to Updates: its client's AddOns folder"]
// omad-8c50i.53, then omad-8c50i.51's steps.
const J9 = ["Search: bug", "BugGrabber's page, while it reads about it", "the read lands: WowAce says nothing more",
  "back to Search: an author still ends a result's line", "Skada's page: its Web page at the back row's right end",
  "its web page in the browser", "y: its source copied, for Search", "pasted in Search, it opens Skada's page",
  "BugGrabber's page: no web page until its read, then WowAce's; its source copied"]
// omad-8c50i.54.
const J10 = ["the settings sheet opens over six clients", "Scan for clients: nothing new", "Scan for clients again: a client found",
  "Use the gh login with no gh: the row says why, and so does the card", "Use the gh login: the token stored", "Forget the token",
  "while an update runs, a change from the sheet waits", "Forget a client no longer installed: No, then Yes",
  "the omaddons binary: one that isn't there, then the one on PATH", "out of the sheet: the toast and the card as they were",
  "a GitHub rate limit's card: Add a GitHub token opens its row"]
// omad-8c50i.55.
const J11 = ["the settings sheet: Clients ends with Scan for clients and Add a client by its folder",
  "Add a client by its folder: a box in its row", "a path that isn't whole: said under the box", "a Windows path: said for what it is",
  "a folder with no client, pasted: the box keeps it", "the private server's folder: added", "out of the sheet: the toast says it too"]
// omad-8c50i.49.
const J12 = ["Search under All clients: vuh, on GitHub", "its page: its newest is made for Retail alone",
  "Classic Era: Install here takes v1, the older release made for it; previewed, then No",
  "Classic Era: Versions, its releases each judged on it", "v1 on Classic Era, previewed in the plan sheet, then No",
  "Versions closed again, the cursor back on Classic Era", "BugGrabber's page: on the 4.3.4 client, nothing to choose"]
// omad-8c50i.52.
const J13 = ["Addons: Foo, installed at its newest", "its page: nothing newer, then v2's own notes, with no More on link",
  "v2's note folds, then shows all again",
  "Foo behind: the newer release's notes, no sentence", "Search: BugGrabber's page, from WowAce, says why it has no notes"]
// omad-8c50i.50.
const J17 = ["Bar's page over Search: not installed on Retail", "Install here on Retail: previewed, then Yes",
  "the panel reads again what it shows, still on Bar's page over Search", "Retail's line: installed, and the install in its Changes",
  "back to Search: Bar's row installed", "Undo from the toast: Retail's line not installed again"]
// omad-8c50i.63.
const J18 = ["Backups", "one addon's settings, from a backup pruned since it was read", "Copy command", "Show Retail's backups",
  "History: an undo of a backup", "Show the backups"]
// omad-8c50i.71.
const J19 = ["open Search", "find Baz: it works on Classic Era, the catalog says", "install: refused on Classic Era",
  "Install anyway: previewed, and the sheet says it may not load", "Yes: installed anyway"]
// omad-8c50i.70.
const J20 = ["Add a client by its folder: Browse after Add", "Browse: the folder window opens, the row waits",
  "the window closed with no folder: the box as it was", "Browse again: the private server's folder, added"]
// omad-8c50i.87.
const J21 = ["Addons: Foo, on its betas at v3", "its page: Versions on Retail", "v1: previewed, the sheet says it stays unpinned; Yes",
  "the question: Pin Foo at v1? Not now", "Updates after a check: Foo's v3 waiting"]
// omad-take-over-follow-ups-hh9z7.1.
const J22 = ["Updates: nothing managed on two clients", "See what can be taken over: Issues, on Take over all",
  "Take over all: one plan sheet for both clients", "Yes: taken over on both clients", "Addons: what was taken over, on each client"]
// omad-take-over-follow-ups-hh9z7.4.
const J23 = ["Addons: what omaddons doesn't manage, after each client's own", "Don't ask again on MyAddon: the result says it stays as it is",
  "Issues: one addon fewer to take over", "Addons: Left alone, opened", "Ask again on MyAddon: Issues offers it with the others again"]
// omad-8c50i.88.
const J24 = ["Addons: remove DBM, previewed in the plan sheet", "its Details: the four folders", "Yes: removed",
  "History: undo that removal, previewed in the plan sheet", "its Details: the four folders again", "Yes: DBM is back"]

if (OUT === "" || RUNNER === "") {
  throw new Error("the journey log's self-test runs from scripts/widget-test.sh, which sets OMADDONS_WIDGET_OUT and QML_TEST_RUNNER")
}

function targetDir() {
  const meta = spawnSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], { "cwd": REPO, "encoding": "utf8",
    "maxBuffer": 64 << 20 })
  if (meta.status !== 0) throw new Error("cargo metadata failed: " + meta.stderr)
  return JSON.parse(meta.stdout).target_directory
}

const TARGET = targetDir()
const CHILD = path.join(TARGET, "tmp", "test-logs", "widget_selftest_child")
const SUITE = path.join(TARGET, "tmp", "test-logs", "widget")

// qml_run's qmltestrunner over the subject's `functions` (`Case.function`).
function runnerArgs(functions) {
  return ["-input", SUBJECT, "-import", IMPORTS].concat(J.QML_RUN.args, functions.map((f) => f.replace(".", "::")))
}

function runnerEnv() {
  return Object.assign({}, process.env, J.QML_RUN.env)
}

// The subject's `functions` through the demultiplexer into CHILD/<name>, as qml_run runs
// them; `mode` is OMADDONS_TEST_LOG's value (unset when undefined), and `killAfter` sends
// the runner SIGKILL once that many records have reached the demultiplexer.
function piped(name, functions, opts) {
  const o = opts || {}
  const root = path.join(CHILD, name)
  const demuxEnv = Object.assign({}, process.env)
  delete demuxEnv.OMADDONS_TEST_LOG
  if (o.mode !== undefined) demuxEnv.OMADDONS_TEST_LOG = o.mode
  return new Promise((resolve, reject) => {
    const runner = spawn(RUNNER, runnerArgs(functions), { "cwd": REPO, "env": runnerEnv(), "stdio": ["ignore", "pipe", "pipe"] })
    const demux = spawn("bun", [DEMUX, "--root", root, "--plugin", PLUGIN, "--out", OUT, "--repo", REPO],
      { "cwd": REPO, "env": demuxEnv, "stdio": ["pipe", "pipe", "pipe"] })
    const got = { "root": root, "stdout": "", "stderr": "", "runnerStderr": "", "runnerCode": null, "runnerSignal": null, "demuxCode": null }
    let seen = ""
    let killed = false
    let open = 2
    const done = () => {
      open -= 1
      if (open === 0) resolve(got)
    }
    runner.on("error", reject)
    demux.on("error", reject)
    runner.stdout.on("data", (chunk) => {
      demux.stdin.write(chunk)
      if (o.killAfter && !killed) {
        seen += chunk.toString("utf8")
        const records = seen.split("\n").slice(0, -1).filter((line) => line.includes(J.PREFIX)).length
        if (records >= o.killAfter) {
          killed = true
          runner.kill("SIGKILL")
        }
      }
    })
    runner.stdout.on("end", () => demux.stdin.end())
    runner.stderr.on("data", (chunk) => { got.runnerStderr += chunk })
    demux.stdout.on("data", (chunk) => { got.stdout += chunk })
    demux.stderr.on("data", (chunk) => { got.stderr += chunk })
    runner.on("close", (code, signal) => {
      got.runnerCode = code
      got.runnerSignal = signal
      done()
    })
    demux.on("close", (code) => {
      got.demuxCode = code
      done()
    })
  })
}

// The subject's `functions` without the demultiplexer: qmltestrunner's own output.
function raw(functions) {
  const run = spawnSync(RUNNER, runnerArgs(functions), { "cwd": REPO, "env": runnerEnv(), "encoding": "utf8", "timeout": 120000,
    "maxBuffer": 64 << 20 })
  return { "status": run.status, "stdout": run.stdout, "stderr": run.stderr }
}

// A log's records and transcript; `where` names the transcript in failure messages.
function readLog(root, test) {
  const dir = path.join(root, test)
  const transcript = path.join(dir, "transcript.md")
  const records = fs.readFileSync(path.join(dir, "steps.jsonl"), "utf8").trimEnd().split("\n").map((line) => JSON.parse(line))
  return { "records": records, "transcript": fs.readFileSync(transcript, "utf8"), "where": path.relative(REPO, transcript),
    "path": transcript }
}

// The tails on a demultiplexer's stderr: `{transcript, header, lines}` each.
function tails(stderr) {
  const out = []
  for (const line of stderr.split("\n")) {
    if (line.startsWith("journey log: ")) out.push({ "transcript": line.slice("journey log: ".length), "header": null, "lines": [] })
    else if (out.length > 0 && out[out.length - 1].header === null) out[out.length - 1].header = line
    else if (out.length > 0 && line.startsWith("  #")) out[out.length - 1].lines.push(line)
  }
  return out
}

function last(list) {
  return list[list.length - 1]
}

// `[subject, value]`, so that a failing expect names the transcript it read.
function about(log, value) {
  return [log.where, value]
}

const runs = {}

beforeAll(async () => {
  fs.rmSync(CHILD, { "recursive": true, "force": true })
  runs.first = await piped("files", FIRST)
  runs.verbose = await piped("verbose", [PASSING, FAILING], { "mode": "verbose" })
  runs.killed = await piped("killed", [KILLED], { "killAfter": 5 })
  runs.rawFailing = raw([FAILING])
  runs.rawSecret = raw([SECRET])
}, 240000)

describe("the planted subject, through the demultiplexer", () => {
  test("qmltestrunner exits 2 (two failures), and the demultiplexer 0", () => {
    expect([runs.first.runnerCode, runs.first.demuxCode]).toEqual([2, 0])
  })

  test("the planted failure names its step and the subject's line, in the log and in qmltestrunner's FAIL! line", () => {
    const log = readLog(runs.first.root, FAILING)
    const failure = log.records.find((r) => r.kind === "failure")
    expect(about(log, failure && failure.step)).toEqual(about(log, "the planted failing step"))
    const naming = /^step 2 "the planted failing step": .* \(tests\/journey_log\/tst_planted\.qml:\d+ \(test_planted_failing_step\)\)$/
    expect(about(log, failure.message)).toEqual(about(log, expect.stringMatching(naming)))
    const result = log.records.find((r) => r.kind === "result")
    expect(about(log, [result.result, result.step])).toEqual(about(log, ["FAIL!", "the planted failing step"]))
    expect(about(log, result.message)).toEqual(about(log, expect.stringMatching(naming)))
    expect(about(log, log.transcript)).toEqual(about(log, expect.stringContaining("**failure** in step \"the planted failing step\"")))
    expect(about(log, log.transcript)).toEqual(about(log, expect.stringContaining("FAIL!  : qmltestrunner::Planted::test_planted_failing_step() step 2 \"the planted failing step\"")))
    expect(runs.first.stdout).toMatch(/FAIL! {2}: qmltestrunner::Planted::test_planted_failing_step\(\) step 2 "the planted failing step": .*tst_planted\.qml:\d+/)
    expect(about(log, last(log.records))).toEqual(about(log, expect.objectContaining({ "kind": "end", "outcome": "failed" })))
  })

  test("the token: typed as a length, shown as a hidden field, redacted from the launch, its standard input a byte count", () => {
    const log = readLog(runs.first.root, FAILING)
    const input = log.records.find((r) => r.kind === "input")
    expect(about(log, input)).toEqual(about(log, expect.objectContaining({ "how": "type", "target": "githubToken", "length": 40 })))
    expect(about(log, "text" in input)).toEqual(about(log, false))
    // Typed, at the failure and at the end.
    const sees = log.records.filter((r) => r.kind === "sees")
    expect(about(log, sees.map((r) => r.label))).toEqual(about(log, ["the token, typed", "at the failure", "at the end"]))
    for (const record of sees) {
      expect(about(log, record.sheet.lines)).toEqual(about(log, ["GitHub token", "<hidden field: 40 chars>", "A token stays on this machine."]))
    }
    expect(about(log, sees[0].focus)).toEqual(about(log, { "object": "githubToken", "field": "<hidden field: 40 chars>" }))
    const ran = log.records.find((r) => r.kind === "ran")
    expect(about(log, ran)).toEqual(about(log, expect.objectContaining({ "argv": ["omaddons", "--json", "sync", "-", "<home>/Games"],
      "environment": { "GITHUB_TOKEN": "<redacted>", "LANG": "C" }, "stdin": true })))
    const stdin = log.records.find((r) => r.kind === "stdin")
    expect(about(log, Object.keys(stdin).sort())).toEqual(about(log, ["argv0", "bytes", "closed", "kind", "seq", "step"]))
    expect(about(log, stdin.bytes)).toEqual(about(log, 41))
  })

  test("the token appears nowhere: not in any log, the passed-through output, or either standard error", () => {
    const places = [["the passed-through output", runs.first.stdout], ["the demultiplexer's stderr", runs.first.stderr],
      ["qmltestrunner's stderr", runs.first.runnerStderr], ["the verbose run's stderr", runs.verbose.stderr],
      ["the verbose run's output", runs.verbose.stdout]]
    for (const [run, root] of [["files", runs.first.root], ["verbose", runs.verbose.root]]) {
      for (const subject of fs.readdirSync(root)) {
        for (const file of ["steps.jsonl", "transcript.md"]) {
          places.push([run + "/" + subject + "/" + file, fs.readFileSync(path.join(root, subject, file), "utf8")])
        }
      }
    }
    expect(places.length).toBeGreaterThan(5 + 2 * 4)
    for (const [name, text] of places) expect([name, text.includes(TOKEN)]).toEqual([name, false])
    // The backstop on a passed-through line: the FAIL!'s Actual line kept, its value redacted.
    expect(runs.first.stdout).toContain("   Actual   (): <redacted>\n")
  })

  test("run raw, the planted failure's Actual line holds the token: the demultiplexer is what removed it", () => {
    expect(runs.rawFailing.status).toBe(1)
    expect(runs.rawFailing.stdout).toContain("   Actual   (): " + TOKEN + "\n")
  })

  test("a registered secret never reaches qmltestrunner's output, even raw: it fails through verify, with no Actual line", () => {
    expect(runs.rawSecret.status).toBe(1)
    expect(runs.rawSecret.stdout).toContain("FAIL!  : qmltestrunner::Planted::test_a_secret_never_reaches_the_runner_output()")
    expect(runs.rawSecret.stdout + runs.rawSecret.stderr).not.toContain(TOKEN)
    expect(runs.rawSecret.stdout).not.toContain("Actual   ():")
    const log = readLog(runs.first.root, SECRET)
    expect(about(log, log.records.find((r) => r.kind === "assert").actual)).toEqual(about(log, "token=<redacted>"))
  })

  test("the tails on stderr are exactly the two failed tests', each at most 20 records and ending in its end", () => {
    const got = tails(runs.first.stderr)
    expect(got.map((t) => t.transcript).sort()).toEqual([SECRET, FAILING].map((t) => path.relative(REPO, path.join(runs.first.root, t, "transcript.md"))).sort())
    for (const tail of got) {
      expect(tail.transcript.startsWith(path.relative(REPO, CHILD) + "/")).toBe(true)
      const log = readLog(runs.first.root, path.basename(path.dirname(tail.transcript)))
      expect(about(log, tail.header)).toEqual(about(log, "last " + Math.min(J.LAST_SHOWN, log.records.length) + " of " + log.records.length + " records:"))
      expect(about(log, tail.lines.length)).toEqual(about(log, Math.min(J.LAST_SHOWN, log.records.length)))
      expect(about(log, last(tail.lines))).toEqual(about(log, "  #" + log.records.length + " end: failed"))
    }
    const lines = runs.first.stderr.trimEnd().split("\n")
    expect(lines.length).toBe(got.reduce((n, t) => n + 2 + t.lines.length, 0))
  })

  test("a passing subject ends passed, with no tail", () => {
    const log = readLog(runs.first.root, PASSING)
    expect(about(log, last(log.records))).toEqual(about(log, expect.objectContaining({ "kind": "end", "outcome": "passed", "dropped": 0 })))
    expect(runs.first.stderr).not.toContain(PASSING)
  })

  test("all 2,500 records of a test past qmltestrunner's default budget arrive: qml_run's -maxwarnings 0", () => {
    const log = readLog(runs.first.root, BUDGET)
    const notes = log.records.filter((r) => r.kind === "note")
    expect(about(log, notes.length)).toEqual(about(log, 2500))
    expect(about(log, last(notes).text)).toEqual(about(log, "note 2500"))
    expect(about(log, last(log.records))).toEqual(about(log, expect.objectContaining({ "outcome": "passed", "dropped": 0 })))
  })

  test("every log: header first, end last, seq contiguous, kind first and seq second", () => {
    for (const subject of fs.readdirSync(runs.first.root)) {
      const log = readLog(runs.first.root, subject)
      expect(about(log, log.records[0].kind)).toEqual(about(log, "header"))
      expect(about(log, log.records[0].format)).toEqual(about(log, 1))
      expect(about(log, last(log.records).kind)).toEqual(about(log, "end"))
      expect(about(log, log.records.map((r) => r.seq))).toEqual(about(log, log.records.map((_, i) => i + 1)))
      for (const r of log.records) expect(about(log, Object.keys(r).slice(0, 2))).toEqual(about(log, ["kind", "seq"]))
    }
  })

  test("verbose: every record's summary on stderr, in order", () => {
    const echoed = runs.verbose.stderr.split("\n").filter((line) => line.startsWith("[journey "))
    for (const subject of [PASSING, FAILING]) {
      const log = readLog(runs.verbose.root, subject)
      const prefix = "[journey widget::" + subject + " #"
      const mine = echoed.filter((line) => line.startsWith(prefix))
      expect(about(log, mine)).toEqual(about(log, log.records.map((r) => prefix + r.seq + "] " + J.summary(r))))
      expect(about(log, log.records[0].mode)).toEqual(about(log, "verbose"))
    }
  })

  test("a runner killed after its fifth record leaves all five, end: incomplete, and a tail", () => {
    expect(runs.killed.runnerSignal).toBe("SIGKILL")
    expect(runs.killed.demuxCode).toBe(0)
    const log = readLog(runs.killed.root, KILLED)
    const journeys = log.records.filter((r) => DEMUX_KINDS.indexOf(r.kind) === -1)
    expect(about(log, journeys.map((r) => r.kind))).toEqual(about(log, ["journey", "step", "note", "note", "note"]))
    expect(about(log, last(log.records))).toEqual(about(log, expect.objectContaining({ "kind": "end", "outcome": "incomplete" })))
    const got = tails(runs.killed.stderr)
    expect(got.map((t) => t.transcript)).toEqual([log.where])
    expect(last(got[0].lines)).toBe("  #" + log.records.length + " end: incomplete")
  })
})

describe("the suite's own journey logs, from this run", () => {
  // The suite ran over this run's plugin copy, written after Fixtures.js: an older log is
  // a journey that has stopped logging.
  const since = fs.statSync(path.join(PLUGIN, "tests", "qml", "Fixtures.js")).mtimeMs - 2000
  const logs = fs.existsSync(SUITE) ? fs.readdirSync(SUITE) : []
  const cases = [
    [/^Journeys\.test_j1_before_a_raid_/, 4, [J1]],
    [/^Journeys\.test_j1_undo_when_history_fails_/, 4, [J1F]],
    [/^Journeys\.test_j2_/, 4, [J2]],
    [/^Journeys\.test_j3_find_and_install_/, 4, [J3]],
    [/^Journeys\.test_j3_search_for_an_unknown_dependency_/, 2, [J3U]],
    [/^Journeys\.test_j3b_/, 4, [J3B]],
    [/^Journeys\.test_j3c_/, 4, [J3C]],
    [/^Journeys\.test_j5_/, 4, [J5]],
    [/^Journeys\.test_j4_/, 4, [J4]],
    [/^Journeys\.test_j4b_/, 4, [J4B]],
    [/^Journeys\.test_j6_/, 4, [J6]],
    [/^Journeys\.test_j7_/, 4, [J7]],
    [/^Journeys\.test_j8_/, 4, [J8]],
    [/^Journeys\.test_j9_/, 4, [J9]],
    [/^Journeys\.test_j10_/, 4, [J10]],
    [/^Journeys\.test_j11_/, 4, [J11]],
    [/^Journeys\.test_j12_/, 4, [J12]],
    [/^Journeys\.test_j13_/, 4, [J13]],
    [/^Journeys\.test_j14_/, 4, [J14]],
    [/^Journeys\.test_j15_/, 4, [J15]],
    [/^Journeys\.test_j16_/, 4, [J16]],
    [/^Journeys\.test_j17_/, 4, [J17]],
    [/^Journeys\.test_j18_/, 4, [J18]],
    [/^Journeys\.test_j19_/, 4, [J19]],
    [/^Journeys\.test_j20_/, 4, [J20]],
    [/^Journeys\.test_j21_/, 4, [J21]],
    [/^Journeys\.test_j22_/, 4, [J22]],
    [/^Journeys\.test_j23_/, 4, [J23]],
    [/^Journeys\.test_j24_/, 4, [J24]],
    [/^Journeys\.test_every_journey_at_400_with_the_text_zoomed$/, 1,
      [J1, J1F, J2, J3, J3U, J3B, J3C, J4, J4B, J5, J6, J7, J8, J9, J10, J11, J12, J13, J14, J15, J16, J17, J18, J19, J20, J21, J22, J23, J24]],
  ]
  for (const [pattern, count, journeys] of cases) {
    test(String(pattern) + ": " + count + " passed, each step in order with a sees or an assert", () => {
      const mine = logs.filter((name) => pattern.test(name))
      expect(mine.length).toBe(count)
      for (const name of mine) {
        const log = readLog(SUITE, name)
        expect(about(log, Date.parse(log.records[0].started_at) >= since)).toEqual(about(log, true))
        expect(about(log, last(log.records).outcome)).toEqual(about(log, "passed"))
        const labels = []
        const steps = []
        for (const r of log.records) {
          if (r.kind === "journey") labels.push([])
          if (r.kind === "step") {
            last(labels).push(r.label)
            steps.push({ "label": r.label, "looked": 0 })
          }
          if ((r.kind === "sees" || r.kind === "assert") && steps.length > 0 && r.step === last(steps).label) last(steps).looked += 1
        }
        expect(about(log, labels)).toEqual(about(log, journeys))
        for (const step of steps) expect(about(log, [step.label, step.looked > 0])).toEqual(about(log, [step.label, true]))
      }
    })
  }
})
