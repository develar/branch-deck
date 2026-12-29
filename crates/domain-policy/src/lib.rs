//! The rules of the domain that the app and `bd` decide alike, as pure functions over explicit slices of facts: no IO,
//! no runtime, no git, only the types of `domain-types` (docs/design/rust-domain-authority.md, "Индекс правил"; the
//! architecture test keeps the crate away from git, the network, tokio, Tauri and clap, and the crates of git away from
//! it: the model, the facts and the engine read the rules). One file per rule, each tested by tables of its own:
//!
//! - `admission`: how a new operation of the remote is admitted over those that run or wait (`admit`): it joins the same
//!   intent, waits behind the newest one that holds a resource it needs, runs beside the rest; busy over another process
//! - `actions`: the actions a branch, a whole stack, a robot or a pull request to review offers and whether each can run
//!   now, disabled with the reason (`branch_actions`, `stack_actions`, `robot_actions`, `review_actions`), for every
//!   surface of the app
//! - `approval_landing`: what an approval of a pull request to review counts for where Patronus merges
//!   (`approval_landing`): the Safe Push of that pull request alone, into the target; one into another base, a layer of a
//!   stack, once its base is the target
//! - `armed`: Safe Push When Approved: the mark of the body of a pull request whose new approval starts its Safe Push
//!   (`arm_mark`, `with_arm`, `arm_of`), whether Safe Push arms by itself for the groups the user named
//!   (`arms_by_default`), when a start of it is due (`approval_is_new`) and whether its plan lets it start (`fire`)
//! - `attention`: the robot that needs the user, the failed robot of a branch or a whole stack as it is that nothing else
//!   holds (`branch_attention`, `stack_attention`), which the landing overview, Attention and the Dock badge count
//! - `author_claim`: what the author says a pull request is, by a label or the conventional type of its title, from a
//!   closed list (`claim_of`), and the one case its diff proves the word wrong (`check`)
//! - `declared_needs`: the order of landing the user declared (`brd need`): the branch a need refuses to start, and
//!   the branch built on it, which lands in the same robot and inherits it (`declared_refusals`)
//! - `facts`: the input of the rules, the branch table as they read it (`Repository`), borrowed from the view of a
//!   session or from the grouped branches of a sync, the robots of the user by id (`Robots`) and what is known of a
//!   remote branch (`RemoteBranch`)
//! - `failure_triage`: whether a failure in a running robot wakes the agent that waits for it (`triage_test` by the
//!   history of the test on other branches and its error, `triage_build` by the problem), what the runs of others say
//!   (`history_of`)
//! - `github_stack`: the stacks of GitHub of a table on a route without Patronus: the chain of a stack that does not
//!   fork whose layers' pull requests go into their parents' branches (`chain_of`, `layer_parent`), and what brings the
//!   stack of GitHub in line with it (`stack_writes`)
//! - `holds`: what holds the push of a branch (`branch_hold`: landed, its own Safe Push, one that lands it) and of the
//!   stack branch of a whole stack (`stack_branch_hold`), the push an action can't make for the user (`push_blocker`),
//!   and what a restart of a robot does (`restart_action`)
//! - `kept`: the actions of a branch kept outside HEAD, unapplied or archived (`kept_actions`): its review, its reapply,
//!   its push under its own name, a Safe Push refused, its delete
//! - `land`: why a Safe Push or a Dry Run of a branch or a whole stack can't start (`start_refusal`: blocked, a robot on
//!   the last commit, one that lands it or a part of it, the hold of the push of a Dry Run), and a restart
//!   (`restart_refusal`); the decision of a start (`decide`: its blockers, the confirmations the user accepts, the facts
//!   it waits for and its effects, retarget, cancel, push and the start), what the table alone refuses
//!   (`table_blocker`), the confirmations `bd` accepts by a flag (`unaccepted`), the modes a profile allows
//!   (`allows_mode`) and the default profile (`default_profile`)
//! - `land_direct`: the start of a repository that lands by a push of the copy into the target (`decide_push`, the tail
//!   of `land::decide` for that route: its blockers, the confirmations of the checks of CI and of the gate of the route,
//!   the push `PushBaseline`), and the update that follows a push that landed (`update_after`)
//! - `landed`: what landed a subject (`landed_state`: the fetched baseline, merged Safe Pushes, its pull request merged
//!   with its commits, D13), what a start says of it (`landed_reason`), and the open pull requests of the branches a
//!   merged Safe Push landed whole, but the one it started from (`pull_requests_to_close`, D7)
//! - `landed_island`: when the Landed island hides what the user saw: the sighting of a window with the focus (`seen`),
//!   and the first successful sync at least 10 s after it, with that window focused, hides it (`hidden_by_sync`)
//! - `landing_route`: the route of a repository into master (`route`: a robot of Patronus, a push into the target, a
//!   merge of the pull request), named by `branchdeck.landing` or by the host, each with its gate of the write access
//!   and the rules of the target; the branch whose rules the session reads for it (`rules_target`)
//! - `landing_edges`: the landing needs as edges of the landing plan, `from → needed`: the refusals of one start merged
//!   by the branch they need with their names as evidence, each with its kind and state (`edges_of`), and of every
//!   branch lifted to the root of its stack (`landing_edges`)
//! - `landing_needs`: the running Safe Push a refusal of the landing needs names (`name_landing_robots`)
//! - `landing_node`: where a branch or a whole stack is on its way into master, the node of its row (`landing_node`)
//! - `next_step`: the next step of a branch or a whole stack, the first row of the table of the next step that matches
//!   (`next_step` over `StepFacts`), each fact of the remote as it stands (`PatronusStanding`, `Listing`, `Needs`): a
//!   fact without an answer waits, a read that failed offers what helps
//! - `move_back`: where a move back takes a commit (`way_back`: without its prefix where its key groups it, out of
//!   the issue group of its key), those of the commits of a branch (`ways_back`), and whether Ungroup of a branch moves
//!   anything back (`ungroups`)
//! - `news`: what a window tells once of two answers of a fact: a robot known running that finished
//!   (`robot_finished`), the approvals that arrived (`approval_news`), the review requests a listing adds
//!   (`review_requested`)
//! - `no_agent`: whether a queued build of a robot waits for an agent that does not exist (`has_no_agent`), and for how
//!   long before it is told (`is_stuck`)
//! - `own_facts`: the facts of a subject itself (its robot, its sync, its parent, what landed it, parked), collected
//!   once for its node and its Status cell, which pick from them by their own orders
//! - `parked`: why a branch stays local (`parked_state`: its own line, or a parked branch it is built on), and the
//!   parked member that keeps a stack branch local (`whole_stack_parked`)
//! - `push`: what keeps a branch out of a push (`kept`), what a push of several branches covers and what each of them
//!   does (`push_plan`: Push Stack, Push with Children), what a start pushes (`start_push`), Push Up to Here
//!   (`up_to_push`), the pushes of a branch the view sends (`branch_push`), the push an action that needs the
//!   branch on the remote makes first (`action_push`: a pull request, a review request) and the stack branch Push with
//!   Children of a root takes along (`stack_branch_along`)
//! - `pull_request`: where an open pull request goes (`base_of`: the target, a virtual branch it leaves for the target,
//!   another base that may be meant), the pull request a robot starts from (`start_pull_request`), and what a push does
//!   to its approvals by the rules of its base (`dismisses_approvals`)
//! - `range_reading`: the verdict of what a range leaves to read (`reading_summary`), the view of one range with the
//!   author's word checked against it (`reading_view`), the sum of the layers of a stack (`stack_summary`)
//! - `reasons`: the reasons the rules give (`domain_types::reason::Reason`), with the facts their words need
//! - `readiness`: whether a subject waits for approvals (`awaits_approval`), and which of the shown subjects the
//!   session asks the readiness of (`wanted`: those whose next step waits for it)
//! - `review`: whom Request Review… offers and `brd request-review` asks (`candidates`), what an answer of the readiness
//!   means for a start and where the approvals count, a repository only on Space read once (`review_state`), and when a
//!   Safe Push starts without them (`skips_approvals`)
//! - `reviewer_groups`: the reviewer groups of a pull request of someone else a review window shows, each approved or not
//!   and whether the user can approve for it (`reviewer_groups`)
//! - `regenerate`: the generated files the words merged that the copy of a branch or of a whole stack holds: what its
//!   Status cell says (`row_fact`, with the fix that gives the copy the commit it lacks, `fix_of`) and what its push and
//!   every start of it ask first (`confirmation`)
//! - `refresh`: when a fact of the remote is asked again: the cadence of the robots of Patronus (the list, the poll, the
//!   failing robots, the problems, the details), of the merge profiles, of the pull requests and the branch rules of
//!   GitHub, of the review readiness and of the review requests, by the reason that asks and the clock of the session
//! - `review_request_chains`: the stacks of the requests of Your Turn, a chain of requests each into the head branch of
//!   the one below as one row (`request_rows`), and the layers of the stack a review window shows (`stack_layers`)
//! - `reviews`: the sections of Reviews beside the requests by name, each open pull request the user takes part in once
//!   (`sections`), and the links that go (`gone_links`)
//! - `row_status`: the Status cell of a branch row (`row_status`): the main fact, work in flight first, and the
//!   exceptional facts it covers beside it, so none drops from the row
//! - `robot_estimate`: how long a robot usually runs (`estimate`, `estimates` of the running robots of a view): the
//!   median of the successful robots of its merge profile, else roughly of its push mode, of the listed robots and the
//!   history of finished ones, which an answer teaches (`learn`) within its limits (`prune`)
//! - `robot_match`: which robot belongs to a virtual branch and which to the whole stack of a root (`RobotIndex`,
//!   `match_table`)
//! - `shown`: the review after landing of ship/show/ask: whether a pull request is a shown review (`is_shown`), what it
//!   waits for by the latest reviews of those it asked (`review_state`), whom it asks of the owner groups (`show_candidates`)
//!   and when it closes (`close_refusal`)
//! - `stack`: the stacks of a table: the declared parent (D8), the branch a branch is built on, the ancestors by
//!   effective base, the children and the descendants, the main line, the whole stack of a branch by declared parent
//!   (`whole_stack_of`), its branches as a sentence names them and what is left of it to land (`whole_stack_rest`)
//! - `stack_approval`: Approve N Pull Requests of a stack a review window shows, the layers it approves and skips
//!   (`stack_approval`), and which of them the heads GitHub shows at the write refuse (`head_checks`)

pub mod actions;
pub mod admission;
pub mod approval_landing;
pub mod armed;
pub mod attention;
pub mod author_claim;
pub mod declared_needs;
pub mod exits;
pub mod facts;
pub mod failure_triage;
pub mod github_stack;
pub mod holds;
pub mod kept;
pub mod land;
pub mod land_direct;
pub mod landed;
pub mod landed_island;
pub mod landing_edges;
pub mod landing_needs;
pub mod landing_node;
pub mod landing_plan;
pub mod landing_route;
pub mod move_back;
pub mod news;
pub mod next_step;
pub mod no_agent;
mod own_facts;
pub mod parked;
pub mod pull_request;
pub mod push;
pub mod push_slot;
pub mod range_reading;
pub mod readiness;
pub mod reasons;
pub mod refresh;
pub mod regenerate;
pub mod review;
pub mod review_request_chains;
pub mod reviewer_groups;
pub mod reviews;
pub mod robot_estimate;
pub mod robot_match;
pub mod row_status;
pub mod shown;
pub mod stack;
pub mod stack_approval;

#[cfg(test)]
mod action_catalog_test;
#[cfg(test)]
mod actions_test;
#[cfg(test)]
mod approval_landing_test;
#[cfg(test)]
mod attention_test;
#[cfg(test)]
mod author_claim_test;
#[cfg(test)]
mod branch_name_cases_test;
#[cfg(test)]
mod catalog_test;
#[cfg(test)]
mod declared_needs_test;
#[cfg(test)]
mod failure_triage_test;
#[cfg(test)]
mod holds_test;
#[cfg(test)]
mod kept_test;
#[cfg(test)]
mod land_direct_test;
#[cfg(test)]
mod land_test;
#[cfg(test)]
mod landed_island_test;
#[cfg(test)]
mod landed_test;
#[cfg(test)]
mod landing_needs_test;
#[cfg(test)]
mod landing_node_test;
#[cfg(test)]
mod landing_route_test;
#[cfg(test)]
mod move_back_test;
#[cfg(test)]
mod news_test;
#[cfg(test)]
mod next_step_test;
#[cfg(test)]
mod no_agent_test;
#[cfg(test)]
mod parked_test;
#[cfg(test)]
mod pull_request_test;
#[cfg(test)]
mod push_slot_test;
#[cfg(test)]
mod push_test;
#[cfg(test)]
mod range_reading_test;
#[cfg(test)]
mod readiness_test;
#[cfg(test)]
mod reason_catalog_test;
#[cfg(test)]
mod refresh_test;
#[cfg(test)]
mod regenerate_test;
#[cfg(test)]
mod review_request_chains_test;
#[cfg(test)]
mod review_test;
#[cfg(test)]
mod reviewer_groups_test;
#[cfg(test)]
mod reviews_test;
#[cfg(test)]
mod robot_estimate_test;
#[cfg(test)]
mod robot_match_test;
#[cfg(test)]
mod row_status_test;
#[cfg(test)]
mod stack_approval_test;
#[cfg(test)]
mod stack_test;
