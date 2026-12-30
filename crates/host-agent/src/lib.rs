//! The agent of the remote runs on a host (openspec/specs/cli/host/spec.md, "serve", "setup", "upgrade"; docs/design/host-runs.md):
//! `serve`, the supervisor of each run, the run directories, the login environment, the prepare steps of `[host]`, the
//! keeper, the power assertions and the upgrade. It lends the host slots and does the git of the host in process,
//! through `lease_pool::host_slots`, `lease_pool::host_refs` and `lease_pool::host_git`: no `brd` child. Only on Unix: the
//! agent runs under launchd on macOS and under systemd on Linux, else by hand.
//!
//! - `command`: the agent commands that `brd-host` flattens into its own: `serve`, `supervise`, `check`, `watchdog`,
//!   `dump-env`
//! - `serve`: the listener, the requests of a repository (`Have`, `Pack`, `Slots`), of the host (`Disk`, `Trim`,
//!   `Stats`), of the object store (`HaveObjects`, `PutObject`) and the upgrade request
//! - `run_requests`: the requests of a run (`Start`, `Follow`, `Cancel`, `Fetch`, `Forget`, `Runs`)
//! - `background`: the background runs: the kernel group of their processes, their weights, their key and their admission
//! - `supervise`: one run from the lend of its slot to `exit.json` and the give-back
//! - `run`: the run directory and its files
//! - `objects`: the object store of the artifact sets (`HaveObjects`, `PutObject`), and the tree of the set of a run
//! - `history`: the history of the ended runs, the place and the wait of a heavy run in the queue, and the summary of
//!   `Request::Stats`
//! - `repo`, `slots`, `run_git`, `keeper`: the repositories, the host slots and the git of the host, in process
//! - `turn`: the heavy turn of the host, whose cores the heavy runs of every repository there share by their measure
//! - `estimate`, `admit`: the hint of a set of hosts (`Request::Estimate`), and the start of a member that takes runs
//!   only at once (`RunSpec::admit_now`)
//! - `cores`: the samples of the cores that the command of a run uses, and its measure
//! - `table`: the lend table for `brd-host slots`: its lines, `--local`, `--shrink` and `--sizes`
//! - `setup`: `setup --agent`
//! - `service`: the service manager of the host: the `LaunchAgent` of launchd, the user unit of systemd
//! - `upgrade`: the install of a new binary and its watchdog
//! - `login_env`, `run_env`, `prepare`, `ram_tmp`: the environment, the prepare steps and the `TMPDIR` on the RAM disk
//!   of the host of a run
//! - `awake`, `watch`, `tally`, `cleanup`, `tuning`: the power assertions, the watch of a follow, the log of a flood, the
//!   hourly cleanup, and the durations that a test shortens
//! - `sys`: the only unsafe calls of the system
//! - `teardown`: the end of a process test of the agent and of brd-host, which waits for the supervisors of its runs

#![cfg(unix)]

mod admit;
mod awake;
mod background;
mod child;
mod cleanup;
pub mod command;
mod cores;
mod estimate;
mod files;
pub mod here;
pub mod history;
pub mod home;
mod jobserver;
mod keeper;
mod log;
pub mod login_env;
mod objects;
mod outsiders;
mod prepare;
mod profile;
mod ram_tmp;
mod repo;
mod run;
mod run_env;
mod run_git;
mod run_requests;
mod series;
pub mod serve;
pub mod service;
pub mod setup;
mod slots;
pub mod supervise;
#[expect(
  unsafe_code,
  reason = "the calls of libc that std has no safe form of: flock, process groups, signals, rlimit, rusage, the user database, kqueue"
)]
mod sys;
pub mod table;
mod tally;
pub mod teardown;
mod tuning;
pub mod turn;
pub mod upgrade;
mod watch;
