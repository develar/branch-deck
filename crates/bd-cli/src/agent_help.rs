/// What the reading commands write, for `brd --help` and `brd help agent`; a macro, so that `concat!` takes it
macro_rules! read_only {
  () => {
    "Read only: `brd status`, `brd plan`, `brd commits`, `brd suggest`, `brd check`, `brd robot`, `brd robot-stats`, `brd schema`,
`brd version`, `brd describe <branch>` with no setter, `brd update --status` without
--materialize, `brd lease status`, `brd series list`, `brd workspace`, and
`brd group`, `brd rename`, `brd restack`, `brd unstack`, `brd take-out`, `brd stack-together`, `brd update` (also --continue),
`brd pick`, `brd fold`, `brd fixup`,
`brd drop`, `brd unapply`, `brd reapply`, `brd move-hunk` and `brd reword` with --dry-run
write no ref, config, index or working tree: at most git objects (a trial, a replay, a move) and the
object cache (none with --no-cache); `brd check --build` runs its command in a temporary copy of each tree.
`brd push --dry-run`, `brd safe-push --dry-run` and `brd request-review --dry-run` sync first."
  };
}

/// The read-only line of `brd --help`
pub const READ_ONLY: &str = read_only!();

/// `brd help agent`: the rules and the workflow of an agent that groups commits into virtual branches
/// (docs/contributing/agent-cli.md), a core of at most 10 KB: every rule that waits for the user stays here, the fields
/// of an output and the other refusals are in the `--help` of its command (`after_long_help`). The first line names the
/// version (`version::VERSION`). `agent_help_test.rs` checks it against the commands and options
pub const AGENT_HELP: &str = concat!(
  "brd ",
  env!("BD_VERSION"),
  ": Branch Deck for agents. JSON on stdout, one object per run (each has \"schema\": 2 and \"operation_id\"); logs on stderr
(-v for debug). `brd <command> --help` says what a command prints and what each of its refusals asks.

Branch Deck groups commits ahead of the baseline by `(name)`, else issue group, else issue key, into
`{prefix}/virtual/{name}`; sync never touches the working tree. A stack names a parent, an existing virtual branch,
in `(parent/leaf)` or `refs/branch-deck/stack-parents` with `(leaf)`; the leaf names the branch.

Rules
- Ask the user first and run only what they approved: a push (`brd push`, also --force, --rebased,
  --restart-running), a Safe Push or a Dry Run (`brd safe-push`, also --cancel-running, --without-approvals, --allow-dangling,
  --allow-missing and --create-pull-request), `brd request-review`, a `gh pr create` that brd prints, `brd park`,
  `brd unpark`, `brd unapply`, `brd reapply`, and any change of a commit that another session made, a `brd reword` of its
  message too. Show what brd printed (`lands`, `review`, `dropped_commits`, the plan) when you ask. `pull_request.on`
  approves the push and the `gh pr create` of your branch after its pick.
- A branch `parked` in `brd status` stays local, and so do a branch built on it (`with` names the parked one) and the
  stack that holds it. `brd park <branch> --note '<why>'` and `brd unpark <branch>` only when the user asks (no rewrite;
  `idle_parked` lists the lines of branches without commits here).
- `brd need <branch> <needed>...` declares what lands before a branch (`brd need --help`, `brd companion --help`).
- `brd unapply <branch>` (`--dry-run`, `--expect-head <id>`) takes a branch and its files out of the checked out
  branch, kept as `{prefix}/unapplied/{name}` (`unapplied` of `brd status`); `brd reapply <name>` (`--dry-run`,
  `--expect-head <id>`) puts it back on top; `brd undo <undo_token>` takes either back. Only when the user asks. `brd push` and `brd safe-push`
  refuse an unapplied name (`unapplied`); `brd push --unapplied <name>` keeps a copy on the remote when the user asks.
  `branch_not_built` (sync first), `branch_checked_out`, `drop_conflict`, `reapply_conflict` and `nothing_to_reapply`
  change nothing: tell the user.
- Never reorder or squash commits yourself (`brd fold` folds fixup!, squash! and amend!; `brd update` drops landed
  ones); move a change only with `brd move-hunk`, never with plumbing. Never stash, reset, check out or commit the
  user's files: on `uncommitted_overlap` (exit 4) show `paths` to the user and ask.
- Only `brd update`, `brd pick`, `brd unapply`, `brd reapply`, `brd drop` and their undo write the working tree.
- Branch on `error.code` and the exit code, never on the message. 0 ok. 1 a conflict, never an error object: the
  output says what conflicts (`state: \"conflict\"`, a branch not built, `ok: false`). 2 invalid input: fix the
  arguments or the plan. 3 stale (`head_moved`, `locked`, `busy`, `plan_changed`): read again and retry. 4 refused:
  do what the table below or the `--help` of the command says for the code, else stop and show `message` to the user.
  5 git or network error: show it. Retry only when `retryable` is true, whatever the exit code.
- An error is {\"schema\":2,\"error\":{\"code\",\"message\",\"commits\",\"paths\",\"branches\",\"review\",\"blocks\",\"processes\",
  \"next_steps\",\"retryable\"}}; `paths`, `branches`, `review`, `blocks`, `processes` and `next_steps` only where they
  apply.
- Printed commands: run the `next` of `brd workspace`, `brd update` and `brd pick` as it says. Any other ready command
  waits for the user's approval when it pushes, starts or cancels a robot, or rewrites: the `push` of `brd sync`, the
  `fix` of `landing_needs` (`brd status --help`) and of `brd check`, and each `error.next_steps` entry with
  `needs_approval`.
- `brd fold --expect-head <id>`, as every write that takes it, refuses unless HEAD is still the `head` (or `new_head`)
  you read last: `head_moved` (exit 3). Every write prints `previous_head`, `new_head` and an `undo_token` (full ids:
  pass it as printed). A write whose step after it failed (a sync) keeps its output with `after_error`: retry that
  step, never the write. `brd undo <undo_token>` takes a write back, `undo_stale` (exit 4) once anything moved on.
- Ids are abbreviated per output: compare by prefix, or pass --full-ids.

Refusals that wait for the user (exit 4); the `--help` of the command has the rest:
- `push_too_large`: show `paths`; never raise `branchdeck.pushSizeLimit` yourself.
- `lease_rejected`: show `error.branches[].remote.dropped_commits`; `brd push --force --expect-remote <remote.head>` for
  that one branch only once the user approved.
- `robot_running`: wait until it merges; `brd push --restart-running`, `brd safe-push --cancel-running`/`--keep-running`
  once the user approved.
- `approvals_missing`: show `error.review`; `--create-pull-request` once the user approved; `--without-approvals` only
  when the user says so: Patronus fails it.
- `dangling_reference`, `missing_declaration`: fix the plan (`brd check --help`), `lost_binding` its commit;
  `brd safe-push --allow-dangling` or `--allow-missing` only when the user says it is a false alarm. `rules_unknown`,
  `generated_merged_by_words`: ask the user; `--allow-unknown-rules`, `--allow-generated-merged-by-words` only when
  they say so.
- `parked`: tell the user; never push, start or unpark a parked branch on your own.
- `low_disk_space`: tell the user; never pass `brd lease get --min-free 0` on your own.
- `unrelated_history`: show `message`; never reset, rebase or merge the branch onto the baseline.

Global options: -C <repo>, --prefix <p> (else `branchdeck.branchPrefix` of the git config or the app setting;
`prefix_source` of `brd status` names which), --full-ids, --no-cache, -v.
",
  read_only!(),
  "
`brd schema <command>` prints the JSON Schema of its outputs (every `state` with its values), `brd schema` the index of
commands, `brd version` the versions.

Workflow: the commits into pull requests
1. Look. `brd suggest` prints a plan checked by a trial sync (exit 1: edit the plan): quote the `why` of a cluster to
   the user, review the `weak` ones first; `brd suggest --help` has its fields.
2. Plan and check. A plan is {\"branches\": {\"<path>\": [ids]}, \"unassign\": [ids], \"issue_groups\": {\"<name>\":
   [keys]}, \"ungroup_issues\": [keys], \"unstack\": [branches], \"descriptions\": {\"<branch>\": {\"title\", \"body\"}}};
   a path is a branch, or `parent/leaf` for a stacked one. Run `brd check --plan plan.json` until the `result` of every
   branch is `ok`; `brd check --fix` searches the regroup that fixes the rest. First run `brd check --help`: what each
   `result` asks.
3. Apply. `brd group --expect-head <head of brd suggest> --sync --plan plan.json`: one message-only rewrite, then a sync.
   `brd rename`, `brd restack`, `brd unstack` and `brd take-out` take the same options;
   `brd stack-together <branch> <branch>...` stacks oldest-first.
   `brd describe <branch> --title ... --body ...` sets the pull request text of a branch. `brd group --help`: its
   refusals, its undo.
4. Push the branches, never into master (`brd land`). Show the result to the user; once approved,
   `brd push <branch>...`, and name every branch of `branches`. Each has a ready `gh pr create` into the baseline; pipe
   its `body` into it. `brd push --help`: the refusals and the stack branches.
5. Safe Push (Patronus). First, always, `brd safe-push <branch> --dry-run`; show the user `lands` (a stacked branch lands
   what it is built on, in one robot; `--whole-stack` the whole stack) and `review`. Once approved,
   `brd safe-push <b>` (`--patronus-dry-run`: a Dry Run). `brd safe-push --help`: its fields, every
   refusal. Any route: `brd land --help`.
6. Review. `brd request-review <b> --dry-run` names whom; once approved, run it without
   (`brd request-review --help`). After landing: `brd close-review --help`.
7. Robot. `brd robot <branch>` (`--full` after a failure: why, what to fix; `brd robot --help`).
8. Stats: `brd robot-stats --help`; plan: `brd plan --help`.

Other tasks
- Before the first edit of a session: `brd workspace` says where to work, how to write a subject and whether the
  landing includes the pull request; follow its rules and `next`, the user's words win.
- Update the branch onto its baseline: `brd update` (--no-fetch, --dry-run), the app's Update Project; a conflict opens
  a resolve session (exit 1), which `brd help update` explains.
- Several sessions on one branch: `brd lease get` leases a worktree, `brd lease pick` in it lands its commits where it
  was cut from, `brd lease return` gives it back; `brd pick --from <worktree> --follow` (or `brd pick <rev>`,
  `<a>..<b>`, --remote; --expect-head, --dry-run: `brd pick --help`), never `git cherry-pick` (`brd help worktrees`).
- Squash: `brd fold --help` (fixups, `brd fixup --help`), `brd squash --help` (what the user names). Your commit that
  must not land: `brd drop --help`, never `git revert`.
- A message to change: `brd reword <commit> --subject '<subject>'`, its `(prefix)` kept; never an empty `amend!` commit
  or plumbing for it (`brd reword --help`).
- A change in the wrong commit: `brd move-hunk <from> <to> <path>` (`brd move-hunk --help`).
- `brd install` installs `brd` and the skill (`brd help skill`); `brd unattended --help`; `brd agents --help`;
  `brd series --help`.
"
);

/// `brd help update`: the update and its resolve session (openspec/specs/cli/update/spec.md); `agent_help_test.rs` checks it with
/// `AGENT_HELP` against the commands and options
pub const UPDATE_HELP: &str = "\
brd update: bring the checked out branch onto its baseline (e.g. origin/master, `upstream` in the output), as the app's
Update Project, and resolve its conflicts outside the working tree. Other sessions may work in the same tree: brd never
stashes, resets or checks out, and only the finish writes the working tree, through the guarded update (only the files
the update changes; local changes on them refuse it, `uncommitted_overlap` with `paths`).

`brd update` fetches the baseline (--no-fetch: the last fetched state; --dry-run: the check only, no fetch, nothing
written but git objects). Exit 0: `state` is up_to_date, fast_forward or rebase, the last two with an `undo_token`.
Exit 1: a commit conflicts, and a resolve session opens, one round per conflicting commit. The session belongs to this worktree
and branch, and keeps the baseline it started with (in a lease, the session of `brd lease pick`: the branch it was cut
from, `upstream`, on its detached HEAD; its finish names `brd lease pick` in `next`); peers' commits on top of HEAD join it as more rounds. Running
`brd update` again prints the open round (and writes its missing copies); `state: pending` (exit 1) means every
commit is resolved and `session.next` finishes. A conflict of git that its words resolve (`branchdeck.resolveByWords`, on by
default) needs no round: the update commits the result and lists the commit in `resolved` (`commit`, `new_id`,
`conflicts`, `files`); tell the user. When every conflict resolves so, the update applies with exit 0.

Dropped commits: `dropped[]` names each local commit the update dropped, with the baseline commit it landed as
(`upstream`) and its `proof`: `patch_id`, `replayed` or `changed_lines` (the baseline proves it has the change, so
the replay left it out, as `git rebase` does), `empty` (its replay left it without a change), `landed` (a round of
--landed) or `user` (--drop-empty). The first output of a session, its repeat, `brd update --status` and the finish
list them; a round of --continue prints `dropped_count` only. You never drop a commit yourself.

Ask the user only when brd says so, and only once. An output with `ask_user: true` lists its `reasons`: `blocked_paths`
(local files on paths the finish writes, `session.blocked_paths`) and `landed_differs` (a drop as landed loses lines).
An error with `ask_user: true` (`uncommitted_overlap`, `empty_resolution`, `landed_differs`) names the decision in
`message`. Show the user that output and ask about all of it at once; follow everything else as brd says.

A round (`state: conflict`, `session`):
- `session.commit`: the local commit being replayed, its `subject`, `body` and `patch` (the commit as a patch: the
  intent to reapply). `landed_as`: the baseline commit with the identity of this commit (the same author, author time
  and subject; also for a fixup of such a commit), or with the changed lines of this commit and the commits it landed
  with (a pull request squashed under another identity), or the commit GitHub merged the pull request that pushed them
  as (`by`: `key`, `changed_lines`, `pull_request` with its number in `pull_request`), its `local_only` lines (what this
  commit changes and the baseline commit does not: what a drop loses; `+` added, `-` removed) and `upstream_only` lines
  (by pull request, an edit of the review). Without `ask_user`,
  `session.next` drops the commit with --landed: run it, no question. With `local_only`, or when the baseline no longer
  has the change of a squash as it is (`session.commit.hint`), `ask_user` is true: with the
  user's yes, run `next` with --user; with a no, resolve the files and run `brd update --continue --round <n>`. The
  first output of a session lists every such commit in `session.landed_differs[]` (`commit`, `subject`,
  `landed_as`): ask once about all of them, then use each answer in its round.
- `session.files[]`: `path`, `kind`, and absolute paths: `edit` (the merge result with zdiff3 markers, the file to
  edit), `before` (the commit's parent), `onto` (the new parent: the baseline and the commits replayed so far),
  `commit` (the commit's version), `markers` (blocks left), `upstream_commits` (who changed it upstream), `hint`.
  `rename_rename` has `renamed_from` (the base name) and `commit_path` (the commit's name); `--take` and `--delete`
  accept any of the three names. `generated_by` (a lock file by its name, `linguist-generated` by its attributes, or
  the `line` of the header that names its generator): a generated file, which brd never merges by words; never edit
  it: take a side, then after the update run its generator and commit what it changed as `fixup! <subject>`.
  `session.marker_labels` names the ids after the markers. `session.blocked_paths`: local changes that will block the
  finish (the first 100, all 101 rather than one left out; `blocked_paths_omitted` counts the rest). `session.next`
  is the command that continues. A round prints only its own files; `brd update --status` adds the rounds resolved so
  far. `session.resolved` lists the rounds that resolved themselves by words: they count in `round`, so round 3 can
  be your first.
- Edit only the files at `edit`, never the same path in the working tree. Keep the change of `onto` and reapply the
  intent of the commit; change only the lines between the markers, keep the line ends, and remove every marker. A
  change that the commit needs outside the blocks or in another file goes into a `fixup! <subject>` commit after the
  update, folded with brd fold; a lost-bindings round (below) is the exception. Write a copy as UTF-8 without a byte order mark: in Windows PowerShell with
  `[IO.File]::WriteAllText(<edit>, $text)`, because `Set-Content` and `Out-File` add a BOM or write UTF-16.
- `kind` content: edit `edit`. `kind` modify_delete or rename_delete (one side deleted the file; `renamed_from`
  names its path before a rename): `--take onto:<path>`,
  `--take commit:<path>` or `--delete <path>` on the --continue command, or edit `edit`. `kind` rename_rename: those
  takes keep the selected side's name and delete the other, while `--delete` removes both names; use
  `--rename-to <path> <new-path>` to write the checked `edit` copy under a new name. Every file needs a resolution:
  a missing file is never a delete.

A lost-bindings round (`session.round_kind: lost_bindings`): every commit is replayed and git merged them, but the copy
of `session.commit` removes the import or the private declaration of a name that the upstream uses again in the same
file, and the build would fail. `session.lost_bindings[]` names each (`file`, `name`, `binding`: import or declaration,
`binding_line`, `use_line`, `commit`); a conflict round of the same commit comes first. `kind` lost_binding: `edit` is
the file at the session's tip, without markers; edit it anywhere to keep the binding or drop the use.
`brd update --continue` writes the edits as one new commit `fixup! <subject>` on top (the replayed commits stay) and
refuses a name the edit still leaves unbound (`lost_binding`, exit 4); --keep-name <name> (repeatable) keeps a name
unbound only when the user says it resolves another way (`verify.kept_names`). After the update `next` names `brd fold`.

`brd update --continue --round <n>` commits the round's resolution, replays the rest and opens the next round (exit 1)
or applies the update (exit 0). --take, --delete and --rename-to resolve files without editing the working tree
(repeatable); --rename-to takes the file's any name and the new path. --landed <commit> takes `onto` for every file and
drops the commit as landed; --user adds the user's yes.
`brd update --continue --dry-run` checks the resolution; it moves no ref and writes nothing but git objects. Exit 2:
`unresolved_markers`, `resolution_outside_conflict` (a line outside the blocks changed) or `missing_resolution`, with
`paths` and the copies in the message: fix those copies and run it again. A refusal changes nothing: the round stays
open and the copies keep your edits (`edited` in the round). `round_moved` (exit 3):
another round is open; `brd update` prints it. `empty_resolution` (exit 2, `ask_user`): the resolution leaves the
commit without changes; with `landed_as`, use --landed <commit> instead; else ask the user, then add --allow-empty
(keep an empty commit) or --drop-empty <commit> (drop it). `not_landed_round` (exit 2): the round has no `landed_as`.
`landed_differs` (exit 2, `ask_user`): `local_only` is not empty and --user is missing. `landed_not_empty` (exit 2):
with `onto` the commit still changes `paths`; resolve the files instead.
At exit 0, `resolutions[]` lists per round the `commit`, its `new_id` (null for a dropped commit; `empty: kept`
for an empty commit) and per file `how` (edited, onto, commit, deleted; words for a round that resolved itself,
with `words` on the round) with `dropped_upstream_lines` and `dropped_commit_lines`: the lines of a side's change
that the result lost; a round of --landed has `landed_as` and `local_only` instead. Report each resolution to the
user, these lines first. `verify.paths` names the files whose result no side had as it is (edited, commit, deleted,
words): build, and run the tests of these files; a rename_to resolution names its written path. `verify.regenerate`
names the generated files that the local commits and the baseline both changed, with `generated_by`, also after an
update without a conflict: run their generators, then build and commit what changed as `fixup! <subject>` of the
commit that changed the file. Without `verify`, the build is enough. On a failure commit the fix
as `fixup! <subject>` and run `brd fold`, or take the update back with `brd undo <undo_token>`.

`uncommitted_overlap` at the finish (exit 4) keeps the session: once the user moved those files, run
`brd update --continue` again. `finish_pending` (exit 4): the branch moved, but its files did not follow; the message
says what is left.
`session_stale` (exit 4): the branch was rewritten or HEAD left it; `unsupported_conflict` (exit 4): each refused path
is listed with its conflict type, and an unsupported rename/rename is shown as `from → onto / commit`. Stop and read
the paths. The message names `brd update --abort`, then `brd unapply <branch>` only when that branch's dry run
succeeds; otherwise abort and ask the user. `brd update --abort` removes the session and its copies (nothing else
changed); --worktree <id> removes an orphaned session of another worktree, a live one
only with --allow-live-session, once the user approved.
`brd update --status` prints this worktree's session and every session of the repository (`orphaned` ones too), and
changes nothing; --materialize writes the missing copies, with --overwrite-edited all of them. --dir <path> puts the copies of a
new session into an empty directory outside every worktree, for a sandbox that keeps .git read only; in a lease the
copies are in `notes.local/resolve` already, outside .git.
";

/// `brd help worktrees`: how agent sessions that share a checkout work beside each other, each in a worktree of its own
/// (openspec/specs/cli/pick/spec.md); `agent_help_test.rs` checks it with `AGENT_HELP` against the commands and options
pub const WORKTREES_HELP: &str = "\
brd help worktrees: several sessions on one branch. Each session commits in a worktree of its own (a lease: a linked
worktree, often a detached HEAD, sharing the git dir); its work counts once it is on the shared branch of the shared
checkout. One owner rewrites that branch: `brd update`, `brd fold`, `brd group`, `brd rename`, `brd reword`. Every other
session only adds commits to it, with `brd pick`, never with `git cherry-pick`, a rebase or a reset in the shared
checkout; the rewrites it may run are a `brd reword` and a `brd drop` of its own landed commit (step 4). In its own
lease, the commits that the shared branch lacks are its own to rewrite before the pick, on its detached HEAD too,
which stays detached, and without a sync there (a sync needs a branch): with `brd fold`, `brd squash`, `brd drop` and
`brd reword`, never with an amend, a rebase or a reset of git.

0. Lease your worktree when `brd workspace` says `lease.on` (`branchdeck.agentLease`, on by default; its `next` is the
   command): `brd lease get --holder <your name>` in the shared checkout (or -C <shared checkout>). It
   prints `path`, a worktree of the pool at the HEAD of the shared checkout (`--at origin/main`: at the fetched tip of
   that remote branch; `branchdeck.leaseAt` sets it), detached, `lease_id`, `home` (the
   `checkout` and the `branch` your commits land on), `notes` and `next` (the pick of step 2, with `pull_request.on` the
   push after it, the return of step 5, the notes command); work and commit only there, never `git worktree add`, never
   `git stash` (every worktree of the pool shares one stash). A free slot is moved to that HEAD (`reused`: only the diff is written); with
   none free the pool adds one (`created_by`: `clone`, an APFS clone on macOS without what the `delete` clean rules
   delete, or `checkout`), one at a time: a get waits while another adds a slot, says whom it waits for on stderr,
   and takes a slot freed meanwhile (`waited_for_clone_ms`). --branch <name> (-b) creates a branch there. `skipped`
   names free slots with local changes (`dirty`) or processes in them (`busy`); the get stops the Bazel servers of a
   free slot itself (`stopped_servers`). `seeded`: ignored local files that `.worktreeinclude` names, copied from the
   shared checkout.
   `low_disk_space` (exit 4): the volume of the pool has less free space than `branchdeck.leaseMinFree` asks; tell the
   user, never pass --min-free 0 on your own. Before it adds a slot the get takes over an idle lease, one whose
   holder process has been gone for an hour, when every commit of it is on its home branch (by a pick, a patch id,
   the identity and the twin of `brd update`, the mapping note of a sync) and its tree is clean: `took_over` names its
   holder, its lease and the commits it found landed (`landed`, each with its `proof`). When its only work is local
   changes that nothing touched for `branchdeck.leaseIdleChangesAfter` (12h), the get takes it over once they are
   patches in its notes (`took_over.preserved`: `changes.patch` on `base`, `staged.patch`). One with other work its home branch
   lacks is never touched: `skipped` (`idle_with_work`) and `idle_leases` (which checks no process: `brd lease status`
   says `busy` for one a session works in) name it with its `commits`, `paths` or
   `operation`; tell the user, never give it up with `brd lease return --confirm-preserved` on your own. `brd lease reclaim --idle`
   returns every idle lease whose work landed (`reclaimed`) and names the rest (`kept`; `skipped` with its `reason`,
   `holder_unknown` when no holder process was recorded: tell the user, never return it on your own); --dry-run only
   reports, --keep and --age as for the return. Below the minimum free space the get returns the idle leases of the
   machine whose work landed itself (`reclaimed`); the ones with work stay the user's to decide.
   `lease_reclaimed` (exit 4): your lease was taken over while your session was gone, as its work had landed; that
   worktree is another session's now (its branch stays): stop working there and get a lease of your own (`next`).
   `notes.local` of the worktree links to `notes`, a directory of the lease in the pool directory, outside the worktree,
   that git ignores: logs, probes and patches go there, and they outlive the return, which removes the link (the next
   holder of the slot starts with empty notes). `brd lease notes` names the notes of your lease, --lease-id <id> or --holder <name> those
   of another, held or returned, --list their files; the notes of a returned lease expire after
   `branchdeck.leaseNotesKeep` (14 days). Without a lease (a lead in the shared checkout, an investigation),
   `brd notes --holder <name>` makes the notes of that holder once in the pool directory and names them (`path`) from
   the shared checkout or any lease, so its lanes may write there too; no link, nothing in a checkout. They expire
   `branchdeck.leaseNotesKeep` after their last `brd notes` or write, and `brd lease notes --holder <name>` lists them
   (`holder_notes`). `brd notes` in a lease names the notes of the lease.

1. When `brd workspace` says `subject_branch.on` (`branchdeck.agentSubjectBranch`, on by default), write the prefix
   when you commit, never later; off, write the subject as the repository does, and the owner groups the commits
   (`brd suggest`, issue keys). A subject is `(branch) ` and then the subject form of the repository (its agent
   instructions, else its `git log`): the push drops the prefix, so the rest alone must pass the commit rules of the
   repository (`message_format`). A new branch is `(name) `; `(parent/leaf) ` only stacks it on an existing virtual
   branch, never on the baseline or the checked out branch (`baseline_parent` in the pick), and is written once; once
   the stack parents know the leaf, `(leaf) ` and then that form is enough, as a plan of `brd suggest` writes it.
   `(parent/leaf)` on a commit of a branch that is a root stacks the whole branch on `parent` (`reparented` in the
   pick); two parents for one branch are conflicting parents, `brd restack <leaf> <parent>` keeps one. The branch is a
   readable name of a few words, never an issue id as the name; an issue id stays in the subject after the prefix, or
   in the body. A series of commits is a stack
   root with one leaf per logical group; a change on its own gets a root of its own. One deliberate commit per change:
   no `fixup!` subject for a branch not pushed yet, `brd fold` would fold it into its target; a change to a pushed
   branch (an open pull request) is a `(branch) fixup! <subject>` commit, folded only when the user asks. Rename a branch with
   `brd rename <old> <new>`, which rewrites every prefix, children included. `brd suggest` is for commits that came
   without a prefix.
2. Land each commit that builds and passes its tests at once, from your lease: `brd -C <your lease> lease pick`, the
   `next` of `brd lease get` and `brd workspace`. It is `brd pick --from <your lease> --follow` run in `home.checkout`,
   onto `home.branch`, whatever moved there since: no test again on the new tip, a conflict comes back to you. From a
   worktree that is no lease, with -C <shared checkout>: `brd pick --from <your worktree> --follow`. brd replays the
   commits onto the branch in memory, under the repository lock that every worktree shares, so no fold or update runs
   halfway through it; the files follow, and --follow moves your worktree onto the new tip (its local changes on
   other paths stay). With nothing to land, `brd lease pick` only moves your lease onto the tip (`up_to_date`,
   `followed.state: moved`): the commits of the other sessions. To bring unlanded commits onto the tip without landing
   them (a newer `home.branch` to build on, its conflict to resolve before the pick), run
   `brd -C <your lease> lease follow`, never `git rebase`: the update of the lease that a conflict of the pick runs,
   printed as `brd update` prints it, its conflict a resolve session in the lease (`brd help update`); nothing lands.
   It waits for the repository lock as the pick does (`brd lease follow --lock-wait <secs>`). When `brd workspace` says `pull_request.on`
   (`branchdeck.agentPullRequest`, off by default), the landing goes on without asking: the push of `next`
   (`brd push <branch>` with -C <home.checkout>) and the `gh pr create` it prints for a branch without a pull request;
   off with a `reason` (the Push route), the pick is the landing: no push, no pull request.
   - `picked[]`: the copies, each with the `group` it lands in; `grouped_by: none` is a commit without a prefix: fix
     the subject before the owner groups it.
   - `dependencies[]`: a commit whose prefix names a branch that is not built on the branches it needs (`depends_on`:
     its hunks change what their commits wrote), so that branch can't sync. Fix the prefix in your worktree before
     the pick (--dry-run says it too), or after it run `brd group` with its `plan` (the commit moves into the branch
     that holds them) or its `restack`.
   - `already_present[]`: commits whose change the branch has already (`on`: its commit with the same patch; `by`:
     `patch_id`, left out before the replay, or `empty`, the change in another form); never an empty commit.
     `state: up_to_date`: nothing was left to pick.
   - `state: conflict` (exit 1): nothing landed. `brd lease pick` gives the conflict back to your lease: it updates the
     lease onto the tip of `home.branch` (`update`; the message of the commit of its round is in its `patch`), and the
     conflict opens a resolve session there (`brd help update`); the lease moves only when `brd update --continue` finishes it, `brd update --abort` closes it. Resolve it
     (regenerate a generated file, never keep one side of a code hunk), build and test, then `brd lease pick` again (the
     `next` of the finish). An update that applies at once because its words resolved the conflict lands nothing
     either: `conflict.next` names the merged files (`update.verify.paths`); read those hunks, build and test, then
     `brd lease pick` again. Only an update that resolved no content (the conflicting commits dropped as present) is
     picked again at once. From a worktree that is no lease, do what `conflict.next` says: move the worktree onto the
     branch, make the commit again there, pick again. Never `git cherry-pick` it into the shared checkout: it leaves `CHERRY_PICK_HEAD`, which blocks
     every rewrite.
   - `uncommitted_overlap` (exit 4): local files of the named worktree sit on paths the pick writes; ask the user.
     `range_unknown` or `source_on_newer_baseline` (exit 4): name the commits (`brd pick <first>^..<last>`), or ask the
     owner to update the branch first. In a lease `brd update` onto the baseline is `lease_follows_home` (exit 4): it
     would move the lease past its branch; `brd lease follow` (its `next_steps`) brings it onto the tip without
     landing, `brd lease pick` lands its commits and brings it there, the owner updates the branch.
   - `brd lease pick`: `home_branch_switched` (exit 4): the shared checkout has another branch checked out than at the
     get, nothing landed; ask the user, and pick again once the branch is back (`brd workspace` shows
     `home.switched_to`). `no_home_branch` (exit 4): the lease was cut from a detached HEAD, no branch is named; ask
     the user where the commits go. `no_lease` (exit 2): run it inside your lease. `resolve_in_progress` (exit 4): the
     session of its conflict is still open; finish or close it first.
     In the lease, `brd workspace` names `home.build_config_changed` when `home.branch` changed the build config since
     the lease forked: your builds use the old config, so run `brd lease pick` before the next build, once your commits
     pass their tests, or at once when nothing is unlanded.
   - `unchecked_tree` (exit 4), of `brd lease pick` and `brd pick` alike: the repository sets `pick_requires_check` in
     `.branchdeck.toml`, and no green build or test recorded the tree of your HEAD (the check tool writes
     `bd-checks.jsonl`; a raw build writes nothing); run the build and the tests on this tree, then pick again
     (`next_steps` runs the last check of the worktree again; without one the message names the check tool of another
     worktree). A pick that lands nothing only follows, and needs no record. A pick of revisions (`brd pick <rev>`) names no worktree
     whose records brd could read: pick from the worktree that built them. `--dry-run` shows `check` (`ok`,
     `carried_over`, `stale`, `missing`). After an update of the lease that applied without a conflict the check need
     not run again: a green record of the tree before it carries over (`carried_over`, with `untested_master_commits`);
     an update that needed a resolution needs the build and the tests again. `brd lease pick --allow-unchecked
     '<reason>'` (`brd pick --from <worktree> --allow-unchecked '<reason>'`) lands without a check: only when the user
     agreed or the change cannot break a build (docs only), and the reason says which.
   - `message_format` (exit 4), of `brd lease pick` and `brd pick` alike: the repository sets `[commit] check` in
     `.branchdeck.toml`, and its commit rules reject the message of a picked commit after its `(branch)` prefix;
     nothing landed. `error.message_format` names the `commits`, the `hint` and the `documentation`. Reword each one
     where it was made (`brd reword <id> --subject '(branch) <subject>'` in your lease), then pick again.
     `brd lease pick --allow-message-format '<reason>'` (`brd pick --allow-message-format '<reason>'`) lands them as
     they are: only once the user agreed. A WARNING one lands and is named in `message_warnings`.
   - `baseline_parent` (exit 4), of `brd lease pick` and `brd pick` alike, a dry run too: the prefix of a picked
     commit stacks its branch on the baseline or on the checked out branch, as `(master/leaf)`; nothing landed. A
     branch without a parent is built on the baseline already: run the `brd reword` of `error.next_steps`, which
     keeps `(leaf)`, then pick again.
   - `followed.state` `head_moved` or `blocked`: the branch moved, your worktree did not; the same command again moves
     only the worktree. A build daemon or a file watcher of the worktree may need a restart after it moved.
   - `brd undo <undo_token>` moves the branch and your worktree back.
   - Each step goes to stderr with its time (`steps` of the answer). While another process holds the repository lock,
     the pick waits as long as that holder lives, naming it every 10 s, up to 540 s (`brd lease pick --lock-wait
     <secs>`, `brd pick --lock-wait <secs>`): no retry loop, no `timeout` wrapper, give the call 10 minutes. `locked`
     (exit 3) only past that bound: run it again.
3. Check that the branch still holds your work after the owner rewrote it: `brd lease pick --dry-run` in your lease
   (elsewhere `brd pick --from <your worktree> --dry-run`)
   (`up_to_date`, every commit `already_present`). Never compare by date (a `git log` limited by time): a rewrite can
   change the dates, and a fold changes the ids; compare subjects without the `(prefix) ` only as a hint, the content
   decides.
4. The owner's rewrites take the same lock and refuse while a cherry-pick, rebase, merge or revert is in progress in
   the shared checkout (`operation_in_progress`). After a rewrite, the owner tells the other sessions its new HEAD
   (`new_head`); they pick again or check with --dry-run. Nobody squashes, amends or redates another session's
   commit. A rewrite gives the commits after it new ids: the next write of a session that read the old HEAD gets
   `head_moved` (exit 3), and `brd group --allow-append` does not help, the old HEAD is gone: read the status again.
   To fix the message of your own commit after it landed, run `brd reword <commit> --expect-head <head> --subject
   '...'` from your worktree with -C <shared checkout>, without --sync (the owner syncs); your worktree needs nothing,
   a later pick or return finds the commit landed by content. To drop your own commit after it landed (one that must
   not land, never a revert), `brd drop <commit>` in your lease refuses it as `drop_in_home` and names the two steps:
   `brd -C <shared checkout> drop <commit> --expect-head <head>`, whose files follow there (`uncommitted_overlap` when
   the user's files are in the way: ask), then `brd lease pick`, which moves your lease onto the new tip. A reword or a
   drop of a commit that another session made is the user's to approve. The user reviews what the sessions landed: `brd mark-reviewed
   <branch>` (experimental, no rewrite) keeps the base and the tip of a branch as reviewed, so that the next review
   starts there (`mark-reviewed --base <parent>` for a stacked branch: only its own commits); run it only when the
   user says they reviewed the branch. `brd review-plan <branch> --since-reviewed` (moves no ref; `review-plan --base
   <parent>` as for the mark) lists the commits added, rewritten or reworded since then (`message_change`: what their
   message added and removed), and `scope`, what changed since as one
   diff: `git diff <base> <head>` of it, the plain range of commits added on top, or with `carried` the reviewed
   change carried onto the base, also after an amend or a rebase; its `api` names the public declarations they change, ranked by their usages
   from accio, `files` the facts of each file (mechanical, untested, its links), `links` which file uses which and
   `dependencies` the entries the commits add to, remove from or change in the build files, `registrations` what their
   plugin descriptors register (services, extensions, registry keys, listeners, actions, content modules), from accio;
   `order` lists the files to read, each declaration before its uses, and `units` the changes to read once in that
   order (a form, a body, a new or removed declaration, one unit per mechanical kind and repeated edit); `reading` what
   the pair leaves to read, by the role of each file, proven from the marks of the diffs.
5. End the session with `brd lease pick --return` in your lease (`brd -C <your lease> lease pick --return`): it lands what is left without moving your lease
   onto the new tip, then returns the lease in the same call (`returned`), the pick being the proof of its commits; a
   conflict or a refusal of the pick keeps the lease as without it, and a refusal of the return after the pick landed
   keeps it too (`return_refused`, with the refusals below); `source_head` is the commit the slot is freed at, which
   holds your commits after a `brd undo <undo_token>` (that undo moves only the branch). `brd lease pick --return
   --stop-own` passes `--stop-own` to the return. With nothing to pick onto, or once the commits landed: `brd lease return` inside it (or --workspace <dir>;
   --lease-id <id> refuses another lease, and alone returns the slot of that lease from any checkout; --holder <name>
   returns the one lease of that holder from any checkout, and names the ids of several). It frees the slot, removes the `seeded` files and detaches a branch, which stays. First it cancels each run of `brd-host` of the worktree that has no end on its host (`cancelled_runs`): no client follows it after the return. A host that does not answer holds the return for a few seconds; the return goes on, and `uncancelled_runs` names each such run with the `brd-host cancel <host> <run>` that cancels it; a get that takes over a lease and `brd lease reclaim` do the same. Refusals
   change nothing: `unlanded_commits` (exit 4, `commits`): commits that the branch of the shared checkout lacks by
   content (a dry run of the pick, the patch id, the identity and the twin of `brd update` or the mapping note of a sync
   prove a commit there, also after the owner rewrote the branch or a robot landed it with a conflict resolution); land
   them with step 2 first; `resolve_in_progress` (exit 4): the
   resolve session of a pick is open in it, finish it (`brd update --continue`, then `brd lease pick`) or close it (`brd update --abort`); `dirty_worktree` (exit 4, `paths`): commit and land them, or ask the user; `slot_busy` (exit 4,
   `processes`: each with `argv` and `kind`): a process works in it; read `processes`, never `ps` or `lsof`. `kind:
   holder` is a command of your own session (a Monitor, a command run in the background): stop it with your own tool, or
   once you no longer need its output, `brd lease return --stop-own` ends it and every process it started, then
   returns (`stopped_processes`; it ends nothing while another refusal stands); with only such commands in the slot,
   `error.next_steps` starts with that return. `kind: other` is a process of another
   session (a shell, a build, a test run): wait until it is done; never kill it. `host_slot` (exit 4, `paths`):
   the worktree is a host slot (holder `bd-host/<n>`) that `bd-host` lends to the runs of other machines, never yours. A repeat after a timed-out call is
   safe: it waits for the running return and answers `joined: true`. Not counted: your own session (brd, its ancestors
   and their process groups: the `jq` of `brd lease return | jq`), git's background maintenance (`maintenance`: a
   repack after a commit, which writes only the shared object store; `maintenance_started`: the return started it
   between leases, `branchdeck.leaseMaintenance`), git's fsmonitor daemon (on macOS a get or a return starts it in a
   worktree of a large repository, `branchdeck.leaseFsmonitor`; never stop it: a trim stops it) and `caffeinate`. The Bazel servers of the
   worktree (`--workspace_directory` in it, `kind: bazel_server`) serve only it, with an output base of their own: the
   return stops them with SIGTERM (`bazel shutdown` on Windows) once no other process is there (`stopped_servers`; their output bases stay), so
   never run `bazel shutdown` or kill one first. So it stops the daemons that `[slot] servers` of `.branchdeck.toml`
   in the main worktree declares (`kind: slot_server`, with its `rule`), and the daemons of `[slot] ignore` (`kind:
   ignored`) keep no worktree busy; a daemon of a tool that serves only the worktree and is `other` belongs there: ask
   the user, never kill it. --confirm-preserved discards the changes and gives up the
   commits, only when the user said so. `brd lease status` lists the slots and their leases from the pool state
   (--processes adds the processes in each; `holder_alive`, `idle` with `idle_with_work` or `busy`, `reclaimed`, `free_bytes`; `brd lease list` is the same).
   `brd lease status --brief` is one flat object per slot (`slot`, `state`, `path`, `holder`, `branch`, `lease_id`,
   `holder_alive`) to read whole, no script needed; `--holder <name>` keeps only the slots of that holder.
   `busy`: the holder process of the lease is gone, but a process of another session works in its slot (`processes`):
   the session of the lease lives as another process, a resumed one: never return that lease. A resumed session
   becomes the holder of its lease again with `brd workspace` or a command that writes the worktree or its branch,
   run inside the worktree (`holder_rebound`), not with `-C` from outside nor with a command of the pool, and not from
   a shell that owns a terminal (a tab, a pane of tmux).
   The return applies the clean rules of
   `.branchdeck.toml` (`cleaned`: stale cargo units, build output, test artifacts; a `delete` moves its paths into the
   trash, which a process of its own deletes after the answer (`trash_sweeper`, its pid); `clean_error` when the file
   does not parse, the return still succeeds); the notes of the lease are no path of the worktree, so no rule deletes them:
   `brd lease return --no-clean` applies none, and `brd lease return --keep <n> --age <duration>` changes every cargo
   rule for this call. `brd lease clean` applies the rules now (--free: the free slots; --leased: only the cargo rules of the leased slots,
   under the locks of cargo, the lease kept (`leased_by`); --host: the idle host slots; --dry-run only reports; --keep,
   --age as for the return, never for a leased slot). `brd lease trim` deletes the free slots past `branchdeck.leaseMaxSlots` (10; --max <n> for this call) of every pool of the
   machine with their Bazel output bases (--plan only reports); a get below `branchdeck.leaseMinFree` returns the idle leases whose work landed first (`reclaimed`), deletes the output bases of gone workspaces but no slot (`trimmed`), then prunes the stale build output of the leased slots by their cargo rules, the largest first (`shrunk.leased`; one in which cargo builds stays, `shrunk.building`), then deletes the build output of the free slots by their clean rules with keep 0, the ones returned longest ago first (`shrunk`), then free slots, the next one it would lease kept (`evicted`); `brd lease disk` says what each slot of the pool of the repository holds (`--all`: every pool of the machine), `--fresh` measures it again, `--cached` reads saved sizes without a walk. The rules are the user's choice: pass `brd lease return --no-clean` only when
   the user asks. `brd lease adopt <dir>...` adds clean linked worktrees of the repository as
   free slots, where they are, or with --move in the pool directory (`moved_from`; the same volume only,
   `other_volume`).
6. The reflog of the branch tells who moved it: `branch-deck: pick`, `undo pick`, `update project`, `undo update`,
   `squash fixups` (`brd fold` or the app's Squash Fixups), `reword <n> commits` (`brd group`, `brd rename`,
   `brd restack`, `brd unstack`, `brd reword`), `undo`,
   `squash <n> commits` (`brd squash` or the app's Squash), `drop <n> commits`, `amend <id>`, `move hunk`; a move whose files could not follow (`pick`,
   `update project`, `unapply`, `reapply` and their undo) also with ` rolled back`. A line without the
   `branch-deck: ` prefix came from outside Branch Deck.
";

/// `brd status --help`: the fields an agent acts on, `landing_needs` first
pub const STATUS_HELP: &str = "\
`brd status` prints the branches and the unassigned commits ahead of the baseline; `brd status --brief` is small
enough to read whole, `brd status --stats` adds the size of each branch. `landing_needs` per branch: what its Safe
Push needs before it starts, the refusals `brd safe-push` would give: on every route a branch the user declared lands
first (`unlanded_need`, `brd need --help`), where Patronus lands also a name only another branch adds or a dangling use, each with
its `fix` and `landing_in` (a running Safe Push lands that branch: a start beside it fails too); while every need is
landing so, `next_step.step` is `after_landing` with `lands_after`: wait for that robot, then start; while only another
start lands them, a branch built on this one or its whole stack, it is `lands_with` with `lands_with`: start that one, once
its own `next_step` allows it. Tell the user
before a Safe Push and run the fix (`brd restack …`, `brd unstack …`, `brd safe-push … --whole-stack` of a cycle) only
after they approve; `[]` is nothing, absent is
unknown (off Patronus, a branch without a declared need). `landed_by`: a merged Safe Push landed the branch, only its `after`
commits are left (`brd safe-push --help`); `parked`: it stays local until the user unparks it; `unapplied`: the
branches `brd unapply` took out; `stacks`: the stack branch of each stack that forks (`brd push --help`);
`prefix_source`: where the branch prefix came from. `next_step.status`: what the app's Status cell says of the branch,
the main fact first (`robot_running` before `blocked`): a Safe Push that runs is said even where the step is `settled`;
`lands_with`: a running Safe Push of a branch built on it or of its whole stack lands it (`brd robot <branch> --whole-stack`).
`failing_checks`, of `brd status --brief` too: while its robot (or the one it `lands_with`) runs, each check whose
attempts so far all failed, with the first failed tests and builds of the last attempt and its `url`. Patronus retries
such a check and says that the robot fails only once no attempt is left: tell the user at once; `brd robot <branch>`
gives the failure.
`next_step.hosts_whole_stack`: the root of a stack that forks, whose whole stack lands it: the app's row shows the step
of the whole stack (its `next_step` in `stacks`, `brd safe-push <root> --whole-stack`); the root's own step lands the
root alone.
";

/// `brd plan --help`: the fields of the landing plan
pub const PLAN_HELP: &str = "\
`brd plan` prints the landing plan of the repository, read only: the same plan the app derives. `units`: what lands
into master in one move, a lone branch or a stack (`branches`, root first; `node` whose next step is the unit's;
`kind`; `checks`: the required checks of Patronus its changes start). `edges`: what a unit needs of another, one per
pair and kind (`build` a name or a use, `declared`, `companion`), `state` (`waits` for the robot `robot`, `needed_failed`,
`open`, `unassigned`, `cycle`), the `names` and `files` as evidence, and `actions` with their `command`. `waves`:
`landing` now, `next`, then `after` the units of `after`. `proposals`: Land Together, the unit `from` stacked on `onto`
so one robot lands both, with its `price` (`robots` 2 → `together` 1, `checks` `same`/`added`/`unknown`,
`failure_holds_both`, `approvals_in`, `owners_added`, off Patronus `github_stack`) and its `command`
(`brd restack <from> <onto>`). Show the user the proposal and its price, and run a `command` only after they approve;
`stale`: the needs were not checked, nothing is offered. Off Patronus only the order the user declared is known.
";

/// `brd suggest --help`: the fields of the plan
pub const SUGGEST_HELP: &str = "\
`brd suggest` prints a plan, clustered and checked by a trial sync (exit 1: `check.ok` is false, edit the
plan). Per cluster: `change` (kept, renamed, merged, split, new) against its `current_branches`; its commits in
`kept`, `moved` ({commit, leaves}: the branch it leaves, null if unassigned) and `new_path` (the same branch,
another stacked path in the subject): with `moved`, what the plan changes; `why`, one line to quote to the user;
`weak`, review these first; `issue_keys` and `areas`; `parent`, `restacked` (it stacks each branch on the branches
it needs) and `stacked_without_need` (a stack parent the branch needs nothing of: the plan
keeps it, ask the user before an unstack). Whole issue branches that belong together go into `issue_groups`: no
subject changes. `brd suggest --fresh` ignores the current prefixes and issue groups. To look closer:
`brd status --brief`, `brd status --stats` (the size of each branch), `brd commits --brief` (per commit its group,
issue key, fixup target and `areas`; `units`, the commits that must stay together; `dependencies` {from, to, via}:
`from` touches lines `to` added, or with `via` `symbols` uses a name `to` adds, which a stack satisfies too), and
`brd commits <id>... --patch` (the blocks of each file, with their ids) or `brd commits --unassigned` for unclear
commits.
";

/// `brd check --help`: the plan and the result of each branch
pub const CHECK_HELP: &str = "\
`brd check --plan plan.json` checks a plan by a trial sync. A plan is {\"branches\": {\"<path>\": [ids]},
\"unassign\": [ids], \"issue_groups\": {\"<name>\": [keys]}, \"ungroup_issues\": [keys], \"unstack\": [branches],
\"descriptions\": {\"<branch>\": {\"title\", \"body\"}}}; a path is a branch, or `parent/leaf` for a stacked one. Fixups follow their targets; a commit goes with, or stacks
on, the commits it depends on. In Windows PowerShell write the plan to a file and pass the file (a PowerShell 5.1
pipe turns non-ASCII into `?`). After any change of `branches`, `unassign`, `issue_groups` or `ungroup_issues`, run
`brd check --plan plan.json`: exit 1 until the `result` of every branch is `ok`.
- `conflict` {commit, subject, files, missing_commits}: move the missing commits into the branch, or stack it on
  the branch that has them. A conflict of git whose every file the words resolve is no conflict: with `git config
  branchdeck.resolveByWords` on (the default) the sync commits the result as IntelliJ resolves it, all or nothing
  per commit, and the branch is `ok`. `brd sync` lists such commits in `resolved` of the branch, `brd status` and
  `brd commits` in `resolved_by_words` of the commit; nothing to do.
- `dangling_reference` (`dangling_references` {kind, identifier, file, line, removed_by, fixed_by, mutual,
  declared_in}): git merges it, the build fails. The branch removes (`removed_declaration`) or changes
  (`changed_declaration`, e.g. made `suspend`) a declaration (`declared_in` {file, line}) its tree still uses, or
  declares one its tree has in another file (`duplicate_declaration`), and `fixed_by` of another branch changes that
  use or deletes that file. Move `fixed_by` into the branch, or stack it on that branch; `mutual`: that change needs
  the branch too, so `fix` moves it into the branch, as `move_commit` (its `branches` into the plan) or `move_hunk`
  (a ready `command`, once the user approved), each proven by a trial build; no `fix`: none builds. When the user
  says the use means another declaration, `brd check --allow-dangling` keeps the `result` and exits 0.
- `blocked` (`blocked_by`: the parent it can't be built on), `problems`, `error`; `build_failed` (below).
`brd check --fix` searches, by trial builds, the regroup that fixes the conflicts and dangling references: each
`fix.components[].plan` is a whole plan for the next step, and its `steps` say what moves where (show them before
applying one). Each conflicting branch is restacked first on the branch (or a chain of the branches) that holds
the commits it needs, in one trial: a commit leaves its group only where no restack fixes it; dangling references are
searched after the conflicts. Each trial is a
line on stderr (`trial 3/12: restack <branch> on <parent> … verified (41 s)`); --max-trials N (12) and
--time-budget SECONDS (180, the whole command) bound it, and `fix.search: budget` is the best plan so far: run it
again, the cache makes it faster. `inverted_stack` {branch, child,
needs, fixes, reason}: the branch needs a commit of a branch stacked on it (`needs`: the commit, the one it needs, the
file); each fix (`move_to_child`, `swap`, `move_to_parent`) is `branches`/`unstack` for the plan, or `move_hunk` the
`command` of `brd move-hunk` to run, checked by a trial build; `reason` when none builds. `warnings`: a
`possible_dangling_reference` (or `possible_changed_declaration`, `possible_duplicate_declaration`) that no commit
proves: tell the user. `missing_declarations` {branch, identifier, file, used_by, declared_by, change_file,
declared_in}, the
branch's `result` `missing_declaration` (none when `git config branchdeck.symbols` is `report` or `off`): a use
whose declaration is outside the branch's tree, git merges it and the build fails: stack the branch on
`declared_in`, or move one of the two; when the user says it is a false alarm, `brd check --allow-missing` keeps the
`result` and exits 0. `brd check --build '<command>'`
(--build-paths <path>...) also builds a temporary copy of each tree (`build_failed`): slow on a large repository,
but a build that passed on the same tree is not run again (`cached`; --rebuild runs it after a change outside the
tree).
";

/// `brd group --help`: applying a plan
pub const GROUP_HELP: &str = "\
`brd group` applies a plan. Add `descriptions` (pull request title and body) for the branches that have none (`description` in
`brd status`); replace one only when the user asks. Then `brd group --expect-head <head of brd suggest> --sync --plan
plan.json`: one message-only rewrite, the issue groups and the descriptions under one lock, then a sync. It
prints the new `groups`, `replaced_descriptions` and `sync` (per branch `state`; a `conflict` names the commit, the
files and the commits it needs). Exit 1, a branch not built: `brd check --fix`, or regroup so that a change and what
it needs are in one branch or its parent, then `brd sync`. `head_moved`, `groups_moved`, `stacks_moved` or `locked`
(exit 3): read again and retry; a peer that only added commits on top: `brd group --expect-head <head>
--allow-append` takes them along (`appended`). `brd group --dry-run` prints the changed subjects. `brd rename <old>
<new>`, `brd restack <branch> <parent>`, `brd unstack <branch>` and `brd take-out <branch>` take the same options: `brd unstack`
makes a branch a root with the branches stacked on it, `brd take-out` a root alone, those branches onto its parent.
`brd describe <branch> --title ... --body ...` sets the text of one branch. The undo token of a regroup moves HEAD, the issue groups and
the stack parents back (`<head>..<head>`, `groups:<id>..<id>`, `stacks:<id>..<id>`, joined by `+`); the
descriptions stay, and the virtual branches change with the next sync.
";

/// `brd push --help`: what it pushes, its refusals and the stack branches
/// The outputs and refusals of `brd pick` beyond `brd help worktrees` (openspec/specs/cli/pick/spec.md, "Remote commits")
pub const PICK_HELP: &str = "\
Outputs and refusals: `brd help worktrees` for the pick of a worktree or of revisions, and for `brd pick --remote <branch>`:
- --remote <branch>: someone else pushed to the remote branch of a virtual branch (`remote.others_behind` of its
  status). brd syncs, fetches that branch and picks the commits a push would drop onto the checked out branch, with
  the `(branch)` prefix on those that group elsewhere: they land in the branch, and its push then drops nothing.
  `picked[]` as for any pick. Show the user what the remote has first.
- --expect-remote <id>: only from the remote head the user saw; another one is `lease_rejected` (exit 4), nothing
  picked: show what the remote has now and ask again. --dry-run fetches the branch and writes nothing else.
- `nothing_to_pick` (exit 4): the remote branch has no commit the branch lacks.
- `message_format` (exit 4): the commit rules of `[commit] check` reject a picked message; `brd help worktrees`.
- `baseline_parent` (exit 4): a picked prefix names the baseline or the checked out branch as its parent
  (`(master/leaf)`); nothing landed. Run the `brd reword` of `next_steps`, which keeps `(leaf)`, then pick again.
- `state: conflict` (exit 1): nothing changed; resolve it in a lease cut from HEAD (cherry-pick the commits there),
  then `brd lease pick`, or ask the user whether a force push may drop them. `brd undo <undo_token>` takes a pick back.
";

pub const PUSH_HELP: &str = "\
`brd push` pushes virtual branches, each to its own remote branch (the app's Push Branch), never into master: `brd land`
lands a branch there. Show the result to the user; once approved, `brd push <branch>...` (or --all --yes; --with-children adds the
branches stacked on them) syncs, takes the parents along that have commits for the remote (--alone does not: the
branch carries their commits), and pushes parents first in one atomic push with a lease per ref; name every branch
of `branches` to the user (one the remote has as it is is `up_to_date`, nothing of it pushed; with `older_base: true`
its remote branch has the same commits on an older baseline, after Update Project rebuilt the branch: the builds of
its pull request test that one, so once approved `brd push <branch> --rebased` moves it onto the current baseline,
leased, nothing dropped, the branches it is built on first). Every pull request goes into the baseline: each branch has a ready `gh pr create`; pipe
its `body` into it. An open pull request into a virtual branch (a parent's) is retargeted to the baseline: name
`retargeted` with `approved_by` (GitHub may dismiss those approvals); `retarget_warnings` says what GitHub refused;
`merged_elsewhere` names a branch whose pull request GitHub merged into another branch (a parent's): tell the user
nothing of it landed, its `pull_request` draft opens a new one into the baseline.
--dry-run syncs, then asks the remote. Refusals, nothing pushed:
- `push_refused` (exit 4): a branch didn't sync, or is behind its remote branch (`remote.behind`, only what the
  baseline lacks too). Older versions push without --force: of commits amended or restacked here
  (`remote.amended`, `remote.restacked`), of commits the baseline has (`remote.landed`: after its whole stack
  landed, a member's remote branch has its commits as they were; `replaced_landed` names them, nothing is lost),
  and the remote copies of commits reworded here (`remote.reworded`); a stacked branch whose remote branch lacks
  new commits of the branches it is built on (`remote.ancestors_ahead`) is pushed too: its Safe Push lands them.
- `push_too_large` (exit 4): the commits add more files than `branchdeck.pushSizeLimit` (50 MiB unless set), mostly
  build output committed by mistake; `paths` names the directory and the largest files. Show the user; never raise
  the limit yourself.
- `pushed_over: true` on a pushed branch: its remote had moved without commits it lacks; brd pushed again over it.
- `lease_rejected` (exit 4): the remote changed; brd fetched it. For a branch behind or rejected,
  `error.branches[].remote.dropped_commits` lists what a push drops: show it; once approved, --force
  --expect-remote <remote.head> for that one branch. Commits of someone else (`remote.others_behind`): offer
  `brd pick --remote <branch>` first, which takes them into the branch, then `brd push` again.
- `robot_running` (exit 4): a Safe Push runs on the branch (the push would fail it at the end), or on a branch
  built on it whose commit has commits of it (the message names them; a parent restacked below it after its start
  is pushed). Wait until it merges, or, once approved, --restart-running cancels the branch's own robot, pushes the
  branch alone and restarts it on the pushed commit (`restarted`).
- `plan_changed` (exit 3): another session moved a branch after the sync; nothing was pushed: push again.
- `generated_merged_by_words` (exit 4): the copy of a branch it pushes holds a generated file (a lock file, one its
  git attributes or its header mark generated) that the words merged in a conflict of the sync, not its generator,
  so the build may fail or the file be stale: `regenerate` of `brd sync` names each with the copy that merged it and
  the commit the copy lacks (`lacks`). Tell the user; `brd push --allow-generated-merged-by-words` pushes anyway,
  also with --force, only when they say so. The restack the message names (`regenerate_fix`) gives the copy that commit
  once they approved; the mark clears when it lands or a later commit writes the file.
- `parked` (exit 4): a named branch is parked, or built on a parked one; with --all or --with-children a parked
  branch is only left out, named in `skipped` with `code: parked`. Tell the user, never unpark it.
- `landed` (exit 4): merged Safe Pushes landed all of every branch asked for (`landed_by` in `brd status`):
  nothing of them is left to push until they are archived. With others to push, `brd push` only leaves a landed
  one out (with `--with-children` its children too), named in `skipped` with who landed it; tell the user. A
  branch it is built on that landed is not pushed along.
`brd sync` prints the push each branch needs as `push`, ready to run once approved (with the --prefix
it was given, as every command brd prints). `stacks` in `brd sync` and
`brd status` is the stack branch of each stack that forks, `{prefix}/stack/<root>`: all its commits
in one branch, for a Safe Push of the whole stack (`state`: `built`, `blocked` by `member`, `conflict`, `stale`);
push none that isn't `built`. `brd push <root> --with-children` pushes it in the same atomic push once it is on the
remote or its pull request is open, when this sync built it (`stack_warnings` names one left out).
";

/// `brd safe-push --help`: the fields of --dry-run, its refusals and the branches it landed
pub const SAFE_PUSH_HELP: &str = "\
`brd safe-push` starts a Patronus Safe Push (the repository on Space or its GitHub mirror, the Safe Push CLI logged in once, else `not_logged_in`). First, always,
`brd safe-push <branch> --dry-run`: it syncs and starts nothing, and prints
- `profile` (default: the one of the last robot of the branch) and the `profiles` to choose from (--profile
  <id|name|none>);
- `review`: `readiness` (`not_required`, `approved`, `missing`, `unknown`), `groups` with their `reviewers` and
  `paths`, `waiting_for` (asked, not approved yet), `not_counted` (a bot's approval counts for nothing),
  `merge_request`; Patronus judges the approvals of the GitHub pull request;
- `push_needed` and the `refusals` a start would meet; `remotes`, what the push replaces and drops of each remote
  branch (a drop refuses with `push_refused`; --force pushes the dropped commits away with the start, only once the
  user approved); a reworded branch needs a push, the robot lands the remote's messages;
- `target_check`: brd fetches the target and replays what lands onto its tip, as Patronus rebases it before its
  checks: `result` `clean`, `conflict` or `not_run`; `fetched: false` means the check used the last fetched tip;
- `lands`, what the one robot lands into the target, root first: a stacked branch lands the branches it is built
  on with it, and the branches built on it stay. `alone` (a stacked branch): `builds` (it could land alone once
  unstacked, unless `uses` names a name of its stack) or `needs` (the commits of its parents it needs, `movable`
  into it). Landing what it is built on is right: name `lands` to the user, and offer the branch alone only as a
  second way.
Once approved, `brd safe-push <branch>` pushes first when `push_needed` (the parents with commits for the remote,
by content; a branch on an older baseline is pushed first too, so the robot tests the current one), then starts the robot: `robot.url` is its page; a branch with an open pull request into the target
starts from a `/patronus` comment there, where its approvals count (`started_via`), with the default checks: a
--profile goes through the API beside it, where Patronus counts none of its approvals (`besidePullRequest` in
`plan.confirmations`), and the merge closes it; one into a virtual branch is retargeted first (`retargeted`). --patronus-dry-run starts a Dry Run instead: the checks without the push into the
target and without the review, but it pushes and starts a robot like a Safe Push. The whole stack, its side
branches included, lands in one robot with --whole-stack (from any branch of it; --dry-run first): the robot starts
from the stack branch of its top-level root (`whole_stack.source`; a straight chain starts from its last branch),
`lands` names every branch, and its pull request is the stack's own, where the approvals of the whole stack count.
--request-review (show of ship/show/ask) lands the branch now and asks for its review after landing: before the
start it pushes `{prefix}/review/<branch>/head` and its fork point `/base` and opens a draft pull request between them,
titled `[post-merge review] <its title>` (`shown`: `reviewers`, `head`, `base`, `number`); the reviewers: --reviewer, else one available member of each owner
group of the changed paths (`shown.groups`). A branch with an open pull request starts from its comment, its review
after landing following the one in the pull request. Its refusals: `approvals_required` (Patronus requires the code
owners' approval first: ask with --create-pull-request), `pull_request_open` (its review after landing is open
already), `show_lands_stack` (it would land the branches it is built on too), `show_needs_patronus`, `no_reviewer`
(ask the user whom, then --reviewer). `brd request-review <branch> --after-landing` before the branch landed marks it
ahead of time (`shown.marked`): the draft opens now, and once anything lands the branch (its Safe Push, one that lands
it with more, a safe-merge from its pull request) it opens on what landed. Once the robot merged, `brd request-review
<branch> --after-landing` (or the app) marks it ready and asks the reviewers; `brd close-review <branch>` closes it
once all of them approved. A fix of a change
they requested is a commit `(<branch>) …` (or of the same issue key) landed by its own Safe Push of the branch
(`brd robot` names the review it `extends`); once merged, `brd request-review <branch>` (or the app) adds it to the
same review and asks its reviewers again.
Refusals of `brd safe-push`, nothing pushed or started:
- `approvals_missing` (exit 4): `error.review` names who has to approve which files: show it. --create-pull-request
  pushes and opens the pull request where they approve, assigned to the user (--no-assign leaves it unassigned;
  --reviewer <login>, repeatable, asks a `github_login` of `review.groups[].reviewers` that the user chose;
  `pull_request.warnings` says whom GitHub refused). Once they approved (`review.approved_on_github`), run it
  again. --when-approved opens (or takes) the pull request and marks it, starting no robot (`armed`): the Branch
  Deck app with the repository open starts the Safe Push once a new approval of its head arrives; tell the user.
  --without-approvals starts anyway, only when the user says so: Patronus fails it. A merge profile known
  to skip the review starts without them (`review.skipped_by`: `profile`).
- `robot_running` (exit 4): a robot runs on the last commit, lands the branch with a branch of its stack or with the
  whole stack, or lands a branch it is built on; --cancel-running cancels a Safe Push of an older commit, or of the
  last commit when --profile names another profile than the one it runs with (a restart with that profile). Of a robot
  of the whole stack, of a branch built on it or of a branch it is built on, --keep-running starts beside it and
  keeps it running: the robot that merges second rebases onto the first or fails. A Dry Run replaces no Safe Push:
  its push into a branch whose Safe Push runs is refused.
- `review_unknown` (exit 4, also in `refusals`): Patronus couldn't answer the code-owner review (its pre-check
  failed): ask the user; --allow-unknown-review starts anyway, and the robot checks the approvals when it starts.
- `dangling_reference` (exit 4, also in `refusals`): what the check of step 2 reports for the branch or a branch it
  lands: fix it there, or, when the user says it is a false alarm, --allow-dangling.
- `lost_binding` (exit 4, also in `refusals`): a commit of what lands removes the import or the private declaration
  of a name that its file still uses in the tree that lands, and its original on HEAD doesn't: --allow-dangling only
  when the user says it is a false alarm; else keep the binding in that commit with a `fixup!` of it.
- `missing_declaration` (exit 4, also in `refusals`): a commit of what lands uses a name that a commit of a branch
  outside it adds (`missing_declarations` of `brd check`); the message names the restack that lands that branch too
  (`brd restack <root> <branch>`, after the user approves) or the commit to move. When the user says it is a false
  alarm, `brd safe-push --allow-missing`.
- `generated_merged_by_words` (exit 4, also in `refusals`): the copy that lands (of the whole stack: its stack branch)
  holds a generated file the words merged in a conflict of the sync, not its generator, as for `brd push`: a Dry Run
  asks too. `brd safe-push --allow-generated-merged-by-words` only when the user says so.
- `unlanded_need` (exit 4, also in `refusals`): the user declared that another branch lands before this one
  (`brd need`), and it is not in master yet; `needs_branch` of `landing_needs` names it and `state` says how it
  stands (`active`, `unapplied`, `missing`, `companion_unreadable`). Land that branch first, or ask the user:
  `brd safe-push --allow-unlanded` starts anyway, only when they say the order no longer holds, and
  `brd need <branch> --remove <needed>` takes the order back. A branch that only inherits the need
  (`inherited_from`) lands alone after `brd unstack <branch>`.
- `push_dismisses_approvals` (exit 4, also in `refusals`): the push of new commits into the approved pull request the
  robot starts from dismisses the approvals Patronus counts (`rules`): push first (`brd push <branch>`), then ask for
  the review again (`brd request-review <branch>`). A push that dismisses approvals Patronus doesn't count starts;
  tell the user `rules.message`.
- `rules_unknown` (exit 4, also in `refusals`): GitHub didn't answer the rules of the target, so the push may dismiss
  the approvals: ask the user; `brd safe-push --allow-unknown-rules` starts anyway, beside --allow-missing.
- `pull_request_other_base` (exit 4, also in `refusals`): the open pull request of the branch goes into another base
  (a release branch), so its approvals count for no Safe Push into the target: ask the user; the retarget `gh pr edit`
  of the message once approved, or --without-approvals (a start through the API) only when the user says so. A pull
  request into a virtual branch is retargeted to the target as a step of the start (`retargeted`).
- `target_conflict` (exit 4, `error.commits`, `error.paths`, also in `refusals`): Patronus can't rebase what lands
  onto the newest target; the message names the commits of the target that change the files. `brd update` resolves
  it locally (after the user approves), then run the Safe Push again.
- `stack_conflict` (exit 4, `error.commits`, `error.paths`): the stack branch conflicts though each branch builds;
  `stack_not_built` (exit 4): a branch of it is blocked or failed, or the stack branch is stale. Land the stack in
  pieces.
- `landed` (exit 4): a merged Safe Push landed all of the branch, or every branch of the whole stack: nothing is
  left to land. `lands` leaves out what merged Safe Pushes landed already.
- `busy` (exit 3, `error.holder`): another process runs what the start needs; retry once it is done. A start whose
  answer was lost (`holder.unknown`: its request went out, no answer came) holds until Patronus lists its robot; see
  `brd robot <branch>`, and only when the user says so `brd operation forget <holder.op>` (Patronus may still run it).
  A start of `brd` whose answer was lost says so in `start_unknown` and is never sent again by itself.
After a merge, until `brd update` archives them, `brd status` names the branches a merged Safe Push landed
(`landed_by`: the `branch` whose Safe Push it was, or the root with `whole_stack`, the `robot`, the `commits` it
landed, and `after`: commits added since, decided by content, the only work left, which a push and a Safe Push
send). brd closes no pull request after the merge: the app closes those of the parents that landed when it sees the
merge; when the app isn't running, tell the user that they stay open.
";

/// `brd land --help`: the routes, the fields of --dry-run and the refusals of a push into the target
pub const LAND_HELP: &str = "\
`brd land <branch>` lands the branch into master by the route of the repository (`branchdeck.landing`, `route`): a
Safe Push of Patronus (`patronus`: what `brd safe-push` does, its output in `safe_push`), or a push of the copy into
the target (`push`: the commit the sync built of the branch on the baseline, `commit`, pushed into `target` as a
fast-forward; it lands without the robot and without the CI of a pull request), or a merge of its pull request on
GitHub (`pull-request`: `pull_request` merges by rebase, else a merge commit, else squash; while its required checks
run, or after the push of a branch its pull request shows an older commit of, `auto_merge: true`: GitHub merges it once
they pass, nothing landed yet). First, always, `brd land <branch> --dry-run`: it
syncs and pushes nothing, and prints `lands` (a stacked branch lands the branches it is built on with it;
--whole-stack the whole stack, from its stack branch once the sync built it), `confirmations` and the `refusals` a
push would meet. A push into master is as final as a merge: show `lands` and every confirmation to the user, and push
only after they approved, as any push. A push that landed prints `landed: true` and `next: brd update`, which brings
the branch onto the target and drops the commits that landed; brd land never updates itself.
Refusals, nothing pushed:
- `checks_not_passed` (exit 4, also in `refusals`): CI did not pass on the commit it lands (no open pull request, one
  that shows another commit, failing or running checks, GitHub listing none), or changes are requested on its pull
  request: ask the user; --allow-checks-not-passed pushes once they agree.
- `no_write_access` (exit 4): the token may not push into the repository (GitHub's `viewerPermission`): someone with
  write access lands it.
- `baseline_requires_pull_request` (exit 4): the rules of the target take a change only through a pull request; a
  maintainer or an admin, whom a ruleset may let bypass it, is asked instead: --bypass-rules once the user agrees.
- `baseline_refused` (exit 4): the target refuses the push: a rule no push of the copy passes (the merge queue,
  restricted updates, signed commits), or the server refused it (a hook, a protected branch; the message says what it
  said). Tell the user.
- `baseline_moved` (exit 3): the target moved since the copy was built on it (no fast-forward); brd fetched it. `brd
  update` brings the branch onto it (after the user approves), then `brd land` again builds the copy anew.
- `push_refused` (exit 4): the baseline is a local branch, the branch is not synced, or the required status checks of
  the target (--bypass-rules once the user agrees); `landed` (exit 4): the baseline has all of it already: `brd update`.
- `dangling_reference`, `lost_binding`, `missing_declaration`: as for `brd safe-push`; `brd land --allow-dangling` or
  `brd land --allow-missing` only when the user says it is a false alarm. `unlanded_need`: as for `brd safe-push`; `brd land
  --allow-unlanded` only when the user says the declared order no longer holds. `generated_merged_by_words`: as for
  `brd safe-push`; `brd land --allow-generated-merged-by-words` only when the user says so. `parked`,
  `robot_running`, `stack_not_built`: as for `brd safe-push`; a running Safe Push of another subject that lands the
  same commits: `brd land --keep-running` starts beside it, only once the user approved.
- `busy` (exit 3): another process lands into the same target; retry once it is done.
- `no_pull_request` (exit 4): a merge needs an open pull request into the target: `brd safe-push <branch>
  --create-pull-request` opens one. `merge_blocked` (exit 4): approvals, required checks, changes requested or a
  draft hold the merge back: tell the user, it lands once they come. `not_mergeable` (exit 4): a conflict, a head
  behind its base (`brd update`, then `brd push`), or GitHub refused the merge (its words). `landing_route_unsupported`
  (exit 4): the pull requests are off GitHub or on a mirror `origin` doesn't push to.
";

/// `brd need --help`: the declared order of landing, its output and its refusals
pub const NEED_HELP: &str = "\
`brd need <branch> <needed>...` declares that each `needed` branch lands in master before `branch`: no Safe Push,
Dry Run or land of it starts until they are there (`unlanded_need`). A `needed` is a branch of this repository, or
`<companion>:<branch>` of a companion repository (`brd companion`), whose branch this repository only reads. It
prints `needs` (what lands before the branch afterwards), `previous_needs` and `changed`; declaring a need twice
changes nothing (`changed: false`). `brd need <branch> --remove <needed>...` takes needs back.
No rewrite and no push: the store `refs/branch-deck/needs`, shared by every worktree of the repository, with
compare-and-swap. A sync drops a need once integration detection proves the branch it names landed, so a met order
clears itself; the user never removes it for that.
A branch built on one that needs lands with it in one robot, so it inherits the need; `brd unstack <branch>` lands it
alone (ask the user first).
Refusals, nothing written:
- `unknown_branch` (exit 2): no branch of that name groups a commit ahead of the baseline; `brd status --brief`
  names the branches. A `needed` branch that is nowhere is allowed: the order is often declared before the branch
  that carries it is synced, and its state in `landing_needs` is `missing` then.
- `invalid_arguments` (exit 2): a branch cannot need itself, a name is no branch or `<companion>:<branch>` name, or
  `brd need --remove` names a need the branch never declared.
- `needs_moved` (exit 3): another process wrote the store meanwhile; run it again.
- `locked` (exit 3): another operation holds the repository lock; retry once it is done.
";

/// `brd companion --help`: the companion repositories of a primary
pub const COMPANION_HELP: &str = "\
`brd companion add <path> [--name <name>]` makes the repository at <path> a companion of this one, its primary,
named by its directory unless `brd companion add --name` names it: a need of a branch here can then name its
branches as `<name>:<branch>`, and the start waits until that branch is in master of the companion. It writes
`branchdeck.companion.<name>.path` into .git/config here and `branchdeck.primary` into .git/config of the
companion, both the main worktrees, as Settings → Landing does. In a companion, `<name>:<branch>` names the primary
by the name of its directory and the other companions of the primary by their names. `brd companion remove <name>`
takes it back, `brd companion list` prints them; `brd status --companions` adds the status of each (`companions`:
`name`, `path`, its `status`, or the `error` why it cannot be read). It prints `companions` (`name`, `path`, `problem` when it cannot be
read, `link_problem` when its link is half: it names another primary, or none), `primary` (of a companion),
`primary_problem` (the primary is gone, cannot be read, or does not list it) and `changed`. In a companion,
`brd companion unlink` takes back its side of such a half link (its `branchdeck.primary`); refused while the primary
lists it (`brd companion remove` there). A half link (a write cut short, a `git
config` by hand) is repaired by the next write of the pair: `brd companion add` links both sides again (and takes over
a companion whose primary does not list it; one whose primary is gone or cannot be read, a disk not mounted now, is
refused: unlink it in the companion first, or wait for it to come back), `remove` unlists it here and unsets the companion's side only
while it names this repository. Each write reads and writes both configs under the companion locks of both
repositories (`branch-deck/companions.lock` of each git directory), so two writes of one repository from two
processes run one after the other.
How a branch of a companion stands is read of what the last sync of the companion left: run `brd sync` there once its
branch landed. A companion that cannot be read refuses the start of a branch that needs it (`companion_unreadable`
in `landing_needs`), and `brd status` still answers.
Refusals, nothing written: `invalid_arguments` (exit 2): <path> is no directory or no git repository, the name is no
name (letters, digits, -, _ and .), a companion has one primary, a companion has no companions, a repository is no
companion of itself, a name of another companion here (remove it first), a companion listed here under another
name, a companion whose primary cannot be read, `remove` names no companion, or `unlink` in a repository that names
no primary or whose primary lists it. `locked` (exit 3): another process held a companion lock past the wait (10 s);
retry once it is done.
";

/// `brd request-review --help`: whom it asks and its refusals
pub const REQUEST_REVIEW_HELP: &str = "\
A pull request that asks no code owner of a missing group: `brd request-review <branch> --dry-run` names whom
it would ask (`reviewers`: one suggested code owner of each such group) and what it would push first (`pushed`);
once approved, `brd request-review <branch>` asks them on GitHub (--reviewer <login>, repeatable, asks these
instead): `requested`, `refused` with GitHub's reason, `waiting_for`. `needs_push` (exit 4): the branch has commits
its remote lacks, which the reviewers would not see; once the user approves the push, --push pushes them first
(`pushed`). `no_pull_request`: none is open, or a draft; `no_reviewer`: Patronus names no GitHub login, ask the
user whom; `review_refused`: GitHub asked nobody.
--after-landing: the review after landing (show) of a branch a Safe Push landed: its draft shown review (of
`brd safe-push --request-review`) gets its head on what the robot landed, is marked ready and asks the reviewers its
body records (`shown`: `state`, `head`, `base`, `landed`); one open already asks again those who have not approved;
a branch that landed without one gets it now (`shown.created`). `no_shown_review` (exit 4): no merged Safe Push
landed it yet. A branch with a shown review needs no flag: `brd request-review <branch>` opens it, or, once a fix of
the branch landed by its own Safe Push, replays the fix onto the head of the review, asks its reviewers again and
records the fix in its body (`shown.extended`: `fixes`, `head`; `took_files`: a fix whose commit conflicts on its
commits takes the files as master has them after the fix, which a comment names; `not_applied`: a fix master has under
no identity of its commit, which a comment names instead, the next fixes applied all the same); a repeat adds nothing. --reviewer adds reviewers to it;
of a draft nothing landed yet, it only records them in its body (`reviewers`: whom its open asks; `requested` empty).
";

/// `brd close-review --help`: the close of a shown review
pub const CLOSE_REVIEW_HELP: &str = "\
It closes the shown review of a branch (a review after landing, which a Safe Push opened) with a comment that
names who approved it, and deletes its branches `{prefix}/review/<branch>/head` and `/base`. The app
closes one by itself once every reviewer it asked approved. `brd close-review <branch>` prints `number`, `url`,
`state`, `approved_by`, `comment`, `closed`, `deleted` (the branches it deleted); --dry-run closes nothing and names in
`deleted` what it would delete. Refusals, nothing closed:
`review_not_approved` (exit 4): a reviewer it asked has not approved (the message names who); --allow-unapproved
closes it anyway, only when the user says so. Of a review closed on GitHub it deletes the branches the remote still
has at the tips of its pull request (`state: closed`, `deleted`). `no_shown_review` (exit 4): the branch has no open
shown review, nor a closed one whose branches are left.
";

/// `brd robot --help`: the robot of a branch and why it failed
pub const ROBOT_HELP: &str = "\
`brd robot <branch>` prints the robot of the branch (`robot.state`; `running`: ask again later; --robot <id>
for another one; a newer robot of the whole stack names `stack_root`), and --whole-stack the robot of the whole
stack. After a failed Safe Push, --full says why (`failure`: `kind`, the failed `checks` with their build ids,
`problems`, the failed `builds` with their failed tests and log tails) and which commits it tested (`commits`, by
the ids of the checked-out branch: `tested`, `rebased`, `changed`, `added`, `removed`, `landed`).
`kind: infrastructure`: nothing to fix, the user restarts it; else fix and check locally, the user pushes and
restarts it. A merged one lists `closes`: the pull requests of the branches it landed, which the app closes; never
close them yourself. `extends`: the number of the open shown review of the branch whose fix it lands; once it merged,
`brd request-review <branch>` adds the fix to that review.
";

/// `brd robot-stats --help`: the statistics
pub const ROBOT_STATS_HELP: &str = "\
`brd robot-stats` prints how the user's Safe Pushes went over the last 30 days (`--period 14d`, `10w`,
`6m`) against everyone else's (`mine`, `everyone`: robots per merge, the time to merge), the time lost (`time`),
why robots of the last 14 days failed and which checks passed only on a retry (`failures`), and the fastest hours
(`start_hours`); --refresh asks Patronus again for the weeks it may still change.
";

/// `brd fold --help`: folding the fixups
pub const FOLD_HELP: &str = "\
`brd fold` (--branch, --expect-head, --dry-run) folds fixup!, squash! and amend! commits into their targets, whether
the marker starts the subject or follows its `(prefix)` (`(b) fixup! X` names `(b) X`), and keeps HEAD's tree. Fixups
that cancel their target take it out of the history with them (`dropped: true`,
no `new_id`; --dry-run says it too). A fold whose fixup conflicts with a commit in between or after it
(`squash_conflict`, `commits`, `paths`) or that would leave a later commit empty (`squash_empty`) folds nothing: tell
the user. In a lease it folds the fixups among the commits that its home branch lacks and no remote has published (its
upstream, `master` or `main` of a remote), on its detached HEAD too; a fixup of a commit already landed there or
published is an orphan.
";

/// `brd fixup --help`: the fixup commit of what the index stages
pub const FIXUP_HELP: &str = "\
`brd fixup <commit>` (--fold, --expect-head, --dry-run) commits what the index stages, on HEAD, as the fixup of an older
commit ahead of the baseline: `(prefix) fixup! <subject>`, the `(prefix)` of the target, so `brd fold` folds it there
and the grouping keeps it in that branch (by its id when an older commit has the same subject; a fixup named is its
final target). `<commit>` is an id or a revision (`HEAD~1`). The index and the working tree stay:
stage only the change of that commit (`git add <path>`), the rest stays unstaged. No hook runs.
- `brd fixup --fold` folds it into its target at once, as `brd fold` folds this one fixup: `fold` is that output, its `undo_token`
  takes the fold back to the fixup commit. A fold that conflicts (`squash_conflict`, `squash_empty`) leaves the fixup
  commit and says so in `after_error` with its exit code: tell the user.
- Prints `commit`, `subject`, `target`, `previous_head` and `new_head`; --dry-run writes nothing but git objects.
- `invalid_arguments` (exit 2): nothing staged, a revision that names no commit, a fixup without a target named;
  `not_ahead_of_baseline`: the target landed. In a lease: a commit its home branch lacks and no remote has published,
  on its detached HEAD too.
";

/// `brd drop --help`: the commits out of HEAD for good
pub const DROP_HELP: &str = "\
`brd drop <commit>...` takes commits ahead of the baseline out of the checked out branch with their files, as the app's
Drop Commit does; the commits after them are replayed. For a commit of yours that must not land, never a revert, which
lands both into master; with a revert of it, drop both. A commit of another session or of the user, or one on a branch
that is pushed or under a robot (`brd status`): ask the user first.
- Run `brd drop --dry-run` first: it builds the drop and drops it. `dropped` (each `commit`, `subject`, `branch`),
  `files_changed` (false when the commits cancel each other, a commit and its revert), `rebuilt_branches` (the next
  sync builds them anew: a pushed one needs a push again, its open pull request keeps the commits until then) and
  `emptied_branches` (left without a commit, archived by the next sync). Drop with --expect-head <previous_head>.
- Prints `previous_head`, `new_head` and an `undo_token`: `brd undo <undo_token>` brings the commits and their files
  back.
- `drop_conflict` (exit 4): a later commit depends on a dropped one, or holds only its changes (name it too), or the
  root would go. `uncommitted_overlap` (exit 4): local changes on files the drop writes (`paths`): ask the user.
  `not_ahead_of_baseline`: the commit landed; a revert of it is the user's to decide. `drop_in_home` (exit 4, in a
  lease): the pick landed the commit on the shared branch; run its `next_steps`: the drop there, then `brd lease pick`.
  All change nothing.
- In a lease it drops the commits that its home branch lacks and no remote has published, on its detached HEAD too,
  the files following.
";

/// `brd squash --help`: the squash the user asked for
pub const SQUASH_HELP: &str = "\
`brd squash <into> <commit>...` squashes commits into `<into>`, the oldest of them, as the app's Squash does: the
others leave the history, the commits in between stay, HEAD's tree stays, so the files and the index are not touched.
Only for commits the user asked to squash. All of them are ahead of the baseline (`not_ahead_of_baseline`) and in the
branch of `<into>`, else `invalid_arguments` (move them first with `brd group`).
- `brd squash` keeps the message of `<into>`; --subject '<subject>' (the `(prefix)` included) replaces its subject and
  keeps its body; --message '<message>' or --message-file <file> (`-` for stdin) is the whole message. A message that
  moves the commit to another branch is refused (`invalid_arguments`).
- Run `brd squash --dry-run` first: it builds the squash and drops it. Show the user `squashed`, `subject` and
  `rebuilt_branches`, the branches the next sync builds anew (a pushed one needs a push again), and squash once they
  approve, with --expect-head <previous_head>; --sync syncs after it.
- Prints `new_id`, `previous_head`, `new_head` and an `undo_token`: `brd undo <undo_token>` takes it back.
- `squash_conflict` (exit 4): a squashed commit and a commit in between or after it change the same lines (`commits`,
  `paths`); `squash_empty` (exit 4): the commits cancel each other (a squash gives one commit: `brd drop` them), or a
  later commit would become empty. Both change nothing: tell the user, never squash another way.
- In a lease it squashes the commits that its home branch lacks and no remote has published, on its detached HEAD too;
  `brd squash --sync` there is `detached_head` (a sync needs a branch), refused before the squash.
";

/// `brd reword --help`: the change of a message
pub const REWORD_HELP: &str = "\
A message to change (a subject too long, a typo): `brd reword <commit> --subject '<subject>'` (the body stays; the
commit an id or a revision such as `HEAD~1`, resolved once),
--message '<message>' or --message-file <file> (`-` for stdin), or several commits in one rewrite with --plan <file>
(`-` for stdin) of {\"rewrites\": [{\"commit\": \"<id>\", \"subject\": \"...\"}]} (or `message` for the whole
message); --expect-head, --allow-append, --dry-run, --sync, --map as for `brd group`. The subject is the whole line:
keep its `(prefix)`, unless the commit should move to another branch (`changes[].moved` says it, check with
--dry-run first). Every tree, the index and the files stay; the commits after it get new ids. Never an empty
`amend!` commit, an amend with `git commit`, `commit-tree` or `update-ref` for it. `invalid_plan` (exit 2) when a
fixup would fold elsewhere: fold it first, or reword it in the same plan.
";

/// `brd move-hunk --help`: the move of a change and its refusals
pub const MOVE_HUNK_HELP: &str = "\
A change in the wrong commit: `brd move-hunk <from> <to> <path>` (--block <id>, repeatable; --expect-head, --dry-run;
--sync rebuilds the virtual branches at once, else the next sync does) moves the changes of the file `path`, or
only its blocks by the ids that `brd commits <from> --patch` prints, into the commit `to`, older or newer; HEAD's
tree, the index and the working tree stay, and the commits between keep their diff. `hunk_conflict` (exit 4): a
commit between changes the same lines, or lacks the file, also when the words would resolve it: brd can't move it; `block_not_found` (exit 2): the file
changed since the id was read, `error.blocks` are its ids now.
";

/// `brd unattended --help`: Unattended Mode (openspec/specs/repository/unattended-mode/spec.md) and its outputs
pub const UNATTENDED_HELP: &str = "\
Unattended Mode is the user's: they turn it on (`brd unattended on`, the app's command palette or Settings) before they
leave agents alone, and off when they are back (`brd unattended off`, the mark in the app's title bar). An agent never switches it.
- `on` adds a `PermissionRequest` hook to ~/.claude/settings.json (refused, the mode off, when the file cannot take it:
  `install_refused`), then turns the mode on; `off` turns it off, then removes the hook, so the file is what it was
  (`warning` when the removal failed: off all the same). While it is on, the hook denies every permission request of
  an agent with a message that nobody can approve it: do it without new access, or skip the step, name it in the
  report and go on. Off, Claude Code asks as it would without the hook.
- Each denial goes into the journal beside the settings of the app (`journal`); `brd unattended status` prints `on`,
  `hook`, `denied` and `denials` (`time`, `session_id`, `agent_id`, `cwd`, `tool_name`, `summary`: the command, the
  path or the URL it asked for, never the content of a file), oldest first, the requests since the mode was last turned
  on. `brd unattended on` from off starts the list anew; `brd unattended off` keeps it until the next on. `changed`
  says whether the command switched the mode.
- `hook` is `present` or `absent`: whether ~/.claude/settings.json holds the hook now; while the mode is on and it is
  `absent`, nothing is denied: turn the mode on again.
";

/// The description of the skill: when an agent loads it, first of all before the first edit or commit
const SKILL_DESCRIPTION: &str = "Use before the first edit or commit in a Git repository: `brd workspace` of Branch Deck says whether to \
work in a leased worktree of your own and how to write the commit subject. Also use to group, split or stack the \
commits of a branch into virtual branches and pull requests, to stack selected branches together with `brd stack-together`, \
to sync or push them, to fold fixup commits, to change \
the message of a commit or move a hunk into another commit, to drop a commit that must not land, to update or rebase a branch onto master or main and \
resolve its conflicts, to land the commits of a worktree onto a shared branch, to lease or return a worktree, to start \
a Patronus Safe Push or Dry Run or find out why one failed, to review a commit, a branch or a range, to ask code \
owners to review a pull request, or when the user mentions Branch Deck.";

/// The skill `brd install` writes and `brd help skill` prints (`SKILL.md`, the Agent Skills format of Claude Code, Codex
/// and others), naming brd by `command`, its full path. It says when to use brd, what `brd workspace` asks, the rules an
/// agent must not miss before it reads any help, where the workflow is, and how to review a change by the plan of
/// `brd review-plan` (its `reading`, then its `units`, the kinds of `UnitKindOutput` and `MechanicalKind` as the output
/// spells them, the reorder inside a file `moved` apart from a move between files by `moved_to` and `moved_from`, which
/// `agent_help_test.rs` checks against its schema); the rest lives in the binary, so it can't
/// fall out of date: `brd help agent` is the workflow, `brd <command> --help` the outputs and refusals. `allowed-tools` (Claude Code) lets the agent
/// run every brd command without a permission prompt while the skill is active, also the ones that rewrite the branch or
/// push: a push still waits for the user, by the rule of the body. The values of the frontmatter are double-quoted YAML
/// strings: a plain scalar with `: `, as the description has, is a nested mapping to a strict parser, which skips the
/// skill (#287)
pub fn skill_text(command: &str) -> String {
  let description = yaml_quoted(SKILL_DESCRIPTION);
  let allowed_tools = yaml_quoted(&format!("Bash({command}:*)"));
  format!(
    "\
---
name: branch-deck
description: {description}
allowed-tools: {allowed_tools}
---

# Branch Deck (`brd`)

brd is `{command}`; run it as written, it is quoted for the shell. Below, `brd` stands for it.

Branch Deck groups the commits ahead of the baseline (e.g. origin/master) into virtual branches by the `(name)` prefix
of their subjects. brd regroups the commits by rewriting the prefixes, rebuilds the virtual branches, pushes them and
lands them by the route of the repository: a Patronus Safe Push on Space or its GitHub mirror, else a push or a pull request. Only
`brd update` (the branch onto its baseline), `brd pick`, `brd unapply`, `brd reapply`, `brd drop` and their undo write
the working tree, through the guarded update.

Before the first edit or commit in a repository, run `brd workspace` and follow it; what the user says in the session
wins over it:
- `lease.on`: work in a worktree of your own. Run the first command of `next` (`brd lease get --holder <your name>`, a
  name of this session) and edit, build and commit only in its `path` (and `subdir` there). Its `next` (and
  `brd workspace` inside it) names the rest: land each commit that builds and passes its tests at once with
  `brd -C <path> lease pick`, onto the branch of `home`; a conflict comes back to you, `conflict.next` says what to do.
  In your lease, run `brd workspace` again when the session resumes and before a full build or test run. When its
  `home.build_config_changed` names files, your builds use an old build config: run `brd -C <path> lease pick` before
  the build, once your commits pass their tests, or at once when nothing is unlanded. A pick that lands nothing needs
  no green check.
  Once the task is done, `brd -C <path> lease pick --return` lands what is left and returns the lease in one call
  (`brd lease return --lease-id <lease_id>` when nothing is left to land). To bring unlanded commits onto the tip
  without landing them: `brd -C <path> lease follow`, not a `git rebase`. Never `git rebase` or `git merge` into the
  shared checkout, and never `brd update` in a lease. Return only your own lease, never one of
  `active_leases` that another session holds. A lease lacks the `local_changes` of the shared checkout: when the task
  needs them, ask the user. The plan your harness keeps in the shared checkout, ignored by git, is not
  `local_changes`: update it there at its path, never copy it into the lease or commit it.
  Never `git stash` in a lease: every worktree of the pool shares one stash.
- `lease.on` false (`reason` says why, when it is set): work where you are; stage only the paths you changed, never
  `git add -A` or `git add .`.
- Notes, logs, patches and briefs go into the `path` of `brd notes` (in a lease that is `notes.local`, which outlives
  the return); without a lease `brd notes --holder <your name>` (lowercase, the name of your gets), which your lanes
  may write into too. Never a directory of notes in the shared checkout, never /tmp.
- `subject_branch.on`: start each commit subject with `(branch) `, a readable name of a few words, never an issue id as
  the name; reuse a branch of `brd status --brief` that fits; a new branch is `(name)`; `(parent/leaf)` only on top of
  an existing virtual branch, never the baseline (`baseline_parent`). Then, also off (no prefix), write the subject as
  the repository does: its agent instructions, else its `git log`. The push drops the prefix; a pick refuses a message
  that `[commit] check` rejects (`message_format`).
- `pull_request.on`: the landing of a commit includes its pull request. After the pick, run the push of `next`
  (`brd -C <shared checkout> push <branch>`) and the `gh pr create` it prints for a branch without one, without asking;
  off, ask the user first; off with a `reason` (the route into master is Push), never push the branch or open a pull
  request: the pick is the landing. A Safe Push, `brd land`, a push with --force and a parked branch wait for the user either way.
- All three are the user's settings (Settings → Agents, `branchdeck.agentLease`, `branchdeck.agentSubjectBranch`,
  `branchdeck.agentPullRequest`): never change them.
- A permission request denied with `Branch Deck is in Unattended Mode`: the user is away and nobody can approve it.
  Do what its message says, never wait for an answer; Unattended Mode is the user's switch, never `brd unattended off`.
- The diff shows what changed; the body says why. The body has the form of the repository too: its agent
  instructions, else its `git log`. Code names in backticks as the code spells them (`Owner.member`, a path) link to
  the diffs; `brd review-plan` lists those that resolve nothing (`target: null`). Ask with `Look closely:` where the
  reviewer must decide. With no form of the repository: a lead of 1–3 sentences with the new state and its cause, a
  paragraph per decision (what you chose, what not, why), then `Tests:`, `Evidence:`, `Left out:` each right before
  its list, measurements indented by four spaces; the trailers last.
- A lease is the only worktree of your own: never `git worktree add` or a clone for it on your own initiative, also not
  when a brd command fails. Then work where you are when that is safe, or ask the user, and name a lease that survived
  (`path`, `lease_id`, `holder`).
- In Claude Code, `cd` into `path` once: the shell stays there when the pool is in `permissions.additionalDirectories`,
  and Read, Edit and Write take the files by their paths in `path`. When the shell goes back,
  `EnterWorktree` with that `path` moves the session there; it asks the user.
- In a sandbox (Codex) a change of directory does not make `path` writable: before the first edit there, ask for write
  access to exactly `path` (`request_permissions`), never the pool or full access. Refused, return the untouched lease.
- When the shell does not keep the current directory (Junie, for example), give each file tool an absolute path in
  `path`, and start each shell command with `cd <path> && `. Its plan is `.junie/plans/<name>.md` of the shared
  checkout: update its statuses there, by that absolute path, not in `path`.

To group or push commits or to start a Safe Push, run `brd help agent` first and follow the workflow it prints: it is the
contract of the installed version. To update a branch or resolve its update conflicts, run `brd help update` instead.
When several sessions or worktrees work on one branch, run `brd help worktrees` first. `brd <command> --help` says what a
command prints and what each of its refusals asks.

- Run brd in the repository, or pass `-C <repo>`.
- Land the commits of your lease with `brd lease pick`, of another worktree with `brd pick`, never with
  `git cherry-pick`, which leaves `CHERRY_PICK_HEAD`.
- Every command prints one JSON object on stdout, with the `operation_id` of its run; its progress and logs go to
  stderr. Parse stdout alone, never `2>&1` into a parser. Branch on `error.code` and the exit code, never on the message;
  `brd schema <command>` prints the JSON Schema of its output, `brd version` the version of brd and git.
- Never reorder, squash or split commits on your own, except folding fixup!, squash! and amend! commits of a branch not
  pushed yet with `brd fold`. A change for an older commit is `brd fixup <commit>` of what you staged (`--fold` folds it
  into a branch not pushed yet). A change to a pushed branch (an open pull request) is a `(branch) fixup! <subject>` commit,
  folded only when the user asks; when it breaks a promise of the pull request's description, fix that with
  `gh pr edit`. Squash the commits the user asked to squash with `brd squash`, after showing its --dry-run. A commit of yours that
  must not land leaves with `brd drop <commit>...` after its --dry-run, never with `git revert`, which lands both into
  master (a commit and its revert: drop both); a commit of another session or of the user only when the user asks.
  `brd update` drops a commit it proves landed, and `--landed` drops one after the user's yes.
  Move a change between commits only with `brd move-hunk`, change a message only with `brd reword`. In a lease these
  rewrite its own unlanded commits on its detached HEAD too, never an amend, a rebase or a reset of git.
  Never push, start a Safe
  Push or create pull requests before the user approved them, except the push and the pull request of
  `pull_request.on`; an `error.next_steps` entry with `needs_approval` waits
  for that approval too.
- `brd lease pick` and `brd pick` land on the local branch only: nothing reaches the remote and no CI runs until the
  route of the repository lands it. `brd land <branch> --dry-run` names that route (`route`: `patronus`, `push` or
  `pull-request`) and pushes nothing; take the route it names.
- A Safe Push only on the `patronus` route: off Patronus it is `not_patronus`, never retried. Before it, run
  `brd safe-push <branch> --dry-run` and show the user what it lands: the Safe Push of a stacked branch lands the
  branches it is built on with it, in one robot, and `--whole-stack` lands the whole stack, its side branches included,
  in one robot.
- `brd plan` prints the landing plan: what lands now, next and after what, and where two pieces may land in one robot
  (`proposals`, each with its price and `command`). Show the user a proposal with its price; run its `command` only
  after they approve, never to merge pieces that need nothing of each other.
- `brd land` of a repository that lands by a push (`route: push`) pushes into master itself, without a robot and without
  the CI of a pull request: run `brd land <branch> --dry-run`, show the user `lands` and `confirmations`, and run it only
  once they approved, as any push; never pass --allow-checks-not-passed or --bypass-rules on your own. After it, `brd update`.
- A branch `parked` in `brd status` stays local until the user unparks it: `brd push` and `brd safe-push` refuse it
  (`parked`). Never push or unpark it on your own.
- `brd unapply <branch>` takes a branch and its files out of the checked out branch, kept as an unapplied one, and
  `brd reapply <name>` puts it back on top; only when the user asks, and `brd undo <undo_token>` takes either back.

To review a commit, a branch or a range, run `brd review-plan <branch | base..head>` (`<commit>^..<commit>` for one
commit) and judge it by the JSON:
- `reading`: every `toRead` 0 and no `unproven` file is nothing to read; say so, with its `proofs`.
- Else read the `units` in the order printed, at the `new` and `old` lines of their `slices`. Pass only the
  `mechanical` ones, last (`buildModel`, `moduleList`, `importsOnly`, `whitespace`, `moved`, `renamed`, `generated`);
  `shape`, `behaviour`, `added` and `removed` are changes of a declaration to judge; read `newFile`, `repeatedEdit` and
  `other` too.
- A move is never quiet: read it where it stands now, against its `old` lines. The mechanical `moved` is a
  reorder inside one file: a declaration of the same code whose place the code index proved free. A `removed` unit's
  `moved_to` and an `added` one's `moved_from` name the other file of the same code, its `visibility` a reach that
  changed with it: one move between files, read once at its new place; its removal is no loss, nor is a slice
  `moved_out`. A unit's `renamed` or `renamed_from` is a rename no index proved: check it.
- Never skip a removal (`removed`, `deletedFile`, `deletedFiles`); `verdict: breaks` is a use left outside that can
  break: `verdict_by` names those entries of `api`, their `usages.outside_sites` where. A list that ends at 20
  generated files counts the rest (`files_omitted`, `slices_omitted`, `stopsOmitted`); pass them by their kind.
- Report only the changes of behaviour, each with its file, its lines and what observably changes, or say there is none.
"
  )
}

/// A YAML double-quoted scalar: the shell quoting of a path can hold ` #` or `: `, which end a plain scalar
fn yaml_quoted(value: &str) -> String {
  format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}
