// The Rust tests a change can break, and their run: the packages of the changed paths with the packages that depend
// on them (`cargo metadata`), the readers of files outside their package (`.config/rust-test-inputs.json`), and the
// whole workspace for a change of the build itself. No Rust input changed: no Rust tests. It runs in two tiers: first
// the checks of texts, sources and registries and the packages of the changed files, in seconds, then, once they
// passed, the rest. Each run goes to a host by its estimated cost (`.config/rust-test-weights.json`): a small one
// starts there at once, a larger one waits for the heavy turn under a measure of its size. With `--build here`
// (`BD_RUST_AFFECTED_BUILD=here`) a run of the middle or the large size builds its test binaries on this machine and
// sends them with `brd-host run --artifacts`, so the host only runs them.
// docs/contributing/checks.md#the-affected-tests says why each rule is so.
// Run: `pnpm rust:affected [--base <rev>] [--print] [--here] [--build here|host] [-- <nextest arguments>]`.
import { execFileSync, spawnSync } from "node:child_process"
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs"
import path from "node:path"
import { SAMPLES_DIR } from "./nextest-watch.mjs"
import { testCases } from "./slowest-tests.mjs"

const INPUTS = ".config/rust-test-inputs.json"
const WEIGHTS = ".config/rust-test-weights.json"
/** The summed seconds of tests a run may take and still start at once, beside the heavy runs of the host */
export const LIGHT_SECONDS = 120
/** The summed seconds of tests of the middle measure class; past them a run is of the large one */
export const MIDDLE_SECONDS = 1200
/** The seconds a filtered part of a package counts, and a package that no weight names */
const PART_SECONDS = 10
const UNKNOWN_SECONDS = 60
/** The most files of an artifact set (`MAX_ARTIFACTS` of host-link): a larger build stays on the host */
export const MAX_ARTIFACTS = 4096
/** The directory of the artifact set on the host, which the command of a prebuilt run reads through the shell */
const ARTIFACTS = "$BD_HOST_ARTIFACTS"
/** The paths of the metadata of nextest in the artifact set, beside the files of `target/` under `target/` */
const BINARIES_METADATA = "nextest/binaries.json"
const CARGO_METADATA = "nextest/cargo.json"
/** The reuse of a build of another machine: nextest runs the binaries of the set over the checkout of the run */
const REUSE_ARGS = [
  "--binaries-metadata",
  `${ARTIFACTS}/${BINARIES_METADATA}`,
  "--cargo-metadata",
  `${ARTIFACTS}/${CARGO_METADATA}`,
  "--target-dir-remap",
  `${ARTIFACTS}/target`,
  "--workspace-remap",
  ".",
]
/** The codes of a client that cannot send an artifact set to the host, after which the run builds there */
const UNFIT_CODES = new Set(["predates", "platform"])

/** Whether `pattern` (`*` within a segment, `**` any segments) matches the slash-separated `file` */
export function globMatches(pattern, file) {
  const segment = (p, v) => {
    if (p.length === 0) {
      return v.length === 0
    }
    if (p[0] === "*") {
      for (let at = 0; at <= v.length; at++) {
        if (segment(p.slice(1), v.slice(at))) {
          return true
        }
      }
      return false
    }
    return v.length > 0 && p[0] === v[0] && segment(p.slice(1), v.slice(1))
  }
  const parts = (p, v) => {
    if (p.length === 0) {
      return v.length === 0
    }
    if (p[0] === "**") {
      return parts(p.slice(1), v) || (v.length > 0 && parts(p, v.slice(1)))
    }
    return v.length > 0 && segment(p[0], v[0]) && parts(p.slice(1), v.slice(1))
  }
  return parts(pattern.split("/"), file.split("/"))
}

/** The order of paths and names, as `sort` needs a comparator */
export const byText = (a, b) => a.localeCompare(b)

const slash = text => text.split(path.sep).join("/")

/**
 * The paths of the checkout as git knows them, `files` (tracked and untracked but not ignored), as `exists` of
 * `undeclaredReaders` and `recordProblems`: a file of the list, a directory above one, or the root `.`. A path git
 * ignores, a build output such as `dist-air`, is none, so the guard reads the same in a fresh clone as in a built one
 */
export function checkoutExists(files) {
  const known = new Set(files)
  const dirs = new Set(["."])
  for (const file of files) {
    for (let dir = path.posix.dirname(file); dir !== "." && !dirs.has(dir); dir = path.posix.dirname(dir)) {
      dirs.add(dir)
    }
  }
  return Object.assign(file => known.has(file) || dirs.has(file), { file: file => known.has(file) })
}

/** The files of the checkout at `root` that are on the disk (`git ls-files` keeps a tracked file deleted in the working tree), with their `checkoutExists` */
export function checkoutPaths(root) {
  const listed = execFileSync("git", ["ls-files", "-z", "--cached", "--others", "--exclude-standard"], { cwd: root, encoding: "utf8", maxBuffer: 64 << 20 })
  const files = [...new Set(listed.split("\0").filter(Boolean))].filter(file => existsSync(path.join(root, file)))
  return { files, exists: checkoutExists(files) }
}

/**
 * The packages of `cargo metadata`, paths relative to the workspace root: `{name, dir, targets, deps: [{name, kind}]}`,
 * `deps` only the path dependencies of the workspace, `kind` "normal", "build" or "dev"
 */
export function workspacePackages(metadata) {
  const root = metadata.workspace_root
  const relative = file => slash(path.relative(root, path.resolve(file)))
  const byDir = new Map(metadata.packages.map(it => [relative(path.dirname(it.manifest_path)), it.name]))
  return metadata.packages.map(it => ({
    name: it.name,
    dir: relative(path.dirname(it.manifest_path)),
    targets: it.targets.map(target => relative(target.src_path)),
    deps: it.dependencies.filter(dep => dep.path !== undefined && byDir.has(relative(dep.path))).map(dep => ({ name: byDir.get(relative(dep.path)), kind: dep.kind ?? "normal" })),
  }))
}

/** The package whose directory holds `file` (the longest one), or undefined */
export function packageOf(packages, file) {
  let best
  for (const it of packages) {
    if ((file === it.dir || file.startsWith(`${it.dir}/`)) && (best === undefined || it.dir.length > best.dir.length)) {
      best = it
    }
  }
  return best
}

/**
 * The packages whose tests a change of `names` reaches: the packages and those that depend on them through normal and
 * build dependencies, transitively, and then the packages with a dev dependency on one of these, which no package
 * depends on in turn (a dev dependency builds only the tests of its package)
 */
export function reachedBy(packages, names) {
  const reached = new Set(names)
  let grew = true
  while (grew) {
    grew = false
    for (const it of packages) {
      if (!reached.has(it.name) && it.deps.some(dep => dep.kind !== "dev" && reached.has(dep.name))) {
        reached.add(it.name)
        grew = true
      }
    }
  }
  for (const it of packages) {
    if (it.deps.some(dep => dep.kind === "dev" && reached.has(dep.name))) {
      reached.add(it.name)
    }
  }
  return reached
}

/** The paths that the `spec` and `today` pointers of the scenario cases name: `path#text`, `path:line#text`, `path` */
export function pointedPaths(cases) {
  const paths = new Set()
  const walk = (value, pointer) => {
    if (typeof value === "string") {
      if (pointer) {
        paths.add(value.split("#")[0].replace(/:\d+$/, ""))
      }
    } else if (Array.isArray(value)) {
      value.forEach(it => walk(it, pointer))
    } else if (value !== null && typeof value === "object") {
      for (const [key, it] of Object.entries(value)) {
        walk(it, pointer || key === "spec" || key === "today")
      }
    }
  }
  walk(cases, false)
  return paths
}

/** The packages whose own file `file` is: the package whose directory holds it and those that take it as a target */
export function ownersOf(packages, file) {
  const owners = packages.filter(it => it.targets.includes(file)).map(it => it.name)
  const owner = packageOf(packages, file)
  if (owner !== undefined) {
    owners.push(owner.name)
  }
  return [...new Set(owners)]
}

/**
 * What the changed paths select. `context`: `{packages, inputs, changed, keyChanged(path, keys), pointed(glob)}`.
 * The answer: `{workspace: reason?, packages: Map<name, {whole, filters: Set, reasons: []}>}`
 */
export function select(context) {
  const { packages, inputs, changed } = context
  const selected = new Map()
  const add = (name, filter, reason) => {
    const entry = selected.get(name) ?? { whole: false, filters: new Set(), reasons: [] }
    if (filter === undefined) {
      entry.whole = true
    } else {
      entry.filters.add(filter)
    }
    if (entry.reasons.length < 3) {
      entry.reasons.push(reason)
    }
    selected.set(name, entry)
  }
  const reach = (names, reason) => {
    for (const name of reachedBy(packages, names)) {
      add(name, undefined, reason)
    }
  }
  for (const file of changed) {
    const workspace = inputs.workspace.find(pattern => globMatches(pattern, file))
    if (workspace !== undefined) {
      return { workspace: `${file} (${workspace}) builds every package`, packages: new Map() }
    }
    const records = inputs.readers.filter(record => record.inputs.some(input => inputMatches(context, input, file)))
    for (const record of records) {
      const owner = packageOf(packages, record.reader)
      const names = record.packages ?? [owner.name]
      const reason = `${file}, read by ${record.reader}`
      if (record.dependents) {
        reach(names, reason)
      } else {
        names.forEach(name => add(name, testsOf(record, owner), reason))
      }
    }
    const owners = ownersOf(packages, file)
    if (owners.length > 0) {
      reach(owners, file)
    } else if (records.length === 0 && !inputs.notRust.some(pattern => globMatches(pattern, file))) {
      return { workspace: `${file} is neither in a package nor in notRust of ${INPUTS}`, packages: new Map() }
    }
  }
  return { workspace: undefined, packages: selected }
}

/**
 * The nextest filter of the tests a record names: its `tests`, the whole package for "all", else the tests of the
 * reader's own module (`src/a/b_test.rs`: `test(/^a::b_test::/)`) or binary (`tests/x.rs`: `binary(=x)`), and the
 * whole package for any other reader
 */
export function testsOf(record, owner) {
  if (record.tests === "all") {
    return undefined
  }
  if (record.tests !== undefined) {
    return record.tests
  }
  const module = moduleOf(record.reader, owner)
  if (module !== undefined && module.endsWith("_test")) {
    return `test(/^${module}::/)`
  }
  const binary = /^tests\/([^/]+)\.rs$/.exec(record.reader.slice(owner.dir.length + 1))?.[1]
  return binary === undefined ? undefined : `binary(=${binary})`
}

/** The path of the module of a source of the library of `owner` (`src/a/b.rs`, `src/a/b/mod.rs`: `a::b`), or undefined */
function moduleOf(file, owner) {
  return /^src\/(.+)\.rs$/
    .exec(file.slice(owner.dir.length + 1))?.[1]
    ?.replace(/\/mod$/, "")
    .replaceAll("/", "::")
}

/**
 * The tests of the first tier, by package (`Map<name, Set<filter>>`): the checks of texts, sources and registries, which
 * start no git and take milliseconds each, so that a stale text fails in seconds and not after an hour of behaviour
 * tests. They are the tests of each record of a reader outside its package (the scans of every source, a spec or a
 * corpus a test compares; not a record with `dependents`, whose read is compiled in, nor one with `later`, which says
 * why its tests are too slow for it), and each entry of `firstTier`, a check of texts inside its package: the tests of
 * the module of its `file`, or those of it that `tests` names, without those `except` names (a slow test beside them)
 */
export function firstTierTests(inputs, packages) {
  const tier = new Map()
  const add = (name, filter) => tier.set(name, (tier.get(name) ?? new Set()).add(filter))
  for (const record of inputs.readers) {
    const owner = packageOf(packages, record.reader)
    const filter = record.dependents || record.later !== undefined || owner === undefined ? undefined : testsOf(record, owner)
    if (filter !== undefined) {
      for (const name of record.packages ?? [owner.name]) {
        add(name, filter)
      }
    }
  }
  for (const entry of inputs.firstTier ?? []) {
    const owner = packageOf(packages, entry.file)
    const module = owner === undefined ? undefined : moduleOf(entry.file, owner)
    if (module !== undefined) {
      const tests = entry.tests === undefined ? `test(/^${module}::/)` : `test(/^${module}::(${entry.tests.join("|")})$/)`
      add(owner.name, entry.except === undefined ? tests : `(${tests} - test(/^${module}::(${entry.except.join("|")})$/))`)
    }
  }
  return tier
}

/**
 * The problems of the entries of `firstTier`: a file that is no module of a library, a test of `tests` or `except` it
 * lacks, no why; and a `later` of a record that is not its why
 */
export function firstTierProblems({ inputs, packages, readText }) {
  const problems = []
  for (const entry of inputs.firstTier ?? []) {
    const owner = packageOf(packages, entry.file)
    let text
    try {
      text = readText(entry.file)
    } catch {
      text = undefined
    }
    if (text === undefined || owner === undefined || moduleOf(entry.file, owner) === undefined) {
      problems.push(`${entry.file}: no module of a library`)
      continue
    }
    for (const name of [...(entry.tests ?? []), ...(entry.except ?? [])]) {
      if (!new RegExp(`\\bfn ${name}\\(`).test(text)) {
        problems.push(`${entry.file}: no test ${name}`)
      }
    }
    if (entry.why === undefined) {
      problems.push(`${entry.file}: an entry says why`)
    }
  }
  for (const record of inputs.readers) {
    if (record.later !== undefined && typeof record.later !== "string") {
      problems.push(`${record.reader}: later says why`)
    }
  }
  return problems
}

/** Whether `word` names a path of the artifact set on the host, which the shell of the run expands */
const isArtifactsWord = word => word === ARTIFACTS || word.startsWith(`${ARTIFACTS}/`)

/**
 * A command as a line a shell reads: a word with a character the shell would read otherwise in single quotes, a path
 * of the artifact set in double quotes, so the shell of the host expands `$BD_HOST_ARTIFACTS`
 */
export function shellLine(command) {
  return command
    .map(word => {
      if (isArtifactsWord(word) && /^[\w./=:@$-]+$/.test(word)) {
        return `"${word}"`
      }
      return /^[\w./=:@-]+$/.test(word) ? word : `'${word.replaceAll("'", "'\\''")}'`
    })
    .join(" ")
}

/**
 * The command of the runs on a host: the one run, or both tiers in one shell, the rest only once the first passed, so
 * that they wait once for the turn of the host, build once in one slot, and a `brd-host wait` follows both. A run of
 * prebuilt binaries goes through a shell too, which expands the path of its artifact set
 */
export function hostCommand(runs) {
  if (runs.length === 1) {
    const command = watched(runs[0].command)
    return command.some(isArtifactsWord) ? ["sh", "-c", shellLine(command)] : command
  }
  return ["sh", "-c", runs.map(it => shellLine(watched(it.command))).join(" && echo 'rust:affected: the first tier passed, the rest runs' >&2 && ")]
}

/**
 * A run of nextest through `scripts/nextest-watch.mjs`, which samples a test that hangs before nextest kills it into
 * `target/nextest-samples/` (a host fetches them back); another command as it is
 */
export function watched(command) {
  return command[0] === "cargo" && command[1] === "nextest" && command[2] === "run" ? ["node", "scripts/nextest-watch.mjs", "--", ...command] : command
}

/** The options after `--` that take the run as it is, in one run: a filter of their own, a build without a run */
const ONE_RUN_OPTIONS = new Set(["-E", "--filterset", "--filter-expr", "--no-run", "-R", "--rerun"])

/**
 * The runs of a selection, in order, each `{tier, command, seconds}`: `first`, the selected tests of the first tier
 * (`firstTier`, `firstTierTests`) and every selected test of the packages whose own files changed (`owners`), and
 * `rest`, the selected tests the first did not run, which starts only once the first passed. Either is left out when
 * it has no test to run (a selection the first covers has no rest); `extra` goes to each. With an option of
 * `ONE_RUN_OPTIONS` among `extra` the selection is one run, `all`, as `nextestCommand` builds it
 */
export function runsOf(selection, { packages, firstTier, owners, weights, extra = [] }) {
  const total = selection.workspace !== undefined ? Object.values(weights).reduce((sum, it) => sum + it, 0) : estimate(selection, weights)
  const command = nextestCommand(selection, extra)
  if (command === undefined) {
    return []
  }
  if (extra.some(arg => ONE_RUN_OPTIONS.has(arg.split("=")[0]))) {
    return [{ tier: "all", command, seconds: total }]
  }
  const workspace = selection.workspace !== undefined
  const whole = { whole: true, filters: new Set() }
  const names = (workspace ? packages.map(it => it.name) : [...selection.packages.keys()]).sort(byText)
  const group = filters => [...filters].sort(byText).join(" | ")
  const firstTerms = []
  const firstNames = []
  const restTerms = []
  let seconds = 0
  for (const name of names) {
    const entry = workspace ? whole : selection.packages.get(name)
    const term = entry.whole ? `package(=${name})` : `(package(=${name}) & (${group(entry.filters)}))`
    const cheap = firstTier.get(name)
    const weight = weights[name] ?? UNKNOWN_SECONDS
    if (owners.has(name)) {
      firstNames.push(name)
      firstTerms.push(term)
      seconds += entry.whole ? weight : Math.min(weight, PART_SECONDS * entry.filters.size)
      continue
    }
    // a part of a package that the first tier holds whole runs there alone, with no rest
    const covered = cheap !== undefined && !entry.whole && [...entry.filters].every(filter => cheap.has(filter))
    if (cheap !== undefined) {
      firstNames.push(name)
      firstTerms.push(covered ? term : `(${[`package(=${name})`, ...(entry.whole ? [] : [`(${group(entry.filters)})`]), `(${group(cheap)})`].join(" & ")})`)
      seconds += Math.min(weight, PART_SECONDS * (covered ? entry.filters.size : cheap.size))
    }
    if (!covered) {
      restTerms.push([name, term])
    }
  }
  if (firstNames.length === 0) {
    return [{ tier: "all", command, seconds: total }]
  }
  const noTests = extra.some(arg => arg.split("=")[0] === "--no-tests") ? [] : ["--no-tests=pass"]
  const first = firstTerms.join(" | ")
  const runs = [{ tier: "first", command: ["cargo", "nextest", "run", ...firstNames.flatMap(name => ["-p", name]), "-E", first, ...noTests, ...extra], seconds }]
  if (workspace) {
    runs.push({ tier: "rest", command: ["cargo", "nextest", "run", "--workspace", "-E", `not (${first})`, ...noTests, ...extra], seconds: Math.max(0, total - seconds) })
  } else if (restTerms.length > 0) {
    // `-p` alone runs every test of a whole package, so a filter of the rest names only the packages selected in part
    const allWhole = restTerms.every(([name, term]) => term === `package(=${name})`)
    const filter = allWhole ? `not (${first})` : `(${restTerms.map(([, term]) => term).join(" | ")}) - (${first})`
    const rest = ["cargo", "nextest", "run", ...restTerms.flatMap(([name]) => ["-p", name]), "-E", filter]
    runs.push({ tier: "rest", command: [...rest, ...noTests, ...extra], seconds: Math.max(0, total - seconds) })
  }
  return runs
}

function inputMatches(context, input, file) {
  if (typeof input === "string") {
    return globMatches(input, file)
  }
  if (input.path !== undefined) {
    return input.path === file && context.keyChanged(input.path, input.keys)
  }
  return context.pointed(input.pointersOf).has(file)
}

/** The summed seconds of the selected tests by the weights of their packages */
export function estimate(selection, weights) {
  let seconds = 0
  for (const [name, entry] of selection.packages) {
    const weight = weights[name] ?? UNKNOWN_SECONDS
    seconds += entry.whole ? weight : Math.min(weight, PART_SECONDS * entry.filters.size)
  }
  return seconds
}

/** The nextest command of a selection, `extra` after its own arguments; undefined when nothing is selected */
export function nextestCommand(selection, extra = []) {
  if (selection.workspace !== undefined) {
    return ["cargo", "nextest", "run", "--workspace", ...extra]
  }
  if (selection.packages.size === 0) {
    return undefined
  }
  const names = [...selection.packages.keys()].sort(byText)
  const args = ["cargo", "nextest", "run", ...names.flatMap(name => ["-p", name])]
  if (names.some(name => !selection.packages.get(name).whole)) {
    const terms = names.map(name => {
      const entry = selection.packages.get(name)
      return entry.whole ? `package(=${name})` : `(package(=${name}) & (${[...entry.filters].sort(byText).join(" | ")}))`
    })
    args.push("-E", terms.join(" | "))
  }
  return [...args, ...extra]
}

/**
 * Where the run goes: `{where: "here"}`, or `{where: "host", target, measureAs?}`. Here with `--here`, in CI and inside
 * a run of brd-host (`BD_HOST_RUN`); else the set `any`, or `studio` where there is no set. A small run takes no
 * measure, so the host starts it at once as it starts a light `-p` iteration; a larger one takes the measure of its
 * size, which makes it heavy (a later run of the same class supersedes a waiting one: the default base is cumulative,
 * an explicit one names its own class); the whole workspace takes the class `w`, as the filters of its tiers make its
 * command another one with each change. With `build` "here" a run of the middle or the large size builds here and
 * sends its binaries (`build: "here"`), under the class of its size with `-prebuilt`, as its cores on the host are
 * those of the tests alone; a small run stays light and the whole workspace builds on the host, as a cold build here
 * takes minutes of this machine, and so does a run with words after `--`, which may change the build
 */
export function route({ here, env, hostSet, seconds, workspace, explicitBase, build = "host", extra = [] }) {
  if (here || env.CI || env.BD_HOST_RUN) {
    return { where: "here" }
  }
  if (hostSet === undefined) {
    return { where: "here", why: "brd-host is not set up" }
  }
  const target = hostSet ? "any" : "studio"
  if (!workspace && seconds <= LIGHT_SECONDS) {
    return { where: "host", target }
  }
  const size = workspace ? "w" : seconds <= MIDDLE_SECONDS ? "m" : "l"
  const base = explicitBase ? "-base" : ""
  if (build === "here" && !workspace && extra.length === 0) {
    return { where: "host", target, measureAs: `rust-affected-${size}-prebuilt${base}`, build: "here" }
  }
  return { where: "host", target, measureAs: `rust-affected-${size}${base}` }
}

/** The build mode of `--build`, else of `BD_RUST_AFFECTED_BUILD`, else "host"; another value throws */
export function buildMode(option, env) {
  const mode = option ?? env.BD_RUST_AFFECTED_BUILD ?? "host"
  if (mode !== "here" && mode !== "host") {
    throw new Error(`--build ${mode}: here or host (BD_RUST_AFFECTED_BUILD too)`)
  }
  return mode
}

/**
 * The command of a run over the binaries of an artifact set: nextest reuses the build of this machine, so it takes no
 * `-p` (a reuse refuses it), and the packages of `-p` go into the filter, `(package(=a) | package(=b)) & (<filter>)`.
 * A command of the whole workspace has no such form and throws
 */
export function prebuiltCommand(command) {
  const [cargo, nextest, run, ...args] = command
  const packages = []
  const filters = []
  const rest = []
  for (let at = 0; at < args.length; at++) {
    if (args[at] === "-p") {
      packages.push(args[++at])
    } else if (args[at] === "-E") {
      filters.push(args[++at])
    } else if (args[at] === "--workspace") {
      throw new Error("a run of the whole workspace builds on the host")
    } else {
      rest.push(args[at])
    }
  }
  const terms = [...(packages.length > 0 ? [packages.map(name => `package(=${name})`).join(" | ")] : []), ...filters]
  const filter = terms.length === 1 ? terms[0] : terms.map(term => `(${term})`).join(" & ")
  return [cargo, nextest, run, ...REUSE_ARGS, ...(terms.length > 0 ? ["-E", filter] : []), ...rest]
}

/**
 * The build here of the binaries of `runs`, one for both tiers: nextest lists the binaries of every package of their
 * `-p` as JSON on its stdout (`--binaries-metadata` of the host reads it), building them first
 */
export function buildCommand(runs) {
  const packages = [...new Set(runs.flatMap(it => it.command.flatMap((word, at) => (it.command[at - 1] === "-p" ? [word] : []))))].sort(byText)
  return ["cargo", "nextest", "list", "--list-type", "binaries-only", "--message-format", "json", "--locked", ...packages.flatMap(name => ["-p", name])]
}

/**
 * The manifest of the artifact set of a build (`brd-host run --artifacts`), its paths relative to the target
 * directory, where it lies: each test binary and each other binary of the list (`NEXTEST_BIN_EXE_*`), each file of an
 * out directory of a build script and of a linked path (the libraries a binary loads), all under `target/` of the set,
 * and the two metadata files of nextest. `filesOf(dir)` lists the files below a directory of the target directory,
 * relative to it. Answers `{entries}`, or `{why}` when the build has no such set: an output outside the target
 * directory (`build.build-dir`) or more files than a set takes
 */
export function artifactManifest(binaries, { filesOf, binariesFile, cargoFile }) {
  const meta = binaries["rust-build-meta"]
  const target = meta["target-directory"]
  if (meta["build-directory"] !== undefined && meta["build-directory"] !== target) {
    return { why: `the build directory ${meta["build-directory"]} is not the target directory ${target}` }
  }
  const files = new Set()
  for (const binary of Object.values(binaries["rust-binaries"])) {
    const relative = path.relative(target, binary["binary-path"])
    if (relative.startsWith("..") || path.isAbsolute(relative)) {
      return { why: `the binary ${binary["binary-path"]} is outside the target directory ${target}` }
    }
    files.add(slash(relative))
  }
  for (const list of Object.values(meta["non-test-binaries"] ?? {})) {
    list.forEach(binary => files.add(slash(binary.path)))
  }
  for (const dir of [...Object.values(meta["build-script-out-dirs"] ?? {}), ...(meta["linked-paths"] ?? [])]) {
    if (path.isAbsolute(dir) || dir.startsWith("..")) {
      return { why: `the directory ${dir} of the build is outside the target directory ${target}` }
    }
    filesOf(dir).forEach(file => files.add(slash(file)))
  }
  const entries = [...files].sort(byText).map(file => ({ path: `target/${file}`, file }))
  entries.push({ path: BINARIES_METADATA, file: binariesFile }, { path: CARGO_METADATA, file: cargoFile })
  if (entries.length > MAX_ARTIFACTS) {
    return { why: `the build has ${entries.length} files, more than the ${MAX_ARTIFACTS} of an artifact set` }
  }
  return { entries }
}

/**
 * The reads of files outside their package that no record of `inputs` declares, as `{file, path}`: a string literal
 * of a path with a `..` segment that names a file or directory of the checkout outside the package of the reader
 * (resolved from the file, as `include_str!` does, and from the package, the working directory of a build script and
 * of a test), and a file that climbs from `CARGO_MANIFEST_DIR` by `parent()` or `ancestors()`. A read inside a package
 * that the reader's package depends on needs no record: a change there selects the reader by its dependency. A record
 * that declares no read the scan finds is stale and named too, as `{file, stale: true}`
 */
export function undeclaredReaders({ files, readText, exists, packages, inputs }) {
  const found = []
  const readers = new Set()
  for (const file of files) {
    const owner = packageOf(packages, file)
    if (owner === undefined) {
      continue
    }
    const text = readText(file)
    const records = inputs.readers.filter(record => record.reader === file)
    const depends = new Set(owner.deps.map(dep => dep.name))
    const outside = []
    if (climbsFromManifest(text)) {
      outside.push({ path: path.posix.dirname(owner.dir), dir: true })
    }
    const manifestDir = /CARGO_MANIFEST_DIR/.test(text)
    for (const [, literal] of text.matchAll(/"((?:[^"\\\n]|\\.)*)"/g)) {
      const segments = literal.replace(/^\/+/, "").replace(/\/+$/, "").split("/")
      // a literal of `..` alone is a range or a check of a name, unless the file climbs from its manifest with it
      if (!segments.includes("..") || (segments.every(it => it === "..") && !manifestDir)) {
        continue
      }
      for (const base of [path.posix.dirname(file), owner.dir]) {
        const resolved = path.posix.normalize(`${base}/${segments.join("/")}`)
        if (resolved.startsWith("..") || !exists(resolved)) {
          continue
        }
        const target = packageOf(packages, resolved)
        const inside = target !== undefined && (target.name === owner.name || depends.has(target.name))
        if (!inside) {
          outside.push({ path: resolved, dir: !exists.file(resolved) })
        }
      }
    }
    if (outside.length > 0) {
      readers.add(file)
    }
    const seen = new Set()
    for (const read of outside) {
      if (seen.has(read.path)) {
        continue
      }
      seen.add(read.path)
      const covered = read.dir ? records.length > 0 : records.some(record => record.inputs.length === 0 || record.inputs.some(input => coversPath(input, read.path)))
      if (!covered) {
        found.push({ file, path: read.path })
      }
    }
  }
  for (const record of inputs.readers) {
    if (!readers.has(record.reader) && record.through === undefined) {
      found.push({ file: record.reader, stale: true })
    }
  }
  return found
}

/** A climb by `parent()` or `ancestors()`, after a name or a call of it */
const CLIMB = String.raw`\s*\.\s*(?:parent|ancestors)\(\)`

/**
 * Whether `text` climbs from `CARGO_MANIFEST_DIR` by `parent()` or `ancestors()`: in the statement that reads it, which
 * rustfmt may split over lines, or through a `let` or a function without arguments whose value it is (the directory of
 * the run, else of the build: `std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_else(|| env!("CARGO_MANIFEST_DIR").into())`)
 */
export function climbsFromManifest(text) {
  if (new RegExp(`CARGO_MANIFEST_DIR[^;{}]*${CLIMB}`).test(text)) {
    return true
  }
  for (const [, name] of text.matchAll(/\blet\s+(?:mut\s+)?(\w+)\b[^=;]*=[^;]*CARGO_MANIFEST_DIR[^;]*;/g)) {
    if (new RegExp(`\\b${name}${CLIMB}`).test(text)) {
      return true
    }
  }
  for (const [, name] of text.matchAll(/\bfn\s+(\w+)\(\)[^{;]*\{[^}]*CARGO_MANIFEST_DIR/g)) {
    if (new RegExp(`\\b${name}\\(\\)${CLIMB}`).test(text)) {
      return true
    }
  }
  return false
}

function coversPath(input, file) {
  if (typeof input === "string") {
    return globMatches(input, file)
  }
  return input.path === file || input.pointersOf !== undefined
}

/** The problems of the records themselves: a reader, package or plain input path that does not exist */
export function recordProblems({ inputs, packages, exists }) {
  const names = new Set(packages.map(it => it.name))
  const problems = []
  for (const record of inputs.readers) {
    if (!exists(record.reader)) {
      problems.push(`${record.reader}: no such reader`)
    }
    if (record.through !== undefined && !exists(record.through)) {
      problems.push(`${record.reader}: no file ${record.through} it reads through`)
    }
    for (const name of record.packages ?? []) {
      if (!names.has(name)) {
        problems.push(`${record.reader}: no package ${name}`)
      }
    }
    for (const input of record.inputs) {
      const plain = typeof input === "string" ? input : input.path
      if (plain !== undefined && !plain.includes("*") && !exists(plain)) {
        problems.push(`${record.reader}: no file ${plain}`)
      }
    }
    if (record.why === undefined) {
      problems.push(`${record.reader}: a record says why`)
    }
  }
  return problems
}

/** The tests of the lines of a nextest run, `PASS [   1.234s] (  12/5746) <binary> <test>`, as `testCases` reads them */
export function loggedCases(log) {
  // the summary at the end repeats the line of each failed test: a test counts once
  const cases = new Map()
  for (const [, seconds, binary, name] of log.matchAll(/^\s*(?:PASS|FAIL|FLAKY)\s+\[\s*([\d.]+)s\]\s+(?:\(\s*\d+\/\d+\)\s+)?(\S+)\s+(\S+)/gm)) {
    cases.set(`${binary} ${name}`, { binary, name, seconds: Number(seconds) })
  }
  return [...cases.values()]
}

/**
 * The summed seconds of the tests of each package of a nextest JUnit report or the log of a run (a binary
 * `pkg::target` is of `pkg`)
 */
export function weightsOf(text) {
  const weights = {}
  for (const test of text.trimStart().startsWith("<") ? testCases(text) : loggedCases(text)) {
    const name = test.binary.split("::")[0]
    weights[name] = (weights[name] ?? 0) + test.seconds
  }
  return Object.fromEntries(
    Object.entries(weights)
      .sort(([a], [b]) => byText(a, b))
      .map(([name, seconds]) => [name, Math.round(seconds)]),
  )
}

function parseArgs(argv) {
  const options = { base: undefined, print: false, here: false, build: undefined, weights: undefined, extra: [] }
  for (let at = 0; at < argv.length; at++) {
    const arg = argv[at]
    if (arg === "--") {
      options.extra = argv.slice(at + 1)
      break
    } else if (arg === "--base") {
      options.base = argv[++at]
    } else if (arg === "--print") {
      options.print = true
    } else if (arg === "--here") {
      options.here = true
    } else if (arg === "--weights") {
      options.weights = argv[++at]
    } else if (arg === "--build") {
      options.build = argv[++at]
    } else {
      throw new Error(`unknown argument ${arg}: --base <rev>, --print, --here, --build here|host, --weights <junit.xml or nextest log>, -- <nextest arguments>`)
    }
  }
  return options
}

function main() {
  const root = execFileSync("git", ["rev-parse", "--show-toplevel"], { encoding: "utf8" }).trim()
  const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 64 << 20 })
  const options = parseArgs(process.argv.slice(2))
  if (options.weights !== undefined) {
    writeFileSync(path.join(root, WEIGHTS), `${JSON.stringify({ source: options.weights, packages: weightsOf(readFileSync(options.weights, "utf8")) }, null, 2)}\n`)
    return 0
  }
  const say = line => process.stderr.write(`rust:affected: ${line}\n`)
  if (options.base === undefined && process.env.BD_HOST_RUN) {
    say("inside a run of brd-host the base of the slot is another master: pass --base <rev>, or run it on the client, which routes it")
    return 2
  }
  let base
  try {
    base = git("merge-base", "HEAD", options.base ?? "master").trim()
  } catch {
    say(`no merge base of HEAD and ${options.base ?? "master"}: pass --base <rev>`)
    return 2
  }
  const split = text => text.split("\0").filter(Boolean)
  const changed = [...new Set([...split(git("diff", "--name-only", "-z", "--no-renames", base)), ...split(git("ls-files", "-z", "--others", "--exclude-standard"))])].sort(byText)
  const metadata = JSON.parse(execFileSync("cargo", ["metadata", "--no-deps", "--offline", "--format-version", "1"], { cwd: root, encoding: "utf8", maxBuffer: 64 << 20 }))
  const packages = workspacePackages(metadata)
  const inputs = JSON.parse(readFileSync(path.join(root, INPUTS), "utf8"))
  const checkout = checkoutPaths(root)
  const exists = checkout.exists
  const sources = checkout.files.filter(file => /^(crates|src-tauri)\//.test(file) && file.endsWith(".rs"))
  const undeclared = undeclaredReaders({ files: sources, readText: file => readFileSync(path.join(root, file), "utf8"), exists, packages, inputs })
  const problems = [...recordProblems({ inputs, packages, exists }), ...firstTierProblems({ inputs, packages, readText: file => readFileSync(path.join(root, file), "utf8") })]
  const pointedCache = new Map()
  const context = {
    packages,
    inputs,
    changed,
    keyChanged: (file, keys) => {
      const read = text => {
        try {
          return JSON.parse(text)
        } catch {
          return undefined
        }
      }
      const now = exists(file) ? read(readFileSync(path.join(root, file), "utf8")) : undefined
      let then
      try {
        then = read(git("show", `${base}:${file}`))
      } catch {
        then = undefined
      }
      return keys.some(key => JSON.stringify(now?.[key]) !== JSON.stringify(then?.[key]))
    },
    pointed: glob => {
      if (!pointedCache.has(glob)) {
        const files = split(git("ls-files", "-z", "--", glob.replace("/*.json", ""))).filter(file => globMatches(glob, file))
        pointedCache.set(glob, pointedPaths(files.map(file => JSON.parse(readFileSync(path.join(root, file), "utf8")))))
      }
      return pointedCache.get(glob)
    },
  }
  let selection
  if (undeclared.length > 0 || problems.length > 0) {
    for (const it of undeclared) {
      say(it.stale ? `${it.file} reads nothing outside its package: drop its record from ${INPUTS}` : `undeclared reader ${it.file} of ${it.path}: add it to ${INPUTS}`)
    }
    problems.forEach(say)
    selection = { workspace: `${INPUTS} is not what the sources read`, packages: new Map() }
  } else {
    selection = select(context)
  }
  const weights = existsSync(path.join(root, WEIGHTS)) ? JSON.parse(readFileSync(path.join(root, WEIGHTS), "utf8")).packages : {}
  const owners = new Set(changed.flatMap(file => ownersOf(packages, file)))
  const runs = runsOf(selection, { packages, firstTier: firstTierTests(inputs, packages), owners, weights, extra: options.extra })
  const since = `${changed.length} changed path(s) since ${base.slice(0, 12)}`
  if (runs.length === 0) {
    say(`no Rust input changed (${since}): no Rust tests`)
    return 0
  }
  const seconds = runs.reduce((sum, it) => sum + it.seconds, 0)
  let hostSet
  try {
    hostSet = execFileSync("brd-host", ["set", "any"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).startsWith("set any:")
  } catch (error) {
    hostSet = error.code === "ENOENT" ? undefined : false
  }
  const scope = selection.workspace !== undefined ? "the whole workspace" : `${selection.packages.size} package(s)`
  say(`${scope}, ~${Math.round(seconds)} s of tests, ${since}`)
  if (selection.workspace !== undefined) {
    say(`  ${selection.workspace}`)
  }
  for (const [name, entry] of [...selection.packages].sort(([a], [b]) => byText(a, b))) {
    say(`  ${name}${entry.whole ? "" : ` (${[...entry.filters].join(" | ")})`} ← ${entry.reasons.join("; ")}`)
  }
  const build = buildMode(options.build, process.env)
  const routed = { here: options.here, env: process.env, hostSet, seconds, workspace: selection.workspace !== undefined, explicitBase: options.base !== undefined }
  const where = route({ ...routed, build, extra: options.extra })
  const label = { first: "the first tier: the checks of texts and the packages of the changed files", rest: "the rest, once the first tier passed", all: "one run" }
  for (const it of runs) {
    say(`${label[it.tier]}, ~${Math.round(it.seconds)} s of tests: ${shellLine(it.command)}`)
  }
  const onHost = (it, more = []) => {
    // the samples of a test that hung come back with the run
    const run = ["brd-host", "run", it.target, "--max", "9m", "--fetch", SAMPLES_DIR, ...(it.measureAs ? ["--measure-as", it.measureAs] : []), ...more]
    return { run, line: `→ brd-host ${it.target}${it.measureAs ? ` as ${it.measureAs}` : ", at once"}${runs.length > 1 ? ", both tiers in one run" : ""}` }
  }
  if (where.where === "host" && where.build === "here") {
    const status = runPrebuilt({ root, runs, where, onHost, say, print: options.print })
    if (status !== undefined) {
      return status
    }
  } else if (where.where === "host" && build === "here") {
    say(`--build here: ${selection.workspace !== undefined ? "the whole workspace" : seconds <= LIGHT_SECONDS ? "a small run" : "a run with words after --"} builds on the host`)
  }
  if (where.where === "host") {
    const hostWhere = where.build === "here" ? route(routed) : where
    const { run, line } = onHost(hostWhere, ["--", ...hostCommand(runs)])
    say(line)
    say(shellLine(run))
    // at 124 the run goes on: the last line of brd-host names the `brd-host wait` of it
    return options.print ? 0 : (spawnSync(run[0], run.slice(1), { cwd: root, stdio: "inherit" }).status ?? 1)
  }
  say(`→ here${where.why ? ` (${where.why})` : ""}`)
  if (options.print) {
    return 0
  }
  for (const it of runs) {
    const started = Date.now()
    const command = watched(it.command)
    const status = spawnSync(command[0], command.slice(1), { cwd: root, stdio: "inherit" }).status ?? 1
    const took = Math.round((Date.now() - started) / 1000)
    if (it.tier === "first") {
      say(status === 0 ? `the first tier passed in ${took} s, its build included` : `the first tier failed in ${took} s, its build included: the rest does not run`)
    }
    if (status !== 0) {
      return status
    }
  }
  return 0
}

/**
 * The run of `runs` over binaries built here (`--build here`): the commit of the tree first (`brd-host snapshot`), then
 * the build of both tiers at once, the manifest of its files in the target directory, and `brd-host run --artifacts`
 * with `--expect-commit`, so a tree that changed during the build refuses with `tree_changed`. Answers the exit, or
 * undefined when the run builds on the host after all: a brd-host here without the snapshot, a build that makes no
 * artifact set, a host that cannot take one (`predates`, `platform`)
 */
function runPrebuilt({ root, runs, where, onHost, say, print }) {
  const prebuilt = runs.map(it => ({ ...it, command: prebuiltCommand(it.command) }))
  const build = buildCommand(runs)
  say(`--build here: ${shellLine(build)}, then the binaries go to the host`)
  for (const it of prebuilt) {
    say(`  on the host: ${shellLine(watched(it.command))}`)
  }
  if (print) {
    say(onHost(where).line)
    return 0
  }
  const snapshot = spawnSync("brd-host", ["snapshot"], { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] })
  if (snapshot.status !== 0) {
    say(`brd-host here takes no snapshot (${(snapshot.stderr ?? snapshot.error?.message ?? "").trim().split("\n")[0]}): it predates --artifacts, so the build goes to the host`)
    return undefined
  }
  const commit = snapshot.stdout.trim()
  const started = Date.now()
  const built = spawnSync(build[0], build.slice(1), { cwd: root, encoding: "utf8", maxBuffer: 256 << 20, stdio: ["ignore", "pipe", "inherit"] })
  if (built.status !== 0) {
    say(`the build here failed in ${Math.round((Date.now() - started) / 1000)} s: nothing went to the host`)
    return built.status ?? 1
  }
  const binaries = JSON.parse(built.stdout)
  const target = binaries["rust-build-meta"]["target-directory"]
  const binariesFile = "rust-affected.binaries.json"
  const cargoFile = "rust-affected.cargo.json"
  writeFileSync(path.join(target, binariesFile), built.stdout)
  writeFileSync(path.join(target, cargoFile), execFileSync("cargo", ["metadata", "--format-version", "1", "--locked"], { cwd: root, encoding: "utf8", maxBuffer: 256 << 20 }))
  const filesOf = dir => {
    const full = path.join(target, dir)
    return existsSync(full)
      ? readdirSync(full, { recursive: true, withFileTypes: true })
          .filter(it => it.isFile())
          .map(it => path.relative(target, path.join(it.parentPath, it.name)))
      : []
  }
  const manifest = artifactManifest(binaries, { filesOf, binariesFile, cargoFile })
  if (manifest.why !== undefined) {
    say(`${manifest.why}: the build goes to the host`)
    return undefined
  }
  const manifestFile = path.join(target, "rust-affected.manifest.json")
  writeFileSync(manifestFile, `${JSON.stringify(manifest.entries, null, 1)}\n`)
  say(`built here in ${Math.round((Date.now() - started) / 1000)} s: ${manifest.entries.length} files for the host`)
  const { run, line } = onHost(where, ["--artifacts", manifestFile, "--expect-commit", commit, "--report-fd", "3", "--", ...hostCommand(prebuilt)])
  say(line)
  say(shellLine(run))
  const ran = spawnSync(run[0], run.slice(1), { cwd: root, encoding: "utf8", stdio: ["inherit", "inherit", "inherit", "pipe"] })
  let code
  try {
    code = JSON.parse(ran.output[3]).refusal?.code
  } catch {
    code = undefined
  }
  if (ran.status === 75 && UNFIT_CODES.has(code)) {
    say(`the host cannot take an artifact set (${code}): the build goes to the host`)
    return undefined
  }
  if (code === "tree_changed") {
    say("the tree changed during the build: run it again")
  }
  return ran.status ?? 1
}

if (import.meta.main) {
  process.exitCode = main()
}
