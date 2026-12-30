use super::*;
use lease_pool::host_turn::{RECHECK, TurnParams, TurnRequest, read_live};
use pretty_assertions::assert_eq;
use test_utils::git_test_utils::TestRepo;
use test_utils::hermetic_git::HermeticGit;

/// What `here` runs in `checkout`, with a wait of `max_wait` and the command `command`
fn here_of<'a>(checkout: &'a Path, command: &'a [String], max_wait: Duration) -> Here<'a> {
  Here {
    checkout,
    dir: checkout,
    nice: None,
    affinity: "checkout-0123456789ab",
    group: None,
    priority: None,
    measure_as: None,
    max_wait,
    command,
  }
}

/// A checkout with a commit, and the home of an agent of its own. `here` runs in the test process, whose git reads the
/// global config of the machine: hermetic, so `branchdeck.hostRamDisk` of a host (the Studio's `4G`) attaches no RAM disk
/// in the home of the test, which nothing detaches once the home goes
fn checkout_and_home() -> (HermeticGit, TestRepo, tempfile::TempDir, Home) {
  let hermetic = HermeticGit::new();
  let repo = TestRepo::new();
  repo.create_commit("Add a", "a.txt", "a\n");
  let dir = tempfile::tempdir().unwrap();
  let home = Home::new(dir.path().to_path_buf());
  (hermetic, repo, dir, home)
}

fn words(words: &[&str]) -> Vec<String> {
  words.iter().map(|&word| word.to_owned()).collect()
}

/// A command of a checkout takes the heavy turn of a quiet host at once, runs in the checkout, answers its exit code,
/// and leaves the turn as it found it
#[test]
fn a_command_here_takes_the_turn_runs_in_its_checkout_and_gives_the_turn_back() {
  let (_hermetic, repo, _dir, home) = checkout_and_home();
  let command = words(&["sh", "-c", "pwd -P > ran.txt; exit 3"]);
  let mut said = Vec::new();
  let code = run(&home, &here_of(repo.path(), &command, Duration::from_secs(60)), &mut |line| said.push(line.to_owned())).unwrap();
  assert_eq!(code, 3, "{said:?}");
  let ran = std::fs::read_to_string(repo.path().join("ran.txt")).unwrap();
  assert_eq!(PathBuf::from(ran.trim()), repo.path().canonicalize().unwrap(), "it runs in the checkout");
  let table = read_live(&home.heavy_dir()).unwrap();
  assert!(table.holders.is_empty() && table.queue.is_empty(), "{table:?}");
  assert!(said.iter().any(|line| line.starts_with("the command used ")), "{said:?}");
}

/// The heavy turn of `home` of a host of 20 cores, held whole by a run without a measure of another checkout
fn hold_the_whole_host(home: &Home) -> PathBuf {
  let heavy = home.heavy_dir();
  std::fs::create_dir_all(&heavy).unwrap();
  let params = TurnParams {
    dir: &heavy,
    lock_timeout: Duration::from_secs(10),
    recheck: RECHECK,
    cores: 20,
    load_bound: lease_pool::host_turn::LOAD_BOUND,
    drain_bar: lease_pool::host_turn::DRAIN_BAR,
  };
  let pid = std::process::id();
  let holder_command = words(&["pnpm", "e2e"]);
  // a run without a measure takes the whole host
  let holder = TurnRequest {
    run: "holder-1",
    pid,
    process_started: sync_utils::process_scan::process_started(pid),
    repo: "/r",
    command: &holder_command,
    affinity: "checkout-holder",
    command_key: "key-of-e2e",
    expected: None,
    mean: None,
    exclusive: false,
    passed_wall: None,
    measure_as: None,
    expectation: None,
    group: None,
    priority: None,
    commit: "",
    measure_key: "",
    lane: None,
  };
  assert_eq!(lease_pool::host_turn::take(&params, &holder).unwrap(), TurnAnswer::Taken);
  heavy
}

/// The holders of the turn in `heavy`, and whether its queue is empty
fn holders_and_queue(heavy: &Path) -> (Vec<String>, bool) {
  let table = read_live(heavy).unwrap();
  (table.holders.iter().map(|holder| holder.ticket.run.clone()).collect(), table.queue.is_empty())
}

/// The command of a wait that ended without the turn never ran, and its ticket left the queue of `heavy`
fn never_ran_and_left_the_queue(checkout: &Path, heavy: &Path) {
  assert!(!checkout.join("ran.txt").exists(), "the command never ran");
  assert_eq!(holders_and_queue(heavy), (vec!["holder-1".to_owned()], true), "it left the queue");
}

/// A command of a checkout waits while a holder takes the whole host, and a wait whose time is up refuses with
/// `heavy_timeout` and leaves the queue
#[test]
fn a_command_here_waits_for_a_holder_of_the_whole_host_until_its_time_is_up() {
  let (_hermetic, repo, _dir, home) = checkout_and_home();
  let heavy = hold_the_whole_host(&home);
  let command = words(&["sh", "-c", "touch ran.txt"]);
  let refusal = run(&home, &here_of(repo.path(), &command, Duration::ZERO), &mut |_| {}).unwrap_err();
  assert_eq!(refusal.code, Code::HeavyTimeout, "{}", refusal.message);
  never_ran_and_left_the_queue(repo.path(), &heavy);
}

/// A stop signal while the command waits for the turn (a Ctrl+C) leaves the queue and exits 130; the command never runs
#[test]
fn a_stop_signal_in_the_wait_leaves_the_queue_and_exits_130() {
  let (_hermetic, repo, _dir, home) = checkout_and_home();
  let heavy = hold_the_whole_host(&home);
  let pid = std::process::id().to_string();
  let interrupt = std::thread::spawn(move || {
    std::thread::sleep(Duration::from_millis(500));
    sync_utils::child_process::windowless_command("kill").args(["-INT", &pid]).status().unwrap()
  });
  let command = words(&["sh", "-c", "touch ran.txt"]);
  let code = run(&home, &here_of(repo.path(), &command, Duration::from_secs(60)), &mut |_| {}).unwrap();
  assert!(interrupt.join().unwrap().success());
  assert_eq!(code, STOPPED);
  never_ran_and_left_the_queue(repo.path(), &heavy);
}

/// The command runs in the working directory of the caller, in a process group of its own, with the jobs of
/// `branchdeck.hostJobs`; the processes it leaves in its group end before `here` answers
#[test]
fn a_command_here_runs_in_the_working_directory_in_a_group_of_its_own_with_the_jobs_of_the_host() {
  let (_hermetic, repo, _dir, home) = checkout_and_home();
  test_utils::git_test_utils::append_config(repo.path(), &[("branchdeck.hostJobs", "3")]);
  let sub = repo.path().join("sub");
  std::fs::create_dir_all(&sub).unwrap();
  let script = "pwd -P > ran.txt; ps -o pgid= -p $$ > group.txt; echo \"$CARGO_BUILD_JOBS $NEXTEST_TEST_THREADS $BRD_HOST_JOBS\" > jobs.txt; sleep 60 & exit 0";
  let command = words(&["sh", "-c", script]);
  let here = Here {
    dir: &sub,
    ..here_of(repo.path(), &command, Duration::from_secs(60))
  };
  let mut said = Vec::new();
  assert_eq!(run(&home, &here, &mut |line| said.push(line.to_owned())).unwrap(), 0, "{said:?}");
  let read = |file: &str| std::fs::read_to_string(sub.join(file)).unwrap().trim().to_owned();
  assert_eq!(PathBuf::from(read("ran.txt")), sub.canonicalize().unwrap(), "it runs in the working directory");
  assert_eq!(read("jobs.txt"), "3 3 3");
  let group: u32 = read("group.txt").parse().unwrap();
  let own = sync_utils::child_process::windowless_command("ps")
    .args(["-o", "pgid=", "-p", &std::process::id().to_string()])
    .output()
    .unwrap();
  assert_ne!(group.to_string(), String::from_utf8_lossy(&own.stdout).trim(), "a group of its own");
  assert!(!crate::sys::group_alive(group), "the sleep it left in its group ended: {said:?}");
}

/// A command of `brd-host here` keeps its measures apart from a run of the same command, which runs in a slot under the
/// login environment
#[test]
fn the_measures_of_a_command_here_are_apart_from_a_run_of_it() {
  let command = words(&["cargo", "nextest", "run"]);
  let of = |here| TurnRun {
    run: "r",
    repo: "/r",
    affinity: "checkout-0123456789ab",
    command: &command,
    cores: 20,
    exclusive: false,
    fetch: &[],
    measure_as: None,
    group: None,
    priority: None,
    commit: "",
    assumed: sync_utils::cores::Cores(0),
    lane: None,
    here,
    background: false,
  };
  assert_eq!(of(true).measure_key(), format!("here {}", of(false).measure_key()));
  assert_eq!(of(true).program_key(), of(false).program_key().map(|key| format!("here {key}")));
}

/// The measures of a checkout go under its main repository: the parent of a `.git` common directory, so the leases of
/// one repository share them; a bare repository is its own
#[test]
fn the_measures_of_a_checkout_go_under_its_main_repository() {
  assert_eq!(main_repository("/Users/u/projects/accio/.git"), "/Users/u/projects/accio");
  assert_eq!(main_repository("/Users/u/repos/accio.git"), "/Users/u/repos/accio.git");
}
