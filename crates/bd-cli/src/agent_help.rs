//! The texts an agent reads (docs/contributing/agent-cli.md, "Texts for agents"): the skill, the topics of `brd help` and
//! what follows the options in the `--help` of a command.
//!
//! How to write one:
//! - Start from the situation, then name one command. No field of an output that the agent does not act on
//!   (`brd schema` has them all), no word on how brd works inside (`docs/design/`).
//! - One rule in one place. What a refusal asks for is its `advice` (`bd_core::advice`), what applies in a checkout the
//!   `rules` of `brd workspace`: neither is repeated here.
//! - A ban stands next to the command to use instead.
//!
//! `agent_help_test.rs` keeps every text within its limit (a harness cuts a long output in the middle), and checks
//! that each command and flag it names exists.

/// What the reading commands write, for `brd --help`
pub const READ_ONLY: &str = "Read only: `brd status`, `brd plan`, `brd commits`, `brd suggest`, `brd check`, `brd robot`, `brd robot-stats`, `brd schema`,
`brd version`, `brd describe <branch>` with no setter, `brd update --status` without
--materialize, `brd lease status`, `brd series list`, `brd workspace`, and
`brd group`, `brd rename`, `brd restack`, `brd unstack`, `brd take-out`, `brd stack-together`, `brd update` (also --continue),
`brd pick`, `brd fold`, `brd fixup`,
`brd drop`, `brd unapply`, `brd reapply`, `brd move-hunk` and `brd reword` with --dry-run
write no ref, config, index or working tree: at most git objects (a trial, a replay, a move) and the
object cache (none with --no-cache); `brd check --build` runs its command in a temporary copy of each tree.
`brd push --dry-run`, `brd safe-push --dry-run` and `brd request-review --dry-run` sync first.";

/// `brd help agent`: which command does what, what waits for the user, how to read an answer. The first line names the
/// version (`version::VERSION`)
pub const AGENT_HELP: &str = concat!(
  "brd ",
  env!("BD_VERSION"),
  ": it groups the commits of your branch into smaller branches and lands them.
Before the first edit run `brd workspace` and follow its `rules`.

What you need                      Run
See the branches                   `brd status --brief`
Look into commits                  `brd commits --brief`, `brd commits <commit> --patch`
Sort commits into branches         `brd suggest`, save its `plan` to plan.json and edit it, `brd check --plan plan.json`
                                   until it exits 0, `brd group --plan plan.json --expect-head <head> --sync`
Rename a branch                    `brd rename <old> <new>`
Stack a branch on another          `brd restack <branch> <parent>`; undo it: `brd unstack <branch>`
Change a message                   `brd reword <commit> --subject '(branch) <subject>'`
Change an older commit             `git add` the change, then `brd fixup <commit> --fold`
Move a change to another commit    `brd move-hunk <from> <to> <path>`
Remove a commit                    `brd drop <commit>`, not `git revert`: that lands both
Join commits the user names        `brd squash <into> <commit>...`
Get the newest master or main      `brd update` (conflicts: `brd help update`)
Work beside other sessions         `brd help worktrees`
Review a change                    `brd help review-plan`
Wait for a robot                   `brd robot <branch> --wait`, in the background
Find out why a robot failed        `brd robot <branch> --full`
Take the last write back           `brd undo <undo_token>`

Ask the user first. Run it with --dry-run, show the result, wait for a yes:
Push a branch                      `brd push <branch>`, then the `gh pr create` it prints
Land a branch in master            `brd land <branch>`; on Patronus this starts a Safe Push
Choose how the Safe Push runs      `brd safe-push <branch>`
Ask for a review                   `brd request-review <branch>`
Also ask before you change a commit that another session or the user made.
Only when the user asks: `brd park`, `brd unpark`, `brd unapply`, `brd reapply`, `brd need`.

Names
`(name) Subject` puts a commit into the branch `name`. `(parent/name) Subject` stacks that branch on `parent`, a branch
that exists. A stacked branch lands together with the branches below it, in one robot.

Reading an answer
- Stdout is one JSON object, progress is on stderr. Do not mix them with `2>&1`.
- Exit 0: done. Exit 1: a conflict, the output names it. Any other: do what `error.advice` says. A command of
  `error.next_steps` with `needs_approval` waits for the user.
- Ids are short. Compare them by prefix, or pass --full-ids.

Never
- Go around a refusal with a flag (`--force`, `--allow-...`, `--without-approvals`) unless the user said so.
- Run git rebase, reset, stash or cherry-pick on these branches. The table has a command for each need.
- Commit, move or delete uncommitted files that are not yours.
- Reorder, join or remove commits that nobody asked you to change.

More: `brd <command> --help`, `brd schema <command>` for every field of an answer, `brd --help` for all commands.
"
);

/// `brd help update`: the update and the loop of its conflicts (openspec/specs/cli/update/spec.md). What a rare round asks is
/// the `hint` of the round and of its files
pub const UPDATE_HELP: &str = "\
brd update puts your commits on top of the newest master (or main). You resolve conflicts in copies: the files of the checkout
stay as they are until the end. In a lease use `brd lease follow` instead; its conflicts are resolved in the same way.

1. Run `brd update`.
   Exit 0: done, go to step 4.
   Exit 1: one of your commits conflicts. `session` shows it:
     `session.commit`   your commit; its `patch` is the change you must bring in again
     `session.files`    the files to resolve, each with a `hint` that says how

2. Edit the copy at `edit` of each file, never the file in the checkout.
   Keep what master changed and apply the idea of your commit to it. Remove every marker, and change nothing outside the
   markers.
   To take one side whole, add to the command of step 3: `--take onto:<path>` (master), `--take commit:<path>` (yours),
   `--delete <path>`.
   A generated or lock file: take a side now, run its generator after step 3.

3. Run `session.next` (`brd update --continue --round <n>`).
   Exit 1: the next commit conflicts, back to step 2. Exit 0: everything is applied.
   Refused: nothing is lost, your copies stay. Do what `error.advice` says and run it again.

4. Build, and run the tests of `verify.paths`. Run the generators of `verify.regenerate`.
   A fix belongs to the commit it repairs: `git add` it, then `brd fixup <commit> --fold`.
   Tell the user which commits left (`dropped`) and which lines your resolutions lost (`resolutions`).

Ask the user only when the answer has `ask_user: true`: show it and ask once about everything in it. Otherwise go on.

Your commit has landed already (`landed_as`): `session.next` removes your copy of it. Just run it, unless `ask_user`.
Stop and change nothing: `brd update --abort`.
Take a finished update back: `brd undo <undo_token>`.
See where you are: `brd update --status`; `brd update --status --materialize` writes lost copies again.
The copies must lie elsewhere (a sandbox): `brd update --dir <empty directory>`.
In Windows PowerShell write a copy with `[IO.File]::WriteAllText`: `Set-Content` breaks its encoding.

Never run git rebase, stash, reset or checkout here: other sessions use this repository.
";

/// `brd help worktrees`: how sessions work beside each other, each in a worktree of its own (openspec/specs/cli/lease/spec.md,
/// openspec/specs/cli/pick/spec.md)
pub const WORKTREES_HELP: &str = "\
You work in your own worktree (a lease). Your commits count once they are on the shared branch, the one checked out in
the checkout the lease was made from.

Start      `brd lease get --holder <your name>`     then work only in the `path` it prints
Land       `brd -C <path> lease pick`               after each commit that builds and passes its tests
Catch up   `brd -C <path> lease follow`             takes the commits of others, lands nothing
Finish     `brd -C <path> lease pick --return`      lands the rest and gives the worktree back

Landing is local: nothing reaches the remote until the branch is pushed.

When a pick conflicts, nothing has landed and the conflict is open in your worktree (after --dry-run it is not)
  1. Edit the copies that the pick names, then `brd -C <path> update --continue` (`brd help update` says how).
  2. Build, test, pick again.

Change a commit that has not landed yet
  its message   `brd reword <commit> --subject '(branch) <subject>'`
  its content   `git add <files>`, then `brd fixup <commit> --fold`
  remove it     `brd drop <commit>`

Change your own commit after it landed
  its message   `brd -C <shared checkout> reword <commit> --subject '...' --expect-head <head>`
  remove it     `brd drop <commit>` in your lease prints the two commands to run
  a branch that is pushed   commit `(branch) fixup! <subject>`; it is folded only when the user asks

Did my work survive a rewrite of the shared branch? `brd lease pick --dry-run`: `up_to_date` means yes. Dates and ids
prove nothing, both change.

Your worktree was not made by `brd lease get`? Land with `brd -C <shared checkout> pick --from <worktree> --follow`.

Never
- git stash, rebase, cherry-pick, reset or worktree add: all worktrees share one repository.
- `brd update`, `brd group` or `brd fold` in the shared checkout, unless the user gave you that job.
- Return a lease that is not yours, or stop a process you did not start.

Logs and notes go into the `path` of `brd notes`. They stay when the worktree is given back.
";

/// `brd status --help`: the fields an agent acts on
pub const STATUS_HELP: &str = "\
Start with `brd status --brief`. Add --stats to see how large each branch is.

What to look at in a branch
  `next_step`        what it waits for now
  `failing_checks`   a check of its running robot keeps failing: tell the user now; `brd robot <branch>` shows it
  `landing_needs`    what stops its landing, each with a `fix`: show it, run it once the user agrees
  `lands_with`       a running robot of another branch lands it too: wait for that one
  `landed_by`        it has landed; only the commits of `after` are left
  `parked`           the user keeps it local
And beside the branches
  `unassigned`       commits without a branch
  `unapplied`        branches the user took out
";

/// `brd plan --help`: the landing plan
pub const PLAN_HELP: &str = "\
What lands in which order: `waves` lists what lands now, next and later; `edges` why one piece waits for another.
`proposals` are pieces that could land in one robot. Show the user a proposal with its `price`, and run its `command`
only once they agree. Do not propose to join pieces that do not need each other.
";

/// `brd suggest --help`: the plan it prints
pub const SUGGEST_HELP: &str = "\
1. Save the `plan` of the answer to plan.json. Exit 1 means that some branch would not build yet.
2. Read each of `clusters`: `why` is one line to quote to the user, `weak` marks the ones to look at first, `moved` the commits
   that leave their branch. `stacked_without_need`: ask the user before you unstack it.
3. Edit, then `brd check --plan plan.json` (`brd check --help` shows the form of a plan), then `brd group`.

`brd suggest --fresh` ignores the branches you have now.
To decide about a commit: `brd commits --brief` (which commits need each other), `brd commits <commit> --patch`.
";

/// `brd check --help`: the form of a plan and what each result asks
pub const CHECK_HELP: &str = "\
A plan; leave out what you do not need:
  {\"branches\": {\"<name>\": [ids], \"<parent>/<name>\": [ids]}, \"unassign\": [ids], \"unstack\": [names],
   \"issue_groups\": {\"<name>\": [issue keys]}, \"ungroup_issues\": [issue keys],
   \"descriptions\": {\"<name>\": {\"title\": \"...\", \"body\": \"...\"}}}

Run `brd check --plan plan.json` after each edit until every `result` is `ok` (exit 0):
  `conflict`              it needs `missing_commits`: move them in, or stack it on the branch that has them
  `dangling_reference`    it removes something still in use: move `fixed_by` in, or stack it on that branch
  `missing_declaration`   it uses a name from another branch: stack it on `declared_in`, or move that commit
  `blocked`               first repair the branch in `blocked_by`
  `build_failed`          the command of --build failed on it

`brd check --fix` searches for you: `fix.components[].plan` is a whole plan, `steps` says what moves. Show the steps,
then use the plan. `search: budget` means that time ran out: run it again, it goes on from there.
Tell the user about `warnings`.
";

/// `brd group --help`: applying a plan, and the commands of one branch
pub const GROUP_HELP: &str = "\
Apply a plan that `brd check` accepts; `<head>` is the one `brd suggest` printed:
  `brd group --plan plan.json --expect-head <head> --sync`
It changes only subjects, never files. Exit 1: a branch did not build, `brd check --fix` finds out why.
If others only added commits meanwhile, add --allow-append. Preview it with --dry-run.

Without a plan, with the same options:
  `brd rename <old> <new>`
  `brd restack <branch> <parent>`          stack it on another branch
  `brd unstack <branch>`                   make it a root; branches stacked on it stay on it
  `brd take-out <branch>`                  make it a root alone; those branches stay behind
  `brd stack-together <branch>...`         one stack, the oldest first

A new branch needs a title and a text for its pull request: `descriptions` of the plan, or
`brd describe <branch> --title '...' --body '...'`. Replace a text that exists only when the user asks.
";

/// `brd pick --help`: the ways to pick (openspec/specs/cli/pick/spec.md)
pub const PICK_HELP: &str = "\
In a lease use `brd lease pick`. Use `brd pick` in the shared checkout for
  another worktree       `brd pick --from <worktree> --follow`
  single commits         `brd pick <commit>`, `brd pick <first>^..<last>`
  the remote branch      `brd pick --remote <branch>`: commits that someone else pushed to it

Before a pick from the remote show the user what it has (`brd status --brief`).
Exit 1: a conflict, nothing was picked. Make the change in a lease and land it from there.
Take it back: `brd undo <undo_token>`.
";

/// `brd push --help`: how to push and what to tell the user
pub const PUSH_HELP: &str = "\
`brd push` pushes each branch to its own remote branch, never into master: `brd land` does that.

1. `brd push <branch> --dry-run`, show it, wait for a yes.
2. `brd push <branch>`. The branches it is built on go along; name every one of `branches` to the user.
3. A branch without a pull request comes with a ready `gh pr create`: pipe its `body` into it.

Tell the user about
  `retargeted`         a pull request that now goes into master; GitHub may drop its approvals
  `merged_elsewhere`   its pull request was merged into another branch, so nothing of it landed
  `skipped`            a branch left out, with the reason
  `older_base`         the same commits on an older master; `brd push <branch> --rebased` renews them

The whole stack: `brd push <root> --with-children`.
";

/// `brd safe-push --help`: the steps of a start
pub const SAFE_PUSH_HELP: &str = "\
1. `brd safe-push <branch> --dry-run` starts nothing. Show the user
     `lands`      every branch the robot lands: this one and those it is built on
     `review`     who must still approve
     `refusals`   what would stop it, each with its `advice`
     `remotes`    what the push replaces or drops
2. Once the user agrees: `brd safe-push <branch>`. It pushes what is needed and starts the robot.
3. `brd robot <branch> --wait` ends at the first failure that is yours, while the robot runs, or at its end. It takes
   hours: run it in the background, then run its `next`.

Other ways
  the whole stack in one robot            --whole-stack
  only the checks, nothing lands          --patronus-dry-run (it still pushes and starts a robot: ask first)
  approvals are missing                   --create-pull-request
  start by itself once approved           --when-approved
  land now, review after landing          --request-review; later `brd request-review <branch> --after-landing`

Pull requests that landed are closed by the app, not by you.
";

/// `brd land --help`: the steps of a landing
pub const LAND_HELP: &str = "\
1. `brd land <branch> --dry-run` changes nothing. `route` says how this repository lands:
     `patronus`       a Safe Push (`brd safe-push --help`)
     `push`           a push straight into master, without a robot and without CI
     `pull-request`   GitHub merges the pull request, at once or when its checks pass (`auto_merge`)
2. Show the user `lands`, `confirmations` and `refusals`. It is as final as a merge: wait for a yes.
3. `brd land <branch>`. After `landed: true` run `brd update`.
";

/// `brd need --help`: the declared order of landing
pub const NEED_HELP: &str = "\
Only when the user asks. After `brd need <branch> <needed>...` the branch cannot land before every `needed` one has.
`<needed>` is a branch of this repository, or `<companion>:<branch>` (`brd companion --help`).
Take it back with `brd need <branch> --remove <needed>`. Once the needed branch has landed, the order goes by itself.
A branch stacked on one that waits, waits too; `brd unstack <branch>` frees it, when the user agrees.
";

/// `brd companion --help`: the companion repositories of a primary
pub const COMPANION_HELP: &str = "\
A companion is a second repository whose branches land before branches of this one.
  `brd companion add <path>`      link it; --name <name> sets the name to use in `brd need`
  `brd companion list`            the companions, each with its `problem` if it has one
  `brd companion remove <name>`   unlink it, from this repository
  `brd companion unlink`          unlink from the companion, when this repository no longer lists it
A link that works from one side only: run `brd companion add` again.
After a branch of the companion landed, run `brd sync` there, so that this repository sees it.
";

/// `brd request-review --help`: whom it asks
pub const REQUEST_REVIEW_HELP: &str = "\
1. `brd request-review <branch> --dry-run` names whom it would ask (`reviewers`).
2. Once the user agrees: `brd request-review <branch>`; --reviewer <login> asks someone else instead.
3. Tell the user whom GitHub refused (`refused`).

After a branch has landed: `brd request-review <branch> --after-landing` opens its review. When a fix of that review has
landed too, run `brd request-review <branch>` again: it adds the fix and asks the reviewers once more.
";

/// `brd close-review --help`: the close of a review after landing
pub const CLOSE_REVIEW_HELP: &str = "\
Closes the review after landing of a branch once every reviewer approved, and deletes its two review branches.
The app does this by itself; run it when the app does not. --dry-run names what it would delete.
";

/// `brd robot --help`: the robot of a branch and why it failed
pub const ROBOT_HELP: &str = "\
`robot.state` says how it goes. --wait answers at the first thing to act on: run it in the background, do not ask in a
loop. `message` says what happened: a test your change broke while the robot still runs, a failure that passed on the
retry, or the end. Run `next` in the background right away, it waits on; then fix the failure. When the fix is ready, ask
the user whether to cancel the robot and start a new one. `--robot <id or URL> --wait` works without a branch.
After the robot failed run `brd robot <branch> --full`: `failure` has the failed checks, tests
and the ends of their logs.
  `kind: infrastructure`   nothing to fix; the user decides whether to start it again
  anything else            fix it, check it here, show the user, then push and start again with their yes

--whole-stack shows the robot of the whole stack, --robot <id> an older one.
";

/// `brd robot-stats --help`: the statistics
pub const ROBOT_STATS_HELP: &str = "\
How the Safe Pushes of the user went in the last 30 days, beside everyone else's: how many robots a merge took, how long,
why they failed, which checks passed only on a second try, and the fastest hours to start. --period 10w looks further
back, --refresh asks Patronus again.
";

/// `brd fold --help`: folding the fixups
pub const FOLD_HELP: &str = "\
Folds every `fixup!`, `squash!` and `amend!` commit into the commit it names. The files stay as they are.
Not for a branch that is pushed, unless the user asks. Preview it with --dry-run.
If a fixup does not fit, nothing is folded: tell the user which commits (`commits`, `paths`).
In a lease it folds only commits that have not landed yet.
";

/// `brd fixup --help`: the fixup commit of what the index holds
pub const FIXUP_HELP: &str = "\
1. `git add` only the change that belongs to the older commit.
2. `brd fixup <commit> --fold` puts it into that commit. Without --fold it stays a `fixup!` commit: use that for a branch
   that is pushed.
Other changes stay as they are. If the fold conflicts, the `fixup!` commit stays and `after_error` says why.
";

/// `brd drop --help`: commits out of the branch for good
pub const DROP_HELP: &str = "\
Removes commits and their files from the branch. Use it for your own commit that must not land. Never `git revert` it:
that lands the commit and its revert. If the revert exists already, drop both.
1. `brd drop <commit> --dry-run`: check `dropped` and `files_changed`.
2. `brd drop <commit> --expect-head <previous_head>`.
Ask the user first when the commit is not yours, or when its branch is pushed or has a robot.
Take it back: `brd undo <undo_token>`.
";

/// `brd squash --help`: the squash the user asked for
pub const SQUASH_HELP: &str = "\
Only for commits the user asked to join. `<into>` is the oldest of them, and they are all in one branch.
1. `brd squash <into> <commit>... --dry-run`, show the user `squashed` and `subject`.
2. Run it with --expect-head <previous_head> once they agree.
It keeps the message of `<into>`; --subject or --message sets another one, with the same `(branch)`.
The files stay as they are. Take it back: `brd undo <undo_token>`.
";

/// `brd reword --help`: the change of a message
pub const REWORD_HELP: &str = "\
`brd reword <commit> --subject '(branch) <subject>'` keeps the body; --message or --message-file replaces everything.
Keep the `(branch)`: another one moves the commit to that branch.
Many commits at once: --plan <file> with {\"rewrites\": [{\"commit\": \"<id>\", \"subject\": \"...\"}]}.
Files stay as they are; later commits get new ids. Do not use `git commit --amend` or an empty `amend!` commit for this.
";

/// `brd move-hunk --help`: the move of a change
pub const MOVE_HUNK_HELP: &str = "\
`brd move-hunk <from> <to> <path>` moves what the commit `<from>` changed in that file into the commit `<to>`.
Only a part of it: `brd commits <from> --patch` prints an id per block, then add --block <id> for each.
The files stay as they are. Preview it with --dry-run.
";

/// `brd review-plan --help`: how to review a change. `agent_help_test.rs` checks its kinds and fields against the schema of the
/// output (`UnitKindOutput`, `MechanicalKind`)
pub const REVIEW_PLAN_HELP: &str = "\
How to review
1. Run `brd review-plan <branch>`, or `<base>..<head>`; one commit is `<commit>^..<commit>`.
2. `reading`: if every `toRead` is 0 and no file is `unproven`, there is nothing to read. Say so and stop.
3. Read the `units` in the order printed, at the `new` and `old` lines of their `slices`.
     read     `shape`, `behaviour`, `added`, `removed`, `newFile`, `deletedFile`, `deletedFiles`, `repeatedEdit`, `other`
     pass     the `mechanical` ones: `buildModel`, `moduleList`, `importsOnly`, `whitespace`, `moved`, `renamed`,
              `generated`
4. Never skip a removal. `verdict: breaks` means that something outside still uses it: `verdict_by` names the entries of
   `api`, and their `usages.outside_sites` the places.
5. Code that moved to another file (`moved_to` of a removal, `moved_from` of an addition) is one move: read it once, at
   its new place, against its `old` lines. A changed `visibility` counts; a slice `moved_out` is no loss.
   `renamed_from` is a guess: check it.
6. Report only changes of behaviour: the file, the lines, and what a user or a caller will notice. If there are none, say
   so.

Lists stop after 20 generated files; `files_omitted` counts the rest.
Only what is new since the last review: `brd review-plan <branch> --since-reviewed`. Run `brd mark-reviewed <branch>` only
when the user says that they have reviewed it.
";

/// `brd unattended --help`: Unattended Mode (openspec/specs/repository/unattended-mode/spec.md)
pub const UNATTENDED_HELP: &str = "\
For the user, not for you: they turn it on before they leave agents alone, and off when they are back.
While it is on, every permission request of Claude Code is refused with a message. If you get that message, nobody is
there to answer: do the step without the new access, or skip it and name it in your report.
`brd unattended status` lists what was refused since it was turned on.
";

/// The description of the skill: when an agent loads it, first of all before the first edit or commit
const SKILL_DESCRIPTION: &str = "Use before the first edit, commit, stash, rebase, merge, cherry-pick or push in a Git repository: `brd workspace` of Branch Deck says whether to \
work in a leased worktree of your own and how to write the commit subject. Also use to group, split or stack the \
commits of a branch into virtual branches and pull requests, to stack selected branches together with `brd stack-together`, \
to sync or push them, to fold fixup commits, to change \
the message of a commit or move a hunk into another commit, to drop a commit that must not land, to update or rebase a branch onto master or main and \
resolve its conflicts, to land the commits of a worktree onto a shared branch, to lease or return a worktree, to start \
a Patronus Safe Push or Dry Run or find out why one failed, to review a commit, a branch or a range, to ask code \
owners to review a pull request, or when the user mentions Branch Deck.";

/// The skill `brd install` writes and `brd help skill` prints (`SKILL.md`, the Agent Skills format of Claude Code, Codex
/// and others), naming brd by `command`, its full path. It holds what an agent must know before it runs any brd command;
/// everything else is in the binary, which cannot fall out of date. `allowed-tools` (Claude Code) lets the agent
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

brd is `{command}`: run it as written. Below, `brd` stands for it.

## Before the first edit or commit

Run `brd workspace` and follow its `rules`; `next` holds the commands for them. What the user says in the session wins.
Run it again when the session resumes and before a full build or test run.

When it gives you a worktree of your own, work in its `path`:
- Claude Code: `cd` into it once. If the shell goes back, use `EnterWorktree` with that path.
- Codex, or another sandbox: first ask for write access to exactly that path (`request_permissions`). If refused, return
  the lease.
- Junie, or another shell that forgets the directory: start each command with `cd <path> && ` and give the file tools
  absolute paths, unless a `[branch-deck]` note says that they start there already.
- A plan that your harness keeps in the shared checkout (`.junie/plans/<name>.md`) stays there. Edit it by its absolute
  path, do not copy or commit it.

If brd fails, work where you are when that is safe, or ask the user. Do not make a worktree or a clone yourself.

## Write the commit

- Subject: after the `(branch) ` that `rules` ask for, as this repository writes it (its agent instructions, else `git log`).
- Body: why, not what. Use the form of the repository. If it has none: 1 to 3 sentences on the new state and its cause,
  a paragraph per decision, then `Tests:` and `Left out:`. Write `Look closely:` where the reviewer must decide. Put code
  names in backticks as the code spells them.

## Always

- Ask the user before you push, land, start a Safe Push, open a pull request or ask for a review, unless a rule of
  `brd workspace` allows it. Show the result of --dry-run when you ask.
- Ask before you change or remove a commit that you did not make.
- After a Safe Push has started, wait for its robot: with the tool `patronus_wait` where you have it, else with
  `brd robot <branch> --wait` in the background and then its `next`. It ends at the first failure that is yours while the
  robot runs. Start the fix at once, and when it is ready ask the user whether to cancel the robot and start a new one.
  Never ask Patronus or TeamCity in a loop.
- Instead of git stash, rebase, cherry-pick or revert use the brd command for it: `brd help agent` lists them.
- A branch that is pushed gets a new commit `(branch) fixup! <subject>`. Fold it only when the user asks.
- Settings are the user's: do not change `branchdeck.*`, and do not park, unpark, unapply or reapply a branch unasked.
- Read only stdout as JSON, never with `2>&1`. After an error do what `error.advice` says. A command of
  `error.next_steps` with `needs_approval` waits for the user.
- `Branch Deck is in Unattended Mode` means that the user is away: do what the message says, do not wait for an answer.

## Read first

| You are going to | Run |
|---|---|
| group commits, push, land, start a Safe Push | `brd help agent` |
| update a branch, resolve a conflict | `brd help update` |
| work beside other sessions | `brd help worktrees` |
| review a commit, a branch or a range | `brd help review-plan` |
| use any other command | `brd help <command>` |
"
  )
}

/// A YAML double-quoted scalar: the shell quoting of a path can hold ` #` or `: `, which end a plain scalar
fn yaml_quoted(value: &str) -> String {
  format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}
