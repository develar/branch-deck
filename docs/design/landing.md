# Landing Work into Master

**Status:** Implemented  
**Updated:** 2026-11-24  
**Tags:** [product, stacks, patronus, pull-requests]

## Problem

The user works on one local branch, the master of a large repository, with many commits of several features at
once. The work is done when it is in master. In the IntelliJ monorepo it gets there through Patronus Safe Push: a
robot rebases a source branch onto master, runs the checks and pushes it into master. Approvals count only in the
pull request whose `/patronus merge` comment started the robot ([Patronus Approval](../../openspec/specs/branch/patronus/spec.md#code-owner-review)).

Branch Deck cuts that work into virtual branches, optionally stacked, so it can land in pieces. The first model of
stacks came from stacked pull requests: the pull request of a child went into its parent's branch, and the Safe Push
form of a child led "Safe Push the root first, then the next", one robot per branch. Neither lands anything into
master. A pull request into a parent's branch has approvals Patronus doesn't count and can't start a robot. A stack of
22 branches landed root first takes 22 robots, one after the other. Side branches could not land with the main line
at all.

## Solution Overview

Every operation is judged by what it lands into master and in how many robots.

Two words are used for what lands, never for anything else:

- **A piece**: a branch and the branches it is built on, root..branch; what the Safe Push of a branch lands, and what
  "From Root" of the review window shows.
- **The whole stack**: every branch of a stack, its side branches included, named by its root ("the whole air
  stack"); what the Safe Push of the stack branch lands. A straight chain's whole stack is its last branch's piece.

- **A piece is a branch and what it is built on.** The Safe Push of a branch lands it together with every branch it
  is built on that isn't in master yet, in one robot. Its children stay. After the merge, the next sync builds them
  on master. A branch that builds without its parent can be unstacked, and then it lands alone.
- **Every pull request goes into master.** The pull request of a virtual branch, stacked or not, goes into the
  baseline as the remote names it. It holds everything its Safe Push lands, its ancestors' commits too. So its
  approvals are the ones Patronus counts, and its Safe Push starts from its comment, with the default checks; a profile
  the user chooses starts through the API beside it, where none of its approvals count, and the merge closes it. The one exception is a review
  after landing (show of ship/show/ask): its pull request goes into the fork point of what landed, so it can never land
  ([Show: a review after landing](#show-a-review-after-landing)).
- **The whole stack is one more virtual branch.** A stack that forks (side branches off its main line) also builds
  as one branch of all its commits, `{prefix}/stack/<root>`. It has its own pull request into master and lands in
  one robot. Its Safe Push is in the stack's header, and its popover opens at the header.
- **A push serves the landing.** Git pushes put on the remote what a Safe Push or a pull request needs. A stack
  pushes in one atomic push. The first push of a branch is a step of its Safe Push and its Create Pull Request, which
  push it themselves (a step of the plan of their intent, the push of the push button): the row, the preview and the
  review window offer no push of a branch the remote lacks, only its menu does (`isFirstPushInLanding`). A review
  request pushes what its pull request lacks first too, so the reviewers see it; `brd request-review` only with `--push`
  (D5), else it refuses (`needs_push`). A push stays a move of its own where it changes what other people see: a remote
  branch that lags, the commits of a live pull request, a force push the landing refuses to make.

The specs are the contract of each part:
[Stacked Branches](../../openspec/specs/branch/stacked-branches/spec.md), [Patronus](../../openspec/specs/branch/patronus/spec.md),
[Next Step](../../openspec/specs/branch/next-step/spec.md), [Stack Island](../../openspec/specs/branch/stack-island/spec.md),
[Pull Requests](../../openspec/specs/branch/pull-requests/spec.md), [Whole Stack](../../openspec/specs/branch/whole-stack/spec.md) and
[Landing Routes](../../openspec/specs/branch/landing-routes/spec.md).

## Design

### Key Decisions

- **Every piece lands into master.** Branch Deck never starts a robot into another branch. On the route of Patronus
  it never opens a pull request into a virtual branch; elsewhere the layers of a stack of GitHub go into their
  parents' branches, judged by the rules of master and merged into master with the layers below them
  ([Stacks of GitHub](github-stacks.md)).
  - *Rationale:* Patronus merges a pull request into its base and counts only the approvals of the pull request that
    started the robot. A pull request into a parent's branch outside a stack of GitHub can never land and its
    approvals never count.
- **One robot per piece, not per branch.** A stacked branch lands root..branch in one robot.
  - *Rationale:* a robot takes hours. Landing root first means one robot per branch. Each landing also rebuilds the
    children on master and force-pushes them, which dismisses their approvals.

- **The branch alone is a second way, never the lead.** A stacked branch whose trial build applies without its parent
  can be unstacked and land alone; the popover of its Safe Push offers it below the landing.
  - *Rationale:* the trial build checks lines and names, not a compiler, and a stored stack parent doesn't say why the
    branch was stacked. Landing what it is built on is always right; landing it alone is right only when the user
    says so.

### Routes

- **The unit of landing is a robot, a push or a merge.** A repository has one route into master: a Safe Push of
  Patronus (the robot rebases, runs the checks and pushes), a push of the copy into the branch of the baseline on its
  remote (a fast-forward, the copies with the clean subjects), or a merge of the pull request on GitHub. A piece and a
  whole stack are what lands on every route; the route only says how.
- **The route is a fact of the repository.** `branchdeck.landing` of its git config names it (`patronus`, `push`,
  `pull-request`), read by the sync with its config and sent in `BranchesGrouped` with where its remotes push, so the
  session, `brd` and the rule (`domain_policy::landing_route`) read one value. Unset, the host of `origin` decides:
  Patronus on Space or on the GitHub mirror the committed Space settings name, the pull request elsewhere; never a
  push, which skips the robot and the CI of a pull request and is named only by the repository's own config.
  - *Rationale:* a route is named, not detected, except where the host decides it for good: `origin` does not move off
    Space by itself, and the monorepo must not lose Safe Push to a missing key.
- **Each route has a gate.** Before anything is pushed, the rule reads what GitHub tells of the user and the target:
  the write access (`viewerPermission` of the listing of the pull requests, no request of its own) and the rules of the
  target (`rules/branches/<target>`, read only for a push route). A fact without an answer waits; a fact of another
  repository than the one the remote pushes to counts for nothing, and the server answers.
- **Push to master.** On the push route the start of a piece or of a whole stack is one push of its copy into the
  target, a fast-forward (`domain_policy::land_direct`, [Push into the baseline](git-operations.md#push-into-the-baseline)):
  the next step of a ready subject is "Push to master" (the row `push` of [Next Step](../../openspec/specs/branch/next-step/spec.md#a-push-into-the-target)),
  its node ready, its action `push-to-baseline`; a Dry Run, a robot of Patronus, is refused. A push runs no CI, so
  what CI did not pass on the tip (no open pull request, one that shows another commit, failing or running checks) and
  the changes requested on it are confirmations, and so is what the gate asks. After a successful fast-forward, the push
  moves the local target tracking ref by CAS from the witness tip to the pushed tip; Update Project therefore runs
  without a fetch, under the same operation guard, until its sync ends. Its replay drops the originals whose copies
  landed. The target stays reserved across that whole cycle, so another click queues behind it and replans on the new
  master. If a target moved outside the session, the push refuses as no fast-forward; Update Project fetches and syncs
  the target, rebuilding the copies on it, and the step offers the push again. A fetched baseline ahead of the fork point
  refuses a push before it is sent (`BaselineAhead`) unless this session has a landing in flight for that same target:
  the button stays enabled and queues behind that landing. A waited plan whose only changed witness ref is that target
  gets one fetch/update/sync and one new plan; other changed refs remain `plan_changed`, and new confirmations still need
  the user's acceptance. The page tells the push and the update in one toast; Settings → Landing names the route. `brd land`
  lands by the route of the repository and names `brd update` after it.
  - *Rationale:* the update is a rule of Rust, not of the page: a landing by a click leaves the branch where the next
    click lands nothing twice; `brd` never moves the files of an agent's checkout by itself.
- **Merge #7.** On the pull-request route, where no robot of Patronus lands the repository and a merge on GitHub lands
  into the target, the start of a piece or of a whole stack is a merge of its open pull request on GitHub
  (`land_direct::decide_merge`, the rows `pr`, `merge`, `merge′`, `merge″` of
  [Next Step](../../openspec/specs/branch/next-step/spec.md#a-merge-of-the-pull-request)): "Merge #7" while GitHub can merge it,
  "Auto-Merge #7" while its required checks still run, or after the push of a branch its pull request shows an older
  commit of (the push restarts the checks, a merge now would merge the old head); what holds the merge back is said as
  its reason, a fix, the user's step or a wait. What GitHub can merge (`mergeStateStatus`) rides on the listing of the
  pull requests, no request of its own; GitHub computes it lazily, so `UNKNOWN` asks the listing once more and waits,
  never "no". The method is the first the repository allows of rebase, a merge commit and squash.
  - *Rationale:* rebase first: GitHub keeps author, time and message of each commit, so the update pairs what landed
    with its originals and drops them; a merge commit keeps the copies themselves; squash pairs nothing, and the
    update after it may stop on a conflict, which the start says first.
  - *Rationale:* the merge carries the head the user saw (`expectedHeadOid`): a push of someone else between the click
    and the merge refuses it on GitHub, as the witness refuses a moved ref locally.
  - After a merge by the click Update Project follows as after a push; an auto-merge GitHub completes later runs no
    update by itself: the session tells it as news, the page offers Update Project.

The contract is [Landing Routes](../../openspec/specs/branch/landing-routes/spec.md).

### A piece: a branch and what it is built on

- **The left edge.** The node of every branch row says where the branch is on its way into master, not its push:
  ready to land, the user's step first, a fix, landing now, a wait, in master (`domain_policy::landing_node`, over the
  facts of the next step, a part of the view the row words, [Branch Row](../../openspec/specs/branch/branch-row/spec.md#tree)). Filled is the user's move on this row, hollow a
  wait or done; the push keeps the dot of the status text. A table without stacks keeps the column, a lane for the
  node alone.
- **Work in flight.** A row has two slots for the same facts, each with its own question: the node says whose move it
  is, the first column of the Status cell what happens to the branch. One set of the facts of the branch itself feeds
  both (`domain_policy::own_facts`: its robot, its sync, its parent, what landed it, parked), each rule picking by its
  own order (`landing_node`, `row_status`), and the cell keeps what it covers beside it as a mark, so no fact drops.
  Before, three cascades ranked a problem above work in flight (the cell in the page, the node, the settled step that
  pointed at the cell): a Safe Push of a branch whose parent stopped building showed only "blocked by tool-events", on
  no surface of its row. Now a running robot is the first of the cell, the block or the conflict beside it. The node
  answers by the move: a block yields to a Safe Push that will land the branch (it lands the copy it took, whatever the
  parent builds to now), not to a Dry Run, one that will fail or one that cancels; a conflict stays the user's fix even
  while a robot lands it, with the ring of that robot. A branch that pushed could build, so the conflict came after
  the push: of new commits the robot doesn't land, or of a baseline that moved, which the robot meets too and fails on
  hours later; a fix doesn't disturb the robot, which lands the remote copy whose push it holds. All of it in master
  outranks a conflict of what is left: the update archives it. One table over every combination pins it
  (`row_status_test.rs`), and `brd status` says the same cell (`next_step.status`).
- **Status says, Actions do.** The Status column says where the work stands and whose move it is, the Actions column
  only what the user can do now. A wait is a state (`StepKind::is_wait`: the reviewers, a draft, changes requested,
  another base, the merge of GitHub): the cell says it where nothing of the branch's own says more ("Awaiting
  review", `RowFact::Wait`), the slot shows no step of it. Until 2026-11-17 the wait was a "quiet step" in the slot:
  a branch awaiting review had an empty Status cell (its push state up to date, quiet) and "◷ Awaiting Review" among
  the buttons, the state in the column of what to do, next to the pull request chip of the same object in Status.
- **The filter.** The state chips of the table take the rows by their nodes, in the words of the overview: Your Move,
  Landing, Waiting, In Master ([Branch Filter](../../openspec/specs/branch/branch-filter/spec.md)). They replaced To Push,
  Running and Attention: a push is no state, a running robot is Landing (a Dry Run waits), and what needed attention is
  a fix among the user's moves, which F2 visits first. The move is made when the user makes it: a branch is Landing
  from the start or the restart of its Safe Push (its target check, its push), not from the moment Patronus lists the
  robot, which takes the push and up to a minute more; it waits from the click of the creation of its pull request or
  of a review request, and the request counts once the pull request has it, before Patronus answers again
  ([Running Operations](operations.md#moves)). The chip of a collapsed stack and the states of an island
  header count the rows of the stack by their nodes alike ("· 1 to fix", "4 landing", "2 waiting"). Waiting is for
  others alone: a branch another subject lands is "land together" (the chip of that subject takes it), a refusal of the
  repository "can't land", a failed service "no answer", and a branch with nothing to land is in no count.
- **The header.** One button says where the work is on its way into master: the node of the most urgent move, the
  number of the user's moves, a bar of the way ([Landing Overview](../../openspec/specs/repository/landing-overview/spec.md)). A
  stack is one move, as it lands in one robot; a click opens the Now section of Landing in the room of the window: it
  runs the next step of a move at its row, lists the robots that land, what waits, what is in master until the update.
  It replaced the count of the commits to push and the
  robots indicator: a push is a step of a move, never a move of its own.
- **Next step.** A stacked branch has no row of its own in the [Next Step](../../openspec/specs/branch/next-step/spec.md) table
  (row 4, "Safe Push ‹root›…", is removed). It takes the rows of its own pull request into master: its approvals, its
  draft, its wait. The reasons of its ancestors come through the rows that already hold them: a parent that doesn't
  build blocks it, a Safe Push that lands the branch holds it, and a robot that lands an ancestor makes its step a
  wait, "Lands after login" (row 11′, `domain_policy::land::start_beside`): its start stays enabled and asks to keep
  that robot running, the one that merges second rebases onto the first or fails.
- **The start, not a form.** A start of a piece has nothing to ask in the usual case: the piece is the branch the
  user pressed and what it is built on. So "Safe Push" is an action (`requestSafePush`, `src/hooks/useSafePush.ts`),
  named by what it lands ("Safe Push · 3"), and one decision (`domain_policy::land::decide`, the one of `brd
  safe-push`, which the view carries as `RepositoryView.lands` and `prepare` answers as the plan of the start) says
  whether it starts at once, refuses with the reason every surface says, or confirms first in a popover at the button: a stacked branch always confirms, since it lands more than its row; so do
  a profile other than the default checks, a running Safe Push it cancels, a running Safe Push of another subject
  that lands the same commits, which it starts beside and keeps running (a warning, `Confirmation::KeepsRobotRunning`),
  approvals Patronus judges only at the start. The popover's title is what the one robot lands, worded by `describeStackLanding`
  (`src/lib/patronus-stack.ts`): "Lands oauth with auth and login, which it is built on: 3 branches · 12 commits into
  master."; its start takes the focus, Enter starts. The ancestors with work for the remote are pushed first, a step
  of the start shown in the slot button ("Pushing 2 branches 45%"). The branches built on it stay; the next sync after
  the merge builds them on master. The trial build of the branch alone (`get_stack_independence`) gives the second
  way: the unstack, a warning when the branch uses a name of its stack, or the move of the commits it needs. An old
  pull request into a virtual branch doesn't stop the start: its retarget to master is the first effect of the start
  (`PlannedEffect::Retarget` of `domain_policy::land::decide`), then the push and the robot, as `brd safe-push` does;
  the slot offers the retarget alone too (row 5).
- **An order no build sees.** Two pieces can need to land in an order that no trial build proves: a test that downloads
  its data before the CI step that prepared it goes away. The user declares it (`brd need`), and the piece is refused
  like one whose build needs a branch outside it: row 1′, its popover, `unlanded_need` of `brd`, Start Anyway or
  `--allow-unlanded` on the user's word ([Declared Needs](../../openspec/specs/branch/declared-needs/spec.md)). A branch built on
  the declaring one inherits the need, since one robot lands both; the fix is its unstack, so that the needed piece
  lands between them. The need is met when integration detection proves the needed branch landed into master.
- **What a piece needs stands while the needs of new tips are computed.** After a sync that moved tips, or built the
  branches on a baseline that Update Project or `brd update` beside the app moved, the session computes their landing
  needs (about 12 s on the monorepo with a commit that deletes a crate); meanwhile each branch keeps the needs before, so
  its step, its node and the counts stay and no step is patched. The master of the monorepo moves every few minutes:
  were a moved baseline to drop the answer, the table would say "Checking…" most of the day
  ([Next Step](../../openspec/specs/branch/next-step/spec.md#requirement-facts-without-an-answer-the-needs-of-tips-that-moved-stand-until-the-new-ones-come)).
  A start reads only fresh needs: every press (the slot, S, the popover, "⋯", Dry Run) waits for them, then starts or
  opens the popover with the new need; the fix of row 1′ runs only while the fresh needs still name it; Start Anyway
  lifts only the refusals it showed and accepts only the confirmations it showed (a newer one, a robot it would cancel
  now, opens the popover), and waits and decides as a click does (one settle, `settleStart` of
  `src/hooks/useSafePush.ts`). A press waits in the repository it was pressed in: once another one opens it starts
  nothing and says so ("… is no longer the open repository"), also when the first one shows again before its plan
  came. A whole stack takes the needs of its branches outside it, those of its unit in the plan
  (`landing_edges::whole_stack_refusals`, its edges lifted to its root): its step says "Needs stills-codec" or "Lands
  after stills-codec" where a branch's would, so the row of its root, the overview and the Plan never show a ready
  "Safe Push · 3" its start then refuses. That need shows once: a branch built on the root whose every need is an edge
  of the unit says "Lands with whole stack", a quiet state whose press shows the whole stack, never a second yellow slot
  of the same need (`StepKind::LandsWith`). Its start reads them fresh, and while the needs of new tips are computed the
  start of a whole stack and `brd land` run the gate of what they land themselves. A move of the baseline, a merged Safe Push, a new or restacked branch and a need of a branch gone wait
  as for the first answer ("Checking…").
  - *Rationale:* every step waited after every sync, a flicker of 131 rows for an answer that is almost always the
    same; what must not act on a stale answer is the press, so the wait lives in the decision of the start, never in
    the step.
- **Where it opens.** Every surface of a branch (its slot, "⋯", S, the preview, the review window) asks the branch's
  own start; its popover opens at its own row's slot. The header of a stack island asks the start of the whole stack
  (below); of a straight chain, which has no stack branch, the start of its last branch, its popover at the header's
  slot (`SafePushPlacement` `stack-header`), also while the island is collapsed; its holds and its running start stay
  the branch's. One function decides where a start shows (`startPlaceOf` of `src/stores/safe-push.ts`): the click, Start
  Anyway and the popover a fix of what the start needs opens instead of running.
- **bd.** `brd safe-push <branch>` lands the same piece: no refusal and no flag (the old `stack_not_landed` and
  `--land-stack` are gone, the flag is accepted and ignored), the ancestors with work for the remote pushed first, the
  robot started on the branch's virtual branch. Its start is the run of the app's start (`operations::land_execute`,
  [Push and land](git-operations.md#push-and-land)): the same plan, the same effects in the same order (the retargets,
  the cancel of the Safe Push it replaces, the push, the start), the same witness of the refs before the first effect;
  only where the facts live differs (the one-shot session of the command, the session of the app's window). `lands` names root..branch, in the start and in `--dry-run`; only
  `--dry-run` adds `alone`, the same trial build of the branch alone as the popover's second way, in the trial session of
  the dangling references, so a start runs no trial ([Agent CLI](../../openspec/specs/cli/agent-cli/spec.md#brd-safe-push)).
  The app's start and `brd safe-push` of one piece never run side by side: the operations registry of the repository
  makes the second one `busy`, naming the first ([Running Operations](operations.md)), and a start whose answer was
  lost holds the piece for both until Patronus settles it or the user forgets it.
  brd closes no pull request: the app closes those of the ancestors a merged robot landed when it sees the merge, a
  robot brd started included (`CloseLandedPullRequests`, an operation of the session of the robot's repository, D7), so
  after a brd landing they stay open while the app doesn't run, and the agent says so.
  What merged Safe Pushes landed, brd decides as the rows do (below): `brd status` names it (`landed_by`), `brd push`
  leaves a branch landed whole out (`skipped`), `brd safe-push` refuses it (`landed`), and both land only the rest of a
  piece or the whole stack.
- **The readiness.** A stacked branch is asked for its readiness now, for its own pull request. To keep the load on
  Patronus as it was, the session asks only for the subjects a surface shows (`showReviewReadiness` of the demand: a
  row on the screen, an island header, the preview, the review window) whose next step waits for it
  (`domain_policy::readiness::wanted`), and for a hidden one whose answer waits for an approval, so its approval is
  still news.

### Every pull request goes into master

The base of every pull request of a virtual branch is the baseline as the remote names it: `pullRequestBaseOf` of
`src/presenters/pull-request-url.ts`, of the baseline of the view (no branch to ask: it is the same for all), `pull_request.base` of `brd push` and the
`--create-pull-request` of `brd safe-push`. A stacked branch's pull request holds the commits of the branches it is
built on, which `Create pull request` says under its title ("Includes the commits of auth and login, which oauth is
built on: 3 branches · 12 commits", `formatPullRequestIncludes`), and its text names them under the items of its own commits ("Built on auth, then login", `pull_request_text`). A child pushed
alone (`Push oauth Only`, `brd push --alone`, a parent a running Safe Push holds) carries them: nothing waits for a parent
to be on the remote.

Pull requests opened into a parent's branch before this model, or of a parent that landed, still exist. A base under
`{prefix}/virtual/` (`PullRequestBase::Virtual` of `domain_policy::pull_request::base_of`, for the app and `brd`) is never a choice, so it is retargeted
to the baseline (`PATCH pulls/<n>`, `operations::pull_request::retarget`):

- the app, right before the push of the branch (`retargetBeforePush`, each branch of a stack push), as the first effect
  of a Safe Push start (`PlannedEffect::Retarget` of `domain_policy::land::decide`, run by the engine,
  `operations::land_execute`, before the cancel, the push and the robot, as `brd safe-push` runs it), and from the next step, row 5 "Retarget #7 to master", for any virtual base, the
  current parent's included (`domain_policy::pull_request::base_of`, the intent `Retarget` of the engine,
  [Next Step](../../openspec/specs/branch/next-step/spec.md));
- `brd push`, after the push and the lock, for the pushed branches; `brd safe-push` before its push, for the branch and
  the parents its push takes along, and a refused retarget of the branch's own pull request stops the start: Patronus
  would merge it into the old base. `--create-pull-request` takes the open pull request of the branch whatever its base
  ([Agent CLI](../../openspec/specs/cli/agent-cli/spec.md#brd-push)).

Any other base (a release branch) may be meant: the push leaves it, the next step only opens the pull request (row
5′), and the menu keeps "Retarget #7 to master". A Safe Push that counts approvals refuses it: they don't count in a
pull request into another base ("Approvals in #7 don't count: its base is release-252", `otherBase`); a start that
counts none (without review, a profile that skips the review) starts, in the app and in `brd safe-push` alike. The stack branch `{prefix}/stack/<root>` (below) is not under
`virtual/`, so no retarget touches a pull request of it or into it.

A retarget widens the diff of the pull request to what its Safe Push lands, so it may ask more code owners, and GitHub
may dismiss approvals. The push description says it before ("Retargets #8 to master: GitHub may dismiss its
approvals."), the push toast and Activity name each retarget after ("Retargeted #8 to master" / "login · it went into
auth"), and `brd` lists them as `retargeted` with `approved_by`, for the agent to tell the user.

### Safe Push when approved

Where a team turns off self-approval, every change needs an approval in its pull request, which a review bot gives
within minutes or a person once the bot asks for one. Patronus judges the approvals once, at the start of the robot
of the pull request's `/patronus merge` comment, so the user waited and came back for each start. Safe Push When
Approved takes the wait off ([Patronus](../../openspec/specs/branch/patronus/spec.md#requirement-safe-push-when-approved-safe-push-marks-the-pull-request-for-the-groups-the-user-named)):

- **One press.** Where every group whose approval Patronus names missing is one the user named
  (`branchdeck.autoSafePushGroups`, Settings → Landing), Safe Push pushes, opens the pull request (or takes the open
  one) and marks it instead of a start (`domain_policy::land::decide`, row 7″); the row waits (row 10″). Another
  team's approval stays the user's call: rows 7 to 10, and "⋯ › Patronus › Safe Push When Approved" marks it anyway;
  its toast offers "Always for <group>" (`domain_policy::armed::always_for`), which names the groups it waits for.
  Settings → Landing offers the groups Patronus names for the branches of the open sessions
  (`Sessions::review_groups`), each a click.
  - *Rationale:* the groups are the user's word, never detected: the pre-check of Patronus names the groups but not
    the GitHub logins of their members, and Branch Deck doesn't know the user's Space name. So the app offers the words
    where the user meets them (the toast of the opt-in, the groups Patronus named), and the user picks them: a group
    typed by hand failed silently (2026-12-07: typing taken back by Escape, the key the footer names, left the field
    empty).
- **The mark is in the pull request.** Its body starts with a line the reviewers read and an HTML comment with the
  scope (`domain_policy::armed`): `brd`, another clone and the app after a restart read it from the listing; Cancel
  takes it out.
  - *Rationale:* a store of its own would be a second truth, as for a review after landing.
- **The approval starts it.** After each answer of the facts the session of the app decides the marked pull requests
  whose approval of the head is newer than the last Safe Push of their subject (`operations::armed`), as a start by the
  approval (`Land::by_approval`), and runs one whose plan asks nothing of the user, as a click does. Each approval starts
  once in a process; the robot it started makes it old. A robot that failed for approvals Patronus didn't count waits
  for the next approval. While a pull request is marked, the pull requests are listed a minute after the last list
  (`refresh::armed_list_due`), not by the five-minute poll of the review requests: a review bot approves within minutes.
  - *Rationale:* Patronus judges the approvals at the start; until its pre-check judges a pull request, the new approval
    of the head is the only sign Branch Deck has.
  - *Rationale:* not the events of GitHub (`gh event listen`, `POST /event-subscriptions` and an SSE stream of its
    `events_url`): a preview enabled per account, one subscription per pull request that expires in a day, a limited
    number per account, and a stream held open for each; a list a minute is one GraphQL call that serves every marked
    pull request, and a start by an approval waits at most a minute of a wait that the bot's answer measures in minutes.
- **A bot that asks for a person.** A review bot is a bot that reviewed a pull request of the listing; its newest comment
  after the head and the newest approval asks for a person (`PullRequest::bot_verdict`, row 9″): Request Review…
  naming the bot, a toast with Open Verdict once per comment, the mark kept.
  - *Rationale:* no word of the comment is read and no bot is named: the bot is known by what it does, it reviews.
- **Told.** A start by an approval is a toast that names whose approval it was (`NewsEvent::ArmedStarted`); a new approval
  of a head without the newest commits makes the step Push (row 10″, `ArmWait::NeedsPush`), as their push asks for
  their review.
- **Without a window.** While a session has a marked open pull request the registry keeps it watched
  (`operations::armed::keep_watched`): the approval starts the Safe Push with its window closed, while the app runs.
  The whole stack marks the pull request of its stack branch from the Safe Push of its header.
- **Many at once.** Safe Push All of Your move in the Landing overview presses the Safe Push of every unit at row 7″,
  one after another as its row would, with one toast of the pull requests it marked
  ([Landing Overview](../../openspec/specs/repository/landing-overview/spec.md#requirement-overview-safe-push-all-presses-the-safe-push-of-each-unit-that-waits-for-the-users-groups)).
  `brd safe-push --when-approved` takes one branch: an agent runs it per branch, each start an operation of its own
  either way.
- **No push at the start.** The start by an approval pushes no branch that is only on an older baseline: the push would
  dismiss the approval it starts on, and the robot rebases anyway. New commits the approval didn't see wait for the
  user's push, and a robot it would cancel or start beside leaves the start to the user's press.

### Show: a review after landing

The monorepo works by ship/show/ask: ship lands without a review (`brd safe-push`), ask is the review before landing in
the pull request of the branch (`--create-pull-request`, `brd request-review`), and show lands first and is reviewed
after. A shown review is a GitHub pull request of the author that can never land
([Shown Reviews](../../openspec/specs/branch/shown-reviews/spec.md)):

- **its head** `{prefix}/review/<branch>/head` is the commit the Safe Push lands, and **its base**
  `{prefix}/review/<branch>/base` the fork point of that commit on master, never master: Patronus refuses a base no
  protected group names (`/patronus merge` of it is refused, a draft or "no checks configured"), the workflows of the
  monorepo run only on master, and its Merge button merges nothing that matters. The diff is the one of the branch, as
  the review fetch takes the merge base;
- **the record is the pull request itself**: an open pull request of the author with a head under `{prefix}/review/`.
  Nothing is kept in the config or in a ref of Branch Deck; its body records the reviewers it asks in an HTML comment
  that mentions nobody (`<!-- branch-deck show reviewers: alice -->`), so only they decide when it closes;
- **its title** is `[post-merge review] <the title of the branch>` (`domain_policy::shown::shown_title`, every opening
  through `operations::shown::shown_pull_request`), so a reviewer tells it from a pull request into master in any list
  of GitHub; a label would need write access to create it, and triage access only applies one. One opened before gets
  the prefix with the next record of its body (its open, its extend), in the same write. Nothing finds it by its title,
  and the page shows the title without the prefix, beside its badge (`listed_title`, where GitHub is read).

Its life, one robot, no gate:

1. `brd safe-push <branch> --request-review` pushes the branch, then both review branches at the commit the robot
   takes in one atomic push with empty leases (all or nothing; the same push again is `[up to date]`), then opens the
   draft between them (a Space origin: after the mirror copied them), then starts the robot through the API. A draft
   asks nobody: Your Turn lists `draft:false` only. A start that failed leaves the draft, which the next start with
   `--request-review` takes (the creation finds the open pull request of its head), and `brd close-review
   --allow-unapproved` closes. A branch with an open pull request starts from its comment: an AI or a human reviewed it
   there before landing, and the review after landing follows (a draft or another base refuses the start as any start
   from the comment). Refused: what lands more than the branch (a fix of a parent would land outside the review), a
   whole stack, a repository without Patronus, a change Patronus requires the code owners' approval of
   (`approvals_required`: ask), nobody to ask.
   **A mark ahead of time** (Request Review After Landing…, `brd request-review <branch> --after-landing` before it
   landed, `Intent::MarkShownReview`) opens the draft without a start, so a branch whose landing comes later (a
   safe-merge from its pull request, a Safe Push of a child or of the whole stack) is not lost for the review after it:
   its branches at the tip of the branch and its fork point, its body recording the reviewers. It is refused as the
   start with the review is, but for what refuses the robot, which starts later, and for the approvals first while its
   pull request is open (they come there before the landing). Every Safe Push that lands a marked branch (its own, a
   child's, the whole stack's) pushes the head of its review to the commit it lands before the start; its Safe Push and
   Request Review… with other reviewers records them; Cancel Review After Landing… closes the draft with its branches.
2. Once something landed the branch since the draft opened (`NewsEvent::ShownReviewLanded`, `brd request-review
   <branch> --after-landing`; `domain_policy::shown::landed_head`), the review opens: its branches move to what landed
   and its fork point, each leased on what the remote has, it is marked ready for review, and the reviewers its body
   records are asked. What landed it is, in this order: a merged Safe Push of the branch (also one someone else
   started from its pull request: the robots of a branch with a draft are read whatever the baseline has of it), the
   commit it took (a restart may have taken a newer one); the pull request of the branch merged into the target, once
   the baseline has the branch whole, its head; the baseline that has the branch whole by content, the tip of the branch
   (its virtual branch, else its remote branch). Each counts only if not older than the draft (`createdAt`): a robot or a
   pull request of an earlier branch of the name opens nothing. The merged pull request of the branch is named in its
   body ("Reviewed before landing in #7"), so what was said there before landing stays in reach. A branch that landed
   without one gets it now, ready, on what landed (the row of a landed branch, the row of the Landed island of one that
   left the table, `landed:<name>` of the actions, `brd request-review --after-landing`).
3. The author's move: changes requested by a reviewer it asked are the "Returned to you" line of Your Turn, also of a
   branch that left the table; the row of the branch marks the review (`RowFact::Shown`) beside its landing, never in
   its place.
4. A fix goes into the same review. It is a commit `(<branch>) …` or of the same issue key, which groups into the
   branch again and lands by its own ordinary Safe Push onto the new master: one robot, no gate, no flag. While its
   robot runs, and once it merged until the review took it, the review waits for the fix (`ShownState::Extending`):
   nobody's move, nothing closes it. Once it merged (`NewsEvent::ShownReviewFixLanded`, `brd request-review
   <branch>`), the review takes it (`Intent::ExtendShownReview`): the commits the robot landed (its source revision
   past the target, what it tested) are pre-filtered against `base..head` by ancestry, identity (`CommitKey`), and
   patch id so commits already on the review head are never replayed or reverted, then only the surviving commits are
   replayed onto the head the remote has and pushed leased on it, signed per `commit.gpgsign`; once GitHub shows the
   new head (a mirror copies it a moment later) its reviewers are asked again, and the record of the body names the
   initial reviewed head (preserved on the first extend so moving `head` never forgets it) and the source revision of
   the fix last (`<!-- branch-deck show landed: … -->`). The record is what says the fix was taken: until it, the
   review waits for the fix, so an approval of the old head never closes it, and a run that stopped between the steps
   is due again and adds nothing twice: pre-filtering skips commits already on `base..head` before `git replay` runs.
   A commit of a fix that conflicts on the commits of the review (master changed their lines after the landing, and
   the fix is of that change) takes the files git cannot merge as master has them after the fix (the commit that
   landed it, by the author, the author time and the subject): the review shows the fix whole, and its diff shows what
   master changed in those files since the review too, which a comment says ("Landed a follow-up as <sha>; `auth.rs`
   also shows what master changed in it after this review: <the robot page>"). A fix whose commit master has under no
   identity of its own (an autosquash folded it, a reword renamed it) leaves the head as it was, and a comment names
   it ("Landed a follow-up as <sha>; it does not apply on this review's commits: <the robot page>"); the fixes after
   it apply all the same. Each comment is posted only when no comment has it, and the record names every fix the
   extend tried, so a fix that doesn't apply is not tried again.
5. Once every reviewer it asked approved, by the latest review of each (GitHub's `reviewDecision` approves after the
   first approval and counts a bot that requests changes; a bot and someone not asked count for nothing), it closes
   (`NewsEvent::ShownReviewApproved`, `brd close-review`) with a comment that names who approved it, and its branches
   are deleted: the ones the remote has, each leased on what it has (a leased delete of a gone ref is
   `[rejected] (stale info)`, which fails an atomic push whole).
6. One closed on GitHub, not by Branch Deck, leaves its branches: the listing asks the closed shown reviews of the last
   7 days too, at the open of the session and once an hour, and an hour after the close, while no open shown review of
   the branch is listed, the branches the remote still has at the tips of its pull request are deleted
   (`NewsEvent::ShownReviewClosedElsewhere`, `Intent::DeleteClosedShownReview`, `brd close-review`); a branch a newer
   review of the branch took since stays. A review open again without its base gets its branches pushed by its open.

The session tells each of these once; a run of one that failed is told again at the next answer of the listing or the
robots, three times per session at most, never at once. A draft whose robot is older than the 7 days of the listing
opens when the fetched baseline has its branch whole by content and no robot of it is listed: on the head it has, the
commit of the start.

The reviewers, unless `--reviewer` names them: the owner groups of the changed paths by the `OWNERSHIP` files of the
target (the groups Patronus resolves), their reviewers and members from the CodeOwners service with the Space token of
Patronus, one of each group from its reviewers when it names any, available, not passed by the rotation, with a GitHub
login, never the author (`domain_policy::shown::show_candidates`). The pre-check of Patronus names no group of a change
that needs no approval, so it can't name them.

A reviewer tells a shown review by its base (`domain_policy::shown::is_shown`, any prefix; `ReviewRequest.shown`,
set where the request is read): its Safe Push is never offered (`ActionBlocker::Shown`), Approve and merge
(`SubmitReview { then_land }`) is refused, its row in Your Turn and Reviews and the review window carry the badge
"Shown", and the review window says "Already in master: your review does not block landing; the review closes when every requested reviewer approves".

In the app the start is **Safe Push and Request Review…** ("Patronus ›" of the branch menu, the command palette, and the
popover of the Safe Push of the branch, which offers it beside its start): its popover is the Safe Push popover with a
picker of the reviewers, which starts with the code owners Rust chose (`get_show_reviewers`: the same groups, lookups and
choice as `brd`, the Space token of the Safe Push CLI read as the Patronus client reads it); the user removes one or adds
any GitHub login of the repository, and the start plans `Land::request_review` with them (none refuses it,
`no_reviewer`). Rust offers it where the start would be taken (`ActionId::SafePushRequestReview`, refused as
`land::show_blockers` refuses: its review after landing open already, a pull request of the branch, more than the
branch, approvals before landing, then the reasons of the Safe Push); a draft whose robot failed is started again from
it, an open review is not (`show_review_open`: its fix lands by the plain Safe Push). A branch whose review is the shown
one offers **Request Review…** (more reviewers asked and recorded, `Intent::OpenShownReview { reviewers }`; of a draft
only recorded, its open asks them) and **Close Review…** (a confirmation that says what it closes without, then
`CloseShownReview { allow_unapproved: true }`) in place of the request of a pull request, in every surface of its menu.

D5 holds for it too: the reviewers see exactly what landed, as its head is the commit the robot took, pushed before
the review opens, and a fix is added only once its own robot landed it. The branches of the review are no input of a
sync (`BranchKind::Review`), so a push of them changes nothing a sync reads.

### The stack branch

The whole stack of a stack that forks is one more virtual branch, `{prefix}/stack/<root>`, which every sync builds
beside the branches ([Whole Stack](../../openspec/specs/branch/whole-stack/spec.md), "Stack branch" in
[Git Operations](git-operations.md)):

- **What it holds.** The original commits of every branch of the stack, in the order of the checked out branch's
  history, on the base of the sync: a flat virtual branch of those commits. Not the main line first and the side
  branches after: a new commit on a side branch would rewrite all of it, and an order the local history doesn't have
  can conflict where nothing conflicts locally. Patronus rebases the source with `REBASE_AUTOSQUASH` anyway, so the
  main line gains nothing from keeping its ids.
- **Only for a stack that forks.** A straight chain has none: its leaf is the whole stack, and its Safe Push lands it.
- **By the declared parent.** The stack of a branch is the one the user declared (the `(parent/child)` prefix, the
  stored stack parent), not the base its build took: a branch built on the baseline while its declared parent is
  blocked or has no commits is still of its parent's stack. So the whole stack of a branch is the stack of its root by
  declared parent: the stack branch of the root while the stack forks, else the straight chain from the root, landed
  by its last branch that is not parked (`domain_policy::stack::whole_stack_of`, the `wholeStack` of the root's
  structure in the view; `brd safe-push --whole-stack` and `brd robot --whole-stack` read the same). Before, the page
  took the effective base first and `brd` the parent of the block, so the two named different stacks for one branch.
- **A parked member.** A branch the user parked ([Parked Branches](../../openspec/specs/branch/parked-branches/spec.md)) lands
  nothing until it is unparked, and neither does a branch built on it, which carries its commits. The stack branch
  holds every member, so a stack with a parked one lands in pieces: its build stays, nothing pushes it.
- **An unapplied branch.** A branch the user unapplied ([Unapply and Reapply](../../openspec/specs/branch/unapply/spec.md)) is out
  of HEAD: it is in no stack and lands nothing; a push keeps a copy on the remote under its own name.
- **When it is landable.** Only a `Built` stack branch has the stack's commits as they are. A member that is blocked,
  conflicts or failed, a commit that conflicts in the stack branch itself, or a ref another process moved leave the
  ref as it was (`Blocked`, `Conflict`, `Stale`), and nothing pushes it.
- **Free while nothing changed.** Its build is a function of the base and the original commits, remembered by a hash
  of them (the process, the object cache): an unchanged sync runs no git for it.
- **Its life.** A stack that stops forking loses its stack branch, unless the stack branch is on the remote: its pull
  request may be open, and the user decides on it.
- **Its Safe Push.** One robot from the stack branch lands the whole stack; only the stack branch is pushed, leased,
  and the branches of the stack stay as they are on the remote. `brd safe-push <branch> --whole-stack` does it for any
  branch of the stack ([Agent CLI](../../openspec/specs/cli/agent-cli/spec.md#brd-safe-push)); a straight chain starts from its
  leaf. A stack branch that is not `Built` refuses it (`conflict` when its own commit conflicts, `stack_not_built`
  otherwise): the stack then lands in pieces. Push with Children of the root (the app's and `brd push <root>
  --with-children`) takes the stack branch along once it is on the remote or its pull request is open, and only when
  the sync built it: the pull request of the whole stack follows its branches. A stack branch on no remote and in no
  pull request is no branch to publish by itself.
- **Its pull request.** The stack branch has its own pull request into master, by its root
  (`PullRequestsResult::stack_pull_requests`), never a branch's and never retargeted. Its approvals are the ones the
  robot of the whole stack counts, so the readiness of the whole stack asks Patronus about the stack branch
  (`ReviewReadinessBranch::source`) with that pull request, and its start comments on it. Its text is written from what
  the sync read (`stack_pull_request.rs`): the stack branch's own description, else the root's title and a section
  per branch, its description or its commits.
- **The robots wait for each other.** A robot of the stack branch (`PatronusRobot::stack_root`) belongs to no
  branch, not even by its revision. It lands every branch of the stack, so a branch's Safe Push and push wait for it;
  a robot of a branch lands a part of the stack, so the whole stack's Safe Push waits for it (the `landingMember` of
  the repository view, `repository_model::patronus_view`). A robot started elsewhere on a temporary ref is matched by its tip, as a branch's is.
  A Safe Push starts beside such a robot once the user accepts it (`Confirmation::KeepsRobotRunning`: the warning of
  the popover in the app, `brd safe-push --keep-running` once the user approved): a cheap piece lands beside a long
  robot of the whole stack, or the reverse, and both robots run. The one that merges second rebases onto the first or
  fails in Patronus. Their sources differ (the stack branch, the branch), so each stays the robot of its own subject.
  The start cancels nothing and pushes no branch a robot runs on; a push of a branch the other robot only lands fails no
  robot. A restart, a push into the target and a merge on GitHub start no robot beside it and wait
  (`domain_policy::land::start_or_beside`); a robot that started after the popover is asked again, never an error.

### The whole stack in the app

The whole stack is an object of its own in the app, beside its branches, named "the whole air stack" as `brd` names it
([Whole Stack](../../openspec/specs/branch/whole-stack/spec.md#the-whole-stack-in-the-app)):

- **Its robot** (`RobotSubject` of `src/lib/patronus.ts`: a branch, or the stack of a root) is no branch's. It is
  polled, told and listed by the whole stack ("Whole air stack merged into master"), it holds every branch of the
  stack while it runs, and its rows say "lands with the whole air stack", after its merge "Landed with the whole air
  stack" until the update. Its restart works on the stack branch and
  pushes it first while its remote lacks work (the push step of `RestartRobot`, only a built one); its failure prompt lists the commits
  of every branch, matched by identity (the stack branch has no mapping notes).
- **Its pull request** comes from "Create Pull Request of the Stack…" (the dialog of the stack branch, its text from
  `stack_pull_request_text`, the code owners Patronus names for the stack branch asked to review, the stack branch
  pushed alone on Create, the push step of its intent) and opens from "Open Pull Request #12".
- **One list of its actions** (`getWholeStackMenuItems`, `src/hooks/useWholeStackActions.ts`) renders in the "⋯" of the
  island and under "Stack › Whole Stack" in the menu of every branch of the stack, so a small stack without an island has them
  too, and the root's preview: its Safe Push and Dry Run, the pull request, Push with Children, "Review Whole Stack" (the
  review window of the stack branch) and the actions of its robot; the root's menu leads with the Safe Push, as its slot,
  and its "Stack › Whole Stack" has the rest.
- **Its Safe Push** is one more subject of the decision of a start (`domain_policy::land::decide`), its subject the key
  `stack:<root>`: the stack branch, the robot of the whole stack, its pull request, its readiness
  (`ReviewReadinessBranch::source`). The header of its island shows its next step ("Safe Push · 7", the same table as a
  branch's, [Next Step](../../openspec/specs/branch/next-step/spec.md#the-whole-stack)); its slot, its "⋯" and S on the header
  open its popover at the header. Without an island the whole stack has no row of its own, so the row of its root hosts
  it (`NextStepView::hosted`, Rust's, by the rule of the unit of the plan, `lands_as_whole_stack`): its slot
  shows "Safe Push · 4" as the landing overview and the Plan say it of the unit, S and the first item of its "⋯" start
  the whole stack, its popover at the root's row, its node and Status cell are the whole stack's unless something of
  the root itself decides them, and the root's own start, which lands the root alone, is "Safe Push Root Only" of its
  "⋯". The root of an island hosts it too, but leaves its slot to the header right above it, as it leaves Push with
  Children, and keeps its own node and Status cell, which the header shows of the whole stack (the view sends both,
  the page knows the islands); a straight chain needs no host, its last branch's Safe Push being its whole stack, and a stack with a parked
  branch lands in pieces, its root's row its own. "Land the whole stack: Safe Push Whole Stack" in the popover of a
  piece (the root's own, any branch of a stack that forks) opens it too: the piece and the whole stack are the two ways,
  side by side. Its readiness is asked while the header or the root's
  row shows, so the menus of a small stack know its missing approvals before a click. The popover
  says what one robot lands, the main line first and then the side branches, which only the whole stack lands ("Lands 7
  branches · 14 commits into master in one Safe Push: air, bazel, … side-fix and side-test."), and that only the stack
  branch is pushed; Enter pushes it alone (the `Push` effect of the start, the stack branch by its key `stack:<root>`)
  and starts the robot from it, or comments on its pull request. A stack branch
  the sync didn't build disables it with the reason, and the stack lands in pieces: the Safe Push of the last branch of
  its main line is offered in its place.
- **Its approvals** count only in its own pull request, as Patronus counts only those of the pull request whose comment
  started the robot. The island's header says so ("Approvals count in #12, the pull request of the whole stack"),
  apart from the pull requests of the branches; a branch without a pull request of its own points to it ("In #12")
  while its approvals are missing; the popover of a piece says that the approvals of #12 don't count for it; and an
  approval in it is news with "Safe Push Whole Stack".
- **Closing by content.** After a merge, the open pull requests of the branches the robot landed (the ancestors of a
  piece, every branch of the whole stack, its own branch's when it started through the API beside it) are closed, but only those that hold nothing the branch lacks: the head is the
  branch's tip, or the remote branch has no commit the branch lacks. A head compared by hash alone left a pull request
  of a branch the sync had only rebuilt on a newer baseline open, though all of it landed. Which branches it landed is
  one rule, in Rust for the app and `brd` (`repository_model::patronus_view`, `landedByRobot` of the repository view),
  and so is which pull requests the merge closes (`domain_policy::landed::pull_requests_to_close`: the session of the
  app tells them with the news of the merge and closes them when the page asks, `CloseLandedPullRequests` in
  `operations::close`, each with the comment Rust words and holding the state of its pull request, in the robot's
  repository whichever one the main window shows by then; `brd robot` lists them as `closes` and closes none): a piece's ancestors while the robot ran on a commit its branch has (its tip, the
  same commits rebuilt, or one the branch built new commits on since: the copies below are the same objects, so the
  ancestors are as it took them), the whole stack's branches while it ran on the stack branch as it is; after a change
  below its commit, by content (below): the merge toast waits for that answer (the view the session derives after the
  answer that merged it), so the closing and the rows agree, and a branch with commits added after the landed ones keeps
  its pull request, which still shows work that did not land.
- **Closing what landed without a robot.** The same rule closes the pull requests of what a push or a merge landed
  (`Landing::Push`, `Landing::Content`). A push into the target closes those of what it landed that show an older
  version of a branch, its own too, and leaves one whose head the push put into master to GitHub, which marks it merged
  (GitHub does so when the head of a pull request is in its base: the copy of a piece has the copies below it in its
  history, a stack branch copies them anew); the fetched baseline and a pull request GitHub merged close every open
  pull request of what they have. The session tells such a landing once as news (`NewsEvent::Landed`,
  `repository_model::landed_closes`): a push as it ends, before its update drops the rows, and the fetch after it
  judges nothing of it again; it keeps what landed them, so the close the page asks (`LandingKey::Told`) words its
  comment after the rows are gone ("Landed in master as 4a64f53 with the push of user/virtual/login, which is built on
  this branch."), and Activity says each. `brd land` lists them as `closes` and closes none.
  - *Rationale:* closing a pull request GitHub is about to mark merged would turn its merge into a close; a head left
    out of the push is never merged by GitHub, and its pull request shows only work that landed.
- **Landed rows until the update.** The merge toast is gone in seconds, and the update that archives the branches may
  come hours later. Until then the rows of the branches a merged robot landed say who landed them ("Landed with
  oauth", "Landed with the whole air stack"; the branch it ran on keeps "Merged"), and offer no Safe Push, no Dry Run,
  no restart of a robot, no new pull request and no push: their commits are in master, a second robot or a push would
  land nothing (`useLandedBy` of Rust's `landedStates`, row 1 of the next step, a `landed` push hold, also of the robot's own branch). It is a
  state of the robots and the branches, not of the merge event, so a robot first seen merged (after a restart, a
  landing by `brd`) says it too. A pull request GitHub merged with the commits the branch has lands it as well, though
  no robot of the app merged it: what landed a subject is one rule for the rows and `brd safe-push`
  (`domain_policy::landed::landed_state`: the fetched baseline first, then the merged Safe Pushes, then the merged pull
  request whose head is the branch's tip or a remote branch without commits it lacks; `RepositoryView.landedStates`). A branch built on
  a landed one lands without it ("Safe Push" where it said "Safe Push · 2"), and pushes without it: a landed branch is
  only left out of Push with Children and of a Push Up to Here, unlike a running robot, which holds every push of its
  stack. A landed commit offers no Push Up to Here on any surface, as a commit the remote has (the view's
  `BranchPush.upTo.commits`: no push arrow and no item in the menu of the commit). Once every branch of
  a stack landed, its stack branch is held too: it carries only commits that are in master, so Push with Children, the
  island's push, the push of the stack branch alone and `brd push <root> --with-children` leave it and say who landed the stack ("Landed in
  master with deploy and side-test: nothing of it is left to push", `domain_policy::holds::stack_branch_hold`), and a
  failed robot of the whole stack restarts no more (`domain_policy::land::restart_refusal`).
- **Landed by content.** A change below the commit the robot took (a new commit or an amend of a branch it is built
  on, a reword; for the whole stack any change of a branch of it, which rebuilds the stack branch) makes new copies, so
  the hashes no longer tell. Then the content does: the commits the robot tested against each branch as the table has
  it (`robot_landings_of_grouped`, `crates/sync-core/src/robot_landing.rs`, asked by the Patronus view that the session
  derives for the app and `brd` for itself, [Session facts](git-operations.md#session-facts)), the same
  comparison as the robot commit map of a failure prompt (the same commit, a patch-equivalent copy, or a copy with the
  same changes on a newer base). A branch whose oldest commits the robot tested landed, and commits added after them
  are the only work left of it ("Landed with oauth · 1 commit after it"): its push and its Safe Push send those. An
  amend of a landed commit, or a commit inserted below one, leaves the branch not landed: what landed is not what it
  is, and only the fetch tells ("Landed in origin/master"). The app asks when the robots, the remote facts or what
  a sync read changed, never for a sync of the same inputs, so an unchanged table costs nothing. The same content decides what a running robot holds
  (`robot_spans`): only the branches whose commits its commit has, so a parent a restack placed below its branch after
  the start pushes and lands on its own, and the pieces stay as small as the stacks cut them.
- **A merged robot lands only what it took.** A branch keeps its name across Safe Pushes: after a merge the user adds
  commits to it, and the update archives the landed ones. The robot of the row is then a past fact, and the row is the
  one of new work: a merged robot is the branch's as it is only by the hashes (the branch at its commit, its remote
  branch there with what the branch has) or by what the view says it landed by content, never by its name alone. No
  remote status yet (the first view of a session, `brd status`, which reads none), Patronus still pending or a failed
  sync prove nothing either way, so they leave a branch at another tip not landed, and so does a robot whose commit
  Patronus didn't name (`domain_policy::next_step::slot`; a failed robot keeps its slot until a remote status tells,
  as a restart pushes the change first anyway). The step names that robot (`NextStep.earlierRobot`: the verdict of
  the facts there are, also while Patronus is pending), and the preview and the landing overview keep it with the dot
  and "the merge didn't land the newest commits" ("Patronus named no commit of this merge, so it may not have…" of one
  without a commit): the page words the verdict, it never decides it. The row, the hover of a node and the title bar of
  the review window show only a running robot or one of the subject as it is, whose dot the remote status measures as
  Rust does.
  - *Rationale:* a fact of an earlier state taken for the state of the branch disabled the Safe Push of new commits:
    "landed: nothing of it is left to land" of a branch whose two commits neither master nor the remote had.
- **A view of another table.** The view of the robots is one function over the table, the remote branches and the
  robots (`patronus_view::view_of`), by the hashes and what the content of the robots' commits told (`ContentMemo`, by
  robot and by the commits it covered; the frame keeps the answers the view of its table reads, and the first derivation
  after a start asks them again under the rules of the binary). A derivation asks git first what the memo lacks, then
  makes the view, and fails when git fails (`Stale` with why); whenever the robots, the table or the remote branches change before the derivation of
  them answers, or after it failed, the session makes the view of them again with what the memo has
  (`facts::PatronusFact::publish`, `Stale` until the derivation answers). So the view the session shows is of the
  robots and the table as they are: a robot started since holds its branch and its stack branch, one that ended since
  refuses no start and offers its restart, a branch added since lands with the robot of the branch it is built on. Only
  what the content told can be of another state: a merged robot the memo has no answer of for the branches as they are
  landed what its latest answer says, of the branches as they were (the hashes told or the content: a commit added
  since, or the same changes under new ids: a reword, a squash or a move of an older commit rewrites every commit above
  it, landed branches included; an update rebuilds the copies); a running one lands what the stack as it is now says.
  A view knows a branch while each of its commits is one the view says landed or names after it
  (`LandedByView::knows`); of a branch it doesn't know, what it says is of other commits, so Patronus is pending for the
  branch, for every branch built on it but one the view knows landed whole (what the view says of them reads what it
  says of it) and for a whole stack of it until the derivation of it answers: row 0, no start, not landed, nothing a
  start, the count of a Safe Push, Push with Children, Push Up to Here or the closes of a merge read of it. No push of it
  is held as landed: `derive::hold_now` reads the hold of that view against the branch as its row has it now (the hold
  while its robot holds pushes, a hold of what landed while its robot merged and every commit of the branch landed,
  `landed_whole_now`), and `derive::stack_hold_now` is the function the view decides the hold of a stack branch by,
  over the facts of its caller as they are (a member parked now, every member landed whole as it is, its own robot
  while it runs, a stack branch the sync did not build): the push of its row, Push Stack, Push with Children, the push
  of the stack branch alone, the push of the pull request of the whole stack, the push an action needs (`ActionPush::stop`,
  `BranchPush::action_blocker`), the start and its push alike. Once the derivation of the view of this table failed,
  such a branch says that failure ("Refresh Patronus", `PatronusStanding::of_unknown`) instead of a wait. What is left
  of a whole stack is read of the table as it is (`stack_rest`), and so is "landed whole" of a branch the view knows:
  every commit it has one that landed (`is_whole_of`). The page never reads what the view says landed or holds: what
  landed a branch is Rust's `landedStates`, what holds its push (of a whole stack: its own robot) the step view's
  `hold`, why the push an action needs can't be made `BranchPush.actionBlocker`, the count of a Safe Push its step's
  `lands`, what is left of a whole stack the step's `rest` (`NextStepView.rest`), what a merge landed the news of the
  merge (`NewsEvent::RobotMerged::landed`). What only Rust reads of the view never goes on the wire (`#[serde(skip)]`:
  `landedBy`, `landedByRobot`, the hold of a branch and of a stack branch, `StackLanding.rest`): not in the view, its
  patches or the mirror of the IDE, so the types the page gets lack them and a read is a type error; the frame of the
  session keeps them beside the wire (`warm_start::KeptPatronus`). `pnpm lint:arch` refuses a read besides
  (`view-landing-read`: `landedBy`, the `rest`, `hold` and `push` of a `landing`) and a landing rule of the page
  (`isLanded…`, `…LandingCount`).
  - *Rationale:* the window is the time the view of the new table takes to derive, seconds after a sync rebuilt the
    copies (its content walk runs git), and at a warm start the whole time until Patronus answers about the robots,
    as no view is derived while the robots are those of the cached frame (`begin_patronus`). In it a view of the
    robots before held nothing of a Safe Push started since (`brd safe-push`, `brd land`) and refused a start by a
    robot that ended; only the content needs git, so the rest is made again at once. Of the content, the stale answer
    either offered a Safe Push of a branch that landed by content or said a branch with new work landed; pending is the
    one answer that is never wrong.
- **What is left of the whole stack.** Its stack branch carries every commit of the stack, the landed ones too, and
  Patronus finds those in the target. So after a piece landed its main line, the Safe Push of the whole stack lands the
  rest and says only the rest ("Lands 1 branch · 1 commit into master in one Safe Push: session; auth, login and oauth
  landed with oauth", `NextStepView.rest`, `whole_stack_rest`); once every branch of it landed, nothing is left, and it says who landed them
  ("Landed in master with oauth and the whole auth stack").
- **A pull request that no longer matches.** The pull request of the whole stack shows the stack as it was. A Safe
  Push of a piece that lands the root, or a stack that no longer forks, leaves it showing a stack that is no more. It
  is never closed by itself, and its stack branch stays: the user may still want its review, or its approvals for
  another landing. The merge toast, the root's menu and preview and the island say "#12 no longer matches the air
  stack: auth landed", and "Close Pull Request #12…" asks in the root's row. Rust decides it (`stack_actions`: the close
  is offered only of an open pull request of a stack whose root a landing took, as the session knows what landed the
  root, also after a restart, or of a stack that no longer forks), and no new pull request of the whole stack is
  created while its root landed; once the root is no longer a branch (after the update that archives it) nothing in
  the app shows it.

### Landing plan

Agents cut work into logical branches, and the landing gate refuses a start once per name it misses
(`trial_check::landing_gate`). On idea-1 of 2026-11-24 one need, the stack of `air-home-watch` (with `hosted-exit`
and `claude-folds`) using five names of `acp-load-replay`, read as fifteen refusals: every row "Needs
acp-load-replay" with a restack, a hover of nine lines, "brd check lists them", while `acp-load-replay` was landing in
its own robot and a start beside it would fail. The plan says that need once, as an edge, and says what it waits for
([Landing Plan](../../openspec/specs/branch/landing-plan/spec.md)).

- **Edges.** `domain_policy::landing_edges` merges the refusals of a start into edges `from → needed`: one per branch
  they need and kind, the names and the files their evidence. Of every branch the edge is lifted to the root of its
  stack, so a stack has one edge where its branches had a refusal per name each; a need of a branch of the same stack
  is dropped, as the whole stack lands both. The kinds: `build` (a missing declaration, a dangling reference), the only
  one that may ever land in one robot with what it needs; `declared` and `companion` (`brd need`), never, since the
  need is what keeps them apart; a lost binding is no edge, no branch helps it, only its own commit.
- **States.** An edge waits while a running Safe Push lands the branch it needs (`Waits`, the refusal names it:
  `landing_in`, of a dangling reference too), restarts first while the row of that branch offers the restart of its
  failed robot itself (`NeededFailed`), is a cycle while that
  branch is built on what lands (`Cycle`: the start of the branch built on both or of the whole stack, never the move
  of a commit between the pieces of an agent), groups an unassigned commit (`Unassigned`, the only move), else is
  `Open`. `LandingFix::for_need` decides the fix the same way for the gate and for a copy to
  regenerate.
- **One decision of a restart.** An edge once decided "restart it first" by the status of the robot, while the row of
  that branch decided by rows 2 and 3 of its next step and the robot's own action by the approvals its step waits for:
  on idea-1 `air-unused-cleanup` offered "Restart air-agent-stores-rust", whose robot had failed for approvals and
  whose row said "Create Pull Request…", and the click was refused. Now the step of a branch is the one decision
  (`next_step::offered_restart`): `next_steps` decides the step of each branch with a failed robot first, as its row
  does (rows 2 and 3 read no edge, any need is row 1′), and an edge, the landing plan, `brd plan` and "Restart after"
  read it. An edge whose branch its row offers no restart of (not built, approvals missing, an ancestor landing) is
  `Open`: "Needs air-agent-stores-rust", whose start says what holds it. `repository_model::restart_check` keeps it so:
  the derive tests and the scenario table assert that every restart a row or an edge offers is enabled in the actions
  of its robot.
- **A wait is a state.** A start whose every edge waits is `StepKind::AfterLanding`: the Status cell says "Lands after
  acp-load-replay" (its own failed robot "Restart after acp-load-replay"), the slot is empty, the node waits; the
  popover of its Safe Push offers Start Anyway only in its "⋯". Another need names its first edge in one sentence
  ("Uses 5 names of acp-load-replay in acp_load_replay.rs (Effect, Input +3)") and runs its fix. On idea-1 the
  fifteen yellow needs became one quiet status of the stack.
- **After the merge.** The toast of the merge of the robot a start waited for offers that start ("Start flow") once its
  Update Project landed the merge, in place; nothing starts by itself, as a declared order never starts by itself
  either. The subject is noted from the view while the robot runs (`noteWaitingStarts`): by the time the merge is
  told, its dependent's step already says ready. The press waits for that step to be decided again: right after the
  update its needs are computed for the new tips, and a click then would only say "Checking what flow needs to land…".
- **The plan is a fact.** `domain_policy::landing_plan` makes the plan of the session from the edges of every row
  (`repository_model::derive::landing_plan_of`), the same for the app and `brd plan`. Its **units** are what lands in
  one move: a root by declared parent with the branches stacked on it that are not parked, the node of its whole stack
  (its stack branch while it forks, else the last branch of its chain; its root's own while it holds a parked branch);
  the Landing overview reads them (`RepositoryView::landing_units`, keyed, so the node of one unit that changes sends
  that unit alone), no rule of them is left in the page. The edges lift to the root of each unit, and the **waves**
  are their topological order: "Landing now" (the robots run), "Next" (nothing they need is on the way), then "After …"
  one wave after the deepest unit each needs; the parked branches apart. While the needs are computed the plan is
  stale, and nothing is offered.
- **Land Together, with its price.** Two units may land in one robot only along an edge of the build that nothing
  lands (`EdgeKind::Build`, `EdgeState::Open`), never with a unit that lands, failed or needs a fix, never of a declared
  need, never between independent units: merging what needs nothing of each other only couples two verdicts. The
  action is the existing directional restack of the root of the unit that waits onto the branch it needs
  (`RewriteIntent::Restack` naming the refusal it fixes, run on fresh needs only, one undo), never Stack Together, which
  orders by the age of the commits; "Land Together · Safe Push Whole Stack" when the stack they make forks. A branch has
  one parent, so a unit with several open edges is offered one at a time. The price is said as risks, not as one
  number: one robot instead of two, the checks of Patronus (the same, those only one of them starts, or unknown), a
  failure that holds both, the pull request whose approvals count (of the whole stack while it forks), the code owners
  of the unit it needs that the other lacks, and off Patronus the pull requests that become one stack of GitHub. The
  checks come from the footprint of each branch ([Landing footprint](git-operations.md#landing-footprint)): a check
  runs once any path starts it, so the checks of two in one robot are the union of theirs, a pure function of the
  footprints (`checks_price`). On idea-1 every path of `plugins/editor/**` starts the same seven required checks, so two
  pieces of the editor plugin land together at the price of a robot and a shared verdict, while `ci-pack-cache` adds the
  checks of the build.
- **One builder of the actions.** What the user does of an edge comes from one builder
  (`domain_policy::actions::edge_actions`) for the slot of the row, its "⋯" and the Safe Push popover: nothing while it
  waits, "Restart acp-load-replay" of the failed robot of the branch it needs, "Group 1a2b3c4d into claude-folds", the
  start of what lands a cycle, Land Together and the landing of agent-id first. The popover says the refusal in a short detail
  (the commits by short hash and the use by file and line, their whole words on hover, no sentence that repeats a
  button); `brd` keeps the whole sentence of the gate.
- **A start has one place.** A row offers the start of its own subject only. The rows of a branch built on what lands
  once offered "Safe Push acp", the start of the branch that lands both, and none of them knew whether acp could start:
  its code owners had not approved, so each click ended in a refusal, on three rows at once. The row says a state now,
  "Lands with acp" (`StepKind::LandsWith`), and goes to the row of acp, whose own step is the truth about its start; the
  popover, "⋯" and the Plan show `Start` and `LandFirst` as "Show acp" too. `foreign_starts` checks it in every case of
  the scenario table. Asking the step of acp from the other rows would have kept three copies of one button. A cycle
  beside another need is never the step: acp needs that branch too.
- **The picture.** Landing is where work goes into master: its plan ahead (Plan, the first section) and its
  statistics back. The plan of a row is one edge; the Plan of Landing shows the whole way at once: the waves as columns
  from left to right, each unit a card (its node, the time of its robot, its size, the required checks it starts), each
  edge between two units a curve with its evidence on hover, each offer of Land Together a dashed frame around the pair
  with its price and the buttons of its edge, so nobody lands two pieces in one robot blind (the Safe Push popover says
  the same price under its Land Together). The page lays it out (`layoutPlan`: a chain of needs on one row, as the lanes
  of the stack graph keep a chain on one lane, so a curve crosses no card; a pair on one row, its frame below) and words
  it; what is a unit, an edge, a wave, an offer, a price or an action stays Rust's. "Lands after acp-load-replay" opens
  the Plan at its edge; a card shows its row, where the actions and the commits are. Landing used to be only a look
  back, its non-goal "no live view of the running robots": the robots stay in the landing overview at their rows, and
  the Plan is no second list of the rows either, it shows what no row can: the order between the pieces and the price
  of joining two. A press of Land Together in the Plan keeps the Plan, which follows the view. A Land Together whose
  stack forks lands from the Safe Push of the whole stack: its price says so ("1 robot instead of 2, the whole stack"),
  and the toast of its restack offers "Safe Push Whole Stack" beside Undo, as Rust offers that action
  (`safe-push` of `stack:<root>`, disabled while the stack branch is not built: `StackNotBuilt`), rather than the button
  starting it by itself: the restack and the start stay two decisions, the second seeing the stack the first made. The
  slot of the root's row then shows that start too, as for every stack that forks without an island (the row of its
  root hosts the whole stack): the row, the overview and the Plan say one thing, and the root alone is "Safe Push Root
  Only" of its "⋯".

## Alternatives Considered

- **Stacked pull requests into the parent's branch.** Each pull request shows only its own commits.
  - *Why not:* Patronus doesn't count their approvals and can't start from them, so every landing goes through the API
    without approvals, or waits for retargets after each parent lands. GitHub's own stacks, whose layers master's
    rules judge and whose merge lands a piece in one move, are the design of the routes without Patronus:
    [Stacks of GitHub](github-stacks.md).
- **Root first: the Safe Push of a child leads to the Safe Push of its root.** Each branch lands after the one it is
  built on, its own start a muted alternative.
  - *Why not:* one robot per branch, hours each, and each landing rebuilds the children on master and force-pushes
    them, which dismisses their approvals. The form of a child led away from the branch the user asked for.
- **The whole stack as the main line's branches first, then the side branches.** The main line's commits would keep
  the ids of its leaf's virtual branch.
  - *Why not:* a commit on a side branch moves every commit after it, and the order differs from the local history,
    so it can conflict where the user sees no conflict; Patronus rebases the source branch anyway.
- **Closing the pull request of the whole stack once a piece landed its root.** It holds commits that did not land,
  and its approvals may still matter to the user.
  - *Why not:* closing a pull request someone reviews is not the app's decision; it says why it no longer matches and
    asks.
- **Knowing an unchanged stack branch by the identities of its commits** (author, author time, subject).
  - *Why not:* an amend keeps all three, so the stack branch would keep the old content and land it. The hash of the
    commit ids covers the content too.

- **A commit-set review of Space after landing**, as the issue (#254) asked: the commits of the landing reviewed where
  they are.
  - *Why not:* the monorepo moves its reviews from Space to GitHub on 2026-12-11, Branch Deck has no client of Space,
    and Your Turn, the review window, Approve and Since Your Review work on GitHub pull requests already.
- **A pull request into master after landing**, or the virtual branch itself as the head.
  - *Why not:* a pull request into master could be merged (or Safe Pushed) again; the virtual branch is rebuilt by
    every sync and archived after the update, so the review would move under the reviewer or lose its head. The prior
    art is the issue author's own: pull requests from `<user>/review/<KEY>-head` into `-base` by hand ("Throwaway review
    of commits already on master; do not merge").
- **A force push of the head**, or a marker of the review kept by Branch Deck (git config, a ref).
  - *Why not:* a force push loses the reviews of the old commits, the head only moves forward; a store of its own is a
    second truth beside the open pull request of the author, which every session reads already.
- **A follow-up pull request per fix.**
  - *Why not:* the review of one change splits into several; the fix goes onto the head of the same pull request.
- **A fix that conflicts on the head left out**, or committed with the markers of the conflict.
  - *Why not:* left out, the review never shows the fix the reviewer asked for, only a comment about it; the markers
    are no change anyone can review. The file as master has it after the fix is what landed: the reviewer sees the fix
    whole, with what master changed in that file since, which the comment says.
- **The fix a review took kept in a marker of Branch Deck**, or told by the commits of the head alone (a patch-id or a
  subject match).
  - *Why not:* a marker is the second truth again; the commits of the head say nothing of a fix that doesn't apply,
    and a match by content misses a fix reworded or squashed by the robot. The record in the body, written last, is
    one read of the listing and survives a stop between the steps. The replay onto the head still drops what the head
    has, so a repeat adds nothing either way.
- **The commits of a fix from the landing of the table** (`robot_landings_of_grouped`).
  - *Why not:* they are the local commits as the table has them, which an update drops once they landed; the source
    revision of the robot past the target is what it tested and landed, and stays, so `brd request-review` after an
    update still finds them.

## References

- [Virtual Branches](virtual-branches.md)
- [Git Operations](git-operations.md)
- [Stacked Branches](../../openspec/specs/branch/stacked-branches/spec.md)
- [Pull Requests](../../openspec/specs/branch/pull-requests/spec.md)
- [Patronus](../../openspec/specs/branch/patronus/spec.md)
- [Whole Stack](../../openspec/specs/branch/whole-stack/spec.md)
- [Agent CLI](../../openspec/specs/cli/agent-cli/spec.md)
- [Shown Reviews](../../openspec/specs/branch/shown-reviews/spec.md)
