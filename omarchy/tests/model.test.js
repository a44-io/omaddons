// Model.js under bun (M3-D41, pipeline step 2): the reducers over envelopes the real
// binary wrote to $OMADDONS_WIDGET_OUT/fixtures/ (step 1), argv building with hostile
// slots, the CLI argv classifier, the scheduler's decisions and the settings. It writes
// $OMADDONS_WIDGET_OUT/built-argv.json, which step 3 parses with the binary's own clap.

const { describe, expect, test } = require("bun:test")
const fs = require("fs")
const path = require("path")
const M = require("./load.js")("Model.js")

const OUT = process.env.OMADDONS_WIDGET_OUT
if (!OUT) throw new Error("OMADDONS_WIDGET_OUT is unset: run the widget pipeline (argc widget-test)")
const FIXTURES = path.join(OUT, "fixtures")

function fixture(name) {
  return JSON.parse(fs.readFileSync(path.join(FIXTURES, name + ".json"), "utf8"))
}

function fixtureText(name) {
  return fs.readFileSync(path.join(FIXTURES, name), "utf8")
}

// `fn` run with an unstable Array.prototype.sort, as Qt's V4 engine has (bun's is
// stable): an insertion sort that puts each item before the ones it ties with, so every
// tie comes out reversed.
function withTiesReversed(fn) {
  const original = Array.prototype.sort
  Array.prototype.sort = function (compare) {
    const cmp = compare || ((a, b) => (String(a) < String(b) ? -1 : String(a) > String(b) ? 1 : 0))
    const out = []
    for (let i = 0; i < this.length; i++) {
      let at = out.length
      while (at > 0 && cmp(out[at - 1], this[i]) >= 0) at--
      out.splice(at, 0, this[i])
    }
    for (let i = 0; i < out.length; i++) this[i] = out[i]
    return this
  }
  try {
    return fn()
  } finally {
    Array.prototype.sort = original
  }
}

const BINARY = "/opt/omaddons-fixture/omaddons"
const CONTEXT = {
  HOME: "/home/fixture",
  XDG_CONFIG_HOME: "/home/fixture/.config",
  XDG_STATE_HOME: "/home/fixture/.local/state",
  XDG_CACHE_HOME: "/home/fixture/.cache",
  XDG_DATA_HOME: "/home/fixture/.local/share",
}
const TOKEN = "pc1:" + "0123456789abcdef".repeat(4)
const NOW = Date.parse("2100-01-01T00:00:00Z")
// A stored plan's id, in the ULID form the CLI gives it.
const PLAN_ID = "01M8Q2ZZZZZZZZZZZZZZZZZZZZ"

function opts(extra) {
  return Object.assign({ binary: BINARY, label: "Test" }, extra || {})
}

function reasonOf(fn) {
  try {
    fn()
  } catch (e) {
    return e.reason || "threw without a reason: " + e.message
  }
  return null
}

// ------------------------------------------------------------------- settings

describe("settings", () => {
  test("DEFAULT_SETTINGS equals manifest.json's defaults", () => {
    const manifest = JSON.parse(fs.readFileSync(path.join(__dirname, "..", "manifest.json"), "utf8"))
    expect(M.DEFAULT_SETTINGS).toEqual(manifest.barWidget.defaults)
    const schema = Object.fromEntries(manifest.barWidget.schema.map((s) => [s.key, s.defaultValue]))
    expect(schema).toEqual(M.DEFAULT_SETTINGS)
  })

  // 1n2p.31: the settings sheet's Panel section is the manifest's, a player's words on it.
  test("every manifest setting is described, and the sheet shows each one a player picks", () => {
    const manifest = JSON.parse(fs.readFileSync(path.join(__dirname, "..", "manifest.json"), "utf8"))
    const schema = manifest.barWidget.schema
    for (const s of schema) expect([s.key, typeof s.description === "string" && s.description.length > 0]).toEqual([s.key, true])
    // The two the panel sets itself (omad-8c50i.21, .39) are never in the sheet.
    expect(M.PANEL_SETTING_KEYS.slice().sort()).toEqual(schema.map((s) => s.key).filter((k) => k !== "keyHint" && k !== "takeOverHint").sort())
    for (const s of schema.filter((x) => x.type === "integer")) {
      const rule = M.SETTING_RULES[s.key]
      expect([rule.min, rule.max, rule.step]).toEqual([s.min, s.max, s.step])
    }
    const rows = M.panelSettingRows({ panelWidth: 600, refreshIntervalSec: 90, autoCheck: "Off", binary: "relative/x" })
    expect(rows.map((r) => [r.key, r.kind, r.text])).toEqual([
      ["panelWidth", "integer", "600 px"], ["refreshIntervalSec", "integer", "1 min 30 s"], ["autoCheck", "switch", "Off"],
      ["autoUpdate", "switch", "Off"], ["notifyErrors", "switch", "On"], ["notifyUpdates", "switch", "Off"],
      ["notifyWhilePlaying", "switch", "Off"], ["binary", "path", "the one on your PATH"]])
    expect(rows.every((r) => r.label !== "" && r.about !== "" && !r.label.startsWith("settings."))).toBe(true)
    expect([30, 60, 300, 3600].map(M.secondsText)).toEqual(["30 s", "1 min", "5 min", "60 min"])
    expect(M.settingsSections({ settings: {} }).map((s) => [s.title, s.rows.map((r) => r.index)])).toEqual([["Panel", [0, 1, 2, 3, 4, 5, 6, 7]],
      ["omaddons", []], ["Clients", [8, 9]]])
    // omad-widget-plugin-3bcbh.4: Omarchy updates the panel, never the panel itself, so no
    // setting turns that on; a value a player saved before is ignored.
    expect(Object.keys(M.DEFAULT_SETTINGS)).not.toContain("autoUpdateWidget")
    expect(M.setting({ autoUpdateWidget: "On" }, "autoUpdateWidget")).toBeUndefined()
    // Automatic updates (1n2p.36): Off by default, as the manifest says; a failure that
    // turned them off is said on their row until they are on again.
    expect([M.DEFAULT_SETTINGS.autoUpdate, manifest.barWidget.defaults.autoUpdate]).toEqual(["Off", "Off"])
    const about = (stopped, value) => M.panelSettingRows({ autoUpdate: value }, stopped).find((r) => r.key === "autoUpdate").about
    expect([about(false, "Off"), about(true, "Off"), about(true, "On")]).toEqual([M.copy("settings.panel.autoUpdate.about"),
      "Turned off after an automatic update failed. On tries again after the next check.", M.copy("settings.panel.autoUpdate.about")])
    expect(M.settingsSections({ settings: {}, autoUpdateStopped: true })[0].rows.find((r) => r.key === "autoUpdate").about)
      .toBe(M.copy("settings.panel.autoUpdate.stopped"))
  })

  // omad-r0to: the GitHub section, from status's `github` (the binary's), and the sheet's
  // last line, config.toml in the player's editor. omad-8c50i.54: the token's state is a
  // row like every other, "GitHub token" with its value, and the old sentences its about.
  test("GitHub: the token's state as a value, and only the changes that count where it comes from", () => {
    const stored = M.reduceStatus(fixture("status-github-file"), NOW).github
    expect(stored).toEqual({ configured: true, source: "file" })
    const none = M.reduceStatus(fixture("status-github-none"), NOW).github
    expect(none).toEqual({ configured: false, source: "none" })
    const rows = (github) => M.githubSettingRows(github).map((r) => [r.label, r.text, r.action])
    const state = (github) => { const r = M.githubSettingRows(github)[0]; return [r.key, r.label, r.text, r.about] }
    // Each source, by the binary's fixtures where it has them: label, value and about.
    const STATES = [
      [none, "none", "Without one, GitHub allows 60 requests an hour, enough for a few dozen addons from GitHub. A token raises it to 5,000. Most players never need one."],
      [stored, "saved", "omaddons saved it and sends it only to api.github.com. With it, GitHub allows 5,000 requests an hour."],
      [{ configured: true, source: "env" }, "from OMADDONS_GITHUB_TOKEN", "The environment's token comes first: change it where it is set."],
      [{ configured: true, source: "config" }, "from config.toml", "config.toml names where the token comes from: change it there."],
      [{ configured: false, source: "config" }, "can't be read", "Its credential isn't there: GitHub is asked without a token until it is."],
    ]
    for (const [github, value, about] of STATES) expect(state(github)).toEqual(["github:state", "GitHub token", value, about])
    expect(rows(stored)).toEqual([["GitHub token", "saved", ""], ["Use the gh login", "", "from_gh"], ["Set a token in a terminal", "", "copy_set"],
      ["Forget the token", "", "clear"]])
    expect(rows(none)).toEqual([["GitHub token", "none", ""], ["Use the gh login", "", "from_gh"], ["Set a token in a terminal", "", "copy_set"]])
    // The environment and config.toml outrank a stored token: nothing here would change it.
    expect(rows({ configured: true, source: "env" })).toEqual([["GitHub token", "from OMADDONS_GITHUB_TOKEN", ""]])
    expect(rows({ configured: true, source: "config" })).toEqual([["GitHub token", "from config.toml", ""]])
    expect(rows({ configured: false, source: "config" })).toEqual([["GitHub token", "can't be read", ""]])
    expect(rows(null)).toEqual([])
    expect(M.githubSettingRows(none).find((r) => r.key === "github:from_gh").about)
      .toBe("If you use GitHub's gh tool, saves the token it's logged in with. omaddons asks gh only when you choose this.")
    for (const r of M.githubSettingRows(stored)) expect(r.about.length > 0 && !r.label.startsWith("settings.")).toBe(true)
    // The command copied puts the token on standard input, never in argv.
    expect(M.GITHUB_SET_COMMAND).toBe("echo \"$TOKEN\" | omaddons auth github set")
    // Each change builds as a plain run of `auth github`, and says what it did.
    expect(M.buildArgv("auth_from_gh", {}, opts({ label: "Use the gh login for GitHub" })).argv.slice(-3)).toEqual(["auth", "github", "--from-gh"])
    expect(M.buildArgv("auth_clear", {}, opts({ label: "Forget the GitHub token" })).argv.slice(-3)).toEqual(["auth", "github", "clear"])
    expect(M.resultLine(fixture("auth-from-gh"), CONTEXT, [])).toBe("GitHub token stored from the gh login")
    expect(M.resultLine(fixture("auth-clear"), CONTEXT, [])).toBe("GitHub token forgotten")
  })

  // omad-8c50i.54: what a row says of the change it ran, since the sheet covers the
  // toast, the activity bar and the failure card.
  test("a row's line: what a scan found, whether the binary starts, a failure, a client forgotten", () => {
    const client = (id, displayName, missing) => ({ id, displayName, missing: missing === true })
    const retail = client("retail", "Retail")
    const era = client("era", "Classic Era")
    const classic = client("classic", "Mists Classic")
    const long = "A".repeat(200)
    // scanOutcome(before, after): new clients and clients back; one gone is Issues' to say.
    const SCANS = [
      ["first", [], [retail], { found: ["Retail"], back: [] }],
      ["same", [retail], [retail], { found: [], back: [] }],
      ["back", [client("wotlk", "Wrath 3.3.5a private server", true)], [client("wotlk", "Wrath 3.3.5a private server")],
        { found: [], back: ["Wrath 3.3.5a private server"] }],
      ["two new", [retail], [retail, era, classic], { found: ["Classic Era", "Mists Classic"], back: [] }],
      ["one gone", [retail], [], { found: [], back: [] }],
      ["new but missing", [], [client("anniversary", "Anniversary", true)], { found: [], back: [] }],
      ["long name", [], [client("x", long)], { found: [long], back: [] }],
      ["no name", [], [client("x", "")], { found: ["x"], back: [] }],
      ["nothing", null, undefined, { found: [], back: [] }],
    ]
    for (const [label, before, after, expected] of SCANS) expect([label, M.scanOutcome(before, after)]).toEqual([label, expected])
    const LINES = [
      [{ found: [], back: [] }, "No new clients found"],
      [{ found: ["Mists Classic"], back: [] }, "Found Mists Classic"],
      [{ found: ["Classic Era", "Mists Classic"], back: [] }, "Found Classic Era and Mists Classic"],
      [{ found: [], back: ["Anniversary"] }, "Found Anniversary again"],
      [{ found: ["Mists Classic"], back: ["Anniversary"] }, "Found Mists Classic. Found Anniversary again"],
      [null, "No new clients found"],
    ]
    for (const [outcome, line] of LINES) expect([outcome, M.scanLine(outcome)]).toEqual([outcome, line])
    // The binary: found where it was typed, or on PATH, or not there; too old in the card's words.
    const BINARY = [
      [{ binary: "/opt/omaddons/bin/omaddons", ok: true, version: "0.3.0", phase: "ok" }, "Found omaddons 0.3.0 there"],
      [{ binary: "", ok: true, version: "0.3.0", phase: "ok" }, "Found omaddons 0.3.0 on your PATH"],
      [{ binary: "/nonexistent/omaddons", ok: false, phase: "missing" },
        "Nothing starts at /nonexistent/omaddons. Check the path, or empty it to use the omaddons on your PATH."],
      [{ binary: "", ok: false, phase: "missing" }, "Can't find omaddons on your PATH."],
      [{ binary: "/old/omaddons", ok: false, phase: "incompatible", text: "This omaddons is too old for the panel" },
        "This omaddons is too old for the panel"],
      [null, "Can't find omaddons"],
    ]
    for (const [check, line] of BINARY) expect([check, M.binaryCheckLine(check)]).toEqual([check, line])
    // A change that failed: its code's words, the panel's own, else the fallback.
    const FAILED = [
      [{ title: "Couldn't get a token from gh", sentence: "gh isn't installed here, or isn't logged in to GitHub.", message: "the CLI's" }, "Use the gh login", "",
        "Couldn't get a token from gh. gh isn't installed here, or isn't logged in to GitHub."],
      [{ title: "omaddons is busy", sentence: "", message: "the CLI's" }, "Forget the token", "", "omaddons is busy"],
      [{ title: "", sentence: "", message: "the CLI's own message" }, "Forget the token", "", "Forget the token didn't work"],
      [{ title: "", sentence: "", message: "the CLI's own message" }, "Scan", "The scan for clients didn't work", "The scan for clients didn't work"],
      [{ message: "omaddons didn't answer in time" }, "Forget the token", "", "omaddons didn't answer in time"],
      [{ title: "Not sure?", sentence: "Try again." }, "x", "", "Not sure? Try again."],
      [null, "Forget the token", "", "Forget the token didn't work"],
    ]
    for (const [error, label, fallback, line] of FAILED) expect([error, M.changeFailedLine(error, label, fallback)]).toEqual([error, line])
    // Forget a client: in the names the sheet showed it by, never the dry run's.
    const rm = (data) => Object.assign({}, fixture("targets-rm"), { data })
    const forgot = { id: "classic", managed_addons: 0, was_default: false, dry_run: false }
    expect(M.resultLine(rm(forgot), CONTEXT, [retail, classic])).toBe("Forgot Mists Classic")
    expect(M.resultLine(rm(forgot), CONTEXT, [retail])).toBe("Forgot classic")
    expect(M.resultLine(fixture("targets-rm"), CONTEXT, [client(fixture("targets-rm").data.id, "Anniversary")])).toBe("Forgot Anniversary")
    expect(M.resultLine(rm(Object.assign({}, forgot, { dry_run: true })), CONTEXT, [classic])).not.toBe("Forgot Mists Classic")
  })

  // omad-8c50i.54: each new word, filled, as the design record writes it.
  test("the sheet's new words", () => {
    const WORDS = [
      ["settings.panel.binary.checking", {}, "Checking that omaddons starts…"],
      ["settings.panel.binary.ok", { version: "0.3.0" }, "Found omaddons 0.3.0 there"],
      ["settings.panel.binary.ok_path", { version: "0.3.0" }, "Found omaddons 0.3.0 on your PATH"],
      ["settings.panel.binary.missing", { path: "/nonexistent/omaddons" },
        "Nothing starts at /nonexistent/omaddons. Check the path, or empty it to use the omaddons on your PATH."],
      ["settings.panel.binary.missing_path", {}, "Can't find omaddons on your PATH."],
      ["settings.outcome.saving", {}, "Saving…"],
      ["settings.outcome.busy", {}, "Another change is running. Try this again when it ends."],
      ["settings.clients.rescan.running", {}, "Looking for clients…"],
      ["settings.clients.rescan.found", { clients: "Mists Classic" }, "Found Mists Classic"],
      ["settings.clients.rescan.back", { clients: "Anniversary" }, "Found Anniversary again"],
      ["settings.clients.rescan.none", {}, "No new clients found"],
      ["settings.clients.rescan.failed", {}, "The scan for clients didn't work"],
      ["settings.clients.forget.running", { client: "Anniversary" }, "Forgetting Anniversary…"],
      ["settings.github.from_gh.running", {}, "Asking gh for its token…"],
      ["settings.github.clear.running", {}, "Forgetting the token…"],
      ["result.forgot", { client: "Anniversary" }, "Forgot Anniversary"],
      ["service.answered_late", {}, "omaddons changed while this ran, so its answer isn't shown"],
    ]
    for (const [id, slots, text] of WORDS) expect([id, M.copy(id, slots)]).toEqual([id, text])
  })

  test("everything else: config.toml where `config` said, through its builder only", () => {
    const config = M.reduceConfig(fixture("config"))
    expect(config.path.endsWith("/omaddons/config.toml")).toBe(true)
    const other = M.otherSettingRows(config)
    expect(other.map((r) => [r.label, r.action, r.path])).toEqual([["Open config.toml", "open_config", config.path]])
    // Omarchy's own launcher for the editor `omarchy default editor` chose (omad-8c50i.16:
    // Omarchy ships no omarchy-launch-config-editor).
    expect(M.configEditorArgv(config.path)).toEqual(["omarchy-launch-editor", config.path])
    const long = "/" + "x".repeat(M.PATH_MAX_BYTES)
    for (const bad of ["", "config.toml", "~/config.toml", "/a\nb", "/a\u0000b", "/a\u001bb", "-x", long]) {
      expect([bad.slice(0, 20), M.configEditorArgv(bad)]).toEqual([bad.slice(0, 20), null])
    }
    expect(M.configEditorArgv(long.slice(0, M.PATH_MAX_BYTES))).toEqual(["omarchy-launch-editor", long.slice(0, M.PATH_MAX_BYTES)])
    // omad-8c50i.70: Browse's folder chooser, fixed, its window titled in the panel's words.
    expect(M.folderPickArgv()).toEqual(["omarchy-file-select", "--directory", "--title", "Choose the game's folder"])
    expect(M.folderPickArgv("/elsewhere")).toEqual(M.folderPickArgv())
    // What it printed: its first line, "" for none, null past a path and its newline.
    const path = "/" + "x".repeat(M.PATH_MAX_BYTES - 1)
    for (const [printed, picked] of [["/srv/World of Warcraft\n", "/srv/World of Warcraft"], ["/srv/a b", "/srv/a b"],
      ["/srv/one\n/srv/two\n", "/srv/one"], ["", ""], ["\n", ""], [path + "\n", path], [path + "x", null], [path + "x\n", null],
      [null, ""]]) {
      expect([String(printed).slice(0, 24), M.pickedFolder(printed)]).toEqual([String(printed).slice(0, 24), picked])
    }
    expect(M.otherSettingRows(Object.assign({}, config, { path: "" }))).toEqual([])
    expect(M.otherSettingRows(null)).toEqual([])
    // Both sections close the sheet, after Clients.
    const sections = M.settingsSections({ settings: {}, config, github: { configured: false, source: "none" } })
    expect(sections.map((s) => s.key)).toEqual(["panel", "omaddons", "clients", "github", "other"])
    const all = sections.flatMap((s) => s.rows.map((r) => r.index))
    expect(all).toEqual(all.map((_, i) => i))
  })

  test("a renamed setting keeps the player's value", () => {
    expect(M.SETTING_RENAMES).toEqual([])
    const given = { oldWidth: 600, keyHint: "Off" }
    const renames = [{ from: "oldWidth", to: "panelWidth" }]
    expect(M.migrateSettings(given, renames)).toEqual({ panelWidth: 600, keyHint: "Off" })
    expect(given).toEqual({ oldWidth: 600, keyHint: "Off" })
    // The new name set too: it stands, and the old one goes.
    expect(M.migrateSettings({ oldWidth: 600, panelWidth: 700 }, renames)).toEqual({ panelWidth: 700 })
    // Nothing renamed: a copy of what was given; nothing given: nothing.
    expect(M.migrateSettings({ panelWidth: 480 })).toEqual({ panelWidth: 480 })
    expect(M.migrateSettings(null)).toEqual({})
  })

  // 1n2p.36: an automatic update starts only when a background check asked for one, with
  // the setting On, nothing underway, no game running and updates to install. A game
  // running or a busy panel keeps the request; a setting Off or nothing to do spends it.
  // RG-63: it starts on what `update --auto` is expected to take (`ready`, status's
  // auto_ready); with nothing ready but something waiting to settle (`waiting`, the sum
  // of too_new) the request is kept, so it starts once one has; with neither, spent.
  test("an automatic update starts only when asked, on, idle, with no game running", () => {
    const ready = { pending: true, settings: { autoUpdate: "On" }, held: false, stage: "", canAct: true, playing: false,
      interrupted: false, busy: false, ready: 2, waiting: 0 }
    const answer = (run, drop, why) => ({ run: run, drop: drop, why: why })
    table([
      ["ready", {}, answer(true, true, "")],
      ["not asked by a background check", { pending: false }, answer(false, false, "not_asked")],
      ["Off, the default", { settings: {} }, answer(false, true, "setting_off")],
      ["an invalid value is the default", { settings: { autoUpdate: "yes" } }, answer(false, true, "setting_off")],
      ["held off by a failure", { held: true }, answer(false, true, "held")],
      ["one already underway", { stage: "preview" }, answer(false, false, "underway")],
      ["another build answers", { canAct: false }, answer(false, false, "cannot_act")],
      ["a game running", { playing: true }, answer(false, false, "running")],
      ["running unknown counts as running", { playing: undefined }, answer(false, false, "running")],
      ["a change cut off", { interrupted: true }, answer(false, false, "interrupted")],
      ["a change underway or a sheet open", { busy: true }, answer(false, false, "busy")],
      ["nothing to update", { ready: 0 }, answer(false, true, "no_updates")],
      ["ready, and more waiting", { ready: 1, waiting: 1 }, answer(true, true, "")],
      ["nothing ready, one waiting: kept", { ready: 0, waiting: 1 }, answer(false, false, "waiting")],
      ["a busy panel is said before a wait", { ready: 0, waiting: 1, busy: true }, answer(false, false, "busy")],
      ["the setting Off spends it, waiting or not", { ready: 0, waiting: 1, settings: {} }, answer(false, true, "setting_off")],
    ], (change) => M.autoUpdateDue(Object.assign({}, ready, change)))
    expect(M.autoUpdateDue(null)).toEqual(answer(false, false, "not_asked"))
    // The clients' too_new, summed: what `waiting` is.
    expect(M.updatesWaiting([{ updates: { tooNew: 1 } }, { updates: null }, { updates: { tooNew: 2 } }])).toBe(3)
    expect(M.updatesWaiting(null)).toBe(0)
  })

  // 1n2p.31: omaddons' own settings, from `config` as the binary prints it; a step is one
  // `config set` through the key's own template.
  test("omaddons' settings: read whole, each changed by its own template", () => {
    const config = M.reduceConfig(fixture("config"))
    const rows = M.omaddonsSettingRows(config)
    expect(rows.map((r) => [r.key, r.text])).toEqual([["default_channel", "Stable"], ["running_policy", "Safe ones"],
      ["auto_backup", "Daily, free copies only"], ["check_interval_hours", "6 h"], ["update_min_age_hours", "6 h"]])
    expect(rows.every((r) => r.label !== "" && r.about !== "" && !r.label.startsWith("settings."))).toBe(true)
    // Enter on, h back, l on; wrapping only on Enter.
    const backups = rows[2]
    expect(M.configRequest(backups, 1, true)).toEqual({ template: "config_backups", slots: { value: "daily-copy" },
      label: "Automatic backups: Daily, full copies where needed" })
    expect(M.configRequest(backups, -1, false)).toBe(null)
    expect(M.configRequest(Object.assign({}, backups, { value: "off" }), 1, true).slots.value).toBe("daily")
    expect(M.configRequest(Object.assign({}, rows[3], { value: 6 }), 1, false).slots.value).toBe("8")
    // A value set by hand that the sheet doesn't offer: shown as it is; a step goes to the first.
    const hand = Object.assign({}, rows[3], { value: 5, text: M.configText("check_interval_hours", 5) })
    expect([hand.text, M.configRequest(hand, 1, true).slots.value]).toEqual(["5 h", "1"])
    // Each request builds, its value one element after -- of the key's own `config set`.
    for (const s of M.OMADDONS_SETTINGS) {
      for (const value of s.values) {
        expect(M.CONFIG_VALUE_PATTERN.test(String(value))).toBe(true)
        const argv = M.buildArgv(s.template, { value: String(value) }, opts({ label: "Set" })).argv
        expect(argv.slice(argv.indexOf("config"))).toEqual(["config", "set", s.key, "--", String(value)])
      }
    }
    // The binary's answer after a change, and before the read answers.
    const after = M.omaddonsSettingRows(M.reduceConfig(fixture("config-after")))
    expect(after[2].text).toBe("Daily, full copies where needed")
    expect(M.settingsSections({ settings: {}, config: null }).map((s) => [s.title, s.rows.length, s.note])).toEqual([
      ["Panel", 8, ""], ["omaddons", 0, "Reading omaddons' settings…"], ["Clients", 2, ""]])
    expect(M.settingsSections({ settings: {}, config: null, configFailed: "x" })[1].note).toBe("Couldn't read omaddons' settings.")
    // config.toml's own line closes the sheet once `config` said where it is.
    expect(M.settingsSections({ settings: {}, config }).flatMap((s) => s.rows.map((r) => r.index))).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15])
    // RG-63: the automatic update's wait, Off and 1 to 48 hours; a step sets it through
    // its own `config set update_min_age_hours -- <n>`.
    const wait = rows[4]
    expect([wait.label, M.configText("update_min_age_hours", 0), M.configText("update_min_age_hours", 12)])
      .toEqual(["Automatic updates wait", "Off", "12 h"])
    const step = M.configRequest(wait, 1, true)
    expect(step).toEqual({ template: "config_min_age", slots: { value: "12" }, label: "Automatic updates wait: 12 h" })
    const argv = M.buildArgv(step.template, step.slots, opts({ label: step.label })).argv
    expect(argv.slice(argv.indexOf("config"))).toEqual(["config", "set", "update_min_age_hours", "--", "12"])
    expect(M.configRequest(Object.assign({}, wait, { value: 48 }), 1, true).slots.value).toBe("0")
    expect([M.reduceConfig(fixture("config-set-refused")), fixture("config-set").data.changed]).toEqual([null, true])
    // The result line, in the sheet's words.
    expect(M.resultLine(fixture("config-set"), CONTEXT, [])).toBe("Automatic backups: Daily, full copies where needed")
    const same = JSON.parse(JSON.stringify(fixture("config-set")))
    same.data.changed = false
    expect(M.resultLine(same, CONTEXT, [])).toBe("Automatic backups: already Daily, full copies where needed")
  })

  // 1n2p.31: the Clients section, from `status`'s clients as the binary prints them.
  test("clients: each one's name, its game where unknown, the default, forget, scan and add", () => {
    const targets = M.reduceStatus(fixture("status-clients"), NOW).targets
    const rows = M.clientSettingRows(targets)
    const live = targets.filter((t) => !t.missing)
    expect(rows.filter((r) => r.kind === "name").map((r) => r.label)).toEqual(live.map((t) => t.displayName))
    // Scan for clients acts; Add a client by its folder is typed in its row, as the
    // binary is (omad-8c50i.55), so it is no action.
    expect(rows.slice(-2).map((r) => [r.key, r.kind, r.action, r.value])).toEqual([
      ["rescan", "action", "rescan", undefined], ["add", "folder", undefined, ""]])
    const def = rows.find((r) => r.key === "default")
    expect(def.values).toEqual(live.map((t) => t.id))
    const chosen = live.find((t) => t.isDefault)
    expect(def.text).toBe(chosen ? chosen.displayName : "none")
    const next = M.configRequest(def, 1, true)
    expect(next.template).toBe("targets_default")
    expect(next.label).toBe("Default client: " + live.find((t) => t.id === next.slots.target).displayName)
    // A client no longer installed: forgotten through its own problem's plain `targets rm`, never a purge.
    for (const t of targets.filter((x) => x.missing)) {
      const row = rows.find((r) => r.key === "forget:" + t.id)
      expect([row.label, row.action]).toEqual([t.displayName + " · not found", M.forgetAction(t) ? "forget" : ""])
    }
    // A client whose version can't be read: its game, set by its key.
    const unknown = [{ id: "turtle", key: "01M5JHFF37RESHT6QWM5BT2SXW", displayName: "turtle", family: "unknown", issues: [] }]
    const family = M.clientSettingRows(unknown).find((r) => r.kind === "choice")
    expect([family.label, family.text, family.values]).toEqual(["turtle's game", "not known", M.CLIENT_FAMILIES])
    expect(M.configRequest(family, 1, true)).toEqual({ template: "config_client_family",
      slots: { target: "01M5JHFF37RESHT6QWM5BT2SXW", value: "mainline" }, label: "turtle's game: Retail" })
    // One client: no default to choose.
    expect(M.clientSettingRows([live[0]]).some((r) => r.key === "default")).toBe(false)
    // A name, typed: by the client's key, one line, empty brings back the built-in one.
    const retail = rows.find((r) => r.kind === "name")
    const request = M.clientNameRequest(retail, "  My main ")
    expect([request.template, request.slots.name, request.label]).toEqual(["config_client_name", "My main", "Rename " + retail.label])
    const build = (slots) => M.buildArgv("config_client_name", slots, opts({ label: "Rename" })).argv
    const argv = build({ target: retail.target, name: "My main" })
    expect(argv.slice(argv.indexOf("config"))).toEqual(["config", "set", "targets." + retail.target + ".name", "--", "My main"])
    expect(build({ target: retail.target, name: "" }).slice(-1)).toEqual([""])
    expect(reasonOf(() => build({ target: "a.b", name: "x" }))).toBe("bad_target")
    expect(reasonOf(() => build({ target: retail.target, name: "two\nlines" }))).toBe("bad_name")
    expect(reasonOf(() => build({ target: retail.target, name: "x".repeat(201) }))).toBe("bad_name")
    // The binary's answers, in words.
    expect(M.resultLine(fixture("config-client-name"), CONTEXT, [])).toBe("Renamed it My main")
    expect(M.resultLine(fixture("config-client-name-builtin"), CONTEXT, [])).toBe("Its built-in name is back")
    expect(M.reduceStatus(fixture("status-renamed"), NOW).targets.map((t) => t.displayName)).toContain("My main")
  })

  // omad-mvq1w: one client's AddOns cannot be read (a link whose destination is gone).
  // `status` and `list` still answer, so the panel keeps every client: the others as they
  // are, the unreadable one by its record, with no folder of it called gone.
  test("a client whose AddOns cannot be read leaves every client in the panel", () => {
    const env = fixture("status-unreadable")
    expect([env.ok, env.partial, env.exit_code]).toEqual([true, true, 0])
    const reduced = M.reduceStatus(env, NOW)
    const targets = reduced.targets
    expect(targets.map((t) => [t.id, t.missing, t.attention])).toEqual([
      ["classic", false, []], ["era", false, ["addons_unreadable"]], ["retail", false, []]])
    // The doctor's finding is the panel's word for it (omad-dgfu4): one urgent issue on
    // that client, with advice about the link's destination and no command to run.
    expect(targets.map((t) => t.issues.length)).toEqual([0, 1, 0])
    const issue = targets[1].issues[0]
    expect([issue.severity, issue.title]).toEqual(["P1", "The AddOns folder cannot be read"])
    expect(env.data.targets[1].issues[0].remediation.argv).toBe(null)
    expect(env.data.targets[1].issues[0].remediation.command).toMatch(/^restore or mount .+, or make .+ a real directory$/)
    expect(reduced.summary.state).toBe("attention")
    expect(M.clientSettingRows(targets).filter((r) => r.kind === "name").length).toBe(3)
    const listEnv = fixture("list-unreadable")
    expect([listEnv.ok, listEnv.partial]).toEqual([true, true])
    const lists = M.reduceList(listEnv).targets
    expect(lists.map((t) => [t.id, t.addons.map((a) => a.name)])).toEqual([["classic", []], ["era", ["Foo"]], ["retail", ["Foo"]]])
    for (const t of lists) for (const a of t.addons) expect(a.missingFolders).toEqual([])
    // Its rows are the Installed view's as any client's: none carries a "folder gone" mark.
    const rows = M.installedRows({ "targets": lists }, "", targets, "installed")
    expect(rows.map((r) => [r.key, r.problem])).toEqual([["era/Foo", false], ["retail/Foo", false]])
    expect(JSON.stringify(rows)).not.toContain(M.copy("installed.chip.missing"))
  })

  test("a step changes one setting within its bounds; a path is typed", () => {
    expect(M.steppedSetting({}, "panelWidth", 1, true)).toBe(620)
    expect(M.steppedSetting({ panelWidth: 800 }, "panelWidth", 1, false)).toBe(800)
    expect(M.steppedSetting({ panelWidth: 800 }, "panelWidth", 1, true)).toBe(400)
    expect(M.steppedSetting({ panelWidth: 400 }, "panelWidth", -1, false)).toBe(400)
    expect(M.steppedSetting({ refreshIntervalSec: 30 }, "refreshIntervalSec", -1, true)).toBe(3600)
    expect(M.steppedSetting({ autoCheck: "On" }, "autoCheck", -1, false)).toBe("Off")
    expect(M.steppedSetting({ binary: "/x" }, "binary", 1, true)).toBe("/x")
    expect(["", " /opt/x ", "x", "~/x", "./x", null].map(M.typedPath)).toEqual(["", "/opt/x", null, null, null, ""])
  })

  // omad-8c50i.41: a typed row's box says its empty value in words, and how it is
  // finished, under it; no other row has either.
  test("a typed row's box: its placeholder and the sentence under it", () => {
    const binaryRow = (settings) => M.panelSettingRows(settings).find((r) => r.key === "binary")
    for (const settings of [{}, { binary: "/opt/omaddons-dev/omaddons" }]) {
      const row = binaryRow(settings)
      expect([row.kind, M.editPlaceholder(row), M.editHelp(row)])
        .toEqual(["path", "the one on your PATH", "Type a full path, then Enter. Esc keeps the one before."])
    }
    expect(binaryRow({ binary: "/opt/x" }).value).toBe("/opt/x")
    const targets = [{ "id": "retail", "displayName": "My main", "missing": false, "isDefault": true },
      { "id": "era", "displayName": "Classic Era", "missing": false }]
    const names = M.clientSettingRows(targets).filter((r) => r.kind === "name")
    expect(names.map((r) => [r.value, M.editPlaceholder(r), M.editHelp(r)])).toEqual([
      ["My main", "the built-in name", "Type its name, then Enter. Empty brings back the built-in name, and Esc keeps this one."],
      ["Classic Era", "the built-in name", "Type its name, then Enter. Empty brings back the built-in name, and Esc keeps this one."]])
    for (const row of M.panelSettingRows({}).filter((r) => r.key !== "binary").concat([null, undefined, {}])) {
      expect([row && row.key, M.editPlaceholder(row), M.editHelp(row)]).toEqual([row && row.key, "", ""])
    }
    // The words the box and its row use, none with a semicolon or a colon.
    expect([M.copy("settings.edit.keys"), M.copy("settings.edit.save"), M.copy("settings.edit.save.named", { "label": "omaddons binary" })])
      .toEqual(["Enter to save · Esc keeps the one before", "Save", "Save omaddons binary"])
    for (const id of ["settings.edit.keys", "settings.edit.keys.add", "settings.edit.save", "settings.edit.save.named",
      "settings.clients.name.placeholder", "settings.clients.name.edit", "settings.panel.binary.edit", "settings.clients.add.edit"]) {
      expect([id, /[;:]/.test(M.COPY[id])]).toEqual([id, false])
    }
  })

  // omad-8c50i.55: Add a client by its folder is typed in its row. Each typed row by its
  // kind: what its empty box shows, the sentence under it, its button and that button's
  // name, and the sheet's foot line while the box is open. A value is saved and Esc keeps
  // the one before; a folder is added, and Esc has nothing before to keep.
  test("a typed row by its kind: placeholder, sentence, button and foot line", () => {
    const targets = [{ "id": "retail", "displayName": "My main", "missing": false, "isDefault": true }]
    const clients = M.clientSettingRows(targets)
    const save = "Enter to save · Esc keeps the one before"
    const cases = [
      { row: M.panelSettingRows({}).find((r) => r.key === "binary"), kind: "path", placeholder: "the one on your PATH",
        help: "Type a full path, then Enter. Esc keeps the one before.", button: "Save", named: "Save omaddons binary", keys: save },
      { row: clients.find((r) => r.key === "name:retail"), kind: "name", placeholder: "the built-in name",
        help: "Type its name, then Enter. Empty brings back the built-in name, and Esc keeps this one.",
        button: "Save", named: "Save My main", keys: save },
      { row: clients.find((r) => r.key === "add"), kind: "folder", placeholder: "~/Games/World of Warcraft",
        help: "The game's folder, with Wow.exe (or WowClassic.exe) and its Interface folder in it, or the one above _retail_ and _classic_. "
          + "Type it from / or ~/, then Enter.",
        button: "Add", named: "Add a client by its folder", keys: "Enter to add · Esc closes the box" },
    ]
    for (const c of cases) {
      expect([c.row.key, c.row.kind, M.editPlaceholder(c.row), M.editHelp(c.row), M.editButton(c.row), M.editKeys(c.row)])
        .toEqual([c.row.key, c.kind, c.placeholder, c.help, { text: c.button, name: c.named }, c.keys])
    }
    // Where Browse is offered (omad-8c50i.70), the folder's foot line names Ctrl+O; no
    // other row's does.
    expect(cases.map((c) => M.editKeys(c.row, true))).toEqual([save, save, "Enter to add · Ctrl+O to browse · Esc closes the box"])
    // No row (its client gone in a refresh): the saving words, naming nothing.
    expect([M.editButton(null), M.editKeys(null)]).toEqual([{ text: "Save", name: "Save " }, save])
    // The folder row's box is the welcome card's page's: the same example, the same button.
    expect([M.editPlaceholder(cases[2].row), M.editButton(cases[2].row).text])
      .toEqual([M.COPY["addclient.placeholder"], M.COPY["addclient.add"]])
  })

  test("a valid value is kept", () => {
    const s = { binary: "/usr/bin/omaddons", panelWidth: 600, autoCheck: "Off", refreshIntervalSec: 3600 }
    expect(M.setting(s, "binary")).toBe("/usr/bin/omaddons")
    expect(M.setting(s, "panelWidth")).toBe(600)
    expect(M.setting(s, "autoCheck")).toBe("Off")
    expect(M.setting(s, "refreshIntervalSec")).toBe(3600)
    expect(M.setting({ notifyErrors: false }, "notifyErrors")).toBe("Off")
  })

  test("missing, wrong-typed and out-of-range values fall back to the default", () => {
    for (const settings of [undefined, null, {}, { panelWidth: null }]) {
      expect(M.setting(settings, "panelWidth")).toBe(600)
    }
    expect(M.setting({ panelWidth: "640" }, "panelWidth")).toBe(600)
    expect(M.setting({ panelWidth: 399 }, "panelWidth")).toBe(600)
    expect(M.setting({ panelWidth: 801 }, "panelWidth")).toBe(600)
    expect(M.setting({ panelWidth: 540.5 }, "panelWidth")).toBe(600)
    expect(M.setting({ refreshIntervalSec: 29 }, "refreshIntervalSec")).toBe(300)
    expect(M.setting({ autoCheck: "yes" }, "autoCheck")).toBe("On")
    expect(M.setting({ autoCheck: 1 }, "autoCheck")).toBe("On")
    // A bare name would be looked up on PATH.
    expect(M.setting({ binary: "omaddons" }, "binary")).toBe("")
    expect(M.setting({ binary: 42 }, "binary")).toBe("")
    expect(M.setting({}, "nosuch")).toBeUndefined()
  })

  test("intSetting and boolSetting take explicit defaults", () => {
    expect(M.intSetting({ panelWidth: 700 }, "panelWidth", 540, 400, 800)).toBe(700)
    expect(M.intSetting({ panelWidth: 900 }, "panelWidth", 540, 400, 800)).toBe(540)
    expect(M.intSetting({}, "panelWidth", 540, 400, 800)).toBe(540)
    expect(M.boolSetting({ notifyErrors: "Off" }, "notifyErrors", true)).toBe(false)
    expect(M.boolSetting({ notifyErrors: true }, "notifyErrors", false)).toBe(true)
    expect(M.boolSetting({ notifyErrors: "maybe" }, "notifyErrors", true)).toBe(true)
  })

  test("the UI-only constants are pinned", () => {
    expect(M.WIDGET_LOCAL_DEADLINE_SEC).toBe(20)
    expect(M.WIDGET_KILL_GRACE_SEC).toBe(5)
    expect(M.WIDGET_STREAM_GRACE_SEC).toBe(2)
    expect(M.WIDGET_EXPLAIN_INSTANCES_MAX).toBe(5)
    expect(M.WIDGET_EXPLAIN_EVIDENCE_MAX).toBe(12)
  })
})

// --------------------------------------------------------------------- argv

const HOSTILE = [
  "name with spaces",
  "!bang",
  "$(rm -rf ~)",
  "a;b && c",
  "-x",
  "--json",
  "--target=evil",
  "--",
  "$&$1",
  "ünïcødé Ä 魔兽",
  "'quoted\"",
]
const BENIGN = {
  target: "retail",
  addon: "DBM",
  ref: "gh:o/foo",
  query: "damage meter",
  backup: "01M6QZ0000000000000000000A",
  fm: "fm-secrets-credential-file-mode",
  path: "/home/fixture/Games/World of Warcraft",
  run: "01M8Q2VA7K3N5P8R1T4W6X9Y0Z",
  value: "daily-copy",
  name: "My main",
  version: "v12.1.0-beta.2",
  channel: "beta",
  release_id: "wowace:bug-grabber@v12.1.1",
  revision: "1402",
  folder: "DBM-Core",
}

// What a template needs beyond its slots to build: a planned template builds as its
// preview (its Yes is its plan's apply), a bound one (a `bind` preview, G2) with its
// view's token.
function runOpts(name) {
  const t = M.COMMANDS[name]
  if (t.preview === "bind") return opts({ token: TOKEN })
  if (t.preview) return opts(withInput(name, { preview: true }))
  if (t.bind || M.CLI_PATHS[M.templateShape(name).path].destructive) return opts({ token: TOKEN })
  return opts()
}

// A pasted addon list (1n2p.37), as `export` writes one.
const LIST = "# omaddons addon list\nschema_version = \"1.0\"\n\n[[family.mainline.addon]]\nname = \"DBM\"\nref = \"gh:o/dbm\"\n"

// `extra` with the pasted list a template that takes one on standard input needs.
function withInput(name, extra) {
  return M.COMMANDS[name].stdin ? Object.assign({ stdin: LIST }, extra) : extra
}

// The templates whose real run is refused: they run as their preview, then apply.
const PREVIEWED = ["adopt_all", "adopt_folder", "adopt_target", "install", "install_version", "prune_backup", "reinstall", "remove", "restore", "restore_addon", "skip_release", "skip_release_rev", "sync_all", "sync_target", "undo_run", "undo_run_target", "unskip_release", "unskip_release_rev", "update_addon", "update_all", "update_all_auto", "update_channel", "update_target"]
// The templates bound to their preview's token (G2): their real run needs it.
const BOUND_PREVIEWS = ["doctor_fix", "doctor_fix_target"]

function benignSlots(name) {
  return Object.fromEntries(M.templateShape(name).slots.map((s) => [s, BENIGN[s]]))
}

describe("buildArgv", () => {
  test("puts the standard flags right after the binary", () => {
    const built = M.buildArgv("update_addon", { target: "retail", addon: "DBM" }, opts({ label: "Update", preview: true }))
    expect(built.argv).toEqual([
      BINARY, "--json", "--actor", "widget", "--reason", "Update (bar widget)", "--progress", "json", "--dry-run",
      "update", "-t", "retail", "--", "DBM",
    ])
    // No environment: the child inherits the session's (omad-widget-plugin-3bcbh.3).
    expect(Object.keys(built)).toEqual(["argv"])
    expect(Object.keys(M.cliArgv(["omaddons", "list"], opts()))).toEqual(["argv"])
    // `omaddons` through PATH builds too, as argv[0] as it is.
    expect(M.buildArgv("update_all", {}, opts({ preview: true, binary: "omaddons" })).argv[0]).toBe("omaddons")
  })

  test("--progress json goes on mutations and every read that asks the sources", () => {
    const cases = [
      ["check", {}, true],
      ["search", { target: "retail", query: "x" }, true],
      ["search_all", { query: "x" }, true],
      ["changelog", { target: "retail", addon: "DBM" }, true],
      ["status", {}, false],
      ["list", {}, false],
      ["errors", {}, false],
      ["backups", {}, false],
    ]
    for (const [name, slots, progress] of cases) {
      expect([name, M.buildArgv(name, slots, opts()).argv.includes("--progress")]).toEqual([name, progress])
    }
    const cli = (argv) => M.cliArgv(argv, opts()).argv.includes("--progress")
    expect([cli(["omaddons", "outdated"]), cli(["omaddons", "search", "dbm"]), cli(["omaddons", "info", "--changelog", "dbm"]),
      cli(["omaddons", "info", "dbm"]), cli(["omaddons", "list", "-v"])]).toEqual([true, true, true, false, false])
  })

  test("a preview adds --dry-run, a bound run its token", () => {
    const slots = { target: "retail", addon: "Baz" }
    const preview = M.buildArgv("remove", slots, opts({ preview: true })).argv
    expect(preview.slice(0, 9)).toEqual([BINARY, "--json", "--actor", "widget", "--reason", "Test (bar widget)", "--progress", "json", "--dry-run"])
    const run = M.buildArgv("dismiss_errors", { target: "retail" }, opts({ token: TOKEN })).argv
    expect(run.slice(8, 10)).toEqual(["--if-match", TOKEN])
    expect(run).not.toContain("--dry-run")
  })

  test("buildArgv refuses a previewed template's real run", () => {
    expect(Object.keys(M.COMMANDS).filter((name) => ["match", "confirm"].includes(M.COMMANDS[name].preview)).sort()).toEqual(PREVIEWED)
    expect(Object.keys(M.COMMANDS).filter((name) => M.COMMANDS[name].preview === "bind").sort()).toEqual(BOUND_PREVIEWS)
    // A bound preview's real run needs its token, and its preview none.
    for (const name of BOUND_PREVIEWS) {
      expect([name, reasonOf(() => M.buildArgv(name, benignSlots(name), opts()))]).toEqual([name, "token_required"])
      expect([name, reasonOf(() => M.buildArgv(name, benignSlots(name), opts({ confirmed: true })))]).toEqual([name, "token_required"])
      expect([name, reasonOf(() => M.buildArgv(name, benignSlots(name), opts({ preview: true, token: TOKEN })))]).toEqual([name, "token_in_preview"])
      expect([name, M.buildArgv(name, benignSlots(name), opts({ preview: true })).argv.includes("--dry-run")]).toEqual([name, true])
    }
    for (const name of PREVIEWED) {
      for (const extra of [{}, { confirmed: true }, { token: TOKEN }]) {
        expect([name, extra, reasonOf(() => M.buildArgv(name, benignSlots(name), opts(withInput(name, extra))))]).toEqual([name, extra, "preview_required"])
      }
      expect([name, M.buildArgv(name, benignSlots(name), opts(withInput(name, { preview: true }))).argv.includes("--dry-run")]).toEqual([name, true])
    }
  })

  test("refuses what the templates do not allow", () => {
    const remove = { target: "retail", addon: "Baz" }
    const dismiss = { target: "retail" }
    expect(reasonOf(() => M.buildArgv("remove", remove, opts()))).toBe("preview_required")
    expect(reasonOf(() => M.buildArgv("remove", remove, opts({ confirmed: true })))).toBe("preview_required")
    expect(reasonOf(() => M.buildArgv("dismiss_errors", dismiss, opts({ token: "pc1:abc" })))).toBe("bad_token")
    expect(reasonOf(() => M.buildArgv("dismiss_errors", dismiss, opts({ token: TOKEN.toUpperCase() })))).toBe("bad_token")
    expect(reasonOf(() => M.buildArgv("dismiss_errors", dismiss, opts()))).toBe("token_required")
    expect(reasonOf(() => M.buildArgv("remove", remove, opts({ preview: true, token: TOKEN })))).toBe("token_in_preview")
    // `backup create` never binds (M4-D22).
    expect(reasonOf(() => M.buildArgv("backup_all", {}, opts({ token: TOKEN })))).toBe("token_not_bound")
    expect(reasonOf(() => M.buildArgv("nosuch", {}, opts()))).toBe("unknown_template")
    expect(reasonOf(() => M.buildArgv("update_target", {}, opts()))).toBe("unfilled_slot")
    expect(reasonOf(() => M.buildArgv("update_all", { target: "retail" }, opts()))).toBe("unknown_slot")
    expect(reasonOf(() => M.buildArgv("update_target", { target: "retail", evil: "x" }, opts()))).toBe("unknown_slot")
    expect(reasonOf(() => M.buildArgv("update_addon", { target: "retail", addon: "" }, opts()))).toBe("bad_value")
    expect(reasonOf(() => M.buildArgv("update_addon", { target: "retail", addon: "a\u0000b" }, opts()))).toBe("bad_value")
    // A bare name other than omaddons would go to PATH too; a relative path is refused.
    for (const binary of ["omaddons-dev", "bin/omaddons", "", null]) {
      expect(reasonOf(() => M.buildArgv("update_all", {}, opts({ preview: true, binary })))).toBe("bad_binary")
    }
    expect(reasonOf(() => M.buildArgv("update_all", {}, opts({ preview: true, label: "" })))).toBe("bad_label")
    expect(reasonOf(() => M.buildArgv("update_all", {}, opts({ preview: true, label: "a\nb" })))).toBe("bad_label")
  })

  // A client's name runs to 200 characters (the CLI keeps one that long): every action
  // the panel offers on such a client builds, its recorded reason one line of at most 120
  // characters ending in "…"; a label within the bound is recorded as it is.
  test("a client named at length: every action on it builds, its reason cut to the label's bound", () => {
    const long = "R".repeat(200)
    const targets = [{ id: "retail", key: "01M5JHFF37RESHT6QWM5BT2SXW", displayName: long, issues: [] },
      { id: "era", key: "01M5JHFF37RESHT6QWM5BT2SXX", displayName: "Classic Era", issues: [] }]
    const rows = M.clientSettingRows(targets)
    const backup = "01M8Q2ZZZZZZZZZZZZZZZZZZZY"
    const asked = [
      ["rename", M.clientNameRequest(rows.find((r) => r.key === "name:retail"), "Retail")],
      ["U", M.updateRequest("retail", [], targets)],
      ["Update {client}", M.groupUpdateRequest("retail", [], targets)],
      ["back up", M.backupRequest("retail", targets)],
      ["copy the list", M.exportRequest("retail", targets)],
      ["paste a list", Object.assign(M.syncRequest("retail", targets), { stdin: LIST })],
      ["restore all", M.restoreRequest("retail", backup, "", targets)],
      ["delete a backup", M.pruneRequest({ target: "retail", id: backup, at: "2100-01-01 00:00" }, targets)],
      ["the default", M.configRequest(rows.find((r) => r.key === "default"), 1, true)],
      ["take over", { template: "adopt_target", slots: { target: "retail" }, label: M.copy("installed.take_over.label", { client: long }) }],
    ]
    const reasonIn = (argv) => argv[argv.indexOf("--reason") + 1]
    for (const [what, request] of asked) {
      expect([what, request.label.indexOf(long) !== -1]).toEqual([what, true]) // ubs:ignore — a label's text, not a secret
      const built = M.buildArgv(request.template, request.slots, opts({ label: request.label, preview: true, stdin: request.stdin }))
      const reason = reasonIn(built.argv)
      expect([what, reason.length, reason]).toEqual([what, 120 + " (bar widget)".length, request.label.slice(0, 119) + "… (bar widget)"])
    }
    // Forget runs the CLI's own argv.
    const forget = M.cliArgv(["omaddons", "targets", "rm", "retail"], opts({ label: "Forget " + M.heroTitle(targets, "retail"), preview: true }))
    expect(reasonIn(forget.argv)).toBe(("Forget " + long).slice(0, 119) + "… (bar widget)")
    // Within the bound, as it is; past it by one, cut; a second line is still refused.
    const recorded = (label) => reasonIn(M.buildArgv("backup_all", {}, opts({ label })).argv)
    expect(recorded("x".repeat(120))).toBe("x".repeat(120) + " (bar widget)")
    expect(recorded("x".repeat(121))).toBe("x".repeat(119) + "… (bar widget)")
    expect(reasonOf(() => recorded("x".repeat(130) + "\nmore"))).toBe("bad_label")
  })

  test("a bad {target} is refused", () => {
    for (const target of ["-t", "--json", "re tail", "retail;rm", "ünï", "", ".hidden"]) {
      expect(reasonOf(() => M.buildArgv("update_target", { target }, opts()))).toBe(target === "" ? "bad_value" : "bad_target")
    }
    // Ids and keys pass.
    expect(M.buildArgv("update_target", { target: "01M5JHFF37RESHT6QWM5BT2SXW" }, opts({ preview: true })).argv).toContain("01M5JHFF37RESHT6QWM5BT2SXW")
  })

  test("hostile values stay one argv element, after -- or in --opt=", () => {
    for (const name of Object.keys(M.COMMANDS)) {
      for (const slot of M.templateShape(name).slots) {
        if (slot === "target") continue
        // A failure-mode id has its own grammar: every hostile value is refused.
        if (slot === "fm") {
          for (const value of HOSTILE) {
            const slots = Object.assign(benignSlots(name), { fm: value })
            expect([name, value, reasonOf(() => M.buildArgv(name, slots, runOpts(name)))]).toEqual([name, value, "bad_fm"])
          }
          continue
        }
        // A setting's value has its own grammar (a word or number the settings sheet
        // offers, 1n2p.31): every hostile value is refused.
        if (slot === "value") {
          for (const value of HOSTILE) {
            const slots = Object.assign(benignSlots(name), { value })
            expect([name, value, reasonOf(() => M.buildArgv(name, slots, runOpts(name)))]).toEqual([name, value, "bad_setting"])
          }
          continue
        }
        // A release's version and a channel have their own grammars (a listed tag, one of
        // the CLI's channels: an addon page's Versions, 1n2p.24): every hostile value is
        // refused.
        if (slot === "version" || slot === "channel") {
          for (const value of HOSTILE) {
            const slots = Object.assign(benignSlots(name), { [slot]: value })
            expect([name, value, reasonOf(() => M.buildArgv(name, slots, runOpts(name)))]).toEqual([name, value, "bad_" + slot])
          }
          continue
        }
        // A release id and a revision have their own grammars (`<ref>@<tag>` and a u32's
        // digits: Skip this release and Offer again, RG-36): every hostile value is refused.
        if (slot === "release_id" || slot === "revision") {
          for (const value of HOSTILE) {
            const slots = Object.assign(benignSlots(name), { [slot]: value })
            const reason = slot === "release_id" ? "bad_release" : "bad_revision"
            expect([name, value, reasonOf(() => M.buildArgv(name, slots, runOpts(name)))]).toEqual([name, value, reason])
          }
          continue
        }
        // A run's id has its own grammar (a whole ULID, 1n2p.30): every hostile value is
        // refused.
        if (slot === "run") {
          for (const value of HOSTILE) {
            const slots = Object.assign(benignSlots(name), { run: value })
            expect([name, value, reasonOf(() => M.buildArgv(name, slots, runOpts(name)))]).toEqual([name, value, "bad_run"])
          }
          continue
        }
        // A client folder has its own grammar (absolute, one line, 1n2p.32): every
        // hostile value is refused, and the same value made absolute is one element after --.
        if (slot === "path") {
          for (const value of HOSTILE) {
            const slots = Object.assign(benignSlots(name), { path: value })
            expect([name, value, reasonOf(() => M.buildArgv(name, slots, runOpts(name)))]).toEqual([name, value, "bad_path"])
            const argv = M.buildArgv(name, Object.assign(benignSlots(name), { path: "/" + value }), runOpts(name)).argv
            expect(argv.slice(argv.indexOf("--") + 1)).toEqual(["/" + value])
          }
          continue
        }
        for (const value of HOSTILE) {
          const slots = Object.assign(benignSlots(name), { [slot]: value })
          const argv = M.buildArgv(name, slots, runOpts(name)).argv
          // An option slot is one element (`--addon=<value>`, even for "--json");
          // a positional comes after `--`.
          const optionPart = M.COMMANDS[name].argv.find((part) => part.endsWith("={" + slot + "}"))
          if (optionPart) {
            expect(argv).toContain(optionPart.replace("{" + slot + "}", () => value))
          } else {
            expect(argv.indexOf("--")).toBeGreaterThan(-1)
            expect(argv.lastIndexOf(value)).toBeGreaterThan(argv.indexOf("--"))
          }
        }
      }
    }
  })

  test("{query} in a mutating template, and malformed templates, are refused", () => {
    const planted = {
      query_mutation: { argv: ["update", "--", "{query}"], mutates: true },
      positional_first: { argv: ["update", "{addon}"], mutates: true },
      option_split: { argv: ["errors", "--addon", "{addon}"], mutates: false, lane: "local" },
      flag_after: { argv: ["update", "--", "{addon}", "--json"], mutates: true },
      owned_flag: { argv: ["status", "--json"], mutates: false, lane: "local" },
      no_path: { argv: ["frobnicate"], mutates: false, lane: "local" },
    }
    try {
      Object.assign(M.COMMANDS, planted)
      for (const name of Object.keys(planted)) expect(reasonOf(() => M.templateShape(name))).toBe("bad_template")
    } finally {
      for (const name of Object.keys(planted)) delete M.COMMANDS[name]
    }
  })

  test("a template table can be passed in place of COMMANDS", () => {
    const table = Object.assign({}, M.COMMANDS, {
      pin_silent: { argv: ["pin", "-t", "{target}", "--", "{addon}"], mutates: true, silent: true },
    })
    const built = M.buildArgv("pin_silent", { target: "retail", addon: "Baz" }, opts({ templates: table }))
    expect(built.argv.slice(-5)).toEqual(["pin", "-t", "retail", "--", "Baz"])
    expect(reasonOf(() => M.buildArgv("pin_silent", { target: "retail", addon: "Baz" }, opts()))).toBe("unknown_template")
    expect(M.COMMANDS.pin_silent).toBeUndefined()
  })

  test("every shipped template is well-formed and builds with benign slots", () => {
    for (const name of Object.keys(M.COMMANDS)) {
      const shape = M.templateShape(name)
      const t = M.COMMANDS[name]
      expect(M.CLI_PATHS[shape.path]).toBeDefined()
      // An export copies a set and writes nothing without `--write` (1n2p.37): a read.
      if (shape.path === "export") expect([name, t.mutates, t.argv.includes("--write")]).toEqual([name, false, false])
      else expect(t.mutates).toBe(M.CLI_PATHS[shape.path].mutates)
      // M4-D28: a preview template is on a plan-storing path, a destructive one asks
      // first, and the old confirm key is gone.
      expect([name, t.confirm]).toEqual([name, undefined])
      if (t.preview === "bind") expect([name, M.CLI_PATHS[shape.path].binds, M.storesPlan(shape.path)]).toEqual([name, true, false])
      else if (t.preview) expect([name, ["match", "confirm"].includes(t.preview), M.storesPlan(shape.path)]).toEqual([name, true, true])
      if (M.CLI_PATHS[shape.path].destructive) expect([name, t.preview]).toEqual([name, "confirm"])
      expect(M.buildArgv(name, benignSlots(name), runOpts(name)).argv[0]).toBe(BINARY)
    }
  })
})

// ---------------------------------------------------------- the classifier

// [argv, expected reason ("" when accepted), destructive]
const CLASSIFIER_TABLE = [
  [["omaddons", "targets"], "", false],
  [["omaddons", "install", "Baz", "-t", "retail", "--reinstall"], "", false],
  [["omaddons", "undo", "--run", "01M5JHFF8X0FXBT1K068DQKCHG"], "", true],
  [["omaddons", "help", "update"], "", false],
  // RG-52d: the automatic update's argv (RG-63 runs it as a preview, then its apply).
  [["omaddons", "update", "--auto", "-t", "retail"], "", false],
  [["omaddons", "targets", "rm", "retail"], "", true],
  [["omaddons", "remove", "-t", "retail", "--", "Foo"], "", true],
  [["omaddons", "remove", "--", "--json"], "", true],
  // A plan's apply runs only with the plan that offered it (M4-D28).
  [["omaddons", "apply", PLAN_ID], "apply_outside_plan", false],
  [["omaddons", "--actor", "agent", "update"], "widget_flag", false],
  [["omaddons", "status", "--json"], "widget_flag", false],
  [["omaddons", "update", "--reason=sneaky"], "widget_flag", false],
  [["omaddons", "remove", "--if-match", TOKEN, "--", "Foo"], "widget_flag", false],
  [["omaddons", "--progress", "none", "status"], "widget_flag", false],
  // G2: a repair runs only through the bound doctor_fix templates, its undo only through
  // undo's plan, and consent is a terminal's (M4-D38).
  [["omaddons", "doctor", "fix", "--only", "fm-x"], "own_flow_only", false],
  [["omaddons", "doctor", "fix", "--only", "fm-x", "-t", "retail", "--dry-run"], "own_flow_only", false],
  [["omaddons", "doctor", "undo", "2026-10-30T18-03-40Z__01M8S0000000000000000000000"], "own_flow_only", false],
  [["omaddons", "doctor", "fix", "--only", "fm-x", "-t", "retail", "--force", "--yes"], "consent_flag", false],
  [["omaddons", "install", "Foo", "-t", "retail", "--force"], "consent_flag", false],
  [["omaddons", "backup", "import", "x.tar", "--force"], "consent_flag", false],
  [["omaddons", "install", "--force=true", "Foo"], "consent_flag", false],
  [["omaddons", "remove", "--", "--force"], "consent_flag", false],
  [["omaddons", "doctor", "gc", "--before", "30d", "--dry-run"], "doctor_gc", false],
  [["omaddons", "doctor", "gc", "--before", "30d", "--yes"], "consent_flag", false],
  [["omaddons", "--yes", "status"], "consent_flag", false],
  [["omaddons", "doctor", "fix", "--if-match", TOKEN], "widget_flag", false],
  [["omaddons", "doctor", "explain", "fm-x", "-t", "retail"], "", false],
  [["omaddons", "doctor", "diagnose"], "", false],
  [["omaddons", "frobnicate"], "unknown_path", false],
  [["omaddons", "-t", "retail", "update"], "unknown_path", false],
  [["rm", "-rf", "/"], "not_omaddons", false],
  [["/usr/bin/omaddons", "status"], "not_omaddons", false],
  [["omaddons"], "malformed", false],
  [["omaddons", 7], "malformed", false],
]

describe("classifyCliArgv", () => {
  test("the table", () => {
    for (const [argv, reason, destructive] of CLASSIFIER_TABLE) {
      const verdict = M.classifyCliArgv(argv)
      expect([argv, verdict.ok, verdict.reason]).toEqual([argv, reason === "", reason])
      if (verdict.ok) expect([argv, verdict.destructive]).toEqual([argv, destructive])
    }
  })

  test("a destructive path runs only as a preview, then through its plan", () => {
    const argv = ["omaddons", "remove", "-t", "retail", "--", "Foo"]
    expect(reasonOf(() => M.cliArgv(argv, opts()))).toBe("destructive_without_preview")
    const preview = M.cliArgv(argv, opts({ preview: true })).argv
    expect(preview.slice(6, 9)).toEqual(["--progress", "json", "--dry-run"])
    // A plan-storing path confirms through its preview's apply, never a token (M4-D28).
    expect(reasonOf(() => M.cliArgv(argv, opts({ token: TOKEN })))).toBe("runs_through_apply")
    // targets rm binds and stores no plan (omad-launch-week-fixes-bmcx.2): its preview's
    // token runs it, and a bare confirmation does not.
    const rm = ["omaddons", "targets", "rm", "retail"]
    expect(reasonOf(() => M.cliArgv(rm, opts()))).toBe("destructive_without_preview")
    expect(reasonOf(() => M.cliArgv(rm, opts({ confirmed: true })))).toBe("destructive_without_preview")
    const rmBound = M.cliArgv(rm, opts({ token: TOKEN })).argv
    expect(rmBound.slice(-3)).toEqual(["targets", "rm", "retail"])
    expect(rmBound[rmBound.indexOf("--if-match") + 1]).toBe(TOKEN)
    // An argv that is a preview already gets no second --dry-run.
    const dry = M.cliArgv(["omaddons", "remove", "--dry-run", "--", "Foo"], opts()).argv
    expect(dry.filter((a) => a === "--dry-run").length).toBe(1)
    // A dry run's own alternative (it repeats --dry-run) previews; a token never confirms
    // it (backup restore stores a plan).
    const alt = ["omaddons", "backup", "restore", "01M", "-t", "retail", "--addon", "folder:WeakAuras", "--dry-run"]
    expect(M.cliArgv(alt, opts({ preview: true })).argv.filter((a) => a === "--dry-run").length).toBe(1)
    expect(reasonOf(() => M.cliArgv(alt, opts({ token: TOKEN })))).toBe("runs_through_apply")
    // Off the plan paths, a confirmed or bound run drops the alternative's --dry-run; a
    // "--dry-run" after -- is a positional and stays.
    const rmAlt = M.cliArgv(["omaddons", "targets", "rm", "retail", "--dry-run"], opts({ token: TOKEN })).argv
    expect(rmAlt).not.toContain("--dry-run")
    const bound = M.cliArgv(["omaddons", "errors", "dismiss", "-t", "retail", "--dry-run"], opts({ token: TOKEN })).argv
    expect([bound.includes("--dry-run"), bound.includes("--if-match")]).toEqual([false, true])
    const literal = M.cliArgv(["omaddons", "targets", "rm", "--", "--dry-run"], opts({ token: TOKEN })).argv
    expect(literal.slice(-2)).toEqual(["--", "--dry-run"])
  })

  test("cliArgv keeps tokens off plan paths", () => {
    table([
      ["remove", ["omaddons", "remove", "-t", "retail", "--", "Foo"], "runs_through_apply"],
      ["undo", ["omaddons", "undo", "--run", "01M5JHFF8X0FXBT1K068DQKCHG"], "runs_through_apply"],
      ["backup_restore", ["omaddons", "backup", "restore", "01M6Q2VA", "-t", "retail"], "runs_through_apply"],
      ["backup_prune", ["omaddons", "backup", "prune", "-t", "retail", "--", "01M6Q2VA"], "runs_through_apply"],
      ["update", ["omaddons", "update", "-t", "retail"], "runs_through_apply"],
      ["update_auto", ["omaddons", "update", "--auto", "-t", "retail"], "runs_through_apply"],
      ["errors_dismiss_builds", ["omaddons", "errors", "dismiss", "-t", "retail"], null],
    ], (argv) => reasonOf(() => M.cliArgv(argv, opts({ token: TOKEN }))))
  })

  // RG-34c: the rollback `errors` suggests (`skip --back --tx`) is a CLI argv like any
  // other: the widget previews it whole, and confirms it only through its plan's apply.
  test("cliArgv previews a suggested rollback and runs it through apply", () => {
    const argv = ["omaddons", "skip", "Foo", "--back", "--tx", "01M8Q2VA00000000000000000A", "-t", "retail"]
    const preview = M.cliArgv(argv, opts({ preview: true })).argv
    for (const word of argv.slice(1)) expect(preview).toContain(word)
    expect(preview).toContain("--dry-run")
    expect(reasonOf(() => M.cliArgv(argv, opts({ token: TOKEN })))).toBe("runs_through_apply")
    const labelled = ["omaddons", "skip", "Foo", "--back", "--to", "1.2", "-t", "retail"]
    expect(M.cliArgv(labelled, opts({ preview: true })).argv).toContain("--to")
  })

  test("the argv in real envelopes", () => {
    const attention = M.reduceStatus(fixture("status-attention"))
    const remediation = attention.targets[0].issues[0].remediation
    expect(remediation.runnable).toBe(true)
    expect(M.cliArgv(remediation.argv, opts()).argv.slice(-5)).toEqual(["install", "Baz", "-t", "retail", "--reinstall"])
    const undo = M.reduceStatus(fixture("status-after-update")).lastChange.undo
    expect([undo.runnable, undo.destructive]).toEqual([true, true])
    // plan_stale's fix repeats the widget's own --actor and --reason: text, never a button.
    const stale = fixture("remove-stale")
    expect(M.classifyCliArgv(stale.error.fix_argv).reason).toBe("widget_flag")
    expect(M.fixButtons(stale)).toEqual([])
    expect(M.fixButtons(fixture("failure")).map((b) => b.argv)).toEqual([["omaddons", "targets"]])
  })
})

// --------------------------------------------------------- compatibility

// omad-widget-plugin-3bcbh.4: the widget reads any 1.x from the minimum its manifest
// names (never below its compiled one), whatever omaddons' version.
describe("compatibility", () => {
  const env = fixture("status-updates")
  const at = (contract, extra) => Object.assign({}, env, { schema_version: contract }, extra || {})
  const manifest = JSON.parse(fs.readFileSync(path.join(__dirname, "..", "manifest.json"), "utf8"))

  test("the binary's envelope is compatible, from any tool version", () => {
    expect(M.envelopeOk(env)).toBe(true)
    expect(env.schema_version).toBe(M.CONTRACT_MIN)
    expect(M.compatible(env, M.CONTRACT_MIN)).toBe(true)
    expect(M.compatible(at("1.3", { tool_version: "9.9.9" }), M.CONTRACT_MIN)).toBe(true)
    // An outdated widget is status's business now, not the widget's.
    const outdated = JSON.parse(JSON.stringify(env))
    outdated.data.widget = { outdated: true }
    expect(M.compatible(outdated, M.CONTRACT_MIN)).toBe(true)
  })

  // 1.3: Versions installs with install --no-pin (omad-8c50i.87), which 1.2 lacks.
  test("1.2 is too old, 1.3 and 1.9 are read, 2.0 is too new", () => {
    const min = M.contractMin(manifest)
    expect(min).toBe("1.3")
    expect(["1.2", "1.3", "1.9", "2.0", "0.9", "1.10"].map((v) => [v, M.compatible(at(v), min)])).toEqual([
      ["1.2", false], ["1.3", true], ["1.9", true], ["2.0", false], ["0.9", false], ["1.10", true]])
    expect(M.incompatibleOf(at("1.2"), min)).toEqual({ kind: "too_old", theirs: "1.2", needs: "1.3" })
    expect(M.incompatibleOf(at("2.0"), min)).toEqual({ kind: "too_new", theirs: "2.0", needs: "1.3" })
    expect(M.incompatibleOf(at("0.9"), min).kind).toBe("too_old")
    // No contract this panel can read at all: the panel is the older one.
    for (const odd of ["", "1", "v1.2", "1.2.3", 12]) expect(M.incompatibleOf(at(odd), min)).toEqual({ kind: "too_new", theirs: "", needs: "1.3" })
    expect(M.incompatibleOf(at("1.9"), min)).toBeNull()
    expect(M.incompatibleText(at("1.2"), min)).toBe("omaddons is older than this panel needs")
    expect(M.incompatibleText(at("2.0"), min)).toBe("This panel is older than omaddons")
    expect(M.incompatibleText(env, min)).toBe("")
    expect(M.compatible({ ok: true }, min)).toBe(false)
  })

  test("the manifest's minimum raises the compiled one, never lowers it", () => {
    const named = (v) => ({ omaddons: { contract_min: v } })
    expect([M.contractMin(null), M.contractMin({}), M.contractMin({ omaddons: null }), M.contractMin(named("1.3"))]).toEqual(["1.3", "1.3", "1.3", "1.3"])
    expect(M.contractMin(named("1.5"))).toBe("1.5")
    // Lower, another major, or no version: the code's own minimum.
    for (const v of ["1.2", "1.1", "1.0", "0.9", "2.0", "x", 1.5, null]) expect([v, M.contractMin(named(v))]).toEqual([v, "1.3"])
    expect(M.compatible(at("1.4"), M.contractMin(named("1.5")))).toBe(false)
    expect(M.incompatibleOf(at("1.4"), M.contractMin(named("1.5")))).toEqual({ kind: "too_old", theirs: "1.4", needs: "1.5" })
    // A minimum that is no version is the compiled one.
    expect(M.incompatibleOf(at("1.1"), "nonsense").needs).toBe("1.3")
  })
})

// omad-widget-plugin-3bcbh.3: the widget finds omaddons, its environment and its doorbell
// by itself, from the setting, the session's PATH and what `status` names.
describe("finding omaddons", () => {
  const SHIM = "/home/fixture/.local/share/mise/installs/github-a44-io-omaddons/latest/omaddons"
  const MOVED = "/home/fixture/.local/share/mise/installs/github-a44-io-omaddons/0.4.0/omaddons"
  const answer = (version, widget) => ({ ok: true, schema_version: M.CONTRACT_MIN, tool_version: version, command: "status",
    data: { widget: widget === undefined ? { binary: SHIM, doorbell_dir: "/home/fixture/.cache/omaddons" } : widget } })

  test("the setting first, then the path an answer named, then omaddons through PATH", () => {
    const named = { reported: SHIM, refused: "", version: "0.3.0" }
    expect(M.binaryFor({}, M.emptyResolution())).toBe("omaddons")
    expect(M.binaryFor({}, named)).toBe(SHIM)
    expect(M.binaryFor({ binary: "/opt/dev/omaddons" }, named)).toBe("/opt/dev/omaddons")
    // A setting that is no absolute path is the default, as everywhere (setting()).
    expect(M.binaryFor({ binary: "omaddons-dev" }, named)).toBe(SHIM)
    // A resolution with a path no answer could name runs through PATH.
    for (const bad of ["relative/omaddons", "/a\nb", 7, null]) expect(M.binaryFor({}, { reported: bad })).toBe("omaddons")
    expect(M.binaryFor(null, null)).toBe("omaddons")
  })

  test("the first answer through PATH names the path every later run takes", () => {
    let r = M.resolutionAfterAnswer(M.emptyResolution(), answer("0.3.0"), "omaddons")
    expect(r).toEqual({ reported: SHIM, refused: "", version: "0.3.0" })
    // Answers through that path keep it, or move it where they say.
    expect(M.resolutionAfterAnswer(r, answer("0.3.0"), SHIM)).toEqual(r)
    r = M.resolutionAfterAnswer(r, answer("0.3.0", { binary: MOVED }), SHIM)
    expect(r.reported).toBe(MOVED)
    // An answer that names nothing (no Omarchy config directory, a failed status) keeps it.
    expect(M.resolutionAfterAnswer(r, answer("0.3.0", null), MOVED).reported).toBe(MOVED)
    expect(M.resolutionAfterAnswer(r, { ok: false, tool_version: "0.3.0" }, MOVED).reported).toBe(MOVED)
    // A path that is no absolute one line is never taken.
    for (const bad of ["omaddons", "relative/x", "/a\nb", "/" + "x".repeat(4096), 7]) {
      expect(M.resolutionAfterAnswer(M.emptyResolution(), answer("0.3.0", { binary: bad }), "omaddons").reported).toBe("")
    }
  })

  test("an answer from the setting's binary, or from a path no longer used, teaches nothing", () => {
    const r = { reported: SHIM, refused: "", version: "0.3.0" }
    expect(M.resolutionAfterAnswer(r, answer("0.9.0", { binary: "/opt/dev/omaddons" }), "/opt/dev/omaddons")).toEqual(r)
    expect(M.resolutionAfterAnswer(M.emptyResolution(), answer("0.3.0"), "/opt/dev/omaddons")).toEqual(M.emptyResolution())
  })

  test("another version answering sends the next run through PATH, which names its own", () => {
    let r = { reported: SHIM, refused: "", version: "0.3.0" }
    r = M.resolutionAfterAnswer(r, answer("0.4.0", { binary: MOVED }), SHIM)
    expect(r).toEqual({ reported: "", refused: "", version: "0.4.0" })
    expect(M.binaryFor({}, r)).toBe("omaddons")
    r = M.resolutionAfterAnswer(r, answer("0.4.0", { binary: MOVED }), "omaddons")
    expect(r).toEqual({ reported: MOVED, refused: "", version: "0.4.0" })
  })

  test("a named path that fails to start goes back to PATH once, and is not taken again", () => {
    const r = { reported: SHIM, refused: "", version: "0.3.0" }
    const back = M.resolutionAfterMissing(r, SHIM)
    expect(back).toEqual({ resolution: { reported: "", refused: SHIM, version: "0.3.0" }, retry: true })
    // PATH missing too, or the setting's path: nothing changes, and the card says so.
    expect(M.resolutionAfterMissing(back.resolution, "omaddons")).toEqual({ resolution: back.resolution, retry: false })
    expect(M.resolutionAfterMissing(r, "/opt/dev/omaddons")).toEqual({ resolution: r, retry: false })
    // PATH answers and names the path that failed: the runs stay on PATH.
    const stay = M.resolutionAfterAnswer(back.resolution, answer("0.3.0"), "omaddons")
    expect([stay.reported, M.binaryFor({}, stay)]).toEqual(["", "omaddons"])
    // It names another: that one is taken.
    expect(M.resolutionAfterAnswer(back.resolution, answer("0.3.0", { binary: MOVED }), "omaddons").reported).toBe(MOVED)
    // Another version answers: the failed path may be named again.
    expect(M.resolutionAfterAnswer(stay, answer("0.4.0"), "omaddons")).toEqual({ reported: SHIM, refused: "", version: "0.4.0" })
  })

  test("the doorbell rings where the last answer says", () => {
    expect(M.doorbellDirOf(answer("0.3.0"))).toBe("/home/fixture/.cache/omaddons")
    expect(M.doorbellDirOf(answer("0.3.0", null))).toBe("")
    expect(M.doorbellDirOf(answer("0.3.0", { doorbell_dir: "cache/omaddons" }))).toBe("")
    expect(M.doorbellDirOf(null)).toBe("")
  })

  test("the real status names both, as absolute paths", () => {
    const widget = fixture("status-updates").data.widget
    if (widget === null) return
    expect(M.reportedPath(widget.doorbell_dir)).toBe(widget.doorbell_dir)
    expect(widget.binary === null || M.reportedPath(widget.binary) === widget.binary).toBe(true)
  })

  test("the session's directories resolve as Paths::from_env does", () => {
    const env = (vars) => (name) => (Object.prototype.hasOwnProperty.call(vars, name) ? vars[name] : null)
    expect(M.sessionContext(env({ HOME: "/home/u" }))).toEqual({ HOME: "/home/u", XDG_CONFIG_HOME: "/home/u/.config",
      XDG_STATE_HOME: "/home/u/.local/state", XDG_CACHE_HOME: "/home/u/.cache", XDG_DATA_HOME: "/home/u/.local/share" })
    // Set and absolute: taken as is; relative or empty: the default below HOME.
    const set = M.sessionContext(env({ HOME: "/home/u/", XDG_CONFIG_HOME: "/cfg", XDG_STATE_HOME: "state", XDG_CACHE_HOME: "" }))
    expect([set.XDG_CONFIG_HOME, set.XDG_STATE_HOME, set.XDG_CACHE_HOME]).toEqual(["/cfg", "/home/u/.local/state", "/home/u/.cache"])
    expect(M.sessionContext(env({ HOME: "/" })).XDG_CACHE_HOME).toBe("/.cache")
    // No absolute HOME: omaddons refuses to run, and paths show as they are.
    for (const home of [null, "", "relative", 7]) expect(M.sessionContext(env({ HOME: home }))).toBeNull()
    expect(M.sessionContext(null)).toBeNull()
  })

  test("the widget's id is its manifest's", () => {
    const manifest = JSON.parse(fs.readFileSync(path.join(__dirname, "..", "manifest.json"), "utf8"))
    expect(M.PLUGIN_ID).toBe(manifest.id)
  })
})

// ------------------------------------------------------------ the scheduler

let nextId = 0
function req(fields) {
  nextId++
  return Object.assign({ id: nextId, contextGeneration: 1, target: "", resource: "status", kind: "data", priority: "user", selection: null }, fields)
}

describe("scheduler", () => {
  test("a late search for target A after a switch to B is dropped", () => {
    const a = req({ resource: "search", kind: "view", target: "retail", selection: { query: "dbm", target: "retail" } })
    const b = req({ resource: "search", kind: "view", target: "era", selection: { query: "dbm", target: "era" } })
    const current = { query: "dbm", target: "era" }
    expect(M.acceptResult(a, {}, current, 1)).toBe(false)
    expect(M.acceptResult(b, {}, current, 1)).toBe(true)
  })

  test("a doorbell flood leaves one queued status", () => {
    let q = M.emptyQueues()
    let replaced = 0
    for (let i = 0; i < 50; i++) {
      const r = M.enqueue(q, req({ resource: "status" }))
      q = r.queues
      if (r.replaced !== null) replaced++
    }
    expect(q.local.length).toBe(1)
    expect(replaced).toBe(49)
    expect(q.local[0].id).toBe(nextId)
  })

  test("a slow status loses to a newer one, and a newer one is never starved", () => {
    const slow = req({ resource: "status" })
    const fresh = req({ resource: "status" })
    let applied = {}
    expect(M.acceptResult(fresh, applied, null, 1)).toBe(true)
    applied = M.markApplied(applied, fresh)
    expect(M.acceptResult(slow, applied, null, 1)).toBe(false)
    // A result newer than the last applied applies though an even newer one is queued.
    const newer = req({ resource: "status" })
    req({ resource: "status" })
    expect(M.acceptResult(newer, applied, null, 1)).toBe(true)
  })

  test("a result from before a reinstall or context change is dropped", () => {
    expect(M.acceptResult(req({ contextGeneration: 1 }), {}, null, 2)).toBe(false)
    expect(M.acceptResult(req({ kind: "mutation", resource: "update_all", contextGeneration: 1 }), {}, null, 2)).toBe(false)
  })

  test("status jumps the local queue", () => {
    let q = M.emptyQueues()
    q = M.enqueue(q, req({ resource: "list" })).queues
    q = M.enqueue(q, req({ resource: "status" })).queues
    const next = M.nextRequest(q, {})
    expect(next.start.local.resource).toBe("status")
    expect(next.queues.local.map((r) => r.resource)).toEqual(["list"])
    expect(M.nextRequest(q, { local: true }).start.local).toBeNull()
  })

  // An open's quiet reads and its scan (1n2p.38) wait behind the reads someone waits on,
  // a background status included.
  test("background reads go last on the local lane", () => {
    let q = M.emptyQueues()
    q = M.enqueue(q, req({ resource: "errors", priority: "background" })).queues
    q = M.enqueue(q, req({ resource: "status", priority: "background" })).queues
    q = M.enqueue(q, req({ resource: "list" })).queues
    const order = []
    for (let next = M.nextRequest(q, {}); next.start.local; next = M.nextRequest(next.queues, {})) order.push(next.start.local.resource)
    expect(order).toEqual(["list", "errors", "status"])
    // A user's status still jumps everything.
    q = M.enqueue(M.emptyQueues(), req({ resource: "list", priority: "background" })).queues
    q = M.enqueue(q, req({ resource: "status" })).queues
    expect(M.nextRequest(q, {}).start.local.resource).toBe("status")
  })

  test("user mutations go before background ones; one background per key; one queued user", () => {
    let q = M.emptyQueues()
    const auto1 = req({ resource: "update_target", kind: "mutation", priority: "background", target: "retail" })
    const auto2 = req({ resource: "update_target", kind: "mutation", priority: "background", target: "retail" })
    const auto3 = req({ resource: "update_target", kind: "mutation", priority: "background", target: "era" })
    for (const r of [auto1, auto2, auto3]) q = M.enqueue(q, r).queues
    expect(q.mutation.map((r) => r.id)).toEqual([auto2.id, auto3.id])
    const user1 = req({ resource: "update_all", kind: "mutation" })
    const user2 = req({ resource: "pin", kind: "mutation", target: "retail" })
    q = M.enqueue(q, user1).queues
    const second = M.enqueue(q, user2)
    expect(second.replaced).toBe(user1.id)
    q = second.queues
    expect(q.mutation.filter((r) => r.priority === "user").map((r) => r.id)).toEqual([user2.id])
    expect(M.nextRequest(q, {}).start.mutation.id).toBe(user2.id)
    expect(M.nextRequest(q, { mutation: true }).start.mutation).toBeNull()
  })

  test("a newer cached status never downgrades a queued full one", () => {
    let q = M.emptyQueues()
    q = M.enqueue(q, req({ resource: "status", template: "status_full" })).queues
    const cached = req({ resource: "status", template: "status" })
    q = M.enqueue(q, cached).queues
    expect(q.local.map((r) => [r.id, r.template])).toEqual([[cached.id, "status_full"]])
    expect(cached.template).toBe("status")
    q = M.enqueue(M.emptyQueues(), req({ resource: "status", template: "status" })).queues
    q = M.enqueue(q, req({ resource: "status", template: "status_full" })).queues
    expect(q.local[0].template).toBe("status_full")
  })

  // omad-8c50i.54: the settings sheet's scan carries its ask through every merge, so the
  // sheet can tell when the scan it asked for answered, and stays the player's.
  test("a queued scan keeps the sheet's ask and the player's priority", () => {
    const full = (ask, priority, label) => req({ resource: "status", template: "status_full", scanAsk: ask, priority, label })
    const kept = (queued, incoming) => {
      const q = queued ? M.enqueue(M.emptyQueues(), queued).queues : M.emptyQueues()
      const r = M.enqueue(q, incoming)
      expect(r.queues.local.length).toBe(1)
      const k = r.queues.local[0]
      return [k.template, k.scanAsk, k.priority, k.label]
    }
    const CASES = [
      ["full ask 3 user, status background", full(3, "user", "Scan for clients"), req({ resource: "status", template: "status", priority: "background", label: "Refresh" }),
        ["status_full", 3, "user", "Scan for clients"]],
      ["full ask 3 background, full ask 4 user", full(3, "background", "Refresh"), full(4, "user", "Scan for clients"),
        ["status_full", 4, "user", "Scan for clients"]],
      ["status, full ask 5", req({ resource: "status", template: "status", label: "Refresh" }), full(5, "user", "Scan for clients"),
        ["status_full", 5, "user", "Scan for clients"]],
      ["nothing queued, full ask 6", null, full(6, "user", "Scan for clients"), ["status_full", 6, "user", "Scan for clients"]],
      ["full with no ask, status with none", full(undefined, "user", "Scan for clients"), req({ resource: "status", template: "status", priority: "user", label: "Refresh" }),
        ["status_full", undefined, "user", "Refresh"]],
    ]
    for (const [label, queued, incoming, expected] of CASES) expect([label, kept(queued, incoming)]).toEqual([label, expected])
  })

  test("the network lane holds four, and a newer search replaces a queued one", () => {
    let q = M.emptyQueues()
    q = M.enqueue(q, req({ resource: "search", kind: "view", target: "retail" })).queues
    const s2 = req({ resource: "search", kind: "view", target: "era" })
    q = M.enqueue(q, s2).queues
    expect(q.network.map((r) => r.id)).toEqual([s2.id])
    for (const target of ["a", "b", "c"]) q = M.enqueue(q, req({ resource: "changelog", kind: "view", target })).queues
    const full = M.enqueue(q, req({ resource: "check" }))
    expect([full.accepted, full.queues.network.length]).toEqual([false, 4])
    expect(M.laneOf(req({ resource: "check" }))).toBe("network")
    expect(M.laneOf(req({ resource: "update_all", kind: "mutation" }))).toBe("mutation")
  })

  // Two checks that meet in the queue are one check that serves both who asked
  // (omad-8lss5): the player's when either is (its label, so its failure is theirs to
  // see), marked `autoUpdate` when either is the background's (1n2p.36), under the newer
  // request's id.
  test("two checks that meet in the queue are one that serves both", () => {
    const players = () => req({ resource: "check", lane: "network", label: "Check now" })
    const backgrounds = () => req({ resource: "check", lane: "network", priority: "background", label: "Automatic update check" })
    const cases = [
      ["check_now_over_a_background_check", backgrounds(), players(), ["user", "Check now", true]],
      ["a_background_check_over_check_now", players(), backgrounds(), ["user", "Check now", true]],
      ["two_background_checks", backgrounds(), backgrounds(), ["background", "Automatic update check", true]],
      ["check_now_twice", players(), players(), ["user", "Check now", undefined]],
    ]
    for (const [name, queued, newer, want] of cases) {
      const r = M.enqueue(M.enqueue(M.emptyQueues(), queued).queues, newer)
      expect([name, r.accepted, r.replaced, r.queues.network.length]).toEqual([name, true, queued.id, 1])
      const one = r.queues.network[0]
      expect([name, one.id, one.priority, one.label, one.autoUpdate]).toEqual([name, newer.id].concat(want))
      // Neither request given is changed: the merged one is its own.
      expect([name, queued.autoUpdate, newer.autoUpdate]).toEqual([name, undefined, undefined])
    }
    // The mark stays through a third meeting, and only a check carries it.
    let q = M.enqueue(M.emptyQueues(), backgrounds()).queues
    q = M.enqueue(q, players()).queues
    q = M.enqueue(q, players()).queues
    expect([q.network[0].priority, q.network[0].autoUpdate]).toEqual(["user", true])
    q = M.enqueue(M.emptyQueues(), req({ resource: "list", priority: "background" })).queues
    q = M.enqueue(q, req({ resource: "list" })).queues
    expect(q.local[0].autoUpdate).toBeUndefined()
  })

  // A continuation carries on a preview (its plan, or the preview again): it goes first
  // and replaces nothing.
  const queuedChanges = () => {
    let q = M.emptyQueues()
    const user = req({ resource: "update_all", kind: "mutation" })
    const background = req({ resource: "backup_auto", kind: "mutation", priority: "background", target: "retail" })
    q = M.enqueue(q, background).queues
    q = M.enqueue(q, user).queues
    return { q, user, background }
  }

  test("continuation_goes_first", () => {
    const { q, user, background } = queuedChanges()
    const next = req({ resource: "update_addon", kind: "mutation", continuation: true })
    const r = M.enqueue(q, next)
    expect(["continuation_goes_first", r.accepted, r.queues.mutation.map((x) => x.id)])
      .toEqual(["continuation_goes_first", true, [next.id, background.id, user.id]])
  })

  test("continuation_replaces_nothing", () => {
    const { q, user } = queuedChanges()
    const r = M.enqueue(q, req({ resource: "update_all", kind: "mutation", continuation: true }))
    expect(["continuation_replaces_nothing", r.replaced, r.queues.mutation.some((x) => x.id === user.id)])
      .toEqual(["continuation_replaces_nothing", null, true])
    // Nor does a newer user request replace a queued continuation (decided in 7.1.2).
    const later = req({ resource: "pin", kind: "mutation", target: "retail" })
    const after = M.enqueue(r.queues, later)
    expect(["a_user_request_never_replaces_a_continuation", after.replaced, after.queues.mutation.filter((x) => x.continuation).length])
      .toEqual(["a_user_request_never_replaces_a_continuation", user.id, 1])
  })

  test("continuation_then_next_request_starts_it", () => {
    const { q } = queuedChanges()
    const next = req({ resource: "update_addon", kind: "mutation", continuation: true })
    const started = M.nextRequest(M.enqueue(q, next).queues, {})
    expect(["continuation_then_next_request_starts_it", started.start.mutation.id, started.queues.mutation.length])
      .toEqual(["continuation_then_next_request_starts_it", next.id, 2])
  })

  test("outcomeOf", () => {
    const ok = fixtureText("update.json")
    const min = M.CONTRACT_MIN
    // Another contract, never another tool version, is incompatible.
    const contract = (v) => JSON.stringify(Object.assign(JSON.parse(ok), { schema_version: v, tool_version: "9.9.9" }))
    expect(M.outcomeOf(0, false, "", false, false)).toBe("missing")
    expect(M.outcomeOf(0, true, ok, false, true)).toBe("cancelled")
    expect(M.outcomeOf(15, true, "", true, false)).toBe("timeout")
    expect(M.outcomeOf(0, true, "x".repeat(M.WIDGET_OUTPUT_MAX_BYTES + 1), false, false)).toBe("oversized")
    expect(M.outcomeOf(0, true, "é".repeat(M.WIDGET_OUTPUT_MAX_BYTES / 2 + 1), false, false)).toBe("oversized")
    expect(M.outcomeOf(9, true, "", false, false)).toBe("malformed")
    expect(M.outcomeOf(0, true, "{\"half\":", false, false)).toBe("malformed")
    expect(M.outcomeOf(0, true, contract("1.1"), false, false, min)).toBe("incompatible")
    expect(M.outcomeOf(0, true, contract("2.0"), false, false, min)).toBe("incompatible")
    expect(M.outcomeOf(0, true, contract("1.9"), false, false, min)).toBe("ok")
    expect(M.outcomeOf(3, true, fixtureText("failure.json"), false, false, min)).toBe("failed")
    expect(M.outcomeOf(0, true, ok, false, false, min)).toBe("ok")
  })
})

// --------------------------------------------------------------- reducers

describe("reduceStatus", () => {
  test("updates", () => {
    const model = M.reduceStatus(fixture("status-updates"))
    expect(model.failed).toBe(false)
    expect(model.summary.state).toBe("updates")
    expect(model.summary.updates.available).toBe(4)
    expect(model.targets.map((t) => t.id)).toEqual(["era", "retail"])
    expect(model.commands.map((c) => [c.action, c.runnable])).toEqual([["update", true], ["list_unmanaged", true]])
    expect(model.lastChange.unknown).toBe(false)
  })

  test("idle", () => {
    const model = M.reduceStatus(fixture("status-idle"))
    expect(model.summary.state).toBe("idle")
    expect(model.summary.issuesUrgent).toBe(0)
  })

  test("attention", () => {
    const model = M.reduceStatus(fixture("status-attention"))
    expect([model.summary.state, model.summary.issuesUrgent]).toEqual(["attention", 1])
    const issue = model.targets[0].issues[0]
    expect([issue.severity, issue.urgent, issue.addon]).toEqual(["P1", true, "Baz"])
  })

  test("the last change and its undo", () => {
    const model = M.reduceStatus(fixture("status-after-update"))
    // Clients by player name, never their ids (omad-8c50i.22).
    expect(model.lastChange.label).toBe("Undo update on Classic Era and Retail")
    expect(model.lastChange.undo.argv[1]).toBe("undo")
    // The binary says which way its undo goes (omad-8c50i.83): after an undo, a redo.
    const redo = JSON.parse(JSON.stringify(fixture("status-after-update")))
    redo.data.last_change.kind = "undo"
    redo.data.last_change.redo = true
    expect(M.reduceStatus(redo).lastChange.label).toBe("Redo on Classic Era and Retail")
  })

  // omad-8c50i.83: after an install, its undo and that undo's undo (a redo), Undo last
  // undoes the install again, as the real binary's status says; it is no redo.
  test("after a redo, Undo last undoes the change again", () => {
    const status = fixture("status-after-redo")
    const change = status.data.last_change
    expect([change.kind, change.redo, change.original.kind]).toEqual(["undo", false, "install"])
    const after = M.reduceStatus(status).lastChange
    expect([after.label, after.redo]).toEqual(["Undo install on Retail", false])
    // (case, last_change's own fields, the label)
    table([
      ["a redo", { redo: true }, "Redo on Retail"],
      ["the undo of a redo", { redo: false }, "Undo install on Retail"],
      // An older binary says neither, nor does one whose history lost the chain's first
      // line: an undo is taken for a redo, as before.
      ["an older binary", { redo: undefined, original: undefined }, "Redo on Retail"],
      ["the chain unknown", { redo: null, original: null }, "Redo on Retail"],
    ], (fields) => {
      const env = JSON.parse(JSON.stringify(status))
      Object.assign(env.data.last_change, fields)
      return M.reduceStatus(env).lastChange.label
    })
  })

  // omad-8c50i.22: every undoable kind in the undo sheet's words, never a raw kind or an id.
  test("the Undo button names each kind and the clients by player name", () => {
    const targets = [{ id: "retail", displayName: "Retail" }, { id: "era", displayName: "Classic Era" }]
    const label = (kind, ids, known) => M.lastChangeOf({ kind, targets: ids, undo: null }, "ok", known).label
    const rows = [
      ["install", "Undo install on Retail"], ["update", "Undo update on Retail"], ["remove", "Undo removal on Retail"],
      ["adopt", "Undo take-over on Retail"], ["sync", "Undo addon list on Retail"], ["pin", "Undo pin on Retail"],
      ["skip", "Undo skip on Retail"], ["restore", "Undo restore on Retail"], ["repair", "Undo repair on Retail"],
      ["undo", "Redo on Retail"], ["somethingnew", "Undo change on Retail"]
    ]
    for (const [kind, words] of rows) expect([kind, label(kind, ["retail"], targets)]).toEqual([kind, words])
    expect(label("update", ["era", "retail"], targets)).toBe("Undo update on Classic Era and Retail")
    expect([label("repair", [], targets), label("undo", [], targets)]).toEqual(["Undo repair", "Redo"])
    // A client status doesn't name keeps its id: the only name there is.
    expect(label("update", ["nosuch"], targets)).toBe("Undo update on nosuch")
    expect(label("update", ["era"], undefined)).toBe("Undo update on era")
    // The undo sheet and History say the same kinds.
    expect(M.changeWord("adopt")).toBe("take-over")
    expect([M.changeWord(""), M.changeWord("hasOwnProperty")]).toEqual(["change", "change"])
  })

  test("an unknown last change is unknown, never nothing to undo", () => {
    const env = JSON.parse(JSON.stringify(fixture("status-idle")))
    env.data.last_change = null
    env.data.last_change_state = "unknown"
    expect(M.reduceStatus(env).lastChange).toEqual({ unknown: true })
    env.data.last_change_state = "ok"
    expect(M.reduceStatus(env).lastChange).toBeNull()
  })

  test("blocks the binary does not report yet are unknown, not zero", () => {
    const env = JSON.parse(JSON.stringify(fixture("status-updates")))
    delete env.data.summary.errors
    delete env.data.targets[0].errors
    delete env.data.targets[0].backups
    const model = M.reduceStatus(env)
    expect(model.summary.errors).toBeNull()
    expect([model.targets[0].errors, model.targets[0].backups, model.widget]).toEqual([null, null, null])
  })

  test("the badge hides at 0 and caps at 99+", () => {
    expect([0, -1, null, undefined, 1, 4, 99, 100, 120].map(M.badgeText)).toEqual(["", "", "", "", "1", "4", "99", "99+", "99+"])
  })

  test("a failed status keeps nothing and is failed; no answer yet is not", () => {
    const model = M.reduceStatus(fixture("failure"))
    expect([model.failed, model.summary, model.targets.length]).toEqual([true, null, 0])
    expect(M.reduceStatus(null).failed).toBe(false)
    expect(M.reduceStatus(undefined).failed).toBe(false)
  })
})

// The first run (1n2p.32, design doc §6.4): the welcome card, and the path box's checks.
describe("first run", () => {
  const noClients = () => {
    const env = JSON.parse(JSON.stringify(fixture("status-idle")))
    env.data.targets = []
    env.data.summary.targets = 0
    return M.reduceStatus(env)
  }

  test("with no client on this computer, every view shows the welcome card and none says it is empty", () => {
    const model = noClients()
    const card = M.welcomeCard(model.summary, model.targets)
    expect(card).toEqual({ kind: "welcome", title: "No World of Warcraft here yet", sentence: M.COPY["welcome.sentence"],
      // No key presses either: no tooltip (omad-8c50i.46).
      buttons: [{ name: "rescan", text: "Scan again", tooltip: "" }, { name: "add", text: "Add a client folder", tooltip: "" }] })
    for (const view of M.VIEWS) {
      const s = M.viewState(view, { service: { summary: model.summary, targets: model.targets, phase: "ok" }, nowMs: NOW })
      expect([view, s.state, s.sentence, s.notices.map((n) => [n.kind, n.sentence, n.actions.map((a) => a.name)])])
        .toEqual([view, "welcome", "", [["welcome", "No World of Warcraft here yet", ["rescan", "add"]]]])
    }
    // A client here, or no answer yet: no welcome card.
    const some = M.reduceStatus(fixture("status-idle"))
    expect(M.welcomeCard(some.summary, some.targets)).toBeNull()
    expect(M.welcomeCard(null, [])).toBeNull()
    // Only a client gone from this computer counts as none.
    const gone = JSON.parse(JSON.stringify(fixture("status-idle")))
    gone.data.targets[0].missing = true
    const g = M.reduceStatus(gone)
    expect(M.welcomeCard(g.summary, g.targets).kind).toBe("welcome")
    // No sentence of the welcome card or the path box names an omaddons command line.
    const commandLine = /\bomaddons (install|update|remove|undo|status|targets|adopt|errors|backup|doctor|search|list|outdated|apply|config|omarchy)\b|(^|\s)--?[a-z]/
    for (const id of Object.keys(M.COPY).filter((k) => /^(welcome|addclient)\./.test(k))) {
      expect([id, commandLine.test(String(M.COPY[id]))]).toEqual([id, false])
    }
  })

  // omad-8c50i.15: Paste list needs a client to act on, Copy list a managed addon too;
  // with no client on this computer, Check for updates, U and b run nothing.
  test("the share buttons need a client on this computer in the scope", () => {
    const lists = M.reduceList(fixture("list"))
    const summary = { targets: 2 }
    const retail = { id: "retail" }
    const era = { id: "era" }
    const gone = { id: "wotlk", missing: true }
    const empty = { id: "cata" }
    const cases = [
      ["no list read", null, [retail], "", summary, { copy: false, paste: false }],
      ["no status yet: the list read alone", lists, [], "", null, { copy: true, paste: true }],
      ["no client", lists, [], "", summary, { copy: false, paste: false }],
      ["only a missing client", lists, [gone], "", summary, { copy: false, paste: false }],
      ["live clients with addons", lists, [retail, era], "", summary, { copy: true, paste: true }],
      ["one live client chosen", lists, [retail, era], "retail", summary, { copy: true, paste: true }],
      ["a live client with no managed addon", lists, [retail, empty], "cata", summary, { copy: false, paste: true }],
      ["a missing client chosen, another live", lists, [retail, gone], "wotlk", summary, { copy: false, paste: false }],
      ["All with one live and one missing", lists, [retail, gone], "", summary, { copy: true, paste: true }],
      ["clients listed, no summary: a missing one chosen", lists, [retail, gone], "wotlk", null, { copy: false, paste: false }],
      ["clients listed, no summary: only missing ones", lists, [gone], "", null, { copy: false, paste: false }],
    ]
    for (const [label, l, targets, filter, s, expected] of cases) {
      expect([label, M.shareButtons(l, targets, filter, s)]).toEqual([label, expected])
    }
    // The welcome card's state: no client, under All.
    const model = noClients()
    expect(M.noClient(model.summary, model.targets, "")).toBe(true)
    expect(M.noClient(model.summary, [gone], "")).toBe(true)
    expect(M.noClient(model.summary, [retail], "")).toBe(false)
    expect(M.noClient(null, [], "")).toBe(false)
    // A missing client chosen is the missing card's state, not this one.
    expect(M.noClient(model.summary, [gone], "wotlk")).toBe(false)
  })

  test("the path box takes a folder from / or ~/, one line, and says why when it cannot", () => {
    const home = CONTEXT.HOME
    const cases = [
      ["/home/fixture/Games/wow", "/home/fixture/Games/wow", ""],
      ["  /mnt/games/World of Warcraft  ", "/mnt/games/World of Warcraft", ""],
      ["~/Games/wow", home + "/Games/wow", ""],
      ["~", home, ""],
      ["/-t", "/-t", ""],
      ["", "", "Type the folder's path first."],
      ["   ", "", "Type the folder's path first."],
      ["Games/wow", "", "Type the whole path, from / or ~/."],
      ["~other/Games", "", "Type the whole path, from / or ~/."],
      ["-t", "", "Type the whole path, from / or ~/."],
      ["/a\nb", "", M.COPY["addclient.error.bad"]],
      ["/a\u0000b", "", M.COPY["addclient.error.bad"]],
      ["/" + "x".repeat(M.PATH_MAX_BYTES), "", M.COPY["addclient.error.bad"]],
    ]
    for (const [typed, path, error] of cases) {
      expect([typed, M.clientPath(typed, home)]).toEqual([typed, { path, error }])
    }
    // With no home known, "~" stays relative.
    expect(M.clientPath("~/Games", "").error).toBe("Type the whole path, from / or ~/.")
  })

  // omad-8c50i.55: a folder as a player is handed one. A file manager copies a location
  // (`file://`, percent-encoded), a terminal a quoted path, a guide a Windows path. The
  // first two are the folder; the third is a whole path of another computer, and is told
  // so in its own words. What comes out still passes every check the typed path does.
  test("the path box takes a folder as a file manager or a terminal copies it, and says what a Windows path is", () => {
    const home = CONTEXT.HOME
    const relative = "Type the whole path, from / or ~/."
    const bad = M.COPY["addclient.error.bad"]
    const windows = "That's a Windows path. Type where the game's folder is on Linux, inside Wine's drive_c folder."
    const cases = [
      // A file manager's copied location.
      ["file://" + home + "/Games/World%20of%20Warcraft", home + "/Games/World of Warcraft", ""],
      ["file://localhost/srv/wow", "/srv/wow", ""],
      ["FILE://LOCALHOST/srv/wow", "/srv/wow", ""],
      ["file:/srv/wow", "/srv/wow", ""],
      ["file:///srv/caf%C3%A9", "/srv/café", ""],
      // Another computer's folder, and escapes that decode to nothing.
      ["file://otherhost/srv/wow", "", bad],
      ["file:///srv/%E0%A4", "", bad],
      ["file:///srv/%ZZ", "", bad],
      // What it decodes to is checked as what is typed is.
      ["file:///srv/a%0Ab", "", bad],
      ["file:///srv/a%00b", "", bad],
      ["file:///" + "%78".repeat(M.PATH_MAX_BYTES), "", bad],
      ["file:///" + "%78".repeat(M.PATH_MAX_BYTES - 1), "/" + "x".repeat(M.PATH_MAX_BYTES - 1), ""],
      // No path after the host: nothing a folder is at.
      ["file://", "", relative],
      ["file://localhost", "", relative],
      // A terminal's quoted path, one pair of quotes, the same at both ends.
      ["'" + home + "/Games/WoW'", home + "/Games/WoW", ""],
      ["\"~/Games/WoW\"", home + "/Games/WoW", ""],
      ["'/srv/World of Warcraft'", "/srv/World of Warcraft", ""],
      ["  'file:///srv/wow'  ", "/srv/wow", ""],
      ["' /srv/wow '", "/srv/wow", ""],
      ["'unbalanced", "", relative],
      ["'/srv/wow\"", "", relative],
      ["''/srv/wow''", "", relative],
      ["''", "", "Type the folder's path first."],
      ["\"  \"", "", "Type the folder's path first."],
      ["'", "", relative],
      // A Windows path from a guide.
      ["C:\\Program Files (x86)\\World of Warcraft", "", windows],
      ["c:/Games/WoW", "", windows],
      ["\"D:\\Games\\World of Warcraft\"", "", windows],
      // Not a drive path: a relative one.
      ["C:", "", relative],
      ["C:Games", "", relative],
      ["wow:/Games", "", relative],
    ]
    for (const [typed, path, error] of cases) {
      expect([typed, M.clientPath(typed, home)]).toEqual([typed, { path, error }])
    }
    // Whatever was taken, the path a `targets add` gets is one buildArgv takes as its slot,
    // after `--`: clientPath is no way past the slot's own check.
    for (const [typed, path] of cases.filter((c) => c[2] === "")) {
      const argv = M.buildArgv("targets_add", { path }, opts({ label: "Add a client" })).argv
      expect([typed, argv.slice(argv.indexOf("targets"))]).toEqual([typed, ["targets", "add", "--", path]])
    }
    // The new sentences name no omaddons command line (the sweep below reads addclient.*).
    expect([M.COPY["addclient.error.windows"], M.COPY["addclient.field"]]).toEqual([windows, "The game's folder"])
  })

  test("over the binary's envelopes: no client, an add refused, then an add the scan lists", () => {
    const none = M.reduceStatus(fixture("status-none"))
    expect(M.welcomeCard(none.summary, none.targets).kind).toBe("welcome")
    expect(fixture("targets-add-none").error.code).toBe("target_not_found")
    expect(M.resultLine(fixture("targets-add"), CONTEXT, [])).toBe("Added Wrath 3.3.5a private server")
    const again = JSON.parse(JSON.stringify(fixture("targets-add")))
    again.data.changed = false
    expect(M.resultLine(again, CONTEXT, [])).toBe("Nothing new to add: omaddons knows this client already")
    const added = M.reduceStatus(fixture("status-added"))
    expect(added.targets.map((t) => [t.displayName, t.missing])).toEqual([["Wrath 3.3.5a private server", false]])
    expect(M.welcomeCard(added.summary, added.targets)).toBeNull()
  })

  test("Updates and Addons offer the addons already there over the binary's take-over scene (omad-8c50i.39)", () => {
    const adoptable = M.reduceStatus(fixture("status-adoptable"))
    const offer = M.takeOverOffer(adoptable.targets, "")
    expect([offer.clients.map((t) => t.id), offer.n, offer.addons]).toEqual([["retail"], 2, true])
    expect(M.takeOverOffer(adoptable.targets, "retail").clients.map((t) => t.id)).toEqual(["retail"])
    expect(M.takeOverOffer([], "")).toBeNull()
    // Folders nothing identifies: no offer, whose take-over would find nothing (omad-3oru).
    expect(M.takeOverOffer(adoptable.targets.map((t) => Object.assign({}, t, { adoptable: 0 })), "")).toBeNull()
    const service = { targets: adoptable.targets, lists: M.reduceList(fixture("list-adoptable")), reading: [], outcomes: {} }
    for (const name of ["updates", "installed"]) {
      const view = M.viewState(name, { service, filter: "", rows: 0, allRows: 0, nowMs: NOW })
      expect([name, view.state, view.sentence, view.actions.map((a) => a.name)]).toEqual([name, "empty",
        "No addons managed on Retail yet. omaddons can manage the 2 addons already there safely as they are and nothing will be "
          + "reinstalled or moved in the process.", ["see_take_over", "not_now"]])
    }
    expect(M.managesNone(adoptable.targets, "")).toBe(true)
    // Once an addon is managed there, nothing is offered and the usual states come back.
    const adopted = M.reduceStatus(fixture("status-adopted"))
    expect(M.managesNone(adopted.targets, "")).toBe(false)
    expect(M.takeOverOffer(adopted.targets, "")).toBeNull()
  })

  test("the Issues suggestion counts the addons a take-over adopts, or folders from a binary that cannot (omad-8c50i.8)", () => {
    // The QA scene: DBM's 8 folders and WeakAuras' 5 are 2 addons.
    const raw = (counts) => {
      const env = JSON.parse(JSON.stringify(fixture("status-adoptable")))
      const t = env.data.targets[0]
      t.adoptable = counts.adoptable
      if (counts.addons === undefined) delete t.adoptable_addons
      else t.adoptable_addons = counts.addons
      return M.reduceStatus(env)
    }
    const told = (status) => M.suggestionText("adopt", M.argvParts(["omaddons", "adopt", "-t", "retail"]), status.targets)
    const qa = raw({ adoptable: 13, addons: 2 })
    expect(M.takeOverCount(M.targetById(qa.targets, "retail"))).toEqual({ n: 2, addons: true })
    expect(told(qa)).toBe("2 addons on Retail were installed by hand or by another addon manager.")
    expect(told(raw({ adoptable: 3, addons: 1 }))).toBe("1 addon on Retail was installed by hand or by another addon manager.")
    // A binary without `adoptable_addons`: the folders `adoptable` counts, never called addons.
    const older = raw({ adoptable: 13 })
    expect(M.takeOverCount(M.targetById(older.targets, "retail"))).toEqual({ n: 13, addons: false })
    expect(told(older)).toBe("13 folders on Retail were installed by hand or by another addon manager.")
    // No colon (omad-8c50i.13).
    for (const text of [told(qa), told(older)]) expect(text).not.toContain(":")
    expect(M.takeOverCount(null)).toEqual({ n: 0, addons: false })
  })

  // omad-8c50i.38: no first-run card. Each take-over `status` recommends is its own row in
  // Issues' Suggested: one per client when it names each (a client of the selection
  // cannot be read, or an omaddons from before omad-take-over-follow-ups-hh9z7.1 folded
  // them into one bare `adopt`); BugGrabber is the Errors view's (omad-8c50i.20) and the
  // key tip Issues' (omad-8c50i.21).
  test("no card above the views makes a first-run offer: each client's take-over is its own suggestion in Issues", () => {
    expect(M.onboardingCard).toBeUndefined()
    expect(M.needsCaptureRead).toBeUndefined()
    expect(Object.keys(M.COPY).filter((id) => /^onboard\./.test(id))).toEqual([])
    // Every client of the clients fixture holds addons to take over and manages none.
    const env = JSON.parse(JSON.stringify(fixture("status-clients")))
    const live = env.data.targets.filter((t) => t.missing !== true)
    expect(live.length).toBeGreaterThan(2)
    for (const t of env.data.targets) {
      t.adoptable = 2
      t.adoptable_addons = 1
      t.issues = []
    }
    env.commands = live.map((t) => {
      const argv = ["omaddons", "adopt", "-t", t.id]
      return { action: "adopt", argv, command: argv.join(" "), runnable: true, terminal: false }
    })
    const status = M.reduceStatus(env, NOW)
    const rows = M.issueRows(M.issueSections(status.targets, [], "", [], status.commands))
    expect(rows.map((r) => [r.kind, r.target, r.go])).toEqual(live.map((t) => ["suggestion", t.id, { kind: "adopt", view: "installed", target: t.id }]))
    expect(rows.map((r) => r.title)).toEqual(live.map((t) =>
      "1 addon on " + M.sheetClient(status.targets, t.id, "") + " was installed by hand or by another addon manager."))
    // The Errors view's section still offers BugGrabber where nothing records Lua errors.
    const errs = M.reduceStatus(fixture("status-errors"))
    const era = M.errorSections(M.reduceErrors(fixture("errors")), errs.targets, "", Date.parse("2100-01-01T00:00:00Z")).find((s) => s.target === "era")
    expect([era.capture.text, era.capture.action.argv]).toEqual(["Lua errors aren't recorded on Classic Era: install BugGrabber to record them.",
      ["omaddons", "install", "buggrabber", "-t", "era"]])
  })

  test("targets add takes only an absolute path, after --", () => {
    const built = M.buildArgv("targets_add", { path: "/home/fixture/Games/World of Warcraft" }, opts())
    expect(built.argv.slice(-4)).toEqual(["targets", "add", "--", "/home/fixture/Games/World of Warcraft"])
    for (const path of ["Games/wow", "-t", "--force", "/a\nb", "/" + "y".repeat(M.PATH_MAX_BYTES)]) {
      expect([path, reasonOf(() => M.buildArgv("targets_add", { path }, opts()))]).toEqual([path, "bad_path"])
    }
    expect(reasonOf(() => M.buildArgv("targets_add", { path: "" }, opts()))).toBe("bad_value")
  })
})

// Failures and recovery (1n2p.34, design doc §6.4): the cards, their details, the
// retries and an interrupted change, over envelopes the binary wrote.
describe("failures and recovery", () => {
  const FACTS = {
    label: "Refresh", outcome: "malformed", exitCode: 101,
    argv: ["/home/fixture/.cargo/bin/omaddons", "--json", "status", "--cached", "--reason", "two words"],
    tail: Array.from({ length: 15 }, (_, i) => "line " + i + " at /home/fixture/.config/omaddons/config.toml"),
  }
  const INFO = { binary: "/home/fixture/.cargo/bin/omaddons", home: "/home/fixture", mine: "0.1.0", deadlineSec: 20, nowMs: NOW }

  test("retries come at 5 s, 15 s, then every 60 s", () => {
    expect([0, 1, 2, 3, 9, -1, null].map((s) => M.retryDelayMs(s))).toEqual([5000, 15000, 60000, 60000, 60000, 5000, 5000])
    expect([0, 1, 2].map((s) => M.retryDelayMs(s, [30, 60]))).toEqual([30, 60, 60])
  })

  test("another contract is typed: omaddons too old for the panel, or the panel too old for omaddons", () => {
    const other = JSON.parse(JSON.stringify(fixture("status-idle")))
    other.tool_version = "9.9.9"
    expect(M.incompatibleOf(other, M.CONTRACT_MIN)).toBeNull()
    expect(M.incompatibleOf({ nonsense: true }, M.CONTRACT_MIN)).toEqual({ kind: "too_new", theirs: "", needs: M.CONTRACT_MIN })
    const major = JSON.parse(JSON.stringify(fixture("status-idle")))
    major.schema_version = "2.0"
    expect(M.incompatibleOf(major, M.CONTRACT_MIN).kind).toBe("too_new")
    major.schema_version = "1.1"
    expect(M.incompatibleOf(major, M.CONTRACT_MIN).kind).toBe("too_old")
  })

  test("the details say what ran and how it ended, with the home as ~ and the binary as omaddons", () => {
    const text = M.failureDetails(FACTS, CONTEXT, "0.1.0")
    const lines = text.split("\n")
    expect(lines.slice(0, 5)).toEqual([
      "What: Refresh",
      'Command: omaddons --json status --cached --reason "two words"',
      "Ended: an answer the panel can't read, exit code 101",
      "Panel: omaddons 0.1.0",
      "Last output:",
    ])
    // The last 12 lines of the child's output, and no path of the home spelled out.
    expect(lines.slice(5)).toEqual(FACTS.tail.slice(-12).map((l) => "  " + l.replace("/home/fixture", "~")))
    expect(text).not.toContain("/home/fixture")
    // Nothing from the environment beyond the home: no other context value appears.
    for (const value of Object.values(CONTEXT)) if (value !== CONTEXT.HOME) expect(text).not.toContain(value)
    const killed = M.failureDetails({ label: "Check now", outcome: "stuck", argv: [], tail: [] }, CONTEXT, "")
    expect(killed.split("\n")).toEqual(["What: Check now", "Ended: still running after SIGKILL, let go, no exit code", "Panel: omaddons unknown"])
    expect(M.failureDetails(null, null, null).split("\n")[0]).toBe("What: unknown")
  })

  test("a request with no envelope says what happened in words", () => {
    expect(["timeout", "malformed", "oversized", "cancelled", "stuck", "missing", "weird"].map((o) => M.failureWords("Update all", o))).toEqual([
      "Update all didn't finish: omaddons took too long",
      "Update all: omaddons answered with something the panel can't read",
      "Update all: omaddons' answer was too large to read",
      "Update all was stopped",
      "omaddons stopped answering during Update all; the panel freed its worker and goes on",
      "Can't find omaddons",
      "Update all didn't finish (weird)",
    ])
  })

  test("each failure has its own card: words, one action besides Retry, and details where they help", () => {
    const card = (phase, extra) => M.phaseCard(phase, Object.assign({}, INFO, extra || {}))
    // omad-widget-plugin-3bcbh.3: none on PATH, the card shows how to install omaddons,
    // and Copy copies that; it never names omarchy install.
    const missing = card("missing", { binary: "omaddons" })
    expect([missing.kind, missing.title, missing.actions]).toEqual(["missing", "Can't find omaddons", ["retry", "copy_command"]])
    expect(missing.sentence).toBe("The panel runs omaddons from your PATH and found none there. Install it with mise use -g github:a44-io/omaddons, then press Retry.")
    expect(missing.notes).toEqual(["The panel tries again by itself."])
    expect(missing.command).toBe("mise use -g github:a44-io/omaddons")
    // The `binary` setting's path, gone: the card names it, home as ~.
    expect(card("missing").sentence).toBe("Nothing starts at ~/.cargo/bin/omaddons, the binary set in the panel's settings. "
      + "Install omaddons with mise use -g github:a44-io/omaddons, or clear that setting, then press Retry.")
    for (const id of Object.keys(M.COPY).filter((k) => k.startsWith("card.missing."))) expect([id, M.COPY[id].includes("omarchy install")]).toEqual([id, false])
    const cases = [
      ["malformed", "omaddons didn't answer", "It stopped before it said anything the panel can read."],
      ["oversized", "omaddons didn't answer", "Its answer was larger than the panel reads."],
      ["timeout", "omaddons didn't answer in time", "It was still working after 20 seconds, so the panel stopped it."],
      ["stuck", "omaddons stopped answering", "It did not end even when stopped, so the panel let it go and freed its worker."],
      ["cancelled", "omaddons didn't answer", "It stopped before it said anything the panel can read."],
    ]
    for (const [outcome, title, sentence] of cases) {
      const c = card("unreachable", { outcome, failure: Object.assign({}, FACTS, { outcome }) })
      expect([outcome, c.title, c.sentence, c.actions]).toEqual([outcome, title, sentence, ["retry", "copy_details"]])
      expect(c.details).toBe(M.failureDetails(Object.assign({}, FACTS, { outcome }), { HOME: "/home/fixture" }, "0.1.0"))
    }
    // omad-widget-plugin-3bcbh.4: another contract, read-only, with the command that
    // upgrades omaddons or updates the panel, shown and copied, never run.
    const old = card("incompatible", { incompatible: { kind: "too_old", theirs: "1.1", needs: "1.2" } })
    expect([old.kind, old.title, old.actions, old.notes, old.command]).toEqual(["too_old", "omaddons is older than this panel needs",
      ["retry", "copy_command"], [], "mise upgrade github:a44-io/omaddons"])
    expect(old.sentence).toBe("It answers in contract 1.1, and this panel reads 1.2 or later. "
      + "Upgrade it with mise upgrade github:a44-io/omaddons, then press Retry; until then the panel only shows what it read last.")
    const newer = card("incompatible", { incompatible: { kind: "too_new", theirs: "2.0", needs: "1.2" } })
    expect([newer.kind, newer.title, newer.actions, newer.notes, newer.command]).toEqual(["too_new", "This panel is older than omaddons",
      ["retry", "copy_command"], [], "omarchy plugin update " + M.PLUGIN_ID])
    expect(newer.sentence).toBe("omaddons answers in contract 2.0, which this panel can't read. "
      + "Update the panel with omarchy plugin update " + M.PLUGIN_ID + ", then press Retry; until then it only shows what it read last.")
    expect(card("incompatible", { incompatible: { kind: "too_new", theirs: "", needs: "1.2" } }).sentence).toContain("in contract a version this panel can't read")
    // No card's words or command name a reinstall of the panel by omaddons.
    for (const id of Object.keys(M.COPY).filter((k) => k.startsWith("card."))) expect([id, /omarchy install|reinstall/i.test(M.COPY[id])]).toEqual([id, false])
    // Only a failure with details copies them; the others copy their command, or nothing.
    expect(card("unreachable", { outcome: "timeout" }).command).toBe("")
    for (const phase of ["ok", "starting", "", undefined]) expect(M.phaseCard(phase, INFO)).toBeNull()
    // With no facts at all, a card still says something.
    expect(M.phaseCard("unreachable", {}).kind).toBe("malformed")
    expect(M.phaseCard("incompatible", null).kind).toBe("too_new")
    expect(M.phaseCard("incompatible", null).sentence).toContain("in contract a version this panel can't read")
  })

  test("an interrupted change is announced from status alone, and never while another process commits", () => {
    const stuck = M.interruptedChange(M.reduceStatus(fixture("setaside-status")))
    expect(stuck).toEqual({ clients: ["Retail"], target: "retail", title: "A change on Retail was interrupted",
      sentence: "omaddons finishes or undoes it before the next change. See what it would do first." })
    expect(M.interruptedChange(M.reduceStatus(fixture("status-updates")))).toBeNull()
    expect(M.interruptedChange(null)).toBeNull()
    const edit = (name, f) => {
      const env = JSON.parse(JSON.stringify(fixture(name)))
      f(env)
      return M.interruptedChange(M.reduceStatus(env))
    }
    const two = edit("status-updates", (env) => { env.data.journal.pending = 2; env.data.targets.forEach((t) => { t.attention = ["journal_pending"] }) })
    expect([two.title, two.target]).toEqual(["Changes on Classic Era and Retail were interrupted", ""])
    const machine = edit("status-updates", (env) => { env.data.journal.pending = 1 })
    expect([machine.title, machine.clients, machine.target]).toEqual(["A change was interrupted", [], ""])
    expect(edit("setaside-status", (env) => { env.data.journal.in_progress = true })).toBeNull()
    expect(M.reduceStatus(fixture("setaside-status")).journal).toEqual({ pending: 1, inProgress: false })
  })
})

// The bar button (1n2p.16, design doc §2.5): Model.barState and Model.barTooltip over
// envelopes the binary wrote.
describe("the bar button", () => {
  const status = (name) => M.reduceStatus(fixture(name))
  // An answer applied a moment ago, its oldest check 25 minutes before `now`.
  const STALE_AFTER = M.barStaleAfterMs({})
  const ctxFor = (model, extra) => {
    const oldest = M.oldestCheck(model.targets, "")
    const now = oldest ? Date.parse(oldest) + 25 * 60000 : NOW
    return Object.assign({ phase: "ok", working: false, nowMs: now, answeredAtMs: now - 1000, staleAfterMs: STALE_AFTER }, extra || {})
  }
  const bar = (model, extra) => M.barState(model, ctxFor(model, extra))
  const view = (b) => [b.state, b.badge, b.badgeUrgent, b.urgent, b.dimmed, b.spinning, b.mark]
  const withEdit = (name, edit) => {
    const env = JSON.parse(JSON.stringify(fixture(name)))
    edit(env)
    return M.reduceStatus(env)
  }
  // The CLI words the copy guide's glossary (design doc §6.3) keeps out of the widget,
  // and anything shaped like a command line.
  const CLI_WORDS = [
    /\b(targets?|refs?|plans?|preview|token|precondition|transactions?|tx|run|SavedVariables|WTF|flavou?r|family|interface|issues?|P[0-3])\b/,
    /\bfm-[a-z_-]+/, /(^|\s)--[a-z]/, /-t\s/,
    /\bomaddons (install|update|remove|undo|status|targets|adopt|errors|backup|doctor|search|list|outdated|apply|config|omarchy)\b/,
  ]
  const cliWord = (line) => CLI_WORDS.some((re) => re.test(line))

  // omad-8c50i.48: nothing to count needs no line saying so; the tooltip starts with the
  // check's age, the name is the widget alone, and the description is every line.
  test("idle: nothing to do, no badge, no mark", () => {
    const b = bar(status("status-idle"))
    expect(view(b)).toEqual(["idle", 0, false, false, false, false, ""])
    expect(b.tooltip).toEqual(["Updates checked 25 min ago", "Left: open · Middle: Updates · Right: check for updates"])
    expect(b.headline).toBe("")
    expect(M.barAccessibleName(b)).toBe("WoW addons")
    expect(M.barDescription(b)).toBe("Updates checked 25 min ago. Left: open · Middle: Updates · Right: check for updates")
  })

  test("updates: the accent badge counts them, one line per client", () => {
    const b = bar(status("status-updates"))
    expect(view(b)).toEqual(["updates", 4, false, false, false, false, ""])
    expect(b.tooltip).toEqual(["4 updates", "Classic Era · 2 updates", "Retail · 2 updates", "Updates checked 25 min ago",
      "Left: open · Middle: Updates · Right: check for updates"])
    expect(b.headline).toBe(b.tooltip[0])
  })

  // omad-8c50i.48. Each case: [label, model, ctx, {state, headline, first, tooltip}]; a
  // `tooltip` is the whole of it, else `first` is its first line and the last is the hints.
  test("the headline is the counts, or what keeps the bar from saying, and nothing with nothing to count", () => {
    const idle = status("status-idle")
    const running = withEdit("status-idle", (env) => { env.data.targets[0].running = true })
    const unknown = withEdit("status-idle", (env) => { env.data.targets[0].running = null })
    const minor = withEdit("status-idle", (env) => { env.data.summary.issues.p2 = 2 })
    const noAddons = withEdit("status-check-due", (env) => {
      for (const t of env.data.targets) t.addons = Object.assign({}, t.addons, { total: 0 })
    })
    const neverChecked = withEdit("status-check-due", (env) => {
      env.data.targets.forEach((t, i) => { t.addons = Object.assign({}, t.addons, { total: i === 0 ? 1 : 0 }) })
    })
    const updates = status("status-updates")
    const none = withEdit("status-updates", (env) => { env.data.targets = []; env.data.summary.targets = 0 })
    const STALE = /^Last heard from omaddons \d+ (min|hours?|days?) ago$/
    const HINTS = "Left: open · Middle: Updates · Right: check for updates"
    const cases = [
      ["idle", idle, ctxFor(idle), { state: "idle", headline: "", tooltip: ["Updates checked 25 min ago", HINTS] }],
      ["idle_running", running, ctxFor(running), { state: "idle", headline: "", first: running.targets[0].displayName + " · running" }],
      ["idle_running_unknown", unknown, ctxFor(unknown), { state: "idle", headline: "", first: "Can't tell if the game is running" }],
      ["idle_nothing_managed", noAddons, ctxFor(noAddons), { state: "idle", headline: "", beforeHints: "No addons yet" }],
      ["idle_never_checked", neverChecked, ctxFor(neverChecked), { state: "idle", headline: "", beforeHints: "Not checked for updates yet" }],
      ["idle_unreachable_fresh", idle, ctxFor(idle, { phase: "unreachable" }), { state: "idle", headline: "", first: "Updates checked 25 min ago" }],
      // A problem that needs no attention keeps the bar idle, and is counted all the same.
      ["idle_minor_problems", minor, ctxFor(minor), { state: "idle", headline: "2 problems", first: "2 problems" }],
      ["idle_stale", idle, ctxFor(idle, { answeredAtMs: 1 }), { state: "stale", headline: STALE, first: STALE, second: "Updates checked 25 min ago" }],
      ["updates", updates, ctxFor(updates), { state: "updates", headline: "4 updates",
        tooltip: ["4 updates", "Classic Era · 2 updates", "Retail · 2 updates", "Updates checked 25 min ago", HINTS] }],
      ["errors", status("status-errors"), ctxFor(status("status-errors")), { state: "attention", headline: "2 new Lua errors · 1 update", first: "2 new Lua errors · 1 update" }],
      ["attention", status("status-attention"), ctxFor(status("status-attention")), { state: "attention", headline: "1 problem needs attention", first: "1 problem needs attention" }],
      ["updates_stale", updates, ctxFor(updates, { answeredAtMs: 1 }), { state: "stale", headline: STALE, first: STALE, second: "4 updates" }],
      ["empty", none, ctxFor(none), { state: "empty", headline: "No World of Warcraft here yet", tooltip: ["No World of Warcraft here yet", HINTS] }],
      ["starting", null, { phase: "starting" }, { state: "starting", headline: "Asking omaddons…", tooltip: ["Asking omaddons…", HINTS] }],
      ["missing", idle, ctxFor(idle, { phase: "missing" }), { state: "broken", headline: "Can't find omaddons",
        tooltip: ["Can't find omaddons", "Left: open to see what to do"] }],
      ["too_old", idle, ctxFor(idle, { phase: "incompatible", incompatible: { kind: "too_old" } }), { state: "broken",
        headline: "omaddons is older than this panel needs", tooltip: ["omaddons is older than this panel needs", "Left: open to see what to do"] }],
    ]
    const matches = (value, want) => want instanceof RegExp ? want.test(value) : value === want
    for (const [label, model, ctx, want] of cases) {
      const b = M.barState(model, ctx)
      const t = b.tooltip
      const summary = model && model.summary ? JSON.stringify(model.summary) : "-"
      const seen = [label, b.state, b.headline, t, summary]
      expect([label, b.state]).toEqual([label, want.state])
      expect([seen, matches(b.headline, want.headline)]).toEqual([seen, true])
      if (want.tooltip) expect([label, t]).toEqual([label, want.tooltip])
      else expect([seen, /^Left: open/.test(t[t.length - 1])]).toEqual([seen, true])
      if (want.first) expect([seen, matches(t[0], want.first)]).toEqual([seen, true])
      if (want.second) expect([seen, t[1]]).toEqual([seen, want.second])
      if (want.beforeHints) expect([seen, t[t.length - 2]]).toEqual([seen, want.beforeHints])
      // The headline is the first line, or there is none.
      expect([seen, b.headline === "" || b.headline === t[0]]).toEqual([seen, true])
      expect([label, t.includes("All good")]).toEqual([label, false])
    }
  })

  test("barDescription: the tooltip's lines but the headline, and nothing for no bar", () => {
    expect(M.barDescription({ tooltip: ["a", "b"], headline: "a" })).toBe("b")
    expect(M.barDescription({ tooltip: ["b", "c"], headline: "" })).toBe("b. c")
    expect(M.barDescription({ tooltip: ["b"] })).toBe("b")
    expect(M.barDescription(null)).toBe("")
    expect(M.barAccessibleName({ tooltip: ["b"] })).toBe("WoW addons")
    expect(M.barAccessibleName({ tooltip: ["a", "b"], headline: "a" })).toBe("WoW addons: a")
  })

  test("attention without updates: the urgent badge counts the P1 problem, the attention mark says so", () => {
    const b = bar(status("status-attention"))
    expect(view(b)).toEqual(["attention", 1, true, true, false, false, "attention"])
    expect(b.markUrgent).toBe(true)
    expect(b.headline).toBe(b.tooltip[0])
    expect(b.tooltip[0]).toBe("1 problem needs attention")
    expect(b.tooltip[1]).toBe("Retail · 1 problem needs attention")
    expect(b.tooltip[b.tooltip.length - 1]).toBe("Left: open · Middle: Issues · Right: check for updates")
  })

  test("attention with updates: the badge counts the reason for its colour, never the updates (UX-30)", () => {
    const b = bar(status("status-errors"))
    expect(view(b)).toEqual(["attention", 2, true, true, false, false, "attention"])
    expect(b.tooltip[0]).toBe("2 new Lua errors · 1 update")
    expect(b.headline).toBe(b.tooltip[0])
    expect(M.barAccessibleName(b)).toBe("WoW addons: 2 new Lua errors · 1 update")
    expect(b.tooltip).toContain("Retail · 2 new Lua errors · 1 update")
    expect(b.tooltip[b.tooltip.length - 1]).toBe("Left: open · Middle: Errors · Right: check for updates")
    // P0 and P1 problems and new errors add up; a P2 never makes it urgent.
    const both = withEdit("status-errors", (env) => { env.data.summary.issues.p0 = 1; env.data.summary.issues.p1 = 2 })
    expect(bar(both).badge).toBe(5)
    const minor = withEdit("status-updates", (env) => { env.data.summary.issues.p2 = 3 })
    expect(view(bar(minor)).slice(0, 3)).toEqual(["updates", 4, false])
    expect(bar(minor).tooltip[0]).toBe("4 updates · 3 problems")
  })

  test("playing: a running client adds the running mark and says so on its line", () => {
    const b = bar(status("status-running"))
    expect(view(b)).toEqual(["updates", 4, false, false, false, false, "running"])
    expect([b.playing, b.markUrgent]).toEqual([true, false])
    expect(b.tooltip).toContain("Retail · 2 updates · running")
    // The running mark yields to the attention mark; the line still says it runs.
    const both = withEdit("status-errors", (env) => { env.data.targets[1].running = true })
    expect([bar(both).playing, bar(both).mark]).toEqual([true, "attention"])
    expect(bar(both).tooltip).toContain("Retail · 2 new Lua errors · 1 update · running")
    const clients = bar(status("status-clients"))
    expect(clients.mark).toBe("running")
    expect(clients.tooltip).toContain("Mists of Pandaria Classic · running")
    // A client no longer installed says so, not its problem.
    expect(clients.tooltip).toContain("Burning Crusade Anniversary · not found")
  })

  test("working: the glyph spins in every state but broken, the badge stays", () => {
    const b = bar(status("status-updates"), { working: true })
    expect(view(b)).toEqual(["updates", 4, false, false, false, true, ""])
    expect(M.barState(null, { phase: "starting", working: true }).spinning).toBe(true)
    expect(M.barState(status("status-updates"), { phase: "missing", working: true }).spinning).toBe(false)
  })

  test("stale: past the safety net the bar keeps the last answer, dimmed and marked", () => {
    const model = status("status-errors")
    const fresh = bar(model)
    const ctx = ctxFor(model)
    const at = ctx.nowMs - STALE_AFTER - 1
    const b = M.barState(model, Object.assign({}, ctx, { answeredAtMs: at }))
    expect(view(b)).toEqual(["stale", 2, true, true, true, false, "stale"])
    expect(b.tooltip[0]).toMatch(/^Last heard from omaddons (\d+ min|\d+ hours?) ago$/)
    expect(b.tooltip.slice(1)).toEqual(fresh.tooltip)
    expect(b.headline).toBe(b.tooltip[0])
    expect(M.barAccessibleName(b)).toBe("WoW addons: " + b.tooltip[0])
    // Exactly the safety net is still fresh; an unreachable answer is too, until then.
    expect(M.barState(model, Object.assign({}, ctx, { answeredAtMs: ctx.nowMs - STALE_AFTER })).state).toBe("attention")
    expect(M.barState(model, Object.assign({}, ctx, { phase: "unreachable" })).state).toBe("attention")
    expect(M.barState(model, Object.assign({}, ctx, { phase: "unreachable", answeredAtMs: at })).state).toBe("stale")
    // A stale bar shows no running client: that answer is old.
    const running = status("status-running")
    expect(M.barState(running, Object.assign({}, ctxFor(running), { answeredAtMs: 1 })).mark).toBe("stale")
  })

  test("stale after the safety net: refreshIntervalSec plus a status read's deadline", () => {
    expect(M.barStaleAfterMs({})).toBe((300 + M.WIDGET_LOCAL_DEADLINE_SEC) * 1000)
    expect(M.barStaleAfterMs({ refreshIntervalSec: 60 })).toBe((60 + M.WIDGET_LOCAL_DEADLINE_SEC) * 1000)
    expect(M.barStaleAfterMs({ refreshIntervalSec: 5 })).toBe(M.barStaleAfterMs({}))
  })

  test("broken: no binary, another build, a failed status or no answer ever; dimmed with a warning mark", () => {
    const model = status("status-errors")
    // Another contract says which of the two is behind, in the panel card's own title
    // (omad-8c50i.29); with no kind known, the panel, as phaseCard says.
    const cases = [
      ["missing", model, null, "Can't find omaddons"],
      ["incompatible", model, { kind: "too_old" }, "omaddons is older than this panel needs"],
      ["incompatible", model, { kind: "too_new" }, "This panel is older than omaddons"],
      ["incompatible", model, null, "This panel is older than omaddons"],
      ["unreachable", M.reduceStatus(null), null, "omaddons didn't answer"],
      ["ok", status("failure"), null, "omaddons ran into a problem"],
    ]
    for (const [phase, m, incompatible, head] of cases) {
      const b = M.barState(m, { phase, nowMs: NOW, answeredAtMs: NOW, staleAfterMs: STALE_AFTER, incompatible })
      expect([phase, ...view(b)]).toEqual([phase, "broken", 0, false, false, true, false, "broken"])
      expect(b.tooltip).toEqual([head, "Left: open to see what to do"])
      if (incompatible) expect(head).toBe(M.phaseCard(phase, { incompatible }).title)
    }
  })

  test("starting and empty: dimmed with no mark, and the tooltip says which", () => {
    const starting = M.barState(null, { phase: "starting" })
    expect(view(starting)).toEqual(["starting", 0, false, false, true, false, ""])
    expect(starting.tooltip).toEqual(["Asking omaddons…", "Left: open · Middle: Updates · Right: check for updates"])
    const none = withEdit("status-idle", (env) => { env.data.targets = []; env.data.summary.targets = 0 })
    const empty = bar(none)
    expect(view(empty)).toEqual(["empty", 0, false, false, true, false, ""])
    expect(empty.tooltip).toEqual(["No World of Warcraft here yet", "Left: open · Middle: Updates · Right: check for updates"])
    // A client no longer installed counts as none, and says it is gone.
    const gone = withEdit("status-idle", (env) => { env.data.targets[0].missing = true })
    expect(bar(gone).state).toBe("empty")
  })

  test("the tooltip names clients by display name, the problems of no client, and checks never made", () => {
    const machine = withEdit("status-check-due", (env) => {
      env.data.issues = [JSON.parse(JSON.stringify(fixture("status-attention").data.targets[0].issues[0]))]
      env.data.summary.issues.p1 = 1
      env.data.targets[1].running = null
    })
    const b = M.barState(machine, { phase: "ok", nowMs: NOW, answeredAtMs: NOW, staleAfterMs: STALE_AFTER })
    expect(b.tooltip).toEqual(["1 problem needs attention", "This computer · 1 problem needs attention",
      "Can't tell if the game is running", "Not checked for updates yet", "Left: open · Middle: Issues · Right: check for updates"])
    expect(b.headline).toBe(b.tooltip[0])
  })

  test("with no addon managed anywhere, the tooltip says so instead of a check never made (omad-8c50i.4)", () => {
    const none = withEdit("status-check-due", (env) => {
      for (const t of env.data.targets) t.addons = Object.assign({}, t.addons, { total: 0 })
    })
    const tooltip = M.barState(none, { phase: "ok", nowMs: NOW, answeredAtMs: NOW, staleAfterMs: STALE_AFTER }).tooltip
    expect(tooltip).toContain("No addons yet")
    expect(tooltip).not.toContain("Not checked for updates yet")
    // One managed addon on any client: the check never made is said again.
    const one = withEdit("status-check-due", (env) => {
      env.data.targets.forEach((t, i) => { t.addons = Object.assign({}, t.addons, { total: i === 0 ? 1 : 0 }) })
    })
    expect(M.barState(one, { phase: "ok", nowMs: NOW, answeredAtMs: NOW, staleAfterMs: STALE_AFTER }).tooltip)
      .toContain("Not checked for updates yet")
  })

  test("no tooltip line holds a CLI word or a client id, and every one ends with the click hints", () => {
    const names = ["status-idle", "status-updates", "status-attention", "status-errors", "status-running", "status-clients",
      "status-check-due", "status-errors-unchecked", "status-errors-stale", "status-errors-partial", "status-after-update", "failure"]
    const phases = ["starting", "ok", "missing", "unreachable", "incompatible"]
    for (const name of names) {
      const model = status(name)
      const ids = model.targets.map((t) => t.id)
      for (const phase of phases) {
        for (const answeredAtMs of [ctxFor(model).nowMs, 1]) {
          const b = M.barState(model, Object.assign(ctxFor(model), { phase, answeredAtMs }))
          const lines = b.tooltip
          expect(lines.length).toBeGreaterThan(1)
          expect(lines[lines.length - 1]).toMatch(/^Left: open/)
          // omad-8c50i.48: no line says nothing is wrong, and the headline is the first or none.
          expect([name, phase, lines.includes("All good")]).toEqual([name, phase, false])
          expect([name, phase, b.headline === "" || b.headline === lines[0]]).toEqual([name, phase, true])
          for (const line of lines) {
            expect([name, phase, line, cliWord(line)]).toEqual([name, phase, line, false])
            for (const id of ids) expect([name, line, new RegExp("\\b" + id + "\\b").test(line)]).toEqual([name, line, false])
          }
        }
      }
    }
  })

  test("every combination: one state, its look follows from it, and the states look distinct besides colour", () => {
    const base = fixture("status-updates")
    // What tells a bar apart without its colours (the badge's fill and the glyph's are
    // colour): whether a badge shows, the mark, and dimming; the spinner is the glyph.
    const looks = {}
    for (const errors of [0, 2]) for (const urgent of [0, 1]) for (const updates of [0, 3]) for (const running of [false, true])
      for (const working of [false, true]) for (const phase of ["starting", "ok", "missing", "unreachable", "incompatible"])
        for (const age of [0, STALE_AFTER + 1]) for (const clients of [true, false]) {
          const env = JSON.parse(JSON.stringify(base))
          env.data.summary.errors.new = errors
          env.data.summary.issues.p1 = urgent
          env.data.summary.updates.available = updates
          env.data.targets[1].running = running
          if (!clients) env.data.targets = []
          const model = phase === "starting" ? null : M.reduceStatus(env)
          const ctx = { phase, working, nowMs: NOW, answeredAtMs: NOW - age, staleAfterMs: STALE_AFTER }
          const b = M.barState(model, ctx)
          const label = JSON.stringify({ errors, urgent, updates, running, working, phase, age, clients })
          expect([label, M.BAR_STATES.includes(b.state)]).toEqual([label, true])
          // Pure: the same answer twice, and its inputs untouched.
          expect(M.barState(model, ctx)).toEqual(b)
          expect(ctx.answeredAtMs).toBe(NOW - age)
          const dimmed = ["broken", "starting", "stale", "empty"].includes(b.state)
          const level = !clients ? "empty" : errors + urgent > 0 ? "attention" : updates > 0 ? "updates" : "idle"
          expect([label, b.dimmed]).toEqual([label, dimmed])
          expect([label, b.spinning]).toEqual([label, working && b.state !== "broken"])
          expect([label, b.badge]).toEqual([label, ["attention", "updates", "stale"].includes(b.state)
            ? (level === "attention" ? errors + urgent : level === "updates" ? updates : 0) : 0])
          expect([label, b.badgeUrgent, b.urgent]).toEqual([label, b.badge > 0 && level === "attention", b.badge > 0 && level === "attention"])
          const playing = running && ["attention", "updates", "idle"].includes(b.state)
          expect([label, b.playing]).toEqual([label, playing])
          expect([label, b.mark]).toEqual([label, ["broken", "stale", "attention"].includes(b.state) ? b.state : playing ? "running" : ""])
          expect([label, b.markUrgent]).toEqual([label, ["broken", "attention"].includes(b.mark)])
          // omad-8c50i.48: these answers count no minor problem, so the headline is ""
          // exactly when the bar is idle; else it is the first line, and the description
          // is the rest, never empty and never the headline again.
          expect([label, b.headline === ""]).toEqual([label, b.state === "idle"])
          if (b.headline !== "") expect([label, b.headline]).toEqual([label, b.tooltip[0]])
          const description = M.barDescription(b)
          expect([label, description !== "", b.headline !== "" && description.startsWith(b.headline)]).toEqual([label, true, false])
          // The state as the snapshots name it: playing is its own look.
          const shown = b.mark === "running" ? b.state + "+playing" : b.state
          const look = [b.badge > 0, b.mark, b.dimmed].join("|")
          if (!working) (looks[look] = looks[look] || new Set()).add(shown)
        }
    // decided: starting and empty share a look (nothing to show yet; the tooltip says
    // which). Every other look is one state's.
    const shared = Object.entries(looks).filter(([, states]) => states.size > 1)
    expect(shared.map(([look, states]) => [look, [...states].sort()])).toEqual([["false||true", ["empty", "starting"]]])
    const all = new Set(Object.values(looks).flatMap((states) => [...states]))
    expect([...all].sort()).toEqual([...M.BAR_STATES, "idle+playing", "updates+playing"].sort())
  })
})

describe("the key map", () => {
  // omad-8c50i.51: a page key with nothing to act on says KEYMAP's note for it (UX-11).
  test.each([
    ["web", "page", "No web page here"],
    // A page has no `m` (omad-8c50i.89): Updates' notes alone link out.
    ["more", "page", ""],
    ["more", "updates", "No release notes page here"],
    ["copy", "page", "Nothing to copy here"],
    ["versions", "page", "No versions to choose here"],
    ["install", "search", "Nothing to install here"],
    ["help", "view", ""],
    ["nonsense", "page", ""],
  ])("keyNothing(%p, %p) is %p", (action, context, note) => {
    expect(M.keyNothing(action, context)).toBe(note)
  })

  test("y on a page says what an addon page's copy is for", () => {
    expect(M.keyRow("y", "page").label)
      .toBe("copy an error page's report, a problem page's command, or an addon page's source, which Search opens")
  })

  // omad-8c50i.84: `m` opens More on {host}, the release notes' page, on an Updates row
  // whose notes are open; the link's tooltip names it. An addon page has no More on and
  // no `m` (omad-8c50i.89): its Web page is one click from the release notes' page.
  test("m opens an Updates row's release notes' page, and is nothing on a page", () => {
    expect([M.keyRow("m", "updates").action, M.keyRow("m", "updates").label])
      .toEqual(["more", "with its release notes open (e), open their page, the More on link after them"])
    expect(M.withKey("More on GitHub", "more", "updates")).toBe("More on GitHub (m)")
    expect([M.keyRow("m", "page"), M.panelKey("m", "page")]).toEqual([null, null])
    // Free elsewhere: no other context's lookup reads it.
    expect(M.KEYMAP.filter((r) => r.keys.includes("m")).map((r) => r.context)).toEqual(["updates"])
  })

  // omad-8c50i.70: Ctrl+O in a path box is Browse, the desktop's folder chooser; the key
  // reference lists it with the box's other keys.
  test("Ctrl+O in a path box is Browse, and the key reference lists it", () => {
    const row = M.keyRow(M.keyName(0x4f, "\u000f", 0x04000000), "pathbox")
    expect(row && { action: row.action, label: row.label, hint: row.hint })
      .toEqual({ action: "browse", label: "choose the folder in a window (Browse), and add it", hint: "Ctrl+O" })
    expect(M.KEYMAP.filter((r) => r.context === "pathbox").map((r) => r.action)).toEqual(["add", "browse", "leave"])
    // Nowhere else.
    expect(M.KEYMAP.filter((r) => r.keys.includes("Ctrl+O")).map((r) => r.context)).toEqual(["pathbox"])
  })

  // The contexts whose rows one lookup reads together: no key may appear twice in one.
  const LOOKUPS = M.VIEWS.map((v) => M.keyScopes(v)).concat([M.keyScopes("card"), ["field"], ["sheet"], ["help"]])
  // The keys PanelKeyCatcher turns into its own signals (moves and the delete key):
  // never a text key the frame looks up.
  const CATCHER = ["j", "k", "h", "l", "x", "X", "Down", "Up", "Left", "Right", "Esc", "Tab", "Shift+Tab"]

  test("each key does what its context's row says", () => {
    table([
      ["U_updates_all", ["U", "updates"], { action: "update_all", step: 0 }],
      ["u_is_this_addon_in_updates", ["u", "updates"], { action: "update", step: 0 }],
      ["u_in_installed", ["u", "installed"], { action: "update", step: 0 }],
      ["e_shows_notes", ["e", "updates"], { action: "notes", step: 0 }],
      ["s_is_search_everywhere", ["s", "backups"], { action: "search", step: 0 }],
      ["i_installs_a_result", ["i", "search"], { action: "install", step: 0 }],
      ["a_digit_names_its_view", ["3", "updates"], { action: "view", step: 0, view: "search" }],
      ["the_errors_digit", ["4", "issues"], { action: "view", step: 0, view: "errors" }],
      ["the_backups_digit", ["6", "issues"], { action: "view", step: 0, view: "backups" }],
      ["the_last_digit", ["7", "issues"], { action: "view", step: 0, view: "history" }],
      // History (1n2p.30): Enter opens a change's page, `/` filters, Ctrl+Z undoes (the
      // frame asks the view first, so the cursored change).
      ["enter_opens_a_change", ["Enter", "history"], { action: "enter", step: 0 }],
      ["slash_filters_the_history", ["/", "history"], { action: "filter", step: 0 }],
      ["Ctrl_Z_in_history", ["Ctrl+Z", "history"], { action: "undo", step: 0 }],
      ["x_in_history_says_why_not", ["x", "history"], { action: null, note: "Nothing to remove here" }],
      ["t_steps_forward", ["t", "installed"], { action: "client", step: 1 }],
      ["T_steps_back", ["T", "installed"], { action: "client", step: -1 }],
      ["g_goes_to_the_top", ["g", "updates"], { action: "edge", step: -1 }],
      ["G_to_the_bottom", ["G", "updates"], { action: "edge", step: 1 }],
      ["PgDn", ["PgDn", "installed"], { action: "page", step: 1 }],
      ["Ctrl_Z_undoes", ["Ctrl+Z", "backups"], { action: "undo", step: 0 }],
      ["question_mark_opens_the_reference", ["?", "search"], { action: "help", step: 0 }],
      ["x_removes_an_addon", ["x", "installed"], { action: "remove", step: 0 }],
      ["x_deletes_a_backup", ["x", "backups"], { action: "remove", step: 0 }],
      ["enter_on_a_card_presses", ["Enter", "card"], { action: "press", step: 0 }],
      ["the_reference_opens_on_a_card", ["?", "card"], { action: "help", step: 0 }],
      ["views_step_on_a_card", ["h", "card"], { action: "view_step", step: -1 }],
      ["no_actions_on_a_card", ["c", "card"], null],
      ["a_key_another_view_has", ["p", "issues"], { action: null, note: "Nothing to pin here" }],
      ["install_outside_search", ["i", "updates"], { action: null, note: "Nothing to install here" }],
      ["x_where_nothing_goes", ["x", "updates"], { action: null, note: "Nothing to remove here" }],
      ["no_such_key", ["q", "updates"], null],
      ["z_zooms", ["z", "updates"], { action: "zoom", step: 0 }],
      ["z_zooms_on_a_card_too", ["z", "card"], { action: "zoom", step: 0 }],
      ["ctrl_equals_grows_the_text", ["Ctrl+=", "search"], { action: "text_zoom", step: 1 }],
      ["ctrl_minus_shrinks_it", ["Ctrl+-", "search"], { action: "text_zoom", step: -1 }],
      ["ctrl_0_resets_it", ["Ctrl+0", "backups"], { action: "text_zoom", step: 0 }],
      ["a_page_has_the_frames_keys", ["?", "page"], { action: "help", step: 0 }],
      // The error page (.27) has its own u, r and y; no other view's key.
      ["a_page_has_its_own_keys", ["u", "page"], { action: "update", step: 0 }],
      // An addon page (.23) pins, removes and installs on its client line, and opens its
      // web page; a key no page has does nothing there.
      ["a_page_pins", ["p", "page"], { action: "pin", step: 0 }],
      ["a_page_opens_its_web_page", ["w", "page"], { action: "web", step: 0 }],
      ["a_page_has_no_views_keys", ["S", "page"], null],
      ["slash_filters_the_addons", ["/", "installed"], { action: "filter", step: 0 }],
      ["slash_filters_the_updates", ["/", "updates"], { action: "filter", step: 0 }],
      ["slash_elsewhere_says_why_not", ["/", "backups"], { action: null, note: "Nothing to filter here" }],
      ["S_sorts_the_addons", ["S", "installed"], { action: "sort", step: 0 }],
      ["a_digit_past_the_views", ["8", "updates"], null],
      ["two_letters", ["uu", "updates"], null],
      ["nothing", ["", "updates"], null],
      ["no_context_is_the_first_view", ["u", undefined], { action: "update", step: 0 }],
    ], ([name, context]) => M.panelKey(name, context))
  })

  // omad-8c50i.38: no first-run card takes a key (omad-0f54m's is gone). Enter, Space and
  // n are each view's own, as its rows say, highlighted row or not.
  test("Enter, Space and n are the views' own: no card above the views takes them", () => {
    expect(M.onboardingKey).toBeUndefined()
    expect(M.KEYMAP.filter((r) => r.context === "onboarding")).toEqual([])
    expect(M.KEY_CONTEXTS.map((c) => c.id)).not.toContain("onboarding")
    for (const v of M.VIEWS) {
      expect([v, M.panelKey("Enter", v).action, M.panelKey("Space", v).action]).toEqual([v, "enter", "enter"])
    }
    // n puts away what the panel offers by itself: the key tip in Issues (omad-8c50i.21),
    // the take-over sentence in Updates and Addons (omad-8c50i.39). It says it does
    // nothing in every other view, is no key of the frame, and the catcher never keeps it.
    const putsAway = ["updates", "installed", "issues"]
    for (const v of M.VIEWS) {
      expect([v, M.panelKey("n", v)]).toEqual([v, putsAway.includes(v) ? { action: "not_now", step: M.panelKey("n", v).step }
        : { action: null, note: "Nothing to put away here" }])
    }
    expect(M.keyRow("n", "panel")).toBeNull()
    expect(CATCHER).not.toContain("n")
    for (const v of putsAway) expect([v, M.withKey("Not now", "not_now", v)]).toEqual([v, "Not now (n)"])
  })

  test("no key is bound twice where one lookup reads", () => {
    for (const scopes of LOOKUPS) {
      const seen = {}
      for (const row of M.KEYMAP.filter((r) => scopes.includes(r.context))) {
        for (const key of row.keys) {
          expect([scopes.join("+"), key, seen[key] || null]).toEqual([scopes.join("+"), key, null])
          seen[key] = row.action
        }
      }
    }
  })

  test("every row is whole, in a known context, and every context has rows", () => {
    const ids = M.KEY_CONTEXTS.map((c) => c.id)
    for (const row of M.KEYMAP) {
      expect([row.action, ids.includes(row.context)]).toEqual([row.action, true])
      expect(row.keys.length).toBeGreaterThan(0)
      for (const field of ["action", "label", "hint"]) expect([row.action, field, typeof row[field]]).toEqual([row.action, field, "string"])
      // A key name is one character, or a name keyName gives.
      for (const key of row.keys) expect([key, key.length === 1 || /^(Esc|Tab|Shift\+Tab|Enter|Space|Left|Right|Up|Down|PgUp|PgDn|Ctrl\+[A-Z0-9=-])$/.test(key)]).toEqual([key, true])
    }
    for (const id of ids) expect([id, M.KEYMAP.some((r) => r.context === id)]).toEqual([id, true])
    // Every view has a context of its own, titled as the switcher titles it.
    for (const v of M.VIEWS) expect(M.KEY_CONTEXTS.find((c) => c.id === v).title).toBe(M.VIEW_TITLES[v])
    expect(M.VIEWS.map((v) => M.VIEW_TITLES[v])).toEqual(["Updates", "Addons", "Search", "Errors", "Issues", "Backups", "History"])
    for (const v of M.VIEWS) expect([v, typeof M.VIEW_GLYPHS[v]]).toEqual([v, "number"])
  })

  test("the digits are the views, one each", () => {
    const digits = M.KEYMAP.find((r) => r.action === "view")
    expect(digits.keys).toEqual(M.VIEWS.map((_, i) => String(i + 1)))
    expect(digits.hint).toBe("1–" + M.VIEWS.length)
    for (const [i, v] of M.VIEWS.entries()) expect(digits.label).toContain(M.VIEW_TITLES[v])
    expect(digits.keys.length).toBe(M.VIEWS.length)
  })

  test("every typed key of a view resolves to its row, and a view-only key says why elsewhere", () => {
    for (const v of M.VIEWS) {
      for (const row of M.KEYMAP.filter((r) => M.keyScopes(v).includes(r.context))) {
        for (const key of row.keys.filter((k) => !CATCHER.includes(k))) {
          expect([v, key, M.panelKey(key, v).action]).toEqual([v, key, row.action])
        }
      }
    }
    // A key only some views bind has words for the others, unless every view binds it.
    for (const row of M.KEYMAP.filter((r) => M.VIEWS.includes(r.context))) {
      const everywhere = M.VIEWS.every((v) => M.KEYMAP.some((r) => r.context === v && r.keys.includes(row.keys[0])))
      if (!everywhere) expect([row.context, row.action, typeof row.nothing]).toEqual([row.context, row.action, "string"])
    }
  })

  test("only a dialog's keys confirm, and never from auto-repeat", () => {
    for (const row of M.KEYMAP.filter((r) => r.confirms)) expect(row.context).toBe("sheet")
    const every = [...new Set(M.KEYMAP.flatMap((r) => r.keys))]
    for (const key of every) {
      expect([key, ["confirm", "press"].includes(M.dialogKey(key, true))]).toEqual([key, false])
    }
    table([
      ["y_confirms", ["y", false], "confirm"],
      ["Y_too", ["Y", false], "confirm"],
      ["held_y_is_inert", ["y", true], "inert"],
      ["enter_presses", ["Enter", false], "press"],
      ["held_enter_is_inert", ["Enter", true], "inert"],
      ["space_presses", ["Space", false], "press"],
      ["esc_cancels_held_or_not", ["Esc", true], "cancel"],
      ["n_cancels", ["n", false], "cancel"],
      ["tab_switches", ["Tab", false], "switch"],
      ["h_switches", ["h", false], "switch"],
      ["j_moves_a_line", ["j", false], "line"],
      // A plan sheet's Details (omad-8c50i.65): never a confirm, held or not.
      ["d_shows_details", ["d", false], "details"],
      ["held_d_is_inert", ["d", true], "inert"],
      ["a_letter_is_inert", ["u", false], "inert"],
      ["nothing_is_inert", ["", false], "inert"],
    ], ([key, held]) => M.dialogKey(key, held))
  })

  test("the reference closes on ? and Esc, scrolls on j and k, and takes every other key", () => {
    table([
      ["question_mark", "?", "close"],
      ["esc", "Esc", "close"],
      ["j", "j", "scroll"],
      ["up", "Up", "scroll"],
      ["a_letter", "u", "inert"],
      ["enter", "Enter", "inert"],
      ["y_never_confirms_here", "y", "inert"],
    ], (key) => M.helpKey(key))
  })

  test("key events get KEYMAP's names", () => {
    const SHIFT = 0x02000000
    const CTRL = 0x04000000
    table([
      ["escape", [0x01000000, "\u001b", 0], "Esc"],
      ["tab", [0x01000001, "\t", 0], "Tab"],
      ["shift_tab", [0x01000001, "", SHIFT], "Shift+Tab"],
      ["backtab", [0x01000002, "", SHIFT], "Shift+Tab"],
      ["return", [0x01000004, "\r", 0], "Enter"],
      ["keypad_enter", [0x01000005, "\r", 0], "Enter"],
      ["space", [0x20, " ", 0], "Space"],
      ["down", [0x01000015, "", 0], "Down"],
      ["page_down", [0x01000017, "", 0], "PgDn"],
      ["ctrl_z_as_qt_types_it", [0x5a, "\u001a", CTRL], "Ctrl+Z"],
      ["ctrl_z_as_qtest_types_it", [0x5a, "z", CTRL], "Ctrl+Z"],
      ["ctrl_equals", [0x3d, "=", CTRL], "Ctrl+="],
      ["ctrl_minus", [0x2d, "-", CTRL], "Ctrl+-"],
      ["ctrl_0", [0x30, "0", CTRL], "Ctrl+0"],
      ["a_letter", [0x55, "u", 0], "u"],
      ["a_capital", [0x55, "U", SHIFT], "U"],
      ["question_mark", [0x3f, "?", SHIFT], "?"],
      ["a_control_character", [0, "\u0007", 0], ""],
      ["no_modifiers_given", [0x55, "u", undefined], "u"],
      ["nothing", [0x01000020, "", 0], ""],
    ], ([code, text, mods]) => M.keyName(code, text, mods))
  })

  test("buttons say their key, from the table", () => {
    expect(M.keyHint("check")).toBe("c")
    expect(M.keyHint("undo")).toBe("Ctrl+Z")
    expect(M.keyHint("enter", "issues")).toBe("Enter")
    expect(M.keyHint("search", "field")).toBe("Enter")
    expect(M.keyHint("search", "view")).toBe("s")
    expect(M.keyHint("zoom")).toBe("z")
    // The settings sheet's key, now that it exists (.31).
    expect(M.keyHint("settings")).toBe(",")
    expect(M.withKey("Check now", "check")).toBe("Check now (c)")
    expect(M.withKey("Undo update on era", "undo")).toBe("Undo update on era (Ctrl+Z)")
    expect(M.withKey("Nothing", "no_such_action")).toBe("Nothing")
    expect(M.keyTip("dismiss", "issues")).toBe("Mark the new Lua errors shown as seen (d)")
    expect(M.keyTip("update_all", "updates")).toBe("Update everything on the chosen client, or on every client (U)")
    expect(M.keyTip("no_such_action")).toBe("")
  })

  test("the reference lists where the panel stands first, then the frame, then a dialog", () => {
    const titles = (context) => M.helpSections(context).map((s) => s.title)
    expect(titles("updates")).toEqual(["Updates", "Every view", "Anywhere", "Dialog"])
    // A view with a text box lists the box's keys right after its own.
    expect(titles("search")).toEqual(["Search", "Search box", "Every view", "Anywhere", "Dialog"])
    expect(titles("installed")).toEqual(["Addons", "Filter box", "Every view", "Anywhere", "Dialog"])
    expect(titles("card")).toEqual(["Problem card", "Anywhere", "Dialog"])
    // No first-run card, so no section of its own anywhere (omad-8c50i.38).
    for (const v of M.VIEWS.concat(["page", "card"])) expect([v, titles(v).includes("First-run card")]).toEqual([v, false])
    const updates = M.helpSections("updates")[0]
    expect(updates.rows.map((r) => r.hint)).toEqual(["Enter", "n", "u", "p", "e", "m", "S", "/"])
    expect(updates.rows[0]).toEqual({ hint: "Enter", label: "open the addon's page; with nothing managed, see what can be taken over" })
    // Every row of those contexts, once.
    const listed = M.helpSections("installed").flatMap((s) => s.rows).length
    expect(listed).toBe(M.KEYMAP.filter((r) => ["installed", "filter", "view", "panel", "sheet"].includes(r.context)).length)
  })
})

describe("the panel frame", () => {

  test("views step and wrap", () => {
    expect(M.stepView("updates", 1)).toBe("installed")
    expect(M.stepView("updates", -1)).toBe("history")
    expect(M.stepView("backups", 1)).toBe("history")
    expect(M.stepView("history", 1)).toBe("updates")
    expect(M.stepView("installed", 1)).toBe("search")
    expect(M.stepView("nonsense", 1)).toBe("installed")
  })

  // The hero says only "omaddons" (omad-224l); what is left of it is its glyph's state,
  // and the scope's name the Dropdown shows closed.
  test("the scope's name, and the hero glyph turns urgent for errors and P0/P1 problems", () => {
    const model = M.reduceStatus(fixture("status-updates"), NOW)
    expect(model.targets.map((t) => [t.id, t.displayName, t.version, t.family])).toEqual([
      ["era", "Classic Era", "1.15.9.64520", "vanilla"], ["retail", "Retail", "12.1.5.70391", "mainline"]])
    expect(M.COPY["panel.title"]).toBe("omaddons")
    expect(M.heroTitle(model.targets, "")).toBe("All clients")
    expect(M.heroTitle(model.targets, "era")).toBe("Classic Era")
    expect(M.heroTitle(model.targets, "gone")).toBe("gone")
    expect(M.heroState(model.summary, model.targets, "", [], false)).toBe("quiet")
    expect(M.heroState(model.summary, model.targets, "", [], true)).toBe("busy")
    // A P0 or P1 problem makes the glyph urgent, busy or not.
    const a = M.reduceStatus(fixture("status-attention"), NOW)
    expect(M.heroState(a.summary, a.targets, "", [], true)).toBe("urgent")
    // New errors too, in the scope that has them.
    const erroring = JSON.parse(JSON.stringify(model.targets))
    erroring[1].errors = { "new": 2 }
    erroring[1].issues = [{ "urgent": false }]
    expect(M.heroState(model.summary, erroring, "retail", [], false)).toBe("urgent")
    expect(M.heroState(model.summary, erroring, "era", [], false)).toBe("quiet")
  })

  // omad-8c50i.9: only what is unusual. When updates were checked, while a client in
  // scope manages an addon; who runs. Never a client count, never "never checked".
  test("the freshness footer says only when updates were checked and who runs", () => {
    const running = fixture("status-running")
    const at = Date.parse(running.data.targets[0].updates.checked_at) + 25 * 60000
    const r = M.reduceStatus(running, at)
    const footer = (targets, filter) => M.footerText(r.summary, targets, filter, at)
    const as = (changes) => r.targets.map((t) => Object.assign({}, t, changes))
    // Managed and checked: the scope's oldest check, then who runs.
    expect(footer(r.targets, "")).toBe("Updates checked 25 min ago · Retail running")
    expect(footer(r.targets, "retail")).toMatch(/^Updates checked (just now|\d+ min ago) · running$/)
    expect(footer(r.targets, "era")).toBe("Updates checked 25 min ago")
    // Nothing managed: no check to speak of, only who runs ("Running" alone under one).
    const none = as({ "addons": 0 })
    expect(M.managesNone(none, "")).toBe(true)
    expect(footer(none, "")).toBe("Retail running")
    expect(footer(none, "retail")).toBe("Running")
    expect(footer(none, "era")).toBe("")
    // Managed and never checked: nothing (the Updates view says "Not checked for updates yet.").
    expect(footer(as({ "updates": null, "running": false }), "")).toBe("")
    // A client whose counts are unknown may manage some: its check still shows.
    expect(footer(as({ "addons": null, "running": false }), "")).toBe("Updates checked 25 min ago")
    for (const filter of ["", "retail", "era"]) expect(footer(r.targets, filter)).not.toMatch(/client|never/)
    expect(M.footerText(null, r.targets, "", at)).toBe("")
  })

  test("the scope's options name each client, its counts and its state", () => {
    const r = M.reduceStatus(fixture("status-running"), NOW)
    expect(M.scopeOptions(r.targets)).toEqual([
      { value: "", label: "All clients · 4 updates" },
      { value: "era", label: "Classic Era · 2 updates" },
      { value: "retail", label: "Retail · 2 updates · running" }])
    const odd = [
      { "id": "gone", "displayName": "Gone", "missing": true, "updates": { "available": 3 }, "running": false },
      { "id": "x", "displayName": "X", "runningUnknown": true, "errors": { "new": 1 } }]
    // A missing client comes last, whatever its place in `status`'s order.
    expect(M.scopeOptions(odd)).toEqual([
      { value: "", label: "All clients · 3 updates · 1 new error" },
      { value: "x", label: "X · 1 new error · can't tell if running" },
      { value: "gone", label: "Gone · not found" }])
    expect(M.scopeOptions(null)).toEqual([{ value: "", label: "All clients" }])
  })

  test("the tabs count what each view has in the scope", () => {
    const model = M.reduceStatus(fixture("status-updates"), NOW)
    const commands = [{ "action": "backup_create", "argv": ["omaddons", "backup", "create", "-t", "era"] },
      { "action": "update", "argv": ["omaddons", "update"] }]
    const all = M.viewCounts(model.targets, "", commands, [])
    expect(all.updates).toEqual({ count: 4, urgent: false })
    expect(all.backups).toEqual({ count: 1, urgent: false })
    expect(all.issues).toEqual({ count: 0, urgent: false })
    expect(all.installed.count + all.search.count).toBe(0)
    expect(M.viewCounts(model.targets, "retail", commands, []).backups.count).toBe(0)
    expect(M.viewCounts(model.targets, "era", commands, []).updates.count).toBe(2)
    const a = M.reduceStatus(fixture("status-attention"), NOW)
    expect(M.viewCounts(a.targets, "", a.commands, []).issues).toEqual({ count: 1, urgent: true })
    // New Lua errors count in Errors, always urgent; Issues counts problems only (.27).
    const erroring = JSON.parse(JSON.stringify(model.targets))
    erroring[0].errors = { "new": 3 }
    expect(M.viewCounts(erroring, "", [], []).errors).toEqual({ count: 3, urgent: true })
    expect(M.viewCounts(erroring, "", [], []).issues).toEqual({ count: 0, urgent: false })
    expect(M.viewCounts(erroring, "", [], [{ "urgent": false }]).issues).toEqual({ count: 1, urgent: false })
    // Every view has an entry.
    for (const v of M.VIEWS) expect([v, typeof all[v].count]).toEqual([v, "number"])
  })

  test("the filter cycles All, each target, All, both ways", () => {
    const targets = M.reduceStatus(fixture("status-updates"), NOW).targets
    expect(M.nextFilter(targets, "")).toBe("era")
    expect(M.nextFilter(targets, "era")).toBe("retail")
    expect(M.nextFilter(targets, "retail")).toBe("")
    expect(M.nextFilter(targets, "gone")).toBe("")
    expect(M.nextFilter([], "")).toBe("")
    expect(M.stepFilter(targets, "", -1)).toBe("retail")
    expect(M.stepFilter(targets, "retail", -1)).toBe("era")
    expect(M.stepFilter(targets, "era", -1)).toBe("")
    expect(M.stepFilter(targets, "gone", -1)).toBe("")
    expect(M.stepFilter(null, "", -1)).toBe("")
    expect(M.targetById(targets, "retail").id).toBe("retail")
    expect(M.targetById(targets, "")).toBeNull()
  })

  // The development machine's six clients (status-clients, list-clients): Mists Classic
  // runs, Retail and Classic Era each have an update, Anniversary is uninstalled.
  describe("the client switcher over six clients (1n2p.20)", () => {
    const CLIENTS = () => M.reduceStatus(fixture("status-clients"), NOW).targets
    const LISTS = () => M.reduceList(fixture("list-clients"))

    test("its options: All, the clients here by name with their counts and state, a missing one last", () => {
      expect(M.scopeOptions(CLIENTS())).toEqual([
        { value: "", label: "All clients · 2 updates" },
        { value: "classic", label: "Mists of Pandaria Classic · running" },
        { value: "era", label: "Classic Era · 1 update" },
        { value: "forever", label: "WoW: Forever" },
        { value: "retail", label: "Retail · 1 update" },
        { value: "wotlk", label: "Wrath 3.3.5a private server" },
        { value: "anniversary", label: "Burning Crusade Anniversary · not found" }])
    })

    test("t and T step through the clients here, never the missing one", () => {
      const targets = CLIENTS()
      const ring = [""]
      for (let at = M.stepFilter(targets, "", 1); at !== ""; at = M.stepFilter(targets, at, 1)) ring.push(at)
      expect(ring).toEqual(["", "classic", "era", "forever", "retail", "wotlk"])
      expect(M.stepFilter(targets, "", -1)).toBe("wotlk")
      // From the missing client (chosen in the Dropdown), t goes back to All.
      expect(M.stepFilter(targets, "anniversary", 1)).toBe("")
      expect(M.stepFilter(targets, "anniversary", -1)).toBe("")
    })

    test("the clients counted are the ones on this computer", () => {
      const r = M.reduceStatus(fixture("status-clients"), NOW)
      expect(M.liveTargets(r.targets).length).toBe(5)
      // The footer counts none of them (omad-8c50i.9): the open Dropdown names them.
      expect(M.footerText(r.summary, r.targets, "", NOW)).not.toMatch(/client/)
      expect(M.liveTargets(null)).toEqual([])
    })

    test("the panel opens on the one running client, else the last scope still here, else All", () => {
      const targets = CLIENTS()
      expect(M.openingScope(targets, "")).toBe("classic")
      expect(M.openingScope(targets, "era")).toBe("classic")
      const idle = targets.map((t) => Object.assign({}, t, { running: false }))
      expect(M.openingScope(idle, "era")).toBe("era")
      expect(M.openingScope(idle, "")).toBe("")
      // A missing client, or one no longer listed, is never a default scope.
      expect(M.openingScope(idle, "anniversary")).toBe("")
      expect(M.openingScope(idle, "gone")).toBe("")
      // Two running: neither is the one the player is about to care about.
      const two = targets.map((t) => Object.assign({}, t, { running: t.id === "classic" || t.id === "retail" }))
      expect(M.openingScope(two, "era")).toBe("era")
      expect(M.openingScope(null, "era")).toBe("")
    })

    test("a scope whose client is no longer listed falls back to All", () => {
      const targets = CLIENTS()
      expect(M.keptScope(targets, "retail")).toBe("retail")
      expect(M.keptScope(targets, "anniversary")).toBe("anniversary")
      expect(M.keptScope(targets, "gone")).toBe("")
      expect(M.keptScope(targets, "")).toBe("")
    })

    test("under All, each client's rows sit under its name and counts", () => {
      const targets = CLIENTS()
      const headers = (rows) => rows.filter((r) => r.group).map((r) => [r.group, r.groupCount, r.target])
      expect(headers(M.updateRows(LISTS(), "", targets)))
        .toEqual([["Classic Era", "1 update", "era"], ["Retail", "1 update", "retail"]])
      expect(headers(M.installedRows(LISTS(), "", targets)))
        .toEqual([["Classic Era", "1 addon", "era"], ["Retail", "1 addon", "retail"]])
      // Under one client, no header.
      expect(headers(M.installedRows(LISTS(), "retail", targets))).toEqual([])
      // A running client says so; one nobody can tell about says that.
      expect(M.clientGroup(targets, "classic", "")).toEqual({ title: "Mists of Pandaria Classic", count: "running" })
      const unknown = targets.map((t) => Object.assign({}, t, { running: false, runningUnknown: true }))
      expect(M.clientGroup(unknown, "era", "1 update")).toEqual({ title: "Classic Era", count: "can't tell if running · 1 update" })
      expect(M.clientGroup([], "era", "")).toEqual({ title: "era", count: "" })
    })

    test("a missing client's scope is one card: Rescan clients, and Forget through its own targets rm", () => {
      const targets = CLIENTS()
      const gone = M.targetById(targets, "anniversary")
      expect(M.forgetAction(gone).argv).toEqual(["omaddons", "targets", "rm", "anniversary"])
      expect(M.forgetAction(M.targetById(targets, "retail"))).toBeNull()
      expect(M.forgetAction(null)).toBeNull()
      // A purge is never offered here: the classifier refuses it, so no Forget.
      const purge = JSON.parse(JSON.stringify(gone))
      purge.issues[0].remediation = M.cliAction("omaddons targets rm anniversary --purge", ["omaddons", "targets", "rm", "anniversary", "--purge"], true)
      expect(M.forgetAction(purge)).toBeNull()
      for (const view of M.VIEWS) {
        const state = M.viewState(view, { service: { targets, lists: LISTS() }, filter: "anniversary", rows: 0, allRows: 3, query: "", nowMs: NOW })
        expect([view, state.state, state.sentence]).toEqual([view, "missing", ""])
        // No key presses either: no tooltip (omad-8c50i.46).
        expect(state.notices.map((n) => [n.sentence, n.body, n.actions.map((a) => [a.name, a.text, a.tooltip])])).toEqual([[
          "Burning Crusade Anniversary isn't on this computer any more", "Its folder is gone, or the game was uninstalled.",
          [["rescan", "Rescan clients", ""], ["forget", "Forget Burning Crusade Anniversary", ""]]]])
      }
      // Without its problem's command, Rescan alone.
      const quiet = targets.map((t) => (t.id === "anniversary" ? Object.assign({}, t, { issues: [] }) : t))
      const state = M.viewState("updates", { service: { targets: quiet }, filter: "anniversary", rows: 0, nowMs: NOW })
      expect(state.notices[0].actions.map((a) => a.name)).toEqual(["rescan"])
    })

    test("o opens the scoped client's AddOns, under All the cursored row's, never a guess or a missing one", () => {
      const targets = CLIENTS()
      expect(M.openTarget(targets, "retail", "").id).toBe("retail")
      expect(M.openTarget(targets, "retail", "era").id).toBe("retail")
      expect(M.openTarget(targets, "", "era").id).toBe("era")
      expect(M.openTarget(targets, "", "")).toBeNull()
      expect(M.openTarget(targets, "anniversary", "")).toBeNull()
      expect(M.openTarget(targets, "", "nosuch")).toBeNull()
    })

    test("the Backups and Issues sections name each client as status does", () => {
      const targets = CLIENTS()
      const sections = M.backupSections(null, "", NOW, targets)
      expect(sections.map((s) => [s.target, s.title, s.count])).toEqual([
        ["classic", "Mists of Pandaria Classic", "running"], ["era", "Classic Era", ""], ["forever", "WoW: Forever", ""],
        ["retail", "Retail", ""], ["wotlk", "Wrath 3.3.5a private server", ""]])
      const problems = M.issueRows(M.issueSections(targets, [], "", []))
      expect(problems.map((r) => [r.kind, r.target, r.client])).toEqual([["problem", "anniversary", "Burning Crusade Anniversary"]])
    })
  })

  test("o opens the selected client's AddOns, nothing without one", () => {
    const retail = M.targetById(M.reduceStatus(fixture("status-updates"), NOW).targets, "retail")
    expect(retail.clientDir.startsWith("/")).toBe(true)
    expect(M.addonsDirArgv(retail)).toEqual(["xdg-open", retail.clientDir + "/Interface/AddOns"])
    expect(M.addonsDirArgv({ clientDir: "/c/wow/" })).toEqual(["xdg-open", "/c/wow/Interface/AddOns"])
    expect(M.addonsDirArgv(null)).toBeNull()
    expect(M.addonsDirArgv({ clientDir: "" })).toBeNull()
    expect(M.addonsDirArgv({ clientDir: "-x" })).toBeNull()
  })

  test("u updates all, or the selected client", () => {
    expect(M.updateRequest("")).toEqual({ template: "update_all", slots: {}, label: "Update all" })
    expect(M.updateRequest("retail")).toEqual({ template: "update_target", slots: { target: "retail" }, label: "Update retail" })
    // The label names the client as `status` does.
    const targets = M.reduceStatus(fixture("status-updates"), NOW).targets
    expect(M.updateRequest("era", undefined, targets).label).toBe("Update Classic Era")
    expect(M.backupRequest("era", targets).label).toBe("Back up Classic Era")
    // An update runs as its preview, then its plan's apply (M4-D28).
    for (const r of [M.updateRequest(""), M.updateRequest("retail")]) {
      expect(() => M.buildArgv(r.template, r.slots, opts({ preview: true }))).not.toThrow()
      expect(reasonOf(() => M.buildArgv(r.template, r.slots, opts()))).toBe("preview_required")
    }
  })

  test("undo last: its label, its argv, or why not", () => {
    const after = M.reduceStatus(fixture("status-after-update"), NOW)
    const undo = M.undoAction(after.lastChange)
    expect(undo.label).toBe("Undo update on Classic Era and Retail")
    expect(undo.argv[1]).toBe("undo")
    expect(undo.why).toBe("")
    // A last change the cached status cannot tell (never a guessed run): Undo opens
    // History, where every change has its own (1n2p.30); "last change: unknown" is gone.
    expect(M.undoAction({ unknown: true })).toEqual({ label: "Undo: choose the change in History", argv: null, why: "", history: true })
    expect(JSON.stringify(M.COPY) + JSON.stringify(M.undoAction({ unknown: true }))).not.toContain("last change: unknown")
    expect(M.undoAction(null)).toEqual({ label: "Undo last", argv: null, why: "Nothing to undo" })
    const refused = JSON.parse(JSON.stringify(after.lastChange))
    refused.undo = { command: "rm -rf /", argv: null, runnable: false, destructive: true }
    expect(M.undoAction(refused).argv).toBeNull()
    // Never the command line (omad-8c50i.22).
    expect(M.undoAction(refused).why).toBe("The panel doesn't run this undo")
  })

  test("progress, the result's undo and a fix as text", () => {
    expect(M.progressFraction({ current: 1, total: 4 })).toBe(0.25)
    expect(M.progressFraction({ current: 9, total: 4 })).toBe(1)
    expect(M.progressFraction({ current: 0, total: 0 })).toBe(-1)
    expect(M.progressFraction(null)).toBe(-1)
    const undo = { action: "undo", command: "omaddons undo", argv: ["omaddons", "undo"], runnable: true }
    expect(M.resultUndo({ commands: [{ action: "update", runnable: true, argv: ["omaddons", "update"] }, undo] })).toBe(undo)
    expect(M.resultUndo({ commands: [Object.assign({}, undo, { runnable: false, argv: null })] })).toBeNull()
    // A change on several clients: the run's undo, never one client's.
    const run = { action: "undo_run", command: "omaddons undo --run 01M5", argv: ["omaddons", "undo", "--run", "01M5"], runnable: true }
    expect(M.resultUndo({ commands: [run, undo] })).toBe(run)
    expect(M.resultUndo(null)).toBeNull()
    expect(M.fixText({ ok: false, error: { fix: "this needs the Omarchy desktop", fix_argv: null } })).toBe("this needs the Omarchy desktop")
    expect(M.fixText({ ok: false, error: { fix: "omaddons status", fix_argv: ["omaddons", "status"] } })).toBe("")
    expect(M.fixText({ ok: false, error: { fix: "rm it", fix_argv: ["rm", "it"] } })).toBe("rm it")
    expect(M.fixText({ ok: true })).toBe("")
  })
})

// omad-8c50i.17: a failure's and a failed item's fix is a button named for what it does,
// from its argv's command, never its command line; clients by player name.
describe("a fix named for what it does", () => {
  const targets = [{ id: "retail", displayName: "Retail" }, { id: "era", displayName: "Classic Era" }]
  const named = (argv, alternative) => M.fixLabel({ argv, command: argv.join(" ") }, targets, alternative)

  test("each command its argv runs has its words", () => {
    const rows = [
      [["omaddons", "update", "-t", "era", "--", "Plater"], "Update Plater"],
      [["omaddons", "update", "-t", "era"], "Update Classic Era"],
      [["omaddons", "update"], "Update all"],
      [["omaddons", "install", "-t", "retail", "--", "gh:WeakAuras/WeakAuras2"], "Install WeakAuras2"],
      [["omaddons", "install", "-t", "retail", "--", "gh:WeakAuras/WeakAuras2@5.20.0"], "Install WeakAuras2"],
      [["omaddons", "install", "./Bar-2.1.0.zip", "-t", "retail"], "Install Bar-2.1.0.zip"],
      [["omaddons", "install", "-t", "era", "--", "wowi:12345"], "Install from WoWInterface"],
      [["omaddons", "install", "-t", "era", "--", "tukui:elvui"], "Install elvui"],
      [["omaddons", "install", "-t", "era", "--", "DBM"], "Install DBM"],
      [["omaddons", "install", "--reinstall", "-t", "retail", "--", "DBM"], "Repair DBM"],
      [["omaddons", "outdated", "--refresh"], "Check for updates"],
      [["omaddons", "search", "LibNowhere"], "Search for LibNowhere"],
      [["omaddons", "adopt", "-t", "retail"], "Take over Retail's addons"],
      [["omaddons", "adopt"], "Take over"],
      [["omaddons", "undo"], "Undo"],
      [["omaddons", "doctor", "explain", "fm-state-corrupt"], "Explain"],
      [["omaddons", "status"], "Refresh"],
      [["omaddons", "errors", "-t", "retail"], "Read Lua errors"],
      [["omaddons", "backup", "create", "-t", "retail"], "Back up Retail"],
      [["omaddons", "backup", "create"], "Back up every client"],
      [["omaddons", "targets", "rm", "era"], "Forget Classic Era"],
      // A client no status names: its id is all there is.
      [["omaddons", "backup", "create", "-t", "nosuch"], "Back up nosuch"],
      // A command the table doesn't know.
      [["omaddons", "help", "install"], "Try the fix"],
      [["omaddons", "targets"], "Try the fix"]
    ]
    for (const [argv, words] of rows) expect([argv, named(argv)]).toEqual([argv, words])
    expect(named(["omaddons", "help", "install"], true)).toBe("Try another way")
    expect(named(["omaddons", "update", "-t", "era", "--", "Plater"], true)).toBe("Update Plater")
    for (const action of [null, {}, { argv: null }]) expect(M.fixLabel(action, targets, false)).toBe("Try the fix")
    // A repair runs only in its bound flow: never a fix button, so never named here.
    const repair = { ok: false, error: { code: "x", message: "y", fix: "omaddons doctor fix --only=fm-state-corrupt",
      fix_argv: ["omaddons", "doctor", "fix", "--only=fm-state-corrupt"], alternatives: [] } }
    expect(M.fixButtons(repair, targets)).toEqual([])
    // A name too long for the narrowest panel is cut.
    expect(named(["omaddons", "update", "--", "A".repeat(40)])).toBe("Update " + "A".repeat(31) + "…")
    // Never a command line, an argv token or a known client's id.
    for (const [argv] of rows.slice(0, -3)) {
      expect([argv, /omaddons|\s-t\b|--|\b(retail|era)\b|gh:|wowi:/.test(named(argv))]).toEqual([argv, false])
    }
  })

  test("the failure card's and a partial result's fixes carry their names", () => {
    const failure = fixture("failure")
    expect(M.fixButtons(failure, targets).map((f) => [f.label, f.alternative])).toEqual(
      M.fixButtons(failure, targets).map((f, i) => [named(f.argv, i > 0), i > 0]))
    // Search for it stands for the fix: what is left is an alternative, named as one.
    expect(M.fixButtonsBesideSearch(fixture("install-unknown-name"), targets).map((f) => [f.label, f.alternative]))
      .toEqual([["Try another way", true]])
    const partial = JSON.parse(JSON.stringify(fixture("update")))
    partial.partial = true
    const item = partial.data.targets[0].items[0]
    Object.assign(item, { status: "failed", name: "Plater", error: { code: "download_failed", message: "the download stopped",
      fix: "omaddons update -t era -- Plater", fix_argv: ["omaddons", "update", "-t", "era", "--", "Plater"], alternatives: [],
      retryable: true, details: {} } })
    expect(M.itemFixes(partial, targets).map((f) => [f.label, f.command])).toEqual([["Update Plater", "omaddons update -t era -- Plater"]])
  })

  // omad-8c50i.63: a read the CLI offers as a fix would show its answer nowhere. The
  // panel goes where it shows that answer instead (`go`, run by PanelView.goTo), and a
  // read with no such place draws no button (`hidden`), its command still Copy command's.
  test("a read's fix goes to the view that shows it; a read with no place draws no button", () => {
    const all = targets.concat([{ id: "forever", displayName: "WoW: Forever" }])
    const failure = (fix, alternatives) => ({ ok: false, error: { code: "not_found", message: "m", fix: fix.join(" "), fix_argv: fix,
      alternatives: alternatives || [] } })
    const button = (argv) => {
      const f = M.fixButtons(failure(argv), all)[0]
      return [f.label, f.go || null, f.hidden === true]
    }
    const view = (name, target) => ({ kind: "view", view: name, target: target || "" })
    const rows = [
      [["omaddons", "backup", "list", "-t", "forever", "-v"], ["Show WoW: Forever's backups", view("backups", "forever"), false]],
      [["omaddons", "backup", "list"], ["Show the backups", view("backups"), false]],
      // A backup's id after it is one row of the same view.
      [["omaddons", "backup", "list", "-t", "era", "01M94ZA7CEY9WBM1X4BAGD8Y5P"], ["Show Classic Era's backups", view("backups", "era"), false]],
      [["omaddons", "history"], ["Open History", view("history"), false]],
      [["omaddons", "errors", "-t", "retail"], ["Read Lua errors", view("errors", "retail"), false]],
      [["omaddons", "list", "-t", "era"], ["Show Classic Era's addons", view("installed", "era"), false]],
      [["omaddons", "list"], ["Show the addons", view("installed"), false]],
      [["omaddons", "outdated"], ["Check for updates", { kind: "check", view: "", target: "" }, false]],
      [["omaddons", "status", "-v"], ["Refresh", { kind: "refresh", view: "", target: "" }, false]],
      // Explain and Search for it keep their own flows.
      [["omaddons", "doctor", "explain", "fm-state-corrupt"], ["Explain", null, false]],
      [["omaddons", "search", "LibNowhere"], ["Search for LibNowhere", null, false]],
      // An addon's read is its page (omad-8c50i.71), by ref or by an installed name.
      [["omaddons", "info", "gh:o/baz", "-t", "era"], ["Open its page", { kind: "page", view: "", target: "era", ref: "gh:o/baz" }, false]],
      [["omaddons", "info", "DBM"], ["Open its page", { kind: "page", view: "", target: "", ref: "DBM" }, false]],
      // A read the panel has no place for, or a form of one it does not show.
      [["omaddons", "info", "--changelog", "--", "DBM"], ["Try the fix", null, true]],
      [["omaddons", "targets"], ["Try the fix", null, true]],
      [["omaddons", "history", "--limit", "5"], ["Open History", null, true]],
      // A change runs, as before: no way, never hidden.
      [["omaddons", "update", "-t", "era", "--", "Plater"], ["Update Plater", null, false]],
      [["omaddons", "backup", "create", "-t", "retail"], ["Back up Retail", null, false]],
      [["omaddons", "adopt", "-t", "retail"], ["Take over Retail's addons", null, false]],
    ]
    for (const [argv, expected] of rows) expect([argv, button(argv)]).toEqual([argv, expected])
    // Every button, hidden or not, keeps the CLI's command: Copy command copies it.
    for (const [argv] of rows) expect([argv, M.fixButtons(failure(argv), all)[0].command]).toEqual([argv, argv.join(" ")])
    // An alternative goes the same way, named as one.
    const both = M.fixButtons(failure(["omaddons", "backup", "list", "-t", "era"], [{ display: "omaddons history", argv: ["omaddons", "history"] }]), all)
    expect(both.map((f) => [f.label, f.alternative, f.go])).toEqual([["Show Classic Era's backups", false, view("backups", "era")],
      ["Open History", true, view("history")]])
    // Beside Search for it, and on a partial result's items, too.
    const partial = JSON.parse(JSON.stringify(fixture("update")))
    partial.partial = true
    Object.assign(partial.data.targets[0].items[0], { status: "failed", name: "Plater", error: { code: "not_found", message: "m",
      fix: "omaddons history", fix_argv: ["omaddons", "history"], alternatives: [], retryable: false, details: {} } })
    expect(M.itemFixes(partial, all).map((f) => [f.label, f.go])).toEqual([["Open History", view("history")]])
    expect(M.fixButtonsBesideSearch(failure(["omaddons", "history"]), all).map((f) => [f.label, f.go])).toEqual([["Open History", view("history")]])
  })

  // omad-8c50i.77: a folder with no client fails target_not_found with the CLI's hint for a
  // terminal, `omaddons targets`. The panel shows that list nowhere, so the card draws no
  // button for it; Copy command still copies it. The rule is the fix's shape, never the
  // failure's code: a read with no place is no button, and a change with no words of its
  // own still is one.
  test("a fix the panel shows nowhere draws no button; a change with no words still does", () => {
    expect(M.fixButtons(fixture("targets-add-none"), []).map((f) => [f.command, f.hidden === true, f.runnable]))
      .toEqual([["omaddons targets", true, true]])
    const failure = (fix, alternatives) => ({ ok: false, error: { code: "not_found", message: "m", fix: fix.join(" "), fix_argv: fix,
      alternatives: alternatives || [] } })
    // A fix's button, or null for none; as an alternative beside an update when `alternative`.
    const shown = (words, alternative) => {
      const argv = ["omaddons"].concat(words)
      const fixes = alternative
        ? M.fixButtons(failure(["omaddons", "update", "-t", "retail", "--", "Bar"], [{ display: argv.join(" "), argv: argv }]), targets)
        : M.fixButtons(failure(argv), targets)
      const f = fixes[alternative ? 1 : 0]
      expect([words, f.command]).toEqual([words, argv.join(" ")])
      return f.hidden === true ? null : f.label
    }
    const rows = [
      // Reads the panel shows nowhere.
      [["targets"], null, null],
      [["targets", "-v"], null, null],
      [["help", "install"], null, null],
      [["info", "--releases", "--", "Foo"], null, null],
      // Reads with words of their own: the panel's way, or their own flow (omad-8c50i.63);
      // an addon's read is its page (omad-8c50i.71).
      [["info", "-t", "retail", "--", "Foo"], "Open its page", "Open its page"],
      [["status"], "Refresh", "Refresh"],
      [["list", "-t", "retail"], "Show Retail's addons", "Show Retail's addons"],
      [["outdated"], "Check for updates", "Check for updates"],
      [["search", "Foo"], "Search for Foo", "Search for Foo"],
      [["doctor", "explain", "fm-state-corrupt"], "Explain", "Explain"],
      // Changes with words.
      [["update", "-t", "retail", "--", "Foo"], "Update Foo", "Update Foo"],
      [["install", "-t", "retail", "--", "gh:o/foo"], "Install foo", "Install foo"],
      [["install", "--reinstall", "-t", "retail", "--", "Foo"], "Repair Foo", "Repair Foo"],
      [["undo"], "Undo", "Undo"],
      [["adopt", "-t", "retail"], "Take over Retail's addons", "Take over Retail's addons"],
      // A change with no words of its own.
      [["config", "set", "default_channel", "--", "beta"], "Try the fix", "Try another way"],
      [["pin", "-t", "retail", "--", "Foo"], "Try the fix", "Try another way"],
    ]
    for (const [words, fix, alternative] of rows) expect([words, shown(words, false), shown(words, true)]).toEqual([words, fix, alternative])
  })

  // omad-8c50i.71: a refusal that said an addon has no version for a client offered to
  // install it there all the same, as "Install {name}". The `--any-flavor` install is
  // "Install anyway", always after the fix, and its plan sheet says it may not load; the
  // `info` alternative is the addon's page; a catalog addon's refusal whose fix installs
  // that client's own build says so.
  describe("a refusal's Install anyway (omad-8c50i.71)", () => {
    const baz = () => M.reduceStatus(fixture("status-wrong-flavor"), NOW).targets
    const variants = () => M.reduceStatus(fixture("status-variants"), NOW).targets
    const buttons = (env, all) => M.fixButtons(env, all).map((f) => [f.label, f.alternative, f.hidden === true, f.go || null, f.argv.slice(1)])

    test("installName drops a WowAce revision and the path after it; every other name stays", () => {
      const rows = [
        ["wowace:bug-grabber", "bug-grabber"],
        ["wowace:bug-grabber#r152", "bug-grabber"],
        ["wowace:bug-grabber#r43:tmp/trunk/!BugGrabber", "bug-grabber"],
        ["wowace:bug-grabber@v12.1.1", "bug-grabber"],
        ["gh:o/qux", "qux"],
        ["wowi:23056", ""],
        ["BugGrabber", "BugGrabber"],
      ]
      for (const [operand, name] of rows) expect([operand, M.installName(operand)]).toEqual([operand, name])
    })

    test("the binary's refusal: Open its page, then Install anyway, each running what the CLI offered", () => {
      expect(buttons(fixture("install-wrong-flavor"), baz())).toEqual([
        ["Open its page", true, false, { kind: "page", view: "", target: "era", ref: "gh:o/baz" }, ["info", "gh:o/baz", "-t", "era"]],
        ["Install anyway", true, false, null, ["install", "gh:o/baz", "-t", "era", "--any-flavor"]],
      ])
      // 19a's (omad-8c50i.58): the client's own build first, named by its slug alone.
      expect(buttons(fixture("install-variant-refused"), variants()).map((b) => [b[0], b[1], b[2]])).toEqual([
        ["Install bug-grabber", false, false], ["Open its page", true, false], ["Install anyway", true, false]])
      // Install anyway is never the fix itself, whatever the order the CLI gave.
      const first = JSON.parse(JSON.stringify(fixture("install-wrong-flavor")))
      first.error.alternatives.reverse()
      expect(M.fixButtons(first, baz()).map((f) => f.label)).toEqual(["Install anyway", "Open its page"])
      expect(M.fixButtons(first, baz()).every((f) => f.alternative)).toBe(true)
    })

    test("fixLabel: --any-flavor is Install anyway; other installs and reads keep their words", () => {
      const all = baz()
      const named = (argv, alternative) => M.fixLabel({ argv: argv }, all, alternative)
      expect(named(["omaddons", "install", "X", "-t", "era", "--any-flavor"], true)).toBe("Install anyway")
      expect(named(["omaddons", "install", "X", "-t", "era", "--any-flavor"], false)).toBe("Install anyway")
      expect(named(["omaddons", "install", "X", "-t", "era"], true)).toBe("Install X")
      expect(named(["omaddons", "install", "--reinstall", "-t", "era", "--", "X"], false)).toBe("Repair X")
      expect(named(["omaddons", "info", "X", "-t", "era"], true)).toBe("Open its page")
      expect(named(["omaddons", "info", "--releases", "--", "X"], true)).toBe("Try another way")
    })

    test("a catalog addon's refusal whose fix installs the client's own build says so; any other keeps its words", () => {
      const argv = (target, ref) => M.standardFlags(opts({ label: "Install" }), true, true, "", false).concat(["install", "-t", target, "--", ref])
      const variant = fixture("install-variant-refused").error
      const wotlk = variant.details.target
      const said = (error, all, ctx) => {
        const w = M.errorWords(error, Object.assign({ targets: all }, ctx))
        return [w.title, w.sentence]
      }
      const client = M.targetById(variants(), wotlk).displayName
      const own = ["BugGrabber needs its own build on " + client,
        "This build is made for other versions of the game. Install its build for " + client + " instead."]
      // By the name the request carries, and by the ref's slug when it carries none.
      expect(said(variant, variants(), { argv: argv(wotlk, "wowace:bug-grabber"), addon: "BugGrabber" })).toEqual(own)
      expect(said(variant, variants(), { argv: argv(wotlk, "wowace:bug-grabber") })[0]).toBe("bug-grabber needs its own build on " + client)
      // wrong_flavor with the same fix says the same.
      expect(said(Object.assign({}, variant, { code: "wrong_flavor" }), variants(), { argv: argv(wotlk, "wowace:bug-grabber"), addon: "BugGrabber" }))
        .toEqual(own)
      // The binary's wrong-flavor refusal: no fix, so today's words.
      expect(said(fixture("install-wrong-flavor").error, baz(), { argv: argv("era", "gh:o/baz"), addon: "Baz" }))
        .toEqual(["Baz has no version for Classic Era", "Its newest version is built for other versions of the game."])
      // An own-build-shaped fix on another client, or of another slug: today's words.
      const today = ["BugGrabber has no version for " + client, "Its newest version is built for other versions of the game."]
      for (const fix of [["omaddons", "install", "wowace:bug-grabber#r152", "-t", "retail"],
        ["omaddons", "install", "wowace:bug-sack#r152", "-t", wotlk],
        ["omaddons", "install", "wowace:bug-grabber", "-t", wotlk],
        ["omaddons", "install", "gh:o/bug-grabber", "-t", wotlk]]) {
        const other = Object.assign({}, variant, { fix_argv: fix, fix: fix.join(" ") })
        expect([fix, said(other, variants(), { argv: argv(wotlk, "wowace:bug-grabber"), addon: "BugGrabber" })]).toEqual([fix, today])
      }
    })

    test("an install made under --any-flavor: its plan sheet's urgent line, by the warning's code", () => {
      const spec = { mode: "match", shown: [], again: false, path: "install", context: CONTEXT, targets: baz() }
      const sheet = M.previewDecision(spec, fixture("any-flavor-preview")).sheet
      expect(sheet.title).toBe("Install Baz on Classic Era?")
      expect(sheet.effects.filter((e) => e.kind === "any_flavor").map((e) => [e.kind, e.severity, e.text]))
        .toEqual([["any_flavor", "urgent", "Not made for Classic Era: it may not load."]])
      // Without the warning, no such line; a warning that only says it in its text, none.
      for (const warnings of [[], [{ code: "out_of_date", message: "installed under --any-flavor on era", targets: [] }]]) {
        const env = Object.assign({}, fixture("any-flavor-preview"), { warnings: warnings })
        expect(M.previewDecision(spec, env).sheet.effects.filter((e) => e.kind === "any_flavor")).toEqual([])
      }
      // Two clients' items: the line names neither.
      expect(M.commonEffects({ warnings: [{ code: "any_flavor" }], data: {} }, [{ client: "Retail" }, { client: "Classic Era" }], [])
        .map((e) => e.text)).toEqual(["Not made for this client: it may not load."])
    })

    test("the any_flavor warning has words, and no allowlist line excuses it", () => {
      expect(Object.keys(M.WARNING_WORDS.any_flavor({}))).toEqual(["title", "sentence", "buttons"])
      expect(fs.readFileSync(path.join(__dirname, "copy_allowlist.txt"), "utf8")).not.toContain('"any_flavor"')
    })
  })

  // Every read the CLI's paths hold, offered bare as a fix, decided: the panel's way to it,
  // its own flow (Explain, Search for it), or no button. A new read path fails here until
  // it is decided.
  test("every read path has a way, its own flow, or no button", () => {
    const decided = {
      "status": "refresh", "outdated": "check", "list": "view:installed", "errors": "view:errors", "history": "view:history",
      "backup list": "view:backups", "doctor explain": "own", "search": "own",
      "info": "hidden", "plans show": "hidden", "net-log": "hidden", "doctor": "hidden", "doctor diagnose": "hidden",
      "doctor diff": "hidden", "backup": "hidden", "targets": "hidden", "config": "hidden", "config get": "hidden",
      "config path": "hidden", "omarchy": "hidden", "omarchy status": "hidden", "completions": "hidden", "robot-docs": "hidden",
      "robot-docs schema": "hidden", "robot-docs errors": "hidden", "robot-docs guide": "hidden", "capabilities": "hidden",
      "help": "hidden",
    }
    const reads = Object.keys(M.CLI_PATHS).filter((p) => !M.CLI_PATHS[p].mutates)
    expect(reads.slice().sort()).toEqual(Object.keys(decided).sort())
    for (const path of reads) {
      const argv = ["omaddons"].concat(path.split(" "))
      const [fix] = M.fixButtons({ ok: false, error: { code: "x", message: "m", fix: argv.join(" "), fix_argv: argv, alternatives: [] } }, targets)
      const got = fix.go ? fix.go.kind + (fix.go.view ? ":" + fix.go.view : "") : fix.hidden ? "hidden" : "own"
      expect([path, got]).toEqual([path, decided[path]])
    }
  })
})

// omad-z5il: an addon page's Install it of a name no source is known for fails not_found,
// its fix a search; the failure card offers Search for it on that name instead.
describe("a not_found whose fix searches", () => {
  const unknown = () => fixture("install-unknown-name")

  test("the binary's answer names the word, and Search for it stands for its fix", () => {
    const env = unknown()
    expect([env.error.code, env.error.fix_argv]).toEqual(["not_found", ["omaddons", "search", "LibNowhere"]])
    expect(M.searchFixOf(env)).toBe("LibNowhere")
    // The search is no button of its own; the help that is left is an alternative.
    expect(M.fixButtons(env).map((f) => f.argv)).toEqual([["omaddons", "search", "LibNowhere"], ["omaddons", "help", "install"]])
    const left = M.fixButtonsBesideSearch(env)
    expect(left.map((f) => [f.argv, f.runnable, f.alternative])).toEqual([[["omaddons", "help", "install"], true, true]])
  })

  test("the shape is the code and the fix argv, never the message", () => {
    const env = unknown()
    expect(M.searchFixOf(Object.assign({}, env, { error: Object.assign({}, env.error, { message: "", fix: "" }) }))).toBe("LibNowhere")
    const as = (error) => ({ ok: false, error: Object.assign({}, unknown().error, error) })
    // Another code with the same fix, or the words without the argv: no Search for it.
    expect(M.searchFixOf(as({ code: "invalid_args" }))).toBe("")
    expect(M.searchFixOf(as({ fix_argv: null, fix: "omaddons search LibNowhere" }))).toBe("")
    // A search fix with flags, or not a single word after `search`, keeps today's card.
    for (const argv of [["omaddons", "search", "--catalog", "LibNowhere"], ["omaddons", "search", "--", "LibNowhere"],
      ["omaddons", "search"], ["omaddons", "search", ""], ["omaddons", "search", " "], ["omaddons", "search", "Lib\u001bNowhere"],
      ["omaddons", "search", 7], ["omaddons", "targets"], ["omaddons-x", "search", "LibNowhere"]]) {
      expect([argv, M.searchFixOf(as({ fix_argv: argv }))]).toEqual([argv, ""])
    }
    expect(M.searchFixOf(null)).toBe("")
    expect(M.searchFixOf({ ok: true, data: {} })).toBe("")
  })

  test("other failures keep their fixes as they were", () => {
    const failure = fixture("failure")
    expect(M.searchFixOf(failure)).toBe("")
    expect(M.fixButtonsBesideSearch(failure)).toEqual(M.fixButtons(failure))
    expect(M.fixButtonsBesideSearch(failure).some((f) => f.alternative === true)).toBe(false)
    const other = { ok: false, error: { code: "not_found", message: "no target named era", fix: "omaddons targets",
      fix_argv: ["omaddons", "targets"], alternatives: [{ display: "omaddons help install", argv: ["omaddons", "help", "install"] }] } }
    expect(M.searchFixOf(other)).toBe("")
    expect(M.fixButtonsBesideSearch(other)).toEqual(M.fixButtons(other))
    expect(M.fixButtonsBesideSearch(other).map((f) => f.argv)).toEqual([["omaddons", "targets"], ["omaddons", "help", "install"]])
  })
})

describe("the Updates and Installed views", () => {
  const STATUS = () => M.reduceStatus(fixture("status-updates"), NOW).targets

  test("a ref's source kind", () => {
    expect(["gh:o/r", "wowi:123", "tukui:elvui", "git:host/o/r", "wowace:bug-grabber", "https://x/y.zip", "./Foo.zip", "", null]
      .map(M.sourceKind)).toEqual(["gh", "wowi", "tukui", "git", "wowace", "file", "file", "file", "file"])
  })

  test("updates per client: updates first, each client's header on its first row, in every scope", () => {
    const lists = M.reduceList(fixture("list"))
    const all = M.updateRows(lists, "", STATUS())
    // Each client's header is its player name and its updates, on its first row only.
    expect(all.map((r) => [r.group, r.groupCount, r.target, r.name, r.kind, r.version, r.latest]))
      .toEqual([["Classic Era", "2 updates", "era", "Bar", "update", "v1", "v2"], ["", "", "era", "Foo", "update", "v1", "v2"],
        ["Retail", "2 updates", "retail", "Bar", "update", "v1", "v2"], ["", "", "retail", "Foo", "update", "v1", "v2"]])
    expect(M.updateCount(all)).toBe(4)
    // A running client says so in its header.
    const running = M.reduceStatus(fixture("status-running"), NOW).targets
    expect(M.updateRows(lists, "", running).filter((r) => r.group).map((r) => [r.group, r.groupCount]))
      .toEqual([["Classic Era", "2 updates"], ["Retail", "running · 2 updates"]])
    // Without `status`'s clients, the header falls back to the id.
    expect(M.updateRows(lists, "", [])[0].group).toBe("era")
    // Under one client its header shows too, so Update {client} keeps its place (omad-224l).
    const retail = M.updateRows(lists, "retail", STATUS())
    expect(retail.map((r) => [r.group, r.groupTarget, r.groupUpdates, r.name])).toEqual([["Retail", "retail", 2, "Bar"], ["", "", 0, "Foo"]])
    expect(M.updateCount(retail)).toBe(2)
    expect(M.updateRows(null, "", [])).toEqual([])
    // Update all shows under All only past one client with updates (omad-sj3y).
    expect(M.updateClients(all)).toBe(2)
    expect(M.updateClients(retail)).toBe(1)
    expect(M.updateClients(all.map((r) => (r.target === "era" ? { ...r, kind: "failed" } : r)))).toBe(1)
    expect(M.updateClients([])).toBe(0)
    expect(M.updateClients(null)).toBe(0)
  })

  // The foreground and background of six Omarchy themes (their colors.toml, 2026-11-08),
  // light and dark: the dim colour must dim on both and stay at 4.5:1 (§5.1, UX-44).
  const THEMES = {
    "rose-pine": ["#575279", "#faf4ed"], "catppuccin-latte": ["#4c4f69", "#eff1f5"], "white": ["#000000", "#ffffff"],
    "tokyo-night": ["#a9b1d6", "#1a1b26"], "everforest": ["#d3c6aa", "#2d353b"], "vantablack": ["#ffffff", "#000000"],
  }

  test("the dim colour reaches 4.5:1, under the cursor's tint too, and dims on light themes", () => {
    const alphas = {}
    for (const [name, [fg, bg]] of Object.entries(THEMES)) {
      const dim = M.dimColor(fg, bg)
      expect(M.contrastRatio(dim, bg), name).toBeGreaterThanOrEqual(M.DIM_MIN_CONTRAST)
      // A cursored row's meta line sits on the kit's cursor tint (1n2p.40).
      const cursor = M.mixColor(fg, bg, M.CURSOR_TINT_ALPHA)
      expect(M.contrastRatio(dim, cursor), name + ": under the cursor").toBeGreaterThanOrEqual(M.DIM_MIN_CONTRAST)
      expect(M.contrastRatio(dim, bg), name + ": dimmer than the foreground").toBeLessThan(M.contrastRatio(fg, bg))
      alphas[name] = M.dimAlpha(fg, bg)
    }
    // The values the design doc's §5.1 quotes, raised by the cursor's tint (1n2p.40;
    // on the popup alone they were 0.84, 0.82, 0.55, 0.69, 0.71 and 0.55).
    expect(alphas).toEqual({ "rose-pine": 0.89, "catppuccin-latte": 0.87, "white": 0.59, "tokyo-night": 0.76,
      "everforest": 0.81, "vantablack": 0.55 })
  })

  test("colours read from QML values, objects and hex strings; contrast is WCAG's", () => {
    expect(M.rgbOf("#ff0000")).toEqual({ r: 1, g: 0, b: 0 })
    expect(M.rgbOf("#80ff0000")).toEqual({ r: 1, g: 0, b: 0 })
    expect(M.rgbOf({ r: 0.5, g: 0.5, b: 0.5, a: 1 })).toEqual({ r: 0.5, g: 0.5, b: 0.5 })
    expect(M.rgbOf("red")).toBeNull()
    expect(M.contrastRatio("#000000", "#ffffff")).toBeCloseTo(21, 5)
    expect(M.contrastRatio("#777777", "#777777")).toBeCloseTo(1, 5)
    expect(M.contrastRatio("nope", "#ffffff")).toBe(1)
    expect(M.mixColor("#ffffff", "#000000", 0.5)).toBe("#808080")
    // A foreground that cannot reach 4.5:1 is used as it is.
    expect(M.dimAlpha("#777777", "#808080")).toBe(1)
  })

  test("stableSort keeps ties in their input order, whatever the engine's sort", () => {
    const items = [["b", 1], ["a", 1], ["c", 0], ["d", 1], ["e", 0]]
    const byRank = (x, y) => x[1] - y[1]
    // The adversary is real: a plain sort under it reverses ties.
    expect(withTiesReversed(() => items.slice().sort(byRank)).map((i) => i[0])).toEqual(["e", "c", "d", "a", "b"])
    expect(withTiesReversed(() => M.stableSort(items, byRank)).map((i) => i[0])).toEqual(["c", "e", "b", "a", "d"])
    expect(items.map((i) => i[0])).toEqual(["b", "a", "c", "d", "e"])
    expect(M.stableSort([], byRank)).toEqual([])
  })

  test("updates keep list -v's order within a kind, whatever the engine's sort", () => {
    const env = JSON.parse(JSON.stringify(fixture("list")))
    const template = env.data.targets[1].addons[0]
    const names = []
    env.data.targets[1].addons = []
    for (let i = 0; i < 40; i++) {
      const name = "Addon" + String(i + 1).padStart(3, "0")
      names.push(name)
      env.data.targets[1].addons.push(Object.assign(JSON.parse(JSON.stringify(template)), {
        name, version: "v1", latest: { version: "v2", status: i % 5 === 3 ? "blocked" : "update_available" } }))
    }
    const rows = withTiesReversed(() => M.updateRows(M.reduceList(env), "retail", STATUS()))
    const blocked = names.filter((n, i) => i % 5 === 3)
    expect(rows.map((r) => r.name)).toEqual(names.filter((n) => blocked.indexOf(n) === -1).concat(blocked))
  })

  test("pinned with a newer release, blocked and failed follow, each said in words", () => {
    const env = JSON.parse(JSON.stringify(fixture("list-markers")))
    const addons = env.data.targets[0].addons
    addons.push(Object.assign({}, addons[0], { name: "Zed", latest: { version: "v9", status: "blocked" } }))
    addons.push(Object.assign({}, addons[0], { name: "Aaa", latest: { version: null, status: "failed" } }))
    addons.push(Object.assign({}, addons[0], { name: "Old", pinned: true, latest: { version: "v1", status: "pinned" } }))
    addons.push(Object.assign({}, addons[0], { name: "Mid", pinned: false,
      latest: { version: "v9", status: "skipped_release", release_id: "gh:o/mid@v9", revision: null } }))
    const running = JSON.parse(JSON.stringify(fixture("status-running")))
    const rows = M.updateRows(M.reduceList(env), "retail", M.reduceStatus(running, NOW).targets)
    expect(rows.map((r) => [r.name, r.kind, r.meta])).toEqual([
      ["Bar", "update", "Retail is running"], ["Foo", "update", "Retail is running"],
      ["Baz", "pinned", "pinned at " + rows[2].version + " · " + rows[2].latest + " available"],
      ["Mid", "skipped", "Skipped v9 · " + rows[3].version + " stays until the next release"],
      ["Zed", "blocked", "v9 is out, but it doesn't load on Retail"],
      ["Aaa", "failed", "Couldn't check GitHub for a new release"]])
    expect(rows.every((r) => r.reload)).toBe(true)
    // A band per kind, and no state glyph (omad-8c50i.47): the versions or the meta line
    // say the kind in words. A failed check offers Check again, never Update.
    expect(rows.map((r) => [r.kind, r.band, !!(r.fromVersion && r.toVersion), "glyph" in r])).toEqual([
      ["update", "accent", true, false], ["update", "accent", true, false], ["pinned", "", false, false],
      ["skipped", "", false, false], ["blocked", "", false, false], ["failed", "urgent", false, false]])
    // A row a change just updated: the accent band, "Updated", the new version alone.
    const doneEnv = JSON.parse(JSON.stringify(fixture("list-markers")))
    const bar = firstWaiting(doneEnv)
    bar.latest = { version: bar.version, status: "current" }
    const done = M.updateRows(M.reduceList(doneEnv), "retail", [], { done: { ["retail/" + bar.name]: "Updated" } })
      .find((r) => r.kind === "done")
    expect([done.band, done.meta, done.fromVersion, done.toVersion, "glyph" in done]).toEqual(["accent", "Updated", "", bar.version, false])
    // An update row offers Skip this release; a skipped one Offer again, on the same key.
    expect(rows[0].actions.map((a) => a.name)).toEqual(["update", "notes", "pin", "skip"])
    expect(rows[0].actions[3].tooltip).toBe("Skip this release (S)")
    // Offer again first: a narrow row shows only its first action.
    expect(rows[3].actions.map((a) => [a.name, a.tooltip])).toEqual([["skip", "Offer again (S)"], ["notes", "Release notes (e)"],
      ["pin", "Pin (p)"]])
    expect(rows[5].actions.map((a) => a.name)).toEqual(["check"])
    expect(rows[5].actions[0].tooltip).toBe("Check again (c)")
    expect([rows[0].fromVersion, rows[0].toVersion, rows[2].toVersion]).toEqual([rows[0].version, rows[0].latest, ""])
  })

  test("Skip this release and Offer again name the row's release exactly, or offer nothing", () => {
    const row = (kind, releaseId, revision) => ({ "kind": kind, "target": "retail", "name": "BugGrabber", "latest": "v12.1.1",
      "latestReleaseId": releaseId, "latestRevision": revision })
    const id = "wowace:bug-grabber@v12.1.1"
    const cases = [
      ["an update without a revision", row("update", "gh:o/foo@v2", null), "skip_release",
        { target: "retail", addon: "BugGrabber", release_id: "gh:o/foo@v2" }],
      ["an update with one", row("update", id, 1402), "skip_release_rev",
        { target: "retail", addon: "BugGrabber", release_id: id, revision: "1402" }],
      ["a skipped release without a revision", row("skipped", "gh:o/foo@v2", null), "unskip_release",
        { target: "retail", addon: "BugGrabber", release_id: "gh:o/foo@v2" }],
      ["a skipped release with one", row("skipped", id, 1402), "unskip_release_rev",
        { target: "retail", addon: "BugGrabber", release_id: id, revision: "1402" }],
      ["no release id", row("update", null, null), null, null],
      ["an id that is no release", row("update", "v2", null), null, null],
      ["an id with a space", row("update", "gh:o/foo@v 2", null), null, null],
      ["a revision that is no number", row("skipped", id, "1402"), null, null],
      ["a revision past a u32", row("skipped", id, 4294967296), null, null],
      ["a pinned row", row("pinned", id, 1402), null, null],
    ]
    for (const [name, r, template, slots] of cases) {
      const action = M.rowAction(r, "skip")
      expect([name, action ? action.template : null, action ? action.slots : null]).toEqual([name, template, slots])
      if (!action) continue
      // The action builds: every slot passes its grammar, and the release is one element.
      const argv = M.buildArgv(action.template, action.slots, opts({ label: action.label, preview: true })).argv
      expect([name, argv.filter((a) => a.startsWith("--release=") || a.startsWith("--revision="))]).toEqual([name,
        ["--release=" + slots.release_id].concat(slots.revision ? ["--revision=" + slots.revision] : [])])
    }
    // A row that cannot be named exactly shows no Skip action at all.
    const env = JSON.parse(JSON.stringify(fixture("list-markers")))
    const waiting = env.data.targets[0].addons.find((a) => a.latest && a.latest.status === "update_available") // ubs:ignore — a release's update status, no secret
    waiting.latest.release_id = "not a release"
    const rows = M.updateRows(M.reduceList(env), "retail", [])
    const shown = rows.find((r) => r.name === waiting.name)
    expect([shown.kind, shown.actions.map((a) => a.name)]).toEqual(["update", ["update", "notes", "pin"]])
  })

  test("updates are ordered by kind, then by name; a filter keeps its matches", () => {
    const env = JSON.parse(JSON.stringify(fixture("list-markers")))
    const addons = env.data.targets[0].addons
    addons.push(Object.assign({}, addons[0], { name: "aardvark", latest: { version: "v9", status: "update_available" } }))
    addons.push(Object.assign({}, addons[0], { name: "Zulu", latest: { version: "v9", status: "update_available" } }))
    const rows = M.updateRows(M.reduceList(env), "retail", [])
    const updates = rows.filter((r) => r.kind === "update").map((r) => r.name)
    expect(updates).toEqual([...updates].sort((a, b) => a.toLowerCase() < b.toLowerCase() ? -1 : 1))
    expect(updates[0]).toBe("aardvark")
    const matched = M.updateRows(M.reduceList(env), "retail", [], { query: "zlu" })
    expect(matched.map((r) => r.name)).toEqual(["Zulu"])
    expect(M.updateRows(M.reduceList(env), "retail", [], { query: "nothing like it" })).toEqual([])
  })

  // The first addon of a `list` envelope's first client with an update waiting.
  const firstWaiting = (env) => env.data.targets[0].addons.find((a) => !!a.latest && ["update_available"].includes(a.latest.status))

  test("a release's age, from its date; none without one", () => {
    const at = Date.parse("2026-11-08T12:00:00Z")
    const age = (iso) => M.releaseAge(iso, at)
    expect([age("2026-11-08T09:00:00Z"), age("2026-11-07T11:00:00Z"), age("2026-11-01T12:00:00Z"), age("2026-07-01T00:00:00Z"),
      age("2023-01-01T00:00:00Z"), age(null), age("nonsense")])
      .toEqual(["out today", "1 day old", "7 days old", "4 months old", "3 years old", "", ""])
    const env = JSON.parse(JSON.stringify(fixture("list-markers")))
    const bar = firstWaiting(env)
    bar.latest.published_at = "2026-11-06T12:00:00Z"
    const rows = M.updateRows(M.reduceList(env), "retail", [], { nowMs: at })
    expect(rows.find((r) => r.name === bar.name).meta).toBe("2 days old")
  })

  test("a row a change just updated stays a moment, said so, in its update's place", () => {
    const env = JSON.parse(JSON.stringify(fixture("list-markers")))
    const bar = firstWaiting(env)
    bar.latest = { version: bar.version, status: "current" }
    const key = "retail/" + bar.name
    expect(M.updateRows(M.reduceList(env), "retail", []).some((r) => r.key === key)).toBe(false)
    const done = M.updateRows(M.reduceList(env), "retail", [], { done: { [key]: "Updated" } })
    const row = done.find((r) => r.key === key)
    expect([row.kind, row.meta, row.fromVersion, row.toVersion, row.actions]).toEqual(["done", "Updated", "", bar.version, []])
    expect(M.updateCount(done)).toBe(M.updateCount(M.updateRows(M.reduceList(env), "retail", [])))
  })

  test("a client header updates that client only, by its player name", () => {
    const lists = M.reduceList(fixture("list"))
    const targets = M.reduceStatus(fixture("status-updates"), NOW).targets
    const rows = M.updateRows(lists, "", targets)
    const header = rows.find((r) => r.groupTarget === "retail")
    expect([header.group, header.groupUpdates > 0]).toEqual(["Retail", true])
    const request = M.groupUpdateRequest("retail", rows, targets)
    expect([request.template, request.slots, request.label]).toEqual(["update_target", { target: "retail" }, "Update Retail"])
    expect(request.shown.every((s) => s.target_id === "retail")).toBe(true)
    expect(request.shown.length).toBe(header.groupUpdates)
  })

  test("every pending release note, how far behind, and a safe link only", () => {
    const row = { target: "retail", name: "Foo" }
    const at = Date.parse("2026-11-08T12:00:00Z")
    const data = { changelog: { source: "github", truncated: false, more_url: "https://github.com/o/foo/releases",
      entries: [{ version: "v3", published_at: "2026-11-07T12:00:00Z", text: "Third" }, { version: "v2", published_at: null, text: "" }] } }
    const notes = M.releaseNotes({ selection: { target: "retail", addon: "Foo" }, data }, row, at)
    expect([notes.state, notes.behind, notes.link]).toEqual(["ready", "2 releases behind", "More on GitHub"])
    expect(notes.entries).toEqual([{ version: "v3", date: "1 day old", text: "Third" }, { version: "v2", date: "", text: "No release notes" }])
    expect(M.releaseNotes({ selection: { target: "retail", addon: "Bar" }, data }, row, at).state).toBe("reading")
    expect(M.releaseNotes(null, row, at).state).toBe("reading")
    const failed = M.releaseNotes({ selection: { target: "retail", addon: "Foo" }, data: null, failed: "timeout" }, row, at)
    expect([failed.state, failed.failed]).toEqual(["failed", "The release notes could not be read: timeout"])
    const cut = M.releaseNotes({ selection: { target: "retail", addon: "Foo" },
      data: { changelog: { truncated: true, more_url: "http://evil.example/x", entries: data.changelog.entries } } }, row, at)
    expect([cut.behind, cut.url, cut.link]).toEqual(["2+ releases behind", "", ""])
  })

  // omad-8c50i.52: with no changelog at all, the row's notes say the CLI's reason in the
  // page's words; with one, `why` is "" and the entries are as before.
  test("an update's notes say why there are none", () => {
    const row = { target: "retail", name: "Foo" }
    const at = Date.parse("2026-11-08T12:00:00Z")
    const read = (data) => {
      const n = M.releaseNotes({ selection: { target: "retail", addon: "Foo" }, data }, row, at)
      return [n.state, n.entries.length, n.why, n.behind, n.link]
    }
    table([
      ["not_supported", { changelog: null, changelog_unavailable: "not_supported" },
        ["ready", 0, "Its source has no release notes.", "", ""]],
      ["fetch_failed", { changelog: null, changelog_unavailable: "fetch_failed" }, ["ready", 0, "Its source didn't answer.", "", ""]],
      ["offline", { changelog: null, changelog_unavailable: "offline" }, ["ready", 0, "Not read: omaddons is offline.", "", ""]],
      ["no_releases", { changelog: null, changelog_unavailable: "no_releases" }, ["ready", 0, "Its source lists no releases.", "", ""]],
      ["unknown", { changelog: null, changelog_unavailable: "wat" }, ["ready", 0, "No release notes.", "", ""]],
      ["no_reason", { changelog: null }, ["ready", 0, "No release notes.", "", ""]],
      ["an_object_reason", { changelog: null, changelog_unavailable: { reason: "not_supported" } }, ["ready", 0, "No release notes.", "", ""]],
      ["no_data", null, ["ready", 0, "No release notes.", "", ""]],
      // A changelog with no entries (the list said an update was waiting; the read found
      // none newer): no reason, so the view keeps "No newer release notes".
      ["no_entries", { changelog: { entries: [], truncated: false, more_url: "https://github.com/o/foo/releases" } },
        ["ready", 0, "", "", "More on GitHub"]],
      ["entries", { changelog: { entries: [{ version: "v2", text: "Fixes." }], truncated: false, more_url: "" } },
        ["ready", 1, "", "1 release behind", ""]],
    ], read)
    const failed = M.releaseNotes({ selection: { target: "retail", addon: "Foo" }, data: null, failed: "timeout" }, row, at)
    expect([failed.state, failed.why]).toEqual(["failed", ""])
    // The real read of a WowAce addon.
    expect(read(fixture("info-wowace").data)).toEqual(["ready", 0, "Its source has no release notes.", "", ""])
  })

  test("nothing to update says when it was checked", () => {
    const targets = M.reduceStatus(fixture("status-running"), NOW).targets
    const oldest = M.oldestCheck(targets, "")
    const at = Date.parse(oldest) + 25 * 60000
    const state = M.viewState("updates", { service: { lists: M.reduceList(fixture("list")), targets: targets }, rows: 0, allRows: 0, nowMs: at })
    expect([state.state, state.sentence]).toEqual(["empty", "All up to date. Checked 25 min ago."])
    expect(M.oldestCheck(targets, "nosuch")).toBeNull()
  })

  test("installed rows carry their markers and Enter's action", () => {
    const env = JSON.parse(JSON.stringify(fixture("list-markers")))
    env.data.targets[0].addons[1].reason = "dependency"
    env.data.targets[0].addons[1].orphan = true
    const rows = M.installedRows(M.reduceList(env), "")
    // Problems first (its folder gone, its files changed), then the rest.
    expect(rows.map((r) => [r.group, r.name, r.source, r.markers, r.primary])).toEqual([
      ["retail", "Bar", "gh", ["missing"], "reinstall"],
      ["", "Foo", "gh", ["modified"], "reinstall"],
      ["", "Baz", "gh", ["dep", "orphan", "pinned"], ""]])
    // The state in words: chips at a glance, the most urgent first; the meta line says
    // its source and what the chips cannot (design doc §2.3, §6.3).
    expect(rows.map((r) => [r.chips.map((c) => (c.urgent ? "!" : "") + c.text), r.meta, r.band])).toEqual([
      [["!folder gone", "update ready"], "GitHub · its folder is gone", "urgent"],
      [["!changed on disk", "update ready"], "GitHub · 1 file changed on disk", "urgent"],
      [["pinned", "not needed"], "GitHub · nothing needs it any more", ""]])
    // A problem's first button repairs; every row pins and removes. This home has no
    // backup, so no row offers Restore its settings (omad-8c50i.74).
    expect(rows[0].actions.map((a) => a.name)).toEqual(["repair", "update", "pin", "remove"])
    // Enter opens the addon's page (.23), so Repair is a button of its own.
    expect(rows[0].actions[0].tooltip).toBe("Repair")
    expect(rows[2].actions.map((a) => [a.name, a.tooltip])).toEqual([["pin", "Unpin (p)"], ["remove", "Remove (x)"]])
    const named = M.installedRows(M.reduceList(env), "", [{ id: "retail", key: "", displayName: "Retail" }])
    expect(named[2].restore).toEqual({ offered: false, folder: false, why: "No backup of Retail can be restored." })
    const plain = M.installedRows(M.reduceList(fixture("list")), "retail")
    // Waiting updates before the rest, then the addon omaddons does not manage here.
    expect(plain.map((r) => [r.kind, r.name, r.primary, r.band])).toEqual([["addon", "Bar", "update", "accent"],
      ["addon", "Foo", "update", "accent"], ["addon", "Baz", "", ""], ["unmanaged", "Loose", undefined, ""]])
  })

  // omad-take-over-follow-ups-hh9z7.4: the addons omaddons does not manage, after each
  // client's own rows, from `list --unmanaged`'s groups.
  describe("the addons omaddons does not manage", () => {
    const clients = [{ id: "era", key: "", displayName: "Classic Era" }, { id: "retail", key: "", displayName: "Retail" }]
    // The scene the binary wrote: Retail manages Baz beside DBM, Loose and MyAddon;
    // Classic Era manages nothing beside Foo.
    const lists = () => M.reduceList(fixture("list-unmanaged"))
    const alone = () => M.reduceList(fixture("list-left-alone"))
    const rowsOf = (l, filter, view) => M.installedRows(l, filter, clients, view)
    const shape = (r) => [r.group, r.section, r.kind, r.name, r.meta, (r.buttons || []).map((b) => b.name)]

    test("reduceList reads them, and none from a binary that does not list them", () => {
      const era = lists().targets.find((t) => t.id === "era")
      expect(era.unmanagedAddons).toEqual([{ name: "Foo", folders: ["Foo"], identified: true, ignored: false }])
      const env = fixture("list-unmanaged")
      for (const [what, value] of [["no field", undefined], ["null", null], ["no array", "x"], ["no entry", [null, 3, {}]], ["no folders", [{ name: "Foo", folders: [] }]]]) {
        const old = JSON.parse(JSON.stringify(env))
        for (const t of old.data.targets) {
          if (value === undefined) delete t.unmanaged_addons
          else t.unmanaged_addons = value
        }
        const reduced = M.reduceList(old)
        expect([what, reduced.targets.map((t) => t.unmanagedAddons)]).toEqual([what, [[], []]])
        // No section, and the managed rows as ever.
        expect(rowsOf(reduced, "").map((r) => [r.group, r.kind, r.name])).toEqual([["Retail", "addon", "Baz"]])
      }
      // An entry without a name goes by its primary folder.
      const bare = JSON.parse(JSON.stringify(env))
      bare.data.targets[0].unmanaged_addons = [{ folders: ["Odd", "Odd_Options"] }]
      expect(M.reduceList(bare).targets[0].unmanagedAddons).toEqual([{ name: "Odd", folders: ["Odd", "Odd_Options"], identified: false, ignored: false }])
    })

    test("a client's section follows its own rows, each addon with what can be done", () => {
      const rows = rowsOf(lists(), "retail")
      expect(rows.map(shape)).toEqual([
        ["", undefined, "addon", "Baz", "GitHub", []],
        ["", "3 addons here were installed by hand or by another addon manager.", "unmanaged", "DBM", "2 folders", ["take_over", "leave_alone"]],
        ["", "", "unmanaged", "Loose", "omaddons can't tell where it comes from", ["leave_alone"]],
        ["", "", "unmanaged", "MyAddon", "2 folders", ["take_over", "leave_alone"]]])
      expect(rows[1].buttons.map((b) => [b.text, b.tooltip])).toEqual([
        ["Take over", "omaddons will manage DBM from now on, after a confirmation. (Enter)"],
        ["Don't ask again", "omaddons will leave DBM as it is and won't offer to take it over again.\nAsk again under Left alone. (n)"]])
      // Nothing to update, pin, repair or remove, and no page: only their own buttons.
      expect(rows.slice(1).every((r) => r.actions.length === 0 && r.ref === null && !r.problem && !r.updateAvailable && r.band === "")).toBe(true)
      // One, in the singular; on a client that manages nothing.
      expect(rowsOf(lists(), "era").map(shape)).toEqual([
        ["", "1 addon here was installed by hand or by another addon manager.", "unmanaged", "Foo", "", ["take_over", "leave_alone"]]])
    })

    test("under All each client's section is its own, named", () => {
      const rows = rowsOf(lists(), "")
      expect(rows.map((r) => [r.group, r.groupCount, r.section || "", r.name])).toEqual([
        ["Classic Era", "", "1 addon on Classic Era was installed by hand or by another addon manager.", "Foo"],
        ["Retail", "1 addon", "", "Baz"],
        ["", "", "3 addons on Retail were installed by hand or by another addon manager.", "DBM"],
        ["", "", "", "Loose"], ["", "", "", "MyAddon"]])
      expect(new Set(rows.map((r) => r.key)).size).toBe(rows.length)
      expect(rows.map((r) => r.target)).toEqual(["era", "retail", "retail", "retail", "retail"])
    })

    test("one left alone is in a closed group at the end, which opens", () => {
      const closed = rowsOf(alone(), "retail")
      expect(closed.slice(1).map((r) => [r.section, r.kind, r.name, r.open])).toEqual([
        ["2 addons here were installed by hand or by another addon manager.", "unmanaged", "DBM", false],
        ["", "unmanaged", "Loose", false],
        ["", "left_alone_title", "Left alone (1)", false]])
      const title = closed[closed.length - 1]
      const open = M.toggledLeftAlone({}, title, "")
      expect(open).toEqual({ retail: true })
      const opened = rowsOf(alone(), "retail", { leftAlone: open })
      expect(opened.slice(3).map((r) => [r.kind, r.name, r.open, r.meta, r.buttons.map((b) => [b.name, b.text, b.tooltip])])).toEqual([
        ["left_alone_title", "Left alone (1)", true, "", []],
        ["left_alone", "MyAddon", false, "2 folders", [["ask_again", "Ask again", "omaddons will offer to take over MyAddon again. (Enter)"]]]])
      // Closed again, and another client's left as it was.
      expect(M.toggledLeftAlone(Object.assign({ era: true }, open), opened[3], "")).toEqual({ era: true })
      expect(opened[3].key).toBe(title.key)
      // All of a client's left alone: its group alone, with no sentence.
      const all = alone()
      for (const u of all.targets.find((t) => t.id === "retail").unmanagedAddons) u.ignored = true
      expect(rowsOf(all, "retail").slice(1).map((r) => [r.section, r.kind, r.name])).toEqual([["", "left_alone_title", "Left alone (3)"]])
      // One nothing identifies is listed again, never offered: there is nothing to offer.
      const loose = rowsOf(all, "retail", { leftAlone: { retail: true } }).find((r) => r.name === "Loose")
      expect([loose.meta, loose.buttons[0].tooltip]).toEqual(["omaddons can't tell where it comes from",
        "omaddons will list Loose with the addons it doesn't manage again. (Enter)"])
    })

    test("they come last in every order, and the filter finds them by name", () => {
      for (const sort of M.INSTALLED_SORTS) {
        expect([sort, rowsOf(lists(), "retail", { sort }).map((r) => r.kind)]).toEqual([sort, ["addon", "unmanaged", "unmanaged", "unmanaged"]])
      }
      const found = (l, query, leftAlone) => rowsOf(l, "retail", { query, leftAlone }).map((r) => [r.kind, r.name])
      expect(found(lists(), "dbm")).toEqual([["unmanaged", "DBM"]])
      // The sentence counts what is there, not what the filter shows.
      expect(rowsOf(lists(), "retail", { query: "dbm" })[0].section).toBe("3 addons here were installed by hand or by another addon manager.")
      // By its name alone: never by what its row says.
      expect(found(lists(), "folders")).toEqual([])
      // One left alone is shown, its group open, until the player closes it.
      expect(found(alone(), "myad")).toEqual([["left_alone_title", "Left alone (1)"], ["left_alone", "MyAddon"]])
      const title = rowsOf(alone(), "retail", { query: "myad" })[0]
      const shut = M.toggledLeftAlone({}, title, "myad")
      expect([shut, found(alone(), "myad", shut)]).toEqual([{ retail: false }, [["left_alone_title", "Left alone (1)"]]])
      // The box's count: every addon listed, the title not one of them.
      const count = (l, query) => { const c = M.installedCount(l, "retail", query); return [c.shown, c.total, c.managed, c.none] }
      expect([count(lists(), ""), count(lists(), "dbm"), count(alone(), "myad"), count(lists(), "zzz")])
        .toEqual([[4, 4, 1, false], [1, 4, 1, false], [1, 4, 1, false], [0, 4, 1, true]])
    })

    test("each button's run names the addon's primary folder and its client", () => {
      const rows = rowsOf(alone(), "retail", { leftAlone: { retail: true } })
      const row = (name) => rows.find((r) => r.name === name)
      expect(M.rowAction(row("DBM"), "take_over")).toEqual({ template: "adopt_folder", slots: { target: "retail", folder: "DBM-Core" }, label: "Take over DBM", addon: "DBM" })
      expect(M.rowAction(row("Loose"), "leave_alone")).toEqual({ template: "ignore", slots: { target: "retail", folder: "Loose" }, label: "Leave Loose alone", addon: "Loose" })
      expect(M.rowAction(row("MyAddon"), "ask_again")).toEqual({ template: "unignore", slots: { target: "retail", folder: "MyAddon" }, label: "Ask about MyAddon again", addon: "MyAddon" })
      // A managed addon's row, and the group's title, have none of them.
      expect([M.rowAction(row("Baz"), "leave_alone"), M.rowAction(row("Left alone (1)"), "ask_again")]).toEqual([null, null])
      // Enter: the take-over where there is one, the way back on one left alone.
      expect(["DBM", "Loose", "MyAddon", "Left alone (1)"].map((n) => M.unmanagedEnter(row(n)))).toEqual(["take_over", "", "ask_again", ""])
      const built = (name, slots, more) => M.buildArgv(name, slots, opts(more)).argv.slice(-5)
      expect(built("adopt_folder", { target: "retail", folder: "DBM-Core" }, { preview: true })).toEqual(["adopt", "-t", "retail", "--", "DBM-Core"])
      expect(built("ignore", { target: "retail", folder: "DBM-Core" })).toEqual(["ignore", "-t", "retail", "--", "DBM-Core"])
      expect(built("unignore", { target: "retail", folder: "-odd" })).toEqual(["unignore", "-t", "retail", "--", "-odd"])
      // A folder's name, and nothing that could be a path.
      for (const bad of ["", ".", "..", "a/b", "a\\b", "/etc", "a\nb", "a\u0000b"]) {
        expect([bad, reasonOf(() => M.buildArgv("ignore", { target: "retail", folder: bad }, opts()))]).toEqual([bad, bad === "" || bad.includes("\u0000") ? "bad_value" : "bad_folder"])
      }
      for (const good of ["...", "..DBM", "!BugGrabber", "My Addon (dev)", "Плагин"]) {
        expect(M.buildArgv("ignore", { target: "retail", folder: good }, opts()).argv.slice(-1)).toEqual([good])
      }
    })

    test("the result says what happens to it from now on, by the name its row showed", () => {
      const line = (name, addon) => M.resultLine(fixture(name), null, clients, M.askedOf({ addon }))
      expect(line("unmanaged-ignore", "My Addon")).toBe("omaddons won't ask about My Addon again. It stays as it is, unmanaged.")
      expect(line("unmanaged-unignore", "My Addon")).toBe("omaddons will ask about My Addon again.")
      // By the folder asked about when the request named no addon.
      expect(line("unmanaged-ignore", "")).toBe("omaddons won't ask about MyAddon again. It stays as it is, unmanaged.")
    })

    test("they are no addon to copy, to show a plan against, or to say the view is empty for", () => {
      const era = { id: "era", present: true }
      expect(M.shareButtons(lists(), [era], "era", null)).toEqual({ copy: false, paste: true })
      expect(M.installedCount(lists(), "era", "")).toMatchObject({ shown: 1, total: 1, managed: 0 })
      const state = M.viewState("installed", { service: { lists: lists(), targets: clients }, filter: "era", rows: 0, allRows: 1, nowMs: NOW })
      expect([state.state, state.sentence]).toEqual(["filteredEmpty", "No addons on Classic Era yet. Find some in Search."])
    })
  })

  // A take-over of one addon (omad-take-over-follow-ups-hh9z7.4): its sheet is about that
  // addon, and says nothing of the others it was not asked about.
  test("one addon's take-over sheet names that addon and no other", () => {
    const decided = M.previewDecision({ mode: "confirm", path: "adopt", shown: [], targets: [{ id: "retail", key: "", displayName: "Retail" }] }, fixture("adopt-one-preview"))
    expect(decided.sheet.title).toBe("Take over MyAddon on Retail?")
    // How sure omaddons is of it, in the lead: one addon has no item line (omad-8c50i.88).
    expect(decided.sheet.lead).toBe("omaddons starts managing MyAddon v1 (likely: its folders differ from the release) on Retail. "
      + "Nothing is reinstalled or moved, and Undo reverts it.")
    expect([decided.sheet.items, decided.sheet.effects, decided.sheet.details]).toEqual([[], [], []])
  })

  // omad-8c50i.47: no row has a state glyph; each marker is its row's first chip, in
  // words, and the band is its colour (an urgent chip beside its own alert glyph).
  test("each marker says itself in words, first", () => {
    const env = JSON.parse(JSON.stringify(fixture("list-markers")))
    const [bar, baz, foo] = ["Bar", "Baz", "Foo"].map((n) => env.data.targets[0].addons.find((a) => a.name === n))
    const current = { version: null, status: "current", source: null, release_id: null, asset: null }
    const like = (name, extra) => Object.assign(JSON.parse(JSON.stringify(baz)), { name, ref: "gh:o/" + name.toLowerCase(), pinned: false,
      latest: current }, extra)
    env.data.targets[0].addons = [
      Object.assign(JSON.parse(JSON.stringify(foo)), { name: "Mod" }),
      Object.assign(JSON.parse(JSON.stringify(bar)), { name: "Gone" }),
      like("Upd", { latest: Object.assign({}, baz.latest, { status: "update_available" }) }),
      like("Pin", { pinned: true, latest: baz.latest }),
      like("Dep", { reason: "dependency", required_by: ["Upd"] }),
      like("Orphan", { reason: "dependency", orphan: true }),
      like("Plain", {})]
    const rows = M.installedRows(M.reduceList(env), "retail")
    const first = (r) => (r.chips.length ? (r.chips[0].urgent ? "!" : "") + r.chips[0].text : "")
    const cases = [
      ["modified", "Mod", "!changed on disk", "urgent", null],
      ["missing", "Gone", "!folder gone", "urgent", null],
      ["update", "Upd", "update ready", "accent", null],
      ["pinned", "Pin", "pinned", "", null],
      ["dependency", "Dep", "dependency", "", /needed by Upd$/],
      ["orphan", "Orphan", "not needed", "", /nothing needs it any more$/],
      ["plain", "Plain", "", "", null]]
    for (const [marker, name, chip, band, meta] of cases) {
      const r = rows.find((x) => x.name === name)
      expect([marker, first(r), r.band, "glyph" in r], marker + ": " + JSON.stringify(r.chips)).toEqual([marker, chip, band, false])
      if (meta) expect(r.meta, marker).toMatch(meta)
    }
    for (const r of M.installedRows(M.reduceList(fixture("list")), "")) expect("glyph" in r, r.name).toBe(false)
  })

  // The Addons view's order, nesting, filter and sort (1n2p.22), over a list the binary
  // wrote, edited where a scene needs it: LibA needed by WeakAuras and by Zed, LibB by
  // nothing here, Old installed first.
  test("installed rows nest each dependency under the first addon that needs it", () => {
    const env = JSON.parse(JSON.stringify(fixture("list-markers")))
    const template = env.data.targets[0].addons[1]
    const addon = (name, extra) => Object.assign(JSON.parse(JSON.stringify(template)), { name, pinned: false,
      reason: "explicit", orphan: false, required_by: [], latest: { version: null, status: "current", source: null, release_id: null, asset: null },
      ref: "gh:o/" + name.toLowerCase(), installed_at: "2026-11-01T00:00:00Z" }, extra || {})
    env.data.targets[0].addons = [
      addon("LibA", { reason: "dependency", required_by: ["WeakAuras", "Zed"] }),
      addon("LibB", { reason: "dependency", required_by: ["Gone"] }),
      addon("Old", { installed_at: "2026-10-01T00:00:00Z", ref: "wowi:1" }),
      addon("WeakAuras", { installed_at: "2026-11-05T00:00:00Z" }),
      addon("Zed", { installed_at: "2026-11-03T00:00:00Z", ref: "tukui:zed" })]
    const lists = M.reduceList(env)
    const shape = (rows) => rows.map((r) => (r.depth ? "  " : "") + r.name)
    expect(shape(M.installedRows(lists, "retail"))).toEqual(["LibB", "Old", "WeakAuras", "  LibA", "Zed"])
    expect(M.installedRows(lists, "retail").find((r) => r.name === "LibA").meta).toBe("GitHub · needed by WeakAuras and Zed")
    // Recently updated: the newest install first; by source: GitHub, Tukui, WoWInterface.
    expect(shape(M.installedRows(lists, "retail", [], { sort: "recent" }))).toEqual(["WeakAuras", "  LibA", "Zed", "LibB", "Old"])
    expect(shape(M.installedRows(lists, "retail", [], { sort: "source" }))).toEqual(["LibB", "WeakAuras", "  LibA", "Zed", "Old"])
    expect(M.INSTALLED_SORTS.map(M.nextSort)).toEqual(["recent", "source", "name"])
    expect(M.nextSort("nonsense")).toBe("name")
    // A filter keeps what it matches; a dependency whose requester it drops stands alone.
    expect(shape(M.installedRows(lists, "retail", [], { query: "lba" }))).toEqual(["LibA"])
    // "weak" also matches what WeakAuras needs ("needed by WeakAuras and Zed"): it stays
    // under it.
    expect(shape(M.installedRows(lists, "retail", [], { query: "weak" }))).toEqual(["WeakAuras", "  LibA"])
    expect(shape(M.installedRows(lists, "retail", [], { query: "needed weak" }))).toEqual(["LibA"])
    expect(shape(M.installedRows(lists, "retail", [], { query: "tukui" }))).toEqual(["Zed"])
    expect(shape(M.installedRows(lists, "retail", [], { query: "nothing like this" }))).toEqual([])
    expect(M.installedCount(lists, "retail", "lib")).toEqual({ shown: 2, total: 5, managed: 5, text: "2 of 5", none: false })
    expect(M.installedCount(lists, "retail", "zzz")).toEqual({ shown: 0, total: 5, managed: 5, text: "0 of 5", none: true })
    expect(M.installedCount(lists, "retail", "")).toEqual({ shown: 5, total: 5, managed: 5, text: "5 of 5", none: false })
  })

  test("a filter word is a subsequence of one field, ignoring case", () => {
    expect(M.filterMatches("plt", ["Plater"])).toBe(true)
    expect(M.filterMatches("PLT", ["plater"])).toBe(true)
    expect(M.filterMatches("chg disk", ["Foo", "changed on disk"])).toBe(true)
    // Each word in one field: never stitched across two.
    expect(M.filterMatches("pg", ["Plater", "GitHub"])).toBe(false)
    expect(M.filterMatches("tlp", ["Plater"])).toBe(false)
    expect(M.filterMatches("", ["x"])).toBe(true)
    expect(M.filterMatches("  ", [])).toBe(true)
    expect(M.filterMatches("x", null)).toBe(false)
  })

  test("row actions are templates with the row's slots, and build", () => {
    const row = { target: "retail", name: "-rf Foo", pinned: false }
    expect(M.rowAction(row, "pin").template).toBe("pin")
    expect(M.rowAction(Object.assign({}, row, { pinned: true }), "pin").template).toBe("unpin")
    for (const which of ["pin", "update", "reinstall", "remove"]) {
      const action = M.rowAction(row, which)
      const built = M.buildArgv(action.template, action.slots, opts({ preview: !!M.COMMANDS[action.template].preview }))
      expect(built.argv.slice(-2)).toEqual(["--", "-rf Foo"])
    }
    expect(M.rowAction(row, "nonsense")).toBeNull()
  })

  test("release notes only for the row they were asked for, links only when safe", () => {
    const data = fixture("changelog").data
    const row = { target: "retail", name: "Foo" }
    const notes = M.notesFor({ selection: { target: "retail", addon: "Foo" }, data: data }, row)
    expect(notes).toEqual({ version: "v2", text: "Fixes the pull timer.", url: "https://github.com/o/foo/releases", link: "more on GitHub" })
    expect(M.notesFor({ selection: { target: "retail", addon: "Bar" }, data: data }, row)).toBeNull()
    expect(M.notesFor(null, row)).toBeNull()
    // A read that failed says so in the row, which would otherwise wait forever.
    const failed = M.notesFor({ selection: { target: "retail", addon: "Foo" }, data: null, failed: "timeout" }, row)
    expect([failed.text, failed.url]).toEqual(["The release notes could not be read: timeout", ""])
    const hostile = JSON.parse(JSON.stringify(data))
    hostile.changelog.more_url = "http://github.com/o/foo"
    hostile.changelog.entries[0].text = "x".repeat(900)
    const cut = M.notesFor({ selection: { target: "retail", addon: "Foo" }, data: hostile }, row)
    expect([cut.url, cut.link, cut.text.length]).toEqual(["", "", 401])
  })
})

describe("the Issues and Search views", () => {
  const ERRORS = () => M.reduceErrors(fixture("errors"))

  test("strict errors: code text only, a custom message as its length, received as a count", () => {
    const model = ERRORS()
    const text = JSON.stringify(model)
    for (const planted of ["FakeChar", "FakeSender", "FAKEACCT", "account 1"]) expect(text).not.toContain(planted)
    expect(model.raw).toBe(false)
    const [era, retail] = model.targets
    expect([era.id, era.capture, era.install.argv]).toEqual(["era", "none", ["omaddons", "install", "buggrabber", "-t", "era"]])
    expect([retail.new, retail.received, retail.partial, retail.install]).toEqual([2, 1, false, null])
    const foo = retail.addons[0]
    expect([foo.addon, foo.updateAvailable, foo.latest, foo.confidence, foo.lastSeen]).toEqual(["Foo", true, "v2", "high", "2026-10-15T18:29:00Z"])
    expect(foo.errors.map(M.errorMessageText)).toEqual([
      "attempt to index a nil value (field 'x')",
      "a message from the addon (25 characters)"])
    expect(foo.errors.map((e) => [e.method, e.lastSeen, e.sessions])).toEqual([
      ["first_addon_frame", "2026-10-15T18:29:00Z", 1], ["first_addon_frame", "2026-10-15T18:28:00Z", 1]])
    expect(foo.errors.map((e) => e.raw)).toEqual([null, null])
  })

  // The Errors view (1n2p.27, design doc §2.3, §6.6), over `errors` as the binary wrote it:
  // era without BugGrabber, retail with Foo's two errors (one an addon's own message),
  // one report sent by another player.
  test("the Errors view: a card where nothing records, each addon's errors in words", () => {
    const status = M.reduceStatus(fixture("status-errors"), NOW)
    const at = Date.parse("2026-10-15T18:29:00Z") + 3 * 3600000
    const sections = M.errorSections(ERRORS(), status.targets, "", at)
    expect(sections.map((s) => [s.target, s.title, s.rows.length, !!s.capture, s.empty])).toEqual([
      ["era", "Classic Era", 0, true, false], ["retail", "Retail", 1, false, false]])
    // Era: a card with the CLI's own install, never a row among errors.
    expect(sections[0].capture.text).toBe("Lua errors aren't recorded on Classic Era: install BugGrabber to record them.")
    expect(sections[0].capture.action.argv).toEqual(["omaddons", "install", "buggrabber", "-t", "era"])
    // Retail's header: its last session and new errors; a report from another player is
    // a count.
    expect(sections[1].count).toMatch(/^last session .* · 2 new$/)
    expect(sections[1].lines).toEqual(["1 error sent by other players (not counted)"])
    const foo = M.errorRows(sections)[0]
    expect([foo.index, foo.addon, foo.band, foo.meta, foo.message]).toEqual([0, "Foo", "urgent",
      "probably caused by it · 5 times · 2 new · last 3 hours ago", "attempt to index a nil value (field 'x')"])
    expect(foo.chips).toEqual([{ text: "update available (may fix it)", urgent: false }])
    expect(foo.actions.map((a) => [a.name, a.tooltip])).toEqual([["update", "Update Foo (u)"], ["copy", "Copy report (y)"],
      ["restore", "Restore its settings (r)"]])
    // One client: its section only.
    expect(M.errorSections(ERRORS(), status.targets, "retail", at).map((s) => s.target)).toEqual(["retail"])
    expect(M.errorSections(null, [], "", at)).toEqual([])
  })

  // omad-a6hhf: one client's AddOns cannot be read (a link whose destination is gone).
  // `errors` still answers, so the view keeps the other clients' errors. The client that
  // was not read says so in a line: never the card that offers BugGrabber, since nothing
  // says it is missing, and never "No Lua errors".
  test("the Errors view: a client whose AddOns cannot be read hides no other client's errors", () => {
    const env = fixture("errors-unreadable")
    expect([env.ok, env.partial, env.exit_code]).toEqual([true, true, 0])
    const errors = M.reduceErrors(env)
    expect(errors.targets.map((t) => [t.id, t.unreadable, t.capture, t.install])).toEqual([
      ["classic", false, "buggrabber", null], ["era", true, "none", null], ["retail", false, "buggrabber", null]])
    const status = M.reduceStatus(fixture("status-unreadable"), NOW)
    const sections = M.errorSections(errors, status.targets, "", NOW)
    expect(sections.map((s) => [s.target, s.rows.map((r) => r.addon), s.capture, s.empty, s.lines])).toEqual([
      ["classic", ["Foo"], null, false, []],
      ["era", [], null, false, ["Lua errors weren't read: the AddOns folder can't be read."]],
      ["retail", ["Foo"], null, false, []]])
    expect(M.errorRows(sections).map((r) => [r.target, r.addon, r["new"]])).toEqual([["classic", "Foo", 1], ["retail", "Foo", 1]])
    // An envelope from before the field reads as a client that was read.
    const older = JSON.parse(JSON.stringify(env))
    for (const t of older.data.targets) delete t.addons_unreadable
    expect(M.reduceErrors(older).targets.map((t) => t.unreadable)).toEqual([false, false, false])
  })

  // omad-lt1c6: a folder under one client's WTF cannot be listed (a link whose
  // destination is gone), so its BugGrabber file was not looked for. The section says so
  // in a line: never the card that offers BugGrabber or says no build is known, since
  // nothing says it is missing, and never "No Lua errors".
  test("the Errors view: a client whose WTF cannot be listed is not one without BugGrabber", () => {
    const errors = M.reduceErrors(fixture("errors-unlisted"))
    expect(errors.targets.map((t) => [t.id, t.unlisted, t.capture, t.install])).toEqual([
      ["classic", true, "none", null], ["era", false, "none", null], ["retail", false, "buggrabber", null]])
    const status = M.reduceStatus(fixture("status-unreadable"), NOW)
    const line = "Some Lua errors may be missing: a folder under WTF can't be opened."
    const sections = M.errorSections(errors, status.targets, "", NOW)
    expect(sections.map((s) => [s.target, s.rows.map((r) => r.addon), s.capture, s.empty, s.lines])).toEqual([
      ["classic", [], null, false, [line]],
      ["era", [], null, false, ["Lua errors weren't read: the AddOns folder can't be read."]],
      ["retail", ["Foo"], null, false, []]])
    // Some of its files read and a folder not: the errors read stay, under the same line,
    // and a client with BugGrabber and no error read is still not called free of them.
    const partly = JSON.parse(JSON.stringify(fixture("errors-unreadable")))
    for (const t of partly.data.targets) {
      if (t.target.id !== "era") t.files.skipped.unlistable = 1
      if (t.target.id === "classic") t.addons = []
    }
    expect(M.errorSections(M.reduceErrors(partly), status.targets, "", NOW)
      .filter((s) => s.target !== "era").map((s) => [s.target, s.rows.map((r) => r.addon), s.capture, s.empty, s.lines])).toEqual([
      ["classic", [], null, false, [line]], ["retail", ["Foo"], null, false, [line]]])
    // An envelope from before the field reads as a client whose folders were all listed.
    const older = JSON.parse(JSON.stringify(fixture("errors-unlisted")))
    for (const t of older.data.targets) delete t.files.skipped.unlistable
    expect(M.reduceErrors(older).targets.map((t) => t.unlisted)).toEqual([false, false, false])
  })

  test("who most likely threw them, in words, from typed fields only", () => {
    const words = (a) => M.errorSourceText(Object.assign({ addon: "DBM", kind: "addon", confidence: "high", errors: [] }, a))
    expect(words({})).toBe("probably caused by it")
    expect(words({ confidence: "medium" })).toBe("maybe caused by it")
    expect(words({ confidence: "low" })).toBe("possibly caused by it")
    expect(words({ kind: "library" })).toBe("in a library DBM bundles")
    expect(words({ kind: "blizzard" })).toBe("in the game's own code")
    expect(words({ kind: "unknown" })).toBe("source unknown")
    expect(words({ errors: [{ method: "protected_call" }] })).toBe("blocked call from DBM")
    // The game's taint report named it (omad-8u49): still a likelihood. A report naming
    // a folder not installed here leaves the source unknown; a blocked call still wins.
    expect(words({ errors: [{ method: "taint" }] })).toBe("probably caused by its taint")
    expect(words({ kind: "unknown", errors: [{ method: "taint" }] })).toBe("source unknown")
    expect(words({ errors: [{ method: "taint" }, { method: "protected_call" }] })).toBe("blocked call from DBM")
    expect(M.errorMessageText({ messageKind: "custom", message: null, messageChars: 1 })).toBe("a message from the addon (1 character)")
    expect(M.errorMessageText({ messageKind: "lua_runtime", message: null, messageChars: null })).toBe("a message from the addon (? characters)")
  })

  test("the error page: every error, its stack with the addon's own frames marked", () => {
    const status = M.reduceStatus(fixture("status-errors"), NOW)
    const at = Date.parse("2026-10-15T18:29:00Z") + 3 * 3600000
    const foo = M.errorRows(M.errorSections(ERRORS(), status.targets, "", at))[0]
    const page = M.errorPage(foo, at)
    expect([page.title, page.subtitle]).toEqual(["Foo", "probably caused by it · 5 times · Retail"])
    expect(page.errors.map((e) => [e.message, e.location, e.meta])).toEqual([
      ["attempt to index a nil value (field 'x')", "Foo/core.lua:12", "4 times · new · last 3 hours ago"],
      ["a message from the addon (25 characters)", "Foo/boss.lua:3", "1 time · new · last 3 hours ago"]])
    expect(page.errors[0].stack).toEqual([{ text: "Foo/core.lua:12: in function 'Refresh'", own: true }, { text: "… (1 C frame)", own: false }])
    expect(M.errorPage(null, at)).toEqual({ title: "", subtitle: "", errors: [] })
  })

  // `y`: the report pasted for an author: strict text, never raw details, never a name.
  test("the report holds the addon, the client and each error's strict text, nothing raw", () => {
    const status = M.reduceStatus(fixture("status-errors"), NOW)
    const raw = M.reduceErrors(fixture("errors-raw"))
    const foo = M.errorRows(M.errorSections(raw, status.targets, "retail", NOW))[0]
    const report = M.errorReport(foo, status.targets)
    const version = M.targetById(status.targets, "retail").version
    expect(report.split("\n")).toEqual([
      "Foo v1 on Retail " + version, "",
      "attempt to index a nil value (field 'x')", "  at Foo/core.lua:12 · 4 times", "  Foo/core.lua:12: in function 'Refresh'", "  … (1 C frame)", "",
      "a message from the addon (25 characters)", "  at Foo/boss.lua:3 · 1 time"])
    // The raw read holds a character's name and a sender's; the report holds neither.
    expect(JSON.stringify(raw)).toContain("FakeChar")
    for (const planted of ["FakeChar", "FakeSender", "FAKEACCT"]) expect(report).not.toContain(planted)
    expect(M.errorReport(null, [])).toBe("")
  })

  // omad-8u49: the client's taint report, as `errors` publishes it for a folder installed
  // there: the row names the addon and its version, never "Blizzard ?", and the report
  // carries the client's own text, never "a message from the addon".
  test("a taint report's row and report name the addon it blames, with the client's text", () => {
    const status = M.reduceStatus(fixture("status-errors"), NOW)
    const env = JSON.parse(JSON.stringify(fixture("errors")))
    const foo = env.data.targets.find((t) => t.target.id === "retail").addons.find((a) => a.addon === "Foo")
    const line = "GetAuraDataByIndex(): Auras cannot be accessed when secret while tainted by 'Foo'"
    foo.errors = [Object.assign({}, foo.errors[0], { message: line, message_kind: "blizzard", message_chars: null, location: null,
      attribution: { method: "taint", confidence: "high" } })]
    const row = M.errorRows(M.errorSections(M.reduceErrors(env), status.targets, "retail", NOW)).find((r) => r.addon === "Foo")
    expect(row.source).toBe("probably caused by its taint")
    const report = M.errorReport(row, status.targets).split("\n")
    expect(report[0]).toBe("Foo v1 on Retail " + M.targetById(status.targets, "retail").version)
    expect(report.slice(1, 4)).toEqual(["", line, "  at ? · " + foo.errors[0].count + (foo.errors[0].count === 1 ? " time" : " times")])
  })

  test("the bar's middle click opens the most urgent view", () => {
    expect(M.urgentView({ errors: { new: 2 }, issuesUrgent: 1 })).toBe("errors")
    expect(M.urgentView({ errors: { new: 0 }, issuesUrgent: 1 })).toBe("issues")
    expect(M.urgentView({ errors: null, issuesUrgent: 0 })).toBe("updates")
    expect(M.urgentView(null)).toBe("updates")
  })

  test("raw details only from their own read, and a partial read says so", () => {
    const raw = M.reduceErrors(fixture("errors-raw"))
    expect(raw.raw).toBe(true)
    const retail = M.targetById(raw.targets, "retail")
    expect(retail.addons[0].errors[1].raw.message).toContain("FakeChar")
    const partial = M.targetById(M.reduceErrors(fixture("errors-partial")).targets, "retail")
    expect(partial.partial).toBe(true)
  })

  // The binary's status-attention envelope (Baz's folder deleted on retail), with the
  // warnings `status` can give besides (hand-added: the fixture home has none of them).
  const attentionWithWarnings = () => {
    const env = fixture("status-attention")
    env.warnings = [
      { code: "journal_pending", message: "transaction t on target k did not finish", fix: "omaddons doctor explain fm-x", fix_argv: ["omaddons", "doctor", "explain", "fm-x"] },
      { code: "unknown_flavor", message: "xyz: an unknown flavor folder", fix: "set its family: omaddons config set targets.xyz.family <family>", fix_argv: null },
      { code: "running_unknown", message: "/proc could not be read", fix: null, fix_argv: null },
      { code: "a_code_from_a_newer_omaddons", message: "Something a newer omaddons says", fix: null, fix_argv: null },
    ]
    return M.reduceStatus(env, NOW)
  }

  test("the Issues sections: each client's problems under its name, then the notes; no Lua errors", () => {
    const status = attentionWithWarnings()
    const sections = M.issueSections(status.targets, status.warnings, "", status.issues, status.commands)
    expect(sections.map((s) => [s.key, s.title, s.count])).toEqual([["client/retail", "Retail", "1 problem"], ["notes", "Notes", ""]])
    const rows = M.issueRows(sections)
    expect(rows.map((r) => [r.index, r.kind])).toEqual([[0, "problem"], [1, "note"], [2, "note"]])
    // The problem in words: its severity, its sentence, its client, its named fix.
    const baz = rows[0]
    expect([baz.severityWord, baz.title, baz.client, baz.band, baz.glyph]).toEqual(["Needs attention", "Baz's folder is gone", "Retail", "urgent", 0xF0026])
    // Its reinstall previews through the template, never the remediation argv run as is.
    expect([baz.fix, baz.action, baz.go, baz.primary]).toEqual([{ template: "reinstall", slots: { target: "retail", addon: "Baz" }, label: "Repair Baz" }, null, null, "fix"])
    expect(baz.buttons.map((b) => [b.name, b.text])).toEqual([["fix", "Repair Baz"], ["explain", "Explain"]])
    expect(baz.buttons[1].tooltip).toBe("Read why: the problem's page, with the doctor's explanation (e)")
    // `status`'s own reinstall recommendation is that row's fix: no second row.
    expect(status.commands.map((c) => c.action)).toEqual(["reinstall"])
    expect(rows.filter((r) => r.kind === "suggestion")).toEqual([])
    // Notes, by code: words of the widget's own, the prose fix (it names a config key)
    // left out; a newer omaddons's code keeps its message; the hero's and the problems'
    // codes are not repeated.
    expect(rows.slice(1).map((r) => [r.title, r.prose, r.buttons.length, r.text])).toEqual([
      ["A client's game version isn't recognized, so omaddons treats it carefully.", "", 0, ""],
      ["Something a newer omaddons says", "", 0, ""],
    ])
    // Narrowed to a client: its problems only; one with none has no section at all.
    expect(M.issueSections(status.targets, status.warnings, "retail", status.issues, status.commands).map((s) => s.key)).toEqual(["client/retail"])
    expect(M.issueSections(status.targets, status.warnings, "era", status.issues, status.commands)).toEqual([])
  })

  // omad-5cg5: a warning naming its clients (`targets`) says them by their player names,
  // and shows under each of their scopes; one naming none stays client-free (above).
  test("a note about clients names them, and shows under each one's scope", () => {
    const env = fixture("status-clients")
    const warning = (code, targets) => ({ code: code, message: "x", fix: null, fix_argv: null, targets: targets })
    env.warnings = [
      warning("unknown_flavor", ["wotlk"]),
      warning("target_addons_shared", ["anniversary", "classic"]),
      warning("client_not_launched_since_patch", ["classic"]),
      warning("target_key_duplicate", ["classic", "wotlk"]),
      warning("snapshot_cap_exceeded", ["anniversary"]),
    ]
    const status = M.reduceStatus(env, NOW)
    expect(status.warnings.map((w) => w.targets)).toEqual([["wotlk"], ["anniversary", "classic"], ["classic"], ["classic", "wotlk"], ["anniversary"]])
    const notes = (filter) => M.issueRows(M.issueSections(status.targets, status.warnings, filter, status.issues, status.commands))
      .filter((r) => r.kind === "note").map((r) => [r.title, r.target, r.client])
    expect(notes("")).toEqual([
      ["Wrath 3.3.5a private server's game version isn't recognized, so omaddons treats it carefully.", "wotlk", "Wrath 3.3.5a private server"],
      ["Burning Crusade Anniversary and Mists of Pandaria Classic share one AddOns folder. Manage those addons from one of them.", "", ""],
      ["Mists of Pandaria Classic hasn't started since its last patch. Start it once.", "classic", "Mists of Pandaria Classic"],
      ["Mists of Pandaria Classic and Wrath 3.3.5a private server claim to be the same install (a copied folder?).", "", ""],
      ["Undo data for Burning Crusade Anniversary is over its size limit.", "anniversary", "Burning Crusade Anniversary"],
    ])
    // Under one client: the notes about it, and no other.
    expect(notes("classic").map((n) => n[0].split(" ")[0])).toEqual(["Burning", "Mists", "Mists"])
    expect(notes("anniversary").map((n) => n[0])).toEqual([
      "Burning Crusade Anniversary and Mists of Pandaria Classic share one AddOns folder. Manage those addons from one of them.",
      "Undo data for Burning Crusade Anniversary is over its size limit.",
    ])
    expect(notes("era")).toEqual([])
  })

  test("the clients with the most severe problems come first, the machine before them all", () => {
    const env = fixture("status-clients")
    const issue = env.data.targets.find((t) => t.id === "anniversary").issues[0]
    env.data.targets.find((t) => t.id === "classic").issues = [Object.assign({}, issue, { severity: "P0", title: "broken" })]
    env.data.targets.find((t) => t.id === "wotlk").issues = [Object.assign({}, issue, { severity: "P3", title: "minor" })]
    env.data.issues = [Object.assign({}, issue, { severity: "P3", title: "the machine's" })]
    const status = M.reduceStatus(env, NOW)
    const sections = M.issueSections(status.targets, [], "", status.issues, status.commands)
    expect(sections.map((s) => s.title)).toEqual(["This computer", "Mists of Pandaria Classic", "Burning Crusade Anniversary",
      "Wrath 3.3.5a private server", "Suggested"])
    expect(M.issueRows(sections).filter((r) => r.kind === "problem").map((r) => r.severityWord)).toEqual(["Minor", "Broken", "Worth fixing", "Minor"])
    expect(M.problemCount(sections)).toBe(4)
  })

  // omad-8c50i.21: the keybinding tip is Suggested's last row under All, after a mouse
  // open while keyHint is On; never under one client, never counted.
  test("the key tip is the last suggestion under All, and only after a mouse open with keyHint On", () => {
    const due = M.reduceStatus(fixture("status-check-due"), NOW)
    const tips = (extra) => Object.assign({ keyHint: true, openedByMouse: true, pluginId: "a44.fixture" }, extra || {})
    const sections = (filter, t) => M.issueSections(due.targets, due.warnings, filter, due.issues, due.commands, t)
    const rows = M.issueRows(sections("", tips()))
    const tip = rows[rows.length - 1]
    expect([tip.kind, tip.key, tip.tip, tip.target, tip.title, tip.prose, tip.text, tip.primary]).toEqual([
      "suggestion", "s/keyhint", "keyhint", "", "Open this panel with a key.",
      "Add this line to ~/.config/hypr/bindings.lua. Any free key will do, and it opens and closes the panel.",
      'o.bind("SUPER + ALT + W", "WoW addons", { panel = "a44.fixture" })', "copy"])
    expect(tip.buttons.map((b) => [b.name, b.text, b.tooltip])).toEqual([
      ["copy", "Copy the line", "Copy the line (y)"], ["not_now", "Not now", "Not now (n)"]])
    // It is Suggested's, after status's own; nothing to run, explain or flag.
    const suggested = sections("", tips()).find((s) => s.key === "suggested")
    expect(suggested.rows.map((r) => r.key).slice(-1)).toEqual(["s/keyhint"])
    expect(suggested.rows.length).toBe(4)
    expect([tip.fix, tip.action, tip.go, tip.explain, tip.note, tip.severity, tip.urgent]).toEqual([null, null, null, null, "", "", false])
    expect(M.copyText(tip)).toBe(tip.text)
    // No colon in its words.
    for (const text of [tip.title, tip.prose].concat(tip.buttons.map((b) => b.text))) expect(text).not.toContain(":")
    // Counted nowhere: the same problems with it or without it.
    expect(M.problemCount(sections("", tips()))).toBe(M.problemCount(sections("", null)))
    // Under one client: never. Without a mouse open, with keyHint Off, or no tips: never.
    expect(M.issueRows(sections("retail", tips())).some((r) => r.tip)).toBe(false)
    expect(M.issueRows(sections("", tips({ openedByMouse: false }))).some((r) => r.tip)).toBe(false)
    expect(M.issueRows(sections("", tips({ keyHint: false }))).some((r) => r.tip)).toBe(false)
    expect(M.issueRows(sections("", undefined)).some((r) => r.tip)).toBe(false)
    // With no other suggestion, Suggested holds it alone, and the view still says nothing
    // needs fixing.
    const alone = M.issueSections([], [], "", [], [], tips())
    expect(alone.map((s) => [s.key, s.rows.map((r) => r.key)])).toEqual([["suggested", ["s/keyhint"]]])
    expect(M.problemCount(alone)).toBe(0)
  })

  test("status's recommendations are suggestions in words, each with its named fix", () => {
    const due = M.reduceStatus(fixture("status-check-due"), NOW)
    const rows = M.issueRows(M.issueSections(due.targets, due.warnings, "", due.issues, due.commands))
    expect(rows.map((r) => [r.kind, r.title, r.buttons.map((b) => b.text), r.target])).toEqual([
      ["suggestion", "1 addon on Retail was installed by hand or by another addon manager.", ["Take over Retail's addons"], "retail"],
      ["suggestion", "Not checked for updates lately.", ["Check for updates"], ""],
      ["suggestion", "Retail has no recent backup of its settings.", ["Back up Retail"], "retail"],
    ])
    // Through the frame's own ways, or the template `b` runs.
    expect(rows.map((r) => [r.go, r.fix])).toEqual([
      [{ kind: "adopt", view: "installed", target: "retail" }, null],
      [{ kind: "check", view: "", target: "" }, null],
      [null, { template: "backup_target", slots: { target: "retail" }, label: "Back up Retail" }],
    ])
    expect(M.problemCount(M.issueSections(due.targets, due.warnings, "", due.issues, due.commands))).toBe(0)
    // Narrowed to a client: the suggestions for that client only.
    expect(M.issueRows(M.issueSections(due.targets, due.warnings, "retail", due.issues, due.commands)).map((r) => r.go ? r.go.kind : r.fix.template))
      .toEqual(["adopt", "backup_target"])
    expect(M.issueSections(due.targets, due.warnings, "era", due.issues, due.commands)).toEqual([])
    // A missing client: its problem forgets it (a plan sheet first: targets rm is
    // destructive); the same forget_target recommendation is not listed twice; the update
    // of every client previews through its template.
    const clients = M.reduceStatus(fixture("status-clients"), NOW)
    const listed = M.issueRows(M.issueSections(clients.targets, clients.warnings, "", clients.issues, clients.commands))
    expect(clients.commands.map((c) => c.action)).toEqual(["update", "forget_target"])
    expect(listed.map((r) => [r.kind, r.title, r.buttons.map((b) => b.text)])).toEqual([
      ["problem", "The client is gone or no longer installed", ["Forget Burning Crusade Anniversary", "Explain"]],
      ["suggestion", "2 updates are waiting on 2 clients.", ["Update all"]],
    ])
    expect([listed[0].action.argv, listed[0].action.destructive]).toEqual([["omaddons", "targets", "rm", "anniversary"], true])
    expect(listed[1].fix).toEqual({ template: "update_all", slots: {}, label: "Update all" })
  })

  // omad-3oru: a look at unmanaged folders is what `status` says when none of them can be
  // taken over; the panel says nothing of them. The take-over is `adopt`'s suggestion.
  test("a look at unmanaged folders is never suggested; the take-over is", () => {
    const command = (action, argv) => ({ action, argv, command: argv.join(" "), runnable: true, terminal: false })
    const targets = [{ id: "retail", displayName: "Retail", issues: [] }]
    const look = M.issueSections(targets, [], "", [], [command("list_unmanaged", ["omaddons", "list", "-t", "retail", "--unmanaged"])])
    expect(look.map((s) => s.key)).toEqual([])
    const adopt = M.issueRows(M.issueSections(targets, [], "", [], [command("adopt", ["omaddons", "adopt", "-t", "retail"])]))
    expect(adopt.map((r) => [r.kind, r.buttons.map((b) => b.text)])).toEqual([["suggestion", ["Take over Retail's addons"]]])
  })

  // omad-take-over-follow-ups-hh9z7.1: several clients' take-overs fold into one bare
  // `adopt`, as their updates fold into a bare `update`: one row, Take over all, which
  // runs every client's through the frame's take-over flow. In one client's scope a bare
  // `adopt` or `update` is that client's own row when it has some, and no row when not.
  test("a bare adopt is one take-over of every client; in a client's scope, that client's own", () => {
    const command = (action, argv) => ({ action, argv, command: argv.join(" "), runnable: true, terminal: false })
    const targets = [
      { id: "era", displayName: "Classic Era", issues: [], adoptable: 3, adoptableAddons: 2, updates: { available: 0 } },
      { id: "retail", displayName: "Retail", issues: [], adoptable: 1, adoptableAddons: 1, updates: { available: 2 } },
      { id: "classic", displayName: "Classic", issues: [], adoptable: 0, adoptableAddons: 0, updates: { available: 1 } },
      { id: "wrath", displayName: "Wrath", issues: [], adoptable: 0, adoptableAddons: 0, updates: { available: 0 } },
    ]
    // As `status` gives them: the updates (3), then the take-over (4).
    const bare = [command("update", ["omaddons", "update"]), command("adopt", ["omaddons", "adopt"])]
    const rows = (filter) => M.issueRows(M.issueSections(targets, [], filter, [], bare))
      .map((r) => [r.target, r.title, r.go ? r.go.kind + ":" + r.go.target : r.fix.template, r.buttons.map((b) => b.text)])
    expect(rows("")).toEqual([
      ["", "3 updates are waiting on 2 clients.", "update_all", ["Update all"]],
      ["", "3 addons on 2 clients were installed by hand or by another addon manager.", "adopt:", ["Take over all"]],
    ])
    expect(rows("retail")).toEqual([
      ["retail", "2 updates are waiting on Retail.", "update_target", ["Update Retail"]],
      ["retail", "1 addon on Retail was installed by hand or by another addon manager.", "adopt:retail", ["Take over Retail's addons"]],
    ])
    expect(rows("classic").map((r) => r[2])).toEqual(["update_target"])
    expect(rows("era").map((r) => r[2])).toEqual(["adopt:era"])
    expect(rows("wrath")).toEqual([])
    // Its own key and command, as `status -t` would give them.
    const narrowed = M.issueRows(M.issueSections(targets, [], "retail", [], bare))
    expect(narrowed.map((r) => r.key)).toEqual(["s/update/omaddons update -t retail", "s/adopt/omaddons adopt -t retail"])
    // A recommendation a problem row already runs stays that row's fix once narrowed too.
    const fixing = targets.map((t) => t.id !== "retail" ? t : Object.assign({}, t, { issues: [{ id: "x", severity: "p2", title: "Retail",
      remediation: { argv: ["omaddons", "update", "-t", "retail"], command: "omaddons update -t retail", runnable: true } }] }))
    expect(M.issueRows(M.issueSections(fixing, [], "retail", [], bare)).map((r) => [r.kind, r.go ? r.go.kind : r.fix.template]))
      .toEqual([["problem", "update_target"], ["suggestion", "adopt"]])

    // The count sums every client's, in addons; in folders when any client's binary
    // counts folders only, never calling them addons.
    const told = (list) => M.suggestionText("adopt", M.argvParts(["omaddons", "adopt"]), list)
    expect(told(targets)).toBe("3 addons on 2 clients were installed by hand or by another addon manager.")
    const older = targets.map((t) => t.id !== "retail" ? t : Object.assign({}, t, { adoptableAddons: undefined }))
    expect(told(older)).toBe("4 folders on 2 clients were installed by hand or by another addon manager.")
    expect(told(targets.map((t) => Object.assign({}, t, { adoptable: 0, adoptableAddons: 0 }))))
      .toBe("Addons on your clients were installed by hand or by another addon manager.")
    // One client's is still its own words.
    expect(M.suggestionText("adopt", M.argvParts(["omaddons", "adopt", "-t", "era"]), targets))
      .toBe("2 addons on Classic Era were installed by hand or by another addon manager.")
  })

  test("every recommendation the CLI makes has its own words", () => {
    // ubs:ignore — action names, not secrets
    // (list_unmanaged is never suggested, so it has none.)
    const actions = ["reinstall", "update", "adopt", "check_updates", "check_errors", "backup_create", "refresh_backups", "reinstall_widget",
      "remove_orphans", "forget_target", "inspect", "status"]
    for (const action of actions) {
      expect([action, M.suggestionText(action, M.argvParts(["omaddons", "status"]), [])]).not.toEqual([action, "omaddons suggests this next step."])
    }
    const parts = M.argvParts(["omaddons", "remove", "LibA", "LibB", "-t", "retail"])
    expect(parts).toEqual({ path: "remove", target: "retail", flags: [], operands: ["LibA", "LibB"] })
    expect(M.suggestionText("remove_orphans", parts, [{ id: "retail", displayName: "Retail" }])).toBe("Nothing on Retail needs LibA and LibB any more.")
    expect(M.suggestionText("something_new", parts, [])).toBe("omaddons suggests this next step.")
  })

  test("a CLI command runs through a template, a view of the panel's own, or the classifier", () => {
    const targets = [{ id: "retail", displayName: "Retail", issues: [] }]
    const way = (argv) => {
      const found = M.issueFix(M.cliAction(argv.join(" "), argv, false), targets)
      return found && [found.fix ? found.fix.template : found.go ? found.go.kind + ":" + found.go.view + ":" + found.go.target : found.action.argv.join(" "), found.label]
    }
    table([
      ["a_reinstall", ["omaddons", "install", "Plater", "-t", "retail", "--reinstall"], ["reinstall", "Repair Plater"]],
      ["an_update_of_one_addon", ["omaddons", "update", "DBM", "-t", "retail"], ["update_addon", "Update DBM"]],
      ["an_update_of_one_client", ["omaddons", "update", "-t", "retail"], ["update_target", "Update Retail"]],
      ["every_update", ["omaddons", "update"], ["update_all", "Update all"]],
      ["a_backup", ["omaddons", "backup", "create", "-t", "retail"], ["backup_target", "Back up Retail"]],
      ["every_backup", ["omaddons", "backup", "create"], ["backup_all", "Back up every client"]],
      ["a_check", ["omaddons", "outdated"], ["check::", "Check for updates"]],
      ["a_refresh", ["omaddons", "status"], ["refresh::", "Refresh"]],
      ["the_lua_errors", ["omaddons", "errors"], ["view:errors:", "Read Lua errors"]],
      ["the_backups", ["omaddons", "backup", "list", "-t", "retail"], ["view:backups:retail", "Refresh backups"]],
      ["a_look", ["omaddons", "list", "-t", "retail", "-v"], ["view:installed:retail", "Show Retail's addons"]],
      ["unmanaged_folders", ["omaddons", "list", "-t", "retail", "--unmanaged"], ["view:installed:retail", "Show Retail's addons"]],
      ["the_adopt_report", ["omaddons", "adopt", "-t", "retail"], ["adopt:installed:retail", "Take over Retail's addons"]],
      // omad-take-over-follow-ups-hh9z7.1: every client's, through the same flow.
      ["every_adopt_report", ["omaddons", "adopt"], ["adopt:installed:", "Take over all"]],
      ["a_forget", ["omaddons", "targets", "rm", "retail"], ["omaddons targets rm retail", "Forget Retail"]],
      ["a_removal", ["omaddons", "remove", "LibA", "-t", "retail"], ["omaddons remove LibA -t retail", "Remove LibA"]],
      // Any other shape runs as itself, through the classifier.
      ["an_install_with_more", ["omaddons", "install", "Plater", "-t", "retail", "--reinstall", "--channel", "beta"],
        ["omaddons install Plater -t retail --reinstall --channel beta", "Run the fix"]],
      ["a_pin", ["omaddons", "pin", "DBM", "-t", "retail"], ["omaddons pin DBM -t retail", "Run the fix"]],
      // Nothing for what the panel never runs.
      ["a_forced_command", ["omaddons", "install", "Foo", "-t", "retail", "--force"], null],
      ["a_repair_outside_its_flow", ["omaddons", "doctor", "fix", "--only", "fm-x"], null],
      // omad-widget-plugin-3bcbh.4: the panel's own folder is Omarchy's to write.
      ["the_panel", ["omaddons", "omarchy", "install"], null],
      ["the_panel_removed", ["omaddons", "omarchy", "remove"], null],
    ], way)
    expect(M.issueFix(null, targets)).toBeNull()
    // Those show as commands to copy, for a terminal.
    for (const argv of [["omaddons", "omarchy", "install"], ["omaddons", "omarchy", "install", "--section", "left"], ["omaddons", "omarchy", "remove"]]) {
      const action = M.cliAction(argv.join(" "), argv, false)
      expect([argv.join(" "), action.runnable, action.terminal, M.classifyCliArgv(argv).reason]).toEqual([argv.join(" "), false, true, "own_folder"])
      expect(() => M.cliArgv(argv, opts())).toThrow(/own_folder/)
    }
    // Reading the panel's state stays a command the panel may run.
    expect(M.classifyCliArgv(["omaddons", "omarchy", "status"]).ok).toBe(true)
    // A long name: the button cuts it, the recorded reason keeps it whole.
    const long = "Details_DamageMeter_StreamerModeAndPluginsCollection_Classic"
    const repair = M.issueFix(M.cliAction("x", ["omaddons", "install", long, "-t", "retail", "--reinstall"], false), targets)
    expect([repair.label, repair.fix.label]).toEqual(["Repair Details_DamageMeter_StreamerMod…", "Repair " + long])
    expect(M.buttonName("Plater")).toBe("Plater")
    // A client named at length: the run's label is one line within reasonOf's bound.
    const named = [{ id: "retail", displayName: "R".repeat(200), issues: [] }]
    const update = M.issueFix(M.cliAction("x", ["omaddons", "update", "-t", "retail"], false), named)
    expect([update.fix.label.length, update.label]).toEqual([120, "Update " + "R".repeat(31) + "…"])
    expect(M.buildArgv(update.fix.template, update.fix.slots, opts({ label: update.fix.label, preview: true })).argv).toContain("update")
  })

  test("problems keep status's order within a severity, whatever the engine's sort", () => {
    const env = JSON.parse(JSON.stringify(fixture("status-attention")))
    const issue = env.data.targets[0].issues[0]
    const severities = ["P2", "P1", "P2", "P1", "P2", "P1"]
    env.data.targets[0].issues = severities.map((severity, i) =>
      Object.assign(JSON.parse(JSON.stringify(issue)), { severity, title: "issue " + i }))
    env.data.issues = [{ id: "fm-a", severity: "P1", title: "machine", remediation: { command: "omaddons status", argv: ["omaddons", "status"], destructive: false } }]
    const status = M.reduceStatus(env, NOW)
    const rows = withTiesReversed(() => M.issueRows(M.issueSections(status.targets, [], "", status.issues)))
    expect(rows.filter((r) => r.kind === "problem").map((r) => r.title))
      .toEqual(["machine", "issue 1", "issue 3", "issue 5", "issue 0", "issue 2", "issue 4"])
  })

  test("a problem of no client is listed first among the problems, unless narrowed", () => {
    const env = JSON.parse(JSON.stringify(fixture("status-attention")))
    env.data.issues = [{ id: "fm-journal-pending", severity: "P0", title: "An interrupted change needs manual repair",
      remediation: { command: "omaddons status", argv: ["omaddons", "status"], destructive: false } }]
    const status = M.reduceStatus(env, NOW)
    expect(status.issues.map((i) => [i.severity, i.urgent])).toEqual([["P0", true]])
    const rows = M.issueRows(M.issueSections(status.targets, [], "", status.issues))
    expect([rows[0].target, rows[0].title]).toEqual(["", "An interrupted change needs manual repair"])
    const narrowed = M.issueRows(M.issueSections(status.targets, [], "retail", status.issues))
    expect(narrowed.every((r) => r.target !== "")).toBe(true)
  })

  // An issue's remediation reaches the row through cliAction: a forced repair (M4-D38)
  // is text until its explanation has been read, never one key away.
  const remediated = (argv) => {
    const env = JSON.parse(JSON.stringify(fixture("status-attention")))
    env.data.targets[0].issues[0].remediation = { command: argv.join(" "), argv: argv, destructive: false }
    return M.reduceStatus(env, NOW).targets[0].issues[0].remediation
  }
  const FIX = ["omaddons", "doctor", "fix", "--only", "fm-x", "-t", "retail"]

  test("cliAction refuses an argv holding --force", () => {
    const forced = remediated(FIX.concat(["--force", "--yes"]))
    expect([forced.runnable, forced.argv, forced.command]).toEqual([false, null, FIX.concat(["--force", "--yes"]).join(" ")])
  })

  test("cliAction keeps an argv without a consent flag, but a repair runs only through its own flow", () => {
    const reinstall = ["omaddons", "install", "Plater", "-t", "retail", "--reinstall"]
    expect([remediated(reinstall).runnable, remediated(reinstall).argv]).toEqual([true, reinstall])
    // G2: `doctor fix` from CLI output is text; the bound doctor_fix template runs it.
    const fix = remediated(FIX)
    expect([fix.runnable, fix.argv, fix.command]).toEqual([false, null, FIX.join(" ")])
  })

  test("a consent flag past -- is refused too", () => {
    const install = remediated(["omaddons", "install", "--", "--force"])
    expect([install.runnable, install.argv]).toEqual([false, null])
  })

  test("a prose remediation is a sentence with nothing to copy; a refused command is text to copy", () => {
    const env = fixture("status-attention")
    const prose = "quit the game, then run any change"
    env.data.targets[0].issues.push(Object.assign({}, env.data.targets[0].issues[0], { remediation: { command: prose, argv: null, destructive: false } }))
    env.data.targets[0].issues.push(Object.assign({}, env.data.targets[0].issues[0], { remediation: { command: "rm -rf ~", argv: ["rm", "-rf", "~"], destructive: true } }))
    env.data.targets[0].issues.push(Object.assign({}, env.data.targets[0].issues[0], { remediation: { command: "omaddons install Foo --force", argv: ["omaddons", "install", "Foo", "--force"], destructive: false } }))
    const rows = M.issueRows(M.issueSections(M.reduceStatus(env, NOW).targets, [], ""))
    const pick = (r) => [r.action, r.fix, r.prose, r.text, r.note, r.buttons.map((b) => b.name), M.copyText(r)]
    // The same problem three times, each with its own key.
    expect(rows.map((r) => r.key)).toEqual(["p/retail/fm-state_files-record-folder-missing/Baz", "p/retail/fm-state_files-record-folder-missing/Baz#2",
      "p/retail/fm-state_files-record-folder-missing/Baz#3", "p/retail/fm-state_files-record-folder-missing/Baz#4"])
    expect(pick(rows[1])).toEqual([null, null, prose, "", "", ["explain"], ""])
    // An argv that is no omaddons command line is neither run nor offered to copy.
    expect(pick(rows[2])).toEqual([null, null, "", "", "", ["explain"], ""])
    expect(pick(rows[3])).toEqual([null, null, "", "omaddons install Foo --force",
      "This needs your go-ahead, which the panel never gives: read the explanation, then run it in a terminal.",
      ["explain", "copy"], "omaddons install Foo --force"])
  })

  test("d dismisses what was shown, one client at a time", () => {
    expect(M.dismissPlan(ERRORS(), "").map((p) => p.target)).toEqual(["retail"])
    expect(M.dismissPlan(ERRORS(), "retail")[0].token).toMatch(/^pc1:/)
    expect(M.dismissPlan(ERRORS(), "era")).toEqual([])
    expect(M.dismissPlan(null, "")).toEqual([])
    expect(M.boundStaleText("dismiss_errors", fixture("dismiss-stale"))).toBe("New errors arrived; review them")
  })

  test("All searches every client at once; installs go only where the hint allows", () => {
    expect(M.searchRequest("dbm", "")).toEqual({ template: "search_all", slots: { query: "dbm" } })
    expect(M.searchRequest("dbm", "retail")).toEqual({ template: "search", slots: { target: "retail", query: "dbm" } })
    for (const r of [M.searchRequest("--dbm", ""), M.searchRequest("--dbm", "retail")]) {
      expect(M.buildArgv(r.template, r.slots, opts()).argv.slice(-2)).toEqual(["--", "--dbm"])
    }
    const result = M.reduceSearch(fixture("search")).rows[0]
    expect(result.hints).toEqual({ retail: "likely" })
    const targets = [{ id: "retail", displayName: "Retail" }, { id: "era", displayName: "Classic Era" }]
    // A result with no build per client (`builds` null) installs its own ref everywhere.
    expect(result.builds).toBeNull()
    expect(M.installTargets(result, targets)).toEqual([
      { id: "retail", client: "Retail", hint: "likely", installed: false, ref: result.ref, words: "Probably works on Retail", eligible: true },
      { id: "era", client: "Classic Era", hint: "unknown", installed: false, ref: result.ref, words: "Not known yet for Classic Era", eligible: false }])
    expect(M.installTargets(Object.assign({}, result, { hints: { retail: "no" } }), targets)[0].eligible).toBe(false)
  })

  // omad-8c50i.60: `i` and + ask where only when there is a choice. Each case's clients
  // are [id, hint, installed there]; a target is that client's line, with the ref an
  // install there takes.
  test("installChoice: the scope's client, the one client that can take it, else the chooser", () => {
    const NAMES = { retail: "Retail", era: "Classic Era", classic: "Mists of Pandaria Classic", forever: "WoW: Forever",
      wotlk: "Wrath 3.3.5a private server" }
    const rowOf = (clients, extra) => {
      const result = Object.assign({ ref: "gh:o/foo", builds: null,
        hints: Object.fromEntries(clients.map(([id, hint]) => [id, hint])) }, extra || {})
      const status = clients.map(([id]) => ({ id, displayName: NAMES[id] }))
      const installed = clients.filter(([, , has]) => has).map(([id]) => ({ id }))
      return { ref: result.ref, targets: M.targetsFor(result, status, installed) }
    }
    const of = (choice) => choice === null ? null : choice.chooser ? { chooser: true } : { target: [choice.target.id, choice.target.ref] }
    const BUILD = "wowace:bug-grabber#r152"
    const cases = [
      ["scope_chosen", "retail", rowOf([["retail", "yes"], ["era", "no"]]), { target: ["retail", "gh:o/foo"] }],
      ["scope_without_a_line", "wotlk", rowOf([["retail", "yes"]]), { target: ["wotlk", "gh:o/foo"] }],
      ["one_among_no_unknown_installed", "", rowOf([["retail", "likely"], ["era", "no"], ["classic", "unknown"], ["forever", "yes", true]]),
        { target: ["retail", "gh:o/foo"] }],
      ["one_client_on_the_machine", "", rowOf([["retail", "yes"]]), { target: ["retail", "gh:o/foo"] }],
      ["one_with_its_own_build", "", rowOf([["retail", "yes", true], ["wotlk", "yes"]], { ref: "wowace:bug-grabber", builds: { wotlk: BUILD } }),
        { target: ["wotlk", BUILD] }],
      ["two_eligible", "", rowOf([["retail", "yes"], ["era", "likely"], ["wotlk", "no"]]), { chooser: true }],
      ["three_eligible", "", rowOf([["retail", "yes"], ["era", "yes"], ["classic", "yes"]]), { chooser: true }],
      ["none_eligible", "", rowOf([["retail", "no"], ["era", "yes", true]]), null],
    ]
    for (const [name, filter, row, expected] of cases) {
      expect([name, of(M.installChoice(row, filter))], JSON.stringify(row.targets)).toEqual([name, expected])
    }
    // The target is the row's own line, every field of it (the chooser's line is the same).
    const own = rowOf([["retail", "yes", true], ["wotlk", "yes"]], { ref: "wowace:bug-grabber", builds: { wotlk: BUILD } })
    expect(M.installChoice(own, "").target).toBe(own.targets[1])
    // Nothing to go on: no row, no targets.
    expect([M.installChoice(null, ""), M.installChoice({ targets: [] }, "")]).toEqual([null, null])
  })

  test("raw lines only for the row that asked; popularity", () => {
    const raw = { selection: { target: "retail", addon: "Foo" }, data: M.reduceErrors(fixture("errors-raw")) }
    const row = { target: "retail", addon: "Foo" }
    const lines = M.rawLines(raw, row)
    expect(lines[0]).toContain("attempt to index a nil value")
    expect(lines.join("\n")).toContain("FakeChar")
    expect(M.rawLines(raw, { target: "retail", addon: "Bar" })).toBeNull()
    expect(M.rawLines(null, row)).toBeNull()
    // A read that failed is said for the row that asked, with no lines (omad-xyip6.13).
    const failed = { selection: { target: "retail", addon: "Foo" }, data: null, failed: "Raw details: timeout" }
    expect([M.rawFailed(failed, row), M.rawLines(failed, row)]).toEqual([true, []])
    expect([M.rawFailed(failed, { target: "retail", addon: "Bar" }), M.rawFailed(raw, row), M.rawFailed(null, row)]).toEqual([false, false, false])
    expect([M.popularityText({ downloads: 2100000 }), M.popularityText({ downloads: null, stars: 412 }), M.popularityText({})])
      .toEqual(["2.1M downloads", "412 stars", ""])
  })

  test("the new templates build with hostile slots", () => {
    const raw = M.buildArgv("errors_raw", { target: "retail", addon: "-rf" }, opts())
    expect(raw.argv.slice(-1)).toEqual(["--addon=-rf"])
    const dismiss = M.buildArgv("dismiss_errors", { target: "retail" }, opts({ token: TOKEN }))
    expect(dismiss.argv).toContain("--if-match")
    expect(() => M.buildArgv("dismiss_errors", { target: "retail" }, opts())).toThrow()
  })
})

// RG-60: when an error began and the change before it, read from envelopes the real
// binary wrote (`error_link_fixtures`): every new output is a field or a COPY id.
describe("the error page's reads", () => {
  const errorAt = (env, file) => {
    for (const t of M.reduceErrors(env).targets) {
      for (const a of t.addons) {
        for (const e of a.errors) if ((e.location || "").includes(file)) return { addon: a, error: e }
      }
    }
    throw new Error("no error at " + file)
  }

  test("a current link: its change, word, tag and the ways back the binary gave", () => {
    const { addon, error } = errorAt(fixture("errors-link"), "core.lua:12")
    const link = error.afterChange
    expect([link.kind, link.relation, link.confidence, link.current, link.stateWords])
      .toEqual(["update", "own", "high", true, null])
    expect([link.confidenceWords, link.tag]).toEqual(["errors.confidence.high", "errors.tag.update"])
    expect(link.changed).toEqual([{ addon: "Foo", change: "updated", fromVersion: "v1", toVersion: "v2", stillInstalled: true }])
    expect([link.cleanSessions, link.sameSession, link.unknowns]).toEqual([0, false, []])
    expect(link.commands.map((c) => c.action)).toEqual(["rollback", "reject_link"])
    const run = link.commands[0].run
    expect([run.runnable, run.destructive, run.argv.slice(1, 4)]).toEqual([true, true, ["skip", "Foo", "--back"]])
    expect([error.firstSeen.basis, error.firstSeen.words]).toEqual(["observed", "errors.first_seen.observed"])
    expect(error.judgment).toEqual({ state: "complete", gap: null })
    expect([addon.afterChange.confidence, addon.afterChange.tag]).toEqual(["high", "errors.tag.update"])
  })

  test("a baseline, a related and an unknown error each name their sentence", () => {
    const baseline = errorAt(fixture("errors-link"), "boss.lua:3").error
    expect([baseline.firstSeen.basis, baseline.firstSeen.reason, baseline.firstSeen.words, baseline.afterChange])
      .toEqual(["baseline", "first_read", "errors.first_seen.reason.first_read", null])
    const related = errorAt(fixture("errors-related"), "core.lua:14").error
    expect([related.firstSeen.basis, related.firstSeen.words, related.afterChange])
      .toEqual(["related", "errors.first_seen.related", null])
    expect(related.firstSeen.relatedFingerprint).toBe(errorAt(fixture("errors-related"), "core.lua:12").error.fingerprint)
    const unknown = errorAt(fixture("errors-unknown"), "core.lua:12").error
    expect([unknown.firstSeen.basis, unknown.firstSeen.words])
      .toEqual(["unknown", "errors.first_seen.reason.absence_unproven"])
  })

  test("a link with unknowns names each, and a weaker word", () => {
    const link = errorAt(fixture("errors-link-unknowns"), "core.lua:12").error.afterChange
    expect([link.confidence, link.unknowns, link.unknownWords])
      .toEqual(["medium", ["running"], ["errors.unknown.running"]])
    expect(link.confidenceWords).toBe("errors.confidence.medium")
  })

  test("status carries the top addon's link brief, and every id has words", () => {
    const status = M.reduceStatus(fixture("status-errors-link"))
    const top = status.targets[0].errors.top[0]
    expect([top.addon, top.afterChange.confidence, top.afterChange.tag]).toEqual(["Foo", "high", "errors.tag.update"])
    const ids = []
    for (const name of ["errors-link", "errors-related", "errors-unknown", "errors-link-unknowns"]) {
      for (const a of M.reduceErrors(fixture(name)).targets[0].addons) {
        if (a.afterChange) ids.push(a.afterChange.tag, a.afterChange.confidenceWords)
        for (const e of a.errors) {
          if (e.firstSeen && e.firstSeen.words) ids.push(e.firstSeen.words)
          if (e.afterChange) ids.push(e.afterChange.tag, e.afterChange.confidenceWords, ...e.afterChange.unknownWords)
        }
      }
    }
    for (const id of ids.filter(Boolean)) expect(typeof M.COPY[id] === "string" ? id : "missing " + id).toBe(id)
    for (const state of ["expired", "database_replaced", "rejected"]) expect(typeof M.COPY["errors.link." + state]).toBe("string")
    for (const c of ["high", "medium", "low"]) expect(typeof M.COPY["errors.confidence." + c]).toBe("string")
  })

  test("an error no change was judged for has no link", () => {
    const { error } = errorAt(fixture("errors"), "core.lua:12")
    expect(error.afterChange).toBe(null)
  })
})

// RG-61: the way back, from the page to the plan sheet, and the toast's link.
describe("the way back from an error", () => {
  test("the page's section and its Go back come from the envelope, Enter's first", () => {
    const env = fixture("errors-link")
    const errors = M.reduceErrors(env)
    const sections = M.errorSections(errors, [], "", NOW)
    const row = M.errorRows(sections).find((r) => r.addon === "Foo")
    expect(row.chips.map((c) => c.text)).toContain("after update")
    const page = M.errorPage(row, NOW)
    const linked = page.errors.find((e) => e.location.endsWith("core.lua:12"))
    expect([linked.change.heading, linked.change.word, linked.change.lines]).toEqual(["What changed before this", "likely", ["Foo v1 → v2"]])
    expect(linked.change.buttons.map((b) => [b.action, b.label, b.running]))
      .toEqual([["rollback", "Go back", "Go back"], ["reject_link", "Not this update", "Unlinking that change"]])
    const first = M.errorPageAction(page)
    expect(first.run.argv.slice(0, 4)).toEqual(["omaddons", "skip", "Foo", "--back"])
    const baseline = page.errors.find((e) => e.location.endsWith("boss.lua:3"))
    expect(baseline.change).toBe(null)
    // A `low` link carries no button, even were the binary to give one.
    const low = JSON.parse(JSON.stringify(errors))
    low.targets[0].addons.forEach((a) => a.errors.forEach((e) => { if (e.afterChange) e.afterChange.confidence = "low" }))
    const lowPage = M.errorPage(M.errorRows(M.errorSections(low, [], "", NOW)).find((r) => r.addon === "Foo"), NOW)
    expect(lowPage.errors.every((e) => !e.change || e.change.buttons.length === 0)).toBe(true)
    expect(M.errorPageAction(lowPage)).toBe(null)
  })

  // RG-42: gone back from v2, and the error came back in a session that loaded v1 from its
  // start. The page says so beside the grade, and its one button offers v2 again.
  test("an error that came back after going back says so, and offers the release again", () => {
    const page = (env) => M.errorPage(M.errorRows(M.errorSections(M.reduceErrors(env), [], "", NOW)).find((r) => r.addon === "Foo"), NOW)
    const change = (env) => page(env).errors.find((e) => e.location.endsWith("core.lua:12")).change
    const returned = change(fixture("errors-returned"))
    expect([returned.lines, returned.word, returned.facts]).toEqual([["Foo v1 → v2"], "likely",
      ["Also seen after going back to v1, so v2 may not be the cause"]])
    expect(returned.buttons.map((b) => [b.action, b.label])).toEqual([["unskip", "Offer v2 again"], ["reject_link", "Not this update"]])
    const run = M.errorPageAction(page(fixture("errors-returned"))).run
    expect([run.runnable, run.destructive, run.argv.slice(0, 3), run.argv.slice(4)]).toEqual([true, false,
      ["omaddons", "unskip", "--tx"], ["-t", "retail"]])
    // Its click previews first, as every change that stores a plan does.
    expect(M.storesPlan("unskip")).toBe(true)
    // A link with another way back says nothing of the kind.
    expect(change(fixture("errors-link")).facts).toEqual([])
  })

  // RG-80: the player says the change is not to blame. The error stays, new; the page
  // keeps what it knows of the change, and offers nothing for it.
  test("Not this update runs at once, and the link it leaves is words alone", () => {
    const rowOf = (errors) => M.errorRows(M.errorSections(errors, [], "", NOW)).find((r) => r.addon === "Foo")
    const before = M.reduceErrors(fixture("errors-link"))
    const at = (page) => page.errors.find((e) => e.location.endsWith("core.lua:12"))
    const button = at(M.errorPage(rowOf(before), NOW)).change.buttons[1]
    expect([button.run.runnable, button.run.destructive, button.run.argv.slice(0, 3)])
      .toEqual([true, false, ["omaddons", "errors", "reject"]])
    const verdict = M.classifyCliArgv(button.run.argv)
    expect([verdict.path, verdict.mutates, M.storesPlan(verdict.path)]).toEqual(["errors reject", true, false])
    expect(M.resultLine(fixture("errors-reject"), CONTEXT, [])).toBe("That change is no longer linked to the error")

    const row = rowOf(M.reduceErrors(fixture("errors-rejected")))
    expect(row.chips.map((c) => c.text)).not.toContain("after update")
    const page = M.errorPage(row, NOW)
    const change = at(page).change
    expect([change.word, change.lines, change.state, change.buttons])
      .toEqual(["likely", ["Foo v1 → v2"], "You said this isn't the cause", []])
    expect(at(page).meta).toContain("new")
    expect(M.errorPageAction(page)).toBe(null)
  })

  test("a change that is no update says so, and Enter never rejects", () => {
    const env = structuredClone(fixture("errors-link"))
    const link = env.data.targets[0].addons.find((a) => a.addon === "Foo").errors.find((e) => e.location.endsWith("core.lua:12")).after_change
    link.kind = "undo"
    link.commands = link.commands.filter((c) => c.action === "reject_link")
    const page = M.errorPage(M.errorRows(M.errorSections(M.reduceErrors(env), [], "", NOW)).find((r) => r.addon === "Foo"), NOW)
    expect(page.errors.flatMap((e) => e.change ? e.change.buttons.map((b) => b.label) : [])).toEqual(["Not this change"])
    expect(M.errorPageAction(page)).toBe(null)
  })

  test("the classifier admits skip as a destructive, plan-storing path: a rollback previews", () => {
    const argv = ["omaddons", "skip", "Foo", "--back", "--tx", "01M8Q2VA00000000000000000A", "-t", "retail"]
    const verdict = M.classifyCliArgv(argv)
    expect([verdict.ok, verdict.path, verdict.destructive, verdict.mutates]).toEqual([true, "skip", true, true])
    expect(M.storesPlan("skip")).toBe(true)
  })

  test("the plan sheet says where a rollback goes and what it skips", () => {
    const env = fixture("skip-back-preview")
    const sheet = M.previewDecision({ mode: "match", shown: [], again: false, path: "skip", context: CONTEXT, targets: [] }, env).sheet
    expect([sheet.title, sheet.confirmLabel]).toEqual(["Take Foo back on retail?", "Go back"])
    expect([sheet.lead, sheet.items, sheet.effects, sheet.details]).toEqual([
      "This takes Foo on retail from v2 back to v1, with the files that were installed before. Updates then pass over v2.", [], [], []])
    expect(sheet.destructive).toBe(true)
    // The item a sheet of several would list.
    expect(sheet.named.map((i) => i.text)).toEqual(["Foo goes back to v1: the files that were installed before; v2 is skipped"])
  })

  test("a stale rollback's preview is the envelope's own refusal", () => {
    const env = fixture("skip-back-stale")
    expect([env.ok, env.error.code]).toEqual([false, "plan_stale"])
    expect(env.error.message).toContain("is at v3, not at v2")
  })

  test("the toast names a high link's addon, and only names, ids and counts", () => {
    const linked = M.errorFacts(M.reduceStatus(fixture("status-errors-link"), NOW).targets)
    expect(linked.after).toEqual(["Foo"])
    const argv = M.errorToastArgv(linked, "a44.omaddons-fixture")
    expect(argv[8]).toBe("Foo " + linked.counts[0] + " · after Foo's update")
    const plain = M.errorFacts(M.reduceStatus(fixture("status-errors"), NOW).targets)
    expect(M.errorToastArgv(plain, "a44.omaddons-fixture")[8]).toBe("Foo 2")
    for (const part of argv.slice(7, 9)) {
      expect(part.includes("v1") || part.includes("v2") || part.includes("core.lua")).toBe(false)
    }
  })
})

describe("the Backups view and the restore chooser", () => {
  const LISTED = () => M.reduceBackups(fixture("backups"))
  const DETAIL = () => M.reduceBackups(fixture("backups-detail"))
  // The header's automatic-backup sentence when they are on, and a card's when its drive
  // can't clone (omad-8c50i.12).
  // What a backup saves, in every state (omad-8c50i.40): the whole WTF/, never "addon settings" alone.
  const ON = "Automatic backups are on. Before the day's first change and after you play, omaddons saves your game options, keybindings, macros, chat and every addon's settings."
  const WHAT = "A backup saves your game options, keybindings, macros, chat and every addon's settings."
  const NO_REFLINK = "This drive can't make free copies, so automatic backups are skipped. Back up by hand, or choose full copies in Settings."

  test("times are local, as the bar's clock shows them", () => {
    const zone = process.env.TZ
    process.env.TZ = "America/Chicago"
    try {
      expect(M.dateText("2026-10-23T05:31:00Z")).toBe("2026-10-23 00:31")
      expect(M.dateText("not a time")).toBe("not a time")
      expect(M.dateText("")).toBe("")
    } finally {
      if (zone === undefined) delete process.env.TZ
      else process.env.TZ = zone
    }
  })

  // Days are counted by the local calendar. In a zone 12 or more hours from UTC whose
  // clock changes across that line (New Zealand, UTC+12 and +13), local midnight as an
  // instant rounds to a different day number on each side: the day after a change read
  // as the same day ("Today" for yesterday) or two days on ("Monday" for yesterday).
  test("yesterday is yesterday across a clock change twelve hours from UTC", () => {
    const zone = process.env.TZ
    process.env.TZ = "Pacific/Auckland"
    try {
      // 2026-09-27 02:00 NZST → 03:00 NZDT (+12 → +13); 2027-04-04 03:00 NZDT → 02:00 NZST.
      for (const [then, now] of [
        ["2026-09-26T22:00:00Z", "2026-09-27T22:00:00Z"], // Sun 27th 11:00 → Mon 28th 11:00
        ["2026-09-25T22:00:00Z", "2026-09-26T22:00:00Z"], // Sat 26th 10:00 → Sun 27th 11:00
        ["2027-04-02T22:00:00Z", "2027-04-03T22:00:00Z"], // Sat 3rd 11:00 → Sun 4th 10:00
        ["2027-04-03T22:00:00Z", "2027-04-04T22:00:00Z"], // Sun 4th 10:00 → Mon 5th 10:00
        ["2026-06-10T22:00:00Z", "2026-06-11T22:00:00Z"], // no change near
      ]) {
        const at = Date.parse(now)
        expect([then, M.dayText(then, at)]).toEqual([then, "Yesterday"])
        expect([now, M.dayText(now, at)]).toEqual([now, "Today"])
        expect(M.whenText(then, at).startsWith("yesterday")).toBe(true)
      }
    } finally {
      if (zone === undefined) delete process.env.TZ
      else process.env.TZ = zone
    }
  })

  // 1n2p.38: Qt's engine spends about a millisecond on a text Date.parse cannot read, so
  // only an RFC 3339 instant or a date reaches it; the CLI's nanoseconds parse.
  test("times are read from RFC 3339 text only", () => {
    expect(M.instantMs("2026-11-01T10:00:00Z")).toBe(Date.UTC(2026, 10, 1, 10))
    expect(M.instantMs("2026-11-01T10:00:00.123456789Z")).toBe(Date.UTC(2026, 10, 1, 10, 0, 0, 123))
    expect(M.instantMs("2026-11-01T11:00:00+01:00")).toBe(Date.UTC(2026, 10, 1, 10))
    expect(M.instantMs("2026-11-01")).toBe(Date.UTC(2026, 10, 1))
    for (const text of ["", "not a time", "v1.2", "Nov 1, 2026", "2026-11-01T10:00:00Z trailing", null, undefined, 1793527200000])
      expect(Number.isNaN(M.instantMs(text))).toBe(true)
    // What every caller then says of no time.
    expect(M.releaseAge(null, 0)).toBe("")
    expect(M.sinceText("", 0)).toBe("")
    expect(M.whenText("", 0)).toBe("")
    expect(M.dayText("", 0)).toBe("")
  })

  // Design doc §6.9: decimal units, one decimal under 100.
  test("sizes are decimal, as the file manager shows them", () => {
    expect([0, 999, 1218, 15937536, 68719476736, 999500, 123456789].map(M.bytesText))
      .toEqual(["0 B", "999 B", "1.2 kB", "15.9 MB", "68.7 GB", "1.0 MB", "123 MB"])
  })

  // 1n2p.29: a card per client, then two-line rows with markers as chips (UX-14, UX-40),
  // and no CLI term anywhere.
  test("a card per client, then rows that say when, why, how big and what they prove", () => {
    const listed = LISTED()
    const retail = listed.targets[0]
    expect([retail.id, retail.auto.mode, retail.freeBytes > 0, retail.backups[0].integrity, retail.backups[0].reason])
      .toEqual(["retail", "daily", true, "metadata_only", "Fixture (bar widget)"])
    const at = Date.parse(retail.backups[0].capturedAt) + 30 * 60000
    const targets = [{ id: "retail", displayName: "Retail", running: true, runningUnknown: false, issues: [], backups: null, undoSnapshots: null }]
    const view = M.backupView(listed, "", at, targets)
    const [card] = view.sections
    expect([card.title, card.count, card.backUp.label, card.cleanUp]).toEqual(["Retail", "running", "Back up Retail", false])
    // Its one client's automatic backups are the header's, said once (omad-8c50i.12),
    // and the free space shows nowhere.
    expect(view.header).toEqual([ON])
    expect(card.lines).toEqual(["1 backup · 1.2 kB · newest 30 min ago"])
    const row = card.rows[0]
    expect([row.title, row.meta, row.chips, row.band]).toEqual(["30 min ago · made by you · “Fixture (bar widget)”", "5 files · 1.2 kB", [], ""])
    expect(row.actions.map((a) => [a.name, a.tooltip])).toEqual([["restore", "Restore settings (r)"], ["remove", "Delete (x)"]])
    // Verified, taken while the game wrote, in use: its proof, the game writing, a chip,
    // and no delete (M3-D48).
    const other = JSON.parse(JSON.stringify(fixture("backups")))
    Object.assign(other.data.targets[0].backups[0], { integrity: "verified", baseline: "capture", busy: true, consistency: "best_effort",
      kind: "auto", trigger: "post_session", reason: null })
    const busy = M.backupSections(M.reduceBackups(other), "retail", at)[0].rows[0]
    expect([busy.title, busy.meta, busy.chips.map((c) => c.text)]).toEqual(["30 min ago · after play",
      "5 files · 1.2 kB · checked when made · taken while the game was writing", ["in use"]])
    expect(busy.actions.map((a) => a.name)).toEqual(["restore"])
    // Damaged: the urgent band and chip, and nothing to restore.
    Object.assign(other.data.targets[0].backups[0], { integrity: "damaged", busy: false, restorable: false })
    const damaged = M.backupSections(M.reduceBackups(other), "retail", at)[0].rows[0]
    expect([damaged.band, damaged.chips, damaged.actions.map((a) => a.name)]).toEqual(["urgent", [{ text: "damaged", urgent: true }], ["remove"]])
    // No state glyph (omad-8c50i.47): the band and the urgent chip say it.
    expect(["glyph" in row, "glyph" in busy, "glyph" in damaged]).toEqual([false, false, false])
    expect(M.backupSections(listed, "era", at)).toEqual([])
    // A client with no backups (which `backup list` omits) still has its card, from
    // status: where automatic backups cannot work it says so, and its undo data.
    const era = { id: "era", displayName: "Classic Era", issues: [],
      backups: { count: 0, auto: { mode: "daily", capability: "unsupported", last: null }, freeBytes: 2 * 10 ** 9, bytes: null },
      undoSnapshots: { count: 30, prunable: 12, oldestAt: null, bytes: 891000000, truncated: false } }
    const withEra = M.backupSections(listed, "", at, [era])
    expect(withEra.map((s) => s.title)).toEqual(["Classic Era", "retail"])
    // Its automatic backups differ from Retail's, so each card says its own.
    expect(withEra[0].lines).toEqual([NO_REFLINK, "No backups yet.", "Undo data for 30 changes · 891 MB · 12 due for cleanup"])
    expect(withEra[1].lines[0]).toBe("Automatic backups are on.")
    expect(M.backupView(listed, "", at, [era]).header).toEqual([WHAT])
    expect([withEra[0].rows, withEra[0].cleanUp]).toEqual([[], true])
    // A card takes no cursor row: the first backup row is still row 0.
    expect(withEra[1].rows[0].index).toBe(0)
    const nothing = new RegExp(["WTF/", "apparent", "best effort", "metadata", "verified", "post session", "manual"].join("|"))
    for (const s of withEra.concat([busy, damaged].map((r) => ({ lines: [r.title, r.meta], rows: [] })))) {
      for (const text of s.lines.concat(s.rows.flatMap((r) => [r.title, r.meta]))) expect(text).not.toMatch(nothing)
    }
  })

  // omad-4h0d.20: before `backup list` answers, or when it never did, each card counts
  // what `status` counts: "none yet" only for a client that has none, and no "0 shown".
  // A failed read claims what was read earlier only when something was.
  test("before the list answers, a card counts status's backups, and a failed read says so", () => {
    const auto = { mode: "daily", capability: "supported", last: null }
    const client = (id, displayName, count) => ({ id, displayName, issues: [], undoSnapshots: null,
      backups: { count, stale: false, latest: null, auto, freeBytes: 2 * 10 ** 9, bytes: count ? 31875072 : null } })
    const targets = [client("retail", "Retail", 5), client("era", "Classic Era", 0)]
    const unread = M.backupSections(null, "", NOW, targets)
    expect(M.backupView(null, "", NOW, targets).header).toEqual([ON])
    expect(unread.map((s) => [s.target, s.lines])).toEqual([["era", ["No backups yet."]], ["retail", ["5 backups · 31.9 MB"]]])
    expect(unread.every((s) => s.rows.length === 0)).toBe(true)
    // Read: the list names retail's, and era (which it omits) has none.
    const listed = LISTED()
    expect(M.backupSections(listed, "", NOW, targets).find((s) => s.target === "era").lines).toContain("No backups yet.")

    const state = (service) => M.viewState("backups", { service: Object.assign({ targets, reading: [], outcomes: {} }, service),
      filter: "", rows: unread.length, allRows: unread.length, nowMs: NOW })
    // In flight: the cards stay, and the view says it is reading again.
    expect(state({ backups: null, reading: ["backups"] }).refreshing).toBe(true)
    // Failed with nothing read before: said as such, with Try again, never "earlier".
    const failed = state({ backups: null, outcomes: { backups: "failed" } })
    expect(failed.notices.map((n) => [n.sentence, n.action && n.action.name])).toEqual([["Couldn't read your backups.", "retry"]])
    // Failed after a read: what is shown is that read, and how old it is.
    const again = state({ backups: listed, backupsAt: NOW - 10 * 60000, outcomes: { backups: "failed" } })
    expect(again.notices[0].sentence).toBe("Couldn't read your backups again; showing what was read 10 min ago.")
  })

  // omad-8c50i.12: the header says once what every live client in scope shares (their
  // automatic backups, with what a backup is; "No backups yet." when none has one), and a
  // card says only what is its own. No free space but low space's, and no colon.
  test("the header says once what every client shares, and a card only its own", () => {
    const on = { mode: "daily", capability: "supported", last: null }
    const off = { mode: "off", capability: "supported", last: null }
    const low = { mode: "daily", capability: "supported", last: { at: "", result: "space_low" } }
    const client = (id, displayName, count, auto, more) => Object.assign({ id, displayName, issues: [], undoSnapshots: null,
      backups: { count, stale: false, latest: null, auto: auto || on, freeBytes: 39.2 * 10 ** 9, bytes: count ? 31875072 : null } }, more)
    const three = (counts, autos) => [client("era", "Classic Era", counts[0], autos && autos[0]),
      client("forever", "WoW: Forever", counts[1], autos && autos[1]), client("retail", "Retail", counts[2], autos && autos[2])]
    const view = (targets, filter) => {
      const v = M.backupView(null, filter || "", NOW, targets)
      return [v.header, v.sections.map((s) => [s.target, s.lines])]
    }
    const cases = [
      // A fresh install: the header says it all, and the cards hold a name and Back up.
      ["fresh", three([0, 0, 0]), "", [[ON, "No backups yet."], [["era", []], ["forever", []], ["retail", []]]]],
      ["mixed", three([0, 0, 5]), "", [[ON], [["era", ["No backups yet."]], ["forever", ["No backups yet."]], ["retail", ["5 backups · 31.9 MB"]]]]],
      ["all_backed_up", three([1, 2, 5]), "", [[ON], [["era", ["1 backup · 31.9 MB"]], ["forever", ["2 backups · 31.9 MB"]],
        ["retail", ["5 backups · 31.9 MB"]]]]],
      // One client's automatic backups differ: every card says its own, the header what a
      // backup saves alone.
      ["differing", three([0, 0, 0], [on, off, on]), "", [[WHAT, "No backups yet."], [["era", ["Automatic backups are on."]],
        ["forever", ["Automatic backups are off."]], ["retail", ["Automatic backups are on."]]]]],
      ["differing_mixed", three([0, 0, 5], [on, on, off]), "", [[WHAT], [["era", ["Automatic backups are on.", "No backups yet."]],
        ["forever", ["Automatic backups are on.", "No backups yet."]], ["retail", ["Automatic backups are off.", "5 backups · 31.9 MB"]]]]],
      // Under one client: the same rule, nothing said twice; off says what a backup saves.
      ["one_client", three([0, 0, 5], [on, off, on]), "forever", [["Automatic backups are off. " + WHAT, "No backups yet."], [["forever", []]]]],
      ["one_client_backed_up", three([0, 0, 5]), "retail", [[ON], [["retail", ["5 backups · 31.9 MB"]]]]],
      // Low space on one drive for all: the free space, said once, then what a backup saves.
      ["low_everywhere", three([0, 0, 5], [low, low, low]), "",
        [["Automatic backups are paused because only 39.2 GB is free. " + WHAT], [["era", ["No backups yet."]], ["forever", ["No backups yet."]],
          ["retail", ["5 backups · 31.9 MB"]]]]]
    ]
    for (const [name, targets, filter, expected] of cases) expect([name, view(targets, filter)]).toEqual([name, expected])

    // Low space on drives with different room: each card names its own.
    const drives = three([0, 0, 0], [low, low, low])
    drives[0].backups.freeBytes = 1.5 * 10 ** 9
    expect(view(drives)).toEqual([[WHAT, "No backups yet."], [["era", ["Automatic backups are paused because only 1.5 GB is free."]],
      ["forever", ["Automatic backups are paused because only 39.2 GB is free."]],
      ["retail", ["Automatic backups are paused because only 39.2 GB is free."]]]])

    // A missing client's card says all of its own, and counts for neither.
    const gone = three([0, 0, 0]).concat([client("wotlk", "Wrath", 2, off, { missing: true })])
    expect(view(gone)).toEqual([[ON, "No backups yet."], [["era", []], ["forever", []], ["retail", []],
      ["wotlk", ["Automatic backups are off.", "2 backups · 31.9 MB"]]]])

    // An unreadable folder is never "none": the header can't say "No backups yet.".
    const unreadable = three([0, 0, 0])
    unreadable[2].backups.unreadable = true
    expect(view(unreadable)).toEqual([[ON], [["era", ["No backups yet."]], ["forever", ["No backups yet."]],
      ["retail", ["The backups folder can't be read, so its backups weren't listed."]]]])

    // No colon and no free space anywhere but low space's.
    const said = cases.flatMap(([, targets, filter]) => {
      const v = M.backupView(null, filter, NOW, targets)
      return v.header.concat(v.sections.flatMap((s) => s.lines))
    })
    expect(said.filter((text) => text.includes(":"))).toEqual([])
    expect(said.filter((text) => /free/.test(text) && !text.startsWith("Automatic backups are paused"))).toEqual([])
  })

  // omad-8c50i.40: a client never started has no WTF/, so nothing to back up: its card
  // offers no Back up and says why, and `b` runs nothing there. A binary before
  // `backups.wtf` keeps every Back up.
  test("a client never started offers no Back up, and b says there is nothing to back up yet", () => {
    // The binary's own status says it; an envelope before the field reads "".
    const status = fixture("status-updates")
    expect(M.reduceStatus(status, NOW).targets.map((t) => t.backups.wtf)).toEqual(["present", "present"])
    const older = JSON.parse(JSON.stringify(status))
    for (const t of older.data.targets) delete t.backups.wtf
    older.data.targets[0].backups.wtf = "something newer"
    expect(M.reduceStatus(older, NOW).targets.map((t) => t.backups.wtf)).toEqual(["", ""])

    const on = { mode: "daily", capability: "supported", last: null }
    const client = (id, displayName, count, wtf, more) => Object.assign({ id, displayName, issues: [], undoSnapshots: null,
      backups: Object.assign({ count, stale: false, latest: null, auto: on, freeBytes: 39.2 * 10 ** 9, bytes: count ? 31875072 : null },
        wtf === undefined ? {} : { wtf }) }, more)
    const cards = (targets, filter) => M.backupView(null, filter || "", NOW, targets).sections
      .map((s) => [s.target, s.lines, s.backUp ? s.backUp.label : null])
    const mix = [client("era", "Classic Era", 0, "absent"), client("forever", "WoW: Forever", 0, "unreadable"),
      client("ptr", "Retail PTR", 0, undefined), client("retail", "Retail", 5, "present")]
    expect(cards(mix)).toEqual([
      ["era", ["Nothing to back up yet. Classic Era makes its settings the first time it starts."], null],
      // Unreadable keeps Back up: its run fails with the io error and its fix.
      ["forever", ["No backups yet."], "Back up WoW: Forever"],
      // A binary before the field: as before.
      ["ptr", ["No backups yet."], "Back up Retail PTR"],
      ["retail", ["5 backups · 31.9 MB"], "Back up Retail"]])
    // Every client never started: the header's "No backups yet." stands, each card says why.
    const fresh = [client("era", "Classic Era", 0, "absent"), client("retail", "Retail", 0, "absent")]
    expect(M.backupView(null, "", NOW, fresh).header).toEqual([ON, "No backups yet."])
    expect(cards(fresh).map((c) => c[2])).toEqual([null, null])
    // Backups kept from before its settings folder went: counted, and no Back up.
    expect(cards([client("retail", "Retail", 2, "absent")])).toEqual([["retail",
      ["2 backups · 31.9 MB", "Nothing to back up now. Retail makes its settings again when it starts."], null]])

    // `b`: under a client never started, nothing runs and it says why.
    expect(M.backupNothing("era", mix)).toBe("Nothing to back up yet. Classic Era makes its settings the first time it starts.")
    expect(M.backupNothing("retail", [client("retail", "Retail", 2, "absent")]))
      .toBe("Nothing to back up now. Retail makes its settings again when it starts.")
    for (const id of ["forever", "ptr", "retail", "nosuch"]) expect([id, M.backupNothing(id, mix)]).toEqual([id, ""])
    // Under every client: `backup create` backs up the ones that have a WTF/, so it runs
    // when one has; with none, nothing runs.
    expect(M.backupNothing("", mix)).toBe("")
    expect(M.backupNothing("", fresh)).toBe("No client has settings to back up yet.")
    // A missing client counts for neither.
    const gone = fresh.concat([client("wotlk", "Wrath", 2, "present", { missing: true })])
    expect(M.backupNothing("", gone)).toBe("No client has settings to back up yet.")
    expect(M.backupNothing("", [])).toBe("")
    expect(M.backupNothing("", null)).toBe("")
    // No colon anywhere it speaks.
    const said = cards(mix).flatMap((c) => c[1]).concat([M.backupNothing("era", mix), M.backupNothing("", fresh)])
    expect(said.filter((text) => text.includes(":"))).toEqual([])
  })

  // omad-ohnbz: Retail's backups folder can't be listed (a link to a drive that isn't
  // mounted). `backup list` and `status` still answer; the card says the folder can't be
  // read, never "No backups of Retail yet.", whichever of the two it was built from.
  test("a client whose backups folder can't be listed is never one without backups", () => {
    const env = fixture("backups-unreadable")
    expect([env.ok, env.partial, env.exit_code]).toEqual([true, true, 0])
    const listed = M.reduceBackups(env)
    expect(listed.targets.map((t) => [t.id, t.unreadable, t.total, t.backups.length])).toEqual([["retail", true, 0, 0]])
    const status = M.reduceStatus(fixture("status-backups-unreadable"), NOW)
    expect(status.targets.map((t) => [t.id, t.backups.unreadable])).toEqual([["retail", true]])
    const line = "The backups folder can't be read, so its backups weren't listed."
    for (const sections of [M.backupSections(listed, "", NOW, status.targets), M.backupSections(null, "", NOW, status.targets)]) {
      expect(sections.map((s) => [s.target, s.rows.length])).toEqual([["retail", 0]])
      expect(sections[0].lines).toContain(line)
      expect(sections[0].lines.some((l) => l.startsWith("No backups"))).toBe(false)
    }
    // A listed client is not unreadable, and an envelope from before the fields reads as
    // one that was listed.
    expect(LISTED().targets.every((t) => t.unreadable === false)).toBe(true)
    const older = JSON.parse(JSON.stringify(fixture("status-backups-unreadable")))
    for (const t of older.data.targets) delete t.backups.unreadable
    expect(M.reduceStatus(older, NOW).targets.map((t) => t.backups.unreadable)).toEqual([false])
    const olderList = JSON.parse(JSON.stringify(env))
    for (const t of olderList.data.targets) delete t.error
    expect(M.reduceBackups(olderList).targets.map((t) => t.unreadable)).toEqual([false])
  })

  // bmcx.4: the full read's undo data, from the binary after a change; `--cached` has none.
  test("a client's undo data comes from the full status read only", () => {
    const full = M.reduceStatus(fixture("status-full"), NOW).targets
    const changed = full.filter((t) => t.undoSnapshots && t.undoSnapshots.count > 0)
    expect(changed.length).toBeGreaterThan(0)
    expect(typeof changed[0].undoSnapshots.bytes).toBe("number")
    const line = M.backupSections(null, changed[0].id, NOW, full)[0].lines.find((l) => l.startsWith("Undo data for "))
    expect(line).toMatch(/^Undo data for \d+ changes? · [\d.]+ (B|kB|MB)$/)
    expect(M.reduceStatus(fixture("status-after-update"), NOW).targets.every((t) => t.undoSnapshots === null)).toBe(true)
  })

  test("automatic backups, kinds and proofs in words", () => {
    // Sentences, never "Label: value" (omad-8c50i.12), and the free space only where low
    // space is the reason.
    const auto = (mode, capability, result) => ({ mode, capability, last: result ? { at: "", result } : null })
    const cases = [
      [auto("off", "supported"), "off", "Automatic backups are off."],
      [auto("daily", "supported", "created"), "on", "Automatic backups are on."],
      [auto("daily", "unsupported", "no_reflink"), "no_reflink", NO_REFLINK],
      [auto("daily", "unsupported"), "no_reflink", NO_REFLINK],
      [auto("daily", "supported", "space_low"), "space_low", "Automatic backups are paused because only 1.2 GB is free."],
      [auto("daily", "supported", "failed"), "failed", "The last automatic backup failed."],
      // daily-copy copies where clones are not possible: it works there.
      [auto("daily-copy", "unsupported", "created"), "on", "Automatic backups are on."]
    ]
    expect(cases.map(([a]) => [a, M.autoState(a), M.autoSentence(a, 1.2 * 10 ** 9)])).toEqual(cases)
    // Low space with the free space unknown says so without a number.
    expect(M.autoSentence(auto("daily", "supported", "space_low"), null)).toBe("Automatic backups are paused because the drive is low on space.")
    expect([M.autoState(null), M.autoSentence(null)]).toEqual(["", ""])
    // Design doc §6.3.
    const b = (kind, trigger) => ({ kind, trigger: trigger || null })
    expect([b("manual"), b("auto", "pre_change"), b("auto", "post_session"), b("before_restore"), b("imported"), b("recovered")]
      .map((x) => M.backupKindText(x, false))).toEqual(["made by you", "automatic, before a change", "automatic, after play", "before a restore",
      "imported", "rescued from an interrupted restore"])
    expect(M.backupKindText(b("auto", "post_session"), true)).toBe("after play")
    expect(["capture", "import", "later"].map((baseline) => M.backupProof({ integrity: "verified", baseline })))
      .toEqual(["checked when made", "checked when imported", "checked since"])
    expect([M.backupProof({ integrity: "metadata_only" }), M.backupProof({ integrity: "damaged" })]).toEqual(["", ""])
  })

  test("b backs up the filtered client or all; x names a backup by date; restores wait for the game to close", () => {
    expect(M.backupRequest("")).toEqual({ template: "backup_all", slots: {}, label: "Back up all" })
    expect(M.backupRequest("retail").template).toBe("backup_target")
    const row = { target: "retail", id: "01M72RX8V7R4DP5SRHM7DVXRF2", at: "2026-11-10 13:03" }
    expect(M.pruneRequest(row, [{ id: "retail", displayName: "Retail" }])).toEqual({ template: "prune_backup",
      slots: { target: "retail", backup: row.id }, label: "Delete Retail's backup from 2026-11-10 13:03" })
    const running = M.reduceStatus(fixture("status-running"), NOW).targets
    expect(M.restoreBlocked(running, "retail")).toBe("Quit Retail first.")
    expect(M.restoreBlocked([{ id: "era", displayName: "Classic Era", running: false, runningUnknown: true }], "era"))
      .toBe("Quit Classic Era first: omaddons can't tell if it's running.")
    expect(M.restoreBlocked([{ id: "era", running: false, runningUnknown: false }], "era")).toBe("")
  })

  // omad-8c50i.62: whose settings each backup holds is its `settings` (omad-8c50i.61), never
  // `addons` (what omaddons managed when it was captured).
  const T = [{ id: "retail", displayName: "Retail", running: false, runningUnknown: false }]
  const RUNNING = [{ id: "retail", displayName: "Retail", running: true, runningUnknown: false }]
  const WHOLE = ["All of Retail's settings", "Your game options, keybindings, macros, chat and every addon's settings", true]
  const FOLDER_NOTE = "A folder omaddons doesn't manage"
  const UNREAD = "Couldn't read which addons' settings it holds."
  const NONE_NOTE = "None of them are in this backup."
  const CLEAR_NOTE = "Back to the addon's defaults. Undo brings them back."
  // `settings` entries as the CLI sends them, and `addons` as the fixture's backup recorded them.
  const WA = (v) => ({ addon: "WeakAuras", folders: ["WeakAuras"], folders_from: "backup", captured_version: v === undefined ? "5.19.2" : v })
  const FOO = { addon: "Foo", folders: ["Foo"], folders_from: "folder", captured_version: null }
  const RECORDED = [{ name: "!BugGrabber", folders: ["!BugGrabber"], version: "v12.1.3" },
    { name: "WeakAuras", folders: ["WeakAuras", "WeakAurasOptions"], version: "5.19.2" }]
  const IDS = { newer: "01RET00000000000000000000C", older: "01RET00000000000000000000B", oldest: "01RET00000000000000000000A" }
  const AT = { newer: "2099-12-31T22:00:00Z", older: "2099-12-30T00:00:00Z", oldest: "2099-12-29T00:00:00Z" }
  const line = (name) => M.whenText(AT[name], NOW) + " · made by you"
  const from = (name) => "From: " + line(name)
  // A backup per `{name, settings, addons, restorable}` over `env`'s first, newest first;
  // a row without `settings` leaves the field out (a binary older than it).
  const backupsOf = (env, rows) => {
    const base = env.data.targets[0].backups[0]
    env.data.targets[0].backups = rows.map((b) => {
      const out = Object.assign({}, base, { id: IDS[b.name], captured_at: AT[b.name], kind: "manual", trigger: null,
        restorable: b.restorable !== false, addons: b.addons || RECORDED })
      if ("settings" in b) out.settings = b.settings
      else delete out.settings
      return out
    })
    return M.reduceBackups(env)
  }
  // Retail's `-v` read answered with `rows`; Backups' own list of the backups `names`.
  const read = (rows) => ({ selection: { target: "retail" }, data: backupsOf(JSON.parse(JSON.stringify(fixture("backups-detail"))), rows) })
  const listedOf = (names) => backupsOf(JSON.parse(JSON.stringify(fixture("backups"))), names.map((name) => ({ name })))
  const PENDING = { selection: { target: "retail" }, data: null }
  const FAILED = { selection: { target: "retail" }, data: null, failed: "x" }
  const listsWith = (addons) => ({ targets: [{ id: "retail", addons }] })

  test.each([
    ["present", [FOO, WA()], [{ addon: "Foo", folders: ["Foo"], foldersFrom: "folder", capturedVersion: null },
      { addon: "WeakAuras", folders: ["WeakAuras"], foldersFrom: "backup", capturedVersion: "5.19.2" }]],
    ["empty", [], []],
    ["null", null, null],
    ["absent", undefined, undefined],
    ["entries that are not ones dropped", [null, 3, { addon: "" }, WA()], [{ addon: "WeakAuras", folders: ["WeakAuras"],
      foldersFrom: "backup", capturedVersion: "5.19.2" }]],
  ])("reduceBackups keeps a backup's settings: %s", (_, settings, want) => {
    const env = JSON.parse(JSON.stringify(fixture("backups-detail")))
    if (settings === undefined) delete env.data.targets[0].backups[0].settings
    else env.data.targets[0].backups[0].settings = settings
    const b = M.reduceBackups(env).targets[0].backups[0]
    expect(b.settings).toEqual(want)
    expect("settings" in b).toBe(true)
  })

  test("the real -v read: settings hold WeakAuras and Foo's folder; addons record !BugGrabber too", () => {
    const b = DETAIL().targets[0].backups[0]
    expect(b.settings).toEqual([{ addon: "Foo", folders: ["Foo"], foldersFrom: "folder", capturedVersion: null },
      { addon: "WeakAuras", folders: ["WeakAuras"], foldersFrom: "backup", capturedVersion: "5.19.2" }])
    expect(b.addons.map((a) => a.name)).toEqual(["!BugGrabber", "WeakAuras"])
    // The game-only backup of the chooser's scene (finding 12): none, and one file.
    const only = M.reduceBackups(fixture("backup-game-only-detail")).targets[0]
    expect([only.id, only.backups[0].settings, only.backups[0].files]).toEqual(["era", [], 1])
  })

  test.each([
    ["managed_by_name", { settings: [WA()] }, { name: "WeakAuras" }, "WeakAuras"],
    ["managed_name_case", { settings: [WA()] }, { name: "weakauras" }, "WeakAuras"],
    ["managed_not_a_folder_entry", { settings: [FOO] }, { name: "Foo" }, null],
    ["folder_entry", { settings: [FOO] }, { name: "Foo", folder: true }, "Foo"],
    ["folder_under_a_recorded_addon", { settings: [Object.assign(WA(), { folders: ["WeakAuras", "WeakAurasOptions"] })] },
      { name: "WeakAurasOptions", folder: true }, "WeakAuras"],
    ["folder_case", { settings: [FOO] }, { name: "FOO", folder: true }, "Foo"],
    ["non_ascii_case_differs", { settings: [Object.assign(WA(), { addon: "Écran" })] }, { name: "écran" }, null],
    ["not_held", { settings: [WA()] }, { name: "Bar" }, null],
    ["settings_null", { settings: null }, { name: "WeakAuras" }, null],
    ["settings_absent", {}, { name: "WeakAuras" }, "WeakAuras"],
    ["settings_absent_not_recorded", { addons: [] }, { name: "WeakAuras" }, null],
  ])("heldBy: %s", (_, row, who, want) => {
    const b = backupsOf(JSON.parse(JSON.stringify(fixture("backups-detail"))), [Object.assign({ name: "newer" }, row)]).targets[0].backups[0]
    const held = M.heldBy(b, who)
    expect(held ? held.addon : null).toBe(want)
    // From a binary older than `settings`, the recorded addon's version only.
    if (row.settings === undefined && held) expect([held.foldersFrom, held.capturedVersion]).toEqual(["backup", "5.19.2"])
  })

  test("one restore request by name or by folder, its name one argv element", () => {
    const opts = { binary: "/opt/omaddons", label: "Test", preview: true }
    expect(M.restoreRequest("retail", IDS.newer, "WeakAuras", T)).toEqual({ template: "restore_addon",
      slots: { target: "retail", addon: "WeakAuras", backup: IDS.newer }, label: "Restore WeakAuras' settings" })
    expect(M.restoreRequest("retail", IDS.newer, "Details", T, true)).toEqual({ template: "restore_addon",
      slots: { target: "retail", addon: "folder:Details", backup: IDS.newer }, label: "Restore Details' settings" })
    expect(M.restoreRequest("retail", IDS.newer, "", T).label).toBe("Restore all of Retail's settings")
    for (const [name, folder, element] of [["WeakAuras", false, "--addon=WeakAuras"], ["Details", true, "--addon=folder:Details"]]) {
      const r = M.restoreRequest("retail", IDS.newer, name, T, folder)
      const argv = M.buildArgv(r.template, r.slots, opts).argv
      expect(argv.filter((a) => a.startsWith("--addon"))).toEqual([element])
    }
  })

  // The page and the chooser read the same list (settingsHeld).
  test.each([
    ["ready", read([{ name: "newer", settings: [FOO, WA()] }]), "ready", "", [
      { index: 0, name: "Foo", version: "", folder: true, note: FOLDER_NOTE, text: "Foo" },
      { index: 1, name: "WeakAuras", version: "5.19.2", folder: false, note: "", text: "WeakAuras 5.19.2" }]],
    ["game_only", read([{ name: "newer", settings: [] }]), "none", "It holds the game's own settings and no addon's.", []],
    ["settings_null", read([{ name: "newer", settings: null }]), "failed", UNREAD, []],
    ["reading", null, "reading", "Reading which addons' settings it holds…", []],
    ["reading_pending", PENDING, "reading", "Reading which addons' settings it holds…", []],
    ["reading_another_clients", { selection: { target: "era" }, data: read([{ name: "newer", settings: [] }]).data }, "reading",
      "Reading which addons' settings it holds…", []],
    ["failed", FAILED, "failed", UNREAD, []],
    ["not_in_the_read", read([{ name: "older", settings: [WA()] }]), "failed", UNREAD, []],
    ["old_binary_addons", read([{ name: "newer" }]), "ready", "", [
      { index: 0, name: "!BugGrabber", version: "v12.1.3", folder: false, note: "", text: "!BugGrabber v12.1.3" },
      { index: 1, name: "WeakAuras", version: "5.19.2", folder: false, note: "", text: "WeakAuras 5.19.2" }]],
  ])("a backup's page lists its settings: %s", (_, detail, state, text, addons) => {
    const page = M.backupPage(listedOf(["newer"]), detail, "retail", IDS.newer, T, NOW)
    expect([page.addonsState, page.addonsText, page.addons]).toEqual([state, text, addons])
    expect(M.backupAddons(detail, "retail", IDS.newer).state).toBe(state)
  })

  // 1n2p.29: when, how big, what it proves, from the real list and its `-v` read.
  test("a backup's page: when, size, proof; its own settings, never an addon it only recorded; gone", () => {
    const listed = LISTED()
    const b = listed.targets[0].backups[0]
    const at = Date.parse(b.capturedAt) + 30 * 60000
    const reading = M.backupPage(listed, null, "retail", b.id, T, at)
    expect([reading.header, reading.reason, reading.addonsState, reading.blocked]).toEqual(["Retail · 30 min ago · made by you",
      "“Fixture (bar widget)”", "reading", ""])
    expect(reading.facts).toMatch(/^\d{4}-\d\d-\d\d \d\d:\d\d · 5 files · 1\.2 kB$/)
    const detail = { selection: { target: "retail" }, data: DETAIL() }
    const page = M.backupPage(listed, detail, "retail", b.id, T, at)
    expect(page.addons.map((a) => [a.text, a.note])).toEqual([["Foo", FOLDER_NOTE], ["WeakAuras 5.19.2", ""]])
    expect(M.backupPage(listed, detail, "retail", b.id, RUNNING, at).blocked).toBe("Quit Retail first.")
    expect(M.backupPage(listed, detail, "retail", "01GONE", T, at)).toBe(null)
  })

  // What the chooser shows: its title, `from` and note lines, each choice's text, note and
  // whether it is on, where the cursor starts, what it says with no choice, and the run
  // it takes by itself; `runs` each choice's restore as [template, addon slot, backup].
  const shown = (c) => ({ title: c.title, from: c.from, note: c.note, blocked: c.blocked,
    choices: c.choices.map((x) => [x.text, x.note, x.enabled]), start: c.start, empty: c.empty, direct: c.direct,
    runs: c.choices.map((x) => x.run ? [x.run.template, x.run.slots.addon || "", x.run.slots.backup] : null) })
  const pick = (o, keys) => Object.fromEntries(keys.map((k) => [k, o[k]]))
  const WHOLE_RUN = (name) => ({ template: "restore", slots: { target: "retail", backup: IDS[name] }, label: "Restore all of Retail's settings" })
  const fromBackup = (detail, more) => Object.assign({ origin: "backup", backup: IDS.newer, detail }, more)
  const fromAddon = (detail, more) => Object.assign({ origin: "addon", addon: "WeakAuras", detail }, more)

  test.each([
    // From a backup: nothing until its client's -v read answers.
    ["backup_reading", fromBackup(PENDING, { backups: listedOf(["newer"]) }),
      { title: "Restore on Retail", from: "", choices: [], empty: "Reading backups…", direct: null }],
    ["backup_not_asked", fromBackup(null), { choices: [], empty: "Reading backups…", direct: null }],
    // Finding 12: the game's own settings only: all of them, straight to the plan sheet.
    ["backup_game_only", fromBackup(read([{ name: "newer", settings: [] }])),
      { from: from("newer"), note: "", choices: [WHOLE], direct: WHOLE_RUN("newer") }],
    ["backup_game_only_blocked", fromBackup(read([{ name: "newer", settings: [] }]), { statusTargets: RUNNING }),
      { blocked: "Quit Retail first.", choices: [[WHOLE[0], WHOLE[1], false]], direct: null }],
    ["navigated_never_direct", fromBackup(read([{ name: "newer", settings: [] }]), { navigated: true }), { choices: [WHOLE], direct: null }],
    // One held: named in the first step, previewed at once.
    ["backup_one_entry", fromBackup(read([{ name: "newer", settings: [WA()] }])),
      { choices: [["WeakAuras' settings (written by 5.19.2)", "", true], WHOLE], start: 0, direct: null,
        runs: [["restore_addon", "WeakAuras", IDS.newer], ["restore", "", IDS.newer]] }],
    ["backup_one_folder", fromBackup(read([{ name: "newer", settings: [FOO] }])),
      { choices: [["Foo's settings", FOLDER_NOTE, true], WHOLE], runs: [["restore_addon", "folder:Foo", IDS.newer], ["restore", "", IDS.newer]] }],
    ["backup_some", fromBackup(read([{ name: "newer", settings: [FOO, WA()] }])),
      { title: "Restore on Retail", choices: [["One addon's settings", "", true], WHOLE], start: 0, direct: null }],
    // Its own list, a folder said so; never !BugGrabber, which it only recorded (finding 16).
    ["backup_some_addon_step", fromBackup(read([{ name: "newer", settings: [FOO, WA()] }]), { step: "addon", navigated: true }),
      { title: "Whose settings, on Retail?", from: from("newer"), choices: [["Foo", FOLDER_NOTE, true], ["WeakAuras 5.19.2", "", true]],
        runs: [["restore_addon", "folder:Foo", IDS.newer], ["restore_addon", "WeakAuras", IDS.newer]] }],
    ["backup_recorded_without_files", fromBackup(read([{ name: "newer", settings: [WA()] }])),
      { choices: [["WeakAuras' settings (written by 5.19.2)", "", true], WHOLE] }],
    ["backup_managed_now_not_held", fromBackup(read([{ name: "newer", settings: [FOO, WA()] }]),
      { step: "addon", lists: listsWith([{ name: "Bar" }, { name: "WeakAuras" }]) }),
      { choices: [["Foo", FOLDER_NOTE, true], ["WeakAuras 5.19.2", "", true]] }],
    // Whose settings it holds is unknown: all of them, and why only they are offered.
    ["backup_read_failed", fromBackup(FAILED, { backups: listedOf(["newer"]) }),
      { from: from("newer"), note: UNREAD, choices: [WHOLE], direct: null }],
    ["backup_read_failed_unlisted", fromBackup(FAILED), { choices: [], empty: "Couldn't read Retail's backups.", direct: null }],
    ["backup_settings_null", fromBackup(read([{ name: "newer", settings: null }])), { note: UNREAD, choices: [WHOLE], direct: null }],
    ["backup_not_in_the_read", fromBackup(read([{ name: "older", settings: [] }]), { backups: listedOf(["newer", "older"]) }),
      { from: from("newer"), note: UNREAD, choices: [WHOLE], direct: null }],
    ["backup_unrestorable", fromBackup(read([{ name: "newer", settings: [WA()], restorable: false }])),
      { choices: [], empty: "This backup can't be restored." }],
    // A binary older than `settings` (rc.4): its `addons`, never the addons managed now.
    ["backup_old_binary", fromBackup(read([{ name: "newer" }])), { choices: [["One addon's settings", "", true], WHOLE], direct: null }],
    ["backup_old_binary_addon_step", fromBackup(read([{ name: "newer" }]), { step: "addon", lists: listsWith([{ name: "Bar" }]) }),
      { choices: [["!BugGrabber v12.1.3", "", true], ["WeakAuras 5.19.2", "", true]] }],
    ["backup_old_binary_none", fromBackup(read([{ name: "newer", addons: [] }]), { step: "addon", lists: listsWith([{ name: "Bar" }]) }),
      { choices: [], empty: "No addon's settings to choose." }],
    // From an addon: nothing until the -v read answers, which says which backup holds it.
    ["addon_reading", fromAddon(PENDING, { backups: listedOf(["newer"]) }),
      { title: "Restore WeakAuras' settings on Retail", choices: [], empty: "Reading backups…" }],
    ["addon_read_failed", fromAddon(FAILED, { backups: listedOf(["newer"]) }), { choices: [], empty: "Couldn't read Retail's backups." }],
    ["addon_none_restorable", fromAddon(read([{ name: "newer", settings: [WA()], restorable: false }])),
      { choices: [], empty: "No backup of Retail can be restored." }],
    // One backup: said, not offered.
    ["addon_one_backup", fromAddon(read([{ name: "newer", settings: [WA()] }])),
      { from: from("newer"), choices: [["WeakAuras' settings (written by 5.19.2)", "", true], WHOLE], start: 0, direct: null }],
    ["addon_newest_holding", fromAddon(read([{ name: "newer", settings: [FOO] }, { name: "older", settings: [WA("5.18.0")] }])),
      { from: "", choices: [[from("older"), "", true], ["WeakAuras' settings (written by 5.18.0)", "", true], WHOLE], start: 1,
        runs: [null, ["restore_addon", "WeakAuras", IDS.older], ["restore", "", IDS.older]] }],
    ["addon_newest_when_none_holds", fromAddon(read([{ name: "newer", settings: [FOO] }, { name: "older", settings: [] }])),
      { choices: [[from("newer"), "", true], ["Clear WeakAuras' settings", CLEAR_NOTE, true], WHOLE] }],
    ["addon_held_without_a_version", fromAddon(read([{ name: "newer", settings: [WA(null)] }])), { choices: [["WeakAuras' settings", "", true], WHOLE] }],
    ["addon_backup_step_marks", fromAddon(read([{ name: "newer", settings: [WA()] }, { name: "older", settings: [WA(null)] },
      { name: "oldest", settings: [FOO] }]), { step: "backup", navigated: true }),
      { title: "Restore WeakAuras' settings from which backup?", start: 0, choices: [[line("newer") + " · WeakAuras 5.19.2", "", true],
        [line("older") + " · WeakAuras' settings", "", true], [line("oldest") + " · none of WeakAuras' settings", "", true]] }],
    ["addon_backup_step_on_the_chosen", fromAddon(read([{ name: "newer", settings: [WA()] }, { name: "older", settings: [WA(null)] },
      { name: "oldest", settings: [FOO] }]), { step: "backup", backup: IDS.oldest, navigated: true }), { start: 2 }],
    ["addon_backup_step_unknown_says_nothing", fromAddon(read([{ name: "newer", settings: null }, { name: "older" }]), { step: "backup" }),
      { choices: [[line("newer"), "", true], [line("older") + " · WeakAuras 5.19.2", "", true]] }],
    // A backup without its settings: Clear where the client has some, or nobody said.
    ["addon_clear", fromAddon(read([{ name: "newer", settings: [WA()] }, { name: "older", settings: [FOO] }]),
      { backup: IDS.older, navigated: true, lists: listsWith([{ name: "WeakAuras", settingsSaved: true }]) }),
      { choices: [[from("older"), "", true], ["Clear WeakAuras' settings", CLEAR_NOTE, true], WHOLE], start: 1,
        runs: [null, ["restore_addon", "WeakAuras", IDS.older], ["restore", "", IDS.older]] }],
    ["addon_clear_unknown", fromAddon(read([{ name: "newer", settings: [WA()] }, { name: "older", settings: [FOO] }]),
      { backup: IDS.older, lists: listsWith([{ name: "WeakAuras" }]) }),
      { choices: [[from("older"), "", true], ["Clear WeakAuras' settings", CLEAR_NOTE, true], WHOLE] }],
    ["addon_none", fromAddon(read([{ name: "newer", settings: [WA()] }, { name: "older", settings: [FOO] }]),
      { backup: IDS.older, lists: listsWith([{ name: "weakauras", settingsSaved: false }]) }),
      { choices: [[from("older"), "", true], ["WeakAuras' settings", NONE_NOTE, false], WHOLE], runs: [null, null, ["restore", "", IDS.older]] }],
    // All of a client's settings is never taken for one addon's (3a).
    ["addon_picked_backup_whole_only", fromAddon(read([{ name: "newer", settings: [FOO] }]),
      { navigated: true, lists: listsWith([{ name: "WeakAuras", settingsSaved: false }]) }),
      { from: from("newer"), choices: [["WeakAuras' settings", NONE_NOTE, false], WHOLE], direct: null }],
    ["addon_whole_only_never_direct", fromAddon(read([{ name: "newer", settings: [FOO] }]),
      { lists: listsWith([{ name: "WeakAuras", settingsSaved: false }]) }), { direct: null }],
    ["addon_settings_null", fromAddon(read([{ name: "newer", settings: null }])),
      { note: UNREAD, choices: [["WeakAuras' settings", "", true], WHOLE], direct: null }],
    ["addon_old_binary", fromAddon(read([{ name: "newer" }])), { choices: [["WeakAuras' settings (written by 5.19.2)", "", true], WHOLE] }],
    ["addon_old_binary_not_recorded", fromAddon(read([{ name: "newer", addons: [] }])), { choices: [["WeakAuras' settings", "", true], WHOLE] }],
    // A folder omaddons doesn't manage: restored by `folder:`, never cleared.
    ["folder_held", fromAddon(read([{ name: "newer", settings: [FOO, WA()] }]), { addon: "Foo", folder: true }),
      { title: "Restore Foo's settings on Retail", choices: [["Foo's settings", "", true], WHOLE],
        runs: [["restore_addon", "folder:Foo", IDS.newer], ["restore", "", IDS.newer]] }],
    ["folder_not_held", fromAddon(read([{ name: "newer", settings: [WA()] }]), { addon: "Foo", folder: true }),
      { choices: [["Foo's settings", NONE_NOTE, false], WHOLE] }],
    ["folder_under_a_recorded_addon", fromAddon(read([{ name: "newer", settings: [Object.assign(WA(), { folders: ["WeakAuras", "WeakAurasOptions"] })] }]),
      { addon: "WeakAurasOptions", folder: true }),
      { choices: [["WeakAurasOptions' settings (written by 5.19.2)", "", true], WHOLE], runs: [["restore_addon", "folder:WeakAurasOptions", IDS.newer],
        ["restore", "", IDS.newer]] }],
    // M3-D29: while the client runs, nothing restores; the way is still shown.
    ["blocked", fromAddon(read([{ name: "newer", settings: [WA()] }, { name: "older", settings: [WA("5.18.0")] }]), { statusTargets: RUNNING }),
      { blocked: "Quit Retail first.", choices: [[from("newer"), "", true], ["WeakAuras' settings (written by 5.19.2)", "", false],
        [WHOLE[0], WHOLE[1], false]], start: 1, direct: null }],
  ])("the chooser: %s", (_, input, want) => {
    const out = shown(M.restoreChooser(Object.assign({ target: "retail", statusTargets: T, nowMs: NOW }, input)))
    expect(pick(out, Object.keys(want))).toEqual(want)
  })

  test("the chooser over the real reads: the fixture's backup, and the game-only one straight to its sheet", () => {
    const detail = { selection: { target: "retail" }, data: DETAIL() }
    const b = detail.data.targets[0].backups[0]
    const at = Date.parse(b.capturedAt) + 30 * 60000
    const scope = M.restoreChooser({ origin: "backup", target: "retail", backup: b.id, detail, statusTargets: T, nowMs: at })
    expect(scope.choices.map((c) => c.key)).toEqual(["one", "whole"])
    const step = M.restoreChooser({ origin: "backup", step: "addon", target: "retail", backup: b.id, detail, statusTargets: T, nowMs: at })
    expect(step.choices.map((c) => [c.text, c.note, c.run.slots.addon])).toEqual([["Foo", FOLDER_NOTE, "folder:Foo"],
      ["WeakAuras 5.19.2", "", "WeakAuras"]])
    const addon = M.restoreChooser({ origin: "addon", target: "retail", addon: "WeakAuras", detail, statusTargets: T, nowMs: at })
    expect([addon.from, addon.choices.map((c) => c.text)]).toEqual(["From: 30 min ago · made by you",
      ["WeakAuras' settings (written by 5.19.2)", "All of Retail's settings"]])
    // !BugGrabber, recorded and never loaded: no settings to put back, and the client says
    // it has some now or nobody says, so a backup offers to clear them.
    const bug = M.restoreChooser({ origin: "addon", target: "retail", addon: "!BugGrabber", detail, statusTargets: T, nowMs: at })
    expect(bug.choices.map((c) => [c.key, c.text])).toEqual([["clear", "Clear !BugGrabber's settings"], ["whole", "All of Retail's settings"]])
    const era = { selection: { target: "era" }, data: M.reduceBackups(fixture("backup-game-only-detail")) }
    const only = era.data.targets[0].backups[0]
    const eraTargets = [{ id: "era", displayName: "Classic Era", running: false, runningUnknown: false }]
    expect(M.restoreChooser({ origin: "backup", target: "era", backup: only.id, detail: era, statusTargets: eraTargets }).direct)
      .toEqual({ template: "restore", slots: { target: "era", backup: only.id }, label: "Restore all of Classic Era's settings" })
  })

  // omad-8c50i.62: one addon's restore that puts nothing back and moves its files aside is
  // a clear, however the sheet was opened.
  test("one addon's restore from a backup without its settings reads as a clear", () => {
    const targets = [{ id: "retail", key: "", displayName: "Retail" }]
    const clears = "This backup has none of !BugGrabber's settings, so they go back to the addon's defaults. Undo brings them back."
    const dated = (text) => text.replace(/\d{4}-\d\d-\d\d \d\d:\d\d/, "…")
    const sheetOf = (env) => {
      const s = M.confirmSheet("restore_addon", env, CONTEXT, targets)
      return [dated(s.title), s.confirmLabel, dated(s.lead), s.items.map((i) => i.detail),
        s.effects.filter((e) => e.kind === "clears").map((e) => e.text), s.details.map((e) => e.text)]
    }
    const note = "Settings written by WeakAuras 5.19.2; installed now: 5.20.0."
    const files = ["2 files replaced, 0 back, 0 added since (moved aside)", "0 files replaced, 0 back, 1 added since (moved aside)"]
    expect(sheetOf(fixture("restore-addon-preview"))).toEqual(["Restore WeakAuras' settings on Retail from …?", "Restore WeakAuras' settings",
      "This puts WeakAuras' settings on Retail back from the backup of …. Undo brings today's back.", [], [], [files[0], note]])
    expect(sheetOf(fixture("restore-addon-clear-preview"))).toEqual(["Clear !BugGrabber's settings on Retail?", "Clear !BugGrabber's settings",
      "This backup has none of !BugGrabber's settings, so they go back to the addon's defaults on Retail. Undo brings them back.", [], [], [files[1]]])
    // Two addons, one clearing: both are listed, its line says so, and the sheet stays a
    // restore.
    const both = JSON.parse(JSON.stringify(fixture("restore-addon-preview")))
    both.data.addons.push(fixture("restore-addon-clear-preview").data.addons[0])
    expect(sheetOf(both)).toEqual(["Restore WeakAuras and !BugGrabber's settings on Retail from …?", "Restore WeakAuras and !BugGrabber's settings",
      "This puts WeakAuras and !BugGrabber's settings on Retail back from the backup of …. Undo brings today's back.", files, [clears], []])
    // Nothing moved aside and nothing put back is no clear (the CLI refuses that one).
    const nothing = JSON.parse(JSON.stringify(fixture("restore-addon-clear-preview")))
    nothing.data.addons[0].files.created_since = 0
    expect(sheetOf(nothing)[1]).toBe("Restore !BugGrabber's settings")
  })

  // omad-8c50i.74: where a row offers Restore its settings, from `list -v`'s settings
  // facts (omad-8c50i.73), and why `r` opens nothing elsewhere.
  test.each([
    ["present", { restorable_backups: 2, backed_up_folders: ["Foo", "WeakAuras"] }, { settings_backed_up: true, settings_saved: false },
      [2, ["Foo", "WeakAuras"], false], [true, false]],
    ["null", { restorable_backups: null, backed_up_folders: null }, { settings_backed_up: null, settings_saved: null },
      [null, null, true], [null, null]],
    ["saved_unknown_only", { restorable_backups: 1, backed_up_folders: [] }, { settings_backed_up: false, settings_saved: null },
      [1, [], true], [false, null]],
    ["absent", {}, {}, [null, null, false], [null, null]],
    ["not_their_shape", { restorable_backups: "1", backed_up_folders: "Foo" }, { settings_backed_up: 1, settings_saved: "yes" },
      [null, null, false], [null, null]],
  ])("reduceList's settings facts: %s", (_, target, addon, [count, folders, unknown], [backedUp, saved]) => {
    const env = JSON.parse(JSON.stringify(fixture("list")))
    const t = env.data.targets.find((x) => x.id === "retail")
    delete t.restorable_backups
    delete t.backed_up_folders
    t.addons.forEach((a) => {
      delete a.settings_backed_up
      delete a.settings_saved
    })
    Object.assign(t, target)
    Object.assign(t.addons[0], addon)
    const r = M.reduceList(env).targets.find((x) => x.id === "retail")
    expect([r.restorableBackups, r.backedUpFolders, r.settingsUnknown]).toEqual([count, folders, unknown])
    expect([r.addons[0].settingsBackedUp, r.addons[0].settingsSaved]).toEqual([backedUp, saved])
  })

  // A client's reduced `list` target: `count` restorable backups, `folders` backed up, and
  // WeakAuras with `backedUp` and `saved` (null: unknown, or an older binary).
  const FACTS = (count, folders, backedUp, saved) => ({ id: "retail", restorableBackups: count, backedUpFolders: folders,
    addons: [{ name: "WeakAuras", settingsBackedUp: backedUp, settingsSaved: saved }] })
  const OFFERED = [true, false, ""]
  const BY_FOLDER = [true, true, ""]
  const MANAGED = { name: "WeakAuras", managed: true, kind: "addon" }
  const FOO_FOLDER = { name: "Foo", managed: false, kind: "addon" }
  test.each([
    ["blizzard", FACTS(1, ["Foo"], true, true), { name: "Blizzard", managed: false, kind: "blizzard" },
      [false, false, "This error is from the game's own code, so there are no addon settings to restore."]],
    ["unknown", FACTS(1, ["Foo"], true, true), { name: "unknown", managed: false, kind: "unknown" },
      [false, false, "omaddons can't tell which addon this error came from."]],
    ["managed_old_binary", FACTS(null, null, null, null), MANAGED, OFFERED],
    ["managed_backed_up", FACTS(1, ["WeakAuras"], true, false), MANAGED, OFFERED],
    ["managed_no_backups", FACTS(0, [], false, true), MANAGED, [false, false, "No backup of Retail can be restored."]],
    ["managed_nothing_anywhere", FACTS(1, [], false, false), MANAGED, [false, false, "WeakAuras has no saved settings yet."]],
    ["managed_saved_only", FACTS(1, [], false, true), MANAGED, OFFERED],
    ["managed_saved_unknown", FACTS(1, [], false, null), MANAGED, OFFERED],
    ["managed_backups_unknown", FACTS(null, null, null, false), MANAGED, OFFERED],
    ["managed_not_listed", FACTS(1, [], false, false), { name: "Plater", managed: true, kind: "addon" }, OFFERED],
    ["managed_name_case", FACTS(1, [], false, false), { name: "weakauras", managed: true, kind: "addon" },
      [false, false, "weakauras has no saved settings yet."]],
    ["managed_library", FACTS(1, [], false, false), { name: "WeakAuras", managed: true, kind: "library" },
      [false, false, "WeakAuras has no saved settings yet."]],
    ["no_list_read", null, MANAGED, OFFERED],
    ["folder_old_binary", FACTS(null, null, null, null), FOO_FOLDER, OFFERED],
    ["folder_unknown", FACTS(null, null, false, false), FOO_FOLDER, OFFERED],
    ["folder_held", FACTS(1, ["Foo", "WeakAuras"], true, true), FOO_FOLDER, BY_FOLDER],
    ["folder_held_case", FACTS(1, ["foo"], false, false), FOO_FOLDER, BY_FOLDER],
    ["folder_not_held", FACTS(1, ["WeakAuras"], true, true), { name: "Bar", managed: false, kind: "addon" },
      [false, false, "No backup has Bar's settings."]],
    ["folder_no_backups", FACTS(0, [], false, false), FOO_FOLDER, [false, false, "No backup has Foo's settings."]],
  ])("restoreOffer: %s", (_, listed, who, [offered, folder, why]) => {
    expect(M.restoreOffer(listed, who, "Retail")).toEqual({ offered: offered, folder: folder, why: why })
  })

  test("the rows offer Restore its settings where a backup holds the settings or there are some to clear", () => {
    const lists = M.reduceList(fixture("list-restore"))
    const retail = lists.targets.find((t) => t.id === "retail")
    const names = (row) => row.actions.map((a) => a.name)
    // The real `list -v`: WeakAuras backed up and saved, !BugGrabber neither.
    const rows = M.installedRows(lists, "")
    expect(rows.map((r) => [r.name, names(r), r.restore.why])).toEqual([
      ["!BugGrabber", ["pin", "remove"], "!BugGrabber has no saved settings yet."],
      ["WeakAuras", ["pin", "restore", "remove"], ""]])
    // installedRow with each fact.
    const wa = retail.addons.find((a) => a.name === "WeakAuras")
    const row = (count, backedUp, saved) => {
      const a = { ...wa, settingsBackedUp: backedUp, settingsSaved: saved }
      return M.installedRow({ ...retail, restorableBackups: count, addons: [a] }, a, "Retail")
    }
    expect([row(1, true, false), row(1, false, true), row(1, false, false), row(0, false, true), row(null, null, null)]
      .map((r) => names(r).includes("restore"))).toEqual([true, true, false, false, true])
    // The addon page's client line, as its Addons row; the line keeps the row's offer for `r`.
    const status = M.reduceStatus(fixture("restore-status"), NOW).targets
    const line = (name) => M.addonPage({ name: name, lists: lists, statusTargets: status, nowMs: NOW }).clients.find((c) => c.installed)
    expect([names(line("WeakAuras")), names(line("!BugGrabber")), line("!BugGrabber").row.restore.offered])
      .toEqual([["pin", "restore", "remove", "versions"], ["pin", "remove", "versions"], false])
  })

  test("an Errors row offers it by what the error is attributed to", () => {
    const lists = M.reduceList(fixture("list-restore"))
    const status = M.reduceStatus(fixture("restore-status"), NOW).targets
    const errors = M.reduceErrors(fixture("errors-restore"))
    const offers = (read) => M.errorRows(M.errorSections(errors, status, "", NOW, read))
      .map((r) => [r.addon, r.actions.some((a) => a.name === "restore"), r.restore.folder, r.restore.why])
      .sort((a, b) => (a[0] < b[0] ? -1 : 1))
    // WeakAuras is managed and backed up; Foo is a folder the backup holds, restored by
    // folder; no backup holds Bar; Blizzard is the game's own code.
    expect(offers(lists)).toEqual([
      ["Bar", false, false, "No backup has Bar's settings."],
      ["Blizzard", false, false, "This error is from the game's own code, so there are no addon settings to restore."],
      ["Foo", true, true, ""],
      ["WeakAuras", true, false, ""]])
    // No `list` read (or an rc.4 one): every addon's row offers it, as rc.4 did; the
    // game's own code still has nothing to restore.
    expect(offers(null).map((o) => o.slice(0, 2))).toEqual([["Bar", true], ["Blizzard", false], ["Foo", true], ["WeakAuras", true]])
  })

  test("the dry runs read as plan sheets, the version note included", () => {
    const targets = [{ id: "retail", key: "", displayName: "Retail" }]
    const addon = M.confirmSheet("restore_addon", fixture("restore-addon-preview"), CONTEXT, targets)
    expect(addon.title).toMatch(/^Restore WeakAuras' settings on Retail from \d{4}-\d\d-\d\d \d\d:\d\d\?$/)
    expect(addon.confirmLabel).toBe("Restore WeakAuras' settings")
    // One addon is in the title and the lead, and its files under Details (omad-8c50i.88).
    expect(addon.lead).toMatch(/^This puts WeakAuras' settings on Retail back from the backup of \d{4}-\d\d-\d\d \d\d:\d\d\. Undo brings today's back\.$/)
    const version = "Settings written by WeakAuras 5.19.2; installed now: 5.20.0."
    expect([addon.items, addon.effects.map((e) => e.text), addon.details.map((e) => e.text)]).toEqual([[], [version],
      ["2 files replaced, 0 back, 0 added since (moved aside)", version]])
    const notIn = JSON.parse(JSON.stringify(fixture("restore-addon-preview")))
    notIn.data.addons[0].new_folders = ["WeakAurasOptions"]
    expect(M.dialogText(M.confirmSheet("restore_addon", notIn))).toContain("WeakAurasOptions isn't in this backup and stays as it is.")
    const whole = M.confirmSheet("restore", fixture("restore-preview"), CONTEXT, targets)
    expect(whole.title).toMatch(/^Restore all of Retail's settings from \d{4}-\d\d-\d\d \d\d:\d\d\?$/)
    expect(whole.lead).toMatch(/^This puts all of Retail's settings back from the backup of \d{4}-\d\d-\d\d \d\d:\d\d\. Undo brings today's back\.$/)
    expect([whole.items, whole.details[0].text]).toEqual([[], "5 files back, 2 differ now, 0 added since (moved aside)"])
    // What else a whole restore changes is urgent, so it comes first. The preview says
    // itself whether the run keeps a backup first: the fixture's home cannot clone files,
    // so the binary's dry run warns it would keep none, and the sheet never promises one.
    expect(fixture("restore-preview").warnings.map((w) => w.code)).toEqual(["before_restore_skipped"])
    // No restore runs while its client does, so the binary reports nothing to reload or
    // restart and the sheet ends at what it keeps (omad-8c50i.57).
    expect(fixture("restore-preview").data.reload_required).toBe("none")
    // The same list the Backups view's header names (omad-8c50i.40).
    const scope = ["restore_scope", "urgent", "Also restores your game options, keybindings, macros, chat and every other addon's settings."]
    const notKept = ["note", "normal", "Today's settings won't be backed up first (this drive can't share files); undo still brings them back."]
    const keptFirst = ["kept_backup", "normal", "Your current settings are kept as a backup first."]
    // Each case is the binary's preview with what one filesystem or backup changes in it:
    // where the filesystem clones the preview carries no warning and a backup is kept,
    // and a backup that holds hashes is checked against them. What costs the player nothing
    // shows under Details alone (omad-8c50i.88).
    const files = ["note", "normal", "5 files back, 2 differ now, 0 added since (moved aside)"]
    const sheets = [
      { name: "not kept", warnings: null, integrity: null, effects: [scope, notKept], details: [files, scope, notKept] },
      { name: "kept", warnings: [], integrity: null, effects: [scope], details: [files, scope, keptFirst] },
      { name: "kept, verified", warnings: [], integrity: "verified", effects: [scope],
        details: [files, scope, keptFirst, ["verified", "normal", "Checked against the backup's checksums."]] },
    ]
    const read = (lines) => lines.map((e) => [e.kind, e.severity, e.text])
    for (const c of sheets) {
      const preview = JSON.parse(JSON.stringify(fixture("restore-preview")))
      if (c.warnings) preview.warnings = c.warnings
      if (c.integrity) preview.data.backup.integrity = c.integrity
      const sheet = M.confirmSheet("restore", preview, CONTEXT, targets)
      expect([c.name, read(sheet.effects), read(sheet.details)]).toEqual([c.name, c.effects, c.details])
      expect([c.name, M.dialogText(sheet).includes("restart")]).toEqual([c.name, false])
    }
    expect(whole.effects.map((e) => e.text)).toEqual([scope[2], notKept[2]])
    // The warning's code decides the line, never its text.
    expect(M.dialogText(whole)).not.toContain("undo snapshot")
    const prune = M.confirmSheet("prune_backup", fixture("prune-preview"), CONTEXT, targets)
    expect([prune.title, prune.confirmLabel, prune.lead, prune.items, prune.details]).toEqual(["Delete a backup on Retail?", "Delete",
      "This deletes a backup on Retail (made by you, 1.2 kB), and can't be undone.", [], []])
    // Several are listed, and one in use, which it keeps, is under Details.
    const several = JSON.parse(JSON.stringify(fixture("prune-preview")))
    several.data.targets[0].pruned.push(Object.assign({}, several.data.targets[0].pruned[0], { id: "01M9F14DAV0WF51MKBCTRPVC1Q" }))
    several.data.targets[0].busy_backups = ["01M9F14DAV0WF51MKBCTRPVC1R"]
    const pruned = M.confirmSheet("prune_backup", several, CONTEXT, targets)
    expect([pruned.lead, pruned.items.map((i) => i.text), pruned.effects, pruned.details.map((e) => e.text)]).toEqual([
      "This deletes 2 backups on Retail, and can't be undone.", ["made by you, 1.2 kB", "made by you, 1.2 kB"], [],
      ["01M9F14DAV0WF51MKBCTRPVC1R is in use and is kept."]])
    // An owner as possessive() writes it, the client by player name (omad-8c50i.22); no
    // status, its id.
    expect(M.resultLine(Object.assign({}, fixture("restore-addon-preview")), null, targets)).toBe("Restored WeakAuras' settings on Retail")
    expect(M.resultLine(Object.assign({}, fixture("restore-addon-preview")))).toBe("Restored WeakAuras' settings on retail")
    // A whole restore says what WTF/ holds, never WTF/, and nothing after it: there is
    // no game to restart (omad-8c50i.57).
    expect(M.resultLine(Object.assign({}, fixture("restore-preview")), null, targets)).toBe("Restored Retail's game settings")
    expect(M.resultLine(M.applyResult(fixture("restore-apply")), null, targets)).toBe("Restored Retail's game settings")
  })

  // omad-8c50i.57: the undo of a restore is refused while the client runs, as the restore
  // is, so its sheet and its result name no restart either, from the result's Undo
  // (`restore-undo-*`) or from History (`history-undo-restore-*`).
  test("the undo of a whole restore asks for no restart, in its sheet or its result", () => {
    const targets = [{ id: "retail", key: "", displayName: "Retail" }]
    for (const name of ["restore-undo", "history-undo-restore"]) {
      const preview = fixture(name + "-preview")
      expect([name, preview.data.reverted.kind, preview.data.reload_required]).toEqual([name, "restore", "none"])
      // Without History's line, the fallback names the change and its client (omad-8c50i.65).
      const sheet = M.confirmSheet("undo", preview, CONTEXT, targets)
      expect([name, sheet.title, sheet.lead]).toEqual([name, "Undo the restore on Retail?", "This puts Retail back as it was before the restore."])
      expect([name, sheet.effects.filter((e) => e.text.includes("restart") || e.text.includes("/reload"))]).toEqual([name, []])
      expect([name, M.dialogText(sheet).includes("restart")]).toEqual([name, false])
      const applied = M.applyResult(fixture(name + "-apply"))
      expect([name, applied.data.reload_required]).toEqual([name, "none"])
      expect([name, M.resultLine(applied, null, targets)]).toEqual([name, "Undid the restore on Retail"])
    }
    // With History's line: the restore it undoes, and no restart either.
    const sheet = M.confirmSheet("undo", fixture("history-undo-restore-preview"), CONTEXT, targets, M.reduceHistory(fixture("history")))
    expect([sheet.title, sheet.lead, sheet.confirmLabel]).toEqual(["Undo restoring the settings?",
      "This puts every setting on Retail back as it was before the restore.", "Undo the restore"])
    expect(M.dialogText(sheet).includes("restart")).toBe(false)
  })

  test("an ambiguous addon offers its folders; refusals keep their prose fix and folder", () => {
    const choices = M.ambiguityChoices(fixture("restore-ambiguous"))
    expect(choices).toEqual([
      { addon: "folder:WeakAuras", label: "the WeakAuras folder" }, { addon: "folder:WeakAurasOptions", label: "the WeakAurasOptions folder" }])
    // Its argv repeat the widget's own flags: never buttons as they are.
    expect(M.fixButtons(fixture("restore-ambiguous")).some((f) => f.argv && f.argv.indexOf("--addon") >= 0)).toBe(false)
    const slots = { target: "retail", addon: choices[0].addon, backup: "01M5JWP7MW633DZJ0TYDMBV8JN" }
    expect(M.buildArgv("restore_addon", slots, opts({ preview: true })).argv.slice(-3)).toEqual(["--addon=folder:WeakAuras", "--", "01M5JWP7MW633DZJ0TYDMBV8JN"])
    const running = fixture("restore-running")
    expect([running.error.code, M.fixText(running)]).toEqual(["game_running", "quit the game client, then rerun"])
    const unsupported = { ok: false, error: { code: "filesystem_unsupported", message: "no exchange", fix: "copy by hand", fix_argv: null, details: { backup_dir: "/c/Interface/.omaddons/backups/01M/WTF" } } }
    expect(M.backupFolderOf(unsupported)).toBe("/c/Interface/.omaddons/backups/01M/WTF")
    expect(M.backupFolderOf(running)).toBe("")
  })
})

describe("the service's desktop triggers", () => {
  test("a client that stopped, one known stopped, and errors that need reading again", () => {
    const running = M.reduceStatus(fixture("status-running"), NOW).targets
    const stopped = M.reduceStatus(fixture("status-updates"), NOW).targets
    expect(M.stoppedTargets(running, stopped)).toEqual(["retail"])
    expect(M.stoppedTargets(stopped, running)).toEqual([])
    // An unknown state is no transition.
    const unknown = stopped.map((t) => Object.assign({}, t, { running: false, runningUnknown: true }))
    expect(M.stoppedTargets(running, unknown)).toEqual([])
    expect(M.stoppedNow(stopped)).toEqual(["era", "retail"])
    expect(M.stoppedNow(running)).toEqual(["era"])
    expect(M.stoppedNow(unknown)).toEqual([])
  })

  test("errors are read again when stale or unchecked, never when the last read was partial", () => {
    const refresh = (name) => M.errorsToRefresh(M.reduceStatus(fixture(name), NOW).targets)
    expect(refresh("status-errors-unchecked")).toEqual(["retail"])
    expect(refresh("status-errors-stale")).toEqual(["retail"])
    expect(refresh("status-errors-partial")).toEqual([])
    expect(refresh("status-errors")).toEqual([])
  })

  test("an automatic check only when due, at most every 15 minutes", () => {
    const due = M.reduceStatus(fixture("status-check-due"), NOW).summary
    expect(due.checkDue).toBe(true)
    expect(M.autoCheckDue(true, due, 0, M.AUTO_CHECK_INTERVAL_MS)).toBe(true)
    expect(M.autoCheckDue(true, due, 1, M.AUTO_CHECK_INTERVAL_MS)).toBe(false)
    expect(M.autoCheckDue(true, due, 100, 300, 200)).toBe(true)
    expect(M.autoCheckDue(false, due, 0, NOW)).toBe(false)
    expect(M.autoCheckDue(true, M.reduceStatus(fixture("status-updates"), NOW).summary, 0, NOW)).toBe(false)
  })

  test("a rise counts from the second status on", () => {
    const before = M.reduceStatus(fixture("status-errors-unchecked"), NOW).summary.errors["new"]
    const after = M.reduceStatus(fixture("status-errors"), NOW).summary.errors["new"]
    expect([before, after]).toEqual([0, 2])
    expect([M.rose(before, after, false), M.rose(after, after, false), M.rose(before, after, true)]).toEqual([true, false, false])
  })

  test("the error toast names addons, counts and clients, nothing an error says", () => {
    const status = M.reduceStatus(fixture("status-errors"), NOW)
    const facts = M.errorFacts(status.targets)
    const retail = status.targets.find((t) => t.id === "retail").displayName
    expect(facts).toEqual({ names: ["Foo"], counts: [2], targets: [retail], after: [] })
    const argv = M.errorToastArgv(facts, "a44.omaddons-fixture")
    expect(argv.slice(0, 7)).toEqual(["omarchy-notification-send", "--app-name", "omaddons", "-g", "\u{F0297}", "-u", "normal"])
    expect(argv.slice(7, 9)).toEqual(["Lua errors in your last session on " + retail, "Foo 2"])
    // A click opens the panel at Errors, through the widget's own IPC (1n2p.33): the
    // command's words follow --exec one argument each, as omarchy-notification-send
    // takes them; it refuses a whole command in one argument (omad-xyip6.11).
    expect(argv.slice(-5)).toEqual(["--exec", "omarchy-shell", "a44.omaddons-fixture", "show", "errors"])
    expect(argv.length).toBe(14)
    // Whatever the errors held, none of it reaches the toast.
    const texts = []
    for (const t of fixture("errors-raw").data.targets) for (const a of t.addons) for (const e of a.errors) {
      texts.push(e.message, e.location, e.raw && e.raw.message, ...(e.stack || []))
    }
    for (const text of texts.filter((x) => typeof x === "string" && x.length > 3)) {
      for (const part of argv) expect(part.includes(text)).toBe(false)
    }
    expect(argv.join(" ")).not.toContain("FakeChar")
    // The builder reads names, counts and clients only.
    const hostile = M.errorToastArgv({ names: ["X"], counts: [1], targets: ["r"], message: "secret", stack: ["s"] }, "id")
    expect(hostile.join(" ")).not.toContain("secret")
  })

  test("update and result toasts: clients by name, each click to its view", () => {
    const targets = [{ id: "era", displayName: "Classic Era" }, { id: "retail", displayName: "Retail" }]
    const facts = M.updateFacts(targets, { updates: { available: 3, targets: ["era", "retail"] } })
    expect(facts).toEqual({ count: 3, targets: ["Classic Era", "Retail"] })
    const update = M.updateToastArgv(facts, "id")
    expect(update.slice(5, 9)).toEqual(["-u", "low", "Addon updates", "3 updates on Classic Era and Retail"])
    expect(update.slice(-5)).toEqual(["--exec", "omarchy-shell", "id", "show", "updates"])
    expect(M.updateToastArgv({ count: 1, targets: ["Retail"] }, "id")[8]).toBe("1 update on Retail")
    const done = M.resultToastArgv("Updated 3 addons", true, "id")
    expect(done.slice(5, 9)).toEqual(["-u", "low", "omaddons", "Updated 3 addons"])
    // No view: the empty word, its own argument (`show` takes exactly one).
    expect(done.slice(-5)).toEqual(["--exec", "omarchy-shell", "id", "show", ""])
    // A change the player asked for that failed is worth more than a low toast.
    expect(M.resultToastArgv("Couldn't update DBM", false, "id")[6]).toBe("normal")
    // A plan sheet that opened with no panel open (omad-26vbb): the request's label, and
    // `normal`, since it holds automatic updates back until it is answered.
    const waiting = M.waitingToastArgv("Remove Bar", "id")
    expect(waiting.slice(5, 9)).toEqual(["-u", "normal", "omaddons", "Remove Bar is waiting for your answer"])
    expect(waiting.slice(-5)).toEqual(["--exec", "omarchy-shell", "id", "show", ""])
    // The label is one argument, whatever an addon's name holds.
    expect(M.waitingToastArgv("Remove $(x); y", "id")[8]).toBe("Remove $(x); y is waiting for your answer")
    // Nothing is ever critical: a game is never more urgent than Do Not Disturb.
    for (const argv of [update, done, waiting, M.errorToastArgv({ names: ["A"], counts: [1], targets: [] }, "id")]) {
      expect(argv[6]).not.toBe("critical")
      expect(argv.slice(1, 3)).toEqual(["--app-name", "omaddons"])
    }
  })

  test("the session digest: names and counts only, Errors first", () => {
    const facts = { names: ["DBM", "WeakAuras"], counts: [2, 1], targets: ["Retail"], message: "secret" }
    const both = M.digestToastArgv(facts, { count: 2, targets: ["Retail"] }, { errors: true, updates: true }, "id")
    expect(both.slice(5, 9)).toEqual(["-u", "normal", "After your session", "3 new Lua errors in DBM and WeakAuras · 2 updates"])
    expect(both.slice(-5)).toEqual(["--exec", "omarchy-shell", "id", "show", "errors"])
    expect(both.join(" ")).not.toContain("secret")
    const updates = M.digestToastArgv(facts, { count: 1, targets: ["Retail"] }, { errors: false, updates: true, session: true }, "id")
    expect(updates.slice(5, 9)).toEqual(["-u", "low", "After your session", "1 update"])
    expect(updates.slice(-5)).toEqual(["--exec", "omarchy-shell", "id", "show", "updates"])
    // Both kinds at once with no session behind them: one toast, not titled for a session.
    const now = M.digestToastArgv(facts, { count: 2 }, { errors: true, updates: true, session: false }, "id")
    expect(now[7]).toBe("Lua errors and addon updates")
  })

  describe("toastPlan (1n2p.33)", () => {
    const GAP = M.TOAST_MIN_GAP_MS
    const on = { notifyErrors: true, notifyUpdates: true, whilePlaying: false }
    // One status after another from `state`, each `{errorsNew, updates, playing, nowMs}`.
    function run(steps, switches) {
      let state = M.emptyToastState()
      let before = { errorsNew: 0, updates: 0 }
      const out = []
      steps.forEach((step, i) => {
        const plan = M.toastPlan(state, { first: i === 0, before, ...on, ...switches, ...step })
        state = plan.state
        before = { errorsNew: step.errorsNew, updates: step.updates }
        out.push(plan.toast === "digest" ? "digest:" + Object.keys(plan.kinds).filter((k) => plan.kinds[k]).join("+") : plan.toast)
      })
      return out
    }

    test("never on the first status; a rise speaks once; the same counts say nothing", () => {
      expect(run([
        { errorsNew: 3, updates: 2, playing: false, nowMs: 0 },
        { errorsNew: 4, updates: 2, playing: false, nowMs: GAP },
        { errorsNew: 4, updates: 2, playing: false, nowMs: 2 * GAP },
      ])).toEqual([null, "errors", null])
    })

    test("nothing while a game runs, then one digest when the last client stops", () => {
      expect(run([
        { errorsNew: 0, updates: 0, playing: false, nowMs: 0 },
        { errorsNew: 2, updates: 0, playing: true, nowMs: GAP },
        { errorsNew: 3, updates: 1, playing: true, nowMs: GAP + 60000 },
        { errorsNew: 3, updates: 1, playing: false, nowMs: GAP + 120000 },
        { errorsNew: 3, updates: 1, playing: false, nowMs: 3 * GAP },
      ])).toEqual([null, null, null, "digest:errors+updates+session", null])
      // One kind held through a session is still the session's digest.
      expect(run([
        { errorsNew: 0, updates: 0, playing: false, nowMs: 0 },
        { errorsNew: 1, updates: 0, playing: true, nowMs: GAP },
        { errorsNew: 1, updates: 0, playing: false, nowMs: GAP + 1 },
      ])).toEqual([null, null, "digest:errors+session"])
    })

    test("a client whose state is unknown counts as playing", () => {
      const status = { targets: [{ id: "retail", running: false, runningUnknown: true }] }
      expect(M.playing(status.targets)).toBe(true)
      expect(M.playing([{ id: "retail", running: false, runningUnknown: false }])).toBe(false)
      expect(M.playing([{ id: "retail", running: true }])).toBe(true)
    })

    test("notifyWhilePlaying On speaks at once", () => {
      expect(run([
        { errorsNew: 0, updates: 0, playing: true, nowMs: 0 },
        { errorsNew: 1, updates: 0, playing: true, nowMs: GAP },
      ], { whilePlaying: true })).toEqual([null, "errors"])
    })

    test("one toast per kind per gap: a rise inside it waits, a rise of two kinds is one digest", () => {
      expect(run([
        { errorsNew: 0, updates: 0, playing: false, nowMs: 0 },
        { errorsNew: 1, updates: 0, playing: false, nowMs: GAP },
        { errorsNew: 2, updates: 0, playing: false, nowMs: GAP + 60000 },
        { errorsNew: 2, updates: 0, playing: false, nowMs: 2 * GAP },
        { errorsNew: 3, updates: 4, playing: false, nowMs: 4 * GAP },
      ])).toEqual([null, "errors", null, "errors", "digest:errors+updates"])
    })

    test("a held kind lets go when answered or turned off", () => {
      expect(run([
        { errorsNew: 0, updates: 0, playing: false, nowMs: 0 },
        { errorsNew: 2, updates: 0, playing: true, nowMs: GAP },
        { errorsNew: 0, updates: 0, playing: false, nowMs: GAP + 1 },
      ])).toEqual([null, null, null])
      let state = M.emptyToastState()
      state = M.toastPlan(state, { first: false, before: { errorsNew: 0, updates: 0 }, errorsNew: 1, updates: 0, playing: true, ...on, nowMs: GAP }).state
      const off = M.toastPlan(state, { first: false, before: { errorsNew: 1, updates: 0 }, errorsNew: 1, updates: 0, playing: false, ...on, notifyErrors: false, nowMs: GAP + 1 })
      expect(off.toast).toBe(null)
      expect(off.state.held.errors).toBe(false)
    })
  })
})

describe("the other reducers", () => {
  test("list", () => {
    const model = M.reduceList(fixture("list"))
    const retail = model.targets.filter((row) => row.id.startsWith("retail"))[0]
    expect(retail.addons.map((a) => [a.name, a.updateAvailable])).toEqual([["Bar", true], ["Baz", false], ["Foo", true]])
    expect(retail.counts.unmanaged).toBe(1)
  })

  test("search", () => {
    const model = M.reduceSearch(fixture("search"))
    expect(model.query).toBe("damage meter")
    expect(model.rows.map((r) => [r.ref, r.source])).toContainEqual(["gh:Skada-Damage-Meter/Skada", "github"])
    // Every client's hint by its id, never one client's verdict standing for all (bmcx.6).
    for (const row of model.rows) expect([row.name, Object.keys(row.hints)]).toEqual([row.name, ["retail"]])
    expect(model.rows.some((r) => "compat" in r)).toBe(false)
  })

  test("errors and backups read the documented shapes, never accounts", () => {
    const errors = M.reduceErrors({
      ok: true, schema_version: "1.0", tool_version: "x", command: "errors",
      data: { targets: [{ target: { id: "retail" }, capture: "buggrabber", coverage: "complete", dismiss: { precondition: TOKEN },
        databases: [{ account: "account 1" }],
        addons: [{ addon: "Foo", managed: true, count: 5, new: 1, errors: [{ fingerprint: "e:1", message: "boom", location: "Foo/a.lua:1", count: 4, new: true, stack: ["x"] }] }] }] },
    })
    expect(errors.targets[0].dismissToken).toBe(TOKEN)
    expect(errors.targets[0].addons[0].errors[0].message).toBe("boom")
    expect(JSON.stringify(errors)).not.toContain("account")
    const backups = M.reduceBackups({
      ok: true, schema_version: "1.0", tool_version: "x", command: "backup list",
      data: { targets: [{ target: { id: "retail" }, total: 1, bytes: 200, backups: [{ id: "01M", captured_at: "t", kind: "manual", trigger: null, files: 2, bytes: 200, restorable: true, qualifying: true }] }] },
    })
    expect(backups.targets[0].backups[0].restorable).toBe(true)
  })

  test("progress and result lines", () => {
    const lines = fixtureText("update.stderr.ndjson").trim().split("\n").map((l) => M.progressLine(JSON.parse(l)))
    expect(lines[0]).toBe("download 1/4 · gh:o/bar@v2 on era")
    expect(M.progressLine({ event: "log", message: "x" })).toBe("")
    expect(M.resultLine(fixture("update"))).toBe("Updated 4 addons on 2 clients")
    // A failure in its code's words (omad-8c50i.18): no client reads as "nosuch", so none
    // is named.
    expect(M.resultLine(fixture("failure"))).toBe("That client isn't on this computer any more")
    const reload = JSON.parse(JSON.stringify(fixture("update")))
    reload.data.targets[1].reload_required = "reload"
    expect(M.resultLine(reload)).toBe("Updated 4 addons on 2 clients · /reload in game")
    // A read run from a fix reports no items: done, never "0 addons".
    const read = { schema_version: "1.0", tool_version: "0.1.0", ok: true, command: "list", data: { targets: [{ target: { id: "retail" }, addons: [] }] } }
    expect(M.resultLine(read)).toBe("Done")
  })

  // omad-sm4a4: a change of one addon on one client names both, as the activity line and
  // the plan sheet do ("from" for a removal, as its sheet asks); every other count, a
  // partial failure and a command outside RESULT_VERBS keep today's lines word for word.
  test("a change of one addon on one client names the addon and the client; any other count keeps its line", () => {
    const status = M.reduceStatus(fixture("status-updates"), NOW).targets
    const clone = (x) => JSON.parse(JSON.stringify(x))
    // Bar installed on Retail, as the binary's apply says it.
    const bar = () => clone(M.applyResult(fixture("plan-install-one-retail-apply")))
    const as = (command, state) => { const v = bar(); v.command = command; v.data.items[0].status = state; return v }
    const reloading = (word) => { const v = bar(); v.data.reload_required = word; return v }
    const nameless = bar()
    nameless.data.items[0].name = ""
    const partial = bar()
    partial.data.items.push({ request: "gh:o/qux", ref: "gh:o/qux", name: "Qux", status: "failed",
      error: { code: "network", message: "the source did not answer" } })
    const twoClients = clone(fixture("update"))
    twoClients.data.targets.forEach((t) => { t.items = t.items.slice(0, 1) })
    const twoAddons = clone(fixture("update"))
    twoAddons.data.targets = twoAddons.data.targets.slice(0, 1)
    const rows = [
      ["install", bar(), "Installed Bar on Retail"],
      ["update", M.applyResult(fixture("plan-update-routine-apply")), "Updated Foo on Retail"],
      ["remove", M.applyResult(fixture("plan-remove-apply")), "Removed Bar from Retail"],
      ["pin", as("pin", "pinned"), "Pinned Bar on Retail"],
      ["unpin", as("unpin", "unpinned"), "Unpinned Bar on Retail"],
      ["another client", M.applyResult(fixture("any-flavor-apply")), "Installed Baz on Classic Era"],
      ["a reload after it", reloading("reload"), "Installed Bar on Retail · /reload in game"],
      ["a restart after it", reloading("restart"), "Installed Bar on Retail · restart the game"],
      // Today's lines.
      ["an item with no name", nameless, "Installed 1 addon"],
      ["Qux with its dependency LibFoo", M.applyResult(fixture("plan-install-two-retail-apply")), "Installed 2 addons"],
      ["two addons on one client", twoAddons, "Updated 2 addons"],
      ["one addon on each of two clients", twoClients, "Updated 2 addons on 2 clients"],
      ["one installed, one failed", partial, "Installed 1 of 2; Qux: Couldn't connect"],
      // A take-over (omad-take-over-follow-ups-hh9z7.5).
      ["a take-over of one addon", M.applyResult(fixture("adopt-one-apply")), "Took over MyAddon on Retail"],
      ["a take-over of several", M.applyResult(fixture("adopt-apply")), "Took over 2 addons"],
      ["a take-over on two clients", M.applyResult(fixture("adopt-all-apply")), "Took over 3 addons on 2 clients"],
    ]
    for (const [name, env, line] of rows) {
      expect([name, M.resultLine(env, null, status)]).toEqual([name, line])
      expect([name, /omaddons |gh:|wowi:|wowace:/.test(M.resultLine(env, null, status))]).toEqual([name, false])
    }
    // A client no status read names: its id, as every other result line says it.
    expect(M.resultLine(bar())).toBe("Installed Bar on retail")
  })

  // omad-take-over-follow-ups-hh9z7.5: a result of several clients says which one to look
  // at, once; a result of one client says it as ever (the panel's scope names the client).
  test("a partial result over several clients names the client of the addon that failed", () => {
    const status = M.reduceStatus(fixture("status-updates"), NOW).targets
    const failed = (item, error) => ({ ...item, status: "failed", error })
    // Classic Era's two addons failed with `error`, Retail's one changed.
    const partial = (command, error) => {
      const v = JSON.parse(JSON.stringify(fixture("update")))
      v.command = command
      v.partial = true
      const [era, retail] = v.data.targets
      expect([era.target.id, retail.target.id]).toEqual(["era", "retail"])
      era.items = era.items.map((i) => failed(i, error))
      retail.items = retail.items.slice(0, 1)
      return v
    }
    const io = { code: "io", message: "era: No space left on device" }
    const rows = [
      [partial("update", io), "Updated 1 of 3; Bar on Classic Era: Couldn't read or write a file (and 1 more)"],
      [partial("adopt", io), "Took over 1 of 3; Bar on Classic Era: Couldn't read or write a file (and 1 more)"],
      // Words that name the client already.
      [partial("update", { code: "game_running", message: "x", details: { target: "era" } }),
        "Updated 1 of 3; Bar: Quit Classic Era first (and 1 more)"],
      // A code with no words: its message.
      [partial("update", { code: "from_a_newer_omaddons", message: "it broke" }), "Updated 1 of 3; Bar on Classic Era failed: it broke (and 1 more)"],
    ]
    for (const [env, line] of rows) expect(M.resultLine(env, null, status)).toBe(line)
    // Nothing changed anywhere.
    const none = partial("update", io)
    none.data.targets[1].items = none.data.targets[1].items.map((i) => failed(i, io))
    expect(M.resultLine(none, null, status)).toBe("Bar on Classic Era: Couldn't read or write a file (and 2 more)")
    // One client: as it was, in either shape a result has.
    const one = partial("update", io)
    one.data.targets = one.data.targets.slice(0, 1)
    one.data.targets[0].items[1] = fixture("update").data.targets[0].items[1]
    expect(M.resultLine(one, null, status)).toBe("Updated 1 of 2; Bar: Couldn't read or write a file")
    // A client no status read names: its id.
    expect(M.resultLine(partial("update", io))).toBe("Updated 1 of 3; Bar on era: Couldn't read or write a file (and 1 more)")
  })

  test("an undo and a dismissal say what they did, never \"0 addons\"", () => {
    // Clients by player name from status' targets (omad-8c50i.22); the kind in the undo
    // sheet's words.
    const targets = [{ id: "era", displayName: "Classic Era" }, { id: "retail", displayName: "Retail" },
      { id: "classic", displayName: "Cataclysm Classic" }]
    const undo = fixture("undo")
    const first = targets.find((t) => t.id === undo.data.transactions[0].target.id).displayName
    expect(M.resultLine(undo, null, targets).startsWith(`Undid the ${M.changeWord(undo.data.reverted.kind)} on ${first}`)).toBe(true)
    // A partial undo says where it failed, never that it undid there.
    const shape = { schema_version: "1.0", tool_version: "0.1.0" }
    const partialUndo = { ...shape, ok: true, partial: true, command: "undo", data: { reverted: { kind: "update" }, transactions: [
      { target: { id: "era" }, status: "undone", error: null },
      { target: { id: "retail" }, status: "failed", error: { message: "a later change conflicts" } },
    ] } }
    expect(M.resultLine(partialUndo, null, targets)).toBe("Undid the update on Classic Era; not on Retail: a later change conflicts")
    // Without status, the ids are all there is.
    expect(M.resultLine(partialUndo)).toBe("Undid the update on era; not on retail: a later change conflicts")
    // Every transaction failed: nothing undone, and the reason when there is one.
    const noneUndone = JSON.parse(JSON.stringify(partialUndo))
    noneUndone.data.transactions[0] = { target: { id: "era" }, status: "failed", error: null }
    noneUndone.data.transactions[1].error = null
    expect(M.resultLine(noneUndone, null, targets)).toBe("Undid nothing; not on Classic Era and Retail")
    // A take-over undone says take-over; a kind the CLI didn't name, the last change.
    const adopt = JSON.parse(JSON.stringify(partialUndo))
    adopt.data.reverted.kind = "adopt"
    adopt.data.transactions[1].status = "undone"
    expect(M.resultLine(adopt, null, targets)).toBe("Undid the take-over on Classic Era and Retail")
    const unnamed = { ...shape, ok: true, command: "undo", data: { reverted: {}, transactions: [] } }
    expect(M.resultLine(unnamed, null, targets)).toBe("Undid the last change")
    // So does a partial backup.
    const partialBackup = { ...shape, ok: true, partial: true, command: "backup create", data: { targets: [
      { target: { id: "classic" }, backup: { id: "01M" }, error: null },
      { target: { id: "retail" }, backup: null, error: { message: "an I/O error" } },
    ] } }
    expect(M.resultLine(partialBackup, null, targets)).toBe("Backed up Cataclysm Classic; Retail failed: an I/O error")
    const noBackup = JSON.parse(JSON.stringify(partialBackup))
    noBackup.data.targets[0].backup = null
    expect(M.resultLine(noBackup, null, targets)).toBe("No backup was made; Retail failed: an I/O error")
    noBackup.data.targets.pop()
    expect(M.resultLine(noBackup, null, targets)).toBe("No backup was needed")
    // Mark as seen says it in the button's words.
    const dismissed = fixture("dismiss")
    const n = dismissed.data.targets[0].errors
    expect(M.resultLine(dismissed, null, targets)).toBe(`Marked ${n} Lua error${n === 1 ? "" : "s"} as seen on Retail`)
    const one = JSON.parse(JSON.stringify(dismissed))
    one.data.targets[0].errors = 1
    expect(M.resultLine(one, null, targets)).toBe("Marked 1 Lua error as seen on Retail")
    const nothing = JSON.parse(JSON.stringify(dismissed))
    nothing.data.targets[0].errors = 0
    expect(M.resultLine(nothing, null, targets)).toBe("No new Lua errors to mark as seen")
  })

  test("a partial result names what failed, with its fix as a button", () => {
    const partial = JSON.parse(JSON.stringify(fixture("update")))
    partial.partial = true
    const items = partial.data.targets[0].items
    items[0].status = "failed"
    items[0].name = "Plater"
    // A code a newer omaddons added (no words here): its message.
    items[0].error = { code: "a_newer_code", message: "the download stopped", fix: "omaddons update -t era -- Plater",
      fix_argv: ["omaddons", "update", "-t", "era", "--", "Plater"], alternatives: [], retryable: true, details: {} }
    expect(M.resultLine(partial)).toBe("Updated 3 of 4; Plater on era failed: the download stopped")
    // A code with words (omad-8c50i.19): its title.
    const worded = JSON.parse(JSON.stringify(partial))
    worded.data.targets[0].items[0].error.code = "http_status"
    worded.data.targets[0].items[0].error.details = { status: 503 }
    expect(M.resultLine(worded)).toBe("Updated 3 of 4; Plater on era: The server answered with an error")
    expect(M.itemFixes(partial).map((f) => f.argv)).toEqual([["omaddons", "update", "-t", "era", "--", "Plater"]])
    items[1].status = "failed"
    items[1].error = { code: "x", message: "y", fix: "rm -rf /", fix_argv: ["rm", "-rf", "/"], alternatives: [], retryable: false, details: {} }
    expect(M.resultLine(partial)).toBe("Updated 2 of 4; Plater on era failed: the download stopped (and 1 more)")
    expect(M.itemFixes(partial).length).toBe(1)
    for (const item of partial.data.targets.flatMap((t) => t.items)) item.status = "failed"
    expect(M.resultLine(partial).startsWith("Plater on era failed: the download stopped")).toBe(true)
    expect(M.itemFixes(fixture("update"))).toEqual([])
  })

  // omad-8c50i.18: a failure in its code's words (design doc §6.1, §6.5.2), from its code
  // and `details` and the request's argv, never its message.
  describe("a failure in its code's words", () => {
    const targets = [{ id: "retail", displayName: "Retail" }, { id: "era", displayName: "Classic Era" }]
    const ctx = (argv) => ({ targets, argv: argv || [], home: "/home/player" })
    const error = (code, details, extra) => Object.assign({ code, message: "the CLI's own message", fix: "", fix_argv: null, details }, extra || {})
    // A bare argv as the panel runs it (omad-8c50i.63): every standard flag first, its
    // label one a careless reader would take for the command or a client.
    const asPanelRuns = (argv) => M.standardFlags(opts({ label: "-t undo" }), true, true, TOKEN, false).concat(argv.slice(1))
    const wordsOf = (e, argv) => {
      const w = M.errorWords(e, ctx(argv))
      return [w.title, w.sentence, w.buttons.map((b) => b.name)]
    }
    // Each row's words, and the same words from its argv as the panel runs it.
    const said = (e, argv) => {
      const got = wordsOf(e, argv)
      if (Array.isArray(argv) && argv.length > 1) expect([argv, wordsOf(e, asPanelRuns(argv))]).toEqual([argv, got])
      return got
    }
    const update = ["omaddons", "update", "-t", "retail", "--dry-run", "--", "DBM"]
    const install = ["omaddons", "install", "-t", "era", "--dry-run", "--", "gh:DeadlyBossMods/DBM-Retail"]
    const restore = ["omaddons", "backup", "restore", "-t", "retail", "--dry-run", "--", "01M94ZA7CEY9WBM1X4BAGD8Y5P"]
    const shown = []
    const check = (label, got, expected) => {
      shown.push(got)
      expect([label, got]).toEqual([label, expected])
    }

    test("game_running says what to quit, by reason, with the binary's own refusal too", () => {
      const running = (details) => error("game_running", Object.assign({ target: "retail" }, details))
      check("loaded_toc", said(running({ reason: "loaded_toc", ops: [{ op: "remove", folder: "DBM-Core" }] }), update),
        ["Quit Retail first: DBM is loaded", "", []])
      check("loaded_toc_folder", said(running({ reason: "loaded_toc", ops: [{ op: "remove", folder: "DBM-Core" }] })),
        ["Quit Retail first: DBM-Core is loaded", "", []])
      check("legacy_client", said(running({ reason: "legacy_client" }), update), ["Retail takes no changes while it runs", "", []])
      check("policy_refuse", said(running({ reason: "policy_refuse" }), update), ["Your settings allow no changes while Retail runs", "", []])
      check("saved_variables", said(fixture("restore-running").error, restore),
        ["Quit Retail first: settings can't be written while it runs", "", []])
      check("running_unknown", said(running({ reason: "policy_refuse", running: "unknown" }), update),
        ["Your settings allow no changes while Retail runs", "omaddons can't tell whether Retail is running, so it waits.", []])
      check("repair", said(running({ reason: "repair" }), update), ["Quit Retail first", "", []])
      check("no_client", said(error("game_running", { reason: "loaded_toc" })), ["Quit the game first: an addon it changes is loaded", "", []])
    })

    test("locked, network, rate_limited and offline: what to wait for, with Try again where a change can be run again", () => {
      check("locked", said(error("locked", { holder: { command: "omaddons update", pid: 12345, started_at: "2026-12-06T10:00:00Z" } }), update),
        ["omaddons is busy", "Another change is running. Try again in a moment.", ["retry"]])
      check("network", said(error("network", {}, { retryable: true }), install), ["Couldn't reach GitHub", "Check the connection.", ["retry"]])
      check("network_not_retryable", said(error("network", {}, { retryable: false }), install), ["Couldn't reach GitHub", "Check the connection.", []])
      check("network_item_ref", said(error("network", { items: [{ request: "wowi:12345", target: "era", error: null }] }, { retryable: "conditional" })),
        ["Couldn't reach WoWInterface", "Check the connection.", []])
      check("network_no_source", said(error("network", {}, { retryable: true }), update), ["Couldn't connect", "Check the connection.", ["retry"]])
      check("rate_limited_github", said(error("rate_limited", { reset_at: "2026-12-06T18:02:00Z" }), install),
        ["GitHub asked to wait", "Try again after 18:02. A GitHub token raises GitHub's limit.", ["settings"]])
      check("rate_limited_wowi", said(error("rate_limited", { reset_at: "2026-12-06T18:02:00Z" }), ["omaddons", "install", "-t", "era", "--", "wowi:12345"]),
        ["WoWInterface asked to wait", "Try again after 18:02.", []])
      check("rate_limited_unknown", said(error("rate_limited", { reset_at: "not a time" }), update),
        ["A source asked to wait", "Try again later. A GitHub token raises GitHub's limit.", ["settings"]])
      check("offline", said(error("offline", { reason: "not_cached", ref: "gh:o/Plater" }), update),
        ["omaddons is set to stay offline", "Nothing was downloaded.", []])
    })

    test("plan_stale says what changed, from the binary's own refusals", () => {
      check("expired", said(fixture("plan-apply-expired").error), ["Changed since you looked", "That preview is more than a day old.", []])
      check("selection", said(fixture("plan-apply-stale").error), ["Changed since you looked", "A newer version came out, or the change is different now.", []])
      check("targets_first", said(fixture("remove-stale").error, ["omaddons", "remove", "-t", "retail", "--", "Foo"]),
        ["Changed since you looked", "Another change landed on Retail.", []])
      check("targets_unnamed", said(fixture("restore-stale").error), ["Changed since you looked", "Another change landed in the meantime.", []])
      check("observed", said(fixture("repair-stale").error), ["Changed since you looked", "Files it would change were changed since.", []])
      check("command", said(error("plan_stale", { changed: ["command"] })), ["Changed since you looked", "It is different now.", []])
      for (const [reason, sentence] of [["already_applied", "It already ran."], ["binary_changed", "omaddons was updated since."],
        ["input_missing", "The file it installs from is gone."]]) {
        check(reason, said(error("plan_stale", { changed: [], reason })), ["Changed since you looked", sentence, []])
      }
    })

    test("no_compatible_release names the addon and the client, and why from its first refusal", () => {
      const refused = (code, extra) => error("no_compatible_release", Object.assign({ ref: "gh:WeakAuras/WeakAuras2", target: "era",
        tried: code ? [{ asset: "WeakAuras-5.20.0.zip", code, message: "the asset's own words" }] : [] }, extra || {}))
      check("wrong_flavor", said(refused("wrong_flavor")), ["WeakAuras2 has no version for Classic Era", "Its newest version is built for other versions of the game.", []])
      // The addon the request named; the client its details name.
      check("older", said(refused("older_than_installed", { target: "retail" }), update),
        ["DBM has no version for Retail", "Its newest version is older than the one installed.", []])
      check("packaging", said(refused("packaging_unsupported")),
        ["WeakAuras2 has no version for Classic Era", "Its download is packaged in a way omaddons can't install.", []])
      check("none_tried", said(refused("", { ref: "wowi:12345", target: "" })), ["This addon has no version for this client", "", []])
    })

    test("ownership_conflict, unmanaged_folder, target_not_found and io", () => {
      check("ownership", said(error("ownership_conflict", { folder: "DBM-Core", owner: "DBM", owner_target: "era", reason: "owned_on_shared_target" })),
        ["DBM-Core belongs to DBM", "Classic Era manages it in the AddOns folder the two share.", []])
      check("ownership_plain", said(error("ownership_conflict", { folder: "DBM-Core", owner: "DBM" })), ["DBM-Core belongs to DBM", "", []])
      check("unmanaged", said(error("unmanaged_folder", { folder: "DBM-Core", class: "unmanaged" })),
        ["DBM-Core is already there", "Installed by hand or by another addon manager.", []])
      check("linked", said(error("unmanaged_folder", { folder: "DBM-Core", class: "linked" })),
        ["DBM-Core is already there", "DBM-Core is a link to another folder (a development copy?). Remove or rename it yourself.", []])
      check("gone", said(error("target_not_found", { selector: "retail" })),
        ["Retail isn't on this computer any more", "Its folder is gone, or the game was uninstalled.", ["rescan"]])
      check("unknown_id", said(fixture("failure").error), ["That client isn't on this computer any more", "Its folder is gone, or the game was uninstalled.", ["rescan"]])
      check("no_client_there", said(fixture("targets-add-none").error, ["omaddons", "targets", "add", "--", "/srv/empty"]),
        ["No game client in that folder",
          "Choose the folder the game is installed in: the one with Wow.exe and Interface beside it, or the Battle.net folder.", []])
      const io = M.errorWords(error("io", { path: "/home/player/Games/wow/_retail_/WTF/Account/SECRETNAME/SavedVariables/DBM.lua" }, { retryable: true }), ctx(update))
      expect([io.title, io.sentence, io.buttons.map((b) => b.name)]).toEqual(["Couldn't read or write a file",
        "~/Games/wow/_retail_/WTF/Account/…/SavedVariables/DBM.lua", ["retry"]])
      expect(said(error("io", { path: null }))).toEqual(["Couldn't read or write a file", "", []])
      expect(M.failurePath("/srv/WTF/Account/A/x", "")).toBe("/srv/WTF/Account/…/x")
    })

    // omad-8c50i.19: every other code the panel can meet, a row per `details` branch,
    // from the binary's own refusals where the pipeline writes one.
    const remove = ["omaddons", "remove", "-t", "retail", "--dry-run", "--", "Foo"]
    const undo = ["omaddons", "undo", "--run=01M94ZA7CEY9WBM1X4BAGD8Y5P", "--dry-run"]
    const gitInstall = ["omaddons", "install", "-t", "era", "--dry-run", "--", "git:https://git.example.org/me/Foo.git"]

    test("usage, ref_invalid and desired_state_invalid: what the panel or the list got wrong", () => {
      check("usage", said(fixture("config-set-refused").error, ["omaddons", "config", "set", "check_interval_hours", "--", "99"]),
        ["The panel asked for something omaddons doesn't accept", "That's a bug in the panel.", []])
      check("ref_invalid_host", said(error("ref_invalid", { host: "example.org" }), install),
        ["That link can't be used", "omaddons doesn't download from example.org. Download the file in your browser instead.", []])
      check("ref_invalid", said(error("ref_invalid", {}), install),
        ["That link can't be used", "Use an https link to GitHub, WoWInterface, Tukui or WowAce.", []])
      const list = "That addon list can't be read"
      check("unknown_family", said(fixture("share-sync-invalid").error), [list, "Line 3 names a game omaddons doesn't know.", []])
      check("unknown_target_section", said(error("desired_state_invalid", { reason: "unknown_target_section", line: 7 })),
        [list, "Line 7 names a client omaddons doesn't know.", []])
      check("bad_value", said(error("desired_state_invalid", { reason: "bad_value", line: 2 })), [list, "Line 2 has a value omaddons can't use.", []])
      check("duplicate", said(error("desired_state_invalid", { reason: "duplicate", line: 9, other_line: 4 })), [list, "Line 9 repeats line 4.", []])
      check("newer_schema", said(error("desired_state_invalid", { reason: "newer_schema", line: 1 })), [list, "It was written by a newer omaddons.", []])
      check("edited", said(error("desired_state_invalid", { reason: "edited" })), [list, "", []])
    })

    test("target_ambiguous, ref_ambiguous and not_found: which one, and what was not there", () => {
      check("folder_of_two", said(error("target_ambiguous", { candidates: ["retail", "retail@wine"], folder: "/srv/wow" })),
        ["Which client?", "That folder holds 2 clients.", []])
      check("selector_of_two", said(error("target_ambiguous", { candidates: ["retail", "era"], selector: "r" })), ["Which client?", "That fits 2 clients.", []])
      // The restore chooser's folder another addon owns now: the addon from the details,
      // never the backup id after `--`.
      check("restore_owner", said(fixture("restore-ambiguous").error, restore),
        ["WeakAuras could mean more than one addon", "WeakAurasOptions belongs to WeakAurasOptions now.", []])
      check("sources", said(error("ref_ambiguous", { input: "elvui", refs: ["tukui:elvui", "gh:tukui-org/ElvUI", "tukui:elvui"] }),
        ["omaddons", "install", "-t", "retail", "--dry-run", "--", "elvui"]),
        ["elvui could mean more than one addon", "It's on Tukui and GitHub.", []])
      check("unknown_name", said(fixture("install-unknown-name").error, ["omaddons", "install", "-t", "retail", "--dry-run", "--", "LibNowhere"]),
        ["omaddons doesn't know LibNowhere", "", []])
      check("pruned", said(error("not_found", { tx: "01M94ZA7CEY9WBM1X4BAGD8Y5P", reason: "snapshot_pruned" }), undo),
        ["This change is too old to undo", "Its undo data was cleaned up.", []])
      check("undo_nothing", said(error("not_found", {}), undo), ["That change can't be undone", "", []])
      check("backup_gone", said(error("not_found", { backup: "01M94ZA7CEY9WBM1X4BAGD8Y5P" }), restore), ["That backup is gone", "", []])
      check("backup_no_addon", said(error("not_found", { addon: "Foo", target: "retail" }), restore), ["That backup has no settings for Foo", "", []])
      check("not_found_bare", said(error("not_found", {})), ["omaddons couldn't find that", "", []])
    })

    // omad-8c50i.63: the argv the panel runs starts with its own flags (`--json`, `--actor
    // widget`, `--reason <label>`, `--dry-run`…), so the words read its command past them,
    // and a request that keeps no argv says its command another way.
    test("not_found from the panel's own argv: the command is read past its flags", () => {
      const id = fixture("restore-gone").error.details.prefix
      const built = (template, slots) => M.buildArgv(template, slots, opts({ label: "Restore", preview: true })).argv
      const bugGrabber = built("restore_addon", { target: "retail", addon: "!BugGrabber", backup: id })
      const whole = built("restore", { target: "retail", backup: id })
      const undoRun = built("undo_run_target", { target: "retail", run: id })
      // The argvs as the panel builds them: its flags first, then the command.
      for (const argv of [bugGrabber, whole, undoRun]) {
        const at = Math.max(argv.indexOf("backup"), argv.indexOf("undo"))
        expect([argv.slice(0, 2), at > argv.indexOf("--reason"), at > argv.indexOf("--dry-run")]).toEqual([[BINARY, "--json"], true, true])
      }
      // The binary's own answers (tests/omarchy_widget.rs, restore_failure_fixtures).
      const nothing = fixture("restore-addon-nothing").error
      expect([nothing.code, nothing.details.addons]).toEqual(["not_found", ["!BugGrabber"]])
      check("restore_addon_nothing", wordsOf(nothing, bugGrabber), ["That backup has no settings for !BugGrabber", "", []])
      check("restore_whole_prefix", wordsOf(fixture("restore-gone").error, whole), ["That backup is gone", "", []])
      check("restore_backup_detail", wordsOf(error("not_found", { backup: id, target: "retail" }), whole), ["That backup is gone", "", []])
      check("undo_run", wordsOf(error("not_found", {}), undoRun), ["That change can't be undone", "", []])
      check("undo_a_backup", wordsOf(fixture("undo-a-backup").error, undoRun), ["That change can't be undone", "", []])
      check("undo_a_setting", wordsOf(fixture("undo-a-setting").error, undoRun), ["That change can't be undone", "", []])
      const unknown = M.buildArgv("install", { target: "retail", ref: "LibNowhere" }, opts({ label: "Install", preview: true })).argv
      check("unknown_name_install", wordsOf(fixture("install-unknown-name").error, unknown), ["omaddons doesn't know LibNowhere", "", []])
      // The result line says the same as the card.
      const failed = (e, command) => ({ schema_version: "1.0", tool_version: "0.1.0", ok: false, command, exit_code: 3, error: e })
      expect(M.resultLine(fixture("restore-addon-nothing"), null, targets, { argv: bugGrabber })).toBe("That backup has no settings for !BugGrabber")
      expect(M.resultLine(fixture("restore-gone"), null, targets, { argv: whole })).toBe("That backup is gone")
      expect(M.resultLine(failed(error("not_found", {}), "undo"), null, targets, { argv: undoRun })).toBe("That change can't be undone")
      // planned_restore: a planned change keeps no argv, only the template it was built from.
      const planned = M.askedOf({ purpose: "planned", argv: ["omaddons", "apply", PLAN_ID],
        spec: { template: "restore_addon", slots: { target: "retail", addon: "WeakAuras", backup: id } } })
      expect([planned.argv, planned.path, planned.addon]).toEqual([null, "backup restore", "WeakAuras"])
      expect(M.errorWords(error("not_found", { addon: "WeakAuras", target: "retail" }), Object.assign(ctx(), planned)).title)
        .toBe("That backup has no settings for WeakAuras")
      // no_argv_uses_envelope_command: no argv and no template, a path the panel knows.
      expect(M.errorWords(error("not_found", {}), Object.assign(ctx(), { command: "undo" })).title).toBe("That change can't be undone")
      expect(M.errorWords(error("not_found", {}), Object.assign(ctx(), { command: "not a path" })).title).toBe("omaddons couldn't find that")
      expect(M.resultLine(fixture("undo-a-backup"), null, targets, { argv: null })).toBe("That change can't be undone")
    })

    test("every template, built as the panel builds it, reads as its own path", () => {
      let builds = 0
      for (const name of Object.keys(M.COMMANDS)) {
        const path = M.templateShape(name).path
        let built = 0
        for (const binary of ["omaddons", "/usr/bin/omaddons"]) for (const preview of [false, true]) for (const token of ["", TOKEN]) {
          // The label is the reason's value: words a reader could take for a command.
          for (const label of ["Update", "undo", "-t", "--"]) {
            const o = Object.assign({}, runOpts(name), { binary, label }, preview ? { preview: true } : {}, token ? { token } : {})
            let argv
            try {
              argv = M.buildArgv(name, benignSlots(name), o).argv
            } catch (e) {
              continue // a form the template refuses (a preview without its token, say)
            }
            built++
            expect([name, argv, M.panelArgvPath(argv)]).toEqual([name, argv, path])
          }
        }
        expect([name, built > 0]).toEqual([name, true])
        builds += built
      }
      expect(builds).toBeGreaterThan(Object.keys(M.COMMANDS).length * 8)
    })

    test("panelArgvPath and argvSubject read past the panel's own flags, whatever their values say", () => {
      const id = "01M94ZA7CEY9WBM1X4BAGD8Y5P"
      const cases = {
        flag_equals_value: [[BINARY, "--json", "--reason=Update", "--actor=widget", "update", "-t", "retail"], "update", "retail"],
        reason_label_is_widget: [[BINARY, "--json", "--actor", "widget", "--reason", "widget", "status"], "status", ""],
        reason_label_is_dash_t: [[BINARY, "--json", "--actor", "widget", "--reason", "-t", "backup", "list", "-t", "retail"], "backup list", "retail"],
        reason_label_is_double_dash: [[BINARY, "--json", "--reason", "--", "--dry-run", "undo", "--run=" + id], "undo", ""],
        reason_label_is_a_command: [[BINARY, "--json", "--reason", "undo", "status"], "status", ""],
        no_standard_flags: [["omaddons", "backup", "restore", "-t", "retail", "--", id], "backup restore", "retail"],
        cli_fix_argv: [["omaddons", "backup", "list", "-t", "forever", "-v"], "backup list", "forever"],
        unknown_command: [[BINARY, "--json", "frobnicate"], "", ""],
        flags_only: [[BINARY, "--json"], "", ""],
        empty: [[], "", ""],
        binary_only: [[BINARY], "", ""],
        not_a_list: [null, "", ""],
      }
      for (const [name, [argv, path, target]] of Object.entries(cases)) {
        expect([name, M.panelArgvPath(argv), M.argvSubject(argv).target]).toEqual([name, path, target])
      }
    })

    test("standardFlags puts only STANDARD_FLAGS' flags, in the table's order, each with its value", () => {
      const names = M.STANDARD_FLAGS.map((f) => f[0])
      const full = M.standardFlags(opts({ label: "Update DBM" }), true, true, "tok-1", false)
      expect(full).toEqual([BINARY, "--json", "--actor", "widget", "--reason", "Update DBM (bar widget)", "--progress", "json", "--dry-run",
        "--if-match", "tok-1"])
      for (const progress of [false, true]) for (const preview of [false, true]) for (const anonymous of [false, true]) {
        const argv = M.standardFlags(opts(), progress, preview, "", anonymous)
        const flags = argv.filter((a) => a.indexOf("--") === 0)
        expect(flags.every((f) => names.includes(f))).toBe(true)
        expect(flags.map((f) => names.indexOf(f))).toEqual(flags.map((f) => names.indexOf(f)).slice().sort((a, b) => a - b))
        expect([flags.includes("--progress"), flags.includes("--dry-run"), flags.includes("--actor")]).toEqual([progress, preview, !anonymous])
      }
    })

    test("not_managed, plan_not_found, protected_folder, case_collision and wrong_flavor: the folder or the addon", () => {
      check("not_managed", said(error("not_managed", { folder: "Foo", class: "unmanaged", target: "retail" }), remove),
        ["omaddons doesn't manage Foo on Retail", "It was installed by hand or by another addon manager.", []])
      check("not_managed_linked", said(error("not_managed", { folder: "Foo", class: "linked" }), remove),
        ["omaddons doesn't manage Foo on Retail", "It's a link to another folder.", []])
      check("not_managed_bare", said(error("not_managed", {})), ["omaddons doesn't manage that", "", []])
      check("plan_not_found", said(fixture("plan-apply-not-found").error), ["That preview is gone", "Previews last a day.", []])
      check("protected", said(error("protected_folder", { folders: [{ code: "protected_folder", folder: "Blizzard_Console", reason: "protected" }] }), remove),
        ["Blizzard_Console belongs to the game", "omaddons never changes Blizzard's own folders.", []])
      check("case_collision", said(error("case_collision", { folders: [{ code: "case_collision", folder: "dbm-core", existing: "DBM-Core", reason: "case_collision" }] }), install),
        ["dbm-core clashes with DBM-Core", "The game sees them as one folder. Rename or remove one of them.", []])
      check("case_collision_bare", said(error("case_collision", { paths: ["a", "A"] })),
        ["Two folders' names clash", "The game sees them as one folder. Rename or remove one of them.", []])
      check("wrong_flavor", said(error("wrong_flavor", { target: "era", unloaded_folders: ["DBM-Core"] }), install),
        ["DBM-Retail isn't built for Classic Era", "Its folders don't load on this game version.", []])
    })

    test("a download: unsafe, too large, damaged, unreadable or not fetched", () => {
      check("unsafe", said(error("unsafe_archive", { reason: "parent_dir", entry: "../x" }), install),
        ["DBM-Retail's download looks unsafe", "Nothing was installed: it tries to write outside its folder.", []])
      check("unsafe_ratio", said(error("unsafe_archive", { reason: "ratio" }), update),
        ["DBM's download looks unsafe", "Nothing was installed: it is far more compressed than a real addon.", []])
      check("unsafe_other", said(error("unsafe_archive", { reason: "manifest_mismatch" }), ["omaddons", "install", "-t", "retail", "--", "gh:o/Details"]),
        ["Details' download looks unsafe", "Nothing was installed.", []])
      check("too_large", said(error("archive_too_large", { config_key: "limits.download_max_bytes", measured: 70000000, limit: 64000000 }), install),
        ["DBM-Retail's download is too large", "70.0 MB is over the 64.0 MB limit.", []])
      check("too_many", said(error("archive_too_large", { constant: "ARCHIVE_MAX_ENTRIES", measured: 20001, limit: 20000 })),
        ["The download is too large", "It's over omaddons' safety limit.", []])
      check("damaged", said(error("hash_mismatch", { expected: "ab", actual: "cd" }, { retryable: true }), install),
        ["DBM-Retail's download was damaged on the way", "", ["retry"]])
      check("damaged_blob", said(error("hash_mismatch", { blob: "ab12" }, { retryable: true })), ["A saved download is damaged", "", ["retry"]])
      check("damaged_backup", said(error("hash_mismatch", { backup: "01M94ZA7CEY9WBM1X4BAGD8Y5P" }, { retryable: false }), restore),
        ["That backup is damaged", "It can't be restored.", []])
      check("bad_archive", said(error("bad_archive", { reason: "not_a_zip" }), update), ["DBM's download can't be opened", "It isn't a zip omaddons can read.", []])
      check("download_failed", said(error("download_failed", {}), gitInstall),
        ["Couldn't fetch Foo", "The repository may be private, or the branch is gone.", []])
    })

    test("a source: blocked, turned off, answering with an error, or a token it refuses", () => {
      check("host_blocked", said(error("host_blocked", { host: "example.org", url: "https://example.org/x.zip" }), install),
        ["omaddons doesn't download from example.org", "Only GitHub, WoWInterface, Tukui and WowAce are allowed.", []])
      check("host_blocked_git", said(error("host_blocked", { host: "git.example.org" }), gitInstall),
        ["omaddons doesn't download from git.example.org", "Add git.example.org to the git hosts in omaddons' config to allow it.", []])
      check("http_5xx", said(error("http_status", { status: 503 }, { retryable: true }), install),
        ["GitHub answered with an error", "Its server had a problem. Try again later.", ["retry"]])
      check("http_4xx", said(error("http_status", { status: 404 }, { retryable: false }), gitInstall),
        ["A git repository answered with an error", "It refused the request (404).", []])
      check("source_git", said(error("source_disabled", {}), gitInstall), ["Git addons can't be installed here", "This needs git installed.", []])
      check("source_off", said(error("source_disabled", {}), ["omaddons", "install", "-t", "era", "--", "wowi:12345"]),
        ["WoWInterface is turned off", "", []])
      check("source_unknown", said(error("source_disabled", {}), ["omaddons", "install", "-t", "era", "--", "cf:deadly-boss-mods"]),
        ["That source is turned off", "CurseForge and Wago addons aren't supported yet.", []])
      check("auth_required", said(error("auth_required", {}), install), ["The GitHub token can't be used", "Check it in Settings.", ["settings"]])
      check("auth_rejected", said(error("auth_rejected", {}), install), ["GitHub rejected the token", "It may have expired.", ["settings"]])
    })

    // omad-8c50i.54: a token's failure opens Settings on the token's own row, its button
    // says what it does with no "…", and Use the gh login that got no token says gh, with
    // no button (nothing in Settings fixes gh), whichever code the binary gave.
    test("a GitHub token's failures open its row, and gh giving no token says gh", () => {
      const buttons = (e, argv) => M.errorWords(e, ctx(argv)).buttons.map((b) => [b.name, b.text, b.key])
      const row = "github:state"
      expect([buttons(error("rate_limited", { reset_at: "2026-12-06T18:02:00Z" }), install), buttons(error("auth_required", {}), install),
        buttons(error("auth_rejected", {}), install)])
        .toEqual([[["settings", "Add a GitHub token", row]], [["settings", "Open Settings", row]], [["settings", "Open Settings", row]]])
      const fromGh = ["omaddons", "--json", "auth", "github", "--from-gh"]
      const gh = ["Couldn't get a token from gh", "gh isn't installed here, or isn't logged in to GitHub.", []]
      check("from_gh_missing", said(error("auth_required", {}), fromGh), gh)
      check("from_gh_not_a_token", said(error("usage", {}), fromGh), gh)
      // Another `usage` is still the panel's bug, and another auth_required still the token's.
      check("usage_elsewhere", said(error("usage", {}), ["omaddons", "auth", "github", "clear"]),
        ["The panel asked for something omaddons doesn't accept", "That's a bug in the panel.", []])
      check("auth_required_clear", said(error("auth_required", {}), ["omaddons", "auth", "github", "clear"]),
        ["The GitHub token can't be used", "Check it in Settings.", ["settings"]])
      // Which argv is Use the gh login: `auth github --from-gh`, flags before it or not.
      const ARGV = [
        [fromGh, true], [["omaddons", "auth", "github", "--from-gh"], true], [["omaddons", "auth", "github", "set"], false],
        [["omaddons", "auth", "--from-gh"], false], [["omaddons", "install", "--", "--from-gh"], false], [null, false], [[], false],
      ]
      for (const [argv, is] of ARGV) expect([argv, M.argvFromGh(argv)]).toEqual([argv, is])
    })

    test("undo_conflict, scope_denied, state_too_new, state_corrupt and filesystem_unsupported: what stands in the way", () => {
      check("later", said(error("undo_conflict", { tx: "01M94ZA7CEY9WBM1X4BAGD8Y5P", conflicting: ["01M94ZA7CEY9WBM1X4BAGD8Y5Q"] }), undo),
        ["This can't be undone yet", "A later change touched the same addons after it.", []])
      check("undone", said(error("undo_conflict", { tx: "01M94ZA7CEY9WBM1X4BAGD8Y5P", undone_by: "01M94ZA7CEY9WBM1X4BAGD8Y5Q" }), undo),
        ["This was already undone", "", []])
      check("history_unreadable", said(error("undo_conflict", { reason: "history_unreadable" }), undo),
        ["This can't be undone yet", "A newer omaddons recorded later changes.", []])
      check("changed_since_repair", said(error("undo_conflict", { reason: "changed_since_repair" }), undo),
        ["This can't be undone yet", "Files this repair touched changed since.", []])
      check("marker", said(error("scope_denied", { reason: "marker_mismatch", target: "retail" })),
        ["omaddons refused to write there", "Retail's folder changed during an interrupted change.", []])
      check("addons_link", said(error("scope_denied", { reason: "addons_symlinked", target: "era" })),
        ["omaddons refused to write there", "Classic Era's AddOns folder is a link to another folder.", []])
      check("marker_unnamed", said(error("scope_denied", { reason: "marker_mismatch" })),
        ["omaddons refused to write there", "The client's folder changed during an interrupted change.", []])
      check("too_new", said(error("state_too_new", { target: "retail", schema_version: 9 })),
        ["A newer omaddons changed Retail", "Update omaddons to keep managing it.", []])
      check("journal_too_new", said(error("state_too_new", { reason: "journal_too_new" })),
        ["A newer omaddons changed this", "An unfinished change was started by a newer omaddons.", []])
      check("config", said(error("state_corrupt", { path: "/home/player/.config/omaddons/config.toml", line: 4, column: 2, toml_key: "x" })),
        ["omaddons can't read one of its files", "Your config.toml has a mistake on line 4.", []])
      check("journal", said(error("state_corrupt", { reason: "journal_unreadable", tx: "01M94ZA7CEY9WBM1X4BAGD8Y5P" })),
        ["omaddons can't read one of its files", "An unfinished change can't be read.", []])
      check("state_corrupt_bare", said(error("state_corrupt", {})), ["omaddons can't read one of its files", "", []])
      check("mount", said(error("filesystem_unsupported", { reason: "wtf_is_mount_point", backup_dir: "/home/player/x" }), restore),
        ["Settings can't be restored safely on this drive",
          "Its settings folder is a separate drive. With the game closed, copy what you need from the backup's folder.", []])
      check("mount_unnamed", said(error("filesystem_unsupported", {}), restore),
        ["Settings can't be restored safely on this drive", "With the game closed, copy what you need from the backup's folder.", []])
    })

    test("internal, online_required and doctor_refused: every reason the contract lists", () => {
      check("internal", said(error("internal", { reason: "unexpected_state" })), ["omaddons hit a bug", "Nothing more was changed.", []])
      check("online_required", said(error("online_required", { fms: ["fm-caches-release-memo-stale"] })), ["This check needs the internet", "", []])
      const fix = ["omaddons", "doctor", "fix", "-t", "retail", "--only=fm-x", "--dry-run"]
      const reasons = {
        force_required: "This repair needs your go-ahead in a terminal",
        client_running: "Quit Retail first",
        filesystem_mismatch: "It would move files between drives",
        too_many_actions: "It would change too much at once",
        fixer_conflict: "Two repairs touch the same files",
        over_budget: "It would take longer than allowed",
        not_enabled: "This repair is off by default",
        edited_locally: "A file it would change was edited by hand"
      }
      // Every reason the binary's own catalog lists.
      expect(Object.keys(reasons).sort()).toEqual(fixture("contract-errors").data.error_codes.find((c) => c.code === "doctor_refused").details_schema.properties.reason.enum.slice().sort())
      for (const [reason, title] of Object.entries(reasons)) check(reason, said(error("doctor_refused", { reason }), fix), [title, "", []])
      check("doctor_refused_unknown", said(error("doctor_refused", { reason: "a_newer_reason" })), ["omaddons refused this repair", "", []])
    })

    test("what a request acted on: its argv, or a planned change's preview", () => {
      // `path` is a template's (omad-8c50i.63): an argv's own path is read from the argv.
      expect(M.askedOf({ purpose: "action", argv: install })).toEqual({ argv: install, target: "", addon: "", ref: "", path: "" })
      // A planned install from a pasted argv: the spec's argv, whose ref names the source.
      const cli = ["omaddons", "install", "-t", "era", "--", "wowi:12345"]
      const asked = M.askedOf({ purpose: "planned", argv: ["omaddons", "apply", "x"], spec: { cli } })
      expect(asked.argv).toEqual(cli)
      const network = error("network", {}, { retryable: true })
      expect(M.errorWords(network, Object.assign(ctx(), asked)).title).toBe("Couldn't reach WoWInterface")
      // A planned install from a template: its ref slot.
      const slotted = M.askedOf({ purpose: "planned", spec: { template: "install", slots: { target: "era", ref: "tukui:elvui" } } })
      expect(M.errorWords(network, Object.assign(ctx(), slotted)).title).toBe("Couldn't reach Tukui")
      // Not a ref: no source.
      expect(M.errorWords(network, Object.assign(ctx(), { ref: "DBM" })).title).toBe("Couldn't connect")
      expect(slotted.path).toBe("install")
      for (const r of [null, undefined, "x", {}]) expect(M.askedOf(r)).toEqual({ argv: null, target: "", addon: "", ref: "", path: "" })
    })

    // omad-8c50i.85: an install's template takes a ref, so the name the view showed rides
    // on its spec (Service.run's `addon`), never a slot; a slot's name wins where one is.
    test("an install names its addon by the name the view showed, its preview's and its plan's alike", () => {
      const spec = { template: "install", slots: { target: "era", ref: "gh:o/baz" }, addon: "Baz" }
      for (const purpose of ["preview", "planned"]) {
        expect([purpose, M.askedOf({ purpose: purpose, argv: ["omaddons", "apply", "x"], spec: spec }).addon]).toEqual([purpose, "Baz"])
      }
      expect(M.askedOf({ purpose: "preview", spec: { template: "pin", slots: { target: "era", addon: "Foo" }, addon: "Bar" } }).addon).toBe("Foo")
      expect(M.askedOf({ purpose: "preview", spec: { template: "install", slots: { target: "era", ref: "gh:o/baz" } } }).addon).toBe("")
      // The card's title by that name: a GitHub repository's, a WowAce slug's and a number.
      const status = M.reduceStatus(fixture("status-wrong-flavor"), NOW).targets
      const refused = fixture("install-wrong-flavor").error
      const titleOf = (ref, addon) => M.errorWords(Object.assign({}, refused, { details: Object.assign({}, refused.details, { ref: ref }) }),
        Object.assign({ targets: status }, M.askedOf({ purpose: "preview", spec: { template: "install", slots: { target: "era", ref: ref },
          addon: addon } }))).title
      expect([["gh:o/baz", "Baz"], ["wowace:bug-grabber", "BugGrabber"], ["wowi:23056", "Details!"]].map(([ref, name]) => [titleOf(ref, name), titleOf(ref)]))
        .toEqual([["Baz has no version for Classic Era", "baz has no version for Classic Era"],
          ["BugGrabber has no version for Classic Era", "bug-grabber has no version for Classic Era"],
          ["Details! has no version for Classic Era", "This addon has no version for Classic Era"]])
    })

    test("no client id, ref or URL reaches the words, and every button has its words", () => {
      for (const [title, sentence] of shown) {
        for (const text of [title, sentence]) {
          expect([text, /\b(retail|era)\b|gh:|wowi:|https?:/.test(text)]).toEqual([text, false])
        }
      }
      for (const code of Object.keys(M.ERROR_WORDS)) {
        // A code the panel never meets has no words, and its message is all there is.
        if (M.ERROR_WORDS[code] === "not met") {
          expect(M.errorWords(error(code, {}), ctx(install))).toBeNull()
          continue
        }
        const w = M.errorWords(error(code, {}, { retryable: true }), ctx(install))
        for (const b of w.buttons) expect([code, b.name, typeof b.text === "string" && b.text !== ""]).toEqual([code, b.name, true])
        // Never a blank slot: no empty title, no doubled or stray space, no "{".
        expect([code, w.title !== "" && [w.title, w.sentence].every((t) => !/\s\s|^\s|\s$|[{}]/.test(t))]).toEqual([code, true])
      }
    })

    test("a code with no words keeps its message; the other lines say the title", () => {
      expect(M.errorWords(error("a_newer_code", {}), ctx())).toBeNull()
      expect(M.failureTitle(error("a_newer_code", {}), ctx())).toBe("the CLI's own message")
      expect(M.failureTitle({ message: "no code at all" }, ctx())).toBe("no code at all")
      expect(M.failureTitle(error("locked", {}), ctx())).toBe("omaddons is busy")
      // A failed result: the title, with the request's argv and the clients.
      const failed = { schema_version: "1.0", tool_version: "0.1.0", ok: false, command: "update", exit_code: 4,
        error: error("game_running", { reason: "policy_refuse", target: "retail" }) }
      expect(M.resultLine(failed, { HOME: "/home/player" }, targets, { argv: update })).toBe("Your settings allow no changes while Retail runs")
      // A planned change's `apply <id>` names nothing: what its preview named does.
      const loaded = Object.assign({}, failed, { error: error("game_running", { reason: "loaded_toc", target: "retail", ops: [{ folder: "DBM-Core" }] }) })
      const planned = M.askedOf({ purpose: "planned", argv: ["omaddons", "apply", "01M94ZA7CEY9WBM1X4BAGD8Y5P"],
        spec: { template: "remove", slots: { target: "retail", addon: "DBM" } } })
      expect(planned).toEqual({ argv: null, target: "retail", addon: "DBM", ref: "", path: "remove" })
      expect(M.resultLine(loaded, null, targets, planned)).toBe("Quit Retail first: DBM is loaded")
      expect(M.resultLine(loaded, null, targets, M.askedOf({ purpose: "planned", argv: ["omaddons", "apply", "x"] })))
        .toBe("Quit Retail first: DBM-Core is loaded")
      expect(M.resultLine(Object.assign({}, failed, { error: error("a_newer_code", {}) }), null, targets)).toBe("the CLI's own message")
      // A partial result: "{addon}: {title}" for its first failed item.
      const partial = JSON.parse(JSON.stringify(fixture("update")))
      partial.partial = true
      const item = partial.data.targets[0].items[0]
      item.status = "failed"
      item.name = "Plater"
      item.error = error("game_running", { reason: "loaded_toc" })
      const client = partial.data.targets[0].target.id
      const name = targets.find((t) => t.id === client)
      expect(M.resultLine(partial, null, targets)).toBe("Updated 3 of 4; Plater: Quit " + (name ? name.displayName : "the game") + " first: Plater is loaded")
      // An undo's and a backup's partial lines too.
      const shape = { schema_version: "1.0", tool_version: "0.1.0", ok: true, partial: true }
      const undo = { ...shape, command: "undo", data: { reverted: { kind: "update" }, transactions: [
        { target: { id: "era" }, status: "undone", error: null },
        { target: { id: "retail" }, status: "failed", error: error("locked", {}) }] } }
      expect(M.resultLine(undo, null, targets)).toBe("Undid the update on Classic Era; not on Retail: omaddons is busy")
      const backup = { ...shape, command: "backup create", data: { targets: [
        { target: { id: "era" }, backup: { id: "01M" }, error: null },
        { target: { id: "retail" }, backup: null, error: error("io", { path: "/home/player/x" }) }] } }
      expect(M.resultLine(backup, { HOME: "/home/player" }, targets)).toBe("Backed up Classic Era; Retail failed: Couldn't read or write a file")
    })
  })

  test("plan sheets and stale banners", () => {
    const targets = [{ id: "era", key: "", displayName: "Classic Era" }, { id: "retail", key: "", displayName: "Retail" }]
    // A plan path previews through its approval (previewDecision); confirmSheet reads
    // the command's own data.
    // An undo without History's line names the change, its clients and each folder it
    // moves (omad-8c50i.65's fallback).
    expect(M.dialogText(M.confirmSheet("undo", fixture("undo-preview"), CONTEXT, targets))).toBe([
      "Undo the update on Classic Era and Retail?",
      "This puts Classic Era and Retail back as they were before the update.",
      // Each folder it puts back on any client, once (omad-8c50i.82).
      "Puts back the folder Bar as it was.", "Puts back the folder Foo as it was.",
      "Updates, automatic ones too, then pass over Bar v2 and Foo v2 until a newer release comes out, or until you choose Offer again on their rows in Updates.",
      "Details:",
      "Undoes the change. Redo, in History, makes it again.",
      // Each transaction's own folders, under its client (omad-8c50i.82).
      "On Classic Era: its part of the change.", "Puts back the folder Bar as it was.", "Puts back the folder Foo as it was.",
      "Updates then pass over Bar v2.", "Updates then pass over Foo v2.",
      "On Retail: its part of the change.", "Puts back the folder Bar as it was.", "Puts back the folder Foo as it was.",
      "Updates then pass over Bar v2.", "Updates then pass over Foo v2."].join("\n"))
    // An older binary's envelope names the first transaction's folders alone: under its
    // client, and none in the summary, as before.
    const older = JSON.parse(JSON.stringify(fixture("undo-preview")))
    older.data.transactions.forEach((t) => { delete t.folders; delete t.saved_variables })
    expect(M.dialogText(M.confirmSheet("undo", older, CONTEXT, targets))).toBe([
      "Undo the update on Classic Era and Retail?",
      "This puts Classic Era and Retail back as they were before the update.",
      "Updates, automatic ones too, then pass over Bar v2 and Foo v2 until a newer release comes out, or until you choose Offer again on their rows in Updates.",
      "Details:",
      "Undoes the change. Redo, in History, makes it again.",
      "On Classic Era: its part of the change.", "Puts back the folder Bar as it was.", "Puts back the folder Foo as it was.",
      "Updates then pass over Bar v2.", "Updates then pass over Foo v2.",
      "On Retail: its part of the change.", "Updates then pass over Bar v2.", "Updates then pass over Foo v2."].join("\n"))
    // An id no client has is shown as it is.
    expect(M.confirmSheet("undo", fixture("undo-preview")).title).toBe("Undo the update on era and retail?")
    expect(M.staleText(fixture("remove-stale"))).toBe("Changed since you looked: the command is different; another change landed on a client; "
      + "a newer version came out, or the change is different now; files it would change were changed. Nothing ran; here is what would happen now.")
    // The undo of a whole restore says it reverts the play since, and that comes first.
    const shape = { schema_version: "1.0", tool_version: "0.1.0", ok: true }
    const undoRestore = { ...shape, command: "undo", data: { reverted: { kind: "restore", at: "2026-10-22T20:46:00Z" },
      transactions: [{ target: { id: "retail" } }], folders: { restored: [], removed: [] }, changed_since: 3 } }
    const reverts = M.confirmSheet("undo", undoRestore, CONTEXT, targets)
    expect(reverts.title).toBe("Undo the restore on Retail?")
    expect(reverts.effects.map((e) => [e.severity, e.text])).toEqual([
      ["urgent", "Also undoes every play session since the restore: 3 files the game changed (undo data keeps them)."]])
    // Details says it too, in the same words (omad-8c50i.65), beside what the approval
    // names; with nothing else to say there are none (omad-8c50i.88).
    expect(reverts.details).toEqual([])
    const named = { ...undoRestore, data: { ...undoRestore.data, approval: { routine: false, reasons: ["destructive"], selection: [], scope: {} } } }
    expect(M.confirmSheet("undo", named, CONTEXT, targets).details.map((e) => e.text)).toEqual(["Undoes the change. Redo, in History, makes it again.",
      "Also undoes every play session since the restore: 3 files the game changed (undo data keeps them)."])
    const uncounted = { ...undoRestore, data: { ...undoRestore.data, changed_since: null } }
    expect(M.confirmSheet("undo", uncounted).effects.map((e) => e.text))
      .toEqual(["Also undoes every play session since the restore (the files it changed can't be counted)."])
    // An undo of an undo is a redo: without History's lines, the change on its client.
    const redo = { ...undoRestore, data: { ...undoRestore.data, reverted: { kind: "undo", at: "" }, changed_since: 0 } }
    expect([M.confirmSheet("undo", redo).title, M.confirmSheet("undo", redo).lead, M.confirmSheet("undo", redo).confirmLabel])
      .toEqual(["Redo the change on retail?", "This puts retail back as it was before the undo.", "Redo the change"])
    // Forgetting a client says what it does, never "0 addons", and is destructive.
    const rm = { ...shape, command: "targets rm", data: { id: "wotlk", managed_addons: 2, was_default: false, dry_run: true } }
    const forget = M.confirmSheet("targets_rm", rm, CONTEXT, [{ id: "wotlk", key: "", displayName: "Wrath 3.3.5a private server" }])
    expect([forget.title, forget.confirmLabel, forget.destructive, forget.glyph, M.dialogText(forget)]).toEqual([
      "Forget Wrath 3.3.5a private server?", "Forget Wrath 3.3.5a private server", true, 0xF01B4,
      "Forget Wrath 3.3.5a private server?\nThis takes Wrath 3.3.5a private server off omaddons' list of clients. Nothing in its folder is touched.\n"
        + "Details:\nomaddons keeps its record of 2 managed addons."])
    expect(M.dialogText(M.confirmSheet("targets_rm", { ...rm, data: { ...rm.data, managed_addons: 0 } })))
      .toBe("Forget wotlk?\nThis takes wotlk off omaddons' list of clients. Nothing in its folder is touched.")
    // A preview that failed says so, and lists nothing.
    expect(M.confirmSheet("remove", { ...shape, ok: false, command: "remove", exit_code: 4, error: { code: "game_running", message: "x" } }).title)
      .toBe("omaddons couldn't say what this would do")
  })

  test("only https links to known hosts open", () => {
    expect(M.isSafeUrl("https://github.com/o/r")).toBe(true)
    expect(M.isSafeUrl("https://www.wowinterface.com/downloads/info1.html")).toBe(true)
    expect(M.isSafeUrl("https://tukui.org/elvui")).toBe(true)
    // Every shape of `info`'s `about.homepage` (src/sources/about.rs, Project::homepage).
    for (const url of ["https://github.com/WeakAuras/WeakAuras2", "https://www.wowinterface.com/downloads/info7032",
      "https://tukui.org/elvui", "https://www.wowace.com/projects/bug-grabber"]) {
      expect([url, M.isSafeUrl(url)]).toEqual([url, true])
    }
    for (const url of ["http://github.com/o/r", "https://github.com.evil.example/x", "https://user@github.com/x",
      "https://github.com:8443/x", "javascript:alert(1)", "https://evil.example/https://github.com", "", null]) {
      expect([url, M.isSafeUrl(url)]).toEqual([url, false])
    }
  })
})

// ------------------------------------------------- the plan runner (G1, M4-D28)

const KEY_RETAIL = "01M8Q2RRRRRRRRRRRRRRRRRRRR"
const KEY_ERA = "01M8Q2EEEEEEEEEEEEEEEEEEEE"

// A synthetic envelope of `command` (update unless `extra` says otherwise).
function envOf(data, commands, extra) {
  return Object.assign({ ok: true, schema_version: "1.0", tool_version: "0.1.0", command: "update", exit_code: 0, partial: false,
    data: data, warnings: [], commands: commands || [] }, extra || {})
}

// The `commands[]` entry a dry run offers to run its plan.
function offer(id, extra) {
  return Object.assign({ action: "apply", command: "omaddons apply " + id, argv: ["omaddons", "apply", id], destructive: false }, extra || {})
}

// A selection item as the CLI writes it (Foo v1 → v2 on retail).
function item(fields) {
  return Object.assign({ target_key: KEY_RETAIL, target_id: "retail", addon: "Foo", source: "github", channel: "stable",
    release_id: "gh:o/foo@v2", asset: "Foo-v2.zip", from_version: "v1", to_version: "v2", op: "update",
    fields: [], tx: null, backup: null }, fields || {})
}

// The same item as the view showed it (shownOf's fields).
function shownItem(fields) {
  const out = Object.assign({}, item(fields))
  for (const key of ["op", "fields", "tx", "backup"]) delete out[key]
  return out
}

// The item approvalOf keeps.
function kept(fields) {
  const out = Object.assign({}, item(fields))
  for (const key of ["fields", "tx", "backup"]) delete out[key]
  return out
}

function scopeOf(fields) {
  return Object.assign({ dependencies_added: [], folders_removed: [], local_changes_replaced: { count: 0, folders: [] },
    source_changed: [], while_running: false }, fields || {})
}

function approvalWith(selection, extra) {
  return Object.assign({ routine: true, reasons: [], selection: selection, scope: scopeOf() }, extra || {})
}

// A storable dry run that stored plan PLAN_ID.
function previewOf(selection, extra, commands, data) {
  return envOf(Object.assign({ dry_run: true, plan_id: PLAN_ID, plan_expires_at: "2100-01-02T00:00:00Z", approval: approvalWith(selection, extra) }, data || {}),
    commands || [offer(PLAN_ID)])
}

// Each case as `[case, value]`, so a failure names it and shows both values.
function table(cases, run) {
  for (const [name, input, expected] of cases) expect([name, run(input)]).toEqual([name, expected])
}

describe("approvalOf", () => {
  test("the table", () => {
    table([
      ["well_formed", approvalWith([item({ asset: "" })]),
        { routine: true, reasons: [], selection: [kept({ asset: null })], scope: scopeOf() }],
      ["routine_with_a_reason", { routine: true, reasons: ["force"], selection: [], scope: {} },
        { routine: false, reasons: ["force"], selection: [], scope: {} }],
      ["routine_not_boolean", approvalWith([], { routine: "true" }), null],
      ["reasons_not_array", approvalWith([], { reasons: "force" }), null],
      ["reason_not_string", approvalWith([], { reasons: [3] }), null],
      ["selection_item_null", approvalWith([null]), null],
      ["selection_item_array", approvalWith([[]]), null],
      ["scope_missing", { routine: true, reasons: [], selection: [] }, { routine: true, reasons: [], selection: [], scope: {} }],
      ["not_an_object", "routine", null],
    ], M.approvalOf)
  })
})

describe("planFrom", () => {
  const withId = (id) => previewOf([item()], {}, [offer(id)], { plan_id: id })

  test("the table", () => {
    const plan = (extra) => Object.assign({ planId: PLAN_ID, argv: ["omaddons", "apply", PLAN_ID], destructive: false,
      expiresAt: "2100-01-02T00:00:00Z", approval: M.approvalOf(approvalWith([item()])) }, extra || {})
    const failed = Object.assign(previewOf([item()]), { ok: false, error: { code: "network" } })
    const noApproval = previewOf([item()])
    delete noApproval.data.approval
    table([
      ["offer_matches", previewOf([item()]), plan()],
      ["offer_destructive", previewOf([item()], {}, [offer(PLAN_ID, { destructive: true })]), plan({ destructive: true })],
      ["plan_id_null", previewOf([item()], {}, [offer(PLAN_ID)], { plan_id: null }), null],
      ["plan_id_json", withId("--json"), null],
      ["plan_id_target", withId("-t"), null],
      ["plan_id_path", withId("../x"), null],
      ["plan_id_lower_case", withId(PLAN_ID.toLowerCase()), null],
      ["plan_id_25_characters", withId(PLAN_ID.slice(1)), null],
      ["offer_for_another_id", previewOf([item()], {}, [offer("01M8Q2YYYYYYYYYYYYYYYYYYYY")]), null],
      ["two_offers", previewOf([item()], {}, [offer(PLAN_ID), offer(PLAN_ID)]), null],
      ["offer_with_extra_argument", previewOf([item()], {}, [offer(PLAN_ID, { argv: ["omaddons", "apply", PLAN_ID, "--dry-run"] })]), null],
      ["offer_not_omaddons", previewOf([item()], {}, [offer(PLAN_ID, { argv: ["/bin/omaddons", "apply", PLAN_ID] })]), null],
      ["offer_action_not_apply", previewOf([item()], {}, [offer(PLAN_ID, { action: "undo" })]), null],
      ["envelope_failed", failed, null],
      ["approval_missing", noApproval, null],
      ["approval_malformed", previewOf([item()], { routine: null }), null],
    ], M.planFrom)
  })

  test("the plan's argv is a copy", () => {
    const env = previewOf([item()])
    const plan = M.planFrom(env)
    plan.argv.push("--force")
    expect(env.commands[0].argv).toEqual(["omaddons", "apply", PLAN_ID])
  })
})

describe("requestedItems", () => {
  test("the table", () => {
    const lib = item({ addon: "LibFoo", op: "install", from_version: null })
    const withDeps = (deps) => M.approvalOf(approvalWith([item(), lib], { routine: false, reasons: ["dependency_added"], scope: scopeOf({ dependencies_added: deps }) }))
    table([
      ["string_dependency_dropped", withDeps(["LibFoo"]), [kept()]],
      ["object_dependency_dropped", withDeps([{ addon: "LibFoo" }, { name: "Foo" }]), []],
      ["case_differs_still_dropped", withDeps(["libfoo"]), [kept()]],
      ["no_dependencies_unchanged", withDeps([]), [kept(), M.approvalOf(approvalWith([lib])).selection[0]]],
    ], M.requestedItems)
  })
})

describe("selectionMatches", () => {
  test("the table", () => {
    const bar = { addon: "Bar", release_id: "gh:o/bar@v2", asset: "Bar-v2.zip" }
    const cases = [
      ["equal_one_item", [shownItem()], [kept()], true],
      ["equal_two_items_other_order", [shownItem(), shownItem(bar)], [kept(bar), kept()], true],
      ["addon_case_differs", [shownItem({ addon: "foo" })], [kept()], true],
      ["to_version_moved", [shownItem()], [kept({ to_version: "v3" })], false],
      ["from_version_moved", [shownItem()], [kept({ from_version: "v0" })], false],
      ["item_added", [shownItem()], [kept(), kept(bar)], false],
      ["item_dropped", [shownItem(), shownItem(bar)], [kept()], false],
      ["another_client_key", [shownItem()], [kept({ target_key: KEY_ERA })], false],
      ["same_versions_other_source", [shownItem()], [kept({ source: "wowi" })], false],
      ["same_versions_other_asset", [shownItem()], [kept({ asset: "Foo-retail.zip" })], false],
      ["same_versions_other_release_id", [shownItem()], [kept({ release_id: "gh:o/foo@v2-hotfix" })], false],
      ["other_channel", [shownItem()], [kept({ channel: "beta" })], false],
      ["duplicate_shown_key", [shownItem(), shownItem()], [kept(), kept(bar)], false],
      ["duplicate_selection_key", [shownItem(), shownItem(bar)], [kept(), kept()], false],
      ["empty_shown", [], [kept()], false],
      ["empty_both", [], [], false],
      ["not_arrays", null, [kept()], false],
    ]
    // Missing evidence is never equality: each match field missing on either side.
    for (const field of M.MATCH_FIELDS) {
      cases.push(["missing_on_row_" + field, [shownItem({ [field]: null })], [kept()], false])
      cases.push(["missing_on_plan_" + field, [shownItem()], [kept({ [field]: null })], false])
    }
    cases.push(["missing_on_row_asset_empty", [shownItem({ asset: "" })], [kept()], false])
    expect(M.MATCH_FIELDS.length).toBe(8)
    for (const [name, shown, selection, expected] of cases) expect([name, M.selectionMatches(shown, selection)]).toEqual([name, expected])
  })
})

describe("changeLines", () => {
  test("the table", () => {
    const bar = { addon: "Bar", target_key: KEY_ERA, target_id: "era", release_id: "gh:o/bar@v2", asset: "Bar-v2.zip" }
    const cases = [
      ["to_version", [shownItem()], [kept({ to_version: "v3", release_id: "gh:o/foo@v3", asset: "Foo-v3.zip" })], ["Foo v3 is now the newest"]],
      ["release_id", [shownItem()], [kept({ release_id: "gh:o/foo@v2-hotfix" })], ["Foo v2 is another release now"]],
      ["asset", [shownItem()], [kept({ asset: "Foo-retail.zip" })], ["Foo v2 comes in another file now (Foo-retail.zip)"]],
      ["source", [shownItem()], [kept({ source: "wowi" })], ["Foo comes from wowi now"]],
      ["channel", [shownItem()], [kept({ channel: "beta" })], ["Foo follows beta now"]],
      ["from_version", [shownItem()], [kept({ from_version: "v0" })], ["Foo on retail is at v0 now"]],
      ["missing_on_row", [shownItem({ release_id: null, asset: null })], [kept()], ["the view did not show Foo's release id and asset"]],
      // In the glossary's words (§6.3, omad-8c50i.24): never "preview".
      ["missing_on_plan", [shownItem()], [kept({ source: null })], ["omaddons did not say Foo's source"]],
      ["added", [shownItem()], [kept(), kept(bar)], ["Also: Update Bar v1 → v2 on era (not in the view)"]],
      ["dropped", [shownItem(), shownItem(bar)], [kept()], ["Bar on era is no longer part of it"]],
      ["equal", [shownItem()], [kept()], []],
    ]
    for (const [name, shown, selection, expected] of cases) expect([name, M.changeLines(shown, selection)]).toEqual([name, expected])
  })

  test("the heading", () => {
    table([
      ["heading_caps_at_three", ["a", "b", "c", "d", "e"], "Changed since you looked: a; b; c; and 2 more"],
      ["heading_three", ["a", "b", "c"], "Changed since you looked: a; b; c"],
      ["heading_one", ["Foo v3 is now the newest"], "Changed since you looked: Foo v3 is now the newest"],
      ["heading_none", [], "Changed since you looked"],
    ], M.changeHeading)
  })
})

// The clients the plan sheet tests name: Retail by its key, Classic Era running.
const SHEET_TARGETS = [{ id: "retail", key: KEY_RETAIL, displayName: "Retail", running: false },
  { id: "era", key: KEY_ERA, displayName: "Classic Era", running: true }]

describe("copy", () => {
  test("the table", () => {
    table([
      ["slots", ["sheet.title.update.one", { addon: "DBM", client: "Retail" }], "Update DBM on Retail?"],
      ["pair_one", ["sheet.item.remove", { n: 1, version: "v1" }], "v1 (1 folder)"],
      ["pair_other", ["sheet.item.remove", { n: 3, version: "v1" }], "v1 (3 folders)"],
      ["pair_zero_is_other", ["sheet.item.remove", { n: 0, version: "" }], " (0 folders)"],
      ["missing_slot_is_empty", ["sheet.title.forget", {}], "Forget ?"],
      ["null_slot_is_empty", ["sheet.title.forget", { client: null }], "Forget ?"],
      ["no_slots", ["sheet.cancel", undefined], "Cancel"],
      ["unknown_id_shows_itself", ["sheet.no.such.id", {}], "sheet.no.such.id"],
    ], (args) => M.copy(args[0], args[1]))
    table([["s", "WeakAuras", "WeakAuras'"], ["no_s", "Retail", "Retail's"], ["capital_s", "DBMS", "DBMS'"], ["empty", "", ""]],
      M.possessive)
  })

  test("every template's slots are named in snake case, and every pair has both forms", () => {
    for (const [id, entry] of Object.entries(M.COPY)) {
      const forms = typeof entry === "string" ? [entry] : [entry.one, entry.other]
      expect([id, forms.every((f) => typeof f === "string" && f !== "")]).toEqual([id, true])
      for (const form of forms) expect([id, (form.match(/\{[^}]*\}/g) || []).every((s) => /^\{[a-z_]+\}$/.test(s))]).toEqual([id, true])
    }
  })
})

describe("selectionItem", () => {
  test("the table", () => {
    const pick = (i) => [i.client, i.name, i.detail, i.text]
    table([
      ["update", [kept(), {}], ["Retail", "Foo", "v1 → v2", "Foo v1 → v2"]],
      ["update_same_version", [kept({ to_version: "v1" }), {}], ["Retail", "Foo", "v1", "Foo v1"]],
      ["install", [kept({ op: "install", addon: "WeakAuras", target_key: KEY_ERA, target_id: "era", from_version: null, to_version: "5.22.1" }), {}],
        ["Classic Era", "WeakAuras", "5.22.1 (new)", "WeakAuras 5.22.1 (new)"]],
      ["install_no_version", [kept({ op: "install", from_version: null, to_version: null }), {}], ["Retail", "Foo", "(new)", "Foo (new)"]],
      ["remove_with_folders", [kept({ op: "remove", addon: "Baz", to_version: null }), { baz: 2 }], ["Retail", "Baz", "v1 (2 folders)", "Baz v1 (2 folders)"]],
      ["remove_one_folder", [kept({ op: "remove", addon: "Baz", to_version: null }), { baz: 1 }], ["Retail", "Baz", "v1 (1 folder)", "Baz v1 (1 folder)"]],
      ["remove_unknown_folders", [kept({ op: "remove", addon: "Baz", to_version: null }), {}], ["Retail", "Baz", "v1", "Baz v1"]],
      ["edit", [Object.assign(kept({ op: "edit" }), { fields: ["any_flavor", "channel"] }), {}], ["Retail", "Foo", "changes its any flavor and channel", "Foo changes its any flavor and channel"]],
      ["adopt", [kept({ op: "adopt", from_version: null }), {}], ["Retail", "Foo", "v2", "Foo v2"]],
      // A client the view does not know shows by its id; one that names neither, as nothing.
      ["unknown_client", [kept({ target_key: "01M8Q2XXXXXXXXXXXXXXXXXXXX", target_id: "ptr" }), {}], ["ptr", "Foo", "v1 → v2", "Foo v1 → v2"]],
      ["no_versions", [kept({ from_version: null, to_version: null }), {}], ["Retail", "Foo", "", "Foo"]],
    ], (args) => pick(M.selectionItem(args[0], SHEET_TARGETS, args[1])))
  })
})

describe("reasonEffects", () => {
  // `reasons` for the one item `items` (or none), each effect as `[kind, severity, text]`.
  const effects = (reasons, scope, items, data) => {
    const approval = { routine: false, reasons: reasons, selection: items || [kept()], scope: scope || scopeOf() }
    const sheetItems = (items || [kept()]).map((i) => M.selectionItem(i, SHEET_TARGETS, {}))
    return M.reasonEffects(approval, sheetItems, SHEET_TARGETS, data || {}).map((e) => [e.kind, e.severity, e.text])
  }
  const lib = kept({ op: "install", addon: "LibFoo", from_version: null, to_version: "1.0" })
  const two = [kept(), kept({ addon: "Bar" })]

  test("the table", () => {
    const cases = [
      // Several addons asked for: which one needs it is not said, so none is named.
      ["dependency_added_for_several_addons", effects(["dependency_added"], scopeOf({ dependencies_added: ["LibFoo"] }), two.concat([lib])),
        [["dependency_added", "normal", "Also installs LibFoo 1.0, a new dependency."]]],
      ["dependency_added_names_its_addon", (() => {
        const approval = { routine: false, reasons: ["dependency_added"], selection: [kept(), lib], scope: scopeOf({ dependencies_added: ["LibFoo"] }) }
        return M.reasonEffects(approval, [M.selectionItem(kept(), SHEET_TARGETS, {})], SHEET_TARGETS, {}).map((e) => e.text)
      })(), ["Also installs LibFoo 1.0, which Foo needs."]],
      ["dependency_added_version_from_scope", effects(["dependency_added"], scopeOf({ dependencies_added: [{ addon: "LibFoo", version: "1.2" }] }), two),
        [["dependency_added", "normal", "Also installs LibFoo 1.2, a new dependency."]]],
      ["dependency_added_unnamed", effects(["dependency_added"]), [["dependency_added", "normal", "Also installs a new dependency."]]],
      ["folders_removed", effects(["folders_removed"], scopeOf({ folders_removed: ["Foo_Options", { folder: "Foo_Extra" }] })),
        [["folders_removed", "urgent", "Removes the folder Foo_Options. Undo brings it back."],
          ["folders_removed", "urgent", "Removes the folder Foo_Extra. Undo brings it back."]]],
      ["folders_removed_unnamed", effects(["folders_removed"]), [["folders_removed", "urgent", "Removes folders. Undo brings them back."]]],
      ["local_changes_replaced_two_folders", effects(["local_changes_replaced"], scopeOf({ local_changes_replaced: { count: 3, folders: ["DBM-Core", "DBM-GUI"] } })),
        [["local_changes_replaced", "urgent", "Replaces 3 files you changed in DBM-Core and DBM-GUI. Undo brings them back."]]],
      ["local_changes_replaced_one", effects(["local_changes_replaced"], scopeOf({ local_changes_replaced: { count: 1, folders: ["Foo"] } })),
        [["local_changes_replaced", "urgent", "Replaces 1 file you changed in Foo. Undo brings it back."]]],
      ["local_changes_replaced_no_folders", effects(["local_changes_replaced"], scopeOf({ local_changes_replaced: { count: 2, folders: [] } })),
        [["local_changes_replaced", "urgent", "Replaces 2 files you changed. Undo brings them back."]]],
      ["local_changes_replaced_uncounted", effects(["local_changes_replaced"]),
        [["local_changes_replaced", "urgent", "Replaces files you changed. Undo brings them back."]]],
      ["source_changed", effects(["source_changed"], scopeOf({ source_changed: ["Foo", { addon: "Baz" }] }), [kept({ source: "wowi" })]),
        [["source_changed", "normal", "Foo will come from WoWInterface now."], ["source_changed", "normal", "Baz will come from another source now."]]],
      ["source_changed_unnamed", effects(["source_changed"]), [["source_changed", "normal", "An addon here will come from another source now."]]],
      ["channel_changed", effects(["channel_changed"], scopeOf(), [kept({ channel: "beta" })]), [["channel_changed", "normal", "Foo switches to beta releases."]]],
      ["channel_changed_two_addons", effects(["channel_changed"], scopeOf(), two), [["channel_changed", "normal", "An addon here switches to another release channel."]]],
      ["while_running_names_the_running_client", effects(["while_running"], scopeOf({ while_running: true }), [kept({ target_key: KEY_ERA, target_id: "era" })]),
        [["while_running", "normal", "Classic Era is running: then /reload in game."]]],
      ["while_running_restart", effects(["while_running"], scopeOf({ while_running: true }), [kept({ target_key: KEY_ERA, target_id: "era" })], { reload_required: "restart" }),
        [["while_running", "normal", "Classic Era is running: then restart the game."]]],
      ["while_running_unknown_client", effects(["while_running"], scopeOf({ while_running: true })),
        [["while_running", "normal", "The game is running: then /reload in game."]]],
      ["reinstall", effects(["reinstall"]), [["reinstall", "normal", "Puts back Foo's files exactly as released."]]],
      ["reinstall_two", effects(["reinstall"], scopeOf(), two), [["reinstall", "normal", "Puts back the files exactly as released."]]],
      ["force", effects(["force"]), [["force", "urgent", "Takes over folders another addon owns."]]],
      ["downgrade", effects(["downgrade"], scopeOf(), [kept({ from_version: "v2", to_version: "v1" })]),
        [["downgrade", "normal", "Goes back to an older version (v2 → v1)."]]],
      ["downgrade_two", effects(["downgrade"], scopeOf(), two), [["downgrade", "normal", "Goes back to an older version."]]],
      // The title's verb and the urgent button say it: no line.
      ["destructive", effects(["destructive"]), []],
      ["unknown_reason", effects(["some_new_thing"]), [["note", "normal", "Also: some new thing."]]],
      ["no_approval", M.reasonEffects(null, [], [], {}), []],
    ]
    for (const [name, got, expected] of cases) expect([name, got]).toEqual([name, expected])
  })

  test("every effect kind has a glyph, and the urgent ones are the costly ones", () => {
    for (const kind of M.SHEET_URGENT) expect([kind, typeof M.SHEET_GLYPHS[kind]]).toEqual([kind, "number"])
    // `played`: an undo puts back addon settings the game changed since (omad-8c50i.65).
    // `any_flavor`: an install its client's rules refuse, made anyway (omad-8c50i.71).
    expect(M.SHEET_URGENT.slice().sort()).toEqual(["any_flavor", "changed_since", "folders_removed", "force", "local_changes_replaced", "played",
      "restore_scope", "still_required"])
  })
})

describe("previewDecision", () => {
  // A decision as the table compares it: its plan sheet as text, with its verb and
  // whether it is destructive.
  const pick = (d) => ({ kind: d.kind, heading: d.heading, text: M.dialogText(d.sheet), confirm: d.sheet ? d.sheet.confirmLabel : "",
    destructive: d.sheet ? d.sheet.destructive : false, line: d.line, fixText: d.fixText, planId: d.plan ? d.plan.planId : null })
  const decision = (fields) => Object.assign({ kind: "dialog", heading: "", text: "", confirm: "", destructive: false, line: "", fixText: "",
    planId: PLAN_ID }, fields)
  const update = (text, extra) => decision(Object.assign({ text: text, confirm: "Update Foo" }, extra || {}))
  const refused = (line, fixText) => decision({ kind: "refuse", line: line, fixText: fixText || "", planId: null })
  const match = (shown, extra) => Object.assign({ mode: "match", shown: shown, again: false, path: "update" }, extra || {})
  const nothing = previewOf([], {}, [], { plan_id: null, plan_expires_at: null })
  const notStored = previewOf([item()], {}, [], { plan_id: null, plan_expires_at: null })
  notStored.warnings = [{ code: "plan_not_stored", message: "the plan store is full", fix: "previews are kept again as plans expire", fix_argv: null }]
  const noApproval = previewOf([item()])
  delete noApproval.data.approval
  const lib = item({ addon: "LibFoo", op: "install", from_version: null, to_version: "1.0", release_id: "gh:o/libfoo@1.0", asset: "LibFoo.zip" })
  const withDependency = previewOf([item(), lib], { routine: false, reasons: ["dependency_added"], scope: scopeOf({ dependencies_added: ["LibFoo"] }) })
  const removal = previewOf([item({ op: "remove", addon: "Baz", to_version: null, release_id: null, asset: null })],
    { routine: false, reasons: ["folders_removed", "destructive"], scope: scopeOf({ folders_removed: ["Baz"] }) },
    [offer(PLAN_ID, { destructive: true })], { target: { id: "retail" }, items: [{ name: "Baz", version: "v1", folders: ["Baz"] }] })
  removal.command = "remove"
  const fooUpdate = "Update Foo on retail?\nThis updates Foo on retail from v1 to v2."

  test("the table", () => {
    const cases = [
      ["failed_envelope", match([shownItem()]), Object.assign(previewOf([item()]), { ok: false }), decision({ kind: "failed", planId: null })],
      ["no_approval", match([shownItem()]), noApproval, refused(M.copy("decision.unknown"))],
      // Nothing to do says nothing (omad-vqkd): the view refreshes.
      ["nothing_to_do_match", match([shownItem()]), nothing, decision({ kind: "refresh", line: "", planId: null })],
      ["nothing_to_do_confirm", { mode: "confirm", path: "remove" }, nothing, decision({ kind: "refresh", line: "", planId: null })],
      ["not_stored", match([shownItem()]), notStored, refused(M.copy("decision.not_kept"), "previews are kept again as plans expire")],
      ["offer_mismatch", match([shownItem()]), previewOf([item()], {}, [offer("01M8Q2YYYYYYYYYYYYYYYYYYYY")]), refused(M.copy("decision.no_offer"))],
      ["confirm", { mode: "confirm", path: "remove" }, removal, decision({
        text: "Remove Baz from retail?\nThis removes Baz v1 and its folder from retail. Undo brings it back.\n"
          + "Details:\nRemoves the folder Baz. Undo brings it back.", confirm: "Remove Baz", destructive: true })],
      ["match_equal_routine", match([shownItem()]), previewOf([item()]), decision({ kind: "direct" })],
      // The dependency it adds is an effect, never an item.
      ["match_equal_not_routine", match([shownItem()]), withDependency, update(fooUpdate + "\nAlso installs LibFoo 1.0, which Foo needs.")],
      ["match_different", match([shownItem()]), previewOf([item({ to_version: "v3", release_id: "gh:o/foo@v3", asset: "Foo-v3.zip" })]), update(
        "Update Foo on retail?\nChanged since you looked: Foo v3 is now the newest\nThis updates Foo on retail from v1 to v3.",
        { heading: "Changed since you looked: Foo v3 is now the newest" })],
      ["match_empty_shown", match([]), previewOf([item()]), update(fooUpdate)],
      ["match_no_shown", { mode: "match", path: "update" }, previewOf([item()]), update(fooUpdate)],
      ["match_equal_routine_again", match([shownItem()], { again: true }), previewOf([item()]), update(fooUpdate)],
      // The offer's own `destructive` makes the verb urgent; the path table never does.
      ["match_equal_routine_destructive_offer", match([shownItem()]), previewOf([item()], {}, [offer(PLAN_ID, { destructive: true })]),
        update(fooUpdate, { destructive: true })],
      ["unknown_mode_is_never_direct", { mode: "auto", shown: [shownItem()], path: "update" }, previewOf([item()]), update(fooUpdate)],
    ]
    for (const [name, spec, env, expected] of cases) expect([name, pick(M.previewDecision(spec, env))]).toEqual([name, expected])
  })

  test("the sheet names clients by their player names and groups items by client", () => {
    const era = (fields) => item(Object.assign({ target_key: KEY_ERA, target_id: "era" }, fields))
    const two = previewOf([era(), era({ addon: "Bar", release_id: "gh:o/bar@v2", asset: "Bar-v2.zip" }), item({ addon: "Bar", release_id: "gh:o/bar@v2", asset: "Bar-v2.zip" })],
      { routine: false, reasons: ["while_running"], scope: scopeOf({ while_running: true }) })
    const sheet = M.previewDecision(Object.assign(match([]), { targets: SHEET_TARGETS }), two).sheet
    expect([sheet.title, sheet.confirmLabel]).toEqual(["Update 3 addons on 2 clients?", "Update 3"])
    expect(sheet.items.map((i) => [i.header, i.text])).toEqual([["Classic Era", "Foo v1 → v2"], ["", "Bar v1 → v2"], ["Retail", "Bar v1 → v2"]])
    expect(sheet.effects.map((e) => e.text)).toEqual(["Classic Era is running: then /reload in game."])
    // One client: no header, its name in the title.
    const one = M.previewDecision(Object.assign(match([]), { targets: SHEET_TARGETS }), previewOf([item(), item({ addon: "Bar" })])).sheet
    expect([one.title, one.items.map((i) => i.header)]).toEqual(["Update 2 addons on Retail?", ["", ""]])
  })

  test("the item list has no cap", () => {
    const forty = Array.from({ length: 40 }, (_, i) => item({ addon: "Addon" + String(i).padStart(2, "0"), release_id: "gh:o/a" + i + "@v2" }))
    const sheet = M.previewDecision(match([]), previewOf(forty)).sheet
    expect([sheet.items.length, sheet.items[39].text, sheet.title, sheet.lead]).toEqual([40, "Addon39 v1 → v2", "Update 40 addons on retail?",
      "This updates 40 addons on retail."])
    expect(M.dialogText(sheet).split("\n").length).toBe(42)
  })

  test("a reinstall is a repair of files, and the costly effects come first", () => {
    const reinstall = previewOf([item({ to_version: "v1" })], { routine: false, reasons: ["reinstall", "local_changes_replaced"],
      scope: scopeOf({ local_changes_replaced: { count: 2, folders: ["Foo"] } }) }, null, {})
    reinstall.command = "install"
    const sheet = M.previewDecision({ mode: "confirm", path: "install", shown: [] }, reinstall).sheet
    expect([sheet.title, sheet.confirmLabel, sheet.destructive]).toEqual(["Repair Foo on retail?", "Repair Foo", false])
    // What the lead says, no line repeats (omad-8c50i.88).
    expect(sheet.lead).toBe("This puts Foo's files on retail back exactly as released.")
    expect(sheet.effects.map((e) => [e.severity, e.text])).toEqual([["urgent", "Replaces 2 files you changed in Foo. Undo brings them back."]])
    expect(sheet.details).toEqual([])
    // Two effects: the costly one first, whatever the approval's order.
    const gone = previewOf([item()], { routine: false, reasons: ["dependency_added", "folders_removed"],
      scope: scopeOf({ dependencies_added: ["LibFoo"], folders_removed: ["Foo_Options"] }) })
    expect(M.previewDecision(match([]), gone).sheet.effects.map((e) => [e.severity, e.text])).toEqual([
      ["urgent", "Removes the folder Foo_Options. Undo brings it back."], ["normal", "Also installs LibFoo, which Foo needs."]])
  })

  // omad-8c50i.88: an update that drops several folders says so once, and names each under
  // Details; one that drops one names it.
  test("several folders a change removes are one line, each under Details", () => {
    const gone = previewOf([item()], { routine: false, reasons: ["folders_removed"], scope: scopeOf({ folders_removed: ["Foo_A", "Foo_B"] }) })
    const sheet = M.previewDecision(match([]), gone).sheet
    expect([sheet.lead, sheet.effects.map((e) => [e.severity, e.text])]).toEqual(["This updates Foo on retail from v1 to v2.",
      [["urgent", "Removes 2 folders. Undo brings them back."]]])
    expect(sheet.details.map((e) => [e.severity, e.text])).toEqual([["urgent", "Removes 2 folders. Undo brings them back."],
      ["urgent", "Removes the folder Foo_A. Undo brings it back."], ["urgent", "Removes the folder Foo_B. Undo brings it back."]])
  })

  test("a take-over lists what it adopts and says nothing moves, over the binary's preview (1n2p.32)", () => {
    const env = fixture("adopt-preview")
    const targets = M.reduceStatus(fixture("status-adoptable")).targets
    const decision = M.previewDecision({ mode: "confirm", path: "adopt", shown: [], targets }, env)
    expect(decision.kind).toBe("dialog")
    const sheet = decision.sheet
    expect([sheet.title, sheet.confirmLabel, sheet.destructive]).toEqual(["Take over 2 addons on Retail?", "Take over 2", false])
    // omad-kbtn: each addon says how sure omaddons is of it, from its typed tier and
    // reason, and the folders it leaves say why, from theirs.
    expect(sheet.items.map((i) => [i.op, i.addon, i.text])).toEqual([
      ["adopt", "Bar", "Bar v1 · likely: its files differ from the release"],
      ["adopt", "Foo", "Foo v1 · exactly its newest release"]])
    expect(sheet.lead).toBe("omaddons starts managing Bar and Foo on Retail. Nothing is reinstalled or moved, and Undo reverts it.")
    expect([sheet.effects, sheet.details.map((e) => e.text)]).toEqual([[],
      ["Stay as they are, unmanaged: Curse (only CurseForge knows it) and Loose (nothing says where it comes from)."]])
    // Its Yes is the stored plan's apply.
    expect(decision.plan.argv).toEqual(["omaddons", "apply", env.data.plan_id])
    // The take-over is a confirmed preview, never run without its sheet.
    expect(reasonOf(() => M.buildArgv("adopt_target", { target: "retail" }, opts()))).toBe("preview_required")
    expect(M.buildArgv("adopt_target", { target: "retail" }, opts({ preview: true })).argv.slice(-5))
      .toEqual(["--dry-run", "adopt", "--apply", "-t", "retail"])
    // Every client's at once (omad-take-over-follow-ups-hh9z7.1): the same, naming none.
    expect(reasonOf(() => M.buildArgv("adopt_all", {}, opts()))).toBe("preview_required")
    const all = M.buildArgv("adopt_all", {}, opts({ preview: true })).argv
    expect(all.slice(-3)).toEqual(["--dry-run", "adopt", "--apply"])
    expect(all.indexOf("-t")).toBe(-1)
  })

  // omad-kbtn: only the typed fields decide. An omaddons that names nothing gets the
  // general sentence; nothing left says nothing; several clients get a line each; a
  // reason or tier this build has no words for still reads.
  test("a take-over's words come from the typed tiers and reasons alone", () => {
    const targets = M.reduceStatus(fixture("status-adoptable")).targets
    const sheetOf = (edit) => {
      const env = JSON.parse(JSON.stringify(fixture("adopt-preview")))
      edit(env.data.targets[0])
      return M.previewDecision({ mode: "confirm", path: "adopt", shown: [], targets }, env).sheet
    }
    const older = sheetOf((t) => { delete t.identifications; delete t.left_unmanaged })
    expect([older.items.map((i) => i.text), older.details.map((e) => e.text)]).toEqual([["Bar v1", "Foo v1"],
      ["Folders nothing identifies stay as they are, unmanaged."]])
    const nothingLeft = sheetOf((t) => { t.left_unmanaged = [] })
    expect([nothingLeft.effects, nothingLeft.details]).toEqual([[], []])
    const one = sheetOf((t) => { t.left_unmanaged = [{ folders: ["Old"], primary: "Old", reason: "already_managed" }] })
    expect(one.details.map((e) => e.text)).toEqual(["Stays as it is, unmanaged: Old (left over from an addon omaddons manages)."])
    const newer = sheetOf((t) => {
      t.identifications = [{ addon: "Bar", primary: "Bar", tier: "identified", reason: "some_new_reason" },
        { addon: "Foo", primary: "Foo", tier: "some_new_tier", reason: null }]
      t.left_unmanaged = [{ folders: ["X"], primary: "X", reason: "some_new_reason" }]
    })
    expect([newer.items.map((i) => i.text), newer.details.map((e) => e.text)]).toEqual([["Bar v1 · likely", "Foo v1"],
      ["Stays as it is, unmanaged: X (not identified)."]])
    // Two clients: a line each, by the client's name. The message text never decides.
    const env = JSON.parse(JSON.stringify(fixture("adopt-preview")))
    const era = JSON.parse(JSON.stringify(env.data.targets[0]))
    era.target = { id: "era", key: null }
    era.left_unmanaged = [{ folders: ["Guessed"], primary: "Guessed", reason: "guess" }]
    env.data.targets.push(era)
    const two = M.previewDecision({ mode: "confirm", path: "adopt", shown: [], targets }, env).sheet
    expect(two.details.map((e) => e.text)).toEqual([
      "Stay as they are on Retail, unmanaged: Curse (only CurseForge knows it) and Loose (nothing says where it comes from).",
      "Stays as it is on era, unmanaged: Guessed (only a guess at where it comes from)."])
  })

  test("a removal another addon needs says so, by the warning's code alone", () => {
    const needed = JSON.parse(JSON.stringify(removal))
    needed.warnings = [{ code: "still_required", message: "LittleWigs still requires Baz", fix: null, fix_argv: null }]
    const sheet = M.previewDecision({ mode: "confirm", path: "remove", shown: [] }, needed).sheet
    const still = ["still_required", "urgent", "Other addons still need Baz and won't load without it."]
    expect(sheet.effects.map((e) => [e.kind, e.severity, e.text])).toEqual([still])
    expect(sheet.details.map((e) => [e.kind, e.severity, e.text])).toEqual([
      ["folders_removed", "urgent", "Removes the folder Baz. Undo brings it back."], still])
    expect(M.dialogText(sheet)).not.toContain("LittleWigs")
  })

  test("dialogText writes the sheet a line each", () => {
    expect(M.dialogText(M.previewDecision(match([shownItem()]), withDependency)))
      .toBe(fooUpdate + "\nAlso installs LibFoo 1.0, which Foo needs.")
    expect(M.dialogText(null)).toBe("")
    expect(M.dialogText({ kind: "refuse", sheet: null })).toBe("")
    // The banner of a preview made again, under the title, unless the sheet says what changed.
    const sheet = M.previewDecision(match([]), previewOf([item()])).sheet
    expect(M.dialogText(M.withStale(sheet, "Changed since you looked: it already ran. Nothing ran; here is what would happen now.")).split("\n")[1])
      .toBe("Changed since you looked: it already ran. Nothing ran; here is what would happen now.")
    const changed = M.previewDecision(match([shownItem()]), previewOf([item({ to_version: "v3", release_id: "gh:o/foo@v3", asset: "Foo-v3.zip" })])).sheet
    expect(M.withStale(changed, "another banner").stale).toBe("Changed since you looked: Foo v3 is now the newest")
  })

  test("no runtime file uses qs.Ui's ConfirmDialog: every confirmation is the plan sheet", () => {
    const root = path.join(__dirname, "..")
    const runtime = ["PanelView.qml", "Service.qml", "BarWidget.qml", "RestoreChooser.qml"]
      .concat(fs.readdirSync(path.join(root, "views")).map((f) => "views/" + f), fs.readdirSync(path.join(root, "ui")).map((f) => "ui/" + f))
    for (const name of runtime) expect([name, /\bConfirmDialog\b/.test(fs.readFileSync(path.join(root, name), "utf8"))]).toEqual([name, false])
    expect(fs.readFileSync(path.join(root, "PanelView.qml"), "utf8")).toContain("PlanSheet {")
  })

  // Design doc §4 (1n2p.15): one click opens, as Enter does; nothing waits for a double
  // click, which a coarse pointer over a running game misses.
  test("no runtime file needs a double click", () => {
    const root = path.join(__dirname, "..")
    const found = []
    const walk = (dir) => {
      for (const entry of fs.readdirSync(path.join(root, dir), { withFileTypes: true })) {
        const rel = dir ? dir + "/" + entry.name : entry.name
        if (entry.isDirectory()) {
          if (rel !== "tests") walk(rel)
        } else if (entry.name.endsWith(".qml")) found.push(rel)
      }
    }
    walk("")
    expect(found).toContain("views/ChangePage.qml")
    for (const name of found) expect([name, /\bonDoubleClicked\b|\bdoubleClicked\b/.test(fs.readFileSync(path.join(root, name), "utf8"))]).toEqual([name, false])
  })

  // RG-65: a Repeater's `modelData` is a copy whose arrays are no longer arrays, so an
  // argv taken from it is one the classifier refuses (`malformed`), and the click does
  // nothing. A button hands the CLI path its view's own object (`root.x[index]`); an
  // Issues row's button hands `press` (which runs its fix) the view's own row.
  test("no runtime file hands a Repeater's modelData to the CLI path", () => {
    const root = path.join(__dirname, "..")
    const runtime = ["PanelView.qml", "Service.qml", "BarWidget.qml", "RestoreChooser.qml", "SettingsSheet.qml"]
      .concat(fs.readdirSync(path.join(root, "views")).map((f) => "views/" + f), fs.readdirSync(path.join(root, "ui")).map((f) => "ui/" + f))
      .filter((f) => f.endsWith(".qml"))
    const call = /\b(runCli|runCliArgv|runWayBack|installCapture|press)\(([^)\n]*)\)/g
    // An argument hands the copy when it is `modelData` (or `x.modelData`) or anything
    // taken from it, except a string or number the copy keeps as it is (its `name`,
    // `index` or `key`); a subscript's index picks the view's own object.
    const handsCopy = (arg) => {
      const outside = arg.trim()
      return /\bmodelData\b/.test(outside) && !/^(\w+\.)?modelData\.(name|index|key)$/.test(outside)
    }
    const handed = (text) => [...text.matchAll(call)]
      .filter((m) => m[2].replace(/\[[^\]]*\]/g, "[]").split(",").some(handsCopy)).map((m) => m[0])
    expect(handed('onClicked: root.runCli(modelData, "Fix")')).toEqual(['runCli(modelData, "Fix")'])
    expect(handed('onClicked: root.runCli(modelData.action, "Fix")')).toEqual(['runCli(modelData.action, "Fix")'])
    expect(handed("onClicked: root.installCapture(section.modelData)")).toEqual(["installCapture(section.modelData)"])
    expect(handed("root.press(entry.modelData, modelData.name)")).toEqual(["press(entry.modelData, modelData.name)"])
    expect(handed("root.press(root.rows[entry.modelData.index], modelData.name)")).toEqual([])
    expect(handed("root.owner.press(root.row, modelData.name)")).toEqual([])
    expect(handed('onClicked: root.runCli(root.lastError.fixes[index], "Fix")')).toEqual([])
    for (const name of runtime) expect([name, handed(fs.readFileSync(path.join(root, name), "utf8"))]).toEqual([name, []])
  })

  // omad-3rre: an install on every client it works on, one sheet over each client's own
  // preview (the binary's, scene F), and what the applies made of it.
  test("an install on several clients: one sheet, each client's items under its name", () => {
    const targets = [{ id: "retail", key: "", displayName: "Retail" }, { id: "era", key: "", displayName: "Classic Era" }]
    const sheets = ["retail", "era"].map((c) => M.previewDecision({ mode: "match", shown: [], again: false, path: "install", context: CONTEXT,
      targets }, fixture("plan-install-two-" + c)))
    expect(sheets.map((d) => d.kind)).toEqual(["dialog", "dialog"])
    const sheet = M.eachSheet("Qux", sheets.map((d) => d.sheet), [])
    expect([sheet.title, sheet.confirmLabel, sheet.destructive]).toEqual(["Install Qux on Retail and Classic Era?", "Install on 2 clients", false])
    expect(sheet.lead).toBe("This installs Qux on Retail and Classic Era.")
    expect(sheet.items.map((i) => [i.header, i.text])).toEqual([["Retail", "Qux v1 (new)"], ["Classic Era", "Qux v1 (new)"]])
    expect([sheet.effects.map((e) => e.text), sheet.details]).toEqual([["Also installs LibFoo 1.0, which Qux needs."], []])
    // One client left to install on: its own lead, and no list of one.
    const alone = M.eachSheet("Qux", [sheets[0].sheet], ["Classic Era: Qux is already installed"])
    expect([alone.title, alone.lead, alone.items, alone.effects.map((e) => e.text), alone.details]).toEqual(["Install Qux on Retail?",
      "This installs Qux v1 on Retail.", [], ["Also installs LibFoo 1.0, which Qux needs.", "Classic Era: Qux is already installed"], []])
    // An effect every client's sheet has shows once; one only some have, under their names;
    // a client left out says why.
    const effect = (text) => ({ kind: "note", severity: "normal", text })
    const a = Object.assign({}, sheets[0].sheet, { effects: [effect("Also installs LibQux."), effect("Then restart the game.")] })
    const b = Object.assign({}, sheets[1].sheet, { effects: [effect("Also installs LibQux.")] })
    expect(M.eachSheet("Qux", [a, b], ["Forever: Qux is already installed"]).effects.map((e) => e.text)).toEqual([
      "Also installs LibQux.", "Retail: Then restart the game.", "Forever: Qux is already installed"])
    // Details the same way, with what a client's sheet shows there alone.
    const c = Object.assign({}, a, { details: a.effects.concat([effect("Removes the folder Qux_Old. Undo brings it back.")]) })
    const both = M.eachSheet("Qux", [c, b], [])
    expect([both.effects.map((e) => e.text), both.details.map((e) => e.text)]).toEqual([
      ["Also installs LibQux.", "Retail: Then restart the game."],
      ["Also installs LibQux.", "Retail: Then restart the game.", "Retail: Removes the folder Qux_Old. Undo brings it back."]])
    // Three or fewer clients by name, more by count.
    const four = M.eachSheet("Qux", [0, 1, 2, 3].map((n) => Object.assign({}, sheets[0].sheet, {
      named: [Object.assign({}, sheets[0].sheet.named[0], { client: "C" + n, clientKey: "c" + n })] })), [])
    expect([four.title, four.lead, four.items.length]).toEqual(["Install Qux on 4 clients?", "This installs Qux on 4 clients.", 4])
    // The result: where it installed, the one that failed and why, the ones not reached.
    expect(M.eachInstallLine("Qux", ["Retail", "Classic Era"], null, [])).toBe(
      "Installed Qux on Retail and Classic Era · Undo takes back Classic Era's install; History has each")
    expect(M.eachInstallLine("Qux", ["Retail"], { client: "Classic Era", why: "the game is running" }, ["Forever"])).toBe(
      "Installed Qux on Retail; Classic Era failed: the game is running; not run on Forever")
    expect(M.eachInstallLine("Qux", [], { client: "Retail", why: "x" }, ["Classic Era"])).toBe("Retail failed: x; not run on Classic Era")
  })
})

// omad-8c50i.88: every sheet reads as an undo's does (omad-8c50i.65): one sentence saying
// what the click does and where, the items only when there are several, the lines that
// could change the player's mind, and every effect under Details.
describe("one style of plan sheet (omad-8c50i.88)", () => {
  const targets = [{ id: "era", key: "", displayName: "Classic Era" }, { id: "retail", key: "", displayName: "Retail" }]
  const context = CONTEXT
  const preview = (path, name) => M.previewDecision({ mode: "confirm", path, shown: [], again: false, context, targets }, fixture(name)).sheet
  const confirmed = (name, template) => M.confirmSheet(template, fixture(name), context, targets, M.reduceHistory(fixture("history")))
  const each = () => M.eachSheet("Qux", ["retail", "era"].map((c) => preview("install", "plan-install-two-" + c)), [])
  const repair = () => M.doctorPreviewDecision({ template: "doctor_fix", slots: { fm: "fm-secrets-credential-file-mode" } },
    fixture("repair-preview"), context, targets).sheet
  // A date as the sheet writes it, which the fixtures' clock sets.
  const dated = (text) => text.replace(/\d{4}-\d\d-\d\d \d\d:\d\d/, "…")
  const texts = (lines) => lines.map((l) => l.text)

  // Every kind of sheet the panel opens, over the binary's own previews: its lead, the
  // lines it shows, and what Details adds.
  const SHEETS = [
    ["install", () => preview("install", "plan-install-one-retail"), ["This installs Bar v1 on Retail.", [], []]],
    ["install with a dependency", () => preview("install", "plan-install-dependency"),
      ["This installs Bar v1 on Retail.", ["Also installs LibFoo 1.0, which Bar needs."], []]],
    ["install not made for its client", () => preview("install", "any-flavor-preview"),
      ["This installs Baz v1 on Classic Era.", ["Not made for Classic Era: it may not load."], []]],
    ["install on several clients", each,
      ["This installs Qux on Retail and Classic Era.", ["Also installs LibFoo 1.0, which Qux needs."], []]],
    ["an older version", () => preview("install", "versions-install-preview"), ["This takes Foo on Retail from v3 back to v1.", [], []]],
    ["update", () => preview("update", "plan-update-routine"), ["This updates Foo on Retail from v1 to v2.", [], []]],
    ["update all", () => preview("update", "plan-update-all"), ["This updates Bar and Foo on Classic Era and Retail.", [], []]],
    ["update that replaces edits", () => preview("update", "plan-update-local-edits"),
      ["This updates Foo on Retail from v1 to v2.", ["Replaces 1 file you changed in Foo. Undo brings it back."], []]],
    ["update that drops a folder", () => preview("update", "plan-update-removal"),
      ["This updates Foo on Retail from v1 to v2.", ["Removes the folder Foo_Options. Undo brings it back."], []]],
    ["channel", () => preview("update", "versions-channel-preview"),
      ["This updates Foo on Retail from v2 to v3.", ["Foo switches to beta releases."], []]],
    ["remove", () => preview("remove", "plan-remove"),
      ["This removes Bar v1 and its folder from Retail. Undo brings it back.", [], ["Removes the folder Bar. Undo brings it back."]]],
    ["skip", () => preview("skip", "skip-skip-preview"), ["This skips Foo v2 on Retail, so updates pass it over.", [], []]],
    ["unskip", () => preview("unskip", "skip-unskip-preview"), ["This offers Foo v2 on Retail again.", [], []]],
    ["go back", () => preview("skip", "skip-back-preview"),
      ["This takes Foo on Retail from v2 back to v1, with the files that were installed before. Updates then pass over v2.", [], []]],
    ["take over one", () => preview("adopt", "adopt-one-preview"), ["omaddons starts managing MyAddon v1 (likely: its folders differ from the release) "
      + "on Retail. Nothing is reinstalled or moved, and Undo reverts it.", [], []]],
    ["take over all", () => preview("adopt", "adopt-all-preview"),
      ["omaddons starts managing Foo and Bar on Classic Era and Retail. Nothing is reinstalled or moved, and Undo reverts it.", [], []]],
    ["pasted list", () => preview("sync", "share-sync-preview"),
      ["This makes 3 changes on Classic Era and Retail to match the list. Addons the list doesn't have stay as they are.",
        ["Part of the list is for a client that isn't on this computer; it's left out."], []]],
    ["restore", () => preview("backup restore", "restore-preview"),
      ["This puts all of Retail's settings back from the backup of …. Undo brings today's back.",
        ["Also restores your game options, keybindings, macros, chat and every other addon's settings.",
          "Today's settings won't be backed up first (this drive can't share files); undo still brings them back."],
        ["5 files back, 2 differ now, 0 added since (moved aside)"]]],
    ["restore one addon", () => preview("backup restore", "restore-addon-preview"),
      ["This puts WeakAuras' settings on Retail back from the backup of …. Undo brings today's back.",
        ["Settings written by WeakAuras 5.19.2; installed now: 5.20.0."], ["2 files replaced, 0 back, 0 added since (moved aside)"]]],
    ["clear one addon", () => preview("backup restore", "restore-addon-clear-preview"),
      ["This backup has none of !BugGrabber's settings, so they go back to the addon's defaults on Retail. Undo brings them back.", [],
        ["0 files replaced, 0 back, 1 added since (moved aside)"]]],
    ["delete a backup", () => preview("backup prune", "prune-preview"),
      ["This deletes a backup on Retail (made by you, 1.2 kB), and can't be undone.", [], []]],
    ["forget a client", () => confirmed("targets-rm-preview", "targets_rm"),
      ["This takes anniversary off omaddons' list of clients. Nothing in its folder is touched.", [], []]],
    ["repair", repair, ["This makes the change below to repair it. Undo last reverts it.", [], []]],
    ["pin it", () => M.pinAskSheet("Foo", "v1"), ["Pinned, it stays at this version until you unpin it.", [], []]],
    ["undo", () => confirmed("history-undo-remove-preview", "undo"), ["This puts Foo v2 back on Classic Era.", [],
      ["Undoes the change. Redo, in History, makes it again.", "Puts back the folder Foo as it was."]]],
    ["redo", () => confirmed("history-redo-remove-preview", "undo"), ["This removes Bar v2 from Retail.", [],
      ["Removes the folder Bar. Undo, in History, puts it back.", "Makes the change again. Undo, in History, undoes it again."]]],
  ]

  test("each sheet leads with what the click does, shows what could change your mind, and has the rest under Details", () => {
    for (const [name, sheet, expected] of SHEETS) {
      const s = sheet()
      const shown = texts(s.effects)
      expect([name, dated(s.lead), shown, texts(s.details).filter((t) => shown.indexOf(t) === -1)]).toEqual([name, ...expected])
    }
  })

  test("a sheet of one addon names it in the lead, with no list; several are listed", () => {
    for (const [name, sheet] of SHEETS) {
      const s = sheet()
      // A repair lists its changes, which are no addon's, whatever their count.
      const listed = name === "repair" || s.named.length > 1 ? s.named.length : 0
      expect([name, s.items.length]).toEqual([name, listed])
      if (s.named.length === 1 && s.named[0].addon && !/pasted/.test(name)) expect([name, s.lead.includes(s.named[0].addon)]).toEqual([name, true])
    }
  })

  // Closing Details hides nothing: each reason the CLI's approval names is in the lead, on
  // a line the sheet shows, or under Details.
  test("every effect the approval names is said", () => {
    const SAID = { dependency_added: /^Also installs /, folders_removed: /^Removes (the folder|\d+ folders)/, local_changes_replaced: /^Replaces /,
      channel_changed: / switches to /, downgrade: /^This takes .* back to |^Goes back to an older version/, reinstall: / exactly as released\.$/,
      while_running: / running/, destructive: /^(This (removes|deletes|skips|takes|puts)|This backup|Undoes|Makes)/ }
    const names = { install: ["plan-install-one-retail", "plan-install-dependency", "versions-install-preview", "any-flavor-preview"],
      update: ["plan-update-local-edits", "plan-update-removal", "plan-update-dependency", "versions-channel-preview", "plan-update-all"],
      remove: ["plan-remove", "remove-preview"], skip: ["skip-skip-preview", "skip-back-preview"], unskip: ["skip-unskip-preview"],
      adopt: ["adopt-preview", "adopt-one-preview", "adopt-all-preview"], sync: ["share-sync-preview"], "backup prune": ["prune-preview"],
      "backup restore": ["restore-preview", "restore-addon-preview", "restore-addon-clear-preview"], undo: ["history-undo-preview"] }
    for (const path of Object.keys(names)) {
      for (const name of names[path]) {
        const s = preview(path, name)
        const lines = [s.lead].concat(texts(s.effects), texts(s.details))
        const unsaid = fixture(name).data.approval.reasons.filter((r) => !SAID[r] || !lines.some((l) => SAID[r].test(l)))
        expect([name, unsaid]).toEqual([name, []])
      }
    }
  })

  // The owner's finding (omad-8c50i.3, finding 4): removing DBM, four folders, and undoing
  // that looked like two different things.
  test("a removal and its undo are one style", () => {
    const four = ["DBM-Core", "DBM-GUI", "DBM-StatusBarTimers", "DBM-Test"]
    const removal = JSON.parse(JSON.stringify(fixture("plan-remove")))
    removal.data.approval.scope.folders_removed = four
    Object.assign(removal.data.approval.selection[0], { addon: "DBM", from_version: "12.1.26" })
    Object.assign(removal.data.items[0], { name: "DBM", request: "DBM", version: "12.1.26", folders: four })
    const remove = M.previewDecision({ mode: "confirm", path: "remove", shown: [], context, targets }, removal).sheet
    const gone = four.map((f) => ["folders_removed", "urgent", "Removes the folder " + f + ". Undo brings it back."])
    expect([remove.title, remove.lead, remove.items, remove.effects, remove.details.map((e) => [e.kind, e.severity, e.text]), remove.confirmLabel]).toEqual([
      "Remove DBM from Retail?", "This removes DBM 12.1.26 and its 4 folders from Retail. Undo brings them back.", [], [], gone, "Remove DBM"])
    const undo = confirmed("history-undo-remove-preview", "undo")
    expect([undo.title, undo.lead, undo.items, undo.effects, undo.details.length > 0, undo.confirmLabel]).toEqual([
      "Undo removing Foo?", "This puts Foo v2 back on Classic Era.", [], [], true, "Put back Foo"])
  })

  test("Details never only repeats what the sheet shows", () => {
    const line = (text, extra) => Object.assign({ kind: "note", severity: "normal", glyph: 1, text }, extra || {})
    const sheet = (effects, details) => {
      const s = M.finishSheet(Object.assign({ title: "T", effects }, details ? { details } : {}))
      return [texts(s.effects), texts(s.details)]
    }
    table([
      ["no_effects", [[]], [[], []]],
      ["all_shown", [[line("a"), line("b")]], [["a", "b"], []]],
      ["one_aside", [[line("a"), line("b", { aside: true })]], [["a"], ["a", "b"]]],
      ["all_aside", [[line("a", { aside: true })]], [[], ["a"]]],
      ["its_own_list", [[line("a")], [line("c"), line("a")]], [["a"], ["c", "a"]]],
      ["its_own_list_shown", [[line("a"), line("b")], [line("b")]], [["a", "b"], []]],
    ], ([effects, details]) => sheet(effects, details))
  })

  test("the lead by kind, one item and several", () => {
    const at = (addon, client, extra) => Object.assign({ op: "update", addon, client, clientKey: client, from: "v1", to: "v2" }, extra || {})
    const facts = (extra) => Object.assign({ reasons: [], folders: 0, versions: [], sure: "" }, extra || {})
    const two = [at("Foo", "Retail"), at("Bar", "Classic Era")]
    const many = ["A", "B", "C", "D"].map((n) => at(n, "Retail"))
    table([
      ["update", ["update", [at("Foo", "Retail")]], "This updates Foo on Retail from v1 to v2."],
      ["update_same_version", ["update", [at("Foo", "Retail", { from: "v2" })]], "This updates Foo v2 on Retail."],
      ["update_no_version", ["update", [at("Foo", "Retail", { from: "", to: "" })]], "This updates Foo on Retail."],
      ["update_back", ["update", [at("Foo", "Retail", { from: "v2", to: "v1" })], { reasons: ["downgrade"] }], "This takes Foo on Retail from v2 back to v1."],
      ["update_two", ["update", two], "This updates Foo and Bar on Retail and Classic Era."],
      ["update_many", ["update", many], "This updates 4 addons on Retail."],
      ["install_edit", ["install", [at("Foo", "Retail", { op: "edit" })]], "This changes Foo v2 on Retail."],
      ["reinstall", ["reinstall", [at("WeakAuras", "Retail")]], "This puts WeakAuras' files on Retail back exactly as released."],
      ["reinstall_two", ["reinstall", two], "This puts the files of Foo and Bar on Retail and Classic Era back exactly as released."],
      ["remove_uncounted", ["remove", [at("Foo", "Retail", { to: "" })]], "This removes Foo v1 from Retail. Undo brings it back."],
      ["remove_two", ["remove", two], "This removes Foo and Bar and their folders from Retail and Classic Era. Undo brings them back."],
      ["pin", ["pin", [at("Foo", "Retail", { from: "v1", to: "v1" })]], "This pins Foo v1 on Retail, so updates pass it over."],
      ["pin_two", ["pin", two], "This pins Foo and Bar on Retail and Classic Era, so updates pass them over."],
      ["unpin", ["unpin", [at("Foo", "Retail", { from: "v1", to: "v1" })]], "This unpins Foo v1 on Retail, so updates reach it again."],
      ["unpin_two", ["unpin", two], "This unpins Foo and Bar on Retail and Classic Era, so updates reach them again."],
      ["skip_two", ["skip", two], "This skips a release of Foo and Bar on Retail and Classic Era, so updates pass it over."],
      ["unskip_two", ["unskip", two], "This offers the skipped releases of Foo and Bar on Retail and Classic Era again."],
      ["rollback_no_note", ["rollback", [at("Foo", "Retail", { from: "v2", to: "v1" })]],
        "This takes Foo on Retail from v2 back to v1, with the files that were installed before."],
      ["rollback_two", ["rollback", two], "This takes Foo and Bar on Retail and Classic Era back to the files that were installed before."],
      ["change", ["change", [at("Foo", "Retail")]], "This changes Foo v2 on Retail."],
      ["change_two", ["change", two], "This changes Foo and Bar on Retail and Classic Era."],
      ["adopt_unsure", ["adopt", [at("Foo", "Retail", { from: "" })]], "omaddons starts managing Foo v2 on Retail. Nothing is reinstalled or moved, and Undo reverts it."],
      ["nothing", ["update", []], ""],
    ], ([kind, items, extra]) => M.selectionLead(kind, items, facts(extra)).lead)
  })

  // The tense guard (an undo's own is with its sheets): each lead says what the click
  // does, never what it did or will do.
  test("the tense guard: every lead is in the present tense", () => {
    const forms = (entry) => (typeof entry === "string" ? [entry] : [entry.one, entry.other])
    const ids = Object.keys(M.COPY).filter((id) => /^(sheet\.lead|sheet\.undo\.lead|share\.lead)(\.|$)/.test(id))
    expect(ids.length).toBeGreaterThan(50)
    // A lead's second sentence, and the clear's, which starts with why.
    const other = ["sheet.lead.rollback.skips", "sheet.lead.repair.undo", "sheet.lead.clear_addon", "share.lead.kept"]
    const broken = []
    for (const id of ids) {
      for (const text of forms(M.COPY[id])) {
        if (/\b(will|would|going to|has been|have been)\b/i.test(text)) broken.push([id, text])
        if (other.indexOf(id) === -1 && !/^(This|omaddons) [a-z]+s\b/.test(text)) broken.push([id, text])
        if (!/[.:]$/.test(text)) broken.push([id, text])
      }
    }
    expect(broken).toEqual([])
    for (const [name, sheet] of SHEETS) {
      const s = sheet()
      const lines = [s.lead].concat(texts(s.effects), texts(s.details))
      expect([name, s.lead !== "", lines.filter((l) => /\{[a-z_]+\}|undefined|  /.test(l))]).toEqual([name, true, []])
      // Redo is an undo's remedy alone.
      if (!/^(undo|redo)$/.test(name)) expect([name, lines.filter((l) => /\bRedo\b/.test(l))]).toEqual([name, []])
    }
  })
})

describe("applyResult and needsPreviewAgain", () => {
  const applied = (result, outcomes, extra) => envOf({ plan_id: PLAN_ID, applied: { command: result.command, display_argv: ["omaddons", result.command] },
    result: result.data, outcomes: outcomes }, result.commands, Object.assign({ command: "apply", exit_code: result.exit_code, partial: result.partial }, extra || {}))
  const refusal = (code, details) => ({ ok: false, schema_version: "1.0", tool_version: "0.1.0", command: "apply", exit_code: code === "locked" ? 5 : code === "plan_not_found" ? 3 : 1,
    error: { code: code, message: "x", fix: "omaddons update --dry-run", fix_argv: ["omaddons", "update", "--dry-run"], alternatives: [], retryable: false, details: details || {} },
    warnings: [], commands: [] })
  const committed = [{ target: "era", key: KEY_ERA, status: "committed", tx: "01M8Q2TTTTTTTTTTTTTTTTTTTT", error_code: null }]
  const someStale = committed.concat([{ target: "retail", key: KEY_RETAIL, status: "stale", tx: null, error_code: "plan_stale" }])

  test("an apply reads as the command it ran", () => {
    const update = fixture("update")
    const view = M.applyResult(applied(update, committed))
    expect(["wrapper_reads_as_its_command", M.resultLine(view), view.command, view.outcomes])
      .toEqual(["wrapper_reads_as_its_command", M.resultLine(update), "update", committed])
    expect(M.resultLine(update)).toBe("Updated 4 addons on 2 clients")
    expect(M.resultUndo({ commands: view.commands.map((c) => Object.assign({ runnable: true }, c)) }).action).toBe("undo_run")
    table([
      ["not_apply", update, null],
      ["failed_apply", refusal("plan_stale", { reason: "expired" }), null],
      ["no_result", envOf({ plan_id: PLAN_ID, applied: { command: "update" } }, [], { command: "apply" }), null],
    ], M.applyResult)
  })

  test("needsPreviewAgain", () => {
    const update = fixture("update")
    table([
      ["stale_expired", refusal("plan_stale", { reason: "expired" }), true],
      ["stale_binary_changed", refusal("plan_stale", { reason: "binary_changed" }), true],
      ["stale_input_missing", refusal("plan_stale", { reason: "input_missing", path: "/x" }), true],
      ["stale_already_applied", refusal("plan_stale", { reason: "already_applied", txs: [] }), true],
      ["stale_changed_selection", refusal("plan_stale", { changed: ["selection"] }), true],
      ["not_found", refusal("plan_not_found", { prefix: PLAN_ID }), true],
      ["outcome_stale", applied(update, someStale, { partial: true }), true],
      ["locked", refusal("locked", { lease: PLAN_ID }), false],
      ["ok", applied(update, committed), false],
      ["not_apply", Object.assign(refusal("plan_stale", { changed: ["selection"] }), { command: "remove" }), false],
    ], M.needsPreviewAgain)
  })

  test("staleText", () => {
    // The banner over the new preview: what changed, in the player's words (design doc
    // §6.5.2); never "plan" or "preview" (§6.3).
    const banner = (what) => "Changed since you looked: " + what + ". Nothing ran; here is what would happen now."
    const cases = [
      ["reason_expired", refusal("plan_stale", { reason: "expired" }), banner("that was more than a day ago")],
      ["reason_binary_changed", refusal("plan_stale", { reason: "binary_changed" }), banner("omaddons was updated since")],
      ["reason_input_missing", refusal("plan_stale", { reason: "input_missing", path: "/x" }), banner("the file it installs from is gone")],
      ["reason_already_applied", refusal("plan_stale", { reason: "already_applied", txs: [] }), banner("it already ran")],
      ["changed", refusal("plan_stale", { changed: ["selection", "observed"] }),
        banner("a newer version came out, or the change is different now; files it would change were changed")],
      // A part this build does not know is no word to show.
      ["changed_unknown_part", refusal("plan_stale", { changed: ["Baz"] }), banner("something it depends on")],
      ["plan_not_found", refusal("plan_not_found", { prefix: PLAN_ID }), banner("what you saw was cleared")],
      ["outcome_stale", applied(fixture("update"), someStale, { partial: true }),
        "Changed since you looked: another change landed on retail. Nothing ran there; here is what would happen now."],
      ["bound_unchanged", fixture("remove-stale"), banner("the command is different; another change landed on a client; "
        + "a newer version came out, or the change is different now; files it would change were changed")],
    ]
    for (const [name, env, expected] of cases) {
      expect([name, M.staleText(env)]).toEqual([name, expected])
      expect([name, /\b(plan|preview|token)\b/i.test(M.staleText(env))]).toEqual([name, false])
    }
    // The clients by their player names.
    expect(M.staleText(applied(fixture("update"), someStale, { partial: true }), [{ id: "retail", key: KEY_RETAIL, displayName: "Retail" }]))
      .toBe("Changed since you looked: another change landed on Retail. Nothing ran there; here is what would happen now.")
  })
})

describe("what the view showed", () => {
  const lists = () => M.reduceList(fixture("list"))
  const retailKey = () => M.targetById(fixture("list").data.targets, "retail").key

  test("the rows carry the release the list names", () => {
    const rows = M.updateRows(lists(), "retail", [])
    const bar = M.shownOf(rows[0])
    expect(["shownOf_from_an_update_row", bar]).toEqual(["shownOf_from_an_update_row", {
      target_key: retailKey(), target_id: "retail", addon: "Bar", source: "github", channel: "stable",
      release_id: "gh:o/bar@v2", asset: "Bar.zip", from_version: "v1", to_version: "v2" }])
    // An Installed row's `source` is its ref's kind, for display; shownOf takes the
    // release's.
    const first = M.installedRows(lists(), "retail")[0]
    expect(["shownOf_uses_latestSource_not_the_display_source", first.source, M.shownOf(first).source])
      .toEqual(["shownOf_uses_latestSource_not_the_display_source", "gh", "github"])
    const installed = M.installedRows(lists(), "retail").find((r) => r.name === "Baz")
    expect([installed.name, installed.latest, installed.latestReleaseId, installed.targetKey]).toEqual(["Baz", "v1", "gh:o/baz@v1", retailKey()])
    expect(M.rowAction(rows[0], "update").shown).toEqual([bar])
  })

  test("shownForAddon", () => {
    const partial = (target, addon) => [{ target_key: null, target_id: target, addon: addon, source: null, channel: null,
      release_id: null, asset: null, from_version: null, to_version: null }]
    table([
      ["shownForAddon_found", [lists(), "retail", "foo"], [M.shownOf(M.installedRows(lists(), "retail").filter((r) => r.name === "Foo")[0])]],
      ["shownForAddon_unknown_addon", [lists(), "retail", "Nope"], partial("retail", "Nope")],
      ["shownForAddon_no_lists", [null, "era", "Foo"], partial("era", "Foo")],
    ], ([l, target, addon]) => M.shownForAddon(l, target, addon))
    expect(M.shownForAddon(lists(), "retail", "foo")[0].release_id).toBe("gh:o/foo@v2")
  })

  test("updateRequest_takes_only_update_rows_in_the_filter", () => {
    const env = JSON.parse(JSON.stringify(fixture("list")))
    const retail = M.targetById(env.data.targets, "retail")
    retail.addons.push(Object.assign({}, retail.addons[0], { name: "Pinned", pinned: true, latest: Object.assign({}, retail.addons[0].latest, { status: "pinned" }) }))
    retail.addons.push(Object.assign({}, retail.addons[0], { name: "Blocked", latest: Object.assign({}, retail.addons[0].latest, { status: "blocked" }) }))
    retail.addons.push(Object.assign({}, retail.addons[0], { name: "Failed", latest: { version: null, status: "failed", source: null, release_id: null, asset: null } }))
    const rows = M.updateRows(M.reduceList(env), "", [])
    expect(rows.map((r) => r.kind)).toContain("pinned")
    const names = (r) => r.shown.map((s) => s.target_id + "/" + s.addon)
    expect(names(M.updateRequest("retail", rows))).toEqual(["retail/Bar", "retail/Foo"])
    expect(names(M.updateRequest("", rows))).toEqual(["era/Bar", "era/Foo", "retail/Bar", "retail/Foo"])
    // Without the view's rows the request is as before.
    expect(M.updateRequest("retail")).toEqual({ template: "update_target", slots: { target: "retail" }, label: "Update retail" })
  })
})

// A purge (`targets rm --purge`) deletes omaddons' backups and undo snapshots for good:
// the widget never runs one, not even behind a Yes (1n2p.43).
describe("an irreversible purge is never a button", () => {
  const purge = ["omaddons", "targets", "rm", "classic", "--purge"]

  test("the classifier refuses --purge before --, in every position", () => {
    table([
      ["after the id", purge, "irreversible"],
      ["after the path", ["omaddons", "targets", "rm", "--purge", "classic"], "irreversible"],
      ["before the path", ["omaddons", "--purge", "targets", "rm", "classic"], "irreversible"],
      ["with a value", ["omaddons", "targets", "rm", "classic", "--purge=yes"], "irreversible"],
      ["with --dry-run", ["omaddons", "targets", "rm", "classic", "--purge", "--dry-run"], "irreversible"],
      ["after --, an operand", ["omaddons", "remove", "-t", "retail", "--", "--purge"], ""],
      ["plain targets rm", ["omaddons", "targets", "rm", "classic"], ""],
    ], (argv) => M.classifyCliArgv(argv).reason)
    for (const confirmed of [{ confirmed: true }, { preview: true }]) {
      expect(reasonOf(() => M.cliArgv(purge, opts(confirmed)))).toBe("irreversible")
    }
  })

  test("no template holds a purge", () => {
    for (const [name, template] of Object.entries(M.COMMANDS)) {
      const purges = template.argv.filter((arg) => M.IRREVERSIBLE_FLAGS.includes(arg.split("=")[0]))
      expect([name, purges]).toEqual([name, []])
    }
  })

  // Hand-built: the binary's status-attention envelope with its first issue's remediation
  // replaced by a purge, until a fixture home with an uninstalled client writes the real
  // one (the purge itself is omad-launch-week-fixes-bmcx.2).
  test("a purge remediation is text with what it deletes, to copy", () => {
    const env = fixture("status-attention")
    const plain = ["omaddons", "targets", "rm", "retail"]
    env.data.targets[0].issues = [
      { ...env.data.targets[0].issues[0], "remediation": { "command": purge.join(" "), "argv": purge, "destructive": true } },
      { ...env.data.targets[0].issues[0], "remediation": { "command": plain.join(" "), "argv": plain, "destructive": true } },
    ]
    const status = M.reduceStatus(env)
    const [purging, forgetting] = status.targets[0].issues.map((i) => i.remediation)
    expect([purging.runnable, purging.argv, purging.irreversible]).toEqual([false, null, true])
    expect([forgetting.runnable, forgetting.destructive, forgetting.irreversible]).toEqual([true, true, false])
    const rows = M.issueRows(M.issueSections(status.targets, [], "", []))
    const purgeRow = rows.find((row) => row.text === purge.join(" ")) // ubs:ignore — a command's text, not a secret
    expect([purgeRow.action, purgeRow.note]).toEqual([null, M.IRREVERSIBLE_NOTE])
    expect(M.copyText(purgeRow)).toBe(purge.join(" "))
    expect(M.copyArgv(M.copyText(purgeRow))).toEqual(["wl-copy", "--type", "text/plain"])
    const plainRow = rows.find((row) => row.action && row.action.argv.join(" ") === plain.join(" ")) // ubs:ignore — a command's text, not a secret
    expect([plainRow.note, M.copyText(plainRow)]).toEqual(["", ""])
  })

  // omad-widget-plugin-3bcbh.5: the text never rides in the argv, which /proc shows every
  // local account; the copier writes it to wl-copy's standard input (tst_share.qml).
  test("the clipboard's argv holds no text, and never a shell", () => {
    const argv = ["wl-copy", "--type", "text/plain"]
    table([
      ["a command", "omaddons targets rm classic --purge", argv],
      ["shell characters", "a; rm -rf ~ | x", argv],
      ["an addon list", '[target."retail"]\naddons = ["DBM"]\n', argv],
      ["nothing", "", null],
      ["a NUL", "a\u0000b", null],
      ["not a string", 7, null],
    ], (text) => M.copyArgv(text))
    expect(M.panelKey("y", "issues")).toEqual({ "action": "copy", "step": 0 })
  })

  // omad-phcg (UX-36): the flash says what was copied only when wl-copy took the text.
  test("a copy's flash says Copied only when wl-copy took the text", () => {
    const failed = "Couldn't copy (wl-copy is missing)"
    expect(M.copy("errors.copy_failed")).toBe(failed)
    table([
      ["wl-copy exited 0", [true, "Copied the report on Foo"], "Copied the report on Foo"],
      ["wl-copy missing, failed or silent", [false, "Copied the report on Foo"], failed],
      ["no answer is no copy", [undefined, "Copied"], failed],
      ["a truthy non-boolean is no copy", [1, "Copied"], failed],
      ["copied words that are not a string", [true, null], ""],
    ], ([ok, copied]) => M.copyFlash(ok, copied))
  })
})

describe("classifyCliArgv's apply rule", () => {
  const plan = M.planFrom(previewOf([item()]))
  const argv = ["omaddons", "apply", PLAN_ID]

  test("apply runs only with its plan", () => {
    const other = M.planFrom(previewOf([item()], {}, [offer("01M8Q2YYYYYYYYYYYYYYYYYYYY")], { plan_id: "01M8Q2YYYYYYYYYYYYYYYYYYYY" }))
    table([
      ["apply_without_plan", [argv, undefined], { ok: false, path: "", reason: "apply_outside_plan" }],
      ["apply_with_its_plan", [argv, plan], { ok: true, path: "apply", reason: "" }],
      ["apply_with_another_plans_argv", [argv, other], { ok: false, path: "", reason: "apply_outside_plan" }],
      ["apply_with_a_plan_like_object", [argv, { argv: ["omaddons", "apply"] }], { ok: false, path: "", reason: "apply_outside_plan" }],
    ], ([a, p]) => {
      const v = M.classifyCliArgv(a, p)
      return { ok: v.ok, path: v.path, reason: v.reason }
    })
  })

  test("cliArgv builds it only with its plan, never previewed or bound", () => {
    expect(["cliArgv_builds_with_its_plan", M.cliArgv(argv, opts({ plan: plan })).argv]).toEqual(["cliArgv_builds_with_its_plan",
      [BINARY, "--json", "--actor", "widget", "--reason", "Test (bar widget)", "--progress", "json", "apply", PLAN_ID]])
    expect(Object.keys(M.cliArgv(argv, opts({ plan: plan, confirmed: true })))).toEqual(["argv"])
    table([
      ["cliArgv_without_plan", opts(), "apply_outside_plan"],
      ["cliArgv_refuses_preview", opts({ plan: plan, preview: true }), "apply_outside_plan"],
      ["cliArgv_refuses_token", opts({ plan: plan, token: TOKEN }), "apply_outside_plan"],
    ], (o) => reasonOf(() => M.cliArgv(argv, o)))
  })

  test("an apply from any other envelope is never a button", () => {
    const status = JSON.parse(JSON.stringify(fixture("status-attention")))
    status.data.targets[0].issues[0].remediation = { command: "omaddons apply " + PLAN_ID, argv: argv, destructive: false }
    status.commands = [offer(PLAN_ID)]
    status.warnings = [{ code: "w", message: "m", fix: "omaddons apply " + PLAN_ID, fix_argv: argv }]
    const reduced = M.reduceStatus(status)
    const failure = { ok: false, schema_version: "1.0", tool_version: "0.1.0", command: "update", exit_code: 1,
      error: { code: "x", message: "y", fix: "omaddons apply " + PLAN_ID, fix_argv: argv, alternatives: [{ display: "omaddons apply " + PLAN_ID, argv: argv }], retryable: false, details: {} },
      warnings: [], commands: [] }
    table([
      ["remediation", reduced.targets[0].issues[0].remediation.runnable, false],
      ["commands_entry", reduced.commands.filter((c) => c.action === "apply").map((c) => [c.runnable, c.argv]), [[false, null]]],
      ["fix_and_alternative", M.fixButtons(failure), []],
      ["fix_as_text", M.fixText(failure), "omaddons apply " + PLAN_ID],
      ["warning_fix", [reduced.warnings[0].fix, reduced.warnings[0].fixText], [null, "omaddons apply " + PLAN_ID]],
      ["result_undo", M.resultUndo({ commands: [{ action: "undo", command: "omaddons apply " + PLAN_ID, argv: argv, runnable: false }] }), null],
    ], (x) => x)
  })
})

// --------------------------------------- plans from the binary (M4-D28, step 1's scenes)

// The previews of the scenes that store a plan, each the CLI's own envelope.
const PLANNED_PREVIEWS = ["plan-update-routine", "plan-update-all", "plan-undo", "plan-remove", "plan-update-moved", "plan-update-v4",
  "plan-update-asset", "plan-update-dependency", "plan-update-local-edits", "plan-update-removal"]

describe("plans from the binary", () => {
  // What the Updates view shows for `list`'s envelope in `filter`, as Model.shownOf
  // gives it; one addon's row, as Enter on it passes.
  const shownFrom = (list, filter) => M.updateRows(M.reduceList(fixture(list)), filter, []).map(M.shownOf)
  const fooRow = (list) => shownFrom(list, "retail").filter((s) => Object.is(s.addon, "Foo"))
  // A preview by its fixture's name, or an envelope derived from one.
  const envOf = (preview) => (preview instanceof Object ? preview : fixture(preview))
  const decide = (spec, preview) => M.previewDecision(Object.assign({ again: false, path: "update" }, spec), envOf(preview))
  const match = (list, preview) => decide({ mode: "match", shown: fooRow(list) }, preview)
  const copy = (name) => JSON.parse(JSON.stringify(fixture(name)))
  const texts = (d) => d.sheet.effects.map((e) => e.text)
  const after = ". Nothing ran; here is what would happen now."

  test("a routine matching update applies its plan directly", () => {
    const d = match("plan-list", "plan-update-routine")
    expect(["plan-list + plan-update-routine", d.kind]).toEqual(["plan-list + plan-update-routine", "direct"])
    const argv = M.cliArgv(d.plan.argv, opts({ plan: d.plan })).argv
    expect(["the apply argv", argv.slice(-4), argv.includes("--dry-run"), argv.includes("--if-match")])
      .toEqual(["the apply argv", ["--progress", "json", "apply", d.plan.planId], false, false])
  })

  test("the apply's result reads as the update's", () => {
    const view = M.applyResult(fixture("plan-update-routine-apply"))
    // One addon on one client, named (omad-sm4a4); with no status read, by its client's id.
    expect(["plan-update-routine-apply", M.resultLine(view)]).toEqual(["plan-update-routine-apply", "Updated Foo on retail"])
    expect(["plan-update-routine-apply", view.commands.some((c) => c.action === "undo" || c.action === "undo_run")])
      .toEqual(["plan-update-routine-apply", true])
    expect(M.resultLine(M.applyResult(fixture("plan-update-all-apply")))).toBe("Updated 3 addons on 2 clients")
  })

  test("nothing to do refreshes", () => {
    const d = match("plan-list-after", "plan-update-noop")
    expect(["plan-update-noop", d.kind, d.line]).toEqual(["plan-update-noop", "refresh", ""])
  })

  test("update all applies when every row matches", () => {
    const shown = shownFrom("plan-list-after", "")
    expect(["plan-list-after rows", shown.map((s) => s.target_id + "/" + s.addon)]).toEqual(["plan-list-after rows", ["era/Bar", "era/Foo", "retail/Bar"]])
    const d = decide({ mode: "match", shown: shown }, "plan-update-all")
    expect(["plan-update-all", d.kind]).toEqual(["plan-update-all", "direct"])
    const fewer = decide({ mode: "match", shown: shown.slice(1) }, "plan-update-all")
    expect(["one row fewer", fewer.kind, fewer.heading, fewer.sheet.stale, fewer.sheet.title]).toEqual(["one row fewer", "dialog",
      "Changed since you looked: Also: Update Bar v1 → v2 on era (not in the view)",
      "Changed since you looked: Also: Update Bar v1 → v2 on era (not in the view)", "Update 3 addons on 2 clients?"])
    // Every item, each client's under its name.
    expect(fewer.sheet.items.map((i) => [i.header, i.text])).toEqual([["era", "Bar v1 → v2"], ["", "Foo v1 → v2"], ["retail", "Bar v1 → v2"]])
  })

  test("a moved release opens the dialog as changed", () => {
    const d = match("plan-moved-list", "plan-update-moved")
    expect(["plan-update-moved", d.kind, d.sheet.stale, d.sheet.lead, d.sheet.items]).toEqual(["plan-update-moved", "dialog",
      "Changed since you looked: Foo v3 is now the newest", "This updates Foo on retail from v1 to v3.", []])
  })

  test("another asset opens the dialog as changed", () => {
    const d = match("plan-asset-list", "plan-update-asset")
    expect(["plan-update-asset", d.kind, d.heading]).toEqual(["plan-update-asset", "dialog",
      "Changed since you looked: Foo v2 comes in another file now (Foo-retail.zip)"])
  })

  test("another source opens the dialog as changed (derived)", () => {
    const preview = copy("plan-update-routine")
    preview.data.approval.selection[0].source = "wowi"
    const d = match("plan-list", preview)
    expect(["derived: plan-update-routine from wowi", d.kind, d.heading]).toEqual(["derived: plan-update-routine from wowi", "dialog",
      "Changed since you looked: Foo comes from wowi now"])
  })

  test("a dependency added opens the dialog naming it", () => {
    const d = match("plan-dependency-list", "plan-update-dependency")
    expect(["plan-update-dependency", d.kind, d.heading, d.sheet.lead, d.sheet.items, texts(d)]).toEqual(["plan-update-dependency", "dialog", "",
      "This updates Foo on retail from v1 to v2.", [], ["Also installs LibFoo 1.0, which Foo needs."]])
  })

  test("local edits replaced open the dialog", () => {
    const d = match("plan-local-edits-list", "plan-update-local-edits")
    expect(["plan-update-local-edits", d.kind, d.heading, texts(d)])
      .toEqual(["plan-update-local-edits", "dialog", "", ["Replaces 1 file you changed in Foo. Undo brings it back."]])
  })

  test("extra removals open the dialog", () => {
    const d = match("plan-removal-list", "plan-update-removal")
    expect(["plan-update-removal", d.kind, d.heading, texts(d)])
      .toEqual(["plan-update-removal", "dialog", "", ["Removes the folder Foo_Options. Undo brings it back."]])
  })

  test("a full store runs nothing (derived)", () => {
    const preview = copy("plan-update-routine")
    preview.data.plan_id = null
    preview.data.plan_expires_at = null
    preview.commands = preview.commands.filter((c) => !Object.is(c.action, "apply"))
    preview.warnings = [{ code: "plan_not_stored", message: "the plan store is full", fix: "previews are kept again as plans expire", fix_argv: null }]
    const d = match("plan-list", preview)
    expect(["derived: plan-update-routine, store full", d.kind, d.fixText]).toEqual(["derived: plan-update-routine, store full", "refuse",
      "previews are kept again as plans expire"])
  })

  test("a stale, an expired and a missing plan preview again", () => {
    table([
      ["plan-apply-stale", "plan-apply-stale", [true, "Changed since you looked: a newer version came out, or the change is different now" + after]],
      ["plan-apply-expired", "plan-apply-expired", [true, "Changed since you looked: that was more than a day ago" + after]],
      ["plan-apply-not-found", "plan-apply-not-found", [true, "Changed since you looked: what you saw was cleared" + after]],
    ], (name) => [M.needsPreviewAgain(fixture(name)), M.staleText(fixture(name))])
  })

  test("a removal and an undo confirm through apply", () => {
    const removal = decide({ mode: "confirm", shown: [], path: "remove" }, "plan-remove")
    expect(["plan-remove", removal.kind, M.dialogText(removal), removal.sheet.confirmLabel, removal.sheet.destructive, removal.plan.destructive])
      .toEqual(["plan-remove", "dialog", "Remove Bar from retail?\nThis removes Bar v1 and its folder from retail. Undo brings it back.\n"
        + "Details:\nRemoves the folder Bar. Undo brings it back.", "Remove Bar", true, true])
    const undo = decide({ mode: "confirm", shown: [], path: "undo" }, "plan-undo")
    // Without History, the fallback: the change and its clients (omad-8c50i.65), and each
    // folder its two transactions put back, from their own folders (omad-8c50i.82).
    expect(["plan-undo", undo.kind, undo.sheet.title, undo.sheet.lead, undo.sheet.confirmLabel,
      undo.sheet.items.map((i) => i.text), undo.sheet.destructive, undo.plan.destructive])
      .toEqual(["plan-undo", "dialog", "Undo the update on era and retail?", "This puts era and retail back as they were before the update.",
        "Undo the update", ["Puts back the folder Bar as it was.", "Puts back the folder Foo as it was."], true, true])
    // With History read right after the change, the addons it takes back, by client.
    const named = decide({ mode: "confirm", shown: [], path: "undo", history: M.reduceHistory(fixture("plan-history")) }, "plan-undo")
    expect([named.sheet.title, named.sheet.lead, named.sheet.items.map((i) => [i.header, i.text]), named.sheet.confirmLabel]).toEqual([
      "Undo updating 2 addons?", "This takes Bar and Foo on era and retail back to the versions they had before the update.",
      [["era", "Bar v2 → v1"], ["", "Foo v2 → v1"], ["retail", "Bar v2 → v1"]], "Take 2 addons back"])
    expect(["plan-remove-apply", M.resultLine(M.applyResult(fixture("plan-remove-apply")))]).toEqual(["plan-remove-apply", "Removed Bar from retail"])
    expect(["plan-undo-apply", M.resultLine(M.applyResult(fixture("plan-undo-apply"))).indexOf("Undid the update on") === 0])
      .toEqual(["plan-undo-apply", true])
  })

  test("every preview that stored a plan offers exactly its apply", () => {
    for (const name of PLANNED_PREVIEWS) {
      const plan = M.planFrom(fixture(name))
      expect([name, plan !== null && M.PLAN_ID_PATTERN.test(plan.planId)]).toEqual([name, true])
    }
  })

  // ---- automatic updates (1n2p.36): what the background does with each preview, as
  // Service.autoUpdatePreviewed asks: `U`'s preview, a match of every client's rows.
  const autoAct = (shown, preview, again) => {
    const env = envOf(preview)
    return M.autoUpdatePreviewAct("ok", env, decide({ mode: "match", shown: shown, again: again === true }, env))
  }
  // As Service.autoUpdatePreview asks it (RG-63): `update --auto`, expecting the rows that
  // have settled.
  const everyRow = (list) => M.updateRequest("", M.updateRows(M.reduceList(fixture(list)), "", []), [], true).shown

  // RG-63: what waits, from the binary's own answers: Foo's v2 first seen just now, Bar's
  // and LittleWigs' settled, LittleWigs' newly needing BigWigs, which the planner then
  // first sees.
  test("an automatic update expects what has settled, and leaves a plan that holds more", () => {
    const status = M.reduceStatus(fixture("auto-status"))
    expect([status.targets[0].updates.tooNew, status.summary.updates.available, status.summary.updates.autoReady,
      M.updatesWaiting(status.targets)]).toEqual([1, 3, 2, 1])
    const lists = M.reduceList(fixture("auto-list"))
    const waits = Object.fromEntries(lists.targets[0].addons.map((a) => [a.name, a.autoEligibleAt]))
    expect([typeof waits.Foo, waits.Bar, waits.LittleWigs]).toEqual(["string", null, null])
    // The Updates rows: Foo says when an automatic update takes it; Update takes it now.
    const rows = M.updateRows(lists, "", status.targets, { nowMs: Date.now() })
    const foo = rows.find((r) => r.name === "Foo")
    expect(foo.kind).toBe("update")
    expect(foo.meta).toContain("Automatic update after " + M.autoAfterText(waits.Foo, Date.now()))
    expect(rows.find((r) => r.name === "Bar").meta).not.toContain("Automatic")
    // What the automatic preview expects: the settled rows, never Foo; `U` expects all.
    expect(everyRow("auto-list").map((r) => r.addon).sort()).toEqual(["Bar", "LittleWigs"])
    expect(M.updateRequest("", M.updateRows(lists, "", []), []).shown.map((r) => r.addon).sort())
      .toEqual(["Bar", "Foo", "LittleWigs"])
    expect(M.updateRequest("", [], [], true).template).toBe("update_all_auto")
    expect(M.updateRequest("retail", [], [], true).template).toBe("update_target")
    // The dry run held LittleWigs for BigWigs: not what was expected, left for the
    // player; had it expected Bar alone, the plan runs; one that takes nothing ends.
    const settled = everyRow("auto-list")
    table([
      ["LittleWigs held as well", [settled, "auto-preview"], "leave"],
      ["exactly Bar", [settled.filter((r) => r.addon === "Bar"), "auto-preview"], "run"],
      ["nothing taken", [settled, "auto-preview-nothing"], "none"],
    ], ([shown, preview]) => autoAct(shown, preview))
    // When it takes a release that waits: the time within a day, else with the day.
    const now = Date.parse("2026-11-14T18:52:00Z")
    expect(M.autoAfterText("2026-11-15T00:52:00Z", now)).toBe(M.clockText("2026-11-15T00:52:00Z"))
    expect(M.autoAfterText("2026-11-16T08:00:00Z", now)).toMatch(/^[A-Z][a-z]+ \d\d:\d\d$/)
    expect(M.autoAfterText(null, now)).toBe("")
  })

  // RG-82: Foo's v3 waits and its settled v2 goes meanwhile, which the list names by its
  // id; Bar's v3 waits alone. The row still offers v3, which Update takes.
  test("an automatic update expects the settled release that goes while the newest waits", () => {
    const lists = M.reduceList(fixture("auto-older-list"))
    const rows = M.updateRows(lists, "", [], { nowMs: Date.now() })
    expect(rows.filter((r) => r.kind === "update").map((r) => [r.name, r.latest, r.autoRelease, !!r.autoEligibleAt]))
      .toEqual([["Bar", "v3", null, true], ["Foo", "v3", "gh:o/foo@v2", true]])
    expect(M.updateRequest("", rows, []).shown.map((r) => [r.addon, r.to_version])).toEqual([["Bar", "v3"], ["Foo", "v3"]])
    const shown = everyRow("auto-older-list")
    expect(shown.map((r) => [r.addon, r.release_id, r.from_version])).toEqual([["Foo", "gh:o/foo@v2", "v1"]])
    // Matched by its id: another release is left, as is a plan that says less than the
    // list could not; and what a list did not say is not forgiven on any other row.
    const other = [{ ...shown[0], release_id: "gh:o/foo@v3" }]
    const silent = [{ ...shown[0], unsaid: undefined }]
    const more = [{ ...shown[0], from_version: null }]
    table([
      ["exactly Foo's v2", [shown, "auto-older-preview"], "run"],
      ["another release of Foo", [other, "auto-older-preview"], "leave"],
      ["a row that only lacks them", [silent, "auto-older-preview"], "leave"],
      ["a field it never said it lacks", [more, "auto-older-preview"], "leave"],
    ], ([rows, preview]) => autoAct(rows, preview))
    const plan = M.approvalOf(fixture("auto-older-preview").data.approval).selection
    expect(M.selectionMatches(shown, plan)).toBe(true)
    expect(M.selectionMatches(shown, [{ ...plan[0], asset: null }])).toBe(false)
  })

  test("an automatic update applies only a routine plan that is exactly the rows", () => {
    const rows = everyRow("plan-list-after")
    table([
      ["plan-update-all, every row", [rows, "plan-update-all"], "run"],
      ["fewer rows than the plan", [rows.slice(1), "plan-update-all"], "leave"],
      ["a preview after a refused plan", [rows, "plan-update-all", true], "leave"],
      ["nothing left to update", [rows, "plan-update-noop"], "none"],
      // Each preview that needs a sheet, even with exactly its own row shown.
      ["a moved release", [fooRow("plan-moved-list"), "plan-update-moved"], "leave"],
      ["another asset", [fooRow("plan-asset-list"), "plan-update-asset"], "leave"],
      ["a new dependency", [fooRow("plan-dependency-list"), "plan-update-dependency"], "leave"],
      ["local edits replaced", [fooRow("plan-local-edits-list"), "plan-update-local-edits"], "leave"],
      ["a folder removed", [fooRow("plan-removal-list"), "plan-update-removal"], "leave"],
    ], ([shown, preview, again]) => autoAct(shown, preview, again))
  })

  test("a non-routine plan is never applied automatically, whatever the rows", () => {
    for (const name of PLANNED_PREVIEWS) {
      const env = fixture(name)
      for (const list of ["plan-list", "plan-list-after"]) {
        for (const shown of [everyRow(list), fooRow(list)]) {
          if (autoAct(shown, env) !== "run") continue
          expect([name, env.data.approval.routine, M.planFrom(env).destructive]).toEqual([name, true, false])
        }
      }
    }
    const derived = (edit) => {
      const preview = copy("plan-update-all")
      edit(preview.data.approval)
      return autoAct(everyRow("plan-list-after"), preview)
    }
    table([
      ["not routine", (a) => { a.routine = false }, "leave"],
      ["a reason against it", (a) => { a.routine = false; a.reasons = ["force"] }, "leave"],
      ["another source", (a) => { a.selection[0].source = "wowi" }, "leave"],
    ], derived)
  })

  test("an automatic update stops on a failure that would come back, and leaves what may pass", () => {
    const failed = (command, code, retryable) => {
      const env = copy("failure")
      env.command = command
      env.error.code = code
      env.error.retryable = retryable
      return env
    }
    const unkept = copy("plan-update-all")
    unkept.data.plan_id = null
    const preview = (outcome, env) => M.autoUpdatePreviewAct(outcome, env, decide({ mode: "match", shown: [] }, env || {}))
    table([
      ["a failed preview", ["failed", failed("update", "source_unavailable", false)], "stop"],
      ["a preview that kept no plan", ["ok", unkept], "stop"],
      ["the lock", ["failed", failed("update", "locked", true)], "leave"],
      ["no answer in time", ["timeout", null], "leave"],
      ["a child let go", ["stuck", null], "leave"],
    ], ([outcome, env]) => preview(outcome, env))
    const partial = copy("plan-update-all-apply")
    partial.partial = true
    table([
      ["every client committed", ["ok", fixture("plan-update-all-apply")], "done"],
      ["some clients changed, others failed", ["ok", partial], "stop"],
      ["the plan went stale before it ran", ["failed", failed("apply", "plan_stale", false)], "leave"],
      ["the plan is gone", ["failed", failed("apply", "plan_not_found", false)], "leave"],
      ["the lock", ["failed", failed("apply", "locked", true)], "leave"],
      ["a failure", ["failed", failed("apply", "download_failed", false)], "stop"],
      ["no answer in time", ["timeout", null], "leave"],
    ], ([outcome, env]) => M.autoUpdateApplyAct(outcome, env))
  })

  test("an automatic update's notifications carry counts and client names only", () => {
    const targets = M.reduceStatus(fixture("status-updates"), NOW).targets
    const name = (id) => M.sheetClient(targets, id, "")
    const facts = M.autoUpdateFacts(fixture("plan-update-all-apply"), targets)
    expect(facts).toEqual({ count: 3, targets: [name("era"), name("retail")] })
    expect(M.autoUpdateFacts(fixture("failure"), targets)).toEqual({ count: 0, targets: [] })
    // "-u", urgency, title, body, then the click: this widget's panel at a view, the
    // command's words one argument each after --exec.
    const tail = (argv) => argv.slice(-9)
    const click = (view) => ["--exec", "omarchy-shell", "x.id", "show", view]
    table([
      ["several on two clients", { count: 3, targets: ["Classic Era", "Retail"] },
        ["-u", "low", "Addons updated", "Updated 3 addons on Classic Era and Retail · Undo is in History", ...click("history")]],
      ["one", { count: 1, targets: ["Retail"] },
        ["-u", "low", "Addons updated", "Updated 1 addon on Retail · Undo is in History", ...click("history")]],
      ["no client named", { count: 2, targets: [] },
        ["-u", "low", "Addons updated", "Updated 2 addons · Undo is in History", ...click("history")]],
    ], (f) => tail(M.autoUpdateToastArgv(f, "x.id")))
    table([
      ["where it failed", { count: 2, targets: ["Retail"], message: "a secret" },
        ["-u", "normal", "Automatic updates are off", "An automatic update on Retail failed. Turn them on again in Settings.", ...click("")]],
      ["nowhere named", {},
        ["-u", "normal", "Automatic updates are off", "An automatic update failed. Turn them on again in Settings.", ...click("")]],
    ], (f) => tail(M.autoUpdateStoppedToastArgv(f, "x.id")))
    // No shell reads the click command: a word a shell would read stays one argument, as
    // it is, and the tool's own check (one argument with a space is a whole command
    // passed by mistake) never meets it, since the command is always four words.
    expect(M.resultToastArgv("x", true, "it's; echo $HOME").slice(-4)).toEqual(["omarchy-shell", "it's; echo $HOME", "show", ""])
    for (const argv of [M.resultToastArgv("x", true, "id"), M.errorToastArgv({ names: ["A"], counts: [1], targets: [] }, "id")]) {
      expect(argv.slice(argv.indexOf("--exec") + 1).length).toBe(4)
    }
  })
})

// --------------------------------------------------- repairs from the binary (G2)

// The doctor's repairs as the real binary answered the widget's own argv (step 1's
// repair_fixtures): the credential repair previewed, bound, undone through its stored
// plan, gone stale; a set-aside row and its explanation. A renamed key in the doctor's
// report, the undo's data or status's issues fails here.
describe("repairs from the binary", () => {
  // ubs:ignore — failure-mode ids, not secrets
  const CREDENTIAL = "fm-secrets-credential-file-mode"
  const SET_ASIDE = "fm-concurrency_primitives-journal-too-new"
  const context = fixture("repair-context")
  const targets = M.reduceStatus(fixture("repair-status")).targets
  const credentialRow = () => {
    const status = M.reduceStatus(fixture("repair-status"))
    const rows = M.issueRows(M.issueSections(status.targets, [], "", status.issues))
    return rows.find((r) => r.kind === "problem" && r.fix && r.fix.slots.fm === CREDENTIAL) // ubs:ignore — a failure-mode id, not a secret
  }
  const rawIssue = () => fixture("repair-status").data.issues.find((i) => i.id === CREDENTIAL)
  const setAsideIssue = () => fixture("setaside-status").data.targets.find((t) => t.id === "retail").issues.find((i) => i.id === SET_ASIDE)

  test("the credential issue reduces to a Fix", () => {
    const row = credentialRow()
    // The fix button has no tooltip (omad-vqkd).
    expect(row && { fix: row.fix, action: row.action, hint: row.hint, forced: row.forced, tip: row.buttons[0].tooltip })
      .toEqual({ fix: { template: "doctor_fix", slots: { fm: CREDENTIAL }, label: "Repair: " + rawIssue().title }, action: null,
        hint: undefined, forced: false, tip: "" })
    expect(M.classifyCliArgv(rawIssue().remediation.argv).reason).toBe("own_flow_only")
    expect(row.explain.runnable).toBe(true)
  })

  test("the argv bun builds is the one the scene ran", () => {
    const fix = credentialRow().fix
    const ran = fixture("repair-argv")
    const build = (extra) => M.buildArgv(fix.template, fix.slots, opts(Object.assign({ label: "Fixture" }, extra))).argv.slice(1)
    expect(build({ preview: true })).toEqual(ran.preview)
    expect(build({ token: fixture("repair-preview").precondition })).toEqual(ran.bound)
  })

  test("the preview is a dialog with the chmod line", () => {
    const fix = credentialRow().fix
    const decision = M.doctorPreviewDecision(fix, fixture("repair-preview"), context, targets)
    const sheet = decision.sheet
    expect([decision.kind, sheet.title, sheet.lead, sheet.items.map((i) => i.text), sheet.effects, sheet.details, sheet.confirmLabel, sheet.destructive,
      decision.token]).toEqual(["dialog", fix.label + "?", "This makes the change below to repair it. Undo last reverts it.",
      ["chmod 0600 <config>/credentials/github (was 0644)"], [], [], "Repair", false, fixture("repair-preview").precondition])
  })

  test("the run is a repair the footer can undo", () => {
    const run = fixture("repair-run")
    const result = M.doctorResult(run)
    expect([result.repaired, result.undoable, result.report]).toEqual([true, true, true])
    expect(M.resultLine(run, context, targets)).toBe("Repaired: chmod 0600 <config>/credentials/github (was 0644)")
    // Its own undo hint is the doctor's flow, never a button: the Undo is Undo last's.
    expect(M.classifyCliArgv(run.undo_argv).reason).toBe("own_flow_only")
    expect(run.commands.map((c) => M.classifyCliArgv(c.argv).reason)).toEqual(["own_flow_only"])
  })

  test("status after names the repair", () => {
    const change = M.reduceStatus(fixture("repair-status-after")).lastChange
    const argv = fixture("repair-status-after").data.last_change.undo.argv
    expect([change.kind, change.label, change.undo.runnable, change.undo.destructive]).toEqual(["repair", "Undo repair", true, true])
    expect(M.resultUndo({ repair: true, statusSeen: true }, change).argv).toEqual(argv)
    expect(argv.slice(0, 3)).toEqual(["omaddons", "undo", "--run"])
    expect(M.resultUndo({ repair: true, statusSeen: false }, change)).toBeNull()
  })

  test("the undo preview confirms through its plan", () => {
    const env = fixture("repair-undo-preview")
    const decision = M.previewDecision({ mode: "confirm", shown: [], again: false, path: "undo", context, targets }, env)
    expect([decision.kind, decision.plan.planId]).toEqual(["dialog", env.data.plan_id])
    // omad-8c50i.65: what the repair's undo does, and its approval's reason under Details.
    expect([decision.sheet.title, decision.sheet.lead, decision.sheet.items.map((i) => i.text), decision.sheet.confirmLabel,
      decision.sheet.destructive, decision.sheet.details.map((d) => d.text)]).toEqual(["Undo the repair?", "This reverses what the repair changed.",
      ["chmod 0644 <config>/credentials/github (readable by other users again)"], "Undo the repair", true,
      ["Undoes the change. Redo, in History, makes it again."]])
  })

  test("the undo's apply reads as an undo", () => {
    expect(M.resultLine(M.applyResult(fixture("repair-undo-apply")))).toBe("Undid the repair (1 change)")
    expect(M.needsPreviewAgain(fixture("repair-undo-apply"))).toBe(false)
  })

  test("a stale bound run previews again", () => {
    const stale = fixture("repair-stale")
    expect([stale.error.code, M.doctorResult(stale).error.code]).toEqual(["plan_stale", "plan_stale"])
    expect(M.staleText(stale)).toBe("Changed since you looked: the files this repair checks. Nothing ran; here is what would happen now.")
  })

  test("the set-aside row is text with its explanation", () => {
    const status = M.reduceStatus(fixture("setaside-status"))
    const row = M.issueRows(M.issueSections(status.targets, [], "", status.issues))
      .find((r) => r.kind === "problem" && r.severity === "P0")
    expect(row && { fix: row.fix, action: row.action, forced: row.forced, text: row.text })
      .toEqual({ fix: null, action: null, forced: true, text: setAsideIssue().remediation.command })
    expect(M.classifyCliArgv(setAsideIssue().remediation.argv).reason).toBe("consent_flag")
    const explain = fixture("setaside-explain")
    const lines = M.explainLines(explain, context, M.reduceStatus(fixture("setaside-status")).targets)
    expect(lines[0]).toBe(explain.failure_mode.title)
    expect(lines).toContain("Its repair needs your deliberate consent: read this, then run the command below in a terminal")
    expect(lines).toContain("  In a terminal: " + setAsideIssue().remediation.command)
    // No path below a WTF/ (the failure mode's prose may name the folder itself).
    expect(lines.filter((l) => /WTF\/[^\s]/.test(l))).toEqual([])
    // The journal's path reads below omaddons' own state folder.
    expect(lines.some((l) => l.startsWith("  journal: <state>/journal/"))).toBe(true)
  })

  test("a doctor gc remediation is text", () => {
    // Derived: a gc row needs over 200 fix runs to appear, and only the verdict is tested.
    const env = fixture("repair-status")
    const gc = ["omaddons", "doctor", "gc", "--before", "30d", "--dry-run"]
    env.data.issues[0].remediation = { command: gc.join(" "), argv: gc, destructive: true }
    env.data.issues[0].auto_fixable = false
    const status = M.reduceStatus(env)
    const row = M.issueRows(M.issueSections(status.targets, [], "", status.issues))[0]
    expect([row.text, row.action, row.fix, M.classifyCliArgv(gc).reason]).toEqual([gc.join(" "), null, null, "doctor_gc"])
  })
})

// --------------------------------------------------- the addon page (1n2p.23)

// The page over what the binary wrote: `list -v` (Foo on era and retail, one release
// behind), `info --changelog` of Foo on retail (its about, TOC and notes), `errors`
// (Foo's errors on retail) and `status`'s clients.
// 1n2p.24: an addon page's Versions, over the binary's scene (versions_fixtures): Foo
// v1, v2 (its latest) and the beta v3, listed newest first; its channel switched to beta
// (v3), then v1 installed as a fixed version (a downgrade, pinned).
describe("an addon page's Versions", () => {
  const targets = () => M.reduceStatus(fixture("versions-status"), NOW).targets
  const read = (env) => ({ selection: { ref: "gh:o/foo" }, data: env ? M.reduceInfo(env) : null, failed: "" })
  const versions = (lists, extra) => M.addonPage(Object.assign({ name: "Foo", ref: "gh:o/foo", lists: M.reduceList(fixture(lists)),
    info: null, errors: null, statusTargets: targets(), nowMs: NOW, versionsFor: "retail",
    releasesRead: read(fixture("versions-releases")) }, extra || {}))
  const lines = (p) => p.versions.lines.map((l) => [l.kind, l.title, l.meta, l.chips.map((c) => c.text), l.request ? l.request.template : ""])

  // omad-z3ur: the release notes are lines after the open Versions' lines, each indexed
  // where the cursor finds it.
  test("with Versions open, the release notes come after their lines", () => {
    const info = M.reduceInfo(fixture("changelog"))
    const p = versions("versions-list-beta", { info })
    const count = p.clients.length + p.versions.lines.length
    expect(p.versions.lines.length).toBeGreaterThan(0)
    expect(p.notes.map((n) => n.index)).toEqual(p.notes.map((_, i) => count + i))
    expect(p.lines.slice(count).map((l) => l.kind)).toEqual(p.notes.map(() => "note"))
    p.lines.forEach((l, i) => { if (l.index !== undefined) expect(l.index).toBe(i) })
  })

  test("the releases reduce newest first, each with its channel and a hint per client", () => {
    const info = M.reduceInfo(fixture("versions-releases"))
    // The newest stable release keeps latest's verdict; the others are judged by their own
    // release.json, which declares Retail (omad-8c50i.79).
    expect(info.releases.map((r) => [r.version, r.channel, r.compat.retail])).toEqual([["v3", "beta", "declared"],
      ["v2", "stable", "verified"], ["v1", "stable", "declared"]])
    expect(info.releasesWhy).toBe("")
    // A read without --releases has none.
    expect(M.reduceInfo(fixture("changelog")).releases).toBeNull()
  })

  test("following beta: the channels with their newest, each release with what it is", () => {
    // Its dates in UTC, whatever this machine's zone.
    const zone = process.env.TZ
    process.env.TZ = "UTC"
    let p
    try {
      p = versions("versions-list-beta")
    } finally {
      if (zone === undefined) delete process.env.TZ
      else process.env.TZ = zone
    }
    expect([p.versions.open, p.versions.client, p.versions.state]).toEqual([true, "Retail", ""])
    expect(lines(p)).toEqual([
      ["channel", "Follow stable releases", "newest listed: v2", [], "update_channel"],
      ["channel", "Follow betas", "newest listed: v3", ["following"], ""],
      ["channel", "Follow alphas", "none listed", [], "update_channel"],
      ["release", "v3", "1 Nov 2026 · beta releases · works here", ["installed"], ""],
      ["release", "v2", "1 Nov 2026 · works here", [], "install_version"],
      ["release", "v1", "1 Nov 2026 · works here", [], "install_version"],
    ])
    // The cursor walks them after the client line.
    expect(p.lines.map((l) => l.index === undefined ? "client" : l.index)).toEqual(["client", 1, 2, 3, 4, 5, 6])
    const stable = p.versions.lines[0].request
    expect(stable).toEqual({ template: "update_channel", slots: { target: "retail", channel: "stable", addon: "Foo" },
      label: "Follow stable releases of Foo on Retail" })
    const v1 = p.versions.lines[5].request
    // `addon`: the page's name for its failure's words, never a slot (omad-8c50i.85).
    // `pinAsk` (omad-8c50i.87): installed unpinned, then asked whether to pin it there,
    // v3 (a beta, which this beta-following Foo takes) being newer. It names the client,
    // the ref and the version the install's answer is matched on (Service.askPin).
    expect(v1).toEqual({ template: "install_version", slots: { target: "retail", version: "v1", ref: "gh:o/foo" },
      label: "Install Foo v1 on Retail", addon: "Foo", pinAsk: { target: "retail", ref: "gh:o/foo", version: "v1" } })
    expect(p.versions.lines[4].request.pinAsk).toEqual({ target: "retail", ref: "gh:o/foo", version: "v2" })
    // Each builds as its preview, the version and the channel one element each; the
    // version unpinned.
    for (const r of [stable, v1]) {
      const argv = M.buildArgv(r.template, r.slots, opts({ preview: true, label: r.label })).argv
      expect(argv.slice(argv.indexOf("--dry-run") + 1)).toEqual(r.template === "install_version"
        ? ["install", "-t", "retail", "--version=v1", "--no-pin", "--", "gh:o/foo"] : ["update", "-t", "retail", "--channel=stable", "--", "Foo"])
    }
  })

  // omad-8c50i.87: the question after a version's install is asked only when a newer
  // release on the channel it follows would come back with the next update.
  test("a version asks whether to pin it only when a newer release would come back", () => {
    const asks = (p) => p.versions.lines.filter((l) => l.kind === "release" && l.request)
      .map((l) => [l.title, l.request.pinAsk ? l.request.pinAsk.version : null])
    // Following stable at v2: v3 is a beta, which an update on stable never takes, so
    // nothing is held back by a pin there; v1 has v2 newer.
    expect(asks(versions("versions-list-stable"))).toEqual([["v3", null], ["v1", "v1"]])
    // Following betas at v3: v3, a beta, comes back over v2 and v1.
    expect(asks(versions("versions-list-beta"))).toEqual([["v2", "v2"], ["v1", "v1"]])
    // Not installed here (no record): followed as stable; v3, a beta, holds nothing.
    const absent = M.reduceList(fixture("versions-list-stable"))
    for (const t of absent.targets) t.addons = t.addons.filter((a) => a.name !== "Foo")
    const none = M.addonPage({ name: "Foo", ref: "gh:o/foo", lists: absent, info: null, errors: null,
      statusTargets: targets(), nowMs: NOW, versionsFor: "retail", releasesRead: read(fixture("versions-releases")) })
    expect(asks(none)).toEqual([["v3", null], ["v2", null], ["v1", "v1"]])
  })

  test("a fixed version: its pin with why, and the undo of that update first", () => {
    const history = M.reduceHistory(fixture("versions-history"))
    const p = versions("versions-list-fixed", { history: history })
    const all = lines(p)
    expect(all[0][0]).toBe("undo")
    expect(all[0][1].indexOf("Undo the update from ")).toBe(0)
    expect(p.versions.lines[0].request.template).toBe("undo_run_target")
    expect(p.versions.lines[0].request.slots.target).toBe("retail")
    expect(all.filter((l) => l[0] === "release").map((l) => [l[1], l[3], l[4]])).toEqual([
      ["v3", [], "install_version"], ["v2", [], "install_version"], ["v1", ["installed", "installed as a fixed version"], ""]])
    // Following stable again (the fixed install kept the channel it had: beta).
    expect(all.filter((l) => l[0] === "channel").map((l) => l[3])).toEqual([[], ["following"], []])
    // No line has a state glyph (omad-8c50i.47): the undo, channel and release lines say
    // what they are in their titles, as do the client lines.
    expect(p.versions.lines.concat(p.clients).filter((l) => "glyph" in l).map((l) => l.key)).toEqual([])
    expect(all.filter((l) => l[0] === "channel").map((l) => l[1])).toEqual(["Follow stable releases", "Follow betas", "Follow alphas"])
  })

  // omad-8c50i.87: a version from Versions went in unpinned, and Pin it, the question
  // after, pinned it: the pin is the player's.
  test("a version pinned by the question after its install: pinned by you", () => {
    const unpinned = versions("versions-list-unpinned", { history: M.reduceHistory(fixture("versions-history")) })
    expect(unpinned.versions.lines.filter((l) => l.title === "v1").map((l) => l.chips.map((c) => c.text))).toEqual([["installed"]])
    const p = versions("versions-list-fixed", { history: M.reduceHistory(fixture("versions-history-pinned")) })
    expect(lines(p).filter((l) => l[0] === "release").map((l) => [l[1], l[3]])).toEqual([
      ["v3", []], ["v2", []], ["v1", ["installed", "pinned by you"]]])
  })

  test("closed, reading, failed, for another addon, or listing none", () => {
    expect(versions("versions-list-beta", { versionsFor: "" }).versions).toMatchObject({ open: false, lines: [] })
    expect(versions("versions-list-beta", { versionsFor: "" }).lines.length).toBe(1)
    const reading = versions("versions-list-beta", { releasesRead: read(null) })
    expect([reading.versions.state, reading.versions.lines.map((l) => l.kind)]).toEqual(["reading", ["channel", "channel", "channel"]])
    const failed = versions("versions-list-beta", { releasesRead: { selection: { ref: "gh:o/foo" }, data: null, failed: "GitHub asked to wait" } })
    expect([failed.versions.state, failed.versions.failed]).toEqual(["failed", "GitHub asked to wait"])
    // Another page's read is not this one's.
    const other = versions("versions-list-beta", { releasesRead: Object.assign(read(fixture("versions-releases")), { selection: { ref: "gh:o/bar" } }) })
    expect(other.versions.state).toBe("reading")
    // A source that serves only its latest says so; the channels stay.
    const env = fixture("versions-releases")
    env.data.releases = null
    env.data.releases_unavailable = { reason: "source_lists_latest_only" }
    const latest = versions("versions-list-beta", { releasesRead: read(env) })
    expect([latest.versions.why, latest.versions.lines.map((l) => [l.kind, l.meta])]).toEqual(["Its source offers only its newest release.",
      [["channel", ""], ["channel", ""], ["channel", ""]]])
  })

  // omad-8c50i.49: off GitHub a channel is only recorded (README "Sources and refs"), so
  // Versions shows no channel to switch to: only one other than stable it already
  // follows, and Follow stable releases, its way back.
  test.each([
    // [ref, channel followed, the channel lines]
    ["wowi:23056", "beta", [["Follow stable releases", [], "update_channel"], ["Follow betas", ["following"], ""]]],
    ["wowi:23056", "alpha", [["Follow stable releases", [], "update_channel"], ["Follow alphas", ["following"], ""]]],
    ["wowi:23056", "stable", []],
    ["wowace:bug-grabber", "stable", []],
    ["wowace:bug-grabber#r152", "beta", [["Follow stable releases", [], "update_channel"], ["Follow betas", ["following"], ""]]],
    ["gh:o/foo", "stable", [["Follow stable releases", ["following"], ""], ["Follow betas", [], "update_channel"],
      ["Follow alphas", [], "update_channel"]]],
  ])("the channel lines of an installed %p following %p", (ref, channel, want) => {
    const lists = M.reduceList(fixture("versions-list-beta"))
    lists.targets.forEach((t) => t.addons.forEach((a) => { a.ref = ref; a.channel = channel }))
    const env = fixture("versions-releases")
    if (!M.listsReleases(ref)) {
      env.data.releases = null
      env.data.releases_unavailable = { reason: "source_lists_latest_only" }
    }
    const p = M.addonPage({ name: "Foo", ref: ref, lists: lists, info: null, errors: null, statusTargets: targets(), nowMs: NOW,
      versionsFor: "retail", releasesRead: { selection: { ref: ref }, data: M.reduceInfo(env), failed: "" } })
    const channels = p.versions.lines.filter((l) => l.kind === "channel")
    expect(channels.map((l) => [l.title, l.chips.map((c) => c.text), l.request ? l.request.template : ""])).toEqual(want)
    // The way back to stable is that one switch, on that client.
    const back = channels.find((l) => l.channel === "stable" && l.request)
    if (back) expect(back.request.slots).toEqual({ target: "retail", channel: "stable", addon: "Foo" })
    if (!M.listsReleases(ref)) expect(p.versions.why).toBe("Its source offers only its newest release.")
  })

  test("a version that cannot be passed whole is shown, never offered", () => {
    const env = fixture("versions-releases")
    env.data.releases[2].version = "--force"
    env.data.releases[1].version = "v 2"
    const p = versions("versions-list-beta", { releasesRead: read(env) })
    const offered = p.versions.lines.filter((l) => l.kind === "release").map((l) => [l.title, !!l.request, l.meta.indexOf("can't be passed") !== -1])
    expect(offered).toEqual([["v3", false, false], ["v 2", false, true], ["--force", false, true]])
    for (const bad of ["--force", "v 2", "-x", "", "a\nb", "x".repeat(129)]) {
      expect(reasonOf(() => M.buildArgv("install_version", { target: "retail", version: bad, ref: "gh:o/foo" }, opts({ preview: true }))))
        .toBe(bad === "" ? "bad_value" : "bad_version")
    }
    expect(reasonOf(() => M.buildArgv("update_channel", { target: "retail", channel: "nightly", addon: "Foo" }, opts({ preview: true }))))
      .toBe("bad_channel")
  })

  // omad-8c50i.87: a version installs unpinned, and its sheet says the next update brings
  // back the newest; no sheet says it pins.
  test("the sheets: a channel switch, and a downgrade that says it stays unpinned", () => {
    const targets = [{ id: "retail", key: "", displayName: "Retail" }]
    const spec = (unpinned) => ({ mode: "confirm", shown: [], again: false, path: unpinned ? "install" : "update", context: CONTEXT, targets, unpinned })
    const channel = M.previewDecision(spec(false), fixture("versions-channel-preview"))
    expect(channel.kind).toBe("dialog")
    expect(channel.sheet.effects.map((e) => e.text)).toEqual(["Foo switches to beta releases."])
    const version = M.previewDecision(spec(true), fixture("versions-install-preview"))
    // The lead says it goes back, so no line does (omad-8c50i.88).
    expect(version.sheet.lead).toBe("This takes Foo on Retail from v3 back to v1.")
    expect(version.sheet.effects.map((e) => [e.kind, e.severity, e.text])).toEqual([
      ["unpinned", "normal", "Not pinned: the next update brings back the newest version."]])
    expect([version.sheet.details, JSON.stringify(version.sheet).indexOf("Pins it")]).toEqual([[], -1])
    // Any other install says nothing of a pin.
    expect(M.previewDecision(spec(false), fixture("versions-install-preview")).sheet.effects).toEqual([])
  })

  // omad-8c50i.87: once the version is in, the panel asks whether to pin it there: its
  // own words for Yes and No, the lead what a pin does, nothing listed.
  test("the question after a version's install: Pin it or Not now", () => {
    const s = M.pinAskSheet("BugSack", "v12.1.10")
    expect([s.title, s.lead, s.confirmLabel, s.cancelLabel, s.destructive]).toEqual(["Pin BugSack at v12.1.10?",
      "Pinned, it stays at this version until you unpin it.", "Pin it", "Not now", false])
    expect([s.items, s.effects, s.details]).toEqual([[], [], []])
    // Every other sheet keeps Cancel.
    expect(M.finishSheet({ "title": "x" }).cancelLabel).toBe("Cancel")
  })

  // omad-8c50i.87: what the install's apply put in place, by the name the CLI recorded,
  // which the question pins by; its preview put nothing in place.
  test("what an install put in place, by the name the CLI recorded", () => {
    const applied = M.applyResult(fixture("versions-install-apply"))
    expect(M.placedOf(applied)).toEqual([{ target: "retail", request: "gh:o/foo", name: "Foo", version: "v1" }])
    expect(M.placedOf(fixture("versions-install-preview"))).toEqual([])
    // Only what went in: an item unchanged, failed or with no name is no answer to pin by.
    const items = (statuses) => ({ data: { target: { id: "retail" }, items: statuses.map((s, i) => ({ status: s, name: i === 2 ? "" : "A" + i,
      request: "r" + i, to_version: "v1" })) } })
    expect(M.placedOf(items(["installed", "updated", "installed", "unchanged", "failed"])).map((p) => p.name)).toEqual(["A0", "A1"])
    for (const odd of [null, {}, { data: [] }, { data: { items: [] } }, { data: { target: {}, items: [{ status: "installed", name: "A", to_version: "v1" }] } }])
      expect(M.placedOf(odd)).toEqual([])
  })

  // omad-8c50i.80: a pasted GitHub source the binary names no one (`name` null, the real
  // answer for a ref neither installed nor in the catalog) offers, on each line without
  // the addon, what the page Search opens offers, Versions included. They open with its
  // releases alone, read and installed by ref, each change's label calling it what the
  // page's title does. The label is only the `--reason`: no slot carries the title.
  test("a pasted source no one names: Versions by ref, labelled by the page's title", () => {
    const status = M.reduceStatus(fixture("per-client-status"), NOW).targets
    const lists = M.reduceList(fixture("per-client-list"))
    const info = M.reduceInfo(fixture("info-gh-per-client"))
    expect([info.name, info.ref, info.about.title]).toEqual(["", "gh:o/vuh", "vuh"])
    const open = (extra) => M.addonPage(Object.assign({ lists, info, errors: null, statusTargets: status, nowMs: NOW }, extra))
    const buttons = (p) => p.clients.map((c) => [c.target, c.installed, c.actions.map((a) => a.tooltip)])
    const pasted = open({ name: "", link: "gh:o/vuh" })
    expect([pasted.title, pasted.name, pasted.ref]).toEqual(["vuh", "", "gh:o/vuh"])
    expect(buttons(pasted)).toEqual([
      ["cata", false, ["Look for an older version made for this client (v)"]],
      ["era", false, ["Install here (i)", "Look for an older version made for this client (v)"]],
      ["retail", false, ["Install here (i)", "Choose a version to install (v)"]],
    ])
    expect(buttons(pasted)).toEqual(buttons(open({ name: "vuh", ref: "gh:o/vuh" })))
    // By source kind, the named page's buttons: off GitHub no look-back for a client its
    // newest is not made for, and Versions only where its source lists releases.
    const names = (p) => p.clients.map((c) => [c.target, c.actions.map((a) => a.name)])
    table([
      ["WowAce", "wowace:vuh", [["cata", []], ["era", ["install"]], ["retail", ["install", "versions"]]]],
      ["WoWInterface", "wowi:23056", [["cata", []], ["era", ["install"]], ["retail", ["install"]]]],
      ["a URL", "url:https://example.com/vuh.zip", [["cata", []], ["era", ["install"]], ["retail", ["install"]]]],
    ], (ref) => {
      const as = Object.assign({}, info, { ref })
      const shown = names(open({ name: "", link: ref, info: as }))
      expect(shown).toEqual(names(open({ name: "vuh", ref, info: as })))
      return shown
    })

    const read = { selection: { ref: "gh:o/vuh" }, data: M.reduceInfo(fixture("releases-gh-per-client")), failed: "" }
    const versions = open({ name: "", link: "gh:o/vuh", versionsFor: "cata", releasesRead: read }).versions
    expect([versions.open, versions.client, versions.state]).toEqual([true, "Cataclysm 4.3.4 private server", ""])
    // Its releases alone: no record, so no channel to follow and no update to undo.
    expect(versions.lines.map((l) => [l.kind, l.title, l.chips.length, l.request ? l.request.template : ""])).toEqual([
      ["release", "v2", 0, "install_version"], ["release", "v1", 0, "install_version"]])
    const v2 = versions.lines[0].request
    expect([v2.slots, v2.label]).toEqual([{ target: "cata", version: "v2", ref: "gh:o/vuh" },
      "Install vuh v2 on Cataclysm 4.3.4 private server"])
    const argv = M.buildArgv(v2.template, v2.slots, opts({ preview: true, label: v2.label })).argv
    expect(argv.slice(argv.indexOf("--dry-run") + 1)).toEqual(["install", "-t", "cata", "--version=v2", "--no-pin", "--", "gh:o/vuh"])
    // v1 asks after (omad-8c50i.87), v2 being newer: no name on the page, so the
    // question names it as the install's answer does (Service.askPin).
    expect(versions.lines.map((l) => l.request.pinAsk)).toEqual([null, { target: "cata", ref: "gh:o/vuh", version: "v1" }])

    // The label's name, as the page's title: its source's title, else the pasted text;
    // a name first, where the page has one.
    const untitled = Object.assign({}, info, { about: Object.assign({}, info.about, { title: "" }) })
    const link = "https://github.com/o/vuh"
    table([
      ["its source's title", { name: "", link }, "Install vuh v2 on Cataclysm 4.3.4 private server"],
      ["no title from its source", { name: "", link, info: untitled }, "Install " + link + " v2 on Cataclysm 4.3.4 private server"],
      ["a name", { name: "Vuh", ref: "gh:o/vuh", info: untitled }, "Install Vuh v2 on Cataclysm 4.3.4 private server"],
    ], (extra) => open(Object.assign({ versionsFor: "cata", releasesRead: read }, extra)).versions.lines[0].request.label)

    // Before the read gives a ref, no line offers them, and none open.
    const reading = open({ name: "", link: "gh:o/vuh", info: null, reading: true, versionsFor: "cata" })
    expect([reading.ref, reading.clients.some((c) => c.actions.some((a) => a.name === "versions")), reading.versions.open])
      .toEqual(["", false, false])
  })
})

describe("the addon page", () => {
  const status = () => M.reduceStatus(fixture("status-updates"), NOW)
  const page = (extra) => M.addonPage(Object.assign({ name: "Foo", ref: "", lists: M.reduceList(fixture("list")),
    info: M.reduceInfo(fixture("changelog")), errors: M.reduceErrors(fixture("errors")), statusTargets: status().targets, nowMs: NOW }, extra || {}))

  test("info reduces to what the page reads, every link checked", () => {
    const info = M.reduceInfo(fixture("changelog"))
    expect([info.name, info.ref, info.about.homepage, info.aboutWhy, info.latest.version]).toEqual(["Foo", "gh:o/foo", "https://github.com/o/foo", "fetch_failed", "v2"])
    expect(info.installed.map((r) => [r.target, r.version, r.folders, r.toc.title])).toEqual([["retail", "v1", ["Foo"], "edited by hand"]])
    expect([info.changelog.entries.map((e) => e.version), info.changelog.moreUrl]).toEqual([["v2"], "https://github.com/o/foo/releases"])
    // A page link that is not https on a known host is no link.
    const env = fixture("changelog")
    env.data.about.homepage = "http://example.com/foo"
    env.data.changelog.more_url = "https://example.com/releases"
    const unsafe = M.reduceInfo(env)
    expect([unsafe.about.homepage, unsafe.changelog.moreUrl]).toEqual(["", ""])
    expect(M.reduceInfo(fixture("failure"))).toBeNull()
  })

  // omad-8c50i.52: `changelog_unavailable` is a bare reason, as the contract sends it;
  // `installed_changelog` is the installed release's own notes when nothing is newer.
  test("info keeps why no notes came, and the installed release's own", () => {
    const read = (data, drop) => {
      const env = fixture("changelog")
      Object.assign(env.data, data)
      for (const key of drop || []) delete env.data[key]
      return M.reduceInfo(env)
    }
    expect([
      read({ changelog: null, changelog_unavailable: "not_supported" }).changelogWhy,
      read({ changelog: null }, ["changelog_unavailable"]).changelogWhy,
      read({ changelog: null, changelog_unavailable: { reason: "not_supported" } }).changelogWhy,
    ]).toEqual(["not_supported", "", ""])
    const own = read({ installed_changelog: {
      entries: [{ version: "v2", text: "Fixes." }], more_url: "https://github.com/o/foo/releases/tag/v2" } }).installedChangelog
    expect([own.entries.map((e) => [e.version, e.text]), own.moreUrl, own.truncated])
      .toEqual([[["v2", "Fixes."]], "https://github.com/o/foo/releases/tag/v2", false])
    expect(read({ installed_changelog: { entries: [{ version: "v2", text: "Fixes." }], more_url: "https://example.com/v2" } })
      .installedChangelog.moreUrl).toBe("")
    expect([read({}, ["installed_changelog"]).installedChangelog, read({ installed_changelog: null }).installedChangelog,
      read({ installed_changelog: "v2" }).installedChangelog]).toEqual([null, null, null])
    // The real reads: Foo behind (no installed notes), and Foo at its newest.
    expect(M.reduceInfo(fixture("changelog")).installedChangelog).toBeNull()
    const current = M.reduceInfo(fixture("changelog-current"))
    expect([current.changelog.entries, current.changelog.moreUrl, current.changelogWhy,
      current.installedChangelog.entries.map((e) => [e.version, e.text]), current.installedChangelog.moreUrl])
      .toEqual([[], "https://github.com/o/foo/releases/tag/v2", "",
        [["v2", "Fixes the pull timer.\nBars load faster."]], "https://github.com/o/foo/releases"])
    const wowace = M.reduceInfo(fixture("info-wowace"))
    expect([wowace.changelog, wowace.changelogWhy, wowace.installedChangelog]).toEqual([null, "not_supported", null])
  })

  test("the page: what it is, each client, its notes, folders and errors", () => {
    const p = page()
    expect([p.title, p.name, p.ref, p.source, p.homepage, p.state, p.why])
      .toEqual(["edited by hand", "Foo", "gh:o/foo", "GitHub", "https://github.com/o/foo", "", "Its source didn't answer."])
    // Where it is installed first, each as an Addons row, so its actions run as there:
    // neither client has a backup, so neither restores its settings (omad-8c50i.74).
    expect(p.clients.filter((c) => c.installed).map((c) => [c.client, c.meta, c.primary, c.actions.map((a) => a.name)])).toEqual([
      ["Classic Era", "v1 installed · v2 available", "update", ["update", "pin", "remove", "versions"]],
      ["Retail", "v1 installed · v2 available", "update", ["update", "pin", "remove", "versions"]],
    ])
    expect(M.rowAction(p.clients[1].row, "update")).toMatchObject({ template: "update_addon", slots: { target: "retail", addon: "Foo" } })
    expect(p.clients[0].actions[0].tooltip).toBe("Update (u)")
    expect(p.notes.map((n) => [n.version, n.text])).toEqual([["v2", "Fixes the pull timer."]])
    expect(p.folders.map((f) => [f.client, f.folders])).toEqual([["Classic Era", ["Foo"]], ["Retail", ["Foo"]]])
    expect(p.errors.map((e) => [e.key, e.text])).toEqual([["a/retail/Foo", "5 errors on Retail · 2 new"]])
  })

  // omad-8c50i.53: under the name, where it comes from and who made it ("WowAce by
  // Funkeh"), the source word starting the line in sentence case; popularity and its last
  // change stay in `facts`, which never names the author.
  test.each([
    // [ref, about.author, the TOC's author, popularity and updated, byline, facts]
    ["gh:o/foo", "Tercio", "Someone", { stars: 12, days: 2 }, "GitHub by Tercio", "12 stars · updated 2 days ago"],
    ["wowace:bug-grabber", "", "Funkeh", null, "WowAce by Funkeh", ""],
    ["wowace:bug-grabber", "", "", null, "WowAce", ""],
    ["wowi:23056", "Tercio", "", { downloads: 515870 }, "WoWInterface by Tercio", "515.9k downloads"],
    ["tukui:elvui", "", "Elv", null, "Tukui by Elv", ""],
    ["git:https://codeberg.org/o/r", "", "Someone", null, "A git repository by Someone", ""],
    ["url:https://example.org/a.zip", "", "", null, "A file", ""],
    ["", "", "Funkeh", null, "by Funkeh", ""],
    ["", "", "", null, "", ""],
  ])("the byline of %p, by %p (its TOC: %p)", (ref, author, tocAuthor, popular, byline, facts) => {
    const info = M.reduceInfo(fixture("changelog"))
    info.ref = ref
    info.about = { summary: "", author: author, homepage: "", stars: popular && popular.stars !== undefined ? popular.stars : null,
      downloads: popular && popular.downloads !== undefined ? popular.downloads : null,
      updatedAt: popular && popular.days ? new Date(NOW - popular.days * 86400000).toISOString() : "" }
    info.installed[0].toc.author = tocAuthor
    // No installed record of the name, so a page without a ref takes none from a list.
    const p = page({ name: "Nobody", ref: ref, info: info })
    expect([p.ref, p.byline, p.facts]).toEqual([ref, byline, facts])
    expect(p.facts).not.toContain("by ")
    // `source` keeps its word for the code that reads it.
    expect(p.source).toBe(ref ? { "gh": "GitHub", "wowi": "WoWInterface", "tukui": "Tukui", "wowace": "WowAce", "git": "git" }[ref.split(":")[0]] || "a file" : "")
  })

  // omad-8c50i.51: what `y` says it copied, never the ref itself; that Search opens it
  // exactly when Search's box takes the ref.
  const HINT = ": paste it in Search to open its page"
  test.each([
    ["BugGrabber", "wowace:bug-grabber", "Copied BugGrabber's source" + HINT],
    ["BugGrabber", "wowace:bug-grabber#r152", "Copied BugGrabber's source" + HINT],
    ["Details!", "wowi:23056", "Copied Details!'s source" + HINT],
    ["Bartender4", "gh:Nevcairiel/Bartender4", "Copied Bartender4's source" + HINT],
    ["ElvUI", "tukui:elvui", "Copied ElvUI's source" + HINT],
    ["DBM", "git:https://github.com/DeadlyBossMods/DBM-Unified#main", "Copied DBM's source" + HINT],
    ["Quests", "url:https://github.com/o/q/releases/download/v1/Q.zip", "Copied Quests' source" + HINT],
    ["Foo", "file:/addons/Foo.zip", "Copied Foo's source"],
    ["Foo", "./Foo.zip", "Copied Foo's source"],
  ])("refCopied(%p, %p)", (name, ref, said) => {
    expect(M.refCopied(name, ref)).toBe(said)
    expect(said).not.toContain(ref)
    expect([ref, M.searchLink(ref) !== null]).toEqual([ref, said.endsWith(HINT)])
  })

  test("before its read answers, the local facts; a failed read says so", () => {
    const reading = page({ info: null, reading: true })
    expect([reading.title, reading.ref, reading.state, reading.notes, reading.clients.filter((c) => c.installed).length])
      .toEqual(["Foo", "gh:o/foo", "reading", [], 2])
    const failed = page({ info: null, failed: "omaddons info: network" })
    expect([failed.state, failed.failed]).toEqual(["failed", "omaddons info: network"])
  })

  // A page opened from a ref or link pasted into Search (1n2p.25): until its read answers
  // it names nothing and offers no install; then its name and the ref an install takes
  // are the read's, never the text typed (M3-D2).
  test("a pasted link's page takes its name and ref from its read, never from the text", () => {
    const link = "https://github.com/o/foo/releases/tag/v1"
    const before = page({ name: "", link, info: null, reading: true })
    expect([before.title, before.name, before.ref, before.link, before.state]).toEqual([link, "", "", link, "reading"])
    expect(before.clients.filter((c) => c.installed || c.primary === "install")).toEqual([])
    const after = page({ name: "", link })
    expect([after.title, after.name, after.ref, after.link]).toEqual(["edited by hand", "Foo", "gh:o/foo", link])
    expect(after.clients.filter((c) => c.installed).map((c) => c.client)).toEqual(["Classic Era", "Retail"])
    // A read that failed (a link the CLI refuses) names nothing either.
    const failed = page({ name: "", link: "url:https://example.com/x.zip", info: null, failed: "host_blocked" })
    expect([failed.name, failed.ref, failed.state]).toEqual(["", "", "failed"])
  })

  // omad-8c50i.75: a pasted source no record or catalog names (the real binary's answer
  // for an uncatalogued GitHub ref: `name` null) is titled by what its source calls the
  // project, else by the text pasted; a TOC's title and a name still come first. Its own
  // name stays "" until a read names it, so an install takes the read's ref (M3-D2).
  test("a pasted source nobody named is titled by its source", () => {
    const link = "https://github.com/Skada-Damage-Meter/Skada"
    const unnamed = M.reduceInfo(fixture("info-unnamed"))
    expect([unnamed.name, unnamed.ref, unnamed.about.title]).toEqual(["", "gh:Skada-Damage-Meter/Skada", "Skada"])
    // `about.title` set to `title`, on a copy of `info`.
    const titled = (info, title) => Object.assign({}, info, { about: Object.assign({}, info.about, { title }) })
    const named = M.reduceInfo(fixture("changelog"))
    const untocced = Object.assign({}, named, { installed: named.installed.map((r) => Object.assign({}, r, { toc: null })) })
    // (case, the page's read, [its title, its name])
    table([
      ["its source's title", unnamed, ["Skada", ""]],
      ["no title from its source", titled(unnamed, ""), [link, ""]],
      ["no about at all", Object.assign({}, unnamed, { about: null }), [link, ""]],
      ["a TOC's title first", titled(named, "foo-repo"), ["edited by hand", "Foo"]],
      ["a name first", titled(untocced, "foo-repo"), ["Foo", "Foo"]],
    ], (info) => {
      const p = page({ name: "", link, info })
      return [p.title, p.name]
    })
    // Before the read answers: the pasted text, and no name.
    const before = page({ name: "", link, info: null, reading: true })
    expect([before.title, before.name]).toEqual([link, ""])
  })

  // omad-8c50i.92: DBM's page was titled "<DBM Core> Main Core", DBM-Core's TOC title. A
  // TOC's title is the page's only when the TOC is the folder named like the addon.
  test("a page is titled by its TOC only when the TOC's folder is named like the addon", () => {
    const info = M.reduceInfo(fixture("changelog"))
    expect([info.installed[0].toc.folder, info.installed[0].toc.title]).toEqual(["Foo", "edited by hand"])
    // (case, the TOC's folder and title, [the page's title, its name])
    table([
      ["its_own_named_folder", ["Foo", "edited by hand"], ["edited by hand", "Foo"]],
      ["its_own_named_folder_in_another_case", ["FOO", "edited by hand"], ["edited by hand", "Foo"]],
      ["another_folder_of_it", ["Foo-Core", "<Foo Core> Main Core"], ["Foo", "Foo"]],
      ["no_folder_said", ["", "<Foo Core> Main Core"], ["Foo", "Foo"]],
      ["no_title", ["Foo", ""], ["Foo", "Foo"]],
    ], ([folder, title]) => {
      const read = M.reduceInfo(fixture("changelog"))
      read.installed[0].toc.folder = folder
      read.installed[0].toc.title = title
      const p = page({ info: read })
      return [p.title, p.name]
    })
  })

  test("an addon installed nowhere: each client's likelihood, and Install here where it likely loads", () => {
    const info = M.reduceInfo(fixture("changelog"))
    info.installed = []
    info.latest.compat = { "retail": "likely", "era": "unlikely" }
    const p = page({ name: "Skada", ref: "gh:skada/skada", info: info, errors: null })
    expect(p.clients.map((c) => [c.client, c.meta, c.primary])).toEqual([
      ["Classic Era", "not installed · not made for this client", ""],
      ["Retail", "not installed · probably works here", "install"],
    ])
    // A version of its own choosing where there is one (omad-8c50i.49): beside Install
    // here, as GitHub lists releases; and where its newest is not made for the client,
    // alone, to look for an older GitHub release that is.
    expect(p.clients[1].actions.map((a) => [a.name, a.tooltip])).toEqual([["install", "Install here (i)"],
      ["versions", "Choose a version to install (v)"]])
    expect(p.clients[0].actions.map((a) => [a.name, a.tooltip])).toEqual([["versions", "Look for an older version made for this client (v)"]])
  })

  // omad-8c50i.49: a line without the addon offers Versions only where it holds a version
  // to choose: where it works and the source lists releases, or on GitHub where its newest
  // is not made for the client. No verdict yet, or none, offers nothing.
  const CHOOSE = "Choose a version to install (v)"
  const OLDER = "Look for an older version made for this client (v)"
  test.each([
    // [ref, Retail's verdict ("" for none; "reading" or "failed" for no read), action names, Versions' tooltip]
    ["gh:o/foo", "verified", ["install", "versions"], CHOOSE],
    ["gh:o/foo", "declared", ["install", "versions"], CHOOSE],
    ["gh:o/foo", "likely", ["install", "versions"], CHOOSE],
    ["gh:o/foo", "unlikely", ["versions"], OLDER],
    ["gh:o/foo", "blocked", ["versions"], OLDER],
    ["wowace:bug-grabber", "likely", ["install", "versions"], CHOOSE],
    ["wowace:bug-grabber#v1.0", "likely", ["install", "versions"], CHOOSE],
    ["wowace:bug-grabber", "unlikely", [], ""],
    ["wowace:bug-grabber", "blocked", [], ""],
    ["wowace:bug-grabber#r152", "likely", ["install"], ""],
    ["wowace:bug-grabber#r43:tmp/trunk/!BugGrabber", "likely", ["install"], ""],
    ["wowi:23056", "likely", ["install"], ""],
    ["wowi:23056", "unlikely", [], ""],
    ["tukui:elvui", "declared", ["install"], ""],
    ["git:https://codeberg.org/o/r#main", "likely", ["install"], ""],
    ["url:https://github.com/o/foo/releases/download/v1/Foo.zip", "likely", ["install"], ""],
    ["file:/addons/Foo.zip", "likely", ["install"], ""],
    ["gh:o/foo", "", [], ""],
    ["gh:o/foo", "reading", [], ""],
    ["gh:o/foo", "failed", [], ""],
    ["", "likely", [], ""],
  ])("a line without the addon, from %p, verdict %p: %p", (ref, verdict, names, tooltip) => {
    const info = M.reduceInfo(fixture("changelog"))
    info.installed = []
    info.ref = ref
    info.latest.compat = verdict === "" ? {} : { "retail": verdict }
    const read = verdict === "reading" ? { info: null, reading: true } : (verdict === "failed" ? { info: null, failed: "fetch_failed" } : { info })
    const p = page(Object.assign({ name: "Skada", ref: ref, errors: null }, read))
    const line = p.clients.find((c) => c.target === "retail")
    expect(line.actions.map((a) => a.name)).toEqual(names)
    expect(line.actions.filter((a) => a.name === "versions").map((a) => a.tooltip)).toEqual(tooltip ? [tooltip] : [])
    expect(line.primary).toBe(names[0] === "install" ? "install" : "")
  })

  // omad-8c50i.78: `info` names the older version a GitHub look-back found for each
  // client the newest is not made for; an older binary sends none, and an entry the
  // page could not say is dropped.
  test.each([
    ["the CLI's answer", { "era": { "version": "v1", "release_id": "gh:o/vuh@v1", "compat": "declared" } },
      { "era": { "version": "v1", "compat": "declared" } }],
    ["an older binary's: none", undefined, {}],
    ["not a map", [{ "version": "v1", "compat": "declared" }], {}],
    ["no version", { "era": { "version": "", "compat": "declared" } }, {}],
    ["a compat word this panel does not know", { "era": { "version": "v1", "compat": "certain" } }, {}],
    ["not an entry", { "era": "v1" }, {}],
  ])("older_releases, %s", (_, older, expected) => {
    const env = fixture("changelog")
    env.data.latest.older_releases = older
    expect(M.reduceInfo(env).latest.olderReleases).toEqual(expected)
  })

  test("the per-client fixture names v1 for Classic Era alone", () => {
    expect(M.reduceInfo(fixture("info-gh-per-client")).latest.olderReleases).toEqual({ "era": { "version": "v1", "compat": "declared" } })
  })

  // omad-8c50i.78: where the newest is not made for a client and an older version is,
  // the line says which and Install here installs it, as `install` picks it there;
  // Versions stays beside it (omad-8c50i.49). An older version that does not load there,
  // none at all, or a newest that works, leaves the line as it was.
  test.each([
    // [case, Classic Era's verdict, its older version (null for none), the line's meta, its actions]
    ["declared for it", "unlikely", { "version": "v1", "compat": "declared" },
      "not installed · an older version, v1, works here", ["install", "versions"]],
    ["proved to load there", "blocked", { "version": "v1", "compat": "verified" },
      "not installed · an older version, v1, works here", ["install", "versions"]],
    ["proved not to load there", "blocked", { "version": "v1", "compat": "blocked" },
      "not installed · not made for this client", ["versions"]],
    ["none", "unlikely", null, "not installed · not made for this client", ["versions"]],
    ["a newest that works", "likely", { "version": "v1", "compat": "declared" },
      "not installed · probably works here", ["install", "versions"]],
  ])("a line without the addon whose older version is %s", (_, verdict, older, meta, names) => {
    const info = M.reduceInfo(fixture("changelog"))
    info.installed = []
    info.ref = "gh:o/vuh"
    info.latest.compat = { "retail": "declared", "era": verdict }
    info.latest.olderReleases = older ? { "era": older } : {}
    const p = page({ name: "Vuh", ref: "gh:o/vuh", info: info, errors: null })
    const line = p.clients.find((c) => c.target === "era")
    expect([line.meta, line.actions.map((a) => a.name), line.primary])
      .toEqual([meta, names, names[0] === "install" ? "install" : ""])
    // Install here is the same button wherever it shows, and Retail's line is its own.
    expect(line.actions.filter((a) => a.name === "install").map((a) => a.tooltip)).toEqual(names[0] === "install" ? ["Install here (i)"] : [])
    expect(p.clients.find((c) => c.target === "retail").meta).toBe("not installed · works here")
  })

  test("an older version is the page's own ref's: a client with a build of its own is judged by that build", () => {
    const info = M.reduceInfo(fixture("changelog"))
    info.installed = []
    info.ref = "gh:o/vuh"
    info.latest.compat = { "retail": "declared", "era": "unlikely" }
    info.latest.olderReleases = { "era": { "version": "v1", "compat": "declared" } }
    info.builds = { "era": { "ref": "gh:o/vuh-classic", "compat": "unlikely" }, "retail": { "ref": "gh:o/vuh", "compat": "declared" } }
    const line = page({ name: "Vuh", ref: "gh:o/vuh", info: info, errors: null }).clients.find((c) => c.target === "era")
    expect([line.meta, line.primary]).toEqual(["not installed · not made for this client", ""])
  })

  // omad-8c50i.49: History as the three cases of an installed line's undo see it: an
  // update of Foo on Retail that stands, the same update on Classic Era only, and that
  // update undone since.
  const histories = {
    none: () => null,
    here: () => M.reduceHistory(fixture("versions-history")),
    elsewhere: () => {
      const h = M.reduceHistory(fixture("versions-history"))
      h.entries.forEach((e) => { e.targets = [{ id: "era", key: "" }] })
      return h
    },
    undone: () => {
      const h = M.reduceHistory(fixture("versions-history"))
      const newest = h.entries[0]
      h.entries.unshift(Object.assign({}, newest, { tx: "01UNDO0000000000000000000T", run: "01UNDO0000000000000000000R", kind: "undo",
        reverts: newest.tx, plan: null, items: newest.items.map((i) => Object.assign({}, i, { change: "reverted", from: i.to, to: i.from })) }))
      return h
    },
  }

  test.each(Object.keys(histories))("standingUndo with History %p", (which) => {
    const runs = M.historyRuns(histories[which](), status().targets)
    const run = M.standingUndo(runs, "retail", "Foo")
    expect(run ? [run.kind, run.state, run.targets] : null).toEqual(which === "here" ? ["update", "undoable", ["retail"]] : null)
    // Another addon's, or another client's, is never this one's.
    expect(M.standingUndo(runs, "retail", "Bar")).toBeNull()
    expect(M.lastAddonRun(runs, "retail", "Foo") === null).toBe(which === "none" || which === "elsewhere")
  })

  // omad-8c50i.49: an installed line offers Versions where they hold something to choose:
  // releases its source lists, the way back to stable from another channel, or an update
  // to undo there; "and channels" only where channel lines show.
  test.each([
    // [ref, Retail's channel, History, Versions' tooltip or null for none]
    ["gh:o/foo", "stable", "none", "Versions and channels (v)"],
    ["gh:o/foo", "stable", "here", "Versions and channels (v)"],
    ["wowace:bug-grabber", "stable", "none", "Versions (v)"],
    ["wowace:bug-grabber#r152", "stable", "none", null],
    ["wowace:bug-grabber#r152", "stable", "here", "Versions (v)"],
    ["wowi:23056", "stable", "none", null],
    ["wowi:23056", "beta", "none", "Versions and channels (v)"],
    ["wowi:23056", "stable", "here", "Versions (v)"],
    ["wowi:23056", "stable", "elsewhere", null],
    ["wowi:23056", "stable", "undone", null],
    ["tukui:elvui", "alpha", "none", "Versions and channels (v)"],
    ["git:https://codeberg.org/o/r#main", "stable", "none", null],
  ])("an installed line from %p, following %p, History %p: Versions %p", (ref, channel, history, tooltip) => {
    const lists = M.reduceList(fixture("list"))
    lists.targets.forEach((t) => t.addons.filter((a) => a.name === "Foo").forEach((a) => {
      a.ref = ref
      a.channel = t.id === "retail" ? channel : "stable"
    }))
    const info = M.reduceInfo(fixture("changelog"))
    info.ref = ref
    const p = page({ ref: ref, lists: lists, info: info, history: histories[history]() })
    const line = p.clients.find((c) => c.target === "retail")
    expect(line.installed).toBe(true)
    expect(line.actions.filter((a) => a.name === "versions").map((a) => a.tooltip)).toEqual(tooltip ? [tooltip] : [])
    // Versions, when there, is the line's last button, after the row's own (no restore:
    // this home has no backup, omad-8c50i.74).
    expect(line.actions.slice(0, 3).map((a) => a.name)).toEqual(["update", "pin", "remove"])
  })

  // omad-8c50i.49: which refs `info --releases` lists (RELEASE_LISTINGS), as
  // tests/omarchy_widget.rs holds the table to the CLI.
  test.each([
    ["gh:o/foo", true],
    ["wowace:bug-grabber", true],
    ["wowace:bug-grabber#v12.1.0", true],
    ["wowace:bug-grabber#release-r1", true],
    ["wowace:bug-grabber#r152", false],
    ["wowace:bug-grabber#r43:tmp/trunk/!BugGrabber", false],
    ["wowi:23056", false],
    ["tukui:elvui", false],
    ["git:https://github.com/o/foo#main", false],
    ["url:https://github.com/o/foo/releases/download/v1/Foo.zip", false],
    ["file:/addons/Foo.zip", false],
    ["./Foo.zip", false],
    ["", false],
  ])("listsReleases(%p) is %p", (ref, lists) => {
    expect(M.listsReleases(ref)).toBe(lists)
  })

  test("what it needs and what needs it, each a page of its own", () => {
    const lists = M.reduceList(fixture("list"))
    lists.targets[1].addons.find((a) => a.name === "Foo").requiredBy = ["Bar"]
    const info = M.reduceInfo(fixture("changelog"))
    info.installed[0].toc.dependencies = ["baz", "LibNowhere"]
    const p = page({ lists: lists, info: info })
    expect([p.needs, p.neededBy]).toEqual([[{ name: "Baz", installed: true }, { name: "LibNowhere", installed: false }], ["Bar"]])
  })

  // omad-z3ur: a TOC requires folders; one an installed addon owns is that addon, never
  // "not installed", and two folders of one addon are one need.
  test("a required folder an installed addon owns is that addon", () => {
    const lists = M.reduceList(fixture("list"))
    lists.targets.forEach((t) => t.addons.filter((a) => a.name === "Baz").forEach((a) => { a.folders = ["Baz", "Baz_Core"] }))
    const info = M.reduceInfo(fixture("changelog"))
    info.installed[0].toc.dependencies = ["baz_core", "Baz", "constructor"]
    expect(page({ lists: lists, info: info }).needs).toEqual([{ name: "Baz", installed: true }, { name: "constructor", installed: false }])
  })

  // omad-8c50i.90: DBM-Core's TOC requires DBM-StatusBarTimers, another folder of DBM's, so
  // DBM's page listed DBM under NEEDS. Its own folders, and folders resolving to it, are not
  // listed; another addon's folder and a folder no addon owns still are.
  test("an addon page never lists the addon itself under NEEDS", () => {
    // Foo on retail (the TOC's client) and on era, where it also has Foo_Extra: a folder
    // of Foo's on another client only still resolves to Foo.
    const lists = M.reduceList(fixture("list"))
    lists.targets.forEach((t) => t.addons.forEach((a) => {
      if (a.name === "Foo") a.folders = t.id === "era" ? ["Foo", "Foo_Extra"] : ["Foo", "Foo_Core"]
      if (a.name === "Baz") a.folders = ["Baz", "Bar_Lib"]
    }))
    expect(lists.targets.map((t) => t.id)).toEqual(["era", "retail"])
    const needs = (dependencies) => {
      const info = M.reduceInfo(fixture("changelog"))
      info.installed[0].folders = ["Foo", "Foo_Core"]
      info.installed[0].toc.dependencies = dependencies
      return page({ lists: lists, info: info }).needs
    }
    table([
      ["its_own_folder", [["Foo_Core"]], []],
      ["its_own_folder_in_another_case", [["foo_core"]], []],
      ["its_own_name", [["FOO"]], []],
      ["a_folder_of_it_on_another_client", [["Foo_Extra"]], []],
      ["another_addons_folder", [["Bar_Lib"]], [{ name: "Baz", installed: true }]],
      ["a_folder_no_addon_owns", [["LibNowhere"]], [{ name: "LibNowhere", installed: false }]],
      ["all_together", [["Foo_Core", "Bar_Lib", "Foo_Extra", "LibNowhere"]],
        [{ name: "Baz", installed: true }, { name: "LibNowhere", installed: false }]],
    ], ([dependencies]) => needs(dependencies))
  })

  // omad-z3ur: Install it acts on the cursored client line's client, a line where the
  // addon is installed, and on no line it runs nothing and says why.
  test("Install it beside a missing dependency: the cursored client line's client, never a guess", () => {
    const p = page()
    const retail = p.clients.find((c) => c.target === "retail")
    expect(M.dependencyInstall(retail, "LibNowhere")).toEqual({ text: "Install it on Retail",
      action: { template: "install", slots: { target: "retail", ref: "LibNowhere" }, label: "Install LibNowhere", shown: [] }, note: "" })
    const none = { text: "Install it", action: null, note: "Choose a client line where it's installed first: Install it acts on that client" }
    table([
      ["no_line", [null], none],
      ["a_line_where_it_is_not_installed", [{ installed: false, target: "era", client: "Classic Era" }], none],
      ["a_release_note", [p.notes[0]], none],
      ["no_name", [retail, ""], none],
    ], ([line, name]) => M.dependencyInstall(line, name === undefined ? "LibNowhere" : name))
    // The template it runs, previewed: nothing shown, so the plan sheet always asks.
    const built = M.buildArgv("install", { target: "retail", ref: "LibNowhere" }, opts({ preview: true, label: "Install LibNowhere" })).argv
    expect(built.slice(built.indexOf("install"), built.indexOf("install") + 5)).toEqual(["install", "-t", "retail", "--", "LibNowhere"])
  })

  test("its Folders say which are gone from disk and which clients share them", () => {
    // The binary's own list -v, Bar's folder deleted on retail (list-markers).
    const markers = M.reduceList(fixture("list-markers"))
    expect(markers.targets[0].addons.find((a) => a.name === "Bar").missingFolders).toEqual(["Bar"])
    expect(markers.targets[0].addons.find((a) => a.name === "Foo").missingFolders).toEqual([])
    const gone = page({ name: "Bar", lists: markers, info: null })
    expect(gone.folders.map((f) => [f.client, f.folders, f.missing, f.missingText, f.sharedText]))
      .toEqual([["Retail", ["Bar"], ["Bar"], "Bar is gone from Retail", ""]])
    // status's typed warning about a shared AddOns folder names the clients that see them.
    const env = JSON.parse(JSON.stringify(fixture("status-updates")))
    env.warnings = [{ code: "target_addons_shared", message: "words never read", fix: "advice", fix_argv: null, targets: ["era", "retail"] }]
    const shared = page({ statusWarnings: M.reduceStatus(env, NOW).warnings })
    expect(shared.folders.map((f) => [f.client, f.sharedText])).toEqual([
      ["Classic Era", "Classic Era shares its AddOns folder with Retail"], ["Retail", "Retail shares its AddOns folder with Classic Era"]])
    // Only that code and its typed clients decide: another code, or the same one about
    // other clients, marks nothing.
    table([
      ["another_code", [{ code: "target_key_duplicate", targets: ["era", "retail"] }], ["", ""]],
      ["other_clients", [{ code: "target_addons_shared", targets: ["ptr", "beta"] }], ["", ""]],
      ["no_targets", [{ code: "target_addons_shared", targets: [] }], ["", ""]],
    ], (warnings) => page({ statusWarnings: warnings }).folders.map((f) => f.sharedText))
  })

  test("release notes are lines after the clients': the newest whole, each other folded to its first line", () => {
    const info = M.reduceInfo(fixture("changelog"))
    info.changelog.entries = [
      { version: "v3", publishedAt: "", text: "Third\n- faster" },
      { version: "v2", publishedAt: "", text: "Second\n- more" },
      { version: "v1", publishedAt: "", text: "One line" }]
    const p = page({ info })
    expect(p.notes.map((n) => [n.kind, n.index, n.title, n.folded, n.shown, n.hint])).toEqual([
      ["note", 2, "v3", false, "Third\n- faster", "Fold (Enter)"],
      ["note", 3, "v2", true, "Second …", "Show all (Enter)"],
      ["note", 4, "v1", false, "One line", ""]])
    // What the cursor walks: the two client lines, then the notes.
    expect(p.lines.map((l) => l.key)).toEqual(["c/era", "c/retail", "n/0", "n/1", "n/2"])
    // Enter's changes, by version, win over the default.
    const turned = page({ info, notesOpen: { v3: false, v2: true } })
    expect(turned.notes.map((n) => [n.folded, n.shown])).toEqual([[true, "Third …"], [false, "Second\n- more"], [false, "One line"]])
    expect(M.noteFirstLine("\n  \n  Hello  \nworld")).toBe("Hello")
    expect(M.noteFirstLine("")).toBe("")
  })

  // omad-8c50i.42: an open note is the whole entry as the CLI sent it, never cut at 400
  // characters; one the CLI itself ended with "…" is kept exactly.
  test("release notes are whole on the page", () => {
    const info = M.reduceInfo(fixture("changelog"))
    const long = "Fourth\n" + "- a change worth reading in full, line by line\n".repeat(22)
    expect(long.length).toBeGreaterThanOrEqual(1000)
    const cut = "Older\n" + "x".repeat(3998) + "…"
    info.changelog.entries = [
      { version: "v4", publishedAt: "", text: long },
      { version: "v3", publishedAt: "", text: cut }]
    const p = page({ info })
    expect(p.notes.map((n) => [n.folded, n.shown === n.text, n.text.length])).toEqual([
      [false, true, long.length], [true, false, cut.length]])
    expect(p.notes[0].shown).toBe(long)
    expect(p.notes[1].text).toBe(cut)
    // Folded, its first line; opened again, all of it.
    const folded = page({ info, notesOpen: { v4: false } })
    expect([folded.notes[0].shown, folded.notes[0].hint]).toEqual(["Fourth …", "Show all (Enter)"])
    expect(page({ info, notesOpen: { v4: true, v3: true } }).notes.map((n) => n.shown)).toEqual([long, cut])
  })

  // omad-8c50i.89: What's new ends with its notes on every source. The read keeps the
  // release notes' page, which an Updates row's notes link to; the page builds no link,
  // its Web page being one click from it.
  test.each([
    ["GitHub", "https://github.com/o/foo/releases"],
    ["WoWInterface", "https://www.wowinterface.com/downloads/info5995"],
    ["Tukui", "https://www.tukui.org/elvui"],
  ])("an addon page from %s has no More on link", (_, moreUrl) => {
    const info = M.reduceInfo(fixture("changelog"))
    info.changelog.moreUrl = moreUrl
    const p = page({ info })
    expect([info.changelog.moreUrl, p.notes.length > 0, Object.keys(p).filter((k) => /^more/i.test(k))])
      .toEqual([moreUrl, true, []])
  })

  // omad-8c50i.52: What's new says what the read says. Each row: the read's changelog, its
  // reason for none and the installed release's own notes; then the sentence over What's
  // new and the note lines (version, folded).
  const CURRENT = "No release is newer than the one installed."
  const GH = "https://github.com/o/foo/releases"
  const WOWI = "https://www.wowinterface.com/downloads/info5995"
  const log = (versions, moreUrl) => ({ truncated: false, moreUrl,
    entries: versions.map((v) => ({ version: v, publishedAt: "", text: "Fixes " + v + ".\n- and more" })) })
  test.each([
    ["newer notes", log(["v2"], GH), "", null, "", [["v2", false]]],
    ["at its newest, with its own notes", log([], GH + "/tag/v2"), "", log(["v2"], GH), CURRENT, [["v2", false]]],
    ["at its newest, from a binary that sends none", log([], GH + "/tag/v2"), "", null, CURRENT, []],
    ["Tukui at its newest, its page refused", log([], ""), "", log(["1.2"], ""), CURRENT, [["1.2", false]]],
    ["WoWInterface at its newest", log([], WOWI), "", log(["1.0"], WOWI), CURRENT, [["1.0", false]]],
    ["at its newest, the page only with the installed notes", log([], ""), "", log(["v2"], GH), CURRENT, [["v2", false]]],
    ["no notes from its source", null, "not_supported", null, "Its source has no release notes.", []],
    ["no releases", null, "no_releases", null, "Its source lists no releases.", []],
    ["offline", null, "offline", null, "Not read: omaddons is offline.", []],
    ["its source didn't answer", null, "fetch_failed", null, "Its source didn't answer.", []],
    ["no reason", null, "", null, "No release notes.", []],
    ["a reason this build doesn't know", null, "wat", null, "No release notes.", []],
    // The CLI sends installed notes only beside a changelog with no entries.
    ["installed notes without a changelog", null, "fetch_failed", log(["v2"], GH), "Its source didn't answer.", []],
  ])("What's new: %s", (_, changelog, why, installed, sentence, notes) => {
    const info = M.reduceInfo(fixture("changelog"))
    Object.assign(info, { changelog, changelogWhy: why, installedChangelog: installed })
    const p = page({ info })
    expect([p.notesNone, p.notes.map((n) => [n.version, n.folded])]).toEqual([sentence, notes])
  })

  test("What's new on the real reads: at its newest, behind, and from WowAce", () => {
    const read = M.reduceInfo(fixture("changelog-current"))
    const current = page({ info: read })
    expect([current.notesNone, current.notes.map((n) => [n.version, n.when !== "", n.folded, n.text])])
      .toEqual([CURRENT, [["v2", true, false, "Fixes the pull timer.\nBars load faster."]]])
    // The read keeps the release's page (omad-8c50i.89: for Updates' notes, not the page).
    expect(read.changelog.moreUrl).toBe(GH + "/tag/v2")
    // The installed release's note is a line the cursor walks, after the client lines.
    expect(current.lines.map((l) => l.key).slice(-1)).toEqual(["n/0"])
    const behind = page({ info: M.reduceInfo(fixture("changelog")) })
    expect([behind.notesNone, behind.notes.map((n) => n.version)]).toEqual(["", ["v2"]])
    const wowace = page({ name: "BugGrabber", info: M.reduceInfo(fixture("info-wowace")) })
    expect([wowace.notesNone, wowace.notes]).toEqual(["Its source has no release notes.", []])
    // No read yet: no sentence.
    expect(page({ info: null }).notesNone).toBe("")
  })

  test("the page's read is info of its ref, on the network lane", () => {
    const built = M.buildArgv("addon_info", { ref: "gh:o/foo" }, opts({ label: "About gh:o/foo" })).argv
    expect(built.slice(built.indexOf("info"))).toEqual(["info", "--changelog", "--", "gh:o/foo"])
    expect(built).toContain("--progress")
    // A read says its label, which names the addon (omad-8c50i.23); with none, its
    // resource's words.
    expect(M.activityHeadline({ kind: "read", resource: "addon_info", label: "Reading about DBM" }, [])).toBe("Reading about DBM")
    expect(M.activityHeadline({ kind: "read", resource: "addon_info", label: "" }, [])).toBe("Reading about the addon")
    expect(M.activityHeadline({ kind: "read", resource: "status", label: "" }, [])).toBe("Working")
  })

  // omad-8c50i.23: an install by name, never its ref.
  test("an install says the addon's name, else what its ref names, else its source", () => {
    expect(M.installWords("DBM", "gh:DeadlyBossMods/DeadlyBossMods")).toBe("Install DBM")
    expect(M.installWords("", "gh:DeadlyBossMods/DeadlyBossMods")).toBe("Install DeadlyBossMods")
    expect(M.installWords("", "wowi:12345")).toBe("Install from WoWInterface")
    expect(M.installWords("", "nosuch:12345")).toBe("Install the addon")
    expect(M.installWords("", "")).toBe("Install the addon")
  })
})

// ------------------------------------------------------------ the open (1n2p.38)

describe("the open", () => {
  test("a full scan only when none was made, the last is old, or the cached status asks", () => {
    const now = 1_000_000_000
    table([
      ["never", [0, now, undefined, []], true],
      ["recent", [now - 60_000, now, undefined, []], false],
      ["older_than_the_default", [now - M.FULL_SCAN_MAX_AGE_MS - 1, now, undefined, []], true],
      ["older_than_its_own_max", [now - 5_000, now, 1_000, []], true],
      ["no_discovery_cache_yet", [now - 60_000, now, undefined, [{ action: "status" }]], true],
      ["other_recommendations", [now - 60_000, now, undefined, [{ action: "update" }]], false],
      // omad-8c50i.31: within the max age of a scan that ended with no answer, none.
      ["failed_a_minute_ago_never_made", [0, now, undefined, [], now - 60_000], false],
      ["failed_a_minute_ago_hinted", [now - 60_000, now, undefined, [{ action: "status" }], now - 60_000], false],
      ["failed_11_minutes_ago_hinted", [now - 11 * 60_000, now, undefined, [{ action: "status" }], now - 11 * 60_000], true],
      ["failed_11_minutes_ago_old_scan", [now - M.FULL_SCAN_MAX_AGE_MS - 1, now, undefined, [], now - 11 * 60_000], true],
    ], ([last, nowMs, max, commands, failed]) => M.fullScanDue(last, nowMs, max, commands, failed))
  })

  test("a status that asks for the scan gets it at once, open or not, and only once (omad-8c50i.5)", () => {
    const NOW_MS = 1_000_000_000
    const hint = [{ action: "status" }]
    const cached = { resource: "status", template: "status" }
    const full = { resource: "status", template: "status_full" }
    table([
      ["fresh_install", ["status", hint, [cached], {}], true],
      ["no_hint", ["status", [{ action: "update" }], [cached], {}], false],
      ["no_commands", ["status", null, [cached], {}], false],
      ["a_full_status_answered", ["status_full", hint, [full], {}], false],
      ["a_scan_running", ["status", hint, [full], {}], false],
      ["a_scan_queued", ["status", hint, [cached], { local: [full], network: [] }], false],
      ["a_cached_status_queued", ["status", hint, [null], { local: [cached], network: [] }], true],
      ["another_resource_running", ["status", hint, [{ resource: "list", template: "list" }], {}], true],
      // omad-8c50i.31: a scan that ended with no answer a minute ago holds the hint back;
      // 11 minutes ago it does not.
      ["failed_a_minute_ago", ["status", hint, [cached], {}, NOW_MS - 60_000], false],
      ["failed_11_minutes_ago", ["status", hint, [cached], {}, NOW_MS - 11 * 60_000], true],
      ["failed_a_minute_ago_no_hint", ["status", [], [cached], {}, NOW_MS - 60_000], false],
    ], ([template, commands, running, queues, failed]) => M.scanAsked(template, commands, running, queues, failed, NOW_MS))
  })
})

// ---------------------------------------------- window events (M3-D13, 1n2p.38)

describe("window events", () => {
  // Hyprland's raw events as the shell gives them: `openwindow` is
  // `<address>,<workspace>,<class>,<title>`, `closewindow` the address alone.
  const open = (cls, title) => ["openwindow", "5612abc,1," + cls + "," + title]
  const verdict = (event, remembered, running) => {
    const v = M.windowEventAction(event[0], event[1], remembered || [], running === true)
    return v ? [v.refresh, v.followUp, v.remember, v.forget] : null
  }

  test("a window that may be WoW's refreshes and is remembered; any other asks nothing", () => {
    table([
      // F0 (2026-10-22): the 3.3.5a client under umu, at its login screen.
      ["umu_wow_client", open("steam_app_wow335", "World of Warcraft"), [true, false, "5612abc", ""]],
      // Omarchy's rule for every window of the Battle.net prefix.
      ["battle_net_prefix", open("steam_app_battlenet", "Battle.net"), [true, false, "5612abc", ""]],
      ["another_proton_game", open("steam_app_1086940", "Baldur's Gate 3"), [true, false, "5612abc", ""]],
      ["a_wine_window_named_for_its_exe", open("wow.exe", "World of Warcraft"), [true, false, "5612abc", ""]],
      ["wow_classic_exe", open("WoWClassic.exe", ""), [true, false, "5612abc", ""]],
      ["a_title_naming_the_game", open("explorer", "World of Warcraft"), [true, false, "5612abc", ""]],
      ["a_title_with_commas", open("steam_app_wow335", "World of Warcraft, Retail"), [true, false, "5612abc", ""]],
      ["a_terminal", open("kitty", "kitty"), null],
      ["a_browser", open("firefox", "Hello, world - Mozilla Firefox"), null],
      ["a_stream_overlay", open("com.obsproject.Studio", "OBS 31.0.1 - Profile"), null],
      ["the_native_steam_client", open("steam", "Steam"), null],
      ["no_data", ["openwindow", ""], null],
      ["focus_changes", ["activewindow", "kitty,kitty"], null],
    ], (event) => verdict(event))
  })

  test("a close refreshes for a remembered window, or while a client runs, and only then follows up", () => {
    table([
      ["a_remembered_window", [["closewindow", "5612abc"], ["5612abc"], false], [true, false, "", "5612abc"]],
      ["an_unknown_window_with_nothing_running", [["closewindow", "77aa"], ["5612abc"], false], null],
      ["any_window_while_a_client_runs", [["closewindow", "77aa"], [], true], [true, true, "", ""]],
      ["a_remembered_window_while_one_runs", [["closewindow", "5612abc"], ["5612abc"], true], [true, true, "", "5612abc"]],
    ], ([event, remembered, running]) => verdict(event, remembered, running))
  })
})

// --------------------------------------------------------- History (1n2p.30)

describe("History", () => {
  // The fixture's scene (tests/omarchy_widget.rs history_fixtures), newest first: a
  // person's whole restore, the agent's removal of Foo on era, a setting changed, a
  // backup, the undo of a removal, that removal of Bar on retail (the agent's, with its
  // reason), an update of era and retail from the panel, and four installs.
  const history = () => M.reduceHistory(fixture("history"))
  const runs = () => M.historyRuns(history(), [])
  const byTitle = (title) => runs().find((r) => r.title === title)
  const byKind = (kind) => runs().find((r) => r.kind === kind)
  // Half an hour after the newest change.
  const soon = () => Date.parse(fixture("history").data.entries[0].at) + 30 * 60000

  test("the read names no actor, so it lists every change (an explicit --actor filters history)", () => {
    const argv = M.buildArgv("history", {}, opts()).argv
    expect(argv).not.toContain("--actor")
    expect(argv.slice(argv.indexOf("history"))).toEqual(["history", "-v", "--limit", String(M.HISTORY_LIMIT)])
    // Every other template still says who acts.
    expect(M.buildArgv("list", {}, opts()).argv.slice(1, 4)).toEqual(["--json", "--actor", "widget"])
    expect(() => M.templateShape("x", { x: { argv: ["update"], mutates: true, actor: false } })).toThrow(/names no actor but mutates/)
  })

  test("the envelope as History's model", () => {
    const h = history()
    expect([h.failed, h.truncated, h.skipped, h.entries.length]).toEqual([false, false, false, 14])
    expect(h.entries[2]).toMatchObject({ kind: "config", actor: "human", targets: [] })
    // A restore names the backup it put files back from (its `wtf` op's).
    expect(h.entries[0].kind).toBe("restore")
    expect(h.entries[0].restoredFrom).toMatch(M.RUN_PATTERN)
    expect(M.reduceHistory(fixture("failure")).failed).toBe(true)
    expect(M.reduceHistory(null).failed).toBe(false)
    expect(M.reduceHistory(fixture("history-empty")).entries).toEqual([])
    // Lines `history` could not read are said, never guessed at.
    const skipped = Object.assign({}, fixture("history"), { warnings: [{ code: "history_lines_skipped", message: "m", fix: null, fix_argv: null }] })
    expect(M.reduceHistory(skipped).skipped).toBe(true)
  })

  test("each run in words, with its undo state", () => {
    table([
      ["a_whole_restore", "restore", ["Restored the settings", "undoable", ""]],
      ["config_is_fixed", "config", ["Changed a setting", "fixed", "Undo doesn't change a setting back. Change it again in Settings."]],
      ["a_backup_is_fixed", "backup", ["Backed up the settings", "fixed", "Nothing to undo. To remove the backup, delete it in Backups."]],
      ["an_export_is_fixed", "export", ["Saved the addon list", "fixed", "Nothing to undo: saving the addon list changed no addon."]],
      ["a_dismissal_is_fixed", "dismiss", ["Marked Lua errors as seen", "fixed", "Marking errors as seen can't be undone."]],
      ["the_undo_stands_so_it_redoes", "undo", ["Undid removing Bar", "redo", ""]],
      ["the_update_of_two_clients", "update", ["Updated 2 addons", "undoable", ""]],
    ], (kind) => { const r = byKind(kind); return [r.title, r.state, r.why] })
    table([
      ["the_removal_undone_since", "Removed Bar", ["undone", "It was already undone."]],
      ["the_removal_in_effect", "Removed Foo", ["undoable", ""]],
    ], (title) => { const r = byTitle(title); return [r.state, r.why] })
    const update = byKind("update")
    expect([update.targets, update.items.length, update.actor]).toEqual([["era", "retail"], 4, "widget"])
    // Each install was a command of its own: four runs.
    expect(runs().filter((r) => r.kind === "install").map((r) => r.title).sort())
      .toEqual(["Installed Bar", "Installed Bar", "Installed Foo", "Installed Foo"])
  })

  test("an undo of an undo puts the change back in effect", () => {
    const line = (tx, kind, reverts) => ({ tx, run: tx + "R", kind, at: "2026-11-01T00:00:00Z", actor: "human", reason: null, reverts: reverts || null,
      plan: null, targets: [{ id: "retail", key: "K" }], items: [], restoredFrom: "" })
    const entries = [line("C", "undo", "B"), line("B", "undo", "A"), line("A", "update")]
    expect(M.historyStanding(entries)).toEqual({ C: true, B: false, A: true })
    // C redid the update: undoing it undoes the update again (omad-8c50i.66, the chain).
    const states = M.historyRuns({ entries }, []).map((r) => [r.tx, r.title, r.state, (M.historyUndo(r, "") || {}).label || null])
    expect(states).toEqual([["C", "Redid the update", "undoable", "Undo the update"], ["B", "Undid the update", "undone", null],
      ["A", "Updated addons", "undoable", "Undo the update"]])
    // A line from before runs: nothing to name, so undo it from a terminal.
    const old = M.historyRuns({ entries: [Object.assign(line("D", "update"), { run: null })] }, [])[0]
    expect([old.state, old.why, M.historyUndo(old, "")]).toEqual(["old", "Made by an older omaddons, before changes were grouped: undo it from a terminal.", null])
  })

  // omad-8c50i.66: an undo's row and page, kind by kind, over synthetic lines: the change
  // (O), its undo (U), the undo of that undo (R, a redo) and the redo's undo (X). Each case
  // is [the row's title, the page's lines, its one-client button, the undo's label].
  const chainLine = (tx, kind, reverts, items, target) => ({ tx, run: tx + "R", kind, at: "2026-11-01T00:00:00Z", actor: "widget",
    reason: null, reverts: reverts || null, plan: "P", targets: [{ id: target || "retail", key: "K" + (target || "retail") }],
    items: items || [], restoredFrom: "", backup: null })
  const chainItem = (addon, change, from, to, extra) => Object.assign({ addon, change, folders: 1, moved: 1, from: from || null,
    to: to || null, skipsMarked: [], skipsCleared: [] }, extra || {})
  const pageOf = (entries, tx) => {
    const h = { entries }
    const run = M.historyRuns(h, [{ id: "retail", displayName: "Retail" }]).find((r) => r.tx === tx)
    const page = M.historyPage(h, run.key, [{ id: "retail", displayName: "Retail" }], NOW)
    return [run.title, page.lines.map((l) => l.text), page.undos.map((u) => u.text), (M.historyUndo(run, "") || {}).label || null]
  }
  // Each kind: its original line's kind and item, and what its undo line records.
  const KINDS = {
    install: ["install", chainItem("BugSack", "installed", null, "v12.1.10"), chainItem("BugSack", "reverted", "v12.1.10", null)],
    remove: ["remove", chainItem("Bar", "removed", "v2", null), chainItem("Bar", "reverted", null, "v2")],
    update: ["update", chainItem("Foo", "updated", "v1", "v2"), chainItem("Foo", "reverted", "v2", "v1")],
    adopt: ["adopt", chainItem("DBM", "adopted", null, "12.1.15", { moved: 0 }), chainItem("DBM", "reverted", "12.1.15", null, { moved: 0 })],
    pin: ["pin", chainItem("BugGrabber", "pinned", "v1", "v1", { moved: 0 }), chainItem("BugGrabber", "reverted", "v1", "v1", { moved: 0 })],
    unpin: ["pin", chainItem("BugGrabber", "unpinned", "v1", "v1", { moved: 0 }), chainItem("BugGrabber", "reverted", "v1", "v1", { moved: 0 })],
    skip: ["skip", chainItem("Foo", "skip_marked", "v1", "v1", { moved: 0, skipsMarked: ["v2"] }), chainItem("Foo", "reverted", "v1", "v1", { moved: 0 })],
    offer: ["skip", chainItem("Foo", "skip_cleared", "v1", "v1", { moved: 0, skipsCleared: ["v2"] }), chainItem("Foo", "reverted", "v1", "v1", { moved: 0 })],
    files: ["update", chainItem("Foo", "reinstalled", "v1", "v1"), chainItem("Foo", "reverted", "v1", "v1")],
    settings: ["restore", chainItem("Foo", "settings_restored", null, null, { moved: 0 }), chainItem("Foo", "reverted", null, null, { moved: 0 })],
    whole: ["restore", chainItem(null, "settings_restored", null, null, { moved: 0 }), chainItem(null, "reverted", null, null, { moved: 0 })],
    list: ["sync", chainItem("Foo", "installed", null, "v1"), chainItem("Foo", "reverted", "v1", null)],
  }
  const undoOf = (kind) => [chainLine("U", "undo", "O", [KINDS[kind][2]]), chainLine("O", KINDS[kind][0], null, [KINDS[kind][1]])]

  test.each([
    ["install", ["Undid installing BugSack", ["Removed BugSack v12.1.10"], ["Redo installing BugSack"], "Redo installing BugSack"]],
    ["remove", ["Undid removing Bar", ["Put back Bar v2"], ["Redo removing Bar"], "Redo removing Bar"]],
    ["update", ["Undid updating Foo", ["Took Foo from v2 back to v1"], ["Redo updating Foo"], "Redo updating Foo"]],
    ["adopt", ["Undid taking over DBM", ["Stopped managing DBM"], ["Redo taking over DBM"], "Redo taking over DBM"]],
    ["pin", ["Undid pinning BugGrabber", ["Unpinned BugGrabber"], ["Redo pinning BugGrabber"], "Redo pinning BugGrabber"]],
    ["unpin", ["Undid unpinning BugGrabber", ["Pinned BugGrabber again"], ["Redo unpinning BugGrabber"], "Redo unpinning BugGrabber"]],
    ["skip", ["Undid skipping a release of Foo", ["Offered Foo v2 again"], ["Redo skipping a release of Foo"], "Redo skipping a release of Foo"]],
    ["offer", ["Undid offering a release of Foo again", ["Skipped Foo v2 again"], ["Redo offering a release of Foo again"],
      "Redo offering a release of Foo again"]],
    ["files", ["Undid repairing Foo's files", ["Put back Foo's files as they were"], ["Redo repairing Foo's files"], "Redo repairing Foo's files"]],
    ["settings", ["Undid restoring Foo's settings", ["Put back Foo's settings as they were"], ["Redo restoring Foo's settings"],
      "Redo restoring Foo's settings"]],
    ["whole", ["Undid restoring the settings", ["Put every setting back as it was"], ["Redo restoring the settings"], "Redo restoring the settings"]],
    ["list", ["Undid matching your addon list", ["Removed Foo v1"], ["Redo matching your addon list"], "Redo matching your addon list"]],
  ])("an undo's page, kind by kind: %s", (kind, expected) => {
    expect(pageOf(undoOf(kind), "U")).toEqual(expected)
  })

  test.each([
    ["install", ["Redid installing BugSack", ["Put back BugSack v12.1.10"], ["Undo installing BugSack"], "Undo installing BugSack"]],
    ["remove", ["Redid removing Bar", ["Removed Bar v2"], ["Undo removing Bar"], "Undo removing Bar"]],
    ["update", ["Redid updating Foo", ["Took Foo from v1 back to v2"], ["Undo updating Foo"], "Undo updating Foo"]],
    ["adopt", ["Redid taking over DBM", ["Took over DBM again"], ["Undo taking over DBM"], "Undo taking over DBM"]],
    ["unpin", ["Redid unpinning BugGrabber", ["Unpinned BugGrabber"], ["Undo unpinning BugGrabber"], "Undo unpinning BugGrabber"]],
  ])("a redo's page makes the change again, and its undo undoes it again: %s", (kind, expected) => {
    // R undoes U, which undid O: R makes O's change again (its own versions are R's).
    const [own] = [KINDS[kind][1]]
    const redoItem = Object.assign({}, own, { change: "reverted" })
    const entries = [chainLine("R", "undo", "U", [redoItem])].concat(undoOf(kind))
    expect(pageOf(entries, "R")).toEqual(expected)
  })

  test("the undo of a redo undoes the change again, and History reads the chain newest first", () => {
    const bug = KINDS.install
    const entries = [chainLine("X", "undo", "R", [bug[2]]), chainLine("R", "undo", "U", [Object.assign({}, bug[1], { change: "reverted" })])]
      .concat(undoOf("install"))
    // X undid R, so U's undo stands again (historyStanding): both offer the redo.
    expect(M.historyRuns({ entries }, []).map((r) => [r.title, r.state])).toEqual([
      ["Undid installing BugSack", "redo"], ["Redid installing BugSack", "undone"], ["Undid installing BugSack", "redo"],
      ["Installed BugSack", "undone"]])
    expect(pageOf(entries, "X")).toEqual(["Undid installing BugSack", ["Removed BugSack v12.1.10"], ["Redo installing BugSack"],
      "Redo installing BugSack"])
  })

  test.each([
    // The original not read: the line's own versions, where a folder moved.
    ["undo_of_an_install", "U", () => [chainLine("U", "undo", "O", [KINDS.install[2]])],
      ["Undid a change", ["Removed BugSack v12.1.10"], ["Redo the change"], "Redo the change"]],
    ["undo_of_a_removal", "U", () => [chainLine("U", "undo", "O", [KINDS.remove[2]])],
      ["Undid a change", ["Put back Bar v2"], ["Redo the change"], "Redo the change"]],
    ["undo_of_an_update", "U", () => [chainLine("U", "undo", "O", [KINDS.update[2]])],
      ["Undid a change", ["Took Foo from v2 back to v1"], ["Redo the change"], "Redo the change"]],
    // A take-over's undo moved no folder: it says no more than that.
    ["undo_of_a_take_over", "U", () => [chainLine("U", "undo", "O", [KINDS.adopt[2]])],
      ["Undid a change", ["Put DBM back as it was"], ["Redo the change"], "Redo the change"]],
    // A redo whose original is not read: its undo undoes it again.
    ["redo", "R", () => [chainLine("R", "undo", "U", [Object.assign({}, KINDS.install[1], { change: "reverted" })]),
      chainLine("U", "undo", "O", [KINDS.install[2]])],
      ["Redid a change", ["Put back BugSack v12.1.10"], ["Undo the change"], "Undo the change"]],
  ])("an undo whose original History does not hold: %s", (_, tx, entries, expected) => {
    expect(pageOf(entries(), tx)).toEqual(expected)
  })

  test("an undo of two clients counts its addons over both, and a reason shows under the meta", () => {
    const two = [chainItem("Bar", "updated", "v1", "v2"), chainItem("Foo", "updated", "v1", "v2")]
    const back = [chainItem("Bar", "reverted", "v2", "v1"), chainItem("Foo", "reverted", "v2", "v1")]
    const entries = [Object.assign(chainLine("U1", "undo", "O1", back, "retail"), { run: "UR", actor: "agent", reason: "Foo broke" }),
      Object.assign(chainLine("U2", "undo", "O2", back, "era"), { run: "UR", actor: "agent", reason: "Foo broke" }),
      Object.assign(chainLine("O1", "update", null, two, "retail"), { run: "OR" }), Object.assign(chainLine("O2", "update", null, two, "era"), { run: "OR" })]
    const targets = [{ id: "retail", displayName: "Retail" }, { id: "era", displayName: "Classic Era" }]
    const run = M.historyRuns({ entries }, targets)[0]
    const page = M.historyPage({ entries }, run.key, targets, NOW)
    expect([run.title, page.meta.replace(/^.* · /, ""), page.notes, page.undos.map((u) => u.text), M.historyUndo(run, "").label]).toEqual([
      "Undid updating 2 addons", "an agent", ["“Foo broke”"], ["Redo all of it", "Redo on Retail only", "Redo on Classic Era only"],
      "Redo updating 2 addons"])
    expect(page.lines.map((l) => l.text)).toEqual(["Retail", "Took Bar from v2 back to v1", "Took Foo from v2 back to v1",
      "Classic Era", "Took Bar from v2 back to v1", "Took Foo from v2 back to v1"])
    // No "Made from what you approved in the panel." on a change from a plan.
    expect(M.COPY["history.page.plan"]).toBeUndefined()
  })

  test("the everyday scene's undo of the removal of Bar: its page", () => {
    const undo = byKind("undo")
    const page = M.historyPage(history(), undo.key, [], soon())
    expect([page.title, page.lines.map((l) => l.text), page.notes, page.undos.map((u) => u.text)]).toEqual([
      "Undid removing Bar", ["Put back Bar v2"], [], ["Redo removing Bar"]])
    expect(page.meta).toMatch(/ · you, in a terminal$/)
    expect(page.items[0].open).toBe("Open Bar's page (Enter)")
    // Its button's preview, in .65's sheet: the redo removes Bar again.
    const sheet = M.confirmSheet("undo", fixture("history-redo-remove-preview"), CONTEXT, [{ id: "retail", displayName: "Retail" }], history())
    expect([sheet.title, sheet.lead, sheet.confirmLabel]).toEqual(["Redo removing Bar?", "This removes Bar v2 from Retail.", "Remove Bar"])
  })

  // The binary's History after the panel undid the update (journey J4's steps 6 to 9).
  test("after the undo of the update: its row, its page, and its redo previewed", () => {
    const after = M.reduceHistory(fixture("history-after-undo"))
    const targets = [{ id: "retail", displayName: "Retail" }, { id: "era", displayName: "Classic Era" }]
    const rows = M.historyRows(after, "", targets, { nowMs: soon() })
    const update = rows.find((r) => r.kind === "update")
    expect([rows[0].title, rows[0].state, update.title, update.chips.map((c) => c.text)]).toEqual([
      "Undid updating 2 addons", "redo", "Updated 2 addons", ["Classic Era", "Retail", "undone"]])
    const page = M.historyPage(after, rows[0].key, targets, soon())
    expect([page.title, page.meta, page.notes, page.undos.map((u) => u.text)]).toEqual(["Undid updating 2 addons",
      "30 min ago · you, in the panel", [], ["Redo all of it", "Redo on Retail only", "Redo on Classic Era only"]])
    expect(page.lines.map((l) => l.text)).toEqual(["Retail", "Took Bar from v2 back to v1", "Took Foo from v2 back to v1",
      "Classic Era", "Took Bar from v2 back to v1", "Took Foo from v2 back to v1"])
    expect(M.historyUndo(M.historyRuns(after, targets)[0], "").label).toBe("Redo updating 2 addons")
    const sheet = M.confirmSheet("undo", fixture("history-redo-preview"), CONTEXT, targets, after)
    expect([sheet.title, sheet.lead, sheet.confirmLabel]).toEqual(["Redo updating 2 addons?",
      "This takes Bar and Foo on Classic Era and Retail back to the versions they had before the undo.", "Take 2 addons back"])
  })

  test("the reference card: Enter on a change's page opens the cursored addon's page or the backup it came from", () => {
    const row = M.KEYMAP.find((r) => r.context === "page" && r.action === "enter")
    expect(row.label).toContain("on a change's page the cursored addon's page or the backup it came from,")
  })

  test("the rows: day headings, clients under All, the addons once, who and why", () => {
    const rows = M.historyRows(history(), "", [{ id: "retail", displayName: "Retail" }, { id: "era", displayName: "Classic Era" }], { nowMs: soon() })
    expect(rows[0].group).toBe("Today")
    expect(rows.slice(1).every((r) => r.group === "")).toBe(true)
    const update = rows.find((r) => r.kind === "update")
    expect(update.chips.map((c) => c.text)).toEqual(["Classic Era", "Retail"])
    // An update of two clients names each addon once.
    expect(update.detail).toBe("Bar v1 → v2 · Foo v1 → v2")
    // The panel's own reason (its button's label) says nothing more; an agent's is shown.
    expect(update.meta).toMatch(/^\d\d:\d\d · you, in the panel$/)
    const removal = rows.find((r) => r.title === "Removed Bar")
    expect(removal.meta).toMatch(/ · an agent · “Bar conflicts with ElvUI”$/)
    expect(removal.chips.map((c) => c.text)).toEqual(["Retail", "undone"])
    // Who made it is in words, and no row has a state glyph (omad-8c50i.47).
    expect(removal.meta).toMatch(/ · an agent · /)
    expect(update.meta).toMatch(/you, in the panel/)
    expect("glyph" in removal || "glyph" in update).toBe(false)
    // A whole restore names no addon: "every setting".
    expect(rows[0].detail).toBe("every setting")
    // Undo where it can: the cursored row's action; none on an undone or fixed one.
    expect(rows.map((r) => [r.title, r.actions.map((a) => a.name)]).slice(0, 7)).toEqual([
      ["Restored the settings", ["undo"]], ["Removed Foo", ["undo"]], ["Changed a setting", []], ["Backed up the settings", []],
      ["Undid removing Bar", ["undo"]], ["Removed Bar", []], ["Updated 2 addons", ["undo"]]])
  })

  test("the scope keeps its own changes, and the filter matches what a row says", () => {
    const era = M.historyRows(history(), "era", [], { nowMs: soon() })
    expect(era.map((r) => r.title)).toEqual(["Removed Foo", "Updated 2 addons", "Installed Bar", "Installed Foo"])
    // Under one client, no client chips.
    expect(era[0].chips).toEqual([])
    table([
      ["a_reason", "elvui", ["Removed Bar"]],
      ["who", "agent", ["Removed Foo", "Removed Bar", "Installed Bar", "Installed Bar", "Installed Foo", "Installed Foo"]],
      ["an_addon_and_a_word", "foo inst", ["Installed Foo", "Installed Foo"]],
      ["nothing", "zzz", []],
    ], (query) => M.historyRows(history(), "", [], { query, nowMs: soon() }).map((r) => r.title))
    expect(M.historyCount(history(), "", [], "elvui", soon())).toMatchObject({ shown: 1, total: 13, text: "1 of 13", none: false })
  })

  // RG-64: the change that Lua errors followed is marked, on its row and on its page, each
  // addon with its grade as a printed word; nothing is offered there for it.
  test("a change that errors followed: what the line says of it", () => {
    const entry = (change) => {
      const env = structuredClone(fixture("history-linked"))
      change(env.data.entries[0])
      return M.reduceHistory(env).entries[0].linked
    }
    const foo = { addon: "Foo", errors: 1, confidence: "high" }
    table([
      ["as_the_binary_wrote_it", () => {}, [foo]],
      ["no_field", (l) => { delete l.linked_errors }, null],
      ["not_a_list", (l) => { l.linked_errors = "Foo" }, null],
      ["none", (l) => { l.linked_errors = [] }, []],
      ["ones_that_name_no_addon", (l) => { l.linked_errors = [null, "Foo", {}, { addon: "" }, foo] }, [foo]],
      ["a_count_and_a_grade_that_are_not", (l) => { l.linked_errors = [{ addon: "Foo", errors: "2", confidence: 3 }] },
        [{ addon: "Foo", errors: 0, confidence: "" }]],
    ], entry)
    // The install before it: the binary looked, and nothing followed.
    expect(M.reduceHistory(fixture("history-linked")).entries.map((e) => [e.kind, e.linked])).toEqual([["update", [foo]], ["install", []]])
  })

  test("a change that errors followed: its row and its page", () => {
    const real = M.reduceHistory(fixture("history-linked"))
    const now = Date.parse(fixture("history-linked").data.entries[0].at) + 30 * 60000
    const rows = M.historyRows(real, "", [], { nowMs: now })
    expect(rows.map((r) => [r.title, r.note])).toEqual([["Updated Foo", "Lua errors began after this: Foo (likely)"], ["Installed Foo", ""]])
    expect(rows[0].actions.map((a) => a.name)).toEqual(["undo"])
    const page = (key) => M.historyPage(real, key, [], now)
    expect([page(rows[0].key).linked, page(rows[0].key).items.length, page(rows[0].key).undos.length]).toEqual([["Foo: 1 error (likely)"], 1, 1])
    expect(page(rows[1].key).linked).toEqual([])
    // An older line says nothing, and neither does its row.
    expect(M.historyRows(history(), "", [], { nowMs: soon() }).every((r) => r.note === "")).toBe(true)

    // One update of two clients: each addon once on the row, its highest grade, the
    // likely first, two named; on the page each client's own, the client named.
    const targets = [{ id: "retail", displayName: "Retail" }, { id: "era", displayName: "Classic Era" }]
    const links = { era: [["Bar", 1, "medium"], ["Aux", 3, "medium"]], retail: [["Bar", 2, "high"], ["Zed", 1, "high"]] }
    const env = structuredClone(fixture("history"))
    for (const line of env.data.entries.filter((e) => e.kind === "update")) {
      line.linked_errors = links[line.target.id].map(([addon, errors, confidence]) => ({ addon, errors, confidence }))
    }
    const both = M.reduceHistory(env)
    const run = M.historyRuns(both, targets).find((r) => r.kind === "update")
    expect(run.linked).toEqual([{ addon: "Bar", errors: 3, confidence: "high" }, { addon: "Zed", errors: 1, confidence: "high" },
      { addon: "Aux", errors: 3, confidence: "medium" }])
    expect(M.historyRows(both, "", targets, { nowMs: soon() }).find((r) => r.kind === "update").note)
      .toBe("Lua errors began after this: Bar (likely), Zed (likely), 1 more")
    expect(M.historyPage(both, run.key, targets, soon()).linked).toEqual([
      "Aux on Classic Era: 3 errors (possible)", "Bar on Classic Era: 1 error (possible)",
      "Bar on Retail: 2 errors (likely)", "Zed on Retail: 1 error (likely)"])
    // The filter finds it by an addon its row names.
    expect(M.historyRows(both, "", targets, { query: "zed", nowMs: soon() }).map((r) => r.title)).toEqual(["Updated 2 addons"])
    // A grade this build has no word for shows as it is.
    expect(M.historyLinks([{ linked: [{ addon: "Foo", errors: 1, confidence: "certain" }] }, { linked: null }]))
      .toEqual([{ addon: "Foo", errors: 1, confidence: "certain" }])
  })

  test("undo names the run, whole or on one client, and previews first", () => {
    const update = byKind("update")
    // Its label is the sheet's question without the "?" (omad-8c50i.66).
    expect(M.historyUndo(update, "")).toEqual({ template: "undo_run", slots: { run: update.run }, label: "Undo updating 2 addons" })
    expect(M.historyUndo(update, "era")).toEqual({ template: "undo_run_target", slots: { run: update.run, target: "era" }, label: "Undo updating 2 addons" })
    expect(M.historyUndo(byKind("undo"), "").label).toBe("Redo removing Bar")
    // {what} keeps the 90-character cap.
    const long = Object.assign({}, update, { what: "x".repeat(120) })
    expect(M.historyUndo(long, "").label).toBe("Undo " + "x".repeat(89) + "…")
    expect([M.historyUndo(byTitle("Removed Bar"), ""), M.historyUndo(byKind("config"), "")]).toEqual([null, null])
    // Its real run is refused: Yes applies the preview's plan.
    expect(reasonOf(() => M.buildArgv("undo_run", { run: update.run }, opts()))).toBe("preview_required")
    const preview = M.buildArgv("undo_run", { run: update.run }, opts({ preview: true })).argv
    expect(preview.slice(preview.indexOf("--dry-run"))).toEqual(["--dry-run", "undo", "--run=" + update.run])
    // The CLI's preview, in the plan sheet: the update it reverts, on both clients.
    const targets = [{ id: "retail", displayName: "Retail" }, { id: "era", displayName: "Classic Era" }]
    // With History's lines it names the addons (omad-8c50i.65); without, the change.
    const sheets = ["history-undo-preview", "history-undo-target-preview"].map((name) => M.confirmSheet("undo", fixture(name), CONTEXT, targets, history()))
    expect(sheets.map((s) => [s.title, s.lead, s.confirmLabel])).toEqual([
      ["Undo updating 2 addons?", "This takes Bar and Foo on Classic Era and Retail back to the versions they had before the update.", "Take 2 addons back"],
      ["Undo updating 2 addons?", "This takes Bar and Foo on Classic Era back to the versions they had before the update.", "Take 2 addons back"]])
    expect(M.confirmSheet("undo", fixture("history-undo-target-preview"), CONTEXT, targets).title).toBe("Undo the update on Classic Era?")
  })

  test("a change's page: each client's addons, and an undo for all of it and per client", () => {
    const update = byKind("update")
    const page = M.historyPage(history(), update.key, [{ id: "retail", displayName: "Retail" }, { id: "era", displayName: "Classic Era" }], soon())
    // Its title alone, then when and by whom (omad-8c50i.66).
    expect([page.title, page.meta, page.header]).toEqual(["Updated 2 addons", "30 min ago · you, in the panel", undefined])
    // Each addon's line links to its page, and says so.
    expect(page.items.map((i) => i.open)).toEqual(["Open Bar's page (Enter)", "Open Foo's page (Enter)", "Open Bar's page (Enter)",
      "Open Foo's page (Enter)"])
    expect(page.lines.map((l) => [l.kind, l.text])).toEqual([
      ["client", "Classic Era"], ["item", "Updated Bar v1 → v2"], ["item", "Updated Foo v1 → v2"],
      ["client", "Retail"], ["item", "Updated Bar v1 → v2"], ["item", "Updated Foo v1 → v2"]])
    expect(page.items.map((i) => [i.index, i.addon, i.target])).toEqual([[0, "Bar", "era"], [1, "Foo", "era"], [2, "Bar", "retail"], [3, "Foo", "retail"]])
    expect(page.undos.map((u) => [u.text, u.request.template])).toEqual([
      ["Undo all of it", "undo_run"], ["Undo on Classic Era only", "undo_run_target"], ["Undo on Retail only", "undo_run_target"]])
    // One client: one undo, and the client's name only when it changed no addon.
    const removal = M.historyPage(history(), byTitle("Removed Bar").key, [], soon())
    expect([removal.lines.map((l) => l.text), removal.undos, removal.why]).toEqual([["Removed Bar v2"], [], "It was already undone."])
    expect(removal.notes).toEqual(["“Bar conflicts with ElvUI”"])
    // A whole restore: every setting, a line that opens nothing, and the backup it came
    // from, whose page its last line opens; one client's button says the undo's label.
    const restore = M.historyPage(history(), byKind("restore").key, [], soon())
    expect([restore.lines.map((l) => [l.kind, l.text]), restore.items, restore.undos.map((u) => u.text)])
      .toEqual([[["plain", "Restored every setting"]], [], ["Undo restoring the settings"]])
    expect(restore.backup).toEqual({ id: history().entries[0].restoredFrom, target: "retail", text: "The backup it came from",
      open: "Open the backup's page (Enter)" })
    const config = M.historyPage(history(), byKind("config").key, [], soon())
    expect([config.lines, config.undos.length, config.why]).toEqual([[], 0, "Undo doesn't change a setting back. Change it again in Settings."])
    expect(M.historyPage(history(), "run:nosuch", [], soon())).toBeNull()
  })

  // omad-8c50i.64: what Ctrl+Z says on each kind undo never reverts, and whether its
  // page says it too; a backup's page links the backup it made.
  const FIXED_WORDS = {
    backup: ["Nothing to undo. To remove the backup, delete it in Backups.", false],
    export: ["Nothing to undo: saving the addon list changed no addon.", false],
    config: ["Undo doesn't change a setting back. Change it again in Settings.", true],
    target: ["Undo doesn't change the clients back. Change them again in Settings.", true],
    auth: ["Undo doesn't bring back a GitHub token. Set it again in Settings.", true],
    dismiss: ["Marking errors as seen can't be undone.", true],
    widget: ["Undo doesn't install or remove the bar widget. Do it again from a terminal.", true],
    skill: ["Undo doesn't remove the agent guide. Delete its skill folder to remove it.", true],
  }
  // A backup line's chevron tooltip (omad-8c50i.66).
  const OPEN_BACKUP = "Open the backup's page (Enter)"
  // One line of `kind` in a run of its own, as reduceHistory gives it.
  const fixedLine = (tx, kind, targets, backup) => ({ tx, run: tx + "R", kind, at: "2026-11-01T00:00:00Z", actor: "human", reason: null,
    reverts: null, plan: null, targets: targets || [], items: [], restoredFrom: "", backup: backup || null })

  test.each(Object.keys(FIXED_WORDS).map((kind) => [kind + "_fixed", kind]))("every fixed kind says where it is changed back: %s", (_, kind) => {
    const run = M.historyRuns({ entries: [fixedLine("A", kind)] }, [])[0]
    expect([run.state, run.why, run.whyOnPage]).toEqual(["fixed", ...FIXED_WORDS[kind]])
  })

  test("the fixed words cover every fixed kind, each in the copy table", () => {
    expect(Object.keys(M.HISTORY_FIXED_WHY).sort()).toEqual(M.HISTORY_FIXED.slice().sort())
    for (const kind of M.HISTORY_FIXED) expect(M.COPY).toHaveProperty([M.HISTORY_FIXED_WHY[kind][0]])
    expect(M.COPY["history.why.settings"]).toBeUndefined()
  })

  test("a fixed kind without words says nothing to undo", () => {
    const fresh = require("./load.js")("Model.js")
    delete fresh.HISTORY_FIXED_WHY.skill
    const run = fresh.historyRuns({ entries: [fixedLine("A", "skill")] }, [])[0]
    expect([run.state, run.why, run.whyOnPage]).toEqual(["fixed", "Nothing to undo", false])
    // This file's model keeps its words.
    expect(M.historyRuns({ entries: [fixedLine("A", "skill")] }, [])[0].why).toBe(FIXED_WORDS.skill[0])
  })

  test.each([
    ["backup_page_links_its_backup", null],
    ["backup_page_of_two_clients", "two"],
    ["backup_line_without_its_note", "bare"],
    ["export_page_says_nothing", "export"],
    ["config_page_says_where", "config"],
    ["restore_page_keeps_its_backup", "restore"],
  ])("a change's page says why only where it helps: %s", (name, scene) => {
    const targets = [{ id: "retail", displayName: "Retail" }, { id: "era", displayName: "Classic Era" }]
    const of = (h, key) => M.historyPage(h, key, targets, soon())
    const facts = (p) => [p.why, p.undoWhy, p.made, p.undos.length]
    const backupWhy = FIXED_WORDS.backup[0]
    if (scene === null) {
      const run = byKind("backup")
      const id = history().entries.find((e) => e.kind === "backup").backup.id
      expect(facts(of(history(), run.key))).toEqual(["", backupWhy,
        [{ id, target: "retail", client: "Retail", text: "The backup it made", open: OPEN_BACKUP }], 0])
    } else if (scene === "two") {
      const two = { entries: [fixedLine("A", "backup", [{ id: "retail", key: "K1" }], { id: "B1", kind: "manual" }),
        Object.assign(fixedLine("A2", "backup", [{ id: "era", key: "K2" }], { id: "B2", kind: "manual" }), { run: "AR" })] }
      expect(facts(of(two, "run:AR"))).toEqual(["", backupWhy, [
        { id: "B1", target: "retail", client: "Retail", text: "Retail's backup", open: OPEN_BACKUP },
        { id: "B2", target: "era", client: "Classic Era", text: "Classic Era's backup", open: OPEN_BACKUP }], 0])
    } else if (scene === "bare") {
      const bare = { entries: [fixedLine("A", "backup", [{ id: "retail", key: "K1" }])] }
      expect(facts(of(bare, "run:AR"))).toEqual(["", backupWhy, [], 0])
    } else if (scene === "export") {
      expect(facts(of(history(), byKind("export").key))).toEqual(["", FIXED_WORDS.export[0], [], 0])
    } else if (scene === "config") {
      expect(facts(of(history(), byKind("config").key))).toEqual([FIXED_WORDS.config[0], FIXED_WORDS.config[0], [], 0])
    } else {
      const restore = of(history(), byKind("restore").key)
      expect([restore.backup.target, restore.made, restore.why, restore.undoWhy, restore.undos.length]).toEqual(["retail", [], "", "", 1])
    }
  })

  // omad-xyip6.3. The scene (tests/omarchy_widget.rs skip_fixtures), newest first: Skip
  // this release on Foo v2, the Offer again before it, the undo of the update to v2 and
  // that update, with Foo v1 installed throughout the two skips. A skip's item carries
  // the installed version in both its version fields: the release is in its marks.
  test("a skip and an offer-again say so and name the release, never the installed version", () => {
    const skips = () => M.reduceHistory(fixture("skip-skipped-history"))
    const targets = [{ id: "retail", displayName: "Retail" }]
    const rows = M.historyRows(skips(), "", targets, { nowMs: soon() })
    expect(rows.slice(0, 4).map((r) => [r.kind, r.title, r.detail, r.state])).toEqual([
      ["skip", "Skipped a release of Foo", "Foo v2", "undoable"],
      ["skip", "Offered a release of Foo again", "Foo v2", "undoable"],
      ["undo", "Undid updating Foo", "Foo v2 → v1", "redo"],
      ["update", "Updated Foo", "Foo v1 → v2", "undone"]])
    const page = (row) => M.historyPage(skips(), row.key, targets, soon()).lines.map((l) => l.text)
    expect([page(rows[0]), page(rows[1])]).toEqual([["Skipped Foo v2"], ["Offered Foo v2 again"]])
    // Several addons are counted; marks that changed both ways, and a line whose records
    // are gone (`edited`, no marks), say only that the skipped releases changed.
    const item = (addon, change, marked, cleared) => ({ addon, change, folders: 0, from: "v1", to: "v1", skipsMarked: marked, skipsCleared: cleared })
    table([
      ["two_addons_skipped", [item("Foo", "skip_marked", ["v2"], []), item("Bar", "skip_marked", ["v3"], [])], "Skipped releases of 2 addons"],
      ["two_addons_offered", [item("Foo", "skip_cleared", [], ["v2"]), item("Bar", "skip_cleared", [], ["v3"])], "Offered releases of 2 addons again"],
      ["both_ways", [item("Foo", "skip_changed", ["v3"], ["v2"])], "Changed the skipped releases"],
      ["one_of_each", [item("Foo", "skip_marked", ["v2"], []), item("Bar", "skip_cleared", [], ["v3"])], "Changed the skipped releases"],
      ["records_gone", [item("Foo", "edited", [], [])], "Changed the skipped releases"],
      ["no_item", [], "Changed the skipped releases"],
    ], (items) => M.historyTitle("skip", items, ""))
    table([
      ["marked", item("Foo", "skip_marked", ["v2", "v3"], []), "Foo v2, v3"],
      ["cleared", item("Foo", "skip_cleared", [], ["v2"]), "Foo v2"],
      ["both_ways_names_the_marked", item("Foo", "skip_changed", ["v3"], ["v2"]), "Foo v3"],
      ["no_mark_read", item("Foo", "skip_marked", [], []), "Foo"],
      ["a_line_read_before_marks", { addon: "Foo", change: "skip_marked", from: "v1", to: "v1" }, "Foo"],
      ["an_update_is_unchanged", item("Foo", "updated", [], []), "Foo v1"],
    ], (it) => M.historyItemText(it))
    // The page says both sides of marks that changed both ways.
    const both = { entries: [{ tx: "A", run: "AR", kind: "skip", at: "2026-11-01T00:00:00Z", actor: "human", reason: null, reverts: null, plan: null,
      targets: [{ id: "retail", key: "K" }], items: [item("Foo", "skip_changed", ["v3"], ["v2"])], restoredFrom: "" }] }
    expect(M.historyPage(both, "run:AR", targets, soon()).lines.map((l) => l.text)).toEqual(["Skipped Foo v3 and offered v2 again"])
    // The reader keeps each note's version once, and nothing that is no note.
    const env = fixture("skip-skipped-history")
    const first = JSON.parse(JSON.stringify(env))
    first.data.entries[0].items[0].skips_marked = [{ addon: "Foo", version: "v2", release: null }, { addon: "Foo", version: "v2", release: null }, null, { addon: "Foo" }]
    expect(M.reduceHistory(first).entries[0].items[0].skipsMarked).toEqual(["v2"])
  })

  test("an addon's page lists its newest changes, each opening its change's page", () => {
    const page = M.addonPage({ name: "Bar", history: history(), statusTargets: [], nowMs: soon() })
    expect(page.changes.map((c) => c.text.replace(/ · 30 min ago/, ""))).toEqual([
      "Undid removing Bar", "Removed Bar · undone", "Updated 2 addons", "Installed Bar", "Installed Bar"])
    expect(page.changes[0].key).toBe(byKind("undo").key)
    // At most five, and none without History's read.
    expect(M.addonPage({ name: "Foo", history: history(), statusTargets: [], nowMs: soon() }).changes.length).toBe(4)
    expect(M.addonPage({ name: "Bar", statusTargets: [], nowMs: soon() }).changes).toEqual([])
  })

  test("times and days in a player's words (design doc §6.9)", () => {
    const at = (y, mo, d, h, mi) => new Date(y, mo - 1, d, h, mi).toISOString()
    const now = new Date(2026, 10, 10, 12, 0).getTime()
    table([
      ["just_now", at(2026, 11, 10, 12, 0), "just now"],
      ["a_minute", at(2026, 11, 10, 11, 59), "1 min ago"],
      ["minutes", at(2026, 11, 10, 11, 35), "25 min ago"],
      ["hours_today", at(2026, 11, 10, 8, 30), "3 h ago"],
      ["yesterday", at(2026, 11, 9, 21, 40), "yesterday 21:40"],
      ["this_week", at(2026, 11, 6, 18, 2), "Fri 18:02"],
      ["older", at(2026, 10, 9, 18, 2), "9 Oct"],
      ["another_year", at(2025, 12, 31, 18, 2), "31 Dec 2025"],
      ["no_time", "", ""],
    ], (iso) => M.whenText(iso, now))
    table([
      ["today", at(2026, 11, 10, 0, 1), "Today"],
      ["yesterday", at(2026, 11, 9, 23, 59), "Yesterday"],
      ["this_week", at(2026, 11, 6, 9, 0), "Friday"],
      ["older", at(2026, 10, 9, 9, 0), "9 October"],
      ["another_year", at(2025, 12, 31, 9, 0), "31 December 2025"],
    ], (iso) => M.dayText(iso, now))
  })

  test("the view's states: reading, failed, no changes, a filter on a client with none", () => {
    const base = { targets: [{ id: "retail", displayName: "Retail" }], summary: { targets: 1 }, reading: [], outcomes: {} }
    const state = (service, filter, rows) => M.viewState("history", { service: Object.assign({}, base, service), filter: filter || "", rows: rows || 0, allRows: rows || 0, nowMs: NOW })
    expect([state({ reading: ["history"] }).state, state({ reading: ["history"] }).sentence]).toEqual(["firstLoad", "Reading history…"])
    expect([state({ outcomes: { history: "failed" } }).state, state({ outcomes: { history: "failed" } }).sentence]).toEqual(["failed", "Couldn't read the history."])
    const empty = M.reduceHistory(fixture("history-empty"))
    expect(state({ history: empty }).sentence).toBe("No changes yet.")
    expect(state({ history: empty }, "retail").sentence).toBe("No changes on Retail yet.")
    // Lines it could not read, and a list cut at its limit, are notices over the rows.
    const cut = Object.assign({}, history(), { skipped: true, truncated: true })
    expect(state({ history: cut }, "", 9).notices.map((n) => n.sentence)).toEqual([
      "Some history can't be read and isn't listed.", "Only the newest 100 changes are listed."])
  })
})

// ------------------------------------------------- sharing an addon set (1n2p.37)

describe("sharing an addon set", () => {
  const status = () => M.reduceStatus(fixture("share-status"))
  const targets = () => status().targets
  const decide = (name) => M.previewDecision({ mode: "confirm", path: "sync", targets: targets() }, fixture(name))

  test("an export is a pasted list: what Copy list puts on the clipboard, Paste list takes", () => {
    const content = fixture("share-export-retail").data.content
    expect(M.pastedList(content)).toEqual({ ok: true, text: content, reason: "" })
    expect(M.pastedList(fixture("share-export-all").data.content).ok).toBe(true)
  })

  test("a pasted list a person wrote passes: comments, arrays over lines, quoted clients, tables", () => {
    const written = [
      "# for the guild",
      "[family.mainline]                # every retail client",
      "addons = [",
      "  \"WeakAuras\",",
      "  \"gh:BigWigsMods/BigWigs\",",
      "]",
      "",
      "[[family.mainline.addon]]",
      "name = \"Plater\"",
      "version = \"Plater-v661\"",
      "pinned = true",
      "",
      "[target.\"retail@steam\"]",
      "addons = []",
      "[ target . wotlk ]",
      "addons = [\"gbb\"]",
    ].join("\r\n")
    expect(M.pastedList(written)).toEqual({ ok: true, text: written, reason: "" })
  })

  test("what is plainly no addon list is refused before the CLI, and says why", () => {
    const cases = [
      [undefined, "empty"],
      ["", "empty"],
      [" \n\t\n", "empty"],
      ["x".repeat(M.PASTE_MAX_BYTES + 1), "too_large"],
      // Bytes, not characters: 3 bytes each.
      ["€".repeat(Math.floor(M.PASTE_MAX_BYTES / 3) + 1), "too_large"],
      [LIST + "\u0000", "not_text"],
      [LIST + "\u001b[31m", "not_text"],
      ["https://github.com/o/foo", "not_a_list"],
      ["default_channel = \"beta\"\n", "not_a_list"],
      ["schema_version = \"1.0\"\n", "not_a_list"],
      ["schema_version = \"1.0\"\n[limits]\ndownload_max_bytes = 1\n", "not_a_list"],
      ["[family.mainline]\naddons = [\"DBM\"]\n[sources.wowi]\nenabled = false\n", "not_a_list"],
      ["[[family.mainline.addon]]\nname = \"x\"\n[[family.mainline.addon.extra]]\n", "not_a_list"],
      ["running_policy = \"allow\"\n[family.mainline]\naddons = []\n", "not_a_list"],
    ]
    for (const [text, reason] of cases) {
      const shown = String(JSON.stringify(text)).slice(0, 40)
      expect([shown, M.pastedList(text)]).toEqual([shown, { ok: false, text: "", reason }])
    }
    // At the bound exactly, a list passes.
    const padded = LIST + "#".repeat(M.PASTE_MAX_BYTES - LIST.length)
    expect([padded.length, M.pastedList(padded).ok]).toEqual([M.PASTE_MAX_BYTES, true])
    // Each refusal in the player's words, the size bound named.
    expect(M.pasteRefusal("empty")).toBe("The clipboard is empty. Copy an addon list first, then paste it here.")
    expect(M.pasteRefusal("too_large")).toBe("The clipboard holds more than an addon list can (64 KB at most)")
    expect(M.pasteRefusal("not_text")).toBe("The clipboard doesn't hold plain text")
    expect(M.pasteRefusal("not_a_list")).toBe("The clipboard doesn't hold an addon list. Ask for one copied with Copy list.")
    expect(M.pasteRefusal("unreadable")).toBe("Couldn't read the clipboard: wl-paste is missing, or it holds no text")
    expect(M.pasteRefusal("anything else")).toBe(M.pasteRefusal("not_a_list"))
    expect(M.pasteArgv()).toEqual(["wl-paste", "--no-newline", "--type", "text"])
  })

  test("Copy list reads the scope's export; Paste list previews sync - there, never with --prune", () => {
    expect(M.exportRequest("", targets())).toEqual({ template: "export_all", slots: {}, label: "Copy every client's addon list" })
    expect(M.exportRequest("retail", targets())).toEqual({ template: "export_target", slots: { target: "retail" }, label: "Copy Retail's addon list" })
    expect(M.syncRequest("", targets())).toEqual({ template: "sync_all", slots: {}, label: "Use a pasted addon list" })
    expect(M.syncRequest("retail", targets())).toEqual({ template: "sync_target", slots: { target: "retail" }, label: "Use a pasted addon list on Retail" })
    const preview = M.buildArgv("sync_target", { target: "retail" }, opts({ preview: true, stdin: LIST }))
    expect(preview.argv.slice(9)).toEqual(["sync", "-v", "-", "-t", "retail"])
    expect(preview.argv).toContain("--dry-run")
    expect(preview.stdin).toBe(LIST)
    for (const name of ["export_all", "export_target", "sync_all", "sync_target"]) {
      expect([name, M.COMMANDS[name].argv.some((a) => ["--prune", "--write", "--overwrite", "--locked"].includes(a))]).toEqual([name, false])
    }
    // The export is a read: no progress, no stdin, no preview.
    const exported = M.buildArgv("export_target", { target: "retail" }, opts())
    expect(exported.argv.slice(6)).toEqual(["export", "-t", "retail"])
    expect(exported.stdin).toBeUndefined()
    expect(M.laneOf({ resource: "export", lane: "local" })).toBe("local")
  })

  test("the copy's words: what went on the clipboard, or why nothing did", () => {
    const t = targets()
    expect(M.exportedList(fixture("share-export-retail"), "retail", t)).toEqual({ ok: true,
      text: fixture("share-export-retail").data.content, entries: 3, line: "Copied Retail's addon list: 3 addons" })
    expect(M.exportedList(fixture("share-export-all"), "", t).line).toBe("Copied the addon list of every client: 3 addons")
    expect(M.exportedList(fixture("share-export-era"), "era", t)).toEqual({ ok: false, text: "", entries: 0,
      line: "omaddons manages no addons on Classic Era yet, so there's no list to copy" })
    expect(M.exportedList(null, "", t).line).toBe("Couldn't read the addon list to copy")
    const huge = JSON.parse(JSON.stringify(fixture("share-export-retail")))
    huge.data.content += "#".repeat(M.PASTE_MAX_BYTES)
    expect(M.exportedList(huge, "retail", t)).toEqual({ ok: false, text: "", entries: 0,
      line: "This addon list is longer than a paste can take (64 KB at most), so it isn't copied" })
    // Once wl-copy answered: the site's words, or that nothing was copied.
    expect(M.copyFlash(false, "Copied Retail's addon list: 3 addons")).toBe("Couldn't copy (wl-copy is missing)")
  })

  test("the pasted list's sheet groups what it would do: Conflicts, New, Unchanged, per client", () => {
    const all = decide("share-sync-preview")
    expect(all.kind).toBe("dialog")
    expect(all.plan.planId).toBe(fixture("share-sync-preview").data.plan_id)
    expect(M.dialogText(all.sheet).split("\n")).toEqual([
      "Use the pasted addon list on 2 clients?",
      "This makes 3 changes on Classic Era and Retail to match the list. Addons the list doesn't have stay as they are.",
      "Classic Era · New",
      "Baz v1 (new)",
      "Retail · Conflicts",
      "qux installed here from another source; kept as it is",
      "Bar pinned at v1",
      "Retail · New",
      "Baz v1 (new)",
      "Retail · Unchanged",
      "Foo v1",
      "Part of the list is for a client that isn't on this computer; it's left out.",
    ])
    expect([all.sheet.confirmLabel, all.sheet.cancelLabel, all.sheet.destructive]).toEqual(["Make 3 changes", "Cancel", false])
    // On one client, the groups alone.
    const retail = decide("share-sync-preview-retail")
    expect(retail.sheet.title).toBe("Use the pasted addon list on Retail?")
    expect(retail.sheet.items.map((i) => i.header).filter((h) => h !== "")).toEqual(["Conflicts", "New", "Unchanged"])
    expect(retail.sheet.confirmLabel).toBe("Make 2 changes")
    // A list of one addon: the lead says it, and no list of one (omad-8c50i.88).
    const only = JSON.parse(JSON.stringify(fixture("share-sync-preview-retail")))
    only.data.targets[0].items = only.data.targets[0].items.filter((i) => i.status === "installed")
    only.warnings = []
    const single = M.previewDecision({ mode: "confirm", path: "sync", targets: targets() }, only).sheet
    expect([single.lead, single.items, single.effects, single.details]).toEqual([
      "This makes 1 change on Retail to match the list: Baz v1 (new). Addons the list doesn't have stay as they are.", [], [], []])
    // Nothing to change: no plan, and nothing said (omad-vqkd), for a sync that is no paste.
    expect(decide("share-sync-nothing")).toEqual({ kind: "refresh", plan: null, heading: "", sheet: null,
      line: "", fixText: "" })
    // A pasted list says its clients already match it, by the client it was pasted on, or
    // for All (omad-8c50i.86); a list that changes something still asks, with no line.
    const pasted = (name, scope) => M.previewDecision({ mode: "confirm", path: "sync", targets: targets(), paste: { scope } }, fixture(name))
    table([
      ["all_clients", ["share-sync-nothing", ""], ["refresh", "Clients already match the list provided."]],
      ["one_client", ["share-sync-nothing", "retail"], ["refresh", "Retail already matches the list provided."]],
      ["a_change", ["share-sync-preview", ""], ["dialog", ""]],
    ], ([name, scope]) => {
      const d = pasted(name, scope)
      return [d.kind, d.line]
    })
  })

  test("what a list leaves out says why, and other changes say what they do", () => {
    const env = JSON.parse(JSON.stringify(fixture("share-sync-preview-retail")))
    const items = env.data.targets[0].items
    items.push({ request: "gh:o/gone", name: null, status: "failed", error: { code: "not_found", message: "m" } })
    items.push({ request: "wowi:1", name: null, status: "failed", error: { code: "no_compatible_release", message: "m" } })
    items.push({ request: "gh:o/odd", name: null, status: "failed", error: { code: "network", message: "m" } })
    items.push({ request: "Foo", name: "Foo", status: "skipped", skip_reason: "duplicate" })
    items.push({ request: "gh:o/up", name: "Up", status: "updated", from_version: "v2", to_version: "v1" })
    items.push({ request: "gh:o/free", name: "Free", status: "unpinned", from_version: "v3", to_version: "v3" })
    const lines = M.dialogText(M.previewDecision({ mode: "confirm", path: "sync", targets: targets() }, env).sheet).split("\n")
    expect(lines.slice(lines.indexOf("Left out"), lines.indexOf("Left out") + 5)).toEqual(["Left out", "gone not found",
      "wowi:1 no version for Retail", "odd can't be installed on Retail", "Foo listed twice"])
    expect(lines).toContain("Up v2 → v1")
    expect(lines).toContain("Free no longer pinned at v3")
  })

  test("a sheet item's group heads it on one client, and with its client on several", () => {
    const item = (client, group, name) => ({ op: "x", addon: name, client: client, clientKey: client, from: "", to: "", name: name, detail: "", header: "", group: group })
    const one = M.finishSheet({ items: [item("Retail", "New", "A"), item("Retail", "New", "B"), item("Retail", "Unchanged", "C")] })
    expect(one.items.map((i) => i.header)).toEqual(["New", "", "Unchanged"])
    const two = M.finishSheet({ items: [item("Retail", "New", "A"), item("Era", "New", "B")] })
    expect(two.items.map((i) => i.header)).toEqual(["Retail · New", "Era · New"])
    // Without groups, the clients alone head their items, as before.
    const plain = M.finishSheet({ items: [item("Retail", "", "A"), item("Retail", "", "B"), item("Era", "", "C")] })
    expect(plain.items.map((i) => i.header)).toEqual(["Retail", "", "Era"])
  })

  test("applying it says what changed; another source's addon was kept, never a failure", () => {
    const applied = M.applyResult(fixture("share-sync-apply"))
    expect(M.resultLine(applied, CONTEXT, targets())).toBe("Matched the addon list: 3 addons changed on 2 clients · 1 kept as it is")
  })

  test("a list the CLI refuses says where its mistake is, never <stdin>", () => {
    expect(M.pasteFailure(fixture("share-sync-invalid"))).toBe("The pasted addon list names a game omaddons doesn't know on line 3; nothing ran")
    const env = JSON.parse(JSON.stringify(fixture("share-sync-invalid")))
    env.error.details.reason = "bad_value"
    expect(M.pasteFailure(env)).toBe("The pasted addon list has a mistake on line 3; nothing ran")
    env.error.details.reason = "newer_schema"
    expect(M.pasteFailure(env)).toBe("The pasted addon list was made by a newer omaddons; update omaddons to use it")
    expect(M.pasteFailure(fixture("share-sync-preview"))).toBeNull()
  })

  test("y copies and Ctrl+V pastes in Addons; elsewhere Ctrl+V says where it works", () => {
    expect(M.keyName(0x56, "\u0016", 0x04000000)).toBe("Ctrl+V")
    expect(M.panelKey("y", "installed")).toEqual({ action: "copy", step: 0 })
    expect(M.panelKey("Ctrl+V", "installed")).toEqual({ action: "paste", step: 0 })
    expect(M.panelKey("Ctrl+V", "updates")).toEqual({ action: null, note: "Addon lists paste in Addons (2)" })
    // The share buttons' labels carry no key; their tooltips name it (omad-xdwy). In the
    // Addons view "addon" goes without saying, and Paste list opens no dialog of its own
    // before the plan sheet, so no "…" (omad-8c50i.10).
    expect(M.copy("share.copy")).toBe("Copy list")
    expect(M.copy("share.paste")).toBe("Paste list")
    // The caption the share line had is gone.
    expect(M.COPY["share.line"]).toBeUndefined()
    expect(M.keyTip("copy", "installed")).toMatch(/ \(y\)$/)
    expect(M.keyTip("paste", "installed")).toMatch(/ \(Ctrl\+V\)$/)
  })
})

// --------------------------------------------------- built-argv.json (step 3)

test("writes every built argv and the classifier's verdicts for the Rust check", () => {
  const built = []
  const refused = []
  const record = (template, slots, extra) => {
    try {
      const o = Object.assign(opts(), extra || {})
      const out = M.buildArgv(template, slots, o)
      const preview = Boolean(o.preview)
      const ifMatch = o.token || ""
      built.push({ template, slots, preview, token: ifMatch, path: M.templateShape(template).path, mutates: M.COMMANDS[template].mutates, argv: out.argv })
    } catch (e) {
      refused.push({ template, slots, reason: e.reason || e.message })
    }
  }
  // A previewed template builds only as its preview (its Yes is its plan's apply, below);
  // its real form is refused.
  const realForms = []
  for (const name of Object.keys(M.COMMANDS)) {
    const base = benignSlots(name)
    const bound = M.COMMANDS[name].preview === "bind"
    const extra = M.COMMANDS[name].preview ? withInput(name, { preview: true }) : { token: runOpts(name).token }
    record(name, base, extra)
    // A bound preview (G2) is recorded bound too: the same argv with its token.
    if (bound) record(name, base, { token: TOKEN })
    if (M.COMMANDS[name].preview) realForms.push([name, reasonOf(() => M.buildArgv(name, base, opts()))])
    for (const slot of M.templateShape(name).slots) {
      // A hostile failure-mode id is refused (`bad_fm`, buildArgv's table above), and so
      // are a hostile run id (`bad_run`), setting value (`bad_setting`), version
      // (`bad_version`), channel (`bad_channel`), release id (`bad_release`) and revision
      // (`bad_revision`); a hostile client folder too, unless it is absolute: those are
      // parsed by clap.
      if (["target", "fm", "run", "value", "version", "channel", "release_id", "revision"].indexOf(slot) !== -1) continue
      if (slot === "path") {
        for (const value of HOSTILE) record(name, Object.assign({}, base, { path: "/" + value }), extra)
        continue
      }
      for (const value of HOSTILE) record(name, Object.assign({}, base, { [slot]: value }), extra)
    }
  }
  expect(refused).toEqual([])
  expect(realForms.sort((a, b) => (a[0] < b[0] ? -1 : 1))).toEqual(PREVIEWED.concat(BOUND_PREVIEWS).sort()
    .map((name) => [name, BOUND_PREVIEWS.includes(name) ? "token_required" : "preview_required"]))

  const classified = []
  const real = [
    M.reduceStatus(fixture("status-attention")).targets[0].issues[0].remediation.argv,
    fixture("status-after-update").data.last_change.undo.argv,
    fixture("failure").error.fix_argv,
    fixture("remove-stale").error.fix_argv,
    // The doctor's own argv, which the widget refuses (G2): a repair's remediation and its
    // run's undo hint (`own_flow_only`), and a set-aside's forced one (`consent_flag`).
    fixture("repair-status").data.issues[0].remediation.argv,
    fixture("repair-run").undo_argv,
    fixture("setaside-status").data.targets.find((t) => t.id === "retail").issues[0].remediation.argv,
  ].concat(fixture("update").commands.map((c) => c.argv))
  for (const argv of CLASSIFIER_TABLE.map((row) => row[0]).concat(real)) {
    const verdict = M.classifyCliArgv(argv)
    let runnable = null
    let refusal = ""
    if (verdict.ok) {
      try {
        runnable = M.cliArgv(argv, opts()).argv
      } catch (e) {
        refusal = e.reason
        runnable = M.cliArgv(argv, opts({ preview: true })).argv
      }
    }
    classified.push({ argv, verdict, runnable, refusal })
  }
  // The apply a preview's plan runs, built only with that plan (M4-D28): a synthetic
  // preview's, and every real one step 1 wrote.
  const planned = []
  for (const extra of [{}, { confirmed: true }]) {
    const plan = M.planFrom(previewOf([item()]))
    planned.push({ plan_id: plan.planId, argv: M.cliArgv(plan.argv, opts(Object.assign({ plan: plan }, extra))).argv })
  }
  for (const name of PLANNED_PREVIEWS) {
    const plan = M.planFrom(fixture(name))
    planned.push({ plan_id: plan.planId, argv: M.cliArgv(plan.argv, opts({ plan: plan })).argv })
  }

  const stringArgv = (argv) => argv.every((a) => typeof a === "string")
  const doc = { binary: BINARY, built, classified: classified.filter((c) => stringArgv(c.argv)), planned }
  fs.writeFileSync(path.join(OUT, "built-argv.json"), JSON.stringify(doc, null, 1))
  expect(built.length).toBeGreaterThan(Object.keys(M.COMMANDS).length * 5)
  expect(classified.some((c) => c.refusal === "destructive_without_preview")).toBe(true)
  expect(classified.some((c) => c.verdict.reason === "apply_outside_plan")).toBe(true)
})

// ---------------------------------------------------------------- the doctor's repairs (G2)

// ubs:ignore — a failure-mode id (the doctor's name for an exposed token file), not a secret
const CREDENTIAL_FM = "fm-secrets-credential-file-mode"
const CREDENTIAL_PATH = CONTEXT.XDG_CONFIG_HOME + "/omaddons/credentials/github"

// A doctor envelope (M4-D34): the report's keys at the top level, no `data`.
function doctorEnvelope(command, exitCode, report) {
  return Object.assign({ ok: exitCode === 0, schema_version: "1.1", tool_version: "0.1.0", command: command, exit_code: exitCode },
    report, { warnings: [], commands: [] })
}

// One planned chmod of the credential (E6's ActionPlanned, flattened primitive).
function chmodAction(extra) {
  return Object.assign({ seq: 0, fix: 0, fm: CREDENTIAL_FM, op: "chmod", path: CREDENTIAL_PATH, mode: "0600",
    pre: { kind: "file", mode: "0644" }, post: { kind: "file", mode: "0600" }, guards: [], bytes: 0 }, extra || {})
}

// A `doctor fix` report: a dry run when `dryRun`, its actions planned, else taken.
function fixEnvelope(o) {
  const dryRun = o.dryRun === true
  const state = o.state || (dryRun ? "DONE_FINDINGS" : "DONE_OK")
  const exit = o.exit !== undefined ? o.exit : ({ DONE_OK: 0, DONE_FINDINGS: 1, DONE_PARTIAL: 2, DONE_FAILED: 3 })[state]
  const actions = o.actions || [chmodAction()]
  const report = {
    doctor_contract_version: "1.0", run_id: "2026-10-31T07-23-32Z__01M68DF7000000000000000000", run_dir: "/r",
    started_at: "2026-10-31T07:23:32Z", finished_at: "2026-10-31T07:23:33Z", state: state, dry_run: dryRun,
    tx: dryRun ? null : "01M68DFDPC0000000000000000",
    summary: { total_findings: 1, findings_before: 1, findings_after: o.findingsAfter === undefined ? (dryRun ? null : 0) : o.findingsAfter,
      actions_taken: dryRun ? null : (o.taken !== undefined ? o.taken : actions.length), actions_failed: dryRun ? null : 0,
      bytes_to_back_up: o.bytes || 0, bytes_backed_up: dryRun ? null : 0, backups_restored: dryRun ? null : 0 },
    findings: [], skipped: [],
    actions: dryRun ? null : actions.map((a) => Object.assign({}, a, { ok: true, bytes: undefined })),
    delegated: dryRun ? null : [],
    prunes: dryRun ? null : (o.prunes || []),
    actions_planned: dryRun ? actions : null,
    delegated_planned: dryRun ? (o.delegated || []) : null,
    prunes_planned: dryRun ? (o.prunes || []) : null,
    precondition: dryRun ? (o.token === undefined ? TOKEN : o.token) : null,
    undo_command: dryRun ? null : "omaddons doctor undo r", undo_argv: dryRun ? null : ["omaddons", "doctor", "undo", "r"],
  }
  if (o.error) report.error = o.error
  return doctorEnvelope("doctor fix", exit, report)
}

describe("the fm slot", () => {
  test("the table", () => {
    table([
      ["credential", CREDENTIAL_FM, CREDENTIAL_FM],
      ["underscore_subsystem", "fm-concurrency_primitives-journal-too-new", "fm-concurrency_primitives-journal-too-new"],
      ["a_list", "fm-a,fm-b", "bad_fm"],
      ["a_flag", "--force", "bad_fm"],
      ["upper_case", "fm-Secrets", "bad_fm"],
      ["a_subsystem_name", "concurrency_primitives", "bad_fm"],
    ], (fm) => {
      const reason = reasonOf(() => M.buildArgv("doctor_fix", { fm: fm }, opts({ preview: true })))
      if (reason) return reason
      const argv = M.buildArgv("doctor_fix", { fm: fm }, opts({ preview: true })).argv
      expect(argv[argv.length - 1]).toBe("--only=" + fm)
      return fm
    })
  })
})

describe("the doctor templates", () => {
  const flags = [BINARY, "--json", "--actor", "widget", "--reason", "Test (bar widget)", "--progress", "json"]
  test("the table", () => {
    table([
      ["machine_preview", ["doctor_fix", { fm: CREDENTIAL_FM }, { preview: true }],
        flags.concat(["--dry-run", "doctor", "fix", "--only=" + CREDENTIAL_FM])],
      ["client_preview", ["doctor_fix_target", { target: "retail", fm: CREDENTIAL_FM }, { preview: true }],
        flags.concat(["--dry-run", "doctor", "fix", "-t", "retail", "--only=" + CREDENTIAL_FM])],
      ["bound", ["doctor_fix", { fm: CREDENTIAL_FM }, { token: TOKEN }],
        flags.concat(["--if-match", TOKEN, "doctor", "fix", "--only=" + CREDENTIAL_FM])],
      ["real_without_a_token", ["doctor_fix", { fm: CREDENTIAL_FM }, {}], "token_required"],
      ["preview_with_a_token", ["doctor_fix", { fm: CREDENTIAL_FM }, { preview: true, token: TOKEN }], "token_in_preview"],
    ], ([name, slots, extra]) => reasonOf(() => M.buildArgv(name, slots, opts(extra))) || M.buildArgv(name, slots, opts(extra)).argv)
  })
})

// A status envelope with these issues on retail, and these of no client.
function statusWithIssues(issues, machine) {
  return { ok: true, schema_version: "1.1", tool_version: "0.1.0", command: "status", exit_code: 0, partial: false,
    data: { summary: { state: "attention", targets: 1, running: [], updates: { available: 0, targets: [] }, issues: { p0: 0, p1: 0, p2: 1, p3: 0 } },
      targets: [{ id: "retail", key: "k", display_name: "Retail", issues: issues }], issues: machine || [] },
    warnings: [], commands: [] }
}

function issueJson(extra) {
  return Object.assign({ id: CREDENTIAL_FM, severity: "P2", title: "the GitHub token file is readable by other users", addon: null,
    remediation: { command: "omaddons doctor fix --only " + CREDENTIAL_FM, argv: ["omaddons", "doctor", "fix", "--only", CREDENTIAL_FM], destructive: false },
    auto_fixable: true,
    explain: { command: "omaddons doctor explain " + CREDENTIAL_FM, argv: ["omaddons", "doctor", "explain", CREDENTIAL_FM] } }, extra || {})
}

describe("repairRequest", () => {
  test("the table", () => {
    const issue = (extra) => M.reduceStatus(statusWithIssues([issueJson(extra)])).targets[0].issues[0]
    const long = "x".repeat(150) + "\nsecond line " + "y".repeat(50)
    table([
      ["machine", [issue(), ""], { template: "doctor_fix", slots: { fm: CREDENTIAL_FM }, label: "Repair: the GitHub token file is readable by other users" }],
      ["client", [issue(), "retail"], { template: "doctor_fix_target", slots: { target: "retail", fm: CREDENTIAL_FM }, label: "Repair: the GitHub token file is readable by other users" }],
      ["not_auto_fixable", [issue({ auto_fixable: false }), ""], null],
      ["an_m3_issue", [issue({ auto_fixable: undefined }), ""], null],
      ["an_id_the_pattern_refuses", [issue({ id: "fm-Bad,list" }), ""], null],
      // omad-8c50i.27: the retention prune's remediation is destructive; the panel's repair
      // is the same bound template, which always previews first.
      ["a_destructive_remediation", [issue({ id: "fm-state_files-snapshots-past-retention", remediation: {
        command: "omaddons doctor fix --only fm-state_files-snapshots-past-retention -t retail",
        argv: ["omaddons", "doctor", "fix", "--only", "fm-state_files-snapshots-past-retention", "-t", "retail"], destructive: true } }), "retail"],
        { template: "doctor_fix_target", slots: { target: "retail", fm: "fm-state_files-snapshots-past-retention" },
          label: "Repair: the GitHub token file is readable by other users" }],
    ], ([i, t]) => M.repairRequest(i, t))
    const longRequest = M.repairRequest(issue({ title: long }), "")
    expect([longRequest.label.length, longRequest.label.endsWith("…"), longRequest.label.indexOf("\n")]).toEqual([120, true, -1])
    expect(M.buildArgv(longRequest.template, longRequest.slots, opts({ preview: true, label: longRequest.label })).argv).toContain("--dry-run")
  })
})

describe("issue rows", () => {
  const rowsOf = (issues, machine) => {
    const status = M.reduceStatus(statusWithIssues(issues, machine))
    return M.issueRows(M.issueSections(status.targets, [], "", status.issues))
  }
  test("issueOf keeps auto_fixable and explain, and an M3 issue gets none", () => {
    const reduced = M.reduceStatus(statusWithIssues([issueJson(), { id: "drift", severity: "P2", title: "t", remediation: { command: "x", argv: null } }]))
    const [repair, old] = reduced.targets[0].issues
    expect([repair.autoFixable, repair.explain.runnable, repair.explain.argv, repair.forced])
      .toEqual([true, true, ["omaddons", "doctor", "explain", CREDENTIAL_FM], false])
    expect([old.autoFixable, old.explain, old.forced]).toEqual([false, null, false])
  })
  test("the table", () => {
    const forcedArgv = ["omaddons", "doctor", "fix", "--only", "fm-concurrency_primitives-journal-too-new", "-t", "retail", "--force", "--yes"]
    const setAside = issueJson({ id: "fm-concurrency_primitives-journal-too-new", severity: "P0", auto_fixable: false,
      remediation: { command: forcedArgv.join(" "), argv: forcedArgv, destructive: true } })
    const explainOnly = issueJson({ auto_fixable: false,
      remediation: { command: "omaddons doctor explain fm-x -t retail", argv: ["omaddons", "doctor", "explain", "fm-x", "-t", "retail"], destructive: false } })
    const reinstall = issueJson({ id: "fm-external_artifacts-managed-files-modified", auto_fixable: false, explain: null,
      remediation: { command: "omaddons install Plater -t retail --reinstall", argv: ["omaddons", "install", "Plater", "-t", "retail", "--reinstall"], destructive: false } })
    const gc = issueJson({ auto_fixable: false,
      remediation: { command: "omaddons doctor gc --before 30d --dry-run", argv: ["omaddons", "doctor", "gc", "--before", "30d", "--dry-run"], destructive: true } })
    const pick = (r) => ({ fix: r.fix ? r.fix.template : null, action: r.action ? r.action.argv : null,
      explain: r.explain ? r.explain.argv : null, forced: r.forced, text: r.text,
      buttons: r.buttons.map((b) => b.text).join(", "), primary: r.primary,
      // No button's tooltip says what Enter does (omad-vqkd): a fix's is empty.
      fixTips: r.buttons.filter((b) => b.name === "fix").map((b) => b.tooltip) })
    table([
      // A repair's remediation argv is never shown: its preview lists what it does.
      ["an_auto_fixable_row", [issueJson()], { fix: "doctor_fix_target", action: null, explain: ["omaddons", "doctor", "explain", CREDENTIAL_FM],
        forced: false, text: "", buttons: "Repair, Explain", primary: "fix", fixTips: [""] }],
      ["a_set_aside_row", [setAside], { fix: null, action: null, explain: ["omaddons", "doctor", "explain", CREDENTIAL_FM],
        forced: true, text: forcedArgv.join(" "), buttons: "Explain, Copy command", primary: "explain", fixTips: [] }],
      ["a_doctor_explain_remediation", [explainOnly], { fix: null, action: null, explain: ["omaddons", "doctor", "explain", "fm-x", "-t", "retail"],
        forced: false, text: "", buttons: "Explain", primary: "explain", fixTips: [] }],
      // A reinstall previews through its template, as the Addons view's Repair does.
      ["a_runnable_reinstall", [reinstall], { fix: "reinstall", action: null,
        explain: null, forced: false, text: "", buttons: "Repair Plater", primary: "fix", fixTips: [""] }],
      ["a_doctor_gc_remediation", [gc], { fix: null, action: null, explain: ["omaddons", "doctor", "explain", CREDENTIAL_FM],
        forced: false, text: "omaddons doctor gc --before 30d --dry-run", buttons: "Explain, Copy command", primary: "explain", fixTips: [] }],
    ], (issues) => pick(rowsOf(issues)[0]))
    // A machine issue's repair takes no -t.
    const machine = M.reduceStatus(statusWithIssues([], [issueJson()])).issues
    expect(M.issueRows(M.issueSections([], [], "", machine))[0].fix.template).toBe("doctor_fix")
    // A forced remediation is never runnable.
    expect(M.reduceStatus(statusWithIssues([setAside])).targets[0].issues[0].remediation.runnable).toBe(false)
  })
})

describe("explainArgv", () => {
  test("the table", () => {
    const explain = ["omaddons", "doctor", "explain", CREDENTIAL_FM, "-t", "retail"]
    table([
      ["an_explain_read", explain, explain],
      ["a_repair", ["omaddons", "doctor", "fix", "--only", CREDENTIAL_FM], null],
      ["another_read", ["omaddons", "status"], null],
      ["a_widget_flag", ["omaddons", "doctor", "explain", CREDENTIAL_FM, "--actor", "agent"], null],
      ["not_omaddons", ["sh", "doctor", "explain", CREDENTIAL_FM], null],
      ["no_array", "omaddons doctor explain " + CREDENTIAL_FM, null],
      ["null", null, null],
    ], (argv) => M.explainArgv(argv))
    // A copy: the service never holds the row's own array.
    expect(M.explainArgv(explain)).not.toBe(explain)
  })
})

describe("doctorResult", () => {
  test("the table", () => {
    const pick = (r) => r === null ? null
      : { dryRun: r.dryRun, actions: r.actions.length, token: r.precondition, report: r.report, repaired: r.repaired, undoable: r.undoable,
        tx: r.tx, error: r.error ? r.error.code : null }
    const stale = fixEnvelope({ dryRun: false, state: "REFUSING", exit: 4,
      error: { code: "plan_stale", message: "the repair changed", fix: null, fix_argv: null, alternatives: [], retryable: false, details: { changed: ["observed"] } } })
    const refused = fixEnvelope({ dryRun: true, state: "REFUSING", exit: 4,
      error: { code: "doctor_refused", message: "needs --force", fix: null, fix_argv: null, alternatives: [], retryable: false, details: { reason: "force_required" } } })
    const remove = { ok: true, schema_version: "1.1", tool_version: "0.1.0", command: "remove", exit_code: 0, partial: false, data: {}, warnings: [], commands: [] }
    const explain = doctorEnvelope("doctor explain", 0, { failure_mode: { id: CREDENTIAL_FM }, instances: [], skipped: [], incomplete: null }) // ubs:ignore — a failure-mode id, not a secret
    table([
      ["dry_run_with_a_chmod", fixEnvelope({ dryRun: true }), { dryRun: true, actions: 1, token: TOKEN, report: true, repaired: false, undoable: false, tx: null, error: null }],
      ["real_done_ok", fixEnvelope({}), { dryRun: false, actions: 1, token: "", report: true, repaired: true, undoable: true, tx: "01M68DFDPC0000000000000000", error: null }],
      ["done_partial", fixEnvelope({ state: "DONE_PARTIAL" }), { dryRun: false, actions: 1, token: "", report: true, repaired: true, undoable: true, tx: "01M68DFDPC0000000000000000", error: null }],
      ["done_failed", fixEnvelope({ state: "DONE_FAILED", taken: 0 }), { dryRun: false, actions: 1, token: "", report: true, repaired: false, undoable: true, tx: "01M68DFDPC0000000000000000", error: null }],
      ["plan_stale", stale, { dryRun: false, actions: 1, token: "", report: false, repaired: false, undoable: true, tx: "01M68DFDPC0000000000000000", error: "plan_stale" }],
      ["doctor_refused", refused, { dryRun: true, actions: 1, token: TOKEN, report: false, repaired: false, undoable: false, tx: null, error: "doctor_refused" }],
      ["a_remove_envelope", remove, null],
      ["a_doctor_explain_envelope", explain, null],
      ["a_malformed_token", fixEnvelope({ dryRun: true, token: "pc1:nope" }), { dryRun: true, actions: 1, token: "", report: true, repaired: false, undoable: false, tx: null, error: null }], // ubs:ignore — a malformed preview token, not a secret
    ], (env) => pick(M.doctorResult(env)))
  })
})

describe("displayPath", () => {
  const targets = [{ id: "retail", clientDir: CONTEXT.HOME + "/Games/wow/_retail_" }]
  test("the table", () => {
    table([
      ["config", [CREDENTIAL_PATH, CONTEXT], "<config>/credentials/github"],
      ["state", [CONTEXT.XDG_STATE_HOME + "/omaddons/history.jsonl", CONTEXT], "<state>/history.jsonl"],
      ["cache", [CONTEXT.XDG_CACHE_HOME + "/omaddons/blobs/ab", CONTEXT], "<cache>/blobs/ab"],
      ["a_client_dir", [CONTEXT.HOME + "/Games/wow/_retail_/Interface/AddOns/Foo", CONTEXT, targets], "retail:Interface/AddOns/Foo"],
      ["home", [CONTEXT.HOME + "/notes.txt", CONTEXT], "~/notes.txt"],
      ["outside_every_root", ["/etc/passwd", CONTEXT], "/etc/passwd"],
      ["not_a_component_boundary", [CONTEXT.XDG_CONFIG_HOME + "/omaddons2/x", CONTEXT], "~/.config/omaddons2/x"],
      ["below_wtf", [CONTEXT.HOME + "/Games/wow/_retail_/WTF/Account/ME/SavedVariables/x.lua", CONTEXT, targets], "(a path under WTF/, not shown)"],
      ["the_longest_prefix_wins", [CONTEXT.HOME + "/Games/wow/_retail_", CONTEXT, targets], "retail:"],
      ["no_context", [CREDENTIAL_PATH], CREDENTIAL_PATH],
    ], ([p, context, t]) => M.displayPath(p, context, t))
  })
})

describe("repairActionLine", () => {
  test("the table", () => {
    table([
      ["chmod", chmodAction(), "chmod 0600 <config>/credentials/github (was 0644)"],
      ["chmod_without_pre_mode", chmodAction({ pre: { kind: "file" } }), "chmod 0600 <config>/credentials/github"],
      ["chmod_that_exposes", chmodAction({ mode: "0644", pre: { kind: "file", mode: "0600" } }),
        "chmod 0644 <config>/credentials/github (was 0600) (readable by other users again)"],
      ["rewrite_with_a_size", { op: "write_file", path: CREDENTIAL_PATH, mode: "0600", backup: "<run>/backups/github", bytes: 7, pre: { kind: "file" } },
        "Rewrite <config>/credentials/github (7 B; the old file is kept for undo)"],
      ["create", { op: "write_file", path: CREDENTIAL_PATH, mode: "0600", bytes: 2048, pre: { kind: "absent" } }, "Create <config>/credentials/github (2.0 kB)"],
      ["rewrite_in_a_real_run", { op: "write_file", path: CREDENTIAL_PATH, mode: "0600", backup: "<run>/b", ok: true, pre: { kind: "file" } },
        "Rewrite <config>/credentials/github (the old file is kept for undo)"],
      ["move", { op: "rename_noreplace", path: CONTEXT.XDG_CACHE_HOME + "/omaddons/blobs/ab", to: "<run>/quarantine/blobs/ab" },
        "Move <cache>/blobs/ab to <run>/quarantine/blobs/ab"],
      ["reactivation", { op: "rename_noreplace", path: "<run>/quarantine/j", to: CONTEXT.XDG_STATE_HOME + "/omaddons/journal/t.jsonl", activation: true },
        "Reactivate the interrupted change's journal (<state>/journal/t.jsonl); the next change finishes it"],
      ["an_unknown_op", { op: "set_xattr", path: "/x" }, "set xattr /x"],
    ], (action) => M.repairActionLine(action, CONTEXT, []))
  })
})

describe("doctorPreviewDecision", () => {
  const spec = { template: "doctor_fix", slots: { fm: CREDENTIAL_FM } }
  test("the table", () => {
    const thirteen = Array.from({ length: 13 }, (_, i) => chmodAction({ seq: i, path: CONTEXT.XDG_CONFIG_HOME + "/omaddons/credentials/k" + i }))
    // The decision with its sheet as text, after the title its spec's label gives.
    const pick = (d) => ({ kind: d.kind, token: d.token, line: d.line, lines: d.sheet ? M.dialogText(d.sheet).split("\n").slice(1) : [] })
    table([
      ["one_chmod", fixEnvelope({ dryRun: true }), { kind: "dialog", token: TOKEN, line: "",
        lines: ["This makes the change below to repair it. Undo last reverts it.", "chmod 0600 <config>/credentials/github (was 0644)"] }],
      ["bytes_to_back_up", fixEnvelope({ dryRun: true, bytes: 7 }), { kind: "dialog", token: TOKEN, line: "",
        lines: ["This makes the change below to repair it. Undo last reverts it.", "chmod 0600 <config>/credentials/github (was 0644)",
          "Details:", "Keeps a copy of 7 B first, for undo."] }],
      ["a_delegated_recovery_only", fixEnvelope({ dryRun: true, actions: [], delegated: [{ tx: "01TX", family: "folder", phase: "prepared", direction: "roll_back" }] }),
        { kind: "dialog", token: TOKEN, line: "", lines: ["This finishes an interrupted change to repair it. Undo last reverts it.",
          "Also finishes the interrupted change 01TX (roll back)."] }],
      ["nothing_planned", fixEnvelope({ dryRun: true, actions: [] }), { kind: "refresh", token: "", line: "", lines: [] }],
      // A prune is not undone, so its lead says nothing of Undo.
      ["a_prune_only", fixEnvelope({ dryRun: true, actions: [], prunes: [{ fm: CREDENTIAL_FM, target: "era", key: "01KEY", txs: ["01A", "01B"] }] }),
        { kind: "dialog", token: TOKEN, line: "", lines: ["This makes the change below to repair it.", "Delete 2 undo snapshots on era",
          "Those changes can no longer be undone; omaddons would delete these snapshots after its next change anyway."] }],
      // omad-8c50i.27: a dry run that prunes offers its bound run as destructive; the panel
      // previews every repair anyway, so the same sheet, its effect line saying so.
      ["a_prune_whose_bound_run_is_destructive", Object.assign(fixEnvelope({ dryRun: true, actions: [],
        prunes: [{ fm: CREDENTIAL_FM, target: "era", key: "01KEY", txs: ["01A", "01B"] }] }), { commands: [{ action: "doctor_fix",
        command: "omaddons doctor fix --if-match " + TOKEN, argv: ["omaddons", "doctor", "fix", "--if-match", TOKEN], destructive: true }] }),
        { kind: "dialog", token: TOKEN, line: "", lines: ["This makes the change below to repair it.", "Delete 2 undo snapshots on era",
          "Those changes can no longer be undone; omaddons would delete these snapshots after its next change anyway."] }],
      ["a_prune_of_another_failure_mode", fixEnvelope({ dryRun: true, prunes: [{ fm: "fm-other", target: "era", key: "01KEY", txs: ["01A"] }] }),
        { kind: "refuse", token: "", line: M.copy("decision.repair.more"), lines: [] }],
      ["another_failure_mode", fixEnvelope({ dryRun: true, actions: [chmodAction(), chmodAction({ fm: "fm-other" })] }),
        { kind: "refuse", token: "", line: M.copy("decision.repair.more"), lines: [] }],
      ["no_token", fixEnvelope({ dryRun: true, token: null }), { kind: "refuse", token: "", line: M.copy("decision.repair.unbound"), lines: [] }],
      ["doctor_refused", fixEnvelope({ dryRun: true, state: "REFUSING", exit: 4, error: { code: "doctor_refused", message: "no" } }),
        { kind: "failed", token: "", line: "", lines: [] }],
      ["not_a_doctor_envelope", statusWithIssues([]), { kind: "failed", token: "", line: "", lines: [] }],
    ], (env) => pick(M.doctorPreviewDecision(spec, env, CONTEXT, [])))
    // Every operation is listed: no cap.
    const many = M.doctorPreviewDecision(spec, fixEnvelope({ dryRun: true, actions: thirteen }), CONTEXT, [])
    expect([many.sheet.lead, many.sheet.items.length, many.sheet.items[12].text]).toEqual([
      "This makes the 13 changes below to repair it. Undo last reverts it.", 13, "chmod 0600 <config>/credentials/k12 (was 0644)"])
    expect(M.dialogText(many).split("\n").length).toBe(15)
    // The title is the problem's, from the request's label.
    expect([many.sheet.title, M.doctorPreviewDecision(Object.assign({ label: "Repair: The token file is readable" }, spec), fixEnvelope({ dryRun: true }),
      CONTEXT, []).sheet.title]).toEqual(["Repair this problem?", "Repair: The token file is readable?"])
  })
})

describe("doctorResultLine", () => {
  test("the table", () => {
    const three = [chmodAction(), chmodAction({ seq: 1 }), chmodAction({ seq: 2 })]
    table([
      ["repaired_one", fixEnvelope({}), "Repaired: chmod 0600 <config>/credentials/github (was 0644)"],
      ["repaired_three", fixEnvelope({ actions: three }), "Repaired: chmod 0600 <config>/credentials/github (was 0644) (and 2 more)"],
      ["nothing_repaired", fixEnvelope({ taken: 0, actions: [] }), "Nothing was repaired"],
      ["pruned", fixEnvelope({ taken: 0, actions: [], prunes: [{ fm: CREDENTIAL_FM, target: "era", key: "01KEY", outcome: "pruned", pruned: ["01A", "01B", "01C"] }] }),
        "Deleted 3 undo snapshots on era"],
      ["nothing_repaired_one_finding_left", fixEnvelope({ state: "DONE_FINDINGS", taken: 0, actions: [], findingsAfter: 1 }),
        "Nothing was repaired; 1 finding remains (see Issues)"],
      ["partial", fixEnvelope({ state: "DONE_PARTIAL", findingsAfter: 2 }), "Partly repaired (1 change); 2 findings remain"],
      ["rolled_back", fixEnvelope({ state: "DONE_FAILED", taken: 0 }), "The repair failed and was rolled back; nothing changed"],
      ["plan_stale", fixEnvelope({ state: "REFUSING", exit: 4, error: { code: "plan_stale", message: "the files changed" } }), "the files changed"],
    ], (env) => M.doctorResultLine(env, CONTEXT, []))
    // resultLine answers a repair with its own line, whatever its exit.
    expect(M.resultLine(fixEnvelope({ dryRun: true }), CONTEXT, [])).toBe("Nothing was repaired")
    expect(M.resultLine(fixEnvelope({}), CONTEXT, [])).toBe("Repaired: chmod 0600 <config>/credentials/github (was 0644)")
  })
})

describe("explainLines", () => {
  const fm = (extra) => Object.assign({ id: CREDENTIAL_FM, subsystem: "secrets", severity: "P2", title: "A credential file other users can read",
    description: "Its mode lets other users read it.", why: "Anyone on this machine can take the token.", tier: "cached",
    fixer: { ops: ["chmod"], scopes: ["config"], enabled: true, needs_force: false }, manual: null }, extra || {})
  const instance = (extra) => Object.assign({ id: CREDENTIAL_FM, instance: CREDENTIAL_FM + "@machine", label: "machine · <config>/credentials/github",
    evidence: { path: CREDENTIAL_PATH, mode: "0644", private: false, size: 41 }, remediation: { command: "omaddons doctor fix --only " + CREDENTIAL_FM } }, extra || {})
  const env = (f, instances, incomplete) => doctorEnvelope("doctor explain", 0, { failure_mode: f, instances: instances, skipped: [], incomplete: incomplete || null })
  test("the table", () => {
    const head = ["A credential file other users can read", "Its mode lets other users read it.", "Why it matters: Anyone on this machine can take the token."]
    const one = ["machine · <config>/credentials/github", "  mode: 0644", "  path: <config>/credentials/github", "  private: no", "  size: 41",
      "  In a terminal: omaddons doctor fix --only " + CREDENTIAL_FM]
    table([
      ["title_description_why", env(fm(), [instance()]), head.concat(one)],
      ["no_fixer", env(fm({ fixer: null }), []), head.concat(["No automatic repair", "No instance found now; it may be resolved"])],
      ["needs_force", env(fm({ fixer: { enabled: true, needs_force: true } }), []),
        head.concat(["Its repair needs your deliberate consent: read this, then run the command below in a terminal", "No instance found now; it may be resolved"])],
      ["off_by_default", env(fm({ fixer: { enabled: false, needs_force: false } }), []),
        head.concat(["Its repair is off by default: run the command below in a terminal", "No instance found now; it may be resolved"])],
      ["by_hand", env(fm({ manual: { instruction: "chmod 600 <path>", why: "it is outside <config>" } }), []),
        head.concat(["By hand: chmod 600 <path> (it is outside <config>)", "No instance found now; it may be resolved"])],
      ["no_instance_and_cut_short", env(fm(), [], { limit: "deadline", deadline_ms: 2000, max_entries: null }),
        head.concat(["No instance found now; it may be resolved", "The check was cut short (deadline); this may be incomplete"])],
      ["not_explain", fixEnvelope({ dryRun: true }), []],
    ], (e) => M.explainLines(e, CONTEXT, []))
  })
  test("evidence values, and the bounds", () => {
    const values = env(fm(), [instance({ evidence: { a_path: CREDENTIAL_PATH, b_wtf: CONTEXT.HOME + "/g/WTF/Account/ME/x", c_list: ["1", "2", "3", "4", "5", "6", "7"],
      d_object: { x: 1 }, e_null: null } })])
    expect(M.explainLines(values, CONTEXT, []).slice(4, 7)).toEqual(["  a path: <config>/credentials/github", "  b wtf: (a path under WTF/, not shown)",
      "  c list: 1, 2, 3, 4, 5 and 2 more"])
    const keys = {}
    for (let i = 0; i < 13; i++) keys["k" + String(i).padStart(2, "0")] = i
    const many = M.explainLines(env(fm(), [instance({ evidence: keys })]), CONTEXT, [])
    expect(many.filter((l) => l.startsWith("  k")).length).toBe(12)
    const six = M.explainLines(env(fm(), Array.from({ length: 6 }, (_, i) => instance({ label: "i" + i, evidence: {}, remediation: {} }))), CONTEXT, [])
    expect(six.slice(3)).toEqual(["i0", "i1", "i2", "i3", "i4", "(and 1 more)"])
  })
})

describe("explainFor", () => {
  test("the table", () => {
    const explanation = { selection: { key: "p/retail/0" }, lines: ["a"] }
    table([
      ["its_row", [explanation, { key: "p/retail/0" }], ["a"]],
      ["another_row", [explanation, { key: "p/retail/1" }], null],
      ["no_explanation", [null, { key: "p/retail/0" }], null],
    ], ([e, row]) => M.explainFor(e, row))
  })
})

describe("staleText for doctor fix", () => {
  const staleFix = (changed) => fixEnvelope({ state: "REFUSING", exit: 4,
    error: { code: "plan_stale", message: "m", details: changed === undefined ? {} : { changed: changed } } })
  test("the table", () => {
    const after = ". Nothing ran; here is what would happen now."
    table([
      ["observed", staleFix(["observed"]), "Changed since you looked: the files this repair checks" + after],
      ["selection_and_observed", staleFix(["selection", "observed"]), "Changed since you looked: what it would do; the files this repair checks" + after],
      ["no_parts", staleFix(undefined), "Changed since you looked: the repair" + after],
      ["a_remove", { ok: false, schema_version: "1.1", tool_version: "0.1.0", command: "remove", exit_code: 4,
        error: { code: "plan_stale", message: "m", details: { changed: ["observed"] } } }, "Changed since you looked: files it would change were changed" + after],
    ], (env) => M.staleText(env))
  })
})

describe("repair undo texts", () => {
  const undoEnv = (revertedKind, targets) => ({ ok: true, schema_version: "1.1", tool_version: "0.1.0", command: "undo", exit_code: 0, partial: false,
    data: { dry_run: true, kind: "repair", reverted: { tx: "01TX", kind: revertedKind, targets: targets }, folders: null,
      repairs: [{ seq: 0, fix: 0, fm: CREDENTIAL_FM, op: "chmod", path: CREDENTIAL_PATH, to_rel: null, octal_mode: "0644", activation: false }] },
    warnings: [], commands: [] })
  test("the table", () => {
    table([
      ["label_home_side", M.lastChangeOf({ kind: "repair", targets: [], undo: null }).label, "Undo repair"],
      ["label_on_a_client", M.lastChangeOf({ kind: "repair", targets: ["retail"], undo: null }, "ok", [{ id: "retail", displayName: "Retail" }]).label,
        "Undo repair on Retail"],
      // omad-8c50i.65: what the click does (no approval here, so no Details).
      ["undo_sheet", M.dialogText(M.confirmSheet("undo", undoEnv("repair", []), CONTEXT, [])),
        "Undo the repair?\nThis reverses what the repair changed.\nchmod 0644 <config>/credentials/github (readable by other users again)"],
      ["redo_sheet", (() => {
        const sheet = M.confirmSheet("undo", undoEnv("undo", [{ id: "retail", key: "k" }]), CONTEXT, [{ id: "retail", key: "k", displayName: "Retail" }])
        return [sheet.title, sheet.lead, sheet.confirmLabel]
      })(), ["Redo the repair?", "This makes the repair's changes again.", "Redo the repair"]],
      ["result", M.resultLine(Object.assign(undoEnv("repair", []), { data: Object.assign(undoEnv("repair", []).data, { dry_run: false }) })), "Undid the repair (1 change)"],
      ["redo_result", M.resultLine(Object.assign(undoEnv("undo", [{ id: "retail" }]), { data: Object.assign(undoEnv("undo", [{ id: "retail" }]).data, { dry_run: false }) }),
        null, [{ id: "retail", displayName: "Retail" }]), "Redid the repair on Retail (1 change)"],
      ["a_folder_undo", M.dialogText(M.confirmSheet("undo", { ok: true, schema_version: "1.1", tool_version: "0.1.0", command: "undo", exit_code: 0,
        data: { kind: "folders", reverted: { kind: "update" }, transactions: [{ target: { id: "retail" } }], folders: { restored: ["A"], removed: ["B"] } } })),
        // No transaction id: the fallback's sentence per folder, and Details.
        "Undo the update on retail?\nThis puts retail back as it was before the update.\nRemoves the folder B.\nPuts back the folder A as it was."
        + "\nDetails:\nRemoves the folder B. Redo, in History, puts it back.\nPuts back the folder A as it was."],
    ], (value) => value)
  })
})

// ------------------------------------------------- the undo sheet (omad-8c50i.65)

describe("the undo sheet (omad-8c50i.65)", () => {
  const AT = "2026-11-01T00:00:00Z"
  const FOREVER = [{ id: "forever", key: "_forever_", displayName: "WoW: Forever" }]
  const RETAIL = [{ id: "retail", key: "_retail_", displayName: "Retail" }]
  const BOTH = [{ id: "era", key: "_classic_era_", displayName: "Classic Era" }, { id: "retail", key: "_retail_", displayName: "Retail" }]
  // History's line of a transaction on one client, as reduceHistory gives it. An item's
  // `folders` is never 0 from the CLI (a record op names its folder); `moved` 0 is a
  // change of its record alone.
  const line = (tx, kind, target, items, reverts) => ({ tx, run: tx + "R", kind, at: AT, actor: "human", reason: null, reverts: reverts || null,
    plan: null, targets: [{ id: target, key: "_" + target + "_" }], backup: null, restoredFrom: "",
    items: items.map((i) => Object.assign({ addon: null, change: "", folders: 1, moved: 1, from: null, to: null, skipsMarked: [], skipsCleared: [] }, i)) })
  const historyOf = (...entries) => ({ failed: false, truncated: false, skipped: false, entries })
  // One transaction of an undo's preview, and a release it marks or clears.
  const tx = (reverted, target, extra) => Object.assign({ target: { id: target, key: "_" + target + "_" }, reverted, status: "planned", error: null,
    skips_marked: [], skips_cleared: [] }, extra || {})
  const skip = (addon, version) => ({ addon, version, release: { source: "gh:o/" + addon.toLowerCase(), tag: version } })
  // A transaction's own folders and settings counts (omad-8c50i.82), for `tx`'s extra.
  const ownFacts = (sv, folders) => ({ folders: Object.assign({ restored: [], removed: [] }, folders || {}),
    saved_variables: Object.assign({ policy: "auto", restored: 0, unchanged: 0, deferred: 0, kept: 0 }, sv) })
  // A folder undo's preview (src/app/undo.rs UndoData) that stored a plan, its approval's
  // reasons in the CLI's order (src/app/approval.rs).
  const folderUndo = (f) => {
    const removed = f.removed || []
    const reasons = [removed.length ? "folders_removed" : "", f.running ? "while_running" : "", "destructive"].filter((r) => r)
    return envOf({ dry_run: true, plan_id: PLAN_ID, plan_expires_at: "2100-01-02T00:00:00Z", kind: "folders",
      reverted: Object.assign({ tx: "T1", kind: "install", at: AT, target: null, targets: [] }, f.reverted || {}),
      folders: Object.assign({ restored: [], removed: [] }, f.folders || {}),
      saved_variables: Object.assign({ policy: "auto", restored: 0, unchanged: 0, deferred: 0, kept: 0 }, f.saved_variables || {}),
      // Omitted unless the undo reverts a whole restore or the undo of one.
      ...(f.changed_since === undefined ? {} : { changed_since: f.changed_since }), reload_required: f.reload_required || "none",
      transactions: f.transactions || [tx("T1", "forever")],
      approval: { routine: false, reasons, selection: [], scope: scopeOf({ folders_removed: removed, while_running: !!f.running }) } },
    [offer(PLAN_ID, { destructive: true })],
    { command: "undo", warnings: (f.warnings || []).map((code) => ({ code, message: "m", fix: null, fix_argv: null, targets: [] })) })
  }
  // The sheet the panel opens, through the stored plan as the Service does.
  const sheetOf = ({ env, history, targets }) =>
    M.previewDecision({ mode: "confirm", shown: [], again: false, path: "undo", context: CONTEXT, targets, history }, env).sheet
  const read = (s) => ({ title: s.title, lead: s.lead, items: s.items.map((i) => [i.header, i.name, i.detail]),
    effects: s.effects.map((e) => [e.severity, e.text]), confirm: s.confirmLabel, details: s.details.map((e) => [e.severity, e.text]) })
  const UNDOES = ["normal", "Undoes the change. Redo, in History, makes it again."]
  const REDOES = ["normal", "Makes the change again. Undo, in History, undoes it again."]
  const gone = (folder) => ["urgent", "Removes the folder " + folder + ". Redo, in History, puts it back."]
  const back = (folder) => ["normal", "Puts back the folder " + folder + " as it was."]
  const skipNote = (releases, n) => ["normal", "Updates, automatic ones too, then pass over " + releases + " until a newer release comes out, or until you choose "
    + "Offer again on " + (n === 1 ? "its row" : "their rows") + " in Updates."]
  // The History read with each real undo preview, where it is not the `history` scene's.
  const REAL_HISTORY = { "skip-undo-preview": "skip-history", "plan-undo": "plan-history", "undo-install-preview": "undo-install-history",
    "restore-undo-preview": "restore-history", "undo-redo-preview": "redo-chain-history" }

  // Every row of the bead's "Before and after" table, by its kind column.
  const BEFORE_AND_AFTER = [
    ["install, one addon", {
      env: folderUndo({ removed: ["BugSack"], folders: { removed: ["BugSack"] } }), targets: FOREVER,
      history: historyOf(line("T1", "install", "forever", [{ addon: "BugSack", change: "installed", to: "v12.1.10" }])) },
    { title: "Undo installing BugSack?", lead: "This removes BugSack v12.1.10 from WoW: Forever.", items: [], effects: [], confirm: "Remove BugSack",
      details: [gone("BugSack"), UNDOES] }],
    // Items sort by client, then effect, then addon: BugGrabber first.
    ["install with a dependency", {
      env: folderUndo({ removed: ["BugGrabber", "BugSack"], folders: { removed: ["BugGrabber", "BugSack"] } }), targets: FOREVER,
      history: historyOf(line("T1", "install", "forever", [{ addon: "BugSack", change: "installed", to: "v12.1.10" },
        { addon: "BugGrabber", change: "installed", to: "v12.1.3" }])) },
    { title: "Undo installing 2 addons?", lead: "This removes BugGrabber and BugSack from WoW: Forever.",
      items: [["", "BugGrabber", "v12.1.3"], ["", "BugSack", "v12.1.10"]], effects: [], confirm: "Remove 2 addons",
      details: [gone("BugGrabber"), gone("BugSack"), UNDOES] }],
    ["update, one addon", {
      env: folderUndo({ reverted: { kind: "update" }, folders: { restored: ["DBM-Core", "DBM-StatusBarTimers"] },
        transactions: [tx("T1", "retail", { skips_marked: [skip("DBM", "12.1.15")] })] }), targets: RETAIL,
      history: historyOf(line("T1", "update", "retail", [{ addon: "DBM", change: "updated", from: "12.1.14", to: "12.1.15", folders: 2 }])) },
    { title: "Undo updating DBM?", lead: "This takes DBM on Retail from 12.1.15 back to 12.1.14.", items: [], effects: [skipNote("DBM 12.1.15", 1)],
      confirm: "Take DBM back to 12.1.14",
      details: [UNDOES, back("DBM-Core"), back("DBM-StatusBarTimers"), ["normal", "Updates then pass over DBM 12.1.15."]] }],
    // decided: a mixed undo's groups follow UNDO_EFFECTS' order, Removes before Takes back.
    ["update with a new dependency (mixed)", {
      env: folderUndo({ reverted: { kind: "update" }, removed: ["LibDBIcon-1.0"], folders: { restored: ["DBM-Core"], removed: ["LibDBIcon-1.0"] },
        transactions: [tx("T1", "retail", { skips_marked: [skip("DBM", "12.1.15")] })] }), targets: RETAIL,
      history: historyOf(line("T1", "update", "retail", [{ addon: "DBM", change: "updated", from: "12.1.14", to: "12.1.15", folders: 2 },
        { addon: "LibDBIcon", change: "installed", to: "1.0" }])) },
    { title: "Undo updating 2 addons?", lead: "This puts LibDBIcon and DBM on Retail back as they were before the update:",
      items: [["Removes", "LibDBIcon", "1.0"], ["Takes back", "DBM", "12.1.15 → 12.1.14"]], effects: [skipNote("DBM 12.1.15", 1)],
      confirm: "Undo the update",
      details: [gone("LibDBIcon-1.0"), UNDOES, back("DBM-Core"), ["normal", "Updates then pass over DBM 12.1.15."]] }],
    ["take-over", {
      env: folderUndo({ reverted: { kind: "adopt" } }), targets: FOREVER,
      history: historyOf(line("T1", "adopt", "forever", [{ addon: "DBM", change: "adopted", to: "12.1.15", folders: 3 }])) },
    { title: "Undo taking over DBM?", lead: "omaddons stops managing DBM on WoW: Forever. Its folders stay as they are.", items: [], effects: [],
      confirm: "Stop managing DBM", details: [UNDOES] }],
    ["pin", {
      env: folderUndo({ reverted: { kind: "pin" } }), targets: FOREVER,
      history: historyOf(line("T1", "pin", "forever", [{ addon: "BugGrabber", change: "pinned", from: "v12.1.3", to: "v12.1.3", moved: 0 }])) },
    { title: "Undo pinning BugGrabber?", lead: "This unpins BugGrabber on WoW: Forever, so updates reach it again.", items: [], effects: [],
      confirm: "Unpin BugGrabber", details: [UNDOES] }],
    ["unpin", {
      env: folderUndo({ reverted: { kind: "pin" } }), targets: FOREVER,
      history: historyOf(line("T1", "pin", "forever", [{ addon: "BugGrabber", change: "unpinned", from: "v12.1.3", to: "v12.1.3", moved: 0 }])) },
    { title: "Undo unpinning BugGrabber?", lead: "This pins BugGrabber on WoW: Forever at v12.1.3 again.", items: [], effects: [],
      confirm: "Pin BugGrabber", details: [UNDOES] }],
    // The lead says the release once: no skip line under it.
    ["skip a release", {
      env: folderUndo({ reverted: { kind: "skip" }, transactions: [tx("T1", "retail", { skips_cleared: [skip("DBM", "12.1.15")] })] }), targets: RETAIL,
      history: historyOf(line("T1", "skip", "retail", [{ addon: "DBM", change: "skip_marked", moved: 0, skipsMarked: ["12.1.15"] }])) },
    { title: "Undo skipping a release of DBM?", lead: "This offers DBM 12.1.15 on Retail again.", items: [], effects: [], confirm: "Offer again",
      details: [UNDOES, ["normal", "Updates offer DBM 12.1.15 again."]] }],
    ["offer again", {
      env: folderUndo({ reverted: { kind: "skip" }, transactions: [tx("T1", "retail", { skips_marked: [skip("DBM", "12.1.15")] })] }), targets: RETAIL,
      history: historyOf(line("T1", "skip", "retail", [{ addon: "DBM", change: "skip_cleared", moved: 0, skipsCleared: ["12.1.15"] }])) },
    { title: "Undo offering a release of DBM again?", lead: "This skips DBM 12.1.15 on Retail again.", items: [], effects: [], confirm: "Skip it",
      details: [UNDOES, ["normal", "Updates then pass over DBM 12.1.15."]] }],
    ["pasted addon list (sync)", {
      env: folderUndo({ reverted: { kind: "sync" }, removed: ["Foo"], folders: { restored: ["Bar"], removed: ["Foo"] },
        transactions: [tx("T1", "retail")] }), targets: RETAIL,
      history: historyOf(line("T1", "sync", "retail", [{ addon: "Foo", change: "installed", to: "v1" },
        { addon: "Bar", change: "updated", from: "v1", to: "v2" }])) },
    { title: "Undo matching your addon list?", lead: "This puts Foo and Bar on Retail back as they were before you matched your addon list:",
      items: [["Removes", "Foo", "v1"], ["Takes back", "Bar", "v2 → v1"]], effects: [], confirm: "Undo the addon list",
      details: [gone("Foo"), UNDOES, back("Bar")] }],
    ["one addon's settings restored", {
      env: folderUndo({ reverted: { kind: "restore" }, transactions: [tx("T1", "retail")] }), targets: RETAIL,
      history: historyOf(line("T1", "restore", "retail", [{ addon: "WeakAuras", change: "settings_restored", moved: 0 }])) },
    { title: "Undo restoring WeakAuras' settings?", lead: "This puts WeakAuras' settings on Retail back as they were before the restore.",
      items: [], effects: [], confirm: "Undo the restore", details: [UNDOES] }],
    ["all settings restored", {
      env: folderUndo({ reverted: { kind: "restore" }, changed_since: 3, transactions: [tx("T1", "retail")] }), targets: RETAIL,
      history: historyOf(line("T1", "restore", "retail", [{ change: "settings_restored", moved: 0 }])) },
    { title: "Undo restoring the settings?", lead: "This puts every setting on Retail back as it was before the restore.", items: [],
      effects: [["urgent", "Also undoes every play session since the restore: 3 files the game changed (undo data keeps them)."]],
      confirm: "Undo the restore",
      details: [UNDOES, ["urgent", "Also undoes every play session since the restore: 3 files the game changed (undo data keeps them)."]] }],
    ["repair of files (install --reinstall)", {
      env: folderUndo({ reverted: { kind: "update" }, folders: { restored: ["DBM-Core"] }, transactions: [tx("T1", "retail")] }), targets: RETAIL,
      history: historyOf(line("T1", "update", "retail", [{ addon: "DBM", change: "reinstalled", from: "12.1.15", to: "12.1.15", folders: 2 }])) },
    { title: "Undo repairing DBM's files?", lead: "This puts DBM's files on Retail back as they were before the repair.", items: [], effects: [],
      confirm: "Undo the repair", details: [UNDOES, back("DBM-Core")] }],
    ["update, played since", {
      env: folderUndo({ reverted: { kind: "update" }, saved_variables: { restored: 2 },
        transactions: [tx("T1", "retail", { skips_marked: [skip("WeakAuras", "5.19.2")] })] }), targets: RETAIL,
      history: historyOf(line("T1", "update", "retail", [{ addon: "WeakAuras", change: "updated", from: "5.19.1", to: "5.19.2" }])) },
    { title: "Undo updating WeakAuras?", lead: "This takes WeakAuras on Retail from 5.19.2 back to 5.19.1.", items: [],
      effects: [["urgent", "Also puts WeakAuras' settings back as they were before the update: 2 files the game changed since (undo data keeps them)."],
        skipNote("WeakAuras 5.19.2", 1)],
      confirm: "Take WeakAuras back to 5.19.1",
      details: [UNDOES, ["normal", "Puts back 2 addon settings files the game changed since (undo data keeps the current ones)."],
        ["normal", "Updates then pass over WeakAuras 5.19.2."]] }],
    ["update, game running", {
      env: folderUndo({ reverted: { kind: "update" }, running: true, reload_required: "reload", saved_variables: { deferred: 2 },
        warnings: ["saved_variables_deferred"], transactions: [tx("T1", "retail", { skips_marked: [skip("WeakAuras", "5.19.2")] })] }),
      targets: [Object.assign({ running: true }, RETAIL[0])],
      history: historyOf(line("T1", "update", "retail", [{ addon: "WeakAuras", change: "updated", from: "5.19.1", to: "5.19.2" }])) },
    { title: "Undo updating WeakAuras?", lead: "This takes WeakAuras on Retail from 5.19.2 back to 5.19.1.", items: [],
      effects: [["normal", "Retail is running: then /reload in game."],
        ["normal", "Addon settings stay as they are, because the game is running. Quit it first to put them back too."], skipNote("WeakAuras 5.19.2", 1)],
      confirm: "Take WeakAuras back to 5.19.1",
      details: [["normal", "Retail is running: then /reload in game."], UNDOES,
        ["normal", "Leaves 2 addon settings files as they are, because the game is running."], ["normal", "Updates then pass over WeakAuras 5.19.2."]] }],
    ["install over the player's own folder (--force)", {
      env: folderUndo({ folders: { restored: ["Foo"] }, transactions: [tx("T1", "retail")] }), targets: RETAIL,
      history: historyOf(line("T1", "install", "retail", [{ addon: "Foo", change: "installed", to: "v1" }])) },
    { title: "Undo installing Foo?", lead: "This removes Foo v1 from Retail.", items: [],
      effects: [["normal", "Also puts back the folder Foo, which was there before the install."]], confirm: "Remove Foo", details: [UNDOES, back("Foo")] }],
    ["redo (undo of an undone install)", {
      env: folderUndo({ reverted: { tx: "T2", kind: "undo" }, folders: { restored: ["BugSack"] }, transactions: [tx("T2", "forever")] }), targets: FOREVER,
      history: historyOf(line("T2", "undo", "forever", [{ addon: "BugSack", change: "reverted", from: "v12.1.10" }], "T1"),
        line("T1", "install", "forever", [{ addon: "BugSack", change: "installed", to: "v12.1.10" }])) },
    { title: "Redo installing BugSack?", lead: "This puts BugSack v12.1.10 back on WoW: Forever.", items: [], effects: [], confirm: "Put back BugSack",
      details: [REDOES, back("BugSack")] }],
    ["redo of an undone update", {
      env: folderUndo({ reverted: { tx: "T2", kind: "undo" }, folders: { restored: ["DBM-Core"] },
        transactions: [tx("T2", "retail", { skips_cleared: [skip("DBM", "12.1.15")] })] }), targets: RETAIL,
      history: historyOf(line("T2", "undo", "retail", [{ addon: "DBM", change: "reverted", from: "12.1.15", to: "12.1.14", folders: 2 }], "T1"),
        line("T1", "update", "retail", [{ addon: "DBM", change: "updated", from: "12.1.14", to: "12.1.15", folders: 2 }])) },
    { title: "Redo updating DBM?", lead: "This takes DBM on Retail from 12.1.14 back to 12.1.15.", items: [],
      effects: [["normal", "Updates offer DBM 12.1.15 again."]], confirm: "Take DBM back to 12.1.15",
      details: [REDOES, back("DBM-Core"), ["normal", "Updates offer DBM 12.1.15 again."]] }],
    ["redo of an undone take-over", {
      env: folderUndo({ reverted: { tx: "T2", kind: "undo" }, transactions: [tx("T2", "forever")] }), targets: FOREVER,
      history: historyOf(line("T2", "undo", "forever", [{ addon: "DBM", change: "reverted", from: "12.1.15", moved: 0 }], "T1"),
        line("T1", "adopt", "forever", [{ addon: "DBM", change: "adopted", to: "12.1.15", folders: 3, moved: 0 }])) },
    { title: "Redo taking over DBM?", lead: "omaddons manages DBM on WoW: Forever again. Its folders stay as they are.", items: [], effects: [],
      confirm: "Take over DBM", details: [REDOES] }],
    ["redo of an undone pin", {
      env: folderUndo({ reverted: { tx: "T2", kind: "undo" }, transactions: [tx("T2", "forever")] }), targets: FOREVER,
      history: historyOf(line("T2", "undo", "forever", [{ addon: "BugGrabber", change: "reverted", from: "v12.1.3", to: "v12.1.3", moved: 0 }], "T1"),
        line("T1", "pin", "forever", [{ addon: "BugGrabber", change: "pinned", from: "v12.1.3", to: "v12.1.3", moved: 0 }])) },
    { title: "Redo pinning BugGrabber?", lead: "This pins BugGrabber on WoW: Forever at v12.1.3 again.", items: [], effects: [], confirm: "Pin BugGrabber",
      details: [REDOES] }],
    ["redo of an undone whole restore", {
      env: folderUndo({ reverted: { tx: "T2", kind: "undo" }, changed_since: 2, transactions: [tx("T2", "retail")] }), targets: RETAIL,
      history: historyOf(line("T2", "undo", "retail", [{ change: "reverted", moved: 0 }], "T1"),
        line("T1", "restore", "retail", [{ change: "settings_restored", moved: 0 }])) },
    { title: "Redo restoring the settings?", lead: "This puts every setting on Retail back as it was before the undo.", items: [],
      effects: [["urgent", "Also undoes every play session since the undo: 2 files the game changed (undo data keeps them)."]], confirm: "Redo the restore",
      details: [REDOES, ["urgent", "Also undoes every play session since the undo: 2 files the game changed (undo data keeps them)."]] }],
    ["redo whose original is past History's read", {
      env: folderUndo({ reverted: { tx: "T2", kind: "undo" }, folders: { restored: ["BugSack"] }, transactions: [tx("T2", "forever")] }), targets: FOREVER,
      history: historyOf(line("T2", "undo", "forever", [{ addon: "BugSack", change: "reverted", from: "v12.1.10" }], "T1")) },
    { title: "Redo the change on WoW: Forever?", lead: "This puts BugSack v12.1.10 back on WoW: Forever.", items: [], effects: [],
      confirm: "Put back BugSack", details: [REDOES, back("BugSack")] }],
    ["redo whose original is past History's read, no folder moved", {
      env: folderUndo({ reverted: { tx: "T2", kind: "undo" }, transactions: [tx("T2", "forever")] }), targets: FOREVER,
      history: historyOf(line("T2", "undo", "forever", [{ addon: "BugSack", change: "reverted", from: "v12.1.10", moved: 0 }], "T1")) },
    { title: "Redo the change on WoW: Forever?", lead: "This puts BugSack on WoW: Forever back as it was before the undo.", items: [], effects: [],
      confirm: "Redo the change", details: [REDOES] }],
    // The undo of a redo undoes the change again: T3 (the redo) reverts T2 (the undo),
    // which reverts the install T1. Its settings go back as they were before the redo.
    ["undo of a redone install", {
      env: folderUndo({ reverted: { tx: "T3", kind: "undo" }, removed: ["BugSack"], folders: { removed: ["BugSack"] },
        saved_variables: { restored: 1 }, transactions: [tx("T3", "forever")] }), targets: FOREVER,
      history: historyOf(line("T3", "undo", "forever", [{ addon: "BugSack", change: "reverted", to: "v12.1.10" }], "T2"),
        line("T2", "undo", "forever", [{ addon: "BugSack", change: "reverted", from: "v12.1.10" }], "T1"),
        line("T1", "install", "forever", [{ addon: "BugSack", change: "installed", to: "v12.1.10" }])) },
    { title: "Undo installing BugSack?", lead: "This removes BugSack v12.1.10 from WoW: Forever.", items: [],
      effects: [["urgent", "Also puts BugSack's settings back as they were before the redo: 1 file the game changed since (undo data keeps it)."]],
      confirm: "Remove BugSack",
      details: [gone("BugSack"), UNDOES, ["normal", "Puts back 1 addon settings file the game changed since (undo data keeps the current one)."]] }],
    // And its undo makes the install again: three undo lines.
    ["redo of a redone install undone again", {
      env: folderUndo({ reverted: { tx: "T4", kind: "undo" }, folders: { restored: ["BugSack"] }, transactions: [tx("T4", "forever")] }), targets: FOREVER,
      history: historyOf(line("T4", "undo", "forever", [{ addon: "BugSack", change: "reverted", from: "v12.1.10" }], "T3"),
        line("T3", "undo", "forever", [{ addon: "BugSack", change: "reverted", to: "v12.1.10" }], "T2"),
        line("T2", "undo", "forever", [{ addon: "BugSack", change: "reverted", from: "v12.1.10" }], "T1"),
        line("T1", "install", "forever", [{ addon: "BugSack", change: "installed", to: "v12.1.10" }])) },
    { title: "Redo installing BugSack?", lead: "This puts BugSack v12.1.10 back on WoW: Forever.", items: [], effects: [], confirm: "Put back BugSack",
      details: [REDOES, back("BugSack")] }],
    // The install past History's read: taken for the original, so the chain's two undo
    // lines make this an undo, of the change on its client.
    ["undo of a redo whose original is past History's read", {
      env: folderUndo({ reverted: { tx: "T3", kind: "undo" }, removed: ["BugSack"], folders: { removed: ["BugSack"] },
        transactions: [tx("T3", "forever")] }), targets: FOREVER,
      history: historyOf(line("T3", "undo", "forever", [{ addon: "BugSack", change: "reverted", to: "v12.1.10" }], "T2"),
        line("T2", "undo", "forever", [{ addon: "BugSack", change: "reverted", from: "v12.1.10" }], "T1")) },
    { title: "Undo the change on WoW: Forever?", lead: "This removes BugSack v12.1.10 from WoW: Forever.", items: [], effects: [],
      confirm: "Remove BugSack", details: [gone("BugSack"), UNDOES] }],
    ["undo of a redone whole restore", {
      env: folderUndo({ reverted: { tx: "T3", kind: "undo" }, changed_since: 2, transactions: [tx("T3", "retail")] }), targets: RETAIL,
      history: historyOf(line("T3", "undo", "retail", [{ change: "reverted", moved: 0 }], "T2"),
        line("T2", "undo", "retail", [{ change: "reverted", moved: 0 }], "T1"),
        line("T1", "restore", "retail", [{ change: "settings_restored", moved: 0 }])) },
    { title: "Undo restoring the settings?", lead: "This puts every setting on Retail back as it was before the redo.", items: [],
      effects: [["urgent", "Also undoes every play session since the redo: 2 files the game changed (undo data keeps them)."]], confirm: "Undo the restore",
      details: [UNDOES, ["urgent", "Also undoes every play session since the redo: 2 files the game changed (undo data keeps them)."]] }],
    ["History unreadable (fallback), install", {
      env: folderUndo({ removed: ["BugSack"], folders: { removed: ["BugSack"] } }), targets: FOREVER, history: null },
    { title: "Undo the install on WoW: Forever?", lead: "This puts WoW: Forever back as it was before the install.",
      items: [["", "Removes the folder BugSack.", ""]], effects: [], confirm: "Undo the install", details: [gone("BugSack"), UNDOES] }],
    ["History unreadable, update run on 2 clients", {
      env: folderUndo({ reverted: { kind: "update" }, folders: { restored: ["Bar", "Foo"] },
        transactions: [tx("T1", "era", { skips_marked: [skip("Foo", "v2")] }), tx("T2", "retail", { skips_marked: [skip("Foo", "v2")] })] }),
      targets: BOTH, history: historyOf() },
    { title: "Undo the update on Classic Era and Retail?", lead: "This puts Classic Era and Retail back as they were before the update.",
      items: [], effects: [skipNote("Foo v2", 1)], confirm: "Undo the update",
      details: [UNDOES, ["normal", "On Classic Era: its part of the change."], back("Bar"), back("Foo"), ["normal", "Updates then pass over Foo v2."],
        ["normal", "On Retail: its part of the change."], ["normal", "Updates then pass over Foo v2."]] }],
  ]

  test("the undo sheet, kind by kind", () => {
    table(BEFORE_AND_AFTER, (input) => read(sheetOf(input)))
    // Every undo is destructive (src/app/undo.rs) and keeps the undo glyph.
    for (const [name, input] of BEFORE_AND_AFTER) {
      const s = sheetOf(input)
      expect([name, s.destructive, s.glyph]).toEqual([name, true, 0xF054C])
    }
  })

  test("the same over the real binary's envelopes, with History and without", () => {
    const history = M.reduceHistory(fixture("history"))
    // An envelope as a binary before omad-8c50i.83 wrote it: `reverted` says neither
    // `original` nor `redo`.
    const olderBinary = (name) => {
      const env = JSON.parse(JSON.stringify(fixture(name)))
      delete env.data.reverted.original
      delete env.data.reverted.redo
      return env
    }
    table([
      ["history-undo-preview", ["history-undo-preview", history, BOTH], {
        title: "Undo updating 2 addons?", lead: "This takes Bar and Foo on Classic Era and Retail back to the versions they had before the update.",
        items: [["Classic Era", "Bar", "v2 → v1"], ["", "Foo", "v2 → v1"], ["Retail", "Bar", "v2 → v1"], ["", "Foo", "v2 → v1"]],
        effects: [skipNote("Bar v2 and Foo v2", 2)], confirm: "Take 2 addons back" }],
      ["history-undo-target-preview", ["history-undo-target-preview", history, BOTH], {
        title: "Undo updating 2 addons?", lead: "This takes Bar and Foo on Classic Era back to the versions they had before the update.",
        items: [["", "Bar", "v2 → v1"], ["", "Foo", "v2 → v1"]], effects: [skipNote("Bar v2 and Foo v2", 2)], confirm: "Take 2 addons back" }],
      ["history-undo-remove-preview", ["history-undo-remove-preview", history, BOTH], {
        title: "Undo removing Foo?", lead: "This puts Foo v2 back on Classic Era.", items: [], effects: [], confirm: "Put back Foo" }],
      // After omad-8c50i.57: no restart line.
      ["history-undo-restore-preview", ["history-undo-restore-preview", history, BOTH], {
        title: "Undo restoring the settings?", lead: "This puts every setting on Retail back as it was before the restore.", items: [],
        effects: fixture("history-undo-restore-preview").data.changed_since > 0
          ? [["urgent", "Also undoes every play session since the restore: " + fixture("history-undo-restore-preview").data.changed_since
            + " files the game changed (undo data keeps them)."]] : [],
        confirm: "Undo the restore" }],
      ["skip-undo-preview", ["skip-undo-preview", M.reduceHistory(fixture("skip-history")), RETAIL], {
        title: "Undo updating Foo?", lead: "This takes Foo on Retail from v2 back to v1.", items: [], effects: [skipNote("Foo v2", 1)],
        confirm: "Take Foo back to v1" }],
      // A fresh home's install, and History read right after it (undo_sheet_fixtures).
      ["undo-install-preview", ["undo-install-preview", M.reduceHistory(fixture("undo-install-history")), RETAIL], {
        title: "Undo installing Foo?", lead: "This removes Foo v1 from Retail.", items: [], effects: [], confirm: "Remove Foo" }],
      ["undo-install-preview without History", ["undo-install-preview", null, RETAIL], {
        title: "Undo the install on Retail?", lead: "This puts Retail back as it was before the install.",
        items: [["", "Removes the folder Foo.", ""]], effects: [], confirm: "Undo the install" }],
      // That install undone, then redone: the redo's undo removes Foo again.
      ["undo-redo-preview", ["undo-redo-preview", M.reduceHistory(fixture("redo-chain-history")), RETAIL], {
        title: "Undo installing Foo?", lead: "This removes Foo v1 from Retail.", items: [], effects: [], confirm: "Remove Foo" }],
      // Without History the binary says it is no redo, and which change it undoes again
      // (omad-8c50i.83): the install.
      ["undo-redo-preview without History", ["undo-redo-preview", null, RETAIL], {
        title: "Undo the install on Retail?", lead: "This puts Retail back as it was before the redo.",
        items: [["", "Removes the folder Foo.", ""]], effects: [], confirm: "Undo the install" }],
      // An older binary's preview says only that it reverts an undo: taken for a redo.
      ["undo-redo-preview from an older binary, without History", [olderBinary("undo-redo-preview"), null, RETAIL], {
        title: "Redo the change on Retail?", lead: "This puts Retail back as it was before the undo.",
        items: [["", "Removes the folder Foo.", ""]], effects: [], confirm: "Redo the change" }],
      // The redo's own preview, without History: a redo, word for word as from an older
      // binary.
      ...[["history-redo-preview without History", "history-redo-preview"],
        ["history-redo-preview from an older binary, without History", olderBinary("history-redo-preview")]].map(([name, env]) =>
        [name, [env, null, BOTH], {
          title: "Redo the change on Retail and Classic Era?", lead: "This puts Retail and Classic Era back as they were before the undo.",
          items: [["", "Puts back the folder Bar as it was.", ""], ["", "Puts back the folder Foo as it was.", ""]],
          effects: [["normal", "Updates offer Bar v2 and Foo v2 again."]], confirm: "Redo the change" }]),
      ["plan-undo", ["plan-undo", M.reduceHistory(fixture("plan-history")), BOTH], {
        title: "Undo updating 2 addons?", lead: "This takes Bar and Foo on Classic Era and Retail back to the versions they had before the update.",
        items: [["Classic Era", "Bar", "v2 → v1"], ["", "Foo", "v2 → v1"], ["Retail", "Bar", "v2 → v1"]],
        effects: [skipNote("Bar v2 and Foo v2", 2)], confirm: "Take 2 addons back" }],
      // Each folder either client gets back, once (omad-8c50i.82).
      ["history-undo-preview without History", ["history-undo-preview", null, BOTH], {
        title: "Undo the update on Classic Era and Retail?", lead: "This puts Classic Era and Retail back as they were before the update.",
        items: [["", "Puts back the folder Bar as it was.", ""], ["", "Puts back the folder Foo as it was.", ""]],
        effects: [skipNote("Bar v2 and Foo v2", 2)], confirm: "Undo the update" }],
      ["history-undo-remove-preview without History", ["history-undo-remove-preview", M.reduceHistory(fixture("history-empty")), BOTH], {
        title: "Undo the removal on Classic Era?", lead: "This puts Classic Era back as it was before the removal.",
        items: [["", "Puts back the folder Foo as it was.", ""]], effects: [], confirm: "Undo the removal" }],
    ], ([name, history, targets]) => {
      const s = read(sheetOf({ env: typeof name === "string" ? fixture(name) : name, history, targets }))
      delete s.details
      return s
    })
  })

  test("undoEffect, every change, undone and redone", () => {
    const of = (effect, f) => Object.assign({ effect, version: "", now: "", then: "", versions: [] }, f || {})
    const item = (change, extra) => Object.assign({ addon: "Foo", change, folders: 1, moved: 1, from: "v1", to: "v2", skipsMarked: ["v3"], skipsCleared: ["v4"] }, extra || {})
    table([
      ["installed", item("installed", { from: null }), [of("remove", { version: "v2" }), of("put_back", { version: "v2" })]],
      ["installed_no_folder", item("installed", { from: null, moved: 0 }), [of("as_was"), of("as_was")]],
      ["removed", item("removed", { to: null }), [of("put_back", { version: "v1" }), of("remove", { version: "v1" })]],
      ["removed_no_folder", item("removed", { to: null, moved: 0 }), [of("as_was"), of("as_was")]],
      ["updated", item("updated"), [of("back", { now: "v2", then: "v1" }), of("back", { now: "v1", then: "v2" })]],
      ["updated_same_version", item("updated", { to: "v1" }), [of("as_was"), of("as_was")]],
      ["adopted", item("adopted"), [of("unmanage"), of("manage")]],
      ["pinned", item("pinned"), [of("unpin"), of("pin", { version: "v2" })]],
      ["unpinned", item("unpinned"), [of("pin", { version: "v2" }), of("unpin")]],
      ["unpinned_no_to", item("unpinned", { to: null }), [of("pin", { version: "v1" }), of("unpin")]],
      ["skip_marked", item("skip_marked"), [of("unskip", { versions: ["v3"] }), of("skip", { versions: ["v3"] })]],
      ["skip_cleared", item("skip_cleared"), [of("skip", { versions: ["v4"] }), of("unskip", { versions: ["v4"] })]],
      ["reinstalled", item("reinstalled"), [of("files"), of("as_was")]],
      ["settings_restored", item("settings_restored"), [of("settings"), of("settings")]],
      ["edited", item("edited"), [of("as_was"), of("as_was")]],
      ["skip_changed", item("skip_changed"), [of("as_was"), of("as_was")]],
      ["nothing", null, [of("as_was"), of("as_was")]],
    ], (it) => [M.undoEffect(it, false), M.undoEffect(it, true)])
  })

  test("undoDirection, from an undo's own versions, only where it moved a folder", () => {
    const of = (effect, f) => Object.assign({ effect, version: "", now: "", then: "", versions: [] }, f || {})
    // `moved`: the folders its ops added, replaced or removed (its `folders` is 1 either way).
    const undone = (from, to, moved) => ({ addon: "Foo", change: "reverted", from, to, folders: 1, moved })
    table([
      ["a_version_then_none", undone("v1", null, 1), of("remove", { version: "v1" })],
      ["a_version_then_none_no_folder", undone("v1", null, 0), of("as_was")],
      ["none_then_a_version", undone(null, "v1", 1), of("put_back", { version: "v1" })],
      ["none_then_a_version_no_folder", undone(null, "v1", 0), of("as_was")],
      ["two_versions", undone("v2", "v1", 1), of("back", { now: "v2", then: "v1" })],
      ["two_versions_no_folder", undone("v2", "v1", 0), of("as_was")],
      ["equal_versions", undone("v1", "v1", 1), of("as_was")],
      ["equal_versions_no_folder", undone("v1", "v1", 0), of("as_was")],
    ], (it) => M.undoDirection(it))
  })

  // The ops tests/history_items.rs pins: an item's `folders` counts a record op's folder
  // too, so whether a folder moved is its ops' kinds.
  test("reduceHistory counts the folders each item's ops moved, never a record op's", () => {
    const op = (kind, folder, addon) => ({ op: kind, folder, addon })
    const raw = (ops, items) => envOf({ truncated: false, skipped: null, entries: [{ tx: "T1", run: "R1", kind: "undo", at: AT, target: { id: "retail", key: "k" },
      actor: "human", reason: null, argv: [], ops, result: "committed", plan: null,
      items: items.map(([addon, change]) => ({ addon, change, folders: 1, from_version: null, to_version: null, skips_marked: [], skips_cleared: [] })) }] },
    [], { command: "history" })
    const moved = (env) => M.reduceHistory(env).entries[0].items.map((i) => [i.addon, i.folders, i.moved])
    table([
      ["a_take_overs_undo", [[op("record", "Baz", "Baz")], [["Baz", "reverted"]]], [["Baz", 1, 0]]],
      ["an_update_with_a_library_undone", [[op("replace", "DBM", "DBM"), op("remove", "LibDBIcon-1.0", "LibDBIcon")],
        [["DBM", "reverted"], ["LibDBIcon", "reverted"]]], [["DBM", 1, 1], ["LibDBIcon", 1, 1]]],
      ["a_removals_undo", [[op("add", "Bar", "Bar")], [["Bar", "reverted"]]], [["Bar", 1, 1]]],
      ["names_without_case", [[op("add", "Bar", "bar"), op("add", "Bar_Options", "BAR")], [["Bar", "installed"]]], [["Bar", 1, 2]]],
      ["a_take_over_by_install", [[op("replace", "Bar", "Bar"), op("record", "Bar", "Bar (old)")], [["Bar", "installed"], ["Bar (old)", "removed"]]],
        [["Bar", 1, 1], ["Bar (old)", 1, 0]]],
      ["a_whole_restore", [[op("wtf", "WTF", "")], [[null, "settings_restored"]]], [[null, 1, 0]]],
      ["no_ops", [null, [["Foo", "installed"]]], [["Foo", 1, 0]]],
    ], ([ops, items]) => moved(raw(ops, items)))
    // The real binary's lines: its install of Foo added its folder.
    expect(M.reduceHistory(fixture("undo-install-history")).entries.find((e) => e.kind === "install").items
      .map((i) => [i.addon, i.change, i.moved])).toEqual([["Foo", "installed", 1]])
  })

  test("undoWhat and undoBefore, every kind", () => {
    const items = (change, ...addons) => addons.map((addon) => ({ addon, change }))
    table([
      ["install_one", ["install", items("installed", "BugSack")], "installing BugSack"],
      ["install_several", ["install", items("installed", "BugSack", "BugGrabber")], "installing 2 addons"],
      ["update_one", ["update", items("updated", "DBM")], "updating DBM"],
      ["update_several", ["update", items("updated", "Bar", "Foo", "Bar")], "updating 2 addons"],
      ["reinstall_one", ["update", items("reinstalled", "DBM")], "repairing DBM's files"],
      ["reinstall_several", ["update", items("reinstalled", "DBM", "Bar")], "repairing the files of 2 addons"],
      ["remove_one", ["remove", items("removed", "Foo")], "removing Foo"],
      ["remove_several", ["remove", items("removed", "Foo", "Bar")], "removing 2 addons"],
      ["adopt_one", ["adopt", items("adopted", "DBM")], "taking over DBM"],
      ["adopt_several", ["adopt", items("adopted", "DBM", "Foo")], "taking over 2 addons"],
      ["pin_one", ["pin", items("pinned", "BugGrabber")], "pinning BugGrabber"],
      ["pin_several", ["pin", items("pinned", "BugGrabber", "Foo")], "pinning 2 addons"],
      ["unpin_one", ["pin", items("unpinned", "BugGrabber")], "unpinning BugGrabber"],
      ["unpin_several", ["pin", items("unpinned", "BugGrabber", "Foo")], "unpinning 2 addons"],
      ["skip_one", ["skip", items("skip_marked", "DBM")], "skipping a release of DBM"],
      ["skip_several", ["skip", items("skip_marked", "DBM", "Foo")], "skipping releases of 2 addons"],
      ["unskip_one", ["skip", items("skip_cleared", "DBM")], "offering a release of DBM again"],
      ["unskip_several", ["skip", items("skip_cleared", "DBM", "Foo")], "offering releases of 2 addons again"],
      ["skip_both_ways", ["skip", items("skip_marked", "DBM").concat(items("skip_cleared", "Foo"))], "changing the skipped releases"],
      ["skip_neither", ["skip", items("skip_changed", "DBM")], "changing the skipped releases"],
      ["sync", ["sync", items("installed", "Foo")], "matching your addon list"],
      ["restore_one", ["restore", items("settings_restored", "WeakAuras")], "restoring WeakAuras' settings"],
      ["restore_several", ["restore", items("settings_restored", "WeakAuras", "DBM")], "restoring the settings of 2 addons"],
      ["restore_whole", ["restore", [{ addon: null, change: "settings_restored" }]], "restoring the settings"],
      ["repair", ["repair", []], "the repair"],
      ["no_addon", ["update", []], "the update"],
      ["unknown_kind", ["config", items("edited", "Foo")], "the change"],
    ], ([kind, list]) => M.undoWhat(kind, list))
    table([
      ["update", ["update", items("updated", "DBM"), false], "before the update"],
      ["install", ["install", items("installed", "DBM"), false], "before the install"],
      ["sync", ["sync", [], false], "before you matched your addon list"],
      ["repair", ["repair", [], false], "before the repair"],
      ["reinstall_only_update", ["update", items("reinstalled", "DBM", "Foo"), false], "before the repair"],
      ["partly_reinstalled", ["update", items("reinstalled", "DBM").concat(items("updated", "Foo")), false], "before the update"],
      ["redo", ["update", items("updated", "DBM"), true], "before the undo"],
      ["undo_of_a_redo", ["undo", items("reverted", "DBM"), false], "before the redo"],
      ["unknown", ["config", [], false], "before the change"],
    ], ([kind, list, redo]) => M.undoBefore(kind, list, redo))
  })

  test("undoOrigin follows a chain of undos to the change, and says which way it goes", () => {
    const install = line("T1", "install", "forever", [])
    const undo = line("T2", "undo", "forever", [], "T1")
    const redo = line("T3", "undo", "forever", [], "T2")
    const again = line("T4", "undo", "forever", [], "T3")
    // Two undos naming each other never come from the CLI; the walk stops all the same.
    const loopA = line("A", "undo", "forever", [], "B")
    const loopB = line("B", "undo", "forever", [], "A")
    const full = historyOf(again, redo, undo, install)
    const of = ([history, at]) => { const o = M.undoOrigin(history, at); return [o.original ? o.original.tx : null, o.redo] }
    table([
      ["no_undo", [full, install], ["T1", false]],
      ["an_undo", [full, undo], ["T1", true]],
      ["the_undo_of_a_redo", [full, redo], ["T1", false]],
      ["three_undos", [full, again], ["T1", true]],
      ["an_undo_whose_change_is_unread", [historyOf(undo), undo], [null, true]],
      ["a_redo_whose_change_is_unread", [historyOf(redo, undo), redo], [null, false]],
      ["no_line", [full, null], [null, false]],
      ["a_loop", [historyOf(loopA, loopB), loopA], [null, M.UNDO_CHAIN_MAX % 2 === 1]],
    ], of)
  })

  test("undoNeedsHistory: only a folder undo whose reverted line History lacks", () => {
    const install = line("T1", "install", "forever", [{ addon: "BugSack", change: "installed", to: "v12.1.10" }])
    const undoLine = line("T2", "undo", "forever", [{ addon: "BugSack", change: "reverted", from: "v12.1.10" }], "T1")
    const redo = folderUndo({ reverted: { tx: "T2", kind: "undo" }, transactions: [tx("T2", "forever")] })
    const noId = folderUndo({ reverted: { tx: null }, transactions: [tx(null, "forever")] })
    table([
      ["no_history", [folderUndo({}), null], true],
      ["history_without_it", [folderUndo({}), historyOf(line("T9", "install", "forever", []))], true],
      ["history_with_it", [folderUndo({}), historyOf(install)], false],
      ["history_with_one_of_two", [folderUndo({ transactions: [tx("T1", "era"), tx("T3", "retail")] }), historyOf(install)], true],
      ["a_failed_read", [folderUndo({}), M.reduceHistory(fixture("failure"))], true],
      ["a_repair", [fixture("repair-undo-preview"), null], false],
      ["no_transaction_id", [noId, null], false],
      ["a_redo_whose_original_is_missing", [redo, historyOf(undoLine)], false],
      ["a_failed_preview", [{ ...folderUndo({}), ok: false, error: { code: "io", message: "m" } }, null], false],
    ], ([env, history]) => M.undoNeedsHistory(env, history))
    // Why the sheet reads its fallback, as the shell's log says it.
    table([
      ["read", [folderUndo({}), historyOf(install)], ""],
      ["never_read", [folderUndo({}), null], "read_failed"],
      ["failed", [folderUndo({}), M.reduceHistory(fixture("failure"))], "read_failed"],
      ["older", [folderUndo({}), historyOf(undoLine)], "beyond_history"],
      ["no_id", [noId, null], "no_transaction_id"],
      ["a_repair", [fixture("repair-undo-preview"), null], ""],
    ], ([env, history]) => M.undoFallbackWhy(env, history))
  })

  test("the folder line is under Details on an undo's sheet and on a removal's", () => {
    const env = folderUndo({ removed: ["Foo", "Foo_Options"], folders: { removed: ["Foo", "Foo_Options"] } })
    const history = historyOf(line("T1", "install", "forever", [{ addon: "Foo", change: "installed", to: "v1", folders: 2 }]))
    const undo = sheetOf({ env, history, targets: FOREVER })
    expect(undo.effects.filter((e) => e.kind === "folders_removed")).toEqual([])
    expect(undo.details.filter((e) => e.kind === "folders_removed").map((e) => [e.severity, e.text])).toEqual([gone("Foo"), gone("Foo_Options")])
    const redo = sheetOf({ env: folderUndo({ reverted: { tx: "T2", kind: "undo" }, removed: ["Foo"], transactions: [tx("T2", "forever")] }),
      history: historyOf(line("T2", "undo", "forever", [{ addon: "Foo", change: "reverted", to: "v1" }], "T1")), targets: FOREVER })
    expect(redo.details.filter((e) => e.kind === "folders_removed").map((e) => e.text))
      .toEqual(["Removes the folder Foo. Undo, in History, puts it back."])
    const removal = M.previewDecision({ mode: "confirm", shown: [], path: "remove" }, fixture("plan-remove")).sheet
    expect([removal.effects, removal.details.map((e) => [e.severity, e.text])]).toEqual([[], [["urgent", "Removes the folder Bar. Undo brings it back."]]])
  })

  test("Details: each client's folders and settings under its own name, a failed one's with none (omad-8c50i.82)", () => {
    const history = historyOf(line("T1", "update", "era", [{ addon: "Bar", change: "updated", from: "v1", to: "v2" }]),
      line("T2", "update", "retail", [{ addon: "Foo", change: "updated", from: "v1", to: "v2" }]))
    const details = (env) => sheetOf({ env, history, targets: BOTH }).details.map((e) => e.text)
    const of = (transactions, f) => folderUndo(Object.assign({ reverted: { kind: "update" }, transactions }, f || {}))
    const headings = ["On Classic Era: its part of the change.", "On Retail: its part of the change."]
    table([
      ["each_its_own", of([tx("T1", "era", ownFacts({ restored: 1 }, { restored: ["Bar"] })),
        tx("T2", "retail", ownFacts({ deferred: 2 }, { restored: ["Foo"] }))]),
        [UNDOES[1], headings[0], "Puts back the folder Bar as it was.",
          "Puts back 1 addon settings file the game changed since (undo data keeps the current one).",
          headings[1], "Puts back the folder Foo as it was.", "Leaves 2 addon settings files as they are, because the game is running."]],
      // The failed client keeps its heading; the result says why.
      ["one_failed", of([tx("T1", "era", ownFacts({}, { restored: ["Bar"] })), tx("T2", "retail", Object.assign(ownFacts({}), { status: "failed" }))]),
        [UNDOES[1], headings[0], "Puts back the folder Bar as it was.", headings[1]]],
      // An older binary's: the first's facts under its heading, and a client with nothing
      // to say left out.
      ["older", of([tx("T1", "era"), tx("T2", "retail", { status: "failed" })], { folders: { restored: ["Bar"] }, saved_variables: { restored: 1 } }),
        [UNDOES[1], headings[0], "Puts back the folder Bar as it was.",
          "Puts back 1 addon settings file the game changed since (undo data keeps the current one)."]],
      // One client: no heading, as before.
      ["one_client", of([tx("T1", "era", ownFacts({}, { restored: ["Bar"] }))]), [UNDOES[1], "Puts back the folder Bar as it was."]],
    ], details)
  })

  test("the settings, skip and running lines", () => {
    const update = (f) => folderUndo(Object.assign({ reverted: { kind: "update" }, transactions: [tx("T1", "retail")] }, f))
    const one = historyOf(line("T1", "update", "retail", [{ addon: "WeakAuras", change: "updated", from: "5.19.1", to: "5.19.2" }]))
    const two = historyOf(line("T1", "update", "retail", [{ addon: "WeakAuras", change: "updated", from: "5.19.1", to: "5.19.2" },
      { addon: "DBM", change: "updated", from: "12.1.14", to: "12.1.15" }]))
    const twoClients = historyOf(line("T1", "update", "era", [{ addon: "WeakAuras", change: "updated", from: "5.19.1", to: "5.19.2" }]),
      line("T2", "update", "retail", [{ addon: "WeakAuras", change: "updated", from: "5.19.1", to: "5.19.2" }]))
    const effects = ([env, history, targets]) => sheetOf({ env, history, targets: targets || RETAIL }).effects.map((e) => [e.severity, e.text])
    table([
      ["no_settings", [update({}), one], []],
      ["one_file", [update({ saved_variables: { restored: 1 } }), one],
        [["urgent", "Also puts WeakAuras' settings back as they were before the update: 1 file the game changed since (undo data keeps it)."]]],
      ["two_files", [update({ saved_variables: { restored: 2 } }), one],
        [["urgent", "Also puts WeakAuras' settings back as they were before the update: 2 files the game changed since (undo data keeps them)."]]],
      ["two_addons", [update({ saved_variables: { restored: 2 } }), two],
        [["urgent", "Also puts these addons' settings back as they were before the update: 2 files the game changed since (undo data keeps them)."]]],
      ["two_transactions", [update({ saved_variables: { restored: 2 }, transactions: [tx("T1", "era"), tx("T2", "retail")] }), twoClients, BOTH],
        [["urgent", "Also puts these addons' settings back as they were before the update, where the game changed them since (undo data keeps them)."]]],
      // Each transaction's own counts, summed over its clients (omad-8c50i.82), where
      // `data.saved_variables` holds the first's.
      ["two_transactions_each_counted", [update({ saved_variables: { restored: 1 },
        transactions: [tx("T1", "era", ownFacts({ restored: 1 })), tx("T2", "retail", ownFacts({ restored: 2 }))] }), twoClients, BOTH],
        [["urgent", "Also puts WeakAuras' settings back as they were before the update: 3 files the game changed since (undo data keeps them)."]]],
      ["deferred_on_the_second_client", [update({ transactions: [tx("T1", "era", ownFacts({})), tx("T2", "retail", ownFacts({ deferred: 1 }))] }),
        twoClients, BOTH], [["normal", "Addon settings stay as they are, because the game is running. Quit it first to put them back too."]]],
      ["deferred_with_the_warning", [update({ saved_variables: { deferred: 2 }, warnings: ["saved_variables_deferred"] }), one],
        [["normal", "Addon settings stay as they are, because the game is running. Quit it first to put them back too."]]],
      ["deferred_without_it", [update({ saved_variables: { deferred: 1 } }), one],
        [["normal", "Addon settings stay as they are, because the game is running. Quit it first to put them back too."]]],
      ["out_of_scope", [update({ warnings: ["saved_variables_out_of_scope"] }), one],
        [["normal", "Settings in a synced folder omaddons doesn't touch stay as they are."]]],
      ["four_releases", [update({ transactions: [tx("T1", "retail", { skips_marked: [skip("WeakAuras", "5.19.2"), skip("DBM", "12.1.15"),
        skip("Bar", "v2"), skip("Foo", "v2")] })] }), two], [skipNote("4 releases", 4)]],
      ["cleared_on_a_skip_undo", [update({ reverted: { kind: "skip" }, transactions: [tx("T1", "retail", { skips_cleared: [skip("DBM", "12.1.15")] })] }),
        historyOf(line("T1", "skip", "retail", [{ addon: "DBM", change: "skip_marked", moved: 0, skipsMarked: ["12.1.15"] }]))], []],
    ], effects)
  })

  test("Details holds every effect the CLI names", () => {
    const history = M.reduceHistory(fixture("history"))
    const envelopes = BEFORE_AND_AFTER.map(([name, input]) => [name, input])
      .concat(BEFORE_AND_AFTER.map(([name, input]) => [name + " without History", Object.assign({}, input, { history: null })]))
      .concat(["history-undo-preview", "history-undo-target-preview", "history-undo-remove-preview", "history-undo-restore-preview", "undo-preview",
        "restore-undo-preview", "plan-undo", "repair-undo-preview", "skip-undo-preview", "undo-install-preview", "undo-redo-preview"].flatMap((name) => [
        [name, { env: fixture(name), history: REAL_HISTORY[name] ? M.reduceHistory(fixture(REAL_HISTORY[name])) : history, targets: BOTH }],
        [name + " without History", { env: fixture(name), history: null, targets: BOTH }]]))
    // The words each reason kind's lines start with in Details: a kind with none fails.
    const REASON_WORDS = { folders_removed: /^Removes the folder /, while_running: / running|^The game is running/,
      destructive: /^(Undoes|Makes) the change/ }
    for (const [name, input] of envelopes) {
      const data = input.env.data
      const texts = sheetOf(input).details.map((d) => d.text)
      const missing = []
      for (const reason of data.approval.reasons) {
        if (!REASON_WORDS[reason] || !texts.some((t) => REASON_WORDS[reason].test(t))) missing.push("reason " + reason)
      }
      // Each transaction's own folders and settings counts (omad-8c50i.82); an envelope
      // without them (the synthetic ones, as an older binary's) has the first's alone.
      const txs = data.transactions || []
      const facts = txs.length && txs.every((t) => t.folders && t.saved_variables)
        ? txs.map((t, at) => ({ at, folders: t.folders, sv: t.saved_variables }))
        : [{ at: 0, folders: data.folders || { restored: [] }, sv: data.saved_variables || {} }]
      // Each folder removed once, and each restored once per transaction that restores it.
      const lines = {}
      for (const folder of data.approval.scope.folders_removed || []) lines[folder] = (lines[folder] || 0) + 1
      for (const f of facts) for (const folder of f.folders.restored) lines[folder] = (lines[folder] || 0) + 1
      for (const [folder, n] of Object.entries(lines)) {
        const naming = texts.filter((t) => t.includes("folder " + folder + "."  ) || t.includes("folder " + folder + " "))
        if (naming.length !== n) missing.push("folder " + folder + " in " + naming.length + " lines, not " + n)
      }
      for (const { at, sv } of facts) {
        if (sv.restored > 0 && !texts.some((l) => l.startsWith("Puts back " + sv.restored + " addon settings"))) missing.push("saved_variables.restored of " + at)
        if (sv.deferred > 0 && !texts.some((l) => l.startsWith("Leaves " + sv.deferred + " addon settings"))) missing.push("saved_variables.deferred of " + at)
      }
      for (const t of data.transactions || []) {
        for (const n of t.skips_marked || []) if (!texts.includes("Updates then pass over " + n.addon + " " + n.version + ".")) missing.push("skips_marked " + n.addon)
        for (const n of t.skips_cleared || []) if (!texts.includes("Updates offer " + n.addon + " " + n.version + " again.")) missing.push("skips_cleared " + n.addon)
      }
      expect([name, missing]).toEqual([name, []])
    }
  })

  // Every line an undo sheet shows: title, lead, each header, item, effect and Details
  // line, and its button.
  const undoSheetLines = (s) => [s.title, s.lead].concat(s.items.flatMap((i) => [i.header, i.text]), s.effects.map((e) => e.text),
    s.details.map((e) => e.text), [s.confirmLabel]).filter((l) => l)

  test("the tense guard: every line says what the click will do", () => {
    const history = M.reduceHistory(fixture("history"))
    const sheets = BEFORE_AND_AFTER.map(([name, input]) => [name, sheetOf(input)])
      .concat(BEFORE_AND_AFTER.map(([name, input]) => [name + " without History", sheetOf(Object.assign({}, input, { history: null }))]))
      .concat(["history-undo-preview", "history-undo-target-preview", "history-undo-remove-preview", "history-undo-restore-preview",
        "undo-preview", "restore-undo-preview", "plan-undo", "repair-undo-preview", "skip-undo-preview", "undo-install-preview",
        "undo-redo-preview"].flatMap((name) => [
        [name, sheetOf({ env: fixture(name), history: REAL_HISTORY[name] ? M.reduceHistory(fixture(REAL_HISTORY[name])) : history, targets: BOTH })],
        [name + " without History", sheetOf({ env: fixture(name), history: null, targets: BOTH })]]))
    for (const [name, s] of sheets) {
      const broken = []
      for (const l of undoSheetLines(s)) {
        if (s.items.some((i) => i.text === l) && /\b(removed|restored|reverted)\.?$/i.test(l)) broken.push(["a bare past participle", l])
        if (/back as it was$/.test(l)) broken.push(["a bare past participle", l])
        if (/Undo brings it back/.test(l)) broken.push(["Undo as the remedy on an undo's sheet", l])
      }
      // A lead that removes an addon has no line that puts it back, and the other way. Its
      // settings may go back ("puts BugSack's settings back"): the addon stays removed.
      const removes = (s.lead.match(/^This removes (.+?)(?: v[\d.]+)? from /) || [])[1]
      const putsBack = (s.lead.match(/^This puts (.+?)(?: v[\d.]+)? back on /) || [])[1]
      for (const l of undoSheetLines(s)) {
        if (removes && new RegExp("puts " + removes + "\\b(?!'s settings).* back|Put back " + removes).test(l)) broken.push(["contradicts the lead", l])
        if (putsBack && new RegExp("^(This )?removes " + putsBack + "\\b|^Remove " + putsBack, "i").test(l)) broken.push(["contradicts the lead", l])
      }
      expect([name, broken]).toEqual([name, []])
    }
  })

  test("dialogText: title, banner, lead, headers, items, effects, then Details", () => {
    const [, input] = BEFORE_AND_AFTER.find(([name]) => name === "update with a new dependency (mixed)")
    const sheet = Object.assign({}, sheetOf(input), { stale: "Changed since you looked." })
    expect(M.dialogText(sheet).split("\n")).toEqual([
      "Undo updating 2 addons?", "Changed since you looked.", "This puts LibDBIcon and DBM on Retail back as they were before the update:",
      "Removes", "LibDBIcon 1.0", "Takes back", "DBM 12.1.15 → 12.1.14", skipNote("DBM 12.1.15", 1)[1],
      "Details:", gone("LibDBIcon-1.0")[1], UNDOES[1], back("DBM-Core")[1], "Updates then pass over DBM 12.1.15."])
    // A sheet with no lead and no Details reads as before.
    expect(M.dialogText({ title: "T", stale: "", lead: "", items: [], effects: [], details: [] })).toBe("T")
  })

  test("the d key shows a plan sheet's Details", () => {
    const rows = M.KEYMAP.filter((r) => r.context === "sheet" && r.keys.includes("d"))
    expect(rows.map((r) => [r.action, r.label, r.hint, !!r.confirms])).toEqual([["details", "show or hide every change a plan sheet's change makes", "d", false]])
    expect(M.panelKey("d", "sheet")).toEqual({ action: "details", step: 0 })
  })

  test("a redo's result line", () => {
    const result = (transactions) => ({ ok: true, schema_version: "1.1", tool_version: "0.1.0", command: "undo", exit_code: 0, partial: false,
      data: { dry_run: false, kind: "folders", reverted: { tx: "T2", kind: "undo", targets: [] }, transactions }, warnings: [], commands: [] })
    table([
      ["redid", result([{ target: { id: "retail" }, reverted: "T2", status: "undone", error: null }]), "Redid the change on Retail"],
      ["partly", result([{ target: { id: "retail" }, reverted: "T2", status: "undone", error: null },
        { target: { id: "era" }, reverted: "T3", status: "failed", error: { code: "locked", message: "m", details: {} } }]),
        "Redid the change on Retail; not on Classic Era: omaddons is busy"],
    ], (env) => M.resultLine(env, null, BOTH))
    // With History: the undo of a redo (T3, reverting the undo T2 of the install T1)
    // undoes the install again.
    const undid = result([{ target: { id: "retail" }, reverted: "T3", status: "undone", error: null }])
    const install = line("T1", "install", "retail", [{ addon: "Foo", change: "installed", to: "v1" }])
    const undo = line("T2", "undo", "retail", [{ addon: "Foo", change: "reverted", from: "v1" }], "T1")
    const redo = line("T3", "undo", "retail", [{ addon: "Foo", change: "reverted", to: "v1" }], "T2")
    table([
      ["a_redo", [result([{ target: { id: "retail" }, reverted: "T2", status: "undone", error: null }]), historyOf(undo, install)],
        "Redid the change on Retail"],
      ["the_undo_of_a_redo", [undid, historyOf(redo, undo, install)], "Undid the install on Retail"],
      ["its_install_unread", [undid, historyOf(redo, undo)], "Undid the change on Retail"],
      ["no_history", [undid, null], "Redid the change on Retail"],
      ["history_without_it", [undid, historyOf(install)], "Redid the change on Retail"],
      // The binary's own: Foo installed, undone, redone, and the redo's undo applied
      // through its plan, read as the Service reads an apply.
      ["the_real_chain", [M.applyResult(fixture("undo-redo-applied")), M.reduceHistory(fixture("redo-chain-history"))], "Undid the install on Retail"],
      // Without History the binary says it (omad-8c50i.83): the install undone again.
      ["the_real_chain_unread", [M.applyResult(fixture("undo-redo-applied")), null], "Undid the install on Retail"],
    ], ([env, history]) => M.resultLine(env, null, BOTH, null, history))
    // The envelopes above name no `redo`, as a binary before omad-8c50i.83 wrote them; the
    // binary's own word wins over History's, which may hold only part of the chain.
    const said = (redo, kind) => {
      const env = result([{ target: { id: "retail" }, reverted: "T3", status: "undone", error: null }])
      env.data.reverted = Object.assign({}, env.data.reverted, { redo, original: { tx: "T1", kind } })
      return env
    }
    table([
      ["the_binary_says_undo_again", [said(false, "install"), null], "Undid the install on Retail"],
      ["the_binary_says_redo", [said(true, "install"), null], "Redid the change on Retail"],
      ["the_binary_over_history_without_its_install", [said(false, "install"), historyOf(redo, undo)], "Undid the install on Retail"],
    ], ([env, history]) => M.resultLine(env, null, BOTH, null, history))
  })
})

describe("resultUndo", () => {
  const undoArgv = ["omaddons", "undo", "--run", "01RUN"]
  const repairChange = (extra) => Object.assign({ unknown: false, kind: "repair", label: "Undo repair",
    undo: { command: undoArgv.join(" "), argv: undoArgv, runnable: true } }, extra || {})
  const updateResult = { ok: true, commands: [{ action: "undo_run", command: "omaddons undo --run 01U", argv: ["omaddons", "undo", "--run", "01U"], runnable: true }] }
  test("the table", () => {
    table([
      ["a_repair_status_seen", [{ repair: true, statusSeen: true }, repairChange()], { action: "undo_run", command: undoArgv.join(" "), argv: undoArgv, runnable: true }],
      ["status_not_seen_yet", [{ repair: true, statusSeen: false }, repairChange()], null],
      ["the_last_change_is_an_update", [{ repair: true, statusSeen: true }, repairChange({ kind: "update" })], null],
      ["unknown", [{ repair: true, statusSeen: true }, { unknown: true }], null],
      ["not_runnable", [{ repair: true, statusSeen: true }, repairChange({ undo: { command: "x", argv: null, runnable: false } })], null],
      ["an_updates_result", [updateResult, null], updateResult.commands[0]],
      ["a_repair_result_with_only_a_doctor_undo_hint", [{ repair: true, statusSeen: false,
        commands: [{ action: "undo", command: "omaddons doctor undo r", argv: ["omaddons", "doctor", "undo", "r"], runnable: true }] }, null], null],
    ], ([result, change]) => M.resultUndo(result, change))
  })
})

// The corner toast (omad-92d5): what it shows, and which results its hold ends.
describe("toastView and resultTimed", () => {
  const success = { ok: true, line: "Pinned 1 addon", partial: false, commands: [], fixes: [] }
  const partial = { ok: true, line: "Updated 2 of 3; Plater failed: the download stopped", partial: true, commands: [],
    fixes: [{ command: "omaddons update -t era -- Plater", argv: ["omaddons", "update", "-t", "era", "--", "Plater"], runnable: true }] }
  const noAnswer = { ok: false, line: "omaddons stopped answering during Update Foo", partial: false, commands: [] }
  const failure = { message: noAnswer.line, code: "timeout", fixes: [] }
  const copied = { kind: "copy", text: "Copied the report on Foo", marked: false }
  const refused = { kind: "notice", text: "Quit Retail first.", marked: true }
  const activity = { kind: "change" }
  test("toastView: the table", () => {
    table([
      ["nothing", [null, null, false, false, null], null],
      ["a_success_held", [null, success, true, false, null], { kind: "result", text: "Pinned 1 addon", marked: false }],
      ["its_hold_ended", [null, success, false, false, null], null],
      ["an_activity_shows_instead", [null, success, true, activity, null], null],
      ["a_note_over_the_result", [copied, success, true, false, null], { kind: "copy", text: "Copied the report on Foo", marked: false }],
      ["a_note_while_an_activity_runs", [refused, null, false, activity, null], { kind: "notice", text: "Quit Retail first.", marked: true }],
      ["an_empty_note_is_none", [{ kind: "key", text: "" }, success, true, false, null], { kind: "result", text: "Pinned 1 addon", marked: false }],
      ["a_note_without_a_kind", [{ text: "x" }, null, false, false, null], { kind: "note", text: "x", marked: false }],
      // UX-28, omad-uuwz: the failure card says it, alone.
      ["a_failure_the_card_states", [null, noAnswer, true, false, failure], null],
      ["a_failed_result_with_no_card", [null, noAnswer, true, false, null], { kind: "result", text: noAnswer.line, marked: true }],
      ["a_partial_result_keeps_its_line", [null, Object.assign({}, partial, { ok: false }), true, false, failure],
        { kind: "result", text: partial.line, marked: true }],
      ["an_empty_line", [null, { ok: true, line: "" }, true, false, null], null],
    ], (args) => M.toastView.apply(null, args))
  })
  test("resultTimed: a partial result with fixes stays until the next", () => {
    table([
      ["none", null, false],
      ["a_success", success, true],
      ["a_failure_without_fixes", noAnswer, true],
      ["a_partial_result_with_fixes", partial, false],
      ["a_partial_result_without_fixes", Object.assign({}, partial, { fixes: [] }), true],
    ], (result) => M.resultTimed(result))
  })
  test("the holds", () => {
    expect([M.RESULT_HOLD_MS, M.NOTE_HOLD_MS, M.FLASH_HOLD_MS]).toEqual([8000, 4000, 1500])
  })
})

// ------------------------------------------------------------- the views' states (1n2p.19)

describe("reduceCheck and readingResources", () => {
  test("the table", () => {
    const pick = (c) => [c.trouble, c.failed, c.at !== "", c.sources]
    const failedItem = JSON.parse(JSON.stringify(fixture("check")))
    failedItem.data.targets[0].items[0].status = "failed"
    failedItem.data.targets[0].items[1].status = "failed"
    failedItem.partial = true
    const refused = { ok: false, schema_version: "1.1", tool_version: "0.1.0", command: "outdated", exit_code: 1,
      error: { code: "network", message: "x" }, warnings: [], commands: [] }
    // An omaddons from before `stale_answers`: the trouble, with no source to name.
    const older = JSON.parse(JSON.stringify(fixture("check-unreachable")))
    delete older.data.stale_answers
    table([
      ["every_source_answered", [fixture("check"), "ok"], [false, 0, true, []]],
      // GitHub answered 503 for Foo: the check showed what it remembered, and says so by
      // code, and by its typed stale answers, which name the source (omad-vsi8).
      ["a_source_did_not_answer", [fixture("check-unreachable"), "ok"], [true, 0, true, ["gh"]]],
      ["an_older_omaddons", [older, "ok"], [true, 0, true, []]],
      ["items_that_failed", [failedItem, "ok"], [true, 2, true, []]],
      ["the_check_failed_on_the_network", [refused, "failed"], [true, 0, false, []]],
      ["no_answer", [null, "timeout"], [true, 0, false, []]],
    ], ([env, outcome]) => pick(M.reduceCheck(env, outcome)))
    // The oldest answer shown is the stale answer's own fetch time.
    const unreachable = fixture("check-unreachable")
    expect(M.reduceCheck(unreachable, "ok").staleAt).toBe(unreachable.data.stale_answers[0].fetched_at)
    expect(M.reduceCheck(older, "ok").staleAt).toBe("")
    // Another code never counts as a source not answering.
    const other = JSON.parse(JSON.stringify(fixture("check")))
    other.warnings = [{ code: "reload_required", message: "x", fix: null }]
    expect(M.reduceCheck(other, "ok").trouble).toBe(false)
    expect(M.SOURCE_TROUBLE.slice().sort()).toEqual(["http_status", "network", "offline", "rate_limited", "stale_check"])
    expect(M.readingResources([{ resource: "list" }, null], { local: [{ resource: "errors" }, { resource: "list" }], network: [{ resource: "search" }],
      mutation: [{ resource: "update_all" }] })).toEqual(["list", "errors", "search"])
    expect(M.readingResources(null, null)).toEqual([])
  })
})

describe("viewState", () => {
  const targets = () => M.reduceStatus(fixture("status-updates"), NOW).targets
  // A service as viewState reads one: the status's clients, nothing read, nothing running.
  const service = (fields) => Object.assign({ targets: targets(), reading: [], outcomes: {} }, fields || {})
  const lists = () => M.reduceList(fixture("list"))
  const age = (minutes) => Date.parse(M.oldestCheck(targets(), "")) + minutes * 60000
  // `[state, sentence, action, refreshing, notices as [kind, sentence, action]]`.
  const pick = (v) => [v.state, v.sentence, v.action ? v.action.name : null, v.refreshing,
    v.notices.map((n) => [n.kind, n.sentence, n.action ? n.action.name : null])]
  const state = (view, s, input) => pick(M.viewState(view, Object.assign({ service: s, filter: "", rows: 0, allRows: 0, nowMs: age(25) }, input || {})))

  test("first load, a failed read, and a read that runs again", () => {
    const cases = [
      ["updates_first_load", state("updates", service()), ["firstLoad", "Reading your addons…", null, false, []]],
      ["installed_first_load", state("installed", service()), ["firstLoad", "Reading your addons…", null, false, []]],
      ["errors_first_load", state("errors", service()), ["firstLoad", "Reading the Lua errors…", null, false, []]],
      ["issues_first_load", state("issues", service()), ["firstLoad", "Checking…", null, false, []]],
      ["backups_first_load", state("backups", service()), ["firstLoad", "Reading backups…", null, false, []]],
      ["search_first_load", state("search", service(), { query: "dbm" }), ["firstLoad", "Searching…", null, false, []]],
      ["updates_failed", state("updates", service({ outcomes: { list: "failed" } })), ["failed", "Couldn't read your addons.", "retry", false, []]],
      ["installed_failed", state("installed", service({ outcomes: { list: "timeout" } })), ["failed", "Couldn't read your addons.", "retry", false, []]],
      ["errors_failed", state("errors", service({ outcomes: { errors: "failed" } })), ["failed", "Couldn't read the Lua errors.", "retry", false, []]],
      // Issues is `status`'s problems: a failed `errors` read is the Errors view's.
      ["issues_failed", state("issues", service({ outcomes: { status: "failed" } })), ["failed", "Couldn't read the problems.", "retry", false, []]],
      ["issues_not_errors", state("issues", service({ outcomes: { errors: "failed" } })), ["firstLoad", "Checking…", null, false, []]],
      ["backups_failed", state("backups", service({ outcomes: { backups: "failed" } })), ["failed", "Couldn't read your backups.", "retry", false, []]],
      ["search_failed", state("search", service({ outcomes: { search: "failed" } }), { query: "dbm" }), ["failed", "The search didn't finish.", "retry", false, []]],
      // A search the full network lane refused (omad-xyip6.19) is not on its way: never
      // "Searching…", whatever the last search's outcome and whatever the lane searches.
      ["search_refused", state("search", service(), { query: "dbm", refused: true }), ["failed", "The search didn't finish.", "retry", false, []]],
      ["search_refused_after_an_answer", state("search", service({ outcomes: { search: "ok" } }), { query: "dbm", refused: true }),
        ["failed", "The search didn't finish.", "retry", false, []]],
      ["search_refused_while_another_runs", state("search", service({ reading: ["search"] }), { query: "dbm", refused: true }),
        ["failed", "The search didn't finish.", "retry", false, []]],
      // Over the last query's rows: a notice with Try again, and no "Searching…" line.
      ["search_refused_over_rows", state("search", service({ reading: ["search"] }), { query: "dbm", refused: true, rows: 2 }),
        ["rows", "", null, false, [["failed", "The search didn't finish.", "retry"]]]],
      // Only a search is refused this way: another view's read is its own.
      ["refused_is_the_searchs_alone", state("updates", service(), { refused: true }), ["firstLoad", "Reading your addons…", null, false, []]],
      // Asked again: loading, not the last failure.
      ["failed_then_reading", state("updates", service({ outcomes: { list: "failed" }, reading: ["list"] })), ["firstLoad", "Reading your addons…", null, false, []]],
    ]
    for (const [name, got, expected] of cases) expect([name, got]).toEqual([name, expected])
  })

  test("a refresh keeps the rows, and a re-read that failed keeps the last good data", () => {
    const listsAt = age(25) - 10 * 60000
    const cases = [
      ["refreshing_keeps_rows", state("updates", service({ lists: lists(), reading: ["list"] }), { rows: 4, allRows: 4 }), ["rows", "", null, true, []]],
      ["a_check_refreshes_updates", state("updates", service({ lists: lists(), checking: true }), { rows: 4, allRows: 4 }), ["rows", "", null, true, []]],
      ["another_resource_reading", state("updates", service({ lists: lists(), reading: ["errors"] }), { rows: 4, allRows: 4 }), ["rows", "", null, false, []]],
      ["failed_with_data", state("installed", service({ lists: lists(), listsAt: listsAt, outcomes: { list: "failed" } }), { rows: 5, allRows: 5 }),
        ["rows", "", null, false, [["failed", "Couldn't read your addons again; showing what was read 10 min ago.", "retry"]]]],
      ["failed_with_data_never_read_at", state("backups", service({ backups: { targets: [] }, outcomes: { backups: "failed" } }), { rows: 1, allRows: 1 }),
        ["rows", "", null, false, [["failed", "Couldn't read your backups again; showing what was read earlier.", "retry"]]]],
      // Issues lists status's problems: a status read refreshes them, an errors read not.
      ["issues_rows_refreshing", state("issues", service({ summary: {}, reading: ["status"] }), { rows: 2, allRows: 2 }), ["rows", "", null, true, []]],
      ["issues_rows_while_errors_read", state("issues", service({ summary: {}, reading: ["errors"] }), { rows: 2, allRows: 2 }), ["rows", "", null, false, []]],
      ["errors_rows_refreshing", state("errors", service({ errors: { targets: [] }, reading: ["errors"] }), { rows: 2, allRows: 2 }), ["rows", "", null, true, []]],
    ]
    for (const [name, got, expected] of cases) expect([name, got]).toEqual([name, expected])
  })

  test("Updates and Addons with nothing managed offer the addons already there on every client, else Search (omad-8c50i.4, .39)", () => {
    const ids = targets().map((t) => t.id)
    const [first, second] = ids
    const name = (id) => targets().find((t) => t.id === id).displayName
    const none = targets().map((t) => Object.assign({}, t, { addons: 0, adoptable: 0, adoptableAddons: null }))
    const adoptableOn = (id) => none.map((t) => (t.id === id ? Object.assign({}, t, { adoptable: 3, adoptableAddons: 2 }) : t))
    const onlySecondEmpty = targets().map((t) => (t.id === second ? Object.assign({}, t, { addons: 0, adoptable: 0 }) : t))
    const unknown = targets().map((t) => Object.assign({}, t, { addons: null }))
    // The owner's QA: seven clients, none managed, three holding addons to take over: 2,
    // 1 and 1 addons, in 3, 1 and 2 folders.
    const seven = Array.from({ length: 7 }, (_, i) => Object.assign({}, none[0], { id: "c" + i, displayName: "Client " + i }))
    const holding = { c1: [3, 2], c4: [1, 1], c6: [2, 1] }
    const qa = seven.map((t) => (holding[t.id] ? Object.assign({}, t, { adoptable: holding[t.id][0], adoptableAddons: holding[t.id][1] }) : t))
    // A binary without `adoptable_addons` counts folders only.
    const older = qa.map((t) => Object.assign({}, t, { adoptableAddons: null }))
    const tail = " safely as they are and nothing will be reinstalled or moved in the process."
    expect(ids.length).toBeGreaterThan(1)
    for (const view of ["updates", "installed"]) {
      const cases = [
        ["seven_clients", state(view, service({ lists: lists(), targets: qa })),
          ["empty", "No addons managed yet. omaddons can manage the 4 addons already on 3 of your clients" + tail, "see_take_over", false, []]],
        // Under one of them: that client and its own count.
        ["one_of_them", state(view, service({ lists: lists(), targets: qa }), { filter: "c1" }),
          ["empty", "No addons managed on Client 1 yet. omaddons can manage the 2 addons already there" + tail, "see_take_over", false, []]],
        ["one_addon", state(view, service({ lists: lists(), targets: qa }), { filter: "c4" }),
          ["empty", "No addons managed on Client 4 yet. omaddons can manage the addon already there safely as it is and nothing will be "
            + "reinstalled or moved in the process.", "see_take_over", false, []]],
        // One client under All holds them: it is named.
        ["one_client_under_all", state(view, service({ lists: lists(), targets: adoptableOn(second) })),
          ["empty", `No addons managed on ${name(second)} yet. omaddons can manage the 2 addons already there` + tail, "see_take_over", false, []]],
        // Folders, never called addons.
        ["older_binary", state(view, service({ lists: lists(), targets: older })),
          ["empty", "No addons managed yet. omaddons can manage the 6 folders already on 3 of your clients" + tail, "see_take_over", false, []]],
        ["older_binary_one_client", state(view, service({ lists: lists(), targets: older }), { filter: "c6" }),
          ["empty", "No addons managed on Client 6 yet. omaddons can manage the 2 folders already there" + tail, "see_take_over", false, []]],
        // Not now, for good (`takeOverHint` Off) or for the shell's lifetime: Search, in
        // every scope.
        ["put_away", state(view, service({ lists: lists(), targets: qa, settings: { takeOverHint: "Off" } })),
          ["empty", "No addons yet. Find some in Search.", "search", false, []]],
        ["put_away_on_a_client", state(view, service({ lists: lists(), targets: qa, takeOverPutAway: true }), { filter: "c1" }),
          ["empty", "No addons on Client 1 yet. Find some in Search.", "search", false, []]],
        // The scope's client only: another client's folders are not this one's to offer.
        ["take_over_elsewhere", state(view, service({ lists: lists(), targets: adoptableOn(second) }), { filter: first }),
          ["empty", `No addons on ${name(first)} yet. Find some in Search.`, "search", false, []]],
        ["nothing_to_take_over", state(view, service({ lists: lists(), targets: none })),
          ["empty", "No addons yet. Find some in Search.", "search", false, []]],
      ]
      for (const [label, got, expected] of cases) expect([view, label, got]).toEqual([view, label, expected])
      // Its two buttons, each naming its key in its tooltip, none carrying a key to draw
      // beside it (omad-8c50i.46).
      const offered = M.viewState(view, { service: service({ lists: lists(), targets: qa }) })
      expect([view, offered.actions.map((a) => [a.name, a.text, a.tooltip])]).toEqual([view,
        [["see_take_over", "See what can be taken over", "See what can be taken over (Enter)"], ["not_now", "Not now", "Not now (n)"]]])
      expect([view, offered.actions.every((a) => !("key" in a))]).toEqual([view, true])
      expect([view, offered.action, M.offersTakeOver(offered)]).toEqual([view, offered.actions[0], true])
      // A client in scope manages an addon: no take-over sentence.
      const manages = qa.map((t) => (t.id === "c0" ? Object.assign({}, t, { addons: 1 }) : t))
      expect([view, M.offersTakeOver(M.viewState(view, { service: service({ lists: lists(), targets: manages }) }))]).toEqual([view, false])
      expect(M.offersTakeOver(M.viewState(view, { service: service({ lists: lists(), targets: none }) }))).toBe(false)
    }
    // A plain empty state has its one action, in the list too.
    const search = M.viewState("installed", { service: service({ lists: lists(), targets: none }) })
    expect(search.actions).toEqual([search.action])
    expect(M.viewState("updates", { service: service({ lists: lists(), targets: unknown }) }).actions).toEqual([])
    const cases = [
      ["nothing_managed_never_checked", state("updates", service({ lists: lists(),
        targets: none.map((t) => Object.assign({}, t, { updates: Object.assign({}, t.updates, { checkedAt: null }) })) })),
        ["empty", "No addons yet. Find some in Search.", "search", false, []]],
      ["nothing_managed_on_a_client", state("updates", service({ lists: lists(), targets: onlySecondEmpty }), { filter: second, allRows: 2 }),
        ["filteredEmpty", `No addons on ${name(second)} yet. Find some in Search.`, "search", false, []]],
      // Another client manages addons: All keeps today's states.
      ["another_client_manages", state("updates", service({ lists: lists(), targets: onlySecondEmpty })),
        ["empty", "All up to date. Checked 25 min ago.", null, false, []]],
      // Counts unknown (a row without them): never called empty.
      ["counts_unknown", state("updates", service({ lists: lists(), targets: unknown })),
        ["empty", "All up to date. Checked 25 min ago.", null, false, []]],
    ]
    for (const [label, got, expected] of cases) expect([label, got]).toEqual([label, expected])
    // No good news, so no check mark: the Addons view's glyph, whose sentence this is
    // (omad-8c50i.7). Every other empty Updates keeps the check.
    const shown = (view, ts, input) => M.viewState(view, Object.assign({ service: service({ lists: lists(), targets: ts }),
      filter: "", rows: 0, allRows: 0, nowMs: age(25) }, input || {}))
    const addons = shown("installed", none)
    expect([addons.state, addons.sentence]).toEqual(["empty", "No addons yet. Find some in Search."])
    const good = shown("updates", onlySecondEmpty)
    expect([good.state, good.sentence]).toEqual(["empty", "All up to date. Checked 25 min ago."])
    expect(addons.glyph).not.toBe(0)
    expect(good.glyph).not.toBe(addons.glyph)
    expect([shown("updates", none).glyph, shown("updates", adoptableOn(second)).glyph,
      shown("updates", onlySecondEmpty, { filter: second, allRows: 2 }).glyph]).toEqual([addons.glyph, addons.glyph, addons.glyph])
    expect(shown("updates", unknown).glyph).toBe(good.glyph)
    const neverChecked = shown("updates", targets().map((t) => Object.assign({}, t, { updates: Object.assign({}, t.updates, { checkedAt: null }) })))
    expect([neverChecked.sentence, neverChecked.glyph]).toEqual(["Not checked for updates yet.", good.glyph])
  })

  test("empty and filtered empty, each with its sentence and next action", () => {
    const unchecked = targets().map((t) => Object.assign({}, t, { updates: Object.assign({}, t.updates, { checkedAt: null }) }))
    const cases = [
      ["updates_empty", state("updates", service({ lists: lists() })), ["empty", "All up to date. Checked 25 min ago.", null, false, []]],
      ["updates_filtered_empty", state("updates", service({ lists: lists() }), { filter: "retail", allRows: 2 }),
        ["filteredEmpty", "Retail is up to date. Checked 25 min ago.", null, false, []]],
      ["updates_client_empty_everywhere", state("updates", service({ lists: lists() }), { filter: "retail" }),
        ["empty", "Retail is up to date. Checked 25 min ago.", null, false, []]],
      ["updates_never_checked", state("updates", service({ lists: lists(), targets: unchecked })), ["empty", "Not checked for updates yet.", "check", false, []]],
      // No client: the frame's card says so, and the view nothing.
      ["updates_no_clients", state("updates", service({ lists: lists(), targets: [] })), ["empty", "", null, false, []]],
      ["installed_empty", state("installed", service({ lists: lists() })), ["empty", "No addons yet. Find some in Search.", "search", false, []]],
      ["installed_filtered_empty", state("installed", service({ lists: lists() }), { filter: "era", allRows: 3 }),
        ["filteredEmpty", "No addons on Classic Era yet. Find some in Search.", "search", false, []]],
      ["errors_empty", state("errors", service({ errors: { targets: [] } })), ["empty", "No client records Lua errors here.", null, false, []]],
      ["errors_filtered_empty", state("errors", service({ errors: { targets: [] } }), { filter: "retail", allRows: 1 }),
        ["filteredEmpty", "Retail records no Lua errors.", null, false, []]],
      ["issues_empty", state("issues", service({ summary: {} })), ["empty", "Nothing needs fixing.", null, false, []]],
      ["issues_filtered_empty", state("issues", service({ summary: {} }), { filter: "retail", allRows: 1 }),
        ["filteredEmpty", "Nothing needs fixing on Retail.", null, false, []]],
      ["backups_empty", state("backups", service({ backups: { targets: [] } })), ["empty", "No backups yet.", "backup", false, []]],
      ["backups_filtered_empty", state("backups", service({ backups: { targets: [] } }), { filter: "era", allRows: 1 }),
        ["filteredEmpty", "No backups of Classic Era yet.", "backup", false, []]],
      ["search_no_query", state("search", service()), ["empty", "Type a name, or paste a link from GitHub, WoWInterface, Tukui or WowAce.", null, false, []]],
      ["search_nothing_found", state("search", service({ search: { rows: [], skipped: [], selection: { query: "zzz", target: "" } } }), { query: "zzz" }),
        ["empty", "Nothing found for “zzz”.", null, false, []]],
      // An answer for another query is not this one's.
      ["search_another_query", state("search", service({ search: { rows: [], skipped: [], selection: { query: "dbm", target: "" } } }), { query: "zzz" }),
        ["firstLoad", "Searching…", null, false, []]],
    ]
    for (const [name, got, expected] of cases) expect([name, got]).toEqual([name, expected])
    // Each state has its glyph: loading, failed, and a view's own when empty, one client's
    // empty view too, never the filter glyph (omad-prpj).
    expect(M.viewState("updates", { service: service() }).glyph).toBe(0xF04E6)
    expect(M.viewState("updates", { service: service({ outcomes: { list: "failed" } }) }).glyph).toBe(0xF0028)
    expect(M.viewState("backups", { service: service({ backups: { targets: [] } }) }).glyph).toBe(0xF003C)
    expect(M.viewState("updates", { service: service({ lists: lists() }), filter: "retail", allRows: 1 }).glyph).toBe(0xF05E0)
    expect(M.viewState("issues", { service: service({ summary: {} }), filter: "retail", allRows: 1 }).glyph).toBe(0xF05E0)
    expect(M.viewState("backups", { service: service({ backups: { targets: [] } }), filter: "era", allRows: 1 }).glyph).toBe(0xF003C)
  })

  test("offline, partial and stale qualify the rows they keep", () => {
    const stale = targets().map((t) => Object.assign({}, t, { updates: Object.assign({}, t.updates, { stale: true }) }))
    const backupsStale = targets().map((t) => Object.assign({}, t, { backups: Object.assign({}, t.backups, { stale: t.id === "era" }) }))
    const skipped = M.reduceSearch(fixture("search-skipped"))
    skipped.selection = { query: "damage meter", target: "retail" }
    const limited = { rows: [], selection: { query: "x", target: "" }, skipped: [
      { source: "github", reason: "rate_limited", reset_at: "2100-01-01T18:02:00Z" }, { source: "tukui", reason: "disabled" },
      { source: "wowi", reason: "no_index" }] }
    // Two hours after the answer the unreachable check showed was fetched.
    const unreachable = M.reduceCheck(fixture("check-unreachable"), "ok")
    const later = Date.parse(unreachable.staleAt) + 2 * 3600000
    const cases = [
      ["check_unreachable", state("updates", service({ lists: lists(), lastCheck: unreachable }), { rows: 4, allRows: 4, nowMs: later }),
        ["rows", "", null, false, [["offline", "Couldn't reach GitHub; showing what it said 2 hours ago.", "check"]]]],
      ["check_unreachable_two_sources", state("updates", service({ lists: lists(),
        lastCheck: Object.assign({}, unreachable, { sources: ["gh", "wowi", "gh"] }) }), { rows: 4, allRows: 4, nowMs: later }),
        ["rows", "", null, false, [["offline", "Couldn't reach GitHub and WoWInterface; showing what they said 2 hours ago.", "check"]]]],
      // No typed source (an older omaddons): which sources is not said.
      ["check_unreachable_unnamed", state("updates", service({ lists: lists(), lastCheck: { trouble: true, failed: 0 } }), { rows: 4, allRows: 4 }),
        ["rows", "", null, false, [["offline", "Some sources didn't answer the last check; what they said before is shown.", "check"]]]],
      ["check_failed_items", state("updates", service({ lists: lists(), lastCheck: { trouble: true, failed: 2 } }), { rows: 4, allRows: 4 }),
        ["rows", "", null, false, [["offline", "2 addons couldn't be checked: their sources didn't answer.", "check"]]]],
      ["check_failed_one_item", state("updates", service({ lists: lists(), lastCheck: { trouble: true, failed: 1 } })),
        ["empty", "All up to date. Checked 25 min ago.", null, false, [["offline", "1 addon couldn't be checked: its source didn't answer.", "check"]]]],
      ["check_stale", state("updates", service({ lists: lists(), targets: stale }), { rows: 4, allRows: 4 }),
        ["rows", "", null, false, [["stale", "Last checked 25 min ago.", "check"]]]],
      // Empty: its sentence says the age already, and Check now is its action.
      ["check_stale_empty", state("updates", service({ lists: lists(), targets: stale })),
        ["empty", "All up to date. Checked 25 min ago.", "check", false, []]],
      // While a check runs, it says nothing about the last one.
      ["check_running", state("updates", service({ lists: lists(), targets: stale, checking: true, lastCheck: { trouble: true, failed: 0 } }), { rows: 4, allRows: 4 }),
        ["rows", "", null, true, []]],
      ["a_good_check", state("updates", service({ lists: lists(), lastCheck: M.reduceCheck(fixture("check"), "ok") }), { rows: 4, allRows: 4 }), ["rows", "", null, false, []]],
      ["errors_partial", state("errors", service({ errors: M.reduceErrors(fixture("errors-partial")) }), { rows: 3, allRows: 3 }),
        ["rows", "", null, false, [["partial", "Some errors couldn't be read yet: the game was writing. Read again after you quit.", "read_errors"]]]],
      // Another client's partial read is not this client's.
      ["errors_partial_elsewhere", state("errors", service({ errors: M.reduceErrors(fixture("errors-partial")) }), { filter: "era", rows: 1, allRows: 3 }),
        ["rows", "", null, false, []]],
      ["backups_stale", state("backups", service({ backups: { targets: [] }, targets: backupsStale }), { rows: 2, allRows: 2 }),
        ["rows", "", null, false, [["stale", "Backup details are out of date.", "refresh_backups"]]]],
      ["backups_stale_elsewhere", state("backups", service({ backups: { targets: [] }, targets: backupsStale }), { filter: "retail", rows: 1, allRows: 2 }),
        ["rows", "", null, false, []]],
      ["search_offline", state("search", service({ search: skipped }), { filter: "retail", query: "damage meter" }),
        ["empty", "Nothing found for “damage meter”.", null, false, [["offline", "GitHub, WoWInterface and Tukui couldn't be searched: offline.", null]]]],
    ]
    for (const [name, got, expected] of cases) expect([name, got]).toEqual([name, expected])
    // Skipped sources, one notice per reason; a time in local time.
    const notices = M.viewState("search", { service: service({ search: limited }), query: "x", rows: 1 }).notices.map((n) => n.sentence)
    const clock = (iso) => { const d = new Date(iso); const two = (n) => (n < 10 ? "0" : "") + n; return two(d.getHours()) + ":" + two(d.getMinutes()) }
    expect(notices).toEqual(["GitHub couldn't be searched: it asked to wait until " + clock("2100-01-01T18:02:00Z") + ".",
      "Tukui couldn't be searched: turned off.", "WoWInterface couldn't be searched."])
    // A rate limit without a time, and omaddons' own catalog by name.
    expect(M.viewState("search", { service: service({ search: { rows: [], selection: { query: "x", target: "" },
      skipped: [{ source: "catalog", reason: "rate_limited" }] } }), query: "x", rows: 1 }).notices[0].sentence)
      .toBe("omaddons' catalog couldn't be searched: it asked to wait.")
  })

  // omad-8c50i.46: a state's button names the key that presses it in that view in its
  // tooltip, and only that; a button no key presses has none. Each expected tooltip is
  // also KEYMAP's (withKey), so a key moved in KEYMAP fails here by name.
  test("every state action names the key that runs it in that view, and only that", () => {
    const adoptable = M.reduceStatus(fixture("status-adoptable"))
    const adoptLists = M.reduceList(fixture("list-adoptable"))
    const none = targets().map((t) => Object.assign({}, t, { addons: 0, adoptable: 0, adoptableAddons: null }))
    const unchecked = targets().map((t) => Object.assign({}, t, { updates: Object.assign({}, t.updates, { checkedAt: null }) }))
    const stale = targets().map((t) => Object.assign({}, t, { updates: Object.assign({}, t.updates, { stale: true }) }))
    const backupsStale = targets().map((t) => Object.assign({}, t, { backups: Object.assign({}, t.backups, { stale: true }) }))
    const welcome = M.reduceStatus(fixture("status-none"))
    const noIndex = { rows: [], selection: { query: "x", target: "" }, skipped: [{ source: "wowi", reason: "no_index" }] }
    const KEYS = { see_take_over: "enter", not_now: "not_now", search: "search", check: "check", backup: "backup" }
    const buttons = (v, which) => (which === "actions" ? v.actions : which === "action" ? [v.action]
      : v.notices[0].actions || [v.notices[0].action])
    const cases = [
      ["take_over_updates", "updates", { service: service({ targets: adoptable.targets, lists: adoptLists }) }, "actions",
        [["see_take_over", "See what can be taken over", "See what can be taken over (Enter)"], ["not_now", "Not now", "Not now (n)"]]],
      ["take_over_installed", "installed", { service: service({ targets: adoptable.targets, lists: adoptLists }) }, "actions",
        [["see_take_over", "See what can be taken over", "See what can be taken over (Enter)"], ["not_now", "Not now", "Not now (n)"]]],
      ["take_over_one_client", "installed", { service: service({ targets: adoptable.targets, lists: adoptLists }), filter: "retail" }, "actions",
        [["see_take_over", "See what can be taken over", "See what can be taken over (Enter)"], ["not_now", "Not now", "Not now (n)"]]],
      ["addons_empty", "installed", { service: service({ lists: lists(), targets: none }) }, "action", [["search", "Search", "Search (s)"]]],
      ["updates_nothing_managed", "updates", { service: service({ lists: lists(), targets: none }) }, "action", [["search", "Search", "Search (s)"]]],
      ["updates_never_checked", "updates", { service: service({ lists: lists(), targets: unchecked }) }, "action",
        [["check", "Check for updates", "Check for updates (c)"]]],
      ["updates_stale_empty", "updates", { service: service({ lists: lists(), targets: stale }) }, "action",
        [["check", "Check for updates", "Check for updates (c)"]]],
      ["backups_empty", "backups", { service: service({ backups: { targets: [] } }) }, "action", [["backup", "Back up now", "Back up now (b)"]]],
      ["failed_first_read", "updates", { service: service({ outcomes: { list: "failed" } }) }, "action", [["retry", "Try again", ""]]],
      ["failed_over_rows", "updates", { service: service({ lists: lists(), outcomes: { list: "failed" } }), rows: 2 }, "notice",
        [["retry", "Try again", ""]]],
      ["offline_notice", "updates", { service: service({ lists: lists(), lastCheck: { trouble: true, failed: 0 } }), rows: 2 }, "notice",
        [["check", "Check for updates", "Check for updates (c)"]]],
      ["stale_notice", "updates", { service: service({ lists: lists(), targets: stale }), rows: 2 }, "notice",
        [["check", "Check for updates", "Check for updates (c)"]]],
      ["errors_partial", "errors", { service: service({ errors: M.reduceErrors(fixture("errors-partial")) }), rows: 1 }, "notice",
        [["read_errors", "Read again", ""]]],
      ["backups_stale", "backups", { service: service({ backups: { targets: [] }, targets: backupsStale }), rows: 1 }, "notice",
        [["refresh_backups", "Refresh", ""]]],
      ["search_skipped", "search", { service: service({ search: noIndex }), query: "x", rows: 1 }, "notice", [["retry", "Try again", ""]]],
      ["welcome", "updates", { service: service({ targets: welcome.targets, summary: welcome.summary }) }, "notice",
        [["rescan", "Scan again", ""], ["add", "Add a client folder", ""]]],
    ]
    for (const [label, view, input, which, expected] of cases) {
      const v = M.viewState(view, Object.assign({ filter: "", rows: 0, allRows: 0, nowMs: age(25) }, input))
      const got = buttons(v, which).map((a) => [a.name, a.text, a.tooltip])
      expect([label, view, got]).toEqual([label, view, expected])
      for (const [name, text, tooltip] of expected) {
        expect([label, view, name, tooltip]).toEqual([label, view, name, KEYS[name] ? M.withKey(text, KEYS[name], view) : ""])
      }
      expect([label, view, buttons(v, which).every((a) => !("key" in a))]).toEqual([label, view, true])
    }
  })

  test("every word is the copy guide's: no CLI term, and every view has every cell", () => {
    const words = []
    for (const view of M.VIEWS) {
      for (const outcome of [{}, { [M.VIEW_RESOURCES[view]]: "failed" }]) {
        const v = M.viewState(view, { service: service({ outcomes: outcome }), query: "q" })
        words.push(v.sentence)
        expect([view, Object.keys(v)]).toEqual([view, ["view", "state", "glyph", "sentence", "detail", "action", "actions", "refreshing", "notices"]])
      }
    }
    for (const w of words) expect([w, /\b(plan|preview|token|precondition|target|ref)\b/i.test(w)]).toEqual([w, false])
    expect(M.viewState("nosuchview", {}).state).toBe("firstLoad")
  })
})

// ---------------------------------------------------------------- activity (1n2p.18)

describe("activity", () => {
  // The lines a fixture's run wrote to stderr, parsed.
  const events = (name) => fixtureText(name + ".stderr.ndjson").trim().split("\n").map((l) => JSON.parse(l))
  // The status fixture's clients, for their player names.
  const clients = () => M.reduceStatus(fixture("status-updates"), NOW).targets
  // The planned apply of "Update all" (the plan the routine preview stored), as the
  // service starts it.
  const planned = () => {
    const plan = M.planFrom(fixture("plan-update-all"))
    expect(plan).not.toBeNull()
    return { id: 9, kind: "mutation", lane: "mutation", priority: "user", resource: "update_all", template: "",
      cli: plan.argv.slice(), plan, label: "Update all", purpose: "planned", spec: { template: "update_all", slots: {} } }
  }
  const fold = (a, list, at) => list.reduce((acc, e) => M.activityProgress(acc, e, at), a)

  test("every phase the CLI publishes has words", () => {
    const schema = fixture("contract-schemas").data.events.progress
    const phase = schema.$defs.Phase
    const published = phase.enum || phase.oneOf.map((v) => v.const)
    expect([...published].sort()).toEqual([...M.PROGRESS_PHASES].sort())
    for (const p of published) {
      const word = M.phaseWord(p, "update")
      expect([p, word !== "" && word !== p && !/[{}]/.test(word)]).toEqual([p, true])
    }
    expect([M.phaseWord("copy", "update"), M.phaseWord("copy", "backup"), M.phaseWord("copy", "restore")])
      .toEqual(["backing up settings first", "copying settings", "copying settings"])
    expect([M.phaseWord("commit", "update"), M.phaseWord("commit", "install"), M.phaseWord("commit", "remove"), M.phaseWord("commit", "pin")])
      .toEqual(["installing", "installing", "finishing", "finishing"])
    expect(M.phaseWord("nosuch", "update")).toBe("")
    expect(schema.required).toEqual(expect.arrayContaining(["target", "ref"]))
  })

  test("what the player waits on has an activity; background work does not", () => {
    const kind = (r) => M.activityKind(r)
    expect([
      kind({ resource: "check", kind: "data", lane: "network", priority: "user" }),
      kind({ resource: "check", kind: "data", lane: "network", priority: "background" }),
      kind({ resource: "cli:outdated", kind: "data", lane: "network", priority: "user" }),
      kind({ resource: "search", kind: "view", lane: "network", priority: "user" }),
      kind({ resource: "changelog", kind: "view", lane: "network", priority: "user" }),
      kind({ resource: "update_all", kind: "mutation", lane: "mutation", priority: "user" }),
      kind({ resource: "backup_auto", kind: "mutation", lane: "mutation", priority: "background" }),
      kind({ resource: "errors_target", kind: "data", lane: "local", priority: "background" }),
      kind({ resource: "status", kind: "data", lane: "local", priority: "user" }),
      kind({ resource: "list", kind: "data", lane: "local", priority: "user" }),
    ]).toEqual(["check", "check", "check", "read", "read", "change", "", "", "", ""])
    expect(M.activityStart({ resource: "status", kind: "data" }, NOW, null)).toBeNull()
  })

  test("a check shows at once, then the count the CLI reports", () => {
    const a = M.activityStart({ id: 3, resource: "check", kind: "data", lane: "network", label: "Check now" }, NOW, null)
    expect([a.kind, a.lane, a.cancellable]).toEqual(["check", "network", true])
    const before = M.activityView(a, [], NOW)
    expect([before.text, before.fraction, before.cancellable, before.elapsed, before.stalled])
      .toEqual(["Checking for updates…", -1, true, "", ""])
    const list = events("check")
    expect(list.map((e) => e.phase)).toEqual(["fetch", "fetch"])
    const first = M.activityView(fold(a, list.slice(0, 1), NOW), [], NOW)
    expect([first.text, first.fraction]).toEqual(["Checking for updates (1 of 2)", 0.5])
    // A count that reaches its total is not the end: the answer is.
    expect(M.activityView(fold(a, list, NOW), [], NOW).text).toBe("Checking for updates (2 of 2)")
    // Anything but a progress event leaves it as it was.
    expect(M.activityProgress(a, { event: "log", message: "x" }, NOW)).toBe(a)
  })

  test("a search counts its sources, never their names", () => {
    // The service's label for a search (omad-8c50i.23).
    const a = M.activityStart({ id: 4, resource: "search", kind: "view", lane: "network", label: M.copy("activity.search") }, NOW, null)
    const list = events("search")
    expect(M.activityView(a, [], NOW).text).toBe("Searching…")
    const view = M.activityView(fold(a, list, NOW), [], NOW)
    expect(view.text).toBe("Searching (" + list.length + " of " + list.length + ")")
    expect(view.text).not.toContain("WoWInterface")
  })

  test("an update's rows follow their own events, by target and ref", () => {
    const lists = M.reduceList(fixture("plan-list"))
    const a = M.activityStart(planned(), NOW, lists)
    expect([a.kind, a.op, a.cancellable, Object.keys(a.rows).sort()])
      .toEqual(["change", "update", false, ["era/Bar", "era/Foo", "retail/Bar"]])
    expect(a.rows["era/Bar"].ref).toBe("gh:o/bar")
    const targets = clients()
    const row = (act, key) => M.activityRow(act, key, null)
    expect(M.activityView(a, targets, NOW).text).toBe("Updating 3 addons on 2 clients…")
    expect(row(a, "era/Bar")).toEqual({ pending: true, text: "Updating…" })
    expect(row(a, "retail/Foo")).toBeNull()

    const list = events("plan-update-all-apply")
    const one = fold(a, list.slice(0, 1), NOW)
    expect([row(one, "era/Bar").text, row(one, "era/Foo").text, row(one, "retail/Bar").text])
      .toEqual(["Updating… checking files (1 of 3)", "Updating…", "Updating…"])
    expect(M.activityView(one, targets, NOW).text).toBe("Updating 3 addons on 2 clients: Bar, checking files (1 of 3)")
    expect(M.activityView(one, targets, NOW).fraction).toBeCloseTo(1 / 3)

    // A client's stage names its rows and, with several clients, the client.
    const staged = fold(a, list.slice(0, 4), NOW)
    expect(list[3]).toMatchObject({ phase: "stage", target: "retail", ref: null })
    expect([row(staged, "retail/Bar").text, row(staged, "era/Foo").text])
      .toEqual(["Updating… preparing (1 of 2)", "Updating… checking files (2 of 3)"])
    expect(M.activityView(staged, targets, NOW).text).toBe("Updating 3 addons on 2 clients: Retail, preparing (1 of 2)")
    const done = fold(a, list, NOW)
    expect([row(done, "era/Bar").text, row(done, "era/Foo").text, row(done, "retail/Bar").text])
      .toEqual(["Updating… installing (2 of 2)", "Updating… installing (2 of 2)", "Updating… installing (1 of 2)"])
  })

  test("an event moves rows by its typed fields, never by its message", () => {
    const a = M.activityStart(planned(), NOW, M.reduceList(fixture("plan-list")))
    const untyped = M.activityProgress(a, { event: "progress", phase: "download", message: "gh:o/bar@v2 on era",
      current: 1, total: 3, target: null, ref: null }, NOW)
    expect(M.activityRow(untyped, "era/Bar", null).text).toBe("Updating…")
    // GitHub refs compare without case, as the CLI's do.
    const cased = M.activityProgress(a, { event: "progress", phase: "download", message: "", current: 1, total: 3,
      target: "era", ref: "gh:O/Bar" }, NOW)
    expect(M.activityRow(cased, "era/Bar", null).text).toBe("Updating… downloading (1 of 3)")
    expect(M.activityRow(cased, "retail/Bar", null).text).toBe("Updating…")
  })

  test("the rows a change changed say so", () => {
    const done = M.changedRows(fixture("plan-update-all-apply"))
    expect(done).toEqual({ "era/Bar": "Updated", "era/Foo": "Updated", "retail/Bar": "Updated" })
    expect(M.activityRow(null, "era/Bar", done)).toEqual({ pending: false, text: "Updated" })
    expect(M.activityRow(null, "retail/Foo", done)).toBeNull()
    expect(M.changedRows(fixture("failure"))).toEqual({})
    expect(M.changedRows(null)).toEqual({})
  })

  test("one addon is named, with its client; a change without a plan names its slots' row", () => {
    const targets = clients()
    const plan = M.planFrom(fixture("plan-update-all"))
    plan.approval.selection = plan.approval.selection.filter((i) => i.target_id === "retail")
    const one = M.activityStart({ id: 1, kind: "mutation", lane: "mutation", priority: "user", plan, label: "Update Bar",
      purpose: "planned", spec: { template: "update_addon" } }, NOW, null)
    expect(M.activityView(one, targets, NOW).text).toBe("Updating Bar on Retail…")
    const pin = M.activityStart({ id: 2, kind: "mutation", lane: "mutation", priority: "user", template: "pin",
      slots: { target: "retail", addon: "Bar" }, label: "Pin Bar" }, NOW, M.reduceList(fixture("plan-list")))
    expect([pin.op, Object.keys(pin.rows)]).toEqual(["pin", ["retail/Bar"]])
    const pinning = M.activityProgress(pin, { event: "progress", phase: "commit", message: "retail", current: 1, total: 1,
      target: "retail", ref: null }, NOW)
    expect(M.activityView(pinning, targets, NOW).text).toBe("Pinning Bar on Retail: finishing (1 of 1)")
    expect(M.activityRow(pinning, "retail/Bar", null).text).toBe("Pinning… finishing (1 of 1)")
    // A settings checkpoint before a change is said as such.
    const update = M.activityStart({ id: 5, kind: "mutation", lane: "mutation", priority: "user", template: "update_target",
      slots: { target: "retail" }, label: "Update Retail" }, NOW, null)
    const copying = M.activityProgress(update, { event: "progress", phase: "copy", message: "WTF/ files", current: 120,
      total: 400, target: null, ref: null }, NOW)
    expect(M.activityView(copying, targets, NOW).text).toBe("Update Retail: backing up settings first (120 of 400)")
  })

  test("a preview moves no rows and says what it is checking", () => {
    const view = (mode, label) => M.activityView(M.activityStart({ id: 6, kind: "mutation", lane: "mutation", priority: "user",
      template: "remove", slots: { target: "retail", addon: "Bar" }, preview: true, mode, label }, NOW, null), [], NOW)
    expect([view("match", "Update all").text, view("confirm", "Remove Bar").text, view("bind", "Repair: the token").text])
      .toEqual(["Update all: preparing", "Remove Bar: checking what it would do", "Repair: the token: checking what it would repair"])
    expect(M.activityStart({ id: 6, kind: "mutation", template: "remove", slots: { target: "retail", addon: "Bar" }, preview: true },
      NOW, null).rows).toEqual({})
  })

  test("how long it has run after 5 s; still working after 30 s without news", () => {
    const a = M.activityStart({ id: 7, resource: "check", kind: "data", lane: "network", label: "Check now" }, NOW, null)
    const at = (ms) => M.activityView(a, [], NOW + ms)
    expect([at(4999).elapsed, at(5000).elapsed, at(65000).elapsed]).toEqual(["", "5 s", "1 min 5 s"])
    expect([at(29999).stalled, at(30000).stalled]).toEqual(["", "Still working (no news for 30 s)"])
    const heard = M.activityProgress(a, events("check")[0], NOW + 40000)
    expect([M.activityView(heard, [], NOW + 65000).stalled, M.activityView(heard, [], NOW + 70000).stalled])
      .toEqual(["", "Still working (no news for 30 s)"])
    expect(M.durationText(125000)).toBe("2 min 5 s")
  })

  test("the bar shows a change first, then a check or read; it spins for changes and checks only", () => {
    const change = { kind: "change" }
    const check = { kind: "check" }
    const read = { kind: "read" }
    expect(M.shownActivity({ mutation: change, network: check, local: null })).toBe(change)
    expect(M.shownActivity({ mutation: null, network: read, local: null })).toBe(read)
    expect(M.shownActivity({ mutation: null, network: null, local: null })).toBeNull()
    const empty = M.emptyQueues()
    const waiting = { mutation: [], local: [], network: [{ resource: "check", priority: "background" }] }
    expect([
      M.barWorking({ mutation: change }, empty), M.barWorking({ network: check }, empty), M.barWorking({ network: read }, empty),
      M.barWorking({}, waiting), M.barWorking({}, empty), M.barWorking(null, null),
    ]).toEqual([true, true, false, true, false, false])
  })

  test("what waits is named: a change first, else a check", () => {
    expect(M.queuedText({ mutation: [{ priority: "background", label: "Settings checkpoint" }, { priority: "user", label: "Update Retail" }],
      network: [{ resource: "check" }], local: [] })).toBe("Next: Update Retail")
    expect(M.queuedText({ mutation: [], network: [{ resource: "search" }, { resource: "check" }], local: [] })).toBe("Next: Checking for updates")
    expect(M.queuedText(M.emptyQueues())).toBe("")
  })
})

// The Search view (1n2p.25, design doc §2.3): live search, pasted refs and links, rows
// that say what fits each client, the installed marker, and what `i` may install. Over
// the envelopes the binary writes: `search` (one client), `search-all` (Questie, `yes`
// on Classic Era and `no` on Retail, and a GitHub hit `unknown` on both) and `list`.
describe("the Search view", () => {
  const TARGETS = [{ id: "era", displayName: "Classic Era" }, { id: "retail", displayName: "Retail" }]
  const SEARCH_NOW = Date.parse("2026-09-03T00:00:00Z")
  const all = () => M.reduceSearch(fixture("search-all"))
  const rows = (extra) => M.searchRows(Object.assign({ rows: all().rows, filter: "", statusTargets: TARGETS, lists: null, nowMs: SEARCH_NOW }, extra || {}))
  // `[title, meta, chips, action, the cursored row's actions]`.
  const pick = (r) => [r.title, r.meta, r.chips.map((c) => c.text), r.action, r.actions.map((a) => a.name)]

  test("a result keeps its summary, author, age and popularity", () => {
    const skada = M.reduceSearch(fixture("search")).rows.find((r) => r.ref === "gh:Skada-Damage-Meter/Skada")
    expect([skada.summary, skada.author, skada.updatedAt, skada.stars, skada.hints])
      .toEqual(["A modular damage meter for World of Warcraft", "Skada-Damage-Meter", "2026-09-01T00:00:00Z", 412, { retail: "unknown" }])
    const [questie, extras] = all().rows
    expect([questie.name, questie.source, questie.hints]).toEqual(["Questie", "catalog", { era: "yes", retail: "no" }])
    expect([extras.name, extras.source, extras.hints]).toEqual(["QuestieExtras", "github", { era: "unknown", retail: "unknown" }])
  })

  test("each row says, in words, what fits the scope's client, or how many clients under All", () => {
    const cases = [
      ["era", "", [
        ["Questie", "Works on Classic Era · GitHub", ["checked by omaddons"], "install", ["install"]],
        ["QuestieExtras", "Not known yet for Classic Era · GitHub · 12 stars · updated 2 days ago · by someone", [], "check", ["enter"]]]],
      ["retail", "", [
        ["Questie", "Not made for Retail · GitHub", ["checked by omaddons"], "", []],
        ["QuestieExtras", "Not known yet for Retail · GitHub · 12 stars · updated 2 days ago · by someone", [], "check", ["enter"]]]],
      ["all", "", [
        ["Questie", "Works on 1 of 2 clients · GitHub", ["checked by omaddons"], "install", ["install"]],
        ["QuestieExtras", "Not known yet where it works · GitHub · 12 stars · updated 2 days ago · by someone", [], "check", ["enter"]]]],
    ]
    for (const [name, , expected] of cases) {
      const got = rows({ filter: name === "all" ? "" : name }).map(pick)
      expect([name, got]).toEqual([name, expected])
    }
    // No verdict glyph (omad-8c50i.47): the verdict's words lead each meta line.
    const lead = (r) => r.meta.split(" · ")[0]
    expect(rows({ filter: "era" }).map(lead)).toEqual(["Works on Classic Era", "Not known yet for Classic Era"])
    expect(lead(rows({ filter: "retail" })[0])).toBe("Not made for Retail")
    expect(rows({ filter: "" }).map(lead)).toEqual(["Works on 1 of 2 clients", "Not known yet where it works"])
    expect(["era", "retail", ""].flatMap((filter) => rows({ filter })).filter((r) => "glyph" in r).map((r) => r.title)).toEqual([])
    // A pasted link's row says what it is in its title.
    const link = M.searchRows({ link: { source: "github", text: "https://github.com/o/foo" } })[0]
    expect([link.title, "glyph" in link]).toEqual(["Install from GitHub", false])
    // The summary is its own line; a hit without one has none.
    expect(M.searchRows({ rows: M.reduceSearch(fixture("search")).rows, filter: "retail", statusTargets: TARGETS, nowMs: SEARCH_NOW })
      .map((r) => r.detail)).toEqual(["", "", "A modular damage meter for World of Warcraft"])
    // One client on this computer: its own words, also under All.
    expect(rows({ statusTargets: [TARGETS[1]] })[0].meta.split(" · ")[0]).toBe("Not made for Retail")
    // Two clients it works on, and one it probably does.
    const three = TARGETS.concat([{ id: "forever", displayName: "WoW: Forever" }, { id: "anniversary", displayName: "Anniversary" }])
    const mixed = Object.assign({}, all().rows[0], { hints: { era: "yes", retail: "yes", forever: "likely", anniversary: "no" } })
    expect(M.searchRows({ rows: [mixed], statusTargets: three, nowMs: SEARCH_NOW })[0].meta.split(" · ")[0])
      .toBe("Works on 2 of 4 clients, probably on 1 more")
  })

  // bmcx.6: a result nobody has evidence for offers no install, only its page; one with
  // evidence installs only where its hint allows; `i` says why it installs nothing.
  test("install only where a hint allows, and say why everywhere else", () => {
    const [questie, extras] = rows()
    expect(questie.targets.map((t) => [t.id, t.words, t.eligible])).toEqual([
      ["era", "Works on Classic Era", true], ["retail", "Not made for Retail", false]])
    expect(extras.targets.every((t) => !t.eligible)).toBe(true)
    expect([extras.action, extras.actions.map((a) => a.tooltip)]).toEqual(["check", ["Check where it works (Enter)"]])
    expect(extras.note).toBe("Not known yet where it works: Enter opens its page, which checks.")
    expect(rows({ filter: "retail" })[0].note).toBe("Not made for Retail: nothing to install there.")
    expect(questie.actions[0].tooltip).toBe("Install (i)")
    // A missing client is never offered.
    const gone = TARGETS.concat([{ id: "classic", displayName: "Classic", missing: true }])
    expect(rows({ statusTargets: gone })[0].targets.map((t) => t.id)).toEqual(["era", "retail"])
  })

  // The installed marker, from `list -v`: a record of the same ref, or of the same name
  // ignoring case; a client that has it is never offered for an install.
  test("installed: by ref or by name, with its version on the scope's client", () => {
    const lists = M.reduceList(fixture("list"))
    const byName = Object.assign({}, all().rows[0], { name: "foo", ref: "wowi:1", hints: { era: "yes", retail: "yes" } })
    const byRef = Object.assign({}, all().rows[0], { name: "Something else", ref: "gh:o/baz", hints: { era: "yes", retail: "likely" } })
    const nowhere = Object.assign({}, all().rows[0], { name: "Questie", ref: "gh:Questie/Questie" })
    expect(M.installedOf(byName, lists)).toEqual([{ id: "era", version: "v1" }, { id: "retail", version: "v1" }])
    expect(M.installedOf(byRef, lists)).toEqual([{ id: "retail", version: "v1" }])
    expect(M.installedOf(nowhere, lists)).toEqual([])
    // On each client, its first addon with the ref or the name, in the list's order,
    // looked up once per page of results (1n2p.38).
    const twice = { targets: [{ id: "retail", addons: [
      { name: "Other", ref: "gh:o/x", version: "v0" },
      { name: "FOO", ref: "gh:o/foo-fork", version: "v1" },
      { name: "Third", ref: "gh:o/foo", version: "v2" },
      { name: "foo", ref: "gh:o/foo", version: "v3" }
    ] }] }
    expect(M.installedOf({ name: "Foo", ref: "gh:o/foo" }, twice)).toEqual([{ id: "retail", version: "v1" }])
    expect(M.installedOf({ name: "Nope", ref: "gh:o/foo" }, twice)).toEqual([{ id: "retail", version: "v2" }])
    expect(M.installedOf({ name: "", ref: "" }, twice)).toEqual([])
    const shown = (filter) => M.searchRows({ rows: [byName, byRef, nowhere], filter, statusTargets: TARGETS, lists, nowMs: SEARCH_NOW })
    // (All three are copies of Questie, a catalog hit: the catalog's chip comes second.)
    expect(shown("retail").map((r) => [r.chips.map((c) => c.text), r.action, r.note])).toEqual([
      [["installed v1", "checked by omaddons"], "", "Already installed on Retail."],
      [["installed v1", "checked by omaddons"], "", "Already installed on Retail."],
      [["checked by omaddons"], "", "Not made for Retail: nothing to install there."]])
    expect(shown("").map((r) => [r.meta.split(" · ")[0], r.chips.map((c) => c.text), r.action, r.note])).toEqual([
      ["Works on 2 of 2 clients", ["installed on Classic Era and Retail", "checked by omaddons"], "", "Already installed where it works."],
      ["Works on 1 of 2 clients, probably on 1 more", ["installed on Retail", "checked by omaddons"], "install", ""],
      ["Works on 1 of 2 clients", ["checked by omaddons"], "install", ""]])
    expect(shown("")[1].targets.map((t) => [t.id, t.words, t.eligible])).toEqual([
      ["era", "Works on Classic Era", true], ["retail", "Already on Retail", false]])
    // Three clients or more are counted.
    const three = TARGETS.concat([{ id: "forever", displayName: "WoW: Forever" }])
    const everywhere = { targets: lists.targets.concat([{ id: "forever", key: "k", addons: [{ name: "Foo", ref: "gh:o/foo", version: "v1" }] }]) }
    expect(M.searchRows({ rows: [byName], statusTargets: three, lists: everywhere, nowMs: SEARCH_NOW })[0].chips[0].text).toBe("installed on 3 clients")
  })

  // A pasted ref or link is one row whose page resolves it; other text never is.
  test("refs and links from the hosts omaddons reads become one row; other text is searched", () => {
    const links = [
      ["https://github.com/WeakAuras/WeakAuras2", "github"],
      ["https://www.github.com/WeakAuras/WeakAuras2/releases/tag/5.19.2", "github"],
      ["https://www.wowinterface.com/downloads/info7032-TomTom.html", "wowi"],
      ["https://cdn.wowinterface.com/downloads/getfile.php?id=7032&aid=1", "wowi"],
      ["https://tukui.org/elvui", "tukui"],
      ["https://www.wowace.com/projects/bug-grabber", "wowace"],
      ["https://repos.wowace.com/wow/bug-grabber/tags/v12.1.1/", "wowace"],
      ["  gh:tullamods/OmniCC  ", "github"],
      // A paste's trailing newline is no part of it.
      ["https://github.com/o/r\n", "github"],
      ["wowi:7032", "wowi"],
      ["tukui:elvui", "tukui"],
      ["wowace:bug-grabber#r152", "wowace"],
      ["git:https://codeberg.org/o/r#main", "git"],
      ["url:https://github.com/o/r/releases/download/v1/x.zip", "url"],
    ]
    for (const [text, source] of links) expect([text, M.searchLink(text)]).toEqual([text, { source, text: text.trim() }])
    const words = ["weak auras", "dbm", "https://github.com/WeakAuras", "https://github.com", "http://github.com/o/r",
      "https://evil.example/o/r", "https://user@github.com/o/r", "https://github.com:8080/o/r", "https://github.com/o/r x",
      "https://github.com/o/r\nrm -rf ~", "https://github.com/o/r\u0007", "gh:owner", "gh:o/r/x", "GH:o/r", "wowi:abc", "url:http://github.com/x.zip", "git:codeberg.org/o/r",
      "javascript:alert(1)", "file:///etc/passwd", "cf:12345", "https://www.curseforge.com/wow/addons/details", "",
      "https://github.com/o/" + "r".repeat(600)]
    for (const text of words) expect([text, M.searchLink(text)]).toEqual([text, null])
    const [row] = M.searchRows({ link: M.searchLink("https://tukui.org/elvui"), rows: all().rows, statusTargets: TARGETS })
    expect([row.kind, row.title, row.meta, row.link, row.ref, row.action, row.actions.map((a) => a.tooltip)])
      .toEqual(["link", "Install from Tukui", "https://tukui.org/elvui", "https://tukui.org/elvui", "", "open", ["See where it works, then install (Enter)"]])
    expect(M.searchRows({ link: M.searchLink("gh:o/r"), rows: all().rows, statusTargets: TARGETS }).length).toBe(1)
  })

  test("typing searches from three characters, never a link", () => {
    expect([M.SEARCH_DEBOUNCE_MS, M.SEARCH_MIN_CHARS]).toEqual([400, 3])
    const cases = [["", false], ["ab", false], ["  ab  ", false], ["abc", true], ["weak auras", true], ["gh:o/r", false],
      ["https://github.com/o/r", false], ["https://github.com/o", true]]
    for (const [text, live] of cases) expect([text, M.searchesLive(text)]).toEqual([text, live])
  })

  // The view's states (design doc §7): the last query's rows stay under "Searching…"
  // while the next runs, with none of their notices; Try again where asking again helps.
  test("a newer query keeps the rows it replaces, and skipped sources say whether to retry", () => {
    const answer = { rows: [{ name: "DBM" }], selection: { query: "dbm", target: "" }, query: "dbm",
      skipped: [{ source: "wowi", reason: "no_index" }, { source: "github", reason: "rate_limited", reset_at: "2100-01-01T18:02:00Z" },
        { source: "tukui", reason: "disabled" }] }
    const state = (query, reading) => M.viewState("search", { service: { targets: [], search: answer, reading, outcomes: {} }, filter: "", query, rows: 1, nowMs: NOW })
    const kept = state("dbm bigwigs", ["search"])
    expect([kept.state, kept.refreshing, kept.notices]).toEqual(["rows", true, []])
    expect(M.refreshingText(kept.view)).toBe("Searching…")
    // Never "Updating…", a pending update's verb (omad-8c50i.33).
    expect(M.refreshingText("updates")).toBe("Refreshing…")
    expect(M.refreshingText("installed")).toBe("Refreshing…")
    expect(M.refreshingText("search")).toBe("Searching…")
    const own = state("dbm", [])
    expect(own.notices.map((n) => [n.sentence.replace(/until \d\d:\d\d/, "until HH:MM"), n.action ? n.action.text : null])).toEqual([
      ["WoWInterface couldn't be searched.", "Try again"],
      ["GitHub couldn't be searched: it asked to wait until HH:MM.", null],
      ["Tukui couldn't be searched: turned off.", null]])
  })
})

// Search with an empty box (1n2p.26): the built-in catalog for the scope, over the
// envelopes `search --catalog` (All) and `search --catalog -t era` write on a retail and
// Classic Era home.
describe("the Search view's catalog", () => {
  const TARGETS = [{ id: "era", displayName: "Classic Era" }, { id: "retail", displayName: "Retail" }]
  const catalog = (name) => M.reduceSearch(fixture(name)).rows
  const rows = (name, filter, lists) => M.catalogRows({ rows: catalog(name), filter, statusTargets: TARGETS, lists: lists || null, nowMs: NOW })

  test("one local read per scope, asking no source", () => {
    expect(M.catalogRequest("")).toEqual({ template: "catalog", slots: {} })
    expect(M.catalogRequest("era")).toEqual({ template: "catalog_target", slots: { target: "era" } })
    for (const [template, slots] of [["catalog", {}], ["catalog_target", { target: "era" }]]) {
      expect(M.COMMANDS[template].lane).toBe("local")
      const built = M.buildArgv(template, slots, opts()).argv
      expect([template, built.indexOf("--catalog") > 0, built.includes("--progress")]).toEqual([template, true, false])
    }
  })

  test("every entry that fits, by name, each with its verdict; the scope's own builds", () => {
    const all = rows("search-catalog", "")
    const names = all.map((r) => r.name)
    expect(names.length).toBeGreaterThan(40)
    expect([...names].sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()))).toEqual(names)
    const questie = all.find((r) => r.name === "Questie")
    // No catalog chip: the view's header says every row is the catalog's.
    expect([questie.meta.split(" · ")[0], questie.action, questie.chips.map((c) => c.text)])
      .toEqual(["Works on 1 of 2 clients", "install", []])
    // One client: only what may load there, each in its words; BugGrabber is its build.
    const era = rows("search-catalog-era", "era")
    expect(era.map((r) => r.targets.find((t) => t.id === "era").hint)).not.toContain("no")
    expect(era.find((r) => r.name === "Questie").meta.split(" · ")[0]).toBe("Works on Classic Era")
    expect(era.find((r) => r.name === "BugGrabber").ref).toBe("wowace:bug-grabber")
  })

  test("what is installed here comes last, each part kept in name order", () => {
    const lists = { targets: [{ id: "era", key: "k", addons: [{ name: "Questie", ref: "gh:Questie/Questie", version: "11.0" }] }] }
    const era = rows("search-catalog-era", "era", lists)
    const last = era[era.length - 1]
    expect([last.name, last.installed, last.chips[0].text, last.action]).toEqual(["Questie", true, "installed 11.0", ""])
    const rest = era.slice(0, -1).map((r) => r.name)
    expect(rest.every((n) => n !== "Questie")).toBe(true)
    expect([...rest].sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()))).toEqual(rest)
    // Under All it is installed only where nothing is left to install: Questie works on
    // Classic Era alone, which has it.
    expect(rows("search-catalog", "", lists).slice(-1)[0].name).toBe("Questie")
  })

  test("an empty box shows the catalog's rows, or what to type, never a search's state", () => {
    const service = { targets: [], reading: ["search"], outcomes: { search: "failed" },
      search: { rows: [], skipped: [{ source: "wowi", reason: "no_index" }], selection: { query: "dbm", target: "" } } }
    const shown = M.viewState("search", { service, filter: "", query: "", rows: 12, nowMs: NOW })
    expect([shown.state, shown.refreshing, shown.notices, shown.sentence]).toEqual(["rows", false, [], ""])
    const none = M.viewState("search", { service, filter: "", query: "", rows: 0, nowMs: NOW })
    expect([none.state, none.sentence]).toEqual(["empty", "Type a name, or paste a link from GitHub, WoWInterface, Tukui or WowAce."])
  })
})

// ---------------------------------------------------------------- skipped releases (RG-36)

describe("skipped releases (RG-36)", () => {
  test("after an undo, the release it left is a skipped row, never an update", () => {
    const lists = M.reduceList(fixture("skip-undone-list"))
    const foo = lists.targets[0].addons[0]
    expect([foo.status, foo.skipped, foo.updateAvailable, foo.latest, foo.latestReleaseId, foo.latestRevision, foo.skippedReleases])
      .toEqual(["skipped_release", true, false, "v2", "gh:o/foo@v2", null, [{ version: "v2", origin: "undo" }]])
    const status = M.reduceStatus(fixture("skip-undone-status"), NOW)
    expect([status.targets[0].updates.available, status.targets[0].updates.skipped]).toEqual([0, 1])
    const rows = M.updateRows(lists, "retail", status.targets)
    expect(rows.map((r) => [r.name, r.kind, r.meta])).toEqual([["Foo", "skipped", "Skipped v2 · v1 stays until the next release"]])
    expect(M.rowAction(rows[0], "skip")).toEqual({ template: "unskip_release", label: "Offer Foo v2 again",
      slots: { target: "retail", addon: "Foo", release_id: "gh:o/foo@v2" } })
  })

  test("offered again, it is an update row whose Skip names the same release", () => {
    const status = M.reduceStatus(fixture("skip-offered-status"), NOW)
    expect([status.targets[0].updates.available, status.targets[0].updates.skipped]).toEqual([1, 0])
    const rows = M.updateRows(M.reduceList(fixture("skip-offered-list")), "retail", status.targets)
    expect(rows.map((r) => [r.name, r.kind])).toEqual([["Foo", "update"]])
    expect(M.rowAction(rows[0], "skip")).toEqual({ template: "skip_release", label: "Skip Foo v2",
      slots: { target: "retail", addon: "Foo", release_id: "gh:o/foo@v2" } })
    // Skipped by hand, the mark says so.
    const skipped = M.reduceList(fixture("skip-skipped-list")).targets[0].addons[0]
    expect([skipped.skipped, skipped.skippedReleases]).toEqual([true, [{ version: "v2", origin: "manual" }]])
  })

  test("a re-tag's row names its revision, and its Skip takes it", () => {
    const rows = M.updateRows(M.reduceList(fixture("skip-rev-list")), "retail", [])
    expect(rows.map((r) => [r.kind, r.latestReleaseId, r.latestRevision])).toEqual([["update", "wowace:bug-grabber@v12.1.1", 1402]])
    const action = M.rowAction(rows[0], "skip")
    expect([action.template, action.slots.release_id, action.slots.revision])
      .toEqual(["skip_release_rev", "wowace:bug-grabber@v12.1.1", "1402"])
    const decision = M.previewDecision({ mode: "confirm", path: "skip", context: CONTEXT, targets: [] }, fixture("skip-rev-skip-preview"))
    expect([decision.kind, decision.sheet.lead]).toEqual(["dialog", "This skips BugGrabber v12.1.1 on retail, so updates pass it over."])
  })

  test("the plan sheets say which release is skipped or offered again, and run its plan", () => {
    const targets = M.reduceStatus(fixture("skip-undone-status"), NOW).targets
    const sheetOf = (path, name) => {
      const env = fixture(name)
      const decision = M.previewDecision({ mode: "confirm", path: path, context: CONTEXT, targets: targets }, env)
      // Always the sheet, never applied with no question; its Yes is the preview's plan.
      expect([name, decision.kind, decision.plan.planId]).toEqual([name, "dialog", env.data.plan_id])
      return decision.sheet
    }
    const skip = sheetOf("skip", "skip-skip-preview")
    expect([skip.title, skip.lead, skip.items, skip.named.map((i) => i.text), skip.confirmLabel]).toEqual(["Skip this release of Foo on Retail?",
      "This skips Foo v2 on Retail, so updates pass it over.", [], ["Foo v2 (skipped)"], "Skip it"])
    const offer = sheetOf("unskip", "skip-unskip-preview")
    expect([offer.title, offer.lead, offer.items, offer.named.map((i) => i.text), offer.confirmLabel]).toEqual([
      "Offer Foo's skipped release again on Retail?", "This offers Foo v2 on Retail again.", [], ["Foo v2 (offered again)"], "Offer again"])
    // No sheet ever shows a command line.
    for (const s of [skip, offer]) expect(M.dialogText(s)).not.toMatch(/omaddons |--/)
  })
})

// omad-8c50i.59: a catalog name with a build per client family (BugGrabber: its modern
// build, and r152 for a 3.3.5a client) is installed, judged and versioned on each client
// by that client's own build, from search's and info's `builds`, over the scenes the
// binary wrote on a retail and a 3.3.5a home.
describe("a build per client family (omad-8c50i.59)", () => {
  const MODERN = "wowace:bug-grabber"
  const R152 = "wowace:bug-grabber#r152"
  const CHOOSE = "Choose a version to install (v)"
  const HERE = "Install here (i)"
  const clients = () => M.reduceStatus(fixture("status-variants"), NOW).targets
  // BugGrabber's result in the binary's catalog, its `builds` replaced (undefined: none
  // sent, as an older binary).
  const result = (builds) => {
    const env = fixture("search-catalog-variants")
    const r = env.data.results.find((x) => x.name === "BugGrabber")
    if (builds === undefined) delete r.builds
    else r.builds = builds
    return M.reduceSearch(env).rows.find((x) => x.name === "BugGrabber")
  }

  test.each([
    ["a map", { retail: MODERN, wotlk: R152 }, { retail: MODERN, wotlk: R152 }],
    ["null", null, null],
    ["missing (an older binary)", undefined, null],
    ["a string", "x", null],
    ["a list", [MODERN], null],
    ["a bad entry", { wotlk: 5, retail: MODERN }, { retail: MODERN }],
    ["all bad", { wotlk: "" }, null],
  ])("reduceSearch keeps builds: %s", (_, builds, kept) => {
    expect(result(builds).builds).toEqual(kept)
  })

  test("the binary's catalog: BugGrabber's builds by client, every other result's null", () => {
    const rows = M.reduceSearch(fixture("search-catalog-variants")).rows
    expect(rows.find((r) => r.name === "BugGrabber").builds).toEqual({ retail: MODERN, wotlk: R152 })
    expect(rows.filter((r) => r.name !== "BugGrabber" && r.builds !== null).map((r) => r.name)).toEqual([])
  })

  test("targetsFor gives each client its own build, else the result's ref", () => {
    const at = (r, lists) => M.installTargets(r, clients(), lists).map((t) => [t.id, t.ref, t.installed, t.eligible])
    expect(at(result({ retail: MODERN, wotlk: R152 }))).toEqual([["retail", MODERN, false, true], ["wotlk", R152, false, true]])
    expect(at(result(null))).toEqual([["retail", MODERN, false, true], ["wotlk", MODERN, false, true]])
    expect(at(result({ wotlk: R152 }))).toEqual([["retail", MODERN, false, true], ["wotlk", R152, false, true]])
    // A build for a client this computer does not have is no target.
    expect(at(result({ wotlk: R152, tbc: "wowace:bug-grabber#r99" })).map((t) => t[0])).toEqual(["retail", "wotlk"])
    // Installed on each, by its own build: never eligible, whatever its ref.
    expect(at(result({ retail: MODERN, wotlk: R152 }), M.reduceList(fixture("list-variants"))))
      .toEqual([["retail", MODERN, true, false], ["wotlk", R152, true, false]])
  })

  test.each([
    ["a map", { retail: { ref: MODERN, compat: "likely" }, wotlk: { ref: R152, compat: "declared" } },
      { retail: { ref: MODERN, compat: "likely" }, wotlk: { ref: R152, compat: "declared" } }],
    ["null", null, null],
    ["missing (an older binary)", undefined, null],
    ["a string", "x", null],
    ["a list", [{ ref: R152 }], null],
    ["a bad entry", { wotlk: { ref: 5, compat: "likely" }, retail: { ref: MODERN, compat: "likely" } }, { retail: { ref: MODERN, compat: "likely" } }],
    ["an entry that is no object", { wotlk: R152 }, null],
    ["a word COMPAT_WORDS does not know", { wotlk: { ref: R152, compat: "maybe" } }, { wotlk: { ref: R152, compat: "" } }],
    ["a build the CLI could not read", { wotlk: { ref: R152, compat: null } }, { wotlk: { ref: R152, compat: "" } }],
    ["all bad", { wotlk: { ref: "" } }, null],
  ])("reduceInfo keeps builds: %s", (_, builds, kept) => {
    const env = fixture("info-variants")
    if (builds === undefined) delete env.data.builds
    else env.data.builds = builds
    expect(M.reduceInfo(env).builds).toEqual(kept)
  })

  // The binary's list with only `keep`'s client holding BugGrabber.
  const holding = (keep) => {
    const lists = M.reduceList(fixture("list-variants"))
    lists.targets.forEach((t) => { if (t.id !== keep) t.addons = [] })
    return lists
  }
  // An update of BugGrabber on the 3.3.5a client that stands (History's versions scene,
  // moved there).
  const undoOnWotlk = () => {
    const h = M.reduceHistory(fixture("versions-history"))
    h.entries.forEach((e) => {
      e.targets = [{ id: "wotlk", key: "" }]
      e.items.forEach((item) => { item.addon = "BugGrabber" })
    })
    return h
  }
  const noBuilds = () => {
    const env = fixture("info-variants")
    delete env.data.builds
    return M.reduceInfo(env)
  }
  const pageOf = (info, extra) => M.addonPage(Object.assign({ name: "BugGrabber", ref: info ? info.ref : MODERN, lists: { targets: [] },
    info: info, errors: null, statusTargets: clients(), nowMs: NOW }, extra || {}))
  const NOT = "not installed · "

  test.each([
    // [case, page, extra input, client, [meta, actions with tooltips, the line's ref]]
    ["modern page, 3.3.5a", "info-variants", {}, "wotlk", [NOT + "probably works here", [["install", HERE]], R152]],
    ["modern page, modern", "info-variants", {}, "retail", [NOT + "probably works here", [["install", HERE], ["versions", CHOOSE]], MODERN]],
    ["r152 page, modern", "info-variants-r152", {}, "retail", [NOT + "probably works here", [["install", HERE], ["versions", CHOOSE]], MODERN]],
    ["r152 page, 3.3.5a", "info-variants-r152", {}, "wotlk", [NOT + "probably works here", [["install", HERE]], R152]],
    ["read in flight", null, { reading: true }, "wotlk", ["not installed", [], MODERN]],
    ["read failed", null, { failed: "fetch_failed" }, "wotlk", ["not installed", [], MODERN]],
    ["no builds: as omad-8c50i.49 leaves it, 3.3.5a", "none", {}, "wotlk", [NOT + "not made for this client", [], MODERN]],
    ["no builds: as omad-8c50i.49 leaves it, modern", "none", {}, "retail", [NOT + "probably works here", [["install", HERE], ["versions", CHOOSE]], MODERN]],
  ])("a line without the addon, %s", (_, which, extra, client, want) => {
    const info = which === null ? null : which === "none" ? noBuilds() : M.reduceInfo(fixture(which))
    const line = pageOf(info, extra).clients.find((c) => c.target === client)
    expect([line.meta, line.actions.map((a) => [a.name, a.tooltip]), line.ref]).toEqual(want)
    expect(line.primary).toBe(want[1].length && want[1][0][0] === "install" ? "install" : "")
  })

  // A build the CLI could not read (its compat null, as offline with nothing remembered)
  // gives its line no verdict, never the other build's: unless it is the page's own ref,
  // whose newest release `latest.compat` judges as before.
  test.each([
    ["another build, on the modern page", "info-variants", "wotlk", ["not installed", [], R152]],
    ["the page's own build, on the modern page", "info-variants", "retail", [NOT + "probably works here", [["install", HERE], ["versions", CHOOSE]], MODERN]],
    ["another build, on the r152 page", "info-variants-r152", "retail", ["not installed", [], MODERN]],
    ["the page's own build, on the r152 page", "info-variants-r152", "wotlk", [NOT + "probably works here", [["install", HERE]], R152]],
  ])("a build the CLI could not read: %s", (_, which, client, want) => {
    const env = fixture(which)
    env.data.builds[client].compat = null
    const line = pageOf(M.reduceInfo(env)).clients.find((c) => c.target === client)
    expect([line.meta, line.actions.map((a) => [a.name, a.tooltip]), line.ref]).toEqual(want)
  })

  test.each([
    // [case, page, the client holding it, History, the line's last action]
    ["r152 on the 3.3.5a client, on the modern page", "info-variants", "wotlk", null, ["remove", "Remove (x)"]],
    ["r152 with an update to undo there", "info-variants", "wotlk", "undo", ["versions", "Versions (v)"]],
    ["the modern build on retail, on the r152 page", "info-variants-r152", "retail", null, ["versions", "Versions (v)"]],
    ["r152 on the 3.3.5a client, on its own page", "info-variants-r152", "wotlk", null, ["remove", "Remove (x)"]],
  ])("an installed line, %s", (_, which, client, history, last) => {
    const info = M.reduceInfo(fixture(which))
    const p = pageOf(info, { lists: holding(client), history: history ? undoOnWotlk() : null })
    const line = p.clients.find((c) => c.target === client)
    expect([line.installed, line.ref]).toEqual([true, client === "wotlk" ? R152 : MODERN])
    expect(line.actions.map((a) => [a.name, a.tooltip]).slice(-1)[0]).toEqual(last)
    // The other client's line: not installed, by its own build.
    const other = p.clients.find((c) => c.target !== client)
    expect([other.installed, other.ref]).toEqual([false, client === "wotlk" ? MODERN : R152])
    // The page keeps the ref it was opened with.
    expect(p.ref).toBe(info.ref)
  })

  test("Versions on another build's line read and install that build", () => {
    const releases = M.reduceInfo(fixture("info-releases-modern"))
    const read = (ref) => ({ selection: { ref: ref }, data: releases, failed: "" })
    const info = M.reduceInfo(fixture("info-variants-r152"))
    const p = pageOf(info, { versionsFor: "retail", releasesRead: read(MODERN) })
    expect([p.ref, p.versions.state, p.versions.client]).toEqual([R152, "", "Retail"])
    expect(p.versions.lines.map((l) => [l.title, l.meta.split(" · ").slice(-1)[0], l.request ? l.request.slots : null]))
      .toEqual(releases.releases.map((r) => [r.version, "probably works here", { target: "retail", version: r.version, ref: MODERN }]))
    // A read of the page's own ref is not this line's: it stays reading.
    expect(pageOf(info, { versionsFor: "retail", releasesRead: read(R152) }).versions.state).toBe("reading")
    // On the modern page the line's build is the page's ref: as omad-8c50i.49 leaves it.
    const modern = pageOf(M.reduceInfo(fixture("info-variants")), { versionsFor: "retail", releasesRead: read(MODERN) })
    expect(modern.versions.lines.map((l) => l.request ? l.request.slots.ref : null)).toEqual(releases.releases.map(() => MODERN))
  })
})

// omad-8c50i.47: no list row draws a state glyph, so no row model carries one. Every row
// builder, over every fixture of the read it takes (by the envelope's command). Issues'
// rows keep theirs, which only the problem page's alert line reads.
describe("no list row model carries a glyph", () => {
  const ALL = fs.readdirSync(FIXTURES).filter((f) => f.endsWith(".json")).map((f) => f.slice(0, -5))
  const of = (command) => ALL.filter((name) => {
    const env = fixture(name)
    return env && env.command === command && env.ok === true && env.data
  })
  const TARGETS = M.reduceStatus(fixture("status-updates"), NOW).targets
  // [builder, fixture, rows]: every row a builder gives for one fixture.
  const sweep = () => {
    const out = []
    for (const name of of("list")) {
      const lists = M.reduceList(fixture(name))
      out.push(["updateRows", name, M.updateRows(lists, "", TARGETS)])
      out.push(["installedRows", name, M.installedRows(lists, "", TARGETS)])
      for (const r of M.installedRows(lists, "", TARGETS)) {
        const page = M.addonPage({ name: r.name, ref: r.ref, lists, info: null, errors: null, statusTargets: TARGETS, nowMs: NOW,
          versionsFor: r.target, releasesRead: null })
        out.push(["addonPage.clients", name + " " + r.name, page.clients])
        out.push(["addonPage.versions.lines", name + " " + r.name, page.versions.lines])
      }
    }
    for (const name of of("search")) {
      const rows = M.reduceSearch(fixture(name)).rows
      out.push(["searchRows", name, M.searchRows({ rows, statusTargets: TARGETS, nowMs: NOW })])
      out.push(["catalogRows", name, M.catalogRows({ rows, filter: "", statusTargets: TARGETS, lists: null, nowMs: NOW })])
    }
    out.push(["searchRows", "a pasted link", M.searchRows({ link: { source: "github", text: "https://github.com/o/foo" } })])
    for (const name of of("errors")) {
      out.push(["errorRows", name, M.errorRows(M.errorSections(M.reduceErrors(fixture(name)), TARGETS, "", NOW))])
    }
    for (const name of of("backup list")) {
      out.push(["backupSections", name, [].concat(...M.backupSections(M.reduceBackups(fixture(name)), "", NOW, TARGETS).map((s) => s.rows))])
    }
    for (const name of of("history")) {
      out.push(["historyRows", name, M.historyRows(M.reduceHistory(fixture(name)), "", TARGETS, { nowMs: NOW })])
    }
    return out
  }

  test("every builder, over every fixture it reads", () => {
    const swept = sweep()
    // Each builder gave rows from some fixture, so the sweep looked at something.
    const builders = ["updateRows", "installedRows", "addonPage.clients", "addonPage.versions.lines", "searchRows", "catalogRows",
      "errorRows", "backupSections", "historyRows"]
    for (const b of builders) expect([b, swept.some(([builder, , rows]) => builder === b && rows.length > 0)]).toEqual([b, true])
    const carrying = []
    for (const [builder, name, rows] of swept) {
      for (const row of rows) if (row && typeof row === "object" && "glyph" in row) carrying.push([builder, name, row.key || row.name || row.title])
    }
    expect(carrying).toEqual([])
  })

  test("Issues' rows keep theirs, for the problem page", () => {
    const status = M.reduceStatus(fixture("status-attention"), NOW)
    const rows = M.issueRows(M.issueSections(status.targets, status.warnings || [], "", status.issues || [], status.commands || []))
    expect(rows.length).toBeGreaterThan(0)
    expect(rows.every((r) => typeof r.glyph === "number" && r.glyph > 0)).toBe(true)
  })
})

// omad-8c50i.50: what the open panel shows, which a change reads again (Service.freshen):
// a view's reads, its pages' by the kind PanelView.push gives them, a sheet's; and the
// list whatever the view.
describe("shownReads: what the panel shows", () => {
  const cases = [
    ["updates", [], [], ["list"]],
    ["installed", [], [], ["list"]],
    ["search", [], [], ["list"]],
    ["search", ["addon"], [], ["errors", "history", "list"]],
    ["search", ["addon", "error"], [], ["errors", "history", "list"]],
    ["search", ["addon", "addon"], [], ["errors", "history", "list"]],
    ["history", [], [], ["history", "list"]],
    ["history", ["change", "addon"], [], ["errors", "history", "list"]],
    ["errors", ["error"], [], ["errors", "list"]],
    ["backups", ["backup"], [], ["backups", "list"]],
    ["issues", ["problem"], [], ["list"]],
    ["issues", [], ["restore"], ["backups", "list"]],
    ["installed", ["addclient"], [], ["list"]],
    ["settings", [], [], ["list"]],
    ["search", [""], [], ["list"]],
    ["search", [undefined], [], ["list"]],
    ["search", null, undefined, ["list"]],
  ]
  for (const [view, pages, sheets, expected] of cases) {
    test(`${view} under ${JSON.stringify(pages)}, ${JSON.stringify(sheets)}: ${expected.join(", ")}`, () => {
      expect(M.shownReads(view, pages, sheets)).toEqual(expected)
    })
  }

  // A view, or a page kind the frame pushes, with no row would show what a change leaves
  // stale: every view and every kind in the source has one, and every push names its kind.
  test("every view and every pushed page has a row", () => {
    for (const view of M.VIEWS) expect(Object.keys(M.SHOWN_READS.views)).toContain(view)
    const root = path.join(__dirname, "..")
    const files = ["PanelView.qml"].concat(fs.readdirSync(path.join(root, "views")).filter((f) => f.endsWith(".qml"))
      .map((f) => path.join("views", f)))
    const pushes = []
    for (const file of files) {
      const text = fs.readFileSync(path.join(root, file), "utf8")
      for (const m of text.matchAll(/\bpush\(\{([\s\S]*?)"props"/g)) pushes.push([file, m[1]])
    }
    expect(pushes.length).toBeGreaterThanOrEqual(8)
    const kinds = pushes.map(([file, body]) => {
      const kind = /"kind": "([a-z]+)"/.exec(body)
      expect([file, kind ? kind[1] : null]).toEqual([file, expect.any(String)])
      return kind[1]
    })
    expect([...new Set(kinds)].sort()).toEqual(Object.keys(M.SHOWN_READS.pages).sort())
  })
})
