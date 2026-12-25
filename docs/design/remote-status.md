# Remote Status for Virtual Branches

**Status:** Implemented  
**Updated:** 2026-11-02  
**Tags:** [git, remote-status, virtual-branches]

## Problem

Virtual branches are continuously rebased onto the latest baseline (main), accumulating both feature commits and baseline commits. When displaying remote status, we need to accurately show:
- How many commits are ahead/behind the remote
- Which commits are actually the user's new work versus baseline commits
- Clear indication of what will be pushed to remote

The challenge is counting only what the remote lacks. A branch pushed a while ago and rebased onto a baseline that
moved 356 commits since is not "356 commits to push": the remote has those commits (they are the baseline), and it has
the user's commits by content. Counting hashes summed such baseline drift over every branch into a meaningless total.

Additionally, when virtual branches are rebased onto the latest baseline, they create a diverged history where:
- Local branch has commits with new SHAs (after rebase)  
- Remote branch has commits with old SHAs (before rebase)
- The commit content is identical, but naive SHA comparison shows misleading "commits behind"
- Users see confusing messages like "1 commit you removed or changed locally" when they haven't changed anything

## Solution Overview

Compare content, not hashes, with Git's cherry-pick algorithm:
- **Commits ahead** are the commits whose content the remote lacks: the baseline and the rebased copies of pushed
  commits are left out. A branch only rebased onto a newer baseline is up to date.
- **Reworded** are the commits the remote has by content in another version: the same changes, another message or
  author (`commits_reworded`). Not ahead, yet the remote branch is not the branch: a push replaces their copies.
- **Ancestors ahead** are the commits of the branches a stacked branch is built on that its remote branch lacks by
  content, as after a new commit of the parent (`ancestor_commits_ahead`). They are the parent's, not ahead of the
  child, yet a Safe Push of the child's remote branch would land the older piece, which a robot of it tested: a push
  of the child replaces it, and the app takes the robot of the remote branch for one of an earlier state.
- **Commits behind** are the remote commits whose content the branch lacks, sorted by what a push does with them:
  - **amended**: an older version of a commit of the branch, amended here (`commits_amended`); one that makes the same
    changes, only on other lines around them, is a rebased copy and counts nowhere;
  - **restacked**: an older version of a commit of a stack ancestor, which was amended, reworded or rebuilt since the
    branch was pushed: a child's remote branch has its parent's commits as they were (`commits_restacked`). A reworded
    ancestor's commit is not behind, the remote has it by content, yet its message there is the old one: it counts here
    too, so the child has a push to do;
  - **landed**: an older version of a commit the baseline has above the remote branch, as a Safe Push landed it, or a
    copy the branch has by content only through the baseline, as after a rebase merge of the parent of a stack
    (`commits_landed`, the newest ten in `landed_commits` with the baseline commit of each, Decision 10);
  - **moved**: a commit of the user that another local branch of theirs has now, virtual or unapplied (`moved_commits`,
    each with its branch, Decision 12);
  - **dropped**: the rest, work a push drops (`commits_behind`). The status lists the newest ten of them
    (`dropped_commits`: id, subject, author, author email, time), so the Force Push button can say what it drops. Of
    them, `others_behind` counts those whose author email is not `my_email` (the branch's author): someone else's work
    on the remote branch, which the branch takes in rather than drops; a commit of the user pushed from another clone
    is dropped, not someone else's.
- **Remote tip** (`remote_tip`) is the commit of the remote-tracking ref the counts were computed against. A push leases on it: it
  replaces the remote branch only as the status showed it ([Git Operations](git-operations.md), "Push lease"). Only a
  fetch moves that ref, and a virtual branch is fetched by a push the remote refused and by the session when the open
  pull request of the branch shows a head the ref lacks: someone else pushed to it ("Moved remote branches" below).
- **"My commits"** are the commits ahead authored by the user.
- **Fast-forward** says whether the remote branch is an ancestor of the local one. A rebased branch is not, so its push
  is a force push; it follows the refs, not the result of the last sync, and stays the same across restarts.
- **Older base** (`older_base`) says that the remote has an up-to-date branch, no fast-forward, on an older baseline:
  the branch was only rebuilt on the baseline tip since its push (Update Project), so the builds of its pull request
  test the older master (Decision 11). The row stays quiet; only Push Rebased Branch, `brd push --rebased` and the
  start of a Safe Push of the branch push it.
- **UI display** shows the user's share only when it differs: `n↑` when all n commits are the user's, `mine (n)↑`
  otherwise (`0 (n)↑`: none is theirs).

## Design

### Architecture

```mermaid
flowchart TD
    A[Branch Status Request] --> B{Remote Exists?}
    B -->|No| C[All commits are new]
    B -->|Yes| D[Calculate ahead/behind]
    
    D --> E[Count total commits ahead]
    D --> F[Count my commits ahead]
    
    F --> G[Filter by author email]
    G --> H[Exclude baseline commits]
    H --> I[Return accurate count]
    
    E --> J[RemoteStatusUpdate]
    I --> J
    C --> J
```

### Key Decisions

1. **Decision**: Filter "my commits" by author email, also for a branch not on the remote
   **Rationale**: Virtual branches may contain commits from multiple authors; users need to see their own contributions

2. **Decision**: Exclude `^baseline` and patch-equivalent commits from the commits ahead
   **Rationale**: The remote has the baseline commits, and a rebased copy of a pushed commit adds nothing; counting them
   reports the distance the baseline moved, summed over every branch

3. **Decision**: Separate counts for total vs "my" commits
   **Rationale**: Users need both perspectives - total shows the commits of others the push sends too, "my" shows
   personal contributions

4. **Decision**: Pass baseline branch through sync pipeline
   **Rationale**: Consistent access to baseline reference for filtering operations

5. **Decision**: Use patch equivalence for commits behind calculation, the baseline included, found by paths first
   **Rationale**: After rebasing, commits have different SHAs but same content. Patch equivalence correctly identifies patch-equivalent commits, preventing false "commits behind" counts that confuse users with messages about "commits you removed or changed locally". The baseline counts: a remote commit that reached the baseline as a copy (cherry-pick, squash merge) is matched by that copy, not reported as dropped. Such a copy is not on the branch as it is, though: it is landed (Decision 10).
   The walk `--cherry-mark --left-only <remote>...<local>` that did this took the patch id of every baseline commit above
   the remote branch: in a monorepo a remote branch pushed six weeks before had 180 000 of them, 48–243 s in
   every sync, as the branch is rebuilt on each new baseline and no cached status holds. A copy changes the same paths
   as the commit, so any one of them: the remote commits without a copy in the branch are looked for in `<local>
   ^<remote>` by one walk limited to the longest path of each (`git_ops::patch_equivalents`, by the changed-path Bloom
   filters of the commit graph where the repository has them: 1.5 s there), and only the commits of it with the same
   set of paths get a patch id. No author filter, so a squash merge by someone else is found as before.

6. **Decision**: Force push from the walk of the remote commits, not from the sync status
   **Rationale**: The sync reports a branch as rewritten only in the sync that rewrote it; the next sync or a restart
   reported the same remote state as a plain push. The refs give the same answer every time. The walk of the commits
   behind marks a remote commit patch-equivalent to a local one (`--cherry-mark`) instead of leaving it out
   (`--cherry-pick`), so it also says whether the remote has any commit the branch doesn't: none means the remote tip
   is the branch's tip or one of its ancestors, a fast-forward. That answer cost a `merge-base --is-ancestor` of its
   own before.

7. **Decision**: A remote commit whose identity matches a commit the branch has is amended or restacked, not dropped
   **Rationale**: An amend changes the content, so `--cherry-pick` can't match the older version on the remote, and
   every such commit read "drops remote commits" in `warning`. In a stack it cascaded: one amend in a parent put a
   `1↓` on every descendant, because a child's remote branch contains the parent's commits as they were (11 of 28
   branches of a real repository, every one a false alarm). An amend and a rebuild keep the author, the author time
   and the subject, so the identity of [landed commits](integration-detection.md) tells the older version from
   someone's work: `CommitKey` (`crates/git-ops/src/landed_pairing.rs`, author email, author time, subject without the
   `(prefix)`), shared with `landed.rs`. A remote commit with the key of an unpushed commit of the branch is
   amended, unless both make the same changes: a commit rebuilt on a parent or a baseline that changed the lines
   around its change has another patch id, which `--cherry-pick` can't match, and is only a rebased copy (in a real
   stack the children of the amended parent had such copies, which read "1 amended" though nobody touched them). With
   the key of a commit of a stack ancestor (the effective base, then its base, down to the baseline) it is restacked;
   the rest stays dropped. `commits_behind` and `dropped_commits` keep their meaning, what a push drops, so the
   confirmation, the `warning` hue and `brd push`'s refusal without `--force` stay for real drops only.
   **Risk**: a different amend made elsewhere (another clone, the IDE of another machine) with the same author email,
   author time and subject is replaced without a question, as an older version would be. It needs the same author,
   so it is the user's own work in another form; landed commits accept the same rule.

8. **Decision**: A remote commit whose identity matches a commit of the baseline above the remote branch landed, not
   dropped
   **Rationale**: After a Safe Push of the whole stack, a member's remote branch keeps its commits as they were
   before the landing; once Update Project put the branch on the baseline and it got a new commit, every one of them
   read as dropped and `brd push` asked for `--force`, a separate approval for a push that loses nothing. `--cherry-mark`
   matches only the ones whose patch the baseline has as it is: the robot rebuilds on a newer target, so a change below
   a commit changes its patch. In the monorepo, 7 remote commits of `runner-goes` had a counterpart of the
   same `CommitKey` in master, the copies of the robot; their patch ids with context matched for none, without context
   (`-U0`) for 2 (one changed line was the call of a function whose signature a commit below changed). So the identity
   decides, as for an amend and as Update Project finds landed commits (`landed.rs`): only when commits are left
   dropped, one `rev-list --fixed-strings --author=<email>… <baseline> ^<remote tip>` of their authors finds the
   baseline commits above the remote branch, and a remote commit with the key of one is landed. The record of the
   robot (`landed_by`) is not needed: the baseline is the truth, also off Patronus.
   **Risk**: as for amended, a different version of the commit made elsewhere with the same author, author time and
   subject is replaced; its newer version is in the baseline.

9. **Decision**: A copy the remote has by content but in another version is reworded, and the branch is not up to date
   **Rationale**: The content is the whole comparison of a rebuilt branch, so a reword (or a new author) left the
   branch "up to date, only rebased": nothing to push, and a Safe Push started, or restarted, from the remote branch
   with the old message (robot `9d7a6cbd`, after a reword of a commit of `bd-lease`). Patronus lands the messages it
   gets. Both walks carry the raw messages (`walk_commits_with_messages`, `%B` after the fields, each commit ended by
   `\x01`), and the walk of the commits ahead marks the copies (`--cherry-mark` instead of `--cherry-pick`): a local
   copy (`=`) whose author, author email, author time and message no remote copy (`=` of the walk behind) has is
   reworded. No process more; a rebased copy keeps all four, so a branch only rebuilt stays up to date.

10. **Decision**: A remote commit the branch has by content only through the baseline is landed, and the branch is not
    up to date
    **Rationale**: Decision 5 matches a remote commit by a copy anywhere on the local side of `<remote>...<local>`, the
    baseline commits since the remote branch's base included, and Decision 8 only the ones with another patch. A copy
    the baseline has with the same patch counted nowhere. After the parent of a stack landed by a rebase merge (new
    ids, the same patches) and the child was rebuilt on the baseline (`brd update`, `brd unstack --sync`), the child's
    own commits were on the remote by content and the parent's old commits matched the baseline's copies, so `brd push`
    of the child answered `up_to_date` and pushed nothing, also with `--force` (#163, the accio repository: a child 23
    commits ahead of main on the remote, 20 locally; and one whose tree differed in 8 files). The remote branch is no
    state of the branch then: a pull request into the baseline from it shows the landed changes again (GitHub reported
    it `CONFLICTING`), and a Safe Push of it lands them again. A branch only rebuilt on a newer baseline still stays up
    to date: its remote commits are copies of its own commits or of its ancestors', which the branch has above the
    baseline. So the walk of the commits ahead, which excludes the baseline (`^baseline`), takes the remote side too
    (`--left-right`): a remote commit it marks `<` has no copy among the commits of the branch and its ancestors, and
    one the walk of the commits behind marks `=` all the same has its copy only in the baseline. No process more: the
    walk was there, and the remote side it adds is as long as the walk behind. `%m` marks a copy `=` on either side,
    so the remote side's lines are told by the ids of the walk behind (the same set, `<remote> ^<local>`, the
    baseline being in the branch). The baseline commit of each comes from the same read of the baseline by identity
    as Decision 8, one `rev-list` for both, only when there is one: a rebase merge and a cherry-pick keep the author,
    the author time and the subject; a squash merge of one commit keeps none of the time, so its copy is counted, not
    listed.
    **Risk**: none for a remote commit reachable from a newer baseline than the branch is built on (a fetch after the
    sync): the walk of the commits ahead excludes it, so it is not counted.

11. **Decision**: An up-to-date branch whose remote has it on another base, its own the baseline tip, is on an older
    base (`RemoteStatusUpdate::older_base`), still up to date
    **Rationale**: By content (Decisions 9 and 10) a branch only rebuilt on a newer baseline has nothing to push, and a
    Safe Push started without a push relied on Patronus to rebase the remote branch; the head of its pull request and
    the builds of the pull request stayed on the older master, which may not compile, and nothing in the app moved
    them. A new `PushAction` would light up every surface that tests `upToDate`, so the status keeps its action and
    carries the fact beside it: `older_base_of(other_base)` is `remote_exists && !needs_push() && !fast_forward &&
    other_base`. `other_base` comes from the walk of the commits ahead with `--boundary`: its excluded parents of the
    walked commits, marked `-` (filtered before the sides are told apart), are the bases of the two sides; two of them,
    the baseline commit among them, are a branch on the baseline tip with its remote on another base. The set of the
    boundary does not depend on the order of the walk, as `%P` of commits of one second would. No process more.
    The same base under other hashes (an unapply and a reapply, a new signature) is one boundary: no older base. A
    remote on a newer baseline than the branch (pushed from another clone while this one is behind) has the baseline
    commits between them on its side, which a push drops: not up to date. A branch behind the fetched baseline (a
    fetch without Update Project) has no boundary at the baseline commit: no older base, so its push never moves a
    remote branch back. A status against a baseline by name (the refetch after a refused push) tells none: the
    baseline commit is unknown there. The cache version of a status went from 6 to 7.
    **Tradeoff**: the row stays quiet, the push of the branch is the user's (Push Rebased Branch: a force push with a
    lease, without a question); only the start of a Safe Push, a Dry Run, the restart of a robot that restarts anyway
    and Create Pull Request… push it for the user, its subject only, never while a running Safe Push holds it.

12. **Decision**: A commit of the user a push would drop that another local branch of theirs has moved there: the push
    replaces it (`RemoteStatusUpdate::moved_commits`)
    **Rationale**: Taking commits out of a branch, or out of a stack, into a branch of their own leaves them on the
    remote branch they left. As dropped commits they refused every push and Safe Push of that branch until the user
    forced it, and of the stack branch of a whole stack with no row to force it from, though nothing was at risk. The
    match is the identity of Decision 7 (`CommitKey`), against the virtual and the unapplied branches, whose refs keep
    their commits; an archived branch goes with its retention, so it is no home. A commit of someone else never moves: a
    copy of it here is no word of theirs, and the push still asks.
    **The answer is not remembered with the status**: it depends on branches the key of a status does not name. The
    memo and the object cache hold the dropped commits whole, up to `MATCHED_COMMITS_LIMIT` (200), and
    `sync_core::commit_homes` splits them each time. Beyond that limit none is told moved. A sync knows the commits of
    the branches it groups; the unapplied ones cost it one `log`, any reader outside it one `for-each-ref` and one `log`,
    each only while a commit of the user is left dropped and once for all of them.
    **The home must still be there as the push goes**: the refs of the homes are read with the witness under the
    repository lock (`operations::land_execute::homes_exist`), and one that is gone changes the plan. The delete of an
    unapplied branch, after which no sync runs, turns its commits into dropped ones in the table
    (`RemoteStatusUpdate::lose_home`).
    **Risk**: two commits of one author with the same subject in the same second share the identity, as in Decision 7.

### Implementation Details

The remote status calculation uses git's cherry-pick algorithm for patch-equivalent comparison:
- **Remote tip**: `git for-each-ref --format='%(objectname) %(refname)' refs/remotes/origin/branch
  refs/heads/branch` (the app's push compares with `origin`, `brd push --remote` with its remote) says whether the
  remote branch exists and returns the commit it points to (`remote_tip`) and the branch's commit, in the one process
  the existence check needs anyway; a ref name holds no glob character, so each pattern matches its ref only. The sync
  reads the remote tips of all its branches with the local ones, in its one `for-each-ref` of `refs/heads/<prefix>/`
  and `refs/remotes/origin/<prefix>/`, and the baseline's commit with one `rev-parse` (`RemoteStatusMemo`). The session
  matches a Safe Push of the IDE or the CLI to the branch by it (`domain_policy::robot_match`, the robot of the
  [Patronus](../../openspec/specs/branch/patronus/spec.md) chip).
  The walks below use these commits, not the ref names, so a fetch or a sync meanwhile can't make the counts disagree
  with it.
- **Remote at the tip**: a remote tip equal to the branch's tip is up to date and a fast-forward without a walk; only
  the push time is read. It is the state of a branch after its push until the sync rebuilds it: the status the app's
  push computes after it, and the first sync after the push, whose statuses of the branch were of other commits.
- **The outcome of a push is a patch**: the statuses a push leaves go into the table of the session
  (`Sessions::tell_push`, `TableState::end_push`), ordered against the syncs, and every window reads them from the patch,
  never from an answer of its own. The push of a branch alone and of an unapplied branch is the intent `Push` of the
  engine (`operations::push::execute_push`): its push effect ends the push in the session (`StartHost::end_push`) with
  the statuses after it (`PreparedPush::statuses`), or the fetched ones of a push the remote refused because the remote
  moved, and the page waits for the version its outcome names (`versionAfter`) before it says how the push went; a push
  of a stack, up to a commit or of the stack branch of a whole stack is the same intent and ends the same way.
- **The walks** are one `rev-list` of `crates/git-ops/src/landed_pairing.rs` (`walk_commits`, shared with the robot
  commit map): `--format=%m%x00%H%x00%an%x00%ae%x00%at%x00%s`, the caller's options, then the revs between
  `--end-of-options` and `--`; the two walks of a pushed branch read the raw messages too
  (`walk_commits_with_messages`).
- **A branch the sync built, without a remote branch**: no walk. Its unpushed commits are the copies the sync built
  above what it is built on (the base of the sync, or its parent's new head), oldest first, and the user's those whose
  author email matches, as a walk counts them (`BuiltCommits`, `RemoteStatusMemo::status_of_built`): the walk
  `^baseline [^parent] <tip>` lists the same commits in the same order, the copies of one chain, none of them reachable
  from the baseline. A sync of n new branches cost n `rev-list` before; a stack branch and a push
  outside the sync walk as below.
- **Commits ahead and mine**: one walk, `git rev-list --reverse --cherry-mark --left-right ^baseline
  origin/branch...local`; the lines of the remote side (`<`, and the `=` ones whose ids the walk of the remote side
  lists) are set apart first: a `<` one with a `=` in the walk behind is a landed copy (Decision 10). Of the branch's
  side, the lines marked `=` are copies the remote has by content, the rest is ahead. Of a stacked
  branch the walk holds its ancestors' commits too: those with the identity of an ancestor's commit (the stack
  ancestors below) are the ancestors' side, the rest the branch's own. An ancestor's line not marked `=` is ahead of
  the remote branch (`ancestor_commits_ahead`) unless it is a newer version of a commit behind, which is restacked. The user's
  commits are the ones whose author email matches, and the identity (`CommitKey`) of each unpushed commit is what an
  amended remote commit matches: the new version of an amended commit has other content, so it is unpushed. A copy
  whose version (author, email, author time, message) no remote copy has is reworded.
- **Commits behind (patch-aware)**: the remote side, `git rev-list --date-order <remote tip> ^local`, newest first (a
  child before its parent); none is the fast-forward. A commit the walk of the commits ahead marks `=` has a copy in the
  branch or its ancestors above the baseline. The rest go to `patch_equivalents` against `local ^<remote tip>`, the
  baseline among it (Decision 5): one `diff-tree --stdin --name-only` of their paths, one `log --stdin
  --full-history --name-only` limited to the longest path of each, then one `diff-tree --stdin -p` and one `patch-id`
  of the commits with the same set of paths; no walk when every remote commit has a copy in the branch, no patch id
  when no commit of the walk has the paths of one. A commit with a copy is patch-equivalent to a local commit: the
  branch has it by content, it is not behind. Of the others, a line with the identity of an unpushed commit is an older version of it, one with the identity of a stack
  ancestor's commit restacked; of the rest, when there is any, or when there are landed copies (Decision 10), one more
  walk of the baseline above the remote tip by the authors of those commits finds the landed ones (Decision 8) and the
  baseline commits of the copies; what remains is `commits_behind`, and its first ten are `dropped_commits`.
- **Reworded ancestors**: a remote copy marked `=` whose version is no version of a copy of the branch is a copy of an
  ancestor's commit; the ancestors' side of the walk has their copies with their messages, so no process more. A
  remote copy with the author and author time of one of them and another version is restacked. A parent only rebuilt
  keeps its versions and counts nothing.
- **Amended or a rebased copy**: only when an older version was found, one `git diff-tree --stdin -p -U0` of the
  pairs and one `git patch-id --stable` of its output: without context lines, and with the line numbers and
  whitespace a patch id ignores, equal ids are the same changes, a rebased copy; different ones are amended. The
  approach of `update_resolve.rs`, which pairs landed commits by patch id.
- **Stacked branch**: the walk of a branch without a remote branch excludes the parent, `^<parent>`
  (`StackParent::base`): the commits up to it are the parent's. With a remote branch the walk keeps them and tells them
  apart by their identities (above). In the sync that is the parent's new head the child was built on, never the parent's ref:
  the sync finishes the branches in parallel, so a child can compute its status before its parent's `finish_branch`
  moves the parent's ref, which is then absent (a new stack: the walk failed) or at the old head (the parent's new
  commits counted as the child's). The app's push and `brd push` pass the parent's ref, which is current there.
- **Stack ancestors**: the sync passes their identities, built once per sync (`ancestor_keys` in `sync.rs`) from the
  commits of every branch along the chain of effective bases (`AncestorCommits::Known`, no process). The app's push and
  `brd push` outside the sync read them once per status, only while the walk of the commits ahead lists a line or a
  behind commit matches nothing of the branch: one `git rev-list ^baseline <parent>` (`AncestorCommits::ReadWhenNeeded`);
  the parent's virtual branch contains the commits of every ancestor.
- **A failed status**: the sync logs it as a warning with the branch and the error, and sends nothing for the branch,
  which keeps the status it had (the table of the session keeps the last remote status across syncs, `TableState`,
  so a push label doesn't flicker); the next sync computes it again.
- **Fast-forward**: the walk of the commits behind lists no line at all, not even a `=` one: the remote side of
  `<remote tip>...local` is empty, so the remote tip is the branch's tip or one of its ancestors. A rebased branch
  lists its remote commits as `=`, nothing behind, and is no fast-forward: the push replaces them with their copies.
- **Branch not on the remote**: the same walk without the remote, `git rev-list ^baseline local`.
- **Push time** (`last_push_time`): the newest entry of the remote-tracking ref's reflog that git's push wrote,
  `update by push`, a literal git never translates, so a fetch that moved the ref later doesn't count, or that the push
  wrote itself where git's push left the ref behind (`branch-deck: push tracking ref`, `git_ops::pushed_tracking`). The time is the
  selector's, `<ref>@{<time>}` with `--date=unix`, cut at the last `@{`: a ref name may hold a `{`, never an `@{`. No
  push from this clone (or no reflog) is 0. The sync and `brd push --remote` read the push times of all their branches
  with one process (`PushTimes`), when the first status needs one: `git reflog show --stdin
  '--grep-reflog=^update by push$' --date=unix --format=%gD`, the refs on stdin, so their number is not bounded by the
  command line; `%gD` names the full ref, and the newest time of each ref counts. It reads every push entry of those
  reflogs (`-1` would count the entries of all refs together), a few hundred lines. A ref deleted since its tip was
  read fails the whole read; then each status reads its own, `git reflog show -1 … --format=%gd <ref>`, which stops at
  the newest push, as one status outside an operation does. The statuses of a push (`compute_remote_statuses`, after
  the push or its rejection) put only the remote branches its `for-each-ref` found into that read: a branch the remote
  never took has no push time, and its missing ref would fail the read of all.

The cherry-pick algorithm ensures accurate comparison:
1. `--cherry-pick` - Excludes commits that are patch-equivalent (same content, different SHA); `--cherry-mark`, in
   the walk of the commits ahead, marks them `=` instead; above the baseline only, the baseline's copies come from
   `patch_equivalents`
2. `--left-only` / `--right-only` - Shows commits unique to remote/local respectively
3. `^baseline` - Excludes the baseline commits, which the remote has

Key components:
- **Remote status calculation**: `crates/sync-core/src/remote_status.rs`
- **UI display**: `src/lib/remote-status.ts`
- **Branch processor**: `BranchSyncContext` carries the baseline branch and `RemoteStatusMemo` the baseline commit and the
  remote tips, read once per sync (`crates/sync-core/src/branch_processor.rs`)
- **Sync orchestration**: Propagates baseline through entire pipeline

### Moved remote branches

Someone else may push to the branch of the user's pull request (a fix of a reviewer, a commit of a colleague), and
nothing in this clone moves its remote-tracking ref: the status still compares with what this clone pushed, the row
offers the push it had, and the push is refused (its lease is the head the row showed). The listing of the pull
requests answers the head of each branch on GitHub (`headRefOid`), which costs nothing more: after a listing the session
asks a fetch of each branch whose open pull request shows a head that is not its remote tip
(`domain_policy::refresh::moved_remote_fetch_due`, `repository_model::moved_remote::MovedFetches`), and the host runs it
as a push runs in the session (`Sessions::fetch_moved_remotes`): a sync meanwhile shows no remote status of the branch,
the status against the fetched tip goes into the table after it and the moved ref into the inputs the session knows, so
the next focus syncs nothing. The fetch (`sync_core::moved_remote`) reads the tips (one `for-each-ref`) and which heads
are here (one `cat-file --batch-check`); a head the tip has already (GitHub shows the older head for a moment after a
push of the user) fetches nothing, after one `merge-base --is-ancestor`; the rest is one `fetch_remote_branches`, then
the status of each branch against what it fetched. The status walks against the baseline commit the sync of the table
built the branches on (`BranchTable::status_baseline`), not its name: a fetch since that took a forced update of the
baseline to a history unrelated to the branches (a sync then waits, `unrelated_history`) would make the walk of a
branch its whole history.

- **Once per head**: the session remembers the last fetch of each branch (the head, the tip it left, whether the head is
  in that tip, how many attempts). The same head and tip ask again only while the head is not in the tip (the mirror
  GitHub shows lags behind the remote), after a minute, five and fifteen, then no more until another head; a fetch in
  flight asks none.
- **Never under a push**: a branch the app pushes is not fetched, and the fetch claims the remote refs it writes
  (`repository_model::ref_claims::claim_free_refs`), the push the free ones of its refs, at once. A push waits for no
  fetch: the fetch moves each remote-tracking ref only from the tip it read before (`fetch_remote_branches`,
  compare-and-swap), so a push that wrote a newer head meanwhile keeps it. Two pushes of one ref wait for each other
  in the registry of the operations (`Resource::Ref`).
- **The lease holds**: the status the fetch leaves lists the fetched commits as dropped, so a push replaces them only
  once the user saw them (a Force Push that asks first), as after any fetch ("Push lease").
- **The news**: the commits of others a fetch brought (`others_behind`, their authors) are news of the session
  (`NewsEvent::RemoteCommits`), told once per remote tip; the page shows them as the toast of the pushes of the branch.
- **What it misses**: a branch with no open pull request of the user, the pull request of a whole stack, a session
  signed out of GitHub, and `brd`, which reads no pull request heads; their remote commits show once a push is refused.

### The remote status in the session

The statuses a sync computes reach the windows as a part of the view of the repository's session (`TableState`,
[Session facts](git-operations.md#session-facts)), ordered by the one counter of the session (`facts::Sequence`): a
sync takes its number when it starts, the outcome of a push when it applies (`TableState::end_push`), so a sync that
started before a push never puts back the status it computed before it. While a push of a branch runs, the sync's
status of that branch waits aside: the outcome of the push replaces it, a push that fails leaves it. The outcome also
goes into the sync inputs the session knows (`SyncScheduler::pushed`: the remote-tracking ref the push moved), so the
focus after the app's own push syncs nothing, and no sync follows a push. The Patronus view reads the remote branches
as the session knows them (`facts::session_remote`: the status the table state holds over the table of the last sync;
a robot on a remote branch up to date by content took the branch as it is), `brd` the same from its own sync
(`branch_table::remote_facts`). The page writes no remote status and sends none to Rust: it waits for the version the
push's command answers.

## UI Display Considerations

### Commit Count Display
- `n↑` when the n commits to push are all the user's, `mine (n)↑` only when some are others' (`0 (n)↑` when none is
  theirs): in a single-author repository the total in parentheses only repeated the count. `formatPushCount` in
  `src/lib/push-summary.ts` writes it for the status text of the row.
- The push labels count the commits the push sends (`Push Branch (3)`, `Force Push Branch (3)`), whoever authored them; the
  description says the user's share: "2 of 3 commits to push are yours."
- The commits behind are named for what they are, the remote's: "The remote has 2 commits your branch doesn't (by Ann
  and Bob).", never "commits you removed": after a rebase the patch-equivalent copies don't count, so what remains is
  someone else's work or the user's own dropped commit, and the authors tell which.
- The older versions follow the commits to push, before the dropped ones: `1↑ · 1 amended`, `1 reworded`,
  `1↑ · 7 landed`, `4↑ · restacked`, `restacked` (nothing of its own to push), `1↑ · 1 amended · 2↓`. The description
  says "The remote has an older version of 1 commit amended here.", "The remote has the old message of 1 commit
  reworded here.", "Rebuilt on the new auth: the remote has older versions of 2 of its commits." and "The remote has
  older versions of 7 commits that landed."; the Force Push button starts with what it replaces, "Force push replaces 1
  commit amended here." or "Force push replaces the older versions of auth's commits.", instead of those lines, and its
  toast says "replaced 1 amended commit", "replaced 1 reworded commit", "replaced the parent's older commits" or
  "replaced 7 landed commits".

### The action of a push
What a push does over a remote status is one answer in Rust, the predicates of the status itself
(`crates/domain-types/src/remote_status.rs`, methods of `RemoteStatusUpdate`, so the sync that computes it reaches no
rule of `domain-policy`), for the app and `brd` alike: `push_action` answers create (no remote branch), push (a fast-forward), force (`drops`: remote
commits the branch lacks; `replaces`: older versions of its commits, amended, reworded, restacked or landed ones, or an
older piece of a stacked branch; neither: only rebased) or up to date (nothing to push, nothing amended, reworded,
restacked, landed or dropped). `sync_core::remote_status` stores it on the status it computes
(`RemoteStatusUpdate::action`), so every status that reaches the page (a row, a stack branch, an unapplied branch, a
push's outcome) and `brd` carries the one answer; `needs_push`, `drops_remote_commits` and `replaces_older_versions` are
its parts (`brd push`, `brd safe-push`, `brd status`), `pushes_again` the one retry of a push over a remote that
moved ([Git Operations](git-operations.md#push-and-land)). The orders of the pushes of several branches and what keeps
a branch out of them are the rule `domain_policy::push` (`crates/domain-policy/src/push.rs`), which reads these answers. A robot's restart reads the action too
(`domain_policy::holds::restart_action`, the view's `restarts`): a branch whose remote is not up to date is pushed first.

### Colours
The hue of a push comes from its risk (`getPushHue` and `getPushColor` in `src/lib/push-summary.ts`, on the action):
`warning` for a push that drops remote commits, `primary` otherwise, also for the force push of a rebased branch, which
only replaces the remote commits with their copies, and of an amended or restacked one, which replaces their older
versions (landed and reworded ones too). Up to date, and a safe push of none of the user's commits, are neutral; a
restacked branch with nothing of its own to push keeps `primary`, its remote branch is behind the user's work. The
push button and the status text use it. See [Outgoing Commits](../../openspec/specs/repository/outgoing/spec.md).

The `warning` hue is also the one push that asks first (a force push that `drops`): it drops someone else's work, so
its click opens the description with the dropped commits and a destructive Force Push that pushes. A safe push, the force
push of a rebased, amended or restacked branch too, pushes on the click: asking there would teach the user to confirm
without reading.

### Handling Rebased Branches
When branches are rebased onto latest master, the remote still has old pre-rebase commits. The `--cherry-pick` algorithm correctly identifies these as patch-equivalent: 0 behind and 0 ahead, so the branch is up to date. With new commits on top, only those are ahead, and the push is a safe force push (not a fast-forward, nothing dropped). A remote commit whose copy is only in the baseline, not among the commits of the branch or its ancestors, makes it no rebased branch: it is landed, and the push replaces it (Decision 10). A branch without new commits whose remote has them on an older baseline is on an older base (Decision 11): its row stays quiet, its push button is Push Rebased Branch ("The remote has these commits on an older master: the push replaces them with their copies on the current one. Nothing is dropped."), and a Safe Push start pushes it first.

### Review Status
The commit a review took, the source revision of a Patronus robot or the head of a pull request, is compared with the
remote tip and the counts, never with the local tip: the sync rebuilds an unchanged branch on every newer baseline, and
a hash comparison made a false "the branch changed" after each sync. The branch changed since the review when that
commit is not the remote tip, or the branch is not up to date. The remote tip at that commit with an up-to-date branch
is the same commits on an older baseline: no warning, a quiet line in the details (`getReviewCommitState` in
`src/lib/review-commit.ts`; [Patronus](../../openspec/specs/branch/patronus/spec.md),
[Pull Requests](../../openspec/specs/branch/pull-requests/spec.md)).

## Alternatives Considered

- **Count every commit ahead by hash, the baseline included** (the earlier design):
  - Why not: the remote has the baseline commits, so they cost nothing to push and are not under review. The count
    grew with every baseline update and summed the same commits over every branch.

- **Complex Commit Tracking with Metadata**:
  - Why not: Git's built-in exclusion syntax is simpler and more performant

- **Calculate Merge Base for Each Commit**:
  - Why not: Expensive operation, especially for branches with many commits

- **Use Git Notes for Commit Attribution**:
  - Why not: Adds complexity when simple exclusion syntax suffices

## Performance Considerations

- **Constraint**: Must not slow down status calculation
- **Same commits, same status**: a status is a function of the branch's tip, the remote tip, the baseline commit, the
  parent's head (a stacked branch) and the user's email. The sync walks these commits, not the refs, and remembers
  the status by them (`RemoteStatusMemo`):
  - **in the process**, push time included (at most 4096 statuses): a sync in which a branch, its remote and the
    baseline did not move answers its status without git, so the usual sync of the app, on focus, runs no remote
    status process at all. Its push time is the one of the first status of these commits, also after a push of the
    same commit again once the remote branch was elsewhere (push X, fetch Y, push X), a case the app accepts;
  - **in the object cache** (`remote_status`, `$GIT_COMMON_DIR/branch-deck/cache`), without the push time: every `brd`
    is a new process, and an unchanged `brd sync` walks no branch, it reads only the push times of all branches with one
    `reflog`. The key is a hash of the commits (full ids only: a status with a ref name is only remembered by the
    process), the email and where the commits of the stack ancestors came from (the sync knows them, a push outside it
    reads them), so those two never share an entry. The value holds the walks' answer, the commits ahead and the
    dropped ones (all up to `MATCHED_COMMITS_LIMIT`, else the first `DROPPED_COMMITS_LIMIT`), so the limit is part of the version, which a change of the walks bumps. The
    computed statuses are written in one transaction when the memo drops, none for a remote branch at the branch's tip,
    which ran no walk.
- **Solution**: one `for-each-ref` for the tips (none in the sync, which reads them with its branches), two walks per
  branch (ahead with mine and the identities, behind with the dropped commits, the identities and the fast-forward),
  none when the remote branch is at the branch's tip, and one `reflog` per operation for the push times of all its
  branches; the `^baseline`
  exclusion keeps the walk to the branch's own commits instead of every baseline commit since the last push. The
  commits ahead no longer carry baseline hashes to the UI. The identities of the stack ancestors cost the sync no
  process (it has every branch's commits); a push outside the sync reads them with one `rev-list`, and only when a
  behind commit matches nothing of the branch. Telling an amend from a rebased copy costs two processes, only for a
  branch with an older version of its own commit.

## References

- Implementation: `crates/sync-core/src/remote_status.rs`, `crates/sync-core/src/commit_homes.rs`
- Tests: `crates/sync-core/src/detection_remote_status_test.rs`
- Related: [virtual-branches.md](virtual-branches.md) - Virtual branch architecture