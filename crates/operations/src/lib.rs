//! The engine of the operations of a repository, of the remote and of its rewrites and updates
//! (docs/design/rust-domain-authority.md, "Планирование и исполнение операций", "Конкурентность"): an intent of the user or an agent (`domain_types::operation::Intent`) is admitted over
//! the operations that run or wait in its session, runs the effects its plan orders, and ends with an outcome its caller
//! and every window see. The app and `bd` are two adapters of it: the same intents, plans and outcomes, the same
//! admission, the same witness. It sits above the model and the facts (`repository-model`, the rules of
//! `domain-policy`) and adds no git of its own beyond the reads of its witness.
//!
//! - `registry`: the in-process registry, the one writer of the `operations` part of each session: the admission of an
//!   operation and its entry into the session as one change on the actor of the session, its step and moves, its end
//!   with the admission again of the ones that waited, in the order they came, and the requests that join it; between
//!   processes the registry file admits first (`RegistryFiles`)
//! - `registry_file`: the operations registry of a repository (`operations.json` in `$GIT_COMMON_DIR/branch-deck/`), its
//!   one writer: a record per operation of each process of the repository, `busy` while another process runs what an
//!   operation needs, the records of processes that are gone dropped, the heartbeat of the records of this process
//! - `registry_watch`: the watch of the registry and of the stamp of a repository while a window shows a session of it:
//!   the operations of the other processes in the session, a sync after a mutation of `bd` (`touch_stamp`)
//! - `journal`: the journal of the operations of a repository (`journal.jsonl` beside the registry), one entry per
//!   operation that ended, of the app and of every `bd`, and per start whose answer was lost once settled or forgotten:
//!   what it did, how it ended and what it cost; written by the registry file under its lock. Beside it the journal of
//!   the page in the app data directory (`record_page`), the read of Activity over both (`read_activity`), Clear Log
//!   (`clear`)
//! - `reconcile`: what a start whose answer was lost did, read of Patronus and GitHub, at an admission it holds back
//!   (`admit_settled`) and after a list of the robots of a session; settled, its record leaves the registry
//! - `forget`: a start whose answer was lost forgotten (`Intent::ForgetStart`, `brd operation forget`): its record leaves
//!   the registry, Patronus may still run it
//! - `engine`: the frame of every family: admitted, the body of the family runs and ends the operation with its answer;
//!   joined, the answer of the operation it joined; `prepare` and `execute` by the family of the intent; the start of
//!   the app admitted with what its plan reserves (`execute_land`); what the run of a plan asks the registry for, the
//!   app's and `bd`'s alike (`request_of`)
//! - `needs`: what the plan of an intent reads of the remote before it decides (`needs`), and what the first decision
//!   of a start waits for (`waits`)
//! - `facts`: the reads of the needs, side by side, one per fact, into the facts of the session of the operation
//!   (`fill`, a `OneShot` of `bd` today)
//! - `events`: where the caller of an operation hears its steps, the progress of its push and its outcome
//!   (`EventSink`)
//! - `issue`: the state of a YouTrack issue (Mark Fixed and its undo, the same intent)
//! - `land`: the plan of a Safe Push or a Dry Run (`prepare`): the decision of `domain_policy::land` over the facts of
//!   the session of the app, or of the one-shot session of `bd` with the reads its first decision waits for, with the
//!   profiles it offers and its fingerprint, and with what its run needs (`planned_of`)
//! - `land_execute`: the run of a start, one for the app and `bd` (`execute`): the plan prepared again, the cheap
//!   witness, the lock only for the full witness and the freeze of the push, then the retargets, the cancel, the push,
//!   the late witness and the start, each effect with its status in the outcome; `StartHost` is where its facts live;
//!   `dry_run`, what the remote would answer the push of a plan (`brd push --dry-run`)
//! - `land_session`: the `StartHost` of the app and the E2E server, the session of the repository (`SessionStart`), and
//!   what a start of theirs runs on (`session_start`)
//! - `robot_start`: the start of the robot through the API, or as a `/patronus` comment whose reply is read on the
//!   clock of the session, and the robot it started (`comment_robot`)
//! - `push`: the push of the virtual branches, one core for the app and `bd`: the lock only while the witness is read in
//!   full and its commits and leases are fixed, the network push after it (`send`, once more over a remote that moved
//!   without commits a branch lacks); the intent `Push` of a branch alone, of a stack (`domain_policy::push::push_plan`),
//!   up to a commit, of an unapplied branch and of the stack branch of a whole stack; the plans of several as one push
//!   (`push_together`, `brd push`)
//! - `robot`: the restart of a robot of the user, with its push first while the branch has work the remote lacks, run as
//!   a start runs, and its cancel (`cancel`: one that finished is as it ended, the cancel of a start too)
//! - `pull_request`: the writes of pull requests an operation makes: the retarget into the target, a step of a start and
//!   a push, the retarget the user asks of a pull request (`Intent::Retarget`), the creation of the pull request of a
//!   subject and a review request of its open one, each with the push it needs first
//! - `shown`: the shown reviews of ship/show/ask after their start: the open once the robot merged and the close once
//!   every reviewer approved, their plans and their run (`run_shown`), for the app and `brd`
//! - `close`: the closes of pull requests: the one the user asks with its reason, and those of the pull requests a merged
//!   robot landed with it (D7), each with its comment, one GitHub refuses stopping none of the others
//! - `review`: the review of a pull request of someone else and its Safe Push: the `/patronus merge` comment while
//!   GitHub shows the approved commit, its robot looked for a while after the reply
//! - `review_fetch`: the fetch of the pull request a review window shows (`Intent::FetchReview`), or of a stack of them
//!   (`Intent::FetchReviewStack`), into its review refs unless its commits are local
//! - `rewrite`: the rewrites of the checked out branch and of the refs of Branch Deck and their undo
//!   (`Intent::Rewrite`): `Resource::Head` held, what the intent names resolved on HEAD as it is when it runs (its
//!   `TableWitness`, the new ids of the rewrites before it, the commit keys after a sync), the core of `history-rewrite`,
//!   `sync-core`, `trial-check` or `update-core` run with that HEAD expected, then the sync that shows it asked
//! - `update`: the fetch of the baseline (`Intent::FetchBaseline`), Update Project (`Intent::UpdateProject`: its fetch the
//!   `FetchBaseline` of the session, then HEAD held for the check and the move of `update_core::update_project`, then
//!   the sync) and the dismissal of what landed with an update
//! - `witness`: what a plan was prepared on (`Witness`, its `Fingerprint`): the tips of the refs it moves and leases
//!   from one `for-each-ref`, the pull requests and the robots it reads, and the check before the first effect
//!   (`plan_changed`)

pub mod armed;
pub mod auto_merge;
pub mod close;
pub mod engine;
pub mod events;
pub mod facts;
pub mod forget;
pub mod issue;
pub mod journal;
pub mod land;
pub mod land_execute;
pub mod land_session;
pub mod needs;
pub mod pull_request;
pub mod push;
pub mod reconcile;
pub mod registry;
pub mod registry_file;
pub mod registry_watch;
pub mod review;
pub mod review_fetch;
pub mod rewrite;
pub mod robot;
pub mod robot_start;
pub mod run_frame;
pub mod shown;
pub mod update;
pub mod witness;

#[cfg(test)]
mod http_budget_test;
#[cfg(test)]
mod lease_files_scan_test;
#[cfg(test)]
mod process_budget_test;
#[cfg(test)]
mod registry_scan_test;
#[cfg(test)]
mod remote_write_scan_test;
