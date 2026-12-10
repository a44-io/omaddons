import QtQuick
import QtQuick.Controls
import Quickshell
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "views"
import "ui"
import "Model.js" as Model

// The panel frame (design doc §2.1, F4), top to bottom: the hero (the scope as title,
// its glyph in the state colour, the meta line urgent first, and help, zoom, Check now,
// Undo last and Open AddOns), the scope Dropdown, the tab strip with each view's
// count, the content (the view, or the page on top of the navigation stack, alone in a
// Flickable), and the pinned bottom area outside it (the failure card, progress, a
// partial result's Fix buttons, then the freshness footer with the corner toast on its
// right: the last result and its Undo, a refusal, a key's note, a copy's flash), which
// a long list never scrolls away (UX-02). Over it: the plan sheet every previewed action goes through
// (ui/PlanSheet.qml), the restore chooser and the key reference (`?`). `z` zooms the panel to the
// screen and back; Ctrl+±/0 and Ctrl+wheel scale the text (§5.6); both are kept in
// memory only.
//
// Keyboard first: one dispatcher looks every key up in Model.KEYMAP (design doc §3)
// and maps its action to a service call, the frame, or the current view or page. It
// decides nothing: labels come from Model.js over the CLI's own output, every action is
// a service call, and every CLI string renders as plain text (PlainLabel, or qs.Ui's
// own plain-text labels).
Item {
  id: root

  // The shared service, the bar's colors and font, and whether the panel is open.
  property var svc: null
  property color foreground: Commons.Color.foreground
  property color urgent: Commons.Color.urgent
  property color accent: Commons.Color.accent
  property string fontFamily: Style.font.family
  property bool opened: false

  signal closeRequested()
  // Tab and Shift-Tab: the neighbouring bar panel (Omarchy's, never intercepted).
  signal tabRequested(int direction)

  // Secondary text that reads on every theme, light ones included (§5.1, UX-44).
  readonly property color dim: Model.dimColor(foreground, Commons.Color.popups.background)
  // The same on a failure card's urgent tint, where the plain dim falls below 4.5:1
  // (1n2p.40): the phase card's and the error card's secondary lines.
  readonly property color cardDim: Model.dimColor(foreground, Model.tintedSurface(urgent, Commons.Color.popups.background, 0.10))

  // ---- view state, in memory only (M3-D3)
  property string view: "updates"
  // "" is All; otherwise a target id. View-bound requests carry it as their selection.
  property string filter: ""
  property int cursor: 0
  property bool cursorActive: false
  property double nowMs: Date.now()
  // A refusal from the service ("omaddons is not ready", a template it would not
  // build), until the next action or the end of its hold in the corner toast.
  property string notice: ""
  // Why the last key did nothing here ("Nothing to pin here"), until the next key or
  // the end of its hold in the corner toast.
  property string keyNote: ""
  // The corner toast's passing note (omad-92d5): the newest of a refusal, a key's note
  // and a copy's flash, `{kind, text, marked}`, or null. A new result takes its place.
  property var toastNote: null
  // The key reference (`?`) is open over everything but a dialog.
  property bool helpOpen: false
  // The settings sheet (`,`, 1n2p.31) is open over the views, under a dialog.
  property bool settingsOpen: false
  // Hover moves the cursor only on real pointer motion (design doc §4, 1n2p.15): rows
  // that move under a still pointer (a scroll, a re-read, a key, the panel widened or
  // zoomed and so moved under it, omad-8c50i.93) never take it. It measures against the
  // window, which never moves (out of one yet, against the frame). Rows ask it from
  // their onPositionChanged; the keys and every change of view or page reset it.
  readonly property var pointerGate: gate
  PointerMoveGate {
    id: gate
    referenceItem: root.Window.contentItem || root
  }
  // The views opened once: each is created on its first visit and kept.
  property var visitedViews: []
  // The navigation stack (§2.4): pages pushed on the view, each `{title, component,
  // props, kind}`. The top one is the content; Esc, `h` and the back button pop it.
  // `kind` says what the page shows (Model.SHOWN_READS): addon, error, change, backup,
  // problem or addclient; a page without one shows nothing the service reads again.
  property var pages: []
  // This panel's key in the service's open panels (BarWidget's panelKey).
  property string panelKey: ""
  // What this panel shows, which a change reads again (omad-8c50i.50): its view's
  // reads, its pages' and the restore chooser's, told to the service (reportShown).
  readonly property var shownReads: Model.shownReads(view, pages.map(function(p) { return String(p.kind || "") }),
    chooser.opened ? ["restore"] : [])
  onShownReadsChanged: reportShown()
  // `z`: the panel fills the screen (BarWidget reads it); `uiScale`: the text zoom.
  property bool zoomed: false
  property real uiScale: 1.0

  // The views by name: F5 adds updates and installed, F6 issues and search, F9 backups.
  // A view without one leaves its slot empty; the switcher and the key map are final.
  // A view (and a page) may offer `frame` (the frame's own views have it from creation;
  // another's and a page get it on load), `rowCount`, `rowItem(i)`,
  // `typing`, `focusSearch()`, `escapeFilter()` (true when it took Esc: a filter it cleared)
  // and `handleKey(action, cursor)`, which gets KEYMAP's action names. A list view sets
  // `keepsRow`: its `rows` each have a `key`, and the cursor stays on its row by it when
  // they are read again; `movedKey(key)` is the key of a row that went elsewhere, or "".
  property var viewComponents: ({ "updates": updatesView, "installed": installedView, "errors": errorsView, "issues": issuesView,
    "backups": backupsView, "search": searchView, "history": historyView })
  // Frame-wide view actions a later task registers (backup, dismiss, …): action →
  // function(frame).
  property var keyHandlers: ({
    "dismiss": function(frame) { return frame.dismissErrors() },
    "backup": function(frame) { return frame.backUp() },
    // Take over the folders already on a client (1n2p.32): `adopt --apply`, previewed
    // first, confirmed through the plan sheet.
    "adopt": function(frame, target) { return frame.takeOver(target) }
  })

  // Bumped when a view's loader loads, so `currentView` follows it.
  property int loadTick: 0
  readonly property var currentView: {
    var tick = loadTick
    var loader = viewLoaders.count > 0 ? viewLoaders.itemAt(Model.VIEWS.indexOf(view)) : null
    return loader ? loader.item : null
  }
  readonly property var topPage: pages.length > 0 ? pages[pages.length - 1] : null
  // What the keys act on: the page on top of the stack, else the view.
  readonly property var current: topPage ? pageLoader.item : currentView
  readonly property int rowCount: current && typeof current.rowCount === "number" ? current.rowCount : 0
  // The rows the cursor keeps its place among by key (followCursor): a list view's that
  // asks for it (`keepsRow`), or null.
  readonly property var keptRows: !cardMode && current && current.keepsRow === true ? current.rows : null
  onKeptRowsChanged: followCursor()
  onCursorChanged: noteCursor()
  onCursorActiveChanged: noteCursor()
  // The cursor's row as it was last seen: the view, its rows then, and the row's key ("":
  // none highlighted).
  property var cursorSeen: ({ "view": null, "rows": null, "key": "" })
  // While followCursor moves the cursor: a long list (VirtualList) doesn't scroll to it.
  property bool following: false
  // A text field of the view has the keyboard: the key catcher lets it type.
  readonly property bool typing: !!current && current.typing === true

  readonly property string phase: svc ? String(svc.phase) : "starting"
  // Another contract (omad-widget-plugin-3bcbh.4): read-only, only Retry and Copy command act.
  readonly property bool readOnly: phase === "incompatible"
  readonly property bool canAct: !!svc && svc.canAct === true
  readonly property bool busy: !!svc && !!svc.action
  // Whether the shell's panel can step aside for another window (the kit's `yielding`):
  // BarWidget's to say.
  property bool shellYields: false
  // Browse beside a client's folder box (omad-8c50i.70): a shell that steps aside for the
  // folder chooser, and a chooser that has not failed to open in this session.
  readonly property bool canPick: shellYields && !!svc && typeof svc.pickFolder === "function" && svc.pickFailed !== true
  readonly property var summary: svc ? svc.summary : null
  readonly property var targets: svc && Array.isArray(svc.targets) ? svc.targets : []
  readonly property var machineIssues: svc && Array.isArray(svc.machineIssues) ? svc.machineIssues : []
  readonly property var selectedTarget: Model.targetById(targets, filter)
  // No client on this computer (omad-8c50i.15): the welcome card's state, where Check for
  // updates is dimmed and `c`, `U` and `b` run nothing; the card's own buttons act.
  readonly property bool noClient: Model.noClient(summary, targets, filter)
  readonly property var lastChange: svc ? svc.lastChange : null
  readonly property var undo: Model.undoAction(lastChange)
  // `o`: the scoped client's AddOns, or under All the cursored row's (design doc §2.2).
  readonly property var openArgv: Model.addonsDirArgv(Model.openTarget(targets, filter, cursorRowTarget()))
  readonly property var lastResult: svc ? svc.lastResult : null
  readonly property var resultUndo: Model.resultUndo(lastResult, lastChange)
  // What runs that the player waits on, in words (the activity bar, 1n2p.18): the
  // service's activity at activityNowMs, which ticks every second while one shows.
  property double activityNowMs: Date.now()
  readonly property var serviceActivity: svc ? svc.activity : null
  readonly property var activityView: serviceActivity ? Model.activityView(serviceActivity, targets, activityNowMs) : null
  readonly property bool activityShown: activityView !== null
  // The last result shows until the next activity, for the service's hold (§2.1).
  readonly property bool resultFresh: !!lastResult && !activityShown && !!svc && svc.resultShown !== false
  readonly property var lastError: svc ? svc.lastError : null
  // The failure in its code's words (omad-8c50i.18): a title and a sentence, and the CLI's
  // message only under Details, closed until asked for. A code with no words (a newer
  // CLI's) shows its message as it is.
  readonly property bool errorWorded: !!lastError && typeof lastError.title === "string" && lastError.title !== ""
  property bool errorDetailsOpen: false
  onLastErrorChanged: errorDetailsOpen = false
  // Its own buttons; Try again only when the failure kept a change to run again.
  readonly property var errorButtons: errorWorded && Array.isArray(lastError.buttons)
    ? lastError.buttons.filter(function(b) { return b.name !== "retry" || !!lastError.retry }) : []
  // The settings row the failure card's Settings button names (a GitHub token's failure,
  // omad-8c50i.54), while the card shows: `,` opens the sheet there, as the button does,
  // so the card's way out has a key. "" otherwise.
  readonly property string cardSettingsKey: {
    if (!lastError || cardMode || busy) return ""
    for (var i = 0; i < errorButtons.length; i++) {
      if (errorButtons[i].name === "settings" && errorButtons[i].key) return String(errorButtons[i].key)
    }
    return ""
  }
  // What the corner toast shows (Model.toastView, omad-92d5): a passing note, else the
  // last result while it is held, never a failure the card already states.
  readonly property var toastView: Model.toastView(toastNote, lastResult, !!svc && svc.resultShown !== false,
    activityShown, lastError)
  readonly property var confirm: svc ? svc.confirm : null
  readonly property bool confirming: !!confirm
  // Without a compatible answer there are no views to act in: the card's buttons take
  // the cursor (j/k) and Enter.
  readonly property bool cardMode: phase === "missing" || phase === "unreachable" || phase === "incompatible"
  // The card in words (Model.phaseCard, design doc §6.4, 1n2p.34): the service's, else
  // the phase's own with no facts.
  readonly property var card: !cardMode ? null : (svc && svc.phaseCard ? svc.phaseCard : Model.phaseCard(phase, {}))
  readonly property var cardActions: card ? card.actions : []
  // What a card's Copy said a moment ago ("Copied"), "" otherwise.
  property string cardNote: ""
  // The same, for a partial result's Copy command (omad-8c50i.17).
  property string resultNote: ""
  // An interrupted change `status` reports (Model.interruptedChange), on a live answer.
  readonly property var interrupted: svc && phase === "ok" && svc.interrupted ? svc.interrupted : null
  // A widget setting the panel changes (the keybinding tip copied or put away, a setting
  // in the sheet): the bar copy saves it through Omarchy's shell, so the widget writes
  // no file.
  signal settingRequested(string key, var value)
  // Where a key is looked up in KEYMAP: the card's rows, a page's, or the view's.
  readonly property string keyContext: cardMode ? "card" : (topPage ? "page" : view)
  // Where the keyboard goes: the dialog's own keys while it is open, then the chooser's,
  // then the key reference's, then the settings sheet's (its path box while typing).
  readonly property Item focusItem: confirming ? planSheet.keyItem
    : (chooser.opened ? chooser.keyItem : (helpOpen ? help.keyItem : (settingsOpen ? settingsSheet.focusItem : keyCatcher)))
  // The frame's own shortcuts (Ctrl+Z, PgUp, PgDn) fire only where the catcher would
  // take keys: never under a dialog, the reference, the settings, or a field that is
  // typing. The text zoom works everywhere while the panel is open (design doc §3.2).
  readonly property bool shortcutsOn: opened && !typing && !confirming && !chooser.opened && !helpOpen && !settingsOpen

  // Below 480 px the tabs are glyphs and the content names its view (design doc §2.1).
  readonly property bool narrow: canvas.width < Style.space(480)
  readonly property string heroState: Model.heroState(summary, targets, filter, machineIssues, busy)
  readonly property var tabCounts: Model.viewCounts(targets, filter, svc && Array.isArray(svc.commands) ? svc.commands : [],
    machineIssues)
  readonly property var tabViews: Model.VIEWS.map(function(v, i) {
    var counted = tabCounts[v] || { "count": 0, "urgent": false }
    return { "id": v, "title": Model.VIEW_TITLES[v], "key": String(i + 1), "glyph": Model.VIEW_GLYPHS[v],
      "count": counted.count, "urgent": counted.urgent }
  })

  // What the panel needs to show everything, in screen pixels (the text zoom scales
  // it): the top, the content and the pinned bottom area, or the dialog, chooser or key
  // reference over them.
  readonly property real frameImplicitHeight: top.implicitHeight + contentArea.implicitHeight + bottom.implicitHeight
    + gap * 2
  // The plan sheet asks for its whole plan, the restore chooser for its choices (the bar
  // caps the panel; past that they scroll).
  readonly property real contentImplicitHeight: (confirming || chooser.opened || helpOpen || settingsOpen
    ? Math.max(frameImplicitHeight, confirming ? Math.max(Style.space(220), planSheet.wantedHeight)
      : chooser.opened ? Math.max(Style.space(220), chooser.wantedHeight)
      : helpOpen ? Style.space(560) : Math.max(Style.space(220), settingsSheet.wantedHeight))
    : frameImplicitHeight) * uiScale
  readonly property real gap: Style.space(12)
  // The most height the panel may take (the bar's cap, which BarWidget hands down), and
  // so the most room the content has, in the canvas's units: a long list sizes itself
  // from these, never from the panel's own height, which follows the content
  // (1n2p.38: no binding loop through the panel).
  property real heightCap: Style.space(720)
  readonly property real contentRoom: Math.max(Style.space(160), heightCap / uiScale - top.implicitHeight - bottom.implicitHeight - gap * 2)
  // Where the views start in the content (below the cards and notices above them).
  readonly property real viewTop: content.y

  // For IPC's state() (design doc §2.1): the scope, view, page depth, open sheet and
  // zoom, set on the service while this panel is open; with the settings sheet open, what
  // its last change said in its row (`{key, state, text}`, omad-8c50i.54), else null.
  readonly property var panelState: ({
    "scope": filter, "view": view, "stackDepth": pages.length,
    "sheet": confirming ? "confirm" : (chooser.opened ? "restore" : (helpOpen ? "help" : (settingsOpen ? "settings" : null))),
    "zoomed": zoomed, "textZoom": uiScale,
    "settingsOutcome": settingsOpen && settingsSheet.outcome
      ? { "key": settingsSheet.outcome.key, "state": settingsSheet.outcome.state, "text": settingsSheet.outcome.text } : null
  })

  function alpha(c, a) { return Qt.rgba(c.r, c.g, c.b, a) }

  // ------------------------------------------------------------- state changes

  onOpenedChanged: {
    helpOpen = false
    settingsOpen = false
    // A closing panel lets go of the toast's hold (Service.armResultHold).
    if (!opened && svc && typeof svc.holdResult === "function") svc.holdResult(false)
    if (!opened) return
    nowMs = Date.now()
    // The scope it opens on (§2.2): the one running client, else the scope the panel
    // showed last in this shell session (the service keeps it for every bar's panel;
    // a service without it, this frame's own), else All.
    setFilter(Model.openingScope(targets, svc && "scope" in svc ? svc.scope : filter))
    cursorActive = false
    notice = ""
    keyNote = ""
    toastNote = null
    flick.contentY = 0
    publishState()
    if (!takeRequestedView() && svc) svc.readView(view)
    // The pages it kept while closed included: the open catches up on them.
    reportShown()
  }

  // A client forgotten or renamed since: the scope falls back to All (§2.2). Only on an
  // answer: a status that failed says nothing about which clients exist.
  onTargetsChanged: {
    var kept = Model.keptScope(targets, filter)
    if (summary !== null && kept !== filter) setFilter(kept)
  }

  onConfirmingChanged: {
    // A new preview starts on Cancel: Enter alone never confirms a destructive change.
    planSheet.reset()
    // A sheet is the top layer: the reference gives way to it.
    if (confirming) helpOpen = false
    Qt.callLater(root.focusNow)
  }
  onConfirmChanged: planSheet.reset()
  // A new activity, or news of one, reads the clock at once, not at the next tick.
  onServiceActivityChanged: activityNowMs = Date.now()
  onTypingChanged: if (!typing) Qt.callLater(root.focusNow)
  onHelpOpenChanged: Qt.callLater(root.focusNow)
  onSettingsOpenChanged: Qt.callLater(root.focusNow)
  onPanelStateChanged: publishState()

  function focusNow() {
    if (root.opened && !root.typing) root.focusItem.forceActiveFocus()
  }

  // The open panel tells the service what it shows (IPC's state()); a service without
  // the property (a test's stub) is left alone.
  function publishState() {
    if (opened && svc && "panelState" in svc) svc.panelState = panelState
  }

  // The open panel tells the service which reads it shows, so a change reads them all
  // again (Service.showing, omad-8c50i.50); a service without it (a test's stub) is left
  // alone. A closed panel says nothing: the service drops what it showed.
  function reportShown() {
    if (opened && svc && typeof svc.showing === "function") svc.showing(panelKey, shownReads)
  }

  // The view the service was asked to show (middle click, `show <view>` over IPC).
  function takeRequestedView() {
    if (!svc || Model.VIEWS.indexOf(String(svc.requestedView)) < 0) return false
    var requested = String(svc.requestedView)
    svc.requestedView = ""
    showView(requested)
    return true
  }

  Connections {
    target: root.svc
    ignoreUnknownSignals: true
    function onRequestedViewChanged() { if (root.opened) root.takeRequestedView() }
  }

  // "checked N min ago" stays true while the panel sits open.
  Timer {
    interval: 30000
    repeat: true
    running: root.opened
    onTriggered: root.nowMs = Date.now()
  }

  // The activity bar's elapsed time and its "still working" line follow the clock.
  Timer {
    objectName: "activityClock"
    interval: 1000
    repeat: true
    triggeredOnStart: true
    running: root.opened && !!root.svc && !!root.svc.activity
    onTriggered: root.activityNowMs = Date.now()
  }

  // A view (a tab): the stack is cleared, and the view is created on its first visit
  // and kept (the one it leaves too, which may be the one the panel opened on).
  // A failure's Search for it (omad-z5il): Search, with `text` in its box and searched;
  // the failure is answered, so its card goes.
  function searchFor(text) {
    var query = String(text || "")
    if (query === "" || !svc) return false
    if (typeof svc.dismissError === "function") svc.dismissError()
    showView("search")
    return !!current && typeof current.searchFor === "function" && current.searchFor(query)
  }

  function showView(name) {
    pointerGate.reset()
    var visited = visitedViews.slice()
    for (var v of [view, name]) if (visited.indexOf(v) < 0) visited.push(v)
    visitedViews = visited
    view = name
    pages = []
    keyNote = ""
    cursor = 0
    flick.contentY = 0
    if (svc) svc.readView(name)
  }

  // The scope, which the service remembers for the next panel that opens (in memory
  // only, M3-D3: it survives closing the panel, not a shell restart).
  function setFilter(id) {
    filter = String(id || "")
    cursor = 0
    if (svc && "scope" in svc) svc.scope = filter
  }

  // The client of the row under the cursor, "" when no row is: what a single-client
  // action (`o`) acts on under All, so it never guesses (§2.2).
  function cursorRowTarget() {
    if (!cursorActive || !current || !current.rows || typeof current.rows.length !== "number") return ""
    var row = cursor >= 0 && cursor < current.rows.length ? current.rows[cursor] : null
    return row && typeof row.target === "string" ? row.target : ""
  }

  // ------------------------------------------------------------- the navigation stack

  // A page on top of the view (or of the page before it): `{title, component, props,
  // kind}`, its kind what it shows (Model.SHOWN_READS).
  // The page remembers where the cursor and the scroll stood beneath it, so back returns
  // to the same row (design doc §2.4).
  function push(page) {
    if (!page || !page.component) return false
    pointerGate.reset()
    var entry = Object.assign({}, page, { "under": { "cursor": cursor, "active": cursorActive, "y": flick.contentY,
      "key": cursorSeen.view === current ? cursorSeen.key : "" } })
    pages = pages.concat([entry])
    cursor = 0
    cursorActive = false
    flick.contentY = 0
    // A page has no field of its own: the keys leave a search box a click opened the page
    // from, so `w` or `y` acts on the page instead of typing into the box beneath it.
    leaveField()
    return true
  }

  // A page over a page of the same kind (an addon page over another, through a
  // dependency, and back again) keeps the loader's item, which gets the new top page's
  // props; a page of another kind is made again by the loader, which hands it its own.
  onTopPageChanged: applyPageProps()
  function applyPageProps() {
    var item = pageLoader.item
    if (!item || !topPage || topPage.component !== pageLoader.loadedFor) return
    var props = topPage.props || {}
    for (var key in props) if (key in item) item[key] = props[key]
  }

  // An addon's page (1n2p.23, design doc §2.4), from any list or another page: `name`
  // as the row names it, and its `ref` when the row knows one.
  // Never an addon's page over itself (omad-8c50i.91): asked for the addon on top, nothing
  // happens (the ask is answered, so no other key handler takes it); for one lower in the
  // stack, back goes to it, so the trail never repeats a name. A page is that addon by its
  // name, and by its ref when both know one.
  function openAddon(name, ref) {
    if (!name) return false
    var asked = String(name)
    var askedRef = String(ref || "")
    for (var at = pages.length - 1; at >= 0; at--) {
      var props = pages[at].kind === "addon" && pages[at].props ? pages[at].props : null
      if (!props || props.name !== asked || (askedRef !== "" && props.ref !== "" && props.ref !== askedRef)) continue
      while (pages.length > at + 1) pop()
      return true
    }
    return push({ "title": asked, "component": addonPageComponent, "kind": "addon",
      "props": { "name": asked, "ref": askedRef, "link": "" } })
  }

  // A change's page (1n2p.30, design doc §2.4): Enter on a History row, by the run's key
  // (the page reads it from History's data, so a doorbell's re-read keeps it current).
  function openChange(key, title) {
    if (!key) return false
    return push({ "title": String(title || Model.VIEW_TITLES.history), "component": changePageComponent, "kind": "change",
      "props": { "changeKey": String(key) } })
  }

  // A backup's page (1n2p.29, design doc §2.4): Enter on a Backups row, by its client and
  // id (the page reads it from Backups' data, so a doorbell's re-read keeps it current).
  function openBackup(target, id, title) {
    if (!target || !id) return false
    return push({ "title": String(title || Model.VIEW_TITLES.backups), "component": backupPageComponent, "kind": "backup",
      "props": { "target": String(target), "backupId": String(id) } })
  }

  // The page of a ref or link pasted into Search (1n2p.25): read by that text, which
  // names nothing else; the read's answer names the addon (Model.addonPage).
  function openLink(text) {
    if (!text) return false
    return push({ "title": Model.copy("search.link.page"), "component": addonPageComponent, "kind": "addon",
      "props": { "name": "", "ref": "", "link": String(text) } })
  }

  // Back one page, to where the cursor stood beneath it; false when no page is open.
  function pop() {
    if (pages.length === 0) return false
    pointerGate.reset()
    var under = pages[pages.length - 1].under || { "cursor": 0, "active": false, "y": 0 }
    pages = pages.slice(0, -1)
    // The row's own place now: the list may have been read again under the page.
    var at = keptRows ? rowWithKey(keptRows, under.key || "") : -1
    cursor = at >= 0 ? at : keptRows && keptRows.length > 0 ? Math.min(under.cursor, keptRows.length - 1) : under.cursor
    cursorActive = under.active
    flick.contentY = under.y
    return true
  }

  // Where back goes (§2.4): the view's title under one page, else the trail of the
  // pages beneath ("Updates › DBM").
  function backText() {
    if (pages.length === 0) return ""
    var trail = [String(Model.VIEW_TITLES[view] || "")]
    for (var i = 0; i < pages.length - 1; i++) trail.push(String(pages[i].title || ""))
    return pages.length === 1 ? trail[0] : trail.join(" › ")
  }

  // Esc where the catcher has the keys (a dialog, a chooser and the reference take
  // their own): back one layer (§2.4), a page, then a filter the view clears, then the
  // panel closes.
  function backOut() {
    keyNote = ""
    if (pop()) return true
    if (current && typeof current.escapeFilter === "function" && current.escapeFilter() === true) return true
    closeRequested()
    return true
  }

  // For a control that opened a window of its own (the editor, the browser, the file
  // manager): the panel would cover it and take its first click (omad-8c50i.45). The
  // page stack is kept, so the panel reopens where it was.
  function closePanel() {
    closeRequested()
  }

  // ------------------------------------------------------------- the key map

  // One function per PanelKeyCatcher signal. The catcher moves the cursor (j/k) and
  // steps views (h/l) itself; Enter, Space, x and every typed key go through act, which
  // looks them up in Model.KEYMAP.
  function move(dx, dy) {
    keyNote = ""
    if (dx !== 0) {
      // On a page, h goes back and l does nothing (§3.2).
      if (topPage) {
        if (dx < 0) pop()
        return
      }
      showView(Model.stepView(view, dx))
      return
    }
    // With no row highlighted (a fresh view or page), the first j or k highlights the
    // first row, as the filter boxes do (omad-88pf); after that it moves by one.
    moveCursor(cursorActive ? cursor + dy : 0)
  }

  // The cursor to row `to` (the card's button in a problem card), kept in range.
  function moveCursor(to) {
    // The keys moved it: rows that scroll under a still pointer don't take it back.
    pointerGate.reset()
    var count = cardMode ? cardActions.length : rowCount
    cursorActive = true
    cursor = count > 0 ? Math.max(0, Math.min(count - 1, to)) : 0
    ensureCursorVisible()
  }

  // The row `key` among `rows`, or -1.
  function rowWithKey(rows, key) {
    for (var i = 0; key !== "" && i < rows.length; i++) if (rows[i].key === key) return i
    return -1
  }

  // The highlighted row's key remembered, as the player or the pointer moved the cursor
  // to it. Never while the view has rows followCursor has not seen yet: the cursor's
  // place is still the one in the rows before them.
  function noteCursor() {
    var rows = cursorSeen.rows
    if (!rows || !current || cursorSeen.view !== current || current.rows !== rows) return
    cursorSeen = { "view": current, "rows": rows,
      "key": cursorActive && cursor >= 0 && cursor < rows.length ? String(rows[cursor].key) : "" }
  }

  // The view's rows were read again (omad-yyrsd): the cursor stays on the row it
  // highlighted, by its key, so a row that slid into its place is never acted on instead.
  // When that row is gone the cursor keeps its place in the list, on the row that took
  // it; a list read as empty for a moment changes nothing. The list is not scrolled: the
  // player may be reading elsewhere in it.
  function followCursor() {
    var seen = cursorSeen
    var same = !!current && seen.view === current
    var rows = keptRows
    if (same && rows && rows.length === 0) {
      cursorSeen = { "view": current, "rows": rows, "key": seen.key }
      return
    }
    cursorSeen = { "view": current, "rows": rows, "key": "" }
    if (!rows) return
    if (same && cursorActive) {
      var at = rowWithKey(rows, seen.key)
      // Gone, or listed elsewhere now (an addon taken over): the view knows.
      if (at < 0 && typeof current.movedKey === "function") at = rowWithKey(rows, current.movedKey(seen.key))
      following = true
      cursor = at >= 0 ? at : Math.max(0, Math.min(rows.length - 1, cursor))
      following = false
    }
    noteCursor()
  }

  // `change` run on what the view lists (its filter or its order): the cursor stays on
  // the same row, by its key; off the list, at its first, when that row is gone.
  function relist(change) {
    var key = cursorSeen.view === current ? cursorSeen.key : ""
    change()
    var at = rowWithKey(keptRows || [], key)
    cursor = Math.max(0, at)
    if (at < 0) cursorActive = false
    else if (current.scrollsItself === true) ensureCursorVisible()
  }

  // How many rows a page key moves: as many of the cursor's row as the content shows.
  function pageRows() {
    var item = current && typeof current.rowItem === "function" ? current.rowItem(cursor) : null
    var rowHeight = item && item.height > 0 ? item.height : Style.space(32)
    return Math.max(1, Math.floor(flick.height / rowHeight) - 1)
  }

  // Enter and Space: the card's button, or the row's primary action (the view's).
  function activate() {
    return act("Enter")
  }

  function deleteKey() {
    return act("x")
  }

  function textKey(text) {
    return act(text)
  }

  // The text zoom: one step bigger (1) or smaller (-1), or back to normal (0), between
  // 0.6 and 2 (§5.6).
  function bumpUiScale(step) {
    uiScale = step === 0 ? 1.0 : Math.max(0.6, Math.min(2.0, Math.round((uiScale + step * 0.1) * 10) / 10))
  }

  // The key `name` (Model.keyName's) where the panel stands: its KEYMAP action run, its
  // note shown when it acts only in other views, or nothing.
  function act(name) {
    var key = Model.panelKey(name, keyContext)
    keyNote = ""
    if (!key) return false
    if (key.action === null) {
      keyNote = String(key.note || "")
      return true
    }
    var action = key.action
    if (action === "view") {
      showView(key.view)
      return true
    }
    if (action === "help") {
      helpOpen = true
      return true
    }
    // From a GitHub token's failure card, on its token row, as the card's button opens it.
    if (action === "settings") return openSettings(cardSettingsKey)
    if (action === "zoom") {
      zoomed = !zoomed
      return true
    }
    if (action === "text_zoom") {
      bumpUiScale(key.step)
      return true
    }
    if (action === "press") return runCard(cardActions[Math.min(cursor, cardActions.length - 1)])
    if (action === "client") {
      setFilter(Model.stepFilter(targets, filter, key.step))
      return true
    }
    if (action === "search") {
      showView("search")
      if (current && typeof current.focusSearch === "function") current.focusSearch()
      return true
    }
    if (action === "edge") {
      moveCursor(key.step < 0 ? 0 : rowCount - 1)
      return true
    }
    if (action === "page") {
      moveCursor(cursor + key.step * pageRows())
      return true
    }
    // Every other action waits for a compatible answer (M3-D42).
    if (cardMode || !canAct) return false
    if (action === "update_all") return updateAll()
    if (action === "check") return checkNow()
    // History and a change's page undo their own change (design doc §3.2: "History: the
    // cursored change"); every other view, the last change.
    if (action === "undo") {
      if (current && typeof current.handleKey === "function" && current.handleKey("undo", cursor) === true) return true
      return undoLast()
    }
    if (action === "open") return openAddOns()
    return routeKey(action)
  }

  // An action the current view (or page) or a later task implements; an unregistered
  // one does nothing (no key exists before its action does).
  function routeKey(name) {
    if (current && typeof current.handleKey === "function" && current.handleKey(name, cursor) === true) return true
    var handler = keyHandlers[name]
    if (typeof handler !== "function") return false
    handler(root)
    return true
  }

  // The plan sheet's keys (it has the keyboard while open), as KEYMAP's sheet rows say:
  // the sheet's own. A held key that started before the preview appeared reaches it only
  // as auto-repeat, which never confirms: the verb needs a fresh press (M3-D46). Every
  // other key is the sheet's too: nothing behind it acts.
  function confirmKey(key, text, autoRepeat, modifiers) {
    return confirming ? planSheet.handleKey(key, text, autoRepeat, modifiers) : false
  }

  // ------------------------------------------------------------- actions

  function report(refusal) {
    notice = refusal ? String(refusal) : ""
    return refusal === ""
  }

  // ------------------------------------------------------------- the corner toast

  // A refusal and a key's note show in the corner toast (omad-92d5) for NOTE_HOLD_MS and
  // are cleared when it ends, so the same words said again show again; cleared sooner
  // (the next action, the next key), they leave it.
  onNoticeChanged: noteChanged("notice", notice, true)
  onKeyNoteChanged: noteChanged("key", keyNote, false)
  // A new result takes the note's place: the newest message shows.
  onLastResultChanged: if (lastResult && toastNote) dropNote()

  function noteChanged(kind, text, marked) {
    if (text !== "") showNote({ "kind": kind, "text": text, "marked": marked }, Model.NOTE_HOLD_MS)
    else if (toastNote && toastNote.kind === kind) dropNote()
  }

  // A copy's flash in the corner toast (UX-36): what went on the clipboard, for
  // FLASH_HOLD_MS; or, with the alert glyph and for a note's hold, that nothing did.
  function flash(text, ok) {
    if (typeof text !== "string" || text === "") return false
    showNote({ "kind": "copy", "text": text, "marked": ok !== true }, ok === true ? Model.FLASH_HOLD_MS : Model.NOTE_HOLD_MS)
    return true
  }

  function showNote(note, holdMs) {
    toastNote = note
    noteTimer.interval = holdMs
    if (toast.hovered) noteTimer.stop()
    else noteTimer.restart()
  }

  function dropNote() {
    noteTimer.stop()
    var kind = toastNote ? toastNote.kind : ""
    toastNote = null
    if (kind === "notice") notice = ""
    if (kind === "key") keyNote = ""
  }

  // The pointer over the toast holds what it shows: the note's timer here, the result's
  // in the service (Service.holdResult).
  function toastHovered(held) {
    if (toastNote) {
      if (held) noteTimer.stop()
      else noteTimer.restart()
    }
    if (svc && typeof svc.holdResult === "function") svc.holdResult(held)
  }

  function updateAll() {
    if (busy || noClient) return false
    var request = Model.updateRequest(filter, Model.updateRows(svc.lists, filter, targets), targets)
    return report(svc.run(request.template, request.slots, request.label, request.shown))
  }

  // A check the full network lane could not take says so, never only on the console
  // (UX-42).
  function checkNow() {
    if (noClient) return false
    if (svc.check() === false) laneFull()
    return true
  }

  // The same words for a view's own read the lane could not take (a search, an addon
  // page, its releases, a row's release notes: omad-xyip6.19). The view calls this when
  // the service answers false, and says beside what it asked that it is not on its way.
  function laneFull() {
    notice = Model.copy("activity.lane_full")
  }

  // The last change's undo; when the cached status cannot tell which change is last
  // (never a guessed run, M3-D37), History, where each change has its own undo.
  function undoLast() {
    if (undo.history === true) {
      showView("history")
      return true
    }
    if (busy || !undo.argv) return false
    return report(svc.runCliArgv(undo.argv, undo.label))
  }

  function openAddOns() {
    if (!openArgv) {
      // Under All with no row under the cursor: say how to choose one, never guess. With
      // no client on this computer there is none to choose (omad-8c50i.15).
      if (!filter && !noClient) keyNote = Model.copy("client.choose")
      return false
    }
    Quickshell.execDetached(Model.addonsDirArgv(Model.openTarget(targets, filter, cursorRowTarget())))
    closePanel()
    return true
  }

  // `done` hears how the change ended (Service.runCliArgv, omad-8c50i.54).
  function runCli(command, label, done) {
    if (busy || !command || !command.argv) return false
    return report(svc.runCliArgv(command.argv, label, done))
  }

  // A command the panel has its own way to (Model.panelWay): Check now, a refresh, the
  // take-over flow, or the view that shows it (reading its data again), scoped to the
  // client it is for, or to every client. The Issues view's fixes and a failure card's go
  // this way.
  function goTo(where) {
    if (!svc || !where) return false
    if (where.kind === "check") return checkNow()
    if (where.kind === "refresh") return svc.refresh()
    // Taking over folders is the first-run flow's, once it registers (as Addons' Take over).
    if (where.kind === "adopt" && typeof keyHandlers["adopt"] === "function") {
      if (canAct && !busy) keyHandlers["adopt"](root, where.target)
      return true
    }
    // An addon's page (omad-8c50i.71), which says what each client can take: a ref read as
    // a pasted source's page reads it, or an installed addon by its name. The view under
    // it keeps its client.
    if (where.kind === "page") {
      var ref = String(where.ref || "")
      return /^[a-z]+:\S/.test(ref) ? openLink(ref) : openAddon(ref, "")
    }
    // The fix's own scope: its client, or every client for a fix that names none ("Show
    // the backups" is never one client's).
    setFilter(where.target || "")
    showView(where.view)
    if (where.view === "errors" || where.view === "backups") svc.readAgain(where.view)
    return true
  }

  // A failure card's or a partial result's fix (omad-8c50i.63): a read the panel has a
  // place for goes there, and the card goes with it, since the view answers what the
  // card asked; any other fix runs.
  function runFix(fix, label) {
    if (fix && fix.go) {
      var went = goTo(fix.go)
      if (went !== false) svc.dismissError()
      return went
    }
    return runCli(fix, label)
  }

  // `d` (and the Issues view's Dismiss): the filtered client's new errors, or each
  // client's, bound to the errors read the panel shows.
  function dismissErrors() {
    if (busy || !svc) return false
    return report(svc.dismissErrors(Model.dismissPlan(svc.errors, filter)))
  }

  // `b` (and the Backups view's button): the filtered client, or every client. Where no
  // client was ever started there is nothing to back up: it says so and runs nothing
  // (Model.backupNothing, omad-8c50i.40).
  function backUp() {
    if (busy || !svc || noClient) return false
    var nothing = Model.backupNothing(filter, targets)
    if (nothing !== "") return report(nothing)
    var request = Model.backupRequest(filter, targets)
    return report(svc.run(request.template, request.slots, request.label))
  }

  // `r` on an addon row, or Enter on a backup: the restore chooser
  // (`{target, addon}` or `{target, backup}`).
  function openChooser(spec) {
    if (!canAct || busy || !spec || !spec.target) return false
    chooser.open(spec)
    return true
  }

  // `r` on an addon's row or line, an Errors row or its page (omad-8c50i.74), with its
  // Model.restoreOffer `offer`: the restore chooser on `addon` (by folder where `offer`
  // says), or, where it has nothing to run, why in the corner toast, as a key with
  // nothing to act on says (design doc §3.3).
  function restoreFrom(target, addon, offer) {
    if (offer && offer.offered === false) {
      keyNote = String(offer.why || "")
      return false
    }
    return openChooser({ "target": target, "addon": addon, "folder": !!offer && offer.folder === true })
  }

  function chooserClosed() {
    Qt.callLater(root.focusNow)
  }

  // A card's action: Retry asks again, and the two copies put the card's command (to
  // install or upgrade omaddons, or update the panel) or its details on the clipboard,
  // never run.
  function runCard(action) {
    if (!svc) return false
    if (action === "retry") svc.refresh()
    else if (action === "copy_command" || action === "copy_details") {
      var text = !card ? "" : action === "copy_command" ? card.command : card.details
      return svc.copyCommand(text, function(ok) { root.cardCopied(ok) })
    } else return false
    return true
  }

  // The card notes' copy flash, once wl-copy answered: copied, or that it did not take
  // the text (UX-36).
  function cardCopied(ok) {
    cardNote = Model.copyFlash(ok, Model.copy("card.copied"))
    cardNoteTimer.restart()
  }

  // Copy command under a failure card (`where` "card") or a partial result ("result"):
  // the first fix's command line, as the CLI wrote it, and the flash of what happened
  // beside the button (omad-8c50i.17).
  function copyFixCommand(fixes, where) {
    if (!svc || !Array.isArray(fixes) || fixes.length === 0) return false
    var text = String(fixes[0].command || "")
    if (text === "") return false
    return svc.copyCommand(text, function(ok) {
      if (where === "result") {
        root.resultNote = Model.copyFlash(ok, Model.copy("card.copied"))
        cardNoteTimer.restart()
      } else {
        root.cardCopied(ok)
      }
    })
  }

  // A client's take-over (1n2p.32): the folders already there brought under management
  // as they are. `adopt --apply -t <client>` runs as its preview, and the plan sheet
  // lists what it would adopt before anything is recorded. With no client, every
  // client's at once (omad-take-over-follow-ups-hh9z7.1): `adopt --apply`, one sheet for
  // them all, as a bare `adopt` from `status` folds them.
  function takeOver(target) {
    if (!svc || !canAct || busy || typeof target !== "string") return false
    if (target === "") return report(svc.run("adopt_all", {}, Model.copy("installed.take_over.label.all")))
    var client = Model.sheetClient(targets, target, "")
    return report(svc.run("adopt_target", { "target": target }, Model.copy("installed.take_over.label", { "client": client })))
  }

  // See what can be taken over (omad-8c50i.39): the Issues view in the same scope, its
  // cursor on the first take-over suggestion, in view; the other clients' follow it.
  function seeTakeOver() {
    showView("issues")
    var rows = currentView && Array.isArray(currentView.rows) ? currentView.rows : []
    for (var i = 0; i < rows.length; i++) {
      if (rows[i].go && rows[i].go.kind === "adopt") {
        moveCursor(rows[i].index)
        // Its row is laid out once the view is: then scrolled into view.
        Qt.callLater(ensureCursorVisible)
        break
      }
    }
    return true
  }

  // Not now on the take-over sentence: `takeOverHint` Off for good, which the bar copy
  // saves through Omarchy's shell, and gone at once (the session's own put-off). Issues
  // keeps every take-over.
  function putAwayTakeOver() {
    settingRequested("takeOverHint", Model.SWITCH_OFF)
    if (svc && "takeOverPutAway" in svc) svc.takeOverPutAway = true
    return true
  }

  // A failure card's own button (omad-8c50i.18, Model.errorWords): Try again runs the
  // failed change again from its preview, Rescan clients scans, Add a GitHub token and
  // Open Settings open the settings sheet on the row its `key` names (omad-8c50i.54).
  function errorAction(name, key) {
    if (!svc) return false
    if (name === "retry") return typeof svc.retryFailure === "function" && report(svc.retryFailure())
    // The scan answers the card's question: it goes, and the views show what was found.
    if (name === "rescan") {
      if (typeof svc.rescan !== "function" || !svc.rescan()) return false
      if (typeof svc.dismissError === "function") svc.dismissError()
      return true
    }
    if (name === "settings") return openSettings(key || "")
    return false
  }

  // The settings sheet, opened with its cursor on the row `key` names and that row in
  // view, once its rows are laid out (omad-8c50i.54); at its top when no row has it yet
  // (no status has named GitHub's state). With no key it opens where its cursor was, as
  // `,` opens it.
  function openSettings(key) {
    settingsOpen = true
    if (key) Qt.callLater(function() { if (root.settingsOpen) settingsSheet.focusKey(key) })
    return true
  }

  // The failure card's Copy details.
  function copyErrorDetails() {
    if (!svc || !lastError) return false
    return svc.copyCommand(String(lastError.details || ""), function(ok) { root.cardCopied(ok) })
  }

  // The interrupted change's notice: its problem's page in Issues, whose repair previews
  // first (the widget never finishes a change by itself, 1n2p.34).
  function showInterrupted() {
    if (!interrupted) return false
    if (interrupted.target !== "") setFilter(interrupted.target)
    showView("issues")
    return true
  }

  // The welcome card's page (1n2p.32).
  Component {
    id: addClientComponent
    AddClientPage {}
  }

  Timer {
    id: cardNoteTimer
    interval: 3000
    onTriggered: {
      root.cardNote = ""
      root.resultNote = ""
    }
  }

  // The corner toast's note leaves when its hold ends (showNote sets the interval).
  Timer {
    id: noteTimer
    interval: Model.NOTE_HOLD_MS
    onTriggered: root.dropNote()
  }

  // A view state's action (Model.viewState, design doc §7): Check now checks, Search opens
  // Search, Back up now backs up; Try again, Read again and Refresh read the view's data
  // again (a search asks again for its query).
  function stateAction(name) {
    if (!svc) return false
    if (name === "check") return checkNow()
    if (name === "search") {
      showView("search")
      return true
    }
    if (name === "backup") return backUp()
    // Updates and Addons with nothing managed (omad-8c50i.39): the addons already there.
    if (name === "see_take_over") return seeTakeOver()
    if (name === "not_now") return putAwayTakeOver()
    // A missing client's card (§2.2): scan for the clients again, or forget this one
    // through the plain `targets rm` its own problem offers (the forget plan sheet).
    if (name === "rescan") return typeof svc.rescan === "function" && !!svc.rescan()
    // The welcome card's Add a client folder (1n2p.32): a page with a path box.
    if (name === "add") return push({ "title": Model.copy("addclient.title"), "component": addClientComponent, "kind": "addclient", "props": {} })
    if (name === "forget") {
      var forget = Model.forgetAction(selectedTarget)
      return !!forget && runCli(forget, Model.copy("activity.label.forget", { "client": Model.heroTitle(targets, filter) }))
    }
    if (name !== "retry" && name !== "read_errors" && name !== "refresh_backups") return false
    if (view === "search") return !!currentView && typeof currentView.searchAgain === "function" && currentView.searchAgain()
    return typeof svc.readAgain === "function" && svc.readAgain(view) !== false
  }

  function confirmYes() {
    if (svc) report(svc.confirmYes())
  }

  function confirmNo() {
    if (svc) svc.confirmNo()
  }

  // Keeps the cursor's row (or card button) inside the scrolled area: the key catcher
  // consumes j/k, so the Flickable never scrolls by itself (F0).
  function ensureCursorVisible() {
    // A long list scrolls itself (VirtualList, 1n2p.38): a row it has not built has no
    // item to map, so it positions the cursor's row itself.
    if (!cardMode && current && current.scrollsItself === true && typeof current.positionCursor === "function") {
      current.positionCursor()
      return
    }
    var item = null
    if (cardMode) item = cardButtons.itemAt(cursor)
    else if (current && typeof current.rowItem === "function") item = current.rowItem(cursor)
    showItem(item)
  }

  // Scrolls the content the least that shows `item` whole: the cursor's row, or what a
  // key just opened on a page (an addon page's Versions, 1n2p.24).
  function showItem(item) {
    if (!item) return
    var y = item.mapToItem(flick.contentItem, 0, 0).y
    var margin = Style.space(8)
    if (y < flick.contentY + margin)
      flick.contentY = Math.max(0, y - margin)
    else if (y + item.height > flick.contentY + flick.height - margin)
      flick.contentY = Math.min(Math.max(0, flick.contentHeight - flick.height), y + item.height - flick.height + margin)
  }

  // Lays the content out now rather than before the next frame, so a page that just grew
  // can bring what it added into view at once (its own column laid out first).
  function layoutContent() {
    contentArea.forceLayout()
  }

  // The service's (or a view's) text field gives the keyboard back.
  function leaveField() {
    keyCatcher.forceActiveFocus()
  }

  // ------------------------------------------------------------- the panel

  // The text zoom (§5.6): the frame draws on a logical canvas shrunk by `uiScale`, and
  // the transform grows it back, so every child lays out as at 1.0 and pointer input is
  // mapped through it (omabeads' zoom).
  Item {
    id: canvas
    objectName: "canvas"
    width: root.width / root.uiScale
    height: root.height / root.uiScale
    transform: Scale { xScale: root.uiScale; yScale: root.uiScale }

    PanelKeyCatcher {
      id: keyCatcher
      objectName: "keyCatcher"
      anchors.fill: parent
      blocked: root.typing || root.confirming || chooser.opened || root.helpOpen

      onMoveRequested: function(dx, dy) { root.move(dx, dy) }
      // Enter emits returnRequested then activateRequested (F0): only the latter acts.
      onActivateRequested: root.activate()
      onDeleteRequested: root.deleteKey()
      onCloseRequested: root.backOut()
      onTabRequested: function(direction) { root.tabRequested(direction) }
      onTextKey: function(text) { root.textKey(text) }

      // ---------- Top: the hero, the scope, the tabs ----------
      Column {
        id: top
        objectName: "top"
        width: parent.width
        spacing: root.gap

        // The hero is the panel's name on every screen, with no line under it and no
        // detail (owner's call, omad-224l): the scope is the Dropdown's, each count its
        // tab's, who runs the footer's, and a stale answer is the read-only card's. Its
        // glyph still turns urgent or busy.
        PanelHero {
          id: hero
          objectName: "hero"
          width: parent.width
          title: Model.copy("panel.title")
          foreground: root.foreground
          fontFamily: root.fontFamily

          iconComponent: Component {
            Text {
              objectName: "heroGlyph"
              textFormat: Text.PlainText
              // U+F0297 nf-md-gamepad_variant, as on the bar, in the state's colour.
              text: String.fromCodePoint(0xF0297)
              color: root.heroState === "urgent" ? root.urgent : (root.heroState === "busy" ? root.accent : root.dim)
              font.family: root.fontFamily
              font.pixelSize: Style.font.display
            }
          }

          trailingControl: Component {
            Row {
              spacing: Style.spacing.sm

              PanelActionButton {
                objectName: "helpButton"
                // U+F0625 nf-md-help_circle_outline.
                iconText: String.fromCodePoint(0xF0625)
                tooltipText: Model.withKey("Keys", "help")
                // An icon button is named by its tooltip, key included (1n2p.40).
                Accessible.role: Accessible.Button
                Accessible.name: tooltipText
                foreground: root.foreground
                fontFamily: root.fontFamily
                onClicked: root.helpOpen = true
              }

              PanelActionButton {
                objectName: "zoomButton"
                // U+F0293 / U+F0294 nf-md-fullscreen / fullscreen_exit.
                iconText: String.fromCodePoint(root.zoomed ? 0xF0294 : 0xF0293)
                tooltipText: Model.withKey(root.zoomed ? "Back to panel size" : "Fill the screen", "zoom")
                Accessible.role: Accessible.Button
                Accessible.name: tooltipText
                foreground: root.foreground
                fontFamily: root.fontFamily
                onClicked: root.zoomed = !root.zoomed
              }

              PanelActionButton {
                id: checkButton
                objectName: "checkButton"
                // U+F04E6 nf-md-sync: it spins while a check runs (UX-01).
                iconText: String.fromCodePoint(0xF04E6)
                // It names what it checks: updates, never "refresh" (omad-8c50i.9).
                tooltipText: Model.withKey(Model.copy(spinning ? "check.running" : "check.action"), "check")
                Accessible.role: Accessible.Button
                Accessible.name: tooltipText
                readonly property bool spinning: !!root.svc && root.svc.checking === true
                enabled: root.canAct && !root.noClient
                opacity: enabled ? 1.0 : 0.4
                foreground: root.foreground
                fontFamily: root.fontFamily
                onClicked: root.checkNow()

                // Static under reduced motion (Style.reduceMotion: Hyprland's
                // animations off), the tooltip saying "Checking…" (§5.7, 1n2p.40).
                RotationAnimation on rotation {
                  running: checkButton.spinning && Style.duration(1000) > 0
                  from: 0
                  to: 360
                  duration: 1000
                  loops: Animation.Infinite
                  onRunningChanged: if (!running) checkButton.rotation = 0
                }
              }

              PanelActionButton {
                objectName: "undoButton"
                // U+F054C nf-md-undo.
                iconText: String.fromCodePoint(0xF054C)
                tooltipText: Model.withKey(root.undo.label, "undo")
                Accessible.role: Accessible.Button
                Accessible.name: tooltipText
                enabled: root.canAct && (root.undo.history === true || (!root.busy && root.undo.argv !== null))
                opacity: enabled ? 1.0 : 0.4
                foreground: root.foreground
                fontFamily: root.fontFamily
                onClicked: root.undoLast()
              }

              // Kept here until the rows carry their own actions (.15); `o` opens it.
              PanelActionButton {
                objectName: "openButton"
                // U+F0770 nf-md-folder_open.
                iconText: String.fromCodePoint(0xF0770)
                tooltipText: Model.withKey("Open AddOns", "open")
                Accessible.role: Accessible.Button
                Accessible.name: tooltipText
                enabled: root.canAct && root.openArgv !== null
                opacity: enabled ? 1.0 : 0.4
                foreground: root.foreground
                fontFamily: root.fontFamily
                onClicked: root.openAddOns()
              }

              // The settings sheet (1n2p.31), last as the design doc's hero has it.
              PanelActionButton {
                objectName: "settingsButton"
                // U+F0493 nf-md-cog (design doc §5.4).
                iconText: String.fromCodePoint(0xF0493)
                tooltipText: Model.withKey("Settings", "settings")
                Accessible.role: Accessible.Button
                Accessible.name: tooltipText
                foreground: root.foreground
                fontFamily: root.fontFamily
                onClicked: root.settingsOpen = true
              }
            }
          }
        }

        // ---------- The scope: All clients, or one (t/T) ----------
        Dropdown {
          id: scope
          objectName: "scope"
          // With no compatible answer, neither the scope nor the tabs show (§2.1).
          visible: !root.cardMode && root.targets.length > 0
          width: parent.width
          showLabel: false
          label: Model.copy("panel.scope.label")
          value: root.filter
          // The open list says each client's counts and whether it runs, which help choose;
          // closed, it names the scope only, its counts being the hero's and the tabs'
          // (omad-sj3y: each number once). The kit's trigger text calls currentLabel().
          options: Model.scopeOptions(root.targets)
          function currentLabel() { return Model.heroTitle(root.targets, root.filter) }
          // Its label and the scope it shows, which a screen reader announces as one.
          Accessible.role: Accessible.ComboBox
          Accessible.name: label + ": " + currentLabel()
          foreground: root.foreground
          fontFamily: root.fontFamily
          onChanged: function(value) { root.setFilter(value) }
        }

        // ---------- The tabs (h/l, the digits) ----------
        TabStrip {
          id: switcher
          objectName: "switcher"
          visible: !root.cardMode
          width: parent.width
          narrow: root.narrow
          value: root.view
          views: root.tabViews
          foreground: root.foreground
          fontFamily: root.fontFamily
          onChanged: function(value) { root.showView(value) }
        }
      }

      // ---------- The content: the view or the page on top, alone in a Flickable ----------
      Flickable {
        id: flick
        objectName: "contentFlick"
        anchors.top: top.bottom
        anchors.topMargin: root.gap
        anchors.bottom: bottom.top
        anchors.bottomMargin: root.gap
        width: parent.width
        contentWidth: width
        contentHeight: contentArea.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        flickableDirection: Flickable.VerticalFlick
        interactive: contentHeight > height
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

        Column {
          id: contentArea
          objectName: "contentArea"
          width: flick.width
          spacing: root.gap

          // Narrow: the tabs are glyphs, so the content names its view (§2.1).
          PlainLabel {
            objectName: "viewTitle"
            visible: root.narrow && !root.cardMode && !root.topPage
            width: parent.width
            color: root.foreground
            font.family: root.fontFamily
            font.pixelSize: Style.font.body
            font.bold: true
            text: String(Model.VIEW_TITLES[root.view] || "")
          }

          // ---------- Cards: no answer to work with ----------
          Text {
            visible: root.phase === "starting"
            width: parent.width
            textFormat: Text.PlainText
            text: "Asking omaddons…"
            color: root.dim
            font.family: root.fontFamily
            font.pixelSize: Style.font.body
          }

          BorderSurface {
            id: phaseCard
            objectName: "phaseCard"
            visible: root.cardMode
            width: parent.width
            implicitHeight: cardColumn.implicitHeight + Style.spacing.xl * 2
            color: root.alpha(root.urgent, 0.10)
            borderSpec: Border.flat(root.alpha(root.urgent, 0.35), 1)
            radius: Style.cornerRadius

            Column {
              id: cardColumn
              anchors.left: parent.left
              anchors.right: parent.right
              anchors.verticalCenter: parent.verticalCenter
              anchors.leftMargin: Style.space(12)
              anchors.rightMargin: Style.space(12)
              spacing: Style.spacing.md

              PlainLabel {
                objectName: "cardTitle"
                width: parent.width
                wrapMode: Text.WordWrap
                color: root.foreground
                font.family: root.fontFamily
                font.pixelSize: Style.font.body
                font.bold: true
                text: root.card ? root.card.title : ""
              }

              // What happened and what to do, in words; the child's own output only
              // goes to Copy details (design doc §6.4).
              PlainLabel {
                objectName: "cardDetail"
                visible: text !== ""
                width: parent.width
                wrapMode: Text.WordWrap
                color: root.cardDim
                font.family: root.fontFamily
                font.pixelSize: Style.font.bodySmall
                text: root.card ? root.card.sentence : ""
              }

              // That it tries again by itself, or when Update the panel last ran.
              Repeater {
                objectName: "cardNotes"
                model: root.card ? root.card.notes : []

                PlainLabel {
                  required property string modelData
                  width: cardColumn.width
                  wrapMode: Text.WordWrap
                  color: root.cardDim
                  font.family: root.fontFamily
                  font.pixelSize: Style.font.caption
                  text: modelData
                }
              }

              // Its buttons wrap where the panel is narrow and the text zoomed.
              Flow {
                objectName: "cardButtons"
                width: parent.width
                spacing: Style.spacing.md

                Repeater {
                  id: cardButtons
                  model: root.cardActions

                  Button {
                    required property string modelData
                    required property int index
                    objectName: "card_" + modelData
                    text: Model.copy("card.action." + modelData)
                    Accessible.role: Accessible.Button
                    Accessible.name: text
                    hasCursor: root.cursorActive && index === root.cursor
                    bordered: true
                    foreground: root.foreground
                    fontFamily: root.fontFamily
                    fontSize: Style.font.bodySmall
                    onClicked: root.runCard(modelData)
                  }
                }

                // As tall as a button, its words centred beside the last one.
                PlainLabel {
                  objectName: "cardCopied"
                  visible: text !== ""
                  height: cardButtons.count > 0 && cardButtons.itemAt(0) ? cardButtons.itemAt(0).height : implicitHeight
                  verticalAlignment: Text.AlignVCenter
                  color: root.cardDim
                  font.family: root.fontFamily
                  font.pixelSize: Style.font.caption
                  text: root.cardNote
                }
              }
            }
          }

          // ---------- The widget's own notices ----------
          // (No client on this computer is every view's welcome card: Model.viewState.)

          // A change a crash or a reload cut off (1n2p.34), from `status` alone: what
          // happened in words, and its problem's page, whose repair previews first. The
          // widget never finishes it by itself. (An outdated widget is the phase card's:
          // `status` reports it only with `widget.outdated`, which is another build.)
          NoticeCard {
            objectName: "interruptedCard"
            visible: !!root.interrupted && !root.topPage
            width: parent.width
            kind: "failure"
            title: root.interrupted ? root.interrupted.title : ""
            body: root.interrupted ? root.interrupted.sentence : ""
            buttons: [{ "name": "show", "text": Model.copy("interrupted.action") }]
            foreground: root.foreground
            urgent: root.urgent
            fontFamily: root.fontFamily
            onClicked: function(name) { if (name === "show") root.showInterrupted() }
          }

          // ---------- A page: its back row, then the page itself ----------
          // Back at the row's left; at its right end, the top page's own button when it
          // offers one (`headerLink`: an addon page's Web page, §2.4's [w], omad-8c50i.51).
          // On a deep trail back's words elide before that button leaves the row, and the
          // row is as tall with it as without, so the page never moves.
          Item {
            objectName: "backRow"
            visible: !!root.topPage
            width: parent.width
            height: Math.max(backButton.implicitHeight, pageWeb.implicitHeight)

            Button {
              id: backButton
              objectName: "backButton"
              anchors.verticalCenter: parent.verticalCenter
              width: Math.min(implicitWidth, parent.width - (pageWeb.visible ? pageWeb.width + Style.spacing.sm : 0))
              // U+F0141 nf-md-chevron_left: back names where it goes (§2.4).
              iconText: String.fromCodePoint(0xF0141)
              text: root.backText()
              tooltipText: Model.withKey("Back", "close")
              // "Back (h), Updates › DBM": what it does, then where it goes.
              Accessible.role: Accessible.Button
              Accessible.name: tooltipText + ", " + text
              foreground: root.foreground
              fontFamily: root.fontFamily
              fontSize: Style.font.bodySmall
              onClicked: root.pop()
            }

            Button {
              id: pageWeb
              objectName: "pageWeb"
              readonly property var link: !!root.topPage && !!pageLoader.item && !!pageLoader.item.headerLink
                ? pageLoader.item.headerLink : null
              visible: link !== null
              anchors.right: parent.right
              anchors.verticalCenter: parent.verticalCenter
              // Measured with its words while hidden too, so the row keeps its height.
              text: link ? link.text : Model.copy("page.web")
              // A button's label is its words; its tooltip names the key (omad-vqkd).
              tooltipText: link ? link.tooltip : ""
              Accessible.role: Accessible.Link
              Accessible.name: text
              bordered: true
              foreground: root.foreground
              fontFamily: root.fontFamily
              fontSize: Style.font.bodySmall
              // The page's own `web` key, so the click and `w` are one path.
              onClicked: if (pageLoader.item) pageLoader.item.handleKey("web", root.cursor)
            }
          }

          Loader {
            id: pageLoader
            objectName: "page"
            visible: !!root.topPage
            width: parent.width
            active: !!root.topPage
            sourceComponent: root.topPage ? root.topPage.component : null
            // The component the item was made from: a page over a page of the same kind
            // keeps the item (applyPageProps).
            property var loadedFor: null
            onLoaded: {
              if (!item) return
              loadedFor = root.topPage ? root.topPage.component : null
              if ("frame" in item) item.frame = root
              var props = root.topPage && root.topPage.props ? root.topPage.props : {}
              for (var key in props) if (key in item) item[key] = props[key]
            }
          }

          // ---------- The views: each made on its first visit and kept ----------
          Column {
            id: content
            objectName: "content"
            // The view shown (tests and pages read it as `content.item`).
            readonly property var item: root.currentView
            // Under a problem card only another build's last good answer stays, its rows
            // inert; any other card fills the content alone, so a view never adds its own
            // failure and a second Try again (design doc §2.1, UX-26;
            // omad-widget-plugin-3bcbh.15).
            visible: !root.topPage && (!root.cardMode || (root.phase === "incompatible" && !!root.summary))
            width: parent.width
            // Read-only: the rows stay visible, inert.
            enabled: !root.readOnly

            Repeater {
              id: viewLoaders
              model: Model.VIEWS

              Loader {
                required property string modelData
                objectName: "viewLoader_" + modelData
                width: content.width
                visible: root.view === modelData
                active: root.view === modelData || root.visitedViews.indexOf(modelData) >= 0
                sourceComponent: root.viewComponents[modelData] || null
                // The frame's own views have it already; another's (a test's) gets it here.
                onLoaded: if (item && "frame" in item && item.frame !== root) item.frame = root
                onItemChanged: root.loadTick++
              }
            }
          }
        }
      }

      // ---------- The pinned bottom area: the failure, progress, the footer and the toast ----------
      // Outside the Flickable, so it never scrolls away (UX-02).
      Column {
        id: bottom
        objectName: "footer"
        anchors.bottom: parent.bottom
        width: parent.width
        spacing: Style.spacing.sm

        BorderSurface {
          objectName: "errorCard"
          // Like the result row: an earlier failure is not shown while another runs.
          visible: !!root.lastError && !root.cardMode && !root.busy
          width: parent.width
          implicitHeight: errorColumn.implicitHeight + Style.spacing.lg * 2
          color: root.alpha(root.urgent, 0.10)
          borderSpec: Border.flat(root.alpha(root.urgent, 0.35), 1)
          radius: Style.cornerRadius

          // A failure stays until it is dismissed, or until what failed succeeds (1n2p.18).
          PanelActionButton {
            id: errorDismiss
            objectName: "errorDismiss"
            visible: !!root.svc && typeof root.svc.dismissError === "function"
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: Style.spacing.sm
            // U+F0156 nf-md-close.
            iconText: String.fromCodePoint(0xF0156)
            tooltipText: Model.copy("activity.dismiss")
            foreground: root.foreground
            fontFamily: root.fontFamily
            Accessible.role: Accessible.Button
            Accessible.name: Model.copy("activity.dismiss")
            onClicked: root.svc.dismissError()
          }

          Column {
            id: errorColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: Style.space(12)
            anchors.rightMargin: Style.space(12) + (errorDismiss.visible ? errorDismiss.width + Style.spacing.sm : 0)
            spacing: Style.spacing.sm

            PlainLabel {
              objectName: "errorTitle"
              visible: root.errorWorded
              width: parent.width
              wrapMode: Text.WordWrap
              elide: Text.ElideNone
              color: root.foreground
              font.family: root.fontFamily
              font.pixelSize: Style.font.bodySmall
              font.bold: true
              text: root.errorWorded ? String(root.lastError.title) : ""
            }

            PlainLabel {
              objectName: "errorSentence"
              visible: root.errorWorded && text !== ""
              width: parent.width
              wrapMode: Text.WordWrap
              elide: Text.ElideNone
              color: root.foreground
              font.family: root.fontFamily
              font.pixelSize: Style.font.caption
              text: root.errorWorded ? String(root.lastError.sentence || "") : ""
            }

            // The CLI's own message: the card's text for a code with no words (a newer
            // CLI's); a code with words keeps it under Details (design doc §6.1).
            PlainLabel {
              objectName: "errorMessage"
              visible: !root.errorWorded
              width: parent.width
              wrapMode: Text.WordWrap
              color: root.foreground
              font.family: root.fontFamily
              font.pixelSize: Style.font.caption
              text: root.lastError ? String(root.lastError.message || "") : ""
            }

            // A fix the classifier accepts is a button; the first is the Fix, the
            // rest its alternatives.
            Flow {
              width: parent.width
              spacing: Style.spacing.sm

              // A name nothing is known for (an addon page's Install it of what a TOC
              // requires): Search for it is the fix, in place of its search command line
              // (omad-z5il); the buttons after it are alternatives.
              Button {
                objectName: "searchForIt"
                visible: !!root.lastError && typeof root.lastError.search === "string" && root.lastError.search !== ""
                enabled: !!root.svc
                text: Model.copy("card.action.search_for")
                Accessible.role: Accessible.Button
                Accessible.name: text
                bordered: true
                foreground: root.foreground
                fontFamily: root.fontFamily
                fontSize: Style.font.caption
                onClicked: root.searchFor(root.lastError.search)
              }

              // The code's own buttons (omad-8c50i.18): Try again (a change kept to run
              // again), Rescan clients, Add a GitHub token….
              Repeater {
                model: root.errorWorded ? root.errorButtons : []

                Button {
                  required property var modelData
                  objectName: "errorButton_" + modelData.name
                  enabled: modelData.name !== "retry" || (root.canAct && !root.busy)
                  opacity: enabled ? 1.0 : 0.4
                  text: String(modelData.text || "")
                  // Settings is `,`'s (omad-8c50i.54): its tooltip says the key.
                  tooltipText: modelData.name === "settings" ? Model.withKey(text, "settings") : ""
                  Accessible.role: Accessible.Button
                  Accessible.name: text
                  bordered: true
                  foreground: root.foreground
                  fontFamily: root.fontFamily
                  fontSize: Style.font.caption
                  onClicked: root.errorAction(modelData.name, modelData.key || "")
                }
              }

              Repeater {
                model: root.lastError && Array.isArray(root.lastError.fixes) ? root.lastError.fixes : []

                Button {
                  required property var modelData
                  required property int index
                  readonly property bool isFix: index === 0 && modelData.alternative !== true
                  objectName: "fix_" + index
                  // A read the panel has no place for draws no button (omad-8c50i.63).
                  visible: modelData.hidden !== true
                  enabled: root.canAct && !root.busy
                  opacity: enabled ? 1.0 : 0.4
                  // Named for what it does (Model.fixLabel, omad-8c50i.17), never its
                  // command line, which only Copy command copies.
                  text: String(modelData.label || "")
                  Accessible.role: Accessible.Button
                  Accessible.name: text
                  bordered: isFix
                  foreground: root.foreground
                  fontFamily: root.fontFamily
                  fontSize: Style.font.caption
                  // The failure's own fix, not `modelData`: the Repeater's copy turns its
                  // argv into a list the classifier refuses. Its run says the same words.
                  onClicked: root.runFix(root.lastError.fixes[index], text)
                }
              }

              // The first fix's command line, for a terminal (design doc §6.1).
              Button {
                objectName: "copyFixCommand"
                visible: !!root.lastError && Array.isArray(root.lastError.fixes) && root.lastError.fixes.length > 0
                text: Model.copy("card.action.copy_command")
                Accessible.role: Accessible.Button
                Accessible.name: text
                bordered: false
                foreground: root.foreground
                fontFamily: root.fontFamily
                fontSize: Style.font.caption
                onClicked: root.copyFixCommand(root.lastError.fixes, "card")
              }

              // Details: the CLI's own message, for a code with words (omad-8c50i.18).
              Button {
                objectName: "errorDetails"
                visible: root.errorWorded && !!root.lastError && String(root.lastError.message || "") !== ""
                text: Model.copy(root.errorDetailsOpen ? "card.action.hide_details" : "card.action.details")
                Accessible.role: Accessible.Button
                Accessible.name: text
                bordered: false
                foreground: root.foreground
                fontFamily: root.fontFamily
                fontSize: Style.font.caption
                onClicked: root.errorDetailsOpen = !root.errorDetailsOpen
              }

              // A request that ended with no envelope: what ran and how it ended, for a
              // bug report (Model.failureDetails, 1n2p.34).
              Button {
                objectName: "copyDetails"
                visible: !!root.lastError && typeof root.lastError.details === "string" && root.lastError.details !== ""
                text: Model.copy("card.action.copy_details")
                Accessible.role: Accessible.Button
                Accessible.name: text
                bordered: true
                foreground: root.foreground
                fontFamily: root.fontFamily
                fontSize: Style.font.caption
                onClicked: root.copyErrorDetails()
              }

              PlainLabel {
                objectName: "errorCopied"
                visible: text !== ""
                color: root.cardDim
                font.family: root.fontFamily
                font.pixelSize: Style.font.caption
                text: root.cardNote
              }
            }

            // Details opened: the CLI's own message, plain, as it wrote it.
            PlainLabel {
              objectName: "errorDetailsText"
              visible: root.errorWorded && root.errorDetailsOpen
              width: parent.width
              wrapMode: Text.WrapAnywhere
              color: root.cardDim
              font.family: root.fontFamily
              font.pixelSize: Style.font.caption
              text: root.lastError ? String(root.lastError.message || "") : ""
            }

            // A prose fix, or one the classifier refused: text.
            PlainLabel {
              objectName: "fixText"
              visible: text !== ""
              width: parent.width
              wrapMode: Text.WordWrap
              color: root.cardDim
              font.family: root.fontFamily
              font.pixelSize: Style.font.caption
              text: root.lastError && root.lastError.fixText ? String(root.lastError.fixText) : ""
            }

            // A restore whose folders changed owner since the backup: one button per
            // folder, each the same restore's preview for that folder.
            Flow {
              width: parent.width
              spacing: Style.spacing.sm

              Repeater {
                model: root.lastError && Array.isArray(root.lastError.choices) ? root.lastError.choices : []

                Button {
                  required property var modelData
                  required property int index
                  objectName: "choice_" + index
                  enabled: root.canAct && !root.busy
                  opacity: enabled ? 1.0 : 0.4
                  text: "Restore " + modelData.label
                  Accessible.role: Accessible.Button
                  Accessible.name: text
                  bordered: true
                  foreground: root.foreground
                  fontFamily: root.fontFamily
                  fontSize: Style.font.caption
                  onClicked: root.report(root.svc.restoreFolder(modelData.addon))
                }
              }
            }

            // A restore that cannot exchange here: the backup's own plain folder.
            PlainLabel {
              objectName: "backupFolder"
              visible: text !== ""
              width: parent.width
              wrapMode: Text.WrapAnywhere
              color: root.cardDim
              font.family: root.fontFamily
              font.pixelSize: Style.font.caption
              text: root.lastError && root.lastError.folder ? "The backup's own folder: " + root.lastError.folder : ""
            }
          }
        }

        // The activity bar (§2.1, 1n2p.18): a running change with its progress and the
        // queue, else a check or a read the player waits on. What it ends with is the
        // corner toast's (the footer row).
        ActivityBar {
          objectName: "activityBar"
          width: parent.width
          view: root.activityView
          queued: root.svc && typeof root.svc.queuedText === "string" ? root.svc.queuedText : ""
          foreground: root.foreground
          dim: root.dim
          accent: root.accent
          fontFamily: root.fontFamily
          onCancelRequested: if (root.svc && typeof root.svc.cancelActivity === "function") root.svc.cancelActivity()
        }

        // A partial result: each failed item's fix the classifier accepts. Its line is
        // the toast's, which stays until the next result (Model.resultTimed).
        Flow {
          objectName: "itemFixes"
          visible: root.resultFresh && Array.isArray(root.lastResult.fixes) && root.lastResult.fixes.length > 0
          width: parent.width
          spacing: Style.spacing.sm

          Repeater {
            model: root.lastResult && Array.isArray(root.lastResult.fixes) ? root.lastResult.fixes : []

            Button {
              required property var modelData
              required property int index
              objectName: "itemFix_" + index
              visible: modelData.hidden !== true
              enabled: root.canAct && !root.busy
              opacity: enabled ? 1.0 : 0.4
              // Named for what it does (Model.fixLabel, omad-8c50i.17).
              text: String(modelData.label || "")
              Accessible.role: Accessible.Button
              Accessible.name: text
              bordered: true
              foreground: root.foreground
              fontFamily: root.fontFamily
              fontSize: Style.font.caption
              // The result's own fix, not `modelData` (see the failure card's).
              onClicked: root.runFix(root.lastResult.fixes[index], text)
            }
          }

          // The first fix's command line, for a terminal (design doc §6.1).
          Button {
            objectName: "itemFixCopy"
            text: Model.copy("card.action.copy_command")
            Accessible.role: Accessible.Button
            Accessible.name: text
            bordered: false
            foreground: root.foreground
            fontFamily: root.fontFamily
            fontSize: Style.font.caption
            onClicked: root.copyFixCommand(root.lastResult.fixes, "result")
          }

          PlainLabel {
            objectName: "itemFixCopied"
            visible: text !== ""
            color: root.dim
            font.family: root.fontFamily
            font.pixelSize: Style.font.caption
            text: root.resultNote
          }
        }

        // The footer row (omad-92d5): the freshness footer on the left, the corner toast
        // on the right. It is as tall as the toast's Undo whether or not a toast shows,
        // so the content above never moves when one comes or goes; a sentence too long
        // for one line grows it.
        Item {
          id: footerRow
          objectName: "footerRow"
          width: parent.width
          height: Math.max(freshness.implicitHeight, toast.slotHeight, toast.visible ? toast.height : 0)

          // The freshness footer (§2.1, UX-23): the clients, the scope's oldest check,
          // who is running; it ticks while the panel is open. It gives the toast the
          // room it needs, eliding, and steps aside when too little is left.
          PlainLabel {
            id: freshness
            objectName: "freshness"
            readonly property real room: parent.width - (toast.visible ? toast.width + Style.spacing.md : 0)
            visible: text !== "" && room >= Style.space(48)
            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
            width: Math.max(0, room)
            height: implicitHeight
            color: root.dim
            font.family: root.fontFamily
            font.pixelSize: Style.font.caption
            text: Model.footerText(root.summary, root.targets, root.filter, root.nowMs)
          }

          // What the last action said (Model.toastView): the result and its Undo, a
          // refusal, a key's note, a copy's flash.
          Toast {
            id: toast
            objectName: "toast"
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            maxWidth: parent.width
            view: root.toastView
            undoShown: root.resultUndo !== null
            undoEnabled: root.canAct && !root.busy
            foreground: root.foreground
            urgent: root.urgent
            fontFamily: root.fontFamily
            onUndoRequested: root.runCli(root.resultUndo, Model.copy("activity.label.undo"))
            onHoveredChanged: root.toastHovered(hovered)
          }
        }
      }
    }

    // ---------- The plan sheet: the CLI's own dry run, readable (M3-D9, M3-D46, 1n2p.17) ----------
    PlanSheet {
      id: planSheet
      objectName: "planSheet"
      anchors.fill: parent
      z: 10
      opened: root.confirming
      plan: root.confirm && root.confirm.sheet ? root.confirm.sheet : null
      foreground: root.foreground
      fontFamily: root.fontFamily
      onConfirmed: root.confirmYes()
      onCanceled: root.confirmNo()
    }

    RestoreChooser {
      id: chooser
      objectName: "chooser"
      anchors.fill: parent
      z: 8
      frame: root
    }

    // ---------- The settings sheet (`,`, 1n2p.31): over the views, under a dialog ----------
    SettingsSheet {
      id: settingsSheet
      objectName: "settings"
      anchors.fill: parent
      z: 7
      frame: root
      opened: root.settingsOpen
      onCanceled: root.settingsOpen = false
      onSettingRequested: function(key, value) { root.settingRequested(key, value) }
    }

    // ---------- The key reference (`?`): KEYMAP's rows where the panel stands ----------
    // Over the views, pages and problem cards, under a dialog. While it is open every key
    // is its own: `?` and Esc close it, j/k scroll it, and nothing beneath it acts.
    Sheet {
      id: help
      objectName: "help"
      anchors.fill: parent
      z: 9
      reference: true
      opened: root.helpOpen
      title: Model.copy("keys.title", { "where": root.cardMode ? Model.copy("keys.where.card")
        : (root.topPage ? String(root.topPage.title || "") : String(Model.VIEW_TITLES[root.view] || "")) })
      foreground: root.foreground
      fontFamily: root.fontFamily
      onCanceled: root.helpOpen = false

      Repeater {
        objectName: "helpSections"
        model: root.helpOpen ? Model.helpSections(root.keyContext) : []

        Column {
          required property var modelData
          width: help.bodyWidth
          spacing: Style.spacing.xs
          bottomPadding: Style.spacing.md

          SectionHeader {
            width: parent.width
            title: modelData.title
            foreground: root.foreground
            fontFamily: root.fontFamily
          }

          Repeater {
            model: modelData.rows

            Row {
              required property var modelData
              width: help.bodyWidth
              spacing: Style.spacing.md

              PlainLabel {
                id: hintLabel
                objectName: "helpKey"
                width: Style.space(84)
                elide: Text.ElideNone
                color: root.foreground
                font.family: root.fontFamily
                font.pixelSize: Style.font.caption
                font.bold: true
                text: modelData.hint
              }

              PlainLabel {
                objectName: "helpLabel"
                width: parent.width - hintLabel.width - parent.spacing
                wrapMode: Text.WordWrap
                color: help.dim
                font.family: root.fontFamily
                font.pixelSize: Style.font.caption
                text: modelData.label
              }
            }
          }
        }
      }
    }

    // The text zoom by the wheel (§5.6): Ctrl+wheel, on an item above everything so the
    // Flickable never takes the tick first; without Ctrl the handler declines and the
    // wheel falls through to the list. The item takes no click.
    Item {
      anchors.fill: parent
      z: 20

      WheelHandler {
        acceptedModifiers: Qt.ControlModifier
        onWheel: function(event) { root.bumpUiScale(event.angleDelta.y > 0 ? 1 : -1) }
      }
    }
  }

  // Each view has its frame from creation: given on load instead, every binding that
  // reads the frame ran again for each of its properties as they arrived (the Updates
  // view built its 500 rows five times on its first visit, 1n2p.38).
  Component {
    id: updatesView
    UpdatesView { frame: root }
  }

  Component {
    id: installedView
    InstalledView { frame: root }
  }

  Component {
    id: issuesView
    IssuesView { frame: root }
  }

  Component {
    id: errorsView
    ErrorsView { frame: root }
  }

  Component {
    id: searchView
    SearchView { frame: root }
  }

  Component {
    id: backupsView
    BackupsView { frame: root }
  }

  Component {
    id: historyView
    HistoryView { frame: root }
  }

  // The addon page (1n2p.23): the frame owns its component, so a page can open another
  // addon's page (a dependency) on top of itself.
  Component {
    id: addonPageComponent
    AddonPage {}
  }

  // A change's page (1n2p.30): what a History row's change did, client by client, and
  // its undo; an addon on it opens that addon's page on top.
  Component {
    id: changePageComponent
    ChangePage {}
  }

  // A backup's page (1n2p.29): what it holds, Restore settings and Delete.
  Component {
    id: backupPageComponent
    BackupPage {}
  }

  // The keys that are no single character (design doc §3: Ctrl+Z, PgUp, PgDn, the
  // text zoom, and Ctrl+V's paste of an addon list, 1n2p.37) are window shortcuts: they
  // fire on the ShortcutOverride pass, before the key catcher sees the key, and go
  // through the same KEYMAP lookup as every other key. A box that is typing keeps its own
  // Ctrl+V (shortcutsOn).
  Item {
    Shortcut {
      sequence: "Ctrl+Z"
      enabled: root.shortcutsOn
      onActivated: root.act("Ctrl+Z")
    }
    Shortcut {
      sequence: "Ctrl+V"
      enabled: root.shortcutsOn
      onActivated: root.act("Ctrl+V")
    }
    Shortcut {
      sequence: "PgUp"
      enabled: root.shortcutsOn
      onActivated: root.act("PgUp")
    }
    Shortcut {
      sequence: "PgDown"
      enabled: root.shortcutsOn
      onActivated: root.act("PgDn")
    }
    Shortcut {
      sequences: ["Ctrl+=", "Ctrl++"]
      enabled: root.opened
      onActivated: root.act("Ctrl+=")
    }
    Shortcut {
      sequences: ["Ctrl+-", "Ctrl+_"]
      enabled: root.opened
      onActivated: root.act("Ctrl+-")
    }
    Shortcut {
      sequence: "Ctrl+0"
      enabled: root.opened
      onActivated: root.act("Ctrl+0")
    }
  }
}
