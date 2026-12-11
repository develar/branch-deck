import assert from "node:assert/strict"
import test from "node:test"
import { parse } from "yaml"
import { devServerConfig, releaseServerConfig, updateAppYaml } from "./dev-air.mjs"

const SAMPLE_YAML = `# Branch Deck writes this file
format: 1
id: branch-deck
name: Branch Deck
server:
  command: /Applications/BranchDeck.app/Contents/MacOS/branch-deck
  args: [ide]
  env: {}
  start: onFirstView
styles: all
`

test("updateAppYaml switches to live dist-air while keeping comments and styles", () => {
  const next = updateAppYaml(SAMPLE_YAML, devServerConfig({ binPath: "/repo/target/debug/brd", distDir: "/repo/dist-air" }))
  assert.match(next, /^# Branch Deck writes this file/m)
  const parsed = parse(next)
  assert.equal(parsed.server.command, "/repo/target/debug/brd")
  assert.deepEqual(parsed.server.args, ["mcp"])
  assert.deepEqual(parsed.server.env, { BRANCH_DECK_AIR_LIVE_DIST: "/repo/dist-air" })
  assert.equal(parsed.server.start, "onFirstView")
  assert.equal(parsed.styles, "all")
})

test("updateAppYaml restores release bundle cleanly", () => {
  const dev = updateAppYaml(SAMPLE_YAML, devServerConfig({ binPath: "/repo/target/debug/brd", distDir: "/repo/dist-air" }))
  const restored = updateAppYaml(dev, releaseServerConfig())
  const parsed = parse(restored)
  assert.equal(parsed.server.command, "/Applications/BranchDeck.app/Contents/MacOS/branch-deck")
  assert.deepEqual(parsed.server.args, ["ide"])
  assert.deepEqual(parsed.server.env, {})
  assert.equal(parsed.styles, "all")
})
