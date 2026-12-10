import QtQuick
import QtTest
import Quickshell
import Quickshell.Io
import qs.Commons
import "../.."
import "../../Model.js" as Model
import "Versions.js" as Versions
import "Fixtures.js" as Fixtures

// An addon page's Versions (1n2p.24) on the real Service and frame, over the binary's
// Versions scene (versions_fixtures): Foo v1, v2 and the beta v3 on Retail. `v` on the
// client line lists its releases (its own `info --releases` read, asked only then); an
// older release previews a downgrade that leaves it unpinned and applies only through
// the plan sheet, which then asks whether to pin it (omad-8c50i.87); a channel previews
// and applies the same way, and the page then follows it;
// `v` again closes them; the undo of its last update comes first.
TestCase {
  id: testCase
  name: "Versions"
  when: windowShown
  visible: true
  width: 600
  height: 800

  property var service: null
  property var frame: null

  Component {
    id: serviceComponent
    Service {}
  }

  Component {
    id: frameComponent
    PanelView {
      width: 540
      height: 720
    }
  }

  function cleanup() {
    wait(0)
    if (frame) frame.destroy()
    if (service) service.destroy()
    frame = null
    service = null
    ProcessRegistry.reset()
    wait(0)
  }

  // ---- the mock binary (tst_journeys' harness)

  function words(command) {
    var i = 1
    while (i < command.length) {
      if (command[i] === "--json" || command[i] === "--dry-run") i += 1
      else if (["--actor", "--reason", "--progress", "--if-match"].indexOf(command[i]) !== -1) i += 2
      else break
    }
    return command.slice(i)
  }

  function pending() {
    var out = []
    for (var i = 0; i < ProcessRegistry.launches.length; i++) {
      var launch = ProcessRegistry.launches[i]
      if (launch.command[1] !== "--json" || !launch.process || launch.process.running !== true) continue
      out.push(launch)
    }
    return out
  }

  function runningOf(word) {
    var all = pending()
    for (var i = all.length - 1; i >= 0; i--) if (words(all[i].command)[0] === word) return all[i]
    return null
  }

  function ran(word) {
    return ProcessRegistry.launches.filter(function(l) { return l.command[1] === "--json" && words(l.command)[0] === word })
  }

  function the(name) { return { "text": Fixtures.text(name), "code": 0 } }

  function envelope(command, data) {
    return { "text": JSON.stringify({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": command,
      "exit_code": 0, "partial": false, "data": data, "warnings": [], "commands": [] }) }
  }

  // Foo's scene on Retail, its list as `list` names it.
  function scene(list) {
    return { "status": the("versions-status"), "status_full": the("versions-status"), "list": the(list),
      "errors": envelope("errors", { "targets": [] }), "backup": envelope("backup list", { "targets": [] }),
      "catalog": envelope("search", { "results": [], "sources_skipped": [] }), "history": the("history-empty"),
      "auto": envelope("backup create", { "dry_run": false, "run": null, "targets": [] }),
      "info": the("changelog"), "releases": the("versions-releases") }
  }

  // Answers every running read from `answers` until none is left; a change (a preview,
  // an apply) is answered by the test itself.
  function settle(answers) {
    for (var round = 0; round < 40; round++) {
      var answered = 0
      var running = pending()
      for (var i = 0; i < running.length; i++) {
        var w = words(running[i].command)
        var key = w[0] === "status" ? (w.indexOf("--cached") !== -1 ? "status" : "status_full")
          : w[0] === "backup" && w[1] === "create" && w.indexOf("--auto") !== -1 ? "auto"
          : w[0] === "search" && w.indexOf("--catalog") !== -1 ? "catalog"
          : w[0] === "info" && w.indexOf("--releases") !== -1 ? "releases" : w[0]
        if (!answers.hasOwnProperty(key)) continue
        running[i].process.finish(answers[key].code || 0, answers[key].text, "streamFirst")
        answered++
      }
      wait(answered ? 5 : 15)
      if (!answered && round > 2) break
    }
  }

  function answerChange(word, name) {
    var launch = null
    tryVerify(function() { launch = runningOf(word); return launch !== null }, 2000, "a " + word + " runs")
    launch.process.finish(0, Fixtures.text(name), "streamFirst")
    wait(10)
    return launch
  }

  function child(name, from) {
    var found = findChild(from || frame, name)
    verify(found !== null, "no " + name)
    return found
  }

  function laidOut() {
    verify(waitForPolish(testCase.Window.window), "the window's layout settles")
  }

  // Foo's page, opened from the list, with the keyboard on its Retail line. `under`:
  // the view it opens over, Updates when none is given, "search", or "change" (History's
  // first change's page, as ChangePage opens an addon's, omad-8c50i.50).
  function openFoo(answers, under) {
    ProcessRegistry.reset()
    service = serviceComponent.createObject(testCase, { "bellDebounceMs": 10, "localDeadlineMs": 600000,
      "networkDeadlineMs": 600000, "killGraceMs": 60, "streamGraceMs": 30 })
    frame = frameComponent.createObject(testCase, { "svc": service })
    service.setPanelOpen("versions", true)
    frame.opened = true
    settle(answers)
    if (under === "search") {
      frame.showView("search")
      settle(answers)
    }
    if (under === "change") {
      frame.showView("history")
      settle(answers)
      var change = frame.current.rows[0]
      verify(change !== undefined, "History lists a change")
      verify(frame.openChange(change.key, change.title))
      settle(answers)
    }
    frame.openAddon("Foo", "gh:o/foo")
    settle(answers)
    frame.focusItem.forceActiveFocus()
    tryVerify(function() { return frame.focusItem.activeFocus })
    frame.cursor = 0
    frame.cursorActive = true
    var page = frame.current
    compare(page.page.clients[0].target, "retail")
    return page
  }

  // `v`: its releases read once, the Versions lines after the client line.
  function openVersions(page, answers) {
    var before = ran("info").length
    keyClick("v")
    tryVerify(function() { return ran("info").length > before }, 1000, "the releases read runs")
    var read = ran("info")[ran("info").length - 1]
    compare(words(read.command), ["info", "--releases", "--", "gh:o/foo"])
    settle(answers)
    compare(page.page.versions.state, "")
    verify(child("versionsHeader", page).visible)
    compare(child("versionsHeader", page).title, "Versions on Retail")
    // The cursor on their first line, which shows: below the fold, they would seem not
    // to have opened.
    compare(frame.cursor, 1)
    laidOut()
    verify(onScreen(page.rowItem(1)), "the first Versions line is in view")
  }

  // Whether `item` shows whole inside the frame's scrolled content.
  function onScreen(item) {
    var flick = child("contentFlick")
    var top = item.mapToItem(flick, 0, 0).y
    return top >= 0 && top + item.height <= flick.height
  }

  // The wheel over the content, a tick at a time, until `item` shows (a player reaching
  // for a line below the fold).
  function scrollTo(item) {
    var flick = child("contentFlick")
    for (var tick = 0; tick < 10 && !onScreen(item); tick++) {
      mouseWheel(flick, 40, flick.height / 2, 0, -120)
      wait(30)
    }
    tryVerify(function() { return !flick.moving && onScreen(item) }, 2000, "scrolled into view")
    laidOut()
  }

  function sheet() {
    tryVerify(function() { return !!service.confirm && !!service.confirm.sheet }, 2000, "the plan sheet opens")
    return service.confirm.sheet
  }

  // ---- an older release

  function test_an_older_release_previews_an_unpinned_downgrade_then_asks_to_pin_it() {
    olderRelease("", true)
  }

  // The same over Search, which owns no data, and over History's change page: the
  // service reads the list, the Lua errors and History again after the apply by itself,
  // so the page shows v1 installed, then pinned (omad-8c50i.50).
  function test_an_older_release_from_a_page_over_search_shows_on_the_page() {
    olderRelease("search", true)
  }

  function test_an_older_release_from_a_page_over_a_change_shows_on_the_page() {
    olderRelease("change", true)
  }

  // omad-8c50i.87: Not now leaves it unpinned, runs nothing and says nothing; the next
  // update would bring back the newest.
  function test_not_now_leaves_the_older_release_unpinned() {
    olderRelease("", false)
  }

  // Esc is Not now.
  function test_esc_on_the_question_leaves_it_unpinned() {
    olderRelease("", "esc")
  }

  // No question when the install did not go in, or when no panel is there to ask in
  // (omad-8c50i.87): `how` "refused" answers the apply as the binary refuses one while
  // a game runs, "closed" closes the panel before the apply's answer.
  function test_no_question_after_a_refused_install() {
    noQuestion("refused")
  }

  function test_no_question_with_the_panel_closed() {
    noQuestion("closed")
  }

  function noQuestion(how) {
    var answers = scene("versions-list-beta")
    var page = openFoo(answers)
    openVersions(page, answers)
    var v1 = page.page.versions.lines.filter(function(l) { return l.title === "v1" })[0]
    while (frame.cursor < v1.index) keyClick("j")
    keyClick(Qt.Key_Return)
    answerChange("install", "versions-install-preview")
    sheet()
    tryVerify(function() { return child("planSheet").keyItem.activeFocus })
    keyClick("y")
    var apply = null
    tryVerify(function() { apply = runningOf("apply"); return apply !== null }, 2000, "the apply runs")
    if (how === "closed") {
      service.setPanelOpen("versions", false)
      frame.opened = false
      apply.process.finish(0, Fixtures.text("versions-install-apply"), "streamFirst")
    } else {
      apply.process.finish(4, JSON.stringify({ "ok": false, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION,
        "command": "apply", "exit_code": 4, "partial": false, "data": null, "warnings": [], "commands": [],
        "error": { "code": "game_running", "message": "World of Warcraft is running on Retail", "fix": null, "fix_argv": null,
          "alternatives": [], "retryable": true, "details": null } }), "streamFirst")
    }
    settle(answers)
    compare(service.confirm, null, "no question")
    compare(ran("pin").length, 0, "nothing pins it")
    if (how === "refused") verify(service.lastError !== null, "the refusal is said, as any failure is")
  }

  // `pin`: true answers the question after the install by `y`, false by a click on Not
  // now, "esc" by Esc.
  function olderRelease(under, pin) {
    var answers = scene("versions-list-beta")
    if (under === "change") answers.history = the("versions-history")
    var page = openFoo(answers, under)
    compare(frame.view, under === "" ? "updates" : (under === "search" ? "search" : "history"))
    openVersions(page, answers)
    // The release notes' lines come last (omad-z3ur). With History read (a change's
    // page), the undo of the last update comes first.
    var lines = page.rows.filter(function(r) { return r.kind !== "note" }).map(function(r) { return r.title || r.client })
    var undoes = lines.filter(function(t) { return t.indexOf("Undo the update") === 0 })
    compare(undoes.length, under === "change" ? 1 : 0, "the undo line: " + lines.join(", "))
    compare(lines.filter(function(t) { return undoes.indexOf(t) === -1 }),
      ["Retail", "Follow stable releases", "Follow betas", "Follow alphas", "v3", "v2", "v1"])
    compare(page.rows.slice(lines.length).map(function(r) { return r.kind }), page.page.notes.map(function() { return "note" }))
    var v1 = lines.indexOf("v1")
    for (var i = 1; i < v1; i++) keyClick("j")
    compare(frame.cursor, v1)
    compare(page.rows[v1].title, "v1")
    keyClick(Qt.Key_Return)
    var preview = answerChange("install", "versions-install-preview")
    verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    // Unpinned (omad-8c50i.87): the sheet says the next update brings back the newest.
    compare(words(preview.command), ["install", "-t", "retail", "--version=v1", "--no-pin", "--", "gh:o/foo"])
    var s = sheet()
    compare([s.lead].concat(s.effects.map(function(e) { return e.text })), ["This takes Foo on Retail from v3 back to v1.",
      "Not pinned: the next update brings back the newest version."])
    compare(ran("apply").length, 0, "nothing runs before Yes")
    tryVerify(function() { return child("planSheet").keyItem.activeFocus })
    keyClick("y")
    var lists = ran("list").length
    var histories = ran("history").length
    var infos = ran("info").filter(function(l) { return l.command.indexOf("--changelog") !== -1 }).length
    var apply = answerChange("apply", "versions-install-apply")
    compare(words(apply.command), ["apply", JSON.parse(Fixtures.text("versions-install-preview")).data.plan_id])
    // Once it is in, the question: pin it there?
    var ask = sheet()
    compare([ask.title, ask.lead, ask.confirmLabel, ask.cancelLabel], ["Pin Foo at v1?",
      "Pinned, it stays at this version until you unpin it.", "Pin it", "Not now"])
    compare([ask.items.length, ask.effects.length], [0, 0])
    var planSheet = child("planSheet")
    compare([child("sheetConfirm", planSheet).text, child("sheetCancel", planSheet).text], ["Pin it", "Not now"])
    // The page reads its addon again: v1 installed, unpinned. The reads are the service's
    // own after the change, whatever the view under the page, and go on under the
    // question.
    var after = scene("versions-list-unpinned")
    after.history = the("versions-history")
    settle(after)
    var launched = ProcessRegistry.launches.map(function(l) { return words(l.command).slice(0, 2).join(" ") }).join(", ")
    verify(ran("list").length > lists, "the list read again: " + launched)
    verify(ran("history").length > histories, "History read again: " + launched)
    verify(ran("info").filter(function(l) { return l.command.indexOf("--changelog") !== -1 }).length > infos,
      "the page's addon read again: " + launched)
    var v1Chips = function() {
      var v1 = page.page.versions.lines.filter(function(l) { return l.title === "v1" })[0]
      return v1 ? v1.chips.map(function(c) { return c.text }).join(", ") : "no v1"
    }
    tryVerify(function() { return v1Chips() === "installed" }, 2000, "v1 shows installed, unpinned: " + v1Chips())
    verify(!!service.confirm, "the question stays open over the page read again")
    tryVerify(function() { return planSheet.keyItem.activeFocus })
    if (pin === true) {
      keyClick("y")
      // `pin`, as `p` runs it: no preview, records only.
      var pinned = answerChange("pin", "versions-pin")
      verify(pinned.command.indexOf("--dry-run") === -1, "a pin runs without a preview")
      compare(words(pinned.command), ["pin", "-t", "retail", "--", "Foo"])
      var fixed = scene("versions-list-fixed")
      fixed.history = the("versions-history-pinned")
      settle(fixed)
      tryVerify(function() { return v1Chips() === "installed, pinned by you" }, 2000, "v1 shows pinned by you: " + v1Chips())
    } else {
      if (pin === "esc") {
        keyClick(Qt.Key_Escape)
      } else {
        laidOut()
        var notNow = child("sheetCancel", planSheet)
        mouseClick(notNow, notNow.width / 2, notNow.height / 2)
      }
      tryVerify(function() { return !service.confirm }, 2000, "the question closes")
      settle(after)
      compare(ran("pin").length, 0, "nothing pins it")
      compare(v1Chips(), "installed")
      // Nothing said of a question let go: no failure, and the frame stays on the page.
      compare(service.lastError, null)
      compare(frame.current, page)
    }
  }

  // ---- a channel, by mouse

  function test_a_channel_previews_and_applies_through_the_sheet_and_the_page_follows_it() {
    var answers = scene("versions-list-stable")
    var page = openFoo(answers)
    openVersions(page, answers)
    var beta = page.page.versions.lines.filter(function(l) { return l.channel === "beta" })[0]
    compare([beta.title, beta.meta, beta.chips.length], ["Follow betas", "newest listed: v3", 0])
    var line = child("versionLine_ch/beta", page)
    scrollTo(line)
    mouseClick(line, 40, line.height / 2)
    var preview = answerChange("update", "versions-channel-preview")
    compare(words(preview.command), ["update", "-t", "retail", "--channel=beta", "--", "Foo"])
    compare([sheet().lead].concat(sheet().effects.map(function(e) { return e.text })),
      ["This updates Foo on Retail from v2 to v3.", "Foo switches to beta releases."])
    compare(ran("apply").length, 0, "nothing runs before Yes")
    laidOut()
    var confirm = child("sheetConfirm", child("planSheet"))
    mouseClick(confirm, confirm.width / 2, confirm.height / 2)
    answerChange("apply", "versions-channel-apply")
    settle(scene("versions-list-beta"))
    tryVerify(function() { return page.page.clients[0].meta.indexOf("beta releases") !== -1 }, 2000,
      "the client line says it follows beta: " + page.page.clients[0].meta)
    var following = page.page.versions.lines.filter(function(l) { return l.channel === "beta" })[0]
    compare(following.chips.map(function(c) { return c.text }), ["following"])
  }

  // ---- off GitHub: the way back to stable, and no other channel (omad-8c50i.49)

  // The binary's fixture `name` with every addon's ref and the read's ref as `ref`; for a
  // releases read, answered as a source that lists only its newest release.
  function as(name, ref) {
    var envelope = JSON.parse(Fixtures.text(name))
    var data = envelope.data
    if (Array.isArray(data.targets)) data.targets.forEach(function(t) { (t.addons || []).forEach(function(a) { a.ref = ref }) })
    if (data.releases !== undefined) {
      data.ref = ref
      data.releases = null
      data.releases_unavailable = { "reason": "source_lists_latest_only" }
    }
    return { "text": JSON.stringify(envelope), "code": 0 }
  }

  function test_off_github_versions_offer_only_the_way_back_to_stable() {
    var answers = scene("versions-list-beta")
    answers.list = as("versions-list-beta", "wowi:23056")
    answers.releases = as("versions-releases", "wowi:23056")
    ProcessRegistry.reset()
    service = serviceComponent.createObject(testCase, { "bellDebounceMs": 10, "localDeadlineMs": 600000,
      "networkDeadlineMs": 600000, "killGraceMs": 60, "streamGraceMs": 30 })
    frame = frameComponent.createObject(testCase, { "svc": service })
    service.setPanelOpen("versions", true)
    frame.opened = true
    settle(answers)
    frame.openAddon("Foo", "wowi:23056")
    settle(answers)
    frame.focusItem.forceActiveFocus()
    tryVerify(function() { return frame.focusItem.activeFocus })
    frame.cursor = 0
    frame.cursorActive = true
    var page = frame.current
    // Following beta, so its line offers Versions, "and channels" for the one it follows.
    var versions = page.page.clients[0].actions.filter(function(a) { return a.name === "versions" })
    compare(versions.map(function(a) { return a.tooltip }), ["Versions and channels (v)"])
    keyClick("v")
    tryVerify(function() { return ran("info").length > 1 }, 1000, "the releases read runs")
    compare(words(ran("info")[ran("info").length - 1].command), ["info", "--releases", "--", "wowi:23056"])
    settle(answers)
    compare(child("versionsHeader", page).title, "Versions on Retail")
    compare(page.page.versions.why, "Its source offers only its newest release.")
    // Follow stable releases, then the betas it follows; never alphas, which would only
    // be recorded.
    compare(page.page.versions.lines.map(function(l) { return [l.title, l.chips.map(function(c) { return c.text }), !!l.request] }),
      [["Follow stable releases", [], true], ["Follow betas", ["following"], false]])
    compare(frame.cursor, 1)
    keyClick(Qt.Key_Return)
    var preview = null
    tryVerify(function() { preview = runningOf("update"); return preview !== null }, 2000, "the switch is previewed")
    verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    compare(words(preview.command), ["update", "-t", "retail", "--channel=stable", "--", "Foo"])
    compare(ran("apply").length, 0, "nothing runs before Yes")
  }

  // ---- `v` again, and the undo first

  function test_v_again_closes_them_and_the_cursor_goes_back_to_the_client() {
    var answers = scene("versions-list-beta")
    var page = openFoo(answers)
    openVersions(page, answers)
    keyClick("j")
    compare(frame.cursor, 2)
    var reads = ran("info").length
    keyClick("v")
    compare(page.page.versions.open, false)
    // The client line, then the release notes' lines (omad-z3ur).
    compare(page.rows.length, 1 + page.page.notes.length)
    compare(page.rows[0].client, "Retail")
    compare(frame.cursor, 0)
    // Open again: the releases are not read twice.
    keyClick("v")
    compare(page.page.versions.lines.length, 6)
    compare(frame.cursor, 1)
    compare(ran("info").length, reads, "read once while the page is open")
  }

  // ---- another addon's page over this one

  // A dependency's page reuses the page's item (the frame hands it the new props): it
  // opens with its Versions closed and its notes folded, as a new page does, and asks no
  // releases; back on Foo's page, its Versions are closed too, as on a new page.
  function test_another_addons_page_opens_with_its_versions_closed() {
    var answers = scene("versions-list-beta")
    var page = openFoo(answers)
    openVersions(page, answers)
    // The scene's notes are one line each: the fold a toggle of v2's leaves.
    page.notesOpen = { "v2": true }
    var releases = ran("info").filter(function(l) { return words(l.command).indexOf("--releases") !== -1 }).length
    frame.openAddon("LibFoo", "")
    settle(answers)
    compare(frame.current, page, "the same item, given the dependency's props")
    compare(page.name, "LibFoo")
    compare(page.page.versions.open, false)
    compare(json(page.notesOpen), json({}))
    compare(ran("info").filter(function(l) { return words(l.command).indexOf("--releases") !== -1 }).length, releases,
      "no releases read for a Versions never opened")
    verify(frame.pop())
    settle(answers)
    compare(frame.current, page)
    compare(page.name, "Foo")
    compare(page.page.versions.open, false)
  }

  function json(value) {
    return JSON.stringify(value)
  }

  function test_the_undo_of_its_last_update_comes_first_and_previews() {
    var answers = scene("versions-list-fixed")
    answers.history = the("versions-history")
    var page = openFoo(answers)
    openVersions(page, answers)
    var first = page.page.versions.lines[0]
    compare(first.kind, "undo")
    verify(first.title.indexOf("Undo the update from ") === 0, first.title)
    var v1 = page.page.versions.lines.filter(function(l) { return l.title === "v1" })[0]
    compare(v1.chips.map(function(c) { return c.text }), ["installed", "installed as a fixed version"])
    compare(frame.cursor, 1)
    keyClick(Qt.Key_Return)
    var undo = null
    tryVerify(function() { undo = runningOf("undo"); return undo !== null }, 2000, "its undo previews")
    verify(undo.command.indexOf("--dry-run") !== -1)
    var w = words(undo.command)
    compare(w.slice(0, 1), ["undo"])
    verify(w.indexOf("-t") !== -1 && w[w.indexOf("-t") + 1] === "retail", JSON.stringify(w))
  }

  // ---- a pasted source no one names (omad-8c50i.80)

  // gh:o/vuh pasted in Search, read as the binary reads a GitHub source neither installed
  // nor in the catalog (`name` null, its source calling it vuh), on the per-client scene:
  // each line offers what the page Search opens offers, Versions included; `v`, or its
  // button, reads the releases by ref, and a release previews its install by that ref,
  // its label naming the addon as the page's title does (never a name the CLI records).
  function test_a_pasted_source_no_one_names_offers_its_versions_by_keys() {
    pastedVersions(false)
  }

  function test_a_pasted_source_no_one_names_offers_its_versions_by_mouse() {
    pastedVersions(true)
  }

  // The `--reason` a launch ran with.
  function reasonOf(launch) {
    return launch.command[launch.command.indexOf("--reason") + 1]
  }

  // The per-client scene (gh:o/vuh on the 4.3.4 client, Classic Era and Retail, installed
  // on none), its answers.
  function perClient() {
    return { "status": the("per-client-status"), "status_full": the("per-client-status"), "list": the("per-client-list"),
      "errors": envelope("errors", { "targets": [] }), "backup": envelope("backup list", { "targets": [] }),
      "catalog": envelope("search", { "results": [], "sources_skipped": [] }), "history": the("history-empty"),
      "auto": envelope("backup create", { "dry_run": false, "run": null, "targets": [] }),
      "info": the("info-gh-per-client"), "releases": the("releases-gh-per-client") }
  }

  // gh:o/vuh's page over Search, `width` px wide (540 when not given): pasted, so named by
  // no one, or by its name; the keyboard on its line `at`.
  function openVuh(answers, pasted, at, width) {
    ProcessRegistry.reset()
    service = serviceComponent.createObject(testCase, { "bellDebounceMs": 10, "localDeadlineMs": 600000,
      "networkDeadlineMs": 600000, "killGraceMs": 60, "streamGraceMs": 30 })
    frame = frameComponent.createObject(testCase, { "svc": service })
    if (width) frame.width = width
    service.setPanelOpen("versions", true)
    frame.opened = true
    settle(answers)
    frame.showView("search")
    settle(answers)
    verify(pasted ? frame.openLink("gh:o/vuh") : frame.openAddon("vuh", "gh:o/vuh"))
    settle(answers)
    var page = frame.current
    compare(json([page.page.title, page.page.name, page.page.ref]), json(["vuh", pasted ? "" : "vuh", "gh:o/vuh"]))
    frame.focusItem.forceActiveFocus()
    tryVerify(function() { return frame.focusItem.activeFocus })
    frame.cursor = at
    frame.cursorActive = true
    return page
  }

  function pastedVersions(mouse) {
    var answers = perClient()
    var page = openVuh(answers, true, 0)
    compare(json(page.page.clients.map(function(c) { return [c.target, c.actions.map(function(a) { return a.name })] })),
      json([["cata", ["versions"]], ["era", ["install", "versions"]], ["retail", ["install", "versions"]]]),
      "the buttons the page Search opens offers")
    var before = ran("info").length
    if (mouse) {
      laidOut()
      var button = child("action_versions", child("clientLine_cata", page))
      mouseClick(button, button.width / 2, button.height / 2)
    } else {
      keyClick("v")
    }
    tryVerify(function() { return ran("info").length > before }, 1000, "the releases read runs")
    var read = ran("info")[ran("info").length - 1]
    compare(json(words(read.command)), json(["info", "--releases", "--", "gh:o/vuh"]), "read by ref")
    compare(reasonOf(read), "Listing vuh's releases (bar widget)")
    settle(answers)
    compare(page.page.versions.target, "cata")
    compare(json(page.page.versions.lines.map(function(l) { return l.title })), json(["v2", "v1"]), "only the releases")
    var v2 = page.page.versions.lines[0]
    // Their answer brought the cursor to the first release, in view (omad-8c50i.81).
    tryVerify(function() { return frame.cursor === v2.index }, 2000, "the cursor on v2: " + frame.cursor)
    laidOut()
    verify(onScreen(page.rowItem(v2.index)), "v2 is in view")
    if (mouse) {
      var line = child("versionLine_" + v2.key, page)
      scrollTo(line)
      mouseClick(line, 40, line.height / 2)
    } else {
      keyClick(Qt.Key_Return)
    }
    var preview = null
    tryVerify(function() { preview = runningOf("install"); return preview !== null }, 2000, "the release's install previews")
    verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    compare(json(words(preview.command)), json(["install", "-t", "cata", "--version=v2", "--no-pin", "--", "gh:o/vuh"]), "installed by ref")
    compare(reasonOf(preview), "Install vuh v2 on Cataclysm 4.3.4 private server (bar widget)")
  }

  // ---- the cursor when the releases land (omad-8c50i.81)

  // Versions on Classic Era, a line without the addon, have no line until the releases
  // land, after Retail's line: their answer brings the cursor to the first release, in
  // view, so one `j` reaches v1.
  function test_a_line_without_the_addon_moves_to_its_first_release_when_they_land_540() {
    firstReleaseOnAnswer(540)
  }

  function test_a_line_without_the_addon_moves_to_its_first_release_when_they_land_400() {
    firstReleaseOnAnswer(400)
  }

  function firstReleaseOnAnswer(width) {
    var answers = perClient()
    var page = openVuh(answers, false, 1, width)
    compare(page.page.clients[1].target, "era")
    keyClick("v")
    tryVerify(function() { return runningOf("info") !== null }, 1000, "the releases read runs")
    compare([page.page.versions.target, page.page.versions.state, frame.cursor], ["era", "reading", 1],
      "while they are read, the cursor stays on Classic Era")
    settle(answers)
    compare(json(page.page.versions.lines.map(function(l) { return [l.title, l.index] })), json([["v2", 3], ["v1", 4]]))
    tryVerify(function() { return frame.cursor === 3 }, 2000, "the cursor on v2: " + frame.cursor)
    laidOut()
    verify(onScreen(page.rowItem(3)), "v2 is in view")
    keyClick("j")
    compare(frame.cursor, 4, "one j reaches v1")
    compare(page.page.lines[frame.cursor].title, "v1")
  }

  // A player who moved the cursor while the read ran keeps it where they put it.
  function test_the_releases_answer_leaves_a_cursor_the_player_moved() {
    var answers = perClient()
    var page = openVuh(answers, false, 1)
    keyClick("v")
    tryVerify(function() { return runningOf("info") !== null }, 1000, "the releases read runs")
    keyClick("j")
    compare(frame.cursor, 2, "on Retail while they are read")
    settle(answers)
    compare(page.page.versions.lines.length, 2, "they landed")
    wait(50)
    compare(frame.cursor, 2, "the answer left the cursor on Retail")
  }
}
