import QtQuick
import QtTest
import Quickshell
import Quickshell.Io
import "../.."
import "../../Model.js" as Model
import "Versions.js" as Versions
import "Fixtures.js" as Fixtures
import "../../Store.js" as Store

// Service.qml against the mock Process (pipeline step 4): what runs, under which
// environment, in which lane and order, what an answer does to the model, and how a
// child is stopped. Timings are shrunk; the plugin has no Build.js, as a clone of its
// repository has none.
TestCase {
  id: testCase
  name: "Service"

  property var service: null

  Component {
    id: serviceComponent
    Service {}
  }

  // Fixture templates over commands that exist, so the lanes are tested before F8 and
  // F9 add `backup_auto` and `restore`.
  readonly property var fixtureTemplates: ({
    "pin_silent": { "argv": ["pin", "-t", "{target}", "--", "{addon}"], "mutates": true, "silent": true },
    "remove_confirm": { "argv": ["remove", "-t", "{target}", "--", "{addon}"], "mutates": true, "preview": "confirm" }
  })

  readonly property var standardFlags: ["--json", "--actor", "widget", "--reason"]

  // A fresh service; `missing` lists the programs that will not start (argv[0]).
  function make(extra, missing) {
    if (service) service.destroy()
    service = null
    wait(0)
    ProcessRegistry.reset()
    ProcessRegistry.missingPrograms = missing || []
    Quickshell.resetDetachedCommands()
    var props = { "bellDebounceMs": 10, "localDeadlineMs": 400, "networkDeadlineMs": 400, "killGraceMs": 60, "streamGraceMs": 60 }
    if (extra) for (var key in extra) props[key] = extra[key]
    service = serviceComponent.createObject(testCase, props)
    verify(service !== null)
  }

  function init() {
    make()
  }

  function cleanup() {
    if (service) service.destroy()
    service = null
    ProcessRegistry.reset()
    wait(0)
  }

  // ---- helpers

  // The command words and arguments after the standard flags.
  function words(command) {
    var i = 6
    while (i < command.length) {
      if (command[i] === "--progress" || command[i] === "--if-match") i += 2
      else if (command[i] === "--dry-run") i += 1
      else break
    }
    return command.slice(i)
  }

  // omaddons launches (any binary: they start with the standard flags), optionally only
  // those whose command words start with `word`.
  function runs(word) {
    var out = []
    for (var i = 0; i < ProcessRegistry.launches.length; i++) {
      var launch = ProcessRegistry.launches[i]
      if (launch.command[1] !== "--json" || launch.command[2] !== "--actor") continue
      if (word === undefined || words(launch.command)[0] === word) out.push(launch)
    }
    return out
  }

  function lastRun(word) {
    var all = runs(word)
    return all.length ? all[all.length - 1] : null
  }

  function envelope(command, data, extra) {
    var e = { "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": command,
      "exit_code": 0, "partial": false, "data": data, "warnings": [], "commands": [] }
    if (extra) for (var key in extra) e[key] = extra[key]
    return JSON.stringify(e)
  }

  // The session's cache directory, where `status` says the doorbell rings.
  readonly property string doorbellDir: "/home/fixture/.cache/omaddons"

  // `status`'s widget, as an Omarchy desktop's answer has it: the doorbell's directory,
  // and `binary` (null here, so every run stays on PATH unless a test names one).
  function widgetInfo(binary, dir) {
    return { "omarchy": true, "installed": true, "enabled": true, "version": Versions.TOOL_VERSION, "outdated": false,
      "context_matches": true, "binary": binary === undefined ? null : binary, "doorbell_dir": dir === undefined ? doorbellDir : dir }
  }

  function statusEnvelope(available, extra, widget) {
    return envelope("status", {
      "cached": true,
      "targets": [{ "id": "retail", "label": "retail (battlenet)", "running": false, "updates": { "available": available }, "issues": [] }],
      "summary": { "targets": 1, "running": [], "updates": { "available": available, "targets": available ? ["retail"] : [] },
        "issues": { "p0": 0, "p1": 0, "p2": 0, "p3": 0 }, "errors": { "new": 0, "targets": [] },
        "check_due": false, "widget_outdated": false, "state": available ? "updates" : "idle" },
      "last_change": null, "last_change_state": "ok", "widget": widget === undefined ? widgetInfo() : widget
    }, extra)
  }

  function failure(command, code, message, details) {
    return JSON.stringify({ "ok": false, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": command,
      "exit_code": 1, "error": { "code": code, "message": message, "fix": "omaddons list", "fix_argv": ["omaddons", "list"],
        "alternatives": [], "retryable": false, "details": details || {} }, "warnings": [], "commands": [] })
  }

  function answer(launch, text, order) {
    verify(launch !== null, "a launch to answer")
    launch.process.finish(0, text, order)
  }

  // ---- stored plans (M4-D28)

  readonly property string planId: "01M8Q2ZZZZZZZZZZZZZZZZZZZZ"

  function merged(base, extra) {
    var out = {}
    for (var key in base) out[key] = base[key]
    if (extra) for (var k in extra) out[k] = extra[k]
    return out
  }

  // An approval's selection item as the CLI writes it: Foo v1 → v2 on retail.
  function planItem(fields) {
    return merged({ "target_key": "01M8Q2RRRRRRRRRRRRRRRRRRRR", "target_id": "retail", "addon": "Foo", "source": "github",
      "channel": "stable", "release_id": "gh:o/foo@v2", "asset": "Foo.zip", "from_version": "v1", "to_version": "v2",
      "op": "update", "fields": [], "tx": null, "backup": null }, fields)
  }

  // The same item as a row showed it (Model.shownOf's fields).
  function shownItem(fields) {
    var out = planItem(fields)
    delete out.op
    delete out.fields
    delete out.tx
    delete out.backup
    return out
  }

  function scope(fields) {
    return merged({ "dependencies_added": [], "folders_removed": [], "local_changes_replaced": { "count": 0, "folders": [] },
      "source_changed": [], "while_running": false }, fields)
  }

  // A storable dry run that stored plan `id` (planId), offering its apply.
  function planPreview(command, selection, approval, data, extra) {
    var id = extra && extra.id ? extra.id : planId
    var offerId = extra && extra.offerId ? extra.offerId : id
    var body = merged({ "dry_run": true, "plan_id": id, "plan_expires_at": "2100-01-02T00:00:00Z", "precondition": "pc1:" + "e".repeat(64),
      "approval": merged({ "routine": true, "reasons": [], "selection": selection, "scope": scope() }, approval) }, data)
    return envelope(command, body, { "commands": [{ "action": "apply", "command": "omaddons apply " + offerId,
      "argv": ["omaddons", "apply", offerId], "destructive": !!(extra && extra.destructive) }] })
  }

  // A dry run with nothing to do: no plan, an empty selection, no offer.
  function noopPreview(command) {
    return envelope(command, { "dry_run": true, "plan_id": null, "plan_expires_at": null, "precondition": "pc1:" + "f".repeat(64),
      "approval": { "routine": true, "reasons": [], "selection": [], "scope": scope() } })
  }

  // `apply`'s envelope around the executed command's data.
  function applyEnvelope(command, result, outcomes, extra) {
    return envelope("apply", { "plan_id": planId, "applied": { "command": command, "display_argv": ["omaddons", command] },
      "result": result, "outcomes": outcomes || [] }, extra)
  }

  function removePreview(version) {
    return planPreview("remove", [planItem({ "op": "remove", "addon": "Baz", "from_version": version, "to_version": null, "release_id": null, "asset": null })],
      { "routine": false, "reasons": ["folders_removed", "destructive"], "scope": scope({ "folders_removed": ["Baz"] }) },
      { "target": { "id": "retail" }, "items": [{ "name": "Baz", "version": version, "folders": ["Baz"] }], "reload_required": "none" },
      { "destructive": true })
  }

  // Every omaddons launch so far, by its words, for a failure's log.
  function launchLog() {
    return JSON.stringify(runs().map(function(l) { return words(l.command) }))
  }

  // The open plan sheet, a line each (Model.dialogText, as IPC's state() carries it).
  function sheetLines() {
    verify(service.confirm !== null && !!service.confirm.sheet, "a plan sheet is open")
    return Model.dialogText(service.confirm.sheet).split("\n")
  }

  // Previews `update_addon` (Foo on retail) with what the row showed; returns the launch.
  function previewFoo(shown) {
    compare(service.run("update_addon", { "target": "retail", "addon": "Foo" }, "Update Foo", shown === undefined ? [shownItem()] : shown), "")
    var launch = lastRun("update")
    verify(launch.command.indexOf("--dry-run") !== -1, "the update's preview: " + launchLog())
    return launch
  }

  // Answers the startup status with `available` updates, then the catch-up checkpoint it
  // queues for the stopped client (F8) and the refresh that change rings: the service at
  // rest.
  function ready(available) {
    answer(lastRun("status"), statusEnvelope(available || 0))
    compare(service.phase, "ok")
    var auto = lastRun("backup")
    compare(words(auto.command), ["backup", "create", "--auto", "-t", "retail"])
    answer(auto, envelope("backup create", { "targets": [] }))
    answer(lastRun("status"), statusEnvelope(available || 0))
  }

  // The doorbell watcher's starts, in order (one Process, started again on a move).
  function bells() {
    return ProcessRegistry.launches.filter(function(l) { return l.command[0] === "inotifywait" })
  }

  function bell() {
    var all = bells()
    return all.length ? all[0] : null
  }

  // ready(), with every answer naming `binary` as the path to run omaddons by.
  function readyNamed(binary) {
    answer(lastRun("status"), statusEnvelope(0, {}, widgetInfo(binary)))
    answer(lastRun("backup"), envelope("backup create", { "targets": [] }))
    answer(lastRun("status"), statusEnvelope(0, {}, widgetInfo(binary)))
    compare(service.phase, "ok")
  }

  // The argv[0] of every omaddons run from launch `from` on, of command `word` only when
  // given.
  function binariesFrom(from, word) {
    return runs(word).filter(function(l) { return ProcessRegistry.launches.indexOf(l) >= from }).map(function(l) { return l.command[0] })
  }

  // mise's link to the release it uses, as `status` names it (omad-widget-plugin-3bcbh.2).
  readonly property string shim: "/home/fixture/.local/share/mise/installs/github-a44-io-omaddons/latest/omaddons"

  // ---- startup and freshness

  // omad-widget-plugin-3bcbh.3: the first status runs `omaddons` through the session's
  // PATH, in the session's environment; its answer names the path every later run takes
  // and the directory the doorbell's watcher watches. No watcher before that answer.
  function test_startup_runs_status_through_path_then_the_path_it_names() {
    var launch = lastRun("status")
    compare(launch.command, ["omaddons", "--json", "--actor", "widget", "--reason", "Refreshing (bar widget)", "status", "--cached", "-v"])
    // No environment of the widget's own: the child inherits the session's.
    compare(launch.environment, {})
    compare(bell(), null, "no watcher before an answer names its directory")
    compare(ProcessRegistry.launches.length, 1)
    compare(service.ipcTarget, Model.PLUGIN_ID)
    compare(service.home, "/home/fixture")
    readyNamed(shim)
    var watcher = bell()
    compare(watcher.command, ["inotifywait", "-m", "-q", "-e", "moved_to", "--format", "%f", doorbellDir])
    compare(watcher.environment, {})
    // Every run after the first, by itself or asked, starts the path the answer named.
    service.check()
    service.refresh()
    wait(20)
    var binaries = binariesFrom(1)
    verify(binaries.length >= 4, JSON.stringify(binaries))
    compare(binaries.filter(function(b) { return b !== shim }), [])
    compare(JSON.parse(service.stateJson()).binary, shim)
  }

  // The `binary` setting runs before any path an answer names, and its answers name
  // nothing the widget keeps.
  function test_the_binary_setting_runs_before_the_path_an_answer_names() {
    readyNamed(shim)
    var from = ProcessRegistry.launches.length
    service.applySettings({ "binary": "/opt/omaddons-dev/omaddons" })
    answer(lastRun("status"), statusEnvelope(0, {}, widgetInfo("/opt/omaddons-dev/omaddons")))
    compare(binariesFrom(from, "status"), ["/opt/omaddons-dev/omaddons"])
    from = ProcessRegistry.launches.length
    service.applySettings({ "binary": "" })
    compare(binariesFrom(from, "status"), [shim])
  }

  // omad-widget-plugin-3bcbh.3: no omaddons on PATH and no setting: the one process is
  // the failed probe, and the card says how to install omaddons, with Copy.
  function test_no_omaddons_on_path_shows_how_to_install_it_and_runs_nothing_else() {
    make({ "retryDelaysMs": [60000] }, ["omaddons"])
    tryVerify(function() { return service.phase === "missing" }, 500, "the probe found no omaddons")
    compare(ProcessRegistry.launches.map(function(l) { return l.command[0] }), ["omaddons"])
    compare([ProcessRegistry.detached.length, Quickshell.detachedCommands.length], [0, 0])
    compare([service.phaseCard.kind, service.phaseCard.actions], ["missing", ["retry", "copy_command"]])
    compare(service.phaseCard.sentence,
      "The panel runs omaddons from your PATH and found none there. Install it with mise use -g github:a44-io/omaddons, then press Retry.")
    wait(50)
    compare(ProcessRegistry.launches.length, 1, "nothing else ran")
  }

  // A named path that no longer starts (mise moved its link) goes back to PATH once, at
  // once, with no missing card; PATH answering recovers, and only PATH missing too is
  // the missing card.
  function test_a_named_path_that_fails_to_start_goes_back_to_path_once_and_recovers() {
    readyNamed(shim)
    var from = ProcessRegistry.launches.length
    ProcessRegistry.missingPrograms = [shim]
    service.refresh()
    tryVerify(function() { return binariesFrom(from, "status").length === 2 }, 500, "a status through PATH")
    compare(binariesFrom(from, "status"), [shim, "omaddons"])
    compare([service.phase, service.phaseCard, service.binary], ["ok", null, "omaddons"])
    // PATH answers and names the path that failed: the runs stay on PATH.
    answer(lastRun("status"), statusEnvelope(0, {}, widgetInfo(shim)))
    compare([service.phase, service.binary], ["ok", "omaddons"])
    from = ProcessRegistry.launches.length
    service.refresh()
    answer(lastRun("status"), statusEnvelope(0, {}, widgetInfo(shim)))
    compare(binariesFrom(from, "status"), ["omaddons"])
    // Once: PATH missing as well is the missing card, retried through PATH.
    ProcessRegistry.missingPrograms = [shim, "omaddons"]
    service.refresh()
    tryVerify(function() { return service.phase === "missing" }, 500, "the missing card")
    compare(service.phaseCard.kind, "missing")
  }

  // omad-widget-plugin-3bcbh.3: an answer naming another doorbell directory stops the
  // watcher and starts it on the new one; the same directory again moves nothing.
  function test_another_doorbell_directory_moves_the_watcher() {
    ready(0)
    compare(bells().length, 1)
    var watcher = bell().process
    var other = "/home/fixture/.cache-elsewhere/omaddons"
    service.refresh()
    answer(lastRun("status"), statusEnvelope(0, {}, widgetInfo(null, other)))
    compare(watcher.signals, [15])
    tryVerify(function() { return bells().length === 2 }, 500, "the watcher started again")
    compare(bells()[1].command, ["inotifywait", "-m", "-q", "-e", "moved_to", "--format", "%f", other])
    verify(watcher.running)
    // It rings as before.
    var before = runs("status").length
    watcher.emitStdout("doorbell.json")
    wait(50)
    compare(runs("status").length, before + 1)
    answer(lastRun("status"), statusEnvelope(0, {}, widgetInfo(null, other)))
    // An answer naming none (no Omarchy config directory) keeps it too.
    service.refresh()
    answer(lastRun("status"), statusEnvelope(0, {}, null))
    wait(20)
    compare([bells().length, watcher.signals], [2, [15]])
  }

  function test_a_doorbell_burst_is_one_status() {
    ready(0)
    var before = runs("status").length
    for (var i = 0; i < 5; i++) bell().process.emitStdout("doorbell.json")
    bell().process.emitStdout("discovery.json")
    wait(50)
    compare(runs("status").length, before + 1)
    bell().process.emitStdout("discovery.json")
    wait(50)
    compare(runs("status").length, before + 1)
  }

  function test_a_missing_directory_retries_the_watcher() {
    make({ "bellMissingRetryMs": 30, "bellRetryMs": 30 })
    answer(lastRun("status"), statusEnvelope(0))
    var first = bell()
    first.process.exit(1, 0)
    wait(80)
    var watchers = 0
    for (var i = 0; i < ProcessRegistry.launches.length; i++) if (ProcessRegistry.launches[i].command[0] === "inotifywait") watchers++
    verify(watchers >= 2, "the watcher started again")
  }

  function test_a_missing_binary_is_phase_missing() {
    ready(0)
    ProcessRegistry.missingBinary = true
    service.refresh()
    wait(20)
    compare(service.phase, "missing")
    verify(service.bar.dimmed)
  }

  function test_a_malformed_status_is_unreachable_with_the_stderr_tail() {
    var launch = lastRun("status")
    launch.process.emitStderr("thread 'main' panicked at src/main.rs:1")
    launch.process.finish(101, "")
    compare(service.phase, "unreachable")
    verify(service.unreachableText.indexOf("panicked") !== -1)
    compare(service.outcomes.status, "malformed")
    // Its card, in words; the output only in the details, with what ran and its exit.
    compare([service.phaseCard.kind, service.phaseCard.title, service.phaseCard.actions], ["malformed", "omaddons didn't answer", ["retry", "copy_details"]])
    var details = service.phaseCard.details.split("\n")
    compare(details[1].slice(0, 30), "Command: omaddons --json --act")
    verify(details.indexOf("Ended: an answer the panel can't read, exit code 101") !== -1, service.phaseCard.details)
    verify(details.indexOf("  thread 'main' panicked at src/main.rs:1") !== -1, service.phaseCard.details)
    compare(JSON.parse(service.stateJson()).cards, ["malformed"])
  }

  // 1n2p.34: a missing or silent binary is asked again by itself, sooner first, panel
  // closed; an answer stops the retries.
  function test_a_missing_or_silent_binary_is_retried_with_backoff_until_it_answers() {
    make({ "retryDelaysMs": [60, 120, 180] })
    ready(0)
    ProcessRegistry.missingBinary = true
    service.refresh()
    wait(20)
    compare(service.phase, "missing")
    compare([service.phaseCard.kind, service.phaseCard.actions], ["missing", ["retry", "copy_command"]])
    compare(JSON.parse(service.stateJson()).cards, ["missing"])
    var before = runs("status").length
    tryVerify(function() { return runs("status").length === before + 1 }, 400, "the first retry after 60 ms")
    tryVerify(function() { return runs("status").length === before + 2 }, 600, "the second after 120 ms more")
    // The second retry found it missing too: the third is scheduled.
    compare(service.retryStep, 3)
    // It answers again: the next retry finds it, and the retries stop.
    ProcessRegistry.missingBinary = false
    tryVerify(function() { return runs("status").length === before + 3 }, 800, "the third after 180 ms more")
    answer(lastRun("status"), statusEnvelope(0))
    compare([service.phase, service.phaseCard, service.retryStep], ["ok", null, 0])
    var answered = runs("status").length
    wait(400)
    compare(runs("status").length, answered, "no retry once it answered")
  }

  // 1n2p.34: a child that ignores SIGTERM and never reports its end after SIGKILL is let
  // go one grace later; the lane is free again and the panel says what happened.
  function test_a_child_that_never_ends_is_let_go_and_its_lane_freed() {
    make({ "localDeadlineMs": 60, "killGraceMs": 300 })
    var launch = lastRun("status")
    var child = launch.process
    child.ignoreTerm = true
    child.ignoreKill = true
    // SIGTERM at the deadline, SIGKILL a grace later; the lane still holds the child.
    tryVerify(function() { return child.signals.length === 2 }, 2000, "SIGTERM, then SIGKILL")
    compare(child.signals, [15, 9])
    verify(service.outcomes.status !== "stuck", "one more grace before the child is let go")
    tryVerify(function() { return service.outcomes.status === "stuck" }, 1000, "the watchdog lets the child go")
    compare(service.lastError.code, "stuck")
    verify(service.lastError.message.indexOf("omaddons stopped answering during ") === 0, service.lastError.message)
    verify(service.lastError.details.indexOf("Ended: still running after SIGKILL, let go, no exit code") !== -1, service.lastError.details)
    compare([service.phase, service.phaseCard.kind], ["unreachable", "stuck"])
    compare(JSON.parse(service.stateJson()).cards, ["stuck"])
    // The lane runs the next request, and its answer takes the card away.
    service.refresh()
    var next = lastRun("status")
    verify(next !== launch, "a new status ran: " + launchLog())
    answer(next, statusEnvelope(0))
    compare([service.phase, service.lastError, service.phaseCard], ["ok", null, null])
  }

  // 1n2p.34: an interrupted change is announced from `status` alone, and nothing the
  // widget runs by itself finishes it: the silent checkpoint (`backup create`, which
  // recovers first) waits until a status reports the change settled.
  function test_an_interrupted_change_is_announced_and_no_checkpoint_recovers_it() {
    var env = JSON.parse(statusEnvelope(0))
    env.data.journal = { "pending": 1, "in_progress": false }
    env.data.targets[0].attention = ["journal_pending"]
    answer(lastRun("status"), JSON.stringify(env))
    compare(service.phase, "ok")
    compare(service.interrupted.title, "A change on retail was interrupted")
    compare(runs("backup").length, 0, "no checkpoint ran: " + launchLog())
    compare(JSON.parse(service.stateJson()).cards, ["interrupted"])
    compare(service.heldCheckpoints, ["retail"])
    // Still interrupted at the next status: still held, still nothing run.
    service.refresh()
    answer(lastRun("status"), JSON.stringify(env))
    compare([runs("backup").length, service.heldCheckpoints], [0, ["retail"]])
    // Settled (the player repaired it, or another process is committing it now, which
    // is no interrupted change): the held checkpoint runs, once.
    env.data.journal.in_progress = true
    service.refresh()
    answer(lastRun("status"), JSON.stringify(env))
    compare(service.interrupted, null)
    var auto = lastRun("backup")
    verify(auto !== null, "the held checkpoint runs: " + launchLog())
    compare(words(auto.command), ["backup", "create", "--auto", "-t", "retail"])
    compare([runs("backup").length, service.heldCheckpoints], [1, []])
  }

  // A failed status says why (here a broken config.toml), never "no clients found";
  // the next status that answers takes the card away.
  function test_a_failed_status_shows_its_error_until_one_answers() {
    answer(lastRun("status"), failure("status", "state_corrupt", "config.toml does not parse"))
    compare(service.phase, "ok")
    compare(service.summary, null)
    verify(service.lastError !== null)
    compare(service.lastError.message, "config.toml does not parse")
    service.refresh()
    answer(lastRun("status"), statusEnvelope(0))
    compare(service.lastError, null)
  }

  // Issues reads nothing of its own: its Try again, after a status that failed, asks the
  // cached status again at once, and the answer replaces the failed state.
  function test_try_again_on_issues_reads_status_again() {
    answer(lastRun("status"), failure("status", "state_corrupt", "config.toml does not parse"))
    compare(service.outcomes.status, "failed")
    var before = runs("status").length
    verify(service.readAgain("issues"))
    compare(runs("status").length, before + 1)
    compare(words(lastRun("status").command), ["status", "--cached", "-v"])
    answer(lastRun("status"), statusEnvelope(0))
    compare(service.outcomes.status, "ok")
    verify(service.summary !== null)
  }

  function test_an_oversized_stdout_is_discarded() {
    var launch = lastRun("status")
    launch.process.finish(0, "x".repeat(Model.WIDGET_OUTPUT_MAX_BYTES + 1))
    compare(service.outcomes.status, "oversized")
    compare(service.phase, "unreachable")
  }

  // Quickshell reports `running` false after `exited`, by which time the lane may have
  // started its next request (seen live, not in the mock's own order).
  function test_a_finished_process_reporting_late_never_ends_the_next_request() {
    ready(0)
    service.readList()
    var list = lastRun("list").process
    service.refresh()
    list.finish(0, envelope("list", { "targets": [] }), "streamFirst")
    var status = lastRun("status").process
    verify(status.running)
    list.runningChanged()
    list.exited(0, 0)
    list.stdout.streamFinished()
    compare(service.phase, "ok")
    verify(status.running)
    status.finish(0, statusEnvelope(7))
    compare(service.bar.badge, 7)
  }

  function test_completion_waits_for_exit_and_stream_in_either_order() {
    var spy = Qt.createQmlObject('import QtTest; SignalSpy { signalName: "requestFinished" }', testCase)
    spy.target = service
    answer(lastRun("status"), statusEnvelope(1), "streamFirst")
    compare(spy.count, 1)
    service.refresh()
    answer(lastRun("status"), statusEnvelope(2))
    compare(spy.count, 2)
    compare(service.bar.badge, 2)
    // A stream that never ends (a child holding the pipe) completes after the grace.
    service.refresh()
    lastRun("status").process.exit(0, 0)
    compare(spy.count, 2)
    wait(120)
    compare(spy.count, 3)
    spy.destroy()
  }

  // ---- the contract gate (omad-widget-plugin-3bcbh.4)

  // An answer in a contract older than the panel needs: read-only, every change refused
  // or dropped, and the card shows how to upgrade omaddons; nothing runs it.
  function test_an_older_contract_makes_the_widget_read_only() {
    service.templates = Object.assign({}, Model.COMMANDS, fixtureTemplates)
    ready(2)
    compare(service.run("remove", { "target": "retail", "addon": "Baz" }, "Remove"), "")
    answer(lastRun("remove"), removePreview("v1"))
    verify(service.confirm !== null)
    compare(service.run("update_all", {}, "Update all"), "")
    compare(service.run("update_target", { "target": "retail" }, "Update retail"), "")
    compare(service.queuedAction, "Update retail")
    service.refresh()
    answer(lastRun("status"), statusEnvelope(2, { "schema_version": "1.1" }))
    compare(service.phase, "incompatible")
    compare(service.incompatibleText, "omaddons is older than this panel needs")
    compare([service.phaseCard.kind, service.phaseCard.actions, service.phaseCard.command],
      ["too_old", ["retry", "copy_command"], "mise upgrade github:a44-io/omaddons"])
    compare(service.confirm, null)
    compare(service.queues.mutation.length, 0)
    compare(service.queuedAction, "")
    // The bar turns broken: dimmed, the warning mark, no badge (1n2p.16).
    compare([service.bar.state, service.bar.dimmed, service.bar.mark, service.bar.badge], ["broken", true, "broken", 0])
    // Its tooltip says which of the two is behind, in the card's words (omad-8c50i.29).
    compare(service.bar.tooltip, ["omaddons is older than this panel needs", "Left: open to see what to do"])
    verify(service.run("update_all", {}, "Update all") !== "")
    verify(service.confirmYes() !== "")
    // Retry stays; the change already running finishes.
    verify(service.refresh())
    lastRun("update").process.finish(0, envelope("update", { "targets": [], "summary": {} }))
    compare(runs("update").length, 1)
    compare([ProcessRegistry.detached.length, typeof service.reinstallWidget], [0, "undefined"])
    // omaddons upgraded: an answer in the contract takes the card away.
    answer(lastRun("status"), statusEnvelope(2))
    compare([service.phase, service.phaseCard], ["ok", null])
  }

  // An answer in a later major: the panel is the older one, and the card shows Omarchy's
  // plugin update; an answer from any omaddons version in a contract it reads is the
  // widget's, so another version upgraded under it changes nothing.
  function test_a_later_major_asks_for_the_panel_update_and_any_version_in_the_contract_is_read() {
    ready(0)
    service.refresh()
    answer(lastRun("status"), statusEnvelope(0, { "tool_version": "9.9.9", "schema_version": "1.9" }))
    compare(service.phase, "ok")
    service.refresh()
    answer(lastRun("status"), statusEnvelope(0, { "tool_version": "10.0.0", "schema_version": "2.0" }))
    compare(service.phase, "incompatible")
    compare([service.phaseCard.kind, service.phaseCard.command], ["too_new", "omarchy plugin update " + Model.PLUGIN_ID])
    compare(service.incompatibleText, "This panel is older than omaddons")
    compare(service.bar.tooltip[0], "This panel is older than omaddons")
    var state = JSON.parse(service.stateJson())
    compare([state.toolVersion, state.contractVersion, state.contractMin], ["10.0.0", "2.0", Model.CONTRACT_MIN])
    compare(state.cards, ["too_new"])
    // Nothing reinstalls or updates the panel: no detached start, no Omarchy command.
    compare(ProcessRegistry.detached.length, 0)
    compare(Quickshell.detachedCommands.filter(function(c) { return c.join(" ").indexOf("omarchy") !== -1 && c[0] !== "omarchy-notification-send" }), [])
  }

  // The manifest's `omaddons.contract_min` raises the minimum the shell hands the service.
  function test_the_manifest_minimum_raises_the_contract_the_panel_needs() {
    make({ "manifest": { "id": Model.PLUGIN_ID, "version": "0.3.0", "omaddons": { "contract_min": "1.5" } } })
    compare(service.contractMin, "1.5")
    answer(lastRun("status"), statusEnvelope(0, { "schema_version": "1.4" }))
    compare([service.phase, service.phaseCard.kind], ["incompatible", "too_old"])
    verify(service.phaseCard.sentence.indexOf("this panel reads 1.5 or later") !== -1, service.phaseCard.sentence)
    compare(JSON.parse(service.stateJson()).widgetVersion, "0.3.0")
    // A manifest asking for less than the code needs is ignored.
    make({ "manifest": { "id": Model.PLUGIN_ID, "version": "0.3.0", "omaddons": { "contract_min": "1.0" } } })
    compare(service.contractMin, Model.CONTRACT_MIN)
    answer(lastRun("status"), statusEnvelope(0, { "schema_version": "1.1" }))
    compare(service.phaseCard.kind, "too_old")
  }

  function test_a_confirmation_from_another_context_never_runs() {
    ready(0)
    service.run("remove", { "target": "retail", "addon": "Baz" }, "Remove")
    answer(lastRun("remove"), removePreview("v1"))
    verify(service.confirm !== null)
    // A new binary is a new context; the confirmation was made in the old one.
    service.applySettings({ "binary": "/opt/other/omaddons" })
    compare(service.contextGeneration, 1)
    answer(lastRun("status"), statusEnvelope(0))
    // The new binary's catch-up checkpoint (F8) holds the lane until it is done.
    answer(lastRun("backup"), envelope("backup create", { "targets": [] }))
    compare(service.confirmYes(), "")
    wait(20)
    compare(runs("remove").length, 1)
    compare(runs("apply").length, 0, "the old context's plan never runs: " + launchLog())
    verify(service.lastError !== null && service.lastError.code === "incompatible")
  }

  // An answer the binary before a change of the setting gives late, in a contract this
  // panel does not read, says nothing about the one it runs now (omad-gkjje): the phase,
  // the open sheet and the bar stay; the same answer from this binary still counts.
  function test_a_late_incompatible_answer_from_the_binary_before_changes_nothing() {
    service.templates = Object.assign({}, Model.COMMANDS, fixtureTemplates)
    ready(0)
    var older = function() {
      return JSON.stringify({ "ok": true, "schema_version": "1.1", "tool_version": "0.1.0", "command": "outdated",
        "exit_code": 0, "partial": false, "warnings": [], "commands": [], "data": { "targets": [], "summary": {} } })
    }
    // A check with the old binary, still asking the sources.
    verify(service.check())
    var old = lastRun("outdated")
    // The panel is pointed at another omaddons, which answers.
    service.applySettings({ "binary": "/opt/other/omaddons" })
    answer(lastRun("status"), statusEnvelope(0))
    answer(lastRun("backup"), envelope("backup create", { "targets": [] }))
    answer(lastRun("status"), statusEnvelope(0))
    compare(service.phase, "ok")
    compare(service.run("remove", { "target": "retail", "addon": "Baz" }, "Remove"), "")
    answer(lastRun("remove"), removePreview("v1"))
    verify(service.confirm !== null)
    answer(old, older())
    compare([service.phase, service.phaseCard, service.bar.state !== "broken"], ["ok", null, true],
      "an answer from the binary before says nothing about this one")
    verify(service.confirm !== null, "the sheet stays")
    // This binary's own answer in that contract is the panel's to act on.
    verify(service.check())
    answer(lastRun("outdated"), older())
    compare([service.phase, service.phaseCard.kind, service.confirm], ["incompatible", "too_old", null])
  }

  // ---- confirmations (M3-D9, M3-D46, M4-D28)

  // RG-61: an error page's Go back, the envelope's argv as given: its dry run first, the
  // plan sheet in a rollback's words, then Yes applies that preview's plan.
  readonly property var rollbackArgv: ["omaddons", "skip", "Foo", "--back", "--tx", "01M8Q2VA00000000000000000A", "-t", "retail"]

  function test_go_back_previews_then_applies_its_plan_through_the_sheet() {
    ready(0)
    compare(service.runCliArgv(rollbackArgv, "Go back"), "")
    var preview = lastRun("skip")
    verify(preview !== null && preview.command.indexOf("--dry-run") !== -1, "its dry run first: " + launchLog())
    compare(runs("apply").length, 0, "nothing applied before Yes")
    answer(preview, planPreview("skip", [planItem({ "from_version": "v2", "to_version": "v1", "release_id": "gh:o/foo@v1" })],
      { "routine": false, "reasons": ["destructive"] },
      { "targets": [{ "target": { "id": "retail", "key": "01M8Q2RRRRRRRRRRRRRRRRRRRR" }, "kind": "update",
        "skips_marked": [{ "addon": "Foo", "version": "v2", "release": { "source": "gh:o/foo", "tag": "v2" } }] }] },
      { "destructive": true }))
    compare(sheetLines(), ["Take Foo back on retail?",
      "This takes Foo on retail from v2 back to v1, with the files that were installed before. Updates then pass over v2."])
    compare(service.confirm.sheet.confirmLabel, "Go back")
    compare(service.confirmYes(), "")
    var applied = lastRun("apply")
    verify(applied !== null, "Yes applies the preview's plan: " + launchLog())
    compare(words(applied.command), ["apply", planId])
  }

  // RG-61: a Go back whose addon moved on is `plan_stale` at its preview: the envelope's own
  // words, the errors read again, and nothing tried again.
  function test_a_stale_go_back_says_why_reads_the_errors_again_and_is_not_retried() {
    ready(0)
    var reads = runs("errors").length
    compare(service.runCliArgv(rollbackArgv, "Go back"), "")
    var preview = lastRun("skip")
    var why = "Foo is at v3, not at v2, the release that update installed"
    answer(preview, failure("skip", "plan_stale", why, { "changed": ["targets"] }))
    compare(service.lastError.message, why)
    compare(service.confirm, null)
    verify(runs("errors").length > reads, "the errors are read again: " + launchLog())
    compare(runs("skip").length, 1, "never tried again: " + launchLog())
    compare(runs("apply").length, 0)
  }

  function test_a_confirmed_removal_runs_its_previews_plan_and_a_stale_one_previews_again() {
    ready(0)
    compare(service.run("remove", { "target": "retail", "addon": "Baz" }, "Remove Baz"), "")
    var preview = lastRun("remove")
    verify(preview.command.indexOf("--dry-run") !== -1)
    verify(preview.command.indexOf("--if-match") === -1)
    compare(service.action.message, "Checking what it would do…")
    answer(preview, removePreview("v1"))
    compare(sheetLines(), ["Remove Baz from retail?", "This removes Baz v1 and its folder from retail. Undo brings it back.",
      "Details:", "Removes the folder Baz. Undo brings it back."])
    compare([service.confirm.sheet.confirmLabel, service.confirm.sheet.destructive], ["Remove Baz", true])
    compare(runs("apply").length, 0, "a removal asks first: " + launchLog())
    compare(service.confirmYes(), "")
    var real = lastRun("apply")
    verify(real !== null, "Yes applies the preview's plan: " + launchLog())
    compare(words(real.command), ["apply", planId], "the apply of the confirmed preview")
    compare(real.command.slice(6, 8), ["--progress", "json"])
    verify(real.command.indexOf("--dry-run") === -1)
    verify(real.command.indexOf("--if-match") === -1)
    answer(real, failure("apply", "plan_stale", "plan " + planId + " is no longer what its preview showed", { "changed": ["selection"] }))
    var again = lastRun("remove")
    verify(again !== preview, "the stale plan previews again: " + launchLog())
    verify(again.command.indexOf("--dry-run") !== -1)
    answer(again, removePreview("v2"))
    var banner = "Changed since you looked: a newer version came out, or the change is different now. Nothing ran; here is what would happen now."
    compare(service.confirm.stale, banner)
    compare(sheetLines().slice(0, 3), ["Remove Baz from retail?", banner, "This removes Baz v2 and its folder from retail. Undo brings it back."])
    compare(runs("remove").length, 2, launchLog())
    compare(runs("apply").length, 1, "apply never runs twice for one preview: " + launchLog())
  }

  // ---- the plan runner (M4-D28)

  function test_a_match_preview_runs_under_the_network_deadline_and_apply_under_none() {
    make({ "networkDeadlineMs": 400 })
    ready(0)
    var silent = previewFoo()
    tryVerify(function() { return service.outcomes.update_addon === "timeout" }, 1500, "a silent match preview times out")
    verify(String(service.lastError.message).slice(-7) === "timeout", service.lastError.message)
    compare(runs("apply").length, 0)
    // Progress keeps a preview alive past its deadline.
    // A preview started right after the timeout runs on (the timed-out child's kill timer
    // never reaches it).
    var busy = previewFoo()
    verify(busy !== silent)
    for (var i = 0; i < 4; i++) {
      wait(200)
      busy.process.emitStderr(JSON.stringify({ "event": "progress", "phase": "fetch", "message": "gh:o/foo", "current": i, "total": 4 }))
    }
    compare(busy.process.signals, [], "a preview with progress outlives 600 ms")
    answer(busy, planPreview("update", [planItem()]))
    var apply = lastRun("apply")
    verify(apply !== null, "the routine preview's apply: " + launchLog())
    // An apply is never killed for time.
    wait(600)
    compare(apply.process.signals, [], "an apply runs under no deadline")
    answer(apply, applyEnvelope("update", { "targets": [], "summary": {} }))
  }

  function test_a_planned_apply_goes_first_and_replaces_no_queued_change() {
    ready(0)
    var preview = previewFoo()
    compare(service.run("update_target", { "target": "era" }, "Update era", []), "")
    compare(service.queuedAction, "Update era")
    answer(preview, planPreview("update", [planItem()]))
    var apply = lastRun("apply")
    verify(apply !== null, "the apply goes first: " + launchLog())
    compare(words(ProcessRegistry.launches[ProcessRegistry.launches.length - 1].command), ["apply", planId], launchLog())
    compare(service.queues.mutation.length, 1, "the queued change stays")
    compare(service.queues.mutation[0].label, "Update era")
    answer(apply, applyEnvelope("update", { "targets": [], "summary": {} }))
    var next = lastRun("update")
    verify(next !== preview, "the queued preview starts: " + launchLog())
    compare(words(next.command), ["update", "-t", "era"])
    verify(next.command.indexOf("--dry-run") !== -1)
  }

  function test_an_apply_offer_for_another_plan_runs_nothing() {
    ready(0)
    answer(previewFoo(), planPreview("update", [planItem()], null, null, { "offerId": "01M8Q2YYYYYYYYYYYYYYYYYYYY" }))
    compare(runs("apply").length, 0, launchLog())
    compare(service.confirm, null)
    compare(service.lastError.message, Model.copy("decision.no_offer"))
    compare(service.lastError.code, "not_previewed")
  }

  function test_a_preview_without_an_approval_runs_nothing() {
    ready(0)
    answer(previewFoo(), envelope("update", { "dry_run": true, "plan_id": planId, "plan_expires_at": "2100-01-02T00:00:00Z" },
      { "commands": [{ "action": "apply", "command": "omaddons apply " + planId, "argv": ["omaddons", "apply", planId], "destructive": false }] }))
    compare(runs("apply").length, 0, launchLog())
    compare(service.lastError.message, Model.copy("decision.unknown"))
  }

  function test_a_full_plan_store_runs_nothing_and_says_so() {
    ready(0)
    var full = JSON.parse(planPreview("update", [planItem()], null, { "plan_id": null, "plan_expires_at": null }))
    full.commands = []
    full.warnings = [{ "code": "plan_not_stored", "message": "the plan store is full", "fix": "previews are kept again as plans expire", "fix_argv": null }]
    answer(previewFoo(), JSON.stringify(full))
    compare(runs("apply").length, 0, launchLog())
    compare(service.lastError.message, Model.copy("decision.not_kept"))
    compare(service.lastError.fixText, "previews are kept again as plans expire")
  }

  function test_a_no_op_preview_refreshes_and_runs_nothing() {
    ready(0)
    var statuses = runs("status").length
    answer(previewFoo(), noopPreview("update"))
    compare(runs("apply").length, 0, launchLog())
    compare(service.confirm, null)
    // Nothing to do says nothing (omad-vqkd).
    compare(service.lastResult, null)
    compare(runs("status").length, statuses + 1, "the view is refreshed")
  }

  function test_a_matching_preview_that_adds_a_dependency_asks_first() {
    ready(0)
    var lib = planItem({ "addon": "LibFoo", "op": "install", "from_version": null, "to_version": "1.0", "release_id": "gh:o/libfoo@1.0", "asset": "LibFoo.zip" })
    answer(previewFoo(), planPreview("update", [planItem(), lib],
      { "routine": false, "reasons": ["dependency_added"], "scope": scope({ "dependencies_added": ["LibFoo"] }) }))
    compare(runs("apply").length, 0, "a plan that does more asks first: " + launchLog())
    compare(service.confirm.heading, "")
    compare(sheetLines(), ["Update Foo on retail?", "This updates Foo on retail from v1 to v2.", "Also installs LibFoo 1.0, which Foo needs."])
    compare(service.confirm.sheet.confirmLabel, "Update Foo")
    compare(service.confirmYes(), "")
    compare(words(lastRun("apply").command), ["apply", planId], "Yes applies the plan")
  }

  function test_a_moved_release_asks_first_saying_what_changed() {
    ready(0)
    answer(previewFoo(), planPreview("update", [planItem({ "to_version": "v3", "release_id": "gh:o/foo@v3", "asset": "Foo-v3.zip" })]))
    compare(runs("apply").length, 0, launchLog())
    compare(service.confirm.heading, "Changed since you looked: Foo v3 is now the newest")
    compare(sheetLines(), ["Update Foo on retail?", "Changed since you looked: Foo v3 is now the newest", "This updates Foo on retail from v1 to v3."])
  }

  function test_a_stale_apply_previews_again_and_never_applies_again() {
    ready(0)
    answer(previewFoo(), planPreview("update", [planItem()]))
    var apply = lastRun("apply")
    answer(apply, failure("apply", "plan_stale", "plan " + planId + " expired", { "reason": "expired" }))
    var again = lastRun("update")
    verify(again.command.indexOf("--dry-run") !== -1, "the update is previewed again: " + launchLog())
    // Previewed again after a refused plan: even a routine match asks first.
    answer(again, planPreview("update", [planItem()]))
    compare(runs("apply").length, 1, launchLog())
    var banner = "Changed since you looked: that was more than a day ago. Nothing ran; here is what would happen now."
    compare(service.confirm.stale, banner)
    compare(sheetLines(), ["Update Foo on retail?", banner, "This updates Foo on retail from v1 to v2."])
  }

  function test_a_stale_client_in_an_applied_plan_previews_again() {
    ready(0)
    answer(previewFoo(), planPreview("update", [planItem()]))
    answer(lastRun("apply"), applyEnvelope("update", { "targets": [], "summary": {} },
      [{ "target": "retail", "key": "01M8Q2RRRRRRRRRRRRRRRRRRRR", "status": "stale", "tx": null, "error_code": "plan_stale" }], { "partial": true }))
    compare(runs("update").length, 2, "the update is previewed again: " + launchLog())
  }

  function test_locked_apply_shows_the_error_and_does_not_preview_again() {
    ready(0)
    answer(previewFoo(), planPreview("update", [planItem()]))
    var locked = JSON.parse(failure("apply", "locked", "another apply holds plan " + planId, { "lease": planId }))
    locked.exit_code = 5
    lastRun("apply").process.finish(5, JSON.stringify(locked))
    compare(service.lastError.code, "locked")
    compare(runs("update").length, 1, "no preview again: " + launchLog())
    compare(service.confirm, null)
  }

  // `targets rm` binds (omad-launch-week-fixes-bmcx.2): Yes forgets exactly the client its
  // preview named, by the preview's token, and stores no plan.
  function test_targets_rm_binds_to_its_preview() {
    ready(0)
    var token = "pc1:" + "4".repeat(64)
    compare(service.runCliArgv(["omaddons", "targets", "rm", "retail"], "Forget retail"), "")
    var preview = lastRun("targets")
    verify(preview.command.indexOf("--dry-run") !== -1)
    answer(preview, envelope("targets rm", { "id": "retail", "managed_addons": 0, "was_default": false, "dry_run": true, "precondition": token }))
    compare(sheetLines(), ["Forget retail?", "This takes retail off omaddons' list of clients. Nothing in its folder is touched."])
    compare([service.confirm.sheet.confirmLabel, service.confirm.sheet.destructive], ["Forget retail", true])
    compare(service.confirmYes(), "")
    var real = lastRun("targets")
    verify(real !== preview)
    compare(words(real.command), ["targets", "rm", "retail"])
    verify(real.command.indexOf("--dry-run") === -1)
    compare(real.command[real.command.indexOf("--if-match") + 1], token)
    compare(runs("apply").length, 0)
  }

  function test_a_dismissal_keeps_its_read_bound_token() {
    ready(0)
    // A status that names the client, as the binary's does.
    service.refresh()
    var named = JSON.parse(statusEnvelope(0))
    named.data.targets[0].display_name = "Retail"
    answer(lastRun("status"), JSON.stringify(named))
    var token = "pc1:" + "3".repeat(64)
    compare(service.dismissErrors([{ "target": "retail", "token": token }]), "")
    var launch = lastRun("errors")
    compare(words(launch.command), ["errors", "dismiss", "-t", "retail"])
    compare(launch.command[launch.command.indexOf("--if-match") + 1], token)
    verify(launch.command.indexOf("--dry-run") === -1, "no preview")
    compare(runs("apply").length, 0)
    // In the button's words, the client by the name status gives it (omad-8c50i.23): the
    // activity bar, a failure line and History's reason.
    compare(service.activity.label, "Marking Retail's Lua errors as seen")
    verify(launch.command.indexOf("Marking Retail's Lua errors as seen (bar widget)") !== -1, JSON.stringify(launch.command))
  }

  function test_nothing_new_to_mark_as_seen_is_said_in_words() {
    ready(0)
    compare(service.dismissErrors([]), "No new Lua errors to mark as seen")
    compare(service.retryFailure(), "Nothing to try again")
    compare(service.confirmYes(), "Nothing to confirm")
    compare(service.installEach("gh:o/foo", "Foo", ["retail"]), "Choose two clients or more")
    // What the panel itself got wrong: one sentence, never its detail.
    compare(service.run("no_such_template", {}, "x"), "That didn't work: the panel asked for something it can't run")
    compare(service.runCliArgv(["rm", "-rf", "/"], "x"), "That didn't work: the panel asked for something it can't run")
  }

  // A timed-out read's failure line names what it read in the player's words, never a
  // view's old name (omad-8c50i.23).
  function test_a_list_read_that_times_out_says_reading_your_addons() {
    make({ "localDeadlineMs": 300 })
    ready(0)
    service.readList()
    tryVerify(function() { return service.outcomes.list === "timeout" }, 2000, "the silent list read times out")
    compare(service.lastError.message, "Reading your addons didn't finish: omaddons took too long")
  }

  function test_state_reports_the_last_preview() {
    ready(0)
    answer(previewFoo(), planPreview("update", [planItem()]))
    var state = JSON.parse(service.stateJson())
    compare(state.lastPreview, { "resource": "update_addon", "decision": "direct", "planId": planId })
    compare(state.confirm, null)
    answer(lastRun("apply"), applyEnvelope("update", { "targets": [], "summary": {} }))
    answer(previewFoo(), planPreview("update", [planItem({ "to_version": "v3" })]))
    state = JSON.parse(service.stateJson())
    compare(state.lastPreview.decision, "dialog")
    // The open plan sheet: its heading and plan as before, its title, and itself as text.
    compare(state.confirm, { "heading": "Changed since you looked: Foo v3 is now the newest", "planId": planId,
      "title": "Update Foo on retail?",
      "text": "Update Foo on retail?\nChanged since you looked: Foo v3 is now the newest\nThis updates Foo on retail from v1 to v3." })
  }

  function test_a_destructive_cli_argv_previews_first() {
    ready(0)
    compare(service.runCliArgv(["omaddons", "undo", "--run", "01M5JHFF8X0FXBT1K068DQKCHG"], "Undo"), "")
    var preview = lastRun("undo")
    verify(preview.command.indexOf("--dry-run") !== -1)
    // An argv the classifier refuses (a widget flag of its own): one sentence for the
    // player, nothing run; the reason goes to the shell's log (omad-8c50i.23).
    var updates = runs("update").length
    compare(service.runCliArgv(["omaddons", "--actor", "agent", "update"], "x"), "That didn't work: the panel asked for something it can't run")
    compare(runs("update").length, updates)
    // Undo last asks first, and Yes applies the preview's plan (M4-D28).
    answer(preview, planPreview("undo", [planItem({ "op": "undo", "addon": null, "source": null, "release_id": null, "asset": null,
      "from_version": null, "to_version": null })], { "routine": false, "reasons": ["destructive"] },
      { "reverted": { "kind": "update" }, "transactions": [{ "target": { "id": "retail" } }], "folders": { "restored": ["Foo"], "removed": [] } },
      { "destructive": true }))
    // No transaction id: no History read, straight to the fallback words (omad-8c50i.65).
    compare(sheetLines(), ["Undo the update on retail?", "This puts retail back as it was before the update.",
      "Puts back the folder Foo as it was.", "Details:", "Undoes the change. Redo, in History, makes it again.", "Puts back the folder Foo as it was."])
    compare([service.confirm.sheet.confirmLabel, service.confirm.sheet.destructive], ["Undo the update", true])
    compare(runs("apply").length, 0)
    compare(service.confirmYes(), "")
    compare(words(lastRun("apply").command), ["apply", planId], "Yes applies the undo's plan: " + launchLog())
    compare(runs("undo").length, 1, "the undo runs only through its plan")
  }

  // ---- an undo's sheet waits for History (omad-8c50i.65): the undo of the real binary's
  // install of Foo (undo_sheet_fixtures) names Foo once History is read.

  // The History reads launched so far: `history` names no actor, so runs() lists none.
  function historyReads() {
    return ProcessRegistry.launches.filter(function(l) { return l.command.indexOf("history") !== -1 })
  }

  // Undo of the install of Foo, previewed and answered.
  function previewUndoInstall() {
    var run = JSON.parse(Fixtures.text("undo-install-history")).data.entries[0].run
    compare(service.runCliArgv(["omaddons", "undo", "--run", run], "Undo: Installed Foo"), "")
    var preview = lastRun("undo")
    verify(preview.command.indexOf("--dry-run") !== -1)
    answer(preview, Fixtures.text("undo-install-preview"))
  }

  function retail() {
    return Model.sheetClient(service.targets, "retail", "")
  }

  function test_an_undo_waits_for_history_and_then_names_the_addon() {
    ready(0)
    previewUndoInstall()
    var reads = historyReads()
    compare(reads.length, 1, "one History read: " + launchLog())
    compare(reads[0].command.slice(reads[0].command.indexOf("history")), ["history", "-v", "--limit", "100"])
    compare(service.confirm, null, "no sheet before History answers")
    verify(service.activities.mutation !== null && service.activities.mutation.label === "Undo: Installed Foo",
      "the activity bar keeps the undo's words: " + JSON.stringify(service.activities))
    answer(reads[0], Fixtures.text("undo-install-history"))
    compare([service.confirm.sheet.title, service.confirm.sheet.lead, service.confirm.sheet.confirmLabel],
      ["Undo installing Foo?", "This removes Foo v1 from " + retail() + ".", "Remove Foo"])
    compare(service.activities.mutation, null, "the activity ends as the sheet opens")
    compare(service.confirmYes(), "")
    compare(words(lastRun("apply").command)[0], "apply", "Yes applies the undo's plan: " + launchLog())
  }

  function test_an_undo_whose_history_read_fails_opens_with_the_fallback_words() {
    ready(0)
    var before = service.lastError
    previewUndoInstall()
    ignoreWarning(/omaddons: Reading history: failed/)
    ignoreWarning(/omaddons: the undo sheet has no History lines for \S+ \(read_failed\)/)
    historyReads()[0].process.finish(1, failure("history", "io", "x"))
    compare([service.confirm.sheet.title, service.confirm.sheet.lead, service.confirm.sheet.items.map(function(i) { return i.text }),
      service.confirm.sheet.confirmLabel], ["Undo the install on " + retail() + "?", "This puts " + retail() + " back as it was before the install.",
      ["Removes the folder Foo."], "Undo the install"])
    compare(service.lastError, before, "no failure card")
    compare(service.activities.mutation, null)
  }

  function test_an_undo_whose_history_read_times_out_opens_with_the_fallback_words() {
    ready(0)
    previewUndoInstall()
    ignoreWarning(/omaddons: Reading history: /)
    ignoreWarning(/omaddons: the undo sheet has no History lines for \S+ \(read_failed\)/)
    tryVerify(function() { return service.confirm !== null }, 5000, "the local lane's deadline releases it")
    compare(service.confirm.sheet.title, "Undo the install on " + retail() + "?")
  }

  function test_history_opened_while_the_read_is_queued_releases_the_undo() {
    ready(0)
    // A read holds the local lane, so the undo's History read waits behind it.
    verify(service.refresh())
    var status = lastRun("status")
    previewUndoInstall()
    compare(historyReads().length, 0, "queued, not started")
    // The player opens History: the view's read takes the queued one's place.
    verify(service.readHistory())
    answer(status, statusEnvelope(0))
    tryVerify(function() { return historyReads().length === 1 }, 2000)
    compare(service.confirm, null)
    answer(historyReads()[0], Fixtures.text("undo-install-history"))
    compare(service.confirm.sheet.title, "Undo installing Foo?")
    compare(historyReads().length, 1, "one read for both")
  }

  function test_a_newer_preview_drops_the_undo_waiting_for_history() {
    ready(0)
    previewUndoInstall()
    service.run("remove", { "target": "retail", "addon": "Baz" }, "Remove")
    answer(lastRun("remove"), removePreview("v1"))
    verify(service.confirm !== null && service.confirm.sheet.title.indexOf("Remove Baz") === 0, JSON.stringify(service.confirm))
    answer(historyReads()[0], Fixtures.text("undo-install-history"))
    verify(service.confirm.sheet.title.indexOf("Remove Baz") === 0, "only the newer sheet: " + service.confirm.sheet.title)
    compare(service.undoHeld, null)
  }

  function test_a_new_binary_drops_the_undo_waiting_for_history() {
    ready(0)
    previewUndoInstall()
    service.applySettings({ "binary": "/opt/other/omaddons" })
    compare([service.contextGeneration, service.undoHeld], [1, null])
    compare(service.activities.mutation, null)
    answer(historyReads()[0], Fixtures.text("undo-install-history"))
    compare(service.confirm, null, "no sheet opens")
  }

  function test_an_undo_history_already_holds_reads_nothing_more() {
    ready(0)
    service.history = Model.reduceHistory(JSON.parse(Fixtures.text("undo-install-history")))
    previewUndoInstall()
    compare(historyReads().length, 0, "no History read")
    compare([service.confirm.sheet.title, service.confirm.sheet.confirmLabel], ["Undo installing Foo?", "Remove Foo"])
  }

  // That install undone and redone (undo_sheet_fixtures): the redo's undo undoes the
  // install again, in its sheet and in its result line, both read from History's chain.
  function test_the_undo_of_a_redo_says_it_undoes_the_change_again() {
    ready(0)
    var history = JSON.parse(Fixtures.text("redo-chain-history"))
    service.history = Model.reduceHistory(history)
    var redo = history.data.entries.filter(function(e) { return e.kind === "undo" })[0].run
    compare(service.runCliArgv(["omaddons", "undo", "--run", redo], "Undo: Redid the install"), "")
    answer(lastRun("undo"), Fixtures.text("undo-redo-preview"))
    compare(historyReads().length, 0, "History already holds the chain")
    compare([service.confirm.sheet.title, service.confirm.sheet.lead, service.confirm.sheet.confirmLabel],
      ["Undo installing Foo?", "This removes Foo v1 from " + retail() + ".", "Remove Foo"])
    compare(service.confirmYes(), "")
    answer(lastRun("apply"), Fixtures.text("undo-redo-applied"))
    compare(service.lastResult.line, "Undid the install on " + retail())
  }

  // ---- the doctor's repairs (G2, M4-D44): a bound preview of `doctor fix --only`, Yes
  // the same argv bound to its token, the undo through `undo`'s stored plan. The doctor's
  // envelope has the report's keys at the top level and no `data` (M4-D34).

  readonly property string credentialFm: "fm-secrets-credential-file-mode"
  // Under the session's config directory (the stub's HOME, its default below it).
  readonly property string credentialPath: "/home/fixture/.config/omaddons/credentials/github"
  readonly property string repairToken: "pc1:" + "a".repeat(64)
  readonly property string repairRun: "01M9RVNRVNRVNRVNRVNRVNRVNR"

  function doctorEnvelope(command, exitCode, report) {
    var e = { "ok": exitCode === 0, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": command, "exit_code": exitCode }
    for (var key in report) e[key] = report[key]
    e.warnings = []
    e.commands = []
    return JSON.stringify(e)
  }

  // One chmod of the credential (E6's ActionPlanned, its primitive flattened).
  function chmodAction(extra) {
    return merged({ "seq": 0, "fix": 0, "fm": credentialFm, "op": "chmod", "path": credentialPath, "mode": "0600",
      "pre": { "kind": "file", "mode": "0644" }, "post": { "kind": "file", "mode": "0600" }, "guards": [], "bytes": 0 }, extra)
  }

  // A `doctor fix` report: `dryRun` plans `actions`, else takes them; `state` and `exit`
  // follow the doctor's dictionary unless given.
  function fixReport(o) {
    var dryRun = o.dryRun === true
    var state = o.state || (dryRun ? "DONE_FINDINGS" : "DONE_OK")
    var exits = { "DONE_OK": 0, "DONE_FINDINGS": 1, "DONE_PARTIAL": 2, "DONE_FAILED": 3 }
    var exit = o.exit !== undefined ? o.exit : exits[state]
    var actions = o.actions || [chmodAction()]
    var report = {
      "doctor_contract_version": "1.0", "run_id": "2026-11-08T07-23-32Z__01M9RVN0000000000000000000", "run_dir": "/r",
      "state": state, "dry_run": dryRun, "tx": dryRun ? null : "01M9TX00000000000000000000",
      "summary": { "total_findings": 1, "findings_before": 1, "findings_after": dryRun ? null : (o.findingsAfter || 0),
        "actions_taken": dryRun ? null : actions.length, "actions_failed": dryRun ? null : 0, "bytes_to_back_up": 0,
        "bytes_backed_up": dryRun ? null : 0, "backups_restored": dryRun ? null : 0 },
      "findings": [], "skipped": [],
      "actions": dryRun ? null : actions.map(function(a) { return merged(a, { "ok": true }) }),
      "delegated": dryRun ? null : [],
      "actions_planned": dryRun ? actions : null,
      "delegated_planned": dryRun ? [] : null,
      "precondition": dryRun ? (o.token === undefined ? repairToken : o.token) : null,
      "undo_command": dryRun ? null : "omaddons doctor undo r", "undo_argv": dryRun ? null : ["omaddons", "doctor", "undo", "r"]
    }
    if (o.error) report.error = o.error
    return doctorEnvelope("doctor fix", exit, report)
  }

  function doctorError(code, message, details) {
    return { "code": code, "message": message, "fix": "omaddons doctor fix --only " + credentialFm + " --dry-run",
      "fix_argv": null, "alternatives": [], "retryable": false, "details": details || {} }
  }

  // A status whose last change is the repair, with its Undo (`undo --run`).
  function repairStatus() {
    return statusEnvelope(0, { "data": merged(JSON.parse(statusEnvelope(0)).data, { "last_change": {
      "run": repairRun, "kind": "repair", "at": "2026-11-08T07:23:33Z", "actor": "widget", "reason": "Repair: the token file",
      "targets": [], "changes": {}, "undo": { "command": "omaddons undo --run " + repairRun, "argv": ["omaddons", "undo", "--run", repairRun] } } }) })
  }

  // Asks for the credential repair; returns its preview's launch.
  function previewRepair() {
    compare(service.run("doctor_fix", { "fm": credentialFm }, "Repair: the token file"), "")
    var launch = lastRun("doctor")
    verify(launch !== null, "the repair's preview: " + launchLog())
    return launch
  }

  // The repair previewed and confirmed: returns the bound run's launch.
  function confirmRepair() {
    answer(previewRepair(), fixReport({ "dryRun": true }))
    verify(service.confirm !== null, "the repair asks first: " + launchLog())
    compare(service.confirmYes(), "")
    var bound = lastRun("doctor")
    verify(bound.command.indexOf("--if-match") !== -1, "Yes runs bound: " + launchLog())
    return bound
  }

  // The `--if-match` launches of `doctor fix` so far.
  function boundRepairs() {
    return runs("doctor").filter(function(l) { return l.command.indexOf("--if-match") !== -1 })
  }

  function test_a_repair_previews_then_runs_bound_to_its_token() {
    ready(0)
    var preview = previewRepair()
    compare(words(preview.command), ["doctor", "fix", "--only=" + credentialFm])
    verify(preview.command.indexOf("--dry-run") !== -1, "a dry run first")
    verify(preview.command.indexOf("--if-match") === -1, "no token yet")
    compare(JSON.parse(service.stateJson()).lanes.mutation.running, "doctor_fix", "on the mutation lane")
    compare(service.action.message, "Checking what it would repair…")
    // The dry run plans one chmod and exits 1 (findings): a dialog, never a failure.
    answer(preview, fixReport({ "dryRun": true }))
    compare(service.lastError, null, "a planning dry run is no failure")
    verify(service.confirm !== null, "the repair asks first")
    compare(sheetLines(), ["Repair: the token file?", "This makes the change below to repair it. Undo last reverts it.",
      "chmod 0600 <config>/credentials/github (was 0644)"])
    compare([service.confirm.sheet.confirmLabel, service.confirm.sheet.destructive], ["Repair", false])
    compare(boundRepairs().length, 0, "nothing ran before Yes: " + launchLog())
    compare(service.confirmYes(), "")
    var bound = lastRun("doctor")
    verify(bound !== preview)
    compare(words(bound.command), ["doctor", "fix", "--only=" + credentialFm])
    compare(bound.command[bound.command.indexOf("--if-match") + 1], repairToken)
    verify(bound.command.indexOf("--dry-run") === -1)
    compare(bound.command.slice(4, 8), ["--reason", "Repair: the token file (bar widget)", "--progress", "json"])
    compare(bound.environment, {})
    compare(runs("apply").length, 0, "a repair stores no plan")
    answer(bound, fixReport({}))
    compare(service.lastResult.line, "Repaired: chmod 0600 <config>/credentials/github (was 0644)")
    verify(service.lastResult.ok)
    verify(service.lastResult.repair === true)
    verify(service.lastResult.statusSeen === false, "its Undo waits for a status asked after it")
    compare(service.lastError, null)
    // The status the repair's change rang for: from then on its Undo may show.
    answer(lastRun("status"), repairStatus())
    verify(service.lastResult.statusSeen === true)
    compare(service.lastChange.kind, "repair")
    var undo = Model.resultUndo(service.lastResult, service.lastChange)
    compare(undo.argv, ["omaddons", "undo", "--run", repairRun])
  }

  function test_a_status_read_before_the_repair_finished_offers_no_undo() {
    ready(0)
    var bound = confirmRepair()
    // A status already running when the repair commits read the history before it.
    service.refresh()
    var early = lastRun("status")
    answer(bound, fixReport({}))
    answer(early, repairStatus())
    verify(service.lastResult.statusSeen === false, "a status asked before the result is not its proof")
    answer(lastRun("status"), repairStatus())
    verify(service.lastResult.statusSeen === true)
  }

  function test_a_stale_repair_previews_again_and_runs_once() {
    ready(0)
    var bound = confirmRepair()
    answer(bound, fixReport({ "state": "REFUSING", "exit": 4,
      "error": doctorError("plan_stale", "the repair is no longer what its preview showed", { "changed": ["observed"] }) }))
    var again = lastRun("doctor")
    verify(again !== bound, "previewed again: " + launchLog())
    verify(again.command.indexOf("--dry-run") !== -1)
    verify(again.command.indexOf("--if-match") === -1)
    answer(again, fixReport({ "dryRun": true }))
    verify(service.confirm.stale.indexOf("Changed since you looked: the files this repair checks") === 0, service.confirm.stale)
    compare(service.confirm.sheet.stale, service.confirm.stale, "the sheet's banner")
    compare(boundRepairs().length, 1, "the bound run is never launched twice: " + launchLog())
  }

  // The new preview after a stale bound run carries that run on: first in line, it takes
  // the place of no change the player queued meanwhile, which runs after it (omad-osmkt).
  function test_a_stale_repairs_new_preview_never_drops_a_change_the_player_queued() {
    service.templates = Object.assign({}, Model.COMMANDS, fixtureTemplates)
    ready(0)
    var bound = confirmRepair()
    compare(service.run("remove", { "target": "retail", "addon": "Baz" }, "Remove"), "")
    compare(service.queues.mutation.map(function(r) { return r.label }), ["Remove"])
    answer(bound, fixReport({ "state": "REFUSING", "exit": 4,
      "error": doctorError("plan_stale", "the repair is no longer what its preview showed", { "changed": ["observed"] }) }))
    var again = lastRun("doctor")
    verify(again !== bound && again.command.indexOf("--dry-run") !== -1, "previewed again, first: " + launchLog())
    compare(service.queues.mutation.map(function(r) { return r.label }), ["Remove"], "the removal still waits its turn")
    answer(again, fixReport({ "dryRun": true }))
    var remove = lastRun("remove")
    verify(remove !== null && remove.process.running, "then the removal's preview runs: " + launchLog())
  }

  function test_a_repair_with_nothing_left_refreshes_and_runs_nothing() {
    ready(0)
    var statuses = runs("status").length
    answer(previewRepair(), fixReport({ "dryRun": true, "state": "DONE_OK", "actions": [] }))
    compare(service.confirm, null)
    compare(service.lastResult, null, "nothing left to repair says nothing (omad-vqkd)")
    compare(runs("status").length, statuses + 1, "the view is refreshed")
    compare(boundRepairs().length, 0, launchLog())
    compare(JSON.parse(service.stateJson()).lastPreview.decision, "refresh")
  }

  function test_a_repair_preview_that_plans_another_failure_mode_runs_nothing() {
    ready(0)
    answer(previewRepair(), fixReport({ "dryRun": true, "actions": [chmodAction(), chmodAction({ "seq": 1, "fm": "fm-other" })] }))
    compare(service.confirm, null)
    compare(service.lastError.code, "not_previewed")
    compare(service.lastError.message, Model.copy("decision.repair.more"))
    compare(boundRepairs().length, 0, launchLog())
  }

  function test_a_repair_preview_without_a_token_runs_nothing() {
    ready(0)
    answer(previewRepair(), fixReport({ "dryRun": true, "token": null }))
    compare(service.confirm, null)
    compare(service.lastError.message, Model.copy("decision.repair.unbound"))
    compare(boundRepairs().length, 0, launchLog())
  }

  function test_a_refused_repair_preview_shows_its_error_and_fix() {
    ready(0)
    answer(previewRepair(), fixReport({ "dryRun": true, "state": "REFUSING", "exit": 4, "actions": [],
      "error": doctorError("doctor_refused", "retail is running; quit the game first", { "reason": "client_running" }) }))
    compare(service.confirm, null)
    compare(service.lastError.message, "retail is running; quit the game first")
    compare(service.lastError.code, "doctor_refused")
    compare(service.lastError.fixText, "omaddons doctor fix --only " + credentialFm + " --dry-run")
    compare(service.failedPreview.template, "doctor_fix")
    compare(JSON.parse(service.stateJson()).lastPreview.decision, "failed")
    compare(boundRepairs().length, 0)
  }

  function test_a_partial_repair_is_a_report_not_an_error() {
    ready(0)
    answer(confirmRepair(), fixReport({ "state": "DONE_PARTIAL", "findingsAfter": 1 }))
    verify(!service.lastResult.ok)
    verify(service.lastResult.partial)
    compare(service.lastResult.line, "Partly repaired (1 change); 1 finding remains")
    compare(service.lastError, null, "exit 2 is a report")
  }

  function test_a_rolled_back_repair_says_so_and_sets_no_error() {
    ready(0)
    answer(confirmRepair(), fixReport({ "state": "DONE_FAILED", "findingsAfter": 1 }))
    compare(service.lastResult.line, "The repair failed and was rolled back; nothing changed")
    verify(service.lastResult.repair === false, "nothing changed, so there is nothing to undo")
    compare(service.lastError, null, "exit 3 is a report")
  }

  function test_a_locked_repair_shows_its_error() {
    ready(0)
    var locked = JSON.parse(fixReport({ "state": "REFUSING", "exit": 5,
      "error": doctorError("locked", "another omaddons holds the lock", {}) }))
    locked.error.retryable = true
    var bound = confirmRepair()
    bound.process.finish(5, JSON.stringify(locked))
    compare(service.lastError.code, "locked")
    compare(service.lastError.message, "another omaddons holds the lock")
    compare(boundRepairs().length, 1, "nothing re-runs by itself: " + launchLog())
    compare(runs("doctor").length, 2, launchLog())
  }

  function test_a_repair_finished_after_the_panel_closed_says_so_once() {
    ready(0)
    service.setPanelOpen("p", true)
    var toasts = function() {
      return Quickshell.detachedCommands.filter(function(c) { return c[0] === "omarchy-notification-send" })
    }
    var bound = confirmRepair()
    compare(toasts().length, 0, "the preview raises none")
    service.setPanelOpen("p", false)
    answer(bound, fixReport({}))
    compare(toasts().length, 1, JSON.stringify(Quickshell.detachedCommands))
    verify(toasts()[0].indexOf("Repaired: chmod 0600 <config>/credentials/github (was 0644)") !== -1, JSON.stringify(toasts()[0]))
  }

  function test_state_reports_the_repair_preview() {
    ready(0)
    answer(previewRepair(), fixReport({ "dryRun": true }))
    var state = JSON.parse(service.stateJson())
    compare(state.lastPreview, { "resource": "doctor_fix", "decision": "dialog", "planId": null })
    compare(state.confirm, { "heading": "", "planId": null, "title": "Repair: the token file?",
      "text": "Repair: the token file?\nThis makes the change below to repair it. Undo last reverts it.\nchmod 0600 <config>/credentials/github (was 0644)" })
  }

  function test_undo_last_reverts_a_repair_through_its_stored_plan() {
    ready(0)
    compare(service.runCliArgv(["omaddons", "undo", "--run", repairRun], "Undo repair"), "")
    var preview = lastRun("undo")
    verify(preview.command.indexOf("--dry-run") !== -1)
    var undone = { "kind": "repair", "reverted": { "tx": "01M9TX00000000000000000000", "kind": "repair", "targets": [] }, "folders": null,
      "repairs": [{ "seq": 0, "fix": 0, "fm": credentialFm, "op": "chmod", "path": credentialPath, "to_rel": null, "octal_mode": "0644", "activation": false }] }
    answer(preview, planPreview("undo", [planItem({ "op": "undo", "addon": null, "source": null, "release_id": null, "asset": null,
      "from_version": null, "to_version": null })], { "routine": false, "reasons": ["destructive"] }, undone, { "destructive": true }))
    // A repair's undo never waits for History (omad-8c50i.65).
    var lines = sheetLines()
    compare(lines.slice(0, 2), ["Undo the repair?", "This reverses what the repair changed."])
    compare(lines[2], "chmod 0644 <config>/credentials/github (readable by other users again)", "the paths are shortened")
    compare([service.confirm.sheet.confirmLabel, service.confirm.sheet.destructive], ["Undo the repair", true])
    compare(runs("apply").length, 0)
    compare(service.confirmYes(), "")
    var apply = lastRun("apply")
    compare(words(apply.command), ["apply", planId], "Yes applies the undo's plan: " + launchLog())
    answer(apply, applyEnvelope("undo", merged(undone, { "dry_run": false })))
    compare(service.lastResult.line, "Undid the repair (1 change)")
    compare(runs("undo").length, 1, "the undo runs only through its plan")
  }

  function test_the_explanation_is_view_bound_and_dropped_once_closed() {
    ready(0)
    var explainEnv = function(title) {
      return doctorEnvelope("doctor explain", 0, { "doctor_contract_version": "1.0",
        "failure_mode": { "id": credentialFm, "title": title, "description": "d", "why": "w", "fixer": null, "manual": null },
        "instances": [], "skipped": [], "incomplete": null })
    }
    var argv = ["omaddons", "doctor", "explain", "fm-x"]
    verify(service.readExplanation("p//0", argv))
    var first = lastRun("doctor")
    compare(words(first.command), ["doctor", "explain", "fm-x"])
    verify(first.command.indexOf("--progress") === -1, "a read")
    compare(JSON.parse(service.stateJson()).lanes.local.running, "explain")
    service.clearExplanation()
    answer(first, explainEnv("stale"))
    compare(service.explanation, null, "a late answer for a closed row is dropped")
    verify(service.readExplanation("p//0", argv))
    answer(lastRun("doctor"), explainEnv("The GitHub token file is readable by other users"))
    compare(service.explanation.selection, { "key": "p//0" })
    compare(service.explanation.lines[0], "The GitHub token file is readable by other users")
    // A failed read says so for its row (an unknown id is the doctor's usage exit, 64).
    verify(service.readExplanation("p//0", argv))
    var failed = JSON.parse(doctorEnvelope("doctor explain", 64, {}))
    failed.error = { "code": "usage", "message": "unknown failure mode fm-x", "fix": "omaddons help doctor explain",
      "fix_argv": ["omaddons", "help", "doctor", "explain"], "alternatives": [], "retryable": false, "details": {} }
    lastRun("doctor").process.finish(64, JSON.stringify(failed))
    compare(service.explanation.lines, null)
    compare(service.explanation.failed, "unknown failure mode fm-x")
    // Only a `doctor explain` argv the classifier accepts is read.
    verify(!service.readExplanation("p//0", ["omaddons", "doctor", "fix", "--only", "fm-x"]))
    verify(!service.readExplanation("p//0", null))
  }

  // ---- actions and lanes (M3-D11)

  function test_an_action_reports_progress_then_its_result() {
    ready(2)
    var bar = { "addon": "Bar", "release_id": "gh:o/bar@v2", "asset": "Bar.zip" }
    compare(service.run("update_all", {}, "Update all", [shownItem(), shownItem(bar)]), "")
    var preview = lastRun("update")
    verify(service.bar.spinning)
    compare(service.action.label, "Update all")
    compare(service.action.message, "Preparing…")
    answer(preview, planPreview("update", [planItem(), planItem(bar)]))
    // A routine plan that is what the rows showed applies with no dialog.
    compare(service.confirm, null)
    var launch = lastRun("apply")
    verify(launch !== null, "the routine preview's apply: " + launchLog())
    verify(service.bar.spinning)
    compare(service.action.label, "Update all")
    launch.process.emitStderr(JSON.stringify({ "event": "progress", "phase": "download", "message": "gh:o/bar@v2 on era", "current": 1, "total": 4 }))
    compare(service.action.message, "download 1/4 · gh:o/bar@v2 on era")
    compare(service.action.current, 1)
    launch.process.finish(0, applyEnvelope("update",
      { "targets": [{ "target": { "id": "retail" }, "items": [{ "status": "updated" }, { "status": "updated" }], "reload_required": "reload" }], "summary": { "changed": 2 } },
      [{ "target": "retail", "key": "01M8Q2RRRRRRRRRRRRRRRRRRRR", "status": "committed", "tx": "01M8Q2TTTTTTTTTTTTTTTTTTTT", "error_code": null }],
      { "commands": [{ "action": "undo_run", "command": "omaddons undo --run 01M", "argv": ["omaddons", "undo", "--run", "01M"], "destructive": false }] }))
    compare(service.action, null)
    verify(!service.bar.spinning)
    // The apply reads as the update it ran.
    compare(service.lastResult.line, "Updated 2 addons · /reload in game")
    compare(service.lastResult.commands[0].runnable, true)
    // The result refreshes the bar.
    compare(words(lastRun("status").command)[0], "status")
  }

  // ---- the activity bar (1n2p.18)

  function shownText() {
    var view = Model.activityView(service.activity, service.targets, Date.now())
    return view ? view.text : null
  }

  function test_check_now_shows_at_once_counts_its_progress_and_spins_the_bar() {
    ready(0)
    verify(!service.bar.spinning)
    verify(service.check())
    var launch = lastRun("outdated")
    verify(launch !== null, "the check runs: " + launchLog())
    compare(launch.command.slice(6, 8), ["--progress", "json"])
    compare(service.activity.kind, "check")
    compare(shownText(), "Checking for updates…")
    verify(service.bar.spinning, "a check spins the bar (UX-01)")
    launch.process.emitStderr(JSON.stringify({ "event": "progress", "phase": "fetch", "message": "gh:o/foo", "current": 12,
      "total": 42, "target": null, "ref": "gh:o/foo" }))
    compare(shownText(), "Checking for updates (12 of 42)")
    compare(service.action, null, "a check is no change")
    answer(launch, envelope("outdated", { "checked_at": "2100-01-01T00:00:00Z", "requests": { "fetched": 1, "probed": 0, "reused": 0 },
      "targets": [], "summary": {} }))
    compare(service.activity, null)
    verify(!service.bar.spinning)
  }

  Component {
    id: barWidgetComponent
    BarWidget {}
  }

  // The bar button on the real service (1n2p.16): a right click starts a check, and the
  // sync glyph takes the gamepad's place before the next frame, with no answer yet;
  // the gamepad comes back when the check's answer is applied.
  function test_a_right_click_spins_the_bar_at_once_until_the_check_answers() {
    ready(2)
    var widget = barWidgetComponent.createObject(testCase, { "svc": service })
    verify(widget !== null)
    try {
      var button = findChild(widget, "button")
      compare(button.text, String.fromCodePoint(0xF0297))
      compare(widget.model.state, "updates")
      button.pressed(Qt.RightButton)
      compare(button.text, String.fromCodePoint(0xF04E6), "the spinner shows within the same frame")
      verify(widget.turning)
      verify(!widget.opened, "a right click opens nothing")
      compare(findChild(widget, "badgeCount").text, "2", "the badge stays while it spins")
      var launch = lastRun("outdated")
      verify(launch !== null, "the check runs: " + launchLog())
      answer(launch, envelope("outdated", { "checked_at": "2100-01-01T00:00:00Z", "targets": [], "summary": {} }))
      compare(button.text, String.fromCodePoint(0xF0297), "the gamepad is back once the check answered")
      verify(!widget.turning)
    } finally {
      widget.destroy()
    }
  }

  // An answer older than the safety net turns the bar stale, keeping its numbers; the
  // next answer makes it fresh again (1n2p.16).
  function test_an_old_answer_turns_the_bar_stale_until_the_next_one() {
    ready(3)
    compare(service.bar.state, "updates")
    service.lastRefreshMs = Date.now() - Model.barStaleAfterMs(service.settings) - 1000
    service.refreshBar()
    compare([service.bar.state, service.bar.badge, service.bar.dimmed, service.bar.mark], ["stale", 3, true, "stale"])
    service.refresh()
    answer(lastRun("status"), statusEnvelope(3))
    compare([service.bar.state, service.bar.dimmed, service.bar.mark], ["updates", false, ""])
  }

  function test_an_automatic_check_shows_too_but_a_background_read_does_not() {
    ready(0)
    service.request({ "resource": "check", "template": "check", "lane": "network", "priority": "background", "label": "Automatic update check" })
    compare(service.activity.kind, "check")
    verify(service.bar.spinning)
    answer(lastRun("outdated"), envelope("outdated", { "checked_at": "2100-01-01T00:00:00Z", "targets": [], "summary": {} }))
    // The refresh the check asks for, then a background read of Lua errors.
    answer(lastRun("status"), statusEnvelope(0))
    service.readErrorsOf("retail")
    verify(lastRun("errors") !== null, "the errors read runs: " + launchLog())
    compare(service.activity, null, "a background read is silent (M3-D11)")
    verify(!service.bar.spinning)
  }

  function test_a_check_waiting_behind_a_search_spins_the_bar_and_is_named() {
    ready(0)
    service.searchFor("dbm", "")
    compare(service.activity.kind, "read")
    compare(shownText(), "Searching…")
    verify(!service.bar.spinning, "a search does not spin the bar")
    verify(service.check())
    compare(runs("outdated").length, 0, "the check waits for the network lane")
    verify(service.bar.spinning, "the check the player asked for spins at once")
    compare(service.queuedText, "Next: Checking for updates")
  }

  function test_a_read_can_be_cancelled_and_its_lane_frees() {
    ready(0)
    service.lastError = null
    service.check()
    var launch = lastRun("outdated")
    verify(service.activity.cancellable)
    verify(service.cancelActivity())
    compare(launch.process.signals, [15])
    compare(service.activity, null)
    compare(service.lastError, null, "a read the player stopped is no failure")
    compare(service.lastCheck, null, "nor a check that did not answer")
    // The lane is free: the next check runs at once.
    service.check()
    verify(lastRun("outdated") !== launch, "a second check runs")
  }

  function test_a_change_in_flight_is_never_cancelled() {
    ready(2)
    compare(service.run("update_all", {}, "Update all", [shownItem()]), "")
    var preview = lastRun("update")
    compare(service.activity.kind, "change")
    verify(!service.activity.cancellable)
    verify(!service.cancelActivity())
    compare(preview.process.signals, [])
  }

  function test_rows_show_their_own_phase_and_say_when_they_changed() {
    make({ "rowDoneMs": 60 })
    ready(2)
    // The rows' refs, as `list -v` gives them.
    service.lists = Model.reduceList(JSON.parse(envelope("list", { "targets": [{ "id": "retail", "key": "01M8Q2RRRRRRRRRRRRRRRRRRRR",
      "addons": [{ "name": "Foo", "ref": "gh:o/foo" }, { "name": "Bar", "ref": "gh:o/bar" }] }] })))
    var bar = { "addon": "Bar", "release_id": "gh:o/bar@v2", "asset": "Bar.zip" }
    compare(service.run("update_all", {}, "Update all", [shownItem(), shownItem(bar)]), "")
    // The preview moves no row: it only asks what it would do.
    compare(Model.activityRow(service.activity, "retail/Foo", null), null)
    answer(lastRun("update"), planPreview("update", [planItem(), planItem(bar)]))
    var launch = lastRun("apply")
    compare(Model.activityRow(service.activity, "retail/Foo", null).text, "Updating…")
    compare(shownText(), "Updating 2 addons on retail…")
    launch.process.emitStderr(JSON.stringify({ "event": "progress", "phase": "download", "message": "gh:o/bar@v2 on retail",
      "current": 1, "total": 2, "target": "retail", "ref": "gh:o/bar" }))
    compare(Model.activityRow(service.activity, "retail/Bar", null).text, "Updating… downloading (1 of 2)")
    compare(Model.activityRow(service.activity, "retail/Foo", null).text, "Updating…")
    compare(shownText(), "Updating 2 addons on retail: Bar, downloading (1 of 2)")
    // A change asked meanwhile is named as the next one.
    compare(service.run("update_target", { "target": "retail" }, "Update Retail"), "")
    compare(service.queuedText, "Next: Update Retail")
    launch.process.finish(0, applyEnvelope("update",
      { "targets": [{ "target": { "id": "retail" }, "items": [{ "name": "Foo", "status": "updated" }, { "name": "Bar", "status": "updated" }],
        "reload_required": "none" }], "summary": { "changed": 2 } },
      [{ "target": "retail", "key": "01M8Q2RRRRRRRRRRRRRRRRRRRR", "status": "committed", "tx": "01M8Q2TTTTTTTTTTTTTTTTTTTT", "error_code": null }]))
    compare(Model.activityRow(null, "retail/Bar", service.doneRows), { "pending": false, "text": "Updated" })
    tryCompare(service, "doneRows", ({}), 1000)
  }

  // omad-92d5: the result's hold counts only while a panel is open and starts over on
  // each open, so a result that landed with every panel closed shows in full on the
  // next; it waits while the pointer is over the toast.
  function test_the_last_result_shows_for_its_hold_while_a_panel_is_open() {
    make({ "resultHoldMs": 80 })
    ready(0)
    compare(service.resultShown, false)
    compare(service.run("pin", { "target": "retail", "addon": "Foo" }, "Pin Foo"), "")
    answer(lastRun("pin"), envelope("pin", { "targets": [{ "target": { "id": "retail" }, "items": [{ "name": "Foo", "status": "pinned" }] }] }))
    verify(service.lastResult !== null)
    verify(service.resultShown)
    wait(250)
    verify(service.resultShown, "no panel has shown it yet")
    service.setPanelOpen("p", true)
    tryCompare(service, "resultShown", false, 1000)
    verify(service.lastResult !== null, "the result itself stays, for state()")
    // The pointer over the toast holds it; let go, its hold runs again.
    service.lastResult = { "ok": true, "line": "Unpinned 1 addon", "partial": false, "commands": [], "fixes": [] }
    service.holdResult(true)
    wait(250)
    verify(service.resultShown, "held while the pointer is over it")
    service.holdResult(false)
    tryCompare(service, "resultShown", false, 1000)
    // A panel closing stops the hold, and the next open runs it in full.
    service.lastResult = { "ok": true, "line": "Pinned 1 addon", "partial": false, "commands": [], "fixes": [] }
    service.holdResult(true)
    service.setPanelOpen("p", false)
    compare(service.resultHovered, false, "a closing panel lets go of the hover")
    wait(250)
    verify(service.resultShown, "no panel open: the hold waits")
    service.setPanelOpen("p", true)
    tryCompare(service, "resultShown", false, 1000)
  }

  // A partial result with Fix buttons stays until the next result (Model.resultTimed).
  function test_a_partial_result_with_fixes_stays_until_the_next() {
    make({ "resultHoldMs": 80 })
    ready(0)
    service.setPanelOpen("p", true)
    service.lastResult = { "ok": true, "line": "Updated 2 of 3; Plater failed: the download stopped", "partial": true, "commands": [],
      "fixes": [{ "command": "omaddons update -t era -- Plater", "argv": ["omaddons", "update", "-t", "era", "--", "Plater"], "runnable": true }] }
    wait(250)
    verify(service.resultShown, "its fixes are nowhere else")
    service.lastResult = { "ok": true, "line": "Updated 1 addon", "partial": false, "commands": [], "fixes": [] }
    tryCompare(service, "resultShown", false, 1000)
  }

  function test_a_failure_stays_until_it_is_dismissed() {
    ready(0)
    service.lastError = { "message": "no", "code": "network", "fixes": [] }
    service.dismissError()
    compare(service.lastError, null)
  }

  // UX-28, omad-uuwz: a failure's own result line goes with its card; a partial result
  // keeps its line.
  function test_dismissing_a_failure_takes_its_result_line_too() {
    ready(0)
    service.lastResult = { "ok": false, "line": "omaddons stopped answering during Update Foo", "partial": false, "commands": [] }
    service.lastError = { "message": "omaddons stopped answering during Update Foo", "code": "timeout", "fixes": [] }
    verify(service.resultShown)
    service.dismissError()
    compare(service.resultShown, false)
    service.lastResult = { "ok": false, "line": "Updated 2 of 3; Plater failed", "partial": true, "commands": [] }
    service.lastError = { "message": "Plater failed", "code": "network", "fixes": [] }
    service.dismissError()
    compare(service.resultShown, true)
  }

  function test_user_mutations_go_before_background_ones() {
    service.templates = Object.assign({}, Model.COMMANDS, fixtureTemplates)
    ready(0)
    service.run("update_all", {}, "Update all")
    compare(service.run("pin_silent", { "target": "retail", "addon": "Baz" }, "Pin"), "")
    compare(service.run("update_target", { "target": "retail" }, "Update retail"), "")
    compare(runs("pin").length, 0)
    answer(lastRun("update"), noopPreview("update"))
    compare(words(lastRun("update").command), ["update", "-t", "retail"])
    compare(runs("pin").length, 0)
    answer(lastRun("update"), noopPreview("update"))
    compare(runs("pin").length, 1)
  }

  function test_a_third_user_mutation_replaces_the_queued_one() {
    ready(0)
    service.run("update_all", {}, "Update all")
    service.run("update_target", { "target": "retail" }, "Update retail")
    service.run("update_target", { "target": "era" }, "Update era")
    compare(service.queuedAction, "Update era")
    compare(service.queues.mutation.length, 1)
  }

  function test_all_searches_every_client_in_one_request() {
    ready(0)
    service.searchFor("damage meter", "")
    compare(words(lastRun("search").command), ["search", "--limit", "20", "--", "damage meter"])
  }

  function test_dismissals_go_one_client_at_a_time_and_a_stale_one_stops_the_rest() {
    ready(0)
    var plan = [{ "target": "era", "token": "pc1:" + "1".repeat(64) }, { "target": "retail", "token": "pc1:" + "2".repeat(64) }]
    compare(service.dismissErrors(plan), "")
    var first = lastRun("errors")
    compare(words(first.command), ["errors", "dismiss", "-t", "era"])
    var at = first.command.indexOf("--if-match")
    compare(first.command[at + 1], plan[0].token)
    compare(runs("errors").length, 1, "the second waits for the first")
    answer(first, envelope("errors dismiss", { "targets": [] }))
    var second = runs("errors").filter(function(l) { return words(l.command)[1] === "dismiss" })[1]
    verify(second !== undefined)
    compare(words(second.command), ["errors", "dismiss", "-t", "retail"])
    compare(second.command[second.command.indexOf("--if-match") + 1], plan[1].token)
    answer(second, envelope("errors dismiss", { "targets": [] }))
    compare(service.pendingDismissals.length, 0)
    // A stale observation stops what is left, and says why.
    compare(service.dismissErrors(plan), "")
    var stale = runs("errors").filter(function(l) { return words(l.command)[1] === "dismiss" })[2]
    answer(stale, failure("errors dismiss", "plan_stale", "the errors changed since they were shown", { "changed": ["era"] }))
    compare(runs("errors").filter(function(l) { return words(l.command)[1] === "dismiss" }).length, 3)
    compare(service.lastError.message, "New errors arrived; review them")
    compare(service.pendingDismissals.length, 0)
  }

  // 1n2p.31: the settings sheet's omaddons section. `config` read on the local lane; one
  // key set through its own template, applied directly; `config` read again after, and a
  // read that failed is said, never shown as settings.
  function test_omaddons_settings_are_read_set_through_their_template_and_read_again() {
    ready(0)
    service.readConfig()
    var read = lastRun("config")
    compare(words(read.command), ["config"])
    answer(read, envelope("config", { "path": "/c/config.toml", "exists": true, "settings": [
      { "name": "default_channel", "value": "stable", "source": "default" },
      { "name": "check_interval_hours", "value": 6, "source": "default" }] }))
    compare([service.config.settings.default_channel.value, service.configFailed], ["stable", ""])
    compare(service.run("config_channel", { "value": "beta" }, "Channel for new installs: Beta"), "")
    var set = lastRun("config")
    compare(words(set.command), ["config", "set", "default_channel", "--", "beta"])
    answer(set, envelope("config set", { "name": "default_channel", "value": "beta", "previous": "stable", "changed": true, "dry_run": false }))
    verify(service.lastResult.ok)
    var again = lastRun("config")
    verify(again !== set, "read again after the change")
    compare(words(again.command), ["config"])
    again.process.finish(1, JSON.stringify({ "ok": false, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": "config",
      "exit_code": 1, "partial": false, "warnings": [], "commands": [],
      "error": { "code": "state_corrupt", "message": "config.toml line 3: not TOML", "fix": null, "fix_argv": null, "retryable": false, "details": {} } }))
    verify(service.configFailed !== "")
    compare(service.config.settings.default_channel.value, "stable", "the last settings read stay")
  }

  // RG-63: the automatic update's wait in the settings sheet: read with the others, shown
  // as Off or hours, and set through its own `config set update_min_age_hours -- <n>`.
  function test_the_automatic_update_s_wait_is_read_and_set_through_its_template() {
    ready(0)
    service.readConfig()
    answer(lastRun("config"), envelope("config", { "path": "/c/config.toml", "exists": true, "settings": [
      { "name": "update_min_age_hours", "value": 6, "source": "default" }] }))
    var rows = Model.omaddonsSettingRows(service.config)
    var wait = rows.filter(function(r) { return r.key === "update_min_age_hours" })[0]
    compare([wait.label, wait.text, wait.template], ["Automatic updates wait", "6 h", "config_min_age"])
    var step = Model.configRequest(wait, 1, true)
    compare(service.run(step.template, step.slots, step.label), "")
    var set = lastRun("config")
    compare(words(set.command), ["config", "set", "update_min_age_hours", "--", "12"])
    answer(set, envelope("config set", { "name": "update_min_age_hours", "value": 12, "previous": 6, "changed": true, "dry_run": false }))
    verify(service.lastResult.ok)
    compare(Model.configText("update_min_age_hours", 0), "Off")
  }

  function test_the_backups_are_read_with_their_view_and_their_detail_is_view_bound() {
    ready(0)
    service.readView("backups")
    compare(words(lastRun("backup").command), ["backup", "list", "--limit", "50"])
    answer(lastRun("backup"), envelope("backup list", { "targets": [{ "target": { "id": "retail" }, "backups": [], "total": 0 }] }))
    compare(service.backups.targets[0].id, "retail")
    service.readBackupsDetail("retail")
    var detail = lastRun("backup")
    compare(words(detail.command), ["backup", "list", "-v", "-t", "retail", "--limit", "50"])
    service.clearBackupsDetail()
    answer(detail, envelope("backup list", { "targets": [] }))
    compare(service.backupsDetail, null)
  }

  // A restore refused for ambiguous ownership: each folder choice reruns that restore's
  // preview, through the template, never the CLI's own argv.
  function test_an_ambiguous_restore_reruns_for_the_folder_chosen() {
    ready(0)
    var id = "01M5JWP7MW633DZJ0TYDMBV8JN"
    compare(service.run("restore_addon", { "target": "retail", "addon": "WeakAuras", "backup": id }, "Restore WeakAuras's settings"), "")
    var preview = lastRun("backup")
    verify(preview.command.indexOf("--dry-run") !== -1)
    answer(preview, JSON.stringify({ "ok": false, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": "backup restore",
      "exit_code": 3, "warnings": [], "commands": [], "error": { "code": "ref_ambiguous", "message": "WeakAurasOptions is another addon's now",
        "fix": "omaddons backup list -t retail -v", "fix_argv": ["omaddons", "backup", "list", "-t", "retail", "-v"], "retryable": false, "details": {},
        "alternatives": [{ "display": "x", "argv": ["omaddons", "--actor", "widget", "--reason", "r", "--dry-run", "backup", "restore", "-t", "retail",
          "--addon", "folder:WeakAurasOptions", "--", id] }] } }))
    compare(service.confirm, null)
    compare(service.lastError.choices[0].addon, "folder:WeakAurasOptions")
    compare(service.restoreFolder("folder:WeakAurasOptions"), "")
    var again = lastRun("backup")
    verify(again !== preview)
    verify(again.command.indexOf("--dry-run") !== -1)
    compare(words(again.command), ["backup", "restore", "-t", "retail", "--addon=folder:WeakAurasOptions", "--", id])
  }

  function test_raw_details_are_dropped_once_their_row_closed() {
    ready(0)
    service.readRawErrors("retail", "Foo")
    var raw = lastRun("errors")
    compare(words(raw.command), ["errors", "--raw-details", "-t", "retail", "--addon=Foo"])
    service.clearRawErrors()
    answer(raw, envelope("errors", { "raw_details": true, "targets": [] }))
    compare(service.rawErrors, null)
  }

  // omad-xyip6.13: a raw read that failed is told to the row that asked, so its page
  // says the details could not be read and never waits on them for good.
  function test_a_failed_raw_details_read_is_said_for_its_row() {
    ready(0)
    service.readRawErrors("retail", "Foo")
    var raw = lastRun("errors")
    raw.process.finish(1, JSON.stringify({ "ok": false, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": "errors",
      "exit_code": 1, "warnings": [], "commands": [], "error": { "code": "io_error", "message": "could not read the database",
        "fix": "omaddons doctor", "fix_argv": ["omaddons", "doctor"], "retryable": false, "details": {}, "alternatives": [] } }))
    verify(service.rawErrors !== null, "the row is told")
    compare([service.rawErrors.selection.target, service.rawErrors.selection.addon, service.rawErrors.data], ["retail", "Foo", null])
    compare(service.rawErrors.failed, service.lastError.message)
    var row = { "target": "retail", "addon": "Foo" }
    compare([Model.rawFailed(service.rawErrors, row), Model.rawLines(service.rawErrors, row).length], [true, 0])
  }

  // A newer search stops the one still running for another query or client (1n2p.25),
  // and an answer that still comes from it is dropped: it never replaces the newer one's.
  function test_a_newer_search_stops_the_older_and_its_late_answer_is_dropped() {
    ready(0)
    service.searchFor("dbm", "retail")
    var first = lastRun("search")
    // This one ignores SIGTERM and answers anyway.
    first.process.ignoreTerm = true
    service.searchFor("dbm", "era")
    compare(first.process.signals, [15], "the older search is stopped")
    answer(first, envelope("search", { "query": "dbm", "results": [{ "name": "DBM", "ref": "wowi:1", "source": "wowi", "compat": { "retail": "likely" } }], "sources_skipped": [] }))
    compare(service.search, null)
    compare(service.lastError, null, "a stopped search is no failure")
    var second = lastRun("search")
    verify(second !== first)
    compare(words(second.command), ["search", "--limit", "20", "-t", "era", "--", "dbm"])
    answer(second, envelope("search", { "query": "dbm", "results": [{ "name": "DBM", "ref": "wowi:1", "source": "wowi", "compat": { "era": "likely" } }], "sources_skipped": [] }))
    compare(service.search.selection.target, "era")
    compare(service.search.rows[0].hints.era, "likely")
  }

  // The catalog an empty Search box shows (1n2p.26): one local, offline read per scope,
  // kept; a failure stays out of the panel and is asked again the next time.
  function test_the_catalog_is_read_once_per_scope_and_a_failure_is_quiet() {
    ready(0)
    verify(service.readCatalog(""))
    var all = lastRun("search")
    compare(words(all.command), ["search", "--catalog"])
    verify(!service.readCatalog(""), "asked already")
    answer(all, envelope("search", { "query": "", "results": [{ "name": "DBM", "ref": "gh:DeadlyBossMods/DeadlyBossMods",
      "source": "catalog", "compat": { "retail": "yes" } }], "sources_skipped": [] }))
    compare(service.catalogs[""].rows[0].name, "DBM")
    verify(!service.readCatalog(""), "kept")
    verify(service.readCatalog("retail"))
    var retail = lastRun("search")
    compare(words(retail.command), ["search", "--catalog", "-t", "retail"])
    retail.process.finish(1, JSON.stringify({ "ok": false, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION,
      "command": "search", "exit_code": 1, "error": { "code": "io", "message": "the catalog could not be read", "fix": "",
        "fix_argv": null, "alternatives": [], "retryable": false, "details": {} }, "warnings": [], "commands": [],
      "meta": { "elapsed_ms": 1, "offline": false } }))
    compare(service.lastError, null, "a background read's failure stays out of the panel")
    verify(!service.catalogs.hasOwnProperty("retail"))
    verify(service.readCatalog("retail"), "asked again after a failure")
  }

  // A search for another query stops the running one too; the same query again, or a
  // check on the lane, stops nothing.
  function test_a_newer_query_stops_a_search_and_nothing_else() {
    ready(0)
    service.searchFor("weak", "")
    var first = lastRun("search")
    service.searchFor("weak", "")
    compare(first.process.signals, [], "the same search")
    service.searchFor("weak auras", "")
    compare(first.process.signals, [15])
    tryVerify(function() { return lastRun("search") !== first })
    var second = lastRun("search")
    compare(words(second.command), ["search", "--limit", "20", "--", "weak auras"])
    answer(second, envelope("search", { "query": "weak auras", "results": [], "sources_skipped": [] }))
    compare(service.search.selection.query, "weak auras")
    // A check runs on the network lane: a search waits behind it, and stops nothing.
    service.check()
    var check = lastRun("outdated")
    service.searchFor("dbm", "")
    compare(check.process.signals, [])
  }

  // ---- a full network lane (omad-xyip6.19)

  readonly property string laneFull: Model.copy("activity.lane_full")

  function checkAnswer() {
    return envelope("outdated", { "checked_at": "2100-01-01T00:00:00Z", "targets": [], "summary": {} })
  }

  // The most the network lane queues (Model.NETWORK_QUEUE_MAX) behind whatever it runs:
  // a check and three clients' release notes. None is a search, an addon page's read or
  // its releases', so each of those needs a place of its own.
  function queueFour() {
    verify(service.check())
    var clients = ["era", "classic", "anniversary"]
    for (var i = 0; i < clients.length; i++) verify(service.readChangelog(clients[i], "Foo"))
    compare(service.queues.network.length, Model.NETWORK_QUEUE_MAX)
  }

  // A check running, and four requests waiting behind it.
  function fillNetworkLane() {
    verify(service.check())
    queueFour()
  }

  // The running check answers: the lane starts the next request, and one place is free.
  function freeOnePlace() {
    answer(lastRun("outdated"), checkAnswer())
    compare(service.queues.network.length, Model.NETWORK_QUEUE_MAX - 1)
  }

  // Answers what the network lane runs, in turn, until it runs `resource`'s request.
  function drainNetworkTo(resource) {
    var word = { "check": "outdated", "changelog": "info", "addon_info": "info", "addon_releases": "info", "search": "search" }
    for (var i = 0; i <= Model.NETWORK_QUEUE_MAX + 1; i++) {
      var running = service.laneNamed("network").request
      verify(running !== null, "the network lane runs something: " + launchLog())
      if (running.resource === resource) return
      answer(lastRun(word[running.resource]), running.resource === "check" ? checkAnswer() : envelope("info", {}))
    }
    fail("the network lane never ran " + resource + ": " + launchLog())
  }

  // A search the full lane cannot take is nobody's search: nothing reads "search", no
  // selection waits for an answer, and the same query asked again once there is room is
  // sent.
  function test_a_search_the_full_network_lane_refuses_is_not_waited_for() {
    ready(0)
    fillNetworkLane()
    compare(service.searchFor("dbm", ""), false)
    compare(service.searchSelection, null, "no search is on its way")
    compare(service.reading.indexOf("search"), -1)
    compare(service.queues.network.length, Model.NETWORK_QUEUE_MAX, "nothing was dropped to make room")
    freeOnePlace()
    compare(service.searchFor("dbm", ""), true)
    compare([service.searchSelection.query, service.searchSelection.target], ["dbm", ""])
    verify(service.reading.indexOf("search") !== -1)
    drainNetworkTo("search")
    compare(words(lastRun("search").command), ["search", "--limit", "20", "--", "dbm"])
  }

  // The search still running when a newer one is refused stays the lane's own: it is
  // not stopped, and its answer lands, never dropped as late for a search nobody runs.
  function test_a_refused_search_leaves_the_running_one_its_answer() {
    ready(0)
    service.searchFor("weak", "")
    var first = lastRun("search")
    queueFour()
    compare(service.searchFor("dbm", ""), false)
    compare(first.process.signals, [], "the running search is not stopped")
    compare([service.searchSelection.query, service.searchSelection.target], ["weak", ""])
    answer(first, envelope("search", { "query": "weak", "results": [{ "name": "WeakAuras", "ref": "gh:WeakAuras/WeakAuras2",
      "source": "catalog", "compat": {} }], "sources_skipped": [] }))
    verify(service.search !== null, "its answer lands")
    compare([service.search.selection.query, service.search.rows[0].name], ["weak", "WeakAuras"])
  }

  // An addon page's read the full lane cannot take says so on the page, never "Reading
  // about it…" with nothing on its way; the page opened again reads it.
  function test_an_addon_page_read_the_full_network_lane_refuses_says_so() {
    ready(0)
    fillNetworkLane()
    compare(service.readAddonInfo("gh:o/foo"), false)
    compare([service.addonInfo.selection.ref, service.addonInfo.data, service.addonInfo.failed], ["gh:o/foo", null, laneFull])
    compare(service.reading.indexOf("addon_info"), -1)
    compare(service.lastError, null, "no failure card: nothing ran")
    freeOnePlace()
    compare(service.readAddonInfo("gh:o/foo", "Foo"), true)
    compare([service.addonInfo.data, service.addonInfo.failed], [null, ""], "reading, as a page just opened")
    drainNetworkTo("addon_info")
    compare(words(lastRun("info").command), ["info", "--changelog", "--", "gh:o/foo"])
    // The addon by the page's name, never its ref (omad-8c50i.23).
    verify(lastRun("info").command.indexOf("Reading about Foo (bar widget)") !== -1, JSON.stringify(lastRun("info").command))
  }

  // Its Versions' read the same way: refused, it is said and may be asked again, where a
  // read on its way is asked once.
  function test_a_releases_read_the_full_network_lane_refuses_is_asked_again() {
    ready(0)
    fillNetworkLane()
    compare(service.readAddonReleases("gh:o/foo"), false)
    compare([service.addonReleases.selection.ref, service.addonReleases.data, service.addonReleases.failed], ["gh:o/foo", null, laneFull])
    compare(service.reading.indexOf("addon_releases"), -1)
    freeOnePlace()
    compare(service.readAddonReleases("gh:o/foo"), true)
    verify(service.reading.indexOf("addon_releases") !== -1, "asked again, the request is queued")
    compare(service.addonReleases.failed, "")
    // On its way now: asked once.
    var queued = service.queues.network.length
    compare(service.readAddonReleases("gh:o/foo"), true)
    compare(service.queues.network.length, queued)
    drainNetworkTo("addon_releases")
    compare(words(lastRun("info").command), ["info", "--releases", "--", "gh:o/foo"])
    // With no name from the page, what its ref names: never the ref (omad-8c50i.23).
    verify(lastRun("info").command.indexOf("Listing foo's releases (bar widget)") !== -1, JSON.stringify(lastRun("info").command))
  }

  // A row's release notes the same way; notes already read for that row stay as read.
  function test_release_notes_the_full_network_lane_refuses_say_so_and_keep_what_was_read() {
    ready(0)
    verify(service.readChangelog("retail", "DBM"))
    var notes = { "changelog": { "entries": [{ "version": "12.1.15", "text": "Fixes the pull timer." }] } }
    answer(lastRun("info"), envelope("info", notes))
    compare(service.changelog.data.changelog.entries[0].version, "12.1.15")
    fillNetworkLane()
    // The same row again: what was read stays.
    compare(service.readChangelog("retail", "DBM"), false)
    compare([service.changelog.selection.addon, service.changelog.data.changelog.entries.length], ["DBM", 1])
    // Another row: told its notes are not on their way.
    compare(service.readChangelog("retail", "Details"), false)
    compare([service.changelog.selection.target, service.changelog.selection.addon, service.changelog.data, service.changelog.failed],
      ["retail", "Details", null, laneFull])
    freeOnePlace()
    compare(service.readChangelog("retail", "Details"), true)
    verify(service.queues.network.some(function(r) { return r.resource === "changelog" && r.target === "retail" }))
    compare(service.changelog, null, "asked again and taken: the row reads, it no longer says it could not")
  }

  function test_a_late_status_applies_when_nothing_newer_did() {
    var startup = lastRun("status")
    service.refresh()
    answer(startup, statusEnvelope(5))
    compare(service.bar.badge, 5)
    answer(lastRun("status"), statusEnvelope(6))
    compare(service.bar.badge, 6)
  }

  function test_status_jumps_the_local_queue() {
    ready(0)
    service.readList()
    var slow = lastRun("list")
    service.readList()
    service.refresh()
    answer(slow, envelope("list", { "targets": [] }))
    compare(words(ProcessRegistry.launches[ProcessRegistry.launches.length - 1].command)[0], "status")
  }

  // The open (1n2p.38): the cached status first; once it answers, quietly, the Lua
  // errors and the list never read, then a full scan, which none was made yet. Backups
  // and History wait for their views.
  function test_opening_a_panel_reads_the_cached_status_first_then_the_rest_quietly() {
    ready(0)
    var statuses = runs("status").length
    service.setPanelOpen("bar@DP-1", true)
    var cached = lastRun("status")
    compare(words(cached.command), ["status", "--cached", "-v"])
    compare(runs("errors").length + runs("list").length, 0, "nothing else before the status answers")
    answer(cached, statusEnvelope(0))
    // In the order asked: background reads queue behind each other, the scan last.
    compare(words(lastRun("errors").command), ["errors", "--limit", "10"])
    answer(lastRun("errors"), envelope("errors", { "targets": [] }))
    compare(words(lastRun("list").command), ["list", "-v", "--unmanaged"])
    answer(lastRun("list"), envelope("list", { "targets": [] }))
    var full = lastRun("status")
    compare(words(full.command), ["status", "-v"], "the scan, none having been made")
    answer(full, statusEnvelope(0))
    compare(runs("backup").filter(function(l) { return words(l.command)[1] === "list" }).length, 0, "backups wait for their view")
    compare(runs("history").length, 0, "history waits for its view")
    verify(service.lastFullScanAt > 0)
    // A second copy opening adds nothing.
    service.setPanelOpen("bar@HDMI-A-1", true)
    compare(runs("status").length, statuses + 2)
    verify(service.panelOpen)
    service.setPanelOpen("bar@DP-1", false)
    verify(service.panelOpen)
    service.setPanelOpen("bar@HDMI-A-1", false)
    verify(!service.panelOpen)
    // Opened again with a recent scan and every read made: the cached status alone.
    var before = ProcessRegistry.launches.length
    service.setPanelOpen("bar@DP-1", true)
    answer(lastRun("status"), statusEnvelope(0))
    wait(20)
    compare(ProcessRegistry.launches.slice(before).map(function(l) { return words(l.command) }), [["status", "--cached", "-v"]])
  }

  // omad-8c50i.5: a fresh install's first cached status finds no discovery cache, lists
  // no client and asks for `status`. The scan runs at once in the background, with the
  // panel never opened, and only once: a full status never asks again.
  function test_a_cached_status_that_asks_for_the_scan_gets_it_without_an_open() {
    var hint = { "commands": [{ "action": "status", "argv": ["omaddons", "status"] }] }
    var statuses = runs("status").length
    answer(lastRun("status"), statusEnvelope(0, hint))
    compare(service.phase, "ok")
    verify(!service.panelOpen)
    var full = lastRun("status")
    compare(runs("status").length, statuses + 1, "one scan for the hint")
    compare(words(full.command), ["status", "-v"])
    verify(full.command.indexOf("Looking for clients (bar widget)") !== -1, JSON.stringify(full.command))
    answer(full, statusEnvelope(0))
    verify(service.lastFullScanAt > 0)
    // The widget start's settings checkpoint, and the status after it: cached, no hint,
    // so nothing more.
    answer(lastRun("backup"), envelope("backup create", { "targets": [] }))
    var after = lastRun("status")
    compare(words(after.command), ["status", "--cached", "-v"])
    answer(after, statusEnvelope(0))
    wait(20)
    compare(runs("status").length, statuses + 2, "no hint, no scan")
  }

  // omad-8c50i.31: a background scan that takes too long while a good answer is on
  // screen keeps that answer and its views: phase ok, no card, the client still listed,
  // and the failure line says the scan didn't finish. Nothing loops: no retry, and no
  // scan for a cached status that still asks for one. Rescan clients still runs at once,
  // and its own timeout is the same failure line.
  function test_a_scan_that_times_out_keeps_the_answer_and_never_loops() {
    make({ "localDeadlineMs": 300, "retryDelaysMs": [60] })
    var hint = { "commands": [{ "action": "status", "argv": ["omaddons", "status"] }] }
    answer(lastRun("status"), statusEnvelope(0, hint))
    compare(service.phase, "ok")
    var listed = service.targets.length
    verify(listed > 0)
    var full = lastRun("status")
    compare(words(full.command), ["status", "-v"])
    tryVerify(function() { return service.outcomes.status === "timeout" }, 2000, "the silent scan times out")
    compare([service.phase, service.phaseCard, service.targets.length], ["ok", null, listed])
    compare(service.lastError.message, "Looking for clients didn't finish: omaddons took too long")
    verify(service.lastFullScanFailedAt > 0)
    var statuses = runs("status").length
    wait(200)
    compare(runs("status").length, statuses, "no retry")
    // The widget start's checkpoint, and the cached status after it, which asks again.
    answer(lastRun("backup"), envelope("backup create", { "targets": [] }))
    var after = lastRun("status")
    compare(words(after.command), ["status", "--cached", "-v"])
    statuses = runs("status").length
    answer(after, statusEnvelope(0, hint))
    wait(50)
    compare(runs("status").length, statuses, "no scan within the max age of the failed one")
    // Rescan clients runs at once; it too times out into the failure line, never the card.
    verify(service.rescan())
    var rescan = lastRun("status")
    compare(words(rescan.command), ["status", "-v"])
    tryVerify(function() { return service.lastError !== null }, 2000, "the rescan times out")
    compare([service.phase, service.phaseCard], ["ok", null])
    compare(service.lastError.message, "Looking for clients didn't finish: omaddons took too long")
  }

  // omad-8c50i.31: with no answer yet, a scan that takes too long is the timeout card as
  // before; so is a cached status that times out while an answer is held.
  function test_a_scan_with_no_answer_behind_it_times_out_into_the_card() {
    make({ "localDeadlineMs": 300, "retryDelaysMs": [60000] })
    // The first cached status never answers: the card.
    tryVerify(function() { return service.phase === "unreachable" }, 2000, "the first status times out")
    compare(service.phaseCard.kind, "timeout")
    // Rescan clients with nothing on screen: the card too.
    verify(service.rescan())
    compare(words(lastRun("status").command), ["status", "-v"])
    tryVerify(function() { return service.outcomes.status === "timeout" && service.phase === "unreachable" }, 2000)
    compare(service.phaseCard.kind, "timeout")
    // An answer, then a cached status that times out: the card, as before.
    service.refresh()
    answer(lastRun("status"), statusEnvelope(0))
    compare(service.phase, "ok")
    answer(lastRun("backup"), envelope("backup create", { "targets": [] }))
    var cached = lastRun("status")
    compare(words(cached.command), ["status", "--cached", "-v"])
    tryVerify(function() { return service.phase === "unreachable" }, 2000, "the cached status times out")
    compare(service.phaseCard.kind, "timeout")
  }

  // An open whose cached status waited behind a read, and which a refresh (the doorbell,
  // the poll) replaced in the queue: the first status that answers is still followed by
  // the open's quiet reads and its scan, once.
  function test_an_open_whose_status_a_refresh_replaced_still_reads_the_rest() {
    ready(0)
    service.readBackups()
    var slow = lastRun("backup")
    compare(words(slow.command), ["backup", "list", "--limit", "50"])
    var statuses = runs("status").length
    service.setPanelOpen("bar@DP-1", true)
    service.refresh()
    compare(runs("status").length, statuses, "the open's status waits behind the read")
    answer(slow, envelope("backup list", { "targets": [] }))
    var status = lastRun("status")
    compare(runs("status").length, statuses + 1)
    compare(status.command.slice(4), ["--reason", "Refreshing (bar widget)", "status", "--cached", "-v"], "the refresh's status took the open's place")
    answer(status, statusEnvelope(0))
    var errors = lastRun("errors")
    verify(errors !== null, "the open's errors read follows its status")
    compare(words(errors.command), ["errors", "--limit", "10"])
    answer(errors, envelope("errors", { "targets": [] }))
    compare(words(lastRun("list").command), ["list", "-v", "--unmanaged"])
    answer(lastRun("list"), envelope("list", { "targets": [] }))
    var full = lastRun("status")
    compare(words(full.command), ["status", "-v"], "the scan, none having been made")
    answer(full, statusEnvelope(0))
    verify(!service.openFollowUp)
    compare(runs("status").length, statuses + 2, "once per open")
  }

  // A list the service read for itself (an automatic update's, an open's quiet one) that
  // fails over rows already read: the view says the re-read failed and offers it again
  // (design doc §7, "failed with data"), whoever asked; the failure card stays out, as
  // for every background read (omad-rezlc, lead 13: decided, not a defect).
  function test_a_background_lists_failure_is_the_views_notice_and_never_the_failure_card() {
    ready(0)
    verify(service.readView("updates"))
    answer(lastRun("list"), envelope("list", { "targets": [] }))
    var shown = function() { return Model.viewState("updates", { "service": service, "filter": "", "rows": 2, "allRows": 2 }) }
    compare(shown().notices.length, 0)
    service.request({ "resource": "list", "template": "list", "label": "Installed", "priority": "background" })
    answer(lastRun("list"), failure("list", "io", "could not read the state"))
    compare(service.lastError, null, "no failure card for a read nobody asked for")
    var notices = shown().notices
    compare([notices.length, notices[0].kind, notices[0].action.name], [1, "failed", "retry"])
    verify(notices[0].sentence.indexOf("Couldn't read your addons again; showing what was read ") === 0, notices[0].sentence)
  }

  function test_a_view_reads_when_old_or_stale_and_a_doorbell_rereads_the_open_one() {
    ready(0)
    verify(service.readView("installed"))
    answer(lastRun("list"), envelope("list", { "targets": [] }))
    compare(service.readView("installed"), false)
    compare(service.readView("updates"), false)
    compare(runs("list").length, 1)
    // A doorbell with the panel closed reads nothing but status, and leaves the views stale.
    bell().process.emitStdout("doorbell.json")
    wait(50)
    compare(runs("list").length, 1)
    answer(lastRun("status"), statusEnvelope(0))
    verify(service.readView("installed"))
    answer(lastRun("list"), envelope("list", { "targets": [] }))
    // With the panel open on a view, the doorbell reads that view again. The open: its
    // cached status, then the errors never read and the scan never made (1n2p.38).
    service.setPanelOpen("bar@DP-1", true)
    answer(lastRun("status"), statusEnvelope(0))
    answer(lastRun("errors"), envelope("errors", { "targets": [] }))
    compare(words(lastRun("status").command), ["status", "-v"])
    answer(lastRun("status"), statusEnvelope(0))
    var lists = runs("list").length
    bell().process.emitStdout("doorbell.json")
    wait(50)
    answer(lastRun("status"), statusEnvelope(0))
    compare(runs("list").length, lists + 1)
  }

  // ---- what the open panel shows, read again after a change (omad-8c50i.50)

  // The first command word each read runs under.
  readonly property var readWords: ({ "status": "status", "list": "list", "errors": "errors", "history": "history",
    "backups": "backup", "addon_info": "info", "check": "outdated" })

  // An empty answer to each read.
  function emptyAnswer(resource) {
    if (resource === "status") return statusEnvelope(0)
    if (resource === "backups") return envelope("backup list", { "targets": [] })
    if (resource === "history") return envelope("history", { "entries": [] })
    if (resource === "addon_info") return envelope("info", {})
    if (resource === "check") return checkAnswer()
    return envelope(resource, { "targets": [] })
  }

  // Answers every read the lanes run (`lanes`, both when none given), and each one that
  // starts after it, empty, until those lanes are idle. Returns what ran, in order, as
  // `template:priority`, so a failure names every launch and how it was asked.
  function settle(lanes) {
    var names = lanes || ["local", "network"]
    var ran = []
    for (var n = 0; n < 40; n++) {
      var lane = names.filter(function(l) { return service.laneNamed(l).request !== null })[0]
      if (!lane) return ran
      var r = service.laneNamed(lane).request
      ran.push(r.template + ":" + r.priority)
      // Its launch, still running (History's runs without --actor, so runs() skips it).
      var word = readWords[r.resource]
      var launch = ProcessRegistry.launches.filter(function(l) {
        return l.command[1] === "--json" && l.command.indexOf(word) !== -1 && l.process && l.process.running === true
      }).pop()
      verify(launch !== undefined, "the running " + r.resource + " launched: " + launchLog())
      answer(launch, emptyAnswer(r.resource))
    }
    fail("the lanes never went idle: " + ran.join(", "))
  }

  // What ran but the status reads (every change and open reads status).
  function reads(ran) {
    return ran.filter(function(x) { return x.indexOf("status") !== 0 })
  }

  function ring() {
    bell().process.emitStdout("doorbell.json")
    wait(50)
  }

  // The service at rest, the panel `key` open on `view`, showing `shown` (the frame's
  // Model.shownReads): its open's status and background reads answered, which it
  // returns (settle).
  function openOn(key, view, shown) {
    service.setPanelOpen(key, true)
    service.readView(view)
    service.showing(key, shown)
    return settle()
  }

  // Search, no page: a change reads the list (its chips, its + targets) in the background,
  // and nothing else.
  function test_a_change_reads_the_list_with_the_panel_on_search() {
    ready(0)
    openOn("bar@DP-1", "search", ["list"])
    ring()
    var ran = settle()
    compare(reads(ran), ["list:background"], "after the doorbell: " + ran.join(", "))
  }

  // An addon page over Search: the list, the Lua errors and History, once each, no backups.
  function test_a_change_reads_what_an_addon_page_over_search_shows() {
    ready(0)
    openOn("bar@DP-1", "search", Model.shownReads("search", ["addon"], []))
    ring()
    var ran = settle()
    compare(reads(ran), ["errors:background", "history:background", "list:background"], "after the doorbell: " + ran.join(", "))
  }

  // Updates or Addons with no page: the list once, as the view's own read, nothing else.
  function test_a_change_reads_the_list_once_on_addons() {
    ready(0)
    openOn("bar@DP-1", "installed", ["list"])
    ring()
    var ran = settle()
    compare(reads(ran), ["list:user"], "after the doorbell: " + ran.join(", "))
  }

  // History: its own read first, the list behind it.
  function test_a_change_reads_history_and_the_list_on_history() {
    ready(0)
    openOn("bar@DP-1", "history", ["history", "list"])
    ring()
    var ran = settle()
    compare(reads(ran), ["history:user", "list:background"], "after the doorbell: " + ran.join(", "))
  }

  // The restore chooser open: the backups and the list.
  function test_a_change_reads_what_the_restore_chooser_shows() {
    ready(0)
    openOn("bar@DP-1", "installed", Model.shownReads("installed", [], ["restore"]))
    ring()
    var ran = settle()
    compare(reads(ran), ["list:user", "backups:background"], "after the doorbell: " + ran.join(", "))
  }

  // The widget's own change and its doorbell, before any read answers: one of each.
  function test_two_changes_in_a_row_queue_one_read_of_each() {
    ready(0)
    openOn("bar@DP-1", "search", ["errors", "history", "list"])
    service.changed()
    ring()
    var ran = settle()
    compare(reads(ran), ["errors:background", "history:background", "list:background"], "after two changes: " + ran.join(", "))
  }

  // Two bars' panels: what is shown is both's; a panel that closes shows nothing.
  function test_a_change_reads_what_every_open_panel_shows() {
    ready(0)
    openOn("bar@DP-2", "backups", ["backups", "list"])
    openOn("bar@DP-1", "search", ["errors", "history", "list"])
    ring()
    var ran = settle()
    compare(reads(ran), ["backups:background", "errors:background", "history:background", "list:background"],
      "both open: " + ran.join(", "))
    service.setPanelOpen("bar@DP-2", false)
    ring()
    ran = settle()
    compare(reads(ran), ["errors:background", "history:background", "list:background"], "DP-2 closed: " + ran.join(", "))
  }

  // A closed panel reads only status; the open catches up on what it shows, once, and an
  // open with no change since reads none of it again.
  function test_a_closed_panel_catches_up_when_it_opens() {
    ready(0)
    var shown = ["errors", "history", "list"]
    openOn("bar@DP-1", "search", shown)
    service.setPanelOpen("bar@DP-1", false)
    ring()
    var ran = settle()
    compare(reads(ran), [], "closed: " + ran.join(", "))
    ran = openOn("bar@DP-1", "search", shown)
    compare(reads(ran), ["errors:background", "history:background", "list:background"], "opened: " + ran.join(", "))
    service.setPanelOpen("bar@DP-1", false)
    ran = openOn("bar@DP-1", "search", shown)
    compare(reads(ran), [], "opened again with no change: " + ran.join(", "))
  }

  // ---- the open addon page's addon, read again after a change (omad-8c50i.50)

  function infoOf(name) {
    return envelope("info", { "about": { "title": name } })
  }

  // The page's first read, answered with `text`.
  function pageRead(text) {
    verify(service.readAddonInfo("gh:o/foo", "Foo"))
    var launch = lastRun("info")
    compare(words(launch.command), ["info", "--changelog", "--", "gh:o/foo"])
    answer(launch, text)
  }

  // A change re-reads the page's addon in the background on the network lane; until the
  // answer lands the page keeps what it showed, and the answer replaces it.
  function test_a_change_reads_the_open_addon_page_again() {
    ready(0)
    openOn("bar@DP-1", "search", ["errors", "history", "list"])
    pageRead(infoOf("First"))
    var first = service.addonInfo.data
    verify(first !== null)
    var launches = runs("info").length
    ring()
    settle(["local"])
    var r = service.laneNamed("network").request
    verify(r !== null && r.resource === "addon_info", "the re-read runs: " + launchLog())
    compare([r.priority, r.kind, r.reread, Model.laneOf(r)], ["background", "view", true, "network"])
    compare(runs("info").length, launches + 1)
    compare(words(lastRun("info").command), ["info", "--changelog", "--", "gh:o/foo"])
    verify(lastRun("info").command.indexOf("Reading about Foo (bar widget)") !== -1, JSON.stringify(lastRun("info").command))
    compare(service.addonInfo.data, first, "the page keeps what it showed while the re-read runs")
    compare(service.addonInfo.failed, "")
    answer(lastRun("info"), infoOf("Second"))
    verify(service.addonInfo.data !== first, "the answer replaces it")
    compare(service.addonInfo.selection.ref, "gh:o/foo")
  }

  // A re-read that fails keeps what the page showed, raises no card, and says so once in
  // the shell's log.
  function test_a_failed_re_read_keeps_the_page() {
    ready(0)
    openOn("bar@DP-1", "search", ["errors", "history", "list"])
    pageRead(infoOf("First"))
    var first = service.addonInfo.data
    ring()
    settle(["local"])
    ignoreWarning(/^omaddons: Reading about Foo: /)
    failOnWarning(/Reading about Foo/)
    answer(lastRun("info"), failure("info", "source_unreachable", "GitHub did not answer"))
    compare(service.addonInfo.data, first)
    compare(service.addonInfo.failed, "")
    compare(service.lastError, null, "no failure card")
  }

  // A page whose first read failed: the re-read's answer takes the failure's place.
  function test_a_re_read_replaces_a_first_read_that_failed() {
    ready(0)
    openOn("bar@DP-1", "search", ["errors", "history", "list"])
    pageRead(failure("info", "source_unreachable", "GitHub did not answer"))
    verify(service.addonInfo.failed !== "", "the first read failed")
    ring()
    settle(["local"])
    compare(service.laneNamed("network").request.priority, "background")
    answer(lastRun("info"), infoOf("Second"))
    verify(service.addonInfo.data !== null)
    compare(service.addonInfo.failed, "")
    compare(service.lastError, null, "the failure card went with it")
  }

  // A re-read is nothing the player waits on: no activity in the bar, nothing to stop.
  function test_a_re_read_shows_no_activity() {
    ready(0)
    openOn("bar@DP-1", "search", ["errors", "history", "list"])
    pageRead(infoOf("First"))
    ring()
    settle(["local"])
    compare(service.laneNamed("network").request.resource, "addon_info")
    compare(service.activity, null)
    compare(service.cancelActivity(), false)
  }

  // A page whose first read is still on its way asks again as its own read, so its
  // failure stays the page's to show.
  function test_a_change_while_the_page_reads_asks_as_the_page() {
    ready(0)
    openOn("bar@DP-1", "search", ["errors", "history", "list"])
    verify(service.readAddonInfo("gh:o/foo", "Foo"))
    ring()
    var queued = service.queues.network.filter(function(q) { return q.resource === "addon_info" })
    compare(queued.length, 1, "asked again: " + launchLog())
    compare([queued[0].priority, queued[0].reread === true], ["user", false])
  }

  // A closed page's addon is never read again.
  function test_a_closed_page_is_not_read_again() {
    ready(0)
    openOn("bar@DP-1", "search", ["list"])
    pageRead(infoOf("First"))
    service.clearAddonInfo()
    var launches = runs("info").length
    ring()
    settle()
    compare(runs("info").length, launches)
  }

  // With the panel closed a change reads no page; the open reads it once, and an open
  // with no change since reads it no more.
  function test_a_page_held_while_closed_is_read_when_the_panel_opens() {
    ready(0)
    var shown = ["errors", "history", "list"]
    openOn("bar@DP-1", "search", shown)
    pageRead(infoOf("First"))
    service.setPanelOpen("bar@DP-1", false)
    var launches = runs("info").length
    ring()
    settle()
    compare(runs("info").length, launches, "closed: no page read")
    verify(service.addonInfoStale)
    openOn("bar@DP-1", "search", shown)
    compare(runs("info").length, launches + 1, "the open reads the page: " + launchLog())
    compare(service.addonInfoStale, false)
    service.setPanelOpen("bar@DP-1", false)
    openOn("bar@DP-1", "search", shown)
    compare(runs("info").length, launches + 1, "no change since: no read")
  }

  // The full network lane takes no re-read: the page keeps its answer, no card is
  // raised, and the lane's own warning says what was dropped.
  function test_a_re_read_the_full_network_lane_refuses_changes_nothing() {
    ready(0)
    openOn("bar@DP-1", "search", ["list"])
    pageRead(infoOf("First"))
    var first = service.addonInfo.data
    fillNetworkLane()
    ignoreWarning("omaddons: the network lane is full; dropped addon_info")
    ring()
    compare([service.addonInfo.data, service.addonInfo.failed], [first, ""])
    compare(service.lastError, null)
  }

  // omad-8c50i.74: a `list -v` whose settings facts a folder kept unknown (null) offers
  // Restore its settings as rc.4 did, and the shell's log says so once per client in a
  // session, so "Restore shows on an addon with no settings" can be told from a bug.
  function test_unknown_settings_facts_are_logged_once_per_client() {
    ready(0)
    ignoreWarning(/^omaddons: settings facts unknown for retail \(a folder could not be listed\); offering restore$/)
    failOnWarning(/settings facts unknown/)
    var addon = { "name": "Foo", "version": "v1", "ref": "gh:o/foo", "pinned": false, "state": "ok", "reason": "explicit",
      "required_by": [], "orphan": false, "latest": { "version": "v1", "status": "current" }, "folders": ["Foo"], "drift": { "state": "clean" },
      "settings_backed_up": false, "settings_saved": null }
    var unknown = function() {
      return envelope("list", { "targets": [{ "id": "retail", "key": "01M8Q2RRRRRRRRRRRRRRRRRRRR", "label": "retail", "counts": { "unmanaged": 0 },
        "restorable_backups": 1, "backed_up_folders": [], "addons": [addon] }] })
    }
    verify(service.readView("installed"))
    answer(lastRun("list"), unknown())
    compare([service.lists.targets[0].settingsUnknown, service.settingsUnknownWarned], [true, ["retail"]])
    // Read again in the same session: nothing more is logged.
    service.setPanelOpen("bar@DP-1", true)
    answer(lastRun("status"), statusEnvelope(0))
    answer(lastRun("errors"), envelope("errors", { "targets": [] }))
    answer(lastRun("status"), statusEnvelope(0))
    bell().process.emitStdout("doorbell.json")
    wait(50)
    answer(lastRun("status"), statusEnvelope(0))
    answer(lastRun("list"), unknown())
    compare(runs("list").length, 2)
    compare(service.settingsUnknownWarned, ["retail"])
  }

  function test_a_mutation_without_a_binary_says_so() {
    ready(0)
    ProcessRegistry.missingBinary = true
    service.run("update_all", {}, "Update all")
    wait(20)
    compare(service.phase, "missing")
    compare(service.lastError.code, "missing")
    compare(service.action, null)
  }

  // ---- deadlines and termination

  function test_a_network_read_with_progress_outlives_the_deadline_and_a_silent_one_does_not() {
    ready(0)
    service.check()
    var launch = lastRun("outdated")
    for (var i = 0; i < 8; i++) {
      wait(100)
      launch.process.emitStderr(JSON.stringify({ "event": "progress", "phase": "fetch", "message": "gh:o/a", "current": i, "total": 8 }))
    }
    compare(launch.process.signals, [])
    compare(service.outcomes.check, undefined)
    wait(500)
    compare(service.outcomes.check, "timeout")
  }

  function test_a_check_longer_than_the_local_deadline_is_not_killed() {
    make({ "localDeadlineMs": 100, "networkDeadlineMs": 1000 })
    ready(0)
    service.check()
    var launch = lastRun("outdated")
    wait(300)
    compare(launch.process.signals, [])
    launch.process.finish(0, envelope("outdated", { "targets": [] }))
    compare(service.outcomes.check, "ok")
  }

  function test_a_read_that_ignores_sigterm_is_killed_after_the_grace_and_holds_its_lane() {
    ready(0)
    service.readList()
    var launch = lastRun("list")
    launch.process.ignoreTerm = true
    service.refresh()
    var statuses = runs("status").length
    wait(450)
    compare(launch.process.signals, [15])
    // The lane stays busy: the queued status waits for the child to really exit.
    compare(runs("status").length, statuses)
    wait(150)
    compare(service.outcomes.list, "timeout")
    compare(runs("status").length, statuses + 1)
  }

  // ---- IPC, show and reinstall

  function test_state_has_the_documented_shape() {
    ready(4)
    var state = JSON.parse(service.stateJson())
    compare(Object.keys(state).sort(), ["action", "activity", "bar", "binary", "cards", "confirm", "contextGeneration", "contractMin",
      "contractVersion", "lanes", "lastPreview", "lastRefreshMs", "lastResult", "panel", "panelOpen", "phase", "session", "summary",
      "toolVersion", "widgetVersion"])
    compare([state.confirm, state.lastPreview, state.activity, state.cards], [null, null, null, []])
    // The session it runs omaddons in, the five names `omarchy status` compares.
    compare(Object.keys(state.session).sort(), ["HOME", "XDG_CACHE_HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME"])
    // What the activity bar says, in words (1n2p.18).
    service.check()
    var checking = JSON.parse(service.stateJson()).activity
    compare([checking.kind, checking.text, checking.cancellable], ["check", "Checking for updates…", true])
    service.cancelActivity()
    // The open panel's scope, view, page depth, sheet and zoom; null while none is open.
    compare(state.panel, null)
    service.panelState = { "scope": "retail", "view": "updates", "stackDepth": 0, "sheet": null, "zoomed": false, "textZoom": 1 }
    service.setPanelOpen("p", true)
    compare(JSON.parse(service.stateJson()).panel.scope, "retail")
    service.setPanelOpen("p", false)
    compare(JSON.parse(service.stateJson()).panel, null)
    // A check runs on the network lane: `checking` says so (the hero's spinner).
    verify(!service.checking)
    compare(state.phase, "ok")
    compare(state.bar.badge, 4)
    compare(state.binary, "omaddons")
    // The binary's version and contract from its last status, and this panel's minimum.
    compare([state.toolVersion, state.contractVersion, state.contractMin], [Versions.TOOL_VERSION, Versions.CONTRACT, Model.CONTRACT_MIN])
    compare(Object.keys(state.lanes).sort(), ["local", "mutation", "network"])
    compare(state.lanes.mutation, { "running": null, "queued": 0 })
    verify(state.lastRefreshMs > 0)
  }

  // omad-widget-plugin-3bcbh.4: Omarchy's plugin commands update the panel; it has no
  // way to reinstall itself.
  function test_the_panel_never_reinstalls_itself() {
    compare(typeof service.reinstallWidget, "undefined")
    compare(typeof service.selfUpdatedFor, "undefined")
    compare(ProcessRegistry.detached.length, 0)
  }

  // ---- the clipboard (omad-phcg, UX-36)

  // The clipboard's launches: each copy is a wl-copy process of its own.
  function copyLaunches() {
    return ProcessRegistry.launches.filter(function(l) { return l.command[0] === "wl-copy" })
  }

  // A copy runs wl-copy with the text on its standard input, then that input closed, and
  // never in its argv, which /proc shows every local account (omad-widget-plugin-3bcbh.5);
  // in a process of its own, never detached and on no lane; and answers `done` once,
  // with wl-copy's own exit.
  function test_a_copy_answers_with_wl_copys_exit_code() {
    ready(0)
    var lanes = JSON.stringify(JSON.parse(service.stateJson()).lanes)
    var cases = [["exit 0 is copied", 0, true], ["exit 1 is not (no display)", 1, false], ["a crash is not", 9, false]]
    for (var i = 0; i < cases.length; i++) {
      var answers = []
      var text = "a; rm -rf ~ | x " + i
      var runsBefore = runs().length
      compare(service.copyCommand(text, function(ok) { answers.push(ok) }), true, cases[i][0])
      var copies = copyLaunches()
      var copy = copies[copies.length - 1]
      compare(copy.command, ["wl-copy", "--type", "text/plain"], cases[i][0] + ": no text in the argv")
      compare(copy.process.stdinEnabled, true, cases[i][0] + ": its input open for the text")
      tryCompare(copy.process, "written", text, 1000, cases[i][0] + ": the text on its input")
      verify(copy.process.stdinClosed, cases[i][0] + ": then its end")
      compare(answers, [], cases[i][0] + ": nothing said before wl-copy answers")
      copies[copies.length - 1].process.exit(cases[i][1], cases[i][1] === 9 ? 1 : 0)
      compare(answers, [cases[i][2]], cases[i][0])
      wait(0)
      compare(answers, [cases[i][2]], cases[i][0] + ": answered once")
      compare(runs().length, runsBefore, cases[i][0] + ": no omaddons run")
    }
    compare(copyLaunches().length, 3)
    compare(Quickshell.detachedCommands, [])
    compare(ProcessRegistry.detached.length, 0)
    compare(JSON.stringify(JSON.parse(service.stateJson()).lanes), lanes, "no lane ran or queued a copy")
  }

  function test_a_copy_with_wl_copy_missing_says_it_was_not_copied() {
    ready(0)
    var answers = []
    ProcessRegistry.missingBinary = true
    compare(service.copyCommand("omaddons omarchy install", function(ok) { answers.push(ok) }), true)
    compare(copyLaunches().length, 1)
    tryVerify(function() { return answers.length === 1 }, 1000, "wl-copy's absence is answered")
    compare(answers, [false])
    ProcessRegistry.missingBinary = false
    // The phase is the binary's, never wl-copy's.
    compare(service.phase, "ok")
  }

  function test_a_copy_wl_copy_never_answers_is_not_copied_by_its_deadline() {
    make({ "copyDeadlineMs": 80 })
    ready(0)
    var answers = []
    var copy = null
    var runningAtAnswer = null
    service.copyCommand("x", function(ok) { answers.push(ok); runningAtAnswer = copy.process.running })
    copy = copyLaunches()[0]
    wait(20)
    verify(copy.process.running, "started, not answered yet")
    compare(answers, [])
    tryVerify(function() { return answers.length === 1 }, 1000, "the deadline answers")
    compare(answers, [false])
    compare(runningAtAnswer, false, "the child is stopped before the answer")
    // The copier is gone with its child: nothing answers twice.
    wait(20)
    compare(answers, [false])
  }

  function test_a_copy_of_nothing_runs_nothing_and_says_nothing() {
    var answers = []
    var cases = [["empty", ""], ["a NUL", "a\u0000b"], ["not a string", 7], ["null", null]]
    for (var i = 0; i < cases.length; i++) {
      compare(service.copyCommand(cases[i][1], function(ok) { answers.push(ok) }), false, cases[i][0])
    }
    wait(20)
    compare([copyLaunches().length, answers.length], [0, 0])
  }

  // A copy waits behind no request: a read still running on every lane changes nothing.
  function test_a_copy_waits_behind_no_lane() {
    service.refresh()
    verify(lastRun("status").process.running, "status still running")
    var answers = []
    compare(service.copyCommand("x"), true, "no callback is fine")
    service.copyCommand("y", function(ok) { answers.push(ok) })
    var copies = copyLaunches()
    compare(copies.length, 2)
    copies[1].process.exit(0)
    compare(answers, [true])
    verify(lastRun("status").process.running, "the read is untouched")
  }

  // ---- Lua errors a client does not record (omad-8c50i.20)

  // A client that records no Lua errors asks for no `errors` read: no card above the
  // views offers BugGrabber any more, and the Errors view reads its own. Its errors read
  // again when stale, as before.
  function test_a_client_that_records_no_errors_asks_for_no_errors_read() {
    var env = JSON.parse(statusEnvelope(0))
    env.data.targets[0].errors = { "capture": "none", "state": "ok", "coverage": "complete", "new": 0, "total": 0, "addons": 0,
      "top_addons": [] }
    answer(lastRun("status"), JSON.stringify(env))
    compare(service.phase, "ok")
    compare(service.targets[0].errors.capture, "none")
    answer(lastRun("backup"), envelope("backup create", { "targets": [] }))
    answer(lastRun("status"), JSON.stringify(env))
    wait(50)
    compare(runs("errors").length, 0, "no errors read")
    compare(service.errors, null)
    // Stale: that client's own errors read again, by its id.
    env.data.targets[0].errors.state = "stale"
    service.refresh()
    answer(lastRun("status"), JSON.stringify(env))
    tryVerify(function() { return runs("errors").length === 1 }, 1000, "the stale client's errors read again")
    compare(words(runs("errors")[0].command), ["errors", "--limit", "10", "-t", "retail"])
  }

  // ---- the editor (omad-8c50i.16)

  function editorLaunches() {
    return ProcessRegistry.launches.filter(function(l) { return l.command[0] === "omarchy-launch-editor" })
  }

  // config.toml opens through Omarchy's own launcher, in a process of its own on no lane,
  // never detached: `done` hears true once it started, never waiting for its exit, and a
  // launcher that started is never stopped (it becomes the editor), even past the
  // deadline. Once it ends on its own, nothing of it is left.
  function test_the_editor_launcher_answers_on_its_start_and_is_never_stopped() {
    make({ "copyDeadlineMs": 80 })
    ready(0)
    var lanes = JSON.stringify(JSON.parse(service.stateJson()).lanes)
    var runsBefore = runs().length
    var answers = []
    var path = "/home/fixture/.config/omaddons/config.toml"
    compare(service.openInEditor(path, function(ok) { answers.push(ok) }), true)
    var launches = editorLaunches()
    compare(launches.length, 1)
    compare(launches[0].command, ["omarchy-launch-editor", path])
    compare(launches[0].stdinEnabled, false, "it is given no input")
    tryVerify(function() { return answers.length === 1 }, 1000, "its start is answered")
    compare(answers, [true])
    wait(160)
    compare(answers, [true], "answered once, the deadline past")
    verify(launches[0].process.running, "a launcher that started runs on")
    compare(launches[0].process.signals, [], "and is never signalled")
    launches[0].process.exit(0)
    tryVerify(function() { return ProcessRegistry.processes.indexOf(launches[0].process) === -1 }, 1000, "gone once it ended")
    compare(answers, [true])
    compare(runs().length, runsBefore, "no omaddons run")
    compare(Quickshell.detachedCommands, [])
    compare(ProcessRegistry.detached.length, 0)
    compare(JSON.stringify(JSON.parse(service.stateJson()).lanes), lanes, "no lane ran or queued it")
  }

  // Any exit after a start is still opened: the launcher execs the editor or a terminal,
  // so its status says nothing about the editor.
  function test_the_editor_launcher_that_fails_after_its_start_still_opened() {
    ready(0)
    var answers = []
    service.openInEditor("/c/config.toml", function(ok) { answers.push(ok) })
    var launch = editorLaunches()[0]
    tryVerify(function() { return answers.length === 1 }, 1000)
    launch.process.exit(1)
    wait(20)
    compare(answers, [true])
  }

  // The view says it on the row; the shell's log says it once, naming the launcher and
  // the path (omad-8c50i.45), so "Open config.toml does nothing" can be told from an
  // editor that started and failed on its own.
  function test_the_editor_launcher_missing_is_said() {
    ready(0)
    var answers = []
    var said = /^omaddons: the editor launcher didn't start: omarchy-launch-editor \/c\/config\.toml$/
    ignoreWarning(said)
    failOnWarning(/the editor launcher didn't start/)
    ProcessRegistry.missingPrograms = ["omarchy-launch-editor"]
    compare(service.openInEditor("/c/config.toml", function(ok) { answers.push(ok) }), true)
    compare(editorLaunches().length, 1)
    tryVerify(function() { return answers.length === 1 }, 1000, "its absence is answered")
    compare(answers, [false])
    var launch = editorLaunches()[0]
    tryVerify(function() { return ProcessRegistry.processes.indexOf(launch.process) === -1 }, 1000, "the launcher goes")
    ProcessRegistry.missingPrograms = []
    compare(service.phase, "ok", "the phase is the binary's, never the editor's")
    compare(service.openInEditor("/c/config.toml"), true, "no callback is fine")
  }

  // ---- Browse: the desktop's folder chooser (omad-8c50i.70)

  function pickerLaunches() {
    return ProcessRegistry.launches.filter(function(l) { return l.command[0] === "omarchy-file-select" })
  }

  // The chooser runs its fixed argv in a process of its own on no lane, given no input;
  // `pickingFolder` is true from its start to its answer, which comes once: the folder
  // printed on exit 0, "none" on exit 1, the player's decision, said nowhere.
  function test_browse_answers_the_folder_picked_or_none() {
    ready(0)
    var lanes = JSON.stringify(JSON.parse(service.stateJson()).lanes)
    var runsBefore = runs().length
    failOnWarning(/the folder chooser failed/)
    var answers = []
    compare(service.pickFolder(function(path, how) { answers.push([path, how]) }), true)
    verify(service.pickingFolder, "the panel steps aside from the start")
    compare(service.pickFolder(function(path, how) { answers.push(["second", how]) }), false, "one chooser at a time")
    var launches = pickerLaunches()
    compare(launches.length, 1)
    compare(launches[0].command, ["omarchy-file-select", "--directory", "--title", "Choose the game's folder"])
    compare(launches[0].stdinEnabled, false, "it is given no input")
    launches[0].process.finish(0, "/srv/World of Warcraft\n")
    tryVerify(function() { return answers.length === 1 }, 1000, "the folder is answered")
    compare(answers, [["/srv/World of Warcraft", ""]])
    verify(!service.pickingFolder, "the panel takes the keys again")
    tryVerify(function() { return ProcessRegistry.processes.indexOf(launches[0].process) === -1 }, 1000, "the chooser goes")
    // Closed with no folder: none, in either order of its exit and its output's end.
    for (var order = 0; order < 2; order++) {
      compare(service.pickFolder(function(path, how) { answers.push([path, how]) }), true)
      pickerLaunches()[pickerLaunches().length - 1].process.finish(1, "", order === 0 ? "streamFirst" : "")
      tryVerify(function() { return answers.length === 2 + order }, 1000)
      compare(answers[answers.length - 1], ["", "none"])
    }
    verify(!service.pickFailed, "a cancel is no failure")
    compare(runs().length, runsBefore, "no omaddons run")
    compare(Quickshell.detachedCommands, [])
    compare(JSON.stringify(JSON.parse(service.stateJson()).lanes), lanes, "no lane ran or queued it")
  }

  // A chooser that never opened (exit 2, a missing tool, no start in time) or printed more
  // than a path is a failure: said once in the shell's log, answered "failed", and Browse
  // is not offered again (`pickFailed`).
  function test_browse_failures_are_said_and_end_browse() {
    var path = "/" + "x".repeat(Model.PATH_MAX_BYTES)
    var cases = [
      ["exit 2", function(p) { p.finish(2, "") }, /^omaddons: the folder chooser failed: exit 2$/],
      ["a path of 4,097 bytes", function(p) { p.finish(0, path + "\n") }, /^omaddons: the folder chooser failed: its answer is longer than a path$/],
      ["the tool missing", null, /^omaddons: the folder chooser failed: didn't start$/],
    ]
    for (var i = 0; i < cases.length; i++) {
      make({ "copyDeadlineMs": 80 }, cases[i][1] ? [] : ["omarchy-file-select"])
      ready(0)
      ignoreWarning(cases[i][2])
      var answers = []
      compare(service.pickFolder(function(p, how) { answers.push([p, how]) }), true, cases[i][0])
      var launch = pickerLaunches()[0]
      if (cases[i][1]) cases[i][1](launch.process)
      tryVerify(function() { return answers.length === 1 }, 1000, cases[i][0] + " is answered")
      compare(answers, [["", "failed"]], cases[i][0])
      verify(!service.pickingFolder, cases[i][0])
      verify(service.pickFailed, cases[i][0] + ": Browse goes for the session")
      tryVerify(function() { return ProcessRegistry.processes.indexOf(launch.process) === -1 }, 1000, cases[i][0] + ": the chooser goes")
      compare(service.phase, "ok", cases[i][0] + ": the phase is the binary's, never the chooser's")
    }
  }

  // The bar's panel steps aside while the chooser is open, and takes the keys back once
  // it answered; the frame offers Browse only on a shell whose panel can.
  function test_the_panel_steps_aside_while_the_chooser_is_open() {
    ready(0)
    var widget = barWidgetComponent.createObject(testCase, { "svc": service })
    verify(widget !== null)
    try {
      var panel = findChild(widget, "panel")
      var view = findChild(widget, "view")
      verify(!panel.yielding)
      verify(view.shellYields, "this shell's panel can step aside")
      verify(view.canPick)
      service.pickFolder(function() {})
      verify(panel.yielding, "the chooser takes the keyboard and the pointer")
      pickerLaunches()[0].process.finish(1, "")
      tryVerify(function() { return !panel.yielding }, 1000, "the keys come back")
      verify(view.canPick)
      service.pickFailed = true
      verify(!view.canPick, "a chooser that failed is not offered again")
    } finally {
      widget.destroy()
    }
  }

  // omad-8c50i.94: zoomed (`z`), the panel would cover the chooser, which opens in the
  // middle of the screen, and `z` would reach the chooser: so the panel steps down to its
  // own size while the chooser is open, and fills the screen again after every kind of
  // answer (a folder, a cancel, a failure, the deadline, the tool missing), before the box
  // that asked hears it. Not zoomed, it stays so.
  function test_a_zoomed_panel_steps_down_while_the_chooser_is_open() {
    var answers = [
      ["a folder", function(p) { p.finish(0, "/srv/World of Warcraft\n") }, ["/srv/World of Warcraft", ""]],
      ["closed with none", function(p) { p.finish(1, "") }, ["", "none"]],
      ["exit 2", function(p) { p.finish(2, "") }, ["", "failed"]],
      // The deadline: no answer in time, the chooser stopped.
      ["no answer in time", function(p) {}, ["", "failed"]],
    ]
    for (var i = 0; i < answers.length; i++) {
      for (var zoomed of [true, false]) {
        var what = answers[i][0] + (zoomed ? ", zoomed" : ", not zoomed")
        make({ "copyDeadlineMs": 80, "pickDeadlineMs": 120 })
        ready(0)
        if (answers[i][2][1] === "failed") ignoreWarning(/^omaddons: the folder chooser failed: /)
        var widget = barWidgetComponent.createObject(testCase, { "svc": service })
        try {
          var panel = findChild(widget, "panel")
          var view = findChild(widget, "view")
          view.zoomed = zoomed
          var heard = []
          service.pickFolder(function(path, how) { heard.push([path, how, view.zoomed]) })
          compare([view.zoomed, panel.yielding], [false, true], what + ": its own size while the chooser is open")
          answers[i][1](pickerLaunches()[pickerLaunches().length - 1].process)
          tryVerify(function() { return heard.length === 1 }, 1000, what + ": answered")
          compare(JSON.stringify(heard[0]), JSON.stringify(answers[i][2].concat([zoomed])), what + ": the zoom back before the box hears it")
          compare([view.zoomed, panel.yielding, widget.unzoomedForPick], [zoomed, false, false], what + ": as it was")
        } finally {
          widget.destroy()
        }
      }
    }
    // The chooser missing: its start deadline answers, and the zoom comes back then too.
    make({ "copyDeadlineMs": 80 }, ["omarchy-file-select"])
    ready(0)
    ignoreWarning(/^omaddons: the folder chooser failed: didn't start$/)
    widget = barWidgetComponent.createObject(testCase, { "svc": service })
    try {
      view = findChild(widget, "view")
      view.zoomed = true
      heard = []
      service.pickFolder(function(path, how) { heard.push(how) })
      tryVerify(function() { return heard.length === 1 }, 1000, "the tool missing: answered")
      compare([heard[0], view.zoomed, widget.unzoomedForPick], ["failed", true, false], "the tool missing: zoomed again")
    } finally {
      widget.destroy()
    }
  }

  // omad-8c50i.94: the panel closed while the chooser is open, then opened again, is as
  // the answer left it: zoomed again, its zoom kept over a close as before (memory only).
  // A zoom by the panel's own button while the chooser is open stands.
  function test_the_zoom_given_back_survives_a_close_and_a_zoom_meanwhile() {
    ready(0)
    var widget = barWidgetComponent.createObject(testCase, { "svc": service })
    try {
      var view = findChild(widget, "view")
      widget.opened = true
      view.zoomed = true
      service.pickFolder(function() {})
      compare(view.zoomed, false)
      widget.opened = false
      pickerLaunches()[0].process.finish(1, "")
      tryVerify(function() { return !service.pickingFolder }, 1000)
      widget.opened = true
      compare([view.zoomed, widget.unzoomedForPick], [true, false], "zoomed again, reopened")
      // Not zoomed when asked, zoomed by its button meanwhile: it stays zoomed.
      view.zoomed = false
      service.pickFolder(function() {})
      view.zoomed = true
      pickerLaunches()[pickerLaunches().length - 1].process.finish(1, "")
      tryVerify(function() { return !service.pickingFolder }, 1000)
      compare(view.zoomed, true, "the player's own zoom stands")
    } finally {
      widget.destroy()
    }
  }

  function test_the_editor_opens_nothing_but_an_absolute_path() {
    var answers = []
    var cases = [["empty", ""], ["relative", "config.toml"], ["a newline", "/a\nb"], ["a flag", "-x"], ["not a string", 7], ["null", null]]
    for (var i = 0; i < cases.length; i++) {
      compare(service.openInEditor(cases[i][1], function(ok) { answers.push(ok) }), false, cases[i][0])
    }
    wait(20)
    compare([editorLaunches().length, answers.length], [0, 0])
  }

  function test_show_summons_the_widget_by_its_id() {
    var calls = []
    service.shell = { "summon": function(id, payload) { calls.push([id, payload]); return true } }
    compare(service.show("updates"), "ok")
    compare(calls, [[Model.PLUGIN_ID, ""]])
    compare(service.requestedView, "updates")
    compare(Quickshell.detachedCommands, [])
    service.shell = null
    service.show("issues")
    compare(Quickshell.detachedCommands, [["omarchy-shell", "shell", "summon", Model.PLUGIN_ID, "{}"]])
  }

  function test_the_service_is_in_the_store_until_destroyed() {
    compare(Store.get(), service)
    service.destroy()
    service = null
    wait(0)
    compare(Store.get(), null)
  }

  // ---- an install's failure names the addon as the view showed it (omad-8c50i.85)

  // `run`'s addon rides on the spec, never a slot: the argv is the same with it or
  // without, and the failure card's title names it, where the ref's own name ("baz")
  // stood before. A run without one keeps the ref's name.
  function test_an_install_failure_names_the_addon_the_view_showed() {
    ready(0)
    var refusal = JSON.parse(Fixtures.text("install-wrong-flavor"))
    refusal.error.details.target = "retail"
    var titles = []
    var argvs = []
    for (var i = 0; i < 2; i++) {
      var named = i === 0
      compare(service.run("install", { "target": "retail", "ref": "gh:o/baz" }, "Install Baz", [], undefined, undefined,
        named ? "Baz" : undefined), "")
      var launch = lastRun("install")
      verify(launch.command.indexOf("--dry-run") !== -1, "the install's preview")
      argvs.push(launch.command.slice())
      launch.process.finish(3, JSON.stringify(refusal))
      titles.push(service.lastError.title)
      service.dismissError()
    }
    // This status names no client by a player name, so the client is its id.
    compare(titles, ["Baz has no version for retail", "baz has no version for retail"])
    compare(JSON.stringify(argvs[0]), JSON.stringify(argvs[1]), "the name is never in the argv")
  }

  // ---- a restore or an undo the backup can't do (omad-8c50i.63)

  // A one-addon restore whose addon neither side holds settings of: the card in its own
  // words, read from the panel's argv (its own flags first), and its read fix a way, the
  // CLI's command kept for Copy command.
  function test_a_restore_failure_is_worded_from_the_panels_own_argv() {
    ready(0)
    var backup = JSON.parse(Fixtures.text("restore-gone")).error.details.prefix
    compare(service.run("restore_addon", { "target": "retail", "addon": "!BugGrabber", "backup": backup }, "Restore !BugGrabber's settings"), "")
    var launch = lastRun("backup")
    compare(words(launch.command).slice(0, 2), ["backup", "restore"])
    verify(launch.command.indexOf("--dry-run") !== -1, "the restore's preview")
    launch.process.finish(3, Fixtures.text("restore-addon-nothing"))
    compare(service.lastError.title, "That backup has no settings for !BugGrabber")
    var fix = service.lastError.fixes[0]
    compare(JSON.stringify([fix.label, fix.go, fix.hidden === true, fix.command]), JSON.stringify(["Show retail's backups",
      { "kind": "view", "view": "backups", "target": "retail" }, false, "omaddons backup list -t retail -v"]))
  }

  // A backup gone since it was read, and two undos undo cannot do: each card's title, and
  // its fix the way to the view that answers it.
  function test_a_gone_backup_and_two_undos() {
    ready(0)
    var gone = JSON.parse(Fixtures.text("restore-gone")).error.details.prefix
    var run = "01M8Q2VA7K3N5P8R1T4W6X9Y0Z"
    var cases = [
      ["restore", { "target": "retail", "backup": gone }, "backup", "restore-gone", "That backup is gone", "Show retail's backups", "backups"],
      ["undo_run", { "run": run }, "undo", "undo-a-backup", "That change can't be undone", "Show the backups", "backups"],
      ["undo_run", { "run": run }, "undo", "undo-a-setting", "That change can't be undone", "Open History", "history"],
    ]
    for (var i = 0; i < cases.length; i++) {
      var c = cases[i]
      compare(service.run(c[0], c[1], "Test"), "", c[3])
      var launch = lastRun(c[2])
      verify(launch.command.indexOf("--dry-run") !== -1, c[3] + ": the preview")
      launch.process.finish(3, Fixtures.text(c[3]))
      var fix = service.lastError.fixes[0]
      compare(JSON.stringify([service.lastError.title, fix.label, fix.go.view]), JSON.stringify([c[4], c[5], c[6]]), c[3])
      service.dismissError()
    }
  }

  // ---- how a change ended, for the view that asked (omad-8c50i.54)

  // A `done` that records each answer, `[ok, line, how]`.
  function hearer() {
    var heard = []
    var done = function(ok, line, how) { heard.push([ok, line, how]) }
    return { "heard": heard, "done": done }
  }

  readonly property string fromGhFailed: "Couldn't get a token from gh. gh isn't installed here, or isn't logged in to GitHub."

  // Use the gh login over the binary's own answers: stored, and each way gh gives no token.
  function test_use_the_gh_login_answers_its_done_once() {
    ready(0)
    var h = hearer()
    compare(service.run("auth_from_gh", {}, "Use the gh login for GitHub", undefined, undefined, h.done), "")
    var launch = lastRun("auth")
    compare(words(launch.command), ["auth", "github", "--from-gh"])
    answer(launch, Fixtures.text("auth-from-gh"))
    compare(JSON.stringify(h.heard), JSON.stringify([[true, "GitHub token stored from the gh login", "ok"]]))
    compare(service.lastResult.line, "GitHub token stored from the gh login")
    var FAILED = [["auth-from-gh-missing", 1], ["auth-from-gh-logged-out", 1], ["auth-from-gh-not-a-token", 2]]
    for (var i = 0; i < FAILED.length; i++) {
      answer(lastRun("status"), statusEnvelope(0))
      var each = hearer()
      compare(service.run("auth_from_gh", {}, "Use the gh login for GitHub", undefined, undefined, each.done), "")
      lastRun("auth").process.finish(FAILED[i][1], Fixtures.text(FAILED[i][0]))
      compare(JSON.stringify(each.heard), JSON.stringify([[false, fromGhFailed, "failed"]]), FAILED[i][0])
      compare([service.lastError.title, service.lastError.fixText, service.lastError.buttons.length],
        ["Couldn't get a token from gh", "", 0], FAILED[i][0] + ": no command line, no button")
      // Try again keeps the change, never the view's answer.
      verify(service.lastError.retry !== null && !service.lastError.retry.hasOwnProperty("done"), FAILED[i][0])
    }
  }

  // A change the binary never ran: missing, too old a contract, refused before it ran, or
  // answered after the binary changed. Each hears it once.
  function test_a_change_that_never_ran_answers_its_done() {
    ready(0)
    // The binary missing.
    var h = hearer()
    ProcessRegistry.missingPrograms = ["omaddons"]
    service.run("auth_clear", {}, "Forget the GitHub token", undefined, undefined, h.done)
    tryVerify(function() { return h.heard.length === 1 }, 1000, "a missing binary is answered")
    compare([h.heard[0][0], h.heard[0][1], h.heard[0][2]], [false, service.lastError.message, "failed"])
    verify(h.heard[0][1] !== "")
    ProcessRegistry.missingPrograms = []
    make()
    ready(0)
    // Too old a contract.
    h = hearer()
    service.run("auth_clear", {}, "Forget the GitHub token", undefined, undefined, h.done)
    answer(lastRun("auth"), envelope("auth github", { "configured": false, "source": "none", "dry_run": false }, { "schema_version": "1.1" }))
    compare(JSON.stringify(h.heard), JSON.stringify([[false, "omaddons is older than this panel needs", "failed"]]))
    make()
    ready(0)
    // Queued behind a running change, then the binary changed: refused before it ran.
    service.templates = Object.assign({}, Model.COMMANDS, fixtureTemplates)
    compare(service.run("update_all", {}, "Update all"), "")
    var running = lastRun("update")
    h = hearer()
    service.run("auth_clear", {}, "Forget the GitHub token", undefined, undefined, h.done)
    compare(h.heard.length, 0, "queued")
    service.applySettings({ "binary": "/opt/other/omaddons" })
    running.process.finish(0, envelope("update", { "targets": [], "summary": {} }))
    tryVerify(function() { return h.heard.length === 1 }, 1000, "refused before it ran")
    compare([h.heard[0][0], h.heard[0][2]], [false, "failed"])
    compare(runs("auth").length, 0)
    make()
    ready(0)
    // Answered after the binary changed: too late to show.
    h = hearer()
    service.run("auth_clear", {}, "Forget the GitHub token", undefined, undefined, h.done)
    var late = lastRun("auth")
    service.applySettings({ "binary": "/opt/other/omaddons" })
    answer(late, Fixtures.text("auth-clear"))
    compare(JSON.stringify(h.heard), JSON.stringify([[false, "omaddons changed while this ran, so its answer isn't shown", "failed"]]))
  }

  // A `done` that throws is logged once, and the service carries on.
  function test_a_done_that_throws_is_logged_and_changes_nothing_else() {
    ready(0)
    ignoreWarning(/^omaddons: a change's answer reached no view/)
    service.run("auth_clear", {}, "Forget the GitHub token", undefined, undefined, function() { throw new Error("no view") })
    answer(lastRun("auth"), Fixtures.text("auth-clear"))
    compare(service.lastResult.line, "GitHub token forgotten")
    answer(lastRun("status"), statusEnvelope(0))
    compare(service.phase, "ok")
  }

  // Forget a client: its preview, No, then Yes, as the settings sheet runs it.
  function test_forget_a_client_answers_its_done_through_the_plan_sheet() {
    ready(0)
    service.refresh()
    answer(lastRun("status"), Fixtures.text("status-clients-missing"))
    var argv = ["omaddons", "targets", "rm", "anniversary"]
    var h = hearer()
    compare(service.runCliArgv(argv, "Forget Burning Crusade Anniversary", h.done), "")
    var preview = lastRun("targets")
    verify(preview.command.indexOf("--dry-run") !== -1, launchLog())
    answer(preview, Fixtures.text("targets-rm-preview"))
    verify(service.confirm !== null)
    compare(h.heard.length, 0, "the sheet is open")
    service.confirmNo()
    compare(JSON.stringify(h.heard), JSON.stringify([[false, "", "cancelled"]]))
    h = hearer()
    compare(service.runCliArgv(argv, "Forget Burning Crusade Anniversary", h.done), "")
    answer(lastRun("targets"), Fixtures.text("targets-rm-preview"))
    compare(service.confirmYes(), "")
    var bound = lastRun("targets")
    verify(bound.command.indexOf("--if-match") !== -1, launchLog())
    answer(bound, Fixtures.text("targets-rm"))
    compare(JSON.stringify(h.heard), JSON.stringify([[true, "Forgot Burning Crusade Anniversary", "ok"]]))
    compare(service.lastResult.line, "Forgot Burning Crusade Anniversary")
    // A preview that fails says its words.
    answer(lastRun("status"), Fixtures.text("status-clients-missing"))
    h = hearer()
    service.runCliArgv(argv, "Forget Burning Crusade Anniversary", h.done)
    answer(lastRun("targets"), failure("targets rm", "locked", "lock held", {}))
    compare(JSON.stringify(h.heard), JSON.stringify([[false, "omaddons is busy. Another change is running. Try again in a moment.", "failed"]]))
    // The binary turning too old while the sheet is open: the sheet goes, and says why.
    h = hearer()
    service.runCliArgv(argv, "Forget Burning Crusade Anniversary", h.done)
    answer(lastRun("targets"), Fixtures.text("targets-rm-preview"))
    verify(service.confirm !== null)
    service.refresh()
    answer(lastRun("status"), statusEnvelope(0, { "schema_version": "1.1" }))
    compare(service.confirm, null)
    compare(JSON.stringify(h.heard), JSON.stringify([[false, "omaddons is older than this panel needs", "failed"]]))
  }

  // The settings sheet's scan: its ask kept through a refresh queued after it, and its
  // answer named by it.
  function test_a_scan_from_settings_is_answered_by_its_ask() {
    ready(0)
    // A refresh holds the local lane, so the scan and a refresh after it queue.
    service.refresh()
    var held = lastRun("status")
    var ask = service.rescan()
    verify(ask > 0)
    service.refresh()
    var queued = service.queues.local.filter(function(q) { return q.resource === "status" })
    compare(queued.length, 1)
    compare([queued[0].template, queued[0].scanAsk, queued[0].priority], ["status_full", ask, "user"])
    answer(held, statusEnvelope(0))
    var scan = lastRun("status")
    verify(scan !== held)
    verify(scan.command.indexOf("--cached") === -1, "a full status: " + launchLog())
    answer(scan, Fixtures.text("status-clients-full"))
    compare(JSON.stringify(service.lastScan), JSON.stringify({ "ask": ask, "ok": true, "line": "" }))
    // A scan that fails says so, by its ask.
    var next = service.rescan()
    compare(next, ask + 1)
    lastRun("status").process.finish(1, failure("status", "io", "can't read", {}))
    compare([service.lastScan.ask, service.lastScan.ok], [next, false])
    verify(service.lastScan.line !== "")
    // A background refresh queued over the player's scan keeps it the player's.
    service.refresh()
    held = lastRun("status")
    var third = service.rescan()
    service.request({ "resource": "status", "template": "status", "priority": "background", "label": "Refreshing" })
    queued = service.queues.local.filter(function(q) { return q.resource === "status" })
    compare([queued.length, queued[0].template, queued[0].scanAsk, queued[0].priority], [1, "status_full", third, "user"])
    answer(held, statusEnvelope(0))
  }

  // The omaddons binary saved: whether it starts, from the first answer through it.
  function test_a_binary_saved_is_checked_by_its_first_answer() {
    ready(0)
    ProcessRegistry.missingPrograms = ["/nonexistent/omaddons"]
    service.applySettings({ "binary": "/nonexistent/omaddons" })
    tryVerify(function() { return service.binaryCheck !== null }, 1000, "the missing binary is answered")
    compare([service.binaryCheck.binary, service.binaryCheck.ok, service.binaryCheck.phase], ["/nonexistent/omaddons", false, "missing"])
    ProcessRegistry.missingPrograms = []
    service.applySettings({ "binary": "/opt/omaddons/omaddons" })
    answer(lastRun("status"), statusEnvelope(0))
    compare(JSON.stringify(service.binaryCheck), JSON.stringify({ "binary": "/opt/omaddons/omaddons", "ok": true,
      "version": Versions.TOOL_VERSION, "phase": "ok", "text": "" }))
  }
}
