# Git Rules

**Status:** Active  
**Updated:** 2026-11-23  
**Tags:** [git, rust, bd, safety]

## Summary

The hard rules of the git that the app and `brd` run, each with the test that enforces it where there is one. The
flows and the reasons are in [Git Operations](../design/git-operations.md) (open the section a rule links); how to
add an operation across the layers is [Adding a Git Operation](adding-git-operation.md). [AGENTS.md](../../AGENTS.md)
("Git Operations") keeps one line per rule and links here.

## Git 2.54+

Git 2.54 is the minimum (`MIN_VERSION` in `crates/git-executor/src/git_info.rs`), checked when git is discovered, on every platform.

## Executor

All git runs through `GitCommandExecutor` ([Executor](../design/git-operations.md#executor)). It adds
`-c core.quotePath=false -c color.ui=never -c log.showSignature=false -c i18n.logOutputEncoding=UTF-8`, sets
`GIT_TERMINAL_PROMPT=0` and `GIT_OPTIONAL_LOCKS=0` (only the `status` of a lease slot may write its index), strips inherited `GIT_DIR`/`GIT_WORK_TREE`/`GIT_INDEX_FILE`/
`GIT_NOTES_REF`, empties `GIT_NOTES_DISPLAY_REF` (`%N` shows only the mapping notes, or an explicit `--notes=<ref>`)
and gives git a null stdin unless the call pipes one; callers don't add `--no-pager`. A git with an environment,
stdin, accepted exit codes, a timeout, streamed stdout, progress or a reply protocol is `git.cmd(&args, repo)` with
`.env`, `.stdin`, `.accept`, `.timeout` and one finisher (`.text`, `.bytes`, `.lines`, `.output`, `.status`,
`.stream`, `.stream_progress`, `.progress`, `.interactive`), all on one spawn core; the only shorthands are `execute_command` (`.text`),
`execute_command_lines` (`.lines`) and `execute_command_with_status` (`.status` as text). The executor knows no git
beyond that: a rev or ref fact (`resolve_tree_id`, `ref_exists`) is a git-ops function. It carries what its operation
read once (`with_fact`): the repository's directories (`git_ops::revs::with_dirs_of`), so a step asks `known_dirs`,
`git_common_dir` or `current_worktree` instead of its own `rev-parse`. Test fixtures run git through
`test_utils::git_test_utils::git_command()`, which removes the repository variables a hook or `rebase --exec`
exports (`git_command_test.rs` fails on a raw `Command::new("git")`).

## Scan tests

The scan tests (`crates/git-executor/src/git_usage_scan_test.rs`, on the sources as `source_scan_test.rs` reads them
for the worktree safety scan too: `production_sources`, the production part of `src-tauri` and of every crate but
`test-utils`, whose fixtures run git through `git_command`): git starts only in `GitCommandExecutor` (and
`git_info.rs`'s discovery); the brd crates (`crates/bd-*`) and src-tauri start no git of their own; no `--no-pager`, no `credential.helper=`; `update-ref` only in
`ref_transaction.rs`; `cat-file --batch*` only in `cat_file_batch.rs`; `--name-only`, `--name-status` and `--raw`
only with `-z`; paths after `--` only with `--literal-pathspecs`; `push`, `fetch`, `ls-remote` and `git lfs` only
through `execute_remote_command*`. The concurrency scan on the same sources (`concurrency_scan_test.rs`): no guard of an
async mutex or `RwLock` (`let … = ….lock().await`) lives across another `.await` of its scope (a read others wait for
is one shared future, not a mutex), no guard of the repository lock, nor of any other file lock (a lock is the call of
any function of the scanned sources whose answer holds a `RepositoryLock`, whatever its name: `lock_file`,
`StateFile::lock_at`, the locks of a lease and of the companions, a wrapper of one, a type that holds one by a field, a
variant or an alias such as `CloneTurn` and `PressureTurn`, in an `Option`, a `Result`, a `Vec`, a `Box` or a tuple,
also behind a reference, or a closure that answers one; held by a `let`, an `if let`, a `while let` or a `match` on it, a
parameter by value or by reference, an assignment to a variable bound before, to its release, or to a field, to the end
of the block; an `impl Trait` answer and a `Box<dyn Any>` are out of scope; `fetch_baseline` holds its own turn at the
fetch lock across its fetch by design, and `pick::land` waits for the index locks only without the lock its
`&RewriteOptions` may borrow: the two exemptions), across `execute_remote_command*`,
`fetch_baseline`, `push_baseline`, `push_leased`, HTTP (`reqwest`, a method of a GitHub, Patronus or YouTrack
service) or `block_on` ([invariant 2](../design/rust-domain-authority.md#инварианты)), nor across a sync (`sync`,
`sync_branches`) or a wait for the index lock of another process (`wait_while_locked`, `wait_for_index`,
`wait_for_index_locks`: before the lock, under it only `index_held`), and no guard of a `std`
mutex (`lock()`, or a function of the crate that answers a `MutexGuard`) lives across or is handed to a call of git:
take it to look up and again to keep, and run git between without it (the memo of the content walks,
`repository_model::patronus_view::ContentMemo`). An exemption names its file, its reason and its exact number of hits;
a mutex whose turn is the git itself (the archive renames, one config write, the `cat-file` pipe of a memo) is one.

## Never write to the working tree

No `checkout`, `checkout-index`, `switch`, `reset`, `rebase`, `stash`, `commit`,
`cherry-pick`, `merge`, `restore`, `clean`, `apply` without `--cached`, `read-tree -u`/`--reset`, `git history`;
`crates/git-executor/src/worktree_safety_test.rs` enforces it. Reading worktree files into a temporary
`GIT_INDEX_FILE` is fine. Besides the apply of `brd-host run --apply` (`crates/git-ops/src/host_client.rs`: the patch of a remote run
the user asked to apply, all or nothing, the index left alone), the single exception is the guarded two-way `read-tree -m -u` in
`crates/git-ops/src/worktree_update.rs` (a dry run on an index copy first, for `brd pick` and the reapply a check of the
paths the move changes with the dry run only where that finds one, then the CAS ref move, rollback on failure). Where
the index file has 16 MB or more it merges an index of the paths the move changes, cut out of the user's index and put
back after it ([The files of a move](../design/git-operations.md#the-files-of-a-move)), and the whole index where
that one does not model it. It is `pub(crate)`, called only by `update_branch.rs`: for Update Project (the app, `brd update`, and the update of a lease
onto its home branch, detached, after a conflict of `brd lease pick`), its undo, the finish
of a resolve session (`update_resolve.rs`), `brd pick` (`pick.rs`, also the worktree of `--follow`) and its undo, and
the unapply and the reapply of a virtual branch (`unapply.rs`, `reapply.rs`), the drop of commits (`unapply.rs`,
whose `check_drop` alone builds a drop and names it by its `DropKind`) and their undo
([Invariants](../design/git-operations.md#invariants)). The scan
counts its `-u` argument lists and the files that call the moves (`MOVE_CALLERS`). Don't add another caller, another
argument list, or a public way to build a move. A slot of the lease pool is not the user's working
tree: its `checkout --force --detach`, `reset --hard`, `clean -ffd` (a clone) and `clean -fd` (a discard) live in `crates/git-ops/src/lease_slot.rs` only, each
counted by the scan ([Lease](../design/git-operations.md#lease)). The trim of the pool deletes a free slot by a rename
into the trash; its `worktree remove --force` (`forget_slot`) runs only once the directory is gone and refuses a path
that exists, so git never deletes the files of a worktree.

## The user's index

The user's index changes only where HEAD's tree changed, and has two writers. An amend (`IndexUpdate` in
`crates/git-ops/src/rewrite_guard.rs`) stages the amended files; every other rewrite without files keeps HEAD's tree,
which `rewrite_plan::prepare_plan` enforces (a plan that changes it is `RewriteRefused`), and a drop moves its files.
A move the files follow in a large index
(`crates/git-ops/src/worktree_update.rs`): the entries that its merge of the changed paths changed go into a copy of
the index by `update-index --index-info`, the
copy's stat data is refreshed (by the attributes of the merge where a `.gitattributes` of the working tree is not its
entry, `--attr-source` of `add --refresh` on the paths the merge wrote), and the copy takes the place of the index by a rename, all under the index lock the
move holds; `update-index --index-info` is in that file only (`index_entries_are_written_by_the_move_of_the_files_only`
of `git_usage_scan_test.rs`), and never writes the user's index itself. Staged work on other paths survives; never
`reset --mixed`, never ignore an index error.

## Index lock

A write of the user's index (a move the files follow, `IndexUpdate::apply`) goes through
`git_ops::index_lock`: it waits up to 30 s for the `index.lock` of another process (an IDE's `git status`),
removes one that no process owns (a killed git's), and answers `IndexLocked` (`locked`) after the wait; never a
removal of any other lock file of git ([Index lock](../design/git-operations.md#index-lock)), but one: the
`objects/maintenance.lock` of a killed run, older than 24 h and owned by no process, which
`git_ops::deferred_maintenance` removes before it starts the maintenance
([The maintenance lock](../design/git-operations.md#the-maintenance-lock)). A move whose files
follow by the index of the changed paths takes the lock itself before the branch moves (`IndexLock::hold`: the file
created as git creates it, kept open) and holds it until the index followed the files, so a `git commit` of the user
between the two fails on the lock instead of committing the old index; only `index_lock.rs` creates or removes an
`index.lock`.

## Ref moves

One `RefTransaction` (`update-ref --stdin`) with old-value CAS and a `branch-deck: <op>` reflog
message; related refs (unapply rename, temp refs) go into the same transaction. The named exceptions: a notes ref
that `fast-import` writes (`write_notes_to_refs`, `write_commits_with_notes`, `write_notes_on_existing`: `from <ref>^0`, and a tip that does not
contain the ref's value fails the run, so a concurrent writer is never overwritten; the cache notes of a sync and of
the detection and the notes a squash carries to the commits it replays run once more from the new tip, then only
warn, `write_cache_notes`, but an identity git cannot form (`NoIdentity`) fails the run at once (a sync with
`no_identity`: no later run could write them); the mapping notes a rewrite carries
once more, then fail it; the resolve notes move in the
session's transaction); the temporary ref of a sync chain's commit writer (`commit_chain.rs`): one per writer
(`unique_temp_ref`), deleted in its own `fast-import` stream after a `checkpoint` wrote it (`reset` from the null
id), and a sync deletes the stale temporary refs its listing found (`is_stale_temp_ref`); the temporary refs a fetch
of remote branches writes (`fetch_remote_branches`: `<unique_temp_ref>/<branch>`, with `--refmap=` so git moves no
remote-tracking ref itself), which one `RefTransaction` deletes as it moves each remote-tracking ref from the tip read
before the fetch, so a push's newer head is never overwritten; and the refs of the review fetch (below). A move that the files follow (an update and its undo) updates `HEAD` itself (deref) and commits only if
`symbolic-ref HEAD`, read while git holds the locks after `prepare`, is still the checked branch
(`RefTransaction::commit_while`, else `BranchSwitched`); git refuses `symref-verify HEAD` next to either form of the
update. The finish of a resolve session moves the session ref and the notes ref (`refs/notes/branch-deck/resolve`,
written only there) in that transaction.

## Who writes the refs of Branch Deck

- `refs/branch-deck/issue-groups` and `refs/branch-deck/stack-parents`: two refs, never one tree (a store commit
  replaces its whole tree). Only a regroup writes them, under the repository lock, in the ref transaction that moves
  HEAD, with CAS on every ref it moves; a sync only reads them, except that it drops the stack parent of a branch whose
  archived branch is integrated (one CAS write, best effort, only while the repository lock is free,
  `drop_integrated_stack_parents`)
  ([Regroup](../design/git-operations.md#regroup-rename-restack)).
- `refs/branch-deck/parked` (`parked.rs`, a ref of its own too): park and unpark under the repository lock with CAS,
  a rename in its regroup transaction; a sync only drops the line of a branch whose archived branch is integrated
  (`drop_integrated_parked`, as the stack parents). It decides no group: only the pushes leave a parked branch out
  ([Regroup](../design/git-operations.md#regroup-rename-restack)).
- `refs/branch-deck/needs` (`needs.rs`, a ref of its own too): `brd need` and its removal under the repository lock
  with CAS, a rename in its regroup transaction; a sync only drops a needed name whose archived branch is integrated
  (`drop_integrated_needs`, in the one drop of the stores). It decides no group: only the starts read it
  ([Regroup](../design/git-operations.md#regroup-rename-restack)).
- `{prefix}/unapplied/<name>` (`unapply.rs`, `reapply.rs`): only the unapply, the reapply and their undo, in the
  transaction that moves HEAD, and its delete (`delete_unapplied_branch_core`, CAS); a sync only lists it, and a push
  of it goes under its own name ([Drop and unapply](../design/git-operations.md#drop-and-unapply)).
- `refs/branch-deck/conflict/<sha256 of the branch's full name>` (`conflict_chain.rs`): only a sync, in one CAS
  transaction after the branches, only when one changes; a failed move fails no sync
  ([Virtual branch sync](../design/git-operations.md#virtual-branch-sync)).
- `{prefix}/stack/<root>` (`stack_branch.rs`): only a sync, for a stack that forks, with CAS on the tip it listed and
  only when every member was built; deleted once the stack stops forking, never while it has a remote branch or a
  worktree has it checked out. Only a `Built` one is pushed: by the Safe Push of the whole stack (its restart, the
  creation of its pull request, Request Review) and by Push with Children of the root once it is on the remote or its
  pull request is open. Its build is remembered by the base and the original ids (`StackBuilds`), never by
  `CommitKey`, which an amend keeps ([Stack branch](../design/git-operations.md#stack-branch)).
- `{prefix}/review/<branch>/{head,base}` on the remote, the branches of a shown review (`review_head.rs`, never local):
  only `push_review` (the start of a Safe Push with `--request-review` and of one that lands a branch marked for a
  review after landing, the mark ahead of the landing, the open of the review on what landed),
  `extend_review` (a fix that landed since, replayed onto the head, which only moves forward), `delete_review` (its
  close) and `delete_review_at` (a review closed elsewhere: only the ones still at the tips of its pull request),
  effects of the engine, each in one atomic push leased on what one `ls-remote` saw (a delete only of the ones the
  remote has); never under the repository lock, never an input of a sync
  ([Review head](../design/git-operations.md#review-head)).
- `refs/branch-deck/review/<n>/{head,base}` (of a stack also `<top>/layers/<n>/{head,base}`, of the read ahead of the
  waiting requests `<n>/ahead/{head,base}`): only `review_fetch.rs` (the intents `FetchReview` and `FetchReviewStack` of
  the session, and `fetch_review_pairs` of the read ahead, `app_api::reads::review_prefetch`), through its own fetch
  refspecs; always `--refmap=` and `--no-prune`, so no remote-tracking ref moves; never under
  the repository lock; no fetch when both commits are local; killed on `cancel_operation`, the close of its window or
  120 s of silence; pruned by the session whenever the pull requests its review windows show or the waiting ones
  change, keeping both and those of the fetches (`Sessions::review_fetching`, which answers once the prunes decided
  before it ended, a wait a stop ends), one prune at a time in the order the session decided them, one that has not
  started giving its place to a newer one, with one `for-each-ref` and one CAS `update-ref --stdin`. Range diffs (`DiffSubject::Range`) never go into the object cache (`RangeFilesCache` in
  memory) ([Review fetch](../design/git-operations.md#review-fetch)).
- `refs/branch-deck/reviewed/<sha256 of the branch's full name>/{base,tip}` (`reviewed_refs.rs`): only
  `mark_reviewed_core` (`brd mark-reviewed`, the app's `mark_branch_reviewed`), in one `update-ref --stdin` with CAS on every ref of the `for-each-ref`
  it computed on (a `verify` for a ref it keeps), the deletes of the pairs of the branches that are gone in the same
  transaction; never under the repository lock, the CAS is the witness; a sync never reads them
  ([Review plan](../design/git-operations.md#review-plan)).
- `refs/branch-deck/resolve/<worktree id>` (a shared ref: a gc in another worktree prunes a `refs/worktree/` ref):
  the state of a resolve session. The copies an agent edits (`resolve_copies.rs`) live only in `branch-deck/resolve/`
  of the worktree's git dir, in `resolve/` of the notes of a lease (a session in a slot of the pool) or in `--dir` (absolute, not a symlink, outside every worktree, empty or marked for this
  git dir, used by no other session; the marker `.branch-deck-resolve` names the owner's git dir); flat names
  `<key>-<basename>`, never tree paths; tree paths validated (no empty, `.`, `..` or `.git` component, nor an
  NTFS/HFS+ alias of `.git`); regular files only, bytes as git stores them without filters, never read, written or
  deleted through a symlink, every write a temporary file plus a rename; delete only the files brd wrote, only in a
  directory whose marker names this git dir ([Resolve session](../design/git-operations.md#resolve-session)).
- `refs/branch-deck/queue-candidates/<name>` (`series.rs`): only `materialize_series` (`brd series materialize --ref`)
  and `drop_materialized_ref` (`brd series materialize --drop-ref`), in one CAS `RefTransaction`
  (`branch-deck: series-materialize` / `series-materialize-drop`); any ref outside `refs/branch-deck/queue-candidates/`
  is refused (`InvalidCandidateRef`); commits are replayed in memory through `CommitChain` (`merge-tree --stdin` +
  `fast-import`) without touching the working tree or running commit hooks; never under the repository lock, never an
  input of a sync.

## Repository lock

Every rewrite of the checked-out branch takes the repository lock in its core, only for the witness and the
write. The regroup (`regroup.rs`: the move, rename, restack, unstack and the conflict fix, also `brd group`,
`brd reword` and the app's reword through `reword.rs`) and its undo, park and unpark, the squash (the app's and
`brd squash`) and its undo,
squash fixups (also `brd fold`), amend, add issue reference, the move of a hunk (`brd move-hunk`), unapply, reapply,
the drop of commits (the app's and `brd drop`), the undo of an update, of a pick, of an unapply, of a reapply and of a
drop read and compute before it, on the oids they read
once (the snapshot or the history, merge-tree, replay, the dry run of the files on a copy of the index, the
`fast-import` of the new objects on temporary refs), and hold it only for the witness of those refs and the CAS
write (`lock_prepared`: HEAD, its branch and the refs they computed on in one `for-each-ref`; a move that the files
follow reads the mark of an interrupted move with them and lets those files follow first, `lock_prepared_move`,
`lock_checked_undo`; a write of the stores alone has the compare-and-swap of its transaction as its witness); a ref
that moved meanwhile releases the lock and computes the rewrite once more without it (`CHECKS_WITHOUT_THE_LOCK`, then
under it), HEAD between two reads of the computation computes it once more under the lock, and another HEAD than
`expect_head` is `HeadMoved`. All through their options (`RewriteOptions` or `RegroupOptions`: `held_lock`, `lock_wait`, `expect_head`
checked by `ensure_expected_head`, `repository_lock.rs`; a move, the conflict fix and an undo take a `LockWait`
beside the check their request carries); then `brd push`, `brd safe-push`, `brd land` and `brd request-review` (only the
witness of their refs and the freeze of their push in the engine, `operations::land_execute`; their sync, as
`brd sync`, the reads of the remote, the trial, the retargets, the cancel, the network push and the robot start without
it; a ref that moved meanwhile is `plan_changed`), the app's pushes (`execute` of the intent
`Push`, `operations::push::execute_push`: of a branch alone, of a stack by `domain_policy::push::push_plan`, up to a
commit, of an unapplied branch, of the stack branch of a whole stack; admitted per ref in the registry of the
session, the user's robots before the lock, the refusals of parked, landed, held and not built branches in its plan,
the witness and the freeze of its refs under the lock, the network push of those commits after it, side by side
with the app's other pushes; only a push of the same remote ref waits, in the registry),
`brd move-hunk`, `brd undo`,
Update Project (the app and `brd update`: after the fetch and the check, for the witness, the local changes and
the move; a conflict that starts a resolve session computes its first round before the lock too and holds it for the
witness, the state with the session ref and the copies of the round; the landed report after the release), `brd pick` (after its check:
the witness and the moves of both worktrees under one hold, its landing report after it), `brd unapply`, `brd reapply`, `brd drop` and their undo, and `brd update --continue` (not its `--dry-run`) and `--abort` hold
`$GIT_COMMON_DIR/branch-deck.lock`
(`brd`: `LockWait::Bounded`, then `locked`; the app's rewrites, pushes and Update Project: `LockWait::WhileHeld`, as
long as the holder record names a live process: an operation of the engine, every rewrite of `operations::rewrite`,
Update Project of `operations::update` and a push, says whom for in its step `WaitingForLock { holder }`, stopped by
`cancel_operation`), because
the app and `brd` processes rewrite the same branch. Before the file lock, the operations of one process wait for
each other in its line (a fair queue per lock file, `repository_lock.rs`, without a bound), so `locked` names only
another process; `try_lock_repository` waits for nobody, `lock_as_another_process` is for tests and the E2E server. A sync never waits for it:
neither the app's, nor `brd sync`, nor the sync of `brd push`, `brd safe-push`, `brd land` and `brd request-review`, nor
the `--sync` of a `brd` rewrite, which syncs after the release; only its drop of
store lines takes it, while it is free (`drop_store_lines`), and skips the drop when it is held. A fetch never runs under it ([Regroup](../design/git-operations.md#regroup-rename-restack);
what each core runs under it and the test that pins it: [Lock spans](../design/git-operations.md#lock-spans), the
one exception left: the round of `brd update --continue` under it).

## Operations registry

The operations registry (`$GIT_COMMON_DIR/branch-deck/operations.json` and its `operations.lock`): only
`operations::registry_file` reads or writes them (`registry_scan_test.rs`); the lock is held for one
read-modify-write, never across git, HTTP, an `await` or the actor of a session; an operation (every one of the
app's, `brd push`, `brd safe-push`, `brd request-review`) is recorded before its session admits it, a rewrite, an
update or a pick of `brd` before it takes any lock (`bd_core::operation_record`), and an operation of another process
that holds what it needs makes it `busy` (exit 3), never one of its own process, HEAD never (the repository lock
orders the rewrites of the processes); no clean rule deletes the lock. A window's subscription watches the
directory (`operations::registry_watch`, `notify`, no git): the operations of other processes show in its session
and decide no admission there; `brd` touches
`$GIT_COMMON_DIR/branch-deck/stamp` after every command that succeeded and is no read, in one place
(`bd-cli::execute`), which syncs the watching sessions (`SyncReason::Stamp`) that sync of themselves. A sync that
succeeded, of the app or of `brd`, names its branch prefix in the mark of its worktree (`branch-deck/synced.d/` in the
git directory the `.git` of the worktree names, a file per prefix named by its hash and holding it, so no write reads
another and a prefix of any length is marked; the file of lines of a build before,
`branch-deck/synced`, is read and moved by the next mark): only `sync_core::synced_mark::mark_synced` decides it, at the
end of a successful `sync_branches`, of `brd` and of a session of the app alike; only the hosts of the app's sessions
read it (`SessionHost::synced_before` of the session's prefix, without git). Beside it, the landed state of the worktree
(`branch-deck/landed.json`, `sync_core::landed`): decided by the update check of a sync (`record_sync`) and by Update
Project, its undo and a dismiss (`record_update` and the others under `landed.lock`). Both are files of the lease of a
slot, whose paths only `sync_core::lease_state::LeasePaths` builds, with one writer, `sync_core::lease_state`
(`write_lease_file`, `remove_lease_file`, `lock_landed`; a temporary file and a rename, no git), each write under the
guard of its caller (`LeaseGuard`), checked and written under the lock of the lease (`lease.lock`): a work of a slot
writes only while the slot holds the lease it began under, the epoch asked right before each write. The run of a
session of the app gives its sync the lease the run began under (`SyncOptions::lease` of `GitSessionHost::run`), an
intent of a window the lease of the view it was asked on (`operations::witness::under_its_lease`, `Sessions::lease_guard`;
Update Project, the undo of a rewrite and a dismiss name the epoch of that view and are refused, `plan_changed`, on a
view of another epoch or a slot of another lease), `brd` the lease of the slot as the command starts (`RepoContext::lease`,
`lease_pool::epoch::lease_guard`, also from a directory outside the slot); only a worktree that is no slot writes at any
time (`LeaseGuard::any`). So a work across a return and a new lease writes nothing into the files of the new lease.
`lease_files_scan_test.rs` fails a name of these files beside `branch-deck` outside `lease_state.rs`, however a path is
put together, a name of their paths outside the modules of its table, and a write or a removal of a file in one of them
but `lease_state.rs`. Only a lease slot takes them out, every file of `LeasePaths::all` at once, under the lock of the
lease, as it goes back (`finish_return` of a return, a takeover and a reclaim, first, so one that fails after it leaves
none) and as a get reuses it (`move_reused_slot`, after its reservation changed the epoch), with `forget_lease_state`
(`fs_retry`): a write that passed its check lands before the forget, which takes it out, and one after sees the epoch of
the next lease. A start records what it sends before
its request goes out; an answer lost after it went out is `EffectStatus::Unknown`, never sent again: its record stays
`unknown` and holds for every process until a read of Patronus settles it (`operations::reconcile`, at an admission
and after a list of the robots) or the user forgets it (Forget This Start, `brd operation forget`)
([Operations registry](../design/git-operations.md#operations-registry)). The journal beside it
(`journal.jsonl`) has one writer, `operations::journal`, called by the registry under `operations.lock` as a record
leaves: one entry per operation that ended, of the app and of every `brd`, with what it cost from its admission
(`sync_utils::operation_tally`), its id the `operation_id` of its log lines and of the JSON of `brd`; the same module
writes the journal of the page in the app data directory (`record_page`, under `journal.lock`) and empties both for
Clear Log (`clear`); Activity reads them, no window keeps a log ([Journal](../design/git-operations.md#journal)).

## Guards

The guards (`History::check_rewrite`, `check_rewrite_range`, `check_rewrite_on`) before rewriting the checked-out
branch, with the rest of the computation before the repository lock, whose witness checks what they read: no
rebase/merge/cherry-pick/revert in progress, HEAD not detached, no merges in the range (refuse, no rebase fallback).
Two exceptions move a detached HEAD itself (`option no-deref`, compare-and-swap): `brd reword`, `brd fold`, `brd squash`
and `brd drop` in a lease of the pool (`RegroupOptions::lease_home`, `CommitsAhead::read_for`, the `detached` of
`History::check_rewrite_of`, `prepare_squash` and `check_drop`), and the undo of a rewrite (`check_restore`) and of a
drop (`check_drop_undo`).
A sync (the app's and `brd sync`) is refused under the first two as `SyncDeferred` (`check_sync_guards`): a half-done
history would archive the branches it lacks. A sync and Update Project (the app's and `brd update`) are refused as
well while a branch under the prefix is checked out (`{prefix}/virtual/`, `unapplied/`, `archived/`, `stack/`;
`managed_branch`, exit 4; `managed_branch_kind`): its history holds the commits of one group, so a sync would archive
every other branch and an update would rebase a copy instead of the user's branch.
Every read of the commits ahead of the baseline (`walk_commits_ahead`, `History::read_ahead_of`) refuses, off the local
baseline, at the first root commit it lists (`UnrelatedHistory`, `unrelated_history`, exit 4): HEAD then reaches a root
the baseline lacks, and the range would be its whole history; a sync is `SyncDeferred::UnrelatedHistory`, before any
event and the update check. A new reader of that range goes through them, never a `log <baseline>..HEAD` of its own
([Virtual branch sync](../design/git-operations.md#virtual-branch-sync)).

## Metadata

Message-only rewrites (reword, move) keep author and committer byte-for-byte (`commit_writer`:
`cat-file --batch` + `fast-import`); content rewrites (amend, drop via `git replay`) keep the author, committer =
current user. The one named exception: `brd move-hunk` (`move_hunk.rs`) keeps author and committer byte-for-byte for
every commit whose diff stays the same (`patch-id --stable`), so their virtual commits stay; `from`, `to` and the
commits whose diff of the file changed get committer = current user and no mapping note. Original signatures are
stripped; with `commit.gpgsign=true`, new branch commits are signed with Git's configured key, while internal store and
notes commits remain unsigned. A signing failure is `signing_failed` and leaves refs unmoved.

## Batch

One process per phase, not per item (`--stdin`, `cat-file --batch`, `fast-import` for commits and notes,
`update-ref --stdin`). A chain whose next step needs the answer of the one before keeps one interactive process per
chain: a sync merges a branch in one `merge-tree --stdin` and writes its copies with one `fast-import`
(`commit_chain.rs`), never `commit-tree` per commit; `with_process_stats` counts the processes of an operation. A
check of an update finds the first conflicting commit with a binary search over prefixes, each probe from the longest
clean prefix: ⌈log₂ n⌉ `replay` runs; a resolve session opens its first round there, then one `replay` of the rest
per round. Never parse translated text: exit codes, `--porcelain`, `-z`. The one named
exception: a branch description costs one `git config` per changed branch (`brd describe`, `descriptions` of a
`brd group` plan), because git has no batch config writer; read them with one `--get-regexp`.

## Exit codes

`merge-tree` and `replay` exit with 1 on conflicts; `merge-tree --stdin` exits with 0 even then, and
each merge of its output starts with its status, 1 clean, 0 conflicted (`parse_batch_merge`); `merge-base` exits with
1 for "no" (`--is-ancestor`) or "none" (no merge base, no fork point), and any other non-zero is an error, never a
"no" (`git_ops::revs`).

## Network commands

Network commands (push, fetch, `git lfs`) run through `execute_remote_command` (`crates/git-ops/src/remote_command.rs`;
the variants with progress in `crates/sync-core/src/remote_command.rs`):
the user's credential helpers stay, prompts are off, stalled HTTP transfers abort, the locale is C (untranslated
`--progress` lines). Never pass `-c credential.helper=`.

## The branch of the baseline on its remote

The branch of the baseline on its remote (`master` of `origin`) takes only the push of a start of a repository
that lands by a push (`sync_core::baseline_push::push_baseline`, run by `land_execute` after the lock): the copy as
the witness froze it, `<tip>:refs/heads/<target>`, no `+`, no lease (the server refuses what is no fast-forward), by
the first push URL of the remote with its `url` and `pushurl` cleared (`-c remote.<r>.url=`), so git takes no
configured remote for the URL and moves no remote-tracking ref. After a successful fast-forward, the sole additional
writer of `refs/remotes/<remote>/<target>` is `sync_core::baseline_push::move_tracking_ref_after_push`: under
`fetch.lock`, one `RefTransaction` CAS from the target tip in the landing witness to the pushed tip, with reflog message
`branch-deck: baseline push`. If the ref no longer has the witnessed value, it is left unchanged; every other move is a
fetch by `fetch_baseline`. A pre-push hook sees the URL; a second push URL, `receivepack` and `proxy` play no part
([Push into the baseline](../design/git-operations.md#push-into-the-baseline)).

## Fetch lock

The baseline is fetched only by `sync_core::baseline::fetch_baseline` (the app's Update Project and
Fetch, `brd update`), which holds `$GIT_COMMON_DIR/branch-deck/fetch.lock` for its fetch (`fetch_lock.rs`, its one
taker: `registry_scan_test.rs`). The successful baseline-push writer also takes this lock for its local CAS, never for
the network push; it does not report a fetch outcome. A second fetch of any process waits while the holder lives and
takes its result when that one ended well (`fetch-outcomes.json` beside the lock) or the ref moved, one transfer; no
retry on `cannot lock ref`, no clean rule
([Update project](../design/git-operations.md#update-project), Fetch lock).

## Git config writes

Git config writes are only the `branchdeck.*` keys of Settings → Branches, Landing and Agents
(`repository_config.rs`: one `--get-regexp --show-scope` read, `--replace-all` or `--unset-all`, refused when the
worktree config or `git -c` sets the key), `--local` (`.git/config`), or `--global` only where the request names the
global scope (`set_repository_config` with `scope: "global"`, the tab "All repositories"); the companion repositories
of Settings → Landing and `brd companion` (`companion_write::write_companion`: `branchdeck.companion.<name>.path` in
the local config of the primary and `branchdeck.primary` in the local config of the companion, the one write of Branch
Deck into another repository's config, every read and write of both under the companion locks of both repositories,
`branch-deck/companions.lock` of each common git directory, taken in the order of the directories); and the branch
descriptions of `brd describe`
([Repository settings](../design/git-operations.md#repository-settings)).

The app writes each config file through its one writer (`app_api::app::config_writer`): a task per file (the common git
directory of the repository, every worktree of which writes the same `config`, or the global config) that runs the
writes one after the other in the order they came, never a lock held across git (a write of a companion holds the
tasks of both configs for its whole span, `write_together`, taken in the order of their files, so no two writes wait
for each other); a write of a page of Settings names
its number (`seq`) and is applied only when newer than the last write of its key of that page (`sync_utils::page_writes`),
an older one answering null. A `config.lock` is then another process's: the write tries again for about a second and
fails with an error that says the lock is held (`run_config_write`).

## GitHub credentials

The only git of the GitHub token chain is `git credential fill` (`crates/github/src/token.rs`),
a `GitCommand` with `.timeout` (10 s) and `.status`, with `credential.interactive=false`, an empty `GIT_ASKPASS` and
`GCM_INTERACTIVE=never`; never `credential approve` or `reject`. GitHub itself is asked over HTTP (`GitHubService`),
never by a `gh` process; the app's own sign-ins (GitHub, YouTrack) keep their tokens through
`sync_utils::secret_store`: on macOS a login keychain item written and read by `/usr/bin/security` (the secret on
stdin, as `gh` does; the item trusts `security`, so an update of the unsigned app asks nothing), elsewhere or
while the keychain can't be used a 0600 file of the app data dir; `brd` reads them too
([GitHub credentials](../design/git-operations.md#github-credentials)).

## Symbols

The symbols (`symbol_scan.rs`): source blobs by id from the commit diffs, the declarations the range adds or changes
as the index, never the whole tree; the summaries of trial blobs stay in memory, never in the object cache
([Symbol summaries](../design/git-operations.md#symbol-summaries)).
