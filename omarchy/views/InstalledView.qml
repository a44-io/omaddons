import QtQuick
import Quickshell
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import ".."
import "../ui"
import "../Model.js" as Model

// The Addons view (1n2p.22, design doc §2.3): every managed addon per client, from
// `list -v` (Model.installedRows). Each row is an AddonRow: its state as a glyph, a band
// and chips in words (files changed on disk, folder gone, update ready, pinned,
// dependency, not needed), its source and what needs it on the meta line. Problems come
// first, then waiting updates, then the rest; a dependency sits under the addon that
// needs it. `/` filters the list (each word a subsequence of the name, the source or a
// state word), with "2 of 42" beside the box; `S` sorts by name, by recently updated or
// by source; the cursor stays on the same addon through both. Enter repairs a problem's
// files or updates when a release waits (the addon page, .23, will open instead); `u`
// updates; `p` pins or unpins; `x` removes, through the plan sheet; `r` restores its
// settings (the restore chooser) where a backup can put them back or clear them, and
// says why elsewhere (omad-8c50i.74). The keys are Model.KEYMAP's installed and filter
// rows.
// After each client's addons come the ones omaddons doesn't manage there, put there by
// hand or by another manager (omad-take-over-follow-ups-hh9z7.4): Take over (Enter) takes
// over that one, where something says where it comes from, through the plan sheet; Don't
// ask again (`n`) leaves it alone for good (`omaddons ignore`), which only records the
// choice, so no sheet asks. Those go to Left alone, a group at the client's end that is
// closed until the player opens it, where Ask again takes the choice back.
// Sharing (1n2p.37) is the view's header, at the top right as Updates' and Backups'
// header actions are, so it is on screen however long the list (omad-8c50i.10): Copy list
// (`y`) puts the chosen client's set, or every client's, on the clipboard as `export`
// prints it; Paste list (Ctrl+V) previews a list someone shared as `sync -`, and the plan
// sheet says what it would change before anything does. Paste shows with no addons yet
// too: a new computer starts from a shared list. Copy shows only with an addon to copy.
Item {
  id: root

  property var frame: null
  readonly property var svc: frame ? frame.svc : null
  readonly property string filter: frame ? frame.filter : ""
  readonly property var statusTargets: svc && Array.isArray(svc.targets) ? svc.targets : []
  // The filter's text and the order, in memory only (M3-D3).
  property string query: ""
  property string sort: "name"
  // The clients whose Left alone group the player opened or closed, `{<id>: bool}`.
  property var leftAlone: ({})
  // The addon being taken over or asked about again (runUnmanaged), whose row moves once
  // that is done: `{target, name, key, at}`, its row's key and the cursor then; or null.
  property var moving: null
  readonly property var rows: Model.installedRows(svc ? svc.lists : null, filter, statusTargets,
    { "query": query, "sort": sort, "leftAlone": leftAlone })
  onRowsChanged: {
    if (!moving || !frame) return
    for (var i = 0; i < rows.length; i++) {
      if (rows[i].target !== moving.target || rows[i].name !== moving.name || rows[i].key === moving.key) continue
      // Unless the player went on to another row meanwhile.
      if (frame.cursorActive && frame.cursor === moving.at) frame.cursor = i
      moving = null
      return
    }
  }
  readonly property var count: Model.installedCount(svc ? svc.lists : null, filter, query)
  // What the view says around its rows (design doc §7): loading, a read that failed, no
  // addons yet (and where to find some). A filter that matches nothing is no empty
  // view: its count says "0 of 42". With nothing managed it says so above the addons
  // already there.
  readonly property var viewState: Model.viewState("installed", { "service": svc, "filter": filter, "rows": count.managed,
    "allRows": filter ? Model.installedCount(svc ? svc.lists : null, "", "").managed : count.managed,
    "nowMs": frame ? frame.nowMs : Date.now() })
  readonly property int rowCount: rows.length
  // Past LONG_LIST_ROWS the rows are a VirtualList that builds only those in view and
  // scrolls itself (1n2p.38): the frame asks it to position the cursor's row.
  readonly property bool scrollsItself: rows.length > Model.LONG_LIST_ROWS
  // The filter box has the keyboard: the frame's key catcher lets it type.
  readonly property bool typing: filterField.activeFocus
  readonly property bool filterShown: query !== "" || filterField.activeFocus
  // The share header, once the list was read and with a client to act on: Paste needs a
  // client on this computer in the scope, Copy a managed addon there too
  // (Model.shareButtons, omad-8c50i.15). With neither, the header takes no room.
  readonly property var share: svc ? Model.shareButtons(svc.lists, svc.targets, filter, svc.summary) : ({ "copy": false, "paste": false })
  readonly property bool canShare: share.paste
  readonly property bool hasAddons: share.copy

  readonly property color foreground: frame ? frame.foreground : Commons.Color.foreground
  readonly property color dim: frame ? frame.dim : Qt.darker(foreground, 1.55)
  readonly property color urgent: frame ? frame.urgent : Commons.Color.urgent
  readonly property color accent: frame ? frame.accent : Commons.Color.accent
  readonly property string fontFamily: frame ? frame.fontFamily : Style.font.family
  readonly property bool canChange: !!frame && frame.canAct && !frame.busy

  implicitHeight: column.implicitHeight

  function rowItem(i) { return scrollsItself ? rowList.rowItem(i) : rowRepeater.itemAt(i) }

  function positionCursor() { rowList.positionCursor() }

  function handleKey(name, cursor) {
    var at = cursor >= 0 && cursor < rows.length ? rows[cursor] : null
    // The row as a managed addon, and as one omaddons doesn't manage: only one the cursor
    // is on, so a key on a view just opened never changes anything there.
    var row = at && at.kind === "addon" ? at : null
    var unmanaged = at && !row && frame.cursorActive ? at : null
    // Enter: the addon's page (1n2p.23), with every action on each client. With nothing
    // managed and no row under the cursor, Enter and `n` are the take-over sentence's two
    // buttons (omad-8c50i.39).
    if (name === "enter") {
      if (row) frame.openAddon(row.name, row.ref)
      else if (unmanaged && unmanaged.kind === "left_alone_title") toggleLeftAlone(unmanaged)
      else if (unmanaged) runUnmanaged(unmanaged, Model.unmanagedEnter(unmanaged))
      else if (Model.offersTakeOver(viewState)) frame.stateAction("see_take_over")
      return true
    }
    // `n`: on an addon omaddons doesn't manage, Don't ask again.
    if (name === "not_now") {
      if (unmanaged) {
        if (unmanaged.kind === "unmanaged") runUnmanaged(unmanaged, "leave_alone")
      } else if (!row && Model.offersTakeOver(viewState)) frame.stateAction("not_now")
      return true
    }
    // That addon's buttons.
    if (name === "take_over" || name === "leave_alone" || name === "ask_again") {
      if (unmanaged) runUnmanaged(unmanaged, name)
      return true
    }
    // The cursored row's Repair (a problem's): its files put back, previewed first.
    if (name === "repair") {
      if (row && row.problem) run(Model.rowAction(row, "reinstall"))
      return true
    }
    // `u`: its update, also when its files changed (Enter puts those back first).
    if (name === "update") {
      if (row && row.updateAvailable) run(Model.rowAction(row, "update"))
      return true
    }
    if (name === "remove") {
      if (row) run(Model.rowAction(row, "remove"))
      return true
    }
    if (name === "pin") {
      if (row) run(Model.rowAction(row, "pin"))
      return true
    }
    // `r`: this addon's settings from a backup (the restore chooser), or why there are none
    // to restore (omad-8c50i.74).
    if (name === "restore") {
      if (row) frame.restoreFrom(row.target, row.name, row.restore)
      return true
    }
    if (name === "filter") {
      focusFilter()
      return true
    }
    if (name === "sort") {
      keepCursor(function() { root.sort = Model.nextSort(root.sort) })
      return true
    }
    if (name === "copy") {
      copyList()
      return true
    }
    if (name === "paste") {
      pasteList()
      return true
    }
    return false
  }

  // `y`: the scope's addon list on the clipboard. The corner toast's flash says what went
  // on it once wl-copy took it, or why nothing did (omad-92d5).
  // With a client in scope and nothing managed, `y` still asks, so the player hears why
  // nothing was copied (omad-8c50i.10); with no client to act on, it runs nothing
  // (omad-8c50i.15).
  function copyList() {
    if (!canShare) return false
    var shown = frame
    return svc.copyAddonList(filter, function(ok, line) {
      if (!shown) return
      if (ok) shown.report("")
      shown.flash(line, ok)
    })
  }

  // Ctrl+V: a shared list from the clipboard, previewed on the scope; the plan sheet asks
  // before anything changes. Why it ran nothing is the panel's notice; a list the clients
  // already match says so in the corner, as Copy list does (omad-8c50i.86).
  function pasteList() {
    if (!canShare || !canChange) return false
    return svc.pasteAddonList(filter, function(refusal) { if (root.frame) root.frame.report(refusal) },
      function(line) { if (root.frame) root.frame.flash(line, true) })
  }

  function run(action) {
    if (!canChange || !action) return false
    return frame.report(svc.run(action.template, action.slots, action.label, action.shown, undefined, undefined, action.addon))
  }

  // What can be done with `row`, an addon omaddons doesn't manage (Model.rowAction's
  // `which`). Taken over or asked about again, its row moves, and the cursor goes with it
  // (onRowsChanged). After Don't ask again the cursor stays, on the next addon, so that
  // several go one after the other.
  function runUnmanaged(row, which) {
    if (run(Model.rowAction(row, which)) && which !== "leave_alone") {
      moving = { "target": row.target, "name": row.name, "key": row.key, "at": frame.cursor }
    }
  }

  // Opens or closes a client's Left alone group, the cursor kept on its title.
  function toggleLeftAlone(row) {
    keepCursor(function() { root.leftAlone = Model.toggledLeftAlone(root.leftAlone, row, root.query) })
  }

  function select(index) {
    frame.cursor = index
    frame.cursorActive = true
  }

  // A change of the filter or the order, the cursor kept on the same addon (by its
  // key, never its index); on the first row when that addon is no longer shown.
  function keepCursor(change) {
    var before = frame && frame.cursorActive && frame.cursor >= 0 && frame.cursor < rows.length ? rows[frame.cursor].key : ""
    change()
    if (!frame) return
    var at = -1
    for (var i = 0; before !== "" && i < rows.length; i++) if (rows[i].key === before) at = i
    frame.cursor = Math.max(0, at)
    if (at < 0) frame.cursorActive = false
  }

  function focusFilter() {
    filterField.forceActiveFocus()
  }

  // Esc where the view has the keys (design doc §2.4): a filter's text goes, the cursor
  // stays on its addon; false when there is none, so Esc closes the panel.
  function escapeFilter() {
    if (query === "") return false
    keepCursor(function() {
      filterField.text = ""
      root.query = ""
    })
    return true
  }

  // The filter box's keys (KEYMAP's filter rows): Down and Up move the list's cursor,
  // Enter goes to the first match and leaves the box, Esc leaves it with the filter
  // kept; every other key is typed.
  function filterKey(code, text, modifiers) {
    var name = Model.keyName(code, text, modifiers)
    var row = Model.keyRow(name, "filter")
    if (!row || !frame) return false
    if (row.action === "move") frame.moveCursor(frame.cursorActive ? frame.cursor + Model.keyStep(name) : 0)
    else if (row.action === "first") {
      if (rows.length > 0) select(0)
      frame.leaveField()
    } else if (row.action === "leave") frame.leaveField()
    return true
  }

  Column {
    id: column
    width: root.width
    spacing: Style.spacing.sm

    // The header (omad-8c50i.10): Copy list and Paste list at the right, above the filter
    // and the clients' rows, with their keys in the tooltips. Copy takes no room when
    // there is nothing to copy, as Update all takes none without updates. When the two do
    // not fit side by side (a narrow panel, a large text zoom), Paste moves below Copy,
    // both still at the right and never past the panel's edge.
    Item {
      id: shareHeader
      objectName: "shareHeader"
      visible: root.canShare || root.hasAddons
      readonly property real natural: (copyButton.visible ? copyButton.width + Style.spacing.sm : 0) + pasteButton.width
      readonly property bool stacked: copyButton.visible && natural > width
      width: parent.width
      height: !visible ? 0 : (stacked ? copyButton.height + Style.spacing.sm + pasteButton.height
        : Math.max(copyButton.visible ? copyButton.height : 0, pasteButton.height))

      Button {
        id: copyButton
        objectName: "copyList"
        visible: root.hasAddons
        // Whole pixels: right-anchored at a fractional x, a right border rounds past the
        // content's edge and is clipped (omad-kldz).
        width: Math.min(Math.ceil(implicitWidth), shareHeader.width)
        anchors.right: shareHeader.stacked ? parent.right : pasteButton.left
        anchors.rightMargin: shareHeader.stacked ? 0 : Style.spacing.sm
        // The key is the tooltip's, never the label's (omad-xdwy).
        text: Model.copy("share.copy")
        tooltipText: Model.keyTip("copy", "installed")
        Accessible.role: Accessible.Button
        Accessible.name: text
        bordered: true
        foreground: root.foreground
        fontFamily: root.fontFamily
        fontSize: Style.font.caption
        onClicked: root.copyList()
      }

      Button {
        id: pasteButton
        objectName: "pasteList"
        width: Math.min(Math.ceil(implicitWidth), shareHeader.width)
        anchors.right: parent.right
        y: shareHeader.stacked ? copyButton.height + Style.spacing.sm : 0
        text: Model.copy("share.paste")
        tooltipText: Model.keyTip("paste", "installed")
        Accessible.role: Accessible.Button
        Accessible.name: text
        enabled: root.canChange
        opacity: enabled ? 1.0 : 0.4
        bordered: true
        foreground: root.foreground
        fontFamily: root.fontFamily
        fontSize: Style.font.caption
        onClicked: root.pasteList()
      }
    }

    // `/`: the filter, "2 of 42" beside it (urgent at none), and the order when it is
    // not by name.
    Item {
      objectName: "filterRow"
      visible: root.filterShown || root.sort !== "name"
      width: parent.width
      height: visible ? Math.max(filterField.visible ? filterField.implicitHeight : 0, sortLabel.implicitHeight) : 0

      TextField {
        id: filterField
        objectName: "filterField"
        // Hidden until `/` (an Item that is not visible cannot take focus: it is kept
        // in the tree at no width instead).
        width: root.filterShown ? parent.width - countLabel.width - sortLabel.width - Style.spacing.lg * 2 : 0
        opacity: root.filterShown ? 1.0 : 0.0
        placeholderText: Model.copy("installed.filter")
        Accessible.role: Accessible.EditableText
        Accessible.name: placeholderText
        foreground: root.foreground
        onTextChanged: if (text !== root.query) root.keepCursor(function() { root.query = filterField.text })
        Keys.onPressed: function(event) { event.accepted = root.filterKey(event.key, event.text, event.modifiers) }
      }

      PlainLabel {
        id: countLabel
        objectName: "filterCount"
        visible: root.filterShown
        anchors.right: sortLabel.left
        anchors.rightMargin: sortLabel.visible ? Style.spacing.lg : 0
        anchors.verticalCenter: parent.verticalCenter
        width: visible ? implicitWidth : 0
        elide: Text.ElideNone
        // "0 of 42" stands out in bold foreground, never urgent text (§5.1, 1n2p.40).
        color: root.count.none ? root.foreground : root.dim
        font.family: root.fontFamily
        font.pixelSize: Style.font.caption
        font.bold: root.count.none
        text: root.count.text
      }

      PlainLabel {
        id: sortLabel
        objectName: "sortLabel"
        visible: root.sort !== "name"
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        width: visible ? implicitWidth : 0
        elide: Text.ElideNone
        color: root.dim
        font.family: root.fontFamily
        font.pixelSize: Style.font.caption
        text: Model.copy("installed.sort." + root.sort)
      }
    }

    ViewState {
      objectName: "viewState"
      width: parent.width
      viewState: root.viewState
      foreground: root.foreground
      fontFamily: root.fontFamily
      onAction: function(name) { if (root.frame) root.frame.stateAction(name) }
    }

    // Short lists: every row built, in the content the frame scrolls.
    Repeater {
      id: rowRepeater
      model: root.scrollsItself ? [] : root.rows
      delegate: rowDelegate
    }

    // Long lists: only the rows in view, in a list that fills the room left and scrolls
    // itself (the frame's content then fits, 1n2p.38). Its `y` counts the header above
    // it, and nothing follows it.
    VirtualList {
      id: rowList
      objectName: "rowList"
      visible: root.scrollsItself
      width: column.width
      height: root.scrollsItself
        ? Math.max(Style.space(200), (root.frame ? root.frame.contentRoom - root.frame.viewTop : Style.space(480)) - y - column.spacing)
        : 0
      spacing: column.spacing
      model: root.scrollsItself ? root.rows : []
      delegate: rowDelegate
      cursor: root.frame && root.frame.cursorActive ? root.frame.cursor : -1
    }
  }

  // One row, as both lists build it: under All, its client's header above the client's
  // first row; the AddonRow, a dependency indented under what needs it.
  Component {
    id: rowDelegate

      Column {
        id: entry
        required property var modelData
        required property int index
        objectName: "installedRow_" + index
        width: column.width
        spacing: Style.spacing.sm
        readonly property bool title: modelData.kind === "left_alone_title"
        readonly property bool cursored: !!root.frame && root.frame.cursorActive && root.frame.cursor === index
        // While a change runs on it, its phase; just after, what happened (1n2p.18).
        readonly property var rowState: Model.activityRow(root.svc ? root.svc.activity : null, modelData.key,
          root.svc ? root.svc.doneRows : null)

        // Under All, the client's header above its first row: its player name, whether
        // it runs, its addons (design doc §2.2). The rows under it name no client.
        SectionHeader {
          objectName: "clientHeader"
          visible: entry.modelData.group !== ""
          width: parent.width
          title: entry.modelData.group
          count: entry.modelData.groupCount
          foreground: root.foreground
          dim: root.dim
          fontFamily: root.fontFamily
        }

        // What the addons from here on are, above a client's first one that omaddons
        // doesn't manage (omad-take-over-follow-ups-hh9z7.4).
        Item {
          visible: sectionText.text !== ""
          width: parent.width
          height: sectionText.implicitHeight + Style.spacing.lg

          PlainLabel {
            id: sectionText
            objectName: "unmanagedSection"
            anchors.bottom: parent.bottom
            width: parent.width
            height: implicitHeight
            wrapMode: Text.WordWrap
            elide: Text.ElideNone
            color: root.dim
            font.family: root.fontFamily
            font.pixelSize: Style.font.bodySmall
            text: String(entry.modelData.section || "")
          }
        }

        // "Left alone (2)": the addons of this client the player said not to ask about,
        // behind a chevron (U+F0142 right, U+F0140 down). A click anywhere on it opens or
        // closes them, as Enter does.
        CursorSurface {
          id: leftAloneTitle
          objectName: "leftAloneTitle"
          visible: entry.title
          width: parent.width
          implicitHeight: leftAloneText.implicitHeight + Style.spacing.md * 2
          height: implicitHeight
          hasCursor: visible && entry.cursored
          foreground: root.foreground
          accent: root.accent
          Accessible.role: Accessible.Button
          Accessible.name: entry.title ? entry.modelData.name : ""
          Accessible.description: Model.copy(entry.title && entry.modelData.open ? "installed.left_alone.hide" : "installed.left_alone.show")

          PlainLabel {
            id: leftAloneText
            objectName: "leftAloneText"
            anchors.left: parent.left
            anchors.right: leftAloneChevron.left
            anchors.leftMargin: Style.spacing.rowPaddingX
            anchors.rightMargin: Style.spacing.lg
            anchors.verticalCenter: parent.verticalCenter
            color: root.dim
            font.family: root.fontFamily
            font.pixelSize: Style.font.bodySmall
            font.bold: true
            text: entry.title ? entry.modelData.name : ""
          }

          PlainLabel {
            id: leftAloneChevron
            anchors.right: parent.right
            anchors.rightMargin: Style.spacing.rowPaddingX
            anchors.verticalCenter: parent.verticalCenter
            width: implicitWidth
            elide: Text.ElideNone
            color: root.dim
            font.family: root.fontFamily
            font.pixelSize: Style.font.body
            text: String.fromCodePoint(entry.title && entry.modelData.open ? 0xF0140 : 0xF0142)
            Accessible.ignored: true
          }

          MouseArea {
            id: leftAloneArea
            anchors.fill: parent
            hoverEnabled: true
            onPositionChanged: function(mouse) {
              if (!root.frame || root.frame.pointerGate.moved(leftAloneArea, mouse)) root.select(entry.index)
            }
            onClicked: {
              root.select(entry.index)
              root.handleKey("enter", entry.index)
            }
          }
        }

        // A dependency sits under the addon that needs it, indented, as the addons left
        // alone are under their title.
        AddonRow {
          id: addonRow
          objectName: "addonRow"
          visible: !entry.title
          x: entry.modelData.depth > 0 || entry.modelData.kind === "left_alone" ? Style.spacing.xl : 0
          width: parent.width - x
          title: entry.modelData.name
          fromVersion: entry.modelData.kind === "addon" ? entry.modelData.version || "?" : ""
          toVersion: entry.modelData.updateAvailable && entry.modelData.latest ? entry.modelData.latest : ""
          buttons: entry.modelData.buttons || []
          buttonsEnabled: root.canChange
          chips: entry.modelData.chips
          meta: entry.rowState && !entry.rowState.pending ? entry.rowState.text : entry.modelData.meta
          pending: !!entry.rowState && entry.rowState.pending
          pendingText: entry.rowState ? entry.rowState.text : ""
          band: entry.modelData.band
          actions: entry.modelData.actions
          cursored: entry.cursored
          foreground: root.foreground
          dim: root.dim
          urgent: root.urgent
          accent: root.accent
          fontFamily: root.fontFamily
          // A click puts the cursor on it; its buttons act (design doc §4 waits for the
          // addon page, .23, before a click opens).
          pointerGate: root.frame ? root.frame.pointerGate : null
          onHovered: root.select(entry.index)
          // One click opens the addon's page, as Enter does (§4, 1n2p.15).
          onActivated: {
            root.select(entry.index)
            root.handleKey("enter", entry.index)
          }
          onAction: function(name) {
            root.select(entry.index)
            root.handleKey(name, entry.index)
          }
        }
      }
  }
}
