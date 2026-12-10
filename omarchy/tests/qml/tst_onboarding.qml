import QtQuick
import QtTest
import Quickshell
import Quickshell.Io
import qs.Commons
import "../.."
import "../../Model.js" as Model
import "Versions.js" as Versions
import "Fixtures.js" as Fixtures

// The first run (1n2p.32) on the real Service and frame, over envelopes the binary
// wrote for a home where discovery finds no client (pipeline step 1's first-run scene):
// the welcome card in every view, Scan again, and a client added by its folder from the
// path box, with no terminal; the panel moves on once the scan lists it. Then a home
// with addons to take over: no card above the views offers anything (omad-8c50i.20, .21,
// .38); Issues suggests each take-over and the key tip, and Errors offers BugGrabber.
TestCase {
  id: testCase
  name: "Onboarding"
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
    service.setPanelOpen("onboarding", true)
    frame.opened = true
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

  // The command words after the standard flags, by name: History's read names no actor
  // (1n2p.30).
  function words(command) {
    var i = 1
    while (i < command.length) {
      if (command[i] === "--json" || command[i] === "--dry-run") i += 1
      else if (["--actor", "--reason", "--progress", "--if-match"].indexOf(command[i]) !== -1) i += 2
      else break
    }
    return command.slice(i)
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

  function runningOf(word) {
    var all = pending()
    for (var i = all.length - 1; i >= 0; i--) if (words(all[i].command)[0] === word) return all[i]
    return null
  }

  // Answers every running read with `answers[word]` (an envelope's text), until none is
  // left to answer.
  function settle(answers) {
    for (var round = 0; round < 40; round++) {
      var answered = 0
      var running = pending()
      for (var i = 0; i < running.length; i++) {
        var w = words(running[i].command)
        var key = w[0] === "status" ? (w.indexOf("--cached") !== -1 ? "status" : "status_full") : w[0]
        if (!answers.hasOwnProperty(key)) continue
        running[i].process.finish(answers[key].code || 0, answers[key].text, "streamFirst")
        answered++
      }
      wait(answered ? 5 : 15)
      if (!answered && round > 2) break
    }
  }

  function the(name, code) { return { "text": Fixtures.text(name), "code": code || 0 } }

  // What the reads with nothing to say answer.
  function quiet() {
    var empty = function(command) {
      return { "text": JSON.stringify({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": command,
        "exit_code": 0, "partial": false, "data": { "targets": [] }, "warnings": [], "commands": [] }) }
    }
    var catalog = { "text": JSON.stringify({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": "search",
      "exit_code": 0, "partial": false, "data": { "results": [], "sources_skipped": [] }, "warnings": [], "commands": [] }) }
    // History's read (1n2p.30) of a home that changed nothing.
    return { "list": empty("list"), "errors": empty("errors"), "backup": empty("backup list"), "search": catalog,
      "history": the("history-empty") }
  }

  // `status` with or without its scan (the panel opening asks for the scan) answer
  // `statusName`, unless `fullName` names the scan's own answer.
  function scene(statusName, fullName) {
    var answers = quiet()
    answers.status = the(statusName)
    answers.status_full = the(fullName || statusName)
    return answers
  }

  function child(name, from) {
    var found = findChild(from || frame, name)
    verify(found !== null, "no " + name)
    return found
  }

  // The card a folder with no client leaves (omad-8c50i.77): its title and sentence, and
  // no button. The CLI's fix, `omaddons targets`, lists clients in a terminal and the panel
  // shows that list nowhere, so it is no button; Copy command still copies it, and nothing
  // runs it.
  function noClientCard(where) {
    tryVerify(function() { return child("errorCard").visible }, 1000, where + ": the failure card shows")
    compare([child("errorTitle").text, child("errorSentence").text], ["No game client in that folder",
      "Choose the folder the game is installed in: the one with Wow.exe and Interface beside it, or the Battle.net folder."], where)
    compare(JSON.stringify(service.lastError.fixes.map(function(f) { return [f.command, f.hidden === true] })),
      JSON.stringify([["omaddons targets", true]]), where + ": the CLI's fix, no button")
    var fix = findChild(frame, "fix_0")
    verify(fix === null || !fix.visible, where + ": no Try the fix")
    verify(findChild(frame, "errorButton_settings") === null || !findChild(frame, "errorButton_settings").visible, where + ": no button of its words")
    var before = ProcessRegistry.launches.length
    child("copyFixCommand").clicked()
    var copies = ProcessRegistry.launches.slice(before).filter(function(l) { return l.command[0] === "wl-copy" })
    compare(copies.length, 1, where + ": one wl-copy")
    tryVerify(function() { return copies[0].process.stdinClosed }, 1000, where + ": its standard input closed")
    compare(copies[0].process.written, "omaddons targets", where + ": Copy command copies the CLI's fix")
    copies[0].process.exit(0)
    tryCompare(child("errorCopied"), "text", Model.copy("card.copied"), 1000)
    compare(ProcessRegistry.launches.slice(before).filter(function(l) { return l.command[1] === "--json" }).length, 0, where + ": nothing runs")
  }

  // The view's welcome notice, or null.
  function welcome() {
    var item = frame.currentView
    if (!item) return null
    var notices = findChild(item, "stateNotices")
    if (!notices || !notices.visible) return null
    var card = findChild(item, "stateNotice")
    return card && card.visible && card.title === Model.copy("welcome.title") ? card : null
  }

  function press(card, text) {
    var buttons = card.buttons
    for (var i = 0; i < buttons.length; i++) {
      if (buttons[i].text === text) {
        findChild(card, "noticeButton_" + i).clicked()
        return
      }
    }
    fail("no button " + text + " on the card")
  }

  // ---- the tests

  function test_with_no_client_every_view_welcomes_and_scan_again_scans() {
    settle(scene("status-none"))
    compare(service.phase, "ok")
    for (var v = 0; v < Model.VIEWS.length; v++) {
      frame.showView(Model.VIEWS[v])
      wait(10)
      verify(welcome() !== null, Model.VIEWS[v] + " shows the welcome card")
    }
    frame.showView("updates")
    // The reads each view asked for, answered, so the lane is free for the scan.
    settle(scene("status-none"))
    press(welcome(), "Scan again")
    var scan = runningOf("status")
    verify(scan !== null && words(scan.command).indexOf("--cached") === -1, "Scan again runs status with its scan")
    // The scan finds the client: the panel moves on.
    settle(scene("status-added", "status-added"))
    compare(welcome(), null)
    compare(Model.liveTargets(service.targets).length, 1)
  }

  // omad-8c50i.15: with no client on this computer only the welcome card acts. The
  // Addons view has no share header and it takes no room; Ctrl+V and y read no clipboard
  // and preview nothing; Check for updates is dimmed; c, U and b run nothing; no notice.
  function test_with_no_client_nothing_outside_the_card_acts() {
    settle(scene("status-none"))
    frame.showView("installed")
    settle(scene("status-none"))
    verify(welcome() !== null, "the Addons view welcomes")
    verify(frame.noClient)
    var header = child("shareHeader", frame.currentView)
    verify(!header.visible, "no share header")
    compare(header.height, 0)
    verify(!child("checkButton").enabled, "Check for updates is dimmed")
    tryVerify(function() { return child("keyCatcher").activeFocus }, 1000)
    var before = ProcessRegistry.launches.length
    keyClick(Qt.Key_V, Qt.ControlModifier)
    keyClick("y")
    keyClick("c")
    keyClick("U")
    keyClick("b")
    keyClick("o")
    wait(30)
    compare(ProcessRegistry.launches.slice(before).map(function(l) { return l.command.join(" ") }), [],
      "no clipboard read, no preview, no check, no update, no backup")
    compare(Quickshell.detachedCommands, [], "no folder opened")
    compare(frame.notice, "")
    compare(frame.keyNote, "", "o says nothing: there is no client to choose")
    verify(!child("openButton").enabled)
    compare(child("checkButton").enabled, false)
    // The card's own Scan again still acts.
    press(welcome(), "Scan again")
    verify(runningOf("status") !== null)
  }

  function test_a_client_is_added_by_its_folder_from_the_path_box_and_the_panel_moves_on() {
    settle(scene("status-none"))
    frame.showView("updates")
    wait(10)
    press(welcome(), "Add a client folder")
    verify(frame.topPage !== null, "the page opens")
    var page = frame.current
    var field = child("pathField", page)
    tryVerify(function() { return field.activeFocus }, 1000, "the path box takes the keys")
    verify(frame.typing, "the frame leaves the keys to the box")
    // Named for what goes in it; its placeholder is an example (omad-8c50i.55).
    compare([field.Accessible.name, field.Accessible.description], ["The game's folder", "~/Games/World of Warcraft"])
    var note = child("addClientNote", page)
    var add = child("addClient", page)
    // Not a full path: said, nothing runs.
    field.text = "Games/wow"
    keyClick(Qt.Key_Return)
    compare(note.text, "Type the whole path, from / or ~/.")
    compare(runningOf("targets"), null)
    // A Windows path from a guide: said for what it is.
    field.text = "C:\\Program Files (x86)\\World of Warcraft"
    keyClick(Qt.Key_Return)
    compare(note.text, "That's a Windows path. Type where the game's folder is on Linux, inside Wine's drive_c folder.")
    compare(runningOf("targets"), null)
    // While another change runs, Enter and Add say so and run nothing (omad-8c50i.55): the
    // button stays enabled, so a click says why.
    compare(service.run("config_backups", { "value": "daily-copy" }, "Automatic backups"), "")
    var other = runningOf("config")
    verify(other !== null && frame.busy, "another change runs")
    field.text = "/srv/empty"
    keyClick(Qt.Key_Return)
    compare(note.text, "Another change is running. Try this again when it ends.")
    field.text = "/srv/empty "
    compare(note.text, "", "typing clears what the box was told")
    verify(add.enabled, "Add is never dimmed")
    add.clicked()
    compare(note.text, "Another change is running. Try this again when it ends.")
    compare(runningOf("targets"), null, "nothing ran")
    other.process.finish(0, Fixtures.text("config-set"), "streamFirst")
    // The setting's change reads omaddons' settings again, then the lane is free.
    var after = scene("status-none")
    after.config = the("config")
    settle(after)
    verify(!frame.busy)
    // A folder that holds no client: the CLI says so in the failure card. The note says
    // "Adding…" until this add ends, whatever else fails meanwhile.
    field.text = "/srv/empty"
    keyClick(Qt.Key_Return)
    var refused = runningOf("targets")
    verify(refused !== null, "targets add runs")
    compare(words(refused.command), ["targets", "add", "--", "/srv/empty"])
    compare(note.text, "Adding…")
    // Enter again while it runs: nothing more, and the note stays.
    keyClick(Qt.Key_Return)
    add.clicked()
    compare(pending().filter(function(l) { return words(l.command)[0] === "targets" }).length, 1)
    compare(note.text, "Adding…")
    service.lastError = { "message": "another change's failure", "code": "network_error", "fixes": [], "fixText": "" }
    wait(10)
    compare(note.text, "Adding…", "another change's failure is not this add's end")
    refused.process.finish(3, Fixtures.text("targets-add-none"), "streamFirst")
    wait(10)
    compare(service.lastError.code, "target_not_found")
    compare(note.text, "", "no longer adding")
    verify(frame.topPage !== null, "still on the page")
    settle(scene("status-none"))
    noClientCard("the welcome card's page")
    // A file manager's copied location is the folder (omad-8c50i.55): the home's pserver,
    // percent-encoded. The client is added, the scan lists it, the page goes back.
    field.text = "file://" + encodeURI(Quickshell.env("HOME") + "/pserver")
    add.clicked()
    var added = runningOf("targets")
    verify(added !== null, "targets add runs")
    compare(words(added.command), ["targets", "add", "--", Quickshell.env("HOME") + "/pserver"])
    var before = ProcessRegistry.launches.length
    added.process.finish(0, Fixtures.text("targets-add"), "streamFirst")
    wait(10)
    compare(service.lastResult.line, "Added Wrath 3.3.5a private server")
    settle(scene("status-added", "status-added"))
    var scanned = ProcessRegistry.launches.slice(before).some(function(l) {
      var w = words(l.command)
      return w[0] === "status" && w.indexOf("--cached") === -1
    })
    verify(scanned, "the add is followed by a scan")
    tryVerify(function() { return frame.topPage === null }, 1000, "the page goes back once a client is here")
    compare(welcome(), null)
  }

  // omad-8c50i.70: Browse on the welcome card's page, on the real service: shown only where
  // the shell's panel can step aside. Ctrl+O runs the desktop's folder chooser and the
  // page waits on it; closed with no folder, the box is as it was, with no line; a folder
  // picked is added, the scan lists it, and the page goes back.
  function test_a_client_is_added_by_browsing_to_its_folder_on_the_first_run() {
    settle(scene("status-none"))
    frame.showView("updates")
    wait(10)
    press(welcome(), "Add a client folder")
    var page = frame.current
    var field = child("pathField", page)
    tryVerify(function() { return field.activeFocus }, 1000, "the path box takes the keys")
    var note = child("addClientNote", page)
    var browse = child("browseClient", page)
    verify(!browse.visible, "no Browse where the panel can't step aside")
    keyClick(Qt.Key_O, Qt.ControlModifier)
    compare(ProcessRegistry.launches.filter(function(l) { return l.command[0] === "omarchy-file-select" }).length, 0)
    frame.shellYields = true
    verify(browse.visible, "Browse after Add")
    var add = child("addClient", page)
    tryVerify(function() { return browse.x >= add.x + add.width }, 1000, "after Add")
    field.text = "/srv/typed"
    keyClick(Qt.Key_O, Qt.ControlModifier)
    var pickers = function() { return ProcessRegistry.launches.filter(function(l) { return l.command[0] === "omarchy-file-select" }) }
    compare(pickers().length, 1)
    compare(pickers()[0].command, ["omarchy-file-select", "--directory", "--title", "Choose the game's folder"])
    compare(note.text, "Waiting for the folder window…")
    verify(service.pickingFolder)
    // Closed with no folder.
    pickers()[0].process.finish(1, "")
    tryVerify(function() { return !service.pickingFolder }, 1000)
    compare([note.text, field.text], ["", "/srv/typed"])
    compare(runningOf("targets"), null, "nothing ran")
    // Browse, and the home's pserver picked: added as a typed one is.
    mouseClick(browse)
    compare(pickers().length, 2)
    pickers()[1].process.finish(0, Quickshell.env("HOME") + "/pserver\n")
    tryVerify(function() { return runningOf("targets") !== null }, 1000, "targets add runs")
    var added = runningOf("targets")
    compare(words(added.command), ["targets", "add", "--", Quickshell.env("HOME") + "/pserver"])
    compare([field.text, note.text], [Quickshell.env("HOME") + "/pserver", "Adding…"])
    var before = ProcessRegistry.launches.length
    added.process.finish(0, Fixtures.text("targets-add"), "streamFirst")
    wait(10)
    compare(service.lastResult.line, "Added Wrath 3.3.5a private server")
    settle(scene("status-added", "status-added"))
    verify(ProcessRegistry.launches.slice(before).some(function(l) {
      var w = words(l.command)
      return w[0] === "status" && w.indexOf("--cached") === -1
    }), "the add is followed by a scan")
    tryVerify(function() { return frame.topPage === null }, 1000, "the page goes back once a client is here")
  }

  // omad-8c50i.55: the same add from Settings, typed in the row itself, on the real
  // service over the binary's envelopes. A folder with no client: the CLI's words under
  // the box, which keeps the path. "~/" is the session's home: the client added, the row
  // says so, the scan that follows lists it above the row, and the cursor stays on it. The
  // sheet is never left and no page opens.
  function test_a_client_is_added_by_its_folder_from_its_settings_row() {
    var none = scene("status-none")
    none.config = the("config")
    settle(none)
    tryVerify(function() { return child("keyCatcher").activeFocus }, 1000)
    keyClick(",")
    verify(frame.settingsOpen, "the settings sheet opens")
    var sheet = child("settings")
    tryVerify(function() { return child("sheetKeys", sheet).activeFocus }, 1000)
    settle(none)
    var at = function(key) {
      for (var i = 0; i < sheet.rows.length; i++) if (sheet.rows[i].key === key) return i
      return -1
    }
    var line = function() {
      var outcome = child("settingOutcome", child("setting_add", sheet))
      return outcome.visible ? outcome.text : ""
    }
    verify(at("add") !== -1, "Clients offers Add a client by its folder")
    sheet.choice = at("add")
    keyClick(Qt.Key_Return)
    compare(sheet.editing, "add")
    var field = child("settingEdit", child("setting_add", sheet))
    tryVerify(function() { return field.activeFocus }, 1000, "the box has the keys")
    compare([frame.settingsOpen, frame.pages.length], [true, 0], "the sheet stays, and no page opens")
    // A folder that holds no client.
    field.text = "/srv/empty"
    keyClick(Qt.Key_Return)
    var refused = runningOf("targets")
    verify(refused !== null, "targets add runs")
    compare(words(refused.command), ["targets", "add", "--", "/srv/empty"])
    compare(line(), "Adding…")
    refused.process.finish(3, Fixtures.text("targets-add-none"), "streamFirst")
    wait(10)
    compare(service.lastError.code, "target_not_found")
    compare(line(), "No game client in that folder. Choose the folder the game is installed in: the one with Wow.exe and Interface beside it, "
      + "or the Battle.net folder.")
    settle(none)
    compare(sheet.editing, "add", "the box stays open")
    field = child("settingEdit", child("setting_add", sheet))
    compare(field.text, "/srv/empty", "and keeps the path")
    tryVerify(function() { return field.activeFocus }, 1000, "and the keys")
    // The card under the sheet, as the player finds it once the sheet closes.
    noClientCard("Settings' row")
    verify(field.activeFocus, "the box keeps the keys")
    // The private server's folder.
    field.text = "~/pserver"
    keyClick(Qt.Key_Return)
    var added = runningOf("targets")
    verify(added !== null, "targets add runs")
    compare(words(added.command), ["targets", "add", "--", Quickshell.env("HOME") + "/pserver"])
    compare(line(), "Adding…")
    var before = ProcessRegistry.launches.length
    added.process.finish(0, Fixtures.text("targets-add"), "streamFirst")
    wait(10)
    compare(sheet.editing, "", "the box closes")
    compare(line(), "Added Wrath 3.3.5a private server")
    var listed = scene("status-added", "status-added")
    listed.config = the("config")
    settle(listed)
    var scanned = ProcessRegistry.launches.slice(before).some(function(l) {
      var w = words(l.command)
      return w[0] === "status" && w.indexOf("--cached") === -1
    })
    verify(scanned, "the add is followed by a scan")
    var names = sheet.rows.filter(function(r) { return r.kind === "name" }).map(function(r) { return r.label })
    compare(names, ["Wrath 3.3.5a private server"], "the new client's name row")
    compare(sheet.rows[sheet.choice].key, "add", "the cursor stays on its row")
    compare(line(), "Added Wrath 3.3.5a private server")
    compare([frame.settingsOpen, frame.pages.length], [true, 0])
    tryVerify(function() { return child("sheetKeys", sheet).activeFocus }, 1000, "the sheet has the keys")
  }

  // Take over the folders already on a client (1n2p.32), over the binary's envelopes:
  // `status` counts Foo and Bar as adoptable from their TOCs (omad-3oru), so Issues
  // suggests the take-over; it previews `adopt --apply`, the plan sheet lists what it
  // would adopt and says nothing moves, and Yes applies exactly that plan.
  function test_take_over_previews_lists_and_applies_through_the_plan_sheet() {
    var answers = scene("status-adoptable")
    answers.list = the("list-adoptable")
    settle(answers)
    frame.showView("issues")
    settle(answers)
    var rows = frame.currentView.rows.filter(function(r) { return r.kind === "suggestion" })
    var at = rows.findIndex(function(r) { return r.buttons.some(function(b) { return b.text === "Take over Retail's addons" }) })
    verify(at >= 0, "Issues suggests the take-over: " + JSON.stringify(rows.map(function(r) { return r.title })))
    var button = child("issueButton_fix", child("issueRow_" + rows[at].index, frame.currentView))
    compare(button.text, "Take over Retail's addons")
    button.clicked()
    var preview = runningOf("adopt")
    verify(preview !== null, "the take-over runs as its preview")
    compare(words(preview.command), ["adopt", "--apply", "-t", "retail"])
    verify(preview.command.indexOf("--dry-run") !== -1)
    preview.process.finish(0, Fixtures.text("adopt-preview"), "streamFirst")
    tryVerify(function() { return !!service.confirm && !!service.confirm.sheet }, 1000, "the plan sheet opens")
    var sheet = service.confirm.sheet
    compare(sheet.title, "Take over 2 addons on Retail?")
    compare(sheet.items.map(function(i) { return i.addon }), ["Bar", "Foo"])
    compare(sheet.lead, "omaddons starts managing Bar and Foo on Retail. Nothing is reinstalled or moved, and Undo reverts it.")
    // How sure omaddons is of each, and why the rest stay (omad-kbtn), from the
    // binary's typed tiers and reasons.
    compare(sheet.items.map(function(i) { return i.text }), ["Bar v1 · likely: its files differ from the release",
      "Foo v1 · exactly its newest release"])
    compare([sheet.effects.length, sheet.details.length], [0, 1])
    compare(sheet.details[0].text,
      "Stay as they are, unmanaged: Curse (only CurseForge knows it) and Loose (nothing says where it comes from).")
    // Yes: exactly the stored plan.
    service.confirmYes()
    var apply = runningOf("apply")
    verify(apply !== null, "Yes applies the plan")
    compare(words(apply.command), ["apply", JSON.parse(Fixtures.text("adopt-preview")).data.plan_id])
    apply.process.finish(0, Fixtures.text("adopt-apply"), "streamFirst")
    var after = scene("status-adopted")
    after.list = the("list-adoptable")
    settle(after)
    compare(service.targets[0].addons, 2, "Foo and Bar are managed now")
  }

  // ---- no card above the views (omad-8c50i.20, .21, .38)

  // No first-run card exists: nothing above the views offers a take-over, BugGrabber or
  // the key tip.
  function noCardAbove(where) {
    compare(findChild(frame, "onboardingCard"), null, "no first-run card" + (where ? ": " + where : ""))
  }

  // The clipboard's launches (omad-phcg: each copy is a wl-copy process of its own).
  function copyLaunches() {
    return ProcessRegistry.launches.filter(function(l) { return l.command[0] === "wl-copy" })
  }

  // omad-8c50i.38: a client with addons to take over and nothing managed. No card above
  // any view offers it; Issues does, and Enter on its row previews the take-over. With
  // no row highlighted, Enter, Space and n in Updates run nothing, and the key reference
  // has no first-run section.
  function test_the_take_over_is_an_issues_suggestion_and_no_card_offers_it() {
    var answers = scene("status-adoptable")
    answers.list = the("list-adoptable")
    settle(answers)
    // Nothing managed, nothing running: the footer has nothing to say, no client count
    // and no "never checked" (omad-8c50i.9).
    compare(child("freshness").text, "")
    for (var v = 0; v < Model.VIEWS.length; v++) {
      frame.showView(Model.VIEWS[v])
      settle(answers)
      noCardAbove(Model.VIEWS[v])
    }
    frame.showView("updates")
    settle(answers)
    frame.helpOpen = true
    compare(child("helpSections").model[0].title, "Updates")
    frame.helpOpen = false
    tryVerify(function() { return child("keyCatcher").activeFocus }, 1000, "the panel has the keys")
    verify(!frame.cursorActive, "no row is highlighted")
    // Updates' take-over sentence (omad-8c50i.39): Enter is its See what can be taken over,
    // which runs nothing and opens Issues with the cursor on the take-over's row.
    keyClick(Qt.Key_Return)
    compare(runningOf("adopt"), null, "Enter in Updates previews nothing")
    compare([frame.topPage, frame.view], [null, "issues"])
    settle(answers)
    var rows = frame.currentView.rows.filter(function(r) { return !!r.go && r.go.kind === "adopt" })
    compare(rows.map(function(r) { return [r.title, r.target] }), [["2 addons on Retail were installed by hand or by another addon manager.", "retail"]])
    compare([frame.cursorActive, frame.cursor], [true, rows[0].index])
    // Issues: the take-over's own row, whose Enter previews it.
    keyClick(Qt.Key_Return)
    var preview = runningOf("adopt")
    verify(preview !== null, "Enter previews the take-over")
    compare(words(preview.command), ["adopt", "--apply", "-t", "retail"])
    verify(preview.command.indexOf("--dry-run") !== -1)
    preview.process.finish(0, Fixtures.text("adopt-preview"), "streamFirst")
    tryVerify(function() { return !!service.confirm && !!service.confirm.sheet }, 1000, "the plan sheet opens")
    compare(service.confirm.sheet.title, "Take over 2 addons on Retail?")
    service.confirmNo()
    compare(runningOf("apply"), null)
  }

  // The key tip's row in Issues (omad-8c50i.21), and its item.
  function tipRow() {
    var rows = frame.currentView.rows.filter(function(r) { return r.tip === "keyhint" })
    return rows.length ? rows[0] : null
  }

  function tipItem() {
    var row = tipRow()
    verify(row !== null, "the key tip's row")
    return child("issueRow_" + row.index, frame.currentView)
  }

  // Enter copies the highlighted tip's line; n during the Copied flash still puts it
  // away at once, and the next open has no tip (omad-8c50i.21).
  function test_n_during_the_copy_flash_puts_the_tip_away() {
    var answers = scene("status-adoptable")
    answers.list = the("list-adoptable")
    settle(answers)
    service.openedByMouse = true
    frame.showView("issues")
    settle(answers)
    var spy = Qt.createQmlObject('import QtTest; SignalSpy { signalName: "settingRequested" }', testCase)
    spy.target = frame
    tryVerify(function() { return child("keyCatcher").activeFocus }, 1000)
    frame.cursor = tipRow().index
    frame.cursorActive = true
    keyClick(Qt.Key_Return)
    compare(copyLaunches().length, 1, "Enter copies the highlighted tip's line")
    compare(runningOf("adopt"), null, "and runs nothing else")
    copyLaunches()[0].process.exit(0)
    tryCompare(spy, "count", 1, 1000)
    verify(tipRow() !== null, "copied, the row stays while its flash shows")
    keyClick("n")
    compare(tipRow(), null, "n puts the highlighted tip away")
    verify(service.keyTipPutAway, "for the shell's lifetime")
    compare([spy.count, spy.signalArguments[1][0], spy.signalArguments[1][1]], [2, "keyHint", "Off"])
    frame.opened = false
    frame.opened = true
    settle(answers)
    compare(tipRow(), null, "not on the next open")
    spy.destroy()
  }

  // omad-8c50i.4, .39: with nothing managed, Updates and Addons offer the addons already
  // there, never to check for updates. See what can be taken over opens Issues on the
  // take-over; Not now turns `takeOverHint` Off, and both views lead to Search from then
  // on, while Issues keeps the take-over.
  function test_updates_and_addons_with_nothing_managed_offer_the_addons_already_there() {
    var answers = scene("status-adoptable")
    answers.list = the("list-adoptable")
    settle(answers)
    var sentence = "No addons managed on Retail yet. omaddons can manage the 2 addons already there safely as they are and "
      + "nothing will be reinstalled or moved in the process."
    for (var name of ["installed", "updates"]) {
      frame.showView(name)
      settle(answers)
      compare([name, child("viewState", frame.currentView).viewState.sentence], [name, sentence])
      compare([child("emptyAction", frame.currentView).text, child("emptySecond", frame.currentView).text],
        ["See what can be taken over", "Not now"])
    }
    child("emptyAction", frame.currentView).clicked()
    compare(runningOf("adopt"), null, "it previews nothing")
    compare(frame.view, "issues")
    var offer = frame.currentView.rows.filter(function(r) { return !!r.go && r.go.kind === "adopt" })[0]
    compare([frame.cursorActive, frame.cursor], [true, offer.index])
    // Not now.
    var spy = Qt.createQmlObject('import QtTest; SignalSpy { signalName: "settingRequested" }', testCase)
    spy.target = frame
    frame.showView("updates")
    settle(answers)
    child("emptySecond", frame.currentView).clicked()
    compare([spy.count, spy.signalArguments[0][0], spy.signalArguments[0][1]], [1, "takeOverHint", "Off"])
    verify(service.takeOverPutAway, "gone at once")
    compare(child("viewState", frame.currentView).viewState.sentence, "No addons yet. Find some in Search.")
    compare([child("emptyAction", frame.currentView).text, child("emptySecond", frame.currentView).visible], ["Search", false])
    frame.showView("installed")
    settle(answers)
    compare(child("viewState", frame.currentView).viewState.sentence, "No addons yet. Find some in Search.")
    frame.showView("issues")
    settle(answers)
    compare(frame.currentView.rows.filter(function(r) { return !!r.go && r.go.kind === "adopt" }).length, 1, "Issues keeps it")
    compare(runningOf("adopt"), null)
    spy.destroy()
  }

  // With nothing to take over either, Updates leads to Search.
  function test_updates_with_nothing_managed_or_to_take_over_leads_to_search() {
    var env = JSON.parse(Fixtures.text("status-adoptable"))
    for (var i = 0; i < env.data.targets.length; i++) env.data.targets[i].adoptable = 0
    var answers = quiet()
    answers.status = { "text": JSON.stringify(env), "code": 0 }
    answers.status_full = answers.status
    answers.list = the("list-adoptable")
    settle(answers)
    frame.showView("updates")
    settle(answers)
    noCardAbove("nothing to take over")
    compare(child("viewState", frame.currentView).viewState.sentence, "No addons yet. Find some in Search.")
    var button = child("emptyAction", frame.currentView)
    compare(button.text, "Search")
    button.clicked()
    compare(frame.view, "search")
  }

  // omad-8c50i.20: with a client that records no Lua errors, no card above the views
  // offers BugGrabber, on any view, before or after the errors read lands. The Errors
  // view's section for that client offers its own build, as a preview.
  function test_buggrabber_is_offered_in_the_errors_view_never_by_a_card() {
    var answers = scene("status-errors")
    answers.errors = the("errors")
    settle(answers)
    // After a mouse open too: the key tip is the Issues view's (omad-8c50i.21).
    service.openedByMouse = true
    var views = ["updates", "installed", "errors", "issues", "backups", "history", "errors"]
    for (var i = 0; i < views.length; i++) {
      frame.showView(views[i])
      settle(answers)
      noCardAbove(views[i] + ", whatever was read")
    }
    verify(service.errors !== null, "the errors were read")
    var card = child("captureCard", child("errorSection_era", frame.currentView))
    verify(card.visible)
    compare(card.title, "Lua errors aren't recorded on Classic Era: install BugGrabber to record them.")
    findChild(card, "noticeButton_0").clicked()
    var install = runningOf("install")
    verify(install !== null, "Install BugGrabber previews")
    compare(words(install.command), ["install", "buggrabber", "-t", "era"])
    verify(install.command.indexOf("--dry-run") !== -1, "a preview first, never the install itself")
  }

  // omad-8c50i.21: the keybinding tip is Suggested's last row in Issues, under All, after
  // a mouse open; never a card above the views. Copy the line copies it and turns
  // keyHint Off; the row stays while "Copied" shows, then goes.
  function test_the_keybinding_tip_is_a_suggestion_in_issues_after_a_mouse_open() {
    var answers = scene("status-idle")
    settle(answers)
    frame.showView("issues")
    settle(answers)
    compare(tipRow(), null, "not before the panel was opened by mouse")
    service.openedByMouse = true
    noCardAbove("the tip is a row in Issues")
    var row = tipRow()
    verify(row !== null)
    compare(row.index, frame.currentView.rows.length - 1, "the last row")
    var item = tipItem()
    var line = 'o.bind("SUPER + ALT + W", "WoW addons", { panel = "' + Model.PLUGIN_ID + '" })'
    compare([child("headline", item).text, child("prose", item).text, child("commandText", item).text], ["Open this panel with a key.",
      "Add this line to ~/.config/hypr/bindings.lua. Any free key will do, and it opens and closes the panel.", line])
    compare(child("issuesSection", child("issuesSection_suggested", frame.currentView)).title, "Suggested")
    // A suggestion: the view still says nothing needs fixing.
    compare(frame.currentView.viewState.sentence, "Nothing needs fixing.")
    var spy = Qt.createQmlObject('import QtTest; SignalSpy { signalName: "settingRequested" }', testCase)
    spy.target = frame
    Quickshell.resetDetachedCommands()
    var copy = child("issueButton_copy", item)
    compare([copy.text, copy.tooltipText, child("issueButton_not_now", item).text], ["Copy the line", "Copy the line (y)", "Not now"])
    copy.clicked()
    // The line goes to wl-copy's standard input, never its argv (omad-widget-plugin-3bcbh.5),
    // in a process of its own whose exit says whether it was copied (omad-phcg); nothing
    // is said or turned Off before it answers.
    compare(Quickshell.detachedCommands, [])
    var copies = copyLaunches()
    compare(copies.length, 1)
    compare(JSON.stringify(copies[0].command), JSON.stringify(["wl-copy", "--type", "text/plain"]))
    tryCompare(copies[0].process, "written", line, 1000)
    verify(copies[0].process.stdinClosed, "its input closed, so wl-copy reads it to its end")
    compare(spy.count, 0)
    copies[0].process.exit(0)
    tryCompare(copy, "text", "Copied", 1000)
    compare([spy.count, spy.signalArguments[0][0], spy.signalArguments[0][1]], [1, "keyHint", "Off"])
    // The bar copy saves it and pushes it back: the row stays while its flash shows, then
    // the tip is gone for good.
    service.applySettings({ "keyHint": "Off" })
    verify(tipRow() !== null, "kept while Copied shows")
    tryVerify(function() { return tipRow() === null }, 3000, "gone once the flash ends")
    frame.opened = false
    frame.opened = true
    settle(answers)
    compare(tipRow(), null, "and on the next open")
    spy.destroy()
  }

  // omad-phcg (UX-36): with wl-copy missing, the tip says nothing was copied and stays
  // to be read; it is not turned Off.
  function test_a_tip_wl_copy_could_not_take_says_so_and_stays() {
    var answers = scene("status-idle")
    settle(answers)
    service.openedByMouse = true
    frame.showView("issues")
    settle(answers)
    var spy = Qt.createQmlObject('import QtTest; SignalSpy { signalName: "settingRequested" }', testCase)
    spy.target = frame
    ProcessRegistry.missingBinary = true
    tryVerify(function() { return child("keyCatcher").activeFocus }, 1000)
    frame.cursor = tipRow().index
    frame.cursorActive = true
    keyClick("y")
    compare(copyLaunches().length, 1, "y copies the line")
    var copy = child("issueButton_copy", tipItem())
    tryCompare(copy, "text", "Couldn't copy (wl-copy is missing)", 1000)
    compare(spy.count, 0)
    tryCompare(copy, "text", "Copy the line", 3000)
    verify(tipRow() !== null, "the row stays")
    ProcessRegistry.missingBinary = false
    spy.destroy()
  }

  // n puts the tip away for good: Off, saved by the bar copy, and gone at once. n on any
  // other row, or in another view, does nothing to it. Under one client, and after a
  // panel opened only by its key, there is no tip.
  function test_n_puts_the_tip_away_for_good_and_only_the_tip() {
    var answers = scene("status-check-due")
    settle(answers)
    frame.showView("issues")
    settle(answers)
    compare(tipRow(), null, "opened only by its key: no tip")
    service.openedByMouse = true
    verify(tipRow() !== null)
    var spy = Qt.createQmlObject('import QtTest; SignalSpy { signalName: "settingRequested" }', testCase)
    spy.target = frame
    tryVerify(function() { return child("keyCatcher").activeFocus }, 1000)
    // n on another row: nothing.
    verify(tipRow().index > 0, "other rows come first")
    frame.cursor = 0
    frame.cursorActive = true
    keyClick("n")
    compare(spy.count, 0, "n on another row requests nothing")
    verify(tipRow() !== null)
    // A view with no n of its own: n says it does nothing there. In Updates, with addons
    // managed, it does nothing to the tip either.
    frame.showView("history")
    settle(answers)
    keyClick("n")
    compare(spy.count, 0)
    compare(frame.keyNote, "Nothing to put away here")
    frame.showView("updates")
    settle(answers)
    keyClick("n")
    compare(spy.count, 0)
    // One client's scope: no tip.
    frame.showView("issues")
    settle(answers)
    frame.setFilter("retail")
    compare(tipRow(), null, "never under one client")
    frame.setFilter("")
    verify(tipRow() !== null)
    // Its row's n: gone at once, Off for good.
    frame.cursor = tipRow().index
    frame.cursorActive = true
    keyClick("n")
    compare(tipRow(), null, "gone at once")
    compare([spy.count, spy.signalArguments[0][0], spy.signalArguments[0][1]], [1, "keyHint", "Off"])
    compare(copyLaunches().length, 0, "nothing copied")
    service.applySettings({ "keyHint": "Off" })
    frame.opened = false
    frame.opened = true
    settle(answers)
    compare(tipRow(), null, "not after the panel opens again")
    spy.destroy()
  }

  function test_esc_leaves_the_path_box_then_goes_back() {
    settle(scene("status-none"))
    frame.showView("updates")
    wait(10)
    press(welcome(), "Add a client folder")
    var field = child("pathField", frame.current)
    tryVerify(function() { return field.activeFocus }, 1000)
    field.text = "/some/where"
    keyClick(Qt.Key_Escape)
    verify(!field.activeFocus, "Esc leaves the box")
    compare(field.text, "/some/where", "its text stays")
    keyClick(Qt.Key_Escape)
    compare(frame.topPage, null, "Esc again goes back")
  }
}
