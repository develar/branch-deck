import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
import { readFileSync } from "node:fs"
import path from "node:path"
import { test } from "node:test"
import {
  LIGHT_SECONDS,
  MAX_ARTIFACTS,
  artifactManifest,
  buildCommand,
  buildMode,
  prebuiltCommand,
  checkoutExists,
  checkoutPaths,
  climbsFromManifest,
  estimate,
  firstTierProblems,
  firstTierTests,
  globMatches,
  hostCommand,
  watched,
  nextestCommand,
  pointedPaths,
  ownersOf,
  reachedBy,
  recordProblems,
  route,
  runsOf,
  select,
  shellLine,
  testsOf,
  undeclaredReaders,
  weightsOf,
  workspacePackages,
} from "./rust-affected.mjs"

const byText = (a, b) => a.localeCompare(b)

// A workspace of cargo metadata: core ← git (normal) ← cli (normal), tool builds with core's build script and depends
// on nothing, fixtures is a dev dependency of git, app depends on cli through a build dependency, nested lives
// inside core's directory
const METADATA = {
  workspace_root: "/w",
  packages: [
    {
      name: "core",
      manifest_path: "/w/crates/core/Cargo.toml",
      targets: [{ src_path: "/w/crates/core/src/lib.rs" }, { src_path: "/w/crates/core/build.rs" }],
      dependencies: [{ name: "serde", kind: null }],
    },
    { name: "nested", manifest_path: "/w/crates/core/nested/Cargo.toml", targets: [{ src_path: "/w/crates/core/nested/src/lib.rs" }], dependencies: [] },
    {
      name: "git",
      manifest_path: "/w/crates/git/Cargo.toml",
      targets: [{ src_path: "/w/crates/git/src/lib.rs" }],
      dependencies: [
        { name: "core", kind: null, path: "/w/crates/core" },
        { name: "fixtures", kind: "dev", path: "/w/crates/fixtures" },
      ],
    },
    {
      name: "cli",
      manifest_path: "/w/crates/cli/Cargo.toml",
      targets: [{ src_path: "/w/crates/cli/src/main.rs" }],
      dependencies: [{ name: "git", kind: null, path: "/w/crates/git" }],
    },
    {
      name: "fixtures",
      manifest_path: "/w/crates/fixtures/Cargo.toml",
      targets: [{ src_path: "/w/crates/fixtures/src/lib.rs" }],
      dependencies: [{ name: "core", kind: null, path: "/w/crates/core" }],
    },
    {
      name: "tool",
      manifest_path: "/w/crates/tool/Cargo.toml",
      targets: [{ src_path: "/w/crates/tool/src/main.rs" }, { src_path: "/w/crates/tool/../core/build.rs" }],
      dependencies: [],
    },
    {
      name: "app",
      manifest_path: "/w/src-tauri/Cargo.toml",
      targets: [{ src_path: "/w/src-tauri/src/main.rs" }],
      dependencies: [{ name: "cli", kind: "build", path: "/w/crates/cli" }],
    },
  ],
}
const PACKAGES = workspacePackages(METADATA)

const INPUTS = {
  workspace: ["Cargo.toml", "Cargo.lock", ".cargo/**", "crates/*/Cargo.toml"],
  notRust: ["docs/**", "src/**", "package.json", "*.md"],
  readers: [
    { reader: "crates/core/build.rs", packages: ["core", "tool"], dependents: true, inputs: [{ path: "package.json", keys: ["version"] }], why: "the version" },
    { reader: "crates/git/src/spec_test.rs", inputs: ["docs/spec.md", { pointersOf: "crates/core/cases/*.json" }], why: "a spec" },
    { reader: "crates/cli/src/scan_test.rs", tests: "test(/_scan_test::/)", inputs: ["crates/**/*.rs"], why: "a scan" },
    { reader: "crates/fixtures/src/repo_test.rs", later: "a repository per test", inputs: ["docs/repo.md"], why: "a slow reader" },
  ],
  firstTier: [{ file: "crates/git/src/help_test.rs", tests: ["names_every_flag", "names_every_command"], why: "the help" }],
}

function selected(changed, { versionChanged = false, pointed = new Set() } = {}) {
  const selection = select({ packages: PACKAGES, inputs: INPUTS, changed, keyChanged: () => versionChanged, pointed: () => pointed })
  if (selection.workspace !== undefined) {
    return "workspace"
  }
  return Object.fromEntries([...selection.packages].map(([name, entry]) => [name, entry.whole ? "whole" : [...entry.filters].sort(byText)]))
}

test("a glob takes a star within a segment and two stars for any segments", () => {
  assert.ok(globMatches("crates/*/Cargo.toml", "crates/git/Cargo.toml"))
  assert.ok(!globMatches("crates/*/Cargo.toml", "crates/git/sub/Cargo.toml"))
  assert.ok(globMatches("crates/**/*.rs", "crates/git/src/a/b.rs"))
  assert.ok(globMatches("docs/**", "docs/a/b.md"))
  assert.ok(globMatches("*.md", "README.md"))
  assert.ok(!globMatches("*.md", "docs/README.md"))
  assert.ok(globMatches("tsconfig*.json", "tsconfig.app.json"))
})

test("the packages of the metadata keep their workspace dependencies with their kind and their targets from the root", () => {
  const tool = PACKAGES.find(it => it.name === "tool")
  assert.deepEqual(tool.targets, ["crates/tool/src/main.rs", "crates/core/build.rs"])
  assert.deepEqual(PACKAGES.find(it => it.name === "git").deps, [
    { name: "core", kind: "normal" },
    { name: "fixtures", kind: "dev" },
  ])
  assert.deepEqual(PACKAGES.find(it => it.name === "core").deps, [])
})

test("a change reaches the dependents through normal and build edges, and a dev dependent without going on from it", () => {
  assert.deepEqual([...reachedBy(PACKAGES, ["core"])].sort(byText), ["app", "cli", "core", "fixtures", "git"])
  // git has a dev dependency on fixtures: its tests run, but cli, which depends on git, is not built with fixtures
  assert.deepEqual([...reachedBy(PACKAGES, ["fixtures"])].sort(byText), ["fixtures", "git"])
})

test("a path in a package selects it and its dependents, a nested package only itself", () => {
  assert.deepEqual(selected(["crates/git/src/lib.rs"]), { git: "whole", cli: "whole", app: "whole" })
  // and a source of any package runs the scan of every source
  assert.deepEqual(selected(["crates/core/nested/src/lib.rs"]), { nested: "whole", cli: ["test(/_scan_test::/)"] })
  assert.deepEqual(selected(["crates/core/nested/README.md"]), { nested: "whole" })
  // a deleted file still names its package by its path
  assert.deepEqual(selected(["crates/cli/src/gone.rs"]), { cli: "whole", app: "whole" })
})

test("the build script of another package selects that package too", () => {
  assert.deepEqual(Object.keys(selected(["crates/core/build.rs"])).sort(byText), ["app", "cli", "core", "fixtures", "git", "tool"])
})

test("a path of the build, a manifest of a crate or a path outside every list selects the whole workspace", () => {
  assert.equal(selected(["Cargo.lock"]), "workspace")
  assert.equal(selected(["crates/git/Cargo.toml"]), "workspace")
  assert.equal(selected([".cargo/config.toml"]), "workspace")
  assert.equal(selected(["new-root/file.txt"]), "workspace")
  assert.equal(selected(["crates/README.md"]), "workspace")
})

test("a path no Rust test reads selects nothing, and nothing changed runs no tests", () => {
  assert.deepEqual(selected(["docs/guide.md", "src/App.tsx", "README.md"]), {})
  assert.equal(nextestCommand({ workspace: undefined, packages: new Map() }), undefined)
})

test("a key of a JSON input selects its readers only when its value changed", () => {
  assert.deepEqual(selected(["package.json"]), {})
  assert.deepEqual(Object.keys(selected(["package.json"], { versionChanged: true })).sort(byText), ["app", "cli", "core", "fixtures", "git", "tool"])
})

test("a reader's own tests run for its inputs, and the pointers of the cases are its inputs too", () => {
  assert.deepEqual(selected(["docs/spec.md"]), { git: ["test(/^spec_test::/)"] })
  assert.deepEqual(selected(["src/hooks/useThing.ts"], { pointed: new Set(["src/hooks/useThing.ts"]) }), { git: ["test(/^spec_test::/)"] })
  assert.deepEqual(selected(["src/hooks/other.ts"], { pointed: new Set(["src/hooks/useThing.ts"]) }), {})
})

test("a scan runs its tests for a change of any source beside the package of the source", () => {
  assert.deepEqual(selected(["crates/fixtures/src/lib.rs"]), { fixtures: "whole", git: "whole", cli: ["test(/_scan_test::/)"] })
})

test("the tests of a reader are those of its module or binary unless the record names them", () => {
  const owner = { dir: "crates/x" }
  assert.equal(testsOf({ reader: "crates/x/src/a/b_test.rs" }, owner), "test(/^a::b_test::/)")
  assert.equal(testsOf({ reader: "crates/x/src/c_test/mod.rs" }, owner), "test(/^c_test::/)")
  assert.equal(testsOf({ reader: "crates/x/tests/cli.rs" }, owner), "binary(=cli)")
  assert.equal(testsOf({ reader: "crates/x/src/lib.rs" }, owner), undefined)
  assert.equal(testsOf({ reader: "crates/x/src/lib.rs", tests: "test(/y/)" }, owner), "test(/y/)")
  assert.equal(testsOf({ reader: "crates/x/src/a_test.rs", tests: "all" }, owner), undefined)
})

test("the pointers of the cases are the paths of every spec and today value", () => {
  const cases = [
    { id: "a", spec: "openspec/specs/x/spec.md#the-table:1", today: { app: "src/hooks/useThing.ts#useThing", bd: "crates/b/src/c.rs:12#fn c" } },
    { id: "b", spec: ["docs/design/x.md"], given: { spec: "not/a/pointer.md" } },
  ]
  assert.deepEqual([...pointedPaths(cases)].sort(byText), ["crates/b/src/c.rs", "docs/design/x.md", "not/a/pointer.md", "openspec/specs/x/spec.md", "src/hooks/useThing.ts"])
})

test("the command names every package, with a filter only when one is selected in part", () => {
  const whole = (...names) => ({ workspace: undefined, packages: new Map(names.map(name => [name, { whole: true, filters: new Set(), reasons: [] }])) })
  assert.deepEqual(nextestCommand(whole("git", "cli"), ["--no-fail-fast"]), ["cargo", "nextest", "run", "-p", "cli", "-p", "git", "--no-fail-fast"])
  const part = whole("git")
  part.packages.set("cli", { whole: false, filters: new Set(["test(/b/)", "test(/a/)"]), reasons: [] })
  assert.deepEqual(nextestCommand(part), ["cargo", "nextest", "run", "-p", "cli", "-p", "git", "-E", "(package(=cli) & (test(/a/) | test(/b/))) | package(=git)"])
  assert.deepEqual(nextestCommand({ workspace: "Cargo.lock", packages: new Map() }), ["cargo", "nextest", "run", "--workspace"])
})

test("the estimate sums the weights of whole packages and counts a part small", () => {
  const selection = select({ packages: PACKAGES, inputs: INPUTS, changed: ["crates/fixtures/src/lib.rs"], keyChanged: () => false, pointed: () => new Set() })
  assert.equal(estimate(selection, { fixtures: 30, git: 200, cli: 900 }), 240)
})

test("the first tier is the tests of each reader outside its package, but a compiled read or a later one, and the checks of texts it lists", () => {
  const skill = { file: "crates/cli/src/skill_test.rs", except: ["runs_every_command"], why: "the skill" }
  const tier = firstTierTests({ ...INPUTS, firstTier: [...INPUTS.firstTier, skill] }, PACKAGES)
  assert.deepEqual(Object.fromEntries([...tier].map(([name, filters]) => [name, [...filters].sort(byText)])), {
    git: ["test(/^help_test::(names_every_flag|names_every_command)$/)", "test(/^spec_test::/)"],
    cli: ["(test(/^skill_test::/) - test(/^skill_test::(runs_every_command)$/))", "test(/_scan_test::/)"],
  })
})

test("an entry of the first tier names a module of a library and the tests it has, and says why", () => {
  const texts = { "crates/git/src/help_test.rs": "fn names_every_flag() {}\nfn names_every_command_and_more() {}", "crates/git/build.rs": "" }
  const readText = file => {
    if (texts[file] === undefined) {
      throw new Error(`no ${file}`)
    }
    return texts[file]
  }
  const problems = firstTierProblems({
    packages: PACKAGES,
    readText,
    inputs: {
      readers: [{ reader: "crates/git/src/x_test.rs", later: true }],
      firstTier: [
        { file: "crates/git/src/help_test.rs", tests: ["names_every_flag", "names_every_command"], except: ["gone"] },
        { file: "crates/git/src/gone_test.rs", why: "x" },
        { file: "crates/git/build.rs", why: "x" },
      ],
    },
  })
  assert.deepEqual(problems, [
    "crates/git/src/help_test.rs: no test names_every_command",
    "crates/git/src/help_test.rs: no test gone",
    "crates/git/src/help_test.rs: an entry says why",
    "crates/git/src/gone_test.rs: no module of a library",
    "crates/git/build.rs: no module of a library",
    "crates/git/src/x_test.rs: later says why",
  ])
})

test("the owners of a path are the package that holds it and those that take it as a target", () => {
  assert.deepEqual(ownersOf(PACKAGES, "crates/core/build.rs").sort(byText), ["core", "tool"])
  assert.deepEqual(ownersOf(PACKAGES, "crates/core/nested/src/lib.rs"), ["nested"])
  assert.deepEqual(ownersOf(PACKAGES, "docs/x.md"), [])
})

function runs(changed, { extra = [], weights = {} } = {}) {
  const selection = select({ packages: PACKAGES, inputs: INPUTS, changed, keyChanged: () => false, pointed: () => new Set() })
  const owners = new Set(changed.flatMap(file => ownersOf(PACKAGES, file)))
  return runsOf(selection, { packages: PACKAGES, firstTier: firstTierTests(INPUTS, PACKAGES), owners, weights, extra })
}

test("the first run is the checks of texts and the packages of the changed files, the rest runs what it did not", () => {
  const [first, rest, ...more] = runs(["crates/core/src/lib.rs"], { extra: ["--no-fail-fast"], weights: { core: 5, git: 300, cli: 50 } })
  assert.equal(more.length, 0)
  assert.deepEqual(first, {
    tier: "first",
    command: [
      "cargo",
      "nextest",
      "run",
      "-p",
      "cli",
      "-p",
      "core",
      "-p",
      "git",
      "-E",
      "(package(=cli) & (test(/_scan_test::/))) | package(=core) | (package(=git) & (test(/^help_test::(names_every_flag|names_every_command)$/) | test(/^spec_test::/)))",
      "--no-tests=pass",
      "--no-fail-fast",
    ],
    seconds: 5 + 10 + 20,
  })
  assert.deepEqual(rest, {
    tier: "rest",
    command: ["cargo", "nextest", "run", "-p", "app", "-p", "cli", "-p", "fixtures", "-p", "git", "-E", `not (${filterOf(first)})`, "--no-tests=pass", "--no-fail-fast"],
    seconds: 5 + 300 + 50 + 60 * 2 - first.seconds,
  })
})

const filterOf = run => run.command[run.command.indexOf("-E") + 1]

test("a selection the first tier covers has no rest, a part of a package is the rest beside it, and a filter after -- is one run", () => {
  assert.deepEqual(
    runs(["docs/spec.md"]).map(it => it.tier),
    ["first"],
  )
  const [first, rest] = runs(["crates/fixtures/src/lib.rs"])
  assert.equal(
    filterOf(first),
    "(package(=cli) & (test(/_scan_test::/))) | package(=fixtures) | (package(=git) & (test(/^help_test::(names_every_flag|names_every_command)$/) | test(/^spec_test::/)))",
  )
  assert.deepEqual(rest.command.slice(0, 6), ["cargo", "nextest", "run", "-p", "git", "-E"])
  assert.deepEqual(
    runs(["docs/repo.md"]).map(it => it.tier),
    ["all"],
  )
  const [spec, later] = runs(["docs/repo.md", "docs/spec.md"])
  assert.deepEqual(spec.command.slice(3, 7), ["-p", "git", "-E", "(package(=git) & (test(/^spec_test::/)))"])
  assert.deepEqual(later.command.slice(3, 7), ["-p", "fixtures", "-E", "((package(=fixtures) & (test(/^repo_test::/)))) - ((package(=git) & (test(/^spec_test::/))))"])
  assert.deepEqual(
    runs(["crates/core/src/lib.rs"], { extra: ["-E", "test(/x/)"] }).map(it => it.tier),
    ["all"],
  )
  assert.deepEqual(
    runs(["crates/core/src/lib.rs"], { extra: ["--no-run"] }).map(it => it.tier),
    ["all"],
  )
  assert.deepEqual(runs(["docs/other.md"]), [])
})

test("on a host both tiers are one run of a shell, the rest only once the first passed", () => {
  const two = runs(["crates/core/src/lib.rs"])
  const [shell, flag, script] = hostCommand(two)
  assert.deepEqual([shell, flag], ["sh", "-c"])
  assert.equal(script, `${shellLine(watched(two[0].command))} && echo 'rust:affected: the first tier passed, the rest runs' >&2 && ${shellLine(watched(two[1].command))}`)
  assert.equal(shellLine(["cargo", "-E", "test(/^a::(b|c)$/)", "it's"]), `cargo -E 'test(/^a::(b|c)$/)' 'it'\\''s'`)
  const one = runs(["docs/spec.md"])
  assert.deepEqual(hostCommand(one), ["node", "scripts/nextest-watch.mjs", "--", ...one[0].command])
})

test("each run of nextest goes through the watch that samples a test that hangs, another command as it is", () => {
  assert.deepEqual(watched(["cargo", "nextest", "run", "-p", "a"]), ["node", "scripts/nextest-watch.mjs", "--", "cargo", "nextest", "run", "-p", "a"])
  assert.deepEqual(watched(["cargo", "nextest", "list", "-p", "a"]), ["cargo", "nextest", "list", "-p", "a"])
})

test("a change of the build runs the first tier over its packages and the rest as the whole workspace", () => {
  const [first, rest] = runs(["Cargo.lock"])
  assert.deepEqual(first.command.slice(0, 7), ["cargo", "nextest", "run", "-p", "cli", "-p", "git"])
  assert.deepEqual(rest.command.slice(0, 5), ["cargo", "nextest", "run", "--workspace", "-E"])
  assert.equal(rest.command[5], `not (${filterOf(first)})`)
})

test("a small run goes to the host at once, a larger one under the measure of its size, CI and a run of the host here", () => {
  const at = (seconds, more = {}) => route({ here: false, env: {}, hostSet: true, seconds, workspace: false, explicitBase: false, ...more })
  assert.deepEqual(at(LIGHT_SECONDS), { where: "host", target: "any" })
  assert.deepEqual(at(LIGHT_SECONDS + 1), { where: "host", target: "any", measureAs: "rust-affected-m" })
  assert.deepEqual(at(5000), { where: "host", target: "any", measureAs: "rust-affected-l" })
  assert.deepEqual(at(5000, { explicitBase: true }), { where: "host", target: "any", measureAs: "rust-affected-l-base" })
  assert.deepEqual(at(5, { workspace: true }), { where: "host", target: "any", measureAs: "rust-affected-w" })
  assert.deepEqual(at(5000, { hostSet: false }), { where: "host", target: "studio", measureAs: "rust-affected-l" })
  assert.deepEqual(at(5000, { env: { CI: "true" } }), { where: "here" })
  assert.deepEqual(at(5000, { env: { BD_HOST_RUN: "1-2" } }), { where: "here" })
  assert.deepEqual(at(5000, { here: true }), { where: "here" })
  assert.equal(at(5000, { hostSet: undefined }).where, "here")
})

test("with --build here a middle or large run builds here under its class with -prebuilt, a small one, the workspace and words after -- build on the host", () => {
  const at = (seconds, more = {}) => route({ here: false, env: {}, hostSet: true, seconds, workspace: false, explicitBase: false, build: "here", ...more })
  assert.deepEqual(at(LIGHT_SECONDS + 1), { where: "host", target: "any", measureAs: "rust-affected-m-prebuilt", build: "here" })
  assert.deepEqual(at(5000, { explicitBase: true }), { where: "host", target: "any", measureAs: "rust-affected-l-prebuilt-base", build: "here" })
  assert.deepEqual(at(LIGHT_SECONDS), { where: "host", target: "any" })
  assert.deepEqual(at(5, { workspace: true }), { where: "host", target: "any", measureAs: "rust-affected-w" })
  assert.deepEqual(at(5000, { extra: ["--no-capture"] }), { where: "host", target: "any", measureAs: "rust-affected-l" })
  assert.deepEqual(at(5000, { here: true }), { where: "here" })
  assert.deepEqual(at(5000, { build: "host" }), { where: "host", target: "any", measureAs: "rust-affected-l" })
  assert.equal(buildMode(undefined, {}), "host")
  assert.equal(buildMode(undefined, { BD_RUST_AFFECTED_BUILD: "here" }), "here")
  assert.equal(buildMode("host", { BD_RUST_AFFECTED_BUILD: "here" }), "host")
  assert.throws(() => buildMode("there", {}), /--build there: here or host/)
})

test("a run of prebuilt binaries reuses the build of this machine and puts its packages into the filter, in a shell that expands the set", () => {
  const reuse = [
    "--binaries-metadata",
    "$BD_HOST_ARTIFACTS/nextest/binaries.json",
    "--cargo-metadata",
    "$BD_HOST_ARTIFACTS/nextest/cargo.json",
    "--target-dir-remap",
    "$BD_HOST_ARTIFACTS/target",
    "--workspace-remap",
    ".",
  ]
  assert.deepEqual(prebuiltCommand(["cargo", "nextest", "run", "-p", "a", "-p", "b", "-E", "not (test(/x/))", "--no-tests=pass"]), [
    "cargo",
    "nextest",
    "run",
    ...reuse,
    "-E",
    "(package(=a) | package(=b)) & (not (test(/x/)))",
    "--no-tests=pass",
  ])
  assert.deepEqual(prebuiltCommand(["cargo", "nextest", "run", "-p", "a"]), ["cargo", "nextest", "run", ...reuse, "-E", "package(=a)"])
  assert.throws(() => prebuiltCommand(["cargo", "nextest", "run", "--workspace", "-E", "x"]), /whole workspace/)
  const one = [{ tier: "all", command: prebuiltCommand(["cargo", "nextest", "run", "-p", "a"]), seconds: 300 }]
  assert.deepEqual(hostCommand(one), [
    "sh",
    "-c",
    `node scripts/nextest-watch.mjs -- cargo nextest run --binaries-metadata "$BD_HOST_ARTIFACTS/nextest/binaries.json" --cargo-metadata "$BD_HOST_ARTIFACTS/nextest/cargo.json" --target-dir-remap "$BD_HOST_ARTIFACTS/target" --workspace-remap . -E 'package(=a)'`,
  ])
  // one build of the packages of both tiers, each once
  const tiers = [{ command: ["cargo", "nextest", "run", "-p", "b", "-p", "a", "-E", "test(/x/)"] }, { command: ["cargo", "nextest", "run", "-p", "c", "-p", "a"] }]
  assert.deepEqual(buildCommand(tiers), ["cargo", "nextest", "list", "--list-type", "binaries-only", "--message-format", "json", "--locked", "-p", "a", "-p", "b", "-p", "c"])
})

test("the artifact set of a build is its binaries, its out directories and linked paths under target/, and the metadata of nextest", () => {
  const binaries = {
    "rust-build-meta": {
      "target-directory": "/w/target",
      "build-directory": "/w/target",
      "non-test-binaries": { "path+file:///w/crates/cli#0.1.0": [{ name: "brd", kind: "bin-exe", path: "debug/brd" }] },
      "build-script-out-dirs": { "path+file:///w/crates/cli#0.1.0": "debug/build/cli/1/out" },
      "linked-paths": ["debug/build/sys/2/out"],
    },
    "rust-binaries": { "cli::cli": { "binary-path": "/w/target/debug/deps/cli-3" } },
  }
  const dirs = { "debug/build/cli/1/out": ["debug/build/cli/1/out/help.txt"], "debug/build/sys/2/out": ["debug/build/sys/2/out/libsys.a", "debug/build/sys/2/out/lib/x.dylib"] }
  const files = { filesOf: dir => dirs[dir] ?? [], binariesFile: "b.json", cargoFile: "c.json" }
  assert.deepEqual(artifactManifest(binaries, files).entries, [
    { path: "target/debug/brd", file: "debug/brd" },
    { path: "target/debug/build/cli/1/out/help.txt", file: "debug/build/cli/1/out/help.txt" },
    { path: "target/debug/build/sys/2/out/lib/x.dylib", file: "debug/build/sys/2/out/lib/x.dylib" },
    { path: "target/debug/build/sys/2/out/libsys.a", file: "debug/build/sys/2/out/libsys.a" },
    { path: "target/debug/deps/cli-3", file: "debug/deps/cli-3" },
    { path: "nextest/binaries.json", file: "b.json" },
    { path: "nextest/cargo.json", file: "c.json" },
  ])
  const meta = binaries["rust-build-meta"]
  assert.match(artifactManifest({ ...binaries, "rust-build-meta": { ...meta, "build-directory": "/w/build" } }, files).why, /build directory \/w\/build/)
  assert.match(artifactManifest({ ...binaries, "rust-binaries": { x: { "binary-path": "/elsewhere/x" } } }, files).why, /outside the target directory/)
  const many = { filesOf: () => Array.from({ length: MAX_ARTIFACTS }, (_, at) => `debug/build/sys/2/out/${at}`), binariesFile: "b.json", cargoFile: "c.json" }
  assert.match(artifactManifest(binaries, many).why, new RegExp(`more than the ${MAX_ARTIFACTS}`))
})

test("the weights of a JUnit report sum the tests of each package, an integration binary in its package", () => {
  const xml = `<testsuites><testsuite name="git"><testcase name="a" time="1.5"/><testcase name="b" time="2"/></testsuite><testsuite name="git::cli"><testcase name="c" time="3"/></testsuite><testsuite name="cli"><testcase name="d" time="0.2"/></testsuite></testsuites>`
  assert.deepEqual(weightsOf(xml), { cli: 0, git: 7 })
  const log = [
    "    Starting 4 tests across 3 binaries",
    "        PASS [   1.500s] (  1/4) git a",
    "        PASS [   2.000s] ( 2/4) git::cli c",
    "        FAIL [  10.400s] (3/4) cli d",
    "     TIMEOUT [ 300.017s] (4/4) cli e",
    "     Summary [ 312.000s] 4 tests run: 2 passed, 1 failed, 1 timed out",
    "        FAIL [  10.400s] (3/4) cli d",
  ].join("\n")
  assert.deepEqual(weightsOf(log), { cli: 10, git: 4 })
})

// The guard on a checkout of files: a build script reads package.json outside its package, a test reads a fixture of
// the package it depends on, a test of a range parses "..", a scan climbs from its manifest, and a test checks a path
// that names a directory of the checkout as its data, which the guard cannot tell from a read
const FILES = {
  "crates/core/build.rs": `const PACKAGE_JSON: &str = "../../package.json";`,
  "crates/git/src/fixture_test.rs": `const F: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/data/x.json"));`,
  "crates/git/src/range.rs": `fn split(text: &str) { text.split_once(".."); }`,
  "crates/cli/src/scan_test.rs": `let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();`,
  "crates/fixtures/src/data_test.rs": `assert!(!inner("x/../../.."));`,
}
const TREE = new Set(["package.json", "crates", "crates/core", "crates/core/data", "crates/core/data/x.json", "crates/git", "crates/cli", "crates/fixtures", "."])
const exists = Object.assign(file => TREE.has(file), { file: file => TREE.has(file) && /\.\w+$/.test(file) })
const guard = readers => undeclaredReaders({ files: Object.keys(FILES), readText: file => FILES[file], exists, packages: PACKAGES, inputs: { ...INPUTS, readers } })

test("the guard names a read outside the package that no record declares, and a record that declares no read", () => {
  assert.deepEqual(guard([]), [
    { file: "crates/core/build.rs", path: "package.json" },
    { file: "crates/cli/src/scan_test.rs", path: "crates" },
    { file: "crates/fixtures/src/data_test.rs", path: "crates" },
    { file: "crates/fixtures/src/data_test.rs", path: "." },
  ])
  const readers = [
    { reader: "crates/core/build.rs", inputs: [{ path: "package.json", keys: ["version"] }] },
    { reader: "crates/cli/src/scan_test.rs", inputs: ["crates/**/*.rs"] },
    { reader: "crates/fixtures/src/data_test.rs", inputs: [] },
  ]
  assert.deepEqual(guard(readers), [])
  // the record of a file that reads nothing outside is stale; one that reads through a file of the config is not
  assert.deepEqual(guard([...readers, { reader: "crates/git/src/range.rs", inputs: [] }]), [{ file: "crates/git/src/range.rs", stale: true }])
  assert.deepEqual(guard([...readers, { reader: "crates/git/src/range.rs", through: "x.json", inputs: [] }]), [])
  // a record whose inputs do not cover the file it reads still names it
  assert.deepEqual(guard([{ reader: "crates/core/build.rs", inputs: ["docs/**"] }, ...readers.slice(1)]), [{ file: "crates/core/build.rs", path: "package.json" }])
})

test("a climb from the manifest is one in its statement, split over lines too, or through a let or a function of it", () => {
  const run = `std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_else(|| env!("CARGO_MANIFEST_DIR").into())`
  assert.ok(climbsFromManifest(`let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();`))
  assert.ok(climbsFromManifest(`let workspace = PathBuf::from(${run})\n    .ancestors()\n    .nth(2);`))
  assert.ok(climbsFromManifest(`let manifest = PathBuf::from(${run});\n  let root = manifest.parent().unwrap();`))
  assert.ok(climbsFromManifest(`fn crate_dir() -> PathBuf {\n  PathBuf::from(${run})\n}\nfn workspace() -> PathBuf {\n  crate_dir().ancestors().nth(2)\n}`))
  // the directory itself, and a climb of another path beside it, are none
  assert.ok(!climbsFromManifest(`let dir = PathBuf::from(${run});\nlet other = Path::new("x").parent();\nlet up = dirty.parent();`))
  assert.ok(!climbsFromManifest(`fn crate_dir() -> PathBuf {\n  PathBuf::from(${run})\n}\nfn f() { crate_dir().join("src"); other().parent(); }`))
})

test("a path of the checkout is a file git knows or a directory above one, so a build output git ignores is no read", () => {
  const exists = checkoutExists(["crates/core/build.rs", "crates/core/data/x.json", "package.json"])
  assert.deepEqual(
    [".", "crates", "crates/core/data", "package.json", "crates/cor", "dist-air", "target/dist-air.builds"].map(it => exists(it)),
    [true, true, true, true, false, false, false],
  )
  assert.deepEqual([exists.file("package.json"), exists.file("crates/core")], [true, false])
  const files = { "crates/core/build.rs": `let dist = manifest.join("../../dist-air");` }
  const scan = (known, readers) =>
    undeclaredReaders({ files: Object.keys(files), readText: file => files[file], exists: checkoutExists(known), packages: PACKAGES, inputs: { ...INPUTS, readers } })
  // a directory of the checkout is a read; the same literal on a path git ignores (no file of it listed) is none, and its record is stale
  assert.deepEqual(scan([...Object.keys(files), "dist-air/index.html"], []), [{ file: "crates/core/build.rs", path: "dist-air" }])
  assert.deepEqual(scan(Object.keys(files), []), [])
  assert.deepEqual(scan(Object.keys(files), [{ reader: "crates/core/build.rs", inputs: [] }]), [{ file: "crates/core/build.rs", stale: true }])
})

test("a record names a reader, packages and plain inputs that exist, and why", () => {
  const files = new Set(["crates/core/build.rs", "package.json"])
  const problems = recordProblems({
    packages: PACKAGES,
    exists: file => files.has(file),
    inputs: {
      readers: [
        { reader: "crates/core/build.rs", packages: ["core", "gone"], inputs: [{ path: "package.json" }, "missing.txt", "docs/**"] },
        { reader: "crates/x.rs", inputs: [], why: "x" },
      ],
    },
  })
  assert.deepEqual(problems, [
    "crates/core/build.rs: no package gone",
    "crates/core/build.rs: no file missing.txt",
    "crates/core/build.rs: a record says why",
    "crates/x.rs: no such reader",
  ])
})

test("the sources of this checkout read nothing outside their packages that .config/rust-test-inputs.json does not declare", () => {
  const root = execFileSync("git", ["rev-parse", "--show-toplevel"], { encoding: "utf8" }).trim()
  const packages = workspacePackages(
    JSON.parse(execFileSync("cargo", ["metadata", "--no-deps", "--offline", "--format-version", "1"], { cwd: root, encoding: "utf8", maxBuffer: 64 << 20 })),
  )
  const inputs = JSON.parse(readFileSync(path.join(root, ".config/rust-test-inputs.json"), "utf8"))
  const checkout = checkoutPaths(root)
  const exists = checkout.exists
  const files = checkout.files.filter(file => /^(crates|src-tauri)\//.test(file) && file.endsWith(".rs"))
  assert.deepEqual(undeclaredReaders({ files, readText: file => readFileSync(path.join(root, file), "utf8"), exists, packages, inputs }), [])
  assert.deepEqual(recordProblems({ inputs, packages, exists }), [])
  assert.deepEqual(firstTierProblems({ inputs, packages, readText: file => readFileSync(path.join(root, file), "utf8") }), [])
})
