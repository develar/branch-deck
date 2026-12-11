// Fast live-iteration loop for Branch Deck inside IntelliJ IDEA (Air).
//
// `crates/ide-host/src/resources.rs` serves assets directly from `BRANCH_DECK_AIR_LIVE_DIST` on disk when that env var
// is set, so UI edits need only `vp build --mode air` (~1.5 s) plus `air-ide app restart branch-deck` (or right-click
// Reload in the tool window) with no Rust rebuild or Tauri bundle.
//
// Usage:
//   pnpm dev:air --setup     Build debug `brd` once, build `dist-air`, point `~/.air/apps/branch-deck.yaml` at it
//   pnpm dev:air             Watch frontend changes, rebuild `dist-air`, and restart the IDE app on each publish
//   pnpm dev:air --once      Rebuild `dist-air` once and restart the IDE app
//   pnpm dev:air --restore   Restore `~/.air/apps/branch-deck.yaml` to `/Applications/BranchDeck.app`
import { spawn, spawnSync } from "node:child_process"
import { existsSync, readFileSync, statSync, watchFile, writeFileSync } from "node:fs"
import { homedir } from "node:os"
import { join, resolve } from "node:path"
import { fileURLToPath } from "node:url"
import { parseDocument } from "yaml"

const REPO_ROOT = fileURLToPath(new URL("..", import.meta.url))
const STAMP_PATH = join(REPO_ROOT, "crates", "ide-host", "air-build.stamp")
const DEFAULT_APP_YAML = join(homedir(), ".air", "apps", "branch-deck.yaml")
const DEFAULT_RELEASE_BIN = "/Applications/BranchDeck.app/Contents/MacOS/branch-deck"
const LIVE_DIST_ENV = "BRANCH_DECK_AIR_LIVE_DIST"

/** Server block for live-iteration mode (`brd mcp` reading `dist-air` from disk on every request) */
export function devServerConfig({ binPath, distDir }) {
  return {
    command: binPath,
    args: ["mcp"],
    env: { [LIVE_DIST_ENV]: distDir },
  }
}

/** Server block for the installed macOS desktop app bundle */
export function releaseServerConfig({ appCommand = DEFAULT_RELEASE_BIN } = {}) {
  return {
    command: appCommand,
    args: ["ide"],
    env: {},
  }
}

/**
 * Rewrites `server.command`, `server.args`, and `server.env` in an Air app YAML document while preserving comments,
 * `styles`, views, and actions.
 */
export function updateAppYaml(raw, server) {
  const doc = parseDocument(raw)
  doc.setIn(["server", "command"], server.command)
  doc.setIn(["server", "args"], server.args)
  doc.setIn(["server", "env"], server.env)
  return doc.toString({ lineWidth: 0 })
}

function runOrThrow(command, args, label) {
  const started = Date.now()
  const result = spawnSync(command, args, { cwd: REPO_ROOT, stdio: "inherit" })
  if (result.error) {
    throw result.error
  }
  if (result.status !== 0) {
    throw new Error(`${label} failed with exit code ${result.status ?? "unknown"}`)
  }
  return Date.now() - started
}

function restartIdeApp(sessionId) {
  const started = Date.now()
  const args = ["app", "restart", "branch-deck"]
  if (sessionId) {
    args.push("--session", sessionId)
  }
  const result = spawnSync("air-ide", args, { cwd: REPO_ROOT, encoding: "utf8" })
  if (result.error) {
    console.warn(`[dev:air] Could not run air-ide (${result.error.message}); right-click Reload or Restart App in IntelliJ.`)
    return false
  }
  if (result.status !== 0) {
    const detail = (result.stderr || result.stdout || "").trim()
    console.warn(`[dev:air] air-ide app restart exited ${result.status}${detail ? `: ${detail}` : ""}`)
    return false
  }
  console.log(`[dev:air] Restarted branch-deck in IntelliJ (${Date.now() - started} ms)`)
  return true
}

function readStampMtime() {
  try {
    return statSync(STAMP_PATH).mtimeMs
  } catch {
    return 0
  }
}

function rewriteManifest(yamlPath, server) {
  if (!existsSync(yamlPath)) {
    throw new Error(`Missing ${yamlPath}. Install the IntelliJ IDEA integration in Branch Deck Settings -> Tools first.`)
  }
  const current = readFileSync(yamlPath, "utf8")
  const updated = updateAppYaml(current, server)
  if (updated !== current) {
    writeFileSync(yamlPath, updated, "utf8")
  }
}

function parseCli(argv) {
  const flags = new Set(argv)
  const appYamlIdx = argv.indexOf("--yaml")
  const appYaml = appYamlIdx >= 0 && argv[appYamlIdx + 1] ? resolve(argv[appYamlIdx + 1]) : DEFAULT_APP_YAML
  const sessionIdx = argv.indexOf("--session")
  const sessionId = (sessionIdx >= 0 && argv[sessionIdx + 1]) || process.env.AIR_IDE_SESSION || ""
  return {
    setup: flags.has("--setup"),
    once: flags.has("--once"),
    restore: flags.has("--restore"),
    rebuildBin: flags.has("--rebuild-bin"),
    noRestart: flags.has("--no-restart"),
    help: flags.has("-h") || flags.has("--help"),
    appYaml,
    sessionId,
  }
}

function printHelp() {
  console.log(`Usage: pnpm dev:air [--setup | --once | --restore] [--rebuild-bin] [--no-restart] [--session <id>] [--yaml <path>]

  --setup        Build debug brd (if missing), build dist-air, point branch-deck.yaml at live dist-air
  --once         Rebuild dist-air once (~1.5 s) and restart branch-deck in IntelliJ
  --restore      Restore branch-deck.yaml back to ${DEFAULT_RELEASE_BIN}
  --rebuild-bin  Force cargo build of target/debug/brd during --setup
  --no-restart   Skip running \`air-ide app restart branch-deck\` after rebuilds
  --session <id> Forward \`--session <id>\` to \`air-ide\` (or set AIR_IDE_SESSION)
  (no flags)     Watch src/ with \`vp build --mode air --watch\` and reload IDE on every publish`)
}

function main() {
  const opts = parseCli(process.argv.slice(2))
  if (opts.help) {
    printHelp()
    return
  }
  const binPath = join(REPO_ROOT, "target", "debug", "brd")
  const distDir = join(REPO_ROOT, "dist-air")

  if (opts.restore) {
    rewriteManifest(opts.appYaml, releaseServerConfig())
    console.log(`[dev:air] Restored ${opts.appYaml} to ${DEFAULT_RELEASE_BIN}`)
    if (!opts.noRestart) {
      restartIdeApp(opts.sessionId)
    }
    return
  }

  if (opts.setup) {
    if (opts.rebuildBin || !existsSync(binPath)) {
      console.log("[dev:air] Building debug brd binary once...")
      const ms = runOrThrow("cargo", ["build", "-p", "bd-cli", "--bin", "brd"], "cargo build brd")
      console.log(`[dev:air] Built ${binPath} (${ms} ms)`)
    }
    const buildMs = runOrThrow("pnpm", ["build:air"], "pnpm build:air")
    console.log(`[dev:air] Built dist-air (${buildMs} ms)`)
    rewriteManifest(opts.appYaml, devServerConfig({ binPath, distDir }))
    console.log(`[dev:air] Updated ${opts.appYaml} with ${LIVE_DIST_ENV}=${distDir}`)
    if (!opts.noRestart) {
      restartIdeApp(opts.sessionId)
    }
    console.log("[dev:air] Approve the consent banner once in IntelliJ IDEA, then use `pnpm dev:air` (watch) or `pnpm dev:air --once`.")
    return
  }

  if (opts.once) {
    const buildMs = runOrThrow("pnpm", ["build:air"], "pnpm build:air")
    console.log(`[dev:air] Built dist-air (${buildMs} ms)`)
    if (!opts.noRestart) {
      restartIdeApp(opts.sessionId)
    }
    return
  }

  if (existsSync(opts.appYaml) && !readFileSync(opts.appYaml, "utf8").includes(LIVE_DIST_ENV)) {
    console.warn(`[dev:air] ${opts.appYaml} does not set ${LIVE_DIST_ENV}. Run \`pnpm dev:air --setup\` once first.`)
  }
  console.log(`[dev:air] Watching Air build (${distDir})... Press Ctrl+C to stop.`)
  let lastMtime = readStampMtime()
  let restartTimer = null
  if (!opts.noRestart) {
    watchFile(STAMP_PATH, { interval: 200 }, current => {
      if (current.mtimeMs > lastMtime) {
        lastMtime = current.mtimeMs
        if (restartTimer !== null) {
          clearTimeout(restartTimer)
        }
        restartTimer = setTimeout(() => {
          restartTimer = null
          restartIdeApp(opts.sessionId)
        }, 120)
      }
    })
  }
  const child = spawn("pnpm", ["exec", "vp", "build", "--mode", "air", "--watch"], {
    cwd: REPO_ROOT,
    stdio: "inherit",
  })
  const stop = () => {
    child.kill("SIGINT")
    process.exit(0)
  }
  process.on("SIGINT", stop)
  process.on("SIGTERM", stop)
  child.on("exit", code => {
    process.exit(code ?? 0)
  })
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main()
}
