import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import ".."
import "../ui"
import "../Model.js" as Model

// A change's page (1n2p.30, design doc §2.4), pushed from History by Enter: what the
// change did, then when and by whom, and why when someone said; each client's addons, one
// line each (Model.historyPage); the Lua errors that began after it (RG-64); and its undo:
// all of it, and with several clients each
// client's alone, previewed in the plan sheet first. A change undo never reverts, or one
// already undone, says why instead, except a backup's and an export's, which changed
// nothing to undo (omad-8c50i.64). Every line that opens something is a link that says
// what it opens (omad-8c50i.66): it ends in a chevron whose tooltip names it, takes the
// cursor, and Enter or a click opens it, pushed over this page so Back returns. An
// addon's line opens that addon's page; a restore's backup line the backup it came from;
// a backup's each backup it made. A line that names no addon ("Restored every setting")
// opens nothing and takes no cursor. Ctrl+Z undoes the change, or says why it can't. The
// page is read from History's data by the change's key, so a doorbell's re-read keeps it
// current. The keys are Model.KEYMAP's page rows.
Item {
  id: root

  property var frame: null
  // The History row this page opened on: its run's key.
  property string changeKey: ""

  readonly property var svc: frame ? frame.svc : null
  readonly property var statusTargets: svc && Array.isArray(svc.targets) ? svc.targets : []
  readonly property double nowMs: frame ? frame.nowMs : Date.now()
  readonly property var page: Model.historyPage(svc ? svc.history : null, changeKey, statusTargets, nowMs)
  // The cursorable lines: each addon's, then a restore's backup, then each backup a
  // backup made.
  readonly property var rows: {
    if (!page) return []
    var out = page.items.slice()
    if (page.backup) {
      out.push({ "kind": "backup", "text": page.backup.text, "addon": "", "target": page.backup.target, "id": page.backup.id })
    }
    page.made.forEach(function(m, i) {
      out.push({ "kind": "made", "text": m.text, "addon": "", "target": m.target, "id": m.id, "made": i })
    })
    return out
  }
  // Where the restore's backup line and the first made line stand among the rows.
  readonly property int backupIndex: page && page.backup ? page.items.length : -1
  readonly property int madeStart: page ? page.items.length + (page.backup ? 1 : 0) : 0
  readonly property int rowCount: rows.length
  readonly property bool typing: false
  property var lineItems: ({})
  property var madeItems: ({})

  readonly property color foreground: frame ? frame.foreground : Commons.Color.foreground
  readonly property color dim: frame ? frame.dim : Qt.darker(foreground, 1.55)
  readonly property string fontFamily: frame ? frame.fontFamily : Style.font.family
  readonly property bool canChange: !!frame && frame.canAct && !frame.busy

  implicitHeight: column.implicitHeight

  function rowItem(i) {
    var row = i >= 0 && i < rows.length ? rows[i] : null
    if (!row) return null
    if (row.kind === "backup") return backupLine
    if (row.kind === "made") return madeItems[row.made] || null
    return lineItems[i] || null
  }

  function handleKey(name, cursor) {
    if (!page) return false
    var row = cursor >= 0 && cursor < rows.length ? rows[cursor] : null
    if (name === "enter") {
      if (!row) return true
      // A backup's page, over this one: it reads Backups itself when they are not in.
      if (row.kind === "backup" || row.kind === "made") frame.openBackup(row.target, row.id, row.text)
      else if (row.addon) frame.openAddon(row.addon, "")
      return true
    }
    if (name === "undo") {
      undo(page.undos.length ? page.undos[0] : null)
      return true
    }
    return false
  }

  // A link line's click, or its chevron's: the cursor there, and Enter.
  function open(index) {
    select(index)
    handleKey("enter", index)
  }

  // One of the page's undos (all of it, or one client's), previewed first; none: why.
  function undo(choice) {
    if (!choice) {
      frame.report(page.undoWhy || Model.copy("undo.why.nothing"))
      return
    }
    if (!canChange) return
    frame.report(svc.run(choice.request.template, choice.request.slots, choice.request.label))
  }

  function select(index) {
    frame.cursor = index
    frame.cursorActive = true
  }

  // A line that opens something (omad-8c50i.66): its words, wrapped before a chevron
  // (U+F0142 nf-md-chevron_right, Search's "open") whose tooltip says what opens. Hover
  // moves the cursor (through the frame's PointerMoveGate); a click on the line or the
  // chevron opens it, as Enter does (§4, 1n2p.15). The line is the link to assistive
  // tools: its role Link, its words the name, the tooltip's the description. `owner` is
  // the page, and each use hands it the page's colours and font (an inline component sees
  // none of the page's ids).
  component LinkLine: CursorSurface {
    id: link

    property var owner: null
    property int row: -1
    property string label: ""
    property string tip: ""
    property string chevronName: ""
    property color textColor: Commons.Color.foreground
    property color dimColor: Commons.Color.foreground
    property string fontFamily: Style.font.family
    property real textSize: Style.font.body

    implicitHeight: linkText.implicitHeight + Style.spacing.sm * 2
    hasCursor: visible && !!owner && !!owner.frame && owner.frame.cursorActive && owner.frame.cursor === row
    Accessible.role: Accessible.Link
    Accessible.name: label
    Accessible.description: tip

    PlainLabel {
      id: linkText
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.leftMargin: Style.spacing.lg
      anchors.rightMargin: chevron.width + Style.spacing.lg + Style.spacing.sm
      anchors.verticalCenter: parent.verticalCenter
      wrapMode: Text.WordWrap
      color: link.textColor
      font.family: link.fontFamily
      font.pixelSize: link.textSize
      text: link.label
    }

    MouseArea {
      id: linkArea
      anchors.fill: parent
      hoverEnabled: true
      onPositionChanged: function(mouse) {
        if (!link.owner) return
        if (!link.owner.frame || link.owner.frame.pointerGate.moved(linkArea, mouse)) link.owner.select(link.row)
      }
      onClicked: if (link.owner) link.owner.open(link.row)
    }

    // Inset as the words are, which also keeps it clear of the content's scrollbar, an
    // overlay on the right edge while a long page scrolls.
    Button {
      id: chevron
      objectName: link.chevronName
      anchors.right: parent.right
      anchors.rightMargin: Style.spacing.lg
      anchors.verticalCenter: parent.verticalCenter
      iconText: String.fromCodePoint(0xF0142)
      tooltipText: link.tip
      bordered: false
      // Dim, and in the foreground while its line has the cursor.
      foreground: link.hasCursor ? link.foreground : link.dimColor
      fontFamily: link.fontFamily
      Accessible.ignored: true
      onClicked: if (link.owner) link.owner.open(link.row)
    }
  }

  Column {
    id: column
    width: root.width
    spacing: Style.spacing.md

    // History was read again and no longer lists this change (it fell past the limit).
    PlainLabel {
      objectName: "changeGone"
      visible: !root.page
      width: parent.width
      wrapMode: Text.WordWrap
      color: root.dim
      font.family: root.fontFamily
      font.pixelSize: Style.font.body
      text: Model.copy("history.page.gone")
    }

    // What it did, bold; under it, dim and smaller, when and by whom (omad-8c50i.66), as a
    // backup's page has its title and its facts.
    Column {
      visible: !!root.page
      width: parent.width
      spacing: Style.spacing.xs

      PlainLabel {
        objectName: "pageTitle"
        width: parent.width
        wrapMode: Text.WordWrap
        color: root.foreground
        font.family: root.fontFamily
        font.pixelSize: Style.font.body
        font.bold: true
        text: root.page ? root.page.title : ""
      }

      PlainLabel {
        objectName: "pageMeta"
        visible: text !== ""
        width: parent.width
        wrapMode: Text.WordWrap
        color: root.dim
        font.family: root.fontFamily
        font.pixelSize: Style.font.caption
        text: root.page ? root.page.meta : ""
      }
    }

    Repeater {
      objectName: "notes"
      model: root.page ? root.page.notes : []

      PlainLabel {
        required property string modelData
        width: column.width
        wrapMode: Text.WordWrap
        color: root.dim
        font.family: root.fontFamily
        font.pixelSize: Style.font.caption
        text: modelData
      }
    }

    // Each client's name (several clients, or one that changed no addon), then its
    // addons, one line each: an addon's line is a link to its page; a line that names no
    // addon is words alone.
    Repeater {
      objectName: "lines"
      model: root.page ? root.page.lines : []

      Item {
        id: line
        required property var modelData
        readonly property bool item: modelData.kind === "item"
        readonly property bool plain: modelData.kind === "plain"
        width: column.width
        implicitHeight: item ? itemSurface.implicitHeight : (plain ? plainText.implicitHeight + Style.spacing.sm * 2 : clientLabel.implicitHeight)

        PlainLabel {
          id: clientLabel
          objectName: "clientLine"
          visible: !line.item && !line.plain
          width: parent.width
          color: root.foreground
          font.family: root.fontFamily
          font.pixelSize: Style.font.caption
          font.bold: true
          text: line.modelData.text
        }

        PlainLabel {
          id: plainText
          objectName: "plainLine"
          visible: line.plain
          anchors.left: parent.left
          anchors.right: parent.right
          anchors.leftMargin: Style.spacing.lg
          anchors.verticalCenter: parent.verticalCenter
          wrapMode: Text.WordWrap
          color: root.foreground
          font.family: root.fontFamily
          font.pixelSize: Style.font.body
          text: line.modelData.text
        }

        LinkLine {
          id: itemSurface
          objectName: "itemLine_" + (line.item ? line.modelData.index : -1)
          visible: line.item
          enabled: line.item
          width: parent.width
          owner: root
          foreground: root.foreground
          textColor: root.foreground
          dimColor: root.dim
          fontFamily: root.fontFamily
          row: line.item ? line.modelData.index : -1
          label: String(line.modelData.text || "")
          tip: line.item ? String(line.modelData.open || "") : ""
          chevronName: "itemOpen_" + (line.item ? line.modelData.index : -1)

          Component.onCompleted: if (line.item) root.lineItems[line.modelData.index] = itemSurface
          Component.onDestruction: if (line.item && root.lineItems[line.modelData.index] === itemSurface) delete root.lineItems[line.modelData.index]
        }
      }
    }

    // The Lua errors that began after it (RG-64), a line per addon with its grade. Words
    // alone: the way back is on the error's page, beside the evidence.
    Column {
      objectName: "linked"
      visible: !!root.page && root.page.linked.length > 0
      width: parent.width
      spacing: Style.spacing.xs

      PlainLabel {
        objectName: "linkedHeading"
        width: parent.width
        wrapMode: Text.WordWrap
        color: root.foreground
        font.family: root.fontFamily
        font.pixelSize: Style.font.caption
        font.bold: true
        text: Model.copy("history.linked.heading")
      }

      Repeater {
        model: root.page ? root.page.linked : []

        PlainLabel {
          required property string modelData
          required property int index
          objectName: "linkedLine_" + index
          x: Style.spacing.lg
          width: column.width - x
          wrapMode: Text.WordWrap
          color: root.foreground
          font.family: root.fontFamily
          font.pixelSize: Style.font.body
          text: modelData
        }
      }
    }

    // A restore's backup: the backup it came from, whose page it opens.
    LinkLine {
      id: backupLine
      objectName: "backupLine"
      visible: !!root.page && !!root.page.backup
      width: parent.width
      owner: root
      foreground: root.foreground
      dimColor: root.dim
      fontFamily: root.fontFamily
      row: root.backupIndex
      label: root.page && root.page.backup ? root.page.backup.text : ""
      tip: root.page && root.page.backup ? root.page.backup.open : ""
      chevronName: "backupOpen"
      textColor: root.dim
      textSize: Style.font.caption
    }

    // A backup's: each backup it made, one line each (omad-8c50i.64), whose page it opens.
    Repeater {
      objectName: "madeLines"
      model: root.page ? root.page.made : []

      LinkLine {
        id: madeLine
        required property var modelData
        required property int index
        objectName: "madeLine_" + index
        width: column.width
        owner: root
        foreground: root.foreground
        dimColor: root.dim
        fontFamily: root.fontFamily
        row: root.madeStart + index
        label: String(modelData.text || "")
        tip: String(modelData.open || "")
        chevronName: "madeOpen_" + index
        textColor: root.dim
        textSize: Style.font.caption

        Component.onCompleted: root.madeItems[index] = madeLine
        Component.onDestruction: if (root.madeItems[index] === madeLine) delete root.madeItems[index]
      }
    }

    // Why it cannot be undone, when it cannot.
    PlainLabel {
      objectName: "why"
      visible: !!root.page && root.page.undos.length === 0 && root.page.why !== ""
      width: parent.width
      wrapMode: Text.WordWrap
      color: root.dim
      font.family: root.fontFamily
      font.pixelSize: Style.font.caption
      text: root.page ? root.page.why : ""
    }

    Flow {
      objectName: "undos"
      width: parent.width
      spacing: Style.spacing.sm

      Repeater {
        model: root.page ? root.page.undos : []

        Button {
          required property var modelData
          required property int index
          objectName: "pageUndo_" + index
          // The first is all of it, the frame's Ctrl+Z here: its tooltip names the key,
          // never its label (omad-vqkd).
          text: modelData.text
          tooltipText: index === 0 ? Model.withKey(modelData.text, "undo") : ""
          Accessible.role: Accessible.Button
          Accessible.name: text
          enabled: root.canChange
          opacity: enabled ? 1.0 : 0.4
          bordered: true
          foreground: root.foreground
          fontFamily: root.fontFamily
          fontSize: Style.font.bodySmall
          onClicked: root.undo(modelData)
        }
      }
    }
  }
}
