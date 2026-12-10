// What the panel's views show (design doc §2, §7): History, the panel frame, the key
// map, the Updates and Installed rows, colours, the Addons view's row, the addon page,
// the Errors view with Search's rows, Backups with the restore chooser, the bar
// button (its state, tooltip and screen reader's words), the activity bar, the views'
// states with the Addons view's rows, and an undo's sheet's words. Pure
// functions over reduced envelopes, as in Model.js. Nothing here builds an argv: a
// request a view builds (`{template, slots}`) goes through Model.buildArgv like every
// other, and an argv the CLI printed is passed on only as the classifier in Model.js
// left it.
//
// The third of the model's four files (Model.js says how they fit): it imports
// Shared.js and names its helpers again, and Model.js names each of these again, so QML
// still reads `Model.addonPage`. Each section came here whole from Model.js
// (omad-widget-plugin-3bcbh.1), but for three of the key map's: forgetAction,
// addonsDirArgv and configEditorArgv stay in Model.js, beside the argv rules they use.
// The bar button's came later, whole but for barStaleAfterMs (omad-8c50i.63). The
// last three came to give Model.js room under its budget (omad-xro11), each but for
// what reads Model.js's own rules: the activity's request and start, viewState, and the
// undo sheet itself; and notesFor, whose words the copy guard's allowlist names in
// Model.js.
//
// No `.pragma`: each importer gets its own copy. Engine-neutral JavaScript only (no QML
// globals, ES2017 at most, `var`/`function`), so Qt's V4 and bun behave alike. bun loads
// it through tests/load.js, which gives its top-level names as QML's `.import` does.
.import "Shared.js" as Shared

// Shared.js's names, again.
var COPY = Shared.COPY
var ERROR_WORDS = Shared.ERROR_WORDS
var WARNING_WORDS = Shared.WARNING_WORDS
var copy = Shared.copy
var RELEASE_ID_PATTERN = Shared.RELEASE_ID_PATTERN
var RELEASE_ID_MAX_CHARS = Shared.RELEASE_ID_MAX_CHARS
var REVISION_PATTERN = Shared.REVISION_PATTERN
var VERSION_PATTERN = Shared.VERSION_PATTERN
var CHANNELS = Shared.CHANNELS
var LABEL_MAX_CHARS = Shared.LABEL_MAX_CHARS
var envelopeOk = Shared.envelopeOk
var plural = Shared.plural
var joinNames = Shared.joinNames
var num = Shared.num
var str = Shared.str
var strOrNull = Shared.strOrNull
var stringList = Shared.stringList
var INSTANT_PATTERN = Shared.INSTANT_PATTERN
var instantMs = Shared.instantMs
var sinceText = Shared.sinceText
var listOf = Shared.listOf
var isSafeHost = Shared.isSafeHost
var isSafeUrl = Shared.isSafeUrl
var dateText = Shared.dateText
var clockText = Shared.clockText
var SOURCE_WORDS = Shared.SOURCE_WORDS
var filterMatches = Shared.filterMatches
var NOTES_MAX_CHARS = Shared.NOTES_MAX_CHARS
var MORE_HOSTS = Shared.MORE_HOSTS
var nonEmpty = Shared.nonEmpty
var asciiLower = Shared.asciiLower
var shownOf = Shared.shownOf
var possessive = Shared.possessive
var sheetClient = Shared.sheetClient
var clientNames = Shared.clientNames
var changeWord = Shared.changeWord
var SHEET_GLYPHS = Shared.SHEET_GLYPHS
var SHEET_URGENT = Shared.SHEET_URGENT
var sheetEffect = Shared.sheetEffect
var sourceWords = Shared.sourceWords
var placedOf = Shared.placedOf

// ------------------------------------------------------------------ History (1n2p.30)

// How many changes History reads, as COMMANDS.history asks for them: `-v` lists every
// addon a change touched, so 100 lines stay under WIDGET_OUTPUT_MAX_BYTES at worst
// (tests/omarchy_widget.rs, the output cap), where 200 would not.
var HISTORY_LIMIT = 100
// The kinds undo never reverts (README `undo`): a backup, and a settings change.
var HISTORY_FIXED = ["backup", "config", "target", "auth", "export", "dismiss", "widget", "skill"]
// What Ctrl+Z says on a change undo never reverts (README `undo`), by kind: where it is
// changed back, and whether its page says it too. A backup and an export changed
// nothing to undo, so their pages say nothing about it (omad-8c50i.64).
var HISTORY_FIXED_WHY = {
  "backup": ["history.why.backup", false], "export": ["history.why.export", false],
  "config": ["history.why.config", true], "target": ["history.why.target", true],
  "auth": ["history.why.auth", true], "dismiss": ["history.why.dismiss", true],
  "widget": ["history.why.widget", true], "skill": ["history.why.skill", true] }
// The kinds whose lines name the addons they changed, and so a title that counts them.
var HISTORY_ADDON_KINDS = ["install", "update", "remove", "adopt", "sync"]
// What a `skip` transaction does to an addon's marks (README `history -v`).
var HISTORY_SKIP_CHANGES = ["skip_marked", "skip_cleared", "skip_changed"]

function historyRef(t) {
  return t && typeof t === "object" ? { "id": str(t.id), "key": str(t.key) } : null
}

// The version labels of an item's skip notes (`skips_marked`, `skips_cleared`), each once.
function skipVersions(notes) {
  var out = []
  var list = Array.isArray(notes) ? notes : []
  for (var i = 0; i < list.length; i++) {
    var version = list[i] && typeof list[i] === "object" ? str(list[i].version) : ""
    if (version !== "" && out.indexOf(version) === -1) out.push(version)
  }
  return out
}

// `history -v --limit 200`'s envelope as History's model: `{failed, entries, truncated,
// skipped}`, each entry one transaction as `history` gives it, newest first. `skipped`:
// lines `history` could not read (`history_lines_skipped`), which it leaves out.
function reduceHistory(env) {
  if (!envelopeOk(env) || !env.ok || !env.data || typeof env.data !== "object") {
    return { "failed": !!env && typeof env === "object", "entries": [], "truncated": false, "skipped": false }
  }
  var lines = Array.isArray(env.data.entries) ? env.data.entries : []
  var entries = []
  for (var i = 0; i < lines.length; i++) {
    var l = lines[i]
    if (!l || typeof l !== "object" || str(l.tx) === "") continue
    var refs = [historyRef(l.target)].concat(Array.isArray(l.targets) ? l.targets.map(historyRef) : [])
    // A restore's backup: the one its `wtf` or `saved_variables` op put files back from.
    var ops = Array.isArray(l.ops) ? l.ops : []
    var restored = ""
    for (var o = 0; o < ops.length && restored === ""; o++) if (ops[o] && typeof ops[o].backup === "string") restored = ops[o].backup
    entries.push({
      "restoredFrom": restored,
      "tx": str(l.tx), "run": strOrNull(l.run), "kind": str(l.kind), "at": str(l.at), "actor": str(l.actor),
      "reason": strOrNull(l.reason), "reverts": strOrNull(l.reverts), "plan": strOrNull(l.plan),
      "targets": refs.filter(function(t) { return !!t && t.id !== "" }),
      "items": (Array.isArray(l.items) ? l.items : []).filter(function(item) { return item && typeof item === "object" }).map(function(item) {
        return { "addon": strOrNull(item.addon), "change": str(item.change), "folders": num(item.folders),
          "moved": historyMoved(ops, item.addon),
          "from": strOrNull(item.from_version), "to": strOrNull(item.to_version),
          "skipsMarked": skipVersions(item.skips_marked), "skipsCleared": skipVersions(item.skips_cleared) }
      }),
      "linked": historyLinked(l.linked_errors),
      "backup": l.backup && typeof l.backup === "object" ? { "id": str(l.backup.id), "kind": str(l.backup.kind) } : null
    })
  }
  var codes = Array.isArray(env.warnings) ? env.warnings.map(function(w) { return w && typeof w === "object" ? str(w.code) : "" }) : []
  return { "failed": false, "entries": entries, "truncated": env.data.truncated === true,
    "skipped": codes.indexOf("history_lines_skipped") !== -1 }
}

// The addons whose Lua errors began after a change and are linked to it (RG-64): a line's
// `linked_errors` as `{addon, errors, confidence}` each; null where the line has none to
// read. An order in time, never a cause.
function historyLinked(list) {
  if (!Array.isArray(list)) return null
  return list.filter(function(l) { return l && typeof l === "object" && str(l.addon) !== "" }).map(function(l) {
    return { "addon": str(l.addon), "errors": num(l.errors), "confidence": str(l.confidence) }
  })
}

// Several lines' links as one list: each addon once, its errors added up and its highest
// confidence, the most confident first, then by name.
function historyLinks(lines) {
  var byAddon = {}
  var out = []
  lines.forEach(function(line) {
    (line.linked || []).forEach(function(l) {
      var key = "addon:" + l.addon
      if (!byAddon.hasOwnProperty(key)) {
        byAddon[key] = { "addon": l.addon, "errors": 0, "confidence": l.confidence }
        out.push(byAddon[key])
      }
      byAddon[key].errors += l.errors
      if (confidenceRank(l.confidence) > confidenceRank(byAddon[key].confidence)) byAddon[key].confidence = l.confidence
    })
  })
  return out.sort(function(a, b) {
    return confidenceRank(b.confidence) - confidenceRank(a.confidence) || (a.addon < b.addon ? -1 : a.addon > b.addon ? 1 : 0)
  })
}

var CONFIDENCE_RANK = { "high": 3, "medium": 2, "low": 1 }
function confidenceRank(confidence) {
  return CONFIDENCE_RANK.hasOwnProperty(confidence) ? CONFIDENCE_RANK[confidence] : 0
}

// A link's grade, as `errors` prints it ("likely"); one this build doesn't know, as it is.
function confidenceWord(confidence) {
  var id = "errors.confidence." + confidence
  return COPY.hasOwnProperty(id) ? copy(id) : confidence
}

// A change's links on its History row, two addons and how many more: "Lua errors began
// after this: DBM (likely)"; "" with none.
function historyLinkText(links) {
  if (!links.length) return ""
  var shown = links.slice(0, 2).map(function(l) {
    return copy("history.linked.addon", { "addon": l.addon, "confidence": confidenceWord(l.confidence) })
  })
  if (links.length > 2) shown.push(copy("history.item.more", { "n": links.length - 2 }))
  return copy("history.linked.row", { "addons": shown.join(", ") })
}

// How many of a line's ops on `addon` moved a folder (added, replaced or removed it), as
// against recording it alone (omad-8c50i.65). An item's `folders` counts the folders its
// ops name, a record op's too, so a take-over's undo, which moves none, counts 1 there.
var FOLDER_MOVES = ["add", "replace", "remove"]
function historyMoved(ops, addon) {
  var name = asciiLower(str(addon))
  if (name === "") return 0
  return ops.filter(function(op) {
    return !!op && typeof op === "object" && asciiLower(str(op.addon)) === name && FOLDER_MOVES.indexOf(str(op.op)) !== -1
  }).length
}

// Whether each transaction's change stands, by its id: no undo reverts it, or every undo
// that does was undone in turn (a redo). An undo outside the lines read counts as none.
function historyStanding(entries) {
  var revertedBy = {}
  for (var i = 0; i < entries.length; i++) {
    var e = entries[i]
    if (e.kind !== "undo" || !e.reverts) continue
    if (!revertedBy.hasOwnProperty(e.reverts)) revertedBy[e.reverts] = []
    revertedBy[e.reverts].push(e.tx)
  }
  var memo = {}
  var stands = function(tx, depth) {
    if (memo.hasOwnProperty(tx)) return memo[tx]
    // A cycle never happens (an undo reverts an older line); bound it all the same.
    if (depth > entries.length) return true
    var undos = revertedBy.hasOwnProperty(tx) ? revertedBy[tx] : []
    var result = !undos.some(function(u) { return stands(u, depth + 1) })
    memo[tx] = result
    return result
  }
  var out = {}
  for (var j = 0; j < entries.length; j++) out[entries[j].tx] = stands(entries[j].tx, 0)
  return out
}

// An addon's change as one phrase: "DBM 12.1.14 → 12.1.15", "Bar 2.1.0", "DBM"; a
// whole `WTF/` restore names no addon: "every setting". A skip names the releases it
// marked or cleared ("DBM 12.1.15"), never the installed one, which it leaves where it is
// (as `history -v` prints it, omad-xyip6.3).
function historyItemText(item) {
  var versions = item.from && item.to && item.from !== item.to ? item.from + " → " + item.to : (item.to || item.from || "")
  if (!item.addon) return copy("history.item.settings")
  if (HISTORY_SKIP_CHANGES.indexOf(item.change) !== -1) {
    var marks = item.change === "skip_cleared" ? item.skipsCleared : item.skipsMarked
    versions = Array.isArray(marks) ? marks.join(", ") : ""
  }
  return versions ? item.addon + " " + versions : item.addon
}

// What a run did, in one sentence (design doc §2.3): "Updated DBM", "Removed 2 addons",
// "Undid installing BugSack", "Redid installing BugSack", "Backed up settings". `undid`,
// for an undo, is historyUndid's: what it undid ("" when History does not hold it) and
// whether it made that change again (omad-8c50i.66).
function historyTitle(kind, items, undid) {
  var addons = []
  for (var i = 0; i < items.length; i++) if (items[i].addon && addons.indexOf(items[i].addon) === -1) addons.push(items[i].addon)
  var slots = { "n": addons.length, "addon": addons.length === 1 ? addons[0] : "", "owner": addons.length === 1 ? possessive(addons[0]) : "" }
  if (kind === "undo") {
    var u = undid && typeof undid === "object" ? undid : { "what": "", "redo": false }
    if (u.redo) return u.what ? copy("history.title.redo", { "what": u.what }) : copy("history.title.redo.unknown")
    return u.what ? copy("history.title.undo", { "what": u.what }) : copy("history.title.undo.unknown")
  }
  if (kind === "restore") return addons.length ? copy("history.title.restore.addons", slots) : copy("history.title.restore")
  if (kind === "pin") {
    var unpinned = items.some(function(item) { return item.change === "unpinned" }) && !items.some(function(item) { return item.change === "pinned" })
    return addons.length ? copy(unpinned ? "history.title.unpin" : "history.title.pin", slots) : copy("history.title.pin.none")
  }
  // A skip or an offer-again when every addon's change is that one; marks changed both
  // ways, or a line whose records are gone (`edited`), says only that they changed.
  if (kind === "skip") {
    var every = function(change) { return addons.length > 0 && items.every(function(item) { return item.change === change }) }
    return every("skip_marked") ? copy("history.title.skip", slots) : every("skip_cleared") ? copy("history.title.unskip", slots)
      : copy("history.title.skip.none")
  }
  if (kind === "update" && items.length > 0 && items.every(function(item) { return item.change === "reinstalled" })) {
    return copy("history.title.reinstall", slots)
  }
  if (HISTORY_ADDON_KINDS.indexOf(kind) !== -1) {
    return addons.length ? copy("history.title." + kind, slots) : copy("history.title." + kind + ".none")
  }
  return COPY.hasOwnProperty("history.title." + kind) ? copy("history.title." + kind) : copy("history.title.other")
}

// ---- What an undo reverses (omad-8c50i.65), from History's record of the change: the
// undo's sheet, and History's own undo words (omad-8c50i.66).

// The line of `history` (reduceHistory's) whose transaction is `tx`, or null.
function historyLine(history, tx) {
  var entries = history && Array.isArray(history.entries) ? history.entries : []
  var id = str(tx)
  if (id === "") return null
  for (var i = 0; i < entries.length; i++) if (entries[i].tx === id) return entries[i]
  return null
}

// The change that reverting `line` (History's) makes, through a chain of undos, each
// naming the line it reverted (`reverts`): `line` itself when it is no undo, undone.
// Otherwise the change at the chain's end (`original`), made again (`redo`) when the
// chain holds an odd number of undo lines, and undone again when it holds an even number
// (the undo of a redo). A line of the chain History does not hold is taken for the
// original, the likelier: `original` null, `redo` counted from the undo lines read.
var UNDO_CHAIN_MAX = 64
function undoOrigin(history, line) {
  var at = line || null
  var depth = 0
  while (at && at.kind === "undo" && depth < UNDO_CHAIN_MAX) {
    at = historyLine(history, at.reverts)
    depth++
  }
  return { "original": at && at.kind !== "undo" ? at : null, "redo": depth % 2 === 1 }
}

// Which way reverting a line goes, as the binary says (omad-8c50i.83): undo's
// `reverted` or status' `last_change`, `{kind, redo, original}`. `told` when it says,
// having followed the whole history's chain: `redo`, and `kind`, the kind of the change
// at the chain's end. An older binary, or a chain whose first line the history lost,
// says neither (`redo` absent or null): `redo` is then whether the line is an undo, the
// guess the widget made before, and `kind` "".
function undoWay(line) {
  var l = line && typeof line === "object" ? line : {}
  var told = typeof l.redo === "boolean"
  var original = told && l.original && typeof l.original === "object" ? str(l.original.kind) : ""
  return { "told": told, "redo": told ? l.redo : str(l.kind) === "undo", "kind": original }
}

// The change a line of kind `kind` made, as a gerund phrase: "installing BugSack",
// "updating 2 addons", "matching your addon list", "the repair". Its addons are counted
// as historyTitle counts them.
function undoWhat(kind, items) {
  var list = Array.isArray(items) ? items : []
  var addons = []
  for (var i = 0; i < list.length; i++) if (list[i] && list[i].addon && addons.indexOf(list[i].addon) === -1) addons.push(list[i].addon)
  var slots = { "n": addons.length, "addon": addons.length === 1 ? addons[0] : "", "owner": addons.length === 1 ? possessive(addons[0]) : "" }
  var every = function(change) { return list.length > 0 && list.every(function(item) { return item && item.change === change }) }
  var some = function(change) { return list.some(function(item) { return item && item.change === change }) }
  if (kind === "repair") return copy("undo.what.repair")
  if (kind === "sync") return copy("undo.what.sync")
  if (kind === "restore") return addons.length ? copy("undo.what.restore", slots) : copy("undo.what.restore.whole")
  if (kind === "skip") {
    return addons.length && every("skip_marked") ? copy("undo.what.skip", slots)
      : addons.length && every("skip_cleared") ? copy("undo.what.unskip", slots) : copy("undo.what.skip.mixed")
  }
  if (!addons.length) return copy("undo.what.none", { "change": changeWord(kind) })
  if (kind === "pin") return copy(some("unpinned") && !some("pinned") ? "undo.what.unpin" : "undo.what.pin", slots)
  if (kind === "update" && every("reinstalled")) return copy("undo.what.reinstall", slots)
  if (["install", "update", "remove", "adopt"].indexOf(kind) !== -1) return copy("undo.what." + kind, slots)
  return copy("undo.what.none", { "change": changeWord(kind) })
}

// One addon's effect: what an undo (or a redo) does to it. `effect` is remove, put_back,
// back, unmanage, manage, unpin, pin, unskip, skip, files, settings or as_was; `version`
// the one it removes, puts back or pins; `now` and `then` the versions it takes it from
// and back to; `versions` a skip's releases.
function undoEffectOf(effect, fields) {
  var f = fields && typeof fields === "object" ? fields : {}
  return { "effect": effect, "version": str(f.version), "now": str(f.now), "then": str(f.then),
    "versions": Array.isArray(f.versions) ? f.versions.slice() : [] }
}

// What undoing `item`'s change does to its addon (`redo` false: `item` is the reverted
// line's), or what redoing it does (`redo` true: `item` is the original line's, the change
// the undone undo had reverted, which the redo makes again). An install or a removal that
// moved no folder (its record alone changed: `moved` 0, historyMoved) puts it back as it
// was.
function undoEffect(item, redo) {
  var it = item && typeof item === "object" ? item : {}
  var change = str(it.change)
  var from = str(it.from)
  var to = str(it.to)
  var moved = num(it.moved) > 0
  var marked = Array.isArray(it.skipsMarked) ? it.skipsMarked : []
  var cleared = Array.isArray(it.skipsCleared) ? it.skipsCleared : []
  var two = from !== "" && to !== "" && from !== to
  if (!redo) {
    if (change === "installed") return moved ? undoEffectOf("remove", { "version": to }) : undoEffectOf("as_was")
    if (change === "removed") return moved ? undoEffectOf("put_back", { "version": from }) : undoEffectOf("as_was")
    if (change === "updated") return two ? undoEffectOf("back", { "now": to, "then": from }) : undoEffectOf("as_was")
    if (change === "adopted") return undoEffectOf("unmanage")
    if (change === "pinned") return undoEffectOf("unpin")
    if (change === "unpinned") return undoEffectOf("pin", { "version": to || from })
    if (change === "skip_marked") return undoEffectOf("unskip", { "versions": marked })
    if (change === "skip_cleared") return undoEffectOf("skip", { "versions": cleared })
    if (change === "reinstalled") return undoEffectOf("files")
    if (change === "settings_restored") return undoEffectOf("settings")
    return undoEffectOf("as_was")
  }
  if (change === "installed") return moved ? undoEffectOf("put_back", { "version": to }) : undoEffectOf("as_was")
  if (change === "removed") return moved ? undoEffectOf("remove", { "version": from }) : undoEffectOf("as_was")
  if (change === "updated") return two ? undoEffectOf("back", { "now": from, "then": to }) : undoEffectOf("as_was")
  if (change === "adopted") return undoEffectOf("manage")
  if (change === "pinned") return undoEffectOf("pin", { "version": to || from })
  if (change === "unpinned") return undoEffectOf("unpin")
  if (change === "skip_marked") return undoEffectOf("skip", { "versions": marked })
  if (change === "skip_cleared") return undoEffectOf("unskip", { "versions": cleared })
  if (change === "settings_restored") return undoEffectOf("settings")
  return undoEffectOf("as_was")
}

// What an undo's line did to an addon (`item`'s own change is `reverted`), from its own
// versions, when the line it reverted is not read: a version then none removed it, none
// then a version put it back, two took it from one to the other. Only where it moved a
// folder (`moved`, historyMoved): an undone take-over records a version, then none, and
// removed nothing, by a record op alone (tests/history_items.rs pins it).
function undoDirection(item) {
  var it = item && typeof item === "object" ? item : {}
  var from = str(it.from)
  var to = str(it.to)
  if (num(it.moved) <= 0) return undoEffectOf("as_was")
  if (from !== "" && to === "") return undoEffectOf("remove", { "version": from })
  if (from === "" && to !== "") return undoEffectOf("put_back", { "version": to })
  if (from !== "" && to !== "" && from !== to) return undoEffectOf("back", { "now": from, "then": to })
  return undoEffectOf("as_was")
}

// The "before …" phrase an undo's lead ends with: "before the update", "before you
// matched your addon list", "before the repair" (a repair, or an update that only
// reinstalled), "before the undo" (a redo), "before the redo" (the undo of a redo, whose
// reverted line is an undo too).
function undoBefore(kind, items, redo) {
  if (redo) return copy("sheet.undo.before.redo")
  if (kind === "undo") return copy("sheet.undo.before.again")
  if (kind === "sync") return copy("sheet.undo.before.sync")
  var list = Array.isArray(items) ? items : []
  if (kind === "repair" || (kind === "update" && list.length > 0 && list.every(function(item) { return item && item.change === "reinstalled" }))) {
    return copy("sheet.undo.before.repair")
  }
  return copy("sheet.undo.before", { "change": changeWord(kind) })
}

// What an undo run did (omad-8c50i.66): the change at the end of each of its undo lines'
// chains (undoOrigin from the line each reverts), named by undoWhat with its addons counted
// over them all ("updating 2 addons" for the undo of an update on two clients); `what` ""
// when History does not hold one of them. `redo` is whether `main` made that change again
// (an odd number of undos before it), so undoing `main` undoes the change again (the redo's
// own row offers "Undo installing BugSack"); otherwise undoing it redoes the change.
function historyUndid(history, main, lines) {
  var undos = (Array.isArray(lines) ? lines : []).filter(function(l) { return l && l.kind === "undo" })
  var kind = ""
  var items = []
  var read = undos.length > 0
  undos.forEach(function(l) {
    var origin = undoOrigin(history, historyLine(history, l.reverts))
    if (!origin.original) {
      read = false
      return
    }
    if (!kind) kind = origin.original.kind
    items = items.concat(origin.original.items)
  })
  var redo = undoOrigin(history, historyLine(history, main ? main.reverts : "")).redo
  return { "what": read ? undoWhat(kind, items) : "", "redo": redo }
}

// One addon's line on an undo's page, in the past tense (omad-8c50i.66): `effect` is what
// the undo (or the redo) did to it (undoEffect, or undoDirection of the line's own item),
// `item` the undo line's own, whose versions are what it records.
function historyUndidText(item, effect) {
  var addon = str(item.addon)
  var e = effect && typeof effect === "object" ? effect : undoEffectOf("as_was")
  var slots = { "addon": addon, "owner": possessive(addon), "item": historyItemText(item),
    "from": str(item.from) || e.now, "to": str(item.to) || e.then }
  // A skip's releases are the reversed line's: the undo line records none of its own.
  if (e.effect === "skip" || e.effect === "unskip") slots.item = e.versions.length ? addon + " " + e.versions.join(", ") : addon
  return copy("history.change.undid." + e.effect, slots)
}

// Why a change was made, quoted, when someone said: an agent's reason is often the only
// explanation the player gets (bead Considerations). The panel's own is the label of
// the button pressed ("Update all (bar widget)"), which says no more than "you, in the
// panel" does, so it is left out.
function historyReason(run) {
  if (!run.reason || run.actor === "widget") return ""
  return copy("history.reason", { "reason": run.reason })
}

// Who made a change, in a player's words (§6.3).
function historyActor(actor) {
  return COPY.hasOwnProperty("history.actor." + actor) ? copy("history.actor." + actor) : str(actor)
}

// History's runs, newest first: the transactions of one command run together (a line
// from before runs, alone). Each is `{key, run, tx, kind, at, actor, reason, plan,
// targets, clients, items, title, what, state, why, whyOnPage, linked}`: `linked` is the
// addons whose Lua errors began after it (historyLinks), and `state` is `undoable`,
// `redo` (an undo that stands, whose undo makes the change it undid again; a redo's own
// undo undoes that change again, so a redo is `undoable`, omad-8c50i.66), `undone`
// (nothing of it stands), `fixed` (a backup or a settings change, which undo never
// reverts) or `old` (no run to name). `what` names the change its undo undoes or redoes
// (undoWhat; "" when History does not hold it). `why` is what Ctrl+Z says where there is
// no undo (HISTORY_FIXED_WHY for a fixed one), and `whyOnPage` whether the change's page
// says it too.
// The widget never pre-judges an undo further: a later change on the same folders, or
// a pruned snapshot, is the CLI's preview to say (bead Considerations).
function historyRuns(history, statusTargets) {
  var entries = history && Array.isArray(history.entries) ? history.entries : []
  var stands = historyStanding(entries)
  var groups = {}
  var order = []
  for (var i = 0; i < entries.length; i++) {
    var key = entries[i].run ? "run:" + entries[i].run : "tx:" + entries[i].tx
    if (!groups.hasOwnProperty(key)) {
      groups[key] = []
      order.push(key)
    }
    groups[key].push(entries[i])
  }
  return order.map(function(key) {
    var lines = groups[key]
    // The change itself: its newest line that is no automatic backup before it.
    var main = lines.filter(function(l) { return l.kind !== "backup" })[0] || lines[0]
    var items = []
    lines.forEach(function(l) { l.items.forEach(function(item) { items.push(item) }) })
    var targets = []
    var clients = []
    lines.forEach(function(l) {
      l.targets.forEach(function(t) {
        if (targets.indexOf(t.id) !== -1) return
        targets.push(t.id)
        clients.push(sheetClient(statusTargets, t.id, t.key))
      })
    })
    var undoable = lines.filter(function(l) { return HISTORY_FIXED.indexOf(l.kind) === -1 })
    var standing = undoable.filter(function(l) { return stands[l.tx] === true })
    var undid = main.kind === "undo" ? historyUndid(history, main, lines) : null
    var state = !undoable.length ? "fixed" : !main.run ? "old" : !standing.length ? "undone" : undid && !undid.redo ? "redo" : "undoable"
    var why = ""
    var whyOnPage = true
    if (state === "fixed") {
      // A kind without words of its own (none: a test keeps the table whole) has nothing to undo.
      var fixed = HISTORY_FIXED_WHY.hasOwnProperty(main.kind) ? HISTORY_FIXED_WHY[main.kind] : null
      why = copy(fixed ? fixed[0] : "undo.why.nothing")
      whyOnPage = !!fixed && fixed[1]
    } else if (state === "old") why = copy("history.why.old")
    else if (state === "undone") why = copy("history.why.undone")
    return {
      "key": key, "run": main.run, "tx": main.tx, "kind": main.kind, "at": main.at, "actor": main.actor,
      "reason": main.reason, "plan": main.plan, "targets": targets, "clients": clients, "items": items,
      "title": historyTitle(main.kind, items, undid), "what": undid ? undid.what : undoWhat(main.kind, items),
      "state": state, "why": why, "whyOnPage": why !== "" && whyOnPage, "linked": historyLinks(lines),
      "restoredFrom": main.kind === "restore" ? str(main.restoredFrom) : ""
    }
  })
}

// The local calendar day of an instant, as a day number for comparing days; NaN when it
// does not parse. Counted from the local date's own year, month and day, so two days in a
// row are always one apart: local midnight as an instant, divided and rounded, lands on
// either side of a half day wherever the zone is 12 hours or more from UTC, and a clock
// change across that line (New Zealand's, twice a year) made a day repeat or skip.
function localDay(ms) {
  var d = new Date(ms)
  return Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / 86400000
}

function wordAt(id, index) {
  var words = copy(id).split(" ")
  return index >= 0 && index < words.length ? words[index] : ""
}

// A day as a heading (design doc §6.9): "Today", "Yesterday", "Monday" within the week,
// else "9 November", with the year when it is not this year's.
function dayText(iso, nowMs) {
  var at = instantMs(iso)
  if (isNaN(at) || typeof nowMs !== "number") return ""
  var days = localDay(nowMs) - localDay(at)
  var d = new Date(at)
  if (days <= 0) return copy("time.day.today")
  if (days === 1) return copy("time.day.yesterday")
  if (days < 7) return wordAt("time.weekdays", d.getDay())
  var date = copy("time.day.date", { "d": d.getDate(), "month": wordAt("time.months", d.getMonth()) })
  return d.getFullYear() === new Date(nowMs).getFullYear() ? date : date + " " + d.getFullYear()
}

// An instant in a player's words (design doc §6.9): "just now", "25 min ago", "3 h ago"
// the same day, "yesterday 21:40", "Mon 18:02" within the week, then "9 Nov", with the
// year when it differs.
function whenText(iso, nowMs) {
  var at = instantMs(iso)
  if (isNaN(at) || typeof nowMs !== "number") return ""
  var minutes = Math.max(0, Math.floor((nowMs - at) / 60000))
  var days = localDay(nowMs) - localDay(at)
  var d = new Date(at)
  if (minutes < 1) return copy("time.just_now")
  if (minutes < 60) return copy("time.minutes", { "n": minutes })
  if (days <= 0) return copy("time.hours", { "n": Math.floor(minutes / 60) })
  if (days === 1) return copy("time.yesterday", { "time": clockText(iso) })
  if (days < 7) return copy("time.weekday", { "day": wordAt("time.weekdays.short", d.getDay()), "time": clockText(iso) })
  var date = copy("time.day.date", { "d": d.getDate(), "month": wordAt("time.months.short", d.getMonth()) })
  return d.getFullYear() === new Date(nowMs).getFullYear() ? date : date + " " + d.getFullYear()
}

// The undo of a run as a request for Service.run: the whole run, or (with `target`) its
// transaction on that client alone; null for a run nothing of which can be undone.
// Its label names the change as the plan sheet's question does, without the "?" ("Undo
// installing BugSack", "Redo removing Bar", "Redo the change"; omad-8c50i.66): the
// activity bar shows it while the undo previews, and History records it as the reason.
function historyUndo(run, target) {
  if (!run || !run.run || (run.state !== "undoable" && run.state !== "redo")) return null
  var what = str(run.what)
  if (what.length > 90) what = what.slice(0, 89) + "…"
  var redo = run.state === "redo"
  var label = what !== "" ? copy(redo ? "history.redo.label" : "history.undo.label", { "what": what })
    : copy(redo ? "history.redo.label.unknown" : "history.undo.label.unknown")
  if (target) {
    return { "template": "undo_run_target", "slots": { "run": run.run, "target": str(target) }, "label": label }
  }
  return { "template": "undo_run", "slots": { "run": run.run }, "label": label }
}

// History's rows (design doc §2.3), newest first, in the client filter: each run that
// touched a filtered client, matching `view.query` (filterMatches over what it did, the
// addons, the clients, who and why). A day's first row carries its heading (`group`);
// under All, each row carries its clients as chips (§2.2: History interleaves them).
// `view` is `{query, nowMs}`.
function historyRows(history, filter, statusTargets, view) {
  var options = view && typeof view === "object" ? view : {}
  var query = str(options.query).trim()
  var nowMs = typeof options.nowMs === "number" ? options.nowMs : Date.now()
  var runs = historyRuns(history, statusTargets).filter(function(r) { return !filter || r.targets.indexOf(filter) !== -1 })
  var rows = []
  var lastDay = ""
  for (var i = 0; i < runs.length; i++) {
    var r = runs[i]
    var actor = historyActor(r.actor)
    var addons = r.items.map(function(item) { return str(item.addon) }).concat(r.linked.map(function(l) { return l.addon }))
    if (query !== "" && !filterMatches(query, [r.title, actor, str(r.reason)].concat(r.clients, addons))) continue
    var chips = filter ? [] : r.clients.map(function(c) { return { "text": c, "urgent": false } })
    if (r.state === "undone") chips.push({ "text": copy("history.chip.undone"), "urgent": false })
    // Each change once: an update of two clients names each addon once.
    var texts = []
    r.items.forEach(function(item) {
      var text = historyItemText(item)
      if (texts.indexOf(text) === -1) texts.push(text)
    })
    var shown = texts.slice(0, 2)
    if (texts.length > 2) shown.push(copy("history.item.more", { "n": texts.length - 2 }))
    var meta = [clockText(r.at), actor]
    var reason = historyReason(r)
    if (reason) meta.push(reason)
    var undo = historyUndo(r, "")
    var day = dayText(r.at, nowMs)
    var row = {}
    for (var k in r) if (r.hasOwnProperty(k)) row[k] = r[k]
    row.chips = chips
    row.detail = shown.join(" · ")
    row.note = historyLinkText(r.linked)
    row.meta = meta.filter(function(m) { return m !== "" }).join(" · ")
    row.band = ""
    row.actorWords = actor
    row.undo = undo
    row.actions = undo ? [{ "name": "undo", "glyph": String.fromCodePoint(0xF054C),
      "tooltip": withKey(copy(r.state === "redo" ? "history.action.redo" : "history.action.undo"), "undo") }] : []
    row.group = day !== lastDay ? day : ""
    row.groupCount = ""
    lastDay = day
    rows.push(row)
  }
  return rows
}

// The filter box's "2 of 42" over History's runs in the client filter.
function historyCount(history, filter, statusTargets, query, nowMs) {
  var total = historyRuns(history, statusTargets).filter(function(r) { return !filter || r.targets.indexOf(filter) !== -1 }).length
  var shown = str(query).trim() === "" ? total : historyRows(history, filter, statusTargets, { "query": query, "nowMs": nowMs }).length
  return { "shown": shown, "total": total, "text": copy("installed.count", { "shown": shown, "total": total }), "none": total > 0 && shown === 0 }
}

// A change's page (design doc §2.4, Enter in History): what it did (`title`), when and by
// whom (`meta`), why when a reason was given (`notes`), then each client's addons, one line
// each (`lines`, `{kind: "client"|"item", text, addon, target}`; `items`, those that name
// an addon, each a link to its page), and its undo: the whole run, and with several
// clients each client's alone; or why it cannot be undone (`why`, said on the page where
// the run's `whyOnPage`; `undoWhy`, what Ctrl+Z says). An undo's lines say what it did to
// each addon, in the past tense (omad-8c50i.66). A restore's page links the backup it came
// from (`backup`), and a backup's each backup it made (`made`, `{id, target, client,
// text}` in its clients' order, omad-8c50i.64). `linked`: the Lua errors that began after
// it, a line per addon (RG-64). Null when `key` names no run read.
function historyPage(history, key, statusTargets, nowMs) {
  var runs = historyRuns(history, statusTargets)
  var run = null
  for (var i = 0; i < runs.length; i++) if (runs[i].key === key) run = runs[i]
  if (!run) return null
  var entries = history && Array.isArray(history.entries) ? history.entries : []
  var lines = []
  var items = []
  run.targets.forEach(function(id, at) {
    var mine = entries.filter(function(e) {
      return (run.run ? e.run === run.run : e.tx === run.tx) && e.targets.some(function(t) { return t.id === id })
    })
    var changed = []
    mine.forEach(function(e) {
      // An undo line's change at the end of its chain, whose items say what it did.
      var origin = e.kind === "undo" ? undoOrigin(history, historyLine(history, e.reverts)) : null
      e.items.forEach(function(item) { changed.push({ "item": item, "origin": origin }) })
    })
    if (run.targets.length > 1 || changed.length === 0) lines.push({ "kind": "client", "text": run.clients[at], "addon": "", "target": id })
    changed.forEach(function(c) {
      var item = c.item
      var text
      if (c.origin && item.addon) {
        var original = c.origin.original
        var match = original ? original.items.filter(function(o) { return asciiLower(str(o.addon)) === asciiLower(str(item.addon)) })[0] : null
        text = historyUndidText(item, match ? undoEffect(match, c.origin.redo) : undoDirection(item))
      } else {
        // A whole `WTF/` names no addon: its own words ("Restored every setting").
        var id2 = (item.addon ? "history.change." : "history.change.whole.") + item.change
        var cleared = Array.isArray(item.skipsCleared) ? item.skipsCleared.join(", ") : ""
        text = COPY.hasOwnProperty(id2) ? copy(id2, { "item": historyItemText(item), "cleared": cleared }) : historyItemText(item)
      }
      if (!item.addon) {
        lines.push({ "kind": "plain", "text": text, "addon": "", "target": id })
        return
      }
      var line = { "kind": "item", "text": text, "addon": str(item.addon), "target": id, "index": items.length,
        "open": withKey(copy("history.page.open_addon", { "owner": possessive(str(item.addon)) }), "enter", "page") }
      items.push(line)
      lines.push(line)
    })
  })
  // The errors that began after it, each client's addons, the client named with several.
  var linked = []
  run.targets.forEach(function(id, at) {
    historyLinks(entries.filter(function(e) {
      return (run.run ? e.run === run.run : e.tx === run.tx) && e.targets.some(function(t) { return t.id === id })
    })).forEach(function(l) {
      linked.push(copy(run.targets.length > 1 ? "history.linked.line_on" : "history.linked.line",
        { "n": l.errors, "addon": l.addon, "client": run.clients[at], "confidence": confidenceWord(l.confidence) }))
    })
  })
  var undos = []
  var whole = historyUndo(run, "")
  if (whole) {
    // One client: the button says the undo's label ("Undo installing BugSack").
    undos.push({ "name": "undo", "text": run.targets.length > 1 ? copy(run.state === "redo" ? "history.page.redo_all" : "history.page.undo_all")
      : whole.label, "request": whole })
    if (run.targets.length > 1) {
      run.targets.forEach(function(id, at) {
        undos.push({ "name": "undo_" + id, "text": copy(run.state === "redo" ? "history.page.redo_on" : "history.page.undo_on",
          { "client": run.clients[at] }), "request": historyUndo(run, id) })
      })
    }
  }
  var meta = [whenText(run.at, nowMs), historyActor(run.actor)].filter(function(p) { return p !== "" }).join(" · ")
  var notes = []
  var reason = historyReason(run)
  if (reason) notes.push(reason)
  // A restore's backup, which its page's last line opens.
  var backup = run.restoredFrom ? { "id": run.restoredFrom, "target": run.targets.length ? run.targets[0] : "",
    "text": copy("history.page.backup"), "open": withKey(copy("history.page.backup.open"), "enter", "page") } : null
  // A backup's: each it made, by its line's note (none on a line from before the note).
  // Other runs' backup lines (the one before an update) are their undo's to put back.
  var made = []
  if (run.kind === "backup") {
    run.targets.forEach(function(id, at) {
      entries.forEach(function(e) {
        var mine = run.run ? e.run === run.run : e.tx === run.tx
        if (!mine || e.kind !== "backup" || !e.backup || !e.backup.id) return
        if (!e.targets.some(function(t) { return t.id === id })) return
        made.push({ "id": e.backup.id, "target": id, "client": run.clients[at] })
      })
    })
    made.forEach(function(m) {
      m.text = made.length > 1 ? copy("history.page.backup_made_on", { "owner": possessive(m.client) }) : copy("history.page.backup_made")
      m.open = withKey(copy("history.page.backup.open"), "enter", "page")
    })
  }
  return { "key": run.key, "run": run, "title": run.title, "meta": meta, "notes": notes, "lines": lines, "items": items, "linked": linked,
    "undos": undos, "why": run.whyOnPage ? run.why : "", "undoWhy": run.why, "state": run.state, "backup": backup, "made": made }
}

// -------------------------------------------------------------- the panel frame (F4)

// The panel's views, in tab order (design doc §2.1: Errors and History join with
// their views, .27 and .30): h/l step through them, the digits jump. The ids stay
// what IPC's `show <view>` takes; "installed" is titled Addons (§2.1, decided).
var VIEWS = ["updates", "installed", "search", "errors", "issues", "backups", "history"]
var VIEW_TITLES = { "updates": "Updates", "installed": "Addons", "search": "Search", "errors": "Errors", "issues": "Issues", "backups": "Backups",
  "history": "History" }
// A list longer than this builds only the rows in view (ui/VirtualList, design doc §5.5,
// 1n2p.38): Updates, Addons, Search and History.
var LONG_LIST_ROWS = 50
// Each view's glyph (§5.4), which the tabs show alone below 480 px (§2.1).
var VIEW_GLYPHS = { "updates": 0xF0CE1, "installed": 0xF0431, "search": 0xF0349, "errors": 0xF00E4, "issues": 0xF0026, "backups": 0xF003C,
  "history": 0xF02DA }

// The reads each view, page and sheet shows (omad-8c50i.50, design doc §2.4): a page by
// the kind PanelView.push gives it. After a change the service reads again every one an
// open panel shows (Service.freshen), not only the view's own, so a page over a view
// that does not own its data (an addon page over Search, or over History's change
// page) never keeps what it showed before the change. Issues, a problem's page and the
// add-client page show `status` alone, which every change reads.
var SHOWN_READS = {
  "views": { "updates": ["list"], "installed": ["list"], "search": ["list"], "errors": ["errors", "list"], "issues": [],
    "backups": ["backups"], "history": ["history"] },
  "pages": { "addon": ["errors", "history", "list"], "error": ["errors", "list"], "change": ["history"], "backup": ["backups"],
    "problem": [], "addclient": [] },
  "sheets": { "restore": ["backups", "list"] }
}

// What a panel on `view` shows, under its pages (`pageKinds`, bottom first) and the
// sheets open over them (`sheets`): the reads, sorted, each once, and `list` always,
// whatever the view (Search and every addon page mark what is installed, and `U`
// updates from any view). A name the table does not know adds nothing.
function shownReads(view, pageKinds, sheets) {
  var out = ["list"]
  var add = function(table, name) {
    var key = String(name)
    var reads = Object.prototype.hasOwnProperty.call(table, key) ? table[key] : []
    for (var i = 0; i < reads.length; i++) if (out.indexOf(reads[i]) === -1) out.push(reads[i])
  }
  add(SHOWN_READS.views, view)
  var kinds = Array.isArray(pageKinds) ? pageKinds : []
  for (var p = 0; p < kinds.length; p++) add(SHOWN_READS.pages, kinds[p])
  var open = Array.isArray(sheets) ? sheets : []
  for (var s = 0; s < open.length; s++) add(SHOWN_READS.sheets, open[s])
  return out.sort()
}

// ------------------------------------------------------------------ the key map (design doc §3)
//
// Three of its functions stay in Model.js, which this file cannot read: forgetAction
// (the classifier's verdict), and addonsDirArgv and configEditorArgv (argv the security
// scans hold to their tools).

// Where a key means something, in the order the key reference and README list them.
// `panel` is anywhere outside a dialog (a problem card included), `view` every view's
// list, a view's name that view alone; `field` the search box while it has the
// keyboard, `card` the card shown instead of the views when omaddons gave no answer to
// work with, `sheet` every dialog (the confirmation and both choosers), `help` the key
// reference.
// BEGIN KEY_CONTEXTS: checked by tests/omarchy_widget.rs against README's key table
var KEY_CONTEXTS = [
  { "id": "panel", "title": "Anywhere" },
  { "id": "view", "title": "Every view" },
  { "id": "updates", "title": "Updates" },
  { "id": "installed", "title": "Addons" },
  { "id": "search", "title": "Search" },
  { "id": "errors", "title": "Errors" },
  { "id": "issues", "title": "Issues" },
  { "id": "backups", "title": "Backups" },
  { "id": "history", "title": "History" },
  { "id": "page", "title": "A page" },
  { "id": "field", "title": "Search box" },
  { "id": "filter", "title": "Filter box" },
  { "id": "pathbox", "title": "Path box" },
  { "id": "card", "title": "Problem card" },
  { "id": "sheet", "title": "Dialog" },
  { "id": "help", "title": "Key reference" }
]
// END KEY_CONTEXTS

// Every key the panel answers to, one row per action and context: the dispatcher looks
// keys up here (panelKey, dialogKey, helpKey), the key reference lists these rows, every
// button's key hint comes from them (keyHint, withKey, keyTip), and README's key table
// is checked against them. `keys` are key names as keyName gives them; `hint` is how a
// tooltip or the reference writes them; `nothing` is what a view-only key says in a
// view where it does nothing; `confirms` marks a key that confirms a dialog, which an
// auto-repeated press never does (M3-D46). A row joins this table with the action it
// runs: no key is listed before it does something.
// BEGIN KEYMAP: checked by tests/omarchy_widget.rs against README's key table
var KEYMAP = [
  { "keys": ["h", "l", "Left", "Right"], "context": "panel", "action": "view_step", "label": "previous or next view (on a page, h goes back)", "hint": "h l" },
  { "keys": ["1", "2", "3", "4", "5", "6", "7"], "context": "panel", "action": "view", "label": "view 1 to 7: Updates, Addons, Search, Errors, Issues, Backups, History", "hint": "1–7" },
  { "keys": ["?"], "context": "panel", "action": "help", "label": "this key reference", "hint": "?" },
  { "keys": [","], "context": "panel", "action": "settings", "label": "settings: the panel's, omaddons' and the clients' (from a GitHub token's failure, its token row)", "hint": "," },
  { "keys": ["z"], "context": "panel", "action": "zoom", "label": "fill the screen, and back", "hint": "z" },
  { "keys": ["Ctrl+=", "Ctrl+-", "Ctrl+0"], "context": "panel", "action": "text_zoom", "label": "bigger or smaller text, and back to normal (or Ctrl+wheel)", "hint": "Ctrl+= Ctrl+-" },
  { "keys": ["Esc"], "context": "panel", "action": "close", "label": "back out one layer: a page, then a filter or a search, then the panel closes", "hint": "Esc" },
  { "keys": ["Tab", "Shift+Tab"], "context": "panel", "action": "tab", "label": "the bar's next or previous panel", "hint": "Tab" },
  { "keys": ["j", "k", "Down", "Up"], "context": "view", "action": "move", "label": "move the cursor", "hint": "j k" },
  { "keys": ["g", "G"], "context": "view", "action": "edge", "label": "first or last row", "hint": "g G" },
  { "keys": ["PgUp", "PgDn"], "context": "view", "action": "page", "label": "a page up or down", "hint": "PgUp PgDn" },
  { "keys": ["t", "T"], "context": "view", "action": "client", "label": "next or previous client (All, then each client on this computer)", "hint": "t T" },
  { "keys": ["s"], "context": "view", "action": "search", "label": "Search, its box ready to type in", "hint": "s" },
  { "keys": ["c"], "context": "view", "action": "check", "label": "check for updates now", "hint": "c" },
  { "keys": ["U"], "context": "view", "action": "update_all", "label": "update everything on the chosen client, or on every client", "hint": "U" },
  { "keys": ["Ctrl+Z"], "context": "view", "action": "undo", "label": "undo the last change, after a confirmation (in History and on a change's page, that change)", "hint": "Ctrl+Z" },
  { "keys": ["o"], "context": "view", "action": "open", "label": "open the chosen client's AddOns folder (under All, the row's client)", "hint": "o" },
  { "keys": ["b"], "context": "view", "action": "backup", "label": "back up the chosen client's settings now, or every client's", "hint": "b" },
  { "keys": ["d"], "context": "view", "action": "dismiss", "label": "mark the new Lua errors shown as seen", "hint": "d" },
  { "keys": ["Enter", "Space"], "context": "updates", "action": "enter", "label": "open the addon's page; with nothing managed, see what can be taken over", "hint": "Enter" },
  { "keys": ["n"], "context": "updates", "action": "not_now", "label": "with nothing managed, stop offering the addons already there, for good", "hint": "n", "nothing": "Nothing to put away here" },
  { "keys": ["u"], "context": "updates", "action": "update", "label": "update this addon", "hint": "u", "nothing": "Nothing to update here" },
  { "keys": ["p"], "context": "updates", "action": "pin", "label": "pin or unpin it", "hint": "p", "nothing": "Nothing to pin here" },
  { "keys": ["e"], "context": "updates", "action": "notes", "label": "show or hide the release notes since its version", "hint": "e", "nothing": "No release notes here" },
  { "keys": ["m"], "context": "updates", "action": "more", "label": "with its release notes open (e), open their page, the More on link after them", "hint": "m", "nothing": "No release notes page here" },
  { "keys": ["S"], "context": "updates", "action": "skip", "label": "skip the release waiting, or offer a skipped one again", "hint": "S", "nothing": "Nothing to skip here" },
  { "keys": ["/"], "context": "updates", "action": "filter", "label": "filter the updates by name, source or state", "hint": "/", "nothing": "Nothing to filter here" },
  { "keys": ["Enter", "Space"], "context": "installed", "action": "enter", "label": "open the addon's page; on an addon omaddons doesn't manage, take it over, or ask about it again; with nothing managed, see what can be taken over", "hint": "Enter" },
  { "keys": ["n"], "context": "installed", "action": "not_now", "label": "on an addon omaddons doesn't manage, don't ask about it again; with nothing managed, stop offering the addons already there, for good", "hint": "n", "nothing": "Nothing to put away here" },
  { "keys": ["u"], "context": "installed", "action": "update", "label": "update this addon", "hint": "u", "nothing": "Nothing to update here" },
  { "keys": ["p"], "context": "installed", "action": "pin", "label": "pin or unpin it", "hint": "p", "nothing": "Nothing to pin here" },
  { "keys": ["x"], "context": "installed", "action": "remove", "label": "remove it, after a confirmation", "hint": "x", "nothing": "Nothing to remove here" },
  { "keys": ["r"], "context": "installed", "action": "restore", "label": "restore its settings from a backup", "hint": "r", "nothing": "No settings to restore here" },
  { "keys": ["/"], "context": "installed", "action": "filter", "label": "filter the list by name, source or state", "hint": "/", "nothing": "Nothing to filter here" },
  { "keys": ["S"], "context": "installed", "action": "sort", "label": "sort by name, by recently updated, or by source", "hint": "S", "nothing": "Nothing to sort here" },
  { "keys": ["y"], "context": "installed", "action": "copy", "label": "copy the chosen client's addon list (or every client's), to share it", "hint": "y", "nothing": "Nothing to copy here" },
  { "keys": ["Ctrl+V"], "context": "installed", "action": "paste", "label": "paste an addon list someone shared: see what it would change, then apply it", "hint": "Ctrl+V", "nothing": "Addon lists paste in Addons (2)" },
  { "keys": ["Enter", "Space"], "context": "errors", "action": "enter", "label": "show the addon's errors and their stacks", "hint": "Enter" },
  { "keys": ["u"], "context": "errors", "action": "update", "label": "update the addon the errors come from, when one is waiting", "hint": "u", "nothing": "Nothing to update here" },
  { "keys": ["r"], "context": "errors", "action": "restore", "label": "restore the addon's settings from a backup", "hint": "r", "nothing": "No settings to restore here" },
  { "keys": ["y"], "context": "errors", "action": "copy", "label": "copy a report of its errors, to send its author", "hint": "y", "nothing": "Nothing to copy here" },
  { "keys": ["Enter", "Space"], "context": "issues", "action": "enter", "label": "run the row's fix (a repair previews first), or read why; on the key tip, copy its line", "hint": "Enter" },
  { "keys": ["e"], "context": "issues", "action": "explain", "label": "read why: the problem's page, with the doctor's explanation", "hint": "e", "nothing": "Nothing to explain here" },
  { "keys": ["y"], "context": "issues", "action": "copy", "label": "copy the command a row shows, to run in a terminal", "hint": "y", "nothing": "Nothing to copy here" },
  { "keys": ["n"], "context": "issues", "action": "not_now", "label": "put away the suggestion the panel made itself (the key tip), for good", "hint": "n", "nothing": "Nothing to put away here" },
  { "keys": ["Enter", "Space"], "context": "backups", "action": "enter", "label": "open this backup's page: the addon settings it holds, restore, delete", "hint": "Enter" },
  { "keys": ["r"], "context": "backups", "action": "restore", "label": "restore from this backup: choose what", "hint": "r", "nothing": "No settings to restore here" },
  { "keys": ["x"], "context": "backups", "action": "remove", "label": "delete this backup, after a confirmation", "hint": "x", "nothing": "Nothing to remove here" },
  { "keys": ["Enter", "Space"], "context": "history", "action": "enter", "label": "open the change's page: what it did on each client, and its undo", "hint": "Enter" },
  { "keys": ["/"], "context": "history", "action": "filter", "label": "filter the changes by addon, client, who or reason", "hint": "/", "nothing": "Nothing to filter here" },
  { "keys": ["Enter", "Space"], "context": "page", "action": "enter", "label": "run the page's main action: a problem's fix, on an addon page the client line's repair, update or install (on a release note, show all of it or fold it), on a change's page the cursored addon's page or the backup it came from, on an error page the first way back from the change before it (Go back), or on a backup's page the cursored addon's settings back", "hint": "Enter" },
  { "keys": ["u"], "context": "page", "action": "update", "label": "update the addon, when one is waiting (on an addon page, on the client line)", "hint": "u", "nothing": "Nothing to update here" },
  { "keys": ["i"], "context": "page", "action": "install", "label": "an addon page: install it on the client line's client", "hint": "i", "nothing": "Nothing to install here" },
  { "keys": ["x"], "context": "page", "action": "remove", "label": "remove the addon from the client line's client, or delete a backup's page's backup, after a confirmation", "hint": "x", "nothing": "Nothing to remove here" },
  { "keys": ["p"], "context": "page", "action": "pin", "label": "an addon page: pin or unpin it on the client line's client", "hint": "p", "nothing": "Nothing to pin here" },
  { "keys": ["r"], "context": "page", "action": "restore", "label": "restore the addon's settings from a backup, or choose what to restore from a backup's page's backup", "hint": "r", "nothing": "No settings to restore here" },
  { "keys": ["w"], "context": "page", "action": "web", "label": "an addon page: open its web page", "hint": "w", "nothing": "No web page here" },
  { "keys": ["v"], "context": "page", "action": "versions", "label": "an addon page: its versions and channels on the client line's client (again: close them)", "hint": "v", "nothing": "No versions to choose here" },
  { "keys": ["y"], "context": "page", "action": "copy", "label": "copy an error page's report, a problem page's command, or an addon page's source, which Search opens", "hint": "y", "nothing": "Nothing to copy here" },
  { "keys": ["Enter", "Space"], "context": "search", "action": "enter", "label": "open the result's page (a pasted link's: where it works, and Install)", "hint": "Enter" },
  { "keys": ["i"], "context": "search", "action": "install", "label": "install the result where it works (under All, choose the client when more than one can take it)", "hint": "i", "nothing": "Nothing to install here" },
  { "keys": ["Enter"], "context": "field", "action": "search", "label": "search now, and go to the results", "hint": "Enter" },
  { "keys": ["Down", "Up"], "context": "field", "action": "move", "label": "move the cursor in the results (the box keeps the keys)", "hint": "Down Up" },
  { "keys": ["Esc"], "context": "field", "action": "leave", "label": "leave the box (its text stays: Esc again clears the search)", "hint": "Esc" },
  { "keys": ["Down", "Up"], "context": "filter", "action": "move", "label": "move the cursor in the list (the box keeps the keys)", "hint": "Down Up" },
  { "keys": ["Enter"], "context": "filter", "action": "first", "label": "go to the first match, and leave the box", "hint": "Enter" },
  { "keys": ["Esc"], "context": "filter", "action": "leave", "label": "leave the box (the filter stays: Esc again clears it)", "hint": "Esc" },
  { "keys": ["Enter"], "context": "pathbox", "action": "add", "label": "add the client in this folder", "hint": "Enter" },
  { "keys": ["Ctrl+O"], "context": "pathbox", "action": "browse", "label": "choose the folder in a window (Browse), and add it", "hint": "Ctrl+O" },
  { "keys": ["Esc"], "context": "pathbox", "action": "leave", "label": "leave the box (its text stays: Esc again goes back)", "hint": "Esc" },
  { "keys": ["j", "k", "Down", "Up"], "context": "card", "action": "move", "label": "move between the card's buttons", "hint": "j k" },
  { "keys": ["Enter", "Space"], "context": "card", "action": "press", "label": "press the button", "hint": "Enter" },
  { "keys": ["Esc", "n", "N"], "context": "sheet", "action": "cancel", "label": "cancel, or go back a step", "hint": "Esc n" },
  { "keys": ["j", "k", "Down", "Up"], "context": "sheet", "action": "line", "label": "scroll a plan sheet, or move between a chooser's choices", "hint": "j k" },
  { "keys": ["h", "l", "Left", "Right", "Tab", "Shift+Tab"], "context": "sheet", "action": "switch", "label": "move between Cancel and the confirm button, or change the setting under the cursor", "hint": "h l" },
  { "keys": ["y", "Y"], "context": "sheet", "action": "confirm", "label": "confirm a plan sheet", "hint": "y", "confirms": true },
  { "keys": ["Enter", "Space"], "context": "sheet", "action": "press", "label": "the button, choice or setting under the cursor (a plan sheet starts on Cancel)", "hint": "Enter", "confirms": true },
  { "keys": ["d"], "context": "sheet", "action": "details", "label": "show or hide every change a plan sheet's change makes", "hint": "d" },
  { "keys": ["?", "Esc"], "context": "help", "action": "close", "label": "close the reference", "hint": "? Esc" },
  { "keys": ["j", "k", "Down", "Up"], "context": "help", "action": "scroll", "label": "scroll", "hint": "j k" }
]
// END KEYMAP

// Qt's key codes for the keys KEYMAP names (stable across Qt 6; this file reads no QML
// global), and the modifier bits keyName reads.
var QT_KEY_NAMES = {
  "16777216": "Esc", "16777217": "Tab", "16777218": "Shift+Tab", "16777220": "Enter", "16777221": "Enter",
  "16777234": "Left", "16777235": "Up", "16777236": "Right", "16777237": "Down",
  "16777238": "PgUp", "16777239": "PgDn", "32": "Space"
}
var QT_SHIFT = 0x02000000
var QT_CONTROL = 0x04000000

// A key event's name in KEYMAP's terms: "Enter", "Shift+Tab", "Ctrl+Z", or the one
// character it types; "" for anything else.
function keyName(code, text, modifiers) {
  var mods = typeof modifiers === "number" ? modifiers : 0
  var named = QT_KEY_NAMES[String(code)]
  if (named === "Tab" && (mods & QT_SHIFT)) return "Shift+Tab"
  if (named) return named
  if ((mods & QT_CONTROL) && ((code >= 0x41 && code <= 0x5a) || (code >= 0x30 && code <= 0x39) || code === 0x3d || code === 0x2d))
    return "Ctrl+" + String.fromCharCode(code)
  if (typeof text === "string" && text.length === 1 && text >= " " && text !== "\u007f") return text
  return ""
}

// The direction a key steps in, for the rows that hold both directions (j and k, h and
// l, g and G, t and T, PgUp and PgDn): 1 forward or down, -1 back or up, else 0.
var KEY_STEPS = {
  "j": 1, "Down": 1, "l": 1, "Right": 1, "G": 1, "PgDn": 1, "t": 1, "Tab": 1, "Ctrl+=": 1,
  "k": -1, "Up": -1, "h": -1, "Left": -1, "g": -1, "PgUp": -1, "T": -1, "Shift+Tab": -1, "Ctrl+-": -1
}

function keyStep(name) {
  return KEY_STEPS.hasOwnProperty(name) ? KEY_STEPS[name] : 0
}

// The KEYMAP contexts a key is looked up in, from where the keyboard is: a view's name,
// "page" (a page on the navigation stack: the frame's keys, and the page's own rows when
// pages bring some, .23), "card", "field", "sheet" or "help".
// The text box each view has, whose keys the key reference lists with the view's.
var VIEW_BOXES = { "search": "field", "installed": "filter", "history": "filter" }

function keyScopes(context) {
  if (context === "card") return ["panel", "card"]
  if (VIEWS.indexOf(context) >= 0 || context === "page") return ["panel", "view", context]
  return [context]
}

function keyRows(context) {
  return KEYMAP.filter(function(r) { return r.context === context })
}

// The row the key `name` runs in `context`, or null.
function keyRow(name, context) {
  var scopes = keyScopes(context)
  for (var s = 0; s < scopes.length; s++) {
    var rows = keyRows(scopes[s])
    for (var i = 0; i < rows.length; i++) if (rows[i].keys.indexOf(name) >= 0) return rows[i]
  }
  return null
}

// What the key `name` does in `context` (a view's name, or "card"): `{action, step}`,
// with `view` for a digit; `{action: null, note}` for a key that acts only in other
// views (design doc §3.3: a key that does nothing here says why); or null.
function panelKey(name, context) {
  if (typeof name !== "string" || name === "") return null
  var where = typeof context === "string" && context !== "" ? context : VIEWS[0]
  var row = keyRow(name, where)
  if (row) {
    var found = { "action": row.action, "step": keyStep(name) }
    if (row.action === "view") found.view = VIEWS[row.keys.indexOf(name)]
    return found
  }
  if (VIEWS.indexOf(where) < 0) return null
  for (var i = 0; i < KEYMAP.length; i++) {
    var other = KEYMAP[i]
    if (VIEWS.indexOf(other.context) >= 0 && other.keys.indexOf(name) >= 0 && other.nothing)
      return { "action": null, "note": other.nothing }
  }
  return null
}

// Why a key does nothing where it was pressed (design doc §3.3, UX-11): the `nothing`
// note of KEYMAP's row for `action` in `context`, or "" (omad-8c50i.51: a page's `w`
// with no web page, its `y` with nothing to copy).
function keyNothing(action, context) {
  for (var i = 0; i < KEYMAP.length; i++) {
    var row = KEYMAP[i]
    if (row.action === action && row.context === context) return str(row.nothing)
  }
  return ""
}

// What a dialog does with the key `name` (KEYMAP's sheet rows): "cancel", "line",
// "switch", "confirm", "press", "details" (a plan sheet's Details, omad-8c50i.65), or
// "inert" (every other key is the dialog's too, and
// does nothing). A confirming key that is auto-repeat is inert: Yes needs a fresh press,
// so a key held from before the dialog opened never confirms it (M3-D46).
function dialogKey(name, autoRepeat) {
  var row = keyRow(name, "sheet")
  if (!row) return "inert"
  // A held key never confirms, and never flickers Details open and shut.
  if ((row.confirms || row.action === "details") && autoRepeat) return "inert"
  return row.action
}

// What the key reference does with the key `name`: "close", "scroll" or "inert".
function helpKey(name) {
  var row = keyRow(name, "help")
  return row ? row.action : "inert"
}

// The first row running `action`, in `context`'s scopes when given.
function actionRow(action, context) {
  var rows = typeof context === "string" && context !== ""
    ? [].concat.apply([], keyScopes(context).map(keyRows)) : KEYMAP
  for (var i = 0; i < rows.length; i++) if (rows[i].action === action) return rows[i]
  return null
}

// How a tooltip writes the key of `action`: "c", "Ctrl+Z"; "" when no key runs it.
function keyHint(action, context) {
  var row = actionRow(action, context)
  return row ? row.hint : ""
}

// `text` with the key of `action` after it: "Check now (c)".
function withKey(text, action, context) {
  var hint = keyHint(action, context)
  return hint ? text + " (" + hint + ")" : text
}

// A button's tooltip: what its key does, and the key ("Check for updates now (c)").
function keyTip(action, context) {
  var row = actionRow(action, context)
  if (!row) return ""
  return row.label.charAt(0).toUpperCase() + row.label.slice(1) + " (" + row.hint + ")"
}

function contextTitle(id) {
  for (var i = 0; i < KEY_CONTEXTS.length; i++) if (KEY_CONTEXTS[i].id === id) return KEY_CONTEXTS[i].title
  return ""
}

// The key reference for `context` (a view's name, or "card"): its own rows first, then
// the frame's, then a dialog's, each `{title, rows: [{hint, label}]}`.
function helpSections(context) {
  var ids = keyScopes(context).slice().reverse()
  // A view's box (Search's search box, Addons' filter box) right after its own keys.
  if (VIEW_BOXES.hasOwnProperty(context)) ids.splice(1, 0, VIEW_BOXES[context])
  ids = ids.concat(["sheet"])
  return ids.map(function(id) {
    return {
      "title": contextTitle(id),
      "rows": keyRows(id).map(function(r) { return { "hint": r.hint, "label": r.label } })
    }
  }).filter(function(s) { return s.rows.length > 0 })
}

// The view `step` places from `view`, wrapping around.
function stepView(view, step) {
  var at = VIEWS.indexOf(view)
  if (at < 0) at = 0
  var n = VIEWS.length
  return VIEWS[(((at + step) % n) + n) % n]
}

// The clients a scope covers: the one `filter` names, or every client under All.
function scopeTargets(targets, filter) {
  var list = Array.isArray(targets) ? targets : []
  return filter ? list.filter(function(t) { return t.id === filter }) : list
}

// The clients on this computer: every client `status` lists but a missing one (its
// directory gone, or its launcher uninstalled it). "6 clients" counts these, and `t`
// steps through these (design doc §2.2; omad-widget-user-first-1n2p.43's observation).
function liveTargets(targets) {
  return (Array.isArray(targets) ? targets : []).filter(function(t) { return !!t && t.missing !== true })
}

// The scope a panel opens on (design doc §2.2): the client that runs, when exactly one
// does; else `last`, the scope used last in this shell session, while it names a client
// still on this computer; else All (""). A missing client is never a default scope.
function openingScope(targets, last) {
  var live = liveTargets(targets)
  var running = live.filter(function(t) { return t.running === true })
  if (running.length === 1) return running[0].id
  var kept = targetById(live, str(last))
  return kept ? kept.id : ""
}

// The scope after `status` answered again: `filter` while `targets` still lists its
// client (a missing one included: it was chosen, and says what happened to it), else
// All, for a client that was forgotten or renamed.
function keptScope(targets, filter) {
  return filter && targetById(targets, filter) ? filter : ""
}

// A client's group under All (design doc §2.2, §2.3): its player name, then whether it
// runs and the group's count, as a section header draws them ("RETAIL" with "running ·
// 3 updates").
function clientGroup(statusTargets, id, count) {
  var t = targetById(statusTargets, id)
  var parts = []
  if (t && t.running) parts.push(copy("client.running"))
  else if (t && t.runningUnknown) parts.push(copy("client.running_unknown"))
  if (count) parts.push(count)
  return { "title": sheetClient(statusTargets, id, ""), "count": parts.join(" · ") }
}

// What needs a player in a scope, counted (design doc §2.1): new Lua errors, problems
// (`urgent` the P0 and P1 ones), updates; the running clients, by name, and whether
// the process table could not tell. Under All the machine's own problems count too.
function scopeFacts(targets, filter, machineIssues) {
  var scoped = scopeTargets(targets, filter)
  var facts = { "errors": 0, "problems": 0, "urgent": 0, "updates": 0, "running": [], "unknown": false }
  var issues = filter || !Array.isArray(machineIssues) ? [] : machineIssues.slice()
  for (var i = 0; i < scoped.length; i++) {
    var t = scoped[i]
    if (t.errors) facts.errors += t.errors["new"]
    if (t.updates) facts.updates += t.updates.available
    if (Array.isArray(t.issues)) issues = issues.concat(t.issues)
    if (t.running) facts.running.push(t.displayName || t.id)
    if (t.runningUnknown) facts.unknown = true
  }
  facts.problems = issues.length
  facts.urgent = issues.filter(function(issue) { return issue.urgent === true }).length
  return facts
}

// The scope's name (§2.1), "All clients" or the client's player name: the Dropdown's
// closed text and the labels that name the client (Update, Forget, Search). The hero
// itself says only "omaddons" (omad-224l).
function heroTitle(targets, filter) {
  if (!filter) return copy("client.all")
  var t = targetById(targets, filter)
  return t ? (t.displayName || t.id) : filter
}

// The hero glyph's state (§2.1): "urgent" for new Lua errors or a P0 or P1 problem,
// "busy" while a change runs, else "quiet".
function heroState(summary, targets, filter, machineIssues, busy) {
  if (summary) {
    var facts = scopeFacts(targets, filter, machineIssues)
    if (facts.errors > 0 || facts.urgent > 0) return "urgent"
  }
  return busy ? "busy" : "quiet"
}

// Whether no client in `filter`'s scope manages an addon: every live client there
// reports `addons` 0 (omad-8c50i.4). A client whose counts are unknown (null) may manage
// some, so it is never called empty; no live client in scope is not "none" either.
function managesNone(targets, filter) {
  var live = liveTargets(scopeTargets(targets, filter))
  return live.length > 0 && live.every(function(t) { return t.addons === 0 })
}

// The freshness footer (§2.1, §6.4), which says only what is unusual (omad-8c50i.9):
// when updates were last checked, the scope's oldest check, while a client in scope
// manages an addon; and who runs. "Updates checked 25 min ago · Retail running"; under
// one client "Updates checked 25 min ago · running"; "" when neither is to say. No
// client count: the open Dropdown names them.
function footerText(summary, targets, filter, nowMs) {
  if (!summary) return ""
  var scoped = scopeTargets(targets, filter)
  var parts = []
  var oldest = null
  for (var i = 0; i < scoped.length; i++) {
    var checked = scoped[i].updates ? scoped[i].updates.checkedAt : null
    if (checked && (!oldest || instantMs(checked) < instantMs(oldest))) oldest = checked
  }
  var since = oldest && !managesNone(targets, filter) ? sinceText(oldest, nowMs) : ""
  if (since) parts.push(copy("footer.checked", { "age": since }))
  var facts = scopeFacts(targets, filter, [])
  if (facts.running.length > 0) {
    parts.push(filter ? copy("footer.running.scope") : copy("footer.running", { "clients": joinNames(facts.running) }))
  }
  var text = parts.join(" · ")
  // A line's first word starts with a capital: "Running" alone under one client.
  return text.charAt(0).toUpperCase() + text.slice(1)
}

// The scope Dropdown's options (§2.1, §2.2): "All clients · 3 updates · 2 new errors"
// first, then each client by its player name with its updates and whether it runs, in
// `status`'s order; a missing client comes last, as "{name} · not found" (decided: last,
// so the clients on this computer stay together at the top; the kit's Dropdown draws
// every option alike, so the words say it, not a dimmed row).
function scopeOptions(targets) {
  var list = Array.isArray(targets) ? targets : []
  var counts = function(facts) {
    var parts = []
    if (facts.updates > 0) parts.push(plural(facts.updates, "update"))
    if (facts.errors > 0) parts.push(plural(facts.errors, "new error"))
    return parts
  }
  var options = [{ "value": "", "label": [copy("client.all")].concat(counts(scopeFacts(list, "", []))).join(" · ") }]
  var gone = []
  for (var i = 0; i < list.length; i++) {
    var t = list[i]
    var parts = [t.displayName || t.id]
    if (t.missing) {
      gone.push({ "value": t.id, "label": parts.concat([copy("client.not_found")]).join(" · ") })
      continue
    }
    parts = parts.concat(counts(scopeFacts(list, t.id, [])))
    if (t.running) parts.push(copy("client.running"))
    else if (t.runningUnknown) parts.push(copy("client.running_unknown"))
    options.push({ "value": t.id, "label": parts.join(" · ") })
  }
  return options.concat(gone)
}

// Each tab's count in the scope (§2.1), `{count, urgent}` (a zero count is not shown):
// Updates its updates; Errors its new Lua errors, urgent; Issues its problems, urgent
// for a P0 or P1; Backups the clients `status` asks to back up (`backup_create`, no
// checkpoint in 7 days).
function viewCounts(targets, filter, commands, machineIssues) {
  var facts = scopeFacts(targets, filter, machineIssues)
  var scoped = scopeTargets(targets, filter).map(function(t) { return t.id })
  var backups = 0
  var list = Array.isArray(commands) ? commands : []
  for (var i = 0; i < list.length; i++) {
    var argv = Array.isArray(list[i].argv) ? list[i].argv : []
    var at = argv.indexOf("-t")
    if (list[i].action === "backup_create" && at >= 0 && scoped.indexOf(argv[at + 1]) >= 0) backups++
  }
  var none = { "count": 0, "urgent": false }
  return {
    "updates": { "count": facts.updates, "urgent": false },
    "installed": none,
    "search": none,
    // New Lua errors, always urgent (§2.1); the problems in Issues, urgent for a P0 or P1.
    "errors": { "count": facts.errors, "urgent": facts.errors > 0 },
    "issues": { "count": facts.problems, "urgent": facts.urgent > 0 },
    "backups": { "count": backups, "urgent": false },
    // History carries no count (§2.1).
    "history": none
  }
}

function targetById(targets, id) {
  if (!id || !Array.isArray(targets)) return null
  for (var i = 0; i < targets.length; i++) if (targets[i].id === id) return targets[i]
  return null
}

// `t`: All (""), then each target in order, then All again. A filter whose target is
// gone starts over at All.
function nextFilter(targets, current) {
  return stepFilter(targets, current, 1)
}

// `t` (`step` 1) and `T` (-1): All ("") and each client on this computer, in a ring. A
// missing client is left out (decided: on the development machine four uninstalled
// clients stood between the two that are there; the Dropdown still reaches them), and a
// filter on one, or on a client that is gone, starts over at All.
function stepFilter(targets, current, step) {
  var ring = [""].concat(liveTargets(targets).map(function(t) { return t.id }))
  var at = ring.indexOf(current || "")
  if (at < 0) return ""
  var n = ring.length
  return ring[(((at + (step < 0 ? -1 : 1)) % n) + n) % n]
}

// `o`'s client (design doc §2.2): the scoped one, or under All the client of the row
// under the cursor (`rowTarget`, "" when there is none); null otherwise, so `o` never
// opens a guessed client's folder, and never a missing client's.
function openTarget(targets, filter, rowTarget) {
  var t = targetById(targets, filter || str(rowTarget))
  return t && t.missing !== true ? t : null
}

// `U`: every client's updates, or the selected one's, previewed (M4-D28). Given the
// Updates view's `rows` (updateRows'), `shown` is what the view showed of them, the
// update rows in the filter, which the plan runner compares with the plan. The label
// names the client by its player name (`targets`, `status`'s; its id without them).
function updateRequest(filter, rows, targets, auto) {
  // The automatic update (RG-63): every client's, as `update --auto`, which takes only
  // what has settled; what it is expected to take leaves out each row that waits.
  var unattended = auto === true && !filter
  var request = filter ? { "template": "update_target", "slots": { "target": filter },
    "label": copy("activity.label.update_client", { "client": sheetClient(targets, filter, "") }) }
    : { "template": unattended ? "update_all_auto" : "update_all", "slots": {}, "label": copy("activity.label.update_all") }
  if (Array.isArray(rows)) {
    request.shown = rows.filter(function(r) {
      return !!r && r.kind === "update" && (!filter || r.target === filter) && !(unattended && r.autoEligibleAt && !r.autoRelease)
    }).map(function(r) { return unattended && r.autoEligibleAt ? olderShownOf(r) : shownOf(r) })
  }
  return request
}

// What the automatic update's preview is expected to take of a row whose release waits
// and one before it has settled (RG-82): that one, named exactly by its id. The list
// cannot say its version as its source writes it, nor which of its files, so `unsaid`
// names the two for the comparison (Model.selectionMatches).
function olderShownOf(row) {
  var shown = shownOf(row)
  shown.release_id = row.autoRelease
  shown.to_version = null
  shown.asset = null
  shown.unsaid = ["to_version", "asset"]
  return shown
}

// The Undo-last control: its label ("Undo update on retail", "Redo …"), the CLI argv
// it runs through the confirm flow, or why there is none. When the cached status cannot
// tell which change is last (M3-D37: never a guessed run), it opens History instead
// (`history: true`), where every change is listed with its own undo (1n2p.30).
function undoAction(lastChange) {
  if (!lastChange) return { "label": copy("undo.last"), "argv": null, "why": copy("undo.why.nothing") }
  if (lastChange.unknown) return { "label": copy("history.undo_last.unknown"), "argv": null, "why": "", "history": true }
  var undo = lastChange.undo
  if (!undo) return { "label": lastChange.label, "argv": null, "why": copy("undo.why.nothing") }
  // Never the command line: that is for a terminal (omad-8c50i.22).
  if (!undo.runnable) return { "label": lastChange.label, "argv": null, "why": copy("undo.why.refused") }
  return { "label": lastChange.label, "argv": undo.argv, "why": "" }
}

// A running action's progress as a fraction, or -1 when it has no count yet.
function progressFraction(action) {
  if (!action || typeof action.total !== "number" || action.total <= 0) return -1
  var current = typeof action.current === "number" ? action.current : 0
  return Math.max(0, Math.min(1, current / action.total))
}

// -------------------------------------------------------------- the Updates and Installed views (F5)

// The source a ref names (README's ref grammar): gh, wowi, tukui, git, wowace, or file
// for a URL or a local path.
var SOURCE_KINDS = ["gh", "wowi", "tukui", "git", "wowace"]

function sourceKind(ref) {
  var r = str(ref)
  var colon = r.indexOf(":")
  var prefix = colon > 0 ? r.slice(0, colon) : ""
  return SOURCE_KINDS.indexOf(prefix) >= 0 ? prefix : "file"
}

// The sources whose `info --releases` lists releases (omad-8c50i.49): GitHub, through its
// REST listing (src/sources/github.rs), and WowAce, its stable tags, except for a ref
// pinned to a revision (`#r<rev>`, `#r<rev>:<dir>`, src/sources/wowace.rs), which names
// one tree. Every other source answers `source_lists_latest_only`.
// BEGIN RELEASE_LISTINGS: checked by tests/omarchy_widget.rs against `info --releases`, with listsReleases' `#r` rule
var RELEASE_LISTINGS = { "gh": true, "wowace": true }
// END RELEASE_LISTINGS

// The sources that serve a channel (README "Sources and refs": "Other sources publish one
// stream, so there the channel is only recorded"): only GitHub.
var CHANNEL_SOURCES = { "gh": true }

// Whether `info --releases` lists `ref`'s releases (RELEASE_LISTINGS): a version to
// choose, beyond the newest one Install here takes.
function listsReleases(ref) {
  var kind = sourceKind(ref)
  if (!RELEASE_LISTINGS.hasOwnProperty(kind)) return false
  return kind !== "wowace" || !/#r\d+(:|$)/.test(str(ref))
}

// The kind of Updates row each `list -v` status gives (updateRows); other statuses give
// none.
var UPDATE_KINDS = { "update_available": "update", "pinned": "pinned", "skipped_release": "skipped", "blocked": "blocked", "failed": "failed" }

// ------------------------------------------------------------------ colours (§5.1)

// A colour as {r, g, b} in 0..1: QML's color values, {r, g, b} objects and "#rrggbb"
// (or "#aarrggbb", alpha ignored) strings all read; anything else is null.
function rgbOf(c) {
  if (c && typeof c === "object" && typeof c.r === "number" && typeof c.g === "number" && typeof c.b === "number")
    return { "r": c.r, "g": c.g, "b": c.b }
  var text = String(c === undefined || c === null ? "" : c)
  var m = text.match(/^#(?:[0-9a-fA-F]{2})?([0-9a-fA-F]{2})([0-9a-fA-F]{2})([0-9a-fA-F]{2})$/)
  if (!m) return null
  return { "r": parseInt(m[1], 16) / 255, "g": parseInt(m[2], 16) / 255, "b": parseInt(m[3], 16) / 255 }
}

function luminance(rgb) {
  var lin = function(v) { return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4) }
  return 0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b)
}

// The WCAG contrast ratio of two colours (1 to 21), or 1 when either does not read.
function contrastRatio(a, b) {
  var x = rgbOf(a)
  var y = rgbOf(b)
  if (!x || !y) return 1
  var lx = luminance(x)
  var ly = luminance(y)
  return (Math.max(lx, ly) + 0.05) / (Math.min(lx, ly) + 0.05)
}

// `fg` laid over `bg` at `alpha`, opaque, as "#rrggbb".
function mixColor(fg, bg, alpha) {
  var f = rgbOf(fg)
  var b = rgbOf(bg)
  if (!f || !b) return "#000000"
  var hex = function(v) { return ("0" + Math.round(Math.max(0, Math.min(1, v)) * 255).toString(16)).slice(-2) }
  return "#" + hex(f.r * alpha + b.r * (1 - alpha)) + hex(f.g * alpha + b.g * (1 - alpha)) + hex(f.b * alpha + b.b * (1 - alpha))
}

var DIM_ALPHA_FLOOR = 0.55
var DIM_MIN_CONTRAST = 4.5
// The cursor row's tint: the kit's CursorSurface lays the foreground over the surface
// at its `hover-cursor-fill-alpha`, 0.08 by default. Dim text sits on it in every
// cursored row (the meta line), so it must stay readable there too (1n2p.40).
var CURSOR_TINT_ALPHA = 0.08

// The alpha `dimColor` lays the foreground at: the smallest from 0.55 up, in steps of
// 0.01, at which it reaches 4.5:1 on `bg` and on `bg` under the cursor's tint; 1 when
// even the foreground does not.
function dimAlpha(fg, bg) {
  var cursor = mixColor(fg, bg, CURSOR_TINT_ALPHA)
  for (var step = Math.round(DIM_ALPHA_FLOOR * 100); step <= 100; step++) {
    var dim = mixColor(fg, bg, step / 100)
    if (contrastRatio(dim, bg) >= DIM_MIN_CONTRAST && contrastRatio(dim, cursor) >= DIM_MIN_CONTRAST) return step / 100
  }
  return 1
}

// Secondary text (§5.1): the foreground over the surface it sits on (the popup
// background, or a card's tint: tintedSurface), dimmed as far as 4.5:1 allows there and
// under the cursor. Unlike Qt.darker it dims on a light theme too, where darker would
// stand out more than the foreground (UX-44).
function dimColor(fg, bg) {
  return mixColor(fg, bg, dimAlpha(fg, bg))
}

// A card's surface: `tint` laid over `bg` at `alpha`, opaque, as the card draws it (a
// failure's urgent at 0.10, a success's accent at 0.08, §5.1), for the dim text on it.
function tintedSurface(tint, bg, alpha) {
  return mixColor(tint, bg, alpha)
}

// The bar badge's fill and figures (§5.5, 1n2p.40): `{fill, text}`. The figures are in
// `bg` (the theme's background), or in `fg` where that reads better on the fill; when
// neither reaches 4.5:1 (catppuccin-latte's accent: 4.34), the fill moves toward the
// other colour in steps of 0.05 until the figures do, so the badge keeps the theme's
// accent or urgent as nearly as it can.
function badgeColors(fill, bg, fg) {
  var text = contrastRatio(bg, fill) >= contrastRatio(fg, fill) ? bg : fg
  var away = text === bg ? fg : bg
  var shown = rgbOf(fill) ? mixColor(fill, fill, 1) : fill
  for (var step = 1; step <= 20 && contrastRatio(text, shown) < DIM_MIN_CONTRAST; step++) {
    shown = mixColor(away, fill, step * 0.05)
  }
  return { "fill": shown, "text": text }
}

// `list` sorted by `compare`, items it calls equal kept in their input order. Qt's V4
// engine does not sort stably (bun's does), so a comparator that ties would shuffle the
// CLI's own order: every sort of rows goes through here.
function stableSort(list, compare) {
  var decorated = list.map(function(item, index) { return { "item": item, "index": index } })
  decorated.sort(function(a, b) { return compare(a.item, b.item) || a.index - b.index })
  return decorated.map(function(d) { return d.item })
}

function listTargets(lists, filter) {
  var targets = lists && Array.isArray(lists.targets) ? lists.targets : []
  return targets.filter(function(t) { return !filter || t.id === filter })
}

// How old a release is, in words ("out today", "2 days old", "3 months old"), from its
// `published_at`; "" when its source gave no date (GitHub's keyless path gives none).
function releaseAge(iso, nowMs) {
  var at = instantMs(iso)
  if (!isFinite(at)) return ""
  var days = Math.floor(Math.max(0, num(nowMs) - at) / 86400000)
  if (days < 1) return copy("updates.age.today")
  if (days < 60) return copy("updates.age.days", { "n": days })
  if (days < 730) return copy("updates.age.months", { "n": Math.floor(days / 30) })
  return copy("updates.age.years", { "n": Math.floor(days / 365) })
}

// The band and order of each kind of Updates row (design doc §5.3): an update and one a
// change just updated (accent), a pinned addon, a skipped or blocked release (none), a
// failed check (urgent). No row has a state glyph (omad-8c50i.47): its versions and
// meta line say the kind in words.
var UPDATE_BANDS = { "update": "accent", "done": "accent", "pinned": "", "skipped": "", "blocked": "", "failed": "urgent" }
var UPDATE_RANK = { "update": 0, "done": 0, "pinned": 1, "skipped": 2, "blocked": 3, "failed": 4 }

// The release a row names for Skip this release or Offer again (RG-36): its `latest`
// id, and its revision when the source numbers them, as `--release=` and `--revision=`
// take them; null when either is not one safe argument, and the row then offers neither
// (design 7.7: never a bare version label).
function rowRelease(row) {
  var id = str(row && row.latestReleaseId)
  if (!RELEASE_ID_PATTERN.test(id) || id.length > RELEASE_ID_MAX_CHARS) return null
  var revision = row.latestRevision
  if (revision === null || revision === undefined) return { "release_id": id }
  var text = typeof revision === "number" && isFinite(revision) ? String(revision) : ""
  if (!REVISION_PATTERN.test(text) || Number(text) > 4294967295) return null
  return { "release_id": id, "revision": text }
}

// When an automatic update takes a release that waits (RG-63), as its row says it:
// "00:52" within a day, else "Mon 00:52"; "" when it does not wait.
function autoAfterText(iso, nowMs) {
  var at = instantMs(str(iso))
  if (isNaN(at)) return ""
  if (typeof nowMs !== "number" || at - nowMs < 86400000) return clockText(iso)
  return copy("time.weekday", { "day": wordAt("time.weekdays.short", new Date(at).getDay()), "time": clockText(iso) })
}

// One Updates row (1n2p.21, design doc §5.3): an AddonRow's fields, and what the plan
// runner compares (shownOf's).
function updateRow(t, a, kind, status, client, nowMs, doneWord) {
  var meta = []
  var running = !!status && status.running === true
  if (kind === "update") {
    var age = releaseAge(a.publishedAt, nowMs)
    if (age) meta.push(age)
    // Design 7.7: "Automatic update after 00:52". Update takes it at once.
    var after = autoAfterText(a.autoEligibleAt, nowMs)
    if (after) meta.push(copy("updates.meta.auto_after", { "time": after }))
    if (running) meta.push(copy("updates.meta.running", { "client": client }))
  } else if (kind === "done") {
    meta.push(str(doneWord))
  } else if (kind === "pinned") {
    meta.push(copy("updates.meta.pinned", { "version": a.version || "?", "latest": a.latest || "" }))
  } else if (kind === "skipped") {
    meta.push(copy("updates.meta.skipped", { "version": a.version || "?", "latest": a.latest || "" }))
  } else if (kind === "blocked") {
    meta.push(copy("updates.meta.blocked", { "latest": a.latest || "", "client": client }))
  } else {
    meta.push(copy("updates.meta.failed", { "source": SOURCE_WORDS[a.source] || copy("installed.source.unknown") }))
  }
  var chips = a.channel && a.channel !== "stable" ? [{ "text": a.channel, "urgent": false }] : []
  var act = function(name, glyph, label) {
    return { "name": name, "glyph": String.fromCodePoint(glyph), "tooltip": withKey(copy(label), name, "updates") }
  }
  var actions = []
  if (kind === "update") actions.push(act("update", 0xF0CE1, "updates.action.update"))
  if (kind === "failed") actions.push(act("check", 0xF04E6, "updates.action.check"))
  if (kind !== "failed" && kind !== "done") actions.push(act("notes", 0xF0219, "updates.action.notes"))
  if (kind !== "failed" && kind !== "done") {
    actions.push(act("pin", a.pinned ? 0xF0404 : 0xF0403, a.pinned ? "installed.action.unpin" : "installed.action.pin"))
  }
  // Skip this release on an update; Offer again on a skipped one (RG-36): one key, the
  // row's own release, and nothing when that release cannot be named exactly. Offer again
  // is a skipped row's main action, first, as Update is an update row's: a narrow row
  // shows only its first.
  if (kind === "update" && rowRelease(a)) actions.push(act("skip", 0xF04AD, "updates.action.skip"))
  if (kind === "skipped" && rowRelease(a)) actions.unshift(act("skip", 0xF054C, "updates.action.offer"))
  return {
    "key": t.id + "/" + a.name, "target": t.id, "client": client, "name": a.name, "ref": a.ref, "version": a.version, "latest": a.latest,
    "kind": kind, "pinned": a.pinned, "reload": running, "group": "", "groupCount": "", "groupTarget": "", "groupUpdates": 0,
    "targetKey": t.key, "channel": a.channel, "latestSource": a.latestSource, "latestReleaseId": a.latestReleaseId,
    "latestRevision": a.latestRevision === undefined ? null : a.latestRevision,
    // When an automatic update would take this update (null: now): such a row is not
    // in what the automatic update's preview expects (updateRequest's `auto`), but for
    // the release it takes meanwhile, when there is one (`autoRelease`, its id).
    "autoEligibleAt": kind === "update" ? strOrNull(a.autoEligibleAt) : null,
    "autoRelease": kind === "update" ? strOrNull(a.autoRelease) : null,
    "latestAsset": a.latestAsset, "sourceWord": SOURCE_WORDS[a.source] || copy("installed.source.unknown"),
    "fromVersion": kind === "done" ? "" : (a.version || "?"),
    "toVersion": kind === "update" ? str(a.latest) : (kind === "done" ? str(a.version) : ""),
    "meta": meta.join(" · "), "chips": chips, "band": UPDATE_BANDS[kind], "actions": actions
  }
}

// The Updates view's rows, in the filter (1n2p.21, design doc §2.3): per client, its
// updates, then pinned addons with a newer release, blocked releases and failed checks,
// by name within each; each client's header (its player name, whether it runs, its
// updates) above its first row, with what "Update {client}" updates there.
// `view`: `nowMs` (release ages), `done` (the service's `{<key>: word}` of rows a change
// just changed: such a row stays, in its update's place, until it expires) and `query`
// (`/`, as the Addons view filters: each word a subsequence of the name, the source or
// the row's words).
function updateRows(lists, filter, statusTargets, view) {
  var v = view && typeof view === "object" ? view : {}
  var nowMs = typeof v.nowMs === "number" ? v.nowMs : Date.now()
  var done = v.done && typeof v.done === "object" ? v.done : {}
  var query = str(v.query)
  var out = []
  var targets = listTargets(lists, filter)
  for (var i = 0; i < targets.length; i++) {
    var t = targets[i]
    var status = targetById(statusTargets, t.id)
    var client = sheetClient(statusTargets, t.id, "")
    var rows = []
    for (var j = 0; j < t.addons.length; j++) {
      var a = t.addons[j]
      var key = t.id + "/" + a.name
      var kind = UPDATE_KINDS[a.status]
      if (kind === "pinned" && (!a.latest || a.latest === a.version)) kind = undefined
      if (!kind && done.hasOwnProperty(key)) kind = "done"
      if (!kind) continue
      var row = updateRow(t, a, kind, status, client, nowMs, done[key])
      // Short words, as the Addons view's chips: a sentence would match nearly anything.
      var words = [row.name, row.sourceWord, copy("updates.kind." + kind)].concat(row.chips.map(function(c) { return c.text }))
      if (query && !filterMatches(query, words)) continue
      rows.push(row)
    }
    rows = stableSort(rows, function(x, y) {
      var byKind = UPDATE_RANK[x.kind] - UPDATE_RANK[y.kind]
      if (byKind) return byKind
      var nx = asciiLower(x.name)
      var ny = asciiLower(y.name)
      return nx < ny ? -1 : (nx > ny ? 1 : 0)
    })
    // The client's header above its first row: its player name, whether it runs, and its
    // updates (design doc §2.3). Under one client too, so its Update {client} stays where
    // it is under All when that client is chosen (omad-224l).
    if (rows.length > 0) {
      var updates = updateCount(rows)
      var group = clientGroup(statusTargets, t.id, updates > 0 ? plural(updates, "update") : "")
      rows[0].group = group.title
      rows[0].groupCount = group.count
      rows[0].groupTarget = t.id
      rows[0].groupUpdates = updates
    }
    out = out.concat(rows)
  }
  return out
}

// "Update Retail (3)": a client header's button, the client's updates previewed as one
// (updateRequest's, for that client only).
function groupUpdateRequest(target, rows, targets) {
  var request = updateRequest(target, (Array.isArray(rows) ? rows : []).filter(function(r) { return !!r && r.target === target }), targets)
  request.label = copy("updates.update_client", { "client": sheetClient(targets, target, "") })
  return request
}

// The pending release notes of `row` (`e`, 1n2p.21): every release newer than the one
// installed, from the service's view-bound changelog (`info -t <client> --changelog`):
// `{state, entries: [{version, date, text}], behind, url, link, failed, why}`. `state` is
// `reading` until the answer for this row arrives (a late one for another row never
// matches), `failed` when it could not be read, else `ready`. `behind` is how many
// releases the row is behind ("3 releases behind"; "10+" when the feed cut the list);
// the link shows only when isSafeUrl accepts it. `why` is the reason for no changelog at
// all (`changelog_unavailable`: "Its source has no release notes."), "" with one.
function releaseNotes(changelog, row, nowMs) {
  var out = { "state": "reading", "entries": [], "behind": "", "url": "", "link": "", "failed": "", "why": "" }
  if (!changelog || !changelog.selection || !row) return out
  if (changelog.selection.target !== row.target || changelog.selection.addon !== row.name) return out
  if (changelog.failed) {
    out.state = "failed"
    out.failed = copy("updates.notes.failed", { "why": str(changelog.failed) })
    return out
  }
  out.state = "ready"
  var data = changelog.data && typeof changelog.data === "object" ? changelog.data : {}
  var log = data.changelog && typeof data.changelog === "object" ? data.changelog : null
  if (!log) {
    // No changelog: the CLI's reason for none, in the page's words (omad-8c50i.52).
    var reason = typeof data.changelog_unavailable === "string" ? data.changelog_unavailable : ""
    out.why = reason && COPY.hasOwnProperty("notes.why." + reason) ? copy("notes.why." + reason) : copy("notes.why.other")
    return out
  }
  var entries = Array.isArray(log.entries) ? log.entries.filter(function(e) { return !!e && typeof e === "object" }) : []
  out.entries = entries.map(function(e) {
    var age = releaseAge(e.published_at, nowMs)
    return { "version": str(e.version), "date": age, "text": str(e.text) || copy("updates.notes.empty") }
  })
  if (entries.length > 0) {
    out.behind = copy(log.truncated === true ? "updates.notes.behind_more" : "updates.notes.behind", { "n": entries.length })
  }
  var more = str(log.more_url)
  if (more && isSafeUrl(more)) {
    out.url = more
    out.link = copy("updates.notes.more", { "host": MORE_HOSTS[more.split("/")[2].toLowerCase()] || "the web" })
  }
  return out
}

// What `u` would update in the filter: the "Update all (N)" header's N.
function updateCount(rows) {
  return rows.filter(function(r) { return r.kind === "update" }).length
}

// How many clients have an update among `rows` (omad-sj3y): under All, Update all shows
// only past one, since a single client's header already updates exactly that.
function updateClients(rows) {
  var seen = {}
  var n = 0
  ;(Array.isArray(rows) ? rows : []).forEach(function(r) {
    if (!r || r.kind !== "update" || seen.hasOwnProperty(r.target)) return
    seen[r.target] = true
    n++
  })
  return n
}

// The Updates view with nothing to update: "Everything is current · checked 25 min
// ago", the oldest check of the clients in the filter.
// The oldest update check of the clients in `filter` (every client under All), or null
// when none was checked.
function oldestCheck(statusTargets, filter) {
  var oldest = null
  var targets = Array.isArray(statusTargets) ? statusTargets : []
  for (var i = 0; i < targets.length; i++) {
    if (filter && targets[i].id !== filter) continue
    var checked = targets[i].updates ? targets[i].updates.checkedAt : null
    if (checked && (!oldest || instantMs(checked) < instantMs(oldest))) oldest = checked
  }
  return oldest
}

// ----------------------------------------------------- the Addons view's row (1n2p.22)
//
// The addon page reads it too, so it lives below both; the Addons view's list, its sort
// and its filter stay with the views' states in Model.js.

// One addon's row in the Addons view (design doc §2.3, §5.3): its band, its
// version (installed → the waiting one), chips for its state at a glance, the most
// urgent first, a meta line of its source and what the chips cannot say (how many
// files changed, what needs it), and the actions the cursored row offers.
function installedRow(t, a, client) {
  var problem = a.drift === "modified" || a.drift === "missing"
  var markers = []
  if (a.dependency) markers.push("dep")
  if (a.orphan) markers.push("orphan")
  if (a.pinned) markers.push("pinned")
  if (problem) markers.push(a.drift)
  var chips = []
  var meta = [SOURCE_WORDS[a.source] || copy("installed.source.unknown")]
  if (a.drift === "modified") {
    chips.push({ "text": copy("installed.chip.modified"), "urgent": true })
    meta.push(a.driftFiles > 0 ? copy("installed.meta.modified_files", { "n": a.driftFiles }) : copy("installed.meta.modified"))
  } else if (a.drift === "missing") {
    chips.push({ "text": copy("installed.chip.missing"), "urgent": true })
    meta.push(copy("installed.meta.missing"))
  } else if (a.drift === "unindexed") {
    chips.push({ "text": copy("installed.chip.unindexed"), "urgent": false })
  }
  if (a.updateAvailable) chips.push({ "text": copy("installed.chip.update"), "urgent": false })
  if (a.pinned) chips.push({ "text": copy("installed.chip.pinned"), "urgent": false })
  if (a.orphan) {
    chips.push({ "text": copy("installed.chip.orphan"), "urgent": false })
    meta.push(copy("installed.meta.orphan"))
  } else if (a.dependency) {
    chips.push({ "text": copy("installed.chip.dependency"), "urgent": false })
    if (a.requiredBy.length) meta.push(copy("installed.meta.needed_by", { "addons": joinNames(a.requiredBy) }))
  }
  if (a.anyFlavor) chips.push({ "text": copy("installed.chip.any_flavor"), "urgent": false })
  var primary = problem ? "reinstall" : (a.updateAvailable ? "update" : "")
  // The cursored row's buttons: a problem's Repair first (design doc §2.3).
  var actions = []
  if (problem) actions.push({ "name": "repair", "glyph": String.fromCodePoint(0xF0DC9), "tooltip": copy("installed.action.repair") })
  if (a.updateAvailable) actions.push({ "name": "update", "glyph": String.fromCodePoint(0xF0CE1), "tooltip": withKey(copy("installed.action.update"), "update", "installed") })
  actions.push({ "name": "pin", "glyph": String.fromCodePoint(a.pinned ? 0xF0404 : 0xF0403),
    "tooltip": withKey(copy(a.pinned ? "installed.action.unpin" : "installed.action.pin"), "pin", "installed") })
  // Restore its settings only where a backup can put them back or clear them
  // (omad-8c50i.74); `r` says why elsewhere.
  var restore = restoreOffer(t, { "name": a.name, "managed": true, "kind": "addon" }, client)
  if (restore.offered) actions.push({ "name": "restore", "glyph": String.fromCodePoint(0xF006F), "tooltip": withKey(copy("installed.action.restore"), "restore", "installed") })
  actions.push({ "name": "remove", "glyph": String.fromCodePoint(0xF01B4), "tooltip": withKey(copy("installed.action.remove"), "remove", "installed") })
  return {
    "kind": "addon", "key": t.id + "/" + a.name, "target": t.id, "client": client, "name": a.name, "ref": a.ref, "version": a.version, "source": a.source,
    "sourceWord": meta[0], "markers": markers, "chips": chips, "meta": meta.join(" · "), "problem": problem,
    "band": problem ? "urgent" : (a.updateAvailable ? "accent" : ""),
    "pinned": a.pinned, "updateAvailable": a.updateAvailable === true, "primary": primary, "actions": actions,
    "restore": restore, "depth": 0, "group": "", "groupCount": "", "installedAt": a.installedAt, "requiredBy": a.requiredBy,
    "dependency": a.dependency, "targetKey": t.key, "latest": a.latest, "channel": a.channel,
    "latestSource": a.latestSource, "latestReleaseId": a.latestReleaseId, "latestAsset": a.latestAsset
  }
}

// -------------------------------------------------------------- the addon page (1n2p.23)

// A changelog object of `info --changelog` (`changelog`, `installed_changelog`): its
// entries, whether the CLI cut the list, and its release page only when isSafeUrl allows
// it; null for anything but an object.
function reduceChangelog(c) {
  if (!c || typeof c !== "object" || Array.isArray(c)) return null
  return {
    "entries": (Array.isArray(c.entries) ? c.entries : []).filter(function(e) { return !!e && typeof e === "object" })
      .map(function(e) {
        return { "version": str(e.version), "publishedAt": str(e.published_at), "text": str(e.text) }
      }),
    "truncated": c.truncated === true,
    "moreUrl": isSafeUrl(c.more_url) ? c.more_url : ""
  }
}

// `info --changelog`'s answer as the addon page reads it: what the source says of the
// addon (`about`, its page only when isSafeUrl allows it), why it says nothing
// (`aboutWhy`, `about_unavailable.reason`), the newest release and how likely it loads
// on each client (`compat`), each installed record's folders, the folders it leaves out
// and its TOC, the release notes (null when there are none, `changelogWhy` why), and
// with nothing newer, the installed release's own (`installedChangelog`).
function reduceInfo(env) {
  if (!envelopeOk(env) || !env.ok || !env.data || typeof env.data !== "object") return null
  var d = env.data
  var about = d.about && typeof d.about === "object" ? d.about : null
  var popularity = about && about.popularity && typeof about.popularity === "object" ? about.popularity : {}
  var latest = d.latest && typeof d.latest === "object" ? d.latest : null
  var compat = latest && latest.compat && typeof latest.compat === "object" ? latest.compat : {}
  return {
    "name": str(d.name),
    "ref": str(d.ref),
    "about": about ? {
      "title": str(about.title), "summary": str(about.summary), "author": str(about.author), "updatedAt": str(about.updated_at),
      "homepage": isSafeUrl(about.homepage) ? about.homepage : "",
      "stars": typeof popularity.stars === "number" ? popularity.stars : null,
      "downloads": typeof popularity.downloads === "number" ? popularity.downloads : null
    } : null,
    "aboutWhy": d.about_unavailable && typeof d.about_unavailable === "object" ? str(d.about_unavailable.reason) : "",
    "latest": latest ? { "version": str(latest.version), "compat": compat, "olderReleases": olderReleasesOf(latest.older_releases) } : null,
    "installed": (Array.isArray(d.installed) ? d.installed : []).map(function(rec) {
      var toc = rec.toc && typeof rec.toc === "object" ? rec.toc : null
      return {
        "target": rec.target && typeof rec.target === "object" ? str(rec.target.id) : "",
        "version": strOrNull(rec.version),
        "folders": stringList(rec.folders),
        "leftOut": (Array.isArray(rec.left_out) ? rec.left_out : []).map(function(l) { return l && typeof l === "object" ? str(l.name) : "" })
          .filter(function(n) { return n !== "" }),
        // `folder`, the folder whose TOC this is: the one named like the addon, else its
        // first (omad-8c50i.92).
        "toc": toc ? {
          "folder": str(toc.folder), "title": str(toc.title_plain), "notes": str(toc.notes), "author": str(toc.author),
          "dependencies": stringList(toc.dependencies)
        } : null
      }
    }),
    "changelog": reduceChangelog(d.changelog),
    // `changelog_unavailable` is a bare reason (`not_supported`, `offline`, ...), not an
    // object as `about_unavailable` is (omad-8c50i.52).
    "changelogWhy": typeof d.changelog_unavailable === "string" ? d.changelog_unavailable : "",
    // With nothing newer installed, the installed release's own notes (omad-8c50i.72's
    // `installed_changelog`); null when absent (an older binary) or null.
    "installedChangelog": reduceChangelog(d.installed_changelog),
    // `--releases` (an addon page's Versions, 1n2p.24): newest first, each with its
    // date, channel and a hint per client; null when the source listed none
    // (`releasesWhy` says why) or the read did not ask.
    "releases": Array.isArray(d.releases) ? d.releases.map(function(r) {
      var hints = r && r.compat && typeof r.compat === "object" ? r.compat : {}
      var compatOf = {}
      for (var id in hints) if (hints.hasOwnProperty(id)) compatOf[id] = str(hints[id])
      return { "version": str(r.version), "publishedAt": str(r.published_at), "channel": str(r.channel) || "stable",
        "compat": compatOf }
    }).filter(function(r) { return r.version !== "" }) : null,
    "releasesWhy": d.releases_unavailable && typeof d.releases_unavailable === "object" ? str(d.releases_unavailable.reason) : "",
    // Each client's own build of a catalog name with a build per client family
    // (buildsOf), or null: what a client line installs, judges and versions.
    "builds": buildsOf(d.builds)
  }
}

// `info`'s `builds` (omad-8c50i.58): each client's own build by id, `{ref, compat}`,
// `compat` how likely that build loads there ("" when the CLI could not read it, or for
// a word COMPAT_WORDS does not know). An entry without a string ref is dropped; none
// left, or no map (an older binary sends none), is null.
function buildsOf(builds) {
  if (!builds || typeof builds !== "object" || Array.isArray(builds)) return null
  var out = {}
  var kept = 0
  for (var id in builds) {
    if (!builds.hasOwnProperty(id) || id === "__proto__") continue
    var b = builds[id]
    if (!b || typeof b !== "object" || typeof b.ref !== "string" || b.ref === "") continue
    out[id] = { "ref": b.ref, "compat": typeof b.compat === "string" && COMPAT_WORDS.hasOwnProperty(b.compat) ? b.compat : "" }
    kept++
  }
  return kept ? out : null
}

// `info`'s `latest.older_releases` (omad-8c50i.78): by client id, the older version a
// GitHub look-back found made for a client the newest is not made for, `{version,
// compat}`, which an install there takes. An entry without a version, or with a compat
// word COMPAT_WORDS does not know, is dropped; none (an older binary sends none) is {}.
function olderReleasesOf(older) {
  var out = {}
  if (!older || typeof older !== "object" || Array.isArray(older)) return out
  for (var id in older) {
    if (!older.hasOwnProperty(id) || id === "__proto__") continue
    var o = older[id]
    if (!o || typeof o !== "object" || typeof o.version !== "string" || o.version === "") continue
    if (typeof o.compat !== "string" || !COMPAT_WORDS.hasOwnProperty(o.compat)) continue
    out[id] = { "version": o.version, "compat": o.compat }
  }
  return out
}

// How likely a release loads on a client, in words (design doc §6.3): `info`'s compat.
var COMPAT_WORDS = { "verified": "page.compat.works", "declared": "page.compat.works", "likely": "page.compat.likely",
  "unlikely": "page.compat.not", "blocked": "page.compat.not" }

// The addon page (1n2p.23, design doc §2.4), from what the panel holds: `name` and `ref`
// (the row it opened from; `ref` may be null), `lists` (`list -v`, reduced: the local
// facts, there at once), `info` (the page's own `info` read, reduced, null until it
// answers), `reading` and `failed` (that read's state), `errors` (`errors`, reduced),
// `statusTargets` (`status`'s clients, for their names), `nowMs`, and for its Versions
// (1n2p.24) `versionsFor` (the client they are open on) and `releasesRead`. The answer:
//   - the header: `title` (its TOC's title, else its name, else what its source calls the
//     project, `about.title`, omad-8c50i.75, else the pasted text), `name`, `byline` ("WowAce by
//     Funkeh": its source and who made it, omad-8c50i.53), `summary`, `facts`
//     (popularity, when it last changed), `source` (a word), `homepage` (a safe URL or
//     "");
//   - `clients`: one line per client, where it is installed first (each an Addons-view
//     row, `row`, so every action runs as it does there), then where it is not, with how
//     likely the newest release loads there; each line's `actions` (named, with their
//     key: the cursored line's) and `primary` (Enter);
//   - `versions` (addonVersions) and `lines`, what the cursor walks: `clients`, then the
//     Versions' lines, then `notes`;
//   - `notes`: the release notes newer than the oldest installed version, newest first,
//     each a line (`kind: "note"`) folded to its first line but the newest, unless
//     `notesOpen` (`{version: bool}`, what Enter or a click changed) says otherwise
//     (omad-z3ur);
//   - `folders`: what it owns on each client, what that client leaves out, which of
//     its folders are gone from disk (`missing`, `missingText`), and the clients that
//     share that client's AddOns folder (`sharedText`), from `statusWarnings` (status's
//     `target_addons_shared` and its typed `targets`, omad-5cg5): a shared directory
//     shares every folder in it, so the client is marked, never a folder guessed;
//   - `needs` (its TOCs' dependencies, each `{name, installed}`) and `neededBy`;
//   - `errors`: its Lua errors on each client (`{target, client, key, text}`);
//   - `state`: "reading", "failed" (with `failed`) or "" as the read stands, and `why`,
//     a sentence when the source said nothing of it.
function addonPage(input) {
  var i = input && typeof input === "object" ? input : {}
  var info = i.info && typeof i.info === "object" ? i.info : null
  // A page opened from a pasted ref or link (`link`, 1n2p.25) knows no name or ref until
  // its read answers: both come from `info`, never from the text typed (M3-D2), so an
  // install from it takes the ref the CLI resolved.
  var link = str(i.link)
  var name = str(i.name) || (link && info ? info.name : "")
  var statusTargets = Array.isArray(i.statusTargets) ? i.statusTargets : []
  var nowMs = typeof i.nowMs === "number" ? i.nowMs : Date.now()
  var listTargets = i.lists && Array.isArray(i.lists.targets) ? i.lists.targets : []
  var ref = str(i.ref) || (info ? info.ref : "")
  // Each client's own build of a catalog name with a build per client family
  // (omad-8c50i.59): what its line installs, judges and versions. The page's own ref (its
  // title, its source, its notes) stays the one it was opened with.
  var builds = info && info.builds ? info.builds : null
  var ownBuild = function(id) { return builds && builds.hasOwnProperty(id) ? builds[id] : null }
  // Its installed records: the same name, and the same ref when the page knows one, or
  // that client's own build.
  var records = []
  listTargets.forEach(function(t) {
    var own = ownBuild(t.id)
    t.addons.forEach(function(a) {
      if (a.name === name && (!ref || !a.ref || a.ref === ref || (own !== null && a.ref === own.ref))) records.push({ "t": t, "a": a })
    })
  })
  if (!ref && records.length) ref = str(records[0].a.ref)
  var installedOn = function(id) { return (info ? info.installed : []).filter(function(r) { return r.target === id })[0] || null }
  var firstToc = (info ? info.installed : []).map(function(r) { return r.toc }).filter(function(t) { return !!t })[0] || null
  var about = info && info.about ? info.about : null
  // A pasted source no record or catalog names (omad-8c50i.75): its source's title,
  // display text only, while `name` stays "" (M3-D2). The TOC's title names the addon
  // only when its folder is named like it: DBM's TOC is DBM-Core's, "<DBM Core> Main
  // Core", one folder's title (omad-8c50i.92).
  var tocNamesIt = !!firstToc && name !== "" && str(firstToc.folder).toLowerCase() === name.toLowerCase()
  var title = tocNamesIt && firstToc.title ? firstToc.title : (name || (about ? about.title : "") || link)

  // The byline under the name (omad-8c50i.53): where it comes from, then who made it
  // ("WowAce by Funkeh"), the source word in sentence case as it starts the line; the
  // source alone with no author, and "by {author}" (or nothing) with no ref.
  var author = about && about.author ? str(about.author) : (firstToc && firstToc.author ? str(firstToc.author) : "")
  var sourceWord = ref ? copy("page.source." + sourceKind(ref)) : ""
  var byline = sourceWord && author ? copy("page.byline", { "source": sourceWord, "author": author })
    : (sourceWord || (author ? copy("page.by", { "author": author }) : ""))
  var facts = []
  var popularity = about ? popularityText({ "downloads": about.downloads, "stars": about.stars }) : ""
  if (popularity) facts.push(popularity)
  if (about && about.updatedAt) facts.push(copy("page.updated", { "age": sinceText(about.updatedAt, nowMs) || dateText(about.updatedAt) }))

  var clients = []
  var seen = {}
  // History's runs, once: an installed line's Versions, and the page's changes.
  var runs = historyRuns(i.history || null, statusTargets)
  records.forEach(function(rec) {
    var client = sheetClient(statusTargets, rec.t.id, rec.t.key)
    var row = installedRow(rec.t, rec.a, client)
    seen[rec.t.id] = true
    var actions = []
    var act = function(action, label, glyph) {
      actions.push({ "name": action, "text": copy(label), "glyph": String.fromCodePoint(glyph), "tooltip": withKey(copy(label), action, "page") })
    }
    if (row.problem) act("enter", "installed.action.repair", 0xF0DC9)
    if (row.updateAvailable) act("update", "installed.action.update", 0xF0CE1)
    act("pin", row.pinned ? "installed.action.unpin" : "installed.action.pin", row.pinned ? 0xF0404 : 0xF0403)
    // As its Addons row offers it (omad-8c50i.74); the line keeps `row.restore` for `r`.
    if (row.restore.offered) act("restore", "installed.action.restore", 0xF006F)
    act("remove", "installed.action.remove", 0xF01B4)
    // Versions, where they hold something to choose (omad-8c50i.49): releases its source
    // lists, the way back to stable from another channel, or the undo of an update; all
    // of it judged on the record's own ref (omad-8c50i.59: that client's build).
    var lineRef = str(rec.a.ref) || ref
    var following = rec.a.channel || "stable"
    if (lineRef && (listsReleases(lineRef) || following !== "stable" || standingUndo(runs, rec.t.id, name)))
      act("versions", CHANNEL_SOURCES[sourceKind(lineRef)] || following !== "stable" ? "page.versions.hint" : "page.versions.hint.no_channels", 0xF03D6)
    var meta = [rec.a.version ? copy("page.installed", { "version": rec.a.version }) : copy("page.installed.unknown")]
    if (row.updateAvailable && rec.a.latest) meta.push(copy("page.update", { "version": rec.a.latest }))
    if (rec.a.channel && rec.a.channel !== "stable") meta.push(copy("page.channel", { "channel": rec.a.channel }))
    clients.push({
      "key": "c/" + rec.t.id, "target": rec.t.id, "ref": lineRef, "client": client, "installed": true, "row": row,
      "meta": meta.join(" · "), "chips": row.chips, "band": row.band,
      "primary": row.problem ? "reinstall" : (row.updateAvailable ? "update" : ""), "actions": actions
    })
  })
  // Where it is not installed: how likely the newest release loads there, when `info`
  // said, and Install here where it likely does. A client with a build of its own
  // (omad-8c50i.59) is judged, installed and versioned by that build; one the CLI could
  // not read has no verdict there, unless it is the page's own ref.
  var compat = info && info.latest ? info.latest.compat : {}
  var olderReleases = info && info.latest && info.latest.olderReleases ? info.latest.olderReleases : {}
  var loads = function(word) { return word === "verified" || word === "declared" || word === "likely" }
  statusTargets.forEach(function(t) {
    if (seen[t.id] || t.missing === true) return
    var own = ownBuild(t.id)
    var lineRef = own !== null ? own.ref : ref
    var verdict = own !== null && own.compat ? own.compat
      : (own === null || own.ref === ref) && compat.hasOwnProperty(t.id) ? str(compat[t.id]) : ""
    var works = loads(verdict)
    // Where the newest is not made for this client, the older version a GitHub look-back
    // found that is (omad-8c50i.78): Install here installs it, as `install` picks it. Only
    // on the page's own ref, which the read judged; another build has its own newest.
    var older = !works && lineRef === ref && olderReleases.hasOwnProperty(t.id) && loads(olderReleases[t.id].compat)
      ? olderReleases[t.id] : null
    var installable = !!lineRef && (works || older !== null)
    var actions = installable ? [{ "name": "install", "text": copy("page.install_here"), "glyph": String.fromCodePoint(0xF0415),
      "tooltip": withKey(copy("page.install_here"), "install", "page") }] : []
    // A version of its own choosing (1n2p.24), only where there is one (omad-8c50i.49):
    // where it works and its source lists releases, or, on GitHub, where its newest is
    // not made for this client and an older release may be (README's look-back). No
    // verdict yet, or none, offers nothing. A line without the addon needs only a ref, so a
    // pasted source no one names offers the same (omad-8c50i.80): its releases are read,
    // and one installed, by ref.
    var versionsWord = ""
    if (lineRef && works && listsReleases(lineRef)) versionsWord = "page.versions.choose"
    else if (lineRef && (verdict === "unlikely" || verdict === "blocked") && sourceKind(lineRef) === "gh") versionsWord = "page.versions.older"
    if (versionsWord) actions.push({ "name": "versions", "text": copy(versionsWord), "glyph": String.fromCodePoint(0xF03D6),
      "tooltip": withKey(copy(versionsWord), "versions", "page") })
    var said = older !== null ? copy("page.compat.older", { "version": older.version })
      : (COMPAT_WORDS.hasOwnProperty(verdict) ? copy(COMPAT_WORDS[verdict]) : "")
    clients.push({
      "key": "c/" + t.id, "target": t.id, "ref": lineRef, "client": t.displayName || t.id, "installed": false, "row": null,
      "meta": copy("page.not_installed") + (said ? " · " + said : ""),
      "chips": [], "band": "", "primary": installable ? "install" : "", "actions": actions
    })
  })

  // What's new (omad-8c50i.52): the newer releases' notes; with none newer, the installed
  // release's own, which the CLI sends only beside a changelog with no entries.
  var changelog = info && info.changelog ? info.changelog : null
  var newer = changelog && changelog.entries.length > 0
  var installedNotes = changelog && !newer && info.installedChangelog ? info.installedChangelog : null
  var shownNotes = newer ? changelog.entries : (installedNotes ? installedNotes.entries : [])
  // No More on {host} after them (omad-8c50i.89): the page's Web page is one click from
  // the release notes' page, so only an Updates row's notes, which have no Web page, link
  // out. The changelog keeps its moreUrl for them.

  // The clients sharing `id`'s AddOns folder, by their names: status's warning about
  // each group names its clients typed (`targets`), never in its message.
  var warnings = Array.isArray(i.statusWarnings) ? i.statusWarnings : []
  var sharingWith = function(id) {
    var others = []
    warnings.forEach(function(w) {
      var ids = w && w.code === "target_addons_shared" && Array.isArray(w.targets) ? w.targets : []
      if (ids.indexOf(id) === -1) return
      ids.forEach(function(t) { if (t !== id && others.indexOf(t) === -1) others.push(t) })
    })
    return others.map(function(t) { return sheetClient(statusTargets, t, "") })
  }
  var folders = records.map(function(rec) {
    var record = installedOn(rec.t.id)
    var client = sheetClient(statusTargets, rec.t.id, rec.t.key)
    var missing = rec.a.missingFolders || []
    var others = sharingWith(rec.t.id)
    return { "target": rec.t.id, "client": client, "folders": rec.a.folders,
      "leftOut": record ? record.leftOut : [],
      "missing": missing,
      "missingText": missing.length ? copy("page.folders.missing", { "n": missing.length, "folders": missing.join(", "), "client": client }) : "",
      "sharedText": others.length ? copy("page.folders.shared", { "client": client, "others": joinNames(others) }) : "" }
  })

  // What its TOCs need, and what needs it (`required_by`), each a page of its own.
  // A TOC requires folders: one an installed addon owns is that addon (DBM-Core is
  // DBM's, omad-z3ur), so it is neither listed as missing nor offered Install it. An
  // addon's own name wins over another's folder of the same name.
  var installedNames = {}
  listTargets.forEach(function(t) { t.addons.forEach(function(a) { installedNames[a.name.toLowerCase()] = a.name }) })
  listTargets.forEach(function(t) {
    t.addons.forEach(function(a) {
      (a.folders || []).forEach(function(f) {
        if (!installedNames.hasOwnProperty(f.toLowerCase())) installedNames[f.toLowerCase()] = a.name
      })
    })
  })
  // A TOC that requires one of the addon's own folders on its client (DBM-Core requiring
  // DBM-StatusBarTimers) needs the addon itself, and so does one whose folder resolves to
  // it: neither is listed (omad-8c50i.90). Folder names match without case, as WoW's do.
  var needNames = []
  ;(info ? info.installed : []).forEach(function(r) {
    if (!r.toc) return
    var own = r.folders.map(function(f) { return f.toLowerCase() })
    r.toc.dependencies.forEach(function(d) {
      if (own.indexOf(d.toLowerCase()) === -1 && needNames.indexOf(d) === -1) needNames.push(d)
    })
  })
  var needs = []
  needNames.forEach(function(d) {
    var known = installedNames.hasOwnProperty(d.toLowerCase()) ? installedNames[d.toLowerCase()] : ""
    if (known !== "" && known === name) return
    var entry = { "name": known || d, "installed": !!known }
    if (!needs.some(function(n) { return n.name === entry.name })) needs.push(entry)
  })
  var neededBy = []
  records.forEach(function(rec) { rec.a.requiredBy.forEach(function(n) { if (neededBy.indexOf(n) === -1) neededBy.push(n) }) })

  // Its Lua errors, per client, with the key of the Errors view's row (its error page).
  var errors = []
  var errorTargets = i.errors && Array.isArray(i.errors.targets) ? i.errors.targets : []
  errorTargets.forEach(function(e) {
    (Array.isArray(e.addons) ? e.addons : []).forEach(function(a) {
      if (a.addon !== name) return
      var client = sheetClient(statusTargets, e.id, "")
      var parts = [copy("page.errors.count", { "n": a.count, "client": client })]
      if (a["new"] > 0) parts.push(copy("errors.new", { "n": a["new"] }))
      errors.push({ "target": e.id, "client": client, "key": "a/" + e.id + "/" + a.addon, "text": parts.join(" · ") })
    })
  })

  // Its newest changes (1n2p.30), from History's read: at most ADDON_PAGE_CHANGES, each
  // opening its change's page; one undone since says so.
  var changes = name === "" ? [] : runs.filter(function(r) {
    return r.items.some(function(item) { return item.addon === name })
  }).slice(0, ADDON_PAGE_CHANGES).map(function(r) {
    return { "key": r.key, "title": r.title, "state": r.state,
      "text": copy(r.state === "undone" ? "page.change.undone" : "page.change", { "title": r.title, "when": whenText(r.at, nowMs) }) }
  })

  // Its Versions on one client, when `v` opened them: lines after the client lines, read
  // and installed by that line's own build (omad-8c50i.59), else the page's ref.
  var openOn = clients.filter(function(c) { return c.target === str(i.versionsFor) })[0] || null
  var versions = addonVersions(i, name, openOn && openOn.ref ? openOn.ref : ref, records, statusTargets, nowMs, clients.length,
    name || title)

  // The release notes the page's read brought, newest first, lines after the Versions'
  // (omad-z3ur): each version, its age, its whole text as the CLI sent it (omad-8c50i.42:
  // never cut again here), and folded to its first line but the newest, unless Enter or
  // a click changed it (`notesOpen`, by version).
  var notesOpen = i.notesOpen && typeof i.notesOpen === "object" ? i.notesOpen : {}
  var notesFirst = clients.length + versions.lines.length
  var notes = shownNotes.map(function(e, n) {
    var age = e.publishedAt ? (sinceText(e.publishedAt, nowMs) || dateText(e.publishedAt)) : ""
    var text = e.text
    var first = noteFirstLine(text)
    var foldable = first !== text.trim()
    var open = notesOpen.hasOwnProperty(e.version) ? notesOpen[e.version] === true : n === 0
    return { "kind": "note", "key": "n/" + n, "index": notesFirst + n, "version": e.version, "when": age, "text": text,
      "title": [e.version, age].filter(function(p) { return p !== "" }).join(" · "),
      "foldable": foldable, "folded": foldable && !open, "shown": foldable && !open ? first + " …" : text,
      "hint": foldable ? withKey(copy(open ? "page.notes.fold" : "page.notes.unfold"), "enter", "page") : "" }
  })

  var state = i.reading === true ? "reading" : (str(i.failed) !== "" ? "failed" : "")
  var why = ""
  if (state === "" && info && info.aboutWhy) {
    why = COPY.hasOwnProperty("page.why." + info.aboutWhy) ? copy("page.why." + info.aboutWhy) : copy("page.why.other")
  }
  // What's new without newer notes says why (omad-8c50i.52): "newer" only against the
  // installed version, a changelog with no entries; else the CLI's reason for none.
  var notesNone = ""
  if (info && !newer) {
    var notesWhy = "notes.why." + info.changelogWhy
    notesNone = changelog ? copy("page.notes.current")
      : (info.changelogWhy && COPY.hasOwnProperty(notesWhy) ? copy(notesWhy) : copy("notes.why.other"))
  }
  return {
    "name": name,
    "ref": ref,
    "link": link,
    "title": title,
    "summary": about && about.summary ? about.summary : (firstToc && firstToc.notes ? firstToc.notes : ""),
    "byline": byline,
    "facts": facts.join(" · "),
    "source": ref ? (SOURCE_WORDS[sourceKind(ref)] || copy("installed.source.unknown")) : "",
    "homepage": about ? about.homepage : "",
    "clients": clients,
    "versions": versions,
    // What the cursor walks: the client lines, then the Versions' lines, then the notes.
    "lines": clients.concat(versions.lines).concat(notes),
    "notes": notes,
    // The sentence over What's new when no newer notes came: "" with them.
    "notesNone": notesNone,
    "folders": folders,
    "needs": needs,
    "neededBy": neededBy,
    "errors": errors,
    "changes": changes,
    "state": state,
    "failed": str(i.failed),
    "why": why
  }
}

// How many of an addon's changes its page lists (the comment .23 left for 1n2p.30).
var ADDON_PAGE_CHANGES = 5

// What `y` on an addon page says it copied (omad-8c50i.51): the addon's source, and,
// when Search's box takes the ref (searchLink), that Search opens it. It never shows the
// ref itself, which the glossary keeps off screen (§6.3).
function refCopied(name, ref) {
  return copy(searchLink(ref) ? "page.copied" : "page.copied.local", { "owner": possessive(name) })
}

// A release note folded (omad-z3ur): its first line that says anything, trimmed.
function noteFirstLine(text) {
  var lines = str(text).split("\n")
  for (var i = 0; i < lines.length; i++) if (lines[i].trim() !== "") return lines[i].trim()
  return ""
}

// Install it, beside a dependency an addon page lists as not installed (omad-z3ur): on
// the cursored client line's client, and only a line where the addon itself is
// installed, never a guessed one. The name is what its TOC requires, and `install`
// resolves it as it resolves any name (the catalog, Tukui, WoWInterface). The view showed
// no release, so its preview always asks. `{text, action, note}`: the button's words
// (naming the client it would act on), the template run, or null and the note that
// says why nothing runs.
function dependencyInstall(line, name) {
  var dep = str(name)
  var ok = !!line && typeof line === "object" && line.installed === true && !line.kind && str(line.target) !== "" && dep !== ""
  if (!ok) return { "text": copy("page.needs.install.any"), "action": null, "note": copy("page.needs.choose") }
  return { "text": copy("page.needs.install", { "client": str(line.client) }),
    "action": { "template": "install", "slots": { "target": line.target, "ref": dep },
      "label": copy("activity.label.install", { "addon": dep }), "shown": [] },
    "note": "" }
}

// The newest of History's runs (historyRuns) that changed `name` on `target`, or null.
function lastAddonRun(runs, target, name) {
  return (Array.isArray(runs) ? runs : []).filter(function(r) {
    return r.targets.indexOf(target) !== -1 && r.items.some(function(item) { return item.addon === name })
  })[0] || null
}

// The update Versions' first line undoes (1n2p.24): `name`'s newest change on `target`,
// while it is an update that stands; else null. An installed line offers Versions for it
// (omad-8c50i.49).
function standingUndo(runs, target, name) {
  var run = lastAddonRun(runs, target, name)
  return run && run.kind === "update" && run.state === "undoable" ? run : null
}

// An addon page's Versions on one client (1n2p.24): `v` on a client line opens them,
// from the page's own `info --releases` read, asked for only then (GitHub's anonymous
// budget is small). `input` is addonPage's (`versionsFor`, the client they are open on,
// "" when closed; `releasesRead`, the service's `{selection, data, failed}`, whose
// `data` reduceInfo reduced, used only when it is this ref's; `history`); `records` its
// installed records (`{t, a}`); `first` the cursor index of the first line. The lines
// the cursor walks after the client lines:
//   - the undo of the addon's last update on that client, first, while it stands;
//   - one line per channel where it is installed (`update --channel`, previewed): the
//     one it follows marked, each with the newest release listed for it; off GitHub only
//     a channel other than stable it follows, and stable, the way back (omad-8c50i.49);
//   - each release listed, newest first, with its age, channel and how likely it loads
//     there; the installed one marked, and its pin with why; any other offers
//     `install --version --no-pin`, previewed, the panel asking after whether to pin it
//     (omad-8c50i.87).
// Each offered line has `request` ({template, slots, label}) for Enter. `called` is what a
// change's label calls the addon: its name, else the page's title (omad-8c50i.80). With
// no name (a pasted source no one names), only the releases, read and installed by `ref`:
// no record, no undo line, no channels, and nothing the CLI records is named by the title.
function addonVersions(input, name, ref, records, statusTargets, nowMs, first, called) {
  var target = str(input.versionsFor)
  var none = { "open": false, "target": "", "client": "", "state": "", "failed": "", "why": "", "lines": [] }
  if (target === "" || (name === "" && ref === "")) return none
  var client = sheetClient(statusTargets, target, "")
  var rec = records.filter(function(r) { return r.t.id === target })[0] || null
  var record = rec ? rec.a : null
  var read = input.releasesRead && typeof input.releasesRead === "object" && input.releasesRead.selection
    && input.releasesRead.selection.ref === ref ? input.releasesRead : null
  var info = read && read.data && typeof read.data === "object" ? read.data : null
  var releases = info && Array.isArray(info.releases) ? info.releases : []
  var failed = read ? str(read.failed) : ""
  var state = failed !== "" ? "failed" : (!info ? "reading" : "")
  var why = ""
  if (state === "" && info && info.releases === null) {
    why = COPY.hasOwnProperty("page.versions.why." + info.releasesWhy) ? copy("page.versions.why." + info.releasesWhy)
      : copy("page.versions.why.other")
  }
  var lines = []
  var push = function(line) {
    line.index = first + lines.length
    line.target = target
    lines.push(line)
  }
  var offer = function(text, glyph) {
    return [{ "name": "enter", "text": text, "glyph": String.fromCodePoint(glyph), "tooltip": withKey(text, "enter", "page") }]
  }
  // A change's label is its `--reason`: one line of at most LABEL_MAX_CHARS.
  var labelOf = function(text) { return text.length > LABEL_MAX_CHARS ? text.slice(0, LABEL_MAX_CHARS - 1) + "…" : text }

  // Its newest change on this client: an update that stands is undone first; a pin's
  // why comes from it (`pin`: the player's; `install` of a fixed version).
  var history = input.history || null
  var runs = historyRuns(history, statusTargets)
  var run = name ? lastAddonRun(runs, target, name) : null
  if (run && standingUndo(runs, target, name)) {
    var others = []
    var entries = history && Array.isArray(history.entries) ? history.entries : []
    entries.forEach(function(e) {
      if (e.run !== run.run || !e.targets.some(function(t) { return t.id === target })) return
      e.items.forEach(function(item) {
        if (item.addon && item.addon !== name && others.indexOf(item.addon) === -1) others.push(item.addon)
      })
    })
    var undo = historyUndo(run, target)
    push({ "kind": "undo", "key": "u/" + run.key, "title": copy("page.versions.undo", { "when": whenText(run.at, nowMs) }),
      "meta": [run.title].concat(others.length ? [copy("page.versions.undo.others", { "n": others.length })] : []).join(" · "),
      "chips": [], "band": "", "request": undo, "actions": offer(copy("history.action.undo"), 0xF054C) })
  }
  // A pin is the player's (`pin`), or came with a version installed by name (`install
  // --version`, a sync entry's `version`), which History records as the install, update
  // or sync that put it there.
  var pinWhy = ""
  if (record && record.pinned && run) {
    pinWhy = run.kind === "pin" ? copy("page.versions.pinned.by_you")
      : (["install", "update", "sync"].indexOf(run.kind) !== -1 ? copy("page.versions.pinned.fixed") : "")
  }

  // The channels, where it is installed: all three on GitHub, the one source that serves
  // them. Elsewhere a channel is only recorded, so only a channel other than stable
  // shows, followed, beside Follow stable releases, its way back (omad-8c50i.49).
  if (record) {
    var following = record.channel || "stable"
    CHANNELS.filter(function(channel) {
      return CHANNEL_SOURCES[sourceKind(ref)] === true || (following !== "stable" && (channel === "stable" || channel === following))
    }).forEach(function(channel) {
      var newest = releases.filter(function(r) { return r.channel === channel })[0] || null
      var current = following === channel
      var text = copy("page.versions.channel." + channel)
      push({ "kind": "channel", "key": "ch/" + channel, "channel": channel, "title": text,
        "meta": newest ? copy("page.versions.newest", { "version": newest.version }) : (releases.length ? copy("page.versions.none_listed") : ""),
        "chips": current ? [{ "text": copy("page.versions.following") }] : [], "band": current ? "accent" : "",
        "request": current ? null : { "template": "update_channel", "slots": { "target": target, "channel": channel, "addon": name },
          "label": labelOf(copy("page.versions.channel.label", { "channel": channel, "addon": name, "client": client })) },
        "actions": current ? [] : offer(text, 0xF04E1) })
    })
  }

  // The releases, newest first. One installed from here goes in unpinned (omad-8c50i.87);
  // once it is in, the panel asks whether to pin it (`pinAsk`, AddonPage.run and
  // Service.askPin, which names it as the install's answer does), when a newer release
  // on the channel it follows would come back with the next update.
  var follows = CHANNELS.indexOf(record && record.channel ? record.channel : "stable")
  releases.forEach(function(r, at) {
    var here = !!record && record.version === r.version
    var meta = []
    // When it came out, in a player's words (design doc §6.9): "yesterday 21:40", "9 Nov".
    var age = r.publishedAt ? whenText(r.publishedAt, nowMs) : ""
    if (age) meta.push(age)
    if (r.channel !== "stable") meta.push(copy("page.channel", { "channel": r.channel }))
    var verdict = r.compat.hasOwnProperty(target) ? r.compat[target] : ""
    if (COMPAT_WORDS.hasOwnProperty(verdict)) meta.push(copy(COMPAT_WORDS[verdict]))
    var passable = VERSION_PATTERN.test(r.version)
    if (!passable) meta.push(copy("page.versions.unsafe"))
    var chips = []
    if (here) chips.push({ "text": copy("page.versions.installed") })
    if (here && record.pinned) chips.push({ "text": pinWhy || copy("page.versions.pinned") })
    var offered = passable && !here && ref !== ""
    var newer = releases.slice(0, at).some(function(o) {
      var c = CHANNELS.indexOf(o.channel)
      return c !== -1 && c <= follows
    })
    push({ "kind": "release", "key": "r/" + r.version, "title": r.version, "meta": meta.join(" · "), "chips": chips,
      "band": here ? "accent" : "",
      // `addon`: the page's name for its failure's words, never a slot (omad-8c50i.85).
      "request": offered ? { "template": "install_version", "slots": { "target": target, "version": r.version, "ref": ref },
        "label": labelOf(copy("page.versions.install.label", { "addon": str(called) || name, "version": r.version, "client": client })),
        "addon": str(called) || str(name),
        "pinAsk": newer ? { "target": target, "ref": ref, "version": r.version } : null } : null,
      "actions": offered ? offer(copy("page.versions.install"), 0xF0415) : [] })
  })
  return { "open": true, "target": target, "client": client, "state": state, "failed": failed, "why": why, "lines": lines }
}

// -------------------------------------------------------------- the Errors view (1n2p.27)

// Who most likely threw an addon's errors, in words (design doc §6.6), from its kind,
// its strongest error's confidence and whether a blocked call named it.
function errorSourceText(a) {
  var errors = Array.isArray(a.errors) ? a.errors : []
  var blocked = errors.some(function(e) { return e.method === "protected_call" })
  if (blocked) return copy("errors.source.blocked", { "addon": a.addon })
  // The game's own taint report named it (omad-8u49); taint spreads, so a likelihood.
  if (a.kind === "addon" && errors.some(function(e) { return e.method === "taint" })) return copy("errors.source.taint")
  if (a.kind === "library") return copy("errors.source.library", { "addon": a.addon })
  if (a.kind === "blizzard") return copy("errors.source.blizzard")
  if (a.kind === "unknown") return copy("errors.source.unknown")
  return copy(a.confidence === "high" ? "errors.source.high" : a.confidence === "medium" ? "errors.source.medium" : "errors.source.low")
}

// One error's message as the widget may show it (M3-D21, design doc §6.6): Lua's and the
// client's own messages as written, an addon's own message only as its length.
function errorMessageText(e) {
  if (e.messageKind === "custom" || e.message === null) {
    return copy("errors.message.custom", { "n": e.messageChars === null ? 0 : e.messageChars, "chars": e.messageChars === null ? "?" : e.messageChars })
  }
  return e.message
}

// A stack frame is the addon's own when its path starts in the addon's folder.
function ownFrame(frame, addon) {
  var f = str(frame)
  return addon !== "" && f.indexOf(addon + "/") === 0
}

// The Errors view, in the filter (1n2p.27, design doc §2.3, §6.6): per client of `errors`,
// its header (its player name, its last play session's age, its new errors), then a
// card when it records no errors (Install BugGrabber where a build is known), each addon
// with errors, the ones with new errors first, then the most recent; a read cut short
// and the errors other players sent are lines. Each addon row has `index`, its cursor
// position across sections, and `restore`, whether it offers Restore its settings
// (restoreOffer over `lists`, the reduced `list` read; none read offers it, as rc.4 did).
function errorSections(errors, statusTargets, filter, nowMs, lists) {
  var targets = errors && Array.isArray(errors.targets) ? errors.targets : []
  var listTargets = lists && Array.isArray(lists.targets) ? lists.targets : []
  var sections = []
  var index = 0
  for (var i = 0; i < targets.length; i++) {
    var e = targets[i]
    if (filter && e.id !== filter) continue
    var status = targetById(statusTargets, e.id)
    var client = sheetClient(statusTargets, e.id, "")
    var count = []
    var lastSession = status && status.errors ? str(status.errors.lastSessionAt) : ""
    if (lastSession) count.push(copy("errors.last_session", { "age": sinceText(lastSession, nowMs) || dateText(lastSession) }))
    if (e["new"] > 0) count.push(copy("errors.new", { "n": e["new"] }))
    var addons = stableSort(e.addons.slice(), function(x, y) {
      if ((x["new"] > 0) !== (y["new"] > 0)) return x["new"] > 0 ? -1 : 1
      if (x.lastSeen !== y.lastSeen) return x.lastSeen > y.lastSeen ? -1 : 1
      return y.count - x.count
    })
    var rows = addons.map(function(a) {
      var meta = [plural(a.count, "time")]
      if (a["new"] > 0) meta.push(copy("errors.new", { "n": a["new"] }))
      if (a.lastSeen) meta.push(copy("errors.last_seen", { "age": sinceText(a.lastSeen, nowMs) || dateText(a.lastSeen) }))
      var first = a.errors.length ? a.errors[0] : null
      var chips = a.updateAvailable ? [{ "text": copy("errors.update_chip"), "urgent": false }] : []
      // The tag of its strongest current link (RG-61): "after update", "after a change".
      if (a.afterChange) chips.unshift({ "text": copy(a.afterChange.tag), "urgent": false })
      var actions = []
      if (a.updateAvailable) actions.push({ "name": "update", "glyph": String.fromCodePoint(0xF0CE1), "tooltip": withKey(copy("errors.action.update", { "addon": a.addon }), "update", "errors") })
      actions.push({ "name": "copy", "glyph": String.fromCodePoint(0xF018F), "tooltip": withKey(copy("errors.action.copy"), "copy", "errors") })
      var restore = restoreOffer(targetById(listTargets, e.id), { "name": a.addon, "managed": a.managed, "kind": a.kind }, client)
      if (restore.offered) actions.push({ "name": "restore", "glyph": String.fromCodePoint(0xF006F), "tooltip": withKey(copy("installed.action.restore"), "restore", "errors") })
      return {
        "kind": "addon", "key": "a/" + e.id + "/" + a.addon, "index": index++, "target": e.id, "client": client,
        "addon": a.addon, "version": a.version, "latest": a.latest, "updateAvailable": a.updateAvailable,
        "count": a.count, "new": a["new"], "source": errorSourceText(a), "meta": [errorSourceText(a)].concat(meta).join(" · "),
        "message": first ? errorMessageText(first) : "", "band": a["new"] > 0 ? "urgent" : "", "chips": chips,
        "actions": actions, "restore": restore, "entry": a
      }
    })
    var lines = []
    // Not read at all: a line, and never the card that offers BugGrabber, since nothing
    // says it is missing.
    if (e.unreadable) lines.push(copy("errors.unreadable"))
    // A folder under WTF that couldn't be listed (omad-lt1c6): the same, whether some
    // files were read or none. Never "No Lua errors" over a folder nobody looked into.
    if (e.unlisted) lines.push(copy("errors.unlisted"))
    if (e.partial) lines.push(copy("errors.partial"))
    if (e.received > 0) lines.push(copy("errors.received", { "n": e.received }))
    sections.push({
      "target": e.id, "title": client, "count": count.join(" · "), "lines": lines, "rows": rows,
      // No BugGrabber here: a card, never a row among errors (§2.3).
      "capture": e.capture === "none" && !e.unreadable && !e.unlisted ? {
        "text": copy(e.install ? "errors.capture.none" : "errors.capture.unknown", { "client": client }),
        "action": e.install && e.install.runnable ? e.install : null
      } : null,
      "empty": e.capture !== "none" && rows.length === 0 && !e.partial && !e.unlisted
    })
  }
  return sections
}

// The rows of errorSections, in cursor order.
function errorRows(sections) {
  var out = []
  for (var i = 0; i < sections.length; i++) out = out.concat(sections[i].rows)
  return out
}

// The error page of one addon row (§2.4): each distinct error, its message as the
// widget may show it, where, how often, whether it is new and when it was last seen,
// and its stack, the addon's own frames marked.
function errorPage(row, nowMs) {
  var entry = row && row.entry ? row.entry : { "errors": [] }
  return {
    "title": str(row ? row.addon : ""),
    "subtitle": row ? [str(row.source), plural(num(row.count), "time"), str(row.client)].filter(function(p) { return p !== "" }).join(" · ") : "",
    "errors": entry.errors.map(function(e) {
      var meta = [plural(e.count, "time")]
      if (e["new"]) meta.push(copy("errors.new_one"))
      if (e.lastSeen) meta.push(copy("errors.last_seen", { "age": sinceText(e.lastSeen, nowMs) || dateText(e.lastSeen) }))
      return {
        "fingerprint": e.fingerprint, "message": errorMessageText(e), "location": str(e.location), "meta": meta.join(" · "),
        "stack": e.stack.map(function(f) { return { "text": f, "own": ownFrame(f, entry.addon) } }),
        // When it began, and the change before it (RG-61).
        "firstSeen": e["new"] ? firstSeenText(e.firstSeen) : "",
        "change": changeSection(e.afterChange, nowMs)
      }
    })
  }
}

// When a new error began, in words (RG-61): its basis's or its reason's sentence, with
// the date it names. Empty when the binary says nothing.
function firstSeenText(f) {
  if (!f || !f.words) return ""
  var date = f.basis === "observed" ? (f.onsetByAt || f.at) : f.at
  return copy(f.words, { "date": date ? dateText(date) : copy("sheet.date.unknown") })
}

// The section "What changed before this" of one error (design 5.1, 7.7): one line per
// addon the change moved, the confidence word (always printed: a grade is never a colour
// alone), each weakening fact and unknown, and one button per command the binary gave:
// its ways back, then Not this update, which says the link is wrong (RG-80).
// A `low` link, or one that no longer stands (rejected, among others), is words only: the
// binary gives it no command, and the page adds none. Null with no link.
function changeSection(link, nowMs) {
  if (!link) return null
  var facts = []
  if (link.sameSession === true && !link.exact) facts.push(copy("errors.change.same_session"))
  else if (typeof link.cleanSessions === "number" && link.cleanSessions > 0) facts.push(copy("errors.change.clean", { "n": link.cleanSessions }))
  if (link.clientUpdate) facts.push(copy("errors.change.game_updated", { "from": link.clientUpdate.from, "to": link.clientUpdate.to }))
  facts = facts.concat(link.unknownWords.map(function(id) { return copy(id) }))
  // Gone back from, and the error came back all the same (RG-42): the binary says so by
  // the one command it gives, which offers the release again.
  var first = link.changed.length ? link.changed[0] : null
  var slots = { "from": first && first.fromVersion || "?", "to": first && first.toVersion || "?" }
  if (link.commands.some(function(c) { return c.action === "unskip" })) facts.push(copy("errors.change.returned", slots))
  var strong =link.current && (link.confidence === "high" || link.confidence === "medium")
  return {
    "heading": copy("errors.change.heading"),
    "when": copy("errors.change.when", { "kind": link.kind, "when": link.at ? (sinceText(link.at, nowMs) || dateText(link.at)) : "" }),
    "lines": link.changed.map(function(c) {
      return copy("errors.change.moved", { "addon": c.addon, "from": c.fromVersion || "?", "to": c.toVersion || "?" })
    }),
    "word": link.confidenceWords ? copy(link.confidenceWords) : "",
    "facts": facts,
    "state": link.stateWords ? copy(link.stateWords, { "date": link.judgedAt ? dateText(link.judgedAt) : "" }) : "",
    "buttons": strong ? link.commands.filter(function(c) { return !!c.run && c.run.runnable }).map(function(c) {
      var words = "errors.change.action." + c.action
      if (c.action === "reject_link" && link.kind !== "update") words += ".other"
      var label = copy(words, slots)
      // `running`: its name in the activity line and in a failure's words.
      return { "action": c.action, "label": label, "run": c.run,
        "running": c.action === "reject_link" ? copy("activity.label.reject_link") : label }
    }) : []
  }
}

// The page's main action (Enter, RG-61): the first way back of its first error that has
// one, the binary's best first. Never Not this update, which asks nothing first. Null
// when none.
function errorPageAction(page) {
  var errors = page && Array.isArray(page.errors) ? page.errors : []
  for (var i = 0; i < errors.length; i++) {
    var change = errors[i].change
    var ways = change ? change.buttons.filter(function(b) { return b.action !== "reject_link" }) : []
    if (ways.length) return ways[0]
  }
  return null
}

// `y`'s report (design doc §6.6): the addon, its version, the client and its version,
// and each error's strict text (an addon's own message as its length) with its stack,
// as plain text to paste in a bug report. Never raw details, so never another player's
// name.
function errorReport(row, statusTargets) {
  if (!row || !row.entry) return ""
  var status = targetById(statusTargets, row.target)
  var lines = [copy("errors.report.head", { "addon": row.addon, "version": row.version || "?", "client": row.client,
    "client_version": status && status.version ? " " + status.version : "" })]
  row.entry.errors.forEach(function(e) {
    lines.push("")
    lines.push(errorMessageText(e))
    lines.push("  " + copy("errors.report.where", { "location": str(e.location) || "?", "times": plural(e.count, "time") }))
    e.stack.forEach(function(f) { lines.push("  " + f) })
  })
  return lines.join("\n")
}

// The view the bar's middle click opens (design doc §2.5): Errors with new Lua errors,
// else Issues with a P0 or P1 problem, else Updates.
function urgentView(summary) {
  if (summary && summary.errors && summary.errors["new"] > 0) return "errors"
  if (summary && summary.issuesUrgent > 0) return "issues"
  return "updates"
}

// The rows of issueSections, in cursor order.
function issueRows(sections) {
  var out = []
  for (var i = 0; i < sections.length; i++) out = out.concat(sections[i].rows)
  return out
}

// `d`: what to dismiss, bound to the shown observation: the filtered client, or each
// client with new errors, with the token of the `errors` read the panel shows (one call
// per client: `--if-match` binds exactly its token's client).
function dismissPlan(errors, filter) {
  var clients = errors && Array.isArray(errors.targets) ? errors.targets : []
  return clients
    .filter(function(t) { return (!filter || t.id === filter) && t["new"] > 0 && !!t.dismissToken })
    .map(function(t) { return { "target": t.id, "token": t.dismissToken } })
}

// Search: the template for the filter. All searches every client in one request
// (`search_all`, no -t), so each result carries every client's hint.
function searchRequest(query, filter) {
  if (filter) return { "template": "search", "slots": { "target": filter, "query": query } }
  return { "template": "search_all", "slots": { "query": query } }
}

var INSTALLABLE_HINTS = ["yes", "likely"]

// Live search (design doc §2.3): a query is searched once typing has paused this long,
// and only from this many characters (Enter searches a shorter one at once). Each search
// can cost a GitHub search request (10 a minute without a token): the pause and the
// minimum keep a typed word to one or two.
var SEARCH_DEBOUNCE_MS = 400
var SEARCH_MIN_CHARS = 3

// Whether the box's text is searched as it is typed (after the pause).
function searchesLive(text) {
  var t = str(text).trim()
  return t.length >= SEARCH_MIN_CHARS && !searchLink(t)
}

// A pasted ref or link (README "Sources and refs"): the ref prefixes the CLI reads, and
// the https hosts it resolves links from. The widget only knows the shape; `info`
// resolves the text, and an install takes the ref `info` answered, never the text the
// player typed (M3-D2: typed text fills read-only templates only).
var LINK_PREFIXES = { "gh": "github", "git": "git", "wowi": "wowi", "tukui": "tukui", "wowace": "wowace", "url": "url" }
var LINK_HOSTS = {
  "github.com": "github", "www.github.com": "github",
  "wowinterface.com": "wowi", "www.wowinterface.com": "wowi", "cdn.wowinterface.com": "wowi",
  "tukui.org": "tukui", "www.tukui.org": "tukui",
  "wowace.com": "wowace", "www.wowace.com": "wowace", "repos.wowace.com": "wowace"
}
var LINK_MAX_CHARS = 512

// `{source, text}` when the box holds a ref or a link the CLI resolves, else null (the
// text is searched as words). Shapes, not lookups:
//   - `gh:owner/repo`, `wowi:<digits>`, `tukui:<slug>`, `wowace:<slug>…`, and `git:` or
//     `url:` followed by an https address;
//   - `https://` and a host above, with a path (GitHub's names an owner and a repository).
// Whitespace, control characters, credentials or a port in the host, and text past
// LINK_MAX_CHARS never are.
function searchLink(text) {
  var t = str(text).trim()
  if (t === "" || t.length > LINK_MAX_CHARS || /[\s\u0000-\u001f\u007f]/.test(t)) return null
  var prefixed = /^([a-z]+):(.+)$/.exec(t)
  if (prefixed && LINK_PREFIXES.hasOwnProperty(prefixed[1])) {
    var kind = prefixed[1]
    var rest = prefixed[2]
    var shaped = kind === "gh" ? /^[^\/]+\/[^\/]+$/.test(rest)
      : kind === "wowi" ? /^[0-9]+$/.test(rest)
      : kind === "git" || kind === "url" ? /^https:\/\/[^\/?#]+\//i.test(rest)
      : /^[^\/:]/.test(rest)
    return shaped ? { "source": LINK_PREFIXES[kind], "text": t } : null
  }
  var link = /^https:\/\/([^\/?#]+)([\/?#].*)?$/i.exec(t)
  if (!link) return null
  var host = link[1].toLowerCase()
  if (!LINK_HOSTS.hasOwnProperty(host)) return null
  var path = String(link[2] || "").split(/[?#]/)[0]
  var source = LINK_HOSTS[host]
  if (source === "github" ? !/^\/[^\/]+\/[^\/]+/.test(path) : path.replace(/\//g, "") === "") return null
  return { "source": source, "text": t }
}

// What the search box's hint says each verdict is, for one client: the words, and its
// rank (the best a result has across clients chooses the words under All). A row shows
// no verdict glyph (omad-8c50i.47): its meta line says the verdict first.
var SEARCH_VERDICTS = {
  "yes": { "word": "search.verdict.works", "rank": 4 },
  "likely": { "word": "search.verdict.likely", "rank": 3 },
  "unknown": { "word": "search.verdict.unknown", "rank": 2 },
  "abandoned": { "word": "search.verdict.abandoned", "rank": 1 },
  "unlikely": { "word": "search.verdict.not", "rank": 0 },
  "no": { "word": "search.verdict.not", "rank": 0 }
}

function searchVerdict(hint) {
  return SEARCH_VERDICTS.hasOwnProperty(hint) ? SEARCH_VERDICTS[hint] : SEARCH_VERDICTS.unknown
}

// Where a result is installed already, from `list -v` (reduced): the clients whose
// records hold its ref, or its name (ignoring case), each `{id, version}`.
function installedOf(result, lists) {
  return installedIn(result, installedIndex(lists))
}

// `list -v` (reduced) as installedIn looks it up: per client, the position of the first
// addon of each ref and of each name (lowercased). Built once for a page of results, so
// each result is looked up instead of scanning every addon: the catalog's 500 rows over
// 500 addons were half a million comparisons under Qt's engine (1n2p.38).
function installedIndex(lists) {
  var listTargets = lists && Array.isArray(lists.targets) ? lists.targets : []
  return listTargets.map(function(t) {
    var addons = Array.isArray(t.addons) ? t.addons : []
    var byRef = new Map()
    var byName = new Map()
    for (var i = 0; i < addons.length; i++) {
      var ref = str(addons[i].ref)
      var name = str(addons[i].name).toLowerCase()
      if (ref !== "" && !byRef.has(ref)) byRef.set(ref, i)
      if (name !== "" && !byName.has(name)) byName.set(name, i)
    }
    return { "id": str(t.id), "addons": addons, "byRef": byRef, "byName": byName }
  })
}

// installedOf, from installedIndex's index: on each client, its first addon with the
// result's ref or name.
function installedIn(result, index) {
  var name = str(result && result.name).toLowerCase()
  var ref = str(result && result.ref)
  var out = []
  index.forEach(function(t) {
    var at = ref !== "" && t.byRef.has(ref) ? t.byRef.get(ref) : -1
    var named = name !== "" && t.byName.has(name) ? t.byName.get(name) : -1
    if (named >= 0 && (at < 0 || named < at)) at = named
    if (at >= 0) out.push({ "id": t.id, "version": str(t.addons[at].version) })
  })
  return out
}

// Where a search result may be installed: every client on this computer with its hint
// and what that means in words (`words`, as the chooser lists it); only `yes` and
// `likely` are eligible (the CLI's own rule for its `commands`), and never a client that
// has it already (`installed`). `lists` (`list -v`, reduced) is optional.
function installTargets(result, statusTargets, lists) {
  return targetsFor(result, statusTargets, installedOf(result, lists))
}

// installTargets, with the result's installedOf already found. Each target's `ref` is
// what an install there takes: that client's own build when the catalog has one for it
// (the result's `builds`, omad-8c50i.59), else the result's ref.
function targetsFor(result, statusTargets, installed) {
  var hints = result && result.hints ? result.hints : {}
  var builds = result && result.builds && typeof result.builds === "object" ? result.builds : {}
  return liveTargets(statusTargets).map(function(t) {
    var hint = hints.hasOwnProperty(t.id) ? hints[t.id] : "unknown"
    var client = str(t.displayName) || str(t.id)
    var has = installed.some(function(i) { return i.id === t.id })
    var own = builds.hasOwnProperty(t.id) && typeof builds[t.id] === "string" && builds[t.id] !== "" ? builds[t.id] : ""
    return { "id": t.id, "client": client, "hint": hint, "installed": has, "ref": own || str(result && result.ref),
      "words": has ? copy("search.verdict.installed", { "client": client }) : copy(searchVerdict(hint).word, { "client": client }),
      "eligible": !has && INSTALLABLE_HINTS.indexOf(hint) >= 0 }
  })
}

// Where `i` or + installs a search result (omad-8c50i.60), from its row's `targets`:
// `{target}` for the scope's client when one is chosen (its line, else the row's ref
// there) or for the one client that can take it, `{chooser: true}` when two or more
// can, else null. One client goes straight to its plan sheet, whose title names it, so
// a hint is never made a destination silently and nothing asks twice; the chooser opens
// only where there is a choice. A target carries the ref an install there takes.
function installChoice(row, filter) {
  var targets = row && Array.isArray(row.targets) ? row.targets : []
  var scope = str(filter)
  if (scope) {
    var line = targets.filter(function(t) { return t && t.id === scope })[0]
    return { "target": line || { "id": scope, "ref": str(row && row.ref) } }
  }
  var eligible = targets.filter(function(t) { return !!t && t.eligible === true })
  if (eligible.length === 1) return { "target": eligible[0] }
  return eligible.length >= 2 ? { "chooser": true } : null
}

// One result's verdict in the scope (design doc §2.3, §6.3): `{words, action, note}`.
// For one client, its own hint in words; under All, how many clients it works on.
// `action` is what the row offers: "install" where a client is eligible, "check" (its
// page, whose `info` read decides) when no client's hint is known, else "" (Enter still
// opens its page). `note` is what `i` says when it installs nothing.
function searchVerdictOf(targets, filter) {
  var scoped = filter ? targets.filter(function(t) { return t.id === filter }) : targets
  if (scoped.length === 1) {
    var t = scoped[0]
    var v = searchVerdict(t.hint)
    var action = t.eligible ? "install" : (!t.installed && t.hint === "unknown" ? "check" : "")
    var note = t.installed ? copy("search.note.installed", { "client": t.client })
      : t.hint === "unknown" ? copy("search.note.unknown") : copy("search.note.not", { "words": copy(v.word, { "client": t.client }) })
    return { "words": copy(v.word, { "client": t.client }), "action": action, "note": action === "install" ? "" : note }
  }
  // The words count every client, the ones that have it too; what `i` may install
  // leaves those out.
  var count = function(hint) { return scoped.filter(function(t) { return t.hint === hint }).length }
  var m = scoped.length
  var works = count("yes")
  var likely = count("likely")
  var best = scoped.reduce(function(at, t) { return searchVerdict(t.hint).rank > searchVerdict(at).rank ? t.hint : at }, "no")
  var unknown = works + likely === 0 && scoped.some(function(t) { return t.hint === "unknown" })
  var words = works > 0 && likely > 0 ? copy("search.verdict.all.works_likely", { "n": works, "m": m, "k": likely })
    : works > 0 ? copy("search.verdict.all.works", { "n": works, "m": m })
    : likely > 0 ? copy("search.verdict.all.likely", { "n": likely, "m": m })
    : unknown ? copy("search.verdict.all.unknown")
    : best === "abandoned" ? copy("search.verdict.abandoned") : copy("search.verdict.all.not")
  var eligible = scoped.some(function(t) { return t.eligible })
  var check = !eligible && unknown && scoped.some(function(t) { return t.hint === "unknown" && !t.installed })
  var note = eligible ? "" : check ? copy("search.note.unknown")
    : works + likely > 0 ? copy("search.note.installed_where") : copy("search.note.not", { "words": words })
  return { "words": words, "action": eligible ? "install" : (check ? "check" : ""), "note": note }
}

// The installed marker (a chip): "installed 5.19.2" on the scope's client, else
// "installed on Retail" (or "on 3 clients") where other clients have it; null when no
// client does.
function installedChip(installed, statusTargets, filter) {
  if (installed.length === 0) return null
  var here = filter ? installed.filter(function(i) { return i.id === filter })[0] : null
  if (here) return { "text": here.version ? copy("search.chip.installed.version", { "version": here.version }) : copy("search.chip.installed"), "urgent": false }
  var names = installed.map(function(i) { return sheetClient(statusTargets, i.id, "") })
  return { "text": names.length > 2 ? copy("search.chip.installed.clients", { "n": names.length })
    : copy("search.chip.installed.on", { "clients": joinNames(names) }), "urgent": false }
}

// The Search view's rows (1n2p.25, design doc §2.3, §5.3), from what the panel holds:
// `rows` (the shown search answer's results, reduced), `link` (searchLink of the box's
// text, or null), `filter`, `statusTargets` (`status`'s clients), `lists` (`list -v`,
// reduced, for the installed marker) and `nowMs`. A link gives one row, "Install from
// GitHub", whose page resolves it; each result gives an AddonRow's fields: its name, its
// summary (`detail`), its verdict first on the meta line with the source, popularity,
// age and author after it, the installed and catalog chips, and the
// cursored row's actions. `action` is the row's install action ("install", "check" or
// ""), `note` what `i` says when it installs nothing, and `targets` its clients with
// their verdicts (installTargets, for the chooser).
function searchRows(input) {
  var i = input && typeof input === "object" ? input : {}
  var filter = str(i.filter)
  var statusTargets = Array.isArray(i.statusTargets) ? i.statusTargets : []
  var nowMs = typeof i.nowMs === "number" ? i.nowMs : Date.now()
  if (i.link && typeof i.link === "object") {
    var source = copy("search.link.source." + str(i.link.source))
    return [{
      "key": "link", "kind": "link", "name": "", "ref": "", "link": str(i.link.text),
      "title": copy("search.link.title", { "source": source }), "detail": "", "meta": str(i.link.text),
      "chips": [], "action": "open", "note": "", "targets": [],
      "actions": [{ "name": "enter", "glyph": String.fromCodePoint(0xF0142), "tooltip": withKey(copy("search.action.open_link"), "enter", "search") }]
    }]
  }
  var rows = Array.isArray(i.rows) ? i.rows : []
  var index = installedIndex(i.lists)
  var live = liveTargets(statusTargets)
  return rows.map(function(r, at) {
    var everywhere = installedIn(r, index)
    var targets = targetsFor(r, statusTargets, everywhere)
    var verdict = searchVerdictOf(targets, filter)
    var installed = everywhere.filter(function(x) { return !!targetById(live, x.id) })
    var chips = []
    var marker = installedChip(installed, statusTargets, filter)
    if (marker) chips.push(marker)
    if (r.source === "catalog") chips.push({ "text": copy("search.chip.catalog"), "urgent": false })
    var meta = [verdict.words]
    var kind = sourceKind(r.ref)
    meta.push(r.source === "catalog" || !SEARCH_SOURCES.hasOwnProperty(r.source) ? (SOURCE_WORDS[kind] || copy("installed.source.unknown"))
      : copy(SEARCH_SOURCES[r.source]))
    var popularity = popularityText(r)
    if (popularity) meta.push(popularity)
    var age = r.updatedAt ? sinceText(r.updatedAt, nowMs) : ""
    if (age) meta.push(copy("search.meta.updated", { "age": age }))
    if (r.author) meta.push(copy("page.by", { "author": r.author }))
    var actions = []
    if (verdict.action === "install") {
      actions.push({ "name": "install", "glyph": String.fromCodePoint(0xF0415), "tooltip": withKey(copy("search.action.install"), "install", "search") })
    } else if (verdict.action === "check") {
      actions.push({ "name": "enter", "glyph": String.fromCodePoint(0xF0142), "tooltip": withKey(copy("search.action.check"), "enter", "search") })
    }
    // Installed here: on the scope's client, or under All wherever it works (nothing
    // left to install).
    var here = filter ? installed.some(function(x) { return x.id === filter })
      : installed.length > 0 && verdict.action !== "install"
    return {
      "key": "r/" + at + "/" + str(r.ref), "kind": "result", "name": str(r.name), "ref": str(r.ref), "link": "",
      "title": str(r.name), "detail": str(r.summary), "meta": meta.join(" · "),
      "chips": chips, "action": verdict.action, "note": verdict.note, "targets": targets, "actions": actions,
      "installed": here
    }
  })
}

// The Search view with an empty box (1n2p.26): the built-in catalog (`search --catalog`,
// read for the scope: with `-t` for one client, so a name with variants is that client's
// build), as searchRows' rows, those not installed here first, each part in the CLI's
// order (by name). The CLI already leaves out what fits no client in scope. Every row is
// the catalog's, which the view's header line says, so no row carries its chip.
function catalogRows(input) {
  var mark = copy("search.chip.catalog")
  var rows = searchRows(input).map(function(r) {
    return Object.assign({}, r, { "chips": r.chips.filter(function(c) { return c.text !== mark }) })
  })
  return rows.filter(function(r) { return !r.installed }).concat(rows.filter(function(r) { return r.installed }))
}

// The catalog read for a scope: the template and its slots (All reads every client).
function catalogRequest(filter) {
  if (filter) return { "template": "catalog_target", "slots": { "target": filter } }
  return { "template": "catalog", "slots": {} }
}

// A search hit's own source, as a word (a catalog hit takes its ref's).
var SEARCH_SOURCES = { "wowi": "source.wowi", "tukui": "source.tukui", "github": "source.github" }

// Whether the read of `row`'s raw details failed (`{selection, data: null, failed}`):
// its page then says so, never "Reading…" (omad-xyip6.13).
function rawFailed(rawErrors, row) {
  if (!rawErrors || !rawErrors.selection || !row) return false
  if (rawErrors.selection.target !== row.target || rawErrors.selection.addon !== row.addon) return false
  return typeof rawErrors.failed === "string"
}

// `s`: the raw details of `row`'s errors, from the service's view-bound read (`{selection,
// data}`): null until the answer for this row arrives. Each error's raw message, then
// its raw stack.
function rawLines(rawErrors, row) {
  if (!rawErrors || !rawErrors.selection || !row) return null
  if (rawErrors.selection.target !== row.target || rawErrors.selection.addon !== row.addon) return null
  var targets = rawErrors.data && Array.isArray(rawErrors.data.targets) ? rawErrors.data.targets : []
  var lines = []
  for (var i = 0; i < targets.length; i++) {
    if (targets[i].id !== row.target) continue
    for (var j = 0; j < targets[i].addons.length; j++) {
      var a = targets[i].addons[j]
      if (a.addon !== row.addon) continue
      for (var k = 0; k < a.errors.length; k++) {
        var raw = a.errors[k].raw
        if (!raw) continue
        if (raw.message) lines.push(raw.message)
        for (var n = 0; n < raw.stack.length; n++) lines.push("  " + raw.stack[n])
      }
    }
  }
  return lines
}

// A search result's popularity: "2.1M downloads", "412 stars", or "".
function popularityText(row) {
  var compact = function(n) {
    if (n >= 1000000) return copy("number.millions", { "n": Math.round(n / 100000) / 10 })
    if (n >= 1000) return copy("number.thousands", { "n": Math.round(n / 100) / 10 })
    return String(n)
  }
  if (row && typeof row.downloads === "number") return copy("search.popularity.downloads", { "n": compact(row.downloads) })
  if (row && typeof row.stars === "number") return copy("search.popularity.stars", { "n": compact(row.stars) })
  return ""
}

// -------------------------------------------------------------- Backups, a backup's page and the restore chooser (F9, 1n2p.29)

// "412 kB", "15.9 MB", "212 GB" (design doc §6.9): decimal units, as the desktop's file
// manager shows them, with one decimal under 100.
function bytesText(n) {
  var value = num(n)
  if (value < 1000) return copy("size.b", { "n": value })
  var units = ["size.kb", "size.mb", "size.gb", "size.tb"]
  var at = -1
  while (value >= 999.5 && at < units.length - 1) {
    value /= 1000
    at++
  }
  return copy(units[at], { "n": value < 99.95 ? (Math.round(value * 10) / 10).toFixed(1) : String(Math.round(value)) })
}

// `parts` without the empty ones, joined by " · " (design doc §6.9: never a trailing
// separator).
function dotted(parts) {
  return parts.filter(function(p) { return typeof p === "string" && p !== "" }).join(" · ")
}

// A backup's kind in words (design doc §6.3): "made by you", "automatic, after play".
// `short` drops "automatic, " where a trigger says when ("after play"), as a row's title
// does.
function backupKindText(b, short) {
  var kind = str(b && b.kind)
  var trigger = str(b && b.trigger)
  if (kind === "auto" && (trigger === "pre_change" || trigger === "post_session")) {
    return copy((short ? "backup.kind.short." : "backup.kind.auto.") + trigger)
  }
  return COPY.hasOwnProperty("backup.kind." + kind) ? copy("backup.kind." + kind) : kind
}

// What a backup proves (M3-D47, design doc §6.3): "checked when made", "checked when
// imported" or "checked since" for a verified one; nothing for metadata only. A damaged
// one is a chip.
function backupProof(b) {
  if (!b || b.integrity !== "verified") return ""
  var baseline = str(b.baseline)
  return COPY.hasOwnProperty("backup.proof." + baseline) ? copy("backup.proof." + baseline) : copy("backup.proof.verified")
}

// A client's automatic backups as one state: "off"; "space_low", "no_reflink" or
// "failed", what keeps them from working; "on"; "" when nothing says.
function autoState(auto) {
  if (!auto || !auto.mode) return ""
  if (auto.mode === "off") return "off"
  var result = auto.last ? auto.last.result : ""
  if (result === "space_low") return "space_low"
  // Only `daily` needs clones: `daily-copy` copies where the drive cannot clone.
  if (auto.mode === "daily" && (auto.capability === "unsupported" || result === "no_reflink")) return "no_reflink"
  if (result === "failed") return "failed"
  return "on"
}

// A client's automatic backups in a sentence (design doc §7, omad-8c50i.12): "Automatic
// backups are on.", off, or what keeps them from working; "" when nothing says. The free
// space (`freeBytes`) shows only here, when low space paused them: elsewhere the number
// has nothing to be compared with.
function autoSentence(auto, freeBytes) {
  var state = autoState(auto)
  if (state === "") return ""
  if (state === "on") return copy("backups.auto.on")
  if (state === "off") return copy("backups.auto.off")
  if (state === "no_reflink") return copy("backups.auto.no_reflink")
  if (state === "failed") return copy("backups.auto.failed")
  // The widget is not told the floor below which they pause: it names the free space alone.
  return typeof freeBytes === "number" ? copy("backups.auto.space_low", { "free": bytesText(freeBytes) })
    : copy("backups.auto.space_low.unknown")
}

var RESTORE_GLYPH = 0xF006F
var DELETE_GLYPH = 0xF01B4

// When a backup's content was captured, as a player says it (§6.9).
function backupWhen(b, nowMs) {
  return whenText(b.capturedAt, nowMs) || dateText(b.capturedAt) || copy("backups.when.unknown")
}

// One backup as a row (design doc §5.3, UX-14, UX-40): when and why on the first line
// ("3 h ago · after play · “before the raid”"), its size and what it proves on the
// second; markers as chips ("in use"; "damaged", urgent, with the urgent band; "can't be
// restored"); and the cursored row's actions: restore a restorable backup, delete one
// no restore, export or verify is reading (M3-D48).
function backupRow(t, b, index, nowMs) {
  var damaged = b.integrity === "damaged"
  var chips = []
  if (b.busy) chips.push({ "text": copy("backups.chip.busy"), "urgent": false })
  if (damaged) chips.push({ "text": copy("backups.chip.damaged"), "urgent": true })
  else if (!b.restorable) chips.push({ "text": copy("backups.chip.unrestorable"), "urgent": false })
  var actions = []
  if (b.restorable) {
    actions.push({ "name": "restore", "glyph": String.fromCodePoint(RESTORE_GLYPH), "tooltip": withKey(copy("backups.action.restore"), "restore", "backups") })
  }
  if (!b.busy) {
    actions.push({ "name": "remove", "glyph": String.fromCodePoint(DELETE_GLYPH), "tooltip": withKey(copy("backups.action.delete"), "remove", "backups") })
  }
  return {
    "key": t.id + "/" + b.id, "index": index, "target": t.id, "id": b.id, "busy": b.busy === true, "restorable": b.restorable === true,
    "damaged": damaged, "at": dateText(b.capturedAt),
    "title": dotted([backupWhen(b, nowMs), backupKindText(b, true), b.reason ? copy("backups.reason", { "reason": b.reason }) : ""]),
    "meta": dotted([plural(num(b.files), "file"), bytesText(b.bytes), backupProof(b), b.consistency === "best_effort" ? copy("backups.writing") : ""]),
    "chips": chips, "band": damaged ? "urgent" : "", "actions": actions
  }
}

// A client's settings folder as `status` reports it (omad-8c50i.40): "absent" for a
// client never started, which has nothing to back up; "" from a binary before the field.
function wtfOf(statusTarget) {
  return statusTarget && statusTarget.backups ? str(statusTarget.backups.wtf) : ""
}

// A client card's lines (design doc §2.3, §7), only what the view's header has not said
// for every client in scope (omad-8c50i.12; `shared` is `{auto, none}`, null for a card
// that says all of its own): its automatic backups; how many backups and the room they
// take, with the newest's age, or "No backups yet." (its heading names the client), and
// for a client never started that there is nothing to back up yet (`client`, its player
// name, omad-8c50i.40); its undo data, when `status` measured it.
function backupCardLines(t, status, nowMs, shared, client) {
  var said = shared || { "auto": "", "none": false }
  var lines = []
  var absent = wtfOf(status) === "absent"
  var name = client || (status ? str(status.displayName) : "") || t.id
  var auto = autoSentence(t.auto, t.freeBytes)
  if (auto && auto !== said.auto) lines.push(auto)
  if (t.unreadable) {
    // Its folder couldn't be listed: what it holds is unknown, never "none yet".
    lines.push(copy("backups.unreadable"))
  } else if (t.total === 0) {
    if (absent) lines.push(copy("backups.nothing_yet", { "client": name }))
    else if (!said.none) lines.push(copy("state.empty.backups"))
  } else {
    // A card from `status` alone (the list unread) shows none, so it says no "0 shown".
    lines.push(dotted([copy("backups.count", { "n": t.total }), typeof t.bytes === "number" ? bytesText(t.bytes) : "",
      t.backups.length ? copy("backups.newest", { "when": backupWhen(t.backups[0], nowMs) }) : "",
      t.shown < t.total && !t.unlisted ? copy("backups.shown", { "shown": t.shown, "total": t.total }) : ""]))
    // Backups kept from before its settings folder went.
    if (absent) lines.push(copy("backups.nothing_now", { "client": name }))
  }
  var undo = status ? status.undoSnapshots : null
  if (undo && undo.count > 0) {
    lines.push(dotted([copy("backups.undo", { "n": undo.count }),
      typeof undo.bytes === "number" ? copy(undo.truncated ? "backups.undo.at_least" : "backups.undo.size", { "size": bytesText(undo.bytes) }) : "",
      undo.prunable > 0 ? copy("backups.undo.due", { "n": undo.prunable }) : ""]))
  }
  return lines
}

// The Backups view in the filter (design doc §2.3, 1n2p.29, omad-8c50i.12): `header`,
// the lines said once for every client in scope, and `sections`, a card per client (its
// player name and whether it runs; backUp, the client's `b`; its lines; cleanUp, true
// when retention would prune some of its undo data now) with its backups as rows,
// newest first as listed, walked by one cursor (`index`). The cleanup itself is the
// client's retention problem in Issues, repaired there like any problem: the widget
// lists problems generically and never matches one by its id (M4-D48), and composes no
// deletion of its own.
//
// The header holds the automatic-backup sentence the live clients in scope all share,
// with what a backup saves in every state ("Automatic backups are on." with when it
// saves them; any other state with "A backup saves …"; alone when the clients' states
// differ, omad-8c50i.40), and "No backups yet." when none of them has one; a card then
// says neither. A missing client's card says all of its own and counts for neither. A
// client never started (`backups.wtf` absent) has no Back up: nothing to back up yet.
function backupView(backups, filter, nowMs, statusTargets) {
  var listed = backups && Array.isArray(backups.targets) ? backups.targets : []
  var known = Array.isArray(statusTargets) ? statusTargets : []
  // `backup list` names only clients with backups: every other client `status` knows
  // gets its card, so "this drive can't make them for free" shows exactly where none is
  // ever made. Before the list answers (or when it never did), a card counts what
  // `status` counts, never "none yet" for a client that has some (omad-4h0d.20).
  var targets = listed.slice()
  for (var s = 0; s < known.length; s++) {
    var st = known[s]
    if (!st.backups || targetById(listed, st.id)) continue
    targets.push({ "id": st.id, "total": backups ? 0 : num(st.backups.count), "shown": 0, "unlisted": !backups,
      "bytes": st.backups.bytes, "freeBytes": st.backups.freeBytes, "auto": st.backups.auto, "backups": [],
      "unreadable": st.backups.unreadable === true })
  }
  targets = stableSort(targets, function(a, b) { return a.id < b.id ? -1 : a.id > b.id ? 1 : 0 })
  var scoped = targets.filter(function(t) { return !filter || t.id === filter })
  var live = scoped.filter(function(t) {
    var st = targetById(known, t.id)
    return !(st && st.missing === true)
  })
  var autos = live.map(function(t) { return autoSentence(t.auto, t.freeBytes) })
  var shared = {
    "auto": autos.length > 0 && autos[0] !== "" && autos.every(function(a) { return a === autos[0] }) ? autos[0] : "",
    "none": live.length > 0 && live.every(function(t) { return !t.unreadable && t.total === 0 })
  }
  var header = []
  if (shared.auto) {
    header.push(shared.auto + " " + copy(autoState(live[0].auto) === "on" ? "backups.auto.on.what" : "backups.what"))
  } else if (live.length > 0) {
    header.push(copy("backups.what"))
  }
  if (shared.none) header.push(copy("state.empty.backups"))
  var sections = []
  var index = 0
  for (var i = 0; i < scoped.length; i++) {
    var t = scoped[i]
    var status = targetById(known, t.id)
    var rows = []
    for (var j = 0; j < t.backups.length; j++) rows.push(backupRow(t, t.backups[j], index++, nowMs))
    // Titled with the client's player name, whether it runs (design doc §2.2).
    var group = clientGroup(known, t.id, "")
    sections.push({ "target": t.id, "title": group.title, "count": group.count,
      "lines": backupCardLines(t, status, nowMs, live.indexOf(t) >= 0 ? shared : null, sheetClient(known, t.id, "")),
      // null: never started, so nothing to back up yet (omad-8c50i.40).
      "backUp": wtfOf(status) === "absent" ? null : backupRequest(t.id, known),
      "cleanUp": !!status && !!status.undoSnapshots && status.undoSnapshots.prunable > 0, "rows": rows })
  }
  return { "header": header, "sections": sections }
}

// The Backups view's cards alone (backupView's `sections`).
function backupSections(backups, filter, nowMs, statusTargets) {
  return backupView(backups, filter, nowMs, statusTargets).sections
}

// `b`: the filtered client, or every client (no confirmation: creation is undoable and
// expected, M3-D9). The label names the client as `targets` (`status`'s) does.
function backupRequest(filter, targets) {
  if (filter) return { "template": "backup_target", "slots": { "target": filter }, "label": "Back up " + sheetClient(targets, filter, "") }
  return { "template": "backup_all", "slots": {}, "label": "Back up all" }
}

// Why `b` backs nothing up (omad-8c50i.40): the chosen client was never started, or no
// live client was, so no settings folder exists to back up; "" when one does, or when a
// binary before `backups.wtf` does not say (it runs, as before). Under every client,
// `backup create` backs up only the clients that have one.
function backupNothing(filter, targets) {
  var known = Array.isArray(targets) ? targets : []
  if (filter) {
    var t = targetById(known, filter)
    if (!t || wtfOf(t) !== "absent") return ""
    var kept = t.backups && num(t.backups.count) > 0
    return copy(kept ? "backups.nothing_now" : "backups.nothing_yet", { "client": sheetClient(known, filter, "") })
  }
  var live = known.filter(function(t) { return !!t && t.missing !== true })
  return live.length > 0 && live.every(function(t) { return wtfOf(t) === "absent" }) ? copy("backups.nothing_anywhere") : ""
}

// `x` on a backup: its deletion, previewed and bound (the plan sheet names it by date
// and kind). The label, recorded as the change's reason, names it by its client and the
// absolute time it was captured, never its id (UX-29).
function pruneRequest(row, targets) {
  return { "template": "prune_backup", "slots": { "target": row.target, "backup": row.id },
    "label": copy("backups.delete.label", { "owner": possessive(sheetClient(targets, row.target, "")), "at": row.at || row.id }) }
}

// Why restores on a client are off (M3-D29, design doc §6.4): it runs, or nobody can
// tell (the CLI refuses then too); "" when they are on.
function restoreBlocked(statusTargets, target) {
  var t = targetById(statusTargets, target)
  if (!t) return ""
  var client = sheetClient(statusTargets, target, "")
  if (t.running) return copy("restore.blocked", { "client": client })
  if (t.runningUnknown) return copy("restore.blocked.unknown", { "client": client })
  return ""
}

// The backup `id` of `target` in a reduced `backup list` (`{targets}`), else null.
function backupIn(listed, target, id) {
  var t = targetById(listed && listed.targets, target)
  for (var i = 0; t && i < t.backups.length; i++) if (t.backups[i].id === id) return t.backups[i]
  return null
}

// The addons and folders whose settings `backup` holds, as its page and the chooser list
// them: each entry of its `settings` (omad-8c50i.61) as `{name, version, folder}`, in the
// CLI's order, `folder` true for a folder listed alone (restored by `folder:<name>`) and
// `version` the one that wrote them. From a binary older than `settings`, the addons it
// recorded, as rc.4 read them; none when its manifest can't be read (`settings: null`).
function settingsHeld(backup) {
  if (!backup) return []
  if (Array.isArray(backup.settings)) {
    return backup.settings.map(function(s) { return { "name": s.addon, "version": str(s.capturedVersion), "folder": s.foldersFrom === "folder" } })
  }
  if (backup.settings === undefined && Array.isArray(backup.addons)) {
    return backup.addons.map(function(a) { return { "name": a.name, "version": str(a.version), "folder": false } })
  }
  return []
}

// `backup`'s settings entry for `who` (`{name, folder}`), else null (omad-8c50i.62). A
// managed addon is the entry under its name, ASCII case ignored, that is not a folder
// listed alone; a folder omaddons doesn't manage is any entry whose folders hold it. From
// a binary older than `settings`, the addon as the backup recorded it (`addons`, as rc.4
// read them), so only its version is known; nothing for `settings: null`.
function heldBy(backup, who) {
  if (!backup || typeof backup !== "object" || !who) return null
  var name = asciiLower(str(who.name))
  if (name === "") return null
  var named = function(folders) { return folders.some(function(f) { return asciiLower(f) === name }) }
  if (backup.settings === undefined) {
    var recorded = Array.isArray(backup.addons) ? backup.addons : []
    for (var r = 0; r < recorded.length; r++) {
      var a = recorded[r]
      if (who.folder === true ? named(a.folders || []) : asciiLower(a.name) === name) {
        return { "addon": a.name, "folders": a.folders || [], "foldersFrom": "backup", "capturedVersion": a.version || null }
      }
    }
    return null
  }
  if (!Array.isArray(backup.settings)) return null
  for (var i = 0; i < backup.settings.length; i++) {
    var s = backup.settings[i]
    if (who.folder === true ? named(s.folders) : s.foldersFrom !== "folder" && asciiLower(s.addon) === name) return s
  }
  return null
}

// The addons and folders whose settings backup `id` holds, from the service's view-bound
// `backup list -v` read (`{selection, data, failed}`): `{state, addons}`, state "reading"
// until the read for its client answers, "failed" (the read failed, it doesn't list the
// backup, or its manifest can't be read), "none" (it holds the game's own settings and no
// addon's) or "ready"; each `{name, version, folder}` (settingsHeld).
function backupAddons(detail, target, id) {
  if (!detail || !detail.selection || detail.selection.target !== target) return { "state": "reading", "addons": [] }
  if (detail.failed) return { "state": "failed", "addons": [] }
  if (!detail.data) return { "state": "reading", "addons": [] }
  var b = backupIn(detail.data, target, id)
  if (!b || b.settings === null) return { "state": "failed", "addons": [] }
  var held = settingsHeld(b)
  return { "state": held.length ? "ready" : "none", "addons": held }
}

// A backup's page (design doc §2.4, 1n2p.29), pushed by Enter on its row: its client,
// when and its kind; when exactly, its size and what it proves; its reason; the addons and
// folders whose settings it holds, each with the version that wrote them and a folder
// omaddons doesn't manage said so (each takes the cursor: Enter restores that one's
// settings from it, a folder by `folder:<name>`); Restore settings and Delete. Null when
// the backup is no longer listed.
function backupPage(backups, detail, target, id, statusTargets, nowMs) {
  var t = targetById(backups && backups.targets, target)
  var b = backupIn(backups, target, id)
  if (!b) return null
  var row = backupRow(t, b, 0, nowMs)
  var client = sheetClient(statusTargets, target, "")
  var held = backupAddons(detail, target, id)
  return {
    "target": target, "id": id, "client": client, "at": row.at,
    "header": dotted([client, backupWhen(b, nowMs), backupKindText(b, false)]),
    "facts": dotted([row.at, row.meta]),
    "reason": b.reason ? copy("backups.reason", { "reason": b.reason }) : "",
    "chips": row.chips, "restorable": row.restorable, "busy": row.busy,
    "blocked": row.restorable ? restoreBlocked(statusTargets, target) : "",
    "addonsState": held.state,
    "addonsText": held.state === "ready" ? "" : held.state === "none" ? copy("restore.no_addon_settings") : copy("backups.page." + held.state),
    "addons": held.addons.map(function(a, k) {
      return { "index": k, "name": a.name, "version": a.version, "folder": a.folder, "note": a.folder ? copy("restore.folder.note") : "",
        "text": a.name + (a.version ? " " + a.version : "") }
    })
  }
}

// A restore from `backup` on `target`, previewed in the plan sheet first: one addon's
// settings (`addon`), or all of the client's (`addon` ""). With `folder`, `addon` is a
// folder's name and the CLI restores exactly that folder (`--addon=folder:<name>`, one
// argv element whatever the name); the label keeps the plain name.
function restoreRequest(target, backup, addon, targets, folder) {
  if (addon) {
    return { "template": "restore_addon", "slots": { "target": target, "addon": (folder === true ? "folder:" : "") + addon, "backup": backup },
      "label": copy("restore.label.addon", { "owner": possessive(addon) }) }
  }
  return { "template": "restore", "slots": { "target": target, "backup": backup },
    "label": copy("restore.label.whole", { "owner": possessive(sheetClient(targets, target, "")) }) }
}

// Whether `target`'s client has `addon`'s settings now, from Addons' list (its
// `settingsSaved`, omad-8c50i.74): true, false, or undefined when nobody said.
function settingsSavedOn(lists, target, addon) {
  var t = targetById(lists && lists.targets, target)
  var name = asciiLower(addon)
  for (var i = 0; t && Array.isArray(t.addons) && i < t.addons.length; i++) {
    if (asciiLower(t.addons[i].name) === name) return typeof t.addons[i].settingsSaved === "boolean" ? t.addons[i].settingsSaved : undefined
  }
  return undefined
}

// Whether a row offers Restore its settings (omad-8c50i.74): exactly where the restore
// chooser has something to run for that addon or folder, and otherwise why `r` opens
// nothing. `listTarget` is the client's reduced `list` target (null: not read); `who`
// is {name, managed, kind}, an Errors row's `addon`, `managed` and `kind` (an Addons row
// is a managed addon); `client` the client's name. Returns {offered, folder (restore it
// by `folder:<name>`), why}.
// - `Blizzard` and `unknown` are no addon: nothing to restore.
// - A managed addon: offered where a restorable backup holds its settings (put back) or
//   the client has some (cleared); not where there is no restorable backup or no
//   settings anywhere.
// - A folder omaddons doesn't manage: offered where a backup holds its settings, by
//   folder; never a clear (`--addon <F>` of a folder no backup holds is `not_found`).
// A fact the CLI couldn't tell (a folder it couldn't list) or never printed (an older
// binary) offers it, as rc.4 did: the chooser and the preview then say what is there.
function restoreOffer(listTarget, who, client) {
  var w = who && typeof who === "object" ? who : {}
  var name = str(w.name)
  var no = function(why) { return { "offered": false, "folder": false, "why": why } }
  var yes = function(folder) { return { "offered": true, "folder": folder === true, "why": "" } }
  if (w.kind === "blizzard") return no(copy("restore.not_addon.blizzard"))
  if (w.kind === "unknown") return no(copy("restore.not_addon.unknown"))
  var t = listTarget && typeof listTarget === "object" ? listTarget : null
  if (!t) return yes(false)
  var key = asciiLower(name)
  if (w.managed === true) {
    var addons = Array.isArray(t.addons) ? t.addons : []
    var a = addons.filter(function(x) { return !!x && asciiLower(x.name) === key })[0] || null
    if (a && a.settingsBackedUp === true) return yes(false)
    if (t.restorableBackups === 0) return no(copy("restore.none", { "client": str(client) }))
    // None now and, as far as anyone can tell, none in a backup.
    if (a && a.settingsSaved === false && a.settingsBackedUp === false) return no(copy("restore.no_settings", { "addon": name }))
    return yes(false)
  }
  if (!Array.isArray(t.backedUpFolders)) return yes(false)
  var held = t.backedUpFolders.some(function(f) { return asciiLower(f) === key })
  return held ? yes(true) : no(copy("restore.no_backup", { "owner": possessive(name) }))
}

// The restore chooser (design doc §2.4, 1n2p.29, omad-8c50i.62): which settings, from
// which backup. `input`: {origin, step, target, addon, folder, backup, backups, detail,
// lists, statusTargets, nowMs, navigated}. Per backup it offers for one addon or folder
// what `backup restore --addon` would do from it: put back where its `settings` names it,
// Clear where they don't and the client has the addon's settings now (or nobody said; a
// folder is never cleared), and nothing otherwise; all of the client's settings from any
// backup. It lists nothing until the client's `-v` read answers ("Reading backups…").
//
// From an addon (origin "addon"; `folder` for a folder omaddons doesn't manage) it opens
// on `backup`, else the newest restorable backup holding its settings, else the newest:
// "From: {backup}" (a choice opening step "backup", every restorable backup newest first
// with what each holds; the `from` text when there is one), its settings (put back, Clear,
// or a disabled line saying none are there), then all of the client's; the narrow one
// first (design doc J6: r, Enter, y). From a backup (origin "backup") it offers one
// addon's settings (step "addon": which, from its `settings`) or all of them; the one it
// holds by name when it holds one; only all of them when it holds no addon's.
//
// Returns {title, from, note, blocked, choices, start, empty, direct}: `note` says its
// `settings` couldn't be read; each choice {key, text, note, enabled, next, backup, run},
// `next` the step it opens, `backup` the backup it picks and `run` the restore it
// previews ({template, slots, label}). `direct` is the run of the one choice left when
// the chooser, as the player opened it (not `navigated`), asks nothing more: one enabled
// choice, a restore, no broader than what the player asked for (never all of a client's
// settings from an addon) and no `note`; the plan sheet is then the one question
// (omad-8c50i.60's rule). The chooser decides no folder, file or version: the CLI's
// preview does (D7). While the client runs, or nobody can tell, nothing restores (M3-D29).
function restoreChooser(input) {
  var i = input || {}
  var target = str(i.target)
  var addon = str(i.addon)
  var folder = i.folder === true
  var origin = i.origin === "addon" ? "addon" : "backup"
  var step = i.step === "backup" || i.step === "addon" ? i.step : "scope"
  var nowMs = typeof i.nowMs === "number" ? i.nowMs : Date.now()
  var targets = Array.isArray(i.statusTargets) ? i.statusTargets : []
  var client = sheetClient(targets, target, "")
  var blocked = restoreBlocked(targets, target)
  var owner = possessive(addon)
  var out = { "title": "", "from": "", "note": "", "blocked": blocked, "choices": [], "start": 0, "empty": "", "direct": null }
  // The client's `-v` read: its backups, the freshest, and whose settings each holds.
  var mine = !!i.detail && !!i.detail.selection && i.detail.selection.target === target
  var failed = mine && !!i.detail.failed
  var detailed = targetById(mine && i.detail.data ? i.detail.data.targets : null, target)
  var unread = failed ? copy("restore.failed", { "owner": possessive(client) }) : copy("restore.reading")
  var describe = function(b) { return dotted([backupWhen(b, nowMs), backupKindText(b, true)]) }
  var whole = function(id) {
    return { "key": "whole", "text": copy("restore.whole", { "owner": possessive(client) }), "note": copy("restore.whole.note"),
      "enabled": blocked === "", "next": "", "backup": "", "run": restoreRequest(target, id, "", targets) }
  }
  if (origin === "addon") {
    out.title = copy(step === "backup" ? "restore.title.backup" : "restore.title.owner", { "owner": owner, "client": client })
    // Which backup holds the addon's settings is in the `-v` read: until it answers the
    // chooser opens on none, so it never moves to another under the player.
    if (!detailed) {
      out.empty = unread
      return out
    }
    var who = { "name": addon, "folder": folder }
    var restorable = detailed.backups.filter(function(b) { return b.restorable })
    var holding = restorable.filter(function(b) { return heldBy(b, who) !== null })
    var backupId = str(i.backup) || (holding.length ? holding[0].id : restorable.length ? restorable[0].id : "")
    if (step === "backup") {
      // What each holds of the addon's settings: the version that wrote them, that it
      // holds them, or none (nothing said when its `settings` is unknown).
      var holds = function(b) {
        var h = heldBy(b, who)
        if (h && h.capturedVersion) return addon + " " + h.capturedVersion
        if (!Array.isArray(b.settings)) return ""
        return copy(h ? "restore.backup.held" : "restore.backup.none", { "owner": owner })
      }
      out.choices = restorable.map(function(b) {
        return { "key": b.id, "text": dotted([describe(b), holds(b)]), "note": "", "enabled": true, "next": "", "backup": b.id, "run": null }
      })
      for (var k = 0; k < out.choices.length; k++) if (out.choices[k].backup === backupId) out.start = k
      out.empty = copy("restore.none", { "client": client })
      return out
    }
    var chosen = backupIn({ "targets": [detailed] }, target, backupId)
    if (!chosen || !chosen.restorable) {
      out.empty = chosen ? copy("restore.unrestorable") : copy("restore.none", { "client": client })
      return out
    }
    var held = heldBy(chosen, who)
    var known = Array.isArray(chosen.settings)
    var version = held ? str(held.capturedVersion) : ""
    var run = restoreRequest(target, backupId, addon, targets, folder)
    var own
    if (held || !known) {
      // Put back; where the backup's `settings` is unknown, offered as rc.4 offered it,
      // and its preview says what it does.
      own = { "key": "addon", "text": copy(version ? "restore.addon.written" : "restore.addon", { "owner": owner, "version": version }),
        "note": "", "enabled": blocked === "", "next": "", "backup": "", "run": run }
    } else if (!folder && settingsSavedOn(i.lists, target, addon) !== false) {
      own = { "key": "clear", "text": copy("restore.clear", { "owner": owner }), "note": copy("restore.clear.note"),
        "enabled": blocked === "", "next": "", "backup": "", "run": run }
    } else {
      own = { "key": "none", "text": copy("restore.addon", { "owner": owner }), "note": copy("restore.addon.none"),
        "enabled": false, "next": "", "backup": "", "run": null }
    }
    if (chosen.settings === null) out.note = copy("backups.page.failed")
    // One restorable backup: no list to open, so it is said, not offered.
    if (restorable.length > 1) {
      out.choices.push({ "key": "from", "text": copy("restore.from", { "backup": describe(chosen) }), "note": "", "enabled": true,
        "next": "backup", "backup": "", "run": null })
    } else out.from = copy("restore.from", { "backup": describe(chosen) })
    out.start = out.choices.length
    out.choices.push(own, whole(backupId))
  } else {
    out.title = copy(step === "addon" ? "restore.title.addon" : "restore.title.client", { "client": client })
    // Until the `-v` read answers, nothing: a choice listed now could go when it does.
    // A read that failed leaves Backups' own line for the backup, and all of its settings.
    var id = str(i.backup)
    var detailedBackup = backupIn({ "targets": detailed ? [detailed] : [] }, target, id)
    var listedBackup = detailedBackup || backupIn(i.backups, target, id)
    if (!detailed && !failed) {
      out.empty = unread
      return out
    }
    if (!listedBackup || !listedBackup.restorable) {
      out.empty = listedBackup ? copy("restore.unrestorable") : failed ? unread : copy("restore.none", { "client": client })
      return out
    }
    out.from = copy("restore.from", { "backup": describe(listedBackup) })
    // Whose settings it holds is unknown: the read failed, doesn't list it, or its
    // manifest can't be read. All of them stay offered, and the chooser says why only
    // those are.
    var unknown = !detailedBackup || detailedBackup.settings === null
    var legacy = !unknown && detailedBackup.settings === undefined
    var entries = unknown ? [] : settingsHeld(detailedBackup)
    var restoreEntry = function(e) { return restoreRequest(target, id, e.name, targets, e.folder) }
    if (unknown) out.note = copy("backups.page.failed")
    if (step === "addon") {
      out.choices = entries.map(function(e) {
        return { "key": e.name, "text": e.name + (e.version ? " " + e.version : ""), "note": e.folder ? copy("restore.folder.note") : "",
          "enabled": blocked === "", "next": "", "backup": "", "run": restoreEntry(e) }
      })
      out.empty = copy("restore.no_addons")
      return out
    }
    // A binary older than `settings` (rc.4): "One addon's settings" always, as it offered.
    if (legacy || entries.length > 1) {
      out.choices.push({ "key": "one", "text": copy("restore.one"), "note": "", "enabled": blocked === "", "next": "addon", "backup": "", "run": null })
    } else if (entries.length === 1) {
      var e = entries[0]
      out.choices.push({ "key": "addon", "text": copy(e.version ? "restore.addon.written" : "restore.addon", { "owner": possessive(e.name), "version": e.version }),
        "note": e.folder ? copy("restore.folder.note") : "", "enabled": blocked === "", "next": "", "backup": "", "run": restoreEntry(e) })
    }
    out.choices.push(whole(id))
  }
  // One choice left, as the player opened it: its plan sheet is the question (3a).
  var enabled = out.choices.filter(function(c) { return c.enabled })
  if (i.navigated !== true && out.note === "" && enabled.length === 1 && enabled[0].run && !(origin === "addon" && enabled[0].key === "whole")) {
    out.direct = enabled[0].run
  }
  return out
}

// ------------------------------------------------------------ the bar button (1n2p.16)
//
// What the bar button shows (design doc §2.5), pure, from `status`'s reduced model and
// the service's context. `state` is the headline, the most pressing first:
//   broken     no binary, another build, a status that failed, or no answer ever read;
//   starting   no answer yet;
//   stale      no answer for longer than the safety net behind the doorbell;
//   empty      no client on this computer;
//   attention  new Lua errors or a P0 or P1 problem;
//   updates    updates wait;
//   idle       nothing to do.
// A check or a change the player waits on spins the glyph in any state but broken, and
// a client that runs is `playing` on a fresh answer. Each state shows a glyph or a mark
// besides its colour: the spinner, the badge, dimming, and one mark under the badge,
// the most pressing of broken, stale, attention and running. decided: the running mark
// replaces nothing but yields to the attention mark (the tooltip still says which
// client runs); starting and empty share a look, dimmed with no mark, because neither
// has anything to show yet and the tooltip says which.
//
// The section came here from Model.js (omad-8c50i.63), with the bar's functions from its
// window events and first run sections; barStaleAfterMs stays there, beside the settings
// and deadlines it reads.

var BAR_STATES = ["broken", "starting", "stale", "empty", "attention", "updates", "idle"]
// How often the service recomputes the bar with nothing else changing: the stale mark
// and the tooltip's ages follow the clock.
var BAR_TICK_MS = 30000
// The marks' glyphs (design doc §5.4): md-alert_circle, md-clock_outline, md-alert,
// md-play.
var BAR_MARK_GLYPHS = { "broken": 0xF0028, "stale": 0xF0150, "attention": 0xF0026, "running": 0xF040A }
// The marks drawn in the urgent colour; the others take the bar's foreground.
var BAR_URGENT_MARKS = ["broken", "attention"]

// What needs the player, counted over `status`'s summary: new local Lua errors, the P0
// and P1 problems (`urgent` is the two together: the badge's reason for the urgent
// colour, UX-30), every problem, and updates.
function barCounts(summary) {
  var errors = summary && summary.errors ? num(summary.errors["new"]) : 0
  var urgentIssues = summary ? num(summary.issuesUrgent) : 0
  return {
    "errors": errors,
    "urgentIssues": urgentIssues,
    "issues": summary ? num(summary.issuesTotal) : 0,
    "urgent": errors + urgentIssues,
    "updates": summary && summary.updates ? num(summary.updates.available) : 0
  }
}

// The clients a fresh answer says run.
function barRunning(targets) {
  return liveTargets(targets).filter(function(t) { return t.running === true })
}

// barState without its tooltip. `status` is reduceStatus's model (null before an
// answer); `ctx` is `{phase, working, nowMs, answeredAtMs, staleAfterMs}`: the service's
// phase ("starting", "ok", "missing", "unreachable", "incompatible"), whether
// Model.barWorking holds, the clock, when the last status was applied, and
// barStaleAfterMs. The stale bar keeps what the last answer said, dimmed.
function barFacts(status, ctx) {
  var c = ctx && typeof ctx === "object" ? ctx : {}
  var phase = str(c.phase) || "starting"
  var failed = !!status && status.failed === true
  var summary = status && !failed && status.summary ? status.summary : null
  var targets = summary && Array.isArray(status.targets) ? status.targets : []
  var counts = barCounts(summary)
  var level = liveTargets(targets).length === 0 ? "empty"
    : counts.urgent > 0 ? "attention" : counts.updates > 0 ? "updates" : "idle"
  var age = typeof c.nowMs === "number" && num(c.answeredAtMs) > 0 ? c.nowMs - c.answeredAtMs : 0
  var state = level
  if (phase === "missing" || phase === "incompatible" || failed || (phase === "unreachable" && !summary)) state = "broken"
  else if (!summary) state = "starting"
  else if (num(c.staleAfterMs) > 0 && age > c.staleAfterMs) state = "stale"
  var shown = state === "stale" ? level : state
  var playing = ["attention", "updates", "idle"].indexOf(state) !== -1 && barRunning(targets).length > 0
  var spinning = c.working === true && state !== "broken"
  var mark = ["broken", "stale", "attention"].indexOf(state) !== -1 ? state : playing ? "running" : ""
  return {
    "state": state,
    "badge": shown === "attention" ? counts.urgent : shown === "updates" ? counts.updates : 0,
    "badgeUrgent": shown === "attention",
    "urgent": shown === "attention",
    "dimmed": ["broken", "starting", "stale", "empty"].indexOf(state) !== -1,
    "spinning": spinning,
    "playing": playing,
    "mark": mark,
    "markUrgent": BAR_URGENT_MARKS.indexOf(mark) !== -1
  }
}

// What the bar shows: barFacts with its tooltip and its headline, `{state, badge,
// badgeUrgent, urgent, dimmed, spinning, playing, mark, markUrgent, tooltip[], headline}`.
// `headline` is the tooltip's first line, what the bar counts or what keeps it from
// saying; "" exactly when the state is idle with nothing to count, not even a problem
// that needs no attention (omad-8c50i.48).
function barState(status, ctx) {
  var bar = barFacts(status, ctx)
  var parts = barTooltipParts(status, ctx)
  bar.tooltip = parts.lines
  bar.headline = parts.headline
  return bar
}

// The bar's headline, "" for a model with none.
function barHeadline(bar) {
  return bar && typeof bar === "object" ? str(bar.headline) : ""
}

// The bar button's name for a screen reader (1n2p.40, omad-8c50i.48): the widget, then its
// headline, what the count counts or what keeps the bar from saying ("WoW addons: 2 new
// Lua errors · 1 update"); the widget alone with nothing to count ("WoW addons").
function barAccessibleName(bar) {
  var head = barHeadline(bar)
  return head === "" ? copy("bar.accessible") : copy("bar.accessible.summary", { "summary": head })
}

// The bar button's description for a screen reader (omad-8c50i.48): the tooltip's lines
// other than the headline, joined with ". ", so a bar with nothing to count keeps its
// first real line ("Updates checked 4 min ago. Left: open · …"). "" for no model.
function barDescription(bar) {
  var tip = listOf(bar && typeof bar === "object" ? bar.tooltip : null).map(str)
  var head = barHeadline(bar)
  return (head !== "" && tip[0] === head ? tip.slice(1) : tip).join(". ")
}

// One kind of fact per part, urgent first (design doc §2.5): new Lua errors, problems
// that need attention, updates, then the other problems when none needs attention.
function barParts(errors, urgentIssues, issues, updates) {
  var parts = []
  if (errors > 0) parts.push(copy("bar.errors", { "n": errors }))
  if (urgentIssues > 0) parts.push(copy("bar.urgent", { "n": urgentIssues }))
  if (updates > 0) parts.push(copy("bar.updates", { "n": updates }))
  if (urgentIssues === 0 && issues > 0) parts.push(copy("bar.problems", { "n": issues }))
  return parts
}

// The click hints, the middle click's view named for what it opens now (urgentView).
function barHints(summary) {
  return copy("bar.hints", { "view": VIEW_TITLES[urgentView(summary)] })
}

// The tooltip, a line each (design doc §2.5, §6.3): the headline ("2 new Lua errors · 3
// updates", or what keeps the bar from saying), one line per client with something to
// say ("Retail · 3 updates · running") and the computer's own problems, the last
// check's age, then the click hints. Clients by their player name, never an id.
function barTooltip(status, ctx) {
  return barTooltipParts(status, ctx).lines
}

// The tooltip's lines and its headline, `{headline, lines[]}`: the headline is `lines[0]`,
// but "" when a fresh answer has nothing to count, where no line says so and the tooltip
// starts with its next line (omad-8c50i.48: "no errors needs no text").
function barTooltipParts(status, ctx) {
  var c = ctx && typeof ctx === "object" ? ctx : {}
  var facts = barFacts(status, c)
  var headed = function(lines) { return { "headline": lines[0], "lines": lines } }
  if (facts.state === "broken") {
    var phase = str(c.phase)
    // Another contract: the panel card's own title, which says which of the two is
    // behind (`ctx.incompatible.kind`, too_new when unknown, as phaseCard; omad-8c50i.29).
    var behind = c.incompatible && c.incompatible.kind === "too_old" ? "too_old" : "too_new"
    var head = phase === "missing" ? "bar.missing" : phase === "incompatible" ? "card." + behind + ".title"
      : status && status.failed === true ? "bar.failed" : "bar.unreachable"
    return headed([copy(head), copy("bar.hints.broken")])
  }
  if (facts.state === "starting") return headed([copy("bar.starting"), barHints(null)])
  var summary = status.summary
  var targets = Array.isArray(status.targets) ? status.targets : []
  var live = liveTargets(targets)
  var lines = []
  if (facts.state === "stale") {
    lines.push(copy("bar.stale", { "age": sinceText(new Date(num(c.answeredAtMs)).toISOString(), c.nowMs) }))
  }
  if (live.length === 0) {
    lines.push(copy("bar.empty"))
    lines.push(barHints(summary))
    return headed(lines)
  }
  var counts = barCounts(summary)
  var head = barParts(counts.errors, counts.urgentIssues, counts.issues, counts.updates)
  // No counts, no counts line: a stale bar keeps its "Last heard" line as the headline.
  if (head.length) lines.push(head.join(" · "))
  var headline = lines.length ? lines[0] : ""
  for (var i = 0; i < targets.length; i++) {
    var t = targets[i]
    var issues = Array.isArray(t.issues) ? t.issues : []
    var urgent = issues.filter(function(issue) { return issue && issue.urgent === true }).length
    var parts = t.missing === true ? [copy("client.not_found")]
      : barParts(t.errors ? num(t.errors["new"]) : 0, urgent, issues.length, t.updates ? num(t.updates.available) : 0)
    if (t.missing !== true && t.running === true) parts.push(copy("client.running"))
    if (parts.length) lines.push(copy("bar.client", { "client": t.displayName || t.id, "facts": parts.join(" · ") }))
  }
  var machine = Array.isArray(status.issues) ? status.issues : []
  if (machine.length) {
    var machineUrgent = machine.filter(function(issue) { return issue && issue.urgent === true }).length
    lines.push(copy("bar.client", { "client": copy("issues.section.machine"),
      "facts": barParts(0, machineUrgent, machine.length, 0).join(" · ") }))
  }
  if (live.some(function(t) { return t.runningUnknown === true })) lines.push(copy("bar.running_unknown"))
  var oldest = oldestCheck(live, "")
  var since = oldest ? sinceText(oldest, c.nowMs) : ""
  if (since) lines.push(copy("bar.checked", { "age": since }))
  // With no addon managed anywhere there is nothing to check yet (omad-8c50i.4).
  else if (!oldest) lines.push(copy(managesNone(live, "") ? "bar.no_addons" : "bar.unchecked"))
  lines.push(barHints(summary))
  return { "headline": headline, "lines": lines }
}

// ---------------------------------------------------------- the activity bar (1n2p.18)
//
// Which request has an activity, and its start, are Model.js's (activityKind,
// activityStart); what follows is the activity itself, as events move it, and what the
// pinned bar and the rows say of it. Moved whole from Model.js's activity section
// (omad-xro11).

// What the pinned activity bar says while something the player waits on runs (design
// doc §2.1, §6.4). Each lane's running request may have one activity:
// `{kind, lane, id, resource, template, label, op, preview, mode, phase, current, total,
// target, ref, startedAt, lastEventAt, events, cancellable, rows}`.
// - `kind`: `change` (a change the player asked for), `check` (an update check, asked or
//   automatic), `read` (a read the player asked for that asks the sources: a search,
//   release notes). Background work the player did not ask for (settings checkpoints,
//   Lua error reads, `status`) has none (M3-D11).
// - `phase`, `current`, `total`, `target`, `ref`: the last progress event. What an event
//   is about is its typed `target` and `ref`, never its free-text `message` (UX-32).
// - `rows`: the rows a change moves, by key (`<target id>/<addon>`): `{target, addon,
//   ref, phase, current, total}`, `phase` "" until an event reaches the row.

// A run quiet this long says it is still working; one this long says how long it has
// run; a row that changed says so this long (design doc §2.1).
var ACTIVITY_STALL_MS = 30000
var ACTIVITY_ELAPSED_MS = 5000
var ACTIVITY_ROW_DONE_MS = 4000

var PROGRESS_PHASES = ["fetch", "download", "verify", "stage", "commit", "copy"]

// What a change does, by its template (a change without a plan to name it).
var TEMPLATE_OPS = {
  "update_all": "update", "update_all_auto": "update", "update_target": "update", "update_addon": "update", "install": "install",
  "reinstall": "reinstall", "remove": "remove", "pin": "pin", "unpin": "unpin", "dismiss_errors": "dismiss",
  "backup_target": "backup", "backup_all": "backup", "restore": "restore", "restore_addon": "restore",
  "prune_backup": "prune", "doctor_fix": "repair", "doctor_fix_target": "repair"
}

// The changes whose own work is copying settings: their `copy` phase is the job, never
// the day's checkpoint taken before a change.
var SETTINGS_OPS = ["backup", "restore"]

// The ref `list` records for `addon` on `target` (ignoring ASCII case), or "".
function listedRef(lists, target, addon) {
  var ts = lists && Array.isArray(lists.targets) ? lists.targets : []
  var wanted = asciiLower(str(addon))
  for (var i = 0; i < ts.length; i++) {
    if (!ts[i] || ts[i].id !== target || !Array.isArray(ts[i].addons)) continue
    for (var j = 0; j < ts[i].addons.length; j++) {
      var a = ts[i].addons[j]
      if (a && asciiLower(str(a.name)) === wanted) return str(a.ref)
    }
  }
  return ""
}

// The rows change `r` moves: its plan's items, else the one addon its slots name. A
// preview moves none: it only asks what it would do.
function activityRows(r, lists) {
  var rows = {}
  if (r.preview === true) return rows
  var add = function(target, addon) {
    if (!target || !addon) return
    rows[target + "/" + addon] = { "target": target, "addon": addon, "ref": listedRef(lists, target, addon),
      "phase": "", "current": 0, "total": 0 }
  }
  var selection = r.plan && r.plan.approval && Array.isArray(r.plan.approval.selection) ? r.plan.approval.selection : []
  for (var i = 0; i < selection.length; i++) {
    if (selection[i]) add(str(selection[i].target_id), str(selection[i].addon))
  }
  var slots = r.slots && typeof r.slots === "object" ? r.slots : {}
  if (selection.length === 0 && TEMPLATE_OPS.hasOwnProperty(str(r.template))) add(str(slots.target), str(slots.addon))
  return rows
}

// Whether a row's ref is the event's: GitHub refs compare without case, as the CLI's
// do; every other ref is compared the same way, a near miss being harmless here.
function sameRef(a, b) {
  return a !== "" && b !== "" && asciiLower(a) === asciiLower(b)
}

// Activity `a` after one NDJSON line's `event` at `nowMs`: its phase and counts, what it
// is about, and the rows the event names (a client's rows for a stage or commit, a
// ref's rows for a fetch, the one row of a ref on a client for a download or verify).
// Anything but a progress event leaves it as it was.
function activityProgress(a, event, nowMs) {
  if (!a || !event || typeof event !== "object" || event.event !== "progress") return a
  var phase = PROGRESS_PHASES.indexOf(event.phase) !== -1 ? event.phase : ""
  var next = {}
  for (var key in a) if (a.hasOwnProperty(key)) next[key] = a[key]
  next.phase = phase
  next.current = num(event.current)
  next.total = num(event.total)
  next.target = str(event.target)
  next.ref = str(event.ref)
  next.lastEventAt = num(nowMs)
  next.events = num(a.events) + 1
  var rows = {}
  for (var k in a.rows) {
    if (!a.rows.hasOwnProperty(k)) continue
    var row = a.rows[k]
    var named = (next.target !== "" || next.ref !== "") && (next.target === "" || row.target === next.target)
      && (next.ref === "" || sameRef(row.ref, next.ref))
    rows[k] = !named ? row : { "target": row.target, "addon": row.addon, "ref": row.ref, "phase": phase,
      "current": next.current, "total": next.total }
  }
  next.rows = rows
  return next
}

// The changes whose commit puts addons in place: theirs is "installing", every other
// change's "finishing" (a remove installs nothing).
var INSTALLING_OPS = ["update", "install", "reinstall"]

// A phase in words (design doc §6.4). `copy` during a change is the day's settings
// checkpoint taken before it; in a backup or restore it is the job.
function phaseWord(phase, op) {
  if (PROGRESS_PHASES.indexOf(phase) === -1) return ""
  if (phase === "copy" && SETTINGS_OPS.indexOf(op) === -1) return copy("activity.phase.checkpoint")
  if (phase === "commit" && INSTALLING_OPS.indexOf(op) === -1) return copy("activity.phase.commit.other")
  return copy("activity.phase." + phase)
}

// " (2 of 5)", or "" without a count (an announcement counts nothing yet).
function countText(current, total) {
  return num(total) > 0 && num(current) > 0 ? " " + copy("activity.count", { "current": current, "total": total }) : ""
}

// "12 s", "1 min 5 s".
function durationText(ms) {
  var s = Math.max(0, Math.floor(num(ms) / 1000))
  return s < 60 ? copy("activity.seconds", { "s": s }) : copy("activity.minutes", { "m": Math.floor(s / 60), "s": s % 60 })
}

// The keys of a change's rows, in order.
function activityRowKeys(a) {
  return a && a.rows ? Object.keys(a.rows).sort() : []
}

// The clients a change's rows are on, by id, in order.
function activityClients(a) {
  var out = []
  var keys = activityRowKeys(a)
  for (var i = 0; i < keys.length; i++) if (out.indexOf(a.rows[keys[i]].target) === -1) out.push(a.rows[keys[i]].target)
  return out
}

// The activity bar's first words: what runs, by name. A read says its label, which the
// service takes from Words.js and which names the addon or client it reads
// (omad-8c50i.23); one with none, its resource's words.
function activityHeadline(a, targets) {
  if (a.kind === "check") return copy("activity.check")
  if (a.kind === "read") {
    if (str(a.label) !== "") return a.label
    var read = a.resource === "search" ? "activity.search" : (a.resource === "changelog" ? "activity.changelog"
      : (a.resource === "addon_info" ? "activity.addon_info" : ""))
    return copy(read || "activity.verb.generic")
  }
  var keys = activityRowKeys(a)
  var verb = a.op && COPY.hasOwnProperty("activity.verb." + a.op) ? copy("activity.verb." + a.op) : ""
  if (a.preview || !verb || keys.length === 0) return a.label
  var clients = activityClients(a)
  var client = clients.length === 1 ? sheetClient(targets, clients[0], "") : ""
  if (keys.length === 1) return copy("activity.change.one", { "verb": verb, "addon": a.rows[keys[0]].addon, "client": client })
  if (clients.length === 1) return copy("activity.change.client", { "verb": verb, "n": keys.length, "client": client })
  return copy("activity.change.clients", { "verb": verb, "n": keys.length, "m": clients.length })
}

// The activity bar's detail: the last event in words ("DBM, downloading (2 of 3)"), or
// what a preview is doing before any; "" when there is nothing to add.
function activityDetail(a, targets) {
  if (a.events === 0) {
    if (!a.preview) return ""
    return copy(a.mode === "match" ? "activity.preview.match" : (a.mode === "bind" ? "activity.preview.bind" : "activity.preview.confirm"))
  }
  var word = phaseWord(a.phase, a.op)
  if (!word) return ""
  var count = countText(a.current, a.total)
  if (a.kind !== "change") return word + count
  // The one row the event names, else the client it names when the change has several.
  var named = []
  var keys = activityRowKeys(a)
  if (a.ref !== "") {
    for (var i = 0; i < keys.length; i++) {
      var row = a.rows[keys[i]]
      if (sameRef(row.ref, a.ref) && (a.target === "" || row.target === a.target)) named.push(row)
    }
  }
  var subject = named.length === 1 ? named[0].addon
    : (a.target !== "" && activityClients(a).length > 1 ? sheetClient(targets, a.target, "") : "")
  return (subject ? subject + ", " : "") + word + count
}

// What the activity bar shows for activity `a` at `nowMs`, or null when nothing runs:
// `{kind, text, fraction, elapsed, stalled, cancellable}`. A check and a read say only
// their count ("Checking for updates (12 of 42)"); a change says what it changes and
// the last step ("Updating 3 addons on Retail: DBM, downloading (2 of 3)"). `fraction`
// is -1 without a count (indeterminate). `elapsed` is how long it has run, after 5 s;
// `stalled` says it is still working after 30 s without news. A count reaching its
// total is not the end: the answer is (cached downloads report nothing).
function activityView(a, targets, nowMs) {
  if (!a || typeof a !== "object") return null
  var headline = activityHeadline(a, targets)
  var detail = activityDetail(a, targets)
  var text = a.kind !== "change"
    ? headline + (a.events > 0 && num(a.total) > 0 && num(a.current) > 0 ? countText(a.current, a.total) : "…")
    : headline + (detail ? ": " + detail : "…")
  var now = num(nowMs)
  var ran = now - num(a.startedAt)
  var quiet = now - num(a.lastEventAt)
  return {
    "kind": a.kind,
    "text": text,
    "fraction": num(a.total) > 0 ? Math.max(0, Math.min(1, num(a.current) / num(a.total))) : -1,
    "elapsed": ran >= ACTIVITY_ELAPSED_MS ? durationText(ran) : "",
    "stalled": quiet >= ACTIVITY_STALL_MS ? copy("activity.stalled", { "time": durationText(quiet) }) : "",
    "cancellable": a.cancellable === true
  }
}

// The activity the bar shows of the lanes' `{mutation, network, local}`: a change
// first, then a check or read; null when the player waits on nothing.
function shownActivity(lanes) {
  var l = lanes && typeof lanes === "object" ? lanes : {}
  return l.mutation || l.network || l.local || null
}

// What a row says while a change runs on it, or just after: `{pending, text}`, or null
// when it is neither. `done` is the service's `{<key>: word}` of rows that changed.
function activityRow(a, key, done) {
  var k = str(key)
  if (a && a.kind === "change" && a.rows && a.rows.hasOwnProperty(k)) {
    var row = a.rows[k]
    var verb = a.op && COPY.hasOwnProperty("activity.verb." + a.op) ? copy("activity.verb." + a.op) : copy("activity.verb.generic")
    var word = phaseWord(row.phase, a.op)
    return { "pending": true, "text": verb + "…" + (word ? " " + word + countText(row.current, row.total) : "") }
  }
  if (done && typeof done === "object" && done.hasOwnProperty(k)) return { "pending": false, "text": str(done[k]) }
  return null
}

// "Next: Update Retail": the change that waits for this one, else a check that waits
// for the network lane; "" when nothing waits.
function queuedText(queues) {
  var q = queues && typeof queues === "object" ? queues : {}
  var mutation = Array.isArray(q.mutation) ? q.mutation : []
  for (var i = 0; i < mutation.length; i++) {
    if (mutation[i] && mutation[i].priority === "user") return copy("activity.next", { "label": str(mutation[i].label) })
  }
  var network = Array.isArray(q.network) ? q.network : []
  for (var j = 0; j < network.length; j++) {
    if (network[j] && network[j].resource === "check") return copy("activity.next", { "label": copy("activity.check") })
  }
  return ""
}

// Whether the bar spins (design doc §2.5, 1n2p.16's `working`): a change the player
// asked for runs, or a check runs or waits to.
function barWorking(lanes, queues) {
  var l = lanes && typeof lanes === "object" ? lanes : {}
  if (l.mutation && l.mutation.kind === "change") return true
  if (l.network && l.network.kind === "check") return true
  var network = queues && Array.isArray(queues.network) ? queues.network : []
  for (var i = 0; i < network.length; i++) if (network[i] && network[i].resource === "check") return true
  return false
}

// --------------------------------------------------------- the views' states (1n2p.19)
//
// What Model.viewState reads to say what a view shows around its rows (its section there
// says what, and when), and the Addons view's rows: their orders, the rows, their count
// and a row's action. Moved whole from Model.js's section, but for viewState, which
// reads the argv rules (forgetAction), and notesFor, whose words the copy guard's
// allowlist names in Model.js (omad-xro11).

// The resource each view reads.
// Issues lists `status`'s problems and its warnings: the frame's own read.
var VIEW_RESOURCES = { "updates": "list", "installed": "list", "search": "search", "errors": "errors", "issues": "status", "backups": "backups",
  "history": "history" }
// The codes that mean a source did not answer: on the last check's warnings (the check
// then showed what it remembered) or its failed items.
var SOURCE_TROUBLE = ["network", "http_status", "rate_limited", "offline", "stale_check"]
// A state's glyph (design doc §5.4): loading spins, a failure alerts, an empty view shows
// its own (all good is a check), and so does one client's empty view while another
// client has rows (`filteredEmpty`): its sentence is the same good news, naming the
// client (omad-prpj). An Updates view with nothing managed in scope is no good news:
// it says what the Addons view says empty, under the Addons view's glyph
// (omad-8c50i.7).
var STATE_GLYPHS = { "firstLoad": 0xF04E6, "failed": 0xF0028 }
var EMPTY_GLYPHS = { "updates": 0xF05E0, "installed": 0xF0431, "search": 0xF0349, "errors": 0xF05E0, "issues": 0xF05E0, "backups": 0xF003C,
  "history": 0xF02DA }

// The last `outdated` run (Check now, or the background check), as the Updates view
// qualifies its rows: when it ran, and whether a source did not answer, from the codes
// of its warnings, its failed items and its error. `sources` are the source kinds
// (`sourceKind`) whose answers it showed from memory because they did not answer, and
// `staleAt` the oldest of those answers' fetch times, from its typed `stale_answers`
// (omad-vsi8); an older omaddons gives none, and the notice then names no source.
function reduceCheck(env, outcome) {
  var out = { "at": "", "trouble": false, "failed": 0, "outcome": str(outcome), "sources": [], "staleAt": "" }
  if (!envelopeOk(env)) {
    out.trouble = outcome !== "ok"
    return out
  }
  var codes = Array.isArray(env.warnings) ? env.warnings.map(function(w) { return w && typeof w === "object" ? str(w.code) : "" }) : []
  if (env.ok && env.data && typeof env.data === "object") {
    out.at = str(env.data.checked_at)
    var targets = Array.isArray(env.data.targets) ? env.data.targets : []
    for (var i = 0; i < targets.length; i++) {
      var items = targets[i] && Array.isArray(targets[i].items) ? targets[i].items : []
      for (var j = 0; j < items.length; j++) if (items[j] && items[j].status === "failed") out.failed++
    }
    var stale = Array.isArray(env.data.stale_answers) ? env.data.stale_answers : []
    for (var k = 0; k < stale.length; k++) {
      var answer = stale[k] && typeof stale[k] === "object" ? stale[k] : {}
      var kind = sourceKind(answer.ref)
      if (out.sources.indexOf(kind) === -1) out.sources.push(kind)
      var at = str(answer.fetched_at)
      if (!isNaN(instantMs(at)) && (!out.staleAt || instantMs(at) < instantMs(out.staleAt))) out.staleAt = at
    }
  } else if (env.error && typeof env.error === "object") {
    codes.push(str(env.error.code))
  }
  out.trouble = out.failed > 0 || codes.some(function(c) { return SOURCE_TROUBLE.indexOf(c) !== -1 })
  return out
}

// The Updates view's offline notice for a check with trouble: how many addons could not
// be checked; else which sources did not answer and how old the answer shown is
// ("Couldn't reach GitHub; showing what it said 2 hours ago."); else, without typed
// sources (an older omaddons, or the check itself failed), that some did not answer.
function checkTroubleText(check, nowMs) {
  if (num(check.failed) > 0) return copy("state.notice.check_failed", { "n": num(check.failed) })
  var sources = Array.isArray(check.sources) ? check.sources : []
  var age = sinceText(str(check.staleAt), nowMs)
  if (sources.length === 0 || !age) return copy("state.notice.check_unreachable")
  var names = []
  sources.forEach(function(kind) {
    var name = sourceWords(kind)
    if (names.indexOf(name) === -1) names.push(name)
  })
  return copy("state.notice.check_unreachable_named", { "n": names.length, "sources": joinNames(names), "age": age })
}

// The resources the lanes read now or will next (`running`, the local and network lanes'
// requests; `queues`, theirs), for viewState's `refreshing`.
function readingResources(running, queues) {
  var out = []
  var add = function(r) { if (r && typeof r.resource === "string" && out.indexOf(r.resource) === -1) out.push(r.resource) }
  var q = queues && typeof queues === "object" ? queues : {}
  var requests = (Array.isArray(running) ? running : [])
    .concat(Array.isArray(q.local) ? q.local : [], Array.isArray(q.network) ? q.network : [])
  requests.forEach(add)
  return out
}

// The KEYMAP action whose key presses each state action's button (PanelView.stateAction
// runs the same as the key): a view's own KEYMAP decides the key, so a remapped key
// follows. An action no key presses has none here.
var STATE_ACTION_KEYS = { "see_take_over": "enter", "not_now": "not_now", "search": "search", "check": "check", "backup": "backup" }

// A state's button: its words, and a tooltip naming the key that presses it in `view`
// ("Check for updates (c)"), else "" (omad-8c50i.46: never a key drawn beside it).
function stateAction(name, view) {
  var text = copy("state.action." + name)
  var key = STATE_ACTION_KEYS.hasOwnProperty(name) ? STATE_ACTION_KEYS[name] : ""
  var hint = key && view ? keyHint(key, view) : ""
  return { "name": name, "text": text, "tooltip": hint ? withKey(text, key, view) : "" }
}

function stateNotice(kind, sentence, action) {
  return { "kind": kind, "sentence": sentence, "action": action || null }
}

// The quiet line over rows a read is replacing (design doc §7.2): "Searching…" while a
// newer query runs over the last one's results (1n2p.25), else "Refreshing…": never
// "Updating…", the verb of a pending update (omad-8c50i.33).
function refreshingText(view) {
  return copy(view === "search" ? "state.refreshing.search" : "state.refreshing")
}

// Whether the service holds the view's data: the search's only for the query and client
// it was asked with.
function viewHas(view, s, query, filter) {
  if (view === "updates" || view === "installed") return !!s.lists
  if (view === "errors") return !!s.errors
  // Issues reads nothing of its own: `status`'s answer is its data.
  if (view === "issues") return !!s.summary
  if (view === "backups") return !!s.backups
  if (view === "history") return !!s.history
  if (view === "search") {
    var selection = s.search && s.search.selection && typeof s.search.selection === "object" ? s.search.selection : null
    return !!selection && selection.query === query && selection.target === filter
  }
  return false
}

// When the view's data was read, as an age ("25 min ago"), or "earlier".
function readAge(view, s, nowMs) {
  var at = view === "errors" ? num(s.errorsAt) : view === "backups" ? num(s.backupsAt) : view === "history" ? num(s.historyAt)
    : view === "search" || view === "issues" ? 0 : num(s.listsAt)
  return at > 0 ? sinceText(new Date(at).toISOString(), nowMs) : copy("state.age.unknown")
}

// The search's skipped sources as notices, one per reason: "GitHub and Tukui couldn't be
// searched: offline." A source that did not answer (`no_index`) has Try again; offline,
// a rate limit with its time and a source turned off say why asking again now would not
// help, and offer nothing (1n2p.25).
function skippedNotices(skipped) {
  var list = Array.isArray(skipped) ? skipped : []
  var reasons = []
  var byReason = {}
  for (var i = 0; i < list.length; i++) {
    var entry = list[i] && typeof list[i] === "object" ? list[i] : {}
    var reason = ["offline", "rate_limited", "disabled"].indexOf(entry.reason) !== -1 ? entry.reason : "other"
    if (!byReason.hasOwnProperty(reason)) {
      byReason[reason] = { "sources": [], "resetAt": "" }
      reasons.push(reason)
    }
    var source = str(entry.source)
    var name = COPY.hasOwnProperty("source." + source) ? copy("source." + source) : source
    if (name && byReason[reason].sources.indexOf(name) === -1) byReason[reason].sources.push(name)
    if (!byReason[reason].resetAt && entry.reset_at) byReason[reason].resetAt = str(entry.reset_at)
  }
  return reasons.map(function(reason) {
    var group = byReason[reason]
    var sources = joinNames(group.sources)
    var time = clockText(group.resetAt)
    var id = reason === "rate_limited" && !time ? "state.notice.skipped.rate_limited.untimed" : "state.notice.skipped." + reason
    return stateNotice(reason === "offline" ? "offline" : "partial", copy(id, { "sources": sources, "time": time }),
      reason === "other" ? stateAction("retry", "search") : null)
  })
}

// The Addons view's orders (`S` cycles them, 1n2p.22): by name, recently updated (the
// newest install first), by source. Problems and waiting updates come first in each.
var INSTALLED_SORTS = ["name", "recent", "source"]

// The sort after `sort`, in a ring.
function nextSort(sort) {
  var at = INSTALLED_SORTS.indexOf(str(sort))
  return INSTALLED_SORTS[(at + 1) % INSTALLED_SORTS.length]
}

// The Addons view's rows, in the filter (1n2p.22, design doc §2.3): each client's
// managed addons, problems first (files changed, folder gone), then the ones with an
// update waiting, then the rest, each part in `view.sort`'s order (by name, the
// newest install first, or by source); a dependency with no problem of its own sits
// right under the first addon here that needs it (`depth` 1), once. `view.query`
// keeps the rows it matches (filterMatches over the name, the source and the state
// words), flat where a dependency's requester did not match. Under All, each client's
// first row carries its header (`group`, `groupCount`), named from `statusTargets`
// (`status`'s clients; the id without them). Enter on a row repairs a problem, else
// updates, else nothing (`primary`): what the addon page's Enter does on its client line;
// Enter on the row opens that page (1n2p.23).
// After a client's managed addons come the ones omaddons doesn't manage there
// (unmanagedRows), in every order; `view.leftAlone` says which clients' Left alone
// groups the player opened or closed. A row's `kind` tells them apart: "addon" for a
// managed one.
function installedRows(lists, filter, statusTargets, view) {
  var options = view && typeof view === "object" ? view : {}
  var sort = INSTALLED_SORTS.indexOf(str(options.sort)) >= 0 ? str(options.sort) : "name"
  var query = str(options.query).trim()
  var byName = function(x, y) {
    var a = x.name.toLowerCase(), b = y.name.toLowerCase()
    return a < b ? -1 : a > b ? 1 : 0
  }
  var order = function(x, y) {
    var rank = function(r) { return r.problem ? 0 : (r.updateAvailable ? 1 : 2) }
    var ranked = rank(x) - rank(y)
    if (ranked) return ranked
    if (sort === "recent" && x.installedAt !== y.installedAt) return x.installedAt > y.installedAt ? -1 : 1
    if (sort === "source" && x.sourceWord !== y.sourceWord) return x.sourceWord < y.sourceWord ? -1 : 1
    return byName(x, y)
  }
  var out = []
  var targets = listTargets(lists, filter)
  for (var i = 0; i < targets.length; i++) {
    var t = targets[i]
    var client = sheetClient(statusTargets, t.id, "")
    var rows = stableSort(t.addons.map(function(a) { return installedRow(t, a, client) }), order)
    // A dependency without a problem nests under the first addon here that needs it.
    var names = rows.map(function(r) { return r.name })
    var parentOf = function(r) {
      if (!r.dependency || r.problem) return ""
      for (var k = 0; k < r.requiredBy.length; k++) {
        var p = r.requiredBy[k]
        if (p !== r.name && names.indexOf(p) >= 0) return p
      }
      return ""
    }
    var top = rows.filter(function(r) { return parentOf(r) === "" })
    var nested = []
    for (var j = 0; j < top.length; j++) {
      nested.push(top[j])
      for (var c = 0; c < rows.length; c++) {
        if (parentOf(rows[c]) !== top[j].name) continue
        rows[c].depth = 1
        nested.push(rows[c])
      }
    }
    // A child whose parent is itself nested (a chain) stays where it sorted, flat.
    for (var m = 0; m < rows.length; m++) if (nested.indexOf(rows[m]) < 0) nested.push(rows[m])
    var shown = query === "" ? nested : nested.filter(function(r) {
      return filterMatches(query, [r.name, r.sourceWord, r.meta].concat(r.chips.map(function(ch) { return ch.text })))
    })
    for (var s = 0; s < shown.length; s++) {
      if (shown[s].depth === 1 && shown.filter(function(r) { return r.name === parentOf(shown[s]) }).length === 0) shown[s].depth = 0
    }
    var managed = shown.length
    shown = shown.concat(unmanagedRows(t, client, filter, query, options.leftAlone))
    if (!filter && shown.length > 0) {
      var group = clientGroup(statusTargets, t.id, managed > 0 ? plural(managed, "addon") : "")
      shown[0].group = group.title
      shown[0].groupCount = group.count
    }
    out = out.concat(shown)
  }
  return out
}

// How many addons the Addons view shows of how many in the filter: the filter box's
// "2 of 42", urgent at none. `managed` is how many of them all omaddons manages: with
// none the view says so above what it lists (omad-take-over-follow-ups-hh9z7.4).
function installedCount(lists, filter, query) {
  var managed = 0
  var total = 0
  var targets = listTargets(lists, filter)
  for (var i = 0; i < targets.length; i++) {
    managed += targets[i].addons.length
    total += targets[i].addons.length + unmanagedIn(targets[i]).length
  }
  var shown = str(query).trim() === "" ? total
    : installedRows(lists, filter, [], { "query": query }).filter(function(r) { return r.kind !== "left_alone_title" }).length
  return { "shown": shown, "total": total, "managed": managed, "text": copy("installed.count", { "shown": shown, "total": total }),
    "none": total > 0 && shown === 0 }
}

// ------------------------- the addons omaddons does not manage (omad-take-over-follow-ups-hh9z7.4)
//
// What `list --unmanaged` groups of a client's AddOns folder that omaddons did not
// install: put there by hand or by another manager. Never a problem and never counted as
// one: the Addons view lists them after the client's own rows, and each can be taken over
// alone, or left alone for good (`omaddons ignore`), which Ask again takes back.

// Client `t`'s (a reduceList target's), [] from a binary that does not list them.
function unmanagedIn(t) {
  return t && Array.isArray(t.unmanagedAddons) ? t.unmanagedAddons : []
}

// Client `t`'s section of the Addons view, as rows: the addons to take over or leave
// alone, the first carrying the section's sentence (`section`, which counts them all,
// whatever the filter hides); then, when the player left some alone, a title row that
// opens and closes their group, and while it is open, theirs. `query` keeps the rows
// whose name it matches, and opens the group to show them. `leftAlone` (`{<client id>:
// bool}`) is what the player opened or closed, which wins.
function unmanagedRows(t, client, filter, query, leftAlone) {
  var all = unmanagedIn(t)
  var offered = all.filter(function(u) { return !u.ignored })
  var matches = function(u) { return query === "" || filterMatches(query, [u.name]) }
  var rows = offered.filter(matches).map(function(u) { return unmanagedRow(t, u, client) })
  if (rows.length > 0) {
    rows[0].section = copy(filter ? "installed.unmanaged" : "installed.unmanaged.client", { "n": offered.length, "client": client })
  }
  var alone = all.filter(function(u) { return u.ignored && matches(u) })
  if (alone.length === 0) return rows
  var chosen = leftAlone && typeof leftAlone === "object" ? leftAlone : {}
  var open = chosen.hasOwnProperty(t.id) ? chosen[t.id] === true : query !== ""
  var title = unmanagedBase(t, client, "left_alone_title", copy("installed.left_alone", { "n": alone.length }), "")
  title.open = open
  rows.push(title)
  return open ? rows.concat(alone.map(function(u) { return unmanagedRow(t, u, client) })) : rows
}

// One addon omaddons doesn't manage: its name, how many folders it is and whether
// anything says where it comes from, and what can be done with it. A take-over is
// offered only where one would adopt it (omad-3oru: never one that finds nothing).
function unmanagedRow(t, u, client) {
  var row = unmanagedBase(t, client, u.ignored ? "left_alone" : "unmanaged", u.name, u.folders[0])
  var meta = []
  if (u.folders.length > 1) meta.push(plural(u.folders.length, "folder"))
  if (!u.identified) meta.push(copy("installed.unmanaged.unknown"))
  row.meta = meta.join(" · ")
  row.identified = u.identified
  var add = function(name, id, key, tip) {
    row.buttons.push({ "name": name, "text": copy(id), "tooltip": withKey(copy(tip, { "addon": u.name }), key, "installed") })
  }
  if (u.ignored) {
    add("ask_again", "installed.unmanaged.ask", "enter",
      u.identified ? "installed.unmanaged.ask.tip" : "installed.unmanaged.ask.tip.unknown")
  } else {
    if (u.identified) add("take_over", "installed.unmanaged.take_over", "enter", "installed.unmanaged.take_over.tip")
    add("leave_alone", "installed.unmanaged.leave", "not_now", "installed.unmanaged.leave.tip")
  }
  return row
}

// What every row of the section has: none is a managed addon, so nothing is pinned,
// updated, repaired or removed from it. `folder` is the one that names the addon to the
// CLI, whose `adopt` and `ignore` take every folder of its addon.
function unmanagedBase(t, client, kind, name, folder) {
  return { "kind": kind, "key": t.id + "/" + kind + "/" + folder, "target": t.id, "client": client, "name": name, "folder": folder, "ref": null,
    "meta": "", "chips": [], "band": "", "actions": [], "buttons": [], "section": "", "identified": false, "open": false,
    "problem": false, "updateAvailable": false, "pinned": false, "depth": 0, "group": "", "groupCount": "" }
}

// What Enter does on a row of the section, as rowAction names it: "" for an addon nothing
// identifies, which has no take-over, and for the Left alone title, which opens and
// closes its group.
function unmanagedEnter(row) {
  if (row.kind === "left_alone") return "ask_again"
  return row.kind === "unmanaged" && row.identified ? "take_over" : ""
}

// `leftAlone` after the player opened or closed `row`'s group (a Left alone title). One
// closed with no filter is forgotten, as it starts closed; under a filter, which opens
// it, it stays closed.
function toggledLeftAlone(leftAlone, row, query) {
  var next = {}
  for (var id in leftAlone) if (leftAlone.hasOwnProperty(id) && id !== row.target) next[id] = leftAlone[id]
  if (!row.open || str(query).trim() !== "") next[row.target] = !row.open
  return next
}

// A row's action, as a template run: Enter's, and `p`'s pin or unpin; on an addon
// omaddons doesn't manage, its take-over, leaving it alone, or asking about it again.
function rowAction(row, which) {
  var slots = { "target": row.target, "addon": row.name }
  var named = { "addon": row.name }
  var unmanaged = { "take_over": ["adopt_folder", "activity.label.take_over"], "leave_alone": ["ignore", "activity.label.leave_alone"],
    "ask_again": ["unignore", "activity.label.ask_again"] }
  if (unmanaged.hasOwnProperty(which)) {
    if (!row.folder) return null
    return { "template": unmanaged[which][0], "slots": { "target": row.target, "folder": row.folder },
      "label": copy(unmanaged[which][1], named), "addon": row.name }
  }
  if (which === "pin") return row.pinned ? { "template": "unpin", "slots": slots, "label": copy("activity.label.unpin", named) }
    : { "template": "pin", "slots": slots, "label": copy("activity.label.pin", named) }
  if (which === "update") return { "template": "update_addon", "slots": slots, "label": copy("activity.label.update", named), "shown": [shownOf(row)] }
  // Skip this release on an update row, Offer again on a skipped one (RG-36): the row's
  // own release by its id, and its revision where it has one; nothing otherwise.
  if (which === "skip" && (row.kind === "update" || row.kind === "skipped")) {
    var release = rowRelease(row)
    if (!release) return null
    var verb = row.kind === "update" ? "skip_release" : "unskip_release"
    for (var slot in release) slots[slot] = release[slot]
    var id = row.kind === "update" ? "updates.reason.skip" : "updates.reason.offer"
    var label = copy(id, { "addon": row.name, "version": str(row.latest) })
    return { "template": release.revision ? verb + "_rev" : verb, "slots": slots,
      "label": label.length <= LABEL_MAX_CHARS ? label : copy(id, { "addon": row.name, "version": "" }).replace(/ +/g, " ").trim() }
  }
  if (which === "reinstall") return { "template": "reinstall", "slots": slots, "label": copy("activity.label.reinstall", named) }
  if (which === "remove") return { "template": "remove", "slots": slots, "label": copy("activity.label.remove", named) }
  return null
}

// ------------------------------------------------------- an undo's sheet (omad-8c50i.65)
//
// What Model.undoSheet and undoDetails read to word an undo: its addons from History's
// record of the transactions it reverts (through historyLine, undoOrigin and undoEffect,
// History's own undo words above), each addon's lead and detail, and what the preview
// says the undo moves (folders, addon settings, the play since). Moved whole from
// Model.js's plan sheet (omad-xro11).

// The effects of an undo's addons, in the order a mixed undo lists them.
var UNDO_EFFECTS = ["remove", "put_back", "back", "unmanage", "manage", "unpin", "pin", "unskip", "skip", "files", "settings", "as_was"]
// The one-addon and several-addon buttons of the effects that name the action; the rest
// read "Undo the {change}" (or "Redo the {change}").
var UNDO_CONFIRMS = {
  "remove": "sheet.undo.confirm.remove", "put_back": "sheet.undo.confirm.put_back", "back": "sheet.undo.confirm.back",
  "unmanage": "sheet.undo.confirm.unmanage"
}
var UNDO_COUNTED_CONFIRMS = { "manage": "sheet.confirm.adopt", "unpin": "sheet.confirm.unpin", "pin": "sheet.confirm.pin",
  "unskip": "sheet.confirm.unskip", "skip": "sheet.confirm.skip" }

// The transactions an undo reverts, by id: `data.transactions[].reverted`, else the
// reverted line's own `tx`; none from an envelope that names none.
function undoTxIds(data) {
  var d = data && typeof data === "object" ? data : {}
  var txs = Array.isArray(d.transactions) ? d.transactions : []
  var ids = []
  txs.forEach(function(t) {
    var id = t && typeof t === "object" ? str(t.reverted) : ""
    if (id !== "" && ids.indexOf(id) === -1) ids.push(id)
  })
  var reverted = d.reverted && typeof d.reverted === "object" ? d.reverted : {}
  if (!ids.length && str(reverted.tx) !== "") ids.push(str(reverted.tx))
  return ids
}

// The kind of the change the undo of a redo undoes again (History's chain, undoOrigin),
// "" when `history` does not hold the chain's end; null for any other undo, or one whose
// reverted line `history` does not hold.
function undoneAgain(history, data) {
  var ids = undoTxIds(data)
  var line = ids.length ? historyLine(history, ids[0]) : null
  if (!line || line.kind !== "undo") return null
  var origin = undoOrigin(history, line)
  return origin.redo ? null : origin.original ? origin.original.kind : ""
}

// Whether an undo's preview waits for History before its sheet opens: a folder undo
// naming a reverted transaction `history` does not hold. Never a repair's, nor one that
// names no transaction; a redo whose reverted undo is held does not wait for its
// original, which a fresh read would not hold either.
function undoNeedsHistory(env, history) {
  if (!envelopeOk(env) || !env.ok || env.command !== "undo") return false
  var data = env.data && typeof env.data === "object" ? env.data : {}
  if (data.kind !== "folders") return false
  var ids = undoTxIds(data)
  return ids.length > 0 && ids.some(function(id) { return historyLine(history, id) === null })
}

// Why an undo's sheet reads the fallback words, as the code the shell's log says: ""
// when History holds every line it reverts, else "no_transaction_id" (the envelope names
// none), "read_failed" (History's read failed, timed out, or never answered) or
// "beyond_history" (older than the HISTORY_LIMIT lines History reads).
function undoFallbackWhy(env, history) {
  var data = env && env.data && typeof env.data === "object" ? env.data : {}
  if (data.kind === "repair") return ""
  var ids = undoTxIds(data)
  if (!ids.length) return "no_transaction_id"
  if (ids.every(function(id) { return historyLine(history, id) !== null })) return ""
  return !history || history.failed === true ? "read_failed" : "beyond_history"
}

// Names up to three, else counted: "Bar and Foo", "4 addons".
function namedOrCounted(names, word) {
  return names.length <= 3 ? joinNames(names) : plural(names.length, word)
}

// The undo's addons from History's lines of the transactions it reverts, each
// `{addon, client, clientKey, effect}`, sorted by client, effect, then addon; `whatKind`
// and `whatItems` name the change it undoes or makes again (through a chain of undos,
// the original's: undoOrigin), and `redo` whether it makes it again; `original` false
// when a line of that chain is not read; `read` false when History lacks a line of the
// undo, or the lines name nothing. `redo` is what to assume until History says.
function undoAddons(ids, history, targets, redo) {
  var out = { "read": false, "items": [], "whatKind": "", "whatItems": [], "lineItems": [], "original": !redo, "redo": redo }
  var lines = ids.map(function(id) { return historyLine(history, id) })
  if (!ids.length || lines.some(function(l) { return l === null })) return out
  var originals = 0
  lines.forEach(function(line, at) {
    var t = line.targets[0] || { "id": "", "key": "" }
    var client = sheetClient(targets, t.id, t.key)
    // A redo makes the original change again; the undo of a redo undoes it again.
    var origin = undoOrigin(history, line)
    var original = origin.original
    if (at === 0) out.redo = origin.redo
    if (original) {
      originals++
      if (!out.whatKind) out.whatKind = original.kind
      out.whatItems = out.whatItems.concat(original.items)
    }
    out.lineItems = out.lineItems.concat(line.items)
    line.items.forEach(function(item) {
      var match = original === line ? item
        : original ? original.items.filter(function(o) { return asciiLower(str(o.addon)) === asciiLower(str(item.addon)) })[0] : null
      // A line of the chain not read: the opposite of what the reverted undo did.
      var effect = match ? undoEffect(match, origin.redo) : undoInverse(undoDirection(item))
      out.items.push({ "addon": str(item.addon), "client": client, "clientKey": str(t.key) || str(t.id), "effect": effect })
    })
  })
  out.original = originals === lines.length
  out.read = out.items.length > 0
  out.items.sort(function(a, b) {
    if (a.client !== b.client) return a.client < b.client ? -1 : 1
    var ea = UNDO_EFFECTS.indexOf(a.effect.effect)
    var eb = UNDO_EFFECTS.indexOf(b.effect.effect)
    if (ea !== eb) return ea - eb
    return asciiLower(a.addon) < asciiLower(b.addon) ? -1 : asciiLower(a.addon) > asciiLower(b.addon) ? 1 : 0
  })
  return out
}

// What redoing an undo does, from what the undo did: a removal puts back, a putting back
// removes, a version taken back goes forward again; anything else as it was.
function undoInverse(effect) {
  var e = effect && typeof effect === "object" ? effect : { "effect": "as_was" }
  var of = function(name, fields) {
    var f = fields || {}
    return { "effect": name, "version": str(f.version), "now": str(f.now), "then": str(f.then), "versions": [] }
  }
  if (e.effect === "remove") return of("put_back", { "version": e.version })
  if (e.effect === "put_back") return of("remove", { "version": e.version })
  if (e.effect === "back") return of("back", { "now": e.then, "then": e.now })
  return of("as_was")
}

// One addon's lead: "This removes BugSack v12.1.10 from WoW: Forever."
function undoLeadOne(item, before) {
  var e = item.effect
  var withVersion = function(version) { return item.addon + (version ? " " + version : "") }
  var slots = { "addon": item.addon, "client": item.client, "before": before, "owner": possessive(item.addon),
    "now": e.now, "then": e.then, "version": e.version }
  if (e.effect === "remove" || e.effect === "put_back") slots.addon = withVersion(e.version)
  if (e.effect === "skip" || e.effect === "unskip") slots.addon = withVersion(joinNames(e.versions))
  if (e.effect === "pin" && !e.version) return copy("sheet.undo.lead.pin.unversioned", slots)
  if (e.effect === "settings" && !item.addon) return copy("sheet.undo.lead.settings.whole", slots)
  return copy("sheet.undo.lead." + e.effect, slots)
}

// One addon's detail beside its name: its version, "12.1.15 → 12.1.14", a skip's releases.
function undoDetail(effect) {
  var e = effect
  if (e.effect === "remove" || e.effect === "put_back" || e.effect === "pin") return e.version
  if (e.effect === "back") return e.now + " → " + e.then
  if (e.effect === "skip" || e.effect === "unskip") return joinNames(e.versions)
  return ""
}

// The releases of `key` ("skips_marked" or "skips_cleared") of every transaction, as
// "DBM 12.1.15", each once, but an addon's whose own effect says it (`except`).
function undoReleases(txs, key, items, except) {
  var said = {}
  items.forEach(function(it) { if (it.effect.effect === except) said[asciiLower(it.addon)] = true })
  var out = []
  txs.forEach(function(t) {
    var notes = t && typeof t === "object" && Array.isArray(t[key]) ? t[key] : []
    notes.forEach(function(n) {
      if (!n || typeof n !== "object" || !str(n.addon) || said[asciiLower(str(n.addon))]) return
      var text = str(n.addon) + (str(n.version) ? " " + str(n.version) : "")
      if (out.indexOf(text) === -1) out.push(text)
    })
  })
  return out
}

// The folders an undo removes: the approval's (every transaction), else its data's.
function undoRemovedFolders(data, approval) {
  var scope = approval && approval.scope && typeof approval.scope === "object" ? approval.scope : {}
  var named = Array.isArray(scope.folders_removed)
    ? scope.folders_removed.map(function(f) { return typeof f === "string" ? f : f && typeof f === "object" ? str(f.folder) : "" }).filter(function(f) { return f !== "" })
    : []
  if (named.length) return named
  return undoFolders(data, "removed")
}

// An undo's transactions, each an object.
function undoTransactions(data) {
  return (Array.isArray(data.transactions) ? data.transactions : []).filter(function(t) { return t && typeof t === "object" })
}

// Each transaction's own folders and addon settings counts, `[{folders, sv}]` in the
// order of `transactions` (omad-8c50i.82); null for an older binary's envelope, whose
// `data.folders` and `data.saved_variables` describe the first transaction only.
function undoTxFacts(data) {
  var txs = undoTransactions(data)
  var own = txs.length > 0 && txs.every(function(t) {
    return !!t.folders && typeof t.folders === "object" && !!t.saved_variables && typeof t.saved_variables === "object"
  })
  return own ? txs.map(function(t) { return { "folders": t.folders, "sv": t.saved_variables } }) : null
}

// The folders the undo `restored` or `removed`, each once, over every transaction; from
// an older binary, the first's, and only when it is the one.
function undoFolders(data, key) {
  var own = undoTxFacts(data)
  if (!own) {
    var folders = data.folders && typeof data.folders === "object" ? data.folders : {}
    return undoTransactions(data).length <= 1 ? stringList(folders[key]) : []
  }
  var out = []
  own.forEach(function(f) { stringList(f.folders[key]).forEach(function(name) { if (out.indexOf(name) === -1) out.push(name) }) })
  return out
}

// The addon settings files the undo restores and defers, `{restored, deferred, counted}`:
// summed over every transaction; from an older binary, the first's, `counted` only when
// it is the one.
function undoSettingsCounts(data) {
  var own = undoTxFacts(data)
  if (own) {
    return own.reduce(function(n, f) {
      return { "restored": n.restored + num(f.sv.restored), "deferred": n.deferred + num(f.sv.deferred), "counted": true }
    }, { "restored": 0, "deferred": 0, "counted": true })
  }
  var sv = data.saved_variables && typeof data.saved_variables === "object" ? data.saved_variables : {}
  return { "restored": num(sv.restored), "deferred": num(sv.deferred), "counted": undoTransactions(data).length <= 1 }
}

// The undo of a whole restore reverts every play since it too: `changed_since` counts the
// files the game changed (kept in the undo's snapshot), `null` when it cannot. A redo's
// is the play since the undo; the undo of a redo's (an undo, `kind`, undone the other
// way), the play since the redo.
function undoChangedSince(effects, data, kind, redo) {
  var id = redo ? "sheet.effect.changed_since.redo" : kind === "undo" ? "sheet.effect.changed_since.again" : "sheet.effect.changed_since"
  if (typeof data.changed_since === "number" && data.changed_since > 0) {
    effects.push(sheetEffect("changed_since", copy(id, { "n": data.changed_since })))
  } else if (data.changed_since === null && kind === "restore") {
    effects.push(sheetEffect("changed_since", copy("sheet.effect.changed_since.uncounted")))
  }
}
