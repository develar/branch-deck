//! A run to a set of hosts (openspec/specs/cli/host/spec.md, "run: A run to a set goes to the member that ranks first";
//! docs/design/host-runs.md, "Sets of hosts"): the client asks every member at once what the run would meet there
//! (`Request::Estimate`, 3 s each, the feature read from the hello of the same connection), ranks the members that may
//! take it, says its plan in one line, and runs it on the first of them.
//!
//! - **Eligible**: for a run of an artifact set only a member whose agent has the feature `artifacts` on the system and
//!   the processor of the client, the first one too; else the first member, always; for a heavy run, only a member with its own measure of the command, so a
//!   new command, such as a script of a measurement, stays on the first member, and what a laptop may take is what ran
//!   there once; for a run that is not heavy, every member that answered. Never a member that keeps no slot for the
//!   runs of the repository (`Estimate::slots` 0), the first one neither: its agent would refuse the run with
//!   `no_slots`.
//! - **Rank**: `start_in_ms + unknown_ahead × 10 min + expected_wall_ms`, the least first, a tie by the order of the set.
//!   A wall that a member does not know is the longest that another member knows. A member without an estimate ranks
//!   last.
//! - **A member that takes runs only at once** (`idle_only`) gets the start with `RunSpec::admit_now`: its agent admits
//!   the run at once or refuses it with `busy` before anything ran, and the run goes to the next member. The admission
//!   decides, not the estimate, so two clients never meet on one free member.
//!
//! The estimate is a hint: what the host does with the run is the rule of its heavy turn

use crate::Client;
use crate::artifacts::Artifacts;
use crate::config::{HostFile, HostSet};
use crate::git::Checkout;
use crate::host::Host;
use crate::record::RunFiles;
use crate::run::{RunFailure, RunOptions, RunOutcome, RunRequest, sibling};
use git_ops::host_client::Scan;
use host_link::heavy::script_in;
use host_link::proto::{Estimate, EstimateAsk, Reply, Request, feature, is_run_id};
use host_link::refusal::{Code, Reached, Refusal};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::time::timeout;

/// How long the client waits for the estimate of each member, all of them asked at once
pub(crate) const ESTIMATE_WAIT: Duration = Duration::from_secs(3);

/// What a run of an unknown length before the run weighs in the rank
const UNKNOWN_RUN_MS: u64 = 10 * 60 * 1000;

/// The host and the checkout (or working directory for `--no-repo`) of a run of a command line (`Client::place_of_run`)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunPlace {
  /// The alias of the host file of the host that took the run
  pub alias: String,
  /// The root of the checkout (or working directory for `--no-repo`) whose records finish the run; `None` outside a
  /// checkout, or when the caller asked for none
  pub checkout: Option<PathBuf>,
  /// Whether the run was started with `--no-repo`
  pub no_repo: bool,
}

/// What a member of a set told of a run
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
  Estimate(Estimate),
  /// Its agent predates estimates: no feature `estimate`
  Predates,
  /// It cannot take a run of an artifact set: its agent predates them (`predates`), or it is of another system or
  /// processor than the client (`platform`); not even the first member takes the run then
  Unfit(Refusal),
  /// No estimate: no answer within 3 s, a refusal, or no host file
  Missing(String),
}

/// A member of a set and what it told
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
  pub alias: String,
  pub idle_only: bool,
  pub answer: Answer,
}

impl Candidate {
  const fn estimate(&self) -> Option<&Estimate> {
    match &self.answer {
      Answer::Estimate(estimate) => Some(estimate),
      Answer::Predates | Answer::Unfit(_) | Answer::Missing(_) => None,
    }
  }

  /// Whether the member at `position` of its set may take the run: the first always, a heavy run only a member with a
  /// measure of its command, a run that is not heavy every member that answered. A member that takes runs only at once
  /// needs the start of `RunSpec::admit_now`, which an agent without estimates lacks. A member unfit for a run of an
  /// artifact set takes none, the first one neither
  fn eligible(&self, position: usize, heavy: bool) -> bool {
    !self.keeps_no_slot() && !matches!(self.answer, Answer::Unfit(_)) && (position == 0 || self.estimate().is_some_and(|estimate| !heavy || estimate.expected_cores.is_some()))
  }

  /// Whether the member told that it keeps no slot for the runs of the repository
  fn keeps_no_slot(&self) -> bool {
    self.estimate().is_some_and(|estimate| estimate.slots == Some(0))
  }
}

/// The members of `candidates` that may take the run, in the order the run tries them: by their rank, a tie by the
/// order of the set
pub fn rank(candidates: &[Candidate], heavy: bool) -> Vec<usize> {
  let longest = candidates.iter().filter_map(|candidate| candidate.estimate()?.expected_wall_ms).max().unwrap_or(0);
  let mut order: Vec<usize> = (0..candidates.len()).filter(|&position| candidates[position].eligible(position, heavy)).collect();
  // a stable sort keeps the order of the set for a tie
  order.sort_by_key(|&position| candidates[position].estimate().map_or(u64::MAX, |estimate| rank_ms(estimate, longest)));
  order
}

/// The rank of an estimate: when the run would end there, `longest` for a wall that the member does not know
fn rank_ms(estimate: &Estimate, longest: u64) -> u64 {
  start_ms(estimate).saturating_add(estimate.expected_wall_ms.unwrap_or(longest))
}

/// When the run would start by an estimate: its start, and 10 min for each run of an unknown length before it, as the
/// rank counts them
fn start_ms(estimate: &Estimate) -> u64 {
  estimate.start_in_ms.saturating_add(u64::from(estimate.unknown_ahead).saturating_mul(UNKNOWN_RUN_MS))
}

/// Whether an estimate starts the run later than `max` of `--max-queue`
fn starts_later(estimate: &Estimate, max: Duration) -> bool {
  u128::from(start_ms(estimate)) > max.as_millis()
}

/// The start of an estimate in the words of the plan: `starts now`, `starts in ~12 min after 2 runs of an unknown length`
fn start_text(estimate: &Estimate) -> String {
  let starts = if estimate.start_in_ms == 0 {
    "starts now".to_owned()
  } else {
    format!("starts in {}", about(estimate.start_in_ms))
  };
  let unknown = match estimate.unknown_ahead {
    0 => String::new(),
    1 => " after a run of an unknown length".to_owned(),
    count => format!(" after {count} runs of an unknown length"),
  };
  format!("{starts}{unknown}")
}

/// The refusal `long_queue` of `--max-queue` `max`: `late` names each host whose estimate starts the run later, with
/// its words, and `what` the host or the set
fn long_queue(what: &str, late: &[(&str, &Estimate)], max: Duration) -> Refusal {
  let told: Vec<String> = late.iter().map(|(alias, estimate)| format!("{alias} {}", start_text(estimate))).collect();
  let first = late.first().map_or("<host>", |(alias, _)| *alias);
  Refusal::new(
    Code::LongQueue,
    format!(
      "{what} would start the run later than --max-queue {} ({}; 10 min counted for each run ahead of an unknown length): nothing was started. `brd-host runs {first}` names the runs ahead; run it again later, or through a set of hosts",
      crate::phases::duration_text(u64::try_from(max.as_millis()).unwrap_or(u64::MAX)),
      told.join("; ")
    ),
  )
}

/// The line of the plan: what each member told, then the member chosen: `brd-host: studio: starts in ~12 min, runs ~4
/// min; local: starts now, runs ~6 min; chose local`
pub fn plan_line(candidates: &[Candidate], heavy: bool, chosen: Option<usize>) -> String {
  let mut line = "brd-host:".to_owned();
  for (position, candidate) in candidates.iter().enumerate() {
    let told = match &candidate.answer {
      Answer::Estimate(_) if candidate.keeps_no_slot() => {
        "it keeps no slot for the runs of this repository (`branchdeck.hostSlots` or the limit of `brd-host slots --local --shrink` is 0 there), so no run goes there".to_owned()
      }
      Answer::Estimate(_) if !candidate.eligible(position, heavy) => "no measure of this command there, so a heavy run does not go there".to_owned(),
      Answer::Estimate(estimate) => {
        let runs = estimate
          .expected_wall_ms
          .map_or_else(|| "no measure of this command".to_owned(), |wall| format!("runs {}", about(wall)));
        let busy = if candidate.idle_only { ", only at once" } else { "" };
        format!("{}, {runs}{busy}", start_text(estimate))
      }
      Answer::Predates => format!("no estimate: its agent predates them (`brd-host upgrade {}`)", candidate.alias),
      Answer::Unfit(refusal) => format!("{}, so the run of an artifact set does not go there", refusal.message),
      Answer::Missing(why) => format!("no estimate: {why}"),
    };
    let separator = if position == 0 { " " } else { "; " };
    let _ = write!(line, "{separator}{}: {told}", candidate.alias);
  }
  match chosen {
    Some(chosen) => {
      let _ = write!(line, "; chose {}", candidates[chosen].alias);
    }
    None => line.push_str("; no member may take it"),
  }
  line
}

/// A duration of a plan, about: `~50 s`, `~12 min`, `~1 h 5 min`
fn about(ms: u64) -> String {
  let seconds = ms.div_ceil(1000);
  match seconds {
    0..60 => format!("~{seconds} s"),
    60..3600 => format!("~{} min", (seconds + 30) / 60),
    _ => format!("~{} h {} min", seconds / 3600, seconds % 3600 / 60),
  }
}

impl Client<'_> {
  /// `--max-queue` of a run to one host: its estimate (`Request::Estimate`, within 3 s) of the run of `ask` in its
  /// repository refuses with `long_queue` a run that would start later than `max`. A host without an estimate says so
  /// in one line, and the run goes into its queue as without the bound
  pub(crate) async fn check_queue(&self, host: &mut Host, ask: &EstimateAsk, max: Duration) -> Result<(), Refusal> {
    let alias = host.alias().to_owned();
    let answer = timeout(ESTIMATE_WAIT, self.estimate_on(host, ask, std::slice::from_ref(&ask.repo), None))
      .await
      .unwrap_or_else(|_| Answer::Missing(format!("no answer in {} s", ESTIMATE_WAIT.as_secs())));
    match answer {
      Answer::Estimate(estimate) if starts_later(&estimate, max) => Err(long_queue(&alias, &[(&alias, &estimate)], max)),
      // a run of one host refuses an unfit agent at its start
      Answer::Estimate(_) | Answer::Unfit(_) => Ok(()),
      Answer::Predates => {
        (self.say)(&format!(
          "brd-host: --max-queue: the agent on {alias} predates estimates, so the run goes into its queue without the bound (`brd-host upgrade {alias}`)"
        ));
        Ok(())
      }
      Answer::Missing(why) => {
        (self.say)(&format!(
          "brd-host: --max-queue: no estimate of {alias} ({why}), so the run goes into its queue without the bound"
        ));
        Ok(())
      }
    }
  }

  /// The alias of the host of the run `run` for the name `name` of a command line (`wait`, `cancel`, `follow`, `fetch`,
  /// `forget`): `name` itself when it has a host file, else the member of the set `name` that `<run>.host` of the
  /// checkout of `dir` names (`crate::record`). A set without that file refuses with `usage` and names the members
  pub fn host_of_run(&self, name: &str, run: &str, dir: Option<&Path>) -> Result<String, Refusal> {
    Ok(self.place_of_run(Some(name), run, dir, "wait", false)?.alias)
  }

  /// The host and the checkout of the run `run` of `brd-host <command> [<name>] <run>` in the working directory `dir`
  /// (openspec/specs/cli/host/spec.md, "The host and the checkout of a run"):
  ///
  /// - **The checkout**, with `checkout` or a set: the checkout of `dir` when it has the record or the host of the run,
  ///   else the one that `runs/<run>.json` of the client names when that one has them (`RunOrigin`), else the checkout
  ///   of `dir`; `None` outside one.
  /// - **The host**: a host file of `name`; for a set the member that the checkout names, else the client; without
  ///   `name` the host that the checkout names, else the client, else the one host file of the client. Else `usage`,
  ///   naming the hosts. A `run` that names a host or a set, without `name`, is a command line without its run: `usage`,
  ///   naming the runs of the checkout without an end
  pub fn place_of_run(&self, name: Option<&str>, run: &str, dir: Option<&Path>, command: &str, checkout: bool) -> Result<RunPlace, Refusal> {
    let set = name.map(|name| self.config.set_of(name)).transpose()?.flatten();
    if name.is_some() && set.is_none() && !checkout {
      return Ok(RunPlace {
        alias: name.unwrap_or_default().to_owned(),
        checkout: None,
        no_repo: false,
      });
    }
    let here = dir.and_then(|dir| Checkout::open(&self.git, dir).ok());
    let files_of = |checkout: &Checkout| RunFiles::existing(&checkout.runs_dir());
    if name.is_none() && (self.config.host_path(run).exists() || self.config.set_of(run)?.is_some()) {
      let unfinished = here.as_ref().and_then(files_of).and_then(|files| files.unfinished().ok()).unwrap_or_default();
      let runs: Vec<String> = unfinished.iter().map(|(run, alias)| format!("{run} on {alias}")).collect();
      let known = if runs.is_empty() {
        format!("this checkout waits for the end of no run: `brd-host runs {run}` lists the runs of the host")
      } else {
        format!("the runs of this checkout without an end: {}", runs.join(", "))
      };
      return Err(Refusal::new(
        Code::Usage,
        format!("{run} is a host, not a run: `brd-host {command} {run} <run>`, or `brd-host {command} <run>`; {known}"),
      ));
    }
    if !is_run_id(run) {
      return Err(Refusal::new(Code::Usage, format!("{run:?} cannot name a run")));
    }
    let origin = self.config.run_origin(run);
    let knows_files = |files: &RunFiles| matches!(files.read(run), Ok(Some(_))) || matches!(files.read_host(run), Ok(Some(_)));
    let knows = |checkout: &Checkout| files_of(checkout).is_some_and(|files| knows_files(&files));
    let no_repo_origin = origin.as_ref().is_some_and(|origin| origin.no_repo);
    let client_files = RunFiles::existing(&self.config.client_runs_dir());
    let no_repo_known = no_repo_origin || client_files.as_ref().is_some_and(knows_files);
    let (root, named, no_repo) = if no_repo_known && !here.as_ref().is_some_and(knows) {
      let named = client_files.as_ref().and_then(|files| files.read_host(run).ok().flatten());
      let root = origin.as_ref().map(|origin| origin.checkout.clone()).or_else(|| dir.map(Path::to_path_buf));
      (root, named, true)
    } else {
      let of_origin = || {
        let path = &origin.as_ref()?.checkout;
        Checkout::open(&self.git, path).ok().filter(|checkout| knows(checkout))
      };
      let checkout = match here {
        Some(here) if knows(&here) => Some(here),
        here => of_origin().or(here),
      };
      let named = checkout.as_ref().and_then(files_of).and_then(|files| files.read_host(run).ok().flatten());
      let root = checkout.as_ref().map(|checkout| checkout.root().to_path_buf());
      (root, named, false)
    };
    let alias = match (name, &set) {
      (Some(name), None) => Some(name.to_owned()),
      (Some(_), Some(set)) => named
        .or_else(|| origin.as_ref().map(|origin| origin.alias.clone()))
        .filter(|alias| set.members.iter().any(|member| member.alias == *alias)),
      (None, _) => named.or_else(|| origin.as_ref().map(|origin| origin.alias.clone())).or_else(|| {
        let aliases = self.config.aliases();
        (aliases.len() == 1).then(|| aliases[0].clone())
      }),
    };
    if let Some(alias) = alias {
      return Ok(RunPlace { alias, checkout: root, no_repo });
    }
    let message = match (name, set) {
      (Some(name), Some(set)) => {
        let members: Vec<&str> = set.members.iter().map(|member| member.alias.as_str()).collect();
        format!(
          "{name} is a set of hosts ({}), and this checkout names no host of the run {run}: name its host, such as `brd-host {command} {} {run}`",
          members.join(", "),
          members[0]
        )
      }
      _ => format!(
        "neither this checkout nor this client knows the host of the run {run}: name it, `brd-host {command} <alias> {run}` with one of {}",
        self.config.aliases().join(", ")
      ),
    };
    Err(Refusal::new(Code::Usage, message))
  }

  /// Runs a command of the checkout on the member of `set` that ranks first by the estimates of its members, and on the
  /// next one when a member that takes runs only at once refuses it with `busy`. Answers the alias of the member that
  /// took the run with the end of the run; when every member refused it with `busy`, the refusal of the first member of
  /// the set (else of the first one tried): nothing ran anywhere. `--exclusive` names one host: a
  /// measurement needs the quiet host it measures, so it refuses with `usage`
  pub async fn run_on_set(&self, set: &HostSet, request: &RunRequest<'_>, options: RunOptions) -> (String, Result<RunOutcome, RunFailure>) {
    let first = set.members[0].alias.clone();
    let before = |refusal: Refusal| (first.clone(), Err(RunFailure::at(refusal, Reached::Nothing, &crate::run::RunFacts::default())));
    if options.no_repo {
      return before(Refusal::new(
        Code::Usage,
        format!(
          "--no-repo names one host, not the set {}: pass a host alias such as `brd-host run {first} --no-repo`",
          set.name
        ),
      ));
    }
    if options.exclusive {
      return before(Refusal::new(
        Code::Usage,
        format!(
          "--exclusive names one host, not the set {}: a measurement needs the quiet host that it measures, such as `brd-host run {first} --exclusive`",
          set.name
        ),
      ));
    }
    if request.run_id.is_some() {
      return before(Refusal::new(
        Code::Usage,
        format!(
          "--run-id names one host, not the set {}: pass a host alias such as `brd-host run {first} --run-id <id>`",
          set.name
        ),
      ));
    }
    let (ask, heavy) = match self.ask_of(request, options) {
      Ok(ask) => ask,
      Err(refusal) => return before(refusal),
    };
    let candidates = self.estimates(set, &ask, request, options).await;
    let mut order = rank(&candidates, heavy);
    // `--max-queue`: a member whose estimate starts the run later takes none; one without an estimate as before
    let late: Vec<(&str, &Estimate)> = options.max_queue.map_or_else(Vec::new, |max| {
      order
        .iter()
        .filter_map(|&position| Some((candidates[position].alias.as_str(), candidates[position].estimate()?)))
        .filter(|(_, estimate)| starts_later(estimate, max))
        .collect()
    });
    order.retain(|&position| !late.iter().any(|(alias, _)| *alias == candidates[position].alias));
    (self.say)(&plan_line(&candidates, heavy, order.first().copied()));
    if let Some(max) = options.max_queue
      && order.is_empty()
      && !late.is_empty()
    {
      return before(long_queue(&format!("every member of the set {} that may take it", set.name), &late, max));
    }
    // the estimates of the set decided the bound of the queue: the start on the member asks none again
    let options = RunOptions { max_queue: None, ..options };
    // the refusals of the members that answered `busy`, in the order of the tries
    let mut refused: Vec<(usize, RunFailure)> = Vec::new();
    for (step, &position) in order.iter().enumerate() {
      let candidate = &candidates[position];
      let admit_now = candidate.idle_only && candidate.estimate().is_some();
      let ran = self.run(&candidate.alias, request, RunOptions { admit_now, ..options }).await;
      match ran {
        Err(failure) if failure.refusal.code == Code::Busy => {
          if let Some(&next) = order.get(step + 1) {
            (self.say)(&format!("brd-host: {}; the run goes to {}", failure.refusal.message, candidates[next].alias));
          }
          refused.push((position, failure));
        }
        ran => return (candidate.alias.clone(), ran),
      }
    }
    // every member refused with `busy`: the refusal of the first member of the set, else of the first one tried
    let first_refused = refused.iter().position(|(position, _)| *position == 0).unwrap_or(0);
    if refused.is_empty() {
      // no member fits a run of an artifact set: the refusal of the first member, `predates` or `platform`
      if let Some(Answer::Unfit(refusal)) = candidates.first().map(|candidate| &candidate.answer) {
        return before(Refusal::new(
          refusal.code,
          format!("no member of the set {} may take the run: {}", set.name, refusal.message),
        ));
      }
      return before(Refusal::new(Code::NoHost, format!("no member of the set {} may take the run", set.name)));
    }
    let (position, failure) = refused.swap_remove(first_refused);
    (candidates[position].alias.clone(), Err(failure))
  }

  /// What the members are asked of the run: its command and fetch, the class of its measures, its affinity, HEAD of the
  /// checkout, and whether it is heavy by `--heavy` or `--measure-as`, or by `heavy` of `[host]` of HEAD
  fn ask_of(&self, request: &RunRequest<'_>, options: RunOptions) -> Result<(EstimateAsk, bool), Refusal> {
    request.check_with(options)?;
    let checkout = Checkout::open(&self.git, request.checkout)?;
    let commit = match request.commit {
      Some(rev) => checkout.snapshot_commit(rev, 1)?.commit,
      None => checkout.snapshot(Scan::Head, 1)?.head,
    };
    let config = checkout.host_config(&commit)?;
    let heavy = request.heavy_flag(options).is_some()
      || if request.commit.is_some() {
        config.heavy_reason(request.command, &|path| checkout.script_in_commit(&commit, path)).is_some()
      } else {
        config.heavy_reason(request.command, &|path| script_in(checkout.root(), path)).is_some()
      };
    let ask = EstimateAsk {
      repo: String::new(),
      affinity: request.affinity.to_owned(),
      commit,
      command: request.command.to_vec(),
      fetch: request.fetch.to_vec(),
      heavy,
      measure_as: request.measure_as.map(str::to_owned),
      group: request.group.map(str::to_owned),
      priority: request.priority,
    };
    Ok((ask, heavy))
  }

  /// The estimates of the members of `set` for the run of `ask`, all asked at once, each within `ESTIMATE_WAIT`: in the
  /// repository of `request`, else in the one of the same name as the local one beside the repository of the host file
  /// when the host has it, else in that one
  async fn estimates(&self, set: &HostSet, ask: &EstimateAsk, request: &RunRequest<'_>, options: RunOptions) -> Vec<Candidate> {
    let name = if request.repo.is_none() && options.repo_by_name {
      Checkout::open(&self.git, request.checkout).ok().and_then(|checkout| checkout.repository_name())
    } else {
      None
    };
    let repos = |file: &HostFile| match request.repo {
      Some(repo) => vec![repo.to_owned()],
      None => name
        .as_deref()
        .and_then(|name| sibling(&file.repo, name))
        .filter(|repo| *repo != file.repo)
        .into_iter()
        .chain(std::iter::once(file.repo.clone()))
        .collect(),
    };
    let asking = set.members.iter().map(|member| async {
      let answer = match self.host(&member.alias) {
        Ok(mut host) => {
          let repos = repos(host.file());
          timeout(ESTIMATE_WAIT, self.estimate_on(&mut host, ask, &repos, request.artifacts))
            .await
            .unwrap_or_else(|_| Answer::Missing(format!("no answer in {} s", ESTIMATE_WAIT.as_secs())))
        }
        Err(refusal) => Answer::Missing(refusal.message),
      };
      Candidate {
        alias: member.alias.clone(),
        idle_only: member.idle_only,
        answer,
      }
    });
    futures_util::future::join_all(asking).await
  }

  /// The estimate of `ask` on `host` in the first of `repos` that the host has, on one connection per repository whose
  /// hello names the feature `estimate`: an agent without it would close the connection on the request. For a run of an
  /// artifact set (`artifacts`) an agent that cannot take it is unfit (`Artifacts::fits`)
  async fn estimate_on(&self, host: &mut Host, ask: &EstimateAsk, repos: &[String], artifacts: Option<&Artifacts>) -> Answer {
    for (index, repo) in repos.iter().enumerate() {
      let (mut channel, agent) = match host.connect().await {
        Ok(connected) => connected,
        Err(refusal) => return Answer::Missing(refusal.message),
      };
      if let Some(Err(refusal)) = artifacts.map(|artifacts| artifacts.fits(host.alias(), &agent)) {
        channel.close().await;
        return Answer::Unfit(refusal);
      }
      if !agent.features.iter().any(|known| known == feature::ESTIMATE) {
        channel.close().await;
        return Answer::Predates;
      }
      if ask.measure_as.is_some() && !agent.features.iter().any(|known| known == feature::MEASURE_AS) {
        channel.close().await;
        return Answer::Missing(format!(
          "its agent predates --measure-as, so it knows no measure of the class (`brd-host upgrade {}`)",
          host.alias()
        ));
      }
      let request = Request::Estimate(EstimateAsk {
        repo: repo.clone(),
        ..ask.clone()
      });
      if let Err(error) = channel.send(&request).await {
        return Answer::Missing(host.link_refusal(&error).message);
      }
      match host.recv(&mut channel, self.timing.read).await {
        Ok(Reply::Estimate(estimate)) => {
          channel.close().await;
          return Answer::Estimate(estimate);
        }
        Ok(Reply::Refused { code, .. }) if code == Code::RepoMissing.name() && index + 1 < repos.len() => {}
        Ok(Reply::Refused { code, message }) => return Answer::Missing(host.agent_refusal(&code, &message).message),
        Ok(reply) => return Answer::Missing(host.unexpected(&reply).message),
        Err(refusal) => return Answer::Missing(refusal.message),
      }
    }
    Answer::Missing("no repository to ask".to_owned())
  }
}

#[cfg(test)]
#[path = "choose_test.rs"]
mod choose_test;
