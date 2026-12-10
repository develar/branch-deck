import assert from "node:assert/strict"
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { test } from "node:test"
import { HTML_KIT_FILES, ULTIMATE_HOST_PAGE_DIR, VENDOR_DIR, parseArgs, resolveUltimateRoot, syncHtmlKit } from "./sync-html-kit.mjs"

function makeFixtureRoot() {
  const dir = mkdtempSync(join(tmpdir(), "bd-sync-html-kit-"))
  const repoRoot = join(dir, "branch-deck")
  const ultimateRoot = join(dir, "ultimate")
  mkdirSync(repoRoot, { recursive: true })
  mkdirSync(join(ultimateRoot, ULTIMATE_HOST_PAGE_DIR), { recursive: true })
  writeFileSync(
    join(ultimateRoot, ULTIMATE_HOST_PAGE_DIR, "html-kit.js"),
    'import { CONTROL_FALLBACKS } from "./ide-style-variables.js";\nexport function htmlKitCss() { return ""; }\n',
  )
  writeFileSync(join(ultimateRoot, ULTIMATE_HOST_PAGE_DIR, "ide-style-variables.js"), "export const CONTROL_FALLBACKS = { light: {}, dark: {} };\n")
  return { dir, repoRoot, ultimateRoot }
}

test("parseArgs reads --from, --check, and --help", () => {
  assert.deepEqual(parseArgs([]), { from: undefined, check: false, help: false })
  assert.deepEqual(parseArgs(["--from", "/tmp/ultimate", "--check"]), { from: "/tmp/ultimate", check: true, help: false })
  assert.deepEqual(parseArgs(["--", "--from=/tmp/idea-1", "--check"]), { from: "/tmp/idea-1", check: true, help: false })
  assert.deepEqual(parseArgs(["--help"]), { from: undefined, check: false, help: true })
  assert.throws(() => parseArgs(["--from"]), /requires a path/)
  assert.throws(() => parseArgs(["--unknown"]), /Unknown argument/)
})

test("resolveUltimateRoot prefers --from, then ULTIMATE_DIR, then sibling ultimate checkout", () => {
  const { dir, repoRoot, ultimateRoot } = makeFixtureRoot()
  try {
    assert.equal(resolveUltimateRoot({ repoRoot, env: {} }), ultimateRoot)
    assert.equal(resolveUltimateRoot({ repoRoot, from: ultimateRoot, env: {} }), ultimateRoot)
    assert.equal(resolveUltimateRoot({ repoRoot, env: { ULTIMATE_DIR: ultimateRoot } }), ultimateRoot)
    assert.throws(() => resolveUltimateRoot({ repoRoot, from: join(dir, "missing"), env: {} }), /Missing html-kit\.js/)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test("syncHtmlKit copies byte for byte, stays idempotent, and detects drift in --check mode", () => {
  const { dir, repoRoot, ultimateRoot } = makeFixtureRoot()
  try {
    const first = syncHtmlKit({ repoRoot, sourceRoot: ultimateRoot })
    assert.deepEqual(first.updated, [...HTML_KIT_FILES])
    assert.deepEqual(first.unchanged, [])

    for (const file of HTML_KIT_FILES) {
      assert.deepEqual(readFileSync(join(repoRoot, VENDOR_DIR, file)), readFileSync(join(ultimateRoot, ULTIMATE_HOST_PAGE_DIR, file)))
    }

    const second = syncHtmlKit({ repoRoot, sourceRoot: ultimateRoot })
    assert.deepEqual(second.updated, [])
    assert.deepEqual(second.unchanged, [...HTML_KIT_FILES])

    const cleanCheck = syncHtmlKit({ repoRoot, sourceRoot: ultimateRoot, check: true })
    assert.deepEqual(cleanCheck.stale, [])

    writeFileSync(join(ultimateRoot, ULTIMATE_HOST_PAGE_DIR, "html-kit.js"), "// updated\n")
    const dirtyCheck = syncHtmlKit({ repoRoot, sourceRoot: ultimateRoot, check: true })
    assert.deepEqual(dirtyCheck.stale, ["html-kit.js"])
    assert.deepEqual(dirtyCheck.unchanged, ["ide-style-variables.js"])
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})
