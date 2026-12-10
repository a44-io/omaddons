import QtQuick
import QtTest
import Quickshell
import Quickshell.Io
import qs.Commons
import "../.."
import "../../Model.js" as Model
import "Versions.js" as Versions
import "Fixtures.js" as Fixtures
import "../../Store.js" as Store

// The Updates and Installed views inside the frame (pipeline step 4). Against a stub
// service: rows, groups and markers, what Enter, `u`, `U`, `p`, `e` and `x` run (template and
// slots, and the argv Model.buildArgv makes of them), view-bound release notes and their
// links. Against the real Service on the mock Process: `x` previews the removal, Yes
// runs it bound to that preview, and a stale preview comes back instead of running.
TestCase {
  id: testCase
  name: "Views"
  when: windowShown
  visible: true
  width: 600
  height: 720

  property var svc: null
  property var view: null
  property var made: []

  // `list -v` as the binary prints it: two clients; retail runs.
  function addon(name, version, latest, status, extra) {
    var a = { "name": name, "version": version, "version_confidence": "exact", "ref": "gh:o/" + name.toLowerCase(),
      "channel": "stable", "pinned": false, "state": "ok", "reason": "explicit", "required_by": [], "orphan": false,
      "latest": { "version": latest, "status": status }, "folders": [name], "missing_folders": [],
      "drift": { "state": "clean", "files": 0, "folders": [] } }
    if (extra) for (var key in extra) a[key] = extra[key]
    return a
  }

  function listEnvelope(targets) {
    return { "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": "list", "exit_code": 0,
      "partial": false, "data": { "targets": targets }, "warnings": [], "commands": [] }
  }

  function listing() {
    return listEnvelope([
      { "id": "era", "key": "k-era", "label": "era", "counts": { "managed": 2, "unmanaged": 0 }, "addons": [
        addon("Bar", "v1", "v2", "update_available"),
        addon("Plater", "1.0", "1.1", "failed")
      ] },
      { "id": "retail", "key": "k-retail", "label": "retail", "counts": { "managed": 4, "unmanaged": 2 }, "addons": [
        addon("BigWigs", "v300", "v300", "current", { "reason": "dependency", "required_by": ["LittleWigs"] }),
        addon("DBM", "12.1.14", "12.1.15", "update_available"),
        addon("Foo", "v1", "v1", "current", { "drift": { "state": "modified", "files": 1, "folders": [] } }),
        addon("WeakAuras", "5.19.2", "5.20.0", "pinned", { "pinned": true })
      ] }
    ])
  }

  Component {
    id: serviceComponent
    QtObject {
      property string phase: "ok"
      readonly property bool canAct: phase === "ok"
      property var summary: null
      property var targets: [
        { "id": "era", "displayName": "Classic Era", "running": false, "runningUnknown": false, "clientDir": "/games/era",
          "updates": { "checkedAt": "2100-01-01T00:00:00Z" }, "issues": [] },
        { "id": "retail", "displayName": "Retail", "running": true, "runningUnknown": false, "clientDir": "/games/retail",
          "updates": { "checkedAt": "2100-01-01T00:00:00Z" }, "issues": [] }
      ]
      // The scope a panel showed last (§2.2), and the missing client card's Rescan.
      property string scope: ""
      // As Service.rescan: the scan's ask (a count, never 0), whose answer `lastScan`
      // carries (`{ask, ok, line}`), set by the test (omad-8c50i.54).
      property int rescans: 0
      function rescan() { rescans++; return rescans }
      property var lastScan: null
      // As Service.binaryCheck: whether the binary saved starts, set by the test.
      property var binaryCheck: null
      property var lastChange: null
      property var action: null
      property string queuedAction: ""
      property var lastResult: null
      property var lastError: null
      property var confirm: null
      property string incompatibleText: ""
      property string unreachableText: ""
      property string binary: "/opt/omaddons-fixture/omaddons"
      // The session's home, which a typed "~/" stands for (Service.home).
      property string home: "/home/fixture"
      property string requestedView: ""
      property var lists: null
      property var history: null
      property var changelog: null
      property var errors: null
      property var statusWarnings: []
      property var machineIssues: []
      // `status`'s recommendations, reduced (the Issues view's suggestions, 1n2p.28).
      property var commands: []
      // An addon page's own read (1n2p.23): every readAddonInfo call, and its answer.
      property var addonInfo: null
      property var infoReads: []
      property int infoClears: 0
      function readAddonInfo(ref) {
        infoReads = infoReads.concat([ref])
        addonInfo = { "selection": { "ref": ref }, "data": null, "failed": "" }
        return true
      }
      function clearAddonInfo() { infoClears++; addonInfo = null }
      // An addon page's Versions (1n2p.24): every readAddonReleases call, and its answer.
      property var addonReleases: null
      property var releaseReads: []
      function readAddonReleases(ref, name) {
        releaseReads = releaseReads.concat([[ref, name]])
        addonReleases = { "selection": { "ref": ref }, "data": null, "failed": "" }
        return true
      }
      property var rawErrors: null
      // The doctor's explanation a problem row asked for, and every readExplanation call.
      property var explanation: null
      property var explains: []
      property int explainClears: 0
      property var search: null
      property var backups: null
      property var backupsDetail: null
      property var detailReads: []
      property int detailClears: 0
      property var folders: []
      // The panel's settings as the shell applied them (the settings sheet reads them).
      property var settings: ({})
      // Search's "Every client it works on" (omad-3rre): every installEach call, with each
      // client's own build (omad-8c50i.59).
      property var eachInstalls: []
      function installEach(ref, addon, ids, refs) { eachInstalls = eachInstalls.concat([[ref, addon, ids, refs]]); return "" }
      // Browse's folder chooser (omad-8c50i.70), as Service.pickFolder: one at a time, its
      // answer given by the test (answerPick), a failure ending Browse for the session.
      property bool pickingFolder: false
      property bool pickFailed: false
      property int picks: 0
      property var pickDone: null
      function pickFolder(done) {
        if (pickingFolder) return false
        picks++
        pickingFolder = true
        pickDone = done
        return true
      }
      function answerPick(path, how) {
        var done = pickDone
        pickDone = null
        pickingFolder = false
        if (how === "failed") pickFailed = true
        if (done) done(path, how)
      }

      function readBackupsDetail(target) { detailReads = detailReads.concat([target]) }
      function clearBackupsDetail() { detailClears++; backupsDetail = null }
      function restoreFolder(addon) { folders = folders.concat([addon]); return "" }
      // A view's read when it is due (a backup's page asks for Backups', omad-8c50i.66):
      // every call, by resource.
      property var dueReads: []
      function readDue(resource) { dueReads = dueReads.concat([resource]); return true }

      property var runs: []
      property var cliRuns: []
      property var notes: []
      property var reads: []
      property var rawReads: []
      property int rawClears: 0
      property var searches: []
      property var dismissals: []

      // `shown` (what the view showed, for a previewed update) is recorded when given.
      // `done` (how the change ended, omad-8c50i.54) waits in `runDone` for the test to
      // answer, as `done(ok, line, how)`.
      property var runDone: null
      // `addon`, the name a view showed for a failure's words (omad-8c50i.85), in its own
      // list: one per run, null where none was given.
      property var runAddons: []
      function run(name, slots, label, shown, input, done, addon) {
        runs = runs.concat([shown === undefined ? [name, slots, label] : [name, slots, label, shown]])
        runAddons = runAddons.concat([addon === undefined ? null : addon])
        runDone = typeof done === "function" ? done : null
        return ""
      }
      // As Service.askPin (omad-8c50i.87): every question asked after a version's
      // install, in order.
      property var pinAsks: []
      function askPin(ask) {
        pinAsks = pinAsks.concat([ask])
        return true
      }
      // As Service.runCliArgv: the classifier first, which takes a real array only (a
      // Repeater's `modelData` copy is none). Its `done` waits in `cliDone`.
      property var cliDone: null
      function runCliArgv(argv, label, done) {
        var verdict = Model.classifyCliArgv(argv)
        if (!verdict.ok) return "not a command the widget runs (" + verdict.reason + ")"
        cliRuns = cliRuns.concat([[argv, label]])
        cliDone = typeof done === "function" ? done : null
        return ""
      }
      function readView(view) { reads = reads.concat([view]) }
      // What the open frame says it shows (omad-8c50i.50): `[key, reads]` each time.
      property var shown: []
      function showing(key, reads) { shown = shown.concat([[key, reads]]) }
      function readChangelog(target, addon) { notes = notes.concat([[target, addon]]) }
      function readRawErrors(target, addon) { rawReads = rawReads.concat([[target, addon]]) }
      function clearRawErrors() { rawClears++; rawErrors = null }
      function readExplanation(key, argv) { explains = explains.concat([[key, argv]]); return true }
      function clearExplanation() { explainClears++; explanation = null }
      // As Service.searchFor: the newest search's query and client, what a running or
      // queued search is for.
      property var searchSelection: null
      function searchFor(query, target) {
        searches = searches.concat([[query, target]])
        searchSelection = { "query": String(query || ""), "target": String(target || "") }
      }
      // The catalog an empty Search box shows (1n2p.26): every readCatalog call, and the
      // answers by scope.
      property var catalogs: ({})
      property var catalogReads: []
      function readCatalog(target) { catalogReads = catalogReads.concat([target]); return true }
      function dismissErrors(plan) { dismissals = dismissals.concat([JSON.parse(JSON.stringify(plan))]); return "" }
      // The real copyCommand runs Model.copyArgv(text), writes the text to wl-copy's
      // standard input (omad-widget-plugin-3bcbh.5) and answers `done` with wl-copy's
      // outcome; this records the text and answers `copyOk` (false: wl-copy missing).
      // Sharing (1n2p.37): what the view asked, and the answer it waits for.
      property var shareCopies: []
      property var sharePastes: []
      property var shareDone: null
      // A paste's `matched(line)`: its clients already match the list (omad-8c50i.86).
      property var shareMatched: null
      function copyAddonList(filter, done) { shareCopies = shareCopies.concat([filter]); shareDone = done; return true }
      function pasteAddonList(filter, done, matched) {
        sharePastes = sharePastes.concat([filter])
        shareDone = done
        shareMatched = matched
        return true
      }
      property var copies: []
      property bool copyOk: true
      function copyCommand(text, done) {
        if (!Model.copyArgv(text)) return false
        copies = copies.concat([text])
        if (typeof done === "function") done(copyOk)
        return true
      }
      // The real openInEditor starts Model.configEditorArgv(path) as a Process of its own
      // and answers `done` with whether it started (omad-8c50i.16); this records the
      // argv it would start and answers `editorOk` (false: the launcher is missing).
      // With `editorHolds`, the answer waits in `editorAnswer` for the test to give it.
      property var editorLaunches: []
      property bool editorOk: true
      property bool editorHolds: false
      property var editorAnswer: null
      function openInEditor(path, done) {
        if (!Model.configEditorArgv(path)) return false
        editorLaunches = editorLaunches.concat([Model.configEditorArgv(path)])
        if (editorHolds) editorAnswer = done
        else if (typeof done === "function") done(editorOk)
        return true
      }
      // What a change runs on and just changed (1n2p.18): the rows' own phase.
      property var activity: null
      property var doneRows: ({})
      // What Model.viewState reads (1n2p.19), and the views' Try again and Check now.
      property var reading: []
      property var outcomes: ({})
      property var lastCheck: null
      // The settings sheet's GitHub section and config.toml line (omad-r0to).
      property var github: null
      property var config: null
      property bool checking: false
      property int checks: 0
      property var readAgains: []
      function readAgain(view) { readAgains = readAgains.concat([view]); return true }
      // A failure card dismissed (a fix's way takes it with it, omad-8c50i.63).
      property int errorDismissals: 0
      function dismissError() { errorDismissals++; lastError = null }
      function check() { checks++ }
      function refresh() {}
      function confirmYes() { confirm = null; return "" }
      function confirmNo() { confirm = null }
      // What BarWidget tells its service (omad-zppa's tests host the frame in it).
      function applySettings(next) {}
      function setPanelOpen(key, open) {}
    }
  }

  // The bar button, its keyboard panel sized as Omarchy's kit sizes it (the stub
  // KeyboardPanel: the card's padding and border around the frame), the frame inside.
  Component {
    id: barComponent
    BarWidget {}
  }

  // A view of `fractionalHeight`, as a view of text rows often measures.
  property real fractionalHeight: 300
  Component {
    id: fractionalView
    Item {
      property var frame: null
      property int rowCount: 0
      property bool typing: false
      implicitHeight: testCase.fractionalHeight
      function handleKey(name, cursor) { return false }
    }
  }

  Component {
    id: frameComponent
    PanelView {
      width: 540
      height: 700
      // As BarWidget hands down the bar's cap: here the panel's own height.
      heightCap: 700
    }
  }

  Component {
    id: realService
    Service {}
  }

  function make(service) {
    var v = frameComponent.createObject(testCase, { "svc": service })
    verify(v !== null)
    made = made.concat([v])
    v.opened = true
    // Retail runs here, so the panel opened on it (design doc §2.2); these tests start
    // under All, as tst_panel.qml's do.
    v.setFilter("")
    v.focusItem.forceActiveFocus()
    tryVerify(function() { return v.focusItem.activeFocus })
    return v
  }

  function init() {
    // A binding loop keeps a stale value for its pass (omad-5k9k: the page stack's top
    // page behind its own stack): every one fails the test that meets it.
    failOnWarning(/Binding loop detected/)
    Quickshell.resetDetachedCommands()
    svc = serviceComponent.createObject(testCase)
    svc.lists = Model.reduceList(listing())
    view = make(svc)
  }

  function cleanup() {
    for (var i = 0; i < made.length; i++) made[i].destroy()
    made = []
    // A test that hosted the frame in BarWidget handed it the service through the store.
    Store.clear(svc)
    if (svc) svc.destroy()
    svc = null
    view = null
    ProcessRegistry.reset()
    wait(0)
  }

  function json(value) {
    return JSON.stringify(value)
  }

  // Whether `item` is `ancestor` or lies inside it.
  function within(item, ancestor) {
    for (var p = item; p; p = p.parent) if (p === ancestor) return true
    return false
  }

  // Every item under `root` with objectName `name`.
  function findAll(root, name) {
    var out = []
    var walk = function(item) {
      for (var i = 0; i < item.children.length; i++) {
        if (item.children[i].objectName === name) out.push(item.children[i])
        walk(item.children[i])
      }
    }
    walk(root)
    return out
  }

  // The window laid out, its positioners polished, and what waited on that run (a row
  // shown once its height settled). The offscreen window polishes only when asked to, so
  // a test reads geometry or clicks only after this.
  function laidOut() {
    verify(waitForPolish(testCase.Window.window), "the window's layout settles")
    wait(0)
    verify(waitForPolish(testCase.Window.window), "the window's layout settles")
  }

  // Whether `item` is shown whole in the sheet's scrolling body.
  function inSheetView(sheet, item) {
    var body = findChild(sheet, "sheetBody")
    var top = item.mapToItem(body, 0, 0).y
    return top >= -1 && top + item.height <= body.height + 1
  }

  function content() {
    var item = findChild(view, "content").item
    verify(item !== null, "a loaded view")
    return item
  }

  function row(name, index) {
    var found = findChild(content(), name + "_" + index)
    verify(found !== null, "no " + name + "_" + index)
    return found
  }

  // What a row of `listing()` showed, in Model.shownOf's fields and order (the listing
  // names no release: its source, release and file are unknown).
  function shownRow(key, target, addon, from, to) {
    return { "target_key": key, "target_id": target, "addon": addon, "source": null, "channel": "stable",
      "release_id": null, "asset": null, "from_version": from, "to_version": to }
  }

  // The command words of the argv Model.buildArgv makes of a recorded run.
  function words(run) {
    // A previewed template builds as its preview (the dry run before its plan's apply).
    var built = Model.buildArgv(run[0], run[1], { "binary": "/opt/omaddons", "label": run[2],
      "preview": !!Model.COMMANDS[run[0]].preview })
    var argv = built.argv
    var at = argv.indexOf("--reason") + 2
    while (argv[at] === "--progress" || argv[at] === "--dry-run" || argv[at] === "--if-match") at += argv[at] === "--dry-run" ? 1 : 2
    return argv.slice(at)
  }

  // ------------------------------------------------------------- Updates

  // The open (1n2p.38): with what was read before, a panel shows its rows at once,
  // before any read answers, within a generous budget (the baseline's is 50 ms).
  function test_an_open_with_cached_data_shows_its_rows_at_once() {
    var started = Date.now()
    var opened = make(svc)
    tryVerify(function() { return !!opened.currentView && opened.currentView.rowCount > 0 && opened.currentView.rowItem(0) !== null },
      2000, "the open shows the rows read before")
    var elapsed = Date.now() - started
    verify(elapsed < 1000, "rows shown in " + elapsed + " ms")
  }

  // 1n2p.38: every view the frame makes has its frame from creation, so each binding
  // that reads it runs once with it (given on load, the Updates view built its rows
  // five times on a first visit: 155 ms at 500 rows).
  function test_every_view_has_its_frame_from_creation() {
    var names = Object.keys(view.viewComponents)
    compare(names.length, Model.VIEWS.length)
    for (var i = 0; i < names.length; i++) {
      var item = view.viewComponents[names[i]].createObject(null)
      verify(item !== null, names[i])
      compare(item.frame, view, names[i] + " has its frame at creation")
      item.destroy()
    }
  }

  // The rows a long list has built (its delegates now, kept or reused).
  function builtRows(list, prefix) {
    var children = list.contentItem.children
    var built = 0
    for (var i = 0; i < children.length; i++) if (String(children[i].objectName).indexOf(prefix) === 0 && children[i].visible) built++
    return built
  }

  // 500 addons (1n2p.38): Addons builds only the rows in view, within its budget, and
  // keeps the cursor's row built and in view as it moves; a short list stays plain.
  function test_five_hundred_addons_build_fewer_than_sixty_rows() {
    var addons = []
    for (var i = 0; i < 500; i++) addons.push(addon("Addon" + (1000 + i), "v1", "v1", "current"))
    svc.lists = Model.reduceList(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail", "counts": { "unmanaged": 0 },
      "addons": addons }]))
    var started = Date.now()
    keyClick("2")
    var installed = view.currentView
    compare(installed.rowCount, 500)
    var list = findChild(installed, "rowList")
    // The list lays out its rows on its next polish.
    tryVerify(function() { return builtRows(list, "installedRow_") > 0 }, 3000, "the list built its first rows")
    var elapsed = Date.now() - started
    verify(installed.scrollsItself, "a long list scrolls itself")
    var built = builtRows(list, "installedRow_")
    verify(built > 0 && built < 60, built + " rows built for 500")
    // Generous: the budget (design doc, "Costs, baseline": 100 ms at 500 rows) on a
    // loaded test machine.
    verify(elapsed < 1500, "Addons shown in " + elapsed + " ms")
    // G: the last row, built and in view; the frame's own content does not scroll.
    keyClick("G")
    compare(view.cursor, 499)
    tryVerify(function() { return installed.rowItem(499) !== null }, 2000, "the cursor's row is built")
    // In view once the list has laid out the move.
    tryVerify(function() {
      var last = installed.rowItem(499)
      var y = last ? last.mapToItem(list, 0, 0).y : -1
      return !!last && y >= 0 && y + last.height <= list.height + 1
    }, 2000, "the cursor's row is in view")
    verify(builtRows(list, "installedRow_") < 60, "still fewer than 60 rows built")
    // Back to a short list: every row built, the frame scrolling as before.
    svc.lists = Model.reduceList(listing())
    verify(!installed.scrollsItself)
    compare(installed.rowItem(0) !== null, true)
  }

  // omad-8c50i.50: the open frame tells its service what it shows (Model.shownReads),
  // whenever that changes: a view's reads, a page's over them (by the kind it was pushed
  // with), the restore chooser's; and again when the panel opens on the pages it kept.
  function test_the_frame_says_what_it_shows() {
    view.panelKey = "bar@DP-1"
    var said = function(what) {
      var last = svc.shown[svc.shown.length - 1]
      verify(last !== undefined, what + ": nothing said")
      compare(last[0], "bar@DP-1", what + ": by its panel's key")
      return last[1]
    }
    view.showView("search")
    compare(said("Search"), ["list"])
    verify(view.openAddon("DBM", "gh:o/dbm"))
    compare(said("an addon page over Search"), ["errors", "history", "list"])
    compare(view.pages[0].kind, "addon")
    verify(view.pop())
    compare(said("back on Search"), ["list"])
    verify(view.openLink("https://github.com/o/foo"))
    compare(said("a link's page"), ["errors", "history", "list"])
    view.showView("history")
    compare(said("History"), ["history", "list"])
    verify(view.openChange("01TX0000000000000000000000", "Updated DBM"))
    compare(said("a change's page"), ["history", "list"])
    verify(view.openAddon("DBM", "gh:o/dbm"))
    compare(said("an addon page over a change's page"), ["errors", "history", "list"])
    compare(view.pages.map(function(p) { return p.kind }), ["change", "addon"])
    view.showView("backups")
    compare(said("Backups"), ["backups", "list"])
    verify(view.openBackup("retail", "01RET00000000000000000000B", "The backup"))
    compare(said("a backup's page"), ["backups", "list"])
    view.showView("errors")
    compare(said("Errors"), ["errors", "list"])
    view.showView("issues")
    compare(said("Issues"), ["list"])
    view.showView("installed")
    compare(said("Addons"), ["list"])
    verify(view.openChooser({ "target": "retail", "addon": "DBM" }))
    compare(said("the restore chooser"), ["backups", "list"])
    findChild(view, "chooser").close()
    compare(said("the chooser closed"), ["list"])
    // Closed, it says nothing; open again on the page it kept, it says that page's reads.
    view.showView("search")
    verify(view.openAddon("DBM", "gh:o/dbm"))
    view.opened = false
    var before = svc.shown.length
    view.pop()
    verify(view.openAddon("BugGrabber", "gh:o/buggrabber"))
    compare(svc.shown.length, before, "a closed panel says nothing")
    view.opened = true
    compare(said("opened again on its page"), ["errors", "history", "list"])
  }

  // BarWidget hands its frame the key it opens its panel by.
  function test_the_bar_hands_its_frame_its_panel_key() {
    var bar = openInBar()
    var frame = findChild(bar, "view")
    verify(bar.panelKey !== "")
    compare(frame.panelKey, bar.panelKey)
    compare(svc.shown[svc.shown.length - 1][0], bar.panelKey)
  }

  // The frame in BarWidget's keyboard panel, opened under All, as make() opens one: the
  // card sized as Omarchy's kit sizes it, its padding and border around the frame.
  function openInBar() {
    Store.set(svc)
    var bar = barComponent.createObject(testCase)
    verify(bar !== null)
    made = made.concat([bar])
    tryVerify(function() { return bar.svc === svc }, 2000, "the bar binds the service")
    verify(findChild(bar, "panel").verticalContentInset > 0, "the card has the kit's padding and border")
    bar.open()
    var frame = findChild(bar, "view")
    tryVerify(function() { return frame.opened })
    frame.setFilter("")
    return bar
  }

  // The frame's content at `zoom`, settled: whether it fits the frame's view, the
  // overflow said in the message.
  function frameFits(frame, zoom, what) {
    frame.uiScale = zoom
    verify(waitForPolish(testCase.Window.window), "the window's layout settles")
    var flick = findChild(frame, "contentFlick")
    verify(flick.contentHeight <= flick.height, what + " at zoom " + zoom + ": the frame's content fits ("
      + flick.contentHeight + " in " + flick.height + ")")
    verify(!flick.interactive, what + " at zoom " + zoom + ": the frame's content does not scroll")
    return flick
  }

  // omad-zppa: in the bar's keyboard panel, a long list fills the frame's room and no
  // more. The kit's sizes are the card's (padding and border included); read as the
  // frame's, they made a long list 28 px too tall, so the frame scrolled too, its scroll
  // bar showed over the list's on hover, and the list's end sat under the footer.
  function test_a_long_list_in_the_bar_widgets_panel_leaves_the_frame_nothing_to_scroll() {
    var addons = []
    for (var i = 0; i < 500; i++) addons.push(addon("Addon" + (1000 + i), "v1", "v1", "current"))
    svc.lists = Model.reduceList(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail", "counts": { "unmanaged": 0 },
      "addons": addons }]))
    var bar = openInBar()
    var frame = findChild(bar, "view")
    frame.showView("installed")
    var installed = frame.currentView
    verify(installed.scrollsItself, "a long list scrolls itself")
    var list = findChild(installed, "rowList")
    for (var zoom of [1.0, 1.1, 1.3]) {
      var flick = frameFits(frame, zoom, "500 addons")
      var end = list.mapToItem(flick, 0, list.height).y
      verify(end <= flick.height, "at zoom " + zoom + ": the list ends inside the frame's view (" + end + " of " + flick.height + ")")
      verify(findChild(bar, "panel").contentHeight <= 720, "at zoom " + zoom + ": the card keeps its cap")
    }
  }

  // omad-zppa: the kit rounds the card's height, and a frame a fraction of a pixel short
  // scrolls its content by that fraction (and shows a scroll bar on hover). The panel
  // asks for whole pixels up, so a view of any fractional height fits.
  function test_a_view_of_fractional_height_fits_the_bar_widgets_panel() {
    var bar = openInBar()
    var frame = findChild(bar, "view")
    frame.viewComponents = { "updates": fractionalView }
    frame.showView("updates")
    for (var eighth = 1; eighth < 8; eighth++) {
      fractionalHeight = 300 + eighth / 8
      for (var zoom of [1.0, 1.1]) frameFits(frame, zoom, "a view of " + fractionalHeight + " px")
    }
  }

  // 1n2p.38: Qt's engine spent about a millisecond a row on Updates rows without a
  // release date (Date.parse of a text it cannot read: 480 ms at 500 rows). Now only an
  // RFC 3339 instant reaches it, and 500 such rows build well inside the view's budget.
  function test_five_hundred_updates_without_release_dates_build_within_budget() {
    var addons = []
    for (var i = 0; i < 500; i++) addons.push(addon("Addon" + (1000 + i), "v1", "v2", "update_available"))
    var lists = Model.reduceList(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail", "counts": { "unmanaged": 0 },
      "addons": addons }]))
    var started = Date.now()
    var rows = Model.updateRows(lists, "", svc.targets, { "nowMs": Date.now(), "done": null })
    var elapsed = Date.now() - started
    compare(rows.length, 500)
    compare(rows[0].meta.indexOf("old"), -1, "no release date, no age")
    verify(elapsed < 200, "500 update rows built in " + elapsed + " ms")
  }

  // 150 updates (1n2p.38; the cost baseline: Updates built 786 ms at 150 rows): only the
  // rows in view are built, the view is shown within a generous budget, and the cursor's
  // row is kept in view.
  function test_a_hundred_and_fifty_updates_build_only_the_rows_in_view() {
    var addons = []
    for (var i = 0; i < 150; i++) addons.push(addon("Addon" + (1000 + i), "v1", "v2", "update_available"))
    keyClick("2")
    svc.lists = Model.reduceList(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail", "counts": { "unmanaged": 0 },
      "addons": addons }]))
    var started = Date.now()
    keyClick("1")
    var updates = view.currentView
    compare(updates.rowCount, 150)
    var list = findChild(updates, "rowList")
    tryVerify(function() { return builtRows(list, "updateRow_") > 0 }, 3000, "the list built its first rows")
    var elapsed = Date.now() - started
    verify(updates.scrollsItself)
    verify(builtRows(list, "updateRow_") < 60, builtRows(list, "updateRow_") + " rows built for 150")
    verify(elapsed < 1500, "Updates shown in " + elapsed + " ms")
    keyClick("G")
    compare(view.cursor, 149)
    tryVerify(function() {
      var last = updates.rowItem(149)
      var y = last ? last.mapToItem(list, 0, 0).y : -1
      return !!last && y >= 0 && y + last.height <= list.height + 1
    }, 2000, "the cursor's row is in view")
  }

  function test_updates_are_grouped_by_client_with_the_count_U_runs() {
    var updates = content()
    compare(json(updates.rows.map(function(r) { return [r.group, r.groupCount, r.name, r.kind] })),
      json([["Classic Era", "1 update", "Bar", "update"], ["", "", "Plater", "failed"],
        ["Retail", "running · 1 update", "DBM", "update"], ["", "", "WeakAuras", "pinned"]]))
    // Each client's header: its name, whether it runs, its count (§2.2); its rows name
    // no client.
    var header = findChild(row("updateRow", 2), "clientHeader")
    verify(header.visible)
    compare([header.title, header.count], ["Retail", "running · 1 update"])
    verify(!findChild(row("updateRow", 3), "clientHeader").visible)
    // Two clients have updates: Update all does what no client header does.
    compare(updates.clientsWithUpdates, 2)
    verify(findChild(updates, "updateAll").visible)
    compare(findChild(updates, "updateAll").text, "Update all (2)")
    // A running client's rows say so in words (the reload words come from the CLI's
    // own preview, bmcx.5); each row is an AddonRow with its versions.
    compare(findChild(findChild(row("updateRow", 2), "addonRow"), "meta").text, "Retail is running")
    verify(findChild(findChild(row("updateRow", 0), "addonRow"), "meta").text.indexOf("running") === -1)
    compare(findChild(row("updateRow", 2), "addonRow").toVersion, "12.1.15")
    // Each client's header updates that client.
    var clientUpdate = findChild(row("updateRow", 2), "updateClient")
    verify(clientUpdate.visible)
    compare(clientUpdate.text, "Update Retail")
    verify(!findChild(row("updateRow", 3), "updateClient").visible)
    // Update all sits at the right, above the clients' buttons; its tooltip names `U`.
    var updateAll = findChild(updates, "updateAll")
    compare(updateAll.mapToItem(updates, updateAll.width, 0).x, clientUpdate.mapToItem(updates, clientUpdate.width, 0).x)
    compare(updateAll.tooltipText, Model.keyTip("update_all", "updates"))
    verify(updateAll.tooltipText.endsWith("(U)"))
    var underAll = clientUpdate.mapToItem(updates, 0, 0).x
    keyClick("t")
    keyClick("t")
    compare(view.filter, "retail")
    // Under one client its header shows as under All (omad-224l): Update Retail by its
    // player name, never its id (UX-38), where it was; no Update all.
    verify(!findChild(content(), "updateAll").visible)
    verify(findChild(row("updateRow", 0), "clientHeader").visible)
    var lone = findChild(row("updateRow", 0), "updateClient")
    verify(lone.visible)
    compare(lone.text, "Update Retail")
    compare(lone.mapToItem(content(), 0, 0).x, underAll, "the button keeps its place")
    lone.clicked()
    // The update previews with what the rows showed: retail's one update.
    compare(json(svc.runs[0]), json(["update_target", { "target": "retail" }, "Update Retail",
      [shownRow("k-retail", "retail", "DBM", "12.1.14", "12.1.15")]]))
    // `U` under one client does the same.
    keyClick("U")
    compare(json(svc.runs[1]), json(svc.runs[0]))
  }

  function test_u_updates_the_cursored_addon_and_says_so_where_nothing_waits() {
    // Updates: era's Bar, under the cursor.
    keyClick("u")
    compare(json(svc.runs[0]), json(["update_addon", { "target": "era", "addon": "Bar" }, "Update Bar",
      [shownRow("k-era", "era", "Bar", "v1", "v2")]]))
    // Backups binds no `u`: the key says why, and runs nothing.
    keyClick("6")
    keyClick("u")
    compare(svc.runs.length, 1)
    compare(findChild(view, "toastLine").text, "Nothing to update here")
    // The next key clears it.
    keyClick("j")
    compare(view.keyNote, "")
    verify(!findChild(view, "toast").showing)
  }

  function test_u_updates_one_addon_and_p_pins_by_its_state() {
    keyClick("u")
    compare(json(svc.runs[0]), json(["update_addon", { "target": "era", "addon": "Bar" }, "Update Bar",
      [shownRow("k-era", "era", "Bar", "v1", "v2")]]))
    compare(json(words(svc.runs[0])), json(["update", "-t", "era", "--", "Bar"]))
    // A failed check has nothing to update: Plater. The first j highlights Bar, the next
    // moves to Plater.
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick("u")
    compare(svc.runs.length, 1)
    keyClick("j")
    keyClick("j")
    keyClick("p")
    compare(json(svc.runs[1]), json(["unpin", { "target": "retail", "addon": "WeakAuras" }, "Unpin WeakAuras"]))
    keyClick("k")
    keyClick("p")
    compare(json(svc.runs[2]), json(["pin", { "target": "retail", "addon": "DBM" }, "Pin DBM"]))
    // While a change runs, the rows run nothing.
    svc.action = { "label": "Update Bar", "current": 0, "total": 0, "message": "" }
    keyClick("u")
    compare(svc.runs.length, 3)
  }

  // Enter on an Updates row opens the addon's page (1n2p.23); back returns to the row.
  function test_enter_on_an_update_opens_its_page_and_back_returns_to_the_row() {
    keyClick("j")
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 2)
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, 0, "Enter updates nothing")
    compare(view.pages.length, 1)
    compare(view.backText(), "Updates")
    var page = findChild(view, "page").item
    compare([page.name, page.ref], ["DBM", "gh:o/dbm"])
    compare(json(svc.infoReads), json(["gh:o/dbm"]))
    compare(findChild(page, "pageTitle").text, "DBM")
    keyClick(Qt.Key_Escape)
    compare(view.pages.length, 0)
    compare([view.cursor, view.cursorActive], [2, true])
    compare(svc.infoClears, 1)
  }

  function test_e_shows_every_pending_note_of_its_own_row_and_safe_links_only() {
    keyClick("j")
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 2)
    keyClick("e")
    compare(json(svc.notes), json([["retail", "DBM"]]))
    var entry = row("updateRow", 2)
    verify(findChild(entry, "notes").visible)
    compare(findChild(entry, "notesStatus").text, "Reading the release notes…")
    // A late answer for another row is never shown here.
    svc.changelog = { "selection": { "target": "era", "addon": "Bar" }, "data": { "changelog": { "entries": [{ "version": "v2", "text": "Bar notes" }], "more_url": "https://github.com/o/bar/releases" } } }
    compare(findChild(entry, "notesStatus").text, "Reading the release notes…")
    // Every release since the installed one, newest first, and how far behind it is.
    svc.changelog = { "selection": { "target": "retail", "addon": "DBM" }, "data": { "changelog": { "truncated": false,
      "entries": [{ "version": "12.1.16", "text": "Adds the new raid." }, { "version": "12.1.15", "text": "Fixes the pull timer." }],
      "more_url": "https://github.com/o/dbm/releases" } } }
    compare(findChild(entry, "notesStatus").text, "2 releases behind")
    compare(findChild(findChild(entry, "noteEntry_0"), "noteVersion").text, "12.1.16")
    compare(findChild(findChild(entry, "noteEntry_1"), "noteText").text, "Fixes the pull timer.")
    // The notes start under the row's title (omad-8c50i.47), and end at its inset.
    waitForRendering(entry)
    var titleX = findChild(findChild(entry, "addonRow"), "title").mapToItem(entry, 0, 0).x
    compare(findChild(entry, "notesStatus").mapToItem(entry, 0, 0).x, titleX, "the status line under the title")
    compare(findChild(entry, "noteEntry_0").mapToItem(entry, 0, 0).x, titleX, "the first note under the title")
    var note = findChild(entry, "noteEntry_0")
    compare(note.mapToItem(entry, 0, 0).x + note.width, entry.width - Style.spacing.rowPaddingX, "ends at the row's inset")
    var link = findChild(entry, "notesLink")
    verify(link.visible)
    compare(link.text, "More on GitHub")
    link.clicked()
    compare(json(Quickshell.detachedCommands[0]), json(["omarchy-launch-browser", "https://github.com/o/dbm/releases"]))
    svc.changelog = { "selection": { "target": "retail", "addon": "DBM" }, "data": { "changelog": { "entries": [], "more_url": "http://evil.example/x" } } }
    verify(!findChild(entry, "notesLink").visible)
    keyClick("e")
    verify(!findChild(entry, "notes").visible)
  }

  // omad-8c50i.52: a row whose read sent no changelog says the CLI's reason, never "No
  // newer release notes", which is false on a row with an update waiting.
  function test_e_on_a_row_with_no_notes_says_why() {
    keyClick("j")
    keyClick("j")
    keyClick("j")
    keyClick("e")
    var entry = row("updateRow", 2)
    var answer = function(reason) {
      svc.changelog = { "selection": { "target": "retail", "addon": "DBM" },
        "data": { "changelog": null, "changelog_unavailable": reason } }
      return [findChild(entry, "notesStatus").text, findChild(entry, "noteEntries").count, findChild(entry, "notesLink").visible]
    }
    compare(json(answer("not_supported")), json(["Its source has no release notes.", 0, false]))
    compare(json(answer("fetch_failed")), json(["Its source didn't answer.", 0, false]))
    verify(!findChild(entry, "notesStatus").marked, "a reason is no failed read")
    // A changelog with no entries keeps the sentence that is true there.
    svc.changelog = { "selection": { "target": "retail", "addon": "DBM" }, "data": { "changelog": { "entries": [] } } }
    compare(findChild(entry, "notesStatus").text, "No newer release notes")
  }

  // One client behind under All (omad-sj3y): its header's Update {client} is the one bulk
  // button; an Update all beside it would do exactly the same, so the view's header and
  // its room go. The other client's failed check still offers Check again.
  function test_one_client_behind_under_all_has_only_its_headers_update() {
    svc.lists = Model.reduceList(listEnvelope([
      { "id": "era", "key": "k-era", "label": "era", "counts": { "managed": 1, "unmanaged": 0 }, "addons": [
        addon("Plater", "1.0", "1.1", "failed")
      ] },
      { "id": "retail", "key": "k-retail", "label": "retail", "counts": { "managed": 2, "unmanaged": 0 }, "addons": [
        addon("DBM", "12.1.14", "12.1.15", "update_available"),
        addon("Details", "v1", "v2", "update_available")
      ] }
    ]))
    var updates = content()
    compare(updates.count, 2)
    compare(updates.clientsWithUpdates, 1)
    verify(!findChild(updates, "updateAll").visible)
    verify(!findChild(updates, "updatesHeader").visible)
    compare(findChild(updates, "updatesHeader").height, 0)
    var clientUpdate = findChild(row("updateRow", 1), "updateClient")
    verify(clientUpdate.visible)
    compare(clientUpdate.text, "Update Retail")
    verify(!findChild(row("updateRow", 0), "updateClient").visible, "era has nothing to update")
    // `U` still updates the whole scope, previewed with Retail's two rows.
    keyClick("U")
    compare(svc.runs.length, 1)
    compare(svc.runs[0][0], "update_all")
    compare(svc.runs[0][3].length, 2)
  }

  // Checking is the hero's (omad-sj3y): the view has no Check now and no "Checked …" of
  // its own (the footer says when), and `c` still checks from it.
  function test_the_view_leaves_checking_to_the_hero_and_c_still_checks() {
    var updates = content()
    compare(findChild(updates, "checkNow"), null)
    compare(findChild(updates, "checkedLabel"), null)
    keyClick("c")
    compare(svc.checks, 1)
    // A failed check's row offers Check again, never an update.
    var failed = findChild(row("updateRow", 1), "addonRow")
    compare(failed.meta, "Couldn't check GitHub for a new release")
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick("u")
    compare(svc.runs.length, 0)
  }

  // `/` filters the updates as the Addons view does, the count beside it.
  function test_slash_filters_the_updates() {
    var updates = content()
    var field = findChild(updates, "filterField")
    keyClick("/")
    tryVerify(function() { return field.activeFocus })
    verify(updates.typing)
    keyClick("d")
    keyClick("b")
    compare(json(updates.rows.map(function(r) { return r.name })), json(["DBM"]))
    compare(findChild(updates, "filterCount").text, "1 of 4")
    // Update all still updates the whole scope, not only the matches.
    compare(findChild(updates, "updateAll").text, "Update all (2)")
    keyClick(Qt.Key_Escape)
    tryVerify(function() { return !field.activeFocus })
    compare(updates.query, "db")
    keyClick(Qt.Key_Escape)
    compare(updates.query, "")
    compare(updates.rows.length, 4)
  }

  // While a change runs on a row, the row says its own phase; just after, "Updated".
  function test_a_row_shows_its_own_phase_while_its_update_runs() {
    var started = Model.activityStart({ "id": 1, "kind": "mutation", "lane": "mutation", "priority": "user", "template": "update_addon",
      "slots": { "target": "retail", "addon": "DBM" }, "label": "Update DBM" }, Date.now(), svc.lists)
    svc.activity = Model.activityProgress(started, { "event": "progress", "phase": "download", "message": "", "current": 1,
      "total": 1, "target": "retail", "ref": "gh:o/dbm" }, Date.now())
    var dbm = findChild(row("updateRow", 2), "addonRow")
    verify(dbm.pending)
    compare(dbm.pendingText, "Updating… downloading (1 of 1)")
    verify(!findChild(row("updateRow", 0), "addonRow").pending, "another row is not moved")
    // omad-8c50i.47: its spinner turns before the verb, on the meta line; another row's
    // is hidden.
    waitForRendering(dbm)
    var spinner = findChild(dbm, "spinner")
    var meta = findChild(dbm, "meta")
    verify(spinner.visible, "DBM's spinner")
    verify(spinner.mapToItem(dbm, 0, 0).x < meta.mapToItem(dbm, 0, 0).x, "left of its verb")
    compare(meta.text, "Updating… downloading (1 of 1)")
    verify(!findChild(findChild(row("updateRow", 0), "addonRow"), "spinner").visible, "no spinner on another row")
    svc.activity = null
    svc.doneRows = { "retail/DBM": "Updated" }
    verify(!dbm.pending)
    compare(dbm.meta, "Updated")
    waitForRendering(dbm)
    verify(!spinner.visible, "the spinner goes")
    compare(meta.text, "Updated")
    compare(meta.mapToItem(dbm, 0, 0).x, findChild(dbm, "title").mapToItem(dbm, 0, 0).x, "at the title's x")
  }

  function test_nothing_to_update_says_when_it_was_checked() {
    svc.lists = Model.reduceList(listEnvelope([{ "id": "era", "key": "k", "label": "era", "counts": { "unmanaged": 0 },
      "addons": [addon("Bar", "v2", "v2", "current")] }]))
    view.nowMs = Date.parse("2100-01-01T00:25:00Z")
    var empty = findChild(content(), "stateEmpty")
    verify(empty.visible)
    compare(empty.sentence, "All up to date. Checked 25 min ago.")
    verify(!findChild(content(), "updateAll").visible)
  }

  // ------------------------------------------------------------- the views' states (1n2p.19)

  // The rows stay while the list is read again, with a quiet line saying so: Refreshing,
  // never Updating, the verb of an update the rows' own buttons start (omad-8c50i.33).
  function test_a_refresh_never_blanks_the_updates() {
    svc.reading = ["list"]
    var state = findChild(content(), "viewState")
    verify(findChild(state, "stateRefreshing").visible, "refreshing says so")
    compare(findChild(state, "refreshingText").text, "Refreshing…")
    verify(!findChild(state, "stateEmpty").visible)
    compare(content().rows.length, 4, "the rows stay")
    verify(findChild(content(), "updateRow_0").visible)
    svc.reading = []
    verify(!findChild(state, "stateRefreshing").visible)
    // A check for updates (c) says the same over the rows it may change.
    svc.checking = true
    verify(findChild(state, "stateRefreshing").visible, "a check says so")
    compare(findChild(state, "refreshingText").text, "Refreshing…")
    svc.checking = false
  }

  // A check that could not reach a source keeps the rows, says so, and Check now checks.
  function test_a_check_whose_source_did_not_answer_keeps_the_rows_with_check_now() {
    svc.lastCheck = { "at": "2100-01-01T00:00:00Z", "trouble": true, "failed": 0, "outcome": "ok" }
    var notices = findChild(findChild(content(), "viewState"), "stateNotices")
    compare(notices.count, 1)
    var notice = notices.itemAt(0)
    compare(notice.title, "Some sources didn't answer the last check; what they said before is shown.")
    verify(findChild(content(), "updateRow_0").visible, "the rows stay")
    notice.clicked("check")
    compare(svc.checks, 1, "Check now checks")
  }

  // No list yet: loading; a list that could not be read: the sentence and Try again,
  // which reads it again.
  function test_a_first_load_then_a_failed_read_offers_try_again() {
    svc.lists = null
    var state = findChild(content(), "viewState")
    var empty = findChild(state, "stateEmpty")
    verify(empty.visible)
    compare(empty.sentence, "Reading your addons…")
    compare(empty.actionText, "")
    compare(content().rows.length, 0)
    svc.outcomes = { "list": "failed" }
    compare(empty.sentence, "Couldn't read your addons.")
    compare(empty.actionText, "Try again")
    empty.action()
    compare(json(svc.readAgains), json(["updates"]), "Try again reads the view again")
  }

  // Search: the empty box says what to type; a search that failed asks again; skipped
  // sources say why, over the results that came.
  function test_search_says_what_to_type_and_why_sources_were_skipped() {
    keyClick("3")
    var search = content()
    var state = findChild(search, "viewState")
    compare(findChild(state, "stateEmpty").sentence, "Type a name, or paste a link from GitHub, WoWInterface, Tukui or WowAce.")
    findChild(search, "searchField").text = "dbm"
    compare(findChild(state, "stateEmpty").sentence, "Searching…")
    tryVerify(function() { return svc.searches.length === 1 })
    svc.outcomes = { "search": "failed" }
    compare(findChild(state, "stateEmpty").sentence, "The search didn't finish.")
    findChild(state, "stateEmpty").action()
    compare(json(svc.searches), json([["dbm", ""], ["dbm", ""]]), "Try again searches again")
    svc.outcomes = { "search": "ok" }
    svc.search = { "query": "dbm", "rows": [{ "name": "DBM", "ref": "dbm", "source": "catalog", "compat": "", "hints": {} }],
      "skipped": [{ "source": "github", "reason": "offline" }, { "source": "wowi", "reason": "offline" }],
      "selection": { "query": "dbm", "target": "" } }
    verify(!findChild(state, "stateEmpty").visible, "results: no empty state")
    compare(findChild(state, "stateNotices").count, 1)
    compare(findChild(state, "stateNotices").itemAt(0).title, "GitHub and WoWInterface couldn't be searched: offline.")
    compare(search.rowCount, 1)
  }

  // ------------------------------------------------------------- Installed

  function test_installed_rows_carry_their_markers_repair_and_open_their_page() {
    keyClick("2")
    var installed = content()
    // Each client's problems first (Foo's files changed), then its waiting updates, then
    // the rest by name (1n2p.22).
    compare(json(installed.rows.map(function(r) { return [r.group, r.name, r.markers, r.primary] })), json([
      ["Classic Era", "Bar", [], "update"], ["", "Plater", [], ""],
      ["Retail", "Foo", ["modified"], "reinstall"], ["", "DBM", [], "update"], ["", "BigWigs", ["dep"], ""], ["", "WeakAuras", ["pinned"], ""]]))
    // The state in words on an AddonRow: chips, the source and what needs it.
    var bigwigs = findChild(row("installedRow", 4), "addonRow")
    compare(json([bigwigs.title, bigwigs.chips.map(function(c) { return c.text }), bigwigs.meta]),
      json(["BigWigs", ["dependency"], "GitHub · needed by LittleWigs"]))
    var foo = findChild(row("installedRow", 2), "addonRow")
    compare(json([foo.band, foo.chips[0].text, foo.chips[0].urgent, foo.meta]), json(["urgent", "changed on disk", true, "GitHub · 1 file changed on disk"]))
    var dbm = findChild(row("installedRow", 3), "addonRow")
    compare([dbm.fromVersion, dbm.toVersion, dbm.band], ["12.1.14", "12.1.15", "accent"])
    // No state glyph (omad-8c50i.47): a pinned row's name starts where a plain one's does,
    // at the row's inset; it says "pinned" in its chip.
    waitForRendering(installed)
    var weakauras = findChild(row("installedRow", 5), "addonRow")
    var plater = findChild(row("installedRow", 1), "addonRow")
    compare(json(weakauras.chips.map(function(c) { return c.text })), json(["pinned"]))
    var titleX = function(r) { return findChild(r, "title").mapToItem(installed, 0, 0).x }
    compare(titleX(weakauras), titleX(plater), "the pinned and the plain name at one x")
    compare(findChild(weakauras, "title").mapToItem(weakauras, 0, 0).x, Style.spacing.rowPaddingX)
    for (var g = 0; g < 6; g++) compare(findChild(row("installedRow", g), "glyph"), null, "row " + g + " has no glyph")
    // Foo: its first button, Repair, puts back its modified files.
    keyClick("j")
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 2)
    verify(foo.cursored)
    compare(json(foo.actions.map(function(a) { return a.name })), json(["repair", "pin", "restore", "remove"]))
    findChild(foo, "action_repair").clicked()
    compare(json(svc.runs[0]), json(["reinstall", { "target": "retail", "addon": "Foo" }, "Reinstall Foo"]))
    compare(json(words(svc.runs[0])), json(["install", "-t", "retail", "--reinstall", "--", "Foo"]))
    // Enter opens its page (1n2p.23), where Enter on its line repairs it too.
    keyClick(Qt.Key_Return)
    compare(view.pages.length, 1)
    compare(view.backText(), "Addons")
    var page = findChild(view, "page").item
    compare(json(page.rows.map(function(l) { return [l.client, l.primary] })), json([["Retail", "reinstall"], ["Classic Era", ""]]))
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[1]), json(svc.runs[0]))
    keyClick(Qt.Key_Escape)
    compare(view.cursor, 2, "back to Foo's row")
    // BigWigs: nothing waits, so `u` does nothing.
    keyClick("j")
    keyClick("j")
    keyClick("u")
    compare(svc.runs.length, 2)
    keyClick("x")
    compare(json(svc.runs[2]), json(["remove", { "target": "retail", "addon": "BigWigs" }, "Remove BigWigs"]))
    keyClick("p")
    compare(json(svc.runs[3]), json(["pin", { "target": "retail", "addon": "BigWigs" }, "Pin BigWigs"]))
    // `u` updates only an addon a release waits for: nothing for BigWigs, DBM's for DBM.
    keyClick("u")
    compare(svc.runs.length, 4)
    keyClick("k")
    keyClick("u")
    compare(json(svc.runs[4].slice(0, 3)), json(["update_addon", { "target": "retail", "addon": "DBM" }, "Update DBM"]))
    // A row's button acts on its row: DBM's Update.
    findChild(dbm, "action_update").clicked()
    compare(json(svc.runs[5].slice(0, 3)), json(["update_addon", { "target": "retail", "addon": "DBM" }, "Update DBM"]))
  }

  // `/` (1n2p.22): the filter box takes the keys, "n of m" beside it, urgent at none;
  // Down moves the list's cursor, Enter goes to the first match, Esc leaves the box,
  // and Esc again clears the filter with the cursor kept on its addon.
  function test_slash_filters_the_addons_and_esc_drops_it_keeping_the_cursor() {
    keyClick("2")
    var installed = content()
    var field = findChild(installed, "filterField")
    verify(!installed.typing)
    keyClick("/")
    tryVerify(function() { return field.activeFocus })
    verify(installed.typing)
    keyClick("w")
    keyClick("a")
    compare(installed.query, "wa")
    // WeakAuras by name, and Bar ("WoWInterface"? no: GitHub) left out.
    compare(json(installed.rows.map(function(r) { return r.name })), json(["WeakAuras"]))
    compare(findChild(installed, "filterCount").text, "1 of 6")
    keyClick("z")
    compare(findChild(installed, "filterCount").text, "0 of 6")
    verify(findChild(installed, "filterCount").font.bold, "urgent at none")
    verify(!findChild(installed, "stateEmpty").visible, "no empty sentence: the count says it")
    keyClick(Qt.Key_Backspace)
    // Enter: the first match, and the box gives the keys back.
    keyClick(Qt.Key_Return)
    tryVerify(function() { return !installed.typing })
    compare([view.cursor, view.cursorActive], [0, true])
    compare(installed.rows[0].name, "WeakAuras")
    // Esc in the view: the filter goes, the cursor stays on WeakAuras.
    keyClick(Qt.Key_Escape)
    compare(installed.query, "")
    compare(installed.rows[view.cursor].name, "WeakAuras")
    compare(view.cursor, 5)
    verify(view.opened, "Esc cleared the filter; it did not close the panel")
    // In the box, Down moves the list's cursor without leaving the box.
    keyClick("/")
    tryVerify(function() { return field.activeFocus })
    keyClick("b")
    keyClick(Qt.Key_Down)
    verify(field.activeFocus)
    compare(view.cursorActive, true)
    // Esc leaves the box, keeping its text.
    keyClick(Qt.Key_Escape)
    tryVerify(function() { return !field.activeFocus })
    compare(installed.query, "b")
    // `/` where nothing filters (Backups) says why it does nothing.
    keyClick("6")
    keyClick("/")
    compare(findChild(view, "toastLine").text, "Nothing to filter here")
  }

  // `S` (1n2p.22): by name, by recently updated, by source, and back; the cursor stays
  // on the same addon each time.
  function test_S_cycles_three_orders_and_the_cursor_stays_on_its_addon() {
    var listed = listing()
    var times = { "BigWigs": "2026-11-01T00:00:00Z", "DBM": "2026-11-02T00:00:00Z", "Foo": "2026-10-01T00:00:00Z", "WeakAuras": "2026-11-05T00:00:00Z" }
    listed.data.targets[1].addons.forEach(function(a) { a.installed_at = times[a.name]; a.drift = { "state": "clean", "files": 0, "folders": [] } })
    listed.data.targets[1].addons[2].ref = "wowi:1"
    svc.lists = Model.reduceList(listed)
    view.setFilter("retail")
    keyClick("2")
    var installed = content()
    var names = function() { return installed.rows.map(function(r) { return r.name }) }
    compare(json(names()), json(["DBM", "BigWigs", "Foo", "WeakAuras"]))
    keyClick("j")
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 2)
    compare(installed.rows[view.cursor].name, "Foo")
    keyClick("S")
    compare(installed.sort, "recent")
    compare(json(names()), json(["DBM", "WeakAuras", "BigWigs", "Foo"]))
    compare(installed.rows[view.cursor].name, "Foo")
    compare(findChild(installed, "sortLabel").text, "Sorted by recently updated")
    keyClick("S")
    compare(json(names()), json(["DBM", "BigWigs", "WeakAuras", "Foo"]), "GitHub before WoWInterface")
    compare(installed.rows[view.cursor].name, "Foo")
    keyClick("S")
    compare(installed.sort, "name")
    verify(!findChild(installed, "sortLabel").visible)
    compare(installed.rows[view.cursor].name, "Foo")
  }

  // Sharing (1n2p.37): the Addons view's header copies the scope's list (`y`) and pastes
  // one (Ctrl+V); what went on the clipboard flashes, why nothing did is the panel's
  // notice, and both keys and buttons ask the service for the scope's. The header is at
  // the top right, above the first client's header, with no caption (omad-8c50i.10).
  function test_the_share_header_copies_and_pastes_the_scopes_addon_list() {
    keyClick("2")
    var header = findChild(content(), "shareHeader")
    verify(header.visible)
    compare(findChild(content(), "shareLine"), null, "no share line below the list")
    compare(findChild(content(), "shareText"), null, "no caption")
    var copyButton = findChild(header, "copyList")
    var pasteButton = findChild(header, "pasteList")
    // The keys are the tooltips', never the labels' (omad-xdwy).
    compare(copyButton.text, "Copy list")
    compare(pasteButton.text, "Paste list")
    verify(/\(y\)$/.test(copyButton.tooltipText), copyButton.tooltipText)
    verify(/\(Ctrl\+V\)$/.test(pasteButton.tooltipText), pasteButton.tooltipText)
    compare(copyButton.Accessible.name, copyButton.text)
    verify(copyButton.visible && copyButton.enabled && pasteButton.enabled)
    // Side by side at the right: Copy, then Paste at the header's right edge.
    verify(!header.stacked)
    compare(copyButton.y, pasteButton.y)
    verify(copyButton.x + copyButton.width <= pasteButton.x, "Copy before Paste")
    compare(pasteButton.x + pasteButton.width, header.width)
    // Above the first client's header and its first row.
    var first = row("installedRow", 0)
    verify(header.mapToItem(content(), 0, header.height).y <= first.mapToItem(content(), 0, 0).y,
      "the header sits above the first row")
    verify(findChild(first, "clientHeader").visible, "under All the first row carries its client's header")
    // `y` under All: every client's list; the corner toast's flash says what went on
    // the clipboard (omad-92d5), and no view draws a flash of its own.
    keyClick("y")
    compare(json(svc.shareCopies), json([""]))
    svc.shareDone(true, "Copied the addon list of every client: 6 addons")
    compare(findChild(content(), "copyFlash"), null)
    var toast = findChild(view, "toast")
    verify(toast.showing)
    compare(findChild(view, "toastLine").text, "Copied the addon list of every client: 6 addons")
    verify(!findChild(toast, "alertGlyph").visible)
    compare(view.notice, "")
    // A copy that did not happen says so there, with the alert glyph.
    copyButton.clicked()
    compare(json(svc.shareCopies), json(["", ""]))
    svc.shareDone(false, "Couldn't copy (wl-copy is missing)")
    compare(findChild(view, "toastLine").text, "Couldn't copy (wl-copy is missing)")
    verify(findChild(toast, "alertGlyph").visible)
    // Ctrl+V: the paste, its refusal the notice; a preview asked clears it.
    keyClick(Qt.Key_V, Qt.ControlModifier)
    compare(json(svc.sharePastes), json([""]))
    svc.shareDone("The clipboard doesn't hold an addon list. Ask for one copied with Copy list.")
    compare(view.notice, "The clipboard doesn't hold an addon list. Ask for one copied with Copy list.")
    compare(findChild(view, "toastLine").text, "The clipboard doesn't hold an addon list. Ask for one copied with Copy list.")
    pasteButton.clicked()
    svc.shareDone("")
    compare(view.notice, "")
    verify(!toast.showing)
    // On one client, that client's.
    view.setFilter("era")
    keyClick("y")
    keyClick(Qt.Key_V, Qt.ControlModifier)
    compare(json(svc.shareCopies.slice(-1).concat(svc.sharePastes.slice(-1))), json(["era", "era"]))
    // Elsewhere, Ctrl+V says where it works.
    keyClick("1")
    keyClick(Qt.Key_V, Qt.ControlModifier)
    compare(findChild(view, "toastLine").text, "Addon lists paste in Addons (2)")
    compare(svc.sharePastes.length, 3)
  }

  // omad-8c50i.86: a pasted list the clients already match says so in the corner, as Copy
  // list's flash does (no alert glyph, no notice), by the button and by Ctrl+V, whole at
  // 600 and at 400 px.
  function test_a_pasted_list_the_clients_already_match_says_so_in_the_corner() {
    keyClick("2")
    var pasteButton = findChild(findChild(content(), "shareHeader"), "pasteList")
    var toast = findChild(view, "toast")
    var line = findChild(view, "toastLine")
    var words = findChild(line, "alertText")
    var cases = [[600, "", "Clients already match the list provided."], [400, "", "Clients already match the list provided."],
      [600, "era", "Classic Era already matches the list provided."], [400, "era", "Classic Era already matches the list provided."]]
    for (var c of cases) {
      view.width = c[0]
      view.setFilter(c[1])
      for (var how of ["button", "keys"]) {
        var what = c[0] + " px, " + (c[1] || "All") + ", by the " + how
        if (how === "button") pasteButton.clicked()
        else keyClick(Qt.Key_V, Qt.ControlModifier)
        compare(svc.sharePastes[svc.sharePastes.length - 1], c[1], what)
        svc.shareDone("")
        svc.shareMatched(c[2])
        verify(toast.showing, what)
        compare(line.text, c[2], what)
        verify(!findChild(toast, "alertGlyph").visible, what + ": no alert")
        verify(waitForPolish(testCase.Window.window), "the window's layout settles")
        verify(!words.truncated, what + ": whole, not cut")
        verify(words.implicitWidth <= words.width + 0.5, what + ": on one line in the corner (" + words.implicitWidth + " of " + words.width + ")")
        compare(view.notice, "", what + ": no notice")
      }
    }
  }

  // With nothing managed, the header holds Paste list alone, at the right: Copy list is
  // hidden, not dimmed, as Update all is without updates (omad-8c50i.10). `y` still asks,
  // so the player hears why there is nothing to copy.
  function test_the_share_header_pastes_with_no_addons_yet_and_hides_copy() {
    svc.lists = Model.reduceList(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail",
      "counts": { "managed": 0, "unmanaged": 0 }, "addons": [] }]))
    keyClick("2")
    var header = findChild(content(), "shareHeader")
    verify(header.visible, "a new computer starts from a shared list")
    var copyButton = findChild(header, "copyList")
    var pasteButton = findChild(header, "pasteList")
    verify(!copyButton.visible, "nothing to copy: no Copy list")
    verify(pasteButton.visible && pasteButton.enabled)
    verify(!header.stacked)
    compare(pasteButton.x + pasteButton.width, header.width)
    compare(header.height, pasteButton.height, "one line, Paste list's")
    pasteButton.clicked()
    compare(json(svc.sharePastes), json([""]))
    keyClick("y")
    compare(json(svc.shareCopies), json([""]), "y still asks, and the answer says why nothing was copied")
    // One addon in the scope: both.
    svc.lists = Model.reduceList(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail",
      "counts": { "managed": 1, "unmanaged": 0 }, "addons": [addon("DBM", "12.1.14", "12.1.14", "current")] }]))
    verify(copyButton.visible && pasteButton.visible)
    // Under a client with nothing managed, Copy hides again.
    svc.lists = Model.reduceList(listing())
    view.setFilter("era")
    verify(copyButton.visible)
    svc.lists = Model.reduceList(listEnvelope([
      { "id": "era", "key": "k-era", "label": "era", "counts": { "managed": 0, "unmanaged": 0 }, "addons": [] },
      { "id": "retail", "key": "k-retail", "label": "retail", "counts": { "managed": 1, "unmanaged": 0 },
        "addons": [addon("DBM", "12.1.14", "12.1.14", "current")] }]))
    verify(!copyButton.visible, "nothing managed on Classic Era")
    // Before the list is read, no header, and it takes no room.
    svc.lists = null
    verify(!header.visible)
    compare(header.height, 0)
  }

  // omad-8c50i.15: a missing client's scope has no client to paste on. The missing card
  // shows and no share button; Ctrl+V and y ask nothing. Back under All, with live
  // clients beside it, both show again.
  function test_a_missing_clients_scope_has_no_share_header() {
    svc.lists = Model.reduceList(listing())
    svc.targets = svc.targets.concat([{ "id": "classic", "displayName": "Mists of Pandaria Classic", "missing": true,
      "running": false, "runningUnknown": false, "updates": null, "issues": [] }])
    keyClick("2")
    var header = findChild(content(), "shareHeader")
    verify(header.visible, "under All, with live clients")
    verify(findChild(header, "copyList").visible && findChild(header, "pasteList").visible)
    findChild(view, "scope").choose("classic")
    compare(view.filter, "classic")
    var card = findChild(content(), "stateNotice")
    verify(card !== null && card.visible, "the missing card")
    verify(!header.visible, "no share header")
    compare(header.height, 0)
    keyClick(Qt.Key_V, Qt.ControlModifier)
    keyClick("y")
    compare(json(svc.sharePastes), json([]))
    compare(json(svc.shareCopies), json([]))
    findChild(view, "scope").choose("")
    verify(header.visible)
  }

  // The share buttons are on screen when Addons opens, whatever the list's length: above
  // the rows of a short list the frame scrolls (1 and 30 addons), and of a long one that
  // scrolls itself (60), which still fills the room left and no more (omad-8c50i.10).
  function test_the_share_buttons_are_on_screen_when_addons_opens_however_long_the_list() {
    for (var count of [1, 30, 60]) {
      var addons = []
      for (var i = 0; i < count; i++) addons.push(addon("Addon" + (1000 + i), "v1", "v1", "current"))
      svc.lists = Model.reduceList(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail",
        "counts": { "managed": count, "unmanaged": 0 }, "addons": addons }]))
      keyClick("1")
      keyClick("2")
      var installed = content()
      compare(installed.scrollsItself, count > Model.LONG_LIST_ROWS, count + " addons")
      verify(waitForPolish(testCase.Window.window), "the window's layout settles")
      var flick = findChild(view, "contentFlick")
      compare(flick.contentY, 0, count + " addons: the frame opens at the top")
      for (var name of ["copyList", "pasteList"]) {
        var button = findChild(installed, name)
        verify(button.visible, count + " addons: " + name)
        var top = button.mapToItem(flick, 0, 0).y
        verify(top >= 0 && top + button.height <= flick.height,
          count + " addons: " + name + " on screen (" + top + " in " + flick.height + ")")
      }
      if (installed.scrollsItself) {
        verify(flick.contentHeight <= flick.height, "60 addons: the frame's content fits ("
          + flick.contentHeight + " in " + flick.height + ")")
        var list = findChild(installed, "rowList")
        verify(list.mapToItem(flick, 0, list.height).y <= flick.height, "60 addons: the list ends inside the frame's view")
      }
    }
  }

  // When Copy list and Paste list do not fit side by side (a narrow panel at a large text
  // zoom), Paste moves below Copy, both at the right, and neither runs past the edge.
  function test_the_share_buttons_stack_at_the_right_when_they_do_not_fit() {
    keyClick("2")
    var installed = content()
    var header = findChild(installed, "shareHeader")
    var copyButton = findChild(header, "copyList")
    var pasteButton = findChild(header, "pasteList")
    var inside = function(button, what) {
      var x = button.mapToItem(header, 0, 0).x
      verify(x >= 0 && x + button.width <= header.width + 0.5,
        what + ": " + button.objectName + " at " + x + ".." + (x + button.width) + " in 0.." + header.width)
    }
    // The narrowest panel the bar gives, at the largest text zoom.
    view.width = 400
    view.uiScale = 2.0
    verify(waitForPolish(testCase.Window.window))
    compare(header.stacked, header.natural > header.width)
    inside(copyButton, "400 px at zoom 2")
    inside(pasteButton, "400 px at zoom 2")
    // Narrower than the two side by side: stacked. The frame's own margins around the
    // view, in the zoomed canvas's pixels, are kept.
    var margins = view.width / view.uiScale - header.width
    view.width = Math.floor((header.natural - 1 + margins) * view.uiScale)
    verify(waitForPolish(testCase.Window.window))
    verify(header.width < header.natural, header.width + " < " + header.natural)
    verify(header.stacked)
    inside(copyButton, "stacked")
    inside(pasteButton, "stacked")
    verify(pasteButton.y >= copyButton.y + copyButton.height, "Paste below Copy")
    compare(copyButton.x + copyButton.width, header.width)
    compare(pasteButton.x + pasteButton.width, header.width)
    compare(header.height, pasteButton.y + pasteButton.height, "the header holds both lines")
    // Without Copy, Paste alone never stacks.
    svc.lists = Model.reduceList(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail",
      "counts": { "managed": 0, "unmanaged": 0 }, "addons": [] }]))
    verify(!copyButton.visible)
    verify(!header.stacked)
    compare(pasteButton.y, 0)
    inside(pasteButton, "Paste alone")
  }

  // From a binary that counts the folders omaddons does not manage and does not group
  // them into addons (no `unmanaged_addons`): no section for them, and nothing errors.
  function test_unmanaged_folders_alone_are_not_listed_and_an_empty_client_says_how_to_add() {
    keyClick("2")
    compare(findAll(content(), "unmanagedSection").filter(function(s) { return s.text !== "" }).length, 0,
      "no section for Retail's 2 unmanaged folders")
    compare(findChild(content(), "rowButton_take_over"), null, "no Take over in Addons")
    // No text in the view reads as a command line.
    var texts = []
    var collect = function(item) {
      for (var i = 0; i < item.children.length; i++) {
        var c = item.children[i]
        if (typeof c.text === "string" && c.text !== "") texts.push(c.text)
        collect(c)
      }
    }
    collect(content())
    compare(json(texts.filter(function(t) { return t.indexOf("omaddons ") === 0 || t.indexOf(" -t ") >= 0 })), json([]))
    svc.lists = Model.reduceList(listEnvelope([{ "id": "era", "key": "k", "label": "era", "counts": { "unmanaged": 0 }, "addons": [] }]))
    var empty = findChild(content(), "stateEmpty")
    verify(empty.visible)
    compare([empty.sentence, empty.actionText], ["No addons yet. Find some in Search.", "Search"])
    empty.action()
    compare(view.view, "search", "Search opens Search")
  }

  // omad-8c50i.39: two clients, none managed, both holding addons to take over. Updates
  // and Addons say so for both, with See what can be taken over (Enter) and Not now (n).
  // Enter opens Issues on the take-over, one bare `adopt` for both as `status` folds them
  // (omad-take-over-follow-ups-hh9z7.1); n turns `takeOverHint` Off, and both views lead
  // to Search from then on.
  function takeOverScene() {
    var adopt = ["omaddons", "adopt"]
    var reduced = Model.reduceStatus({ "ok": true, "schema_version": "1.1", "tool_version": "0.1.0", "command": "status", "exit_code": 0,
      "data": { "summary": { "state": "idle", "targets": 2, "running": [], "updates": { "available": 0, "targets": [] },
          "issues": { "p0": 0, "p1": 0, "p2": 0, "p3": 0 }, "errors": { "new": 0, "targets": [] }, "check_due": false, "widget_outdated": false },
        "targets": [
          { "id": "era", "display_name": "Classic Era", "addons": { "total": 0 }, "adoptable": 3, "adoptable_addons": 2, "issues": [] },
          { "id": "retail", "display_name": "Retail", "addons": { "total": 0 }, "adoptable": 1, "adoptable_addons": 1, "issues": [] }] },
      "commands": [{ "action": "adopt", "command": adopt.join(" "), "argv": adopt, "destructive": false }] })
    svc.summary = reduced.summary
    svc.targets = reduced.targets
    svc.commands = reduced.commands
    svc.lists = Model.reduceList(listEnvelope([{ "id": "era", "key": "k-era", "label": "era", "counts": { "managed": 0, "unmanaged": 3 }, "addons": [] },
      { "id": "retail", "key": "k-retail", "label": "retail", "counts": { "managed": 0, "unmanaged": 1 }, "addons": [] }]))
  }

  // omad-8c50i.46: with no key cap beside them, both take-over buttons lie inside the empty
  // state at 400 px, plain and doubled; side by side where they fit, else Not now under.
  function test_the_take_over_buttons_fit_a_narrow_panel() {
    takeOverScene()
    for (var scale of [1.0, 2.0]) {
      view.width = 400
      view.uiScale = scale
      keyClick("2")
      var empty = findChild(content(), "stateEmpty")
      verify(empty.visible)
      waitForRendering(empty)
      var flow = findChild(empty, "emptyButtons")
      var see = findChild(empty, "emptyAction")
      var notNow = findChild(empty, "emptySecond")
      var what = "400 px at " + scale + ": " + see.width + " + " + notNow.width + " in " + flow.width + " (empty state " + empty.width + ")"
      for (var button of [see, notNow]) {
        var left = button.mapToItem(empty, 0, 0).x
        var right = button.mapToItem(empty, button.width, 0).x
        verify(left >= 0 && right <= empty.width + 0.5, what + ": " + button.objectName + " inside (" + left + " to " + right + ")")
      }
      if (see.width + Style.spacing.md + notNow.width > flow.width) verify(notNow.y > see.y, what + ": Not now wraps under")
      else compare(notNow.y, see.y, what + ": side by side")
    }
  }

  function test_with_nothing_managed_enter_sees_the_take_overs_and_n_puts_the_offer_away() {
    takeOverScene()
    // As the bar copy does: the setting applied at once, then saved.
    var requested = []
    view.settingRequested.connect(function(key, value) {
      requested.push([key, value])
      var next = Object.assign({}, svc.settings)
      next[key] = value
      svc.settings = next
    })
    var sentence = "No addons managed yet. omaddons can manage the 3 addons already on 2 of your clients safely as they are and "
      + "nothing will be reinstalled or moved in the process."
    // omad-8c50i.46: each button names its key in its tooltip and its description, and
    // nothing draws a key cap beside it.
    for (var key of ["2", "1"]) {
      keyClick(key)
      var empty = findChild(content(), "stateEmpty")
      verify(empty.visible)
      compare([view.view, empty.sentence, empty.actionText, empty.actionTooltip, empty.secondText, empty.secondTooltip],
        [view.view, sentence, "See what can be taken over", "See what can be taken over (Enter)", "Not now", "Not now (n)"])
      var see = findChild(empty, "emptyAction")
      var notNow = findChild(empty, "emptySecond")
      verify(notNow.visible)
      compare([see.tooltipText, see.Accessible.name, see.Accessible.description],
        ["See what can be taken over (Enter)", "See what can be taken over", "See what can be taken over (Enter)"])
      compare([notNow.tooltipText, notNow.Accessible.name, notNow.Accessible.description], ["Not now (n)", "Not now", "Not now (n)"])
      compare(findChild(empty, "keyText"), null, "no key cap")
    }
    // Under one client: its own count.
    view.setFilter("retail")
    compare(findChild(content(), "stateEmpty").sentence, "No addons managed on Retail yet. omaddons can manage the addon already there "
      + "safely as it is and nothing will be reinstalled or moved in the process.")
    view.setFilter("")
    // Enter: Issues, its cursor on Take over all, the take-over of both.
    verify(!view.cursorActive)
    keyClick(Qt.Key_Return)
    compare(view.view, "issues")
    var issues = content()
    var offers = issues.rows.filter(function(r) { return !!r.go && r.go.kind === "adopt" })
    compare(json(offers.map(function(r) { return [r.target, r.fixLabel] })), json([["", "Take over all"]]))
    compare([view.cursorActive, view.cursor], [true, offers[0].index])
    compare(svc.runs.length, 0, "nothing ran")
    // n in Addons: takeOverHint Off; both views lead to Search, in every scope.
    keyClick("2")
    keyClick("n")
    compare(json(requested), json([["takeOverHint", "Off"]]))
    for (var again of ["2", "1"]) {
      keyClick(again)
      var plain = findChild(content(), "stateEmpty")
      compare([view.view, plain.sentence, plain.actionText, findChild(plain, "emptySecond").visible],
        [view.view, "No addons yet. Find some in Search.", "Search", false])
    }
    view.setFilter("era")
    compare(findChild(content(), "stateEmpty").sentence, "No addons on Classic Era yet. Find some in Search.")
    view.setFilter("")
    // Enter and n now do nothing there; Issues keeps the take-over.
    keyClick(Qt.Key_Return)
    keyClick("n")
    compare([view.view, requested.length], ["updates", 1])
    keyClick("5")
    compare(content().rows.filter(function(r) { return !!r.go && r.go.kind === "adopt" }).length, 1)
    compare(svc.runs.length, 0)
  }

  // omad-take-over-follow-ups-hh9z7.1: Take over all previews every client's take-over at
  // once (`adopt --apply`, one plan sheet); in one client's scope the same suggestion is
  // that client's own take-over, as Addons' Take over runs it.
  function test_take_over_all_runs_every_clients_take_over_and_one_clients_scope_its_own() {
    takeOverScene()
    keyClick("5")
    compare(view.view, "issues")
    var all = row("issueRow", 0)
    compare([findChild(all, "headline").text, findChild(all, "issueButton_fix").text],
      ["3 addons on 2 clients were installed by hand or by another addon manager.", "Take over all"])
    compare(content().rows.length, 1)
    findChild(all, "issueButton_fix").clicked()
    compare(json(svc.runs[svc.runs.length - 1]), json(["adopt_all", {}, "Take over the addons on every client"]))
    compare(svc.cliRuns.length, 0, "through the panel's own way")
    for (var scope of [["retail", "1 addon on Retail", "Take over Retail's addons", "Take over the addons on Retail"],
      ["era", "2 addons on Classic Era", "Take over Classic Era's addons", "Take over the addons on Classic Era"]]) {
      view.setFilter(scope[0])
      keyClick("5")
      compare(content().rows.length, 1, scope[0])
      var own = row("issueRow", 0)
      compare([findChild(own, "headline").text, findChild(own, "issueButton_fix").text],
        [scope[1] + (scope[0] === "retail" ? " was" : " were") + " installed by hand or by another addon manager.", scope[2]])
      findChild(own, "issueButton_fix").clicked()
      compare(json(svc.runs[svc.runs.length - 1]), json(["adopt_target", { "target": scope[0] }, scope[3]]))
    }
    view.setFilter("")
  }

  // ---- the addons omaddons doesn't manage (omad-take-over-follow-ups-hh9z7.4)

  // One of `list --unmanaged`'s groups; with no `folders`, the one named as the addon is.
  function unmanaged(name, identified, ignored, folders) {
    return { "name": name, "folders": folders || [name], "ref": identified ? "gh:o/" + name.toLowerCase() : null, "identified": identified, "ignored": ignored }
  }

  // Retail manages `managed` (Bar and Foo) and has DBM, Loose and MyAddon beside them,
  // MyAddon left alone when `alone` is true.
  function unmanagedScene(alone, managed) {
    svc.lists = Model.reduceList(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail", "counts": { "unmanaged": 5 },
      "addons": managed || [addon("Bar", "v1", "v1", "current"), addon("Foo", "v1", "v2", "update_available")],
      "unmanaged_addons": [unmanaged("DBM", true, false, ["DBM-Core", "DBM-StatusBarTimers"]), unmanaged("Loose", false, false),
        unmanaged("MyAddon", true, alone === true, ["MyAddon", "MyAddon_Options"])] }]))
  }

  function kinds() {
    return content().rows.map(function(r) { return r.kind + " " + r.name })
  }

  function lastRun() {
    return svc.runs.length ? svc.runs[svc.runs.length - 1] : null
  }

  // The section after a client's own rows: its sentence, and each addon's buttons, whose
  // tooltips say what they do and name their key. Enter takes over the addon under the
  // cursor and `n` leaves it alone, each naming its primary folder; nothing happens on a
  // row nothing identifies, nor for a key that only a managed addon takes.
  function test_addons_lists_what_omaddons_does_not_manage_with_what_can_be_done() {
    unmanagedScene(false)
    keyClick("2")
    view.setFilter("retail")
    compare(json(kinds()), json(["addon Foo", "addon Bar", "unmanaged DBM", "unmanaged Loose", "unmanaged MyAddon"]))
    laidOut()
    var section = findChild(row("installedRow", 2), "unmanagedSection")
    compare(section.text, "3 addons here were installed by hand or by another addon manager.")
    verify(section.visible && section.height > 0)
    for (var i of [0, 1, 3, 4]) compare(findChild(row("installedRow", i), "unmanagedSection").text, "", "no sentence at " + i)
    var buttons = function(i) {
      return ["take_over", "leave_alone", "ask_again"].filter(function(n) { return findChild(row("installedRow", i), "rowButton_" + n) !== null })
    }
    compare(json([0, 1, 2, 3, 4].map(buttons)),
      json([[], [], ["take_over", "leave_alone"], ["leave_alone"], ["take_over", "leave_alone"]]))
    var dbm = row("installedRow", 2)
    compare([findChild(dbm, "meta").text, findChild(row("installedRow", 3), "meta").text], ["2 folders", "omaddons can't tell where it comes from"])
    compare([findChild(dbm, "rowButton_take_over").text, findChild(dbm, "rowButton_take_over").tooltipText],
      ["Take over", "omaddons will manage DBM from now on, after a confirmation. (Enter)"])
    compare([findChild(dbm, "rowButton_leave_alone").text, findChild(dbm, "rowButton_leave_alone").tooltipText],
      ["Don't ask again", "omaddons will leave DBM as it is and won't offer to take it over again.\nAsk again under Left alone. (n)"])
    verify(!findChild(dbm, "versions").visible, "no version: none is recorded")

    // Enter, then its button: that addon alone, previewed.
    view.moveCursor(2)
    keyClick(Qt.Key_Return)
    compare(json(lastRun()), json(["adopt_folder", { "target": "retail", "folder": "DBM-Core" }, "Take over DBM"]))
    compare(json(words(lastRun())), json(["adopt", "-t", "retail", "--", "DBM-Core"]))
    compare(svc.runAddons[svc.runAddons.length - 1], "DBM", "its name, for the words of how it ends")
    findChild(row("installedRow", 4), "rowButton_take_over").clicked()
    compare(json(lastRun()), json(["adopt_folder", { "target": "retail", "folder": "MyAddon" }, "Take over MyAddon"]))
    compare(view.cursor, 4, "the button's row has the cursor")
    // `n`, then its button.
    keyClick("n")
    compare(json(lastRun()), json(["ignore", { "target": "retail", "folder": "MyAddon" }, "Leave MyAddon alone"]))
    compare(json(words(lastRun())), json(["ignore", "-t", "retail", "--", "MyAddon"]))
    findChild(row("installedRow", 3), "rowButton_leave_alone").clicked()
    compare(json(lastRun()), json(["ignore", { "target": "retail", "folder": "Loose" }, "Leave Loose alone"]))
    compare(svc.runs.length, 4)
    // Nothing identifies Loose, so Enter has nothing to run; no key of a managed addon's
    // acts on it either.
    compare(view.cursor, 3)
    for (var key of [Qt.Key_Return, Qt.Key_Space, "u", "p", "x", "r"]) keyClick(key)
    compare([svc.runs.length, view.topPage, findChild(view, "chooser").opened], [4, null, false])
    // While a change runs, nothing more starts, and the buttons say so.
    svc.action = { "label": "Update all", "current": 0, "total": 0, "message": "" }
    verify(!findChild(row("installedRow", 2), "rowButton_take_over").enabled)
    keyClick("n")
    compare(svc.runs.length, 4)
    svc.action = null
    verify(findChild(row("installedRow", 2), "rowButton_take_over").enabled)
    // In every order they come last, and the filter finds them by name.
    for (var sort = 0; sort < Model.INSTALLED_SORTS.length; sort++) {
      keyClick("S")
      compare(json(kinds().slice(2)), json(["unmanaged DBM", "unmanaged Loose", "unmanaged MyAddon"]), content().sort)
    }
    content().query = "loo"
    compare(json(kinds()), json(["unmanaged Loose"]))
    compare(findChild(content(), "filterCount").text, "1 of 5")
    content().query = ""
    // With no row highlighted, as in a panel just opened, a key changes nothing there.
    unmanagedScene(false, [])
    svc.settings = Object.assign({}, svc.settings, { "takeOverHint": "Off" })
    view.cursor = 0
    view.cursorActive = false
    compare(kinds()[0], "unmanaged DBM")
    for (var press of ["n", Qt.Key_Return]) keyClick(press)
    compare(svc.runs.length, 4)
  }

  // The addons left alone wait in a closed group at the client's end: Enter, Space and a
  // click open and close it, the cursor staying on its title; Ask again (Enter) takes the
  // choice back. A client whose addons are all left alone shows that group alone.
  function test_addons_left_alone_wait_in_a_closed_group_and_can_be_asked_about_again() {
    unmanagedScene(true)
    keyClick("2")
    view.setFilter("retail")
    compare(json(kinds().slice(2)), json(["unmanaged DBM", "unmanaged Loose", "left_alone_title Left alone (1)"]))
    compare(findChild(row("installedRow", 2), "unmanagedSection").text, "2 addons here were installed by hand or by another addon manager.")
    var title = function() { return findChild(row("installedRow", 4), "leftAloneTitle") }
    verify(title().visible)
    verify(!findChild(row("installedRow", 4), "addonRow").visible, "its title, and no addon's row")
    compare([title().Accessible.role, title().Accessible.name, title().Accessible.description],
      [Accessible.Button, "Left alone (1)", "Show the addons omaddons leaves alone"])
    view.moveCursor(4)
    verify(title().hasCursor)
    // `n` is no addon's here, and Enter opens the group.
    keyClick("n")
    compare(svc.runs.length, 0)
    keyClick(Qt.Key_Return)
    compare(json(kinds().slice(4)), json(["left_alone_title Left alone (1)", "left_alone MyAddon"]))
    compare([view.cursor, title().Accessible.description], [4, "Hide the addons omaddons leaves alone"])
    keyClick(Qt.Key_Space)
    compare(content().rows.length, 5, "Space closes it")
    laidOut()
    mouseClick(title(), 40, title().height / 2)
    compare([content().rows.length, view.cursor], [6, 4], "a click opens it")
    // Ask again, by its button and by Enter; `n` is nothing there.
    laidOut()
    var mine = row("installedRow", 5)
    compare(findChild(mine, "rowButton_take_over"), null, "no Take over on one left alone")
    var again = findChild(mine, "rowButton_ask_again")
    compare([again.text, again.tooltipText], ["Ask again", "omaddons will offer to take over MyAddon again. (Enter)"])
    again.clicked()
    var asked = ["unignore", { "target": "retail", "folder": "MyAddon" }, "Ask about MyAddon again"]
    compare(json(lastRun()), json(asked))
    compare(json(words(lastRun())), json(["unignore", "-t", "retail", "--", "MyAddon"]))
    view.moveCursor(5)
    keyClick("n")
    compare(svc.runs.length, 1)
    keyClick(Qt.Key_Return)
    compare([svc.runs.length, json(lastRun())], [2, json(asked)])
    // The filter shows the one it matches, its group opened for it.
    content().leftAlone = {}
    content().query = "myad"
    compare(json(kinds()), json(["left_alone_title Left alone (1)", "left_alone MyAddon"]))
    content().query = ""
    // All of them left alone: the group alone, with no sentence.
    svc.lists = Model.reduceList(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail", "counts": { "unmanaged": 1 },
      "addons": [addon("Bar", "v1", "v1", "current")], "unmanaged_addons": [unmanaged("DBM", true, true)] }]))
    compare(json(kinds()), json(["addon Bar", "left_alone_title Left alone (1)"]))
    compare(findAll(content(), "unmanagedSection").filter(function(s) { return s.text !== "" }).length, 0)
  }

  // The cursor goes with an addon taken over or asked about again, whose row moves once
  // that lands, so the next key is never another addon's; unless the player went on to
  // another row. After Don't ask again it stays, on the next addon.
  function test_the_cursor_follows_an_addon_whose_row_moves() {
    var managed = [addon("Bar", "v1", "v1", "current"), addon("Foo", "v1", "v1", "current")]
    unmanagedScene(true, managed)
    keyClick("2")
    view.setFilter("retail")
    view.moveCursor(4)
    keyClick(Qt.Key_Return)
    var at = function() { return content().rows[view.cursor].kind + " " + content().rows[view.cursor].name }
    var moved = function(alone, rows) {
      unmanagedScene(alone, rows)
      return [view.cursorActive, at()]
    }
    // Ask again: MyAddon, from Left alone to the others.
    view.moveCursor(5)
    compare(at(), "left_alone MyAddon")
    keyClick(Qt.Key_Return)
    compare(moved(true, managed), [true, "left_alone MyAddon"], "a read before it lands moves nothing")
    compare(moved(false, managed), [true, "unmanaged MyAddon"])
    // Don't ask again: MyAddon goes, and the cursor is on what is there now.
    var index = view.cursor
    keyClick("n")
    moved(true, managed)
    compare(view.cursor, index)
    // Ask again, and off to another row before it lands: it stays there.
    view.moveCursor(5)
    keyClick(Qt.Key_Return)
    view.moveCursor(0)
    compare(moved(false, managed), [true, "addon Bar"])
    // Take over, its button: DBM, to the managed rows.
    findChild(row("installedRow", 2), "rowButton_take_over").clicked()
    compare(at(), "unmanaged DBM")
    svc.lists = Model.reduceList(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail", "counts": { "unmanaged": 3 },
      "addons": managed.concat([addon("DBM", "v1", "v2", "update_available")]),
      "unmanaged_addons": [unmanaged("Loose", false, false), unmanaged("MyAddon", true, false)] }]))
    compare([view.cursor, at()], [0, "addon DBM"])
    // A later read moves it no more: it stays on the row the player went on to.
    keyClick("j")
    compare(at(), "addon Bar")
    compare(moved(false, managed), [true, "addon Bar"])
    // Don't ask again on an addon whose take-over was asked for and called off: the
    // cursor stays in its place, on the next addon.
    view.moveCursor(2)
    compare(at(), "unmanaged DBM")
    keyClick(Qt.Key_Return)
    keyClick("n")
    svc.lists = Model.reduceList(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail", "counts": { "unmanaged": 3 },
      "addons": managed, "unmanaged_addons": [unmanaged("DBM", true, true), unmanaged("Loose", false, false)] }]))
    compare([view.cursor, at()], [2, "unmanaged Loose"])
  }

  // ------------------------------------------------------------- the cursor and a list read again

  // What the list view `name` shows with `names` on Retail, read again (omad-yyrsd).
  function listed(name, names) {
    if (name === "updates" || name === "installed") {
      svc.lists = Model.reduceList(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail", "counts": { "unmanaged": 0 },
        "addons": names.map(function(n) { return addon(n, "v1", name === "updates" ? "v2" : "v1", name === "updates" ? "update_available" : "current") }) }]))
    } else if (name === "errors") {
      var errors = errorsEnvelope(false)
      var retail = errors.data.targets[1]
      retail.addons = names.map(function(n) {
        return Object.assign({}, retail.addons[0], { "addon": n, "count": 200 - n.charCodeAt(0) })
      })
      svc.errors = Model.reduceErrors(errors)
    } else if (name === "issues") {
      svc.targets = [{ "id": "retail", "displayName": "Retail", "running": false, "runningUnknown": false, "clientDir": "/games/retail",
        "updates": null, "issues": names.map(function(n) {
          var argv = ["omaddons", "install", n, "-t", "retail", "--reinstall"]
          return { "id": "fm-1", "severity": "P2", "urgent": false, "title": n + "'s files changed on disk", "addon": n,
            "remediation": Model.cliAction(argv.join(" "), argv, false), "explain": null, "forced": false, "autoFixable": false }
        }) }]
    } else if (name === "backups") {
      var backups = backupsEnvelope()
      var client = backups.data.targets[1]
      client.backups = names.map(function(n, i) {
        return Object.assign({}, client.backups[0], { "id": listedId(name, n), "created_at": "2099-12-" + (30 - i) + "T00:00:00Z" })
      })
      client.shown = client.total = names.length
      svc.backups = Model.reduceBackups(backups)
    } else {
      svc.history = Model.reduceHistory({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION,
        "command": "history", "exit_code": 0, "partial": false, "warnings": [], "commands": [],
        "data": { "truncated": false, "entries": names.map(function(n) {
          return { "tx": listedId(name, n).replace("RUN", "TXN"), "run": listedId(name, n), "kind": "update", "at": "2099-12-31T00:00:00Z",
            "actor": "cli", "target": { "id": "retail", "key": "k-retail" },
            "ops": [{ "op": "replace", "addon": n }],
            "items": [{ "addon": n, "change": "updated", "folders": 1, "from_version": "v1", "to_version": "v2" }] }
        }) } })
    }
  }

  // What names `n`'s row there, and what the key on it acts on: the addon, or the id of
  // its backup or its change.
  function listedId(name, n) {
    return name === "backups" ? "01RET00000000000000000000" + n[0] : name === "history" ? "01RUN00000000000000000000" + n[0] : n
  }

  function test_a_list_read_again_keeps_the_cursor_on_its_row_data() {
    return [
      { "tag": "updates", "key": "u", "modifiers": Qt.NoModifier },
      { "tag": "installed", "key": "x", "modifiers": Qt.NoModifier },
      { "tag": "errors", "key": "u", "modifiers": Qt.NoModifier },
      { "tag": "issues", "key": Qt.Key_Return, "modifiers": Qt.NoModifier },
      { "tag": "backups", "key": "x", "modifiers": Qt.NoModifier },
      { "tag": "history", "key": Qt.Key_Z, "modifiers": Qt.ControlModifier }
    ]
  }

  // omad-yyrsd: an open panel reads its list again after any change, the panel's own or
  // the CLI's, and rows come and go. The cursor stays on the row it highlights, by its
  // key, so the next key acts on the row the player looked at; on the row that took its
  // place once it is gone, never past the last.
  function test_a_list_read_again_keeps_the_cursor_on_its_row(data) {
    view.setFilter("retail")
    view.showView(data.tag)
    var keys = function() { return content().rows.map(function(r) { return r.key }) }
    // The name whose row the cursor is on, its place, and what the key acts on there.
    var stands = function(names, want, place) {
      var what = data.tag + " with " + json(names)
      listed(data.tag, names)
      compare(keys().length, names.length, what)
      compare(keys().filter(function(k, i, all) { return all.indexOf(k) === i }).length, names.length, what + ": each row's key is its own")
      compare([view.cursorActive, view.cursor], [true, place], what)
      verify(keys()[view.cursor].indexOf(listedId(data.tag, want)) >= 0, what + ": on " + want + ", not " + keys()[view.cursor])
      var runs = svc.runs.length
      keyClick(data.key, data.modifiers)
      compare(svc.runs.length, runs + 1, what + ": the key runs")
      verify(json(svc.runs[runs][1]).indexOf(listedId(data.tag, want)) >= 0, what + ": the key acts on " + want + ": " + json(svc.runs[runs]))
    }
    // Nothing highlighted: a refresh highlights nothing.
    listed(data.tag, ["Bravo", "Charlie", "Delta"])
    compare([view.cursorActive, view.cursor], [false, 0])
    listed(data.tag, ["Alpha", "Bravo", "Charlie", "Delta"])
    compare([view.cursorActive, view.cursor], [false, 0])
    listed(data.tag, ["Bravo", "Charlie", "Delta"])
    view.moveCursor(1)
    stands(["Alpha", "Bravo", "Charlie", "Delta"], "Charlie", 2)
    stands(["Charlie", "Delta"], "Charlie", 0)
    stands(["Alpha", "Bravo", "Charlie", "Delta"], "Charlie", 2)
    // Its row gone: the one that took its place, then the last.
    stands(["Alpha", "Bravo", "Delta"], "Delta", 2)
    stands(["Alpha", "Bravo"], "Bravo", 1)
    // Empty between two reads.
    listed(data.tag, [])
    compare(keys(), [])
    stands(["Alpha", "Bravo", "Charlie"], "Bravo", 1)
    // Moved since, by a key: the new row is the one it stays on.
    keyClick("j")
    stands(["Bravo", "Charlie"], "Charlie", 1)
    // Another view and back: the first row, as ever.
    view.showView("search")
    view.showView(data.tag)
    compare(view.cursor, 0)
    stands(["Alpha", "Bravo", "Charlie"], "Bravo", 1)
    // Another client, or every one: the first row.
    view.setFilter("")
    compare(view.cursor, 0)
  }

  // Back from a page: on the row that opened it, wherever it is by then.
  function test_back_from_a_page_is_on_the_row_that_opened_it() {
    view.setFilter("retail")
    listed("updates", ["Bravo", "Charlie"])
    view.moveCursor(1)
    keyClick(Qt.Key_Return)
    compare(view.pages.length, 1)
    listed("updates", ["Alpha", "Bravo", "Charlie"])
    verify(view.pop())
    compare([view.cursorActive, view.cursor, content().rows[view.cursor].name], [true, 2, "Charlie"])
    // Gone under the page: the last row, when its place is past it.
    keyClick(Qt.Key_Return)
    listed("updates", ["Alpha"])
    verify(view.pop())
    compare([view.cursorActive, view.cursor], [true, 0])
    // And the cursor still keeps its row after that.
    listed("updates", ["Aaron", "Alpha"])
    compare(view.cursor, 1)
  }

  // Under a still pointer the rows move and the cursor stays on its row; the pointer
  // takes it again once it moves.
  function test_rows_read_again_under_a_still_pointer_keep_the_cursor() {
    view.setFilter("retail")
    listed("updates", ["Bravo", "Charlie", "Delta"])
    laidOut()
    var over = row("updateRow", 1)
    var at = over.mapToItem(testCase, 40, over.height / 2)
    mouseMove(testCase, at.x, at.y)
    mouseMove(testCase, at.x + 6, at.y)
    compare([view.cursorActive, view.cursor], [true, 1])
    listed("updates", ["Alpha", "Bravo", "Charlie", "Delta"])
    laidOut()
    compare(content().rows[view.cursor].name, "Charlie")
    mouseMove(testCase, at.x + 6, at.y)
    compare(content().rows[view.cursor].name, "Charlie", "the pointer is where it was")
    mouseMove(testCase, at.x + 12, at.y)
    compare(content().rows[view.cursor].name, "Bravo", "the pointer moved")
  }

  // A long list (past LONG_LIST_ROWS): the cursor stays on its row, and the list where the
  // player scrolled it; and after the list was short for a while, the cursor's row still
  // comes into view.
  function test_a_long_list_read_again_stays_where_it_is() {
    view.setFilter("retail")
    view.showView("installed")
    var names = []
    for (var i = 0; i < 80; i++) names.push("Addon" + (100 + i))
    listed("installed", names)
    var list = findChild(content(), "rowList")
    laidOut()
    view.moveCursor(40)
    laidOut()
    verify(list.rowItem(40) !== null, "the cursor's row is in view")
    // The player reads further down with the wheel, the cursor's row out of view. The row
    // at the top of what shows, and how far it is scrolled out:
    var reads = function() {
      var at = list.indexAt(0, list.contentY)
      return [content().rows[at].name, Math.round(list.contentY - list.rowItem(at).y)]
    }
    // Once the move has settled (VirtualList.positionCursor).
    wait(300)
    list.positionViewAtIndex(60, ListView.Beginning)
    list.contentY += 13
    laidOut()
    compare(reads(), ["Addon160", 13])
    for (var now of [names, ["Aardvark"].concat(names), names.slice(5), ["Aardvark"].concat(names)]) {
      listed("installed", now)
      laidOut()
      var place = now.indexOf("Addon140")
      compare([view.cursor, list.cursor, content().rows[view.cursor].name], [place, place, "Addon140"], now.length + " addons")
      compare(reads(), ["Addon160", 13], now.length + " addons: the list stays where it is")
    }
    // The row at the top gone: the one that took its place.
    listed("installed", ["Aardvark"].concat(names).filter(function(n) { return n !== "Addon160" }))
    laidOut()
    compare(reads(), ["Addon161", 13])
    // At the list's top, it stays there, where a new row shows.
    list.positionViewAtBeginning()
    listed("installed", names)
    listed("installed", ["Aardvark"].concat(names))
    laidOut()
    compare(reads(), ["Aardvark", 0])
    // Near its end, it ends with the rows.
    list.positionViewAtEnd()
    listed("installed", ["Aardvark"].concat(names.slice(0, 70)))
    laidOut()
    var under = list.originY + list.contentHeight - list.contentY - list.height
    verify(under >= 0 && under <= list.spacing, "the last row is at the bottom: " + under)
    // Another order is another list: from its top, or where the cursor's row is.
    listed("installed", ["Aardvark"].concat(names))
    view.cursorActive = false
    list.positionViewAtIndex(60, ListView.Beginning)
    keyClick("S")
    laidOut()
    verify(list.atYBeginning)
    for (var back = 1; back < 3; back++) keyClick("S")
    compare(content().sort, "name")
    view.moveCursor(41)
    // Short, by its filter, then long again.
    keyClick("/")
    for (var c of ["1", "4", "0"]) keyClick(c)
    compare([content().rowCount, content().scrollsItself], [1, false])
    compare([view.cursorActive, content().rows[view.cursor].name], [true, "Addon140"])
    keyClick(Qt.Key_Escape)
    keyClick(Qt.Key_Escape)
    verify(content().scrollsItself)
    compare([view.cursor, list.cursor], [41, 41])
    laidOut()
    verify(list.rowItem(41) !== null, "the cursor's row is in view")
    keyClick("G")
    compare([view.cursor, list.cursor], [80, 80])
  }

  // With nothing managed, the take-over sentence stays on top and the section follows.
  // Enter and `n` are the sentence's buttons until a row has the cursor, and then that
  // row's: the same key never puts the whole offer away while a player points at one addon.
  function test_with_nothing_managed_the_section_follows_the_take_over_sentence() {
    takeOverScene()
    unmanagedScene(false, [])
    var requested = []
    view.settingRequested.connect(function(key, value) { requested.push([key, value]) })
    keyClick("2")
    view.setFilter("retail")
    var empty = findChild(content(), "stateEmpty")
    verify(empty.visible)
    compare(empty.actionText, "See what can be taken over")
    laidOut()
    var first = row("installedRow", 0)
    verify(first.mapToItem(content(), 0, 0).y >= empty.mapToItem(content(), 0, empty.height).y, "the section is below the sentence")
    compare(findChild(first, "unmanagedSection").text, "3 addons here were installed by hand or by another addon manager.")
    verify(!view.cursorActive)
    // A row under the cursor: its own.
    keyClick("j")
    compare([view.cursorActive, view.cursor], [true, 0])
    keyClick(Qt.Key_Return)
    keyClick("n")
    compare(json(svc.runs.map(function(r) { return r[0] })), json(["adopt_folder", "ignore"]))
    compare([view.view, requested.length], ["installed", 0])
    // None: the sentence's.
    view.cursorActive = false
    keyClick("n")
    compare(json(requested), json([["takeOverHint", "Off"]]))
    view.cursorActive = false
    keyClick(Qt.Key_Return)
    compare([view.view, svc.runs.length], ["issues", 2])
  }

  function test_an_incompatible_binary_leaves_the_rows_inert() {
    keyClick("2")
    svc.phase = "incompatible"
    keyClick(Qt.Key_Return)
    keyClick("x")
    keyClick("p")
    compare(svc.runs.length, 0)
  }

  // ------------------------------------------------------------- Issues

  // `errors --json` as the binary prints it: era without BugGrabber; on retail, Foo
  // (an update waiting) with a Lua runtime error and a custom message, Bar current, one
  // report received from another player.
  function errorsEnvelope(partial) {
    var error = function(kind, message, chars, location, stack) {
      return { "fingerprint": "e:" + location, "database": "db-1", "origin": "local", "message_kind": kind, "message": message,
        "message_chars": chars, "location": location, "attribution": { "method": "first_addon_frame", "confidence": "high" },
        "type": "error", "count": 2, "sessions": 1, "new": true, "stack": stack }
    }
    return { "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": "errors", "exit_code": 0,
      "partial": false, "warnings": [],
      "commands": [{ "action": "install_buggrabber", "command": "omaddons install buggrabber -t era",
        "argv": ["omaddons", "install", "buggrabber", "-t", "era"], "destructive": false }],
      "data": { "targets": [
        { "target": { "id": "era" }, "capture": "none", "coverage": "complete", "files": { "partial": 0 }, "databases": [],
          "summary": { "new": 0, "received": 0 }, "addons": [], "dismiss": { "precondition": "pc1:" + "1".repeat(64) } },
        { "target": { "id": "retail" }, "capture": "buggrabber", "coverage": "complete", "files": { "partial": partial ? 1 : 0 },
          "databases": [{ "id": "db-1", "state": partial ? "partial" : "complete" }],
          "summary": { "new": 3, "received": 1 }, "dismiss": { "precondition": "pc1:" + "2".repeat(64) },
          "addons": [
            { "addon": "Foo", "managed": true, "kind": "addon", "version": "v1", "latest": { "version": "v2", "status": "update_available" },
              "count": 4, "new": 2, "errors": [error("lua_runtime", "attempt to index a nil value (field 'x')", null, "Foo/core.lua:12", ["Foo/core.lua:12: in function 'Refresh'"]),
                error("custom", null, 25, "Foo/boss.lua:3", [])] },
            { "addon": "Bar", "managed": true, "kind": "addon", "version": "v1", "latest": { "version": "v1", "status": "current" },
              "count": 1, "new": 1, "errors": [error("lua_runtime", "attempt to call a nil value", null, "Bar/x.lua:1", ["Bar/x.lua:1: in main chunk"])] }
          ] }
      ] } }
  }

  function issuesReady(partial) {
    var reinstall = ["omaddons", "install", "Plater", "-t", "era", "--reinstall"]
    svc.targets = [
      { "id": "era", "running": false, "runningUnknown": false, "clientDir": "/games/era", "updates": null, "issues": [
        { "id": "fm-1", "severity": "P2", "urgent": false, "title": "Plater's files changed on disk", "addon": "Plater",
          "remediation": Model.cliAction(reinstall.join(" "), reinstall, false), "explain": null, "forced": false, "autoFixable": false },
        { "id": "fm-2", "severity": "P0", "urgent": true, "title": "a journal waits for repair", "addon": null,
          "remediation": Model.cliAction("see README: Troubleshooting", null, false), "explain": null, "forced": false, "autoFixable": false }
      ] },
      { "id": "retail", "running": false, "runningUnknown": false, "clientDir": "/games/retail", "updates": null, "issues": [] }
    ]
    svc.errors = Model.reduceErrors(errorsEnvelope(partial))
    keyClick("5")
    compare(view.view, "issues")
  }

  // The Errors view (4, 1n2p.27) over the same clients and errors.
  function errorsReady(partial) {
    issuesReady(partial)
    keyClick("4")
    compare(view.view, "errors")
  }

  // Every text a view shows, depth first.
  function texts(item) {
    var out = []
    var collect = function(i) {
      for (var c = 0; c < i.children.length; c++) {
        var child = i.children[c]
        if (child.visible !== false && typeof child.text === "string" && child.text !== "") out.push(child.text)
        collect(child)
      }
    }
    collect(item)
    return out
  }

  // `status`'s warnings, reduced as the service reduces them.
  function statusWarnings(warnings) {
    return Model.reduceStatus({ "ok": true, "schema_version": "1.1", "tool_version": "0.1.0", "command": "status",
      "exit_code": 0, "data": { "targets": [] }, "warnings": warnings }).warnings
  }

  function test_issues_lists_each_clients_problems_in_words_then_notes_never_lua_errors() {
    svc.statusWarnings = statusWarnings([
      { "code": "journal_pending", "message": "unfinished transactions wait", "fix": "quit the game", "fix_argv": null },
      { "code": "unknown_flavor", "message": "xyz: an unknown flavor folder", "fix": "set its family: omaddons config set targets.xyz.family <family>", "fix_argv": null }])
    issuesReady(false)
    var issues = content()
    compare(json(issues.rows.map(function(r) { return [r.index, r.kind, r.severityWord] })),
      json([[0, "problem", "Broken"], [1, "problem", "Worth fixing"], [2, "note", ""]]))
    // The client's header: its name (these clients carry no player name: their ids) and
    // how many problems; its rows name no client (§2.2).
    var header = findChild(findChild(issues, "issuesSection_client/era"), "issuesSection")
    compare([header.title, header.count], ["era", "2 problems"])
    compare(findChild(row("issueRow", 0), "severity").text, "Broken")
    compare(findChild(row("issueRow", 0), "headline").text, "a journal waits for repair")
    // No mark before the words (omad-8c50i.47): the bold severity word and the sentence
    // start at the row's inset, beside the urgent band of a broken one.
    waitForRendering(issues)
    for (var g = 0; g < 3; g++) {
      var entry = row("issueRow", g)
      compare(findChild(entry, "glyph"), null, "row " + g + " has no glyph")
      compare(findChild(entry, "headline").mapToItem(entry, 0, 0).x, Style.spacing.rowPaddingX, "row " + g + "'s sentence at the inset")
    }
    compare(findChild(row("issueRow", 0), "severity").mapToItem(row("issueRow", 0), 0, 0).x, Style.spacing.rowPaddingX)
    verify(findChild(row("issueRow", 0), "band").visible, "the broken row's urgent band")
    verify(findChild(row("issueRow", 0), "severity").font.bold)
    // The broken one first; its prose remediation is a sentence, never a button.
    compare(findChild(row("issueRow", 0), "prose").text, "see README: Troubleshooting")
    verify(!findChild(row("issueRow", 0), "buttons").visible)
    verify(!findChild(row("issueRow", 0), "commandText").visible)
    keyClick(Qt.Key_Return)
    compare(svc.runs.length + svc.cliRuns.length, 0)
    // The reinstall is a named fix that previews through its template, as Addons' Repair.
    compare(findChild(row("issueRow", 1), "issueButton_fix").text, "Repair Plater")
    compare(findChild(row("issueRow", 1), "issueButton_fix").tooltipText, "", "a fix has no tooltip (omad-vqkd)")
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[0]), json(["reinstall", { "target": "era", "addon": "Plater" }, "Repair Plater"]))
    compare(json(words(svc.runs[0])), json(["install", "-t", "era", "--reinstall", "--", "Plater"]))
    compare(svc.cliRuns.length, 0, "never the remediation argv run as is")
    // The note: the code's words, under Notes; its prose fix (it names a config key) is not
    // shown, and journal_pending is the problems' to say.
    compare(findChild(row("issueRow", 2), "headline").text, "A client's game version isn't recognized, so omaddons treats it carefully.")
    verify(!findChild(row("issueRow", 2), "prose").visible)
    var shown = texts(issues)
    verify(shown.indexOf("unfinished transactions wait") < 0, json(shown))
    // No Lua error, and no command line, anywhere in the view.
    for (var t = 0; t < shown.length; t++) {
      verify(shown[t].indexOf("omaddons ") !== 0 && shown[t].indexOf("attempt to") < 0, shown[t])
    }
  }

  // omad-5cg5: a warning that names its client (`targets`) says it by name, and shows under
  // that client's scope; under another client's it does not.
  function test_a_note_about_a_client_names_it_and_follows_its_scope() {
    svc.statusWarnings = statusWarnings([
      { "code": "unknown_flavor", "message": "era: an unknown version", "fix": null, "fix_argv": null, "targets": ["era"] }])
    issuesReady(false)
    view.setFilter("era")
    var notes = content().rows.filter(function(r) { return r.kind === "note" })
    compare(json(notes.map(function(r) { return [r.title, r.target] })),
      json([["era's game version isn't recognized, so omaddons treats it carefully.", "era"]]))
    view.setFilter("retail")
    compare(content().rows.filter(function(r) { return r.kind === "note" }).length, 0)
    view.setFilter("")
  }

  // `status`'s recommendations (1n2p.28): suggestions in words with a named fix, each run
  // through its template, the frame's own action, or the view that does it.
  function test_suggestions_run_through_their_templates_and_views() {
    var adopt = ["omaddons", "adopt", "-t", "retail"]
    var check = ["omaddons", "outdated"]
    var backup = ["omaddons", "backup", "create", "-t", "retail"]
    var errors = ["omaddons", "errors"]
    var reduced = Model.reduceStatus({ "ok": true, "schema_version": "1.1", "tool_version": "0.1.0", "command": "status", "exit_code": 0,
      "data": { "summary": { "state": "idle", "targets": 2, "running": [], "updates": { "available": 0, "targets": [] },
          "issues": { "p0": 0, "p1": 0, "p2": 0, "p3": 0 }, "errors": { "new": 0, "targets": [] }, "check_due": true, "widget_outdated": false },
        "targets": [{ "id": "retail", "display_name": "Retail", "adoptable": 3, "adoptable_addons": 2, "issues": [] }, { "id": "era", "display_name": "Classic Era", "issues": [] }] },
      "commands": [{ "action": "adopt", "command": adopt.join(" "), "argv": adopt, "destructive": false },
        { "action": "check_updates", "command": check.join(" "), "argv": check, "destructive": false },
        { "action": "check_errors", "command": errors.join(" "), "argv": errors, "destructive": false },
        { "action": "backup_create", "command": backup.join(" "), "argv": backup, "destructive": false }] })
    svc.summary = reduced.summary
    svc.targets = reduced.targets
    svc.commands = reduced.commands
    keyClick("5")
    compare(view.view, "issues")
    var issues = content()
    // Nothing needs fixing, and the suggestions stay listed under it.
    var state = findChild(issues, "viewState")
    compare(state.viewState.state, "empty")
    compare(state.viewState.sentence, "Nothing needs fixing.")
    compare(json(issues.rows.map(function(r) { return findChild(row("issueRow", r.index), "headline").text })), json([
      "2 addons on Retail were installed by hand or by another addon manager.", "Not checked for updates lately.",
      "Lua errors changed since they were last read.", "Retail has no recent backup of its settings."]))
    // Back up Retail: the template `b` runs.
    compare(findChild(row("issueRow", 3), "issueButton_fix").text, "Back up Retail")
    findChild(row("issueRow", 3), "issueButton_fix").clicked()
    compare(json(svc.runs[0]), json(["backup_target", { "target": "retail" }, "Back up Retail"]))
    // Not checked for updates lately: the check runs.
    keyClick("g")
    keyClick("j")
    keyClick(Qt.Key_Return)
    compare(svc.checks, 1)
    // Read Lua errors: the Errors view, read again.
    keyClick("j")
    keyClick(Qt.Key_Return)
    compare(view.view, "errors")
    compare(json(svc.readAgains), json(["errors"]))
    // Take over Retail's addons…: the take-over flow (1n2p.32), previewed through its template.
    keyClick("5")
    compare(findChild(row("issueRow", 0), "issueButton_fix").text, "Take over Retail's addons")
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[svc.runs.length - 1]), json(["adopt_target", { "target": "retail" }, "Take over the addons on Retail"]))
    compare(view.view, "issues")
    compare(svc.cliRuns.length, 0, "every one ran through the panel's own way")
    // Narrowed to Classic Era: none of these is for it, and the machine-wide ones go.
    view.setFilter("era")
    keyClick("5")
    compare(content().rows.length, 0)
  }

  // Errors (1n2p.27): per client, a card where nothing records (its install previewed
  // as any change), each addon's errors in words, the first error's message strict.
  function test_errors_lists_each_clients_addons_in_words_and_a_card_where_nothing_records() {
    errorsReady(false)
    var errors = content()
    compare(json(errors.rows.map(function(r) { return [r.index, r.addon, r.band] })), json([[0, "Foo", "urgent"], [1, "Bar", "urgent"]]))
    // era: no BugGrabber, a card whose button installs it.
    var card = findChild(findChild(errors, "errorSection_era"), "captureCard")
    verify(card.visible)
    // (These clients carry no player name: their ids.)
    compare(card.title, "Lua errors aren't recorded on era: install BugGrabber to record them.")
    findChild(card, "noticeButton_0").clicked()
    compare(json(svc.cliRuns[0]), json([["omaddons", "install", "buggrabber", "-t", "era"], "Install BugGrabber"]))
    // Retail's rows: who, how often, how many new; the message strict; received a count.
    var foo = findChild(row("errorRow", 0), "addonRow")
    compare(foo.meta, "probably caused by it · 4 times · 2 new")
    compare(json(foo.chips.map(function(c) { return c.text })), json(["update available (may fix it)"]))
    compare(findChild(row("errorRow", 0), "message").text, "attempt to index a nil value (field 'x')")
    // The message starts under the row's title (omad-8c50i.47), with no bug mark before it.
    waitForRendering(errors)
    var errorEntry = row("errorRow", 0)
    var errorRow = findChild(errorEntry, "addonRow")
    compare(findChild(errorEntry, "message").mapToItem(errorEntry, 0, 0).x, findChild(errorRow, "title").mapToItem(errorEntry, 0, 0).x)
    compare(findChild(errorRow, "glyph"), null)
    var texts = []
    var collect = function(item) {
      for (var i = 0; i < item.children.length; i++) {
        var c = item.children[i]
        if (typeof c.text === "string" && c.text !== "") texts.push(c.text)
        collect(c)
      }
    }
    collect(errors)
    verify(texts.indexOf("1 error sent by other players (not counted)") >= 0, json(texts))
    // No raw detail, and no account name, anywhere in the view.
    for (var t = 0; t < texts.length; t++) verify(texts[t].indexOf("FakeChar") < 0 && texts[t].indexOf("account") < 0, texts[t])
  }

  // A missing client's two remediations (1n2p.43): forgetting it is a button; the purge,
  // which deletes backups and undo snapshots no undo brings back, is text with what it
  // deletes, copied with `y`, never run by Enter.
  // A missing client's scope (§2.2): every view shows one card, with Rescan clients and
  // Forget through the plain `targets rm` its own problem offers, and none says it is
  // empty or up to date.
  function test_a_missing_clients_scope_is_one_card_with_rescan_and_forget() {
    var forget = Model.cliAction("omaddons targets rm classic", ["omaddons", "targets", "rm", "classic"], true)
    svc.targets = svc.targets.concat([{ "id": "classic", "displayName": "Mists of Pandaria Classic", "missing": true,
      "running": false, "runningUnknown": false, "updates": null, "issues": [{ "id": "fm-x", "severity": "P2", "urgent": false,
        "title": "Mists of Pandaria Classic is no longer installed", "addon": null, "remediation": forget,
        "autoFixable": false, "explain": null, "forced": false }] }])
    findChild(view, "scope").choose("classic")
    compare(view.filter, "classic")
    for (var n = 1; n <= 6; n++) {
      keyClick(String(n))
      var card = findChild(content(), "stateNotice")
      verify(card !== null && card.visible, "a card on view " + n)
      compare(card.title, "Mists of Pandaria Classic isn't on this computer any more")
      compare(card.body, "Its folder is gone, or the game was uninstalled.")
      verify(!findChild(content(), "stateEmpty").visible, "no empty sentence on view " + n)
    }
    var notice = findChild(content(), "stateNotice")
    compare(findChild(notice, "noticeButton_0").text, "Rescan clients")
    findChild(notice, "noticeButton_0").clicked()
    compare(svc.rescans, 1)
    compare(findChild(notice, "noticeButton_1").text, "Forget Mists of Pandaria Classic")
    findChild(notice, "noticeButton_1").clicked()
    compare(json(svc.cliRuns[svc.cliRuns.length - 1]), json([["omaddons", "targets", "rm", "classic"], "Forget Mists of Pandaria Classic"]))
    // t leaves it for All, and the views read as before.
    keyClick("t")
    compare(view.filter, "")
    verify(findChild(content(), "stateNotice") === null || !findChild(content(), "stateNotice").visible)
  }

  function test_a_purge_is_text_to_copy_never_a_button() {
    var purge = ["omaddons", "targets", "rm", "classic", "--purge"]
    var forget = ["omaddons", "targets", "rm", "classic"]
    var reduced = Model.reduceStatus({ "ok": true, "schema_version": "1.1", "tool_version": "0.1.0", "command": "status",
      "exit_code": 0, "data": { "targets": [{ "id": "classic", "issues": [
        { "id": "fm-a", "severity": "P2", "title": "classic is no longer installed", "addon": null,
          "remediation": { "command": forget.join(" "), "argv": forget, "destructive": true } },
        { "id": "fm-b", "severity": "P3", "title": "classic's backups and undo snapshots remain", "addon": null,
          "remediation": { "command": purge.join(" "), "argv": purge, "destructive": true } }
      ] }] } })
    svc.targets = reduced.targets
    keyClick("5")
    compare(view.view, "issues")
    // The forget row: its named fix, nothing to copy; Enter runs it through the
    // classifier, which previews it first (targets rm is destructive).
    compare(findChild(row("issueRow", 0), "issueButton_fix").text, "Forget classic")
    compare(findChild(row("issueRow", 0), "issueButton_copy"), null)
    // The purge row: no fix, the command as text with what it deletes, and Copy command.
    var purgeRow = row("issueRow", 1)
    compare(findChild(purgeRow, "commandText").text, purge.join(" "))
    compare(findChild(purgeRow, "terminalNote").text, Model.IRREVERSIBLE_NOTE)
    compare(findChild(purgeRow, "issueButton_fix"), null)
    compare(findChild(purgeRow, "issueButton_copy").text, "Copy command")
    compare(findChild(purgeRow, "issueButton_copy").tooltipText, "Copy the command a row shows, to run in a terminal (y)")
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick(Qt.Key_Return)
    compare(svc.cliRuns.length, 0)
    keyClick("y")
    compare(json(svc.copies), json([purge.join(" ")]))
    compare(findChild(row("issueRow", 1), "issueButton_copy").text, "Copied")
    // The copy flash goes after a moment (UX-36).
    tryCompare(findChild(row("issueRow", 1), "issueButton_copy"), "text", "Copy command", 3000)
    // wl-copy missing (omad-phcg): the flash says nothing was copied, never "Copied".
    svc.copyOk = false
    keyClick("y")
    compare(svc.copies.length, 2)
    compare(findChild(row("issueRow", 1), "issueButton_copy").text, "Couldn't copy (wl-copy is missing)")
    tryCompare(findChild(row("issueRow", 1), "issueButton_copy"), "text", "Copy command", 3000)
    compare(svc.cliRuns.length, 0)
    keyClick("k")
    keyClick(Qt.Key_Return)
    compare(json(svc.cliRuns), json([[["omaddons", "targets", "rm", "classic"], "Forget classic"]]))
  }

  // A row's fix button runs what Enter on that row runs (RG-65): the CLI's own argv (a
  // Forget, a Suggested removal of orphans) through the classifier, from the view's own
  // row, never the Repeater's copy, whose argv is no array.
  function test_a_click_on_a_rows_cli_fix_runs_what_enter_runs() {
    var forget = ["omaddons", "targets", "rm", "classic"]
    var orphans = ["omaddons", "remove", "-t", "retail", "LibA", "LibB"]
    var reduced = Model.reduceStatus({ "ok": true, "schema_version": "1.1", "tool_version": "0.1.0", "command": "status",
      "exit_code": 0, "data": { "targets": [{ "id": "classic", "issues": [
        { "id": "fm-a", "severity": "P2", "title": "classic is no longer installed", "addon": null,
          "remediation": { "command": forget.join(" "), "argv": forget, "destructive": true } }] },
        { "id": "retail", "display_name": "Retail", "issues": [] }] },
      "commands": [{ "action": "remove_orphans", "command": orphans.join(" "), "argv": orphans, "destructive": true }] })
    svc.targets = reduced.targets
    svc.commands = reduced.commands
    keyClick("5")
    compare(view.view, "issues")
    compare(json(content().rows.map(function(r) { return [r.index, r.kind, r.fixLabel] })),
      json([[0, "problem", "Forget classic"], [1, "suggestion", "Remove LibA and LibB"]]))
    findChild(row("issueRow", 0), "issueButton_fix").clicked()
    compare(json(svc.cliRuns), json([[forget, "Forget classic"]]))
    findChild(row("issueRow", 1), "issueButton_fix").clicked()
    compare(json(svc.cliRuns), json([[forget, "Forget classic"], [orphans, "Remove LibA and LibB"]]))
    compare(view.cursor, 1, "the click put the cursor on its row")
    // Enter on the same rows runs the same.
    keyClick(Qt.Key_Return)
    keyClick("k")
    keyClick(Qt.Key_Return)
    compare(json(svc.cliRuns.slice(2)), json([[orphans, "Remove LibA and LibB"], [forget, "Forget classic"]]))
  }

  // ---- the doctor's repairs (G2): Enter previews a repair through its bound template,
  // a forced one is a terminal command with the doctor's explanation, and a command that
  // needs consent or deletes what repairs keep is text.

  readonly property string credentialFm: "fm-secrets-credential-file-mode"

  // `status`'s issues reduced as the service reduces them: these on retail, `machine` of
  // no client.
  function statusIssues(issues, machine) {
    return Model.reduceStatus({ "ok": true, "schema_version": "1.1", "tool_version": "0.1.0", "command": "status",
      "exit_code": 0, "data": { "targets": [{ "id": "retail", "issues": issues }], "issues": machine || [] } })
  }

  function credentialIssue() {
    return { "id": credentialFm, "severity": "P2", "title": "the GitHub token file is readable by other users", "addon": null,
      "remediation": { "command": "omaddons doctor fix --only " + credentialFm, "argv": ["omaddons", "doctor", "fix", "--only", credentialFm], "destructive": false },
      "auto_fixable": true,
      "explain": { "command": "omaddons doctor explain " + credentialFm, "argv": ["omaddons", "doctor", "explain", credentialFm] } }
  }

  function test_enter_on_an_auto_fixable_problem_previews_its_repair() {
    var reduced = statusIssues([credentialIssue()], [credentialIssue()])
    svc.targets = reduced.targets
    svc.machineIssues = reduced.issues
    keyClick("5")
    compare(view.view, "issues")
    // The machine's row first ("This computer"), then retail's: each previews its repair.
    compare(findChild(findChild(content(), "issuesSection_machine"), "issuesSection").title, "This computer")
    for (var i = 0; i < 2; i++) {
      var r = row("issueRow", i)
      compare(findChild(r, "issueButton_fix").text, "Repair", "row " + i)
      compare(findChild(r, "issueButton_fix").tooltipText, "", "row " + i)
      compare(findChild(r, "issueButton_explain").text, "Explain", "row " + i)
      verify(!findChild(r, "commandText").visible, "row " + i + ": the preview lists what a repair does")
      compare(findChild(r, "issueButton_copy"), null, "row " + i)
      verify(!findChild(r, "terminalNote").visible, "row " + i)
    }
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[0]), json(["doctor_fix", { "fm": credentialFm }, "Repair: the GitHub token file is readable by other users"]))
    compare(json(words(svc.runs[0])), json(["doctor", "fix", "--only=" + credentialFm]))
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[1]), json(["doctor_fix_target", { "target": "retail", "fm": credentialFm }, "Repair: the GitHub token file is readable by other users"]))
    compare(json(words(svc.runs[1])), json(["doctor", "fix", "-t", "retail", "--only=" + credentialFm]))
    compare(svc.cliRuns.length, 0, "the remediation argv the CLI printed is never run")
    compare(svc.explains.length, 0)
    // The button runs the same.
    findChild(row("issueRow", 0), "issueButton_fix").clicked()
    compare(json(svc.runs[2]), json(svc.runs[0]))
    // A change in progress: no repair starts, and the button says so.
    svc.action = { "label": "Update all", "current": 0, "total": 0, "message": "" }
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, 3, "no repair while a change runs")
    verify(!findChild(row("issueRow", 0), "issueButton_fix").enabled)
    verify(findChild(row("issueRow", 0), "issueButton_explain").enabled, "reading why is no change")
  }

  function test_a_set_aside_row_has_no_fix_and_enter_shows_why() {
    var fm = "fm-concurrency_primitives-journal-too-new"
    var forced = ["omaddons", "doctor", "fix", "--only", fm, "-t", "retail", "--force", "--yes"]
    var explain = ["omaddons", "doctor", "explain", fm, "-t", "retail"]
    svc.targets = statusIssues([{ "id": fm, "severity": "P0", "title": "An interrupted change was started by a newer omaddons", "addon": null,
      "remediation": { "command": forced.join(" "), "argv": forced, "destructive": true }, "auto_fixable": false,
      "explain": { "command": explain.join(" "), "argv": explain } }]).targets
    keyClick("5")
    var key = "p/retail/" + fm + "/"
    var r = row("issueRow", 0)
    compare(findChild(r, "severity").text, "Broken")
    compare(findChild(r, "terminalNote").text, "This needs your go-ahead, which the panel never gives: read the explanation, then run it in a terminal.")
    verify(findChild(r, "commandText").visible)
    compare(findChild(r, "commandText").text, forced.join(" "), "the exact remediation, --force --yes included")
    compare(findChild(r, "issueButton_fix"), null, "a forced repair is never a button")
    compare(json(content().rows[0].buttons.map(function(b) { return b.text })), json(["Explain", "Copy command"]))
    // Enter, with nothing to run, opens the problem's page, which reads its explanation.
    keyClick(Qt.Key_Return)
    compare(view.pages.length, 1)
    compare(view.backText(), "Issues")
    var page = findChild(view, "page").item
    compare(findChild(page, "pageSeverity").text, "Broken")
    compare(findChild(page, "pageTitle").text, "An interrupted change was started by a newer omaddons")
    compare(findChild(page, "pageClient").text, "retail")
    compare(findChild(page, "pageCommand").text, forced.join(" "))
    compare(findChild(page, "pageButton_fix"), null)
    // The label is its words, the key its tooltip's (omad-vqkd).
    compare(findChild(page, "pageButton_copy").text, "Copy command")
    compare(findChild(page, "pageButton_copy").tooltipText, "Copy command (y)")
    compare(json(svc.explains), json([[key, explain]]))
    compare(svc.runs.length, 0, "no repair from a forced row")
    compare(svc.cliRuns.length, 0)
    verify(findChild(page, "explanationReading").visible, "Reading… until the explanation answers")
    // An answer for another row is not shown here.
    svc.explanation = { "selection": { "key": "p/era/x/" }, "lines": ["elsewhere"], "failed": "" }
    compare(findChild(page, "explanationLines").count, 0)
    var lines = ["An interrupted change was started by a newer omaddons", "Its repair needs your deliberate consent: read this, then run the command below in a terminal",
      "  In a terminal: " + forced.join(" ")]
    svc.explanation = { "selection": { "key": key }, "lines": lines, "failed": "" }
    compare(findChild(page, "explanationLines").count, 3)
    compare(findChild(page, "explanationLines").itemAt(2).text, lines[2])
    verify(!findChild(page, "explanationReading").visible)
    // `y` copies the terminal command, from the page.
    keyClick("y")
    compare(json(svc.copies), json([forced.join(" ")]))
    compare(findChild(page, "pageButton_copy").text, "Copied")
    // wl-copy missing (omad-phcg): the page's button says so instead.
    svc.copyOk = false
    keyClick("y")
    compare(svc.copies.length, 2)
    compare(findChild(page, "pageButton_copy").text, "Couldn't copy (wl-copy is missing)")
    // Enter on the page runs nothing: there is no fix to run here.
    keyClick(Qt.Key_Return)
    compare(svc.runs.length + svc.cliRuns.length, 0)
    // Esc goes back, and drops the explanation.
    keyClick(Qt.Key_Escape)
    compare(view.pages.length, 0)
    compare(svc.explainClears, 1)
    // `e` opens it again; a failed read says so.
    keyClick("e")
    compare(view.pages.length, 1)
    page = findChild(view, "page").item
    compare(svc.explains.length, 2)
    svc.explanation = { "selection": { "key": key }, "lines": null, "failed": "omaddons doctor explain: timeout" }
    compare(findChild(page, "explanationFailed").text, "Couldn't read the explanation: omaddons doctor explain: timeout")
    verify(findChild(page, "explanationFailed").visible)
    verify(!findChild(page, "explanationReading").visible)
    // The row's Explain button opens it too, after back.
    keyClick(Qt.Key_Escape)
    findChild(row("issueRow", 0), "issueButton_explain").clicked()
    compare(view.pages.length, 1)
    compare(svc.runs.length, 0)
    compare(svc.cliRuns.length, 0)
  }

  // A repair from a problem's page is the row's own: previewed through its bound
  // template, by the Issues view; once status no longer reports it, the page says so.
  function test_a_problems_page_repairs_through_its_row_and_says_when_it_is_gone() {
    var reduced = statusIssues([credentialIssue()], [])
    svc.summary = Model.reduceStatus({ "ok": true, "schema_version": "1.1", "tool_version": "0.1.0", "command": "status", "exit_code": 0,
      "data": { "summary": { "state": "idle", "targets": 1, "running": [], "updates": { "available": 0, "targets": [] },
        "issues": { "p0": 0, "p1": 0, "p2": 1, "p3": 0 }, "errors": { "new": 0, "targets": [] }, "check_due": false, "widget_outdated": false },
        "targets": [] } }).summary
    svc.targets = reduced.targets
    keyClick("5")
    keyClick("e")
    compare(view.pages.length, 1)
    var page = findChild(view, "page").item
    verify(!findChild(view, "pageWeb").visible, "no Web page on a problem page (omad-8c50i.51)")
    compare(findChild(page, "pageButton_fix").text, "Repair")
    compare(findChild(page, "pageButton_fix").tooltipText, "")
    keyClick(Qt.Key_Return)
    compare(json(svc.runs), json([["doctor_fix_target", { "target": "retail", "fm": credentialFm }, "Repair: the GitHub token file is readable by other users"]]))
    verify(!findChild(page, "pageGone").visible)
    // The repair landed: status reports it no more.
    svc.targets = statusIssues([], []).targets
    verify(findChild(page, "pageGone").visible)
    compare(findChild(page, "pageGone").text, "omaddons no longer reports this problem.")
    verify(!findChild(page, "pageButtons").visible)
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, 1, "nothing more to run")
  }

  function test_a_doctor_gc_or_forced_remediation_is_text() {
    var gc = ["omaddons", "doctor", "gc", "--before", "30d", "--dry-run"]
    var forced = ["omaddons", "install", "Foo", "-t", "retail", "--force"]
    svc.targets = statusIssues([
      { "id": "fm-a", "severity": "P2", "title": "doctor runs take space", "addon": null,
        "remediation": { "command": gc.join(" "), "argv": gc, "destructive": true } },
      { "id": "fm-b", "severity": "P3", "title": "Foo's folder belongs to another addon", "addon": "Foo",
        "remediation": { "command": forced.join(" "), "argv": forced, "destructive": false } }
    ]).targets
    keyClick("5")
    var commands = [gc, forced]
    for (var i = 0; i < 2; i++) {
      var r = row("issueRow", i)
      verify(findChild(r, "commandText").visible, "row " + i)
      compare(findChild(r, "commandText").text, commands[i].join(" "))
      compare(findChild(r, "issueButton_fix"), null, "row " + i)
      compare(findChild(r, "issueButton_copy").text, "Copy command", "row " + i)
      // Enter on this row: the first j highlights row 0, the next moves to row 1.
      keyClick("j")
      compare(view.cursor, i)
      keyClick(Qt.Key_Return)
      compare(view.pages.length, 0, "row " + i + ": no explanation to open")
    }
    // Each says why it is no button: the panel never runs doctor gc, nor gives consent.
    compare(findChild(row("issueRow", 0), "terminalNote").text, "The panel never runs this one: run it in a terminal.")
    compare(findChild(row("issueRow", 1), "terminalNote").text, "This needs your go-ahead, which the panel never gives: run it in a terminal.")
    compare(svc.runs.length, 0)
    compare(svc.cliRuns.length, 0)
    compare(svc.explains.length, 0)
  }

  // Enter opens the addon's error page; `u` updates it from the view or the page; `y`
  // copies a report that holds no raw detail (1n2p.27).
  // RG-61: errors with links of each grade and state, and each first_seen basis, as the
  // binary writes them; only a `current` `high` or `medium` link carries commands.
  function linkedEnvelope() {
    var rollback = ["omaddons", "skip", "Foo", "--back", "--tx", "01M8Q2VA00000000000000000A", "-t", "retail"]
    // After the ways back, Not this update (RG-80): the widest set a link carries.
    var update = ["omaddons", "update", "Foo", "-t", "retail"]
    var reject = ["omaddons", "errors", "reject", "e:87db00f6ab6136f1", "--tx", "01M8Q2VA00000000000000000A", "-t", "retail"]
    var link = function(confidence, state, commands, unknowns) {
      return { "tx": "01M8Q2VA00000000000000000A", "run": null, "kind": "update", "at": "2026-11-13T16:02:00Z", "actor": "agent",
        "relation": "own", "confidence": confidence, "state": state, "algorithm": 1, "judged_at": "2026-11-13T20:14:00Z",
        "changed": [{ "addon": "Foo", "change": "updated", "from_version": "12.1.21", "to_version": "12.1.22",
          "from_release": null, "to_release": null, "still_installed": true }],
        "evidence": { "gap_s": 60, "exact": false, "same_session": false, "clean_sessions": confidence === "medium" ? 3 : 0,
          "client_update": null, "other_changes": 0, "unknowns": unknowns },
        "commands": commands }
    }
    var seen = function(basis, reason) {
      return { "at": "2026-11-13T20:14:00Z", "basis": basis, "reason": reason, "observed_at": "2026-11-13T21:00:00Z",
        "onset_after_at": null, "onset_by_at": "2026-11-13T20:14:00Z", "related_fingerprint": basis === "related" ? "e:Foo/a.lua:1" : null }
    }
    var error = function(location, firstSeen, afterChange) {
      return { "fingerprint": "e:" + location, "database": "db-1", "origin": "local", "message_kind": "lua_runtime",
        "message": "attempt to call a nil value", "message_chars": null, "location": location,
        "attribution": { "method": "first_addon_frame", "confidence": "high" }, "type": "error", "count": 7, "sessions": 1,
        "new": true, "stack": [], "first_seen": firstSeen, "after_change": afterChange, "judgment": null }
    }
    var command = function(action, argv) {
      return { "action": action, "command": argv.join(" "), "argv": argv, "destructive": action === "rollback" }
    }
    var go = [command("rollback", rollback)]
    var all = [command("rollback", rollback), command("update", update), command("reject_link", reject)]
    return { "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": "errors", "exit_code": 0,
      "partial": false, "warnings": [], "commands": go,
      "data": { "targets": [
        { "target": { "id": "retail" }, "capture": "buggrabber", "coverage": "complete", "files": { "partial": 0 },
          "databases": [{ "id": "db-1", "state": "complete" }], "summary": { "new": 6, "received": 0 },
          "dismiss": { "precondition": "pc1:" + "2".repeat(64) },
          "addons": [
            { "addon": "Foo", "managed": true, "kind": "addon", "version": "12.1.22", "latest": { "version": "12.1.22", "status": "current" },
              "count": 42, "new": 6, "after_change": { "tx": "01M8Q2VA00000000000000000A", "kind": "update", "at": "2026-11-13T16:02:00Z",
                "addon": "Foo", "relation": "own", "confidence": "high" },
              "errors": [
                error("Foo/core.lua:1", seen("observed", null), link("high", "current", go, [])),
                error("Foo/core.lua:2", seen("observed", null), link("medium", "current", all, ["running"])),
                error("Foo/core.lua:3", seen("observed", null), link("low", "current", [], [])),
                error("Foo/core.lua:4", seen("observed", null), link("high", "database_replaced", [], [])),
                error("Foo/core.lua:5", seen("baseline", "first_read"), null),
                error("Foo/core.lua:6", seen("related", null), null),
                error("Foo/core.lua:7", seen("unknown", "absence_unproven"), null),
                error("Foo/core.lua:8", seen("observed", null), link("high", "rejected", [], []))
              ] }
          ] }
      ] } }
  }

  function test_the_error_page_shows_what_changed_before_and_runs_its_way_back_540() { errorPageWayBack(540) }
  function test_the_error_page_shows_what_changed_before_and_runs_its_way_back_400() { errorPageWayBack(400) }

  function errorPageWayBack(width) {
    view.width = width
    issuesReady(false)
    svc.errors = Model.reduceErrors(linkedEnvelope())
    keyClick("4")
    compare(view.view, "errors")
    verify(texts(content()).indexOf("after update") !== -1, "the row's tag")
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    var errors = findChild(page, "errors")
    var section = function(i) { return findChild(errors.itemAt(i), "change") }
    var buttons = function(i) { return findChild(section(i), "changeButtons") }
    // high: the change, its word, and Go back.
    verify(section(0).visible)
    compare(findChild(section(0), "changeHeading").text, "What changed before this")
    compare(findChild(section(0), "changeLine").text, "Foo 12.1.21 → 12.1.22")
    compare(findChild(section(0), "changeWord").text, "likely")
    compare(buttons(0).count, 1)
    compare(buttons(0).itemAt(0).text, "Go back")
    // medium: its word, the unknown, and its buttons, the last that it wasn't this.
    compare(findChild(section(1), "changeWord").text, "possible")
    verify(texts(section(1)).indexOf("omaddons couldn't tell whether the game was running during that change") !== -1)
    compare([0, 1, 2].map(function(i) { return buttons(1).itemAt(i).text }), ["Go back", "Update", "Not this update"])
    compare(buttons(1).count, 3)
    // low: the word, never a button; a link that no longer stands: a sentence, no button.
    compare(findChild(section(2), "changeWord").text, "weak")
    compare(buttons(2).count, 0)
    verify(findChild(section(3), "changeState").text.indexOf("this file has been replaced since") !== -1)
    compare(buttons(3).count, 0)
    // One the player rejected: what came before it all the same, and no button.
    compare(findChild(section(7), "changeLine").text, "Foo 12.1.21 → 12.1.22")
    compare(findChild(section(7), "changeState").text, "You said this isn't the cause")
    compare(buttons(7).count, 0)
    // Each basis in words.
    compare(findChild(errors.itemAt(0), "errorFirstSeen").text.indexOf("Appeared by"), 0)
    compare(findChild(errors.itemAt(4), "errorFirstSeen").text, "Already there when omaddons first read this file; its age is unknown")
    compare(findChild(errors.itemAt(5), "errorFirstSeen").text.indexOf("Like an error known since"), 0)
    compare(findChild(errors.itemAt(6), "errorFirstSeen").text, "This file could not be read completely, so omaddons can't tell when this began")
    verify(!section(4).visible, "no link, no section")
    // The section fits the page at this width: every button inside it.
    for (var b = 0; b < 2; b++) {
      for (var k = 0; k < buttons(b).count; k++) {
        var button = buttons(b).itemAt(k)
        var at = button.mapToItem(page, 0, 0)
        verify(at.x >= 0 && at.x + button.width <= page.width + 0.5, width + " px: button " + b + "." + k + " inside the page")
      }
    }
    // Enter runs the first way back, as the envelope gave it, through the CLI-argv path.
    keyClick(Qt.Key_Return)
    compare(svc.cliRuns.length, 1)
    compare(json(svc.cliRuns[0][0]), json(["omaddons", "skip", "Foo", "--back", "--tx", "01M8Q2VA00000000000000000A", "-t", "retail"]))
    compare(svc.cliRuns[0][1], "Go back")
    // The mouse: the same button, clicked where it is once the page is laid out. Before
    // the window's polish its sections sit higher than they will, and a click sent
    // there lands where the button no longer is by the time it arrives.
    verify(waitForPolish(testCase.Window.window), "the page is laid out")
    mouseClick(buttons(1).itemAt(0))
    compare(svc.cliRuns.length, 2)
    // Not this update (RG-80): its own argv, and its words as it runs.
    mouseClick(buttons(1).itemAt(2))
    compare(svc.cliRuns.length, 3)
    compare(json(svc.cliRuns[2][0]),
      json(["omaddons", "errors", "reject", "e:87db00f6ab6136f1", "--tx", "01M8Q2VA00000000000000000A", "-t", "retail"]))
    compare(svc.cliRuns[2][1], "Unlinking that change")
  }

  function test_enter_opens_the_error_page_and_u_and_y_act_from_view_and_page() {
    errorsReady(false)
    // `u` on Foo (an update waits): the update, with what Addons shows of Foo.
    keyClick("j")
    keyClick("k")
    compare(view.cursor, 0)
    keyClick("u")
    compare(json(svc.runs[0]), json(["update_addon", { "target": "retail", "addon": "Foo" }, "Update Foo",
      [shownRow("k-retail", "retail", "Foo", "v1", "v1")]]))
    // `y`: the report, strict text only, and the flash says what was copied.
    keyClick("y")
    compare(svc.copies.length, 1)
    var report = svc.copies[0]
    verify(report.indexOf("Foo v1 on retail") === 0, report)
    verify(report.indexOf("attempt to index a nil value (field 'x')") > 0, report)
    verify(report.indexOf("a message from the addon (25 characters)") > 0, report)
    // The flash is the corner toast's (omad-92d5), never a line atop the list.
    compare(findChild(content(), "copyFlash"), null)
    var toast = findChild(view, "toast")
    compare(findChild(view, "toastLine").text, "Copied the report on Foo")
    verify(toast.showing)
    // wl-copy missing (omad-phcg): the flash says nothing was copied, then goes.
    svc.copyOk = false
    keyClick("y")
    compare(svc.copies.length, 2)
    compare(findChild(view, "toastLine").text, "Couldn't copy (wl-copy is missing)")
    verify(findChild(toast, "alertGlyph").visible)
    tryVerify(function() { return !toast.showing }, Model.NOTE_HOLD_MS + 1500, "the flash goes")
    svc.copyOk = true
    // Bar (no update waits): `u` does nothing.
    keyClick("j")
    keyClick("u")
    compare(svc.runs.length, 1)
    // Enter on Foo: its page, every error with its stack, the addon's own frames bold.
    keyClick("k")
    keyClick(Qt.Key_Return)
    compare(view.pages.length, 1)
    compare(findChild(view, "backButton").text, "Errors")
    // An error page offers no Web page at the back row's end (omad-8c50i.51).
    verify(!findChild(view, "pageWeb").visible, "no Web page on an error page")
    var page = findChild(view, "page").item
    compare(findChild(page, "pageTitle").text, "Foo")
    compare(findChild(page, "errors").count, 2)
    var first = findChild(page, "errors").itemAt(0)
    compare(findChild(first, "errorMessage").text, "attempt to index a nil value (field 'x')")
    compare(findChild(first, "errorMeta").text, "Foo/core.lua:12 · 2 times · new")
    var frame = findChild(first, "stack").itemAt(0)
    compare([frame.text, frame.font.bold], ["Foo/core.lua:12: in function 'Refresh'", true])
    compare(findChild(findChild(page, "errors").itemAt(1), "errorMessage").text, "a message from the addon (25 characters)")
    // The page's keys: `u` updates, `y` copies, `r` the restore chooser.
    keyClick("u")
    compare(json(svc.runs[1].slice(0, 3)), json(["update_addon", { "target": "retail", "addon": "Foo" }, "Update Foo"]))
    keyClick("y")
    compare(svc.copies.length, 3)
    compare(findChild(page, "copyFlash"), null)
    compare(findChild(view, "toastLine").text, "Copied the report on Foo")
    verify(toast.showing)
    // wl-copy missing (omad-phcg): the flash says so instead.
    svc.copyOk = false
    keyClick("y")
    compare(svc.copies.length, 4)
    compare(findChild(view, "toastLine").text, "Couldn't copy (wl-copy is missing)")
    // Esc goes back to the view.
    keyClick(Qt.Key_Escape)
    compare(view.pages.length, 0)
  }

  // omad-8c50i.74: Restore its settings only where there is something to restore, over
  // the restore scene's real reads (WeakAuras backed up and saved, !BugGrabber neither;
  // errors of WeakAuras, Foo, a folder the backup holds, Bar, one no backup holds, and
  // the game's own code), and `r` saying why everywhere else.
  function test_restore_is_offered_only_where_there_are_settings() {
    var names = function(r) { return r.actions.map(function(a) { return a.name }) }
    var restores = function(r) { return names(r).indexOf("restore") >= 0 }
    svc.targets = Model.reduceStatus(JSON.parse(Fixtures.text("restore-status")), Date.now()).targets
    svc.lists = Model.reduceList(JSON.parse(Fixtures.text("list-restore")))
    svc.errors = Model.reduceErrors(JSON.parse(Fixtures.text("errors-restore")))
    // Addons: WeakAuras' row has the button, !BugGrabber's none.
    keyClick("2")
    var bug = findChild(row("installedRow", 0), "addonRow")
    var wa = findChild(row("installedRow", 1), "addonRow")
    compare(json([[bug.title, names(bug)], [wa.title, names(wa)]]),
      json([["!BugGrabber", ["pin", "remove"]], ["WeakAuras", ["pin", "restore", "remove"]]]))
    // Each addon's page: its client line as its row; `r` on !BugGrabber's says why. The
    // cursored row shows its buttons: the restore one on WeakAuras' only.
    var lines = []
    for (var i = 0; i < 2; i++) {
      keyClick("j")
      compare(view.cursor, i)
      compare(findChild(i === 0 ? bug : wa, "action_restore") !== null, i === 1, "the restore button")
      verify(findChild(i === 0 ? bug : wa, "action_remove") !== null, "the remove button")
      keyClick(Qt.Key_Return)
      var page = findChild(view, "page").item
      lines.push([page.name, restores(page.rows[0])])
      if (i === 0) {
        keyClick("j")
        keyClick("r")
        verify(!findChild(view, "chooser").opened)
        compare(view.keyNote, "!BugGrabber has no saved settings yet.")
      }
      keyClick(Qt.Key_Escape)
      compare(view.cursor, i)
    }
    compare(json(lines), json([["!BugGrabber", false], ["WeakAuras", true]]))
    // Errors: WeakAuras and Foo offer it, Bar and the game's own code don't; each error's
    // page shows its Restore button only where its row offers it.
    keyClick("4")
    var rows = content().rows
    var seen = []
    // Another view keeps the cursor showing, on its first row.
    verify(view.cursorActive)
    for (var e = 0; e < rows.length; e++) {
      var addonRow = findChild(row("errorRow", e), "addonRow")
      if (e > 0) keyClick("j")
      compare(view.cursor, e)
      keyClick(Qt.Key_Return)
      var errorPage = findChild(view, "page").item
      seen.push([rows[e].addon, restores(addonRow), findChild(errorPage, "pageRestore").visible])
      if (rows[e].addon === "Blizzard") {
        keyClick("r")
        verify(!findChild(view, "chooser").opened)
        compare(view.keyNote, "This error is from the game's own code, so there are no addon settings to restore.")
      }
      keyClick(Qt.Key_Escape)
    }
    seen.sort(function(a, b) { return a[0] < b[0] ? -1 : 1 })
    compare(json(seen), json([["Bar", false, false], ["Blizzard", false, false], ["Foo", true, true], ["WeakAuras", true, true]]))
    compare(svc.runs.length, 0)
  }

  // Raw details only behind their labelled button on the page, read for that addon only.
  function test_raw_details_are_on_the_page_behind_their_label_and_for_that_addon_only() {
    errorsReady(false)
    keyClick("j")
    keyClick("k")
    compare(view.cursor, 0)
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    var button = findChild(page, "rawButton")
    compare(button.text, "Show raw details")
    verify(!findChild(page, "raw").visible)
    button.clicked()
    compare(json(svc.rawReads), json([["retail", "Foo"]]))
    verify(findChild(page, "raw").visible)
    compare(findChild(page, "rawLabel").text, "Raw details may contain other players' names and your own code.")
    var raw = function(addon) {
      var env = errorsEnvelope(false)
      env.data.raw_details = true
      env.data.targets[1].addons[0].errors[1].raw = { "message": "[Foo/boss.lua]:3: FakeChar pulled", "stack": [], "locals": null, "chunks": [] }
      return { "selection": { "target": "retail", "addon": addon }, "data": Model.reduceErrors(env) }
    }
    var state = findChild(page, "rawState")
    compare([state.visible, state.text], [true, "Reading the raw details…"])
    // A read that failed says so, never "Reading…" for good (omad-xyip6.13).
    svc.rawErrors = { "selection": { "target": "retail", "addon": "Foo" }, "data": null, "failed": "Raw details: timeout" }
    compare([state.visible, state.text], [true, "Couldn't read the raw details."])
    svc.rawErrors = null
    svc.rawErrors = raw("Bar")
    compare(findChild(page, "rawLines").count, 0, "a late read for another addon is not shown")
    svc.rawErrors = raw("Foo")
    compare(findChild(page, "rawLines").count, 1)
    compare(findChild(page, "rawLines").itemAt(0).text, "[Foo/boss.lua]:3: FakeChar pulled")
    // The report never holds them, raw view open or not.
    keyClick("y")
    verify(svc.copies[0].indexOf("FakeChar") < 0, svc.copies[0])
    compare(button.text, "Hide raw details")
    button.clicked()
    compare(svc.rawClears, 1)
    verify(!findChild(page, "raw").visible)
  }

  function test_d_dismisses_what_the_panel_showed_and_a_stale_one_says_so() {
    errorsReady(false)
    verify(findChild(content(), "dismiss").visible)
    keyClick("d")
    compare(json(svc.dismissals[0]), json([{ "target": "retail", "token": "pc1:" + "2".repeat(64) }]))
    // era has nothing new to dismiss.
    keyClick("t")
    compare(view.filter, "era")
    verify(!findChild(content(), "dismiss").visible)
    keyClick("d")
    compare(json(svc.dismissals[1]), json([]))
    svc.lastError = { "message": "New errors arrived; review them", "code": "plan_stale", "fixes": [], "fixText": "" }
    compare(findChild(view, "errorMessage").text, "New errors arrived; review them")
  }

  function test_an_incomplete_read_says_so() {
    errorsReady(true)
    var texts = []
    var lines = findChild(content(), "sections")
    verify(lines !== null)
    var all = function(item) {
      for (var i = 0; i < item.children.length; i++) {
        if (typeof item.children[i].text === "string") texts.push(item.children[i].text)
        all(item.children[i])
      }
    }
    all(content())
    verify(texts.indexOf("Some errors couldn't be read: the game was writing.") >= 0, json(texts))
  }

  // ------------------------------------------------------------- Search

  function searchReady(hints) {
    keyClick("3")
    compare(view.view, "search")
    var field = findChild(content(), "searchField")
    keyClick("s")
    tryVerify(function() { return field.activeFocus })
    verify(findChild(view, "keyCatcher").blocked)
    keyClick("u")
    compare(svc.runs.length, 0, "typing is not a command")
    field.text = "damage meter"
    keyClick(Qt.Key_Return)
    compare(json(svc.searches[svc.searches.length - 1]), json(["damage meter", view.filter]))
    tryVerify(function() { return !field.activeFocus })
    svc.search = { "selection": { "query": "damage meter", "target": view.filter }, "skipped": [], "query": "damage meter",
      "rows": [{ "name": "Details!", "ref": "wowi:23056", "source": "wowi", "downloads": 515870, "stars": null, "hints": hints, "compat": "" }] }
  }

  // The meta line of a Search row's AddonRow.
  function searchMeta(index) {
    return findChild(findChild(row("searchRow", index), "addonRow"), "meta").text
  }

  function test_search_installs_into_the_filtered_client_when_its_hint_allows() {
    keyClick("t")
    keyClick("t")
    compare(view.filter, "retail")
    searchReady({ "retail": "likely", "era": "no" })
    // The scope's client's verdict, in words, first (1n2p.25).
    compare(searchMeta(0), "Probably works on Retail · WoWInterface · 515.9k downloads")
    keyClick("i")
    compare(json(svc.runs[0]), json(["install", { "target": "retail", "ref": "wowi:23056" }, "Install Details!", []]))
    // The row's name for its failure's words, never its ref's (omad-8c50i.85).
    compare(svc.runAddons[svc.runAddons.length - 1], "Details!")
    // A result for another filter is not this view's; the shown query is searched again
    // for the new scope once the pause ends.
    var before = svc.searches.length
    keyClick("t")
    compare(findChild(content(), "searchRow_0"), null)
    compare(svc.searches.length, before, "not before the pause")
    tryVerify(function() { return svc.searches.length === before + 1 })
    compare(json(svc.searches[before]), json(["damage meter", view.filter]))
  }

  // A scope changed while the search for another one runs: the shown query is searched
  // for the new scope after the pause (the service stops the older search), never left
  // "Searching…" with nothing running. Stepping through clients still searches once.
  function test_a_scope_changed_while_a_search_runs_searches_the_new_scope() {
    keyClick("3")
    var field = findChild(content(), "searchField")
    keyClick("s")
    tryVerify(function() { return field.activeFocus })
    field.text = "damage meter"
    keyClick(Qt.Key_Return)
    tryVerify(function() { return !field.activeFocus })
    compare(json(svc.searches), json([["damage meter", ""]]))
    svc.reading = ["search"]
    keyClick("t")
    keyClick("t")
    compare(view.filter, "retail")
    compare(svc.searches.length, 1, "not before the pause")
    // The search for All answers.
    svc.reading = []
    svc.search = { "selection": { "query": "damage meter", "target": "" }, "skipped": [], "query": "damage meter",
      "rows": [{ "name": "Details!", "ref": "wowi:23056", "source": "wowi", "downloads": 515870, "stars": null, "hints": {}, "compat": "" }] }
    tryVerify(function() { return svc.searches.length === 2 })
    compare(json(svc.searches), json([["damage meter", ""], ["damage meter", "retail"]]))
    // While the new scope's runs, the same query on it is no new search.
    svc.reading = ["search"]
    wait(Model.SEARCH_DEBOUNCE_MS + 150)
    keyClick("s")
    tryVerify(function() { return field.activeFocus })
    keyClick(Qt.Key_Return)
    compare(svc.searches.length, 2)
  }

  // The view shows no release for a search result, so the install's preview always asks.
  function test_search_install_passes_nothing_shown() {
    keyClick("t")
    keyClick("t")
    searchReady({ "retail": "yes", "era": "no" })
    keyClick("i")
    compare(svc.runs.length, 1)
    compare(json(svc.runs[0][3]), json([]), "nothing shown")
  }

  // Enter on a result opens its page (1n2p.23), read by its ref: whether it loads on
  // each client, and Install here where it likely does.
  function test_enter_on_a_result_opens_its_page() {
    searchReady({ "retail": "likely", "era": "no" })
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, 0, "Enter installs nothing")
    compare(view.pages.length, 1)
    var page = findChild(view, "page").item
    compare([page.name, page.ref], ["Details!", "wowi:23056"])
    compare(json(svc.infoReads), json(["wowi:23056"]))
    compare(findChild(page, "pageState").text, "Reading about it…")
    // The read answers: retail likely, era not.
    svc.addonInfo = { "selection": { "ref": "wowi:23056" }, "failed": "", "data": { "name": "Details!", "ref": "wowi:23056",
      "about": { "summary": "A damage meter", "author": "Tercio", "updatedAt": "", "homepage": "https://www.wowinterface.com/downloads/info23056",
        "stars": null, "downloads": 515870 }, "aboutWhy": "", "latest": { "version": "1.0", "compat": { "retail": "likely", "era": "unlikely" } },
      "installed": [], "changelog": null, "changelogWhy": "not_supported" } }
    compare(findChild(page, "pageSummary").text, "A damage meter")
    // What's new says why it has no notes, with no link (omad-8c50i.52).
    var none = findChild(page, "notesNone")
    compare([none.visible, none.text], [true, "Its source has no release notes."])
    compare(findChild(page, "notesLink"), null, "no release page link on a page (omad-8c50i.89)")
    // Under the name, where it comes from and who made it, then what it is (omad-8c50i.53).
    compare(findChild(page, "pageFacts").text, "WoWInterface by Tercio · 515.9k downloads")
    verify(waitForPolish(testCase.Window.window), "the window's layout settles")
    var top = function(name) { return findChild(page, name).mapToItem(page, 0, 0).y }
    verify(top("pageTitle") < top("pageFacts") && top("pageFacts") < top("pageSummary"),
      "the title, the byline, then the description: " + [top("pageTitle"), top("pageFacts"), top("pageSummary")])
    verify(!findChild(page, "pageState").visible, "a source that describes it has no note")
    compare(json(page.rows.map(function(l) { return [l.client, l.meta, l.primary] })), json([
      ["Classic Era", "not installed · not made for this client", ""], ["Retail", "not installed · probably works here", "install"]]))
    // omad-8c50i.49: WoWInterface lists only its newest release, so no line offers
    // Versions: Classic Era's (not made for it) shows no button, Retail's Install here
    // alone. `v` on either opens nothing, reads no releases, and says why.
    compare(json(page.rows.map(function(l) { return l.actions.map(function(a) { return a.name }) })), json([[], ["install"]]))
    for (var at = 0; at < 2; at++) {
      keyClick("j")
      compare(view.cursor, at)
      var line = findChild(page, "clientLine_" + page.rows[at].target)
      compare(json(line.shownActions.map(function(a) { return a.name })), json(at === 0 ? [] : ["install"]))
      compare(findChild(line, "action_versions"), null, "no Versions button on " + page.rows[at].client)
      view.keyNote = ""
      keyClick("v")
      compare([findChild(view, "toastLine").text, page.versionsFor, svc.releaseReads.length], ["No versions to choose here", "", 0])
      verify(!findChild(page, "versionsHeader").visible, "Versions stay closed on " + page.rows[at].client)
    }
    // `i` on Retail's line: Install here, as Search's install runs.
    compare(view.cursor, 1)
    keyClick("i")
    compare(json(svc.runs[0]), json(["install", { "target": "retail", "ref": "wowi:23056" }, "Install Details!", []]))
    // Web page at the back row's right end, the frame's (omad-8c50i.51): its words, its
    // key in the tooltip, a link to a screen reader; a click opens it, and so does `w`.
    var web = findChild(view, "pageWeb")
    var back = findChild(view, "backButton")
    verify(waitForPolish(testCase.Window.window), "the window's layout settles")
    verify(web.visible, "Web page shows")
    compare(findChild(page, "pageWeb"), null, "not in the page")
    var centre = function(item) { return item.mapToItem(view, 0, item.height / 2).y }
    verify(Math.abs(centre(web) - centre(back)) <= 1, "on the back button's row: " + centre(web) + " and " + centre(back))
    verify(web.mapToItem(view, 0, 0).x > back.mapToItem(view, back.width, 0).x, "to its right")
    compare([web.text, web.tooltipText, web.Accessible.name, web.Accessible.role], ["Web page", "Web page (w)", "Web page", Accessible.Link])
    var browser = ["omarchy-launch-browser", "https://www.wowinterface.com/downloads/info23056"]
    mouseClick(web)
    compare(json(Quickshell.detachedCommands), json([browser]))
    keyClick("w")
    compare(json(Quickshell.detachedCommands), json([browser, browser]))
    // `y` copies its source, said in the corner toast in words that say what it is for,
    // never the ref (omad-8c50i.51); no Copy its source button, no button row.
    keyClick("y")
    compare(json(svc.copies), json(["wowi:23056"]))
    compare([findChild(view, "toastLine").text, view.toastView.marked], ["Copied Details!'s source: paste it in Search to open its page", false])
    compare(findChild(page, "pageCopy"), null)
    compare(findChild(page, "pageButtons"), null)
    // wl-copy missing (omad-phcg): the toast says so, marked.
    svc.copyOk = false
    keyClick("y")
    compare(svc.copies.length, 2)
    compare([findChild(view, "toastLine").text, view.toastView.marked], ["Couldn't copy (wl-copy is missing)", true])
  }

  // omad-8c50i.49: GitHub lists its releases, so Versions shows where there is a version
  // to choose: beside Install here where it probably works, and alone where its newest is
  // not made for the client, to look for an older release that is. `v` opens that
  // client's Versions and reads the releases once; `v` again closes them; a click on a
  // line's Versions opens that client's.
  function test_a_github_page_offers_versions_where_a_version_can_be_chosen() {
    verify(view.openAddon("Vuh", "gh:o/vuh"))
    var page = findChild(view, "page").item
    tryVerify(function() { return svc.infoReads.length === 1 }, 2000, "the page reads about it")
    svc.addonInfo = { "selection": { "ref": "gh:o/vuh" }, "failed": "", "data": { "name": "Vuh", "ref": "gh:o/vuh", "about": null,
      "aboutWhy": "not_supported", "latest": { "version": "v2", "compat": { "retail": "likely", "era": "unlikely" } },
      "installed": [], "changelog": null, "changelogWhy": "not_supported" } }
    compare(json(page.rows.map(function(l) { return [l.client, l.meta, l.actions.map(function(a) { return [a.name, a.tooltip] })] })), json([
      ["Classic Era", "not installed · not made for this client", [["versions", "Look for an older version made for this client (v)"]]],
      ["Retail", "not installed · probably works here", [["install", "Install here (i)"], ["versions", "Choose a version to install (v)"]]]]))
    // Classic Era's line: its one button, Versions, with what it finds in its tooltip.
    keyClick("j")
    compare(view.cursor, 0)
    var era = findChild(page, "clientLine_era")
    compare(json(era.shownActions.map(function(a) { return a.name })), json(["versions"]))
    tryVerify(function() { return findChild(era, "action_versions") !== null }, 2000, "Classic Era's Versions button is built")
    compare(findChild(era, "action_versions").tooltipText, "Look for an older version made for this client (v)")
    keyClick("v")
    compare([page.versionsFor, json(svc.releaseReads)], ["era", json([["gh:o/vuh", "Vuh"]])])
    tryVerify(function() { return findChild(page, "versionsHeader").visible })
    compare(findChild(page, "versionsHeader").title, "Versions on Classic Era")
    // `v` again closes them, the cursor back on Classic Era's line.
    keyClick("v")
    compare([page.versionsFor, view.cursor, svc.releaseReads.length], ["", 0, 1])
    // Retail's line: Install here, then Versions; a click on Versions opens Retail's.
    keyClick("j")
    compare(view.cursor, 1)
    var retail = findChild(page, "clientLine_retail")
    compare(json(retail.shownActions.map(function(a) { return a.name })), json(["install", "versions"]))
    tryVerify(function() { return findChild(retail, "action_versions") !== null }, 2000, "Retail's Versions button is built")
    var versions = findChild(retail, "action_versions")
    compare(versions.tooltipText, "Choose a version to install (v)")
    verify(waitForPolish(testCase.Window.window), "the window's layout settles")
    mouseClick(versions)
    compare(page.versionsFor, "retail")
    tryVerify(function() { return findChild(page, "versionsHeader").title === "Versions on Retail" })
    compare(svc.releaseReads.length, 2)
  }

  // omad-8c50i.59: BugGrabber, a catalog name with a build per client family, on the
  // binary's retail and 3.3.5a home with nothing installed: what the catalog and `info`
  // said there (`builds`).
  function variantScene() {
    svc.targets = Model.reduceStatus(JSON.parse(Fixtures.text("status-variants")), Date.now()).targets
    svc.lists = { "targets": [] }
  }

  // Search showing BugGrabber's result for `query` in the scope, as the catalog gave it.
  function searchBugGrabber(query) {
    var field = findChild(content(), "searchField")
    keyClick("s")
    tryVerify(function() { return field.activeFocus })
    field.text = query
    keyClick(Qt.Key_Return)
    tryVerify(function() { return !field.activeFocus })
    svc.search = { "selection": { "query": query, "target": view.filter }, "skipped": [], "query": query,
      "rows": Model.reduceSearch(JSON.parse(Fixtures.text("search-catalog-variants"))).rows.filter(function(r) { return r.name === "BugGrabber" }) }
    tryVerify(function() { return content().rows.length === 1 && content().rows[0].name === "BugGrabber" })
  }

  function variantInfo(name) {
    var data = Model.reduceInfo(JSON.parse(Fixtures.text(name)))
    return { "selection": { "ref": data.ref }, "failed": "", "data": data }
  }

  function test_each_client_installs_and_versions_its_own_build() {
    var MODERN = "wowace:bug-grabber"
    var R152 = "wowace:bug-grabber#r152"
    variantScene()
    keyClick("3")
    searchBugGrabber("bug")
    compare(json(content().rows[0].targets.map(function(t) { return [t.id, t.ref, t.eligible] })),
      json([["retail", MODERN, true], ["wotlk", R152, true]]))
    // Its page under All: each line its own build's verdict and buttons.
    keyClick("j")
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    compare(json(svc.infoReads), json([MODERN]))
    svc.addonInfo = variantInfo("info-variants")
    compare(json(page.rows.map(function(l) { return [l.target, l.meta, l.ref, l.actions.map(function(a) { return a.name })] })), json([
      ["retail", "not installed · probably works here", MODERN, ["install", "versions"]],
      ["wotlk", "not installed · probably works here", R152, ["install"]]]))
    // The 3.3.5a line: Install here takes r152; `v` has nothing to choose there.
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick("v")
    compare([findChild(view, "toastLine").text, page.versionsFor, svc.releaseReads.length], ["No versions to choose here", "", 0])
    keyClick("i")
    compare(json(svc.runs[0]), json(["install", { "target": "wotlk", "ref": R152 }, "Install BugGrabber", []]))
    // The page's name for its failure's words, never the build's slug (omad-8c50i.85).
    compare(svc.runAddons[svc.runAddons.length - 1], "BugGrabber")
    keyClick("h")
    compare(view.pages.length, 0)

    // Opened by r152 (as the 3.3.5a scope's search names it): retail's line is the modern
    // build's, with Versions reading that build.
    verify(view.openAddon("BugGrabber", R152))
    page = findChild(view, "page").item
    tryVerify(function() { return svc.infoReads.length === 2 }, 2000, "the page reads about it")
    compare(svc.infoReads[1], R152)
    svc.addonInfo = variantInfo("info-variants-r152")
    compare(json(page.rows.map(function(l) { return [l.target, l.ref, l.actions.map(function(a) { return [a.name, a.tooltip] })] })), json([
      ["retail", MODERN, [["install", "Install here (i)"], ["versions", "Choose a version to install (v)"]]],
      ["wotlk", R152, [["install", "Install here (i)"]]]]))
    compare(page.page.ref, R152, "the page keeps the ref it was opened with")
    keyClick("j")
    compare(view.cursor, 0)
    // Install here on Retail's line installs the modern build.
    keyClick("i")
    compare(json(svc.runs[1]), json(["install", { "target": "retail", "ref": MODERN }, "Install BugGrabber", []]))
    keyClick("v")
    compare([page.versionsFor, json(svc.releaseReads)], ["retail", json([[MODERN, "BugGrabber"]])])
    // Its releases land: the modern build's tags, each installed by that build.
    var releases = Model.reduceInfo(JSON.parse(Fixtures.text("info-releases-modern")))
    svc.addonReleases = { "selection": { "ref": MODERN }, "data": releases, "failed": "" }
    tryVerify(function() { return page.page.versions.state === "" && page.page.versions.lines.length === releases.releases.length })
    compare(page.page.versions.lines[0].title, releases.releases[0].version)
    while (view.cursor < page.page.versions.lines[0].index) keyClick("j")
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[2].slice(0, 2)), json(["install_version", { "target": "retail", "version": releases.releases[0].version, "ref": MODERN }]))
    compare(svc.runAddons[2], "BugGrabber", "one version's install names the page's addon too")
    // The newest asks nothing after (omad-8c50i.87): nothing newer would come back.
    compare(svc.runDone, null, "no question after the newest")
    // An older one asks whether to pin it once it is in, and only then: not after a
    // failure, a refusal or an install that changed nothing.
    keyClick("j")
    compare(view.cursor, page.page.versions.lines[1].index)
    keyClick(Qt.Key_Return)
    var older = releases.releases[1].version
    compare(json(svc.runs[3].slice(0, 2)), json(["install_version", { "target": "retail", "version": older, "ref": MODERN }]))
    verify(typeof svc.runDone === "function", "it hears how the install ended")
    svc.runDone(false, "It failed", "failed")
    svc.runDone(false, "", "cancelled")
    svc.runDone(true, "Already there", "unchanged")
    compare(svc.pinAsks.length, 0, "no question after a failure, a No or nothing changed")
    svc.runDone(true, "Installed BugGrabber", "ok")
    compare(json(svc.pinAsks), json([{ "target": "retail", "ref": MODERN, "version": older }]), "the question, once it is in")
    keyClick("v")
    keyClick("h")
    compare(view.pages.length, 0)

    // Search's + under All: the 3.3.5a client gets r152; every client, each its own.
    keyClick("i")
    var search = content()
    verify(search.chooserOpen, "the chooser")
    compare(json(search.chooserChoices.map(function(c) { return c.words })),
      json(["Every client it works on (2)", "Works on Retail", "Works on Wrath 3.3.5a private server"]))
    keyClick("j")
    keyClick("j")
    keyClick("j")
    compare(search.chooserCursor, 2)
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[4]), json(["install", { "target": "wotlk", "ref": R152 }, "Install BugGrabber", []]))
    keyClick("i")
    keyClick("j")
    compare(content().chooserCursor, 0)
    keyClick(Qt.Key_Return)
    compare(json(svc.eachInstalls), json([[MODERN, "BugGrabber", ["retail", "wotlk"], { "retail": MODERN, "wotlk": R152 }]]))

    // The 3.3.5a client chosen in the client dropdown: `i` installs r152 there too.
    view.setFilter("wotlk")
    searchBugGrabber("bug")
    keyClick("j")
    keyClick("i")
    compare(json(svc.runs[5]), json(["install", { "target": "wotlk", "ref": R152 }, "Install BugGrabber", []]))
  }

  // omad-8c50i.51: a page with no web page shows nothing at the back row's end, and its
  // `w` says why and launches nothing; its `y` still copies its source. Before a pasted
  // link's page knows its ref, `y` says there is nothing to copy.
  function test_a_page_without_a_web_page_says_why_w_does_nothing() {
    keyClick("2")
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    compare([page.name, page.ref], ["Bar", "gh:o/bar"])
    svc.addonInfo = { "selection": { "ref": "gh:o/bar" }, "failed": "", "data": { "name": "Bar", "ref": "gh:o/bar", "about": null,
      "aboutWhy": "not_supported", "latest": null, "installed": [], "changelog": null, "changelogWhy": "not_supported" } }
    compare(page.headerLink, null)
    verify(!findChild(view, "pageWeb").visible, "no Web page")
    keyClick("w")
    compare([findChild(view, "toastLine").text, Quickshell.detachedCommands.length], ["No web page here", 0])
    keyClick("y")
    compare(json(svc.copies), json(["gh:o/bar"]))
    compare(findChild(view, "toastLine").text, "Copied Bar's source: paste it in Search to open its page")
    // Back: the row gives Web page's room back to nothing, as before.
    keyClick("h")
    compare(view.pages.length, 0)
    // A pasted link's page, before its read names the addon and its ref.
    verify(view.openLink("https://github.com/o/foo"))
    page = findChild(view, "page").item
    compare(page.page.ref, "")
    keyClick("y")
    compare([findChild(view, "toastLine").text, svc.copies.length], ["Nothing to copy here", 1])
    verify(!findChild(view, "pageWeb").visible, "no Web page before the read")
  }

  // A click on a result while the search box has the keys opens its page with the keys
  // (found doing omad-8c50i.51): `y` acts on the page, never types into the box beneath.
  function test_a_result_clicked_from_the_box_gives_its_page_the_keys() {
    searchReady({ "retail": "likely" })
    var field = findChild(content(), "searchField")
    keyClick("s")
    tryVerify(function() { return field.activeFocus })
    var typed = field.text
    mouseClick(findChild(row("searchRow", 0), "addonRow"))
    compare(view.pages.length, 1)
    verify(!field.activeFocus, "the box has let go of the keys")
    keyClick("y")
    compare(json(svc.copies), json(["wowi:23056"]))
    compare(field.text, typed, "nothing typed into the box")
  }

  // omad-8c50i.51: at 400 px the copy's whole sentence shows in the corner toast, wrapped
  // inside the panel.
  function test_the_copy_toast_wraps_inside_the_panel_at_400() {
    view.width = 400
    keyClick("2")
    keyClick(Qt.Key_Return)
    keyClick("y")
    var line = findChild(view, "toastLine")
    compare(line.text, "Copied Bar's source: paste it in Search to open its page")
    verify(waitForPolish(testCase.Window.window), "the window's layout settles")
    // The label's own Text: PlainLabel wraps one.
    var text = findChild(line, "alertText").children[0]
    var right = line.mapToItem(view, line.width, 0).x
    verify(right <= view.width + 0.5, "the toast ends inside the panel: " + right + " of " + view.width)
    verify(text.contentWidth <= text.width + 0.5, "the sentence inside its line: " + text.contentWidth + " of " + text.width)
    verify(!text.truncated && text.lineCount <= 2, "whole, in at most two lines: " + text.lineCount)
  }

  // The Search result's page, its read answered with `about` (`summary`, `author`) and
  // `aboutWhy`, or failed with `failed`.
  function answerDetails(page, about, aboutWhy, failed) {
    svc.addonInfo = { "selection": { "ref": "wowi:23056" }, "failed": failed || "", "data": failed ? null : { "name": "Details!",
      "ref": "wowi:23056", "about": about ? { "summary": about.summary || "", "author": about.author || "", "updatedAt": "",
        "homepage": "", "stars": null, "downloads": null } : null, "aboutWhy": aboutWhy || "", "latest": null,
      "installed": [], "changelog": null, "changelogWhy": "not_supported" } }
    verify(waitForPolish(testCase.Window.window), "the window's layout settles")
  }

  // How far below the line above it the page's note sits, from that line's bottom.
  function noteGap(page, above) {
    var line = findChild(page, above)
    var note = findChild(page, "pageState")
    return note.mapToItem(page, 0, 0).y - line.mapToItem(page, 0, line.height).y
  }

  // omad-8c50i.53: the source's note sits a paragraph below the line before it, dim and
  // upright, so it never runs on from the dim byline; a failed read keeps the foreground
  // beside the alert glyph.
  function test_the_page_s_note_sits_a_paragraph_below_the_line_before_it() {
    searchReady({ "retail": "likely" })
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    var note = findChild(page, "pageState")
    var words = findChild(note, "alertText")
    verify(waitForPolish(testCase.Window.window), "the window's layout settles")
    // Reading: its source alone above it, then the note a paragraph below.
    compare([findChild(page, "pageFacts").text, note.text], ["WoWInterface", "Reading about it…"])
    verify(!findChild(page, "pageSummary").visible)
    verify(noteGap(page, "pageFacts") >= Style.spacing.md, "a paragraph below the byline: " + noteGap(page, "pageFacts"))
    compare([words.color, words.font.italic, findChild(note, "alertGlyph").visible], [page.dim, false, false])
    // Its source says nothing more, and nothing describes it: two dim lines a paragraph apart.
    answerDetails(page, { "author": "Tercio" }, "not_supported")
    compare([findChild(page, "pageFacts").text, note.text], ["WoWInterface by Tercio", "Its source says nothing more about it."])
    verify(noteGap(page, "pageFacts") >= Style.spacing.md, "a paragraph below the byline: " + noteGap(page, "pageFacts"))
    compare([words.color, words.font.italic, findChild(note, "alertGlyph").visible], [page.dim, false, false])
    verify(findChild(page, "pageStateGap").visible)
    // A description between them: the note a paragraph below it.
    answerDetails(page, { "author": "Tercio", "summary": "A damage meter" }, "not_supported")
    verify(noteGap(page, "pageSummary") >= Style.spacing.md, "a paragraph below the description: " + noteGap(page, "pageSummary"))
    compare(words.color, page.dim)
    // A source that describes it: no note, and no gap held for one.
    answerDetails(page, { "author": "Tercio", "summary": "A damage meter" }, "")
    verify(!note.visible && !findChild(page, "pageStateGap").visible, "no note, no gap")
    // A failed read: the foreground beside the alert glyph, in the same place.
    answerDetails(page, null, "", "omaddons info: network")
    compare(note.text, "Couldn't read more about it: omaddons info: network")
    verify(noteGap(page, "pageFacts") >= Style.spacing.md, "a paragraph below the byline: " + noteGap(page, "pageFacts"))
    compare([words.color, findChild(note, "alertGlyph").visible], [page.foreground, true])
  }

  // omad-8c50i.53: a long byline wraps inside the panel at 400 px and zoomed.
  function test_the_page_header_fits_at_400_and_zoomed() {
    var author = "Tercio"
    while (author.length < 120) author += " and the guild who helped"
    verify(author.length >= 120)
    for (var size of [[400, 1.0], [540, 1.5]]) {
      view.width = size[0]
      view.uiScale = size[1]
      if (view.pages.length === 0) {
        searchReady({ "retail": "likely" })
        keyClick(Qt.Key_Return)
      }
      var page = findChild(view, "page").item
      answerDetails(page, { "author": author, "summary": "A damage meter" }, "not_supported")
      var what = size[0] + " px at zoom " + size[1]
      for (var name of ["pageTitle", "pageFacts", "pageSummary", "pageState"]) {
        var label = findChild(page, name)
        verify(label.visible, what + ": " + name + " shows")
        var right = label.mapToItem(page, label.width, 0).x
        verify(right <= page.width + 0.5, what + ": " + name + " ends inside the page (" + right + " of " + page.width + ")")
      }
      var facts = findChild(page, "pageFacts").children[0]
      verify(facts.contentWidth <= facts.width + 0.5, what + ": the byline's text inside its line (" + facts.contentWidth + " of " + facts.width + ")")
      verify(facts.lineCount > 1, what + ": the byline wraps (" + facts.lineCount + " lines)")
      compare(findChild(page, "pageFacts").text, "WoWInterface by " + author)
    }
  }

  // A late answer for another addon never lands on this page; a dependency's page goes
  // on top, and back walks the trail (1n2p.23).
  function test_a_page_shows_only_its_own_read_and_walks_dependencies() {
    keyClick("2")
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    compare(page.name, "Bar")
    svc.addonInfo = { "selection": { "ref": "gh:o/other" }, "failed": "", "data": { "name": "Other", "ref": "gh:o/other",
      "about": { "summary": "Not Bar", "author": "", "updatedAt": "", "homepage": "", "stars": null, "downloads": null }, "aboutWhy": "",
      "latest": null, "installed": [], "changelog": null, "changelogWhy": "" } }
    verify(!findChild(page, "pageSummary").visible, "another addon's answer")
    // Bar's own answer: its TOC needs BigWigs, whose own needs DBM. A page opened from a
    // link is read by the name it was asked by.
    var dep = function(name, asked, needs) {
      return { "selection": { "ref": asked }, "failed": "", "data": { "name": name, "ref": "gh:o/" + name.toLowerCase(), "about": null,
        "aboutWhy": "", "latest": null, "installed": [{ "target": "retail", "version": "v1", "folders": [name], "leftOut": [],
          "toc": { "title": name, "notes": "", "author": "", "dependencies": needs } }], "changelog": null, "changelogWhy": "" } }
    }
    svc.addonInfo = dep("Bar", "gh:o/bar", ["BigWigs"])
    var link = findChild(page, "link_BigWigs")
    verify(link !== null && link.visible)
    link.clicked()
    compare(view.pages.length, 2)
    page = findChild(view, "page").item
    compare(page.name, "BigWigs")
    compare(view.backText(), "Addons › Bar")
    tryVerify(function() { return svc.infoReads[svc.infoReads.length - 1] === "BigWigs" })
    svc.addonInfo = dep("BigWigs", "BigWigs", ["DBM"])
    compare(json(page.rows.filter(function(l) { return l.installed }).map(function(l) { return l.client })), json(["Retail"]))
    findChild(page, "link_DBM").clicked()
    compare(view.pages.length, 3)
    tryCompare(findChild(view, "page").item, "name", "DBM")
    keyClick(Qt.Key_Escape)
    keyClick(Qt.Key_Escape)
    compare(view.pages.length, 1)
    tryCompare(findChild(view, "page").item, "name", "Bar")
    tryVerify(function() { return svc.infoReads[svc.infoReads.length - 1] === "gh:o/bar" })
    keyClick(Qt.Key_Escape)
    compare(view.pages.length, 0)
  }

  // omad-8c50i.90: a TOC naming one of its addon's own folders (DBM-Core requiring
  // DBM-StatusBarTimers) lists nothing under NEEDS, and with only those, no NEEDS shows.
  function test_a_page_never_lists_its_own_addon_under_needs() {
    keyClick("2")
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    compare(page.name, "Bar")
    var answer = function(needs) {
      svc.addonInfo = { "selection": { "ref": "gh:o/bar" }, "failed": "", "data": { "name": "Bar", "ref": "gh:o/bar", "about": null,
        "aboutWhy": "", "latest": null, "installed": [{ "target": "retail", "version": "v1", "folders": ["Bar", "Bar_Core"], "leftOut": [],
          "toc": { "title": "Bar", "notes": "", "author": "", "dependencies": needs } }], "changelog": null, "changelogWhy": "" } }
    }
    answer(["Bar_Core", "bar"])
    compare(json(page.page.needs), json([]))
    verify(!findChild(page, "links_needs").parent.visible, "no NEEDS section")
    compare(findChild(page, "link_Bar"), null)
    answer(["bar_core", "BigWigs"])
    compare(json(page.page.needs.map(function(n) { return n.name })), json(["BigWigs"]))
    verify(findChild(page, "links_needs").parent.visible, "NEEDS shows another addon")
  }

  // omad-8c50i.91: a dependency walk keeps its trail, and a page lower in it that a NEEDS
  // offers again is gone back to, never stacked a second time.
  function test_a_walk_back_to_an_addon_below_goes_back_to_its_page() {
    keyClick("2")
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    compare(page.name, "Bar")
    var dep = function(name, asked, needs) {
      return { "selection": { "ref": asked }, "failed": "", "data": { "name": name, "ref": "gh:o/" + name.toLowerCase(), "about": null,
        "aboutWhy": "", "latest": null, "installed": [{ "target": "retail", "version": "v1", "folders": [name], "leftOut": [],
          "toc": { "title": name, "notes": "", "author": "", "dependencies": needs } }], "changelog": null, "changelogWhy": "" } }
    }
    svc.addonInfo = dep("Bar", "gh:o/bar", ["BigWigs"])
    findChild(page, "link_BigWigs").clicked()
    page = findChild(view, "page").item
    tryCompare(page, "name", "BigWigs")
    compare([view.pages.length, view.backText()], [2, "Addons › Bar"])
    tryVerify(function() { return svc.infoReads[svc.infoReads.length - 1] === "BigWigs" })
    svc.addonInfo = dep("BigWigs", "BigWigs", ["Bar"])
    findChild(page, "link_Bar").clicked()
    compare([view.pages.length, view.backText()], [1, "Addons"], "back to Bar's page, not a second one")
    tryCompare(findChild(view, "page").item, "name", "Bar")
    tryVerify(function() { return svc.infoReads[svc.infoReads.length - 1] === "gh:o/bar" })
  }

  // omad-8c50i.92: a multi-folder addon's page is titled by its name, not by the title of
  // the folder whose TOC was read (DBM's is DBM-Core's, "<DBM Core> Main Core"), with no
  // second name line; the TOC of its own-named folder still titles it.
  function test_a_multi_folder_page_is_titled_by_the_addon_s_name() {
    keyClick("2")
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    compare(page.name, "Bar")
    var answer = function(folder, title) {
      svc.addonInfo = { "selection": { "ref": "gh:o/bar" }, "failed": "", "data": { "name": "Bar", "ref": "gh:o/bar", "about": null,
        "aboutWhy": "", "latest": null, "installed": [{ "target": "retail", "version": "v1", "folders": ["Bar-Core", "Bar-GUI"], "leftOut": [],
          "toc": { "folder": folder, "title": title, "notes": "", "author": "", "dependencies": [] } }], "changelog": null, "changelogWhy": "" } }
    }
    answer("Bar-Core", "<Bar Core> Main Core")
    compare([findChild(page, "pageTitle").text, findChild(page, "pageName").visible], ["Bar", false])
    answer("Bar", "Bar, the bars")
    compare([findChild(page, "pageTitle").text, findChild(page, "pageName").visible, findChild(page, "pageName").text],
      ["Bar, the bars", true, "Bar"])
  }

  // omad-z3ur: a dependency no client has offers Install it, on the cursored client
  // line's client only, previewed through the plan sheet (nothing shown, so it asks);
  // with no line, or a line where the addon is not installed, nothing runs.
  function test_a_missing_dependency_installs_on_the_cursored_client_line_only() {
    keyClick("2")
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    compare(page.name, "Bar")
    svc.addonInfo = { "selection": { "ref": "gh:o/bar" }, "failed": "", "data": { "name": "Bar", "ref": "gh:o/bar", "about": null,
      "aboutWhy": "", "latest": null, "installed": [{ "target": "era", "version": "v1", "folders": ["Bar"], "leftOut": [],
        "toc": { "title": "Bar", "notes": "", "author": "", "dependencies": ["LibNowhere", "BigWigs"] } }],
      "changelog": null, "changelogWhy": "" } }
    // BigWigs is installed (on Retail): no Install it beside it.
    verify(!findChild(page, "installDependency_BigWigs").visible)
    var install = findChild(page, "installDependency_LibNowhere")
    verify(install !== null && install.visible)
    // No line under the cursor: nothing runs, and the panel says to choose one.
    view.cursorActive = false
    compare(install.text, "Install it")
    install.clicked()
    compare(svc.runs.length, 0)
    compare(findChild(view, "toastLine").text, Model.copy("page.needs.choose"))
    // Retail's line, where Bar is not installed: still nothing.
    var targets = page.rows.map(function(l) { return l.target })
    view.cursor = targets.indexOf("retail")
    view.cursorActive = true
    compare(install.text, "Install it")
    install.clicked()
    compare(svc.runs.length, 0)
    // Classic Era's line: Install it there, by the name its TOC requires.
    view.cursor = targets.indexOf("era")
    compare(install.text, "Install it on Classic Era")
    install.clicked()
    compare(json(svc.runs), json([["install", { "target": "era", "ref": "LibNowhere" }, "Install LibNowhere", []]]))
  }

  // omad-z3ur: each release note is a line after the client lines, folded to its first
  // line but the newest; Enter or a click shows all of it, or folds it again, and runs
  // nothing.
  function test_release_notes_fold_and_unfold_by_enter_and_click() {
    keyClick("2")
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    svc.addonInfo = { "selection": { "ref": "gh:o/bar" }, "failed": "", "data": { "name": "Bar", "ref": "gh:o/bar", "about": null,
      "aboutWhy": "", "latest": null, "installed": [], "changelog": { "entries": [
        { "version": "v3", "publishedAt": "", "text": "Third\n- faster" },
        { "version": "v2", "publishedAt": "", "text": "Second\n- more" }], "truncated": false, "moreUrl": "" },
      "changelogWhy": "" } }
    var clients = page.page.clients.length
    compare(page.rowCount, clients + 2)
    // Each fold makes the page anew: a note's line is found again after every change.
    var note = function(n) { return findChild(page, "note_n/" + n) }
    var shown = function(n) { return findChild(note(n), "noteText").text }
    compare(shown(0), "Third\n- faster")
    compare(shown(1), "Second …")
    // The cursor on the older note: its fold says what Enter does; Enter shows it all.
    view.moveCursor(clients + 1)
    compare(view.cursor, clients + 1)
    compare(page.rowItem(view.cursor), note(1))
    verify(findChild(note(1), "noteHint").visible)
    compare(findChild(note(1), "noteHint").text, "Show all (Enter)")
    verify(!findChild(note(0), "noteHint").visible, "the hint is the cursored line's")
    keyClick(Qt.Key_Return)
    compare(shown(1), "Second\n- more")
    compare(findChild(note(1), "noteHint").text, "Fold (Enter)")
    // A click folds the newest, the cursor on it; Enter shows it all again.
    // The page laid out again after the fold, so the click lands where the line now is.
    view.showItem(note(0))
    verify(waitForPolish(testCase.Window.window), "the page is laid out")
    mouseClick(note(0), 40, Math.min(12, note(0).height / 2))
    compare(view.cursor, clients)
    compare(shown(0), "Third …")
    keyClick(Qt.Key_Return)
    compare(shown(0), "Third\n- faster")
    compare(svc.runs.length, 0, "a note runs nothing")
  }

  // omad-8c50i.42: an open note is the whole entry as the CLI sent it, never cut at 400
  // characters, before a fold and after it. What's new ends with its notes: no More on
  // link after them, with a release page or without (omad-8c50i.89).
  function test_release_notes_are_whole_and_end_with_no_link() {
    keyClick("2")
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    var long = "Fourth\n" + "- a change worth reading in full\n".repeat(30)
    verify(long.length > 400)
    var info = function(moreUrl) {
      return { "selection": { "ref": "gh:o/bar" }, "failed": "", "data": { "name": "Bar", "ref": "gh:o/bar", "about": null,
        "aboutWhy": "", "latest": null, "installed": [], "changelog": { "entries": [
          { "version": "v4", "publishedAt": "", "text": long },
          { "version": "v3", "publishedAt": "", "text": "Third\n- faster" }], "truncated": false, "moreUrl": moreUrl },
        "changelogWhy": "" } }
    }
    svc.addonInfo = info("https://github.com/o/bar/releases")
    var clients = page.page.clients.length
    var note = function(n) { return findChild(page, "note_n/" + n) }
    var shown = function(n) { return findChild(note(n), "noteText").text }
    compare(shown(0), long)
    view.moveCursor(clients)
    keyClick(Qt.Key_Return)
    compare(shown(0), "Fourth …")
    keyClick(Qt.Key_Return)
    compare(shown(0), long, "Show all is all of it")
    compare(findChild(page, "notesLink"), null, "no More on link, with a release page")
    svc.addonInfo = info("")
    compare(findChild(page, "notesLink"), null, "nor without one")
    compare(page.page.notes.length, 2)
    compare(svc.runs.length, 0)
  }

  // omad-8c50i.52: installed at its newest, What's new says nothing is newer and shows that
  // release's own notes as a note line, with no link after it (omad-8c50i.89: the back
  // row's Web page is the way out); from a binary that sends no installed notes, the
  // sentence alone.
  function test_whats_new_at_the_newest_shows_the_installed_release() {
    keyClick("2")
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    var tag = "https://github.com/o/bar/releases/tag/v2"
    var info = function(installed) {
      return { "selection": { "ref": "gh:o/bar" }, "failed": "", "data": { "name": "Bar", "ref": "gh:o/bar", "about": null,
        "aboutWhy": "", "latest": null, "installed": [], "changelog": { "entries": [], "truncated": false, "moreUrl": tag },
        "changelogWhy": "", "installedChangelog": installed } }
    }
    svc.addonInfo = info({ "entries": [{ "version": "v2", "publishedAt": "", "text": "Fixes the pull timer.\n- and the bar" }],
      "truncated": false, "moreUrl": "https://github.com/o/bar/releases" })
    var none = findChild(page, "notesNone")
    compare([none.visible, none.text], [true, "No release is newer than the one installed."])
    compare(page.page.notes.length, 1)
    var note = findChild(page, "note_n/0")
    verify(note.visible)
    compare(findChild(note, "noteText").text, "Fixes the pull timer.\n- and the bar", "the installed release's note, unfolded")
    compare(findChild(page, "notesLink"), null, "no link after it")
    verify(waitForPolish(testCase.Window.window), "the page is laid out")
    var top = function(item) { return item.mapToItem(page, 0, 0).y }
    verify(top(none) < top(note), "the sentence, then the note: " + [top(none), top(note)])
    // A binary that sends no installed notes: the sentence alone.
    svc.addonInfo = info(null)
    compare([findChild(page, "notesNone").text, page.page.notes.length], ["No release is newer than the one installed.", 0])
    compare(svc.runs.length, 0)
  }

  // A hint of no installs nothing, and `i` says why instead of doing nothing (1n2p.25).
  function test_a_hint_of_no_offers_no_install() {
    keyClick("t")
    compare(view.filter, "era")
    searchReady({ "retail": "likely", "era": "no" })
    compare(searchMeta(0), "Not made for Classic Era · WoWInterface · 515.9k downloads")
    keyClick("i")
    compare(svc.runs.length, 0)
    compare(findChild(view, "toastLine").text, "Not made for Classic Era: nothing to install there.")
  }

  // bmcx.6: a result no client has evidence for offers no install button and no install
  // key; its page (Check where it works) decides.
  function test_a_result_nobody_knows_offers_only_its_page() {
    keyClick("t")
    keyClick("t")
    searchReady({ "retail": "unknown", "era": "unknown" })
    view.cursorActive = true
    view.cursor = 0
    var addonRow = findChild(row("searchRow", 0), "addonRow")
    compare(json(addonRow.actions.map(function(a) { return a.name })), json(["enter"]))
    compare(searchMeta(0).split(" · ")[0], "Not known yet for Retail")
    keyClick("i")
    compare(svc.runs.length, 0)
    compare(findChild(view, "toastLine").text, "Not known yet where it works: Enter opens its page, which checks.")
    keyClick(Qt.Key_Return)
    compare(view.pages.length, 1)
    compare(json(svc.infoReads), json(["wowi:23056"]))
  }

  // omad-8c50i.60: under All, a result one client can take goes straight to that client's
  // preview, with no chooser; two or more open the chooser, none preselected, a client
  // that can't take it greyed with why and never under the cursor.
  function test_under_all_a_chooser_preselects_no_client() {
    searchReady({ "retail": "likely", "era": "no" })
    compare(searchMeta(0), "Probably works on 1 of 2 clients · WoWInterface · 515.9k downloads")
    keyClick("i")
    var search = content()
    verify(!search.chooserOpen, "one client can take it: no chooser")
    verify(!findChild(search, "chooser").visible)
    compare(json(svc.runs), json([["install", { "target": "retail", "ref": "wowi:23056" }, "Install Details!", []]]),
      "Retail's preview at once")
    tryVerify(function() { return findChild(view, "keyCatcher").activeFocus })
    // Two of three clients can take it: the chooser.
    svc.runs = []
    svc.targets = svc.targets.concat([{ "id": "classic", "displayName": "Mists of Pandaria Classic", "running": false,
      "runningUnknown": false, "clientDir": "/games/classic", "updates": null, "issues": [] }])
    searchReady({ "retail": "likely", "era": "no", "classic": "yes" })
    compare(searchMeta(0), "Works on 1 of 3 clients, probably on 1 more · WoWInterface · 515.9k downloads")
    keyClick("i")
    search = content()
    verify(findChild(search, "chooser").visible)
    compare(search.chooserCursor, -1)
    tryVerify(function() { return findChild(search, "chooserKeys").activeFocus })
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, 0, "nothing chosen, nothing installed")
    // era (hint no) is greyed, says why, and is never under the cursor.
    var targets = findChild(search, "chooserTargets")
    // Its keys under its choices, dim, never in its title (omad-8c50i.46).
    compare(findChild(search, "chooserTitle").text, Model.copy("search.chooser.title", { "addon": "Details!" }))
    verify(findChild(search, "chooserTitle").text.indexOf("j/k") === -1, "no keys in the title")
    var keysNote = findChild(search, "chooserKeysNote")
    verify(keysNote.visible, "the keys' foot line")
    compare([keysNote.text, String(keysNote.color)], ["j/k to move, Enter to choose, Esc to go back", String(view.dim)])
    compare([0, 1, 2, 3].map(function(i) { return findChild(targets.itemAt(i), "choice").text }),
      ["Every client it works on (2)", "Not made for Classic Era", "Probably works on Retail", "Works on Mists of Pandaria Classic"])
    compare(targets.itemAt(1).opacity, 0.4)
    keyClick("j")
    compare(search.chooserCursor, 0)
    keyClick("j")
    compare(search.chooserCursor, 2, "past Classic Era")
    keyClick("j")
    compare(search.chooserCursor, 3)
    keyClick("j")
    compare(search.chooserCursor, 3)
    keyClick("k")
    compare(search.chooserCursor, 2)
    keyClick(Qt.Key_Return)
    compare(json(svc.runs), json([["install", { "target": "retail", "ref": "wowi:23056" }, "Install Details!", []]]))
    verify(!findChild(search, "chooser").visible)
    tryVerify(function() { return findChild(view, "keyCatcher").activeFocus })
  }

  // omad-8c50i.46: the chooser's keys in a dim foot line under its last choice, inside its
  // width at 400 px with the text doubled; its title holds none.
  function test_the_chooser_says_its_keys_under_its_choices() {
    view.width = 400
    view.uiScale = 2.0
    searchReady({ "retail": "likely", "era": "yes" })
    keyClick("i")
    var search = content()
    verify(search.chooserOpen)
    var chooser = findChild(search, "chooser")
    var title = findChild(search, "chooserTitle")
    var note = findChild(search, "chooserKeysNote")
    var last = findChild(search, "chooserTargets").itemAt(search.chooserChoices.length - 1)
    waitForRendering(chooser)
    // PlainLabel wraps its Text: the Text's own measures.
    var noteText = note.children[0]
    var what = "title \"" + title.text + "\", foot \"" + note.text + "\" (" + noteText.contentWidth + " in " + note.width + " of "
      + chooser.width + ", " + noteText.lineCount + " lines)"
    compare(title.text, "Install Details! on:", what)
    compare([note.visible, note.text], [true, "j/k to move, Enter to choose, Esc to go back"], what)
    verify(note.mapToItem(chooser, 0, 0).y >= last.mapToItem(chooser, 0, last.height).y, what + ": under the last choice")
    verify(note.mapToItem(chooser, 0, 0).x >= 0 && note.mapToItem(chooser, note.width, 0).x <= chooser.width + 0.5, what + ": inside")
    verify(noteText.contentWidth <= note.width + 0.5, what + ": its text inside its line")
    compare(String(note.color), String(view.dim), what + ": dim")
  }

  // omad-3rre: with two or more clients it works on, the chooser's first line installs it
  // on each of them (each client's preview, then one sheet), never preselected.
  function test_the_chooser_offers_every_client_it_works_on_first() {
    searchReady({ "retail": "likely", "era": "yes" })
    keyClick("i")
    var search = content()
    compare(search.chooserCursor, -1)
    var targets = findChild(search, "chooserTargets")
    compare([findChild(targets.itemAt(0), "choice").text, findChild(targets.itemAt(1), "choice").text,
      findChild(targets.itemAt(2), "choice").text], ["Every client it works on (2)", "Works on Classic Era", "Probably works on Retail"])
    keyClick(Qt.Key_Return)
    compare(svc.eachInstalls.length, 0, "nothing chosen, nothing installed")
    keyClick("j")
    compare(search.chooserCursor, 0)
    keyClick(Qt.Key_Return)
    // No build per client: each client's ref is the result's.
    compare(json(svc.eachInstalls), json([["wowi:23056", "Details!", ["era", "retail"], { "era": "wowi:23056", "retail": "wowi:23056" }]]))
    compare(svc.runs.length, 0)
    verify(!findChild(search, "chooser").visible)
    // One client it works on: no chooser at all, that client's preview (omad-8c50i.60).
    searchReady({ "retail": "likely", "era": "no" })
    keyClick("i")
    verify(!content().chooserOpen, "no chooser")
    compare(json(svc.runs), json([["install", { "target": "retail", "ref": "wowi:23056" }, "Install Details!", []]]))
    compare(svc.eachInstalls.length, 1, "no install on every client")
  }

  // The search box, focused (`s` in Search).
  function searchBox() {
    keyClick("3")
    keyClick("s")
    var field = findChild(content(), "searchField")
    tryVerify(function() { return field.activeFocus })
    return field
  }

  // Live search (1n2p.25): typing searches once it pauses, from three characters, once
  // per pause whatever was typed in between.
  function test_typing_searches_once_it_pauses() {
    var field = searchBox()
    compare(findChild(content(), "searchDebounce").interval, Model.SEARCH_DEBOUNCE_MS)
    field.text = "we"
    wait(Model.SEARCH_DEBOUNCE_MS + 150)
    compare(svc.searches.length, 0, "two characters wait for Enter")
    field.text = "wea"
    field.text = "weak"
    compare(svc.searches.length, 0, "nothing before the pause")
    tryVerify(function() { return svc.searches.length === 1 })
    compare(json(svc.searches[0]), json(["weak", ""]))
    // While it runs, the same query again is no new search; Enter on a short one searches
    // at once.
    svc.reading = ["search"]
    field.text = "weak "
    wait(Model.SEARCH_DEBOUNCE_MS + 150)
    compare(svc.searches.length, 1)
    field.text = "wa"
    keyClick(Qt.Key_Return)
    compare(json(svc.searches[1]), json(["wa", ""]))
    tryVerify(function() { return !field.activeFocus }, 1000, "Enter goes to the results")
    // An empty box clears the search: the view says what to type.
    svc.reading = []
    field.text = ""
    compare(content().asked, "")
    compare(findChild(findChild(content(), "viewState"), "stateEmpty").sentence,
      "Type a name, or paste a link from GitHub, WoWInterface, Tukui or WowAce.")
  }

  // The last query's rows stay under "Searching…" while the next one runs, with none of
  // their notices; when it ends without them, they go.
  function test_the_last_results_stay_while_the_next_search_runs() {
    searchReady({ "retail": "likely", "era": "no" })
    svc.search = { "selection": { "query": "damage meter", "target": "" }, "query": "damage meter",
      "skipped": [{ "source": "wowi", "reason": "no_index" }], "rows": svc.search.rows }
    var search = content()
    var state = findChild(search, "viewState")
    compare(findChild(state, "stateNotices").count, 1)
    // A source that didn't answer: Try again searches the shown query again.
    compare(findChild(state, "stateNotices").itemAt(0).title, "WoWInterface couldn't be searched.")
    findChild(state, "stateNotices").itemAt(0).clicked("retry")
    compare(json(svc.searches[svc.searches.length - 1]), json(["damage meter", ""]))
    // A newer query runs: the rows stay, under "Searching…", without their notices.
    svc.reading = ["search"]
    var field = findChild(search, "searchField")
    field.text = "damage meters"
    keyClick("s")
    keyClick(Qt.Key_Return)
    compare(search.asked, "damage meters")
    compare(search.rowCount, 1)
    verify(findChild(state, "refreshingText").visible)
    compare(findChild(state, "refreshingText").text, "Searching…")
    compare(findChild(state, "stateNotices").count, 0)
    // It ended with no answer for it: the rows go.
    svc.reading = []
    compare(search.rowCount, 0)
  }

  // A pasted link is one row and no search; its page reads it and names the addon, and an
  // install from there takes the ref the read answered, never the text (M3-D2).
  function test_a_pasted_link_is_one_row_whose_page_installs_by_the_read_ref() {
    var field = searchBox()
    var link = "https://github.com/tullamods/OmniCC"
    field.text = link
    wait(Model.SEARCH_DEBOUNCE_MS + 150)
    compare(svc.searches.length, 0, "a link is no search")
    var addonRow = findChild(row("searchRow", 0), "addonRow")
    compare([addonRow.title, addonRow.meta], ["Install from GitHub", link])
    compare(content().rowCount, 1)
    keyClick(Qt.Key_Return)
    compare(svc.searches.length, 0)
    tryVerify(function() { return !field.activeFocus })
    compare([view.cursorActive, view.cursor], [true, 0])
    keyClick(Qt.Key_Return)
    compare(view.pages.length, 1)
    var page = findChild(view, "page").item
    compare([page.name, page.ref, page.link], ["", "", link])
    compare(json(svc.infoReads), json([link]))
    compare(page.page.title, link)
    verify(page.rows.every(function(l) { return l.primary !== "install" }), "nothing to install before the read")
    svc.addonInfo = { "selection": { "ref": link }, "failed": "", "data": { "name": "OmniCC", "ref": "gh:tullamods/OmniCC",
      "about": null, "aboutWhy": "", "latest": { "version": "11.2.8", "compat": { "retail": "likely", "era": "unlikely" } },
      "installed": [], "changelog": null, "changelogWhy": "" } }
    compare([page.page.title, page.page.name, page.page.ref], ["OmniCC", "OmniCC", "gh:tullamods/OmniCC"])
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick("i")
    compare(json(svc.runs[0]), json(["install", { "target": "retail", "ref": "gh:tullamods/OmniCC" }, "Install OmniCC", []]))
    compare(svc.runAddons[0], "OmniCC", "the page's name for its failure's words (omad-8c50i.85)")
    // `i` on the link row opens its page too: it never installs the text.
    keyClick(Qt.Key_Escape)
    compare(view.pages.length, 0)
    keyClick("i")
    compare(view.pages.length, 1)
    compare(svc.runs.length, 1)
  }

  // omad-8c50i.75: a pasted source no record or catalog names is titled by what its
  // source calls the project once read (the real binary's answer: `name` null,
  // `about.title` Skada), never by the pasted text, and shows no empty line under its
  // title; one whose read says no title at all keeps the pasted text, with none either.
  function test_a_pasted_source_nobody_named_is_titled_by_its_source() {
    var link = "https://github.com/Skada-Damage-Meter/Skada"
    view.openLink(link)
    var page = findChild(view, "page").item
    compare(page.page.title, link, "the pasted text until the read answers")
    verify(!findChild(page, "pageName").visible, "no empty line under it while reading")
    var read = Model.reduceInfo(JSON.parse(Fixtures.text("info-unnamed")))
    compare([read.name, read.about.title], ["", "Skada"], "the binary names nothing, its source Skada")
    svc.addonInfo = { "selection": { "ref": link }, "failed": "", "data": read }
    compare([page.page.title, page.page.name, page.page.ref], ["Skada", "", "gh:Skada-Damage-Meter/Skada"])
    compare(findChild(page, "pageTitle").text, "Skada")
    verify(!findChild(page, "pageName").visible, "no empty line under the title")
    // A read that names no title either: the pasted text, and still no empty line.
    var untitled = JSON.parse(JSON.stringify(read))
    untitled.about.title = ""
    svc.addonInfo = { "selection": { "ref": link }, "failed": "", "data": untitled }
    compare(findChild(page, "pageTitle").text, link)
    verify(!findChild(page, "pageName").visible, "no empty line under the pasted text")
  }

  // The box's keys (KEYMAP's field rows): Down and Up move the results' cursor while the
  // box keeps the keys; Esc leaves it with the text kept; Esc again clears the search.
  function test_down_and_up_move_the_results_and_esc_twice_clears() {
    searchReady({ "retail": "likely", "era": "no" })
    svc.search = { "selection": { "query": "damage meter", "target": "" }, "query": "damage meter", "skipped": [],
      "rows": [svc.search.rows[0], { "name": "Recount", "ref": "wowi:7000", "source": "wowi", "downloads": 2100000, "stars": null,
        "hints": { "retail": "yes", "era": "yes" } }] }
    var search = content()
    var field = findChild(search, "searchField")
    keyClick("s")
    tryVerify(function() { return field.activeFocus })
    view.cursorActive = false
    keyClick(Qt.Key_Down)
    compare([view.cursorActive, view.cursor], [true, 0])
    keyClick(Qt.Key_Down)
    compare(view.cursor, 1)
    verify(field.activeFocus, "the box keeps the keys")
    keyClick(Qt.Key_Up)
    compare(view.cursor, 0)
    compare(field.text, "damage meter")
    keyClick(Qt.Key_Escape)
    tryVerify(function() { return !field.activeFocus })
    compare([field.text, search.asked, search.rowCount], ["damage meter", "damage meter", 2])
    keyClick(Qt.Key_Escape)
    compare([field.text, search.asked, search.rowCount], ["", "", 0])
  }

  // The catalog `search --catalog` answers for a scope, reduced: Bartender4 fits both clients,
  // Questie only Classic Era, and WeakAuras (installed on Retail in listing()) only Retail.
  function catalogAnswer(scope) {
    var row = function(name, ref, hints) {
      return { "name": name, "ref": ref, "source": "catalog", "author": null, "summary": null, "downloads": null,
        "stars": null, "updatedAt": null, "hints": hints }
    }
    var all = [row("Bartender4", "gh:Nevcairiel/Bartender4", { "era": "yes", "retail": "yes" }),
      row("Questie", "gh:Questie/Questie", { "era": "yes", "retail": "no" }),
      row("WeakAuras", "gh:o/weakauras", { "era": "no", "retail": "yes" })]
    var rows = all.filter(function(r) { return !scope || r.hints[scope] !== "no" })
      .map(function(r) {
        var only = {}
        if (scope) only[scope] = r.hints[scope]
        return scope ? Object.assign({}, r, { "hints": only }) : r
      })
    return { "query": "", "rows": rows, "skipped": [] }
  }

  // An empty Search box browses the built-in catalog for the scope (1n2p.26): one read
  // per scope, the rows in their words, the installed ones last, and no caption above
  // them (omad-xdwy).
  function test_an_empty_search_box_browses_the_catalog_for_the_scope() {
    keyClick("3")
    var search = content()
    tryVerify(function() { return svc.catalogReads.indexOf("") !== -1 })
    var state = findChild(search, "viewState")
    compare(findChild(state, "stateEmpty").sentence, "Type a name, or paste a link from GitHub, WoWInterface, Tukui or WowAce.",
      "what to type until the catalog answers")
    svc.catalogs = { "": catalogAnswer("") }
    compare(json(search.rows.map(function(r) { return [r.name, r.meta.split(" · ")[0]] })), json([
      ["Bartender4", "Works on 2 of 2 clients"], ["Questie", "Works on 1 of 2 clients"], ["WeakAuras", "Works on 1 of 2 clients"]]))
    verify(!findChild(state, "stateEmpty").visible)
    compare(findChild(search, "browseHeader"), null, "no caption over the catalog")
    // No check mark (omad-8c50i.47): each name at its row's inset, its verdict first in words.
    waitForRendering(search)
    for (var i = 0; i < 3; i++) {
      var addonRow = findChild(row("searchRow", i), "addonRow")
      compare(findChild(addonRow, "glyph"), null, "row " + i + " has no glyph")
      compare(findChild(addonRow, "title").mapToItem(addonRow, 0, 0).x, Style.spacing.rowPaddingX, "row " + i + "'s name at the inset")
      verify(findChild(addonRow, "meta").text.indexOf("Works on") === 0, findChild(addonRow, "meta").text)
    }
    // Retail: its own read; WeakAuras, installed there, comes last.
    keyClick("t")
    keyClick("t")
    compare(view.filter, "retail")
    tryVerify(function() { return svc.catalogReads.indexOf("retail") !== -1 })
    svc.catalogs = { "": catalogAnswer(""), "retail": catalogAnswer("retail") }
    compare(json(search.rows.map(function(r) { return [r.name, r.chips.map(function(c) { return c.text })] })), json([
      ["Bartender4", []], ["WeakAuras", ["installed 5.19.2"]]]))
    compare(svc.searches.length, 0, "browsing asks no search")
  }

  // Typing replaces the catalog with live results; clearing the box brings it back, the
  // cursor at its top.
  function test_typing_leaves_the_catalog_and_clearing_returns_to_it() {
    svc.catalogs = { "": catalogAnswer("") }
    var field = searchBox()
    var search = content()
    compare(search.rowCount, 3)
    keyClick(Qt.Key_Down)
    keyClick(Qt.Key_Down)
    compare(view.cursor, 1)
    field.text = "damage meter"
    compare(search.rowCount, 0)
    tryVerify(function() { return svc.searches.length === 1 })
    svc.search = { "selection": { "query": "damage meter", "target": "" }, "query": "damage meter", "skipped": [],
      "rows": [{ "name": "Details!", "ref": "wowi:23056", "source": "wowi", "downloads": 515870, "stars": null, "hints": { "retail": "likely" } }] }
    compare(search.rows[0].name, "Details!")
    field.text = ""
    compare(search.rowCount, 3)
    compare(view.cursor, 0)
  }

  // A catalog row installs and opens its page exactly as a result does.
  function test_a_catalog_row_installs_and_opens_its_page_as_a_result_does() {
    svc.catalogs = { "": catalogAnswer(""), "era": catalogAnswer("era") }
    keyClick("t")
    compare(view.filter, "era")
    keyClick("3")
    var search = content()
    compare(json(search.rows.map(function(r) { return r.name })), json(["Bartender4", "Questie"]))
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick("i")
    compare(json(svc.runs[0]), json(["install", { "target": "era", "ref": "gh:Questie/Questie" }, "Install Questie", []]))
    keyClick(Qt.Key_Return)
    compare(view.pages.length, 1)
    var page = findChild(view, "page").item
    compare([page.name, page.ref], ["Questie", "gh:Questie/Questie"])
  }

  // ------------------------------------------------------------- Backups

  // `backup list` as the binary prints it: two backups on retail (the older one in use,
  // the newer verified), one on era.
  function backupsEnvelope(verifiedOld) {
    var backup = function(id, at, extra) {
      var b = { "id": id, "created_at": at, "captured_at": at, "kind": "manual", "trigger": null, "files": 412, "bytes": 15937536,
        "reflinked": "none", "client_running": false, "unsettled": 0, "consistency": "stable", "integrity": "metadata_only",
        "verified_at": null, "baseline": null, "restorable": true, "qualifying": true, "busy": false }
      for (var key in extra) b[key] = extra[key]
      return b
    }
    return { "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": "backup list", "exit_code": 0,
      "partial": false, "warnings": [], "commands": [],
      "data": { "targets": [
        { "target": { "id": "era" }, "auto": { "mode": "off", "capability": "supported", "last": null }, "bytes": 100, "free_bytes": 1073741824,
          "shown": 1, "total": 1, "backups": [backup("01ERA00000000000000000000A", "2099-12-31T23:00:00Z", {})] },
        { "target": { "id": "retail" }, "auto": { "mode": "daily", "capability": "supported", "last": { "at": "2099-12-31T21:00:00Z", "result": "created" } },
          "bytes": 31875072, "free_bytes": 227633266688, "shown": 2, "total": 2, "backups": [
            backup("01RET00000000000000000000B", "2099-12-31T22:00:00Z", { "integrity": "verified", "baseline": "capture" }),
            backup("01RET00000000000000000000A", "2099-12-30T00:00:00Z", { "busy": true, "consistency": "best_effort", "kind": "auto", "trigger": "post_session" })
          ] }
      ] } }
  }

  function backupsReady() {
    svc.backups = Model.reduceBackups(backupsEnvelope())
    view.nowMs = Date.parse("2100-01-01T00:00:00Z")
    keyClick("6")
    compare(view.view, "backups")
  }

  // 1n2p.31: `,` opens the settings sheet over the view; its keys change the setting under
  // the cursor, and each change goes out to the shell (BarWidget saves it), which hands
  // the settings back through the service.
  function test_comma_opens_the_settings_and_its_keys_change_them() {
    var requested = []
    view.settingRequested.connect(function(key, value) {
      requested.push([key, value])
      var next = Object.assign({}, svc.settings)
      next[key] = value
      svc.settings = next
    })
    keyClick(",")
    verify(view.settingsOpen)
    var sheet = findChild(view, "settings")
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    compare(sheet.choice, 0)
    // Behind it the frame does nothing.
    keyClick("2")
    compare(view.view, "updates")
    keyClick(Qt.Key_Return)
    keyClick("l")
    keyClick("h")
    compare(json(requested), json([["panelWidth", 620], ["panelWidth", 640], ["panelWidth", 620]]))
    compare(findChild(findChild(sheet, "setting_panelWidth"), "settingValue").text, "‹ 620 px ›")
    keyClick("j")
    keyClick("j")
    verify(findChild(findChild(sheet, "setting_autoCheck"), "settingAbout").visible)
    keyClick(Qt.Key_Space)
    compare(json(requested[requested.length - 1]), json(["autoCheck", "Off"]))
    // The binary (the last of the panel's): Enter opens its box, Enter there saves, the
    // sheet keeps the keys after.
    var binary = Model.PANEL_SETTING_KEYS.indexOf("binary")
    while (sheet.choice < binary) keyClick("j")
    compare(sheet.choice, binary)
    compare(findChild(sheet, "settingEdit"), null, "no box before one is opened")
    keyClick(Qt.Key_Return)
    var field = findChild(sheet, "settingEdit")
    tryVerify(function() { return field.activeFocus })
    // The box is in the binary's own row (omad-8c50i.41), holding its value (empty, said
    // in words), and the row still says what it does; the foot line has the box's keys.
    var binaryRow = findChild(sheet, "setting_binary")
    verify(within(field, binaryRow), "the box is in its row")
    compare([field.text, field.placeholderText], ["", "the one on your PATH"])
    verify(findChild(binaryRow, "settingAbout").visible)
    compare(findChild(binaryRow, "settingEditHelp").text, "Type a full path, then Enter. Esc keeps the one before.")
    compare(findChild(sheet, "referenceNote").text, "Enter to save · Esc keeps the one before")
    keyClick("/")
    keyClick("x")
    keyClick(Qt.Key_Return)
    compare(json(requested[requested.length - 1]), json(["binary", "/x"]))
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    compare(findChild(findChild(sheet, "setting_binary"), "settingValue").text, "/x")
    compare(findChild(sheet, "settingEdit"), null, "the box goes once saved")
    compare(findChild(sheet, "referenceNote").text, Model.copy("settings.keys"))
    // Esc closes it; the frame has the keys again.
    keyClick(Qt.Key_Escape)
    verify(!view.settingsOpen)
    tryVerify(function() { return findChild(view, "keyCatcher").activeFocus })
  }

  // 1n2p.31: the settings sheet's Clients. A name typed and run through its template by
  // the client's key (else its id); the default client stepped (`targets default`); Scan
  // for clients; Add a client by its folder is typed in its own row (omad-8c50i.55): the
  // sheet stays open, and no page opens.
  function test_the_settings_clients_rename_choose_the_default_scan_and_add() {
    keyClick(",")
    var sheet = findChild(view, "settings")
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    var at = function(key) {
      for (var i = 0; i < sheet.rows.length; i++) if (sheet.rows[i].key === key) return i
      return -1
    }
    sheet.choice = at("name:retail")
    keyClick(Qt.Key_Return)
    compare(sheet.editing, "name:retail")
    var field = findChild(sheet, "settingEdit")
    tryVerify(function() { return field.activeFocus })
    compare(field.text, "Retail")
    field.text = " My main "
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[svc.runs.length - 1]), json(["config_client_name", { "target": "retail", "name": "My main" }, "Rename Retail"]))
    compare(json(words(svc.runs[svc.runs.length - 1])), json(["config", "set", "targets.retail.name", "--", "My main"]))
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    sheet.choice = at("default")
    keyClick("l")
    compare(json(svc.runs[svc.runs.length - 1]), json(["targets_default", { "target": "era" }, "Default client: Classic Era"]))
    // An action acts on Enter only: h and l pass over it.
    sheet.choice = at("rescan")
    keyClick("l")
    compare(svc.rescans, 0)
    keyClick(Qt.Key_Return)
    compare(svc.rescans, 1)
    // h passes over the folder's row; Enter (or l, or a click) opens its box.
    sheet.choice = at("add")
    keyClick("h")
    compare(sheet.editing, "")
    keyClick(Qt.Key_Return)
    compare(sheet.editing, "add")
    verify(view.settingsOpen, "the sheet stays open")
    compare(view.pages.length, 0, "no page opens")
    var box = findChild(sheet, "settingEdit")
    tryVerify(function() { return box.activeFocus })
    verify(within(box, findChild(sheet, "setting_add")), "the box is in its row")
  }

  // ---- Add a client by its folder, typed in its row (omad-8c50i.55)

  // The add row's box, opened by Enter, with the keys.
  function openAddBox(sheet) {
    sheet.choice = settingsAt(sheet, "add")
    keyClick(Qt.Key_Return)
    compare(sheet.editing, "add")
    var field = findChild(sheet, "settingEdit")
    tryVerify(function() { return field !== null && field.activeFocus }, 1000, "the box has the keys")
    return field
  }

  // The add row's lines under its box: `[the path's own problem, the add's outcome]`, ""
  // for a line not shown.
  function addLines(sheet) {
    var row = findChild(sheet, "setting_add")
    var error = findChild(row, "settingError")
    var outcome = findChild(row, "settingOutcome")
    return [error.visible ? error.text : "", outcome.visible ? outcome.text : ""]
  }

  // Enter on the row opens a box inside it, in view, with the keys: its example as the
  // placeholder, the instruction under it, Add beside it, and the foot line's own keys.
  // The sheet stays open and no page opens. A path that is none says why under the box
  // and runs nothing; a Windows path says what it is; "~/" is the session's home.
  function test_add_a_client_by_its_folder_is_typed_in_its_row() {
    sevenClients()
    var sheet = openSheet()
    var runs = svc.runs.length
    var row = findChild(sheet, "setting_add")
    var field = openAddBox(sheet)
    verify(within(field, row), "the box is in its row")
    verify(view.settingsOpen, "the sheet stays open")
    compare(view.pages.length, 0, "no page opens")
    compare(view.panelState.sheet, "settings")
    compare([field.text, field.placeholderText], ["", "~/Games/World of Warcraft"])
    compare(findChild(row, "settingEditHelp").text, "The game's folder, with Wow.exe (or WowClassic.exe) and its Interface folder in it, "
      + "or the one above _retail_ and _classic_. Type it from / or ~/, then Enter.")
    verify(findChild(row, "settingAbout").visible, "the row still says what it is for")
    var add = findChild(row, "settingSave")
    compare([add.text, add.Accessible.name], ["Add", "Add a client by its folder"])
    compare(findChild(sheet, "referenceNote").text, "Enter to add · Esc closes the box")
    laidOut()
    tryVerify(function() { return inSheetView(sheet, row) }, 1000, "the row is shown whole, its box with it")
    compare(findAll(sheet, "settingEdit").length, 1, "no box but this row's")
    // Not a whole path: said under the box, which stays open with what was typed.
    field.text = "Games/wow"
    keyClick(Qt.Key_Return)
    compare(addLines(sheet), ["Type the whole path, from / or ~/.", ""])
    compare([svc.runs.length, sheet.editing, field.text], [runs, "add", "Games/wow"])
    laidOut()
    var error = findChild(row, "settingError")
    verify(error.mapToItem(row, 0, 0).y >= field.mapToItem(row, 0, field.height).y, "said under the box")
    // Nothing typed.
    field.text = "  "
    keyClick(Qt.Key_Return)
    compare(addLines(sheet), ["Type the folder's path first.", ""])
    // A Windows path, as a guide writes one.
    field.text = "C:\\Games\\WoW"
    keyClick(Qt.Key_Return)
    compare(addLines(sheet), ["That's a Windows path. Type where the game's folder is on Linux, inside Wine's drive_c folder.", ""])
    compare(svc.runs.length, runs, "nothing ran")
    // "~/" is the session's home: the add runs, and the row says so while it does.
    field.text = "~/pserver"
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, runs + 1)
    compare(json(svc.runs[runs]), json(["targets_add", { "path": "/home/fixture/pserver" }, "Add a client"]))
    compare(json(words(svc.runs[runs])), json(["targets", "add", "--", "/home/fixture/pserver"]))
    compare(addLines(sheet), ["", "Adding…"])
    compare(outcomeOf(sheet, "add").slice(0, 4), [true, "Adding…", false, false], "running: dim words, no glyph")
    compare(json(view.panelState.settingsOutcome), json({ "key": "add", "state": "running", "text": "Adding…" }))
    compare([sheet.editing, field.text], ["add", "~/pserver"], "the box stays, holding the path, while the add runs")
    // Enter, or Add, while it runs: nothing more.
    keyClick(Qt.Key_Return)
    add.clicked()
    compare(svc.runs.length, runs + 1)
    compare(addLines(sheet), ["", "Adding…"])
    // A folder with no client: the CLI's words under the box, which keeps the path.
    var noClient = "No game client in that folder. Choose the folder the game is installed in: the one with Wow.exe and Interface beside it, "
      + "or the Battle.net folder."
    svc.runDone(false, noClient, "failed")
    compare(outcomeOf(sheet, "add"), [true, noClient, true, true, 0xF0028, String(sheet.urgent)])
    compare([sheet.editing, field.text], ["add", "~/pserver"], "the box keeps the path")
    verify(field.activeFocus, "and the keys")
    laidOut()
    var said = findChild(row, "settingOutcome")
    verify(said.mapToItem(row, 0, 0).y >= field.mapToItem(row, 0, field.height).y, "said under the box")
    tryVerify(function() { return inSheetView(sheet, row) }, 1000, "the row is still shown whole")
    // A path that is none, typed after it: one line under the box, the path's own.
    field.text = "pserver"
    keyClick(Qt.Key_Return)
    compare(addLines(sheet), ["Type the whole path, from / or ~/.", ""])
    compare(view.panelState.settingsOutcome, null)
    // A file manager's copied location and a terminal's quoted path are the folder.
    field.text = "file:///home/fixture/Games/World%20of%20Warcraft"
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[svc.runs.length - 1]), json(["targets_add", { "path": "/home/fixture/Games/World of Warcraft" }, "Add a client"]))
    compare(addLines(sheet), ["", "Adding…"])
    svc.runDone(false, noClient, "failed")
    field.text = "'/home/fixture/Games/World of Warcraft'"
    keyClick(Qt.Key_Return)
    compare(json(words(svc.runs[svc.runs.length - 1])), json(["targets", "add", "--", "/home/fixture/Games/World of Warcraft"]))
    compare(svc.runs.length, runs + 3)
  }

  // A folder that holds a client closes the box: the row says what was added, the new
  // client's rows appear above it, and the cursor stays on the row. A client known
  // already closes it too, and says so.
  function test_a_client_added_from_its_row_closes_the_box_and_says_so_in_the_row() {
    var sheet = openSheet()
    var field = openAddBox(sheet)
    field.text = "~/pserver"
    keyClick(Qt.Key_Return)
    var before = settingsAt(sheet, "add")
    svc.runDone(true, "Added Wrath 3.3.5a private server", "ok")
    compare(sheet.editing, "", "the box closes")
    compare(findAll(sheet, "settingEdit").length, 0)
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus }, 1000, "the sheet has the keys again")
    compare(outcomeOf(sheet, "add"), [true, "Added Wrath 3.3.5a private server", true, true, 0xF05E0, String(sheet.accent)])
    compare(findChild(sheet, "setting_add").Accessible.name, "Add a client by its folder. Added Wrath 3.3.5a private server")
    compare(findChild(sheet, "referenceNote").text, Model.copy("settings.keys"))
    // The scan after the add lists the client: its rows above, the cursor still on Add.
    svc.targets = svc.targets.concat([Object.assign({}, svc.targets[0],
      { "id": "wrath", "displayName": "Wrath 3.3.5a private server", "missing": false, "isDefault": false })])
    verify(settingsAt(sheet, "name:wrath") !== -1, "the new client's name row")
    verify(settingsAt(sheet, "add") > before, "the add row moved down")
    compare(sheet.choice, settingsAt(sheet, "add"), "the cursor stays on its row")
    compare(outcomeOf(sheet, "add").slice(0, 2), [true, "Added Wrath 3.3.5a private server"])
    compare(view.pages.length, 0)
    verify(view.settingsOpen)
    // Opened again, the box is empty: the path added is not kept.
    keyClick(Qt.Key_Return)
    field = findChild(sheet, "settingEdit")
    tryVerify(function() { return field !== null && field.activeFocus })
    compare(field.text, "")
    // A client omaddons knows already: the box closes, and the row says so.
    field.text = "/games/retail"
    keyClick(Qt.Key_Return)
    svc.runDone(true, "Nothing new to add: omaddons knows this client already", "ok")
    compare(sheet.editing, "")
    compare(outcomeOf(sheet, "add").slice(0, 2), [true, "Nothing new to add: omaddons knows this client already"])
  }

  // While another change runs, Enter or Add says so under the box and runs nothing. Esc
  // closes the box and runs nothing; Esc while its add runs closes the box, and the row
  // then says how the add ended, a box opened again since left as it is.
  function test_add_a_client_refused_while_busy_and_esc_while_it_runs() {
    var sheet = openSheet()
    var runs = svc.runs.length
    var field = openAddBox(sheet)
    // Esc: the box closes, nothing ran, the sheet stays.
    field.text = "/srv/wow"
    keyClick(Qt.Key_Escape)
    compare([sheet.editing, svc.runs.length, sheet.opened], ["", runs, true])
    compare(addLines(sheet), ["", ""])
    // Busy: said under the box, which stays with its path.
    field = openAddBox(sheet)
    compare(field.text, "", "what was typed before Esc is gone")
    field.text = "/srv/wow"
    svc.action = { "label": "Update all", "current": 1, "total": 4, "message": "retail: download 1/4" }
    keyClick(Qt.Key_Return)
    compare(addLines(sheet), ["", "Another change is running. Try this again when it ends."])
    compare([svc.runs.length, sheet.editing, field.text], [runs, "add", "/srv/wow"])
    findChild(findChild(sheet, "setting_add"), "settingSave").clicked()
    compare(svc.runs.length, runs, "Add runs nothing either")
    svc.action = null
    // The change ended: Enter adds.
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, runs + 1)
    compare(addLines(sheet), ["", "Adding…"])
    // Esc while it runs: the box closes, the row still says it is adding, then how it ended.
    var first = svc.runDone
    keyClick(Qt.Key_Escape)
    compare(sheet.editing, "")
    verify(sheet.opened, "Esc in the box closes the box, not the sheet")
    compare(outcomeOf(sheet, "add").slice(0, 2), [true, "Adding…"])
    // Enter on the row while its add runs opens the box again; Enter there adds nothing more.
    field = openAddBox(sheet)
    field.text = "/srv/other"
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, runs + 1)
    // The first add ends well: its line, and the box opened since stays with its text.
    first(true, "Added Wrath 3.3.5a private server", "ok")
    compare(outcomeOf(sheet, "add").slice(0, 2), [true, "Added Wrath 3.3.5a private server"])
    compare([sheet.editing, findChild(sheet, "settingEdit").text], ["add", "/srv/other"])
    // Esc, then an add that fails after its box closed: said on the row.
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, runs + 2)
    keyClick(Qt.Key_Escape)
    svc.runDone(false, "No game client in that folder.", "failed")
    compare(outcomeOf(sheet, "add"), [true, "No game client in that folder.", true, true, 0xF0028, String(sheet.urgent)])
    compare(sheet.editing, "")
  }

  // The row finished with the mouse alone: a click opens its box, Add adds, a click on the
  // row puts the keys back in the box, and a click on another row closes it, nothing run.
  function test_add_a_client_by_its_folder_with_the_mouse_alone() {
    var sheet = openSheet()
    var runs = svc.runs.length
    var row = findChild(sheet, "setting_add")
    laidOut()
    tryVerify(function() { return inSheetView(sheet, row) })
    mouseClick(findChild(row, "settingLabel"))
    compare(sheet.editing, "add")
    compare(sheet.choice, settingsAt(sheet, "add"))
    verify(view.settingsOpen)
    compare(view.pages.length, 0)
    var field = findChild(row, "settingEdit")
    tryVerify(function() { return field !== null && field.activeFocus })
    field.text = "/srv/pserver"
    var add = findChild(row, "settingSave")
    verify(within(add, row))
    laidOut()
    mouseClick(add)
    compare(json(svc.runs[svc.runs.length - 1]), json(["targets_add", { "path": "/srv/pserver" }, "Add a client"]))
    compare(svc.runs.length, runs + 1)
    compare(addLines(sheet), ["", "Adding…"])
    // The keys elsewhere; a click on the row, off its box, puts them back in it.
    findChild(sheet, "sheetKeys").forceActiveFocus()
    mouseClick(findChild(row, "settingLabel"))
    compare(sheet.editing, "add")
    tryVerify(function() { return field.activeFocus })
    svc.runDone(false, "No game client in that folder.", "failed")
    compare([sheet.editing, field.text], ["add", "/srv/pserver"])
    // A click on another row closes the box; that row does what it does.
    var rescan = findChild(sheet, "setting_rescan")
    laidOut()
    mouseClick(findChild(rescan, "settingLabel"))
    compare(sheet.editing, "")
    compare(svc.rescans, 1)
    compare(svc.runs.length, runs + 1)
  }

  // ---- Browse beside the folder's box (omad-8c50i.70)

  // Browse shows after Add only where the shell's panel can step aside for the chooser.
  // A click and Ctrl+O ask the service's chooser, the row waiting meanwhile; a folder
  // picked fills the box and is added as Enter adds it; a cancel leaves the box as it was,
  // with no line; a chooser that never opened says so, and Browse goes.
  function test_browse_picks_the_folder_and_adds_it() {
    var sheet = openSheet()
    var runs = svc.runs.length
    var row = findChild(sheet, "setting_add")
    var field = openAddBox(sheet)
    var browse = findChild(row, "settingBrowse")
    verify(!browse.visible, "no Browse on a shell that can't step aside")
    compare(findChild(sheet, "referenceNote").text, "Enter to add · Esc closes the box", "nor its key in the foot line")
    keyClick(Qt.Key_O, Qt.ControlModifier)
    compare(svc.picks, 0, "and Ctrl+O does nothing")
    view.shellYields = true
    verify(browse.visible)
    compare([browse.text, browse.Accessible.name], ["Browse", "Choose the folder in a window"])
    compare(findChild(sheet, "referenceNote").text, "Enter to add · Ctrl+O to browse · Esc closes the box")
    var add = findChild(row, "settingSave")
    laidOut()
    verify(within(browse, row))
    verify(browse.x > add.x, "after Add")
    field.text = "/srv/typed"
    // A click: the chooser asked, the row waiting.
    mouseClick(browse)
    compare(svc.picks, 1)
    compare(addLines(sheet), ["", "Waiting for the folder window…"])
    mouseClick(browse)
    compare(svc.picks, 1, "one chooser at a time")
    // Closed with no folder: no line, the box as it was.
    svc.answerPick("", "none")
    compare(addLines(sheet), ["", ""])
    compare([sheet.editing, field.text, svc.runs.length], ["add", "/srv/typed", runs])
    // Ctrl+O in the box, then a folder picked: in the box, and added at once.
    field.forceActiveFocus()
    keyClick(Qt.Key_O, Qt.ControlModifier)
    compare(svc.picks, 2)
    compare(addLines(sheet), ["", "Waiting for the folder window…"])
    svc.answerPick("/home/fixture/pserver", "")
    compare(field.text, "/home/fixture/pserver")
    compare(json(svc.runs[svc.runs.length - 1]), json(["targets_add", { "path": "/home/fixture/pserver" }, "Add a client"]))
    compare(addLines(sheet), ["", "Adding…"])
    // A folder with no client: said under the box, which keeps the path picked.
    svc.runDone(false, "No game client in that folder.", "failed")
    compare([sheet.editing, field.text], ["add", "/home/fixture/pserver"])
    // A folder picked that is no path a box takes is said as a typed one is.
    keyClick(Qt.Key_O, Qt.ControlModifier)
    svc.answerPick("Games/wow", "")
    compare(addLines(sheet), ["Type the whole path, from / or ~/.", ""])
    compare(svc.runs.length, runs + 1)
    // A chooser that never opened: said in the row, the box kept, Browse gone.
    keyClick(Qt.Key_O, Qt.ControlModifier)
    compare(svc.picks, 4)
    svc.answerPick("", "failed")
    compare(outcomeOf(sheet, "add").slice(0, 2), [true, "The folder window didn't open. Type the folder's path instead."])
    compare([sheet.editing, field.text], ["add", "Games/wow"])
    verify(!view.canPick)
    verify(!browse.visible, "Browse goes for the session")
    compare(findChild(sheet, "referenceNote").text, "Enter to add · Esc closes the box", "and its key from the foot line")
    keyClick(Qt.Key_O, Qt.ControlModifier)
    compare(svc.picks, 4, "and Ctrl+O does nothing")
  }

  // omad-8c50i.94: in the bar's panel, zoomed (`z`), Browse in Settings, by its click and
  // by what Ctrl+O runs, steps the panel down to its own size while the chooser is open,
  // the sheet and its box kept; once a folder is picked the panel fills the screen again
  // and the folder is added, as when not zoomed.
  function test_browse_while_zoomed_steps_the_panel_down_and_zooms_it_again() {
    var bar = openInBar()
    var frame = findChild(bar, "view")
    var panel = findChild(bar, "panel")
    verify(frame.shellYields && frame.canPick, "this shell's panel can step aside")
    var zoomedWidth = function() { return panel.fittedContentWidth(999999) }
    for (var how of ["click", "keys"]) {
      frame.zoomed = true
      compare(panel.contentWidth, zoomedWidth(), how + ": zoomed")
      frame.settingsOpen = true
      var sheet = findChild(frame, "settings")
      tryVerify(function() { return sheet.opened }, 1000)
      sheet.choice = settingsAt(sheet, "add")
      sheet.choose(sheet.choice)
      compare(sheet.editing, "add", how + ": the box open")
      var row = findChild(sheet, "setting_add")
      var field = findChild(row, "settingEdit")
      if (how === "click") {
        laidOut()
        mouseClick(findChild(row, "settingBrowse"))
      } else {
        // What Ctrl+O in the box runs (its key is test_browse_picks_the_folder_and_adds_it's:
        // the stub panel here hands the keys to the sheet, not the box).
        verify(sheet.browse(sheet.editRow))
      }
      compare(svc.picks, how === "click" ? 1 : 2, how + ": the chooser asked")
      compare([frame.zoomed, panel.yielding, sheet.opened, sheet.editing], [false, true, true, "add"],
        how + ": its own size while the chooser is open, the box kept")
      verify(panel.contentWidth < zoomedWidth(), how + ": the panel no wider than its own width")
      var runs = svc.runs.length
      svc.answerPick("/home/fixture/pserver" + how, "")
      compare([frame.zoomed, panel.yielding, panel.contentWidth], [true, false, zoomedWidth()], how + ": zoomed again")
      compare(json(svc.runs.slice(runs)), json([["targets_add", { "path": "/home/fixture/pserver" + how }, "Add a client"]]),
        how + ": the folder added")
      svc.runDone(true, "Added a client", "ok")
      frame.settingsOpen = false
    }
  }

  // At 540 and 400 px, Browse sits after Add on Add's line, nothing cut or overlapped:
  // beside a box still wide enough to type in, or both under it where it would not be.
  function test_browse_sits_after_add_at_540_and_400() {
    view.shellYields = true
    var widths = [540, 400]
    for (var i = 0; i < widths.length; i++) {
      view.width = widths[i]
      var sheet = openSheet()
      var row = findChild(sheet, "setting_add")
      var field = openAddBox(sheet)
      laidOut()
      var add = findChild(row, "settingSave")
      var browse = findChild(row, "settingBrowse")
      var at = widths[i] + " px"
      verify(browse.visible, at)
      compare(browse.y, add.y, at + ": on Add's line")
      verify(browse.x >= add.x + add.width, at + ": after Add")
      verify(within(browse, row) && within(add, row) && within(field, row), at + ": nothing cut")
      var box = field.parent
      if (box.stacked) {
        verify(add.mapToItem(row, 0, 0).y >= field.mapToItem(row, 0, field.height).y, at + ": under the box")
      } else {
        verify(add.mapToItem(row, 0, 0).x >= field.mapToItem(row, field.width, 0).x, at + ": beside the box")
        verify(field.width >= Style.space(160), at + ": a box still wide enough to type in")
      }
      keyClick(Qt.Key_Escape)
      tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus }, 1000, at + ": the box closed")
      keyClick(Qt.Key_Escape)
      tryVerify(function() { return !view.settingsOpen }, 1000, at + ": the sheet closed")
    }
  }

  // A client named at length (the CLI keeps a name of 200 characters) can be renamed: the
  // label naming it is cut to the recorded reason's bound, never refused.
  function test_a_client_named_at_length_can_be_renamed() {
    var long = new Array(201).join("R")
    svc.targets = [svc.targets[0], Object.assign({}, svc.targets[1], { "displayName": long })]
    keyClick(",")
    var sheet = findChild(view, "settings")
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    for (var i = 0; i < sheet.rows.length; i++) if (sheet.rows[i].key === "name:retail") sheet.choice = i
    keyClick(Qt.Key_Return)
    var field = findChild(sheet, "settingEdit")
    tryVerify(function() { return field.activeFocus })
    compare(field.text, long)
    field.text = "Retail"
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[svc.runs.length - 1]), json(["config_client_name", { "target": "retail", "name": "Retail" }, "Rename " + long]))
    compare(json(words(svc.runs[svc.runs.length - 1])), json(["config", "set", "targets.retail.name", "--", "Retail"]))
  }

  // Seven clients, enough that the settings sheet's body scrolls.
  function sevenClients() {
    var many = []
    for (var i = 0; i < 7; i++) {
      many.push(Object.assign({}, svc.targets[0], { "id": "c" + i, "displayName": "Client " + i, "clientDir": "/games/c" + i,
        "isDefault": i === 0 }))
    }
    svc.targets = many
  }

  function settingsAt(sheet, key) {
    for (var i = 0; i < sheet.rows.length; i++) if (sheet.rows[i].key === key) return i
    return -1
  }

  // omad-8c50i.41: with clients enough that the sheet scrolls, the last client's name row
  // opens its box in that row, brought into view, holding the name; the row keeps what it
  // says. A refresh that builds the rows again keeps what was typed, and the keys; Esc
  // closes it and keeps the name before.
  function test_a_typed_row_is_edited_in_its_own_row_in_view() {
    sevenClients()
    keyClick(",")
    var sheet = findChild(view, "settings")
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    var body = findChild(sheet, "sheetBody")
    tryVerify(function() { return body.contentHeight > body.height + 100 }, 1000, "the body scrolls")
    var runs = svc.runs.length
    sheet.choice = settingsAt(sheet, "name:c6")
    var row = findChild(sheet, "setting_name:c6")
    verify(!inSheetView(sheet, row), "the row starts out of view")
    keyClick(Qt.Key_Return)
    compare(sheet.editing, "name:c6")
    var field = findChild(sheet, "settingEdit")
    tryVerify(function() { return field.activeFocus })
    verify(within(field, row), "the box is in its row")
    compare([field.text, field.placeholderText], ["Client 6", "the built-in name"])
    laidOut()
    tryVerify(function() { return inSheetView(sheet, row) }, 1000, "the row is shown whole, its box with it")
    verify(row.height > findChild(row, "settingEditor").height + findChild(row, "settingLine").height, "the row holds its box")
    verify(!findChild(row, "settingValue").visible, "the box takes the value's place")
    verify(findChild(row, "settingAbout").visible)
    compare(findChild(row, "settingEditHelp").text,
      "Type its name, then Enter. Empty brings back the built-in name, and Esc keeps this one.")
    compare(findAll(sheet, "settingEdit").length, 1, "no box but the edited row's")
    // A status read lands: the rows are built again, the box with them, holding what was
    // typed and the keys.
    keyClick(Qt.Key_End)
    keyClick("x")
    svc.targets = svc.targets.slice()
    tryVerify(function() { var f = findChild(sheet, "settingEdit"); return f !== null && f.activeFocus && f.text === "Client 6x" },
      1000, "the box made again keeps the text and the keys")
    verify(within(findChild(sheet, "settingEdit"), findChild(sheet, "setting_name:c6")))
    compare(findAll(sheet, "settingEdit").length, 1)
    // Esc keeps the name before.
    keyClick(Qt.Key_Escape)
    compare([sheet.editing, svc.runs.length], ["", runs])
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    compare(findAll(sheet, "settingEdit").length, 0)
    verify(sheet.opened, "Esc in the box closes the box, not the sheet")
  }

  // omad-8c50i.41: anything but a full path or nothing says what a path is under the
  // box, which stays open with what was typed; empty saves the one on PATH.
  function test_a_typed_path_that_is_not_one_is_said_under_its_box() {
    var requested = []
    view.settingRequested.connect(function(key, value) { requested.push([key, value]) })
    keyClick(",")
    var sheet = findChild(view, "settings")
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    sheet.choice = settingsAt(sheet, "binary")
    keyClick(Qt.Key_Return)
    var field = findChild(sheet, "settingEdit")
    tryVerify(function() { return field.activeFocus })
    keyClick("o")
    keyClick("m")
    keyClick(Qt.Key_Return)
    var row = findChild(sheet, "setting_binary")
    var error = findChild(row, "settingError")
    compare([requested.length, sheet.editing, field.text], [0, "binary", "om"])
    laidOut()
    verify(error.visible)
    compare(error.text, "A full path starts with /. Empty runs the one on your PATH.")
    verify(error.mapToItem(row, 0, 0).y >= field.mapToItem(row, 0, field.height).y, "said under the box")
    verify(field.activeFocus, "the box keeps the keys")
    field.text = ""
    keyClick(Qt.Key_Return)
    compare(json(requested), json([["binary", ""]]))
    compare(sheet.editing, "")
  }

  // omad-8c50i.41: the sheet finished with the mouse alone. A click on the binary opens
  // its box; a click on its row again puts the keys back in the box; Save does what
  // Enter does; hover never moves the cursor off the edited row; a click on another row
  // closes the box with the value before kept, and that row does what it does.
  function test_a_typed_row_is_edited_with_the_mouse_alone() {
    var requested = []
    view.settingRequested.connect(function(key, value) {
      requested.push([key, value])
      var next = Object.assign({}, svc.settings)
      next[key] = value
      svc.settings = next
    })
    keyClick(",")
    var sheet = findChild(view, "settings")
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    var binary = settingsAt(sheet, "binary")
    var row = findChild(sheet, "setting_binary")
    laidOut()
    tryVerify(function() { return inSheetView(sheet, row) })
    mouseClick(findChild(row, "settingLabel"))
    compare(sheet.editing, "binary")
    compare(sheet.choice, binary)
    var field = findChild(row, "settingEdit")
    tryVerify(function() { return field !== null && field.activeFocus })
    // The keys elsewhere; a click on the row, off its box, puts them back in it.
    laidOut()
    findChild(sheet, "sheetKeys").forceActiveFocus()
    mouseClick(findChild(row, "settingLabel"))
    compare(sheet.editing, "binary")
    tryVerify(function() { return field.activeFocus })
    // The pointer over the row above moves no cursor while the box is open.
    var above = findChild(sheet, "setting_notifyWhilePlaying")
    mouseMove(above, 30, above.height / 2)
    mouseMove(above, 60, above.height / 2)
    compare(sheet.choice, binary)
    keyClick("/")
    keyClick("o")
    keyClick("p")
    keyClick("t")
    var save = findChild(row, "settingSave")
    verify(within(save, row))
    compare(save.Accessible.name, "Save omaddons binary")
    laidOut()
    tryVerify(function() { return inSheetView(sheet, save) })
    mouseClick(save)
    compare(json(requested), json([["binary", "/opt"]]))
    compare(sheet.editing, "")
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    // Again, then a click on the row above: the box closes unsaved, and that switch flips.
    laidOut()
    row = findChild(sheet, "setting_binary")
    mouseClick(findChild(row, "settingLabel"))
    compare(sheet.editing, "binary")
    field = findChild(row, "settingEdit")
    tryVerify(function() { return field.activeFocus })
    compare(field.text, "/opt")
    keyClick("x")
    laidOut()
    above = findChild(sheet, "setting_notifyWhilePlaying")
    tryVerify(function() { return inSheetView(sheet, above) })
    mouseClick(findChild(above, "settingLabel"))
    compare(sheet.editing, "")
    compare(json(requested.slice(1).map(function(r) { return r[0] })), json(["notifyWhilePlaying"]))
    compare(svc.settings.binary, "/opt", "the value before is kept")
    compare(sheet.choice, settingsAt(sheet, "notifyWhilePlaying"))
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
  }

  // omad-r0to: the GitHub section (the token's state, the gh login, forgetting it, the
  // command to set one in a terminal) and the sheet's last line, config.toml in the
  // player's editor through its builder only.
  function test_the_settings_github_section_and_config_toml() {
    svc.github = { "configured": true, "source": "file" }
    svc.config = { "settings": {}, "path": "/home/fixture/.config/omaddons/config.toml", "exists": true }
    keyClick(",")
    var sheet = findChild(view, "settings")
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    var at = function(key) {
      for (var i = 0; i < sheet.rows.length; i++) if (sheet.rows[i].key === key) return i
      return -1
    }
    // The token's state, a row like the others (omad-8c50i.54): its label, its value.
    compare([sheet.rows[at("github:state")].label, sheet.rows[at("github:state")].text], ["GitHub token", "saved"])
    sheet.choice = at("github:from_gh")
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[svc.runs.length - 1]), json(["auth_from_gh", {}, "Use the gh login for GitHub"]))
    compare(json(words(svc.runs[svc.runs.length - 1])), json(["auth", "github", "--from-gh"]))
    sheet.choice = at("github:clear")
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[svc.runs.length - 1]), json(["auth_clear", {}, "Forget the GitHub token"]))
    // Setting one by hand: the command copied, the token for standard input only.
    sheet.choice = at("github:set")
    keyClick(Qt.Key_Return)
    compare(svc.copies[svc.copies.length - 1], Model.GITHUB_SET_COMMAND)
    compare(findChild(findChild(sheet, "setting_github:set"), "settingValue").text, "Copied: run it in a terminal")
    // wl-copy missing (omad-phcg): the row says nothing was copied.
    svc.copyOk = false
    keyClick(Qt.Key_Return)
    compare(svc.copies[svc.copies.length - 1], Model.GITHUB_SET_COMMAND)
    compare(findChild(findChild(sheet, "setting_github:set"), "settingValue").text, "Couldn't copy (wl-copy is missing)")
    // config.toml, where `config` said, in the player's editor through Omarchy's own
    // launcher, run by the service so that a missing one is said (omad-8c50i.16).
    Quickshell.resetDetachedCommands()
    sheet.choice = at("other:config")
    var configValue = findChild(findChild(sheet, "setting_other:config"), "settingValue")
    keyClick(Qt.Key_Return)
    compare(json(svc.editorLaunches), json([["omarchy-launch-editor", "/home/fixture/.config/omaddons/config.toml"]]))
    compare(json(Quickshell.detachedCommands), json([]), "never detached, so a start is known")
    compare(configValue.text, "", "an editor that opens needs no word")
    // The launcher missing: the row's outcome line says so until the sheet closes
    // (omad-8c50i.54), and its value reads as before.
    var configOutcome = findChild(findChild(sheet, "setting_other:config"), "settingOutcome")
    svc.editorOk = false
    keyClick(Qt.Key_Return)
    compare(svc.editorLaunches.length, 2)
    compare([configOutcome.visible, configOutcome.text, configValue.text],
      [true, "Couldn't open config.toml (omarchy-launch-editor is missing)", ""])
    // Choosing the row, as its click does, is the same as Enter; the line goes once the
    // editor started.
    svc.editorOk = true
    sheet.choose(at("other:config"))
    compare(svc.editorLaunches.length, 3)
    compare([configOutcome.visible, configValue.text], [false, ""])
    // A token from the environment: only its state, nothing here would change it.
    svc.github = { "configured": true, "source": "env" }
    compare([sheet.rows[at("github:state")].label, sheet.rows[at("github:state")].text, at("github:from_gh"), at("github:clear")],
      ["GitHub token", "from OMADDONS_GITHUB_TOKEN", -1, -1])
  }

  // omad-8c50i.45: a control that opens a window of its own (the editor, the browser,
  // the file manager) closes the panel, which would cover that window and take its first
  // click. How many times the frame asked to close, counted.
  function closes() {
    var count = { "n": 0 }
    view.closeRequested.connect(function() { count.n++ })
    return count
  }

  // Settings open on "Open config.toml", brought into view.
  function openConfigRow() {
    svc.config = { "settings": {}, "path": "/home/fixture/.config/omaddons/config.toml", "exists": true }
    keyClick(",")
    var sheet = findChild(view, "settings")
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    sheet.choice = settingsAt(sheet, "other:config")
    sheet.showChoice()
    return sheet
  }

  // Once the editor's launcher has started, by Enter or by a click on the row.
  function test_open_config_closes_the_panel_once_the_editor_started() {
    var closed = closes()
    var sheet = openConfigRow()
    keyClick(Qt.Key_Return)
    compare(closed.n, 1)
    compare(json(svc.editorLaunches), json([["omarchy-launch-editor", "/home/fixture/.config/omaddons/config.toml"]]))
    mouseClick(findChild(findChild(sheet, "setting_other:config"), "settingLabel"))
    compare([closed.n, svc.editorLaunches.length], [2, 2])
  }

  // A launcher that never started keeps the panel open, to say so on the row.
  function test_open_config_that_never_started_keeps_the_panel_open() {
    var closed = closes()
    var sheet = openConfigRow()
    svc.editorOk = false
    keyClick(Qt.Key_Return)
    compare(closed.n, 0)
    verify(sheet.opened)
    // Said in the row's outcome line, with the alert glyph, until the sheet closes
    // (omad-8c50i.54): never gone before it can be read.
    var line = findChild(findChild(sheet, "setting_other:config"), "settingOutcome")
    compare([line.visible, line.text, findChild(line, "alertGlyph").visible],
      [true, "Couldn't open config.toml (omarchy-launch-editor is missing)", true])
    wait(2000)
    compare([line.visible, line.text], [true, "Couldn't open config.toml (omarchy-launch-editor is missing)"])
    keyClick(Qt.Key_Escape)
    keyClick(",")
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    compare(findChild(findChild(sheet, "setting_other:config"), "settingOutcome").visible, false, "reopened, it says nothing")
  }

  // An answer that comes after the sheet closed (Esc, or a closed and reopened panel)
  // closes nothing.
  function test_a_late_editor_answer_closes_nothing() {
    var closed = closes()
    var sheet = openConfigRow()
    svc.editorHolds = true
    keyClick(Qt.Key_Return)
    compare(svc.editorLaunches.length, 1)
    keyClick(Qt.Key_Escape)
    verify(!sheet.opened)
    svc.editorAnswer(true)
    compare(closed.n, 0)
  }

  // Closed for the editor, the panel next opens on its view, not on Settings.
  function test_a_panel_closed_for_the_editor_reopens_on_its_view() {
    view.closeRequested.connect(function() { view.opened = false })
    var sheet = openConfigRow()
    keyClick(Qt.Key_Return)
    verify(!view.opened)
    view.opened = true
    compare([view.settingsOpen, sheet.opened], [false, false])
  }

  // An addon page's Web page (`w`, its button) closes the panel once the browser is
  // launched; a page with no web page launches nothing and stays.
  function test_web_page_closes_the_panel() {
    var closed = closes()
    keyClick("j")
    keyClick("j")
    keyClick("j")
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    compare(page.name, "DBM")
    var info = function(homepage) {
      return { "selection": { "ref": "gh:o/dbm" }, "failed": "", "data": { "name": "DBM", "ref": "gh:o/dbm",
        "about": { "summary": "Boss mods", "author": "", "updatedAt": "", "homepage": homepage, "stars": null, "downloads": null },
        "aboutWhy": "", "latest": null, "installed": [],
        "changelog": { "entries": [{ "version": "v2", "publishedAt": "", "text": "Second" }], "truncated": false,
          "moreUrl": "https://github.com/o/dbm/releases" }, "changelogWhy": "" } }
    }
    svc.addonInfo = info("https://github.com/o/dbm")
    keyClick("w")
    compare(closed.n, 1)
    compare(json(Quickshell.detachedCommands[Quickshell.detachedCommands.length - 1]), json(["omarchy-launch-browser", "https://github.com/o/dbm"]))
    // The back row's Web page, the frame's (omad-8c50i.51), runs the page's own `w`.
    var web = findChild(view, "pageWeb")
    verify(web.visible)
    web.clicked()
    compare(closed.n, 2)
    // No web page: nothing launched, the panel stays, and `w` says why (omad-8c50i.51).
    svc.addonInfo = info("")
    var launched = Quickshell.detachedCommands.length
    keyClick("w")
    compare([closed.n, Quickshell.detachedCommands.length], [2, launched])
    compare(view.pages.length, 1, "the page stays")
    compare(findChild(view, "toastLine").text, "No web page here")
  }

  // A release's notes link in Updates closes the panel once the browser is launched.
  function test_a_release_notes_link_closes_the_panel() {
    var closed = closes()
    keyClick("j")
    keyClick("j")
    keyClick("j")
    keyClick("e")
    var entry = row("updateRow", 2)
    svc.changelog = { "selection": { "target": "retail", "addon": "DBM" }, "data": { "changelog": { "truncated": false,
      "entries": [{ "version": "12.1.16", "text": "Adds the new raid." }], "more_url": "https://github.com/o/dbm/releases" } } }
    findChild(entry, "notesLink").clicked()
    compare(closed.n, 1)
    compare(json(Quickshell.detachedCommands[0]), json(["omarchy-launch-browser", "https://github.com/o/dbm/releases"]))
  }

  // `m` is Updates' alone (omad-8c50i.89): an addon page has no More on {host}, and `m`
  // there opens nothing and says nothing, with a release page or without; `w` and the
  // back row's Web page are the page's way out.
  function test_m_opens_nothing_on_an_addon_page() {
    var closed = closes()
    keyClick("j")
    keyClick("j")
    keyClick("j")
    keyClick(Qt.Key_Return)
    var page = findChild(view, "page").item
    compare(page.name, "DBM")
    var info = function(moreUrl) {
      return { "selection": { "ref": "gh:o/dbm" }, "failed": "", "data": { "name": "DBM", "ref": "gh:o/dbm",
        "about": { "summary": "Boss mods", "author": "", "updatedAt": "", "homepage": "https://github.com/o/dbm", "stars": null, "downloads": null },
        "aboutWhy": "", "latest": null, "installed": [],
        "changelog": { "entries": [{ "version": "v2", "publishedAt": "", "text": "Second" }], "truncated": false,
          "moreUrl": moreUrl }, "changelogWhy": "" } }
    }
    for (var url of ["https://github.com/o/dbm/releases", ""]) {
      svc.addonInfo = info(url)
      compare(findChild(page, "notesLink"), null, "no More on link: " + url)
      var launched = Quickshell.detachedCommands.length
      var toasts = findChild(view, "toast").showing
      keyClick("m")
      compare([closed.n, Quickshell.detachedCommands.length, view.pages.length], [0, launched, 1], "m opens nothing: " + url)
      compare(findChild(view, "toast").showing, toasts, "and says nothing")
    }
    verify(findChild(view, "pageWeb").visible, "Web page stays on the back row")
  }

  // `m` on Updates (omad-8c50i.84): the cursored row's open notes' page, as More on
  // {host}'s click does, the key in its tooltip; notes closed, or open with no page,
  // the toast says so and nothing launches.
  function test_m_opens_an_updates_rows_release_notes_page() {
    var closed = closes()
    keyClick("j")
    keyClick("j")
    keyClick("j")
    keyClick("m")
    compare([closed.n, Quickshell.detachedCommands.length], [0, 0])
    compare(findChild(view, "toastLine").text, "No release notes page here")
    keyClick("e")
    var entry = row("updateRow", 2)
    svc.changelog = { "selection": { "target": "retail", "addon": "DBM" }, "data": { "changelog": { "truncated": false,
      "entries": [{ "version": "12.1.16", "text": "Adds the new raid." }], "more_url": "" } } }
    verify(!findChild(entry, "notesLink").visible)
    keyClick("m")
    compare([closed.n, Quickshell.detachedCommands.length], [0, 0], "open notes with no page launch nothing")
    svc.changelog = { "selection": { "target": "retail", "addon": "DBM" }, "data": { "changelog": { "truncated": false,
      "entries": [{ "version": "12.1.16", "text": "Adds the new raid." }], "more_url": "https://github.com/o/dbm/releases" } } }
    var link = findChild(entry, "notesLink")
    verify(link.visible)
    compare([link.text, link.tooltipText], ["More on GitHub", "More on GitHub (m)"])
    keyClick("m")
    compare(closed.n, 1)
    compare(json(Quickshell.detachedCommands), json([["omarchy-launch-browser", "https://github.com/o/dbm/releases"]]))
  }

  // Open the AddOns folder (`o`, the hero's button) closes the panel once the file
  // manager is launched; under All with no row it launches nothing and says so.
  function test_open_addons_closes_the_panel() {
    var closed = closes()
    compare(view.filter, "")
    keyClick("o")
    compare([closed.n, Quickshell.detachedCommands.length], [0, 0])
    compare(findChild(view, "toastLine").text, "Choose a client first: t, or a row of one")
    view.setFilter("retail")
    keyClick("o")
    compare(closed.n, 1)
    compare(Quickshell.detachedCommands.length, 1)
    compare(Quickshell.detachedCommands[0][0], "xdg-open")
    mouseClick(findChild(view, "openButton"))
    compare([closed.n, Quickshell.detachedCommands.length], [2, 2])
  }

  // A client no longer installed: forgotten from the sheet through the plain `targets rm`
  // its own problem offers (the plan sheet previews it), never a purge.
  function test_the_settings_forget_a_client_no_longer_installed() {
    var forget = Model.cliAction("omaddons targets rm classic", ["omaddons", "targets", "rm", "classic"], true)
    svc.targets = svc.targets.concat([{ "id": "classic", "displayName": "Mists of Pandaria Classic", "missing": true,
      "running": false, "runningUnknown": false, "updates": null, "issues": [{ "id": "fm-x", "severity": "P2", "urgent": false,
        "title": "Mists of Pandaria Classic is no longer installed", "addon": null, "remediation": forget,
        "autoFixable": false, "explain": null, "forced": false }] }])
    keyClick(",")
    var sheet = findChild(view, "settings")
    var row = -1
    for (var i = 0; i < sheet.rows.length; i++) if (sheet.rows[i].key === "forget:classic") row = i
    compare(sheet.rows[row].label, "Mists of Pandaria Classic · not found")
    sheet.choice = row
    keyClick(Qt.Key_Return)
    compare(json(svc.cliRuns[svc.cliRuns.length - 1]), json([["omaddons", "targets", "rm", "classic"], "Forget Mists of Pandaria Classic"]))
  }

  // ---- what a change from the settings sheet says in its row (omad-8c50i.54)

  // Mists Classic, no longer installed, with its own problem's plain `targets rm`.
  function missingClassic() {
    var forget = Model.cliAction("omaddons targets rm classic", ["omaddons", "targets", "rm", "classic"], true)
    svc.targets = svc.targets.concat([{ "id": "classic", "displayName": "Mists of Pandaria Classic", "missing": true,
      "running": false, "runningUnknown": false, "updates": null, "issues": [{ "id": "fm-x", "severity": "P2", "urgent": false,
        "title": "Mists of Pandaria Classic is no longer installed", "addon": null, "remediation": forget,
        "autoFixable": false, "explain": null, "forced": false }] }])
  }

  // The sheet, open, its keys taken.
  function openSheet() {
    keyClick(",")
    var sheet = findChild(view, "settings")
    tryVerify(function() { return findChild(sheet, "sheetKeys").activeFocus })
    return sheet
  }

  // Row `key`'s outcome line: `[visible, text, marked, glyph shown, glyph, its colour]`.
  function outcomeOf(sheet, key) {
    var line = findChild(findChild(sheet, "setting_" + key), "settingOutcome")
    var glyph = findChild(line, "alertGlyph")
    return [line.visible, line.text, line.marked, glyph.visible, glyph.text.codePointAt(0), String(glyph.color)]
  }

  function test_use_the_gh_login_says_in_its_row_what_it_is_doing_and_how_it_ended() {
    svc.github = { "configured": false, "source": "none" }
    var sheet = openSheet()
    compare([sheet.rows[settingsAt(sheet, "github:state")].label, sheet.rows[settingsAt(sheet, "github:state")].text], ["GitHub token", "none"])
    sheet.choice = settingsAt(sheet, "github:from_gh")
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[svc.runs.length - 1]), json(["auth_from_gh", {}, "Use the gh login for GitHub"]))
    var dim = outcomeOf(sheet, "github:from_gh")
    compare([dim[0], dim[1], dim[2], dim[3]], [true, "Asking gh for its token…", false, false], "running: dim words, no glyph")
    compare(json(view.panelState.settingsOutcome), json({ "key": "github:from_gh", "state": "running", "text": "Asking gh for its token…" }))
    // Enter again while it runs: nothing more runs.
    var runs = svc.runs.length
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, runs)
    var stored = svc.runDone
    stored(true, "GitHub token stored from the gh login", "ok")
    compare(outcomeOf(sheet, "github:from_gh"), [true, "GitHub token stored from the gh login", true, true, 0xF05E0, String(sheet.accent)])
    compare(findChild(sheet, "setting_github:from_gh").Accessible.name, "Use the gh login. GitHub token stored from the gh login")
    compare(view.panelState.sheet, "settings")
    // The status after it: the state row's value.
    svc.github = { "configured": true, "source": "file" }
    compare(sheet.rows[settingsAt(sheet, "github:state")].text, "saved")
    compare(outcomeOf(sheet, "github:from_gh")[1], "GitHub token stored from the gh login")
    // Forget the token: once its row is gone, the line shows on the state row, the cursor there.
    sheet.choice = settingsAt(sheet, "github:clear")
    keyClick(Qt.Key_Return)
    compare(outcomeOf(sheet, "github:clear")[1], "Forgetting the token…")
    // An answer for the change before changes nothing.
    stored(false, "a late answer", "failed")
    compare(outcomeOf(sheet, "github:clear")[1], "Forgetting the token…")
    compare(findChild(findChild(sheet, "setting_github:from_gh"), "settingOutcome").visible, false, "one line: the last change's")
    svc.runDone(true, "GitHub token forgotten", "ok")
    svc.github = { "configured": false, "source": "none" }
    compare(settingsAt(sheet, "github:clear"), -1)
    compare(outcomeOf(sheet, "github:state").slice(0, 2), [true, "GitHub token forgotten"])
    compare([sheet.choice, sheet.rows[sheet.choice].text], [settingsAt(sheet, "github:state"), "none"])
    // A failure: its words beside the alert glyph, in urgent.
    sheet.choice = settingsAt(sheet, "github:from_gh")
    keyClick(Qt.Key_Return)
    svc.runDone(false, "Couldn't get a token from gh. gh isn't installed here, or isn't logged in to GitHub.", "failed")
    compare(outcomeOf(sheet, "github:from_gh"), [true, "Couldn't get a token from gh. gh isn't installed here, or isn't logged in to GitHub.",
      true, true, 0xF0028, String(sheet.urgent)])
    compare(view.panelState.settingsOutcome.state, "failed")
    // Closed and opened again, it says nothing.
    keyClick(Qt.Key_Escape)
    compare(view.panelState.settingsOutcome, null)
    sheet = openSheet()
    compare(findChild(findChild(sheet, "setting_github:from_gh"), "settingOutcome").visible, false)
  }

  // A change while another runs is refused in its row, and runs nothing; a choice whose
  // value is its answer says only "Saving…" when pressed again, and a failure.
  function test_a_settings_change_refused_or_pressed_again_says_so_in_its_row() {
    svc.github = { "configured": false, "source": "none" }
    missingClassic()
    var sheet = openSheet()
    svc.action = { "label": "Update all", "current": 1, "total": 4, "message": "retail: download 1/4" }
    var runs = [svc.runs.length, svc.cliRuns.length]
    sheet.choice = settingsAt(sheet, "github:from_gh")
    keyClick(Qt.Key_Return)
    compare(outcomeOf(sheet, "github:from_gh").slice(0, 3), [true, "Another change is running. Try this again when it ends.", true])
    sheet.choice = settingsAt(sheet, "forget:classic")
    keyClick(Qt.Key_Return)
    compare(outcomeOf(sheet, "forget:classic").slice(0, 2), [true, "Another change is running. Try this again when it ends."])
    compare([svc.runs.length, svc.cliRuns.length], runs, "nothing ran")
    svc.action = null
    // The default client: its new value says it worked; pressed again, "Saving…".
    sheet.choice = settingsAt(sheet, "default")
    keyClick("l")
    compare(svc.runs.length, runs[0] + 1)
    compare(findChild(findChild(sheet, "setting_default"), "settingOutcome").visible, false, "a choice says nothing while it saves")
    keyClick("l")
    compare(svc.runs.length, runs[0] + 1, "pressed again, nothing more runs")
    compare(outcomeOf(sheet, "default").slice(0, 3), [true, "Saving…", false])
    svc.runDone(true, "Default client: Retail", "ok")
    compare(findChild(findChild(sheet, "setting_default"), "settingOutcome").visible, false, "its value says it")
    keyClick("l")
    svc.runDone(false, "omaddons is busy", "failed")
    compare(outcomeOf(sheet, "default").slice(0, 3), [true, "omaddons is busy", true])
  }

  // Scan for clients: what it is doing, then what that scan found, once the scan it
  // asked for answered (an older scan's answer changes nothing).
  function test_scan_for_clients_says_what_it_found() {
    var sheet = openSheet()
    sheet.choice = settingsAt(sheet, "rescan")
    keyClick(Qt.Key_Return)
    compare(svc.rescans, 1)
    compare(outcomeOf(sheet, "rescan").slice(0, 3), [true, "Looking for clients…", false])
    svc.lastScan = { "ask": 0, "ok": true, "line": "" }
    compare(outcomeOf(sheet, "rescan")[1], "Looking for clients…", "an older scan's answer")
    svc.targets = svc.targets.concat([Object.assign({}, svc.targets[0], { "id": "classic", "displayName": "Mists Classic", "missing": false })])
    svc.lastScan = { "ask": 1, "ok": true, "line": "" }
    compare(outcomeOf(sheet, "rescan").slice(0, 3), [true, "Found Mists Classic", true])
    compare(sheet.choice, settingsAt(sheet, "rescan"), "the cursor stays on its row as the rows grow")
    keyClick(Qt.Key_Return)
    svc.lastScan = { "ask": 2, "ok": true, "line": "" }
    compare(outcomeOf(sheet, "rescan").slice(0, 2), [true, "No new clients found"])
    keyClick(Qt.Key_Return)
    svc.lastScan = { "ask": 3, "ok": false, "line": "The scan for clients didn't work" }
    compare(outcomeOf(sheet, "rescan").slice(0, 3), [true, "The scan for clients didn't work", true])
  }

  // The cursor by key: rows built again above it keep it on its row; its row gone, it
  // goes to the row that says what happened.
  function test_the_settings_cursor_keeps_its_row_when_the_rows_are_built_again() {
    missingClassic()
    var sheet = openSheet()
    sheet.choice = settingsAt(sheet, "rescan")
    var before = sheet.choice
    // A client whose family is unknown: its name and family rows, above Scan for clients.
    svc.targets = svc.targets.concat([Object.assign({}, svc.targets[0], { "id": "custom", "displayName": "Custom", "family": "unknown",
      "missing": false })])
    compare(sheet.choice, settingsAt(sheet, "rescan"))
    compare(sheet.choice, before + 2)
    // Forget a client: No says nothing; Yes, then the client gone, says it on the Clients
    // section's first row, the cursor there.
    sheet.choice = settingsAt(sheet, "forget:classic")
    keyClick(Qt.Key_Return)
    compare(outcomeOf(sheet, "forget:classic").slice(0, 2), [true, "Forgetting Mists of Pandaria Classic…"])
    svc.cliDone(false, "", "cancelled")
    compare(findChild(findChild(sheet, "setting_forget:classic"), "settingOutcome").visible, false)
    keyClick(Qt.Key_Return)
    compare(json(svc.cliRuns[svc.cliRuns.length - 1]), json([["omaddons", "targets", "rm", "classic"], "Forget Mists of Pandaria Classic"]))
    svc.cliDone(true, "Forgot Mists of Pandaria Classic", "ok")
    svc.targets = svc.targets.filter(function(t) { return t.id !== "classic" })
    var first = -1
    for (var i = 0; i < sheet.rows.length && first === -1; i++) if (sheet.rows[i].section === "clients") first = i
    compare([sheet.choice, sheet.rows[first].key], [first, "name:era"])
    compare(outcomeOf(sheet, "name:era").slice(0, 3), [true, "Forgot Mists of Pandaria Classic", true])
  }

  // The omaddons binary saved: whether it starts, once omaddons answered through it.
  function test_the_binary_says_whether_it_starts() {
    view.settingRequested.connect(function(key, value) {
      var next = Object.assign({}, svc.settings)
      next[key] = value
      svc.settings = next
    })
    var sheet = openSheet()
    var edit = function(text) {
      sheet.choice = settingsAt(sheet, "binary")
      keyClick(Qt.Key_Return)
      var field = findChild(sheet, "settingEdit")
      tryVerify(function() { return field.activeFocus })
      field.text = text
      keyClick(Qt.Key_Return)
    }
    // Unchanged: nothing new runs, nothing is said.
    edit("")
    compare(findChild(findChild(sheet, "setting_binary"), "settingOutcome").visible, false)
    edit("/opt/omaddons/omaddons")
    compare(outcomeOf(sheet, "binary").slice(0, 3), [true, "Checking that omaddons starts…", false])
    // Another binary's answer changes nothing.
    svc.binaryCheck = { "binary": "", "ok": true, "version": "0.3.0", "phase": "ok", "text": "" }
    compare(outcomeOf(sheet, "binary")[1], "Checking that omaddons starts…")
    svc.binaryCheck = { "binary": "/opt/omaddons/omaddons", "ok": true, "version": "0.3.0", "phase": "ok", "text": "" }
    compare(outcomeOf(sheet, "binary").slice(0, 5), [true, "Found omaddons 0.3.0 there", true, true, 0xF05E0])
    edit("/nonexistent/omaddons")
    svc.binaryCheck = { "binary": "/nonexistent/omaddons", "ok": false, "version": "", "phase": "missing", "text": "" }
    compare(outcomeOf(sheet, "binary").slice(0, 3),
      [true, "Nothing starts at /nonexistent/omaddons. Check the path, or empty it to use the omaddons on your PATH.", true])
    edit("")
    svc.binaryCheck = { "binary": "", "ok": true, "version": "0.3.0", "phase": "ok", "text": "" }
    compare(outcomeOf(sheet, "binary")[1], "Found omaddons 0.3.0 on your PATH")
  }

  // The line's row is brought into view when the cursor is on it; a cursor moved away
  // keeps where the player scrolled.
  function test_a_settings_outcome_scrolls_only_to_the_cursors_row() {
    sevenClients()
    svc.github = { "configured": false, "source": "none" }
    var sheet = openSheet()
    var body = findChild(sheet, "sheetBody")
    tryVerify(function() { return body.contentHeight > body.height + 100 }, 1000, "the body scrolls")
    sheet.choice = settingsAt(sheet, "github:from_gh")
    sheet.showChoice()
    keyClick(Qt.Key_Return)
    keyClick("k")
    keyClick("k")
    laidOut()
    var y = body.contentY
    svc.runDone(true, "GitHub token stored from the gh login", "ok")
    laidOut()
    compare(body.contentY, y, "the cursor moved away: no scroll")
    sheet.choice = settingsAt(sheet, "github:from_gh")
    keyClick(Qt.Key_Return)
    body.contentY = 0
    svc.runDone(false, "Couldn't get a token from gh. gh isn't installed here, or isn't logged in to GitHub.", "failed")
    laidOut()
    tryVerify(function() { return inSheetView(sheet, findChild(sheet, "setting_github:from_gh")) }, 1000, "its row in view, line and all")
  }

  // omad-8c50i.93 (the owner's rc.5 QA, finding 2): the settings sheet's Width steps the
  // panel wider, and the kit keeps its right edge, so the sheet slides under a pointer
  // resting over it, and Qt hands the rows that hover again at the same place on screen.
  // That is no motion: the cursor stays on Width at every step, so the next key steps
  // Width again, never the row under the pointer, and the list stays where it was. Seen
  // on the lab station's live bar before the fix: the second step put the cursor on
  // Automatic backups, and the third stepped it.
  function test_a_still_pointer_never_takes_the_settings_cursor_as_the_panel_widens() {
    sevenClients()
    var requested = []
    view.settingRequested.connect(function(key, value) {
      requested.push(key)
      var next = Object.assign({}, svc.settings)
      next[key] = value
      svc.settings = next
      if (key === "panelWidth") {
        view.x -= value - view.width
        view.width = value
      }
    })
    var sheet = openSheet()
    var body = findChild(sheet, "sheetBody")
    laidOut()
    tryVerify(function() { return body.contentHeight > body.height + 100 }, 1000, "the body scrolls")
    // Width's help says what Width does; `z` is the key table's.
    compare(findChild(findChild(sheet, "setting_panelWidth"), "settingAbout").text, "How wide the panel opens, from 400 to 800 px.")
    // The pointer comes to rest over a row below Width, moving there for real: the cursor
    // follows it; the keys take it back to Width.
    var under = findChild(sheet, "setting_notifyUpdates")
    var spot = under.mapToItem(null, under.width / 2, under.height / 2)
    var rest = function() {
      var at = testCase.mapFromItem(null, spot.x, spot.y)
      mouseMove(testCase, at.x, at.y)
    }
    var at = testCase.mapFromItem(null, spot.x, spot.y - 4)
    mouseMove(testCase, at.x, at.y)
    rest()
    compare(sheet.rows[sheet.choice].key, "notifyUpdates", "real motion moves the cursor")
    while (sheet.choice > 0) keyClick("k")
    var top = body.contentY
    var steps = [Qt.Key_Right, Qt.Key_Right, Qt.Key_L, Qt.Key_Right, Qt.Key_Left, Qt.Key_H]
    for (var i = 0; i < steps.length; i++) {
      keyClick(steps[i])
      laidOut()
      rest()
      compare([sheet.rows[sheet.choice].key, body.contentY], ["panelWidth", top], "step " + (i + 1) + ": Width keeps the cursor and the list")
    }
    compare(json(requested), json(steps.map(function() { return "panelWidth" })), "every key stepped Width")
    compare([view.width, view.x + view.width], [svc.settings.panelWidth, 540], "the panel widened, its right edge kept")
    // The pointer that moves again still moves the cursor.
    at = testCase.mapFromItem(null, spot.x, spot.y + 4)
    mouseMove(testCase, at.x, at.y)
    verify(sheet.choice > 0, "real motion still moves it")
  }

  // A GitHub token's failure card: its button, and `,`, open the sheet on the token's row,
  // in view.
  function test_a_token_failure_card_opens_the_sheet_on_the_token_row() {
    sevenClients()
    svc.github = { "configured": true, "source": "file" }
    var cards = [
      ["rate_limited", { "reset_at": "2100-01-01T18:02:00Z" }],
      ["auth_required", {}],
      ["auth_rejected", {}],
    ]
    for (var i = 0; i < cards.length; i++) {
      for (var how = 0; how < 2; how++) {
        var error = { "code": cards[i][0], "message": "the CLI's own message", "fix": "", "fix_argv": null, "details": cards[i][1] }
        var words = Model.errorWords(error, { "targets": [], "argv": ["omaddons", "install", "-t", "era", "--", "gh:o/r"] })
        svc.lastError = Object.assign({ "message": error.message, "code": error.code, "retry": null, "fixes": [], "fixText": "" }, words)
        var button = findChild(view, "errorButton_settings")
        verify(button !== null && button.visible, cards[i][0])
        if (how === 0) {
          laidOut()
          mouseClick(button)
        } else {
          keyClick(",")
        }
        var sheet = findChild(view, "settings")
        tryVerify(function() { return sheet.rows[sheet.choice] && sheet.rows[sheet.choice].key === "github:state" }, 1000,
          cards[i][0] + (how === 0 ? " by click" : " by key"))
        laidOut()
        tryVerify(function() { return inSheetView(sheet, findChild(sheet, "setting_github:state")) }, 1000, "the token's row in view")
        keyClick(Qt.Key_Escape)
        verify(!view.settingsOpen)
      }
    }
    // With no such card, `,` opens the sheet where its cursor was.
    svc.lastError = null
    var choice = findChild(view, "settings").choice
    keyClick(",")
    compare(findChild(view, "settings").choice, choice)
  }

  // The items under `item` named `name`, in the order they are drawn.
  function named(item, name) {
    var out = []
    var walk = function(at) {
      for (var i = 0; i < at.children.length; i++) {
        var c = at.children[i]
        if (c.objectName === name) out.push(c)
        walk(c)
      }
    }
    walk(item)
    return out
  }

  // 1n2p.29: a card per client (its name and whether it runs, its automatic backups and
  // free space, its backups and their room), then two-line rows with markers as chips.
  function test_backups_are_a_card_per_client_then_two_line_rows() {
    backupsReady()
    var backups = content()
    compare(json(backups.rows.map(function(r) { return [r.target, r.id] })), json([
      ["era", "01ERA00000000000000000000A"], ["retail", "01RET00000000000000000000B"], ["retail", "01RET00000000000000000000A"]]))
    var at = function(iso) { return Model.whenText(iso, view.nowMs) }
    compare([row("backupRow", 0).title, row("backupRow", 0).meta], [at("2099-12-31T23:00:00Z") + " · made by you", "412 files · 15.9 MB"])
    compare([row("backupRow", 1).title, row("backupRow", 1).meta],
      [at("2099-12-31T22:00:00Z") + " · made by you", "412 files · 15.9 MB · checked when made"])
    var busy = row("backupRow", 2)
    compare([busy.title, busy.meta, json(busy.chips)], [at("2099-12-30T00:00:00Z") + " · after play",
      "412 files · 15.9 MB · taken while the game was writing", json([{ "text": "in use", "urgent": false }])])
    compare(json(named(backups, "clientHeader").map(function(h) { return [h.title, h.count] })), json([["Classic Era", ""], ["Retail", "running"]]))
    // Their automatic backups differ, so each card says its own and the header only what a
    // backup saves (omad-8c50i.40); the free space shows nowhere (omad-8c50i.12).
    compare(json(named(backups, "headerLine").map(function(l) { return l.text })),
      json(["A backup saves your game options, keybindings, macros, chat and every addon's settings."]))
    compare(json(named(backups, "cardLine").map(function(l) { return l.text })), json([
      "Automatic backups are off.", "1 backup · 100 B · newest " + at("2099-12-31T23:00:00Z"),
      "Automatic backups are on.", "2 backups · 31.9 MB · newest " + at("2099-12-31T22:00:00Z")]))
    // The cursored row shows its actions: restore and, for one not in use, delete.
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    compare(json(row("backupRow", 1).shownActions.map(function(a) { return a.name })), json(["restore", "remove"]))
    keyClick("j")
    compare(json(row("backupRow", 2).shownActions.map(function(a) { return a.name })), json(["restore"]))
  }

  // omad-4h0d.20: before `backup list` answers, each card counts what `status` counts,
  // never "none yet" for a client that has some; a list that never answered says so,
  // never "showing what was read earlier".
  function test_backups_before_the_list_answers_count_statuss_and_a_failed_read_says_so() {
    var auto = { "mode": "daily", "capability": "supported", "last": null }
    svc.targets = [{ "id": "retail", "displayName": "Retail", "issues": [], "undoSnapshots": null,
      "backups": { "count": 5, "stale": false, "latest": null, "auto": auto, "freeBytes": 2000000000, "bytes": 31875072 } }]
    svc.backups = null
    keyClick("6")
    compare(view.view, "backups")
    var lines = function() { return named(content(), "cardLine").map(function(l) { return l.text }) }
    compare(json(named(content(), "headerLine").map(function(l) { return l.text })), json([backupsOn]))
    compare(json(lines()), json(["5 backups · 31.9 MB"]))
    svc.outcomes = { "backups": "failed" }
    var notices = findChild(findChild(content(), "viewState"), "stateNotices")
    compare(notices.count, 1)
    compare(notices.itemAt(0).title, "Couldn't read your backups.")
    compare(json(lines()), json(["5 backups · 31.9 MB"]), "the cards stay, still counted")
  }

  // omad-8c50i.12: a fresh install, three clients, no backups. The header says once what
  // every card would repeat, so each card holds a name and Back up; one client's scope
  // follows the same rule. No colon, and no free space.
  readonly property string backupsOn: "Automatic backups are on. Before the day's first change and after you play, "
    + "omaddons saves your game options, keybindings, macros, chat and every addon's settings."

  function test_backups_say_once_what_every_client_shares() {
    var auto = { "mode": "daily", "capability": "supported", "last": null }
    var client = function(id, name) {
      return { "id": id, "displayName": name, "issues": [], "undoSnapshots": null,
        "backups": { "count": 0, "stale": false, "latest": null, "auto": auto, "freeBytes": 39200000000, "bytes": null } }
    }
    svc.targets = [client("era", "Classic Era"), client("forever", "WoW: Forever"), client("retail", "Retail")]
    var env = backupsEnvelope()
    env.data.targets = []
    svc.backups = Model.reduceBackups(env)
    keyClick("6")
    compare(view.view, "backups")
    var texts = function(name) { return named(content(), name).map(function(l) { return l.text }) }
    compare(json(texts("headerLine")), json([backupsOn, "No backups yet."]))
    compare(json(texts("cardLine")), json([]))
    compare(json(named(content(), "clientHeader").map(function(h) { return h.title })), json(["Classic Era", "WoW: Forever", "Retail"]))
    compare(named(content(), "backUp").length, 3)
    // The header sits above the first card.
    var header = named(content(), "headerLine")[1]
    var card = named(content(), "cardHead")[0]
    verify(header.mapToItem(content(), 0, header.height).y <= card.mapToItem(content(), 0, 0).y, "the header comes first")
    // One client: the same header, nothing said twice.
    keyClick("t")
    compare(view.filter, "era")
    compare(json(texts("headerLine")), json([backupsOn, "No backups yet."]))
    compare(json(texts("cardLine")), json([]))
    keyClick("t")
    keyClick("t")
    keyClick("t")
    compare(view.filter, "")
    // Retail has some: the others say they have none, and the header says only what all share.
    svc.targets = [svc.targets[0], svc.targets[1], Object.assign({}, svc.targets[2], {
      "backups": Object.assign({}, svc.targets[2].backups, { "count": 5, "bytes": 31875072 }) })]
    svc.backups = null
    compare(json(texts("headerLine")), json([backupsOn]))
    compare(json(texts("cardLine")), json(["No backups yet.", "No backups yet.", "5 backups · 31.9 MB"]))
    var said = texts("headerLine").concat(texts("cardLine"))
    compare(json(said.filter(function(s) { return s.indexOf(":") !== -1 || s.indexOf(" free") !== -1 })), json([]))
  }

  // omad-8c50i.40: a client never started (no WTF/) has nothing to back up. Its card says
  // so and offers no Back up, and `b` there runs nothing and says why. Under All, `b`
  // runs while some client can be backed up and says why not when none can. With
  // automatic backups off, the header still says what a backup saves.
  function test_a_client_never_started_offers_no_back_up_and_b_says_why() {
    var auto = { "mode": "off", "capability": "supported", "last": null }
    var client = function(id, name, wtf) {
      return { "id": id, "displayName": name, "issues": [], "undoSnapshots": null,
        "backups": { "count": 0, "stale": false, "latest": null, "auto": auto, "freeBytes": 39200000000, "bytes": null, "wtf": wtf } }
    }
    svc.targets = [client("era", "Classic Era", "absent"), client("retail", "Retail", "present")]
    var env = backupsEnvelope()
    env.data.targets = []
    svc.backups = Model.reduceBackups(env)
    keyClick("6")
    compare(view.view, "backups")
    var texts = function(name) { return named(content(), name).map(function(l) { return l.text }) }
    compare(json(texts("headerLine")), json(["Automatic backups are off. A backup saves your game options, keybindings, macros, "
      + "chat and every addon's settings.", "No backups yet."]))
    var era = "Nothing to back up yet. Classic Era makes its settings the first time it starts."
    compare(json(texts("cardLine")), json([era]))
    compare(json(named(content(), "backUp").map(function(b) { return b.visible })), json([false, true]))
    // The card with no button holds its name across the row.
    var heads = named(content(), "clientHeader")
    compare(heads[0].width, named(content(), "cardHead")[0].width)
    // Under All, Retail can be backed up: `b` runs `backup create`, which leaves era out.
    keyClick("b")
    compare(json(svc.runs[0]), json(["backup_all", {}, "Back up all"]))
    // Under era: nothing runs, and the toast says why.
    keyClick("t")
    compare(view.filter, "era")
    keyClick("b")
    compare(svc.runs.length, 1)
    compare(view.notice, era)
    compare(findChild(view, "toastLine").text, era)
    keyClick("t")
    keyClick("t")
    compare(view.filter, "")
    // No client was ever started: under All, nothing runs either.
    svc.targets = [client("era", "Classic Era", "absent"), client("retail", "Retail", "absent")]
    keyClick("b")
    compare(svc.runs.length, 1)
    compare(view.notice, "No client has settings to back up yet.")
    compare(json(named(content(), "backUp").map(function(b) { return b.visible })), json([false, false]))
  }

  function test_b_backs_up_the_filtered_client_or_all_and_each_card_its_own() {
    backupsReady()
    keyClick("b")
    compare(json(svc.runs[0]), json(["backup_all", {}, "Back up all"]))
    named(content(), "backUp")[1].clicked()
    compare(json(svc.runs[1]), json(["backup_target", { "target": "retail" }, "Back up Retail"]))
    keyClick("t")
    keyClick("t")
    compare(view.filter, "retail")
    keyClick("b")
    compare(json(svc.runs[2]), json(["backup_target", { "target": "retail" }, "Back up Retail"]))
    compare(json(words(svc.runs[2])), json(["backup", "create", "-t", "retail"]))
    // In the client's scope, the card's button is `b`'s: its tooltip says so, and its
    // label is the one it has under All (omad-xdwy).
    var button = named(content(), "backUp")[0]
    compare(button.text, "Back up")
    compare(button.tooltipText, "Back up Retail (b)")
    compare(button.Accessible.name, "Back up Retail")
    // Right-anchored and bordered: a whole-pixel width, even when its label measures a
    // fraction, so its right border is never clipped (omad-kldz).
    button.horizontalPadding = 10.25
    verify(button.implicitWidth !== Math.ceil(button.implicitWidth), "a fractional label")
    compare(button.width, Math.ceil(button.implicitWidth))
  }

  // Never one in use (M3-D48); the label names it by date, never its id (UX-29).
  function test_x_deletes_the_exact_backup_and_never_one_in_use() {
    backupsReady()
    keyClick("j")
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 2)
    keyClick("x")
    compare(svc.runs.length, 0)
    compare(findChild(view, "toastLine").text, "This backup is in use. Try again when it's free.")
    keyClick("k")
    keyClick("x")
    compare(json(svc.runs[0]), json(["prune_backup", { "target": "retail", "backup": "01RET00000000000000000000B" },
      "Delete Retail's backup from " + Model.dateText("2099-12-31T22:00:00Z")]))
    compare(json(words(svc.runs[0])), json(["backup", "prune", "-t", "retail", "--", "01RET00000000000000000000B"]))
  }

  function test_r_on_a_backup_opens_the_chooser_on_it() {
    backupsReady()
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick("r")
    var chooser = findChild(view, "chooser")
    verify(chooser.opened)
    compare([chooser.target, chooser.backup, chooser.step, chooser.origin], ["retail", "01RET00000000000000000000B", "scope", "backup"])
    compare(json(svc.detailReads), json(["retail"]))
  }

  // The `-v` read of retail's backups: the newer recorded WeakAuras and DBM, and holds
  // WeakAuras's settings and those of Foo, a folder no addon omaddons manages owns; DBM
  // never wrote any (omad-8c50i.62). The older holds the game's own settings only.
  function backupsDetail() {
    var env = backupsEnvelope()
    env.data.targets = [env.data.targets[1]]
    env.data.targets[0].backups[0].addons = [{ "name": "WeakAuras", "folders": ["WeakAuras"], "version": "5.19.2" },
      { "name": "DBM", "folders": ["DBM-Core"], "version": "12.1.14" }]
    env.data.targets[0].backups[0].settings = [
      { "addon": "Foo", "folders": ["Foo"], "folders_from": "folder", "captured_version": null },
      { "addon": "WeakAuras", "folders": ["WeakAuras"], "folders_from": "backup", "captured_version": "5.19.2" }]
    env.data.targets[0].backups[1].addons = []
    env.data.targets[0].backups[1].settings = []
    return { "selection": { "target": "retail" }, "data": Model.reduceBackups(env) }
  }

  function page() {
    return findChild(view, "page").item
  }

  // 1n2p.29's three steps: Enter on the backup, Enter on the addon, then the plan sheet.
  function test_enter_opens_the_backup_page_and_enter_on_an_addon_restores_its_settings() {
    // Retail stopped: its restores are on.
    svc.targets = [svc.targets[0], Object.assign({}, svc.targets[1], { "running": false })]
    backupsReady()
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick(Qt.Key_Return)
    var p = page()
    verify(p !== null, "the backup's page")
    verify(!findChild(view, "pageWeb").visible, "no Web page on a backup page (omad-8c50i.51)")
    compare([p.target, p.backupId], ["retail", "01RET00000000000000000000B"])
    tryVerify(function() { return json(svc.detailReads) === json(["retail"]) }, 1000, "the page reads what its backup holds")
    compare(findChild(p, "pageTitle").text, "Retail · " + Model.whenText("2099-12-31T22:00:00Z", view.nowMs) + " · made by you")
    compare(findChild(p, "heldState").text, "Reading which addons' settings it holds…")
    svc.backupsDetail = backupsDetail()
    // Its own settings, in the CLI's order: never DBM, which it recorded without any.
    compare(p.rowCount, 2)
    verify(!findChild(p, "heldState").visible)
    compare([findChild(findChild(p, "heldAddon_0"), "heldName").text, findChild(findChild(p, "heldAddon_0"), "heldNote").text],
      ["Foo", "A folder omaddons doesn't manage"])
    verify(findChild(findChild(p, "heldAddon_0"), "heldNote").visible)
    compare(findChild(findChild(p, "heldAddon_1"), "heldName").text, "WeakAuras 5.19.2")
    verify(!findChild(findChild(p, "heldAddon_1"), "heldNote").visible)
    // Choosing the addon: Enter does nothing until the cursor is on one.
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, 0)
    keyClick("j")
    keyClick("j")
    compare([view.cursor, view.cursorActive], [1, true])
    verify(findChild(findChild(p, "heldAddon_1"), "restoreHint").visible)
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[0]), json(["restore_addon", { "target": "retail", "addon": "WeakAuras", "backup": "01RET00000000000000000000B" },
      "Restore WeakAuras' settings"]))
    compare(json(words(svc.runs[0])), json(["backup", "restore", "-t", "retail", "--addon=WeakAuras", "--", "01RET00000000000000000000B"]))
    // A folder omaddons doesn't manage: exactly that folder, by `folder:`.
    keyClick("k")
    keyClick(Qt.Key_Return)
    compare(json(svc.runs[1]), json(["restore_addon", { "target": "retail", "addon": "folder:Foo", "backup": "01RET00000000000000000000B" },
      "Restore Foo's settings"]))
    compare(json(words(svc.runs[1])), json(["backup", "restore", "-t", "retail", "--addon=folder:Foo", "--", "01RET00000000000000000000B"]))
    // Back to Backups: the page's -v read goes with it.
    keyClick(Qt.Key_Escape)
    verify(page() === null || !findChild(view, "page").visible)
    compare(svc.detailClears, 1)
  }

  // omad-8c50i.62, the owner's finding 12: a backup of the game's own settings and no
  // addon's. Its page says so, and Restore settings opens all of them in the plan sheet
  // (their preview runs), with no chooser and no question before it.
  function test_a_backup_of_the_games_own_settings_restores_all_of_them_at_once() {
    backupsReady()
    keyClick("j")
    compare(view.cursor, 0)
    keyClick(Qt.Key_Return)
    var p = page()
    compare([p.target, p.backupId], ["era", "01ERA00000000000000000000A"])
    tryVerify(function() { return json(svc.detailReads) === json(["era"]) }, 1000, "the page reads what its backup holds")
    var env = backupsEnvelope()
    env.data.targets = [env.data.targets[0]]
    env.data.targets[0].backups[0].addons = []
    env.data.targets[0].backups[0].settings = []
    svc.backupsDetail = { "selection": { "target": "era" }, "data": Model.reduceBackups(env) }
    compare([findChild(p, "heldState").text, p.rowCount], ["It holds the game's own settings and no addon's.", 0])
    verify(findChild(p, "heldState").visible)
    keyClick("r")
    verify(!findChild(view, "chooser").opened, "no chooser")
    compare(json(svc.runs), json([["restore", { "target": "era", "backup": "01ERA00000000000000000000A" }, "Restore all of Classic Era's settings"]]))
    compare(json(words(svc.runs[0])), json(["backup", "restore", "-t", "era", "--", "01ERA00000000000000000000A"]))
    // Its manifest unreadable: whose settings it holds is unknown, and the page says so.
    env.data.targets[0].backups[0].settings = null
    svc.backupsDetail = { "selection": { "target": "era" }, "data": Model.reduceBackups(env) }
    compare(findChild(p, "heldState").text, "Couldn't read which addons' settings it holds.")
  }

  // From a backup the chooser lists nothing until the client's -v read answers, so no
  // choice appears above the cursor later; then the cursor is on the first.
  function test_the_chooser_from_a_backup_waits_for_what_it_holds() {
    svc.targets = [svc.targets[0], Object.assign({}, svc.targets[1], { "running": false })]
    backupsReady()
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick("r")
    var chooser = findChild(view, "chooser")
    verify(chooser.opened)
    compare([json(chooser.choiceTexts), findChild(chooser, "chooserEmpty").text], ["[]", "Reading backups…"])
    svc.backupsDetail = backupsDetail()
    compare(json(chooser.choiceTexts), json(["One addon's settings", "All of Retail's settings"]))
    compare(chooser.choice, 0)
    keyClick(Qt.Key_Return)
    compare(json(chooser.choiceTexts), json(["Foo", "WeakAuras 5.19.2"]))
    compare(findChild(findChild(chooser, "restoreChoice_0"), "choiceNote").text, "A folder omaddons doesn't manage")
    compare(svc.runs.length, 0)
  }

  function test_a_backup_page_restores_nothing_while_the_game_runs() {
    backupsReady()
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick(Qt.Key_Return)
    svc.backupsDetail = backupsDetail()
    svc.targets = [svc.targets[0], { "id": "retail", "displayName": "Retail", "running": true, "runningUnknown": false, "clientDir": "/games/retail",
      "updates": { "checkedAt": "2100-01-01T00:00:00Z" }, "issues": [] }]
    var p = page()
    compare(findChild(p, "blocked").text, "Quit Retail first.")
    verify(!findChild(p, "restore").enabled)
    // The first addon under the cursor (a fresh page's first j highlights it).
    keyClick("j")
    compare([view.cursor, view.cursorActive], [0, true])
    keyClick(Qt.Key_Return)
    compare(svc.runs.length, 0)
    compare(findChild(view, "toastLine").text, "Quit Retail first.")
  }

  function test_a_backup_page_deletes_it_or_opens_the_chooser_and_never_deletes_one_in_use() {
    backupsReady()
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick(Qt.Key_Return)
    keyClick("r")
    var chooser = findChild(view, "chooser")
    verify(chooser.opened)
    compare([chooser.origin, chooser.backup], ["backup", "01RET00000000000000000000B"])
    // The page holds the -v read: the chooser asks for none and drops none.
    compare(chooser.ownsDetail, false)
    keyClick(Qt.Key_Escape)
    verify(!chooser.opened)
    compare([svc.detailReads.length, svc.detailClears], [1, 0])
    keyClick("x")
    compare(json(svc.runs[0]), json(["prune_backup", { "target": "retail", "backup": "01RET00000000000000000000B" },
      "Delete Retail's backup from " + Model.dateText("2099-12-31T22:00:00Z")]))
    // The older one is in use: its page refuses.
    keyClick(Qt.Key_Escape)
    keyClick("j")
    keyClick(Qt.Key_Return)
    compare(page().backupId, "01RET00000000000000000000A")
    verify(!findChild(page(), "delete").enabled)
    keyClick("x")
    compare(svc.runs.length, 1)
    compare(findChild(view, "toastLine").text, "This backup is in use. Try again when it's free.")
    // Deleted meanwhile: the page says so.
    var env = backupsEnvelope()
    env.data.targets[1].backups = [env.data.targets[1].backups[0]]
    svc.backups = Model.reduceBackups(env)
    verify(findChild(page(), "backupGone").visible)
  }

  // omad-8c50i.66: a backup's page opened before Backups were read (from History) asks for
  // them and says nothing until they answer; then it shows the backup, or that it is gone.
  function test_a_backup_page_opened_before_backups_were_read_waits_for_them() {
    svc.backups = null
    view.nowMs = Date.parse("2100-01-01T00:00:00Z")
    view.openBackup("retail", "01RET00000000000000000000B", "The backup it came from")
    tryVerify(function() { return svc.dueReads.indexOf("backups") !== -1 }, 2000, "the page asks for Backups")
    compare(findChild(page(), "backupGone").visible, false)
    compare(findChild(page(), "pageTitle").visible, false)
    svc.backups = Model.reduceBackups(backupsEnvelope())
    verify(findChild(page(), "pageTitle").visible)
    compare(findChild(page(), "backupGone").visible, false)
    // Read, and no such backup: it is gone.
    view.pop()
    view.openBackup("retail", "01RET0000000000000000000ZZ", "The backup it came from")
    tryVerify(function() { return findChild(page(), "backupGone").visible }, 2000, "a backup Backups does not list is gone")
  }

  // bmcx.4: the card states the undo data `status -v` measured; past the cleanup rules
  // its repair is in Issues (the widget never names a problem by its id, M4-D48).
  function test_a_card_states_its_undo_data_and_its_cleanup_is_in_issues() {
    svc.targets = [svc.targets[0], Object.assign({}, svc.targets[1], {
      "undoSnapshots": { "count": 30, "prunable": 12, "oldestAt": null, "bytes": 891000000, "truncated": false } })]
    backupsReady()
    var lines = named(content(), "cardLine").map(function(l) { return l.text })
    compare(lines[lines.length - 1], "Undo data for 30 changes · 891 MB · 12 due for cleanup")
    var cleanUps = named(content(), "cleanUp")
    compare([cleanUps[0].visible, cleanUps[1].visible], [false, true])
    cleanUps[1].clicked()
    compare(view.view, "issues")
    compare(svc.runs.length, 0)
  }

  // ------------------------------------------------------------- the real service

  readonly property string planId: "01M8Q2ZZZZZZZZZZZZZZZZZZZZ"

  // omaddons launches whose argv holds `word`.
  function launches(word) {
    return ProcessRegistry.launches.filter(function(l) {
      return l.command[1] === "--json" && l.command.indexOf(word) >= 0
    })
  }

  // A storable dry run of `command` that stored planId: `data` beside its approval, and
  // the offer to apply it.
  function planPreviewJson(command, data, approval, destructive, warnings) {
    var body = { "dry_run": true, "plan_id": planId, "plan_expires_at": "2100-01-02T00:00:00Z", "precondition": "pc1:" + "a".repeat(64),
      "approval": approval }
    for (var key in data) body[key] = data[key]
    return JSON.stringify({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": command, "exit_code": 0,
      "partial": false, "warnings": warnings || [], "data": body,
      "commands": [{ "action": "apply", "command": "omaddons apply " + planId, "argv": ["omaddons", "apply", planId], "destructive": destructive }] })
  }

  function approvalOf(op, addon, from, to, reasons, scopeFields) {
    var scope = { "dependencies_added": [], "folders_removed": [], "local_changes_replaced": { "count": 0, "folders": [] },
      "source_changed": [], "while_running": false }
    for (var key in scopeFields) scope[key] = scopeFields[key]
    return { "routine": reasons.length === 0, "reasons": reasons, "scope": scope, "selection": [{ "target_key": "k-retail", "target_id": "retail",
      "addon": addon, "source": "github", "channel": "stable", "release_id": null, "asset": null, "from_version": from, "to_version": to,
      "op": op, "fields": [], "tx": null, "backup": null }] }
  }

  // The real Service on the mock Process, at rest with one client, its frame showing
  // Installed with `addons` (list -v's): `{service, frame}`.
  function realFrame(addons) {
    svc.destroy()
    svc = null
    ProcessRegistry.reset()
    var service = realService.createObject(testCase, { "bellDebounceMs": 10, "localDeadlineMs": 2000 })
    verify(service !== null)
    made = made.concat([service])
    var statusJson = JSON.stringify({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION,
      "command": "status", "exit_code": 0, "partial": false, "warnings": [], "commands": [],
      "data": { "targets": [{ "id": "retail", "running": false, "updates": { "available": 1 }, "issues": [] }],
        "summary": { "targets": 1, "running": [], "updates": { "available": 1, "targets": ["retail"] },
          "issues": { "p0": 0, "p1": 0, "p2": 0, "p3": 0 }, "errors": { "new": 0, "targets": [] },
          "check_due": false, "widget_outdated": false, "state": "updates" },
        "last_change": null, "last_change_state": "ok" } })
    launches("status")[0].process.finish(0, statusJson)
    tryCompare(service, "phase", "ok")
    // The catch-up checkpoint the first status queues (F8), done, and the refresh it rings.
    launches("--auto")[0].process.finish(0, JSON.stringify({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION,
      "command": "backup create", "exit_code": 0, "partial": false, "warnings": [], "commands": [], "data": { "targets": [] } }))
    launches("status")[1].process.finish(0, statusJson)
    var frame = make(service)
    keyClick("2")
    var list = launches("list")
    verify(list.length > 0, "switching to Installed reads list")
    list[list.length - 1].process.finish(0, JSON.stringify(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail",
      "counts": { "unmanaged": 0 }, "addons": addons }])))
    tryVerify(function() { return frame.rowCount === addons.length })
    return { "service": service, "frame": frame }
  }

  // The value of `flag` in a launch's argv ("" for none).
  function flagValue(launch, flag) {
    var at = launch.command.indexOf(flag)
    return at >= 0 && at + 1 < launch.command.length ? launch.command[at + 1] : ""
  }

  // omad-8c50i.63: a failure card's read fix is the panel's way to it. A one-addon restore
  // whose addon neither the backup nor the client holds settings of fails not_found, its
  // fix the CLI's `backup list -t retail -v`. The card's button opens Backups on that
  // client and reads it again, the card goes, and nothing runs the CLI's argv.
  function test_a_cards_way_opens_its_view_and_launches_nothing() {
    var real = realFrame([addon("Baz", "v1", "v1", "current")])
    var frame = real.frame
    var service = real.service
    var backup = JSON.parse(Fixtures.text("restore-gone")).error.details.prefix
    compare(service.run("restore_addon", { "target": "retail", "addon": "!BugGrabber", "backup": backup }, "Restore !BugGrabber's settings"), "")
    var restore = launches("restore")
    compare(restore.length, 1)
    restore[0].process.finish(3, Fixtures.text("restore-addon-nothing"))
    tryVerify(function() { return service.lastError !== null })
    compare(findChild(frame, "errorTitle").text, "That backup has no settings for !BugGrabber")
    var fix = findChild(frame, "fix_0")
    verify(fix.visible)
    compare(fix.text, "Show retail's backups")
    compare(frame.view, "installed")
    var before = ProcessRegistry.launches.length
    fix.clicked()
    compare([frame.view, frame.filter, service.lastError], ["backups", "retail", null])
    // The local lane's read in flight first: Installed's list, read again after the failure.
    var lists = launches("list").filter(function(l) { return l.process.running && l.command.indexOf("backup") < 0 })
    for (var k = 0; k < lists.length; k++) {
      lists[k].process.finish(0, JSON.stringify(listEnvelope([{ "id": "retail", "key": "k-retail", "label": "retail",
        "counts": { "unmanaged": 0 }, "addons": [addon("Baz", "v1", "v1", "current")] }])))
    }
    var since = function() { return ProcessRegistry.launches.slice(before).filter(function(l) { return l.command[1] === "--json" }) }
    tryVerify(function() { return since().some(function(l) { return l.command.indexOf("backup") >= 0 }) }, 2000, "Backups read again")
    var after = since()
    for (var i = 0; i < after.length; i++) {
      var reason = flagValue(after[i], "--reason")
      verify(after[i].command.indexOf("backup") >= 0 && after[i].command.indexOf("list") >= 0, "a backups read: " + after[i].command.join(" "))
      verify(reason.indexOf("Show ") !== 0, "the view's own read, never the card's fix run as is: " + reason)
    }
  }

  // A read the panel has no place for draws no button (omad-8c50i.63); Copy command still
  // copies the CLI's command, and a change beside it still runs.
  function test_a_read_fix_with_no_place_draws_no_button() {
    var env = { "ok": false, "error": { "code": "not_found", "message": "no such client", "fix": "omaddons targets",
      "fix_argv": ["omaddons", "targets"], "alternatives": [{ "display": "omaddons update -t retail -- Foo",
        "argv": ["omaddons", "update", "-t", "retail", "--", "Foo"] }], "details": {} } }
    svc.lastError = { "message": env.error.message, "code": env.error.code, "retry": null, "fixes": Model.fixButtons(env, svc.targets), "fixText": "" }
    laidOut()
    verify(!findChild(view, "fix_0").visible, "the list of clients has no place in the panel")
    verify(findChild(view, "fix_1").visible)
    compare(findChild(view, "fix_1").text, "Update Foo")
    findChild(view, "copyFixCommand").clicked()
    compare(svc.copies[svc.copies.length - 1], "omaddons targets")
    findChild(view, "fix_1").clicked()
    compare(json(svc.cliRuns[svc.cliRuns.length - 1]), json([["omaddons", "update", "-t", "retail", "--", "Foo"], "Update Foo"]))
    compare(svc.errorDismissals, 0, "a change's card stays until it runs")
  }

  // omad-8c50i.71: Baz on Classic Era, refused by the binary (its one release is built for
  // Retail). The card's buttons are Open its page, then Install anyway, each named as its
  // text for a screen reader. Open its page opens Baz's page by its ref over the view, and
  // the card goes with nothing run; Install anyway runs the CLI's --any-flavor install.
  function test_a_refusal_offers_its_page_then_install_anyway() {
    svc.targets = Model.reduceStatus(JSON.parse(Fixtures.text("status-wrong-flavor")), Date.now()).targets
    var env = JSON.parse(Fixtures.text("install-wrong-flavor"))
    var card = function() {
      var words = Model.errorWords(env.error, { "targets": svc.targets, "argv": ["omaddons", "install", "-t", "era", "--", "gh:o/baz"],
        "addon": "Baz" })
      svc.lastError = Object.assign({ "message": env.error.message, "code": env.error.code, "retry": null,
        "fixes": Model.fixButtons(env, svc.targets), "fixText": "" }, words)
      laidOut()
    }
    card()
    compare(findChild(view, "errorTitle").text, "Baz has no version for Classic Era")
    var buttons = [findChild(view, "fix_0"), findChild(view, "fix_1")]
    compare(buttons.map(function(b) { return [b.text, b.Accessible.name, b.visible, b.bordered] }),
      [["Open its page", "Open its page", true, false], ["Install anyway", "Install anyway", true, false]])
    var extra = findChild(view, "fix_2")
    verify(extra === null || !extra.visible, "two buttons")
    var runs = svc.cliRuns.length
    buttons[0].clicked()
    compare(view.pages.length, 1, "Baz's page opens")
    compare([view.pages[0].kind, view.pages[0].props.link], ["addon", "gh:o/baz"])
    compare([svc.lastError, svc.cliRuns.length], [null, runs], "the card goes, and nothing runs")
    verify(view.pop())
    card()
    findChild(view, "fix_1").clicked()
    compare(json(svc.cliRuns[svc.cliRuns.length - 1]), json([["omaddons", "install", "gh:o/baz", "-t", "era", "--any-flavor"], "Install anyway"]))
  }

  // `x` on an Installed row: the dry run first, its text and effects in the dialog, Yes
  // applies that preview's plan; a stale plan previews again instead of removing.
  function test_x_previews_the_removal_and_yes_runs_its_plan() {
    var real = realFrame([addon("Baz", "v1", "v1", "current")])
    var frame = real.frame
    keyClick("x")
    var preview = launches("remove")
    compare(preview.length, 1)
    verify(preview[0].command.indexOf("--dry-run") >= 0)
    compare(preview[0].command.slice(-5), ["remove", "-t", "retail", "--", "Baz"])
    var removal = function(version) {
      return planPreviewJson("remove", { "target": { "id": "retail" }, "items": [{ "name": "Baz", "version": version, "folders": ["Baz"] }],
        "reload_required": "none" }, approvalOf("remove", "Baz", version, null, ["folders_removed", "destructive"], { "folders_removed": ["Baz"] }),
        true, [{ "code": "still_required", "message": "LittleWigs still requires Baz", "fix": null }])
    }
    preview[0].process.finish(0, removal("v1"))
    tryVerify(function() { return frame.confirming })
    var sheet = findChild(frame, "planSheet")
    // The removal by name, and who else needs it: urgent, by the warning's code (its text
    // never shows). Its folder is under Details (omad-8c50i.88).
    var text = Model.dialogText(sheet.plan)
    verify(text.indexOf("Remove Baz from ") === 0, text)
    var client = text.split("\n")[0].slice("Remove Baz from ".length, -1)
    compare(text.split("\n").slice(1), ["This removes Baz v1 and its folder from " + client + ". Undo brings it back.",
      "Other addons still need Baz and won't load without it.", "Details:", "Removes the folder Baz. Undo brings it back.",
      "Other addons still need Baz and won't load without it."])
    verify(!findChild(sheet, "planDetails").visible, "Details starts closed")
    verify(sheet.destructive)
    compare(findChild(sheet, "sheetConfirm").text, String.fromCodePoint(0xF01B4) + " Remove Baz")
    compare(launches("apply").length, 0, "nothing runs before Yes")
    tryVerify(function() { return sheet.keyItem.activeFocus })
    keyClick("y")
    var apply = launches("apply")
    compare(apply.length, 1, "Yes applies the preview's plan")
    compare(apply[0].command.slice(-2), ["apply", planId])
    verify(apply[0].command.indexOf("--if-match") < 0)
    verify(apply[0].command.indexOf("--dry-run") < 0)
    compare(launches("remove").length, 1, "the removal runs only through its plan")
    // Something changed since the preview: nothing is removed, and it previews again.
    apply[0].process.finish(1, JSON.stringify({ "ok": false, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION,
      "command": "apply", "exit_code": 1, "warnings": [], "commands": [],
      "error": { "code": "plan_stale", "message": "plan " + planId + " is no longer what its preview showed", "fix": "omaddons remove Baz -t retail --dry-run",
        "fix_argv": ["omaddons", "remove", "Baz", "-t", "retail", "--dry-run"], "alternatives": [], "retryable": false, "details": { "changed": ["Baz"] } } }))
    tryVerify(function() { return launches("remove").length === 2 })
    var again = launches("remove")[1]
    verify(again.command.indexOf("--dry-run") >= 0)
    again.process.finish(0, removal("v2"))
    tryVerify(function() { return frame.confirming })
    // The banner says it changed (a part this build does not know is no word to show),
    // over the new preview's lead.
    verify(findChild(sheet, "planStale").visible)
    compare(sheet.plan.stale, "Changed since you looked: something it depends on. Nothing ran; here is what would happen now.")
    compare(sheet.plan.lead, "This removes Baz v2 and its folder from " + client + ". Undo brings it back.")
    compare(sheet.selectedIndex, 0)
    compare(launches("apply").length, 1, "apply never runs twice for one preview")
    real.service.destroy()
  }

  // Repair on a drifted Installed addon: the reinstall previews and asks first, always
  // (`preview: confirm`); Yes applies its plan.
  function test_repair_of_an_installed_drifted_addon_confirms_the_reinstall() {
    var real = realFrame([addon("Foo", "v1", "v1", "current", { "drift": { "state": "modified", "files": 1, "folders": [] } })])
    var frame = real.frame
    frame.cursorActive = true
    frame.currentView.handleKey("repair", 0)
    var preview = launches("--reinstall")
    compare(preview.length, 1)
    verify(preview[0].command.indexOf("--dry-run") >= 0)
    compare(preview[0].command.slice(-6), ["install", "-t", "retail", "--reinstall", "--", "Foo"])
    compare(real.service.action.message, "Checking what it would do…")
    preview[0].process.finish(0, planPreviewJson("install", { "target": { "id": "retail" },
      "items": [{ "name": "Foo", "status": "updated", "from_version": "v1", "to_version": "v1" }] },
      approvalOf("update", "Foo", "v1", "v1", ["reinstall"], {}), false))
    tryVerify(function() { return frame.confirming })
    var sheet = findChild(frame, "planSheet")
    // A reinstall is a repair of the addon's files, in the player's words.
    verify(sheet.plan.title.indexOf("Repair Foo on ") === 0, sheet.plan.title)
    compare(sheet.plan.confirmLabel, "Repair Foo")
    var client = sheet.plan.title.slice("Repair Foo on ".length, -1)
    compare(sheet.plan.lead, "This puts Foo's files on " + client + " back exactly as released.")
    compare([sheet.plan.items.length, sheet.plan.effects.length, sheet.plan.details.length], [0, 0, 0])
    compare(launches("apply").length, 0, "a reinstall asks first")
    tryVerify(function() { return sheet.keyItem.activeFocus })
    keyClick("y")
    compare(launches("apply").length, 1, "Yes applies the plan")
    real.service.destroy()
  }

  // ------------------------------------------------------------- a full network lane (omad-xyip6.19)

  readonly property string laneFull: Model.copy("activity.lane_full")

  // A check running on `service`'s network lane, and the most it queues behind it
  // (Model.NETWORK_QUEUE_MAX): another check and three other clients' release notes. A
  // search, an addon page's read, its releases' and Retail's release notes each need a
  // place of their own, and there is none.
  function fillNetworkLane(service) {
    verify(service.check())
    verify(service.check())
    var clients = ["era", "classic", "anniversary"]
    for (var i = 0; i < clients.length; i++) verify(service.readChangelog(clients[i], "Foo"))
    compare(service.queues.network.length, Model.NETWORK_QUEUE_MAX)
  }

  // The running check answers: the lane starts the next request, and one place is free.
  function freeOnePlace(service) {
    var checks = launches("outdated")
    checks[checks.length - 1].process.finish(0, JSON.stringify({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION,
      "command": "outdated", "exit_code": 0, "partial": false, "warnings": [], "commands": [],
      "data": { "checked_at": "2100-01-01T00:00:00Z", "targets": [], "summary": {} } }))
    compare(service.queues.network.length, Model.NETWORK_QUEUE_MAX - 1)
  }

  // A search the lane cannot take: the panel says why, the view says the search did not
  // finish (never "Searching…" with nothing on its way), the box keeps the query, and
  // Try again sends it once there is room.
  function test_a_search_the_full_network_lane_refuses_says_so_and_try_again_sends_it() {
    var real = realFrame([addon("Baz", "v1", "v1", "current")])
    var frame = real.frame
    fillNetworkLane(real.service)
    keyClick("3")
    compare(frame.view, "search")
    var search = findChild(frame, "content").item
    var field = findChild(search, "searchField")
    keyClick("s")
    tryVerify(function() { return field.activeFocus })
    field.text = "dbm"
    keyClick(Qt.Key_Return)
    compare(findChild(frame, "toastLine").text, laneFull)
    verify(findChild(findChild(frame, "toast"), "alertGlyph").visible, "a refusal carries the alert glyph")
    compare(field.text, "dbm", "the box keeps the query")
    var state = findChild(findChild(search, "viewState"), "stateEmpty")
    compare([state.sentence, state.actionText], ["The search didn't finish.", "Try again"])
    compare(launches("dbm").length, 0, "nothing was sent")
    verify(real.service.reading.indexOf("search") === -1)
    // Still full: Enter in the box asks again, and is told again.
    frame.dropNote()
    keyClick("s")
    tryVerify(function() { return field.activeFocus })
    keyClick(Qt.Key_Return)
    compare(findChild(frame, "toastLine").text, laneFull)
    compare(state.sentence, "The search didn't finish.")
    // Room again: Try again sends it.
    freeOnePlace(real.service)
    state.action()
    compare(state.sentence, "Searching…")
    verify(real.service.queues.network.some(function(r) { return r.resource === "search" && r.selection.query === "dbm" }),
      "the search waits its turn on the lane")
    real.service.destroy()
  }

  // An addon page's read the lane cannot take: the page says so where it would say
  // "Reading about it…", and the panel too; the page opened again reads it. Its Versions
  // the same way: `v` closing and opening them asks again.
  function test_an_addon_page_and_its_versions_the_full_network_lane_refuses_say_so_and_ask_again() {
    var real = realFrame([addon("Baz", "v1", "v1", "current")])
    var frame = real.frame
    fillNetworkLane(real.service)
    keyClick(Qt.Key_Return)
    tryVerify(function() { return frame.pages.length === 1 })
    var page = findChild(frame, "page").item
    compare([page.name, page.ref], ["Baz", "gh:o/baz"])
    tryCompare(findChild(page, "pageState"), "text", Model.copy("page.failed", { "why": laneFull }))
    compare(findChild(frame, "toastLine").text, laneFull)
    compare(launches("gh:o/baz").length, 0, "nothing was sent")
    // Room again: the page opened again reads it.
    freeOnePlace(real.service)
    keyClick(Qt.Key_Escape)
    tryVerify(function() { return frame.pages.length === 0 })
    keyClick(Qt.Key_Return)
    tryVerify(function() { return frame.pages.length === 1 })
    page = findChild(frame, "page").item
    tryCompare(findChild(page, "pageState"), "text", "Reading about it…")
    verify(real.service.reading.indexOf("addon_info") !== -1, "the page's read waits its turn on the lane")
    // That read took the last place: its Versions' read is refused.
    frame.cursor = 0
    frame.cursorActive = true
    frame.dropNote()
    compare(frame.notice, "")
    keyClick("v")
    compare(page.page.versions.state, "failed")
    compare(findChild(page, "versionsState").text, Model.copy("page.versions.failed", { "why": laneFull }))
    compare(findChild(frame, "toastLine").text, laneFull)
    freeOnePlace(real.service)
    keyClick("v")
    compare(page.page.versions.open, false)
    keyClick("v")
    compare(page.page.versions.state, "reading")
    compare(findChild(page, "versionsState").text, "Listing its releases…")
    verify(real.service.reading.indexOf("addon_releases") !== -1, "asked again, the releases' read waits its turn")
    real.service.destroy()
  }

  // A row's release notes the lane cannot take: the row says so, and the panel too; `e`
  // closing and opening them asks again.
  function test_release_notes_the_full_network_lane_refuses_say_so_and_e_asks_again() {
    var real = realFrame([addon("DBM", "12.1.14", "12.1.15", "update_available")])
    var frame = real.frame
    fillNetworkLane(real.service)
    keyClick("1")
    compare(frame.view, "updates")
    tryVerify(function() { return frame.rowCount === 1 })
    frame.cursor = 0
    frame.cursorActive = true
    keyClick("e")
    var entry = findChild(findChild(frame, "content").item, "updateRow_0")
    verify(findChild(entry, "notes").visible)
    compare(findChild(entry, "notesStatus").text, Model.copy("updates.notes.failed", { "why": laneFull }))
    compare(findChild(frame, "toastLine").text, laneFull)
    compare(launches("DBM").length, 0, "nothing was sent")
    freeOnePlace(real.service)
    keyClick("e")
    verify(!findChild(entry, "notes").visible)
    keyClick("e")
    compare(findChild(entry, "notesStatus").text, "Reading the release notes…")
    verify(real.service.queues.network.some(function(r) { return r.resource === "changelog" && r.target === "retail" }),
      "asked again, the notes' read waits its turn")
    real.service.destroy()
  }
}
