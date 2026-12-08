// scripts/widget-publish.sh's export and gates (omad-widget-plugin-3bcbh.8): the bar
// widget as its plugin repository, a44-io/omaddons-omarchy, holds it, and the checks
// every published commit must pass.
//
//   bun publish.js export <source> <out> <version>
//   bun publish.js gate <export> <marketplace modules> <commit>
//
// `export` reads <source>, which holds `omarchy/` and `LICENSE` as one commit of this
// repository has them, and writes the plugin repository's tree into <out>, which must not
// exist yet. Only listed paths are copied, so nothing else of this repository (its
// tracker, its caches, the widget's tests) can reach a user's clone:
//
//   omarchy/manifest.json              manifest.json, `version` set and its entry points
//                                      moved into the code folder
//   omarchy/publish/README.md          README.md
//   omarchy/publish/preview.png        preview.png
//   omarchy/publish/docs/<name>.png    docs/<name>.png
//   LICENSE                            LICENSE
//   omarchy/**/*.qml, omarchy/**/*.js  w-<hex>/**, the runtime files (tests/ and publish/
//   omarchy/**/qmldir                  aside), in one code folder per release; each
//                                      folder's qmldir keeps Quickshell's scanner from
//                                      warning that it is outside the shell's config
//                                      folder (omad-widget-plugin-3bcbh.17)
//
// Any other file under omarchy/ (outside tests/) is refused, so a new kind of runtime
// file is listed here on purpose, never shipped by accident. The code folder is named by
// its content (spike omad-widget-plugin-3bcbh.6): on Omarchy 4.5 a plugin update never
// loads changed code at an unchanged path, so the name follows the content. It is
// `w-` and the first 16 hex of a SHA-256 over the runtime files sorted by path, each as
// its path, a NUL, its length as 8 bytes big-endian, and its bytes. The manifest names
// the folder, so it is never hashed. Files are written 0644 and folders 0755, so two
// exports of one commit are the same bytes.
//
// `gate` checks an export and prints one line per gate; it exits 1 when any fails:
//
//   layout       the root holds only the listed files and one code folder, every entry
//                point is a file in it, and no `Build.js` anywhere (src/omarchy/legacy.rs
//                takes one as the mark of a widget an older omaddons rendered)
//   sizes        every file the scan reads at most 512 KiB, the root README included (the
//                marketplace reads it in every scan); the whole tree at most 8 MiB and
//                1,000 files
//   symlinks     no symlink and nothing but plain files and folders
//   marketplace  the marketplace's own security baseline over the files its scan would
//                read: `passed`, with no finding and no capability
//
// The marketplace modules are the pinned, hash-checked copies scripts/widget-publish.sh
// fetched. They are imported only to call `isSecurityScanPath` and
// `buildSecurityBaseline`, as analysis of data: nothing they export reaches the network
// or the filesystem here. The selection of files mirrors the marketplace's
// `resolveSecuritySnapshot` (security-baseline-scope.mjs) for a repository with a root
// manifest: each file `isSecurityScanPath` accepts, plus extensionless and executable
// files, plus every manifest entry point, which the scan forces in even from a folder it
// skips.

const crypto = require("crypto")
const fs = require("fs")
const path = require("path")
const { pathToFileURL } = require("url")

const KIB = 1024
const FILE_LIMIT = 512 * KIB // securityFileByteLimit
const TREE_LIMIT = 8 * KIB * KIB // securitySnapshotByteLimit, held over the whole tree
const COUNT_LIMIT = 1000 // securitySnapshotFileLimit
const REPOSITORY = "a44-io/omaddons-omarchy"
const REPO_URL = "https://github.com/" + REPOSITORY
const CODE_FOLDER = /^w-[0-9a-f]{16}$/
// A runtime file: QML, JavaScript, or a folder's qmldir (omad-widget-plugin-3bcbh.17).
const RUNTIME = /(?:\.(?:qml|js)|(?:^|\/)qmldir)$/
const PNG_MAGIC = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
// The marketplace's setup-named files (security-baseline-scope.mjs): one it does not read
// as text it probes as a binary asset instead, which this gate does not reproduce, so
// such a file is refused.
const SETUP_NAMED = /(?:install|installer|setup|uninstall)/i

class Refusal extends Error {}

function usage() {
  console.error("usage: bun publish.js export <source> <out> <version>")
  console.error("       bun publish.js gate <export> <marketplace modules> <commit>")
  process.exit(2)
}

// Every entry under `root`, never following a symlink, as sorted relative paths with
// their kind: "file", "dir", "symlink" or "other".
function walk(root) {
  const out = []
  const visit = (rel) => {
    for (const name of fs.readdirSync(path.join(root, rel)).sort(byBytes)) {
      const child = rel ? rel + "/" + name : name
      const stat = fs.lstatSync(path.join(root, child))
      const kind = stat.isSymbolicLink() ? "symlink" : stat.isDirectory() ? "dir" : stat.isFile() ? "file" : "other"
      out.push({ rel: child, kind, size: stat.size, mode: stat.mode })
      if (kind === "dir") visit(child)
    }
  }
  visit("")
  return out
}

// Byte order of the UTF-8 paths, the same on every machine and locale.
function byBytes(a, b) {
  return Buffer.compare(Buffer.from(a, "utf8"), Buffer.from(b, "utf8"))
}

// A file's bytes, or a symlink's target (which the symlink gate refuses after the export).
function content(file) {
  const stat = fs.lstatSync(file)
  return stat.isSymbolicLink() ? Buffer.from(fs.readlinkSync(file), "utf8") : fs.readFileSync(file)
}

// The code folder's name for these runtime files: [{rel, bytes}].
function codeFolder(runtime) {
  const sha = crypto.createHash("sha256")
  for (const file of [...runtime].sort((a, b) => byBytes(a.rel, b.rel))) {
    const length = Buffer.alloc(8)
    length.writeBigUInt64BE(BigInt(file.bytes.length))
    sha.update(Buffer.from(file.rel, "utf8"))
    sha.update(Buffer.from([0]))
    sha.update(length)
    sha.update(file.bytes)
  }
  return "w-" + sha.digest("hex").slice(0, 16)
}

// Where each listed file of the source goes in the plugin repository, by its path under
// omarchy/; null for a file the export leaves out (the widget's tests).
function destination(rel) {
  if (rel.startsWith("tests/")) return null
  if (rel === "manifest.json") return { to: "manifest.json", manifest: true }
  if (rel === "publish/README.md") return { to: "README.md" }
  if (rel === "publish/preview.png") return { to: "preview.png" }
  const doc = rel.match(/^publish\/docs\/([^/]+\.png)$/)
  if (doc) return { to: "docs/" + doc[1] }
  if (!rel.startsWith("publish/") && RUNTIME.test(rel)) return { runtime: true }
  throw new Refusal(
    "omarchy/" + rel + " is not on the export's list (scripts/widget-publish/publish.js): " +
      "list it there if the plugin repository needs it, or move it under omarchy/tests/",
  )
}

function exportTree(source, out, version) {
  if (!/^[0-9A-Za-z.+-]+$/.test(version)) throw new Refusal("the version '" + version + "' is not a version")
  if (fs.existsSync(out)) throw new Refusal(out + " exists: the export goes into a new directory")
  const widget = path.join(source, "omarchy")
  const placed = new Map() // plugin path -> bytes, or {symlink}
  const runtime = []
  let manifest = null
  for (const entry of walk(widget)) {
    if (entry.kind === "dir") continue
    if (entry.kind === "other") throw new Refusal("omarchy/" + entry.rel + " is neither a file nor a folder")
    const where = destination(entry.rel)
    if (!where) continue
    const file = path.join(widget, entry.rel)
    if (where.manifest) {
      if (entry.kind !== "file") throw new Refusal("omarchy/manifest.json is a symlink")
      manifest = JSON.parse(fs.readFileSync(file, "utf8"))
    } else if (where.runtime) {
      runtime.push({ rel: entry.rel, bytes: content(file), symlink: entry.kind === "symlink" })
    } else {
      placed.set(where.to, { bytes: content(file), symlink: entry.kind === "symlink" })
    }
  }
  const license = path.join(source, "LICENSE")
  if (!fs.existsSync(license)) throw new Refusal("the source has no LICENSE")
  placed.set("LICENSE", { bytes: content(license), symlink: fs.lstatSync(license).isSymbolicLink() })
  if (!manifest) throw new Refusal("the source has no omarchy/manifest.json")
  if (!placed.has("README.md")) throw new Refusal("the source has no omarchy/publish/README.md")
  if (!runtime.length) throw new Refusal("the source has no runtime file under omarchy/")

  const folder = codeFolder(runtime)
  const runtimeNames = new Set(runtime.map((file) => file.rel))
  const entryPoints = manifest.entryPoints
  if (!entryPoints || typeof entryPoints !== "object" || Array.isArray(entryPoints)) {
    throw new Refusal("omarchy/manifest.json has no entryPoints object")
  }
  for (const [kind, rel] of Object.entries(entryPoints)) {
    if (typeof rel !== "string" || !runtimeNames.has(rel)) {
      throw new Refusal("omarchy/manifest.json's entry point " + kind + " (" + JSON.stringify(rel) + ") is no runtime file")
    }
    entryPoints[kind] = folder + "/" + rel
  }
  manifest.version = version
  placed.set("manifest.json", { bytes: Buffer.from(JSON.stringify(manifest, null, 2) + "\n", "utf8") })
  for (const file of runtime) placed.set(folder + "/" + file.rel, file)

  fs.mkdirSync(out, { mode: 0o755 })
  fs.chmodSync(out, 0o755)
  for (const to of [...placed.keys()].sort(byBytes)) {
    const target = path.join(out, to)
    const parts = to.split("/")
    for (let depth = 1; depth < parts.length; depth++) {
      const dir = path.join(out, ...parts.slice(0, depth))
      if (!fs.existsSync(dir)) {
        fs.mkdirSync(dir, { mode: 0o755 })
        fs.chmodSync(dir, 0o755)
      }
    }
    const file = placed.get(to)
    if (file.symlink) {
      fs.symlinkSync(file.bytes.toString("utf8"), target)
    } else {
      fs.writeFileSync(target, file.bytes, { mode: 0o644 })
      fs.chmodSync(target, 0o644)
    }
  }
  let bytes = 0
  for (const file of placed.values()) bytes += file.bytes.length
  console.log(JSON.stringify({ code_folder: folder, version, files: placed.size, bytes }))
}

// ---------------------------------------------------------------------------------------
// The gates.

function isPng(file) {
  if (!file.rel.toLowerCase().endsWith(".png")) return false
  const head = Buffer.alloc(PNG_MAGIC.length)
  const fd = fs.openSync(file.abs, "r")
  try {
    fs.readSync(fd, head, 0, head.length, 0)
  } finally {
    fs.closeSync(fd)
  }
  return head.equals(PNG_MAGIC)
}

function layoutGate(root, entries) {
  const problems = []
  const top = entries.filter((e) => !e.rel.includes("/"))
  const folders = top.filter((e) => e.kind === "dir" && CODE_FOLDER.test(e.rel))
  const allowed = new Set(["manifest.json", "README.md", "LICENSE", "preview.png", "docs"])
  for (const entry of top) {
    if (!allowed.has(entry.rel) && !folders.includes(entry)) problems.push(entry.rel + " is not a file the plugin repository holds")
  }
  for (const name of ["manifest.json", "README.md", "LICENSE"]) {
    if (!top.some((e) => e.rel === name)) problems.push("no " + name)
  }
  if (folders.length !== 1) problems.push(folders.length + " code folders (w-<16 hex>/), not one")
  const folder = folders.length === 1 ? folders[0].rel : null
  for (const entry of entries) {
    const base = entry.rel.split("/").at(-1)
    if (base.toLowerCase() === "build.js") problems.push(entry.rel + ": no Build.js is ever exported (the mark of a rendered widget)")
    if (entry.rel.startsWith("docs/") && !(entry.kind === "file" && /^docs\/[^/]+\.png$/.test(entry.rel))) {
      problems.push(entry.rel + " in docs/ is not a picture")
    }
    if (folder && entry.rel.startsWith(folder + "/") && entry.kind === "file" && !RUNTIME.test(entry.rel)) {
      problems.push(entry.rel + " in the code folder is not a .qml or .js file or a qmldir")
    }
  }
  let manifest = null
  try {
    manifest = JSON.parse(fs.readFileSync(path.join(root, "manifest.json"), "utf8"))
  } catch (error) {
    problems.push("manifest.json does not parse: " + error.message)
  }
  if (manifest && folder) {
    for (const [kind, rel] of Object.entries(manifest.entryPoints || {})) {
      const entry = entries.find((e) => e.rel === rel)
      if (typeof rel !== "string" || !rel.startsWith(folder + "/") || !entry || entry.kind !== "file") {
        problems.push("the entry point " + kind + " (" + JSON.stringify(rel) + ") is not a file in " + folder + "/")
      }
    }
  }
  return problems
}

function sizesGate(entries) {
  const problems = []
  const files = entries.filter((e) => e.kind === "file")
  let total = 0
  for (const file of files) {
    total += file.size
    if (file.size > FILE_LIMIT && !isPng(file)) {
      problems.push(file.rel + " is " + file.size + " bytes, over the scan's " + FILE_LIMIT + " (512 KiB) per text file")
    }
  }
  if (total > TREE_LIMIT) problems.push("the tree holds " + total + " bytes, over " + TREE_LIMIT + " (8 MiB)")
  if (files.length > COUNT_LIMIT) problems.push("the tree holds " + files.length + " files, over " + COUNT_LIMIT)
  return problems
}

function symlinksGate(entries) {
  return entries
    .filter((e) => e.kind === "symlink" || e.kind === "other")
    .map((e) => e.rel + (e.kind === "symlink" ? " is a symlink" : " is neither a file nor a folder"))
}

// The marketplace's baseline over the files its scan would read from this tree.
async function marketplaceGate(root, entries, modules, commit) {
  const scope = await import(pathToFileURL(path.join(modules, "security-baseline-scope.mjs")).href)
  const analysis = await import(pathToFileURL(path.join(modules, "security-baseline-analysis.mjs")).href)
  const scanned = scope.isSecurityScanPath
  // A folder the scan skips (docs/, tests/ and the like), told by asking the scan about a
  // shell script in it, so the list stays the marketplace's own.
  const skipped = (rel) => rel.includes("/") && !scanned(rel.slice(0, rel.lastIndexOf("/")) + "/x.sh")
  const problems = []
  let manifest = {}
  try {
    manifest = JSON.parse(fs.readFileSync(path.join(root, "manifest.json"), "utf8"))
  } catch (error) {
    return { problems: ["manifest.json does not parse, so the scan cannot run: " + error.message] }
  }
  const forced = new Set(
    Object.values(manifest.entryPoints || {}).filter(
      (rel) => typeof rel === "string" && rel && !rel.startsWith("/") && !rel.includes(".."),
    ),
  )
  const files = []
  for (const entry of entries.filter((e) => e.kind === "file")) {
    const executable = (entry.mode & 0o111) !== 0
    const base = entry.rel.split("/").at(-1)
    const isForced = forced.has(entry.rel)
    if (skipped(entry.rel) && !isForced) continue
    const read = scanned(entry.rel) || executable || !base.includes(".") || isForced
    if (!read) {
      if (SETUP_NAMED.test(base)) problems.push(entry.rel + " is setup-named, which the scan probes as a possible installer")
      continue
    }
    const bytes = fs.readFileSync(path.join(root, entry.rel))
    if (bytes.length > FILE_LIMIT) {
      problems.push(entry.rel + " exceeds the static scan file-size limit")
      continue
    }
    if (bytes.includes(0)) {
      problems.push(entry.rel + " is not a supported text file")
      continue
    }
    files.push({
      path: entry.rel,
      content: bytes.toString("utf8"),
      mode: executable ? "100755" : "100644",
      ...(isForced && !scanned(entry.rel) ? { entryPoint: true } : {}),
    })
  }
  for (const rel of forced) {
    if (!files.some((file) => file.path === rel)) problems.push("the entry point " + rel + " is not in the scan")
  }
  if (problems.length) return { problems }
  const baseline = analysis.buildSecurityBaseline(
    { repository: REPOSITORY, repoUrl: REPO_URL, commitSha: commit, files },
    { checkedAt: "1970-01-01T00:00:00.000Z" },
  )
  for (const finding of baseline.findings) {
    for (const at of finding.evidence) problems.push("finding " + finding.ruleId + " at " + at.path + ":" + at.line + ": " + at.snippet)
  }
  for (const capability of baseline.capabilities) {
    for (const at of capability.evidence) problems.push("capability " + capability.id + " at " + at.path + ":" + at.line + ": " + at.snippet)
  }
  if (baseline.outcome !== "passed" && !problems.length) problems.push("the outcome is " + baseline.outcome)
  const note =
    "baseline " + baseline.baselineVersion + ", outcome " + baseline.outcome + ", " + files.length + " files scanned, " +
    forced.size + " entry points forced in"
  return { problems, note }
}

async function gate(root, modules, commit) {
  if (!/^[0-9a-f]{40}$/.test(commit)) usage()
  const entries = walk(root).map((e) => ({ ...e, abs: path.join(root, e.rel) }))
  const results = [
    ["layout", { problems: layoutGate(root, entries) }],
    ["sizes", { problems: sizesGate(entries) }],
    ["symlinks", { problems: symlinksGate(entries) }],
    ["marketplace", await marketplaceGate(root, entries, modules, commit)],
  ]
  let failed = 0
  for (const [name, result] of results) {
    if (result.problems.length) {
      failed++
      console.log("gate " + name + ": FAILED")
      for (const problem of result.problems) console.log("  " + problem)
    } else {
      console.log("gate " + name + ": passed" + (result.note ? " (" + result.note + ")" : ""))
    }
  }
  return failed ? 1 : 0
}

async function main() {
  const [command, ...args] = process.argv.slice(2)
  try {
    if (command === "export" && args.length === 3) {
      exportTree(args[0], args[1], args[2])
      return 0
    }
    if (command === "gate" && args.length === 3) return await gate(args[0], args[1], args[2])
  } catch (error) {
    if (!(error instanceof Refusal)) throw error
    console.error("widget-publish: " + error.message)
    return 1
  }
  usage()
}

main().then(
  (code) => process.exit(code),
  (error) => {
    console.error("widget-publish: " + (error && error.stack ? error.stack : error))
    process.exit(1)
  },
)
