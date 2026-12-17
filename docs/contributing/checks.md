# Checks

**Status:** Active  
**Updated:** 2026-12-04  
**Tags:** [tests, lint, nextest, e2e]

## Summary

What to run for a change and why: nextest, the cost of a test, the Studio, the table of checks by what changed,
the scripts of `package.json` and how to debug a failed E2E run. [AGENTS.md](../../AGENTS.md)
("Verification") keeps the short table and links here.

## Rust Tests

⚠️ **NEVER `cargo test`, ALWAYS `cargo nextest run`.** `cargo test` runs the tests of a binary as threads of one
process, and a test that sets environment variables (`test_utils::env_vars::EnvVars`, sound only with a process per
test) changes them under the others. `nextest` (`.config/nextest.toml`) runs a process per test, all in parallel
(the suite starts about 70,000 git processes, 94,000 at 2e503b03; on the 20 cores of the Studio 208–220 s against
232–279 s for 2e503b03 in turns, several times that on a loaded Mac); kills a test still running after 5 minutes (a hung git) and fails one whose
git process outlives it; in CI (`NEXTEST_PROFILE=ci`) runs a failed test twice more, and one that passes on a retry is
FLAKY and still fails the run, because a flaky test is a race to fix (locally no retries). With recording on in the user
config (`[experimental] record = true` and `[record] enabled = true` in `~/.config/nextest/config.toml`),
`cargo nextest run -R latest` runs only what failed; finish with a full run.

**A test's time is its git processes** ([Fast Rust Tests](rust-tests.md)): a fixture repository is
`TestRepo::new()` (one `git init`, its config appended by `append_config`), a commit `create_commit*` or `commit_with`
(`add` and `commit`, the id from the summary, no `rev-parse HEAD`), a history of many commits `with_history` or
`commit_history` (one `fast-import`); never a `git config` process per key, a sleep, or a wall-clock limit an
assertion depends on. `pnpm perf:test-processes measure|summarize|compare` counts the git
processes of every test, which the load of the machine does not change, and splits the time of each test into its
time in git and beside git (`pnpm test:perf` tests the script).

**Heavy runs go to a host**: the full `cargo nextest run --workspace`, a full `pnpm e2e` and
`pnpm lint:backend` run as `brd-host run any -- <command>` from the lease, on its working tree, committed or not
([Studio Runs](studio-runs.md), `[host]` of `.branchdeck.toml`). The set `any` is the Mac Studio and this Mac, which
takes a run only when it has room at once; where `brd-host set any` prints no set, run to `studio`. This Mac runs
several agents at once, and under that load a plain run of the suites takes far longer and E2E fails on timeouts. What
a command edits (`cargo fmt`, `pnpm e2e-up`, `UPDATE_BINDINGS=1`) comes back with `--apply`. Exit code 75: no host
ran it; run it here, but never after `heavy_timeout`, `superseded` or `busy`. `pnpm rust:affected` sends its run to a host itself
([The affected tests](#the-affected-tests)).

If Homebrew `cargo`/`rustc` come before rustup in `PATH`, prefix cargo commands with `PATH=$HOME/.cargo/bin:$PATH`:
the nightly toolchain pinned in `rust-toolchain.toml` is required to parse the workspace manifest.

### Builds while iterating

Measured on 2026-11-02 in a lease with a warm `target/` (the developer Mac, beside other agents' runs):

- **A set of packages compiles what it lacks once.** The features of the dependencies are unified over the whole
  workspace (`feature-unification = "workspace"` of `.cargo/config.toml`), so `-p sync-core`, `-p bd-remote` and
  `--workspace` share their units: the first `--no-run` of each in the lease compiled 11, 19 and 56 crates (9, 32 and
  134 s), the crates the set needs and the sets before it had not built; the same set again compiled nothing (2 s).
- **An edit costs its set**: one line in `crates/sync-core` rebuilt `-p sync-core` in 5 s and `--workspace` in 21–26 s
  (20 units). Iterate with `-p` of the crate you change (and the crates of the tests you run), and leave
  `--workspace` to the run on the Studio.
- **A file put back with its old mtime is a stale fingerprint**: `mv` of a backup, `cp -p`, or a checkout that keeps
  times leaves cargo the build of the file as it was before; `touch` it. One run of #163 tested the throwaway edit so.
- **`pnpm lint:backend` is a check** (`cargo fmt --all --check`, then `clippy -D warnings`, as CI runs them) and edits
  nothing: after an edit of one crate 7 s on the Studio. Format with `cargo fmt --all` here before it: when it
  formatted, a run on the Studio without `--apply` formatted the Studio's copy, passed, and left the commit
  unformatted for CI (0.48.0). `clippy --fix` and the check invalidate each other's results, so the former pair took
  104 s every time; `pnpm fix:backend` formats and applies clippy's suggestions when there are some, then
  `lint:backend` checks.

## The affected tests

`pnpm rust:affected` (`scripts/rust-affected.mjs`, tested by `pnpm test:scripts`) runs the Rust tests a change can
break, the change being every path that differs from the merge base of HEAD and `master` (its commits, the index, the
working tree and the untracked files; `--base <rev>` names another base). The whole suite stays the check of CI on a
pull request. It decides before it builds anything, from `cargo metadata` and `.config/rust-test-inputs.json`:

1. **The build**: the root `Cargo.toml`, `Cargo.lock`, `.cargo/`, `.config/nextest.toml`, `rust-toolchain.toml`,
   `.gitattributes`, and the manifest of any crate (`workspace` of the table) run the whole workspace: the features of
   the dependencies are unified over the workspace, so a feature or a dependency of one crate changes the build and the
   behaviour of crates that do not depend on it. A path under `crates/` outside every package, and a path the table
   names nowhere, also run the whole workspace.
2. **A path in a package** (the longest directory of a manifest, or a target of the package, as the build script that
   `bd-cli` and `bd-host` take from `crates/bd-core/build.rs`) runs that package and every package that depends on it
   through normal and build dependencies, transitively, and then the packages with a dev dependency on one of them,
   which go no further: a dev dependency builds only the tests of its own package. A read of another package's files
   along a dependency (`bd-remote` of `crates/domain-policy/cases/`, `bd-update` of `crates/commit-rules/testdata/`)
   needs nothing more.
3. **A read outside the package** is a record of the table: the file that reads (`reader`), what it reads (`inputs`:
   globs, a JSON file whose `keys` changed, the `spec` and `today` pointers of the scenario cases), and whose tests run:
   the reader's own module (`src/a/b_test.rs`: `test(/^a::b_test::/)`) or binary, the filter of `tests`, or with
   `dependents` the package and those that depend on it, as a path of rule 2 (a build script, `include_str!` in code,
   a template of `test-utils`). The scans of every source (`git-executor`, `operations`, `app-api`, `domain-types`,
   `test-utils`) are records of `crates/**/*.rs`: a change of any source runs their scan tests.
4. **No Rust input**: `notRust` of the table (`docs/`, `openspec/`, `src/`, `tests/`, `scripts/`, the configs of the
   page) runs no Rust test but through a record; nothing else changed, the command says so and exits 0.

**The guard** runs with every selection and in `pnpm test:scripts`: each string literal of a Rust source with a `..`
segment that names a file or directory of the checkout (one git knows: a path it ignores, a build output such as
`dist-air`, is none, so a fresh clone and a built one read the same) outside the package of its file (resolved from the file, as
`include_str!` does, and from the package, the working directory of a build script and of a test), and each climb from
`CARGO_MANIFEST_DIR` by `parent()` or `ancestors()`, must be inside a package the reader depends on or a record of the
reader whose inputs cover it; a record whose reader reads nothing outside is stale. An undeclared reader makes the
selection the whole workspace and names the record to add. It cannot see a read that no literal names (a path built
from words, `tauri.conf.json` that takes the version of `package.json`: a record with `through`), nor a new read of a
reader that already reads a directory outside (`ROOT` of the scenario table), so a test that reads outside its package
gets its record in the same commit. A literal that is data and names an existing directory (`"out/../.."` of a check
of a path) needs a record too, saying so.

**The selection** is `cargo nextest run -p <every selected package> [-E <filter>]`, the filter only for the packages
selected in part, and the whole workspace as `cargo nextest run --workspace`. It runs in two tiers, as twice in one
session a run of 30 minutes failed at its 400th and its 1,300th test on a check that a run of seconds finds (a line
that a case of `crates/domain-policy/cases/` anchors, a new flag missing from the help of `brd`):

1. **The first tier** is the selected checks of texts, sources and registries, which start no git, and every selected
   test of the packages whose own files changed. The checks are the tests of each record of the table (the scans of
   every source, a spec, a corpus or a lockfile a test compares) but a `dependents` one, whose read is compiled in, and
   one with `later`, which says why its tests wait for the rest (the scenario cases and the corpora, each on
   repositories or a server), and the entries of `firstTier`, the checks of texts inside their package (the help of
   `brd`, the register of the scenario cases, the catalogs and the command table the page reads): the tests of the
   module of `file`, or those of it that `tests` names, without those of `except`. The guard checks that each entry
   names a module and the tests it has and says why, and that `later` says why. On this Mac at a load of 170, the
   first tier of a change of `domain-types` ran 220 tests in 11 s (27 s with nextest's start); the longest are the
   scans of every source of `git-executor` (`concurrency_scan_test`, 10 s alone, 64 s beside the whole suite), then
   the export of the bindings and the pins of the page answers of `test-server`.
2. **The rest** runs only once the first passed: the selection without what the first ran, `-E 'not (<first>)'` with
   the packages of the rest (a package selected in part: the selection `- (<first>)`), the packages the first ran whole
   left out. A selection the first tier covers (a spec a reader compares) has no rest.

An option after `--` that filters (`-E`, `-R`) or only builds (`--no-run`) keeps one run of the selection.

**The run** goes to a host by its cost, the summed seconds of its tests by `.config/rust-test-weights.json`
(`node scripts/rust-affected.mjs --weights <file>` writes it of the JUnit report or the log of a whole run on the
Studio, a test that timed out not counted): up to 120 s it runs on `brd-host run any` at once, as a light `-p`
iteration does; up to 1,200 s and past it under the measures `rust-affected-m` and `rust-affected-l` (`-base` with
`--base`), which make it heavy and let a later run of the same class supersede a waiting one, as the default base is
cumulative; the whole workspace under `rust-affected-w`, as the filters of its tiers make its command another one with
each change. On a host both tiers are one run, `sh -c '<first> && <rest>'`: the selection is one check, as before,
which waits once for the heavy turn, builds once in one slot and is followed by one `brd-host wait`; two runs would
wait twice and might build in two slots, and a first tier that outlived `--max 9m` would leave the rest to the agent.
`--here` runs the two one after the other on this machine, and so do CI and a run inside `brd-host`, where it needs
`--base` (exit 2 without: the master of a host slot is another one). `--print` prints the selection, its reasons and
the command of each tier; the words after `--` go to both.

**`--build here`** (`BD_RUST_AFFECTED_BUILD=here`, which `env` of `.claude/settings.json` sets for the sessions of
Claude Code since 2026-12-07; `host`, the default, builds in the host slot as above) builds a run of
the middle or the large size on this machine and sends its binaries ([Host Runs →
Artifacts](../design/host-runs.md#artifacts)): `brd-host snapshot` names the tree first, `cargo nextest list
--list-type binaries-only` builds both tiers at once, and `brd-host run --artifacts <target>/rust-affected.manifest.json
--expect-commit <commit>` runs them there as `cargo nextest run --binaries-metadata … --target-dir-remap
"$BD_HOST_ARTIFACTS/target" --workspace-remap .`, under the class of its size with `-prebuilt`
(`rust-affected-m-prebuilt`), as its cores on the host are those of the tests alone. The reuse takes no `-p`, so the
packages of a tier go into its filter. The host's compile goes, and so does its reserve, which set the turn of the
Studio; the cost is the build here and the upload of the binaries that changed. A small run stays a light run of the
host, the whole workspace builds there (a cold build here takes minutes of this machine), and so does a run with
words after `--`, which may change the build. With one build for both tiers, a first tier that fails no longer fails
before the build of the rest. A brd-host here without `snapshot`, a build of more than 4,096 files or outside the
target directory, and a host that refuses the set with `predates` or `platform` send the run as with `--build host`;
`tree_changed` (an edit during the build) exits 75: run it again. There is no rerun: the slot of the next run may be another
checkout's, whose `-R latest` record is not this run's. Exit 75 of the host is passed on, and nothing runs here.

What it does not cover: `master` that moved between the merge base and `brd lease pick` (another lease landed: the
landing replays onto it untested, as before); `#[cfg(windows)]` code ([Platform Checks](platform-checks.md)); doc
tests, which nextest runs nowhere; a fixture that reads the global git config of the machine. `pnpm lint:backend`
builds every target of the workspace, so a selection is sound only beside it. On the 150 commits of master before
67d76488 the selection was the whole workspace for 19 (a lockfile or a manifest), nothing for 3, a light run for 17
and on average 70 % of the summed seconds of the suite: `bd-*` depend on nearly every crate.

### A test that hangs

nextest kills a test still running after 5 minutes, and a test that hung once under load and passes every time after
leaves nothing to tell why. `pnpm rust:affected` runs nextest through `scripts/nextest-watch.mjs`, here and on a host:
it passes the output of the run through as it is, and at the last SLOW line before nextest kills a test (one period
before the end of `slow-timeout`, 240 s) it writes the process tree of the test with their states and times
(`processes.txt`) and samples the test and every process below it at once (`sample` for 3 s on macOS; the kernel stack
and wait channel on Linux where it lets them be read) into `target/nextest-samples/<binary>__<test>/`, and says so in
the log (`nextest-watch: … samples its 3 process(es) into …`). A run on a host fetches that directory back
(`--fetch target/nextest-samples`). Any other run of nextest takes it by hand: `node scripts/nextest-watch.mjs --
cargo nextest run …`. On the Studio, before calling a hang of a test that waits for FSEvents a regression, count the
`git fsmonitor--daemon` processes there: orphans of the Bazel sandboxes of idea-1 (265 on 2026-12-12) load fseventsd.

## The affected E2E tests

`pnpm e2e:affected` (`scripts/e2e-affected.mjs`, its selection `spec-links affected` of `crates/spec-links/src/affected.rs`,
[its spec](../../openspec/specs/cli/e2e-affected/spec.md)) runs the E2E tests a change can reach, for an iteration: the
whole `pnpm e2e` stays the check before landing. The change is every path that differs from the merge base of HEAD and
`master` (its commits, the index, the working tree, the untracked files); `--base HEAD` takes only what is not
committed, `--base <rev>` any other base: a lease whose commits changed the bindings or the test server selects the
whole suite until the base is past them. It follows the links the repository keeps, and prints each path with what it
reaches and why:

1. **A target** of a spec (`targets:`) reaches the tests the test links of that spec name, by their titles, and
   every test of a spec file whose leading `// @spec` header names it. A title of a template literal (`${…}`) runs its
   whole file.
2. **A file of the page or of the tests that no spec lists** reaches, through the imports of `src/` and `tests/e2e/`
   (`@/` and relative), the nearest files that import it and a spec lists (the walk stops there: a module of a row
   component reaches the specs of the component, not those of the page around it), and the spec files that import it.
   **A file of a crate that no spec lists** reaches the specs that list a file of its package.
3. **A spec file** runs itself; a snapshot or a data file the spec files of its directory; a spec its own tests.
4. **The whole suite** for what every test runs: `playwright.config.ts`, `tests/e2e/setup/`, `tests/e2e/fixtures/`,
   `crates/test-server/`, `crates/test-utils/`, the manifests and the lockfiles, `patches/`, the configs of Vite and
   TypeScript, `index.html`, `src/main.tsx`, `src/router.ts`, `src/index.css`, `src/lib/bindings.ts`, and a file one of
   them imports (a helper of the fixtures, a component of the router). A selection of most spec files stays one: it runs
   only the linked titles of most of them (the files of `src/` of a feature that reach 56–92 of the 108 spec files ran
   447–959 of the 1,383 tests).
5. **No E2E test** for prose, a test of Vitest or of Rust, `src-tauri/` (the tests replace the shell), the scripts, a
   target of a spec without E2E tests, and a file nothing imports. With nothing selected the command runs nothing and
   exits 0: no smoke set, as the whole suite before landing is the check.

The run is `playwright test <spec files> --grep <the whole files by their paths | the titles>` with every other
argument (`--project`, `-x`, `--list`); `--print` prints the selection and the command only. A grep past 24,000
characters (a Windows command line holds 32,767) runs the spec files whole. Measured on the 25 commits of master before
1c3c84849 that touched `src/presenters` or `src/components`: as they landed, 21 select the whole suite (the bindings,
the test server or a lockfile come with a feature), so the tool serves the iteration on the page (`--base HEAD`, or a
base past the backend commits); their files of `src/` without the bindings selected the whole suite for 2
(`src/index.css`) and 2–959 of the 1,383 tests for the others (median 580: the targets of `branch/branch-row`,
`branch/patronus` and `src/model/store.ts` reach many spec files); a presenter of the review ran 62 tests of 9 spec files
in 2.3 min against 8.3 for the suite. Of the 52 spec files those 23 commits changed, the selection held 50: a component
of the popovers reaches the specs of its nearest importers, not `landing-overview.spec.ts`, and the commit of Take Out
of Stack not the one-line change of `resize-loops.spec.ts`. What it does not see: a test that breaks through a spec that lists neither the changed
file nor a file that imports it; behaviour that reaches the page through the backend from a crate whose files no spec
lists.

## By Change

| You changed | Run |
|---|---|
| Rust, or a file a Rust test reads | `pnpm lint:backend`, then `pnpm rust:affected` ([The affected tests](#the-affected-tests): the packages the change reaches on a host, no Rust tests without a Rust input; `-p <crate>` or `-E 'test(/…/)'` while iterating); a new cross-crate edge fails the architecture test (`crates/bd-cli/src/architecture_test.rs`: the rules of [Crates](../design/rust-domain-authority.md#crates-и-направление-зависимостей) on `cargo metadata`, an allowlist that only shrinks); a lock, an async mutex or a network call changed: `cargo nextest run -p git-executor -E 'test(/scan/)'` (the concurrency scan beside the git scans) |
| a git operation | also its test in `process_budget_test.rs` and the scan tests (`worktree_safety_test.rs`, `git_usage_scan_test.rs`, `concurrency_scan_test.rs`: `cargo nextest run -p git-executor`); a core that takes the repository lock: its row of [Lock spans](../design/git-operations.md#lock-spans) and the test that pins its span (`test_utils::lock_span::LockSpan`, `bd_cli::fixture_test::LockSpanGit` for a `brd` command) |
| a command of app-api (`crates/app-api/src/commands.rs`) or a type it passes | `src/lib/bindings.ts`: `UPDATE_BINDINGS=1 cargo nextest run -p branch-deck -E 'test(/the_bindings_are_what_the_export_writes/)'` writes it, headless, the commands in the order of the registry; `crates/app-api/commands.json`, the table of the page mock: `UPDATE_COMMANDS=1 cargo nextest run -p app-api -E 'test(/commands_json/)'`; without the variables the tests fail on a stale file; a new command raises `COMMAND_COUNT` (`registry_test.rs`) and needs no route or wrapper of its own |
| frontend | `pnpm lint:frontend`, `pnpm test:unit`, `pnpm e2e:affected` while iterating ([The affected E2E tests](#the-affected-e2e-tests)), `pnpm e2e` before landing; `pnpm e2e-up` when the HTML changes, its snapshot diff reviewed like code; an E2E spec or helper changed: also `pnpm lint:e2e-pins` (`command_registry_test.rs`: no page answer of a write, the pinned page answers only go down; `pnpm e2e` doesn't run it) |
| code anywhere | `pnpm lint:cpd`: fix a clone with a helper, constant or fixture; `// accio:duplicates-off <reason>` / `// accio:duplicates-on` only for an intentional duplication, with the reason in the comment |
| code anywhere | `pnpm lint:arch` (`scripts/lint-arch.mjs`): no branch on the words of an error, no `kind` of an error, a code in every `routeCommandError`, no polling timer in `src/stores` or `src/hooks` (`poll-timer`: a fact is the session's), no rule of the domain in the page (`rule-module`: a deleted rule module, an export of `src/lib` or `src/hooks` named `can…`, `needs…`, `allows…`, `…Blocker`, `…Decision`, `is…Blocked`; the rules are `domain-policy`'s, the page presents them), no read of the start (`startup-read`: a command of `src/main.tsx`, `src/router.ts`, `src/stores/repository.ts` but Browse, `resolveBranchPrefix` outside Settings, `syncBranches("open")`), the engine only through the intents (`intent-call`: `commands.execute` and `commands.cancelOperation` only in `src/model/intents.ts`, each `app(…)` command of `crates/app-api/src/commands.rs` from its one module of `APP_COMMAND_CALLERS`), no store read in a presenter (`presenter-state`: no `.getState()` in `src/presenters`, nor a value import of `@/stores/…` or `@/model/store`, whose getters read the store; the caller passes the part it selected), the key of the selected project before a run waits (`late-project-read`: no `getSelectedProject`, `getSelectedRepositoryPath`, `getFullBranchName` and the like after the first `await` of an async function), a store that names a branch forgets the rows of a view of another session (`row-store`: `onRowsForgotten` of `src/stores/view-rows.ts`), nothing of a table read on a guessed end of a run (`run-end-read`: `syncCount` only in its store, its projection and the counts of `ALLOWLIST`, a read the table changes keys on `commitsRevision`; `projection-read`: no command and no `void` call in a `function project…` of `src/model/store.ts`); an exception is an `ALLOWLIST` entry with its reason, only of a timer of the UI (`poll-timer`), a write a test polls (`e2e-remote-poll`), a store that only projects the view (`row-store`), a layout of a failed branch (`failed-read`) and a count of the runs the window saw end (`run-end-read`) |
| a fact of the session (a family, `auth` of the sign-ins among them, its refresh rule, the scheduler, the demand) | `cargo nextest run -p domain-policy -p remote-facts -E 'test(/refresh|scheduler/)'` and `cargo nextest run -p repository-model -E 'test(/facts|session/)'`; `auth` also `cargo nextest run -p remote-facts -E 'test(/sign_in/)'` (the sign-ins its host reads); the e2e of the family moves the session's clock with `repo.advanceBackendClock(ms)` and asserts the counters of the fakes ([Session facts](../design/git-operations.md#session-facts)) |
| the frame of a session (what `warm_start.rs` keeps, the seed, the catch-up, a type a frame holds, the view's types of `domain-types` among them) or the start of the main window | bump `FRAME_SCHEMA` when a type a frame holds changes (no frame of the old schema is read, the first start is cold); `cargo nextest run -p repository-model -p operations` (`warm_start_test.rs`, the seeded sessions of `session_test.rs`, `rewrite_test.rs`), `pnpm e2e tests/e2e/startup/` (`warm-start.spec.ts`: B7, one `subscribe_view` and its channel before the rows) and `pnpm lint:arch`; a change of what a first sync patches: `pnpm perf:table --project=chromium` on the Studio (`warmFirstSync*`, B4) ([Warm start](../design/git-operations.md#warm-start)) |
| the next step, the Safe Push decision or `plan()` of `brd safe-push`; the sync, `patronus_view`, the robot list, the review scan or what the session derives (`repository_model::derive`) | `cargo nextest run -p bd-remote -E 'test(/scenario/)'`: one expectation per case that the app's session and `brd` both answer; the cases in `crates/domain-policy/cases/` updated in the same commit, the diff reviewed like code ([Scenario table](../design/rust-domain-authority.md#таблица-сценариев)) |
| a rule of `domain-policy` (a file of the [rule index](../../AGENTS.md#rule-index)) or what the view derives of it | `cargo nextest run -p domain-policy` (the table test of each rule beside it, `<rule>_test.rs`) and `cargo nextest run -p repository-model -E 'test(/derive|action_view|state/)'` (the parts of the view, `derive_budget_test.rs` its time, `patch_bytes_test.rs` the bytes of its patches); then the scenario table (the row above), and the page's presenter of what changed (`src/presenters/*.test.ts`) |
| a `Reason` code (`domain_types::reason`), an action or a blocker of an action (`domain_types::actions`) | `UPDATE_REASON_CATALOG=1 cargo nextest run -p domain-policy -E 'test(/reason/)'` writes `crates/domain-policy/reasons.json`, `UPDATE_ACTION_CATALOG=1 cargo nextest run -p domain-policy -E 'test(/action_catalog/)'` `crates/domain-policy/actions.json`; `src/presenters/reasons.test.ts` and `actions.test.ts` word them code by code, so a code without words fails `pnpm test:unit` |
| a spec, a doc, a test title, a rule of `domain-policy` or a presenter | `pnpm lint:specs` (`crates/spec-links`, its tests in `cargo nextest run -p spec-links`): every test link a line of its own, naming tests that exist (under `openspec/` by paths from the root; `psi-syntax:crates/<crate>/<path>` in the checkout cargo fetched at the revision of Cargo.lock, `cargo fetch` when it is not); the `targets:` of every spec, each once, paths from the root of files that exist; a link into a spec names one of its headings or a group of its requirements; the requirements of a group stand together in every spec; `openspec validate --strict` of every spec and of every change; no path of the old layout `spec/<area>/<name>.spec.md` ([Specs](specs.md)); every rule of `crates/domain-policy/src/` a target of each spec its `//!` header names (a header that names none fails); every presenter of `src/presenters/` a target of a spec |
| `#[cfg]` or `cfg!` code | Linux and Windows too: [Platform Checks](platform-checks.md) (a check on the Mac compiles only its side) |
| what the release app shows (a window that opens late, a "Loading…" frame) | [Real App Checks](real-app-checks.md) (`pnpm install-app`, Peekaboo) |

## Commands

See `package.json` for the full list of scripts.

```bash
pnpm install              # Install dependencies
pnpm run tauri dev        # The full app (frontend + backend)
UPDATE_BINDINGS=1 cargo nextest run -p branch-deck -E 'test(/the_bindings_are_what_the_export_writes/)'  # Write src/lib/bindings.ts
UPDATE_COMMANDS=1 cargo nextest run -p app-api -E 'test(/commands_json/)'  # Write crates/app-api/commands.json (the page mock's table)
pnpm dev                  # Only the Vite frontend (port 1420)
pnpm build                # The frontend into dist/ (E2E global setup runs it when its inputs changed)
pnpm install-app          # Unsigned release build of the .app, copied to /Applications (macOS)

pnpm test                 # test:backend + test:unit + test:perf + test:scripts (Rust, Vitest, the scripts; not E2E)
pnpm rust:affected        # The Rust tests the change reaches, on a host, the checks of texts first (#the-affected-tests); --print shows them
pnpm test:backend         # cargo nextest run --workspace
brd-host run any -- cargo nextest run --workspace  # The same on the host where it ends first, on this working tree
brd-host run any -- pnpm e2e  # The E2E suite there; --apply brings back what a command edits (pnpm e2e-up, pnpm fix:backend)
cargo nextest run -R latest  # Rerun what failed or did not run in the last run (record on in the user config)
pnpm test:unit            # Vitest (`vp test run`; src/**/*.test.ts)
pnpm test:scripts         # node --test of scripts/rust-affected.test.mjs (the guard of the Rust inputs among them) and scripts/e2e-affected.test.mjs
pnpm test:perf            # node --test of scripts/perf/test-processes.test.mjs

pnpm e2e                  # Playwright E2E tests (installs Chromium if needed; `pnpm setup:e2e` for every browser)
pnpm e2e:affected         # The E2E tests the change reaches, while iterating (#the-affected-e2e-tests); --print shows them, --base HEAD only the uncommitted
pnpm e2e-up               # E2E tests that rewrite the snapshots
pnpm e2e:webkit           # The E2E tests tagged @webkit in WebKit (playwright.webkit.config.ts)
DEBUG_E2E=1 pnpm e2e      # With the mock server's debug log and every page console line
E2E_PORT=3031 pnpm e2e    # On another port when another checkout's mock server holds 3030
pnpm test-server:dev      # Optional: the E2E mock server with auto-restart (needs watchexec); `pnpm e2e` reuses it
pnpm perf:diff            # The diff review performance test (playwright.perf.config.ts)
pnpm perf:table           # The branch view at 141 rows: layout, sync, renders, IPC (ui-theme.md#branch-columns); --project=webkit
pnpm perf:eager-js        # The JS every window loads before its page, by package and module (B13, rendering-performance.md#loading)
pnpm screenshots:readme   # The README images in docs/screenshots (tests/screenshots, the readme_showcase template)

pnpm lint                 # Every lint:* script
pnpm exec vp check        # Formatting, lint and types without fixing (what CI checks first)
pnpm lint:backend         # cargo fmt --check, then clippy -D warnings, edits nothing: 7 s after an edit of a crate on the Studio
pnpm fix:backend          # cargo fmt and clippy --fix: a whole check of the workspace each time (about 100 s), so
                          # only to apply clippy's suggestions; lint:backend after it
pnpm lint:frontend        # `vp check --fix` (Oxfmt, type-aware Oxlint) + lint:typecheck
pnpm lint:typecheck       # tsc of tsconfig.app.json, tsconfig.node.json and tsconfig.e2e.json
pnpm lint:cpd             # accio duplicates exact-clone detection (local; not in CI); fails on any exact clone or unreasoned/unclosed marker
pnpm lint:specs           # the test links of openspec/ and docs/ name tests that exist; the targets: of the specs name files, of every rule and presenter; the requirements of a group together; openspec validate --strict
pnpm lint:arch            # the page acts on the code of an error, never on its words, decides no rule, reads nothing before its subscription, calls the engine through src/model/intents.ts (scripts/lint-arch.mjs)
pnpm lint:e2e-pins        # the commands E2E tests answer in the page, pinned (crates/test-server/src/command_registry_test.rs)
brd lease clean --free     # the clean rules of .branchdeck.toml on the free lease slots (`--dry-run` only reports)
pnpm perf:monorepo pin|measure|summarize|compare  # brd's git processes and times on a pinned large clone (git-operations.md)
pnpm perf:bd-rebuild measure|summarize|compare  # the rebuild of the brd crates after a one-line edit (scripts/perf/bd-rebuild.mjs)
pnpm perf:test-processes measure|summarize|compare  # the git processes of every Rust test, its time in and beside git (docs/contributing/rust-tests.md)
cargo run -p branch-deck -- cli status -C <repo>  # agent CLI, JSON on stdout (docs/contributing/agent-cli.md)
```

## Debugging

- **E2E**: a run ends with its timing (start, slowest tests, stalled actions; `tests/results/timing.json`), and a
  failed test carries the console errors of its pages as the `page errors` attachment. A run with failed tests keeps
  their evidence in `tests/failed-runs/<start>/`, which the next run does not empty: the output directory of each failed
  test (`error-context.md`, the trace of a run with `--trace retain-on-failure`), the steps of each (`steps.json`: where
  its time went, the action it waited in) and the timing of the run; the ten newest such runs stay. Run with
  `DEBUG_E2E=1` for the debug log of the mock server and every console line live; without it the server logs warnings
  and errors only (`TEST_SERVER_LOG`, not `RUST_LOG`, which `.cargo/config.toml` forces to debug), and a green run
  prints none. Global setup installs Chromium when the version of Playwright has none; "Executable doesn't exist" of
  another browser: `pnpm setup:e2e`.
- **Types**: `pnpm lint:typecheck` isolates TypeScript errors.
