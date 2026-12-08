import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "ui"
import "Model.js" as Model

// The settings sheet (1n2p.31, design doc §2.7), `,` or the hero's cog, in sections
// (Model.settingsSections), one row per setting with its value in words; the cursored
// row says what it does. Enter (or a click) changes the row's value, the next one past
// the last; h and l step it back or on; a path or a name is typed: Enter (or a click)
// opens its box in the row itself, in place of its value and brought into view, Enter
// there or its Save saves, Esc (or a click on another row) keeps the one before
// (omad-8c50i.41).
// - Panel: the widget's own settings. Each change goes out as `settingRequested`:
//   BarWidget saves it through the shell's facade (`updateEntryInline`), which writes
//   shell.json and hands the widget its new settings; the widget writes no file (M3-D3).
// - omaddons: its own settings, read with `config` when the sheet opens and changed one
//   key at a time with `config set` (a template per key), applied directly, the result
//   shown, then read again: config.toml stays the one source.
// - Clients: each client's name (typed: `config set targets.<key>.name`), its game where
//   omaddons can't tell it, the default client (`targets default`), each client no
//   longer installed (Enter forgets it through the plan sheet, never a purge), Scan for
//   clients, and Add a client by its folder, typed in its row as the binary is
//   (omad-8c50i.55): Enter or its Add runs `targets add` on the folder as typed or pasted
//   (Model.clientPath), the box stays with the path while the add runs and after a
//   failure, said under it, and closes once the client is added or known already. Its
//   Browse (or Ctrl+O) picks the folder in the desktop's chooser and adds it as Enter
//   does (omad-8c50i.70).
// - GitHub (omad-r0to): the token's state from `status` in words, never the token; Use
//   the gh login (`auth github --from-gh`) and Forget the token (`auth github clear`)
//   where a stored token counts; setting one by hand is a command copied for a terminal.
// - Everything else: config.toml, opened in the player's editor (svc.openInEditor runs
//   Model.configEditorArgv, Omarchy's omarchy-launch-editor, on the path `config`
//   reported), and a launcher that is missing said on the row.
// What the sheet shows comes back from the service, so it shows what was applied.
//
// How a change from the sheet goes is said in the row that ran it (omad-8c50i.54), since
// the sheet covers the panel's toast, activity bar and failure card: its running words,
// then how it ended (the toast's line beside the done glyph, or the failure's words beside
// the alert glyph), until the sheet closes or the next change from it starts. A row whose
// own value shows the change (a choice, a client's name) says only a failure, a refusal,
// or "Saving…" when pressed again while it saves. When the row that ran is gone (Forget
// the token, Forget a client), the line shows on the first row of its section. The cursor
// stays on its row by key when a refresh rebuilds the rows; it moves to the line's row
// only when its own row is gone.
Sheet {
  id: root

  property var frame: null
  readonly property var svc: frame ? frame.svc : null
  readonly property var settings: svc && svc.settings ? svc.settings : ({})
  readonly property var sections: Model.settingsSections({ "settings": settings, "config": svc ? svc.config : null,
    "configFailed": svc && svc.configFailed ? svc.configFailed : "",
    "targets": svc && Array.isArray(svc.targets) ? svc.targets : [], "github": svc && svc.github ? svc.github : null,
    "autoUpdateStopped": !!svc && svc.autoUpdateStopped === true })
  readonly property bool canChange: !!frame && frame.canAct && !frame.busy
  readonly property var rows: {
    var out = []
    for (var i = 0; i < sections.length; i++) out = out.concat(sections[i].rows)
    return out
  }
  // The key of the row whose box has the keys (the binary's path, a client's name, a
  // client's folder), or "".
  property string editing: ""
  // How many boxes were opened: an answer that closes its box closes that one only, never
  // one opened again since.
  property int editOpens: 0
  // That row's box, made by its row while it is edited (null otherwise), and what is
  // typed in it, kept here so a refresh that builds the rows again keeps it too.
  property Item editField: null
  property string editText: ""
  // The row whose command was just copied (GitHub's "Set a token in a terminal"), or "",
  // and what it says for that moment: copied, or that wl-copy did not take it (UX-36).
  property string copiedKey: ""
  property string copiedText: ""
  Timer {
    id: copiedTimer
    interval: 1500
    onTriggered: root.copiedKey = ""
  }
  property string editError: ""
  readonly property var editRow: {
    for (var i = 0; i < rows.length; i++) if (rows[i].key === editing) return rows[i]
    return null
  }
  // A row edited no longer there (a client gone in a refresh): its box closes.
  onEditRowChanged: if (editing !== "" && !editRow) stopEditing()
  // Where the keys go: the box while one is open.
  readonly property Item focusItem: editing !== "" && editField ? editField : keyItem
  property var rowItems: ({})

  // How the last change from the sheet goes (omad-8c50i.54): `{id, key, section, state,
  // text}`, `state` "running", "ok" or "failed", `text` what its row says ("" says
  // nothing); null when none. `id` is the change's own, so an answer for an older one, or
  // one that comes after the sheet closed, changes nothing.
  property var outcome: null
  property int outcomeIds: 0
  // The row that shows it: the row that ran it, else its section's first row (the row is
  // gone: Forget the token, Forget a client); -1 for none.
  readonly property int outcomeAt: outcomeIndex()
  function outcomeIndex() {
    if (!outcome) return -1
    var first = -1
    for (var i = 0; i < rows.length; i++) {
      if (rows[i].key === outcome.key) return rows[i].index
      if (first === -1 && rows[i].section === outcome.section) first = rows[i].index
    }
    return first
  }
  // The scan the sheet asked for, and the binary it saved, while their answers are awaited.
  property var scanWait: null
  property var checkWait: null
  // The cursor's row by key (omad-8c50i.54): a refresh that rebuilds the rows (a client
  // found, added or forgotten) keeps the cursor on that row, wherever it now is.
  property string choiceKey: ""
  property var keyedRows: null
  onChoiceChanged: if (rows === keyedRows && rows[choice]) choiceKey = rows[choice].key
  onRowsChanged: syncChoice()
  // The answers the sheet waits for.
  Connections {
    target: root.svc
    ignoreUnknownSignals: true
    function onLastScanChanged() { root.scanAnswered() }
    function onBinaryCheckChanged() { root.binaryAnswered() }
  }

  signal settingRequested(string key, var value)

  title: Model.copy("settings.title")
  choosing: true
  // While a box is open, its keys (by what its row takes); what the row takes is said in
  // the row.
  keysText: editing === "" ? Model.copy("settings.keys") : Model.editKeys(editRow, !!frame && frame.canPick === true)
  choiceCount: rows.length
  choiceItem: function(i) { return root.rowItems[i] || null }
  foreground: frame ? frame.foreground : Commons.Color.foreground
  urgent: frame ? frame.urgent : Commons.Color.urgent
  accent: frame ? frame.accent : Commons.Color.accent
  fontFamily: frame ? frame.fontFamily : Style.font.family

  onChosen: function(index) { root.change(index, 1, true) }
  onStepped: function(index, step) { root.change(index, step, false) }
  onOpenedChanged: {
    // What the last change said goes with the sheet: reopened, it says nothing.
    outcome = null
    scanWait = null
    checkWait = null
    if (!opened) {
      stopEditing()
      return
    }
    // omaddons' settings as config.toml holds them now.
    if (svc && typeof svc.readConfig === "function") svc.readConfig()
  }
  Component.onCompleted: syncChoice()

  // ---- the cursor by key (omad-8c50i.54)

  function indexOfKey(key) {
    for (var i = 0; key !== "" && i < rows.length; i++) if (rows[i].key === key) return rows[i].index
    return -1
  }

  // The rows were built again: the cursor goes back to its row's new place; when its row
  // is gone, to the row that shows the outcome line (then shown whole), else as far down
  // as the rows now go.
  function syncChoice() {
    var at = indexOfKey(choiceKey)
    var moved = false
    if (at === -1 && choiceKey !== "" && outcomeIndex() !== -1) {
      at = outcomeIndex()
      moved = true
    }
    if (at === -1) at = Math.max(0, Math.min(choice, rows.length - 1))
    keyedRows = rows
    choice = at
    choiceKey = rows[at] ? rows[at].key : ""
    if (moved && opened) Qt.callLater(root.showChoice)
  }

  // The cursor on the row `key` names, in view (a token failure's Settings button); false
  // when no row has it (no status has said yet), the sheet left where it was.
  function focusKey(key) {
    var at = indexOfKey(String(key || ""))
    if (at === -1) return false
    choice = at
    choiceKey = rows[at].key
    showChoice()
    return true
  }

  // ---- how a change from the sheet goes (omad-8c50i.54)

  // A change from `row` starts: its running words in its row (none for a row whose value
  // shows it), and the id its answer must carry.
  function startOutcome(row, running) {
    outcomeIds = outcomeIds + 1
    outcome = { "id": outcomeIds, "key": row.key, "section": row.section, "state": "running", "text": String(running || "") }
    return outcomeIds
  }

  // Change `id` ended: "ok" or "failed" with its words, "quiet" (a row whose value says it)
  // or "cancelled" with no line. Nothing for a change no longer the last.
  function endOutcome(id, state, text) {
    if (!outcome || outcome.id !== id) return
    if (state === "cancelled" || state === "quiet") {
      outcome = null
      return
    }
    outcome = { "id": id, "key": outcome.key, "section": outcome.section, "state": state, "text": String(text || "") }
    showOutcome()
  }

  // A change from `row` refused before it ran: why, in its row.
  function failNow(row, text) {
    endOutcome(startOutcome(row, ""), "failed", text)
  }

  // Why a change can't start now: another runs, or omaddons can't take one.
  function cantChangeText() {
    if (frame && frame.canAct && frame.busy) return Model.copy("settings.outcome.busy")
    return svc && svc.incompatibleText ? String(svc.incompatibleText) : Model.copy("service.not_ready")
  }

  // Whether `row`'s own change still runs: pressed again, it runs nothing more, and a
  // row whose value shows the change says "Saving…".
  function stillRunning(row) {
    if (!outcome || outcome.state !== "running" || outcome.key !== row.key) return false
    if (outcome.text === "") outcome = { "id": outcome.id, "key": outcome.key, "section": outcome.section, "state": "running",
      "text": Model.copy("settings.outcome.saving") }
    return true
  }

  // A template's change from `row`, its end said in the row; `quiet` for a row whose new
  // value is its success. A refusal also goes to the panel's notice, as before. `worked`,
  // when given, is called first once the change worked.
  function runChange(row, template, slots, label, running, quiet, worked) {
    if (!svc || stillRunning(row)) return
    if (!canChange) return failNow(row, cantChangeText())
    var id = startOutcome(row, quiet ? "" : running)
    var refusal = svc.run(template, slots, label, undefined, undefined, function(ok, line, how) {
      if (ok && typeof worked === "function") worked()
      root.endOutcome(id, how === "cancelled" ? "cancelled" : (!ok ? "failed" : (quiet ? "quiet" : "ok")), line)
    })
    if (refusal) {
      frame.report(refusal)
      endOutcome(id, "failed", refusal)
    }
  }

  // Forget a client: its `targets rm` through the plan sheet; No says nothing.
  function runCliChange(row, command, label, running) {
    if (!frame || stillRunning(row)) return
    if (!canChange) return failNow(row, cantChangeText())
    var id = startOutcome(row, running)
    var taken = frame.runCli(command, label, function(ok, line, how) {
      root.endOutcome(id, how === "cancelled" ? "cancelled" : (ok ? "ok" : "failed"), line)
    })
    // The panel's notice says why it was refused.
    if (!taken) endOutcome(id, "failed", frame.notice || cantChangeText())
  }

  // Scan for clients: a read, so a running change never refuses it. What it found is
  // said once the scan that answers its ask ends (Service.lastScan).
  function scanChange(row) {
    if (!svc || stillRunning(row)) return
    var before = (Array.isArray(svc.targets) ? svc.targets : []).map(function(t) { return { "id": t.id, "missing": t.missing === true } })
    var id = startOutcome(row, Model.copy("settings.clients.rescan.running"))
    var ask = typeof svc.rescan === "function" ? svc.rescan() : 0
    if (!ask) {
      endOutcome(id, "failed", Model.copy("settings.clients.rescan.failed"))
      return
    }
    scanWait = { "id": id, "ask": ask, "before": before }
  }

  function scanAnswered() {
    var scan = svc ? svc.lastScan : null
    if (!scanWait || !scan || scan.ask < scanWait.ask) return
    var wait = scanWait
    scanWait = null
    endOutcome(wait.id, scan.ok ? "ok" : "failed",
      scan.ok ? Model.scanLine(Model.scanOutcome(wait.before, svc.targets)) : scan.line)
  }

  // The omaddons binary saved as `value`: whether it starts, once the first answer of
  // that binary came (Service.binaryCheck). The bar saves it, so the answer may come late.
  function checkBinary(row, value) {
    var id = startOutcome(row, Model.copy("settings.panel.binary.checking"))
    checkWait = { "id": id, "binary": String(value) }
  }

  function binaryAnswered() {
    var check = svc ? svc.binaryCheck : null
    if (!checkWait || !check || String(check.binary) !== checkWait.binary) return
    var wait = checkWait
    checkWait = null
    endOutcome(wait.id, check.ok ? "ok" : "failed", Model.binaryCheckLine(check))
  }

  // The line just changed: the row that shows it is brought into view when the cursor is
  // on it; a cursor the player moved elsewhere stays where it is.
  function showOutcome() {
    var at = outcomeIndex()
    if (opened && at !== -1 && choice === at) Qt.callLater(root.showChoice)
  }

  // Row `index` changed by one step: a switch flips, a number moves, a path, a name or a
  // client's folder opens its box, a choice runs its change, an action acts (on Enter or
  // a click only).
  function change(index, step, wrap) {
    var row = rows[index]
    if (!row) return
    if (row.kind === "choice") {
      // Its new value is its success: the row says only a failure, or "Saving…".
      var request = Model.configRequest(row, step, wrap)
      if (request) runChange(row, request.template, request.slots, request.label, "", true)
      return
    }
    if (row.kind === "path" || row.kind === "name" || row.kind === "folder") {
      if (step > 0 || wrap) startEditing(row)
      return
    }
    if (row.kind === "action") {
      if (wrap) act(row)
      return
    }
    settingRequested(row.key, Model.steppedSetting(settings, row.key, step, wrap))
  }

  // A Clients action: scan again, or forget a client no longer installed (the plain
  // `targets rm` its own problem offers, through the plan sheet). Each says in its row
  // how it goes (omad-8c50i.54).
  function act(row) {
    if (!frame) return
    if (row.action === "rescan") {
      scanChange(row)
    } else if (row.action === "forget") {
      var targets = svc && Array.isArray(svc.targets) ? svc.targets : []
      var target = null
      for (var i = 0; i < targets.length; i++) if (targets[i].id === row.id) target = targets[i]
      var forget = Model.forgetAction(target)
      if (forget) runCliChange(row, forget, Model.copy("settings.clients.forget.label", { "client": row.client }),
        Model.copy("settings.clients.forget.running", { "client": row.client }))
    } else if (row.action === "from_gh") {
      // GitHub (omad-r0to): the gh login's token stored, the row saying so.
      runChange(row, "auth_from_gh", {}, Model.copy("settings.github.from_gh.label"), Model.copy("settings.github.from_gh.running"), false)
    } else if (row.action === "clear") {
      runChange(row, "auth_clear", {}, Model.copy("settings.github.clear.label"), Model.copy("settings.github.clear.running"), false)
    } else if (row.action === "copy_set") {
      // The token goes on standard input in a terminal: the command, copied, said once
      // wl-copy answers.
      var copiedRow = row.key
      if (svc) svc.copyCommand(Model.GITHUB_SET_COMMAND, function(ok) {
        root.copiedText = Model.copyFlash(ok, Model.copy("settings.github.set.copied"))
        root.copiedKey = copiedRow
        copiedTimer.restart()
      })
    } else if (row.action === "open_config") {
      // Everything else: config.toml in the player's editor, the path `config` said,
      // through Omarchy's launcher; a launcher that never started is said in the row until
      // the sheet closes (omad-8c50i.16, omad-8c50i.54). One that started closes the
      // panel, which would cover the editor's window (omad-8c50i.45), unless the sheet
      // closed meanwhile: a closed and reopened panel is not closed by an old answer.
      var sheetFrame = frame
      var opening = startOutcome(row, "")
      if (svc) svc.openInEditor(row.path, function(ok) {
        if (ok) {
          root.endOutcome(opening, "quiet", "")
          if (root.opened) sheetFrame.closePanel()
          return
        }
        root.endOutcome(opening, "failed", Model.copy("settings.other.config_failed"))
      })
    }
  }

  // Row `row`'s box opens in the row, holding its value: the row makes it (its Loader,
  // at once), fills it from editText and gives it the keys.
  function startEditing(row) {
    editError = ""
    editText = row.value === null || row.value === undefined ? "" : String(row.value)
    editOpens = editOpens + 1
    editing = row.key
    if (editField) editField.forceActiveFocus()
    showEdited()
  }

  function stopEditing() {
    if (editing === "") return
    editing = ""
    editError = ""
    editText = ""
    if (opened) keyItem.forceActiveFocus()
  }

  // The edited row brought wholly into view, the cursor on it, once its box has its
  // height (the body lays out after this; a stacked row and a large text zoom are
  // taller): its row calls this again whenever its height changes.
  function showEdited() {
    Qt.callLater(function() {
      if (!root.opened || root.editing === "" || !root.editRow) return
      root.choice = root.editRow.index
      root.showChoice()
    })
  }

  // A click on row `index`. On the row being edited, the keys go back in its box; on any
  // other, the box closes with the value before kept, and that row does what it does.
  function clickRow(index) {
    var row = rows[index]
    if (row && editing !== "" && row.key === editing) {
      if (editField) editField.forceActiveFocus()
      return
    }
    stopEditing()
    choice = index
    choose(index)
  }

  // The box's Enter, and its Save (a folder's Add). A path: a full one or nothing is
  // saved, anything else says what a path is. A client's name: one line of at most 200
  // characters, run as its `config set` (empty brings back the built-in name). A client's
  // folder: added (addFolder).
  function commit() {
    var row = editRow
    if (!row) {
      stopEditing()
      return
    }
    if (row.kind === "folder") {
      addFolder(row)
      return
    }
    if (row.kind === "name") {
      var name = editText.trim()
      if (name.length > 200) {
        editError = Model.copy("settings.clients.name.invalid")
        return
      }
      // Its new name is its success: the row says only a failure, or "Saving…".
      var request = Model.clientNameRequest(row, name)
      stopEditing()
      runChange(row, request.template, request.slots, request.label, "", true)
      return
    }
    var path = Model.typedPath(editText)
    if (path === null) {
      editError = Model.copy("settings.panel.binary.invalid")
      return
    }
    var key = editing
    var before = row.value === null || row.value === undefined ? "" : String(row.value)
    settingRequested(key, path)
    stopEditing()
    // The binary saved: whether it starts, said in its row once omaddons answers through
    // it (omad-8c50i.54). An unchanged value runs nothing new, and says nothing.
    if (key === "binary" && String(path) !== before) checkBinary(row, path)
  }

  // Add a client by its folder (omad-8c50i.55): `targets add` on what the box holds, as a
  // player types or pastes a folder (Model.clientPath, which says why it takes none).
  // Unlike a value's box, this one stays open with its path while the add runs and after
  // a failure, said under it as the row's outcome, so a typo in a long path is corrected
  // and never typed again; it closes once the add worked (the client added, or known
  // already), which the row then says. Enter or Add while the add runs does nothing more;
  // Esc closes the box, and the row still says how the add ended.
  function addFolder(row) {
    if (outcome && outcome.state === "running" && outcome.key === row.key) return
    var checked = Model.clientPath(editText, svc ? svc.home : "")
    if (checked.error !== "") {
      // One line under the box: the path's own problem takes the last add's place.
      if (outcome && outcome.key === row.key) outcome = null
      editError = checked.error
      return
    }
    editError = ""
    var key = row.key
    var box = editOpens
    runChange(row, "targets_add", { "path": checked.path }, Model.copy("addclient.title"), Model.copy("addclient.adding"), false,
      function() { if (root.editing === key && root.editOpens === box) root.stopEditing() })
  }

  // Browse beside the folder's box (omad-8c50i.70): the desktop's folder chooser, the
  // panel stepping aside while it is open, the row saying it waits. A folder picked fills
  // the box and is added as Enter adds it (addFolder), if that box is still open; a
  // cancel leaves the box as it was, with no line; a chooser that never opened says so in
  // the row, and Browse goes for the session (frame.canPick). Ctrl+O in the box does the
  // same; where Browse is not offered it does nothing.
  function browse(row) {
    if (!svc || !frame || !frame.canPick || !row || row.kind !== "folder") return false
    if (svc.pickingFolder || (outcome && outcome.state === "running" && outcome.key === row.key)) return true
    var key = row.key
    var box = editOpens
    var id = startOutcome(row, Model.copy("addclient.browse.waiting"))
    var asked = svc.pickFolder(function(path, how) {
      if (how === "failed") {
        root.endOutcome(id, "failed", Model.copy("addclient.browse.failed"))
        return
      }
      root.endOutcome(id, "cancelled", "")
      if (how !== "" || root.editing !== key || root.editOpens !== box) return
      root.editText = path
      if (root.editField) root.editField.text = path
      root.commit()
    })
    if (!asked) endOutcome(id, "cancelled", "")
    return true
  }

  Repeater {
    objectName: "settingsSections"
    model: root.sections

    Column {
      id: section
      required property var modelData
      width: root.bodyWidth
      spacing: Style.spacing.xs
      bottomPadding: Style.spacing.md

      SectionHeader {
        objectName: "settingsSection"
        width: parent.width
        title: section.modelData.title
        count: ""
        foreground: root.foreground
        dim: root.dim
        fontFamily: root.fontFamily
      }

      // What the section waits for (omaddons' settings being read, or why they weren't).
      PlainLabel {
        objectName: "sectionNote"
        visible: section.modelData.note !== ""
        width: parent.width
        wrapMode: Text.WordWrap
        elide: Text.ElideNone
        color: root.dim
        font.family: root.fontFamily
        font.pixelSize: Style.font.caption
        text: section.modelData.note
      }

      Repeater {
        model: section.modelData.rows

        CursorSurface {
          id: entry
          required property var modelData
          readonly property bool cursored: root.choice === modelData.index
          readonly property bool editingHere: root.editing !== "" && root.editing === modelData.key
          // The sheet's last change, when this row says it (omad-8c50i.54).
          readonly property var said: root.outcomeAt === modelData.index && root.outcome && root.outcome.text !== ""
            ? root.outcome : null
          objectName: "setting_" + modelData.key
          width: section.width
          implicitHeight: lines.implicitHeight + Style.spacing.sm * 2
          hasCursor: cursored
          foreground: root.foreground
          // "Width, 540 px", and what it does (1n2p.40); then what its change said
          // ("Use the gh login. GitHub token stored from the gh login", omad-8c50i.54).
          Accessible.role: Accessible.ListItem
          Accessible.name: modelData.label + (modelData.text ? ", " + modelData.text : "") + (said ? ". " + said.text : "")
          Accessible.description: String(modelData.about || "")

          Component.onCompleted: root.rowItems[modelData.index] = entry
          Component.onDestruction: if (root.rowItems[modelData.index] === entry) delete root.rowItems[modelData.index]
          // Its box opened, or grew: the row is shown whole.
          onHeightChanged: if (editingHere) root.showEdited()

          // Hover moves the choice on real pointer motion, never off a row being edited;
          // one click chooses (§4). Beneath the row's lines, so its box and Save take
          // their own clicks, and a click on the rest of the row comes here.
          MouseArea {
            id: rowArea
            anchors.fill: parent
            hoverEnabled: true
            onPositionChanged: function(mouse) {
              if (root.editing === "") root.hoverChoice(entry.modelData.index, rowArea, mouse)
            }
            onClicked: root.clickRow(entry.modelData.index)
          }

          Column {
            id: lines
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: Style.spacing.lg
            anchors.rightMargin: Style.spacing.lg
            anchors.verticalCenter: parent.verticalCenter
            spacing: Style.spacing.xs

            // The label, the value on its right; where both don't fit (400 px, a large
            // text zoom), the value under the label, so neither is cut (1n2p.39).
            Item {
              id: line
              objectName: "settingLine"
              readonly property bool stacked: label.implicitWidth + value.implicitWidth + Style.spacing.md > width
              width: parent.width
              height: stacked ? label.implicitHeight + (value.visible ? value.implicitHeight : 0)
                : Math.max(label.implicitHeight, value.implicitHeight)

              PlainLabel {
                id: label
                objectName: "settingLabel"
                x: 0
                width: line.stacked ? line.width : Math.max(0, line.width - value.implicitWidth - Style.spacing.md)
                y: line.stacked ? 0 : (line.height - implicitHeight) / 2
                // Stacked, it has the row's width to wrap in, and never elides.
                wrapMode: line.stacked ? Text.WordWrap : Text.NoWrap
                elide: line.stacked ? Text.ElideNone : Text.ElideRight
                color: root.foreground
                font.family: root.fontFamily
                font.pixelSize: Style.font.body
                text: entry.modelData.label
              }

              // The value, "‹ 540 px ›" under the cursor where h and l step it.
              PlainLabel {
                id: value
                objectName: "settingValue"
                x: line.stacked ? 0 : line.width - width
                y: line.stacked ? label.implicitHeight : (line.height - implicitHeight) / 2
                width: line.stacked ? line.width : Math.min(implicitWidth, line.width)
                // Stacked, it wraps too (a path anywhere), never elides.
                wrapMode: line.stacked ? Text.WrapAtWordBoundaryOrAnywhere : Text.NoWrap
                elide: line.stacked ? Text.ElideNone : Text.ElideRight
                visible: !entry.editingHere
                horizontalAlignment: line.stacked ? Text.AlignLeft : Text.AlignRight
                color: root.foreground
                font.family: root.fontFamily
                font.pixelSize: Style.font.body
                font.bold: entry.cursored
                // The marks only where h and l step the value; a row whose command was
                // just copied says so for a moment.
                text: root.copiedKey === entry.modelData.key ? root.copiedText
                  : entry.cursored && ["switch", "integer", "choice"].indexOf(entry.modelData.kind) !== -1
                  ? "‹ " + entry.modelData.text + " ›" : entry.modelData.text
              }
            }

            // The box the row is typed in, with Save, in place of its value: made only
            // for the row being edited (omad-8c50i.41).
            Loader {
              objectName: "settingEditor"
              active: entry.editingHere
              visible: active
              width: parent.width
              sourceComponent: editBox
            }

            // What the box took: why it was not saved.
            AlertLine {
              objectName: "settingError"
              visible: entry.editingHere && root.editError !== ""
              width: parent.width
              foreground: root.foreground
              urgent: root.urgent
              fontFamily: root.fontFamily
              text: root.editError
            }

            // How the sheet's last change goes (omad-8c50i.54): running words dim with no
            // glyph, done beside the accent's check, failed beside the urgent alert.
            AlertLine {
              objectName: "settingOutcome"
              visible: entry.said !== null
              width: parent.width
              marked: !!entry.said && entry.said.state !== "running"
              glyph: !!entry.said && entry.said.state === "ok" ? 0xF05E0 : 0xF0028
              markColor: !!entry.said && entry.said.state === "ok" ? root.accent : root.urgent
              foreground: root.foreground
              urgent: root.urgent
              fontFamily: root.fontFamily
              text: entry.said ? entry.said.text : ""
            }

            // What the cursored row does, and the edited one's whatever the cursor.
            PlainLabel {
              objectName: "settingAbout"
              visible: entry.cursored || entry.editingHere
              width: parent.width
              wrapMode: Text.WordWrap
              elide: Text.ElideNone
              color: root.dim
              font.family: root.fontFamily
              font.pixelSize: Style.font.caption
              text: entry.modelData.about
            }

            // How the box is finished.
            PlainLabel {
              objectName: "settingEditHelp"
              visible: entry.editingHere
              width: parent.width
              wrapMode: Text.WordWrap
              elide: Text.ElideNone
              color: root.dim
              font.family: root.fontFamily
              font.pixelSize: Style.font.caption
              text: entry.editingHere ? Model.editHelp(entry.modelData) : ""
            }
          }
        }
      }
    }
  }

  // A typed row's box and its Save (Add, for a client's folder: Model.editButton), side
  // by side, or the buttons under the box where they don't fit (a narrow panel, a large
  // text zoom). A client's folder also has Browse after Add, where the shell can step
  // aside for the folder chooser (omad-8c50i.70). Its row's Loader makes it; it hands the
  // sheet its box, filled with editText, and takes the keys, so a box a refresh made
  // again holds what was typed and keeps them.
  Component {
    id: editBox

    Item {
      id: box

      readonly property var button: Model.editButton(root.editRow)
      readonly property bool browsable: !!root.editRow && root.editRow.kind === "folder" && !!root.frame && root.frame.canPick
      // The buttons after the box: Save (or Add), then Browse where it shows.
      readonly property real buttonsWidth: save.implicitWidth + (browsable ? Style.spacing.md + browse.implicitWidth : 0)
      readonly property bool stacked: buttonsWidth + Style.spacing.md + Style.space(160) > width
      implicitHeight: stacked ? field.implicitHeight + Style.spacing.xs + save.height
        : Math.max(field.implicitHeight, save.height)

      TextField {
        id: field
        objectName: "settingEdit"
        x: 0
        y: box.stacked ? 0 : (box.height - height) / 2
        width: box.stacked ? box.width : Math.max(0, box.width - box.buttonsWidth - Style.spacing.md)
        foreground: root.foreground
        // Empty is a value too, said in words.
        placeholderText: Model.editPlaceholder(root.editRow)
        // Named by the setting it edits.
        Accessible.role: Accessible.EditableText
        Accessible.name: root.editRow ? String(root.editRow.label) : ""
        onTextChanged: if (root.editField === field) root.editText = text
        Keys.onPressed: function(event) {
          if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            root.commit()
            event.accepted = true
          } else if (event.key === Qt.Key_Escape) {
            root.stopEditing()
            event.accepted = true
          } else if (root.editRow && root.editRow.kind === "folder") {
            // A client's folder is a path box (KEYMAP's "pathbox"): Ctrl+O is Browse.
            var row = Model.keyRow(Model.keyName(event.key, event.text, event.modifiers), "pathbox")
            if (row && row.action === "browse") {
              root.browse(root.editRow)
              event.accepted = true
            }
          }
        }
        Component.onCompleted: {
          text = root.editText
          root.editField = field
          if (root.opened) forceActiveFocus()
        }
        Component.onDestruction: if (root.editField === field) root.editField = null
      }

      // Enter's twin, so the sheet can be finished with the mouse alone.
      Button {
        id: save
        objectName: "settingSave"
        x: box.width - box.buttonsWidth
        y: box.stacked ? field.height + Style.spacing.xs : (box.height - height) / 2
        height: Math.max(implicitHeight, Style.spacing.controlHeight)
        text: box.button.text
        bordered: true
        foreground: root.foreground
        fontFamily: root.fontFamily
        fontSize: Style.font.bodySmall
        Accessible.role: Accessible.Button
        Accessible.name: box.button.name
        onClicked: root.commit()
      }

      // The desktop's folder chooser, after Add (omad-8c50i.70): Ctrl+O's twin.
      Button {
        id: browse
        objectName: "settingBrowse"
        visible: box.browsable
        x: box.width - implicitWidth
        y: save.y
        height: save.height
        text: Model.copy("addclient.browse")
        foreground: root.foreground
        fontFamily: root.fontFamily
        fontSize: Style.font.bodySmall
        Accessible.role: Accessible.Button
        Accessible.name: Model.copy("addclient.browse.named")
        onClicked: root.browse(root.editRow)
      }
    }
  }
}
