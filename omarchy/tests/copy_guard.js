// The words guard's checks (design doc §6.2, omad-e49b), as pure functions over a map
// of runtime file name to text, so tests/copy.test.js runs each over the real source and
// over a copy holding one planted violation. Nine rules:
//
// - qml-literal: a QML `text:`, `tooltipText:`, `placeholderText:` or `heading:` binding,
//   or the `Accessible.name:` or `Accessible.description:` a screen reader says
//   (1n2p.40), holding a string literal a player reads: two or more words, or a capital
//   letter (copy ids, keys and slot names are lowercase single words; glyphs are code
//   points).
// - model-literal: a string literal of two or more words in the model's files
//   (MODEL_FILES: Model.js and the three it is split into, omad-widget-plugin-3bcbh.1)
//   outside COPY, ERROR_WORDS, WARNING_WORDS, KEYMAP, KEY_CONTEXTS and comments. Not
//   counted: a command path (a CLI_PATHS key), and the message of a `refuse(…)` or
//   `Error(…)`, a diagnostic the widget keys by its code, as it keys the CLI's errors
//   (§6.1). KEYMAP is a word table of its own (1n2p.37): its labels and notes are the key
//   reference's and every tooltip's words, and tests/omarchy_widget.rs holds each row
//   equal to README's key table, so they live in that one checked place, never split
//   into COPY ids. KEY_CONTEXTS, the titles of that table's Where column and the key
//   reference's sections, is checked against README with it, and is one too (omad-0f54m).
// - unused-id: a COPY id no runtime file names, as a literal or under a prefix the code
//   builds ids from (`"card.action." + name`).
// - code-without-words: an error or warning code of `omaddons robot-docs errors` with no
//   ERROR_WORDS or WARNING_WORDS entry ("not met" is an entry).
// - ellipsis-label: a COPY string, or a string literal of a `.qml` file, that ends in "…"
//   without saying something is in progress (omad-8c50i.11). Only progress text ends in
//   "…", and its first word ends in "ing" ("Reading backups…", "Checking…"). On a button
//   or menu item a trailing "…" reads as text cut short. The model's runtime truncation
//   cuts with "…" too, but it is no label, and this rule does not look at it.
//
// Three more (omad-8c50i.24) read what those first two never did, each literal once, and
// never one qml-literal or model-literal already reports:
//
// - label-literal: a literal of a word under a `"label"` key (a request's label, which the
//   activity bar, the toast and Copy details show), in the model's files or a `.qml`
//   file's JavaScript, whatever its word count. Not counted: one inside a call there
//   (`"label": copy("…")` names an id), or in a word table (KEYMAP's rows).
// - model-fragment: a one-word piece of a sentence assembled in the model's files: a
//   literal joined by `+` or `+=` that starts with a capital letter or has a space at
//   either end (`"Redo " + kind + " on " + ids`). A word alone is data, not a fragment:
//   a stored setting ("On"), an environment variable's name, a severity ("P0").
// - qml-script: a string literal in the JavaScript of a `.qml` file (functions, property
//   initialisers, objects handed to a request) that a player reads: two or more words, a
//   capital first letter, or a fragment as above. Not counted there: what qml-literal
//   reads (a word binding's lines), an `import`, a `Shortcut`'s key `sequence`, an object
//   key, a SCREAMING_SNAKE constant.
//
// None of the three counts a command path, a key KEYMAP names ("Ctrl+Z", "PgDn") or the
// modifier it starts with ("Ctrl+"), or the arguments of a diagnostic (`refuse(…)`,
// `Error(…)`), of `console.warn(…)` and `console.log(…)`, or of Service's `cantRun(…)`,
// which only logs its detail.
//
// And one for the settings sheet's voice (omad-8c50i.76):
//
// - settings-semicolon: a COPY word under a `settings.` id holding ";". The sheet says one
//   thing per sentence (omad-8c50i.41, omad-8c50i.54).
//
// A finding is `{rule, file, line, value}`; its key, `rule \t file \t JSON(value)`, is
// what the allowlist (tests/copy_allowlist.txt) holds.

const WORD_PROPERTIES = ["text", "tooltipText", "placeholderText", "heading", "Accessible\\.name", "Accessible\\.description"]
// A `Shortcut`'s key sequence: Qt's key names, never words.
const SEQUENCE_PROPERTIES = ["sequence", "sequences"]
const DIAGNOSTIC_CALLS = ["refuse", "Error"]
// The calls whose arguments no player reads: the diagnostics, the console, and
// Service.cantRun, which logs its detail and says service.cant_run.
const QUIET_CALLS = DIAGNOSTIC_CALLS.concat(["warn", "log", "info", "cantRun"])
const WORD_TABLES = ["COPY", "ERROR_WORDS", "WARNING_WORDS", "KEYMAP", "KEY_CONTEXTS"]
// The model's files, lowest first (Model.js's header), and the one that holds COPY.
const MODEL_FILES = ["Words.js", "Shared.js", "View.js", "Model.js"]
const COPY_HOME = "Words.js"

// The characters after which a `/` starts a regex literal, not a division.
const REGEX_AFTER = "(,=:[!&|?{};+-*%<>~^"
const REGEX_AFTER_WORDS = ["return", "typeof", "case", "in", "of", "delete", "void"]

// Every string literal of `src` (JavaScript, or a QML expression), skipping comments and
// regex literals: `{value, line, start, end, calls}`, `line` from 1 and `calls` the names
// of the calls it is an argument of, innermost last (`Model.copy(` is "copy").
function literals(src) {
  const out = []
  const calls = []
  let i = 0
  let line = 1
  const before = () => {
    let j = i - 1
    while (j >= 0 && /\s/.test(src[j])) j--
    let k = j
    while (k >= 0 && /[A-Za-z0-9_$]/.test(src[k])) k--
    return { char: j < 0 ? "" : src[j], word: src.slice(k + 1, j + 1) }
  }
  while (i < src.length) {
    const c = src[i]
    const d = src[i + 1]
    if (c === "\n") {
      line++
      i++
    } else if (c === "/" && d === "/") {
      while (i < src.length && src[i] !== "\n") i++
    } else if (c === "/" && d === "*") {
      i += 2
      while (i < src.length && !(src[i] === "*" && src[i + 1] === "/")) {
        if (src[i] === "\n") line++
        i++
      }
      i += 2
    } else if (c === "/" && (REGEX_AFTER.includes(before().char) || before().char === "" || REGEX_AFTER_WORDS.includes(before().word))) {
      i++
      let inClass = false
      while (i < src.length && src[i] !== "\n" && (src[i] !== "/" || inClass)) {
        if (src[i] === "\\") i++
        else if (src[i] === "[") inClass = true
        else if (src[i] === "]") inClass = false
        i++
      }
      i++
      while (i < src.length && /[a-z]/.test(src[i])) i++
    } else if (c === '"' || c === "'" || c === "`") {
      const start = i
      const startLine = line
      let value = ""
      i++
      while (i < src.length && src[i] !== c) {
        if (src[i] === "\\") {
          value += src[i + 1] === "n" ? "\n" : src[i + 1]
          i += 2
          continue
        }
        if (src[i] === "\n") line++
        value += src[i]
        i++
      }
      i++
      out.push({ value, line: startLine, start, end: i, calls: calls.slice() })
    } else if (c === "(") {
      const word = before().word
      calls.push(word)
      i++
    } else if (c === ")") {
      calls.pop()
      i++
    } else {
      i++
    }
  }
  return out
}

// The words of `text`: its whitespace-separated pieces that hold a letter.
function words(text) {
  return String(text).split(/\s+/).filter((piece) => /[A-Za-z]/.test(piece)).length
}

// The span `[open, close]` of each `var NAME = {…}` table of `src` named in `names`,
// matched brace for brace outside strings and comments.
function tableSpans(src, names) {
  const spans = []
  for (const name of names) {
    // An object table (`var COPY = {`), or a list of rows (`var KEYMAP = [`).
    const brace = src.indexOf("var " + name + " = {")
    const bracket = src.indexOf("var " + name + " = [")
    const head = brace >= 0 ? brace : bracket
    if (head < 0) continue
    const opener = brace >= 0 ? "{" : "["
    const open = src.indexOf(opener, head)
    let depth = 0
    for (const token of braces(src, open, opener)) {
      depth += token.char === opener ? 1 : -1
      if (depth === 0) {
        spans.push([open, token.at])
        break
      }
    }
  }
  return spans
}

// The braces of `src` from `from` on, outside strings and comments.
function* braces(src, from, opener) {
  const open = opener || "{"
  const close = open === "[" ? "]" : "}"
  let i = from
  while (i < src.length) {
    const c = src[i]
    if (c === "/" && src[i + 1] === "/") {
      while (i < src.length && src[i] !== "\n") i++
    } else if (c === "/" && src[i + 1] === "*") {
      i = src.indexOf("*/", i + 2) + 2
      if (i < 2) return
    } else if (c === '"' || c === "'" || c === "`") {
      i++
      while (i < src.length && src[i] !== c) i += src[i] === "\\" ? 2 : 1
      i++
    } else {
      if (c === open || c === close) yield { char: c, at: i }
      i++
    }
  }
}

function inside(spans, literal) {
  return spans.some(([open, close]) => literal.start > open && literal.end <= close)
}

// A QML literal a player reads: a letter, and two words or a capital.
function qmlProse(value) {
  return /[A-Za-z]/.test(value) && (words(value) >= 2 || /[A-Z]/.test(value))
}

// Whether a binding that ends with `expr` goes on to the `next` line: brackets still open,
// an operator at its end, or one at the start of the next.
function continues(expr, next) {
  if (next === undefined) return false
  const bare = expr.replace(/"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'/g, '""').replace(/\/\/.*$/gm, "")
  const open = (bare.match(/[([{]/g) || []).length - (bare.match(/[)\]}]/g) || []).length
  return open > 0 || /[?:+,(&|]\s*$/.test(bare) || /^\s*(\?|:|\+|&&|\|\||\.)/.test(next)
}

// Each binding of `src` (a `.qml` file) to one of `properties`: `{first, last, expr}`,
// lines from 1, its expression continued over the lines it goes on to.
function bindings(src, properties) {
  const out = []
  const property = new RegExp("^\\s*(" + properties.join("|") + ")\\s*:\\s*(.*)$")
  const lines = src.split("\n")
  for (let i = 0; i < lines.length; i++) {
    const match = property.exec(lines[i])
    if (!match) continue
    let expr = match[2]
    let j = i
    while (continues(expr, lines[j + 1])) {
      j++
      expr += "\n" + lines[j]
    }
    out.push({ first: i + 1, last: j + 1, expr })
    i = j
  }
  return out
}

// Rule qml-literal over every `.qml` file of `files`.
function qmlFindings(files) {
  const out = []
  for (const name of Object.keys(files).filter((n) => n.endsWith(".qml")).sort()) {
    for (const binding of bindings(files[name], WORD_PROPERTIES)) {
      for (const literal of literals(binding.expr)) {
        if (qmlProse(literal.value)) {
          out.push({ rule: "qml-literal", file: name, line: binding.first - 1 + literal.line, value: literal.value })
        }
      }
    }
  }
  return out
}

// The first character that is no space after `literal` in `src`, and the last before it
// (`prev2` the one before that, so `+=` reads as one).
function neighbours(src, literal) {
  let i = literal.end
  while (i < src.length && /\s/.test(src[i])) i++
  let j = literal.start - 1
  while (j >= 0 && /\s/.test(src[j])) j--
  return { next: src[i] || "", prev: j >= 0 ? src[j] : "", prev2: j >= 1 ? src[j - 1] : "" }
}

// Whether `literal` is an object's key: `{ "key": …` or `, "key": …`.
function objectKey(src, literal) {
  const n = neighbours(src, literal)
  return n.next === ":" && (n.prev === "{" || n.prev === ",")
}

// The line of `src` that `at` is on.
function lineAt(src, at) {
  const end = src.indexOf("\n", at)
  return src.slice(src.lastIndexOf("\n", at - 1) + 1, end < 0 ? src.length : end)
}

// Whether `literal` is a piece of a sentence assembled with `+` or `+=`: one word, a
// capital first letter or a space at either end.
function fragment(src, literal) {
  const value = literal.value
  if (words(value) !== 1) return false
  const n = neighbours(src, literal)
  const joined = n.next === "+" || n.prev === "+" || (n.prev === "=" && n.prev2 === "+")
  return joined && (/^[A-Z]/.test(value) || /^\s|\s$/.test(value))
}

// Whether `value` is a key KEYMAP names, or the modifier one starts with ("Ctrl+").
function keyName(value, keyNames) {
  return keyNames.has(value) || (/\+$/.test(value) && [...keyNames].some((k) => k.startsWith(value)))
}

// Where the expression that starts at `from` in `src` ends: a `,` `;` or closing bracket
// at its own depth, or the end of a line it does not go on from.
function valueEnd(src, from) {
  let depth = 0
  let i = from
  while (i < src.length) {
    const c = src[i]
    if (c === "/" && src[i + 1] === "/") {
      while (i < src.length && src[i] !== "\n") i++
      continue
    }
    if (c === "/" && src[i + 1] === "*") {
      const close = src.indexOf("*/", i + 2)
      i = close < 0 ? src.length : close + 2
      continue
    }
    if (c === '"' || c === "'" || c === "`") {
      i++
      while (i < src.length && src[i] !== c) i += src[i] === "\\" ? 2 : 1
      i++
      continue
    }
    if ("([{".includes(c)) depth++
    else if (")]}".includes(c)) {
      if (depth === 0) return i
      depth--
    } else if (depth === 0 && (c === "," || c === ";")) {
      return i
    } else if (depth === 0 && c === "\n") {
      const start = Math.max(from, src.lastIndexOf("\n", i - 1) + 1)
      const next = src.indexOf("\n", i + 1)
      if (!continues(src.slice(start, i), src.slice(i + 1, next < 0 ? src.length : next))) return i
    }
    i++
  }
  return i
}

// The value under each "label" key of `src`: `{start, end, depth}`, `depth` the calls
// open at its key. A JavaScript `"label": …`, or in a `.qml` file a `label: …` binding.
function labelValues(src, qml) {
  const keys = []
  for (const literal of literals(src)) {
    if (literal.value === "label" && objectKey(src, literal)) {
      keys.push({ start: src.indexOf(":", literal.end) + 1, depth: literal.calls.length })
    }
  }
  if (qml) {
    for (const match of src.matchAll(/^[ \t]*label[ \t]*:/gm)) keys.push({ start: match.index + match[0].length, depth: 0 })
  }
  return keys.map((key) => ({ start: key.start, end: valueEnd(src, key.start), depth: key.depth }))
}

// Whether `literal` stands under one of `values` itself, outside any call opened there
// (a bracket of grouping is no call).
function underLabel(values, literal) {
  return values.some((v) => literal.start >= v.start && literal.end <= v.end && literal.calls.slice(v.depth).every((c) => c === ""))
}

// Rules label-literal, model-fragment and qml-script over the model's files and every
// `.qml` file of `files`; `commandPaths` are the CLI paths they may name, `keyNames` the
// keys KEYMAP names.
function scriptFindings(files, commandPaths, keyNames) {
  const paths = new Set(commandPaths)
  const keys = new Set(keyNames)
  const out = []
  const names = MODEL_FILES.filter((n) => typeof files[n] === "string")
    .concat(Object.keys(files).filter((n) => n.endsWith(".qml")).sort())
  for (const name of names) {
    const src = files[name]
    const qml = name.endsWith(".qml")
    const spans = qml ? [] : tableSpans(src, WORD_TABLES)
    const read = new Set()
    if (qml) {
      for (const b of bindings(src, WORD_PROPERTIES.concat(SEQUENCE_PROPERTIES))) {
        for (let line = b.first; line <= b.last; line++) read.add(line)
      }
    }
    const labels = labelValues(src, qml)
    for (const literal of literals(src)) {
      const value = literal.value
      if (!/[A-Za-z]/.test(value) || inside(spans, literal) || read.has(literal.line)) continue
      if (literal.calls.some((call) => QUIET_CALLS.includes(call))) continue
      if (paths.has(value) || keyName(value, keys) || objectKey(src, literal)) continue
      if (qml && (/^\s*import\b/.test(lineAt(src, literal.start)) || /^[A-Z][A-Z0-9]*(_[A-Z0-9]+)+$/.test(value))) continue
      // Two words in the model's files are model-literal's.
      if (!qml && words(value) >= 2) continue
      let rule = ""
      if (underLabel(labels, literal)) rule = "label-literal"
      else if (fragment(src, literal)) rule = qml ? "qml-script" : "model-fragment"
      else if (qml && (words(value) >= 2 || /^[A-Z]/.test(value))) rule = "qml-script"
      if (rule) out.push({ rule, file: name, line: literal.line, value })
    }
  }
  return out
}

// Rule model-literal over the model's files; `commandPaths` are the CLI paths they may
// name.
function modelFindings(files, commandPaths) {
  const paths = new Set(commandPaths)
  const out = []
  for (const name of MODEL_FILES) {
    const src = files[name] || ""
    const spans = tableSpans(src, WORD_TABLES)
    for (const literal of literals(src)) {
      if (inside(spans, literal)) continue
      if (literal.calls.some((call) => DIAGNOSTIC_CALLS.includes(call))) continue
      if (paths.has(literal.value)) continue
      if (words(literal.value) >= 2) {
        out.push({ rule: "model-literal", file: name, line: literal.line, value: literal.value })
      }
    }
  }
  return out
}

// COPY's ids, in source order: its top-level keys (two-space indent; a plural pair's
// "one" and "other" sit deeper).
function copyIds(files) {
  const src = files[COPY_HOME] || ""
  const span = tableSpans(src, ["COPY"])[0]
  if (!span) return []
  const body = src.slice(span[0], span[1])
  return [...body.matchAll(/^  "([^"\\]+)"\s*:/gm)].map((m) => m[1])
}

// What the runtime files name outside COPY: every literal, and every id-shaped one that
// ends in "." (`"card.action."`, `known("stale.changed.")`), a prefix the code builds ids
// from; tests/copy.test.js pins that list, so a new prefix is a deliberate edit.
function namesOutsideCopy(files) {
  const named = new Set()
  const prefixes = new Set()
  for (const name of Object.keys(files).sort()) {
    const src = files[name]
    const spans = name === COPY_HOME ? tableSpans(src, ["COPY"]) : []
    for (const literal of literals(src)) {
      if (inside(spans, literal)) continue
      named.add(literal.value)
      if (/^[a-z][a-z0-9_.]*\.$/.test(literal.value)) prefixes.add(literal.value)
    }
  }
  return { named, prefixes }
}

// Rule unused-id.
function unusedFindings(files) {
  const { named, prefixes } = namesOutsideCopy(files)
  const src = files[COPY_HOME] || ""
  return copyIds(files)
    .filter((id) => !named.has(id) && ![...prefixes].some((prefix) => id.startsWith(prefix)))
    .map((id) => ({ rule: "unused-id", file: COPY_HOME, line: src.slice(0, src.indexOf('"' + id + '"')).split("\n").length, value: id }))
}

// Whether `value` says something is in progress: its first word ends in "ing".
function progressText(value) {
  const first = String(value).trim().split(/\s+/)[0] || ""
  return /ing$/.test(first.replace(/[^A-Za-z]/g, ""))
}

// Rule ellipsis-label over COPY, the failure cards' buttons (the `text` of each `buttons`
// entry in ERROR_WORDS, omad-8c50i.54) and every `.qml` file of `files`.
function ellipsisFindings(files) {
  const out = []
  const check = (name, literal) => {
    if (literal.value.endsWith("…") && !progressText(literal.value)) {
      out.push({ rule: "ellipsis-label", file: name, line: literal.line, value: literal.value })
    }
  }
  const src = files[COPY_HOME] || ""
  const spans = tableSpans(src, ["COPY"])
  const errorSpans = tableSpans(src, ["ERROR_WORDS"])
  for (const literal of literals(src)) {
    if (inside(spans, literal)) check(COPY_HOME, literal)
    // A button's words: the value of a `"text":` key, in a table of error words.
    else if (inside(errorSpans, literal) && /"text"\s*:\s*$/.test(src.slice(Math.max(0, literal.start - 16), literal.start))) {
      check(COPY_HOME, literal)
    }
  }
  for (const name of Object.keys(files).filter((n) => n.endsWith(".qml")).sort()) {
    for (const literal of literals(files[name])) check(name, literal)
  }
  return out
}

// Rule settings-semicolon over COPY (omad-8c50i.76): a word of the settings sheet, an id
// under `settings.`, holding ";". Each description says one thing per sentence. Only the
// words are read, never a slot's value (a path, a client's name).
function settingsSemicolonFindings(files) {
  const out = []
  const src = files[COPY_HOME] || ""
  const spans = tableSpans(src, ["COPY"])
  let id = ""
  for (const literal of literals(src)) {
    if (!inside(spans, literal)) continue
    if (objectKey(src, literal)) {
      // A plural pair's "one" and "other" keep the id they belong to.
      if (literal.value.indexOf(".") !== -1) id = literal.value
      continue
    }
    if (id.startsWith("settings.") && literal.value.indexOf(";") !== -1) {
      out.push({ rule: "settings-semicolon", file: COPY_HOME, line: literal.line, value: literal.value })
    }
  }
  return out
}

// Rule code-without-words: `catalog` is `robot-docs errors --json`'s envelope.
function codeFindings(catalog, errorWords, warningWords) {
  const data = (catalog && catalog.data) || {}
  const out = []
  for (const [kind, list, table] of [["error", data.error_codes, errorWords], ["warning", data.warning_codes, warningWords]]) {
    for (const entry of list || []) {
      const code = entry && entry.code
      if (typeof code === "string" && !Object.prototype.hasOwnProperty.call(table || {}, code)) {
        out.push({ rule: "code-without-words", file: kind, line: 0, value: code })
      }
    }
  }
  return out
}

function key(finding) {
  return finding.rule + "\t" + finding.file + "\t" + JSON.stringify(finding.value)
}

// The allowlist's keys, in file order (blank lines and `#` comments aside).
function parseAllowlist(text) {
  return String(text)
    .split("\n")
    .filter((line) => line.trim() !== "" && !line.startsWith("#"))
}

module.exports = {
  WORD_PROPERTIES,
  MODEL_FILES,
  COPY_HOME,
  literals,
  words,
  tableSpans,
  qmlFindings,
  modelFindings,
  scriptFindings,
  copyIds,
  namesOutsideCopy,
  unusedFindings,
  ellipsisFindings,
  settingsSemicolonFindings,
  codeFindings,
  key,
  parseAllowlist
}
