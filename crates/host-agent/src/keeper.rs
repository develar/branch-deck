//! The keeper of the host slots (openspec/specs/cli/host/spec.md, "serve"): a thread of `serve` that wakes once a minute, and at
//! each start of a run of a repository. Per repository, one at a time, it keeps the git of the host at its floor
//! (`run_git::ensure`: the call blocks while the pool waits for the lends and while Homebrew runs), takes up what no
//! process acts on and deletes the refs that no run uses (`lease_pool::host_runs::reclaim_all`), then leases the missing
//! slots (`lease_pool::host_slots::fill`) on a thread of its own, one per repository at a time. After the repositories,
//! one relief keeps the minimum free space (`lease_pool::host_slots::keep_free`: below `branchdeck.leaseMinFree` the
//! steps of a get there, the trim of every pool of the host among them; below one and a half of it, ahead of it, the
//! trash that earlier deletes left, then the shrink alone: the leased slots by the cargo rules of their leases, then the
//! free slots but the one each pool's next get takes, so a get rarely meets the minimum while agents build), on a
//! thread of its own and once per volume: the repositories of a host share one. A prune ahead that freed nothing
//! writes no line, and the next one waits 10 minutes. A prune ahead that ends below the minimum starts no wait: the
//! next round runs the whole relief. A failed fill waits 1, 5, then 15 minutes before the next one, a relief that leaves
//! a volume below its minimum 15 minutes. Before the relief of a repository, the same thread applies the clean rules
//! of each host slot that waited idle `branchdeck.hostSlotIdleClean` (6 hours by default) since its last run
//! (`lease_pool::host_slots::clean_idle_slots`), so a slot keeps its caches warm for a session's runs, not for days,
//! and deletes the notes of the returned leases of the pool past `branchdeck.leaseNotesKeep` (14 days by default,
//! `lease_pool::lease_notes::expire_pool_notes`).
//! The repositories start from the
//! repository list and the runs on disk, so a restart of `serve` keeps them. A change of the outcome of the git is one
//! line of the log. With `tuning::keeper_rounds` each round is a line too, with what it did about each fill and the
//! relief (`Turn`): a test waits for the round that held a fill or the relief back, not for a time in which none came

use crate::home::Home;
use crate::log::log;
use crate::repo::Repository;
use crate::run::Runs;
use crate::{cleanup, run_git, tuning};
use lease_pool::host_runs::reclaim_all;
use lease_pool::host_slots::{HostPool, KeepFreeOptions, ReliefAcross, clean_idle_slots, fill, keep_free, relieve_across};
use lease_pool::lease::{ReclaimedLease, ReliefRound, Relieved};
use lease_pool::lease_clean::describe_size;
use lease_pool::lease_notes::expire_pool_notes;
use lease_pool::shrink::{Shrunk, ShrunkSlot};
use pool_disk::report::DiskReport;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use sync_utils::span::in_current_span;

/// The waits after a failed fill: the first, the second, and every later one
const FILL_BACKOFF: [Duration; 3] = [Duration::from_mins(1), Duration::from_mins(5), Duration::from_mins(15)];

/// The wait after a relief that left the volume below its minimum, or failed: what it could delete is gone, and the
/// next one would walk the pools again for nothing
const RELIEF_BACKOFF: Duration = Duration::from_mins(15);

/// The wait after a prune ahead of the minimum that freed nothing: each free slot is clean and each leased slot was
/// pruned within its age, and the next prune would mark every free slot `cleaning` again for nothing. Builds pile up
/// stale units over tens of minutes, not one
const AHEAD_BACKOFF: Duration = Duration::from_mins(10);

/// The largest pools and the largest slots of each that the line of a volume still below its minimum names
const HOLDERS: usize = 3;

/// The fills of each repository
#[derive(Debug, Default)]
struct Fill {
  running: bool,
  failures: usize,
  not_before: Option<Instant>,
}

/// The relief of the home: one at a time, and after one that left a volume low, not before `not_before`
#[derive(Debug, Default)]
struct Relief {
  running: bool,
  not_before: Option<Instant>,
  /// After a prune ahead of the minimum that freed nothing, the next one not before this (`next_ahead`); a volume
  /// below the minimum is relieved meanwhile
  ahead_not_before: Option<Instant>,
}

/// What a round did about a fill or the relief
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
  /// It started one on a thread of its own
  Starts,
  /// The one that an earlier round started still runs
  Runs,
  /// It waits for its backoff
  Waits,
}

impl Turn {
  /// The turn of a fill or of the relief: it runs, it waits until `not_before`, else it starts
  fn of(running: bool, not_before: Option<Instant>) -> Self {
    if running {
      Self::Runs
    } else if not_before.is_some_and(|not_before| Instant::now() < not_before) {
      Self::Waits
    } else {
      Self::Starts
    }
  }

  const fn word(self) -> &'static str {
    match self {
      Self::Starts => "starts",
      Self::Runs => "runs",
      Self::Waits => "waits",
    }
  }
}

/// Starts the keeper of `home`; the sender wakes it for a repository
pub(crate) fn start(home: Home) -> mpsc::Sender<PathBuf> {
  let (wake, woken) = mpsc::channel::<PathBuf>();
  thread::spawn(in_current_span(move || keep(&home, &woken)));
  wake
}

fn seed_repos(home: &Home) -> BTreeSet<PathBuf> {
  Runs::new(home.runs_dir())
    .list()
    .iter()
    .filter_map(|run| run.spec().ok())
    .filter(|spec| !spec.no_repo && !spec.repo.is_empty())
    .map(|spec| home.expand(&spec.repo))
    .chain(cleanup::repos(home))
    .collect()
}

fn keep(home: &Home, woken: &mpsc::Receiver<PathBuf>) {
  let mut repos = seed_repos(home);
  let fills: Arc<Mutex<HashMap<PathBuf, Fill>>> = Arc::default();
  let relief: Arc<Mutex<Relief>> = Arc::default();
  let mut said: HashMap<PathBuf, String> = HashMap::new();
  let rounds = tuning::keeper_rounds();
  for round in 1_u64.. {
    let mut opened = Vec::new();
    let mut turns = Vec::new();
    for path in &repos {
      match Repository::open(home, path.clone()) {
        Ok(repo) => {
          ensure_git(&repo, &mut said);
          opened.push(repo.clone());
          turns.push(format!("the fill of {} {}", path.display(), tend(repo, &fills).word()));
        }
        Err(refusal) => note(&mut said, path, format!("cannot keep the host slots of {}: {refusal}", path.display())),
      }
    }
    turns.push(format!("the relief {}", relieve(opened, &relief, home.dir().to_path_buf()).word()));
    if rounds {
      log(&format!("the keeper round {round}: {}", turns.join(", ")));
    }
    match woken.recv_timeout(tuning::keeper_tick()) {
      Ok(repo) => {
        repos.insert(repo);
        repos.extend(woken.try_iter());
      }
      Err(RecvTimeoutError::Timeout) => {}
      Err(RecvTimeoutError::Disconnected) => return,
    }
  }
}

/// Logs `line` for `repo` when it differs from the last line of that repository
fn note(said: &mut HashMap<PathBuf, String>, repo: &Path, line: String) {
  if said.get(repo) != Some(&line) {
    log(&line);
    said.insert(repo.to_path_buf(), line);
  }
}

/// Keeps the git of the host at its floor for `repo`, and logs an upgrade or a change of the outcome. `said` holds the
/// last outcome of each repository
fn ensure_git(repo: &Repository, said: &mut HashMap<PathBuf, String>) {
  let line = match run_git::ensure(repo, &|line| log(&format!("the git of the host: {line}"))) {
    Ok(ensured) => {
      let version = ensured.found.version.map_or_else(|| ensured.found.text.clone(), |version| version.to_string());
      if ensured.upgraded {
        log(&format!("Homebrew upgraded the git of the host to {} {version}", ensured.found.path.display()));
      }
      format!("the git of the host is {} {version}", ensured.found.path.display())
    }
    Err(error) => format!("the git of the host stays below its floor: {error:#}"),
  };
  note(said, &repo.path, line);
}

/// One tick of one repository: the reclaim on this thread, the fill on a thread of its own when one is due
fn tend(repo: Repository, fills: &Arc<Mutex<HashMap<PathBuf, Fill>>>) -> Turn {
  match reclaim_all(&repo.git, &repo.params()) {
    Ok(reclaimed) => {
      for done in reclaimed.reclaimed {
        let action = format!("{:?}", done.action);
        match done.error {
          Some(error) => log(&format!("the host slots of {}: slot {}: {action} failed: {error}", repo.path.display(), done.n)),
          None => log(&format!("the host slots of {}: slot {}: {action}", repo.path.display(), done.n)),
        }
      }
      for deleted in reclaimed.deleted_refs {
        log(&format!("the host slots of {}: deleted {deleted}, which no run uses", repo.path.display()));
      }
    }
    Err(error) => log(&format!("cannot reclaim the host slots of {}: {error:#}", repo.path.display())),
  }
  {
    let mut fills = fills.lock().unwrap_or_else(PoisonError::into_inner);
    let fill = fills.entry(repo.path.clone()).or_default();
    let turn = Turn::of(fill.running, fill.not_before);
    if turn != Turn::Starts {
      return turn;
    }
    fill.running = true;
  }
  let fills = Arc::clone(fills);
  thread::spawn(in_current_span(move || {
    let filled = fill(&repo.git, &repo.params(), None);
    let mut fills = fills.lock().unwrap_or_else(PoisonError::into_inner);
    let state = fills.entry(repo.path.clone()).or_default();
    state.running = false;
    match filled {
      Ok(added) => {
        state.failures = 0;
        state.not_before = None;
        if !added.is_empty() {
          let numbers: Vec<u32> = added.iter().map(|slot| slot.n).collect();
          log(&format!("added the host slots {numbers:?} of {}", repo.path.display()));
        }
      }
      Err(error) => {
        let wait = FILL_BACKOFF[state.failures.min(FILL_BACKOFF.len() - 1)];
        state.failures += 1;
        state.not_before = Some(Instant::now() + wait);
        log(&format!(
          "cannot add the host slots of {}: {error:#}; again in {} min",
          repo.path.display(),
          wait.as_secs() / 60
        ));
      }
    }
  }));
  Turn::Starts
}

/// The relief of one tick, when due and none runs: on a thread of its own, the repositories `repos` one after the other
/// in one round (`ReliefRound`), so each volume is measured and relieved once, by the first repository on it. A relief
/// that leaves a volume below its minimum, or fails, makes the next one wait `RELIEF_BACKOFF`
fn relieve(repos: Vec<Repository>, relief: &Arc<Mutex<Relief>>, home: PathBuf) -> Turn {
  {
    let mut relief = relief.lock().unwrap_or_else(PoisonError::into_inner);
    let turn = Turn::of(relief.running, relief.not_before);
    if turn != Turn::Starts {
      return turn;
    }
    relief.running = true;
  }
  let relief = Arc::clone(relief);
  thread::spawn(in_current_span(move || {
    let skip_ahead = relief
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .ahead_not_before
      .is_some_and(|not_before| Instant::now() < not_before);
    let mut round = ReliefRound::default();
    let mut low = false;
    // the bytes that each prune ahead of the minimum of the round freed
    let mut ahead: Vec<u64> = Vec::new();
    for repo in &repos {
      let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX));
      match clean_idle_slots(&repo.git, &repo.params(), now_ms) {
        Ok(cleaned) => {
          for target in cleaned {
            let freed: u64 = target.cleaned.iter().map(|rule| rule.freed_bytes).sum();
            log(&format!("cleaned the host slot {} idle since its last run: {}", target.path, describe_size(freed)));
          }
        }
        Err(error) => log(&format!("cannot clean the idle host slots of {}: {error:#}", repo.path.display())),
      }
      for notes in expire_pool_notes(&repo.git, Path::new(&repo.dirs.git_common_dir), Some(&home)) {
        match &notes.error {
          None => log(&format!(
            "deleted the notes of the lease {} of {} returned past their keep: {}",
            notes.lease_id,
            notes.holder.as_deref().unwrap_or("no record"),
            describe_size(notes.bytes)
          )),
          Some(error) => log(&format!("cannot delete the notes of the lease {}: {error}", notes.lease_id)),
        }
      }
      let options = KeepFreeOptions {
        skip_ahead,
        cached_build: Some(&pool_disk::cached_build_bytes),
        space: None,
        // the host slots of every pool go after the loop, the coldest first whatever its repository
        skip_host_slots: true,
      };
      match keep_free(&repo.git, &repo.params(), &mut round, &options) {
        Ok(None) => {}
        Ok(Some(relieved)) if relieved.ahead.is_some() && ahead_freed(&relieved) == 0 => ahead.push(0),
        Ok(Some(relieved)) => {
          if relieved.ahead.is_some() {
            ahead.push(ahead_freed(&relieved));
          }
          let still_low = still_low(&relieved);
          low |= still_low;
          let mut line = relieved_line(&repo.path, &relieved, still_low);
          if still_low {
            // what `disk.json` measured last, without a walk of a slot: the relief walked the pools already
            match repo.disk_report(false, true) {
              Ok(report) => line.push_str(&holders_line(&report)),
              Err(refusal) => {
                line.push_str("; what holds the space is unknown: ");
                line.push_str(&refusal.to_string());
              }
            }
          }
          log(&line);
        }
        Err(error) => {
          low = true;
          log(&format!(
            "cannot keep the free space of the pools of {}: {error:#}; again in {} min",
            repo.path.display(),
            RELIEF_BACKOFF.as_secs() / 60
          ));
        }
      }
    }
    let params: Vec<_> = repos.iter().map(Repository::params).collect();
    let pools: Vec<HostPool<'_>> = repos.iter().zip(params).map(|(repo, params)| HostPool { git: &repo.git, params }).collect();
    match relieve_across(&pools, &lease_pool::free_space::available_bytes) {
      Ok(across) if !across.slots.is_empty() => {
        low |= across.after.is_some_and(|after| after < across.required);
        log(&across_line(&repos, &across));
      }
      Ok(_) => {}
      Err(error) => {
        low = true;
        log(&format!("cannot relieve the host slots of the pools: {error:#}"));
      }
    }
    let mut relief = relief.lock().unwrap_or_else(PoisonError::into_inner);
    relief.running = false;
    relief.not_before = low.then(|| Instant::now() + RELIEF_BACKOFF);
    relief.ahead_not_before = next_ahead(relief.ahead_not_before, &ahead, Instant::now());
  }));
  Turn::Starts
}

/// The line of a relief of the host slots of every pool (`relieve_across`): the free bytes before and the minimum, each
/// slot of each repository with what it freed or why it could not and the rule that took it (`ReliefRule`), and the
/// free bytes after
fn across_line(repos: &[Repository], across: &ReliefAcross) -> String {
  let slots: Vec<String> = across
    .slots
    .iter()
    .map(|(index, slot)| {
      let name = repos[*index]
        .path
        .file_name()
        .map_or_else(|| repos[*index].path.display().to_string(), |name| name.to_string_lossy().into_owned());
      match &slot.error {
        Some(error) => format!("{name} {} not ({}; {error})", slot.n, slot.rule.words()),
        None => format!("{name} {} {} ({})", slot.n, describe_size(slot.freed_bytes()), slot.rule.words()),
      }
    })
    .collect();
  format!(
    "the volume of the host slots had {} free, less than `branchdeck.leaseMinFree` {}: the idle host slots of every pool, used longest ago first, freed {}; now {} free",
    across.before.map_or_else(|| "unknown".to_owned(), describe_size),
    describe_size(across.required),
    slots.join(", "),
    across.after.map_or_else(|| "unknown".to_owned(), describe_size)
  )
}

/// The bytes that the prune ahead of the minimum of `relieved` freed: the left trash and the shrink
fn ahead_freed(relieved: &Relieved) -> u64 {
  relieved.ahead.map_or(0, |ahead| ahead.trash_freed) + relieved.shrunk.as_ref().map_or(0, Shrunk::freed_bytes)
}

/// Whether `relieved` left the volume below the minimum after every step of the relief, which makes the next relief
/// wait `RELIEF_BACKOFF`. A prune ahead (`Relieved::ahead`) that ended below the minimum took only its own steps: the
/// next round runs the whole relief at once
fn still_low(relieved: &Relieved) -> bool {
  relieved.ahead.is_none() && relieved.after.is_some_and(|after| after < relieved.required)
}

/// When the next prune ahead of the minimum may run, after a relief whose prunes ahead freed `freed` bytes each, at
/// `now`: at once after one that freed bytes, `AHEAD_BACKOFF` later after ones that freed nothing, and as before
/// (`previous`) when none ran. A prune ahead that freed nothing writes no line either
fn next_ahead(previous: Option<Instant>, freed: &[u64], now: Instant) -> Option<Instant> {
  if freed.iter().any(|bytes| *bytes > 0) {
    None
  } else if freed.is_empty() {
    previous
  } else {
    Some(now + AHEAD_BACKOFF)
  }
}

/// The line of a relief below the minimum free space of the volume of `repo`, or below the threshold of its prune ahead
/// (`Relieved::ahead`): what each step deleted, and whether the volume is `still_low` after all
fn relieved_line(repo: &Path, relieved: &Relieved, still_low: bool) -> String {
  let mut steps = Vec::new();
  if let Some(ahead) = relieved.ahead.filter(|ahead| ahead.trash_freed > 0) {
    steps.push(format!("deleted the trash that earlier deletes left, {}", describe_size(ahead.trash_freed)));
  }
  if relieved.swept {
    steps.push("deleted the trash of gone runs".to_string());
  }
  if !relieved.reclaimed.is_empty() {
    steps.push(format!(
      "reclaimed {} idle lease(s) whose work landed, their clean rules freed {}",
      relieved.reclaimed.len(),
      describe_size(relieved.reclaimed.iter().map(ReclaimedLease::freed_bytes).sum())
    ));
  }
  if let Some(trimmed) = relieved.trimmed.as_ref().filter(|trimmed| trimmed.freed_bytes() > 0) {
    steps.push(format!(
      "the trim deleted the Bazel output bases of gone workspaces, {}",
      describe_size(trimmed.freed_bytes())
    ));
  }
  if let Some(shrunk) = &relieved.shrunk {
    let pruned: Vec<String> = shrunk
      .leased
      .iter()
      .filter(|slot| slot.freed_bytes() > 0)
      .map(|slot| format!("{} ({}) {}", slot.name, slot.holder.as_deref().unwrap_or("no holder"), describe_size(slot.freed_bytes())))
      .collect();
    if !pruned.is_empty() {
      steps.push(format!("the prune of the leased slots by the cargo rules of their leases freed {}", pruned.join(", ")));
    }
    if !shrunk.building.is_empty() {
      let building: Vec<String> = shrunk.building.iter().map(|slot| format!("{} ({})", slot.name, slot.holder)).collect();
      steps.push(format!("left the leased slot(s) {} as cargo builds there", building.join(", ")));
    }
    if !shrunk.slots.is_empty() {
      let freed: u64 = shrunk.slots.iter().map(ShrunkSlot::freed_bytes).sum();
      steps.push(format!("the shrink freed {} of {} free slot(s)", describe_size(freed), shrunk.slots.len()));
    }
  }
  if let Some(evicted) = relieved.evicted.as_ref().filter(|evicted| evicted.removed_slots() > 0) {
    steps.push(format!(
      "the eviction deleted {} free slot(s), {}",
      evicted.removed_slots(),
      describe_size(evicted.freed_bytes())
    ));
  }
  if !relieved.host_slots.is_empty() {
    let slots: Vec<String> = relieved
      .host_slots
      .iter()
      .map(|slot| {
        let bases = if slot.output_bases.is_empty() {
          String::new()
        } else {
          format!(" with {} Bazel output base(s)", slot.output_bases.len())
        };
        let error = slot.error.as_ref().map_or_else(String::new, |error| format!(" ({error})"));
        format!("{} {}{bases}{error}", slot.n, describe_size(slot.freed_bytes()))
      })
      .collect();
    steps.push(format!("the idle host slots, used longest ago first, freed {}", slots.join(", ")));
  }
  let after = relieved.after.map_or_else(|| "unknown".to_string(), describe_size);
  let still = if still_low {
    format!(", still less than the minimum; the next relief in {} min", RELIEF_BACKOFF.as_secs() / 60)
  } else {
    String::new()
  };
  let below = relieved.ahead.map_or_else(
    || format!("less than `branchdeck.leaseMinFree` {}", describe_size(relieved.required)),
    |ahead| {
      format!(
        "less than {}, one and a half of `branchdeck.leaseMinFree` {}, below which the keeper prunes ahead of it",
        describe_size(ahead.threshold),
        describe_size(relieved.required)
      )
    },
  );
  format!(
    "the volume of the pools of {} had {} free, {below}: {}; now {after} free{still}",
    repo.display(),
    describe_size(relieved.before),
    if steps.is_empty() { "nothing to delete".to_string() } else { steps.join(", ") }
  )
}

/// What holds the space of a volume still below its minimum after a relief, from the disk report `report`: the largest
/// pools of the host, the largest slots of each, and what a person can do, as the relief deletes no slot that a lease
/// holds. A report without a measured byte names no pool
fn holders_line(report: &DiskReport) -> String {
  let mut pools: Vec<_> = report.pools.iter().filter(|pool| pool.bytes > 0).collect();
  pools.sort_by_key(|pool| std::cmp::Reverse(pool.bytes));
  let named: Vec<String> = pools
    .iter()
    .take(HOLDERS)
    .map(|pool| {
      let mut slots: Vec<_> = pool.slots.iter().filter(|slot| slot.bytes > 0).collect();
      slots.sort_by_key(|slot| std::cmp::Reverse(slot.bytes));
      let slots: Vec<String> = slots.iter().take(HOLDERS).map(|slot| format!("{} {}", slot.slot, describe_size(slot.bytes))).collect();
      let name = pool.repository.as_deref().unwrap_or(&pool.git_common_dir);
      let largest = if slots.is_empty() { String::new() } else { format!(" (largest: {})", slots.join(", ")) };
      format!("{name} {} in {} slot(s){largest}", describe_size(pool.bytes), pool.slots.len())
    })
    .collect();
  let held = if named.is_empty() {
    "no pool has measured bytes yet (`brd-host disk <host> --fresh` measures them)".to_owned()
  } else {
    format!("the pools that hold the most: {}", named.join("; "))
  };
  format!(
    "; {held}. The relief deleted all it may: the rest is held by leases, the host slots of runs among them. A person frees more by returning the leases that `brd lease status` names on the host, by `brd-host trim <host> --max <n>`, which deletes the free slots past n, or by moving a pool to a larger volume: `git -C <repository> config branchdeck.leasePool <dir>` on the host, whose new slots go there"
  )
}

#[cfg(test)]
#[path = "keeper_test.rs"]
mod keeper_test;
