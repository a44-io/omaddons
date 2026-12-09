import QtQuick
import QtTest
import Quickshell
import qs.Commons
import "../.."
import "../../Model.js" as Model
import "../../Store.js" as Store
import "Fixtures.js" as Fixtures

// PanelView.qml (the frame) against a stub service (pipeline step 4): view switching,
// the key map's dispatch to service calls, the key catcher blocked while a view types,
// the read-only state of an incompatible binary, the plan sheet's fresh-press rule after
// a stale preview and its scrolling, the cards and the footer. Then the keyboard panel inside
// BarWidget.qml.
TestCase {
  id: testCase
  name: "Panel"
  when: windowShown
  visible: true
  width: 600
  height: 720

  property var svc: null
  property var view: null
  property var made: []

  // The service as the frame sees it: its model, and every call recorded.
  Component {
    id: serviceComponent
    QtObject {
      property string phase: "ok"
      readonly property bool canAct: phase === "ok"
      property var summary: ({
        "state": "updates", "targets": 2, "running": ["retail"],
        "updates": { "available": 3, "targets": ["era", "retail"] },
        "issues": { "p0": 0, "p1": 0, "p2": 1, "p3": 0 }, "issuesTotal": 1, "issuesUrgent": 0,
        "errors": null, "checkDue": false, "widgetOutdated": false
      })
      property var targets: [
        { "id": "era", "running": false, "runningUnknown": false, "clientDir": "/games/era",
          "updates": { "available": 1, "checkedAt": "2100-01-01T00:00:00Z" }, "issues": [] },
        { "id": "retail", "running": true, "runningUnknown": false, "clientDir": "/games/retail",
          "updates": { "available": 2, "checkedAt": "2100-01-01T00:00:00Z" }, "issues": [] }
      ]
      property var lastChange: ({
        "unknown": false, "kind": "update", "label": "Undo update on Classic Era",
        "undo": { "command": "omaddons undo --run 01J", "argv": ["omaddons", "undo", "--run", "01J"], "destructive": true, "runnable": true }
      })
      property var action: null
      property string queuedAction: ""
      // The activity bar's model (1n2p.18): what the player waits on, what waits, the
      // rows a change changed, and whether the last result still shows.
      property var activity: null
      property string queuedText: ""
      property var doneRows: ({})
      property bool resultShown: true
      // Whether the frame holds the result's hold (the pointer over the corner toast).
      property bool held: false
      function holdResult(h) { held = h === true }
      // Whether check() is taken (false: the network lane is full).
      property bool checkAccepted: true
      property int cancels: 0
      property int dismissals: 0
      property var lastResult: null
      property var lastError: null
      property var confirm: null
      property string incompatibleText: ""
      property string unreachableText: ""
      property string binary: "/opt/omaddons-fixture/omaddons"
      property string requestedView: ""
      property var commands: []
      property var machineIssues: []
      property bool checking: false
      // What the open panel publishes for IPC's state().
      property var panelState: null
      // The scope a panel showed last, which the next one to open starts from (§2.2).
      property string scope: ""

      property var runs: []
      property var cliRuns: []
      property var reads: []
      property int checks: 0
      property int refreshes: 0
      property int yes: 0
      property int no: 0

      // `shown` (what the view showed, for a previewed update) is recorded when given.
      function run(name, slots, label, shown) { runs = runs.concat([shown === undefined ? [name, slots, label] : [name, slots, label, shown]]); return "" }
      // As Service.runCliArgv: the classifier first, which takes a real array only (a
      // Repeater's `modelData` copy is none).
      function runCliArgv(argv, label) {
        var verdict = Model.classifyCliArgv(argv)
        if (!verdict.ok) return "not a command the widget runs (" + verdict.reason + ")"
        cliRuns = cliRuns.concat([[argv, label]])
        return ""
      }
      function readView(view) { reads = reads.concat([view]) }
      function check() { checks++; return checkAccepted }
      function cancelActivity() { cancels++; return true }
      function dismissError() { dismissals++; lastError = null }
      function refresh() { refreshes++ }
      // A failure card's own buttons (omad-8c50i.18): Rescan clients and Try again.
      property int rescans: 0
      property int retries: 0
      function rescan() { rescans++; return true }
      function retryFailure() { retries++; return "" }
      // The card shown when omaddons cannot be used, and an interrupted change
      // (Model.phaseCard, Model.interruptedChange, 1n2p.34); what Copy put on the clipboard.
      property var phaseCard: null
      property var interrupted: null
      // The real copyCommand answers `done` with wl-copy's outcome; this answers `copyOk`
      // (false: wl-copy missing).
      property var copies: []
      property bool copyOk: true
      function copyCommand(text, done) {
        copies = copies.concat([text])
        if (typeof text !== "string" || text === "") return false
        if (typeof done === "function") done(copyOk)
        return true
      }
      function confirmYes() { yes++; confirm = null; return "" }
      function confirmNo() { no++; confirm = null }
      function applySettings(settings) {}
      function setPanelOpen(key, open) {}
    }
  }

  Component {
    id: viewComponent
    PanelView {
      width: 540
      height: 700
    }
  }

  // A view as F5, F6 and F9 will load one: rows, the keys it handles, a search field.
  Component {
    id: fakeView
    Item {
      property var frame: null
      property int rowCount: 3
      property bool typing: false
      property var keys: []
      property int searches: 0
      width: 500
      implicitHeight: 90

      function handleKey(name, cursor) {
        keys = keys.concat([[name, cursor]])
        return true
      }
      function focusSearch() { searches++ }
      function rowItem(i) { return rows.itemAt(i) }

      Column {
        Repeater {
          id: rows
          model: 3
          Rectangle { width: 10; height: 30 }
        }
      }
    }
  }

  // A page that offers its own button for the back row's right end (`headerLink`, an
  // addon page's Web page, omad-8c50i.51), and records the keys it gets.
  Component {
    id: linkedPage
    Item {
      property var frame: null
      property int rowCount: 0
      property bool typing: false
      property var keys: []
      readonly property var headerLink: ({ "text": "Web page", "tooltip": "Web page (w)" })
      width: 500
      implicitHeight: 90

      function handleKey(name, cursor) {
        keys = keys.concat([[name, cursor]])
        return true
      }
      function rowItem(i) { return null }
    }
  }

  // A view whose rows belong to clients (an era row, then a retail row), as every real
  // view's `rows` do: what `o` acts on under All.
  Component {
    id: rowsView
    Item {
      property var frame: null
      readonly property var rows: [{ "target": "era" }, { "target": "retail" }]
      property int rowCount: 2
      property bool typing: false
      width: 500
      implicitHeight: 60

      function handleKey(name, cursor) { return false }
      function rowItem(i) { return repeater.itemAt(i) }

      Column {
        Repeater {
          id: repeater
          model: 2
          Rectangle { width: 10; height: 30 }
        }
      }
    }
  }

  // A 150-row view, to scroll the content past the panel's height.
  Component {
    id: longView
    Item {
      property var frame: null
      property int rowCount: 150
      property bool typing: false
      width: 500
      implicitHeight: rows.implicitHeight

      function handleKey(name, cursor) { return true }
      function rowItem(i) { return repeater.itemAt(i) }

      Column {
        id: rows
        Repeater {
          id: repeater
          model: 150
          Rectangle { width: 10; height: 30 }
        }
      }
    }
  }

  // A view with a filter that Esc clears before the panel closes (the .22 seam).
  Component {
    id: filterView
    Item {
      property var frame: null
      property int rowCount: 1
      property bool typing: false
      property string filterText: ""
      width: 500
      implicitHeight: 30

      function handleKey(name, cursor) { return true }
      function escapeFilter() {
        if (filterText === "") return false
        filterText = ""
        return true
      }
    }
  }

  // Counts how many times a view is made.
  property int viewsMade: 0
  Component {
    id: countedView
    Item {
      property var frame: null
      property int rowCount: 0
      property bool typing: false
      property string mark: ""
      width: 500
      implicitHeight: 30
      Component.onCompleted: testCase.viewsMade++
      function handleKey(name, cursor) { return false }
    }
  }

  Component {
    id: barComponent
    BarWidget {}
  }

  function make(props) {
    var v = viewComponent.createObject(testCase, props || {})
    verify(v !== null)
    made = made.concat([v])
    return v
  }

  function open(v) {
    v.opened = true
    v.focusItem.forceActiveFocus()
    tryVerify(function() { return v.focusItem.activeFocus })
  }

  function init() {
    Quickshell.resetDetachedCommands()
    svc = serviceComponent.createObject(testCase)
    view = make({ "svc": svc })
    open(view)
    // Retail runs here, so the panel opened on it (design doc §2.2); these tests start
    // under All, and the opening rule has tests of its own.
    view.setFilter("")
  }

  function cleanup() {
    for (var i = 0; i < made.length; i++) made[i].destroy()
    made = []
    Store.clear(svc)
    svc.destroy()
    svc = null
    view = null
  }

  function child(name, from) {
    var found = findChild(from || view, name)
    verify(found !== null, "no " + name)
    return found
  }

  function json(value) {
    return JSON.stringify(value)
  }

  // A plan sheet as Model builds one: `count` removals on Retail (one by default), the
  // banner `stale`.
  function planSheet(title, stale, count) {
    var items = []
    for (var i = 0; i < (count || 1); i++) {
      var name = "Foo" + (i ? i : "")
      items.push({ "op": "remove", "addon": name, "client": "Retail", "clientKey": "k", "from": "1.0", "to": "", "name": name,
        "detail": "1.0 (1 folder)", "text": name + " 1.0 (1 folder)", "header": "" })
    }
    return { "title": title, "stale": stale || "", "items": items,
      "effects": [{ "kind": "folders_removed", "severity": "urgent", "glyph": 0xF0258, "text": "Removes the folder Foo. Undo brings it back." }],
      "confirmLabel": count > 1 ? "Remove " + count : "Remove Foo", "cancelLabel": "Cancel", "destructive": true, "glyph": 0xF01B4 }
  }

  // The open plan sheet has the keyboard.
  function sheetHasKeys() {
    tryVerify(function() { return child("planSheet").keyItem.activeFocus })
  }

  // ------------------------------------------------------------- views

  function test_h_l_and_the_digits_switch_views_and_read_them() {
    compare(view.view, "updates")
    keyClick("l")
    compare(view.view, "installed")
    compare(svc.reads[svc.reads.length - 1], "installed")
    keyClick("h")
    keyClick("h")
    compare(view.view, "history", "h wraps around")
    keyClick("3")
    compare(view.view, "search")
    keyClick(Qt.Key_Right)
    compare(view.view, "errors")
    compare(svc.reads[svc.reads.length - 1], "errors")
    keyClick("5")
    compare(view.view, "issues")
    child("tab_installed").clicked()
    compare(view.view, "installed")
    // The tabs are in design doc §2.1's order, Installed titled Addons.
    compare(child("tab_installed").text, "Addons")
    // Its key is in the tooltip, not on the chip.
    compare(child("tab_installed").tooltipText, "Addons (2)")
    verify(child("tab_installed").selected)
    verify(child("content").item !== null)
    // Every view of the switcher has its component; one without would leave the slot empty.
    for (var n = 1; n <= Model.VIEWS.length; n++) {
      keyClick(String(n))
      verify(child("content").item !== null, "view " + n)
    }
    view.viewComponents = ({})
    compare(child("content").item, null)
  }

  function test_a_requested_view_opens_with_the_panel() {
    view.opened = false
    svc.requestedView = "issues"
    view.opened = true
    compare(view.view, "issues")
    compare(svc.requestedView, "")
    // While open, too (`show <view>` over IPC).
    svc.requestedView = "backups"
    compare(view.view, "backups")
  }

  // ------------------------------------------------------------- the key map

  function test_U_updates_all_or_the_selected_client() {
    // Each previews with what the Updates view shows (nothing read here: no rows).
    keyClick("U")
    compare(json(svc.runs[0]), json(["update_all", {}, "Update all", []]))
    keyClick("t")
    compare(view.filter, "era")
    keyClick("U")
    compare(json(svc.runs[1]), json(["update_target", { "target": "era" }, "Update era", []]))
    keyClick("t")
    compare(view.filter, "retail")
    keyClick("t")
    compare(view.filter, "", "t comes back to All")
    // T steps back: the last client, then the one before it.
    keyClick("T")
    compare(view.filter, "retail")
    keyClick("T")
    compare(view.filter, "era")
    keyClick("T")
    compare(view.filter, "")
    // While a change runs, no other starts.
    svc.action = { "label": "Update all", "current": 1, "total": 4, "message": "retail: download 1/4" }
    keyClick("U")
    compare(svc.runs.length, 2)
  }

  function test_c_ctrl_z_o_and_their_buttons() {
    keyClick("c")
    compare(svc.checks, 1)
    // `z` alone is no undo any more (design doc §3.3): it zooms.
    keyClick("z")
    compare(svc.cliRuns.length, 0)
    verify(view.zoomed)
    keyClick("z")
    verify(!view.zoomed)
    keyClick(Qt.Key_Z, Qt.ControlModifier)
    compare(json(svc.cliRuns[0]), json([["omaddons", "undo", "--run", "01J"], "Undo update on Classic Era"]))
    compare(svc.cliRuns.length, 1, "Ctrl+Z runs once, never as a typed z too")
    // o needs a client: nothing with All.
    keyClick("o")
    compare(Quickshell.detachedCommands.length, 0)
    verify(!child("openButton").enabled)
    keyClick("t")
    keyClick("o")
    compare(json(Quickshell.detachedCommands[0]), json(["xdg-open", "/games/era/Interface/AddOns"]))
    verify(child("openButton").enabled)
    child("checkButton").clicked()
    compare(svc.checks, 2)
  }

  function test_s_goes_to_search_and_focuses_its_field() {
    var search = fakeView.createObject(testCase)
    made = made.concat([search])
    view.viewComponents = { "search": fakeView }
    // `/` is the filter's (.22): nothing yet.
    keyClick("/")
    compare(view.view, "updates")
    keyClick("s")
    compare(view.view, "search")
    var loaded = child("content").item
    verify(loaded !== null)
    compare(loaded.frame, view)
    compare(loaded.searches, 1)
  }

  function test_view_keys_go_to_the_view_or_their_registration_and_else_nowhere() {
    view.viewComponents = { "updates": fakeView }
    var loaded = child("content").item
    // The first j highlights row 0; three more would pass the last row (2).
    for (var i = 0; i < 4; i++) keyClick("j")
    compare(view.cursor, 2, "the cursor stops at the last row")
    keyClick("k")
    keyClick("p")
    keyClick("x")
    // Updates binds no `x`: it says why in the corner toast and reaches no view, until
    // the next key.
    compare(child("toastLine").text, "Nothing to remove here")
    verify(child("toast").showing)
    keyClick(Qt.Key_Return)
    compare(view.keyNote, "")
    verify(!child("toast").showing, "the next key takes the note away")
    keyClick(Qt.Key_Space)
    compare(json(loaded.keys), json([["pin", 1], ["enter", 1], ["enter", 1]]),
      "Enter acts once (activateRequested only)")
    // A view without a component, and a key no one registered: nothing.
    view.keyHandlers = ({})
    keyClick("4")
    keyClick("b")
    compare(svc.runs.length + svc.cliRuns.length, 0)
    // Registered by the action's name, as the views receive it.
    var asked = []
    view.keyHandlers = { "backup": function(frame) { asked.push(frame.filter) } }
    keyClick("t")
    keyClick("b")
    compare(json(asked), json(["era"]))
  }

  function test_the_catcher_is_blocked_while_a_view_types() {
    view.viewComponents = { "updates": fakeView }
    var loaded = child("content").item
    loaded.typing = true
    verify(child("keyCatcher").blocked)
    keyClick("U")
    keyClick("c")
    // A field that types keeps its own Ctrl+Z (the frame's shortcut is off).
    keyClick(Qt.Key_Z, Qt.ControlModifier)
    compare(svc.runs.length + svc.cliRuns.length, 0)
    compare(svc.checks, 0)
    loaded.typing = false
    tryVerify(function() { return view.focusItem.activeFocus })
    keyClick("c")
    compare(svc.checks, 1)
  }

  function test_esc_closes_and_tab_goes_to_the_next_panel() {
    var closed = 0
    var tabs = []
    view.closeRequested.connect(function() { closed++ })
    view.tabRequested.connect(function(direction) { tabs.push(direction) })
    keyClick(Qt.Key_Escape)
    compare(closed, 1)
    keyClick(Qt.Key_Tab)
    keyClick(Qt.Key_Backtab, Qt.ShiftModifier)
    compare(json(tabs), json([1, -1]))
  }

  // ------------------------------------------------------------- the key reference

  // The reference's section titles and its rows' keys, as drawn.
  function helpShown() {
    var sections = child("helpSections")
    var out = []
    for (var i = 0; i < sections.count; i++) {
      var section = sections.itemAt(i)
      out.push(section.modelData.title)
    }
    return out
  }

  function test_question_mark_opens_the_reference_in_every_view_and_on_a_card() {
    for (var n = 0; n < Model.VIEWS.length; n++) {
      keyClick(String(n + 1))
      keyClick("?")
      verify(view.helpOpen, Model.VIEWS[n])
      verify(child("help").visible)
      tryVerify(function() { return child("sheetKeys", child("help")).activeFocus })
      compare(child("sheetTitle", child("help")).text, "Keys · " + Model.VIEW_TITLES[Model.VIEWS[n]])
      // This view's own keys first, then the frame's, then a dialog's.
      compare(json(helpShown()), json(Model.helpSections(Model.VIEWS[n]).map(function(s) { return s.title })))
      compare(helpShown()[0], Model.VIEW_TITLES[Model.VIEWS[n]])
      keyClick("?")
      verify(!view.helpOpen, "? closes it again")
      tryVerify(function() { return view.focusItem.activeFocus })
    }
    // A problem card: its own keys.
    svc.phase = "missing"
    keyClick("?")
    verify(view.helpOpen)
    compare(child("sheetTitle", child("help")).text, "Keys · Problem card")
    compare(helpShown()[0], "Problem card")
    // Esc closes the reference, one layer: the panel stays open.
    var closed = 0
    view.closeRequested.connect(function() { closed++ })
    keyClick(Qt.Key_Escape)
    verify(!view.helpOpen)
    compare(closed, 0)
  }

  function test_every_key_beneath_the_reference_is_inert() {
    view.viewComponents = { "updates": fakeView }
    var loaded = child("content").item
    keyClick("?")
    verify(view.helpOpen)
    for (var key of ["U", "u", "c", "o", "p", "x", "b", "d", "t", "T", "s", "y", "n", "e", "g", "G", "1", "3", "h", "l", "j", "k"]) keyClick(key)
    keyClick(Qt.Key_Return)
    keyClick(Qt.Key_Space)
    keyClick(Qt.Key_PageDown)
    keyClick(Qt.Key_Z, Qt.ControlModifier)
    verify(view.helpOpen, "still open")
    compare(svc.runs.length + svc.cliRuns.length + svc.checks, 0)
    compare(json(loaded.keys), json([]))
    compare([view.view, view.filter, view.cursor], ["updates", "", 0])
    // A plan sheet over it takes its place: the reference closes.
    svc.confirm = { "sheet": planSheet("Remove Foo from Retail?"), "stale": "" }
    verify(!view.helpOpen)
    sheetHasKeys()
  }

  function test_j_k_scroll_the_reference_and_it_opens_at_the_top() {
    // A short panel, so the reference scrolls.
    var small = make({ "svc": svc, "height": 260 })
    view.opened = false
    open(small)
    small.textKey("?")
    var help = child("help", small)
    var body = child("sheetBody", help)
    tryVerify(function() { return child("sheetKeys", help).activeFocus })
    verify(body.contentHeight > body.height, "the reference is longer than the panel")
    keyClick("j")
    keyClick(Qt.Key_Down)
    var down = body.contentY
    verify(down > 0)
    keyClick("k")
    verify(body.contentY < down)
    for (var i = 0; i < 200; i++) keyClick("j")
    compare(body.contentY, body.contentHeight - body.height, "it stops at the bottom")
    keyClick("?")
    small.textKey("?")
    compare(body.contentY, 0, "it opens at the top every time")
  }

  function test_g_G_and_the_page_keys_move_the_cursor() {
    view.viewComponents = { "updates": fakeView }
    keyClick("G")
    compare(view.cursor, 2)
    keyClick("g")
    compare(view.cursor, 0)
    keyClick(Qt.Key_PageDown)
    compare(view.cursor, 2, "a page down stops at the last row")
    keyClick(Qt.Key_PageUp)
    compare(view.cursor, 0)
    verify(view.cursorActive)
  }

  // With no row highlighted (a fresh view or page), the first j or k highlights row 0;
  // after that they move by one (omad-88pf).
  function test_the_first_j_or_k_highlights_the_first_row() {
    view.viewComponents = { "updates": fakeView }
    verify(!view.cursorActive)
    keyClick("j")
    compare([view.cursorActive, view.cursor], [true, 0])
    keyClick("j")
    compare(view.cursor, 1)
    // k too, in the panel opened again.
    view.opened = false
    open(view)
    verify(!view.cursorActive)
    keyClick("k")
    compare([view.cursorActive, view.cursor], [true, 0])
    // A page pushed on top starts with nothing highlighted; its first j is its line 0.
    verify(view.push({ "title": "DBM", "component": fakeView }))
    compare(child("page").item.rowCount, 3)
    verify(!view.cursorActive)
    keyClick("j")
    compare([view.cursorActive, view.cursor], [true, 0])
  }

  function test_every_button_with_a_key_says_it_from_the_key_map() {
    compare(child("checkButton").tooltipText, "Check for updates (" + Model.keyHint("check") + ")")
    compare(child("undoButton").tooltipText, "Undo update on Classic Era (" + Model.keyHint("undo") + ")")
    compare(child("openButton").tooltipText, "Open AddOns (" + Model.keyHint("open") + ")")
    verify(child("undoButton").tooltipText.endsWith("(Ctrl+Z)"))
    // The reference says how it closes, from its own rows.
    keyClick("?")
    compare(child("referenceNote", child("help")).text.indexOf(Model.keyHint("close", "help")), 0)
  }

  function test_every_view_handles_every_action_its_rows_name() {
    for (var n = 0; n < Model.VIEWS.length; n++) {
      var name = Model.VIEWS[n]
      view.showView(name)
      var loaded = child("content").item
      verify(loaded !== null, name)
      var rows = Model.KEYMAP.filter(function(r) { return r.context === name })
      verify(rows.length > 0, name)
      for (var i = 0; i < rows.length; i++)
        verify(loaded.handleKey(rows[i].action, 0) === true, name + " handles " + rows[i].action)
    }
  }

  // ------------------------------------------------------------- read-only (omad-widget-plugin-3bcbh.4)

  // A panel older than omaddons' contract: read-only, Retry and the command that updates
  // the panel through Omarchy, copied, never run.
  function test_another_contract_leaves_only_retry_and_its_command() {
    svc.phase = "incompatible"
    svc.phaseCard = Model.phaseCard("incompatible", { "mine": "0.0.0-fixture", "incompatible": { "kind": "too_new", "theirs": "2.0", "needs": "1.2" } })
    view.viewComponents = { "updates": fakeView }
    for (var key of ["U", "u", "c", "o", "p", "x", "b", "d"]) keyClick(key)
    keyClick(Qt.Key_Z, Qt.ControlModifier)
    compare(svc.runs.length + svc.cliRuns.length + svc.checks, 0)
    compare(view.keyNote, "", "a problem card explains no key")
    verify(!child("toast").showing)
    compare(child("content").item.keys.length, 0)
    verify(!child("content").enabled)
    verify(!child("checkButton").enabled)
    verify(!child("undoButton").enabled)
    verify(!child("openButton").enabled)
    // The card says the answer is stale; the hero stays "omaddons" alone (omad-224l).
    compare([child("hero").title, child("hero").detail], ["omaddons", ""])
    compare(child("cardTitle").text, "This panel is older than omaddons")
    compare(child("cardDetail").text, "omaddons answers in contract 2.0, which this panel can't read. "
      + "Update the panel with omarchy plugin update " + Model.PLUGIN_ID + ", then press Retry; until then it only shows what it read last.")
    // The card's buttons take the cursor and Enter: Retry first, then Copy command.
    verify(findChild(view, "card_reinstall") === null)
    compare(child("card_copy_command").text, "Copy command")
    keyClick(Qt.Key_Return)
    compare(svc.refreshes, 1)
    // The first j highlights Retry, the second Copy command.
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick(Qt.Key_Return)
    compare(svc.copies, ["omarchy plugin update " + Model.PLUGIN_ID])
    child("card_retry").clicked()
    compare(svc.refreshes, 2)
    // omaddons older than the panel needs: the mise command that upgrades it.
    svc.phaseCard = Model.phaseCard("incompatible", { "incompatible": { "kind": "too_old", "theirs": "1.1", "needs": "1.2" } })
    compare(child("cardTitle").text, "omaddons is older than this panel needs")
    child("card_copy_command").clicked()
    compare(svc.copies[svc.copies.length - 1], "mise upgrade github:a44-io/omaddons")
    // Navigation still works.
    keyClick("l")
    compare(view.view, "installed")
  }

  // Each failure has its own card, in words, with one action besides Retry (1n2p.34).
  function test_each_failure_card_says_what_happened_and_offers_its_action() {
    var info = { "binary": "/opt/omaddons-fixture/omaddons", "home": "/opt", "mine": "0.0.0-fixture", "deadlineSec": 20,
      "failure": { "label": "Refresh", "outcome": "timeout", "argv": ["/opt/omaddons-fixture/omaddons", "status"], "exitCode": -1,
        "tail": ["thread 'main' panicked"] } }
    // No omaddons on PATH (omad-widget-plugin-3bcbh.3): Retry, and the command that
    // installs it, shown and copied, never run.
    var onPath = JSON.parse(JSON.stringify(info))
    onPath.binary = "omaddons"
    svc.phase = "missing"
    svc.phaseCard = Model.phaseCard("missing", onPath)
    compare(child("cardTitle").text, "Can't find omaddons")
    verify(child("cardDetail").text.indexOf("Install it with mise use -g github:a44-io/omaddons, then press Retry.") !== -1,
      child("cardDetail").text)
    compare(child("cardNotes").count, 1)
    compare(child("cardNotes").itemAt(0).text, "The panel tries again by itself.")
    verify(findChild(view, "card_reinstall") === null)
    keyClick(Qt.Key_Return)
    compare(svc.refreshes, 1)
    // The first j highlights Retry, the second the command's Copy.
    keyClick("j")
    keyClick("j")
    compare(view.cursor, 1)
    keyClick(Qt.Key_Return)
    compare(svc.copies, ["mise use -g github:a44-io/omaddons"])
    compare(child("cardCopied").text, "Copied")
    // wl-copy missing (omad-phcg): the card says nothing was copied, never "Copied".
    svc.copyOk = false
    keyClick(Qt.Key_Return)
    compare(svc.copies.length, 2)
    compare(child("cardCopied").text, "Couldn't copy (wl-copy is missing)")
    svc.copyOk = true
    // No answer in time, an unreadable one, a child let go: their words, Retry and Copy
    // details; the child's output only in the details, never on the card.
    var kinds = [["timeout", "omaddons didn't answer in time"], ["malformed", "omaddons didn't answer"],
      ["stuck", "omaddons stopped answering"]]
    for (var i = 0; i < kinds.length; i++) {
      svc.phase = "unreachable"
      info.outcome = kinds[i][0]
      info.failure.outcome = kinds[i][0]
      svc.phaseCard = Model.phaseCard("unreachable", info)
      compare(child("cardTitle").text, kinds[i][1])
      verify(child("cardDetail").text.indexOf("panicked") === -1, "the output stays out of the card")
      child("card_copy_details").clicked()
      compare(svc.copies[svc.copies.length - 1], svc.phaseCard.details)
      verify(svc.phaseCard.details.indexOf("thread 'main' panicked") !== -1)
    }
    // omaddons older than the panel needs: no note, its upgrade command to copy.
    svc.phase = "incompatible"
    svc.phaseCard = Model.phaseCard("incompatible", { "mine": "0.0.0-fixture", "incompatible": { "kind": "too_old", "theirs": "1.1", "needs": "1.2" } })
    compare(child("cardTitle").text, "omaddons is older than this panel needs")
    compare(child("cardNotes").count, 0)
    verify(findChild(view, "card_copy_command") !== null)
  }

  // The problem card fills the content (design doc §2.1, UX-26): no view under it, so a
  // view never adds its own "Couldn't read your addons" and a second Try again. Only
  // another build's card keeps the last good answer's rows, inert, and only when there
  // is one (omad-widget-plugin-3bcbh.15).
  function test_a_problem_card_fills_the_content_but_another_builds_keeps_the_last_rows() {
    view.viewComponents = { "updates": fakeView }
    var kept = svc.summary
    verify(child("content").visible, "a live answer shows its view")
    // No omaddons on PATH: the card alone, whatever was read before.
    svc.phase = "missing"
    svc.phaseCard = Model.phaseCard("missing", { "binary": "omaddons" })
    verify(child("phaseCard").visible)
    verify(!child("content").visible, "missing: the card fills the content")
    // No answer to show: the card alone, with or without one before.
    var outcomes = ["timeout", "malformed", "stuck", "oversized"]
    for (var i = 0; i < outcomes.length; i++) {
      svc.phase = "unreachable"
      svc.phaseCard = Model.phaseCard("unreachable", { "outcome": outcomes[i], "binary": "omaddons" })
      verify(child("phaseCard").visible, outcomes[i])
      verify(!child("content").visible, outcomes[i] + ": the card fills the content")
    }
    // Another build with nothing read before (a first run on 0.2.1): the card alone.
    svc.summary = null
    svc.phase = "incompatible"
    svc.phaseCard = Model.phaseCard("incompatible", { "incompatible": { "kind": "too_old", "theirs": "1.1", "needs": "1.2" } })
    verify(child("phaseCard").visible)
    verify(!child("content").visible, "too old, nothing read: the card fills the content")
    // Another build after a good answer: its rows stay under the card, inert.
    svc.summary = kept
    verify(child("content").visible, "too old after a good answer: the last rows stay")
    verify(!child("content").enabled, "and they are inert")
    // A compatible answer again: the view, live.
    svc.phase = "ok"
    svc.phaseCard = null
    verify(!child("phaseCard").visible)
    verify(child("content").visible)
    verify(child("content").enabled)
  }

  // An interrupted change, from `status` alone: a notice whose one action opens its
  // problem in Issues; the panel runs nothing by itself (1n2p.34).
  function test_an_interrupted_change_is_announced_and_its_action_runs_nothing() {
    verify(!child("interruptedCard").visible)
    svc.interrupted = { "clients": ["Retail"], "target": "retail", "title": "A change on Retail was interrupted",
      "sentence": "omaddons finishes or undoes it before the next change. See what it would do first." }
    var card = child("interruptedCard")
    verify(card.visible)
    compare(findChild(card, "noticeTitle").text, "A change on Retail was interrupted")
    findChild(card, "noticeButton_0").clicked()
    compare([view.view, view.filter], ["issues", "retail"])
    compare(svc.runs.length + svc.cliRuns.length + svc.checks, 0, "nothing ran")
    // Only on a live answer: no card while omaddons cannot be used.
    svc.phase = "missing"
    verify(!child("interruptedCard").visible)
  }

  // A request that ended with no envelope: its words, and Copy details (1n2p.34).
  function test_the_failure_card_copies_its_details() {
    svc.lastError = { "message": "Update all didn't finish: omaddons took too long", "code": "timeout", "fixes": [], "fixText": "",
      "details": "What: Update all\nEnded: timed out, no exit code" }
    verify(child("errorCard").visible)
    compare(child("errorMessage").text, "Update all didn't finish: omaddons took too long")
    child("copyDetails").clicked()
    compare(svc.copies, ["What: Update all\nEnded: timed out, no exit code"])
    compare(child("errorCopied").text, "Copied")
    // wl-copy missing (omad-phcg): the card says nothing was copied.
    svc.copyOk = false
    child("copyDetails").clicked()
    compare(svc.copies.length, 2)
    compare(child("errorCopied").text, "Couldn't copy (wl-copy is missing)")
    // A failure the CLI described has no details to copy.
    svc.lastError = { "message": "no target matches", "code": "target_not_found", "fixes": [], "fixText": "" }
    verify(!child("copyDetails").visible)
  }

  // A failure in its code's words (omad-8c50i.18, design doc §6.1): its title and
  // sentence, its own buttons, and the CLI's message only under Details.
  function test_the_failure_card_says_its_codes_words_and_keeps_the_message_under_details() {
    svc.lastError = { "message": "lock held by omaddons update (pid 12345)", "code": "locked", "title": "omaddons is busy",
      "sentence": "Another change is running. Try again in a moment.", "buttons": [{ "name": "retry", "text": "Try again" }],
      "retry": { "template": "update_all", "slots": {}, "label": "Update all", "shown": [] }, "fixes": [], "fixText": "" }
    verify(child("errorCard").visible)
    compare(child("errorTitle").text, "omaddons is busy")
    verify(child("errorTitle").font.bold)
    compare(child("errorSentence").text, "Another change is running. Try again in a moment.")
    verify(!child("errorMessage").visible, "the CLI's message is no card text")
    verify(!child("errorDetailsText").visible, "Details starts closed")
    compare(child("errorDetails").text, "Details")
    child("errorDetails").clicked()
    verify(child("errorDetailsText").visible)
    compare(child("errorDetailsText").text, "lock held by omaddons update (pid 12345)")
    compare(child("errorDetails").text, "Hide details")
    compare(child("errorButton_retry").text, "Try again")
    child("errorButton_retry").clicked()
    compare(svc.retries, 1)
    // A failure that kept no change to run again offers no Try again; a new failure's
    // Details start closed.
    svc.lastError = Object.assign({}, svc.lastError, { "retry": null })
    wait(0)
    compare(findChild(view, "errorButton_retry"), null)
    verify(!child("errorDetailsText").visible)
    // A client that is gone: Rescan clients scans, and the card's question is answered.
    svc.lastError = { "message": "no target matches \"nosuch\"", "code": "target_not_found",
      "title": "That client isn't on this computer any more", "sentence": "Its folder is gone, or the game was uninstalled.",
      "buttons": [{ "name": "rescan", "text": "Rescan clients" }], "retry": null, "fixes": [], "fixText": "" }
    child("errorButton_rescan").clicked()
    compare([svc.rescans, svc.dismissals], [1, 1])
    verify(!child("errorCard").visible)
    // A source that asked to wait: Add a GitHub token opens the settings sheet, its key
    // `,` named in its tooltip (omad-8c50i.54).
    svc.lastError = { "message": "GitHub rate limit", "code": "rate_limited", "title": "GitHub asked to wait",
      "sentence": "Try again after 18:02. A GitHub token raises GitHub's limit.",
      "buttons": [{ "name": "settings", "text": "Add a GitHub token", "key": "github:state" }], "retry": null, "fixes": [], "fixText": "" }
    compare(child("errorButton_settings").tooltipText, "Add a GitHub token (,)")
    child("errorButton_settings").clicked()
    verify(view.settingsOpen)
    view.settingsOpen = false
    // A code with no words (a newer CLI's): its message as it is, and no Details.
    svc.lastError = { "message": "something only a newer omaddons says", "code": "a_newer_code", "fixes": [], "fixText": "" }
    verify(child("errorMessage").visible)
    compare(child("errorMessage").text, "something only a newer omaddons says")
    verify(!child("errorTitle").visible)
    verify(!child("errorSentence").visible)
    verify(!child("errorDetails").visible)
  }

  // The card of `env`'s failure, as Service.errorOf builds it, for the request `argv`.
  function cardOf(env, argv) {
    var words = Model.errorWords(env.error, { "targets": svc.targets, "argv": argv, "home": "/home/player" })
    return { "message": env.error.message, "code": env.error.code, "title": words ? words.title : "",
      "sentence": words ? words.sentence : "", "buttons": words ? words.buttons : [], "retry": null,
      "fixes": Model.fixButtons(env, svc.targets), "fixText": Model.fixText(env) }
  }

  // omad-8c50i.19: the other codes in their words. An undo a later change blocks says
  // so, never "1 later transaction(s)" or an id, and offers the later change's undo by
  // what it does; a damaged backup says it can't be restored. The CLI's message is
  // only under Details.
  function test_an_undo_conflict_and_a_damaged_backup_say_their_codes_words() {
    var later = "01M94ZA7CEY9WBM1X4BAGD8Y5Q"
    var message = "1 later transaction(s) changed the folders of DBM; the newest is " + later
    svc.lastError = cardOf({ "ok": false, "error": { "code": "undo_conflict", "message": message,
      "fix": "omaddons undo " + later, "fix_argv": ["omaddons", "undo", later], "alternatives": [], "retryable": false,
      "details": { "tx": "01M94ZA7CEY9WBM1X4BAGD8Y5P", "conflicting": [later], "target": "retail" } } },
      ["omaddons", "undo", "--run=01M94ZA7CEY9WBM1X4BAGD8Y5P", "--dry-run"])
    compare(child("errorTitle").text, "This can't be undone yet")
    compare(child("errorSentence").text, "A later change touched the same addons after it.")
    verify(!child("errorMessage").visible, "the CLI's message is no card text")
    compare(child("fix_0").text, "Undo")
    child("errorDetails").clicked()
    compare(child("errorDetailsText").text, message)

    var backup = "01M94ZA7CEY9WBM1X4BAGD8Y5P"
    svc.lastError = cardOf({ "ok": false, "error": { "code": "hash_mismatch",
      "message": "backup " + backup + ": WTF/Config.wtf does not match its recorded hash", "fix": "", "fix_argv": null,
      "alternatives": [], "retryable": false, "details": { "backup": backup, "expected": "ab", "actual": "cd" } } },
      ["omaddons", "backup", "restore", "-t", "retail", "--dry-run", "--", backup])
    compare(child("errorTitle").text, "That backup is damaged")
    compare(child("errorSentence").text, "It can't be restored.")
    compare(findChild(view, "errorButton_retry"), null)
    verify(!child("errorDetailsText").visible, "a new failure's Details start closed")
    child("errorDetails").clicked()
    compare(child("errorDetailsText").text, "backup " + backup + ": WTF/Config.wtf does not match its recorded hash")
  }

  // No client: no command line to type anywhere (1n2p.32). Every view's state is the
  // welcome card with Scan again and Add a client folder (tst_onboarding.qml drives it).
  function test_no_clients_offers_the_welcome_card_never_a_command() {
    svc.targets = []
    verify(!child("scope").visible, "no client to choose")
    compare(findChild(view, "noTargets"), null, "the terminal-only text is gone")
    var state = Model.viewState("updates", { "service": svc, "nowMs": Date.now() })
    compare([state.state, state.notices[0].kind, state.notices[0].actions.map(function(a) { return a.name })],
      ["welcome", "welcome", ["rescan", "add"]])
    // A status that failed lists no client either: it is no welcome.
    var kept = svc.summary
    svc.summary = null
    verify(Model.viewState("updates", { "service": svc, "nowMs": Date.now() }).state !== "welcome")
    svc.summary = kept
    // Add a client folder opens its page, with the path box.
    verify(view.stateAction("add"))
    verify(view.topPage !== null)
    verify(findChild(view, "pathField") !== null)
  }

  // ------------------------------------------------------------- the plan sheet

  function test_yes_needs_a_fresh_press_after_a_stale_preview() {
    svc.confirm = { "sheet": planSheet("Remove Foo from Retail?"), "stale": "" }
    sheetHasKeys()
    var sheet = child("planSheet")
    compare(sheet.selectedIndex, 0, "a new preview starts on Cancel")
    // Its title names the change, its verb is the change's, destructive in urgent.
    compare([child("sheetTitle", sheet).text, child("sheetConfirm", sheet).text, child("sheetCancel", sheet).text],
      ["Remove Foo from Retail?", String.fromCodePoint(0xF01B4) + " Remove Foo", "Cancel"])
    verify(child("destructiveBorder", sheet).visible)
    verify(!child("planStale", sheet).visible, "no banner on a first preview")
    // Behind the sheet nothing acts.
    keyClick("u")
    compare(svc.runs.length, 0)
    keyClick("y")
    compare(svc.yes, 1)
    // The run found the plan stale: the service previews again, with the banner.
    var banner = "Changed since you looked: a newer version came out, or the change is different now. Nothing ran; here is what would happen now."
    svc.confirm = { "sheet": planSheet("Remove Foo from Retail?", banner), "stale": banner }
    sheetHasKeys()
    verify(child("planStale", sheet).visible)
    compare(child("planStale", sheet).title, banner)
    compare(sheet.selectedIndex, 0, "the new preview starts on Cancel too")
    // The key still held from the first Yes arrives only as auto-repeat: never a Yes.
    verify(view.confirmKey(Qt.Key_Y, "y", true))
    verify(view.confirmKey(Qt.Key_Return, "", true))
    compare(svc.yes, 1)
    // Enter on Cancel cancels; a fresh y confirms.
    keyClick(Qt.Key_Return)
    compare(svc.no, 1)
    svc.confirm = { "sheet": planSheet("Remove Foo from Retail?"), "stale": "" }
    sheetHasKeys()
    keyClick("l")
    compare(sheet.selectedIndex, 1)
    keyClick(Qt.Key_Return)
    compare(svc.yes, 2)
    // Back to the frame's keys.
    tryVerify(function() { return child("keyCatcher").activeFocus })
    keyClick("c")
    compare(svc.checks, 1)
  }

  function test_esc_and_n_cancel_the_plan_sheet() {
    svc.confirm = { "sheet": planSheet("Undo the update on Classic Era from 2026-10-22 22:46?"), "stale": "" }
    sheetHasKeys()
    keyClick(Qt.Key_Escape)
    compare(svc.no, 1)
    svc.confirm = { "sheet": planSheet("Undo the update on Classic Era from 2026-10-22 22:46?"), "stale": "" }
    sheetHasKeys()
    keyClick("n")
    compare(svc.no, 2)
    compare(svc.yes, 0)
  }

  // Forty items: none is cut, the panel asks for the room, and past its cap the body
  // scrolls inside the sheet, by j and k too.
  function test_forty_items_scroll_inside_the_plan_sheet() {
    var small = make({ "svc": svc, "height": 420 })
    view.opened = false
    open(small)
    var frameOnly = small.contentImplicitHeight
    svc.confirm = { "sheet": planSheet("Remove 40 addons from Retail?", "", 40), "stale": "" }
    tryVerify(function() { return child("planSheet", small).keyItem.activeFocus })
    var sheet = child("planSheet", small)
    compare(child("planItems", sheet).count, 40, "every item, no cap")
    verify(small.contentImplicitHeight > frameOnly, "the panel asks for the sheet's room")
    compare(child("sheetConfirm", sheet).text, String.fromCodePoint(0xF01B4) + " Remove 40")
    var body = child("sheetBody", sheet)
    tryVerify(function() { return body.contentHeight > body.height + 1 }, 2000, "the body overflows: " + body.contentHeight + " in " + body.height)
    verify(body.interactive)
    compare(body.contentY, 0)
    keyClick("j")
    verify(body.contentY > 0, "j scrolls the sheet")
    keyClick("k")
    compare(body.contentY, 0, "k scrolls back")
    compare([svc.yes, svc.no], [0, 0], "scrolling decides nothing")
  }

  // ------------------------------------------------------------- the last change

  // A last change the cached status cannot tell (never a guessed run, M3-D37): Undo
  // opens History, where every change has its own undo (1n2p.30), and runs nothing.
  function test_an_unknown_last_change_opens_history() {
    svc.lastChange = { "unknown": true }
    verify(findChild(view, "lastChangeUnknown") === null, "no 'last change: unknown' line")
    verify(child("undoButton").enabled)
    compare(child("undoButton").tooltipText, "Undo: choose the change in History (Ctrl+Z)")
    keyClick(Qt.Key_Z, Qt.ControlModifier)
    compare(view.view, "history")
    compare(svc.cliRuns.length, 0)
    compare(svc.reads[svc.reads.length - 1], "history")
  }

  function test_an_undo_is_offered_as_redo() {
    // The model's own label (omad-8c50i.22): the client by player name, and a redo says
    // so, never "Redo undo".
    svc.lastChange = Model.lastChangeOf({ "kind": "undo", "targets": ["era"],
      "undo": { "command": "omaddons undo --run 01K", "argv": ["omaddons", "undo", "--run", "01K"] } }, "ok",
      [{ "id": "era", "displayName": "Classic Era" }])
    compare(child("undoButton").tooltipText, "Redo on Classic Era (Ctrl+Z)")
    keyClick(Qt.Key_Z, Qt.ControlModifier)
    compare(json(svc.cliRuns[0]), json([["omaddons", "undo", "--run", "01K"], "Redo on Classic Era"]))
  }

  // omad-8c50i.83: after a redo, Undo last undoes the install again, as the real binary's
  // status says after an install, its undo and that undo's undo: its label and the
  // request's reason name an undo of the install, never a redo.
  function test_after_a_redo_undo_last_undoes_the_change_again() {
    var status = JSON.parse(Fixtures.text("status-after-redo"))
    compare([status.data.last_change.kind, status.data.last_change.redo], ["undo", false])
    svc.lastChange = Model.reduceStatus(status).lastChange
    compare(child("undoButton").tooltipText, "Undo install on Retail (Ctrl+Z)")
    keyClick(Qt.Key_Z, Qt.ControlModifier)
    compare(json(svc.cliRuns[0]), json([status.data.last_change.undo.argv, "Undo install on Retail"]))
  }

  function test_a_take_over_is_undone_in_words() {
    svc.lastChange = Model.lastChangeOf({ "kind": "adopt", "targets": ["retail"],
      "undo": { "command": "omaddons undo --run 01L", "argv": ["omaddons", "undo", "--run", "01L"] } }, "ok",
      [{ "id": "retail", "displayName": "Retail" }])
    compare(child("undoButton").tooltipText, "Undo take-over on Retail (Ctrl+Z)")
    keyClick(Qt.Key_Z, Qt.ControlModifier)
    compare(json(svc.cliRuns[0]), json([["omaddons", "undo", "--run", "01L"], "Undo take-over on Retail"]))
  }

  // ------------------------------------------------------------- the footer

  // A change running as the service starts it, after `event` (a progress line) when given.
  function changeActivity(label, event) {
    var a = Model.activityStart({ "id": 1, "kind": "mutation", "lane": "mutation", "priority": "user",
      "template": "update_target", "slots": { "target": "retail" }, "label": label }, Date.now(), null)
    return event ? Model.activityProgress(a, event, Date.now()) : a
  }

  function checkActivity() {
    return Model.activityStart({ "id": 2, "resource": "check", "kind": "data", "lane": "network", "label": "Check for updates" }, Date.now(), null)
  }

  function test_the_footer_shows_progress_the_result_and_the_fix() {
    svc.action = { "label": "Update all", "current": 1, "total": 4, "message": "download 1/4 · gh:o/dbm@2 on retail" }
    svc.activity = changeActivity("Update all", { "event": "progress", "phase": "download", "message": "gh:o/dbm@2 on retail",
      "current": 1, "total": 4, "target": "retail", "ref": "gh:o/dbm" })
    svc.queuedText = "Next: Update era"
    verify(child("progressTrack").visible)
    compare(child("progressFill").width, child("progressTrack").width * 0.25)
    // The phase in words, never the CLI's own message (UX-32).
    compare(child("progressLine").text, "Update all: downloading (1 of 4)")
    compare(child("queued").text, "Next: Update era")
    verify(child("busyNote").visible)
    verify(!child("activityCancel").visible, "a change in flight is never cancelled")
    verify(!child("undoButton").enabled, "no undo while a change runs")
    svc.action = null
    svc.activity = null
    svc.queuedText = ""
    verify(!child("activityBar").visible)
    svc.lastResult = { "ok": true, "line": "Updated 3 addons on 2 clients · /reload in game", "partial": false,
      "commands": [{ "action": "undo", "command": "omaddons undo", "argv": ["omaddons", "undo"], "runnable": true }] }
    compare(child("toastLine").text, "Updated 3 addons on 2 clients · /reload in game")
    child("toastUndo").clicked()
    compare(json(svc.cliRuns[0]), json([["omaddons", "undo"], "Undo"]))
    // A fix is named for what it does (omad-8c50i.17), never its command line; its run
    // says the same words, and Copy command copies the command line.
    svc.lastError = { "message": "no release of Foo loads on era", "code": "no_compatible_release",
      "fixes": Model.fixButtons({ "ok": false, "error": { "code": "no_compatible_release", "message": "no release of Foo loads on era",
        "fix": "omaddons outdated --refresh", "fix_argv": ["omaddons", "outdated", "--refresh"], "alternatives": [
          { "display": "omaddons install ./Bar-2.1.0.zip -t retail", "argv": ["omaddons", "install", "./Bar-2.1.0.zip", "-t", "retail"] }] } },
        svc.targets),
      "fixText": "" }
    compare(child("errorMessage").text, "no release of Foo loads on era")
    compare([child("fix_0").text, child("fix_1").text], ["Check for updates", "Install Bar-2.1.0.zip"])
    verify(child("fix_0").bordered && !child("fix_1").bordered, "the fix first, an alternative after it")
    // A read's fix is the panel's own way to it (omad-8c50i.63): Check now, never the
    // read run as is, and the card goes. Copy command still copies the CLI's command.
    verify(child("fix_0").visible && child("fix_1").visible, "both fixes drawn")
    child("copyFixCommand").clicked()
    compare(svc.copies[svc.copies.length - 1], "omaddons outdated --refresh")
    compare(child("errorCopied").text, "Copied")
    var checks = svc.checks
    var dismissals = svc.dismissals
    child("fix_0").clicked()
    compare([svc.checks, svc.dismissals, svc.cliRuns.length, svc.lastError], [checks + 1, dismissals + 1, 1, null])
    svc.lastError = { "message": "no release of Foo loads on era", "code": "no_compatible_release", "fixes": [], "fixText": "" }
    svc.lastError = { "message": "Omarchy is not installed here", "code": "not_found", "fixes": [],
      "fixText": "this needs the Omarchy desktop (omarchy.org); everything else works without it" }
    compare(child("fixText").text, "this needs the Omarchy desktop (omarchy.org); everything else works without it")
    // The next change runs: the earlier failure is not shown under its progress.
    verify(child("errorCard").visible)
    svc.action = { "label": "Remove Foo", "current": 1, "total": 1, "message": "stage 1/1 · era" }
    verify(!child("errorCard").visible, "no earlier error while a change runs")
    svc.action = null
    verify(child("errorCard").visible)
    // A failure stays until it is dismissed (the way above took one card with it).
    child("errorDismiss").clicked()
    compare(svc.dismissals, dismissals + 2)
    verify(!child("errorCard").visible)
  }

  function test_a_check_shows_in_the_activity_bar_and_can_be_cancelled() {
    svc.lastResult = { "ok": true, "line": "Updated 1 addon", "partial": false, "commands": [] }
    verify(child("toast").showing)
    svc.activity = checkActivity()
    verify(child("activityBar").visible)
    compare(child("progressLine").text, "Checking for updates…")
    // No count yet: the fixed 15 % fill.
    compare(child("progressFill").width, child("progressTrack").width * 0.15)
    verify(!child("busyNote").visible, "a check holds no change back")
    verify(!child("toast").showing, "the activity bar shows the check, not the last result")
    verify(child("activityCancel").visible)
    child("activityCancel").clicked()
    compare(svc.cancels, 1)
    svc.activity = Model.activityProgress(checkActivity(), { "event": "progress", "phase": "fetch", "message": "gh:o/foo",
      "current": 12, "total": 42, "target": null, "ref": "gh:o/foo" }, Date.now())
    compare(child("progressLine").text, "Checking for updates (12 of 42)")
    svc.activity = null
    verify(child("toast").showing, "the last result comes back while it is held")
    compare(child("toastLine").text, "Updated 1 addon")
  }

  function test_the_last_result_leaves_when_its_hold_ends() {
    svc.lastResult = { "ok": true, "line": "Updated 1 addon", "partial": false, "commands": [] }
    verify(child("toast").showing)
    svc.resultShown = false
    verify(!child("toast").showing)
    // It fades out in 120 ms, then gives the footer its room back.
    tryCompare(child("toast"), "visible", false, 1000)
    verify(child("freshness").visible, "the footer stays")
    compare(child("freshness").width, child("footerRow").width)
  }

  function test_a_check_the_full_network_lane_drops_says_so() {
    svc.checkAccepted = false
    keyClick("c")
    compare(svc.checks, 1)
    compare(child("toastLine").text, Model.copy("activity.lane_full"))
    verify(findChild(child("toast"), "alertGlyph").visible, "a refusal carries the alert glyph")
  }

  // ------------------------------------------------------------- the corner toast (omad-92d5)

  // The toast is on the footer row's right, its right edge the panel content's, below
  // the activity bar; the freshness footer stays on the left.
  function test_the_toast_sits_in_the_bottom_right_corner_below_the_activity_bar() {
    var toast = child("toast")
    var row = child("footerRow")
    svc.activity = checkActivity()
    view.flash("Copied the report on Foo", true)
    verify(toast.showing)
    tryCompare(toast, "opacity", 1, 1000)
    var bar = child("activityBar")
    verify(bar.visible)
    var toastAt = toast.mapToItem(view, 0, 0)
    var rowAt = row.mapToItem(view, 0, 0)
    var barAt = bar.mapToItem(view, 0, 0)
    compare(toastAt.x + toast.width, rowAt.x + row.width, "right-aligned on the footer row")
    verify(toastAt.y >= barAt.y + bar.height, "below the activity bar")
    verify(toastAt.y + toast.height <= rowAt.y + row.height)
    compare(toast.width, Math.ceil(toast.width), "a whole-pixel width (omad-kldz)")
    var freshness = child("freshness")
    verify(freshness.visible)
    compare(freshness.mapToItem(view, 0, 0).x, rowAt.x, "the footer on the left")
    verify(freshness.width + toast.width <= row.width, "the footer gives the toast its room")
    // The row is the panel's last: nothing under it.
    var bottom = child("footer")
    compare(rowAt.y + row.height, bottom.mapToItem(view, 0, 0).y + bottom.height)
  }

  // The content never moves as a toast comes and goes: the row is as tall either way.
  function test_the_footer_row_keeps_its_height_with_a_toast_or_without() {
    var row = child("footerRow")
    verify(!child("toast").showing)
    var empty = row.height
    svc.lastResult = { "ok": true, "line": "Pinned 1 addon", "partial": false,
      "commands": [{ "action": "undo", "command": "omaddons undo", "argv": ["omaddons", "undo"], "runnable": true }] }
    verify(child("toastUndo").visible)
    compare(row.height, empty)
    svc.resultShown = false
    tryCompare(child("toast"), "visible", false, 1000)
    compare(row.height, empty)
  }

  // A note (a copy's flash, a refusal, a key's note) leaves when its hold ends, and the
  // pointer over the toast holds it; the frame passes the hover to the service's result
  // hold, and lets go when the panel closes.
  function test_a_note_leaves_when_its_hold_ends_and_hover_holds_it() {
    var toast = child("toast")
    view.flash("Copied the report on Foo", true)
    verify(toast.showing)
    verify(!findChild(toast, "alertGlyph").visible, "a copy that happened carries no alert")
    tryVerify(function() { return !toast.showing }, Model.FLASH_HOLD_MS + 1500, "the flash leaves")
    view.flash("Copied the report on Foo", true)
    view.toastHovered(true)
    compare(svc.held, true)
    wait(Model.FLASH_HOLD_MS + 300)
    verify(toast.showing, "held while the pointer is over it")
    view.toastHovered(false)
    compare(svc.held, false)
    tryVerify(function() { return !toast.showing }, Model.FLASH_HOLD_MS + 1500, "it leaves once let go")
    // A copy that did not happen: the alert glyph, and a note's hold.
    view.flash("Couldn't copy (wl-copy is missing)", false)
    verify(findChild(toast, "alertGlyph").visible)
    // Closing the panel lets go of the result's hold.
    view.toastHovered(true)
    view.opened = false
    compare(svc.held, false)
  }

  // A newer message takes the toast: a result over a note, a note over a result; when
  // the note goes, a result still held comes back.
  function test_the_newest_message_shows() {
    var toast = child("toast")
    view.flash("Copied the report on Foo", true)
    svc.lastResult = { "ok": true, "line": "Pinned 1 addon", "partial": false, "commands": [] }
    compare(child("toastLine").text, "Pinned 1 addon")
    compare(view.toastNote, null)
    keyClick("x")
    compare(child("toastLine").text, "Nothing to remove here")
    // Any next key takes a key's note away.
    keyClick("j")
    compare(view.keyNote, "")
    compare(child("toastLine").text, "Pinned 1 addon", "the held result comes back")
  }

  // UX-28, omad-uuwz: a change that ended with no answer is the failure card alone.
  function test_a_failure_the_card_states_is_not_said_again_in_the_toast() {
    svc.lastError = { "message": "omaddons stopped answering during Update Foo", "code": "timeout", "fixes": [], "fixText": "" }
    svc.lastResult = { "ok": false, "line": "omaddons stopped answering during Update Foo", "partial": false, "commands": [] }
    verify(child("errorCard").visible)
    verify(!child("toast").showing)
    // A partial result keeps its line beside the card.
    svc.lastResult = { "ok": false, "line": "Updated 2 of 3; Plater failed: the download stopped", "partial": true, "commands": [], "fixes": [] }
    verify(child("toast").showing)
  }

  function test_the_activity_bar_says_how_long_and_when_it_has_gone_quiet() {
    var a = checkActivity()
    a.startedAt = Date.now() - 45000
    a.lastEventAt = Date.now() - 35000
    svc.activity = a
    // Read at once (a new activity reads the clock), then each second.
    verify(child("activityElapsed").visible)
    verify(/^4[56] s$/.test(child("activityElapsed").text), child("activityElapsed").text)
    verify(/^Still working \(no news for 3[56] s\)$/.test(child("activityStalled").text), child("activityStalled").text)
    tryVerify(function() { return /^4[78] s$/.test(child("activityElapsed").text) }, 3000, "it ticks")
  }

  // A repair's Undo (G2) is the bound Undo last: shown only once a status read after the
  // repair names it as the last change, never the fix envelope's own `doctor undo` hint.
  function repairChange(run) {
    return Model.lastChangeOf({ "run": run, "kind": "repair", "at": "2026-11-08T07:23:33Z", "actor": "widget", "reason": "Repair",
      "targets": [], "changes": {}, "undo": { "command": "omaddons undo --run " + run, "argv": ["omaddons", "undo", "--run", run] } }, "ok")
  }

  function test_the_results_undo_of_a_repair_is_undo_last_once_status_names_it() {
    var run = "01M9RVNRVNRVNRVNRVNRVNRVNR"
    svc.lastChange = repairChange(run)
    var result = { "ok": true, "line": "Repaired: chmod 0600 <config>/credentials/github (was 0644)", "partial": false,
      "repair": true, "statusSeen": false, "fixes": [],
      "commands": [{ "action": "undo", "command": "omaddons doctor undo r", "argv": null, "runnable": false }] }
    svc.lastResult = result
    compare(child("toastLine").text, "Repaired: chmod 0600 <config>/credentials/github (was 0644)")
    verify(!child("toastUndo").visible, "no Undo before a status names the repair")
    var seen = JSON.parse(JSON.stringify(result))
    seen.statusSeen = true
    svc.lastResult = seen
    verify(child("toastUndo").visible)
    child("toastUndo").clicked()
    compare(json(svc.cliRuns[0]), json([["omaddons", "undo", "--run", run], "Undo"]))
    // Another change since: the result's Undo would not revert the repair.
    svc.lastChange = { "unknown": false, "kind": "update", "label": "Undo update on Classic Era",
      "undo": { "command": "omaddons undo --run 01J", "argv": ["omaddons", "undo", "--run", "01J"], "destructive": true, "runnable": true } }
    verify(!child("toastUndo").visible)
  }

  function test_undo_last_of_a_repair_reads_undo_repair() {
    var run = "01M9RVNRVNRVNRVNRVNRVNRVNR"
    svc.lastChange = repairChange(run)
    compare(child("undoButton").tooltipText, "Undo repair (Ctrl+Z)")
    keyClick(Qt.Key_Z, Qt.ControlModifier)
    compare(json(svc.cliRuns[0]), json([["omaddons", "undo", "--run", run], "Undo repair"]))
  }

  function test_a_partial_result_offers_each_failed_items_fix() {
    svc.lastResult = { "ok": true, "line": "Updated 2 of 3; Plater failed: the download stopped", "partial": true, "commands": [],
      "fixes": [{ "command": "omaddons update -t era -- Plater", "argv": ["omaddons", "update", "-t", "era", "--", "Plater"], "runnable": true,
        "label": "Update Plater" }] }
    compare(child("toastLine").text, "Updated 2 of 3; Plater failed: the download stopped")
    verify(child("itemFixes").visible)
    // Named for what it does, never its command line (omad-8c50i.17).
    compare(child("itemFix_0").text, "Update Plater")
    child("itemFix_0").clicked()
    compare(json(svc.cliRuns[0]), json([["omaddons", "update", "-t", "era", "--", "Plater"], "Update Plater"]))
    // Copy command copies the command line, and says so beside it.
    compare(child("itemFixCopied").text, "")
    child("itemFixCopy").clicked()
    compare(svc.copies[svc.copies.length - 1], "omaddons update -t era -- Plater")
    compare(child("itemFixCopied").text, "Copied")
    svc.copyOk = false
    child("itemFixCopy").clicked()
    compare(child("itemFixCopied").text, "Couldn't copy (wl-copy is missing)")
  }

  // ------------------------------------------------------------- the frame (design doc §2.1)

  // The hero says "omaddons" on every screen with nothing under it (omad-224l): the
  // scope is the Dropdown's, the counts the tabs', when updates were checked and who runs
  // the footer's. Its glyph still says what needs you.
  function test_the_hero_says_omaddons_alone_and_its_glyph_what_needs_you() {
    var hero = child("hero")
    compare([hero.title, hero.meta, hero.detail], ["omaddons", "", ""])
    compare(child("freshness").text, "Updates checked just now · retail running")
    keyClick("t")
    compare(view.filter, "era")
    compare([hero.title, hero.meta, hero.detail], ["omaddons", "", ""])
    // A new Lua error turns the glyph urgent; the hero still says nothing more.
    var targets = JSON.parse(JSON.stringify(svc.targets))
    targets[0].errors = { "new": 2 }
    svc.targets = targets
    compare(hero.meta, "")
    compare(view.heroState, "urgent")
    var glyph = findChild(hero, "heroGlyph")
    verify(glyph !== null)
    compare(String(glyph.color), String(view.urgent))
    keyClick("t")
    compare(view.heroState, "quiet", "retail has none")
    // While a change runs, the glyph is the accent's.
    svc.action = { "label": "Update all", "current": 0, "total": 1, "message": "" }
    compare(view.heroState, "busy")
    compare(String(glyph.color), String(view.accent))
  }

  function test_the_scope_dropdown_follows_t_and_sets_the_scope() {
    var scope = child("scope")
    verify(scope.visible)
    compare(json(scope.options.map(function(o) { return o.value })), json(["", "era", "retail"]))
    compare(scope.options[2].label, "retail · 2 updates · running")
    compare(scope.value, "")
    // Closed, it names the scope only; the list keeps the counts (omad-sj3y).
    compare(scope.options[0].label, "All clients · 3 updates")
    compare(scope.currentLabel(), "All clients")
    // The kit's own trigger text calls the override.
    compare(findChild(scope, "dropdownText").text, "All clients")
    keyClick("t")
    compare(scope.value, "era", "the trigger follows t")
    compare(scope.currentLabel(), "era")
    compare(findChild(scope, "dropdownText").text, "era")
    keyClick("T")
    compare(scope.value, "")
    scope.choose("retail")
    compare(view.filter, "retail")
    compare(child("hero").title, "omaddons")
    compare(scope.currentLabel(), "retail")
    // No compatible answer: no scope, no tabs (§2.1).
    svc.phase = "missing"
    verify(!scope.visible)
    verify(!child("switcher").visible)
  }

  // Three clients here and one uninstalled (§2.2): the Dropdown lists the missing one
  // last, `t` and `T` step through the three only, and the trigger follows.
  function test_the_switcher_lists_every_client_and_t_steps_through_the_ones_here() {
    svc.targets = [
      { "id": "anniversary", "displayName": "Burning Crusade Anniversary", "missing": true, "running": false, "issues": [] },
      { "id": "era", "displayName": "Classic Era", "running": false, "updates": { "available": 1 }, "issues": [] },
      { "id": "forever", "displayName": "WoW: Forever", "running": false, "runningUnknown": true, "issues": [] },
      { "id": "retail", "displayName": "Retail", "running": true, "updates": { "available": 2 }, "issues": [] }
    ]
    var scope = child("scope")
    compare(json(scope.options.map(function(o) { return o.label })), json(["All clients · 3 updates", "Classic Era · 1 update",
      "WoW: Forever · can't tell if running", "Retail · 2 updates · running", "Burning Crusade Anniversary · not found"]))
    var seen = []
    for (var i = 0; i < 4; i++) {
      keyClick("t")
      seen.push([view.filter, scope.value, scope.currentLabel()])
    }
    compare(json(seen), json([["era", "era", "Classic Era"], ["forever", "forever", "WoW: Forever"],
      ["retail", "retail", "Retail"], ["", "", "All clients"]]))
    keyClick("T")
    compare(scope.value, "retail")
    // The missing client is chosen in the Dropdown; from it, t goes back to All.
    scope.choose("anniversary")
    compare(scope.currentLabel(), "Burning Crusade Anniversary")
    keyClick("t")
    compare(view.filter, "")
    // The footer counts no clients: the open Dropdown names them (omad-8c50i.9).
    verify(child("freshness").text.indexOf("client") === -1, child("freshness").text)
  }

  // §2.2: a panel opens on the one running client; else on the scope a panel showed
  // last in this shell session, kept by the service for every bar's panel; else All.
  function test_the_panel_opens_on_the_running_client_else_the_last_scope_else_all() {
    var fresh = make({ "svc": svc })
    open(fresh)
    compare(fresh.filter, "retail", "the one client that runs")
    compare(svc.scope, "retail")
    fresh.opened = false
    svc.targets = svc.targets.map(function(t) { return Object.assign({}, t, { "running": false }) })
    fresh.setFilter("era")
    // Closed and opened again, and another bar's panel too: both on era.
    open(fresh)
    compare(fresh.filter, "era")
    var other = make({ "svc": svc })
    open(other)
    compare(other.filter, "era", "the service keeps the scope for every bar's panel")
    // A missing client is never a default scope.
    other.opened = false
    svc.targets = svc.targets.concat([{ "id": "classic", "displayName": "Classic", "missing": true, "running": false, "issues": [] }])
    other.setFilter("classic")
    open(other)
    compare(other.filter, "")
    // Two clients running: neither is chosen for you; the last scope stands.
    other.opened = false
    other.setFilter("era")
    svc.targets = svc.targets.map(function(t) { return Object.assign({}, t, { "running": !t.missing }) })
    open(other)
    compare(other.filter, "era")
  }

  // §2.2: a client forgotten or renamed while it is the scope: back to All. A status
  // that failed (no summary) says nothing about which clients exist.
  function test_a_client_that_is_gone_from_status_falls_back_to_all() {
    view.setFilter("era")
    var summary = svc.summary
    svc.summary = null
    svc.targets = [svc.targets[1]]
    compare(view.filter, "era", "no answer: the scope stands")
    svc.summary = summary
    svc.targets = svc.targets.slice()
    compare(view.filter, "")
    compare(child("scope").currentLabel(), "All clients")
    // A client that went missing stays the scope: it says what happened to it.
    view.setFilter("retail")
    svc.targets = [Object.assign({}, svc.targets[0], { "missing": true })]
    compare(view.filter, "retail")
  }

  // `o` (§2.2): under All, the client of the row under the cursor, never a guess; the
  // scoped client's otherwise.
  function test_o_under_all_opens_the_cursored_rows_client_and_never_guesses() {
    view.viewComponents = { "updates": rowsView }
    compare(view.filter, "")
    keyClick("o")
    compare(Quickshell.detachedCommands.length, 0)
    compare(child("toastLine").text, "Choose a client first: t, or a row of one")
    verify(!child("openButton").enabled)
    // The first j highlights the era row, the second the retail row.
    keyClick("j")
    keyClick("j")
    compare([view.cursorActive, view.cursor], [true, 1])
    verify(child("openButton").enabled)
    keyClick("o")
    compare(json(Quickshell.detachedCommands[0]), json(["xdg-open", "/games/retail/Interface/AddOns"]))
    keyClick("k")
    keyClick("o")
    compare(json(Quickshell.detachedCommands[1]), json(["xdg-open", "/games/era/Interface/AddOns"]))
    // Under one client, that client's, whichever row the cursor is on.
    view.setFilter("retail")
    keyClick("o")
    compare(json(Quickshell.detachedCommands[2]), json(["xdg-open", "/games/retail/Interface/AddOns"]))
  }

  function test_the_tabs_count_what_each_view_has_and_urgent_counts_say_so() {
    compare(child("countText", child("tab_updates")).text, "3")
    verify(child("countText", child("tab_updates")).visible)
    verify(!findChild(child("tab_issues"), "countText").visible, "a zero count is not shown")
    var targets = JSON.parse(JSON.stringify(svc.targets))
    targets[1].issues = [{ "id": "fm-1", "urgent": true, "title": "a journal waits" }]
    svc.targets = targets
    svc.commands = [{ "action": "backup_create", "argv": ["omaddons", "backup", "create", "-t", "era"] }]
    compare(child("countText", child("tab_issues")).text, "1")
    verify(child("countText", child("tab_issues")).font.bold, "urgent: bold, on an urgent border")
    compare(child("countText", child("tab_backups")).text, "1")
    verify(!child("countText", child("tab_backups")).font.bold)
    // Each tab says its key.
    compare(child("tab_search").tooltipText, "Search (3)")
    // Under one client, its counts.
    keyClick("t")
    compare(child("countText", child("tab_updates")).text, "1")
    verify(!findChild(child("tab_issues"), "countText").visible)
  }

  function test_progress_results_cards_and_the_footer_stay_visible_below_a_long_list() {
    view.viewComponents = { "updates": longView }
    svc.action = { "label": "Update all", "current": 1, "total": 4, "message": "retail: download 1/4" }
    svc.activity = changeActivity("Update all", null)
    svc.lastError = { "message": "DBM failed to update", "code": "network", "fixes": [], "fixText": "" }
    view.height = 400
    waitForRendering(view)
    keyClick("G")
    compare(view.cursor, 149)
    var flick = child("contentFlick")
    verify(flick.contentY > 0, "the list scrolled")
    compare(flick.contentY, flick.contentHeight - flick.height, "to its end")
    for (var name of ["progressLine", "freshness"]) {
      var item = child(name)
      verify(item.visible, name)
      var y = item.mapToItem(view, 0, 0).y
      verify(y >= 0 && y + item.height <= view.height, name + " is inside the panel at " + y)
    }
    // The failure card is pinned too (shown once the change is over).
    svc.action = null
    var card = child("errorCard")
    verify(card.visible)
    var cardY = card.mapToItem(view, 0, 0).y
    verify(cardY >= 0 && cardY + card.height <= view.height, "the failure card is inside the panel at " + cardY)
    compare(child("freshness").text, "Updates checked just now · retail running")
  }

  function test_esc_backs_out_one_layer_at_a_time_dialog_page_filter_panel() {
    view.viewComponents = { "updates": filterView }
    var closed = 0
    view.closeRequested.connect(function() { closed++ })
    verify(view.push({ "title": "DBM", "component": fakeView, "props": { "rowCount": 2 } }))
    compare(child("page").item.rowCount, 2, "the page gets its props")
    compare(child("backButton").text, "Updates")
    verify(!child("content").visible, "the page replaces the view")
    // A plan sheet is the top layer.
    svc.confirm = { "sheet": planSheet("Remove Foo from Retail?"), "stale": "" }
    sheetHasKeys()
    keyClick(Qt.Key_Escape)
    compare([svc.no, view.pages.length, closed], [1, 1, 0], "Esc cancels the sheet only")
    tryVerify(function() { return view.focusItem.activeFocus })
    // Then the page.
    keyClick(Qt.Key_Escape)
    compare([view.pages.length, closed], [0, 0], "then the page")
    verify(child("content").visible)
    // Then the view's filter, then the panel.
    var loaded = child("content").item
    loaded.filterText = "plat"
    keyClick(Qt.Key_Escape)
    compare([loaded.filterText, closed], ["", 0], "then the filter")
    keyClick(Qt.Key_Escape)
    compare(closed, 1, "then the panel closes")
  }

  function test_a_deeper_stack_shows_its_trail_and_h_or_the_back_button_pops_it() {
    view.push({ "title": "DBM", "component": fakeView })
    view.push({ "title": "LibDBIcon", "component": fakeView })
    compare(child("backButton").text, "Updates › DBM")
    keyClick("?")
    compare(child("sheetTitle", child("help")).text, "Keys · LibDBIcon")
    keyClick("?")
    tryVerify(function() { return view.focusItem.activeFocus })
    keyClick("l")
    compare(view.pages.length, 2, "l does nothing on a page")
    keyClick("h")
    compare(view.pages.length, 1)
    compare(child("backButton").text, "Updates")
    child("backButton").clicked()
    compare(view.pages.length, 0)
    // A tab clears the stack.
    view.push({ "title": "DBM", "component": fakeView })
    keyClick("5")
    compare([view.view, view.pages.length], ["issues", 0])
  }

  // omad-8c50i.91: an addon's page never goes over itself. Asked for the addon on top,
  // nothing changes; for one lower in the stack, back goes to it, to the row it left.
  function test_an_addon_page_never_stacks_on_itself() {
    var addon = function(name, ref) {
      return { "title": name, "component": fakeView, "kind": "addon", "props": { "name": name, "ref": ref || "", "link": "" } }
    }
    view.push(addon("DBM", "gh:o/dbm"))
    view.cursor = 2
    view.cursorActive = true
    view.push(addon("LibDBIcon"))
    compare([view.pages.length, view.backText()], [2, "Updates › DBM"])
    verify(view.openAddon("LibDBIcon", ""), "asked, and answered")
    compare([view.pages.length, view.backText()], [2, "Updates › DBM"], "the page on top: nothing changes")
    view.push(addon("BigWigs"))
    compare(view.backText(), "Updates › DBM › LibDBIcon")
    // By its name, its ref unknown to the asker or the same.
    verify(view.openAddon("DBM", "gh:o/dbm"))
    compare([view.pages.length, view.backText(), view.pages[0].title], [1, "Updates", "DBM"], "a lower page: back to it")
    compare([view.cursor, view.cursorActive], [2, true], "to the row it left")
    verify(view.openAddon("DBM", ""))
    compare(view.pages.length, 1)
  }

  // omad-8c50i.51: a page's own button sits at the back row's right end; on a deep trail
  // back's words elide before it leaves the row, at 400 px and at 540 px zoomed 1.5×;
  // back to a page with none, back has the row again.
  function test_a_page_s_own_button_shares_the_back_row_on_a_deep_trail() {
    for (var size of [[400, 1.0], [540, 1.5]]) {
      var what = size[0] + " px at zoom " + size[1]
      view.width = size[0]
      view.uiScale = size[1]
      view.push({ "title": "A page whose title runs long", "component": fakeView })
      view.push({ "title": "Another page whose title is long as well", "component": fakeView })
      view.push({ "title": "LibDBIcon", "component": linkedPage })
      verify(waitForPolish(testCase.Window.window), "the window's layout settles")
      var row = child("backRow")
      var back = child("backButton")
      var web = child("pageWeb")
      verify(web.visible, what + ": the page's button shows")
      compare([web.text, web.tooltipText, web.Accessible.role], ["Web page", "Web page (w)", Accessible.Link])
      compare(back.text, "Updates › A page whose title runs long › Another page whose title is long as well", "the whole trail")
      verify(back.width < back.implicitWidth, what + ": back's words elide (" + back.width + " of " + back.implicitWidth + ")")
      verify(back.width + web.width + Style.spacing.sm <= row.width + 0.5, what + ": both fit the row (" + back.width + " + "
        + web.width + " in " + row.width + ")")
      var right = web.mapToItem(view, web.width, 0).x
      verify(right <= view.width + 0.5, what + ": the page's button inside the panel (" + right + " of " + view.width + ")")
      var middle = function(item) { return item.mapToItem(row, 0, item.height / 2).y }
      verify(Math.abs(middle(web) - middle(back)) <= 1, what + ": centred together")
      // Its click is the page's own `web` key.
      web.clicked()
      compare(JSON.stringify(view.current.keys.map(function(k) { return k[0] })), JSON.stringify(["web"]))
      // Back to a page that offers none: back has the row again, at the same height.
      var height = row.height
      keyClick("h")
      verify(!web.visible, what + ": no button for a page without one")
      compare(back.width, Math.min(back.implicitWidth, row.width))
      compare(row.height, height, what + ": the row keeps its height")
      keyClick("h")
      keyClick("h")
      compare(view.pages.length, 0)
    }
  }

  function test_z_fills_the_screen_and_the_text_zoom_scales_within_bounds() {
    keyClick("z")
    verify(view.zoomed)
    compare(child("zoomButton").tooltipText, "Back to panel size (z)")
    child("zoomButton").clicked()
    verify(!view.zoomed)
    var base = view.frameImplicitHeight
    keyClick(Qt.Key_Equal, Qt.ControlModifier)
    compare(view.uiScale, 1.1)
    compare(view.contentImplicitHeight, view.frameImplicitHeight * 1.1)
    compare(child("canvas").width, view.width / 1.1)
    keyClick(Qt.Key_Minus, Qt.ControlModifier)
    keyClick(Qt.Key_Minus, Qt.ControlModifier)
    compare(view.uiScale, 0.9)
    keyClick(Qt.Key_0, Qt.ControlModifier)
    compare(view.uiScale, 1.0)
    for (var i = 0; i < 20; i++) keyClick(Qt.Key_Equal, Qt.ControlModifier)
    compare(view.uiScale, 2.0, "at most 2×")
    for (var j = 0; j < 30; j++) view.bumpUiScale(-1)
    compare(view.uiScale, 0.6, "at least 0.6×")
    view.bumpUiScale(0)
    // Ctrl+wheel too; a plain wheel scrolls instead.
    mouseWheel(view, 50, 50, 0, 120, Qt.NoButton, Qt.ControlModifier)
    compare(view.uiScale, 1.1)
    mouseWheel(view, 50, 50, 0, 120)
    compare(view.uiScale, 1.1)
    // Kept in memory for the session: closing the panel keeps them, nothing writes them.
    keyClick("z")
    view.opened = false
    view.opened = true
    verify(view.zoomed)
    compare(view.uiScale, 1.1)
    compare(base > 0, true)
  }

  function test_the_open_panel_publishes_its_scope_view_stack_sheet_and_zoom() {
    compare(json(svc.panelState), json({ "scope": "", "view": "updates", "stackDepth": 0, "sheet": null, "zoomed": false, "textZoom": 1,
      "settingsOutcome": null }))
    keyClick("t")
    keyClick("2")
    view.push({ "title": "DBM", "component": fakeView })
    keyClick("z")
    compare(json(svc.panelState), json({ "scope": "era", "view": "installed", "stackDepth": 1, "sheet": null, "zoomed": true, "textZoom": 1,
      "settingsOutcome": null }))
    keyClick("?")
    compare(svc.panelState.sheet, "help")
    keyClick("?")
    // The settings sheet (omad-8c50i.54): named, its outcome null until a change from it.
    keyClick(",")
    compare([svc.panelState.sheet, svc.panelState.settingsOutcome], ["settings", null])
    keyClick(Qt.Key_Escape)
    svc.confirm = { "sheet": planSheet("Remove Foo from Retail?"), "stale": "" }
    compare(svc.panelState.sheet, "confirm")
    svc.confirm = null
    compare(svc.panelState.sheet, null)
    // A closed panel stops publishing.
    view.opened = false
    keyClick("t")
    view.filter = "retail"
    compare(svc.panelState.scope, "era")
  }

  function test_a_view_is_made_on_its_first_visit_and_kept() {
    viewsMade = 0
    view.viewComponents = { "updates": countedView, "installed": countedView }
    compare(viewsMade, 1, "only the view shown")
    keyClick("2")
    compare(viewsMade, 2)
    var installed = child("content").item
    installed.mark = "kept"
    keyClick("1")
    keyClick("2")
    compare(viewsMade, 2, "each made once")
    compare(child("content").item.mark, "kept", "and kept as it was")
  }

  function test_check_now_spins_while_a_check_runs() {
    var button = child("checkButton")
    verify(!button.spinning)
    // It names what it checks: updates, never "refresh" (omad-8c50i.9).
    compare(button.tooltipText, "Check for updates (c)")
    svc.checking = true
    verify(button.spinning)
    compare(button.tooltipText, "Checking for updates… (c)")
    tryVerify(function() { return button.rotation !== 0 })
    svc.checking = false
    tryCompare(button, "rotation", 0)
    // Hyprland's animations off (Style.reduceMotion): it stands still, its tooltip
    // saying it checks (design doc §5.7, 1n2p.40).
    Style.reduceMotion = true
    try {
      svc.checking = true
      verify(button.spinning)
      compare(button.tooltipText, "Checking for updates… (c)")
      wait(150)
      compare(button.rotation, 0)
    } finally {
      svc.checking = false
      Style.reduceMotion = false
    }
  }

  function test_a_narrow_panel_shows_glyph_tabs_and_names_its_view() {
    var narrow = make({ "svc": svc, "width": 420 })
    view.opened = false
    open(narrow)
    verify(narrow.narrow)
    var tab = child("tab_updates", narrow)
    compare(tab.text, "")
    verify(tab.iconText !== "")
    verify(child("viewTitle", narrow).visible)
    compare(child("viewTitle", narrow).text, "Updates")
    // It opened on Retail, the one client that runs (§2.2); the hero is the same as wide.
    compare(narrow.filter, "retail")
    compare([child("hero", narrow).title, child("hero", narrow).meta, child("hero", narrow).detail], ["omaddons", "", ""])
    verify(!view.narrow, "540 is not narrow")
    verify(!child("viewTitle").visible)
  }

  // ------------------------------------------------------------- inside BarWidget

  function test_the_bar_widget_holds_the_frame_in_its_keyboard_panel() {
    Store.set(svc)
    var bar = barComponent.createObject(testCase, { "settings": { "panelWidth": 640 } })
    made = made.concat([bar])
    tryVerify(function() { return bar.svc === svc })
    var panel = child("panel", bar)
    var inner = child("view", bar)
    compare(panel.contentWidth, 640)
    compare(inner.svc, svc)
    verify(!panel.open)
    bar.open()
    verify(panel.open)
    verify(inner.opened)
    tryVerify(function() { return inner.focusItem.activeFocus })
    keyClick(Qt.Key_Tab)
    compare(json(bar.switched), json([1]))
    keyClick(Qt.Key_Escape)
    verify(!bar.opened)
    // An out-of-range width falls back to the default.
    bar.settings = { "panelWidth": 2000 }
    compare(panel.contentWidth, 600)
  }
}
