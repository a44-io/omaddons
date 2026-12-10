import QtQuick
import QtTest
import Quickshell
import Quickshell.Io
import qs.Commons
import "../.."
import "../../Model.js" as Model
import "Versions.js" as Versions
import "Fixtures.js" as Fixtures
import "JourneyLog.js" as JourneyLog

// Twenty player journeys through the rebuilt widget end to end (1n2p.41, design doc §1.1),
// on the real Service and frame over envelopes the binary wrote (pipeline step 1), by
// keys and by mouse, at 540 and at 400 px wide, and by keys again with the text zoomed.
// Each step asserts what the player sees, in the copy table's words, and what the
// service ran; no step shows an omaddons command line.
//
//   J1 before a raid: Update all, applied as the rows showed it, with its Undo; its rows
//      with no state glyph, each updating row's spinner before its verb while it runs, none
//      once done (omad-8c50i.47).
//   J2 after a session: opened on Errors, the culprit's page, its report copied, the
//      errors marked as seen.
//   J3 find and install: Search, a result's verdict (in words, no check mark: omad-8c50i.47),
//      Every client it works on, one plan sheet naming the dependency it adds, each
//      client's plan applied in turn.
//   J3b find and install on the only client it works on (omad-8c50i.60): Bar, made for
//      Retail alone, says so in its meta; Bartender4, which both clients can take, opens
//      the chooser (Esc); Bar's Install goes straight to Retail's preview and its sheet,
//      "Install Bar on Retail?", with no chooser; Yes installs it there.
//   J3c find and install a catalog addon with a build per client (omad-8c50i.59): BugGrabber
//      under All, on Retail and a 3.3.5a client; its page judges each client's line by that
//      client's own build (r152 on the 3.3.5a client, with no versions to choose there);
//      Retail's Versions list the modern build's tags; Install here on the 3.3.5a line
//      previews r152, cancelled; Every client it works on previews and applies each
//      client's own build.
//   J17 an install from a page over Search shows everywhere at once (omad-8c50i.50): Bar's
//      page over Search, Retail not installed; Install here, previewed and applied; with
//      no view changed, the service reads status, the list, the Lua errors, History and
//      the page's addon again by itself, the page keeping its answer meanwhile; Retail's
//      line then installed, the install in its Changes; back on Search, Bar's row marked
//      installed and + no longer offering Retail; the install undone from the toast, and
//      Retail's line not installed again, the undo in its Changes.
//   J4 undo yesterday: History, the change's page, its undo previewed and applied; then
//      (omad-8c50i.66) History names the undo, its page says what it did to each addon
//      and links each addon's page (Back returns), and its button previews the redo.
//   J4b restore all settings, then undo it (omad-8c50i.57): Backups, a backup's Restore
//      settings, all of them; the plan sheet and the result say nothing of restarting the
//      game (no restore runs while it does), and neither do the undo's.
//   J14 from a backup, one addon's settings or all (omad-8c50i.62): Classic Era's backup of
//      the game's own settings, from its row's restore, reads what it holds and goes
//      straight to the whole restore's plan sheet (no question), dismissed; Retail's backup
//      offers one addon's settings, whose list is the backup's own (Foo's folder, said so,
//      and WeakAuras 5.19.2, never !BugGrabber, which it only recorded); WeakAuras's
//      restore previewed and applied.
//   J15 one addon's settings, only where there are some (omad-8c50i.74): Addons offers
//      Restore its settings on WeakAuras (backed up) and not on !BugGrabber (no settings
//      anywhere), whose `r` says so in the toast; WeakAuras's restore previewed, then
//      dismissed; Errors offers it on Foo (its folder in the backup), not on Bar (in none)
//      or the game's own code, whose `r` says why; Foo's restore previewed by folder:.
//   J16 what History can't undo, and the backup a backup made (omad-8c50i.64): Ctrl+Z on
//      a backup says there is nothing to undo and how to remove it; its page says nothing
//      about undo and links the backup it made, whose page it opens; a setting's page and
//      its Ctrl+Z say where a setting is changed back.
//   J18 a restore the backup can't do (omad-8c50i.63): WeakAuras's settings from Retail's
//      backup, pruned since it was read: the card says the backup is gone, Copy command
//      copies the CLI's command, and its one button, Show Retail's backups, opens Backups on
//      Retail and takes the card with it, running only the view's own read; an undo of a
//      backup the binary refuses says the change can't be undone, and Show the backups
//      opens every client's.
//   J19 a result that does not load here, and Install anyway (omad-8c50i.71): Baz, which
//      the catalog says works on Classic Era but whose one release is built for Retail, is
//      refused there; the card offers its page, then Install anyway, never Install Baz;
//      Install anyway previews the CLI's --any-flavor install, whose plan sheet says in red
//      it may not load, and Yes installs it.
//   J20 add a client by browsing to its folder (omad-8c50i.70): on a shell whose panel can
//      step aside, Browse after Add (Ctrl+O in the box) runs the desktop's folder chooser,
//      titled in the panel's words, and the row waits on it; closed with no folder, the box
//      is as it was, with no line; the private server's folder picked is added as a typed
//      one is, said in the row, its client listed above it.
//   J5 the first run: the welcome card, a client added by its folder, its addons taken
//      over from Issues, where Updates' sentence leads (its two buttons naming their keys
//      in tooltips, no key cap beside them: omad-8c50i.46; its take-over row with no mark
//      before its words: omad-8c50i.47); BugGrabber offered in Errors (no card above the
//      views).
//   J6 an undone update stays away (RG-36): with automatic updates on, the update undone
//      from History; the next background check starts nothing; Updates shows the release
//      skipped, and Offer again makes it an update row.
//   J7 an update broke something (RG-65): the bar asks for attention; Errors, the error's
//      page and what changed before it; Go back, confirmed in the plan sheet; Updates shows
//      the release skipped, and Offer again makes it an update row.
//   J8 edit config.toml, then read an addon's page in the browser (omad-8c50i.45): each
//      control that opens a window of its own (the editor once its launcher started, the
//      browser, the file manager) closes the panel, which reopens where it was; a launcher
//      that never started keeps it open to say so.
//   J9 an addon page from Search: what it is, then who made it (omad-8c50i.53): BugGrabber's
//      page reads its name, "WowAce", then, a paragraph below, "Reading about it…" and
//      why its source says nothing more; Search's results still end with their authors.
//      Then (omad-8c50i.51) Skada's page: Web page at the back row's right end opens the
//      browser; `y` copies its source, which pasted in Search opens Skada's page again,
//      titled by its source once read since no record or catalog names it (omad-8c50i.75),
//      with no empty line under the title; BugGrabber's `w` before its read says there is
//      no web page yet.
//   J10 change settings and see what happened (omad-8c50i.54): each change from the settings
//      sheet says in its own row what it is doing and how it ended (a scan, the gh login with
//      no gh and then with it, Forget the token, a client forgotten through the plan sheet,
//      the binary checked), refused while another change runs; a GitHub token's failure card
//      opens the sheet on the token's row.
//   J11 add a private server's client from Settings (omad-8c50i.55): Add a client by its
//      folder is typed in its own row, the sheet never left; a path that isn't whole and a
//      Windows path are said under the box; a pasted folder with no client keeps the box and
//      its path; the server's folder is added, said in the row, its client listed above it.
//   J12 Versions only where there is a version to choose (omad-8c50i.49): a GitHub addon
//      found in Search, made for Retail alone, offers Versions on the clients it is not made
//      for, to look for an older release; Classic Era's line names v1, the older release
//      its read found made for it, and Install here previews v1 with no version named
//      (omad-8c50i.78), declined; its Versions lists v1, previewed and declined, and
//      closes again (by `v` at 400 px by mouse, where the line shows Install here alone);
//      BugGrabber's page on WowAce, which looks back for no client,
//      offers nothing on the 4.3.4 client, where `v` says there are no versions to choose.
//   J13 What's new says what it has (omad-8c50i.52): Foo installed at its newest reads "No
//      release is newer than the one installed.", then v2's own notes, with no More on
//      link after them, and `m` opens nothing there (omad-8c50i.89: the back row's Web page
//      is the way out); the note folds and shows all again; read as
//      when Foo was behind, the newer notes alone; BugGrabber's page from WowAce says its
//      source has no release notes, with no link.
//   J21 a version for a quick test, left unpinned (omad-8c50i.87): Foo on its betas at v3,
//      its page's Versions on Retail; v1 previewed, the sheet saying the next update
//      brings back the newest, and Yes; once it is in, the question "Pin Foo at v1?",
//      answered Not now, pins nothing and says nothing; back on Updates, a check finds
//      v3 waiting, from v1 (Versions by `v` at 400 px by mouse, where the line shows Pin
//      alone).
//   J22 every client's take-over at once (omad-take-over-follow-ups-hh9z7.1): two clients,
//      nothing managed; Updates' See what can be taken over lands on Issues' one row for
//      both, Take over all, whose one plan sheet takes over 3 addons on 2 clients; Yes, and
//      Addons lists Foo on Classic Era and Bar and Foo on Retail.
//   J23 one addon left alone, then asked about again (omad-take-over-follow-ups-hh9z7.4):
//      Addons lists what omaddons doesn't manage after each client's own; Don't ask again
//      on MyAddon, and Issues offers one addon fewer to take over; Left alone opened, Ask
//      again, and Issues offers all three.
//   J24 an addon removed, then put back (omad-8c50i.88): Addons, DBM's remove; its plan
//      sheet says what it removes, with its four folders under Details; Yes; History's
//      undo of it asks in a sheet of the same style, and Yes lists DBM again.
//
// By mouse (omad-y4f8, after the mouse pass .15), every step clicks the item where it
// shows (a tab, a row, its button, a page's button, a card's, the chooser's line, the
// sheet's confirm), never a key and never a signal; typing a name or a path stays typing.
//
// Every journey logs (omad-8c50i.68; J2, J7 and J3's unknown dependency since omad-kzger):
// it opens its journey log first (journal()); then each phase is a log.step, each
// assertion goes through the log, and the helpers below record every key, click, typed
// text (type()) and answer while a log is open. Its log is
// target/tmp/test-logs/widget/Journeys.<test>/ (README.md beside this file).
TestCase {
  id: testCase
  name: "Journeys"
  when: windowShown
  visible: true
  width: 600
  height: 800

  property var service: null
  property var frame: null
  // The journey log of the journey running, or null for a journey that does not log.
  property var log: null

  Component {
    id: serviceComponent
    Service {}
  }

  Component {
    id: frameComponent
    PanelView {
      height: 720
    }
  }

  // The text zoom the next journey runs at (1.5 for the zoomed passes).
  property real zoom: 1.0

  // A fresh service and frame for each journey, `width` wide at the text zoom `zoom`,
  // its first status answered with `answers`.
  function begin(width, answers) {
    ProcessRegistry.reset()
    Quickshell.resetDetachedCommands()
    service = serviceComponent.createObject(testCase, { "bellDebounceMs": 10, "localDeadlineMs": 600000,
      "networkDeadlineMs": 600000, "killGraceMs": 60, "streamGraceMs": 30 })
    check(service !== null, "the service is made")
    frame = frameComponent.createObject(testCase, { "svc": service, "width": width, "uiScale": zoom })
    check(frame !== null, "the panel is made")
    service.setPanelOpen("journeys", true)
    frame.opened = true
    settle(answers)
    frame.setFilter("")
    frame.focusItem.forceActiveFocus()
    waitFor(function() { return frame.focusItem.activeFocus }, 5000, "the panel has the keys")
  }

  // The journey log of the journey `name`, `width` wide, by mouse or by keys, at the text
  // zoom `zoom`: opened first, before begin(), and closed by cleanup().
  function journal(name, width, mouse) {
    log = JourneyLog.open(testCase, { "journey": name, "width": width, "mouse": mouse, "zoom": zoom,
      "registry": ProcessRegistry, "quickshell": Quickshell, "home": Quickshell.env("HOME"),
      "window": testCase.Window.window, "frame": function() { return testCase.frame } })
  }

  function cleanup() {
    // The log's last look is at the frame as the journey left it, a failed one too.
    if (log) log.close()
    log = null
    if (frame) frame.destroy()
    if (service) service.destroy()
    frame = null
    service = null
    zoom = 1.0
    ProcessRegistry.reset()
    wait(0)
  }

  // Each journey at 400 px with the text zoomed to 1.5 (design doc §5.6).
  function test_every_journey_at_400_with_the_text_zoomed() {
    var journeys = [function() { journeyBeforeRaid(400, false) }, function() { journeyBeforeRaid(400, false, true) },
      function() { journeyAfterSession(400, false) },
      function() { journeyFindAndInstall(400, false) }, function() { searchForAnUnknownName(400) },
      function() { journeyInstallOnTheOneClient(400, false) },
      function() { journeyBuildsPerClient(400, false) },
      function() { journeyUndoYesterday(400, false) },
      function() { journeyRestoreThenUndo(400, false) },
      function() { journeyFirstRun(400, false) }, function() { journeyUndoneUpdateStaysAway(400, false) },
      function() { journeyUpdateBrokeSomething(400, false) }, function() { journeyEditConfigThenBrowse(400, false) },
      function() { journeyPageHeader(400, false) }, function() { journeyChangeSettings(400, false) },
      function() { journeyAddClientFromSettings(400, false) }, function() { journeyVersionsWhereTheyHoldSomething(400, false) },
      function() { journeyWhatsNew(400, false) }, function() { journeyFromABackup(400, false) },
      function() { journeySettingsWhereThereAreSome(400, false) }, function() { journeyWhatHistoryCantUndo(400, false) },
      function() { journeyInstallFromAPageOverSearch(400, false) }, function() { journeyRestoreTheBackupCantDo(400, false) },
      function() { journeyInstallAnyway(400, false) }, function() { journeyAddClientByBrowsing(400, false) },
      function() { journeyQuickTestOfAVersion(400, false) }, function() { journeyTakeOverAll(400, false) },
      function() { journeyLeaveOneAlone(400, false) }, function() { journeyRemoveThenUndo(400, false) }]
    for (var i = 0; i < journeys.length; i++) {
      cleanup()
      zoom = 1.5
      journeys[i]()
    }
  }

  // ---- the journey log: assertions, keys and answers recorded while a log is open

  // An assertion through the journey log when one is open, else QtTest's own.
  function check(condition, label) {
    if (log) log.verify(condition, label)
    else verify(condition, label)
  }

  function waitFor(fn, timeout, label) {
    if (log) log.tryVerify(fn, timeout, label)
    else tryVerify(fn, timeout, label)
  }

  // The bar the service draws (omad-8c50i.48), as the log records it: its state, its
  // headline, every tooltip line and the button's name. No line says all is good, and
  // the click hints are last.
  function barSeen(label) {
    var bar = service.bar
    log.note(label + ": " + JSON.stringify({ "state": bar.state, "headline": bar.headline, "tooltip": bar.tooltip,
      "name": Model.barAccessibleName(bar) }))
    log.verify(bar.tooltip.indexOf("All good") === -1, label + ": no line says all is good")
    log.verify(/^Left: open/.test(bar.tooltip[bar.tooltip.length - 1]), label + ": the click hints last")
    return bar
  }

  // The bar with nothing to count, read from `fixture`: idle, no headline, named by the
  // widget alone, its tooltip starting with its next line.
  function barQuiet(fixture) {
    var bar = barSeen("the bar")
    var summary = JSON.stringify(JSON.parse(Fixtures.text(fixture)).data.summary)
    log.compare(bar.state, "idle", "the bar is idle: " + summary)
    log.compare(bar.headline, "", "no headline: nothing to count")
    log.compare(Model.barAccessibleName(bar), "WoW addons", "the button's name, the widget alone")
    log.compare(Model.barDescription(bar), bar.tooltip.join(". "), "its description, every line")
    return bar
  }

  // A key pressed, or a key sequence, as the player presses it.
  function key(k) {
    if (log) log.input("key", keyName(k))
    keyClick(k)
  }

  function keys(sequence) {
    if (log) log.input("keys", sequence)
    keySequence(sequence)
  }

  // `text` typed (or pasted) into `field`, recorded under the field's name: a field whose
  // name says it holds a token, secret, credential or password logs only the length.
  function type(field, text) {
    if (log) log.input("type", JourneyLog.nameOf(field), text)
    field.text = text
  }

  function keyName(k) {
    if (typeof k === "string") return k
    var named = [[Qt.Key_Return, "Return"], [Qt.Key_Escape, "Escape"], [Qt.Key_Tab, "Tab"], [Qt.Key_Space, "Space"],
      [Qt.Key_Down, "Down"], [Qt.Key_Up, "Up"], [Qt.Key_Left, "Left"], [Qt.Key_Right, "Right"]]
    for (var i = 0; i < named.length; i++) if (named[i][0] === k) return named[i][1]
    return "key " + k
  }

  // ---- the mock binary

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

  function launchLog() {
    return JSON.stringify(ProcessRegistry.launches.map(function(l) { return words(l.command) }))
  }

  // Every argv the service ran, for "no step shows an omaddons command line".
  function ran(word) {
    return ProcessRegistry.launches.filter(function(l) { return l.command[1] === "--json" && words(l.command)[0] === word })
  }

  // The binary's fixture `name` as an answer (its name goes in the journey log).
  function the(name, code) { return { "text": Fixtures.text(name), "code": code || 0, "name": name } }

  function envelope(command, data) {
    return { "text": JSON.stringify({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": command,
      "exit_code": 0, "partial": false, "data": data, "warnings": [], "commands": [] }), "name": "inline " + command }
  }

  // The reads a journey does not look at, answered with nothing to say.
  function quiet(status) {
    return { "status": the(status), "status_full": the(status), "list": envelope("list", { "targets": [] }),
      "errors": envelope("errors", { "targets": [] }), "backup": envelope("backup list", { "targets": [] }),
      "catalog": envelope("search", { "results": [], "sources_skipped": [] }), "history": the("history-empty"),
      "auto": envelope("backup create", { "dry_run": false, "run": null, "targets": [] }) }
  }

  // Answers every running read from `answers` (status with or without its scan, the
  // after-play checkpoint, the catalog apart from a search, one client's backups with
  // what each holds apart from the list when `answers` has a `backup_detail`, an addon's
  // releases apart from its page's read) until none is left; a change (a preview, an
  // apply) is answered by the journey itself.
  function settle(answers) {
    for (var round = 0; round < 40; round++) {
      var answered = 0
      var running = pending()
      for (var i = 0; i < running.length; i++) {
        var w = words(running[i].command)
        var slot = w[0] === "status" ? (w.indexOf("--cached") !== -1 ? "status" : "status_full")
          : w[0] === "backup" && w[1] === "create" && w.indexOf("--auto") !== -1 ? "auto"
          : w[0] === "backup" && w[1] === "list" && w.indexOf("-v") !== -1 && answers.hasOwnProperty("backup_detail") ? "backup_detail"
          : w[0] === "search" && w.indexOf("--catalog") !== -1 ? "catalog"
          : w[0] === "info" && w.indexOf("--releases") !== -1 ? "releases" : w[0]
        if (!answers.hasOwnProperty(slot)) continue
        running[i].process.finish(answers[slot].code || 0, answers[slot].text, "streamFirst")
        if (log) log.answered(w, answers[slot].name || slot, answers[slot].code || 0)
        answered++
      }
      wait(answered ? 5 : 15)
      if (!answered && round > 2) break
    }
  }

  // A change's launch (a preview or an apply), answered with the binary's fixture.
  // (A journey log records every launch itself, so its labels leave out launchLog().)
  function answerChange(word, name, code) {
    var launch = null
    waitFor(function() { launch = runningOf(word); return launch !== null }, 2000,
      "the " + word + " runs" + (log ? "" : ": " + launchLog()))
    launch.process.finish(code || 0, Fixtures.text(name), "streamFirst")
    if (log) log.answered(words(launch.command), name, code || 0)
    wait(10)
    return launch
  }

  function child(name, from) {
    var found = findChild(from || frame, name)
    check(found !== null, "finds " + name)
    return found
  }

  // What the player sees never holds a command line.
  function noCommandLine(text) {
    check(String(text).indexOf("omaddons ") === -1 && String(text).indexOf("--") === -1, "no command line in: " + text)
  }

  function sheet() {
    waitFor(function() { return !!service.confirm && !!service.confirm.sheet }, 2000,
      "the plan sheet opens" + (log ? "" : ": " + launchLog()))
    return service.confirm.sheet
  }

  // ---- the mouse (omad-y4f8): every step clicks the item where it shows, never its signal

  // Every item laid out where it shows (no positioner's layout pending), so a pointer
  // reaches what the player would see; at once when nothing is pending.
  function laidOut() {
    check(waitForPolish(testCase.Window.window), "the window's layout settles")
  }

  // A click on `item` at its centre, once the frame has laid it out.
  function click(item) {
    laidOut()
    check(item !== null && item.visible, "visible to click: " + (item ? JourneyLog.nameOf(item) : "nothing"))
    if (log) log.input("click", JourneyLog.nameOf(item))
    mouseClick(item, item.width / 2, item.height / 2)
  }

  // The pointer moved over `item` (twice: the first sample only primes the gate), so the
  // cursor follows it.
  function pointAt(item) {
    laidOut()
    mouseMove(item, item.width / 2 - 6, item.height / 2)
    mouseMove(item, item.width / 2, item.height / 2)
  }

  // Whether `item` shows whole in the frame's scrolled content.
  function inView(item) {
    var flick = child("contentFlick")
    var at = item.mapToItem(flick, 0, 0)
    return at.y >= 0 && at.y + item.height <= flick.height
  }

  // The wheel over the content (or over `scroller`, a sheet's body) until `item` shows
  // whole, as a player scrolls to it.
  function wheelTo(item, scroller) {
    var flick = scroller || child("contentFlick")
    for (var tick = 0; tick < 40; tick++) {
      laidOut()
      var at = item.mapToItem(flick, 0, 0)
      if (at.y >= 0 && at.y + item.height <= flick.height) return
      var centre = flick.mapToItem(testCase, flick.width / 2, flick.height / 2)
      if (log) log.input("wheel", flick.objectName, at.y < 0 ? "up" : "down")
      mouseWheel(testCase, centre.x, centre.y, 0, at.y < 0 ? 120 : -120)
      tryVerify(function() { return !flick.moving }, 2000)
    }
    fail("the wheel never brought " + item.objectName + " into view")
  }

  // Row `i`'s own target: the AddonRow in its delegate.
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
    check(item !== null, "row " + i + " is built")
    return addonRowIn(item) || item
  }

  // The AddonRow of every row the current view has built (omad-8c50i.47): all of them,
  // or, in a view that scrolls itself (Search's results), those on screen and near it.
  function rowsShown() {
    var out = []
    for (var i = 0; i < frame.currentView.rowCount; i++) {
      var item = frame.currentView.rowItem(i)
      if (item) out.push(addonRowIn(item) || item)
    }
    return out
  }

  function confirmSheet(mouse) {
    var planSheet = child("planSheet")
    if (mouse) click(child("sheetConfirm", planSheet))
    else {
      waitFor(function() { return planSheet.keyItem.activeFocus }, 5000, "the plan sheet has the keys")
      key("y")
    }
  }

  // The result in the corner toast (omad-92d5).
  function resultLine() {
    waitFor(function() { return !!frame.toastView && frame.toastView.kind === "result" }, 2000, "a result shows")
    check(child("toast").showing, "the toast shows")
    var line = child("toastLine").text
    noCommandLine(line)
    return line
  }

  // ---- J1 before a raid: Update all

  // `historyFails`: the History read the undo's sheet waits for exits 1 (omad-8c50i.65).
  function journeyBeforeRaid(width, mouse, historyFails) {
    journal(historyFails ? "J1 before a raid, History unread" : "J1 before a raid", width, mouse)
    log.step("the panel opens on two clients behind")
    var answers = quiet("status-updates")
    answers.list = the("plan-list-after")
    begin(width, answers)
    log.sees("the panel, opened")
    // omad-8c50i.48: the bar counts the updates, and its button is named by that line.
    log.step("the bar counts the updates")
    var counted = barSeen("the bar")
    log.compare(counted.state, "updates", "the bar's state")
    log.compare(counted.headline, counted.tooltip[0], "its headline, the first line")
    log.verify(/^\d+ updates?$/.test(counted.headline), "the headline counts the updates: " + counted.headline)
    log.compare(Model.barAccessibleName(counted), "WoW addons: " + counted.headline, "the button's name")
    log.step("Updates")
    key("1")
    settle(answers)
    log.sees("the Updates view")
    var updates = frame.currentView
    log.compare(updates.rowCount, 3, "three updates")
    // Two clients behind: the Updates tab counts them (from `status`), and Update all is
    // the one click.
    log.verify(child("tab_updates").modelData.count > 0, "the Updates tab counts them")
    var button = child("updateAll", updates)
    log.compare(button.text, "Update all (3)", "Update all's words")
    // omad-8c50i.47: no row has a state glyph; each name starts at its row's inset.
    log.step("the rows, no glyph")
    var shown = rowsShown()
    log.compare(shown.length, 3, "three rows built")
    for (var r = 0; r < shown.length; r++) {
      var title = child("title", shown[r])
      log.note("row " + r + ": " + [shown[r].title, shown[r].fromVersion + " → " + shown[r].toVersion, shown[r].meta,
        "title x " + title.mapToItem(shown[r], 0, 0).x].join(" | "))
      log.compare(findChild(shown[r], "glyph"), null, shown[r].title + ": no glyph")
      log.compare(title.mapToItem(shown[r], 0, 0).x, Style.spacing.rowPaddingX, shown[r].title + ": its name at the row's inset")
    }
    log.sees("the rows, no glyph")
    log.step("Update all, previewed")
    if (mouse) click(button)
    else key("U")
    // The plan is exactly what the rows showed: applied with no sheet (M4-D28).
    var preview = answerChange("update", "plan-update-all")
    log.verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(service.confirm, null, "no sheet: every row matches")
    // While it runs, each row it updates turns its spinner before its verb, which the
    // row's accessible name says too.
    log.step("while Update all runs")
    var running = null
    waitFor(function() { running = runningOf("apply"); return running !== null }, 2000, "the apply runs")
    log.note("the running apply: " + JSON.stringify(words(running.command)))
    var planned = Model.activityRowKeys(service.activity)
    log.note("the rows it updates: " + JSON.stringify(planned))
    shown = rowsShown()
    laidOut()
    for (var p = 0; p < shown.length; p++) {
      var spinner = child("spinner", shown[p])
      var meta = child("meta", shown[p])
      log.note("row " + p + ": " + [shown[p].title, meta.text, "spinner " + (spinner.visible ? "shown" : "hidden"),
        shown[p].Accessible.name].join(" | "))
      var updating = planned.indexOf(updates.rows[p].key) !== -1
      log.compare(spinner.visible, updating, shown[p].title + (updating ? ": its spinner turns" : ": no spinner, not in the plan"))
      if (!updating) continue
      log.verify(spinner.mapToItem(shown[p], 0, 0).x < meta.mapToItem(shown[p], 0, 0).x, shown[p].title + ": the spinner before its verb")
      log.verify(meta.text.indexOf("Updating…") === 0, shown[p].title + ": its verb: " + meta.text)
      log.verify(shown[p].Accessible.name.indexOf(meta.text) !== -1, shown[p].title + ": its accessible name says the verb")
    }
    log.verify(planned.length > 0, "the plan names its rows")
    log.sees("Update all, running")
    log.step("applied as the rows showed it")
    var apply = answerChange("apply", "plan-update-all-apply")
    log.compare(words(apply.command), ["apply", JSON.parse(Fixtures.text("plan-update-all")).data.plan_id], "the preview's plan applied")
    log.compare(resultLine(), "Updated 3 addons on 2 clients", "the result")
    log.sees("the result")
    // Done: no row turns a spinner, before the list is read again and after.
    log.step("done")
    shown = rowsShown()
    for (var d = 0; d < shown.length; d++) {
      log.note("row " + d + ": " + [shown[d].title, child("meta", shown[d]).text].join(" | "))
      log.compare(child("spinner", shown[d]).visible, false, shown[d].title + ": no spinner")
    }
    settle(quiet("status-after-update"))
    log.compare(rowsShown().filter(function(row) { return child("spinner", row).visible }).length, 0, "no spinner after the read")
    log.sees("the rows, done")
    // omad-8c50i.48: every update applied, the bar has nothing to count and says nothing
    // about it; its tooltip starts with what is left to say.
    log.step("after Update all, the bar")
    barQuiet("status-after-update")
    // Its Undo: the change it just made, previewed when pressed.
    log.verify(child("toastUndo").visible, "the result offers its Undo")
    // omad-8c50i.65: the undo's sheet waits for History, which says what the change did.
    log.step("its Undo, previewed")
    var applied = ran("apply").length
    var reads = ran("history").length
    if (mouse) click(child("toastUndo"))
    else keys("Ctrl+Z")
    answerChange("undo", "plan-undo")
    log.compare(ran("history").length, reads + 1, "History is read before the sheet opens")
    var read = ran("history")[reads]
    log.compare(words(read.command), ["history", "-v", "--limit", String(Model.HISTORY_LIMIT)], "the History read")
    log.compare(service.confirm, null, "no sheet while History is read")
    log.verify(child("activityLine").visible && child("progressLine").text !== "", "the activity line still shows the undo")
    log.note("the activity line: " + child("progressLine").text)
    log.sees("the undo, waiting for History")
    var card = service.lastError
    if (historyFails) {
      log.step("History fails: the sheet says what it can")
      ignoreWarning(/omaddons: Reading history: failed/)
      ignoreWarning(/omaddons: the undo sheet has no History lines for 01\w+, 01\w+ \(read_failed\)/)
      var failed = { "ok": false, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": "history", "exit_code": 1,
        "error": { "code": "io", "message": "the history file could not be read", "fix": null, "fix_argv": null, "alternatives": [],
          "retryable": false, "details": {} }, "warnings": [], "commands": [] }
      read.process.finish(1, JSON.stringify(failed), "streamFirst")
      log.answered(words(read.command), "inline history failure", 1)
    } else {
      log.step("History answers: the sheet names the addons")
      answerChange("history", "plan-history")
    }
    var s = sheet()
    var planSheet = child("planSheet")
    log.sees("the undo's plan sheet")
    noCommandLine(Model.dialogText(s))
    var skips = "Updates, automatic ones too, then pass over Bar v2 and Foo v2 until a newer release comes out, or until you choose Offer again on their rows in Updates."
    if (historyFails) {
      log.compare([s.title, child("planLead", planSheet).text, s.items.map(function(i) { return i.text }),
        s.effects.map(function(e) { return e.text })],
        ["Undo the update on Classic Era and Retail?", "This puts Classic Era and Retail back as they were before the update.",
          ["Puts back the folder Bar as it was.", "Puts back the folder Foo as it was."], [skips]],
        "the fallback words: each folder either client gets back, once, from each client's own (omad-8c50i.82)")
      log.compare(child("sheetConfirm", planSheet).text, String.fromCodePoint(0xF054C) + " Undo the update", "its button")
      log.compare(service.lastError, card, "no failure card")
    } else {
      log.compare([s.title, child("planLead", planSheet).text], ["Undo updating 2 addons?",
        "This takes Bar and Foo on Classic Era and Retail back to the versions they had before the update."], "the title and its lead")
      log.compare(s.items.map(function(i) { return [i.header, i.text] }), [["Classic Era", "Bar v2 → v1"], ["", "Foo v2 → v1"],
        ["Retail", "Bar v2 → v1"]], "each client's addons and versions")
      log.compare(s.effects.map(function(e) { return e.text }), [skips], "the skip note")
      log.compare(child("sheetConfirm", planSheet).text, String.fromCodePoint(0xF054C) + " Take 2 addons back", "its button")
    }
    log.compare(ran("apply").length, applied, "nothing runs before Yes")
    log.step("Cancel")
    if (mouse) click(child("sheetCancel", planSheet))
    else {
      waitFor(function() { return planSheet.keyItem.activeFocus }, 5000, "the plan sheet has the keys")
      key("n")
    }
    waitFor(function() { return !frame.confirming }, 2000, "the sheet closes")
    log.compare(ran("apply").length, applied, "nothing applied")
    log.sees("the panel, the sheet closed")
  }

  function test_j1_before_a_raid_by_keys_540() { journeyBeforeRaid(540, false) }
  function test_j1_before_a_raid_by_keys_400() { journeyBeforeRaid(400, false) }
  function test_j1_before_a_raid_by_mouse_540() { journeyBeforeRaid(540, true) }
  function test_j1_before_a_raid_by_mouse_400() { journeyBeforeRaid(400, true) }
  function test_j1_undo_when_history_fails_by_keys_540() { journeyBeforeRaid(540, false, true) }
  function test_j1_undo_when_history_fails_by_keys_400() { journeyBeforeRaid(400, false, true) }
  function test_j1_undo_when_history_fails_by_mouse_540() { journeyBeforeRaid(540, true, true) }
  function test_j1_undo_when_history_fails_by_mouse_400() { journeyBeforeRaid(400, true, true) }

  // ---- J2 after a session: the errors

  function journeyAfterSession(width, mouse) {
    journal("J2 after a session", width, mouse)
    log.step("the panel opens on Errors: new Lua errors")
    var answers = quiet("status-errors")
    answers.errors = the("errors")
    begin(width, answers)
    // A middle click opens on the most urgent view: Errors, with new Lua errors.
    log.compare(Model.urgentView(service.summary), "errors", "the most urgent view")
    log.note("the middle click's view, shown directly: frame.showView(\"errors\")")
    frame.showView(Model.urgentView(service.summary))
    settle(answers)
    var errors = frame.currentView
    log.verify(errors.rowCount > 0, "the culprit's row")
    var row = errors.rows[0]
    log.compare(row.addon, "Foo", "Foo's row first")
    log.sees("Errors")

    log.step("Foo's error: its page")
    if (mouse) click(rowTarget(0))
    else {
      key("j")
      key("k")
      key(Qt.Key_Return)
    }
    log.verify(frame.topPage !== null, "the error page opens")
    var page = frame.current
    noCommandLine(child("pageTitle", page).text)
    log.sees("the error's page")

    log.step("Copy report: the report on the clipboard")
    // `y` or Copy report: the report on the clipboard, through wl-copy's standard input
    // (never its argv, omad-widget-plugin-3bcbh.5), never run.
    if (mouse) click(child("pageCopy", page))
    else key("y")
    // Its own wl-copy process, whose exit says whether it was copied (omad-phcg).
    var copied = ProcessRegistry.launches.filter(function(l) { return l.command[0] === "wl-copy" })
    log.compare(copied.length, 1, "one wl-copy")
    log.compare(copied[0].command, ["wl-copy", "--type", "text/plain"], "wl-copy's argv holds no report")
    log.tryVerify(function() { return copied[0].process.written.indexOf("Foo") !== -1 }, 1000, "the report names the addon")
    log.verify(copied[0].process.stdinClosed, "its standard input closed")
    log.note("wl-copy exits 0")
    copied[0].process.exit(0)
    // The flash is the corner toast's (omad-92d5).
    log.tryCompare(child("toastLine"), "text", "Copied the report on Foo", 1000, "the toast")
    log.verify(child("toast").showing, "the toast shows")
    log.sees("the toast")

    log.step("back to Errors")
    if (mouse) click(child("backButton"))
    else key(Qt.Key_Escape)
    log.compare(frame.topPage, null, "no page")
    log.sees("Errors")

    log.step("Dismiss: the new errors marked as seen")
    // `d` or Dismiss: the new errors marked as seen, bound to the read the panel showed.
    if (mouse) click(child("dismiss", frame.currentView))
    else key("d")
    var dismiss = answerChange("errors", "dismiss")
    log.compare(words(dismiss.command).slice(0, 2), ["errors", "dismiss"], "errors dismiss")
    log.verify(dismiss.command.indexOf("--if-match") !== -1, "bound to the read it showed")
    log.note("the result: " + resultLine())
    log.sees("the result")
  }

  function test_j2_after_a_session_by_keys_540() { journeyAfterSession(540, false) }
  function test_j2_after_a_session_by_keys_400() { journeyAfterSession(400, false) }
  function test_j2_after_a_session_by_mouse_540() { journeyAfterSession(540, true) }
  function test_j2_after_a_session_by_mouse_400() { journeyAfterSession(400, true) }

  // ---- J3 find and install on every client it works on

  function journeyFindAndInstall(width, mouse) {
    journal("J3 find and install", width, mouse)
    log.step("Search")
    var answers = quiet("status-updates")
    // The binary's catalog answer: its entries carry both clients' hints, so one works
    // on Retail and on Classic Era.
    answers.search = the("search-catalog")
    begin(width, answers)
    if (mouse) click(child("tab_search"))
    else key("3")
    settle(answers)
    log.compare(frame.view, "search", "the Search view")
    log.sees("the Search view")
    log.step("advanced, searched")
    var field = child("searchField", frame.currentView)
    if (mouse) click(field)
    else key("s")
    waitFor(function() { return field.activeFocus }, 2000, "the box has the keys")
    type(field, "advanced")
    // By keys, Enter searches now; by mouse, the search runs as the name is typed.
    if (!mouse) key(Qt.Key_Return)
    waitFor(function() { return ran("search").some(function(l) { return words(l.command).indexOf("advanced") !== -1 }) }, 2000,
      "the search runs")
    settle(answers)
    var search = frame.currentView
    waitFor(function() { return search.rowCount > 0 }, 2000, "results")
    log.sees("the results")
    // omad-8c50i.47: no check mark on a row; its name at the row's inset, its verdict the
    // first words of its meta line.
    log.step("results, no check mark")
    var searched = ran("search").filter(function(l) { return words(l.command).indexOf("advanced") !== -1 })
    log.note("the search: " + JSON.stringify(words(searched[searched.length - 1].command)))
    var shown = rowsShown()
    log.note(shown.length + " of " + search.rowCount + " results built (the list builds those it shows)")
    log.verify(shown.length >= Math.min(3, search.rowCount), "the first results built")
    for (var r = 0; r < shown.length; r++) {
      var title = child("title", shown[r])
      var meta = child("meta", shown[r]).text
      log.note("row " + r + ": " + shown[r].title + " | " + meta)
      log.compare(findChild(shown[r], "glyph"), null, shown[r].title + ": no check mark")
      log.compare(title.mapToItem(shown[r], 0, 0).x, Style.spacing.rowPaddingX, shown[r].title + ": its name at the row's inset")
      log.verify(/^(Works on|Probably works on|Not known yet|Not made for|Not updated in)/.test(meta),
        shown[r].title + ": its verdict first: " + meta)
      noCommandLine(meta)
    }
    log.sees("the results, no check mark")
    // Every client it works on: each client's preview in turn, then one sheet.
    log.step("Install: the chooser")
    var row = null
    var at = -1
    for (var i = 0; i < search.rows.length && at < 0; i++) {
      if (search.rows[i].targets.filter(function(t) { return t.eligible }).length >= 2) {
        row = search.rows[i]
        at = i
      }
    }
    log.verify(row !== null, "a result that works on two clients")
    if (mouse) {
      // The pointer on its row shows its buttons; Install opens the chooser.
      var target = rowTarget(at)
      pointAt(target)
      log.compare(frame.cursor, at, "the pointer puts the cursor on its row")
      click(child("action_install", target))
    } else {
      log.note("the cursor put on row " + at)
      frame.cursor = at
      frame.cursorActive = true
      key("i")
    }
    log.verify(search.chooserOpen, "under All, the chooser")
    log.compare(search.chooserChoices[0].words, Model.copy("search.chooser.every", { "n": 2 }), "its first choice")
    log.sees("the chooser")
    log.step("every client it works on: previewed, then one sheet")
    if (mouse) {
      laidOut()
      click(child("chooserTargets", search).itemAt(0))
    } else {
      key("j")
      key(Qt.Key_Return)
    }
    answerChange("install", "plan-install-two-retail")
    answerChange("install", "plan-install-two-era")
    var s = sheet()
    log.verify(s.title.indexOf("Install " + row.name + " on ") === 0, "the sheet's title: " + s.title)
    log.compare(child("planLead").text, s.title.replace(/^Install/, "This installs").replace(/\?$/, "."), "what Yes does, and where")
    log.compare(s.items.map(function(it) { return it.header }).filter(function(h) { return h !== "" }).length, 2, "both clients")
    log.compare(s.effects.map(function(e) { return e.text }), ["Also installs LibFoo 1.0, which Qux needs."], "its effect")
    log.compare(ran("apply").length, 0, "nothing runs before Yes")
    noCommandLine(Model.dialogText(s))
    log.sees("the install's plan sheet")
    log.step("Yes: installed on both")
    confirmSheet(mouse)
    answerChange("apply", "plan-install-two-retail-apply")
    answerChange("apply", "plan-install-two-era-apply")
    var line = resultLine()
    log.verify(line.indexOf("Installed " + row.name + " on ") === 0, "the result: " + line)
    log.sees("the result")
  }

  function test_j3_find_and_install_by_keys_540() { journeyFindAndInstall(540, false) }
  function test_j3_find_and_install_by_keys_400() { journeyFindAndInstall(400, false) }
  function test_j3_find_and_install_by_mouse_540() { journeyFindAndInstall(540, true) }
  function test_j3_find_and_install_by_mouse_400() { journeyFindAndInstall(400, true) }

  // ---- J3b find and install on the only client it works on (omad-8c50i.60)

  function journeyInstallOnTheOneClient(width, mouse) {
    journal("J3b find and install on the only client it works on", width, mouse)
    log.step("open Search")
    // The binary's Retail and Classic Era home, searched for "bar": Bar's catalog entry
    // is made for Retail alone, Bartender4's for both.
    var answers = quiet("status-updates")
    answers.search = the("search-one-client")
    begin(width, answers)
    if (mouse) click(child("tab_search"))
    else key("3")
    settle(answers)
    log.compare(frame.view, "search", "Search")
    log.sees("Search")

    log.step("find Bar: it works on Retail alone")
    var search = searchFor("bar", mouse, answers)
    var at = -1
    var both = -1
    for (var i = 0; i < search.rows.length; i++) {
      if (search.rows[i].name === "Bar") at = i
      if (search.rows[i].name === "Bartender4") both = i
    }
    log.verify(at >= 0 && both >= 0, "Bar and Bartender4 are results")
    var bar = search.rows[at]
    log.compare(bar.targets.map(function(t) { return [t.client, t.words, t.eligible] }),
      [["Classic Era", "Not made for Classic Era", false], ["Retail", "Works on Retail", true]], "one client can take it")
    log.verify(bar.meta.indexOf("Works on 1 of 2 clients") === 0, "its meta says so: " + bar.meta)
    noCommandLine(bar.meta)
    log.sees("Search's results, Bar's row")

    log.step("Bartender4, which both can take: the chooser, then Esc")
    if (mouse) {
      if (search.scrollsItself) wheelToRow(both)
      else wheelTo(rowTarget(both))
      var row = rowTarget(both)
      pointAt(row)
      click(child("action_install", row))
    } else {
      log.note("the cursor put on row " + both)
      frame.cursor = both
      frame.cursorActive = true
      key("i")
    }
    log.verify(search.chooserOpen, "two clients can take it: the chooser")
    log.compare([search.chooserChoices[0].words, search.chooserCursor], [Model.copy("search.chooser.every", { "n": 2 }), -1],
      "every client first, none preselected")
    log.sees("Bartender4's chooser")
    key(Qt.Key_Escape)
    waitFor(function() { return !search.chooserOpen }, 2000, "Esc closes it")
    log.compare(ran("install").length, 0, "nothing previewed")

    log.step("install Bar: straight to Retail's preview, no chooser")
    if (mouse) {
      if (search.scrollsItself) wheelToRow(at)
      else wheelTo(rowTarget(at))
      var target = rowTarget(at)
      pointAt(target)
      log.compare(frame.cursor, at, "the pointer puts the cursor on Bar's row")
      click(child("action_install", target))
    } else {
      log.note("the cursor put on row " + at)
      frame.cursor = at
      frame.cursorActive = true
      key("i")
    }
    log.verify(!search.chooserOpen, "no chooser")
    var preview = answerChange("install", "plan-install-one-retail")
    log.verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(preview.command), ["install", "-t", "retail", "--", "gh:o/bar"], "Bar, on Retail")
    log.verify(!search.chooserOpen, "still no chooser")
    log.sees("Retail's preview")

    log.step("the sheet names Retail")
    var s = sheet()
    log.compare([s.title, child("planLead").text, s.items.length], ["Install Bar on Retail?", "This installs Bar v1 on Retail.", 0],
      "its title and lead, and no list of one")
    log.verify(!search.chooserOpen, "no chooser behind it")
    log.compare(ran("install").length, 1, "one preview, on Retail alone")
    log.compare(ran("apply").length, 0, "nothing runs before Yes")
    noCommandLine(Model.dialogText(s))
    log.sees("the plan sheet")

    log.step("Yes: installed on Retail")
    confirmSheet(mouse)
    var applied = answerChange("apply", "plan-install-one-retail-apply")
    log.compare(words(applied.command), ["apply", planOf("plan-install-one-retail")], "Retail's plan")
    settle(answers)
    // One addon on one client: the result names both (omad-sm4a4, result.changed.one).
    log.compare(resultLine(), "Installed Bar on Retail", "the result")
    log.sees("the result")
  }

  function test_j3b_find_and_install_on_the_one_client_by_keys_540() { journeyInstallOnTheOneClient(540, false) }
  function test_j3b_find_and_install_on_the_one_client_by_keys_400() { journeyInstallOnTheOneClient(400, false) }
  function test_j3b_find_and_install_on_the_one_client_by_mouse_540() { journeyInstallOnTheOneClient(540, true) }
  function test_j3b_find_and_install_on_the_one_client_by_mouse_400() { journeyInstallOnTheOneClient(400, true) }

  // ---- J3 from an addon page (omad-z5il): a dependency nothing is known for

  // An addon page's Install it of the name a TOC requires (tst_views proves its click runs
  // exactly this) previews `install`; the binary answers not_found, whose fix searches.
  // The failure card offers Search for it as the fix and its other fix as an alternative,
  // never a search command line; Search for it opens Search on that name, the box
  // holding it and the keys, and searches it at once, the card gone.
  function searchForAnUnknownName(width) {
    journal("J3 search for an unknown dependency", width, true)
    log.step("Install LibNowhere on Retail: no such addon")
    var answers = quiet("status-updates")
    begin(width, answers)
    // What a dependency's Install does with a name no source knows.
    log.note("the install asked directly: service.run(\"install\", {target: retail, ref: LibNowhere})")
    log.compare(service.run("install", { "target": "retail", "ref": "LibNowhere" }, "Install LibNowhere", []), "", "the install starts")
    answerChange("install", "install-unknown-name", 3)
    waitFor(function() { return !!service.lastError }, 2000, "the preview fails")
    log.compare([service.lastError.code, service.lastError.search, service.lastError.fixText], ["not_found", "LibNowhere", ""],
      "not_found, its search, no Fix button")
    log.sees("the failure card")

    log.step("the card offers Search for it, and its other fix as an alternative")
    var offer = child("searchForIt")
    laidOut()
    log.verify(offer.visible, "Search for it shows")
    log.compare(offer.text, "Search for it", "its words")
    // An alternative, named as one, never its command line (omad-8c50i.17).
    log.compare(child("fix_0").text, "Try another way", "an alternative, not the Fix")
    log.verify(!child("fix_0").bordered, "the alternative unbordered")
    log.verify(findChild(frame, "fix_1") === null, "the search command is no button of its own")
    log.compare(ran("search").length, 0, "nothing searched before the click")
    log.sees("the card's buttons")

    log.step("Search for it: Search on LibNowhere, searched at once")
    click(offer)
    log.tryCompare(frame, "view", "search", 5000, "Search shows")
    var field = child("searchField", frame.currentView)
    log.compare(field.text, "LibNowhere", "the box holds the name")
    waitFor(function() { return field.activeFocus }, 5000, "the box has the keys")
    waitFor(function() { return ran("search").some(function(l) { return words(l.command).indexOf("LibNowhere") !== -1 }) }, 2000,
      "the search runs")
    log.compare(ran("search").filter(function(l) { return words(l.command).indexOf("LibNowhere") !== -1 }).length, 1, "searched once")
    log.compare(service.lastError, null, "the card goes")
    log.compare(ran("install").length, 1, "only the preview ran")
    log.sees("Search on LibNowhere")
  }

  function test_j3_search_for_an_unknown_dependency_540() { searchForAnUnknownName(540) }
  function test_j3_search_for_an_unknown_dependency_400() { searchForAnUnknownName(400) }

  // ---- J3c find and install a catalog addon with a build per client (omad-8c50i.59)

  // The plan id of the binary's preview `name`.
  function planOf(name) { return JSON.parse(Fixtures.text(name)).data.plan_id }

  function journeyBuildsPerClient(width, mouse) {
    var MODERN = "wowace:bug-grabber"
    var R152 = "wowace:bug-grabber#r152"
    var WOTLK = "Wrath 3.3.5a private server"
    journal("J3c find and install a catalog addon with a build per client", width, mouse)
    log.step("open Search")
    // The binary's retail and 3.3.5a home, BugGrabber's builds read from its catalog.
    var answers = quiet("status-variants")
    answers.search = the("search-catalog-variants")
    answers.info = the("info-variants")
    answers.releases = the("info-releases-modern")
    begin(width, answers)
    if (mouse) click(child("tab_search"))
    else key("3")
    settle(answers)
    log.compare(frame.view, "search", "Search")
    log.sees("Search")

    log.step("find BugGrabber: a build of its own for each client")
    var search = searchFor("buggrabber", mouse, answers)
    var at = -1
    for (var i = 0; i < search.rows.length; i++) if (search.rows[i].name === "BugGrabber") at = i
    log.verify(at >= 0, "BugGrabber is a result")
    log.compare(search.rows[at].targets.map(function(t) { return [t.client, t.words, t.ref, t.eligible] }), [
      ["Retail", "Works on Retail", MODERN, true], [WOTLK, "Works on " + WOTLK, R152, true]],
      "works on both clients, each by its own build")
    log.sees("Search's results")

    log.step("its page: each client's line judged by its own build")
    var page = openResult("BugGrabber", mouse)
    settle(answers)
    waitFor(function() { return page.page.state === "" && page.page.clients.length === 2 }, 2000, "the read lands")
    log.compare(ran("info").map(function(l) { return words(l.command) }), [["info", "--changelog", "--", MODERN]],
      "the page's own read, by the ref it was opened with")
    var here = "Install here (i)"
    var choose = "Choose a version to install (v)"
    log.compare(page.page.clients.map(function(l) { return [l.client, l.meta, l.actions.map(function(a) { return a.tooltip })] }), [
      ["Retail", "not installed · probably works here", [here, choose]],
      [WOTLK, "not installed · probably works here", [here]]],
      "neither line not made for its client; r152 lists no versions to choose")
    var retail = child("clientLine_retail", page)
    if (mouse) pointAt(retail)
    else walkTo(0)
    log.compare(shownOn(retail), retail.narrow ? [here] : [here, choose], "Retail's buttons, the first alone where the line is narrow")
    log.sees("BugGrabber's page, Retail's line")

    log.step("nothing to choose on the 3.3.5a line")
    var wotlk = child("clientLine_wotlk", page)
    var reads = ran("info").length
    if (mouse) pointAt(wotlk)
    else walkTo(1)
    log.compare([shownOn(wotlk), findChild(wotlk, "action_versions")], [[here], null], "Install here alone, no Versions")
    if (!mouse) {
      key("v")
      waitFor(function() { return child("toastLine").text === "No versions to choose here" }, 2000, "v says why it opens nothing")
    }
    log.compare([page.versionsFor, ran("info").length], ["", reads], "nothing opened, no releases read")
    log.sees("BugGrabber's page, the 3.3.5a line")

    log.step("Versions on Retail's line: the modern build's tags")
    if (mouse && retail.narrow) {
      // At this width a cursored line shows its first button alone (AddonRow's
      // shownActions): Versions by mouse is proven at 540, and by keys at every width.
      pointAt(retail)
      log.compare(shownOn(retail), [here], "Install here alone at this width")
      log.sees("Retail's line, narrow")
    } else {
      if (mouse) {
        pointAt(retail)
        click(child("action_versions", retail))
      } else {
        walkTo(0)
        key("v")
      }
      var read = null
      waitFor(function() {
        read = runningOf("info")
        return read !== null && words(read.command).indexOf("--releases") !== -1
      }, 2000, "its releases are read")
      log.compare(words(read.command), ["info", "--releases", "--", MODERN], "the modern build's releases")
      settle(answers)
      waitFor(function() { return page.page.versions.open && page.page.versions.state === "" }, 2000, "its releases land")
      log.compare(child("versionsHeader", page).title, "Versions on Retail", "Versions open on Retail")
      var tags = JSON.parse(Fixtures.text("info-releases-modern")).data.releases.map(function(r) { return r.version })
      log.compare(page.page.versions.lines.map(function(l) { return [l.title, l.meta.split(" · ").slice(-1)[0]] }),
        tags.map(function(t) { return [t, "probably works here"] }), "each tag, judged for Retail")
      log.sees("Retail's Versions")
      if (!mouse) {
        key("v")
        waitFor(function() { return !page.page.versions.open }, 2000, "v again closes them")
        log.compare(frame.cursor, 0, "the cursor back on Retail's line")
      }
    }

    log.step("Install here on the 3.3.5a line: r152, previewed, then Cancel")
    if (mouse) {
      pointAt(wotlk)
      click(child("action_install", wotlk))
    } else {
      walkTo(1)
      key("i")
    }
    var preview = answerChange("install", "install-variants-wotlk")
    log.verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(preview.command), ["install", "-t", "wotlk", "--", R152], "r152, on the 3.3.5a client")
    var planSheet = child("planSheet")
    waitFor(function() { return planSheet.opened }, 2000, "the plan sheet asks")
    log.verify(sheet().title.indexOf("Install BugGrabber on ") === 0, "its title: " + sheet().title)
    noCommandLine(sheet().title)
    log.sees("the plan sheet")
    if (mouse) click(child("sheetCancel", planSheet))
    else {
      waitFor(function() { return planSheet.keyItem.activeFocus }, 2000, "the plan sheet has the keys")
      key(Qt.Key_Escape)
    }
    waitFor(function() { return !planSheet.opened }, 2000, "Cancel closes it")
    log.compare(ran("apply").length, 0, "nothing installed")

    log.step("back to Search")
    if (mouse) click(child("backButton"))
    else key("h")
    waitFor(function() { return frame.topPage === null }, 2000, "back on Search")
    log.compare(frame.view, "search", "Search, its results kept")
    log.sees("Search's results again")

    log.step("Install under All: Every client it works on, each its own build")
    search = frame.currentView
    if (mouse) {
      if (search.scrollsItself) wheelToRow(at)
      else wheelTo(rowTarget(at))
      var row = rowTarget(at)
      pointAt(row)
      click(child("action_install", row))
    } else {
      log.note("the cursor put on row " + at)
      frame.cursor = at
      frame.cursorActive = true
      key("i")
    }
    log.verify(search.chooserOpen, "under All, the chooser")
    log.compare(search.chooserChoices.map(function(c) { return c.words }),
      ["Every client it works on (2)", "Works on Retail", "Works on " + WOTLK], "every client first, then each")
    log.sees("the chooser")
    if (mouse) {
      laidOut()
      click(child("chooserTargets", search).itemAt(0))
    } else {
      key("j")
      key(Qt.Key_Return)
    }
    var first = answerChange("install", "install-variants-retail")
    log.compare(words(first.command), ["install", "-t", "retail", "--", MODERN], "Retail's preview: the modern build")
    var second = answerChange("install", "install-variants-wotlk")
    log.compare(words(second.command), ["install", "-t", "wotlk", "--", R152], "the 3.3.5a client's preview: r152")
    var s = sheet()
    log.verify(s.title.indexOf("Install BugGrabber on ") === 0, "one sheet: " + s.title)
    log.compare(s.items.map(function(it) { return it.header }).filter(function(h) { return h !== "" }), ["Retail", WOTLK],
      "a header for each client")
    log.compare(s.items.map(function(it) { return it.text }), ["BugGrabber v12.1.1 (new)", "BugGrabber r152 (new)"],
      "each client's own build's version")
    log.compare(ran("apply").length, 0, "nothing runs before Yes")
    log.sees("the plan sheet, both clients")

    log.step("Yes: each client's plan applied")
    confirmSheet(mouse)
    var applied = answerChange("apply", "install-variants-retail-apply")
    log.compare(words(applied.command), ["apply", planOf("install-variants-retail")], "Retail's plan")
    applied = answerChange("apply", "install-variants-wotlk-apply")
    log.compare(words(applied.command), ["apply", planOf("install-variants-wotlk")], "the 3.3.5a client's plan")
    settle(answers)
    var line = resultLine()
    log.verify(line.indexOf("Installed BugGrabber on ") === 0, "the result: " + line)
    log.sees("the result")
  }

  function test_j3c_builds_per_client_by_keys_540() { journeyBuildsPerClient(540, false) }
  function test_j3c_builds_per_client_by_keys_400() { journeyBuildsPerClient(400, false) }
  function test_j3c_builds_per_client_by_mouse_540() { journeyBuildsPerClient(540, true) }
  function test_j3c_builds_per_client_by_mouse_400() { journeyBuildsPerClient(400, true) }

  // ---- J4 undo yesterday

  function journeyUndoYesterday(width, mouse) {
    journal("J4 undo yesterday", width, mouse)
    log.step("the panel opens")
    var answers = quiet("status-updates")
    answers.history = the("history")
    begin(width, answers)
    log.sees("the panel, opened")
    log.step("History")
    if (mouse) click(child("tab_history"))
    else key("7")
    settle(answers)
    log.sees("the History view")
    var history = frame.currentView
    log.verify(history.rowCount > 0, "History lists changes")
    var at = -1
    for (var i = 0; i < history.rows.length; i++) if (history.rows[i].undo) { at = i; break }
    log.verify(at >= 0, "a change that can be undone")
    noCommandLine(history.rows[at].title)
    log.step("the change's page")
    if (mouse) click(rowTarget(at))
    else {
      log.note("the cursor put on row " + at)
      frame.cursor = at
      frame.cursorActive = true
      key(Qt.Key_Return)
    }
    log.verify(frame.topPage !== null, "the change's page opens")
    log.sees("the change's page")
    log.step("its undo, previewed in the plan sheet")
    // Ctrl+Z or the page's Undo: the undo, previewed in the plan sheet.
    var reads = ran("history").length
    if (mouse) click(child("pageUndo_0", frame.current))
    else keys("Ctrl+Z")
    var preview = answerChange("undo", "history-undo-preview")
    log.verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(preview.command).slice(0, 1), ["undo"], "the preview is an undo")
    var s = sheet()
    var planSheet = child("planSheet")
    log.sees("the plan sheet")
    noCommandLine(Model.dialogText(s))
    // What the change did, from the History the view read (omad-8c50i.65): no read more.
    log.compare(ran("history").length, reads, "the undo reads no History: the view had")
    log.compare([s.title, child("planLead", planSheet).text], ["Undo updating 2 addons?",
      "This takes Bar and Foo on Classic Era and Retail back to the versions they had before the update."], "the title and its lead")
    log.compare(s.items.map(function(i) { return [i.header, i.text] }), [["Classic Era", "Bar v2 → v1"], ["", "Foo v2 → v1"],
      ["Retail", "Bar v2 → v1"], ["", "Foo v2 → v1"]], "each client's addons and versions")
    var summary = ["Updates, automatic ones too, then pass over Bar v2 and Foo v2 until a newer release comes out, or until you choose Offer again on their rows in Updates."]
    log.compare(s.effects.map(function(e) { return e.text }), summary, "the skip note, and no folder line")
    var verb = String.fromCodePoint(0xF054C) + " Take 2 addons back"
    log.compare(child("sheetConfirm", planSheet).text, verb, "its button")
    log.compare(ran("apply").length, 0, "nothing runs before Yes")
    log.step("Details, then back")
    var launches = ProcessRegistry.launches.length
    var toggle = child("planDetailsToggle", planSheet)
    log.compare([toggle.visible, toggle.text, child("planDetails", planSheet).visible], [true, "Details", false], "Details, closed")
    if (mouse) click(toggle)
    else {
      waitFor(function() { return planSheet.keyItem.activeFocus }, 5000, "the plan sheet has the keys")
      key("d")
    }
    waitFor(function() { return child("planDetails", planSheet).visible }, 2000, "Details opens")
    var details = child("planDetails", planSheet)
    var lines = []
    for (var d = 0; d < details.children.length; d++) {
      var text = findChild(details.children[d], "planDetailText")
      if (text) lines.push(text.text)
    }
    log.compare(lines, ["Undoes the change. Redo, in History, makes it again.", "On Classic Era: its part of the change.",
      "Puts back the folder Bar as it was.", "Puts back the folder Foo as it was.", "Updates then pass over Bar v2.",
      "Updates then pass over Foo v2.", "On Retail: its part of the change.", "Puts back the folder Bar as it was.",
      "Puts back the folder Foo as it was.", "Updates then pass over Bar v2.", "Updates then pass over Foo v2."],
      "every effect the CLI names, as what the click does, each client's folders under its name (omad-8c50i.82)")
    log.compare([toggle.text, child("planLead", planSheet).text, s.effects.map(function(e) { return e.text }),
      child("sheetConfirm", planSheet).text, planSheet.selectedIndex], ["Hide details",
      "This takes Bar and Foo on Classic Era and Retail back to the versions they had before the update.", summary, verb, 0],
      "the summary and the button unchanged, the cursor on Cancel")
    log.sees("the plan sheet, Details open")
    if (mouse) click(toggle)
    else key("d")
    waitFor(function() { return !child("planDetails", planSheet).visible }, 2000, "Details closes")
    log.compare([toggle.text, frame.confirming, ProcessRegistry.launches.length], ["Details", true, launches], "closed again; nothing ran")
    log.step("Yes: the undo applied")
    confirmSheet(mouse)
    answerChange("apply", "history-undo-apply")
    resultLine()
    log.sees("the result")

    // omad-8c50i.66: History after the undo names what it undid, its page says what it did
    // to each addon and links each addon's page, and its button previews the redo.
    log.step("History lists the undo")
    answers.history = the("history-after-undo")
    settle(answers)
    if (mouse) click(child("backButton"))
    else key(Qt.Key_Escape)
    waitFor(function() { return frame.pages.length === 0 && frame.view === "history" }, 2000, "History again")
    history = frame.currentView
    var update = history.rows.filter(function(r) { return r.kind === "update" })[0]
    log.compare([history.rows[0].title, update.title, update.chips.map(function(c) { return c.text }).indexOf("undone") !== -1],
      ["Undid updating 2 addons", "Updated 2 addons", true], "the undo first, the update undone")
    log.sees("History: the undo, and the update undone")

    log.step("the undo's page")
    if (mouse) click(rowTarget(0))
    else {
      log.note("the cursor put on row 0")
      frame.cursor = 0
      frame.cursorActive = true
      key(Qt.Key_Return)
    }
    waitFor(function() { return frame.pages.length === 1 }, 2000, "the undo's page opens")
    var undoPage = frame.current
    log.compare(child("pageTitle", undoPage).text, "Undid updating 2 addons", "its title alone")
    log.verify(/ · you, in the panel$/.test(child("pageMeta", undoPage).text), "when, then by whom: " + child("pageMeta", undoPage).text)
    log.compare(undoPage.page.lines.map(function(l) { return l.text }), ["Retail", "Took Bar from v2 back to v1",
      "Took Foo from v2 back to v1", "Classic Era", "Took Bar from v2 back to v1", "Took Foo from v2 back to v1"],
      "what it did to each addon, each client's")
    log.compare([child("itemOpen_0", undoPage).visible, child("itemOpen_0", undoPage).tooltipText], [true, "Open Bar's page (Enter)"],
      "each addon's line ends in a link to its page")
    log.compare(undoPage.page.undos.map(function(u) { return u.text }), ["Redo all of it", "Redo on Retail only", "Redo on Classic Era only"],
      "its redo, all of it or one client's")
    noCommandLine(child("pageMeta", undoPage).text)
    log.sees("the undo's page")

    log.step("an addon line opens its page, and Back returns")
    if (mouse) {
      laidOut()
      click(child("itemLine_0", undoPage))
    } else {
      key("j")
      key(Qt.Key_Return)
    }
    waitFor(function() { return frame.pages.length === 2 }, 2000, "Bar's page opens")
    log.compare([frame.topPage.title, child("backButton").text], ["Bar", "History › Undid updating 2 addons"], "Bar's page, under the undo")
    log.sees("Bar's page, its trail")
    if (mouse) click(child("backButton"))
    else key("h")
    waitFor(function() { return frame.pages.length === 1 }, 2000, "back on the undo's page")
    log.compare(child("pageTitle", frame.current).text, "Undid updating 2 addons", "the undo's page again")
    log.sees("the undo's page again")

    log.step("Redo, previewed")
    var historyReads = ran("history").length
    if (mouse) click(child("pageUndo_0", frame.current))
    else keys("Ctrl+Z")
    var redo = answerChange("undo", "history-redo-preview")
    log.compare(words(redo.command), ["undo", "--run=" + frame.current.page.run.run], "the redo is the undo of the undo's run")
    var rs = sheet()
    planSheet = child("planSheet")
    log.compare(ran("history").length, historyReads, "the redo reads no History: the view had")
    log.compare([rs.title, child("planLead", planSheet).text], ["Redo updating 2 addons?",
      "This takes Bar and Foo on Classic Era and Retail back to the versions they had before the undo."], "the title and its lead")
    log.compare(rs.items.map(function(i) { return i.text }), ["Bar v1 → v2", "Foo v1 → v2", "Bar v1 → v2", "Foo v1 → v2"],
      "each addon's versions, forward again")
    log.compare(rs.effects.map(function(e) { return e.text }), ["Updates offer Bar v2 and Foo v2 again."], "what Updates do then")
    log.compare(child("sheetConfirm", planSheet).text, String.fromCodePoint(0xF054C) + " Take 2 addons back", "its button")
    noCommandLine(Model.dialogText(rs))
    log.sees("the redo's plan sheet")
    if (mouse) click(child("sheetCancel", planSheet))
    else {
      waitFor(function() { return planSheet.keyItem.activeFocus }, 5000, "the plan sheet has the keys")
      key("n")
    }
    waitFor(function() { return !frame.confirming }, 2000, "the sheet closes")
    log.compare(ran("apply").length, 1, "cancelled: only the undo was applied")
    log.sees("the undo's page, nothing redone")
  }

  function test_j4_undo_yesterday_by_keys_540() { journeyUndoYesterday(540, false) }
  function test_j4_undo_yesterday_by_keys_400() { journeyUndoYesterday(400, false) }
  function test_j4_undo_yesterday_by_mouse_540() { journeyUndoYesterday(540, true) }
  function test_j4_undo_yesterday_by_mouse_400() { journeyUndoYesterday(400, true) }

  // ---- J4b restore all settings, then undo it (omad-8c50i.57)

  // The reads of the scene whose backup the restore is from, over `status`.
  function restoreScene(status) {
    var answers = quiet(status)
    answers.backup = the("backups")
    answers.backup_detail = the("backups-detail")
    return answers
  }

  // The lines the plan sheet shows under its lead.
  function effectLines(s) {
    return s.effects.map(function(e) { return e.text })
  }

  // The lines under the open sheet's Details, opened by `d` or a click on its toggle;
  // closed again. Nothing runs, and the cursor stays on Cancel.
  function detailLines(mouse) {
    var planSheet = child("planSheet")
    var toggle = child("planDetailsToggle", planSheet)
    var details = child("planDetails", planSheet)
    var launches = ProcessRegistry.launches.length
    log.compare([toggle.visible, toggle.text, details.visible], [true, "Details", false], "Details, closed")
    if (mouse) click(toggle)
    else {
      waitFor(function() { return planSheet.keyItem.activeFocus }, 5000, "the plan sheet has the keys")
      key("d")
    }
    waitFor(function() { return details.visible }, 2000, "Details opens")
    var lines = []
    for (var i = 0; i < details.children.length; i++) {
      var text = findChild(details.children[i], "planDetailText")
      if (text) lines.push(text.text)
    }
    log.sees("the plan sheet, Details open")
    if (mouse) click(toggle)
    else key("d")
    waitFor(function() { return !details.visible }, 2000, "Details closes")
    log.compare([toggle.text, frame.confirming, planSheet.selectedIndex, ProcessRegistry.launches.length], ["Details", true, 0, launches],
      "closed again; nothing ran")
    return lines
  }

  function journeyRestoreThenUndo(width, mouse) {
    journal("J4b restore all settings, then undo it", width, mouse)
    log.step("the panel opens")
    var answers = restoreScene("restore-status")
    begin(width, answers)
    log.sees("the panel, opened")
    log.step("Backups")
    if (mouse) click(child("tab_backups"))
    else key("6")
    settle(answers)
    log.sees("the Backups view")
    var backups = frame.currentView
    var previewed = JSON.parse(Fixtures.text("restore-preview")).data
    var at = -1
    for (var i = 0; i < backups.rows.length; i++) if (backups.rows[i].id === previewed.backup.id) at = i
    log.verify(at >= 0, "the backup the restore is from is listed")
    log.step("Restore settings: all of them")
    if (mouse) {
      var row = rowTarget(at)
      wheelTo(row)
      pointAt(row)
      click(child("action_restore", row))
    } else {
      log.note("the cursor put on row " + at)
      frame.cursor = at
      frame.cursorActive = true
      key("r")
    }
    var chooser = child("chooser")
    waitFor(function() { return chooser.opened }, 2000, "the restore chooser opens")
    settle(answers)
    log.compare(chooser.choices.map(function(c) { return c.key }), ["one", "whole"], "one addon's settings, or all of them")
    log.sees("the restore chooser")
    if (mouse) click(child("restoreChoice_1", chooser))
    else {
      key("j")
      key(Qt.Key_Return)
    }
    log.step("the restore, previewed in the plan sheet")
    var preview = answerChange("backup", "restore-preview")
    log.verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(preview.command), ["backup", "restore", "-t", "retail", "--", previewed.backup.id], "the preview is the whole restore")
    var s = sheet()
    log.sees("the plan sheet")
    noCommandLine(s.title)
    // What it puts back, what else it restores, then whether today's settings are kept
    // first (this scene's drive cannot share files); the files it writes are under Details.
    log.compare([child("planLead").text].concat(effectLines(s)), [
      Model.copy("sheet.lead.restore", { "owner": "Retail's", "date": Model.dateText(previewed.backup.captured_at) }),
      Model.copy("sheet.effect.restore_scope"), Model.copy("sheet.effect.before_restore_skipped")], "the sheet's lines")
    log.compare(detailLines(mouse), ["5 files back, 2 differ now, 0 added since (moved aside)",
      Model.copy("sheet.effect.restore_scope"), Model.copy("sheet.effect.before_restore_skipped")], "and under Details")
    log.verify(Model.dialogText(s).indexOf("restart") === -1, "no line says to restart the game")
    log.compare(ran("apply").length, 0, "nothing runs before Yes")
    log.step("Yes: the restore applied")
    confirmSheet(mouse)
    var apply = answerChange("apply", "restore-apply")
    log.compare(words(apply.command), ["apply", previewed.plan_id], "the preview's plan applied")
    var restored = resultLine()
    log.compare(restored, "Restored Retail's game settings", "the result, with nothing after it")
    settle(restoreScene("restore-applied-status"))
    log.sees("the result")
    log.step("its undo, previewed in the plan sheet")
    // The result's Undo is the restore's own; Ctrl+Z is the last change's, which the
    // status read after the restore names.
    if (mouse) click(child("toastUndo"))
    else keys("Ctrl+Z")
    var undo = answerChange("undo", "restore-undo-preview")
    log.verify(undo.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(undo.command), mouse ? ["undo", JSON.parse(Fixtures.text("restore-apply")).data.result.tx]
      : ["undo", "--run", JSON.parse(Fixtures.text("restore-applied-status")).data.last_change.run], "the preview is the restore's undo")
    // The sheet waits for History, which says what the restore was (omad-8c50i.65).
    log.compare(service.confirm, null, "no sheet while History is read")
    answerChange("history", "restore-history")
    waitFor(function() { return !!service.confirm && !!service.confirm.sheet && service.confirm.sheet !== s }, 2000, "the undo's plan sheet opens")
    var u = sheet()
    log.sees("the undo's plan sheet")
    noCommandLine(Model.dialogText(u))
    log.compare([u.title, u.lead, u.confirmLabel], ["Undo restoring the settings?",
      "This puts every setting on Retail back as it was before the restore.", "Undo the restore"], "the sheet asks to undo the restore")
    log.verify(Model.dialogText(u).indexOf("restart") === -1, "no line says to restart the game")
    log.compare(ran("apply").length, 1, "the undo runs only after Yes")
    log.step("Yes: the undo applied")
    confirmSheet(mouse)
    var undone = answerChange("apply", "restore-undo-apply")
    log.compare(words(undone.command), ["apply", JSON.parse(Fixtures.text("restore-undo-preview")).data.plan_id], "the undo's plan applied")
    waitFor(function() { return child("toastLine").text !== restored }, 2000, "the undo's result takes the restore's place")
    log.compare(resultLine(), "Undid the restore on Retail", "the undo's result, with nothing after it")
    log.sees("the undo's result")
  }

  function test_j4b_restore_then_undo_by_keys_540() { journeyRestoreThenUndo(540, false) }
  function test_j4b_restore_then_undo_by_keys_400() { journeyRestoreThenUndo(400, false) }
  function test_j4b_restore_then_undo_by_mouse_540() { journeyRestoreThenUndo(540, true) }
  function test_j4b_restore_then_undo_by_mouse_400() { journeyRestoreThenUndo(400, true) }

  // ---- J14 from a backup, one addon's settings or all (omad-8c50i.62)

  // The running `backup list -v` read of `target` (the chooser's), answered with the
  // binary's fixture `name`.
  function answerDetail(target, name) {
    var launch = null
    waitFor(function() {
      launch = null
      var all = pending()
      for (var i = 0; i < all.length; i++) {
        var w = words(all[i].command)
        if (w[0] === "backup" && w[1] === "list" && w.indexOf("-v") !== -1 && w[w.indexOf("-t") + 1] === target) launch = all[i]
      }
      return launch !== null
    }, 2000, "the read of what " + target + "'s backups hold runs")
    launch.process.finish(0, Fixtures.text(name), "streamFirst")
    if (log) log.answered(words(launch.command), name, 0)
    wait(10)
    return launch
  }

  // The Backups view's row of backup `id`.
  function backupRowAt(id) {
    var rows = frame.currentView.rows
    for (var i = 0; i < rows.length; i++) if (rows[i].id === id) return i
    return -1
  }

  // `r` on Backups' row `at`, or a click on its restore button.
  function restoreFromRow(at, mouse) {
    if (mouse) {
      var row = rowTarget(at)
      wheelTo(row)
      pointAt(row)
      click(child("action_restore", row))
    } else {
      log.note("the cursor put on row " + at)
      frame.cursor = at
      frame.cursorActive = true
      key("r")
    }
  }

  function journeyFromABackup(width, mouse) {
    journal("J14 from a backup, one addon's settings or all", width, mouse)
    log.step("the panel opens")
    var answers = quiet("chooser-status")
    answers.backup = the("chooser-backups")
    begin(width, answers)
    log.sees("the panel, opened")
    log.step("Backups")
    if (mouse) click(child("tab_backups"))
    else key("6")
    settle(answers)
    var listed = JSON.parse(Fixtures.text("chooser-backups")).data.targets
    var only = listed.filter(function(t) { return t.target.id === "era" })[0].backups[0]
    var held = listed.filter(function(t) { return t.target.id === "retail" })[0].backups[0]
    var era = backupRowAt(only.id)
    var retail = backupRowAt(held.id)
    log.verify(era >= 0 && retail >= 0, "both clients' backups are listed")
    log.sees("both clients' cards, Classic Era's backup of the game's own settings")
    log.step("the game-only backup's restore")
    restoreFromRow(era, mouse)
    var chooser = child("chooser")
    waitFor(function() { return chooser.opened }, 2000, "the chooser opens on the backup")
    log.compare([chooser.choiceTexts, child("chooserEmpty", chooser).text], [[], Model.copy("restore.reading")],
      "no question before the read says what the backup holds")
    answerDetail("era", "backup-game-only-detail")
    // It holds no addon's settings: all of them is the one choice, so its preview runs.
    var whole = answerChange("backup", "restore-game-only-preview")
    log.verify(whole.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(whole.command), ["backup", "restore", "-t", "era", "--", only.id], "the preview is the whole restore")
    log.verify(!chooser.opened, "the chooser closed without asking")
    var s = sheet()
    noCommandLine(s.title)
    log.compare(s.title, Model.copy("sheet.title.restore", { "owner": "Classic Era's", "date": Model.dateText(only.captured_at) }),
      "the plan sheet names all of Classic Era's settings and the backup's date")
    log.compare([child("planLead").text].concat(effectLines(s)), [
      Model.copy("sheet.lead.restore", { "owner": "Classic Era's", "date": Model.dateText(only.captured_at) }),
      Model.copy("sheet.effect.restore_scope"), Model.copy("sheet.effect.before_restore_skipped")],
      "what it puts back, what else it restores, then that today's settings aren't kept first")
    log.sees("the whole restore's plan sheet, no chooser")
    log.step("Esc")
    var planSheet = child("planSheet")
    if (mouse) click(child("sheetCancel", planSheet))
    else {
      waitFor(function() { return planSheet.keyItem.activeFocus }, 5000, "the plan sheet has the keys")
      key(Qt.Key_Escape)
    }
    waitFor(function() { return !frame.confirming }, 2000, "the sheet closes")
    log.compare(ran("apply").length, 0, "nothing restored")
    if (!mouse) log.compare([frame.cursor, frame.cursorActive], [era, true], "the cursor still on the row")
    log.sees("Backups, the sheet closed")
    log.step("Retail's backup: one addon's settings")
    restoreFromRow(retail, mouse)
    waitFor(function() { return chooser.opened }, 2000, "the chooser opens on the backup")
    answerDetail("retail", "chooser-backups-detail")
    log.compare(chooser.choiceTexts, [Model.copy("restore.one"), Model.copy("restore.whole", { "owner": "Retail's" })],
      "one addon's settings, or all of them")
    if (mouse) click(child("restoreChoice_0", chooser))
    else key(Qt.Key_Return)
    log.compare(chooser.choiceTexts, ["Foo", "WeakAuras 5.19.2"], "its own list: Foo's folder and WeakAuras, never !BugGrabber, which it only recorded")
    log.compare(child("choiceNote", child("restoreChoice_0", chooser)).text, Model.copy("restore.folder.note"),
      "Foo is a folder omaddons doesn't manage")
    log.sees("whose settings: Foo, said to be a folder, and WeakAuras 5.19.2")
    log.step("WeakAuras, previewed")
    if (mouse) click(child("restoreChoice_1", chooser))
    else {
      key("j")
      key(Qt.Key_Return)
    }
    var addon = answerChange("backup", "chooser-addon-preview")
    log.verify(addon.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(addon.command), ["backup", "restore", "-t", "retail", "--addon=WeakAuras", "--", held.id], "the preview is WeakAuras's restore")
    var a = sheet()
    noCommandLine(Model.dialogText(a))
    log.compare(a.title, Model.copy("sheet.title.restore_addon", { "owner": "WeakAuras'", "client": "Retail", "date": Model.dateText(held.captured_at) }),
      "the plan sheet names WeakAuras's settings and the backup's date")
    var wrote = "Settings written by WeakAuras 5.19.2; installed now: 5.20.0."
    log.compare([child("planLead").text, a.items.length], [Model.copy("sheet.lead.restore_addon",
      { "owner": "WeakAuras'", "client": "Retail", "date": Model.dateText(held.captured_at) }), 0], "what it puts back")
    log.compare(effectLines(a), [wrote], "the version that wrote them")
    log.compare(detailLines(mouse), ["2 files replaced, 0 back, 0 added since (moved aside)", wrote], "its files under Details")
    log.compare(ran("apply").length, 0, "nothing runs before Yes")
    log.sees("WeakAuras's plan sheet")
    log.step("confirmed")
    confirmSheet(mouse)
    var applied = answerChange("apply", "chooser-addon-apply")
    log.compare(words(applied.command), ["apply", JSON.parse(Fixtures.text("chooser-addon-preview")).data.plan_id], "the preview's plan applied")
    log.compare(resultLine(), "Restored WeakAuras' settings on Retail", "the result, with nothing after it")
    log.sees("the result")
  }

  function test_j14_from_a_backup_by_keys_540() { journeyFromABackup(540, false) }
  function test_j14_from_a_backup_by_keys_400() { journeyFromABackup(400, false) }
  function test_j14_from_a_backup_by_mouse_540() { journeyFromABackup(540, true) }
  function test_j14_from_a_backup_by_mouse_400() { journeyFromABackup(400, true) }

  // ---- J15 one addon's settings, only where there are some (omad-8c50i.74)

  // The current view's row whose `field` is `value`, or -1.
  function rowWhere(field, value) {
    var rows = frame.currentView.rows
    for (var i = 0; i < rows.length; i++) if (rows[i][field] === value) return i
    return -1
  }

  // Whether row `at` offers Restore its settings: among all its buttons (a cursored row
  // shows its first alone at 400 px, AddonRow's shownActions).
  function offersRestore(at) {
    return rowTarget(at).actions.some(function(a) { return a.name === "restore" })
  }

  // The cursor on row `at`: `j` and `k` walked to it, or the pointer over it.
  function toRow(at, mouse) {
    if (!mouse) {
      walkTo(at)
      return rowTarget(at)
    }
    var item = rowTarget(at)
    wheelTo(item)
    pointAt(item)
    waitFor(function() { return frame.cursorActive && frame.cursor === at }, 2000, "the pointer puts the cursor on row " + at)
    return item
  }

  // Restore its settings from row `at`: its button where the row shows it, else `r`
  // (by mouse too: there is no button to click at 400 px).
  function restoreFrom(at, mouse) {
    var item = toRow(at, mouse)
    if (mouse && !item.narrow) click(child("action_restore", item))
    else key("r")
  }

  // `r` on row `at`, which offers no restore: the corner toast says `why`, and nothing
  // opens, reads or runs.
  function saysWhy(at, mouse, why) {
    var launched = ProcessRegistry.launches.length
    toRow(at, mouse)
    key("r")
    waitFor(function() { return child("toast").showing && child("toastLine").text === why }, 2000, "the toast says: " + why)
    log.compare([child("chooser").opened, ProcessRegistry.launches.length], [false, launched], "no chooser, nothing read or run")
  }

  function journeySettingsWhereThereAreSome(width, mouse) {
    journal("J15 one addon's settings, only where there are some", width, mouse)
    log.step("the panel opens")
    var answers = restoreScene("restore-status")
    answers.list = the("list-restore")
    answers.errors = the("errors-restore")
    begin(width, answers)
    var backup = JSON.parse(Fixtures.text("backups-detail")).data.targets[0].backups[0]
    log.sees("the panel, opened")

    log.step("Addons")
    if (mouse) click(child("tab_installed"))
    else key("2")
    settle(answers)
    var bug = rowWhere("name", "!BugGrabber")
    var wa = rowWhere("name", "WeakAuras")
    log.verify(bug >= 0 && wa >= 0, "both addons are listed")
    log.compare([offersRestore(bug), offersRestore(wa)], [false, true], "WeakAuras offers Restore its settings; !BugGrabber, with none anywhere, doesn't")
    if (mouse) {
      // Each row's buttons as the pointer shows them.
      var shown = [bug, wa].map(function(at) { return findChild(toRow(at, true), "action_restore") !== null })
      log.compare(shown, [false, !rowTarget(wa).narrow], "the restore button on WeakAuras' row alone (the first button alone at 400 px)")
    }
    log.sees("Addons: WeakAuras with its restore button, !BugGrabber without")

    log.step("r on BugGrabber")
    saysWhy(bug, mouse, Model.copy("restore.no_settings", { "addon": "!BugGrabber" }))
    log.sees("the toast: !BugGrabber has no saved settings yet.")

    log.step("WeakAuras: Restore its settings")
    restoreFrom(wa, mouse)
    var chooser = child("chooser")
    waitFor(function() { return chooser.opened }, 2000, "the chooser opens on WeakAuras")
    settle(answers)
    log.verify(ran("backup").some(function(l) { var w = words(l.command); return w[1] === "list" && w.indexOf("-v") !== -1 }),
      "what the backups hold is read")
    log.compare([chooser.title, chooser.choiceTexts, chooser.choice], [
      Model.copy("restore.title.owner", { "owner": "WeakAuras'", "client": "Retail" }),
      [Model.copy("restore.addon.written", { "owner": "WeakAuras'", "version": "5.19.2" }), Model.copy("restore.whole", { "owner": "Retail's" })], 0],
      "WeakAuras' settings first, with the version that wrote them")
    log.sees("the chooser on WeakAuras' settings")

    log.step("previewed")
    if (mouse) click(child("restoreChoice_0", chooser))
    else key(Qt.Key_Return)
    var preview = answerChange("backup", "restore-addon-preview")
    log.verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(preview.command), ["backup", "restore", "-t", "retail", "--addon=WeakAuras", "--", backup.id], "the preview is WeakAuras' restore")
    var s = sheet()
    noCommandLine(Model.dialogText(s))
    log.compare([s.title, s.effects.map(function(e) { return e.text })], [
      Model.copy("sheet.title.restore_addon", { "owner": "WeakAuras'", "client": "Retail", "date": Model.dateText(backup.captured_at) }),
      ["Settings written by WeakAuras 5.19.2; installed now: 5.20.0."]], "the plan sheet and the version that wrote them")
    log.sees("WeakAuras' plan sheet")

    log.step("Esc")
    var planSheet = child("planSheet")
    if (mouse) click(child("sheetCancel", planSheet))
    else {
      waitFor(function() { return planSheet.keyItem.activeFocus }, 5000, "the plan sheet has the keys")
      key(Qt.Key_Escape)
    }
    waitFor(function() { return !frame.confirming }, 2000, "the sheet closes")
    log.compare(ran("apply").length, 0, "nothing ran beyond the preview")
    log.sees("Addons, the sheet closed")

    log.step("Errors")
    if (mouse) click(child("tab_errors"))
    else key("4")
    settle(answers)
    var names = ["Bar", "Blizzard", "Foo", "WeakAuras"]
    var at = names.map(function(n) { return rowWhere("addon", n) })
    log.verify(at.every(function(i) { return i >= 0 }), "the four errors are listed: " + JSON.stringify(at))
    log.compare(at.map(offersRestore), [false, false, true, true],
      "Foo (its folder in the backup) and WeakAuras offer Restore its settings; Bar and the game's own code don't")
    if (mouse) {
      var errorsShown = at.map(function(i) { return findChild(toRow(i, true), "action_restore") !== null })
      var wide = !rowTarget(at[2]).narrow
      log.compare(errorsShown.slice(0, 3), [false, false, wide], "the restore button on Foo's row, never on Bar's or Blizzard's")
    }
    log.sees("Errors: Foo's restore button, none on Bar's or Blizzard's")

    log.step("r on Blizzard")
    saysWhy(at[1], mouse, Model.copy("restore.not_addon.blizzard"))
    log.sees("the toast: the game's own code has no addon settings")

    log.step("Foo by folder")
    restoreFrom(at[2], mouse)
    waitFor(function() { return chooser.opened }, 2000, "the chooser opens on Foo")
    settle(answers)
    log.compare([chooser.title, chooser.choiceTexts], [Model.copy("restore.title.owner", { "owner": "Foo's", "client": "Retail" }),
      [Model.copy("restore.addon", { "owner": "Foo's" }), Model.copy("restore.whole", { "owner": "Retail's" })]], "Foo's settings, or all of Retail's")
    if (mouse) click(child("restoreChoice_0", chooser))
    else key(Qt.Key_Return)
    var folder = answerChange("backup", "restore-folder-preview")
    log.compare(words(folder.command), ["backup", "restore", "-t", "retail", "--addon=folder:Foo", "--", backup.id], "Foo's folder, by folder:")
    log.compare(sheet().title, Model.copy("sheet.title.restore_addon", { "owner": "Foo's", "client": "Retail", "date": Model.dateText(backup.captured_at) }),
      "the plan sheet names Foo's settings")
    log.compare(ran("apply").length, 0, "nothing restored before Yes")
    log.sees("Foo's plan sheet")
  }

  function test_j15_settings_where_there_are_some_by_keys_540() { journeySettingsWhereThereAreSome(540, false) }
  function test_j15_settings_where_there_are_some_by_keys_400() { journeySettingsWhereThereAreSome(400, false) }
  function test_j15_settings_where_there_are_some_by_mouse_540() { journeySettingsWhereThereAreSome(540, true) }
  function test_j15_settings_where_there_are_some_by_mouse_400() { journeySettingsWhereThereAreSome(400, true) }

  // ---- J16 what History can't undo, and the backup a backup made (omad-8c50i.64)

  // History's row titled `title`, its cursor put there (keys) or the pointer over it.
  function historyRow(title, mouse) {
    var at = rowWhere("title", title)
    log.verify(at >= 0, "History lists " + title)
    toRow(at, mouse)
    return at
  }

  // Ctrl+Z where the cursor stands, which undo never reverts: the toast says `why`, and
  // no undo runs. There is no button for it: the mouse presses the key too.
  function ctrlZSays(why) {
    var undos = ran("undo").length
    keys("Ctrl+Z")
    waitFor(function() { return child("toast").showing && child("toastLine").text === why }, 2000, "the toast says: " + why)
    log.compare(ran("undo").length, undos, "no undo runs")
  }

  function journeyWhatHistoryCantUndo(width, mouse) {
    journal("J16 what History can't undo, and the backup a backup made", width, mouse)
    log.step("the panel opens")
    var answers = quiet("status-updates")
    answers.history = the("history")
    answers.backup = the("history-backups")
    answers.backup_detail = the("history-backups-detail")
    begin(width, answers)
    log.sees("the panel, opened")

    log.step("Backups")
    var lists = ran("backup").length
    if (mouse) click(child("tab_backups"))
    else key("6")
    settle(answers)
    log.verify(ran("backup").length > lists, "Backups is read")
    log.sees("Backups, the history scene's backups listed")

    log.step("History")
    if (mouse) click(child("tab_history"))
    else key("7")
    settle(answers)
    var titles = frame.currentView.rows.map(function(r) { return r.title })
    log.verify(titles.indexOf("Backed up the settings") !== -1 && titles.indexOf("Changed a setting") !== -1,
      "the backup and the setting are listed: " + JSON.stringify(titles))
    log.sees("History's rows")

    log.step("Ctrl+Z on the backup")
    var at = historyRow("Backed up the settings", mouse)
    ctrlZSays(Model.copy("history.why.backup"))
    log.sees("the toast: nothing to undo, and how to remove the backup")

    log.step("its page")
    if (mouse) click(rowTarget(at))
    else key(Qt.Key_Return)
    waitFor(function() { return frame.pages.length === 1 }, 2000, "the backup's change page opens")
    var page = frame.current
    var made = child("madeLine_0", page)
    if (mouse) pointAt(made)
    else key("j")
    log.compare([findChild(page, "why").visible, findChild(page, "pageUndo_0"), made.hasCursor],
      [false, null, true], "no sentence about undo, no Undo, the cursor on the backup it made")
    log.compare(made.Accessible.name, Model.copy("history.page.backup_made"), "the line names the backup it made")
    log.sees("the backup's change page: its link line")

    log.step("the backup it made")
    var id = page.page.made[0].id
    var details = ran("backup").filter(function(l) { return words(l.command).indexOf("-v") !== -1 }).length
    if (mouse) click(made)
    else key(Qt.Key_Return)
    waitFor(function() { return frame.pages.length === 2 }, 2000, "the backup's page opens")
    settle(answers)
    log.compare([frame.current.target, frame.current.backupId], ["retail", id], "the backup it made")
    log.compare(child("pageTitle", frame.current).text,
      Model.backupPage(service.backups, null, "retail", id, service.targets, frame.nowMs).header, "its header: the client, when, made by you")
    log.verify(ran("backup").filter(function(l) { return words(l.command).indexOf("-v") !== -1 }).length > details, "what it holds is read")
    log.sees("the backup's page")

    log.step("back to History")
    for (var back = 0; back < 2; back++) {
      if (mouse) click(child("backButton"))
      else key(Qt.Key_Escape)
    }
    waitFor(function() { return frame.pages.length === 0 && frame.view === "history" }, 2000, "History again")
    var setting = historyRow("Changed a setting", mouse)
    if (mouse) click(rowTarget(setting))
    else key(Qt.Key_Return)
    waitFor(function() { return frame.pages.length === 1 }, 2000, "the setting's change page opens")
    var why = child("why", frame.current)
    log.compare([why.visible, why.text], [true, Model.copy("history.why.config")], "where a setting is changed back")
    log.sees("the setting's change page: its why line")

    log.step("Ctrl+Z on the setting")
    ctrlZSays(Model.copy("history.why.config"))
    log.sees("the toast says the same")
  }

  function test_j16_what_history_cant_undo_by_keys_540() { journeyWhatHistoryCantUndo(540, false) }
  function test_j16_what_history_cant_undo_by_keys_400() { journeyWhatHistoryCantUndo(400, false) }
  function test_j16_what_history_cant_undo_by_mouse_540() { journeyWhatHistoryCantUndo(540, true) }
  function test_j16_what_history_cant_undo_by_mouse_400() { journeyWhatHistoryCantUndo(400, true) }

  // ---- J17 an install from a page over Search shows everywhere at once (omad-8c50i.50)

  // Every read in flight, running first then queued, lane by lane: `template:priority`.
  function readsInFlight() {
    var out = []
    var lanes = ["local", "network"]
    for (var l = 0; l < lanes.length; l++) {
      var running = service.laneNamed(lanes[l]).request
      if (running) out.push(running.template + ":" + running.priority)
      var queued = service.queues[lanes[l]] || []
      for (var q = 0; q < queued.length; q++) out.push(queued[q].template + ":" + queued[q].priority)
    }
    return out
  }

  // The page's client lines as the log records them: client, meta, the buttons' names.
  function pageLines(page) {
    return page.page.clients.map(function(l) { return [l.client, l.meta, l.actions.map(function(a) { return a.name })] })
  }

  // The page's line for client `id` (installed lines come first, so it moves).
  function pageLine(page, id) {
    return page.page.clients.filter(function(l) { return l.target === id })[0] || null
  }

  // A Search row's chips but the catalog's own mark: what it says of where it is installed.
  function installedChips(row) {
    return row.chips.map(function(c) { return c.text }).filter(function(t) { return t !== Model.copy("search.chip.catalog") })
  }

  function journeyInstallFromAPageOverSearch(width, mouse) {
    journal("J17 an install from a page over Search shows everywhere at once", width, mouse)
    log.step("Bar's page over Search: not installed on Retail")
    // The binary's Retail and Classic Era home (scene G): Bar, made for Retail alone, on
    // neither client yet.
    var answers = quiet("status-updates")
    answers.search = the("search-one-client")
    answers.list = the("page-install-list")
    answers.info = the("page-install-info")
    begin(width, answers)
    if (mouse) click(child("tab_search"))
    else key("3")
    settle(answers)
    var search = searchFor("bar", mouse, answers)
    var row = search.rows.filter(function(r) { return r.name === "Bar" })[0]
    log.verify(row !== undefined, "Bar is a result")
    log.compare([row.installed, installedChips(row)], [false, []], "no installed chip")
    log.compare(row.targets.map(function(t) { return [t.id, t.eligible] }), [["era", false], ["retail", true]], "+ offers Retail")
    var page = openResult("Bar", mouse)
    settle(answers)
    waitFor(function() { return page.page.state === "" && page.page.clients.length === 2 }, 2000, "the page's read lands")
    log.note("the page's lines: " + JSON.stringify(pageLines(page)))
    var retailAt = page.page.clients.indexOf(pageLine(page, "retail"))
    log.verify(retailAt >= 0, "a Retail line")
    var before = page.page.clients[retailAt]
    log.verify(before.meta.indexOf("not installed") === 0, "Retail's line: " + before.meta)
    log.compare(before.actions.map(function(a) { return a.name })[0], "install", "Install here first")
    log.compare(page.page.changes, [], "no change of Bar yet")
    log.sees("Bar's page, Retail not installed")

    log.step("Install here on Retail: previewed, then Yes")
    var retail = child("clientLine_retail", page)
    if (mouse) {
      pointAt(retail)
      click(child("action_install", retail))
    } else {
      walkTo(retailAt)
      key("i")
    }
    var preview = answerChange("install", "plan-install-one-retail")
    log.compare(words(preview.command), ["install", "-t", "retail", "--", "gh:o/bar"], "Bar, on Retail")
    log.compare(sheet().title, "Install Bar on Retail?", "the sheet")
    log.sees("the plan sheet")
    var launched = ProcessRegistry.launches.length
    confirmSheet(mouse)
    var applied = answerChange("apply", "plan-install-one-retail-apply")
    log.compare(words(applied.command), ["apply", planOf("plan-install-one-retail")], "Retail's plan")
    log.compare(resultLine(), "Installed Bar on Retail", "the toast")
    log.sees("the toast")

    log.step("the panel reads again what it shows, still on Bar's page over Search")
    // What the change asks for, before any of it answers: status first, then the list,
    // the Lua errors and History in the background, and the page's addon on the network.
    var asked = readsInFlight()
    log.note("in flight after the apply: " + JSON.stringify(asked))
    var pageShows = ["errors:background", "history:background", "list:background", "addon_info:background"]
    log.verify(pageShows.every(function(r) { return asked.indexOf(r) !== -1 }), "each shown read, in the background: " + asked)
    log.compare(asked.filter(function(r) { return r.indexOf("backups") === 0 }), [], "no backups: nothing shows them")
    log.compare([frame.view, frame.pages.length], ["search", 1], "no view changed")
    var after = quiet("page-install-status-after")
    after.list = the("page-install-list-after")
    after.errors = the("page-install-errors-after")
    after.history = the("page-install-history-after")
    after.info = the("page-install-info-after")
    // The page never reads "Reading about it…" while its addon is read again.
    var states = [page.page.state]
    settle(after)
    if (states.indexOf(page.page.state) === -1) states.push(page.page.state)
    var reread = ProcessRegistry.launches.slice(launched).map(function(l) { return words(l.command).join(" ") })
    log.note("launched since Yes: " + JSON.stringify(reread))
    log.verify(reread.indexOf("info --changelog -- gh:o/bar") !== -1, "the page's addon read again")
    log.compare(states, [""], "the page kept its answer")
    log.sees("the reads after the install")

    log.step("Retail's line: installed, and the install in its Changes")
    var installed = pageLine(page, "retail")
    log.note("the page's lines: " + JSON.stringify(pageLines(page)))
    log.compare(installed.meta, Model.copy("page.installed", { "version": "v1" }), "Retail's line")
    var names = installed.actions.map(function(a) { return a.name })
    log.verify(["pin", "remove", "versions"].every(function(n) { return names.indexOf(n) !== -1 }),
      "Pin, Remove and Versions (Restore its settings where the facts offer it): " + names)
    log.compare(names.indexOf("install"), -1, "no Install here")
    log.note("its Changes: " + JSON.stringify(page.page.changes.map(function(c) { return [c.title, c.state] })))
    log.compare(page.page.changes.length, 1, "one change of Bar")
    log.verify(page.page.changes[0].title.indexOf("Bar") !== -1, "the install: " + page.page.changes[0].title)
    log.sees("Bar's page, installed on Retail")

    log.step("back to Search: Bar's row installed")
    if (mouse) click(child("backButton"))
    else key(Qt.Key_Escape)
    waitFor(function() { return frame.topPage === null }, 2000, "back on Search")
    row = frame.currentView.rows.filter(function(r) { return r.name === "Bar" })[0]
    log.compare(installedChips(row), [Model.copy("search.chip.installed.on", { "clients": "Retail" })], "its installed chip")
    log.compare(row.targets.filter(function(t) { return t.eligible }).length, 0, "+ no longer offers Retail")
    log.sees("Search's results, Bar installed")

    log.step("Undo from the toast: Retail's line not installed again")
    if (mouse) click(child("toastUndo"))
    else keys("Ctrl+Z")
    var undo = answerChange("undo", "page-install-undo-preview")
    log.verify(undo.command.indexOf("--dry-run") !== -1, "a preview first")
    settle(after)
    sheet()
    log.sees("the undo's plan sheet")
    confirmSheet(mouse)
    var undone = answerChange("apply", "page-install-undo-apply")
    log.compare(words(undone.command), ["apply", planOf("page-install-undo-preview")], "the undo's plan applied")
    var afterUndo = quiet("page-install-status-after")
    afterUndo.list = the("page-install-list-undone")
    afterUndo.errors = the("page-install-errors-after")
    afterUndo.history = the("page-install-history-undone")
    afterUndo.info = the("page-install-info")
    settle(afterUndo)
    row = frame.currentView.rows.filter(function(r) { return r.name === "Bar" })[0]
    log.compare(installedChips(row), [], "no installed chip after the undo")
    page = openResult("Bar", mouse)
    settle(afterUndo)
    log.note("the page's lines: " + JSON.stringify(pageLines(page)))
    log.verify(pageLine(page, "retail").meta.indexOf("not installed") === 0, "Retail's line: " + pageLine(page, "retail").meta)
    log.note("its Changes: " + JSON.stringify(page.page.changes.map(function(c) { return [c.title, c.state] })))
    log.compare(page.page.changes.length, 2, "the install and its undo")
    log.verify(page.page.changes.some(function(c) { return c.state === "undone" }), "the install, said undone")
    log.sees("Bar's page after the undo")
  }

  function test_j17_install_from_a_page_over_search_by_keys_540() { journeyInstallFromAPageOverSearch(540, false) }
  function test_j17_install_from_a_page_over_search_by_keys_400() { journeyInstallFromAPageOverSearch(400, false) }
  function test_j17_install_from_a_page_over_search_by_mouse_540() { journeyInstallFromAPageOverSearch(540, true) }
  function test_j17_install_from_a_page_over_search_by_mouse_400() { journeyInstallFromAPageOverSearch(400, true) }

  // ---- J18 a restore the backup can't do (omad-8c50i.63)

  // A failure card whose CLI fix only reads what the panel shows nowhere (omad-8c50i.77):
  // no fix button, Copy command still there.
  function noFixButton(label) {
    var fix = findChild(frame, "fix_0")
    log.verify(fix === null || !fix.visible, label + ": no Try the fix")
    log.compare(service.lastError.fixes.filter(function(f) { return f.hidden !== true }).length, 0, label + ": no fix to run")
    log.verify(child("copyFixCommand").visible, label + ": Copy command keeps the CLI's command")
  }

  // The failure card as the player sees it: its title, and each fix button's words.
  function cardSeen() {
    waitFor(function() { return !!service.lastError && child("errorCard").visible }, 2000, "the failure card shows")
    var title = child("errorTitle").text
    noCommandLine(title)
    var fixes = service.lastError.fixes.filter(function(f) { return f.hidden !== true }).map(function(f) { return f.label })
    return [title, fixes]
  }

  // The card's way: its first button clicked (a card has no key of its own), which opens
  // `view` on `filter` and takes the card with it. Every omaddons launch it makes is the
  // view's own read, never the card's command run as is.
  function cardsWay(view, filter) {
    var before = ProcessRegistry.launches.length
    var label = service.lastError.fixes[0].label
    click(child("fix_0"))
    waitFor(function() { return frame.view === view }, 2000, "the way opens " + view)
    log.compare([frame.filter, service.lastError, child("errorCard").visible], [filter, null, false], "on " + (filter || "every client") + ", no card")
    var since = function() { return ProcessRegistry.launches.slice(before).filter(function(l) { return l.command[1] === "--json" }) }
    waitFor(function() { return since().length > 0 }, 2000, view + " is read again")
    var reads = since()
    for (var i = 0; i < reads.length; i++) {
      var w = words(reads[i].command)
      var reason = reads[i].command[reads[i].command.indexOf("--reason") + 1]
      log.verify(w[0] === "backup" && w[1] === "list" && w.indexOf("-v") === -1 && reason.indexOf(label) === -1,
        "only the view's own read: " + w.join(" ") + " (" + reason + ")")
    }
  }

  function journeyRestoreTheBackupCantDo(width, mouse) {
    journal("J18 a restore the backup can't do", width, mouse)
    log.step("Backups")
    var answers = quiet("chooser-status")
    answers.backup = the("chooser-backups")
    begin(width, answers)
    if (mouse) click(child("tab_backups"))
    else key("6")
    settle(answers)
    var held = JSON.parse(Fixtures.text("chooser-backups")).data.targets.filter(function(t) { return t.target.id === "retail" })[0].backups[0]
    var retail = backupRowAt(held.id)
    log.verify(retail >= 0, "Retail's backup is listed")
    log.sees("Backups")

    log.step("one addon's settings, from a backup pruned since it was read")
    restoreFromRow(retail, mouse)
    var chooser = child("chooser")
    waitFor(function() { return chooser.opened }, 2000, "the chooser opens on the backup")
    answerDetail("retail", "chooser-backups-detail")
    if (mouse) click(child("restoreChoice_0", chooser))
    else key(Qt.Key_Return)
    log.compare(chooser.choiceTexts, ["Foo", "WeakAuras 5.19.2"], "whose settings")
    if (mouse) click(child("restoreChoice_1", chooser))
    else {
      key("j")
      key(Qt.Key_Return)
    }
    var restore = answerChange("backup", "restore-gone", 3)
    log.compare(words(restore.command), ["backup", "restore", "-t", "retail", "--addon=WeakAuras", "--", held.id], "WeakAuras's restore, previewed")
    log.compare(cardSeen(), ["That backup is gone", ["Show Retail's backups"]], "the card's words: no Try the fix")
    log.verify(child("copyFixCommand").visible, "Copy command beside it")
    log.sees("the failure card")

    log.step("Copy command")
    var runs = ran("backup").length
    click(child("copyFixCommand"))
    var copied = ProcessRegistry.launches.filter(function(l) { return l.command[0] === "wl-copy" })
    log.compare(copied.length, 1, "one wl-copy")
    log.tryVerify(function() { return copied[0].process.stdinClosed }, 1000, "its standard input closed")
    log.compare(copied[0].process.written, "omaddons backup list -t retail", "the CLI's command on the clipboard")
    log.note("wl-copy exits 0")
    copied[0].process.exit(0)
    log.tryCompare(child("errorCopied"), "text", Model.copy("card.copied"), 1000, "Copied flashes on the card")
    log.compare(ran("backup").length, runs, "nothing runs")
    log.sees("Copied, on the card")

    log.step("Show Retail's backups")
    cardsWay("backups", "retail")
    settle(answers)
    log.sees("Retail's backups, no card")

    log.step("History: an undo of a backup")
    if (mouse) click(child("tab_history"))
    else key("7")
    settle(answers)
    // History's Ctrl+Z on a backup's row says why itself and runs nothing (omad-8c50i.64):
    // the undo the binary refuses is run directly, as an older panel would.
    var tx = /transaction (\S+)/.exec(JSON.parse(Fixtures.text("undo-a-backup")).error.message)[1]
    log.note("service.run(undo_run) of a backup's transaction, " + tx)
    log.compare(service.run("undo_run", { "run": tx }, "Undo the backup"), "", "the undo starts")
    answerChange("undo", "undo-a-backup", 3)
    log.compare(cardSeen(), ["That change can't be undone", ["Show the backups"]], "the card's words")
    log.sees("the undo's failure card")

    log.step("Show the backups")
    cardsWay("backups", "")
    settle(answers)
    log.sees("every client's backups, no card")
  }

  function test_j18_restore_the_backup_cant_do_by_keys_540() { journeyRestoreTheBackupCantDo(540, false) }
  function test_j18_restore_the_backup_cant_do_by_keys_400() { journeyRestoreTheBackupCantDo(400, false) }
  function test_j18_restore_the_backup_cant_do_by_mouse_540() { journeyRestoreTheBackupCantDo(540, true) }
  function test_j18_restore_the_backup_cant_do_by_mouse_400() { journeyRestoreTheBackupCantDo(400, true) }

  // ---- J19 a result that does not load here: its refusal, and Install anyway (omad-8c50i.71)

  function journeyInstallAnyway(width, mouse) {
    journal("J19 a result that does not load here, and Install anyway", width, mouse)
    log.step("open Search")
    // The binary's Retail and Classic Era home: Baz's catalog entry declares Classic Era,
    // but its one release is built for Retail.
    var answers = quiet("status-wrong-flavor")
    answers.search = the("search-wrong-flavor")
    begin(width, answers)
    if (mouse) click(child("tab_search"))
    else key("3")
    settle(answers)
    log.compare(frame.view, "search", "Search")
    log.sees("Search")

    log.step("find Baz: it works on Classic Era, the catalog says")
    var search = searchFor("baz", mouse, answers)
    var at = -1
    for (var i = 0; i < search.rows.length; i++) if (search.rows[i].name === "Baz") at = i
    log.verify(at >= 0, "Baz is a result")
    log.compare(search.rows[at].targets.filter(function(t) { return t.eligible }).map(function(t) { return t.client }), ["Classic Era"],
      "Classic Era alone can take it")
    log.sees("Search's results, Baz's row")

    log.step("install: refused on Classic Era")
    if (mouse) {
      if (search.scrollsItself) wheelToRow(at)
      else wheelTo(rowTarget(at))
      var row = rowTarget(at)
      pointAt(row)
      click(child("action_install", row))
    } else {
      log.note("the cursor put on row " + at)
      frame.cursor = at
      frame.cursorActive = true
      key("i")
    }
    var preview = answerChange("install", "install-wrong-flavor", 3)
    log.compare(words(preview.command), ["install", "-t", "era", "--", "gh:o/baz"], "Classic Era's preview")
    var seen = cardSeen()
    // By the row's name, not its ref's "baz" (omad-8c50i.85).
    log.compare(seen[0], "Baz has no version for Classic Era", "the card names Baz as its row did")
    log.compare(seen[1], ["Open its page", "Install anyway"], "its page, then Install anyway: never Install Baz")
    log.compare(child("errorSentence").text, "Its newest version is built for other versions of the game.", "why")
    log.sees("the refusal's card")

    log.step("Install anyway: previewed, and the sheet says it may not load")
    // A card has no key of its own: its buttons are clicked by keys too.
    click(child("fix_1"))
    var anyway = answerChange("install", "any-flavor-preview")
    log.compare(words(anyway.command), ["install", "gh:o/baz", "-t", "era", "--any-flavor"], "the CLI's own alternative, previewed")
    log.verify(anyway.command.indexOf("--dry-run") !== -1, "a preview first")
    var s = sheet()
    log.compare([s.title, child("planLead").text], ["Install Baz on Classic Era?", "This installs Baz v1 on Classic Era."], "its title and lead")
    log.compare(s.effects.filter(function(e) { return e.kind === "any_flavor" }).map(function(e) { return [e.severity, e.text] }),
      [["urgent", "Not made for Classic Era: it may not load."]], "the red line")
    noCommandLine(Model.dialogText(s))
    log.compare(ran("apply").length, 0, "nothing runs before Yes")
    log.sees("the plan sheet")

    log.step("Yes: installed anyway")
    confirmSheet(mouse)
    var applied = answerChange("apply", "any-flavor-apply")
    log.compare(words(applied.command), ["apply", planOf("any-flavor-preview")], "the preview's plan")
    settle(answers)
    var result = resultLine()
    log.verify(result.indexOf("Installed ") === 0, "the result: " + result)
    log.sees("the result")
  }

  function test_j19_install_anyway_by_keys_540() { journeyInstallAnyway(540, false) }
  function test_j19_install_anyway_by_keys_400() { journeyInstallAnyway(400, false) }
  function test_j19_install_anyway_by_mouse_540() { journeyInstallAnyway(540, true) }
  function test_j19_install_anyway_by_mouse_400() { journeyInstallAnyway(400, true) }

  // ---- J20 add a client by browsing to its folder (omad-8c50i.70)

  // The desktop's folder chooser runs so far, oldest first.
  function pickers() {
    return ProcessRegistry.launches.filter(function(l) { return l.command[0] === "omarchy-file-select" })
  }

  // Browse pressed on the add row: a click on it, or Ctrl+O in its box.
  function browseFolder(settings, mouse) {
    if (mouse) click(child("settingBrowse", child("setting_add", settings)))
    else {
      addBox(settings)
      keys("Ctrl+O")
    }
  }

  function journeyAddClientByBrowsing(width, mouse) {
    journal("J20 add a client by browsing to its folder", width, mouse)
    log.step("Add a client by its folder: Browse after Add")
    var answers = quiet("status-before-add")
    answers.config = the("config")
    begin(width, answers)
    // The bar's panel on this shell can step aside for a window of the desktop's own.
    log.note("the shell's panel can step aside (the kit's yielding)")
    frame.shellYields = true
    var settings = openSettings(mouse, answers)
    pressSetting(settings, "add", mouse)
    var row = child("setting_add", settings)
    var field = addBox(settings)
    var add = child("settingSave", row)
    var browse = child("settingBrowse", row)
    log.verify(browse.visible, "Browse is offered")
    log.compare([browse.text, browse.Accessible.name], ["Browse", "Choose the folder in a window"], "its words")
    log.compare(child("referenceNote", settings).text, "Enter to add · Ctrl+O to browse · Esc closes the box", "the foot line names its key")
    waitFor(function() { return inSettingsView(settings, row) }, 2000, "the row in view, its box with it")
    laidOut()
    log.compare(browse.y, add.y, "on Add's line")
    log.verify(browse.x >= add.x + add.width, "after Add")
    log.verify(browse.mapToItem(row, browse.width, 0).x <= row.width + 1, "inside the row")
    log.verify(field.width >= Style.space(160) || field.parent.stacked, "a box still wide enough to type in, or the buttons under it")
    log.sees("Browse beside Add")

    log.step("Browse: the folder window opens, the row waits")
    browseFolder(settings, mouse)
    waitFor(function() { return pickers().length === 1 }, 2000, "the folder window runs")
    log.compare(pickers()[0].command, ["omarchy-file-select", "--directory", "--title", "Choose the game's folder"],
      "the desktop's folder chooser, titled in the panel's words")
    log.compare(service.pickingFolder, true, "the panel steps aside while it is open")
    waitFor(function() { return underAddBox(settings)[1] === "Waiting for the folder window…" }, 2000, "the row waits")
    log.compare(ran("targets").length, 0, "nothing ran")
    log.sees("the row waiting on the folder window")

    log.step("the window closed with no folder: the box as it was")
    log.note("omarchy-file-select exits 1")
    pickers()[0].process.finish(1, "")
    waitFor(function() { return service.pickingFolder === false }, 2000, "the panel takes the keys again")
    waitFor(function() { return underAddBox(settings)[1] === "" }, 2000, "no line")
    log.compare([settings.editing, child("settingEdit", row).text], ["add", ""], "the box stays, as it was")
    log.compare(ran("targets").length, 0, "nothing ran")
    log.sees("the box as it was")

    log.step("Browse again: the private server's folder, added")
    browseFolder(settings, mouse)
    waitFor(function() { return pickers().length === 2 }, 2000, "the folder window runs again")
    var picked = Quickshell.env("HOME") + "/pserver"
    log.note("omarchy-file-select prints the home's pserver and exits 0")
    pickers()[1].process.finish(0, picked + "\n")
    waitFor(function() { return underAddBox(settings)[1] === "Adding…" }, 2000, "the row says it is adding")
    log.compare(child("settingEdit", row).text, picked, "the folder picked, in the box")
    var before = ProcessRegistry.launches.length
    var added = answerChange("targets", "targets-add-beside")
    log.compare(words(added.command), ["targets", "add", "--", picked], "the folder picked, added as a typed one")
    answers.status = answers.status_full = the("status-added-beside")
    settle(answers)
    waitFor(function() { return settings.editing === "" && findChild(settings, "settingEdit") === null }, 2000, "the box closes")
    waitFor(function() { return underAddBox(settings)[1] === "Added Wrath 3.3.5a private server" }, 2000, "the row says what was added")
    log.verify(ProcessRegistry.launches.slice(before).some(function(l) {
      var w = words(l.command)
      return w[0] === "status" && w.indexOf("--cached") === -1
    }), "the add is followed by a scan")
    var clients = settings.rows.filter(function(r) { return r.section === "clients" && r.kind === "name" })
    log.compare(clients.map(function(r) { return r.label }).sort(), ["Retail", "Wrath 3.3.5a private server"], "the new client's name row")
    log.compare(settings.rows[settings.choice].key, "add", "the cursor stays on Add a client by its folder")
    log.compare(pickers().length, 2, "no window but the two asked for")
    log.sees("the client added")
  }

  function test_j20_add_a_client_by_browsing_by_keys_540() { journeyAddClientByBrowsing(540, false) }
  function test_j20_add_a_client_by_browsing_by_keys_400() { journeyAddClientByBrowsing(400, false) }
  function test_j20_add_a_client_by_browsing_by_mouse_540() { journeyAddClientByBrowsing(540, true) }
  function test_j20_add_a_client_by_browsing_by_mouse_400() { journeyAddClientByBrowsing(400, true) }

  // ---- J6 an undone update stays away (RG-36)

  function journeyUndoneUpdateStaysAway(width, mouse) {
    journal("J6 an undone update stays away", width, mouse)
    log.step("the panel opens: automatic updates took Foo v2")
    var updated = quiet("skip-updated-status")
    updated.list = the("skip-updated-list")
    updated.history = the("skip-history")
    begin(width, updated)
    service.applySettings({ "autoUpdate": "On" })
    log.compare(Model.setting(service.settings, "autoUpdate"), Model.SWITCH_ON, "automatic updates are on")
    log.sees("the panel, opened")
    log.step("History: the update's page")
    if (mouse) click(child("tab_history"))
    else key("7")
    settle(updated)
    var history = frame.currentView
    var at = -1
    for (var i = 0; i < history.rows.length; i++) if (history.rows[i].undo) { at = i; break }
    log.verify(at >= 0, "the update can be undone")
    if (mouse) click(rowTarget(at))
    else {
      log.note("the cursor put on row " + at)
      frame.cursor = at
      frame.cursorActive = true
      key(Qt.Key_Return)
    }
    log.verify(frame.topPage !== null, "the change's page opens")
    log.sees("the change's page")
    // omad-8c50i.65: the sheet says what the undo does, the skip it marks included, which
    // the rest of the journey proves true.
    log.step("its undo, previewed in the plan sheet")
    if (mouse) click(child("pageUndo_0", frame.current))
    else keys("Ctrl+Z")
    answerChange("undo", "skip-undo-preview")
    var u = sheet()
    var planSheet = child("planSheet")
    log.sees("the undo's plan sheet")
    noCommandLine(Model.dialogText(u))
    log.compare([u.title, child("planLead", planSheet).text, u.effects.map(function(e) { return e.text }),
      child("sheetConfirm", planSheet).text], ["Undo updating Foo?", "This takes Foo on Retail from v2 back to v1.",
      ["Updates, automatic ones too, then pass over Foo v2 until a newer release comes out, or until you choose Offer again on its row in Updates."],
      String.fromCodePoint(0xF054C) + " Take Foo back to v1"], "what the undo does, and what updates then pass over")
    log.step("Yes: the undo applied")
    confirmSheet(mouse)
    answerChange("apply", "skip-undo-apply")
    log.verify(resultLine() !== "", "the undo's result")
    var undone = quiet("skip-undone-status")
    undone.list = the("skip-undone-list")
    undone.history = the("skip-history")
    settle(undone)
    log.sees("the undo's result")
    // The next background check: no update is waiting, so the automatic update starts
    // nothing (gap 2 fixed on the widget's own path).
    log.step("the next automatic check: no update starts")
    var updatesBefore = ran("update").length
    service.request({ "resource": "check", "template": "check", "lane": "network", "priority": "background",
      "label": "Automatic update check" })
    answerChange("outdated", "skip-undone-check")
    settle(undone)
    log.compare(ran("update").length, updatesBefore, "no automatic update")
    log.compare([service.autoUpdateStage, service.confirm], ["", null], "nothing staged, no sheet")
    log.step("Updates: Foo v2, passed over")
    if (mouse) click(child("tab_updates"))
    else key("1")
    settle(undone)
    var updates = frame.currentView
    log.compare(updates.rows.map(function(r) { return [r.name, r.kind] }), [["Foo", "skipped"]], "Foo's row, skipped")
    log.compare(updates.rows[0].meta, Model.copy("updates.meta.skipped", { "latest": "v2", "version": "v1" }), "its words")
    noCommandLine(updates.rows[0].meta)
    log.sees("the Updates view")
    log.step("Offer again, previewed in the plan sheet")
    var appliedBefore = ran("apply").length
    if (mouse) {
      var target = rowTarget(0)
      pointAt(target)
      click(child("action_skip", target))
    } else {
      log.note("the cursor put on row 0")
      frame.cursor = 0
      frame.cursorActive = true
      key("S")
    }
    var preview = answerChange("unskip", "skip-unskip-preview")
    log.verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(preview.command).slice(0, 2), ["unskip", "--release=gh:o/foo@v2"], "the preview offers v2 again")
    var s = sheet()
    log.compare(s.title, Model.copy("sheet.title.unskip.one", { "addon": "Foo", "client": Model.sheetClient(service.targets, "retail", "") }),
      "the sheet asks to offer it again")
    log.compare(ran("apply").length, appliedBefore, "nothing runs before Yes")
    log.sees("the plan sheet")
    log.step("Yes: Foo v2 offered again")
    confirmSheet(mouse)
    answerChange("apply", "skip-unskip-apply")
    log.verify(resultLine() !== "", "a result")
    var offered = quiet("skip-offered-status")
    offered.list = the("skip-offered-list")
    settle(offered)
    // An update row again, with its Update.
    log.compare(frame.currentView.rows.map(function(r) { return [r.name, r.kind] }), [["Foo", "update"]], "an update row again")
    log.sees("the Updates view, Foo's update back")
  }

  function test_j6_an_undone_update_stays_away_by_keys_540() { journeyUndoneUpdateStaysAway(540, false) }
  function test_j6_an_undone_update_stays_away_by_keys_400() { journeyUndoneUpdateStaysAway(400, false) }
  function test_j6_an_undone_update_stays_away_by_mouse_540() { journeyUndoneUpdateStaysAway(540, true) }
  function test_j6_an_undone_update_stays_away_by_mouse_400() { journeyUndoneUpdateStaysAway(400, true) }

  // ---- J7 an update broke something (RG-65)

  // The reads of one state of J7's scene: `status`, `errors` and `list`.
  function rollbackReads(name) {
    var answers = quiet(name + "-status")
    answers.errors = the(name + "-errors")
    answers.list = the(name + "-list")
    return answers
  }

  function journeyUpdateBrokeSomething(width, mouse) {
    journal("J7 an update broke something", width, mouse)
    log.step("the bar asks for attention: new Lua errors since Foo's update")
    var broken = rollbackReads("rollback")
    begin(width, broken)
    log.compare([service.bar.state, service.bar.mark], ["attention", "attention"], "the bar's state and mark")
    log.sees("the panel, opened")

    log.step("Errors: Foo's row says it came after an update")
    if (mouse) click(child("tab_errors"))
    else key("4")
    settle(broken)
    var errors = frame.currentView
    log.compare(errors.rows[0].addon, "Foo", "Foo's row first")
    log.verify(errors.rows[0].chips.map(function(c) { return c.text }).indexOf(Model.copy("errors.tag.update")) !== -1,
      "the row's tag: " + JSON.stringify(errors.rows[0].chips))
    log.sees("Errors")

    log.step("the error's page: what changed before it, and Go back")
    if (mouse) click(rowTarget(0))
    else {
      key("j")
      key("k")
      key(Qt.Key_Return)
    }
    log.verify(frame.topPage !== null, "the error page opens")
    var page = frame.current
    // The section: what changed before this error, how strongly, and its way back.
    var list = child("errors", page)
    var section = null
    for (var i = 0; i < list.count && !section; i++) {
      var candidate = findChild(list.itemAt(i), "change")
      if (candidate && candidate.visible) section = candidate
    }
    log.verify(section !== null, "a linked error's section")
    log.compare(child("changeHeading", section).text, Model.copy("errors.change.heading"), "its heading")
    log.compare(child("changeWord", section).text, Model.copy("errors.confidence.high"), "how strongly")
    noCommandLine(child("changeLine", section).text)
    var goBack = child("changeButtons", section).itemAt(0)
    log.compare(goBack.text, Model.copy("errors.change.action.rollback"), "its way back")
    log.sees("the error's page")

    log.step("Go back: previewed, then the plan sheet")
    // Go back: the envelope's own argv, previewed, and the plan sheet in its words.
    var appliedBefore = ran("apply").length
    if (mouse) {
      wheelTo(goBack)
      click(goBack)
    } else key(Qt.Key_Return)
    var offered = JSON.parse(Fixtures.text("rollback-errors")).data.targets[0].addons[0].errors
      .filter(function(e) { return e.after_change && e.after_change.commands.length > 0 })[0].after_change.commands[0]
    var preview = answerChange("skip", "rollback-preview")
    log.verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(preview.command), offered.argv.slice(1), "the envelope's own argv")
    var s = sheet()
    log.compare(s.title, Model.copy("sheet.title.rollback.one", { "addon": "Foo", "client": Model.sheetClient(service.targets, "retail", "") }),
      "the sheet's title")
    log.compare(s.confirmLabel, Model.copy("sheet.confirm.rollback.one"), "its Yes")
    noCommandLine(s.title)
    log.compare(ran("apply").length, appliedBefore, "nothing runs before Yes")
    log.sees("the plan sheet")

    log.step("Yes: Foo back at v1")
    confirmSheet(mouse)
    answerChange("apply", "rollback-apply")
    log.note("the result: " + resultLine())
    var skipped = rollbackReads("rollback-skipped")
    settle(skipped)
    log.sees("the result")

    log.step("Updates: Foo's v2 skipped, with Offer again")
    if (frame.topPage !== null) {
      if (mouse) click(child("backButton"))
      else key(Qt.Key_Escape)
    }
    if (mouse) click(child("tab_updates"))
    else key("1")
    settle(skipped)
    var updates = frame.currentView
    log.compare(updates.rows.map(function(r) { return [r.name, r.kind] }), [["Foo", "skipped"]], "Foo's row, skipped")
    log.compare(updates.rows[0].meta, Model.copy("updates.meta.skipped", { "latest": "v2", "version": "v1" }), "its line")
    log.sees("Updates")

    log.step("Offer again: Foo's update is an update row again")
    // Offer again: previewed, confirmed, applied; Foo's update is offered again.
    if (mouse) {
      var target = rowTarget(0)
      pointAt(target)
      click(child("action_skip", target))
    } else {
      log.note("the cursor put on row 0")
      frame.cursor = 0
      frame.cursorActive = true
      key("S")
    }
    var unskip = answerChange("unskip", "rollback-unskip-preview")
    log.compare(words(unskip.command).slice(0, 2), ["unskip", "--release=gh:o/foo@v2"], "unskip, its release")
    log.compare(sheet().title,
      Model.copy("sheet.title.unskip.one", { "addon": "Foo", "client": Model.sheetClient(service.targets, "retail", "") }), "the sheet's title")
    confirmSheet(mouse)
    answerChange("apply", "rollback-unskip-apply")
    log.note("the result: " + resultLine())
    settle(rollbackReads("rollback-offered"))
    log.compare(frame.currentView.rows.map(function(r) { return [r.name, r.kind] }), [["Foo", "update"]], "Foo's update row")
    log.sees("Updates, Foo offered again")
  }

  function test_j7_an_update_broke_something_by_keys_540() { journeyUpdateBrokeSomething(540, false) }
  function test_j7_an_update_broke_something_by_keys_400() { journeyUpdateBrokeSomething(400, false) }
  function test_j7_an_update_broke_something_by_mouse_540() { journeyUpdateBrokeSomething(540, true) }
  function test_j7_an_update_broke_something_by_mouse_400() { journeyUpdateBrokeSomething(400, true) }

  // ---- J5 the first run

  function welcome() {
    var item = frame.currentView
    if (!item) return null
    var notices = findChild(item, "stateNotices")
    if (!notices || !notices.visible) return null
    var card = findChild(item, "stateNotice")
    return card && card.visible && card.title === Model.copy("welcome.title") ? card : null
  }

  // A card's button by its words: clicked where it shows by mouse, its signal by keys.
  function press(card, text, mouse) {
    var buttons = card.buttons
    for (var i = 0; i < buttons.length; i++) {
      if (buttons[i].text === text) {
        var button = findChild(card, "noticeButton_" + i)
        if (mouse) click(button)
        else {
          if (log) log.input("signal", "noticeButton_" + i, "clicked")
          button.clicked()
        }
        return
      }
    }
    fail("no button " + text + " on the card")
  }

  function journeyFirstRun(width, mouse) {
    journal("J5 the first run", width, mouse)
    log.step("the panel opens on no client: the welcome card")
    begin(width, quiet("status-none"))
    var card = welcome()
    log.verify(card !== null, "the welcome card")
    noCommandLine(card.detail)
    log.sees("the welcome card")
    // omad-8c50i.48: with no client the bar says so, first, and is named by it.
    log.step("no WoW yet: the bar")
    var empty = barSeen("the bar")
    log.compare(empty.state, "empty", "the bar's state")
    log.compare(empty.headline, "No World of Warcraft here yet", "its headline")
    log.compare(empty.tooltip[0], empty.headline, "the first line")
    log.compare(Model.barAccessibleName(empty), "WoW addons: No World of Warcraft here yet", "the button's name")
    log.step("Add a client folder")
    press(card, "Add a client folder", mouse)
    var page = frame.current
    var field = child("pathField", page)
    waitFor(function() { return field.activeFocus }, 2000, "the folder's box has the keys")
    log.sees("the page to add a client")
    // A file manager's copied location of a folder with no client (omad-8c50i.55): the
    // folder it names is tried, the failure card says there is no client in it, and the
    // page's note stops saying "Adding…" when that add ends.
    log.step("a folder with no client: the failure card")
    type(field, "file:///srv/empty%20folder")
    if (mouse) click(child("addClient", page))
    else key(Qt.Key_Return)
    log.compare(child("addClientNote", page).text, "Adding…", "the page says it is adding")
    var refused = answerChange("targets", "targets-add-none", 3)
    log.compare(words(refused.command), ["targets", "add", "--", "/srv/empty folder"], "the folder it names, tried")
    settle(quiet("status-none"))
    log.compare(child("errorTitle").text, "No game client in that folder", "the failure card's title")
    log.verify(child("errorCard").visible, "the failure card shows over the page")
    noFixButton("the card")
    log.compare(child("addClientNote", page).text, "", "the note no longer says Adding…")
    log.verify(frame.topPage !== null, "still on the page")
    log.sees("the failure card over the page")
    log.step("~/pserver: added")
    type(field, "~/pserver")
    if (mouse) click(child("addClient", page))
    else key(Qt.Key_Return)
    var added = answerChange("targets", "targets-add")
    log.compare(words(added.command), ["targets", "add", "--", Quickshell.env("HOME") + "/pserver"], "the add, at the home")
    log.compare(resultLine(), "Added Wrath 3.3.5a private server", "the result")
    settle(quiet("status-added"))
    waitFor(function() { return frame.topPage === null }, 1000, "the page goes back once the client is here")
    log.sees("the client added")
    // omad-8c50i.48: a client added, nothing managed: nothing to count, so no headline;
    // the line before the hints says no addon is managed yet, or when updates were checked.
    log.step("a client added, nothing managed: the bar")
    var unmanaged = barQuiet("status-added")
    var beforeHints = unmanaged.tooltip[unmanaged.tooltip.length - 2]
    log.verify(beforeHints === "No addons yet" || /^Updates checked /.test(beforeHints), "before the hints: " + beforeHints)
    // Its folders taken over, over the binary's take-over scene: no card above the views
    // offers it (omad-8c50i.38). Updates' sentence leads to Issues, its cursor on the
    // take-over's row (omad-8c50i.39), and that row's Take over previews it. Its two
    // buttons name their keys in their tooltips and descriptions, with no key cap beside
    // either (omad-8c50i.46).
    log.step("the take-over sentence names its keys in tooltips")
    var adoptable = quiet("status-adoptable")
    adoptable.list = the("list-adoptable")
    log.note("the service reads again: the client's folders, none managed")
    service.refresh()
    settle(adoptable)
    log.compare(findChild(frame, "onboardingCard"), null, "no first-run card")
    log.note("the view shown: updates")
    frame.showView("updates")
    settle(adoptable)
    var launched = ProcessRegistry.launches.length
    var empty = child("stateEmpty", frame.currentView)
    log.compare([frame.view, empty.visible], ["updates", true], "Updates' empty state")
    log.verify(/^No addons managed on Retail yet\./.test(empty.sentence), "the take-over sentence: " + empty.sentence)
    var see = child("emptyAction", empty)
    var notNow = child("emptySecond", empty)
    log.compare([see.text, see.tooltipText, see.Accessible.description],
      ["See what can be taken over", "See what can be taken over (Enter)", "See what can be taken over (Enter)"], "See what can be taken over")
    log.compare([notNow.text, notNow.tooltipText, notNow.Accessible.description], ["Not now", "Not now (n)", "Not now (n)"], "Not now")
    log.compare(findChild(empty, "keyText"), null, "no key cap beside either")
    log.compare(ProcessRegistry.launches.length, launched, "looking runs nothing")
    log.sees("Updates, nothing managed")
    log.step("Updates leads to Issues")
    if (mouse) click(see)
    else key(Qt.Key_Return)
    log.compare(frame.view, "issues", "Issues")
    settle(adoptable)
    log.sees("Issues")
    // omad-8c50i.47: no mark before a row's words; the take-over's sentence at the inset.
    log.step("Issues' take-over row, no mark")
    var issues = frame.currentView
    var offers = issues.rows.filter(function(r) { return !!r.go && r.go.kind === "adopt" })
    log.compare(offers.map(function(r) { return r.target }), ["retail"], "Retail's take-over")
    log.compare([frame.cursorActive, frame.cursor], [true, offers[0].index], "the cursor on it")
    for (var r = 0; r < issues.rows.length; r++) {
      log.note("row " + r + ": " + [issues.rows[r].severityWord || "(no severity)", issues.rows[r].title].join(" | "))
    }
    log.note("the cursor: " + frame.cursor)
    laidOut()
    var offerRow = child("issueRow_" + offers[0].index, issues)
    log.compare(findChild(offerRow, "glyph"), null, "no mark on the take-over row")
    log.compare(child("headline", offerRow).mapToItem(offerRow, 0, 0).x, Style.spacing.rowPaddingX, "its sentence at the row's inset")
    log.sees("Issues' take-over row")
    log.step("Take over: previewed, then applied")
    if (mouse) {
      var fix = child("issueButton_fix", offerRow)
      log.compare(fix.text, "Take over Retail's addons", "the row's button")
      click(fix)
    } else {
      key(Qt.Key_Return)
    }
    answerChange("adopt", "adopt-preview")
    log.compare(sheet().title, "Take over 2 addons on Retail?", "the plan sheet's title")
    log.sees("the take-over's plan sheet")
    confirmSheet(mouse)
    answerChange("apply", "adopt-apply")
    noCommandLine(resultLine())
    log.sees("the result")
    // A client that records no Lua errors yet: BugGrabber offered in the Errors view's
    // section for it, never by a card above the views (omad-8c50i.20), previewed first.
    log.step("Errors: Classic Era's section offers BugGrabber")
    var errors = quiet("status-errors")
    errors.errors = the("errors")
    log.note("the service reads again: a client that records no Lua errors")
    service.refresh()
    settle(errors)
    log.note("the view shown: errors")
    frame.showView("errors")
    settle(errors)
    // Its Lua errors read again, as a doorbell would have it: Classic Era records none.
    log.note("the errors read again, as a doorbell would have it")
    service.readAgain("errors")
    settle(errors)
    var capture = null
    waitFor(function() {
      var section = findChild(frame.currentView, "errorSection_era")
      capture = section ? findChild(section, "captureCard") : null
      return capture !== null && capture.visible
    }, 2000, "Classic Era's section offers BugGrabber")
    log.compare(capture.title, "Lua errors aren't recorded on Classic Era: install BugGrabber to record them.", "its card")
    log.compare(findChild(frame, "onboardingCard"), null, "no card above the views offers it")
    log.sees("Errors, BugGrabber offered")
    log.step("Install BugGrabber: previewed")
    press(capture, "Install BugGrabber", mouse)
    var install = null
    waitFor(function() { install = runningOf("install"); return install !== null }, 2000, "the install's preview runs")
    log.compare(words(install.command), ["install", "buggrabber", "-t", "era"], "BugGrabber on Classic Era")
    log.verify(install.command.indexOf("--dry-run") !== -1, "a preview, never the install itself")
    log.sees("the install, previewed")
  }

  function test_j5_the_first_run_540() { journeyFirstRun(540, false) }
  function test_j5_the_first_run_400() { journeyFirstRun(400, false) }
  function test_j5_the_first_run_by_mouse_540() { journeyFirstRun(540, true) }
  function test_j5_the_first_run_by_mouse_400() { journeyFirstRun(400, true) }

  // ---- J8 edit config.toml, then read an addon's page in the browser (omad-8c50i.45)

  // `config` as the binary answered it, its config.toml at the player's home.
  function configAtHome() {
    var envelope = JSON.parse(Fixtures.text("config"))
    envelope.data.path = Quickshell.env("HOME") + "/.config/omaddons/config.toml"
    return { "text": JSON.stringify(envelope), "name": "config, its file at the home" }
  }

  // Settings opened, by `,` or its button; the cursor (or the wheel) on "Open config.toml",
  // then Enter or a click on it.
  function openConfigToml(mouse, answers) {
    if (mouse) click(child("settingsButton"))
    else key(",")
    settle(answers)
    var settings = child("settings")
    waitFor(function() { return settings.opened }, 2000, "the settings sheet opens")
    log.compare(child("sheetTitle", settings).text, "Settings", "the sheet's title")
    var at = -1
    for (var i = 0; i < settings.rows.length; i++) if (settings.rows[i].key === "other:config") at = i
    log.verify(at >= 0, "the sheet has Open config.toml")
    var row = child("setting_other:config", settings)
    if (mouse) {
      wheelTo(row, child("sheetBody", settings))
      click(row)
    } else {
      waitFor(function() { return child("sheetKeys", settings).activeFocus }, 2000, "the sheet has the keys")
      for (var presses = 0; settings.choice !== at && presses < settings.rows.length; presses++) key("j")
      log.compare(settings.choice, at, "the cursor on Open config.toml")
      key(Qt.Key_Return)
    }
    return settings
  }

  // The editor launches of the journey: Omarchy's launcher, in a process of its own.
  function editorRuns() {
    return ProcessRegistry.launches.filter(function(l) { return l.command[0] === "omarchy-launch-editor" })
  }

  function reopen(answers) {
    frame.opened = true
    service.setPanelOpen("journeys", true)
    settle(answers)
    frame.focusItem.forceActiveFocus()
    waitFor(function() { return frame.focusItem.activeFocus }, 5000, "the panel has the keys")
  }

  function journeyEditConfigThenBrowse(width, mouse) {
    journal("J8 edit config.toml, then read an addon's page in the browser", width, mouse)
    log.step("the panel opens on Updates")
    var answers = quiet("status-updates")
    answers.list = the("plan-list-after")
    answers.config = configAtHome()
    answers.info = the("changelog")
    begin(width, answers)
    // As BarWidget does: the frame's close request closes the panel.
    var closed = 0
    frame.closeRequested.connect(function() {
      closed++
      frame.opened = false
      service.setPanelOpen("journeys", false)
    })
    if (mouse) click(child("tab_updates"))
    else key("1")
    settle(answers)
    log.compare([frame.view, frame.settingsOpen], ["updates", false], "Updates, no sheet open")
    log.sees("the Updates view")

    log.step("Settings: Open config.toml")
    openConfigToml(mouse, answers)
    waitFor(function() { return closed === 1 }, 2000, "the panel closes once the editor's launcher started")
    var path = Quickshell.env("HOME") + "/.config/omaddons/config.toml"
    log.compare(editorRuns().map(function(l) { return l.command }), [["omarchy-launch-editor", path]], "one launch of the editor")
    log.compare([closed, frame.opened], [1, false], "closed once")

    log.step("the panel reopens on its view")
    reopen(answers)
    log.compare([frame.view, frame.settingsOpen], ["updates", false], "Updates, not Settings")
    log.sees("the panel, reopened")

    log.step("the editor's launcher missing: the panel stays to say so")
    ProcessRegistry.missingPrograms = ["omarchy-launch-editor"]
    ignoreWarning(/^omaddons: the editor launcher didn't start: omarchy-launch-editor /)
    var settings = openConfigToml(mouse, answers)
    // In the row's outcome line, until the sheet closes (omad-8c50i.54).
    var said = child("settingOutcome", child("setting_other:config", settings))
    waitFor(function() { return said.visible && said.text === "Couldn't open config.toml (omarchy-launch-editor is missing)" }, 2000,
      "the row says the launcher is missing")
    log.sees("the settings sheet, the launcher missing")
    log.compare([closed, frame.opened, frame.settingsOpen], [1, true, true], "the panel and the sheet stay open")
    ProcessRegistry.missingPrograms = []

    log.step("an addon's page: its web page in the browser")
    if (mouse) {
      // A click on the backdrop, outside the card, as Settings has no Cancel button.
      laidOut()
      log.input("click", "backdrop")
      mouseClick(child("backdrop", settings), 4, 4)
    } else {
      key(Qt.Key_Escape)
    }
    waitFor(function() { return !frame.settingsOpen }, 2000, "the sheet closes")
    var updates = frame.currentView
    var at = -1
    for (var i = 0; i < updates.rows.length; i++) if (updates.rows[i].name === "Foo") { at = i; break }
    log.verify(at >= 0, "Foo has an update row")
    if (mouse) click(rowTarget(at))
    else {
      for (var presses = 0; (!frame.cursorActive || frame.cursor !== at) && presses <= updates.rows.length; presses++) key("j")
      log.compare([frame.cursorActive, frame.cursor], [true, at], "the cursor on Foo's row")
      key(Qt.Key_Return)
    }
    settle(answers)
    var page = frame.current
    // Web page, at the back row's right end (omad-8c50i.51).
    waitFor(function() { return frame.topPage !== null && child("pageWeb").visible }, 2000, "Foo's page shows its web page")
    log.compare(page.name, "Foo", "Foo's page")
    log.sees("Foo's page")
    var detached = Quickshell.detachedCommands.length
    if (mouse) click(child("pageWeb"))
    else key("w")
    log.compare(Quickshell.detachedCommands.slice(detached), [["omarchy-launch-browser", "https://github.com/o/foo"]], "the browser, on its page")
    log.compare([closed, frame.opened], [2, false], "the panel closed for the browser")

    log.step("the panel reopens on the same page")
    reopen(answers)
    log.compare([frame.topPage !== null, frame.current.name], [true, "Foo"], "Foo's page again: a close keeps the page stack")
    log.sees("Foo's page, reopened")

    log.step("back to Updates: its client's AddOns folder")
    if (mouse) click(child("backButton"))
    else key(Qt.Key_Escape)
    waitFor(function() { return frame.topPage === null }, 2000, "back on Updates")
    if (!frame.cursorActive || frame.cursor !== at) {
      if (mouse) pointAt(rowTarget(at))
      else for (var more = 0; (!frame.cursorActive || frame.cursor !== at) && more <= updates.rows.length; more++) key("j")
    }
    log.compare([frame.cursorActive, frame.cursor], [true, at], "the cursor on Foo's row: its client is the one to open")
    detached = Quickshell.detachedCommands.length
    if (mouse) click(child("openButton"))
    else key("o")
    var opened = Quickshell.detachedCommands.slice(detached)
    log.compare(opened.length, 1, "one launch")
    log.compare(opened[0][0], "xdg-open", "the file manager")
    log.verify(String(opened[0][opened[0].length - 1]).slice(-"/Interface/AddOns".length) === "/Interface/AddOns",
      "on the client's AddOns folder")
    log.compare([closed, frame.opened], [3, false], "the panel closed for the file manager")
  }

  function test_j8_edit_config_then_browse_by_keys_540() { journeyEditConfigThenBrowse(540, false) }
  function test_j8_edit_config_then_browse_by_keys_400() { journeyEditConfigThenBrowse(400, false) }
  function test_j8_edit_config_then_browse_by_mouse_540() { journeyEditConfigThenBrowse(540, true) }
  function test_j8_edit_config_then_browse_by_mouse_400() { journeyEditConfigThenBrowse(400, true) }

  // ---- J9 an addon page from Search: what it is, then who made it (omad-8c50i.53)

  // The addon page's header as shown, top to bottom: each line's text, its colour role
  // (dim or foreground) and where it starts and ends, logged as a note.
  function headerLines(page) {
    laidOut()
    var lines = []
    for (var name of ["pageTitle", "pageName", "pageFacts", "pageSummary", "pageState"]) {
      var item = findChild(page, name)
      if (!item || !item.visible) continue
      var colour = name === "pageState" ? findChild(item, "alertText").color : item.color
      var role = Qt.colorEqual(colour, page.dim) ? "dim" : (Qt.colorEqual(colour, page.foreground) ? "foreground" : String(colour))
      var top = item.mapToItem(page, 0, 0).y
      lines.push({ "name": name, "text": item.text, "role": role, "top": top, "bottom": top + item.height })
    }
    log.note("the header: " + lines.map(function(l) { return l.name + " \"" + l.text + "\" (" + l.role + ")" }).join(" / "))
    return lines
  }

  // The wheel over a long list that builds its rows as they show (`rowList`, a long
  // Search), down until row `at` is built, then until it shows whole.
  function wheelToRow(at) {
    var list = child("rowList", frame.currentView)
    for (var tick = 0; tick < 80 && frame.currentView.rowItem(at) === null; tick++) {
      laidOut()
      var centre = list.mapToItem(testCase, list.width / 2, list.height / 2)
      log.input("wheel", "rowList", "down")
      mouseWheel(testCase, centre.x, centre.y, 0, -120)
      tryVerify(function() { return !list.moving }, 2000)
    }
    wheelTo(rowTarget(at), list)
  }

  // Searches for `query` from the Search view, by its field, answered with `answers`.
  function searchFor(query, mouse, answers) {
    var field = child("searchField", frame.currentView)
    var before = ran("search").length
    if (mouse) click(field)
    else key("s")
    waitFor(function() { return field.activeFocus }, 2000, "the search field has the keys")
    type(field, query)
    // By keys, Enter searches now; by mouse, the search runs as the name is typed.
    if (!mouse) key(Qt.Key_Return)
    waitFor(function() { return ran("search").slice(before).some(function(l) { return words(l.command).indexOf(query) !== -1 }) },
      2000, "the search for \"" + query + "\" runs")
    settle(answers)
    var search = frame.currentView
    waitFor(function() { return search.rowCount > 0 }, 2000, "results")
    log.note("results: " + search.rows.map(function(r) { return r.name + " (" + r.meta + ")" }).join("; "))
    return search
  }

  // The result named `name` in Search's results opened, by a click (the wheel bringing its
  // row into view first: a long list's own, or the frame's content where a shorter list's
  // row is below the fold) or by the cursor and Enter; its page open.
  function openResult(name, mouse) {
    var search = frame.currentView
    var at = -1
    for (var i = 0; i < search.rows.length; i++) if (search.rows[i].name === name) { at = i; break }
    log.verify(at >= 0, name + " is a result")
    if (mouse) {
      if (search.scrollsItself) wheelToRow(at)
      else wheelTo(rowTarget(at))
      click(rowTarget(at))
    } else {
      log.note("the cursor put on row " + at)
      frame.cursor = at
      frame.cursorActive = true
      key(Qt.Key_Return)
    }
    waitFor(function() { return frame.topPage !== null }, 2000, name + "'s page opens")
    return frame.current
  }

  // `info`'s answer for a GitHub addon as the binary gave Foo's (the changelog fixture),
  // as `name` at `ref` with its web page `homepage`, installed nowhere.
  function infoAs(name, ref, homepage) {
    var envelope = JSON.parse(Fixtures.text("changelog"))
    envelope.data.name = name
    envelope.data.ref = ref
    envelope.data.about.homepage = homepage
    envelope.data.installed = []
    return { "text": JSON.stringify(envelope), "name": "changelog, as " + name }
  }

  // `y` on an addon page: its one wl-copy launch, which must get `ref` on its standard
  // input and nothing on its argv, answered as copied; then the corner toast's words.
  function copiedSource(ref, said) {
    var copies = ProcessRegistry.launches.filter(function(l) { return l.command[0] === "wl-copy" })
    key("y")
    var copy = null
    waitFor(function() {
      var now = ProcessRegistry.launches.filter(function(l) { return l.command[0] === "wl-copy" })
      copy = now.length > copies.length ? now[now.length - 1] : null
      return copy !== null && copy.process.stdinClosed
    }, 2000, "one wl-copy, its standard input closed")
    log.compare(copy.command, ["wl-copy", "--type", "text/plain"], "the source never on wl-copy's argv")
    log.note("wl-copy's standard input: " + copy.process.written.length + " characters")
    log.compare(copy.process.written, ref, "the source, on its standard input")
    copy.process.exit(0)
    waitFor(function() { return child("toastLine").text === said }, 2000, "the toast says what was copied: " + said)
    log.verify(child("toastLine").text.indexOf(ref) === -1, "the toast never shows the source itself")
    return copy.process.written
  }

  function journeyPageHeader(width, mouse) {
    journal("J9 an addon page from Search: what it is, then who made it", width, mouse)
    log.step("Search: bug")
    var answers = quiet("status-updates")
    answers.search = the("search-catalog")
    begin(width, answers)
    // As BarWidget does: the frame's close request closes the panel.
    var closed = 0
    frame.closeRequested.connect(function() {
      closed++
      frame.opened = false
      service.setPanelOpen("journeys", false)
    })
    if (mouse) click(child("tab_search"))
    else key("3")
    settle(answers)
    searchFor("bug", mouse, answers)
    log.sees("Search's results")

    log.step("BugGrabber's page, while it reads about it")
    openResult("BugGrabber", mouse)
    var page = frame.current
    var read = null
    waitFor(function() { read = runningOf("info"); return read !== null }, 2000, "the page reads about it")
    log.compare(words(read.command), ["info", "--changelog", "--", "wowace:bug-grabber"], "the page's own read")
    var lines = headerLines(page)
    log.compare(lines.map(function(l) { return [l.text, l.role] }),
      [["BugGrabber", "foreground"], ["WowAce", "dim"], ["Reading about it…", "dim"]], "the name, its source, then the read")
    log.verify(lines[2].top - lines[1].bottom >= Style.spacing.md, "the read a paragraph below its source: "
      + (lines[2].top - lines[1].bottom) + " px")
    log.sees("BugGrabber's page, reading")

    log.step("the read lands: WowAce says nothing more")
    answerChange("info", "info-wowace")
    waitFor(function() { return child("pageState", page).text !== Model.copy("page.reading") }, 2000, "the read lands")
    lines = headerLines(page)
    log.compare(lines.map(function(l) { return [l.text, l.role] }),
      [["BugGrabber", "foreground"], ["WowAce", "dim"], ["Its source says nothing more about it.", "dim"]],
      "the name, its source, then why its source says nothing more")
    log.verify(lines[2].top - lines[1].bottom >= Style.spacing.md, "the note a paragraph below its source, two dim lines apart: "
      + (lines[2].top - lines[1].bottom) + " px")
    log.compare(child("alertText", child("pageState", page)).font.italic, false, "the note upright")
    log.sees("BugGrabber's page")

    log.step("back to Search: an author still ends a result's line")
    if (mouse) click(child("backButton"))
    else key(Qt.Key_Escape)
    waitFor(function() { return frame.topPage === null }, 2000, "back on Search")
    answers.search = the("search")
    var search = searchFor("damage meter", mouse, answers)
    var authored = search.rows.filter(function(r) { return String(r.meta).indexOf(" · by ") !== -1 })
    log.verify(authored.length > 0, "results that name their authors")
    for (var r of authored) log.verify(/ · by [^·]+$/.test(r.meta), "the author ends " + r.name + "'s line: " + r.meta)
    log.sees("Search's results")

    // omad-8c50i.51: Web page at the back row's end, `y` copies the source for Search.
    log.step("Skada's page: its Web page at the back row's right end")
    var skadaRef = "gh:Skada-Damage-Meter/Skada"
    var skadaWeb = "https://github.com/Skada-Damage-Meter/Skada"
    answers.info = infoAs("Skada", skadaRef, skadaWeb)
    page = openResult("Skada", mouse)
    settle(answers)
    var web = child("pageWeb")
    var back = child("backButton")
    waitFor(function() { return web.visible }, 2000, "Web page shows")
    laidOut()
    log.compare([web.text, web.tooltipText], ["Web page", "Web page (w)"], "its words, and its key in the tooltip")
    var middle = function(item) { return item.mapToItem(frame, 0, item.height / 2).y }
    log.verify(Math.abs(middle(web) - middle(back)) <= 1 && web.mapToItem(frame, 0, 0).x > back.mapToItem(frame, back.width, 0).x,
      "on the back row, to its right")
    log.compare([findChild(page, "pageCopy"), findChild(page, "pageButtons")], [null, null], "no button row under the header")
    log.sees("Skada's page")

    log.step("its web page in the browser")
    var detached = Quickshell.detachedCommands.length
    if (mouse) click(web)
    else key("w")
    log.compare(Quickshell.detachedCommands.slice(detached), [["omarchy-launch-browser", skadaWeb]], "the browser, on its page")
    log.compare(closed, 1, "the panel closed for the browser")
    reopen(answers)
    log.compare(frame.current.page.name, "Skada", "Skada's page again")
    log.sees("Skada's page, reopened")

    log.step("y: its source copied, for Search")
    // No button copies it, by mouse either: `y` does, and the key reference says so.
    log.compare(findChild(frame.current, "pageCopy"), null, "no Copy its source button")
    var copied = copiedSource(skadaRef, "Copied Skada's source: paste it in Search to open its page")
    log.sees("the toast")

    log.step("pasted in Search, it opens Skada's page")
    if (mouse) click(child("backButton"))
    else key(Qt.Key_Escape)
    waitFor(function() { return frame.topPage === null }, 2000, "back on Search")
    var field = child("searchField", frame.currentView)
    if (mouse) click(field)
    else key("s")
    waitFor(function() { return field.activeFocus }, 2000, "the search field has the keys")
    log.input("paste", "searchField", copied.length + " characters")
    field.text = copied
    search = frame.currentView
    waitFor(function() { return search.rows.length === 1 && search.rows[0].kind === "link" }, 2000, "one row: the pasted source")
    if (mouse) click(rowTarget(0))
    else {
      key(Qt.Key_Return)
      key(Qt.Key_Return)
    }
    waitFor(function() { return frame.topPage !== null }, 2000, "the pasted source's page opens")
    var read = null
    waitFor(function() { read = runningOf("info"); return read !== null }, 2000, "the page reads about it")
    log.compare(words(read.command), ["info", "--changelog", "--", skadaRef], "read by the pasted source")
    // Answered as the binary answers a GitHub source no record or catalog names
    // (omad-8c50i.75): `name` null, and what GitHub calls the project, `about.title`.
    answers.info = the("info-unnamed")
    settle(answers)
    waitFor(function() { return frame.current.page.title === "Skada" }, 2000, "the page is titled Skada once read")
    log.compare([frame.current.page.title, frame.current.page.name, frame.current.page.ref], ["Skada", "", skadaRef],
      "titled by its source, named by no one, read by the pasted source")
    log.compare(child("pageTitle", frame.current).text, "Skada", "the title shown")
    log.verify(!child("pageName", frame.current).visible, "no empty line under the title")
    // Its lines offer what a named page's do, Versions too, read by ref (omad-8c50i.80):
    // Retail, which the read says it is made for; Classic Era, which it judged not at all,
    // nothing.
    log.compare(frame.current.page.clients.map(function(c) { return [c.target, c.actions.map(function(a) { return a.tooltip })] }),
      [["era", []], ["retail", ["Install here (i)", "Choose a version to install (v)"]]], "Retail: Install here and Versions")
    log.sees("Skada's page, from the paste")

    log.step("BugGrabber's page: no web page until its read, then WowAce's; its source copied")
    if (mouse) click(child("backButton"))
    else key(Qt.Key_Escape)
    waitFor(function() { return frame.topPage === null }, 2000, "back on Search")
    delete answers.info
    answers.search = the("search-catalog")
    searchFor("bug", mouse, answers)
    page = openResult("BugGrabber", mouse)
    // While its read runs the page knows no web page: `w` says so, and launches nothing.
    log.verify(!child("pageWeb").visible, "no Web page before its read")
    detached = Quickshell.detachedCommands.length
    key("w")
    waitFor(function() { return child("toastLine").text === "No web page here" }, 2000, "w says why it does nothing")
    log.compare(Quickshell.detachedCommands.length, detached, "nothing launched")
    // WowAce describes no project, but its page is the ref's: Web page shows it.
    answerChange("info", "info-wowace")
    waitFor(function() { return child("pageWeb").visible }, 2000, "Web page shows once read")
    log.compare(page.page.homepage, "https://www.wowace.com/projects/bug-grabber", "WowAce's page for it")
    copiedSource("wowace:bug-grabber", "Copied BugGrabber's source: paste it in Search to open its page")
    log.compare(closed, 1, "the panel stays open")
    log.sees("BugGrabber's page and the toast")
  }

  function test_j9_page_header_by_keys_540() { journeyPageHeader(540, false) }
  function test_j9_page_header_by_keys_400() { journeyPageHeader(400, false) }
  function test_j9_page_header_by_mouse_540() { journeyPageHeader(540, true) }
  function test_j9_page_header_by_mouse_400() { journeyPageHeader(400, true) }

  // ---- J10 change settings and see what happened (omad-8c50i.54)

  // Row `rowKey`'s index in the settings sheet, or -1.
  function settingAt(settings, rowKey) {
    for (var i = 0; i < settings.rows.length; i++) if (settings.rows[i].key === rowKey) return i
    return -1
  }

  // The line under row `rowKey` that says how the sheet's last change went.
  function settingLine(settings, rowKey) {
    return child("settingOutcome", child("setting_" + rowKey, settings))
  }

  // Whether `item` shows whole in the settings sheet's scrolling body.
  function inSettingsView(settings, item) {
    laidOut()
    var body = child("sheetBody", settings)
    var top = item.mapToItem(body, 0, 0).y
    return top >= -1 && top + item.height <= body.height + 1
  }

  // Settings opened by `,` or its button, with the keys.
  function openSettings(mouse, answers) {
    if (mouse) click(child("settingsButton"))
    else key(",")
    settle(answers)
    var settings = child("settings")
    waitFor(function() { return settings.opened }, 2000, "the settings sheet opens")
    waitFor(function() { return child("sheetKeys", settings).activeFocus }, 2000, "the sheet has the keys")
    return settings
  }

  // Row `rowKey` pressed: the cursor brought to it and Enter, or the wheel and a click.
  function pressSetting(settings, rowKey, mouse) {
    var at = settingAt(settings, rowKey)
    log.verify(at >= 0, "the sheet has " + rowKey)
    if (mouse) {
      var row = child("setting_" + rowKey, settings)
      wheelTo(row, child("sheetBody", settings))
      click(row)
    } else {
      var step = settings.choice < at ? "j" : "k"
      for (var presses = 0; settings.choice !== at && presses < settings.rows.length; presses++) key(step)
      log.compare(settings.choice, at, "the cursor on " + rowKey)
      key(Qt.Key_Return)
    }
  }

  // The omaddons binary typed into its row and saved: Enter, or Save.
  function saveBinary(settings, path, mouse) {
    pressSetting(settings, "binary", mouse)
    var field = null
    waitFor(function() { field = findChild(settings, "settingEdit"); return field !== null && field.activeFocus }, 2000,
      "the binary's box has the keys")
    type(field, path)
    if (mouse) click(child("settingSave", child("setting_binary", settings)))
    else key(Qt.Key_Return)
  }

  // Status fixture `name` with the GitHub token as `status-github-<source>` reports it.
  function withToken(name, source) {
    var envelope = JSON.parse(Fixtures.text(name))
    envelope.data.github = JSON.parse(Fixtures.text("status-github-" + source)).data.github
    return { "text": JSON.stringify(envelope), "name": name + ", its token as in status-github-" + source }
  }

  function journeyChangeSettings(width, mouse) {
    journal("J10 change settings and see what happened", width, mouse)
    log.secret("ghp_fixture0123456789")
    log.step("the settings sheet opens over six clients")
    var answers = quiet("status-clients")
    answers.list = the("list-clients")
    answers.config = the("config")
    begin(width, answers)
    // As BarWidget does: a setting the panel saves is applied to the service.
    frame.settingRequested.connect(function(name, value) {
      var next = Object.assign({}, service.settings)
      next[name] = value
      service.applySettings(next)
    })
    var settings = openSettings(mouse, answers)
    var titles = settings.sections.map(function(s) { return s.title })
    log.compare(["Panel", "omaddons", "Clients", "GitHub"].filter(function(t) { return titles.indexOf(t) !== -1 }),
      ["Panel", "omaddons", "Clients", "GitHub"], "its sections: " + titles.join(", "))
    log.compare([settings.rows[settingAt(settings, "github:state")].label, settings.rows[settingAt(settings, "github:state")].text],
      ["GitHub token", "none"], "the token's state, a value")
    log.sees("the settings sheet")

    log.step("Scan for clients: nothing new")
    pressSetting(settings, "rescan", mouse)
    log.compare([settingLine(settings, "rescan").visible, settingLine(settings, "rescan").text], [true, "Looking for clients…"],
      "the row says what it is doing")
    log.sees("the scan, running")
    answers.status = answers.status_full = the("status-clients-full")
    settle(answers)
    waitFor(function() { return settingLine(settings, "rescan").text === "No new clients found" }, 2000, "the row says what it found")
    log.compare(child("alertGlyph", settingLine(settings, "rescan")).text.codePointAt(0), 0xF05E0, "beside the done glyph")
    log.sees("the scan, done")

    log.step("Scan for clients again: a client found")
    pressSetting(settings, "rescan", mouse)
    answers.status = answers.status_full = the("status-clients-found")
    settle(answers)
    waitFor(function() { return settingLine(settings, "rescan").text === "Found Retail PTR" }, 2000, "the row names the client found")
    log.verify(settingAt(settings, "name:ptr") >= 0, "its rows in Clients")
    log.compare(settings.rows[settings.choice].key, "rescan", "the cursor stays on Scan for clients")
    log.sees("the client found")

    log.step("Use the gh login with no gh: the row says why, and so does the card")
    pressSetting(settings, "github:from_gh", mouse)
    answerChange("auth", "auth-from-gh-missing", 1)
    settle(answers)
    var fromGh = "Couldn't get a token from gh. gh isn't installed here, or isn't logged in to GitHub."
    waitFor(function() { return settingLine(settings, "github:from_gh").text === fromGh }, 2000, "the row says gh gave no token")
    log.compare(child("alertGlyph", settingLine(settings, "github:from_gh")).text.codePointAt(0), 0xF0028, "beside the alert glyph")
    log.sees("the sheet, gh missing")
    if (mouse) {
      laidOut()
      log.input("click", "backdrop")
      mouseClick(child("backdrop", settings), 4, 4)
    } else {
      key(Qt.Key_Escape)
    }
    waitFor(function() { return !frame.settingsOpen }, 2000, "the sheet closes")
    log.compare([child("errorCard").visible, child("errorTitle").text], [true, "Couldn't get a token from gh"], "the card says it too")
    log.compare(child("copyFixCommand").visible, false, "with no command line")
    noCommandLine(child("errorSentence").text)
    log.sees("the failure card")
    settings = openSettings(mouse, answers)
    log.compare(settingLine(settings, "github:from_gh").visible, false, "reopened, the sheet says nothing")

    log.step("Use the gh login: the token stored")
    pressSetting(settings, "github:from_gh", mouse)
    log.compare(settingLine(settings, "github:from_gh").text, "Asking gh for its token…", "the row says what it is doing")
    log.sees("the gh login, asked")
    answerChange("auth", "auth-from-gh")
    answers.status = answers.status_full = withToken("status-clients-found", "file")
    settle(answers)
    waitFor(function() { return settingLine(settings, "github:from_gh").text === "GitHub token stored from the gh login" }, 2000,
      "the row says it was stored")
    log.compare(settings.rows[settingAt(settings, "github:state")].text, "saved", "the state row: saved")
    log.compare(child("toastLine").text, "GitHub token stored from the gh login", "the toast under the sheet says the same")
    log.sees("the token stored")

    log.step("Forget the token")
    pressSetting(settings, "github:clear", mouse)
    answerChange("auth", "auth-clear")
    answers.status = answers.status_full = withToken("status-clients-found", "none")
    settle(answers)
    waitFor(function() { return settingAt(settings, "github:clear") === -1 }, 2000, "Forget the token goes")
    var state = settingAt(settings, "github:state")
    log.compare([settingLine(settings, "github:state").text, settings.rows[state].text, settings.choice],
      ["GitHub token forgotten", "none", state], "said on the state row, the cursor there")
    log.sees("the token forgotten")

    log.step("while an update runs, a change from the sheet waits")
    if (mouse) {
      laidOut()
      log.input("click", "backdrop")
      mouseClick(child("backdrop", settings), 4, 4)
    } else {
      key(Qt.Key_Escape)
    }
    waitFor(function() { return !frame.settingsOpen }, 2000, "the sheet closes")
    if (mouse) click(child("tab_updates"))
    else key("1")
    settle(answers)
    if (mouse) click(child("updateAll", frame.currentView))
    else key("U")
    var update = null
    waitFor(function() { update = runningOf("update"); return update !== null }, 2000, "Update all's preview runs")
    log.verify(frame.busy, "a change runs")
    settings = openSettings(mouse, answers)
    var auths = ran("auth").length
    pressSetting(settings, "github:from_gh", mouse)
    log.compare([settingLine(settings, "github:from_gh").text, ran("auth").length],
      ["Another change is running. Try this again when it ends.", auths], "the row says why, and nothing runs")
    log.sees("the sheet, a change running")
    answerChange("update", "plan-update-noop")
    settle(answers)

    log.step("Forget a client no longer installed: No, then Yes")
    answers.status = answers.status_full = the("status-clients-missing")
    log.note("the doorbell rings: status, with Burning Crusade Anniversary uninstalled")
    service.refresh()
    settle(answers)
    waitFor(function() { return settingAt(settings, "forget:anniversary") >= 0 }, 2000, "Anniversary's Forget row")
    pressSetting(settings, "forget:anniversary", mouse)
    answerChange("targets", "targets-rm-preview")
    var planSheet = child("planSheet")
    waitFor(function() { return planSheet.opened }, 2000, "the plan sheet asks")
    log.verify(/^This takes .* off omaddons' list of clients\. Nothing in its folder is touched\.$/.test(child("planLead", planSheet).text),
      "what Yes does: " + child("planLead", planSheet).text)
    log.sees("the plan sheet")
    if (mouse) click(child("sheetCancel", planSheet))
    else {
      waitFor(function() { return planSheet.keyItem.activeFocus }, 2000, "the plan sheet has the keys")
      key("n")
    }
    waitFor(function() { return !planSheet.opened }, 2000, "No closes it")
    log.compare(settingLine(settings, "forget:anniversary").visible, false, "No says nothing")
    waitFor(function() { return child("sheetKeys", settings).activeFocus }, 2000, "the settings sheet has the keys again")
    pressSetting(settings, "forget:anniversary", mouse)
    answerChange("targets", "targets-rm-preview")
    waitFor(function() { return planSheet.opened }, 2000, "the plan sheet asks again")
    confirmSheet(mouse)
    var forgot = answerChange("targets", "targets-rm")
    log.verify(forgot.command.indexOf("--if-match") !== -1, "the run bound to its preview")
    answers.status = answers.status_full = the("status-clients-full")
    settle(answers)
    waitFor(function() { return settingAt(settings, "forget:anniversary") === -1 }, 2000, "Anniversary goes")
    var first = -1
    for (var i = 0; i < settings.rows.length && first === -1; i++) if (settings.rows[i].section === "clients") first = i
    log.compare([settingLine(settings, settings.rows[first].key).text, settings.choice],
      ["Forgot Burning Crusade Anniversary", first], "said on Clients' first row, the cursor there")
    log.sees("the client forgotten")

    log.step("the omaddons binary: one that isn't there, then the one on PATH")
    ProcessRegistry.missingPrograms = ["/nonexistent/omaddons"]
    // A binary that never starts is answered at once: no "Checking…" to see first.
    saveBinary(settings, "/nonexistent/omaddons", mouse)
    settle(answers)
    waitFor(function() { return settingLine(settings, "binary").text
      === "Nothing starts at /nonexistent/omaddons. Check the path, or empty it to use the omaddons on your PATH." }, 2000,
      "the row says nothing starts there")
    log.sees("the binary missing")
    ProcessRegistry.missingPrograms = []
    saveBinary(settings, "", mouse)
    settle(answers)
    waitFor(function() { return settingLine(settings, "binary").text === "Found omaddons " + Versions.TOOL_VERSION + " on your PATH" },
      2000, "the row says the one on PATH starts")
    log.sees("the binary found")

    log.step("out of the sheet: the toast and the card as they were")
    key(Qt.Key_Escape)
    waitFor(function() { return !frame.settingsOpen }, 2000, "the sheet closes")
    log.compare(child("errorCard").visible, !!service.lastError, "the card shows when the service holds a failure")
    if (service.lastError) log.compare(child("errorTitle").text, String(service.lastError.title || ""), "in its words")
    log.sees("the panel")

    log.step("a GitHub rate limit's card: Add a GitHub token opens its row")
    var limited = { "code": "rate_limited", "message": "GitHub rate limit", "fix": "", "fix_argv": null,
      "details": { "reset_at": "2100-01-01T18:02:00Z" } }
    log.note("planted: an install from GitHub that GitHub asked to wait")
    service.lastError = Object.assign({ "message": limited.message, "code": limited.code, "retry": null, "fixes": [], "fixText": "" },
      Model.errorWords(limited, { "targets": service.targets, "argv": ["omaddons", "install", "-t", "retail", "--", "gh:o/foo"] }))
    var button = child("errorButton_settings")
    waitFor(function() { return button.visible }, 2000, "the card offers Add a GitHub token")
    log.compare(button.text, "Add a GitHub token", "its words")
    log.sees("the rate limit's card")
    if (mouse) click(button)
    else key(",")
    settings = child("settings")
    waitFor(function() { return settings.opened && settings.rows[settings.choice] && settings.rows[settings.choice].key === "github:state" },
      2000, "the sheet opens on the token's row")
    waitFor(function() { return inSettingsView(settings, child("setting_github:state", settings)) }, 2000, "that row in view")
    log.sees("the sheet, on the token's row")
  }

  function test_j10_change_settings_by_keys_540() { journeyChangeSettings(540, false) }
  function test_j10_change_settings_by_keys_400() { journeyChangeSettings(400, false) }
  function test_j10_change_settings_by_mouse_540() { journeyChangeSettings(540, true) }
  function test_j10_change_settings_by_mouse_400() { journeyChangeSettings(400, true) }

  // ---- J11 add a private server's client from Settings (omad-8c50i.55)

  // The add row's box, once it has the keys (a refresh that builds the rows again makes
  // it again).
  function addBox(settings) {
    var field = null
    waitFor(function() {
      field = findChild(child("setting_add", settings), "settingEdit")
      return field !== null && field.activeFocus
    }, 2000, "the add row's box has the keys")
    return field
  }

  // `text` typed (or pasted) into the add row's box, then Enter, or a click on Add.
  function addFolder(settings, text, mouse) {
    var field = addBox(settings)
    type(field, text)
    if (mouse) click(child("settingSave", child("setting_add", settings)))
    else key(Qt.Key_Return)
  }

  // The add row's lines under its box: `[the path's own problem, how the add goes]`, ""
  // for a line that does not show.
  function underAddBox(settings) {
    var row = child("setting_add", settings)
    var error = child("settingError", row)
    var outcome = child("settingOutcome", row)
    return [error.visible ? error.text : "", outcome.visible ? outcome.text : ""]
  }

  function journeyAddClientFromSettings(width, mouse) {
    journal("J11 add a private server's client from Settings", width, mouse)
    log.step("the settings sheet: Clients ends with Scan for clients and Add a client by its folder")
    var answers = quiet("status-before-add")
    answers.config = the("config")
    begin(width, answers)
    var settings = openSettings(mouse, answers)
    var clients = settings.rows.filter(function(r) { return r.section === "clients" })
    log.compare(clients.map(function(r) { return r.label }), ["Retail", "Scan for clients", "Add a client by its folder"], "Clients' rows")
    log.sees("the settings sheet")

    log.step("Add a client by its folder: a box in its row")
    pressSetting(settings, "add", mouse)
    var row = child("setting_add", settings)
    var field = addBox(settings)
    log.compare([frame.settingsOpen, frame.pages.length], [true, 0], "the sheet stays open, and no page opens")
    log.compare([field.text, field.placeholderText], ["", "~/Games/World of Warcraft"], "the box, empty, shows a folder as one is typed")
    log.compare(child("settingEditHelp", row).text, Model.copy("settings.clients.add.edit"), "the instruction under it")
    var add = child("settingSave", row)
    log.compare([add.text, add.Accessible.name], ["Add", "Add a client by its folder"], "its button")
    log.compare(child("referenceNote", settings).text, "Enter to add · Esc closes the box", "the foot line")
    waitFor(function() { return inSettingsView(settings, row) }, 2000, "the row in view, its box with it")
    // Under the box at this width, or beside it: never past the row.
    laidOut()
    log.verify(add.mapToItem(row, 0, 0).x >= 0 && add.mapToItem(row, add.width, 0).x <= row.width + 1, "Add inside the row")
    log.compare(ran("targets").length, 0, "nothing ran")
    log.sees("the box in its row")

    log.step("a path that isn't whole: said under the box")
    addFolder(settings, "Games/wow", mouse)
    log.compare(underAddBox(settings), ["Type the whole path, from / or ~/.", ""], "under the box")
    log.compare([settings.editing, addBox(settings).text], ["add", "Games/wow"], "the box stays, with what was typed")
    log.compare(ran("targets").length, 0, "nothing ran")
    log.sees("the path refused")

    log.step("a Windows path: said for what it is")
    addFolder(settings, "C:\\Games\\WoW", mouse)
    log.compare(underAddBox(settings),
      ["That's a Windows path. Type where the game's folder is on Linux, inside Wine's drive_c folder.", ""], "under the box")
    log.compare(ran("targets").length, 0, "nothing ran")
    log.sees("the Windows path refused")

    log.step("a folder with no client, pasted: the box keeps it")
    // By keys, a file manager's copied location; by mouse, a terminal's quoted path.
    var pasted = mouse ? "'/srv/empty folder'" : "file:///srv/empty%20folder"
    addFolder(settings, pasted, mouse)
    log.compare(underAddBox(settings), ["", "Adding…"], "the row says it is adding")
    var refused = answerChange("targets", "targets-add-none", 3)
    log.compare(words(refused.command), ["targets", "add", "--", "/srv/empty folder"], "what was pasted, as the folder it names")
    settle(answers)
    var noClient = "No game client in that folder. Choose the folder the game is installed in: the one with Wow.exe and Interface beside it, "
      + "or the Battle.net folder."
    waitFor(function() { return underAddBox(settings)[1] === noClient }, 2000, "the failure under the box")
    log.compare(child("alertGlyph", settingLine(settings, "add")).text.codePointAt(0), 0xF0028, "beside the alert glyph")
    log.compare([settings.editing, addBox(settings).text], ["add", pasted], "the box keeps what was pasted")
    noCommandLine(noClient)
    // The card under the sheet, as the player finds it once the sheet closes.
    log.compare(child("errorTitle").text, "No game client in that folder", "the card under the sheet")
    noFixButton("the card under the sheet")
    waitFor(function() { return inSettingsView(settings, child("setting_add", settings)) }, 2000, "the row still in view")
    log.sees("no client in that folder")

    log.step("the private server's folder: added")
    addFolder(settings, "~/pserver", mouse)
    log.compare(underAddBox(settings), ["", "Adding…"], "the row says it is adding")
    log.sees("adding")
    var before = ProcessRegistry.launches.length
    var added = answerChange("targets", "targets-add-beside")
    log.compare(words(added.command), ["targets", "add", "--", Quickshell.env("HOME") + "/pserver"], "~/ is the session's home")
    answers.status = answers.status_full = the("status-added-beside")
    settle(answers)
    waitFor(function() { return settings.editing === "" && findChild(settings, "settingEdit") === null }, 2000, "the box closes")
    waitFor(function() { return underAddBox(settings)[1] === "Added Wrath 3.3.5a private server" }, 2000, "the row says what was added")
    log.compare(child("alertGlyph", settingLine(settings, "add")).text.codePointAt(0), 0xF05E0, "beside the done glyph")
    log.verify(ProcessRegistry.launches.slice(before).some(function(l) {
      var w = words(l.command)
      return w[0] === "status" && w.indexOf("--cached") === -1
    }), "the add is followed by a scan")
    clients = settings.rows.filter(function(r) { return r.section === "clients" })
    log.compare(clients.filter(function(r) { return r.kind === "name" }).map(function(r) { return r.label }).sort(),
      ["Retail", "Wrath 3.3.5a private server"], "the new client's name row in Clients, beside Retail's")
    log.compare(settings.rows[settings.choice].key, "add", "the cursor stays on Add a client by its folder")
    waitFor(function() { return child("sheetKeys", settings).activeFocus }, 2000, "the sheet has the keys again")
    log.compare(child("referenceNote", settings).text, Model.copy("settings.keys"), "the foot line is the sheet's again")
    log.compare(ran("targets").length, 2, "two adds ran: the refused one, and this")
    log.sees("the client added")

    log.step("out of the sheet: the toast says it too")
    key(Qt.Key_Escape)
    waitFor(function() { return !frame.settingsOpen }, 2000, "the sheet closes")
    log.compare(resultLine(), "Added Wrath 3.3.5a private server", "the toast")
    log.compare(frame.pages.length, 0, "no page was opened on the way")
    log.sees("the panel")
  }

  function test_j11_add_a_client_from_settings_by_keys_540() { journeyAddClientFromSettings(540, false) }
  function test_j11_add_a_client_from_settings_by_keys_400() { journeyAddClientFromSettings(400, false) }
  function test_j11_add_a_client_from_settings_by_mouse_540() { journeyAddClientFromSettings(540, true) }
  function test_j11_add_a_client_from_settings_by_mouse_400() { journeyAddClientFromSettings(400, true) }

  // ---- J12: Versions only where there is a version to choose (omad-8c50i.49)

  // The tooltips of the buttons client line `line` shows (none off the cursor).
  function shownOn(line) {
    return line.shownActions.map(function(a) { return a.tooltip })
  }

  // The cursor walked by `j` onto the page's line `at`, as the player walks it.
  function walkTo(at) {
    for (var step = 0; step < 12 && !(frame.cursorActive && frame.cursor === at); step++) key(frame.cursor > at && frame.cursorActive ? "k" : "j")
    log.compare(frame.cursor, at, "the cursor on line " + at)
  }

  function journeyVersionsWhereTheyHoldSomething(width, mouse) {
    journal("J12 Versions only where there is a version to choose", width, mouse)
    log.step("Search under All clients: vuh, on GitHub")
    var answers = quiet("per-client-status")
    answers.list = the("per-client-list")
    answers.search = the("per-client-search")
    answers.info = the("info-gh-per-client")
    answers.releases = the("releases-gh-per-client")
    begin(width, answers)
    if (mouse) click(child("tab_search"))
    else key("3")
    settle(answers)
    searchFor("vuh", mouse, answers)
    log.sees("Search's results")

    log.step("its page: its newest is made for Retail alone")
    var page = openResult("vuh", mouse)
    settle(answers)
    waitFor(function() { return page.page.state === "" && page.page.clients.length === 3 }, 2000, "the read lands")
    log.compare(ran("info").map(function(l) { return words(l.command) }), [["info", "--changelog", "--", "gh:o/vuh"]],
      "the page's own read, and no releases read yet")
    var older = "Look for an older version made for this client (v)"
    var here = "Install here (i)"
    // Classic Era's newest is not made for it, but the read's look-back found v1, an older
    // release that is (omad-8c50i.78): Install here, and Versions beside it.
    log.compare(page.page.clients.map(function(l) { return [l.client, l.meta, l.actions.map(function(a) { return a.tooltip })] }), [
      ["Cataclysm 4.3.4 private server", "not installed · not made for this client", [older]],
      ["Classic Era", "not installed · an older version, v1, works here", [here, older]],
      ["Retail", "not installed · works here", [here, "Choose a version to install (v)"]]],
      "Install here where a release is made for the client, the newest or an older one; Versions beside it, or alone where none is found")
    var retail = child("clientLine_retail", page)
    if (mouse) pointAt(retail)
    else walkTo(2)
    log.compare(shownOn(retail), retail.narrow ? [here] : [here, "Choose a version to install (v)"],
      "Retail's buttons, the first alone where the line is narrow")
    log.sees("vuh's page, Retail's line")

    log.step("Classic Era: Install here takes v1, the older release made for it; previewed, then No")
    var era = child("clientLine_era", page)
    if (mouse) pointAt(era)
    else walkTo(1)
    log.compare(shownOn(era), era.narrow ? [here] : [here, older], "Install here first, then Versions, the first alone where the line is narrow")
    log.sees("Classic Era's line")
    if (mouse) click(child("action_install", era))
    else key("i")
    var installHere = answerChange("install", "per-client-install-here-preview")
    log.verify(installHere.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(installHere.command), ["install", "-t", "era", "--", "gh:o/vuh"], "on Classic Era, no version named")
    var planSheet = child("planSheet")
    waitFor(function() { return planSheet.opened }, 2000, "the plan sheet asks")
    var said = Model.dialogText(sheet())
    log.verify(said.indexOf("v1") !== -1 && said.indexOf("v2") === -1, "the sheet installs v1, not the newest: " + said)
    log.sees("the plan sheet, v1 on Classic Era")
    if (mouse) click(child("sheetCancel", planSheet))
    else {
      waitFor(function() { return planSheet.keyItem.activeFocus }, 2000, "the plan sheet has the keys")
      key("n")
    }
    waitFor(function() { return !planSheet.opened }, 2000, "No closes it")
    log.compare([ran("apply").length, frame.cursor], [0, 1], "nothing installed; the cursor still on Classic Era")

    log.step("Classic Era: Versions, its releases each judged on it")
    if (mouse) pointAt(era)
    // At 400 px a cursored line shows its first button alone (AddonRow's shownActions):
    // Versions by mouse is clicked at 540, and opened by `v` at every width.
    if (mouse && !era.narrow) click(child("action_versions", era))
    else key("v")
    var read = null
    waitFor(function() {
      read = runningOf("info")
      return read !== null && words(read.command).indexOf("--releases") !== -1
    }, 2000, "its releases are read")
    log.compare(words(read.command), ["info", "--releases", "--", "gh:o/vuh"], "the releases read")
    settle(answers)
    waitFor(function() { return page.page.versions.open && page.page.versions.state === "" }, 2000, "its releases land")
    // Their answer brought the cursor from Classic Era's line to the first release, past
    // Retail's line, in view (omad-8c50i.81).
    var first = page.page.versions.lines[0].index
    waitFor(function() { return frame.cursor === first }, 2000, "the cursor on v2, the first release")
    log.compare([frame.cursor, page.page.lines[frame.cursor].title], [first, "v2"], "the cursor on v2")
    laidOut()
    log.verify(inView(page.rowItem(first)), "v2 in view")
    log.compare(child("versionsHeader", page).title, "Versions on Classic Era", "Versions open on Classic Era")
    log.compare(page.page.versions.lines.map(function(l) {
      return [l.title, l.meta.split(" · ").slice(-1)[0], l.actions.map(function(a) { return a.text })]
    }), [["v2", "not made for this client", ["Install this version"]], ["v1", "works here", ["Install this version"]]],
      "v2, its newest, not made for it; v1, judged by its own release.json (omad-8c50i.79), works here")
    log.sees("Classic Era's Versions")

    log.step("v1 on Classic Era, previewed in the plan sheet, then No")
    var v1 = child("versionLine_r/v1", page)
    if (mouse) {
      wheelTo(v1)
      pointAt(v1)
      click(child("action_enter", v1))
    } else {
      // One `j` from v2 (omad-8c50i.81).
      key("j")
      log.compare(frame.cursor, page.page.versions.lines[1].index, "one j reaches v1")
      key(Qt.Key_Return)
    }
    var preview = answerChange("install", "per-client-install-preview")
    log.verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(preview.command), ["install", "-t", "era", "--version=v1", "--no-pin", "--", "gh:o/vuh"], "v1, on Classic Era, unpinned")
    waitFor(function() { return planSheet.opened }, 2000, "the plan sheet asks")
    log.sees("the plan sheet")
    if (mouse) click(child("sheetCancel", planSheet))
    else {
      waitFor(function() { return planSheet.keyItem.activeFocus }, 2000, "the plan sheet has the keys")
      key("n")
    }
    waitFor(function() { return !planSheet.opened }, 2000, "No closes it")
    log.compare(ran("apply").length, 0, "nothing installed")

    log.step("Versions closed again, the cursor back on Classic Era")
    if (mouse) pointAt(era)
    if (mouse && !era.narrow) click(child("action_versions", era))
    else key("v")
    waitFor(function() { return !page.page.versions.open }, 2000, "Versions close")
    log.compare([frame.cursor, ran("info").length], [1, 2], "the cursor on Classic Era; nothing read again")
    log.sees("vuh's page, Versions closed")

    log.step("BugGrabber's page: on the 4.3.4 client, nothing to choose")
    if (mouse) click(child("backButton"))
    else key(Qt.Key_Escape)
    waitFor(function() { return frame.topPage === null }, 2000, "back on Search")
    answers.search = the("search-catalog")
    answers.info = the("info-wowace-per-client")
    searchFor("bug", mouse, answers)
    page = openResult("BugGrabber", mouse)
    settle(answers)
    waitFor(function() { return page.page.state === "" && page.page.clients.length === 3 }, 2000, "the read lands")
    var choose = ["Install here (i)", "Choose a version to install (v)"]
    log.compare(page.page.clients.map(function(l) { return [l.client, l.meta, l.actions.map(function(a) { return a.tooltip })] }), [
      ["Cataclysm 4.3.4 private server", "not installed · not made for this client", []],
      ["Classic Era", "not installed · probably works here", choose],
      ["Retail", "not installed · probably works here", choose]],
      "WowAce answers no look-back: the 4.3.4 line offers nothing")
    var cata = child("clientLine_cata", page)
    var reads = ran("info").length
    if (mouse) pointAt(cata)
    else walkTo(0)
    log.compare([shownOn(cata), findChild(cata, "action_versions")], [[], null], "no button on it")
    if (!mouse) {
      key("v")
      waitFor(function() { return child("toastLine").text === "No versions to choose here" }, 2000, "v says why it opens nothing")
    }
    log.compare([page.page.versions.open, ran("info").length], [false, reads], "nothing opened, no releases read")
    log.sees("BugGrabber's page, the 4.3.4 line")
  }

  function test_j12_versions_where_they_hold_something_by_keys_540() { journeyVersionsWhereTheyHoldSomething(540, false) }
  function test_j12_versions_where_they_hold_something_by_keys_400() { journeyVersionsWhereTheyHoldSomething(400, false) }
  function test_j12_versions_where_they_hold_something_by_mouse_540() { journeyVersionsWhereTheyHoldSomething(540, true) }
  function test_j12_versions_where_they_hold_something_by_mouse_400() { journeyVersionsWhereTheyHoldSomething(400, true) }

  // ---- J13: What's new says what it has (omad-8c50i.52)

  // An addon page's What's new as shown, top to bottom: its sentence (or ""), each note
  // line's title and whether it is folded, and the link's words (or ""), logged as a note;
  // `order` is whether they show in that order.
  function whatsNew(page) {
    laidOut()
    var shown = function(item) { return item && item.visible ? item : null }
    var none = shown(findChild(page, "notesNone"))
    var link = shown(findChild(page, "notesLink"))
    var notes = page.page.notes.map(function(n) { return [n.title.split(" · ")[0], n.folded] })
    var items = [none].concat(page.page.notes.map(function(n) { return shown(findChild(page, "note_" + n.key)) })).concat([link])
      .filter(function(item) { return item !== null })
    var tops = items.map(function(item) { return item.mapToItem(page, 0, 0).y })
    var out = { "sentence": none ? none.text : "", "notes": notes, "link": link ? link.text : "",
      "order": tops.every(function(top, i) { return i === 0 || top > tops[i - 1] }) }
    log.note("What's new: \"" + out.sentence + "\" / " + notes.map(function(n) { return n[0] + (n[1] ? " (folded)" : "") }).join(", ")
      + " / \"" + out.link + "\"")
    return out
  }

  // The page of the Addons view's row `name`, opened by a click or by the cursor and Enter.
  function openAddon(name, mouse) {
    var view = frame.currentView
    var at = -1
    for (var i = 0; i < view.rows.length; i++) if (view.rows[i].name === name) { at = i; break }
    log.verify(at >= 0, name + " has a row")
    if (mouse) click(rowTarget(at))
    else {
      for (var presses = 0; (!frame.cursorActive || frame.cursor !== at) && presses <= view.rows.length; presses++) key("j")
      log.compare([frame.cursorActive, frame.cursor], [true, at], "the cursor on " + name + "'s row")
      key(Qt.Key_Return)
    }
    waitFor(function() { return frame.topPage !== null }, 2000, name + "'s page opens")
    return frame.current
  }

  function journeyWhatsNew(width, mouse) {
    journal("J13 What's new says what it has", width, mouse)
    log.step("Addons: Foo, installed at its newest")
    var answers = quiet("current-status")
    answers.list = the("current-list")
    answers.info = the("changelog-current")
    begin(width, answers)
    // As BarWidget does: the frame's close request closes the panel.
    var closed = 0
    frame.closeRequested.connect(function() {
      closed++
      frame.opened = false
      service.setPanelOpen("journeys", false)
    })
    if (mouse) click(child("tab_installed"))
    else key("2")
    settle(answers)
    var foo = frame.currentView.rows.filter(function(r) { return r.name === "Foo" })
    log.note("Foo's row: " + foo.map(function(r) { return r.meta }).join("; "))
    log.compare(foo.length, 1, "Foo's one row")
    log.sees("the Addons view")

    log.step("its page: nothing newer, then v2's own notes, with no More on link")
    var page = openAddon("Foo", mouse)
    var read = null
    waitFor(function() { read = runningOf("info"); return read !== null }, 2000, "the page reads about it")
    log.compare(words(read.command), ["info", "--changelog", "--", "gh:o/foo"], "the page's own read")
    settle(answers)
    waitFor(function() { return page.page.state === "" && page.page.notesNone !== "" }, 2000, "the read lands")
    var shown = whatsNew(page)
    log.compare([shown.sentence, shown.notes, shown.link, shown.order],
      ["No release is newer than the one installed.", [["v2", false]], "", true],
      "the sentence, then v2's own note unfolded, in that order, and no link after it")
    var note = child("note_n/0", page)
    log.compare(child("noteText", note).text, "Fixes the pull timer.\nBars load faster.", "v2's notes, whole")
    if (!mouse) {
      // `m` is the Updates notes' alone now (omad-8c50i.89): on a page it opens nothing.
      var detached = Quickshell.detachedCommands.length
      key("m")
      log.compare([Quickshell.detachedCommands.length - detached, closed, frame.opened, frame.current.page.name],
        [0, 0, true, "Foo"], "m opens nothing on the page")
    }
    log.sees("Foo's page, What's new")

    log.step("v2's note folds, then shows all again")
    note = child("note_n/0", page)
    if (mouse) {
      wheelTo(note)
      click(note)
    } else {
      walkTo(page.page.notes[0].index)
      key(Qt.Key_Return)
    }
    waitFor(function() { return page.page.notes[0].folded }, 2000, "folded")
    log.compare(whatsNew(page).notes, [["v2", true]], "v2 folded to its first line")
    if (mouse) click(child("note_n/0", page))
    else key(Qt.Key_Return)
    waitFor(function() { return !page.page.notes[0].folded }, 2000, "shown all")
    log.compare(whatsNew(page).notes, [["v2", false]], "v2 whole again")
    log.compare(ran("apply").length + ran("install").length, 0, "a note runs nothing")
    log.sees("Foo's page, v2's note")

    log.step("Foo behind: the newer release's notes, no sentence")
    if (mouse) click(child("backButton"))
    else key(Qt.Key_Escape)
    waitFor(function() { return frame.topPage === null }, 2000, "back on Addons")
    log.note("Foo's page read again, answered as when Foo was behind (the changelog fixture)")
    answers.info = the("changelog")
    page = openAddon("Foo", mouse)
    settle(answers)
    waitFor(function() { return page.page.state === "" && page.page.notes.length > 0 }, 2000, "the read lands")
    shown = whatsNew(page)
    log.compare([shown.sentence, shown.notes, shown.link], ["", [["v2", false]], ""],
      "v2's notes, newer than the installed release, and no link")
    log.sees("Foo's page, behind")

    log.step("Search: BugGrabber's page, from WowAce, says why it has no notes")
    if (mouse) click(child("backButton"))
    else key(Qt.Key_Escape)
    waitFor(function() { return frame.topPage === null }, 2000, "back on Addons")
    if (mouse) click(child("tab_search"))
    else key("3")
    settle(answers)
    answers.search = the("search-catalog")
    answers.info = the("info-wowace")
    searchFor("bug", mouse, answers)
    page = openResult("BugGrabber", mouse)
    settle(answers)
    waitFor(function() { return page.page.state === "" && page.page.notesNone !== "" }, 2000, "the read lands")
    shown = whatsNew(page)
    log.compare([shown.sentence, shown.notes, shown.link], ["Its source has no release notes.", [], ""],
      "why there are none, and no link")
    log.compare(closed, 0, "the panel stayed open: no page sent the player to the browser")
    log.sees("BugGrabber's page, What's new")
  }

  function test_j13_whats_new_by_keys_540() { journeyWhatsNew(540, false) }
  function test_j13_whats_new_by_keys_400() { journeyWhatsNew(400, false) }
  function test_j13_whats_new_by_mouse_540() { journeyWhatsNew(540, true) }
  function test_j13_whats_new_by_mouse_400() { journeyWhatsNew(400, true) }

  // ---- J21: a version for a quick test, left unpinned (omad-8c50i.87)

  // Foo's Versions scene (versions_fixtures) as `status` and `list` name it: its page's
  // read, its releases, and History as `history` names it.
  function versionsScene(status, list, history) {
    var answers = quiet(status)
    answers.list = the(list)
    answers.history = the(history || "history-empty")
    answers.info = the("changelog")
    answers.releases = the("versions-releases")
    return answers
  }

  // The chips of the open Versions' release line `version`, or null with no such line.
  function releaseChips(page, version) {
    var line = page.page.versions.lines.filter(function(l) { return l.kind === "release" && l.title === version })[0]
    return line ? line.chips.map(function(c) { return c.text }) : null
  }

  function journeyQuickTestOfAVersion(width, mouse) {
    journal("J21 a version for a quick test, left unpinned", width, mouse)
    log.step("Addons: Foo, on its betas at v3")
    var answers = versionsScene("versions-status", "versions-list-beta")
    begin(width, answers)
    if (mouse) click(child("tab_installed"))
    else key("2")
    settle(answers)
    var foo = frame.currentView.rows.filter(function(r) { return r.name === "Foo" })
    log.compare(foo.length, 1, "Foo's one row")
    log.note("Foo's row: " + foo[0].meta)
    log.sees("the Addons view")

    log.step("its page: Versions on Retail")
    var page = openAddon("Foo", mouse)
    settle(answers)
    waitFor(function() { return page.page.state === "" }, 2000, "the page's read lands")
    var retail = child("clientLine_retail", page)
    if (mouse) pointAt(retail)
    else walkTo(0)
    log.note("Retail's buttons: " + shownOn(retail).join(", "))
    // At 400 px a cursored line shows its first button alone (AddonRow's shownActions),
    // here Pin: Versions by mouse is clicked at 540, and opened by `v` at 400, as in J12.
    if (mouse && !retail.narrow) click(child("action_versions", retail))
    else key("v")
    var read = null
    waitFor(function() {
      read = runningOf("info")
      return read !== null && words(read.command).indexOf("--releases") !== -1
    }, 2000, "its releases are read")
    log.compare(words(read.command), ["info", "--releases", "--", "gh:o/foo"], "the releases read")
    settle(answers)
    waitFor(function() { return page.page.versions.open && page.page.versions.state === "" }, 2000, "its releases land")
    log.compare(["v3", "v2", "v1"].map(function(v) { return releaseChips(page, v) }), [["installed"], [], []],
      "v3 installed, v2 and v1 to choose")
    log.sees("Foo's Versions on Retail")

    log.step("v1: previewed, the sheet says it stays unpinned; Yes")
    var v1 = child("versionLine_r/v1", page)
    if (mouse) {
      wheelTo(v1)
      pointAt(v1)
      click(child("action_enter", v1))
    } else {
      walkTo(page.page.versions.lines.filter(function(l) { return l.title === "v1" })[0].index)
      key(Qt.Key_Return)
    }
    var preview = answerChange("install", "versions-install-preview")
    log.verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(preview.command), ["install", "-t", "retail", "--version=v1", "--no-pin", "--", "gh:o/foo"], "v1, unpinned")
    var s = sheet()
    noCommandLine(Model.dialogText(s))
    log.compare([child("planLead").text].concat(effectLines(s)), ["This takes Foo on Retail from v3 back to v1.",
      "Not pinned: the next update brings back the newest version."], "what the install does, and that it stays unpinned")
    log.compare(ran("apply").length, 0, "nothing runs before Yes")
    log.sees("the plan sheet")
    confirmSheet(mouse)
    answerChange("apply", "versions-install-apply")

    log.step("the question: Pin Foo at v1? Not now")
    var ask = sheet()
    var planSheet = child("planSheet")
    log.compare([ask.title, child("planLead", planSheet).text, child("sheetConfirm", planSheet).text, child("sheetCancel", planSheet).text],
      ["Pin Foo at v1?", "Pinned, it stays at this version until you unpin it.", "Pin it", "Not now"], "the question, and its two answers")
    noCommandLine(Model.dialogText(ask))
    // The panel reads again what the install changed, under the question.
    var unpinned = versionsScene("versions-status", "versions-list-unpinned", "versions-history")
    settle(unpinned)
    log.sees("the question")
    var toastLine = findChild(frame, "toastLine")
    var said = toastLine ? toastLine.text : ""
    if (mouse) click(child("sheetCancel", planSheet))
    else {
      waitFor(function() { return planSheet.keyItem.activeFocus }, 2000, "the question has the keys")
      key("n")
    }
    waitFor(function() { return !planSheet.opened }, 2000, "Not now closes it")
    settle(unpinned)
    log.compare([ran("pin").length, service.lastError, service.confirm], [0, null, null], "nothing pinned, nothing failed, no sheet")
    log.compare(toastLine ? toastLine.text : "", said, "nothing said of it")
    waitFor(function() { return JSON.stringify(releaseChips(page, "v1")) === JSON.stringify(["installed"]) }, 2000,
      "v1 installed, unpinned")
    log.compare(["v3", "v2", "v1"].map(function(v) { return releaseChips(page, v) }), [[], [], ["installed"]], "v1 installed, no pin")
    log.sees("Foo's page, v1 installed")

    log.step("Updates after a check: Foo's v3 waiting")
    if (mouse) click(child("backButton"))
    else key(Qt.Key_Escape)
    waitFor(function() { return frame.topPage === null }, 2000, "back on Addons")
    if (mouse) click(child("tab_updates"))
    else key("1")
    settle(unpinned)
    if (mouse) click(child("checkButton"))
    else key("c")
    answerChange("outdated", "versions-check")
    var behind = versionsScene("versions-status-behind", "versions-list-behind", "versions-history")
    settle(behind)
    waitFor(function() { return frame.currentView.rows.length === 1 }, 2000, "one row in Updates")
    var row = frame.currentView.rows[0]
    log.note("Foo's row: " + row.meta)
    noCommandLine(row.meta)
    log.compare([row.name, row.kind, row.fromVersion, row.toVersion, row.pinned], ["Foo", "update", "v1", "v3", false],
      "Foo's update from v1 to v3, waiting, unpinned")
    log.sees("the Updates view, Foo's v3 waiting")
  }

  function test_j21_a_version_for_a_quick_test_by_keys_540() { journeyQuickTestOfAVersion(540, false) }
  function test_j21_a_version_for_a_quick_test_by_keys_400() { journeyQuickTestOfAVersion(400, false) }
  function test_j21_a_version_for_a_quick_test_by_mouse_540() { journeyQuickTestOfAVersion(540, true) }
  function test_j21_a_version_for_a_quick_test_by_mouse_400() { journeyQuickTestOfAVersion(400, true) }

  // ---- J22 every client's take-over at once (omad-take-over-follow-ups-hh9z7.1)

  function journeyTakeOverAll(width, mouse) {
    journal("J22 every client's take-over at once", width, mouse)
    log.step("Updates: nothing managed on two clients")
    var answers = quiet("status-adoptable-clients")
    answers.list = the("list-adoptable-clients")
    begin(width, answers)
    if (mouse) click(child("tab_updates"))
    else key("1")
    settle(answers)
    var empty = child("stateEmpty", frame.currentView)
    log.compare([frame.view, empty.visible], ["updates", true], "Updates' empty state")
    log.verify(/^No addons managed yet\./.test(empty.sentence), "the take-over sentence: " + empty.sentence)
    log.sees("Updates, nothing managed")

    log.step("See what can be taken over: Issues, on Take over all")
    if (mouse) click(child("emptyAction", empty))
    else key(Qt.Key_Return)
    log.compare(frame.view, "issues", "Issues")
    settle(answers)
    var offers = frame.currentView.rows.filter(function(r) { return !!r.go && r.go.kind === "adopt" })
    log.compare(offers.map(function(r) { return [r.target, r.title, r.fixLabel] }),
      [["", "3 addons on 2 clients were installed by hand or by another addon manager.", "Take over all"]],
      "one take-over for both clients")
    log.compare([frame.cursorActive, frame.cursor], [true, offers[0].index], "the cursor on it")
    log.sees("Issues' Take over all")

    log.step("Take over all: one plan sheet for both clients")
    if (mouse) {
      laidOut()
      click(child("issueButton_fix", child("issueRow_" + offers[0].index, frame.currentView)))
    } else {
      key(Qt.Key_Return)
    }
    var preview = answerChange("adopt", "adopt-all-preview")
    var argv = words(preview.command)
    log.verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    log.verify(argv.indexOf("--apply") !== -1 && argv.indexOf("-t") === -1 && argv.indexOf("--target") === -1,
      "every client's take-over: " + argv.join(" "))
    var s = sheet()
    log.compare(s.title, "Take over 3 addons on 2 clients?", "the plan sheet's title")
    // Each client's addons under its name (the sheet's own sentence names omaddons, so
    // it is read, not searched for a command line).
    var said = Model.dialogText(s)
    log.verify(said.indexOf("Classic Era\nFoo v1") !== -1 && said.indexOf("Retail\nBar v1") !== -1,
      "each client's addons under its name: " + said)
    log.compare(ran("apply").length, 0, "nothing runs before Yes")
    log.sees("the take-over's plan sheet")

    log.step("Yes: taken over on both clients")
    confirmSheet(mouse)
    answerChange("apply", "adopt-all-apply")
    log.compare(resultLine(), "Took over 3 addons on 2 clients", "the result")
    log.sees("the result")

    log.step("Addons: what was taken over, on each client")
    var after = quiet("status-adopted-clients")
    after.list = the("list-adopted-clients")
    settle(after)
    if (mouse) click(child("tab_installed"))
    else key("2")
    settle(after)
    waitFor(function() { return frame.currentView.rows.length === 3 }, 2000, "three rows in Addons")
    log.compare(frame.currentView.rows.map(function(r) { return r.target + ": " + r.name }),
      ["era: Foo", "retail: Bar", "retail: Foo"], "Foo on Classic Era; Bar and Foo on Retail")
    log.sees("the Addons view, every addon taken over")
  }

  function test_j22_every_clients_take_over_by_keys_540() { journeyTakeOverAll(540, false) }
  function test_j22_every_clients_take_over_by_keys_400() { journeyTakeOverAll(400, false) }
  function test_j22_every_clients_take_over_by_mouse_540() { journeyTakeOverAll(540, true) }
  function test_j22_every_clients_take_over_by_mouse_400() { journeyTakeOverAll(400, true) }

  // ---- J23 one addon left alone, then asked about again (omad-take-over-follow-ups-hh9z7.4)

  // The take-over Issues suggests, as its row says it.
  function takeOverOffer() {
    return frame.currentView.rows.filter(function(r) { return !!r.go && r.go.kind === "adopt" }).map(function(r) { return r.title })
  }

  // The cursor on row `i`, by the down key (and the first press only shows it).
  function cursorDownTo(i) {
    for (var press = 0; press <= i && !(frame.cursorActive && frame.cursor === i); press++) key("j")
    log.compare([frame.cursorActive, frame.cursor], [true, i], "the cursor on row " + i)
  }

  function journeyLeaveOneAlone(width, mouse) {
    journal("J23 one addon left alone, then asked about again", width, mouse)
    log.step("Addons: what omaddons doesn't manage, after each client's own")
    var answers = quiet("status-unmanaged")
    answers.list = the("list-unmanaged")
    begin(width, answers)
    var open = function(view, tab) {
      if (mouse) click(child("tab_" + view))
      else key(tab)
      settle(answers)
    }
    var said = function() { return frame.currentView.rows.map(function(r) { return r.target + ": " + r.name }) }
    var rowButton = function(name, i) {
      var button = child("rowButton_" + name, frame.currentView.rowItem(i))
      wheelTo(button)
      click(button)
    }
    open("installed", "2")
    log.compare(said(), ["era: Foo", "retail: Baz", "retail: DBM", "retail: Loose", "retail: MyAddon"], "the rows")
    log.sees("the Addons view, with what omaddons doesn't manage")

    log.step("Don't ask again on MyAddon: the result says it stays as it is")
    if (mouse) {
      rowButton("leave_alone", 4)
    } else {
      cursorDownTo(4)
      key("n")
    }
    var ignored = answerChange("ignore", "unmanaged-ignore")
    log.compare(words(ignored.command), ["ignore", "-t", "retail", "--", "MyAddon"], "MyAddon left alone, with no sheet")
    waitFor(function() { return !!frame.toastView && frame.toastView.kind === "result" }, 2000, "a result shows")
    log.compare(child("toastLine").text, "omaddons won't ask about MyAddon again. It stays as it is, unmanaged.", "the result")
    log.sees("the result")

    log.step("Issues: one addon fewer to take over")
    answers = quiet("status-left-alone")
    answers.list = the("list-left-alone")
    settle(answers)
    open("issues", "5")
    log.compare(takeOverOffer(), ["2 addons on 2 clients were installed by hand or by another addon manager."], "the take-over suggested")

    log.step("Addons: Left alone, opened")
    open("installed", "2")
    log.compare(said(), ["era: Foo", "retail: Baz", "retail: DBM", "retail: Loose", "retail: Left alone (1)"], "the group closed")
    if (mouse) {
      var title = child("leftAloneTitle", frame.currentView.rowItem(4))
      wheelTo(title)
      click(title)
    } else {
      cursorDownTo(4)
      key(Qt.Key_Return)
    }
    log.compare(said().slice(4), ["retail: Left alone (1)", "retail: MyAddon"], "the group open")
    log.sees("Left alone, open")

    log.step("Ask again on MyAddon: Issues offers it with the others again")
    if (mouse) {
      rowButton("ask_again", 5)
    } else {
      cursorDownTo(5)
      key(Qt.Key_Return)
    }
    var asked = answerChange("unignore", "unmanaged-unignore")
    log.compare(words(asked.command), ["unignore", "-t", "retail", "--", "MyAddon"], "asked about again, with no sheet")
    waitFor(function() { return child("toastLine").text === "omaddons will ask about MyAddon again." }, 2000, "the result shows")
    answers = quiet("status-unmanaged")
    answers.list = the("list-unmanaged")
    settle(answers)
    log.compare(said().slice(2), ["retail: DBM", "retail: Loose", "retail: MyAddon"], "back among the others")
    open("issues", "5")
    log.compare(takeOverOffer(), ["3 addons on 2 clients were installed by hand or by another addon manager."], "the take-over suggested")
    log.sees("Issues, MyAddon counted again")
  }

  function test_j23_one_addon_left_alone_by_keys_540() { journeyLeaveOneAlone(540, false) }
  function test_j23_one_addon_left_alone_by_keys_400() { journeyLeaveOneAlone(400, false) }
  function test_j23_one_addon_left_alone_by_mouse_540() { journeyLeaveOneAlone(540, true) }
  function test_j23_one_addon_left_alone_by_mouse_400() { journeyLeaveOneAlone(400, true) }

  // ---- J24 an addon removed, then put back: two sheets, one style (omad-8c50i.88)

  function journeyRemoveThenUndo(width, mouse) {
    journal("J24 an addon removed, then put back", width, mouse)
    var folders = ["DBM-Core", "DBM-GUI", "DBM-StatusBarTimers", "DBM-Test"]
    // What a sheet says: its title, its lead, how many items it lists, the lines under
    // its lead, and its two buttons.
    var says = function(s) {
      noCommandLine(Model.dialogText(s))
      var planSheet = child("planSheet")
      return [s.title, child("planLead", planSheet).text, s.items.length, effectLines(s),
        child("sheetCancel", planSheet).text, child("sheetConfirm", planSheet).text.slice(3)]
    }
    var named = function() { return frame.currentView.rows.map(function(r) { return r.name }) }
    log.step("Addons: remove DBM, previewed in the plan sheet")
    var answers = quiet("removal-status")
    answers.list = the("removal-list")
    answers.history = the("history-empty")
    begin(width, answers)
    if (mouse) click(child("tab_installed"))
    else key("2")
    settle(answers)
    var at = rowWhere("name", "DBM")
    log.verify(at >= 0, "DBM is listed: " + named())
    var row = toRow(at, mouse)
    // At 400 px a cursored row shows its first button alone, so x removes by mouse too.
    if (mouse && !row.narrow) click(child("action_remove", row))
    else key("x")
    var preview = answerChange("remove", "removal-preview")
    log.verify(preview.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(words(preview.command), ["remove", "-t", "retail", "--", "DBM"], "DBM, on Retail")
    log.compare(says(sheet()), ["Remove DBM from Retail?", "This removes DBM 12.1.26 and its 4 folders from Retail. Undo brings them back.", 0, [],
      "Cancel", "Remove DBM"], "the removal's sheet")
    log.sees("the removal's plan sheet")
    log.compare(ran("apply").length, 0, "nothing runs before Yes")

    log.step("its Details: the four folders")
    log.compare(detailLines(mouse), folders.map(function(f) { return "Removes the folder " + f + ". Undo brings it back." }), "each folder")

    log.step("Yes: removed")
    confirmSheet(mouse)
    var removed = answerChange("apply", "removal-apply")
    log.compare(words(removed.command), ["apply", planOf("removal-preview")], "the preview's plan")
    log.compare(resultLine(), "Removed DBM from Retail", "the result")
    answers = quiet("removal-status-after")
    answers.list = the("removal-list-after")
    answers.history = the("removal-history")
    settle(answers)
    log.compare(rowWhere("name", "DBM"), -1, "DBM is gone from Addons")
    log.sees("Addons, DBM gone")

    log.step("History: undo that removal, previewed in the plan sheet")
    if (mouse) click(child("tab_history"))
    else key("7")
    settle(answers)
    var line = rowWhere("title", "Removed DBM")
    log.verify(line >= 0, "the removal is listed")
    toRow(line, mouse)
    if (mouse) {
      click(rowTarget(line))
      waitFor(function() { return frame.topPage !== null }, 2000, "the change's page opens")
      click(child("pageUndo_0", frame.current))
    } else keys("Ctrl+Z")
    var undo = answerChange("undo", "removal-undo-preview")
    log.verify(undo.command.indexOf("--dry-run") !== -1, "a preview first")
    log.compare(says(sheet()), ["Undo removing DBM?", "This puts DBM 12.1.26 back on Retail.", 0, [], "Cancel", "Put back DBM"],
      "the undo's sheet, as the removal's")
    log.sees("the undo's plan sheet")

    log.step("its Details: the four folders again")
    log.compare(detailLines(mouse), ["Undoes the change. Redo, in History, makes it again."].concat(folders.map(function(f) {
      return "Puts back the folder " + f + " as it was."
    })), "each folder")

    log.step("Yes: DBM is back")
    confirmSheet(mouse)
    var undone = answerChange("apply", "removal-undo-apply")
    log.compare(words(undone.command), ["apply", planOf("removal-undo-preview")], "the undo's plan")
    resultLine()
    answers = quiet("removal-undone-status")
    answers.list = the("removal-undone-list")
    answers.history = the("removal-undone-history")
    settle(answers)
    if (mouse) click(child("tab_installed"))
    else key("2")
    settle(answers)
    log.verify(rowWhere("name", "DBM") >= 0, "DBM is listed again: " + named())
    log.sees("Addons, DBM back")
  }

  function test_j24_an_addon_removed_then_put_back_by_keys_540() { journeyRemoveThenUndo(540, false) }
  function test_j24_an_addon_removed_then_put_back_by_keys_400() { journeyRemoveThenUndo(400, false) }
  function test_j24_an_addon_removed_then_put_back_by_mouse_540() { journeyRemoveThenUndo(540, true) }
  function test_j24_an_addon_removed_then_put_back_by_mouse_400() { journeyRemoveThenUndo(400, true) }
}
