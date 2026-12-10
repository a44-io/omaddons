import QtQuick
import QtTest
import Quickshell
import "../.."
import "../../Model.js" as Model
import "Versions.js" as Versions
import "Fixtures.js" as Fixtures

// The restore chooser over the frame (pipeline step 4, 1n2p.29), against a stub service:
// opened from a Backups row's `r`, from Installed's and Errors' `r` and from a backup's
// page; nothing listed until the client's `-v` read says whose settings each backup
// holds (omad-8c50i.62); from an addon, the newest backup holding the addon's own
// settings first (J6: `r`, Enter, `y`), the backup a choice of its own saying what each
// holds, and Clear where a backup holds none of them; from a backup, one addon's settings
// (from its own list, a folder by `folder:`) or all of them with what else that changes,
// the one it holds by name, and all of them straight to their preview when it holds no
// addon's; "Quit Retail first" and nothing restored while the client runs; a failed read
// keeping the chooser; Esc going back a step, then closing; and the footer's buttons for
// a restore whose folders changed owner. `r` opens it only where `list -v` says there is
// something to restore, and otherwise says why (omad-8c50i.74).
TestCase {
  id: testCase
  name: "Chooser"
  when: windowShown
  visible: true
  width: 600
  height: 720

  property var svc: null
  property var view: null

  readonly property string newer: "01RET00000000000000000000B"
  readonly property string older: "01RET00000000000000000000A"

  function backup(id, at) {
    return { "id": id, "created_at": at, "captured_at": at, "kind": "manual", "trigger": null, "files": 5, "bytes": 1218,
      "reflinked": "none", "client_running": false, "unsettled": 0, "consistency": "stable", "integrity": "metadata_only",
      "verified_at": null, "baseline": null, "restorable": true, "qualifying": true, "busy": false }
  }

  // Retail's two backups, newest first; with `held` (per backup, its `addons` and
  // `settings` as `backup list -v` gives them), its `-v` read.
  function listing(held) {
    var b = [backup(newer, "2099-12-31T22:00:00Z"), backup(older, "2099-12-30T00:00:00Z")]
    for (var i = 0; held && i < b.length; i++) {
      b[i].addons = held[i].addons
      b[i].settings = held[i].settings
    }
    return Model.reduceBackups({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": "backup list",
      "exit_code": 0, "partial": false, "warnings": [], "commands": [],
      "data": { "targets": [{ "target": { "id": "retail" }, "auto": null, "bytes": 2436, "free_bytes": 1073741824, "shown": 2, "total": 2, "backups": b }] } })
  }

  // A backup's record and `settings` entry for WeakAuras at `version`.
  function recorded(version) { return [{ "name": "WeakAuras", "folders": ["WeakAuras"], "version": version }] }
  function wa(version) { return { "addon": "WeakAuras", "folders": ["WeakAuras"], "folders_from": "backup", "captured_version": version } }

  // Both backups hold WeakAuras's settings: 5.20.0's, then 5.19.2's.
  function bothHold() {
    return [{ "addons": recorded("5.20.0"), "settings": [wa("5.20.0")] }, { "addons": recorded("5.19.2"), "settings": [wa("5.19.2")] }]
  }

  // Retail's -v read answered with `held`.
  function detail(held) {
    return { "selection": { "target": "retail" }, "data": listing(held) }
  }

  function fixture(name) {
    return JSON.parse(Fixtures.text(name))
  }

  // The restore scene's real `list -v` (omad-8c50i.74): WeakAuras backed up and saved,
  // !BugGrabber neither, Foo's folder held by the backup.
  function listRestore() {
    svc.lists = Model.reduceList(fixture("list-restore"))
  }

  // The Errors view's cursor on the row of `addon`, from `errors-restore` (WeakAuras,
  // Foo, Bar and the game's own code).
  function onErrorOf(addon) {
    listRestore()
    svc.errors = Model.reduceErrors(fixture("errors-restore"))
    keyClick("4")
    var rows = findChild(view, "content").item.rows
    var at = -1
    for (var i = 0; i < rows.length; i++) if (rows[i].addon === addon) at = i
    verify(at >= 0, addon + "'s error is listed")
    for (var j = 0; j <= at; j++) keyClick("j")
    compare(rows[view.cursor].addon, addon)
  }

  // The Addons view's cursor on WeakAuras (after Details by name, 1n2p.22: the first j
  // highlights Details, the second WeakAuras), with WeakAuras' `settingsSaved` set to
  // `saved` in the list when it is a boolean (omad-8c50i.74's field).
  function onWeakAuras(saved) {
    if (typeof saved === "boolean") {
      var lists = JSON.parse(JSON.stringify(svc.lists))
      lists.targets[0].addons.forEach(function(a) { if (a.name === "WeakAuras") a.settingsSaved = saved })
      svc.lists = lists
    }
    keyClick("2")
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    compare(findChild(view, "content").item.rows[view.cursor].name, "WeakAuras")
  }

  Component {
    id: serviceComponent
    QtObject {
      property string phase: "ok"
      readonly property bool canAct: phase === "ok"
      property var summary: null
      property var targets: [{ "id": "retail", "displayName": "Retail", "running": false, "runningUnknown": false, "clientDir": "/games/retail",
        "updates": null, "issues": [] }]
      property var lastChange: null
      property var action: null
      property string queuedAction: ""
      property var lastResult: null
      property var lastError: null
      property var confirm: null
      property string incompatibleText: ""
      property string unreachableText: ""
      property string binary: "/opt/omaddons-fixture/omaddons"
      property string requestedView: ""
      property var lists: null
      property var errors: null
      property var statusWarnings: []
      property var backups: null
      property var backupsDetail: null

      property var runs: []
      property var detailReads: []
      property int detailClears: 0
      property var folders: []

      function run(name, slots, label) { runs = runs.concat([[name, slots, label]]); return "" }
      function runCliArgv(argv, label) { return "" }
      function readView(view) {}
      function readDue(resource) { return false }
      function readBackupsDetail(target) { detailReads = detailReads.concat([target]) }
      function clearBackupsDetail() { detailClears++; backupsDetail = null }
      function restoreFolder(addon) { folders = folders.concat([addon]); return "" }
      // An addon's page (1n2p.23): its own read, answered with nothing.
      property var addonInfo: null
      property var history: null
      function readAddonInfo(ref) { return true }
      function clearAddonInfo() { addonInfo = null }
      function readHistory() { return true }
      function check() {}
      function refresh() {}
      function confirmYes() { return "" }
      function confirmNo() {}
      function dismissErrors(plan) { return "" }
    }
  }

  Component {
    id: frameComponent
    PanelView {
      width: 540
      height: 700
    }
  }

  function init() {
    svc = serviceComponent.createObject(testCase)
    svc.backups = listing(false)
    svc.lists = Model.reduceList({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": "list", "exit_code": 0,
      "partial": false, "warnings": [], "commands": [], "data": { "targets": [{ "id": "retail", "key": "k", "label": "retail", "counts": { "unmanaged": 0 },
        "addons": [{ "name": "WeakAuras", "version": "5.20.0", "ref": "gh:o/WeakAuras", "pinned": false, "state": "ok", "reason": "explicit",
          "required_by": [], "orphan": false, "latest": { "version": "5.20.0", "status": "current" }, "folders": ["WeakAuras"],
          "drift": { "state": "clean" } },
          { "name": "Details", "version": "1", "ref": "wowi:1", "pinned": false, "state": "ok", "reason": "explicit",
          "required_by": [], "orphan": false, "latest": { "version": "1", "status": "current" }, "folders": ["Details"],
          "drift": { "state": "clean" } }] }] } })
    view = frameComponent.createObject(testCase, { "svc": svc })
    view.opened = true
    view.nowMs = Date.parse("2100-01-01T00:00:00Z")
    view.focusItem.forceActiveFocus()
    tryVerify(function() { return view.focusItem.activeFocus })
  }

  function cleanup() {
    view.destroy()
    svc.destroy()
    view = null
    svc = null
  }

  function chooser() {
    return findChild(view, "chooser")
  }

  function json(value) {
    return JSON.stringify(value)
  }

  function when(iso) {
    return Model.whenText(iso, view.nowMs)
  }

  // The real `backup list` and its `-v` read: the backup holds WeakAuras's settings and
  // Foo's folder, so it offers one addon's settings or all of them.
  function test_from_a_backup_one_addon_or_all_and_all_says_what_else_it_changes() {
    svc.backups = Model.reduceBackups(fixture("backups"))
    var b = svc.backups.targets[0].backups[0]
    keyClick("6")
    keyClick("r")
    var c = chooser()
    verify(c.opened)
    tryVerify(function() { return findChild(c, "sheetKeys").activeFocus })
    compare(json(svc.detailReads), json(["retail"]))
    // Nothing to choose until the read says whose settings it holds.
    compare([json(c.choiceTexts), findChild(c, "chooserEmpty").text], ["[]", "Reading backups…"])
    svc.backupsDetail = { "selection": { "target": "retail" }, "data": Model.reduceBackups(fixture("backups-detail")) }
    compare([c.title, findChild(c, "chooserFrom").text, c.choice], ["Restore on Retail", "From: " + when(b.capturedAt) + " · made by you", 0])
    compare(json(c.choiceTexts), json(["One addon's settings", "All of Retail's settings"]))
    compare(findChild(findChild(c, "restoreChoice_1"), "choiceNote").text, "Your game options, keybindings, macros, chat and every addon's settings")
    verify(!findChild(c, "chooserNote").visible)
    // Behind the chooser the frame does nothing, and `y` chooses nothing.
    keyClick("b")
    keyClick("y")
    compare(svc.runs.length, 0)
    keyClick("j")
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[0]), json(["restore", { "target": "retail", "backup": b.id }, "Restore all of Retail's settings"]))
    verify(!c.opened)
    compare(svc.detailClears, 1)
    tryVerify(function() { return findChild(view, "keyCatcher").activeFocus })
  }

  // Its own `settings`, never !BugGrabber, which it recorded without any (finding 16), nor
  // an addon managed now that it holds nothing of (Details).
  function test_one_addons_settings_asks_which_addon_from_the_backups_own_list() {
    svc.backups = Model.reduceBackups(fixture("backups"))
    var b = svc.backups.targets[0].backups[0]
    keyClick("6")
    keyClick("r")
    var c = chooser()
    svc.backupsDetail = { "selection": { "target": "retail" }, "data": Model.reduceBackups(fixture("backups-detail")) }
    keyClick(Qt.Key_Return)
    compare([c.step, c.title], ["addon", "Whose settings, on Retail?"])
    compare(json(c.choiceTexts), json(["Foo", "WeakAuras 5.19.2"]))
    compare(findChild(findChild(c, "restoreChoice_0"), "choiceNote").text, "A folder omaddons doesn't manage")
    verify(!findChild(findChild(c, "restoreChoice_1"), "choiceNote").visible)
    keyClick(Qt.Key_Escape)
    compare(c.step, "scope", "Esc goes back a step")
    keyClick(Qt.Key_Return)
    keyClick("j")
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[0]), json(["restore_addon", { "target": "retail", "addon": "WeakAuras", "backup": b.id }, "Restore WeakAuras' settings"]))
  }

  // A folder omaddons doesn't manage previews exactly that folder.
  function test_a_folder_choice_previews_by_folder() {
    svc.backups = Model.reduceBackups(fixture("backups"))
    var b = svc.backups.targets[0].backups[0]
    keyClick("6")
    keyClick("r")
    svc.backupsDetail = { "selection": { "target": "retail" }, "data": Model.reduceBackups(fixture("backups-detail")) }
    keyClick(Qt.Key_Return)
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[0]), json(["restore_addon", { "target": "retail", "addon": "folder:Foo", "backup": b.id }, "Restore Foo's settings"]))
    var argv = Model.buildArgv(svc.runs[0][0], svc.runs[0][1], { "binary": "/opt/omaddons", "label": svc.runs[0][2], "preview": true }).argv
    compare(json(argv.slice(argv.indexOf("--dry-run"))), json(["--dry-run", "backup", "restore", "-t", "retail", "--addon=folder:Foo", "--", b.id]))
  }

  // Finding 12: a backup of the game's own settings and no addon's. From its row's `r`
  // the chooser says it reads, then runs the whole restore's preview and closes, never
  // asking; from its page, whose read is in, no chooser opens at all. While its client
  // runs, the chooser stays to say so and runs nothing.
  function test_a_backup_with_only_the_games_settings_goes_straight_to_its_sheet() {
    svc.targets = svc.targets.concat([{ "id": "era", "displayName": "Classic Era", "running": false, "runningUnknown": false,
      "clientDir": "/games/era", "updates": null, "issues": [] }])
    svc.backups = Model.reduceBackups(fixture("chooser-backups"))
    var only = Model.reduceBackups(fixture("backup-game-only-detail"))
    var id = only.targets[0].backups[0].id
    var answered = { "selection": { "target": "era" }, "data": only }
    keyClick("6")
    var rows = findChild(view, "content").item.rows
    var at = -1
    for (var i = 0; i < rows.length; i++) if (rows[i].id === id) at = i
    verify(at >= 0, "the game-only backup is listed")
    view.cursor = at
    view.cursorActive = true
    keyClick("r")
    var c = chooser()
    verify(c.opened)
    compare([json(c.choiceTexts), findChild(c, "chooserEmpty").text, svc.runs.length], ["[]", "Reading backups…", 0])
    compare(json(svc.detailReads), json(["era"]))
    svc.backupsDetail = answered
    tryVerify(function() { return !c.opened }, 1000, "the chooser closes by itself")
    compare(json(svc.runs), json([["restore", { "target": "era", "backup": id }, "Restore all of Classic Era's settings"]]))
    compare(svc.detailClears, 1)
    tryVerify(function() { return findChild(view, "keyCatcher").activeFocus })
    // From its page: Restore settings opens no chooser.
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    compare(page.backupId, id)
    svc.backupsDetail = answered
    keyClick("r")
    verify(!c.opened, "no chooser over the page")
    compare(svc.runs.length, 2)
    compare(json(svc.runs[1]), json(svc.runs[0]))
    // Its client running: the chooser stays and says so; nothing runs.
    svc.targets = [svc.targets[0], Object.assign({}, svc.targets[1], { "running": true })]
    keyClick("r")
    verify(c.opened)
    compare([findChild(c, "chooserBlocked").text, json(c.choiceTexts)], ["Quit Classic Era first.", json(["All of Classic Era's settings"])])
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, 2)
    keyClick(Qt.Key_Escape)
    verify(!c.opened)
  }

  // One addon's settings held: named in the first step, previewed by one Enter.
  function test_one_held_addon_is_named_in_the_first_step() {
    keyClick("6")
    keyClick("r")
    var c = chooser()
    svc.backupsDetail = detail([{ "addons": recorded("5.19.2"), "settings": [wa("5.19.2")] }, { "addons": [], "settings": [] }])
    compare(json(c.choiceTexts), json(["WeakAuras' settings (written by 5.19.2)", "All of Retail's settings"]))
    compare(c.choice, 0)
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[0]), json(["restore_addon", { "target": "retail", "addon": "WeakAuras", "backup": newer }, "Restore WeakAuras' settings"]))
    verify(!c.opened)
  }

  // Whose settings it holds couldn't be read: one addon's restore may exist, so the
  // chooser stays, says why only all of them are offered, and runs nothing until Enter.
  function test_a_failed_read_keeps_the_chooser() {
    keyClick("6")
    keyClick("r")
    var c = chooser()
    svc.backupsDetail = { "selection": { "target": "retail" }, "data": null, "failed": "the read failed" }
    wait(50)
    verify(c.opened)
    compare(json(c.choiceTexts), json(["All of Retail's settings"]))
    verify(findChild(c, "chooserNote").visible)
    compare(findChild(c, "chooserNote").text, "Couldn't read which addons' settings it holds.")
    compare(svc.runs.length, 0)
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[0]), json(["restore", { "target": "retail", "backup": newer }, "Restore all of Retail's settings"]))
  }

  // Design doc J6: `r` on the addon, Enter ("WeakAuras' settings", first), then `y`; on
  // the newest backup holding them, past a newer one that holds none.
  function test_installed_r_opens_on_the_newest_backup_with_the_addons_own_settings_first() {
    listRestore()
    onWeakAuras()
    keyClick("r")
    var c = chooser()
    verify(c.opened)
    compare([c.step, c.addon, c.origin, c.title], ["scope", "WeakAuras", "addon", "Restore WeakAuras' settings on Retail"])
    compare(json(svc.detailReads), json(["retail"]))
    compare([json(c.choiceTexts), findChild(c, "chooserEmpty").text], ["[]", "Reading backups…"])
    // A -v read for another client is not this chooser's.
    var held = [{ "addons": recorded("5.20.0"), "settings": [] }, { "addons": recorded("5.19.2"), "settings": [wa("5.19.2")] }]
    svc.backupsDetail = { "selection": { "target": "era" }, "data": listing(held) }
    compare(json(c.choiceTexts), "[]")
    svc.backupsDetail = detail(held)
    compare(json(c.choiceTexts), json(["From: " + when("2099-12-30T00:00:00Z") + " · made by you", "WeakAuras' settings (written by 5.19.2)",
      "All of Retail's settings"]))
    compare(c.choice, 1)
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[0]), json(["restore_addon", { "target": "retail", "addon": "WeakAuras", "backup": older }, "Restore WeakAuras' settings"]))
    verify(!c.opened)
  }

  // Backups' own list is read with its view (1n2p.38): from Addons, the chooser waits for
  // its -v read, never saying there is none, and opens on the narrow fix once it lands.
  function test_from_an_addon_it_reads_the_backups_itself_and_starts_on_the_addons_settings() {
    svc.backups = null
    onWeakAuras()
    keyClick("r")
    var c = chooser()
    verify(c.opened)
    compare(json(c.choiceTexts), json([]))
    compare(findChild(c, "chooserEmpty").text, "Reading backups…")
    svc.backupsDetail = detail(bothHold())
    compare([c.choiceTexts.length, c.choice], [3, 1])
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[0]), json(["restore_addon", { "target": "retail", "addon": "WeakAuras", "backup": newer }, "Restore WeakAuras' settings"]))
  }

  // Each backup says what it holds of the addon's settings.
  function test_the_backup_is_a_choice_of_its_own_with_the_version_each_holds() {
    onWeakAuras()
    keyClick("r")
    var c = chooser()
    svc.backupsDetail = detail([{ "addons": recorded("5.20.0"), "settings": [wa("5.20.0")] }, { "addons": recorded("5.19.2"),
      "settings": [{ "addon": "Foo", "folders": ["Foo"], "folders_from": "folder", "captured_version": null }] }])
    keyClick("k")
    keyClick(Qt.Key_Return)
    compare([c.step, c.title, c.choice], ["backup", "Restore WeakAuras' settings from which backup?", 0])
    compare(json(c.choiceTexts), json([when("2099-12-31T22:00:00Z") + " · made by you · WeakAuras 5.20.0",
      when("2099-12-30T00:00:00Z") + " · made by you · none of WeakAuras' settings"]))
    keyClick("j")
    keyClick(Qt.Key_Return)
    compare([c.step, c.backup, c.choice], ["scope", older, 1])
    compare(c.choiceTexts[1], "Clear WeakAuras' settings")
  }

  // A backup without the addon's settings, which the client has now: Clear, said so, and
  // its plan sheet (the stubbed answer, the fixture's clear preview) names it a clear.
  function test_clear_is_named_and_its_sheet_says_so() {
    onWeakAuras(true)
    keyClick("r")
    var c = chooser()
    svc.backupsDetail = detail([{ "addons": recorded("5.20.0"), "settings": [wa("5.20.0")] }, { "addons": recorded("5.19.2"), "settings": [] }])
    keyClick("k")
    keyClick(Qt.Key_Return)
    keyClick("j")
    keyClick(Qt.Key_Return)
    compare(json(c.choiceTexts), json(["From: " + when("2099-12-30T00:00:00Z") + " · made by you", "Clear WeakAuras' settings", "All of Retail's settings"]))
    compare(findChild(findChild(c, "restoreChoice_1"), "choiceNote").text, "Back to the addon's defaults. Undo brings them back.")
    compare(c.choice, 1)
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[0]), json(["restore_addon", { "target": "retail", "addon": "WeakAuras", "backup": older }, "Restore WeakAuras' settings"]))
    verify(!c.opened)
    svc.confirm = { "sheet": Model.confirmSheet("restore_addon", fixture("restore-addon-clear-preview"), {}, svc.targets), "stale": "" }
    var sheet = findChild(view, "planSheet")
    tryVerify(function() { return sheet.opened })
    compare([findChild(sheet, "sheetTitle").text, findChild(sheet, "sheetConfirm").text],
      ["Clear !BugGrabber's settings on Retail?", "Clear !BugGrabber's settings"])
    compare([findChild(sheet, "planLead").text, findChild(sheet, "planEffects").count],
      ["This backup has none of !BugGrabber's settings, so they go back to the addon's defaults on Retail. Undo brings them back.", 0])
  }

  // From an addon, the player picked a backup without its settings, and the addon has
  // none now: one addon's choice is off and says why, and all of the client's settings
  // are never taken for them.
  function test_a_picked_backup_without_the_addons_settings_never_restores_all_by_itself() {
    onWeakAuras(false)
    keyClick("r")
    var c = chooser()
    svc.backupsDetail = detail([{ "addons": recorded("5.20.0"), "settings": [wa("5.20.0")] }, { "addons": [], "settings": [] }])
    keyClick("k")
    keyClick(Qt.Key_Return)
    keyClick("j")
    keyClick(Qt.Key_Return)
    wait(50)
    verify(c.opened)
    compare(json(c.choiceTexts), json(["From: " + when("2099-12-30T00:00:00Z") + " · made by you", "WeakAuras' settings", "All of Retail's settings"]))
    compare(findChild(findChild(c, "restoreChoice_1"), "choiceNote").text, "None of them are in this backup.")
    compare(c.choices[1].enabled, false)
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, 0)
    verify(c.opened)
  }

  // `r` on an addon's page (its client line): the backups with the version that wrote
  // that addon's settings, from the client's -v read.
  function test_an_addon_pages_r_lists_backups_with_the_version_that_wrote_its_settings() {
    listRestore()
    keyClick("2")
    // WeakAuras, the second row after !BugGrabber.
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    verify(page !== null, "WeakAuras' page")
    // The page's first j highlights its first row: Retail's line, its only client.
    keyClick("j")
    compare([view.cursor, page.rows[view.cursor].target], [0, "retail"])
    keyClick("r")
    var c = chooser()
    verify(c.opened)
    compare([c.origin, c.target, c.addon], ["addon", "retail", "WeakAuras"])
    svc.backupsDetail = detail(bothHold())
    keyClick("k")
    keyClick(Qt.Key_Return)
    compare(json(c.choiceTexts), json([when("2099-12-31T22:00:00Z") + " · made by you · WeakAuras 5.20.0",
      when("2099-12-30T00:00:00Z") + " · made by you · WeakAuras 5.19.2"]))
  }

  // `r` in the Errors view (4, 1n2p.27) on the erroring addon.
  function test_errors_r_opens_on_the_erroring_addon() {
    listRestore()
    svc.errors = Model.reduceErrors({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": "errors", "exit_code": 0,
      "partial": false, "warnings": [], "commands": [], "data": { "targets": [{ "target": { "id": "retail" }, "capture": "buggrabber",
        "coverage": "complete", "files": { "partial": 0 }, "databases": [], "summary": { "new": 1, "received": 0 }, "dismiss": null,
        "addons": [{ "addon": "WeakAuras", "managed": true, "kind": "addon", "version": "5.20.0", "latest": null, "count": 1, "new": 1,
          "errors": [] }] }] } })
    keyClick("4")
    keyClick("r")
    var c = chooser()
    verify(c.opened)
    compare([c.target, c.addon, c.step, c.origin], ["retail", "WeakAuras", "scope", "addon"])
  }

  // omad-8c50i.74: an addon with no settings now and none in a backup has nothing to
  // restore. Its row has no restore button, and `r` says why in the corner toast,
  // reading nothing and running nothing.
  function test_r_on_an_addon_with_no_settings_says_why() {
    listRestore()
    keyClick("2")
    keyClick("j")
    var row = findChild(view, "content").item.rows[view.cursor]
    compare([row.name, row.actions.map(function(a) { return a.name }).indexOf("restore")], ["!BugGrabber", -1])
    keyClick("r")
    verify(!chooser().opened)
    compare([view.keyNote, view.toastNote ? view.toastNote.text : ""],
      ["!BugGrabber has no saved settings yet.", "!BugGrabber has no saved settings yet."])
    compare([svc.detailReads.length, svc.runs.length], [0, 0])
    // WeakAuras' row, next, opens the chooser as before.
    keyClick("j")
    keyClick("r")
    verify(chooser().opened)
    compare(chooser().addon, "WeakAuras")
  }

  // An error of a folder no addon owns, whose settings the backup holds: `r` restores
  // that folder's settings by `folder:`, as the Backups view's choice does.
  function test_errors_r_on_an_unmanaged_folder_restores_it_by_folder() {
    svc.backups = Model.reduceBackups(fixture("backups"))
    var b = svc.backups.targets[0].backups[0]
    onErrorOf("Foo")
    keyClick("r")
    var c = chooser()
    verify(c.opened)
    compare([c.target, c.addon, c.origin], ["retail", "Foo", "addon"])
    compare(json(svc.detailReads), json(["retail"]))
    svc.backupsDetail = { "selection": { "target": "retail" }, "data": Model.reduceBackups(fixture("backups-detail")) }
    // One restorable backup: said, not offered, so Foo's settings come first.
    compare(json(c.choiceTexts), json(["Foo's settings", "All of Retail's settings"]))
    compare(c.choice, 0)
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[0]), json(["restore_addon", { "target": "retail", "addon": "folder:Foo", "backup": b.id }, "Restore Foo's settings"]))
    var argv = Model.buildArgv(svc.runs[0][0], svc.runs[0][1], { "binary": "/opt/omaddons", "label": svc.runs[0][2], "preview": true }).argv
    compare(json(argv.slice(argv.indexOf("--dry-run"))), json(["--dry-run", "backup", "restore", "-t", "retail", "--addon=folder:Foo", "--", b.id]))
  }

  // The game's own code has no addon settings, and no backup holds Bar's: `r` on either
  // row says so and opens, reads and runs nothing.
  function test_errors_r_on_blizzard_and_bar_says_why() {
    var cases = [["Blizzard", "This error is from the game's own code, so there are no addon settings to restore."],
      ["Bar", "No backup has Bar's settings."]]
    for (var i = 0; i < cases.length; i++) {
      if (i > 0) {
        cleanup()
        init()
      }
      onErrorOf(cases[i][0])
      var row = findChild(view, "content").item.rows[view.cursor]
      compare(row.actions.map(function(a) { return a.name }).indexOf("restore"), -1, cases[i][0])
      keyClick("r")
      verify(!chooser().opened, cases[i][0])
      compare(view.keyNote, cases[i][1])
      compare([svc.detailReads.length, svc.runs.length], [0, 0], cases[i][0])
    }
  }

  // M3-D29: while the client runs, or nobody can tell, nothing restores; the way stays shown.
  function test_restores_are_off_while_the_client_runs() {
    svc.targets = [{ "id": "retail", "displayName": "Retail", "running": true, "runningUnknown": false, "clientDir": "/games/retail", "updates": null,
      "issues": [] }]
    keyClick("6")
    keyClick("r")
    var c = chooser()
    svc.backupsDetail = detail(bothHold())
    verify(findChild(c, "chooserBlocked").visible)
    compare(findChild(c, "chooserBlocked").text, "Quit Retail first.")
    compare(json(c.choices.map(function(x) { return x.enabled })), json([false, false]))
    keyClick(Qt.Key_Return)
    keyClick("j")
    keyClick(Qt.Key_Return)
    compare([svc.runs.length, c.step], [0, "scope"])
    keyClick(Qt.Key_Escape)
    verify(!c.opened)
    svc.targets = [{ "id": "retail", "displayName": "Retail", "running": false, "runningUnknown": true, "clientDir": "/games/retail", "updates": null,
      "issues": [] }]
    keyClick("r")
    compare(findChild(c, "chooserBlocked").text, "Quit Retail first: omaddons can't tell if it's running.")
  }

  function test_esc_goes_back_a_step_then_closes() {
    keyClick("2")
    keyClick("r")
    var c = chooser()
    svc.backupsDetail = detail(bothHold())
    keyClick("k")
    keyClick(Qt.Key_Return)
    compare(c.step, "backup")
    keyClick(Qt.Key_Escape)
    compare([c.step, c.choice], ["scope", 1])
    verify(c.opened)
    keyClick(Qt.Key_Escape)
    verify(!c.opened)
  }

  function test_a_folder_that_changed_owner_offers_one_button_per_folder() {
    svc.lastError = { "message": "WeakAurasOptions was WeakAuras's when the backup was taken", "code": "ref_ambiguous", "fixes": [],
      "fixText": "", "choices": Model.ambiguityChoices({ "ok": false, "error": { "code": "ref_ambiguous", "alternatives": [
        { "argv": ["omaddons", "--actor", "widget", "backup", "restore", "-t", "retail", "--addon", "folder:WeakAuras", "--", older] },
        { "argv": ["omaddons", "--actor", "widget", "backup", "restore", "-t", "retail", "--addon", "folder:WeakAurasOptions", "--", older] }] } }),
      "folder": "" }
    compare(findChild(view, "choice_0").text, "Restore the WeakAuras folder")
    findChild(view, "choice_1").clicked()
    compare(json(svc.folders), json(["folder:WeakAurasOptions"]))
    svc.lastError = { "message": "this filesystem cannot exchange", "code": "filesystem_unsupported", "fixes": [], "choices": [],
      "fixText": "with the game closed, copy what you need by hand from the backup's own folder", "folder": "/games/retail/Interface/.omaddons/backups/01M/WTF" }
    compare(findChild(view, "backupFolder").text, "The backup's own folder: /games/retail/Interface/.omaddons/backups/01M/WTF")
  }
}
