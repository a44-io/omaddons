import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import "Model.js" as Model
import "Store.js" as Store

// The widget's one point of contact with the CLI (M3-D4, M3-D5, M3-D11, M3-D42).
// Omarchy mounts it once per shell; every bar copy (one per monitor) reads its model
// and calls its functions. It owns every omaddons process, the doorbell watcher, the
// fallback poll and the IPC target, and decides nothing itself: Model.js's pure
// functions choose what runs next, which answers apply and what they mean.
//
// Every omaddons child inherits the desktop session's environment, with argv only from
// Model.buildArgv (templates) or Model.cliArgv (CLI argv the classifier accepted). The
// widget finds omaddons itself (omad-widget-plugin-3bcbh.3): the `binary` setting, else
// `omaddons` through the session's PATH until a status answer names the path to run it
// by and the directory its doorbell rings in. The service writes no file (M3-D3).
Item {
  id: root

  // Injected by Omarchy. Services receive no settings: the bar copies push theirs.
  property var shell: null
  property var manifest: null
  property var settings: ({})

  // ---- the model the views render; each property is reassigned with a fresh object,
  // because QML skips the change signal when a var gets its own reference back.

  // "starting", "ok", "missing" (no binary), "unreachable" (no envelope from status),
  // "incompatible" (another contract than this panel reads: read-only).
  property string phase: "starting"
  // The bar button's model (Model.barState, 1n2p.16), recomputed by refreshBar.
  property var bar: Model.barState(null, { "phase": "starting" })
  // The last status run failed (an envelope with `ok: false`): the bar says omaddons
  // ran into a problem until one answers.
  property bool statusFailed: false
  // The card shown when omaddons cannot be used (Model.phaseCard, 1n2p.34), null when
  // the phase has none; recomputed with the bar.
  property var phaseCard: null
  // The last status read that gave no envelope, `{label, argv, exitCode, outcome,
  // tail}` (Model.failureDetails); null once one answers.
  property var statusFailure: null
  // Why an answer's contract is not one this panel reads (Model.incompatibleOf), null
  // otherwise.
  property var incompatible: null
  // The contract this panel needs at least (Model.contractMin: its manifest's
  // `omaddons.contract_min`, never below the compiled one), and its own version.
  readonly property string contractMin: Model.contractMin(root.manifest)
  readonly property string widgetVersion: manifest && manifest.version ? String(manifest.version) : ""
  // The last status answer's omaddons version and contract ("" before one).
  property string toolVersion: ""
  property string contractVersion: ""
  // The retries while the binary is missing or gave no answer (Model.retryDelayMs).
  property var retryDelaysMs: Model.RETRY_BACKOFF_MS
  property int retryStep: 0
  // `status`'s journal (`{pending, inProgress}`), and the interrupted change it reports
  // (Model.interruptedChange), null for none.
  property var journal: null
  property var interrupted: null
  // The silent checkpoints held back while a change waits to be finished (afterStatus).
  property var heldCheckpoints: []
  // The Issues view's keybinding tip (1n2p.32, omad-8c50i.21, IssuesView.qml): whether a
  // bar copy's panel was opened by mouse, which the tip follows, and whether its Not now
  // put it away, both for the shell's lifetime (the `keyHint` setting keeps it away for
  // good once the shell saves it).
  property bool openedByMouse: false
  property bool keyTipPutAway: false
  // The Updates and Addons views' take-over sentence put away by its Not now
  // (omad-8c50i.39), for the shell's lifetime; `takeOverHint` keeps it away for good.
  property bool takeOverPutAway: false
  property var targets: []
  property var summary: null
  property var lastChange: null
  property var widgetInfo: null
  // The GitHub token's state from `status` (omad-r0to): `{configured, source}`, never the
  // token; null until a status says.
  property var github: null
  // `status`'s recommendations, as buttons where the classifier accepts them.
  property var commands: []
  property var lists: null
  property var errors: null
  property var backups: null
  // History's `history -v` (Model.reduceHistory), read locally when its view opens and
  // after every change (1n2p.30).
  property var history: null
  // omaddons' own settings (`config`, Model.reduceConfig), read when the settings sheet
  // opens and after each change it makes (1n2p.31); the read's failure, or "".
  property var config: null
  property string configFailed: ""
  property var search: null
  // The built-in catalog per client scope ("" for All), reduced as a search's answer
  // (`search --catalog`, local and offline: Search's empty box, 1n2p.26), kept for the
  // service's life; `catalogAsked` the scopes asked for and not failed.
  property var catalogs: ({})
  property var catalogAsked: ({})
  property var changelog: null
  // The open addon page's own `info --changelog` read (1n2p.23), view-bound to the ref it
  // was asked for: `{selection, data, failed}`, `data` Model.reduceInfo's.
  property var addonInfo: null
  // Its Versions' `info --releases` read (1n2p.24), asked for only when `v` opens them:
  // the same shape.
  property var addonReleases: null
  // The running mutation: {name, label, current, total, message}.
  property var action: null
  // The label of the queued user mutation ("next: …").
  property string queuedAction: ""
  // What each lane runs that the player waits on (Model.activityStart, fed by every
  // progress event, 1n2p.18): `{mutation, network, local}`, each null when none.
  property var activities: ({ "mutation": null, "network": null, "local": null })
  // The one the activity bar shows: a change first, then a check or a read.
  readonly property var activity: Model.shownActivity(activities)
  // What waits behind it, in words ("Next: Update Retail"), "" when nothing does.
  property string queuedText: ""
  // The rows a finished change changed, `{<key>: word}`, for rowDoneMs.
  property var doneRows: ({})
  // Whether the last result still shows in the panel's corner toast: for resultHoldMs of
  // a panel being open, or until the next one (omad-92d5, amending design doc §2.1).
  property bool resultShown: false
  // The pointer is over the toast: its hold waits (holdResult).
  property bool resultHovered: false
  // The last finished action: {ok, line, partial, commands}.
  property var lastResult: null
  // The last failure: {message, code, fixes}.
  property var lastError: null
  // The read whose failure `lastError` is ("" for an action's): a later success of that
  // same read takes the card away.
  property string lastErrorResource: ""
  // The open confirmation: {sheet, heading, stale}, `sheet` the plan sheet Model built
  // (PlanSheet.qml draws it), `heading` what changed since the view, `stale` why the
  // preview ran again.
  property var confirm: null
  // What the last plan preview decided (M4-D28), for state(): `{resource, decision,
  // planId}`, null before the first.
  property var lastPreview: null
  // The settings sheet's scan for clients (omad-8c50i.54): each rescan() asks with the
  // next number, and the scan that answered it says how it went: `{ask, ok, line}`, `line`
  // the failure's words. A scan that took a queued one's place answers both (Model.enqueue).
  property int scanAsks: 0
  property var lastScan: null
  // The omaddons binary's check once the setting changed it (omad-8c50i.54): the first
  // answer of the binary it names says whether it starts. `{binary, ok, version, phase,
  // text}`: the setting's value, the version that answered, the phase it left, and the
  // words of an incompatible or unreachable one. `binaryAsked` is the generation it waits
  // for (-1 when none).
  property var binaryCheck: null
  property int binaryAsked: -1
  property string incompatibleText: ""
  property string unreachableText: ""
  // The last outcome per resource, for the views and state().
  property var outcomes: ({})
  property string requestedView: ""
  // What the open panel shows, for state(): `{scope, view, stackDepth, sheet, zoomed,
  // textZoom, settingsOutcome}` (design doc §2.1; the settings sheet's last line,
  // omad-8c50i.54), set by the panel while it is open; null otherwise.
  property var panelState: null
  // The scope a panel showed last ("" is All), so the next one to open, on any bar,
  // starts there unless exactly one client runs (design doc §2.2). In memory only: it
  // survives closing the panel, not a shell restart.
  property string scope: ""
  // A check for updates is running (the hero's Check now spins, UX-01).
  readonly property bool checking: !!networkLane.request && networkLane.request.resource === "check"
  // The resources being read or queued to be (Model.viewState's `refreshing`).
  readonly property var reading: Model.readingResources([localLane.request, networkLane.request], queues)
  // The last update check, as the Updates view qualifies its rows: `{at, trouble, failed,
  // outcome}` (Model.reduceCheck), null before the first this service ran.
  property var lastCheck: null
  // The view the open panel shows, and when its data was read; a doorbell makes every
  // view's data stale (by resource: list, errors).
  property string currentView: ""
  property double listsAt: 0
  property double errorsAt: 0
  property var staleReads: ({})
  // `status`'s run warnings, with their fixes (the Issues view's third section).
  property var statusWarnings: []
  // `status`'s problems of no client (`data.issues`), with the clients' in Problems.
  property var machineIssues: []
  // The raw details an Issues row asked for, view-bound: `{selection, data}`.
  property var rawErrors: null
  property var rawSelection: null
  // The doctor's explanation an Issues row asked for (`doctor explain`), view-bound to
  // that row: `{selection, lines, failed}`.
  property var explanation: null
  property var explainSelection: null
  // The dismissals `d` still has to send, one client at a time.
  property var pendingDismissals: []
  // An install on several clients (omad-3rre): the previews made so far while they run
  // (`{id, addon, specs, done}`), then, after Yes, the plans still to apply and what the
  // applies made so far (`{id, addon, committed}`). `id` is the install's own, on each of
  // its specs too (`eachId`): an answer counts only for the install it was asked for,
  // never for one started since (omad-osmkt).
  property var eachInstall: null
  // An undo's preview that waits for History before its sheet opens (omad-8c50i.65):
  // `{r, outcome, env, cardBefore, afterId}`, `afterId` the id of the History read asked
  // for it; null when none waits.
  property var undoHeld: null
  property var pendingInstalls: []
  property var eachOutcome: null
  property int eachSerial: 0
  property double backupsAt: 0
  property double historyAt: 0
  // The restore chooser's `backup list -v -t`, view-bound: `{selection, data}`.
  property var backupsDetail: null
  property var detailSelection: null
  // A `-v` answer without `settings` (a binary older than the chooser, omad-8c50i.62) was
  // warned of: once a session.
  property bool detailWithoutSettingsWarned: false
  // The clients whose `list -v` facts were unknown, each warned of once a session.
  property var settingsUnknownWarned: []
  // The spec of the last preview the CLI refused (a restore's `ref_ambiguous` choices
  // rerun it for one folder).
  property var failedPreview: null
  property int viewMaxAgeMs: 10000
  property int contextGeneration: 0
  property bool panelOpen: false
  property double lastRefreshMs: 0
  // What the desktop triggers saw at the last compatible status (F8):
  // `{generation, targets, updates, errorsNew}`, null before the first.
  property var observed: null
  // What the toasts hold back while a game runs, and when each kind last spoke
  // (Model.toastPlan, 1n2p.33).
  property var toastState: Model.emptyToastState()
  property double lastAutoCheckMs: 0
  property int followUpStep: 0
  readonly property bool anyRunning: targets.some(function(t) { return t.running === true })
  readonly property bool canAct: phase === "ok"
  // How the widget finds omaddons (Model.emptyResolution): the path the status answers
  // name, and one that failed to start.
  property var resolution: Model.emptyResolution()
  // What runs (Model.binaryFor): the `binary` setting, else the path the last answer
  // named, else `omaddons` through the session's PATH.
  readonly property string binary: Model.binaryFor(root.settings, root.resolution)
  // The directories the session's omaddons resolves (Model.sessionContext), which paths
  // shorten by (`~`, `<config>`); null without an absolute HOME.
  readonly property var context: Model.sessionContext(function(name) { return Quickshell.env(name) })
  readonly property string home: context ? context.HOME : ""
  // The directory the doorbell rings in, as the last answer named it: no watcher before
  // one (the refresh timers cover the gap), and a new one when it names another.
  property string bellDir: ""
  readonly property string ipcTarget: ipc.target

  // A request finished (applied or not), with its resource; F8 and the tests listen.
  // Signals carry no envelopes: a `var` argument turns arrays into Qt sequences, which
  // Model.js's Array.isArray rejects. Listeners read the model properties instead.
  signal requestFinished(string resource, string outcome)
  // A compatible status was applied; F8's triggers hang off it.
  signal statusApplied()
  // A setting the service changes by itself (automatic updates turned off by a failure,
  // 1n2p.36): the bar copies save it as they save the panel's.
  signal settingRequested(string key, var value)

  // ---- automatic updates (1n2p.36), Off by default: a background check that ends asks
  // for one (`pending`); it runs once Model.autoUpdateDue allows it, through `stage`
  // "list" (the rows `U` would compare with), "preview" and "plan". A failure holds it
  // off (`held`, and the setting turned Off) until the player turns it on again, and the
  // settings sheet says so (`autoUpdateStopped`).
  property bool autoUpdatePending: false
  property string autoUpdateStage: ""
  property int autoUpdateListAfter: 0
  property bool autoUpdateHeld: false
  property bool autoUpdateStopped: false

  // ---- timing (the tests shrink these)
  property int bellDebounceMs: 150
  property int bellRetryMs: 5000
  property int bellMissingRetryMs: 30000
  property int panelPollMs: 15000
  property int runningPollMs: 30000
  property int windowDebounceMs: 500
  // The open's full scan (1n2p.38): when the last finished, and how old it may grow
  // before an open asks for another (Model.FULL_SCAN_MAX_AGE_MS).
  property double lastFullScanAt: 0
  // When the last scan ended with no answer (0: none since one answered): no background
  // scan for fullScanMaxAgeMs after it (omad-8c50i.31); Rescan clients still runs.
  property double lastFullScanFailedAt: 0
  property int fullScanMaxAgeMs: Model.FULL_SCAN_MAX_AGE_MS
  // An open waits for a status to answer, then asks for the rest (afterOpen).
  property bool openFollowUp: false
  // The addresses of the windows that may be WoW's, from their `openwindow`: their
  // `closewindow` names only the address (1n2p.38). The newest WINDOW_MEMORY.
  property var wowWindows: []
  // After a window closed while a client ran: refreshes this long after the close.
  property var followUpDelaysMs: [2000, 5000, 15000]
  property int autoCheckIntervalMs: Model.AUTO_CHECK_INTERVAL_MS
  property int localDeadlineMs: Model.WIDGET_LOCAL_DEADLINE_SEC * 1000
  property int networkDeadlineMs: Model.WIDGET_NETWORK_DEADLINE_SEC * 1000
  property int killGraceMs: Model.WIDGET_KILL_GRACE_SEC * 1000
  property int streamGraceMs: Model.WIDGET_STREAM_GRACE_SEC * 1000
  property int resultHoldMs: Model.RESULT_HOLD_MS
  property int rowDoneMs: Model.ACTIVITY_ROW_DONE_MS
  // How long a copy waits for wl-copy's exit before it says nothing was copied (UX-36).
  property int copyDeadlineMs: 3000
  // How long a paste waits for wl-paste before it says the clipboard could not be read
  // (1n2p.37).
  property int pasteDeadlineMs: Model.WIDGET_PASTE_DEADLINE_MS
  // How long Browse waits on the desktop's folder chooser (omad-8c50i.70): the chooser's
  // own 600 s answer timeout, then a margin; it is the player's window until then.
  property int pickDeadlineMs: 610000
  // The folder chooser is open (pickFolder): the panel steps aside for its window
  // (BarWidget's `yielding`), and a second Browse opens none.
  property bool pickingFolder: false
  // The chooser failed to open in this session: Browse is not offered again (PanelView's
  // canPick), and a folder is typed.
  property bool pickFailed: false

  // The template table: Model.COMMANDS; the tests add fixture templates.
  property var templates: Model.COMMANDS

  // ---- scheduler state
  property var queues: Model.emptyQueues()
  property var lastApplied: ({})
  property int lastRequestId: 0
  property var openPanels: ({})
  // What each open panel shows, by the same key as openPanels: the reads (list, errors,
  // history, backups) its view, pages and sheet show (Model.shownReads), which a change
  // reads again (freshen, omad-8c50i.50).
  property var shownBy: ({})
  property var searchSelection: null
  property var changelogSelection: null
  property var addonInfoSelection: null
  // The open addon page's addon, as the page names it: its re-read's words.
  property string addonInfoName: ""
  // A change came while the panel was closed with an addon page held: the open reads
  // the page's addon again (afterOpen).
  property bool addonInfoStale: false
  property var addonReleasesSelection: null
  // What the open confirmation runs on Yes, and the generation it was previewed in.
  property var pendingConfirm: null
  property bool bellStarted: false
  // The watcher was stopped to move to another directory (moveBell).
  property bool bellMoving: false

  // The first status runs through PATH (or the setting's path); its answer names the
  // path for later runs and starts the doorbell's watcher (learn).
  Component.onCompleted: {
    Store.set(root)
    refresh()
  }
  Component.onDestruction: Store.clear(root)
  onStatusApplied: afterStatus()
  // A new result shows for resultHoldMs of a panel being open, then the corner keeps the
  // footer only.
  onLastResultChanged: {
    resultShown = lastResult !== null
    resultTimer.stop()
    armResultHold()
  }

  // The result's hold runs only while a panel shows it and the pointer is not over it,
  // and starts over each time a panel opens: a result that landed with every panel
  // closed (its desktop notification said it) shows in full on the next open. A partial
  // result with fixes stays until the next result (Model.resultTimed).
  function armResultHold() {
    if (resultShown && panelOpen && !resultHovered && Model.resultTimed(lastResult)) {
      if (!resultTimer.running) resultTimer.restart()
    } else resultTimer.stop()
  }

  // The pointer entered or left the corner toast; a closing panel lets go.
  function holdResult(held) {
    resultHovered = held === true
    armResultHold()
  }

  // ------------------------------------------------------------- settings

  // The bar copies push their settings. A new binary is a new context: answers from
  // the old one no longer apply.
  function applySettings(next) {
    var before = root.binary
    var chosenBefore = String(Model.setting(settings, "binary") || "")
    var autoBefore = Model.setting(settings, "autoUpdate")
    // A setting renamed since the player chose it keeps its value (1n2p.35).
    settings = Model.migrateSettings(next)
    // Automatic updates a failure turned off: held until the player turns them on again.
    if (autoUpdateHeld && autoBefore === Model.SWITCH_OFF && Model.setting(settings, "autoUpdate") === Model.SWITCH_ON) {
      autoUpdateHeld = false
      autoUpdateStopped = false
    }
    if (root.binary !== before) {
      contextGeneration++
      autoUpdateStage = ""
      // What an install on several clients and `d` across clients keep between their
      // steps waited for answers of the old binary, which are dropped from here on: let
      // go, or a chain that can never end holds back the notification of every later
      // result (omad-5qq1x).
      eachInstall = null
      pendingInstalls = []
      eachOutcome = null
      pendingDismissals = []
      dropHeldUndo("context_changed")
      // The first answer of the new binary says whether it starts (omad-8c50i.54).
      if (String(Model.setting(settings, "binary") || "") !== chosenBefore) binaryAsked = contextGeneration
      refresh()
    } else if (String(Model.setting(settings, "binary") || "") !== chosenBefore) {
      // The setting changed and the binary run did not (emptied, where the last answer
      // named that same path): what the panel knows of it is the answer, or the first
      // answer still to come.
      binaryAsked = contextGeneration
      if (phase !== "starting") {
        binaryChecked(contextGeneration, phase, phase === "incompatible" ? incompatibleText
          : (phase === "unreachable" && phaseCard ? String(phaseCard.title || "") : ""))
      }
    }
    // `refreshIntervalSec` sets when an answer goes stale.
    refreshBar()
  }

  // One bar copy's panel opened or closed; `key` is its module and screen.
  function setPanelOpen(key, open) {
    var next = {}
    for (var k in openPanels) if (k !== key) next[k] = true
    if (open) next[key] = true
    openPanels = next
    // A closed panel shows nothing: what it showed is read again when it opens and says so.
    if (!open && shownBy.hasOwnProperty(key)) {
      var kept = {}
      for (var s in shownBy) if (s !== key) kept[s] = shownBy[s]
      shownBy = kept
    }
    var any = Object.keys(next).length > 0
    var opened = any && !panelOpen
    panelOpen = any
    if (!any) resultHovered = false
    armResultHold()
    // The open (1n2p.38): the cached status first, in milliseconds; the shown view asks
    // its own read next (PanelView); once a status answers (this one, or a refresh's that
    // took its place), quietly, what the frame needs that was never read and a full scan
    // when one is due (afterOpen). A view never visited reads nothing.
    if (opened) {
      openFollowUp = true
      request({ "resource": "status", "template": "status", "label": Model.copy("activity.read.status") })
    }
  }

  // After the first status an open sees: Lua errors (an addon page shows its own, and
  // reads none) and the list (Search and addon pages mark what is installed) when never
  // read; then what the open panels show that a change made stale while they were
  // closed, and the held addon page's addon (omad-8c50i.50); then a full scan when
  // Model.fullScanDue says so, all in the background, behind the shown view's read.
  function afterOpen(commandsNow) {
    openFollowUp = false
    // Never in place of the shown view's own read of the same data (one per key).
    if (!errors && reading.indexOf("errors") === -1) {
      request({ "resource": "errors", "template": "errors", "label": Model.copy("activity.read.errors"), "priority": "background" })
    }
    if (!lists && reading.indexOf("list") === -1) {
      request({ "resource": "list", "template": "list", "label": Model.copy("activity.read.list"), "priority": "background" })
    }
    if (panelOpen) {
      freshen()
      if (addonInfoStale) rereadAddonInfo()
      addonInfoStale = false
    }
    if (Model.fullScanDue(lastFullScanAt, Date.now(), fullScanMaxAgeMs, commandsNow, lastFullScanFailedAt)) {
      request({ "resource": "status", "template": "status_full", "label": Model.copy("activity.read.scan"), "priority": "background" })
    }
  }

  // ------------------------------------------------------------- requests

  function request(fields) {
    lastRequestId++
    var r = {
      "id": lastRequestId, "contextGeneration": contextGeneration, "target": "", "resource": "",
      "kind": "data", "priority": "user", "selection": null, "lane": "local",
      "template": "", "slots": {}, "cli": null, "purpose": "read", "label": "",
      "preview": false, "token": "", "confirmed": false, "spec": null, "stale": "",
      "mode": "", "shown": null, "again": false, "plan": null, "continuation": false, "deadlineMs": -1, "inactivity": false
    }
    for (var key in fields) if (fields.hasOwnProperty(key)) r[key] = fields[key]
    var before = queues
    var queued = Model.enqueue(queues, r)
    queues = queued.queues
    // A queued change a newer one took the place of never runs: whoever asked for it
    // hears so (omad-8c50i.54).
    if (queued.replaced !== null && queued.replaced !== undefined) {
      var lanes = ["mutation", "local", "network"]
      for (var l = 0; l < lanes.length; l++) {
        var gone = (before[lanes[l]] || []).filter(function(q) { return q.id === queued.replaced })[0]
        // Not when the newer one carries the same change on (its spec, and its answer).
        if (gone && gone.kind === "mutation" && !(gone.spec && gone.spec === r.spec)) answerDone(gone, false, "", "cancelled")
      }
    }
    if (!queued.accepted) console.warn("omaddons: the network lane is full; dropped", r.resource)
    pump()
    return queued.accepted
  }

  function refresh() {
    return request({ "resource": "status", "template": "status", "label": Model.copy("activity.read.status") })
  }

  // A missing client's Rescan clients (design doc §2.2): `status` with its scan, not
  // the cached clients, so a client installed again comes back. Returns its ask, which
  // `lastScan` names once it answered (omad-8c50i.54), or 0 when it was not taken.
  function rescan() {
    var ask = scanAsks + 1
    scanAsks = ask
    var taken = request({ "resource": "status", "template": "status_full", "label": Model.copy("activity.read.scan"), "scanAsk": ask })
    return taken ? ask : 0
  }

  // The scan request `r` carried an ask for ended (omad-8c50i.54): `line` says why it did
  // not work, in the failure's words, else the scan's own.
  function scanEnded(r, ok, line) {
    if (!r || !r.scanAsk) return
    lastScan = { "ask": r.scanAsk, "ok": ok === true,
      "line": ok === true ? "" : String(line || Model.copy("settings.clients.rescan.failed")) }
  }

  // The binary's check ended for the generation it waits for (applySettings): `phase`
  // "ok", "missing", "incompatible" or "unreachable", with its words for the last two.
  function binaryChecked(generation, phase, text) {
    if (binaryAsked < 0 || generation !== binaryAsked) return
    binaryAsked = -1
    binaryCheck = { "binary": String(Model.setting(settings, "binary") || ""), "ok": phase === "ok",
      "version": phase === "ok" ? toolVersion : "", "phase": phase, "text": String(text || "") }
  }

  // Whether the check was taken: false when the network lane's queue is full (UX-42).
  // Its label is what the activity bar and a failure card say it was (omad-8c50i.9).
  function check() {
    return request({ "resource": "check", "template": "check", "lane": "network", "label": Model.copy("check.action") })
  }

  // The activity bar's Cancel: the read it shows stops (SIGTERM, then SIGKILL after the
  // grace); a change is never stopped, since it ends as a transaction (1n2p.18).
  // Whether a read was stopped.
  function cancelActivity() {
    var a = activity
    if (!a || a.cancellable !== true || a.lane === "mutation") return false
    var lane = laneNamed(a.lane)
    if (!lane.request || lane.request.id !== a.id) return false
    lane.cancel()
    return true
  }

  // A failure card's Dismiss: it stays until then, or until what failed succeeds.
  function dismissError() {
    // A failure's own result line goes with its card, never shown after it (UX-28,
    // omad-uuwz); a partial result keeps its line.
    if (lastError && lastResult && lastResult.ok === false && lastResult.partial !== true) resultShown = false
    lastError = null
    lastErrorResource = ""
  }

  function readList() {
    return request({ "resource": "list", "template": "list", "label": Model.copy("activity.read.list") })
  }

  function readErrors() {
    return request({ "resource": "errors", "template": "errors", "label": Model.copy("activity.read.errors") })
  }

  // An Issues row's Raw details button: one addon's raw details (`--raw-details`),
  // view-bound to that row.
  function readRawErrors(target, addon) {
    var selection = { "target": String(target || ""), "addon": String(addon || "") }
    rawSelection = selection
    return request({
      "resource": "errors_raw", "template": "errors_raw", "kind": "view", "target": selection.target,
      "selection": selection, "slots": { "target": selection.target, "addon": selection.addon },
      "label": Model.copy("activity.read.errors_raw")
    })
  }

  // The raw details expander closed: a late answer is dropped.
  function clearRawErrors() {
    rawSelection = null
    rawErrors = null
  }

  // An Issues row's explanation: the row's own explain argv from `status`, read only when
  // Model.explainArgv accepts it, view-bound to the row's key. A read: it runs while a
  // change runs, on the local lane. Whether it was asked.
  function readExplanation(key, argv) {
    var cli = Model.explainArgv(argv)
    if (!cli) return false
    var selection = { "key": String(key || "") }
    explainSelection = selection
    return request({
      "resource": "explain", "cli": cli, "kind": "view", "lane": "local", "selection": selection,
      "label": Model.copy("activity.read.explain")
    })
  }

  // The explanation closed: a late answer is dropped.
  function clearExplanation() {
    explainSelection = null
    explanation = null
  }

  // Puts a command the widget shows instead of running (a purge, a forced repair), or an
  // error report, on the clipboard: wl-copy (Model.copyArgv) with the text on its
  // standard input, never an argument, never a shell, in a process of its own on no
  // lane, so a copy never waits behind a read and never holds one up. `done(ok)`, when
  // given, hears whether the text went on the clipboard: wl-copy's own exit code 0, never
  // a probe (UX-36). A missing wl-copy, any other exit, or none within copyDeadlineMs is
  // false. Whether there was anything to copy.
  function copyCommand(text, done) {
    if (!Model.copyArgv(text)) return false
    var callback = typeof done === "function" ? done : null
    var copier = copyComponent.createObject(root, { "text": text, "done": callback })
    if (copier) copier.start()
    else if (callback) callback(false)
    return true
  }

  // Opens `path` (the config.toml `config` reported) in the player's editor, through
  // Omarchy's own launcher (Model.configEditorArgv, omad-8c50i.16), in a process of its
  // own on no lane. `done(ok)`, when given, hears whether the launcher started: a
  // missing one never starts, and only that (or no start within copyDeadlineMs) is
  // false. Its exit says nothing (it execs the editor, or a terminal for one), so it is
  // never waited on. Whether there was a path to open.
  function openInEditor(path, done) {
    if (!Model.configEditorArgv(path)) return false
    var callback = typeof done === "function" ? done : null
    var launcher = editorComponent.createObject(root, { "path": path, "done": callback })
    if (launcher) launcher.start()
    else if (callback) callback(false)
    return true
  }

  // Browse beside a client's folder box (omad-8c50i.70): the desktop's folder chooser
  // (Model.folderPickArgv) in a process of its own on no lane, the panel stepping aside
  // while it is open (`pickingFolder`). `done(path, how)` hears once: the folder picked
  // and "", or "" and "none" (the player closed it) or "failed" (it never opened, or said
  // nothing a path box takes); after a failure Browse is not offered again in this
  // session (`pickFailed`). The path is the box's to check, as a typed one. Whether the
  // chooser was asked: false while one is open already.
  function pickFolder(done) {
    if (pickingFolder) return false
    var callback = typeof done === "function" ? done : null
    var answer = function(path, how) {
      root.pickingFolder = false
      if (how === "failed") root.pickFailed = true
      if (!callback) return
      // The box that asked may have gone (its sheet closed, its page left) meanwhile.
      try {
        callback(path, how)
      } catch (e) {
        console.warn("omaddons: a folder choice's answer reached no view:", e)
      }
    }
    var picker = pickerComponent.createObject(root, { "done": answer })
    if (!picker) {
      console.warn("omaddons: the folder chooser failed: didn't start")
      answer("", "failed")
      return true
    }
    pickingFolder = true
    picker.start()
    return true
  }

  // ---- sharing an addon set (1n2p.37)

  // Copy list: the chosen client's set (`filter`), or every client's, read with
  // `export` on the local lane (it writes nothing) and put on the clipboard as the TOML
  // it printed (copyCommand). `done(ok, line)`, when given, hears what to flash: what was
  // copied, once wl-copy took it, or why nothing was (Model.exportedList). Whether the
  // read was asked.
  function copyAddonList(filter, done) {
    var asked = Model.exportRequest(filter || "", targets)
    return request({ "resource": "export", "template": asked.template, "slots": asked.slots, "label": asked.label,
      "lane": "local", "purpose": "copy", "target": filter || "", "done": typeof done === "function" ? done : null })
  }

  // The export a copy read: its text to the clipboard, or why there is none. A failure
  // is the copy's to say beside its button, never a failure card.
  function copiedList(r, outcome, env) {
    var done = typeof r.done === "function" ? r.done : null
    var answer = function(ok, line) {
      if (!done) return
      // The view that asked may have gone before the answer came.
      try {
        done(ok, line)
      } catch (e) {
        console.warn("omaddons: a copy's answer reached no view:", e)
      }
    }
    var list = Model.exportedList(outcome === "ok" ? env : null, String(r.target || ""), targets)
    if (!list.ok) {
      answer(false, list.line)
      return
    }
    if (!copyCommand(list.text, function(ok) { answer(ok, Model.copyFlash(ok, list.line)) })) answer(false, Model.copy("share.copy.failed"))
  }

  // Paste list: the clipboard read (pasteComponent: wl-paste, on no lane), checked
  // (Model.pastedList), then previewed as `sync -` on the chosen client (`filter`) or
  // every client, the text on its standard input: the plan sheet says what it would
  // change before anything does, and its Yes applies the stored plan. `done(refusal)`
  // hears "" once the preview is asked, or why nothing ran, in the player's words.
  // `matched(line)` hears, once the preview answers, that the clients already match the
  // list, when they do: nothing ran and no sheet opened (omad-8c50i.86).
  // Whether the clipboard is being read.
  function pasteAddonList(filter, done, matched) {
    var answer = typeof done === "function" ? done : function(refusal) {}
    var heard = typeof matched === "function" ? function(ok, line, how) { if (how === "unchanged" && line !== "") matched(line) } : null
    if (!canAct) {
      answer(incompatibleText || Model.copy("service.not_ready"))
      return false
    }
    var scope = String(filter || "")
    var reader = pasteComponent.createObject(root, { "done": function(ok, text) {
      if (!ok) {
        answer(Model.pasteRefusal("unreadable"))
        return
      }
      var list = Model.pastedList(text)
      if (!list.ok) {
        answer(Model.pasteRefusal(list.reason))
        return
      }
      var asked = Model.syncRequest(scope, targets)
      answer(run(asked.template, asked.slots, asked.label, [], list.text, heard))
    } })
    if (!reader) {
      answer(Model.pasteRefusal("unreadable"))
      return false
    }
    reader.start()
    return true
  }

  function readBackups() {
    return request({ "resource": "backups", "template": "backups", "label": Model.copy("activity.read.backups") })
  }

  // History's changes (1n2p.30): local, never the network.
  function readHistory() {
    return request({ "resource": "history", "template": "history", "label": Model.copy("activity.read.history") })
  }

  // omaddons' own settings, for the settings sheet (1n2p.31): local, never the network.
  function readConfig() {
    return request({ "resource": "config", "template": "config", "label": Model.copy("activity.read.config") })
  }

  // The restore chooser opened for `target`: each backup's addon versions, view-bound.
  function readBackupsDetail(target) {
    var selection = { "target": String(target || "") }
    detailSelection = selection
    return request({
      "resource": "backups_detail", "template": "backups_detail", "kind": "view", "target": selection.target,
      "selection": selection, "slots": { "target": selection.target },
      "label": selection.target === "" ? Model.copy("activity.read.backups")
        : Model.copy("activity.read.backups_detail", { "owner": Model.possessive(Model.sheetClient(targets, selection.target, "")) })
    })
  }

  // A binary older than this panel's chooser answers `-v` without `settings`: the chooser
  // and a backup's page then read `addons` as rc.4 did, which is why they may list an
  // addon whose settings the backup doesn't hold. Said once a session.
  function warnDetailWithoutSettings(target) {
    if (detailWithoutSettingsWarned || !backupsDetail || !backupsDetail.data) return
    var lacking = backupsDetail.data.targets.some(function(t) {
      return t.backups.some(function(b) { return b.settings === undefined })
    })
    if (!lacking) return
    detailWithoutSettingsWarned = true
    console.warn("omaddons: backup list -v for", target, "has no settings field; reading addons as rc.4 did")
  }

  // A `list -v` fact the CLI printed as null (a backups folder or a folder under WTF/ it
  // couldn't list, omad-8c50i.73): the rows then offer Restore its settings as rc.4 did
  // (omad-8c50i.74), which `qs log` explains. Said once a session per client.
  function warnSettingsUnknown() {
    var targets = lists && Array.isArray(lists.targets) ? lists.targets : []
    var warned = settingsUnknownWarned
    var more = false
    targets.forEach(function(t) {
      if (!t.settingsUnknown || warned.indexOf(t.id) !== -1) return
      warned = warned.concat([t.id])
      more = true
      console.warn("omaddons: settings facts unknown for", t.id, "(a folder could not be listed); offering restore")
    })
    if (more) settingsUnknownWarned = warned
  }

  // The chooser closed: a late answer is dropped.
  function clearBackupsDetail() {
    detailSelection = null
    backupsDetail = null
  }

  // A `ref_ambiguous` choice: the refused restore again, for one folder (`folder:X`),
  // through the preview flow.
  function restoreFolder(addon) {
    var spec = failedPreview
    if (!spec || !spec.slots || !spec.slots.backup) return Model.copy("service.nothing_to_restore")
    return run("restore_addon", { "target": spec.slots.target, "addon": String(addon || ""), "backup": spec.slots.backup },
      Model.copy("restore.label.addon", { "owner": Model.possessive(String(addon || "")) }))
  }

  // The panel switched to `view`: read its data when it is older than viewMaxAgeMs or
  // a doorbell rang since. Local reads only: opening and switching never touch the
  // network.
  function readView(view) {
    currentView = String(view || "")
    // Issues reads nothing of its own: `status`, which the frame keeps current, is its data.
    var resource = currentView === "updates" || currentView === "installed" ? "list"
      : (currentView === "errors" ? "errors" : (currentView === "backups" ? "backups"
      : (currentView === "history" ? "history" : "")))
    if (resource === "") return false
    return readDue(resource, viewMaxAgeMs)
  }

  // `resource`'s read (list, errors, backups or history) when it is due: none is in, a
  // doorbell rang since, or the one in is older than `maxAgeMs` (none given: any age will
  // do). A backup's page opened from History asks for Backups' this way (omad-8c50i.66).
  function readDue(resource, maxAgeMs) {
    var have = resource === "list" ? lists : (resource === "errors" ? errors : (resource === "backups" ? backups : history))
    var at = resource === "list" ? listsAt : (resource === "errors" ? errorsAt : (resource === "backups" ? backupsAt : historyAt))
    var young = typeof maxAgeMs !== "number" || Date.now() - at <= maxAgeMs
    if (have && staleReads[resource] !== true && young) return false
    var next = {}
    for (var key in staleReads) if (key !== resource) next[key] = staleReads[key]
    staleReads = next
    return resource === "list" ? readList() : (resource === "errors" ? readErrors()
      : (resource === "backups" ? readBackups() : readHistory()))
  }

  // A view's Try again (Model.viewState's actions): its data read again now, whatever
  // its age. Issues' data is `status`: the cached one, asked again.
  function readAgain(view) {
    var resource = Model.VIEW_RESOURCES[String(view || "")]
    if (!resource || resource === "search") return false
    if (resource === "status") return refresh()
    var next = {}
    for (var key in staleReads) next[key] = staleReads[key]
    next[resource] = true
    staleReads = next
    return readView(view)
  }

  // Something changed (the doorbell, or the widget's own action): the bar first, then
  // the open panel's view, then everything else the open panels show and the open addon
  // page's addon, in the background (omad-8c50i.50, design doc §2.4). A closed panel
  // reads only status; it catches up when it opens (afterOpen).
  function changed() {
    refresh()
    staleReads = { "list": true, "errors": true, "backups": true, "history": true }
    if (panelOpen && currentView !== "") readView(currentView)
    if (panelOpen) {
      freshen()
      rereadAddonInfo()
    } else if (addonInfoSelection) {
      addonInfoStale = true
    }
  }

  // An open panel says what it shows (PanelView, Model.shownReads): `reads`, the reads
  // its view, pages and sheet show. Each bar's panel says its own, and what is shown is
  // every open one's. Anything of it a change made stale, or never read, is read now
  // (freshen); an open still waiting for its first status reads it after (afterOpen).
  function showing(key, reads) {
    // Only the reads freshen can ask for, each through its own template and words.
    var readable = ["backups", "errors", "history", "list"]
    var next = {}
    for (var k in shownBy) if (k !== String(key)) next[k] = shownBy[k]
    next[String(key)] = (Array.isArray(reads) ? reads : []).filter(function(r) { return readable.indexOf(r) !== -1 })
    shownBy = next
    if (panelOpen && !openFollowUp) freshen()
  }

  // What the open panels show, sorted, each once.
  function shownNow() {
    var out = []
    for (var key in shownBy) {
      var reads = shownBy[key]
      for (var i = 0; i < reads.length; i++) if (out.indexOf(reads[i]) === -1) out.push(reads[i])
    }
    return out.sort()
  }

  // Each read the open panels show that a change made stale, or that was never read, in
  // the background (omad-8c50i.50): behind the view's own read (readView), so a page
  // over a view that does not own its data (an addon page over Search) shows what the
  // change did. A read queued after the change serves, as the queue holds one per key;
  // one already running may have started before it, so a stale one is read again after
  // it, as readView does. A read never made runs unless one is on its way.
  function freshen() {
    var shown = shownNow()
    var queued = Model.readingResources([], queues)
    var marks = {}
    for (var key in staleReads) marks[key] = staleReads[key]
    var due = []
    for (var i = 0; i < shown.length; i++) {
      var resource = shown[i]
      var have = resource === "list" ? lists : (resource === "errors" ? errors : (resource === "backups" ? backups : history))
      if (marks[resource] === true) {
        delete marks[resource]
        if (queued.indexOf(resource) === -1) due.push(resource)
      } else if (!have && reading.indexOf(resource) === -1) {
        due.push(resource)
      }
    }
    staleReads = marks
    // Each read's own words, as its reader says them.
    var labels = { "list": Model.copy("activity.read.list"), "errors": Model.copy("activity.read.errors"),
      "backups": Model.copy("activity.read.backups"), "history": Model.copy("activity.read.history") }
    for (var d = 0; d < due.length; d++) {
      request({ "resource": due[d], "template": due[d], "label": labels[due[d]], "priority": "background" })
    }
  }

  // A search, view-bound to its query and target filter; All ("") searches every client
  // in one request. A newer query replaces a queued search (Model.enqueue) and stops one
  // still running for another query or client (1n2p.25): its answer would be dropped as
  // late, and the newer one would wait behind it. Whether the search was taken: false
  // when the network lane's queue is full (UX-42). A search not taken is nobody's
  // (omad-xyip6.19): the one before it stays the lane's own, so one still running keeps
  // its answer, and the view that asked says this one is not on its way.
  function searchFor(query, target) {
    var selection = { "query": String(query || ""), "target": String(target || "") }
    var before = searchSelection
    searchSelection = selection
    var shape = Model.searchRequest(selection.query, selection.target)
    var taken = request({
      "resource": "search", "template": shape.template, "lane": "network", "kind": "view", "target": selection.target,
      "selection": selection, "slots": shape.slots, "label": Model.copy("activity.search")
    })
    if (!taken) searchSelection = before
    var running = networkLane.request
    if (taken && running && running.resource === "search" && running.selection
        && (running.selection.query !== selection.query || running.selection.target !== selection.target)) {
      networkLane.cancel()
    }
    return taken
  }

  // The catalog for `target` ("" for All), once: a background read on the local lane,
  // whose failure stays out of the panel (the view says what to type instead) and is
  // asked again the next time. Whether a read was asked for now.
  function readCatalog(target) {
    var t = String(target || "")
    if (catalogs.hasOwnProperty(t) || catalogAsked.hasOwnProperty(t)) return false
    var asked = {}
    for (var key in catalogAsked) asked[key] = catalogAsked[key]
    asked[t] = true
    catalogAsked = asked
    var shape = Model.catalogRequest(t)
    return request({ "resource": "catalog", "template": shape.template, "lane": "local", "target": t,
      "priority": "background", "slots": shape.slots, "label": Model.copy("activity.read.catalog") })
  }

  // `d`: one bound dismissal per client in `plan` (`[{target, token}]`, the tokens of the
  // errors read the panel showed), one after another: the mutation lane keeps a single
  // queued user change. The first that does not succeed stops the rest.
  function dismissErrors(plan) {
    if (!canAct) return incompatibleText || Model.copy("service.not_ready")
    if (!Array.isArray(plan) || plan.length === 0) return Model.copy("result.dismiss.none")
    pendingDismissals = plan.slice(1)
    return dismissOne(plan[0])
  }

  // In the button's words, Mark as seen, the client by player name (omad-8c50i.23).
  function dismissOne(entry) {
    return runBound("dismiss_errors", { "target": entry.target },
      Model.copy("activity.label.dismiss", { "owner": Model.possessive(Model.sheetClient(targets, String(entry.target || ""), "")) }),
      entry.token)
  }

  // Search's "Every client it works on" (omad-3rre): `ref` installed on each client of
  // `targetIds`. `install` lands on one client per command, so each client's preview runs
  // in turn and one sheet shows every plan; Yes applies them in turn, each bound to its
  // own preview (`apply <plan_id>`), the first that does not commit stopping the rest.
  // `refs` (optional), by client id: that client's own build of a catalog name with a
  // build per client family (omad-8c50i.59), installed there in place of `ref`.
  function installEach(ref, addon, targetIds, refs) {
    if (!canAct) return incompatibleText || Model.copy("service.not_ready")
    var ids = Array.isArray(targetIds) ? targetIds : []
    if (ids.length < 2) return Model.copy("service.choose_two")
    var own = refs && typeof refs === "object" && !Array.isArray(refs) ? refs : {}
    var id = eachSerial + 1
    var specs = []
    // The addon by name, never its ref (omad-8c50i.23).
    var label = Model.installWords(String(addon || ""), String(ref || ""))
    for (var i = 0; i < ids.length; i++) {
      var target = String(ids[i])
      var build = own.hasOwnProperty(target) && typeof own[target] === "string" && own[target] !== "" ? own[target] : String(ref || "")
      // `addon`: the name Search showed, for a failure's words (omad-8c50i.85).
      var spec = { "template": "install", "slots": { "target": target, "ref": build },
        "label": label, "priority": "user", "mode": "match", "shown": [], "each": true, "eachId": id,
        "addon": String(addon || "") }
      var refusal = trialBuild(spec)
      if (refusal) return refusal
      specs.push(spec)
    }
    eachSerial = id
    eachInstall = { "id": id, "addon": String(addon || ref), "specs": specs, "done": [] }
    previewOf(specs[0], "", false)
    return ""
  }

  // Whether a change the player asked for waits its turn on the mutation lane. A
  // continuation is none: it carries on a change that already runs.
  function playersChangeWaits() {
    return queues.mutation.some(function(q) { return q.priority === "user" && q.continuation !== true })
  }

  // One client's preview of an install on several: kept with its plan and sheet (or why
  // it plans nothing there), then the next client's; after the last, the one sheet. A
  // preview that fails stops the rest, and nothing runs.
  function previewedEach(r, outcome, env) {
    var each = eachInstall
    var client = Model.sheetClient(targets, r.spec.slots.target, "")
    if (outcome !== "ok") {
      eachInstall = null
      failedPreview = r.spec
      lastError = errorOf(env, Model.copy("service.failed.on", { "label": r.label, "client": client, "why": outcome }), r)
      return
    }
    var decision = Model.previewDecision({ "mode": "match", "shown": [], "again": false, "path": "install",
      "context": root.context, "targets": targets }, env)
    // Each client's plan is exactly its own preview's (M4-D28): applied later, in turn.
    // A client with nothing to do has it installed already: the sheet says so there,
    // and with nothing to do anywhere the view refreshes, saying nothing (omad-vqkd).
    var nothing = decision.kind === "refresh"
    var entry = { "spec": r.spec, "client": client, "plan": decision.plan, "sheet": decision.sheet || null, "nothing": nothing,
      "why": decision.plan && decision.sheet ? "" : nothing ? Model.copy("each.nothing", { "addon": each.addon }) : String(decision.line || "") }
    var done = each.done.concat([entry])
    // A change the player asked for meanwhile waits in the queue: it is the newer
    // request, as on the lane (Model.enqueue), and the next client's preview would take
    // its place there. So this install ends here, nothing of it run, and the change the
    // player asked for last takes its turn (omad-osmkt).
    if (playersChangeWaits()) {
      eachInstall = null
      return
    }
    if (done.length < each.specs.length) {
      eachInstall = { "id": each.id, "addon": each.addon, "specs": each.specs, "done": done }
      previewOf(each.specs[done.length], "", false)
      return
    }
    eachInstall = null
    var withPlans = done.filter(function(e) { return !!e.plan && !!e.sheet })
    var notes = done.filter(function(e) { return !e.plan || !e.sheet })
      .map(function(e) { return Model.copy("each.skipped", { "client": e.client, "why": e.why }) })
    if (withPlans.length === 0) {
      if (done.some(function(e) { return !e.nothing }))
        lastResult = { "ok": true, "line": notes.join("; "), "partial": false, "commands": [], "fixes": [] }
      changed()
      return
    }
    confirm = { "sheet": Model.eachSheet(each.addon, withPlans.map(function(e) { return e.sheet }), notes), "heading": "", "stale": "" }
    pendingConfirm = { "each": withPlans, "addon": each.addon, "eachId": each.id, "contextGeneration": r.contextGeneration }
  }

  // One client's apply of an install on several: the next client's plan when it
  // committed, else the end: the result names the clients installed on, the one that
  // failed (a plan gone stale there is previewed again, that client alone) and the ones
  // never reached.
  function appliedEach(r, outcome, env) {
    var o = eachOutcome
    var client = Model.sheetClient(targets, r.spec.slots.target, "")
    var stale = !!env && Model.needsPreviewAgain(env)
    var ok = outcome === "ok" && !stale
    var committed = ok ? o.committed.concat([client]) : o.committed
    var failure = ok ? null : { "client": client, "why": stale ? Model.copy("each.stale") : (lastError ? lastError.message : outcome) }
    if (ok && pendingInstalls.length > 0) {
      var next = pendingInstalls[0]
      pendingInstalls = pendingInstalls.slice(1)
      eachOutcome = { "id": o.id, "addon": o.addon, "committed": committed }
      runPlan(next.plan, next.spec, r.contextGeneration)
      return
    }
    var notRun = pendingInstalls.map(function(p) { return p.client })
    pendingInstalls = []
    eachOutcome = null
    lastResult = { "ok": failure === null, "line": Model.eachInstallLine(o.addon, committed, failure, notRun),
      "partial": committed.length > 0 && failure !== null, "commands": [], "fixes": [] }
  }

  // An addon page opened on `ref` (its ref, else its name): what its source says of it,
  // its records and release notes, on the network lane, view-bound to that ref, so a
  // late answer for another page never lands. Read once per page open. Whether the read
  // was taken: one the full network lane could not take (UX-42) is told to the page as a
  // read that failed, in the lane's words, never left "Reading about it…" with nothing
  // on its way (omad-xyip6.19); the page opened again asks again.
  // `name` is the page's addon, for the activity bar's words (omad-8c50i.23): never its ref.
  function readAddonInfo(ref, name) {
    var selection = { "ref": String(ref || "") }
    if (selection.ref === "") return false
    addonInfoSelection = selection
    addonInfoName = String(name || "")
    addonInfoStale = false
    addonInfo = { "selection": selection, "data": null, "failed": "" }
    var taken = request(addonInfoRequest(selection, false))
    if (!taken) addonInfo = { "selection": selection, "data": null, "failed": Model.copy("activity.lane_full") }
    return taken
  }

  // The `info --changelog` read of an addon page's `selection`; `again` for its re-read
  // after a change, in the background.
  function addonInfoRequest(selection, again) {
    var shown = addonInfoName || Model.installName(selection.ref)
    var r = {
      "resource": "addon_info", "template": "addon_info", "lane": "network", "kind": "view",
      "selection": selection, "slots": { "ref": selection.ref },
      "label": shown ? Model.copy("activity.read.addon_info", { "addon": shown }) : Model.copy("activity.addon_info")
    }
    if (again) {
      r.priority = "background"
      r.reread = true
    }
    return r
  }

  // The open addon page's addon read again after a change (omad-8c50i.50, design doc
  // §2.4: "An open page stays open (its addon is re-read)"). The doorbell does not say
  // which addon changed, so any change does. The page keeps what it shows until the
  // answer lands, never "Reading about it…" again, and keeps its open Versions and
  // notes. In the background once the page has an answer, or a failure: no activity in
  // the bar, so nothing the player stops; a failed re-read goes to the shell's log and
  // the page keeps what it showed; one the full network lane cannot take changes
  // nothing. A page whose first read is still on its way asks it again as its own read,
  // so a failure is the page's to show. Whether it was taken.
  function rereadAddonInfo() {
    var selection = addonInfoSelection
    if (!selection) return false
    var answered = !!addonInfo && (addonInfo.data !== null || String(addonInfo.failed || "") !== "")
    return request(addonInfoRequest(selection, answered))
  }

  // The page closed: a late answer is dropped.
  function clearAddonInfo() {
    addonInfoSelection = null
    addonInfoName = ""
    addonInfoStale = false
    addonInfo = null
    addonReleasesSelection = null
    addonReleases = null
  }

  // An addon page's Versions (1n2p.24): its source's recent releases, with how likely
  // each loads on each client; asked once per ref while the page stays open. A read the
  // full network lane could not take is one that failed, as readAddonInfo's: said in the
  // lane's words, and asked again the next time `v` opens them (omad-xyip6.19).
  function readAddonReleases(ref, name) {
    var selection = { "ref": String(ref || "") }
    if (selection.ref === "") return false
    if (addonReleases && addonReleases.selection.ref === selection.ref && !addonReleases.failed) return true
    addonReleasesSelection = selection
    addonReleases = { "selection": selection, "data": null, "failed": "" }
    var shown = String(name || "") || Model.installName(selection.ref)
    var taken = request({
      "resource": "addon_releases", "template": "addon_releases", "lane": "network", "kind": "view",
      "selection": selection, "slots": { "ref": selection.ref },
      "label": shown ? Model.copy("activity.read.releases", { "owner": Model.possessive(shown) }) : Model.copy("activity.read.releases.any")
    })
    if (!taken) addonReleases = { "selection": selection, "data": null, "failed": Model.copy("activity.lane_full") }
    return taken
  }

  // A row's release notes (`e`, 1n2p.21), view-bound to that row. Whether the read was
  // taken. Taken, a row told before that its notes could not be read reads again. Not
  // taken (the network lane's queue is full, UX-42), the row is told so in the lane's
  // words, never left "Reading the release notes…" with nothing on its way; notes
  // already read for that very row stay as read (omad-xyip6.19).
  function readChangelog(target, addon) {
    var selection = { "target": String(target || ""), "addon": String(addon || "") }
    changelogSelection = selection
    var taken = request({
      "resource": "changelog", "template": "changelog", "lane": "network", "kind": "view", "target": selection.target,
      "selection": selection, "slots": { "target": selection.target, "addon": selection.addon },
      "label": selection.addon ? Model.copy("activity.read.changelog", { "owner": Model.possessive(selection.addon) })
        : Model.copy("activity.changelog")
    })
    var mine = !!changelog && !!changelog.selection && changelog.selection.target === selection.target
      && changelog.selection.addon === selection.addon
    if (taken && mine && changelog.failed) changelog = null
    if (!taken && !(mine && !changelog.failed)) {
      changelog = { "selection": selection, "data": null, "failed": Model.copy("activity.lane_full") }
    }
    return taken
  }

  function mutation(fields) {
    var base = { "kind": "mutation", "lane": "mutation", "purpose": "action" }
    for (var key in fields) if (fields.hasOwnProperty(key)) base[key] = fields[key]
    if (!base.target && base.slots && base.slots.target) base.target = base.slots.target
    return request(base)
  }

  // ---- the previewed-action runner (M3-D9, M4-D28): previewOf runs an action's dry run,
  // applyPreview carries out what Model.previewDecision makes of it, runPlan applies the
  // plan it offered, and applyAction reads that `apply` and previews again when it was
  // refused. `again` marks a preview after a refused plan: it goes first, and is never
  // applied without the dialog. `first` alone puts it first: the new preview after a
  // bound run went stale carries that run on, so it replaces no change the player queued
  // meanwhile (omad-osmkt).
  function previewOf(spec, stale, again, first) {
    var fields = {
      "resource": spec.template || "cli", "template": spec.template || "", "slots": spec.slots || {},
      "cli": spec.cli || null, "label": spec.label, "priority": spec.priority || "user",
      "preview": true, "purpose": "preview", "spec": spec, "stale": stale || "",
      "mode": spec.mode || "", "shown": spec.shown || null, "again": again === true,
      "continuation": again === true || first === true
    }
    // A pasted list goes with its preview, and again with a preview made after its plan
    // was refused; never with the plan's apply, which holds the text (1n2p.37).
    if (typeof spec.stdin === "string") fields.stdin = spec.stdin
    // A match preview may ask the sources: the network deadline, kept alive by progress.
    // A confirm preview and every apply run under the mutation lane's (none).
    if (spec.mode === "match") {
      fields.deadlineMs = networkDeadlineMs
      fields.inactivity = true
    }
    return mutation(fields)
  }

  // The plan a preview offered, applied: first on the mutation lane, replacing nothing,
  // in the generation it was previewed in.
  function runPlan(plan, spec, generation) {
    return mutation({
      "resource": spec.template || "cli", "cli": plan.argv.slice(), "plan": plan, "label": spec.label,
      "priority": spec.priority || "user", "purpose": "planned", "spec": spec, "continuation": true,
      "contextGeneration": generation
    })
  }

  // A preview's answer. On a plan-storing path, Model.previewDecision says what it means:
  // apply the plan, ask in the dialog, refresh, or run nothing and say why. Elsewhere
  // (`targets rm`), M3's dialog: Yes runs the command bound to its token, or confirmed.
  function applyPreview(r, outcome, env) {
    // A confirmation still open for another change is let go for this one's answer.
    if (pendingConfirm && pendingConfirm.spec && pendingConfirm.spec !== r.spec) dropConfirm("cancelled", "")
    confirm = null
    pendingConfirm = null
    // One client's preview of an install on several (omad-3rre): a step of the install
    // the service holds. A step of another one (a newer install took its place, or it was
    // let go) is nobody's: nothing of it is kept, shown or run (omad-osmkt). A client
    // previewed again after its plan went stale is that client's own preview, read below.
    if (r.spec && r.spec.each === true && r.again !== true) {
      if (eachInstall && eachInstall.id === r.spec.eachId) previewedEach(r, outcome, env)
      return
    }
    // A bound repair (M4-D44): the doctor's envelope has no `data` (M4-D34) and a dry run
    // with something to repair exits 1, so Model.doctorPreviewDecision reads it before
    // anything generic does. Yes runs the same argv bound to the preview's token.
    if ((outcome === "ok" || outcome === "failed") && r.spec && r.spec.mode === "bind") {
      var repair = Model.doctorPreviewDecision(r.spec, env, root.context, targets)
      lastPreview = { "resource": r.resource, "decision": repair.kind, "planId": null }
      if (repair.kind === "dialog") {
        confirm = { "sheet": Model.withStale(repair.sheet, r.stale), "heading": "", "stale": r.stale }
        pendingConfirm = { "spec": r.spec, "token": repair.token, "binds": true, "plan": null, "contextGeneration": r.contextGeneration }
      } else if (repair.kind === "refresh") {
        // Nothing left to repair: the view refreshes, saying nothing (omad-vqkd).
        changed()
        answerDone(r, true, "", "ok")
      } else if (repair.kind === "refuse") {
        lastError = { "message": repair.line, "code": "not_previewed", "fixes": [], "fixText": repair.fixText || "" }
        changed()
        answerDone(r, false, repair.line, "failed")
      } else {
        failedPreview = r.spec
        lastError = errorOf(env, Model.copy("service.failed",
          { "label": r.label, "why": outcome === "ok" ? Model.copy("service.no_repair_report") : outcome }), r)
        answerDone(r, false, Model.changeFailedLine(lastError, r.label), "failed")
      }
      return
    }
    if (outcome !== "ok") {
      failedPreview = r.spec
      lastError = errorOf(env, r.label + ": " + outcome, r)
      // A way back whose addon moved on (RG-61): the envelope's own words stand, and the
      // errors are read again so the stale button goes; nothing is tried again.
      if (r.cli && Model.classifyCliArgv(r.cli).path === "skip" && env && env.error && env.error.code === "plan_stale") readErrors()
      // A pasted list the CLI refused (1n2p.37): where its mistake is, in the panel's words.
      var pasted = typeof r.stdin === "string" ? Model.pasteFailure(env) : null
      if (pasted) lastError = { "message": pasted, "code": "desired_state_invalid", "fixes": [], "fixText": "", "choices": [], "folder": "" }
      // The row's words: the card's when the answer had an envelope, else the panel's for
      // how it ended (a timeout), never "label: timeout".
      answerDone(r, false, env ? Model.changeFailedLine(lastError, r.label) : Model.failureWords(r.label, outcome), "failed")
      return
    }
    var path = r.cli ? Model.classifyCliArgv(r.cli).path : Model.templateShape(r.template, templates).path
    if (!Model.storesPlan(path)) {
      var token = env.data && typeof env.data.precondition === "string" ? env.data.precondition : ""
      confirm = { "sheet": Model.withStale(Model.confirmSheet(r.template || path, env, root.context, targets, root.history), r.stale),
        "heading": "", "stale": r.stale }
      pendingConfirm = { "spec": r.spec, "token": token, "binds": Model.CLI_PATHS[path].binds, "plan": null, "contextGeneration": r.contextGeneration }
      return
    }
    // The session's directories and the clients shorten the paths a repair's undo lists
    // (`<config>/…`); History names what an undo reverts (omad-8c50i.65).
    // A pasted list (omad-8c50i.86) is previewed on the client it was pasted on, or All.
    var pasted = typeof r.stdin === "string"
      ? { "scope": r.spec && r.spec.slots && typeof r.spec.slots.target === "string" ? r.spec.slots.target : "" } : null
    var decision = Model.previewDecision({ "mode": r.mode, "shown": r.shown, "again": r.again === true, "path": path,
      "context": root.context, "targets": targets, "unpinned": r.template === "install_version", "history": root.history,
      "paste": pasted }, env)
    lastPreview = { "resource": r.resource, "decision": decision.kind, "planId": decision.plan ? decision.plan.planId : null }
    // An undo's sheet without History's lines names the change, not the addons: the log
    // says why (a read that failed, a change older than History reads, no transaction id).
    if (path === "undo" && decision.kind === "dialog") {
      var why = Model.undoFallbackWhy(env, root.history)
      if (why !== "" && r.historyOutcome !== undefined && r.historyOutcome !== "ok") why = "read_failed"
      if (why !== "") console.warn("omaddons: the undo sheet has no History lines for", Model.undoTxIds(env.data).join(", "), "(" + why + ")")
    }
    if (decision.kind === "direct") {
      runPlan(decision.plan, r.spec, r.contextGeneration)
    } else if (decision.kind === "dialog") {
      confirm = { "sheet": Model.withStale(decision.sheet, r.stale), "heading": decision.heading, "stale": r.stale }
      pendingConfirm = { "spec": r.spec, "plan": decision.plan, "contextGeneration": r.contextGeneration }
    } else if (decision.kind === "refresh") {
      // Nothing to do: the view refreshes, saying nothing (omad-vqkd), but for a pasted
      // list, whose line says its clients already match it (omad-8c50i.86), answered as
      // "unchanged", so it is never taken for a change's result.
      changed()
      answerDone(r, true, decision.line, decision.line !== "" ? "unchanged" : "ok")
    } else {
      lastError = { "message": decision.line || Model.copy("service.failed", { "label": r.label, "why": Model.copy("service.no_answer") }),
        "code": "not_previewed", "fixes": [], "fixText": decision.fixText || "" }
      changed()
      answerDone(r, false, lastError.message, "failed")
    }
  }

  // A preview the player asked for that answered while no panel was open (omad-26vbb).
  // The sheet it opened waits where nobody looks, and holds automatic updates back until
  // it is answered: one notification says that it waits. A preview that failed opened no
  // sheet and ran nothing, so its failure card (`cardBefore` is the one from before it)
  // is all there is: its title is said as a failed change's is. A click opens the panel.
  // One client's step of an install on several does neither, so only the one sheet, or
  // the failure that ends the install, speaks.
  function previewUnseen(r, cardBefore) {
    if (panelOpen || !canAct || r.kind !== "mutation" || r.priority === "background") return
    if (confirm !== null) {
      Quickshell.execDetached(Model.waitingToastArgv(r.label, Model.PLUGIN_ID))
    } else if (lastError !== null && lastError !== cardBefore) {
      // Its code's title when it has words, never the CLI's message (omad-8c50i.18).
      var title = lastError.title || lastError.message
      Quickshell.execDetached(Model.resultToastArgv(title, false, Model.PLUGIN_ID))
    }
  }

  // A change's answer to whoever asked for it (omad-8c50i.54): `done(ok, line, how)` on
  // request `r`, or on the spec it carries on (its preview's, its plan's), called once and
  // never again. `how` is "ok", "failed", "cancelled" or "unchanged"; `line` is what the
  // toast says of a change that worked, the failure's words (Model.changeFailedLine) of
  // one that did not, "" for one cancelled, and for "unchanged" (a pasted list its clients
  // already match, omad-8c50i.86) that they match it. The view that asked may be gone by
  // then, so a throw is logged, as a copy's answer is.
  function answerDone(r, ok, line, how) {
    var holder = r && typeof r.done === "function" ? r : (r && r.spec && typeof r.spec.done === "function" ? r.spec : null)
    if (!holder) return
    var done = holder.done
    holder.done = null
    try {
      done(ok === true, String(line || ""), String(how || (ok ? "ok" : "failed")))
    } catch (e) {
      console.warn("omaddons: a change's answer reached no view:", e)
    }
  }

  // The open confirmation let go without its Yes (No, a newer preview in its place, a
  // binary turned incompatible): its change is answered as `how`, with `line`.
  function dropConfirm(how, line) {
    var pending = pendingConfirm
    confirm = null
    pendingConfirm = null
    if (pending && pending.spec) answerDone({ "spec": pending.spec }, false, line || "", how)
  }

  // A mutating template by name: a `preview` template (and any destructive one) runs its
  // dry run first (M3-D9, M4-D28), silent ones run in the background. `shown` is what
  // the view showed of the change, for a `match` preview. `input` is a pasted addon list
  // for a template that takes one on standard input (1n2p.37); buildArgv checks it again.
  // `done(ok, line, how)` hears how it ended, once (answerDone), when it was taken.
  // `addon` is the name the view showed for a template that takes a ref or a folder, not a
  // name (`install`, `ignore`): never a slot, so never in the argv, only in its result's
  // and its failure's words (Model.askedOf, omad-8c50i.85). Returns "" or why it was
  // refused.
  function run(name, slots, label, shown, input, done, addon) {
    if (!canAct) return incompatibleText || Model.copy("service.not_ready")
    var template = templates.hasOwnProperty(name) ? templates[name] : null
    if (!template || template.mutates !== true) return cantRun("no such action: " + name)
    if (template.bind === true) return cantRun(name + " runs with its view's token (runBound)")
    var spec = { "template": name, "slots": slots || {}, "label": String(label || Model.copy("service.label.change")),
      "priority": template.silent === true ? "background" : "user" }
    if (typeof addon === "string" && addon !== "") spec.addon = addon
    if (typeof input === "string") spec.stdin = input
    var refusal = trialBuild(spec)
    if (refusal) return refusal
    var answer = typeof done === "function" ? done : null
    var path = Model.templateShape(name, templates).path
    if (template.preview || Model.CLI_PATHS[path].destructive) {
      // `bind` (a repair): Yes runs the same argv bound to the preview's token.
      spec.mode = template.preview === "match" ? "match" : (template.preview === "bind" ? "bind" : "confirm")
      spec.shown = Array.isArray(shown) ? shown : []
      // On the spec, which its preview, its plan and a preview again carry on.
      spec.done = answer
      previewOf(spec, "", false)
    } else {
      mutation({ "resource": name, "template": name, "slots": spec.slots, "label": spec.label, "priority": spec.priority,
        "addon": spec.addon || "", "done": answer })
    }
    return ""
  }

  // A request the panel itself got wrong (a template it doesn't have, an argv the
  // classifier refuses): never the player's doing, so one sentence for them, and the
  // detail for the shell's log (omad-8c50i.23).
  function cantRun(detail) {
    console.warn("omaddons: refused:", detail)
    return Model.copy("service.cant_run")
  }

  // A `bind` template (`dismiss_errors`): no dialog, the token of the view it acts on.
  function runBound(name, slots, label, token) {
    if (!canAct) return incompatibleText || Model.copy("service.not_ready")
    var template = templates.hasOwnProperty(name) ? templates[name] : null
    if (!template || template.bind !== true) return cantRun("no such action: " + name)
    var spec = { "template": name, "slots": slots || {}, "label": String(label || Model.copy("service.label.change")),
      "token": String(token || "") }
    var refusal = trialBuild(spec)
    if (refusal) return refusal
    mutation({ "resource": name, "template": name, "slots": spec.slots, "label": spec.label, "token": spec.token, "purpose": "bind", "spec": spec })
    return ""
  }

  // An argv from CLI output (a fix, a recommendation, an undo): runnable only when the
  // classifier accepts it; destructive ones preview first. `done` hears how a change
  // ended, as run's does; a read never calls it.
  function runCliArgv(argv, label, done) {
    if (!canAct) return incompatibleText || Model.copy("service.not_ready")
    var verdict = Model.classifyCliArgv(argv)
    if (!verdict.ok) return cantRun("not a command the widget runs (" + verdict.reason + ")")
    // With no label, the words of the command it runs (Model.fixLabel), never its path.
    var spec = { "cli": argv.slice(), "label": String(label || Model.fixLabel({ "argv": argv }, targets, false)), "priority": "user" }
    var answer = typeof done === "function" ? done : null
    // A destructive command, an install or an update the CLI offered (Install BugGrabber,
    // a failure's fix, 1n2p.32): its dry run first, then the plan sheet, as README
    // promises for every install and update; the view never showed what it would bring.
    if (verdict.destructive || verdict.path === "install" || verdict.path === "update") {
      spec.mode = "confirm"
      spec.shown = []
      spec.done = answer
      previewOf(spec, "", false)
    } else if (verdict.mutates) {
      mutation({ "resource": "cli:" + verdict.path, "cli": spec.cli, "label": spec.label, "done": answer })
    } else {
      // A read that asks the sources runs on the network lane, as its templates do:
      // its deadline then follows its progress, and status refreshes never wait on it.
      var network = verdict.path === "outdated" || verdict.path === "search"
        || (verdict.path === "info" && argv.indexOf("--changelog") !== -1)
      request({ "resource": "cli:" + verdict.path, "cli": spec.cli, "label": spec.label, "purpose": "action",
        "lane": network ? "network" : "local" })
    }
    return ""
  }

  // Yes on the open confirmation, in the generation the preview was made in: the plan
  // the preview offered, applied; else (no plan-storing path) the real run, bound to its
  // preview's token when the path binds.
  function confirmYes() {
    if (!confirm || !pendingConfirm) return Model.copy("service.nothing_to_confirm")
    if (!canAct) return incompatibleText || Model.copy("service.not_ready")
    var pending = pendingConfirm
    confirm = null
    pendingConfirm = null
    // An install on several clients: the first client's plan; the rest follow it.
    if (pending.each) {
      eachOutcome = { "id": pending.eachId, "addon": pending.addon, "committed": [] }
      pendingInstalls = pending.each.slice(1)
      runPlan(pending.each[0].plan, pending.each[0].spec, pending.contextGeneration)
      return ""
    }
    var spec = pending.spec
    if (pending.plan) {
      runPlan(pending.plan, spec, pending.contextGeneration)
      return ""
    }
    mutation({
      "resource": spec.template || "cli", "template": spec.template || "", "slots": spec.slots || {},
      "cli": spec.cli || null, "label": spec.label, "purpose": "confirmed", "spec": spec,
      "token": pending.binds ? pending.token : "", "confirmed": !pending.binds,
      "contextGeneration": pending.contextGeneration
    })
    return ""
  }

  function confirmNo() {
    dropConfirm("cancelled", "")
  }

  // After a version from Versions went in unpinned (omad-8c50i.87): asks whether to pin
  // it there, `ask` being `{target, ref, version}`, as its install's `done` hears it
  // worked. The addon is named as the install's answer recorded it (`lastResult.placed`:
  // the item on that client from that ref at that version), never as the page called it,
  // and with no such item there is nothing to ask. Its Yes runs `pin` (records only,
  // undoable, as `p` does); "Not now" and Esc leave it unpinned and say nothing. Never
  // over another sheet, with the panel closed, or when the panel cannot act. Whether it
  // asked.
  function askPin(ask) {
    if (!ask || typeof ask !== "object" || !panelOpen || confirm || pendingConfirm || !canAct) return false
    var placed = lastResult && Array.isArray(lastResult.placed) ? lastResult.placed : []
    var hit = null
    for (var i = 0; i < placed.length && !hit; i++) {
      var p = placed[i]
      if (p.target === String(ask.target || "") && p.request === String(ask.ref || "") && p.version === String(ask.version || "")) hit = p
    }
    if (!hit) return false
    confirm = { "sheet": Model.pinAskSheet(hit.name, hit.version), "heading": "", "stale": "" }
    pendingConfirm = { "spec": { "template": "pin", "slots": { "target": hit.target, "addon": hit.name },
      "label": Model.copy("activity.label.pin", { "addon": hit.name }) }, "token": "", "binds": false, "plan": null,
      "contextGeneration": contextGeneration }
    return true
  }

  function trialBuild(spec) {
    try {
      argvOf({ "template": spec.template || "", "slots": spec.slots || {}, "cli": spec.cli || null, "label": spec.label,
        "preview": true, "token": "", "confirmed": false, "stdin": typeof spec.stdin === "string" ? spec.stdin : null })
    } catch (e) {
      return String(e.message || e)
    }
    return ""
  }

  function argvOf(r) {
    var opts = {
      "binary": root.binary, "label": r.label || r.template || Model.copy("service.label.change"),
      "templates": root.templates, "preview": r.preview === true, "token": r.token || "", "confirmed": r.confirmed === true,
      "plan": r.plan || null, "stdin": typeof r.stdin === "string" ? r.stdin : null
    }
    return r.cli ? Model.cliArgv(r.cli, opts) : Model.buildArgv(r.template, r.slots, opts)
  }

  // ------------------------------------------------------------- the lanes

  function laneNamed(name) {
    return name === "mutation" ? mutationLane : (name === "network" ? networkLane : localLane)
  }

  // Starts what the free lanes may run next. A mutation is rechecked just before it
  // starts (M3-D42): a compatible binary, and the generation it was asked in.
  function pump() {
    var busy = { "mutation": mutationLane.busy, "local": localLane.busy, "network": networkLane.busy }
    var next = Model.nextRequest(queues, busy)
    queues = next.queues
    var again = false
    for (var name in next.start) {
      var r = next.start[name]
      if (!r) continue
      if (r.kind === "mutation" && (phase === "incompatible" || r.contextGeneration !== contextGeneration)) {
        lastError = { "message": incompatibleText || Model.copy("service.changed_meanwhile"), "code": "incompatible", "fixes": [] }
        answerDone(r, false, lastError.message, "failed")
        again = true
        continue
      }
      var built = null
      try {
        built = argvOf(r)
      } catch (e) {
        lastError = { "message": String(e.message || e), "code": "refused", "fixes": [] }
        // The build's own message is the panel's detail, for the log; the row has words.
        answerDone(r, false, Model.copy("service.cant_run"), "failed")
        again = true
        continue
      }
      // A silent change (M3-D11) shows no progress and leaves the panel's changes on: one
      // asked meanwhile queues behind it ("next: …").
      if (r.kind === "mutation" && r.priority !== "background") startAction(r)
      setActivity(name, Model.activityStart(r, Date.now(), lists))
      laneNamed(name).run(r, built.argv, built.stdin)
    }
    queuedAction = queuedLabel()
    queuedText = Model.queuedText(queues)
    refreshBar()
    if (again) Qt.callLater(pump)
  }

  // Lane `name`'s activity (null for none), as a fresh object so the change signal fires.
  function setActivity(name, value) {
    var next = { "mutation": activities.mutation, "network": activities.network, "local": activities.local }
    next[name] = value
    activities = next
  }

  // The activity of request `r` on its lane, or null when the lane shows another's.
  function activityOf(r) {
    var a = activities[Model.laneOf(r)]
    return a && a.id === r.id ? a : null
  }

  // The bar button's model (Model.barState) from what the service knows now: the last
  // status, the phase, whether a change the player asked for runs or a check runs or
  // waits (Model.barWorking, so a right click spins at once), and how old the answer
  // is. Replaced only when it changes, so the bar copies redraw only then.
  // The phase card (Model.phaseCard) follows the same inputs, so it is refreshed here too.
  function refreshBar() {
    var now = Date.now()
    var status = { "failed": statusFailed, "summary": summary, "targets": targets, "issues": machineIssues }
    var next = Model.barState(status, { "phase": phase, "working": Model.barWorking(activities, queues),
      "nowMs": now, "answeredAtMs": lastRefreshMs, "staleAfterMs": Model.barStaleAfterMs(root.settings),
      "incompatible": incompatible })
    if (!Model.jsonEqual(bar, next)) bar = next
    var card = Model.phaseCard(phase, { "binary": root.binary, "home": root.home,
      "outcome": statusFailure ? statusFailure.outcome : "", "failure": statusFailure,
      "deadlineSec": Math.max(1, Math.round(localDeadlineMs / 1000)), "mine": widgetVersion, "incompatible": incompatible })
    if (!Model.jsonEqual(phaseCard, card)) phaseCard = card
  }

  // A request that ended with no envelope, as the failure card shows it: its words
  // (Model.failureWords) and the details a bug report needs (Model.failureDetails).
  function failureOf(r, outcome, tail) {
    return { "message": Model.failureWords(r.label, outcome), "code": outcome, "fixes": [], "fixText": "", "choices": [],
      "folder": "", "details": Model.failureDetails(failureFacts(r, outcome, tail), root.context, widgetVersion) }
  }

  function failureFacts(r, outcome, tail) {
    return { "label": r.label, "argv": Model.listOf(r.argv), "exitCode": typeof r.exitCode === "number" ? r.exitCode : -1,
      "outcome": outcome, "tail": Model.listOf(tail) }
  }

  // Asks `status` again after a missing or silent binary, sooner first (5 s, 15 s, then
  // every 60 s), with the panel open or closed; an answer stops it (applyStatus).
  function scheduleRetry() {
    if (retryTimer.running) return
    retryTimer.interval = Model.retryDelayMs(retryStep, retryDelaysMs)
    retryStep++
    retryTimer.restart()
  }

  function queuedLabel() {
    var list = queues.mutation
    for (var i = 0; i < list.length; i++) if (list[i].priority === "user") return list[i].label
    return ""
  }

  function startAction(r) {
    action = { "name": r.template || r.resource, "label": r.label, "current": 0, "total": 0,
      "message": !r.preview ? "" : Model.copy(r.mode === "match" ? "activity.preview.match.now"
        : r.mode === "bind" ? "activity.preview.bind.now" : "activity.preview.confirm.now") }
  }

  // A progress event of any lane's request: its activity follows it (reads too, UX-34);
  // a change's `action` keeps its counts for state().
  function laneProgress(r, event) {
    var a = activityOf(r)
    if (a) setActivity(Model.laneOf(r), Model.activityProgress(a, event, Date.now()))
    if (r.kind !== "mutation" || !action) return
    action = { "name": action.name, "label": action.label,
      "current": typeof event.current === "number" ? event.current : 0,
      "total": typeof event.total === "number" ? event.total : 0, "message": Model.progressLine(event) }
  }

  function selectionFor(r) {
    if (r.resource === "search") return searchSelection
    if (r.resource === "changelog") return changelogSelection
    if (r.resource === "addon_info") return addonInfoSelection
    if (r.resource === "addon_releases") return addonReleasesSelection
    if (r.resource === "errors_raw") return rawSelection
    if (r.resource === "backups_detail") return detailSelection
    if (r.resource === "explain") return explainSelection
    return null
  }

  // `rows` (`{<key>: word}`) say what happened to them for rowDoneMs; none leaves the
  // last ones as they are.
  function markDone(rows) {
    if (!rows || Object.keys(rows).length === 0) return
    doneRows = rows
    doneTimer.restart()
  }

  function noteOutcome(r, outcome) {
    var next = {}
    for (var key in outcomes) next[key] = outcomes[key]
    next[r.resource] = outcome
    outcomes = next
  }

  // The failure card of `env`'s error. `r`, the request it answered, gives the words
  // what it acted on (Model.askedOf), and a change Try again can run again (`retry`).
  function errorOf(env, fallback, r) {
    if (env && env.error) {
      // Its code's words, when it has some: a title, a sentence and the card's own buttons;
      // the message then shows only under Details (omad-8c50i.18, design doc §6.1).
      var asked = Model.askedOf(r)
      // An argv the words cannot read a command from (omad-8c50i.63): a generic title in a
      // field report then comes with the argv's first 8 elements, where the panel's own
      // flags and its label are.
      if (Array.isArray(asked.argv) && asked.argv.length > 0 && Model.panelArgvPath(asked.argv) === "")
        console.warn("omaddons: failure words without a command path:", JSON.stringify(asked.argv.slice(0, 8)))
      var words = Model.errorWords(env.error, { "targets": targets, "argv": asked.argv, "target": asked.target,
        "addon": asked.addon, "ref": asked.ref, "path": asked.path, "command": String(env.command || ""),
        "home": context ? context.HOME : "" })
      // Use the gh login that got no token (omad-8c50i.54): the shell line that sets one
      // by hand is no fix for gh, so the card shows none.
      var fromGh = Model.argvFromGh(asked.argv) && ["auth_required", "usage"].indexOf(String(env.error.code)) !== -1
      return { "message": String(env.error.message || fallback), "code": String(env.error.code || ""),
        "title": words ? words.title : "", "sentence": words ? words.sentence : "",
        "buttons": words ? words.buttons : [], "retry": retrySpec(r),
        "fixes": Model.fixButtonsBesideSearch(env, targets),
        "fixText": fromGh || Model.searchFixOf(env) !== "" ? "" : Model.fixText(env),
        // A restore's ownership choices, and the backup's folder for a copy by hand.
        "choices": Model.ambiguityChoices(env), "folder": Model.backupFolderOf(env),
        // A name nothing is known for: Search for it, in place of its command (omad-z5il).
        "search": Model.searchFixOf(env) }
    }
    return { "message": fallback, "code": "", "fixes": [], "fixText": "", "choices": [], "folder": "", "search": "" }
  }

  // What a failure card's Try again runs again: the player's change `r` was, by its
  // template or its argv, previewed first as every change is. null for a read, a
  // background change, a bound one (its token is the view's) or one client's step of
  // an install on several.
  function retrySpec(r) {
    if (!r || r.kind !== "mutation" || r.priority === "background" || r.purpose === "bind") return null
    var spec = r.spec || r
    if (spec.each === true || spec.auto === true) return null
    if (Array.isArray(spec.cli)) return { "cli": spec.cli.slice(), "label": String(spec.label || r.label || "") }
    if (typeof spec.template === "string" && spec.template !== "")
      return { "template": spec.template, "slots": spec.slots || {}, "label": String(spec.label || r.label || ""),
        "shown": Array.isArray(spec.shown) ? spec.shown : [] }
    return null
  }

  // The failure card's Try again (omad-8c50i.18): the failed change run again from its
  // preview, never its old plan. Returns "" or why it was refused.
  function retryFailure() {
    var spec = lastError && lastError.retry ? lastError.retry : null
    if (!spec) return Model.copy("service.nothing_to_retry")
    var refusal = spec.cli ? runCliArgv(spec.cli, spec.label) : run(spec.template, spec.slots, spec.label, spec.shown)
    // Taken, the card has its answer; the run says how it goes.
    if (refusal === "") dismissError()
    return refusal
  }

  // Called by a lane (directly, so the values stay JavaScript) when a request ends.
  // `meta` is `{argv, exitCode}`, kept on the request for its failure's details.
  function laneFinished(r, outcome, stdout, tail, meta) {
    if (meta) {
      r.argv = meta.argv
      r.exitCode = meta.exitCode
    }
    var env = outcome === "ok" || outcome === "failed" || outcome === "incompatible" ? Model.parseEnvelope(stdout) : null
    // A child that outlived its SIGKILL: the lane let it go (the watchdog), and says so
    // whatever it was running, a background read included.
    if (outcome === "stuck") {
      lastError = failureOf(r, outcome, tail)
      lastErrorResource = r.resource
    }
    // An undo's preview that waits for History keeps saying it runs until its sheet opens
    // (omad-8c50i.65); a local read shows no activity of its own.
    var waits = r.purpose === "preview" && outcome === "ok" && !(r.spec && r.spec.auto === true) && Model.undoNeedsHistory(env, history)
    if (activityOf(r) && !waits) setActivity(Model.laneOf(r), null)
    if (r.kind === "mutation") {
      action = null
      // The rows it changed say so a moment (Model.changedRows), then read as usual.
      if (env && r.priority !== "background" && r.purpose !== "preview") markDone(Model.changedRows(env))
    }
    refreshBar()
    noteOutcome(r, outcome)
    requestFinished(r.resource, outcome)
    // A catalog read with no answer is asked again the next time the view needs it.
    if (r.resource === "catalog" && outcome !== "ok") {
      var asked = {}
      for (var scope in catalogAsked) if (scope !== String(r.target || "")) asked[scope] = catalogAsked[scope]
      catalogAsked = asked
    }
    if (outcome === "missing") {
      pendingDismissals = []
      // An install on several clients goes no further without its binary.
      eachInstall = null
      pendingInstalls = []
      eachOutcome = null
      // A path an answer named that no longer starts goes back to PATH once
      // (Model.resolutionAfterMissing): a status through it says at once whether omaddons
      // is still there, and only PATH or the setting's path missing is the missing card.
      var back = Model.resolutionAfterMissing(resolution, Model.listOf(r.argv)[0])
      resolution = back.resolution
      if (back.retry) refresh()
      else {
        phase = "missing"
        statusFailure = failureFacts(r, outcome, tail)
        scheduleRetry()
        // The settings sheet's binary check: nothing starts there (omad-8c50i.54).
        binaryChecked(r.contextGeneration, "missing", "")
      }
      refreshBar()
      if (r.kind === "mutation") {
        lastError = failureOf(r, outcome, tail)
        answerDone(r, false, lastError.message, "failed")
      }
      scanEnded(r, false, Model.failureWords(r.label, outcome))
      // An automatic update goes no further without its binary (1n2p.36).
      if (r.spec && r.spec.auto === true) autoUpdateStage = ""
    } else if (outcome === "incompatible" && r.contextGeneration === contextGeneration) {
      // Of this generation only (omad-gkjje): an answer the binary before a change of the
      // setting gave late says nothing about the one the panel runs now, and is dropped
      // below as every other late answer is.
      if (r.resource === "status") learn(r, env)
      enterIncompatible(env)
      binaryChecked(r.contextGeneration, "incompatible", incompatibleText)
      answerDone(r, false, incompatibleText, "failed")
      scanEnded(r, false, incompatibleText)
    } else if (Model.acceptResult(r, lastApplied, selectionFor(r), contextGeneration)) {
      if (r.kind !== "mutation") lastApplied = Model.markApplied(lastApplied, r)
      apply(r, outcome, env, tail)
    } else {
      console.log("omaddons: dropped a late", r.resource, "answer")
      if (r.spec && r.spec.auto === true) autoUpdateStage = ""
      // Whoever asked hears that the answer came too late to show (omad-8c50i.54).
      answerDone(r, false, Model.copy("service.answered_late"), "failed")
      scanEnded(r, false, Model.copy("service.answered_late"))
    }
    // A preview that would have waited and did not (a late answer) says it ended.
    if (waits && !(undoHeld && undoHeld.r === r) && activityOf(r)) setActivity(Model.laneOf(r), null)
    // History answered: the undo waiting for it opens its sheet once History holds every
    // change it reverts, or this is the read asked for it (or one that took its place),
    // ok or not; a read that failed or timed out gives the fallback words.
    if (undoHeld && r.resource === "history" && (r.id >= undoHeld.afterId || !Model.undoNeedsHistory(undoHeld.env, history))) {
      releaseHeldUndo(outcome)
    }
    pump()
  }

  // An undo's preview whose reverted change History does not hold waits for a read of it
  // before its sheet opens (omad-8c50i.65): true when it was held. A preview released
  // from the hold never waits again.
  function holdUndo(r, outcome, env, cardBefore) {
    if (r.released === true || outcome !== "ok" || !Model.undoNeedsHistory(env, history)) return false
    var afterId = lastRequestId + 1
    undoHeld = { "r": r, "outcome": outcome, "env": env, "cardBefore": cardBefore, "afterId": afterId }
    // Background: a read that fails is a line in the log, never a card.
    var asked = request({ "resource": "history", "template": "history", "label": Model.copy("activity.read.history"), "priority": "background" })
    if (!asked && undoHeld && undoHeld.r === r) releaseHeldUndo("refused")
    return true
  }

  // The held undo's sheet, from whatever History holds now (`historyOutcome`, how the
  // read ended).
  function releaseHeldUndo(historyOutcome) {
    var held = undoHeld
    if (!held) return
    undoHeld = null
    if (activityOf(held.r)) setActivity(Model.laneOf(held.r), null)
    held.r.released = true
    held.r.historyOutcome = historyOutcome
    applyPreview(held.r, held.outcome, held.env)
    previewUnseen(held.r, held.cardBefore)
    refreshBar()
  }

  // A newer preview answered, or the binary changed, while History was read: the held
  // undo opens no sheet, and whoever asked hears it was let go.
  function dropHeldUndo(why) {
    var held = undoHeld
    if (!held) return
    undoHeld = null
    if (activityOf(held.r)) setActivity(Model.laneOf(held.r), null)
    console.info("omaddons: an undo preview was dropped while History was read:", why)
    answerDone(held.r, false, "", "cancelled")
    refreshBar()
  }

  function apply(r, outcome, env, tail) {
    // A copy's export (1n2p.37): its answer goes to the clipboard, or says why not.
    if (r.purpose === "copy") {
      copiedList(r, outcome, env)
      return
    }
    var read = r.resource !== "status" && r.kind !== "mutation" && r.purpose !== "action"
    // A read the player stopped (the activity bar's Cancel, the only one that cancels):
    // no failure card, and the last check stands. Notes waiting for it say they stopped.
    if (outcome === "cancelled" && r.kind !== "mutation") {
      if (r.resource === "changelog") {
        changelog = { "selection": r.selection, "data": null, "failed": Model.copy("activity.cancelled", { "label": r.label }) }
      }
      if (r.resource === "addon_info") {
        addonInfo = { "selection": r.selection, "data": null, "failed": Model.copy("activity.cancelled", { "label": r.label }) }
      }
      if (r.resource === "addon_releases") {
        addonReleases = { "selection": r.selection, "data": null, "failed": Model.copy("activity.cancelled", { "label": r.label }) }
      }
      return
    }
    // Every check, answered or not: whether a source did not answer.
    if (r.resource === "check") lastCheck = Model.reduceCheck(env, outcome)
    // A read that failed before and answers now: its failure card goes.
    if (read && outcome === "ok" && lastError !== null && lastErrorResource === r.resource) {
      lastError = null
      lastErrorResource = ""
    }
    if (r.resource === "status") {
      applyStatus(r, outcome, env, tail)
    } else if (r.kind === "mutation" || r.purpose === "action") {
      var before = lastError
      applyAction(r, outcome, env, tail)
      if (lastError !== before) lastErrorResource = ""
    } else if (outcome !== "ok") {
      // The list an automatic update waited for did not answer: it waits for the next
      // background check (1n2p.36).
      if (r.resource === "list" && autoUpdateStage === "list" && r.id >= autoUpdateListAfter) autoUpdateStage = ""
      // A background read's failure stays out of the panel; the next status says how
      // the read went.
      if (r.priority === "background") console.warn("omaddons:", r.label + ":", outcome)
      else {
        lastError = env ? errorOf(env, r.label + ": " + outcome, r) : failureOf(r, outcome, tail)
        lastErrorResource = r.resource
        // A row waiting for its notes says they could not be read, never "Reading…".
        if (r.resource === "changelog") changelog = { "selection": r.selection, "data": null, "failed": lastError.message }
        if (r.resource === "addon_info") addonInfo = { "selection": r.selection, "data": null, "failed": lastError.message }
        if (r.resource === "addon_releases") addonReleases = { "selection": r.selection, "data": null, "failed": lastError.message }
        if (r.resource === "explain") explanation = { "selection": r.selection, "lines": null, "failed": lastError.message }
        // An error's page waiting for its raw details says so too (omad-xyip6.13).
        if (r.resource === "errors_raw") rawErrors = { "selection": r.selection, "data": null, "failed": lastError.message }
        // A backup's page waiting for its addons says they could not be read.
        if (r.resource === "backups_detail") backupsDetail = { "selection": r.selection, "data": null, "failed": lastError.message }
        // The settings sheet's omaddons section says so too.
        if (r.resource === "config") configFailed = lastError.message
      }
    } else if (r.resource === "list") {
      lists = Model.reduceList(env)
      listsAt = Date.now()
      warnSettingsUnknown()
      if (autoUpdateStage === "list" && r.id >= autoUpdateListAfter) autoUpdatePreview()
    } else if (r.resource === "errors") {
      errors = Model.reduceErrors(env)
      errorsAt = Date.now()
    } else if (r.resource === "errors_raw") {
      rawErrors = { "selection": r.selection, "data": Model.reduceErrors(env) }
    } else if (r.resource === "backups") {
      backups = Model.reduceBackups(env)
      backupsAt = Date.now()
    } else if (r.resource === "history") {
      history = Model.reduceHistory(env)
      historyAt = Date.now()
    } else if (r.resource === "backups_detail") {
      backupsDetail = { "selection": r.selection, "data": Model.reduceBackups(env) }
      warnDetailWithoutSettings(r.selection ? r.selection.target : "")
    } else if (r.resource === "config") {
      config = Model.reduceConfig(env)
      configFailed = config ? "" : Model.copy("settings.omaddons.failed")
    } else if (r.resource === "search") {
      var found = Model.reduceSearch(env)
      found.selection = r.selection
      search = found
    } else if (r.resource === "catalog") {
      var kept = {}
      for (var scope in catalogs) kept[scope] = catalogs[scope]
      kept[String(r.target || "")] = Model.reduceSearch(env)
      catalogs = kept
    } else if (r.resource === "changelog") {
      changelog = { "selection": r.selection, "data": env.data }
    } else if (r.resource === "addon_info") {
      addonInfo = { "selection": r.selection, "data": Model.reduceInfo(env), "failed": "" }
    } else if (r.resource === "addon_releases") {
      addonReleases = { "selection": r.selection, "data": Model.reduceInfo(env), "failed": "" }
    } else if (r.resource === "explain") {
      explanation = { "selection": r.selection, "lines": Model.explainLines(env, root.context, targets), "failed": "" }
    } else if (r.resource === "check") {
      // A background check asks for an automatic update (1n2p.36); the status after it
      // says whether there is one to make (afterStatus). A list read asked for the last
      // one has long answered. So does the player's check that took a queued background
      // one's place (`autoUpdate`, Model.enqueue; omad-8lss5).
      if (r.priority === "background" || r.autoUpdate === true) {
        autoUpdatePending = true
        if (autoUpdateStage === "list") autoUpdateStage = ""
      }
      refresh()
    }
  }

  function applyStatus(r, outcome, env, tail) {
    if (outcome === "ok" || outcome === "failed") {
      learn(r, env)
      var model = Model.reduceStatus(env)
      statusFailed = model.failed
      targets = model.targets
      summary = model.summary
      lastChange = model.lastChange
      widgetInfo = model.widget
      // A failed status keeps the token's state it last knew.
      if (model.github) github = model.github
      commands = model.commands
      statusWarnings = model.warnings
      machineIssues = model.issues
      journal = model.journal
      interrupted = Model.interruptedChange(model)
      phase = "ok"
      incompatibleText = ""
      unreachableText = ""
      // An answer: no card, no retry, another build no more.
      statusFailure = null
      incompatible = null
      retryStep = 0
      retryTimer.stop()
      lastRefreshMs = Date.now()
      // A failed status says why (a broken config.toml, a corrupt state file), never
      // "no clients found"; the next one that answers takes it away.
      if (outcome === "failed") {
        lastError = errorOf(env, Model.copy("failure.failed", { "label": r.label }), r)
        lastErrorResource = "status"
      } else if (lastErrorResource === "status") {
        lastError = null
        lastErrorResource = ""
      }
      // A repair's result offers its Undo (the bound Undo last) only once a status asked
      // after it finished names it as the last change: one already running read the
      // history before the repair committed. A fresh object, so the change signal fires.
      if (outcome === "ok" && lastResult && lastResult.repair === true && lastResult.statusSeen !== true
          && r.id > lastResult.statusAfter) {
        var seen = {}
        for (var key in lastResult) if (lastResult.hasOwnProperty(key)) seen[key] = lastResult[key]
        seen.statusSeen = true
        lastResult = seen
      }
      refreshBar()
      if (outcome === "ok" && r.template === "status_full") {
        lastFullScanAt = Date.now()
        lastFullScanFailedAt = 0
      }
      // The settings sheet's scan and binary check end here (omad-8c50i.54): an answer
      // came, so the binary starts; a failed status says why the scan did not work.
      binaryChecked(r.contextGeneration, "ok", "")
      scanEnded(r, outcome === "ok", outcome === "ok" ? "" : Model.changeFailedLine(lastError, "", Model.copy("settings.clients.rescan.failed")))
      if (outcome === "ok") statusApplied()
      // The first status that answers after an open, whichever asked it: a refresh may
      // have taken the open's place in the queue, or answered while it waited.
      if (openFollowUp) afterOpen(model.commands)
      // A cached status that asks for the scan gets it now, open or not (omad-8c50i.5):
      // a fresh install has no discovery cache, and the bar would say "No World of
      // Warcraft here yet" until the first open. After afterOpen, so an open's own scan
      // (queued there) is the one.
      if (outcome === "ok" && Model.scanAsked(r.template, model.commands, [localLane.request], queues,
          lastFullScanFailedAt, Date.now(), fullScanMaxAgeMs)) {
        request({ "resource": "status", "template": "status_full", "label": Model.copy("activity.read.scan"), "priority": "background" })
      }
      return
    }
    // A scan (`status -v`, discovery's) that ended with no answer while the panel shows a
    // good answer of this session keeps that answer and its views (omad-8c50i.31): the
    // failure line says which read did not finish, no retry runs, and no background scan
    // runs again for fullScanMaxAgeMs. A cached status that fails, or any failure with no
    // answer behind it, is the card below.
    if (r.template === "status_full" && phase === "ok" && lastRefreshMs > 0) {
      lastFullScanFailedAt = Date.now()
      lastError = failureOf(r, outcome, tail)
      lastErrorResource = "status"
      scanEnded(r, false, lastError.message)
      return
    }
    // malformed, oversized, timeout, cancelled or stuck: no answer to show. The card says
    // which (Model.phaseCard) and the status read is asked again by itself; the bar keeps
    // the last answer until it goes stale (Model.barState).
    phase = "unreachable"
    // What went wrong, for the shell's log and a bug report: the CLI's own stderr when it
    // gave one, else the words of the outcome (omad-8c50i.23).
    unreachableText = outcome === "malformed" && tail.length ? tail.join("\n") : Model.failureWords(r.label, outcome)
    statusFailure = failureFacts(r, outcome, tail)
    scheduleRetry()
    refreshBar()
    // The sheet's binary check and scan say what the card says (omad-8c50i.54).
    binaryChecked(r.contextGeneration, "unreachable", phaseCard ? String(phaseCard.title || "") : "")
    scanEnded(r, false, phaseCard ? String(phaseCard.title || "") : Model.failureWords(r.label, outcome))
  }

  function applyAction(r, outcome, env, tail) {
    // An automatic update's preview and apply have their own rules (1n2p.36): never a
    // sheet, never the player's confirmation touched.
    if (r.purpose === "preview" && r.spec && r.spec.auto === true) {
      autoUpdatePreviewed(r, outcome, env)
      return
    }
    if (r.purpose === "planned" && r.spec && r.spec.auto === true) {
      autoUpdateApplied(r, outcome, env, tail)
      return
    }
    if (r.purpose === "preview") {
      // A newer preview's answer lets go of an undo still waiting for History.
      if (undoHeld && undoHeld.r !== r) dropHeldUndo("newer_preview")
      var cardBefore = lastError
      if (holdUndo(r, outcome, env, cardBefore)) return
      applyPreview(r, outcome, env)
      previewUnseen(r, cardBefore)
      return
    }
    if (r.priority === "background" && outcome === "ok") {
      // Silent (M3-D11): a background change shows nothing unless it fails.
      changed()
      answerDone(r, true, "", "ok")
      return
    }
    // A change previewed again (its plan or its token went stale) has not ended: its
    // answer waits for the new preview's end (omad-8c50i.54).
    var carriedOn = false
    if (outcome === "ok" || outcome === "failed") {
      var commandsOf = []
      if (env && Array.isArray(env.commands)) {
        for (var i = 0; i < env.commands.length; i++) {
          var c = env.commands[i]
          var verdict = Array.isArray(c.argv) ? Model.classifyCliArgv(c.argv) : null
          commandsOf.push({ "action": String(c.action || ""), "command": String(c.command || ""),
            "argv": verdict && verdict.ok ? c.argv.slice() : null, "runnable": verdict !== null && verdict.ok })
        }
      }
      var repair = Model.doctorResult(env)
      if (repair) {
        // A repair's report is an answer whatever its exit (1, 2 and 3 are findings left,
        // a partial repair and a rolled-back one, M4-D34): its line says what happened, and
        // only its error (a refusal, the lock, a changed subject) is the failure card.
        // `statusAfter`: the last request asked before it, for its Undo (applyStatus).
        lastResult = { "ok": repair.exitCode === 0, "line": Model.resultLine(env, root.context, targets),
          "partial": repair.state === "DONE_PARTIAL", "commands": commandsOf, "fixes": [],
          "repair": repair.repaired, "statusSeen": false, "statusAfter": lastRequestId }
        lastError = repair.error ? errorOf(env, Model.copy("failure.failed", { "label": r.label }), r) : null
      } else {
        // A plan's apply reads as the command it ran ("Updated 1 addon").
        var view = r.purpose === "planned" ? (Model.applyResult(env) || env) : env
        // `placed`: what an install put in place, by the names the CLI recorded (askPin).
        lastResult = { "ok": outcome === "ok", "line": Model.resultLine(view, root.context, targets, Model.askedOf(r), root.history), "partial": !!env && env.partial === true,
          "commands": commandsOf, "fixes": Model.itemFixes(view, targets), "placed": Model.placedOf(view) }
        lastError = outcome === "ok" ? null : errorOf(env, Model.copy("failure.failed", { "label": r.label }), r)
        // A client added by its folder (1n2p.32): the clients read with their scan, which
        // also puts the new client into the discovery cache the cached reads start from.
        if (r.template === "targets_add" && outcome === "ok") rescan()
        // A setting the settings sheet changed (1n2p.31): omaddons' settings read again,
        // whatever came of it, so the sheet shows what config.toml holds.
        if (String(r.template).indexOf("config_") === 0) readConfig()
        // A plan gone stale or gone, or a client's part gone stale: the action is previewed
        // again (first in line), never applied again (M4-D28).
        if (r.purpose === "planned" && r.spec && Model.needsPreviewAgain(env)) {
          previewOf(r.spec, Model.staleText(env, targets), true)
          carriedOn = true
        }
      }
      var stale = outcome === "failed" && env.error && env.error.code === "plan_stale"
      // A preview gone stale is previewed again, never rerun with the same token; first
      // in line, as the preview after a refused plan is.
      if (stale && r.purpose === "confirmed" && r.spec) {
        previewOf(r.spec, Model.staleText(env, targets), false, true)
        carriedOn = true
      }
      if (stale && r.purpose === "bind") {
        lastError = { "message": Model.boundStaleText(r.template, env), "code": "plan_stale", "fixes": [], "fixText": "" }
      }
    } else {
      // No envelope (a timeout, an unreadable answer, a child let go): the failure in
      // words, its output only in Copy details.
      lastError = failureOf(r, outcome, tail)
      lastResult = { "ok": false, "line": lastError.message, "partial": false, "commands": [] }
    }
    // One client's apply of an install on several (omad-3rre): the next, or the end and
    // its result. Only the end speaks. A plan of another install (one client's, previewed
    // again by itself) is its own result.
    if (r.purpose === "planned" && r.spec && r.spec.each === true && eachOutcome && eachOutcome.id === r.spec.eachId) appliedEach(r, outcome, env)
    var chaining = eachOutcome !== null
    // A change asked in the panel that finished after every panel closed: its result
    // line as a toast; a click opens the panel.
    if (!chaining && r.kind === "mutation" && r.priority !== "background" && !panelOpen && canAct) {
      Quickshell.execDetached(Model.resultToastArgv(lastResult.line, lastResult.ok, Model.PLUGIN_ID))
    }
    changed()
    // `d` across clients: the next dismissal, after this one succeeded.
    if (r.template === "dismiss_errors") {
      var rest = pendingDismissals
      pendingDismissals = []
      if (outcome === "ok" && rest.length > 0) {
        pendingDismissals = rest.slice(1)
        dismissOne(rest[0])
      }
    }
    // Last, whoever asked hears how it ended (omad-8c50i.54): the toast's line when it
    // worked, the failure's words when it did not.
    if (!carriedOn) {
      var worked = !!lastResult && lastResult.ok === true
      answerDone(r, worked, worked ? lastResult.line : (lastError ? Model.changeFailedLine(lastError, r.label) : (lastResult ? lastResult.line : "")),
        worked ? "ok" : "failed")
    }
  }

  // An answer in another contract than this panel reads (omad-widget-plugin-3bcbh.4):
  // the views keep the last numbers, the bar turns broken; clear the confirmation; drop
  // every queued mutation; refuse new ones until a compatible status. The card shows the
  // command that upgrades omaddons or updates the panel, for the player to run; the
  // widget never replaces itself.
  function enterIncompatible(env) {
    phase = "incompatible"
    incompatibleText = Model.incompatibleText(env, contractMin)
    incompatible = Model.incompatibleOf(env, contractMin)
    // Every change let go here is answered, so no row waits on it (omad-8c50i.54).
    dropConfirm("failed", incompatibleText)
    pendingDismissals = []
    eachInstall = null
    pendingInstalls = []
    eachOutcome = null
    var dropped = queues.mutation
    queues = { "mutation": [], "local": queues.local.slice(), "network": queues.network.slice() }
    for (var i = 0; i < dropped.length; i++) answerDone(dropped[i], false, incompatibleText, "failed")
    // An automatic update's queued step went with them (1n2p.36).
    autoUpdateStage = ""
    queuedAction = ""
    queuedText = Model.queuedText(queues)
    refreshBar()
  }

  // ------------------------------------------------------------- desktop triggers (F8)

  // Each of these only adds requests to the scheduler above, and every one waits for a
  // compatible answer (M3-D42).

  // Hyprland's window events ring like the doorbell (M3-D13): a client starting or
  // exiting shows within a second. Only a window that may be WoW's rings
  // (Model.windowEventAction, 1n2p.38): a terminal or a stream overlay opening runs no
  // `status`. A Wine game outlives its window, so a close while a client ran is followed
  // by refreshes at each of followUpDelaysMs.
  function windowEvent(name, data) {
    var verdict = Model.windowEventAction(name, data, wowWindows, anyRunning)
    if (!verdict) return
    if (verdict.remember) wowWindows = wowWindows.concat([verdict.remember]).slice(-Model.WINDOW_MEMORY)
    if (verdict.forget) wowWindows = wowWindows.filter(function(a) { return a !== verdict.forget })
    if (!verdict.refresh) return
    windowDebounce.restart()
    if (verdict.followUp) {
      followUpStep = 0
      followUpTimer.interval = followUpDelaysMs[0]
      followUpTimer.restart()
    }
  }

  function followUp() {
    refresh()
    followUpStep++
    if (followUpStep < followUpDelaysMs.length) {
      followUpTimer.interval = followUpDelaysMs[followUpStep] - followUpDelaysMs[followUpStep - 1]
      followUpTimer.restart()
    }
  }

  // After each compatible status: for a client that stopped, its post-session settings
  // checkpoint and then its Lua errors (M3-D31); at the first status, a checkpoint for
  // every stopped client (the CLI skips an unchanged one); errors read again where
  // stale or unchecked (M3-D20); a due update check; and the toasts, never on the first
  // status (M3-D14). A new binary starts over, as the service's start does.
  function afterStatus() {
    if (phase !== "ok") return
    var first = !observed || observed.generation !== contextGeneration
    var stopped = first ? [] : Model.stoppedTargets(observed.targets, targets)
    var checkpoints = first ? Model.stoppedNow(targets) : stopped
    // A change cut off (Model.interruptedChange): `backup create` recovers it before it
    // copies anything, and the widget never finishes a change without the player
    // (1n2p.34). The checkpoints wait until a status reports it settled.
    var due = heldCheckpoints.slice()
    for (var c = 0; c < checkpoints.length; c++) if (due.indexOf(checkpoints[c]) === -1) due.push(checkpoints[c])
    heldCheckpoints = interrupted ? due : []
    if (!interrupted) {
      for (var i = 0; i < due.length; i++) {
        run("backup_auto", { "target": due[i] }, Model.copy(first ? "activity.label.checkpoint.start" : "activity.label.checkpoint.played"))
      }
    }
    var reads = stopped.slice()
    var stale = Model.errorsToRefresh(targets)
    for (var j = 0; j < stale.length; j++) if (reads.indexOf(stale[j]) === -1) reads.push(stale[j])
    for (var k = 0; k < reads.length; k++) readErrorsOf(reads[k])
    var updatesNow = summary ? summary.updates.available : 0
    var errorsNow = summary && summary.errors ? summary.errors["new"] : 0
    var before = first ? { "updates": 0, "errorsNew": 0 } : observed
    // Toasts are argv (M3-D14), and the errors in them are only names, counts and clients
    // (M3-D21). Nothing speaks while a game may run: what rose waits for one digest after
    // the session, unless notifyWhilePlaying (1n2p.33).
    var plan = Model.toastPlan(toastState, { "first": first, "before": before, "errorsNew": errorsNow, "updates": updatesNow,
      "playing": Model.playing(targets), "notifyErrors": switchOn("notifyErrors"), "notifyUpdates": switchOn("notifyUpdates"),
      "whilePlaying": switchOn("notifyWhilePlaying"), "nowMs": Date.now() })
    toastState = plan.state
    if (canAct && plan.toast === "errors") {
      Quickshell.execDetached(Model.errorToastArgv(Model.errorFacts(targets), Model.PLUGIN_ID))
    }
    if (canAct && plan.toast === "updates") {
      Quickshell.execDetached(Model.updateToastArgv(Model.updateFacts(targets, summary), Model.PLUGIN_ID))
    }
    if (canAct && plan.toast === "digest") {
      Quickshell.execDetached(Model.digestToastArgv(Model.errorFacts(targets), Model.updateFacts(targets, summary), plan.kinds, Model.PLUGIN_ID))
    }
    observed = { "generation": contextGeneration, "targets": targets, "updates": updatesNow, "errorsNew": errorsNow }
    autoCheck()
    autoUpdate()
  }

  // One client's Lua errors, in the background, queued once per client. The read rings
  // the doorbell when it changes what `status` reports.
  function readErrorsOf(target) {
    request({ "resource": "errors_target", "template": "errors_target", "target": target, "slots": { "target": target },
      "priority": "background", "label": Model.copy("activity.read.errors") })
  }

  // An update check when `status` says one is due (M3-D12), at most once per
  // autoCheckIntervalMs; Check now runs regardless.
  function autoCheck() {
    if (phase !== "ok") return
    var now = Date.now()
    if (!Model.autoCheckDue(switchOn("autoCheck"), summary, lastAutoCheckMs, now, autoCheckIntervalMs)) return
    lastAutoCheckMs = now
    request({ "resource": "check", "template": "check", "lane": "network", "priority": "background", "label": Model.copy("activity.check") })
  }

  function switchOn(key) {
    return Model.setting(root.settings, key) === Model.SWITCH_ON
  }

  // ---- automatic updates (1n2p.36): the one place the widget changes addons with no
  // key pressed, and only as `U` would, through the same preview and plan.

  // After each compatible status: the update a background check asked for, once
  // Model.autoUpdateDue allows it (no client running, nothing else underway). `list`
  // first, so the preview is compared with the rows the Updates view would show.
  function autoUpdate() {
    var due = Model.autoUpdateDue({ "pending": autoUpdatePending, "settings": root.settings, "held": autoUpdateHeld,
      "stage": autoUpdateStage, "canAct": canAct, "playing": Model.playing(targets), "interrupted": !!interrupted,
      "busy": mutationLane.busy || queues.mutation.length > 0 || confirm !== null,
      // RG-63: what `update --auto` is expected to take now, and what waits to settle,
      // which keeps the request for a later status.
      "ready": summary && summary.updates ? summary.updates.autoReady : 0,
      "waiting": Model.updatesWaiting(targets) })
    if (due.drop) autoUpdatePending = false
    if (!due.run) return
    autoUpdateStage = "list"
    autoUpdateListAfter = lastRequestId + 1
    request({ "resource": "list", "template": "list", "label": Model.copy("activity.read.list"), "priority": "background" })
  }

  // The list answered: `update --auto`'s preview over every client (RG-63), as a `match`
  // of the update rows that have settled; a plan that takes nothing ends quietly, and the
  // next background check asks again. A game started or a sheet opened meanwhile puts it
  // back for a later status.
  function autoUpdatePreview() {
    if (!canAct || Model.playing(targets) || !!interrupted || confirm !== null) {
      autoUpdateStage = ""
      autoUpdatePending = true
      return
    }
    var wanted = Model.updateRequest("", Model.updateRows(lists, "", targets), targets, true)
    autoUpdateStage = "preview"
    previewOf({ "template": wanted.template, "slots": wanted.slots, "label": Model.copy("auto_update.label"),
      "priority": "background", "mode": "match", "shown": wanted.shown, "auto": true }, "", false)
  }

  // The preview's answer (Model.autoUpdatePreviewAct): its plan applied only when the
  // panel itself would apply it with no sheet; anything that needs the player is left
  // for them, with the Updates badge as before.
  function autoUpdatePreviewed(r, outcome, env) {
    var path = Model.templateShape(r.template, templates).path
    var decision = Model.previewDecision({ "mode": "match", "shown": r.shown, "again": r.again === true, "path": path,
      "context": root.context, "targets": targets }, env)
    var act = Model.autoUpdatePreviewAct(outcome, env, decision)
    if (act === "run") {
      // The preview may have asked the sources and taken minutes. What autoUpdate()
      // asked before it is asked again before anything changes: a client that started,
      // a sheet or a change of the player's own, or the panel gone puts the update back
      // for a later status; the setting turned off drops it (omad-xyip6.12).
      var still = Model.autoUpdateDue({ "pending": true, "settings": root.settings, "held": autoUpdateHeld, "stage": "",
        "canAct": canAct, "playing": Model.playing(targets), "interrupted": !!interrupted,
        "busy": queues.mutation.length > 0 || confirm !== null, "ready": 1, "waiting": 0 })
      if (!still.run) {
        autoUpdateStage = ""
        autoUpdatePending = !still.drop
        return
      }
      autoUpdateStage = "plan"
      runPlan(decision.plan, r.spec, r.contextGeneration)
      return
    }
    autoUpdateStage = ""
    if (act === "stop") stopAutoUpdate(env ? errorOf(env, Model.copy("failure.failed", { "label": r.label }), r) : null)
  }

  // The apply's answer (Model.autoUpdateApplyAct): a notification says what changed,
  // whose click opens History with its Undo; a failure is said on the panel's card and
  // once in a notification, and turns automatic updates off.
  function autoUpdateApplied(r, outcome, env, tail) {
    autoUpdateStage = ""
    var act = Model.autoUpdateApplyAct(outcome, env)
    if (act === "done" && canAct) Quickshell.execDetached(Model.autoUpdateToastArgv(Model.autoUpdateFacts(env, targets), Model.PLUGIN_ID))
    if (act === "stop") stopAutoUpdate(env ? errorOf(env, Model.copy("failure.failed", { "label": r.label }), r) : failureOf(r, outcome, tail))
    changed()
  }

  // A failure: the setting turned Off (saved by the bar) and held off in this service
  // until the player turns it on again; the panel's card says what failed.
  function stopAutoUpdate(error) {
    autoUpdatePending = false
    autoUpdateHeld = true
    autoUpdateStopped = true
    if (error) {
      lastError = error
      lastResult = { "ok": false, "line": error.message, "partial": false, "commands": [] }
    }
    settingRequested("autoUpdate", Model.SWITCH_OFF)
    if (canAct) Quickshell.execDetached(Model.autoUpdateStoppedToastArgv(Model.updateFacts(targets, summary), Model.PLUGIN_ID))
  }

  // ------------------------------------------------------------- cards and show

  // The cards the panel shows now, by kind, for IPC's state() (1n2p.34): the phase
  // card's (Model.phaseCard), which stands alone; else "interrupted" for an interrupted
  // change, and the failure card's ("stuck" for a lane let go, else "failure").
  function cardKinds() {
    if (phaseCard) return [phaseCard.kind]
    var kinds = []
    if (interrupted && phase === "ok") kinds.push("interrupted")
    if (lastError) kinds.push(lastError.code === "stuck" ? "stuck" : "failure")
    return kinds
  }

  // Opens the panel on the focused monitor at `view`; `summon` opens, never toggles.
  // The payload is dropped for bar widgets (F0), so the view waits here.
  function show(view) {
    requestedView = String(view || "")
    var host = root.shell
    if (host && typeof host.summon === "function" && host.summon(Model.PLUGIN_ID, "") === true) return "ok"
    Quickshell.execDetached(["omarchy-shell", "shell", "summon", Model.PLUGIN_ID, "{}"])
    return "ok"
  }

  function laneState(lane, name) {
    return { "running": lane.request ? lane.request.resource : null, "queued": queues[name].length }
  }

  function stateJson() {
    return JSON.stringify({
      "phase": phase,
      "bar": bar,
      "summary": summary,
      "action": action,
      // What the activity bar says now (1n2p.18): `{kind, text, fraction, elapsed,
      // stalled, cancellable}`, null when nothing the player waits on runs.
      "activity": Model.activityView(activity, targets, Date.now()),
      "lastResult": lastResult ? { "ok": lastResult.ok, "line": lastResult.line } : null,
      "panelOpen": panelOpen,
      // The open panel's scope, view, page depth, open sheet and zoom (design doc §2.1).
      "panel": panelOpen ? panelState : null,
      // The binary, its version and contract as its last status gave them ("" before
      // one), and this panel's version and the contract it needs at least.
      "binary": root.binary,
      "toolVersion": toolVersion,
      "contractVersion": contractVersion,
      "widgetVersion": widgetVersion,
      "contractMin": contractMin,
      "contextGeneration": contextGeneration,
      // The HOME and XDG directories it runs omaddons in (null without HOME), which
      // `omaddons omarchy status` compares with its own (omad-widget-plugin-3bcbh.10).
      "session": root.context,
      "lanes": { "mutation": laneState(mutationLane, "mutation"), "local": laneState(localLane, "local"), "network": laneState(networkLane, "network") },
      "lastRefreshMs": lastRefreshMs,
      // The cards shown now, by kind (cardKinds), for the checkpoint scripts.
      "cards": cardKinds(),
      // The open confirmation and the last plan preview's decision (M4-D28): the plan
      // sheet's title, and the whole sheet as text, a line each.
      "confirm": confirm ? { "heading": confirm.heading || "", "planId": pendingConfirm && pendingConfirm.plan ? pendingConfirm.plan.planId : null,
        "title": confirm.sheet ? String(confirm.sheet.title || "") : "", "text": Model.dialogText(confirm.sheet) } : null,
      "lastPreview": lastPreview
    })
  }

  // ------------------------------------------------------------- freshness (M3-D4)

  // The watcher on the directory the last answer named; none before one names it.
  function startBell() {
    bellRetry.stop()
    if (bellDir === "") return
    bellStarted = false
    bellProc.running = true
  }

  // An answer named another doorbell directory: the watcher moves there at once. One
  // running is stopped first (SIGTERM, as a lane stops its child) and starts again on
  // the new directory once it ended.
  function moveBell() {
    bellRetry.stop()
    if (bellProc.running) {
      bellMoving = true
      bellProc.signal(15)
    } else startBell()
  }

  // A status answer (`r.argv` is what ran) gives omaddons' version and contract, and
  // names the path to run omaddons by and the doorbell's directory
  // (omad-widget-plugin-3bcbh.3): Model.resolutionAfterAnswer and Model.doorbellDirOf say
  // what the widget takes from it.
  function learn(r, env) {
    toolVersion = String(env.tool_version)
    contractVersion = String(env.schema_version)
    resolution = Model.resolutionAfterAnswer(resolution, env, Model.listOf(r.argv)[0])
    var dir = Model.doorbellDirOf(env)
    if (dir !== "" && dir !== bellDir) {
      bellDir = dir
      moveBell()
    }
  }

  // A plain desktop helper, in the session's environment like every child. A new
  // `command` takes effect at its next start.
  Process {
    id: bellProc
    command: ["inotifywait", "-m", "-q", "-e", "moved_to", "--format", "%f", root.bellDir]
    stdout: SplitParser {
      onRead: function(name) { if (name === "doorbell.json") bellDebounce.restart() }
    }
    onStarted: root.bellStarted = true
    onExited: function(exitCode, exitStatus) {
      // One stopped to move starts again once it stopped running.
      if (root.bellMoving) return
      // inotifywait exits 1 at once on a missing directory.
      bellRetry.interval = exitCode === 1 ? root.bellMissingRetryMs : root.bellRetryMs
      bellRetry.restart()
    }
    onRunningChanged: if (!running) {
      if (root.bellMoving) {
        root.bellMoving = false
        Qt.callLater(root.startBell)
      } else if (!root.bellStarted) {
        bellRetry.interval = root.bellMissingRetryMs
        bellRetry.restart()
      }
    }
  }

  Timer {
    id: bellDebounce
    interval: root.bellDebounceMs
    onTriggered: root.changed()
  }

  Timer {
    id: bellRetry
    onTriggered: root.startBell()
  }

  // The safety net behind the doorbell, and the only freshness when it cannot run.
  // While a client runs, at most runningPollMs, so its exit is never missed for long.
  Timer {
    id: pollTimer
    repeat: true
    running: true
    interval: {
      var base = root.panelOpen ? root.panelPollMs : Model.intSetting(root.settings, "refreshIntervalSec", 300, 30, 3600) * 1000
      return root.anyRunning ? Math.min(base, root.runningPollMs) : base
    }
    onTriggered: root.refresh()
  }

  // The retry after a missing or silent binary (scheduleRetry).
  Timer {
    id: retryTimer
    onTriggered: root.refresh()
  }

  // The bar's clock: an answer goes stale, and the tooltip's ages move, with nothing
  // else changing (Model.barState).
  Timer {
    id: barTimer
    repeat: true
    running: true
    interval: Model.BAR_TICK_MS
    onTriggered: root.refreshBar()
  }

  // Window events, filtered to the windows that may be WoW's (windowEvent): a Proton
  // game window's class names its launcher, not the game (M3-D13), so the filter is wide.
  Connections {
    target: Hyprland
    function onRawEvent(event) {
      root.windowEvent(String(event && event.name ? event.name : ""), String(event && event.data ? event.data : ""))
    }
  }

  Timer {
    id: windowDebounce
    interval: root.windowDebounceMs
    onTriggered: root.refresh()
  }

  Timer {
    id: followUpTimer
    onTriggered: root.followUp()
  }

  Timer {
    id: autoCheckTimer
    repeat: true
    running: true
    interval: root.autoCheckIntervalMs
    onTriggered: root.autoCheck()
  }

  // The last result leaves the corner toast after resultHoldMs (armResultHold).
  Timer {
    id: resultTimer
    interval: root.resultHoldMs
    onTriggered: root.resultShown = false
  }

  // The rows a change changed read as usual again after rowDoneMs.
  Timer {
    id: doneTimer
    interval: root.rowDoneMs
    onTriggered: root.doneRows = ({})
  }

  // One copy (copyCommand): its own wl-copy, given the text on its standard input once
  // it started, then that input closed, so it reads the text to its end (never an
  // argument: arguments are readable from /proc). Decided on `exited` alone: wl-copy
  // forks a child that serves the clipboard and may keep the output open, so the end of
  // a stream proves nothing; a missing binary never starts and never exits, it only
  // stops running (F0). The copier answers once, then goes.
  Component {
    id: copyComponent

    Item {
      id: copier

      property string text: ""
      property var done: null
      property bool started: false
      property bool settled: false

      function start() {
        deadline.restart()
        child.running = true
      }

      function settle(ok) {
        if (settled) return
        settled = true
        deadline.stop()
        var callback = done
        done = null
        // The view that asked may have gone (a page closed) before wl-copy answered.
        if (callback) {
          try {
            callback(ok)
          } catch (e) {
            console.warn("omaddons: a copy's answer reached no view:", e)
          }
        }
        copier.destroy()
      }

      // No exit in time: the child is stopped (SIGTERM, F0) and the copy did not happen.
      // Only here: after `exited` the child is gone, and nothing is signalled.
      Timer {
        id: deadline
        interval: root.copyDeadlineMs
        onTriggered: {
          if (child.running) child.running = false
          copier.settle(false)
        }
      }

      Process {
        id: child
        command: Model.copyArgv(copier.text)
        stdinEnabled: true
        onStarted: {
          copier.started = true
          child.write(copier.text)
          child.stdinEnabled = false
        }
        onExited: function(exitCode, exitStatus) { copier.settle(exitCode === 0 && exitStatus === 0) }
        onRunningChanged: if (!running && !copier.started) copier.settle(false)
      }
    }
  }

  // One launch of the player's editor (openInEditor): Omarchy's launcher through its
  // builder, given no input. Decided on `started` alone: a missing launcher never starts,
  // it only stops running (F0); one that started is opening the editor whatever its exit,
  // since it execs the editor, or a terminal for one, which may outlive the panel. So the
  // answer never waits for its exit, and a child that started is never stopped: the
  // launcher goes once that child ends on its own.
  Component {
    id: editorComponent

    Item {
      id: editorLauncher

      property string path: ""
      property var done: null
      property bool started: false
      property bool settled: false

      function start() {
        deadline.restart()
        child.running = true
      }

      function settle(ok) {
        if (settled) return
        settled = true
        deadline.stop()
        // Said in the shell's log, so "Open config.toml does nothing" can be told from an
        // editor that started and failed on its own (omad-8c50i.45).
        if (!ok) console.warn("omaddons: the editor launcher didn't start:", Model.configEditorArgv(path)[0], path)
        var callback = done
        done = null
        // The sheet that asked may have closed before the launcher started.
        if (callback) {
          try {
            callback(ok)
          } catch (e) {
            console.warn("omaddons: an editor launch's answer reached no view:", e)
          }
        }
        finish()
      }

      // Goes once it answered and its child is not running; stopping a child that
      // started would stop the editor it became.
      function finish() {
        if (settled && !child.running) editorLauncher.destroy()
      }

      // No start in time: the child is stopped, and nothing opened.
      Timer {
        id: deadline
        interval: root.copyDeadlineMs
        onTriggered: {
          if (editorLauncher.started) return
          if (child.running) child.running = false
          editorLauncher.settle(false)
        }
      }

      Process {
        id: child
        command: Model.configEditorArgv(editorLauncher.path)
        onStarted: {
          editorLauncher.started = true
          editorLauncher.settle(true)
        }
        onRunningChanged: {
          if (running) return
          if (editorLauncher.started) editorLauncher.finish()
          else editorLauncher.settle(false)
        }
      }
    }
  }

  // One read of the clipboard (pasteAddonList): wl-paste through its builder, in a
  // process of its own on no lane, decided once it exited 0 and its output ended (in
  // either order, F0). A missing wl-paste never starts, any other exit means no text was
  // there, and a read past pasteDeadlineMs is stopped: each is "could not read". The
  // reader answers once, then goes. Its text is checked by the caller, never run.
  Component {
    id: pasteComponent

    Item {
      id: reader

      property var done: null
      property bool started: false
      property bool exited: false
      property bool ended: false
      property int code: -1
      property bool settled: false

      function start() {
        deadline.restart()
        child.running = true
      }

      function settle(ok) {
        if (settled) return
        settled = true
        deadline.stop()
        var callback = done
        done = null
        var text = ok && typeof collector.text === "string" ? collector.text : ""
        if (callback) {
          try {
            callback(ok, text)
          } catch (e) {
            console.warn("omaddons: a paste's answer reached no view:", e)
          }
        }
        reader.destroy()
      }

      function check() {
        if (exited && code !== 0) settle(false)
        else if (exited && ended) settle(true)
      }

      // No answer in time: the child is stopped (SIGTERM, F0) and nothing is pasted.
      Timer {
        id: deadline
        interval: root.pasteDeadlineMs
        onTriggered: {
          if (child.running) child.running = false
          reader.settle(false)
        }
      }

      Process {
        id: child
        command: Model.pasteArgv()
        stdout: StdioCollector {
          id: collector
          onStreamFinished: {
            reader.ended = true
            reader.check()
          }
        }
        onStarted: reader.started = true
        onExited: function(exitCode, exitStatus) {
          reader.exited = true
          reader.code = exitStatus === 0 ? exitCode : -1
          reader.check()
        }
        onRunningChanged: if (!running && !reader.started) reader.settle(false)
      }
    }
  }

  // One folder chooser (pickFolder, omad-8c50i.70): omarchy-file-select through its
  // builder, given no input, decided once it exited and its output ended (in either
  // order, F0). Exit 0 is the folder it printed (Model.pickedFolder: its first line); 1
  // is no folder, the player's decision; any other exit, output past a path's cap, no
  // start within copyDeadlineMs (a missing tool never starts) and no answer within
  // pickDeadlineMs are its fault, said in the shell's log. The path picked is never
  // logged: it reaches omaddons as the `targets add` argv, which its change records.
  Component {
    id: pickerComponent

    Item {
      id: picker

      property var done: null
      property bool started: false
      property bool exited: false
      property bool ended: false
      property int code: -1
      property bool settled: false

      function start() {
        startDeadline.restart()
        answerDeadline.restart()
        child.running = true
      }

      function settle(path, how) {
        if (settled) return
        settled = true
        startDeadline.stop()
        answerDeadline.stop()
        var callback = done
        done = null
        if (callback) callback(path, how)
        finish()
      }

      // Goes once it answered and its child is not running.
      function finish() {
        if (settled && !child.running) picker.destroy()
      }

      // Each failure is said in the shell's log, so "Browse does nothing" in a report can
      // be told from a player who closed the window, which says nothing.
      function check() {
        if (!exited || settled) return
        if (code === 1) {
          settle("", "none")
        } else if (code !== 0) {
          console.warn("omaddons: the folder chooser failed: exit", code)
          settle("", "failed")
        } else if (ended) {
          var path = Model.pickedFolder(typeof collector.text === "string" ? collector.text : "")
          if (path === null) console.warn("omaddons: the folder chooser failed: its answer is longer than a path")
          if (path === null) settle("", "failed")
          else settle(path, path === "" ? "none" : "")
        }
      }

      function neverStarted() {
        if (settled) return
        console.warn("omaddons: the folder chooser failed: didn't start")
        settle("", "failed")
      }

      // No start in time: the child is stopped, and no window opened.
      Timer {
        id: startDeadline
        interval: root.copyDeadlineMs
        onTriggered: {
          if (picker.started) return
          if (child.running) child.running = false
          picker.neverStarted()
        }
      }

      // No answer in time, past the chooser's own timeout: it is stopped (SIGTERM, F0).
      Timer {
        id: answerDeadline
        interval: root.pickDeadlineMs
        onTriggered: {
          if (child.running) child.running = false
          if (!picker.settled) console.warn("omaddons: the folder chooser failed: no answer")
          picker.settle("", "failed")
        }
      }

      Process {
        id: child
        command: Model.folderPickArgv()
        stdout: StdioCollector {
          id: collector
          onStreamFinished: {
            picker.ended = true
            picker.check()
          }
        }
        onStarted: {
          picker.started = true
          startDeadline.stop()
        }
        onExited: function(exitCode, exitStatus) {
          picker.exited = true
          picker.code = exitStatus === 0 ? exitCode : -1
          picker.check()
        }
        onRunningChanged: {
          if (running) return
          if (!picker.started) picker.neverStarted()
          else picker.finish()
        }
      }
    }
  }

  IpcHandler {
    id: ipc
    target: Model.PLUGIN_ID

    function state(): string { return root.stateJson() }
    function refresh(): string { root.refresh(); return "ok" }
    function check(): string { root.check(); return "ok" }
    function show(view: string): string { return root.show(view) }
  }

  // ------------------------------------------------------------- the runner

  // One lane runs one request at a time: a fresh Process per request, completion on
  // `exited` and the end of stdout (in either order, F0) with `running` false, a
  // deadline for reads (from the start, or of inactivity for network reads), and
  // SIGTERM then SIGKILL, the lane held until the child really exits. A request built
  // with standard input (a pasted list, 1n2p.37) gets it written once the child starts,
  // then closed, so `sync -` reads it to its end; every other child gets none.
  component Lane: Item {
    id: lane

    // The service: `laneFinished` and `laneProgress` are called on it directly.
    property var sink: null
    property int deadlineMs: 0
    property bool inactivity: false
    // The running request's deadline: its own `deadlineMs` when it sets one (a match
    // preview), else the lane's.
    property int runDeadlineMs: 0
    property bool runInactivity: false
    property int killGraceMs: 5000
    property int streamGraceMs: 2000
    property var request: null
    readonly property bool busy: request !== null
    property var proc: null
    property bool started: false
    property bool exitedSeen: false
    property bool streamSeen: false
    property bool streamGraceOver: false
    property int exitCode: -1
    property bool timedOut: false
    property bool cancelled: false
    property var tail: []
    // The running request's standard input (buildArgv's `stdin`), or null for none.
    property var input: null

    function run(r, argv, stdin) {
      started = false
      exitedSeen = false
      streamSeen = false
      streamGraceOver = false
      exitCode = -1
      timedOut = false
      cancelled = false
      tail = []
      request = r
      var own = typeof r.deadlineMs === "number" && r.deadlineMs >= 0
      runDeadlineMs = own ? r.deadlineMs : deadlineMs
      runInactivity = own ? r.inactivity === true : inactivity
      input = typeof stdin === "string" ? stdin : null
      proc = processComponent.createObject(lane, { "stdinEnabled": input !== null, "command": argv })
      if (runDeadlineMs > 0) deadline.restart()
      proc.running = true
    }

    // The child started: its standard input written whole, then closed (its end of file).
    function feed(child) {
      if (input === null) return
      child.write(input)
      child.stdinEnabled = false
    }

    function cancel() {
      if (!proc || cancelled) return
      cancelled = true
      terminate()
    }

    // SIGTERM to the pid (what `running = false` sends, F0), then SIGKILL after the
    // grace period; never the group, which is the shell's. The grace starts before the
    // signal: a child that ends at once finishes the request, which stops it, and a
    // timer started after that would kill the lane's next child.
    function terminate() {
      if (!proc) return
      killTimer.restart()
      proc.signal(15)
    }

    function line(text) {
      var shown = String(text).slice(0, 512)
      var next = tail.concat([shown])
      if (next.length > 20) next = next.slice(next.length - 20)
      tail = next
      var event = null
      try {
        event = JSON.parse(text)
      } catch (e) {
        event = null
      }
      if (!event || event.event !== "progress") return
      if (runInactivity && runDeadlineMs > 0 && !timedOut && !cancelled) deadline.restart()
      sink.laneProgress(request, event)
    }

    function settle() {
      if (!request || !proc || !exitedSeen || proc.running) return
      if (!streamSeen && !streamGraceOver) {
        if (!streamGrace.running) streamGrace.restart()
        return
      }
      finish("")
    }

    function finish(forced) {
      if (!request) return
      deadline.stop()
      killTimer.stop()
      watchdog.stop()
      streamGrace.stop()
      var text = proc.stdout && typeof proc.stdout.text === "string" ? proc.stdout.text : ""
      var outcome = forced || Model.outcomeOf(exitCode, started, text, timedOut, cancelled, sink.contractMin)
      var done = request
      var shown = tail
      var old = proc
      var meta = { "argv": Model.listOf(old.command).slice(), "exitCode": exitedSeen ? exitCode : -1 }
      request = null
      proc = null
      input = null
      old.destroy()
      sink.laneFinished(done, outcome, text, shown, meta)
    }

    Timer {
      id: deadline
      interval: lane.runDeadlineMs
      onTriggered: {
        lane.timedOut = true
        lane.terminate()
      }
    }

    Timer {
      id: killTimer
      interval: lane.killGraceMs
      onTriggered: if (lane.proc) {
        lane.proc.signal(9)
        watchdog.restart()
      }
    }

    // A child that never reports its end even after SIGKILL would hold the lane for
    // good, and every request behind it (1n2p.34): one more grace, then the lane lets
    // it go and frees itself (outcome "stuck", which the service says in words).
    Timer {
      id: watchdog
      interval: lane.killGraceMs
      onTriggered: if (lane.proc && lane.request) lane.finish("stuck")
    }

    Timer {
      id: streamGrace
      interval: lane.streamGraceMs
      onTriggered: {
        lane.streamGraceOver = true
        lane.settle()
      }
    }

    // Each handler acts only while its process is the lane's current one: a finished
    // process can still report (its `running` turning false after `exited`) when the
    // lane has already started the next request.
    Component {
      id: processComponent

      Process {
        id: child

        stdout: StdioCollector {
          onStreamFinished: {
            if (lane.proc !== child) return
            lane.streamSeen = true
            lane.settle()
          }
        }
        stderr: SplitParser {
          onRead: function(data) { if (lane.proc === child) lane.line(data) }
        }
        onStarted: if (lane.proc === child) {
          lane.started = true
          lane.feed(child)
        }
        onExited: function(exitCode, exitStatus) {
          if (lane.proc !== child) return
          lane.exitedSeen = true
          lane.exitCode = exitCode
          lane.settle()
        }
        // A missing binary never starts and never exits: it only stops running (F0).
        onRunningChanged: if (!running && lane.proc === child) {
          if (!lane.started) lane.finish("missing")
          else lane.settle()
        }
      }
    }
  }

  Lane {
    id: mutationLane
    sink: root
    killGraceMs: root.killGraceMs
    streamGraceMs: root.streamGraceMs
  }

  Lane {
    id: localLane
    sink: root
    deadlineMs: root.localDeadlineMs
    killGraceMs: root.killGraceMs
    streamGraceMs: root.streamGraceMs
  }

  Lane {
    id: networkLane
    sink: root
    deadlineMs: root.networkDeadlineMs
    inactivity: true
    killGraceMs: root.killGraceMs
    streamGraceMs: root.streamGraceMs
  }
}
