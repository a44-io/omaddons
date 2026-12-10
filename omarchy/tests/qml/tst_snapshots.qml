import QtQuick
import QtTest
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "../.."
import "../../ui"
import "../../Model.js" as Model
import "Versions.js" as Versions
import "Fixtures.js" as Fixtures

// Offscreen renders of every state a player can meet (the UX audit's harness, kept for
// every later widget bead). The real Service runs on the mock Process and is answered
// with the envelopes the real binary wrote in pipeline step 1 (Fixtures.js), edited
// where a state needs it (150 addons, a long name); the panel and the bar button are
// grabbed and saved as <Fixtures.SNAPSHOT_DIR>/<name>.png. In the gate the qs.Ui stubs
// draw them; `argc widget-snapshots` draws them with Omarchy's own shell kit and theme.
// The assertions are a smoke test: each PNG is written, non-empty, at the panel's size.
// Pixels are reviewed, never diffed.
TestCase {
  id: testCase
  name: "Snapshots"
  when: windowShown
  visible: true
  width: 680
  height: 1100

  // The panel as the bar's KeyboardPanel sizes it (BarWidget.qml): 600 wide by default
  // (a scene may set the minimum, 400, before it opens), at most 720 tall, inside the
  // popup card.
  property int panelWidth: 600
  readonly property int panelMaxHeight: 720
  readonly property int cardPadding: 12

  property var service: null
  property var card: null
  property var frame: null
  property var widget: null
  property var shots: []

  Component {
    id: serviceComponent
    Service {}
  }

  // The popup card the KeyboardPanel draws, with the frame inside.
  Component {
    id: cardComponent
    BorderSurface {
      id: surface
      property alias view: inner
      x: 10
      y: 10
      width: testCase.panelWidth + testCase.cardPadding * 2
      height: Math.min(inner.contentImplicitHeight, testCase.panelMaxHeight) + testCase.cardPadding * 2
      color: Commons.Color.popups.background
      borderSpec: Border.flat(Commons.Color.popups.border, 2)
      radius: Style.cornerRadius

      PanelView {
        id: inner
        x: testCase.cardPadding
        y: testCase.cardPadding
        width: testCase.panelWidth
        height: Math.min(contentImplicitHeight, testCase.panelMaxHeight)
        // As BarWidget hands down the bar's cap (1n2p.38: a long list fills it).
        heightCap: testCase.panelMaxHeight
      }
    }
  }

  // The shared components of omarchy/ui/ (§5), each in its states, in the popup card:
  // a row default, cursored, pending, inert and with a long name; the header, chips,
  // the empty state, the three notices, progress, a badge and a key hint.
  Component {
    id: galleryComponent
    BorderSurface {
      id: gallery
      property int panelWidth: 540
      readonly property var rowActions: [
        { "name": "update", "glyph": String.fromCodePoint(0xF0CE1), "tooltip": "Update (u)" },
        { "name": "notes", "glyph": String.fromCodePoint(0xF0DC9), "tooltip": "Notes (e)" },
        { "name": "pin", "glyph": String.fromCodePoint(0xF0403), "tooltip": "Pin (p)" }
      ]
      x: 10
      y: 10
      width: panelWidth + testCase.cardPadding * 2
      height: galleryColumn.implicitHeight + testCase.cardPadding * 2
      color: Commons.Color.popups.background
      borderSpec: Border.flat(Commons.Color.popups.border, 2)
      radius: Style.cornerRadius

      Column {
        id: galleryColumn
        x: testCase.cardPadding
        y: testCase.cardPadding
        width: gallery.panelWidth
        spacing: Style.spacing.md

        SectionHeader { width: parent.width; title: "Retail · running"; count: "3 updates"; buttonText: "Update Retail (3)" }
        AddonRow {
          width: parent.width; title: "DBM"; fromVersion: "12.1.14"; toVersion: "12.1.15"; band: "accent"
          meta: "2 days ago · then /reload in game"; chips: [{ "text": "Retail" }]
        }
        AddonRow {
          width: parent.width; title: "Plater"; fromVersion: "Plater-v661"; toVersion: "Plater-v662"; band: "accent"
          meta: "5 h ago"; cursored: true; actions: gallery.rowActions
          chips: [{ "text": "Retail" }, { "text": "beta" }]
        }
        AddonRow {
          width: parent.width; title: "WeakAuras"; fromVersion: "5.19.2"; toVersion: "5.20.0"; pending: true
          pendingText: "Updating… downloading (2 of 3)"
        }
        AddonRow {
          width: parent.width; title: "Details_DamageMeter_StreamerModeAndPluginsCollection_Classic"; toVersion: "v662.20251109"
          band: "urgent"; meta: "WoWInterface · files changed on disk (3)"
          chips: [{ "text": "changed on disk", "urgent": true }, { "text": "Retail" }]
        }
        AddonRow {
          width: parent.width; title: "Questie"; toVersion: "12.1.1"; inert: true
          meta: "inert: the panel is from another version"
        }
        Separator { width: parent.width }
        Row {
          spacing: Style.spacing.md
          Chip { text: "Classic Era" }
          Chip { text: "files changed"; urgent: true }
          Badge { count: 3 }
          Badge { count: 2; urgent: true }
        }
        ProgressBar { width: parent.width; fraction: 0.4 }
        ProgressBar { width: parent.width }
        EmptyState {
          width: parent.width; glyph: String.fromCodePoint(0xF05E0); sentence: "All up to date. Checked 25 min ago."
          actionText: "Check for updates"; actionTooltip: "Check for updates (c)"
        }
        NoticeCard {
          width: parent.width; kind: "failure"; title: "Couldn't reach GitHub"; body: "Check the connection."
          buttons: [{ "name": "retry", "text": "Try again" }]; dismissible: true
        }
        NoticeCard { width: parent.width; kind: "info"; title: "Some errors couldn't be read yet: the game was writing." }
        NoticeCard { width: parent.width; kind: "success"; title: "Updated 3 addons on Retail"; buttons: [{ "name": "undo", "text": "Undo" }] }
      }
    }
  }

  // An open sheet over a panel-sized area: the plan sheet's shape.
  Component {
    id: sheetGalleryComponent
    Rectangle {
      property int panelWidth: 540
      x: 10
      y: 10
      width: panelWidth + testCase.cardPadding * 2
      height: 360
      color: Commons.Color.popups.background

      Sheet {
        anchors.fill: parent
        opened: true
        title: "Remove DBM from Retail?"
        confirmText: "Remove"
        destructive: true
        confirmGlyph: String.fromCodePoint(0xF01B4)
        selectedIndex: 0

        PlainLabel { width: parent.width; text: "This removes DBM 12.1.15 and its folder from Retail. Undo brings it back." }
        PlainLabel { width: parent.width; text: "Other addons still need DBM and won't load without it."; color: Model.dimColor(Commons.Color.foreground, Commons.Color.popups.background) }
      }
    }
  }

  // Every cell of one view's state matrix (design doc §7, 1n2p.19), each as ViewState
  // draws Model.viewState's answer, under the cell's name.
  Component {
    id: statesGalleryComponent
    Rectangle {
      // Not `states`: that is every Item's own list of States.
      id: matrix
      property int panelWidth: 540
      property string view: "updates"
      readonly property var cells: testCase.stateCells(view)
      x: 10
      y: 10
      width: panelWidth + testCase.cardPadding * 2
      height: statesColumn.implicitHeight + testCase.cardPadding * 2
      color: Commons.Color.popups.background

      Column {
        id: statesColumn
        x: testCase.cardPadding
        y: testCase.cardPadding
        width: matrix.panelWidth
        spacing: Style.spacing.md

        // By index: each cell's state stays the JavaScript object Model.viewState made.
        Repeater {
          model: matrix.cells.length

          Column {
            required property int index
            readonly property var cell: matrix.cells[index]
            width: statesColumn.width
            spacing: Style.spacing.xs

            SectionHeader { width: parent.width; title: cell.title }
            ViewState { width: parent.width; viewState: cell.state }
          }
        }
      }
    }
  }

  // The bar's PluginBarApi facade, as much of it as the bar button reads.
  Component {
    id: barApiComponent
    QtObject {
      property var shell: null
      property color foreground: Commons.Color.foreground
      property color barForeground: Commons.Color.foreground
      property color urgent: Commons.Color.urgent
      property string fontFamily: Style.font.family
      property bool vertical: false
      property int barSize: 26
      property bool foregroundAnimationEnabled: false
      function showTooltip(item, text) {}
      function hideTooltip(item) {}
    }
  }

  Component {
    id: barComponent
    BarWidget {}
  }

  // The bar as it sits on screen: a strip in the bar's background with the button,
  // drawn four times larger so the glyph and the badge can be read.
  Component {
    id: stripComponent
    Item {
      property alias strip: strip
      x: 10
      y: 10
      width: strip.width * strip.scale
      height: strip.height * strip.scale

      Rectangle {
        id: strip
        width: 120
        height: 30
        scale: 4
        transformOrigin: Item.TopLeft
        color: Commons.Color.background
      }
    }
  }

  // ---------------------------------------------------------------- the binary

  // The command words and arguments after the standard flags (tst_plans.qml's).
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

  function pending() {
    var out = []
    for (var i = 0; i < ProcessRegistry.launches.length; i++) {
      var launch = ProcessRegistry.launches[i]
      if (launch.command[1] !== "--json") continue
      var p = launch.process
      if (!p || p.running !== true) continue
      out.push(launch)
    }
    return out
  }

  // A fixture envelope as an object, to edit; its text, to answer with.
  function fixture(name) { return JSON.parse(Fixtures.text(name)) }
  function text(env) { return JSON.stringify(env) }
  function ok(command, data) {
    return text({ "ok": true, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION, "command": command,
      "exit_code": 0, "partial": false, "data": data, "warnings": [], "commands": [] })
  }

  // What the binary answers, by the request's words: a scene maps a resource to an
  // envelope (`{text, code}`), and a resource the scene leaves out stays running.
  function answerOf(scene, w) {
    var dry = false
    if (w[0] === "status") return scene.status
    if (w[0] === "list") return scene.list
    if (w[0] === "errors" && w[1] === "dismiss") return scene.dismiss
    if (w[0] === "errors" && w.indexOf("--raw-details") !== -1) return scene.errorsRaw
    if (w[0] === "errors") return scene.errors
    if (w[0] === "backup" && w[1] === "list" && w.indexOf("-v") !== -1) return scene.backupsDetail
    if (w[0] === "backup" && w[1] === "list") return scene.backups
    if (w[0] === "backup" && w[1] === "create" && w.indexOf("--auto") !== -1)
      return { "text": ok("backup create", { "dry_run": false, "run": null, "targets": [] }) }
    if (w[0] === "search" && w.indexOf("--catalog") !== -1) return scene.catalog
    if (w[0] === "search") return scene.search
    // An addon page's Versions (1n2p.24) read its releases.
    if (w[0] === "info" && w.indexOf("--releases") !== -1) return scene.releases
    if (w[0] === "info") return scene.changelog
    // omaddons' settings, for the settings sheet (1n2p.31).
    if (w[0] === "config" && w.length === 1) return scene.config
    if (w[0] === "outdated") return scene.check
    return scene[w[0]]
  }

  // Answers every running request the scene has an answer for, as the lanes start
  // them, until none is left to answer.
  function settle(scene) {
    for (var round = 0; round < 60; round++) {
      var answered = 0
      var running = pending()
      for (var i = 0; i < running.length; i++) {
        var answer = answerOf(scene, words(running[i].command))
        if (!answer) continue
        if (answer.stderr) for (var j = 0; j < answer.stderr.length; j++) running[i].process.emitStderr(answer.stderr[j])
        running[i].process.finish(answer.code || 0, answer.text, "streamFirst")
        answered++
      }
      wait(answered ? 5 : 20)
      if (!answered && round > 2) break
    }
  }

  function the(name, code) { return { "text": Fixtures.text(name), "code": code || 0 } }

  // ---------------------------------------------------------------- the scenes

  // A fresh Service on a fresh mock; `missing` makes the binary absent, and `extra`
  // overrides its timings.
  function start(missing, extra) {
    if (service) service.destroy()
    service = null
    wait(0)
    ProcessRegistry.reset()
    ProcessRegistry.missingBinary = missing === true
    Quickshell.resetDetachedCommands()
    var props = { "bellDebounceMs": 10, "localDeadlineMs": 600000, "networkDeadlineMs": 600000, "killGraceMs": 60, "streamGraceMs": 30 }
    if (extra) for (var key in extra) props[key] = extra[key]
    service = serviceComponent.createObject(testCase, props)
    verify(service !== null)
  }

  // The service answered with `scene`, the panel open on `view` (and `filter`).
  function open(scene, view, filter) {
    start(false)
    settle(scene)
    show(scene, view, filter)
  }

  function show(scene, view, filter) {
    if (!card) {
      card = cardComponent.createObject(testCase, { })
      verify(card !== null)
      frame = card.view
    }
    frame.svc = service
    service.setPanelOpen("snapshots", true)
    frame.opened = true
    if (view && view !== frame.view) frame.showView(view)
    frame.filter = filter || ""
    settle(scene)
  }

  function closePanel() {
    if (card) card.destroy()
    card = null
    frame = null
    if (widget) widget.destroy()
    widget = null
    if (stripHolder) stripHolder.destroy()
    stripHolder = null
  }

  function init() {
    closePanel()
  }

  function cleanup() {
    closePanel()
    panelWidth = 600
    if (service) service.destroy()
    service = null
    ProcessRegistry.reset()
    wait(0)
  }

  // ---------------------------------------------------------------- the renders

  // The bytes of a file the test wrote (QML_XHR_ALLOW_FILE_READ=1 in the pipeline).
  function fileSize(path) {
    var xhr = new XMLHttpRequest()
    xhr.open("GET", "file://" + path, false)
    xhr.responseType = "arraybuffer"
    try {
      xhr.send()
    } catch (e) {
      return -1
    }
    return xhr.response ? xhr.response.byteLength : -1
  }

  // More than one colour among a grid of samples: something was drawn.
  function drawn(image) {
    var first = String(image.pixel(0, 0))
    for (var x = 0; x < image.width; x += Math.max(1, Math.floor(image.width / 24)))
      for (var y = 0; y < image.height; y += Math.max(1, Math.floor(image.height / 24)))
        if (String(image.pixel(x, y)) !== first) return true
    return false
  }

  // `blank` allows a render with nothing drawn: the stub kit's bar button has no glyph.
  // Every render is also held to the accessibility walk (1n2p.40).
  function save(item, name, blank) {
    wait(60)
    var image = grabImage(item)
    verify(image.width > 0 && image.height > 0, name + ": an empty grab")
    if (!blank) verify(drawn(image), name + ": nothing drawn")
    compare(unnamedControls(item).join("; "), "", name + ": a control a screen reader cannot name")
    if (Fixtures.SNAPSHOT_DIR === "") return image
    var path = Fixtures.SNAPSHOT_DIR + "/" + name + ".png"
    image.save(path)
    verify(fileSize(path) > 0, name + ": " + path + " was not written")
    shots = shots.concat([name])
    return image
  }

  // The panel at the size the bar gives it.
  function shoot(name) {
    wait(30)
    var image = save(card, name)
    compare(image.width, panelWidth + cardPadding * 2, name + ": the panel's width")
    verify(image.height <= panelMaxHeight + cardPadding * 2, name + ": taller than the panel's cap")
    compare(overflowing(frame).join("; "), "", name + ": drawn past the panel's edge or a clip")
  }

  // The visible items drawn past the panel's left or right edge, or past the sides of a
  // clipping ancestor (where their text would be cut) (1n2p.39). Vertical overflow is a
  // scroll area's to show.
  function overflowing(root) {
    var out = []
    var walk = function(item, left, right) {
      for (var i = 0; i < item.children.length; i++) {
        var c = item.children[i]
        if (!c.visible || c.opacity === 0 || c.width <= 0 || c.height <= 0) continue
        // Both edges through the transforms between them (the text zoom scales a canvas).
        var x = c.mapToItem(root, 0, 0).x
        var end = c.mapToItem(root, c.width, 0).x
        if (x < left - 1 || end > right + 1) {
          out.push((c.objectName || String(c).split("(")[0]) + " at " + Math.round(x) + ".." + Math.round(end)
            + " in " + Math.round(left) + ".." + Math.round(right))
        }
        walk(c, c.clip ? Math.max(left, x) : left, c.clip ? Math.min(right, end) : right)
      }
    }
    walk(root, 0, root.width)
    return out
  }

  // The roles a control a player acts on takes: what a screen reader announces as
  // something to press, pick, type into or open (1n2p.40).
  readonly property var controlRoles: [Accessible.Button, Accessible.CheckBox, Accessible.RadioButton,
    Accessible.ComboBox, Accessible.EditableText, Accessible.ListItem, Accessible.PageTab, Accessible.MenuItem,
    Accessible.Link, Accessible.Slider, Accessible.SpinBox, Accessible.ButtonMenu, Accessible.ButtonDropDown]

  // A pointer target: a MouseArea that takes a button (a hover-only one takes none).
  function clickable(item) {
    return item.pressAndHoldInterval !== undefined && item.acceptedButtons !== undefined
      && item.acceptedButtons !== Qt.NoButton
  }

  // A box a player types into.
  function typable(item) {
    return item.cursorPosition !== undefined && item.selectByMouse !== undefined && item.readOnly === false
  }

  // The visible controls of `root` a screen reader cannot announce (1n2p.40). A control
  // is a pointer target or a text box; it is named by the nearest item at or above it
  // that sets an Accessible role, which must be a control's role with a name. An item
  // marked `Accessible.ignored` (a sheet's backdrop, whose way out is Esc) is skipped.
  function unnamedControls(root) {
    var out = []
    var describe = function(item, why) {
      var path = []
      for (var p = item; p && p !== root && path.length < 4; p = p.parent)
        if (p.objectName) path.unshift(p.objectName)
      return (path.join(" > ") || "(unnamed)") + " " + String(item).split("(")[0] + ": " + why
    }
    var check = function(item) {
      for (var p = item; p; p = p.parent) {
        var a = p.Accessible
        if (a.ignored === true) return
        if (a.role === Accessible.NoRole) continue
        if (controlRoles.indexOf(a.role) === -1) out.push(describe(item, "inside a " + a.role + " role, none of its own"))
        else if (String(a.name || "") === "") out.push(describe(item, "role " + a.role + " has no name"))
        return
      }
      out.push(describe(item, "no role"))
    }
    var walk = function(item) {
      for (var i = 0; i < item.children.length; i++) {
        var c = item.children[i]
        if (!c.visible || c.opacity === 0) continue
        if (clickable(c) || typable(c)) check(c)
        walk(c)
      }
    }
    walk(root)
    return out
  }

  // ---------------------------------------------------------------- envelopes

  function statusFrom(name, edit) {
    var env = fixture(name)
    if (edit) edit(env)
    return { "text": text(env) }
  }

  // The `list -v` fixture's first addon as the template of `count` addons over its
  // clients: one in three behind, one pinned, one modified, one a dependency.
  function bigList(count, longName) {
    var env = fixture("list")
    var template = env.data.targets[1].addons[0]
    var lists = []
    for (var t = 0; t < env.data.targets.length; t++) lists.push([])
    for (var i = 0; i < count; i++) {
      var a = JSON.parse(JSON.stringify(template))
      a.name = i === 7 && longName ? longName : "Addon" + ("00" + (i + 1)).slice(-3)
      a.folders = [a.name]
      a.version = "v1." + i
      var behind = i % 3 === 0
      a.latest = { "version": behind ? "v1." + (i + 1) : a.version, "status": behind ? "update_available" : "current",
        "source": "github", "release_id": "gh:o/" + a.name.toLowerCase() + "@v1." + (i + 1), "asset": a.name + ".zip" }
      if (i % 17 === 5) {
        a.pinned = true
        a.latest.status = "pinned"
      }
      if (i % 23 === 4) a.drift = { "state": "modified", "files": 3, "folders": [] }
      if (i % 11 === 2) {
        a.reason = "dependency"
        a.required_by = ["Addon001"]
      }
      lists[i % lists.length].push(a)
    }
    // These addons alone: not the scene's own that omaddons doesn't manage.
    for (var k = 0; k < lists.length; k++) {
      env.data.targets[k].addons = lists[k]
      env.data.targets[k].unmanaged_addons = []
    }
    return { "text": text(env) }
  }

  function longNameList() {
    var env = fixture("list")
    var a = env.data.targets[1].addons[0]
    a.name = "Details_DamageMeter_StreamerModeAndPluginsCollection_Classic"
    a.folders = [a.name]
    return { "text": text(env) }
  }

  // The `list` fixture with every waiting update's versions as long as real release tags
  // (omad-39he), lengthened in place as longNameList lengthens a name: Plater's, and
  // Details', wider than a row at 400 wide with the text zoomed to 2.
  function longVersionsList() {
    var env = fixture("list")
    var tags = [["Plater-v661", "Plater-v662"], ["Details.20251102.13711.165", "Details.20251109.13800.170"]]
    var n = 0
    for (var t = 0; t < env.data.targets.length; t++)
      for (var i = 0; i < env.data.targets[t].addons.length; i++) {
        var a = env.data.targets[t].addons[i]
        if (!a.latest || a.latest.status !== "update_available") continue
        a.version = tags[n % tags.length][0]
        a.latest.version = tags[n % tags.length][1]
        n++
      }
    verify(n >= 2, "the list fixture has " + n + " waiting updates; the scene needs two")
    return { "text": text(env) }
  }

  function upToDate() {
    var env = fixture("list")
    for (var t = 0; t < env.data.targets.length; t++)
      for (var i = 0; i < env.data.targets[t].addons.length; i++) {
        var a = env.data.targets[t].addons[i]
        a.latest = { "version": a.version, "status": "current", "source": a.latest ? a.latest.source : null,
          "release_id": null, "asset": null }
      }
    return { "text": text(env) }
  }

  function emptyList() {
    var env = fixture("list")
    for (var t = 0; t < env.data.targets.length; t++) env.data.targets[t].addons = []
    return { "text": text(env) }
  }

  function manyBackups(count) {
    var env = fixture("backups")
    var template = env.data.targets[0].backups[0]
    var list = []
    for (var i = 0; i < count; i++) {
      var b = JSON.parse(JSON.stringify(template))
      b.id = template.id.slice(0, 20) + ("00000" + i).slice(-6)
      b.kind = i % 4 === 0 ? "manual" : "auto"
      b.trigger = b.kind === "auto" ? (i % 2 ? "post_session" : "pre_change") : null
      b.consistency = i % 7 === 3 ? "best_effort" : "stable"
      list.push(b)
    }
    env.data.targets[0].backups = list
    env.data.targets[0].shown = count
    env.data.targets[0].total = count
    return { "text": text(env) }
  }

  function noBackups() {
    var env = fixture("backups")
    env.data.targets[0].backups = []
    env.data.targets[0].shown = 0
    env.data.targets[0].total = 0
    return { "text": text(env) }
  }

  function manyResults(count) {
    var env = fixture("search")
    var list = []
    for (var i = 0; i < count; i++) {
      var r = JSON.parse(JSON.stringify(env.data.results[i % env.data.results.length]))
      r.name = r.name + (i >= env.data.results.length ? " " + (i + 1) : "")
      list.push(r)
    }
    env.data.results = list
    return { "text": text(env) }
  }

  function noResults() {
    var env = fixture("search")
    env.data.results = []
    return { "text": text(env) }
  }

  function noErrors() {
    var env = fixture("errors")
    for (var t = 0; t < env.data.targets.length; t++) {
      env.data.targets[t].addons = []
      if (env.data.targets[t].summary) {
        env.data.targets[t].summary.new = 0
        env.data.targets[t].summary.entries = 0
      }
    }
    return { "text": text(env) }
  }

  // Updates behind on two clients, Lua errors on retail: the everyday scene.
  function everyday() {
    return { "status": the("status-updates"), "list": the("list"), "errors": the("errors"), "backups": the("backups"),
      "backupsDetail": the("backups-detail"), "changelog": the("changelog"), "history": the("history") }
  }

  // ---------------------------------------------------------------- phases

  function test_phase_starting() {
    start(false)
    show({ }, "updates")
    compare(service.phase, "starting")
    shoot("phase-starting")
  }

  function test_phase_missing_binary() {
    start(true)
    wait(30)
    show({ }, "updates")
    compare(service.phase, "missing")
    shoot("phase-missing")
  }

  // Its buttons wrap at 400 px with the text zoomed, never past the panel's edge
  // (found by omad-8c50i.54's settings-binary-missing).
  function test_phase_missing_binary_400_zoomed() {
    panelWidth = 400
    start(true)
    wait(30)
    show({ }, "updates")
    frame.uiScale = 2.0
    compare(service.phase, "missing")
    var buttons = findChild(frame, "cardButtons")
    verify(buttons !== null && buttons.visible, "the card has its buttons")
    shoot("phase-missing-400-x20")
  }

  function test_phase_unreachable() {
    start(false)
    settle({ "status": { "text": "", "code": 101,
      "stderr": ["thread 'main' panicked at src/app/status.rs:120:5:", "called `Option::unwrap()` on a `None` value"] } })
    show({ }, "updates")
    compare(service.phase, "unreachable")
    compare(service.phaseCard.kind, "malformed")
    shoot("phase-unreachable")
  }

  // A status read past its deadline (1n2p.34): stopped, said in words, retried.
  function test_phase_timeout() {
    start(false, { "localDeadlineMs": 40 })
    tryVerify(function() { return service.phase === "unreachable" }, 2000, "the status read times out")
    show({ }, "updates")
    compare(service.phaseCard.kind, "timeout")
    shoot("phase-timeout")
  }

  // A child that never ends, even after SIGKILL (1n2p.34): let go, the lane freed.
  function test_phase_stuck() {
    start(false, { "localDeadlineMs": 40, "killGraceMs": 30 })
    var launches = pending()
    for (var i = 0; i < launches.length; i++) {
      launches[i].process.ignoreTerm = true
      launches[i].process.ignoreKill = true
    }
    tryVerify(function() { return service.phase === "unreachable" && !!service.phaseCard && service.phaseCard.kind === "stuck" }, 2000,
      "the watchdog lets the status read go")
    // The read the opened panel asks for runs under the usual deadline, unanswered, so
    // the card stays the one the watchdog left.
    service.localDeadlineMs = 600000
    show({ }, "updates")
    compare(service.phaseCard.kind, "stuck")
    shoot("phase-stuck")
  }

  // omad-widget-plugin-3bcbh.4: an omaddons older than the panel needs (contract 1.1):
  // read-only, with the mise command that upgrades it, shown and copied, never run.
  function test_phase_too_old() {
    var scene = everyday()
    open(scene, "updates")
    service.refresh()
    settle({ "status": statusFrom("status-updates", function(env) { env.schema_version = "1.1" }) })
    compare(service.phase, "incompatible")
    compare(service.phaseCard.kind, "too_old")
    shoot("phase-too-old")
  }

  // A panel older than omaddons (contract 2.0): read-only, with Omarchy's plugin update.
  function test_phase_too_new() {
    var scene = everyday()
    open(scene, "updates")
    service.refresh()
    settle({ "status": statusFrom("status-updates", function(env) { env.schema_version = "2.0" }) })
    compare(service.phase, "incompatible")
    compare(service.phaseCard.kind, "too_new")
    shoot("phase-too-new")
  }

  // A change a crash cut off (1n2p.34): announced above the view, from `status` alone.
  function test_interrupted_change() {
    var scene = everyday()
    scene.status = statusFrom("status-updates", function(env) {
      env.data.journal = { "pending": 1, "in_progress": false }
      env.data.targets[1].attention = ["journal_pending"]
    })
    open(scene, "updates")
    verify(service.interrupted !== null, "the change is announced")
    shoot("interrupted-change")
  }

  // A read whose child the watchdog let go (1n2p.34): the failure card, with Copy details.
  function test_failure_stuck() {
    open(everyday(), "updates")
    service.lastError = { "message": Model.failureWords(Model.copy("check.action"), "stuck"), "code": "stuck", "fixes": [], "fixText": "",
      "details": Model.failureDetails({ "label": Model.copy("check.action"), "outcome": "stuck", "argv": ["omaddons", "outdated"], "tail": [] }, {}, "0.1.0") }
    shoot("failure-stuck")
  }

  // A change the binary refused, in its code's words (omad-8c50i.18): `argv` run from the
  // Updates view, its every request answered with `error` (exit `code`).
  function refused(argv, error, code) {
    var scene = everyday()
    open(scene, "updates")
    scene[argv[1]] = { "code": code, "text": text({ "ok": false, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION,
      "command": argv[1], "exit_code": code, "partial": false, "data": null, "warnings": [], "commands": [],
      "error": Object.assign({ "fix": null, "fix_argv": null, "alternatives": [], "retryable": false }, error) }) }
    compare(service.runCliArgv(argv, "Update"), "")
    settle(scene)
    verify(service.lastError !== null && service.lastError.title !== "", "a failure card in words")
  }

  function gameRunning() {
    refused(["omaddons", "update", "-t", "retail", "--", "Foo"], { "code": "game_running",
      "message": "World of Warcraft is running and has loaded Foo (Interface/AddOns/Foo/Foo.toc); quit it first",
      "details": { "target": "retail", "reason": "loaded_toc", "ops": [{ "op": "replace", "folder": "Foo" }] } }, 4)
  }

  function noCompatibleRelease() {
    refused(["omaddons", "install", "-t", "era", "--", "gh:WeakAuras/WeakAuras2"], { "code": "no_compatible_release",
      "message": "no release of gh:WeakAuras/WeakAuras2 has an asset for classic_era (tried WeakAuras-5.20.0.zip: built for mainline)",
      "details": { "ref": "gh:WeakAuras/WeakAuras2", "target": "era",
        "tried": [{ "asset": "WeakAuras-5.20.0.zip", "code": "wrong_flavor", "message": "built for mainline" }] } }, 3)
  }

  function test_failure_game_running() {
    gameRunning()
    compare(findChild(frame, "errorTitle").text, "Quit Retail first: Foo is loaded")
    shoot("failure-game-running")
  }

  // At 400 px with Details open: the CLI's own message, wrapped under the buttons.
  function test_failure_game_running_details_400() {
    panelWidth = 400
    gameRunning()
    findChild(frame, "errorDetails").clicked()
    verify(findChild(frame, "errorDetailsText").visible)
    shoot("failure-game-running-details-400")
  }

  function test_failure_no_compatible_release() {
    noCompatibleRelease()
    compare(findChild(frame, "errorTitle").text, "WeakAuras2 has no version for Classic Era")
    shoot("failure-no-compatible-release")
  }

  function test_failure_no_compatible_release_400() {
    panelWidth = 400
    noCompatibleRelease()
    shoot("failure-no-compatible-release-400")
  }

  // A restore of a backup pruned since the panel read it (omad-8c50i.63), as the binary
  // answers it: the card in its own words, and its fix the way to Retail's backups,
  // bordered beside Copy command. No "Try the fix".
  function restoreGone() {
    var gone = JSON.parse(Fixtures.text("restore-gone")).error
    refused(["omaddons", "backup", "restore", "-t", "retail", "--", gone.details.prefix], gone, 3)
    compare(findChild(frame, "errorTitle").text, "That backup is gone")
    var fix = findChild(frame, "fix_0")
    compare([fix.text, fix.visible, fix.bordered], ["Show Retail's backups", true, true])
    verify(findChild(frame, "copyFixCommand").visible)
  }

  function test_failure_restore_gone() {
    restoreGone()
    shoot("failure-restore-gone")
  }

  // At 400 px: the buttons wrap, none clipped.
  function test_failure_restore_gone_400() {
    panelWidth = 400
    restoreGone()
    shoot("failure-restore-gone-400")
  }

  function test_phase_no_clients() {
    var scene = { "status": statusFrom("status-idle", function(env) {
      env.data.targets = []
      env.data.summary.targets = 0
      env.data.last_change = null
    }), "list": { "text": ok("list", { "targets": [] }) }, "errors": { "text": ok("errors", { "targets": [] }) },
      "backups": { "text": ok("backup list", { "targets": [] }) } }
    open(scene, "updates")
    compare(service.targets.length, 0)
    shoot("phase-no-clients")
  }

  // omad-8c50i.15: the Addons view with no client on this computer is the welcome card
  // alone, with no share header above it and Check for updates dimmed.
  function test_installed_no_clients() {
    var scene = { "status": the("status-none"), "list": { "text": ok("list", { "targets": [] }) },
      "errors": { "text": ok("errors", { "targets": [] }) }, "backups": { "text": ok("backup list", { "targets": [] }) } }
    open(scene, "installed")
    var header = findChild(frame.current, "shareHeader")
    verify(header !== null && !header.visible, "no share header")
    compare(header.height, 0)
    verify(!findChild(frame, "checkButton").enabled)
    shoot("installed-no-clients")
  }

  // The welcome card's Add a client folder (1n2p.32): the page with its path box, a
  // relative path refused in words; Add, then Browse where the shell's panel can step
  // aside (omad-8c50i.70), the line under both. At both widths, and at 400 px with the
  // text zoomed.
  function firstRunAddClient(zoom) {
    var scene = { "status": the("status-none"), "list": { "text": ok("list", { "targets": [] }) },
      "errors": { "text": ok("errors", { "targets": [] }) }, "backups": { "text": ok("backup list", { "targets": [] }) } }
    open(scene, "updates")
    frame.shellYields = true
    frame.uiScale = zoom || 1.0
    verify(frame.stateAction("add"), "the page opens")
    var field = findChild(frame.current, "pathField")
    verify(field !== null)
    field.text = "Games/World of Warcraft"
    frame.current.add()
    var add = findChild(frame.current, "addClient")
    var browse = findChild(frame.current, "browseClient")
    verify(browse.visible, "Browse is offered")
    wait(30)
    verify(browse.x >= add.x + add.width && browse.y === add.y, "after Add, on its line")
    verify(findChild(frame.current, "addClientNote").mapToItem(frame.current, 0, 0).y >= add.mapToItem(frame.current, 0, add.height).y,
      "the line under both")
  }

  function test_first_run_add_client() {
    firstRunAddClient()
    shoot("first-run-add-client")
  }

  function test_first_run_add_client_400() {
    panelWidth = 400
    firstRunAddClient()
    shoot("first-run-add-client-400")
  }

  function test_first_run_add_client_400_zoomed() {
    panelWidth = 400
    firstRunAddClient(2.0)
    shoot("first-run-add-client-400-x20")
  }

  // The same page after a folder with no client (omad-8c50i.77), as the binary answers it:
  // the card's title and sentence, no fix button (the CLI's `omaddons targets` lists
  // clients in a terminal, which the panel shows nowhere), and Copy command.
  function noClientThere() {
    var scene = { "status": the("status-none"), "list": { "text": ok("list", { "targets": [] }) },
      "errors": { "text": ok("errors", { "targets": [] }) }, "backups": { "text": ok("backup list", { "targets": [] }) },
      "targets": the("targets-add-none", 3) }
    open(scene, "updates")
    verify(frame.stateAction("add"), "the page opens")
    findChild(frame.current, "pathField").text = "/srv/empty folder"
    frame.current.add()
    settle(scene)
    tryVerify(function() { return findChild(frame, "errorCard").visible }, 2000, "the failure card shows")
    compare(findChild(frame, "errorTitle").text, "No game client in that folder")
    verify(findChild(frame, "errorSentence").visible)
    var fix = findChild(frame, "fix_0")
    verify(fix === null || !fix.visible, "no Try the fix")
    verify(findChild(frame, "copyFixCommand").visible)
  }

  function test_first_run_add_client_no_client_there() {
    noClientThere()
    shoot("first-run-no-client-there")
  }

  function test_first_run_add_client_no_client_there_400() {
    panelWidth = 400
    noClientThere()
    shoot("first-run-no-client-there-400")
  }

  // ---------------------------------------------------------------- Updates

  function test_updates_loading() {
    var scene = everyday()
    delete scene.list
    open(scene, "updates")
    shoot("updates-loading")
  }

  function test_updates_empty() {
    var scene = everyday()
    scene.status = the("status-idle")
    scene.list = upToDate()
    open(scene, "updates")
    shoot("updates-empty")
  }

  // omad-8c50i.39: no client manages an addon and every client holds some to take over:
  // the sentence for all of them and its two buttons with their keys, at the narrowest
  // panel too.
  function takeOverScene() {
    var scene = everyday()
    var env = fixture("status-updates")
    verify(env.data.targets.length >= 2, "the status fixture has two clients")
    for (var t = 0; t < env.data.targets.length; t++) {
      var target = env.data.targets[t]
      target.addons = Object.assign({}, target.addons, { "total": 0 })
      target.adoptable = 3 + t
      target.adoptable_addons = 2 + t
      // Nothing managed waits for an update either.
      if (target.updates) target.updates = Object.assign({}, target.updates, { "available": 0, "pinned": 0, "blocked": 0, "failed": 0 })
    }
    env.data.summary.updates = { "available": 0, "targets": [] }
    scene.status = { "text": text(env) }
    scene.list = emptyList()
    return scene
  }

  function test_updates_take_over() {
    open(takeOverScene(), "updates")
    verify(Model.offersTakeOver(findChild(frame.currentView, "viewState").viewState))
    shoot("updates-take-over")
  }

  function test_installed_take_over_400() {
    panelWidth = 400
    open(takeOverScene(), "installed")
    verify(Model.offersTakeOver(findChild(frame.currentView, "viewState").viewState))
    shoot("installed-take-over-400")
  }

  // Its two buttons at 400 px with the text doubled, no key cap beside either: each inside
  // the panel, the second under the first (omad-8c50i.46).
  function test_installed_take_over_400_zoomed() {
    panelWidth = 400
    open(takeOverScene(), "installed")
    frame.uiScale = 2.0
    var empty = findChild(frame.currentView, "stateEmpty")
    verify(empty !== null && empty.visible, "the take-over sentence")
    // The panel's content scrolled to its end, where the buttons are.
    var flick = findChild(frame, "contentFlick")
    wait(30)
    flick.contentY = Math.max(0, flick.contentHeight - flick.height)
    shoot("installed-take-over-400-x20")
  }

  function test_updates_short() {
    open(everyday(), "updates")
    shoot("updates-short")
  }

  // After an undo (RG-36): the release it left, skipped, its row cursored with Offer again.
  function test_updates_skipped() {
    var scene = { "status": the("skip-undone-status"), "list": the("skip-undone-list"), "errors": the("errors"),
      "backups": the("backups"), "history": the("skip-history") }
    open(scene, "updates")
    compare(frame.currentView.rows.map(function(r) { return r.kind }), ["skipped"])
    frame.cursor = 0
    frame.cursorActive = true
    shoot("updates-skipped")
  }

  // Offer again's plan sheet (RG-36): the release offered again, named.
  function test_confirm_offer_again() {
    var scene = { "status": the("skip-undone-status"), "list": the("skip-undone-list"), "errors": the("errors"),
      "backups": the("backups"), "history": the("skip-history") }
    open(scene, "updates")
    scene.unskip = the("skip-unskip-preview")
    var offer = Model.rowAction(frame.currentView.rows[0], "skip")
    compare(service.run(offer.template, offer.slots, offer.label), "")
    settle(scene)
    verify(service.confirm !== null, "Offer again's plan sheet")
    shoot("confirm-offer-again")
  }

  // The frame (design doc §2.1) at the minimum width: glyph tabs, the view named in the
  // content, one part of the meta line, no detail.
  function test_frame_at_400() {
    panelWidth = 400
    open(everyday(), "updates")
    verify(frame.narrow)
    shoot("frame-400-updates")
  }

  function test_frame_issues_at_400() {
    panelWidth = 400
    var scene = everyday()
    scene.status = the("status-attention")
    open(scene, "issues")
    shoot("frame-400-issues")
  }

  // One client in scope: its name in the scope Dropdown, its own header with Update
  // Retail where All shows it; the hero says "omaddons" alone (omad-224l).
  function test_frame_one_client() {
    open(everyday(), "updates", "retail")
    compare(findChild(frame, "hero").title, "omaddons")
    compare(findChild(frame, "scope").currentLabel(), "Retail")
    shoot("frame-540-one-client")
  }

  // The text zoom (Ctrl+=, three steps): every glyph and gap 1.3 times, in the same panel.
  function test_frame_text_zoom() {
    open(everyday(), "updates")
    frame.uiScale = 1.3
    settle(everyday())
    shoot("frame-540-text-zoom")
  }

  function test_updates_one_client_running() {
    var scene = everyday()
    scene.status = the("status-running")
    open(scene, "updates", "retail")
    shoot("updates-filter-running")
  }

  // The names of a view's rows of one client and kind, in the order shown.
  function namesOf(rows, target, kind) {
    return rows.filter(function(r) { return r.target === target && (!kind || r.kind === kind) })
      .map(function(r) { return r.name })
  }

  function test_updates_long() {
    var scene = everyday()
    scene.list = bigList(150, "")
    open(scene, "updates")
    // Under Qt's own sort (omad-1tnk): each client's updates in the order list -v gave.
    var era = namesOf(frame.current.rows, "era", "update")
    verify(era.length > 20, "era's updates: " + era.length)
    compare(era, era.slice().sort(), "era's updates in name order")
    shoot("updates-long")
  }

  function test_updates_long_name() {
    var scene = everyday()
    scene.list = longNameList()
    open(scene, "updates")
    shoot("updates-long-name")
  }

  function test_updates_release_notes() {
    open(everyday(), "updates")
    frame.cursor = 0
    frame.cursorActive = true
    frame.textKey("e")
    settle(everyday())
    shoot("updates-release-notes")
  }

  // Check now (UX-01, 1n2p.18): the activity bar says so at once, then counts what the
  // CLI reports, with Cancel.
  function test_updates_checking() {
    open(everyday(), "updates")
    frame.textKey("c")
    settle({ })
    shoot("updates-checking")
    var check = null
    var running = pending()
    for (var i = 0; i < running.length; i++) if (words(running[i].command)[0] === "outdated") check = running[i]
    verify(check !== null, "the check runs")
    check.process.emitStderr(JSON.stringify({ "event": "progress", "phase": "fetch", "message": "gh:o/foo", "current": 12,
      "total": 42, "target": null, "ref": "gh:o/foo" }))
    wait(20)
    shoot("updates-checking-counted")
  }

  // The key reference (`?`) over Updates.
  function test_help_reference() {
    open(everyday(), "updates")
    frame.textKey("?")
    settle(everyday())
    shoot("help-updates")
  }

  // ---------------------------------------------------------------- Installed

  function test_installed_loading() {
    var scene = everyday()
    delete scene.list
    open(scene, "installed")
    shoot("installed-loading")
  }

  function test_installed_empty() {
    var scene = everyday()
    scene.list = emptyList()
    open(scene, "installed")
    shoot("installed-empty")
  }

  function test_installed_short() {
    var scene = everyday()
    scene.list = the("list-markers")
    open(scene, "installed")
    shoot("installed-short")
  }

  // omad-take-over-follow-ups-hh9z7.4: the addons omaddons doesn't manage, after a
  // client's own; the group of the ones left alone closed, then open; every client's
  // section under All; and the narrowest panel, at the largest text zoom too.
  function unmanagedScene(name) {
    var scene = everyday()
    scene.status = the("status-" + name)
    scene.list = the("list-" + name)
    return scene
  }

  function leftAloneOpened() {
    var view = frame.currentView
    var at = view.rows.map(function(r) { return r.kind }).indexOf("left_alone_title")
    verify(at >= 0, "a Left alone title")
    frame.moveCursor(at)
    view.handleKey("enter", at)
    compare(view.rows[at + 1].kind, "left_alone", "the group opened")
  }

  function test_installed_unmanaged() {
    open(unmanagedScene("unmanaged"), "installed", "retail")
    compare(frame.currentView.rows.map(function(r) { return r.name }).join(), "Baz,DBM,Loose,MyAddon")
    frame.moveCursor(1)
    shoot("installed-unmanaged")
  }

  function test_installed_unmanaged_all() {
    open(unmanagedScene("unmanaged"), "installed")
    shoot("installed-unmanaged-all")
  }

  function test_installed_left_alone() {
    open(unmanagedScene("left-alone"), "installed", "retail")
    shoot("installed-left-alone")
    leftAloneOpened()
    shoot("installed-left-alone-open")
  }

  function test_installed_left_alone_400() {
    panelWidth = 400
    open(unmanagedScene("left-alone"), "installed", "retail")
    leftAloneOpened()
    shoot("installed-left-alone-400")
  }

  function test_installed_unmanaged_400_zoomed() {
    panelWidth = 400
    open(unmanagedScene("unmanaged"), "installed", "retail")
    frame.uiScale = 2.0
    var flick = findChild(frame, "contentFlick")
    wait(30)
    flick.contentY = Math.max(0, flick.contentHeight - flick.height)
    shoot("installed-unmanaged-400-x20")
  }

  // A client that manages nothing: the take-over sentence, then what is there.
  function test_installed_unmanaged_none_managed() {
    open(unmanagedScene("unmanaged"), "installed", "era")
    verify(findChild(frame.currentView, "stateEmpty").visible, "the empty state above the section")
    shoot("installed-unmanaged-none-managed")
  }

  function test_installed_long() {
    var scene = everyday()
    scene.list = bigList(150, "Details_DamageMeter_StreamerModeAndPluginsCollection_Classic")
    open(scene, "installed")
    shoot("installed-long")
  }

  function test_installed_long_name() {
    var scene = everyday()
    scene.list = longNameList()
    open(scene, "installed")
    shoot("installed-long-name")
  }

  // The share header zoomed (omad-8c50i.10): Paste list alone at the right above a fresh
  // install's empty state, and both buttons above a short list at the narrowest panel and
  // the largest text zoom, inside the panel either way.
  function test_installed_empty_text_zoom() {
    var scene = everyday()
    scene.list = emptyList()
    open(scene, "installed")
    frame.uiScale = 1.3
    settle(scene)
    verify(!findChild(frame.currentView, "copyList").visible, "nothing to copy")
    shoot("installed-empty-text-zoom")
  }

  function test_installed_short_at_400_text_zoom() {
    panelWidth = 400
    var scene = everyday()
    scene.list = the("list-markers")
    open(scene, "installed")
    frame.uiScale = 2.0
    settle(scene)
    verify(findChild(frame.currentView, "copyList").visible)
    shoot("installed-short-400-text-zoom")
  }

  // The rebuilt Addons view (1n2p.22) at the minimum width: a row keeps its first chip
  // and its cursored row one action (design doc §5.3).
  function test_installed_long_at_400() {
    panelWidth = 400
    var scene = everyday()
    scene.list = bigList(150, "Details_DamageMeter_StreamerModeAndPluginsCollection_Classic")
    open(scene, "installed")
    frame.cursor = 0
    frame.cursorActive = true
    shoot("installed-long-400")
  }

  // omad-8c50i.74, over the restore scene's real `list -v`: WeakAuras, backed up, offers
  // Restore its settings among its buttons; !BugGrabber, with no settings anywhere, has
  // no restore button, and `r` there says why in the corner toast. At 540 and at 400 px,
  // where a cursored row shows its first button alone.
  function test_installed_restore_mixed() {
    var widths = [540, 400]
    for (var i = 0; i < widths.length; i++) {
      closePanel()
      panelWidth = widths[i]
      var scene = everyday()
      scene.status = the("restore-status")
      scene.list = the("list-restore")
      open(scene, "installed")
      compare(JSON.stringify(frame.currentView.rows.map(function(r) { return [r.name, r.restore.offered] })),
        JSON.stringify([["!BugGrabber", false], ["WeakAuras", true]]))
      frame.cursor = 1
      frame.cursorActive = true
      shoot("installed-restore-mixed-" + widths[i])
      frame.cursor = 0
      frame.act("r")
      compare(frame.keyNote, "!BugGrabber has no saved settings yet.")
      tryCompare(findChild(frame, "toast"), "opacity", 1, 1000)
      shoot("installed-restore-none-" + widths[i])
    }
  }

  // One client: problems first, then waiting updates, a dependency under the addon that
  // needs it, the cursored row's buttons.
  function test_installed_one_client() {
    var scene = everyday()
    scene.list = bigList(150, "")
    open(scene, "installed", "retail")
    frame.cursor = 0
    frame.cursorActive = true
    shoot("installed-one-client")
  }

  // `/` with a word typed: the box, "n of m", what it matches.
  function test_installed_filter() {
    var scene = everyday()
    scene.list = bigList(150, "")
    open(scene, "installed")
    var installed = frame.currentView
    installed.handleKey("filter", 0)
    findChild(installed, "filterField").text = "addon01"
    compare(findChild(installed, "filterCount").text, installed.rows.length + " of 150")
    shoot("installed-filter")
    findChild(installed, "filterField").text = "nothing like it"
    shoot("installed-filter-none")
    installed.escapeFilter()
  }

  // ---------------------------------------------------------------- Issues

  function test_issues_loading() {
    var scene = everyday()
    delete scene.errors
    open(scene, "issues")
    shoot("issues-loading")
  }

  function test_issues_empty() {
    var scene = everyday()
    scene.status = the("status-idle")
    scene.errors = noErrors()
    open(scene, "issues")
    shoot("issues-empty")
  }

  function test_issues_problem() {
    var scene = everyday()
    scene.status = the("status-attention")
    open(scene, "issues")
    shoot("issues-problem")
  }

  // ---------------------------------------------------------------- Errors (1n2p.27)

  function test_errors_lua_errors() {
    var scene = everyday()
    scene.status = the("status-errors")
    open(scene, "errors")
    frame.cursor = 0
    frame.cursorActive = true
    shoot("errors-lua-errors")
  }

  // `y` on a row: the copy's flash in the corner toast, on the footer row (omad-92d5).
  function test_errors_copy_flash() {
    var scene = everyday()
    scene.status = the("status-errors")
    open(scene, "errors")
    frame.cursor = 0
    frame.cursorActive = true
    verify(frame.flash("Copied the report on Foo", true))
    tryCompare(findChild(frame, "toast"), "opacity", 1, 1000)
    shoot("errors-copy-flash")
  }

  function test_errors_partial_read() {
    var scene = everyday()
    scene.status = the("status-errors-partial")
    scene.errors = the("errors-partial")
    open(scene, "errors")
    shoot("errors-partial-read")
  }

  // Enter on Foo: its page, every error and its stack (§2.4).
  function test_errors_page() {
    var scene = everyday()
    scene.status = the("status-errors")
    open(scene, "errors")
    var errors = frame.currentView
    verify(errors.rows.length > 0)
    errors.openPage(errors.rows[0])
    shoot("errors-page")
  }

  // omad-8c50i.74, over the restore scene's real reads: Foo's error (its folder in the
  // backup) offers Restore its settings; Bar's (a folder no backup holds) doesn't, its
  // `r` saying why, and its page has no Restore button.
  function test_errors_restore_mixed() {
    var scene = everyday()
    scene.status = the("restore-status")
    scene.list = the("list-restore")
    scene.errors = the("errors-restore")
    open(scene, "errors")
    var errors = frame.currentView
    var at = function(addon) {
      for (var i = 0; i < errors.rows.length; i++) if (errors.rows[i].addon === addon) return i
      return -1
    }
    verify(at("Foo") >= 0 && at("Bar") >= 0)
    frame.cursor = at("Foo")
    frame.cursorActive = true
    shoot("errors-restore-mixed")
    frame.cursor = at("Bar")
    frame.act("r")
    compare(frame.keyNote, "No backup has Bar's settings.")
    tryCompare(findChild(frame, "toast"), "opacity", 1, 1000)
    shoot("errors-restore-none")
    errors.openPage(errors.rows[at("Bar")])
    verify(!findChild(frame, "pageRestore").visible)
    shoot("errors-page-no-restore")
  }

  // RG-65, after an update broke something (journey J7's scene, from the real binary):
  // Foo's row says what it came after; its page says what changed before the error, how
  // strongly, and offers Go back; Go back's plan sheet.
  function rollbackScene() {
    var scene = everyday()
    scene.status = the("rollback-status")
    scene.errors = the("rollback-errors")
    scene.list = the("rollback-list")
    return scene
  }

  function test_errors_after_change() {
    open(rollbackScene(), "errors")
    verify(frame.currentView.rows[0].chips.some(function(c) { return c.text === Model.copy("errors.tag.update") }), "the row's tag")
    frame.cursor = 0
    frame.cursorActive = true
    shoot("errors-after-change")
  }

  // Foo's page, the linked error's section in view, its Go back cursored.
  function whatChanged(scene) {
    open(scene, "errors")
    var errors = frame.currentView
    errors.openPage(errors.rows[0])
    var page = findChild(frame, "page").item
    var list = findChild(page, "errors")
    for (var i = 0; i < list.count; i++) {
      var section = findChild(list.itemAt(i), "change")
      if (section && section.visible) return page
    }
    fail("no linked error's section")
  }

  function test_errors_page_what_changed() {
    whatChanged(rollbackScene())
    shoot("errors-page-what-changed")
  }

  function test_errors_page_what_changed_at_400() {
    panelWidth = 400
    whatChanged(rollbackScene())
    shoot("errors-page-what-changed-400")
  }

  function test_confirm_go_back() {
    var scene = rollbackScene()
    var page = whatChanged(scene)
    scene.skip = the("rollback-preview")
    verify(page.handleKey("enter", 0), "Enter runs the first way back")
    settle(scene)
    verify(service.confirm !== null, "Go back's plan sheet")
    compare(service.confirm.sheet.confirmLabel, Model.copy("sheet.confirm.rollback.one"))
    shoot("confirm-go-back")
  }

  function test_issues_long() {
    var scene = everyday()
    scene.status = statusFrom("status-attention", function(env) {
      var target = env.data.targets[0]
      var issue = target.issues[0]
      var many = []
      for (var i = 0; i < 24; i++) {
        var copy = JSON.parse(JSON.stringify(issue))
        copy.addon = "Addon" + ("00" + (i + 1)).slice(-3)
        copy.title = copy.addon + "'s files changed on disk (" + (i + 1) + " files)"
        many.push(copy)
      }
      target.issues = many
      env.data.summary.issues.p2 = many.length
    })
    open(scene, "issues")
    // Under Qt's own sort (omad-1tnk): the problems in the order status ranked them.
    var titles = Model.issueRows(Model.issueSections(service.targets, [], "", service.machineIssues))
      .filter(function(r) { return r.kind === "problem" }).map(function(r) { return r.title })
    compare(titles.length, 24)
    for (var i = 0; i < titles.length; i++)
      verify(titles[i].indexOf("Addon" + ("00" + (i + 1)).slice(-3) + "'s") === 0, "problem " + i + ": " + titles[i])
    shoot("issues-long")
  }

  // A long problem and a long client name (1n2p.28): the sentence wraps, never elides.
  function test_issues_long_name() {
    var scene = everyday()
    scene.status = statusFrom("status-attention", function(env) {
      var target = env.data.targets[0]
      target.display_name = "Details_DamageMeter_StreamerModeAndPluginsCollection_Classic's own client"
      target.issues[0].addon = "Details_DamageMeter_StreamerModeAndPluginsCollection_Classic"
      target.issues[0].title = target.issues[0].addon + "'s folder is gone, and so are the 14 folders of its plugins"
      // Its fix names it too (the button cuts it), as does status's recommendation of
      // the same reinstall, which the row's fix stands for.
      var argv = target.issues[0].remediation.argv
      argv[argv.indexOf("Baz")] = target.issues[0].addon
      target.issues[0].remediation.command = argv.join(" ")
      env.commands[0].argv = argv.slice()
      env.commands[0].command = argv.join(" ")
    })
    open(scene, "issues")
    shoot("issues-long-name")
  }

  // Nothing needs fixing, and what `status` suggests (1n2p.28): take over, check, back up.
  function test_issues_suggestions() {
    var scene = everyday()
    scene.status = the("status-check-due")
    open(scene, "issues")
    shoot("issues-suggestions")
  }

  // omad-take-over-follow-ups-hh9z7.1: two clients' take-overs as `status` folds them, one
  // row with Take over all, at the panel's width and at the narrowest.
  function takeOverAllScene() {
    var scene = everyday()
    scene.status = the("status-adoptable-clients")
    scene.list = the("list-adoptable-clients")
    return scene
  }

  function test_issues_take_over_all() {
    open(takeOverAllScene(), "issues")
    var offers = frame.currentView.rows.filter(function(r) { return !!r.go && r.go.kind === "adopt" })
    compare(offers.length, 1)
    compare([offers[0].target, offers[0].fixLabel], ["", "Take over all"])
    shoot("issues-take-over-all")
  }

  function test_issues_take_over_all_400() {
    panelWidth = 400
    open(takeOverAllScene(), "issues")
    shoot("issues-take-over-all-400")
  }

  // A forced repair (1n2p.28, design doc §6.5.4): Explain and Copy command, never a fix.
  function test_issues_terminal_only() {
    var scene = everyday()
    scene.status = the("setaside-status")
    open(scene, "issues")
    frame.cursor = 0
    frame.cursorActive = true
    shoot("issues-terminal-only")
  }

  // The problem's page: the doctor's explanation, then the command for a terminal.
  function test_issues_page() {
    var scene = everyday()
    scene.status = the("setaside-status")
    scene.doctor = the("setaside-explain")
    open(scene, "issues")
    var issues = frame.currentView
    verify(issues.rows.length > 0)
    issues.openPage(issues.rows[0])
    settle(scene)
    shoot("issues-page")
  }

  // A machine problem the doctor repairs, under "This computer".
  function test_issues_repair() {
    var scene = everyday()
    scene.status = the("repair-status")
    open(scene, "issues")
    shoot("issues-repair")
  }

  // ---------------------------------------------------------------- the addon page (1n2p.23)

  // Foo's page from Addons: its two clients, what its read brought (its notes, why its
  // source said nothing more), its folders and its Lua errors on Retail.
  function test_addon_page() {
    var scene = everyday()
    open(scene, "installed")
    frame.openAddon("Foo", "gh:o/foo")
    settle(scene)
    var page = findChild(frame, "page").item
    compare(page.page.state, "")
    verify(page.page.notes.length > 0, "its release notes")
    frame.cursor = 1
    frame.cursorActive = true
    shoot("addon-page")
  }

  // A source pasted in Search that no record or catalog names (omad-8c50i.75), once its
  // read answers as the binary does (`name` null): titled by what GitHub calls it, Skada,
  // with no empty line under the title.
  function test_addon_page_pasted_source() {
    var scene = everyday()
    scene.changelog = the("info-unnamed")
    open(scene, "search")
    frame.openLink("https://github.com/Skada-Damage-Meter/Skada")
    settle(scene)
    var page = findChild(frame, "page").item
    compare([page.page.state, page.page.title, page.page.name], ["", "Skada", ""])
    verify(!findChild(page, "pageName").visible, "no empty line under the title")
    shoot("addon-page-pasted-source")
  }

  // Its Folders (omad-z3ur): Foo_Config gone from Retail's disk, beside the alert glyph,
  // and the two clients sharing one AddOns folder, as status's typed warning names them;
  // the older release note folded under the newest; and LibNowhere, which no client has,
  // with Install it on the cursored Retail line's client.
  function test_addon_page_folders() {
    var scene = everyday()
    var list = fixture("list")
    list.data.targets.forEach(function(t) {
      t.addons.forEach(function(a) {
        if (a.name !== "Foo" || t.id !== "retail") return
        a.folders = ["Foo", "Foo_Config"]
        a.missing_folders = ["Foo_Config"]
      })
    })
    scene.list = { "text": text(list), "code": 0 }
    var status = fixture("status-updates")
    status.warnings = [{ "code": "target_addons_shared", "message": "era and retail share one AddOns directory",
      "fix": "manage these addons from one client", "fix_argv": null, "targets": ["era", "retail"] }]
    scene.status = { "text": text(status), "code": 0 }
    var changelog = fixture("changelog")
    changelog.data.changelog.entries.push({ "version": "v1.1", "published_at": changelog.data.changelog.entries[0].published_at,
      "text": "Settings\n- a panel for the pull timer\n- fewer chat messages" })
    changelog.data.installed.forEach(function(r) { if (r.toc) r.toc.dependencies = ["LibNowhere"] })
    scene.changelog = { "text": text(changelog), "code": 0 }
    open(scene, "installed")
    frame.openAddon("Foo", "gh:o/foo")
    settle(scene)
    var page = findChild(frame, "page").item
    verify(page.page.folders.some(function(f) { return f.missingText !== "" }), "a folder gone from disk")
    verify(page.page.folders.some(function(f) { return f.sharedText !== "" }), "a shared AddOns folder")
    compare(JSON.stringify(page.page.notes.map(function(n) { return n.folded })), JSON.stringify([false, true]))
    frame.cursor = page.rows.map(function(l) { return l.target }).indexOf("retail")
    frame.cursorActive = true
    compare(findChild(page, "installDependency_LibNowhere").text, "Install it on Retail")
    frame.showItem(findChild(page, "installDependency_LibNowhere"))
    shoot("addon-page-folders")
  }

  // Its Versions on Retail (1n2p.24), over the binary's Versions scene: following beta,
  // the channels with their newest, and each release with its date, channel and how
  // likely it loads, the installed one marked; the cursor on the older stable release.
  function test_addon_page_versions() {
    var scene = { "status": the("versions-status"), "list": the("versions-list-beta"), "errors": { "text": ok("errors", { "targets": [] }) },
      "backups": { "text": ok("backup list", { "targets": [] }) }, "changelog": the("changelog"), "history": the("history-empty"),
      "releases": the("versions-releases") }
    open(scene, "installed")
    frame.openAddon("Foo", "gh:o/foo")
    settle(scene)
    var page = findChild(frame, "page").item
    frame.cursor = 0
    frame.cursorActive = true
    verify(page.handleKey("versions", 0))
    settle(scene)
    compare(page.page.versions.state, "")
    compare(page.page.versions.lines.length, 6)
    frame.cursor = 5
    shoot("addon-page-versions")
  }

  // A source that serves only its newest release says so; the channels stay.
  function test_addon_page_versions_latest_only() {
    var releases = fixture("versions-releases")
    releases.data.releases = null
    releases.data.releases_unavailable = { "reason": "source_lists_latest_only" }
    var scene = { "status": the("versions-status"), "list": the("versions-list-beta"), "errors": { "text": ok("errors", { "targets": [] }) },
      "backups": { "text": ok("backup list", { "targets": [] }) }, "changelog": the("changelog"), "history": the("history-empty"),
      "releases": { "text": text(releases) } }
    open(scene, "installed")
    frame.openAddon("Foo", "gh:o/foo")
    settle(scene)
    var page = findChild(frame, "page").item
    frame.cursor = 0
    frame.cursorActive = true
    verify(page.handleKey("versions", 0))
    settle(scene)
    compare(findChild(page, "versionsState").text, "Its source offers only its newest release.")
    shoot("addon-page-versions-latest")
  }

  // omad-8c50i.49: Versions only where there is a version to choose. The home of three
  // clients that has nothing installed, and the page of `ref` read with `info`.
  function perClient(info) {
    return { "status": the("per-client-status"), "list": the("per-client-list"), "errors": { "text": ok("errors", { "targets": [] }) },
      "backups": { "text": ok("backup list", { "targets": [] }) }, "changelog": the(info), "history": the("history-empty") }
  }

  // A GitHub release made for Retail alone: on Classic Era's cursored line, whose newest
  // is not made for it, the read's look-back found v1, an older release that is
  // (omad-8c50i.78): Install here, then Versions; 4.3.4's line, which none is made for,
  // has Versions alone; Retail's has Install here and Versions.
  function test_addon_page_not_made_for() {
    var scene = perClient("info-gh-per-client")
    open(scene, "installed")
    frame.openAddon("Vuh", "gh:o/vuh")
    settle(scene)
    var page = findChild(frame, "page").item
    compare(page.page.state, "")
    compare(page.page.clients.map(function(l) { return [l.target, l.actions.map(function(a) { return a.name })] }),
      [["cata", ["versions"]], ["era", ["install", "versions"]], ["retail", ["install", "versions"]]])
    frame.cursor = 1
    frame.cursorActive = true
    shoot("addon-page-not-made-for")
  }

  // WowAce lists its releases but answers no look-back: on the 4.3.4 client, which its
  // newest is not made for, the cursored line has no button at all.
  function test_addon_page_not_made_for_no_versions() {
    var scene = perClient("info-wowace-per-client")
    open(scene, "installed")
    frame.openAddon("BugGrabber", "wowace:bug-grabber")
    settle(scene)
    var page = findChild(frame, "page").item
    compare(page.page.state, "")
    compare(page.page.clients.map(function(l) { return [l.target, l.actions.map(function(a) { return a.name })] }),
      [["cata", []], ["era", ["install", "versions"]], ["retail", ["install", "versions"]]])
    frame.cursor = 0
    frame.cursorActive = true
    shoot("addon-page-not-made-for-no-versions")
  }

  // omad-8c50i.59: BugGrabber, a catalog name with a build per client family, under All
  // on a retail and a 3.3.5a home. Each line is judged by its client's own build: both
  // probably work, neither says not made for this client. The 3.3.5a line's own build,
  // r152, lists no versions to choose, so its cursored line shows Install here alone
  // (`page-variant-builds`); Retail's shows Install here and Versions
  // (`page-variant-builds-forever`).
  function test_addon_page_with_a_build_per_client() {
    var scene = { "status": the("status-variants"), "list": { "text": ok("list", { "targets": [] }) },
      "errors": { "text": ok("errors", { "targets": [] }) }, "backups": { "text": ok("backup list", { "targets": [] }) },
      "changelog": the("info-variants"), "history": the("history-empty") }
    open(scene, "installed")
    frame.openAddon("BugGrabber", "wowace:bug-grabber")
    settle(scene)
    var page = findChild(frame, "page").item
    compare(page.page.state, "")
    compare(page.page.clients.map(function(l) { return [l.target, l.meta, l.ref, l.actions.map(function(a) { return a.name })] }), [
      ["retail", "not installed · probably works here", "wowace:bug-grabber", ["install", "versions"]],
      ["wotlk", "not installed · probably works here", "wowace:bug-grabber#r152", ["install"]]])
    frame.cursor = 1
    frame.cursorActive = true
    shoot("page-variant-builds")
    frame.cursor = 0
    shoot("page-variant-builds-forever")
  }

  // Its read still running: the local facts, and "Reading about it…".
  function test_addon_page_reading() {
    var scene = everyday()
    delete scene.changelog
    open(scene, "installed")
    frame.openAddon("Foo", "gh:o/foo")
    settle(scene)
    compare(findChild(frame, "page").item.page.state, "reading")
    shoot("addon-page-reading")
  }

  // Three pages deep at 400 px (omad-8c50i.51): the trail's words elided beside Web page
  // at the back row's right end, both inside the panel.
  function test_addon_page_trail_400() {
    panelWidth = 400
    var scene = everyday()
    open(scene, "installed")
    frame.openAddon("Details! Damage Meter", "wowi:23056")
    frame.openAddon("Recount Damage Meter", "wowi:7000")
    frame.openAddon("Foo", "gh:o/foo")
    settle(scene)
    compare(frame.pages.length, 3)
    verify(findChild(frame, "pageWeb").visible, "Web page")
    var back = findChild(frame, "backButton")
    verify(back.width < back.implicitWidth, "the trail elides")
    shoot("addon-page-trail-400")
  }

  // `y` on Foo's page at 400 px (omad-8c50i.51): what was copied and what it is for, the
  // whole sentence in the corner toast, never the ref.
  function test_addon_page_copied_400() {
    panelWidth = 400
    var scene = everyday()
    open(scene, "installed")
    frame.openAddon("Foo", "gh:o/foo")
    settle(scene)
    verify(frame.flash(Model.copyFlash(true, Model.refCopied("Foo", "gh:o/foo")), true))
    tryCompare(findChild(frame, "toast"), "opacity", 1, 1000)
    compare(findChild(frame, "toastLine").text, "Copied Foo's source: paste it in Search to open its page")
    shoot("addon-page-copied-400")
  }

  // A WowAce addon installed nowhere (omad-8c50i.53), over the binary's read of it: no
  // description, so its byline "WowAce" and why its source says nothing more are two dim
  // lines, set a paragraph apart.
  function test_addon_page_no_description() {
    var scene = everyday()
    scene.changelog = the("info-wowace")
    open(scene, "installed")
    frame.openAddon("BugGrabber", "wowace:bug-grabber")
    settle(scene)
    var page = findChild(frame, "page").item
    compare([page.page.byline, page.page.summary, page.page.why], ["WowAce", "", "Its source says nothing more about it."])
    shoot("addon-page-no-description")
  }

  // Foo installed at its newest (omad-8c50i.52), over the binary's reads of that home:
  // What's new says nothing is newer, in dim caption, then v2's own note, and no More on
  // link after it (omad-8c50i.89): the back row's Web page is the way out.
  function test_addon_page_current() {
    var scene = everyday()
    scene.status = the("current-status")
    scene.list = the("current-list")
    scene.changelog = the("changelog-current")
    open(scene, "installed")
    frame.openAddon("Foo", "gh:o/foo")
    settle(scene)
    var page = findChild(frame, "page").item
    compare([page.page.state, page.page.notesNone, page.page.notes.length, page.page.homepage],
      ["", "No release is newer than the one installed.", 1, "https://github.com/o/foo"])
    var note = findChild(page, "note_" + page.page.notes[0].key)
    verify(findChild(page, "notesNone").visible && note.visible, "the sentence and the note show")
    compare(findChild(page, "notesLink"), null, "no More on link")
    frame.showItem(note)
    shoot("addon-page-current")
  }

  // ---------------------------------------------------------------- Backups

  function test_backups_loading() {
    var scene = everyday()
    delete scene.backups
    open(scene, "backups")
    shoot("backups-loading")
  }

  function test_backups_empty() {
    var scene = everyday()
    scene.backups = noBackups()
    open(scene, "backups")
    shoot("backups-empty")
  }

  // omad-8c50i.12: a fresh install whose clients all back up automatically and have none
  // yet. The header says it once, with what a backup is, and each card holds its name
  // and Back up.
  function test_backups_fresh_install() {
    var scene = everyday()
    var status = fixture("status-updates")
    for (var i = 0; i < status.data.targets.length; i++) {
      var b = status.data.targets[i].backups
      if (b) {
        b.auto = { "mode": "daily", "capability": "supported", "last": null }
        b.count = 0
      }
    }
    scene.status = { "text": text(status) }
    var none = fixture("backups")
    none.data.targets = []
    scene.backups = { "text": text(none) }
    open(scene, "backups")
    compare(JSON.stringify(frame.currentView.header), JSON.stringify([
      "Automatic backups are on. Before the day's first change and after you play, omaddons saves your game options, keybindings, macros, chat and every addon's settings.",
      "No backups yet."]))
    verify(frame.currentView.sections.length > 1, "a card per client")
    verify(frame.currentView.sections.every(function(s) { return s.lines.length === 0 }), "each card holds a name and Back up")
    shoot("backups-fresh")
  }

  // omad-8c50i.40: a client never started (era: no WTF/) has nothing to back up, so its
  // card says so and offers no Back up; with automatic backups off, the header still
  // says what a backup saves. `width` is the panel's.
  function neverStarted(width) {
    panelWidth = width
    var scene = everyday()
    var status = fixture("status-updates")
    for (var i = 0; i < status.data.targets.length; i++) {
      var b = status.data.targets[i].backups
      if (!b) continue
      b.auto = { "mode": "off", "capability": "supported", "last": null }
      if (status.data.targets[i].id === "era") {
        b.wtf = "absent"
        b.count = 0
      }
    }
    scene.status = { "text": text(status) }
    // `backup list` says the same: off everywhere, and no backup of era.
    var listed = fixture("backups")
    listed.data.targets = listed.data.targets.filter(function(t) { return t.target.id !== "era" })
    for (var j = 0; j < listed.data.targets.length; j++) listed.data.targets[j].auto = { "mode": "off", "capability": "supported", "last": null }
    scene.backups = { "text": text(listed) }
    open(scene, "backups")
    compare(frame.currentView.header[0],
      "Automatic backups are off. A backup saves your game options, keybindings, macros, chat and every addon's settings.")
    var era = frame.currentView.sections.filter(function(s) { return s.target === "era" })[0]
    compare(era.backUp, null)
    compare(era.lines[0], "Nothing to back up yet. Classic Era makes its settings the first time it starts.")
  }

  function test_backups_never_started() {
    neverStarted(600)
    shoot("backups-never-started")
  }

  function test_backups_never_started_400() {
    neverStarted(400)
    shoot("backups-never-started-400")
  }

  function test_backups_short() {
    open(everyday(), "backups")
    shoot("backups-short")
  }

  function test_backups_long() {
    var scene = everyday()
    scene.backups = manyBackups(50)
    open(scene, "backups")
    shoot("backups-long")
  }

  // A backup's page (1n2p.29): when, size, the addons whose settings it holds, the cursor
  // on the first with its Enter hint.
  function test_backup_page() {
    var scene = everyday()
    open(scene, "backups")
    var b = fixture("backups").data.targets[0].backups[0]
    verify(frame.openBackup("retail", b.id, "backup"))
    settle(scene)
    frame.moveCursor(0)
    shoot("backup-page")
  }

  // 1n2p.40: no keyboard trap. Esc leaves every sheet and every page the panel opens on
  // the real service: in at most two presses (a box with the keys gives them back
  // first), never closing the panel while a layer is still open, and the keys come back
  // to the panel's own catcher.
  function test_esc_leaves_every_sheet_and_page() {
    var pagesGone = function() { return frame.pages.length === 0 }
    var layers = [
      { "name": "key reference", "view": "updates", "open": function() { frame.textKey("?") },
        "gone": function() { return !frame.helpOpen } },
      { "name": "settings", "view": "updates", "open": function() { frame.settingsOpen = true },
        "gone": function() { return !frame.settingsOpen } },
      { "name": "restore chooser", "view": "installed",
        "open": function() { verify(frame.openChooser({ "target": "retail", "addon": "Foo" })) },
        "gone": function() { return !findChild(frame, "chooser").opened } },
      { "name": "addon page", "view": "installed", "open": function() { frame.openAddon("Foo", "gh:o/foo") }, "gone": pagesGone },
      { "name": "backup page", "view": "backups",
        "open": function() { verify(frame.openBackup("retail", fixture("backups").data.targets[0].backups[0].id, "backup")) },
        "gone": pagesGone },
      { "name": "change page", "view": "history", "open": function() {
          var rows = frame.currentView.rows.filter(function(r) { return r.kind === "update" })
          frame.openChange(rows[0].key, rows[0].title)
        }, "gone": pagesGone },
      { "name": "errors page", "view": "errors", "status": "status-errors",
        "open": function() { frame.currentView.openPage(frame.currentView.rows[0]) }, "gone": pagesGone },
      { "name": "problem page", "view": "issues", "status": "setaside-status",
        "open": function() { frame.currentView.openPage(frame.currentView.rows[0]) }, "gone": pagesGone },
      // No client yet (with one, the page goes back as the scan lists it). Its path box
      // has the keys: the first Esc leaves the box, the second the page.
      { "name": "add a client", "view": "updates", "first": true, "open": function() { verify(frame.stateAction("add")) },
        "gone": pagesGone },
      { "name": "plan sheet", "view": "installed", "list": "plan-list", "open": function(scene) {
          scene.remove = the("plan-remove")
          compare(service.run("remove", { "target": "retail", "addon": "Bar" }, "Remove Bar"), "")
        }, "gone": function() { return service.confirm === null } }
    ]
    for (var i = 0; i < layers.length; i++) {
      var layer = layers[i]
      cleanup()
      var scene = everyday()
      scene.config = the("config")
      scene.doctor = the("setaside-explain")
      if (layer.status) scene.status = the(layer.status)
      if (layer.list) scene.list = the(layer.list)
      if (layer.first) {
        scene = { "status": the("status-none"), "list": { "text": ok("list", { "targets": [] }) },
          "errors": { "text": ok("errors", { "targets": [] }) }, "backups": { "text": ok("backup list", { "targets": [] }) } }
      }
      open(scene, layer.view)
      var closed = 0
      frame.closeRequested.connect(function() { closed++ })
      layer.open(scene)
      settle(scene)
      verify(!layer.gone(), layer.name + ": open")
      var presses = 0
      while (!layer.gone() && presses < 2) {
        frame.focusItem.forceActiveFocus()
        keyClick(Qt.Key_Escape)
        settle(scene)
        presses++
      }
      verify(layer.gone(), layer.name + ": Esc leaves it")
      compare(closed, 0, layer.name + ": the panel stays open")
      tryVerify(function() { return frame.focusItem.activeFocus }, 1000, layer.name + ": the keys come back")
    }
  }

  // 1n2p.39: every view and the settings sheet at both widths and the text zooms,
  // nothing drawn past the panel's edge or a clip (shoot's check), on whichever kit and
  // theme the run draws with; 1n2p.40 adds the range's ends, 0.6 and 2 (§5.6), where
  // every control must still be reachable (and named: save's walk). The long-versions
  // states are their view with release tags as long as real ones (omad-39he).
  function test_matrix_widths_and_text_zooms() {
    var states = ["updates", "installed", "search", "errors", "issues", "backups", "history", "settings",
      "updates-long-versions", "installed-long-versions"]
    // A state's view, where its name is not one.
    var viewOf = { "settings": "updates", "updates-long-versions": "updates", "installed-long-versions": "installed" }
    for (var w of [600, 400]) {
      for (var z of [0.6, 0.8, 1.0, 1.5, 2.0]) {
        for (var s of states) {
          cleanup()
          panelWidth = w
          var scene = everyday()
          scene.config = the("config")
          if (s.endsWith("-long-versions")) scene.list = longVersionsList()
          open(scene, viewOf[s] || s)
          frame.uiScale = z
          if (s === "settings") {
            frame.settingsOpen = true
            settle(scene)
          }
          shoot("matrix-" + s + "-" + w + "-x" + Math.round(z * 10))
        }
      }
    }
  }

  // The settings sheet (1n2p.31), the cursor on a switch with what it does, and
  // omaddons' settings as the binary printed them.
  function test_settings_sheet() {
    var scene = everyday()
    scene.config = the("config")
    open(scene, "updates")
    frame.settingsOpen = true
    settle(scene)
    var sheet = findChild(frame, "settings")
    sheet.choice = 2
    shoot("settings")
  }

  // The cursor on an omaddons setting.
  function test_settings_sheet_omaddons() {
    var scene = everyday()
    scene.config = the("config")
    open(scene, "updates")
    frame.settingsOpen = true
    settle(scene)
    var sheet = findChild(frame, "settings")
    sheet.choice = 9
    shoot("settings-omaddons")
  }

  // The binary's box open in its own row, with Save, its placeholder saying what empty
  // runs (omad-8c50i.41), at both widths and the text zoom's ends.
  function test_settings_sheet_editing_the_binary() {
    for (var w of [600, 400]) {
      for (var z of [1.0, 2.0]) {
        cleanup()
        panelWidth = w
        var scene = everyday()
        scene.config = the("config")
        open(scene, "updates")
        frame.uiScale = z
        frame.settingsOpen = true
        settle(scene)
        var sheet = findChild(frame, "settings")
        sheet.choice = Model.PANEL_SETTING_KEYS.indexOf("binary")
        sheet.choose(sheet.choice)
        compare(sheet.editing, "binary")
        verify(findChild(frame, "settingEdit") !== null)
        wait(30)
        shoot("settings-editing-binary-" + w + "-x" + Math.round(z * 10))
      }
    }
  }

  // ---- what a change from the settings sheet says in its row (omad-8c50i.54)

  // `status` with the GitHub token as `status-github-<source>` reports it.
  function withToken(status, source) {
    var env = JSON.parse(status.text)
    env.data.github = fixture("status-github-" + source).data.github
    return { "text": text(env) }
  }

  // The settings sheet open over `scene`, the cursor on row `rowKey`.
  function settingsOn(scene, rowKey) {
    frame.settingsOpen = true
    settle(scene)
    var sheet = findChild(frame, "settings")
    var at = -1
    for (var i = 0; i < sheet.rows.length; i++) if (sheet.rows[i].key === rowKey) at = i
    verify(at >= 0, "the sheet has " + rowKey)
    sheet.choice = at
    return sheet
  }

  // The line under row `rowKey`, once it says `said`.
  function outcomeSays(sheet, rowKey, said) {
    var line = findChild(findChild(sheet, "setting_" + rowKey), "settingOutcome")
    verify(line !== null, rowKey + " has an outcome line")
    tryVerify(function() { return line.visible && line.text === said }, 2000, rowKey + " says: " + said + " (it says: " + line.text + ")")
    return line
  }

  // Each state of a row's outcome line, at both widths and the text zoom's ends.
  function test_settings_outcomes() {
    var states = {
      "settings-outcome-running": function(scene) {
        var sheet = settingsOn(scene, "github:from_gh")
        sheet.choose(sheet.choice)
        var line = outcomeSays(sheet, "github:from_gh", "Asking gh for its token…")
        compare(line.marked, false, "no glyph while it runs")
      },
      "settings-outcome-ok": function(scene) {
        scene.auth = the("auth-from-gh")
        var sheet = settingsOn(scene, "github:from_gh")
        sheet.choose(sheet.choice)
        scene.status = withToken(scene.status, "file")
        settle(scene)
        outcomeSays(sheet, "github:from_gh", "GitHub token stored from the gh login")
        tryVerify(function() { return sheet.rows.some(function(r) { return r.key === "github:state" && r.text === "saved" }) }, 2000,
          "the state row says saved")
      },
      "settings-outcome-failed": function(scene) {
        scene.auth = the("auth-from-gh-missing", 1)
        var sheet = settingsOn(scene, "github:from_gh")
        sheet.choose(sheet.choice)
        settle(scene)
        outcomeSays(sheet, "github:from_gh", "Couldn't get a token from gh. gh isn't installed here, or isn't logged in to GitHub.")
      },
      "settings-outcome-busy": function(scene) {
        // Update all's preview, left running.
        verify(frame.updateAll(), "Update all starts")
        tryVerify(function() { return frame.busy }, 2000, "a change runs")
        var sheet = settingsOn(scene, "github:from_gh")
        sheet.choose(sheet.choice)
        outcomeSays(sheet, "github:from_gh", "Another change is running. Try this again when it ends.")
      },
      "settings-scan-found": function(scene) {
        var sheet = settingsOn(scene, "rescan")
        sheet.choose(sheet.choice)
        scene.status = the("status-clients-found")
        settle(scene)
        outcomeSays(sheet, "rescan", "Found Retail PTR")
      },
      "settings-binary-missing": function(scene) {
        // As BarWidget does: a setting the panel saves is applied to the service.
        frame.settingRequested.connect(function(name, value) {
          var next = Object.assign({}, service.settings)
          next[name] = value
          service.applySettings(next)
        })
        ProcessRegistry.missingPrograms = ["/nonexistent/omaddons"]
        var sheet = settingsOn(scene, "binary")
        sheet.choose(sheet.choice)
        var field = findChild(frame, "settingEdit")
        verify(field !== null, "the binary's box opens")
        field.text = "/nonexistent/omaddons"
        sheet.commit()
        settle(scene)
        outcomeSays(sheet, "binary",
          "Nothing starts at /nonexistent/omaddons. Check the path, or empty it to use the omaddons on your PATH.")
      },
      "settings-from-token-card": function(scene) {
        var limited = { "code": "rate_limited", "message": "GitHub rate limit", "fix": "", "fix_argv": null,
          "details": { "reset_at": "2100-01-01T18:02:00Z" } }
        service.lastError = Object.assign({ "message": limited.message, "code": limited.code, "retry": null, "fixes": [], "fixText": "" },
          Model.errorWords(limited, { "targets": service.targets, "argv": ["omaddons", "install", "-t", "retail", "--", "gh:o/foo"] }))
        var button = findChild(frame, "errorButton_settings")
        tryVerify(function() { return button !== null && button.visible }, 2000, "the card offers Add a GitHub token")
        wait(30)
        mouseClick(button, button.width / 2, button.height / 2)
        var sheet = findChild(frame, "settings")
        tryVerify(function() { return sheet.opened && sheet.rows[sheet.choice] && sheet.rows[sheet.choice].key === "github:state" }, 2000,
          "the sheet opens on the token's row")
        var row = findChild(sheet, "setting_github:state")
        var body = findChild(sheet, "sheetBody")
        tryVerify(function() {
          var top = row.mapToItem(body, 0, 0).y
          return top >= -1 && top + row.height <= body.height + 1
        }, 2000, "the token's row in view")
      }
    }
    for (var name in states) {
      for (var w of [600, 400]) {
        for (var z of [1.0, 2.0]) {
          cleanup()
          panelWidth = w
          var scene = everyday()
          scene.config = the("config")
          if (name === "settings-scan-found") scene.status = the("status-clients")
          open(scene, "updates")
          frame.uiScale = z
          states[name](scene)
          wait(30)
          shoot(name + "-" + w + "-x" + Math.round(z * 10))
        }
      }
    }
  }

  // ---- Add a client by its folder, typed in its row (omad-8c50i.55)

  // The add row's box, opened by its row's Enter.
  function addBoxOf(sheet) {
    sheet.choose(sheet.choice)
    compare(sheet.editing, "add")
    var field = null
    tryVerify(function() { field = findChild(findChild(sheet, "setting_add"), "settingEdit"); return field !== null }, 2000,
      "the add row's box opens")
    return field
  }

  // The row's states over a home with Retail, as the binary printed it: its box open and
  // empty (a folder as one is typed for its placeholder, the instruction under it, Add,
  // the foot line's own keys); a 200-character path the CLI found no client in, said
  // under the box, which keeps the path and scrolls it inside itself; and a client
  // added, said on the row, its rows above. At both widths and the text zoom's ends.
  function test_settings_adding_a_client() {
    var long = "/srv/games"
    while (long.length < 200) long += "/World of Warcraft"
    long = long.slice(0, 200)
    var states = {
      "settings-adding-a-client": function(scene) {
        // Browse after Add, where the shell's panel can step aside (omad-8c50i.70).
        frame.shellYields = true
        var sheet = settingsOn(scene, "add")
        var field = addBoxOf(sheet)
        compare([field.text, field.placeholderText], ["", "~/Games/World of Warcraft"])
        var row = findChild(sheet, "setting_add")
        var add = findChild(row, "settingSave")
        var browse = findChild(row, "settingBrowse")
        compare([add.text, browse.text, browse.visible], ["Add", "Browse", true])
        compare(findChild(sheet, "referenceNote").text, "Enter to add · Ctrl+O to browse · Esc closes the box")
        // Beside the box where both fit; under it at the narrow width with the text zoomed.
        wait(30)
        var under = add.mapToItem(row, 0, 0).y >= field.mapToItem(row, 0, field.height).y - 1
        if (panelWidth === 400 && frame.uiScale === 2.0) verify(under, "Add stacks under the box")
        if (frame.uiScale === 1.0) verify(!under, "Add sits beside the box")
        verify(add.mapToItem(row, 0, 0).x >= 0 && add.mapToItem(row, add.width, 0).x <= row.width + 1, "Add inside the row")
        verify(browse.y === add.y && browse.x >= add.x + add.width, "Browse after Add, on its line")
        verify(browse.mapToItem(row, browse.width, 0).x <= row.width + 1, "Browse inside the row")
      },
      "settings-adding-a-client-refused": function(scene) {
        scene.targets = the("targets-add-none", 3)
        var sheet = settingsOn(scene, "add")
        var field = addBoxOf(sheet)
        field.text = long
        sheet.commit()
        settle(scene)
        outcomeSays(sheet, "add", "No game client in that folder. Choose the folder the game is installed in: the one with Wow.exe and "
          + "Interface beside it, or the Battle.net folder.")
        var refusedRow = findChild(sheet, "setting_add")
        var box = findChild(refusedRow, "settingEdit")
        compare([sheet.editing, box.text.length, box.text], ["add", 200, long], "the box keeps the path")
        verify(box.mapToItem(refusedRow, 0, 0).x >= 0 && box.mapToItem(refusedRow, box.width, 0).x <= refusedRow.width + 1,
          "the box stays inside its row, the path scrolling in it")
      },
      "settings-added-a-client": function(scene) {
        scene.targets = the("targets-add-beside")
        var sheet = settingsOn(scene, "add")
        var field = addBoxOf(sheet)
        field.text = "/srv/pserver"
        // The scan after the add lists the private server beside Retail.
        scene.status = the("status-added-beside")
        sheet.commit()
        settle(scene)
        outcomeSays(sheet, "add", "Added Wrath 3.3.5a private server")
        tryVerify(function() { return sheet.rows.some(function(r) { return r.kind === "name" && r.label === "Wrath 3.3.5a private server" }) },
          2000, "the new client's name row")
        compare([sheet.editing, sheet.rows[sheet.choice].key], ["", "add"], "the box closed, the cursor on its row")
      }
    }
    for (var name in states) {
      for (var w of [600, 400]) {
        for (var z of [1.0, 2.0]) {
          cleanup()
          panelWidth = w
          var scene = everyday()
          scene.status = the("status-before-add")
          scene.config = the("config")
          open(scene, "updates")
          frame.uiScale = z
          states[name](scene)
          wait(30)
          shoot(name + "-" + w + "-x" + Math.round(z * 10))
        }
      }
    }
  }

  // The chooser over a backup's page: one addon's settings or all of them.
  function test_restore_chooser_over_a_backup_page() {
    var scene = everyday()
    open(scene, "backups")
    var b = fixture("backups").data.targets[0].backups[0]
    verify(frame.openBackup("retail", b.id, "backup"))
    settle(scene)
    verify(frame.openChooser({ "target": "retail", "backup": b.id, "keepDetail": true }))
    shoot("chooser-backup-page")
  }

  // ---------------------------------------------------------------- History (1n2p.30)

  function test_history_loading() {
    var scene = everyday()
    delete scene.history
    open(scene, "history")
    shoot("history-loading")
  }

  function test_history_empty() {
    var scene = everyday()
    scene.history = the("history-empty")
    open(scene, "history")
    shoot("history-empty")
  }

  // Every kind of row the scene has: a restore, removals (one undone), an undo, a
  // backup, a settings change, an update of two clients, installs; the cursor on one.
  function test_history_short() {
    open(everyday(), "history")
    var history = frame.currentView
    verify(history.rows.length > 5, "the scene's changes are listed")
    history.select(1)
    shoot("history-short")
  }

  // Enter on the update of two clients: its page, each client's addons, and its undos.
  function test_history_change_page() {
    open(everyday(), "history")
    var history = frame.currentView
    var rows = history.rows.filter(function(r) { return r.kind === "update" })
    verify(rows.length === 1)
    frame.openChange(rows[0].key, rows[0].title)
    shoot("history-change-page")
  }

  // RG-64: an update that Lua errors began after, its row and its page, at 540 and at 400 px.
  function test_history_linked() {
    var widths = [540, 400]
    for (var i = 0; i < widths.length; i++) {
      closePanel()
      panelWidth = widths[i]
      var scene = everyday()
      scene.history = the("history-linked")
      open(scene, "history")
      var row = frame.currentView.rows[0]
      verify(row.note !== "", "the update is marked")
      frame.currentView.select(0)
      var suffix = widths[i] === 540 ? "" : "-400"
      shoot("history-linked" + suffix)
      frame.openChange(row.key, row.title)
      verify(findChild(frame.current, "linked").visible)
      shoot("history-change-page-linked" + suffix)
    }
  }

  // omad-8c50i.66: an undo's page (the everyday scene's "Undid removing Bar"): its title,
  // when and by whom under it, what it did in the past tense with a chevron to the addon's
  // page, the cursor on that line, and its redo named; at 540 and at 400 px. A whole
  // restore's: "Restored every setting" plain, then the backup it came from, a link.
  function test_history_undo_and_restore_pages() {
    var widths = [540, 400]
    for (var i = 0; i < widths.length; i++) {
      closePanel()
      panelWidth = widths[i]
      open(everyday(), "history")
      var undo = frame.currentView.rows.filter(function(r) { return r.kind === "undo" })[0]
      frame.openChange(undo.key, undo.title)
      compare(findChild(frame.current, "pageTitle").text, "Undid removing Bar")
      verify(findChild(frame.current, "itemOpen_0").visible, "the line's chevron")
      frame.cursor = 0
      frame.cursorActive = true
      shoot(widths[i] === 540 ? "history-change-page-undo" : "history-change-page-undo-400")
    }
    closePanel()
    panelWidth = 540
    open(everyday(), "history")
    var restore = frame.currentView.rows.filter(function(r) { return r.kind === "restore" })[0]
    frame.openChange(restore.key, restore.title)
    compare([findChild(frame.current, "plainLine").text, findChild(frame.current, "backupLine").visible], ["Restored every setting", true])
    shoot("history-change-page-restore")
  }

  // omad-8c50i.64: a backup's page says nothing about undo and links the backup it made,
  // the cursor on that line, at 540 and at 400 px (where it wraps); a setting's page says
  // where a setting is changed back.
  function test_history_backup_and_setting_pages() {
    var widths = [540, 400]
    for (var i = 0; i < widths.length; i++) {
      closePanel()
      panelWidth = widths[i]
      open(everyday(), "history")
      var backup = frame.currentView.rows.filter(function(r) { return r.kind === "backup" })[0]
      frame.openChange(backup.key, backup.title)
      verify(!findChild(frame.current, "why").visible, "no sentence about undo")
      frame.cursor = 0
      frame.cursorActive = true
      shoot(widths[i] === 540 ? "history-backup-page" : "history-backup-page-400")
    }
    closePanel()
    panelWidth = 540
    open(everyday(), "history")
    var setting = frame.currentView.rows.filter(function(r) { return r.kind === "config" })[0]
    frame.openChange(setting.key, setting.title)
    compare(findChild(frame.current, "why").text, "Undo doesn't change a setting back. Change it again in Settings.")
    shoot("history-setting-page")
  }

  // ---------------------------------------------------------------- Search

  function test_search_empty_box() {
    open(everyday(), "search")
    shoot("search-empty-box")
  }

  // The query typed into the view's field and searched at once, as Enter does (the
  // pause would search it too).
  function searchFor(query, scene) {
    var view = frame.current
    var field = findChild(view, "searchField")
    verify(field !== null, "the search field")
    field.text = query
    view.searchQuery(query)
    settle(scene)
  }

  function test_search_searching() {
    open(everyday(), "search")
    searchFor("weakauras", { })
    shoot("search-searching")
  }

  function test_search_results() {
    var scene = everyday()
    open(scene, "search")
    scene.search = the("search")
    searchFor("weakauras", scene)
    shoot("search-results")
  }

  function test_search_long() {
    var scene = everyday()
    open(scene, "search")
    scene.search = manyResults(20)
    searchFor("bars", scene)
    shoot("search-long")
  }

  function test_search_long_name() {
    var scene = everyday()
    open(scene, "search")
    var env = fixture("search")
    env.data.results[0].name = "Details! Damage Meter: Streamer Mode and Plugins Collection (Classic)"
    scene.search = { "text": text(env) }
    searchFor("details", scene)
    shoot("search-long-name")
  }

  // Enter on a result under All: the client chooser, none chosen yet.
  // The chooser opens only where two or more clients can take the result (omad-8c50i.60:
  // one goes straight to its plan sheet): the catalog's answer, a row both clients can
  // take, "Every client it works on (2)" first and no line under the cursor.
  function test_search_install_chooser() {
    var scene = everyday()
    open(scene, "search")
    scene.search = the("search-catalog")
    searchFor("advanced", scene)
    var row = frame.current.rows.filter(function(r) {
      return r.targets.filter(function(t) { return t.eligible }).length >= 2
    })[0]
    verify(!!row, "a result two clients can take")
    frame.current.install(row)
    verify(frame.current.chooserOpen, "the chooser")
    compare(frame.current.chooserChoices[0].words, Model.copy("search.chooser.every", { "n": 2 }))
    compare(frame.current.chooserCursor, -1, "no line under the cursor")
    shoot("search-install-chooser")
  }

  // Under All, two clients: what fits each in words, the catalog's mark, and a hit no
  // client has evidence for (1n2p.25).
  function test_search_all_clients() {
    var scene = everyday()
    open(scene, "search")
    scene.search = the("search-all")
    searchFor("questie", scene)
    verify(frame.current.rows.length === 2, "Questie and QuestieExtras")
    shoot("search-all")
  }

  // An empty box: the built-in catalog for the scope, what fits first (1n2p.26).
  function test_search_browse() {
    var scene = everyday()
    scene.catalog = the("search-catalog")
    open(scene, "search")
    settle(scene)
    verify(frame.current.rows.length > 10, "the catalog's rows")
    shoot("search-browse")
  }

  // A pasted link: one row, no search (1n2p.25).
  function test_search_link() {
    open(everyday(), "search")
    findChild(frame.current, "searchField").text = "https://github.com/WeakAuras/WeakAuras2"
    verify(frame.current.rows.length === 1, "the link's row")
    shoot("search-link")
  }

  function test_search_no_results() {
    var scene = everyday()
    open(scene, "search")
    scene.search = noResults()
    searchFor("zzzz", scene)
    shoot("search-no-results")
  }

  // ---------------------------------------------------------------- dialogs

  // `x` on Bar: the removal's preview (a stored plan), then the dialog over the panel.
  function test_confirm_remove() {
    var scene = everyday()
    scene.list = the("plan-list")
    open(scene, "installed")
    scene.remove = the("plan-remove")
    compare(service.run("remove", { "target": "retail", "addon": "Bar" }, "Remove Bar"), "")
    settle(scene)
    verify(service.confirm !== null, "the removal's dialog")
    shoot("confirm-remove")
  }

  // The same plan sheet at the panel's narrowest.
  function test_confirm_remove_at_400() {
    panelWidth = 400
    var scene = everyday()
    scene.list = the("plan-list")
    open(scene, "installed")
    scene.remove = the("plan-remove")
    compare(service.run("remove", { "target": "retail", "addon": "Bar" }, "Remove Bar"), "")
    settle(scene)
    verify(service.confirm !== null, "the removal's plan sheet")
    shoot("confirm-remove-400")
  }

  // The owner's finding (omad-8c50i.88): DBM's removal, its four folders under Details, in
  // red, and the undo of it, in the same style.
  function test_confirm_remove_four_folders_and_its_undo() {
    panelWidth = 540
    var scene = everyday()
    scene.status = the("removal-status")
    scene.list = the("removal-list")
    open(scene, "installed")
    scene.remove = the("removal-preview")
    compare(service.run("remove", { "target": "retail", "addon": "DBM" }, "Remove DBM"), "")
    settle(scene)
    verify(service.confirm !== null, "the removal's plan sheet")
    var sheet = findChild(frame, "planSheet")
    compare(findChild(sheet, "planLead").text, "This removes DBM 12.1.26 and its 4 folders from Retail. Undo brings them back.")
    shoot("confirm-remove-four")
    sheet.toggleDetails()
    wait(30)
    compare(sheet.plan.details.length, 4)
    shoot("confirm-remove-four-details")
    service.confirmNo()
    scene.undo = the("removal-undo-preview")
    scene.history = the("removal-history")
    compare(service.runCliArgv(["omaddons", "undo", "--run", "01M98PANZWFNR7SS2PGKF8T7BG"], "Undo"), "")
    settle(scene)
    compare(findChild(sheet, "planLead").text, "This puts DBM 12.1.26 back on Retail.")
    shoot("confirm-remove-four-undo")
    sheet.toggleDetails()
    wait(30)
    shoot("confirm-remove-four-undo-details")
  }

  // omad-8c50i.88: every other kind of sheet, over the binary's own previews, at the
  // panel's narrowest, then with the text zoomed and Details open: its lead is whole and
  // inside the sheet, and both buttons stay in view.
  function test_confirm_kinds_at_400_data() {
    var preview = function(tag, path, name) { return { "tag": tag, "path": path, "name": name } }
    return [preview("install", "install", "plan-install-dependency"), preview("older", "install", "versions-install-preview"),
      preview("remove", "remove", "removal-preview"), preview("skip", "skip", "skip-skip-preview"),
      preview("go-back", "skip", "skip-back-preview"), preview("take-over-one", "adopt", "adopt-one-preview"),
      preview("take-over", "adopt", "adopt-preview"), preview("restore", "backup restore", "restore-preview"),
      preview("restore-addon", "backup restore", "restore-addon-preview"), preview("clear", "backup restore", "restore-addon-clear-preview"),
      preview("delete-backup", "backup prune", "prune-preview"), preview("forget", "", "targets-rm-preview"),
      preview("repair", "", "repair-preview"), preview("pin", "", "")]
  }

  function sheetOfKind(row) {
    var targets = [{ "id": "era", "key": "", "displayName": "Classic Era" }, { "id": "retail", "key": "", "displayName": "Retail" }]
    if (row.tag === "pin") return Model.pinAskSheet("Foo", "v1")
    if (row.tag === "forget") return Model.confirmSheet("targets_rm", fixture(row.name), {}, targets)
    if (row.tag === "repair") return Model.doctorPreviewDecision({ "template": "doctor_fix", "label": "Repair: The token file is readable",
      "slots": { "fm": "fm-secrets-credential-file-mode" } }, fixture(row.name), {}, targets).sheet
    return Model.previewDecision({ "mode": "confirm", "shown": [], "again": false, "path": row.path, "context": {}, "targets": targets },
      fixture(row.name)).sheet
  }

  function test_confirm_kinds_at_400(row) {
    panelWidth = 400
    var scene = everyday()
    scene.list = the("plan-list")
    open(scene, "installed")
    var plan = sheetOfKind(row)
    verify(!!plan && plan.lead !== "", "it leads with what the click does")
    service.confirm = { "sheet": plan, "stale": "" }
    var sheet = findChild(frame, "planSheet")
    tryVerify(function() { return sheet.opened })
    for (var zoom of [1, 1.5]) {
      frame.uiScale = zoom
      var zoomed = zoom !== 1
      if (zoomed && plan.details.length) sheet.toggleDetails()
      wait(30)
      var lead = findChild(sheet, "planLead")
      var body = findChild(sheet, "sheetBody")
      verify(lead.visible && !lead.truncated, "the lead is whole at " + zoom)
      verify(lead.mapToItem(body, lead.width, 0).x <= body.width + 1, "inside the sheet at " + zoom)
      for (var name of ["sheetCancel", "sheetConfirm"]) {
        var button = findChild(sheet, name)
        verify(button.visible && button.mapToItem(sheet, 0, button.height).y <= sheet.height, name + " in view at " + zoom)
      }
      shoot("confirm-kind-" + row.tag + (zoomed ? "-400-x15" : "-400"))
    }
  }

  // omad-8c50i.71: Baz refused on Classic Era, as the binary answers it (its one release is
  // built for Retail): the card offers Open its page, then Install anyway. Returns the
  // scene.
  function refusedOnEra(width) {
    panelWidth = width
    var scene = everyday()
    scene.status = the("status-wrong-flavor")
    open(scene, "search")
    scene.install = the("install-wrong-flavor", 3)
    compare(service.run("install", { "target": "era", "ref": "gh:o/baz" }, "Install Baz"), "")
    settle(scene)
    tryVerify(function() { return findChild(frame, "errorCard").visible }, 2000, "the failure card shows")
    compare([findChild(frame, "fix_0").text, findChild(frame, "fix_1").text], ["Open its page", "Install anyway"])
    return scene
  }

  function test_card_install_anyway() {
    refusedOnEra(540)
    shoot("card-install-anyway")
  }

  function test_card_install_anyway_400() {
    refusedOnEra(400)
    shoot("card-install-anyway-400")
  }

  // Install anyway's plan sheet: the `--any-flavor` install previewed, its red line saying
  // it may not load.
  function test_confirm_any_flavor() {
    var scene = refusedOnEra(540)
    scene.install = the("any-flavor-preview")
    findChild(frame, "fix_1").clicked()
    settle(scene)
    verify(service.confirm !== null, "Install anyway's plan sheet")
    compare(service.confirm.sheet.effects.filter(function(e) { return e.kind === "any_flavor" }).map(function(e) { return e.text }),
      ["Not made for Classic Era: it may not load."])
    shoot("confirm-any-flavor")
  }

  // Update all whose rows the view did not show: the plan sheet lists every update,
  // each client's under its name, at 540 and at 400.
  function updateOnTwoClients(width, name) {
    panelWidth = width
    var scene = everyday()
    scene.list = the("plan-list-after")
    open(scene, "updates")
    scene.update = the("plan-update-all")
    compare(service.run("update_all", {}, "Update all", []), "")
    settle(scene)
    verify(service.confirm !== null, "the update's plan sheet")
    shoot(name)
  }

  function test_confirm_update_on_two_clients() { updateOnTwoClients(540, "confirm-update-two-clients") }
  function test_confirm_update_on_two_clients_at_400() { updateOnTwoClients(400, "confirm-update-two-clients-400") }

  // An undo's plan sheet (omad-8c50i.65): its undo previewed with `preview`, then History
  // read and answered with `history`, at `width` and the text zoom `zoom`; Details open
  // when `details`. Returns the sheet.
  function undoSheet(width, preview, history, zoom, details) {
    panelWidth = width
    var scene = everyday()
    scene.undo = preview
    scene.history = history
    open(scene, "updates")
    if (zoom) frame.uiScale = zoom
    compare(service.runCliArgv(["omaddons", "undo", "--run", "01M98PANZWFNR7SS2PGKF8T7BG"], "Undo"), "")
    settle(scene)
    verify(service.confirm !== null && !!service.confirm.sheet, "the undo's plan sheet")
    var sheet = findChild(frame, "planSheet")
    verify(sheet !== null && sheet.opened)
    verify(findChild(sheet, "planLead").visible, "it leads with what the click does")
    verify(findChild(sheet, "planDetailsToggle").visible, "its Details toggle")
    if (details) {
      sheet.toggleDetails()
      wait(30)
      verify(findChild(sheet, "planDetails").visible, "Details open")
    }
    return sheet
  }

  // The real binary's undo of its install of Foo.
  function test_confirm_undo_install() {
    var sheet = undoSheet(540, the("undo-install-preview"), the("undo-install-history"))
    compare(sheet.plan.title, "Undo installing Foo?")
    shoot("confirm-undo-install")
  }

  function test_confirm_undo_install_at_400() {
    undoSheet(400, the("undo-install-preview"), the("undo-install-history"))
    shoot("confirm-undo-install-400")
  }

  function test_confirm_undo_install_details() {
    undoSheet(540, the("undo-install-preview"), the("undo-install-history"), 0, true)
    shoot("confirm-undo-install-details")
  }

  // An update of two addons on two clients, each client's under its name.
  function test_confirm_undo_update_on_two_clients() {
    var sheet = undoSheet(540, the("history-undo-preview"), the("history"))
    compare(sheet.plan.title, "Undo updating 2 addons?")
    shoot("confirm-undo-update-two-clients")
  }

  // Its Details: each client's folders under its own name (omad-8c50i.82), where they
  // were all under the first.
  function test_confirm_undo_update_on_two_clients_details() {
    var sheet = undoSheet(540, the("history-undo-preview"), the("history"), 0, true)
    var details = findChild(sheet, "planDetails")
    var lines = []
    for (var d = 0; d < details.children.length; d++) {
      var text = findChild(details.children[d], "planDetailText")
      if (text) lines.push(text.text)
    }
    compare(lines, ["Undoes the change. Redo, in History, makes it again.",
      "On Classic Era: its part of the change.", "Puts back the folder Bar as it was.", "Puts back the folder Foo as it was.",
      "Updates then pass over Bar v2.", "Updates then pass over Foo v2.",
      "On Retail: its part of the change.", "Puts back the folder Bar as it was.", "Puts back the folder Foo as it was.",
      "Updates then pass over Bar v2.", "Updates then pass over Foo v2."])
    shoot("confirm-undo-update-two-clients-details")
  }

  // A matched addon list that installed Foo and updated Bar, whose undo also puts back 2
  // settings files the game wrote since: the real install undo's envelope and History,
  // made a sync's.
  function mixedUndo() {
    var preview = fixture("undo-install-preview")
    preview.data.reverted.kind = "sync"
    preview.data.folders.restored = ["Bar"]
    preview.data.saved_variables.restored = 2
    var history = fixture("undo-install-history")
    var entry = history.data.entries[0]
    entry.kind = "sync"
    entry.items = entry.items.concat([{ "addon": "Bar", "change": "updated", "folders": 1, "from_version": "v1", "to_version": "v2",
      "skips_marked": [], "skips_cleared": [] }])
    history.data.entries = [entry]
    return { "preview": { "text": text(preview) }, "history": { "text": text(history) } }
  }

  function test_confirm_undo_mixed() {
    var mixed = mixedUndo()
    var sheet = undoSheet(540, mixed.preview, mixed.history)
    compare([sheet.plan.title, sheet.plan.confirmLabel], ["Undo matching your addon list?", "Undo the addon list"])
    shoot("confirm-undo-mixed")
  }

  function test_confirm_undo_mixed_details() {
    var mixed = mixedUndo()
    undoSheet(540, mixed.preview, mixed.history, 0, true)
    shoot("confirm-undo-mixed-details")
  }

  // At the panel's narrowest with the text zoomed: nothing past its edge, Details open.
  function test_confirm_undo_mixed_details_at_400_zoomed() {
    var mixed = mixedUndo()
    undoSheet(400, mixed.preview, mixed.history, 1.5, true)
    shoot("confirm-undo-mixed-details-400-x15")
  }

  // A pasted addon list (1n2p.37) on every client, from Addons: its plan sheet groups
  // each client's Conflicts, New and Unchanged under the client's name, at 540 and 400.
  function pastedList(width, name) {
    panelWidth = width
    var scene = everyday()
    scene.status = the("share-status")
    scene.list = the("share-list")
    open(scene, "installed")
    scene.sync = the("share-sync-preview")
    var list = JSON.parse(Fixtures.text("share-export-retail")).data.content
    compare(service.run("sync_all", {}, "Use a pasted addon list", [], list), "")
    settle(scene)
    verify(service.confirm !== null, "the pasted list's plan sheet")
    shoot(name)
  }

  function test_confirm_pasted_list() { pastedList(540, "confirm-pasted-list") }
  function test_confirm_pasted_list_at_400() { pastedList(400, "confirm-pasted-list-400") }

  // `u` on Foo's update whose release moved since the list was read: the dialog says
  // what changed instead of applying.
  function test_confirm_changed_since_you_looked() {
    var scene = everyday()
    scene.list = the("plan-moved-list")
    open(scene, "updates", "retail")
    var rows = Model.updateRows(service.lists, "retail", service.targets)
    var at = -1
    for (var i = 0; i < rows.length; i++) if (rows[i].name === "Foo") at = i
    verify(at >= 0, "Foo's row on retail")
    frame.cursor = at
    frame.cursorActive = true
    scene.update = the("plan-update-moved")
    frame.act("u")
    settle(scene)
    verify(service.confirm !== null, "the changed-since dialog")
    shoot("confirm-changed")
  }

  function test_confirm_restore() {
    var scene = everyday()
    open(scene, "backups")
    var preview = fixture("restore-preview")
    scene.backup = { "text": text(preview) }
    var id = preview.data.backup ? preview.data.backup.id : "01M6Q2VA00000000000000000A"
    compare(service.run("restore", { "target": "retail", "backup": id }, "Restore WTF/"), "")
    settle(scene)
    verify(service.confirm !== null, "the restore's dialog")
    shoot("confirm-restore")
  }

  // From an addon whose settings the one backup holds: "From:" said, not offered, and
  // WeakAuras' settings, with the version that wrote them, first.
  function test_restore_chooser_for_an_addon() {
    var scene = everyday()
    open(scene, "installed")
    verify(frame.openChooser({ "target": "retail", "addon": "WeakAuras" }))
    settle(scene)
    shoot("chooser-addon")
  }

  // From an addon the backup recorded and holds no settings of (!BugGrabber, never
  // loaded), the client saying nothing of its settings now: Clear, with its note, at
  // 540 and at 400 px, where the note wraps (omad-8c50i.62).
  function test_restore_chooser_clear() {
    var widths = [540, 400]
    for (var i = 0; i < widths.length; i++) {
      closePanel()
      panelWidth = widths[i]
      var scene = everyday()
      open(scene, "installed")
      verify(frame.openChooser({ "target": "retail", "addon": "!BugGrabber" }))
      settle(scene)
      var chooser = findChild(frame, "chooser")
      compare(chooser.choiceTexts[0], "Clear !BugGrabber's settings")
      shoot("chooser-addon-clear-" + widths[i])
    }
  }

  // From the fixture's backup, which holds WeakAuras's settings and Foo's folder: one
  // addon's settings or all of them; then which, Foo said to be a folder.
  function test_restore_chooser_for_a_backup() {
    var scene = everyday()
    open(scene, "backups")
    var backups = fixture("backups").data.targets[0].backups
    verify(frame.openChooser({ "target": "retail", "backup": backups[0].id }))
    settle(scene)
    var chooser = findChild(frame, "chooser")
    compare(chooser.choiceTexts.length, 2)
    shoot("chooser-backup")
    chooser.pick(0)
    compare(chooser.choiceTexts[0], "Foo")
    shoot("chooser-backup-addons")
  }

  // A backup holding one addon's settings names it in the first step.
  function test_restore_chooser_for_a_backup_with_one_addon() {
    var scene = everyday()
    var detail = fixture("backups-detail")
    detail.data.targets[0].backups[0].settings = detail.data.targets[0].backups[0].settings.filter(function(s) { return s.addon === "WeakAuras" })
    scene.backupsDetail = { "text": text(detail) }
    open(scene, "backups")
    var backups = fixture("backups").data.targets[0].backups
    verify(frame.openChooser({ "target": "retail", "backup": backups[0].id }))
    settle(scene)
    compare(findChild(frame, "chooser").choiceTexts[0], "WeakAuras' settings (written by 5.19.2)")
    shoot("chooser-backup-one-addon")
  }

  // The -v read failed: all of the client's settings, under why only they are offered.
  function test_restore_chooser_for_a_backup_read_failed() {
    var scene = everyday()
    scene.backupsDetail = { "code": 1, "text": text({ "ok": false, "schema_version": Versions.CONTRACT, "tool_version": Versions.TOOL_VERSION,
      "command": "backup list", "exit_code": 1, "partial": false, "data": null, "warnings": [], "commands": [],
      "error": { "code": "io", "message": "the backups folder could not be read", "fix": null, "fix_argv": null, "alternatives": [],
        "retryable": false } }) }
    open(scene, "backups")
    var backups = fixture("backups").data.targets[0].backups
    verify(frame.openChooser({ "target": "retail", "backup": backups[0].id }))
    settle(scene)
    var chooser = findChild(frame, "chooser")
    compare([findChild(chooser, "chooserNote").text, chooser.choiceTexts.length], ["Couldn't read which addons' settings it holds.", 1])
    shoot("chooser-backup-read-failed")
  }

  // One addon's restore that only moves its files aside, as the CLI previewed it: a clear.
  function test_sheet_restore_clear() {
    var scene = everyday()
    open(scene, "backups")
    var preview = fixture("restore-addon-clear-preview")
    scene.backup = { "text": text(preview) }
    compare(service.run("restore_addon", { "target": "retail", "addon": "!BugGrabber", "backup": preview.data.backup.id },
      "Restore !BugGrabber's settings"), "")
    settle(scene)
    verify(service.confirm !== null && service.confirm.sheet.title === "Clear !BugGrabber's settings on Retail?", "the clear's sheet")
    shoot("sheet-restore-clear")
  }

  // ---------------------------------------------------------------- a change

  // Update all, previewed and applied (every row matches, so no dialog): the apply left
  // running.
  function runningUpdate(scene) {
    scene.update = the("plan-update-all")
    frame.textKey("U")
    settle(scene)
    var apply = null
    var running = pending()
    for (var i = 0; i < running.length; i++) if (words(running[i].command)[0] === "apply") apply = running[i]
    return apply
  }

  function test_action_running_with_progress() {
    var scene = everyday()
    scene.list = the("plan-list-after")
    open(scene, "updates")
    var apply = runningUpdate(scene)
    verify(apply !== null, "the update's apply runs")
    // As the binary writes it: what the event is about, typed (1n2p.18), so Bar on
    // Classic Era shows its own phase.
    apply.process.emitStderr(JSON.stringify({ "event": "progress", "phase": "download", "message": "gh:o/bar@v2 on era",
      "current": 1, "total": 2, "target": "era", "ref": "gh:o/bar" }))
    wait(20)
    shoot("action-progress")
    widgetOn(service)
    saveBar("bar-spinning")
  }

  // Update all over 150 addons: the progress line is at the end of the one scrolling
  // column, below the fold.
  function test_action_progress_below_a_long_list() {
    var scene = everyday()
    scene.list = bigList(150, "")
    open(scene, "updates")
    scene.update = { "text": text(fixture("plan-update-all")) }
    frame.textKey("U")
    settle(scene)
    if (service.confirm) service.confirmYes()
    settle(scene)
    verify(service.action !== null, "a change runs: " + JSON.stringify(service.confirm))
    shoot("action-progress-long")
  }

  function test_action_result_with_undo() {
    var scene = everyday()
    scene.list = the("plan-list-after")
    open(scene, "updates")
    var apply = runningUpdate(scene)
    verify(apply !== null, "the update's apply runs")
    scene.apply = the("plan-update-all-apply")
    scene.status = the("status-after-update")
    var after = fixture("plan-list-after")
    for (var t = 0; t < after.data.targets.length; t++)
      for (var i = 0; i < after.data.targets[t].addons.length; i++) {
        var a = after.data.targets[t].addons[i]
        if (a.latest && a.latest.status === "update_available") {
          a.version = a.latest.version
          a.latest.status = "current"
        }
      }
    scene.list = { "text": text(after) }
    settle(scene)
    verify(service.lastResult !== null, "a result")
    // The result in the corner toast, faded in (omad-92d5).
    tryCompare(findChild(frame, "toast"), "opacity", 1, 1000)
    shoot("action-result-undo")
  }

  function test_action_error_with_a_fix() {
    var scene = everyday()
    open(scene, "updates")
    scene.update = the("failure", 3)
    compare(service.runCliArgv(["omaddons", "update", "-t", "nosuch"], "Update"), "")
    settle(scene)
    verify(service.lastError !== null, "an error card")
    shoot("action-error-fix")
  }

  // omad-8c50i.17: a partial result's fix is named for what it does, with Copy command
  // beside it; its line is the toast's. `width` is the panel's.
  function partialWithAFix(width) {
    panelWidth = width
    open(everyday(), "updates")
    var partial = fixture("update")
    partial.partial = true
    var item = partial.data.targets[0].items[0]
    item.status = "failed"
    item.name = "Plater"
    item.error = { "code": "download_failed", "message": "the download stopped", "fix": "omaddons update -t era -- Plater",
      "fix_argv": ["omaddons", "update", "-t", "era", "--", "Plater"], "alternatives": [], "retryable": true, "details": {} }
    service.lastResult = { "ok": true, "line": Model.resultLine(partial, null, service.targets), "partial": true, "commands": [],
      "fixes": Model.itemFixes(partial, service.targets) }
    service.resultShown = true
    tryCompare(findChild(frame, "toast"), "opacity", 1, 1000)
    compare(findChild(frame, "itemFix_0").text, "Update Plater")
  }

  function test_action_partial_with_a_fix() {
    partialWithAFix(600)
    shoot("action-partial-fix")
  }

  function test_action_partial_with_a_fix_400() {
    partialWithAFix(400)
    shoot("action-partial-fix-400")
  }

  // ---------------------------------------------------------------- the components (§5)

  function shootGallery(component, width, name) {
    var item = component.createObject(testCase, { "panelWidth": width })
    verify(item !== null)
    var image = save(item, name)
    compare(image.width, width + cardPadding * 2, name + ": the gallery's width")
    item.destroy()
  }

  // One view's cells of the state matrix (design doc §7): first load, failed, empty,
  // filtered empty, refreshing, and each notice the view can show, from synthetic service
  // fields as the service sets them.
  function stateCells(view) {
    var resource = Model.VIEW_RESOURCES[view]
    var targets = [
      { "id": "retail", "key": "k-retail", "displayName": "Retail", "updates": { "checkedAt": "2100-01-01T00:00:00Z", "stale": true },
        "backups": { "stale": true } },
      { "id": "era", "key": "k-era", "displayName": "Classic Era", "updates": { "checkedAt": "2100-01-01T00:00:00Z", "stale": false },
        "backups": { "stale": false } }]
    var data = { "lists": { "targets": [] }, "errors": { "targets": [{ "id": "retail", "partial": true }] }, "backups": { "targets": [] },
      "history": { "failed": false, "entries": [], "truncated": false, "skipped": false },
      "search": { "rows": [], "selection": { "query": "dbm", "target": "" },
        "skipped": [{ "source": "github", "reason": "offline" }, { "source": "tukui", "reason": "disabled" }] } }
    var nowMs = Date.parse("2100-01-01T00:25:00Z")
    var service = function(fields) {
      var s = { "targets": targets, "reading": [], "outcomes": {}, "listsAt": nowMs - 600000, "errorsAt": nowMs - 600000, "backupsAt": nowMs - 600000,
        "historyAt": nowMs - 600000 }
      for (var key in fields) s[key] = fields[key]
      return s
    }
    var withData = {}
    // Issues' data is `status`'s answer (1n2p.27); every other view's its own read.
    if (view === "issues") withData.summary = {}
    else withData[view === "updates" || view === "installed" ? "lists" : view] = data[view === "updates" || view === "installed" ? "lists" : view]
    var cell = function(name, fields, input) {
      var i = { "service": service(fields), "filter": "", "query": view === "search" ? "dbm" : "", "rows": 0, "allRows": 0, "nowMs": nowMs }
      for (var key in input || {}) i[key] = input[key]
      return { "title": view + " · " + name, "state": Model.viewState(view, i) }
    }
    var failed = {}
    failed[resource] = "failed"
    var reading = [resource]
    var cells = [
      cell("first load", {}),
      cell("failed", { "outcomes": failed }),
      cell("empty", withData),
      cell("refreshing", Object.assign({ "reading": reading }, withData), { "rows": 3, "allRows": 3 }),
      cell("failed with data", Object.assign({ "outcomes": failed }, withData), { "rows": 3, "allRows": 3 })
    ]
    // A search answers for its own client: it has no filtered empty.
    if (view !== "search") cells.splice(3, 0, cell("filtered empty", withData, { "filter": "era", "allRows": 2 }))
    if (view === "search") cells.unshift(cell("no query", {}, { "query": "" }))
    if (view === "updates") {
      cells.push(cell("offline", Object.assign({ "lastCheck": { "trouble": true, "failed": 0 } }, withData), { "rows": 3, "allRows": 3 }))
      cells.push(cell("offline, items failed", Object.assign({ "lastCheck": { "trouble": true, "failed": 2 } }, withData), { "rows": 3, "allRows": 3 }))
      cells.push(cell("stale", withData, { "rows": 3, "allRows": 3, "filter": "retail" }))
    }
    if (view === "errors") cells.push(cell("partial", withData, { "rows": 3, "allRows": 3 }))
    if (view === "backups") cells.push(cell("stale", withData, { "rows": 2, "allRows": 2, "filter": "retail" }))
    if (view === "search") cells.push(cell("skipped sources", withData, { "rows": 2, "allRows": 2 }))
    // Lines `history` could not read, and a list cut at its limit (1n2p.30).
    if (view === "history") {
      cells.push(cell("skipped and cut", { "history": { "failed": false, "entries": [], "truncated": true, "skipped": true } },
        { "rows": 3, "allRows": 3 }))
    }
    return cells
  }

  function shootStates(view) {
    var item = statesGalleryComponent.createObject(testCase, { "panelWidth": 540, "view": view })
    verify(item !== null)
    verify(item.cells.length >= 6, view + ": every cell")
    // Its failed-with-data cell draws its notice (the states reach ViewState intact).
    verify(findChild(item, "stateNotice") !== null, view + ": a notice is drawn")
    save(item, "states-" + view)
    item.destroy()
  }

  function test_states_updates() { shootStates("updates") }
  function test_states_installed() { shootStates("installed") }
  function test_states_search() { shootStates("search") }
  function test_states_errors() { shootStates("errors") }
  function test_states_issues() { shootStates("issues") }
  function test_states_backups() { shootStates("backups") }
  function test_states_history() { shootStates("history") }

  function test_components_at_540() { shootGallery(galleryComponent, 540, "components-540") }
  function test_components_at_400() { shootGallery(galleryComponent, 400, "components-400") }
  function test_sheet_at_540() { shootGallery(sheetGalleryComponent, 540, "components-sheet-540") }
  function test_sheet_at_400() { shootGallery(sheetGalleryComponent, 400, "components-sheet-400") }

  // ---------------------------------------------------------------- the bar button

  property var stripHolder: null

  function widgetOn(svc) {
    if (widget) widget.destroy()
    if (stripHolder) stripHolder.destroy()
    stripHolder = stripComponent.createObject(testCase)
    var api = barApiComponent.createObject(stripHolder.strip)
    widget = barComponent.createObject(stripHolder.strip, { "bar": api, "svc": svc })
    verify(widget !== null)
    widget.anchors.centerIn = stripHolder.strip
    return stripHolder
  }

  function saveBar(name) {
    wait(30)
    var image = save(stripHolder, name, true)
    compare(image.width, stripHolder.width, name + ": the bar strip's width")
  }

  // The bar button's states (1n2p.16, design doc §2.5), each on the real service over
  // envelopes the binary wrote: the glyph, the badge beside it, the spinner, the mark.
  // `status` names the status envelope (`everyday()`'s updates when empty).
  function barScene(status) {
    var scene = everyday()
    if (status) scene.status = status
    start(false)
    settle(scene)
    widgetOn(service)
  }

  function test_bar_idle() {
    barScene(the("status-idle"))
    compare([service.bar.state, service.bar.badge, service.bar.mark], ["idle", 0, ""])
    saveBar("bar-idle")
  }

  function test_bar_updates() {
    barScene(null)
    compare([service.bar.state, service.bar.badgeUrgent, service.bar.mark], ["updates", false, ""])
    verify(service.bar.badge > 0, "updates make a badge")
    saveBar("bar-updates")
  }

  function test_bar_attention() {
    barScene(the("status-attention"))
    compare([service.bar.state, service.bar.badge, service.bar.badgeUrgent, service.bar.mark], ["attention", 1, true, "attention"])
    saveBar("bar-attention")
  }

  function test_bar_attention_with_updates() {
    barScene(the("status-errors"))
    // The badge counts the 2 new Lua errors, never the update (UX-30).
    compare([service.bar.state, service.bar.badge, service.bar.badgeUrgent], ["attention", 2, true])
    saveBar("bar-attention-updates")
  }

  function test_bar_playing() {
    barScene(the("status-running"))
    compare([service.bar.state, service.bar.playing, service.bar.mark], ["updates", true, "running"])
    saveBar("bar-playing")
  }

  function test_bar_working() {
    barScene(null)
    verify(service.check())
    verify(service.bar.spinning, "a check spins the bar")
    saveBar("bar-working")
  }

  function test_bar_stale() {
    barScene(null)
    service.lastRefreshMs = Date.now() - Model.barStaleAfterMs(service.settings) - 60000
    service.refreshBar()
    compare([service.bar.state, service.bar.dimmed, service.bar.mark], ["stale", true, "stale"])
    saveBar("bar-stale")
  }

  function test_bar_broken() {
    start(true)
    wait(30)
    widgetOn(service)
    compare([service.bar.state, service.bar.dimmed, service.bar.mark], ["broken", true, "broken"])
    saveBar("bar-broken")
  }

  function test_bar_empty() {
    var env = JSON.parse(Fixtures.text("status-idle"))
    env.data.targets = []
    env.data.summary.targets = 0
    barScene({ "text": text(env), "code": 0 })
    compare([service.bar.state, service.bar.dimmed, service.bar.mark], ["empty", true, ""])
    saveBar("bar-empty")
  }
}
