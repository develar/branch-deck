//! The failed tests of a reading: which are new, what their history and their error say, which passed on the retry

use crate::event::{Failure, Happened, error_lines, silent_words, wake_words};
use crate::source::ReadError;
use crate::state::Known;
use domain_policy::failure_triage::{FailedTest, HistoryRun, Verdict, history_of, triage_test};
use patronus::client::{PatronusClient, TeamCityCheckDto};
use patronus::teamcity_cli::{TeamCityCli, TeamCityError};
use patronus::teamcity_failures::FailedTestRun;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tokio::task::JoinSet;
use tracing::{Instrument, warn};

/// The tests one reading asks the history of: a few seconds each, three at once. The rest wait for the next reading,
/// unless one of these wakes the agent, who then sees that more failed
pub const MAX_CHECKED_TESTS: usize = 40;

const PASSED: &str = "it passed on the retry";

/// What a reading asks `TeamCity` with
#[derive(Clone, Copy, Debug)]
pub struct Builds<'a> {
  pub cli: &'a TeamCityCli,
  pub server: &'a str,
  /// The branch the checks run on
  pub branch: &'a str,
  pub checks: &'a [TeamCityCheckDto],
}

impl<'a> Builds<'a> {
  /// The builds of the attempts in one of `statuses`
  pub(crate) fn of(&self, statuses: &[&str]) -> Vec<&'a str> {
    self
      .checks
      .iter()
      .flat_map(|check| &check.attempts)
      .filter(|attempt| statuses.contains(&attempt.status.as_str()))
      .map(|attempt| attempt.build_id.as_str())
      .collect()
  }
}

/// A failed test of the robot in one build configuration
struct Failed {
  key: String,
  name: String,
  /// The newest failed run
  last: FailedTestRun,
  builds: BTreeSet<u64>,
}

/// The tests that Patronus counts in a finished attempt, by the id of the attempt: it leaves out those it ignores
pub(crate) type CountedTests = HashMap<String, BTreeSet<String>>;

/// The configuration without the number of its batch: the retry may run a test in another batch
pub(crate) fn family(configuration: &str) -> &str {
  let base = configuration.trim_end_matches(|c: char| c.is_ascii_digit());
  base.strip_suffix('_').filter(|_| base.len() < configuration.len()).unwrap_or(configuration)
}

fn key_of(run: &FailedTestRun) -> String {
  format!("{}|{}", run.test, family(&run.build.configuration))
}

/// Decides the failed tests that are new since `known`, and those of them that failed on the retry. Answers what the
/// agent has to be told, and the builds with a failed test, whose other problems the tests explain
pub(crate) async fn read_failed_tests(
  builds: Builds<'_>,
  patronus: (&PatronusClient, &str),
  known: &mut BTreeMap<String, Known>,
  counted: &mut CountedTests,
) -> Result<(Vec<Happened>, BTreeSet<u64>), ReadError> {
  let Builds { cli, server, .. } = builds;
  let (running, failed) = (builds.of(&["RUNNING", "QUEUED"]), builds.of(&["FAILURE"]));
  let told: Vec<&str> = known.iter().filter(|(_, test)| is_told(Some(test))).filter_map(|(key, _)| key.split('|').next()).collect();
  let all = builds.of(&["RUNNING", "FAILURE", "SUCCESS"]);
  let (in_running, in_failed, passed) = tokio::join!(cli.failed_tests(server, &running), cli.failed_tests(server, &failed), cli.passed_tests(server, &told, &all));
  let (in_running, in_failed, passed) = (in_running?, in_failed?, passed?);
  let with_failed_test = in_running.iter().chain(&in_failed).map(|run| run.build.id).collect();
  let ended = by_key(in_failed.iter().cloned());
  let mut failed = by_key(in_running.into_iter().chain(in_failed));
  // Patronus says which failures it ignores once an attempt has ended
  if failed
    .values()
    .any(|failed| ended.contains_key(&failed.key) && (is_undecided(failed, known) || is_told(known.get(&failed.key))))
  {
    read_counted(builds, patronus, counted).await?;
  }
  let is_ignored = |key: &str| ended.get(key).is_some_and(|failed| !counted.values().any(|names| names.contains(&failed.name)));
  failed.retain(|key, _| !is_ignored(key));

  let mut happened = Vec::new();
  for (key, test) in known.iter_mut().filter(|(_, test)| is_told(Some(test))) {
    let newest = test.builds.iter().max().copied().unwrap_or_default();
    let fails_again = failed.get(key).is_some_and(|failed| failed.last.build.id > newest);
    let passes = passed.iter().any(|run| run.build.id > newest && key_of(run) == *key);
    let why = if is_ignored(key) {
      "Patronus ignores the failure"
    } else if passes && !fails_again {
      PASSED
    } else {
      continue;
    };
    test.gone = true;
    happened.push(Happened::NoLongerFails {
      name: test.name.clone(),
      why: why.to_string(),
    });
  }

  let mut candidates: Vec<Failed> = failed.into_values().filter(|failed| is_undecided(failed, known)).collect();
  let rest = candidates.split_off(candidates.len().min(MAX_CHECKED_TESTS));
  let candidates = without_passed(builds, &all, candidates, known).await?;
  let mut woke = false;
  for (failed, verdict, error) in decide(builds, candidates, known).await? {
    let why = match verdict {
      Verdict::Wake(wake) => wake_words(wake),
      Verdict::Silent(silent) => silent_words(silent),
    };
    let told = matches!(verdict, Verdict::Wake(_));
    if told {
      woke = true;
      happened.push(Happened::TestFailed {
        failure: Failure {
          name: failed.name.clone(),
          url: format!("{server}/build/{}", failed.last.build.id),
          why: why.clone(),
          error: error.as_deref().map_or_default(error_lines),
        },
      });
    }
    note(known, failed, told, why);
  }
  if woke {
    for failed in rest {
      let why = format!("not checked: more than {MAX_CHECKED_TESTS} tests failed at once");
      happened.push(Happened::TestFailed {
        failure: Failure {
          name: failed.name.clone(),
          url: format!("{server}/build/{}", failed.last.build.id),
          why: why.clone(),
          error: Vec::new(),
        },
      });
      note(known, failed, true, why);
    }
  }
  Ok((happened, with_failed_test))
}

/// The tests of `failed` that did not pass in a newer build; the others stay silent. A wait that starts late, or goes on
/// after a pause, finds a failure and its passed retry in the same reading
async fn without_passed(builds: Builds<'_>, all: &[&str], failed: Vec<Failed>, known: &mut BTreeMap<String, Known>) -> Result<Vec<Failed>, ReadError> {
  let ids: Vec<&str> = failed.iter().map(|failed| failed.last.test.as_str()).collect();
  let passed = builds.cli.passed_tests(builds.server, &ids, all).await?;
  let (gone, left): (Vec<Failed>, Vec<Failed>) = failed
    .into_iter()
    .partition(|failed| passed.iter().any(|run| run.build.id > failed.last.build.id && key_of(run) == failed.key));
  for failed in gone {
    note(known, failed, false, PASSED.to_string());
  }
  Ok(left)
}

/// Told to the agent, and still failing as far as it knows
fn is_told(test: Option<&Known>) -> bool {
  test.is_some_and(|test| test.told && !test.gone)
}

/// Not known yet, or failed once more since it stayed silent
fn is_undecided(failed: &Failed, known: &BTreeMap<String, Known>) -> bool {
  known
    .get(&failed.key)
    .is_none_or(|test| !is_told(Some(test)) && failed.builds.iter().any(|build| !test.builds.contains(build)))
}

fn note(known: &mut BTreeMap<String, Known>, failed: Failed, told: bool, why: String) {
  let test = known.entry(failed.key).or_default();
  let mut builds: BTreeSet<u64> = test.builds.iter().copied().collect();
  builds.extend(failed.builds);
  *test = Known {
    name: failed.name,
    builds: builds.into_iter().collect(),
    told,
    why,
    gone: false,
  };
}

fn by_key(runs: impl IntoIterator<Item = FailedTestRun>) -> BTreeMap<String, Failed> {
  let mut failed: BTreeMap<String, Failed> = BTreeMap::new();
  for run in runs {
    let key = key_of(&run);
    match failed.get_mut(&key) {
      Some(test) => {
        test.builds.insert(run.build.id);
        if run.build.id > test.last.build.id {
          test.last = run;
        }
      }
      None => {
        failed.insert(
          key.clone(),
          Failed {
            key,
            name: run.name.clone(),
            builds: BTreeSet::from([run.build.id]),
            last: run,
          },
        );
      }
    }
  }
  failed
}

/// Reads once the tests that Patronus counts in each finished attempt with a failure
async fn read_counted(builds: Builds<'_>, (patronus, token): (&PatronusClient, &str), counted: &mut CountedTests) -> Result<(), ReadError> {
  let attempts = builds.checks.iter().flat_map(|check| &check.attempts).filter(|attempt| attempt.status == "FAILURE");
  let mut reads = JoinSet::new();
  for id in attempts.filter_map(|attempt| attempt.id.clone()).filter(|id| !counted.contains_key(id)) {
    let (patronus, token) = (patronus.clone(), token.to_string());
    reads.spawn(async move { (patronus.get_attempt_details(&token, &id).await, id) }.in_current_span());
  }
  while let Some(read) = reads.join_next().await {
    let (details, id) = read.map_err(|e| ReadError::transient(format!("Cannot read the failed builds: {e}")))?;
    let tests = details?.builds.into_iter().flat_map(|build| build.failed_tests);
    counted.insert(id, tests.filter(|test| !test.is_ignored_failure).map(|test| test.name).collect());
  }
  Ok(())
}

/// The verdict of each test by its history on the branches of others and by its error
async fn decide(builds: Builds<'_>, failed: Vec<Failed>, known: &BTreeMap<String, Known>) -> Result<Vec<(Failed, Verdict, Option<String>)>, ReadError> {
  let mut reads = JoinSet::new();
  for (index, test) in failed.iter().enumerate() {
    let (cli, server) = (builds.cli.clone(), builds.server.to_string());
    let (id, occurrence) = (test.last.test.clone(), test.last.occurrence.clone());
    reads.spawn(async move { (index, tokio::join!(cli.test_history(&server, &id), cli.test_error(&server, &occurrence))) }.in_current_span());
  }
  let mut answers = HashMap::new();
  while let Some(read) = reads.join_next().await {
    let (index, (history, error)) = read.map_err(|e| ReadError::transient(format!("Cannot read the history of a test: {e}")))?;
    answers.insert(index, (unless_signed_out(history)?, unless_signed_out(error)?));
  }
  Ok(
    failed
      .into_iter()
      .enumerate()
      .map(|(index, test)| {
        let (history, error) = answers.remove(&index).unwrap_or_default();
        let history = history.map(|runs| {
          let runs = runs.iter().map(|run| HistoryRun {
            build: run.build,
            branch: run.branch.as_deref(),
            baseline: run.baseline,
            failed: run.failed,
          });
          history_of(runs, builds.branch)
        });
        let again = test.builds.len() > 1 || known.get(&test.key).is_some_and(|known| known.builds.iter().any(|build| !test.builds.contains(build)));
        let verdict = triage_test(FailedTest {
          history,
          error: error.as_deref(),
          again,
        });
        (test, verdict, error)
      })
      .collect(),
  )
}

/// What `TeamCity` answered, None when it did not: a failure whose history has no answer wakes and says so. A sign-in
/// that it refuses ends the wait instead
pub(crate) fn unless_signed_out<T>(answer: Result<T, TeamCityError>) -> Result<Option<T>, ReadError> {
  match answer {
    Ok(answer) => Ok(Some(answer)),
    Err(TeamCityError::SignedOut) => Err(TeamCityError::SignedOut.into()),
    Err(e) => {
      warn!(error = %e, "TeamCity did not answer about a failure");
      Ok(None)
    }
  }
}
