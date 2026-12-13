# Working in a Lease

**Status:** Active  
**Updated:** 2026-11-05  
**Tags:** [agents, worktrees, lease, git, history]

## Summary

How an agent works in this repository: the session in a worktree of the `brd lease` pool, what a lease shares with
the others, how its commits reach `master`, and the git and shell mistakes that cost sessions here.
[AGENTS.md](../../AGENTS.md) ("Session Workflow", "Worktrees", "Commits and History") keeps the short rules
and links here; the commands are [brd lease](../../openspec/specs/cli/lease/spec.md).

## Session Workflow

1. **Lease** a worktree before the first edit: `brd lease get --holder <agent-name> -b <branch>` in the main checkout,
   then work in the `path` it prints; its `home` names where the commits land, its `next` what to run
   ([Worktrees](#worktrees)).
2. **Read** the spec and the design doc of what you change ([Feature Index](../../AGENTS.md#feature-index)): the spec is the
   contract, the doc the why. Before changing a git operation, [Adding a git operation](../../AGENTS.md#adding-a-git-operation).
3. **Change** the code together with its spec, its test links and the docs it contradicts.
4. **Verify** by the table in [Verification](../../AGENTS.md#verification).
5. **Commit** in the lease, a conventional subject as in `git log` (`feat(bd): …`, `fix(e2e): …`, `docs(agents): …`),
   then land it on `master` of the main checkout with `brd -C <path> lease pick` (a brd without it: `brd pick --from
   <path> --follow -C <main checkout>`): the commit goes onto `master` as it is then, the lease follows; a conflict
   lands nothing and comes back to you (`conflict.next`), also when the update of the lease resolved it by words: build
   and test the merged files, then pick again. To bring the commits of the lease onto the tip of `master` without
   landing them, `brd -C <path> lease follow`: the update of the lease onto `master` that a conflict of the pick runs,
   its conflict a resolve session in the lease (`brd update --continue`, `--abort`). Never `git rebase` or
   `git merge` for it, never `brd update` in the lease (`lease_follows_home`, whose `next_steps` is the follow).
6. **Release**: stop the processes you started in the lease (the e2e mock server, `cargo watch`), then
   `brd -C <path> lease pick --return`, which lands the last commit without moving the lease and returns it in the same
   call (`brd lease return --workspace <path>` when everything landed already); a run on the Studio keeps nothing there.
   The return cancels each run of `brd-host` of the lease that has no end (`cancelled_runs`): wait for the runs you need
   first.

## Worktrees

Parallel work runs in a worktree of the `brd lease` pool (`~/.branch-deck/pool/<repo>-<hash>/`,
[brd lease](../../openspec/specs/cli/lease/spec.md)); never `git worktree add`, `EnterWorktree` or `isolation: "worktree"`.
- **Every session edits in its own lease**, the main session and a background job too, not only a spawned agent: other
  sessions work in this repository at the same time. A harness default such as "edit files directly in your working
  directory" does not override this rule. An agent may update its own git-ignored files (a plan, notes) at the original
  paths where its harness wrote them; nothing else is edited, built or committed in the main checkout, and those files
  are never copied into the lease or committed. Junie's UI reads only the original plan, so a lease copy diverges and is
  removed at return. The commits of a lease reach its `master` only by `brd lease pick` ("commit right away" means:
  commit in the lease, then `brd lease pick`).
- **Acquire**: `brd lease get --holder <agent-name> -b <branch>` creates `<branch>` at the HEAD of the checkout that runs
  it (local `master` in the main checkout, which may be ahead of `origin/master`; `-C <worktree>` cuts from another
  branch; without `-b` the worktree is detached) and prints the lease as JSON (`path`, `lease_id`, `home`, `next`).
  It does not fetch, unless `--at <rev>` (or `branchdeck.leaseAt`, the default of the machine or the repository) names a
  remote-tracking ref such as `origin/main`: the get fetches it and places the slot, detached or on `-b`, at its tip
  instead of the HEAD of the checkout, so no `git fetch && git switch` follows; `source_head` of the output is the commit
  placed, `--at HEAD` the old way. A fetch that fails refuses the get. Only a remote-tracking ref is fetched (`origin/main~1`, a
  local branch or a tag resolves from the checkout), and the tip is the one at the get's start, not after a wait in its queue.
  A lease above a newer baseline than its home branch has an upstream, `brd lease pick` is `source_on_newer_baseline` until
  `brd update` ran in the home checkout.
  A leased worktree is never handed out again.
- **Inside**: the rules of the main checkout apply (`.githooks/` via the shared `core.hooksPath`, `cargo nextest`).
  `node_modules` and `target/` survive a reuse; on macOS a new slot is an APFS clone of a free slot or of the main
  checkout, so it starts with them too. Run `pnpm install` when `pnpm-lock.yaml` changed. Run `brd workspace` in the
  lease when the session resumes and before a full build. When it names `home.build_config_changed`, the builds use an
  old build config, and `brd lease pick` moves the lease onto the tip. A pick that lands nothing needs no green check.
- **Rust cache**: every checkout keeps its own `target/`; never a shared `CARGO_TARGET_DIR` or `build.build-dir`: the
  unit hash of a workspace crate does not depend on the checkout's path, so worktrees would overwrite each other's
  units. Cargo never deletes a stale unit, so the return of a lease applies the clean rules of `.branchdeck.toml` (the
  stale units of `target/`, the e2e artifacts); `brd lease clean --free` applies them to the free slots now
  (`--dry-run` only reports). A get below the minimum free space also prunes the stale units and objects of the leased
  slots by their cargo rules, under the locks of cargo, so a build that starts meanwhile waits a moment. Where the
  brd-host agent runs (`brd-host setup --local`), its keeper does the same once a minute below one and a half of the
  minimum, so a get rarely meets it; its lines are in `~/Library/Logs/brd-host.log`. Dependencies are built with workspace-wide features (`.cargo/config.toml`) and line
  tables only.
- **Disk**: a get refuses as `low_disk_space` when the volume of the pool has less free space than
  `branchdeck.leaseMinFree` (git config, the machine's: `200G` on the user's Mac); tell the user, never pass
  `--min-free 0` on your own.
- **E2E**: the mock server listens on 3030 in every checkout; when another worktree's server holds it, run
  `E2E_PORT=3031 pnpm e2e` (any free port). Global setup refuses a server that serves another checkout, because
  Playwright reuses whatever listens on the port.
- **Notes**: `notes.local` of a leased worktree links to the notes of the lease, a directory outside the worktree
  that git ignores, in the pool directory (`<pool>/notes/<lease id>`, `notes` of `brd lease get`): logs, probes,
  patches and the outputs of a gate go there, and a lead reads them where the lease is, without a prompt for
  `.git`. The return
  removes the link and keeps the notes, so the next holder of the slot starts with empty notes, and a reviewer or the
  lead finds them with `brd lease notes --lease-id <id>` or `--holder <name>` (`--list` lists the files); nothing
  needs copying to `/tmp`. The notes of a returned lease expire after `branchdeck.leaseNotesKeep` (14 days) through
  `brd lease trim` and the keeper of a host. A session without a lease (a lead in the main checkout, an
  investigation) takes `brd notes --holder <name>`: notes of that holder in the same directory, which its lanes may
  write into, found again from any checkout and expiring 14 days after their last use; never a directory of notes in
  the main checkout, which Bazel and a clean see. Notes that a brd before kept in `.git/branch-deck/notes` stay there until
  they expire; `brd lease notes` names them where they are. The notes may be on another volume than the slot (an
  adopted worktree on another disk): the moves copy there, so nothing changes for the agent.
- **Release**: `brd lease return --workspace <path>` refuses local changes, a commit that no branch holds and that
  `master` lacks by content, or a process inside. A background command of your own session there is `kind: holder`:
  stop it, or pass `--stop-own` once you no longer need its output; a process of another session (`other`) never. The
  return stops the Bazel servers of the slot and the daemons that `[slot] servers` of `.branchdeck.toml` in the main
  worktree declares; a daemon of `[slot] ignore` keeps no slot busy. A detached daemon of a tool that serves only the
  slot is `other`: ask the user to declare it, never kill it. `--confirm-preserved` discards the changes and commits it reports, so
  pass it only when they are preserved elsewhere. The branch survives; the next get moves the worktree.
  `brd lease status` lists the pool. A worktree leased from the old Treehouse pool (`~/.treehouse/<repo>-<hash>/`)
  goes back with `treehouse return <path>`.

## Commits and History

How agents commit to this repository; "Git Operations" below is about the git the app runs.
- **Linear history, no merge commits**: not of master, not of an integration branch, not of an agent worktree branch.
- An agent lands the commits of its lease with `brd lease pick` (Session Workflow, step 5), never with
  `git cherry-pick`, which leaves `CHERRY_PICK_HEAD`, and brings it onto the tip of `master` without landing with
  `brd lease follow`, never a `git rebase`. By hand, outside a lease, bring a branch up to date with
  `git rebase <target>` and integrate it with `git merge --ff-only <branch>`. Rebasing your own branch in your worktree is fine: the
  "never write to the working tree" rule is about the app's code.
- `.githooks/` enforces it (`pre-merge-commit`, and `pre-commit` while `MERGE_HEAD` exists). Enable it once per clone,
  every worktree shares the setting: `git config core.hooksPath .githooks && git config merge.ff only`; with it
  `git config rerere.enabled false`, which keeps rerere off even where an `rr-cache` directory exists
  ([Pitfalls](#pitfalls)).
- Never `--no-ff`, never `--no-verify`, never `commit-tree` with two `-p`.

## Pitfalls

- **Same-second commits are the same commit**: a `git replay` or cherry-pick of a commit onto its own parent within one
  second writes the identical object, so "the copy" is the original. A test that needs a new copy makes the target
  diverge first (one more commit) or uses `cherry-pick -x`; a test that passes on a rerun is often this.
- **zsh does not word-split `$args`**: `args="--no-default-features --features=x"; cargo build $args` passes one
  argument. Write the arguments out, use `${=args}`, or run the loop under `bash -c '…'`.
- **An "unresolved import" of a module that clearly exists**, after another session moved branches under the same
  `target/`, is a stale cargo fingerprint: `touch` the crate's files and rebuild.
- **One stash and one rerere cache for every lease**: `refs/stash` and `.git/rr-cache` belong to the common git dir, so
  every worktree of the lease pool shares them, and a `git stash pop` in one lease can apply the entry another lease
  pushed meanwhile. Rerere replays a resolution recorded in one lease into the same conflict of a `git rebase`,
  `cherry-pick`, `merge` or `stash pop` in another ("Resolved '<path>' using previous resolution.", no markers left),
  matched by the text of the conflict alone, whatever that lease meant; git turns it on without any config once the
  `rr-cache` directory exists, and agents had filled it with 132 resolutions by 2026-10-29. So the clone sets
  `rerere.enabled false` ([Commits and History](#commits-and-history)), which no directory overrides; a conflict of
  `brd lease pick` opens its resolve session, which rerere never touched. Never `git stash` in a lease: keep work in
  progress as a WIP commit of the lease or a patch file in `notes.local/`. The return takes `notes.local` out of the
  worktree and keeps what it held ([Worktrees](#worktrees), "Notes"), so the next holder of the slot never reads
  another agent's logs as its own, and a probe or a log a reviewer still needs stays in `brd lease notes`.
