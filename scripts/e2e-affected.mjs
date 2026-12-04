// The E2E spec files a change can reach, and their run: the selection is `spec-links affected`
// (crates/spec-links/src/affected.rs), which follows the links of the specs (`targets:`, `[@test]`, `// @spec`) and the
// imports of the page and the tests; this script gives it the changed paths and runs Playwright on what it selects.
// The whole suite (`pnpm e2e`) stays the check before landing. docs/contributing/checks.md#the-affected-e2e-tests says
// why each rule is so.
// Run: `pnpm e2e:affected [--base <rev>] [--print] [<playwright arguments>]`.
import { execFileSync, spawnSync } from "node:child_process"
import path from "node:path"

/** The most spec files the report names one by one */
const LISTED = 40
/** The longest `--grep` of the titles: a command line of Windows holds 32,767 characters */
const GREP_LIMIT = 24_000
/** The directory of the specs, which the title path of a test that `--grep` reads names its file from */
const TEST_DIR = "tests/e2e/"

/** `text` matched literally in a regular expression */
const escaped = text => text.replace(/[.*+?^${}()|[\]\\/]/g, "\\$&")

/**
 * The `--grep` of the selection: every test of a file run whole (its path from the directory of the specs is in the
 * title path, with a backslash on Windows), the tests of the titles of a file run in part; none when every file runs whole
 */
export function grepOf(files, titles) {
  if (Object.keys(titles).length === 0) {
    return undefined
  }
  const fileOf = file => file.slice(TEST_DIR.length).split("/").map(escaped).join("[\\\\/]")
  const alternatives = files.flatMap(file => titles[file]?.map(escaped) ?? [fileOf(file)])
  return [...new Set(alternatives)].join("|")
}

function parseArgs(argv) {
  const options = { base: undefined, print: false, extra: [] }
  for (let at = 0; at < argv.length; at++) {
    const arg = argv[at]
    if (arg === "--base") {
      options.base = argv[++at]
    } else if (arg === "--print") {
      options.print = true
    } else if (arg !== "--") {
      options.extra.push(arg)
    }
  }
  return options
}

function main() {
  const root = execFileSync("git", ["rev-parse", "--show-toplevel"], { encoding: "utf8" }).trim()
  const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 64 << 20 })
  const say = line => process.stderr.write(`e2e:affected: ${line}\n`)
  const options = parseArgs(process.argv.slice(2))
  let base
  try {
    base = git("merge-base", "HEAD", options.base ?? "master").trim()
  } catch {
    say(`no merge base of HEAD and ${options.base ?? "master"}: pass --base <rev>`)
    return 2
  }
  const split = text => text.split("\0").filter(Boolean)
  const changed = [...new Set([...split(git("diff", "--name-only", "-z", "--no-renames", base)), ...split(git("ls-files", "-z", "--others", "--exclude-standard"))])].sort((a, b) =>
    a.localeCompare(b),
  )
  const answer = spawnSync("cargo", ["run", "-q", "-p", "spec-links", "--", "affected"], {
    cwd: root,
    input: changed.join("\n"),
    encoding: "utf8",
    maxBuffer: 64 << 20,
    stdio: ["pipe", "pipe", "inherit"],
  })
  if (answer.status !== 0) {
    say(`spec-links affected failed (exit ${answer.status})`)
    return answer.status ?? 1
  }
  const selection = JSON.parse(answer.stdout)
  say(
    `${changed.length} changed path(s) since ${base.slice(0, 9)} (the merge base of HEAD and ${options.base ?? "master"}, with the index, the working tree and the untracked files)`,
  )
  for (const change of selection.changes) {
    const reach = change.reach === "whole" ? "the whole suite" : change.reach === "none" ? "no E2E test" : `${change.files.length} spec file(s)`
    say(`  ${change.path} → ${reach}: ${change.why}`)
  }
  const extra = options.extra
  let files
  if (selection.whole !== null) {
    say(`the whole suite of ${selection.total} spec files: ${selection.whole}`)
    files = []
  } else if (selection.files.length === 0) {
    say("no E2E test to run: no changed path reaches a spec file (the whole suite, `pnpm e2e`, stays the check before landing)")
    return 0
  } else {
    files = selection.files
    const inPart = Object.keys(selection.titles).length
    say(`${files.length} of the ${selection.total} spec files, ${inPart} of them only the tests the links of their specs name:`)
    for (const file of files.slice(0, LISTED)) {
      const titles = selection.titles[file]
      say(`  ${file}${titles === undefined ? "" : ` (${titles.length} test(s) by title)`}`)
    }
    if (files.length > LISTED) {
      say(`  and ${files.length - LISTED} more`)
    }
  }
  let grep = files.length === 0 ? undefined : grepOf(files, selection.titles)
  if (grep !== undefined && grep.length > GREP_LIMIT) {
    say(`the titles make a --grep of ${grep.length} characters, more than a command line holds: every test of the spec files`)
    grep = undefined
  }
  say(["playwright", "test", ...files, ...(grep === undefined ? [] : [`--grep <${grep.length} characters>`]), ...extra].join(" "))
  if (options.print) {
    return 0
  }
  // the CLI of Playwright run by this node, no shell between: the titles reach it as they are, on Windows too
  const cli = path.join(root, "node_modules", "@playwright", "test", "cli.js")
  const args = [cli, "test", ...files, ...(grep === undefined ? [] : ["--grep", grep]), ...extra]
  return spawnSync(process.execPath, args, { cwd: root, stdio: "inherit" }).status ?? 1
}

if (import.meta.main) {
  process.exitCode = main()
}
