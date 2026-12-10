// Copies `html-kit.js` and its direct dependency `ide-style-variables.js` byte for byte from `ultimate` (`idea-1`)
// into `src/platform/air/vendor/` for periodic updates.
//
// Temporary workflow: `html-kit.js` will soon be extracted from `ultimate` into its own standalone package to make
// consuming and updating it easier. Replace this copy script and `src/platform/air/vendor/` with that package once it
// ships.
import { execFileSync } from "node:child_process"
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs"
import { dirname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"

/** The repository root of this script */
export const REPOSITORY_ROOT = resolve(fileURLToPath(new URL("..", import.meta.url)))

/** Source directory inside `ultimate` (`idea-1`) */
export const ULTIMATE_HOST_PAGE_DIR = join("plugins", "air", "native", "air-apps", "host-page")

/** Destination directory inside Branch Deck */
export const VENDOR_DIR = join("src", "platform", "air", "vendor")

/** Files copied byte for byte from `ULTIMATE_HOST_PAGE_DIR` (`html-kit.js` imports `./ide-style-variables.js`) */
export const HTML_KIT_FILES = Object.freeze(["html-kit.js", "ide-style-variables.js"])

/** Sibling directory names probed when `--from` and `ULTIMATE_DIR` are omitted */
const DEFAULT_SIBLINGS = ["ultimate", "idea-1"]

function hasSourceFiles(root) {
  return HTML_KIT_FILES.every(file => existsSync(join(root, ULTIMATE_HOST_PAGE_DIR, file)))
}

/**
 * Resolves the `ultimate` (`idea-1`) checkout holding `plugins/air/native/air-apps/host-page/html-kit.js`.
 * Checks explicit `from` (`--from`), `env.ULTIMATE_DIR`, and sibling directories (`../ultimate`, `../idea-1`) of the
 * repository root (and of its git common dir's parent when running inside a `brd lease` worktree).
 */
export function resolveUltimateRoot({ repoRoot = REPOSITORY_ROOT, from, env = process.env } = {}) {
  const explicit = from ?? env.ULTIMATE_DIR
  if (explicit !== undefined && explicit !== "") {
    const candidate = resolve(repoRoot, explicit)
    if (!hasSourceFiles(candidate)) {
      throw new Error(`Missing ${HTML_KIT_FILES.join(" or ")} under ${join(candidate, ULTIMATE_HOST_PAGE_DIR)}`)
    }
    return candidate
  }

  const parents = [dirname(repoRoot)]
  try {
    const commonDir = execFileSync("git", ["-C", repoRoot, "rev-parse", "--path-format=absolute", "--git-common-dir"], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    }).trim()
    if (commonDir !== "") {
      parents.push(dirname(dirname(commonDir)))
    }
  } catch {
    // not a git checkout or git unavailable: sibling of repoRoot is enough
  }

  const seen = new Set()
  for (const parent of parents) {
    for (const sibling of DEFAULT_SIBLINGS) {
      const candidate = resolve(parent, sibling)
      if (seen.has(candidate)) {
        continue
      }
      seen.add(candidate)
      if (hasSourceFiles(candidate)) {
        return candidate
      }
    }
  }

  throw new Error(`Cannot locate an ultimate/idea-1 checkout with ${ULTIMATE_HOST_PAGE_DIR}/html-kit.js. Pass --from <path> or set ULTIMATE_DIR.`)
}

function readGitRevision(root) {
  try {
    return execFileSync("git", ["-C", root, "rev-parse", "--short=12", "HEAD"], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    }).trim()
  } catch {
    return null
  }
}

/**
 * Copies `HTML_KIT_FILES` byte for byte from `sourceRoot` into `<repoRoot>/src/platform/air/vendor/`.
 * When `check` is true, compares files without writing and returns which files differ (`stale`).
 */
export function syncHtmlKit({ repoRoot = REPOSITORY_ROOT, sourceRoot, check = false } = {}) {
  const sourceDir = join(sourceRoot, ULTIMATE_HOST_PAGE_DIR)
  const targetDir = join(repoRoot, VENDOR_DIR)
  const updated = []
  const unchanged = []
  const stale = []

  if (!check) {
    mkdirSync(targetDir, { recursive: true })
  }

  for (const file of HTML_KIT_FILES) {
    const sourcePath = join(sourceDir, file)
    if (!existsSync(sourcePath)) {
      throw new Error(`Missing source file: ${sourcePath}`)
    }
    const sourceBytes = readFileSync(sourcePath)
    const targetPath = join(targetDir, file)
    const targetBytes = existsSync(targetPath) ? readFileSync(targetPath) : null
    if (targetBytes !== null && sourceBytes.equals(targetBytes)) {
      unchanged.push(file)
      continue
    }
    if (check) {
      stale.push(file)
    } else {
      writeFileSync(targetPath, sourceBytes)
      updated.push(file)
    }
  }

  return { sourceRoot, revision: readGitRevision(sourceRoot), updated, unchanged, stale }
}

/** Parses CLI flags (`--from <path>`, `--from=<path>`, `--check`, `--help`) */
export function parseArgs(argv) {
  let from
  let check = false
  let help = false
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]
    if (arg === "--") {
      continue
    } else if (arg === "--check") {
      check = true
    } else if (arg === "--help" || arg === "-h") {
      help = true
    } else if (arg === "--from") {
      const next = argv[++i]
      if (next === undefined || next.startsWith("-")) {
        throw new Error("--from requires a path to the ultimate checkout")
      }
      from = next
    } else if (arg.startsWith("--from=")) {
      from = arg.slice("--from=".length)
    } else {
      throw new Error(`Unknown argument: ${arg}`)
    }
  }
  return { from, check, help }
}

function main() {
  const { from, check, help } = parseArgs(process.argv.slice(2))
  if (help) {
    console.log(
      [
        "Usage: node scripts/sync-html-kit.mjs [--from <ultimate-path>] [--check]",
        "",
        "Copies html-kit.js and ide-style-variables.js from ultimate into src/platform/air/vendor/.",
        "Note: temporary until html-kit.js is extracted from ultimate into its own standalone package.",
      ].join("\n"),
    )
    return
  }
  const sourceRoot = resolveUltimateRoot({ from })
  const result = syncHtmlKit({ sourceRoot, check })
  const revLabel = result.revision === null ? result.sourceRoot : `${result.sourceRoot} (${result.revision})`
  if (check) {
    if (result.stale.length > 0) {
      console.error(`Vendored html-kit is out of date with ${revLabel}: ${result.stale.join(", ")}`)
      console.error("Run: pnpm sync:html-kit")
      process.exitCode = 1
      return
    }
    console.log(`Vendored html-kit matches ${revLabel} (${result.unchanged.join(", ")}).`)
    return
  }
  if (result.updated.length === 0) {
    console.log(`Vendored html-kit is already up to date with ${revLabel} (${result.unchanged.join(", ")}).`)
  } else {
    console.log(`Synced html-kit from ${revLabel}: updated ${result.updated.join(", ")}.`)
  }
}

if (process.argv[1] !== undefined && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main()
}
