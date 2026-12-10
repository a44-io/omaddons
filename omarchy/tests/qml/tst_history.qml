import QtQuick
import QtTest
import Quickshell
import Quickshell.Io
import qs.Commons
import "../.."
import "../../Model.js" as Model
import "Versions.js" as Versions
import "Fixtures.js" as Fixtures

// History (1n2p.30) on the real Service and frame, over envelopes the binary wrote
// (pipeline step 1's history scene, tests/omarchy_widget.rs history_fixtures): `7`
// reads every change locally, with no actor (an explicit `--actor` filters `history`);
// the rows, `/` and Esc; Ctrl+Z on a cursored change previews `undo --run` in the plan
// sheet and Yes applies exactly that plan, for an update, a removal and a restore; a
// change already undone, or one undo never reverts, says why in its kind's words and runs
// nothing; Enter opens a change's page, whose buttons undo all of it or one client's
// part; a backup's page and an export's say nothing about undo, and a backup's links the
// backup it made (omad-8c50i.64).
TestCase {
  id: testCase
  name: "History"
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

  function init() {
    ProcessRegistry.reset()
    Quickshell.resetDetachedCommands()
    service = serviceComponent.createObject(testCase, { "bellDebounceMs": 10, "localDeadlineMs": 600000,
      "networkDeadlineMs": 600000, "killGraceMs": 60, "streamGraceMs": 30 })
    verify(service !== null)
    frame = frameComponent.createObject(testCase, { "svc": service })
    verify(frame !== null)
    service.setPanelOpen("history", true)
    frame.opened = true
    settle(answers())
    compare(service.phase, "ok")
    frame.setFilter("")
    frame.focusItem.forceActiveFocus()
    tryVerify(function() { return frame.focusItem.activeFocus })
  }

  function cleanup() {
    if (frame) frame.destroy()
    if (service) service.destroy()
    frame = null
    service = null
    ProcessRegistry.reset()
    wait(0)
  }

  // ---- helpers

  // The command words after the standard flags, by name (History's read names no actor).
  function words(command) {
    var i = 1
    while (i < command.length) {
      if (command[i] === "--json" || command[i] === "--dry-run") i += 1
      else if (["--actor", "--reason", "--progress", "--if-match"].indexOf(command[i]) !== -1) i += 2
      else break
    }
    return command.slice(i)
  }

  function the(name) { return { "text": Fixtures.text(name), "code": 0 } }

  // What the reads answer: the everyday scene, and History's.
  function answers() {
    return { "status": the("status-updates"), "status_full": the("status-updates"), "list": the("list"), "errors": the("errors"),
      "backup": the("backups"), "history": the("history") }
  }

  // The running omaddons launches, oldest first.
  function pending() {
    var out = []
    for (var i = 0; i < ProcessRegistry.launches.length; i++) {
      var launch = ProcessRegistry.launches[i]
      if (launch.command[1] !== "--json" || !launch.process || launch.process.running !== true) continue
      out.push(launch)
    }
    return out
  }

  // Every launch whose words start with `word`, oldest first.
  function launched(word) {
    return ProcessRegistry.launches.filter(function(l) { return l.command[1] === "--json" && words(l.command)[0] === word })
  }

  function last(word) {
    var all = launched(word)
    return all.length ? all[all.length - 1] : null
  }

  function launchLog() {
    return JSON.stringify(ProcessRegistry.launches.map(function(l) { return words(l.command) }))
  }

  // Answers every running read from `answers` (by its first word; `status` with its
  // scan apart), until none is left to answer; a change (undo, apply) is answered by
  // the test itself.
  function settle(answers) {
    for (var round = 0; round < 40; round++) {
      var answered = 0
      var running = pending()
      for (var i = 0; i < running.length; i++) {
        var w = words(running[i].command)
        var key = w[0] === "status" ? (w.indexOf("--cached") !== -1 ? "status" : "status_full")
          : (w[0] === "backup" && w[1] === "create" ? "auto" : w[0])
        if (key === "auto") {
          running[i].process.finish(0, JSON.stringify({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION,
            "command": "backup create", "exit_code": 0, "partial": false, "data": { "dry_run": false, "run": null, "targets": [] },
            "warnings": [], "commands": [] }), "streamFirst")
          answered++
          continue
        }
        if (!answers.hasOwnProperty(key)) continue
        running[i].process.finish(answers[key].code || 0, answers[key].text, "streamFirst")
        answered++
      }
      wait(answered ? 5 : 15)
      if (!answered && round > 2) break
    }
  }

  // Half an hour after the scene's newest change, as model.test.js's `soon()`. The
  // fixture's times are moved to a fixed midday (history_fixtures), so the panel's own
  // clock would read its day as a date weeks ago.
  function soon() {
    return Date.parse(JSON.parse(Fixtures.text("history")).data.entries[0].at) + 30 * 60000
  }

  // History open, its rows read, the panel's clock half an hour after the scene.
  function openHistory() {
    keyClick("7")
    compare(frame.view, "history")
    settle(answers())
    frame.nowMs = soon()
    tryVerify(function() { return frame.currentView && frame.currentView.rowCount > 0 }, 2000, "History lists the scene's changes")
    return frame.currentView
  }

  function rowIndex(view, title) {
    for (var i = 0; i < view.rows.length; i++) if (view.rows[i].title === title) return i
    fail("no row " + title + " in " + JSON.stringify(view.rows.map(function(r) { return r.title })))
    return -1
  }

  // Ctrl+Z on the row titled `title`: its undo previewed (`undo --run=<run>`), the plan
  // sheet titled `sheetTitle` from History's lines (omad-8c50i.65: the view read them, so
  // the undo reads nothing more), then Yes applies exactly that plan; the result says
  // what was undone.
  function undoesThrough(title, previewFixture, applyFixture, sheetTitle) {
    var history = openHistory()
    var at = rowIndex(history, title)
    history.select(at)
    var run = history.rows[at].run
    var reads = launched("history").length
    keyClick(Qt.Key_Z, Qt.ControlModifier)
    var preview = last("undo")
    verify(preview !== null, title + ": Ctrl+Z previews its undo: " + launchLog())
    verify(preview.command.indexOf("--dry-run") !== -1, title + ": a preview")
    compare(words(preview.command), ["undo", "--run=" + run], title)
    preview.process.finish(0, Fixtures.text(previewFixture), "streamFirst")
    tryVerify(function() { return frame.confirming }, 2000, title + ": the plan sheet opens")
    var sheet = findChild(frame, "planSheet")
    compare(sheet.plan.title, sheetTitle, Model.dialogText(sheet.plan))
    compare(launched("history").length, reads, title + ": History was read already")
    compare(launched("apply").length, 0, title + ": nothing runs before Yes")
    tryVerify(function() { return sheet.keyItem.activeFocus })
    keyClick("y")
    var apply = last("apply")
    verify(apply !== null, title + ": Yes applies the plan: " + launchLog())
    compare(words(apply.command), ["apply", JSON.parse(Fixtures.text(previewFixture)).data.plan_id], title)
    compare(launched("undo").length, 1, title + ": the undo runs only through its plan")
    apply.process.finish(0, Fixtures.text(applyFixture), "streamFirst")
    tryVerify(function() { return service.lastResult !== null }, 2000, title + ": a result")
    verify(service.lastResult.line.indexOf("Undid ") === 0, service.lastResult.line)
  }

  // ---- the tests

  function test_seven_reads_every_change_with_no_actor() {
    var history = openHistory()
    var read = last("history")
    compare(words(read.command), ["history", "-v", "--limit", String(Model.HISTORY_LIMIT)])
    compare(read.command.indexOf("--actor"), -1, "an explicit --actor would filter history to the panel's own changes")
    compare(history.rows[0].title, "Restored the settings")
    compare(history.rows[0].group, "Today")
    verify(history.rows.some(function(r) { return r.actorWords === "an agent" }), "an agent's changes are listed")
    verify(history.rows.some(function(r) { return r.actorWords === "you, in a terminal" }), "a terminal's changes are listed")
    compare(findChild(history, "historyRow_0") !== null, true)
  }

  function test_slash_filters_and_esc_clears() {
    var history = openHistory()
    var all = history.rowCount
    keyClick("/")
    tryVerify(function() { return history.typing })
    keyClick("e")
    keyClick("l")
    keyClick("v")
    keyClick("u")
    keyClick("i")
    tryCompare(history, "rowCount", 1)
    compare(history.rows[0].title, "Removed Bar")
    compare(findChild(history, "filterCount").text, "1 of " + all)
    keyClick(Qt.Key_Escape)
    verify(!history.typing, "Esc leaves the box, the filter kept")
    compare(history.rowCount, 1)
    keyClick(Qt.Key_Escape)
    compare(history.rowCount, all, "Esc again clears the filter")
  }

  function test_ctrl_z_undoes_an_update_through_its_plan() {
    undoesThrough("Updated 2 addons", "history-undo-preview", "history-undo-apply", "Undo updating 2 addons?")
  }

  function test_ctrl_z_undoes_a_removal_through_its_plan() {
    undoesThrough("Removed Foo", "history-undo-remove-preview", "history-undo-remove-apply", "Undo removing Foo?")
  }

  function test_ctrl_z_undoes_a_restore_through_its_plan() {
    undoesThrough("Restored the settings", "history-undo-restore-preview", "history-undo-restore-apply", "Undo restoring the settings?")
  }

  // A change already undone, and ones undo never reverts: why, in words, each kind its
  // own (omad-8c50i.64); nothing runs.
  function test_a_change_that_cannot_be_undone_says_why() {
    var history = openHistory()
    var says = function(title, why) {
      history.select(rowIndex(history, title))
      keyClick(Qt.Key_Z, Qt.ControlModifier)
      compare(frame.notice, why, title)
    }
    says("Removed Bar", "It was already undone.")
    says("Changed a setting", "Undo doesn't change a setting back. Change it again in Settings.")
    says("Backed up the settings", "Nothing to undo. To remove the backup, delete it in Backups.")
    says("Saved the addon list", "Nothing to undo: saving the addon list changed no addon.")
    says("Marked Lua errors as seen", "Marking errors as seen can't be undone.")
    compare(launched("undo").length, 0, launchLog())
  }

  // The page of the History row titled `title`, opened by Enter.
  function pageOf(title) {
    var history = openHistory()
    history.select(rowIndex(history, title))
    keyClick(Qt.Key_Return)
    tryVerify(function() { return !!frame.current && frame.current !== history && frame.pages.length === 1 }, 2000, title + "'s page")
    return frame.current
  }

  // The window's layout settled, so a click lands where an item is drawn (a page made
  // again on Back places its lines on the next polish).
  function laidOut() {
    verify(waitForPolish(testCase.Window.window), "the window's layout settles")
  }

  // Answers each running `backup list` (a backup page's -v read, Backups' own) in turn.
  function answerBackupReads() {
    for (var round = 0; round < 8; round++) {
      pending().forEach(function(l) {
        var w = words(l.command)
        if (w[0] === "backup" && w[1] === "list")
          l.process.finish(0, Fixtures.text(w.indexOf("-v") !== -1 ? "history-backups-detail" : "history-backups"), "streamFirst")
      })
      wait(15)
    }
  }

  // omad-8c50i.64: a backup's page says nothing about undo and links the backup it made,
  // whose page it opens over the change page (omad-8c50i.66: with Backups not read yet,
  // that page reads them first).
  function test_a_backups_page_links_the_backup_it_made() {
    var page = pageOf("Backed up the settings")
    verify(!findChild(page, "why").visible, "no sentence about undo")
    compare(findChild(page, "pageUndo_0"), null)
    var line = findChild(page, "madeLine_0")
    verify(line !== null && line.visible, "the backup it made")
    compare([line.Accessible.role, line.Accessible.name, line.Accessible.description],
      [Accessible.Link, "The backup it made", "Open the backup's page (Enter)"])
    compare(findChild(page, "madeOpen_0").tooltipText, "Open the backup's page (Enter)")
    compare(page.rowCount, 1)
    keyClick("j")
    compare([frame.cursor, frame.cursorActive, line.hasCursor], [0, true, true])
    // Ctrl+Z: nothing to undo, and how to remove the backup.
    keyClick(Qt.Key_Z, Qt.ControlModifier)
    compare(frame.notice, "Nothing to undo. To remove the backup, delete it in Backups.")
    compare(launched("undo").length, 0, launchLog())
    // Backups' read lists it: Enter opens its page.
    var id = page.page.made[0].id
    service.backups = Model.reduceBackups(JSON.parse(Fixtures.text("history-backups")))
    keyClick(Qt.Key_Return)
    tryVerify(function() { return frame.pages.length === 2 }, 2000, "the backup's page")
    compare([frame.current.target, frame.current.backupId], ["retail", id])
    keyClick("h")
    compare(frame.pages.length, 1)
    // A click does the same.
    mouseClick(findChild(frame.current, "madeLine_0"))
    tryVerify(function() { return frame.pages.length === 2 }, 2000, "the backup's page, by a click")
    compare(frame.current.backupId, id)
    keyClick("h")
    // The chevron's click does the same.
    // The page is made again on Back: its lines placed before the pointer reaches them.
    laidOut()
    mouseClick(findChild(frame.current, "madeOpen_0"))
    tryVerify(function() { return frame.pages.length === 2 }, 2000, "the backup's page, by the chevron")
    keyClick("h")
    // Backups' read not in: the backup's page all the same, which reads them and says
    // nothing meanwhile.
    var lists = function() {
      return launched("backup").filter(function(l) { var w = words(l.command); return w[1] === "list" && w.indexOf("-v") === -1 }).length
    }
    answerBackupReads()
    service.backups = null
    var reads = lists()
    frame.current.select(0)
    keyClick(Qt.Key_Return)
    tryVerify(function() { return frame.pages.length === 2 }, 2000, "the backup's page, Backups unread")
    var backupPage = frame.current
    compare([frame.view, backupPage.backupId, findChild(backupPage, "backupGone").visible], ["history", id, false])
    tryVerify(function() { return lists() === reads + 1 }, 2000, "Backups read: " + launchLog())
    answerBackupReads()
    tryVerify(function() { return findChild(backupPage, "pageTitle").visible }, 2000, "the backup, once Backups answer")
    compare(findChild(backupPage, "backupGone").visible, false)
    keyClick("h")
    compare(frame.pages.length, 1, "Back returns to the change page")
  }

  // omad-8c50i.66: an undo's page says what it did, in the past tense, and its one button
  // is named for the redo it previews, in .65's sheet; Esc applies nothing.
  function test_an_undos_page_says_what_it_did_and_its_redo_previews() {
    var page = pageOf("Undid removing Bar")
    var run = page.page.run.run
    compare(page.page.lines.map(function(l) { return l.text }), ["Put back Bar v2"])
    compare([findChild(page, "notes").count, findChild(page, "itemOpen_0").tooltipText], [0, "Open Bar's page (Enter)"])
    var button = findChild(page, "pageUndo_0")
    compare(button.text, "Redo removing Bar")
    button.clicked()
    var preview = last("undo")
    verify(preview !== null && preview.command.indexOf("--dry-run") !== -1, launchLog())
    compare(words(preview.command), ["undo", "--run=" + run])
    preview.process.finish(0, Fixtures.text("history-redo-remove-preview"), "streamFirst")
    tryVerify(function() { return frame.confirming }, 2000, "the plan sheet opens")
    var sheet = findChild(frame, "planSheet")
    compare([sheet.plan.title, sheet.plan.lead, sheet.plan.confirmLabel], ["Redo removing Bar?", "This removes Bar v2 from Retail.", "Remove Bar"])
    tryVerify(function() { return sheet.keyItem.activeFocus })
    keyClick(Qt.Key_Escape)
    tryVerify(function() { return !frame.confirming })
    compare(launched("apply").length, 0, "cancelled: nothing applied")
  }

  // omad-8c50i.66: a whole restore's "Restored every setting" opens nothing; its backup
  // line opens the backup it came from over the change page, Backups read first when they
  // are not in, and Back returns to the change page.
  function test_a_whole_restores_page_opens_the_backup_it_came_from() {
    var page = pageOf("Restored the settings")
    compare([findChild(page, "plainLine").visible, findChild(page, "plainLine").text], [true, "Restored every setting"])
    compare([findChild(page, "itemLine_0"), page.rowCount], [null, 1])
    var line = findChild(page, "backupLine")
    compare([line.visible, line.Accessible.name, line.Accessible.role], [true, "The backup it came from", Accessible.Link])
    compare(findChild(page, "backupOpen").tooltipText, "Open the backup's page (Enter)")
    var lists = function() {
      return launched("backup").filter(function(l) { var w = words(l.command); return w[1] === "list" && w.indexOf("-v") === -1 }).length
    }
    service.backups = null
    var reads = lists()
    // Only the page on top is made: what it came from, read before the backup's opens.
    var from = page.page.run.restoredFrom
    verify(from !== "", "the restore names its backup")
    keyClick("j")
    compare([frame.cursor, line.hasCursor], [0, true])
    keyClick(Qt.Key_Return)
    tryVerify(function() { return frame.pages.length === 2 }, 2000, "the backup's page")
    var backupPage = frame.current
    compare([backupPage.target, backupPage.backupId], ["retail", from])
    compare(findChild(backupPage, "backupGone").visible, false, "nothing said while Backups are read")
    tryVerify(function() { return lists() === reads + 1 }, 2000, "Backups read: " + launchLog())
    answerBackupReads()
    tryVerify(function() { return findChild(backupPage, "pageTitle").visible }, 2000, "the backup it came from")
    keyClick("h")
    compare(frame.pages.length, 1, "Back returns to the change page")
  }

  // An export changed nothing to undo: its page says nothing about undo; Ctrl+Z says why.
  function test_an_exports_page_says_nothing_about_undo() {
    var page = pageOf("Saved the addon list")
    verify(!findChild(page, "why").visible, "no sentence about undo")
    compare([findChild(page, "pageUndo_0"), findChild(page, "madeLine_0")], [null, null])
    keyClick(Qt.Key_Z, Qt.ControlModifier)
    compare(frame.notice, "Nothing to undo: saving the addon list changed no addon.")
    // A setting's page says where it is changed back.
    keyClick("h")
    var config = pageOf("Changed a setting")
    var why = findChild(config, "why")
    compare([why.visible, why.text], [true, "Undo doesn't change a setting back. Change it again in Settings."])
    compare(launched("undo").length, 0, launchLog())
  }

  // RG-64: the update a Lua error began after says so on its row, whole at 540 and at 400
  // px (where the detail line drops), and on its page, as words alone.
  function test_a_change_that_errors_followed_says_so() {
    keyClick("7")
    var scene = answers()
    scene.history = the("history-linked")
    settle(scene)
    tryVerify(function() { return frame.currentView && frame.currentView.rowCount === 2 }, 2000, "the linked scene's two changes")
    var history = frame.currentView
    var widths = [540, 400]
    for (var i = 0; i < widths.length; i++) {
      frame.width = widths[i]
      verify(waitForPolish(testCase.Window.window))
      var at = "at " + widths[i]
      var row = findChild(history.rowItem(0), "changeRow")
      var note = findChild(row, "note")
      compare([note.visible, note.text], [true, "Lua errors began after this: Foo (likely)"], at)
      verify(!note.truncated, at + ": whole")
      var left = note.mapToItem(row, 0, 0)
      verify(left.x >= 0 && left.x + note.width <= row.width + 0.5, at + ": inside its row")
      verify(left.y + note.height <= row.height + 0.5, at + ": the row is tall enough for it")
      compare(note.height, note.implicitHeight, at)
      verify(row.Accessible.name.indexOf(", Lua errors began after this: Foo (likely)") !== -1, row.Accessible.name)
      verify(!findChild(findChild(history.rowItem(1), "changeRow"), "note").visible, at + ": the install has none")
    }
    history.select(0)
    keyClick(Qt.Key_Return)
    tryVerify(function() { return !!frame.current && frame.current !== history })
    for (i = 0; i < widths.length; i++) {
      frame.width = widths[i]
      verify(waitForPolish(testCase.Window.window))
      var section = findChild(frame.current, "linked")
      compare([section.visible, findChild(section, "linkedHeading").text, findChild(section, "linkedLine_0").text],
        [true, "Lua errors that began after this", "Foo: 1 error (likely)"])
      verify(!findChild(section, "linkedHeading").truncated && !findChild(section, "linkedLine_0").truncated)
    }
    // Words alone: its one cursorable line is the addon's, and its one button the undo.
    compare([frame.current.rowCount, frame.current.page.undos.length], [1, 1])
    keyClick("h")
    tryCompare(frame.pages, "length", 0)
    history.select(1)
    keyClick(Qt.Key_Return)
    tryVerify(function() { return !!frame.current && frame.current !== history })
    verify(!findChild(frame.current, "linked").visible, "the install's page has no such section")
  }

  // Enter: the change's page, each client's addons; its buttons undo all of it or one
  // client's part; an addon line opens that addon's page; back returns to the row.
  function test_enter_opens_the_change_page() {
    var history = openHistory()
    var at = rowIndex(history, "Updated 2 addons")
    history.select(at)
    var run = history.rows[at].run
    keyClick(Qt.Key_Return)
    compare(frame.pages.length, 1)
    tryVerify(function() { return !!frame.current && frame.current !== history })
    var page = frame.current
    compare(page.changeKey, history.rows[at].key)
    verify(!findChild(frame, "pageWeb").visible, "no Web page on a change page (omad-8c50i.51)")
    // Its title alone, then when and by whom (omad-8c50i.66).
    compare(findChild(page, "pageTitle").text, "Updated 2 addons")
    verify(/ · you, in the panel$/.test(findChild(page, "pageMeta").text), findChild(page, "pageMeta").text)
    // Each addon's line is a link that says where it goes.
    var open = findChild(page, "itemOpen_0")
    verify(open !== null && open.visible, "the first line's chevron")
    compare(open.tooltipText, "Open Bar's page (Enter)")
    var first = findChild(page, "itemLine_0")
    compare([first.Accessible.role, first.Accessible.description], [Accessible.Link, "Open Bar's page (Enter)"])
    compare(page.page.undos.map(function(u) { return u.text }), ["Undo all of it", "Undo on Classic Era only", "Undo on Retail only"])
    // One client's part: `undo -t <client> --run=<run>`, previewed.
    findChild(page, "pageUndo_1").clicked()
    var preview = last("undo")
    verify(preview !== null && preview.command.indexOf("--dry-run") !== -1, launchLog())
    compare(words(preview.command), ["undo", "-t", "era", "--run=" + run])
    preview.process.finish(0, Fixtures.text("history-undo-target-preview"), "streamFirst")
    tryVerify(function() { return frame.confirming })
    var sheet = findChild(frame, "planSheet")
    compare([sheet.plan.title, sheet.plan.lead], ["Undo updating 2 addons?",
      "This takes Bar and Foo on Classic Era back to the versions they had before the update."])
    tryVerify(function() { return sheet.keyItem.activeFocus })
    keyClick(Qt.Key_Escape)
    tryVerify(function() { return !frame.confirming })
    compare(launched("apply").length, 0, "cancelled: nothing applied")
    frame.focusItem.forceActiveFocus()
    // An addon line: its page on top; back, and back again to the row.
    page.select(0)
    keyClick(Qt.Key_Return)
    compare(frame.pages.length, 2)
    compare(frame.pages[1].title, "Bar")
    keyClick("h")
    keyClick("h")
    compare(frame.pages.length, 0)
    compare(frame.cursor, at)
  }
}
