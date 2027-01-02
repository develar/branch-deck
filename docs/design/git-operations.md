# Git Operations: Working-Tree Safety, Exact Rewrites and Batching

**Status:** Implemented  
**Updated:** 2026-11-23  
**Tags:** [git, safety, performance, rewrite, replay, fast-import, lease]

## Problem

Branch Deck rewrites the checked-out branch: reword, move to another branch, add an issue reference, amend
uncommitted changes into an older commit, squash commits, unapply (drop) a branch, and update it onto its upstream. The
user is usually in the middle of their own work. The working tree and the index may hold uncommitted and staged changes that Branch Deck has no right to touch.
`git rebase`, `git commit -a` and `git reset --mixed` all write to the working tree or the index. They stage what the
user did not select, discard what the user staged, and depend on the user's `rebase.*` configuration.

A rewrite must also be invisible apart from what it is meant to change. Renaming a commit must not change who
committed it or when. Every commit after it must be recreated with the same author, committer, dates and timezones.

Branch Deck exists for large repositories, so speed is a goal. A process spawn costs milliseconds. An operation that
spawns git once per commit, note or file does not scale to hundreds of commits.

## Solution Overview

Every rewrite is done on objects and refs only:

- Message-only rewrites read the commits as raw objects (`cat-file --batch`) and write the new ones in one
  `git fast-import` stream, copying the `author` and `committer` lines byte for byte.
- Content rewrites use `git replay`, which applies commits in memory and never touches the working tree. Trees are
  combined with `git merge-tree --write-tree`, and working-tree files are read into a temporary index.

The checked-out branch then moves in one `update-ref --stdin` transaction with an old-value check (CAS). The user's
index changes only where HEAD's tree changed, and staged changes on other paths survive.

## Design

### Architecture

```mermaid
flowchart TD
    APP[src-tauri: a Tauri command, run_blocking of a core] --> CORE
    BD[bd-cli: arguments, JSON output, error codes] --> CORE
    E2E[test-server: the commands of the E2E mock] --> CORE
    APP & BD & E2E --> UC & TC & RM & RF
    APP & BD --> LP
    UC[update-core: Update Project, brd pick, the resolve sessions] --> TC
    UC --> CORE
    TC[trial-check: the trial checks, the landing gate, brd move-hunk; the diffs and the symbols of the commits] --> CORE
    TC --> FD[file-diffs, code-symbols: the typed diffs, the syntax summaries]
    LP[lease-pool: brd lease, brd workspace, the clean rules] --> CORE
    RM[repository-model: the branch table Rust derives, the guards of the push and robot actions] --> CORE
    RM -.->|until s7| TC
    RM -.->|until s9| NET
    CORE[sync-core: one core per operation, the expected HEAD, the order of the steps; the sync, the pushes, the baseline] --> OPS
    APP --> HR
    BD --> HR
    CORE --> HR[history-rewrite: the rewrites that need no sync, the grouping, the stores, the repository lock] --> OPS
    HR --> BI
    CORE --> BI[branch-integration: the archive step and the detection of integrated branches]
    BI --> OPS[git-ops: one module per operation or shared reader and writer, one git process per phase]
    OPS --> EX[git-executor: GitCommandExecutor, the one place a git process starts]
    OPS --> OC[(object-cache: LMDB keyed by object ids)]
    CORE --> OC
    RF[remote-facts: what GitHub and Patronus answer, and the writes to them] --> CORE
    RF --> NET[github, patronus, youtrack: HTTP only]
```

Each layer calls only the layers below it. The adapters (the app, `brd`, the E2E server) parse a request, call a core
(`<operation>_core(params, options)`) and present its result; the app and `brd` run no git of their own and call git-ops
directly only for reads that need no lock or guard, such as the patches of the diff view. A core is where an operation
is made safe against the app and the parallel `brd` processes, once for every caller (the cores of the rewrites that
need no sync, GitHub or Patronus are the crate history-rewrite; Update Project, `brd pick` and the resolve sessions
update-core; the trial checks, `brd move-hunk` and every reader of the diffs and the symbols trial-check; the lease pool
lease-pool; the readers and the writers of GitHub and Patronus remote-facts, over HTTP; the rest sync-core, which
reads no diff and no symbol and talks to no remote service but through git, so a change above it rebuilds no sync;
what the branch table shows and the guards of the app's actions on the remote are repository-model, on what the others
read): it takes the repository lock,
checks the HEAD the request was made for and orders the git steps. git-ops knows git and no policy: which arguments,
which process, how to read its output, each module one operation or one primitive that operations share; a rewrite there
runs the guards on the history it read and moves the branch with CAS. The `//!` headers of `crates/git-ops/src/lib.rs`,
`crates/history-rewrite/src/lib.rs`, `crates/sync-core/src/lib.rs`, `crates/update-core/src/lib.rs`,
`crates/trial-check/src/lib.rs`, `crates/lease-pool/src/lib.rs`, `crates/remote-facts/src/lib.rs` and
`crates/repository-model/src/lib.rs` map their modules by area; `crates/bd-cli/src/architecture_test.rs` fences the
edges on `cargo metadata` (sync-core, update-core and trial-check reach no HTTP crate, sync-core and lease-pool no
`file-diffs` or `code-symbols`, lease-pool and remote-facts no trial check and no update, repository-model none of
the crates beside it; the two dashed edges stand in its `ALLOWED`, each with the stage that removes it); the [Checklist](../contributing/adding-git-operation.md#checklist) of a new one
and the rest of [Adding a Git Operation](../contributing/adding-git-operation.md) say where it goes and which helpers
it reuses.

A rewrite of the checked out branch:

```mermaid
flowchart TD
    A[a core: repository lock, expected HEAD] --> G[rewrite_guard: no operation in progress, branch checked out, no merges in range]
    G --> R{What changes?}
    R -->|message only| W[commit_writer: cat-file --batch + fast-import, exact metadata]
    R -->|content| P[merge-tree --write-tree + git replay: amend, squash]
    R -->|drop, unapply| DR[git replay of the kept runs, then the dry run of the files on a copy of the index]
    W --> T[update-ref --stdin: CAS on the branch, temp refs deleted, reflog message]
    P --> T
    DR --> M[the guarded move of Update Project: the branch, then read-tree -m -u of the files]
    T --> I{HEAD tree changed?}
    I -->|no: reword, move, squash| D[done: index and working tree untouched]
    I -->|amend| U[update-index the amended files from the working tree]
```

Every path ends at one ref transaction. Only an amend writes the index (a squash keeps HEAD's tree: `prepare_plan`
refuses one that would change it), and the working tree is never written, except by the guarded move of Update Project: Update Project and the finish of its resolve session, `brd
pick`, the unapply and the reapply, and the drop of commits (their own sections below).

### Invariants

1. **Never write to the working tree.** No `checkout`, `checkout-index`, `switch`, `reset`, `rebase`, `stash`,
   `commit`, `cherry-pick`, `merge`, `restore`, `clean`, `apply` without `--cached`, no `read-tree -u` or `--reset`, and
   no `git history`. Reading working-tree files into a temporary index (`GIT_INDEX_FILE`) is allowed.
   `crates/git-executor/src/worktree_safety_test.rs` scans the production sources and fails on such an argument list.

   **The one exception is Update Project** (see "Update project" below), which must bring the upstream's files into
   the working tree, **its undo**, which takes them out again, **the finish of a resolve session** (see "Resolve
   session"), which is the same move to the tip that the session replayed, **`brd pick`** (see "Pick"), which
   moves the branch to the commits of another worktree replayed onto it and, with `--follow`, that worktree onto the
   same tip, and its undo, **and the unapply and the reapply of a virtual branch** (see "Drop and unapply",
   "Reapply"), which take its commits and their files out of HEAD and back, and their undo. All use a single two-way
   `read-tree -m -u <old HEAD tree> <new HEAD tree>`, which writes only the paths whose content differs between the two
   trees, and in a large index runs on an index of those paths cut out of the user's index ("The files of a move");
   the undo swaps the trees. Three guards come first: a dry run of the same command on a copy of the index (for
   `brd pick` and the reapply, a check of the paths the move changes, the dry run only where that finds one: "Pick",
   step 5), a check for ignored files where the move adds a file, and the CAS ref move. Uncommitted and staged changes
   on the other paths survive byte for byte; any overlap refuses the whole move before git writes a file, and the
   branch moves back. The exemption lives in
   `crates/git-ops/src/worktree_update.rs` only. Its functions are `pub(crate)`, and only `update_branch.rs` calls them:
   for the app's Update Project, `brd update` and `brd undo update:`, and, through its `pub(crate)`
   `move_branch_and_files_with` and `files_follow`, for the finish of a resolve session in `update_resolve.rs`, which
   moves HEAD only to the tip it reads from the session ref, and, through its `pub(crate)` `move_branch_and_files`, for
   `brd pick` in `pick.rs`, which moves HEAD only to the tip its own check replayed (`PickPlan`, private fields), a
   detached HEAD with `option no-deref`, and, through its `pub(crate)` `move_branch_and_files_carrying` and
   `apply_move_undo_with`, for the unapply in `unapply.rs`, which moves HEAD only to the drop its own check replayed
   (`DropPlan`, private fields, built only by `check_drop`, whose `DropKind` names the move) and moves the virtual branch
   in the same transaction, for the drop of commits for good in the same file (`apply_drop`, `branch-deck: drop`), and
   for the reapply in
   `reapply.rs`, which moves HEAD only to the pick its own check replayed (through `pick.rs`'s `apply_pick_carrying`)
   and deletes the unapplied branch in the same transaction. The safety scan allows `-u`
   there and asserts the number of such argument lists (two: the dry run and the update), so the exemption can't grow
   unnoticed, and it names the files that call those moves, each with its count (`MOVE_CALLERS`).

   **A slot of the lease pool is not the user's working tree** (see "Lease"). The pool owns it while it is free, and a
   get replaces its content: `reset --merge` of a slot that one `status` found clean, which writes the diff of the two
   commits, `checkout --force --detach` of a new slot or of one whose diff git refused, `clean -ffd` of a clone (the
   nested repositories it copied too), and on a return that the agent confirmed or a give-back, `reset --hard HEAD` and
   `clean -fd`. These argument lists live in `crates/git-ops/src/lease_slot.rs` only, and the safety scan asserts each
   count (`checkout` 1, `reset` 2, `clean` 2).

   **The changes of a remote run that the user asked to apply** (`brd-host run --apply`, see "Host slots"): `git apply
   --whitespace=nowarn` of the patch of the run to the files of the client, all or nothing, the index left alone. It
   lives in `crates/git-ops/src/host_client.rs` only, and the scan counts it (`CLIENT_WRITE_EXEMPTIONS`, one); an
   `apply` with `--cached`, `--numstat`, `--stat` or `--check` writes no file.
2. **The user's index changes only where HEAD's tree changes** (see the index policy below): by the move of the files,
   or the files an amend stages. Staged changes on other paths survive. A conflict with staged work is detected
   before any ref moves. If the update fails afterwards, the
   error is returned, never ignored.
3. **Every ref move is one `update-ref --stdin` transaction** (`crates/git-ops/src/ref_transaction.rs`) with an
   old-value CAS and a `branch-deck: <operation>` reflog message. Related ref changes go into the same transaction:
   the unapply's move of the virtual branch together with the move of HEAD, and the deletion of temporary refs. **One named exception:** the
   review fetch writes `refs/branch-deck/review/<n>/{head,base}` (of a stack also `…/<top>/layers/<n>/{head,base}`, of
   the read ahead of the waiting requests `…/<n>/ahead/{head,base}`) through `git fetch` itself (its refspecs, forced, no
   CAS, no reflog message): those refs only keep the fetched commits of a pull request reachable, nothing reads their
   old value, and no other operation writes them. Their pruning is a CAS transaction (see "Review fetch").

   **A second named exception: the refs `fast-import` moves.** Notes are written in the `fast-import` stream of their
   batch, one notes commit per notes ref, `from <notes ref>^0` when the ref exists (`write_notes_to_refs` and
   `write_commits_with_notes` in `crates/git-ops/src/commit_writer.rs`): the mapping and stack notes of a sync, the
   mapping notes of a reword and of a move of a hunk, the mapping notes a squash carries to the commits it replays
   (`write_notes_on_existing`, before its ref transaction), the detection notes
   (`crates/branch-integration/src/detection_notes.rs`). fast-import moves the notes ref itself when the stream ends,
   with the reflog message `fast-import`: it reads the ref again, refuses a new tip that does not contain that value
   ("not updating … new tip … does not contain …", exit code 1, so the operation fails), and moves the ref with that
   value as the old one. A writer that moved the notes ref meanwhile is therefore never overwritten. The check is a
   fast-forward, not the exact old value of a transaction: a notes ref moved back to an ancestor of the `from` commit
   meanwhile would be moved forward again. The notes of a sync and of the detection are only a cache, so their lost
   write fails nothing (`write_cache_notes`): it runs once more, from the tip the other writer left (its notes kept),
   and a second loss is a warning; a later sync writes them, as it does for the carried notes of a squash. Only an
   identity git cannot form fails it (`NoIdentity`, step 5), which no later sync gets past either
   (`a_sync_that_loses_the_notes_ref_to_another_writer_writes_again_and_finishes`,
   `a_detection_write_that_loses_its_ref_runs_again_and_never_fails`). The mapping notes a rewrite carries to its new
   commits (`write_commits_with_notes`) go once more too, the same stream from the tip the other writer left (the
   commits are the same objects), and a second loss fails the rewrite before its ref transaction: a rewrite during the
   sync of the one before it, which the engine runs side by side, does not fail on that sync's notes
   (`a_write_of_commits_that_loses_the_notes_ref_to_another_writer_goes_once_more_and_keeps_both_notes`).

   **The stack branches** (`{prefix}/stack/<root>`, see "Stack branch") follow the rule without an exception: a sync
   moves one with CAS on the tip it listed, only when every branch of its stack was built, and deletes the ones of
   stacks that no longer fork in one CAS transaction, never one with a remote branch or checked out in a worktree. A
   stack branch the sync did not rebuild keeps its tip, and nothing pushes it.
   The notes of a resolve session are not written this way: their commit is written on a temporary ref
   (`StoreNotes`), and the session's transaction moves `refs/notes/branch-deck/resolve` with CAS. fast-import also
   creates the temporary ref its commits are written on (`refs/branch-deck/tmp/<pid>-<time>-<n>`, a name of its own
   per run), which the operation's transaction deletes with CAS on the commit written last on it (`delete_temp_refs`
   of `WrittenCommits` and `WrittenStore`, `delete_temp_ref` of `WrittenEdit`).

   **A third named exception: the ref of a sync chain's commit writer** (`commit_chain.rs`). Each writer gets a
   temporary ref of its own (`unique_temp_ref`), because the branches of a sync build in parallel and the app's sync,
   `brd sync` and the trial builds of `brd check` run at the same time without a common lock. The ref reaches the disk
   only through the `checkpoint` of a resolve by words; then the end of the writer deletes it in its own stream
   (`reset <ref>` `from` the null id), else `reset` without `from` drops it from the memory of `fast-import`. Nothing
   reads its value, so there is no CAS. Up to 0.21 every chain wrote `refs/branch-deck/tmp/chain` and a checkpoint left
   it behind: the next checkpoint of another branch failed with "not updating … does not contain …".

   **The sweep of temporary refs.** A temporary ref left by a killed process keeps its objects alive. A sync lists
   `refs/branch-deck/tmp/` in the `for-each-ref` of its facts (`read_baseline_listing`) and deletes in one CAS
   transaction the ones older than an hour by the time in their name, and any name without a time (the old shared
   `chain`), so the delete costs a process only when there are some (`is_stale_temp_ref`, `delete_stale_temp_refs`).
   A resolve session sweeps the same way at its start (`sweep_stale_temp_refs`).

   **Ref moves that the files follow** (an update and its undo, `move_branch_and_files`) update `HEAD` (deref), not
   `refs/heads/<b>`, so git moves the branch HEAD points at, the one whose files the guarded update writes. That must
   be the branch the check used. git 2.56 refuses `symref-verify HEAD refs/heads/<b>` next to
   `update refs/heads/<b>` ("multiple updates for 'HEAD' (including one via its referent) are not allowed") and next
   to `update HEAD` ("cannot operate with deref mode"). So the transaction runs interactively
   (`RefTransaction::commit_while`): `start`, `update HEAD N H`, `prepare`, which takes the locks of HEAD and of the
   branch and checks the old value, then `symbolic-ref --quiet HEAD` under those locks, then `commit` when it
   is still `<b>`, else `abort` and `BranchSwitched`. While the locks are held, a `git switch` fails on `HEAD.lock`,
   so a switch at any point since the check refuses the move with nothing changed. No `symbolic-ref` runs before the
   transaction: when `prepare` fails (a switch to a branch at another commit fails the old value of HEAD), HEAD is read
   once more, so that switch is `BranchSwitched` too. The rollback runs the same way. The transactions also pass
   `--create-reflog`, so the undo finds the update in the reflog with `core.logAllRefUpdates=false` too.

   `commit_while` runs `update-ref --stdin` as an interactive git (`GitCommand::interactive`,
   `crates/git-executor/src/interactive_command.rs`): git with piped stdin, stdout and stderr, the config, the
   environment and the per-call `env` of every other call, a reply line awaited with a timeout (60 s; ref locks are
   taken without waiting). A dropped handle closes stdin and waits up to 5 s: `update-ref` then aborts and removes its
   lock files. Then it sends SIGTERM, whose handler in git removes them too, and SIGKILL only as the last resort, which
   would leave `HEAD.lock` and the branch lock behind (on Windows the kill of its job, as for every git). The same interactive git drives the chains of a sync
   (`commit_chain.rs`: one `merge-tree --write-tree --stdin -z` and one `fast-import` per branch, each step waiting for
   the reply of the one before) and the tree check of a trial sync (`crates/trial-check/src/check.rs`:
   `cat-file --batch-check` of the trees the object cache remembers).
4. **Guards before any rewrite of the checked-out branch** (`crates/git-ops/src/rewrite_guard.rs`):
   - no rebase, merge, cherry-pick or revert is in progress;
   - HEAD is not detached;
   - the range from the oldest rewritten commit to HEAD contains no merge; if it does, the rewrite is refused. A
     rewrite of commits it read (see "Rewrite history") takes this from the parents of its history, without a
     process (`History::check_rewrite`); a range it did not read, such as the undo of a squash, asks
     `rev-list --min-parents=2 -n1 HEAD ^<oldest>^@` (`check_rewrite_range`).
5. **Metadata**:
   - A message-only rewrite keeps the author and the committer (name, email, date and timezone) byte for byte, and
     the message bytes of every commit it does not reword.
   - A content rewrite (amend, drop, squash) keeps the author, and the committer becomes the current user and the
     current time, as with `git rebase`.
   - **One named exception:** a move of a hunk (`brd move-hunk`, see "Move a hunk") changes the trees of a range, but
     keeps author and committer byte for byte for every commit whose diff stays the same (`patch-id --stable`): the
     commits between the two whose change only shifted, and every commit above. Their virtual commits keep their ids,
     so the sync leaves their branches as they are. Only the two commits and those between whose diff of the file
     changed get the current user as committer.
   - Original signatures are stripped because a rewritten commit invalidates them. When `commit.gpgsign` is true, a new
     signature is made with Git's configured key for every new commit that lands on a branch; internal store and notes
     commits stay unsigned. A signing failure is `SigningFailed` (`signing_failed`) with Git's words, before any refs move.
   - The current user is `git var GIT_COMMITTER_IDENT` (`current_committer`, also for the notes commits); a git that
     cannot form it fails the write with `NoIdentity` before anything is written, the code `no_identity` of the app
     and of `brd`, which the page shows as the alert with the two `git config --global` commands. The notes of a sync
     and of its detection fail it the same way (`write_cache_notes` passes `NoIdentity` on): without them every sync
     would copy its commits again, and the alert would never come
     (`a_sync_whose_notes_git_cannot_sign_fails_with_no_identity`).
6. **Batch**: one process per operation phase, not one per item. **An operation reads a repository fact once** and
   passes it down: the baseline and its upstream come from `read_baseline` (`symbolic-ref`, `remote` and one
   `for-each-ref`, as `read_baseline_listing` reads them for a sync; a `brd` command keeps HEAD's branch, the remotes
   and the baseline in its `RepoContext` and passes them to its sync and its cores, `read_baseline_of`), never from `detect_baseline_branch` and then
   `resolve_baseline_upstream` (six processes; `the_baseline_and_its_upstream_are_read_once`); a check session and
   `brd move-hunk` take the baseline with its commit, HEAD's tip and the branch tips from one `read_listed_baseline`
   (`remote` and one `for-each-ref`) and walk the commits between the two ids; the directories come from
   the executor ([Executor](#executor); `the_directories_of_an_operation_are_read_once`); a step of a sync takes
   `RepoFacts`, `ConfigSnapshot` or the `SyncReport`. Only the witness is read again, under the lock: HEAD and the
   refs the operation read, where they may have moved since its check ([Repository lock](#regroup-rename-restack)). Never parse translated text; rely on exit codes and
   on `--porcelain` and `-z` output. **One named exception:** a branch description (`branch.<name>.description`,
   `brd describe` and the `descriptions` of a `brd group` plan) costs one `git config` process per branch, because git
   has no batch writer for config. The current descriptions are still read with one `git config --get-regexp`, and
   only the ones that differ are written.
7. **Git 2.54 or newer**, checked when the executor discovers git, on every platform, so that every command fails
   early with an install or upgrade hint.
8. **Every push of virtual branches decides under the repository lock, in Rust, what may go, and pushes after it**:
   `brd push` and `brd safe-push` after their sync and the app's pushes (of a branch alone, of a stack, up to a commit)
   through the plans of their intents (`Push`, `Land`) and their witness and freeze (`operations::land_execute`). Under the lock the commits and the leases are fixed; the network push sends exactly
   them (`<commit>:refs/heads/<name>`, `--force-with-lease=refs/heads/<name>:<lease>`) after it, so no writer waits
   for the network and a branch moved meanwhile changes nothing of what goes. A
   parked branch, one built on parked, one a merged Safe Push landed whole and one a running Safe Push holds are
   refused by the same view of the robots (`patronus_view`) on both sides, whatever the page checked before ("App
   stack push").

### Re-signing replay output

`git replay` cannot honor `commit.gpgsign`. When signing is enabled, the operation prepares the replay result, reads the
first-parent range from the first unsigned commit through its tip with one `rev-list` and one `cat-file --batch`, then
writes that suffix with one `fast-import --signed-commits=sign-if-invalid`. Already signed commits at the start of the
range are reused. The pass runs before the repository lock; its temporary ref is deleted in the same transaction that
moves the branch. With signing off, this pass does not run.

### Lock spans

Every core that takes the repository lock (`$GIT_COMMON_DIR/branch-deck.lock`, see "Regroup, rename, restack") holds
it only for the witness of what it read and its write: what it computes on the oids it read (the snapshot or the
history, merge-tree, `replay`, the check of the files (a dry run on a copy of the index, or by the paths), the `fast-import` of the new objects, a
trial, the landed report) runs before the lock or after it. One test per core pins the span: the subcommands that
start between the first and the last command under the lock, sorted, each once. A core runs on
`test_utils::lock_span::LockSpan`, a `brd` command on `bd_cli::fixture_test::LockSpanGit`: the same shim, a git that
logs `locked` while the holder record `branch-deck.lock.holder` exists (a lock writes it before the file lock counts as
taken and deletes it before the release), then runs the real git.

| Core (entry) | Under the lock | Test |
| --- | --- | --- |
| Move (`move_commits_to_branch_core`: `regroup_planned`) | `for-each-ref` (HEAD, its branch, the stores), `update-ref` | `a_move_locks_only_the_witness_and_the_write` (`crates/history-rewrite/src/regroup_test.rs`) |
| Conflict fix (`apply_conflict_fix_core`: `regroup_planned`, the fingerprint before the lock) | `for-each-ref`, `update-ref` | `a_conflict_fix_locks_only_the_witness_and_the_write` (`crates/trial-check/src/conflict_fix_test.rs`) |
| `brd group` (`regroup_commits_core`; its descriptions, one `git config` each, after the lock) | `for-each-ref`, `update-ref` | `a_group_locks_only_the_witness_and_the_write` (`regroup_test.rs`), `a_group_with_descriptions_locks_only_the_witness_and_the_write` (`crates/bd-rewrite/src/rewrite_test.rs`) |
| Rename (`rename_branch_core`) | `for-each-ref`, `update-ref` | `a_rename_locks_only_the_witness_and_the_write` (`regroup_test.rs`) |
| Reword of the app and `brd reword` (`reword_request_core`) | `for-each-ref`, `update-ref` | `a_reword_locks_only_the_witness_and_the_write` (`regroup_test.rs`) |
| Stack On, Unstack, Take Out of Stack and Stack Together (`restack_core`) | `for-each-ref`, `update-ref` | `a_restack_locks_only_the_witness_and_the_write`, `stack_together_chains_branches_oldest_at_the_bottom_without_a_rewrite` (`regroup_test.rs`) |
| Undo of a regroup (`undo_regroup_core`) | `for-each-ref`, `update-ref`; of the stores alone `update-ref` (its CAS the witness) | `an_undo_locks_only_the_witness_and_the_write` (`regroup_test.rs`) |
| Park, unpark (`park_core`, `unpark_core`) | `update-ref` (its CAS the witness) | `a_park_and_an_unpark_lock_only_the_write` (`regroup_test.rs`) |
| A need and its removal (`need_core`, `unneed_core`) | `update-ref` (its CAS the witness) | `a_need_and_its_removal_lock_only_the_write` (`regroup_test.rs`) |
| The drop of the lines of integrated branches in a sync (`drop_store_lines`, only while the lock is free; the stack parents, the parked branches and the declared needs in one drop) | `cat-file` (the stores), `var`, `fast-import`, `update-ref`, one of each | `a_drop_of_store_lines_locks_only_its_read_and_its_write` (`regroup_test.rs`) |
| Squash and its undo (`squash_commits_core`, `restore_branch_head_core`; the carried mapping notes before the lock) | `for-each-ref`, `update-ref` | `a_squash_locks_only_the_witness_and_the_write` (`crates/history-rewrite/src/squash_test.rs`) |
| Fold, `brd fold` (`squash_fixup_commits_core`; the carried mapping notes before the lock) | `for-each-ref`, `update-ref` | `a_fold_locks_only_the_witness_and_the_write` (`crates/history-rewrite/src/autosquash_test.rs`) |
| `brd fixup` (`fixup_commit_core`; the tree of the index and the commit before the lock) | `for-each-ref`, `update-ref` | `a_fixup_locks_only_the_witness_and_the_write` (`crates/history-rewrite/src/fixup_test.rs`) |
| Amend (`amend_uncommitted_to_branch_core`) | `for-each-ref`, `update-index`, `update-ref` | `an_amend_and_an_issue_reference_lock_only_the_witness_and_the_write` (`crates/sync-core/src/repository_lock_test.rs`) |
| Add issue reference (`add_issue_reference_to_commits_core`) | `for-each-ref`, `update-ref` | the same test |
| `brd move-hunk` (`move_hunk_core`) | `for-each-ref`, `update-ref` | `a_move_hunk_locks_only_the_witness_and_the_write` (`crates/bd-rewrite/src/move_hunk_test.rs`) |
| Unapply and its undo (`unapply_branch_core`, `undo_unapply_core`) | `for-each-ref`, `read-tree`, `symbolic-ref`, `update-index`, `update-ref` (`MOVE_UNDER_THE_LOCK`) | `an_unapply_and_its_undo_lock_only_the_witness_and_the_move` (`crates/sync-core/src/unapply_branch_test.rs`) |
| Drop of commits and its undo (`drop_commits_core`, `undo_drop_core`; the carried mapping notes before the lock) | the same five | `a_drop_and_its_undo_lock_only_the_witness_and_the_move` (`crates/history-rewrite/src/drop_commits_test.rs`) |
| Reapply and its undo (`reapply_branch_core`, `undo_reapply_core`) | the same five | `a_reapply_and_its_undo_lock_only_the_witness_and_the_move` (`crates/sync-core/src/reapply_branch_test.rs`) |
| Update Project of the app (`update_project_core`, after its fetch) | `read-tree`, `rev-parse`, `symbolic-ref`, `update-index`, `update-ref` (the witness, the local changes, the move; one `update-index`, the refresh the dry run and the move share) | `the_lock_of_the_apps_update_spans_only_the_witness_the_local_changes_and_the_move` (`crates/update-core/src/update_project_test.rs`) |
| The merged pull requests of an update's check (`MergedPullRequests::merged_since`, asked after a conflict; a network request of `brd update`) | nothing: the check asks them before the lock, the concurrency scan cannot see a call through a trait | `the_merged_pull_requests_are_asked_without_the_repository_lock` (`crates/update-core/src/landed_test.rs`) |
| `brd update` (`update_and_resolve`, an update that applies; onto the home branch of a lease too: `brd lease follow`, the update after a conflict of `brd lease pick`) | the same five | `the_check_of_an_update_runs_before_the_lock` (`crates/bd-update/src/update_test.rs`) |
| Undo of an update (`undo_update_core`) | `for-each-ref`, `read-tree`, `symbolic-ref`, `update-index`, `update-ref` | `the_undo_of_an_update_locks_only_the_witness_and_the_move` (`update_project_test.rs`) |
| The start of a resolve session (`prepare_session_start`, `PreparedStart::start`) | `fast-import`, `log`, `rev-parse`, `symbolic-ref`, `update-ref` (the mark and the witness, the state with the session ref, the copies) | `the_start_of_a_resolve_session_locks_only_the_witness_and_its_write` (`update_project_test.rs`) |
| `brd update --continue` (`continue_resolve`; a `--dry-run` takes no lock) | `cat-file`, `config`, `diff-tree`, `fast-import`, `read-tree`, `replay`, `rev-parse`, `symbolic-ref`, `update-index`, `update-ref`: the whole round and the finish, an exception (below) | `a_continue_of_a_resolve_session_holds_the_lock_for_its_round_and_its_finish`, `the_landed_report_of_a_finished_session_runs_after_the_lock` (`crates/bd-update/src/resolve_test.rs`) |
| `brd update --abort` (`abort_resolve`; the removal of its copies after the lock) | `cat-file`, `for-each-ref`, `update-ref` (the session, its CAS delete, the sweep of stale temporary refs) | `an_abort_of_a_resolve_session_locks_only_the_read_of_the_session_and_its_delete` (`resolve_test.rs`) |
| `brd pick --from --follow` (`pick_core`; the `log` of the messages of the commit rules before the lock) | `for-each-ref` 2, `read-tree` 2, `rev-parse` 2, `symbolic-ref` 2, `update-index` 2, `update-ref` 4 (the marks, the witness of both worktrees, the local changes on the paths the moves write with the probe of the check: a file again only when its stat data changed or it was written within the racy margin of its hash, the index entries only when the index file changed; the two moves) | `the_check_of_a_pick_runs_before_the_lock` (`crates/bd-update/src/pick_test.rs`) |
| `brd pick --remote` and the app's Pick Remote Commits (`pick_remote_commits_core`), the undo of a pick (`undo_pick_core`, the app's through `undo_pick_remote_commits_core`) | `for-each-ref`, `read-tree`, `rev-parse`, `symbolic-ref`, `update-index`, `update-ref`; the undo `for-each-ref`, `read-tree`, `symbolic-ref`, `update-index`, `update-ref` | `a_remote_pick_and_its_undo_lock_only_the_witness_and_the_move` (`pick_test.rs`) |
| The app's push (`operations::push::execute_push`: a branch, a stack, up to a commit, an unapplied branch) | `for-each-ref` (the full witness and the freeze of the commits and the leases) | `a_push_locks_only_the_witness_and_the_freeze`, `a_push_that_sends_holds_no_lock_and_sends_the_commit_it_froze` (`crates/operations/src/push_test.rs`) |
| A start of the app and of `brd safe-push` (`operations::land_execute::execute`) | `for-each-ref` (the full witness and the freeze of its push) | `a_start_locks_only_the_witness_and_the_freeze`, `a_start_cancels_the_robot_it_replaces_pushes_and_starts_in_the_order_of_its_plan` (`crates/operations/src/land_execute_test.rs`) |
| `brd push` (its sync before the lock, `bd-core` `sync_command::sync`, then the run of the app's push) | `for-each-ref` (the full witness and the freeze) | `a_push_of_bd_locks_only_the_witness_and_the_freeze`, `the_network_push_holds_no_repository_lock`, `the_robot_list_of_a_push_is_read_outside_the_repository_lock` (`crates/bd-remote/src/push_test.rs`) |
| `brd safe-push` (its sync before the lock, then the start above; `--dry-run` takes no lock) | `for-each-ref` (the full witness and the freeze) | `a_safe_push_locks_only_the_witness_and_the_freeze` (`crates/bd-remote/src/safe_push_test.rs`) |
| `brd land` by a push into the target (its sync before the lock, then the start above) | `for-each-ref` (the witness of the copy, the remote-tracking ref of the baseline and the checked out branch) | `a_land_by_a_push_locks_only_the_witness` (`crates/bd-remote/src/land_test.rs`) |
| `brd request-review` (its sync before the lock, then the request; the lock only for the push of `--push`) | `for-each-ref` (the full witness and the freeze of the push) | `a_request_locks_only_the_witness_and_the_freeze_of_its_push` (`crates/bd-remote/src/request_review_test.rs`) |

The `read-tree` of these rows is the move of the files (`read-tree -m -u`), with the `update-index` that refreshes the
user's index before it. Where the index file has 16 MB or more the move merges an index of the paths it changes ("The
files of a move"), and each of these rows has `diff-tree`, `ls-files` and `write-tree` too, and more `update-index`;
the repositories of these tests are below that, and `a_move_in_a_large_index_follows_by_the_small_index_and_its_dry_run_merges_it`
(`crates/git-ops/src/worktree_update_test.rs`) pins the processes of such a move. In a repository of Git LFS the
`read-tree` runs the smudge filter, which downloads what the store lacks: every core whose move writes files fetches those objects before
its lock ("Git LFS" below), so its smudge under the lock reads the store only.

**The wait.** A core waits for another process that holds the lock as its caller says (`RewriteOptions::lock_wait`):
the app while the holder lives (its Stop Waiting cancels), `brd pick`, `brd lease pick` and the update of a lease after
its conflict while the holder lives up to `--lock-wait` (above, "Pick" step 6), every other `brd` command 10 s
(`DEFAULT_LOCK_TIMEOUT`), then `locked`. A short span is what keeps these waits short.

**One exception remains**, pinned as it is, and no change adds a computation under it: `brd update --continue`, which
holds the lock from its read of the session to the end of its finish (the commit of the round, the replay of the rest,
  the exact check of the finish and the move); it is in "Follow-ups".

An app landing that pushes into its target also keeps its registry `Resource::Ref` reservation beyond the repository-lock
span above: it holds the target through Update Project and the following sync, adding `Resource::Head` for the update.
That registry reservation serializes landings and fetches of the same target in the session; it does not hold the
repository lock across the update's fetch or sync.

**Without the lock:** every sync (the app's, `brd sync`, the sync `brd push`, `brd safe-push`, `brd land` and
`brd request-review` run first, whose refs the witness of their push holds, the `--sync` of a `brd` rewrite after its release:
`a_rewrite_beside_a_running_sync_does_not_wait_for_it` in `crates/bd-cli/src/sync_test.rs`,
`the_sync_of_a_rewrite_runs_after_the_lock` in `crates/bd-rewrite/src/rewrite_test.rs`) but its drop of store lines
(above), a fetch (`fetch.lock`), every
network push and every request to a remote service (`crates/git-executor/src/concurrency_scan_test.rs`), the restart
of a robot on its remote branch (`a_restart_on_the_remote_branch_takes_no_lock`), the delete of an unapplied branch
(its CAS), and the dry runs.

### Git LFS

A move whose files follow writes them under the repository lock (`read-tree -m -u`, Lock spans above), and in a
repository of Git LFS git runs the smudge filter for every file the filter `lfs` converts: it downloads each object the
store lacks, so the lock was held across the network, and every rewrite of the app and of `brd` waited for the
download. A pointer in the user's working tree, even for a moment, is no way out: the files are the user's, an IDE
reads them as they change. So the objects come first: before each lock, the core fetches what its move needs
(`git_ops::lfs::prefetch_lfs_objects`), and the smudge under the lock reads the store only.

- **Where**: `lock_witnessed` of `history_rewrite::repository_lock`, before each lock of a computed rewrite that moves
  files (`Prepared::worktree_moves`: an unapply, a reapply, a drop and the undo of each, the undo of an update and of a
  pick, the target and the source that follows), so a witness that missed and a computation once more without the lock
  fetch again; before the lock of Update Project and of `brd update` (`UpdatePlan::worktree_move`), and of a pick
  (`PickPlan::worktree_moves`, the target and the source that follows). A resolve session computes its finish under
  the lock (the start that its words finish at once, every round of `brd update --continue`), so its fetch takes what
  is known before: the paths that change from HEAD to the upstream tip the check read (`SessionState::worktree_move`),
  before the lock of the start and of each `--continue`; the local commits on top come from the store already.
- **What**: nothing without `$GIT_COMMON_DIR/lfs/objects`, no process: a repository without objects of LFS, also where
  the filter is configured for every repository (the system config of Git for Windows). Where the operation read its
  config anyway (`ConfigSnapshot`: `brd` without `--prefix`, `brd update --continue`), its `lfs.storage` is a fact of its
  executor (`LfsStorage`) and the check takes the `objects` there, no process more. Else the paths the move changes
  (`diff-tree`), their filter at the target (`check-attr --source`), the pointers of those `lfs` converts (one
  `cat-file`), and the objects the store lacks (`<objects>/<oid[0..2]>/<oid[2..4]>/<oid>`, no process). Only with one
  missing: one `config` (whether the smudge downloads, `LfsConfig::smudge`: not with `--skip` or
  `GIT_LFS_SKIP_SMUDGE`, then the smudge under the lock writes the pointers itself; `lfs.storage`; the remote as Git
  LFS picks it: the remote of the branch, `remote.lfsdefault`, the one remote, `origin`), then
  `git lfs fetch --include <the paths> <remote> <target>` under the policy of a remote command
  (`git_ops::remote_command`), one fetch per 8 KiB of paths (`include_lists`): never one without `--include`, which in a
  partial store could pull gigabytes. Each path is a pattern that matches it (`include_pattern`): Git LFS splits the
  list at its commas, trims each item and matches it as a wildmatch, so a character of a pattern (`*?[]\`) and a
  leading `!` or `#` are escaped by a backslash, and a comma or a blank at an end, which no escape keeps, is `?`.
- **A failed fetch** is the error of the operation, before its lock, nothing written: the computation is discarded;
  unless the repository lives on the pointers of what it can not download (`lfs.skipdownloaderrors`,
  `GIT_LFS_SKIP_DOWNLOAD_ERRORS`, read only then), where the other lists are fetched still and the move goes on with no
  network under the lock: the fetch marks the move of its worktree from HEAD (`lfs::downloads_held_back`, kept in the
  process until the move takes it; not by the target, which the finish of a resolve session knows only under the
  lock), and its `read-tree -m -u` runs with `-c lfs.fetchexclude=*`. The smudge reads every object the store has
  whatever the exclude, the fetch put there all it could get, and for the rest it writes the pointer, as a failed
  download would, without a request; the user's own `lfs.fetchexclude` keeps its pointers as well. Not a list of the
  paths: `*` has no length limit (a command line of Windows), and it covers a path the fetch could not foresee.
- **Deadline**: each fetch, as the pull of a new lease slot, is killed with the processes it started after
  `LFS_IDLE` (10 min, `git_ops::remote_command`) without a line of progress, to the file of `GIT_LFS_PROGRESS` (a
  line per part of a transfer) or to stderr: past the time git-lfs takes itself to give up a dead transfer (30 s of
  `lfs.activitytimeout` a try, 8 retries, 10 s between them at most: about five minutes), so only a hang is killed, a
  helper that never answers or a transfer that never ends, never a slow download. No cap on the whole: a large honest
  download takes what it takes, and the user cancels it. git-lfs does its own HTTP, which `http.lowSpeedLimit` of the
  policy does not reach. On Windows a kill ends the job object of git, git-lfs with it; where Windows puts git into
  none (`sync_utils::process_tree`, which warns once), the kill ends git alone and git-lfs runs on until it ends by
  itself. A fetch also ends as the operation is canceled: the Stop Waiting of the app's wait for the lock
  (`LockWait::canceled`), which a bounded wait of `brd` never is.
- **Not covered**: a computation under the lock whose target is known only there (a witness that missed past
  `CHECKS_WITHOUT_THE_LOCK`, a rewrite under a lock its caller holds, the files of an interrupted move that follow under
  the lock); a repository whose `lfs.storage` keeps the store away from `$GIT_COMMON_DIR/lfs`, has no
  `$GIT_COMMON_DIR/lfs/objects` either, and whose operation read no config before (the app's moves, `brd` with
  `--prefix`): a check without a process can not tell it from one without LFS. There the smudge downloads under the
  lock as before.
- Tests: `crates/bd-update/src/lfs_prefetch_test.rs` (a fake smudge that logs the lock and whether its object came
  from the store, was excluded or needed the network, a fake `git lfs fetch` beside the git of `LockSpanGit`, one test
  per family: Update Project, an unapply and a reapply, a drop, a pick, each with its undo, a resolve session's start
  and `--continue`; a move whose objects are stored, a failed fetch, a store that `lfs.storage` moves, a drop and a
  resolve session of a repository that skips download errors, excluded under the lock),
  `crates/git-ops/src/lfs_test.rs` (the patterns, the lists, the cancel, a hung pull killed and a slow one that makes
  progress finishing), the processes: `a_drop_of_a_file_of_git_lfs_fetches_what_the_store_lacks_before_the_lock`
  (`crates/sync-core/src/process_budget_test.rs`).

A new slot of a lease pool is the other case: its checkout under the clones lock writes the pointers, and the get
pulls the content after the release ("Lease").

### Minimum Git version

| Feature | Since | Used for |
|---|---|---|
| `merge-tree --write-tree` | 2.38 | conflict detection and tree merges without a working tree |
| `merge-tree --merge-base` | 2.40 | cherry-pick semantics in sync, the amended tree |
| `git replay` | 2.44 | replaying commits in memory |
| `fast-import --signed-commits=strip` | 2.52 | stripping signatures that a rewrite invalidates |
| `replay --ref-action=print` | 2.53 | reading the new tip without letting replay move refs |
| `replay --ref`, dropping commits that become empty | 2.54 | segment tips that are commit ids, not branches |
| `fast-import --signed-commits=sign-if-invalid` | 2.54 | signing rewritten branch commits with `commit.gpgsign` |

The minimum is therefore **2.54** (`MIN_VERSION` in `crates/git-executor/src/git_info.rs`). On macOS a Homebrew git
is preferred, and its one `git version` gives both the check and the version. A successful discovery is kept for the
process (`DISCOVERED` in `git_command_executor.rs`): every executor without a git of its own (`with_info`) shares it,
instead of running `git version` again on its first command. On other platforms the upgrade hint names the git-core PPA (Ubuntu) and Git for Windows. Every failed
discovery is one summary line, then the hint (`UPGRADE_HINT`), a `GitNotFound` that a command of the app answers as
`git_not_found` (the subscription of the window finds it first: no check of git runs before), and the app shows the
line as the title: "Cannot find
Git: <reason>" for a git that is missing or fails to run (the macOS `/usr/bin/git` stub without the Command Line Tools
exits with an `xcrun: error`, its first line is the reason), "Git 2.39 is too old: Branch Deck requires Git 2.54 or
newer" for an old one. CI checks the runner's git in `.github/workflows/test.yml`.

### Executor

All git runs through `GitCommandExecutor` (`crates/git-executor/src/git_command_executor.rs`):

- Every call gets `-c core.quotePath=false -c color.ui=never -c log.showSignature=false
  -c i18n.logOutputEncoding=UTF-8` and the environment variables `GIT_TERMINAL_PROMPT=0` and `GIT_OPTIONAL_LOCKS=0`
  (one exception: the `status` of a slot of the lease pool may write the slot's index, [Lease](#lease)).
  The encoding keeps `log` and `show` messages in UTF-8 for a user who reads logs in another one: the commit list drops
  a record that is not UTF-8.
- Inherited `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE` and `GIT_NOTES_REF` are removed. A temporary index is always
  passed explicitly, in the per-call environment, which is applied after the removal.
- The executor knows no git beyond running it: a rev or ref fact (`resolve_tree_id`, `ref_exists`) is a function of
  `git_ops::revs`. It carries what its operation read once, for the steps it passes the executor to (`with_fact`, one
  value per type, which it never reads itself): the directories of the repository (`with_repository_dirs`,
  `with_dirs_of`), so the guards, the lock, the worktree, the index of a dry run, `index.lock`, `FETCH_HEAD` and the
  landed state are paths of those directories (`RepositoryDirs::git_path`) and start no `rev-parse`; a step on
  another path (the source worktree of `brd pick`) reads its own. `brd`'s context attaches the directories it reads;
  Update Project, its undo, the resolve session, `brd pick` and the rewrites of the checked out branch read them once at
  their entry.
- stdin is null unless the call pipes it: git never inherits the stdin of the app or of `brd`. On Windows git queries
  its stdin handle at startup, which waits while a read of the same pipe is pending in our process (`brd check --plan -`
  reads a plan from stdin).
- `GIT_NOTES_DISPLAY_REF` is set to an empty value. It replaces an inherited one and turns off `notes.displayRef`. So
  `%N` shows only the notes of `core.notesRef`, the mapping notes, or those of an explicit `--notes=<ref>`. With
  `notes.displayRef=refs/notes/*`, `%N` would otherwise print the notes of every ref, and the mapping readers would take
  a wrong id. The mapping readers also parse only the first line of a note.
- stdout is a pipe, so git never starts a pager and callers do not need `--no-pager`.
- Every git inherits a soft open-files limit of 65536, or the lower hard limit: the app binary and `brd.exe` raise their
  own first in `main` (`sync_utils::open_files`). launchd starts the app with 256, and git keeps as many pack files
  open as its limit lets it, so in a repository of a thousand packs a `push` had no descriptor left for the pipe of
  its `pack-objects` ("Too many open files").
- On Windows git opens no console window (`CREATE_NO_WINDOW`, `sync_utils::child_process::windowless_command`) while our process has none. The release
  app is a GUI program, so Windows gave every git a console of its own, which Windows Terminal showed as a window in
  front of the app, five to thirteen a second. `brd` and a debug build of the app have a console, and their gits share
  it, so a Ctrl+C ends them too. Every other program starts the same way (`console_window_scan_test.rs`).
- Paths after `--` are names: an argument list that puts any there starts with `--literal-pathspecs` (git's global
  option, the same as `GIT_LITERAL_PATHSPECS=1`), so `a*.txt` matches no `ab.txt` and `:name` is no pathspec magic.
  No call needs a glob or magic; `git_usage_scan_test.rs` checks the lists.
- Special exit codes still apply: `merge-tree` and `replay` exit with 1 on conflicts. `merge-tree --stdin` exits with
  0 even then: each merge of its output starts with its status, 1 clean and 0 conflicted
  (`merge_tree_output::parse_batch_merge`, the one reader of a merge of a `--stdin` run, from its whole output or
  from the running process of the sync's `CommitChain`).
- An operation can count its processes: `with_process_stats` gives an executor whose clones count every process they
  start, interactive ones included, by subcommand, with its wall time. The summary is logged at info level when the
  last clone is dropped (`git processes`, e.g. `merge-tree 2×40ms, log 5×31ms`). The sync and every `brd` command count
  theirs; `brd -v` prints the summary. Tests assert on `process_stats().by_command()`; the budget of every operation is
  pinned, process by process, in `crates/sync-core/src/process_budget_test.rs`,
  `crates/update-core/src/process_budget_test.rs`, `crates/trial-check/src/process_budget_test.rs`,
  `crates/remote-facts/src/process_budget_test.rs` and `crates/branch-integration/src/process_budget_test.rs` (the
  cores) and
  `crates/bd-cli/src/process_budget_test.rs` (what a `brd` command adds), so a change that saves a process lowers a
  number there.

**One builder, one spawn core.** A git invocation is `git.cmd(&args, repository_path)` (`GitCommand`), configured with
`.env(&[(k, v)])`, `.stdin(&bytes)`, `.accept(&[1])` (non-zero exit codes that are still success) and
`.timeout(duration)`, and run by one finisher:

| Finisher | Returns | A non-zero exit code |
|---|---|---|
| `.text()` | stdout as text, trimmed | an error with git's stderr, unless accepted |
| `.bytes()` | stdout untouched (`-z`, `cat-file --batch`) | as `.text()` |
| `.lines()` | the non-empty lines of stdout, trimmed | as `.text()` |
| `.output()` | `GitOutput { stdout, stderr, code }`, when the code is the answer | as `.text()` |
| `.status()` | `GitOutput`, whatever the code | not an error, logged at debug level only |
| `.stream(handler)` | stdout to `handler` in chunks, on the calling thread | as `.text()`; `ControlFlow::Break` kills git and ends with `Ok`, without a look at the code |
| `.progress(on_line, stop)` | stdout as text; each stderr line to `on_line` (`fetch --progress`) | an error with the stderr messages, not the `\r` updates |
| `.interactive(delimiter)` | an `InteractiveCommand` for a reply protocol | `read_record` or `finish` fails with git's stderr once git exits |

`GitCommand::spawn` is the only place a process starts, and every finisher but `interactive` runs on
`GitCommand::run`: stdin is written from its own thread, so a large input cannot deadlock against a full stdout pipe;
stdout and stderr are read by threads that send their events to the calling thread (a bounded queue, so a slow
`stream` handler holds git back instead of filling the memory); a timeout or a `ProgressStop` (an idle timeout, a
cancel) makes the run poll and kill git, the error a `StoppedCommand`, and after git exits the rest of its pipes is
awaited for 500 ms only, because a helper of git (ssh, a credential helper) may hold them open. The 500 ms count only
while the run waits, not while a handler of the lines runs: what git wrote waits in the queue meanwhile, and a handler
that took long on the last lines of a push (two `update-ref` of a test on Windows) cost its `--porcelain` report,
which comes after them, so that a push the remote took read as refused. A kill ends git and every process it started
(`crates/sync-utils/src/process_tree.rs`, as `sync_utils::child_process::run_child` does for its child): an ssh of a remote that does not answer reads no end of its pipes and would run on after git. On Windows
the kill ends the job object of git (`ProcessTree::start`: git is created suspended, with `CREATE_SUSPENDED` beside the
creation flags its `windowless_command` set, which `WindowlessCommand` keeps since std tells none back, put into the
job and only then resumed, so a process git starts at once is in the job too; where Windows makes no job or puts git
into none, git runs without one, a warning says so once, and its kill ends git alone: failing the start would fail
every git; a git that can't be resumed is killed before it runs): `git` on `PATH` is mostly the launcher of Git for
Windows (`Git\cmd\git.exe`), which starts the real git as its child, and a kill of the launcher alone would leave that
git running with its ssh or helper, its lock files and our inherited pipe handles. The job allows no breakaway: the
MSYS runtime of Git for Windows asks to break away from a job that allows it for every program it starts, so an ssh
command with an option, a credential helper or hook that git runs through its sh would end outside the job and outlive
the kill. On Unix the kill takes the processes
below git by their parent pids (a list of the pids, parents and starts, without the working directories and arguments
of a full scan: about 4 ms at 650 processes, where the full scan takes 17 ms) in rounds, and kills nothing before two
rounds in a row found the same processes, every one halted. A round stops git and what the rounds before found
(`SIGSTOP`, so nothing forks more; again each round, as another process may have continued one), then scans in passes:
each stops what it found new and waits until each of its threads has stopped (a thread in the middle of a fork
finishes it first, while macOS calls the process stopped as the signal comes; at most 10 s in all), until a pass finds
nothing new. The first round never settles; a later one that finds nothing new, in which every process halted (git
too) and every scan read the list (a list no read kept up with is no empty scan), confirms the tree (at most 8 rounds),
and then the kill takes it from the bottom up, each process once its children have exited (zombies of their stopped
parent), git's children before the caller kills git. Until then every process found stays stopped and alive, so what a
round missed, at any depth (a hook's sh and its node, a fetch's `git-remote-https`), is still below a process that is
there, and the next round finds it. A scan after the kill finds what git started after the last round, when a process
outside the kill continued it (an external `SIGCONT`: the job control of a terminal, as git shares the group of its
caller), kills it and logs the kill as not settled, with why (`Unsettled`: the rounds ran out, a killed process did not
exit within 10 s of the first kill, the scan after the kill read no list after `MAX_PASSES` tries, or it found
processes); the scan runs whatever the waits did. Only a freezer would hold a git that something keeps continuing.
The usual tree takes four scans, a git without children three. A kill whose rounds
or waits ran out kills what it found without waiting and logs that a process may outlive it. So git dies last: a
stopped process that outlived its parent would go to launchd or init alive, and on macOS the exits of such processes
made the kernel send SIGHUP to the process group that git shares with the caller, the caller too. A process counts as
exited only once its exit ended: on macOS libproc describes a process no more from the start of its exit, while the
kernel has yet to give its children to launchd, so the kill reads `sysctl(KERN_PROC_PID)`, which lists it until it is
a zombie (`process_scan::exited`); a parent killed in that window sent the SIGHUP in about one kill in ten under a
launchd job (`CI`'s macOS runners). The list of the
processes is read whole: on macOS one that fills its buffer (a churn of processes between the count and the list) is
read again into twice the room. A signal goes only to
a process that still has the
start time the scan read, so a reused pid gets none. A process whose parent exited before the kill, which the system gave
to launchd or init (a daemon that detached), is not found and runs on. git stays in the process group of the caller, so
the passphrase prompt of an ssh in a terminal still reads it; on Linux `PR_SET_CHILD_SUBREAPER` would keep such orphans
findable, at the cost of reaping every orphan of the caller's children, and is not used. A git that exits by itself
ends nothing. Each run is one tracing span (`git`, with the command, the exit code
and the time), and a guard kills a git that still runs and counts the process however the run ends: a handler error, a
stop or a `Break`. Text is decoded with `String::from_utf8`, lossily only when it is not UTF-8; stderr is read as bytes
and decoded lossily, the interactive one too. Three shorthands stay for the common one-liners: `execute_command` is
`.text()`, `execute_command_lines` is `.lines()` and `execute_command_with_status` is `.status()` as text (trimmed
stdout on success, trimmed stderr otherwise, and the code); every other call is the builder. Besides its construction (`new`, `with_info`, `get_info`) and the process
counts (`with_process_stats`, `process_stats`), that is all the executor offers: it knows no git command, and what a
command means (a commit or a tree by name, whether a ref exists) is a function of `git_ops::revs`.

### The files of a move

A move of HEAD that the files follow (Update Project, a pick and its follow, the unapply, the reapply, the drop, their
undo, the finish of a resolve session: `move_with_index_lock` of `crates/git-ops/src/update_branch.rs`) writes the
working tree with one two-way `read-tree -m -u`, the exception of invariant 1. On the user's index that command costs
the whole index, whatever the move changes: `builtin/read-tree.c` frees the cache tree before it merges, so it walks
every entry and builds every tree again, 7 s of CPU on the 1.42M entries of the IntelliJ monorepo for a move of 50
paths, under the repository lock. So where the index file has 16 MB or more (`SMALL_INDEX_FROM`) the merge runs on
an index of the paths the move changes (`crates/git-ops/src/worktree_update.rs`, `SmallIndex`): cut, merge, put
back.

1. **The trees.** The changed paths with both sides (`diff-tree -r -z --no-renames <old> <new>`) go into one temporary
   index, the old entries under `o/` and the new ones under `n/` (`update-index -z --index-info`), and one `write-tree
   --missing-ok` gives the trees of the changed paths alone, `<tree>:o` and `<tree>:n`; the empty tree for a side
   without a path. Its objects go into a temporary object directory (`GIT_OBJECT_DIRECTORY`), which the merge reads as
   an alternate: no object lands in the repository, so a move leaves nothing for `gc --auto`.
2. **The index lock.** brd takes `index.lock` of the worktree itself (`IndexLock::hold`, "Index lock") and holds it to
   the end of step 6: a `git commit` of the user between the files and the index would commit the old entries over
   the new files, a revert of the move. A lock of another process is waited for here, while nothing has moved.
3. **The cut.** One `ls-files -s -v -z` of the user's index, read as it streams by, each entry looked at once: the
   entries on a changed path, on a directory above one (a file where the move needs a directory), below one (a file in
   a directory the move turns into a file), and the `.gitattributes` of the directories above the changed paths (git
   reads the attributes of a file it checks out from the index first, so a local edit of a `.gitattributes` does not
   change how a file is written). They go into the small index (`update-index -z --index-info`; `read-tree --empty`
   when the user's index has none of them: an index without a file is unborn, and a two-way merge into an unborn index
   takes every path of the new tree), and `update-index -q --refresh` gives it the stat data of their files, hashing
   only these.
4. **The move** of the branch by compare-and-swap, with the mark of pending files, as before.
5. **The merge.** `read-tree -m -u --no-recurse-submodules <tree>:o <tree>:n` on the small index: the same command and
   the same code of git as on the whole index, so the check of every path before any file is written, the filters and
   the smudge of Git LFS, the line ends, the symlinks, the modes and the directories are git's. A refusal wrote
   nothing, and the branch moves back (`FilesRefused`).
6. **The put back.** The entries of the small index now (`ls-files -s -z`) against the cut: those the merge changed,
   added or removed go into a copy of the user's index in its git dir (`branch-deck-index-*/index`, by `update-index
   -z --index-info`, which only this file runs), `update-index -q --refresh` gives the copy its stat data (an entry
   `--index-info` writes has none, and every `git status` would hash its file), and the copy takes the place of the
   index by a rename, as git commits its own lock file. The refresh hashes a file by the attributes of the working
   tree, the merge wrote it by those of its index: where a `.gitattributes` of the merged small index is not its file
   (by its lines, so a CRLF checkout of it is the same; compared in process by `commit_utils::blob_id`), a file the
   merge wrote may not be its entry by the attributes of the working tree (`n.crlf -text` edited over
   `*.crlf text eol=crlf`), and the refresh would leave it without stat data, where `read-tree -u` on the whole index
   records the stat data of every file it writes. Then `write-tree --missing-ok` of the small index into the temporary
   object directory and `--attr-source=<tree> add --refresh --pathspec-from-file=-` of the copy refresh the entries
   the merge wrote once more, on those paths alone, by the attributes of the merge. Only then: `add --refresh` matches
   its paths against every entry (0.9 s for 50 paths, 2.8 s for 435 in an index of 1.4M entries). Then the lock is released and the mark deleted. The cache tree
   of the index stays valid but for the directories of the changed paths, which the next `write-tree` or commit
   repairs; the extensions of fsmonitor and of the untracked cache stay.

**The exact dry run** of a move (`dry_run_worktree_update`: the check of an update, an undo, an unapply, and of a pick
where its paths find a local change) merges the same small index with `read-tree -m -u -n`: steps 1, 3 and 5 without
the lock and the put back, in the place of a copy of the whole index, its refresh and the same 7 s.

**The whole index** merges as before (`update-index -q --refresh` of the user's index before the branch moves, then
`read-tree -m -u <old> <new>` on it, a lock of another process waited for at each; the dry run on a refreshed copy)
where the small one costs more than it saves or does not model the index or the move: an index file below 16 MB (the
small index is ten processes where the whole one is two, and `read-tree -m` costs about 50 ms per megabyte of index: in
a repository of 4 300 files a move of 170 paths took 0.5–0.7 s by the small index and 0.2–0.3 s on the whole one; a
move interrupted by a kill is finished by the small index whatever the size), a sparse checkout (its patterns file
exists), an entry with the skip-worktree bit or an
unmerged entry anywhere, an assume-unchanged entry on a path of the move (the put back would drop the bit), a
submodule among the changed paths, or a small index that could not be built (logged). An unmerged entry refuses the
whole index, as before.

**What can fail.** The index lock of another process stays past its wait: `locked`, before the branch moved. The put
back fails after the files were written: the merge the other way on the small index takes the files back, the branch
moves back, nothing changed; where that fails too (`IndexLeftBehind`), the branch stays with its files and the mark
of the move. A killed move leaves the mark, the lock (which no process owns: the next wait removes it after two looks
2 s apart) and maybe a copy of the index (the next put back removes it). `finish_pending_update` finishes it:
`files_follow` first builds the small index of an interrupted move (`WorktreeUpdate::prepare_interrupted`), in which
a changed path whose file has the new content already (an index of the new entries, refreshed, calls it unmodified),
or a deleted file that is gone or whose place a directory of the new tree took, and whose entry in the user's index is
the old one, goes in with its new entry and out of the two trees, so the merge writes only the files the kill left and
the put back brings the index after them. A written path does not merge again: where a file took the place of a
directory, git with `core.ignoreCase=false` (Linux) takes that file for an untracked one in the way of the deleted
paths under it ("would be removed by merge"), though the small index holds it. Only where that does not apply or git
refuses it, with nothing written, the exact dry run on the whole index decides as before, and a local change moves the
branch back (`FilesBlocked`).

**Numbers** (2026-11-23, a lease of the IntelliJ monorepo: 1 423 898 index entries, fsmonitor on, load average 20–30,
`the_files_of_a_move_of_a_rig` of `worktree_update_test.rs`, release build), the files and the index of one move:

| Move | Small index | Whole index |
| --- | --- | --- |
| 53 paths | 1.5–2.1 s of wall (3.1 s once), 1.6–2.0 s of CPU | 6.9–7.2 s of wall (11.0 s once), 6.7–7.8 s of CPU |
| 435 paths | 2.6–3.0 s of wall, 2.2–2.4 s of CPU | 7.4–7.6 s of wall, 6.6–7.1 s of CPU |

The exact dry run of the same moves took 1.2 s and 1.8 s by the small index, 8.5–13.5 s on a copy of the whole one.
Of the small index, the two writes of the copy of the user's index (the entries, then the stat data) take 0.9 s, the
cut 0.4 s, and each of its ten processes at least 50 ms to start in that repository; after it `git status` is clean,
asks fsmonitor and hashes no file. Not measured: the smudge of Git LFS on a real repository (the monorepo has none; a
filter runs in the fixtures).

`crates/git-ops/src/worktree_update_test.rs` runs every fixture on the whole index and by the small one, in two
repositories with the same history and the same local state, and compares the answer of git to the dry run and to the
move, the entries of the index with their flags, every file with its bytes or link target, and the status (which
names a mode that is not the entry's, and an entry without stat data). The status is taken with the index file newer
than every file: git hashes an entry whose file was written in the second of the index file again (racily clean), so
a file that is not its entry only by the attributes of the working tree would show as modified or not by the second
the move ran in, not by the stat data it recorded.

### Index lock

A write of the user's index takes `<git dir>/index.lock`, and git does not wait for it: `core.filesRefLockTimeout` is
only for refs. Two kinds of lock refused brd's moves on the IntelliJ monorepo (2026-10-24, ten sessions picking into
one `master`), and each rollback made the agent loop again:

- **Live**: an IDE's `git status` holds the lock for the whole of its scan (an opportunistic refresh; 11–20 s with
  `--untracked-files=all --ignored=matching` on 1.4M files) and starts again at every ref change, so at the move of a
  pick too.
- **Ownerless**: a 0-byte lock that no process has open, left by a git killed with SIGKILL (git removes its lock on
  exit, SIGTERM and SIGINT). Every later status skips it, and every write fails on it until someone removes it.

`git_ops::index_lock` handles both, for the moves the files follow (the pick and its follow, Update Project, the
unapply, the reapply, their undo, the finish of a resolve session) and for `IndexUpdate::apply` of an amend:

1. **Before the repository lock**, a core whose move changes files waits while a lock is there, so no other writer
   waits for the repository lock while this one waits for git's: the unapply, the reapply and the undo of a move
   (`Prepared::moves_files` in `lock_prepared`), Update Project of the app and `brd update` (`UpdatePlan::moves_files`),
   all through `history_rewrite::repository_lock::lock_for_files` (`update_branch::wait_for_index`, the path of the lock
   from the directories of the executor, no process), and a pick (`PickPlan::wait_for_index_locks`, both worktrees).
   Under the repository lock it looks once (`update_branch::index_held`, `PickPlan::index_held`, a stat of the file):
   a lock that appeared meanwhile releases the repository lock, waits outside it, and the lock and the witness run
   once more (`INDEX_TURNS`, 3, for the cores; a pick checks again in its loop, and a check of it under the lock looks too). Then, before the CAS move, a move whose
   git dir is known (`move_branch_and_files_carrying`: `current_worktree` reads it anyway; a pick's check reads both
   worktrees' dirs) waits while a lock is there, which after the look is a fallback for a lock that came in the
   microseconds since, and the refresh of the stat data runs (`prepare_worktree_update`). A move whose files follow by
   the index of the paths it changes ("The files of a move") takes the lock itself there instead
   (`IndexLock::hold`: the file created as git creates it, so a lock of another process fails the create and is
   waited for the same way; kept open, so the wait of another process names this one as its owner and never removes
   it) and holds it until the index followed the files: no git of the user writes the index between them, and no step
   of the move after the branch moved can meet a lock of another process. `brd update --continue`, which
   holds the lock for its whole round, waits under it (its exception in "Lock spans").
   `a_move_whose_files_follow_waits_for_the_index_lock_before_the_repository_lock`
   (`crates/history-rewrite/src/repository_lock_test.rs`).
2. **A step that a lock blocked runs again** once the lock is gone (`IndexLock::retry`): the step failed, and the lock
   exists now and appeared before the step started (100 ms of slack: Linux stamps a file with a coarse clock). A step
   that refused for its own reasons held the lock itself and released it, so a lock that exists now is younger and the
   step's error stands. A blocked step wrote nothing: git takes the lock before it writes (`update-index --refresh` without stat data to write needs no lock and passes,
   which is why step 1 looks at the file itself).
3. **An ownerless lock is removed.** Every 2 s of a wait, brd asks who owns it: a process that has it open (the file
   descriptors of each process, through libproc in brd's own process on macOS, `/proc/*/fd` on Linux; no spawned `lsof`,
   which took longer than its limit of 10 s on a loaded machine and so named nobody), or a git in the worktree that
   started before the lock appeared (a `git commit` closes its lock while a hook runs). Two answers "nobody", 2 s
   apart, for the same file (device, inode, mtime) remove it; its identity is read again right before the unlink, so the
   race left is microseconds after a lock that stood ownerless for 2 s. A lock brd can't judge (a sandbox that hides the
   processes, Windows) stays.
4. **After 30 s** (`INDEX_LOCK_WAIT`, per write) the answer is `IndexLocked` with the file, its age and the processes
   that may own it: `locked` (retryable) with `processes` in bd. A move by the index of the changed paths gives up
   before its branch moved; one on the whole index that gives up after the branch moved moves it
   back first, so nothing was changed; a follow that gives up is `followed: blocked`, the target picked. A rewrite has
   rewritten the branch already: its error stays the non-retryable one with the `git reset -q` advice, naming the lock.
5. No refresh follows `read-tree -m -u`: it records the stat data of every file it writes (git 2.56: `diff-files`
   right after it is empty, also within the second of the index write; `touched_only_file_passes_thanks_to_the_refresh`,
   `a_pick_lands_the_commits_of_a_worktree_and_the_worktree_follows`). By the index of the changed paths that stat
   data is the small index's, so the copy of the user's index is refreshed before it takes its place
   (`the_entries_the_small_index_puts_back_have_the_stat_data_of_their_files`).

The happy path costs no process: the lock file is looked at only when a step failed or the git dir is known.

### The maintenance lock

`git maintenance run` holds `objects/maintenance.lock` of the shared object store while it runs, open, also once it
detached. A run that finds the lock does nothing and exits with 0 (`lock file exists, skipping maintenance`, a warning
that `--auto` leaves out), so the lock of a killed run turns the maintenance off for good. In idea-1 a lock of 0 bytes
stood from 2026-10-31 to 2026-12-25: 2820 packs, of which the multi-pack-index knew 8, and 1.9M loose objects. A
`rev-list --cherry-mark` of a branch took 5–9 s instead of 1.2 s and a `diff-tree -U0` of 100 commits 5 s instead of
0.8 s, a sync up to 85 s, and each give-back said that it started the maintenance. The run after the removal took
39 minutes and left 4 packs.

`git_ops::deferred_maintenance` starts the maintenance of `branchdeck.leaseMaintenance` (a return, a give-back, an
ingest) and looks at the lock before, one `stat` when there is none:

- **Younger than 24 h**: a run goes on, so no other is started and none is told as started.
- **Older, owned by no process**: removed, and the maintenance starts. No process has it open, and no `git maintenance`
  or `git gc` runs in any repository: a process tells its directory, not its repository, and a wait for the next
  return costs nothing. The file is read again right before the unlink, as for the index lock.
- **Older, else**: it stays and no maintenance starts; the return names it (`maintenance_lock`), the supervisor of a run
  logs it. Where the processes can't be told (Windows, a sandbox) the user removes it.

It is the one lock of git besides the index lock that Branch Deck removes. At worst, two repacks run beside each other.

### Operations

#### Rewrite history

Every rewrite of the checked out branch reads the first-parent history of HEAD it rewrites once, newest first, with one
`git log --first-parent --format=%m%H%x1f%T%x1f%P[%x1f%N]%x1e` (`crates/git-ops/src/history.rs`): each commit's id,
tree and parents, and its mapping note where the rewrite carries them. It gives the positions of the commits the plan
names, the first parent of each (`parent(pos)`) and its tree, and the merges of the guard (invariant 4). It is never
the whole history, which has 10⁵–10⁶ commits in a monorepo. There are two bounds:

- **Down to the oldest target** (`History::read_to`): amend, drop, unapply, squash and squash fixups, whose requests
  name no baseline. The log is streamed and stopped (the process killed) at the first commit after the last target
  it saw, the parent of the oldest one, which the plan needs too. A commit that is not on the first-parent line of HEAD
  makes the walk read everything; the rewrite is then refused with "Commit … is not on the current branch, sync and
  try again".
- **Ahead of the baseline** (`History::read_ahead_of`): reword, add issue reference and the move of a hunk, which must
  not rewrite a commit of the baseline. `log --first-parent --boundary HEAD ^<baseline>` (in a lease also `^` each
  published ref of its `AheadOf`; no exclusion on the local
  baseline branch itself, as the commit list does) also prints the boundary, the first parent of the oldest commit,
  and the second parent of every merge among them; the one that is the oldest commit's first parent is kept. A root
  commit among the commits ahead stops the log and refuses the rewrite (`UnrelatedHistory`, `unrelated_history`): the
  first-parent line does not build on the baseline, as in "Virtual branch sync". The log is newest first, so the root
  comes last: the refusal saves the rewrite, not the read.

#### Rewrite in the engine

A rewrite of the app's session (a move, an ungroup, a rename, a restack, an unstack, a park, an unpark, an unapply, a
reapply, a squash, a squash of fixups, a reword, an amend, an added issue reference, a conflict fix, the delete of an
archived or an unapplied branch, Pick Remote Commits) and its undo are the intent `Rewrite` of the engine
(`operations::rewrite`, `RewriteIntent` of `domain_types::rewrite`), run by the cores below as they are:

1. **The intent** names its commits and branches on the table the window showed, with that table's witness
   (`TableWitness`: HEAD and the tips of `refs/branch-deck/{issue-groups, stack-parents, parked}` of its grouping,
   `TableHeader::witness`, which the sync fills from `RepoFacts.head` and the store commits it read; a patch of the facts
   of the remote never changes it). An undo names no table: its token (`Outcome::undo`, `UndoToken { kind, token }`) is
   the one its core printed, the same `brd undo` takes, and moves each ref back with compare-and-swap; a park's undo is
   the `parked:` token of the store commit it was written on (`ParkOutcome::previous_commit`).
2. **Admission**: every rewrite holds `Resource::Head` (a delete holds only the ref it deletes, and a reapply that ref
   too, so a push or a delete of the unapplied branch waits for it): a second click of the same rewrite joins the first, any other rewrite of the process waits behind it in the queue (an undo too, never
   refused), a push and a start run beside it. Between processes the repository lock orders them.
3. **What it names, now**: on a table seeded from the frame of an earlier run (`TableState::cached`, [Warm
   start](#warm-start)) what the window named is of no HEAD this process read: the rewrite, admitted and holding what
   it needs, first waits for the first sync of the session to commit, its step `WaitingForSync` (`SyncReason::Open`
   joins the sync the session started as it opened, so one run serves both); `cancel_operation` ends that wait with
   `canceled` (the sync goes on), a failed sync answers its error (the table is still the frame), nothing written
   either way. Then it resolves as on any table, the keys of what it named read off the frame, which kept the
   author's email and the subject of each commit (`warm_start::CommitIdentity`): a commit the frame named is found on
   a HEAD another process moved while the app was closed. Once admitted, one `for-each-ref` of the checked out branch
   and the three stores reads the witness of now. HEAD as the intent saw it: its ids hold. Else a rewrite of this process moved HEAD since
   (`TableState::rewrites`, the last 16, each with the new ids its core reported, `RewriteResult::rewritten`; one that
   only added commits keeps the others; an added issue reference reports every commit it recreated and the new HEAD,
   `AddIssueReferenceResult::new_commit_ids` and `new_head`, since its key changes the subject a key would find them
   by): each id goes through them, along the newest chain of them from the HEAD of the request to HEAD now (back from
   HEAD by the newest rewrite into each head), so a rewrite that an undo took back, HEAD where it was again, is no
   step of it. Else, and for an id one of them may have changed without naming it (a squash, an
   unapply), the session's table is brought to HEAD (the sync in flight, `SyncReason::Open`, at most three times) and
   the id is the commit of the same author, author time and subject without the prefix (`CommitKey`, read off the
   table when the request came; a key two commits share finds neither); an ungroup takes the commits of its branch
   there. An unapply names the commits of its branch the window showed, and its core checks that the virtual branch is
   their copies: it waits for the sync that builds them at HEAD whichever way its ids go, and its branch there must be
   those commits. A branch goes by its name. A commit none of them finds, or an unapply's branch with other commits, is
   `plan_changed`, nothing written. A restack or an unstack that fixes what a start needs (the fix of row 1′,
   `RewriteIntent::fixes`) is admitted holding nothing and first waits for the fresh landing needs of the session (the
   needs of tips a sync moved are computed meanwhile, which the steps keep from the tips before; a stop ends the wait,
   `canceled`), then holds HEAD behind the rewrites before it, waits for the sync that runs (`SyncWait::Running`: the
   one a fix before it asked) and runs only while the needs, read once more, still ask for its fix
   (`derive::landing_refusal_stands`, by the fix, whatever line asks for it), else is `plan_changed`, nothing written:
   a second press, or one on the needs before, rewrites nothing.
4. **The core** runs on the blocking pool with that HEAD expected (`RewriteOptions::expect_head`, `RegroupOptions`,
   `MoveCommitsParams`) and the lock waited for as long as its holder lives (`LockWait::WhileHeld`; the undo of a pick
   and of an update waits `DEFAULT_LOCK_TIMEOUT`, as `brd undo` does): the step of the operation is
   `WaitingForLock` with the holder its record names, then `Rewriting`; `cancel_operation` ends the wait (`canceled`,
   no ref moved, the objects it computed deleted with their temporary refs). The core takes the lock itself, after it
   computed on the snapshot it read: under it only its witness and its write ([Regroup, rename,
   restack](#regroup-rename-restack), "Repository lock"). Another process that moved HEAD before the lock or while the
   rewrite waited for it (`brd update`, `brd pick`, a `brd` rewrite, a commit) makes the core refuse the HEAD it expected
   (`head_moved`, nothing written); the engine then resolves the rewrite again on HEAD as it is now (step 3) and runs
   its core once more, on what the other process left, at most three runs (`resolve_and_run`): a branch by its name,
   its commits by their keys once the sync shows that HEAD, `plan_changed` when they are gone. Only a refusal of a
   moved ref runs it again (`head_moved`, `groups_moved`, `stacks_moved`, `parked_moved`: `ErrorCode::moved_ref`,
   nothing written); a core that failed on the HEAD it expected, or after it moved HEAD itself (an amend whose index
   could not follow, its `git reset -q` advice kept), answers its own failure. A Stop Waiting that came once the wait
   had taken the lock runs no core after it and does not resolve the rewrite again, whose syncs would come first
   (`canceled`): the next wait would take the free lock without a look at it.
5. **The end**: the session records the link of HEAD the rewrite moved (`TableState::record_rewrite`) and the Undo it
   offers now (`TableState::offer_undo`, the `undo` part of the view): of this rewrite when its outcome has an undo, on
   the head it left, in the place of the one before; none after an undo. The offer goes once HEAD is seen elsewhere: a
   rewrite of this process that leaves it elsewhere, or the grouping of a run of a sync numbered after the offer that
   read another HEAD (a commit, an update, a rewrite of `brd`); a run that started before it read HEAD before the
   rewrite moved it. The toast and the Activity entry of the rewrite offer their Undo while it is theirs, since its
   token could only fail as `undo_stale` after that. Then the operation asks the sync that shows what it changed
   (`SyncReason::AfterRewrite`, the effect `Sync`; none when the core changed nothing) and ends: it does not wait for
   that sync, a rewrite queued behind it runs beside it, and the sync of the one after joins its chain as one
   follow-up. An operation that plans on the table (a start, a push, a pull request intent, a restart) waits for that
   sync, the sync of the writes of the session (`Sessions::after_writes`: the run that serves the last `AfterRewrite`
   not yet ended, also one a focus check or a run before it delays), as it rebuilds the branches the operation pushes. Its request answers once that sync ended, with the version of its last patch (`Outcome::version_after`),
   so the toast of the window that asked shows beside what it changed; without that sync, or after one that failed, the
   version of the patch of the offer, so the toast shows with its Undo; a request that joined it answers as it ended.
   A delete asks no sync: the table drops the branch at once (`version_after`). Its outcome has what the core answered (`OperationResult::Rewrite`, `RewriteResult` by
   kind), its undo and its git processes: those of its core (with the witness the core reads under the lock) and the
   one `for-each-ref` of the operation's witness (`a_rewrite_costs_its_core_and_one_read_of_its_witness` in
   `crates/operations/src/process_budget_test.rs`); the undo reads no witness of the operation.

Update Project, the Fetch of a merge toast and Dismiss Landed are operations of the engine too
(`operations::update`, "Update project" below): the fetch the intent `FetchBaseline`, holding the tracking ref of the
baseline; the update the intent `UpdateProject { fetch }`, holding nothing while its fetch (that `FetchBaseline`) runs,
then HEAD (`RunningGuard::hold`, `Resource::Head`), its wait for the lock its step `WaitingForLock`; its outcome the
effects `Fetch`, `Update` and `Sync` with what the core answered (`OperationResult::Update`) and the undo of an
applied update (`UndoKind::Update`, the token `brd undo` takes, which `Rewrite(Undo)` runs with the core's short lock).

#### Reword, move, add issue reference

Only messages change, so every tree stays the same and the index and the working tree are already correct. The app's
edit of a message and `brd reword` are a regroup (below); this is how it writes, as add issue reference does.

1. Read the commits ahead of the baseline and their mapping notes (see "Rewrite history"). Every reworded commit must
   be among them; the oldest one starts the range.
2. Read the commits of the range as raw objects with one `cat-file --batch`.
3. Write the new commits in one `fast-import --date-format=raw --signed-commits=strip` stream:
   - each commit copies its `author` and `committer` lines and its `encoding`;
   - an unchanged message keeps its bytes; a new one ends with a newline, like `commit-tree -m`;
   - the tree is set with `M 040000 <tree> ""`;
   - commits are chained by marks on a temporary ref `refs/branch-deck/tmp/<pid>-<time>-<n>`;
   - `get-mark` prints the new ids.
4. Run one transaction that moves the branch with CAS and deletes the temporary ref.

Steps 1 to 3 are `prepare_reword` (a `PreparedReword` on temporary refs, no ref moved), step 4 its `apply`: a regroup
and add issue reference run the first before the repository lock and the second under it, after the witness of HEAD
(`an_amend_and_an_issue_reference_lock_only_the_witness_and_the_write`); `reword_commits_batch_at` runs both, for a
caller that needs no lock. The mapping notes of the new commits go into the notes ref with the `fast-import` of step 3:
a rewrite that the lock refuses after it leaves notes of commits no branch has, which nothing looks up; another HEAD
than the expected one is refused before step 3. `fast-import` objects become readable only when its stream ends, so it
suits batches whose commits are all known up front. Code: `crates/git-ops/src/reword_commits.rs`,
`crates/git-ops/src/commit_writer.rs`.

#### Regroup, rename, restack

A move, a regroup plan of the agent CLI (`{branches: {path: [ids]}, unassign: [ids]}`), a branch rename, a restack,
`brd reword` and the app's edit of a message all change the messages of commits, so they are one reword. `regroup_commits_core` decides the messages before it
writes anything:

1. Refuse while an operation is in progress or HEAD is detached, and read HEAD, the issue groups,
   the stack parents and the parked branches (one `cat-file --batch`) and the commits ahead of the baseline (one
   `log`): the `Snapshot` (`crates/history-rewrite/src/snapshot.rs`, which the check reads too; the reads that need
   less take its parts, `CommitsAhead` and `read_grouping_inputs`). An `expect_head` that isn't HEAD is
   `head_moved`. No lock yet: steps 1 to 5 run before it, on the oids the snapshot read (below, "Repository lock").
2. Resolve the ids of the plan (abbreviations allowed); unknown ids, ids that aren't ahead of the baseline,
   duplicates and ids both in a branch and in `unassign` are refused.
3. Move every fixup of a moved target along (`plan_autosquash`); a plan that separates a fixup from its target is
   refused. So is a rewrite after which a fixup folds into another target or none, a `fixup!`, `squash!` or `amend!`
   marker is added or removed, a target that a fixup names by its id (`fixup! <hash>`) gets a new id, or a target
   whose `amend!` waits gets a new text (`fixup_targets.rs`): each would fold the fixup elsewhere, or replace the new
   message at the next fold. The autosquash plan of the new messages decides, on the old ids, so the ids are checked
   apart. The refusal is `RegroupError::FixupsStranded` with its `FixupRefusal`, a reason that names no action: `brd`
   adds "fold them first with brd fold", the app "squash the fixups into their target first".
   A commit without a prefix that goes to the branch of its own issue key keeps its message: it is grouped there
   already. A commit with a prefix keeps its message only when the plan path is exactly that prefix. With stacked
   branches on, a path `auth/login` writes the stack parent `login<TAB>auth` and gives a commit that needs a prefix the
   bare `(login)`; a commit outside the plan whose prefix declares another parent for a child the plan stacks or
   unstacks loses the levels above the child (the levels above it become stack parents).
4. Group every subject ahead of the baseline with the new prefixes, the issue groups and the stack parents after the
   plan in memory
   (`CommitGrouper::new_with`) and compare the stack forest with the current one: a problem the plan introduces (a
   cycle, conflicting parents, a self parent, a leaf collision) refuses the plan, named by its reason without a fix
   (the plan changed nothing yet); a problem that already existed is reported, and its fixes run.
5. Write the reworded commits and the store commits in one `fast-import` on temporary refs (`prepare_reword` of
   `git_ops::reword_commits`, on the baseline of the snapshot): the history must still start at the HEAD of step 1.
6. Take the repository lock, read the witness (HEAD, its branch and the three store commits of step 1, one
   `for-each-ref`) and move the branch and the changed stores in one ref transaction with CAS on each (below); a
   witness that missed runs steps 1 to 5 once more without the lock, the second time under it (`lock_prepared`).

A move of the app (the rewrite `Move`, `move_commits_to_branch_core`) computes its plan from the snapshot of step 1,
again from the one read under the lock when the witness missed (`regroup_planned` and `plan_move` in `move_plan.rs`): a whole issue (every commit of its key without a prefix) goes into
`issue_groups`, also into a stacked target, a part of one and a commit without a key into `branches` (a path `P/X`
also writes the stack parent of `X`, with an empty list when the issue groups move every commit), and a prefixed commit
that its key puts into the target anyway into `unassign`. So combining issues rewrites nothing, and a mixed move is one
reword and one ref transaction. A dry run of it, without the lock, is the preview of the "Move to…" form
(`preview_move`, `preview_move_core`).

The app's move, rename, restack, unstack, stack-together, park, unpark and their undo run in the engine only (the page's
`runRewriteIntent`), on these cores with the HEAD of their witness expected ([Rewrite in the
engine](#rewrite-in-the-engine)): `rename_branch_core` and `restack_core` with `RegroupOptions::expect_head`, and
`move_result` of their outcome. `brd group`, `brd rename`, `brd restack`, `brd unstack`, `brd stack-together` and `brd reword` run the same cores
after their record went into the operations registry of the repository ("Operations registry",
`bd_core::operation_record::recorded`: `RewriteIntent::Group` of the plan, `Rename`, `Restack`, `Unstack`, `StackTogether`, `Reword`,
on the HEAD of `--expect-head`), before the lock; the record leaves before the `--sync`, which runs after the release.
A rewrite of the app and one of `brd` meanwhile make each other neither busy nor joined: the second finds its witness
moved once it takes the lock after the first and computes once more under it, on what the first left when HEAD is
still the one it expects (a second unstack of beta: `invalid_plan`, "beta is not stacked"; `brd` without
`--expect-head` expects none); a HEAD the first moved makes the core of an app's rewrite `head_moved`, nothing
written, and the engine resolves it again on that HEAD and runs it on what the first left (step 4 of [Rewrite in the
engine](#rewrite-in-the-engine)); a `brd` rewrite with `--expect-head` answers `head_moved`.

`brd reword` (`crates/history-rewrite/src/reword.rs`) gives the regroup whole new messages by id (`Change::messages`,
a `--subject` keeps the body it reads from the snapshot), cleaned up as `git commit` does, before the
plan's prefixes apply; a message equal to the old one after the cleanup changes nothing. A new `(prefix)` regroups the
commit as a plan would, with step 4's check, and the fixups of a target whose prefix changes follow it. The mapping
note of a commit whose text (not only its prefix) changed is not carried: its copy must be rebuilt with the message.

In a lease of the pool, `brd reword`, `brd fold`, `brd squash` and `brd drop` pass the home branch of the lease
(`RegroupOptions::lease_home`, or a `lease_home` parameter of `squash_fixup_commits_on`, `select_squash` and
`drop_commits_on`; `lease_home_ref` of `bd-lease`, which reads the lease file and runs no git). The commits ahead of
that ref and of the published refs come from one `log`, with no baseline to look for (`CommitsAhead::read_for`, which
`Snapshot::read_for` and `FoldRange::read_for` read), also in a lease on a branch (`-b`): a commit a pick landed is not
ahead, nor one a remote published, a fixup of either an orphan. The published refs (`baseline::published_refs`:
`remote`, the `for-each-ref` of the upstream, the one of the candidates) are the upstream of the home branch and
`master` and `main` of every remote `git remote` names: a home branch behind its upstream lacks the commits the lease
got from `origin/main`, and they are no commits of the lease to fold or reword (#328); a home branch ahead of its
upstream has it, so the range is what the home lacks, as without one. Only refs that exist are published: the last
`for-each-ref` lists every candidate by its exact name and the answer is what it listed, so an upstream that was pruned
or not fetched yet (a clone of an empty repository) publishes nothing, and no `log` meets a missing ref. The history a
reword replays reads the same refs (`Snapshot::ahead_of`, `History::read_ahead_of` with an `AheadOf`). The other
remote-tracking branches are not published: the copies a push of the virtual branches leaves there keep author and
committer, may be the very commits of the lease, and are rewritten and pushed again by design. A detached HEAD is the branch `HEAD` (`revs::DETACHED`) of the snapshot, the witness and the `RewriteTarget`:
only a caller with a home branch passes `detached` (`History::check_rewrite_of`, `prepare_squash`, `prepare_plan`,
`check_drop`), so the move is `option no-deref` of `HEAD` with compare-and-swap (`RewriteTarget::add_move` of
`PreparedRewrite::apply`; the guarded move of a drop, `HeadRef::Detached`), and HEAD stays detached. The undo of a
rewrite (`check_restore`) and of a drop (`check_drop_undo`, which reads the reflog of `HEAD`) move a detached HEAD back
the same way. The app's cores pass no home branch: a detached HEAD stays `DetachedHead` there and outside a lease.
`--sync` of `brd reword` and `brd squash` on a detached lease is `detached_head` before the rewrite: a sync needs a
branch.

The app's edit of a message (the rewrite `Reword` of the engine, `reword_request_core` in `reword.rs`) is the same
reword: whole messages by full id, the `RegroupOptions` of every rewrite of the app (the HEAD of its witness expected,
the lock waited for while its holder lives), and the answer carries the new ids, `previousHead`, `newHead` and the undo
token. Its refusals are
told for the app: an id that is no longer ahead of the baseline is "Commit <id> is no longer on the current branch,
sync and try again" (the list was read before a terminal reworded or dropped it).

A rename replaces the old level in every prefix path (children included), renames the issue groups of the old name,
names an issue branch in the issue groups, and renames the old name in the stack parents (as a child, and as the parent
of a child with commits on this HEAD), without a rewrite. Stack On, Unstack, Take Out of Stack and Stack Together share
`restack_core`: it validates one set of stack-parent changes and writes them through `with_stack_parents`; Stack
Together orders the selected branches by their oldest commit and leaves existing ancestor edges alone. A restack
rewrites only the commits whose prefix declares another parent, and an unstack removes the parent levels. Take Out of
Stack is one such set too (`take_out_edges`): the branches whose declared parent is the branch (`StackForest::children_of`)
get a line onto its parent and the branch is unstacked, or, of a root, its children are unstacked; a branch no branch
is stacked on is refused, Unstack being its rewrite. The undo token is
`H1..H2` for a rewrite:
`restore_branch_head` moves the branch back with CAS, which is valid because a message rewrite keeps HEAD's tree. The
app undoes a move, a rename, a restack and a reword with that token too (the rewrite `undo` of the engine), never by rewording the
messages back.

**Issue groups.** The map of issue key to branch name lives in `refs/branch-deck/issue-groups`
([Issue Groups](../../openspec/specs/branch/issue-groups/spec.md)), outside `refs/heads`, so the default refspecs neither push nor fetch it.
- A write makes a commit with the one file `issue-groups` on the previous map commit (`StoreCommit::file` and
  `StoreUpdate` in `commit_writer.rs`). With a rewrite, it is one more commit of the reword's `fast-import` stream
  (`reword_commits_batch_at`), so a mixed plan costs one `git var` and one `fast-import`. Without a rewrite,
  `write_store_updates` writes it alone. `fast-import` objects are readable only after the stream ends, which suits
  this write.
- Its `update-ref` line is `update <ref> <new> <old>`, or `create` for the first write. It goes into the transaction
  that moves HEAD and deletes the temporary ref, so both refs move or neither does. A plan that changes only the map,
  and a reword whose messages are equal once cleaned up, add `verify refs/heads/<branch> <head>` instead of a HEAD
  move.
- On a failed transaction the temporary ref is deleted, and a read of HEAD and of the map ref names the one that moved:
  `head_moved` or `groups_moved`.
- The undo token is `groups:G1..G2` for a change of the map only and `H1..H2+groups:G1..G2` for both. The ids are
  full; a `G1` of zeros is a map that did not exist, which the undo deletes. One `for-each-ref` reads the map ref and
  the parent of its commit: `G2` must be the map now (else `groups_moved`), and its parent must be `G1` (else the
  token names no write of the map). `undo_regroup_core` moves both refs back in one transaction
  (`restore_branch_head_with`), with CAS on each; a ref that moves meanwhile is `head_moved` or `groups_moved` too.
- Only a regroup writes the map; the sync, `brd status`, `brd check` and `brd suggest` read it. The ref is shared by
  every branch and worktree (`refs/branch-deck/*` is not per worktree), so a write changes only the keys the plan
  names: a key that groups no commit on this HEAD may group the commits of another branch, and only `ungroup_issues`
  removes it. The lines that the parser can't use are written back as they are, unless the write sets or ungroups
  their key. git keeps no reflog outside `refs/heads`, so the parent chain of the map commits is its history.

**Stack parents.** The map of branch to parent lives in `refs/branch-deck/stack-parents`
([Stack Parents](../../openspec/specs/branch/stack-parents/spec.md)), a ref of its own: a store commit replaces its whole tree
(`deleteall`), so a file next to `issue-groups` would be lost by every write of a version that does not know it.
- It is written, read and undone as the issue groups, by the same code: each map is a `LineStore` (`store_lines.rs`:
  its ref, its file, its commit message, the shape and the validation of a line; `ISSUE_GROUPS`, `STACK_PARENTS`).
  One file `stack-parents` of sorted `child<TAB>parent` lines, read in the same `cat-file --batch`, one more store commit of the same `fast-import` run, each
  store on a temporary ref of its own (`{temp}-store-<n>`, so no store commit replaces another tip before the
  transaction), one more line of the same ref transaction with CAS (`write_store_updates` without a rewrite).
- A failed transaction names the ref that moved in the order HEAD, issue groups, stack parents: `head_moved`,
  `groups_moved`, `stacks_moved`. The undo token joins `H1..H2`, `groups:G1..G2` and `stacks:S1..S2`, the parts of the
  refs that moved, with `+`, in this order; `S2` must be a write on `S1`.
- The one write outside a regroup: after the detection of the archived branches, a sync drops the lines of the
  children whose newest archived branch is integrated (`drop_integrated_stack_parents`), with CAS on the commit it
  read and only when a line goes, with a message of its own. It takes the repository lock only while it is free, never
  waiting (`drop_store_lines`): a regroup reads the stores before the lock, and a drop between that read and its lock
  moves its witness, so it reads the snapshot once more (without the lock, the second time under it) and writes on
  the drop
  (`a_drop_commit_between_the_snapshot_and_the_transaction_is_read_once_more`); park, unpark and the
  undo of the stores alone find it by their failed compare-and-swap and do the same; a held lock, also one of the same
  process (the sync of `brd push` under its lock), leaves the drop to the next sync
  (`a_sync_leaves_the_stack_parents_to_a_regroup_that_holds_the_lock`). A write that loses the race to another writer
  is skipped and tried at the next sync. A newer archive that is not integrated, such as a
  branch of another worktree that this sync archived, keeps the line. So that such a drop does not break the undo of
  a regroup whose toast is still open, an undo whose `S2` is followed only by drops (one `log`) writes the map of `S1`
  without the dropped children on top of them (`undo_over_drops`, for any `LineStore` with its drop message), in the
  undo's transaction.

**Parked branches.** The branches the user keeps local live in `refs/branch-deck/parked`
([Parked Branches](../../openspec/specs/branch/parked-branches/spec.md)), the third `LineStore` (`PARKED`, `parked.rs`): one file
`parked` of sorted `branch<TAB>note` lines, the note one line, possibly empty. It decides no group: a sync builds a
parked branch as any other, and only `brd push`, `brd safe-push` and the app's push surfaces leave it out, and a branch
built on it, which carries its commits.
- It is read in the same `cat-file --batch` as the other two maps (`GroupingInputs.parked`), so the three maps cost
  one process, and a sync's budget is unchanged. The sync sends the whole map in
  `BranchesGrouped` (`parked`), the lines of branches without commits here too.
- Park and unpark change no commit: `park_core` reads the grouping of the commits ahead (each branch must group one)
  and writes the store commit with one `fast-import` on a temporary ref, before the repository lock; under it one
  `update-ref --stdin` with CAS on the commit it read, the witness of the one store it writes (`write_prepared`); a
  ref that moved is read and written once more under the lock, and only a second move is `parked_moved`. `unpark_core` reads only the store
  (one `cat-file --batch`) and drops a line also of a branch without commits here. Both take several branches (the
  app's drag of a selection, the undo of one) and write all their lines in one store commit, or none when one of them
  is refused; the processes are the same for one branch or many. In `brd` neither has an undo token: the other one is
  the undo. The app's rewrites `park` and `unpark` answer the `parked:P1..P2` token of the store commit they wrote on
  (`ParkOutcome::previous_commit`), whose undo moves the store back with CAS, so an undo after a newer write of the
  store is stale instead of losing that write.
- A rename carries the line: the parked `old` becomes the parked `new` with its note, in the transaction of the rename
  (a third store of `regroup_with`; a parked `new`, a merge, keeps its own note). The undo token gets the part
  `parked:P1..P2` after `stacks:`; a failed transaction names the ref that moved in the order HEAD, issue groups,
  stack parents, parked branches (`parked_moved`). A merge into another branch by a move keeps the line of the
  branch moved from: it may park the branch of another worktree.
- A sync drops the line of a parked branch without commits here whose newest archived branch is integrated, as the
  stack parents (`drop_integrated_parked`, its own drop message, best effort, only while the lock is free), and an undo of a rename passes
  over those drops. Every other idle line stays (`idle_parked` of `brd status`): an issue key that groups again is
  parked again.

**Declared needs.** The order of landing the user declares lives in `refs/branch-deck/needs`
([Declared Needs](../../openspec/specs/branch/declared-needs/spec.md)), the fourth `LineStore` (`NEEDS`, `needs.rs`): one file
`needs` of sorted `branch<TAB>needed needed…` lines, each needed name a branch of this repository or
`<companion>:<branch>` (`NeedKey`). It decides no group and moves no commit: the session derives a refusal of the start
of the branch from it (`domain_policy::declared_needs`), the next step and every start of the app and of `brd` read it.
- It is read in the same `cat-file --batch` as the other three maps (`GroupingInputs.needs`), so the four maps still
  cost one process; the ref is an input of the sync (`read_sync_inputs`), so a `brd need` syncs the window on its next
  focus. The table of the sync carries the lines (`BranchTable::needs`, `CachedBuild::needs` of the frame).
- `need_core` and `unneed_core` write as `park_core`: the store commit before the repository lock, one `update-ref`
  under it with CAS on the commit they read (`needs_moved` after a second move). A need of the branch on itself, an
  unknown branch, or a removal of a name never declared are refused before any write; the same name again writes
  nothing. A rename carries a need both ways, as the key and as a needed name, in the transaction of the rename
  (`needs:` of the undo token after `parked:`); a rename that would make a branch need itself drops the line.
- A sync drops a needed name once the integration detection proves its branch landed (`drop_integrated_needs`, in
  the one drop of the stores, `drop_values`: only that name, the line with its last name).
- A name of a companion (`<companion>:<branch>`) is resolved by the companion registry (`sync_core::companions`): a
  primary lists its companions (`branchdeck.companion.<name>.path`), each companion its primary (`branchdeck.primary`,
  the one key Branch Deck writes into another repository's config, `companion_write::write_companion`); a companion
  names its primary by its directory and the other companions of the primary by their names. A write of a companion
  (an add, a removal) is one write of two configs: it asks which companion it touches, takes the companion locks of
  both repositories (`branch-deck/companions.lock` in each common git directory, in the order of the directories, the
  app also holding the writers of both configs), asks again under them (another companion now: it writes nothing and
  asks once more), then reads and writes both configs under them, so two writes of one pair from two processes run one
  after the other and each reads what the other wrote (`companion_write_test.rs`). A half link, one side of a link the
  other lacks (a write cut short, a `git config` by hand), is the problem of the side that has it in Settings and `brd
  companion list` (`half_link_problem`: the companion names another primary or none, one `git config --local --get`
  per companion; `primary_link_problem`: the primary is gone or does not list it, one `ConfigSnapshot::read` of the
  primary), and the next write of the pair repairs it: an add links both sides again and takes over a companion whose
  primary can be read and does not list it, a removal unsets the side of the companion only while it names this
  primary. A primary that can not be read (its path gone, a disk not mounted now, a config that fails to read) is
  unknown, not absent: an add of its companion by another primary is refused with how to unlink it, and the companion
  takes back its side itself (`companion_write::unlink_primary`: Unlink of its Settings, `brd companion unlink`, under
  the companion locks, refused while the primary lists it). Its branch is read of what
  the last sync of the companion left, never by a sync of it: `ConfigSnapshot::read` (its prefix), one `for-each-ref`
  of its branches under the prefix and one `log` of the integration notes of their tips (`branch_integration::common`),
  three processes per companion and none while no need names one. The detection of the sync reads them, drops the
  names whose newest archived branch the companion's own detection noted integrated, and passes the rest to the table
  (`SyncReport::companion_needs`, `BranchTable::companion_needs`); `brd status` reads them the same way without a sync.
  A companion that is gone or no repository is `companionUnreadable` with the reason, and nothing fails on it.

**Repository lock.** History rewrites take an exclusive `flock` on `$GIT_COMMON_DIR/branch-deck.lock` (all worktrees
share it). The in-process mutexes don't cover the app and parallel `brd` processes. A dry run reads only and takes no
lock. Before the `flock` stands the line of the process (`Place` of `repository_lock.rs`): a fair queue per lock file
(by its canonical path, one for every lock `lock_file`, `lock_file_while_held` and `lock_repository_*` take: the
repository lock, the lease pool's `leases.json` and `clones.lock`, the landed state), in which an operation waits for
the operations of its own process that came before it, as long as they take and without a bound, polling its Stop
Waiting there too; only the one whose turn it is takes the `flock`, which then only another process can hold. So two
operations of one process never refuse each other (Note 9 of the rework: the app's two pushes did, after 10 s), the
bound of `brd` and the bound of a holder no record names count only at the `flock`, and `locked`
(`RepositoryLocked`) names another process alone. A wait in the line names whom it waits for as a wait at the `flock`
does, by the record beside the lock (the operation of this process that holds it, or the other process the one whose
turn it is waits for). `try_lock_repository` takes the lock only while nobody holds it or waits for it, this process
included (the drop of store lines), and `lock_as_another_process` takes it outside the line, as another process holds
it, for the tests and the E2E server, whose app runs in the process that holds it. Every rewrite of the checked out
branch takes it in its core, each a `*_core(…, &RewriteOptions)` or a core with its own options
(`crates/history-rewrite/src/repository_lock.rs`): `lock_wait`, `held_lock` for a caller that holds the lock already
(`brd group` that writes branch descriptions after the regroup), so the core takes none and computes under it, and
`expect_head`, the HEAD the request was made for, abbreviated ids allowed, else `HeadMoved` (`ensure_expected_head`,
one check for every core). A rename, a restack, an unstack and a reword take `RegroupOptions` (the same fields and
`dry_run`); a core whose request carries its own check takes a `LockWait` beside it: a move (`MoveCommitsParams` with
its `expect_head`), the conflict fix (its fingerprint), an undo (its token's compare-and-swap: of a regroup, the squash
undo `restore_branch_head_core`, the unapply and reapply undo; the undo of a pick and of an update a bound) and Update
Project (its witness of HEAD and the upstream).

The lock is held for the witness and the write, never for a computation (C11 and Invariant 1 of [Rust as the Domain Authority](rust-domain-authority.md)). The regroup
(the move, rename, restack, unstack, the conflict fix, the reword of the app and of `brd`, `brd group`) and its undo,
park and unpark, the app's squash and its undo and squash fixups (also `brd fold`) read the snapshot or the history
once and compute on those oids before the lock: the merges and the replays of the squash, the change of the regroup
validated, the `fast-import` of the new commits and of the store commits on temporary refs (`Prepared`). Under the lock
the core reads the witness of what it computed on, one `for-each-ref --include-root-refs` of HEAD (its commit and the
branch it names) and of the stores (`Witness::holds`, `git_ops::revs::head_and_tips`), then writes: the CAS ref
transaction that moves the branch and the stores and deletes the temporary refs, then the move of the index
(`RewriteOptions::lock_prepared`). A write of the stores alone (park, unpark, the undo of a regroup that moved only
stores) reads no witness: the compare-and-swap of its transaction on the one store it read is its witness. When a ref
moved between the read and the lock (another process rewrote HEAD, a sync dropped the lines of integrated branches
from a store, `drop_store_lines`), the core discards its temporary refs, releases the lock and computes once more
without it, so no other writer waits for the computation, then takes the lock and reads the witness again; after
`CHECKS_WITHOUT_THE_LOCK` (2) computations it computes under the lock, so nothing it reads moves again
(`a_witness_that_missed_computes_once_more_without_the_lock`). The HEAD it expects is checked in each computation,
another one is `HeadMoved`, and a store that a sync dropped lines of is read as the sync left it. A move that the
files follow whose witness finds the mark of an interrupted move lets those files follow under the lock and computes
under it at once (`lock_prepared_move`). HEAD that another process moved between two reads of the
computation itself (after the history, before the guard reads HEAD again, `History::check_rewrite`; after the snapshot
or the listing, before the history of a reword or of the move of a hunk) is the computation's `HeadMoved`, which
`RewriteOptions::lock_prepared` and `lock_prepared_move` compute once more under the lock too, for a request that named
no HEAD; one that named it answers it (`expect_head`, an undo), and so does a caller that
holds the lock (`a_head_moved_between_two_reads_of_a_rewrite_computes_it_once_more_under_the_lock`,
`a_head_moved_between_two_reads_of_a_move_computes_it_once_more_under_the_lock`). A `CopyCommitError` of git-ops is no
`std::error::Error`: its `?` into an `anyhow::Error` keeps the typed error of `Other` (`HeadMoved`, `RewriteRefused`)
for a downcast. The lock span tests (`test_utils::lock_span`, a git that logs
whether the holder record of the lock exists when each command starts) pin it per core:
`a_move_locks_only_the_witness_and_the_write` and its siblings in `regroup_test.rs`, `squash_test.rs` and
`autosquash_test.rs`. So do amend and add issue reference (`RewriteOptions::lock_prepared` of a `PreparedRewrite` and
a `PreparedReword`), the move of a hunk (`PreparedMoveHunk`), and the moves that the files follow: unapply, reapply
and the undo of an update, a pick, an unapply and a reapply (`lock_prepared_move`, `lock_checked_undo`), whose witness
also reads the mark of an interrupted move of the worktree (`pending_mark`) and lets its files follow first
(`finish_pending_update`); the first round of a resolve session is computed before the lock of its update (below,
"Resolve session"). Their lock span tests are `an_amend_and_an_issue_reference_lock_only_the_witness_and_the_write`,
`an_unapply_and_its_undo_lock_only_the_witness_and_the_move`, `a_reapply_and_its_undo_lock_only_the_witness_and_the_move`,
`a_move_hunk_locks_only_the_witness_and_the_write`, `the_undo_of_an_update_locks_only_the_witness_and_the_move`,
`a_remote_pick_and_its_undo_lock_only_the_witness_and_the_move` and
`the_start_of_a_resolve_session_locks_only_the_witness_and_its_write`. How a rewrite waits is the `LockWait` of its caller:

- **`brd`**: `LockWait::Bounded(lock_timeout)`, 10 s by default (`BRANCH_DECK_LOCK_TIMEOUT`), then `locked`, exit 3.
- **The app**: `LockWait::WhileHeld(&StepWaiter)`, `lock_repository_while_held`: after its own operations before it in
  the line, it waits, without a bound, while the holder record names a live process, an agent's `brd pick --follow`;
  only a lock no record names a live holder of (a holder that writes none) refuses after `DEFAULT_LOCK_TIMEOUT`
  ("Another Branch Deck operation holds …; retry when it is done"). An operation of the engine (a rewrite, a push, a
  start, a restart that pushes) says whom it waits for in its step in the view, `OperationStep::WaitingForLock {
  holder }` with the `LockHolderInfo` of the record (`LockHolder::info`: `brd` or the app, the command, the pid and how
  long it has held the lock), told again when the holder changes and as the time grows, so every window words it
  (`presentLockWait` of `src/presenters/lock-wait.ts`), and its Stop Waiting is `cancel_operation`
  (`Registry::cancel`): the wait sees the flag on its next poll and returns `LockWaitCanceled` before the rewrite moved
  a ref (a core that computed before the lock deletes the temporary refs of its objects), and the operation answers
  the code `canceled` (`StepWaiter::ended_by_cancel` of `operations::rewrite`: only when its own wait ended so, never
  for a Stop Waiting that came after the lock was taken).
  Update Project is such an operation (`operations::update`): its wait after its check is its step `WaitingForLock`,
  its stopped wait the failed `Update` effect of its outcome, `canceled`, nothing changed but the fetch. The page says
  "Canceled squashing 2 commits before it started" (an info toast, no error) and changes nothing. The E2E server runs
  the same engine and streams the events of an operation as SSE events before the answer
  (`crates/test-server/src/invoke.rs`).

`brd push` and `brd safe-push` (their sync, then the witness and the freeze of
their push; the network push after it; with `--dry-run` only the sync),
`brd move-hunk`, `brd pick` (after its check, the witness and the moves of both worktrees under one hold, its landing report after it) and `brd undo` take it, so does the app's push
(`execute` of the intent `Push`: `operations::push`, on the `$GIT_COMMON_DIR` the app keeps, so the witness sees the
branches no other writer moves meanwhile and fix the commits that go; it holds the lock only for that, and pushes
those commits after it, so the app's pushes run side by side; "Push and land"), and so does Update Project (the app's and `brd update`, which also starts a
resolve session under it) after its fetch and its check, for the witness, the local changes and the move, and `brd update --continue` and `--abort`; `brd update --status` and
`--continue --dry-run` take none. A holder writes who it is next to the lock (`branch-deck.lock.holder`: the command line, the pid, the start of
the process and the time, through a temporary file and a rename) once it has the lock, and deletes it before it
releases it, so the error of a wait names the holder; the lock file itself can't carry it, Windows refuses to read a
locked file. A record whose process is gone (`process_scan::is_running`: its pid and start time, on Windows through
`OpenProcess` and `GetProcessTimes`) names nobody. A record of this process always
names it, and one whose process the system won't describe (a sandbox that denies the process info on macOS) names its
holder while `kill(pid, 0)` still finds the process: otherwise the app would wait for a live holder it can't see, say
whom for nowhere, and refuse after 10 s. A core finds the file with one
`rev-parse --git-common-dir`; `brd`'s own lock (`lock_repository_in`) takes the
directory its context resolved, and a wait for it makes `brd` read the config and the facts of the command again
(`RepoContext::forget_config`, `RepoContext::forget_facts`: HEAD's branch, the remotes, the baseline). HEAD's branch
and the baseline of it never outlive a network call before the lock either (`RepoContext::over_network`, the fetch of
the target of `brd safe-push`): the user may switch or detach HEAD while it runs, so the guards of the sync after it
read HEAD again (`a_head_detached_during_the_fetch_of_the_target_defers_the_sync`). A sync
never waits for it, the app's, `brd sync`, the sync of `brd push`, `brd safe-push`, `brd land` and `brd request-review`
and the `--sync` of a `brd` rewrite (after the release) alike: a sync of a large
repository would make every writer fail with `locked`; only its drop of store lines takes it, while it is free (see
"Regroup"). Within a session one sync
runs at a time (`SyncScheduler`, [Session facts](#session-facts)): a request while one runs asks for one follow-up
after it, the events of a run that is not in flight are dropped, and a focus during a sync checks the inputs once after
it. A `brd` write during an app sync changes
the inputs (the fingerprint is taken when the sync starts), so the next focus syncs again and corrects what the sync
wrote from the HEAD it read. A fetch never runs under the lock: on a monorepo it can take minutes, and every other writer would fail with
`locked`.

**One call: rewrite, descriptions, sync.** The regroup of `brd group` (and `rename`, `restack`, `unstack`) computes
before the repository lock and its core takes it for the witness and the write; the descriptions that change are
written after the release (`regroup_and_describe`), so no other writer waits for the computation or for one
`git config` per branch (`a_group_with_descriptions_locks_only_the_witness_and_the_write`). A description is config of
its branch name, which git writes under its own lock of the config file; a rename by another process between the
transaction and the write leaves it on the old name, which the next `brd group` with that description writes again:

1. The current descriptions, when the plan has `descriptions`: those of the command's config (`RepoContext::config`,
   one `git config --get-regexp` read once per command and again after a wait for the lock).
2. The regroup above. Before it writes, `regroup_commits_accepted` lets brd refuse the result: a description without a
   title of one line, or of a branch that has no commits after the plan, is `invalid_plan`.
3. After the ref transaction and the release of the lock: one `git config` per changed description (the exception of
   the batch rule).
4. With `--sync`: the sync of `brd sync`, which takes no lock, so its merges never make the app or another `brd` wait.

A failure in step 3 or 4 leaves the rewrite in place: the output keeps the undo token and has the error as `error`.
A failed description write stops the later ones and skips step 4. The undo moves HEAD and the issue groups back, not
the descriptions or the virtual branches; the output lists the texts the descriptions replaced.

Code: `crates/history-rewrite/src/regroup.rs`, `crates/history-rewrite/src/snapshot.rs`, `crates/history-rewrite/src/move_commits.rs`,
`crates/history-rewrite/src/issue_groups.rs`, `crates/history-rewrite/src/parked.rs`, `crates/history-rewrite/src/repository_lock.rs`.

#### Amend

The user selects files in the uncommitted changes. They go into commit X, which may be HEAD, an older commit or the
root commit.

1. Read the first-parent history down to X and its parent (see "Rewrite history"). Build `T_wt` in a temporary
   index: HEAD's tree plus only the selected files from the working tree.
2. Compute the new tree of X:
   - if X is HEAD, it is `T_wt`;
   - otherwise it is `merge-tree --write-tree --merge-base=HEAD^{tree} X^{tree} T_wt`, which applies only the delta
     between HEAD and the working tree. A later commit that also changed the file does not leak into X. A conflict
     refuses the amend.
3. Write X' with `fast-import`: X's author and message, the current user as committer.
4. Unless X is HEAD, run `git replay --ref-action=print --onto=X' --ref=refs/branch-deck/replay X..HEAD`. `--ref`
   only names the tip in the printed update; with `print`, replay writes no ref.
5. Check that the new tip's tree equals `T_wt` before any ref moves, so the amended files match the working tree
   afterwards and nothing else changed.
6. Move the branch, then stage the amended files from the working tree (see the index policy): one
   `update-index --add --remove --stdin`, which records their stat data, so no `--refresh` follows.

Steps 1 to 5 run before the repository lock (`prepare_amend`); the HEAD of the history read in step 1 is checked
against the one the app expects before X is looked for on it, so a HEAD another process rewrote, which has a copy of X
but not X, is `head_moved`, and the engine resolves the amend again on it (step 4 of "Rewrite in the engine"). Under
the lock only the witness of HEAD and step 6 (`amend_uncommitted_to_branch_core`, `RewriteOptions::lock_prepared`); a
HEAD that moved meanwhile is refused there by one `rev-parse` (`RewriteOptions::expected_full_head`) before the history
is read again, which on a rewritten history would go down to its root, and without an expected HEAD steps 1 to 5 run
once more under the lock. There is no `commit -a` and no `rebase --autosquash` fallback. A range
with merges is refused (invariant 4).

Code: `crates/git-ops/src/amend_operations.rs`, with the shared replay and merge helpers in
`crates/git-ops/src/replay.rs`.

#### Drop and unapply

The dropped commits are ordered oldest to newest on the first-parent line, read down to the oldest of them (see
"Rewrite history"); a commit that is not on it refuses the drop. Each run of kept commits between two dropped ones,
and after the last one, is replayed onto the result of the previous run:

```
git replay --ref-action=print --onto=<base> --ref=refs/branch-deck/replay <d_i>..<parent of d_i+1>
```

The last run is `<d_k>..HEAD`. That is at most k processes for k dropped commits, whatever the length of the range.
A conflict makes `replay` exit with 1, without output, and nothing has changed. A drop is a rewrite plan
(`prepare_plan`) whose steps are all `Drop`, read with the mapping notes, and checked as a squash is: one `log` of the
new history counts its commits, since `replay` silently leaves out a later commit that becomes empty (one that holds
only changes of the dropped commits), which refuses the drop (`DropRefused`, nothing changed), and gives the trees by
which a replayed commit whose trees stay keeps its mapping note. A dropped root commit is refused too. Every drop that
moves HEAD runs `check_drop` (`crates/git-ops/src/unapply.rs`): the plan, then the dry run of the files below; its
`DropKind` names the move in the reflog (`unapply`, `drop`), which the undo and the finish of an interrupted move look
for.

Unapply ([Unapply](../../openspec/specs/branch/unapply/spec.md)) takes the commits of a virtual branch out of HEAD with their
files and keeps the branch in the unapplied namespace, which no sync archives or deletes. Steps 1 to 4 read and
compute before the repository lock, on the HEAD and the issue groups read once; under it only the witness and the
move (step 5, `lock_prepared_move`):

1. The commits of the branch as they group now: the grouping inputs (one `cat-file --batch`) and the commits ahead
   (one `log`). The ids the app's request names must be them, else `BranchChanged`.
2. The build: one `for-each-ref` of the virtual branch (its tip, the worktree that has it checked out, which refuses),
   the start of its own commits (`own_commits_start`: its stack note, else the merge base with the baseline) and one
   `rev-list` of them, which must be the copies the mapping notes of the commits name, in order. A branch that a
   conflict or a missing sync left without a copy of a commit is refused (`NotBuilt`): the commit would leave HEAD
   without one.
3. The drop above, then the dry run of the files: `read-tree -m -u -n` of the old and the new HEAD tree on a copy of
   the index, and the check for an ignored file where a file comes back (`blocking_paths`). A local change on a path
   the drop changes, staged or not, refuses the unapply (`MoveBlocked`); work on other paths stays as it is.
4. One `for-each-ref` picks a free name in the unapplied namespace.
5. The lock, then the witness: one `for-each-ref --include-root-refs` of HEAD (its commit and its branch), the issue
   groups, the virtual branch at its tip, no branch of the free name, and no mark of an interrupted move of the
   worktree (`refs/branch-deck/update-pending/<worktree id>`). A ref that moved meanwhile (another process rewrote HEAD
   or took the name) computes steps 1 to 4 once more under the lock; a mark there lets the files of that move follow
   first (`finish_pending_update`). Then the guarded move of "Update project" moves HEAD with the files
   (`move_branch_and_files_carrying`, `branch-deck: unapply`); the carried mapping notes were written before the lock,
   as for a squash (best effort). Its transaction also creates the branch in the
   unapplied namespace (none of the name may exist), deletes the virtual branch (checked against its tip) and the
   temporary refs of the drop; the rollback of files that changed since the dry run moves both back.

A failed unapply therefore never leaves a renamed branch behind, and a crash between the move and the files leaves the
mark that the next move of the files finishes. Before the lock such a mark shows as local changes, the files of the
interrupted move not having followed: a refusal of the dry run (`MoveBlocked`) reads the mark once (`pending_update`),
and with one the files follow under the lock and steps 1 to 4 run there, so the crash never refuses the next unapply.
The lock span test is `an_unapply_and_its_undo_lock_only_the_witness_and_the_move`.

The app lists them in the Unapplied card; a push of one (the intent `Push` with the scope `unapplied`, `brd push --unapplied <name>`)
goes to `origin` under its own name, leased as any push: the remote keeps a copy, and the remote branch of its virtual
branch, a pull request's head, stays as it was last pushed. `brd push` and `brd safe-push` refuse its name as
`unapplied`: it lands nothing. Its delete is the one of an archived branch (`delete_unapplied_branch_core`: one
`for-each-ref`, one CAS transaction, refused while a worktree has it). `brd status` lists them from the listing it read
(`unapplied`, no process).

The undo (`unapply:<previous head>..<new head>:<tip>:<virtual branch>:<unapplied branch>`, the toast's Undo and
`brd undo`) is the check of an undo of "Update project" with the trees swapped (`check_unapply_undo`: the last entry of
the branch's reflog must be `branch-deck: unapply` from the previous head, else `NotAnUpdate`; HEAD elsewhere is
`HeadMoved`), then the same guarded move back (`branch-deck: undo unapply`), whose transaction deletes the unapplied
branch (checked against the tip) and creates the virtual branch at the tip again. The originals come back with their
ids and their mapping notes, so the next sync reuses the copies. The check runs before the lock, the witness of HEAD
and the mark and the move under it (`lock_checked_undo`, as every undo of a move); an undo done before takes no lock,
unless the mark says that its files have not followed yet.

The drop of commits for good ([Drop Commits](../../openspec/specs/commit/drop/spec.md), `brd drop`, the rewrite `Drop` of the
engine) is the same check and the same move without a branch to keep: the commits ahead of the baseline (one `log`)
and the grouping inputs name the commits and their branches, `check_drop` with `DropKind::Drop` replays the kept runs,
counts the new history and dry-runs the files, the carried mapping notes are written before the lock, and under it the
witness of HEAD and the mark and the guarded move (`branch-deck: drop`), no other ref. The answer names the dropped
commits, whether the files changed (a commit and its revert: no file moves), the branches the next sync builds anew and
those it leaves without a commit. Its undo (`drop:<previous head>..<new head>`) is the undo of an unapply without the
branch refs (`check_drop_undo`, `branch-deck: undo drop`). In a lease of the pool, `brd drop` of a commit its home
branch has (a pick landed it) is refused as `drop_in_home` before the core runs (`refuse_drop_of_home_commits`: one
`rev-parse` and one `merge-base --is-ancestor` per commit): the drop runs in the shared checkout, and the next
`brd lease pick` lands nothing and moves the lease onto the new tip, its fork point being the tip it followed before.

Code: `crates/git-ops/src/rewrite_plan.rs`, `crates/git-ops/src/unapply.rs`, `crates/sync-core/src/unapply_branch.rs`,
`crates/history-rewrite/src/drop_commits.rs`, `crates/branch-integration/src/archive.rs`,
`crates/bd-update/src/unapply_command.rs`, `crates/bd-update/src/drop_command.rs`.

#### Squash

The user selects commits (an agent names them to `brd squash`); they are squashed into the oldest one, which keeps its
place and its author. The newer ones leave the history, as fixups do with `rebase --autosquash`, and the commits in between stay. A squash is a rewrite
plan with one `Replace` step per group (`SquashGroup`: a target, the folded commits and a `SquashMessage`, either a new
text or the target's own message and encoding):

1. Read the first-parent history down to the oldest target (see "Rewrite history") and the positions of the commits;
   each must be on it, the folded ones newer than the target. The history has the trees of the commits and of their
   parents, and their mapping notes (`History::read_to_with_notes`, `%N` in the same `log`); one `cat-file --batch` reads the targets, for their authors and messages (a kept message is taken from
   there, not read twice).
2. Replay the kept commits before the target, if an earlier step changed the history.
3. Compute the squashed tree, starting from the target's tree, then applying each folded commit oldest first as a
   cherry-pick (merge base: its parent's tree). All merges of the plan, of every group, go to one interactive
   `merge-tree --write-tree --stdin -z` (`CommitChain::merge`), each line answered before the next, as the next
   merge starts from its tree. A conflict refuses the squash, as does a result without changes: a `RewriteRefused`
   (`squash_conflict` with the commits and the files of the merge, `squash_empty`), carried in
   `CopyCommitError::Other`, so `refused_in` finds it under the error of any core, for the app and `brd` alike.
4. Write the commit with `fast-import`: the target's author and the current user as committer.
5. Replay the rest up to HEAD (`git replay`, as for a drop).
6. List the new history down to the parent of the oldest target with its trees (one `log --first-parent
   --format=%H %T`), then check, before any ref moves:
   - the new HEAD tree equals the old one, so the index and the working tree are already right and a dirty tree is
     fine (the listing has the tree of the replayed tip; the old tree is the history's);
   - the commit count matches, because `replay` silently drops a commit that becomes empty (`squash_empty`).
   A replayed commit whose new tree and parent tree are the source its mapping note records keeps that note: those
   are the commits after the newest folded one, whose virtual copies the next sync then reuses, since `replay` gave
   them a new committer and a copy made again would get a new id. The squashed commit and the commits between the
   target and the newest folded one change their trees and keep none; the originals keep theirs, for an undo. The next
   sync keeps the copies of those between whose trees stay, by the commit of their branch ("Virtual commit reuse").
7. Write the carried notes (`PreparedRewrite::ready`: `notes get-ref` and one `fast-import` from `<notes ref>^0`,
   best effort as `write_cache_notes`, whose own compare-and-swap of the notes ref needs no lock), so a sync the move
   wakes finds them; a note on a commit the branch never reaches harms nothing.
8. Take the repository lock: steps 1 to 7 ran before it. Read the witness, HEAD and its branch (one `for-each-ref`);
   HEAD elsewhere runs steps 1 to 7 once more under the lock, where a HEAD other than the expected one is `HeadMoved`.
   Then move the branch in one transaction (`branch-deck: squash N commits`) that also deletes the temporary refs.

`brd squash <into> <commit>…` finds its commits first (`select_squash`: the commits ahead of the baseline with one
`log` and the grouping stores, no lock): all ahead of the baseline, `<into>` the oldest, every one in its branch, and a
message that keeps the squashed commit there (the message of `<into>` by default). Its `--dry-run` runs steps 1 to 6
and drops the commits (`check_squash_commits_on`). `brd fold` runs the same plan, so its conflicts have the same codes.

**Undo** moves the branch back to the old HEAD with a CAS on the new one (`branch-deck: undo squash`), its checks
before the lock and the witness of HEAD under it (`check_restore`, `CheckedRestore`). It is refused if
the branch moved since (`HeadMoved`, also when it moves between the check and the transaction: a failed transaction
reads the branch again, and only a branch elsewhere is `HeadMoved`; the app answers it as `undo_stale`, `undo_error`,
in the words of `HeadMoved::undo_message`), or if the two trees differ; equal trees mean the index and the working tree
need no change.

Code: `crates/git-ops/src/squash_commits.rs`, `crates/git-ops/src/rewrite_plan.rs`, `crates/history-rewrite/src/squash.rs`,
`crates/bd-rewrite/src/squash_command.rs`.

#### Squash fixups

`fixup!`, `squash!` and `amend!` commits are squashed into their targets as `git rebase --autosquash` would, but as
one squash rewrite with a group per target. The plan (`plan_autosquash`) is pure, over the commits ahead of the
baseline, oldest first, and follows git's `todo_list_rearrange_squash`:

1. A subject is a fixup if it starts with `fixup! `, `squash! ` or `amend! `, or its `(prefix)` is followed by those
   markers; the space after each marker is required. All markers are stripped (`fixup! squash! X` targets `X`); the
   first one gives the kind. The grouper strips leading markers the same way, so `fixup! (auth) X` stays in `auth`.
2. The target is the oldest older commit that matches, in this order: the exact subject; a hash prefix of 4 or more hex
   digits after all markers, without a `(prefix)`, that matches one commit of the range; the subject without the
   `(prefix)`, the prefixes agreeing if the fixup has one (Branch Deck's addition: `fixup! X` finds `(auth) X`); a
   subject, or a subject without the `(prefix)`, starting with the text. `(auth) fixup! X` names `(auth) X`; fixups are
   never matched by subject.
3. A fixup of a fixup (by hash) goes to the final target. Anything unmatched, a newer target included, is an orphan:
   reported, not squashed.

The sync makes the same plan of the commits it walked (`prepare_sync`): a commit whose subject has a marker
(`first_marker`, before or after the prefix) makes it order the commits of the branches and of the unassigned list
by the walk, by reference, and plan them, no git process and no copy of the range; without one it plans nothing. It
sends the plan as `SyncEvent::Fixups` right after `BranchesGrouped`, also empty, so the plan and the rows of the
grouping come in one patch; the session keeps it as a section of the table (`TableSections.fixups`), which the patches,
the catch-up of a reload and the frame of the warm start carry and a failed sync restores. Every surface of the page
reads it (the badge of a row, the button of the unassigned card, the menus, the tooltip of the marker, the
confirmation), and Rust offers Squash Fixups only of a branch a fixup of it folds into (`Row.has_fixups`). The squash
plans again, on HEAD as it reads it.

Messages: a group of fixups only keeps the target's message and encoding (`SquashMessage::Target`). A `squash!` appends
its body, an `amend!` replaces the message with its body, as UTF-8 text; if an involved commit has another encoding
(one `cat-file --batch` for those), the squash is refused.

`squash_fixup_commits_core` plans again and takes the groups of the scope: the target's branch (grouper rules), the
unassigned targets, or one fixup; a scope with nothing to squash is `NothingToSquash` (the head and the orphans of that
plan). HEAD, the newest commit of the planned range and the history the squash replays are three reads, which must end
at the same head, or a commit between them would give a plan for one head and a rewrite of another: another one is
`HeadMoved`, computed once more under the lock for a request that named no HEAD, as every rewrite does. The request
names a HEAD as the other rewrites do, by `RewriteOptions::expect_head`: the app's rewrite the head it resolved on the
table the user confirmed the plan on, `brd fold` its `--expect-head` alone. The history is read last, down to the oldest
target of the scope (see "Rewrite history"), once the plan names the targets. The branch moves with `branch-deck: squash
fixups` and a CAS on that head; Undo is the squash undo. The core plans and writes the squashed commits and the
carried notes before the repository lock and holds it for the witness of HEAD and the move, as the squash does, and answers what it squashed
(`SquashFixupsResult`: each target with its subject, its new id and its fixups, the orphans of the scope).
Fixups that cancel their target, the target as they leave it having no changes, take it out of the history with them
(`IfEmpty::Drop` of the fold's groups: the plan writes no commit for it and replays the commits after it onto its
parent), HEAD's tree kept; its entry has no new id, so a queued rewrite that names it finds it gone. A root target
is refused all the same (`squash_empty`), and so is a later commit that becomes empty. A squash of commits the user
selected refuses commits that cancel each other (`IfEmpty::Refuse`): it gives one commit with the user's message, and
commits that cancel each other are dropped instead. `brd fold --dry-run` builds the fold and drops it
(`check_fold`: no `ready`, so no note, the temporary refs deleted) to name the targets it would drop.
`brd fold` passes its `--expect-head`, its lock timeout and the range its plan was made of (`FoldRange`: HEAD, the
commits ahead and the grouping inputs, one listing) to it (`squash_fixup_commits_on`) and prints that answer: the first
plan of the core is made of that range, so a HEAD another process moved after brd read it fails the read of the history
and is folded as the core finds it under the lock. brd's own plan answers only an unknown `--branch` and
nothing to fold, and `check_fold` its `--dry-run` with fixups; a `NothingToSquash` of the core (another process folded
them) is nothing to fold too.

Code: `crates/history-rewrite/src/autosquash.rs`, `crates/git-ops/src/autosquash_targets.rs` (the target of each
fixup), `crates/sync-utils/src/commit_subject.rs` (`autosquash_subject`, `parse_subject`), `crates/history-rewrite/src/commit_grouper.rs`
(`GroupingInputs::branch_of`), `crates/sync-core/src/sync.rs` (`plan_fixups`).

#### Fixup commits

`brd fixup <commit>` commits what the index stages, on HEAD, as the fixup of a commit ahead of the baseline, so an
agent never needs `git commit --fixup`, an amend or `rebase --autosquash` (which does not see a `(prefix) fixup!`).
`select_fixup` (`crates/history-rewrite/src/fixup.rs`) finds the target among the commits ahead (one `log`; in a lease
of the commits its home branch lacks and no remote has published, `CommitsAhead::read_for`), its final target when the commit named is a fixup
(`fixup_targets`), and names it as `brd fold` resolves it: `(prefix) fixup! <rest>` with the `(prefix)` of the target,
or `fixup! <subject>` without one, so the grouping keeps the fixup in the target's branch; by its id (`(prefix) fixup!
<short id>`) when the subject would name an older commit of the same subject. `git_ops::index_commit` writes the
commit without `git commit` and without a write of the index: one `write-tree` on a copy of the index in a private
directory of the git dir (`worktree_snapshot::IndexCopy`: `write-tree` writes the cache tree into the index it reads),
the author and the committer from `git var`, one `fast-import` of the commit on a temporary ref (signed as
`commit.gpgsign` says), all before the repository lock; under it the witness of HEAD and one ref transaction that moves
HEAD with compare-and-swap (`RewriteTarget::add_move`: a detached HEAD of a lease moves itself) and deletes the
temporary ref. The index stays as it is: what it stages is in HEAD now. An index that stages nothing (its tree is
HEAD's) is `NothingStaged`, a worktree without an index too (git would read an empty one); no hook runs, as for every
commit Branch Deck writes. The commit is no rewrite: it is not recorded in the operations registry. `--fold` then folds
that one fixup as `brd fold` does (`AutosquashScope::Fixup`, HEAD expected at the fixup, recorded as its fold); a fold
that conflicts leaves the fixup commit and answers as `after_error`.

A commit of `brd reword`, `brd fixup` and the `--expect-head` of `brd fold` and `brd fixup` may be a revision (`HEAD`,
`HEAD~1`, a branch): `RepoContext::commit_id` resolves it once, before the command reads anything else, with one
`rev-parse` (`revs::resolve_commit`); an id `brd status` printed (hex digits) runs no process, the command resolving it
among the commits it reads.

Code: `crates/git-ops/src/index_commit.rs`, `crates/history-rewrite/src/fixup.rs`, `crates/bd-rewrite/src/fixup_command.rs`.

#### Move a hunk

`brd move-hunk <from> <to> <path> [--block <id>]…` moves the change of one file, or some of its blocks, from commit
`from` into commit `to`, both ahead of the baseline on the checked out branch: the fix for a change that landed in the
wrong commit. HEAD's tree never changes, by construction, so the index and the working tree need nothing:

- forward (`to` older than `from`): the trees of `[to, from)` get the change Δ added; `from` keeps its tree, which now
  holds only the rest of its change;
- backward (`to` newer than `from`): the trees of `[from, to)` lose Δ; `to` keeps its tree;
- the commits above the newer of the two get new parents only.

The steps, a fixed number of processes whatever the range (`crates/git-ops/src/move_hunk.rs`):

1. Before the repository lock, as steps 2 to 7 (`prepare_move_hunk`): the guards, the commits ahead of the baseline, `--expect-head`
   (prefix match), the files of `from` from one `log --raw` (`read_commit_changes`), and the blocks of the path from
   `FileDiffs::patches_of` (one `cat-file --batch` of its two blobs; the blocks of the diff views, so an id is the one
   of `brd commits --patch`). A rename of the path is refused, as are `--block` of a file without blocks, an id that
   does not parse, and an id whose lines or hash match no block now (`block_not_found`, with the ids of now); all
   blocks named is the whole file.
2. One `log --first-parent --boundary` of the history with trees and mapping notes, the rewrite guard
   (`check_rewrite_on` from the older of the two, with the branch step 1 read: HEAD is not read again), one
   `cat-file --batch` of the commits, one
   `diff-tree --raw --no-renames` of the path in `from`: a mode change, a type change, a symlink or a submodule is
   refused.
3. "Theirs", the merge base with Δ: forward `from^`'s tree with the path as the selected blocks applied to
   `from^:<path>`, backward `from`'s tree with them taken out of `from:<path>`. The blocks apply by their line ranges
   to the blobs (one `cat-file --batch -Z`, `line_diff::apply::apply_blocks`), byte for byte: a line ends with `\n`,
   `\r\n` or a lone `\r`, as the diff views split it, and keeps its own line end; the whole file moves its blob, its mode or its
   deletion as they are, also for a binary file. `write_edited_commit` writes the tree with one `fast-import` (a
   commit on a temporary ref).
4. One `merge-tree --write-tree --stdin -z --no-messages -X no-renames`, a line `<base> -- <commit tree> <theirs>` per
   commit of the range: the base is `from^`'s tree forward and `from`'s tree backward. Theirs differs from the base
   only in the path, so every other path keeps the commit's version, and the path gets Δ applied to the commit's own
   version of it: a commit that only shifts the lines takes it, one that changes the same lines, or lacks the file,
   conflicts (`hunk_conflict`, naming the commit and the path, nothing written but objects). Without renames, a file
   that doesn't exist in a commit is a conflict, not a guess. A conflict here is never resolved by words (see "Resolve
   by words"): HEAD's tree is the same by construction, so a conflict says that the move splits a change of the
   user's own commits wrongly, which a resolve would hide.
5. Checks in memory: no commit of the range or the one above it becomes empty (moving all of `from`'s only change
   is "squash it instead"), and the last tree is HEAD's.
6. One `diff-tree --stdin -p -U0 -- <path>` of the old and the new tree pair of each commit between the two, one
   `patch-id --stable`: line numbers and whitespace don't count, so a change that only shifted keeps its id.
7. One `fast-import` writes the commits and their notes (`write_commits_with_notes`, with the committer of step 3, so
   one `git var` serves both). Metadata, the named exception of
   invariant 5: `from`, `to` and the commits between whose diff changed keep the author and get the current user as
   committer; every other commit keeps author and committer byte for byte. Notes: a commit between with the same diff
   gets its note with the same virtual commit and the new trees as its source (a note without a source is copied as
   it is, for the sync to check); the commits above get their mapping lines copied; the changed ones get none, so the
   sync copies them again, and the virtual commits of the other branches stay.
8. The repository lock, the witness of HEAD and its branch (one `for-each-ref`; a HEAD that moved meanwhile runs steps
   1 to 7 once more under the lock), then one `RefTransaction` (`branch-deck: move hunk`) that moves the branch with
   CAS on the HEAD it read and deletes the temporary refs (`PreparedMoveHunk::apply`,
   `a_move_hunk_locks_only_the_witness_and_the_write`). The undo token `<previous>..<new>` works with `brd undo`: the
   trees are equal.

`--dry-run` stops after step 6 and deletes the temporary ref at once: no ref moves and no note is written, only the
objects of theirs and the merges. `--sync` syncs after the lock is released, as `brd sync` does.

A trial (`MoveHunkMode::Trial`, no lock) also runs step 7 without the notes and then deletes the temporary refs instead
of step 8: the rewritten commits exist as objects only, for a trial build of the history after the move.
`CheckSession::with_rewrite` puts them in place of the old ones in its snapshot (their parents follow, without
mapping notes, so their branches are built anew), reads the summaries of the blobs only the rewritten commits have
(`read_change_summaries`, one `cat-file --batch` of the misses of the object cache) beside those of the session it came
from, and `rewritten_plan` renames the plan's ids; `brd check` proves a `move_hunk` fix that way before it prints the
command, of a dangling reference and of a missing declaration of an inverted stack (see "Dangling references
(check)").

Code: `crates/git-ops/src/move_hunk.rs`, `crates/trial-check/src/move_hunk.rs`, `crates/bd-rewrite/src/move_hunk_command.rs`.

#### Update project

Update Project (`⌘T`) brings the checked out branch onto its upstream, as `git pull --rebase` does, but it works with
a dirty working tree when that is safe and never leaves a half-done rebase. The local commits are replayed in memory,
and the branch and the files move only after every check passed. The same check, without the network and without the
final steps, runs inside every sync, so the header can say whether the update would apply cleanly.

| Step | Command | On failure |
|---|---|---|
| 0. Guards | `rev-parse --git-path` for the operation markers, `symbolic-ref HEAD`; for a branch with a `/`, `config --get branchdeck.branchPrefix` | error: an operation in progress, a detached HEAD, a branch under the prefix (`managed_branch`: a virtual branch checked out by hand would be rebased instead of the user's) |
| 1. Upstream | `remote`, `for-each-ref --format=%(upstream)%00%(upstream:remotename)%00%(upstream:remoteref) refs/heads/<b>` | a local baseline: nothing to update from |
| 2. Fetch | `fetch --porcelain --no-tags --no-write-fetch-head --no-recurse-submodules --no-auto-maintenance <remote> +<remoteref>:<tracking>`; none for `brd update --no-fetch` and for the app (`UpdateProjectParams.fetch: false`: its operation fetched first as the `FetchBaseline` of its session, the same fetch); under the fetch lock, none when another fetch of the tracking ref ran meanwhile ("Fetch lock" below) | error (`FetchFailed`), nothing changed |
| 2b. Lock | after step 6: `$GIT_COMMON_DIR/branch-deck.lock`, held to the end of step 10; the wait is the step `WaitingForLock` of the app's operation (`brd`: the phase `waiting`) | `locked` after 10 s (the app: only a holder no record names), nothing changed |
| 2c. Pending files | under the lock: `rev-parse --verify refs/branch-deck/update-pending/<worktree id>`; with one, the files of the interrupted move follow first (below), and steps 3 to 8 run again without the lock (2d) | `finish_pending`: the branch moved since, nothing changed |
| 2d. Witness | under the lock (`recheck_update`): step 0 and `rev-parse HEAD^{commit} U^{commit}` again; another branch, H or U, or pending files that followed: the lock released, steps 3 to 8 once more without it, every time the witness misses | as steps 0 and 3 |
| 3. Classify | `rev-parse HEAD U`, `merge-base HEAD U` | `B == U`: up to date; `B == H`: fast-forward, `N = U`; exit 1: no common history, any other exit (a history git can't read) an error with git's message |
| 4. Previous tips | the `+ <old> <new> <tracking>` line of the forced fetch, `merge-base --fork-point <tracking> HEAD` | none (exit 1): the merge base suffices; any other exit (the ref is gone) an error |
| 5. Linear | `rev-list --min-parents=2 -n1 HEAD ^U ^<previous tips>` | error: merges are not replayed |
| 6. Replay | `replay --ref-action=print --onto=U --ref=refs/branch-deck/replay HEAD ^U ^<previous tips>` | exit 1: `Conflict`, see below |
| 6b. Lost bindings | a clean rebase (not a fast-forward), also in the check inside a sync, only when a path of `diff-tree H N` is one the local commits change: their paths come with the `log` of the local commits of the pairing (`--name-only -z --no-renames`, `read_landed_with_paths`), so no process more without one. Then one `log --stdin --topo-order --reverse --raw` of `N` and `HEAD` without `U` and the previous tips, `%S` telling the copies from the local commits; with a file that a copy and its local commit change from other blobs, one `cat-file --batch` of their sides and of the file at `N` (`trial_check::lost_bindings::replay_lost_bindings`); with lost bindings, `log --no-walk` of the commit and the `log` of the upstream commits of its files | `Conflict` with `lost_bindings`, see below |
| 7. Dry run | the app's under the lock: `update-index -q --refresh` of the real index (the one stat pass under the lock, which step 10 takes as it is), then on a copy of it `read-tree -m -u -n --no-recurse-submodules H^{tree} N^{tree}`; `brd update`'s before the lock, on a copy of the index refreshed itself, which writes nothing | `Blocked{paths}` |
| 8. Ignored files | `diff-tree -r -z --no-renames --name-status H N`; an added path that exists on disk | `Blocked{paths}` |
| 9. Move | `update-ref --create-reflog --stdin`: `start`, `update HEAD N H`, `create refs/branch-deck/update-pending/<worktree id> H`, `prepare`, `symbolic-ref` under the locks, `commit`; `branch-deck: update project` | `BranchSwitched` or `HeadMoved`: HEAD switched or the branch moved meanwhile; `locked` with the path when `HEAD.lock` or the branch's lock file exists; nothing changed |
| 10. Files | on the real index: `update-index -q --refresh` (not after the app's step 7, `FileMove::refreshed`), `read-tree -m -u --no-recurse-submodules H^{tree} N^{tree}`, then `delete refs/branch-deck/update-pending/<worktree id> H` | roll back: `update HEAD H N` and the mark deleted, `branch-deck: update project rolled back` |

Details:

- **Lock.** The fetch and the check (steps 3 to 6: the replay, the resolution by words, the landed candidates) run
  before the repository lock, on the HEAD and the upstream one `rev-parse` read (`check_update_before_lock`), so
  neither a slow network nor a long replay blocks another writer: a regroup, a push or an agent's `brd` goes on
  meanwhile. In the app Update Project is an operation of the engine (`Intent::UpdateProject`, `operations::update`):
  its fetch is the `FetchBaseline` of the session, an operation of its own that a Fetch of a merge toast joins and that
  joins one, while the update holds nothing, so a regroup of the page runs during the fetch; then it holds HEAD
  (`RunningGuard::hold`: after the rewrites of the process before it, before the ones after it) and runs the core
  without a fetch (a forced update is excluded by the fork point of the reflog, step 4, as for `--no-fetch`). The
  operation ends once it asked the sync after its fetch and its move; an applied update answers once that sync ended.
  Under the lock run only the witness (2d), the local changes on the paths the update writes (7, 8) and the
  move (9, 10), so the app's Update Project, `brd update` and every rewrite of the app or of brd never interleave with
  the move. A writer that moved the branch or the upstream during the check makes the update release the lock and
  check once more without it, every time the witness misses, so no other writer waits for its replay, and an update
  applies only a check whose witness held under the lock, never one made before another writer moved the branch
  (`a_regroup_during_the_replay_of_an_update_is_done_and_the_update_checks_again_without_the_lock`); the progress says the
  check again (`Checking`), no longer the wait (`the_lock_of_the_apps_update_spans_only_the_witness_the_local_changes_and_the_move`
  of `update_project_test.rs` pins what runs under the lock: `rev-parse`, `symbolic-ref`, `update-index`, `read-tree`,
  `update-ref`). A check that moves
  nothing (up to date, blocked, or a conflict that starts no session: the app's) is the answer without the lock,
  unless the mark of an interrupted update (`pending_update`) asks for its files to follow under it. What the update
  did and landed is read after the release on the ids the move froze (`MovedUpdate::report`: the notes of the commits
  resolved by words, the counts; `record_landed_update`, a report), also when a resolve session finishes: its
  `--continue`, or a start that resolves every round by words, releases the lock once the session refs moved and its
  copies are gone. The record of `branch-deck/landed.json` is a read-modify-write under a lock of its own
  (`landed.lock` beside it, also for the undo's restore and a dismiss): a record whose update another one already moved
  past (HEAD is no longer at its new head) only adds what it landed, so the state keeps naming the later update. A
  conflict of `brd update` computes the first round of its resolve session before the lock too, on the check's HEAD
  and upstream (`prepare_session_start`: the check found the first conflict with its binary search of `replay`
  probes; the round replays the runs before it, merges it and reads its objects); under the lock, after the witness,
  only the state commit with the session ref in one transaction and the copies of the round, and a witness that
  missed releases the lock and computes the check and the round once more without it ("Resolve session" below,
  `a_regroup_during_the_first_conflict_search_of_a_resolve_session_is_done_and_the_session_opens_on_it`).
  `brd update --dry-run` is the check inside sync (below): no fetch, no lock, no move.
- **Lost bindings.** A clean rebase can still not compile: the incident of robot 1137287182 (2026-11-20) replayed a
  local commit that removed a private constructor property and an import with their last use onto an upstream commit
  that used both again in other hunks; git conflicted only on a nearby block, merged the removals, and the update
  applied a HEAD that did not compile. So before the lock the update reads the lost bindings of its replay (step 6b,
  `update_project::check_lost_bindings`, on the replayed head before the signature pass): a copy of a local commit that
  removes the import or the `private` declaration of a name its file still uses, which the local commit itself does
  not (the rule of one file has false positives a difference has none of: Symbol Dependencies, decision 28), and which
  the file at `N` still lacks, so a later local commit that binds the name again leaves none. A copy is paired with
  its local commit by identity (author email and time, subject), as `git replay` drops a commit that becomes empty;
  only a file both change from other blobs, one the upstream changed too, is summarized, so an update whose upstream
  changed no file of the local commits reads one `log` and nothing else. A finding makes the check a `Conflict` that
  moves nothing (`UpdatePlan::into_lost_bindings_conflict`): `FirstConflict` names the first local commit with one,
  its files, the upstream commits that change them and `lost_bindings` (file, name, binding, the use at `N`, the
  binding before the copy). The app's update answers it as any conflict ("Conflict and blocked dialog" of Update
  Project); `brd update` starts a resolve session at its lost-bindings round on `N`, with nothing replayed again
  ("Resolve session" below). The check inside a sync and `brd update --dry-run` read them too (the rule passed as
  `SyncOptions::lost_bindings` and by `update_project::preview_update`, as sync-core can't reach trial-check), so the
  header says the conflict the update answers; a preview keeps what the rule found with its replay in the preview
  cache, and a sync of the same state asks it no more. The rule is asked only when a file the update changes is one a
  local commit changes, the only files whose copy can differ from its original: the update of `an_update_after_its_fetch`
  and the check of a sync of a clean rebase whose upstream changes no local file run no process more (`process_budget_test.rs`
  of update-core: `the_check_of_a_sync_whose_upstream_changes_no_local_file_asks_no_rule`); the incident costs one `log`
  and one `cat-file` more, and `log --no-walk` and a `log` for its conflict
  (`the_check_of_a_sync_reads_the_lost_bindings_once_per_state`: 5 `log` and 3 `cat-file` in all, then from the cache
  the description's 2 `log` alone). **Update Anyway** of the app's dialog (`Intent::UpdateProject::keep`, its
  `UpdateProjectParams::keep`) updates without a fetch with the lost bindings of the dialog kept unbound on the user's
  word: a name may resolve another way, which only the build proves. The rule lists them apart
  (`ReplayedLostBindings::kept`), the result names them (`UpdateProjectResult::kept_lost_bindings`, in the toast and
  Activity), and a lost binding of another name, after a witness that missed too, refuses the update again.
- **Fetch scope.** Only the baseline's remote branch is fetched, into its tracking ref. The other tracking refs stay
  where the last push saw them, so the `--force-with-lease` of the virtual branches keeps protecting work pushed from
  elsewhere. `--porcelain` prints `<flag> <old> <new> <ref>` per updated ref (` ` fast-forward, `+` forced, `*` new)
  and nothing for a ref that did not move. The fetch runs through `execute_remote_command_with_progress` (Key
  Decision 8).
- **Fetch without update.** The Fetch of a merged robot's toast (`Intent::FetchBaseline`, the core
  `crates/sync-core/src/baseline_fetch.rs`) is step 2 alone, holding the tracking ref (`Resource::Ref`), then the sync
  its operation asks: the check inside it compares HEAD with the fetched tracking ref. A forced update needs no
  record: the next check excludes the old tip by the fork point of the tracking ref's reflog.
- **Fetch lock.** Every fetch of the baseline (`baseline::fetch_baseline`: the app's Update Project and Fetch, `brd update`)
  holds `$GIT_COMMON_DIR/branch-deck/fetch.lock` for its whole fetch (`crates/sync-core/src/fetch_lock.rs`, the one
  implementation of `take_fetch_turn`; `registry_scan_test.rs` fails on the lock name anywhere else). The CAS that
  follows a successful baseline push also takes this lock for its local tracking-ref update, never across the network
  push, and does not write a fetch outcome. The holder record (`fetch.lock.holder`, as the
  repository lock's: command, pid, start time, since) naming the tracking ref it writes (`LockHolder::subject`). A
  second fetch, of any process, waits in the line of its process, then for the file lock, as long as the holder's
  record names a live process (`lock_file_while_held_for`; only a lock no record names for 10 s refuses), its progress
  naming the holder about once a second: "Fetching origin/master with `brd update` (pid 4242, for 3 s)…" (percent 0;
  `brd` shows none); the app's operation stops the wait when the user stops it (`canceled`, `LockWaitCanceled`; the
  Update Project of the engine, `operations::update::fetch`, and the fetch of the app's update). Waiting for a holder of
  the same tracking ref, it reads the ref when it first sees that holder (`rev-parse --verify`) and once the lock is its
  own: a ref that moved is the other fetch's result, taken without a transfer (`FetchTurn::Joined`), the old tip
  returned when it was a forced update (`merge-base --is-ancestor`, one process), as its own fetch would have. A holder
  that ended well writes when, per tracking ref, into `fetch-outcomes.json` beside the lock before it releases it
  (`OwnFetch::fetched`, an atomic write, no process): an outcome after the waiter first saw it is its result too,
  also when the remote had nothing new and the ref did not move. A holder that failed or was killed (which frees the
  lock with its process; its stale record names nobody, and it wrote no outcome) and a holder of another tracking ref
  (the baseline of another worktree: one lock for all) leave the fetch to it, under the lock. The lock is held across
  the network, unlike every other lock of Branch Deck, because it serializes nothing but the fetches it joins; it is
  never the repository lock, so a fetch never blocks a writer. Before it, two fetches of one ref (the app beside the
  `brd update` of a lease, one common dir) ran two transfers, and the second one to write the ref failed on git's ref
  lock (`cannot lock ref`). `sync-core/src/fetch_lock_test.rs` pins it in two threads against a remote whose
  upload-pack holds the first fetch (`test_utils::held_upload_pack`), and
  `bd-update/src/update_test.rs` (`the_fetch_of_the_app_beside_bd_update_takes_its_transfer`) in two processes.
- **Transfer progress.** Git has no machine-readable progress: trace2 reports a stage only when it ends. So the fetch
  and the app's push run with `--progress`, as IDEA's do: `execute_remote_command_with_progress` adds it after the
  subcommand, and `GitCommand::progress` passes each stderr line as it arrives (split on `\r`, with which git
  overwrites a progress line, and `\n`). `TransferProgressAnalyzer` (`crates/sync-core/src/transfer_progress.rs`)
  ports IDEA's `GitStandardProgressAnalyzer`: a share per stage, earlier stages done. A fetch receives (or unpacks)
  where a push writes, both are the transfer stage; the `remote: ` prefix doesn't matter, since a fetch counts on the
  server and a push resolves the deltas there. `TransferProgressReporter` throttles to one progress per 100 ms but
  always sends the end of a stage, a stage at 100 %, which also covers the server's `Resolving deltas: 100% (2/2),
  completed with 2 local objects.` that has no `, done.`. It is the one place that reads human output, and only for a
  progress: an unknown line changes nothing. The error of a failed command keeps the `\n` lines only, without the `\r`
  updates.
- **Steps of an update.** The update reports its step on the progress channel (`UpdatePhase`): `fetching` with the
  transfer progress, `waiting` once when the lock is held by another operation (`LockWait::lock_with` calls its
  `on_wait` on the first `WouldBlock` of `brd`, on the first named holder of the app; the poll loop and its `rev-parse`
  stay one), in the app again with `waitingFor` while a live holder keeps it (Stop Waiting beside the Update button
  ends it, the fetch stays), `checking` once the lock is taken,
  `updating` before the move. The page turns the steps into one progress, the share of each its usual time in the
  repository (`src/lib/update-progress.ts`). The file write itself reports nothing: `read-tree -v` prints "Updating
  files" only after git's 1 s progress delay, translated, and reading it would put a progress reader with its idle
  kill around the one guarded working-tree write.
- **Force-pushed upstream.** After an upstream force-push, `HEAD ^U` also contains the commits the upstream dropped,
  and replaying them conflicts or brings them back. As `pull --rebase` does, they are excluded with the old tip from
  the forced fetch line and with the fork point from the tracking ref's reflog; the fork point also covers a forced
  fetch made in a terminal before the check inside a sync.
- **Conflict.** `replay` reports a conflict only by its exit code. The check names the first conflict
  (`UpdateState::Conflict.first_conflict`): the first kept local commit whose replay conflicts, and the tip of the
  commits before it. With the resolve by words on, it is the commit where that replay stopped
  (`WordsOutcome::Stopped`); else one `replay` per run of the `ReplayPlan`, and in the first run that conflicts a
  binary search over its prefixes, each probe from the longest clean prefix found so far
  (`replay::first_conflict_in_runs`): about n replayed commits for a run of n, where a probe from the start of the run
  replayed ⌈log₂ n⌉ × n/2. Its files come from one `merge-tree --write-tree --name-only -z --no-messages
  --merge-base=<c>^ <tip> <c>` (`<tree>\0<file>\0…`, exit 1), the commit from one `log --no-walk`, and one more
  `--literal-pathspecs log --reverse --no-merges --no-renames --name-only -z -- <files>` over `B..U` with
  `--max-count=50` (a monorepo upstream has thousands) tells which upstream commits change them. A merge of the whole
  branch named files that no commit conflicts on, and missed the files of the commits that do. At most 50 files go on
  the command line, which Windows limits to 32K characters. The result names the commit, its files and the upstream
  commits with their authors and committers and both times (`%an %at %cn %ct`: the committer time of an upstream
  commit is about when it landed), with H, U and B, for the dialog and the agent prompt; nothing has changed. The plan
  keeps its index (`ReplayPlan::first_conflict`), so a resolve session opens its first round there. In `brd update` (not `--dry-run`), a conflict
  starts a resolve session under the same lock instead ("Resolve session" below). Before the conflict, the check
  resolves the conflicts of git by words when `branchdeck.resolveByWords` is on ("Resolve by words" below).
- **Dirty working tree.** Two-way `read-tree -m -u` updates a path only where `H` and `N` differ, and only if the index
  and the working tree still match `H` there. Uncommitted or staged changes on any other path stay byte for byte. A
  dirty or staged path that the update changes, an untracked file where it adds one, or an untracked file inside a
  directory it replaces makes git refuse; the dry run on the index copy finds that before anything moves, and
  `Blocked` lists those paths (`status --porcelain=v1 -z --no-renames --untracked-files=all` ∩ the changed paths). The
  stat data the copy has is fresh, so a file that was only touched (same content, new stat data) does not block: the
  app refreshes the real index right before, under the lock of the move, which then refreshes it no more (one stat
  pass under the lock instead of two: `the_lock_of_the_apps_update_spans_only_the_witness_the_local_changes_and_the_move`);
  a dry run before the lock (`brd update`, its `--dry-run`, a pick, an unapply, an undo) refreshes the copy, since it
  writes nothing of the user's, and its move refreshes the real index under the lock, which after the wait for the
  index before the lock ("Index lock") finds the stat data fresh and needs no lock of git.
  Where the index file has 16 MB or more, the dry run and the move merge an index of the changed paths, refreshed on
  its own ("The files of a move").
- **Ignored files.** `read-tree -u` overwrites an ignored file where the update adds one, silently, as `checkout`
  does. Step 8 refuses that instead: an added path that exists on disk (or has a file in place of one of its
  directories) blocks the update. But not the very file the update deletes under a name that differs only in the ASCII
  case, which a file system that ignores the case (APFS, NTFS) finds at the new name of a rename in case only
  (`dir/Foo.kt` to `dir/foo.kt`, `Dir/` to `dir/`): the same device and inode on Unix, of one link (`is_same_entry`),
  with no git process and no read of `core.ignoreCase`. git's own check (`icase_exists`) takes that file by its stat
  data in the index it merges, the small index too.
- **Paths as bytes.** The paths of `diff-tree -z`, `diff-index -z`, `status -z` and `merge-tree -z` stay bytes as git
  stores them, untrimmed: they name the index entries (`:<path>` of `cat-file -Z`), the files on disk and the input of
  `hash-object --stdin-paths`, so a path that is not UTF-8 (Latin-1 on Linux) still names its entry. Only the
  reported paths are text, with U+FFFD for the bytes that are not UTF-8; such a likely conflicting file is listed
  without commits, because a pathspec argument must be UTF-8.
- **Order and rollback.** The branch moves before the files, with a CAS on H: if a commit landed meanwhile, the move
  fails and nothing was written. `read-tree` checks every path again before it writes any file, so a file changed
  between the dry run and step 10 fails it with nothing written; the branch then moves back with a second CAS
  transaction and the update reports "Files changed during the update; nothing was changed". The index lock of
  another process is waited for, before the move and at `read-tree`, and an ownerless one removed
  ([Index lock](#index-lock)); one that stays 30 s moves the branch back as `locked`. In an index file of 16 MB or more
  the `read-tree` merges an index of the paths the update changes ([The files of a move](#the-files-of-a-move)), under
  the index lock that the move takes before the branch moves: a lock that stays answers `locked` with nothing moved.
- **Already upstream.** `replay` drops a local commit that becomes empty, e.g. one merged upstream from a pull request.
  The result reports it: `rev-list --count N ^U` replayed against `rev-list --count HEAD ^U ^<previous tips>` local.
  `brd update` names each in `dropped` with `proof: empty`: the commits of the landed report that the pairing did not
  leave out, read with no process more, with the baseline commit the report names (a squash, below) as `upstream`.
  **Landed commits left out.** Before the replay, the check pairs each local commit L with the upstream commit T of
  its key (author email, author time, subject without the `(prefix)`; `LandedLookup::ByKey`,
  `landed_pairing::pair_twins`), and keeps the result as the `ReplayPlan` of the plan, which a resolve session replays.
  A proven twin is left out of the replay, as `git rebase` leaves out a commit of the same patch id: `git replay` drops
  a commit only when it becomes empty, and the merge of a twin onto an upstream that changed the lines around it can be
  clean and add its lines a second time (a block that the commit repeats, whose older copy the upstream changed). The
  pairing is a ladder of proofs, one to one: each upstream commit proves at most one local commit, the oldest first,
  and merge commits never pair.
  1. `patch_id`: one `diff-tree --stdin -p` and one `patch-id --stable` of the pairs, as `git rebase` compares.
  2. `replayed`: one `merge-tree --write-tree --stdin` of the lines `L^ -- T^ L` for all pairs and one `rev-parse` of
     their `T^{tree}`: T is L cherry-picked onto its own parent when the merge writes T's tree. Each pair is compared
     against its own parent, so twins that landed in another order prove each other's context.
  3. `changed_lines`: the pairs whose cherry-pick conflicts on its context. One `diff-tree --stdin -p -U0` with one
     `patch-id --verbatim`, and one `diff-tree --stdin -r -z --raw --numstat`: the same changed lines, and the same
     paths, statuses and modes, with the same new object of each binary file (`-` counts) and gitlink.

  No process without twins. Then, before the replay too, the local commits that no twin proves are paired with the
  upstream commits of their authors that no twin took, by the same patch id under another key (an upstream that
  reworded them, landed them at another author time, or squashed a pull request of one commit;
  `with_same_patch_by_authors`, the two make `pair_before_replay`). As git compares, the sets of changed paths come
  first: one `diff-tree --stdin -r -z --name-only --no-renames` of both sides, then one `diff-tree --stdin -p` and one
  `patch-id --stable` only for the commits whose set the other side has. The upstream commits are those the landed
  report reads anyway (`--author=<email>`); on the IntelliJ monorepo the set of paths of the 117 commits of one author
  in a day cost 0.09 s, of 731 in a week 0.17 s, of 2806 in three weeks 0.6–0.7 s (2026-10-29, load 50).

  When the replay conflicts, the pairing adds the local commits of the same patch id by other authors once
  (`with_patch_identical`): one `rev-list --cherry-mark --no-merges U...H`, then one `diff-tree --stdin -p` and one
  `patch-id --stable` of the marked commits that no proof took. Only then: the walk computes the patch ids of every
  upstream commit since the merge base, 1.5–5 s over a day of the monorepo (1500 commits) and 10–17 s over three
  weeks (20,000), and the paths of the local commits as its pathspec still leave 7.5 s for 50 paths. A copy by another
  author whose merge is clean therefore replays, as a change the upstream has without any proof does.

  Then the candidates by changed lines (`landed_by_lines`), for a pull request that GitHub squashed into one commit
  authored at the merge (` (#N)` after its title: no key) after a later commit rewrote the lines of an earlier one, so
  that no local commit alone has its patch. The targets are the upstream commit of each candidate by key that a later
  commit may complete (its unit is in every set of it), then each upstream commit of the local authors that nothing
  took, oldest first. A local commit that nothing took may join a set if it has the target's author and its paths meet
  the target's, and a target is read only if those paths cover its own (the sets of paths of the pairing before the
  replay, no process); then one `diff-tree --stdin -p -U0 --full-index` of them all, none without such a target. In
  memory, the set is the one smallest whose changed lines, summed in order (a later mode change composed with an earlier
  one, the last version of a binary file), equal the target's both ways, among the commits that change a line of the
  target or of another such commit, at most 16 in every subset (past that only those within the target's paths, past
  that again only all of them at once); two of one size make none. The set is one candidate (`CandidateBy::
  ChangedLines`, `landed_with` the commits after the first).

  Last, the candidates by pull request (`landed_by_pull_request`), for a squash with an edit of the review of its own or
  of the noreply address of the user, whose lines no set sums to or whose author the pairing never reads. Only when a
  local commit is left that nothing took, the caller's merged pull requests are asked once, since the oldest author time
  of those (`MergedPullRequests::merged_since`, `LandedLookup::WithPullRequests`; no IO in the check, and before the
  lock): the app the listing of its session (the 50 most recently updated pull requests of the user; a sync those of the
  last listing until its check asks them, `SessionMergedPullRequests`, so a listing that came while it replayed is the
  one it pairs with, and a listing with others after the check asked syncs again), `brd update` and
  its `--dry-run` one search of GitHub of the user's pull requests merged since a day before that time
  (`bd_core::merged_pull_requests`, `remote_facts::merged_pull_requests`; once per command, none inside a runtime, whose
  block on the runtime of the command would panic), so the two may find other pull requests; signed out or a failure
  is no answer. A pull request counts by its merge commit
  (`mergeCommit`): nothing took it, no local commit is it, it is among the upstream commits the pairing read, else in one
  `log --no-merges --fixed-strings --author=<email> B..U` of the authors of the other merge commits, and no local commit
  has its key (a rebase merge, which the keys pair). Then one `rev-list --ignore-missing <heads> ^U` with the parents
  reads what each head pushed (a head the repository lacks pushed nothing), walked in memory per head: the local
  commits nothing took among them, by id, key or mapping note, are one candidate of its merge commit
  (`CandidateBy::PullRequest(n)`), a commit going to the pull request merged first. The check keeps what it asked
  (`MergedAsk`: the time and the revision of the answer, a hash of its content): a cached preview, and the cached
  conflict an apply takes, holds only while the same question gets the same answer, and the landing cache of the
  preview is keyed by it too.

  A pair that no rung proves is a candidate: the key alone is no proof (an amend after the push, a robot that folded
  its fixups in, an independent fix of the same lines), nor equal changed lines. The proven commits are left out as a
  drop does, one `replay` per run of kept commits, the first run `<d_1>^ ^U ^<previous tips>` onto U. If that still
  conflicts, the candidates with the commits they landed with, then the candidates by key alone with those by changed
  lines and by pull request whole, are left out too. Such a set counts only if each candidate keeps its change: one `merge-tree --stdin` of
  the lines `C^ -- <result> <last>` and `C^ -- U <last>`, where `last` is the last commit C landed with (or C), and one
  `rev-parse` of both trees; the merge into the result gives the result's tree, or the replay leaves out the whole unit
  and the merge into U gives U's tree, so the commits replayed after it (a local commit that rewrote the squashed line
  again) build on it there. A set one of whose candidates fails is replayed once more without that one. So the proven
  drops and the other local commits never take part in the check, a fixup made after the push keeps its candidate's set
  out, and an amended candidate does not keep the others in. Where commits of other branches sit between the commits of
  a set, `C^..last` holds them too: the check may fail then, and loses nothing. A robot that autosquashes pushes the target
  with its fixups folded in; the target alone then adds other content than the upstream has, and a plain replay
  conflicts. The candidates are tried only after a conflict, so a clean update costs only the pairing before its
  replay.

  Which commits landed, and where, takes three read-only `log` processes (the preview's are cached with its replay):
  the local commits (`HEAD ^U ^<previous tips>`) and the upstream commits since the merge base by the authors of the
  local commits (`--fixed-strings --author=<email>`, so a monorepo upstream stays small), which the pairing of the
  check reads before its replay and hands to the landing (`LandedReads`), and the ones that stay (`N ^U`). None when the upstream has nothing since the merge base (up to date): no upstream commit can
  carry a local one. A commit the replay left out landed as the upstream commit of its proof, also when the upstream
  reworded it (one `log --no-walk` for such commits by other authors). A commit the replay left empty without a key,
  a proof or a candidate (a pull request squashed by GitHub, whose replay onto the squash is clean) landed as the
  squash its changed lines sum to (`landed_by_lines::squashes_of_gone`): the targets are the upstream commits of the
  gone commits' authors that nothing names (no proof, no candidate, no key of a local commit, also of one that stays),
  the sets hold only gone commits, and a set is named only when no set of another target shares a commit with it (the
  upstream made a change, reverted it and made it again: no name); then a fixup of a commit just named takes its squash.
  One `diff-tree -p -U0` when the paths of a target are covered, on the sets of paths the pairing before the replay read;
  a session finish reads them first (one `diff-tree --name-only`) and leaves out the commits the user dropped
  (`--drop-empty`). No process without gone commits or without a target. See "Landed commits" in
  [Integration Detection](integration-detection.md); the report is
  `branch-deck/landed.json` in the worktree's git directory, written through a temporary file and a rename, never git
  state.
- **Metadata.** The replayed commits keep their author; the committer is the current user, as with any content rewrite.
- **The check inside sync** (`CheckPurpose::Preview`) runs steps 0, 1 and 3 to 6 against the last fetched tracking
  ref, and a cheaper form of steps 7 and 8. It starts as soon as the sync knows the baseline, beside the commit
  grouping and the branch rebuilds, and sends `SyncEvent::BaselineStatus` whenever it is done; its duration is logged.
  A failed check (a rebase in progress, a detached HEAD) is reported in the event, never as a sync error. `fetched_at`
  is the time git last wrote `FETCH_HEAD` (a fetch elsewhere); the app keeps the time of its own fetch.

  The preview differs from the check before an update so that a sync on every window focus stays cheap in a monorepo
  with a huge index; its cost grows with the paths the update changes, not with the index:
  - **No index copy, no full refresh, no dry run.** The paths come from the raw `diff-tree -r -z --no-renames H N`
    (mode and blob in H). An added path is blocked by anything on disk there (step 8). A changed or deleted path is
    blocked if its index entry differs from H (staged: one `cat-file --batch-check='%(objectname) %(objectsize)' -Z` of
    `:<path>`, a binary search per path) or if its file differs from H's blob (`hash-object --stdin-paths`, with the
    clean filters; a symlink by the id of its target, `blob <length>\0<target>` hashed in-process with the algorithm of
    the repository, `commit_utils::blob_id`). A file whose filtered id differs, but whose length is the size of the
    blob of its index entry, is compared as it is too: the id of its bytes without the filters
    (`commit_utils::file_blob_id`, what `hash-object --no-filters` gives, hashed in-process in chunks). Equal to H's
    blob, it does not block only where git keeps such bytes (`crlf::conversions`, one `check-attr` of these files): the
    safer autocrlf of `convert.c`, which adds a file whose blob holds CRLF as it is when its conversion is `auto`
    (`text=auto`, the old `crlf=auto`, or none of `text`, `crlf` and `eol`, which leaves it to `core.autocrlf`) or none
    (`-text`, `-crlf`), though `hash-object`, which reads no index, normalizes it. So a blob committed with CRLF under
    `text=auto eol=lf` is no local change, and `brd update` asks the user nothing about it. Under `text`, `text=input`,
    the old `crlf` or `crlf=input` (which git reads where `text` is unspecified), or an `eol` without `text=auto`, git
    converts the bytes and shows the same file as ` M` at once; the preview blocks it, as the exact check does. The
    same `cat-file` reads `:<dir>/.gitattributes` of each directory of a changed path: a file under one that the index
    has and the working tree lacks (deleted, or a link, which git does not follow there) blocks, as git reads the
    attributes of its index blob and `hash-object` none. Comparing content, a file that was only touched does not
    block, and the index is never written.
    `status`, `diff-files` and `diff-index` take no `--pathspec-from-file`, and as arguments thousands of pathspecs
    are matched against every index entry: `status` with 2,105 pathspecs took 5–12 s on a 50k-file index.
  - **Cache.** Per repository, in memory: the replay outcome (conflict, or the new tip and the changed paths) keyed by
    H, U and the excluded previous tips, and a probe of the local state. The probe keeps the index blobs for one
    index file (git writes a new file, a new inode, on every change) and, per hashed file, its stat data, when it was
    hashed, under which attribute sources (the `.gitattributes` of each directory of its path as a regular file,
    `info/attributes` of the shared git directory, the global file and the system file of the git binary), its blobs
    (with the filters, and as it is once read) and whether git keeps it as it is; it answers only while the stamps of
    the file and of those sources stay, and like git's racy check only when neither changed in the 2 s before the hash:
    a change of the attributes, the file untouched, is seen as git sees it. The global file is `core.attributesFile` of
    the `ConfigSnapshot` the sync (or `brd update`) read, placed as git places it (a relative path from the root of the
    worktree, `~/` from the home), else `$XDG_CONFIG_HOME/git/attributes` or `~/.config/git/attributes`
    (`update_branch::with_attribute_files`, a fact of the executor); the system file is `git var GIT_ATTR_SYSTEM`,
    asked once per process and git outside the count, as `git version` is (`GitCommandExecutor::system_attributes`).
    A caller without them, or a value the preview can't place (`~user/`, `%(prefix)/`, a key without a value), keeps
    no answer of the probe for a later check. An unchanged state therefore costs no replay, no `cat-file` and no `hash-object`, only an `lstat` per
    changed path; after a fetch only the newly changed paths are read.
  - Its replay sets `GIT_COMMITTER_DATE=@0 +0000`, so a replay after a cache miss writes the same objects again; such
    a plan can't be applied.
  - **A conflict is shared with the update.** Whether the replay conflicts, and its files and commits, don't depend on
    the committer date. So the exact check takes a cached conflict of the same H, U and previous tips instead of
    replaying, and writes its own conflict to the cache: the click on Update after the sync that found the conflict,
    and the sync after a conflicting click, cost no replay (in a monorepo, hundreds of local commits replay for
    seconds). A clean outcome is never shared: its commits must carry the real committer date.
  - **Bounded.** A conflict reports the first 50 files of its first conflict (51 rather than one left out, as every
    cut list: `list_cut::kept`), the ones its commits are attributed to
    (each a pathspec, and Windows limits a command line to 32K characters), and counts all (`file_count`); a block
    reports the first 100 paths and counts all (`path_count`). The event of every sync carries the state, so a conflict
    in thousands of files costs the app and `brd` a list of 50, not thousands of paths and file lists per commit.
  - It leans to blocked where the two can differ: a sparse checkout (a missing file then doesn't block), an
    executable bit with `core.fileMode=false`, a symlink, a path with a newline, and a file that holds H's blob as it
    is under `ident`, a `filter` driver or a `working-tree-encoding`, whose conversion the preview does not model
    (`git add` keeps the CRLF of a blob beside `ident`, and the preview blocks it all the same). A directory that the update replaces
    by a file, or the reverse, is checked by the update's dry run only. The update always runs the exact check
    (`CheckPurpose::Apply`) after its fetch.

**Undo of an update** (`brd undo update:<H>..<N>`, `undo_update_core`). The move back from N to H, with the files
following; steps 1 to 3 run before the repository lock, which holds only the witness (one `for-each-ref` of HEAD, its
branch and the mark of an interrupted move: a mark there lets those files follow first, then steps 1 to 3 run under
the lock) and step 4 (`lock_checked_undo`, `the_undo_of_an_update_locks_only_the_witness_and_the_move`); step 5 after
the release:

1. The guards of step 0, and HEAD must be N (`HeadMoved` otherwise, `undo_stale` in brd: a commit on top, another
   update or a switch can't be undone this way, and a retry can't change that).
2. The last entry of the branch's reflog must be `branch-deck: update project` to N
   (`log -g -n2 --format=%H%x00%gs refs/heads/<b>`), with the value before it at H (`rev-parse refs/heads/<b>@{1}`,
   which also reads the old value of a reflog the update started). So a token can't move the branch to any other
   commit, and only the last update can be undone. When HEAD is at H and the last two entries are
   `branch-deck: undo update` to H and the update to N, the undo is done already: `already_undone`, no error, so a
   repeated undo (a timed-out call that did succeed) is harmless.
3. Steps 7 and 8 with the trees swapped (`check_update_undo`, the same `blocking_paths`): the dry run of
   `read-tree -m -u N^{tree} H^{tree}` on a copy of the index refuses every path changed since the update, and an
   ignored file where the undo brings a file back (one that the update deleted) blocks it too. A block is
   `UndoBlocked{paths}`, `uncommitted_overlap` in bd.
4. Steps 9 and 10 with `update HEAD H N`, `branch-deck: undo update`, and the same rollback. Only
   `check_update_undo` builds the `UpdateUndo` that `apply_update_undo` applies: its fields are private and the
   reflog message is fixed, so no other crate can move HEAD to another commit through the exemption.
5. The landed report goes back to the one from before the update: `record_update` keeps it as `previous` in
   `branch-deck/landed.json`, and a sync drops it when it finds the branch elsewhere.

**Residual risk.** `read-tree -u` validates every path before it writes the first file, but writing can still fail
midway, e.g. when a smudge filter (Git LFS) fails or the disk fills up. The branch then moves back to H, and the files
already written show up as uncommitted changes that bring in the upstream's version; `git status` and the reflog
(`branch-deck: update project`) show what happened. Submodules are not updated (`--no-recurse-submodules`); a
changed gitlink shows as a modified submodule until the user updates it.

**Interrupted files.** A process killed between the move (step 9) and the files (step 10), e.g. by an agent harness at
its timeout on a monorepo index, leaves HEAD at N and the index and the files at H; no rollback runs. The move creates
the mark `refs/branch-deck/update-pending/<worktree id>` at H in its transaction (the undo: at N), and step 10 deletes
it, so the state is never silent. Every later update and the app's Update Project starts with the mark, under the
lock (step 2c); a later move whose files follow (an unapply, a reapply, a pick, an undo) reads it in its witness under
the lock and lets those files follow before it computes once more there (`lock_prepared_move`). When the last reflog entry of the branch is that move from the mark's commit to HEAD, the files follow
through the same guarded update, or only the mark goes when the index already has the new side. A local change in the
way refuses it, and the branch moves back with the mark deleted. When the branch moved since, the result is
`finish_pending`, which names `git update-ref -d <mark> <commit>` and changes nothing. `brd update --status` prints the
mark as `pending_update`.

Code: `crates/git-ops/src/update_branch.rs` (check, apply, the undo check, and the moves of a resolve finish),
`crates/git-ops/src/paths.rs` (the changed paths of two trees, the commits that change the likely conflicting files),
`crates/git-ops/src/worktree_update.rs` (the exempt `read-tree -u`), `crates/sync-core/src/baseline.rs` (upstream, fetch, the check inside
sync), `crates/update-core/src/update_project.rs` (lock, update, undo), `crates/bd-update/src/update_command.rs` (`brd update`, `brd undo update:`).

**Onto a local branch** (`UpdateOptions::onto`: `brd lease follow`, and `brd lease pick` after its pick conflicted,
both through `update_lease_onto`): the lease is updated onto the branch it was cut from, `refs/heads/<home>` in place of the tracking ref (`UpstreamRef::local`).
Step 1 and step 2 are skipped (a `show-ref --verify` that the branch exists instead), step 0 accepts a detached
HEAD, which the check names `HEAD` (`HeadRef::of`, git refuses a branch of that name) and step 9 moves with
`option no-deref`, as the follow of a pick does. Step 4 reads the fork point with `branch_fork_point`, the fork point
of `brd pick`, which sees through a pick that rolled back or was undone in the branch's reflog. No landed report is
written, at the apply or at the finish of a session (`SessionState::local_upstream`): what the local branch has did
not reach the baseline by this update. `brd undo update:` of a detached HEAD checks the reflog of `HEAD`. In a lease a
plain `brd update` is refused (`lease_follows_home`): onto a baseline newer than the home branch it would make the
next pick refuse the lease (`source_on_newer_baseline`); its `next_steps` is `brd lease follow`, which lands nothing
and writes nothing in the home checkout: the way to bring unlanded commits onto the tip without a `git rebase`. A `brd lease return` refuses while the slot's session ref
exists (one `show-ref`), because the next lease of the slot, the same worktree id, would find it.

#### Resolve session

An update that conflicts starts a resolve session in `brd update` (spec: [brd update](../../openspec/specs/cli/update/spec.md)).
The app's Update Project starts none. The session replays the local commits outside the working tree, one round per
conflicting commit. The agent resolves a round in copies of the files, and `brd update --continue` commits the round.
Only the finish moves the branch, and the files follow through the guarded update of "Update project". Code:
`crates/git-ops/src/update_resolve.rs` (the state and the engine), `crates/git-ops/src/resolve_check.rs` (the checks),
`crates/git-ops/src/merge_tree_output.rs` (the `-z` parser, shared with the sync's cherry-pick),
`crates/update-core/src/resolve_session.rs` (the lock and the output), `crates/update-core/src/resolve_copies.rs` (the
copies), `crates/bd-update/src/update_command.rs`. The start holds the repository lock only for the witness, the state
with the session ref and the copies (`the_start_of_a_resolve_session_locks_only_the_witness_and_its_write`): a regroup
of another process runs while the start searches and replays
(`a_regroup_during_the_first_conflict_search_of_a_resolve_session_is_done_and_the_session_opens_on_it`), and the
session opens on the HEAD it left. `--continue` and `--abort` hold it from their first read.

On `unsupported_conflict`, `update-core::resolve_session::unapply_branch_suggestion` reads the commit subject and
grouping inputs, then suggests `brd unapply <branch>` only when `sync_core::unapply_branch_core` accepts its dry run;
`bd-update` only formats that result.

**State in git.** All state of a session is in git; only the copies are files.

- The session ref is `refs/branch-deck/resolve/<worktree id>`: `main` for the main worktree, else the name of the
  linked worktree. It is a shared ref, not a `refs/worktree/` ref: a probe showed that a `gc --prune=now` in another
  worktree prunes the objects of a `refs/worktree/` ref, because the gc of one worktree does not see the per-worktree
  refs of another.
- The ref points at a state commit. Its tree holds `state.json` (version 4 since a round can be a lost-bindings round:
  `RoundConflict::lost_bindings`, `ConflictKind::LostBinding`, `Resolution::fixup`; version 3 gave a `rename_rename`
  file the commit-side path as well as `path` and `renamed_from`;
  the only file that readers parse, its `version` first, so a brd of another version refuses it by that number),
  `round/merge` (a `040000` entry of the round's merge tree, which keeps the `edit` copies rebuildable) and
  `round/{before,onto,commit}/<path>` (the stage blobs, by id; for rename/rename, the onto and commit entries hold
  their original side blobs, not merge-ort's merged stage blobs). Its parents are the previous state, the replayed tip
  and HEAD as the session knows it. The tip keeps the replayed commits reachable, and HEAD keeps the original local
  commits reachable, which `--status --materialize` needs. Reachability goes through commit parents only, never a
  gitlink, so every git command, a gc included, follows it.
- `state.json` records the worktree's git dir, the branch, the upstream, the merge base, the upstream tip, the
  excluded upstream tips, the local commits, how many are replayed, the tip, the round, the status, the open round
  (the commit, the tip it replays onto, the merge tree, the conflicting files with their stages), the resolutions so
  far, and the fixed committer. State commits have that committer too, so `var GIT_COMMITTER_IDENT` runs only at the
  start.
- Every step moves the ref with compare-and-swap. `--continue --round <n>` refuses another round (`round_moved`, exit
  2, not retryable: `brd update` prints the open round).
- The states are `resolving` (a round is open), `ready` (every commit is replayed, the finish is next), `applying`
  (the finish started, the branch has not moved) and `applied` (the branch moved, the files may not have followed).

**Binding.** A session belongs to one worktree and one branch, and keeps the upstream tip it started with; it never
fetches. There is one session per worktree, so no id is needed, and `brd update` with a session open prints the open
round again (no fetch, nothing changed) and writes its missing copies. `brd update` knows whether one is open from the
`rev-parse` of the directories at the entry of the command, which lists the session refs too
(`--symbolic-full-name --glob=refs/branch-deck/resolve/*`, `revs::repository_dirs_listing`): without the ref of its
worktree no process reads a session; with it one `cat-file --batch` of HEAD, the ref and its `state.json`, which a
session that closed since answers none. A session that opens after the listing is the race of a read right before the
update, as it was: its start writes the session ref by a create (CAS), so a second start fails and changes nothing.
Before every step:

- the git dir of the worktree must be the one in `state.json`; otherwise the session is `session_stale`, with
  `brd update --abort --worktree <id>` as the way out. In another worktree, `--continue` finds no session of its own
  (`no_session`);
- the guards of step 0 run, and HEAD must be on the session's branch;
- HEAD must contain the session's HEAD. Peers' commits on top of it (`merge-base --is-ancestor`, no merges) join the
  local commits and are replayed as more rounds, usually clean. A rewritten HEAD (exit 1 of `--is-ancestor`) is
  `session_stale` (exit 4, not retryable); the session stays for `--abort`. Any other exit (an object git can't read)
  is an error with git's message, never taken for a rewrite; so is the check of the crash recovery that the branch
  still contains the tip.

`--status` lists every session of the repository with one `for-each-ref` and one `cat-file --batch`; a session whose
git dir is gone is `orphaned`, and `--abort --worktree <id>` removes it. The session of a worktree that still exists
needs `--force` too; an id is letters, digits, `.`, `_` and `-` only.

**The engine.**

| Step | Command |
|---|---|
| Start | the check of "Update project" conflicted before the lock, and the session replays its `ReplayPlan`: the local commits without the proven ones, in runs, and the candidates; `for-each-ref` sweeps stale temporary refs (also at `--abort` and in a recovery), `var GIT_COMMITTER_IDENT` (the fixed committer). Everything up to the state runs before the lock, on the HEAD and the upstream of the check (`prepare_session_start`, a `PreparedStart`); under it the mark and the witness of the update (`recheck_update`), then the state and the copies (`PreparedStart::start`); a witness that missed releases the lock, checks and opens the round once more without it and takes the lock for the witness again. The view of the round is read after the release |
| Find the conflict | at the start, the first conflict of the check: one `replay` per run of the commits before it, and its round opens without a search (a commit before it that the words resolve conflicts on the way and is searched). After a resolution, one `replay` per run of the rest, and in the first that conflicts a binary search over the prefixes `<last> ^<first>^` with `replay --onto=<tip>`, each probe from the longest clean prefix: `replay` stops at the first conflict, so ⌈log₂ n⌉ replays find it |
| Resolve by words | with `branchdeck.resolveByWords` on, the merge of the round (below) resolved by words: one `check-attr`, one `cat-file --batch` and one `fast-import`; a resolved commit is a round that resolves itself, and the search goes on after it; a generated file never resolves ("Resolve by words") |
| Open a round | `-c merge.conflictStyle=zdiff3 merge-tree --write-tree -z --merge-base <c>^ <tip> <c>`, parsed as bytes: the stages and the messages; one `cat-file --batch -Z` of the commit, the merge result per path (`<merge tree>:<path>`), the stage blobs and the original side blobs of rename/rename pairs, which also writes the copies; one `check-attr` of the attributes that mark a generated file (`linguist-generated`, `-diff`) for the paths their name does not call generated: why each file is generated (`generated_by` of the file in `state.json`, `git_ops::generated::generated_of`: its name, its attributes, the header of a stage blob) |
| The copies | one `log -1 --patch-with-stat` for `commit.patch`, one `log` of the upstream commits of the files, and the check of every sync for `blocked_paths` (two `diff-tree`, `rev-parse --git-path index`, `cat-file --batch-check -Z`, `hash-object --stdin-paths`) |
| The state | one `fast-import` of the state commit on a temporary ref, one `update-ref --stdin` (create or CAS, the temporary ref deleted) |
| `--continue` | one `cat-file --batch` of HEAD and the session, the guards (2); one `cat-file --batch -Z` of the round's objects for the checks; one `fast-import` writes the resolved commit (`M 040000 <merge tree> ""`, then `M`/`D` per path, author and message of `c`, the fixed committer) and `ls`s its tree and its parent's; one `replay` of the rest, a binary search only when it exits with 1; then the next round as above, or the finish |
| Before the finish | every replayed session, at its start too: the lost bindings of its copies `<tip> ^U` against the local commits (`LostBindingRule::replayed`, the rule of step 6b of "Update project": one `log`, a `cat-file --batch` only for a file both change from other blobs), but the names a round kept; a finding opens the lost-bindings round of the first local commit with one instead of the finish: one `cat-file --batch-check` of the ids and modes of its files at the tip, before and in the copy, and one `cat-file --batch -Z` of its objects |

Measured on a middle round of a fixture with three local commits, `--continue` runs 20 git processes after the 3 of
brd's own start: 2 replays, 5 for `blocked_paths`, 1 `merge-tree`, 2 `cat-file -Z`, 2 `fast-import`, 1 `update-ref`, 2
`log`, 2 guards, the lock and the session read; a round that opens reads the attributes of a generated file too (one
`check-attr` more). The plan's estimate of about 9 plus the replays is not reached; the check for `blocked_paths` is
the largest share.

- **Lost-bindings round.** Every commit is replayed and git merged them, but the copy of a local commit removes the
  binding of a name its file at the tip still uses (the rule above): the build would fail, the incident of robot
  1137287182. The round (`RoundConflict::lost_bindings`, its files `ConflictKind::LostBinding`) is of that local
  commit on the tip: `edit` is the file at the tip without markers, `before` the file before the copy, `commit` the
  copy's. It opens at the start when the check's clean replay lost bindings (no replay again, `state.tip` is the tip of
  the check) and before every finish otherwise, so in the incident the round of git comes first and the lost-bindings
  round of the same commit after it. The agent edits anywhere in these files: no `resolution_outside_conflict`, no
  takes, deletes or `--landed`. `--continue` reads the round's objects as any round, summarizes each edit in process
  (`LostBindingRule::left_in_edit`, `trial_check::lost_bindings::lost_names_in_edit`) and refuses a name of the round
  the edit still leaves unbound as `lost_binding` (exit 4), nothing written; `--keep-name <name>` keeps one on the
  user's word (`FixupResolution::kept`, in the note and `verify.kept_names`), and no later finish names it again. The
  edits become one new commit `fixup! <subject of the local commit>` on top of the tip, by the session's committer as
  author and committer (one `fast-import`); the replayed commits stay as they are, and the finish names `brd fold` in
  `next`. No file changed and every name kept: no commit. The finish asks the rule again: the tip binds the names now,
  so the finding is gone and the session finishes (one `log` more than a finish without the rule:
  `the_fixup_of_a_lost_bindings_round_finishes_the_update` of `process_budget_test.rs`). The note of the fixup commit
  lists its lost bindings and kept names.
- **Fixed committer.** Every commit the session writes, by `replay` (`GIT_COMMITTER_NAME`, `_EMAIL`, `_DATE`) and by
  `fast-import`, has the committer and the date of the session start. So the same input gives the same ids: a rerun
  after a failed step writes the same objects, and `--continue --dry-run` reports the id that `--continue` writes.
  This is a stated deviation from invariant 5, where a content rewrite gets the current time.
- **An empty result.** When the resolved tree equals its parent's (the `ls` of the same `fast-import`), the round is
  `empty_resolution` (exit 2, `ask_user`), and nothing moves. `--allow-empty` keeps the empty commit; `--drop-empty
  <commit>`, with the round's commit, drops it: no `resolved` id and no note, `proof: user` in `dropped`. It is in the
  landed report only when it is a commit of a candidate (`landed_candidates`, by key or by changed lines): the user took
  the upstream's side. The message of a round with a twin names `--landed` instead.
- **Supported types.** A round supports `CONFLICT (contents)` of text (also `CONFLICT (add/add)`, a content conflict
  without `before`), `CONFLICT (modify/delete)`, `CONFLICT (rename/delete)` (the stages are at the new path; the message
  gives the old one, so `--take` and `--delete` take either), and rename/rename 1→2. The latter is one file: `path` is
  the onto name, `commit_path` is the commit name and `renamed_from` is the base name; the stage 1/2/3 entries provide
  the base/onto/commit blobs, except that merge-ort's stage 2/3 ids are replaced with the original side blobs read in one
  batch. Its `--take` and `--delete` accept any of the three names: taking a side keeps that side's name and deletes the
  other new name, and delete removes both. `--rename-to <path> <new-path>` accepts any pair name and writes the checked
  `edit` copy under the new path, deleting both new names unless either is the destination. An unchanged edit is valid;
  without a take, delete or `--rename-to`, the file is `missing_resolution` because brd never guesses its name. The new
  path must be valid, free in the result tree other than the pair's two new names, and not overlap another conflicting
  file; an edit with blocks has the same checks as a content file. When written under a new name, `renamed_to` is in the
  resolution and note, and `verify.paths` names the result. If any pair path also appears in another unsupported
  message, the whole round is refused. These types support regular files (`100644`, `100755`). The mode is merged as git does: the side that changed it wins, and
  only two different modes on both sides are `distinct modes`. Any other conflict type of the `-z` messages (binary,
  file/directory, other rename shapes, distinct modes), a symlink (`120000`) or a gitlink (`160000`) stage, an invalid
  path, and a content file whose merge result has no block of brd's labels refuse the whole round with
  `unsupported_conflict`, with each path and type. A file/directory conflict names its moved side file (`df~<id>`) too.
  An unsupported rename/rename message also lists `from → onto / commit` and the structured `rename_pairs`. At the start
  no session is created. Every refusal names the round and its commit (id and subject); it suggests `brd update --abort`,
  then `brd unapply <branch>` only when that branch's dry run succeeds, and otherwise asks the user. A refused
  `--continue` says that the round stays open and the copies keep the agent's edits.
- **Landed commits.** The session takes the local commits that the check proved landed from its `ReplayPlan` and
  pairs nothing again ("Landed commits left out" of "Update project"). A proven commit is left out of the replay, as
  `git rebase` leaves out a commit of the same patch id (in `dropped`, with its upstream commit and its proof):
  the proof holds also when the upstream changed the lines further and a replay would conflict. The other local
  commits form runs of consecutive commits (`run_starts`): each replay covers one run, and the binary search runs
  inside the first run that conflicts. A candidate, which the landed detection finds by its author, author time and
  subject, or after a conflict by the changed lines of its set, is never left out: neither is a proof. The session
  keeps each candidate with its upstream commit, the commits it landed with and what pairs it (`landed_candidates`;
  `state.json` version 5, which reads version 4 and its `fixups`).
- **The round of a twin.** The round of a candidate, or of a commit it landed with, prints `session.commit.landed_as`: the
  upstream commit with its subject and the interdiff of the two (`interdiffs` of `landed_pairing.rs`). One `diff-tree
  --stdin -p -U0 --full-index` gives the changed lines of both sides; the candidate and its fixups are summed in order,
  so a line that a fixup takes back cancels, and the sides are compared as multisets per path: `local_only` is what a
  drop of the commit loses, `upstream_only` what the upstream changed beside it (a fixup that the robot folded in). A
  mode change is `mode <old> <new>`, a binary file `binary <blob>`; summed, a later mode change composes with an earlier
  one and a later binary version replaces an earlier one. No `log -S`: only the two patches. A candidate by changed lines
  has no `local_only` by its pairing, but equal lines say nothing of their place: its view and `--landed` also merge its
  change into the upstream (`units_already_in`: one `merge-tree` and one `rev-parse`), and when the upstream rewrote or
  took back the squashed lines since, the round asks the user as for `local_only`.
  `session.next` is `--continue --round <n> --landed <commit>`. `--landed` takes `onto` for every conflicting file,
  writes the resolved commit as any round, and drops it when its tree equals its parent's (`landed_not_empty` with the
  paths otherwise). Without `local_only` (and by changed lines with the change in the upstream) it needs no question.
  Otherwise it refuses as `landed_differs` (exit 2, `ask_user`) until `--user` says that the user decided; the resolution
  keeps `local_only` as what the drop lost. `--landed` on a round without a candidate is `not_landed_round`. A drop by
  `--landed` is `proof: landed` in `dropped`, and the landed report finds it as its candidate's upstream commit.
- **The first output.** The output that starts a session (and its repeat by `brd update`, and `--status`) reads the
  details once (`ViewDetail::Full`): `dropped` with the subjects and, from one `diff-tree` of every candidate,
  `session.landed_differs`, the candidates not replayed yet whose `local_only` is not empty, so the agent asks the user
  once about all of them. A round of `--continue` counts the drops only (`dropped_count`) and compares only the twin of
  its own commit.
- **`ask_user`.** An output that needs the user's decision has `ask_user: true` with `reasons`: `blocked_paths` in the
  first output, `landed_differs` in the first output and in the round of a differing twin. So does an error whose code
  waits for the user (`ErrorCode::asks_user`: `uncommitted_overlap`, `empty_resolution`, `landed_differs`). An agent
  asks only then.
- **`dropped`.** One list of the local commits an update dropped, each with its `proof`: `patch_id`, `replayed` or
  `changed_lines` (left out by the pairing), `landed` (`--landed`), `user` (`--drop-empty`) and `empty` (a round that
  the words left without a change, and at the finish or after an update that applies at once the commits that the
  replay dropped as empty: those of the landed report that the list lacks). It replaces the counts
  `dropped_already_upstream` and `dropped_by_resolution` of the output.
- **`verify`.** At exit 0, `verify.paths` names the files to build and test: the paths of the rounds that did not drop
  their commit, with `how` edited, commit, deleted or words, and the files of the commits that an update resolved by
  words. A file taken from `onto` is the upstream's, tested there. The words are in it because nobody saw their merge.
  `verify.regenerate` names the generated files that the upstream changed since the merge base (`base..upstream`) and
  the update changed again, and that the new HEAD keeps, with `generated_by`
  (`git_ops::generated::merged_generated_files`). The update's side is what the local commits change as they replayed
  (`upstream..new head`), so a commit dropped because the upstream proves it has it changes nothing there, and the
  agent is never told to fix up a commit that is gone; a file a round took from `onto` is the upstream's in the new
  HEAD, but the commit changed it, so it is in it too: of a round that kept its commit and of one that the user dropped
  as empty, not of one that dropped its commit as landed, whose change the upstream has. Whatever wrote such a file
  in the new HEAD (git's clean merge, the words, a side taken, an edit, also a file one side deleted), no run of its
  generator did, so it can be stale without a conflict. It runs after the move and the release of the lock, for every
  update of `brd update` that applies, at once or at the finish: two `diff-tree` (none for a fast-forward), and with
  such files one `check-attr --source=<new head>` and one `cat-file --batch` of their texts in the new HEAD for the
  header (the first bytes of a file over 8 MiB); a failure leaves the list out. The app's Update Project reads none of
  it. A generated file that only the upstream changed is not named: the output of the upstream's run of its generator,
  maybe stale where the local commits changed the generator's inputs, which no file tells; in the case of #229 a JSON
  model of the new product, which only the upstream added and which has no header, is not listed, and the run of the
  generator that the table (`plans.bzl`, both sides) names writes it again.
- **A generated file.** Its round names why it is generated (`generated_by`: `name`, `attribute`, or `header` with the
  line that names the generator) and its `hint` says to take a side, never to edit its text, then to run the generator
  after the update and commit what it changed as `fixup! <subject>`; the finish names it in `verify.regenerate`.
- **Blocked paths early.** Each round prints `blocked_paths`: the local changes on the paths that the upstream changed
  since the merge base and that differ between HEAD and the upstream, found with the cheaper check of every sync. The
  agent asks the user about them before it resolves; the finish runs the exact check.

**The checks of a round.** Every conflicting path needs an explicit resolution: an edited `edit` copy, `--take
onto:<path>`, `--take commit:<path>` or `--delete <path>`. A take of a side that has no file deletes it. A missing
copy is `missing_resolution`, never a delete, and so is an unchanged modify/delete copy (the version left in the tree
decides nothing).

- Blocks: brd knows the labels it passed to `merge-tree`, so a block starts with a run of 7 or more `<` and the new
  parent's id, has the base section (`|` and `<commit>^`), the separator of `=` of the same length, and ends with `>`
  and the commit's id. With a rename (on either side, or of a directory), merge-ort adds `:<path>` to each label, the
  path as it is, and the block still counts. So the longer markers of `conflict-marker-size` count, and any other
  marker-like line, e.g. the `=======` under a Markdown setext heading, is text.
- Hard: outside the conflict blocks, an edited content file must be byte for byte the `edit` copy that brd wrote (read
  again from the merge tree, not from disk). The plain runs between the blocks are matched in order, leftmost, and the
  regions between them replace the blocks. A changed plain line is `resolution_outside_conflict`; when only the line
  ends differ (CRLF and LF, or the newline at the end), the message says so. A marker line of brd's labels in a
  replaced region is `unresolved_markers`. Both are exit 2, nothing written. Outside the blocks the merge already holds
  every change of both sides; a change that the commit needs there, or in another file, goes into a `fixup! <subject>`
  commit after the update, and the refusal says so.
- The message of a refusal names the absolute `edit` copy of each path. For leftover markers and a missing resolution,
  one `diff --name-only -z HEAD -- <paths>` also names the paths that changed in the working tree, where brd never
  reads: the commonest mistake of an agent.
- Report only: per file the lines of a side's change (`before` to `onto` for `dropped_upstream_lines`, `before` to
  `commit` for `dropped_commit_lines`) that the result lost, at most 20 per side; also for `--take` and `--delete`. A
  line counts as kept when the result has it as it is, or when one line that replaced a conflict block (of an edit;
  the whole result of a take) has every word that the side added to its nearest `before` line (the largest share of
  words in common). So a lost change of one value (`APP_MODE=test`, a version, a flag) is reported, also when its word
  is in another line of the file, and a rewrite that combines both sides in one line is not. A rule by the share of
  words in common hid such losses, and so did a look at the whole file. The agent shows them to the
  user. An earlier gate that merged the result with the upstream again fired on nearly every correct resolution, and
  is cut.

**The copies (the store rule).** The copies are the only files of a session outside git objects, and all of them can
be rebuilt from the session ref.

- They live in `branch-deck/resolve/` of the worktree's git dir (`state.git_dir`), or in the directory of `--dir`. In
  a slot of the lease pool whose `notes.local` links to the notes of its lease, a session without `--dir` takes
  `resolve/` of those notes as its `--dir` (`resolve_copies::lease_notes_dir`, the path the link resolves to): the
  git dir of a slot is in `.git` of the main checkout, where every edit of a copy by an agent asked the user, while the
  notes are in the pool directory.
  Per round `r<n>/edit/`, `before/`, `onto/` and `commit/`, each file under the flat name `<key>-<basename>`, and
  `r<n>/commit.patch`; `.branch-deck-resolve` marks the directory and names the git dir of its owner. A flat name
  can't reach outside the round directory, can't collide with another file (two paths that differ only in case get
  distinct keys), and needs no directories of the tree. A basename longer than 100 bytes is cut on a character
  boundary and keeps its extension, so the name stays below `NAME_MAX` with the key and the temporary file.
- Tree paths are validated per component by `gix_validate::path::component`: no empty, `.` or `..` component, no `.git`
  in any case or a name NTFS or HFS+ takes for it (`GIT~1`, `.git.`, `.g\u{200c}it`), no NUL, and on Windows no `\`,
  no drive prefix, no `:` stream and no device name (`CON`). Characters a file system may refuse are replaced in the flat name only.
- Bytes are written and read in Rust, as git stores them, without filters. A write goes to a new temporary file that a
  rename puts in place, which replaces a symlink at the target instead of writing through it. A read takes only a
  regular file, and the file it opens must be the one `lstat` saw. Every directory from the git dir (or `--dir`) down
  to the copy must be a real directory: brd neither reads nor deletes through a symlinked directory.
- A new round gets a new directory, so a stale edit never applies to the next round, and the copies of the closed
  round are removed. brd deletes only the file names it wrote, then the directories left empty, only in a directory
  whose marker names its own git dir, and removes the session directory only when it created it.
- `--dir <path>` (for a sandbox that keeps `.git` read only) must be absolute, not a symlink, not inside a worktree
  (the git dir aside), empty or marked for this git dir, and used by no other session (`list_sessions`); a refused
  directory that brd created is removed.

**The finish**, when every commit is replayed (`finish` in `update_resolve.rs`), in four compare-and-swap steps:

1. The exact check of steps 7 and 8 of "Update project" from HEAD to the tip (`blocking_paths`). Local changes there
   are `uncommitted_overlap` with the paths; the state is committed as `ready` then, so no resolution is lost, and a
   later `--continue` only finishes. Without a block, no `ready` state is written: one `fast-import` writes the
   `applying` and the `applied` state commits and the notes commit, each on a temporary ref, and one transaction
   moves the session ref to `applying` and deletes the temporary ref of the last resolved commit.
2. `move_branch_and_files_with` moves the branch as step 9 does: `update HEAD <tip> <head>` (deref), committed only
   while git holds `HEAD.lock` and `symbolic-ref HEAD` is still the branch (`RefTransaction::commit_while`). The same
   transaction moves the session ref to `applied`, moves the notes ref with CAS (or creates it) and deletes the
   temporary refs. The reflog message is `branch-deck: update project`, so `brd undo update:<head>..<tip>` takes the
   finish back.
3. The files follow (step 10). On a failure the branch, the session ref (back to `applying`) and the notes ref move
   back together in one transaction, under the same check.
4. The session ref is deleted with CAS on `applied`, the landed report is written as after an update (its own `log`s
   and sets of paths, without the commits the user dropped), and the copies are removed.

**Crash recovery.** A process killed at a step leaves `applying` or `applied`. The next `--continue` completes it,
except in the last case below:

- `applying` (killed before step 2, or the move refused, e.g. by a `git switch`): nothing moved. The next
  `--continue` runs the finish again, with the peers' commits replayed first.
- `applied`: the index is "left behind" when a path that the update changes still has the old side in the index
  (`cat-file --batch-check -Z` of `:<path>`; no entry for an added path).
  - Not left behind, and the branch still contains the tip (also with peers' commits on top): the files did follow,
    and `--continue` or `--abort` only deletes the session ref.
  - Left behind, and HEAD at the tip: `--continue` runs `files_follow` in `update_branch.rs`, the exact check and the
    guarded update. The local changes it reports are those against the old HEAD (`diff-index`), so brd's own files of
    the old HEAD are not named. On a block or a failure the branch, the session ref and the notes ref move back to
    `applying` together. `--abort` is `finish_pending` here: the branch moved already.
  - Left behind, and HEAD left the tip (a peer committed the old files on top): brd can't finish. `--continue` and
    `--abort` are `finish_pending` (exit 4); the message names `git update-ref -d <session ref> <commit>` and tells
    the agent to look at `git status` with the user.
- Temporary refs that a killed process left (`refs/branch-deck/tmp/<pid>-<nanos>-<n>`) are deleted when they are older
  than an hour, by the time in their name: at the start of a session and in a `--continue` of an `applying` or
  `applied` session.

**The notes.** Each resolved commit gets a note in `refs/notes/branch-deck/resolve`: the session (the worktree and the
start time), the round, the original commit and an outcome per path (`edited`, `onto`, `commit`, `deleted`). The
content is deterministic. The resolution records stay in `state.json` until the finish; only the finish transaction
writes the notes (on a temporary ref, moved with the branch), so `--abort` leaves none. User decision, 2026-10-15
(option a): no brd rewrite carries these notes, so a note is an audit record of one session, valid until the next
rewrite of that commit. A record that survives rewrites needs a store keyed by the landed key (author email, author
time, subject without the prefix), as the issue groups are; that is a follow-up, only if the app shows "resolved by an
agent".

**Residual risk.**

- A later round with an unsupported conflict stops the session: nothing is saved for it, every rerun gives the same
  refusal, and `--abort` drops the earlier rounds too.
- `--continue --dry-run` writes git objects and a temporary ref of its own (`unique_temp_ref`), which it deletes with
  compare-and-swap on the resolved commit; it takes no repository lock, so an agent that checks its resolution in a
  loop never makes Update Project or a rewrite wait. A step whose transaction fails, or whose replay of the rest fails (a later round that can't be
  resolved), deletes its temporary refs (the state's and the resolved commit's) in one more `update-ref --stdin`
  (`discard_temp_refs`); a killed one leaves them to the sweep.
- A peer that commits after the finish moved the branch but before the files followed commits on the index of the old
  HEAD; brd then refuses with `finish_pending`, and the user decides with `git status`.
- `blocked_paths` is the cheaper check of every sync; it can miss a block that the exact check of the finish finds.

#### Reapply

Reapply ([Unapply and Reapply](../../openspec/specs/branch/unapply/spec.md)) puts the commits of an unapplied branch back on top
of the checked out branch, the inverse of "Drop and unapply". Steps 1 to 3 read and compute before the repository
lock (a `--dry-run` takes none); under it only the witness (one `for-each-ref` of HEAD and its branch, the upstream
the pick excludes, the issue groups, the unapplied branch at its tip and the mark of an interrupted move; a ref that
moved, or a mark, runs steps 1 to 3 once more under the lock after the files followed, `lock_prepared_move`) and
step 4 (`a_reapply_and_its_undo_lock_only_the_witness_and_the_move`):

1. One `for-each-ref` of the unapplied branch (its tip, the worktree that has it, which refuses), the baseline and its
   tracking ref, and the start of its own commits (`own_commits_start`: its stack note, else the merge base).
2. The grouping prefix back (`restore_chain_messages`): a virtual commit keeps none, so each commit whose subject
   groups elsewhere by the grouping inputs (one `cat-file --batch`) gets `(<name>) `; one `rev-list`, one
   `cat-file --batch` and, when a message changes, one `fast-import` of the chain on its parents, trees, authors and
   committers byte for byte, on a temporary ref.
3. The check of "Pick" on `<start>..<restored tip>` (`check_pick`, `PickSource::Revisions`): a commit HEAD has by its
   patch is left out, a conflict names its commit and files (`ReapplyConflict`), local changes in the way refuse it
   (`MoveBlocked`), and nothing to pick refuses it (`AlreadyInHead`).
4. The move (`apply_reapply`, through `apply_pick_carrying`, `branch-deck: reapply`): its transaction also deletes the
   unapplied branch (checked against its tip) and the temporary ref; the rollback of files that changed since the dry
   run creates the unapplied branch again.

The copies keep their authors; the committer is the current user, the date as "Pick" sets it. The next sync builds the
virtual branch from them. The undo (`reapply:<previous head>..<new head>:<tip>:<unapplied branch>`) is the undo of a
move (`check_reapply_undo`, `branch-deck: undo reapply`), whose transaction creates the unapplied branch at its tip again.

Code: `crates/git-ops/src/reapply.rs`, `crates/git-ops/src/pick.rs`, `crates/sync-core/src/reapply_branch.rs`,
`crates/bd-update/src/unapply_command.rs`.

#### Pick

`brd pick` (`pick_core` in `crates/update-core/src/pick.rs`, `check_pick` and `apply_pick` in
`crates/git-ops/src/pick.rs`) lands the commits of another worktree on the branch checked out here: the way agent
sessions that commit in worktrees of their own (a `brd lease` worktree, detached HEAD, shared git dir) land their work on
the shared branch without `git cherry-pick`, which writes the working tree, leaves `CHERRY_PICK_HEAD` behind on an empty
pick, and interleaves with a fold or an update of the owner. The repository lock covers only the witness and the
moves (steps 6 and 7): the files of both worktrees, the index and the refs change only under it.

1. No lock for the check (steps 2 to 5): on the IntelliJ monorepo the fork point in a long reflog, the replay and the
   dry runs on index copies of 1.4M entries took about 90 s of a 115 s hold on a copy of it (2026-10-23), and every
   other writer waited (the app's Safe Push failed with `locked`). Only a mark of an interrupted move (`pending_update`, in the target and,
   with `--follow`, in the source) takes the lock first: `finish_pending_update` lets its files follow (a detached HEAD
   by the reflog of `HEAD`), then the check runs under the lock, as its check of the files would read the files behind
   HEAD.
2. Guards: `check_update_guards` in the target; with `--follow`, no rebase, merge, cherry-pick or revert in progress
   in the source (the state files are per worktree). The source must be another worktree of the same repository
   (`repository_dirs`: the same common dir, another git dir). `pick_core` reads the directories of both worktrees once
   at its entry, those of a lease not at all (`PickParams::source_dirs`: `brd lease pick` read them), and the executor
   carries both (`with_repository_dirs`), so the guards, the marks, the index paths and the moves of either worktree
   start no `rev-parse` for them. The baseline, its upstream with its tip and HEAD's branch come from one read
   (`read_baseline`), which the first check takes (`PickRequest::target`); a check again reads them.
3. The range: `<source HEAD> ^<target HEAD> ^<upstream> ^<base>`, read as `log --cherry-mark --right-only <target
   HEAD>...<source HEAD> ^<base> ^<upstream>` with `%m`: one process gives the range and, by `=`, the commits that a
   target commit above the base and the upstream has the patch id of. The base is `merge-base --fork-point
   refs/heads/<target> <source HEAD>`: the reflog of the target holds the commit the worktree was cut from, also after
   a fold, a regroup or new dates rewrote the target, so the target's old commits never come back. A value that only a
   move of brd put there and its rollback or undo took back is none (`branch_fork_point`): a fast-forward pick whose
   files could not follow left the source's own tip in the reflog, `--fork-point` answered that tip, the range was
   empty and `--follow` moved the worktree off its commit (idea-1, 2026-10-24). Such a value gives way to the value
   before the move when the move only added commits to it; every entry with that value must be such a move, the entry
   after it its `rolled back` or undo back to the value before, with consecutive selectors (`log -g` skips an entry
   whose commit is gone). A fork point on the tip's history costs one `merge-base --is-ancestor`, and only another one
   a read of the reflog. A source on a newer
   baseline (its merge base with the upstream is not in the target) is refused; without a fork point, a local shared
   history is refused too, and `<a>..<b>` names the commits. No merge in the range (`ensure_no_merges`).
4. A range whose oldest commit's parent is the target's HEAD is a fast-forward: the commits land as they are, no
   replay, and the source of `--follow` stays. Otherwise one `git replay --onto <target HEAD>` of the range, objects
   only, with `GIT_COMMITTER_DATE` set to the newest committer date of the range and of the target's HEAD (both read
   with what the check reads anyway: HEAD by one `log -1 --date=raw`, the range's `%P %cd` in its `log`), unless the
   user sets it. This is a stated deviation from invariant 5, as the fixed committer of the resolve session is: the
   committer is still the current user, but the same pick writes the same commits (the dry run reports the tip the
   pick writes, a pick a second later too), a copy is never older than its parent, and the worktree's dates carry
   over. A commit marked `=` is left out before the replay (`already_present`, `by: patch_id`): the target has it in a
   form that may no longer apply. The rest replays in segments between the left out commits, each `--onto` the tip
   the one before printed (`<last> ^<target HEAD> ^<base> ^<upstream> ^<the parent of its first commit>`): `git replay
   --cherry-pick` is no fit, it replays the child of a filtered commit onto `--onto`, and the chain forks without a
   word. One `replay` without a left out commit, one per segment otherwise. A commit whose change the target has in
   another form becomes empty and drops: the copies are matched back to the kept commits by author, author time and
   subject, and the dropped ones are `already_present` with `by: empty`. Only when something is present, each gets the
   target's commit of the same patch id (`rev-list --cherry-mark --left-only` of the target's side, then
   `landed_pairing::pair_by_patch_id`, shared with the resolve session). A conflict: the first conflicting commit by a
   binary search over the prefixes of the segment that conflicts, onto the tip before it (`replay::first_conflict`, shared with the
   resolve session), its files from one `merge-tree --write-tree --name-only -z` onto the longest clean prefix;
   nothing moves. The upstream bounds both sides: a commit that reached the upstream in another form is not found by
   patch id, it drops as empty or conflicts.
5. Both checks of the files before either move, by the paths each move changes, never the whole index
   (`blocking_paths_by_preview` of the target, HEAD → new tip, and of the source, its HEAD → new tip):
   `preview_blocking_paths` of those paths (the index entries by one `cat-file --batch-check`, the files hashed by one
   `hash-object`, an added path by `lstat`; a directory that the move replaces with a file only while every file in it
   is one the move deletes), at a cost that grows with the paths, not with the index. Only when that finds a path, or
   in a sparse checkout, which the preview does not model, the exact dry run decides (`blocking_paths`: a refresh and
   `read-tree -m -u -n` on a copy of the index, the paths of `git status`). One `config` per worktree reads its sparse
   checkout and its global file of attributes (so the check under the lock can trust the hashes of this one), and one
   `ls-files -u` its unmerged entries: an unmerged path anywhere (a stash pop that conflicted, no merge in progress)
   makes a two-way `read-tree -m` refuse the whole index, so the pick is `Blocked` by those paths. The dry runs on index
   copies were the most of the check on the IntelliJ monorepo: `read-tree -m` frees the cache tree of the index before
   it merges (`builtin/read-tree.c`), so even a move of no path walks all 1.42M entries (about 2 s of CPU) and builds
   all 310 000 trees of the cache tree again (3.4 s), a dry run with `-n` too, although the cache tree of the index at
   rest is whole (2026-11-23, `GIT_TRACE2_PERF` on a copy of its index). A check that moves nothing (a conflict, a
   blocked one, every commit present and the source at the tip) is the answer, the lock never taken.
6. The lock (one hold for both worktrees, `recheck_pick`): the marks again (`finish_pending_update`), then the witness,
   the guards of both worktrees (their files), and HEAD with what it is on, of the target with the upstream's tip, one
   `for-each-ref` per worktree (`head_and_tips`). A check again keeps the base of the range where the branch, both
   HEADs and the upstream are as before (`WorktreeBases`), and the verdicts of the commit rules on the same picked
   commits. A witness that moved (another session's pick, a regroup, a fetch, a commit in
   the source) sends the pick back to step 2 without the lock; after two such checks the third runs under the lock,
   where nothing moves the branch, so a busy branch never starves a pick. A witness that missed after a wait for
   another holder of the lock checks under that lock at once: the holder was most likely another pick, which moved the
   target, and a round without the lock would most likely miss behind the next one. Such a check under the lock (and
   the one after the rounds ran out) came after no wait for the index lock, and the move of the holder starts the
   `git status` of an IDE: where its moves meet the index lock of another process (`PickPlan::index_held`), it releases
   the repository lock, waits for git's outside it (the step `waiting for the index lock of another process, outside
   the repository lock`) and checks under the lock again, so no move waits for an index lock under it but after
   `CHECKS_WITHOUT_THE_LOCK` such waits; a lock of the caller (`held_lock`) is not released. `brd pick` and `brd lease pick`
   wait while the holder lives (`LockWait::WhileHeld`, the waiter `bd_core::progress::CommandSteps`, which names the
   holder on stderr at once and every 10 s), up to `--lock-wait` in all (540 s, below the 600 s of a Bash call of an
   agent), then `locked`; the update of a lease after its conflict waits within the same bound. Before, a wait of 10 s
   answered `locked` after minutes of checks, behind holders of 1 to 3.5 minutes, and agents looped. Then the local changes on the paths each move
   writes, read again now that nobody else moves a HEAD: the check of step 5 with the probe it kept (`LocalProbe`), so
   only what changed since is read again, the index entries and the unmerged ones when the index file changed, a file
   when its stat data changed or it was written within the racy margin of its hash; only when that finds a path, the
   exact dry run decides under the lock. A file edited during the check is `Blocked` as one edited before it. The move
   itself checks every path again before it writes one: a refusal of `read-tree -m -u` after the CAS (a change the
   check by the paths did not see, or one after it, `FilesRefused`) moves the branch back, and after the lock the exact
   dry run names the paths, the pick `Blocked` by them (`apply_pick_locked`). What stays under the lock on that copy:
   the two `read-tree -m -u` of step 7, about 6 s of CPU each, most of it the cache tree that `read-tree` builds again,
   and some 3 s for the rest (a hold of 15 to 59 s at a load average of 50, against 115 s). `read-tree` frees the
   cache tree of the index before it merges (`builtin/read-tree.c`), so every `read-tree -m` walks the whole index
   and builds the cache tree again, even when no path changes: `read-tree -m -i HEAD HEAD` on a copy of the index of
   the monorepo took 1.8 s for the walk and 4.1 s for the cache tree, `-m -u -n` 2.8 s and 3.5 s, while the cache
   tree at rest was whole (0 of 309 831 trees invalid, 2026-11-23). A two-way merge that kept it would only walk the
   trees the move changes (`traverse_by_cache_tree`) and repair their cache entries. So in an index file of 16 MB or
   more each move merges an index of the paths it changes, cut out of the user's index and put back ("The files of a
   move"): 1.5–3 s of wall per move on a lease of the monorepo, where the whole index took 7–11 s.
7. The target moves through `move_branch_and_files` (`branch-deck: pick`, the mark, CAS, rollback), then the source
   through the same move, a detached HEAD with `option no-deref` and a check under the locks that HEAD is still
   detached (`HeadAttached` otherwise), so a `git switch` to a branch at the same commit can't move that branch. A
   source that moved or switched after the check stays where it is while the target moved: the outcome says so, and
   the same pick again finds every commit present and moves only the source.
8. How the picked commits land (`landing` in `crates/update-core/src/pick.rs`), after the moves and the release of
   the lock: a report that decides nothing, so its reads never make another writer wait. The grouping inputs (`git
   config`, one `cat-file --batch`) and the commits ahead of the baseline up to the HEAD the check froze (one `log`
   `<baseline>..<head>`: HEAD has the copies already), grouped without and with the copies on top, give the `group` of
   each copy and `reparented`, a branch the target had whose declared parent a `(parent/leaf)` prefix of a copy changed.
   Only when a prefix names a branch the target has, the diffs of the commits ahead and of the copies
   (`read_commit_diffs_cached`, by id) give the edges by lines (`compute_dependencies`, no symbols): a copy whose branch
   is not built on each branch it needs is in `dependencies`, with the move into the branch of the stack that holds them
   all (`stack::stack_top`, shared with the conflict fix) or, when it needs its own branch too, the restack of its
   branch. Offered, never applied: the pick stays one guarded move, and `brd group` and `brd restack` have their own lock
   and undo. A failure of this report after a move is logged, and the pick stands with its undo token.

**Steps.** The core tells each step to its caller as it starts (`PickStep`): each check with its round and whether it
runs under the lock, the wait for the lock, a wait for the index lock outside it, the moves (before the compare-and-swap of step 7, so nothing is told
between the move of the branch and the end of the moves of the files), and the read of step 8. `brd pick` and
`brd lease pick` print each one on stderr with the time since they began (`bd_core::progress::CommandSteps`, as
`brd lease get` does), a failed write ignored (an agent pipes stderr into `head -c`), and list them in `steps` with
`at_ms`; `brd lease pick` adds the update of the lease after a conflict. The app's Pick Remote Commits hears none.

**Undo** (`brd undo pick:<H>..<N>[+follow:<worktree id>:<S>..<N>]`, `undo_pick_core`): both moves are checked first,
before the lock, as the undo of an update is (`check_pick_undo`, the last reflog entry of the branch, of `HEAD` when
detached, must be `branch-deck: pick` to N with the value before it at H or S; the exact dry run with the trees
swapped);
under the lock the witness of each worktree (one `for-each-ref` of its HEAD and its mark, the source's in its own
directory, `Witness::elsewhere`), then both move back (`branch-deck: undo pick`). A worktree with the mark of an
interrupted move before the check lets its files follow under the lock first, and the check runs there; an undo done
before takes no lock (`a_remote_pick_and_its_undo_lock_only_the_witness_and_the_move`). The source moves back too, so it has its commits again; the undone
move is no fork point (step 3), so the next pick picks them. The worktree path comes from `$GIT_COMMON_DIR/worktrees/<id>/gitdir`.

**Remote commits** (`brd pick --remote <branch>`, the app's Pick Remote Commits: `PickFrom::Remote`,
`pick_remote_commits_core`; [brd pick](../../openspec/specs/cli/pick/spec.md#remote-commits)): someone else pushed to the remote
branch of a virtual branch, and a push would drop the commits. Before the lock the branch alone is fetched
(`fetch_remote_branches`; never under the lock), a fetched tip that is not `expected_remote` refuses the pick as it
refuses a push (`RemoteMoved`), and the walks of its remote status list the commits a push would drop, all of them
(`remote_status::dropped_commits`, oldest first: no older version of a commit the branch has, no landed one). The
source is that list (`PickSource::Commits`): one `log --no-walk=unsorted` of the commits with their parents, a merge
refused; each run of commits that are parent and child replays after the parent of its first (`^<parent>`), never a
fast-forward, so a commit between two of them stays out. The copies of those whose subject the grouping puts elsewhere
(`GroupingInputs::branch_of`) get `(<branch>) ` in front of their subject (`SubjectPrefix`), after the replay and the
match of the copies, inside the check: one `cat-file --batch` of the copies and one `fast-import` of the chain again,
trees, authors and committers as the replay wrote them, its temporary ref deleted at once, so the copies stay
unreferenced until the move, the dry run names the commit the pick writes, and `CommitKey` (the subject without the
prefix) pairs each copy with its remote original: the push that follows replaces nothing it lacks. The rest is a pick:
the lock, the witness, the one guarded move, the undo token (the `pick:` token of the rewrite `pickRemote` in the
app, its undo the rewrite `undo`).

Code: `crates/git-ops/src/pick.rs`, `crates/git-ops/src/update_branch.rs` (the moves, `HeadRef`, the undo check by
operation), `crates/update-core/src/pick.rs` (lock, baseline, grouping, dependencies, the undo token, the remote
commits), `crates/bd-update/src/pick_command.rs`, `crates/operations/src/rewrite.rs` (the app's Pick Remote Commits).

#### Lease

`brd lease` (`crates/lease-pool/src/lease.rs`, the git of a slot in `crates/git-ops/src/lease_slot.rs`) keeps a pool of
linked worktrees, one agent session per slot. It replaces the Treehouse pool for the IntelliJ monorepo (1.4M tracked
files). There an acquire took 20 minutes or more, for two reasons measured on 2026-10-19:

- Treehouse reuses a free slot only when its HEAD is an ancestor of `master`, and parks a returned slot at the local
  `master` tip. `brd pick`, `brd update` and rebases rewrite that `master` often, so a parked commit soon becomes
  unreachable, every free slot looks like unlanded work, and almost every acquire adds a full checkout.
- It runs `git status --untracked-files=all` and three `git ls-tree -r` in every free slot on every acquire, and
  `treehouse status` runs `git status` in every slot: about 7 minutes for 10 slots, 33 s for one.

The pool state is the authority instead: `$GIT_COMMON_DIR/branch-deck/leases.json`, written as a temporary file and a
rename (`sync_utils::atomic_file`, as the landed report and the holder record of the repository lock: the temporary
file is new for every write, and on Windows the rename replaces a state that a `brd lease status` has open). A free
slot is pool property, and a get replaces its content, so no ancestry is checked. The pool lock is `leases.lock` next
to it, not the repository lock: a get never waits for an update, and the lock is held only while the state is read
and written, never across a git that writes a slot.

The `worktree` commands of the pool (the registration of a new slot, its unlock, the move of an adopt) run one at a
time, under `worktrees.lock` beside it (`Pool::worktree_command`; no pool lock is held across any of them, and nothing
takes the pool lock inside it). git writes the admin directory of a new worktree in several files (`locked`, `gitdir`,
`commondir`, `HEAD`), and every `worktree` command starts by reading the admin directories of all worktrees, so the
`worktree add` of one get beside another read a `commondir` that had been created and not yet written, and failed
("failed to read .git/worktrees/<name>/commondir"; `two_leases_never_get_the_same_slot` under load,
`no_worktree_command_of_the_pool_runs_beside_the_registration_of_a_new_slot`). Each is a moment, none a checkout. Not
the pool lock: a git under load held it for seconds against every get and return, and a get beside them gave up after
its 10 s. A `worktree` command of the user or of another tool beside a registration can still read it half written;
git has no lock for it.

A pool adds one slot at a time, under `clones.lock` beside the state (`Pool::lock_clones`). On 2026-10-24 the idea-1
pool of the Mac Studio got 14 new slots in 45 minutes, 14 cold clones of the 1.4M-file checkout started together by
the gets of a remote runner: several ran past the 1800 s deadline of their caller, and the disk stalled for 1.5 hours.
One after the other, at 40 s each, they would have finished. Nothing limited the gets that clone, since the pool lock
is never held across a git. A get that finds no free slot takes the clones lock and reserves again under it, so a slot
that a return freed meanwhile wins over a new one; it holds the lock until its new slot is checked out or given back
(the clone or the registration, the checkout, the `status` of a clone), never across the seed: a copy of ignored files
(gigabytes in idea-1) that two gets may run at once. A get that reuses a slot takes it only when its wait for a slot
made it the first of the queue (below). A get that holds the lock keeps it across the checks of each slot that its
reserve under the lock gives it, so it keeps its turn: a busy or a dirty slot, or an idle lease with work, leaves it
the next reserve under the lock, and it adds a slot without a second wait. Under the lock run one stop of the Bazel
servers and one `status` for each free slot the get is given, and at most `IDLE_CHECKS_PER_GET` (2) full checks of an
idle lease, each with the stop of the servers of its slot. The get drops the lock once the slot is its own
(`end_checks_under_lock`), before the checkout of the slot and the clean of a lease it took over. A slot freed during the
wait ends it: the waiting get reads the state about once a second anyway (for the holder's new slot, below), and a
slot there that its reserve may take and has not tried (`reservable`: free, or a lease whose process is gone) cancels
the wait (`LockWaitCanceled`); the get reserves that slot without the lock. Before, it noticed the slot only once the
holder's clone and checkout were done, 40 s and more in idea-1. A slot the reserve looked at is tried before any check
of it, so a dirty or busy one ends a wait once. Not the modification time of the state: two writes within one tick of
the clock look like one, and the wake-up is lost. Under the lock, a slot whose return or clean runs (`returning`,
`cleaning`, its process alive) is free in a moment, where a clone takes 40 s and more: the get waits for it
(`GetStep::WaitForSlot`, the state read every 20 ms as a second return of the same lease waits) and reserves again,
once for each return or clean, since a return that fails leaves the lease `ready`. The lock is beside the
state, not in the pool directory: the reserve under it reads that state, and the directory is only config
(`branchdeck.leasePool`). The wait is the one of the app's repository lock (`lock_file_while_held` of
`history_rewrite::repository_lock`): it lasts while the record of the holder (`clones.lock.holder`, its command, pid,
start time and since when) names a live process; a holder that is killed frees the file lock with its process, the
system's release on every platform, and its record then names nobody; a lock no record names a live holder of
refuses after the lock timeout (`locked`). The waiting get tells it as a step (`GetStep::WaitForClone`, on stderr for
`brd lease get`) when the wait starts, when the holder or the slot it adds changes, and once a minute: the holder's
command and pid, how long it holds the lock, and from the state the new slot it adds and the holder of its lease (its
`preparing` lease of the same pid and start time, no worktree id yet). The output says how long it waited
(`waited_for_clone_ms`).

The gets that wait take their slots in the order they asked (`lease_pool::get_queue`): a file lock falls to the
process that polls first, and a freed slot to the get that reserves first, so the order is the pool's own. A get that
finds no free slot enters the queue with a ticket in `leases.json` (`LeaseStore::queue`): the
id of its lease, its holder, its pid and start time, its time of entry, a heartbeat, its phase and the slots it tried.
The ticket is written in the write of that reserve, and every later reserve of the get writes its phase in its own
write, so a reserve and the place in the queue never part. The ticket leaves the queue in the write of the new slot,
in the write that makes the lease `ready`, or when the get ends (the drop of its `QueuePlace`); the ticket of a gone
process leaves in the next write of a get. The reserve of every get takes a free slot only when each waiting ticket
ahead of it tried that slot, and an idle lease only when each waiting ticket ahead that takes idle leases over tried
it; a get without a ticket comes after all tickets. So a new get never passes a waiting one, and a slot freed during
a wait ends only the wait of the first waiting get that has not tried it (`claimable`). An idle lease that turns quiet
during a wait ends the wait of the first waiting get that takes idle leases over and has not tried it: the reserve
takes it over at once, and no other get takes it meanwhile. Only the first waiting get waits for the
clones lock; one behind it reads the state every 200 ms (`QUEUE_LOOK`) and tells whom it waits behind
(`GetStep::WaitBehind`: the get right ahead, its pid, how long it waits, and how many wait ahead). A get whose reserve
gave it a slot to check, or a get in a relief without the lock, is `busy`: the queue passes it, and its next reserve
puts it back at its place by its time of entry. A get that waits under the clones lock for a return or a clean stays
`waiting` and writes its heartbeat, so no get behind it takes the slot it waits for. A phase that a later brd wrote
reads as `unknown`, and the queue passes it as a busy one. A get forgets its ticket only after the write that takes it
out; when that write fails, the drop of `QueuePlace` takes it out. A waiting get writes its heartbeat every 10 s; a
ticket whose heartbeat is 60 s old is stale and passed over, never removed, so a get that a loaded machine held back
gets its place back with its next heartbeat. A brd before the queue rewrites the state without the queue and takes
slots past it; each waiting get writes its ticket again at its next look, with its time of entry.

After a
wait its turn may come minutes later, so it reads `branchdeck.leaseMinFree` again (one `config`) and scans the
processes again; every get that adds a slot measures the free space again under the lock, so a queue never adds
slots past the minimum. Under the lock it only measures (one `statfs`, below the minimum the names in the trash): the
delete of a trash of tens of GB took minutes with every get behind it waiting, so a get that finds a trash of a gone
run there releases the lock, deletes it, and takes its turn again, once per wait. Holding the lock, a get also moves
into the trash what a get killed during its clone left (`sweep_clone_leftovers`): a number directory that no state of
the machine names and that holds only `<repository>.cloning`. Nothing else would ever delete it, and `next_slot_path`
passes over its number; the idea-1 pool kept one from 2026-11-07 to 2026-11-18. Under the lock no clone of the
repository runs, so the directory is no slot; an empty one stays, which a move of `adopt` may be filling. The move is
a rename, and the trash is left to a later sweep (`Trash::abandon`), never deleted under the lock. Before that sweep,
holding the lock, it removes the slots whose add never finished (`trim::remove_unfinished_slots`, `GetStep::RemoveUnfinished`,
`removed_unfinished`): a free slot without a name, which only the end of a get writes (an adopt writes it in its first
record), never returned, with no lease or one whose process is gone. A get that failed after it registered the slot
gave it back free, a killed one left it `preparing`, and its tree can be half written. On 2026-11-22 two such slots
of idea-1 lacked hundreds of thousands of tracked files: a get had marked each dirty with every path (3.3 million,
380 MB of `leases.json`, which every change of the pool read and wrote under its lock, longer than the 10 s a return
waits for it), the eviction kept them as never returned, and a get cloned the next slot from one of them, so that clone
lacked the same files. Such a slot holds no work, as no lease had it: no get reserves it as free (`reservable`) or runs
its `status`, no wait for the clones lock ends for it, no get clones it as a template, the shrink and the eviction do
not keep it as the slot of the next get (`shrink::next_free`), and the get under the lock removes it as the trim
removes a free slot (`cleaning` marker, its directory into the trash, `forget_slot`, whose `worktree remove --force
--force` drops the lock of a registration whose clone was killed too, its entry dropped), its `.cloning` going in the
sweep after it; one with a process in it stays, skipped as `busy`. The removal, not a checkout that finishes the tree:
a forced checkout over a tree without its index rewrites every file, and one that fails every time would cost each
later get minutes under the lock, where a clone of a whole template takes 40 s. `brd lease status` names such a slot
`unfinished`. The locks of the pool are taken in
one order, `clones.lock`, `leases.lock`, `worktrees.lock`: a get takes the other two under the clones lock, one at a
time, and nothing is taken under the pool lock or under `worktrees.lock` (the move of an adopt holds only the
latter); a return and a clean take only the pool lock, so neither waits for a clone. The shrink and the eviction of a
get take `~/.branch-deck/pressure.lock`, one for the machine (`shrink::lock_pressure`), never under the clones lock,
and the pool locks of the slots they mark under it; the reclaim of the idle leases of a get takes it too.

No lock of the pool is held across the network. The checkout of a new slot is the one git under the clones lock that
could reach it: in a repository of Git LFS it runs the smudge filter, which downloads every object the store lacks, and
every get that adds a slot waited for that download (`a_new_slot_gets_the_content_of_its_lfs_files_after_the_clones_lock`
logged `smudge clones` before the change: under the clones lock, never under `worktrees.lock`, whose commands check
nothing out). Where the smudge of LFS downloads (`LfsConfig::smudge`: `filter.lfs.process`, else
`filter.lfs.smudge`, names a command without `--skip`, as git picks the process even when it is empty, and git's
environment has no `GIT_LFS_SKIP_SMUDGE` that is true; read with the other keys of the pool, no process more), that
checkout writes the pointers (`LfsFiles::Pointers`: `-c filter.lfs.process= -c filter.lfs.smudge= -c
filter.lfs.required=false`, so no filter of LFS starts and a `required` one does not fail on its empty command), and
the get runs `git lfs pull` in the slot after the release, before the seed (`git_ops::lfs::pull_lfs_files`, the
policy of a remote command; `GetStep::LfsPull`): it downloads what the store lacks and replaces the pointers, the index
refreshed. Only where the repository keeps objects of LFS (`lfs/objects` of the common directory, or of `lfs.storage`,
no process): Git for Windows configures the filter in its system config for every repository, and a pull in a
repository without files of LFS would scan its tree for nothing. The pull is killed with the processes it started after
`LFS_IDLE` (10 min, `git_ops::remote_command`) without a line of progress, as a fetch before a move (Git LFS above):
after the lock it holds only its own get, but a helper that never answers would hold that one without end, and a slow
download that makes progress runs to its end. A pull that fails fails the get, and the slot goes back unfinished and without
its index: its files of LFS are pointers still, which a move by the diff would keep as their content, so no get moves
it, and the next get that adds a slot removes it, as after a checkout that failed; unless the repository lives on the pointers of what it can not
download (`lfs.skipdownloaderrors`, `GIT_LFS_SKIP_DOWNLOAD_ERRORS`, read only then:
`git_ops::lfs::skips_download_errors`), whose smudge writes them in every checkout: the get logs the failure, runs
`git lfs checkout` (`git_ops::lfs::checkout_lfs_files`, no network), which writes the content of every object the pull
got or the store had, the index refreshed, as a pull killed or ended early may not, and goes on with the pointers of
the rest; a checkout that fails fails the get as a pull does. A reused slot moves without a lock of
the pool (`reset --merge`, or the full checkout), so its smudge filter downloads as git runs it there, and no pull
follows. Another smudge filter that reaches the network still runs under the clones lock: git has no switch for it, and
nothing but LFS puts the content back after a checkout of the blobs.

0. Free space: with `branchdeck.leaseMinFree` (or `--min-free`), a get whose pool volume has less free space
   (`f_bavail` of one `statfs`, no git) refuses as `low_disk_space` before it reserves anything, and a get that adds a
   slot checks again under the clones lock (above). The builds of a slot
   write tens of gigabytes: in idea-1 a Bazel output base of 13 to 46 GB per slot (two with `community/`), next to
   `out/`. The minimum is the machine's, so it is git config (the global one on the user's Mac: `200G`), not
   `.branchdeck.toml`, which every developer of the repository shares; without it nothing is checked. Below it the
   get first deletes the trash of gone runs, then returns the idle leases of the machine whose work landed, then trims
   the pools of the machine once without their slots (`trim_for_get`: the output bases of gone workspaces and the
   expired notes), and measures again. The reclaim
   (`reclaim_for_get`) is the rule of `brd lease reclaim --idle` (the takeover below) for every pool of the machine,
   only for the slots on the device of the pool directory of the get. It runs once per get, under
   `~/.branch-deck/pressure.lock`, and only while a state holds an idle lease there, so a get without one tells no step
   and runs no git for it. Without it a pool got a slot of a dead holder back only when a get found no free slot: on
   2026-11-14 nine leases of dead holders waited in the pools of idea-1 and accio, each pool with free slots, the
   volume below its minimum. A recorded check that holds is kept for one `rev-parse` of the home tip; a get
   checks at most two idle leases in full, the pools whose idle lease was checked longest ago first, as the master of
   idea-1 moves many times an hour and each move makes a check of the commits stale. The keeper of `brd-host` checks
   every one. A reclaim that fails after the check in full (the check fails, the lease changed, a Bazel server does not
   exit, the return fails) records its time (`Lease::reclaim_failed_at`), which counts as a check: the gets pass over
   the lease for an hour (`RECLAIM_RETRY`) and then take it after the leases checked before. Without the record the
   lease would stay the one checked longest ago, and each get would spend its two full checks (a `status` of 2 to 40 s
   in idea-1 and the wait for the servers) on it before any other. The reclaimed slot is returned as the coldest free
   slot of its pool (`stamp_reclaimed`): a `returned` below every other free slot, never its number before the lease,
   and a `returned_at` not after any of theirs (the time its lease went quiet, the later of its get and the last change
   of its reflog, at most). So the trim, the shrink and the eviction take it first, and a get takes it last; with the
   next number it would be the next slot of its pool, leased with stale output, and the trim would keep it over a warm
   slot. Every brd that reads the state agrees on this order, whether it orders a pool by the number alone or by the
   time first: the number and the time put the slot last alike. No other slot changes its number, so no other free
   slot gets a new epoch, and `pool-disk` keeps their measures where it has no history of the file system (Linux,
   Windows: `saved.returned == slot.returned`): a moved number would give the slot a new epoch, and the next
   `brd lease disk` there would walk it again; on macOS the history says what changed. Only when no number is left
   below them (0, or 1 while the reclaimed slot had 0) do the other free slots move up, by `RECLAIM_ROOM` (1000) at
   once, so that move comes once in many reclaims. The number below can be one that the slot had in an earlier free
   period, and `disk/` keeps the last measure of each path. So the epoch of a reclaimed slot
   (`returned <n> reclaimed <lease id>`) and its measure name the reclaimed lease, and a measure without it is stale.
   The state keeps the highest number the pool gave (`last_returned`): a reclaim of the slot of that number lowers the
   highest number of the slots, and a return takes one past `last_returned`, so it gives no number twice.
   A pool only grows, and a free slot keeps its build outputs, `target/` inside it and its
   Bazel output bases outside it (`<output_user_root>/<md5 of the workspace>`, one per workspace, which no clean rule
   reaches): on 2026-11-02 they held 380 GB for 12 slots of idea-1. `brd lease trim`, the trim of the app and
   `brd-host trim` keep `branchdeck.leaseMaxSlots` (10) slots of each pool and delete the free ones past it, the ones a get would take last first, each under the
   `cleaning` marker. A free slot marked dirty and a named one never returned stay, as the eviction keeps them (below),
   and so does a directory at the path of a slot that is no linked worktree of the pool's repository (its `.git` and
   admin directory, no git process), or, for a slot whose add never finished, one with a `.git`: two repositories can
   reach one path, and a person can make a checkout where a slot was. A slot that goes: its Bazel servers stopped, git's fsmonitor daemon of its worktree stopped (`stop_fsmonitor_daemon`, The fsmonitor daemon of a slot), its `<pool>/<n>` directory renamed into the trash, its admin directory
   dropped by `git worktree remove --force` once the directory is gone (`lease_slot::forget_slot`: with the directory
   there git would delete the files itself), its entry dropped, its output bases renamed into the trash. A return
   deletes the `bazel-*` links of a slot, so the output user roots come from the links of the source checkouts and of
   the slots that still have one, and each output base names its workspace in `DO_NOT_BUILD_HERE`; an output base whose
   slot is gone goes too. The deletes run after every pool, eight threads over the entries of the trash, so no get
   waits on the pool lock meanwhile. A get below the minimum, and the keeper, trim without the slots: the limit counts
   the leased slots too, so with more leases than the limit every free slot is past it, the one the get would reuse as
   well. On 2026-11-18 the idea-1 pool held 12 leases: each get's trim deleted every free slot with its output base, in
   the get itself, the get cloned one, 25 minutes, and the gets behind it waited for that clone, up to 62 minutes,
   while the free slots of branch-deck kept 114 GiB of `target/` that the shrink, after the trim, never reached. A warm
   slot is worth more than its bytes, so the space comes from the shrink and the eviction, which measure after each
   slot and keep the next free slot of the get's pool. Still below the minimum, the get shrinks the pools once (`lease_pool::shrink`): a
   free slot keeps the warm build output of its last lease, since the cargo rule of a return keeps the 8 newest units of
   every group (variant hygiene, not a bound on size), and a get takes the slot of its series or the one returned last, so the output of the
   others waits for a lease that rarely comes; on 2026-11-03 that was 50 to 59 GiB in each free slot of branch-deck,
   and no trim touched a pool within its limit. First the shrink prunes each slot with a `ready` lease of an agent
   (`shrink::prune_leased_slots`, `lease::prune_leased_slot`): only the cargo rules of the lease, read where the return
   reads them, with their own `keep` and `age`, so the units its next build reads stay. Its `delete` rules name the
   files of the holder (`notes.local`, test results), and a marker would replace the lease, so it applies none of them
   and sets none. It takes the locks of cargo of a profile dir first and then reads the slot under the pool lock: a
   return or a get that came between keeps the slot. A slot where cargo builds stays (`shrunk.building`). A prune
   stamps the lease (`pruned_at`), and the shrink passes over the slot within the smallest `age` of its cargo rules,
   when no kept unit can be old enough to go. The largest build output goes first, as `disk/` last measured it
   (`pool_disk::cached_build_bytes`, a read without a walk), then the slots without a size, leased longest ago first.
   On 2026-11-15 the leased slots of branch-deck held 48 to 120 GB of `target/` each, which no step reached, while the
   shrink took the warm output of the free slots. The keeper of `brd-host` orders the leased slots by `leased_at`
   alone. Then the shrink applies the clean rules of each free slot (its own
   `.branchdeck.toml`) with keep 0 and age 0, under the `cleaning` marker as `brd lease clean` does, through the trash
   of its pool, deleted once the marker is gone: the slots of every pool by `returned_at`, the time of the return
   (`returned` counts within one pool), the one returned longest ago first, and the slot whose output each
   pool's next get would reuse after every other (`slot_choice::next_free`: that of the series of the get first). Only the slots on the device of the pool directory of the
   get count, as the one `statfs` measures that volume alone: without it a get whose pool lives on another disk
   (`branchdeck.leasePool`) cleaned and then deleted every free slot of the home disk and still refused. Two APFS
   volumes of one container share their free space and not their device, a case that frees less than it could and
   deletes nothing for nothing. A slot with a process in it stays. The shrink and the eviction of every get of the
   machine run under one lock, `~/.branch-deck/pressure.lock`: each measures only before its own next slot, so the
   gets of a `brd-host` fill below the minimum, threads side by side, cleaned or deleted up to one slot more each than
   the volume needed; a get that waited measures first and usually finds the volume past its target. The lock covers
   only the shrink and the eviction, never the checkout or the clone of the get, but they delete: a slot of idea-1 is
   1.4 million files, and its delete took minutes at load 100 (2026-11-10: a get of branch-deck waited over 10 minutes
   behind the eviction of a get of idea-1). So a get that waits for it measures at each poll of the wait (one
   `statfs`) and goes on without its turn once the volume has its minimum, which the holder frees slot by slot; and the
   holder measures within the delete of a slot too, every 256 entries (the eviction's threads every 50 ms), and stops
   once the volume has the target of its step, the rest left in its trash as the trash of a gone run (`left-…`), which
   the next get below the minimum deletes first, outside the lock. The delete is the only walk under the lock: it
   counts the bytes of each file as it deletes it (`remove_measured`, an `lstat` beside each `unlink`). After each slot one
   `statfs`; the shrink stops at the minimum and a tenth of it, a margin that keeps the next gets, whose leases build,
   from cleaning one more slot each, smaller than a whole slot, which would clean two where one lifts the volume over
   the minimum. Still below, the get evicts free slots once (`trim::evict_core`), in the order of the
   shrink, each removed as the trim removes one and deleted at once, one `statfs` before each, up to the minimum
   itself: a margin is cheap for a clean, whose cost is a build warmed again, but here it would cost a whole worktree
   after the volume is already above the minimum. What the shrink left of a free slot is its worktree (14 to 16 GB of
   files of its own in a slot of idea-1, rewritten since its clone), which a later get clones again; the other way out
   was a refusal that leaves the user only the deletes by hand. Three free slots stay: the one the get takes next in its
   own pool, which it would otherwise clone again at once, one marked dirty, whose changes may be their only copy, and
   one never returned, a worktree adopted where it was. Neither runs for a minimum past the size of the volume (`f_blocks` of the same `statfs`), which no
   delete reaches: one mistaken `branchdeck.leaseMinFree` would empty every pool and refuse anyway.
1. Get: under the pool lock, a `preparing` lease whose process is gone (its pid and start time, `process_scan`) is
   freed, and a free slot whose directory is gone is dropped. The first free slot that is a linked worktree of the same
   common dir (its `.git` file and admin directory, no git process) and has no process in it is reserved, clean slots
   before the ones marked dirty, and among those no series worked in the one returned last first (`returned`, the number of its return in
   the pool; `returned_at`, its time, orders only the slots of different pools, and a return records a time not before
   the last return of its pool, `stamp_returned`, so a step back of the clock changes no order of one pool), then the
   ones never returned in the order they joined. The slot returned last has the warmest index,
   fsmonitor daemon and build caches and the commit closest to the source; by the order they joined alone, the first
   slot served every lease and the others sat idle for days, cold and thousands of files behind. A get of a series
   (`--at refs/branch-deck/series/<name>`) comes before that order: it takes back the slot that series worked in last
   (`Slot::series`, written by the end of a get and by `brd lease park`), and every other get takes the slot of a series
   only once no other is free, the one returned longest ago first (`slot_choice`). By the return alone the next get took
   the slot of a series minutes after its round: on app30, 2027-01-02, 10 of 237 later rounds of a day got their own
   slot, in a replay with this order 190. The key is the series and not the holder: a holder names itself anew each
   round, and a common name (`claude`) would send a get to a slot cold for days. A free slot whose only
   processes are its Bazel servers is reserved with them, and the get stops them with SIGTERM (`bazel shutdown` on
   Windows, found by their output base as the return below finds them) before the checkout (one
   that does not exit gives the slot back, skipped as busy): the slot is the pool's, and a `--watchfs` server can miss
   the events of a large checkout. The lease is recorded as `preparing`, with the pid and its start time, and with the
   process the get runs for (the nearest ancestor that is no shell: the agent, the terminal), and the lock is released.
   The pid of the get is gone a moment later, so only the holder process tells whether a `ready` lease is still worked
   in: 13 of the 15 slots of idea-1 were leased at once, some by sessions that had given up, and every further get
   cloned the main checkout. A gone holder alone frees nothing (unlanded work, a resumed session runs as another
   process); a get takes the lease over only once its work landed (Takeover, below), names the others when it adds a
   slot (`idle_leases`, which checks no process), and `brd lease status` says `holder_alive` and `idle`. The status
   and `brd workspace` scan the processes once, and only when a lease has a gone holder: a process of another session
   in its slot makes it `busy`, since a resumed session runs as another process; its Bazel servers alone do not, as a
   get stops them itself. A rebind of the holder (below) reads only the list of the processes, without their working
   directories and arguments, and only for a gone holder of its own slot.
2. Without the lock: one `status --porcelain=v1 -z` of that slot, in the untracked mode below, which may write the
   slot's index (below), unless the proof of its return holds (Clean proof, below). A dirty slot is freed again,
   marked dirty and skipped, and the next one is reserved. The verdict is kept with its proof (`DirtyCheck`, no git:
   the `SlotMark`, the first 100 dirty paths and the count of the rest, the stat of up to 8 of them, of the top-level
   `.gitignore` and of `info/exclude`; the check of an idle lease keeps its paths so too, and a state of an older brd is
   read cut, `cut_paths`): a later get
   skips the slot under the pool lock without a `status` while the mark and the ignore files hold and one dirty path
   has its stat of then, a file that kept its content, so a get that finds no clean free slot no longer pays 2 to
   40 s for each dirty one in idea-1 before it adds a slot. A clean by hand touches the dirty paths (a stray file
   deleted, an edit checked out), and the slot gets its `status` again. Not the mark alone: a deleted stray file
   moves no mark, and a slot cleaned so would never come back; not a time bound, which would `status` a dirty slot
   for nothing once it passed. A clean one moves by the diff (`move_clean_slot`): a HEAD on
   a branch is detached first (the branch stays), a slot at the source HEAD writes nothing, else `reset --quiet --merge
   <source HEAD>`, a two-way merge from the index that reads and writes only the paths of the diff and stats no other
   file. The branch of `-b` comes at the end of the get (step 5). A `checkout --force` stats every file that
   `core.fsmonitor` does not vouch for: on the Studio, in a host slot of idea-1 without the daemon, 14.4 s for the
   same commit (11.3 s of it the preload of the index), where `reset --merge` took 1.45 s for one file and 5.7 s for 737. Not `reset --keep`: it
   resets the index once more and reads every tree of the commit (`prime_cache_tree`, 7.5 s of 9.1 s there). When git
   refuses the diff (exit 128: an untracked file or a local change in a path of it, which the clean `status` makes
   rare; a case-insensitive file system hides a case-only rename from `status`), the slot gets `checkout --force
   --detach <source HEAD>` and the get names git's reason among its steps. Neither move overrides
   the repository's `core.fsmonitor`, but names the daemon the pool keeps (The fsmonitor daemon of a slot, below): a
   git that writes the index without it drops the token (Host slots, below). Both
   go through `IndexLock::retry`, so the `index.lock` a git killed in the slot left is removed, and a live one is
   waited for. A slot at the source HEAD, where nothing moves, loses such a lock too (`clear_index_lock`, below).
3. No free slot: the clones lock (above), the free space again and the reserve again, then a new slot at
   `<pool>/<n>/<repository name>`. The leaf keeps the name of the repository, which tools
   derive identity from. On macOS it is an APFS clone of a template (below); elsewhere, or when the clone fails,
   `worktree add --force --no-checkout --detach <path> <source HEAD>` registers it (above), then `checkout --force
   --detach <source HEAD>` without the lock writes every file, the only full checkout. The output
   says which: `created_by` `clone` or `checkout`. `--force` drops a registration of `<path>` whose directory is gone
   (a slot deleted by hand), so the path is free again; it overrides nothing else here, the commit being an id. A get
   runs no `worktree prune`: it ran one before its `worktree add`, and that prune deleted the admin directory the
   `worktree add` of a get beside it had just made, before git wrote its `locked` file ("could not open
   '.git/worktrees/<name>/locked' for writing"), and that get failed
   (`a_slot_deleted_by_hand_gives_its_path_to_the_next_new_slot`).

Every checkout and move runs with `-c checkout.workers=0`, one worker per core, unless the repository config sets
`checkout.workers` (one `config --get-regexp` reads it with `branchdeck.leasePool`): git's default of one worker
checked out 43,891 files of idea-1 in 12.2 s, 18 workers in 4.2 s. Every `status` of the pool (the get, the check of
a clone, the return, an adopt) lists untracked files with `--untracked-files=all` when `status.showUntrackedFiles` is
`all` (the same `config` read), else with `normal`, never `no`, which would hide them. git's untracked cache keeps the
mode it was built for, is used only in that mode and is built only in the configured one; idea-1 configures `all`,
and there the `status` with `normal` walked every directory: 41 s against 2 s in the same slot. The return reads the
config for it, one `config` more.

That `status` is the one git of Branch Deck that may write an index the executor would leave alone: it runs with
`GIT_OPTIONAL_LOCKS=1`, so the refreshed stat data, the fsmonitor token and the untracked cache stay in the slot's
index. With the executor's `0` nothing stayed, and a slot of idea-1 idle for days walked its whole tree on every
`status`, 2-5 min each, and its checkout without changes lstat'ed every file (4-10 s); after one write a `status` took
2 s and the checkout 1-3 s. The index is the slot's, and no other process works in the slot during a get, a return or
an adopt (the process scan). git still leaves a directory changed in the second of the write out of the cache.

A `status` that finds an `index.lock` answers all the same and writes no index, without a word: a lock that a killed git
left kept a slot cold through every return and every get that moved nothing. So each `status` of the pool looks for the
lock first (`clear_index_lock`): one look at the file and no process where there is none, else the wait of `IndexLock`
of at most 3 s, long enough for its two answers, 2 s apart, that no process owns the lock, which removes it. The lock of
a live process stays, and the `status` goes on, as it needs no lock to answer.

**The fsmonitor daemon of a slot** (`SlotDaemon`, `crates/git-ops/src/lease_slot.rs`; JetBrains/accio#3196). A slot is
a linked worktree that shares the repository's config, so the repository's `core.fsmonitor` decides for every slot, and
idea-1 sets none: the first query of a code search in a fresh lease waited for a whole `status` of the slot, 11–14 s on
app30, almost a minute on a loaded Mac, after the get had walked the tree once more for its own `status`.
`branchdeck.leaseFsmonitor` (`auto`, the default: on macOS, a slot index of 100 000 entries or more, read from the
header of the index, no git; a git boolean forces it on any platform) keeps git's own daemon in the slot, without a config write: the end of a get
and of a return start it when none watches (`fsmonitor--daemon start --start-timeout=0`, which returns at once; 1 is
"not online yet", 128 one already running or a git without the daemon, only logged), and while `fsmonitor--daemon
status` says it watches, the `status` of the get and of the return and the move name it with `-c core.fsmonitor=true
-c core.untrackedCache=true -c core.fscache=false`. The index they write keeps the token and the untracked cache, so
the next `status` of the slot that names the daemon, the next get's or a tool's (accio names an unconfigured daemon
that answers), stats only the paths it reports and opens no directory. Before the daemon watches, the gits run as
configured: a git that names a daemon that is not up starts one and waits for its watches, 13 s, then stats every
file, 21.6 s in all on app30. Correctness is git's token protocol: a daemon that died or restarted answers trivially,
and git stats every file. A repository that sets `core.fsmonitor`, to any value, decides for itself, and the pool
starts no daemon there.

Measured on app30 with `true` (an idea-1 slot, 1.47 M entries, git 2.56.1, load 70): the daemon takes 12.6 s to
start, 322 883 inotify watches and 112 MB; a `status` of the slot took 11.2 s without it and 2.9 s with it (0.35 s
system time, no `opendir`; the rest is the walk of 319 604 directories of the untracked cache in memory, the floor of a
`status` there). Its stop is slow: git removes its watches one by one, 10–15 min for that daemon in uninterruptible
sleep (`fsnotify_destroy_mark`), so a get or a return never stops one; it moves to `$HOME` and is no process of the
slot (`ProcessScan` leaves it out). It does not exit with its worktree: on Linux (git 2.56.1) the daemon of a linked
worktree outlives a rename, a delete and a `worktree prune` of the worktree, and watches it until a reboot (only a main
worktree's daemon exits, its `.git` gone). So whatever moves or deletes a worktree stops its daemon first
(`lease_slot::stop_fsmonitor_daemon`: the trim of a slot, an adopt with `--move`), whoever started it, the pool or the
repository's `core.fsmonitor`: one `fsmonitor--daemon stop` where the git dir holds the socket, no git elsewhere. The
stop sends `quit`, which the daemon takes at once, and then waits until it no longer listens, which may come only
after the removal of its watches: the pool waits at most 10 s (`FSMONITOR_STOP_WAIT`), and a daemon past that goes on
exiting by itself, its socket no longer on any path. `auto` keeps none on Linux (`AUTO_DAEMON`): each
daemon is another inotify group that takes from the user's one budget of watches (`fs.inotify.max_user_watches`, about
one watch for each four index entries; on app30's 1 048 576 one daemon of idea-1 fits, a second does not), and a reader
of the `fdinfo` of inotify groups (a watcher that counts the watches in use) blocks on a group that large: one daemon
over idea-1 left about 800 such readers in uninterruptible sleep in `inotify_show_fdinfo` on app30, load 1100. Windows
is untested, so `auto` keeps none there either. macOS watches by FSEvents, with no inotify group and no budget.
A host slot keeps the
repository's own config (Host slots, below).
4. Seed: the ignored paths that `.worktreeinclude` at the source root names are copied into the slot. A pattern is a
   literal path or a glob in its last component, read from that one directory, never a walk of the tree; one
   `check-ignore -z --stdin` in the source keeps only the ignored ones. Where the index of the slot is cold, one
   `status` that may write it follows the seed, without the clones lock (`warm_index`, the step `WarmIndex`): else each
   `status` that may not write the index, as tools run it beside an agent, would stat every file and walk every
   directory. The index is cold after a checkout of every file (a refused diff of step 2, a new slot without a clone in
   step 3), as the fsmonitor token of that checkout is older than the files it wrote and its index has no untracked
   cache yet; and where the fsmonitor does not vouch for it (The token in the index, below). A failure is a warning.
5. `-b <branch>` creates the branch and attaches HEAD in one ref transaction (`attach_new_branch`: `create`,
   `symref-update HEAD … oid <commit>`), which reads no file, the last git of the get: a get that fails before leaves
   no branch, so its retry with the same name passes. With `checkout -b` in the checkout of a new slot, a clean that
   failed after it left the branch, and every retry was `branch_exists` (issue 293). A branch made beside the get since
   its check is `branch_exists` too. A `post-checkout` hook sees a detached HEAD, in a new slot as in a reused one.
6. Under the lock again the lease becomes `ready`, with the seeded paths and the name of the worktree. A failure after
   step 1 gives the slot back (free, or dropped when it was never added), and the error says so. A new slot that git
   registered goes back unfinished; when its add failed under the clones lock (its checkout, its clean), the get removes
   it itself as the next get that adds a slot would (`remove_unfinished_slots`: into the trash, `forget_slot`, its
   entry), so no registration stays; after the lock (the pull of Git LFS, the seed, the branch) the next get does.

A new slot by a clone (`add_cloned_slot`, `crates/lease-pool/src/clone_dir.rs`). Measured on idea-1 (1,387,212 index
entries): one `clonefile(2)` of a whole slot took 40 s, the refresh of the copied index 14 s, and a checkout of the
same tree takes several minutes.

1. The template is a free slot of this repository that the get passed over (dirty or busy, one without a process
   first; never one whose add never finished, whose tree may lack files), marked `templating` under the pool lock, so
   no get takes it during the clone. Without one it is the source
   checkout. A free slot is the better template: an ignored file that the template writes during the clone can be
   copied half written, and the source is where the user works.
2. `clonefile(2)` of the template's top level to `<path>.cloning`, then the marker is released. The destination must
   not exist and must be on the same volume; any error (`EXDEV`, `ENOTSUP`, `EACCES` of a file it can't read) removes
   what is left and falls back to `worktree add`. What the `delete` clean rules of the source delete is left out
   (`lease_clean::clone_skips`): the directories on the way to such a path are made anew, the rest of each is cloned
   entry by entry with `CLONE_NOFOLLOW`, the `except` entries of a rule are cloned (with the rules below them: `out`
   but for `dev-run`, `out/dev-run` but for `jar-cache`), and the template's `.git` is left
   out with them (step 3 replaces it). Left out whole as well: the linked worktrees of the repository inside the
   template (`worktrees_under`: the `gitdir` file of each admin directory, read without git for each clone; the
   directory of the worktree made canonical, not its `.git`, which a `worktree add` beside writes last), and the pool
   when `branchdeck.leasePool` puts it inside the template. A copy of a linked worktree names the admin directory of
   the original in its `.git` file, so a git in the slot would write the index and HEAD of the source's worktree, and
   `clean -fd` kept the untracked copy, so every get of a source with `.claude/worktrees/<name>` failed (issue 293).
   Without such paths it stays one call. A clone of the idea-1 main checkout carried
   its whole `out/`: 188 GB and 760,000 files (heap dumps, installers, test runs of months), and its `bazel-*` links into
   the output base of the main checkout, which an agent in the slot read until its first build there. The blocks were
   shared, but five such clones kept them alive after the main checkout deleted its files. A tracked file under a
   left-out path comes back with the checkout of step 5.
3. `worktree add --force --no-checkout --lock --detach <path> <source HEAD>` (`--force` and the lock of the
   `worktree` commands as above) writes only `<path>/.git` and the admin directory. That `.git` file replaces the
   cloned `.git` (the whole git directory of a main checkout: 0.2 s for the 2,079 files of idea-1's), the empty
   `<path>` goes, and `<path>.cloning` becomes `<path>`; then `worktree unlock`. Between the two renames `<path>` is
   gone, and a `worktree prune` beside this get (the user's, a gc's) would delete the admin directory of a worktree
   without its directory: the lock keeps it
   (`a_prune_while_a_cloned_slot_is_away_keeps_its_registration_until_the_unlock`).
4. The template's `index` is copied into the admin directory, its mtime read before the copy. A clone keeps the mtime
   and the size of every file, but its inodes and ctimes are new: the default check rehashes every file (288 s on
   idea-1). `core.checkStat=minimal` matches each entry by mtime and size, so git writes no new stat data either, and
   the `checkout --force` of step 5 then saw every entry as changed and wrote every tracked file again (14 GB of blocks
   of its own and 16 minutes on idea-1). So `cloned_index::patch_cloned_index` writes the ctime, the device, the inode,
   the owner and the group of each cloned file into its entry, without a hash, where the clone kept its mtime, size and
   mode and the entry is older than the index of the template (not racy). It reads index versions 2 to 4, keeps `TREE`
   and `REUC`, drops `UNTR`, `FSMN`, `EOIE` and `IEOT`, and writes nothing for a split index, a sparse index or an
   unknown extension. It writes `index.lock`, created exclusively, and renames it over the index, as git does. Then
   `update-index -q --refresh` with the default check and `core.fsmonitor=false` hashes only the entries the patch
   left. Every later git runs with the default check and finds the unchanged files unchanged by their stat data.
5. `checkout --force --detach <source HEAD>` (parallel, as above) writes the diff from the template's index, the
   untracked files of the template go (`remove_untracked`, below, with `clean -ffd`: a nested repository the clone
   copied, a `git init` or a worktree of another repository, goes too), and the last `status` of that clean must find
   no change: one `status` per add when nothing untracked is left. The template's changes, staged files, untracked
   files and nested repositories never reach the lease; its ignored files stay as the warm cache. The seed runs as for
   any get, so the return removes the seeded files also when the source template carried them.

Clean proof: the `status` of a free slot of idea-1 (1.46 million index entries) took 1.4 to 1.5 s on the Studio at a
load of 20 on 20 cores and 2.4 to 5 s on a Mac at 50 to 90, about 80 % of it the untracked phase, which walks 319
thousand cached directories. Nearly every get reuses a free slot, and its return found it clean already. So on macOS
that return records a proof (`CleanProof` in `Slot::clean_proof`): the mark of the event log of the volume
(`fs_walk::changes::mark`), taken before its `status`, so that `status` sees every write before the mark and the
replay of the get every write after it; the `SlotMark`; the stat of the index after the `status`, which may write it,
and of `info/exclude` and of the global ignore file of git (`core.excludesFile` of the one config read of the return,
else `$XDG_CONFIG_HOME/git/ignore`, else `~/.config/git/ignore`) before it, as they lie outside the slot and no event
of the slot names them; and the paths the
return changes itself that git ignores. Those are the paths of its clean rules, the seeded paths and `notes.local`,
asked in one `check-ignore` before the return removes them (a gone path is a file to `check-ignore`): `<path>/` when
git ignores the path both as it is and as a directory, `<path>` for a symlink, asked alone, as a path under a symlink
fails the whole `check-ignore`. `check-ignore` names no directory that holds a tracked file. A return that found
changes, a host slot (no mark before its `status`) and an index written between the `status` and the end of the
return record none. The reserve of the get takes the proof out of the state, so a leased slot has none, and a clean
drops it. Outside the pool lock the get replays the events under the slot since the mark (`changed_until_now`) and
reads on after the history until the event of a cookie it writes in `.cookies` of the pool directory, on the volume
of the slots and outside each: the log names the events of one stream in the order of their ids, so a write that
returned before the get comes before the cookie, also when the log had not shown it as the history ended (the cookie
of the fsmonitor of git works so). The `status` is skipped only when no event falls outside the ignored paths, no
`.gitignore` outside an ignored tree changed (git reads none inside one), no subtree was lost or mounted, and the
`SlotMark`, the index, `info/exclude` and the global ignore file hold; every refusal of the history, no cookie by
`PROOF_DEADLINE` (2 s) and a platform without the log run the `status` as before. A replay takes the time of every
event of the log since the mark, not of those under the slot: on a Mac at a load of 30 to 38, with about 10 million
events a day, 0.02 to 0.35 s from 1 h back, 0.37 to 1.26 s from 1 d, 1.2 to 2.5 s from 3 d, 2.3 to 4.7 s from 7 d and
8.6 to 11.4 s from 15.7 d, where the `status` of the slot took 3.6 to 5 s. So a mark more than `PROOF_MAX_EVENTS` (15
million events) behind the log is refused before any replay, and the get runs the `status` at once rather than after
the deadline. The proof does not cover a change of the config itself, such as `status.showUntrackedFiles`: the config
file of the repository changes too often for its stat to prove anything.

The proof tells whether the slot is clean, not whether its index is warm.

**The token in the index** (`warm_index`, `fsmonitor_vouches`). git's fsmonitor daemon answers a token it gave with what
changed since, and any other token with every file. It drops its tokens as it stops, and also while it runs on: when it
lost events, which the writes of a large checkout, of a build or of a return make it do, it gives a new token and knows
none of before. A `status` that may not write the index never stores the new one, so each such `status` stats every
file and walks every directory until a git writes the index. In idea-1 (1.4 million files) the first `status` in a lease
took 14 to 28 s so. On 2026-12-24 the index of one lease held a token of 13:21 while its daemon had dropped its tokens
in the checkout of the get, at 15:33, and lost no event in the hour after: one `status` after the checkout would have
made every later one fast. In two slots the daemon had dropped them within seconds of the return.

So where the gits of the slot ask an fsmonitor (`SlotDaemon::asks_fsmonitor`: the daemon the pool keeps, once it
watches, or a `core.fsmonitor` that is no false), the end of the get asks it: one `ls-files -f` of the first 64
top-level files by name, which sends the token of the index, stats no file, writes nothing and tags a file the
fsmonitor vouches for in lower case. One such file is enough, as a dead token leaves none; a token that is alive but
whose entries a git marked as changed after a dead one counts as cold too, which a look at the token alone would miss.
It costs a warm slot of idea-1 about 0.3 s, where a `status` without a question costs 2 s in each get. Without a
top-level file that is tracked nothing tells, and the `status` runs. Not a client of the daemon's socket: its protocol
is git's own. A repository without an fsmonitor pays no process.

The proof of a return recorded the stat of the daemon's socket before, and refused a slot whose daemon stopped or
started anew. A daemon that drops its tokens keeps its socket, so that record missed the common case, and where it did
refuse, the `status` ran before the checkout, which may outdate the token again. Not covered: a daemon that drops its
tokens during the work of the holder, whose next plain `git status` stores the new one; a free slot, whose token may
die as it waits: the get pays that `status` then, as a git in a free slot would make it busy for the get beside it. When
the proof does not hold and the checkout outdates the token too, a get runs two.

Return: one process scan, then `log HEAD --not --branches --tags --remotes <leased commit>` (not `--all`, which holds
the HEAD of every worktree; the leased commit keeps out what the slot started with, which a rewrite of master may have
left unreachable), then one `status`. When `log` finds commits, the question is whether the branch the source had
checked out at the get (recorded with the source in the lease) has every change of the slot. After `brd pick
--follow` and a rewrite of that branch (`brd update`, a fold), the slot's HEAD is reachable from nothing, yet every
commit is there by content; a robot that landed a commit with a conflict resolution, or under its virtual copy, left
it there under another patch. So each commit `log` found must be proven on the tip of that branch
(`lease_pool::landed_work`, the one rule of the return, the takeover and `brd lease reclaim`), rung by rung, each for
the commits the one before left:

1. the dry run of a pick (`pick_dry_run` in `crates/git-ops/src/pick.rs`): the fork point of the slot in the reflog of
   the branch, `git replay` onto its tip; a commit of its range that it would not pick is there. A commit outside its
   range is no proof: the fork point of a fast-forward that a `git reset` took back is the commit itself, and the range
   is empty (`a_lease_whose_home_was_reset_past_its_commits_is_not_landed`; before, such a return freed the slot);
2. the patch id of a commit of the branch's side (`present_by_patch_id`: `rev-list --cherry-mark --left-only`, so no
   commit of the slot's side below the leased commit is taken as the branch's);
3. the ladder of `brd update` over the commits of the slot the branch lacks (`read_local`, `read_upstream` of the
   authors since the merge base, `pair_twins`): the same identity and a cherry-pick (`replayed`) or the same changed
   lines (`changed_lines`);
4. the twin of `brd update`: a pair of the same identity whose branch commit has every changed line of the commit and
   its fixups (`interdiffs`, `local_only` empty; `LandedTwin::is_same` of update-core, which lease-pool may not depend
   on): a conflict resolution, a robot's autosquash. Or one whose twin lacks only removals that the file of the twin's
   parent holds in no line (`full_interdiffs`, no cut, and one `cat-file --batch` of the files there): in the idea-1
   pool of 2026-10-29 the two commits of a dead lease removed `Duration::from_secs(1800)` and asserts that master had
   rewritten (`from_mins(30)`) or removed before the robot landed them, so their twins differed in removed lines only,
   and the user's look at the subjects found them landed. The twin rule of `brd update` stays as it is: there a drop
   loses the lines, here a lease that keeps them is the only loss;
5. a commit of the branch of the same author and subject at another author time (the three newest of the authors'
   commits the ladder read, no process), through the twin check of the rung before: four commits of a dead lease of
   idea-1 were made anew a day after the versions master had, with the same lines, and no identity paired them. The
   subject only picks the pair; the lines decide;
6. a remaining autosquash commit (`sync_utils::commit_subject::autosquash_subject`: `fixup!`, `squash!`, `amend!`,
   before or after a `(prefix)`, chained markers, non-empty target text; 0 git processes when none remains), the proof
   `folded_fixup` of `brd fold`: `folded_fixups` walks `HEAD ^tip` oldest-first to resolve each fixup's pre-fold target
   `T_old` via `git_ops::autosquash_targets::fixup_targets_by_subject` (handling exact prefix, stacked `leaf_of`
   agreement, subject-prefix, hash-prefix, and chained fixups), then walks `tip ^base` newest-first via
   `find_folded_target` to pick the newest matching non-autosquash target `T'` (by `T_old`'s subject when found, else
   the fixup's target subject). One batched `git_ops::landed_pairing::folded_fixup_diffs` (`diff-tree --stdin`) checks
   every individual fixup and every oldest-first group of 2+ fixups sharing `(T_old, T')`, rejecting any slice with an
   empty or net-zero commit, requiring exact net counts on keys touched in both directions and matching modes on
   reverted mode changes: with `T_old`, `net(T') >= net(T_old) + net(F)` for pure additions and
   `net(T') <= net(T_old) + net(F)` for pure removals (handling edits and deletions of `T_old`'s lines and shared common
   lines while catching unfolded cancellations); without `T_old`, direct containment plus at most one batched
   `git_ops::object_texts::read_texts_or_missing` (`cat-file --batch`, 8 MiB limit) checking that unmatched removals on
   paths `T'` touched appear in neither `T'^:path` (allowed missing for a new file) nor `T':path` (must be readable
   text). A multi-fixup group proof applies only when 2+ members remain unproven individually
   (`a_lease_return_whose_prefixed_fixup_was_folded`);
7. the mapping note of a sync (`v-commit-v1`, not stale by its source tree, `mapped_virtual`): the virtual copy on the
   branch, or proven there by the patch id or the rungs above, the copy a resolve by words made of the commit.

A commit no rung proves is unlanded. It runs on git objects only: `check_pick` needs a worktree on the branch, its
index for the dry run of the files, and the guards, none of which a return may take from the shared checkout.
Reachability stays the fast path, and decides alone without a recorded branch and when the branch is gone; the output
names the check (`landed_check`) and the proof of each commit found landed (`landed`). The proofs cost the processes of
the pick and about twenty more, only when `log` found commits (`a_lease_return_whose_commit_landed_by_the_ladder`).
The slot keeps its git directory across its leases, so the return takes out everything a lease left there, and so
does a get that reuses a free slot, which a return of an older build may have left with them: the files of the lease,
listed once (`sync_core::lease_state::LeasePaths::all`: the mark of a sync, `branch-deck/synced.d/` and the file of a build
before, "The first sync", and the landed state, `branch-deck/landed.json`), their locks kept (`forget_lease_state`
first of `finish_return`, also of a takeover and a reclaim, and of `move_reused_slot`;
`a_new_lease_of_a_slot_inherits_nothing_the_lease_before_left_in_its_git_directory`,
`a_return_takes_out_the_mark_of_a_sync_in_the_lease`, `a_takeover_that_fails_leaves_no_mark_of_a_sync_in_the_slot`):
the next lease is a worktree no sync built anything for, a window that opens it shows the Ready to Sync card, and
nothing landed is reported of a branch it never had. A run of a session that opened under one lease writes nothing
into the files of another lease, neither the mark nor the landed state, whether the slot was leased again during the
run or before it began: they have one writer
(`sync_core::lease_state`, `lease_files_scan_test.rs`, which also builds their paths, `LeasePaths`), which writes each
under the guard of its caller (`LeaseGuard`) and under the lock of the lease, which an async caller waits for on the
blocking pool (the mark at the end of `sync_branches`:
`the_mark_of_a_sync_waits_for_the_lock_of_the_lease_off_the_worker_of_the_runtime`), and the session gives its sync one that asks the epoch of the slot right
before each write and holds only under the lease the session opened under, the lease of its view (`SyncOptions::lease`
of `GitSessionHost::run`, `session::lease_began` as for `Sessions::lease_guard`;
`a_run_writes_the_files_of_the_lease_only_under_the_lease_it_began_under`,
`a_sync_whose_lease_no_longer_holds_writes_no_file_of_the_lease`); a run that begins while the slot holds another
known lease syncs nothing (`Ran::AnotherLease`, an outcome of its own, never an error of a code another refusal may
share), its requests are skipped and the session opens anew for that lease once, also when a stamp that found the lease
came first
(`a_run_of_a_session_whose_slot_holds_another_lease_syncs_nothing_and_the_session_opens_anew`,
`a_refused_run_and_a_stamp_at_once_open_the_session_anew_once`), as the return took the files of the lease before
and this run synced no worktree of the new one. A session that opened while the epoch of its slot could not be told acts
under no lease it knows, and its runs and operations write no file of a lease, nor a field of one in the settings
(`session::lease_writes`, `SettingsService::set_repository_fields`): the slot may hold another lease by then. Once its
slot reads a lease it is of another lease (`session::holds_another_lease`, the one rule of a run and of a stamp), and
the first run or stamp that finds it opens it anew under that lease, whose next sync writes
(`a_session_opened_under_an_unknown_epoch_writes_nothing_of_a_lease_and_opens_anew_once_the_slot_reads_one`): before,
it wrote nothing of its lease while it lived, so its slot never showed "Last synced"; a session of a known lease whose slot reads no
epoch for a while writes nothing meanwhile and opens nothing anew
(`an_epoch_that_cannot_be_read_writes_nothing_and_opens_nothing_anew`). So do the intents of a window and `brd`: Update Project, the undo of a
rewrite and a dismiss name the epoch of the view they were asked on, are refused (`plan_changed`) on another epoch or
on a slot that holds another lease than their session opened under, and write under the lease of that view
(`under_its_lease`, `Sessions::lease_guard`;
`an_intent_of_a_slot_leased_again_writes_nothing_into_the_files_of_the_next_lease`); one of a session that opened while
the lease of its slot could not be told, asked once the slot reads one, is refused with a code of its own
(`lease_read_again`, `AnotherLease::ReadAgain`), as the lease may be the same, and its refusal opens the session anew
under that lease (`Message::LeaseRead`), without the run or the stamp a worktree never synced may never have: at once,
or, while a run is in flight, once it ended, as a run is never cancelled (`Actor::reopen_for_lease`). The same ask runs
on the view the window gets then, without a sync before it, a rewrite's neither
(`an_update_of_a_session_that_knew_no_lease_is_asked_again_on_the_view_of_the_lease_read`,
`an_intent_of_a_session_that_knew_no_lease_opens_it_anew_under_the_lease_read`,
`an_intent_of_a_session_that_knew_no_lease_opens_it_anew_once_the_run_in_flight_ended`). The hide of the Landed
island is the session's own, after its successful sync under the lease it opened under (`SessionHost::hide_landed`,
`domain_policy::landed_island`); the sightings of the windows stay across the reopen of a session that knew no lease, so
the next sync hides what was seen under the lease read, and go with the report of another known lease
(`the_island_seen_before_a_reopen_hides_under_the_lease_read_only_for_a_session_that_knew_none`). `brd` writes under the lease
of the slot as the command started (`RepoContext::lease`; `a_command_in_a_slot_writes_nothing_of_the_lease_once_the_slot_holds_another`).
The check of the guard and the write hold the lock of the lease (`lease.lock`), which the forget of the return and of
the get that reuses the slot takes before it removes: a write that passed its check lands before the forget, which
takes it out, and one after the forget sees the epoch of the next lease, as the forget of the get comes after its
reservation changed it (`a_forget_between_the_check_of_a_write_and_the_write_takes_out_what_the_write_wrote`); a write
between the forget of the return and its end, while the epoch still names the lease, goes with the forget of the get.
A removal of a file of the lease that is not there takes no lock and asks no guard (`remove_lease_file`): found gone
before the lock, it comes before a write that makes the file again, as one that took the lock first would. Every sync
removes the mark a build before named by the hex of its prefix, almost never there, and until 2026-11-17 took the lock
for it: a holder file written and removed beside the operations registry at each sync, and a wait of up to 10 s
(`LEASE_LOCK_TIMEOUT`) behind another process at the end of the sync
(`a_mark_of_a_prefix_marked_already_takes_no_lock_of_the_lease`). In a full E2E run the events of the watch of the
registry fell from 71 581 to 61 354 with it, those of the holder file of the lease lock from 28 466 to 18 061; the
writes take the rest of its locks: the first mark of each worktree and the landed state (`landed::save_state`).

**The notes of a lease** (`lease_pool::lease_notes`, `brd lease notes`): the logs, probes and patches of the session
that holds a lease, which the lead or a reviewer may need after the return. Each lease has a directory of its own in
the pool directory, beside the slots, `<pool dir>/notes/<lease id>/`, and a record beside it (`<lease id>.json`: the
holder, the slot, the branch, when it was got and returned); the get makes them and links `notes.local` of the
worktree to the directory, and the return removes the link and records the return, so the next holder of the slot
starts with an empty `notes.local` and the notes stay. In the pool directory, not in `$GIT_COMMON_DIR`: the sessions
that lead agents may read the pool directory, and Claude Code matches a link by its target too, so notes under
`<repository>/.git` asked the user for every read of a lead (one such prompt stopped a team of agents for a night).
`notes` is no number: no slot (`<pool dir>/<n>/<name>`), clone leftover, trim, disk report or list of the pools of the
machine takes it for one, and the trim deletes the number directory of a slot, never more of the pool directory. The
root follows from the slot, `<pool dir>/<n>/<name>` → `<pool dir>/notes`, where that is a pool directory of Branch Deck
(the one of the config, one of `~/.branch-deck/pool`, or one whose root has the marker `.branch-deck-notes` that every
get writes): a worktree that `brd lease adopt` kept elsewhere, `~/work/2026/repo-wt`, takes `notes` of the pool
directory of the get, never the user's `~/work/notes`. So no file names the root, and a reader (`lease_notes::NotesRoots`)
looks in the root of each pool directory a slot of the state lives in and of the pool directory of the config where it
knows it (`brd lease notes`, the trim, the status, the keeper of a host), then in `$GIT_COMMON_DIR/branch-deck/notes`,
where a brd before kept them: those stay there, read and expired, never moved, and the read of that place goes once
the last of them expired. The return closes the notes where the link of the slot points. A fetch of brd-host writes
through `notes.local` only into notes whose record names its checkout as the slot (`links_to_lease_notes`). No git runs for them. The link is kept out of git twice: the get adds `/notes.local` to `info/exclude` of the
repository where that file lacks the line, so no `git add` takes it, and the status of a slot (`slot_changes`) never
counts an untracked `notes.local` nor a file in it (`status.showUntrackedFiles=all` names each file of a directory), so
a return, a takeover and the dirty check of a get pass also where `info/exclude` lost the line. The return takes the notes out before it discards anything (`--confirm-preserved`), as its `clean -fd`
would delete a directory of notes that nothing ignores, and a clone of a template slot leaves `notes.local` out. Where
the system makes no link (Windows without the right to make one), `notes.local` is a directory of the worktree, whose
entries the return moves into the directory of the lease; a `notes.local` that an earlier lease left in a slot (a
return that could not move it, a brd before the notes) is moved by the next get into notes of its own
(`left-<uuid>`, returned at once; its record first, so the directory is never one without a record). The slot and the
notes may be on two volumes (a worktree that `brd lease adopt` kept where it was on another disk), which no rename
crosses (`EXDEV`): each move goes through `fs_retry::move_path`, which copies there
beside the target, renames the copy into place once whole and then removes the source, so a failed copy leaves the
source whole and no half directory of notes. A get whose notes fail removes the link and the empty directory it made
and goes on without notes. The notes of a returned lease expire `branchdeck.leaseNotesKeep` after the return (`14d` by
default, `0` for ever): `brd lease trim` (one `config` of each pool) and the keeper of a host delete them, never those
of a lease the pool holds, and none where the state of the pool can't be read, since it names the held leases; a
directory without a record (a get that stopped before it wrote one) expires by its modification time, only in a marked
root or the old place. A record names its repository (`repository`), and the expiry and `brd lease notes` take only
the notes of their own (a record without it by its slot): two repositories may share one pool directory, and the
state of one names none of the held leases of the other. `brd lease disk`
counts them (`notes_bytes`), `brd lease status` names them for each lease.

**The notes of a holder without a lease** (`lease_notes::open_holder_notes`, `brd notes --holder`): a lead that
coordinates its lanes from the shared checkout, or an investigation, has no lease, so no notes of one; on 2026-12-06
such sessions of the monorepo kept 36 GB in `notes.local/` of the shared checkout, where Bazel loaded the copies of
trees with build files (`bazel query //...` failed) and a session deleted a lead's briefs with its own. Their notes are
in the same root as those of the leases, `holder-<name>/` and its record `holder-<name>.json`, made by the first
`brd notes --holder` and found by each later one from any checkout of the pool (`NotesRoots::find`), which moves
`touched_at`. The name is plain (1 to 64 lowercase letters, digits, `.`, `_`, `-`, a letter or a digit at both ends):
one directory, no flag, one spelling where the file system ignores case. `find` reads every repository's records, so
one of another repository of a shared pool directory is refused (`NotesOfAnother`), never written over. No link: a
link in the shared checkout is in the workspace of Bazel, which follows it, and every checkout of the pool finds the
path itself; nothing goes into `info/exclude`. The record has no `slot` (`skip_serializing_if` empty), which every brd
before requires: such a brd reads no record of them and, seeing the record beside the directory, does not take it for
one without a record either, so it never expires them `leaseNotesKeep` after their first run. They expire
`leaseNotesKeep` after their last use, the later of `touched_at` and the newest modification inside: a lead writes
into them without a `brd notes` each time. The expiry walks only the notes whose `touched_at` is past the keep
(`newest_modified`), links not followed, and stops at the first entry newer than the keep, so notes in use are never
walked whole; `returned_at` of `expired_notes` is that last use. `brd lease notes` lists them in `holder_notes`, as
they have no slot and no lease to hold; the status of the pool names none, as they are no lease.

**The epoch of a worktree** (`lease_pool::epoch::worktree_epoch`, `domain_types::worktree_epoch::WorktreeEpoch`): the
path stays too, and the app keeps what it records of a worktree by its path. The epoch is `Lease` with the id of the
lease the slot holds now (`returned <n>` of a free slot, by the number of its last return, and
`returned <n> reclaimed <lease id>` while its record of a reclaim or a takeover names a lease), `NotASlot` for a worktree
that is no slot (the main checkout, a worktree of `git worktree add`, a submodule and a checkout of a separate git
directory, whose `.git` file names a git directory without a `commondir`, a path that is no git worktree), and
`Unknown` when a file that tells could not be read or parsed. It is read without git and without the lock of the pool: the `.git` file
of the worktree, its admin directory and the state of the pool, which every writer replaces by a rename, and of that
state only the path of each slot and the id of its lease or its last return (a state a later build wrote, with a state
of a lease or a field this build does not know, still tells it). The parse of a state is kept by its bytes, and what a
worktree names by those of its `.git` file (a size, a time and an inode tell a change apart on APFS only: Linux keeps
times by the millisecond and gives an inode again, Windows has none): an unchanged slot of an unchanged pool reads two
small files and parses nothing, and a first read with the parse of the pool of idea-1 (16 KB, 15 slots) takes 1 to 8 ms
under load. Every record of the app by path is of the epoch it was recorded under, and one that names another known
epoch is of an earlier lease and counts as absent (`WorktreeEpoch::outdates`); `Unknown` decides nothing, so a failed
read never forgets a record. The writer of the settings names the epoch in each entry of `repositoryState` it writes
(`EPOCH_FIELD`; the host gives it the function, `give_worktree_epochs`), an entry under `Unknown` keeping the epoch it
names, and forgets an entry of another known epoch before the key leaves it (`snapshot`, `changes_since`, `value`, the
change of a `set`), the epochs read before its mutex is taken, and only an entry that still names the epoch it named
when the read began (a write of the lease now may come between); an entry that names no epoch (a path outside a pool)
stays.
So `synced_before`, "Last synced", the room of the loading table and the settled layout are of the lease now. A frame
names its epoch and seeds only a session of the same known epoch (`CachedSession::seeds`); under `Unknown` it seeds
nothing and the session saves its frames under the epoch the frame names. A window that comes back to a session kept
idle under another known epoch gets a new session (`Sessions::close_of_another_epoch`, one read per subscription;
`a_window_that_comes_back_to_a_session_kept_under_an_earlier_lease_opens_a_new_one`), never under `Unknown`. A window
that shows a slot while it goes back and an agent leases it again hears of it by the stamp each `brd lease return` and
`get` touch: a stamp of a watched session reads the epoch with `synced_before`, and under another known one the session
opens anew for the new lease by the code of an open (`Actor::reopened`: `Actor::new` and `open`, so its table, its
facts, its sync scheduler and the state of its frames are what an open makes, the scheduler of the facts hears it close
and its windows watch it again, and the answer of a read of the lease before applies to it no more), in a new epoch of
its view, right after the message of the stamp, before any other (`reopen_now`). A run in flight cannot be cancelled:
the session opens anew once it ended (`reopen_after_run`, `finish_run`), its table dropped, the requests it served
told its end, the follow-up and the recheck of the session before never run (`SyncScheduler::abandon`, answered
`Skipped`), and the scheduler of the facts hears the session close at the stamp already, and again as it opens anew
(`a_stamp_under_another_lease_during_a_run_opens_the_session_anew_once_the_run_ended`): a window that left and came
back during the run while the epoch could not be told watched the session of the lease before again, and the task the
scheduler made for it ends there
(`a_window_back_during_the_run_before_a_new_lease_hears_the_session_close_again_as_it_opens_anew`); a check of the inputs in flight
holds nothing of the worktree, so the session opens anew at once, the requests it served answered `Skipped` and its late
answer dropped by the new session, which is checking nothing (`InputsRead`,
`a_stamp_under_another_lease_during_a_check_opens_the_session_anew_at_once`). Each window keeps its
subscription and gets one patch from the version it holds into the new epoch, with no change, which applies to no view:
the page reads the snapshot and takes it as the view of another session, as on a switch (`installAnother` and
`forgetRows` of `src/model/store.ts`; every store that names a branch forgets what it held of a row, `row-store` of
`pnpm lint:arch`), and the mirror of the bridge of an IDE reads the view of its window anew (`get_snapshot`),
so the window shows the Ready to Sync card and nothing of the rows of the lease before. An intent the page asked on the
rows before runs on nothing of them: a rewrite names the epoch of the view its table was seen in (`TableWitness::epoch`),
and one of another epoch than the session's is `plan_changed` before anything is admitted to write
(`a_rewrite_asked_on_the_rows_of_a_session_before_it_opened_anew_is_refused`), as a rewrite by a branch's name would
take the branch of the same name of the new lease for it; every other intent is planned again on the session it runs
in and runs only on the fingerprint of its plan (`operations::witness`: the tips of the refs it moves, the pull
requests and robots it reads), so it has no plan before the first sync of the new lease and a changed one after it. The collapsed stacks of a recent project
are of the epoch too (`COLLAPSED_STACKS_EPOCH_FIELD`): roots of the lease before would collapse stacks of the same
names of the next. The id, not the time of the lease: a get, a return and a get within one second are two epochs.

Takeover: on 2026-10-29 a get cloned a new slot of idea-1, 16 GB and more than 15 minutes of checkout, while six
slots of the pool had a `ready` lease of a dead holder, four of them with nothing unlanded: the get only named them
(`idle_leases`), and no user reads the answer of a get an agent ran, so the pool grew by one clone for each dead
session. After the free slots, before it takes the clones lock, the reserve now takes an idle lease (`reserve_idle`):
`ready`, its holder gone, no host slot, no process in its slot but its Bazel servers, and quiet for an hour, its get
and the last move of its HEAD (the last entry of `logs/HEAD`, no git; not the mtime, since a `git gc` writes the reflogs
of all worktrees again), so a holder recorded as a wrapper that exits at once
(`cargo run`, `pnpm`) does not lose the lease its agent just began. The get's `preparing` lease keeps the idle one
(`taking_over`) while the check runs (`check_idle`), under the clones lock only when the get took it to add a slot,
cheap things first:

1. the verdict of the check before, while it holds (`IdleCheck`: the tree work while the slot's `HEAD` and reflog are
   unchanged, local changes also while the stat of one of their paths is and until they are quiet, the commits also
   while the home tip is; one `rev-parse`), so an idle lease with work costs a get one process, not a `status` of 1.4M
   files;
2. the commits the home branch lacks, `log HEAD --not refs/heads/<home> <leased commit>`: the home branch only, since
   the lease's own `-b` branch holds them, each proven by the landed rule of the return (`landed_work`, above);
3. a git operation in progress in the slot's git dir (`rebase-merge`, `MERGE_HEAD`, `sequencer` …; `status` shows
   none) and its resolve session (one `show-ref`);
4. one `status`.

Work gives the lease back with the check (`idle_check`), from the get's own copy, so a brd that wrote the state without
the field loses nothing; the get skips it as `idle_with_work` and goes on, at most two full checks per get. A get that
dies while it checks leaves its `preparing` lease with `taking_over`: every reader that acts on an abandoned lease
(the reserve of a get, the mark of `brd lease clean`, a return, the status) puts the idle lease back
(`settle_abandoned`), never a free slot. The commit point is under the pool lock: the lease still the get's and the
slot's mark as the check found it, so a commit of a resumed session meanwhile stops the takeover; the idle lease then
becomes the record of the slot (`Slot::reclaimed`), and a get that dies after it leaves a free slot, as its work
landed. Then the get returns the old lease as a return would (its seeded paths, HEAD detached, its branch kept, the
clean rules of the source moved into the trash), stops the Bazel servers, and moves the slot by the diff. It leaves its
trash for the next return or clean (the trash of a run that is gone, `Trash::sweep`), so a get stays as quick as a
reuse; a get below the minimum free space sweeps it first. The fill of the host slots takes over nothing: the trash of
the agent's process would outlive every return. `brd lease reclaim --idle` applies the same check to every idle lease,
with a CAS on each, and returns it at once; it deletes the trash of all of them once the last one is free, as `brd lease
clean` does, so no idle lease waits for the delete of the build output of the one before it. A ready lease whose get
recorded no holder process can't be idle, since nothing tells whether its session runs: the reclaim names it
(`skipped`, `holder_unknown`) for the user to return, rather than leave the pool silently one slot larger.

Local changes alone (`idle_changes`): on 2026-11-25 two slots of idea-1 kept the probe changes of a gone research agent
(41 and 2 paths, no commit), and gets cloned beside them. A lease whose only work is local changes that no path touched
for `branchdeck.leaseIdleChangesAfter` (`12h`; the mtime of each path, of a deleted one its nearest directory, each
untracked file by itself, the later of the mtime and the ctime, so a `tar x` of old files counts now) gives its slot to
the get or the reclaim once the changes are patches in its notes. The get gives the clones lock up first, its ticket
busy, so the next get of the queue adds its slot meanwhile. Up to the commit point no file and no entry of the index of
the slot changes (a `status` may refresh its stat data): a `status --untracked-files=all --no-renames` (warm where the
repository configures `all`), the stat of each path, what a patch can't carry (an unmerged entry, a directory with
`.git`, a changed `.gitignore`, a deletion or a type change that something else stands in for, a `filter` attribute, an
`ls-files -v` tag of assume-unchanged or skip-worktree, no notes, changed files past the bound by their stat, before
`add --all` writes an object of each), then a copy of the index in the git dir of the slot: its `write-tree` is the tree
of the index, its `add --all` (`core.safecrlf=true`) and `write-tree` the tree of the slot, `diff-tree --binary` of each
against HEAD the two patches (`changes.patch`, `staged.patch`; a gitlink in either refuses,
`branchdeck.leasePreserveMax` bounds them). The patches hold no ignored file, and the discard puts the ignore rules of
HEAD back before its clean: so a changed `.gitignore` refuses, as its clean would delete a file that only the new rules
kept, and so does a deletion or a type change whose path stands in another form, or under a parent that is no directory
now (`SlotChange::is_replaced`: a file that left the index, a directory with an ignored file in place of a file, an
ignored file in place of a directory), which `reset --hard` would overwrite or remove. The proof of a refusal holds the
stat of the index too, so a lifted skip-worktree bit ends it, and the patches go to `.branch-deck-preserved/`, which a
preserve that keeps the lease removes whole. Every git of a private index runs with `core.splitIndex=false`: a split one
would write its shared index into the git dir of the slot. The proof of each patch is a new index of HEAD, its `apply
--cached`, and its `write-tree` equal to the tree of the slot or of its index. A second `status` then must find each
path with its stat, so an edit during the preserve stops it, and a scan must find no process of another session in the
slot. A preserve that does not take the slot leaves no patch and no record, and records its failure in the check, whose
next preserve waits an hour. The record of the notes names the patches (`preserved`, `preserved_at`) before the commit
point, so neither a killed process nor the next get loses the pointer; the notes expire after the later of the return
and the preserve. The commit point, a CAS under the pool lock, names the patches in `Slot::reclaimed` and marks the slot
dirty with its proof (`DirtyCheck`): a process killed or failed before the discard leaves a free slot that no get takes
and no eviction deletes, and the lease never comes back, as a later preserve of a discard cut short would take part of
the changes for all of them. The discard is the one of a confirmed return (`reset --hard`, then the clean of the
untracked files), after the close of the notes, whose directory the `clean` would delete; the end of the get or of the
reclaim clears the mark. A verdict of local changes holds by the stat of its first 8 paths and the two ignore files, as
the proof of a dirty slot, and until the changes are quiet (`quiet_at`): a change restored by hand moves the stat, and
the next get checks the lease again.

A resumed session of the old holder must not work in the slot its lease lost. Every command of `brd` checks it in the
resolvers of its context (`refuse_reclaimed`, one read of `leases.json`): in a slot with the record, a write of
another session than the one that holds the slot now, told by the process the lease was got for (its pid and start
time an ancestor of `brd`, `ProcessScan::has_ancestor`, a scan only in such a slot, on Windows the snapshot of the
process list; a chain cut below the init process refuses nothing), is `lease_reclaimed`, naming both
leases, the home branch, the old branch and `brd lease get` as the next step; `brd workspace`, the first command of a
session, refuses too, a read passes. A session whose new holder died too can't be told from the old one, and nothing
is refused there; the slot is idle again.

A resumed session of a live lease runs as another process than the holder its get recorded, so without more its lease
stays idle while it works, and a get could take it over in an hour with no process of it in the slot. `brd workspace`
and every command that writes the worktree or the branch of its slot, past `refuse_reclaimed`, make the session of brd
the holder (`rebind_holder`); a command of the pool (a get, a reclaim, a clean, a trim, an adopt, a return by id or
holder) does not, as it writes other slots. Only inside the slot (the working directory of brd, so a coordinator's
`-C` changes nothing), only a `ready` lease of an agent whose holder is gone and that no get takes over, only without
the `reclaimed` record, which would else let a resumed session of the old holder take the lease of the new one, and
only when no process between the session and brd owns a terminal: it leads its session and has a controlling
terminal, as the shell of a tab, of a pane of tmux or of the terminal of an IDE does, so the shell of a person takes no
lease, while the command shell of an agent that only inherits the terminal of its TUI leads none. The state is read
first; the list of the processes (`Ancestors::of_this_process`, without their working directories and arguments) and
the pool lock come only for a gone holder, and the write is a compare-and-swap of the lease. A lease got by a takeover
keeps the record and is never rebound, and neither is a session that works only through `-C`.

Where the commits of a lease land is part of the lease: the get records the source checkout and the branch it had
checked out (`source`, `source_branch`) and prints them as `home` with the session's `next`. Before, the get printed
only `source_head`, and the landing was a `brd pick --from <lease> --follow -C <source>` that only `brd workspace`
named, while the agent instructions of the repository named `git rebase master` and `git merge --ff-only`: on
2026-10-26 a session whose master had moved compared the commits by hand and rebased its lease with `git rebase
--onto`. `brd lease pick` inside the lease is that pick, the paths and the branch from the lease
(`lease_pool::lease::ready_slot_at`, no git), with the branch as part of the pick's request (`PickRequest::
expect_branch`): `check_pick` refuses another branch checked out in the source as `PickRefusal::BranchSwitched`
(`home_branch_switched`), and `recheck_pick`, which compares the branch under the lock, sends a switch back to that
check, so the commits never land on a branch the user switched to. It replays onto the tip as it is then: a commit
tested on an older tip lands without a test on the new one, and a conflict comes back to the lease: the lease is
updated onto the tip of its home branch ("Update project", onto a local branch), a resolve session opens there, and
its finish names `brd lease pick` again. An update that applies at once because its words resolved what the pick
could not (`update.resolved`) lands nothing either, with or without `pick_requires_check`: on 2026-11-23 such an update
merged a hunk of Rust by words, the same `brd lease pick` landed it, and the merge had dropped a call, so master did not
build for 30 minutes. A merge of words of code is a guess that no build has seen, so `conflict.next` names the files
(`update.verify.paths`) and says to build and test in the lease, then pick again. Only an update that resolved no
content is picked again in the same call: the conflicting commits dropped as present (`dropped`), or no conflict left
on the tip; a generated file that git merged without a conflict (`verify.regenerate`) is a merge of git as a pick
makes it, not a resolution. While that session is open (one `show-ref` of its ref) `brd lease pick` refuses
(`resolve_in_progress`): a pick that lands meanwhile would leave the session stale.

An agent almost always ends a lease with `brd lease pick` and then `brd lease return`. The follow of that pick moves a
lease the return frees at once, and in the IntelliJ monorepo (1.42M index entries) it costs a full unpack_trees of the
lease's index under the lock (its `read-tree -m -u`, about 6 s of CPU), the check of the lease's paths before it and
the refresh of that index, 7.6 s without fsmonitor; before the check by paths it cost two of the four unpack_trees of a
pick. `brd lease pick --return` is the pick without `--follow` and the return of the lease in
the same process (`bd_cli::lease_pick::returned_after`), after the pick released the repository lock: the return takes
only `leases.lock`, so no lock of the pool is taken under `branch-deck.lock`. The proof that the work landed is the
pick itself: the commits of its range, which it landed or found on the branch (`PickOutput::landed_range`), are landed
by the pick (`landed_work`, `Proof::Picked`) and no rung runs for them; a commit outside the range, one the lease got
after the pick read its HEAD, goes through the rungs and is refused when none proves it. Every other refusal of a
return stands (a process, local changes, an open resolve session, `--stop-own`), and keeps the lease
(`return_refused`, the exit code of its code) though the commits landed. The slot is freed at the HEAD the pick read
(`source_head`): the undo token has no `+follow`, so `brd undo` moves only the home branch back, never a slot that a
get may have leased since, and the answer names that HEAD, which holds the lease's commits after such an undo
(`a_lease_pick_with_return_lands_the_commits_and_frees_the_slot`; the processes: `a_lease_pick_that_returns`).

A lease builds with the build config of its own tree: the cargo config and the toolchain at any depth, the `profile`
table of a root manifest, the `[host]` table that a remote run reads from its commit. No task edits these files, so a
holder that works for hours without a pick does not see that its home branch changed them (on 2026-11-15 master turned
off `split-debuginfo` on macOS, and leases 1 to 5 commits behind it kept the old config). `brd workspace` in a lease
names them in `home.build_config_changed` (`lease_pool::build_config`), and the skill runs it when a session resumes
and before a full build. The read is one `diff-tree --merge-base HEAD refs/heads/<home>` beside the `status` of the
shared checkout (`git_ops::paths::changed_paths_since_fork`), filtered by name as git's output is parsed. It uses the
fork point and not `source_head`, since a follow never moves `source_head`: after the first pick every later home
change would look like drift. A diff since the fork point still names a file that the lease has as the home tip has
it: after `brd update` rebased the home branch, the copies of the lease's own commits. So one `cat-file` compares the
blob of each named file in the lease HEAD with the home tip. A table entry also reads the blob of the fork point: a
`Cargo.toml` whose dependencies the home branch changed, while the lease changed its `profile` table, must not count.
A failed read (no merge base, a home branch that no longer exists) omits the field, since it is a hint.

A repository can make the pick land only what was built: `pick_requires_check = true` in `[lease]` of its
`.branchdeck.toml`, read from the checkout the commits land in. Agents reported a green build that ran before their
last edit, and a pick landed a tree that did not compile (the IntelliJ monorepo, 2026-10-27). So the check tool, not the
agent, says what it built: `bt` appends a line with the tree it saw to `bd-checks.jsonl` in the git dir of the
worktree, only for a green run whose tree was the same before and after the build (`lease_pool::check_record`). The
gate is the pick's (`bd_update::pick_command`), not the lease's: an agent ran `brd pick --from <lease> --follow`, which
the help named as what `brd lease pick` runs, and landed past a gate that only `brd lease pick` had (2026-11-05). The
pick compares the records with `HEAD^{tree}` of the source worktree: one `rev-parse` of its git dir, HEAD and tree
(`git_ops::revs::worktree_head`), and for a stale tree one `diff-tree -z --name-only` that counts the files changed
since (`git_ops::paths::changed_path_count`). A tree that no record names is `unchecked_tree`, which names the first
10 files changed since the last check; `--allow-unchecked <reason>` lands it anyway and says why. A pick of revisions
names no worktree whose records brd could read, so it needs the reason too. The pick expects the source's HEAD to be
the commit it checked (`PickRequest::expect_source_head`, which `recheck_pick` holds under the lock), so a commit made
between the check and the lock is `head_moved`, not an unchecked landing. An update that applies after a conflict
makes a new tree, so the pick waits for a record of it. Without the setting the pick reads nothing.

A record of an older tree carries over a clean update onto the branch the commits land on (`check.state:
carried_over`, `git_ops::carried_check`). The record names the exact tree, so an update of the lease onto a newer home
branch threw it away, and 21% of the picks of the IntelliJ monorepo (36 of 168 on 2026-11-23) passed `--allow-unchecked`
with "green on its own base, then a clean replay onto master". For a stale record that names its HEAD, two `merge-base`
find B, the base of the record's HEAD on the target branch, and the base of HEAD on it; when they differ, `git
merge-tree --write-tree --merge-base=<B> <record tree> <base>` merges the checked change onto the new base, and when
that is `HEAD^{tree}` the check counts, and one `rev-list --count` names the commits of the target in between that no
check saw (`untested_master_commits`). The record's tree, not its HEAD: `bt` records a worktree with local changes.
The test is the tree, not a patch-id: exact for binaries and whitespace, and an update that needed a resolution (by
words too) writes a tree that the merge of git does not, so it still waits for a check of the new tree. It is the
merge break the gate never stopped (below): the commits of the target come in as the pick onto a moved tip would bring
them. `check_carries_over = false` in `[lease]` turns it off. The target is the home branch of a lease, else the branch
checked out where `brd pick` runs; it is read only for a stale record.

A pick that lands nothing passes the gate without a record. A lease with no unlanded commit must follow its home
branch at once when the branch changed the build config, and a build on the old config first is the result that the
hint of `brd workspace` exists to stop. So a tree without a green record does not stop the pick before its check.
The gate sets `PickParams::land_nothing` instead, and the core refuses a pick that would land a commit or that
conflicts (`UncheckedTreeRefused`), which the command words as `unchecked_tree`. The core checks this in each check
before the lock and again in the check under it, so a commit made after the gate never lands unchecked. The refusal
now costs the git of the check of the pick, where before it cost only the `rev-parse` of the tree.

The gate stops a stale claim: a green run that ended before the last edit. It does not stop a merge break: a pick
onto a tip that moved since the check, without a conflict, lands the lease's commits on a tree that no record saw.
It does not judge coverage either: a test of one class counts as much as a build of the whole tree, and the record
names what ran so that a person can judge it.

A repository can also make the pick check the message of each commit it lands: `[commit] check` of its
`.branchdeck.toml` (`"patronus"` or regexes of its own, `commit_rules`). An agent landed a subject in the IntelliJ
monorepo that the rule of Patronus rejects, and only CI found it (2026-11-06). The pick reads the file of the target
checkout without git, as the gate above. Of `.patronus/config.yaml` it parses only the top-level
`commitMessageFormat` block, and that content fails open with the cause in `message_check_skipped`. The check of the
pick (`MessageGate` in `PickParams`, `update_core::pick`) reads the messages and the changed paths of all picked
commits with one `log --no-walk=unsorted --stdin -z --name-only --no-renames` (`git_ops::commit_list::read_messages_and_paths`),
before the lock, and keeps them for a check made again on the same commits. Each message is the one the baseline gets
(`git_ops::copy_commit::virtual_message_of`, the `(branch)` prefix stripped), the autosquash markers cut. A STRICT
one is `message_format` before the lock, nothing written; `--allow-message-format <reason>` lands it anyway. The same
check, with or without rules and in a dry run too, refuses a picked `(parent/leaf)` prefix whose parent is the branch of
the baseline or the checked out branch (`baseline_parent`): no git, the subjects of the replay suffice.

Which processes keep a slot busy was learned from 27 sessions of idea-1 (2026-10-19 to 24) whose returns were
refused: mostly the Bazel server of the slot, then git's maintenance, the `caffeinate` of Claude Code and the `jq` of
`brd lease return | jq`. The agents ran `ps` and `lsof` to tell them, some killed them, a kill was refused by the
classifier of their harness, and some gave up and left the lease. So the scan leaves out what cannot hurt the slot,
and a refusal names the rest with their argv and kind (`processes`).

- The session that runs `brd`: `brd`, its ancestors and every process of their process groups. The shell of an agent's
  tool call leads a group, so the other commands of its pipeline are in it; the `caffeinate` of the agent is in the
  group of the agent. A background task of the agent leads a group of its own and counts.
- git's background maintenance. A commit in a slot starts `git maintenance run --auto --detach`; it and its git
  children (`git repack -d -l --geometric=2 --write-midx`, `git multi-pack-index write`) keep the slot as their
  working directory for 2 to 17 minutes in idea-1 (`gc.auto 50000`), and write only the shared object store. Told by
  argv (a `git maintenance` or a `git gc --auto`, and every git below it in the parent chain); the return names them
  (`maintenance`). The detach of HEAD retries for up to 10 s while `HEAD.lock` of the slot exists, which `pack-refs`
  or `reflog expire` of a `gc --auto` holds. A repository can move the repack between leases: `maintenance.auto`
  false keeps every commit and fetch from starting it, and `branchdeck.leaseMaintenance` true makes each return start
  `git maintenance run --auto --detach` in the common dir once the slot is free (`maintenance_started`); `--auto`
  runs only the tasks whose thresholds passed. git's own switch is not the signal, since the fixtures of the tests set
  `maintenance.auto` false only to keep maintenance out.
- `caffeinate` of another session: it holds a power assertion and opens no file.

A Bazel server of the slot (its argv has `--workspace_directory=` the slot or a directory in it, `community/` in
idea-1) keeps no lease: Bazel derives its output base from the workspace path, so it serves only that slot (every
server of the pool had its own, `MonorepoBazel/<md5 of the path>`). Once nothing else refuses, the return sends it
SIGTERM, waits up to 30 s and names it in `stopped_servers`; the output base stays, and the next lease of the slot
finds its disk cache. No other process is signalled, and any other process in the slot refuses the return before a
server is. Windows has no process scan and no signals (issue #159: a server held several GB after the return): there
the servers are found by their output base (`lease_pool::bazel_servers`). A workspace is the slot or a directory
right in it with `MODULE.bazel` or `WORKSPACE(.bazel)`; its `bazel-out` link (`bazel-out`, or `out/bazel-out` with
`--symlink_prefix=out/bazel-`) names `<output base>/execroot/<name>/bazel-out`, and Bazel writes the pid of the
server into `<output base>/server/server.pid.txt`. A pid that is gone, or whose process started after the file was
written (a pid the system gave away since), is no server. The return runs `bazel --output_base=<output base>
shutdown` in the workspace instead of SIGTERM, the clean stop of Bazel, killed after the 30 s, and waits for the pid
as elsewhere; the pid itself is never signalled. The shutdowns of the servers of a slot (the slot and `community/` of
the monorepo) run side by side, each with the whole 30 s: until 2026-10-31 they ran one after the other within one
30 s, so a slow first shutdown left the second only the rest of it. `bazel` is looked up as `cmd` looks it up, with the extensions of
`PATHEXT`: Bazelisk installed by npm is a `bazel.cmd`, which `CreateProcess` never finds, and the return then waited
the 30 s for a server nothing had asked and refused it as one that did not exit. A `bazel shutdown` that can't run or
fails is not waited for: its server keeps the slot busy at once, its `stop_error` naming the program and the error. A
server whose link is missing or named otherwise is not found and keeps running, as before. There is no flag to keep a server: `--keep-servers` turned the stop into a refusal that could never pass
while the server ran, and a wrong note that a return stopped a shared server made agents pass it.

A tool of the repository may start daemons of its own in a slot that no command of the holder runs: IDE CLI of the
monorepo starts a guardian per root (`setsid`, its working directory the slot) with a router below it, a shared
IntelliJ server that may serve the main checkout too, and a host per user that only kept the working directory of the
`ide` command that started it (CLI-442 of YouTrack). Each is `other`, and on 2026-12-02 agents asked the user for a
`kill` to return their leases. The repository declares such daemons in `[slot]` of `.branchdeck.toml`
(`lease_pool::slot_config`): `servers` are stopped as a Bazel server is, `ignore` keep no slot busy. A rule names the
file name of `argv[0]` and a prefix of the arguments, never a pattern of the command line, so a search for its text is
no server; a process with a terminal is never declared, nor one of unknown start. The table is read from the main
worktree only: a slot's file is whatever the last lease left. No tree of a server is inferred: only a declared server
whose parent is no declared server gets SIGTERM (the guardian ends its router), the wait covers each declared one,
and a build below a server stays `other`. A supervisor of IDE CLI starts a guardian again about a minute after its
end, so a return that stopped a server scans the slot once more before it acts on it; one that comes back later is
in a free slot, which the next get or trim stops again. Unlanded commits,
local changes and a process of another session in the slot refuse it; with
`--confirm-preserved` the changes go with `reset --hard HEAD` and `remove_untracked`, and the ignored build outputs
stay for the next lease. `remove_untracked` (`git_ops::lease_slot`, every discard of a slot and the clean of a clone)
lists the untracked files with one `status` in the untracked mode of the repository, whose untracked cache serves that
mode alone (2 s in a slot of idea-1; `clean -fd` walks every directory, 49 s, and `ls-files --others` 54 s), and with
none runs nothing more. Each of its `status` may write the index of the slot (`GIT_OPTIONAL_LOCKS=1`), so the
untracked cache and the fsmonitor token stay, and it answers the local changes of its last `status`. Else it removes
the untracked `.gitignore` files it lists, runs one `clean` (`-ffd` for a clone, `-fd` for a discard, which keeps a
nested repository: the work of the holder in it is in no patch of the notes, so the discard fails and names it), and
one more `status` must find nothing, at most four passes: a `clean` judges what is ignored by the ignore files as it finds them
when it starts, so it deleted an untracked `.gitignore` and kept the file that file hid, which then made the slot dirty
(a clone of such a template was rolled back); a `.gitignore` inside an untracked directory, one entry in the `normal`
mode, is found by the pass after
(`a_confirmed_return_discards_the_file_an_untracked_gitignore_hid`,
`a_clone_of_a_template_with_an_untracked_gitignore_is_clean`). The seeded paths are removed, and a branch HEAD is on is detached with a `RefTransaction` (`option
no-deref`, `branch-deck: lease return`). The slot stays at its commit: the next get moves it. The return acts on the
slot only after it reserved it: once every check passed, under the pool lock and with CAS on the lease id, the lease
becomes `returning`, of the return's process. A get leases nothing else for it: one that needs a slot waits for the
return under the clones lock (Lease, above) and leases the slot it frees. A repeat joins (an agent whose tool call
timed out returns again): a return that finds its lease `returning` waits for that return, reading the pool without
its lock, and answers `joined` once the slot is freed (or returns the lease itself once that return failed or its
process died); a return that another overtook (the slot freed, then perhaps leased again) answers `joined` too and
changes nothing of the next lease, also when a check of it refused the next holder's slot. A failed return gives the
lease back as `ready`, and one whose process died leaves an abandoned lease that the next get frees
(`a_return_that_a_retry_overtook_answers_joined_and_leaves_the_next_lease_of_the_slot_alone`,
`a_return_retried_while_the_first_acts_on_the_slot_waits_for_it_and_answers_joined`,
`a_running_return_reserves_the_slot_against_a_get`).

The clean rules (`crates/lease-pool/src/lease_clean.rs`). Cargo never deletes a unit whose hash went out of use, so the
free slots of Branch Deck held 679 GB of stale units, which a prune script nobody ran left alone. The return now cleans
its slot by the `[lease] clean` rules of the committed `.branchdeck.toml`, read once from the source the lease
recorded (the slot's own when the source is gone), after every check passed and before the slot is freed. A rule is
`cargo` (the stale units of the profile dirs of a target dir: the build-dir layout of Branch Deck, `build/<pkg>/<hash>`,
and the classic one of idea-1, a unit the hash of `<name>-<16 hex>` across `deps/`, `.fingerprint/` and `build/`, whose
files go together; a dry run on the idea-1 checkout found 27.9 of the 33 GB of `community/tools/vm/target` stale) or
`delete` (a path, a link as the link, or with `except` the entries of a directory but the named ones); no command, as a
return must not run arbitrary code. A path is normalized and relative, stays in the slot, names no `.git`, crosses no
symlink on its way, and git tracks nothing under it (one `ls-files -z` of all paths): a rule that breaks one is
reported and skipped, and so is a `delete` that would remove the dir of a `cargo` rule, and a second `delete` of one
path (a path has one whitelist, which a dry run and a clone read once). A `delete` of the dir of a cargo rule with
`except` (`{ delete = "target", except = ["debug", "release", "CACHEDIR.TAG"] }`) is a whitelist of the target dir:
agents put their scratch under `target/` (a second target dir of a bisect, an A/B build, logs, patches; about 20 GiB in
one accio slot), which a cargo rule never removes, and so no return and no shrink reached it. It removes the other
entries whole, and the cargo rule of the dir prunes only the profile dirs at and below the kept entries
(`lease_clean::cargo_scope`), so the two rules take disjoint paths in either order: a dry run measures each byte once,
under the rule that then frees it. A rule error never fails the
return. A `delete` moves its paths into the trash, a rename into `$GIT_COMMON_DIR/branch-deck/trash/<pid>-<start
time>-<uuid>/`, a `cargo` rule each stale unit as a whole, the return its seeded paths, and the trash is deleted once
the slot is free, counting its bytes in the same walk: the first return of a slot cloned from the idea-1 main checkout
deleted 760,000 files, longer than the tool call of an agent, and the lease must not stay `returning` meanwhile. The
next return or clean deletes the trash of a run whose process is gone.

A return of `brd` does not wait for that delete either (`lease_pool::trash_sweep`). It renames the trash of its run
`left-…` and starts `brd sweep-trash <root>`, a hidden command, and answers with its pid (`trash_sweeper`). The
sweeper runs in a process group of its own, at nice 19, with its input and output null. Its working directory is the
temporary directory, so no process scan of a slot sees it. The `freed_bytes` of the rules then count only what the
return deleted in the slot itself (`Cleaned::deferred`). A branch-deck return that freed more than 20 GB took 26.6 s
at the median, against 3.5 s for one that freed less than 100 MB; in a fixture with 20,000 files in the trash the
return takes about 0.1 s instead of 1.4 to 1.9 s. On macOS the sweeper throttles its disk I/O (`setiopolicy_np`,
`IOPOL_THROTTLE`), so it takes only the I/O that no other process asks for. The return gives it
`branchdeck.leaseMinFree`. Below 1.5 times of it, where the keeper prunes ahead, the sweeper takes its full I/O again
(`IOPOL_DEFAULT`), at a look once every 256 entries. A get below the minimum that finds a sweeper on its volume waits
for it before it reclaims, trims, shrinks or evicts (`GetStep::WaitForSweeper`): up to 2 minutes, or until the volume
has the minimum. The eviction of a free slot costs a clone of about 40 s later. The keeper ends its relief and its
prune ahead there, and its next round measures again. One sweeper sweeps a trash at a time, by
the lock `<root>.lock` beside it. It sweeps until no directory of a gone run that it can delete is left, releases the
lock and looks once more, so the trash of a return that found the lock held goes too. Every sweep claims a directory
by a rename to a name of its own run before it deletes it (`lease_clean::claim`): the sweeper, `Trash::sweep` of a
return or a clean, and `sweep_gone_until` of a get and of the keeper. What a sweep does not delete goes back as
`left-…`. So two sweeps never delete one directory side by side, and a long run (the keeper) never keeps one under its
own name. A sweeper that cannot start, and a return without a known binary (a test, the E2E server), delete the trash
before the answer. A get below the minimum free space, the shrink, the prune, `brd lease clean` and `brd lease
reclaim` keep their own delete, as they need the space at once.

A link (a symlink, a junction of Windows such
as Bazel's `out/bazel-*`) never goes into the trash: its delete costs no more than its move, and a junction moved there
stayed, since `DeleteFileW` refuses a directory link with the "Access is denied" of a holder (issue #159). It is
deleted in place as the link (`fs_retry::remove_entry`, `remove_dir` for a directory link of Windows) once every other
path removed with it is moved, so a failed move that puts those back never leaves it lost; a link an earlier version
left in the trash goes with it the same way. Only another volume deletes in place: on Windows a rename fails while a
process works in the path or has a file of it open (a shell, a test binary, an
indexer), and a delete in place there stopped at the held file and left half a directory, or half a unit whose
fingerprint cargo then trusted. A path that stays held after the retry of `sync_utils::fs_retry` (about a second,
the helper of every removal and rename, `fs_retry_scan_test.rs`; a read-only attribute, which Windows answers with the
same "Access is denied", is cleared and the call tried again at once, so a read-only file is never taken for a held
one) stays whole, the files of its unit moved before it
go back, and the rule's `error` names it and says that a process holds it: Windows has no process scan to name the
process, and its refusal of the move is the one fact needed. The next clean deletes it once the process let go.
`freed_bytes` counts blocks an APFS clone still shares with another checkout; `brd lease clean` adds
`volume_freed_bytes`, the gain of the volume by `statfs`. `brd lease clean` applies the rules on
demand, skipping a slot with a lease or a process; a free slot it cleans carries a `cleaning` marker under the pool
lock meanwhile, so no get leases it (`a_slot_that_clean_cleans_is_reserved_against_a_get`). The rules are configured on purpose, so both delete by default (the
user's decision): `--dry-run` only reports, `brd lease return --no-clean` applies none, and `--keep` and `--age` set the
parameters of every cargo rule for one call.

The locks of cargo and the stale objects (`lease_clean::ProfilePrune`). A cargo rule that deletes takes
`.cargo-build-lock` and `.cargo-lock` of each profile dir exclusive (`CargoLock`): a build of cargo holds the first
exclusive and the second shared, a cargo before 1.91 the second exclusive, so no build, check, clippy or test build of
that profile dir runs while the rule moves its stale units. A build that starts meanwhile waits ("Blocking waiting for
file lock on build directory"). The rule reads the units before the locks: on a clone of a slot with 3,870 kept units
the read under the locks held a build for 68.7 s. Under the locks it reads each stale unit again and moves it only
when no build wrote it since (`Unit::built_again`). The files are opened to read only, never created or deleted. A
held lock skips the profile dir, and its error names it. The return waits up to `RETURN_CARGO_LOCK_WAIT` (30 s): it
found no process in the slot, so only another clean holds the lock. A takeover and a reclaim do not wait. A dry run
takes no lock. When the trash of the run is on another volume, the stale units go into `.brd-trash/` of their profile
dir, so no delete runs under the locks; that dir goes after the release, and the rule deletes the dirs of gone runs
there. The `keep` newest units count per package and target, as the fingerprint of a unit names its target
(`lib-bd_cli`, `test-bin-brd`): one package builds more current targets than 8, and a unit that a build reads but does
not rebuild keeps its old mtime. In the classic layout of stable cargo, `deps/` names a unit by the crate of its target
and `.fingerprint/` by its package (`deps/brd-<hash>` beside `.fingerprint/bd-cli-<hash>/`), so a unit is its hash
and its group is the package and the target of its fingerprint dir. A key by name and hash made a bin or a library
named apart from its package two units: on a probe of cargo 1.99.1 with 8 commands, a prune with `keep` 8 and age 0
moved the files of 8 current units in `deps/` while all 30 fingerprint dirs stayed, and the 8 commands then compiled
the package 4 times.

rustc names a dir of `incremental/` by the crate and an id of its own (`fs_walk-0917nwb68p6zl`), not by the hash of
the unit. So the rule groups such a dir by its crate, and the library, its check, its test harness and their clippy
checks share one group. Every build script of the workspace shares the crate `build_script_build`. Of that group only
the newest dir and the dirs younger than `age` stay by themselves. A dir also stays while a current unit of its crate
wrote its newest session (`Unit::wrote`): the last built unit of its group (package and target), or one younger than
`age`. An older unit that `keep` holds keeps no dir. In accio slot 2 every group held at most 8 units, so with
`keep = 8` every old unit stayed and kept the dir it wrote: 814 dirs and 22 GB of 32 GB in `target/test-fast`, while
`deps/` held 1.7 GB. The next build of such an old unit compiles its crate in full once. cargo writes
`invoked.timestamp` before it starts rustc and the other files of the fingerprint dir once rustc ended, and rustc makes
the lock of a session (`s-<id>.lock`) at its start. On a slot with 90 dirs and on a probe of stable cargo 1.99.1, the
lock of every dir fell within the run of at least one unit of its crate. A library and its test harness that cargo
compiles at the same time both hold the dir of each other, which keeps more. A dir that no current unit wrote, as its
unit is gone, old or its last compile failed, goes unless it is the newest of its crate.
The rule does not compute the id: it is a hash internal to rustc.

On macOS the dev default `split-debuginfo=unpacked` keeps the objects of rustc (`*.rcgu.o`) in `out/` of a unit, one
set per invocation. rustc deletes the old incremental sessions, but not their objects: on 2026-11-15 a manual pass
deleted 140,254 of them in the branch-deck slots and gave back about 110 GB. A session of `incremental/` links the
objects that the next build of its crate reuses, under new names in `out/`. So in a kept unit the rule deletes an old
object of an incremental compile only when no session of any dir of `incremental/` holds its inode, kept or stale, as
the pass reads them (`stale_objects`). The debug map of an
executable names the members of each rlib, not their objects in `out/`, so a unit that links only an rlib loses every
other old object. Another unit (an executable, a test harness, a build script) keeps the objects of each invocation
that names an inode of its newest mtime. An object of a compile without incremental (`<crate>.<hex>-cgu.<n>`) stays,
as its name tells no invocation. An object goes only when it is older than the newest rlib, rmeta or executable of
its unit, and a unit with none of them keeps every object. The objects are read after the release of the locks,
whatever the `age`, so a build may run meanwhile. Two guards keep what it reads, whatever the compile time. An object
that it compiles is newer than the start of the run, so younger than `age`. An object that it links again from a
session is a hard link, with the old mtime of its inode: on a probe of nightly 2026-10-28, the reused objects of a
second build were 2 s older than its new rmeta, with 3 links each. The newest output is no guard for such a link; the
sessions are. A stale dir of `incremental/` that a build wrote after the walk stays, as built again, so the pass reads
every dir there, not only the kept ones. rustc renames its working session before it writes the rlib and then deletes
the old one, so a session that vanishes during the read is read again by a new list; a read that fails at each of 4
tries keeps every object of the profile dir. The locks are held only for the moves of the stale units. The objects are deleted in place
when the caller empties its trash (`Cleaned::deferred`): a return once the slot is free, the prune of a leased slot
while the lease holds. One count of entries serves all, and none is renamed into the trash: a rename cost 2.0 ms
against 0.87 ms for an unlink. A dry run counts an inode once, when every link of it is a stale object.

Status reads the state file only: one `rev-parse` and one `config` (`branchdeck.leasePool`), no git in any slot.
Adopt registers existing linked worktrees (old Treehouse slots) where they are, after one `status` of each. With
`--move` each goes to the next slot path by `git worktree move`, its fsmonitor daemon stopped first (`stop_fsmonitor_daemon`:
it would watch the old path), which fixes both links of the worktree (a rename on one volume; another volume, by `st_dev`, refuses, since git would copy every file). The path is reserved under the
pool lock by a `preparing` entry of the adopt, so no get or other adopt takes it; the move runs without the pool
lock, under `worktrees.lock` only (a git under load held the pool lock for seconds against every get and return);
the free slot then replaces the entry under the pool lock, or the entry goes when the move failed
(`adopt_with_move_holds_no_pool_lock_across_the_move`). The empty parent of the old directory goes; the Treehouse state is not touched. Bazel derives
the output base from the workspace path, so a moved slot starts with a cold output base.

The process scan (`crates/sync-utils/src/process_scan.rs`) reads the working directory and the argv of every process of
the user: on macOS through libproc (`proc_listallpids`, `proc_pidinfo` with `PROC_PIDVNODEPATHINFO`) and
`sysctl(KERN_PROCARGS2)`, on Linux from `/proc/<pid>/cwd` and `/proc/<pid>/cmdline`, with the process group
(`pbi_pgid`, field 5 of `/proc/<pid>/stat`). It leaves out the session of `brd` (above), and compares canonical paths by
components. On macOS `KERN_PROCARGS2` fails (`EIO`, then `EINVAL`) from the start of an exec until the new program has
its arguments, a window a probe of 300 execs saw in each and load makes long; read in it, a declared server of a slot
was told by the name of its executable, the target of its link, and named `other` (#307). So an argv that does not
read, of a process whose working directory did (one of the user), is read again each millisecond until it reads, the
process is gone or another one has its pid, or 1 s of the scan in all runs out (`argv_after_exec`); a process of
another user, whose argv never reads, costs no wait. Windows has no scan: the outputs say `processes_checked: false`,
and a lease never waits for it (reading the working directory of another process there needs its memory, through its
PEB: fragile unsafe code for a pool that runs on macOS and Linux). It does tell the start of a process by its pid (`OpenProcess`, `GetProcessTimes`; one that
exited while a handle keeps its pid has an exit code), so a lease, a trash directory or a lock record of a gone
process is told apart there too. And it tells the ancestors of `brd`, from one snapshot of the process list
(`CreateToolhelp32Snapshot`: the pid, the parent and the exe of each, no memory of another process), so a get records
the session it runs for (`holder_pid`) and a reclaimed slot tells its holder there too. A parent pid there outlives its
process and may name a younger one that got the pid since: a parent that started after its child ends the chain, and
a chain cut so tells no ancestor and denies none (`process_scan::chain`). So does a shell or wrapper whose parent is no
longer in the list: the bash of Git for Windows runs another program of MSYS by a fork that starts it and exits, so
every process below a bash script (`bash land.sh`, `$(brd …)` in it) has a bash whose parent is gone above it, and a
reclaimed slot refuses nothing there (#326). A program that is no shell or wrapper ends the chain whole at a gone
parent, as nearly every chain of Windows ends (`explorer` under the `userinit` that started it, the services under an
`smss`), so a session there still tells another session's holder apart. A process whose start can't be read there
(another user's, such as the service that runs a command for a remote session) stays in the chain but is no holder:
a lease got under it names none, and the reclaim names it `holder_unknown`.

Code: `crates/git-ops/src/lease_slot.rs`, `crates/lease-pool/src/lease.rs`, `crates/lease-pool/src/clone_dir.rs`,
`crates/lease-pool/src/free_space.rs`, `crates/sync-utils/src/process_scan.rs`, `crates/bd-lease/src/lease_command.rs`.

##### Lease placement

A get places its slot at the HEAD of the checkout that runs it, unless `--at <rev>` or `branchdeck.leaseAt` names another
revision (`lease_pool::lease_at`; a host slot takes only the HEAD). The rev is resolved before the pool directory, the
pool lock or the clones lock: `rev-parse --symbolic-full-name` says whether it is a remote-tracking ref
(`refs/remotes/<remote>/<branch>`, the longest remote name of `remote` that fits; `origin/HEAD` names its target), and then
`fetch_baseline` fetches that one branch under `fetch.lock` (the only fetch of a tracking ref, as for the baseline; no
network call under a repository lock); `rev-parse --verify <rev>^{commit}` gives the id, which is the `source_head` of the
lease. A failed fetch refuses the get (`FetchFailed`), so no slot stands at a stale copy; anything that is not a
remote-tracking ref (`origin/main~1`, a local branch, a tag, an id) is not fetched and resolves from what the checkout has.
The id is fixed at that moment: a get that then waits in the queue places the slot at a tip that may be older by then.
`landed_work` reads `source_head` only as the base whose commits are never the lease's work, so a lease at a fetched tip
counts the commits above it alone. The slot may stand on a newer baseline than its home branch, and then the first
`brd lease pick` is `source_on_newer_baseline` (`git_ops::pick::worktree_base`) until the home checkout runs `brd update`.
Code: `crates/lease-pool/src/lease_at.rs`.

A get may run in a lease, whose HEAD is detached and names no branch. The new lease then takes the home of that lease, its
checkout and its branch (`home_of_source_lease`), or neither `brd lease follow` nor `brd lease pick` would work in it.
Not when the placed commit holds a commit of the first lease that is not on the home branch, for a pick of the new lease
would land the work of the other session: `rev-list --count <HEAD> ^<source_head of the first> ^<home branch>` counts
the own commits of the first, and with `^<placed>` too a smaller number says that the new lease holds some. Such a lease
has no home, and `no_home_branch` names the two commands that land both, the first lease first.

##### Host slots

`brd-host` (`crates/bd-host`, [Host Runs](host-runs.md)) runs a command of a checkout on another Mac in a slot of that
host's pool. It replaced yonder of the IntelliJ monorepo (IJAI-9023), which until 2026-10-27 made a host slot the
property of one local checkout for 8 hours. So the slot count had no bound, and on 2026-10-24 fourteen gets cloned the
monorepo at once (the clones lock above now prevents that). A remote slot holds no state of its own: the commit comes
from the client, and the outputs go back to it. So a slot is free once its run ended, and the host keeps a fixed set
of warm slots that runs borrow (`crates/lease-pool/src/host_slots.rs`). The agent of `brd-host` calls the functions of
`lease_pool::host_slots`, `host_refs` and `host_git` in process, and its client the functions of
`git_ops::host_client`, so neither end starts `brd`. A supervisor lends a slot for its run (`lend_waiting`, one call
that waits while the run is queued) and gives it back on every way out (`give_back_run`), and a keeper runs
`reclaim_all` and `fill`. A lend answers the `generation` of the files of the slot, which a give-back that discarded
changes and a clean move before the slot is idle again: the agent keys the fingerprints of its prepare steps by it, so
a run never skips a step whose output a give-back of the run before removed. yonderd drove the same functions through
`brd lease host` until it was retired on 2026-10-28.

A lend that waits (`host_slots::lend_waiting`) watches `branch-deck/` of the common dir with `notify` before its first
look, so a give-back between the look and the wait wakes it: the table is replaced by a rename, so the watch is on the
directory, and a change of `host-slots.json` or `leases.json` wakes it, as does any event that may be one (another name
of the directory, such as the temporary file of the rename, a lost event, an error: [A watch is a
hint](async-patterns.md#a-watch-is-a-hint)); a look after the lock files or the stamp of brd finds nothing new. A lend writes the table only when it changed it, so its own write wakes it at most once. The supervisor
waits in looks of 2 s, so a cancel ends its wait, and keeps one watch for all of them (`watch_lends`, `lend_watching`):
until 2026-11-14 each look started a stream of file events of its own; `lend_waiting` is `lend_watching` with a watch of
its own. The end of a
process makes no file event, so a queued lend gives back a slot that no process acts on itself (an abandoned lend or
give-back, a quarantine whose processes are gone: `abandoned_give_back`, the same step and CAS as `reclaim`), then
looks again at once. Until 2026-10-31 such a slot waited for the keeper's `reclaim`, up to a minute. A ticket ahead
whose process ended comes free only by time, so the wait looks again every 5 s. Until 2026-10-28 each supervisor
started `brd lease host lend` every 2 s for up to an hour.

A give-back with `branchdeck.leaseMaintenance` starts `git maintenance run --auto --detach` in the common dir, as a
return does, also for a run that had no slot: in idea-1, whose `maintenance.auto` is false, nothing else started it on
the host, and yonderd ran its own `maintenance run --auto` once an hour in the foreground.

The slots are plain `ready` leases of the holders `brd-host/<n>`, so `leases.json` keeps its format. A get never takes
them, a clean of the free slots skips them, and an older brd or the app reads the pool as before. Who has a slot now is
the lend table, `branch-deck/host-slots.json`, a file of its own beside the pool state (`state_file`, the same atomic
writes):

| State | Meaning | Taken up when its process is gone |
|---|---|---|
| `idle` | ready for a run | — |
| `lent` | a run has it, since `since_ms` | `reclaim` or a waiting lend gives it back |
| `filling` | its get runs | the record goes |
| `giving_back` | the processes of the run stop, the changes go | `reclaim` or a waiting lend gives it back again |
| `cleaning` | the clean rules run | `reclaim` cleans it again |
| `shrinking` | it goes back to the pool | `reclaim` returns it again |
| `quarantined` | a process older than the lend, or one that outlived SIGKILL, works in it | `reclaim` or a waiting lend once that process is gone |

Its lock, `host-slots.lock`, is a leaf: it is held while the table changes, never across git, a get, a scan or another
lock of the pool. So the order host slots, clones, pool, worktrees holds by itself. The hand return reads the table
without the lock. A lend is lent again only after a give-back, never straight away when its process died: the run may
have left processes and changes, which is why `reclaim`, or a waiting lend, gives an abandoned lend back first. The
table names a slot by its lease id, never by its path, since a record that a crashed shrink left behind would otherwise
refuse the return of a session that leased the same path since.

A shrink checks each slot it takes once: a process scan, one `status`, the discard of the changes and the move to the
commit it was leased at. Then it returns the slot through the return of the pool (`return_host_slot`), which runs no
config read and no `status` of its own for it, and moves what its clean rules remove into the trash of the shrink. That
trash is deleted once, after the last slot is back in the pool, as `brd lease clean` and `brd lease reclaim` delete
theirs, so no slot waits for the delete of the build output of the one before it.

A fill runs the gets of the missing slots side by side (`std::thread::scope`): a free slot of the pool is reused at
once, and the clones lock still makes the clones one at a time. `reclaim` runs its steps side by side too, each on a
slot of its own under the CAS of its state, since a give-back waits up to 10 s for the processes of its run. Until
2026-10-31 both went one slot after the other, so a reuse waited for a clone, and a slot for the give-back of another.

A lend gives the run the idle slot of its affinity (the checkout it comes from), else the idle slot used longest ago,
else a first-come queue. It does not rank slots by the distance between trees, because the commit can arrive after the
start. The give-back runs off the client's path:
1. It stops the processes that started in the slot after the lend: SIGTERM, then after 10 s SIGKILL
   (`process_scan::kill`, which signals a pid only while it has the start time of the scan).
2. It keeps the Bazel servers of the slot, and never signals an older process. The lend is known to the millisecond,
   and on Linux the start of a process to the second, so a process counts as the run's only after the millisecond of
   the lend, on Linux a second after it: a process that started earlier in that millisecond is older.
3. What is left quarantines the slot. Else the changes go, only when `status` shows any (`discard_slot_changes`: on
   the monorepo an unconditional `reset --hard` stats 1.4M files), and the ignored files stay as the warm cache.
   git's fsmonitor daemon is no process of the run (`ProcessScan::inside` leaves it out), so it outlives the
   give-back. git moves it to `$HOME`, but one started without `HOME` stays in the slot and would else be killed.
4. Then the clean rules of the slot run when they are due. They are due when what they would free (`Measure`, not the
   size of the directories, whose kept units would stay above any limit) passes `branchdeck.hostSlotMaxSize`, or when
   the volume runs low. Without that size, they run after 50 runs or 7 days. Only the `ls-files` of the measure runs
   while the slot is `giving_back`, so an upgrade of git waits for it (`tracked_by_rules`); the walk of the sizes, which
   runs no git, comes once the slot is idle (`apply_tracked_rules`), so the next run does not wait for it. The clean
   takes the slot only while it is still idle, and it leaves the slot idle before it deletes its trash.
5. The give-back records when it left the slot idle (`returned`), which a clean takes away. A slot that no run takes again is never given back
   again, so a give-back alone never cleans it: on the Studio on 2026-11-12 four host slots of accio held 20 to 50 GB
   each of `.bench` with 350 GB free. The keeper applies the clean rules of a slot that waited idle
   `branchdeck.hostSlotIdleClean` since its last run, 6 hours without it, when no clean came after that run
   (`host_slots::clean_idle_slots`, on the relief's thread before `keep_free`), but the slot of a live pin, which stays
   hot while its lease lives (`HostSlot::live_pin`). The runs of one session in a row find
   the caches warm (the base index of an A/B of one affinity), a night does not; `0` keeps them until a give-back
   finds the rules due. A table written before `returned` takes the start of the slot's last lend for it, when no clean
   came after that lend.

The give-back cleans one slot at a time, and only the slot of a run that just ended. A host slot is a lease, so the
steps a get takes below the minimum free space (the trim, the shrink, the eviction) never take one, and an idle slot
that no run gets again keeps its build output and its Bazel output bases. On the Studio on 2026-11-07, four host slots
of idea-1 held 412 GB of output bases, and the disk filled with `branchdeck.leaseMinFree` set. So the keeper relieves
the host slots itself (`host_slots::relieve_across`, after `relieve_core` in `keep_free` of every repository). Below the
minimum after the steps of the pools, it takes the idle host slots of every pool of the volume one by one, the one
used longest ago first whatever its repository, as `lend` gives them, and the slot of a live pin last and only below
half of the minimum: until 2026-12-01 each repository relieved only its own slots, and the pool whose fill tripped the
minimum lost its warm trees while the cold slots of the others stayed. In each it first applies the clean rules with keep 0 (`shrink::DEEP`, as the shrink of a free slot).
Then, below the minimum still, it stops the slot's Bazel servers and deletes its output bases (`trim::trash_bases`, the
step the trim takes when it removes a slot), and it stops once the volume has the minimum. The slot stays in the pool
and only its warm build is gone, because a removed slot would cost the next run a fill. The slots used last go last:
they serve the runs a user waits for. The output bases go only after the clean rules, since a rebuild of them costs
more than a rebuild of `target/`.

The checkout of a run (`host_slots::checkout`) moves the slot the
run has to the commit of the run by the diff, as the get of a reused slot does, but without a `status`: the give-back
of the last run, the fill and a clean leave the slot clean, and `reset --merge` keeps a local change outside the diff
silently, so the clean slot is the contract of the give-back. The supervisor calls it once the pack of the commit has
arrived, which is why the lend cannot do it. Every file is checked out only after git refused the diff (exit 128,
never after a signal), and only after the table, read again under its lock, still lends the slot to the same run
with the same lend: a call of a supervisor that died can still run, and by the time that call falls back, `reclaim` may
have given the slot back and lent it to another run.

The cost of the give-back is its `status`, and that cost is the repository's `core.fsmonitor`. A `status` that
proves no change without a change log must stat every tracked file: a write in place changes only the stat data of
the file itself. Measured on the Studio on 2026-10-27, in a lease of idea-1 (1.4M files, load 10–19 on 20 cores):

| `status --porcelain -z` | Wall | System CPU |
|---|---|---|
| `core.fsmonitor=false` (each give-back until now) | 18–19 s | 235–247 s |
| `core.fsmonitor=true`, nothing changed | 2.5 s | 0.16 s |
| `core.fsmonitor=true`, two changes | 2.2 s | 0.33 s |
| `core.fsmonitor=true`, after a `reset --keep` without fsmonitor | 15.9 s | 97 s |

`kern.maxvnodes` there is 263,168, less than the files of one slot, so each walk without fsmonitor starts cold. Two
cheaper walks were measured on the user's Mac (the same limit, load 50–108) and dropped. Without `core.preloadIndex`
the walk took 76–87 s instead of 29–84 s, with 26–28 s of system CPU instead of 68–80 s. A walk of every tracked
directory with `getattrlistbulk` took 81–120 s: idea-1 has 300,617 tracked directories, also more than the vnodes.
The last row is why the setting belongs to the repository and not to the `status` of bd. A git that writes the
index without fsmonitor drops the token of the index (yonderd's `reset --keep`, a `status` of the command), so the
next `status` walks the tree again. With the repository's `core.fsmonitor=true` every git in the slot keeps the
token.

The guarantee stays git's: the daemon answers only after the event of its cookie file arrived (else, after 1 s, it
answers "everything changed"), and a dropped event or a new daemon makes the next `status` walk every file.

The objects of the runs go through these functions too (`have`, `ingest`, `show`; `git_ops::host_objects`,
`lease_pool::host_refs`), so the agent starts no git of its own. `ingest` takes the pack of a client and reads its 12-byte
header first. A pack of fewer objects than `receive.unpackLimit` (else `transfer.unpackLimit`, else 100) goes to
`unpack-objects`, as `receive-pack` does with a small push; `unpack-objects` resolves the bases of a thin pack from the
object store. A larger one goes to `index-pack --stdin --fix-thin`. Until 2026-10-28 every pack of a run became a pack
file of the repository, and each later read of an object looked in one more pack. The ref of the commit is
`refs/branch-deck/host/run/<id>` until the give-back of the run, or `refs/branch-deck/host/base/<name>` for the base
of the later packs of a client. `host-refs.json` keeps when a pack last moved each, so the give-back and `reclaim`
read a file, not the refs: a run ref without a lend or a ticket goes an hour after its pack, a base ref that no pack
moved goes after 14 days. yonderd kept every base ref forever. With `branchdeck.leaseMaintenance` the ingest starts the
maintenance after the ref, as the give-back does.

The scans of a run (`snapshot_run` before the command, `changes_run` after it) and the commit of the working
tree of a client (`brd-host run`) are one function, `git_ops::worktree_snapshot::worktree_commit`:
the commit on HEAD of what `git add --all` would stage, without a write of the index. One `status` of the index, read
only, names the paths; their files become blobs (`hash-object -w --stdin-paths`, which applies the clean filters and
the end of line of each path), links, gitlinks and deletions, and one `fast-import` writes the commit from the tree of
HEAD. `hash-object` reads no index, so a tracked file that `add` keeps as it is by the safer autocrlf (`crlf`: it holds a
CRLF, its conversion is `auto`, its blob in the index is text with CRLF) is hashed with `--no-filters`: one `check-attr`
of the tracked files that hold a CRLF (a lone CR, as in a binary file, is none) and one `cat-file --batch` of the index
blobs of those under `auto` (`-text` keeps the bytes and `text` converts them as `add` does, so the filters are right
for both), none when no tracked file holds a CRLF. Such a file under `ident`, a `filter` or a `working-tree-encoding`,
whose bytes only `add` gives, makes the commit take the copy of the index. The `status` lists untracked files in the configured mode (`UntrackedFiles`): yonderd forced `normal`, and in
idea-1, which configures `all`, a `status` with `normal` walked every directory in 41 s, with `all` it took 2 s.
yonder built the tree in a copy of the index instead: an add of the paths and a `write-tree`. Measured on 2026-10-28
in a lease of idea-1 (1.4M files, a 138 MB index, load 60–80), median seconds:

| Change | `status` | add in the copy | `write-tree` | `hash-object` + `fast-import` |
|---|---|---|---|---|
| one file | 1.7 | 1.5 | 0.65 | 0.06 |
| 200 files | 1.8 | 4.4 | 1.5 | 0.3 |
| a new directory of 1000 files | 1.6 | 12 | 0.4 | 0.7 |
| none (`add --all` of every path) | 2.3 | 44 | 9.8 | — |

The copy itself costs 5 ms as an APFS clone and 0.03–0.1 s as a copy. The trees of both ways were the same in each
case. So the files decide, and the copy stays only where they can't tell what `add` stages: `core.fileMode` or
`core.symlinks` false, a path with a newline, a nested repository without a commit. The patch of `changes` streams
into its file: yonderd collected it in memory first.

The client of `brd-host run` starts no git either (`git_ops::host_client` in process): `snapshot` answers the commit a
run ships and the commits the host may have (HEAD and its first-parent ancestors at the powers of two, the merge bases
with `origin/master` and `master`); `pack_commit_until` streams the thin pack into a private file of the git dir, where
yonder made predictable names in the shared temporary directory; `apply_patch` applies the changes of a run to the
files. That apply is the one write of the user's working tree beside the guarded update: the user asked for it
(`brd-host run --apply`), and `git apply` writes all or nothing and leaves the index alone. The worktree safety scan
counts it (`CLIENT_WRITE_EXEMPTIONS`).

The git of the host has a floor of its own, `HOST_MIN_VERSION` (2.56.0, `lease_pool::host_git`), above the
`MIN_VERSION` of brd: the policy of the user since 2026-10-27, a minimum in the code and an automatic `brew upgrade
git`. `ensure_host_git`, which the keeper of the agent runs at its start and on each tick, ports the policy of
yonderd's `host_git.rs`. yonderd kept two flocks, `git.lock` of the upgrade and the shared `git-users.lock` of each
supervisor. Here the lend table is the lock: the upgrade is a record of the table (`git`), so a lend sees it in the
same read that lends a slot. The upgrade is recorded before it waits, so the queue stops growing behind a run that
never ends, and Homebrew starts only once no live process acts on a slot. The record is a compare and set under the
lock: an ensure that finds the upgrade of a live process waits for it, so two never run Homebrew at once.

Every git user of the host takes its turn behind a recorded upgrade. A state of a slot names the process that acts on
it, so the steps that would take a state (a fill, a clean, a shrink, the steps of `reclaim`) skip while a live process
upgrades. A host-object call (`have`, `ingest`, `show`, the scans of a run) has no state of a slot, so it adds its
process to `users` of the table while it runs (`HostUser`, a guard that removes it also on a panic). It waits behind a
recorded upgrade only while no slot is busy. A run calls its scans and the `show` of its prepare steps while its slot
is lent; were those calls to wait, the run would wait for the upgrade, and the upgrade for the lent slot. While any
slot is busy, Homebrew can't start anyway, and once none is, no new slot gets busy: a lend queues and the keeper's
steps skip. So the last look of the upgrade at the slots and `users` stays true until Homebrew ends. yonderd kept
this as the shared `git-users.lock` of each supervisor. The wait for the users has no limit. Until 2026-10-28 Homebrew started after an hour anyway, and a run that still used git
then could fail on a git that Homebrew replaced; a run that never ends is a bug of the agent, not a reason to break
the others. A refusal stays in the table, so a lend on
a host whose git stays old refuses at once (`OldGit`, which the agent answers as `old_git`) instead of a run
that fails on a missing feature.

A shrink checks the slot out at the commit it was leased at. That commit is the base of `unlanded_commits`, so the
snapshot commits of the runs never refuse the return, and the return needs no `--confirm-preserved`. A shrink also
works without the agent: an abandoned state is free to it. A hand `brd lease return` of a host slot is refused as
`host_slot` before any git. The slot git stays `move_clean_slot`, `checkout_slot` and `discard_slot_changes` of
`lease_slot.rs`, and no other file joins the working-tree scan.

#### Virtual branch sync

Virtual branches never touch HEAD, the index or the working tree.

A sync reads the directories of the repository once (`with_dirs_of`: one `rev-parse`, none under `brd`, whose context
read them), then the guards of a rewrite without the merge check (`check_sync_guards`: the operation markers in the
git directory it read and one `symbolic-ref HEAD`): while git is in the middle of a rebase, merge, cherry-pick or
revert, or HEAD is detached, the history of HEAD is not the branch the user works on, and a sync would archive the
virtual branches of the groups the half-done history lacks. So is a checked out branch under the prefix (a virtual,
unapplied, archived or stack branch, `managed_branch_kind`): its history holds the commits of one group, and a sync
from it would archive every other branch. So are commits ahead that do not build on the baseline (below: the walk
refuses at a root). It is refused before any event as `SyncDeferred`: the app names it by the code of its `ApiError`
(`operation_in_progress`, `detached_head`, `managed_branch`, `unrelated_history`, `SyncDeferred::code`) and shows a
toast for a sync the user asked for (`info`, `warning` for `unrelated_history`), nothing for one it started itself;
`brd sync` answers the same codes (exit 4).

**What a sync reads once** (`RepoFacts`, `crates/sync-core/src/repo_facts.rs`), after the guards, for every step that
needs it: `remote -v` (the remotes in the order of `git remote`, each with its first push URL, `pushInsteadOf`
applied, in the one process `remote` cost: where `origin` and the remote of the baseline push, which the route into
master is decided on, [Landing Routes](../../openspec/specs/branch/landing-routes/spec.md); a remote without a URL has no line);
one `for-each-ref` of the checked out branch (its upstream: `%(upstream)`,
`%(upstream:remotename)`, `%(upstream:remoteref)`, `%(upstream:short)`), the baseline candidates (`<first
remote>/master`, `/main`, or the local ones) and the branches under the prefix, local (`%(worktreepath)`) and on
`origin`. HEAD and the baseline commit are the tips that listing read, `FETCH_HEAD` and the landed state of the
worktree (`branch-deck/landed.json`, which the update check records) paths in the git directory: no process of their
own (without the directories, or for a branch without commits, one `rev-parse --git-path FETCH_HEAD --git-path
branch-deck/landed.json HEAD^{commit} <baseline>^{commit}`). Beside the landed state, a sync that succeeded names its prefix in the
mark of the worktree once (`branch-deck/synced.d/`, a file per prefix, `sync_core::synced_mark`: "The first sync"), no process either. A caller that read HEAD's branch and the remotes for the
same operation passes them (`SyncOptions::facts`, `CommandFacts`: `brd`, from `RepoContext::command_facts`): the guards
take the branch instead of their `symbolic-ref` and the listing the remotes instead of its `remote -v`; the app's
session passes none, and its sync reads the branch; the remotes and the directories come from the git of the session,
which carries those the process keeps while the config stays as it is (`RepositoryStateCache::with_kept_facts`: the
stats of `config` and `config.worktree`, one `remote -v` and one `rev-parse` only after a write of the config or on the
first read; the remotes at most ten minutes, for the `url.<base>.insteadOf` of the global config), so its sync, the
inputs of its syncs and its landing needs read neither (`read_remotes` and `origin_push_url` of a known path start no
process, `repo_facts::with_known_remotes`). HEAD's branch is passed only when no network call ran since it was read
(`RepoContext::over_network` forgets it after one, as a wait for the repository lock forgets every fact): a branch
read before a fetch would let a sync run on a HEAD the user detached or switched meanwhile.
The listing reads refs, never a commit (`LISTED_BRANCH_ATOMS`): no `%(contents:subject)`, no `--sort=-committerdate`,
which read the commit of every listed ref before the first rows. On the monorepo those were 452 refs (263 remote
branches under the prefix, 162 archived ones): 0.09 s warm, 1 to 2 s from a cold pack, against 0.03 s for the refs
alone (`the_listing_reads_no_commit_of_the_branches_it_lists`: a ref whose commit is gone still lists). The subjects
and the committer times of the local tips come with their detection notes, in the `log` the archive step runs for the
notes anyway: after the first rows, and without the remote branches.
The baseline is found by the rules of `detect_baseline_branch` (the upstream when it exists, else the first candidate
that does; an upstream that is no candidate costs one `rev-parse --verify` more), its upstream by those of
`resolve_baseline_upstream`. The update check (`check_known_baseline_update`, through `check_update_of` without its
guards and its `rev-parse`), the archive step (`archive_and_clean_up_listed`: the detection notes, the subjects and
the committer times of the tips, one `log --no-walk --stdin`, `read_noted_commits`, which orders the archived branches
newest tip first), the placement of stacked branches (`empty_parent_states_listed`: the notes and the subjects of the
candidate tips) and the integration detection take these:
one baseline commit for the whole sync, also when a fetch moves the baseline meanwhile, so the remote statuses, the
detection and the update check compare with the same commit. The walk of the commits it groups is one `log` of
`<baseline commit>..<HEAD>`, the two ids, never the names (`get_frozen_commit_list_with_handler`; on the local
baseline itself `<HEAD>` without its roots): a fetch or a commit in the IDE while the sync runs changes nothing of what
it groups, and the next focus syncs them (`a_fetch_and_a_commit_during_a_sync_change_nothing_of_what_it_groups`).

**A root ahead of the baseline refuses the walk** (`git_ops::commit_list::UnrelatedHistory`, every reader of
`walk_commits_ahead`: the sync, the grouping, the snapshots of the rewrites, the checks, a pick): off the local
baseline, a commit without parents in `<baseline>..<HEAD>` means HEAD reaches a root the baseline lacks. The baseline
is a history unrelated to HEAD, an unrelated history was merged in ahead of it, or the parents of a commit ahead are
cut (`git replace --graft`, the boundary of a shallow fetch, which `$GIT_COMMON_DIR/shallow` names: the refusal says
shallow then). The range would be the whole history of HEAD: on 2026-11-19 the server of the monorepo served another
repository (76 commits) as `master` for 17 minutes, a fetch took the forced update, and each sync grouped 1 623 531
commits into 214 689 branches and sent them to the page. A history joined by a merge the baseline holds (the monorepo
has many roots) lists none of its roots and syncs. Every record is checked, not the first: the log lists the range
oldest first by date, so the root usually comes first, but a skewed date puts another before it; `--topo-order`
would change the order of the groups. The error stops git, so the app holds none of the commits; git itself has
walked the range before the first byte (`^<baseline>` limits the walk, `--reverse` collects it), once a sync. No
`merge-base` first: it costs a process in every sync and the same walk in this case, and misses a history merged in
ahead. The sync turns it into `SyncDeferred::UnrelatedHistory` (`unrelated_history`, its details the branch, the
baseline, the root and whether it is shallow) before it sends an event, deletes a temporary ref or starts the update
check, whose `merge-base` would walk the whole history again; the scheduler remembers what the deferred run read, so
a focus without a fetch reads the inputs only. No limit on the count of commits ahead: a related baseline far below
HEAD (an upstream of a release branch for work on master) is a choice of the user, not a history that breaks the
model. A fetch of the baseline that takes a forced update logs it (`the baseline was force-pushed`).

**When the content of a commit changed** (`crates/sync-core/src/commit_changes.rs`, `Commit.changed_time`,
[Commit Row](../../openspec/specs/commit/commit-row/spec.md)): after the walk, before the grouping, the sync compares the
commits ahead with the records the last sync of the same worktree and branch saved (`commit_changes` of the object
cache, keyed by a hash of the worktree's own git directory and the branch: a lease starts with the commits of the main
checkout in other versions, and a slot leased again under a new branch starts clean). Never with the virtual copies,
whose diffs change with a resolve by words or another base. A commit whose id the records hold keeps its record; a new
one is the new version of the record of the same author email, author time and subject without the `(prefix)`, else
(a reword) of the same email and time, each only when one commit and one record on each side have that key: agents
make several commits in one second. A new message is a change; the same one compares the changed lines of both
versions (`landed_pairing::change_ids`: `patch-id --verbatim` of the diff without context), so a rebase keeps the time
and an amend, a fold or a squash takes the committer time of the new version. The committer date alone cannot tell it:
the replay of Update Project writes it into every commit. Processes: none when no commit has a new version with the
same message (the first sync, new commits, a reword), else one `diff-tree --stdin -p -U0` and one `patch-id` for those
pairs, the changed lines of a record read once and kept in it (`process_budget_test.rs`:
`a_sync_after_a_fold_reads_the_changed_lines_of_the_new_versions_once`). A disabled cache (`brd --no-cache`, the E2E
server) knows no previous version and marks nothing; a failure of git keeps the times of the previous versions. Each
sync replaces the value of its key whole, so it holds only the commits ahead and needs no clean rule; a write lost to a
race of the app and `brd` is computed again by the next sync from the same records.

**The unapplied branches** (`{prefix}/unapplied/<name>`, "Drop and unapply") are in the same listing. A sync never
writes them; after the stack branches it sends them once, also an empty list, in `UnappliedBranchesFound`: the name,
the tip, its subject (from the archive step, which read it with the notes), the worktree that has it, and the remote
status of one whose remote branch exists, from the same
`RemoteStatusMemo` (the push times include them); one without a remote branch costs no process.

**What a sync returns** (`SyncReport`): the baseline, its commit, HEAD and the checked out branch as it read them, the
grouping inputs (the issue groups, the stack parents), the grouped branches as `BranchesGrouped`
sent them (with their placements), the stack forest, the remote tips on `origin`, the descriptions, the tip of
each grouped branch's virtual branch after it (the head it wrote or kept, another process's tip after
a lost CAS, the old tip of a branch it could not rebuild), and the stack branches as their `StackBranchUpdate` events
sent them (see "Stack branch"). The app takes the events; `brd sync` takes the baseline, the
branches and the tips from the report (`SyncOutput::report`), so a command that goes on after the sync (`brd push`,
`brd safe-push`) need not read them again.

1. Each group's commits are copied onto the baseline one after another. A commit whose parent tree did not change
   reuses its tree. Otherwise it is merged, and a conflict resolves by words (see "Resolve by words") or produces the
   conflict view.
2. **One merge and one commit process per branch** (`crates/git-ops/src/commit_chain.rs`). A cherry-pick needs only
   trees: the commit's parent tree, the commit's tree and the tree of the copy below it. So the merges of a branch go
   to one `merge-tree --write-tree --stdin -z --no-messages`, a line `<base tree> -- <target tree> <commit tree>` per
   commit, each answered before the next is sent. The created commits go to one `fast-import --date-format=raw`, which
   answers each id at once (`get-mark`), so the reuse checks and the next commit have it. The grouping prefix is
   stripped from the subject (a prefix that is an issue key stays as the key: `(IJPL-1) docs: x` is copied as
   `docs: IJPL-1 x`, see [Virtual Branches](virtual-branches.md#grouping-rules)) and `branch-deck` is the committer.
   The commit object has the bytes `commit-tree -m` wrote before, apart from its signature: the message completed with
   a newline, name and email without git's crud, a date without a timezone in UTC, and no `encoding` header. With
   `commit.gpgsign` off, copies have no signature. With it on, each commit has an invalid placeholder `gpgsig`, which
   `fast-import --signed-commits=sign-if-invalid` replaces with a signature from Git's configured key in this same
   writer. A signature carries its time, so the first signed copy has a new id; the mapping note's
   `v-commit-signed-v1:` line records that later syncs can reuse it. With signing off, copies are reused as before.
   The writer's commits are readable by other processes only after it ends: it ends
   before a conflict is analysed (the conflict is merged once more with the commits, for the conflict view, unless the
   object cache remembers the view: see `conflict_info` in "Object cache") and when
   the branch is built, before its head goes to the branches built on it. Its ref is reset before `done`, so the
   commits are on no ref until the sync's transaction moves the branch, as with `commit-tree`; a chain dropped on an
   error still ends `fast-import` with `done`, which would otherwise leave a crash report in the git directory. So
   the sync tells a copy (`CommitSynced`) only once the writer ended (`ToldCopies` of `branch_processor.rs`): the row
   counts each commit in its progress as it is copied (`CommitCopied`), and takes the copies of a branch once it is
   built, or before the commit that failed it. The session asks about the tip a row shows at once (the review check of Patronus runs a `git log` of it, a
   window the files of a copy), and a copy told while it was still in the stream of `fast-import` was a bad object to
   that `git log`: its readiness stayed unavailable through the end of the sync, whose tip was the same, and a Safe
   Push queued behind the sync asked to confirm instead of starting
   (`a_copy_is_told_once_another_git_process_reads_it`).

   **A conflicting branch keeps its copies before the conflict** (`crates/sync-core/src/conflict_chain.rs`). When
   commit k of a branch conflicts, the branch keeps its last good tip (an older build: the report names the branch in
   `not_built`, nothing pushes it, and the repository view takes no tip of it, `BranchTable::tip_of`), and the copies of commits 1..k-1 are on no
   branch, yet the conflict's merge, and its view, are onto the copy of commit k-1. The sync keeps that copy, and with
   it the copies below it, on `refs/branch-deck/conflict/<sha256 of the branch's full name>` (a hash, so the refs of
   a branch `a` and a branch `a/b` never clash and a rename is a delete and a create): `git gc` doesn't prune them,
   and the view of the conflict opens from them while the branch conflicts, with or without the object cache. No ref
   is kept when the conflict is at the first commit or the copy of commit k-1 is on the virtual branch already, both
   on a ref. The object cache remembers the chain (`conflict_chain`), and the next sync of the unchanged branch takes
   the copies (`RememberedCopy` of `copy_commit`, their trees into the tree cache, the status and the note as a copy
   written again would get) instead of merging and writing them: its chain starts no process, and the remembered
   view of the conflict needs no merge. Only while the copies are kept: the ref is at the last copy, or the last copy
   is on the virtual branch. Only a sync: a check rewrites messages under the same commit ids.

   The refs are listed by the sync's one `for-each-ref` and moved by one transaction per sync, after the branches,
   with CAS on the listed tips, only when one changes: created or moved for a branch that conflicts after commit 1,
   deleted for a branch that built, conflicts at its first commit or has the copy on its branch, and for the refs of
   the branches no longer grouped; the ref of a branch not built for another reason (blocked, a stack problem, an
   error) stays. A failed transaction fails no sync: the refs are listed again, and a ref another sync already moved
   where this one wants it (the copies are deterministic) counts as moved; the rest waits for the next sync. The
   fingerprint of the automatic sync doesn't include `refs/branch-deck/`, so the move starts no sync; the chains show
   in `git log --all`.
3. Known trees are seeded into the tree cache (`%T` of the listed commits, the tree of each new commit), and the
   cherry-pick takes the parent from the commit list instead of asking git.
4. A branch is moved with an `update-ref --stdin` transaction, and its `original → new` mapping notes are written as
   one notes commit by one `fast-import` (`N inline <oid>` on the default notes ref, `from <ref>^0`). The transaction
   is a CAS on the tip the sync listed (`update <ref> <head> <listed tip>`, `create` for a new branch): neither the app's sync
   nor `brd sync` takes the repository lock. When it fails, one `rev-parse --verify` reads the ref again: at the
   head the sync built, another sync wrote the same deterministic copy, and the branch counts as written; at another
   tip, another process moved it, and the branch keeps that tip and reports `Error` without notes, for the next sync;
   at the listed tip, the failure is not about the old value (a ref of the name in the way) and fails the branch's
   task as before. One transaction per branch, in its finish task, so its status and its remote status don't wait for
   the other branches.

**The report of a conflict** (`build_merge_conflict_info`, `crates/git-ops/src/merge_conflict.rs`): the commits, each
conflicting file with its number of conflicts (the `<<<<<<<` lines of the merged file, which the report counts and
does not keep), and the missing commits, the older commits of the source that change a conflicting file and are not
in the target (`MergeConflictInfo`). The views read the merges and the diffs from the engine (`get_file_merges`,
`get_file_diffs`, [Diff View](diff-view.md)), not from the report. A view of
a conflict in big files is megabytes (a 5.6 MiB file: 28 MiB of JSON), and the sync sends each conflict twice (the
error of the commit and the status of the branch) at every run; without the contents an event is about 1.3 KiB
(`a_sync_reports_a_conflict_without_the_contents_of_its_files`). After the merge with markers (`merge_with_markers`,
one `merge-tree`), four processes, whatever the number of files and missing commits:
1. One `rev-list --left-right --boundary <parent>...<target>` (`find_divergence`) counts the commits of each side, and
   its boundary, the commits outside both sides that a commit of a side has as a parent, holds every merge base (the
   child of a merge base on the way to a side is on that side), so a boundary of one commit is the merge base. Any
   other boundary (criss-cross merges, unrelated histories) asks `merge-base` once more; without a merge base there is
   no analysis.
2. One `log --no-walk --stdin` reads the parent, the target, the commit and the merge base.
3. One `log -z --name-only --no-renames --no-merges <parent> ^<target>` lists the missing commits with their whole
   messages and the conflicting paths they change, NUL-separated and never quoted (`%B` is the
   last field, so a body line is never read as a path).
4. One `cat-file --batch` reads the conflicting files in the merge tree, as texts, to count their markers: a binary
   file and one over 8 MiB (`MAX_BLOB_BYTES`, its bytes skipped) count none.

The conflicting paths go to the log of the missing commits as names: `--literal-pathspecs`, so `a*.txt` matches no
`ab.txt` and `:name` is no pathspec magic. `the_report_of_a_conflict_costs_four_processes` pins the count.

Before the copies, a sync with branches takes their descriptions (`brd describe`) from its `ConfigSnapshot`, the one
`git config` of the sync that also gives its settings (see "Repository settings"; `brd` reads them with
`crates/git-ops/src/branch_description.rs`), and sends the title of each with the grouped branches.

Code: `crates/git-ops/src/copy_commit.rs`, `crates/git-ops/src/cherry_pick.rs`, `crates/git-ops/src/notes.rs`,
`crates/sync-core/src/branch_processor.rs`. The integration-detection cache writes its notes in one `fast-import` as
well (`crates/branch-integration/src/detection_notes.rs`).

#### Resolve by words

A conflict of git whose every conflicting file the engine merges without a conflict that its words leave resolves, as
IntelliJ's merge viewer resolves the simple conflicts (`resolve_by_words`, `crates/git-ops/src/word_resolve.rs`). All
or nothing: one file that does not resolve, or one conflict that is not of the contents of a text, and the
cherry-pick stays the conflict of git.

- **Which conflicts.** A path with the stages 1, 2 and 3, regular files whose modes merge as git merges them (a side
  that changed the mode wins; two other changes stay a conflict), only `CONFLICT (contents)` messages, the `merge`
  attribute unspecified, set or `text` (as git finds it for a merge: `check-attr` without `--source`), and UTF-8 text
  without NUL on every side. An add/add (no stage 1), a modify/delete, a rename/rename, a rename/delete, a
  file/directory and a binary file (`CONFLICT (binary)`, also by `merge=binary`) stay conflicts. The resolve takes a
  scope (`WordScope`): the sync resolves every text (`AllTexts`), the update only those people write (`HandWritten`,
  below).
- **The merge.** `merge_texts` of the stages (left: stage 2, ours, the target; base: stage 1; right: stage 3, theirs,
  the commit) under `Default`, without a deadline, so that every machine resolves alike; the size limits of the
  engine (`MAX_INNER_LINES`, `MAX_INNER_BYTES`) still hold, and a file over them stays a conflict. Every block must
  resolve: a side that changed alone, the same change of both, or a conflict of both that the words resolve
  (`MergeResolveUtil.tryResolve` under the default policy alone, the simple resolve; its step that ignores whitespace,
  line ends too, would join lines into one that no side has, and the greedy one stays off: [Text Diff
  Engine](text-diff.md), Key Decision 9). The last line of a side pairs only with the last line of the base of its kind
  (Key Decision 8), so two insertions at the end of a file, and a final line end changed beside a change of the last
  line, stay the conflict that git sees.
- **The result.** `compose_merge` of the three blobs, which must keep every line end (`exact`, see [Text Diff
  Engine](text-diff.md), "Merge"). It replaces the file with the markers in the tree of the merge, with the merged
  mode; the rest of the tree is git's, renames and clean files as git placed them.
- **The tree id** is computed without a process: the trees on the paths of the resolved files, read with the stages,
  each entry replaced where it is, so the order stays git's, and hashed bottom-up (`object_id_of`, SHA-1 or SHA-256 as
  the repository). The blobs and the trees exist only once the commit that holds them is written.
- **The count.** The conflicts of a file are those of git: the `<<<<<<<` lines of the file with the markers.
- **Processes.** One `check-attr` and one `cat-file --batch` (the stages, the files with the markers, the trees),
  none when a path fails before; the merges stop at the first file that does not resolve. The same `check-attr` reads
  the attributes of a generated file too (`GENERATED_ATTRIBUTES`): the update refuses such a file before the
  `cat-file`, the sync names it.
- **`RESOLVE_VERSION`** names the way of the resolve: bump it when the merge, the resolve or the composition can give
  another result, or when what a resolution records changes (5: the generated files it merged), so that a copy of the
  old way is checked once.

In the sync (`perform_fast_cherry_pick_with_context`, `crates/git-ops/src/cherry_pick.rs`), with
`branchdeck.resolveByWords` on (the default; `ResolveMode` of `ConfigSnapshot::resolve_mode`):

- **Where.** A conflict of the chain's `merge-tree --stdin` is merged again with the commits and its messages
  (`merge_with_markers`, as before). The resolve runs on that output, before the analysis; a resolved commit has no
  analysis (four processes fewer) and costs one `check-attr` and one `cat-file`. One that does not resolve goes on to
  the analysis as before.
- **The commit.** The author, the committer, the date and the message are those of any copy; only the tree differs.
  The chain's `fast-import` writes the resolved files inline onto the tree of the merge (`M <mode> inline <path>`),
  answers the tree it built (`ls :<mark> ""`), which must be the computed one, and makes it readable for the next merge
  of the chain with a `checkpoint`, whose end a `progress` line answers. The commits above it merge onto it as onto
  any copy.
- **What is told.** `CommitSynced.resolved` (`WordResolutionSummary`): the conflicts of git and the files, each with
  its conflicts, and the generated ones among them with why (`generated`, `GeneratedFile { path, generated_by }`); a
  copy reused by its note has the counts and the generated files only. The mapping note keeps both (see "Virtual
  commit reuse"); the commit message says nothing of it.
- **A generated file resolves, and says so.** The copies of a sync (`copy_commit`: the virtual branches, the stack
  branches, the build of `brd robot`, the trial builds) resolve a generated file as any text (`AllTexts`), unlike an
  update (below): there a conflict of a generated file is a conflict of the sync, and two branches that change one lock
  file would conflict on every sync. Its resolution names why it is generated (`ResolvedFile::generated_by`: its name,
  its attributes as git finds them for a merge, the header of a side), and the sync tells what the tips still hold
  of it (below), so the row, the push and the start say that the copy holds a merge of words, not the output of its
  generator ([develar/branch-deck#232](https://github.com/develar/branch-deck/issues/232)).
- **The same verdict everywhere.** The trial builds of `brd check`, of the conflict fix and of the stack branches build
  through the same cherry-pick. The memo of a check remembers each resolve (`word_resolution`), a resolved tree only
  while it exists, as a clean merge. The keys of the conflict views, of the chains of a conflicting branch and of the
  stack builds hold the resolve mode, and the chain keeps the resolve of each copy for its note.
- **The same commit on every machine.** No deadline, the size limits, the committer date of the inputs: the same
  originals on the same base give the same copy.

Once per sync, after the builds and the stack branches (`held_merges` of `crates/sync-core/src/sync.rs`,
`crates/sync-core/src/regenerate.rs`), the generated files the words merged that the tips still hold:

- **Which tips.** Each built virtual branch, with the merges of the copies of the branches it is built on (its
  history holds them, and its pull request lands them), and each stack branch at its build, with those of its members.
- **Held.** Of each path the last copy that merged it counts; it is held while `<tip>:<path>` is the blob of
  `<copy>:<path>` (`git_ops::generated::held_word_merges`): a copy at the tip is held without a read, the others are
  one `cat-file --batch-check` for every tip of the sync. A later commit of the branch that writes the file (its
  generator's output, as a `fixup!`) or deletes it leaves it out.
- **The commit the copy lacks** (`RegenerateFile::lacks`): of the commits ahead of the baseline that change one of
  the held paths, newest first (`git_ops::generated::commits_changing`, one `log -z --name-only <baseline>..HEAD --
  <paths>`), the first below the original that lies in no branch of the tip, assigned to a branch or not.
- **What clears it.** A sync that no longer needs the words: the branch stacked on the one it lacks, the commit moved
  into it, or that branch landed, so the copy is clean; or a later commit that writes the file. Nothing remembers an
  answer of the user: the push and every start ask again until then.
- **What is told.** `SyncReport.regenerate` (`RegenerateFacts { branches, stacks }`, a tip without a held merge left
  out), `BranchTable.regenerate` and `stack_regenerate` (also in the warm-start frame, `CachedBuild`), each a
  `RegenerateFile { commit, path, generated_by, lacks }`; `brd sync` prints `regenerate` and `regenerate_fix` per
  branch. The fix (`BranchTable::regenerate_fix`, `domain_policy::regenerate::fix_of`, `LandingFix::for_need` as the
  landing gate's): the restack of the root of what lands onto the branch of the lacking commit, unless that branch is
  built on what lands (then the start of what lands both) or the commit is unassigned (then its move into the branch
  whose copy merged the file). The row says "regenerate <file>" (`RowFact::Regenerate`, none for a branch in master or parked), and the push
  and the start ask first ("Push and land", "Landing gate").
- **The cost.** No process without a merge by words of a generated file, one `log` with one held, one
  `cat-file --batch-check` more with one below its tip (`process_budget_test.rs`:
  `a_generated_file_merged_by_words_at_the_tip_costs_one_log`,
  `a_generated_file_merged_by_words_below_the_tip_costs_one_batch_check_and_one_log`). A failure of either leaves the
  facts out with a warning; the sync goes on.

In Update Project and `brd update`, with the same setting (`crates/git-ops/src/word_replay.rs`):

- **The check.** When the replay of the local commits conflicts, also without the landed candidates, the check
  replays the kept commits of its `ReplayPlan` again commit by commit (`replay_resolving_words`), each run of
  consecutive commits on its own. Each run that applies is one `replay`; a binary
  search finds the commit that conflicts; its `merge-tree --write-tree -z --merge-base <c>^ <tip> <c>` is resolved,
  and one `fast-import` writes the commit with the author and the message of `c` and the committer of the replay
  (a preview has the fixed date). A commit that the words leave without a change is dropped, as `replay` drops one. The
  first commit that does not resolve makes the check a conflict, as before. All or nothing: the check is `Clean` only
  when every conflicting commit resolves.
- **What is told.** `UpdateCheck.resolved_by_words` lists the resolved commits with their subjects, conflicts and
  files. The replay key of the preview cache holds the mode, so a preview of the other mode replays again. The app says
  it in the tooltip of Update ("Rebases onto origin/master, resolving 1 conflict by words"), in the toast and in
  Activity; `brd update` in `resolved`.
- **The apply** moves the branch as any clean update, so the undo of Update Project restores it. Then it writes a note
  per resolved commit on `refs/notes/branch-deck/resolve` (`branch-deck resolve`, `commit: <c>`, `resolved-by-words:
  <version> <conflicts>`, a `words\t<path>` line per file); a failure only leaves the notes out.
- **The rounds of a session.** In a resolve session (below), a conflicting commit that its words resolve is a round
  that resolves itself: it counts in `round`, its resolution has `words` and the outcome `words` per path, and the
  replay goes on. The agent sees only the rounds that do not resolve. `start_session` gets the mode with the check,
  `continue_session` from the config at each step.
- **A generated file stays a conflict** (`WordScope::HandWritten`): a file that `generated-files` calls generated, by
  its name (a lock file, a minified file, a source map, a snapshot), by its attributes as git finds them for a merge
  (`linguist-generated`, `-diff`, read in the `check-attr` of the merge attribute) or by the header a tool wrote into a
  side (`generated_by::generated_by`), is `NotResolved::Generated`: the check stops at its commit, and its round opens.
  A merge of words cannot see the conflict of a generated file: the upstream added an entry that refers to a name the
  local commit renamed on another line, the words keep both, and the file no longer loads. Its resolution is the
  output of its generator on the merged inputs, never a merge of its text. A file its name or its attributes mark is
  refused before any blob is read. The copies of a sync resolve it and say so (above).
- **The cost.** A check that conflicts in a commit whose words do not resolve replays the prefixes once more: one
  binary search, which names the first conflict; the session opens its round there without a search of its own. The
  trial without the words is unchanged.

#### Stack branch

A stack that forks (a branch of it has two children or more) also builds as one more virtual
branch, `{prefix}/stack/<root>`: every commit of its branches, in the order of the checked out branch's history, on
the base of the sync, as a flat virtual branch of those commits would be built. A Safe Push of the whole stack lands
it in one robot ([Whole Stack](../../openspec/specs/branch/whole-stack/spec.md), [Landing](landing.md)); a straight chain has
none, its leaf is the whole stack. `crates/sync-core/src/stack_branch.rs`.

- **Which branches.** The tree of a stack follows `effective_base` (a branch built past a parent without commits is in
  the stack of the branch it is built on), the parent that blocks a blocked branch, and the declared parent of a branch
  with a stack problem: every member's virtual branch has its ancestors' commits, so the stack branch has every piece.
  A branch whose parents lead into a cycle is in no stack. The plan (`plan_stack_branches`) is a function of the
  grouping and the order of the commit list: no git.
- **The history order**, not the main line first: a new commit on a side branch would turn the stack branch over and
  rewrite all of it, and a build in another order than the local history can conflict where nothing conflicts locally.
  The commits of the main line keep no ids by being first: Patronus rebases the source branch with
  `REBASE_AUTOSQUASH` anyway.
- **One chain, no notes, no branch events.** The build runs `create_or_update_commit` for each commit in one
  `CommitChain` (one `merge-tree --stdin`, one `fast-import`), with the deterministic committer dates, so a copy is the
  commit a flat build of the same commits on the same parent writes; it keeps a commit the stack branch holds that is
  the copy, as a virtual branch does ("Virtual commit reuse"), from the one `log` of the existing branches
  (`ExistingCommits`, the stack tips with the virtual ones). Its mapping notes are dropped: the one note of an
  original names the copy of its own branch. It sends no event of a branch row (`CommitSynced`, `BranchStatusUpdate`, …),
  only `StackBranchUpdate`. A conflict is reported by its commit and files (`MergeConflictInfo::light`, a tree cache
  with the `LightConflicts` memo), without the analysis of a conflict view.
- **Built beside the branches.** The builds run as tasks of the sync's `ProcessPermits` beside the builds of the virtual
  branches, from the same tree cache (the trees of the commit list, the date of the base). Once the branches are built,
  one blocking task moves each stack branch (`move_branch`, CAS on the listed tip), one after the other, then computes
  their remote statuses on the sync's `RemoteStatusMemo` (the remote tips are read with the others) side by side
  (`ProcessPermits::map`; a walk takes a slot of the sync, a remembered status none), and sends the updates in their order; the unapplied branches after them the
  same way. One after the other, the statuses of the stacks were 35 s of a sync of 77 s in idea-1 (2026-12-25).
- **Unchanged without a process.** The build is a function of the base and the ids of the original commits in their
  order (a commit id covers its tree, parents, author, committer and message), so its outcome is remembered by a hash
  of them (`StackBuilds`): in the memory of the process, else in the object cache (`stack_branch`). A sync whose stack
  has the same commits on the same base takes the tip from it and runs no git for the stack branch
  (`an_unchanged_sync_of_a_forking_stack`); without the object cache a new process builds it again, to the same commit,
  and the ref does not move. Not by the identities of the commits (`CommitKey`): an amend keeps the author, the time
  and the subject, and the stack branch would keep the old content.
- **States.** `Built`: the ref is the build of the stack's commits now. `Conflict`: a commit conflicts with the commits
  of the stack before it. `Blocked`: a member has a stack problem, is blocked, conflicts or failed (the first in stack
  order, a failure before a block, `StackMemberBlock`) while the stack branch's own build is clean; that build is
  remembered but not written. The stack branch's own conflict comes first: it is a function of its commits, so
  `brd status` knows it without a sync, and the member's row says its own. `Stale`: the ref was not rebuilt for another
  reason (another process moved it, the build failed, its stack no longer forks). In every state but `Built` the ref
  keeps its tip, and no push may send it: only a `Built` tip is the stack's commits as they are.
- **Deletion.** A stack branch whose stack no longer forks (its root has no branch with two children, the root is gone,
  stacks are off) is deleted in one transaction with CAS on the listed tip (`branch-deck: delete stack branch`), best
  effort: a failure leaves it for the next sync. One with a remote branch stays, `Stale` without members, for the user
  to decide on (its pull request may be open); so does one a worktree has checked out. `BranchesGrouped` names the
  roots of the stack branches the sync reports (`stack_branches`), so the app drops the others at once.
- **Not a branch of the archive.** The listing of the sync has the stack branches (`read_baseline_listing` lists every
  namespace under the prefix), but the archive step and the integration detection leave them out (`branch_data_of`):
  a stack branch is never archived, and its tip must not name the detection note of a branch that is.
- **`brd status`** reads the state without a sync (`read_stack_branches`): blocked by the placement, else the
  remembered build of the current commits when the ref is at it, else stale; no git.

#### Sync inputs check

Auto-sync on Focus syncs only when what a sync reads changed since the last sync (`read_sync_inputs`,
`crates/sync-core/src/sync_inputs.rs`), so it is on by default: a focus of an unchanged repository costs two git
processes and the stats of nine files, no object read (three processes when HEAD's branch tracks another remote branch than
a `master` or `main`; `a_focus_with_unchanged_inputs_reads_only_the_fingerprint`); one, the `for-each-ref`, in the app and
the E2E server, whose session git knows the directories (`RepositoryStateCache::with_kept_facts`). The session decides it, not the
page: the main window tells the session its focus (`set_window_focus`), and Rust reads the setting
(`SessionHost::syncs_on_focus`); with it off, a focus starts no process. Nor does a focus, or a stamp of `brd`, of a
session that does not sync of itself (`Actor::syncs_itself`, an argument of `SyncScheduler::request`): its worktree was
never synced (below, "The first sync") and no sync of it committed a table, and the user asked no Sync and no rewrite
of it in the session. The first sync of a worktree never synced is the user's, as it writes its branches and notes, so
the Ready to Sync card stays until its Sync (`skipped`). Such a focus or stamp asks the host again whether the worktree
was synced before, on the blocking pool, as `brd sync` in a terminal may have marked it since the session opened.

1. `rev-parse --path-format=absolute --git-dir --git-common-dir`: where `config` and `config.worktree` are.
2. One `for-each-ref --format='%(HEAD)%(objectname) %(refname)%(if)%(HEAD)%(then) %(upstream)%(end)'` over the local
   branches without the virtual branches of the prefix (`--exclude=refs/heads/<prefix>/`, which the sync writes
   itself), the `master` and `main` of every remote (the baseline a fetch moves), every remote branch of the prefix
   (`refs/remotes/*/<prefix>/**`: a push from elsewhere of a virtual branch, of a stack branch by `brd safe-push` of a
   whole stack, of an unapplied branch by `brd push --unapplied`; `**`, as a glob matches the whole name and `*` no
   slash) but the branches of the shown reviews (`--exclude=refs/remotes/*/<prefix>/review/**`, [Review
   head](#review-head): a push of them changes nothing a sync reads) and the issue groups, the stack parents and the parked branches (not the rest of `refs/branch-deck/`: a
   review fetch writes there). `%(HEAD)` marks the branch HEAD is on, with its upstream, which `@{u}` makes the baseline.
3. Only when that upstream is not in the listing (`origin/develop`): `for-each-ref --format=%(objectname) <upstream>`,
   so a fetch of it is a change too.
4. The size and the modification time of `config`, `config.worktree` (descriptions, the `branchdeck.*` settings, the
   upstream configuration) and `.idea/vcs.xml` (issue links).
5. Which of the files git keeps in the worktree's git directory during an operation exist (`OPERATION_MARKERS` of
   `rewrite_guard.rs`: `rebase-merge`, `rebase-apply`, `MERGE_HEAD`, `CHERRY_PICK_HEAD`, `REVERT_HEAD`, `sequencer`),
   the files whose presence defers a sync: an abort of a rebase moves no ref, and still syncs the deferred sync
   (`changes_when_a_git_operation_starts_or_ends`). A detached HEAD needs nothing more: the listing then has no `*`
   line, and a branch checked out again adds it.

The inputs (`SyncInputs`) are the remote branches of the prefix by name with their commits, listed apart, and the hash
of the rest and the prefix: the prefix of the session (`SessionKey`, which Rust resolves for the repository; the git
prefix from the memo of `BranchPrefixes`, no process), so a changed prefix, the app's or the repository's own, changes
them (`changes_with_the_prefix_alone`), and is another session anyway. The session's scheduler reads them
(`repository_model::sync_scheduler`, [Session facts](#session-facts)): a run reads them first, so a commit made
while the sync runs is a change, or takes the ones its focus check just read, and the run that ended keeps them with
its outcome; a focus compares them. A focus that finds them unchanged is a fact of the session, not of its window: the
time of its check goes into the view (`RepositoryView::inputs_checked_at`, on the clock of `SessionHost::unix_now`, as
the time of the sync), in the patch before the answer, so every window of the session, the tool window of the IDE too,
says "Checked just now", until a run ends (`a_focus_that_finds_nothing_changed_is_told_to_every_window_until_a_run_ends`);
the check of an open says nothing. A run that failed or that git deferred is kept too: a focus that finds the inputs
it read answers its error and runs nothing, so a sync of a large repository that fails is not repeated on every return
to the window (`a_focus_after_a_failed_sync_reads_only_the_fingerprint`); an open of the repository (`Open`) and Sync
(`Manual`) run anyway, and a run under a prefix the config left (`prefix_changed`) is no outcome to keep. The session's own push moves the remote-tracking refs of what it sent (`refs/remotes/origin/<full
name>`, set by the push or by its fetch of a moved remote), and the table has its outcome already: the end of the push
puts those refs, at the remote tips of its statuses, into the inputs the scheduler keeps (`SyncScheduler::pushed`, no
git process), and into what a check or a run in flight read, which may be from before the push. So a focus right after
a push compares equal and syncs nothing (C4; `a_focus_after_the_sessions_own_push_runs_no_sync`); a push the page of an
E2E test answers moved no ref and writes only the table. Not in the inputs: the notes the sync writes, the
working tree (the paths that block an update are read by the next sync). The app keeps the issue links of a repository
(`RepositoryStateCache::issue_config`) while `.idea/vcs.xml` has the stamp they were read with, the one the inputs
hash, so the sync that an edit of the links starts reads the new ones
(`issue_config_follows_a_rewrite_of_vcs_xml`).

#### Virtual commit reuse

A sync reuses a virtual commit when the original's mapping note points to it; otherwise it copies the original again.
- **Reuse checks the parent.** The mapped commit must be in the existing branch with the new parent as its first
  parent (`log --format=%H %P %T %an %ae %at %B <branch> ^<base>`, one call per branch). A commit added below, or a new
  base, copies the rest again. A branch whose commits are all reused still moves if its old tip had more commits.
- **Reuse checks the source.** A note is `v-commit-v1:<copy>` and `v-commit-source-v1:<parent tree> <tree>`, the trees
  of the original it was copied from; the lines are read by their prefixes (`notes.rewriteMode=cat_sort_uniq` sorts
  them), and older binaries read the first. `git notes copy`, `git rebase` and `git commit --amend` with
  `notes.rewriteRef` carry a note to a commit whose trees or message changed: a copy whose message (the subject without
  the prefix and the body) or author (name, email, date) is not the commit's makes the note stale, and the commit is
  copied again (`warn!` "mapping note is stale"); a source that is not the commit's trees is checked by the tree, as an
  older note is (below). The trees come from the commit list (`%T` of every commit ahead of the baseline seeds the tree
  cache) and the listing of the branch, so the check of a matching source runs no git.
- **A resolve by words is in the note.** A copy whose conflict of git resolved by words has a third line,
  `v-commit-resolved-v1:<resolve version> <conflicts> <files>[ <generated>]` (`mapped_resolution`), `<generated>` the
  generated files it merged as compact JSON (`[{"path","generatedBy"}]`, `GeneratedFile::encode`, `mapped_generated`),
  left out for none: one line, since `notes.rewriteMode=cat_sort_uniq` sorts the lines, and a reader of the three
  numbers alone (before version 5) ignores the rest; a tail that does not parse reads as version 0, an older resolve.
  The reuse gives the commit row its counts and the sync its generated files, and `mapping_lines` copies it with the
  other two, as `brd move-hunk` keeps it. With `branchdeck.resolveByWords` off, such a note is
  stale, so the commit is copied again and gets the conflict of git. A note of an older resolve version
  (`RESOLVE_VERSION`) is checked once by the tree, as an older note is (below): a copy with the tree this resolve gives
  keeps its commit, no new copy and no push, and its note takes this version, so the next sync takes it as it is;
  another tree copies the commit again, and a conflict that this resolve leaves is the conflict of git. The check costs
  what a commit that conflicts and resolves costs, once: the merge with the messages of its conflict, one `check-attr`
  and one `cat-file`, its note in the notes `fast-import` of the sync
  (`process_budget_test::a_copy_of_an_older_resolve_is_checked_once`). A note of a newer version, written by a newer
  binary on the same repository, is taken as it is.
- **Older notes are checked by the tree.** A note without the source line, written before it, a note of an older
  resolve version, or any note with `SyncOptions::verify_mapping_notes` (`brd --no-cache`), is checked against the
  copy itself: the copy's tree must be
  the tree a copy would get (the original's tree on the same parent tree, else the merge the copy runs). A match keeps
  the copy and writes the note with its source, so an older copy (another committer date, from before the
  deterministic dates) is not replaced and its branch doesn't move; the cost is one merge per commit, once. A re-copy
  that writes the commit the note names is `unchanged` too.
- **The branch's commit that is the copy is kept, with or without a note.** A commit whose note is gone, or names a
  commit that is not on the new parent, is checked against the branch's commit on that parent (one line of first
  parents, read with the branch): the tree the copy gets, its message and its author keep that commit, `unchanged`,
  and its note is written anew. A fold, a squash, a drop or a reword below the original gives it new trees and a new
  committer and carries no note to it (see "Squash"), while what its copy holds stays; written again, the copy
  would get a newer date and a new id and a push of the same commits. The check costs the merge the copy runs anyway, no process more
  (`process_budget_test::a_sync_after_a_fold_below_a_branch_writes_only_the_folded_branch`). With
  `commit.gpgsign` only a note says that a copy is signed, so a commit without one is copied again.
- **Deterministic copies.** The committer date is the newest committer date of the original, the originals below it
  and the base (the base's date is read with its tree, once per sync before the builds start, not by each build that
  starts on it). The same originals on the same base give the same ids, even
  after the notes are lost. Both dates keep the original's timezone (`%aI`, `%cI` of the commit list), so the copies
  don't depend on the machine's timezone either. Copies written before these dates (89960d7, 2026-10-14) have other
  committer dates; the check by the tree above keeps them.
- **Rewords carry the notes.** A reword or move recreates every commit after the oldest reworded one, and its
  `fast-import` stream also writes the old commits' mapping notes onto the new ones (`N inline :<mark>`), both lines:
  the trees stay, so the source still holds. A reworded
  commit keeps its note only if its virtual commit stays the same: the subject without the grouping prefix and the
  body are unchanged, as in a move. Without this, each move would rebuild every virtual branch after it.
- **Bounded walk.** A reword reads only the first-parent history ahead of the baseline, notes included, with one
  `log --first-parent --boundary HEAD ^<baseline>` (the whole history on the local baseline branch, as the commit list
  does), and refuses a commit outside it; amend, drop and squash read down to their oldest target (see "Rewrite
  history").
- **One listing, one notes write.** A sync lists the branches under the prefix once, with its other refs
  (`RepoFacts`): the virtual tips decide reuse, the unapplied and archived names give the state of a stack parent
  without commits, and the archive step and the detection take the same listing. The branches return their mapping
  notes, and the sync writes them in one notes commit at the end; a note lost to a failed sync only costs a copy.
- **Archive before the rebuild.** Before any virtual branch is rebuilt, one transaction deletes the old integrated
  archives (`branch-deck: clean up archived branches`) and one moves the virtual branches no group has into
  `<prefix>/archived/<today>/` (`branch-deck: archive`: the create and the delete checked against the tip read), so a
  rebuilt `foo/bar` never meets the `foo` of a renamed group. Both are best effort: a failure leaves the refs as they
  are for the next sync. A branch checked out in a worktree (`%(worktreepath)` of the same `for-each-ref`) is left
  alone, because `update-ref` deletes a checked-out branch without asking. See
  [Integration Detection](integration-detection.md), decision 9.
- **Delete an archived branch.** "Delete Archived Branch…" reads the tip and `%(worktreepath)` with one
  `for-each-ref`, refuses a branch checked out in any worktree, as `git branch -D` would, naming the worktree, and
  deletes it in one transaction with a CAS on that tip (`branch-deck: delete <branch>`), not with `branch -D`
  (`crates/sync-core/src/delete_archived_branch.rs`).
- **Stacks.** A stacked branch is built on its parent's new head (see [Stacked Branches](../../openspec/specs/branch/stacked-branches/spec.md)).
  Each branch is a build task, which publishes its head once its commit writer has ended, and a finish task for the ref,
  the status and the remote status. A child is spawned only once its parent's head is known, so no task holds a slot
  of the process limit while it waits; ready branches start longest chain first. The tasks take their slots from one
  `ProcessPermits` (`crates/git-executor/src/concurrency.rs`), which the integration detection running beside them
  shares, so the sync as a whole runs at most `max_parallel_git_processes()` of them at a time. A rebuilt child's tip gets a note on
  `refs/notes/branch-deck/stack` naming its base, in the same `fast-import` run as the mapping notes (one notes commit
  per ref), for the integration detection of its archived branch.

Code: `crates/git-ops/src/copy_commit.rs`, `crates/sync-core/src/branch_processor.rs`,
`crates/git-ops/src/reword_commits.rs`, `crates/history-rewrite/src/reword.rs`.

The sync that `brd push`, `brd safe-push`, `brd land`, `brd request-review`, `brd pick`, `brd shown` and a rewrite run
first (`bd_core::sync_command::sync`) sets `SyncOptions::archive_checks` to `ArchiveChecks::Needed`: it checks only the archives that an
idle stack parent, parked branch or need names, with any suffix `-N` (`history_rewrite::stack_parents::may_archive_any`),
whose results `integrated_children` reads. An archive no check reached yet would hold the command for its first check.
The archive listing keeps the subjects of the unapplied tips; the cleanup of old archives and companion needs keep their
checks. Explicit `brd sync` (`sync_in_full`, `ArchiveChecks::All`) checks every archive.
The app's session sets `ArchiveChecks::Deferred`: its sync checks the same archives as the sync before a command and
hands the others to `GitSessionHost` as `DeferredArchiveDetection`, with the baseline commit it read. The host checks
them after the sync, only when there are any; their rows stay loading and later patches fill them. The actor accepts
results only from the current run: a new run or a closed session cancels the reporter, and a late result cannot restore
a deleted archive.
Detection workers send completed checks to one collector through a bounded channel. The collector reports each at once
and writes the notes every `CHECKPOINT_SIZE` (16) results and at the end, so a short scan writes once (three processes)
and a scan the end of the process stops keeps all but its last results. When the reporter fails, the workers finish the
jobs they hold and the collector writes every completed check before it returns the error.

#### Patch equivalents

`git_ops::patch_equivalents` answers what `--cherry-mark` of a symmetric difference answers for a few commits against a
large range: which commits of the range carry the patch of each. The range is the history above an old base, the
baseline among it; in a monorepo six weeks of it are 180 000 commits, whose patch ids `--cherry-mark` takes all
(minutes). A commit with the patch of another changes the same set of paths, so any one of them:

1. one `diff-tree --stdin -r -z --name-only --no-renames` of the commits (`changed_path_sets`): a commit without paths
   (a merge, an empty commit) or with a path that holds a line break or ends with a carriage return has no
   equivalent, and no walk runs when none is left;
2. one `git --literal-pathspecs log --no-merges --full-history --full-diff --no-renames --name-only -z --stdin`, the
   revisions, `--` and the longest path of each commit on its stdin (no limit of the command line): the commits of the
   range that change one of them, newest first, each with all its paths. Git skips the others by the changed-path Bloom
   filters of the commit graph where the repository has them (1.5 s for one path over 180 000 commits, 4 s without);
   one path per commit keeps the false hits of a filter few. `--full-history`: a copy on a side branch of a merge that
   the simplification of history would drop is a candidate too;
3. one `diff-tree --stdin -p` and one `patch-id --stable` of the commits and the candidates with the same set of paths
   (`landed_pairing::patch_ids`, git's default context; `patch-id` hashes the blobs of a binary file since git 2.40),
   none without one. Many to one, as `--cherry-mark`; a commit is no equivalent of itself, and one the range has itself
   is reported as in it (merged).

The result keeps the first equivalent in upstream walk order, including when commit times are equal.
The first archive check reads the branch side, then looks for its equivalents in `<baseline> ^<tip>` with the same exclusions.
It uses the full cherry-mark scan for commits without usable paths.

The walks of `log -z --name-only` (the candidates, `paths::commits_touching`, the missing commits of a conflict view)
put an empty field before each commit (`git_ops::paths::name_only_records`): no path is empty, so a path may hold any
byte but NUL, `0x01` too.

No author filter: a squash merge or a cherry-pick by someone else is found. The remote status of a branch looks for
the copies of its remote commits in `<local> ^<remote>` this way (docs/design/remote-status.md, Decision 5), and the
rechecks of the `NotIntegrated` archived branches of a detection for the equivalents of their orphaned commits in the
baseline commits since their notes, one walk for all of them (`rebase::RecheckMatches`,
docs/design/integration-detection.md, Decision 5); a commit it cannot look for (`PatchEquivalents::unchecked`) leaves
its recheck to a cherry-mark scan of its own.

#### Object cache

`brd commits` and `brd status --stats` read the changes of each commit (files, statuses, line counts, the line ranges
of the blocks and the blob ids before and after) from a disk cache before they run git. Only for the commits it misses
they run one `log --no-walk=unsorted --stdin -z --raw --numstat --no-abbrev` (`--no-abbrev`, not `--abbrev=40`, so a
SHA-256 id stays whole) and one `cat-file --batch` of the blobs that the diff caches lack. The blocks are those of the
diff views under `Default` (`file_diffs::blocks`), with their counts; git's counts (`--numstat`) stay beside them for
the Shape of a review, which counts as `git diff --stat` does.
- **Safe without invalidation** (but `review_answer`, `patronus_robots` and `build_result`, below). Keys are object ids (`remote_status`, `stack_branch`: a hash of them), and an object never changes: the changes of a commit against
  its first parent with fixed diff options (`-M`, `--no-ext-diff`, `--no-textconv`; the blocks come from the diff
  engine, so `diff.algorithm` changes no dependency edge, and git's counts take `--diff-algorithm=myers`) are the same
  forever. Entries are only evicted, never stale. Each
  store versions its values in its database name (`commit_diff.v6`, `Store::version`), bumped when their type, the
  options or the engine that compute them change; opening drops the older versions of a store, and a bump of one store keeps the
  others, the costly `merge_result` above all.
- **Shared by processes.** The cache is four LMDB environments in `$GIT_COMMON_DIR/branch-deck/cache/`, shared
  by every worktree and by the app and parallel `brd` calls: writers are serialized by LMDB's lock file, readers never
  wait. This is why LMDB: redb, fjall and sled lock their file for one process, and SQLite would add a query and a copy
  to every read of immutable, id-keyed values. Each environment is a store of psi-syntax's `lmdb-env` (a revision of
  the public mirror, `crates/object-cache/Cargo.toml`), the crate accio's forward store shares (decision
  2026-11-09-lmdb-env-in-psi-syntax of accio), and holds the rules both learned, each a doc comment and a test there:
  one environment per directory in a process, its slot alone held across the open and the close, so an open that waits
  for `open.lock` of another process keeps no other directory waiting; the last handle closes it (the app keeps one
  per repository while it runs), as on macOS LMDB locks an environment with a System V semaphore set that only its
  close removes, and the environments of deleted test directories would use up the system's sets until every open
  fails with `ENOSPC`; a reader slot is held per transaction, not per thread, and the readers of a dead process are
  cleared, so a `brd` killed in a read pins no page while the app keeps the environment open.
- **A semaphore set of its own** (`lmdb-env`'s `semaphore`, macOS). LMDB keys the set by `ftok(lock.mdb, 'M')`,
  and macOS's `ftok` keeps only the low 16 bits of the inode and the low 8 of the device, so two lock files of one
  volume could share a set: the first user of one reset it, and the last user of either removed it under the other,
  whose every later open failed with `EINVAL`. The tests of a checkout, thousands of environments in temporary
  directories, so took `merges/` of the monorepo's cache from every `brd` while the app had it open, and `brd
  robot-stats` listed every week again on each run. Before LMDB first opens an environment (no process holds its lock
  file), a lock file whose key names a set already is made again, with another inode; the opens and closes of a
  directory run one at a time under its `open.lock`, and an `EINVAL` of a race with an older build opens once more.
  Each environment opens on its own: one that cannot misses its stores, logged as a warning, and the others work.
- **One write transaction per phase.** Each commit of a write transaction syncs the file (`F_FULLFSYNC` on macOS,
  ~4 ms) and holds the writer lock that parallel `brd` calls wait for, so callers write a batch, never one entry per
  transaction in a loop. The sync stays: without it (`MDB_NOSYNC`) a power loss can leave a wrong but readable tree
  id in `merge_result`, and a check would build a branch from it (LMDB keeps its integrity without the sync only on a
  file system that keeps the order of writes, which APFS does not promise; LMDB stores no checksum).
  `lmdb-env`'s `the_default_config_syncs_every_commit_and_a_tests_does_not` pins it. Only a test opens the cache without it
  (`CacheConfig::sync_commits` off: `brd` of the fixtures through `Environment::flush_to_drive`, `empty_cache` of
  `test_utils::process_budget`, the tests of the crate), a value the app and `brd` never have: a test outlives no power
  loss, and the thousands of commits of a full run in 20 processes at once queued at the drive, 66 s of the tests' time
  (the same test; [Fast Rust Tests](../contributing/rust-tests.md#beyond-the-processes)).
  The first open of an environment in a process decides for every later handle of it. Measured 2026-10-24 on the monorepo clone of `pnpm
  perf:monorepo`: a write transaction of 20 entries takes 3.9-4.0 ms synced, 0.02 ms with `MDB_NOSYNC`, and as much
  with `MDB_NOMETASYNC` as synced (LMDB on macOS syncs the data with `F_FULLFSYNC` and writes the meta page with
  `O_DSYNC`, the cheap part); a command writes few transactions: a full sync 4, a cold `commits` 2, a cold `check` 7,
  a warm one none, so the sync costs a cold command at most ~30 ms. Opening an existing cache and closing it takes
  ~1 ms (four environments, their semaphores, `open.lock`; `brd status` 20 runs 1.19-1.22 s with the cache and
  without it), a fresh one 18 ms (the first commit of each environment creates its databases): the app opens a
  repository's cache once per process, `brd` once per command, and only a new cache (a test, an E2E repository) pays
  the creation
- **Never in the way.** The map size caps each environment; a full map clears the stores of that environment and the
  write is retried. What is bulky and cheap to read again never evicts what is costly: the diffs and merges of
  `file_diff` and `file_merge`, with what a diff left to the other files of its subject (`file_leftovers`), in
  `cache/patches/` (512 MiB); the merges of `merge_result`, the trees of `commit_tree`
  and the resolves of `word_resolution` in `cache/merges/` (256 MiB: about 250 and 130 bytes an entry, the merges and
  trees of some 700,000 commit copies); the conflict views
  of `conflict_info` and the chains of `conflict_chain` in `cache/conflicts/` (512 MiB; a view is a few kilobytes,
  one above 64 MiB encoded is not kept), so the diffs, lines and summaries of the
  main environment (`cache/`, 1 GiB) and the conflict views never clear the merges a check costs most to learn again. A
  store moved to another environment is dropped from the old one on open, and a retired store (`RETIRED_STORES`:
  `commit_patch`, the patches of the old diff views) from every environment. Any error is a miss,
  never a failed command, and `--no-cache` bypasses it. `--no-cache` also makes a sync and a check verify every mapping
  note against the tree of its copy (see "Virtual commit reuse"). The cache holds only derived data: no ref, index or working
  tree is read or written through it.
- `merge_result` ((base, commit, target) trees → result tree or conflict files) and `commit_tree` (commit → tree) are
  read and written by `brd check` through the `MergeMemo` of the tree cache (`crates/git-ops/src/merge_memo.rs`). A
  sync remembers no merge: its merges already run in the branch's one `merge-tree --stdin` process. The memo of a check
  (`CacheMemo`, `crates/sync-core/src/cache_memo.rs`) keeps what it learns in memory and writes it once after the
  branches are built, before the dangling references: in the monorepo a cold check wrote 52 transactions (~200 ms),
  now one (~10–25 ms).
- **A remembered tree may be gone.** The trees of trial builds are on no ref, so `gc` prunes them while their
  `merge_result` entries stay, and a copy written onto a pruned tree fails. A remembered clean merge counts only after
  one `cat-file --batch-check=%(objecttype)` per check, started at the first such hit, answers `tree` for it; a
  missing tree, or a failure to ask, is a miss, and the merge runs again and overwrites the entry. A conflict names
  only paths and needs no check.
- `word_resolution` ((resolve version, base, commit, target) trees → the tree with the resolved files and git's
  conflicts in each, or that the cherry-pick does not resolve; see "Resolve by words") holds what the resolve by words
  gave. `merge_result` keeps what git gives, whatever the setting, and only a sync or a check with the resolve on reads
  this store. `RESOLVE_VERSION` (`word_resolve.rs`) is part of the key, and its first write clears the store.
- `conflict_info` ((view version, resolve mode, commit, its parent, the commit it is applied onto), full ids → the conflict view,
  `MergeConflictInfo`) is written and read by the sync of the app and of `brd` through the `ConflictMemo` of its tree
  cache (`crates/sync-core/src/cache_memo.rs`, `SyncOptions::object_cache`). The view of a conflict reads only those
  commits and what they reach, so it is the same at every sync of the unchanged branch, whose copies are
  deterministic: the cherry-pick returns the remembered view before it merges (`MergeMemo::conflict`), and the
  branch runs neither its own `merge-tree` nor the analysis (`an_unchanged_sync_of_a_conflicting_branch`; 7 processes
  per conflicting branch: an unchanged `brd sync` of the monorepo clone with 16 of them ran 150 processes, now 41). The
  view is remembered before the sync names the branches of its missing commits, which it does again on each read; a
  view whose analysis fell back (a failed divergence walk, list of missing commits or read of the merged files) is not
  remembered. The views wait in memory and are written in one transaction when the sync's tree cache drops. `CONFLICT_INFO_VERSION`
  (`merge_memo.rs`) is part of the key: a change of `MergeConflictInfo` or of `build_merge_conflict_info` bumps it,
  and its first write clears the store. So is the resolve mode of the sync (`ResolveMode::key`: 0 off, else
  `RESOLVE_VERSION`): a conflict that a sync with the resolve off remembers may resolve with it on, and the cherry-pick
  takes a remembered view before it merges. A check reports light conflicts and reads none; `--no-cache` analyses every
  conflict.
- `conflict_chain` ((chain version, a hash of the branch's full name, its base and the resolve mode) → the originals before the conflict
  and their copies with their trees) is written and read by the sync through `ChainMemo`
  (`crates/sync-core/src/conflict_chain.rs`), in the conflict environment beside the views: a conflicting branch whose
  originals still start with those commits takes the copies instead of merging and writing them again (see "A
  conflicting branch keeps its copies" in "Virtual branch sync"; the copies are on `refs/branch-deck/conflict/`, which
  keeps them from `gc`). Not in the key, as for `conflict_info`: the merge config and the version of git.
  `CONFLICT_CHAIN_VERSION` (`merge_memo.rs`) is part of the key: a change of how `copy_commit` copies a commit bumps it
  (4: the generated files a copy merged, kept as a JSON string, since `postcard` cannot read the tagged `GeneratedBy`),
  and its first write clears the store. The new chains are written in one transaction when the memo drops.
- `commit_files` (commit → files with statuses and line counts, no hunks) is read and written by the app for the
  commit rows (see "Commit files" below) and by the review pre-check for the paths of the commits (see "Patronus
  review pre-check"). It is a store of its own: an entry without hunks in `commit_diff` would read as "no hunks" to
  `brd`.
- `remote_status` ((status version, a hash of the branch's tip, its remote tip, the baseline commit, a stacked
  branch's parent head, where the parent's commits came from and the user's email) → the remote status without its
  push time) is read and written by the sync of the app and of `brd`, and by `brd push --remote`, through
  `RemoteStatusMemo` (`crates/sync-core/src/remote_status.rs`), after the process's own memory of the statuses. The
  walks of a status read only what those commits reach above the baseline, so an unchanged `brd sync` walks no branch
  (`an_unchanged_sync_of_pushed_branches_in_a_new_process`); a status with a ref name among its commits is not kept.
  The push time is not a function of the commits (push X, fetch Y, push X again), so it is not kept: the first status
  that needs one reads the push times of all branches of the operation with one `reflog`. The computed statuses wait
  in memory and are written in one transaction when the memo drops; a remote branch at the branch's tip ran no walk
  and is not written. The version is part of the key (it covers `DROPPED_COMMITS_LIMIT`), and its first write clears
  the store.
- `stack_branch` ((build version, a hash of the base and the ids of the original commits of a stack branch, in their
  order) → what their build gave: the tip, or the commit that conflicts and its files) is read and written by the sync
  of the app and of `brd` through `StackBuilds` (`crates/sync-core/src/stack_branch.rs`), after the memory of the
  process, and read by `brd status`. The copies are deterministic, so the build is a function of those commits; the new
  builds are written in one transaction when the sync drops the memo. `STACK_BUILD_VERSION` is part of the key: a
  change of the copies bumps it (4: the merges by words of generated files of the build, as JSON), and its first write
  clears the store.
- `review_answer` (a hash of what the Patronus pre-check decides on → its answer and when it was fetched) is the first
  store not keyed by object ids or a hash of them: the ownership rules of the target can outdate an answer, so the reader decides how
  long it holds (`remote_facts::review_readiness`): an answer that evaluated the pull request a day, one without the
  evaluation 2 minutes while approvals are missing, 10 without. Errors are never written; `brd safe-push` always asks
  again and writes the answer for the app.
- `patronus_robots` (a hash of the Patronus server and token, the Space repository and the branch prefix → the user's
  robots as last listed and polled, when, and a rejected token or a backoff) keeps what `brd status` would ask Patronus
  on every call (`crates/bd-remote/src/robot_list.rs`): the reader decides how long it holds, a minute while a robot of it
  runs, five while none does, then a list of the robots started since and a poll of the running ones are merged into
  it ("Load on Patronus" in [Patronus](../../openspec/specs/branch/patronus/spec.md#load-on-patronus)). `brd push`, `brd
  safe-push` and `brd robot` list fresh and write it; the app's sessions keep their robots in memory, a fact of
  each session ([Session facts](#session-facts)).
- `build_result` ((key version, a hash of the command, `BD_BRANCH` and the sorted `(path, object id)` pairs of what the
  build extracts: one `("", tree id)` without `--build-paths`) → it passed) is the second: `brd check --build` reads it
  in one transaction before the builds and writes the new passes in one after them, so a build that passed on a tree
  is not run again. Only a pass is kept: a failure may be by chance (a flaky test, a full disk), and runs again. Not
  `BD_COMMIT`: a regroup writes new commits of the same trees, and a key with the commit would miss after each of
  them. The key knows only the tree: a build that reads something else is outdated by it without a miss, the
  environment (a JDK, a toolchain) and the commit itself, which `export-subst` of `git archive` writes into the files
  of a path with that attribute. `--rebuild` runs the command anyway and writes its pass again; `--no-cache` skips the
  whole cache, the merges included. `BUILD_KEY_VERSION` (`check_command.rs`) is part of the key: a change of what the
  build sees bumps it, and its first write clears the store.

Code: `crates/object-cache/src/cache.rs`, `crates/object-cache/src/build_result.rs`, `crates/trial-check/src/diff_scan.rs`.

#### Symbol summaries

The dependencies by symbols ([Symbol Dependencies](symbol-dependencies.md)) read the source files the commits change,
before and after each commit, by blob id; nothing reads the working tree or an index of the whole tree.
- **Blob ids from the same log.** The `log --raw` of the commit diffs runs with `--no-abbrev` (not `--abbrev=40`,
  which would cut a SHA-256 id), so every changed file carries the ids of its two blobs; a side without the file, a
  symlink (`120000`) and a submodule (`160000`) have none.
- **Two processes per scan, but a configuration extended beyond them.** One `cat-file --batch -Z` of the directories above the source files at HEAD
  (`HEAD:<dir>`, on stdin: thousands of directories don't fit a command line on Windows; the review plan reads them at
  the head it reviews, `<head>:<dir>`, since a pull request is not checked out) gives the module roots, the
  crates' `Cargo.toml` and the `tsconfig*.json` files (the modules the review plan shows are accio's, `accio modules`); one `cat-file --batch -Z` reads the blobs the object cache
  misses together with those manifests (`read_blob_bytes`). A `tsconfig*.json` is read as tsc reads it, with its
  `extends` chain (`js_syntax::tsconfig`, psi-syntax's reader, which accio's modules use too): a `tsconfig*.json` it
  extends in a directory above the files is among those blobs, and a name it tries that those directories lack (a
  name without `.json`) costs nothing, since the trees list their files; any other configuration it extends
  (`./base.json` beside the files, one in another directory) is read in one batch more a level of the chains, by its
  blob when those trees list it, else at the revision by its path.
- **Cached by blob id.** The `blob_summary` store keys a summary by the extractor version (the rules and the
  revision of psi-syntax), the language and the blob id; the first write of another version clears the store once. A
  truncated summary (over a size limit, nested deeper than its parse reads) is not cached. The parse runs on one thread per core, each with its own parsers.
- **The index is the range.** Only the declarations the commits ahead of the baseline add or change are looked up (a
  changed member brings the overloads its file had before along); a use of anything else is no edge.

Code: `crates/trial-check/src/symbol_scan.rs`, `crates/trial-check/src/module_roots.rs`,
`crates/trial-check/src/symbol_dependencies.rs`, `crates/object-cache/src/blob_summary.rs`, `psi-syntax:crates/code-symbols`.

#### Commit files

The commit rows show "3 files · +42 −7", and the commit preview lists the files with their diffs
([Commit Files](../../openspec/specs/commit/commit-files/spec.md)). Both are read-only:
- **One process per list.** `get_commits_files` reads the commits of an expanded branch (or the unassigned commits)
  with one `diff-tree --stdin --raw --numstat -z -r -M --root --diff-merges=first-parent`, the ids on stdin. The output
  is NUL-separated: each commit id, its `--raw` entries (status letter, paths verbatim, the blob ids of both sides), then
  its `--numstat` entries in the same order (`-` counts for a binary file). A zero id is a missing side. The id of a
  submodule (`submodule: true`) is the commit it points to. `get_commit_files` is the same for one commit, when a
  preview shows a commit no list loaded. The ids must be full object ids, so none reads as an option or a revision.
- **Cached by commit id** in the `commit_files` store of the object cache: the commits the output lists are written
  back, so a commit seen once costs no process again, also in a later session. A commit the output doesn't list (no
  changes, or not fetched yet) is not cached. The app resolves `--git-common-dir` once per repository
  (`RepositoryStateCache`) to open the cache; outside a repository the cache is disabled and the read still runs.
- **No warm.** With the files of a list in the store, the first view of a commit needs no `diff-tree`: `get_file_diffs`
  reads its blobs with one `cat-file` and compares them ([Diff View](diff-view.md)). Measured on the last 100 commits
  with the list cached and an empty `file_diff` store, the first content of a view came after 16 ms (p50) and 39 ms
  (max) in Branch Deck, 8 ms and 29 ms in the monorepo, so nothing reads the diffs of the listed commits ahead. The old
  patch warm saved a `diff-tree -p`, 146 ms (p50) in the monorepo.
- **One reader of `cat-file --batch`.** `for_each_object` and `read_objects` (`crates/git-ops/src/cat_file_batch.rs`)
  write the names NUL-terminated (`--buffer -Z`, so a `<rev>:<path>` may hold a space or a newline) and parse the
  output as it streams: each header gives the size, so the content of an object over the caller's limit is skipped
  as it arrives, never buffered, and reported as too large with its size; `<name> missing` and `ambiguous` are
  missing. Memory holds one object within the limit, not the output, and each object's bytes are handed over without
  a copy. The blobs of the diff view, the texts of the conflict view (`MAX_BLOB_BYTES`) and of the dangling-reference
  check, the blobs and trees of the symbol scan (`object_texts.rs`, which also holds the one binary test,
  `is_binary`), the raw commits of a rewrite (`read_raw_commits`), the line maps (`store_lines.rs`), the blobs of a
  hunk move (`move_hunk.rs`), the `OWNERSHIP` files (`ownership.rs`) and the session and round objects of a resolve
  session (`update_resolve.rs`) read through it; no other parser of its output exists.
- The frontend keeps the files by commit id in memory (`src/stores/commit-files.ts`) and asks only for the ids it
  doesn't have; a second request for an id waits for the one in flight.
- **A range** (`DiffSubject::Range`, the review of a pull request or of a branch, see "Review fetch"): its files come
  from one `diff-tree --raw --numstat -z --no-commit-id` with `-l1000` and `--end-of-options <base> <head>`, never
  `--stdin` (`read_diff_files`). `get_range_files` and the diffs of the range (`FileDiffs::stream`) keep them in
  memory only, in one cache (`RangeFilesCache`, `crates/file-diffs/src/range_files.rs`, `FileDiffs::range_files`: 16
  MiB weighed by the paths and 64 bytes a file), and the readers of one range at the same time run one read: opening
  a range review runs one `diff-tree`, not one for the list and one for the diffs. It passes `-c core.bigFileThreshold=8m` (= `MAX_BLOB_BYTES`): a range may change
  thousands of files, and a file the diff view can't show is counted as binary instead of read. A commit keeps exactly its arguments. Both ids must be full object
  ids, as for a commit. The returned `commitId` is `"<base>..<head>"` (`DiffSubject::id`), which the frontend keys
  by. A range is never written to the object cache: a `commit_files` entry is keyed by one commit, and a range on the
  head's key would answer the commit's files with the range's.
- **The ranges of the layers of a stack** (what each layer leaves to read, `get_range_readings`): the ranges memory
  misses list in one `diff-tree --stdin --raw --numstat -z` with the config and the rename limit of a range, a
  `<head> <base>` line each (`read_ranges_files`, `RangeFilesCache::read_many`), keyed by the head; a range whose head
  another range of the call has lists alone. The blobs of every pair no cache has, of all the layers, then come in one
  `cat-file --batch` (`FileDiffs::ready_ranges`), and the diffs of each layer from memory: one process a phase,
  whatever the number of layers ([Range Reading](../../openspec/specs/review/range-reading/spec.md)).

Code: `crates/git-ops/src/commit_files.rs`, `crates/git-ops/src/cat_file_batch.rs`,
`crates/object-cache/src/commit_files.rs`, `crates/app-api/src/reads/commits.rs`, `crates/file-diffs/src/range_files.rs`,
`crates/app-api/src/repository_state.rs`.

#### File diffs

The views get the diff of each file as typed JSON, never as patch text ([Text Diff Engine](text-diff.md), "Model").
`FileDiffs` (`crates/file-diffs`) reads a subject and compares each file with `line-diff`. It is a crate of its own
above `git-ops`, because it joins the git reads with the comparison and the declarations of `code-symbols`, which the
git plumbing does not depend on.

- **The file list.** A commit and a range take the files of "Commit files": the raw entries name the blob ids of both
  sides. A commit that the `commit_files` store has costs no process. The working tree is one
  `status --porcelain=v2 -z --untracked-files=all`: each tracked entry names its `HEAD` blob id, and the new side is
  the file on the disk. Its id is the blob id of its bytes, as `git hash-object --no-filters` gives it. A symlink is
  its target. A file with a conflict compares its `ours` stage with the working tree.
- **The stream.** `get_file_diffs` sends events through a Tauri `Channel`: `files` once (the headers in the order of
  git), then a `content` for each file, then a `scopes` for a text that the caches did not have, then a `marks` for
  each file the others of its subject say something of ("The subject" below); the read ends there and asks no
  index ("The index" below). The files in view (`priority_paths`) come first, then the others in the order of the tree,
  for the cache reads, the blob reads and the work; the events go out as the results come. `FileDiffs::read`
  collects the same events, for the tests and the command line.
- **The blobs and the workers.** One `cat-file --batch` reads the blobs that no cache has, at most `MAX_BLOB_BYTES`
  (8 MiB) each. A file goes to a worker as soon as both its sides are read: the cores but one run the comparisons and
  the parses (`std::thread::scope`), while the thread of the caller reads the blobs and sends the events. A file holds
  its texts only until its worker has it, so memory holds the files in flight, not the subject. A diff of a commit
  costs two processes, and none when the caches have every diff.
- **The content.** A side that git counts no lines for, or a side with a NUL in its first 8000 bytes, gives `Binary`. A
  side over 8 MiB gives `TooLarge` with the sizes. A submodule gives `Submodule` with the commit of each side, as git
  writes `Subproject commit <id>`; in the working tree its new side is the commit in the index. A blob that git cannot
  read (a pruned object, a partial clone) gives `Missing`, which no cache keeps. Else the diff is a `TextDiff`; a text
  that is not UTF-8 is compared as decoded, with U+FFFD for each bad byte.
- **Budgets.** In a view each file has 100 ms for its inner ranges; after that, it is compared by line
  (`line_level_only`). Its line comparison has 1 s; after that, it is one block. These budgets catch a pathological
  file only. No budget spans the subject, so the result does not depend on the order of the files. A scan
  (`blocks_of`: the hunks of a commit in `commit_diff`, its patch, the pairs of a review plan) has no deadline: the
  limits of the work alone bound it (`MAX_INNER_BYTES`, `MAX_INNER_LINES`, the changes a comparison may count), and it
  takes no diff by lines alone from memory, so its blocks are the same under any load. Measured on 191,924 pairs of
  20,000 commits of the IntelliJ monorepo (`crates/file-diffs/examples/scan_limits.rs`): 18% more time than under the
  budgets of the views, which cut 17 pairs short (14 with other blocks); the longest pair 2.2 s, a 4.6 MB file over
  the inner limits.
- **Scopes.** The types, functions and modules of each side are its scopes, with the label `Outer › inner`, for the
  hunk headers of a view. They come from the summary of the blob in the `blob_summary` store, which the sync of the
  branches made already for most commits. A side without one is parsed (`code_symbols::extract::summarize`), and its
  summary goes to the store. The parse costs more than the comparison (8.1 s against 0.9 s over 300 commits of Branch
  Deck, one thread), so the `content` of a text goes out before its `scopes`. The same event carries the blocks of
  the imports alone (`import_blocks`): each changed line of each side in an import or package statement of the
  summary (`FileSummary::import_lines`) or blank, which a review with its plan plays down. A summary counts the
  lines of git (a line ends at `\n` alone) and the blocks those of the diffs (at a lone `\r` too), so the lines of
  the scopes and of the statements are translated first (`side_facts`, `line_diff::text_lines::TextLines::of_git`):
  under a lone `\r` a line of code right above the imports would else be an import, and a scope would start a line
  early.
- **Marks.** The marks of a text ([Quiet Changes](../../openspec/specs/commit/quiet-changes/spec.md),
  `psi-syntax:crates/diff-marks/src/marks.rs`) go out with its `content`, not after it: they change the rows a view draws. So a
  block is first asked a question of its characters alone, and only a file with a block that may hold a run is
  parsed for its tokens, once per blob and grammar (a memory cache of 32 MiB beside the highlightings): 3.2 ms a
  side of 3,300 lines, no time limit, the limits are of work ([Diff View](diff-view.md#marks) has the numbers). The
  lines that moved within the file (`line_diff::moves::find_moves`) are read after the runs, from the lines of the
  two texts, with no parse, for every pair. The budgets above change no mark: the runs read the blocks and the
  tokens, the moves the blocks and the lines, never the inner ranges, so a diff the time cut short has the marks of
  its blocks; only a side over the size of the inner ranges has no runs.
- **The subject.** What only the other files of a subject explain
  ([Quiet Changes](../../openspec/specs/commit/quiet-changes/spec.md), "Subject"; `psi-syntax:crates/diff-marks/src/marks_subject.rs`):
  the lines that moved from one file to another, and the names one file declares and others use. It costs no git
  process: the worker of a pair, where its texts are, keeps what the pair leaves to the other files
  (`psi-syntax:crates/diff-marks/src/leftovers.rs`: the changed lines no mark took as hashed keys, the names it declares none of
  with the runs their blocks would have, the places of its declarations), and the pass is a function of what the
  pairs are and left, in the order of git. When the caches have every pair it runs before the first `content`, which
  carries its marks; else each `content` goes out as it is known, with the marks of its pair, and the pass runs once
  all are: a `marks` event for each file it says something of. Such an event adds runs that are labels and words; it
  takes no row of a file and no stop. Nothing of a subject enters a cache: the same pair stands in other commits
  beside other files.
- **The index.** The declarations of the names a subject renamed that are not local are asked of the index of the
  repository in a read of its own, `get_index_marks` (`FileDiffs::index_marks`), all in one process: `accio
  renames --no-build --format json --project <root> --base <the old tree> --ref <the new tree> --pairs-from -`, a
  line `<old place><TAB><new place>` per declaration on its standard input (`SymbolIndex::renames`). The read of the
  diffs never waits for it: with an index on the machine the names say `asked`, and the window asks of the subject
  it shows, after its diffs. The pairs of the subject come from the caches again (one list, no blob; a pair they
  lost is compared again), so the question costs no git process beside the list. Only a commit and a range named by
  full object ids are asked (the parent `<id>~1` and the commit, the base and the head), never the working tree,
  whose tree the index would read later than the diffs; only the declarations of Kotlin and Java files, the two
  languages whose uses accio proves; and only an accio whose `versions` says that it answers `renames` at the
  revision this reader was written for (`RENAMES_ANSWER`; one more process, once for each build of the executable,
  told by its size and the time it was written, as its `--version` is: the app outlives an update of accio). An
  answer is kept in memory by the repository, the two trees and the declarations asked (16 MiB): two trees never
  change, so a subject shown again starts no process. Only a final answer is kept (`RenameAnswer::is_final`, the
  `final` of accio, complete or not): one that the clock of the query cut (accio's 30 s, shared by the declarations
  of the call, which then unsettle each other) is used for its question, and the next asks its pair again in one
  call without the pairs memory has (`FileDiffs::ask_again`), since it is a function of the load of the machine, not
  of the two trees; memory holds an empty answer in its place. An accio before `final` writes none: nothing of it is
  kept. No index
  of the repository (`available: false`), an accio without the answer, a failure and an answer of another number
  of pairs leave the names `unavailable`, and are not kept; none fails a read. One question per window (`Windows::begin_index_marks`): a newer one supersedes the
  one in flight, whose query is killed, as is the query of a window that closed or loads again (`Windows::shows`:
  the page of a window that went away never says so itself); it answers nothing then, and the names stay `asked`
  for the next question. The question answers in stages on its channel (`IndexMarks`), the renames first: once they
  are told, it asks which declarations the subject moved whole, where a file of it deletes a line and one adds one
  (`Subject::may_move`): `accio moves --no-build --format json --project <root> --base <the old tree> --ref <the new
  tree> --limit 500` (`SymbolIndex::moves`), one process, only of an accio whose `versions` says `moves` 2
  (`MOVES_ANSWER`); bound by work alone, its answer is kept by the two trees, and no answer moves nothing. A moves
  query reads the declarations of every changed file of both trees and takes seconds where the renames take a
  fraction of one, so it never delays their proofs. Where a file follows a declaration that moved under another
  owner (`Subject::move_questions`), one more `accio renames` lists the uses of those declarations, a line `<old
  path>:<line><TAB><new path>:<line>` each (the line of the name, which holds no declaration before it), its final
  answers kept as those of the renames. The e2e server answers from the fixture of its repository
  (`.git/branch-deck-accio.json`, `renames` by the old place of a pair, `moves` whatever the trees; without either, no
  answer).
- **Caches.** A diff is keyed by its blob pair, the whitespace policy and how each side is read
  (`diff_options`, the one function of the views and of `blocks_of`): by its grammar, since the scopes and the marks
  of the same bytes are others in a `.ts` and a `.tsx` file, a `.kt` and a `.kts`, a `BUILD` and a `.bzl`; without a
  grammar, by whether its indentation has a meaning (`indentation_matters`), since a line that stayed at its
  indent while its move shifted is an edited line in a `.py` file and the same line in a `.txt` file. Blobs never
  change, so one entry serves every commit, range and window that shows the pair. Memory first (64 MiB), then the
  `file_diff` store, under `model_version()`: `MODEL_VERSION` with the version of the tokens (`store_version`,
  `code_tokens::tokens_version`), that of the rules the names of its renames are bound by
  (`code_symbols::navigate::RULES_VERSION`) and that of the summaries its scopes and its blocks of the imports alone
  are read from (`file_diffs::summaries_version`), so a diff made with other parsers, other rules or
  other summaries is never read. The store never keeps a
  diff that the time cut short (`BudgetedDiff::out_of_time`: its inner ranges or its lines ran out, also of a file over
  the inner limits); memory keeps it for the run, with the marks of its blocks. What a pair left is a
  value of its own under the same key and version, in memory (16 MiB, `MarksMemory::leftovers`) and in the
  `file_leftovers` store, written before its diff: a scan (`blocks_of`) decodes the diff of a pair at every hit and
  never what the pair left, and a view knows a text with both or compares the pair again, so the pass over a
  subject never reads a blob. The blobs that a diff
  read stay in a memory cache (128 MiB), so the texts that a view asks for next
  (`blob_texts`) cost no process. A text of the working tree is read again by its path, and only when its bytes still
  have the id.
- **Go to Declaration** ([Symbol Navigation](../../openspec/specs/commit/symbol-navigation/spec.md)). A declaration of the
  review comes from the texts in memory and the summaries of the store: no process. A name the review does not declare
  asks the index of accio (`symbol --no-build --format json --limit 20 --project <root> --ref <the commit of the side> -- <name>`,
  a null stdin, waited for as long as it runs: no deadline, since a loaded machine stretches a query of 0.03–3 s past
  any fixed one; a newer search of the window, Escape or Cancel of the view (`cancel_symbol_search`) or the close of
  the window kills it, and the lookup then answers `canceled` (`SearchCanceled`); an index that fails takes nothing from the answer
  of the review, which says why); `--no-build` answers `available: false` at once without a usable index and exits 3
  (0 before accio 0.51.2), which the lookup reads as no index with that reason, never as a failure, never
  building, waiting for or refreshing one; the app rebuilds an index accio says is stale (an older format after its
  update) once per repository and build of accio, `accio index --quiet --layer` at the lowest priority beside the
  queries (`AccioCli::rebuild_index`), and the plan of a window that met it is read again once it ends (`ask_plan`). For the hits outside the review, one `cat-file --batch-check` names the blobs of
  `<commit>:<path>` and one `cat-file --batch` reads them (`object_ids_and_types`, `blob_texts`); the texts stay in
  the memory cache, so the view of the file reads nothing again. For uncommitted changes the hits are files of the
  working tree, read from the disk. `declarations_test.rs` pins the two processes. Find Usages runs no process for the
  review (the texts in memory) and, for the usages outside it, `accio references --no-build --format json --limit 100
  --project <root> --ref <commit> -- <name>` and the same two `cat-file` (`usages_test.rs`). A use the review plan
  left outside (`get_outside_place`, `outside_place.rs`) asks no index: the same two `cat-file` for `<head>:<path>`
  (`outside_place_test.rs`).

Code: `crates/file-diffs/src/service.rs`, `crates/file-diffs/src/worktree.rs`, `crates/file-diffs/src/declarations.rs`,
`crates/file-diffs/src/usages.rs`, `crates/file-diffs/src/accio.rs`, `psi-syntax:crates/diff-marks/src/leftovers.rs`,
`psi-syntax:crates/diff-marks/src/marks_subject.rs`, `psi-syntax:crates/diff-marks/src/index.rs`, `crates/object-cache/src/file_diff.rs`.

#### Review of a target

What a review shows of its target (`sync_core::review_target`, [Review Window](../../openspec/specs/review/review-window/spec.md)),
read-only, under no lock: the page asks `get_review` as the window opens (`prefetch_review` beside its start), and
again when a sync moved a tip it read.

- **Branch** (the chain from the root of its stack): one `for-each-ref` of the virtual branches and of the refs the
  baseline may name, one `log --first-parent ^<baseline> <last tip>`, cut at the tips of the parents.
- **Whole stack**: the same of the stack branch `{prefix}/stack/<root>`, one part.
- **Kept branch** (`{prefix}/unapplied/<name>`, `{prefix}/archived/<date>/<name>`): one `for-each-ref`, where its own
  commits start (`own_commits_start`: the stack notes by one `log --no-walk`, else one `merge-base` with the baseline,
  as its row and a reapply take them), one `log --first-parent ^<start> <tip>`.
- **List of commits**: one `log --no-walk=unsorted` of the ids, in their order.

`ReviewMemo` keeps a review by the target, its tips and the ids of the baseline refs: read again, a review runs its
`for-each-ref` alone, a list of commits nothing. The budgets: `a_review_of_a_branch_a_kept_branch_and_a_list_of_commits`
of `crates/sync-core/src/process_budget_test.rs`.

#### Review fetch

The review of a pull request someone asked the user for ([Review Requests](../../openspec/specs/repository/review-requests/spec.md))
needs its commits. The review window asks the intent `FetchReview { number }` of the session of its repository
(`operations::review_fetch`: the head and the base as the review requests of the session have them, the review refs
of the number held, so a second fetch of it joins); its core `fetch_review_head` gets them without the working tree,
the index or the repository lock: it writes only `refs/branch-deck/review/<n>/head` and `…/base`, which no other
operation reads or writes, so it runs beside a sync or an update. The journal keeps the range it answered without
its commits.

| Step | Command | Note |
|------|---------|------|
| 0. Validate | none | both ids full object ids, both branch names safe for a refspec (no `:`, `*`, `..`, leading `-`): they come from the frontend |
| 1. Local check | `cat-file --batch-check=%(objecttype)` of the head id, the base id, `refs/remotes/origin/<base>` and `HEAD` | both commits local: no network, no ref (a reopened review, a pruned ref whose objects gc kept) |
| 2. Source | `resolve_github_repository_source` (1–3 processes), `config --get-regexp ^remote\..*\.url$` | the configured URLs, so `insteadOf` doesn't hide which repository a remote is |
| 3. Fetch | `fetch --progress --porcelain --verbose …` (below) `<source> +<src>:refs/branch-deck/review/<n>/head` and, while the base id is missing, `+refs/heads/<base>:refs/branch-deck/review/<n>/base` | the new tips from the porcelain lines, no `rev-parse` |
| 4. Head state | `cat-file --batch-check` and `merge-base --is-ancestor <head id> <tip>`, only when the tip is not the head id | `Same`, `SourceAhead`, `Diverged`, or `Missing` (the head id still not local: the review shows the tip) |
| 5. Range | `merge-base <head> <base id>`, then `log -z --format=%H%x00%s%x00%an%x00%at%x00%B --reverse --max-count=1000 <merge base>..<head>` (the full messages for the commit preview, NUL-framed) | exit 1 of `merge-base`: `NoCommonHistory`, "The pull request has no common history with <base>" |

- **Sources.** The source follows from where `resolve_github_repository_source` found the GitHub repository and from
  origin's configured fetch URL:
  - origin is that GitHub repository: origin `refs/pull/<n>/head`;
  - otherwise (`branchdeck.githubRepository` or the Space mirror: origin is Space) a pull request of the same
    repository: origin `refs/heads/<head branch>`, which Space has first. If the head id is still missing (the mirror
    is behind, or the branch was force-pushed), a second fetch asks GitHub; when that fails, the review shows origin's
    tip (`Missing`);
  - a fork, or a push URL on GitHub with another fetch URL: GitHub `refs/pull/<n>/head`, through a configured remote
    whose URL is that repository (its credentials and `insteadOf` apply), else `https://github.com/<o>/<n>.git`.
- **The flags**, on top of the remote policy (Key Decision 8):
  - `--porcelain --verbose`: machine-readable ref lines, also `=` for a ref that is up to date (the tip of an earlier
    review fetch);
  - `--no-tags --no-write-fetch-head --no-recurse-submodules --no-auto-maintenance`, as for Update Project;
  - `--refmap=`: no opportunistic update of `refs/remotes/origin/<branch>` for a fetched `refs/heads/<branch>`; the
    push lease and the outgoing status read those refs, and a review must not move them;
  - `--no-prune`: the user's `fetch.prune` would otherwise prune `refs/remotes/origin/*`;
  - `--no-show-forced-updates`: no ancestry walk per updated ref;
  - `--no-write-commit-graph`: a large repository may set `fetch.writeCommitGraph`, and writing the graph of tens of
    millions of objects after every review fetch costs more than the fetch;
  - `--negotiation-tip=refs/remotes/origin/<base>` (else `HEAD`): the haves are the base branch's history, not every
    ref of a repository with thousands, which keeps the negotiation short and the pack the size of the pull request.
- **The base.** When the base id GitHub reports is not local, the same fetch brings `refs/heads/<base>`: diffing
  against a stale `origin/master` would bring master's newer changes into the range. The range's base is the merge
  base of the head and the base id (milliseconds with the commit-graph), as GitHub's "Files changed".
- **Timeout and cancel.** The fetch runs through `execute_remote_command_with_progress_until`
  (`GitCommand::progress` with a `ProgressStop`): git is killed when stderr is silent for 120 s (SSH has
  no `http.lowSpeedLimit`), or when the operation is stopped (`Registry::cancel`: `cancel_operation` of a newer
  request of the window, or the close of the window that started it, `WindowFetches` of
  `crates/app-api/src/session/windows.rs`), within 20 ms. The error is then a `StoppedCommand` (`canceled`). A grandchild (ssh, a remote helper) that keeps stderr open does not keep the result waiting.
- **Credentials.** A refused authentication when fetching from GitHub (git's C-locale words: `could not read
  Username`, `terminal prompts disabled`, `Permission denied (publickey)`) is `GitHubCredentials`, "GitHub asked for
  credentials: store HTTPS credentials of github.com in git (gh auth setup-git does)". The card can show the request
  with a token git does not have (`GH_TOKEN`, `gh` without its git helper), so the fetch may still need git's
  credential helper for github.com.
- **Pruning.** The review refs are those of the pull requests the review windows show and of those that wait for the
  user (the read ahead's): each time that set changes, at a change of the review windows of its demand
  (`Demand::review_windows`) or at a listing of the review requests, the session prunes the others
  (`SessionHost::prune_review_refs`, on the blocking pool, never waited for by the actor). Its first decision prunes
  whatever it keeps, so the refs of an earlier start go also when nothing waits; a change of the demand that names no
  review window decides none, so the first prune of a start is that of its first listing or its first review window,
  never an empty one before the listing came. The prunes of a session run
  one after another in the order it decided them (`ReviewPrunes` of `runtime.rs`: one task runs them), so an older
  `keep` never runs after a newer one, and a prune that has not started gives its place to a newer one: holding ↓
  through Your Turn runs the prune that runs and the last one, not one per pull request. A window asks for its fetch
  apart from its demand, which is sent once the window's own subscription answered: under load the fetch landed first
  in 11 of 80 runs, and a listing that withdrew the request between the two pruned the refs of the review on screen.
  So a fetch tells the session as it starts, before it writes (`Sessions::review_fetching`), which answers once every
  prune it decided before has ended (a watch of the prunes ended against those decided); a stop of the fetch ends that
  wait (`StoppedCommand::Cancelled`, canceled, as for its git), and so does a wait of 120 s, so a prune that hangs
  keeps no fetch. The prunes keep the pull requests of the fetches (`ReviewRequestsFact::fetched_numbers`, a stack by
  its top with the layers it brought). A fetch goes when the window that showed its pull request closes or moves on,
  also while it runs, with the layers of its stack but those another stack that is kept has: its refs are of no window
  once it ended. The head it brought is apart from that (`ReviewRequestsFact::heads`, the layers of a stack in
  `stacks`): a change of another window that dropped the pull request while the fetch ran (a stack window that showed
  it closing, a window moving back while its demand lags behind its fetch) still leaves the head the readiness is asked
  at. A fetch that ends without a head (an error, a stop, its operation dropped: the drop of `CountedFetch` sends
  `Sessions::review_fetch_ended`) goes when no window shows its pull request and no other fetch of it runs. The end of a
  fetch prunes only when the set the prunes keep changed. So the refs of a pull request outlive its window in two
  cases. A fetch that wrote after the prune of its window's move or close (it ran meanwhile) leaves refs no prune keeps
  any more, and its end prunes nothing, as the set is unchanged: they go with the next prune, which comes at a change of
  the review windows, at a listing that changes the waiting requests, at a `ReviewFetchEnded` that drops a kept fetch,
  or at the first prune of the next start. And a fetch that brought its head while no demand had named its pull request
  since it started (its window moved on or closed before its demand came, or before the fetch told the session, and the
  fetch ended before the cancel that the move or the close sends stopped it) stays kept: its refs stay until a window
  shows that pull request and stops showing it, or until the session closes, and the first prune of the next start
  deletes them. `prune_review_refs(keep)` is one `for-each-ref --format=%(refname) %(objectname)
  refs/branch-deck/review/` and one `update-ref --stdin` deleting every review ref of a number not in `keep` with
  its old value (the `sweep_stale_temp_refs` pattern). A ref that moved meanwhile (a review fetch of another window)
  fails the transaction, which is only logged: the next change of the windows deletes it. It is best effort across app instances;
  the diffs are read by object id, and gc keeps unreachable objects for about two weeks.
- **A stack** (Review Stack, the intent `FetchReviewStack { top, bottom }`): its layers are the chain from the top down
  to the bottom as the pull requests the listings named link them now (`ReviewRequestsFact::stack`, the rule
  `domain_policy::review_request_chains::stack_layers`), each one's head and base as the requests name them. Its core
  `fetch_review_stack` is the steps above once, for the head of the top with the base of the bottom, into the refs of
  the top: every lower head is under the top's, so the one fetch brings every layer (nothing when both are local). The
  `log` of the range is then cut into the layers at their heads, no process per layer: a layer's range is from the head
  of the layer below (of the bottom, the merge base) to its own. A layer whose head is not on that range, or whose
  layer below ends after it (its author amended a lower layer and did not rebase this one: restacked), is the steps
  above for its own head and base, into `refs/branch-deck/review/<top>/layers/<n>/{head,base}`: pruning reads the
  number of a ref from its first segment, so the window of the stack, which demands its top, keeps them. The stack
  holds the review refs of its top (`Resource::Ref`), as a fetch of the top alone, which waits for it.
- **The read ahead of the waiting requests** (`app_api::reads::review_prefetch::read_ahead_requests`,
  [Read ahead of the waiting requests](change-review.md#read-ahead-of-the-waiting-requests)): every request a listing
  names without its last reading, in one read, a phase a process, no operation of the registry and no hold.
  `local_review_pairs`: the validation of every id, one `cat-file --batch-check` of every head and base, and one
  `rev-parse <head>...<base> …` of every pair whose commits are local, whose lines are the base, the head and the merge
  bases (`^<id>`) of each in turn (the first is the one `merge-base` names; none: no common history, not read).
  `fetch_review_pairs` of the missing ones: one `cat-file --batch-check` of their heads, bases, the tracking refs of the
  bases and `HEAD` (the negotiation tips, each present tracking ref one `--negotiation-tip`), the source as above, then
  one fetch with every refspec, the flags above: from a GitHub origin `+refs/pull/<n>/head:refs/branch-deck/review/<n>/ahead/head`
  of each, and each missing base branch once into the `ahead/base` of its first request (not the base of a layer of a
  stack, the head of the layer below, which the fetch brings); from a mirror its branches first, then one fetch from
  GitHub of a fork's and of a branch the mirror has behind (a failure of GitHub then leaves only those missing); then
  `local_review_pairs` again, a moved base its fetched tip. The `ahead/` refs are apart from those of a window, so a
  window's fetch never waits for the lock of the read ahead's; one read of a repository runs at a time and is never
  killed, so two never fetch into the same refs. Then the diffs of every pair in one read
  (`review_plan::reading::ahead_readings`). Process budget: `the_read_ahead_of_n_waiting_requests_is_one_fetch_and_one_diff_tree`
  of `crates/bd-cli/src/process_budget_test.rs`.
- **Never** the repository lock: the fetch moves no branch, and a fetch never runs under the lock (Update Project
  fetches before it takes it).

Code: `crates/operations/src/review_fetch.rs`, `crates/sync-core/src/review_fetch.rs`,
`crates/sync-core/src/remote_command.rs`, `crates/git-ops/src/remote_command.rs`, `crates/git-executor/src/git_command_executor.rs`,
`crates/repository-model/src/runtime.rs` (the prune), `crates/app-api/src/session/operations.rs` (the close of a window),
`crates/app-api/src/reads/review_prefetch.rs` (the read ahead).

#### Review plan

The plan of a review ([Review Plan](../../openspec/specs/branch/review-plan/spec.md), experimental) is one core,
`crates/review-plan`, for `brd` and the app. Its start is Mark Reviewed (`mark_reviewed_core`, `brd mark-reviewed
<branch>`): the base and the tip a local branch has now become its reviewed pair, which the interdiff of its next
review compares the branch with.

| Step | Command | Note |
|------|---------|------|
| 1. Listing | `for-each-ref --format=%(refname)%00%(objectname) refs/branch-deck/reviewed/ refs/heads/` | the pairs and every local branch; the branch is `{prefix}/virtual/<name>`, else `<name>`, or exactly `refs/heads/<name>`; a base (`MarkReviewedParams::base`, `brd --base`) that names a branch so is its tip |
| 2. Baseline | `detect_baseline_branch` (`remote`, the `@{u}` probe, a `for-each-ref` of the candidates) | only when the caller passes neither a base nor a baseline (`MarkReviewedParams::baseline_branch`); `brd` passes no baseline |
| 3. Base | `rev-parse --verify --quiet --end-of-options <base>^{commit}` (`resolve_commit`), then `merge-base --end-of-options <tip> <base or baseline>` | the `rev-parse` only for a base that names no branch; its non-zero exit is `UnknownReviewBase`. The merge base is the base itself when it is an ancestor of the tip (a stack parent: only the branch's own commits); exit 1 is `NoCommonHistory`. Both fail before step 4, so nothing is written, and neither reads git's message (`brd`: `invalid_arguments` for a `--base`, `no_baseline` for a baseline) |
| 4. Write | `update-ref -m "branch-deck: mark-reviewed" --stdin` | `create`, or `update` with the old value, of `…/<key>/base` and `…/<key>/tip`; `verify` of a ref the mark keeps; `delete` with the old value of each pair whose branch is gone |

- **The refs.** `refs/branch-deck/reviewed/<key>/{base,tip}`, the key the SHA-256 of the branch's full name
  (`jane/virtual/auth`), as for the conflict refs: the pairs of `a` and `a/b` never clash. They keep the reviewed
  commits from `git gc`, so the interdiff still reads them after the branch was rewritten.
- **The witness.** No repository lock: the mark moves no branch, and the compare-and-swap of its one transaction
  on the values of step 1 is the witness, as for a write of the stores alone. A ref the mark keeps gets a `verify`, so
  a mark over a listing another mark outdated fails also when it would move nothing. A failed write is an error;
  marking again reads anew.
- **Pruning.** The same transaction deletes the pairs whose key is no local branch's: no process of its own, and the
  namespace stays the size of the branches that were marked.

The plan (`review_plan_core`, `brd review-plan <branch | base..head> [--since-reviewed]`) writes no ref; only a carry
(step 5 below) writes a tree and a commit object. For a branch it
resolves the branch and its base as a mark does (`branch_on_base`, steps 1–3 above, the listing also giving the pair),
then, when the branch has a pair, its interdiff (`interdiff::interdiff`) with our own pairing, not `git range-diff`,
whose text is translated:

| Step | Command | Note |
|------|---------|------|
| 1. Commits | `rev-list --no-commit-header --format=… --reverse --no-merges --end-of-options <tip> ^<base> --`, once for the reviewed pair, once for the branch now | `walk_commits_with_messages`: each commit with its `CommitKey` (author email, author time, subject without the `(prefix)`) and its raw message (`%B`), which the steps of the story tell |
| 2. Pairing | none | one to one, oldest first: the same commit on both sides is `unchanged`; then the same `CommitKey` (a rebase, a sync's copy, an amend keep it) |
| 3. Changed lines | `diff-tree --stdin -p -U0 --no-renames` piped into `patch-id --verbatim` (`change_ids`) | only for the commits that are not the same on both sides, none without them: a pair by identity is `unchanged` when both change the same lines, else `rewritten`; the commits left pair by the same changed lines (a reword); the rest are `added` and `dropped`. A pair of the same lines whose messages differ is `reworded` |
| — Messages | none | the messages of step 1 compared (`interdiff::message_change`): the subject without its `(prefix)` and the blocks of the bodies by the grammar of a body (`commit_body`), an LCS of whole blocks (`line_diff::lcs::diff::build_changes`), so a hard wrap and the trailers change nothing; the `message_change` of a `reworded` commit and of a `rewritten` one whose message changed too: the subject before, the hunks of blocks added at their place and removed before it |
| 4. Interdiff | `diff-tree --stdin -p -U0 --full-index` (`interdiffs`) | only for the `rewritten` pairs, none without them: the lines each version changes and the other does not, per path |
| 5. Carry | `merge-tree --write-tree --stdin -z` with `<reviewed base> -- <base> <reviewed tip>`, then `fast-import` (`git_ops::carried_review`, through `CommitChain`) | only without a plain scope (below), and none when the base did not move: the reviewed tip is then the carry. The merged tree in a commit on no ref whose parent is the base, in the name and at the author time of the reviewed tip, so the same carry writes the same commit; a conflict carries nothing |

- **The scope.** When every commit is `unchanged` up to the first `added` one, every one after it is `added` and none
  is `dropped`, the commits since the review are a plain range: `<the commit below the first added>..<tip>` (the base
  when the first commit is added); `<tip>..<tip>`, empty, when nothing changed. After a rewrite, a drop or a commit
  added below a reviewed one, the scope is `<carried>..<tip>` (`carried: true`): the diff from the reviewed change
  carried onto the base (step 5) to the tip, what changed since the review whatever the branch went through. No scope
  when the carry conflicts.
- **A baseline move** copies every commit with the same identity and the same changed lines: all `unchanged`, the
  scope empty. A copy whose conflict was resolved differently is `rewritten`.
- **A reworded commit** changes the lines the reviewer read: the scope treats it as `unchanged` (a reword below the
  commits added on top keeps their plain range), and the plan reads no diff of it. Its story, when the plan tells it
  (All Changes), marks what its body added and shows what it removed where it stood (`StoryCommit::change`,
  `StoryPart::removals`), a part that shows a change unfolded; the overview words the change from the interdiff.
- **A commit shown alone** with its reviewed commit (`ReviewSubject::Commit::reviewed`, the window's pair of the
  commit): one `rev-list --no-walk --ignore-missing` of both messages more, whose change its story marks; a reviewed
  commit git no longer has marks nothing.
- **`--since-reviewed`** keeps the `added`, the `rewritten` and the `reworded` commits. A branch never marked, and a range, have no
  interdiff; a range resolves its two revs by `rev-parse --verify` (`UnknownRevision`), and `--since-reviewed` of a
  range is `SinceReviewedOfRange`, both `invalid_arguments` in `brd`.

Then the API surface, its usages, the order, the links, the dependency changes and the facts of the files, from the
reviewed commits: those of
`base..head`, the commits of the interdiff when there is one (no process of their own), else one `rev-list`; with
`--since-reviewed` and a carried scope the one diff of `<carried>..<tip>` (`read_pair_diff`: one `diff-tree -r -z --raw
--numstat -M` in place of the `log` of step 6), so a rewritten commit counts against its reviewed version and an unchanged commit
between two new ones adds nothing; with a plain scope the `added` commits; only when the carry conflicted the `added`
and the `rewritten` ones, each against its own parent:

| Step | Command | Note |
|------|---------|------|
| 6. Changes | `log --no-walk=unsorted --stdin --raw --numstat -z -M` (`read_commit_diffs_cached`), and one `cat-file --batch` of the blobs for their blocks | the object cache first: a commit it knows runs nothing; git's counts are the Shape's (`modules::line_counts`), the blocks the engine's |
| 6a. Reading | the file list of the pair the window shows (`base..head`, a commit, the scope of Since Your Review) from one `diff-tree` (`RangeFilesCache`; none for a commit the `commit_files` store has), one `cat-file --batch` of the blobs no cache has (`FileDiffs::collect`); its renames and the declarations it moved whole asked of the index last, after step 18 (`answer_index`: none when memory has the final answers) | the full marks of the diffs, the same `DiffReading` the badge of each file counts (`review_plan::reading`); read before the summaries, whose texts then come from the memory of the diffs |
| 6b. Modules | one `accio modules --no-build --format json --ref <side> --paths-from -` per side of every changed file, the paths on its standard input, no git: the head and the base (of Since Your Review the start of its scope, the reviewed tip when its carry conflicts), at once with steps 6a, 7 and 15; the plan of git is sent before they answer, with no module, then again with them; none without accio or of an accio whose `answers.modules` is not 1 | the module of each file is its root at the head, or the deeper root of the base (a module the commits delete); a root of the head alone is `added`, of the base alone `deleted`; the name its build files give (`modules::DeclaredRoots`); a root whose changed files are all generated (step 14) is no module, its files of none; without both answers every file is of the root of the repository, and no `index_note` |
| 7. Summaries | `cat-file --batch` of the trees above the source files at the head reviewed, then one of the blobs no cache has, the `Cargo.toml` and `tsconfig*.json` files and the blobs of the hunk text and of the build files that the memory of `FileDiffs` lacks (`read_symbol_input_with`) | parsed in parallel, written back to the cache by blob id; the second batch runs only when it has a blob to read; a `tsconfig*.json` that extends a configuration other than a `tsconfig*.json` of a directory above the files reads it in one batch more a level (`js_syntax::tsconfig`) |
| 8. API | none | `changed_declarations` (trial-check) gives per commit and file the forms of the declarations of the names on the changed lines, with their containers, namespace and override mark; `api.rs` compares, per key, the forms before the first commit that touches it in a file with those after the last one: public ones added, removed, or changed in the parts a use sees (`changed_form`, the constructors), no override; each gets its place (`ApiChange::at`): the line of its name in the last commit that touched it, of a removal at the parent of the first, with the parameter lists of its forms before and after (`DeclarationForm::signatures`) |
| 9. Usages | one `accio references --no-build --format json --limit 100 --ref <head> --at <place>…` of every removal and change, no git: the lines they split by are those of the pair (step 15); asked once the pair is read, at once with step 6b, since it needs no module | through `Lenient`: a failed query leaves the entries without usages and `index_note` says why; no accio, or no usable index (`available: false` and exit 3 of `--no-build`, its reason the note), is a note too, never an index build by the plan (the app rebuilds a stale one beside it, and the window reads the plan again after); a cancel of the caller cancels the plan. A usage is a hit in code that a type or an import ties to the declaration: no declaration, `import` or `doc` hit (`NOT_USES`), a hit only the name ties (`resolved: name`) counted apart as `by_name`, and of a type whose constructors are its only change only a `call` (a Kotlin `class Sub : Type(…)` too) and a `supertype` hit (a Java `extends Type`). A usage on a line the commits changed at the head, a call by any line up to its `end_line`, is `inside` (`pair.rs`: the hunks of a file one commit changes, the blocks of its first blob against its last for one that several change, every line of an added file); left outside, a call of a change of the parameters or constructors alone that `fits` the new form and whose every argument binds a parameter of the same name and type as before is `still_bound`, any other `outside`, the first 5 of those kept by path and line; the card ranks by `outside` (`fan_in.rs`) |
| 10. Order | none | the summaries of step 7 of each kept file as the last reviewed commit leaves it, the declarations of each against the uses of the others with the evidence of the symbol dependencies (`file_links`, trial-check); Tarjan's components placed in topological order, the first in the tree first, a cycle in tree order, then each test right after its subject (`order.rs`); the links it read are the links after the commits |
| 11. Links | none | `file_links` again on the summaries of step 7 of each file before the first commit that changes it, at its path then; per pair of files `added`, `removed` or `kept`, across modules when the modules of step 6b differ (`links.rs`) |
| 12. Generated files, hunk text | one `check-attr --source=<head> --stdin -z` of the changed paths that no name marks generated (`git_ops::generated::attribute_generated_paths`, the rule of `generated-files`) | a file generated by its name (a lock file, a minified file, a source map) or its attributes reads no text; of the others, the old and new blobs of the modified and renamed files (`hunk_blobs`) and the new blob of every other file still there and the blob a deletion removed (`header_blobs`), for the header a tool wrote: from the memory of `FileDiffs` when step 6 read them in this process, else from the second batch of step 7, which then runs for them alone in a repository with no manifest, with the same text either way (up to the 8 MiB of `MAX_BLOB_BYTES`, an invalid UTF-8 sequence replaced), so the plan does not depend on what the object cache holds; the text makes the generated files by their header (`generated_of`), the mechanical kinds and the repeated edits, none of a generated file |
| 13. Dependencies, UI texts | none | the `*.iml`, plugin descriptors, `Cargo.toml` and `package.json` before the first commit that changes each and after the last (`manifest_blobs`), from the memory of `FileDiffs` or the second batch of step 7, as the hunk text; their entries parsed (`quick-xml`, `toml`, `serde_json`), paired by kind, name and table: `added`, `removed`, `changed` for a new version or scope, `newModule` for a build file added or deleted; whether only the entries changed (`dependencies.rs`); the entries of a generated build file (step 14) left out, the output of its generator; the message bundles (a `*.properties` file in a `messages` directory or named `*Bundle` or `*Messages`) the same way, before and after (`bundle_blobs`): the keys they add, remove or change, read as Java reads them, are the texts of the UI (`texts.rs`) |
| 14. Files | none | per changed file its link counts, its mechanical kind (generated with why, by name, a build file that changed only in its entries, or the text of every hunk), its repeated edit (a hunk key of 3 or more files), the summed `outside` usages of its removed or changed API (`breaks`), and `untested` when a source file changed with no test that names its stem (`files.rs`) |
| 15. Pair and units | one `cat-file --batch` of the first and last blobs of the files that several commits change, for those the memory of the diffs and the `file_diff` store lack (`FileDiffs::blocks_of`); none when no file is changed twice | the blocks of each changed file from before the commits to after them, under `Default` (`pair.rs`: the hunks of a file one commit changes); cut into the units (`units.rs`, [Review Units](../../openspec/specs/branch/review-units/spec.md)) by the summaries of step 7 (`spanned_declarations`), the hunk text of step 12 and the kinds and groups of step 14: every block in one unit, in the order of step 10; a body changed in renamed names alone that the index has not proven is told so (`ReviewUnit::renamed`, `renamed_uses.rs`), from the marks of the reading, again with its answer; a declaration renamed so is one unit with its old name (`ReviewUnit::renamed_from`, `DeclaredRenames`), the story told again where the answer of the index changed the pairs; a declaration moved whole to another file, the same content of its tokens and one place on each side (the places of one code paired by what they are members of, then the same code but the modifiers of its reach, `visibility`), says where it went and came from (`ReviewUnit::moved_to`, `moved_from`, `moved_across.rs`), from the tokens its fingerprints read (the `impl` blocks of Rust too, which no summary declares) and, of a file added or deleted, only where one of its declarations that stand in modules alone has the name of such a unit |
| 16. Concerns | none | the units of step 15 joined into the tasks of the range (`concerns.rs`, [Review Concerns](../../openspec/specs/branch/review-concerns/spec.md)) by the links of step 11, the hunk text of step 12 and the generated files of step 14: a changed declaration and the changes that name it, the files of a group, a rare identifier the changed lines of several files share, the rest to the concern of its file or subject |
| 17. Steps and brief | none | the lines of each changed file carried through the hunks of every commit of step 1 (`steps.rs`, [Review Tour](../../openspec/specs/branch/review-tour/spec.md)): each unit of step 15 in the step of the commit of most of its lines, the rounds glued, the declarations of its code at the head; the story of each commit of step 1 with a body once (`story.rs`), its code names resolved to the units of step 15 and the changed files, and the new API of step 8 and the new links between modules of step 11 of each step; the brief from the messages of step 1 and the texts of the changed files of prose, each block below the front matter widened to whole paragraphs, a row of a table one paragraph under its header, a changed paragraph read by word, and no front matter, metadata or table of a doc quoted (`brief.rs`, `prose.rs`) |
| 18. Tests | `accio tests --no-build --format json --limit 1000 --resolved --tests <file>… --ref <head> --at <place>…` of the code of every step with the test files of the range given, no git, once step 6b answered (the steps are of the modules), at once with steps 9, 19 and 19a and applied last (the plan is sent with the answers of steps 9, 19 and 19a while it runs); none when the range has no test | the given tests among the callers of each declaration at any depth by calls a type or an import ties (`TestsAsk::ask`), each with its `class`; a test of the range by its unit (the test of step 15 whose lines hold the line accio gives), one of a given file the change did not touch none; a declaration none reaches is unreached only when the answer is `complete`; without an answer the steps know no test, and `index_note` says why |
| 19. Registrations | one `accio parse --descriptor --resolve --no-build --ref <side> --files-from -` per side of the changed files that can be plugin descriptors by their path, the paths on its standard input, no git, once step 6b answered, at once with steps 9 and 18: the base (of Since Your Review the start of its scope) of those the commits do not add, the head of those they do not delete; none of Since Your Review whose carry conflicts | accio's port of the platform's reader, no parser here: each side's services, extension points, listeners, extensions, registry keys, actions and content modules, paired by what identifies each to the platform, `added`, `removed`, or `changed` with the fields that differ (`registrations.rs`), each class it names resolved in accio's index at that side; without an index the classes are unknown and `index_note` says why, without accio there are none |
| 19a. Entry points | one `accio surface --no-build --project <repo> --ref <head> --budget 15 --format json --module <dir>…` for every module the commits add, no git, once step 6b answered, at once with steps 9, 18 and 19 | what enters each new module (`entries.rs`): a class its descriptor registers, then the declarations the code of other modules uses, a use by the name alone or from test code none; the group of the module then reads from their files (`groups::order_by_entries`); without an answer none, and no `index_note` |
| 19b. Moves | where a pair of step 15 moved with its code the same (`PairUnits::moved`), the `accio moves` of step 6a between the two trees of the pair (`FileDiffs::moves`, kept by them in memory, which step 6a then finds), asked with step 9, at once with step 6b: it needs no module | the declarations the commits put in another order whose order is free (`units::FreeOrder`): the units, the concerns, the brief and the steps told again, the pair that moved folded into `moved` where such a declaration holds its name on both sides and its blocks add no other code; the plan of git alone has the pair `behaviour`, and so does a plan without an answer |

`brd` passes `AccioCli::discover()` with no cancel, and prints the plan with `"schema": 44` (`REVIEW_PLAN_SCHEMA_VERSION`),
the other outputs of `brd` with 2. The app reads the plan with `get_review_plan`, a `window` read
(`crates/app-api/src/reads/review_plan.rs`): the index is that of its host (`SymbolIndexes`: accio in the app, the
fixture `.git/branch-deck-accio.json` in the e2e server), canceled once the window asks a newer plan or closes
(`Windows::begin_plan`, a slot for the plan of a scope and one for the plan of a commit of the column, `ReviewSubject::Commit` against its first parent, so neither cancels the other and a Go to Declaration of the window cancels neither); a plan
superseded after its last query answers `canceled` too, its plan kept for the next ask. Its channel carries the plan
as it stands, each with what it still waits for (`review_plan_of`'s `stage`, `PlanWait`): without the usages, the
tests and the registrations before the index answered (`index`: first without the modules of step 6b, which it does
not wait for, then with them while another query is left), with every answer but the tests of the steps once
the others answered while that query, the slow one, still runs (`tests`: it runs on a thread of its own for the whole
reading and is applied last), then the plan whole, or `disabled`
after one `git config` read (`ConfigSnapshot`) when the repository turns the plan off; a plan whose every query
answered, none cut short (`ReviewPlan::is_final`: an answer of `accio surface` its budget of time cut is of the load,
JetBrains/accio#712), is kept by its subject resolved (`ReviewPlans`, a weighed `moka` cache), so a window that asks it again runs
only the resolve of its subject (`for-each-ref`, `merge-base` or `rev-parse`) and asks no index; a plan sent while a
query runs is never kept. A plan is read once whoever asks it: a window that asks the plan another window reads now
waits for that reading (`ReviewPlans`' flights, a `sync_utils::single_flight`) and gets each stage its leader
published beside the flight (`Stage`), the latest at once, then the plan; a window that joins the read ahead makes it
yield, its queries killed, and reads the plan itself at the priority of the app. After a sync commits the table of a
repository the app reads ahead, below the app, the plans of the branches its review windows asked that the sync moved
(`crates/app-api/src/reads/review_prefetch.rs`, [Change Review](change-review.md#prefetch-after-a-rewrite)): the same
resolve and plan, no other git. Mark Reviewed of the window is `mark_branch_reviewed`, a
command of the app (`app(ReviewedRefs)`: the refs have their one writer, no session reads them,
`crates/app-api/src/app/mark_reviewed.rs`), with the same `mark_reviewed_core` and its CAS; both name the branch with
the prefix the app resolves for the repository (`PrefixInputs`), and the page passes the head of the stack parent as
the base of a stacked branch. The review windows offer neither when `branchdeck.reviewExperimental` is off (it is on
when unset), which the sync carries into the view (`TableHeader.review_experimental`, "Repository settings").

Code: `crates/review-plan/src/mark_reviewed.rs`, `crates/review-plan/src/interdiff.rs`, `crates/review-plan/src/api.rs`,
`crates/review-plan/src/fan_in.rs`, `crates/review-plan/src/files.rs`, `crates/review-plan/src/links.rs`,
`crates/review-plan/src/dependencies.rs`, `crates/review-plan/src/order.rs`,
`crates/git-ops/src/reviewed_refs.rs`, `crates/bd-rewrite/src/mark_reviewed_command.rs`,
`crates/bd-rewrite/src/review_plan_command.rs`, `crates/app-api/src/reads/review_plan.rs`,
`crates/app-api/src/app/mark_reviewed.rs`.

#### Trial sync (check)

`brd check` answers "would these branches build?" for a plan without touching anything a sync updates:

1. The plan is applied in memory and validated as a regroup dry run, and the branches are placed as a stacked sync
   places them (`place_branches`).
2. Each branch is built with the sync's `build_branch`, a child on its parent's new head, in parallel as a sync builds
   them (`run_builds`, up to `max_parallel_git_processes` threads): a root at once on the base, a child as soon as its
   parent has its head, a branch on a failed parent blocked without a build; the outcomes are those of a check one by
   one, in stack order. The base's date is read once before the builds, as in a sync. On the monorepo pin a cold check
   ran its 18 chains one after another (about 2.7 s of git at a low load) and now overlaps them, the same 49 processes
   and output (a cold `brd check` 7.0 → 5.4 s at the best of four runs, on a loaded machine; the rest is the symbols
   of the commits, in process). It writes
   commit objects (the chain's `merge-tree` and `fast-import`) and nothing else: no ref transaction, no notes, no remote status, no
   repository lock. The commits of the existing copies a build may reuse are read as a sync reads them, by one `log`
   for all branches (`ExistingCommits`), not one per branch, and once per session, not once per check.
3. The tree cache carries a memo backed by the object cache: a merge of known trees returns the remembered tree, while
   `gc` has not pruned it (see "Object cache"), or conflict, and a conflict is reported light (its files), without the
   conflict analysis.

A `CheckSession` reads the config once (`ConfigSnapshot`: the symbol and resolve modes; `brd check`
and `brd suggest` pass the one their context read, `open_on`), then the snapshot: the guards, HEAD, the stores of the grouping, the baseline with its commit and the branch tips from one
listing (`read_listed_baseline`), and one `log` from that commit to HEAD (`Snapshot::read_with`); a regroup reads the
baseline by `detect_baseline_branch` (`Snapshot::read`), which in `history-rewrite` cannot take the listing of
`sync-core`. `check_plan` is one session with one check. `brd suggest` checks up to 6 plans with one session, one per
repair round, and the conflict fix up to 24, so the checks of a session share what a plan doesn't change: the states
of the declared parents without commits (`empty_parent_states`: the detection notes, the baseline and the detection
of a parent whose virtual branch lost its commits) are read once for each set of such parents, since a plan changes
which parents have commits but never the tips; the tree and committer date of the commit the branches start on, the
commits of the existing copies (`ExistingCommits`) and the baseline commit (the detection and the dangling-reference
checks compare with it) once, also for the sessions of `with_rewrite`. A session after a sync (`CheckSession::of_sync`,
the checks of `brd safe-push`) reads only the commits with the mapping notes the sync wrote, from the baseline commit
to HEAD the sync froze, and the branch tips; the commit the branches start on and the baseline commit come from the
report (`SyncReport::base`, `baseline_commit`). Each check still runs the git processes of
building each branch the merge memo misses: a second check of the same plan runs none
(`the_second_check_of_a_session`).

`stack_independence` asks whether a stacked branch builds without its parent: the plan `unstack: [branch]`, and only
that branch is built, as a root on the baseline. Its first conflict names the commit and the files. Only then the
changes of every commit ahead of the baseline are read (the object cache, one `log --raw` and one `cat-file` for the misses) for the line
dependencies (`dependencies.rs`), lock files included: they name the commits of the ancestors the branch needs. The
changes and the line dependencies with the fixup units (`CheckSession::line_graph`) are read once per session, and the
conflict fix, the symbol edges and `brd check` share them.
The app (`get_stack_independence`) and `brd safe-push --dry-run` (`alone`, in the session of its dangling references)
ask it; the sync and a start of `brd safe-push` never do. It takes no lock.

`brd check --build` runs a command in the tree of each branch that builds, extracted by `git archive` into a temporary
directory outside every working tree (`git_ops::tree_archive::write_tree_archive`, streamed into the file). With
`--build-paths` only the paths a tree has are extracted (`git archive` fails on a pathspec that matches nothing), and
`--literal-pathspecs` makes `git archive` take each as the same name, never a pattern. One `cat-file --batch-check -Z`
of every `<head>:<path>` (without `--build-paths`, `<head>^{tree}`) asks for all branches which paths the tree has and
their object ids (`git_ops::cat_file_batch::object_ids_and_types`), the key of the passed builds in the object cache
(`build_result`, see "Object cache"): a build that passed runs no `archive` and no command again.
brd itself runs no git process: every one goes through a git-ops or sync-core function.

Code: `crates/trial-check/src/check.rs`, `crates/sync-core/src/cache_memo.rs`, `crates/git-ops/src/cherry_pick.rs`,
`crates/git-ops/src/tree_id_cache.rs`, `crates/git-ops/src/tree_archive.rs`, `crates/bd-rewrite/src/check_command.rs`.

#### Dangling references (check)

A branch that removes a declaration its own tree still uses merges cleanly and fails only when it is compiled: the
commit that changed the use is in another branch (the Safe Push of 2026-10-16 that motivated it). After the builds of
a check, `find_dangling_references` looks for such uses without a compiler:
1. The changed lines of every commit ahead of the baseline, in the files of the known languages, come from the object
   cache (`commit_lines`), read once per `CheckSession`. For the misses, one `log --no-walk --stdin -z --raw
   --no-renames` gives the files, and `FileDiffs::changed_lines_of` gives the lines of their blocks (one `cat-file
   --batch` of the blobs): the same blocks as the diff views, the dependency edges and `brd commits --patch`, so the
   user's diff config changes no line. Without renames, a moved file removes its lines from the old path and adds them
   at the new one. The paths are those of the raw entries, NUL-separated and verbatim. A side without text (a symlink)
   is empty. The `commit_lines` store is at version 5: the entries of version 1 lack such files, those of version 2
   were read with the user's hunk options, those of version 3 hold git's hunks, those of version 4 blocks that paired
   the empty last line of a text with a blank line of the other.
2. A removed line of a branch's commit is a declaration when it declares a name other files can use (a top-level type
   or function, a static member), by per-language patterns. A member is searched as `<file stem>.<name>`, a top-level
   name as a whole word, a private one only in its file; a top-level JVM declaration moved to another package as
   `<old package>.<name>`. A name still declared in its file in the branch's tree (an overload, a change in place) is
   not searched, nor a member moved with its class (a file of the same stem), nor a private declaration the branch
   declares elsewhere (its file imports it from there). Only a private declaration or a member is searched unqualified
   in its own file. On the 200 commits and 35 branches of the IntelliJ checkout these rules took the check from nine
   false references to none, in 8 s, the trial builds included. A Rust name after a single `.` is a field or a method
   (`.collect()`), never an item; `..` is a range. With `branchdeck.symbols on`, whose module roots know the crate of
   every path of the commits (`ModuleRoots::read_crate_of`, the names of `SymbolInput::crates`), a `pub(crate)`,
   `pub(super)` or `pub(in …)` item is searched in its own crate only (`pub(self)` as a private one), and a file of
   another crate uses a `pub` one only through its crate: a path that starts with the crate's name or with a name a
   `use` of the crate binds, or a bare name where such a `use` names it or a glob. Without the symbols, or for a path
   of no known crate (Bazel without a `Cargo.toml`), every file of the language is searched.
3. A use the branch's tree has and HEAD's tree lacks can only be in a path where the two differ: one `diff-tree
   --stdin -r -z --raw` with a line `<virtual head> <HEAD>` per built branch (and `<baseline tip> <base>` for the uses
   the baseline got after the base) lists them, one `cat-file --batch -Z` reads their blobs, the branches' versions
   of the removing files and the removing files before the commit (`<removed_by>^:<file>`, for the line of the
   declaration, `declared_in`), and the search runs in Rust. Paths where the trees differ are the other branches' changes,
   a few hundred even in a monorepo.
4. The syntax trees subtract (`code_symbols`, Kotlin, Java, C#, Rust, TypeScript and JavaScript): a candidate line counts
   only where the tree of its blob has a reference to the name, so a word of a comment or a string, a local of the same
   name, a key and the name of an `override` member (it declares one) are none, nor, for a Kotlin top-level function
   that is no extension, a call on an expression (`client.name()`, an empty qualifier); a name an import still binds in the
   removing file (a Rust `pub use`, a Kotlin alias) is not removed. The lines found the candidates and the trees only
   take some away, so a use the regular expression finds (a Kotlin extension call) stays. Both sides of a path go by the
   same method: a side the parser can't read well keeps the lines on both. The summaries of these blobs, new in every
   trial, stay in the session (`SyntaxMemo`), never in the object cache; `branchdeck.symbols off` leaves the lines
   alone.
5. A path dangles when the branch's tree has more lines that use the name than HEAD's, so a reformatted use is no
   reference. `fixed_by` is the oldest commit outside the branch and its ancestors whose patch of the path removes more
   such lines than it adds; `mutual` when its added lines name a declaration the branch adds. Without `fixed_by`, and
   for the baseline, the reference is only possible: a warning.

6. With `branchdeck.symbols on` and a commit that changes a source file of a grammar, the same `diff-tree` and
   `cat-file` also serve the checks by the declarations (`declaration_checks.rs`, decision 15 of
   [Symbol Dependencies](symbol-dependencies.md)): an instance or static member a branch's commit removes, a function,
   Kotlin or Java function, property or constant whose header, parameters or reach it changes, a type whose
   constructors it changes or a key of which it removes an overload, and a JVM type or Kotlin top-level function it
   adds while the tree has the key in another file of its package and module. The declarations come from the
   summaries of the commits' files (`CheckSession::symbol_input`, read once per session, with those of the blobs its
   rewrite wrote for a session of `with_rewrite`, or handed over by `brd suggest`), only those on the changed lines. A use counts where it resolves
   to the declaration as an edge would and, for a change, fits the old form but no form in the branch's tree; a change
   the summary can't judge the use by (a return type, a suspend call in the lambda of an unknown function) makes the
   reference only possible, a warning. `fixed_by` is the commit outside the tree whose change of the path removes such
   uses (or the other declaration). A blob is read
   only where its summary names a search or is unknown (a merge of a trial), and the summary of a blob a commit has
   comes from the session, so only those of new blobs are parsed. The `kind` of the reference says which:
   `removed_declaration`, `changed_declaration`, `duplicate_declaration`.

`brd check` reports a proven one as `dangling_reference` (`--allow-dangling` keeps it and exits 0), `brd suggest` turns it into a repair edge (the removing commit
needs `fixed_by`) unless it is mutual, and `brd safe-push` refuses it (`--allow-dangling`). The sync doesn't run it.

The fix of a mutual one moves the change of the use into the branch: `fixed_by` itself when it changes only that file,
else its change of the file into the removing commit (`brd move-hunk`). `brd check` and the refusal of `brd safe-push`
offer it only when a trial build proves it (`DanglingFixProver` in `crates/trial-check/src/dangling_fix.rs`): the plan
with the commit moved, or the history after a trial move of the hunk (see "Move a hunk"), builds the branch without a
proven dangling reference and breaks no branch that built. A hunk move costs the rewrite of the commits above the older of the
two plus a check of every branch, so at most two are tried per check; `brd suggest` only names the move.

Code: `crates/trial-check/src/dangling_references.rs`, `crates/trial-check/src/declaration_checks.rs`,
`crates/trial-check/src/dangling_fix.rs`, `crates/git-ops/src/object_texts.rs`, `crates/object-cache/src/commit_lines.rs`.

#### File merges (the conflict view)

The conflict view gets the merge of each conflicting file as typed JSON (`FileDiffs::stream_merges`,
`crates/file-diffs/src/merge.rs`, the command `get_file_merges`), never as text with markers.

- **Git decides which files conflict.** One `merge-tree --write-tree -z --merge-base <parent> <target> <commit>` (the
  merge of the sync) gives the conflicting paths with the blob ids of their stages: 1 the base, 2 ours (left, the
  target), 3 theirs (right, the picked commit). It also gives the conflict type of each path: content, add/add,
  modify/delete, rename/delete, rename/rename or binary. Git types an add/add as contents without a base stage, so the
  stages name it. A file that git merges cleanly is never merged again. Memory keeps the stages of a merge.
- **The engine merges each file again**, as IntelliJ's merge view does: `merge_texts` on the three blobs
  ([Text Diff Engine](text-diff.md), "Merge"). So it can find that a conflict of git resolves by its words (the
  `text` resolution), or that it covers fewer lines than the hunk of git.
- **A resolved copy.** A commit whose conflict the sync resolved by words (see "Resolve by words") opens the same
  merge with `resolved`, its copy: each file then names its blob in the copy (`resolved_id`, one `cat-file
  --batch-check` of `<copy>:<path>`), which the view shows as the result, what the sync committed.
- **The content.** A `TextMerge`. `OneSided` for a modify/delete or a rename/delete: the two-way diff of the base to
  the side that changed the file. `Binary`, `TooLarge`, `Submodule` (the commit of each stage), or `Missing`, which no
  cache keeps.
- **Processes.** One `merge-tree`, and one `cat-file --batch` for the blobs. A merge that memory has costs none. The
  blobs are read first, because a conflict holds a few files; then the cores but one merge the files. The events are
  those of `get_file_diffs`: `files` with the stage ids, a `content` for each file (the files in view first), and the
  `scopes` of a text merge.
- **Caches.** A merge is keyed by its three blob ids, the policy and the languages of the scopes: memory first, then
  the `file_merge` store (`MERGE_MODEL_VERSION`). A merge that the time cut short (`BudgetedMerge::out_of_time`: its
  lines or the words of a block ran out, also of a text over the inner limits) stays in memory only. The blobs stay
  in the blob cache of `get_blob_texts`.
- **Measured** on cherry-picks of the last commits onto an older commit, under load (load average 15 to 20). In Branch
  Deck, 141 merges and 886 files: p50 47 ms, of which 26 ms are the `merge-tree`. In the monorepo, 62 merges and 392
  files: p50 77 ms, of which 57 ms are the `merge-tree`. 142 of the 709 text merges of Branch Deck and 38 of the 328
  of the monorepo are conflicts of git that their words resolve.

Code: `crates/file-diffs/src/merge.rs`, `crates/text-diff/src/merge_model.rs`, `crates/object-cache/src/file_merge.rs`.

#### Conflict fix (check)

The fix of a sync conflict (`conflict_fix.rs`, [Conflict Fix](../../openspec/specs/branch/conflict-fix/spec.md)) is a search over
trial builds of one `CheckSession`: it writes commit objects and the object cache, no ref, and takes no lock.
1. One check of the current grouping finds the problems: the conflicts, then (`brd check --fix` only) the proven
   dangling references, each in build order (`brd check --fix` reuses the check it just printed). The app's search
   (`FixBudget::dangling` off) fixes the conflicts only and reads no dangling reference at all: its view of a conflict
   offers the component of its branch, and the landing gate proves a dangling reference before a Safe Push. In
   idea-1 on 2026-12-02 the answer to the conflict was ready after 4 s of a 22 s search; the other 18 s read and fixed
   the dangling references of other branches (2.5–3 s a read of 13 branches). The changes of every commit ahead of the baseline
   (the object cache, one `log` for the misses) give the line dependencies, with the fixup units, read once.
2. The direct answer, one trial by the line dependencies alone: every conflicting branch is restacked on the branch
   that holds what it needs, or on a chain of those branches, unless that stack has a conflict the answer leaves. Of an
   answer that fixes only some of the branches, the restacks of those are tried again alone. Only when problems are
   left are the edges by symbols read.
3. For each problem left the candidates are plans of `plan_move` (a whole issue by the issue groups, a part by a
   prefix), tried in this order: restack the branch, pull what it needs in, move the conflicting commit with what
   depends on it to the branch whose stack has what it needs. A change a trial built already is not built again. A move also takes a commit of the branch that uses a name the moved ones declare: by
   the edges by symbols with `branchdeck.symbols on` (`CheckSession::symbol_graph`, read once per session), by the
   declaration patterns of the dangling references (`uses_added_declarations`) for the languages without a grammar
   and with the symbols not on. The same edges keep a commit from leaving a branch whose staying commits use it.
4. Each candidate is one more check of the plan built so far (`check_until`). A trial of a conflict looks for no
   dangling reference; once the conflicts are done, the dangling references of the plan so far are read from its
   report (no build again), and a trial of a dangling reference looks at the branches it can alter only (the others
   keep theirs). A dangling reference or a new conflict in a branch the candidate fills extends it. Of the candidates
   that break no clean branch and leave fewer failing ones, the least by the failing branches, the emptied ones, the
   commits that leave the group the user gave them, the rewritten subjects and the commits whose base changes is kept:
   a dependency is an order of landing, which a stack says, so a restack comes before any move of a grouped commit.
5. The steps form components by the branches they touch; with several, each component's plan is checked alone, when
   the budget has room for it.

The budget (`FixBudget`, `FixRun`) counts the trials and the time from the start of the command, the first check
included: the app's 24 trials and 60 s (Cancel stops it), `brd check --fix`'s 12 and 180 s (--max-trials,
--time-budget). The time and a cancel are checked before every branch build of a trial; a trial cut short is thrown
away, its merges stay in the memo. Each trial is a line of progress, which `brd check --fix` prints on stderr and the app logs at `info`.

Merges are memoized (`merge_result`), so the trials repeat no `merge-tree` of a tree pair; on the IntelliJ checkout a
trial took 0.5–2.5 s and the search 9 trials. Apply (the rewrite `applyConflictFix` of the engine,
`apply_conflict_fix_core`) is a regroup (`regroup_planned`): under the
repository lock the snapshot's fingerprint (HEAD, the issue groups and stack parents commits, the oldest commit ahead
of the baseline) must be the one the fix was found for, else the fix is stale and is looked for again; then one
message-only rewrite and the ref transaction of a move, with its undo token.

Code: `crates/trial-check/src/conflict_fix.rs`, `crates/app-api/src/reads/conflict_fix.rs` (the search and its cancel),
`crates/operations/src/rewrite.rs` (Apply).

#### Operations registry

The operations that a process runs (every operation of an app's session; `brd push`, `brd safe-push`,
`brd request-review`; the rewrites of `brd`, `brd update` and `brd pick`) are recorded in
`$GIT_COMMON_DIR/branch-deck/operations.json`, so no process runs what another process of the same repository runs,
and each shows what the others run (`operations::registry_file`, its one writer; `registry_scan_test.rs` fails on the
names of its files anywhere else):

- **A record** (`schema: 1`): the id of the operation (the `operation_id` of its log lines), `tool` (`brd`, `app`), the
  pid with the start time of its process and its host, `startedAt` and `heartbeatAt` (Unix seconds), its session (the
  worktree and the branch prefix), the intent, the resources it holds (`Resource`, as the admission of its family asks
  for them: `engine::request_of` for a plan of `brd`, `engine::unplanned_request` for its rewrites), its step at the
  admission, `status` (`running`, `unknown`) and
  the external effect it has in flight (`external.pendingStart`, which a reconcile of a lost answer reads). No token,
  no secret; a record leaves once its operation ended, so the file holds what runs now.
- **The lock**: every change is a read-modify-write under `operations.lock` (the line of the process, then a `flock`
  waited for at most 2 s, then `locked`), held for that file operation only, never across git, HTTP, an `await` or the
  actor of a session; the file is written to a temporary file and renamed over, so a read without the lock sees one
  whole state. It is not the repository lock, which `brd push` and `brd safe-push` hold across their sync: an admission
  never waits for a sync.
- **Admission**: an operation goes into the file before its session admits it (the app on the blocking pool, before
  the actor of the session sees it, `Registry::admit`; `brd` after its plan, before its run; a rewrite, an update or a
  pick of `brd` before the command takes any lock, `bd_core::operation_record::recorded`). A record of another
  process that runs the same intent or holds one of its resources makes it `busy` (exit 3, `retry: same`), naming that
  operation (`ErrorDetails::Busy { holder }`, `error.holder` of `brd`: id, tool, pid, kind, subject, how long), and
  nothing is done. The records of a process never hold its own operations: its session admits those over each other
  (a join, the queue). A record holds what it needs in every session of the repository: a ref by its full name, a
  robot, a field of a pull request, an issue; a branch named without its prefix (what a start lands) and the intent
  only under the same branch prefix (`domain_policy::admission::holds_across`); HEAD (`Resource::Head`, which a rewrite
  holds) never, nor the same intent of a rewrite, an update or a pick (`Intent::ordered_by_repository_lock`): the
  repository lock orders them between processes, and the record of a rewrite tells the view and the journal who
  rewrites. It leaves the file once its operation ended (the app after the end on the actor, `brd` after its run, a
  rewrite of `brd` before its `--sync`), with its entry in the journal.
- **Liveness**: a record of a process that is gone leaves at the next admission: of this host one whose pid runs no
  more or runs another process (another start time, `process_scan::is_running`), at once; of another host (a common
  dir on a shared disk), whose pids tell nothing here, once its heartbeat is older than 5 minutes. A record with an
  external effect in flight stays as `unknown` and holds what it held. One thread of a process gives the records of
  the process their heartbeat every 30 s while it has any, and takes out a record of it whose removal failed. Which
  operations of the process run is read inside the change, under the lock, over all its registries (two spellings of
  one common dir are one file): an admission counts its operation before its record is written and an end after its
  record left, so a beat never takes out the record of an operation admitted while it waited for the lock.
- **Versions**: a file of another schema, or of this schema with records this version can't read, is the registry of
  another Branch Deck: every admission is `busy` without a holder, and the file is never written until the operations
  of that version ended. Every write is on the disk before its rename (`AtomicWrite { durable }`), so a crash leaves
  the state before or after it. Only a test and the E2E server write without the flush (`ProcessRegistry::unflushed`,
  `RegistryFiles::unflushed`, `brd` of the fixtures through `Environment::flush_to_drive`), a value the app and `brd`
  never have: the 1,904 writes of a full run cost 21 s of the tests' time at the drive
  (`the_registry_flushes_each_write_but_in_a_test`); the flush is how a registry writes, not which it is: two of the same
  directory are equal and one key of `registry_watch` (`a_registry_is_its_directory_whatever_its_writes`). A file that is no JSON at all (cut short all the same, emptied by hand) tells nothing:
  it reads as empty, with a warning, and the next change writes it whole.
- **No clean rule**: the lock is a `flock`, which the system releases with its holder, so `operations.lock` is never
  stale, and deleting a lock file another process still holds would let two holders in; the record of a process that
  is gone leaves at the next admission. The same holds for the fetch lock beside it (`fetch.lock`, "Update project"):
  the record a killed fetch leaves names a process that is gone, which no waiter waits for, and the next fetch replaces
  it. The clean rules of `.branchdeck.toml` clean the working tree of a slot, and the common dir is not in it.
- **The watch** (`operations::registry_watch`): while a window subscribes to a session (`Registry::subscribe`, the
  app's and the E2E server's `subscribe_view`; the watch rides in the subscription and ends with it), the directory
  `$GIT_COMMON_DIR/branch-deck` is watched (`sync_utils::dir_watch`: FSEvents, inotify, `ReadDirectoryChangesW`; one
  watch per repository for all its sessions, no git process). An event is a hint ([A watch is a
  hint](async-patterns.md#a-watch-is-a-hint)): any event of the directory, and every 2 s without one, is a look of the
  task of the repository, which applies one read at a time. A look stats `operations.json`, the stamp and the journal
  (`Fingerprints`: the size, the time and the file id, which the rename of every write changes) and reads
  `operations.json` again without the lock when its stat changed since the last look, at the first look, at the one
  of a session that joins the watch or of a focus (`Wake::read`), after a read that failed, and once the last read is
  2 s old (`WatchConfig::recheck`: which records hold depends on whether their processes still run and on the age of
  their heartbeats, and a stat may miss a change where the system gives a file id again at once, as ext4 reuses an
  inode); the wait for the next look ends when that read is due at the latest, so a look of an event that read nothing
  never puts it off (`a_change_no_stat_tells_shows_a_recheck_after_the_last_read_though_a_look_of_an_event_came_between`).
  A session is given what a read found only once the change reached its actor (`Watches::given`), so one that opens
  after a read of the watch gets it from the read of its subscription
  (`a_read_before_the_session_opened_records_nothing_as_given_so_the_subscription_shows_it`). Until 2026-11-17 every
  look read it, and every write of another file of the directory read and applied the registry again: a full E2E run
  (1255 tests, 240 s, 14 watches at a time) read it 12 984 times, once per look, for 71 186 events of the watchers, most
  of them of the holder files of the locks beside it (`lease.lock.holder` 40 %, `operations.lock.holder` 16 %: each
  written by a rename at the lock and removed at its release) and of `landed.json` (11 %), the registry itself 13 %. Now
  such an event costs four stats: the same run read it 3 448 times in 15 726 looks
  (`a_look_reads_the_registry_only_once_it_changed_a_session_joined_or_its_last_read_is_a_recheck_old`). In a read,
  the records of the other processes that hold what they hold
  (alive, or `unknown`) of the branch prefix of each session, of any worktree, become its operations of other processes
  (`OperationPatch::Foreign`, `Origin::OtherProcess { tool, pid }`), in place of the ones read before. The rows show them
  ("brd: Safe Push of auth…", the pid on hover), and a start of their row says why it can't start before any IPC; any
  other operation that needs what they hold is `busy` from the file, as above. They decide no
  admission in the session (`domain_policy::admission::admit` skips them): the file decided across processes, and a
  record the session shows may have left it since. A look also stats the stamp and the journal, and syncs for the stamp
  or tells Activity of the journal only when its stat changed since the last look (`Fingerprints`). An event of a name
  the watch does not know (the temporary file of a rename over the registry, which may come as its only event), of the
  directory itself, a lost event (`need_rescan`: the queue of FSEvents or inotify overflowed) and an error are a look
  too (`an_event_that_may_be_a_change_of_the_directory_asks_for_a_look`); an open, a read or a close without a write is
  none (`an_open_a_read_or_a_close_without_a_write_wakes_no_waiter`): inotify tells every open of a file of the
  directory, the read of the look itself too, which on Linux asked the next look, for ever. Until 2026-11-15 only an
  event of a known name or a lost event woke the task, and a window under an overloaded fseventsd showed another
  process's operations and synced for a stamp only at a focus. A window of the session that gains the focus looks at
  once and reads the registry (`set_window_focus`: the registry, the stamp and the journal), as does each admission of
  the app, which wrote the file; a watch the system refused leaves the looks. When the looks in a row that find the git directory of the repository missing (`NotFound`)
  span 2 s from the first of them (`GONE_SPAN`, a `RECHECK`: the repository was deleted, while an external disk or a
  share away for a moment is back at the next look, and the burst of events of a volume that unmounts brings two looks
  within milliseconds), the watch closes the sessions that watch it (`Sessions::close_worktree`) instead of syncing, a
  deleted repository within about 4 s of its deletion; another error of the stat (`EACCES`, `EIO`) leaves them, told
  once, and the next look asks again; and a stamp that went away asks no sync (`brd` never removes it; a deletion takes
  the files before the directory): a sync would run git in a directory that is gone, and on macOS such a git scans the
  parent for its directory before it fails, seconds in a temporary directory of 100 000 entries. The first look is
  taken before the watcher starts: `FSEvents` registers a stream after `FSEventStreamStart` returned and from "now", so
  it drops a change of its first moments without telling it, which the first look of the task then finds
  (`a_change_between_the_start_of_the_watcher_and_the_first_look_is_seen`).
- **The stamp**: `brd` touches `$GIT_COMMON_DIR/branch-deck/stamp` (its Unix time and pid, written by a rename) after
  every command that succeeded and is no read (`bd-cli::execute`, the commands `READ_ONLY` of `brd --help` leaves out:
  a rewrite, a push, a start, a sync, an update, a pick, a park, a description), once, in one place. The watch asks each
  session of the repository a window shows for a sync that runs when the inputs changed (`SyncReason::Stamp`, a focus
  no window gained): the regroup of an agent shows within a second, without a focus, and within 2 s, at the next look,
  when the watch tells nothing.

`operations/src/registry_file_test.rs` pins the rules (a holder of this host until it is gone, a reused pid, another
host after five minutes, a start in flight, another prefix, another schema never written, the heartbeat, what a session
shows), `operations/src/registry_watch_test.rs` the watch (the operations of another process of the prefix of a session,
in any worktree, while a window watches, and a stamp that syncs it, at a look with no event; the reaction to an event the
test gives; one event of the system), and `bd-cli/src/cross_process_test.rs` two processes: the
`brd safe-push auth` of a child, held at its start by the fake Patronus, makes a `brd safe-push auth` beside it and the
Safe Push of auth of the app (`Sessions`, the scheduler of the facts and the registry of the app in the test, as the
app runs them) `busy` with its id, while the app's window shows it; the app's Safe Push of auth, held so, makes the
`brd safe-push auth` of a child `busy` with the app's id; a push of docs runs beside either, and the file is empty once
both ended; a mutation of `brd` touches the stamp, a read, a dry run and a failure don't.

- **A start whose answer was lost** (`external.pendingStart`, `RecordStatus::Unknown`): before the request of a start
  goes out (the `POST` of Patronus, the `/patronus` comment) its record tells what it sends (`RecordHandle::send_start`,
  under the lock: the source ref, the commit, the route, the pull request, `sentAt`, where to look), the comment id once
  GitHub answered its post (`commentId`); a write that fails sends nothing. Answered (a robot, a refusal), the record
  tells nothing pending. An answer lost after the request went out (`PatronusError::answer_lost`,
  `GitHubError::answer_lost`: a timeout after the connect, a connection that broke off, a 2xx whose body doesn't read,
  a 504; for a comment also no reply of the bot within the minute, or a read of the reply that failed) is
  `EffectStatus::Unknown` and is never sent again: the record becomes `unknown` and stays after its operation, as the
  record of a process killed between its push and its start does. An `unknown` record is nobody's operation: it holds
  what it held for every process, its own too (its entry's drop and the heartbeat keep it), and a window shows it as
  `OperationStep::StartUnknown` with Open in Patronus and Forget This Start (`domain_policy::actions::start_actions`).
- **Reconcile** (`operations::reconcile`): an admission that an `unknown` record holds settles it first
  (`admit_settled`, over the services of the app, `RegistryFiles::settled_with`, or of the run of `brd`), and the app
  after each list of the robots of a session (the registry is the port the scheduler applies the facts through,
  `FactsPort`, on a task of its own). Its robot is one of the user's robots of its source ref (the virtual branch, the
  stack branch of a whole stack) in its mode, started since `sentAt` (`PATRONUS_COMMENT_CLOCK_SLACK` for the clocks), on
  its commit when Patronus names one, or of its pull request for a comment: started, the record leaves (`settle`, a CAS
  on its id and its start), the robot goes into the facts of the session that settled it and of the session of the
  record when that is another worktree with the same prefix (`write_started`: newer than every read that began before,
  so a list that lacks it never takes it out), and the admission is refused as `plan_changed`, its plan made without
  that robot. A list of the robots since `sentAt` that the reconcile asks itself `SETTLED_AFTER` (60 s: the
  answer timeout of a start, 30 s, and as long again for a request Patronus still handles after the client gave up)
  after `sentAt` at least without it proves that none started: the record leaves and the admission goes in. A list of
  the session proves only that it started: the service may answer it from the full list it kept for the windows
  (`FULL_LIST_REUSE`, 10 s, shared by the sessions of a Space repository), asked before the start settled however late
  it came; without the robot, a start that settled is asked again by that list of the reconcile, never before it
  settled: one request for all such starts of the prefix, since the oldest (`reconcile_all`), and one reconcile of a
  repository at a time: the list of another window meanwhile joins it and runs in it once it ended (the newest list of
  each session), so it reads the records that one settled and asks nothing for them; no list waits for another, and
  nothing is locked across the reads of the registry and of Patronus (`Registry::reconcile_after_robots`).
  A robot that list finds is one a kept full list lacks: the service drops its kept lists (`forget_full_lists`, as a
  start does), so the next list of a window asks Patronus. A comment is read by its
  id (one conditional request of its reactions; a post that lost its answer is found by its text among the comments of
  its pull request since `sentAt`, a user's): accepted started, rejected failed, none found once settled failed (the
  post never arrived). Anything else, a read that fails included, stays `unknown`, and the admission is `busy` naming
  the start (`holder.unknown`, "`brd operation forget <op>`").
- **Forget** (`operations::forget`, `Intent::ForgetStart`, `brd operation forget <op>`): the record of an `unknown` start
  leaves under the lock (`ProcessRegistry::forget`; an id the file lacks, or of an operation whose process runs it, is
  `invalid_arguments`), so what it held is free; Patronus is not asked, and may still run the robot it sent.

`operations/src/reconcile_test.rs` pins the reconcile (a lost answer of the fake Patronus, which drops the connection
after it took the start: unknown, one `POST`, the record with the pushed commit, `busy` for its own process too, settled
once the fake lists its robot; a start the fake doesn't list once settled leaves; a comment found by its text and
settled by the bot's reply; a list of the robots of a session settles its starts, a full list the service kept from
before a start settled never proves it absent and its robot goes into both sessions, and two starts and two lists cost
one request), `registry_file_test.rs` and `forget_test.rs` the record and its forget, and
`bd-cli/src/cross_process_test.rs` a `brd safe-push auth` killed between its push and its start (the app settles it and
starts once, pushing nothing more) and `brd operation forget`.

#### Journal

Every operation of the remote that ended, of the app and of every `brd`, is one line of JSON in
`$GIT_COMMON_DIR/branch-deck/journal.jsonl`, beside the registry (`operations::journal`, its one writer;
`registry_scan_test.rs` fails on the name of the file anywhere else); the Activity of the app reads it
(openspec/specs/repository/activity/spec.md):

- **An entry** (`domain_types::operation::JournalEntry`): the id of the operation (the id of its record, of its outcome,
  of the root span of its log lines, the `operation_id` of the JSON of `brd`), `tool` and pid, the worktree and the
  branch prefix of its session, `leaseSlot` (the worktree is a slot of the lease pool, by `leases.json`: an agent's),
  the intent and its subject, `startedAt` (its admission) and `endedAt` (Unix seconds), each effect with its status,
  what its effects answered (`OperationResult`) or the error it ended with (`internal` for a run dropped without an
  answer), and what it cost from its admission (`OperationStats`: its git processes by subcommand, its HTTP requests,
  its milliseconds). No token, no secret.
- **When**: in the change that takes its record out of `operations.json`, under `operations.lock` (`Entry::finish`):
  the app's `RunningGuard::finish` on the blocking pool after its end went to the session, a `brd` run after its run
  (`safe_push_run::run_admitted`); a dropped run as `internal`; an operation that did not run (it joined another, its
  session closed first) is not journaled. A start whose answer was lost gets a second entry under its id once a read
  of Patronus settles it (`transition: started`, with the robot, or `notStarted`, `ProcessRegistry::settle`) or the
  user forgets it (`forgotten`, `ProcessRegistry::forget`), in that change too. A journal that can't be written fails
  no change: it is logged.
- **Bounds**: each write keeps the newest 200 entries of the last 30 days (by `endedAt`) and replaces the file by a
  rename (`write_atomically`), so a read without the lock (`journal::read`) sees whole lines. A line this version can't
  read stays while it is new enough, and the reader skips it.
- **A push** keeps the remote status each of its branches was pushed over (`EffectRecord::remote`): the one the session
  showed when the start froze it (`StartHost::shown_remote`, of Push Up to Here the part up to its commit), the one
  after the fetch of a refused first push it went over once more, or what the remote has now when it moved; the toast
  of the push and its Activity entry word it from there.
- **The journal of the page**: what only the page knows (an error it told, an update, what landed, a rewrite, the
  news of a review request, an approval or a robot) is a `PageEntry` of `<app data>/journal.jsonl`, written by the same
  module (`journal::record_page`, `record_activity`) under `journal.lock` beside it, within the same bounds.
- **Activity reads** (`journal::read_activity`, `read_activity`): the journal of the repository of each recent project,
  which `subscribe_view` remembered for the project (`app_settings::journals`, the key `journalPaths`, by the path of
  the project; Rust writes it before the subscription, no window does), each once for the projects that share it, all
  in parallel on the blocking pool, one read of a journal at a time in the process, so a disk that hangs keeps one
  thread (a read of Activity asked while one runs waits for the next, which the same thread begins once that one
  answered and the reads asked meanwhile share: the one that runs may have read the file before the change the read was
  asked for, `activity-changed`), each waited for 200 ms (`ACTIVITY_READ_TIMEOUT`), then shown as it
  answered last: one whose repository is gone (its `$GIT_COMMON_DIR` missing), that can't be read or that never
  answered is unavailable, one not written yet is empty; a read that answers after the wait with other entries than
  its journal answered before tells the listener of the read (the app's windows hear `activity-changed`), so a slow
  disk shows once it answered, and the load of the machine only delays it. The journal of the page comes with them; no
  git process. Clear Log (`journal::clear`, `clear_activity`) empties the journal of the repository under
  `operations.lock` and takes the entries of the project out of the journal of the page under its lock, with the
  errors the page told of the operations of that journal (an entry of the page that names an operation of a journal
  shows in the projects of that journal, whichever repository was shown when it was told). The watch of the registry of a repository a window shows (`registry_watch`) sees its journal change, at an event,
  at its look every 2 s or at a focus, and tells the listener of the journal (`RegistryFiles::on_journal`): the app sends its windows `activity-changed`, and the main
  window and the Activity window read again, as the main window does after each operation and each write of its own.
- **The cost** (`sync_utils::operation_tally`): the tally of an operation begins at its admission; its git processes
  (`GitCommandExecutor`, at the spawn) and its HTTP requests (the clients of Patronus, GitHub and YouTrack, one per
  request sent) count into the tally current on the thread that runs them: during each poll of the future of its run
  (`OperationTally::counting`, `engine::run` and `run_admitted`) and in every closure it hands to another thread
  (`sync_utils::span::in_current_span` carries it with the span). What the operation leaves to another task (the actor
  of its session, the scheduler of the facts) is not its cost. No git process and no request of its own: the journal
  is a file.

`operations/src/journal_test.rs` pins the rules (one entry each for the app and `brd` in one file with what they cost,
a lost start settled and forgotten, a dropped run, a slot of the pool, the bounds, the journal of the page and Clear
Log, a read of Activity with a journal shared, unreadable, gone or not answering), `operations/src/push_test.rs` the remote
statuses of a push, `app-settings/src/journals_test.rs` the journals of the recent projects, `operations/src/engine_log_test.rs`
the root span (the lines of a run, its git on the blocking pool too, name the id of its error and its entry), and
`bd-cli/src/operation_test.rs` the run of `brd` (the JSON, the root span and the entry of a `brd safe-push` share the
id).

#### Push and land

Every push of the virtual branches, the app's and `brd`'s, goes through one core (`operations::push`), in three phases,
and holds the repository lock only in the second (C1, [Rust as the Domain Authority](rust-domain-authority.md)):

1. Before the lock: the app's push is recorded in the operations registry of the repository (`busy` while another
   process writes one of its refs, "Operations registry"), then admitted in the registry of the operations of its
   session per ref it writes
   (`Resource::Ref`, the full name of each ref its plan pushes, in their order): a push of a ref another push of the
   process writes waits for it (`Queued` behind it in the view), without a bound, and is decided again on what the one
   before left; a second click of the same push joins it; the pushes of other refs run side by side. It waits behind
   the rewrites of the process admitted before it (`RunningGuard::wait_behind`: `Queued` behind the newest holder of
   HEAD in the view, holding no HEAD, so a rewrite after it runs at once), then for a sync of its session that runs and
   the follow-up that starts as it ends, and for the sync of the writes of the session (`WaitingForSync`, joining those
   runs, not the syncs asked after them), and is decided again on what they left; then it reads the
   user's robots, one full list (none for an unapplied branch, on which no Safe Push runs: C3). `brd push` reads its
   robots and the pull requests once after its sync, as the session reads them ("Agent push").
2. Under the lock: the full witness and the freeze of the commits and leases of every ref (`PreparedPush::leased`, one
   `for-each-ref` of the refs of the plan, `land_execute`), the app's and `brd push`'s alike; `brd`'s sync before it
   holds the lock too (the named exception of the lock span until s11). The refusals are the plan's, decided before
   (below). No network request and no `git push` runs under it.
3. After the lock: the retargets (D3a), the cancel of the robots a push restarts, then the push of exactly the frozen
   commits (`operations::push::send`: `<commit>:refs/heads/<name>`, each leased, one `git push --porcelain`, `--atomic`
   for more than one ref), once more over a remote that moved without commits a branch lacks (D4,
   `PreparedPush::over_moved`: the same commits, leased on the fetched heads, no lock and no check again), then the
   restarts on the pushed commits. A sync or a rewrite that moves a branch meanwhile changes nothing of what goes. The
   app's push tells its end to its session (`Sessions::tell_push`: the remote statuses it left) and ends its operation,
   its refs held until its `git push` ended. Its steps (`Checking`, `WaitingForSync`, `WaitingForLock` with the holder
   its record names, `Pushing`) are in the view, its progress goes to its caller.

`operations/src/push_test.rs` pins it: the processes of a push of a stack, the wait for the lock and Stop Waiting, two
branches side by side, one ref queued and joined, the push again over a moved remote, a push held in its network push
while another branch's push, a squash under the lock and a sync finish (the commit it froze goes), no robots for an
unapplied branch. "Agent push" and "Agent Safe Push" are the parts `brd` adds.

The push of a branch alone and of an unapplied branch in the app (its push button, the menu, P, the toast of a remote
that moved) is the intent `Push` (`prepare` and `execute`, `operations::push::{prepare_push, execute_push}`), run as a
start runs (below, `land_execute::run_planned`). Its plan (`push_planned`, over the table and the facts of the session;
the holds `derive::alone_push_of`): the retarget of the open pull request of the branch out of a virtual branch first
(D3a; GitHub refusing it is a failed effect, and the push goes on), the cancel of the Safe Push of the branch while it
runs and the push restarts it (`restart_running`), the push of the branch while it has work for the remote (`force`
when it drops remote commits), then the restart. A push that drops remote commits the branch lacks asks first
(`Confirmation::ForcePushDrops`) unless the intent forces it; a push of a copy that holds a generated file the words
merged asks first, forced too (`Confirmation::Regenerate`, `BranchTable::regenerate`, "Resolve by words"), every time
until the copy no longer holds it; a branch that stays local, one a Safe Push holds or a
merged one landed whole, and one the last sync did not build refuse it; an unapplied branch reads no robot and has no
hold and no retarget (C3). Its witness is the tip of the branch; it leases on the remote head the row showed
(`expect_remote`, `PushLease::Planned`, in the fingerprint of the plan but never read again: a remote-tracking ref a
push from a terminal moved since refuses nothing before the push, the remote refuses the lease, and the push goes on as
for a remote that moved, D4); a plan that pushes nothing (a restart over a remote that has the branch) takes no lock.
Its run: admitted per ref (`Resource::Ref` of each ref its plan pushes, of the branch while it pushes none, the robot
it restarts, the base it retargets), after the sync of the session that runs
(`WaitingForSync`), then the robots of the full window asked now (`robots_for_checks`: the user's and, whoever started
them, those of the pushed branches that may hold it, `BranchTable::robot_sources_of`; the Patronus view of the table
derived of them, `push_guard::guard_facts`, so a robot the IDE, `brd` or a reviewer started since the session's list
holds; none for an unapplied branch), its refusal in their words, then the witness, the lock for the full witness and the freeze (one ref goes
without `--atomic`), the effects. After a wait (the sync, the pushes of its ref it queued behind) it is decided again on
what they left, leased on the remote head the session has now (`ExpectRemote::OfSession`), and goes while the user
accepted what it asks. Its outcome (`OperationResult::Push`: the statuses it went over once more, the robot it
restarted) names the event of the pushes of the branch (`NewsKey::Push`), whose toast the page replaces in place;
`operations/src/push_test.rs` (`a_push_of_a_branch_alone_is_planned_and_run_by_the_engine` and the next three) and the
test server's `remote_git_fixtures_test.rs`, `github_host_test.rs` and `remote_fixtures_test.rs` pin it.

Push Rebased Branch is the same intent with `Push::rebased` (the push button, the menu and P of a branch only rebuilt on
a newer baseline since its push, `BranchPush::rebased`; `brd push --rebased`): a branch whose remote has it by content
on an older baseline (`RemoteStatusUpdate::older_base`, [Remote Status](remote-status.md), Decision 11) goes though it is
up to date (`PushState::rebased`, `PushFacts::rebased_state`), alone or with the branches it is built on that are too,
root first, each leased, asking nothing, its pull request not retargeted (`CoveredStep::rebased_only`). The start of a
Safe Push or a Dry Run pushes such a subject first (`domain_policy::push::start_push`, the stack branch of a whole stack
in `land::stack_part`), never a branch it is built on and never while a running Safe Push holds it; so do the restart of
a robot that restarts anyway (`holds::restart_action`) and Create Pull Request… (`derive::action_push_of` with
`rebased`), not Request Review…. No process more: the fact comes from the walk the status runs anyway.

The pushes of a stack in the app are the same intent, the order and the verdict of each branch
`domain_policy::push::push_plan` over the same holds ([Stacked Branches](../../openspec/specs/branch/stacked-branches/spec.md)):
`WithAncestors` is the push button that pushes the stack and the push an action needs (the ancestors with work above
the nearest one whose push drops remote commits, `action_push`: that one asks first in its own row), forced it is Push
Stack (every ancestor with work up to the nearest one a running Safe Push holds, whose robot lands it and what it is
built on); `WithChildren` is Push with Children (the branch while it has work, the branches stacked on it that have
work, each after its parent, one that drops remote commits only when forced, and of the root of a stack that forks its
stack branch after them while `stack_branch_along` says `Along`); `UpTo { commit }` is Push Up to Here (the ancestors
with work, whole, then the branch up to the commit, `up_to_push`: a branch rewritten since its push, or an ancestor
held, not built or asking first, refuses it; the commit is frozen instead of the tip, `PushedRef::up_to`, and the tip
is witnessed); and the subject `WholeStack { root }` alone is the stack branch of the whole stack (the build of the last
sync while its remote lacks it; what holds its push now refuses it, `Holds::stack_hold` of the table and the robots as
they are, never the hold a view of another table decided). One atomic `Push` effect names
what goes, root first (the stack branch by its key, `stack:<root>`); each branch it sends that drops remote commits asks
first (`ForcePushDrops`) unless the intent forces it (Push Stack, whose description named each drop), and each copy it
sends that holds a generated file the words merged asks too, the stack branch going along and the stack branch of a
whole stack by `stack_regenerate`, forced or not (`Regenerate`): the page runs nothing it asks, the push button of the
branch that drops opens its description, whose Force Push runs the same intent again with that drop accepted
(`Accepted::confirmations`), never forced: a forced push of a stack sends every branch that asks first, so a
descendant whose drop nobody showed would go too. It runs over the remote head the row
shows at the click (`onShownRemote`): the subject leases on the head its intent names and its drops are counted on the
session's, so the head of the first press, which a fetch moved since, would be refused by the remote however often the
user accepted; a plan that asks more by then asks again (`askStackPush` of `src/lib/push-run.ts`; a plan that asks of
more than one branch is refused, D12). The status a push
leaves counts the commits of the branch's author as the user's, as a sync does (`PushedRef::my_email`,
`LeasedBranch::my_email`); of a stack branch the author the sync found of the commits of all its members
(`StackBranchUpdate::my_email`), not its root's. Every ref leases on the remote head the session has, the subject on
the one its row showed. The view tells the page what Push Up to Here offers (`BranchPush::up_to`, only where it differs
from the common answer: every commit the remote lacks, after the branches of Push Stack, nothing stopping it), so the
arrow, the menu item and the popover of a commit read Rust's answer. `operations/src/push_test.rs`
(`a_push_of_a_stack_is_one_push_of_the_branches_it_covers`,
`a_push_of_a_stack_leaves_an_ancestor_that_asks_first_unless_forced`,
`push_with_children_run_on_the_accepted_drop_leaves_a_child_that_drops_remote_commits_out`,
`a_push_of_a_stack_on_an_accepted_drop_goes_only_over_the_remote_head_its_drops_are_counted_on`,
`push_up_to_here_pushes_the_branch_up_to_the_commit_after_what_it_is_built_on`,
`the_stack_branch_of_a_whole_stack_is_pushed_alone_and_goes_along_once_on_the_remote`,
`a_push_of_a_stack_branch_counts_the_commits_of_its_members_author_as_the_sync_does`) pins them.

A start of a Safe Push or a Dry Run (`execute` of `Intent::Land`, `operations::land_execute`) is one run for the app
and `brd` too, its push this core's `send`. Its plan is prepared again from the facts now (`StartHost::plan`: the
session of the app, `land_session::SessionStart`; the one-shot session of `brd`) and runs only on the fingerprint its
caller accepted, with every confirmation of it accepted (`plan_changed` else, nothing done). The app's session plans
it with two checks of its own, on their threads, outside the lock: the replay of what lands onto the newest target
([Target conflict check](#target-conflict-check)), and for a whole stack its [landing gate](#landing-gate) (a branch's
is the landing needs of the session); a check that could not run is a note of the outcome (`StartNote`), never a
refusal. What its plan refuses is the error of `execute` before any effect, with the code `brd` refuses it with and the
data of the code (the refusals of the gate, `ErrorDetails::Landing`; the commit of a conflict). Then:

1. The cheap witness, before the lock: the tips of the refs the plan moves and leases (its virtual branches, a whole
   stack's stack branch, their remote-tracking refs), one `for-each-ref`, against the tips the plan was decided on.
2. Under the lock: the full witness, one `for-each-ref` of the same refs, which are the frozen commits and leases of
   its push (`PreparedPush::leased`, atomic); nothing else runs under it, no HTTP. The app waits for a live holder as
   its push does, until the user stops the start (`cancel_operation`); `brd` waits its bounded time (`locked`).
3. After the lock, in the order of the plan: `Retarget` (GitHub refusing the pull request the robot starts from stops
   the start before anything is canceled or pushed; one of a branch the push takes along is a warning), `CancelRobot`
   (one that finished meanwhile is done as it is: the facts, or its status, one request, say so), the push of the
   frozen commits (its end into the session), then the
   late witness of the pushed branches (one `for-each-ref`: a branch a rewrite moved since its push skips the start as
   `plan_changed`, the outcome naming the cancel and the push it made; but a branch rebuilt onto another base with the
   same commits, as the sync of an Update Project rebuilds it onto the new baseline, lets it go on the pushed commits:
   one `rev-list --left-right --cherry-mark` of the moved virtual branches above the baseline, and one of each moved
   stack branch of a whole stack, `git_ops::rebuilt_branch`, finds the same patches in the same order, each with the
   author, time and message of its pushed commit, so the remote status has the remote branch up to date; a reorder of
   two commits of one version is not told apart), the robots and the pull requests the facts hold
   now (no request: a robot of what it lands that started meanwhile, a pull request of the comment that closed, skip
   it too), and the start: through the API, or a `/patronus` comment whose reply is read on the clock of the session
   (`robot_start`, every 3 s for a minute; the app looks for the robot of an accepted comment every 15 s for 5 minutes
   more, while its start holds the subject), its robot the newest of the pull request in the mode of the start that had
   not finished before (`comment_robot`). The robot goes into the facts of the session.

Its outcome answers what the effects did besides their statuses (`OperationResult::Land`: the robot it started, the
robot it canceled, the comment it posted and whether the bot accepted it, the notes of the checks), which the page
words as the toast of the event of the subject's robots and records in Activity with the operation
(`src/presenters/outcome.ts`). Its steps are in the view (`Checking`, `WaitingForLock`, `CancelingRobot`, `Pushing`,
`Starting`) from its admission, with the move of its row (`RunningMove::Starting`), and whom a wait for the lock is for
in the step itself (`WaitingForLock { holder }`); the percent of its push goes on the channel of the caller
(`OperationEvent::Progress`).

Its effects each have a status in the outcome (`Done`, `Failed`, `Skipped` with the reason, `Unknown` for a comment the
bot didn't answer within the minute). A start of the app reserves what its plan lands (`Resource::Lands`), the refs it
pushes and the robot it cancels in the registry: the same start again joins it, one that lands a part of it waits for
it and is decided again. An operation of any family that waited in the queue runs on the plan the operations it waited
for left, while the user accepted every confirmation of it (`Accepted::decided_again`): a Safe Push, a restart, a
creation of a pull request or a review request pressed while the push of its branch sends is one push, then its last
effect; a plan that changed under a click without a wait is `plan_changed`, worded by what the user asked
(`witness::plan_changed`: "What the push of auth was decided on changed before it began; nothing was done: push
again"). A start waits behind an Update Project of the process admitted before it, its fetch too (but a start that
pushes into the target), and for no sync but the sync of the writes of the session (`SyncWait::Writes`: the one an Update
Project or a rewrite before it asked, which rebuilds the branch it lands), its target fetched meanwhile, once
(`land_session::StartFetch`, onto which every check of the start replays), and the facts of its plan that the plan
of the click had answered and that sync made the session read again (the review of the commits it rebuilt), within a
minute (`SessionStart::answered_before`); a start pressed during ⌘R or a focus sync starts at once on the table of the
last sync. A witness whose local branches alone moved before the first effect
(`land_execute::NotRun::BranchesMoved`: a sync rebuilt them, or shows the rebuild of `brd sync` beside the app) waits
for the sync that shows them (`run_frame::catch_up`: the sync of the writes, then `SyncReason::Open`) and is decided
again once on what the user accepted, for a start, a push, a pull request intent and a restart alike
(`engine::run_planned_in`); one plan decided again per start, shared with the retry after an update of its baseline; a
remote-tracking ref that moved, or a second move, is `plan_changed`. `operations/src/land_execute_test.rs` pins the order of the effects, the lock free while the
push sends, the first failure stopping the start, a rewrite while the push sends, and the refusals before the first
effect; `remote_fixtures_test.rs` (`a_start_through_execute_asks_no_list_of_its_own`) that a start asks Patronus no list
of its own (C2).

Code: `crates/operations/src/push.rs`, `crates/operations/src/pull_request.rs`, `crates/operations/src/land_execute.rs`,
`crates/operations/src/land_session.rs`, `crates/operations/src/robot_start.rs`, `crates/sync-core/src/push.rs`,
`crates/app-api/src/session/operations.rs`, `src/hooks/useSafePush.ts`, `src/lib/push-run.ts`, `src/presenters/outcome.ts`,
`src/presenters/push-button.ts`, `src/stores/safe-push.ts`.

#### Agent push (`brd push`)

`brd push` is an adapter of the engine the app's push runs ("Push and land"), as `brd safe-push` is of the start
(`push_command.rs`): it syncs without the repository lock, as `brd sync`, then reads what its plans need into a one-shot
session of that sync (`operations::needs` of the intent `Push`: the user's robots, one list, and the pull requests of
the branches, one search whenever they have a GitHub repository; side by side, no lock: `push_test.rs`,
`the_robot_list_of_a_push_is_read_outside_the_repository_lock`), plans an intent `Push` per branch it names over that
session (`operations::push::push_planned`, the plans of the app), merges their plans into one atomic push
(`push_together`: the retargets, the cancels, one push of every ref parents first, the restarts), records it in the
operations registry of the repository (`busy` while another process pushes one of its refs, "Operations registry") and
runs it as the app runs a push (`land_execute::run_planned`: the cheap witness, the lock again for the full witness and
the freeze, then the effects); `--dry-run` asks the remote about the frozen commits of the plan (`land_execute::dry_run`: no lock,
no witness, no other effect). A branch another writer moved between the sync and the witness is `plan_changed` (exit
3), nothing pushed. It reads nothing the sync read again: the stack, the tips the sync left, the remote tips of
`origin`, the remotes and the descriptions come from its `SyncReport`. Besides the push and the witness it reads only
the push URL of `origin` of the remotes the sync took (`RepoContext::origin_url` of `RepoContext::remotes`, one
`remote -v` for the command: the Space repository of the holds and the `--repo` of `gh pr create`); the GitHub
repository is the one the sync read with the remotes (`SyncReport::github`: the committed Space settings of an `origin`
on Space when `branchdeck.githubRepository` names none, the sync's one `cat-file`):

1. The intents: Push Stack of each named branch (`WithAncestors`: the branches it is built on that have work go
   first), the branch alone with `--alone`, `--all` and `--expect-remote`, Push with Children beside Push Stack with
   `--with-children` (alone with `--alone`), the unapplied branch with `--unapplied` (after the sync, which lists it;
   asked first, `--force`, when its push drops remote commits); a named branch whose own Safe Push runs, with
   `--restart-running`, alone with the restart (`CancelRobot`, `Push`, `RestartRobot`), as the app's restart that
   pushes first. Each plan retargets the open pull request of each branch it sends out of a virtual branch to the
   baseline first (D3a; a refusal of GitHub is a warning, and a push the remote then refuses leaves the retarget done),
   leases each ref on the remote head the sync saw (`ExpectRemote::OfSession`; `--expect-remote` names the lease of its
   one branch) and holds what the rules of the app hold: a branch that stays local, a Safe Push that runs on it or on a
   branch or whole stack that lands its commits ("Robot span"; best effort: off Patronus, without a token or an answer,
   nothing is held), a merged Safe Push that landed it whole, a build the sync did not make.
2. What each intent covers does what the rule says (`push_refusals.rs`: `domain_policy::push::push_plan` over
   `derive::with_push_states`, `derive::alone_push_of`, `stack_branch_along` for the stack branch of a root), and where
   the app's push leaves a covered branch out to its row, `brd push` refuses the whole push before anything is sent: a
   branch the sync didn't build (`push_refused`), one a running Safe Push holds (`robot_running`, naming the branch
   the push moves or the commits the robot lands, with `brd robot` and, of its own robot, `--restart-running`), one
   whose push drops remote commits it lacks without `--force` (`push_refused` with its remote status, an ancestor taken
   along too, `--alone` the way out), a named parked branch (`parked`). A branch merged Safe Pushes landed whole and,
   with `--all` or `--with-children`, a parked one are left out (`skipped`), the push refused as `landed` or `parked`
   only when nothing else is left; an ancestor taken along that is held, landed or on the remote as it is stays as it
   is. A branch the remote has as it is (a branch only rebuilt on a newer baseline too, then with `older_base: true`) is
   listed `up_to_date`, nothing of it pushed; `--rebased` pushes such a branch, as Push Rebased Branch does. The stack branch of a named root goes with `--with-children` once it is on the remote or the pull
   request of the whole stack is open, only when the sync built it and the remote lacks it, and only to `origin`, which
   its remote status compares with ("Stack branch"); one that drops remote commits only with `--force`, as its push
   alone; one left out is a `stack_warnings` line.
3. One `git push --porcelain --atomic --force-with-lease=refs/heads/<b>:<lease>… <remote> <commit>:refs/heads/<b>…`
   of the frozen commits through `sync_core::push::PreparedPush::push_leased`, the one leased push of the app's push
   too (below; `push_lease::push_refs` underneath: exit 1, a rejected ref, still prints the porcelain report). Atomic:
   a stack is pushed whole or not at all. With `--remote` other than `origin`, which the sync compares with, `brd push`
   computes the remote status of the branches the sync built against that remote's remote-tracking refs (one
   `for-each-ref` of all of them, then `RemoteStatusMemo` on the tips the sync left and its baseline commit: 0 to 5
   processes per branch, none for commits the object cache has a status of, and one `reflog` for the push times of all
   of them) and puts them into its session before the plans, so the plans, the refusals and the leases are about that
   remote. A `--remote` that is not one of the remotes the sync listed (`git remote`) is `no_remote`: a URL has no
   remote-tracking refs.
4. A rejection fetches every branch of the push (`fetch_remote_branches`, in `push_leased`) and computes their remote
   statuses (`compute_remote_statuses`). When each remote that moved has no commits its branch lacks and the branch
   has work for it (`RemoteStatusUpdate::pushes_again`, the rule of the app's push), the push goes again at
   once, once, leased on the fetched heads, the same commits (`operations::push::send`, `PreparedPush::over_moved`;
   with `--expect-remote` too, as the app's Force Push), and each such branch is `pushed_over`: one more `git push`.
   Otherwise, or when the remote moved again, it lists the ones whose fetched head is not their lease in
   `lease_rejected` (`head`, `behind`, `dropped_commits`); a branch refused as behind is listed the same way. The agent
   shows what a push drops and, once the user approves, pushes with `--force --expect-remote <head>`. When every lease
   held, the remote refused for another reason (a hook, a protected branch, a pack too large): `push_refused` with what
   git said of each ref and what the remote said why (`PushRefsReport::messages`). A refusal of a remote that failed for
   a moment (`transient_refusal`, below) goes again first. A dry run that the remote would
   reject fetches nothing, so it can't tell which lease failed.
5. After the push, the restarts on the pushed commits, then the ready `gh pr create` of each branch it pushed or listed
   up to date, into the baseline, with the texts of its issues (one YouTrack read).

Code: `crates/bd-remote/src/push_command.rs`, `crates/bd-remote/src/push_refusals.rs`, `crates/operations/src/push.rs`,
`crates/operations/src/land_execute.rs`, `crates/sync-core/src/push.rs`, `crates/sync-core/src/push_lease.rs`,
`crates/git-ops/src/remote_command.rs`.

#### Agent Safe Push (`brd safe-push`)

`brd safe-push` syncs without the repository lock, as `brd sync`; the reads of the remote, the trial and the check
against the target take none either, keeping no other `brd` writer waiting, and a start runs through the engine as the
app's does ("Push and land": the witness, the lock only for the full witness and the freeze, then the effects,
`safe_push_run.rs`), recorded first in the operations registry of the
repository: while the app or another `brd` runs a start or a push of what it lands, it is `busy` (exit 3) with that
operation's id, and the other way round ("Operations registry"). A rewrite of another session between the sync and the
witness changes the plan: `plan_changed` (exit 3), nothing done; `--dry-run` stops after the plan. A stacked
branch lands with its ancestors in one robot ([Landing](landing.md)): the push takes the ancestors with work for the
remote along, and the robot starts on the branch's virtual branch, which carries their commits (`lands`). A parked
branch, one built on a parked branch and a whole stack with a parked member are refused as `parked` right after the
sync, before anything is asked of Patronus.

0. Before the sync, the fetch of the target for the target conflict check (below, "Target conflict check"): a fetch
   never runs under the lock. It fetches the upstream of the baseline of the command (`RepoContext::baseline`: one
   `for-each-ref` with HEAD's branch and the remotes, `fetch_target` of a known `Baseline`). The sync after it takes
   the remotes; HEAD's branch does not outlive the fetch (`RepoContext::over_network`), and its guards read it again
   (one `symbolic-ref`). A HEAD switched during the fetch to a branch of another baseline leaves that
   baseline unfetched: the check counts the fetch only for the upstream the sync read (`TargetFetch::error_for`); for
   another it is a failed fetch (`fetched: false`, the message names the upstream fetched).
   `--create-pull-request` starts no robot and fetches nothing.
1. The Space repository from the push URL of `origin` (`RepoContext::origin_url`, of the remotes the sync took, which
   the push and the GitHub repository share), the target branch the sync found (`SyncReport::target_branch`: the branch
   the baseline tracks on origin or on the remote that fetches from the GitHub repository of the branches,
   `target_branch_of` of the URLs of `remote -v` and `SyncReport::github`: no process), the stack and the tips from the
   sync's report, as for `brd push`. The app's start takes the same target from the table of its session
   (`BranchTable::target_branch`), no git of its own.
2. The facts of the remote are read as the app's session reads them, through its one reader
   (`remote_facts::service_sources::ServiceFactSources` over `bd_core::services::BdServices`, which answers the Space
   and GitHub repositories and the target from step 1, so a read runs no git of its own) into a one-shot session of
   the sync's table (`repository_model::one_shot::OneShot`): what a start needs (`operations::needs`) side by side, one
   request per fact (`operations::facts::fill`): the robots of the user (one list, kept for `brd status`), the pull
   requests (one search), the merge profiles of the target (one `start-supported`), then the details of the last robot
   of the subject when the list names no profile (its profile is the default), with `--dry-run` the problems of its
   failed robot; then what the first decision waits for (`operations::needs::waits`): the review readiness of the
   subject and the rules of the target. The Patronus view of the table over the robots derives on brd's thread, as the
   session's host derives it; the landing needs of a branch are its landing gate's (below). No read runs under the
   lock.
   For the code-owner pre-check of a Safe Push, one `git log -z ^<baseline> <tip>` for the commits, their paths from
   the object cache (one `diff-tree --stdin` for the misses) (`remote_facts::review_readiness`, shared with the app's
   start of a Safe Push); the files of each reviewer group are the ones Patronus names, nothing reads the `OWNERSHIP`
   files for them.
   The dangling references of the branch and its ancestors come from a trial check on the sync's report
   (`session_of_sync`, `CheckSession::of_sync`): no guards, HEAD, config, stores or baseline are read again, only the
   commits ahead of the baseline with the mapping notes the sync wrote (one `log`, so the trial reuses the virtual
   commits) and the branch tips under the prefix (one `for-each-ref`). Only the branch and the branches it is built on
   are built (`CheckSession::check_landing`), every branch only for a whole stack that forks; the landing gate (below,
   "Landing gate") reads the missing declarations in the same session. With `--dry-run`, the
   trial build of a stacked
   branch alone (`alone`, `stack_independence`) runs in the same session: its build and, for the names it uses, the
   changes of the commits; a start runs no trial.
   The target conflict check replays the tip of the branch (or of the stack branch) onto the baseline commit that the
   sync read after the fetch (`check_target`, one `replay` when it applies).
   A Safe Push that pushes new commits into the pull request the robot starts from, which someone approved, asks
   GitHub for the rules of the target: one `GET rules/branches/<target>` (`remote_facts::branch_rules::read_branch_rules`,
   the function the app's sessions read the rules of the approved bases with), HTTP, no process. Rules that dismiss stale reviews on push refuse
   the start where the approvals count (`push_dismisses_approvals`), and rules GitHub doesn't answer refuse it as
   `rules_unknown` (`--allow-unknown-rules`), never "keeps the approvals" (`rules_check`).
3. Then the run of the engine ("Push and land"): the plan prepared again on the same one-shot session, the witness
   of its refs (one `for-each-ref` before the lock, one under it, which freezes the push), the retargets, the cancel,
   the push of the branches the plan pushes in one leased atomic push, the late witness of the pushed branches (one
   `for-each-ref`), and the start; `brd` looks for the robot of a comment once, right after the bot accepted, and
   tells a comment it didn't answer within the minute as `reply: pending`.
   With `--whole-stack` the robot starts from the stack branch of the root (a straight chain: from its leaf, as
   above). Everything about it comes from the sync's report: its state, tip and remote status (`StackBranchUpdate`),
   the robots of the stack and of its branches, the pull request text from the descriptions the sync read
   (`stack_pull_request.rs`). The push is one `push_leased` of the stack branch alone, leased on the remote head the
   witness froze; the branches of the stack are not pushed. The pre-check reads the stack branch's commits as a
   branch's (`log`, `diff-tree`), and the dangling references take the members as the branches built.
4. `--create-pull-request` opens the pull request with the text of the draft `brd push` prints
   (`remote_facts::pull_request_text`): the `brd describe` text, else the text of the branch's commits and of the branches
   it is built on, from the sync's report, no git. The app's "Create pull request" dialog writes it before its push,
   from the local branch the push sends: one `config`, and without a description one
   `git log --reverse --format=%D%x1f%s%x1f%b%x1e --decorate-refs=refs/heads/<ancestor>… refs/remotes/origin/<base>..refs/heads/<branch>`,
   whose decorations, the tips of the branches it is built on, split their commits from the branch's own
   (`read_new_pull_request`). The summaries of the issues come from YouTrack over HTTP, only for a key whose link of
   `.idea/vcs.xml` is an issue page of the YouTrack signed in to, within 3 s for all keys: the app renews its token as
   for the popovers, `brd` only reads it (`YouTrackService::without_renewal`), because a renewal rotates the refresh
   token the app keeps. GitHub is asked over HTTP, never by git: `GET /user`, `POST pulls`, then the assignee and
   the reviewers; right after a push (`wait_for_mirror`) a `POST pulls` refused for a head or a base GitHub doesn't
   have yet (a Space mirror copies a pushed branch a moment later) is asked again every 2 s for 30 s. The app's dialog
   of the whole stack ("Create Pull Request of the Stack…") takes its text from `read_new_stack_pull_request`: one
   `config` for the descriptions of the stack branch and its members, the subjects as the rows show them, no `log`
   (`stack_pull_request_text`); its Create pushes the stack branch alone (its push step, "Push and land"), then creates the
   pull request of its head.

Code: `crates/bd-remote/src/safe_push_command.rs`, `crates/bd-remote/src/safe_push_run.rs`, `crates/remote-facts/src/review_readiness.rs`,
`crates/remote-facts/src/branch_rules.rs`, `crates/remote-facts/src/patronus_review.rs`, `crates/sync-core/src/patronus_start.rs`,
`crates/remote-facts/src/stack_pull_request.rs`.

#### Target conflict check

A sync builds each virtual branch on the base of the checked out branch: the parent of the oldest commit ahead of the
baseline, not the tip of the baseline. A fetch of the baseline (by Branch Deck or by any `git fetch`) moves the
baseline, but the branches stay on the old base until Update Project moves the checked out branch. Patronus rebases
the branch onto the newest target before any check (`REBASE_AUTOSQUASH`), and a conflict fails the robot at once:
"Rebase … onto master is impossible". The target of a monorepo moves every minute, so the check runs at each start,
of `brd safe-push` and of the app (`sync_core::target_conflict`, one core for both).

1. The fetch of the target's remote branch only (`fetch_target`, through `fetch_baseline_core`, as Update Project
   fetches it): `symbolic-ref`, `remote` and one `for-each-ref` for the baseline and its upstream (`read_baseline`;
   `brd` passes the `Baseline` of its command, whose remotes its sync takes, so only the listing is
   the check's), then one `fetch`. Never under the repository lock. A failed fetch is no error: the check uses the last fetched tip, and the
   result says why the fetch failed (`fetch_error`). A fetch of the upstream of another baseline than the one the check
   replays onto (HEAD switched while it ran) is such a failed fetch (`TargetFetch::error_for`).
2. The replay of what the robot lands onto the target tip, as a plain `git rebase` replays it, with no resolution by
   words, because Patronus can't resolve by words (`git_ops::trial_rebase`): one `git replay --onto=<target>
   <tip> ^<target>`, objects only, never a ref. The app's start takes the tip from the table of its session and the
   target tip from one `rev-parse` after the fetch (`operations::land_session`); `brd safe-push` has them from the sync.
3. Only on a conflict: the commits of the range (one `log`), the first conflicting commit by a binary search over the
   prefixes, each probe from the longest clean prefix (⌈log₂ n⌉ `replay`, `first_conflict`), its files from one
   `merge-tree --write-tree --name-only -z` onto
   the longest clean prefix, the base (one `merge-base`), and the commits of the target after the base that change
   the files (one `log --literal-pathspecs … -- <files>`, the newest 10).

A conflict refuses the start before its first effect (`Reason::TargetConflict` of the plan, the commit and its files in
`ErrorDetails::Conflict`): `target_conflict` (exit 4) in `brd`, the error toast "Cannot start the Safe Push of auth"
with Update Project in the app; nothing is pushed or started. Update Project resolves the conflict locally (a resolve
session), and the next start replays cleanly. A replay that fails for another reason holds nothing back (`NotRun`, a
`StartNote` of the outcome the toast says), and neither does a failed fetch (`TargetFetchFailed`). The E2E server runs
the same check, its fetch from the remote of the template (`.git/upstream.git`). The check replays a
`fixup!` commit as a commit of its own, but `REBASE_AUTOSQUASH` folds it into its target first. In a rare case the fold
removes the conflict (the fixup undoes the conflicting change); then the check refuses a start that Patronus would
take. `brd fold` (Squash Fixups in the app) before the start removes the difference.

Code: `crates/sync-core/src/target_conflict.rs`, `crates/git-ops/src/trial_rebase.rs`, `crates/operations/src/land_session.rs`.

#### Review head

The branches of a shown review, a review after landing ([Landing](landing.md#show-a-review-after-landing)), are
remote only: `{prefix}/review/<branch>/head`, the commit a Safe Push lands, and `{prefix}/review/<branch>/base`, its
fork point on the target, which its pull request goes into, so it never lands (`BranchKind::Review`). No sync reads or
writes them: the listing of the branches of a sync and its inputs leave `refs/remotes/<remote>/<prefix>/review/` out
(`--exclude`), and no local branch exists. One core writes them, `sync_core::review_head`, from the effects of the engine
(`PlannedEffect::PushReview`, `ExtendReview`, `DeleteReview`, `DeleteReviewAt`, of `operations::land_execute` and
`operations::shown`); no
repository lock, as they are no ref of the repository and every write is leased on the remote (the extend writes
objects and the temporary refs of `fast-import`, of a commit that took files and of signing, deleted after the replay
and after the push):

1. Push (`push_review`): one `ls-remote --exit-code origin` of both (exit 2: none), one `merge-base` of the commit and
   the remote-tracking ref of the target (the fork point), then one `push --porcelain --atomic` of the ones that are not
   where they go, each `--force-with-lease` on what `ls-remote` saw (empty: it must not exist), so both are created or
   moved all or nothing; nothing to move pushes nothing. The start of a Safe Push with `--request-review` pushes them at
   the commit the robot takes, and so does every Safe Push of a branch marked ahead of time (its own, a child's, the
   whole stack's: one push per marked branch it lands, before the start); the mark itself (`Intent::MarkShownReview`)
   pushes them at the tip of the branch; the open after the landing moves them to what landed (the commit the robot
   took, a restart may have taken a newer one; the head of the merged pull request; the tip of the branch the baseline
   has whole), none when the head is there already. A repeat of the same push is `[up to date]`, exit 0.
2. Extend (`extend_review`), once the Safe Push of a fix of the branch merged: one `ls-remote` of the head and base (the
   lease, the commit it goes onto, and the review base; no head: the review was closed, an error), one
   `cat-file --batch-check` of the head, the base (when present), and the source revisions of the fixes (a head or base
   the repository lacks is fetched by its branch in one `fetch --no-write-fetch-head --refmap= origin ...`, objects
   only; a source it lacks is an error), then `git_ops::fix_replay` pre-filters each fix before running `git replay`:
   one `rev-list --reverse <source> ^<remote-tracking ref of the target> ^<tip>` walks the candidate commits (empty, e.g.
   `source` is already an ancestor of `<tip>`, skips the source immediately); once per call, `base..onto` (falling back
   to `onto ^<target>` when `base` is absent) is walked to collect the review head's `CommitKey`s and commit IDs.
   Candidates whose `CommitKey` is already on the head are dropped; if any survive and the head is non-empty, patch IDs
   are computed lazily via `landed_pairing::patch_ids` (`PatchContext::Default`, `PatchIdMode::Stable`: one `diff-tree`
   + one `patch-id`) and candidates whose patch ID is already on the head are dropped. If nothing survives, the source
   is a no-op and pushes nothing. Otherwise only the surviving commits are replayed in contiguous runs onto `<tip>` via
   `git replay --ref-action=print`, writing objects only, and applied commits are added to the head sets for subsequent
   sources. Exit 1, a conflict, replays that surviving run commit by commit: one lazy `rev-list` of the commits of the
   target past the head by the authors of the fix (`ids_by_key`), then a binary search of replays finds the commit `c`
   that conflicts (`first_conflict`). Its landed commit `u` is the one of the target with its identity (`CommitKey`: the
   author email, the author time, the subject without the prefix); one `merge-tree --write-tree -z --merge-base=<c>^
   <tip> <c>` names what git cannot merge (the stages and the paths of its `CONFLICT` messages, so the `<path>~<side>`
   copies of a file/directory conflict too), one `cat-file --batch-check` reads `u:<path>` of each, and one
   `fast-import` (`write_edited_commit`, the author and the message of `c`, the committer of one `var
   GIT_COMMITTER_IDENT`, unsigned) writes the tree of the merge with each such path as `u` has it, or deleted where `u`
   lacks it: the review shows the file as master has it after the fix, so its diff shows what master changed in it since
   the review too, which the comment of the fix says with the files. One that changes nothing then is dropped, and the
   rest of the surviving commits go on without ever replaying skipped commits. A `c` with no `u` (an autosquash folded
   it, a reword renamed it) or a path that is not UTF-8 leaves that fix out, the head where the fix found it, and the
   next fixes go on from there; as `u` may have landed after the last fetch, the target is fetched then
   (`fetch_baseline`) and the fixes replayed once more. One `update-ref` deletes the temporary refs of the commits
   written, also on a failure. With `commit.gpgsign` the new commits are signed (`sign_range`: `rev-list`, `cat-file`,
   `fast-import`), then one `push --atomic` of the head leased on what `ls-remote` saw. The base stays: the fork point
   of the first landing. Its caller then waits until GitHub shows the head at the new commit (`wait_for_branch_at`, `GET
   branches/<name>` every 2 s for 30 s: a Space mirror copies the push a moment later) before it asks the reviewers
   again.
3. Delete (`delete_review`): one `ls-remote` of both, then one atomic push of a leased delete (`:refs/heads/<name>`) of
   each the remote has, on its tip: a leased delete of a ref that is gone is `[rejected] (stale info)`, which fails the
   whole atomic push. None left is done, without a push.
4. Delete of a review closed elsewhere (`delete_review_at`), once a review was closed on GitHub, not by Branch Deck: the
   listing of the pull requests asks the user's shown reviews closed in the last 7 days too, a search of its own in the
   same query (`closed`, `@include(if: $withClosed)`: at the open of the session, then once an hour,
   `domain_policy::refresh::closed_shown_due`), with the tips their pull requests ended at (`headRefOid`,
   `baseRefOid`) and what GitHub has of their branches (`headRef`, `baseRef`). An hour after the close, while no open
   shown review of the branch is listed, the session tells it (`domain_policy::shown::closed_elsewhere`) and the page
   asks `Intent::DeleteClosedShownReview`: one `ls-remote` of both, then one atomic push of a delete of each the remote
   still has at the tip of the closed pull request, leased on it; a branch gone or moved since (a newer review of the
   branch took the names) stays, and none left is done without a push. `brd close-review` of a review closed on
   GitHub runs the same plan. An open of a review whose base GitHub lacks (`baseRef` null: reopened after its branches
   were deleted, of which GitHub restores only the head) pushes both again first (`push_review` at its head).

A Space origin mirrors both to GitHub; the creation of the pull request asks again while GitHub lacks them
(`wait_for_mirror`). Process budgets: push one `ls-remote`, one `merge-base`, one `push`; delete one `ls-remote`, one
`push` (`a_push_and_a_delete_of_a_shown_review`), the delete of one closed elsewhere the same, no `push` when nothing
is left at its tips (`a_delete_of_a_shown_review_closed_elsewhere`); extend one `ls-remote`, one `cat-file`, two
`rev-list`s (`source ^target ^tip` and `base..onto`), one `diff-tree`, one `patch-id`, one `replay` per fix, one `push`,
a repeat drops the fix by `CommitKey` before `patch-id` or `replay` with only `ls-remote`, `cat-file`, and two
`rev-list`s, no `push` (`an_extend_of_a_shown_review_by_a_fix_that_landed`); of a fix that conflicts and one that
applies after it besides the pre-filter (`rev-list` per source + `base..onto`, `diff-tree` + `patch-id` per source) one
`rev-list` of the target by author, and of the commit that conflicts one `merge-tree`, two `cat-file`, one `var`, one
`fast-import` and one `update-ref`, a repeat drops both fixes by `CommitKey` with only `ls-remote`, `cat-file`, and
three `rev-list`s (`an_extend_of_a_shown_review_by_a_fix_that_conflicts`). At the level of `brd`, after its sync:
the start adds the push of the review to the Safe Push start, the open its `ls-remote` and `merge-base`, the extend its
processes and `config` (`commit.gpgsign`), the close its `ls-remote` and push (`a_review_after_landing` of
`crates/bd-cli/src/process_budget_test.rs`).

Code: `crates/sync-core/src/review_head.rs`, `crates/git-ops/src/fix_replay.rs`, `crates/operations/src/shown.rs`.

#### Push into the baseline

Where the repository lands by a push (`branchdeck.landing=push`, [Landing Routes](../../openspec/specs/branch/landing-routes/spec.md#push-to-master)),
a start (`Intent::Land`, the app's and `brd land`'s) pushes the copy the sync built of its subject into the branch of
the baseline on its remote: the tip of the virtual branch of a piece (the branch with what it is built on), of a whole
stack its stack branch, only one the sync `Built`. The plan is the app's start (`domain_policy::land_direct`, the tail of
`land::decide` for the route), its effect `PlannedEffect::PushBaseline`, which names the remote of the baseline
(`origin` of `origin/master`, `LandingRemote::remote` of the listing of the sync) and its branch there; the run is the
frame of every start (`operations::land_execute`):

1. Before the lock: the cheap witness. The plan witnesses the tip of the copy, the remote-tracking ref of the baseline
   at the commit the copies were built on (`upstream_head` of the update check of the sync), and the checked out branch
   at the HEAD the sync grouped, which holds the originals: an amend or a fetch after the sync is `plan_changed`, and
   the old copy never lands. The route itself is in the fingerprint (`Witness::route`): a setting changed between the
   click and the run is `plan_changed` too. No check against the newest target runs: a target that moved refuses the
   push.
2. Under the repository lock: the full witness, one `for-each-ref`; nothing else.
3. After the lock: `sync_core::baseline_push::push_baseline`, through the policy of every remote git
   (`execute_remote_command_with_progress_configured`): the upstream of the baseline (`resolve_baseline_upstream`:
   `remote`, `symbolic-ref`, `for-each-ref`; one that is no longer the remote and the branch the plan named pushes
   nothing), the size check of what it adds (`check_push_size`, one `log`, one
   `cat-file`), the first push URL of its remote (`remote get-url --push`, with `pushurl` and `pushInsteadOf`), then
   `git -c remote.<r>.url= -c remote.<r>.pushurl= push --progress --porcelain --end-of-options <url> <tip>:refs/heads/<target>`.
   - No `+` and no lease: a commit that is no fast-forward the server refuses whole, atomically.
   - By the URL, not by the remote's name: a push to a named remote would move its remote-tracking ref. Git takes the
     configured remote whose `url` or `pushurl` equals the URL all the same (git 2.56), so the push clears both of that
     remote for itself (an empty value resets the list); Git itself moves no tracking ref. After a successful fast-forward
     `move_tracking_ref_after_push` moves `refs/remotes/<remote>/<target>` locally by one CAS `RefTransaction`, from the
     witnessed old tip to the pushed tip, under `fetch.lock`, with reflog message `branch-deck: baseline push`. If a
     fetch already changed the ref, the CAS does nothing. A pre-push hook sees the URL as both its arguments; a second
     push URL, `remote.<name>.receivepack` and `remote.<name>.proxy` play no part.
   - The report of the ref comes from `--porcelain`, the server's words from its `remote:` lines.

What it answers:

- Taken (`*`, ` `; `=` when the target was at it already): the copies it landed go into the session, each branch of
  `lands` at its tip and the subject at the pushed tip (`Sessions::tell_baseline_push`, `BaselinePushes::landed`), so
  `landed_state` says "Landed in origin/master" before any fetch shows it and a second click pushes nothing. After a
  successful fast-forward, the tracking ref already names the pushed tip; Update Project therefore runs without a fetch
  inside the same operation (`engine::execute_land`, `domain_policy::land_direct::update_after`), with the target ref
  held until its sync ends. Its replay drops the originals whose copies landed: their changes are in the new baseline,
  so they become empty (`git replay`, "Update project"). The start's `Done` goes to the caller first, then Update
  Project's progress and outcome on the same channel; the journal keeps one operation. `brd land` updates nothing: it
  names `brd update`.
- `[rejected] (fetch first)` or `(non-fast-forward)`: the target moved since the copy was built on it. The start fetches
  the baseline (`fetch_baseline`, which joins a fetch of any process that runs), asks a sync, and fails as
  `baseline_moved`; no push goes again by itself. The copies are built on the fork point of the checked out branch, not
  on the tip of the baseline, so only an update onto the moved target builds them anew: the engine runs Update Project
  after it as after a push that landed (`update_after`), and the step offers the push of the new copy; `brd land` names
  `brd update`.
- Any other refusal (`[remote rejected]`: a hook, a protected branch): `baseline_refused` with the server's words, which
  go into the session (`BaselinePushes::refused`): the gate of the route asks about them before the next push
  (`Reason::BaselineRefusedPush`), and a push that lands forgets them.
- Over the size limit: `push_too_large`, nothing sent.

The start reserves the remote-tracking ref of the target on the remote its plan names (`Resource::Ref`,
`refs/remotes/<remote>/<target>`): two landings into it wait for each other in the process, and the first holds it
through Update Project and its sync; a fetch of it waits for that whole cycle. Across processes the record of the other
one makes it `busy`.

Code: `crates/sync-core/src/baseline_push.rs`, `crates/operations/src/land_execute.rs` (`Run::push_baseline`),
`crates/operations/src/engine.rs` (`execute_land`), `crates/domain-policy/src/land_direct.rs`,
`crates/bd-remote/src/land_command.rs`. Budget: `a_push_into_the_baseline` (`crates/sync-core/src/process_budget_test.rs`).

#### Landing gate

git merges a branch that uses a name only another branch adds, and the robot's build fails, as the robots of
2026-10-17 (an override of an overload of another branch) and 2026-10-21 (`StillEncoding`, `Stills` and
`Manifest.stills` of `stills-codec`, used by `lane-run`) failed. So every start of a Safe Push or a Dry Run, of
`brd safe-push` and of the app, asks one core first (`trial_check::landing_gate`, `check_landing_gate` of a
`domain_types::landing::Subject`: a branch, or the whole stack of a root): a trial check of what lands, the branch and
the branches it is built on (`CheckSession::check_landing`), every branch for a whole stack, then

- the dangling references a commit proves (`dangling_references`), and
- with `branchdeck.symbols on`, the missing declarations (`missing_declarations`): the edges by symbols from a commit
  of what lands to a commit outside it, which no merged Safe Push landed (the commits the view names landed,
  `landed_commits`, on the robots of the session, never the page's; a gate of a whole stack that can't run holds
  nothing back, and the outcome says "Not checked whether …", `StartNote::LandingNotChecked`). An edge to a
  branch of the landing stack is none, a sibling's of a whole stack that forks too: one robot lands both.

The result is typed (`LandingRefusal`, with `LandingFix`: the restack of the root of what lands onto the branch that
adds the name; where that branch is built on what lands, a restack would close a cycle, so the start of that branch
or of the whole stack, which lands both; the move of an unassigned commit), and the overrides are the user's (`LandingAllowances`: `--allow-dangling`, `--allow-missing`, Start
Anyway). It writes objects only, never a ref: the symbol graph costs one `log --raw` of the commit changes and one
`cat-file --batch` of the source blobs whose summaries the cache lacks, once per session. `brd safe-push` runs it in the
session of its dangling references (`session_of_sync`, no second `log` of the commits); the app opens a session of the
current grouping (`CheckSession::open`, through the object cache of the repository) for the start of a whole stack,
on its own thread before the effects (`operations::land_session`); the start of a branch takes the landing needs of
the session (below), computed by the same rule after its sync, so a start runs no trial of its own (C2). The plan of
a start carries the refusals as blockers (`Reason::LandingRefused`); `execute` refuses before any effect
(`missing_declaration`, `dangling_reference`, every refusal with its fix in `ErrorDetails::Landing`), so no surface
starts past it. The E2E server runs the same core without the object cache.

A copy that holds a generated file the words merged in a conflict of its sync is no refusal of the gate: it builds as
text, and only the user knows whether its generator would write it so. So every start confirms it, on every route (a
robot of Patronus, a Dry Run, a push into the target, a merge of the pull request; `domain_policy::land::decide` adds
it after the decision of the route): one `Confirmation::Regenerate` of the branch, whose facts hold the merges of the
branches it is built on, or of the whole stack, whose stack branch holds them (`BranchSubject::regenerate`,
`StackSubject::regenerate`, from `BranchTable`). The popover names the file, why it is generated and the commit the copy
lacks, and Start Anyway accepts it; `brd safe-push` and `brd land` refuse it as `generated_merged_by_words` (exit 4,
`crates/bd-remote/src/regenerate_refusal.rs`) unless `--allow-generated-merged-by-words`
(`LandingAllowances::allow_generated_merged_by_words`), and `brd push` before its push, `--force` too.

The same rule answers before any start, for every branch (`landing_needs`, the landing needs of the
[session](#session-facts)): one trial check of every branch (`CheckSession::check`, the dangling references
of all of them), one search of the missing declarations, and per branch the refusals its start would get, filtered by
the one predicate of the gate (`refuses`: a use by a commit of what lands of a name a commit outside it adds, which
no merged Safe Push landed). The types are of `domain_types::landing` (`LandingRefusal`, `LandingFix`, `StackCommit`); a
dangling reference carries its fix too (the restack onto the branch of the commit that changes the use, or the start
of a cycle), and a refusal the running Safe Push that lands the branch it needs (`landing_in`,
`domain_policy::landing_needs::name_landing_robots`, from the holds and spans of the view). The session of the
repository computes it as a fact after a sync (`landing_needs_of` through its host, a session of the current grouping
through the object cache, [Session facts](#session-facts)), keyed by its inputs: the baseline, the tips of the
table and the landed commits; while they stay, nothing is computed again. On the synced
`util`/`flow`/`flow/ui` fixture it costs what a `brd check` of the synced branches costs, no `merge-tree` and no
`fast-import` (the copies of the sync are reused), and one `cat-file --batch` of the [footprint](#landing-footprint):
`cat-file` 5, `config` 1, `for-each-ref` 1, `log` 6, `remote` 1, `rev-parse` 2; with the object cache it filled and the
footprint remembered `cat-file` 2 and `log` 4 (`the_landing_needs_of_every_branch`). `brd status` runs it on Space in
its own session.

Code: `crates/trial-check/src/landing_gate.rs`, `crates/domain-types/src/landing.rs`,
`crates/trial-check/src/missing_declarations.rs`, `crates/bd-remote/src/safe_push_command.rs`,
`crates/operations/src/land_session.rs`, `src/presenters/landing.ts`; the landing needs `crates/repository-model/src/facts.rs`,
`crates/repository-model/src/runtime.rs`, `crates/bd-remote/src/status.rs`.

#### Landing footprint

The price of landing two pieces in one robot (`domain_policy::landing_plan`, [Landing plan](landing.md#landing-plan)) is
what the changes of each branch start and touch where they land: the required checks of Patronus their paths start and
the code owners of their paths, as the tree of the baseline has them. A check runs once any path of what lands starts it,
so the checks of a robot that lands two branches are the union of theirs, and so are the owners: the footprint of each
branch is enough (`domain_types::landing::LandingFootprints`).

The landing needs compute it in their own `CheckSession` (`trial_check::footprint::landing_footprints`, called by
`landing_needs`), so no surface reads git for it: the paths of each branch are those its commits change
(`CheckSession::commit_diffs`, which the check read already, from the object cache), an unassigned commit of no
branch. The `OWNERSHIP` files of their directories and `.patronus/config.yaml` of the baseline commit come from one
`cat-file --batch` (`git_ops::ownership::read_ownership_with_files`), remembered in the process by the baseline commit
and the paths, so a sync that moves neither starts no process for it (`the_landing_needs_of_every_branch`); the checks
are parsed once per blob of the config: only its `checks` block (`commit_rules::checks`: `configurationId`, `name`,
`optional`, `executeOnChanges`), whose rules match as Patronus matches them (the `IgnoreNode` of jgit over the full path
of a file: the last rule that matches decides, `!` negates, a name matches at any depth, `**`, `*`, `?`, `[…]`). On the
IntelliJ monorepo any path of `plugins/editor/**` starts the seven required checks its own test of the config names
(`the config test of the monorepo`). It fails open: a baseline without the config, one whose `checks` do not parse, or a
read that fails leaves the checks (or the owners) unknown with the reason, never an error of the needs. A check of a
group counts as the others, as that test counts them: the price names what may run.

Code: `crates/trial-check/src/footprint.rs`, `crates/commit-rules/src/checks.rs`, `crates/git-ops/src/ownership.rs`.

#### Robot restart and cancel

The start of a Safe Push or a Dry Run, the restart and the cancel of a robot are operations of the engine
([Push and land](#push-and-land)): the page asks `prepare` of the intent (`RestartRobot`, `CancelRobot`) and runs the
plan with `execute`, from every surface that offers them (the robot menu, its details, the robots indicator, a toast,
the hold of a push); the plan is decided again by `execute` before its first effect over the facts of the session,
never the page's (`operations::robot`):

1. A restart is the restart the view offers (`PatronusView.restarts`, `domain_policy::holds::restart_action`), refused
   by what the view refuses it by (`domain_policy::land::restart_refusal`: a parked subject first, a branch the sync did
   not build for a restart that pushes it, then a start of its subject that the robot itself does not refuse, then
   merged Safe Pushes that landed it whole), in the words of `start_refusal_text` ("Nothing was restarted: …"). A robot
   of a temporary ref, a running one on the commit of its branch no required check of which failed, a merged one have
   no plan.
2. A plain restart (the remote has the branch) moves and leases no ref: no witness read, no lock, the restart through
   the API, the new robot into the session; of a running robot a failed required check dooms, the cancel first
   (`[CancelRobot, RestartRobot]`): Patronus restarts a canceling robot, never a running one. The running robots that
   are failing are an input of the Patronus view (`PatronusOf.failing`, hashed by `patronus_inputs`), so their answer
   derives the restarts again. A restart of a branch with work its remote lacks pushes first, as a start
   pushes (`land_execute::run_planned`): the retarget of its pull request out of a virtual branch, the cancel of the
   running robot (the push into its branch would fail it at the end), the lock only for the witness and the freeze,
   the push after it, then the restart, skipped (`plan_changed`) when the pushed branch moved since. A push that drops
   commits of the remote the branch lacks refuses the restart (`DropsRemote`): the push button asks first.
3. A cancel cancels whatever the robot does by then: one that finished as the facts of the session say, or as its
   status says since (one request), is answered as it ended (`already_finished`), nothing canceled; the cancel of the
   robot a start or a restart replaces is the same (`robot::cancel`).

The robots each decides on are the session's, asked no list of its own; every robot it restarted or canceled goes into
the session, so every window shows it at once. A restart and a cancel hold their robot (`Resource::Robot`): a second
click of the same joins it, a cancel during a restart waits for it; a restart holds what its robot lands and the ref
of its push too, and the base of the pull request it retargets first, from its admission, also while the session
refuses it then (a reason of the failure still to come from Patronus), as an operation it waits for may lift that, and
its plan once admitted runs only on what it holds (`engine::Holding::cover`, [Running
Operations](operations.md#conflicts), point 5): a Safe Push of its branch waits for it, so Patronus never runs two robots
of the branch. The push of a branch alone that restarts its Safe Push (`Push::restart_running`, the toast of a
remote that moved under a restart) is a plan of the same effects: the cancel, the push, the restart.

Code: `crates/operations/src/robot.rs`, `crates/operations/src/land_execute.rs`, `src/lib/robot-run.ts`,
`src/presenters/actions.ts` (`getRobotActionItems`).

#### Agent robot status (`brd robot`)

Read-only, without the repository lock and without a sync: `brd robot` reads the branches as the last sync left them.

1. The grouping of the commits ahead of the baseline (`read_grouping`, as `brd status`): the baseline and the parent of
   a stacked branch (`placements[..].effective_base`), and from the same listing the local and the pushed tips of the
   branches under the prefix (`BranchGrouping::listed`, `remote_tips`), which a robot of a temporary ref (the IDE, the
   Safe Push CLI) is matched by (`domain_policy::robot_match::RobotIndex`).
2. The Space repository comes from the push URL of `origin` (`RepoContext::origin_url`, of the remotes the grouping
   listed with: one `remote -v`).
3. For a failed or failing robot, the [robot commit map](../../openspec/specs/branch/safe-push-failure-prompt/spec.md#the-commit-map) and one `symbolic-ref --quiet HEAD`
   (`robot_failure_report`, the same as the app's `get_robot_failure`).

Code: `crates/bd-remote/src/robot_command.rs`.

#### GitHub credentials

The GitHub API is asked with the first token of a chain (`crates/github/src/token.rs`): `GH_TOKEN`/`GITHUB_TOKEN`,
`gh auth token`, the token of the app's own sign-in, then the password git stores for github.com. The last one is the
only git process of the chain:

- `git -c credential.interactive=false credential fill` with `protocol=https`, `host=github.com` and
  `path=<owner>/<name>.git` on stdin, in the repository (its local `credential.helper` and `useHttpPath` apply);
- environment: `GIT_ASKPASS=` (empty: git runs an askpass program, `core.askPass` or `SSH_ASKPASS`, before it
  looks at `GIT_TERMINAL_PROMPT`, and an empty value stops the lookup), `GCM_INTERACTIVE=never`,
  `GCM_GUI_PROMPT=false`, plus the executor's `GIT_TERMINAL_PROMPT=0`;
- `git.cmd(..).stdin(..).timeout(..).status()`: killed after 10 s (a helper may wait for a keychain unlock),
  a non-zero exit is no credential and is not logged as an error (128 without a stored credential); stdout is read
  for `password=` only, other keys (`password_expiry_utc`, `oauth_refresh_token`) are skipped;
- never `credential approve` or `reject`: these are the user's credentials, and a token GitHub rejects is only
  skipped by the app (`TokenChain::reject`), not erased from the helper.

A source that starts a process runs once for every caller that asks while it runs: a single flight per source (by
repository path and repository for git, `sync_utils::single_flight`), whose callers wait for its answer on a `watch`,
never for a guard; the read keeps its answer, a token or none, for `SOURCE_TTL` (30 s) before the flight ends, so a
caller after it reads no process. A sign-in or a sign-out (`TokenChain::forget`) starts a new generation: a read in
flight answers the callers that joined it and keeps nothing, and the next request reads again. The state of the chain
(accepted, rejected, no access) and the kept answers are `std` mutexes held only to read or write them, never across a
process, so a repository GitHub accepted a token for never waits for a slow `credential fill` of another.

It reads nothing of the working tree and writes nothing; the worktree safety scan allows it. GitHub itself is asked
over HTTP (`GitHubService`, `crates/github/src/service.rs`); the only `gh` process is `gh auth token` of the chain.

The app's own sign-in is the command `sign_in` of the app with its events on the channel of the call, `cancel_sign_in`
and `sign_out` (`remote_facts::sign_in::SignIns` over `github::sign_in_session`: the device flow, one sign-in at a time,
a second call joins it; [GitHub Sign-In](../../openspec/specs/repository/github-sign-in/spec.md)), never git: the token it keeps
or removes makes the chain forget what it knew (`TokenChain::forget`), so the next request takes the first source
again, and the sessions read their fact `auth` again ([Session facts](#session-facts)).

The token of the app's own sign-in (and of the YouTrack sign-in) is a secret of `sync_utils::secret_store`. On macOS,
once the app or `brd` called `enable_keychain` at its start, it is a generic password of the login keychain, service
the app data directory's name, account the file's stem (`github-token`, `youtrack-token`), written and read by
`/usr/bin/security` as the `gh` CLI's go-keyring does: `security -i` with `add-generic-password -U … -w <hex>` on
stdin (never in the arguments a process listing shows; hex, because `-w` prints a secret with other bytes as hex),
`find-generic-password … -w`, `delete-generic-password` (exit 44: no item). The item trusts `security`, which Apple
signs and an update of Branch Deck never changes, so an unsigned build asks nothing after an update. A `security`
that fails or waits 10 s (a locked keychain) leaves the secret in the 0600 file; a file the keychain lacks is copied
into it on the first read and stays for an installed earlier version until the next write or sign-out removes it.
The tests never call `enable_keychain`: a test that needs the keychain runs a fake `security`
(`secret_store_test.rs`).

#### Repository settings

Three pages of Settings show and write the `branchdeck.*` keys of the git config
(`crates/sync-core/src/repository_config.rs`): Settings → Branches the symbols, the repository's own prefix,
`branchdeck.resolveByWords` and `branchdeck.reviewExperimental`; Settings → Landing the route into master
(`branchdeck.landing`: `patronus`, `push` or `pull-request`, [Landing Routes](../../openspec/specs/branch/landing-routes/spec.md)),
the GitHub repository, the companions and `branchdeck.pushSizeLimit` (a size, `50M` when unset, `0` or `off` for none:
see [Push size](#push-size)); Settings → Agents the three rules of coding agents. Their scope tabs decide the config a
write goes to: "All repositories" the global config (the prefix there is the app's own, of `settings.json`), the tab of
the repository its `.git/config`; the route, the GitHub repository and the companions are the repository's only, and a
route is never written to the global config. The keys:
`branchdeck.symbols`, `branchdeck.githubRepository`, `branchdeck.branchPrefix`,
`branchdeck.resolveByWords` (a git boolean, on when unset: whether a sync resolves a conflict of git by words, see
"Resolve by words"), `branchdeck.agentLease` (a git boolean, on when unset: an agent works in a lease of the pool and
lands each commit with `brd pick`), `branchdeck.agentSubjectBranch` (a git boolean, on when unset: an agent starts
each subject with its `(branch)`, which the copies of the virtual branches drop) and `branchdeck.agentPullRequest` (a
git boolean, off when unset: the landing of an agent's commit includes its pull request, the push of the branch after
the pick and the `gh pr create` it prints, without asking, off under the Push route of the repository's own config
(`LandingSetting::agent_pull_request_off`); `lease_config` reads it and `branchdeck.landing` with their scopes too, for
the `next` of `brd lease get`), and the flag of the review windows' experiments (`branchdeck.reviewExperimental`, a git boolean, on when unset
and for a value git refuses: Mark Reviewed, the local Since Your Review, the overview of the plan and the marks of the
files, [Review Plan](../../openspec/specs/branch/review-plan/spec.md); `brd review-plan` and `brd mark-reviewed` work without
it). `brd` reads the same keys, so the app keeps nothing of them in its own settings; the
three agent keys only `brd workspace` and `brd lease get` read ([brd workspace](../../openspec/specs/cli/workspace/spec.md)), and their global values
`agent_defaults` (`crates/lease-pool/src/agent_workspace.rs`) for `brd install` and the app's Install Agent CLI: no sync,
no operation.

- **Read**: one `git config -z --show-scope --get-regexp '^branchdeck\.(symbols|githubrepository|branchprefix|pushsizelimit|resolvebywords|landing|agentlease|agentsubjectbranch|reviewexperimental)$'`
  (exit 1: none is set), `--global` in `.` without a repository. `-z` separates the entries with NUL, and the key from
  its value with a newline; a key without `=` (an implicit `true`) has no newline. Git prints the scopes in its order
  (system, global, local, worktree, command), so the last entry of a key is the effective one; `local_set` says whether
  the local config has one, the setting's `invalid` why its value is not taken (a git boolean as `git config
  --type=bool` reads it: `true`/`yes`/`on`, `false`/`no`/`off` in any case and without white space around, the empty
  text is false, else an integer of `git_parse_int`: `strtoimax` with base 0 as C17 has it (no C23 `0b`, which only
  the git of glibc 2.38+ reads; the libc of the user's git is unknown), an optional `k`/`m`/`g`, within a C
  `int`; `parse_git_bool`, tested against git itself). The GitHub repository found without
  `branchdeck.githubRepository` (`detect_github_repository_source`: the push URL of `origin`, then the Space mirror)
  costs one or two more processes, only for this read. Each setting also carries what applies once the local value is
  unset (`fallback_value`, `fallback_scope`: the last system or global entry, else the default), for "Use Default" or
  "Use Global".
- **One read per operation** (`ConfigSnapshot`, `crates/sync-core/src/config_snapshot.rs`): one
  `git config -z --show-scope --get-regexp` of the seven keys an operation reads (not the agent keys), `commit.gpgsign`,
  `core.attributesFile` (the global file of attributes the update check watches) and every `branch.<name>.description`
  (the branch name keeps its case, which `--get-regexp` keeps for a subsection), with the accessors `symbol_mode`,
  `resolve_mode`, `branch_prefix`, `github_repository`, `push_size_limit`, `landing`, `review_experimental`, `signing`,
  `attributes_file` and `descriptions`. A sync reads it once for the
  route into master (sent in `BranchesGrouped` with the push URLs of its listing, `RepoFacts::landing_remote`; `brd status`
  takes the same of the listing of its grouping, `BranchGrouping::landing`) and for the GitHub repository of the
  branches the menu offers its merge and its pull requests by from the first view (`LandingRemote::github`: the
  configured one or the one `origin` pushes to with no process, else for an `origin` on Space the mirror of its
  committed Space settings, one `cat-file`), the flag of the review windows (sent in
  `BranchesGrouped` too, into `TableHeader.review_experimental` of the view: a value git refuses is off, with a
  warning, and fails no sync) and the
  description titles, or takes the one its caller read (`SyncOptions::config`): the app's session host reads it
  before each sync of a session and keeps its git prefix for the commands after it (`BranchPrefixes`); `brd` reads it once per command (`RepoContext::config`), for the branch prefix and then for its sync, `brd push` and `brd request-review` (the report
  carries it), and again after a wait for the repository lock, when another process may have changed it.
  The sync also sends the linked repositories for project selection: a primary validates each companion with one
  `git config --local --get branchdeck.primary` (exit 1 is a repository that names none, 128 no repository), and a
  companion reads the primary's snapshot to list its siblings and validates each linked path the same way. An unreadable path stays in the view with its reason; it does not fail the sync.
  `brd commits` takes its symbol setting from the same `RepoContext::config`. The configured GitHub
  repository of the pull requests is one snapshot, for a caller that needs one key. `get_branch_prefix_from_git_config_sync` keeps its own read for the app, with its
  errors (a repository that is not accessible).
- **Write**: the local config (`.git/config`, shared by every linked worktree): `git config --local
  --replace-all <key> <value>`, or `--unset-all` (exit 5, nothing to unset, is a success). A boolean is written as
  `true` or `false`, never left to an absent key, so a local `false` wins over a global `true`. The read before the
  write refuses a key that the worktree config or the command line (`git -c`, `GIT_CONFIG_*`) sets: they win over
  `.git/config`, so the write would change nothing. A branch prefix is normalized and validated as the app's field does
  (`domain_types::branch_names::is_valid_branch_prefix`), a GitHub repository is `owner/name` without whitespace, a push
  size limit a size or off as the push reads it (`parse_push_size_limit`), a route one of the three; an empty text
  unsets. A `push` route is taken only from the repository's own config: a global or system one reads as unset with
  the reason (`GLOBAL_PUSH_ROUTE_REASON`), and its global write is refused. The answer is the settings read again, and the main window gets `repository_config_changed`
  (`{repositoryPath, key}`) to sync (`branchdeck.reviewExperimental` too: the view takes the flag from a sync); the agent
  keys and the push size limit sync nothing.
- **Writes at once**: the app writes each config file through its one writer (`app_api::app::config_writer`): a task
  per file, the canonical common git directory of the repository (every worktree and every spelling of its path writes
  the same `config`, `two_spellings_of_one_repository_write_through_one_task`) or the global config, that runs the writes
  of Settings and of the companions one after the other in the order they came (a write of a companion holds the tasks
  of both configs, the primary's and the companion's, for its whole span, `ConfigWriters::write_together`, taken one by
  one in the order of their files, so it never interleaves with another write of either and two of them never wait for
  each other: `a_write_together_holds_the_writers_of_its_configs_until_it_ends`,
  `two_writes_together_of_one_pair_named_in_opposite_orders_both_end`,
  `an_add_and_a_removal_of_one_linked_pair_at_once_run_one_after_the_other`), so a prefix
  saved on blur and a switch flipped right after never race for `config.lock`, and no lock is held across git
  (`two_writes_of_different_keys_at_once_are_both_on_disk`: the writes at once cost the git processes of the same
  writes one by one, no write tried again). A lock is then another process's (`brd describe`, a `git config` of the
  user; `git config` exits with 255): tried again with a growing pause for up to a second, which git 2.56 also does
  itself and 2.54 and 2.55 do not, then an error that says another git holds the lock
  (`a_write_waits_for_a_config_lock_another_process_holds`, `a_write_fails_on_a_config_lock_that_stays`).
- **The order of the writes of a page**: a write of a page of Settings names its page and its number among the writes
  of that page (`order`, `nextWriteOrder` of `src/lib/field-writes.ts`: an id the page drew at its load, one count from
  1), and the writer of the file applies it only when it is newer than the last write of its key of that page it
  decided (`sync_utils::page_writes`; the key is the scope and the config key); an older one answers null and writes
  nothing. So the close of Settings sends an edit at once while the write before it of the same field still runs, and
  the newer value stays whichever comes first (`an_older_write_of_a_key_of_the_page_is_superseded_and_writes_nothing`).
  The page names itself, not the host (`Call::page`, which a host renews only when it hears of a load): a window
  loaded again or opened again under its label is another page, whose first write no number of the page before
  supersedes (the second Settings window of an e2e test was refused so while the e2e server kept the page of the first),
  and the writes of two pages of a window apply in the order they come. The writer of the settings orders `set_setting`
  the same way (`SettingsService::set_in_order`, by the settings key).
- **Answers out of order**: two writes that overlap answer in any order, and the older answer may lack the newer
  write: every answer of the settings, of a read and of a write, carries `seq`, the config writes of the process
  before its read (`CONFIG_WRITES`, one counter for the local and the global files, counted after each write, read
  before the config), and the page shows an answer only if its `seq` is not smaller than the one shown (`newer`,
  `src/lib/repository-config.ts`), so no answer read before a write takes it back and no second read follows.
- **Global write**: `set_repository_config` with `scope: "global"` (`WriteScope`, local when omitted) writes the same
  key to the user's global config instead: `git config --global --replace-all`, or `--unset-all`, with the same
  validation. No scope refuses it, because it is the value of every repository; a repository whose local, worktree or
  command value sets the key keeps that value, and the answer, the settings read again, shows that scope. Without a
  repository the answer is the global config alone. The test server gives each test repository a global config of its
  own (`GIT_CONFIG_GLOBAL`, `AppState::global_config_of`), which its config reads and writes use, so that no test
  reads or changes the config of the developer, and two tests that run at once share none.
- **Branch prefix**: the backend's order (`resolve_branch_prefix` of `crates/app-settings/src/resolve.rs`, used by
  `brd` and by every command of the app that names branches: the sync family, Patronus, the push, the pull requests,
  the branch review and the stack independence, which take the repository path alone, `PrefixInputs` in
  `crates/app-api/src/context.rs`; the operations of the remote get it through the key of their session) puts the specific prefix first: the repository's own (local,
  worktree or command scope), then the app's `globalUserBranchPrefix`, then the global or system one, and names where
  the prefix came from (`ResolvedBranchPrefix`). `get_branch_prefix_from_git_config_sync` reads the value with its scope
  in one `git config -z --show-scope --get`, for the subscription of a window (`session_key_now`: the session it opens
  is the one of the prefix the config names now), for the `resolve_branch_prefix` of Settings and for the first command
  of a repository; the app keeps the git prefix by repository path (`BranchPrefixes`), refreshed by each read of the
  config (a subscription, the command of Settings, the snapshot of a sync, a write of `branchdeck.branchPrefix`, a
  global one forgetting every repository's), so the commands after it run no process for the prefix. The main window
  reads no prefix of its own: the view of its session names it (`TableHeader.prefix`). The E2E server resolves the same way with the
  local config alone.

No other git config is written by the app, except the branch descriptions of `brd describe` and the global write above.
`brd install` reads the agent keys of the global config alone (one `git config --global`), for the `agents` of its
output and the app's toast.

#### Push lease

The app's push (the intent `Push`) and `brd push` share one lease (`crates/sync-core/src/push_lease.rs`), so a push from
either one leaves the next push of the other valid. A push replaces exactly the remote state the user saw:

- The remote status of a branch names the commit it was computed against (`remote_tip`) and lists the commits a push
  drops ([Remote Status](remote-status.md)); older versions of commits amended or restacked here, or of commits the
  baseline has above the remote branch (landed: one more `rev-list --fixed-strings --author=…` of the baseline, only
  while commits are left dropped), the remote copies of reworded commits and the commits of the branches a stacked
  branch is built on that its remote branch lacks are counted apart (`commits_amended`, `commits_restacked`,
  `commits_landed`, `commits_reworded`, `ancestor_commits_ahead`), a push replaces them without asking. The push button sends that commit back
  (`expect_remote` of the intent `Push`, null when the row showed no remote branch): the plan is witnessed on it and
  the freeze leases on it (`land_execute::freeze`; `prepare_push_expecting` of a stack push). A Force
  Push drops what the row listed and nothing else, also when Branch Deck's last push is older than someone else's
  fetched commit; a plain push after the user brought that commit into the branch goes through as well.
- The sync `brd push` runs first gives it the same view, so `brd push` leases on the sync's `remote_tip` too.
- A background fetch that moves the remote-tracking ref can't defeat the lease the way a bare
  `--force-with-lease=<ref>` can: the status computed after it lists the fetched commits as dropped (`behind`), and
  a push replaces them only once the user saw them (a Force Push, `brd push --force`).
- The push names the tip it read (`<tip>:refs/heads/<branch>`), so it pushes exactly that commit even if the branch
  moves meanwhile.
- Push Up to Here (`PushScope::UpTo`, `PushedRef::up_to`, [Stacked Branches](../../openspec/specs/branch/stacked-branches/spec.md#push-up-to-here))
  pushes a prefix of the branch: the refspec names the chosen commit instead of the tip, with the same lease, and the
  commits after it stay unpushed. Its plan takes only a commit the remote status says the remote lacks, of the tip the
  witness holds, on a branch whose remote is an older state of it (its remote status a fast-forward; no git process):
  a commit outside the branch or one the remote already has has no plan, and a branch rewritten since its push refuses
  it (`Reason::RewrittenSincePush`) before anything goes out. The ancestors go whole in the same atomic push
  (`domain_policy::push::up_to_push`, "Push and land"); `brd push` has no cut.
- Both push through `push_leased` (`crates/sync-core/src/push.rs`) and `push_refs` under it (`push --porcelain` with
  the leases and the refspecs, `execute_remote_command_*`, `parse_push_porcelain`); the app's push passes a progress
  callback (`--progress`, reported to the push button, "Transfer progress" under Update project), `brd push` none (no
  one to show it to). A push of several refs is `--atomic` in both (below); one ref goes without it, which a remote
  may not support.
- A rejected ref is `!` in `push --porcelain` (exit 1); the summary is only logged. `fetch_remote_branches` then
  fetches just the rejected branches, so the caller shows what the remote has now. Compare-and-swap, as every ref move:
  one `for-each-ref` of the remote-tracking refs (their old values; the moved-remote fetch reuses its own), then
  `+refs/heads/<b>:<unique_temp_ref>/<b>` with the flags of the baseline fetch
  (`--porcelain --no-tags --no-write-fetch-head --no-recurse-submodules --no-auto-maintenance`), `--no-prune` and
  `--refmap=` (git moves no remote-tracking ref on its own), the new tips from its porcelain lines, and one
  `RefTransaction` that moves each `refs/remotes/<remote>/<b>` from its old value and deletes the temporary refs. A
  push of the branch that wrote its head meanwhile (git's push writes the remote-tracking ref as it ends) fails that
  transaction; the tips are read again and a second one moves only the refs still at their old value, so the push's
  head stays (`a_fetch_that_ends_after_a_push_of_its_ref_leaves_the_head_of_the_push`). A branch deleted on the remote
  fails the fetch: `ls-remote --exit-code` (2: no such ref) tells it from a failed connection, and its remote-tracking
  ref is deleted from its old value.
- The session fetches a branch whose pull request shows a head its remote-tracking ref lacks
  ([Remote Status](remote-status.md#moved-remote-branches)) with the same `fetch_remote_branches`. It leaves a branch
  the app pushes now to that push (`repository_model::ref_claims::claim_free_refs`), and a push waits for no fetch of
  its ref (`a_push_does_not_wait_for_the_fetch_of_its_ref`): the fetch can no longer write over the push's head. The
  status it leaves lists the fetched commits as dropped, so the lease holds as after any fetch.
- git's push writes the remote-tracking ref of each ref it pushed as it ends, and leaves it as it was, with a warning,
  when another git holds that ref's lock then (the transaction of such a fetch). A push that went checks those refs
  (`sync_core::push` `catch_up_tracking`, the core of the app's push, `brd push` and `brd safe-push`: one `for-each-ref`)
  and decides from their values, never from git's words (`git_ops::pushed_tracking`): a ref still at the head the push
  replaced (its lease; none for a new branch) moves to the pushed head in one `RefTransaction` with that head as its
  old value, one `update-ref` only then (`an_atomic_push_whose_tracking_refs_git_left_behind`); a ref a fetch moved
  meanwhile keeps the fetch's head, as the compare-and-swap refuses
  (`a_tracking_ref_left_at_the_replaced_head_moves_to_the_pushed_one_and_a_fetched_one_stays`).
- The push effect of the intent `Push` fails as `lease_rejected` (`LeasedPush::RemoteMoved`), its end
  in the session with the new remote status, when the fetched head differs from the expected one: the row turns into
  the push the remote now needs, and a toast offers it (a push that drops the fetched
  commits confirms in the row's push button first, as any such push does). When the fetched head is the
  expected one, the lease held and the remote refused for another reason (a hook, a protected branch, a pack too
  large): an error with the report of each refused ref and what the remote said why. The report names only the kind
  (`n/a (unpacker error)`); the reason is in stderr (`remote: fatal: pack exceeds maximum allowed size`, `error: remote
  unpack failed: …`), which `push_refs` keeps also when it reads the progress (`GitCommand::progress` returns the
  messages of stderr with an accepted exit code), without the progress lines (`PushRefsReport::messages`). A mirror
  (Space forwarding to GitHub) refuses an atomic push with the same report for every ref and forwards the lines of the
  remote behind it with one more `remote:`: the refs of one report are named together, a line keeps one `remote:`, the
  progress of any stage (`Processing advertised refs: 100% (…)`) is left out, and a line said again is said once.
  A push the remote refused for another reason is the `push_refused` failure of its push effect (`LeasedPush::Refused`).
- A remote that fails for a moment gets the same push again (`send_leased`): a mirror of the remote failed to take or
  to fetch the push (`Failed to update mirror repository`, `Error fetching mirror repository`), or a ref lock failed
  (`LOCK_FAILURE`), by `sync_core::push::transient_refusal` over the refusal or the error of git. A refusal goes again
  only with every lease fetched and held; an error of git fetches the branches first and goes again only when no
  remote branch moved. The waits are `PUSH_RETRY_WAITS` (5 s, 15 s, 30 s), each told as a progress line of the push;
  the last refusal is the answer. A refusal of a hook, a protected branch or a pack too large goes once.

#### Push size

A push whose commits add more than `branchdeck.pushSizeLimit` of files (50 MiB uncompressed unless set, `0` or `off`
for none) is refused before it talks to the remote (`check_push_size`, `crates/sync-core/src/push_size.rs`). A server
refuses such a pack only after the upload, and says it as `[remote rejected] (n/a (unpacker error))` with no file
named: 2236 files of a cargo `target/` (229 MiB, a 67 MB pack) that a `git add -A` took along were refused that way,
after a `cargo test --manifest-path` from another directory missed the workspace's `target-dir`. What a push of that
size carries is mostly build output committed by mistake, and the error names it: how much the push adds, the deepest
directory that holds four fifths of it (`main_directory`) and the three largest files, then what to do (`PushTooLarge`,
`push_too_large`, its `paths` the directory and the files).

- **What counts** (`git_ops::push_contents`): each path that the commits of the pushed tips add or change, the commits
  no remote-tracking branch of the remote reaches, once, by the bytes it adds: its largest version in the push less the
  remote's version of the path (the `<src>` of its first diff), never below nothing; a path that adds nothing is no file
  of the push. One `git log -z --raw --no-renames --no-abbrev --topo-order --reverse --format=tformat:@ --stdin` (the
  tips, `--not`, `--remotes=<remote>` on stdin; `@` marks each commit), then one `cat-file
  --batch-check='%(objectname) %(objectsize)' -Z` of the versions and the remote's versions
  (`cat_file_batch::object_sizes`). On the monorepo the 106 commits of that history took 0.14 s and 0.19 s; a
  `rev-list --objects --disk-usage` of the same push took 1.1 s, a walk of every tree, which the push's own
  `pack-objects` makes again.
  - *Once, not per version*: git sends the versions of a file as deltas of each other and of the remote's version. A
    branch of 59 commits (`develar/virtual/123`, 2026-11-14) counted every version whole: 768 blobs, 50.0 MiB, refused,
    naming one 700 KiB design doc three times as "the largest"; each path once at its largest version is 13.0 MiB (12.7
    of it changes to files the remote has), by what each adds 0.9 MiB in 415 files; its thin pack is 1.4 MiB.
  - *Largest, not last*: a `target/` committed and then removed within the push is still in the pack.
  - *What the remote has*: the `<src>` of a diff that no earlier commit of the push wrote is a blob from outside the
    push, which the remote has; a version equal to one counts nothing (a file moved under `--no-renames`, a revert). The
    commit marks are why: within one commit the new path of a move may come before the old one. A blob counts once.
  - *Not exact*: a copy of a file the push does not touch counts (the diffs don't say what the remote holds); a file
    replaced by other content of about its size counts only its growth, and a binary rewritten many times once, though
    git sends nearly all of each. The server's own limit stays behind it (below, "Not here").
  - *Not measured*: the pack itself (`pack-objects --revs --thin`) repeats the push's delta search; the size on disk
    (`%(objectsize:disk)`) depends on what is loose or packed here and the delta bases this clone chose, and the limit
    is uncompressed.
- **Where**: at the start of `push_leased`, the one leased push of every push (the app's push and stack push, the whole
  stack, an unapplied branch, `brd push`, `brd safe-push` of a whole stack), and in `push_baseline` (a push into the
  baseline, [Push into the baseline](#push-into-the-baseline)), after the repository lock, since it only
  reads; a dry run too, so `brd push --dry-run` answers what the push would. The limit comes with the operation's one
  `git config` (`ConfigSnapshot::push_size_limit`): `brd` from the snapshot of its sync, the app's push read by the start of
  its run (`land_session`, one `config`); a value that is neither a size nor off refuses the push, rather
  than send it unchecked. The E2E server pushes with the git of the config commands of its test repository
  (`config_git`: the test's own global config), so a limit written on Settings → Landing reaches its push.
- **Not here**: the refusal of a server for any other reason (a hook, a protected branch, its own size limit) is the
  push's error with what the remote said ([Push and land](#push-and-land)): `push_refs` keeps the `remote:`
  and `error:` lines of stderr without the progress (`PushRefsReport::messages`), `remote: fatal: pack exceeds maximum
  allowed size` and `error: remote unpack failed: …` for a pack a server refused.

#### Robot landing

Read-only. What a merged robot landed of the branches as the table has them ([Landing](landing.md), "Landed by
content"), asked by the repository view (below) for the robots the hashes don't answer: `robot_landings_of_grouped`
(`crates/sync-core/src/robot_landing.rs`), the phases of the robot commit map for many robots at once.

1. The commits of the branches as the sync groups them: the caller passes the grouped branches of its table, so this
   phase runs no process.
2. One `cat-file --batch-check` of every robot's source revision and of the tip it ran on: the tip the caller's table
   has (`RobotLandingRequest::tip`), not the ref, which a sync may move meanwhile, so the answer is of that source and
   that tip each time; a source the repository lacks lands nothing, a tip at the source needs no walk. At the source
   every commit the sync built into the ref landed (its mapping note names its copy); one without a note was made
   since.
3. Per other robot the two walks of phase 3 above (`SourceWalk`), and one `same_changes` (one `diff-tree --stdin -p -U0`
   and one `patch-id --stable`) of the pairs of every robot, none without such pairs.
4. No process: each HEAD commit takes the state of the commit of the ref with its identity (`CommitKey`), and a branch
   landed when its oldest commits are `tested` or `rebased` and the rest only `added` (or not in the ref yet): those
   are after it, the work left. A `changed` commit, or an added one below a tested one, leaves the branch not landed.

The repository view asks only for a robot whose hashes don't tell, once per state of the branches (`ContentMemo`).

#### Robot span

Read-only. What a running robot lands of the branches as they are now, so that a push is held only for the commits
the robot's commit has ([Patronus](../../openspec/specs/branch/patronus/spec.md#pushing-into-a-branch-whose-safe-push-runs)):
`robot_spans_of_grouped` (`crates/sync-core/src/robot_landing.rs`), asked by the repository view (below). The same
requests and phases 1 to 3 as the robot landing. Phase 4 reduces otherwise: a branch is in the span while one of its
commits is `tested`, `rebased` or `changed` (the robot has an earlier version: an amend below its commit), with those
commits and the amended ones among them. A parent a restack placed below the robot's branch after the start has only
`added` commits: it is not in the span, and its push goes on. A request the repository can't answer (a missing source,
a gone ref) has no span (`branches: null`): the stack as it is now holds. Not looked for: a commit moved out of the
robot's branch into a branch that is no ancestor of it, as the robot landing doesn't look for it either.

### Session facts

What the session of a repository holds for its windows, and `brd` for its command, so both read one rule: the table of
the last sync, the facts of the remote services with their order, what the session derives of them (the Patronus view,
the landing needs) and what the rules decide over all of it ([The landing of a session](#the-landing-of-a-session)),
the checks of the app's actions on them, and the frame of its last sync that the next start of the app shows first
([Warm start](#warm-start)). The crate `repository-model` holds it, the model of a
repository ([Rust as the Domain Authority](rust-domain-authority.md)); the scheduler that reads the facts is
`remote-facts`', the rules it asks by and the matching of the robots are `domain-policy`'s. `repository-model` reaches
no remote reader, no Update Project and no lease pool (`crates/bd-cli/src/architecture_test.rs`) and no trial check
(its hosts answer the landing needs and the landing gate), and no Patronus client: the start, the restart and the
cancel of a robot are operations of the engine (`operations`). Its views are read-only. Its check of the app's push
(`push_guard`) reads the user's robots as `PatronusService` reads them for the push (never the page's, never a list
kept before), the table of the last sync of the repository's session (`Sessions::table`, with the memo of its content
walks and the remote branches as the session knows them) and does the git work in a blocking step.

#### The table of a session

`BranchTable` (`branch_table.rs`) is the table a sync left: the grouped branches in the order of the
table, their virtual tips, the copies the sync wrote (`SyncReport::copies`, recorded from its `CommitSynced` events: a
mapping note read at the sync's start names the copy of before), the stack branches, the parked branches and the remote
facts of the sync (`BranchTable::remote`, one `remote_facts` for both sides: the remote tip of each branch from
`SyncReport::remote_tips`, up to date when the `RemoteStatusUpdate` the sync emitted for it has a remote branch and no
work for it, `RemoteStatusUpdate::needs_push`; of each stack branch its `StackBranchUpdate::remote`) and the branches
the fetched baseline has whole (`BranchTable::in_baseline`, of the landing report of `BaselineStatus`, none of their
commits stays local: every reader of the rules over the table, the decision of a start, the view's holds, the pushes of
its rows (`push_view`) and of an action, the guards and `brd`, leaves them out of a push alike, `push::kept`; never the
landing section of the table state, which a running sync moves at any point of its events); `brd` builds it from the
report of its sync, the remote statuses of the table state its sync folded and its landing report (below; `brd status`
from a grouping, with the remote tips only). The session of each worktree and branch prefix keeps the table of its last
successful sync (the session host answers it after a run, from its report and the statuses and the landing report a
`RemoteStatusCollector` kept while it forwarded every event to the session; a failed sync keeps the one before) and
derives the Patronus view of it (below) on the remote branches as it knows them: a push moves a remote branch without
a sync, and the session's table state has its outcome (`session_remote`); `brd` derives the same view in a one-shot
session of its own table (`repository_model::one_shot::OneShot`, below). The E2E server's sessions do the same.

The table state of a session (`table.rs`, `state.rs`, `patch.rs`; the types in `domain_types::session`) is the table as
the events of its syncs leave it, cut into parts that change for different reasons: of each branch its head and its
commits (with a grouping), its sync state (status, progress, error), the copies of its commits (with each commit the
sync reports) and its remote status; the stack branches by root; the unassigned, archived, unapplied and landed
sections. `TableState::apply` folds each `SyncEvent` in the order the sync sends it, by the rules the page's applier had:
a branch grouped as before, with the same commits, which the last sync built without an error, a conflict or a block,
keeps what its row shows until the sync reports it again (a quiet resync; its progress counts only while `Syncing`);
any other grouped branch starts `Syncing` with the remote status it had; the archived names reconcile the integration
infos and the "new" marks; a failed sync (`finish_sync`) brings back the table of the sync before, with the error.
`View::diff` compares the state with the view sent last, part by part (`PartialEq`; commits by what a window shows of
them, `Commit::shows_as`, so the sync after the one that wrote the mapping notes, which reads the same commits with
their notes, sends none of them again), and answers a `ViewPatch { base,
next, changes }` of the parts that differ, so a window keeps the identity of every other part; `View::snapshot` is the
view at the last patch. `Version { epoch, seq }`: the epoch is random per session, the sequence grows by one per patch,
and a patch applies only to the view at its base in its epoch (`apply_patch`, the contract the page keeps; a lost patch
costs a snapshot). On the 141 branches of `branch_table_large` the patches of a first sync, merged as in 16 ms, and its
snapshot cost less than its `SyncEvent`s, and a sync that changes nothing costs at most 1 KiB (`state_test.rs`, B2 and
B15 of [Rust as the Domain Authority](rust-domain-authority.md#бюджеты-производительности)). `SyncReport::retry` says
that another process moved a virtual branch or a stack branch while the sync built it (`BranchMove::MovedElsewhere`):
the branch reports an error, and the session syncs once more.

`brd sync` has no session, but the same table: its reporter (`TableReporter` in `bd-core/src/sync_command.rs`) applies
each event to a `TableState` as it comes, and the summary reads that table with the report, never the events once
more: the status of each row (one the sync did not report is `unchanged`), its error or conflict (for a block the
reason in `blocked_reason`), the copies resolved by words, the remote status, the archived integration, the unassigned
count, the baseline status with its landing and landed commits, and the stack branches. Two facts it reads are no
parts of the view: the order the grouping announced the stack branches in (`TableState::stacks`: of each stack that
forks, then those kept for their remote branch; the view keys them by root) and the commits each branch left
uncopied (`blocked_commits`, from `CommitsBlocked`, which the rows mark none of). It costs no git process.

Besides its syncs, the session writes into the table what its own operations did (`TableState::begin_push`,
`end_push`, `remove_archived`, `remove_unapplied`, through `Sessions::begin_push`, `Sessions::tell_push` (which
`operations::push` calls around its push) and `Sessions::apply`, which answer the version of their patch): the remote statuses a push left (pushed, or fetched when the remote moved), keyed by what it
sent (`RemoteSubject`: a virtual branch, the stack branch of a whole stack, an unapplied branch by the branch it was),
and the deletion of an archived or unapplied branch. Such a write is newer than every event of the run in flight when
it came (the runs and the writes take their numbers from the one counter of the session, `repository_model::facts::
Sequence`: a run when it starts, a write when it is applied, since a read that started while a write ran may have read
before it), so that run never undoes it, neither a remote status
it computed before the push nor a branch it listed before the deletion, and a run that fails or is deferred brings back
the table of before with the writes since. While a push of a subject runs (from its command on, so also while it
waits for the lock or for another push of its ref; a push the page holds back until a sync ends does not run yet), a
sync's remote status of it is kept aside: the push's outcome replaces it, and a push that fails, or whose command
went away, leaves it. The page writes no remote status: it waits for the version its command answers
(`whenSessionViewAt` in `src/model/store.ts`) and keeps no state of a push: its spinner is the operation of the view (`pushOperationIn`).
No sync follows a push, an unapplied branch's push or a deletion (C3, C12 of [Rust as the Domain
Authority](rust-domain-authority.md#бюджеты-конкурентности)). An E2E test pushes to the remote of its repository
through the same core ([The remote of a repository](e2e-testing.md#the-remote-of-a-repository)).

#### The sessions and their hosts

The sessions of the process (`session.rs`, `runtime.rs`, `sync_scheduler.rs`) run that state: one per worktree and
branch prefix the caller resolved (`SessionKey`; two worktrees of one repository are two sessions), each an actor on
the runtime whose mailbox takes every call (subscribe with the snapshot at that moment, snapshot, focus, sync, `apply`)
and every event of its syncs. A run reads the sync inputs first ([Sync inputs
check](#sync-inputs-check)), then syncs with the mailbox as its reporter, so the events are tagged with the run and
those of a run that is not in flight are dropped; it takes no repository lock, as the app's sync never does. Each
event changes the state at once, and the patch of what changed goes to the subscribers at most every 16 ms (wall
time), at once when a run starts, when its build ended (`UnappliedBranchesFound`: the tips are known before the
detection and the update check end, which come as patches of their own), when it ends and after an `apply`. The end
of a run whose commit derives the Patronus view again (the table of its robots moved) waits for that view, one 16 ms
interval at most (`HeldEnd` in `runtime.rs`): the table, the view of its robots and what the rules decide over both go
in one patch, not in one each (on 141 rows the next steps, the starts and the actions of every subject twice), the
tickets of the run resolve after it, and every answer meanwhile names the version of that patch; a view that takes
longer comes in a patch of its own, and a run that starts sends the end of the one before first. The
schedule (`SyncScheduler`, which replaced the chain of syncs each window ran itself): `Manual` and `AfterRewrite` always run, as one quiet follow-up while a run is in flight; `Focus` and
`Open` run only when the inputs changed since the last run that ended (after a failed or deferred one, only `Focus`
checks; `Open` runs), a focus during a run is one check after the chain, and a window that opens during a run is
served by it; a `SyncReport::retry` runs once more for the same
requests, the branches the run did not build `Syncing` meanwhile. A ticket (`SyncTicket`) resolves after the last
patch of the run that serves its request, never after the follow-ups. A deferred sync (`SyncDeferred`) restores the
table, nothing failed, and the state says why it waits (`Deferred { error }`, until the next run starts), which the page
shows where it has no rows; its ticket gets the code. A run whose git config names the branches by another prefix than
its session's (`prefix_changed`: a `git config` in a terminal before any command resolved the prefix again) builds
nothing under the prefix the config left, restores the table and keeps the state idle; another failure restores the
table with `Failed { error }`. The host supplies the sync (`SessionHost`; the app's is `GitSessionHost` with the options, the
prefix of the config it read and the error conversion it keeps, `SessionEnvironment::run_setup`). A session without
subscribers runs nothing (a focus is `Skipped`, no git process), and `Sessions::sweep` removes it after two minutes
without subscribers or operations on the session clock (`TestClock` in the tests), and at once one whose actor is gone
(a panic in a debug build; the release build aborts), which the next call opens again too; opened again a session has
a new epoch, and its old subscribers are gone with the actor: a window subscribes again once the answer of its request
names another epoch than its view's and `get_snapshot` finds no view of the view's epoch either. `session_test.rs` pins the tickets, the recheck, the retry, the kept table, the late events, the focus
checks, the timing of the patches (on a paused clock), the prefix check, two worktrees and the life;
`sync_scheduler_test.rs` the schedule.

A session keeps the frame of its last sync for the next start of the app ([Warm start](#warm-start)).

The hosts: the commands of the sessions are app-api's (`crates/app-api/src/session/`), which the app and the E2E server
both run; the frame of each (`session` of `registry.rs`) resolves the session key from the repository path with the
prefix the commands resolve (`AppContext::session_key`, `PrefixInputs`; refused as `no_branch_prefix` without one, with
the prefix the identity of git suggests, `ErrorDetails::PrefixSuggestion`, one `git var` only then; a missing git is
`git_not_found`) before its body runs. The subscription reads the git config of the prefix now (`session(now, window)`,
`AppContext::session_key_now`), so a window opens the session of the prefix the config names, also after a
`git config` in a terminal that no sync read yet, and its view names that prefix from its first version
(`View::opened`, before any sync). `subscribe_view` opens the session and subscribes the calling window, which names
the version of the view it holds (`have`: the seed of the start, or none), on a channel of `ViewPatch`es, answering its
id with what brings the window to the view at that moment (`ViewSubscription`: the view, the catch-up from the seed, or
nothing), `get_snapshot` answers the view of
an open session (null for one that is not: the window subscribes again), `unsubscribe_view` ends a subscription by id,
`set_window_focus` tells the session that a window gained or lost the focus and, for a gained one while the host
syncs on focus (`SessionHost::syncs_on_focus`: Auto-sync on Focus as the app's `SettingsService` has it, the settings
of the test repository on the E2E server), answers the `Focus` check or the run it started (null for a lost focus,
the setting off or a session that is not open), `set_demand` tells what the window of a subscription shows and needs
([Demand](#demand)), `refresh_facts` asks a fact again (the same section), and `sync` with a `SyncReason` answers when the
run that serves it ended (`SyncAnswer`: the outcome and the version of the view after its last patch, which the window
waits for, since the patch and the answer travel apart); a failure is the run's `ApiError`. The app's host
(`GitSessionHost`) reads the git config for each sync (`ConfigSnapshot`, its git prefix kept for the commands after
it and checked against the session's), takes the issue links and the object cache of `RepositoryStateCache`, runs the
sync, the inputs and the landing needs with the git directories and the remotes it keeps by the stamp of the config
(`RepositoryStateCache::with_kept_facts`, "What a sync reads once"), and after a
successful run answers its table (`SyncedTable`: the report and `BranchTable::from_report` with the remote statuses and
the landing report a `RemoteStatusCollector` kept). The session keeps that table as a fact (`FactStore::table`,
`Loading` until a run succeeded, `Stale` with the error of a later run that failed; a deferred run changes nothing) with the memo of the
content walks of its views, and answers both with the remote branches as it knows them (`Sessions::table`, which the
guards of the app's actions read). A Tauri channel of a page that went away never
fails its send, so a window's subscriptions end with the window (`Destroyed`, `AppContext::forget_window`) and with
each page load of it (a reload, `forget_page`), and a subscription is kept for the page the call of its command saw
before it awaited anything (`Call`, `WindowSubscriptions`): one that answers after that page went away ends at once; the
app sweeps the idle sessions every 30 s on the system clock. The E2E server closes the windows and the sessions of a
test repository when it deletes it (`forget_windows`, `Sessions::close_worktree_ended`, which drops the subscribers at once
and answers once each session ended, its runs with it), and once its commands ended it closes again the sessions they
opened anew (a request of a session that is not open opens it); the files go only then. The main window has
no sync of its own: it subscribes to the session of the selected repository (`src/model/store.ts`, by path; at start
holding the seed of the warm start, `adoptCachedModel`; a switch of the repository or of its prefix is another
subscription, and the session of a changed prefix syncs as it opens, `useSyncOnOpen`; a `prefix_changed` answer resolves the prefix again, and the user's own Sync, when the
session of the new prefix does not sync of itself (its view's `synced`) and so no sync of its open serves it, is asked
again of it), applies its patches, asks `sync` (Sync, ⌘R, after a change; ⌘R during a sync asks a `Focus` check after it;
an answer of another epoch than the view's subscribes the window again, once, to the session open now, the table kept
until its view comes and Sync busy for the requests still in flight, unless the session open now still has the view's
epoch: then the answer is of a session the window left, the late answer of a prefix it left, and is dropped) and tells
the session its focus (`set_window_focus`, on focus
and on blur, the last state of 100 ms; it checks no setting; the focus goes into its demand too), and no `SyncEvent` reaches a page. A sub-window that
reads the table subscribes the same way, by the path of its repository and under its own label, with a store of its
own: the review window of a branch takes the heads of its chain, the baseline and the branch of each commit of a
whole stack from its view once per finished sync (`settledReviewTable`); it asks no sync and tells no focus, and it
keeps the session alive while it is open, also when the main window shows another repository. A test of the E2E server changes what the next run of a session reports (`sync_overrides.rs`: the
remote statuses of branches and stack branches, the issue links), through the reporter its `SessionEnvironment` puts
around the run's (`SessionEnvironment::reporter`, the run's own by default), so the session, its patches and the views
hold what such a sync makes.

#### Warm start

The frame of a session (`crates/repository-model/src/warm_start.rs`, s13-warm-start) is what the next start of the app
shows before its first sync: the first frame of the main window with content is the rows of the last sync, and the
page asks nothing before them but its subscription.

**What a frame keeps** (`CachedSession`): the key of its session and the parts of its table as the last sync committed
them (the header with the prefix, the order, the rows, the stack branches, the sections; while a sync runs, the table
it started from), with, by id, the author's email and the subject of each commit of the rows and of the unassigned
ones, which its view leaves out but a rewrite finds the commit again by (`CommitIdentity`); what that sync built of
the rows (`CachedBuild`: the virtual tips, the branches not built, the copy of each commit, the parked notes, the
remote facts and what the baseline has whole), from which the seed rebuilds the table of the last sync
(`BranchTable`, `Cached` in `FactStore::table`), so the next steps, the pushes and the actions of the rows show; and
the facts of the remote services as the view has them (the robots, the Patronus view with what only Rust reads of it,
which its wire leaves out, beside it, `KeptPatronus`: what landed each branch, the holds the view decided, what is left
of each whole stack, what each merged robot landed; what the content of the robots' commits told that the view of its
table reads, `MemoAnswers`, which the view of the robots as they are reads after the start until the first derivation
that needs an answer of it asks git again ([Session facts](#session-facts)); the landing needs of the last
computation with the inputs they are of, `CachedNeeds`, so a first sync that leaves the tips of the frame computes
them not again and no row waits for them anew, the pull requests, the rules, the merge profiles of the table's
baseline, the readiness, the review requests, the sign-ins). The parts the rules decide (the pushes, the starts, what
landed, the next steps, the actions, the robots that need the user) are not kept: the binary that reads a frame
derives them again by its own rules. No running sync, no operation and no news: a frame is of no process. The details
of the robots come with the demand of a window.

**Where**: the object cache of the repository, store `session_frame`, one frame per worktree, keyed by the hash of its
path under the version of the schema (`FRAME_SCHEMA`), as JSON (the parts of a view are tagged by a field, which
postcard can't read back): the start reads it without a git process, and a frame of another schema is never read. A
change of a type a frame holds (the view's types of `domain-types` among them) bumps the schema; the first start after
it is cold.

**When it is written**: the actor saves on the blocking pool, one save at a time and the newest next: at once after a
sync committed the table, at most every `FRAME_INTERVAL` (5 s on the session clock) after a patch of the facts (the
last change waits for it), and when the session is swept or closed (`Message::Close`) or the registry goes with what
changed since. A session whose run found that the git config names the branches by another prefix saves no more (the
worktree's frame is the other session's then). The quit of the E2E server (`POST …/sessions/close`) answers once each
session ended and saved its last frame (`Sessions::close_worktree_saved`); the app does not wait for a save as it
quits (`RunEvent::Exit` flushes the settings only), so the frame of a sync that committed is written, and a change of
the facts within the last 5 s may be lost.

**The seed**: the host reads the frame when the session opens (`SessionHost::frame`, `SessionEnvironment::frame`: the
app's in the object cache of the repository, the E2E server's in the memory of a test repository once its test built
one, `POST /repositories/{id}/warm-start/build`), unless the opener hands it the frame it read
(`Sessions::open_seeded`: the start of the app, with the key it resolved now), and the session seeds from it only under
the same key, schema and epoch of the worktree (`CachedSession::seeds`, "The epoch of a worktree"). The table is `cached` (`RepositoryView.cached`) until a sync of this process commits, the
structure of each row and the order of the stack branches derived again, each commit with its identity. Each fact of
the frame that stood is `Cached` until an answer of this process, and a failure of that first read leaves what a
failure without an answer leaves (`Unavailable`, the value gone: the robots, the pull requests and the review requests
of the frame go with it), since no observation of this process stands behind it. The robots of a frame derive no
Patronus view (the frame's stands until Patronus answers) and ask no readiness. The rules read `Cached` as a value for
the next steps and the nodes, and disable a remote action while the table or a fact it reads is the frame's
(`Disabled{Cached}`, "Waits for the first sync"); no robot needs the user meanwhile, and the first fresh answer after
`Cached` tells no news.

**The catch-up**: the view of a seeded session is what the rules derive of the frame at the first version of its epoch
(`View::seeded`), its seed. A window that holds it subscribes with that version (`Sessions::subscribe_from`, `have`) and
catches up by one patch (`Joined::CatchUp`, `patch::diff_views`, which brings the view at its base to the view at its
`next`: a patch applies to the view at its base and brings it to a newer version, the next one live, a later one in a
catch-up), a window that holds the view of the last patch gets nothing more (`Joined::Holds`), any other the snapshot
(`Joined::answer`, the `ViewSubscription` of the hosts: `view`, `catchUp` or neither); `Sessions::subscribe` is the
subscription of a window that holds nothing. The session keeps the seed while it lives: a window that installs it
again (a reload, whose init script is the start's) catches up from it too. Whether that catch-up ends a run in the
window only the page knows: a Tauri channel to a page that went away takes a send without a failure, so a page that
reloads as the table of the first sync goes out loses that patch although the session sent it. The page of a window
keeps the seed whose run it saw end in `sessionStorage` (`bd-seed-ended`, which lives as long as the window, over a
reload), and a catch-up from that seed ends no run in it; it takes the end of a run from a catch-up or a patch only,
never from a snapshot (a session of another epoch). So the first sync ends once in the window, its count of Sync and
what the page records of it written once, also when its page reloaded as that sync committed.

**A rewrite on the frame**: what a window named on the seeded table is of no HEAD this process read, so a rewrite
pressed meanwhile is admitted, waits for the first sync to commit (`WaitingForSync`), then resolves what it named by
the keys the frame kept ([Rewrite in the engine](#rewrite-in-the-engine), step 3); a push, a start (a merge of the
pull request and Cancel Auto-Merge on the merge route among them), a pull request, its close (`close-stack-pull-request`,
offered while the open pull request of a stack branch no longer matches the stack: a landing took the root, or the
stack no longer forks, also of a root no branch is built on any more), a review
request, a review or an action of a robot stays disabled until the first sync committed and what it reads answered
fresh (above). The engine
holds it the same for a caller that did not read the action: `engine::execute` refuses such an intent with
`plan_changed` before it is admitted while what it reads is the frame's (`action_view::reads_cached_frame`, the
`FrameReads` of each), and a push that waited for the first sync refuses once that sync failed and left the frame.
While the table is the frame because its first sync failed or git deferred it, both refuse with the error of that sync
(`engine::frame_refusal`: `no_identity`, `operation_in_progress`, …), as a rewrite that waited for it does: no sync runs
that they wait for, and the error says what to fix.

**The first sync**: a worktree synced before (`SessionHost::synced_before`: the `lastSyncTime` of its state that the
app's writer keeps by the path, `app_settings::projects::synced_before`, which each run of a session records under the
lease its session opened under, `SessionEnvironment::record_synced`, refused while the slot holds another lease and kept
from the writes of the windows, or the mark of the session's prefix: every
sync that succeeds, `brd sync` too, names its prefix in the git directory of the worktree, `branch-deck/synced.d/` of
`sync_core::synced_mark`, a file per prefix (its name the SHA-256 of the prefix in hex, as long for every prefix, the
prefix its content, which the read checks; written by a rename, so two syncs under two prefixes at once both land; the
one file of lines of a build before and the files named by the hex of the prefix of the build after it are read too
and moved by the next mark), read without git in the git directory the `.git` of the worktree names (`git_dir_of`: a
linked worktree's admin directory, `.git/modules/<name>` of a submodule, a separate git directory), so a `brd sync
--prefix X` marks the session of `X`
only) syncs when its session opens (`Open`, with or without a
window), so the first sync of the start runs while the window loads, and so does a session a window watches anew (a
switch back within `IDLE_LIMIT`; also one a sync of this session committed), which then runs only when what a sync
reads changed; a window that opens or gains the focus during it is served by it or checks once after it. The page asks
no sync of its own as it opens (its `syncBranches("open")` is gone, `startup-read` of `pnpm lint:arch`), and records
the branch count and the duration of every run of its session, also of one it did not ask for; the time of the run is
the session's record. Whether the session syncs of itself
is its view's (`RepositoryView.synced`, `Actor::synced`: synced before, or a sync of it committed a table), patched as
it changes: the page reads it for the Ready to Sync card, for the sync after a write of Settings and for the Sync asked
again after `prefix_changed`, never `lastSyncTime`, which only the "Last synced" of the header and of the repository
selector show (`last-sync-read` of `pnpm lint:arch`). A first sync patches only what differs
from the frame, and one that leaves the tips of the frame changes each subject in one patch at most: the landing needs
of the frame stand, and the end of the run waits for the view of its robots ("The sessions and their hosts",
`HeldEnd`).

**The start of the app** (`src-tauri/src/warm_start.rs`) reads the frame of the selected project
(`projects::selected_project`) before the main window is built: the common git directory by the files of the worktree
(its `.git` directory, or the `commondir` a linked worktree's `.git` file names, `lease_slot::linked_worktree`), the
object cache there, beside the key the subscription of the window resolves (`session_key_now`, the prefix the git
config names now: one `git config` on a thread of its own), then `Sessions::open_seeded` under that key, whose seed
goes into the init script of the window as `window.__BD_MODEL__ = JSON.parse('…')` (`CachedModel { repositoryPath,
view }`) beside `__TAURI_STORE__`. A frame of another prefix (saved before the prefix changed in Settings or in a
terminal) seeds nothing: no model, so the window never shows rows of a prefix its subscription replaces, and the
session of the prefix of now opens unseeded, its first sync running while the window loads. The page puts the seed into its store before the
first render (`adoptCachedModel`) and subscribes holding it: one `subscribe_view` and its channel before the rows
([Rendering Performance](rendering-performance.md#loading)). Without a frame (a first start, another schema, a
worktree whose files name no git directory) the start is cold: no model, and the window subscribes holding nothing.

`warm_start_test.rs` pins the encoding and the key, `table_test.rs` and `facts_test.rs` the seed, `state_test.rs` the
seeded view, the catch-up (also of a reload) and `diff_views`, `session_test.rs` the seed of a session, a reload as
its first sync commits, its first sync (a patch of what
differs only, one run with a focus during it, its end with the view of its robots), a frame of another prefix or schema
(at a subscription and at the start) and the saves, `sync_scheduler_test.rs` the open and the focus as one run,
`cache_test.rs` the store, `rewrite_test.rs` the rewrite, the refused remote intents on a seeded table and the push
refused after a failed first sync, and `tests/e2e/startup/warm-start.spec.ts` the start of the page and its reload.

#### The facts of a session

The facts of the remote services are facts of the session too (`facts.rs`, the wire types in `domain_types::session`):
each is a `Fact<T> { value, state, seq, observedAt }` in the part `facts` of the view (`FactsView`) and reaches the
windows in its patches (`FactsChanges`: a part keyed by branch, subject or robot carries only the keys that changed and
those removed, so the page keeps every other record as the same object). One rule of the state holds for every family
([Facts without an answer](../../openspec/specs/branch/next-step/spec.md#facts-without-an-answer)): `Loading` from the open of the
session and a change of what the fact is of until the first answer; `Fresh` with the answer of the newest observation;
`Unavailable` with why when a read failed before any answer (a failed listing is never an empty one); `Stale` over an
earlier answer, with why when the newest read failed, without a reason while what the fact is of changed and it is read
again (`FactRecord::expect`, set before each patch from the inputs it is of, so the patch that moves a tip carries the
stale readiness of that tip); `Unknown` while no window demands it. Nothing waits for a `Stale` fact.

The facts and the table are ordered by one counter of the session (`facts::Sequence`, in `TableState`): a sync run, a
listing, a poll, a read of the readiness take their number when they start (`Sessions::begin`, with the epoch of the
session), a write of the app's commands when it applies (`Sessions::write_robot` of a start, a restart and a cancel;
`Sessions::write_pull_request` of a retarget, a close, the reviewers asked, a pull request created; the outcome of a
push), because a read that started while a write ran may have read before it. An answer applies only over a record of
an older number (`Sessions::apply_facts`), so a list started before a start's robot or a listing started before a
retarget never rolls the write back; an answer of a closed session or of another epoch applies to nothing. A transition
an answer shows is news of the session (`News { id, event }`: a robot merged or failed, approvals arrived, review
requests came, each decided by `domain_policy::news`; the last 32 in the view, with growing ids), which the page tells
once (a toast, an OS notification). What landed each branch and whole stack (`landedStates`,
`domain_policy::landed::landed_state`: the landing report of the sync, the Patronus view, the pull requests listed) the
view derives with each patch but while a sync runs, as `lands`. The next step and the node of every row and whole stack
that forks (`nextSteps`, `domain_policy::next_step` and `domain_policy::landing_node` over `derive::StepSources`: the
table of the last sync, its rows as they are, the Patronus view, the robots, the pull requests, the readiness, what
landed) it derives with every patch, a sync included (a branch that syncs is row 1); `brd status` and `brd safe-push
--dry-run` derive the same over what they read (`derive::grouped_rows`), the facts they don't read unknown ([The
landing of a session](#the-landing-of-a-session)).

| Family | Part of the view | Read through `FactSources` | Asked by `domain_policy::refresh` | Written by the commands |
|---|---|---|---|---|
| robots | `facts.robots`, by id | `robots` (a list, `since` its window), `poll` (the running ones) | `robots_list_due`, `robots_poll_at` | `write_robot` |
| failing and problems | `facts.robots`: `failing`; `needsReview`, `problems` and `problemsFailed` by id | `failing` (one read), `problems` (one per robot) | `robot_failing_due`, `robot_problems_due`, after each list or poll | — |
| robot details | `facts.robotDetails`, by id | `robot_details` | `robot_details_due`, only while demanded | — |
| pull requests | `facts.pullRequests`, by branch and stack root | `pull_requests` (one GraphQL search) | `pull_requests_due`, `pull_requests_push_recheck_at` | `write_pull_request` |
| branch rules | `facts.rules`, by base | `branch_rules` | `branch_rules_due`, once per base | — |
| merge profiles | `facts.profiles` | `profiles` (of the target of the baseline) | `profiles_due` | — |
| review readiness | `facts.readiness`, by subject | `readiness`, `cached_readiness` (the object cache) | `readiness_due`, `readiness_priority` | — |
| review requests | `facts.reviewRequests`; the rest of Reviews derived into `reviews` | `review_requests` (with the rest of Reviews while `Demand::reviews`) | `review_requests_due`, `review_requests_poll_delay`, `reviews_shown_due` | `write_review` |
| sign-ins | `facts.auth`, one status of the app | `auth` (`SignIns::status` of the host) | `auth_due`, `auth_follows_up` | — (a sign-in or a sign-out has every session read it, `AfterWrite`) |
| landing needs | `patronus.landingNeeds`, by branch | the host (`SessionEnvironment::landing_needs`) | when their inputs change | — |
| the Patronus view | `patronus.view`, by branch and stack root | derived by the session (`facts::derive_patronus`) | when its inputs change | — |

#### The scheduler and its clock

One scheduler reads the remote facts for every session of the process (`remote_facts::scheduler`, whose `//!` lists
the rules of each family), started by each host beside its `Sessions`: one task per session, fed by `Sessions::events`
(`SessionEvent`: a window watches the session or no longer does, the focus of its windows, their demand, a committed
table with its baseline, a push of the app that pushed with the tips it left, a write of a pull request, what the poll
of the robots and the readiness ask about now, a refresh a window asks), deciding by the pure rules of
`domain_policy::refresh` (the constants of the page's stores before, by their names), reading through the host's
`FactSources` (`remote_facts::service_sources::ServiceFactSources`, the one implementation, over the services and
repositories each host resolves, `ServiceHost`: the app's `AppServices` over `PatronusState`, `GitHubState` and the
`RepositoryStateCache` that names the GitHub repository and keeps the upstream of the baseline, which the target of a
read of the profiles or of the review readiness is of (`RepositoryStateCache::target_branch`, by the stamps of the
config and of `HEAD`), so a read runs no git while they stay as they are; the E2E server's `TestFactSources`
around it over the fakes of each test repository, which count and hold the reads,
[E2E Testing](e2e-testing.md#remote-services)) and applying each answer through `FactsPort`
(`begin`, then `apply_facts`). A list is in flight once per family and session (the readiness asks up to four subjects
side by side, the problems and the details one read per robot); a reason the rules let follow up asks once more after
it. It starts no git process, asks nothing of a session no window watches and keeps no timer of one, and ends the
task of a closed session at once (`SessionTask::closed`): its timers stop at the close, also while reads of it are in
flight, whose answers go to no task. Before, the task ended only once no read held its inbox, and a timer due meanwhile
woke it and asked again: of a session whose key was open again (a reopen, a window back on a slot leased again) a read
of the remote; of a repository that went away nothing but a wakeup (`begin` answered none), while on the E2E server's
clock of a deleted repository, which moves to each timer at once, the timers fired one after another (2988 waits of
one test of a full run). A task serves one epoch of its session: its reads take their tickets only of the epoch of its
first one (`TaskPort`), so a read whose `begin` the session answered after it opened anew under the same key
(`Actor::reopened` carries on with the same mailbox) is refused, never applied to the new lease.

The scheduler and the sessions wait on the clock of the session (`SessionClocks::of`): one `SystemClock` for every
session of the app (`OneClock`), a `TestClock` per worktree in the E2E server (`WorktreeClocks`), which stands still
until its test moves it (`POST /repositories/{id}/clock/advance`, `repo.advanceBackendClock(ms)`), so the time of one
test moves no session of another, and runs out once its repository is deleted (`TestClock::auto_advance`: it moves to
each timer that waits on it, so a wait with a deadline ends at once). `Clock::until(at)` answers `Elapsed`, a wall wait, or a signal that `advance` of the
test clock wakes (`sync_utils::clock::Wait`, a std `Waker`: `sync-utils` stays free of tokio, which `app-settings` and
`cli-tools` must not reach), and `runtime::sleep_until` waits on it with tokio. `scheduler_test.rs` drives every rule
on a test clock with scripted sources; `session_test.rs` pins the order of the answers and the writes.

#### Demand

A window tells its session what it shows and needs (`set_demand { subscription, demand }`, at most four times a second
and only a change, `src/model/demand.ts`): `Demand { focused, online, visibleBranches, visibleStacks, needed,
robotDetails, watchedRobots }`, each list held by the surfaces that show it (`demandReviewReadiness`, `showRobotDetails`, the rows
whose step waits for the readiness). Of the visible subjects the session asks the readiness only of those whose own next
step waits for it (`derive::wanted_readiness`, `domain_policy::readiness::wanted`, computed before each update of the
asks: whether a step waits for the readiness never depends on its answer), and of the subject of each start that runs
in the session, which waits for the review of the commits a sync rebuilt. The session keeps the demand of each
subscription, gone with it, and asks by their
union (`SessionEventKind::Demand`): the focus sets the cadence of the polls, offline polls nothing, `needed` (the Safe
Push popover and its click, the "Create pull request" dialog) is asked at once in a call of its own, the visible rows
and stacks are asked before the hidden ones, `robotDetails` are read only while demanded and dropped after, and
`watchedRobots` (the robots of no branch a window started, a Safe Push of a reviewed pull request) are polled with the
robots of the table. A press that must read a fact again asks the session, never the service: `refresh_facts {
repositoryPath, family, reason: manual | afterWrite, subject }` (the refresh buttons, Check Approvals Again, the rules
and the profiles a start reads, the robots after a `/patronus` comment, the review requests after one was opened on
GitHub) answers the version of the view after the patch of its read, which the page waits for.

#### The families

The robots of Patronus (`FactStore::robots`, `RobotsFact`): a list after the first committed table of a watched session,
then by the rules of [Load on Patronus](../../openspec/specs/branch/patronus/spec.md#load-on-patronus), and a poll of the running
robots the session matches to the tips of its table and of the watched robots of the demand (`facts::robots_digest`);
each robot keeps the number of the read or the write that wrote it, and a failed answer keeps the robots `Stale`. After
each answer the scheduler asks which running robots of the poll a failed required check dooms and the problems of the
failed robots of the table not known yet (kept by id, `RobotsView::problems`, which the card of the robot shows as it
opens, above its actions; the service keeps them for the process from the read ahead alone, whose request the details join, so they ask no problems of such a robot again), and a robot known running that an answer shows merged or failed is news: a
merge once the Patronus view of the robots it merged in stands (no derivation runs after it; at once without a table),
with the open pull requests its landing closes (`domain_policy::landed::pull_requests_to_close`, which the page has the
session close, `CloseLandedPullRequests`, and `brd robot` lists), a failure once its problems say whether for missing approvals. A landing
without a robot is news too, by the same rule (`repository_model::landed_closes`, `NewsEvent::Landed`): a push into the
target as it ends, the fetched baseline once per branch and tip, a merged pull request once per head, each pull request
told once by any landing; the session keeps what landed them for the comments of their close. The details of a robot (`facts.robotDetails`: its checks,
the progress Patronus folds of a running one, its profile, the problems of a robot not read ahead) are read while a surface of a window demands them, again when its
status changes and every 61 s while it runs, and dropped when no window demands them; a details answer puts on the
robot what a list doesn't name (`RobotsFact::details_answer`: the profile, failing while it runs). The page stores what
the patches bring (`applyRobotsFacts`, `src/stores/robot-details.ts`), tells each news once (`tellRobotNews`) and asks
no list, poll, problems or details of its own.

The GitHub pull requests (`facts.pullRequests` by branch and by the root of a whole stack,
`repository_model::pull_request_facts`): one GraphQL search per listing (`list_pull_requests`, in the GitHub
repository the host resolves), by the rules of [Refreshing](../../openspec/specs/branch/pull-requests/spec.md#refreshing): a
committed table at most once a minute, a focus after two minutes, a push of the app that pushed
(`SessionEventKind::PushEnded`, and once more five seconds later while GitHub shows an old head), a write of the app that
the next step reads and the refresh button. A listing that started before a write keeps what the write wrote; a created
pull request stays until a listing shows it, five minutes at most. After a listing, the rules of the bases of the open
pull requests someone approved are read once per session (`read_branch_rules`, one `GET rules/branches/<base>`); the
merge profiles of the target of the baseline when a start or its popover asks (`refresh_facts { profiles }`: `GET
/robot-start-supported`, cached by the Patronus service). The page stores the patches (`applyPullRequestsFacts`, the
profiles in the Patronus store) and asks the session (`refreshPullRequests`, `askBranchRulesAgain`, `askStartProfiles`).
A listing that shows the open pull request of a branch at a head that is not the remote tip the session knows (someone
else pushed to it) asks the fetch of that branch (`AppliedFacts::moved_remotes`, `moved_remote::MovedFetches`, once per
head by `domain_policy::refresh::moved_remote_fetch_due`): the scheduler hands it to the host beside the listing
(`FactSources::fetch_moved_remotes`), which runs `moved_remote::fetch_in_session` in a blocking step, as a push of the
branch runs in the session; the commits of others it brought are news (`NewsEvent::RemoteCommits`)
([Remote Status](remote-status.md#moved-remote-branches)).

The review readiness (`facts.readiness` by subject, a branch or `stack:<root>`; `repository_model::readiness_facts`):
the actor builds the ask of each subject from the view as the page sees it (the tip is the copy of its newest commit, a
whole stack only once its stack branch is `Built`; the pull request it starts from by
`domain_policy::pull_request::start_pull_request`, in the GitHub repository Patronus named) and expects its inputs before
each patch. The scheduler (`scheduler_readiness.rs`) asks what a surface needs and Check Approvals Again (`refresh_facts
{ readiness, manual, subject }`, new inputs) at once, each in a call of its own, then the shown subjects and after them
the hidden ones that wait for approvals of the same tip and start, at most four at a time, after one read of the answers
the object cache keeps (`kept_review_readiness`, on the blocking pool); a subject Patronus did not answer is asked again
five minutes later, and while Patronus does not answer the repository nothing is asked and a needed subject is
`Unavailable`. An answer that shows approvals arrived is news (`domain_policy::news::approval_news`).

The review requests of others (`facts.reviewRequests`, `repository_model::review_request_facts`): the pull requests that
wait for the user's review, sorted, listed by `review_requests_due` (a committed table at most once a minute, a focus
after two minutes, the refresh button, a poll five minutes after each answer and later after failures, none offline or
without a token GitHub accepts); a failure keeps the last list `Stale` (no token and a repository off GitHub drop it),
and the requests a listing adds are news (`NewsEvent::ReviewRequested`, `domain_policy::news::review_requested`), none in the first answer after a window began
to watch the session (`watched_anew`). While a subject waits for approvals, each
poll lists the pull requests too. While a window shows the Reviews view (`Demand::reviews`, [Reviews](../../openspec/specs/repository/reviews/spec.md)) every
list reads the rest of Reviews in the same GraphQL request (the teams' requests, the reviewed, the own, the pull
requests the user added by link, which the host keeps in `linkedPullRequests` of `repository-state.json`); the view
that shows asks at once when that rest is older than two minutes (`reviews_shown_due`). While its field holds words
(`Demand::reviews_searches`, `closed_search_words`), the closed pull requests the user reviewed or opened whose titles
have them are searched apart (`search_closed_reviews`, one GraphQL request of two searches) once the words stood
`CLOSED_REVIEWS_SEARCH_DELAY`, one search at a time, each answer kept `CLOSED_REVIEWS_KEPT` for its words; a closed
pull request's base is where it forked (the parent of its first commit), as the base of a merged one has its commits,
and its actions are read only. The fact keeps the rest through a
list without it, the requests the user answered with a comment, the reviews the app submitted (`write_review`, until
a list gives them) and the last pull request of every number, so the actions of a pull request a review window shows
(`Demand::review_windows`) stay. The view derives the sections (`domain_policy::reviews`) and the actions of each pull
request to review by `pull:<number>` (`domain_policy::actions::review_actions`, the target of the baseline from the
sync's `TableHeader::target_branch`; before Patronus answers, its Safe Push waits for it where the sync's
`LandingRemote::patronus` says Patronus knows the repository, so a menu has it in its place): no git of their own.

The sign-ins of the app's accounts (`facts.auth`, `Fact<AuthStatus>`: GitHub and YouTrack, where each token comes
from): one status of the app in every session, read through `FactSources::auth`, which asks the host's one reader
(`remote_facts::sign_in::SignIns::status`; `brd` has none and answers why). The scheduler (`scheduler_auth.rs`) reads
it by `auth_due` when a window begins to watch the session, on a focus by the rule of the lists, at once for the
refresh button and after a sign-in or a sign-out of any window, and never for a sync, a push or a poll: only the user
changes a sign-in. A sign-in is no operation of a session ([Running Operations](operations.md)): the command `sign_in`
of the app runs it, and once it changed an account its host has every session read the fact again
(`SignInHost::changed`, the one rule of both hosts `app_api::app::sign_in::account_changed`:
`Sessions::refresh_all(Auth, AfterWrite)`, after GitHub the pull requests and the review requests too, `Manual`) and
tells the windows without a session (`auth-changed`, on which they ask `get_auth_status`, the same reader). A reason that follows up (`auth_follows_up`: the button, a sign-in) asks once more after a read in
flight, which may have started before the token was kept. The page keeps the status of its window
(`src/stores/auth.ts`): the store of a session applies its fact with every view (`applyAuthFacts`, called by
`src/model/store.ts`), the window asks its session to read it again (`src/model/auth-facts.ts`), and a window
without a session reads it itself (`useAuthSync`).

#### The Patronus view

The Patronus section (`patronus_view.rs`): what the robots land and landed, the facts; what the rules decide over them
is written into the same view by `derive::decide_landing` (`landing` of each branch and whole stack: the hold,
`domain_policy::holds`; why a Safe Push or a Dry Run waits, `domain_policy::land`; the robot a start replaces; the push
an action can't make; `restarts` by robot id: what a restart does and why it waits), the rule in
[Patronus](../../openspec/specs/branch/patronus/spec.md#pushing-into-a-branch-whose-safe-push-runs). The reasons are codes with
their facts (`domain_types::reason::Reason`), worded by the page (`src/presenters/reasons.ts`) and by `brd`. Its inputs
besides the table
are the robots, the robot of each branch and whole stack (`match_robots`, by the rule of `domain_policy::robot_match`)
and what the deriver knows of the remote branches (`branch_table::RemoteFacts`: the remote tip, and whether the remote
has the branch by content). No
process when the hashes tell:
- the robot took its subject as it is: its tip, or its remote branch while that is up to date by content (a remote
  rebuilt on an older baseline included);
- a merged or running robot of a branch took a commit of it the branch built new ones on: its copy is a copy of a commit
  of the branch now (`BranchTable::copy_of`), and every commit below it has one;

else the robot landing and the robot span ask the content, one call each for every robot the memo lacks
(`ContentMemo`, by the robot, its commit, the tip of its subject and the commits of the candidate branches with their
copies): a view of the same state asks no git again. The memo also keeps the latest answer of each merged robot, what
the hashes told included. The memo is shared by the views of a session and the checks of its pushes, and locked only
to look up and to keep answers, never across the git of a view, so a push does not wait for the content walk of a view.
The frame of the session keeps of it what the view of the frame's table reads (`ContentMemo::frame_of`): the answers of
the questions of the listed robots over that table (`content_keys`) and the latest answer of each listed robot, not
the answers of states the table left (6.7 of 51 KB on the rows of `pnpm perf:table` with 33 merged robots the content
tells and ten states before, `a_frame_of_the_large_table_keeps_the_content_of_its_table_only`). A memo seeded from a
frame marks its answers (`MemoAnswers::from_frame`): the views read them, and the first derivation that needs one asks
git again, so the rules of the binary that reads the frame answer from its first derivation on; this costs the git of
one derivation once per start, only for robots the hashes don't tell, and no version of the rules to raise by hand.

One function makes the view of these facts (`view_of`), no git: the derivation asks git what the memo lacks
(`learn_content`) and then calls it (`patronus_view`, the app's and `brd`'s, a one-shot session and the robots a push
checks alike). The session calls it again whenever the robots, the table or the remote branches change and are not
what the derived view is of (`facts::PatronusFact::publish`, through `FactStore::publish_patronus` of every change the
actor derives on), the view kept while the inputs and the answers stay: the part is the view of the robots as they are,
`Stale` until the derivation of them answers. A merged robot the memo has no answer of for the branches as they are
landed what its latest answer says, of the branches as they were, which the readers judge against the branches as
they are (`LandedByView::knows`, `is_whole_of`); nothing without one. A running one the memo has no answer of lands
what the stack as it is now says. A git error of the content fails the derivation with the view of what the memo has
(`ContentFailed`, the answers that came kept): the session's part is `Stale` with why, derived again after the next
answer of Patronus, while `brd` and the checks of a push read that view, the failure in the log. `patronus_view_content_test.rs` pins the
processes: none for a robot at its tip or under new commits, one `cat-file --batch-check` and two `rev-list` after a
restack, none for the same state again, and the memo free while git runs (`the_memo_is_free_while_git_tells_the_content`).

The session derives the view itself (`facts::derive_patronus` = the matching of `domain_policy::robot_match`, which
names the robot of each branch and whole stack as `robotId`, and `patronus_view`; `PatronusFact`, the actor in
`runtime.rs`): when its table committed, an answer or a write of the robots came, or a push moved a remote branch,
and only when what the view is of changed (`patronus_inputs`: the observation that answered the table, the remote
branches as the session knows them, `session_remote`: the remote status of its table state, which a push writes, over
the table's, the fields of the robots the rule reads and which of them failed for missing approvals). One derivation at a time on the blocking pool (the content
walks run git, through the session's memo), its answer applied by its number; one asked meanwhile runs after it. The
part `patronus` of the view (`PatronusPart`) is `Loading` until Patronus answered and the first view is derived,
`Stale` while a newer one is derived (no row waits for it), `Unavailable` with why when the derivation failed without
an earlier view (`Stale` with the reason over one), and an answer of Patronus derives a failed view again. Its patch
carries the branches and stacks whose facts changed (`PatronusChange`), so the page keeps every other one as the same
object, and the page matches and asks nothing (`applySessionFacts` in `src/stores/patronus.ts`). `brd` derives the same
view of its own table, in its one-shot session (`OneShot::derive_patronus`, on its thread).

The landing needs of each branch (`BranchPatronus.landingNeeds`, `{state: unknown} | {state: known, refusals}`) are a
fact of the session with its inputs (`landing_inputs`: the baseline, the tip of each branch of the table by name and
the commits merged Safe Pushes landed as the derived view names them, `landed_commits`; a frame keeps the last answer
with its inputs, which answer a seeded session whose table has the same tips). The host computes them
(`SessionEnvironment::landing_needs`: `trial_check::landing_gate::landing_needs_of` through the object cache of the
repository, the E2E server's without one, holding its repository so a deletion waits for it; one trial session for
every branch, [Landing gate](#landing-gate)) on the blocking pool, one computation at a time, the newest inputs wanted
meanwhile next; the part names them for every branch once they are of the inputs of its view (its `landingNeeds`
state `Fresh`), `unknown` while they are computed (`Loading`) and after a computation that failed for them
(`Unavailable`), never an empty list; inputs that stay compute nothing again. `session_test.rs` pins the flow (the view
once Patronus answered, then the needs once, a missing declaration naming the running Safe Push, nothing again for the
same robots) and `facts_test.rs` the order of the computations.

#### The landing of a session

What the rules of `domain-policy` decide over the table and the facts is a part of the view too, which the session
derives (`repository_model::derive`, `action_view`), so the page words one answer and `brd` prints the same one (the
rules, one file each: [Rule Index](../contributing/code-map.md#rule-index)). Every rule reads the table as
`domain_policy::facts::Repository`, borrowed where it lives (`derive::repository` over the table state, `derive::
grouped_rows` over the grouping of `brd`), and the facts as `Fact<T>` with their state: a fact without a fresh answer is
a wait (`Pending`) or a confirmation, never a "no" ([Facts without an
answer](../../openspec/specs/branch/next-step/spec.md#facts-without-an-answer)). None of it runs git: the content walks are the
Patronus view's, the landing needs the host's.

- **The structure** of each branch (`BranchView.structure`): its declared parent (the `(parent/child)` prefix or the
  stack parent), its children, descendants, ancestors by effective base and main line, parked or not and its section;
  of a root its whole stack (`forking` while the stack forks, then the stack branch lands it; else a `chain` to its last
  branch not parked, `domain_policy::stack::whole_stack_of`, by the declared parent). `derive::place` sets it once per
  grouping (`TableState::apply`), the root again when its stack branch is reported, and a patch carries it only when it
  changed; the page splits the order into the rows of each section by it (`rowsOf`).
- **Over the Patronus view** (`derive::decide_landing`, with each derivation of the view, [The Patronus
  view](#the-patronus-view)): the hold of each branch and stack branch, why a start waits, the robot a start replaces,
  the push an action can't make, the restart of each robot.
- **With every patch** (`View::diff`), by the key of the subject (a branch, `stack:<root>`; a robot `robot:<id>` for its
  actions): the push orders (`pushes`, `domain_policy::push::branch_push`), the open pull request with its base and the
  code owners Request Review offers (`openPullRequests`), the decisions of the default starts (`lands`: the Safe Push
  with the default profile and the Dry Run, `domain_policy::land::decide` over `LandSources`), what landed
  (`landedStates`), the next step and the node (`nextSteps`), the actions with the reason of each disabled one
  (`actions`, over the steps just derived, the pushes, the lands, the pull requests and what landed) and the robots
  that need the user (`attention`, `domain_policy::attention` over the rows as they are: the robot of the row failed on
  the subject as it is, and nothing else holds the subject; the landing overview, Attention and the Dock badge list
  them). The pushes, the lands and what landed wait while a sync runs (its remote statuses come one by one; the patch
  of its end carries them); the steps, the actions and the attention don't (a branch that syncs is row 1). The actions
  carry the operations of the session too (`domain_policy::actions::with_operations`: its own intent `Running` or
  `Queued`, a rewrite `Waits` behind the holder of HEAD, a remote action `Busy` behind the holder of what it needs),
  derived again when an operation is admitted, steps on or ends; no sync disables a rewrite. A part equal to the one sent last is not sent again (`diff_keyed`, `PartialEq`), so a
  patch carries only the subjects whose answer changed; all of them for the 141 branches of `branch_table_large` take about 2 ms in a release build
  (`derive_budget_test.rs`, [Rendering Performance](rendering-performance.md#the-main-thread-of-a-sync)).
- **The plan of a start** (a click, its popover, any profile, a start without approvals): `prepare { repositoryPath,
  intent }` answers the `Plan` of a `Land` over the facts the session holds now, on its actor (`Sessions::read`,
  `operations::land::prepare`: `derive::land_decision`, the same `land::decide`, with the profiles it offers as
  `alternatives` and the `fingerprint` of the plan and its witness: the tips of the branches it lands and pushes and of
  their remote branches, their pull requests, their robots and the one it cancels); a read, no lock, no effect, no git
  process; the E2E server's route asks its session the same (`operations::engine::prepare`). The page runs a plan
  through `execute` on its fingerprint (`startPlanned` of `src/hooks/useSafePush.ts`; [Push and land](#push-and-land)):
  the engine prepares it again, then runs its `effects` in their order (the retarget of a pull request into a virtual
  branch, the cancel of the robot the start replaces, the push of the branches the effect names, the start), and its
  outcome is the toast (`src/presenters/outcome.ts`).
- **`brd`** derives with the same functions over what it read, the facts it doesn't read unknown: `brd status` and `brd
  safe-push --dry-run` the next step (`StepSources` of `derive::grouped_rows`), `brd safe-push` the plan of its start
  (`operations::land::prepare_one_shot` over its one-shot session: the first decision over what `needs(Land)` read,
  then the review and the rules it waits for, read once, then the decision again, with the landing gate and the target
  check it ran; its flags are the allowances of the intent),
  `brd status` and `brd robot` what landed. The check of the app's push (`push_guard`) decides by the same rules on the
  table of the last sync; a start, a restart and a cancel of the app are decided again by the engine before their
  effects. The
  scenario table runs each case through both sides
  (`crates/bd-remote/src/scenario_test.rs`: the derivation of a session over the table state of a sync and a
  `FactStore` fed as a host feeds it, then `brd safe-push --dry-run` and its start) against one expectation.
- **The words**: a reason is a code with its facts (`domain_types::reason::Reason`, `ActionBlocker`), worded by the page
  (`src/presenters/`) and by `brd` (`start_refusal_text`, `bd-core/src/next_step_summary.rs`); the catalogs
  `crates/domain-policy/reasons.json` and `actions.json` name every code, and the tests of the presenters word each.

### Index policy

When a rewrite changes HEAD's tree, the index has to follow. Otherwise `git status` shows the rewrite reversed as
staged changes. Two kinds of rewrite change it, and each has its one writer of the index:

- **Drop, unapply: the move of the files.** The branch moves with its files and its index ("The files of a move",
  `move_branch_and_files_carrying`), after the dry run of the files on the paths the drop changes: a local change
  there, staged or not, refuses it (`MoveBlocked`).
- **Amend: stage the amended files.** HEAD now holds the working-tree versions of the selected files, so exactly
  those are staged (`IndexUpdate::FromWorktree` in `crates/git-ops/src/rewrite_guard.rs`: `update-index --add
  --remove -z --stdin`, which records their stat data), like `git commit -- <paths>` does. Other staged changes stay
  staged. A failure after the ref moved needs a concurrent `git add` and is rare. It is returned as an error with a
  recovery hint (`git reset -q`).

Every other rewrite keeps HEAD's tree (reword, squash, the fold of fixups, the move of a hunk) and leaves the index
alone (`IndexUpdate::Unchanged`). That is held by code, not by the callers: `rewrite_plan::prepare_plan`, which gives
the `PreparedRewrite` that moves a branch without its files, refuses a plan whose HEAD would get another tree as
`RewriteRefused` (`a_plan_that_would_change_the_tree_of_head_is_refused_and_leaves_the_index`), and the drop's new
history (`prepare_drop_commits`, `RewrittenHistory`) has no move of its own.

### Key Decisions

1. **Decision**: `git replay` for content rewrites (amend, drop).
   **Rationale**: it applies commits in memory, never touches the working tree, and needs one process per run of
   commits. The cost: the committer of replayed commits is the current user, as with `git rebase`.

2. **Decision**: our own `fast-import` writer for reword and move.
   **Rationale**:
   - `replay` cannot change messages;
   - `commit-tree` costs one process per commit and gets the date only as unix seconds, losing the timezone;
   - `fast-import` writes exact `author`/`committer` lines and `data <len>` messages.

3. **Decision**: refuse a range that contains merges.
   **Rationale**: `replay` dies with "replaying merge commits is not supported yet!", and the writer recreates a
   single parent. The previous `rebase --autosquash` fallback touched the working tree and flattened the merges.

4. **Decision**: Update Project writes the working tree with a guarded two-way `read-tree -m -u`, the only exception to
   invariant 1. Its undo runs the same command and guards in the other direction (N to H), not a second mechanism.
   **Rationale**:
   - `pull --rebase`, `rebase --autostash` and `stash` + `checkout` write every file of the rebase, stop halfway on a
     conflict and leave the user in a rebase, or a stash pop conflict, that the app can't finish;
   - replaying in memory first turns a conflict into a result with nothing changed, and the dry run on an index copy
     proves the files can follow before the branch moves;
   - two-way `read-tree` touches only the paths that differ between the old and the new HEAD, so unrelated local
     changes survive without being stashed;
   - two-way `read-tree` is symmetric: from N back to H, the dry run refuses every path the user edited after the
     update, so the undo is as safe as the update. Only the ignored-files check must run on the swapped trees, because
     files that the update deleted come back.

5. **Decision**: do not use `git history` (2.54+, experimental).
   **Rationale**:
   - `drop` updates the index and the working tree;
   - `reword` opens an editor and changes one commit per run;
   - it does not support merges.

6. **Decision**: our own transaction, rather than `replay --ref-action=update` or `fast-import` updating the branch.
   **Rationale**:
   - only our transaction checks the old value of the checked-out branch;
   - it writes a reflog message;
   - it combines related refs atomically;
   - it deletes the temporary ref in the same step.

7. **Decision**: push with `--force-with-lease=refs/heads/<branch>:<expected>`, where `<expected>` is the remote head
   of the status the user saw (the app's row, the sync `brd push` runs first, the status `brd push --remote` computes,
   `--expect-remote`) ("Push lease"). A rejected push fetches the branch and reports what the remote has now.
   **Rationale**: a virtual branch is rebuilt on every sync, so the push must force. The lease refuses to overwrite a
   remote branch that changed since the user looked, and a background fetch shows up in the status as commits a push
   drops, which a bare lease on the remote-tracking ref would replace silently. Leasing on the commit Branch Deck last
   pushed instead (an earlier design, `refs/branch-deck/pushed/`) made a branch stuck: once someone else's commit was
   fetched, every push was rejected, even a Force Push the user confirmed and even after the commit was brought into
   the branch.

8. **Decision**: commands that talk to a remote (push, the fetch for Update Project, the review fetch, `git lfs fetch`
   and `git lfs pull`) go through `execute_remote_command` in `crates/git-ops/src/remote_command.rs` (the variants with
   progress in `crates/sync-core/src/remote_command.rs`, on the same config). It adds
   `-c credential.interactive=false -c http.lowSpeedLimit=1000 -c http.lowSpeedTime=30`, `GCM_INTERACTIVE=never` and
   `LC_ALL=C LANGUAGE=` on top of the executor's `GIT_TERMINAL_PROMPT=0`.
   **Rationale**:
   - the user's credential helpers (osxkeychain, Git Credential Manager, `gh auth git-credential`) keep working, so
     stored HTTPS credentials are used. The earlier `-c credential.helper=` disabled them, and an HTTPS remote that
     needed credentials failed;
   - nothing may ask for new credentials: the app has no terminal, and a hidden prompt would block forever;
   - a transfer that stalls below 1000 bytes/s for 30 s is aborted instead of hanging on a dead connection;
   - the C locale keeps the `--progress` lines untranslated, so the fetch and push progress can be read (IDEA runs
     every git command in an English locale for the same reason). An unknown locale falls back to C as well.

   SSH is left as configured. The app started from Finder has no controlling terminal, so ssh fails instead of
   prompting. Forcing `GIT_SSH_COMMAND="ssh -o BatchMode=yes"` would override `core.sshCommand` and break
   `SSH_ASKPASS` prompts.

   SSH has no low-speed abort, so a fetch the user waits for and may abandon (the review fetch) runs through
   `execute_remote_command_with_progress_until`: killed after 120 s without a stderr line, or on cancel. The review
   fetch also passes `--refmap=` and `--no-prune`, so fetching a pull request never moves or prunes a
   remote-tracking ref of origin.

9. **Decision**: a conflicting update is resolved in a session of objects and refs, one round per commit, not in a
   rebase of the working tree.
   **Rationale**:
   - in a shared working tree, `git rebase` and `git stash` move files under the other sessions and take their
     changes; a session writes the working tree only at the finish, through the guarded update;
   - all state in git (a ref, a state commit, notes) survives a context compaction of the agent and a crash, and every
     step is one compare-and-swap; the copies are rebuildable;
   - the fixed committer makes every step repeatable, at the cost of invariant 5's current time.

## Performance

| Operation | Before | After |
|---|---|---|
| Reword or move of n commits | n `commit-tree` + n `merge-base --is-ancestor` | 1 `log` + 1 `cat-file` + 1 `fast-import` + 1 `update-ref`, plus the guard |
| Drop k commits from a range of n | up to n `merge-tree` + n `commit-tree` + `reset` | at most k `replay` + 1 `update-ref` + 1 `read-tree` |
| Amend into a non-HEAD commit | n `merge-tree` + n `commit-tree`, or a rebase | 1 `merge-tree` + 1 `fast-import` + 1 `replay` + 1 `update-ref` |
| Squash the fixups of a range | a terminal `rebase -i --autosquash` | 1 `log` + 1 `rev-parse` for the plan, then the squash, with one `cat-file` more if messages are combined |
| Move a hunk across n commits | `commit-tree` plumbing by hand, per commit | 1 `log` + the guard + 1 `cat-file` + 1 `diff-tree` (+ 1 `cat-file` of two blobs) + 1 `fast-import` + 1 `merge-tree --stdin` + 1 `diff-tree --stdin` + 1 `patch-id` + 1 `fast-import` + 1 `update-ref` |
| Squash k commits into one, n commits after it | a terminal `rebase -i` | 1 `log` + 1 `cat-file` + 1 `merge-tree --stdin` (k merges) + 1 `fast-import` + 1 `replay` + 1 `rev-list` + 1 `update-ref` |
| Sync of a branch whose n commits are copied, m of them merged | m `merge-tree` + n `commit-tree` | 1 `merge-tree --stdin` + 1 `fast-import` (a conflict: 1 `merge-tree` more and the conflict analysis, 1 `update-ref` per sync for the refs that keep the copies before the conflicts; none of these for a conflicting branch that did not change, whose copies and view the object cache remembers) |
| Sync notes for n created commits | n `notes add` | 1 `fast-import` per sync |
| Existing virtual branches of a sync | 1 `show-ref` per branch | 1 `for-each-ref` per sync |
| Update check inside a sync, p paths changed by the update | an index copy, a full `update-index --refresh` and a dry run: grows with the index | unchanged state: 2 `merge-base` and an `lstat` per path, the guards, the upstream and the commits from the sync's `RepoFacts`; new state: + `rev-list`, `replay`, `diff-tree`, `cat-file`, `hash-object` of the paths not seen yet |
| The repository facts of a sync | the guards, the current branch, `remote`, the upstream and the baseline commit read again by the update check, the archive step and the detection, 15–17 processes | the directories (1 `rev-parse`, none under `brd` and in the app's session, whose git carries them) + 1 `symbolic-ref` + `remote` (none in the app's session while its config stays as it is) + 1 `for-each-ref`; 1 `rev-parse` more for an upstream that is no `master` or `main` |
| Conflict view | `ls-tree` + `cat-file` per revision, 1 `show` per missing commit | 1 `merge-tree` + 5: 1 `rev-list` (merge base and divergence), 2 `log`, 1 `cat-file` for all contents, 1 `diff-tree --stdin -p` for all patches; none, not even the merge, for a view the object cache remembers (`conflict_info`) |
| Remote status of a branch in a sync | 1 `rev-parse` + 1–6 walks and checks | none for a branch without a remote branch: its unpushed commits are the commits the sync built (`RemoteStatusMemo::status_of_built`); none when the branch, its remote and the baseline did not move since a status of this process; else none from the object cache for the same commits (`brd sync`), or 2 walks (the fast-forward from the walk of the remote side), none when the remote branch is at the branch's tip, the remote tips read with the branches; for remote commits without a copy in the branch 2–4 more of `patch_equivalents` (their paths, one `log` limited to them, the patch ids of the commits with the same paths) instead of the patch ids of every baseline commit above the remote branch; 2 more to tell an amend from a rebased copy; 1 `reflog` per sync for the push times of all branches, read only when a status needs one |
| A round of `brd update --continue`, n commits left | a terminal `rebase --continue` per commit | about 18 processes (guards, reads, 2 `fast-import`, 1 `update-ref`, 5 for `blocked_paths`; the planned 9 not reached) + 1 `replay`, ⌈log₂ n⌉ more only for a new conflict |
| File counts of an expanded branch of n commits | not shown | 1 `diff-tree --stdin` for the commits the object cache misses, none for a branch seen before |
| Patches of a list of n commits, before their review | 1 `diff-tree -p` per commit at its first diff | 1 background `diff-tree --stdin -p` for the commits the patch store misses, none for a list seen before |
| Review pre-check of k branches | 1 `git log --name-only` and 1 request per branch, cached in memory by the commits | 1 `log` for all, 1 `diff-tree --stdin` for the commits the object cache misses, 1 request per branch whose kept answer (by paths and reviews) doesn't hold |
| Review of a pull request | the browser | both commits local: 3 processes (`cat-file --batch-check`, `merge-base`, `log`); else 2–4 more to find the source, 1 `fetch` (2 for a mirror behind GitHub), at most 2 for the head state; then 1 `diff-tree` for the files and 1 for the patch |
| Materialize queue candidate (`brd series materialize`) | detached worktree + `git cherry-pick` per commit | 1 `for-each-ref` (active series) + k `rev-list --cherry-pick --right-only` + 1 `for-each-ref` (candidate ref CAS) + 1 `cat-file` + 1 `config` (`commit.gpgsign`) + 1 `CommitChain` (`merge-tree --stdin` + `fast-import`) + 1 `update-ref` (`branch-deck: series-materialize`); `--drop-ref`: 1 `for-each-ref` + 1 `update-ref` (`branch-deck: series-materialize-drop`, 0 `update-ref` when already absent); writes only `refs/branch-deck/queue-candidates/*`, zero working tree writes, zero commit hooks |

### Process budgets

Every git process of an operation is pinned, by subcommand, in `crates/sync-core/src/process_budget_test.rs` (a core;
`an_update` in `crates/update-core/src/process_budget_test.rs`, the checks in `crates/trial-check/src/process_budget_test.rs`,
the text of a new pull request in `crates/remote-facts/src/process_budget_test.rs`, the counts and the fixtures of all
four from `test_utils::process_budget`)
and `crates/bd-cli/src/process_budget_test.rs` (a whole `brd` command, its context and its config included), one test
per operation on a small fixture (two branches of three commits, unless the test says otherwise). A change that saves a
process lowers a number there, so the diff of the assert names the process that went away; a change that adds one must
raise it. The totals, when each test was first pinned (the audit of the git layer, 2026-10-17; the tests marked * later
in it; † with the remote statuses or the conflict chains in the object cache, 2026-10-18, first pinned is the code
before it; ‡ with the stack branches, 2026-10-18; § with the landing of a stacked branch by `brd safe-push`, 2026-10-18,
first pinned is the refusal before it, whose trial build alone opened a second trial session; ¶ with the Safe Push of
the whole stack, 2026-10-18; ** with the whole stack in the app, 2026-10-18) and now:

| Operation | Test | First pinned | Now |
|---|---|---|---|
| First sync | `a_first_sync` | 37 | 22 |
| Unchanged sync | `an_unchanged_sync` | 25 | 12 |
| Unchanged sync of a conflicting branch, without / with the object cache | `an_unchanged_sync_of_a_conflicting_branch` * | 20 / 13 | 19 / 12 |
| A branch that conflicts after a clean commit, with the object cache: its first sync, each next one | `an_unchanged_sync_of_a_conflict_after_a_clean_commit` † | 34, 14 | 35, 12 |
| Unchanged sync of a pushed and a fetched branch in a new process (`brd sync`): the first, each next one | `an_unchanged_sync_of_pushed_branches_in_a_new_process` † | 16, 16 | 15, 13 |
| First sync of a stack that forks (three branches and the stack branch) | `a_first_sync_of_a_forking_stack` ‡ | 30 | 30 |
| Unchanged sync of a stack that forks, the same process / a new one with the object cache | `an_unchanged_sync_of_a_forking_stack` ‡ | 12 / 12 | 12 / 12 |
| Trial sync (the core of `brd check`), empty / filled object cache | `a_check` | 18 / 16 | 18 / 16 |
| Trial sync after a sync | `a_check_of_synced_branches` * | 16 | 15 |
| The checks of a session after its open: the first, each next one | `the_second_check_of_a_session` * | 4, 0 | 4, 0 |
| Amend into an older commit | `an_amend` | 19 | 17 |
| Unapply a branch, its files following (the build checked, the dry run of the files; 2026-10-21) | `a_drop` | 19 | 35 |
| Undo an unapply (2026-10-21) | `an_undo_of_an_unapply` | 20 | 20 |
| Reapply an unapplied branch, its prefixes restored (2026-10-21) | `a_reapply` | 39 | 39 |
| Undo a reapply (2026-10-21) | `an_undo_of_a_reapply` | 20 | 20 |
| Squash two commits | `a_squash` | 18 | 14 |
| Squash fixups | `a_squash_of_fixups` | 31 | 24 |
| Update check, Update Project | `an_update_check`, `an_update` | 20, 38 | 20, 38 |
| Update Project that conflicts, two twins and a real conflict: the pairing once, no lock; the first conflict instead of the outline of the whole branch: 1 less (2026-10-25); the twins paired before the replay, by their patch ids first, so one `replay` less and a `diff-tree` with a `patch-id` more (2026-10-29) | `a_conflicting_update_pairs_its_commits_once` | 30 | 30 |
| The core push of two branches of a stack (`PreparedPush`; first a push per branch; the size check since 2026-10-25: 3 more) | `an_atomic_push_of_a_stack` * | 8 | 7 |
| The text of the app's pull request of the whole stack (`read_new_stack_pull_request`) | `the_text_of_a_new_pull_request_of_the_whole_stack` ** | 1 | 1 |
| What a merged robot landed after a change below its commit (`robot_landings`, 2026-10-18) | `the_landing_of_a_merged_robot_after_a_change_below_its_commit` | 8 | 8 |
| The target conflict check of a Safe Push start without its fetch, clean / one conflicting commit (2026-10-19) | `a_target_conflict_check` | 2 / 6 | 2 / 6 |
| `brd check`, with `--build` of two paths | `a_check`, `a_check_with_a_build` | 20, 26 | 20, 23 |
| `brd push --dry-run` (the size check since 2026-10-25: 2 more) | `a_push` | 54 | 27 |
| `brd safe-push --dry-run` (the fetch and the replay of the target conflict check since 2026-10-19: 8 more) | `a_safe_push_check` * | 57 | 40 |
| `brd safe-push --dry-run` of a stacked branch, with its trial build alone | `a_safe_push_check_of_a_stacked_branch` § | 40 | 43 |
| `brd safe-push --whole-stack --dry-run` of a stack that forks (three branches and the stack branch) | `a_safe_push_check_of_the_whole_stack` ¶ | 39 | 47 |
| `brd fold` | `a_fold` | 36 | 30 |
| `brd pick --from --follow` (2026-10-18; the grouping before the move, 2026-10-19; the check before the lock, its witness under it, 2026-10-23) | `a_pick` | 54 | 66 |
| `brd pick --dry-run` of a fast-forward into a branch the target has: the dependency check (2026-10-19) | `a_pick_into_a_branch_the_target_has` | 28 | 28 |
| `brd lease get` in a lease, of a free slot (2026-12-26) | `a_lease_get_in_a_lease` | – | 6 (macOS); 7 |
| `brd lease get` of a free slot, then `brd lease return` (2026-10-19; on macOS the get without its `status` and the return with a `check-ignore` since 2026-12-07) | `a_lease_get_and_return` | 5, 4 | 4, 7 (macOS); 5, 6 |
| `brd status` (the push URL of `origin` for `landed_by` since 2026-10-18) | `a_status` * | 10 | 8 |
| `brd status` of a stack that forks | `a_status_of_a_forking_stack` ‡ | 7 | 8 |
| `brd robot`, `brd request-review --push --dry-run` (its sync since 2026-10-26: whether the remote lacks the branch, D5), `brd group --dry-run` | `a_robot`, `a_request_review_check`, `a_group_dry_run_with_a_description` * | 8, 11, 11 | 8, 14, 11 |

`brd sync` runs the processes of its core and one `rev-parse` for its context (`a_sync_with_the_prefix_of_the_config`).
On a clone of a monorepo (217 commits ahead of the baseline in 38 stacked groups, 16 of them conflicting), a release
`brd` before the audit and after it, the same outputs, the processes `brd -v` counts and the median wall time of three
runs on a loaded machine (noisy):

| Command | Before | After |
|---|---|---|
| `brd sync`, every branch built | 254 processes, 3.5 s | 168, 2.1 s |
| `brd sync`, nothing changed | 228, 2.3 s | 36, 0.45 s |
| `brd status` | 11 | 7 |
| `brd commits`, warm object cache | 13 | 11 |
| `brd check`, cold / warm object cache | 72 / 53 | 50 / 31 |
| `brd push --dry-run` of one stacked branch | 245 | 39, 0.58 s (148 right after the object cache was emptied) |
| `brd push --all --dry-run` | 238 | 37 |

An unchanged sync reads every fact once (`RepoFacts`, `ConfigSnapshot`) and asks git nothing for a clean branch whose
commits, remote and baseline did not move. Its 36 were about 13 fixed reads, the remote status walks of the 5 branches
whose remote tip differs from the local one (12 `rev-list`, 5 `reflog`), and the chains of the conflicting branches,
copied again (3 `merge-tree --stdin`, 3 `fast-import`; see "Follow-ups"). Since the remote statuses are kept in the
object cache (`remote_status`), a `brd sync` of commits that did not move walks no branch: on the same clone with the
remote branches of 2026-10-18 (14 of the 38 branches on the remote), an unchanged `brd sync` ran 32 processes before
(10 `rev-list`, 3 `reflog`; 0.47–0.92 s) and 20 after (the 13 fixed reads, one `reflog` for the push times of all
branches and the chains of the conflicting branches; 0.14 s), the same output. Since the conflicting branches take
the copies before their conflicts from the object cache (`conflict_chain`), measured with `pnpm perf:monorepo` on that
pin: an unchanged `brd sync` 20 → 14 (no `merge-tree`, no `fast-import`: the 13 fixed reads and one `reflog`),
`brd push --dry-run` of one branch after it 23 → 17, `--all` 21 → 15; the full sync 162 → 163 (one `update-ref` for the
refs that keep the copies), every output the same.

The stack branches (2026-10-18), on the same clone: its one stack that forks (11 branches, 63 commits) conflicts at
its first commit, as its root does, so a full `brd sync` ran 162 processes before and 163 after (the stack branch's
`merge-tree --stdin`, one merge), an unchanged one 20 and 20, `brd status` 7 and 7; the outputs are the same but for
`stacks`. Under a load of 64–117 the wall times of alternating runs overlap (a full sync 1.3–9.0 s before, 1.2–6.3 s
after; an unchanged one 0.16–2.8 s and 0.14–0.61 s). That was measured on the code before the conflict chains above;
with both, a full `brd sync` runs 164 (the stack branch's merge and the conflict refs' `update-ref`), an unchanged one
14 and `brd status` 7, the outputs those of each alone. A stack branch that builds runs its chain beside the branches:
about one merge per commit whose parent tree differs, in the first sync after a change only.

### Measuring on a large repository

The process budgets pin a small fixture; what a change saves on a real history is measured with `pnpm perf:monorepo`
(`scripts/perf/monorepo.mjs`, its header lists the commands) on a clone of a large repository pinned at two commits,
so two builds of `brd` see the same state:

```bash
pnpm perf:monorepo pin --source <repo> --head <commit> --base <commit> --prefix <prefix> --dir <work>
pnpm perf:monorepo measure --dir <work> --bd <release bd> --out <work>/after --push <branch>
pnpm perf:monorepo measure --dir <work> --bd <release bd> --out <work>/after-count --push <branch> --count
pnpm perf:monorepo summarize <work>/after <work>/after-count
pnpm perf:monorepo compare <work>/before <work>/after
```

- `pin` makes a shared clone without a working tree (`master` at the head, `origin/master` at the base, the stack
  parents, issue groups and pushed marks of the source, a push remote whose branches are the clone's remote branches)
  and keeps its refs and config; `reset` and every full step restore them and delete the object cache.
- `measure` runs the steps in order, each on the state the one before left: a full sync, an unchanged sync, `status`,
  `commits` and `check` with a cold and a warm object cache, `push --dry-run` of one branch and of all. Three runs each;
  the processes are the "git processes" line of `brd -v`, the count of the executor by subcommand, and the wall time is
  noisy on a loaded machine (`load.txt` keeps the load of each step).
- `--count` runs each step once with `BD_GIT` set to `scripts/perf/git-count.sh`, which records every git process `brd`
  starts: it finds the `git version` of the discovery and the `git var GIT_ATTR_SYSTEM` of the first update check that
  checks a tracked file outside the executor's count, and nothing else.
- `compare` checks that the first run of each step printed the same in two measurements, the path of the binary in the
  push hints aside: a change of the git layer must not change what `brd` says.
- Use a release build (`cargo build --release -p bd-cli --bin bd`); build the base commit's `brd` in another checkout
  or a `brd lease` slot.

## Follow-ups

- **Replay conflicts**: `replay` reports a conflict only by its exit code, so the error does not name the commit or
  the files yet.
- **Mapping notes** live on the default notes ref (`refs/notes/commits`), so they show up in the user's `git log`.
  Moving them to a private ref needs a migration that reads both refs.
- **Resolve notes across rewrites**: a store keyed by the landed key, if the app shows "resolved by an agent".
- **The lock span left** ("Lock spans"): `brd update --continue`, whose round and finish run under the lock. It would
  compute on the oids it read and hold the lock only for the witness and the write, as the start of a resolve session
  does (`prepare_session_start`).
- **SSH stalls**: the low-speed limits apply to HTTP only. A dead SSH connection is bounded only by the user's
  `ServerAliveInterval`.

Left out of the audit of the git layer on purpose, the gain smaller than the noise or the risk:

- **Typed ids**: an `ObjectId` newtype, binary keys of the object cache and a shared `Arc<Commit>` would touch nearly
  every signature, and new cache keys would make every user's cache cold once. Ids stay full hex `String`s, checked
  where they come from outside (`is_object_id`).
- **sync-core in directories**: grouping its modules into directories changes every `sync_core::` import of the
  workspace (re-exports are not allowed), while `lib.rs` changes with almost every feature. Its `//!` index groups the
  modules by area instead.
- **`update_resolve.rs` and `update_branch.rs` split**: both change often; the import cycle between them is gone since
  `current_worktree` moved to `git_ops::revs`.
- **One walk for the remote status**: its walks differ in their ranges on purpose (`^baseline`), and the walk saved
  would be a cheap one.
- **The landing check reads `HEAD ^base` again** (`read_local` in `crates/git-ops/src/landed_pairing.rs`): one `log` per sync
  of a fresh process while an update is pending, though the commit list of the sync has those commits.
- **`fastimport.unpackLimit=0`** (a `fast-import` keeps its pack, however small, instead of an `unpack-objects` into
  loose objects; measured 2026-10-24 with `pnpm perf:monorepo` on two clones of the IntelliJ monorepo pinned at
  `86be3572..7dfac19d`, load 8): on a fresh clone the `fast-import` time of a warm check fell from 135-154 to 78-82 ms,
  but a pack is a file every lookup of a missing object reads, and nothing packs them in a repository like that one
  (`maintenance.auto false`, `gc.auto 50000`). After 300 more `fast-import`s, 306 small packs against 854 loose
  objects: an unchanged sync 0.11 -> 0.17 s, `commits` warm 0.79 -> 0.89 s, `check` warm 1.53 -> 1.70 s, cold 2.68 ->
  3.07 s. git unpacks below 100 objects for this reason; the app keeps the default.

## References

- Implementation: `crates/git-executor/src/git_info.rs`, `crates/git-executor/src/git_command_executor.rs`,
  `crates/git-ops/src/remote_command.rs`, `crates/sync-core/src/remote_command.rs`, `crates/sync-core/src/push.rs`,
  `crates/sync-core/src/push_lease.rs`, `crates/git-ops/src/rewrite_guard.rs`, `crates/git-ops/src/ref_transaction.rs`,
  `crates/git-ops/src/commit_writer.rs`, `crates/git-ops/src/reword_commits.rs`,
  `crates/git-ops/src/rewrite_plan.rs`, `crates/git-ops/src/replay.rs`, `crates/git-ops/src/amend_operations.rs`,
  `crates/git-ops/src/squash_commits.rs`,
  `crates/history-rewrite/src/autosquash.rs`, `crates/git-ops/src/update_branch.rs`, `crates/git-ops/src/worktree_update.rs`,
  `crates/sync-core/src/baseline.rs`, `crates/update-core/src/update_project.rs`, `crates/git-ops/src/update_resolve.rs`, `crates/git-ops/src/resolve_check.rs`,
  `crates/git-ops/src/merge_tree_output.rs`, `crates/update-core/src/resolve_session.rs`,
  `crates/update-core/src/resolve_copies.rs`, `crates/history-rewrite/src/regroup.rs`, `crates/history-rewrite/src/repository_lock.rs`,
  `crates/object-cache/src/cache.rs`, `crates/git-ops/src/commit_files.rs`; the module maps in
  `crates/git-ops/src/lib.rs`, `crates/sync-core/src/lib.rs`, `crates/update-core/src/lib.rs`,
  `crates/trial-check/src/lib.rs` and `crates/remote-facts/src/lib.rs`
- Tests: `crates/git-executor/src/worktree_safety_test.rs` and `git_usage_scan_test.rs` (the scans of the git argument
  lists),
  `crates/sync-core/src/process_budget_test.rs`, `crates/update-core/src/process_budget_test.rs`,
  `crates/trial-check/src/process_budget_test.rs`, `crates/remote-facts/src/process_budget_test.rs` and
  `crates/bd-cli/src/process_budget_test.rs` (the process budgets)
- Specs: [Commit Row](../../openspec/specs/commit/commit-row/spec.md), [Commit Files](../../openspec/specs/commit/commit-files/spec.md),
  [Move Commits](../../openspec/specs/branch/move-commits/spec.md),
  [Amend](../../openspec/specs/commit/amend/spec.md), [Squash](../../openspec/specs/commit/squash/spec.md),
  [Squash Fixups](../../openspec/specs/commit/fixups/spec.md),
  [Unapply](../../openspec/specs/branch/unapply/spec.md), [Update Project](../../openspec/specs/repository/update-project/spec.md),
  [Agent CLI](../../openspec/specs/cli/agent-cli/spec.md), [brd update](../../openspec/specs/cli/update/spec.md)
- Related docs: [Virtual Branches](virtual-branches.md), [Integration Detection](integration-detection.md),
  [Async Patterns](async-patterns.md)
- Git manuals: `git help replay`, `git help fast-import`, `git help merge-tree`, `git help read-tree` (two-way merge,
  `-u`, `-n`), `git help fetch` (`--porcelain`), `git help merge-base` (`--fork-point`)
