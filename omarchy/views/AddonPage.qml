import QtQuick
import Quickshell
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import ".."
import "../ui"
import "../Model.js" as Model

// An addon's page (1n2p.23, design doc §2.4), pushed on the navigation stack by
// frame.openAddon from a list (Updates, Addons, Search) or from another page (a
// dependency): what it is (its TOC's title; its name when that is another; where it
// comes from and who made it, "WowAce by Funkeh"; what its source says of it; then, a
// paragraph below, why its source says nothing more, omad-8c50i.53; its web page, the
// `headerLink` the frame draws at the back row's right end, omad-8c50i.51), one line per
// client (the version installed there and what is waiting, else whether
// the newest release loads there), its release notes, the folders it owns, what it
// needs and what needs it (each a page of its own), and its Lua errors (each client's
// error page). The local facts (`list -v`) show at once; the page's own `info
// --changelog` read, on the network lane and view-bound to this addon, adds the rest
// (Model.addonPage). The cursor walks the client lines; the keys act on the line under
// it, as the Addons view's do on a row: Enter repairs, updates or installs, `u`, `i`,
// `x`, `p`, `r`, `o`; `w` opens its web page, from the back row's button too; `y`
// copies its source, which Search opens, said in the corner toast. `v` opens the
// line's client's Versions (1n2p.24, its own `info --releases` read): the undo of its
// last update, the channel to follow and each release listed, lines the cursor walks
// after the client lines, each previewed in the plan sheet on Enter. Its release notes
// are lines too, after those (omad-z3ur): each folded to its first line but the newest,
// Enter or a click shows all of it. A dependency no client has offers Install it, on the
// cursored client line's client; its Folders say which are gone from disk and which
// clients share them. The keys are Model.KEYMAP's page rows.
Item {
  id: root

  property var frame: null
  // The addon: its name as the list named it, and its ref when the list knew one; or,
  // from Search's pasted ref or link (1n2p.25), only that text, `link`: the page's read
  // resolves it, and its answer names the addon and the ref an install takes (M3-D2).
  property string name: ""
  property string ref: ""
  property string link: ""

  readonly property var svc: frame ? frame.svc : null
  readonly property var statusTargets: svc && Array.isArray(svc.targets) ? svc.targets : []
  readonly property double nowMs: frame ? frame.nowMs : Date.now()
  // What the page reads it by: its ref, else its name, else the pasted text.
  readonly property string query: ref !== "" ? ref : (name !== "" ? name : link)
  // This page's own read, once it answers for this addon.
  readonly property var info: svc && svc.addonInfo && svc.addonInfo.selection && svc.addonInfo.selection.ref === query
    ? svc.addonInfo : null
  // The client whose Versions `v` opened (1n2p.24), "" when they are closed.
  property string versionsFor: ""
  // Versions opened with no line yet, as on a line without the addon until its releases
  // land (omad-8c50i.81): the cursor's line then, so their first line takes the cursor
  // once they land, unless the player moved it meanwhile; -1 when nothing waits.
  property int versionsFrom: -1
  onPageChanged: if (versionsFrom >= 0) Qt.callLater(firstVersionsLine)
  // The release notes Enter or a click folded or unfolded, by version (omad-z3ur): the
  // newest starts unfolded, every other folded to its first line.
  property var notesOpen: ({})
  readonly property var page: Model.addonPage({ "name": name, "ref": ref, "link": link, "lists": svc ? svc.lists : null,
    "info": info ? info.data : null, "reading": !!info && !info.data && !info.failed, "failed": info ? info.failed : "",
    "errors": svc ? svc.errors : null, "history": svc ? svc.history : null, "statusTargets": statusTargets, "nowMs": nowMs,
    "versionsFor": versionsFor, "releasesRead": svc ? svc.addonReleases : null, "notesOpen": notesOpen,
    "statusWarnings": svc && Array.isArray(svc.statusWarnings) ? svc.statusWarnings : [] })
  // The lines the cursor walks: the client lines (the frame's `o` opens the one under
  // it), then the open Versions' lines, then the release notes.
  readonly property var rows: page.lines
  readonly property int rowCount: rows.length
  readonly property bool typing: false
  // The page's own button on the frame's back row, at its right end (omad-8c50i.51):
  // Web page, when its source has one; a click runs the page's `web` key, as `w` does.
  readonly property var headerLink: page.homepage !== ""
    ? { "text": Model.copy("page.web"), "tooltip": Model.withKey(Model.copy("page.web"), "web", "page") } : null
  // More on {host} shows after What's new, for what the CLI cut (omad-8c50i.42), and
  // under the sentence when nothing is newer (omad-8c50i.52); `m` opens it only then.
  readonly property bool moreShown: !!page.moreLink && (page.notes.length > 0 || page.state === "")
  property string askedFor: ""
  // The line under the cursor, null when the cursor is off: what Install it acts on.
  readonly property var cursoredLine: !!frame && frame.cursorActive ? lineAt(frame.cursor) : null

  readonly property color foreground: frame ? frame.foreground : Commons.Color.foreground
  readonly property color dim: frame ? frame.dim : Qt.darker(foreground, 1.55)
  readonly property color urgent: frame ? frame.urgent : Commons.Color.urgent
  readonly property color accent: frame ? frame.accent : Commons.Color.accent
  readonly property string fontFamily: frame ? frame.fontFamily : Style.font.family
  readonly property bool canChange: !!frame && frame.canAct && !frame.busy

  implicitHeight: column.implicitHeight

  function rowItem(i) {
    var clients = page.clients.length
    var versions = page.versions.lines.length
    if (i < clients) return lineRepeater.itemAt(i)
    return i < clients + versions ? versionRepeater.itemAt(i - clients) : noteRepeater.itemAt(i - clients - versions)
  }

  // The read, once the frame has handed the page its addon (its props come after the
  // page is made, one by one: callLater asks once for the last of them). A page the frame
  // hands another addon (a dependency's, and back) starts as a new one: Versions closed,
  // notes folded.
  onQueryChanged: Qt.callLater(root.ask)
  onSvcChanged: Qt.callLater(root.ask)
  Component.onCompleted: Qt.callLater(root.ask)
  Component.onDestruction: if (svc) svc.clearAddonInfo()
  function ask() {
    if (!svc || query === "" || askedFor === query) return
    if (askedFor !== "") {
      versionsFor = ""
      notesOpen = ({})
    }
    askedFor = query
    // A read the full network lane could not take (omad-xyip6.19): the page says so
    // where it would say "Reading about it…" (the service's `failed`), and the panel too.
    if (svc.readAddonInfo(query, name) === false && frame) frame.laneFull()
    // Its changes come from History's read, made once if nothing read it yet (local).
    if (!svc.history && typeof svc.readHistory === "function") svc.readHistory()
  }

  function lineAt(cursor) {
    return cursor >= 0 && cursor < rows.length ? rows[cursor] : null
  }

  function handleKey(name, cursor) {
    var line = lineAt(cursor)
    // A release note (omad-z3ur): Enter shows all of it or folds it. The line keys below
    // find no client on it and do nothing; `w` and `y` act on the page as anywhere.
    if (name === "enter" && line && line.kind === "note") return toggleNote(line)
    if (name === "enter") {
      // A Versions line: its undo, channel or version, previewed in the plan sheet.
      if (line && line.kind) run(line.request)
      else if (line && line.primary === "install") install(line)
      else if (line && line.primary !== "") run(Model.rowAction(line.row, line.primary))
      return true
    }
    if (name === "versions") return toggleVersions(line)
    if (name === "update") {
      if (line && line.row && line.row.updateAvailable) run(Model.rowAction(line.row, "update"))
      return true
    }
    if (name === "install") {
      if (line && line.primary === "install") install(line)
      return true
    }
    if (name === "remove") {
      if (line && line.row) run(Model.rowAction(line.row, "remove"))
      return true
    }
    if (name === "pin") {
      if (line && line.row) run(Model.rowAction(line.row, "pin"))
      return true
    }
    if (name === "restore") {
      if (line && line.installed) frame.restoreFrom(line.target, page.name, line.row ? line.row.restore : null)
      return true
    }
    // A key with nothing to act on here says why (UX-11, omad-8c50i.51).
    if (name === "web") {
      if (page.homepage !== "") openWeb(page.homepage)
      else if (frame) frame.keyNote = Model.keyNothing("web", "page")
      return true
    }
    // `m`: More on {host}, where it shows, as its click does (omad-8c50i.84).
    if (name === "more") {
      if (moreShown) openWeb(page.moreUrl)
      else if (frame) frame.keyNote = Model.keyNothing("more", "page")
      return true
    }
    if (name === "copy") {
      if (!copyRef() && frame) frame.keyNote = Model.keyNothing("copy", "page")
      return true
    }
    return false
  }

  // `action.addon`, where it names one, is the page's name for a failure's words
  // (omad-8c50i.85): Versions' install of one version takes a ref, not a name.
  function run(action) {
    if (!canChange || !action) return false
    return frame.report(svc.run(action.template, action.slots, action.label, action.shown, undefined, undefined,
      typeof action.addon === "string" ? action.addon : undefined))
  }

  // `v` (1n2p.24): the client line's Versions, its releases read once for this ref while
  // the page is open; `v` again on that client's line or one of its Versions' lines
  // closes them, the cursor back on the client's line. A line that offers no Versions
  // (nothing to choose there, omad-8c50i.49) opens nothing, reads nothing, and says why.
  // The releases are the line's own build's (omad-8c50i.59), else the page's ref's.
  function toggleVersions(line) {
    // A page no one names offers them too, by ref (omad-8c50i.80): each line's own actions
    // say whether it does.
    if (!line || line.kind === "note" || !svc || page.ref === "") return false
    if (versionsFor !== "" && (line.kind || line.target === versionsFor)) {
      var at = page.clients.map(function(c) { return c.target }).indexOf(versionsFor)
      versionsFor = ""
      versionsFrom = -1
      if (at >= 0) select(at)
      return true
    }
    if (!(line.actions || []).some(function(a) { return a.name === "versions" })) {
      if (frame) frame.keyNote = Model.keyNothing("versions", "page")
      return true
    }
    versionsFor = line.target
    // Not taken by the full network lane: said under their heading and by the panel;
    // `v` closing and opening them asks again (omad-xyip6.19).
    if (svc.readAddonReleases(line.ref || page.ref, page.name || page.title) === false) frame.laneFull()
    // Brought into view at once, laid out first: the cursor on their first line (as a
    // key's move brings it), else their heading while the releases are read, and their
    // first line once they land (firstVersionsLine).
    column.forceLayout()
    frame.layoutContent()
    versionsFrom = -1
    if (page.versions.lines.length > 0) frame.moveCursor(page.versions.lines[0].index)
    else {
      versionsFrom = frame.cursorActive ? frame.cursor : -1
      frame.showItem(versionsState.visible ? versionsState : versionsHeader)
    }
    return true
  }

  // The releases' answer for Versions that opened with no line (omad-8c50i.81): their
  // first line takes the cursor, in view, if it is still on the line they opened from
  // and this page is the one shown; then nothing waits, so a later read moves nothing.
  // An answer with no line (a failed read, none listed) ends the wait too.
  function firstVersionsLine() {
    if (versionsFrom < 0) return
    if (versionsFor === "" || page.versions.target !== versionsFor) {
      versionsFrom = -1
      return
    }
    if (page.versions.lines.length === 0) {
      if (page.versions.state !== "reading") versionsFrom = -1
      return
    }
    var from = versionsFrom
    versionsFrom = -1
    if (!frame || frame.current !== root || !frame.cursorActive || frame.cursor !== from) return
    column.forceLayout()
    frame.layoutContent()
    frame.moveCursor(page.versions.lines[0].index)
  }

  // Install here: the client line's client, previewed as Search's install is. The ref is
  // that client's own build (omad-8c50i.59), else the list's or the read's, never a
  // pasted link's text. Its label, display text only, names the addon as the page does
  // when no one names it (omad-8c50i.80).
  function install(line) {
    if (!canChange || page.ref === "") return false
    // The same name for its failure's words (omad-8c50i.85).
    return frame.report(svc.run("install", { "target": line.target, "ref": line.ref || page.ref },
      Model.copy("activity.label.install", { "addon": page.name || page.title }), [], undefined, undefined,
      String(page.name || page.title || "")))
  }

  // Install it, beside a missing dependency (omad-z3ur): on the cursored client line's
  // client only, previewed in the plan sheet; with no such line nothing runs, and the
  // panel says to choose one.
  function installDependency(dependency) {
    var request = Model.dependencyInstall(cursoredLine, dependency)
    if (!request.action) {
      if (frame) frame.keyNote = request.note
      return false
    }
    return run(request.action)
  }

  // A release note folded to its first line, or shown whole (omad-z3ur).
  function toggleNote(line) {
    if (!line.foldable) return false
    var open = Object.assign({}, notesOpen)
    open[line.version] = line.folded
    notesOpen = open
    return true
  }

  // The browser opens a window of its own, so the panel closes as soon as it is launched
  // (omad-8c50i.45); an unsafe or empty URL launches nothing and closes nothing. One line:
  // the security scan wants the guard on the launch's own line.
  function openWeb(url) {
    if (Model.isSafeUrl(url)) { Quickshell.execDetached(["omarchy-launch-browser", url]); if (frame) frame.closePanel() }
  }

  // `y`: the addon's source (its ref, which Search's box opens), copied through wl-copy's
  // standard input; whether there was one to copy. Once wl-copy answers, the corner toast
  // says what was copied and what it is for, never the ref itself (omad-8c50i.51), as the
  // error page flashes its report.
  function copyRef() {
    if (!svc || page.ref === "") return false
    var said = Model.refCopied(page.name, page.ref)
    var shown = frame
    return svc.copyCommand(page.ref, function(ok) {
      if (shown) shown.flash(Model.copyFlash(ok, said), ok)
    })
  }

  function select(index) {
    frame.cursor = index
    frame.cursorActive = true
  }

  // A Lua error line: that client's error page, as the Errors view opens it.
  function openErrors(entry) {
    var rows = Model.errorRows(Model.errorSections(svc ? svc.errors : null, statusTargets, "", nowMs, svc ? svc.lists : null))
    var row = rows.filter(function(r) { return r.key === entry.key })[0] || null
    if (!row) return false
    return frame.push({ "title": page.name, "component": errorPageComponent, "kind": "error", "props": { "rowKey": row.key, "initial": row } })
  }

  Component {
    id: errorPageComponent
    ErrorPage {}
  }

  Column {
    id: column
    width: root.width
    spacing: Style.spacing.md

    // ---- what it is
    Column {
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
        text: root.page.title
      }

      // Its name, when its TOC's title is another; never an empty line, as on a pasted
      // source's page no record or catalog names (omad-8c50i.75).
      PlainLabel {
        objectName: "pageName"
        visible: root.page.name !== "" && root.page.title !== root.page.name
        width: parent.width
        color: root.dim
        font.family: root.fontFamily
        font.pixelSize: Style.font.caption
        text: root.page.name
      }

      // Where it comes from and who made it, then popularity and its last change
      // ("WowAce by Funkeh", "GitHub by Tercio · 12 stars · updated 2 days ago").
      PlainLabel {
        objectName: "pageFacts"
        visible: text !== ""
        width: parent.width
        wrapMode: Text.WordWrap
        color: root.dim
        font.family: root.fontFamily
        font.pixelSize: Style.font.caption
        text: [root.page.byline, root.page.facts].filter(function(p) { return p !== "" }).join(" · ")
      }

      PlainLabel {
        objectName: "pageSummary"
        visible: root.page.summary !== ""
        width: parent.width
        wrapMode: Text.WordWrap
        color: root.foreground
        font.family: root.fontFamily
        font.pixelSize: Style.font.caption
        text: root.page.summary
      }

      // A paragraph before the note below (the header's own xs either side, and md
      // between), so it never runs on from the dim byline when there is no description
      // between them (omad-8c50i.53).
      Item {
        objectName: "pageStateGap"
        visible: pageState.visible
        width: 1
        height: Style.spacing.md
      }

      // Reading about it, why that failed, or why its source says nothing more.
      // A failed read beside the alert glyph; reading, or why nothing more, dim.
      AlertLine {
        id: pageState
        objectName: "pageState"
        visible: text !== ""
        width: parent.width
        marked: root.page.state === "failed"
        foreground: root.foreground
        dim: root.dim
        urgent: root.urgent
        fontFamily: root.fontFamily
        text: root.page.state === "reading" ? Model.copy("page.reading")
          : (root.page.state === "failed" ? Model.copy("page.failed", { "why": root.page.failed }) : root.page.why)
      }
    }

    // ---- one line per client: the cursor's rows
    SectionHeader {
      objectName: "clientsHeader"
      width: parent.width
      title: Model.copy("page.section.clients")
      foreground: root.foreground
      dim: root.dim
      fontFamily: root.fontFamily
    }

    Repeater {
      id: lineRepeater
      objectName: "clientLines"
      // The client lines alone: the Versions' lines have a Repeater of their own below.
      model: root.page.clients

      AddonRow {
        required property var modelData
        required property int index
        objectName: "clientLine_" + modelData.target
        width: column.width
        title: modelData.client
        meta: modelData.meta
        chips: modelData.chips
        band: modelData.band
        actions: modelData.actions
        cursored: !!root.frame && root.frame.cursorActive && root.frame.cursor === index
        inert: !root.canChange
        foreground: root.foreground
        dim: root.dim
        urgent: root.urgent
        accent: root.accent
        fontFamily: root.fontFamily
        pointerGate: root.frame ? root.frame.pointerGate : null
        onHovered: root.select(index)
        // One click is Enter (§4, 1n2p.15): the line's change, previewed first.
        onActivated: {
          root.select(index)
          root.handleKey("enter", index)
        }
        onAction: function(name) {
          root.select(index)
          root.handleKey(name, index)
        }
      }
    }

    // ---- its Versions on one client (1n2p.24): `v` on a client line
    SectionHeader {
      id: versionsHeader
      objectName: "versionsHeader"
      visible: root.page.versions.open
      width: parent.width
      title: Model.copy("page.section.versions", { "client": root.page.versions.client })
      foreground: root.foreground
      dim: root.dim
      fontFamily: root.fontFamily
    }

    // Listing them, why that failed, or why its source lists none.
    AlertLine {
      id: versionsState
      objectName: "versionsState"
      visible: root.page.versions.open && text !== ""
      width: parent.width
      marked: root.page.versions.state === "failed"
      foreground: root.foreground
      dim: root.dim
      urgent: root.urgent
      fontFamily: root.fontFamily
      text: root.page.versions.state === "reading" ? Model.copy("page.versions.reading")
        : (root.page.versions.state === "failed" ? Model.copy("page.versions.failed", { "why": root.page.versions.failed })
          : root.page.versions.why)
    }

    Repeater {
      id: versionRepeater
      objectName: "versionLines"
      model: root.page.versions.lines

      AddonRow {
        required property var modelData
        objectName: "versionLine_" + modelData.key
        width: column.width
        title: modelData.title
        meta: modelData.meta
        chips: modelData.chips
        band: modelData.band
        actions: modelData.actions
        cursored: !!root.frame && root.frame.cursorActive && root.frame.cursor === modelData.index
        inert: !root.canChange
        foreground: root.foreground
        dim: root.dim
        urgent: root.urgent
        accent: root.accent
        fontFamily: root.fontFamily
        pointerGate: root.frame ? root.frame.pointerGate : null
        onHovered: root.select(modelData.index)
        // One click is Enter: the line's undo, channel or version, previewed first.
        onActivated: {
          root.select(modelData.index)
          root.handleKey("enter", modelData.index)
        }
        onAction: function(name) {
          root.select(modelData.index)
          root.handleKey(name, modelData.index)
        }
      }
    }

    // ---- its release notes, newest first
    SectionHeader {
      objectName: "notesHeader"
      visible: root.page.notes.length > 0 || root.page.state === ""
      width: parent.width
      title: Model.copy("page.section.notes")
      foreground: root.foreground
      dim: root.dim
      fontFamily: root.fontFamily
    }

    // Without newer notes, why (omad-8c50i.52): nothing newer than the installed release,
    // or the CLI's reason for none ("Its source has no release notes.").
    PlainLabel {
      objectName: "notesNone"
      visible: root.page.notesNone !== "" && root.page.state === "" && !!root.info
      width: parent.width
      color: root.dim
      font.family: root.fontFamily
      font.pixelSize: Style.font.caption
      text: root.page.notesNone
    }

    // Each release a line the cursor walks (omad-z3ur): folded to its first line but the
    // newest; Enter or a click shows all of it, or folds it again.
    Repeater {
      id: noteRepeater
      objectName: "notes"
      model: root.page.notes

      CursorSurface {
        id: note
        required property var modelData
        readonly property bool cursored: !!root.frame && root.frame.cursorActive && root.frame.cursor === modelData.index
        objectName: "note_" + modelData.key
        width: column.width
        implicitHeight: noteColumn.implicitHeight + Style.spacing.sm * 2
        hasCursor: cursored
        foreground: root.foreground
        accent: root.accent
        Accessible.role: Accessible.ListItem
        Accessible.name: modelData.title + ", " + modelData.shown
        Accessible.description: modelData.hint

        Column {
          id: noteColumn
          anchors.left: parent.left
          anchors.right: parent.right
          anchors.leftMargin: Style.spacing.lg
          anchors.rightMargin: Style.spacing.lg
          anchors.verticalCenter: parent.verticalCenter
          spacing: Style.spacing.xs

          Item {
            width: parent.width
            implicitHeight: Math.max(noteTitle.implicitHeight, noteHint.implicitHeight)

            PlainLabel {
              id: noteTitle
              objectName: "noteTitle"
              anchors.left: parent.left
              anchors.right: noteHint.visible ? noteHint.left : parent.right
              anchors.rightMargin: Style.spacing.md
              color: root.foreground
              font.family: root.fontFamily
              font.pixelSize: Style.font.caption
              font.bold: true
              text: note.modelData.title
            }

            // Its fold, on the cursored line only: what Enter does to it.
            PlainLabel {
              id: noteHint
              objectName: "noteHint"
              visible: note.cursored && note.modelData.hint !== ""
              anchors.right: parent.right
              width: visible ? implicitWidth : 0
              elide: Text.ElideNone
              color: root.dim
              font.family: root.fontFamily
              font.pixelSize: Style.font.caption
              text: note.modelData.hint
            }
          }

          PlainLabel {
            objectName: "noteText"
            width: parent.width
            wrapMode: Text.WordWrap
            color: root.dim
            font.family: root.fontFamily
            font.pixelSize: Style.font.caption
            text: note.modelData.shown
          }
        }

        // Hover moves the cursor (through the frame's PointerMoveGate); one click folds or
        // unfolds it, as Enter does.
        MouseArea {
          id: noteArea
          anchors.fill: parent
          hoverEnabled: true
          onPositionChanged: function(mouse) {
            if (!root.frame || root.frame.pointerGate.moved(noteArea, mouse)) root.select(note.modelData.index)
          }
          onClicked: {
            root.select(note.modelData.index)
            root.handleKey("enter", note.modelData.index)
          }
        }
      }
    }

    // What's new ends with the release page, for what the CLI itself cut: "More on
    // GitHub" (omad-8c50i.42), as the Updates row's notes do. With nothing newer it is
    // where the older notes are (omad-8c50i.52), so it shows under the sentence too.
    Button {
      objectName: "notesLink"
      visible: root.moreShown
      text: root.page.moreLink || ""
      // A button's label is its words; its tooltip names the key (omad-8c50i.84).
      tooltipText: Model.withKey(root.page.moreLink || "", "more", "page")
      Accessible.role: Accessible.Link
      Accessible.name: text
      bordered: true
      foreground: root.foreground
      fontFamily: root.fontFamily
      fontSize: Style.font.caption
      onClicked: root.openWeb(root.page.moreUrl)
    }

    // ---- what it owns, needs and throws
    SectionHeader {
      objectName: "foldersHeader"
      visible: root.page.folders.length > 0
      width: parent.width
      title: Model.copy("page.section.folders")
      foreground: root.foreground
      dim: root.dim
      fontFamily: root.fontFamily
    }

    Repeater {
      objectName: "folders"
      model: root.page.folders

      Column {
        required property var modelData
        width: column.width
        spacing: Style.spacing.xs

        PlainLabel {
          width: parent.width
          wrapMode: Text.WordWrap
          color: root.foreground
          font.family: root.fontFamily
          font.pixelSize: Style.font.caption
          text: modelData.client + ": " + modelData.folders.join(", ")
        }

        PlainLabel {
          visible: modelData.leftOut.length > 0
          width: parent.width
          wrapMode: Text.WordWrap
          color: root.dim
          font.family: root.fontFamily
          font.pixelSize: Style.font.caption
          text: Model.copy("page.folders.left_out", { "client": modelData.client, "folders": modelData.leftOut.join(", ") })
        }

        // Its folders gone from disk (omad-z3ur): words in the foreground beside the
        // alert glyph, never in the urgent colour (§5.1).
        AlertLine {
          objectName: "foldersMissing"
          visible: modelData.missingText !== ""
          width: parent.width
          marked: true
          foreground: root.foreground
          dim: root.dim
          urgent: root.urgent
          fontFamily: root.fontFamily
          text: modelData.missingText
        }

        // The clients that see these folders too: they share this client's AddOns folder.
        PlainLabel {
          objectName: "foldersShared"
          visible: modelData.sharedText !== ""
          width: parent.width
          wrapMode: Text.WordWrap
          color: root.dim
          font.family: root.fontFamily
          font.pixelSize: Style.font.caption
          text: modelData.sharedText
        }
      }
    }

    // A dependency, and what needs it: each a page of its own.
    Repeater {
      objectName: "links"
      model: [{ "id": "needs", "names": root.page.needs }, { "id": "needed_by", "names": root.page.neededBy.map(function(n) { return { "name": n, "installed": true } }) }]

      Column {
        id: linkGroup
        required property var modelData
        visible: modelData.names.length > 0
        width: column.width
        spacing: Style.spacing.xs

        SectionHeader {
          width: parent.width
          title: Model.copy("page.section." + linkGroup.modelData.id)
          foreground: root.foreground
          dim: root.dim
          fontFamily: root.fontFamily
        }

        Flow {
          objectName: "links_" + linkGroup.modelData.id
          width: parent.width
          spacing: Style.spacing.sm

          Repeater {
            model: linkGroup.modelData.names

            Row {
              id: entry
              required property var modelData
              // A dependency no client has (omad-z3ur): Install it beside its link.
              readonly property bool installable: linkGroup.modelData.id === "needs" && !modelData.installed
              spacing: Style.spacing.xs

              Button {
                objectName: "link_" + entry.modelData.name
                text: entry.modelData.installed ? entry.modelData.name : Model.copy("page.needs.missing", { "name": entry.modelData.name })
                // Each opens its own page. A missing one says so in words, beside the
                // alert glyph, in an urgent border: urgent is a mark's colour, never
                // text's (§5.1, 1n2p.40).
                iconText: entry.modelData.installed ? "" : String.fromCodePoint(0xF0028)
                Accessible.role: Accessible.Link
                Accessible.name: text
                foreground: root.foreground
                bordered: true
                fontFamily: root.fontFamily
                fontSize: Style.font.bodySmall
                onClicked: root.frame.openAddon(entry.modelData.name, "")

                Rectangle {
                  objectName: "missingBorder"
                  visible: !entry.modelData.installed
                  anchors.fill: parent
                  color: "transparent"
                  radius: Style.cornerRadius
                  border.width: 1
                  border.color: root.urgent
                }
              }

              // On the cursored client line's client, named on the button; with no such
              // line the panel says to choose one, and nothing runs.
              Button {
                objectName: "installDependency_" + entry.modelData.name
                visible: entry.installable
                readonly property var request: Model.dependencyInstall(root.cursoredLine, entry.modelData.name)
                text: request.text
                opacity: request.action && root.canChange ? 1.0 : 0.45
                Accessible.role: Accessible.Button
                Accessible.name: text
                foreground: root.foreground
                bordered: true
                fontFamily: root.fontFamily
                fontSize: Style.font.bodySmall
                onClicked: root.installDependency(entry.modelData.name)
              }
            }
          }
        }
      }
    }

    SectionHeader {
      objectName: "errorsHeader"
      visible: root.page.errors.length > 0
      width: parent.width
      title: Model.copy("page.section.errors")
      foreground: root.foreground
      dim: root.dim
      fontFamily: root.fontFamily
    }

    Flow {
      objectName: "errors"
      visible: root.page.errors.length > 0
      width: parent.width
      spacing: Style.spacing.sm

      Repeater {
        model: root.page.errors

        Button {
          required property var modelData
          objectName: "errorsOn_" + modelData.target
          text: modelData.text
          // U+F00E4 nf-md-bug (§5.4), its words in the foreground, in an urgent border
          // (§5.1, 1n2p.40).
          iconText: String.fromCodePoint(0xF00E4)
          Accessible.role: Accessible.Link
          Accessible.name: text
          foreground: root.foreground
          bordered: true
          fontFamily: root.fontFamily
          fontSize: Style.font.bodySmall
          onClicked: root.openErrors(modelData)

          Rectangle {
            objectName: "errorsBorder"
            anchors.fill: parent
            color: "transparent"
            radius: Style.cornerRadius
            border.width: 1
            border.color: root.urgent
          }
        }
      }
    }

    // Its newest changes, from History's read (1n2p.30): each opens its change's page,
    // with that change's undo.
    SectionHeader {
      objectName: "changesHeader"
      visible: root.page.changes.length > 0
      width: parent.width
      title: Model.copy("page.section.changes")
      foreground: root.foreground
      dim: root.dim
      fontFamily: root.fontFamily
    }

    Flow {
      objectName: "changes"
      visible: root.page.changes.length > 0
      width: parent.width
      spacing: Style.spacing.sm

      Repeater {
        model: root.page.changes

        Button {
          required property var modelData
          required property int index
          objectName: "change_" + index
          text: modelData.text
          Accessible.role: Accessible.Link
          Accessible.name: text
          foreground: modelData.state === "undone" ? root.dim : root.foreground
          bordered: true
          fontFamily: root.fontFamily
          fontSize: Style.font.bodySmall
          onClicked: root.frame.openChange(modelData.key, modelData.title)
        }
      }
    }
  }
}
