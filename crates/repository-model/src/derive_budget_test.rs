//! The time the view derives what its rows show, on the branches of the `branch_table_large` template of `pnpm
//! perf:table` (120 lone branches and three stacks of seven that fork, 141 rows, robots running on ten): the next step
//! and the node of every subject, as a flush of the session derives them twice (the readiness it asks, then the patch),
//! and the whole first patch of the view. Budgets of the derivation (docs/design/rendering-performance.md, B10 of
//! docs/design/rust-domain-authority.md): the CPU work of the test decides each (`test_utils::cpu_time::thread_work`: the
//! instructions the process retired on macOS, the CPU time of the thread on Linux and on a macOS without instruction
//! counters (a virtual machine, as the runners of CI), its cycles on Windows; `work_unit` says which), in units of a
//! reference work on that thread (`reference_work`), the median of several rounds. The derive runs on that thread alone
//! (no pool, no task). On macOS the count is of the work alone: the same build measures the same units on a quiet and on
//! a loaded machine (1.06 and 1.94 for each of 30 copies at once beside 16 busy loops, load 89–128), so a budget fails
//! only for more work. The time of Linux and the cycles of Windows grow on a loaded machine through the caches and the
//! memory it shares with the other processes (a first patch of 3.4–3.9 time units beside a full test run, 2.45–2.81
//! quiet): there a measurement over its budget is taken again, at most `REPEATS` times, the best of them decides; the
//! counts are printed.

use crate::action_view::{ActionSources, actions_of};
use crate::branch_table::{BranchTable, RemoteFact, RemoteFacts};
use crate::derive::{landed_states_of, next_steps_of, open_pull_requests_view, push_view, wanted_readiness};
use crate::facts::{FactResult, FactStore, Needs, Observation, RobotsRead, Seq};
use crate::state::View;
use crate::table::TableState;
use crate::table::table_test::{branch_status, grouped, run_sync, synced};
use domain_types::fixtures::{missing_approvals, pull_request, robot};
use domain_types::next_step::NextStepView;
use domain_types::patronus::{PatronusAvailability, PatronusRobot, PatronusRobotStatus, PatronusRobotsResult, ReviewReadiness};
use domain_types::pull_request::{PullRequest, PullRequestAvailability, PullRequestsResult};
use domain_types::repository_view::{BranchPatronus, LandingNeeds, PatronusView};
use domain_types::session::Demand;
use domain_types::stack::{BranchStack, StackBranchState, StackBranchUpdate};
use domain_types::{BranchSyncStatus, CommitSyncStatus, GroupedBranchInfo, SyncEvent};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;
use test_utils::cpu_time::{WorkUnit, thread_work, work_unit};

/// The budgets in units of the reference work (`reference_work`) on the same thread, the median of 21 rounds, debug
/// builds of 2026-11-10 (macOS: of 2026-11-25, in instructions). The ratio of a derive to the reference differs by system
/// and by counter: the heap of Windows makes the reference dearer, and an instruction counts no wait for the memory.
/// Each budget lies between the slowest run measured on its system and a derive that takes twice its CPU work (a spin of
/// as much again at the end of each derive; twice the instructions on macOS):
///
/// | | flush | patch | flush, twice | patch, twice |
/// |---|---|---|---|---|
/// | macOS arm64 (the developer Mac), instructions | 1.06–1.07 for 30 copies at once beside 16 busy loops | 1.94–1.95 | 2.12 | 3.88 |
/// | Linux arm64 (ubuntu 26.04 in the Docker of `OrbStack`) | 1.25–1.45; 0.97–1.65 for 60 copies, 30 at once | 2.23–2.52; 2.11–2.87 | 2.79–2.80 | 4.26–4.50 |
/// | Linux x86_64, 2026-12-25: app30 (Xeon 6338N, load 148) | 1.56–1.68 | 3.18–3.38 | | |
/// | Linux x86_64: the runner of CI, 2026-12-23 | 1.77–1.81 | 3.50–3.69 | | |
/// | Windows arm64 (the Parallels VM), in cycles | 1.04–1.16; 1.01–1.05 for 16 copies at once | 2.04–2.22; 1.94–2.05 | 2.12–2.13 | 4.17–4.18 |
/// | macOS arm64 (the developer Mac) in time, as without instruction counters, 2026-11-30, load 65–77 | 2.07–2.16 | 3.86–4.02 | | |
///
/// The x86 runner of CI with Windows was not measured: its budget is the one of arm64. A
/// macOS without instruction counters (a virtual machine, as the macOS runner of CI) counts the CPU time of the thread
/// (`work_unit`), where a derive costs more against the reference than on Linux: its budgets lie a third above the loaded
/// runs of the developer Mac, about twice the work of a quiet one (a quiet first patch measured 2.45–2.81 time units on
/// 2026-11-25; a flush of 1.13 and a patch of 2.12 instructions read 2.1 and 3.9 in its time under load).
///
/// The first is of the derivations of all rows of one flush; the second of the whole first patch of the view (every part
/// derived and compared from nothing, and the view moved to it): B10, 2 ms in a release build on the Mac Studio
fn budgets() -> (f64, f64) {
  match work_unit() {
    WorkUnit::Instructions => (1.5, 2.7),
    WorkUnit::Cycles => (1.55, 3.0),
    WorkUnit::Nanoseconds if cfg!(target_os = "macos") => (2.8, 5.4),
    WorkUnit::Nanoseconds if cfg!(target_arch = "x86_64") => (2.5, 4.8),
    WorkUnit::Nanoseconds => (2.1, 3.5),
  }
}
/// The rounds of the samples of the derives; the median decides
const RUNS: usize = 21;

pub(crate) fn at(seq: u32) -> Observation {
  Observation {
    seq: Seq(seq),
    inputs: 0,
    at: Duration::from_secs(u64::from(seq)),
    observed_at: seq,
  }
}

/// The facts of a session whose last sync answered `table`, at the first observation
pub(crate) fn synced_facts(table: &BranchTable) -> FactStore {
  let mut facts = FactStore::new();
  let _ = facts.table.answer(at(1), Ok(Arc::new(table.clone())));
  facts
}

/// Patronus answered `view` at `seq`, and the landing needs of `table` are none: the part as the session publishes it
pub(crate) fn answer_patronus(facts: &mut FactStore, seq: u32, view: PatronusView, table: &BranchTable) {
  answer_patronus_with_needs(facts, seq, view, table, Needs::new());
}

/// `answer_patronus`, the landing needs the check finds `needs`
pub(crate) fn answer_patronus_with_needs(facts: &mut FactStore, seq: u32, view: PatronusView, table: &BranchTable, needs: Needs) {
  assert!(facts.patronus.begin(u64::from(seq), Duration::from_secs(u64::from(seq))));
  facts.patronus.answer(at(seq), Ok(view));
  if let Some((inputs, _)) = facts.patronus.publish(table, None, &crate::patronus_view::ContentMemo::default()) {
    let _ = facts.patronus.needs_answer(inputs, Ok(needs));
    let _ = facts.patronus.publish(table, None, &crate::patronus_view::ContentMemo::default());
  }
}

fn stacked(name: &str, parent: &str) -> GroupedBranchInfo {
  GroupedBranchInfo {
    stack: Some(BranchStack {
      declared_parent: Some(parent.to_owned()),
      effective_base: Some(parent.to_owned()),
      ..BranchStack::default()
    }),
    ..grouped(name, &[&format!("{name}-2"), &format!("{name}-1")])
  }
}

/// The branches of the template, newest first: three stacks of seven that fork at their root, then 120 lone branches
fn branches() -> (Vec<GroupedBranchInfo>, Vec<StackBranchUpdate>) {
  let mut branches = Vec::new();
  let mut stacks = Vec::new();
  for stack in 0..3 {
    let root = format!("stack{stack}");
    let members: Vec<String> = std::iter::once(root.clone()).chain((1..=6).map(|member| format!("{root}-{member}"))).collect();
    // two lines of three on the root
    for member in (1..=6).rev() {
      let parent = if member == 1 || member == 4 { root.clone() } else { format!("{root}-{}", member - 1) };
      branches.push(stacked(&format!("{root}-{member}"), &parent));
    }
    branches.push(GroupedBranchInfo {
      stack: Some(BranchStack::default()),
      ..grouped(&root, &[&format!("{root}-2"), &format!("{root}-1")])
    });
    stacks.push(StackBranchUpdate {
      root: root.clone(),
      branch_name: format!("user/stack/{root}"),
      members,
      commit_count: 14,
      my_email: None,
      state: StackBranchState::Built,
      tip: Some(format!("{root}-stack-tip")),
      blocked_by: None,
      conflict: None,
      error: None,
      remote: None,
    });
  }
  for lone in 0..120 {
    branches.push(GroupedBranchInfo {
      stack: Some(BranchStack::default()),
      ..grouped(&format!("lone{lone:03}"), &[&format!("lone{lone:03}-1")])
    });
  }
  (branches, stacks)
}

/// The table after a sync of the template, and the facts of a session that answered everything: robots running on
/// ten branches, a pull request of every other branch, the readiness of every subject (one in three misses approvals)
pub(crate) fn session() -> (TableState, FactStore) {
  let (branches, stacks) = branches();
  let mut events = vec![SyncEvent::BranchesGrouped {
    branches: branches.clone(),
    baseline_branch: "origin/master".to_owned(),
    issue_groups: BTreeMap::new(),
    stack_parents: BTreeMap::new(),
    parked: BTreeMap::new(),
    needs: BTreeMap::new(),
    companions: Vec::new(),
    stack_branches: stacks.iter().map(|stack| stack.root.clone()).collect(),
    target_branch: None,
    head: String::new(),
    branch: String::new(),
    store_tips: domain_types::session::StoreTips::default(),
    landing: Box::default(),
    review_experimental: false,
  }];
  for branch in &branches {
    for commit in &branch.commits {
      events.push(synced(&branch.name, &commit.id, CommitSyncStatus::Created));
    }
    events.push(branch_status(&branch.name, BranchSyncStatus::Created));
  }
  events.extend(stacks.iter().cloned().map(|stack| SyncEvent::StackBranchUpdate(Box::new(stack))));
  let mut state = TableState::with_prefix("user");
  run_sync(&mut state, events);

  let tips: HashMap<String, String> = branches
    .iter()
    .map(|branch| (format!("user/virtual/{}", branch.name), format!("copy-{}", branch.commits[0].id)))
    .collect();
  let up_to_date = |tip: &str| RemoteFact {
    homes: Vec::new(),
    older_base: false,
    remote_tip: Some(tip.to_owned()),
    up_to_date: true,
    known: true,
    drops: 0,
    others: 0,
  };
  let remote = RemoteFacts {
    branches: branches
      .iter()
      .map(|branch| (branch.name.clone(), up_to_date(&format!("copy-{}", branch.commits[0].id))))
      .collect(),
    stacks: stacks
      .iter()
      .map(|stack| (stack.root.clone(), up_to_date(stack.tip.as_deref().unwrap_or_default())))
      .collect(),
  };
  let table = BranchTable {
    prefix: "user".to_owned(),
    baseline: "origin/master".to_owned(),
    branches: branches.clone(),
    tips,
    stack_branches: stacks,
    remote,
    ..BranchTable::default()
  };
  let mut facts = synced_facts(&table);
  let running: Vec<_> = branches
    .iter()
    .step_by(14)
    .take(10)
    .enumerate()
    .map(|(index, branch)| PatronusRobot {
      source_revision: Some(format!("copy-{}", branch.commits[0].id)),
      ..robot(&format!("r{index}"), Some(&branch.name), PatronusRobotStatus::Running, 10)
    })
    .collect();
  facts.apply(
    at(2),
    FactResult::Robots {
      read: RobotsRead::List { full: true },
      result: PatronusRobotsResult {
        availability: PatronusAvailability::Available,
        robots: running.clone(),
        github_repository: Some("acme/monorepo".to_owned()),
      },
    },
  );
  let view = PatronusView {
    branches: running
      .iter()
      .map(|robot| {
        let facts = BranchPatronus {
          robot_id: Some(robot.id.clone()),
          landing_needs: LandingNeeds::Known { refusals: Vec::new() },
          ..BranchPatronus::default()
        };
        (robot.branch_name.clone().unwrap_or_default(), facts)
      })
      .collect(),
    ..PatronusView::default()
  };
  answer_patronus(&mut facts, 3, view, &table);
  let open = branches
    .iter()
    .step_by(2)
    .enumerate()
    .map(|(number, branch)| (branch.name.clone(), pull_request(&branch.name, 100 + u32::try_from(number).unwrap_or(0))))
    .collect();
  facts.apply(at(4), listed_pull_requests(open));
  let demand = Demand {
    visible_branches: branches.iter().map(|branch| branch.name.clone()).collect(),
    visible_stacks: (0..3).map(|stack| format!("stack{stack}")).collect(),
    ..Demand::default()
  };
  let wanted = wanted_readiness(&state, &facts, "user", &demand);
  let robots = facts.robots.view().head.value.clone();
  facts.readiness.update(&state, facts.pull_requests.view(), robots.as_ref(), &demand, "user", &wanted);
  let answers = facts
    .readiness
    .digest()
    .subjects
    .iter()
    .enumerate()
    .map(|(index, subject)| crate::readiness_facts::ReadinessAnswer {
      subject: subject.clone(),
      result: Ok(domain_types::patronus::BranchReviewReadiness {
        branch_name: subject.ask.branch_name.clone(),
        tip: subject.ask.tip.clone(),
        requirement: None,
        readiness: if index % 3 == 0 {
          missing_approvals("Code Insight", Some(1))
        } else {
          ReviewReadiness::NotRequired
        },
      }),
    })
    .collect();
  facts.apply(at(5), FactResult::Readiness(answers));
  (state, facts)
}

/// A listing of `pull_requests` by branch in acme/monorepo on GitHub, nothing else of it
pub(crate) fn listed_pull_requests(pull_requests: BTreeMap<String, PullRequest>) -> FactResult {
  FactResult::PullRequests(PullRequestsResult {
    viewer_permission: None,
    merge_methods: None,
    availability: PullRequestAvailability::Available {
      owner: "acme".to_owned(),
      name: "monorepo".to_owned(),
    },
    pull_requests,
    stack_pull_requests: BTreeMap::new(),
    github_stacks: false,
    shown_reviews: BTreeMap::new(),
    closed_shown_reviews: None,
    merged_pull_requests: Vec::new(),
  })
}

/// The CPU work of this thread in one run of `derive` (`thread_work`)
fn sample(derive: &mut dyn FnMut()) -> u64 {
  let start = thread_work();
  derive();
  thread_work().saturating_sub(start)
}

/// What the derives took in units of the reference work
struct Units {
  flush: f64,
  patch: f64,
  /// The CPU work of the reference, the flush and the patch in the median round of the patch, for the line of the test
  work: [u64; 3],
}

/// The median over `RUNS` rounds of the CPU work of `flush` and of `patch`, each in units of the reference work right
/// before and right after it: a round is short, so it mostly runs on one core, and the mean of the two references
/// follows a move to a core of the other speed in its middle. A machine of two kinds of cores, or a virtual machine
/// whose host runs it on either, takes the derives and the reference about twice as long on the slower kind, and a
/// round apart from the others changes no median
fn units(flush: &mut dyn FnMut(), patch: &mut dyn FnMut()) -> Units {
  let mut rounds: Vec<[u64; 5]> = (0..RUNS)
    .map(|_| {
      let before = sample(&mut reference_work);
      let flushed = sample(flush);
      let between = sample(&mut reference_work);
      let patched = sample(patch);
      [before, flushed, between, patched, sample(&mut reference_work)]
    })
    .collect();
  // the derive at `at` against the mean of the references beside it
  #[expect(clippy::cast_precision_loss, reason = "a ratio of two counts of a few milliseconds of work")]
  let ratio = |round: &[u64; 5], at: usize| 2.0 * round[at] as f64 / (round[at - 1] + round[at + 1]).max(1) as f64;
  let median = |rounds: &mut Vec<[u64; 5]>, at: usize| {
    rounds.sort_by(|a, b| ratio(a, at).total_cmp(&ratio(b, at)));
    ratio(&rounds[RUNS / 2], at)
  };
  let flush_units = median(&mut rounds, 1);
  let patch_units = median(&mut rounds, 3);
  let round = rounds[RUNS / 2];
  Units {
    flush: flush_units,
    patch: patch_units,
    work: [u64::midpoint(round[2], round[4]), round[1], round[3]],
  }
}

/// How many times a measurement (`units`) is taken while it is over its budget: a loaded machine (a full test run beside
/// it, load 81 on the Studio of 20 cores) makes the derive dearer against the reference for a while, through the caches
/// and the memory both share with the other processes (a first patch of 3.63 units against 3.5 there, 2.58–3.11 beside
/// 38 spinning and copying processes); a derive of twice the work is over its budget in every one
const REPEATS: usize = 3;

/// The measurements of `flush` and `patch` (`units`), taken again while `within` says the last is over its budget, at
/// most `REPEATS`: they stop at the first within, so the last decides and the test takes the best of them; every one is
/// printed
fn units_within(flush: &mut dyn FnMut(), patch: &mut dyn FnMut(), within: impl Fn(&Units) -> bool) -> Vec<Units> {
  let mut measured = vec![units(flush, patch)];
  while measured.len() < REPEATS && !within(&measured[measured.len() - 1]) {
    measured.push(units(flush, patch));
  }
  measured
}

/// The units of each of `measured`, its flush and its patch, for the line of a test
fn repeats_of(measured: &[Units]) -> String {
  measured.iter().map(|units| format!("{:.2}/{:.2}", units.flush, units.patch)).collect::<Vec<_>>().join(", ")
}

/// The keys of `reference_work`
const REFERENCE_KEYS: usize = 2_000;

/// Work of a fixed size and of the kind a derive does, the unit of the budgets: branch names and commit ids as the keys
/// and values of a map, its clone and the comparison of the two. A machine or a build that derives slower does this
/// slower too, so a budget in this unit holds on every machine of the tests, and a slower derive fails it
fn reference_work() {
  let map: BTreeMap<String, Vec<String>> = (0..REFERENCE_KEYS)
    .map(|key| (format!("user/virtual/branch-{key:05}"), (0..4).map(|commit| format!("{key:08x}{commit:032x}")).collect()))
    .collect();
  let copy = std::hint::black_box(&map).clone();
  assert_eq!(std::hint::black_box(copy), map);
}

/// A flush derives the next step, the node and the actions of every row, the readiness it asks and the patch, within its
/// budget, and the whole first patch of the view within its own
#[test]
fn a_flush_derives_the_next_steps_of_the_141_rows_of_the_large_table_within_its_budget() {
  let (state, facts) = session();
  let open = open_pull_requests_view(
    "master",
    |name| state.branch(name).is_some(),
    |root| state.stack(root).is_some(),
    facts.pull_requests.view(),
    |_| None,
    "user",
    |_| None,
  );
  let landed = landed_states_of(&state, &facts);
  let steps = next_steps_of(&state, &facts, &open, &landed);
  assert_eq!(steps.len(), 141 + 3, "every row and every whole stack has a step");
  assert!(steps.values().any(|view| view.step.needs_readiness), "the readiness was asked and answered");
  let demand = Demand {
    visible_branches: state.order().to_vec(),
    ..Demand::default()
  };
  let pushes = push_view(&state.parts, &facts);
  let actions = |steps: &BTreeMap<String, NextStepView>| {
    let sources = ActionSources {
      prefix: "user",
      steps,
      pushes: &pushes,
      lands: &BTreeMap::new(),
      open_pull_requests: &open,
      landed: &landed,
      github_layers: &BTreeMap::new(),
    };
    actions_of(&state, &facts, &sources)
  };
  assert!(actions(&steps).len() >= 141 + 3, "every row and every whole stack has its actions");
  let (budget, patch_budget) = budgets();
  let work = work_unit().name();
  let repeats = units_within(
    &mut || {
      let _ = wanted_readiness(&state, &facts, "user", &demand);
      let steps = next_steps_of(&state, &facts, &open, &landed);
      let _ = actions(&steps);
    },
    &mut || {
      let mut view = View::new(1);
      let _ = view.diff(&state, &facts);
    },
    |units| units.flush <= budget && units.patch <= patch_budget,
  );
  let measured = &repeats[repeats.len() - 1];
  let (Units { flush, patch, .. }, [unit, flush_work, patch_work]) = (measured, measured.work);
  eprintln!(
    "CPU work of the thread, the median of {RUNS} rounds: the next steps and the actions of 141 rows per flush {flush:.2} units (budget {budget}); the first patch of the view {patch:.2} units (budget {patch_budget}); a round of the patch in {work}: the reference work {unit}, the flush {flush_work}, the patch {patch_work}; each measurement, flush/patch: {}",
    repeats_of(&repeats)
  );
  assert!(unit > 0, "the reference work counted no {work}: thread_work counts nothing on this system");
  assert!(*flush <= budget, "the next steps of a flush took {flush:.2} units, over the budget of {budget}");
  assert!(
    *patch <= patch_budget,
    "the first patch of the view took {patch:.2} units, over the budget of {patch_budget}"
  );
}

/// The budget of the view of the robots as they are (`patronus_view::view_of`) over `session` with 46 robots, made again
/// whenever the robots, the table or the remote branches change before their derivation answers, in units of the
/// reference work: the developer Mac measured 0.87–0.92 time units of a rebuild (about 2 ms in a debug build; 9.5 before
/// the view built the rules' input of the table once instead of once per branch), 0.22–0.23 of a publish over the view
/// it kept, twice the work 1.8; in instructions (2026-11-25) 0.49 of a rebuild, 0.13 of a publish, twice the work 0.98.
/// Linux and Windows were not measured: the time budget of macOS, whose ratios are the highest of the derive's
/// (`budgets`), also of a macOS that counts time (`work_unit`)
fn rebuild_budget() -> f64 {
  if work_unit() == WorkUnit::Instructions { 0.75 } else { 1.5 }
}

/// The view of the robots as they are over the 141 rows of `session` and 46 robots (10 running on branches, 3 on the
/// whole stacks, 33 merged on the tips of others) is made within its budget, and a publish of the same inputs and
/// answers reads the view it kept, making nothing again
#[test]
fn the_view_of_the_robots_as_they_are_is_made_again_within_its_budget() {
  use crate::facts::listed_robots;
  use crate::patronus_view::{ContentMemo, match_robots, view_of};
  use domain_types::fixtures::stack_robot;

  let (state, mut facts) = session();
  let table = facts.table.value().map(Arc::clone).unwrap();
  let mut robots = listed_robots(facts.robots.view());
  robots.extend(table.branches.iter().skip(1).step_by(4).take(33).enumerate().map(|(index, branch)| PatronusRobot {
    source_revision: Some(format!("copy-{}", branch.commits[0].id)),
    finish_time: Some(20 + u32::try_from(index).unwrap_or(0)),
    ..robot(&format!("m{index}"), Some(&branch.name), PatronusRobotStatus::Success, 10)
  }));
  robots.extend(table.stack_branches.iter().map(|stack| {
    stack_robot(
      &format!("whole-{}", stack.root),
      &stack.root,
      PatronusRobotStatus::Running,
      stack.tip.as_deref().unwrap_or_default(),
    )
  }));
  assert_eq!(robots.len(), 46);
  facts.apply(
    at(10),
    FactResult::Robots {
      read: RobotsRead::List { full: true },
      result: PatronusRobotsResult {
        availability: PatronusAvailability::Available,
        robots,
        github_repository: Some("acme/monorepo".to_owned()),
      },
    },
  );
  let now = facts.patronus_now(&state).unwrap();
  let memo = ContentMemo::default();
  let of = now.of();
  let view = view_of(&of, &match_robots(of.table, of.remote, of.robots), &memo);
  let landed = view.branches.values().filter(|facts| facts.landed_by.is_some()).count();
  assert!(landed >= 33, "the merged robots landed their branches and what they are built on: {landed}");
  let _ = facts.publish_patronus(&state);
  let rebuild_budget = rebuild_budget();
  let work = work_unit().name();
  let repeats = units_within(
    &mut || {
      let _ = view_of(&of, &match_robots(of.table, of.remote, of.robots), &memo);
    },
    &mut || {
      let _ = facts.publish_patronus(&state);
    },
    |units| units.flush <= rebuild_budget && units.patch < units.flush,
  );
  let measured = &repeats[repeats.len() - 1];
  let (
    Units {
      flush: rebuild, patch: publish, ..
    },
    [unit, rebuild_work, publish_work],
  ) = (measured, measured.work);
  eprintln!(
    "CPU work of the thread, the median of {RUNS} rounds: a rebuild of the view of 141 rows and 46 robots {rebuild:.2} units (budget {rebuild_budget}), a publish of the kept view {publish:.2} units; a round in {work}: the reference work {unit}, the rebuild {rebuild_work}, the publish {publish_work}; each measurement, rebuild/publish: {}",
    repeats_of(&repeats)
  );
  assert!(unit > 0, "the reference work counted no {work}: thread_work counts nothing on this system");
  assert!(
    *rebuild <= rebuild_budget,
    "a rebuild of the view took {rebuild:.2} units, over the budget of {rebuild_budget}"
  );
  assert!(*publish < *rebuild, "a publish of the same inputs reads the kept view: {publish:.2} units");
}
