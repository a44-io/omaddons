import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import ".."
import "../Model.js" as Model

// Add a client by its folder, with no terminal (1n2p.32, design doc §6.4): the page the
// welcome card's Add a client folder pushes. One path box (KEYMAP's "pathbox" rows:
// Enter adds, Esc leaves the box), the path made usable as typed or pasted
// (Model.clientPath: a leading "~" is the home, a quoted path and a file manager's
// `file://` location are the folder, it must start at "/"), then `targets add` with the
// path as a slot after `--`; the CLI says what the folder holds, and a failure shows in
// the panel's failure card. While another change runs, Enter and Add say so under the
// box and run nothing (omad-8c50i.55). Browse, after Add, opens the desktop's folder
// chooser and adds the folder picked (omad-8c50i.70). Once `status` lists a client on
// this computer, the page goes back: the panel moves on.
Item {
  id: root
  property var frame: null
  readonly property var svc: frame ? frame.svc : null
  readonly property int rowCount: 0
  readonly property bool typing: field.activeFocus
  // What the page says under the box: the path's own problem, why nothing ran, or that
  // it is adding.
  property string note: ""
  // The add the page waits on, or null: its answer, and no other change's, ends "Adding…".
  property var adding: null
  // The folder chooser the page waits on (Browse), or null: only its answer fills the box.
  property var browsing: null
  // The live clients `status` lists; -1 while the page has no service to ask, which is
  // unknown, never none.
  readonly property int liveCount: svc && svc.targets && typeof svc.targets.length === "number"
    ? Model.liveTargets(Model.listOf(svc.targets)).length : -1
  // The live count the page last saw, -1 before it saw one.
  property int seenLive: -1
  readonly property color foreground: frame ? frame.foreground : Commons.Color.foreground
  readonly property color dim: frame ? frame.dim : Model.dimColor(foreground, Commons.Color.popups.background)
  readonly property string fontFamily: frame ? frame.fontFamily : Style.font.family

  implicitHeight: column.implicitHeight

  // The page goes back once `status` lists one more live client than it last saw: the
  // one just added. Never for clients it opened over: their count arrives with the
  // frame, inside the loader's onLoaded, and a pop there would rewrite the frame's page
  // stack while its top page is updating.
  onLiveCountChanged: {
    var before = seenLive
    seenLive = liveCount
    if (frame && before >= 0 && liveCount > before) frame.pop()
  }

  function rowItem(i) { return null }

  // The page's own keys where the frame has them: Enter adds what the box holds.
  function handleKey(name, cursor) {
    if (name !== "enter") return false
    add()
    return true
  }

  // `targets add -- <path>`, after the path is checked here; false when nothing ran, and
  // the note says why: the path's own problem, another change running, or the service's
  // refusal. The note "Adding…" ends when this add does (its own answer, never another
  // change's failure); how it ended is the panel's to say (the toast, the failure card).
  function add() {
    // A leading "~" is the session's home, as the shell that runs omaddons sees it.
    var checked = Model.clientPath(field.text, svc ? svc.home : "")
    if (checked.error !== "") {
      note = checked.error
      return false
    }
    if (!svc || !frame) return false
    // Its own add still runs: nothing more.
    if (adding) return false
    if (frame.canAct && frame.busy) {
      note = Model.copy("settings.outcome.busy")
      return false
    }
    var mine = { "gone": false }
    var refusal = svc.run("targets_add", { "path": checked.path }, Model.copy("addclient.title"), undefined, undefined, function() {
      // The page may be gone by now (the client added, or Back).
      if (mine.gone || root.adding !== mine) return
      root.adding = null
      if (root.note === Model.copy("addclient.adding")) root.note = ""
    })
    if (refusal) {
      note = String(refusal)
      return false
    }
    adding = mine
    note = Model.copy("addclient.adding")
    return true
  }

  // Browse (omad-8c50i.70): the desktop's folder chooser, the panel stepping aside while
  // it is open. A folder picked fills the box and is added as Enter adds it; a cancel
  // leaves the box as it was, with no line; a chooser that never opened says so under the
  // box, and Browse goes for the session (frame.canPick). Ctrl+O in the box does the
  // same; where Browse is not offered it does nothing.
  function browse() {
    if (!svc || !frame || !frame.canPick || adding) return false
    if (svc.pickingFolder) return true
    var mine = browsing = { "gone": false }
    var asked = svc.pickFolder(function(path, how) {
      if (mine.gone || root.browsing !== mine) return
      root.browsing = null
      if (root.note === Model.copy("addclient.browse.waiting")) root.note = ""
      if (how === "") {
        field.text = path
        root.add()
      } else if (how === "failed") {
        root.note = Model.copy("addclient.browse.failed")
      }
    })
    if (!asked) {
      browsing = null
      return false
    }
    // Set after the ask: a chooser that answers at once has already said how it ended.
    if (browsing === mine) note = Model.copy("addclient.browse.waiting")
    return true
  }

  function fieldKey(code, text, modifiers) {
    var row = Model.keyRow(Model.keyName(code, text, modifiers), "pathbox")
    if (!row) return false
    if (row.action === "add") add()
    else if (row.action === "browse") browse()
    else if (row.action === "leave" && frame) frame.leaveField()
    return true
  }

  Component.onCompleted: Qt.callLater(function() { field.forceActiveFocus() })
  Component.onDestruction: {
    if (adding) adding.gone = true
    if (browsing) browsing.gone = true
  }

  Column {
    id: column
    width: parent.width
    spacing: Style.spacing.md

    PlainLabel {
      objectName: "addClientSentence"
      width: parent.width
      wrapMode: Text.WordWrap
      color: root.dim
      font.family: root.fontFamily
      font.pixelSize: Style.font.bodySmall
      text: Model.copy("addclient.sentence")
    }

    TextField {
      id: field
      objectName: "pathField"
      width: parent.width
      placeholderText: Model.copy("addclient.placeholder")
      // Named for what goes in it; its placeholder is an example of one.
      Accessible.role: Accessible.EditableText
      Accessible.name: Model.copy("addclient.field")
      Accessible.description: placeholderText
      foreground: root.foreground
      onTextChanged: if (root.note !== Model.copy("addclient.adding") && root.note !== Model.copy("addclient.browse.waiting")) root.note = ""
      Keys.onPressed: function(event) { event.accepted = root.fieldKey(event.key, event.text, event.modifiers) }
    }

    Row {
      spacing: Style.spacing.md

      // Never disabled: while another change runs, a click says why nothing ran, as Enter
      // does.
      Button {
        objectName: "addClient"
        text: Model.copy("addclient.add")
        Accessible.role: Accessible.Button
        Accessible.name: text
        bordered: true
        foreground: root.foreground
        fontFamily: root.fontFamily
        fontSize: Style.font.bodySmall
        onClicked: root.add()
      }

      // After Add, where the shell can step aside for the chooser's window (omad-8c50i.70).
      Button {
        objectName: "browseClient"
        visible: !!root.frame && root.frame.canPick
        text: Model.copy("addclient.browse")
        Accessible.role: Accessible.Button
        Accessible.name: Model.copy("addclient.browse.named")
        foreground: root.foreground
        fontFamily: root.fontFamily
        fontSize: Style.font.bodySmall
        onClicked: root.browse()
      }
    }

    // Under the buttons, so a long line wraps across the page at any width.
    PlainLabel {
      objectName: "addClientNote"
      visible: text !== ""
      width: parent.width
      wrapMode: Text.WordWrap
      color: root.dim
      font.family: root.fontFamily
      font.pixelSize: Style.font.caption
      text: root.note
    }
  }
}
