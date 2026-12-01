//! The lend of a host slot and the git of the host: the keeper fills and gives back the slots, a failed lend and a git
//! below its floor refuse the run, and a run and a `Have` wait while another process upgrades git. A test writes the
//! lend table under its lock, or fills the slots, as another process of the host would. A test of a backoff waits for
//! the round of the keeper that holds the fill or the relief back (`BD_HOST_TEST_KEEPER_ROUNDS`), never for a time

use super::{ALL_PHASES, Agent, World, events, eventually, write_script};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::lease_slot::STATE_DIR;
use git_ops::revs::repository_dirs;
use history_rewrite::repository_lock::lock_file;
use host_link::proto::{EstimateAsk, Reply, Request, RunSpec, Stream};
use lease_pool::host_slots::{HostSlotsParams, fill};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use sync_utils::fs_retry;
use sync_utils::process_scan::process_started;
use test_utils::git_test_utils::{TestRepo, append_config};

/// The line of a run that waits for an upgrade of git
const GIT_WAIT_LINE: &str = "brd-host: waiting for the upgrade of git on the host: `brew upgrade git` runs once no host slot is lent";

fn now_ms() -> u64 {
  u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).expect("after 1970").as_millis()).expect("a time in u64")
}

/// Changes the lend table of `repo` under its lock, as another process of the host would
fn edit_table(repo: &TestRepo, edit: impl FnOnce(&mut Value)) {
  let dir = repo.path().join(".git").join(STATE_DIR);
  fs::create_dir_all(&dir).expect("the state directory");
  let _lock = lock_file(dir.join("host-slots.lock"), Duration::from_secs(30), &|| {}).expect("the lock of the lend table");
  let file = dir.join("host-slots.json");
  let mut table = fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_else(|| json!({}));
  edit(&mut table);
  let written = dir.join("host-slots.json.edit");
  fs::write(&written, serde_json::to_vec_pretty(&table).expect("JSON")).expect("the table");
  fs_retry::rename(&written, &file).expect("the table in place");
}

/// Records an upgrade of git by a live process, this one, as `ensure_host_git` of another agent records it
fn record_live_upgrade(repo: &TestRepo) {
  let pid = std::process::id();
  edit_table(repo, |table| {
    table["git"] = json!({
      "kind": "upgrading",
      "owner": { "pid": pid, "process_started": process_started(pid) },
      "command": "brew upgrade git",
      "since_ms": 1,
    });
  });
}

/// Removes the record of the upgrade of git: Homebrew has ended
fn remove_upgrade(repo: &TestRepo) {
  edit_table(repo, |table| {
    if let Some(table) = table.as_object_mut() {
      table.remove("git");
    }
  });
}

impl Agent<'_> {
  /// The state of each host slot of `repo` in the lend table, as `Request::Slots` answers it
  fn slot_states(&self, repo: &Path) -> Vec<String> {
    let Reply::Slots { repositories } = self.reply(&Request::Slots) else {
      panic!("no slots");
    };
    repositories
      .iter()
      .filter(|repository| Path::new(&repository.repo) == repo)
      .flat_map(|repository| repository.table["slots"].as_array().cloned().unwrap_or_default())
      .map(|slot| slot["state"]["kind"].as_str().unwrap_or_default().to_owned())
      .collect()
  }

  /// The exit code of each run, as `Request::Runs` answers it
  fn exits(&self) -> Vec<(String, Option<i32>)> {
    let Reply::Runs { runs, .. } = self.reply(&Request::Runs { run: None }) else {
      panic!("no runs");
    };
    runs.into_iter().map(|run| (run.run, run.exit)).collect()
  }
}

impl World {
  /// Leases the host slots of `repo` in the pool of the home of the agent, with the git config of that home
  fn fill(&self, repo: &TestRepo) {
    let git = GitCommandExecutor::new()
      .with_env("GIT_CONFIG_GLOBAL", &self.home.path().join(".gitconfig").to_string_lossy())
      .with_env("GIT_CONFIG_NOSYSTEM", "1");
    let dirs = repository_dirs(&git, repo.path_str()).expect("the directories").expect("a repository");
    let params = HostSlotsParams {
      repository: &dirs,
      home: Some(self.home.path()),
      lock_timeout: Duration::from_mins(1),
      server_timeout: Duration::from_mins(1),
    };
    let filled = fill(&git, &params, None).expect("the fill");
    assert_eq!(filled.len(), 1, "{}", repo.path().display());
  }

  /// Writes the repository list of the agent, so the keeper keeps those repositories from the start of `serve`
  fn remember(&self, repos: &[&Path]) {
    let text: String = repos.iter().flat_map(|repo| [repo.display().to_string(), "\n".to_owned()]).collect();
    let file = self.home.path().join(".cache/brd-host/repos");
    fs::create_dir_all(file.parent().expect("a parent")).expect("the cache directory");
    fs::write(&file, text).expect("the repository list");
  }
}

/// A `Have` is a git user of the host, so it waits while another process upgrades git, and its heartbeats go on. The
/// upgrade ends at the third heartbeat, so the `Have` waited for it however late it came
#[test]
fn a_have_sends_heartbeats_while_it_waits_for_an_upgrade_of_git() {
  let world = World::new(1, &[]);
  let agent = world.serve_with(&[("BD_HOST_TEST_HEARTBEAT_MS", "100")]);
  record_live_upgrade(&world.repo);
  let (heartbeats, last) = agent.reply_beating(
    &Request::Have {
      repo: world.repo.path_str().to_owned(),
      commits: vec![world.repo.head()],
    },
    &mut |heartbeats| {
      if heartbeats == 3 {
        remove_upgrade(&world.repo);
      }
    },
  );
  assert_eq!(last, Reply::Have { commits: vec![world.repo.head()] });
  assert!(heartbeats >= 3, "{heartbeats} heartbeats");
}

/// Below `branchdeck.leaseMinFree` the keeper raises the free space itself, as a get would, and writes what it did: the
/// steps of the pools once per volume, then the idle host slots of every repository on it in one relief, the slot used
/// longest ago first whatever its repository, each a line. A volume still below the minimum after every step waits 15 min for the next
/// round.
///
/// The minimums come before `serve` starts: a round that read the minimum of one repository and not yet the one of the
/// other would relieve only one and make the other wait those 15 min. A get refuses below the minimum, so the test fills
/// the slots before, as another process of the host would, and `serve` keeps both repositories of the repository list
/// from its first round
#[test]
fn the_keeper_keeps_the_minimum_free_space_once_per_volume_and_waits_after_a_relief_that_left_it_low() {
  let world = World::new(1, &[]);
  let other = TestRepo::new();
  other.create_commit_with_files("first", &[("a.txt", "a\n")]);
  append_config(other.path(), &[("branchdeck.hostSlots", "1")]);
  thread::scope(|scope| {
    for repo in [&world.repo, &other] {
      scope.spawn(|| world.fill(repo));
    }
  });
  for repo in [&world.repo, &other] {
    append_config(repo.path(), &[("branchdeck.leaseMinFree", "1P")]);
  }
  world.remember(&[world.repo.path(), other.path()]);
  let agent = world.serve_with(&[("BD_HOST_TEST_KEEPER_MS", "100"), ("BD_HOST_TEST_KEEPER_ROUNDS", "1")]);
  eventually("a round that holds the next relief back", || world.serve_log().contains(", the relief waits"));
  let log = world.serve_log();
  assert_eq!(
    log.lines().filter(|logged| logged.contains("the volume of the pools of ")).count(),
    1,
    "one round, the steps of the pools once per volume; the next relief waits: {log}"
  );
  assert!(log.contains(", still less than the minimum; the next relief in 15 min"), "{log}");
  // the host slots of both repositories in one relief, the one used longest ago first whatever its repository
  let names = [&world.repo, &other].map(|repo| repo.path().file_name().expect("a name").to_string_lossy().into_owned());
  let across = log
    .lines()
    .find(|logged| logged.contains("the idle host slots of every pool, used longest ago first, freed "))
    .unwrap_or_else(|| panic!("no relief of the host slots: {log}"));
  assert!(
    across.contains("less than `branchdeck.leaseMinFree` 1048576.0 GiB")
      && names.iter().all(|name| across.contains(&format!("{name} 1 ")))
      && across.matches("(the coldest idle slot)").count() == 2,
    "{across}"
  );
  assert_eq!(agent.slot_states(world.repo.path()), ["idle"], "a host slot is a lease: cleaned, never trimmed");
}

/// The keeper fills the slots of a repository of the repository list without a run, and gives back the slot of a lend
/// whose process is gone. A failed fill of another repository waits 1 min before the next one, while the keeper goes on:
/// a round after the give-back holds that fill back
#[test]
fn the_keeper_fills_the_slots_and_backs_off_after_a_failed_fill() {
  let world = World::new(1, &[]);
  let broken = TestRepo::new();
  broken.create_commit_with_files("first", &[("a.txt", "a\n")]);
  append_config(broken.path(), &[("branchdeck.hostSlots", "many")]);
  world.remember(&[world.repo.path(), broken.path()]);
  let agent = world.serve_with(&[("BD_HOST_TEST_KEEPER_MS", "100"), ("BD_HOST_TEST_KEEPER_ROUNDS", "1")]);

  eventually("the keeper fills the slot", || agent.slot_states(world.repo.path()) == ["idle"]);
  let failed_fill = format!("cannot add the host slots of {}: ", broken.path().display());
  let failed = || world.serve_log().matches(&failed_fill).count();
  eventually("the failed fill", || failed() >= 1);
  assert!(world.serve_log().contains("; again in 1 min"), "{}", world.serve_log());

  // the slot is lent to a process that is gone
  let mut gone = Command::new("/usr/bin/true").spawn().expect("a process");
  gone.wait().expect("its end");
  let pid = gone.id();
  edit_table(&world.repo, |table| {
    table["slots"][0]["state"] = json!({"kind": "lent", "run": "gone-1", "pid": pid, "process_started": 1, "since_ms": now_ms()});
  });
  let gave_back = format!("the host slots of {}: slot 1: GaveBack", world.repo.path().display());
  eventually("the keeper gives the abandoned slot back", || {
    world.serve_log().contains(&gave_back) && agent.slot_states(world.repo.path()) == ["idle"]
  });
  let held_back = format!("the fill of {} waits", broken.path().display());
  eventually("a round after the give-back that holds the failed fill back", || {
    let log = world.serve_log();
    log.find(&gave_back).is_some_and(|at| log[at..].contains(&held_back))
  });
  assert_eq!(failed(), 1, "the keeper ticked every 100 ms, but a failed fill waits 1 min: {}", world.serve_log());
}

impl Agent<'_> {
  /// The slot limit that the estimate of a run of `repo` tells (`Estimate::slots`)
  fn estimated_slots(&self, repo: &TestRepo) -> Option<u32> {
    let reply = self.reply(&Request::Estimate(EstimateAsk {
      repo: repo.path_str().to_owned(),
      command: vec!["true".to_owned()],
      heavy: true,
      ..EstimateAsk::default()
    }));
    let Reply::Estimate(estimate) = reply else {
      panic!("no estimate: {reply:?}");
    };
    estimate.slots
  }
}

/// A host that keeps no slot for the runs of the repository, by `branchdeck.hostSlots` 0 or by a shrink limit of 0,
/// refuses the start of a heavy run at once with `no_slots`, which names the limit and the command that raises it:
/// nothing ran, no run directory, no heavy turn. Its estimate tells 0 slots, so a set chooses another member; a host
/// that keeps a slot tells its limit
#[test]
fn a_host_without_a_slot_for_the_repository_refuses_the_run_at_once_with_no_slots() {
  let world = World::new(0, &[]);
  let agent = world.serve();
  let heavy = |run: &str| RunSpec {
    heavy: true,
    ..world.spec(run, "true")
  };
  let refused = agent.reply(&Request::Start(heavy("9-1")));
  assert!(
    matches!(&refused, Reply::Refused { code, message } if code == "no_slots"
      && message.contains(&format!("`branchdeck.hostSlots` is 0 (`git -C {} config branchdeck.hostSlots 4` on the host raises it)", world.repo.path_str()))
      && !message.contains("shrink")),
    "{refused:?}"
  );
  assert!(!world.run_dir("9-1").exists(), "nothing ran");
  assert_eq!(agent.estimated_slots(&world.repo), Some(0));

  let shrunk = World::new(1, &[]);
  edit_table(&shrunk.repo, |table| table["limit"] = json!(0));
  let agent = shrunk.serve();
  let refused = agent.reply(&Request::Start(RunSpec {
    heavy: true,
    ..shrunk.spec("9-2", "true")
  }));
  assert!(
    matches!(&refused, Reply::Refused { code, message } if code == "no_slots"
      && message.contains(&format!("the last shrink kept 0 slots (`brd-host slots --local -C {} --shrink 4` on the host raises it)", shrunk.repo.path_str()))
      && !message.contains("hostSlots")),
    "{refused:?}"
  );
  assert!(!shrunk.run_dir("9-2").exists(), "nothing ran");
  assert_eq!(agent.estimated_slots(&shrunk.repo), Some(0));
  edit_table(&shrunk.repo, |table| table["limit"] = json!(3));
  assert_eq!(agent.estimated_slots(&shrunk.repo), Some(1), "the smaller of the two");
  agent.start(shrunk.spec("9-3", "true"));
  assert_eq!(agent.follow("9-3").end, Reply::Exit { code: 0 });
}

#[test]
fn a_failed_lend_refuses_the_run_with_lease_failed() {
  let world = World::new(1, &[]);
  let table = world.repo.path().join(".git").join(STATE_DIR).join("host-slots.json");
  fs::create_dir_all(table.parent().expect("a parent")).expect("the state directory");
  fs::write(&table, "{ the table is broken").expect("a broken table");
  let agent = world.serve();
  agent.start(world.spec("7-1", "true"));
  let followed = agent.follow("7-1");
  assert!(
    matches!(&followed.end, Reply::Refused { code, message } if code == "lease_failed" && message.contains("host-slots.json")),
    "{followed:?}"
  );
  assert_eq!(followed.phase_names(), ["slot"]);
  assert_eq!(agent.exits(), [("7-1".to_owned(), Some(255))]);
}

/// A git of the host below its floor, on a host without Homebrew, ends a run with `old_git` and the hint of Branch Deck,
/// and the keeper logs the refusal of its ensure
#[test]
fn a_git_below_the_floor_ends_the_run_with_old_git_and_the_hint_of_bd() {
  let world = World::new(1, &[]);
  let agent = world.serve_with(&[("BD_TEST_HOST_MIN_VERSION", "99.0.0"), ("BD_TEST_HOST_BREW", "none")]);
  agent.start(world.spec("8-1", "true"));
  let followed = agent.follow("8-1");
  let hint = "older than 99.0.0, the floor of a host of remote runs";
  assert!(
    matches!(&followed.end, Reply::Refused { code, message } if code == "old_git" && message.contains(hint)),
    "{followed:?}"
  );
  assert_eq!(followed.phase_names(), ["slot"]);
  assert_eq!(agent.exits(), [("8-1".to_owned(), Some(255))]);
  eventually("the refusal of the ensure in the log", || {
    let log = world.serve_log();
    log.contains("the git of the host stays below its floor: ") && log.contains(hint)
  });
}

/// While another process upgrades the git of the host, a run waits in the phase `git` and says why. Then its command
/// finds the git of the host first in `PATH`, and the line before the command names its version
#[test]
fn a_run_waits_while_homebrew_upgrades_git_and_its_command_gets_the_git_of_the_host() {
  let world = World::new(1, &[]);
  let agent_path = std::env::var_os("PATH").expect("a PATH");
  let real = lease_pool::host_git::which("git", &agent_path).expect("a git on the PATH of the test");
  let git_bin = world.home.path().join("host-git/bin");
  fs::create_dir_all(&git_bin).expect("the directory of the git of the host");
  write_script(
    &git_bin.join("git"),
    &format!(
      "#!/bin/sh\ncase $1 in version|--version) echo 'git version 99.0.0'; exit 0 ;; esac\nexec '{}' \"$@\"\n",
      real.display()
    ),
  );
  let path = format!("{}:{}", git_bin.display(), agent_path.to_string_lossy());
  let agent = world.serve_with(&[("PATH", &path), ("BD_TEST_HOST_BREW", "none")]);
  record_live_upgrade(&world.repo);
  agent.start(world.spec("9-1", "command -v git"));
  eventually("the wait of the run", || events(&world, "9-1").contains(GIT_WAIT_LINE.trim_start_matches("brd-host: ")));
  thread::sleep(Duration::from_millis(500));
  remove_upgrade(&world.repo);

  let followed = agent.follow("9-1");
  assert_eq!(followed.end, Reply::Exit { code: 0 }, "{}", agent.dump("9-1"));
  assert_eq!(followed.of(Stream::Stdout), [git_bin.join("git").to_str().expect("UTF-8")]);
  assert!(followed.lines.iter().any(|(_, text)| text == GIT_WAIT_LINE), "{followed:?}");
  assert!(followed.start_line().contains(", git 99.0.0, "), "{followed:?}");
  assert!(followed.phase_ms("git") >= 500, "{followed:?}");
  let mut phases = vec!["git"];
  phases.extend(ALL_PHASES);
  assert_eq!(followed.phase_names(), phases);
}
