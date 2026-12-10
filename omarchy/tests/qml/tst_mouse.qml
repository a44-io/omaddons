import QtQuick
import QtTest
import Quickshell
import Quickshell.Io
import qs.Commons
import "../.."
import "../../Model.js" as Model
import "Versions.js" as Versions
import "Fixtures.js" as Fixtures

// The mouse (1n2p.15, design doc §4) on the real Service and frame, over envelopes the
// binary wrote: the pointer moving over a row puts the cursor on it, a row moving under a
// still pointer (a key, a scroll) never takes it, one click opens a row as Enter does in
// every list and on a page, and the cursored row's action buttons run their verb with
// one click, never the row's.
TestCase {
  id: testCase
  name: "Mouse"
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
    PanelView {}
  }

  function begin(answers, height) {
    ProcessRegistry.reset()
    service = serviceComponent.createObject(testCase, { "bellDebounceMs": 10, "localDeadlineMs": 600000,
      "networkDeadlineMs": 600000, "killGraceMs": 60, "streamGraceMs": 30 })
    verify(service !== null)
    frame = frameComponent.createObject(testCase, { "svc": service, "width": 540, "height": height || 720 })
    verify(frame !== null)
    service.setPanelOpen("mouse", true)
    frame.opened = true
    settle(answers)
    frame.setFilter("")
    frame.focusItem.forceActiveFocus()
    tryVerify(function() { return frame.focusItem.activeFocus })
  }

  function cleanup() {
    // A launch's `started` arrives a turn later (the Process stub): let it, first.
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

  function the(name) { return { "text": Fixtures.text(name), "code": 0 } }

  function envelope(command, data) {
    return { "text": JSON.stringify({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": command,
      "exit_code": 0, "partial": false, "data": data, "warnings": [], "commands": [] }) }
  }

  function quiet(status) {
    return { "status": the(status), "status_full": the(status), "list": envelope("list", { "targets": [] }),
      "errors": envelope("errors", { "targets": [] }), "backup": envelope("backup list", { "targets": [] }),
      "catalog": envelope("search", { "results": [], "sources_skipped": [] }), "history": the("history-empty"),
      "auto": envelope("backup create", { "dry_run": false, "run": null, "targets": [] }) }
  }

  function settle(answers) {
    for (var round = 0; round < 40; round++) {
      var answered = 0
      var running = pending()
      for (var i = 0; i < running.length; i++) {
        var w = words(running[i].command)
        var key = w[0] === "status" ? (w.indexOf("--cached") !== -1 ? "status" : "status_full")
          : w[0] === "backup" && w[1] === "create" && w.indexOf("--auto") !== -1 ? "auto"
          : w[0] === "search" && w.indexOf("--catalog") !== -1 ? "catalog" : w[0]
        if (!answers.hasOwnProperty(key)) continue
        running[i].process.finish(answers[key].code || 0, answers[key].text, "streamFirst")
        answered++
      }
      wait(answered ? 5 : 15)
      if (!answered && round > 2) break
    }
  }

  function child(name, from) {
    var found = findChild(from || frame, name)
    verify(found !== null, "no " + name)
    return found
  }

  // Every item laid out where it shows (no positioner's layout pending), so a pointer
  // reaches what the player would see; at once when nothing is pending.
  function laidOut() {
    verify(waitForPolish(testCase.Window.window), "the window's layout settles")
  }

  // A row's own target: the AddonRow in a view's delegate (under its day or section
  // heading), or the delegate itself when it is its own row (Issues).
  function addonRowIn(item) {
    if (!item) return null
    if (item.shownActions !== undefined && item.activated !== undefined) return item
    for (var i = 0; i < item.children.length; i++) {
      var found = addonRowIn(item.children[i])
      if (found) return found
    }
    return null
  }

  function rowTarget(i) {
    var item = frame.currentView.rowItem(i)
    verify(item !== null, "row " + i + " is built")
    return addonRowIn(item) || item
  }

  // `view` shown and read, over `answers`.
  function show(view, answers) {
    frame.showView(view)
    if (view === "errors" || view === "backups") service.readAgain(view)
    settle(answers)
    tryVerify(function() { return frame.currentView && frame.currentView.rowCount > 0 }, 2000, view + " has rows")
    return frame.currentView
  }

  // ---- one click opens

  function test_one_click_opens_a_row_in_every_list_data() {
    var updates = quiet("status-updates")
    updates.list = the("plan-list-after")
    var errors = quiet("status-errors")
    errors.errors = the("errors")
    var history = quiet("status-updates")
    history.history = the("history")
    var backups = quiet("status-updates")
    backups.backup = the("backups")
    return [
      { "tag": "updates", "view": "updates", "answers": updates },
      { "tag": "installed", "view": "installed", "answers": updates },
      { "tag": "errors", "view": "errors", "answers": errors },
      { "tag": "history", "view": "history", "answers": history },
      { "tag": "backups", "view": "backups", "answers": backups },
    ]
  }

  function test_one_click_opens_a_row_in_every_list(data) {
    begin(data.answers)
    show(data.view, data.answers)
    compare(frame.topPage, null)
    var row = rowTarget(0)
    mouseClick(row, Math.min(40, row.width / 4), Math.min(12, row.height / 2))
    verify(frame.topPage !== null, "one click opened the row's page in " + data.view)
    // Back, on the row the click opened (the frame keeps it under the page, §2.4).
    keyClick(Qt.Key_Escape)
    compare(frame.topPage, null)
    compare(frame.cursor, 0)
    verify(frame.cursorActive)
  }

  // Issues: a row's click is its Enter, the fix previewed first, else its explanation.
  function test_one_click_on_a_problem_runs_its_enter() {
    var answers = quiet("status-attention")
    begin(answers)
    frame.showView("issues")
    settle(answers)
    var view = frame.currentView
    tryVerify(function() { return view.rowCount > 0 })
    var row = view.rows[0]
    var before = ProcessRegistry.launches.length
    mouseClick(rowTarget(0), 4, 6)
    if (row.primary === "explain") verify(frame.topPage !== null, "its explanation")
    else {
      compare(row.primary, "fix")
      tryVerify(function() { return ProcessRegistry.launches.length > before }, 1000, "its fix runs")
      verify(ProcessRegistry.launches[ProcessRegistry.launches.length - 1].command.indexOf("--dry-run") !== -1, "previewed first")
    }
  }

  // A page's lines open as a list's rows do: the change's addon, by one click.
  function test_one_click_opens_a_line_on_a_page() {
    var answers = quiet("status-updates")
    answers.history = the("history")
    begin(answers)
    var history = show("history", answers)
    // The first change whose page has an addon's line (a restore's has none).
    var page = null
    var at = -1
    for (var r = 0; r < history.rows.length && at < 0; r++) {
      frame.cursor = r
      frame.cursorActive = true
      keyClick(Qt.Key_Return)
      verify(frame.topPage !== null, "the change's page")
      page = frame.current
      for (var i = 0; i < page.rows.length && at < 0; i++) if (page.rows[i].addon) at = i
      if (at < 0) keyClick(Qt.Key_Escape)
    }
    verify(at >= 0, "a change with an addon's line")
    compare(frame.pages.length, 1)
    laidOut()
    var line = child("itemLine_" + at, page)
    var addon = page.rows[at].addon
    mouseClick(line, 30, line.height / 2)
    compare(frame.pages.length, 2, "one click opened the addon's page")
    compare(frame.topPage.title, addon)
    // omad-8c50i.66: the line's chevron says where it goes, and its click goes there too.
    keyClick(Qt.Key_Escape)
    compare(frame.pages.length, 1)
    laidOut()
    var chevron = child("itemOpen_" + at, frame.current)
    mouseMove(chevron, chevron.width / 2, chevron.height / 2)
    compare(chevron.tooltipText, "Open " + Model.possessive(addon) + " page (Enter)")
    mouseClick(chevron, chevron.width / 2, chevron.height / 2)
    compare(frame.pages.length, 2, "the chevron's click opened the addon's page")
    compare(frame.topPage.title, addon)
  }

  // ---- hover

  function test_hover_moves_the_cursor_only_when_the_pointer_moves() {
    var answers = quiet("status-updates")
    answers.list = the("plan-list-after")
    begin(answers)
    show("updates", answers)
    var second = rowTarget(1)
    mouseMove(second, 40, 10)
    mouseMove(second, 50, 10)
    compare(frame.cursor, 1, "the pointer moved over the second row")
    verify(frame.cursorActive)
    keyClick("j")
    compare(frame.cursor, 2)
    // The same pointer, still: the keys keep the cursor.
    mouseMove(second, 50, 10)
    compare(frame.cursor, 2, "a still pointer does not take the cursor back")
    var first = rowTarget(0)
    mouseMove(first, 40, 10)
    mouseMove(first, 50, 10)
    compare(frame.cursor, 0, "a moving pointer does")
    compare(frame.topPage, null, "hovering opens nothing")
  }

  function test_a_list_scrolled_under_a_still_pointer_keeps_the_cursor() {
    var answers = quiet("status-updates")
    answers.list = the("plan-list-after")
    // Short enough that the rows scroll.
    begin(answers, 330)
    show("updates", answers)
    var flick = child("contentFlick")
    tryVerify(function() { return flick.contentHeight > flick.height }, 1000, "the content overflows")
    var first = rowTarget(0)
    var at = first.mapToItem(testCase, 40, 6)
    mouseMove(testCase, at.x - 6, at.y)
    mouseMove(testCase, at.x, at.y)
    compare(frame.cursor, 0)
    var top = flick.contentY
    // Two ticks: the Flickable scrolls by the time between them.
    mouseWheel(testCase, at.x, at.y, 0, -120)
    wait(50)
    mouseWheel(testCase, at.x, at.y, 0, -120)
    tryVerify(function() { return flick.contentY > top && !flick.moving }, 2000, "the wheel scrolled the rows")
    // Another row is under the pointer now, which has not moved.
    mouseMove(testCase, at.x, at.y)
    compare(frame.cursor, 0, "rows moving under a still pointer do not take the cursor")
  }

  // omad-8c50i.93: the panel widened (a Width step) or zoomed moves the frame on screen,
  // its right edge kept as the kit anchors it, and so its rows under a still pointer,
  // which Qt hovers again at the same place: no motion, so the keys keep the cursor.
  function test_a_panel_moved_under_a_still_pointer_keeps_the_cursor() {
    var answers = quiet("status-updates")
    answers.list = the("plan-list-after")
    begin(answers)
    show("updates", answers)
    var second = rowTarget(1)
    var at = second.mapToItem(testCase, 40, 10)
    mouseMove(testCase, at.x - 6, at.y)
    mouseMove(testCase, at.x, at.y)
    compare(frame.cursor, 1, "the pointer moved over the second row")
    keyClick("j")
    compare(frame.cursor, 2)
    // A few pixels at a time, past the gate's threshold, so the pointer stays over the
    // row's own area rather than a control in it.
    var right = frame.x + frame.width
    for (var wider of [4, 8, 12]) {
      frame.width += 4
      frame.x = right - frame.width
      laidOut()
      mouseMove(testCase, at.x, at.y)
      compare(frame.cursor, 2, "the frame " + wider + " px wider under a still pointer")
    }
    var first = rowTarget(0)
    mouseMove(first, 40, 10)
    mouseMove(first, 50, 10)
    compare(frame.cursor, 0, "a moving pointer still takes it")
  }

  // ---- the cursored row's actions

  function test_the_cursored_rows_action_runs_its_verb_on_one_click() {
    var answers = quiet("status-updates")
    answers.list = the("plan-list-after")
    begin(answers)
    show("updates", answers)
    var row = rowTarget(0)
    // The pointer puts the cursor on the row; its buttons show.
    mouseMove(row, 30, 10)
    mouseMove(row, 40, 10)
    compare(frame.cursor, 0)
    tryVerify(function() { return row.shownActions.length > 0 }, 1000, "the cursored row shows its actions")
    laidOut()
    var name = row.shownActions[0].name
    compare(name, "update")
    var button = child("action_update", row)
    verify(String(button.tooltipText).indexOf("(u)") !== -1, "its key in the tooltip: " + button.tooltipText)
    mouseClick(button, button.width / 2, button.height / 2)
    var update = null
    tryVerify(function() { update = runningOf("update"); return update !== null }, 1000)
    verify(update.command.indexOf("--dry-run") !== -1, "previewed first")
    compare(frame.topPage, null, "the button's click is not the row's")
  }

  // ---- the key tip in Issues (omad-8c50i.21)

  // Its two buttons, by the pointer: Copy the line does what Enter does (wl-copy, then
  // keyHint Off), Not now what n does (keyHint Off, the row gone at once).
  function test_the_key_tips_buttons_copy_and_put_it_away_by_mouse() {
    var answers = quiet("status-idle")
    begin(answers)
    service.openedByMouse = true
    var view = show("issues", answers)
    var spy = Qt.createQmlObject('import QtTest; SignalSpy { signalName: "settingRequested" }', testCase)
    spy.target = frame
    var at = view.rows.length - 1
    compare(view.rows[at].tip, "keyhint")
    laidOut()
    var copy = child("issueButton_copy", view.rowItem(at))
    mouseClick(copy, copy.width / 2, copy.height / 2)
    var copies = ProcessRegistry.launches.filter(function(l) { return l.command[0] === "wl-copy" })
    compare(copies.length, 1, "one click on Copy the line copies it")
    tryCompare(copies[0].process, "written", view.rows[at].text, 1000)
    copies[0].process.exit(0)
    tryCompare(spy, "count", 1, 1000)
    compare([spy.signalArguments[0][0], spy.signalArguments[0][1]], ["keyHint", "Off"])
    laidOut()
    var notNow = child("issueButton_not_now", view.rowItem(at))
    mouseClick(notNow, notNow.width / 2, notNow.height / 2)
    compare(spy.count, 2, "one click on Not now")
    compare([spy.signalArguments[1][0], spy.signalArguments[1][1]], ["keyHint", "Off"])
    verify(!view.rows.some(function(r) { return r.tip === "keyhint" }), "the row is gone at once")
    compare(frame.topPage, null, "the buttons' clicks are not the row's")
    spy.destroy()
  }

  // ---- the take-over sentence in Updates and Addons (omad-8c50i.39)

  // Its two buttons, by the pointer: See what can be taken over does what Enter does
  // (Issues, the cursor on the take-over), Not now what n does (takeOverHint Off, Search).
  function test_the_take_over_sentences_buttons_by_mouse() {
    var answers = quiet("status-adoptable")
    answers.list = the("list-adoptable")
    begin(answers)
    var spy = Qt.createQmlObject('import QtTest; SignalSpy { signalName: "settingRequested" }', testCase)
    spy.target = frame
    frame.showView("updates")
    settle(answers)
    laidOut()
    var see = child("emptyAction", frame.currentView)
    // Its key in its tooltip, never beside it (omad-8c50i.46).
    compare([see.text, see.tooltipText], ["See what can be taken over", "See what can be taken over (Enter)"])
    mouseClick(see, see.width / 2, see.height / 2)
    compare(frame.view, "issues")
    settle(answers)
    var offer = frame.currentView.rows.filter(function(r) { return !!r.go && r.go.kind === "adopt" })[0]
    compare([frame.cursorActive, frame.cursor, offer.target], [true, offer.index, "retail"])
    compare(runningOf("adopt"), null, "one click previews nothing")
    frame.showView("installed")
    settle(answers)
    laidOut()
    var notNow = child("emptySecond", frame.currentView)
    compare([notNow.text, notNow.tooltipText], ["Not now", "Not now (n)"])
    mouseClick(notNow, notNow.width / 2, notNow.height / 2)
    compare([spy.count, spy.signalArguments[0][0], spy.signalArguments[0][1]], [1, "takeOverHint", "Off"])
    compare(child("viewState", frame.currentView).viewState.sentence, "No addons yet. Find some in Search.")
    compare(frame.view, "installed")
    spy.destroy()
  }

  // omad-take-over-follow-ups-hh9z7.1: two clients with addons to take over, which
  // `status` folds into one bare `adopt`. See what can be taken over lands on Take over
  // all, and one click on its button previews every client's take-over: `adopt --apply`
  // naming no client.
  function test_take_over_all_by_mouse() {
    var answers = quiet("status-adoptable-clients")
    answers.list = the("list-adoptable-clients")
    begin(answers)
    frame.showView("updates")
    settle(answers)
    laidOut()
    var see = child("emptyAction", frame.currentView)
    mouseClick(see, see.width / 2, see.height / 2)
    compare(frame.view, "issues")
    settle(answers)
    var offers = frame.currentView.rows.filter(function(r) { return !!r.go && r.go.kind === "adopt" })
    compare(offers.length, 1, "one take-over for both clients")
    compare([frame.cursorActive, frame.cursor, offers[0].target, offers[0].title],
      [true, offers[0].index, "", "3 addons on 2 clients were installed by hand or by another addon manager."])
    laidOut()
    var button = child("issueButton_fix", frame.currentView.rowItem(offers[0].index))
    compare(button.text, "Take over all")
    compare(runningOf("adopt"), null, "nothing previewed before the click")
    mouseClick(button, button.width / 2, button.height / 2)
    var preview = runningOf("adopt")
    verify(preview !== null, "one click previews the take-over")
    var argv = words(preview.command)
    verify(argv.indexOf("--apply") !== -1 && argv.indexOf("-t") === -1 && argv.indexOf("--target") === -1,
      "every client's: " + JSON.stringify(argv))
  }

  // ---- the addons omaddons doesn't manage, in Addons (omad-take-over-follow-ups-hh9z7.4)

  // Each button by the pointer does what its key does: Don't ask again runs `ignore` with
  // no sheet, Take over previews that addon's take-over, and Ask again, in the group the
  // title's click opens, runs `unignore`.
  function test_an_unmanaged_addons_buttons_by_mouse() {
    var answers = quiet("status-unmanaged")
    answers.list = the("list-unmanaged")
    begin(answers)
    frame.setFilter("retail")
    var view = show("installed", answers)
    compare(view.rows.map(function(r) { return r.name }), ["Baz", "DBM", "Loose", "MyAddon"])
    var press = function(name, at) {
      laidOut()
      var button = child("rowButton_" + name, view.rowItem(at))
      frame.ensureCursorVisible()
      mouseClick(button, button.width / 2, button.height / 2)
    }
    press("leave_alone", 3)
    var ignored = null
    tryVerify(function() { ignored = runningOf("ignore"); return ignored !== null }, 1000)
    compare(words(ignored.command), ["ignore", "-t", "retail", "--", "MyAddon"])
    verify(ignored.command.indexOf("--dry-run") === -1 && service.confirm === null, "no sheet asks")
    ignored.process.finish(0, Fixtures.text("unmanaged-ignore"), "streamFirst")
    tryVerify(function() { return service.lastResult !== null }, 1000)
    compare(service.lastResult.line, "omaddons won't ask about MyAddon again. It stays as it is, unmanaged.")
    // The lists are read again: MyAddon is left alone, its group closed.
    answers = quiet("status-left-alone")
    answers.list = the("list-left-alone")
    settle(answers)
    compare(view.rows.map(function(r) { return r.name }), ["Baz", "DBM", "Loose", "Left alone (1)"])
    laidOut()
    var title = child("leftAloneTitle", view.rowItem(3))
    mouseClick(title, 30, title.height / 2)
    compare(view.rows.map(function(r) { return r.name }), ["Baz", "DBM", "Loose", "Left alone (1)", "MyAddon"])
    press("ask_again", 4)
    var asked = null
    tryVerify(function() { asked = runningOf("unignore"); return asked !== null }, 1000)
    compare(words(asked.command), ["unignore", "-t", "retail", "--", "MyAddon"])
    asked.process.finish(0, Fixtures.text("unmanaged-unignore"), "streamFirst")
    tryVerify(function() { return service.lastResult.line === "omaddons will ask about MyAddon again." }, 1000, "the result line")
    answers = quiet("status-unmanaged")
    answers.list = the("list-unmanaged")
    settle(answers)
    press("take_over", 3)
    var preview = null
    tryVerify(function() { preview = runningOf("adopt"); return preview !== null }, 1000)
    compare(words(preview.command), ["adopt", "-t", "retail", "--", "MyAddon"])
    verify(preview.command.indexOf("--dry-run") !== -1, "previewed first")
    preview.process.finish(0, Fixtures.text("adopt-one-preview"), "streamFirst")
    tryVerify(function() { return service.confirm !== null }, 1000, "the plan sheet")
    compare(service.confirm.sheet.title, "Take over MyAddon on Retail?")
    compare(frame.topPage, null, "the buttons' clicks are not the row's")
  }

  // ---- Search's chooser

  function test_searchs_chooser_follows_the_pointer_and_installs_on_one_click() {
    var answers = quiet("status-updates")
    answers.search = the("search-catalog")
    begin(answers)
    frame.showView("search")
    settle(answers)
    keyClick("s")
    var search = frame.currentView
    var field = child("searchField", search)
    tryVerify(function() { return field.activeFocus })
    field.text = "advanced"
    keyClick(Qt.Key_Return)
    settle(answers)
    tryVerify(function() { return search.rowCount > 0 })
    var at = -1
    for (var i = 0; i < search.rows.length && at < 0; i++)
      if (search.rows[i].targets.filter(function(t) { return t.eligible }).length >= 2) at = i
    verify(at >= 0)
    frame.cursor = at
    frame.cursorActive = true
    keyClick("i")
    verify(search.chooserOpen)
    // Its lines laid out where they show, before the pointer reaches for them.
    laidOut()
    var choices = child("chooserTargets", search)
    var line = choices.itemAt(2)
    mouseMove(line, 30, line.height / 2)
    mouseMove(line, 40, line.height / 2)
    compare(search.chooserCursor, 2, "the pointer moved over the second client")
    keyClick("k")
    compare(search.chooserCursor, 1)
    mouseMove(line, 40, line.height / 2)
    compare(search.chooserCursor, 1, "a still pointer does not take it back")
    var target = search.chooserChoices[2].id
    mouseClick(line, 40, line.height / 2)
    var install = null
    tryVerify(function() { install = runningOf("install"); return install !== null }, 1000)
    var argv = words(install.command)
    compare(argv[argv.indexOf("-t") + 1], target, "into the client clicked: " + JSON.stringify(argv))
    verify(install.command.indexOf("--dry-run") !== -1, "previewed first")
    verify(!search.chooserOpen)
  }

  // omad-8c50i.60: under All, + on a result one client can take previews it there at once;
  // the chooser never opens.
  function test_plus_on_a_result_one_client_can_take_previews_there() {
    var answers = quiet("status-updates")
    answers.search = the("search-one-client")
    begin(answers)
    frame.showView("search")
    settle(answers)
    keyClick("s")
    var search = frame.currentView
    var field = child("searchField", search)
    tryVerify(function() { return field.activeFocus })
    field.text = "bar"
    keyClick(Qt.Key_Return)
    settle(answers)
    tryVerify(function() { return search.rowCount > 0 })
    var at = -1
    for (var i = 0; i < search.rows.length && at < 0; i++) if (search.rows[i].name === "Bar") at = i
    verify(at >= 0, "Bar is a result")
    compare(search.rows[at].targets.filter(function(t) { return t.eligible }).map(function(t) { return t.id }), ["retail"],
      "Retail alone can take it")
    var row = rowTarget(at)
    mouseMove(row, 30, 10)
    mouseMove(row, 40, 10)
    compare(frame.cursor, at)
    tryVerify(function() { return row.shownActions.length > 0 }, 1000, "the cursored row shows its buttons")
    laidOut()
    var plus = child("action_install", row)
    mouseClick(plus, plus.width / 2, plus.height / 2)
    verify(!search.chooserOpen, "no chooser")
    var install = null
    tryVerify(function() { install = runningOf("install"); return install !== null }, 1000)
    var argv = words(install.command)
    compare(argv.slice(argv.indexOf("-t")), ["-t", "retail", "--", "gh:o/bar"], "Bar, on Retail: " + JSON.stringify(argv))
    verify(install.command.indexOf("--dry-run") !== -1, "previewed first")
    verify(!search.chooserOpen, "still no chooser")
  }
}
