import QtQuick
import QtTest
import Quickshell
import Quickshell.Io
import "../.."
import "../../Model.js" as Model
import "Versions.js" as Versions
import "Fixtures.js" as Fixtures

// The plan runner (M4-D28) over envelopes the real binary wrote (pipeline step 1's plan
// scenes, through the Fixtures.js step 4 generates): the Service on the mock Process,
// given what the views show of a `list` fixture, answered with the binary's previews and
// applies. The first three names are fixed: the slice-2 demo asserts them.
TestCase {
  id: testCase
  name: "Plans"

  property var service: null
  // RG-63: `status`'s automatic-update counts for updatesStatus, as `{ready, waiting}`
  // (summary.updates.auto_ready and retail's updates.too_new); null keeps the fixture's.
  property var autoCounts: null

  Component {
    id: serviceComponent
    Service {}
  }

  function make() {
    if (service) service.destroy()
    service = null
    wait(0)
    ProcessRegistry.reset()
    Quickshell.resetDetachedCommands()
    service = serviceComponent.createObject(testCase, { "bellDebounceMs": 10, "localDeadlineMs": 400, "networkDeadlineMs": 2000,
      "killGraceMs": 60, "streamGraceMs": 60 })
    verify(service !== null)
  }

  function init() {
    make()
    ready()
  }

  function cleanup() {
    if (service) service.destroy()
    service = null
    autoCounts = null
    ProcessRegistry.reset()
    wait(0)
  }

  // ---- helpers (tst_service.qml's)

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

  // The History reads launched so far (omad-8c50i.65): `history` names no actor, so
  // runs() does not list them.
  function historyReads() {
    return ProcessRegistry.launches.filter(function(l) { return l.command.indexOf("history") !== -1 })
  }

  // Every launch so far, by its words, for a failure's log.
  function launchLog() {
    return JSON.stringify(ProcessRegistry.launches.map(function(l) { return words(l.command) }))
  }

  function envelope(command, data) {
    return JSON.stringify({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": command,
      "exit_code": 0, "partial": false, "data": data, "warnings": [], "commands": [] })
  }

  function statusEnvelope() {
    return envelope("status", { "cached": true,
      "targets": [{ "id": "retail", "label": "retail", "running": false, "updates": { "available": 1 }, "issues": [] }],
      "summary": { "targets": 1, "running": [], "updates": { "available": 1, "targets": ["retail"] },
        "issues": { "p0": 0, "p1": 0, "p2": 0, "p3": 0 }, "errors": { "new": 0, "targets": [] },
        "check_due": false, "widget_outdated": false, "state": "updates" },
      "last_change": null, "last_change_state": "ok" })
  }

  // The binary's fixture `name` as the answer of `launch` (exit `code`, 0 by default).
  function answer(launch, name, code) {
    verify(launch !== null, "a launch to answer with " + name + ": " + launchLog())
    launch.process.finish(code || 0, Fixtures.text(name))
  }

  // The startup status, the catch-up checkpoint it queues and the refresh after it.
  function ready() {
    lastRun("status").process.finish(0, statusEnvelope())
    compare(service.phase, "ok")
    lastRun("backup").process.finish(0, envelope("backup create", { "targets": [] }))
    lastRun("status").process.finish(0, statusEnvelope())
  }

  function planIdOf(name) {
    return JSON.parse(Fixtures.text(name)).data.plan_id
  }

  // The open plan sheet, and its effects' lines.
  function sheet() {
    verify(service.confirm !== null && !!service.confirm.sheet, "a plan sheet is open: " + launchLog())
    return service.confirm.sheet
  }

  function effects() {
    return sheet().effects.map(function(e) { return e.text })
  }

  // The list the views read, from the binary's `list` fixture `name`.
  function showList(name) {
    service.lists = Model.reduceList(JSON.parse(Fixtures.text(name)))
  }

  // Enter on Foo's Updates row on retail: its update, previewed with what the row shows.
  function updateFoo() {
    var rows = Model.updateRows(service.lists, "retail", []).filter(function(r) { return r.name === "Foo" })
    compare(rows.length, 1, "Foo's row on retail")
    var action = Model.rowAction(rows[0], "update")
    compare(service.run(action.template, action.slots, action.label, action.shown), "")
    var preview = lastRun("update")
    verify(preview.command.indexOf("--dry-run") !== -1, "the update's preview: " + launchLog())
    return preview
  }

  // ---- the routine rule

  function test_a_routine_matching_update_applies_with_no_dialog() {
    showList("plan-list")
    answer(updateFoo(), "plan-update-routine")
    compare(service.confirm, null, "no dialog for a routine plan the row showed")
    var apply = lastRun("apply")
    verify(apply !== null, "the routine preview's apply: " + launchLog())
    compare(words(apply.command), ["apply", planIdOf("plan-update-routine")], "the apply of the routine preview")
    verify(apply.command.indexOf("--dry-run") === -1 && apply.command.indexOf("--if-match") === -1)
    var statuses = runs("status").length
    answer(apply, "plan-update-routine-apply")
    // One addon on one client, named (omad-sm4a4); this scene's status gives no player names.
    compare(service.lastResult.line, "Updated Foo on retail")
    compare(runs("status").length, statuses + 1, "the result refreshes the bar")
  }

  function test_a_matching_update_that_adds_a_dependency_opens_the_dialog_naming_it() {
    showList("plan-dependency-list")
    answer(updateFoo(), "plan-update-dependency")
    compare(runs("apply").length, 0, "a plan that adds a dependency asks first: " + launchLog())
    // The lead says the update; the dependency it adds is an effect, named with its version.
    compare([sheet().lead, sheet().items.length], ["This updates Foo on retail from v1 to v2.", 0])
    compare(effects(), ["Also installs LibFoo 1.0, which Foo needs."])
    compare([sheet().title.indexOf("Update Foo on ") === 0, sheet().confirmLabel, sheet().destructive], [true, "Update Foo", false])
    compare(service.confirm.heading, "")
    compare(service.confirmYes(), "")
    compare(words(lastRun("apply").command), ["apply", planIdOf("plan-update-dependency")], "Yes applies the plan")
  }

  // An install from Search or an addon page (1n2p.25): the view shows no release, so the
  // sheet always opens, and it names the dependency the install adds.
  function test_an_install_opens_the_dialog_naming_the_dependency_it_adds() {
    showList("plan-dependency-list")
    compare(service.run("install", { "target": "retail", "ref": "gh:o/bar" }, "Install Bar", []), "")
    var preview = lastRun("install")
    verify(preview.command.indexOf("--dry-run") !== -1, "the install's preview: " + launchLog())
    compare(words(preview.command), ["install", "-t", "retail", "--", "gh:o/bar"])
    answer(preview, "plan-install-dependency")
    compare(runs("apply").length, 0, "nothing runs before Yes: " + launchLog())
    compare(effects(), ["Also installs LibFoo 1.0, which Bar needs."])
    compare([sheet().title.indexOf("Install Bar on ") === 0, sheet().confirmLabel, sheet().destructive], [true, "Install Bar", false])
    compare(service.confirmYes(), "")
    compare(words(lastRun("apply").command), ["apply", planIdOf("plan-install-dependency")], "Yes applies the plan")
  }

  // omad-3rre: Search's "Every client it works on". Each client's preview in turn (the
  // binary's, scene F), one sheet, nothing before Yes; then each client's own plan.
  function installTwo() {
    compare(service.installEach("gh:o/qux", "Qux", ["retail", "era"]), "")
    var first = lastRun("install")
    verify(first.command.indexOf("--dry-run") !== -1, "a preview: " + launchLog())
    compare(words(first.command), ["install", "-t", "retail", "--", "gh:o/qux"])
    answer(first, "plan-install-two-retail")
    compare(service.confirm, null, "no sheet before every client's preview answered")
    var second = lastRun("install")
    verify(second !== first, "the next client's preview: " + launchLog())
    compare(words(second.command), ["install", "-t", "era", "--", "gh:o/qux"])
    answer(second, "plan-install-two-era")
    compare(runs("apply").length, 0, "nothing runs before Yes: " + launchLog())
    compare([sheet().title, sheet().lead, sheet().confirmLabel],
      ["Install Qux on retail and era?", "This installs Qux on retail and era.", "Install on 2 clients"])
    compare(sheet().items.map(function(i) { return i.header }), ["retail", "era"])
    compare(service.confirmYes(), "")
  }

  function test_an_install_on_two_clients_applies_each_clients_plan_in_turn() {
    installTwo()
    compare(words(lastRun("apply").command), ["apply", planIdOf("plan-install-two-retail")])
    answer(lastRun("apply"), "plan-install-two-retail-apply")
    compare(words(lastRun("apply").command), ["apply", planIdOf("plan-install-two-era")], "the next plan, once the first committed")
    answer(lastRun("apply"), "plan-install-two-era-apply")
    compare(runs("apply").length, 2)
    compare(service.lastResult.line, "Installed Qux on retail and era · Undo takes back era's install; History has each")
    verify(service.lastResult.ok)
  }

  function test_an_install_on_two_clients_stops_at_the_first_apply_that_does_not_commit() {
    installTwo()
    answer(lastRun("apply"), "plan-apply-not-found", 3)
    compare(runs("apply").length, 1, "the rest never runs: " + launchLog())
    verify(!service.lastResult.ok)
    var line = service.lastResult.line
    verify(line.indexOf("retail failed: ") === 0 && line.indexOf("; not run on era") > 0, line)
  }

  // A client whose preview plans nothing has the addon already: the sheet says so for
  // it, and with nothing to do anywhere the view refreshes, saying nothing (omad-vqkd).
  function test_an_install_on_two_clients_notes_one_that_has_it_and_says_nothing_when_both_do() {
    compare(service.installEach("gh:o/qux", "Qux", ["retail", "era"]), "")
    answer(lastRun("install"), "plan-install-two-retail")
    answer(lastRun("install"), "plan-update-noop")
    compare(runs("apply").length, 0, launchLog())
    verify(sheet().effects.map(function(e) { return e.text }).indexOf("era: Qux is already installed") !== -1,
      JSON.stringify(sheet().effects))
    service.confirmNo()
    var statuses = runs("status").length
    compare(service.installEach("gh:o/qux", "Qux", ["retail", "era"]), "")
    answer(lastRun("install"), "plan-update-noop")
    answer(lastRun("install"), "plan-update-noop")
    compare(service.confirm, null)
    compare(service.lastResult, null)
    verify(runs("status").length > statuses, "the view is refreshed")
  }

  // A plan gone stale on one client: that client alone is previewed again.
  function test_an_install_on_two_clients_whose_plan_went_stale_previews_that_client_again() {
    installTwo()
    var installs = runs("install").length
    answer(lastRun("apply"), "plan-apply-stale", 1)
    compare(runs("install").length, installs + 1, "one preview again: " + launchLog())
    compare(words(lastRun("install").command), ["install", "-t", "retail", "--", "gh:o/qux"])
    compare(runs("apply").length, 1, "era's plan is not applied")
    compare(service.lastResult.line, "retail failed: changed since you looked, so it is shown again; not run on era")
  }

  // omad-8c50i.59: each client's own build of a catalog name with a build per client
  // family, by client id in `refs`; a client it names with nothing installs `ref`. A plan
  // gone stale is previewed again with that client's own build.
  function test_an_install_on_two_clients_previews_each_with_its_own_build() {
    compare(service.installEach("gh:o/qux", "Qux", ["retail", "era"], { "retail": "gh:o/qux-modern", "era": "" }), "")
    compare(words(lastRun("install").command), ["install", "-t", "retail", "--", "gh:o/qux-modern"], launchLog())
    answer(lastRun("install"), "plan-install-two-retail")
    compare(words(lastRun("install").command), ["install", "-t", "era", "--", "gh:o/qux"], launchLog())
    answer(lastRun("install"), "plan-install-two-era")
    compare(sheet().items.map(function(i) { return i.header }), ["retail", "era"])
    compare(service.confirmYes(), "")
    var installs = runs("install").length
    answer(lastRun("apply"), "plan-apply-stale", 1)
    compare(runs("install").length, installs + 1, "one preview again: " + launchLog())
    compare(words(lastRun("install").command), ["install", "-t", "retail", "--", "gh:o/qux-modern"], "by its own build")
  }

  // No map of builds (a list, a string, none): every client installs `ref`, as before.
  function test_an_install_on_two_clients_without_builds_installs_its_ref_on_each() {
    var calls = [["gh:o/qux", "Qux", ["retail", "era"], ["gh:o/other"]], ["gh:o/qux", "Qux", ["retail", "era"], "gh:o/other"]]
    calls.forEach(function(args) {
      compare(service.installEach.apply(service, args), "")
      compare(words(lastRun("install").command), ["install", "-t", "retail", "--", "gh:o/qux"], launchLog())
      answer(lastRun("install"), "plan-install-two-retail")
      compare(words(lastRun("install").command), ["install", "-t", "era", "--", "gh:o/qux"], launchLog())
      answer(lastRun("install"), "plan-install-two-era")
      service.confirmNo()
    })
  }

  function test_a_moved_release_opens_the_dialog_with_changed_since_you_looked() {
    showList("plan-moved-list")
    answer(updateFoo(), "plan-update-moved")
    compare(sheet().stale, "Changed since you looked: Foo v3 is now the newest", "the banner over the new lead")
    compare(sheet().lead, "This updates Foo on retail from v1 to v3.")
    compare(runs("apply").length, 0, "nothing runs before Yes")
    compare(service.confirmYes(), "")
    compare(words(lastRun("apply").command), ["apply", planIdOf("plan-update-moved")])
  }

  function test_a_matching_update_that_replaces_local_edits_opens_the_dialog() {
    showList("plan-local-edits-list")
    answer(updateFoo(), "plan-update-local-edits")
    compare(runs("apply").length, 0, launchLog())
    compare(effects(), ["Replaces 1 file you changed in Foo. Undo brings it back."])
    compare(sheet().effects[0].severity, "urgent")
  }

  function test_a_matching_update_with_extra_removals_opens_the_dialog() {
    showList("plan-removal-list")
    answer(updateFoo(), "plan-update-removal")
    compare(runs("apply").length, 0, launchLog())
    compare(effects(), ["Removes the folder Foo_Options. Undo brings it back."])
  }

  function test_equal_versions_from_another_asset_open_the_dialog() {
    showList("plan-asset-list")
    answer(updateFoo(), "plan-update-asset")
    compare(runs("apply").length, 0, launchLog())
    compare(service.confirm.heading, "Changed since you looked: Foo v2 comes in another file now (Foo-retail.zip)")
  }

  // ---- a refused apply previews again, never applies again

  // The moved release's dialog, confirmed: the apply launch.
  function confirmedMove() {
    showList("plan-moved-list")
    answer(updateFoo(), "plan-update-moved")
    compare(service.confirmYes(), "")
    var apply = lastRun("apply")
    verify(apply !== null, "Yes applies: " + launchLog())
    return apply
  }

  function test_a_stale_apply_previews_again_and_never_reruns_apply() {
    answer(confirmedMove(), "plan-apply-stale", 1)
    var again = lastRun("update")
    compare(runs("update").length, 2, "the update is previewed again: " + launchLog())
    verify(again.command.indexOf("--dry-run") !== -1)
    answer(again, "plan-update-v4")
    verify(service.confirm.stale.indexOf("Changed since you looked") === 0, service.confirm.stale)
    // The sheet's banner says what moved; Yes applies only the new plan.
    verify(sheet().stale.indexOf("Changed since you looked: ") === 0, sheet().stale)
    compare(runs("apply").length, 1, "exactly one apply so far: " + launchLog())
    compare(service.confirmYes(), "")
    compare(words(lastRun("apply").command), ["apply", planIdOf("plan-update-v4")], "Yes applies the new plan: " + launchLog())
  }

  function test_an_expired_plan_previews_again() {
    answer(confirmedMove(), "plan-apply-expired", 1)
    compare(runs("update").length, 2, "the update is previewed again: " + launchLog())
    answer(lastRun("update"), "plan-update-v4")
    compare(service.confirm.stale, "Changed since you looked: that was more than a day ago. Nothing ran; here is what would happen now.")
    compare(runs("apply").length, 1, launchLog())
  }

  function test_a_missing_plan_previews_again() {
    answer(confirmedMove(), "plan-apply-not-found", 3)
    compare(runs("update").length, 2, "the update is previewed again: " + launchLog())
    answer(lastRun("update"), "plan-update-v4")
    compare(service.confirm.stale, "Changed since you looked: what you saw was cleared. Nothing ran; here is what would happen now.")
    compare(runs("apply").length, 1, launchLog())
  }

  // ---- nothing to do, Update all, a removal, Undo last

  function test_a_no_op_preview_refreshes_and_runs_nothing() {
    showList("plan-list-after")
    compare(service.run("update_addon", { "target": "retail", "addon": "Foo" }, "Update Foo", []), "")
    var statuses = runs("status").length
    answer(lastRun("update"), "plan-update-noop")
    compare(runs("apply").length, 0, launchLog())
    compare(service.confirm, null)
    compare(runs("status").length, statuses + 1, "the view is refreshed")
    // Nothing to do says nothing (omad-vqkd).
    compare(service.lastResult, null)
  }

  function test_update_all_applies_when_every_row_matches() {
    showList("plan-list-after")
    var request = Model.updateRequest("", Model.updateRows(service.lists, "", []))
    compare(request.shown.length, 3, "Update all shows three updates")
    compare(service.run(request.template, request.slots, request.label, request.shown), "")
    answer(lastRun("update"), "plan-update-all")
    compare(service.confirm, null, "no dialog: every row matches")
    var apply = lastRun("apply")
    compare(words(apply.command), ["apply", planIdOf("plan-update-all")], launchLog())
    answer(apply, "plan-update-all-apply")
    compare(service.lastResult.line, "Updated 3 addons on 2 clients")
  }

  function test_a_removal_confirms_and_runs_apply_of_its_preview() {
    compare(service.run("remove", { "target": "retail", "addon": "Bar" }, "Remove Bar"), "")
    answer(lastRun("remove"), "plan-remove")
    verify(service.confirm !== null, "the dialog opens")
    // The removal by name, its version and folders, and the verb urgent; each folder under
    // Details (omad-8c50i.88).
    compare([sheet().title, sheet().lead, sheet().items.length, effects(), sheet().confirmLabel, sheet().destructive],
      ["Remove Bar from retail?", "This removes Bar v1 and its folder from retail. Undo brings it back.", 0, [], "Remove Bar", true])
    compare(sheet().details.map(function(e) { return [e.kind, e.severity, e.text] }),
      [["folders_removed", "urgent", "Removes the folder Bar. Undo brings it back."]])
    compare(runs("apply").length, 0, "nothing runs before Yes")
    compare(service.confirmYes(), "")
    var apply = lastRun("apply")
    compare(words(apply.command), ["apply", planIdOf("plan-remove")], launchLog())
    answer(apply, "plan-remove-apply")
    compare(service.lastResult.line, "Removed Bar from retail")
  }

  // A refused `apply` of a change, as the binary writes one (exit 4 for game_running).
  function applyRefused(code, message, details, retryable) {
    return JSON.stringify({ "ok": false, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": "apply",
      "exit_code": 4, "partial": false, "data": null, "warnings": [], "commands": [],
      "error": { "code": code, "message": message, "fix": null, "fix_argv": null, "alternatives": [],
        "retryable": retryable === true, "details": details } })
  }

  // A confirmed change runs `omaddons apply <id>`, which names nothing: its failure says
  // what its preview named, in its code's words, on the card, the result line and the
  // closed panel's notification. Try again previews it again and never reruns the old
  // plan (omad-8c50i.18).
  function test_a_failed_apply_says_what_failed_in_words_and_try_again_previews_again() {
    compare(service.run("remove", { "target": "retail", "addon": "Bar" }, "Remove Bar"), "")
    answer(lastRun("remove"), "plan-remove")
    compare(service.confirmYes(), "")
    Quickshell.resetDetachedCommands()
    lastRun("apply").process.finish(4, applyRefused("game_running",
      "retail's game client is running: Bar_Core would remove or rename a TOC the client has loaded",
      { "target": "retail", "reason": "loaded_toc", "ops": [{ "op": "remove", "folder": "Bar_Core" }] }))
    compare([service.lastError.title, service.lastError.sentence, service.lastError.buttons.length],
      ["Quit retail first: Bar is loaded", "", 0])
    verify(service.lastError.message.indexOf("TOC") !== -1, "the CLI's message is kept, for Details")
    compare(service.lastResult.line, "Quit retail first: Bar is loaded")
    var said = toasts().map(function(c) { return c.join(" ") })
    verify(said.length > 0 && said.every(function(t) { return t.indexOf("TOC") === -1 }), JSON.stringify(said))
    verify(said.some(function(t) { return t.indexOf("Quit retail first: Bar is loaded") !== -1 }), JSON.stringify(said))
    compare(service.lastError.retry.template, "remove")

    // Try again: the preview again, then the dialog, as every change.
    var previews = runs("remove").length
    compare(service.retryFailure(), "")
    compare(service.lastError, null, "the card has its answer")
    compare(runs("remove").length, previews + 1, launchLog())
    verify(lastRun("remove").command.indexOf("--dry-run") !== -1, "previewed again: " + launchLog())
    compare(runs("apply").length, 1, "the old plan never runs again")
    answer(lastRun("remove"), "plan-remove")
    compare(service.confirmYes(), "")
    lastRun("apply").process.finish(4, applyRefused("locked", "omaddons update (pid 12345) held the lock for more than 5000 ms",
      { "holder": { "command": "omaddons update", "pid": 12345, "started_at": "2026-12-06T10:00:00Z" } }))
    compare([service.lastError.title, service.lastError.buttons.map(function(b) { return b.name })], ["omaddons is busy", ["retry"]])
    // Nothing to try again: said, and nothing runs.
    service.dismissError()
    compare(service.retryFailure(), "Nothing to try again")
  }

  function test_undo_last_confirms_through_apply() {
    // The binary's status, so the clients have their player names.
    service.refresh()
    answerReads(false, "plan-list-after")
    var undo = JSON.parse(Fixtures.text("plan-undo-apply")).data.applied.display_argv
    compare(service.runCliArgv(undo, "Undo"), "")
    var preview = lastRun("undo")
    verify(preview.command.indexOf("--dry-run") !== -1, "Undo last previews: " + launchLog())
    answer(preview, "plan-undo")
    // History is read before the sheet opens (omad-8c50i.65): nothing shows until it
    // answers, and the activity bar keeps saying the undo runs.
    var reads = historyReads()
    compare(reads.length, 1, launchLog())
    compare(reads[0].command.slice(reads[0].command.indexOf("history")), ["history", "-v", "--limit", "100"])
    compare(service.confirm, null, "no sheet before History answers")
    verify(service.activities.mutation !== null && service.activities.mutation.label === "Undo", JSON.stringify(service.activities))
    answer(reads[0], "plan-history")
    compare([sheet().title, sheet().lead, sheet().items.map(function(i) { return [i.header, i.text] }), sheet().confirmLabel,
      sheet().destructive], ["Undo updating 2 addons?",
      "This takes Bar and Foo on Classic Era and Retail back to the versions they had before the update.",
      [["Classic Era", "Bar v2 → v1"], ["", "Foo v2 → v1"], ["Retail", "Bar v2 → v1"]], "Take 2 addons back", true])
    compare(service.activities.mutation, null, "the activity ends as the sheet opens")
    compare(service.confirmYes(), "")
    var apply = lastRun("apply")
    compare(words(apply.command), ["apply", planIdOf("plan-undo")], launchLog())
    answer(apply, "plan-undo-apply")
    // The clients by player name, never their ids (omad-8c50i.22).
    compare(service.lastResult.line.split(" · ")[0], "Undid the update on Classic Era and Retail")
  }

  // ---- automatic updates (1n2p.36): after a background check, with the setting On and
  // no client running, `U`'s preview over the rows `list` gives, applied only when the
  // panel would apply it with no sheet; a notification says what changed.

  // The binary's `status-updates` (era and retail, updates waiting), as a check left it,
  // with retail `running` when asked.
  function updatesStatus(running) {
    var env = JSON.parse(Fixtures.text("status-updates"))
    for (var i = 0; i < env.data.targets.length; i++) env.data.targets[i].running = running === true && env.data.targets[i].id === "retail"
    env.data.summary.running = running === true ? ["retail"] : []
    if (autoCounts) {
      env.data.summary.updates.auto_ready = autoCounts.ready
      for (var j = 0; j < env.data.targets.length; j++) {
        env.data.targets[j].updates.too_new = env.data.targets[j].id === "retail" ? autoCounts.waiting : 0
      }
    }
    return JSON.stringify(env)
  }

  // The background check autoCheck runs, answered: it asks for an automatic update, and
  // the status after it (retail `running` when asked) says whether there is one to make.
  // Every read after it is answered too, the list with the fixture `list`.
  function backgroundCheck(running, list) {
    service.request({ "resource": "check", "template": "check", "lane": "network", "priority": "background",
      "label": "Automatic update check" })
    var check = lastRun("outdated")
    verify(check !== null && check.process.running, "the check runs: " + launchLog())
    check.process.finish(0, envelope("outdated", { "checked_at": "2100-01-01T00:00:00Z", "targets": [] }))
    answerReads(running, list)
  }

  // Every read and checkpoint the service runs meanwhile, answered: `status` with
  // updatesStatus(running), `list` with the fixture `list`; `update` and `apply` are the
  // test's own.
  function answerReads(running, list) {
    for (var round = 0; round < 20; round++) {
      var answered = 0
      for (var i = 0; i < ProcessRegistry.launches.length; i++) {
        var launch = ProcessRegistry.launches[i]
        if (!launch.process || launch.process.running !== true || launch.command[1] !== "--json") continue
        var w = words(launch.command)[0]
        if (w === "list") launch.process.finish(0, Fixtures.text(list))
        else if (w === "status") launch.process.finish(0, updatesStatus(running))
        else if (w === "errors" || w === "backup") launch.process.finish(0, envelope(w === "errors" ? "errors" : "backup create", { "targets": [] }))
        else continue
        answered++
      }
      wait(5)
      if (!answered && round > 1) break
    }
  }

  // "Era and Retail": status's clients with updates, as the stop's notification names them.
  function updateClients() {
    var where = Model.updateFacts(service.targets, service.summary).targets
    return where.slice(0, -1).join(", ") + (where.length > 1 ? " and " : "") + where[where.length - 1]
  }

  function toasts() {
    return Quickshell.detachedCommands.filter(function(c) { return c[0] === "omarchy-notification-send" })
  }

  function test_an_automatic_update_applies_a_routine_plan_and_says_so() {
    service.applySettings({ "autoUpdate": "On" })
    Quickshell.resetDetachedCommands()
    backgroundCheck(false, "plan-list-after")
    // `update --auto`'s preview (RG-63), as the background's: every client's settled
    // rows, a match.
    var preview = lastRun("update")
    verify(preview !== null && preview.command.indexOf("--dry-run") !== -1, "the update is previewed first: " + launchLog())
    compare(words(preview.command), ["update", "--auto"])
    answer(preview, "plan-update-all")
    compare(service.confirm, null, "no sheet: exactly the rows, routine")
    var apply = lastRun("apply")
    verify(apply !== null, "its plan runs: " + launchLog())
    compare(words(apply.command), ["apply", planIdOf("plan-update-all")])
    answer(apply, "plan-update-all-apply")
    // One notification: counts and clients, a click opening History.
    var names = Model.sheetClient(service.targets, "era", "") + " and " + Model.sheetClient(service.targets, "retail", "")
    compare(toasts().length, 1, JSON.stringify(Quickshell.detachedCommands))
    compare(toasts()[0].slice(-9), ["-u", "low", "Addons updated", "Updated 3 addons on " + names + " · Undo is in History",
      "--exec", "omarchy-shell", Model.PLUGIN_ID, "show", "history"])
    compare([service.autoUpdateStage, service.autoUpdatePending, service.confirm], ["", false, null])
    compare(runs("apply").length, 1, "applied once")
  }

  // RG-63: nothing ready but a release waiting to settle: nothing starts, and the request
  // is kept; a later status that says one is ready, with no background check between,
  // starts `--dry-run update --auto`.
  function test_an_automatic_update_waits_for_a_release_to_settle() {
    service.applySettings({ "autoUpdate": "On" })
    autoCounts = { "ready": 0, "waiting": 1 }
    backgroundCheck(false, "plan-list-after")
    compare([runs("list").length, runs("update").length, service.autoUpdatePending], [0, 0, true], launchLog())
    autoCounts = { "ready": 1, "waiting": 0 }
    service.refresh()
    answerReads(false, "plan-list-after")
    var preview = lastRun("update")
    verify(preview !== null && preview.process.running, "previewed once one is ready: " + launchLog())
    var dry = preview.command.indexOf("--dry-run")
    verify(dry !== -1 && dry < preview.command.indexOf("update"), JSON.stringify(preview.command))
    compare(words(preview.command), ["update", "--auto"])
    compare(service.autoUpdatePending, false, "spent as it starts")
  }

  // RG-63: nothing ready and nothing waiting: the request is dropped, as before.
  function test_an_automatic_update_with_nothing_to_take_is_dropped() {
    service.applySettings({ "autoUpdate": "On" })
    autoCounts = { "ready": 0, "waiting": 0 }
    backgroundCheck(false, "plan-list-after")
    compare([runs("list").length, runs("update").length, service.autoUpdatePending], [0, 0, false], launchLog())
  }

  // RG-63: `status` expected one ready, and the dry run took nothing after all (a new
  // dependency too new): the request ends quietly, nothing is applied, and no other dry
  // run starts before the next background check.
  function test_an_automatic_update_whose_plan_takes_nothing_ends_quietly() {
    service.applySettings({ "autoUpdate": "On" })
    Quickshell.resetDetachedCommands()
    backgroundCheck(false, "plan-list-after")
    var preview = lastRun("update")
    verify(preview !== null, launchLog())
    answer(preview, "auto-preview-nothing")
    compare([service.confirm, runs("apply").length, service.autoUpdateStage, service.autoUpdatePending], [null, 0, "", false])
    var previews = runs("update").length
    service.refresh()
    answerReads(false, "plan-list-after")
    compare(runs("update").length, previews, "no second dry run: " + launchLog())
    compare(toasts().length, 0)
  }

  // Off by default: a background check changes nothing.
  function test_automatic_updates_are_off_by_default() {
    var before = runs("update").length
    backgroundCheck(false, "plan-list-after")
    compare([runs("update").length, service.autoUpdateStage, service.autoUpdatePending], [before, "", false], launchLog())
  }

  // A client running: nothing until it stops, then the update runs.
  function test_an_automatic_update_waits_while_a_client_runs() {
    service.applySettings({ "autoUpdate": "On" })
    backgroundCheck(true, "plan-list-after")
    compare([runs("list").length, runs("update").length, service.autoUpdatePending], [0, 0, true], launchLog())
    // It stops: the next status (after its checkpoint) lets the update start.
    service.refresh()
    answerReads(false, "plan-list-after")
    var preview = lastRun("update")
    verify(preview !== null, "previewed once the client stopped: " + launchLog())
    answer(preview, "plan-update-all")
    verify(lastRun("apply") !== null, "applied: " + launchLog())
  }

  // omad-xyip6.12: the preview may take minutes. A client that started meanwhile puts the
  // update back (nothing is applied while it runs, and the setting stays On); once it
  // stops, the update starts over. The setting turned off meanwhile drops it.
  function test_an_automatic_update_previewed_while_a_client_started_is_put_back() {
    service.applySettings({ "autoUpdate": "On" })
    Quickshell.resetDetachedCommands()
    backgroundCheck(false, "plan-list-after")
    var preview = lastRun("update")
    verify(preview !== null && preview.process.running, "previewed: " + launchLog())
    // Retail starts while the preview asks the sources.
    service.refresh()
    answerReads(true, "plan-list-after")
    verify(Model.playing(service.targets), "a client runs now")
    answer(preview, "plan-update-all")
    compare([runs("apply").length, service.autoUpdateStage, service.autoUpdatePending, service.autoUpdateStopped],
      [0, "", true, false], "put back, never applied under a running client: " + launchLog())
    compare(toasts().length, 0)
    // It stops: previewed again, and applied.
    var before = runs("update").length
    service.refresh()
    answerReads(false, "plan-list-after")
    compare(runs("update").length, before + 1, "previewed again: " + launchLog())
    answer(lastRun("update"), "plan-update-all")
    compare(runs("apply").length, 1, "applied once no client runs: " + launchLog())
  }

  function test_an_automatic_update_turned_off_during_its_preview_is_dropped() {
    service.applySettings({ "autoUpdate": "On" })
    backgroundCheck(false, "plan-list-after")
    var preview = lastRun("update")
    verify(preview !== null && preview.process.running, "previewed: " + launchLog())
    service.applySettings({ "autoUpdate": "Off" })
    answer(preview, "plan-update-all")
    compare([runs("apply").length, service.autoUpdateStage, service.autoUpdatePending], [0, "", false], launchLog())
  }

  // A plan the rows do not show exactly, or one that needs a sheet: left for the player,
  // with no sheet opened and nothing applied.
  function test_an_automatic_update_leaves_a_plan_that_needs_the_player() {
    service.applySettings({ "autoUpdate": "On" })
    var shown = ["plan-update-moved", "plan-update-dependency"]
    for (var i = 0; i < shown.length; i++) {
      backgroundCheck(false, "plan-list-after")
      var preview = lastRun("update")
      verify(preview !== null && preview.process.running, shown[i] + ": previewed: " + launchLog())
      answer(preview, shown[i])
      compare([service.confirm, runs("apply").length, service.autoUpdateStage], [null, 0, ""], shown[i])
    }
    compare(toasts().length, 0)
  }

  // A failure: said on the card and once in a notification, the setting turned Off, and
  // held off until the player turns it on again.
  function test_a_failed_automatic_update_turns_itself_off_until_turned_on() {
    service.applySettings({ "autoUpdate": "On" })
    var spy = Qt.createQmlObject('import QtTest; SignalSpy { signalName: "settingRequested" }', testCase)
    spy.target = service
    Quickshell.resetDetachedCommands()
    backgroundCheck(false, "plan-list-after")
    answer(lastRun("update"), "plan-update-all")
    var apply = lastRun("apply")
    verify(apply !== null, launchLog())
    var failed = JSON.parse(Fixtures.text("failure"))
    failed.command = "apply"
    failed.error.retryable = false
    apply.process.finish(1, JSON.stringify(failed))
    compare(spy.count, 1)
    compare([spy.signalArguments[0][0], spy.signalArguments[0][1]], ["autoUpdate", "Off"])
    compare([service.autoUpdateHeld, service.autoUpdateStopped, service.lastError.message], [true, true, failed.error.message])
    compare(toasts().length, 1, JSON.stringify(Quickshell.detachedCommands))
    compare(toasts()[0].slice(-9, -5), ["-u", "normal", "Automatic updates are off",
      "An automatic update on " + updateClients() + " failed. Turn them on again in Settings."])
    // Still On here (no bar saved it): held off all the same.
    var previews = runs("update").length
    backgroundCheck(false, "plan-list-after")
    compare(runs("update").length, previews, "held off: " + launchLog())
    // The bar saves Off, the player turns it On: the next check updates again.
    service.applySettings({ "autoUpdate": "Off" })
    service.applySettings({ "autoUpdate": "On" })
    compare([service.autoUpdateHeld, service.autoUpdateStopped], [false, false])
    backgroundCheck(false, "plan-list-after")
    compare(runs("update").length, previews + 1, launchLog())
    spy.destroy()
  }

  // ---- two checks that meet in the queue (omad-8lss5)

  // The network lane busy with a search, so a check asked now waits its turn.
  function busyNetworkLane() {
    service.searchFor("dbm", "")
    verify(lastRun("search").process.running)
  }

  function endSearch() {
    lastRun("search").process.finish(0, envelope("search", { "query": "dbm", "results": [], "sources_skipped": [] }))
  }

  function askBackgroundCheck() {
    service.request({ "resource": "check", "template": "check", "lane": "network", "priority": "background",
      "label": "Automatic update check" })
  }

  function queuedChecks() {
    return JSON.stringify(service.queues.network.map(function(r) { return [r.resource, r.priority, r.label] }))
  }

  // Check now while a due background check waits: one check runs, the player's, and the
  // automatic update the background one was for is asked all the same, never put off to
  // the next due check.
  function test_a_check_now_that_takes_a_queued_background_checks_place_still_asks_for_the_automatic_update() {
    service.applySettings({ "autoUpdate": "On" })
    busyNetworkLane()
    askBackgroundCheck()
    verify(service.check(), "Check now is taken")
    compare(queuedChecks(), JSON.stringify([["check", "user", "Check for updates"]]), "one check, the player's")
    endSearch()
    var check = lastRun("outdated")
    verify(check !== null && check.process.running, "the check runs: " + launchLog())
    check.process.finish(0, envelope("outdated", { "checked_at": "2100-01-01T00:00:00Z", "targets": [] }))
    compare(runs("outdated").length, 1, "once")
    answerReads(false, "plan-list-after")
    var preview = lastRun("update")
    verify(preview !== null && preview.command.indexOf("--dry-run") !== -1, "the automatic update is previewed: " + launchLog())
    compare(words(preview.command), ["update", "--auto"])
  }

  // The other way round: the check that runs stays the player's, so the activity says
  // Check now and its failure is theirs to see, never kept to the console.
  function test_a_background_check_that_takes_a_queued_check_nows_place_stays_the_players() {
    busyNetworkLane()
    verify(service.check(), "Check now is taken")
    askBackgroundCheck()
    compare(queuedChecks(), JSON.stringify([["check", "user", "Check for updates"]]), "one check, the player's")
    endSearch()
    var check = lastRun("outdated")
    verify(check !== null && check.process.running, "the check runs: " + launchLog())
    compare(service.activities.network.label, "Check for updates")
    check.process.finish(1, JSON.stringify({ "ok": false, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION,
      "command": "outdated", "exit_code": 1, "partial": false, "warnings": [], "commands": [],
      "error": { "code": "network", "message": "could not reach the sources", "fix": null } }))
    verify(service.lastError !== null, "the player's check failed: the card says so")
    compare(service.lastError.message, "could not reach the sources")
  }

  // ---- an install on several and the changes around it (omad-osmkt)

  // A change the player asks for while an install on several previews its clients is the
  // newer request: it is never dropped for the next client's preview, and nothing of the
  // install it replaced is previewed further, shown or run.
  function test_a_change_asked_during_an_install_on_several_takes_its_place() {
    compare(service.installEach("gh:o/qux", "Qux", ["retail", "era"]), "")
    var first = lastRun("install")
    compare(service.run("remove", { "target": "retail", "addon": "Bar" }, "Remove Bar"), "")
    compare(runs("remove").length, 0, "it waits its turn")
    answer(first, "plan-install-two-retail")
    compare(runs("install").length, 1, "the install's next client is not previewed: " + launchLog())
    compare(service.eachInstall, null)
    var remove = lastRun("remove")
    verify(remove !== null && remove.process.running, "the removal's preview runs: " + launchLog())
    answer(remove, "plan-remove")
    compare(sheet().title, "Remove Bar from retail?")
    compare(runs("apply").length, 0, "nothing ran: " + launchLog())
  }

  // A second install on several started while the first's previews run is its own: the
  // first's late preview is nobody's, the second previews each of its clients, and its
  // one sheet holds its own plans alone.
  function test_a_second_install_on_several_holds_none_of_the_firsts_previews() {
    compare(service.installEach("gh:o/qux", "Qux", ["retail", "era"]), "")
    var first = lastRun("install")
    compare(service.installEach("gh:o/bar", "Bar", ["retail", "era"]), "")
    answer(first, "plan-install-two-retail")
    compare(service.confirm, null)
    compare([service.eachInstall.addon, service.eachInstall.done.length], ["Bar", 0], "Qux's preview is not Bar's")
    var retail = lastRun("install")
    verify(retail !== first && retail.process.running, "Bar's own first client is previewed: " + launchLog())
    compare(words(retail.command), ["install", "-t", "retail", "--", "gh:o/bar"])
    answer(retail, "plan-install-dependency")
    var era = lastRun("install")
    compare(words(era.command), ["install", "-t", "era", "--", "gh:o/bar"])
    answer(era, "plan-update-noop")
    // One sheet, Bar's plan on retail alone; era has it already.
    verify(sheet().effects.map(function(e) { return e.text }).indexOf("era: Bar is already installed") !== -1,
      JSON.stringify(sheet().effects))
    compare(service.pendingConfirm.each.map(function(e) { return e.plan.planId }), [planIdOf("plan-install-dependency")])
    compare(service.confirmYes(), "")
    compare(words(lastRun("apply").command), ["apply", planIdOf("plan-install-dependency")])
    compare(runs("apply").length, 1, "Qux's plan never runs: " + launchLog())
  }

  // ---- a new binary during an install on several (omad-5qq1x)

  // The removal every later test of this section makes with no panel open: its result
  // is said in a notification.
  function removeBarUnseen() {
    Quickshell.resetDetachedCommands()
    compare(service.run("remove", { "target": "retail", "addon": "Bar" }, "Remove Bar"), "")
    answer(lastRun("remove"), "plan-remove")
    compare(service.confirmYes(), "")
    // Its sheet said that it waited (omad-26vbb); the result's notification is the next.
    Quickshell.resetDetachedCommands()
    answer(lastRun("apply"), "plan-remove-apply")
    return toasts()
  }

  function test_a_change_that_ends_with_every_panel_closed_says_so() {
    var said = removeBarUnseen()
    compare(said.length, 1, JSON.stringify(Quickshell.detachedCommands))
    compare(said[0].slice(7, 9), ["omaddons", "Removed Bar from retail"])
  }

  // The binary setting changed while the first client's plan ran: the old binary's
  // answers are dropped, so nothing would ever end the install. It is let go with them,
  // and a later change that ends with every panel closed still says so.
  function test_a_new_binary_during_an_install_on_several_lets_go_of_it() {
    installTwo()
    var apply = lastRun("apply")
    verify(service.eachOutcome !== null && service.pendingInstalls.length === 1, "retail's plan runs, era's waits")
    service.applySettings({ "binary": "/opt/other/omaddons" })
    compare([service.eachInstall, service.eachOutcome, service.pendingInstalls.length, service.pendingDismissals.length], [null, null, 0, 0])
    answer(apply, "plan-install-two-retail-apply")
    answerReads(false, "plan-list-after")
    compare(runs("apply").length, 1, "era's plan never runs: " + launchLog())
    var said = removeBarUnseen()
    compare(said.length, 1, "the later result is said: " + JSON.stringify(Quickshell.detachedCommands))
    compare(said[0].slice(7, 9), ["omaddons", "Removed Bar from Retail"])
  }

  // ---- a plan sheet, or a preview's failure, that nobody sees (omad-26vbb)

  // The CLI's refusal of a preview, as its envelope.
  function refusal(command, words) {
    return JSON.stringify({ "ok": false, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION,
      "command": command, "exit_code": 1, "partial": false, "warnings": [], "commands": [],
      "error": { "code": "conflict", "message": words, "fix": null } })
  }

  // A change asked in the panel whose preview answers after every panel closed: its sheet
  // waits where nobody looks, and holds automatic updates back until it is answered. One
  // notification says that it waits; a click opens the panel, where the sheet is.
  function test_a_sheet_that_opens_with_every_panel_closed_says_that_it_waits() {
    Quickshell.resetDetachedCommands()
    compare(service.run("remove", { "target": "retail", "addon": "Bar" }, "Remove Bar"), "")
    compare(toasts().length, 0, "nothing while its preview runs")
    answer(lastRun("remove"), "plan-remove")
    compare(sheet().title, "Remove Bar from retail?")
    var said = toasts()
    compare(said.length, 1, JSON.stringify(Quickshell.detachedCommands))
    compare(said[0].slice(5, 9), ["-u", "normal", "omaddons", "Remove Bar is waiting for your answer"])
    compare(said[0].slice(-5), ["--exec", "omarchy-shell", Model.PLUGIN_ID, "show", ""])
    // Answered: the result's own notification, and nothing more about the sheet.
    Quickshell.resetDetachedCommands()
    compare(service.confirmYes(), "")
    answer(lastRun("apply"), "plan-remove-apply")
    compare(toasts().map(function(t) { return t[8] }), ["Removed Bar from retail"])
  }

  // With a panel open the sheet is in front of the player: no notification.
  function test_a_sheet_that_opens_in_an_open_panel_raises_no_notification() {
    service.setPanelOpen("bar@DP-1", true)
    Quickshell.resetDetachedCommands()
    compare(service.run("remove", { "target": "retail", "addon": "Bar" }, "Remove Bar"), "")
    answer(lastRun("remove"), "plan-remove")
    compare(sheet().title, "Remove Bar from retail?")
    compare(toasts().length, 0, JSON.stringify(Quickshell.detachedCommands))
  }

  // A preview the CLI refused after every panel closed: nothing ran and no sheet opened,
  // so the failure card is all there is, and nobody sees it. Its title is said as a
  // failed change's is; with a panel open the card alone says it.
  function test_a_preview_that_fails_with_every_panel_closed_says_so() {
    Quickshell.resetDetachedCommands()
    compare(service.run("remove", { "target": "retail", "addon": "Bar" }, "Remove Bar"), "")
    lastRun("remove").process.finish(1, refusal("remove", "Bar changed on retail since it was listed"))
    compare(service.confirm, null)
    compare(service.lastError.message, "Bar changed on retail since it was listed")
    var said = toasts()
    compare(said.length, 1, JSON.stringify(Quickshell.detachedCommands))
    compare(said[0].slice(5, 9), ["-u", "normal", "omaddons", "Bar changed on retail since it was listed"])
    compare(said[0].slice(-5), ["--exec", "omarchy-shell", Model.PLUGIN_ID, "show", ""])

    service.setPanelOpen("bar@DP-1", true)
    Quickshell.resetDetachedCommands()
    compare(service.run("remove", { "target": "retail", "addon": "Bar" }, "Remove Bar"), "")
    lastRun("remove").process.finish(1, refusal("remove", "Bar changed on retail since it was listed"))
    compare(service.lastError.message, "Bar changed on retail since it was listed")
    compare(toasts().length, 0, "the card says it: " + JSON.stringify(Quickshell.detachedCommands))
  }

  // An install on several clients previewed with every panel closed: one client's
  // preview is a step and says nothing; the one sheet says once that it waits.
  function test_an_install_on_several_previewed_unseen_says_once_that_it_waits() {
    Quickshell.resetDetachedCommands()
    compare(service.installEach("gh:o/qux", "Qux", ["retail", "era"]), "")
    answer(lastRun("install"), "plan-install-two-retail")
    compare(service.confirm, null)
    compare(toasts().length, 0, "one client's preview is a step: " + JSON.stringify(Quickshell.detachedCommands))
    answer(lastRun("install"), "plan-install-two-era")
    verify(service.confirm !== null, "the one sheet: " + launchLog())
    compare(toasts().map(function(t) { return t[8] }), ["Install Qux is waiting for your answer"])
  }

  // A client's preview of an install on several that fails ends the install: said once,
  // as any failed preview is.
  function test_an_install_on_several_whose_preview_fails_unseen_says_so() {
    Quickshell.resetDetachedCommands()
    compare(service.installEach("gh:o/qux", "Qux", ["retail", "era"]), "")
    answer(lastRun("install"), "plan-install-two-retail")
    lastRun("install").process.finish(1, refusal("install", "Qux has no release for era"))
    compare(service.confirm, null)
    compare(toasts().map(function(t) { return t[8] }), ["Qux has no release for era"])
  }

  // An automatic update never opens a sheet, so it never says that one waits: its own
  // notification is all it raises.
  function test_an_automatic_updates_preview_never_says_that_a_sheet_waits() {
    service.applySettings({ "autoUpdate": "On" })
    Quickshell.resetDetachedCommands()
    backgroundCheck(false, "plan-list-after")
    var preview = lastRun("update")
    verify(preview !== null && preview.process.running, "the automatic update's preview runs: " + launchLog())
    answer(preview, "plan-update-all")
    compare(service.confirm, null)
    compare(toasts().length, 0, JSON.stringify(Quickshell.detachedCommands))
  }
}
