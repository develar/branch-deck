//! The failed builds of a reading: a compilation wakes at once, another problem once the retry has it too

use crate::event::{Failure, Happened, error_lines, silent_words, wake_words};
use crate::failed_tests::{Builds, family, unless_signed_out};
use crate::source::ReadError;
use crate::state::Known;
use domain_policy::failure_triage::{FailedBuildProblem, HistoryRun, Silent, Verdict, history_of, is_compilation, triage_build};
use patronus::teamcity_failures::FailedChainBuild;
use std::collections::{BTreeMap, BTreeSet};

/// The type of the problem of a compilation
const COMPILATION: &str = "TC_COMPILATION_ERROR";

/// A problem of the builds of one configuration
struct Problem {
  key: String,
  kind: String,
  details: String,
  /// The newest build with it
  last: FailedChainBuild,
  builds: BTreeSet<u64>,
}

/// Decides the problems of the failed builds that are new since `known`; `with_failed_test` are the builds whose exit code
/// the failed tests explain
pub(crate) async fn read_failed_builds(builds: Builds<'_>, with_failed_test: &BTreeSet<u64>, known: &mut BTreeMap<String, Known>) -> Result<Vec<Happened>, ReadError> {
  let Builds { cli, server, .. } = builds;
  let failed = cli.failed_builds(server, &builds.of(&["RUNNING", "QUEUED", "FAILURE"])).await?;
  let mut happened = Vec::new();
  for problem in problems_of(failed, with_failed_test) {
    let decided = known.get(&problem.key);
    if decided.is_some_and(|known| known.told || problem.builds.iter().all(|build| known.builds.contains(build))) {
      continue;
    }
    let mut seen = problem.builds;
    seen.extend(decided.iter().flat_map(|known| &known.builds));
    let broken_on = if is_compilation(&problem.kind, &problem.details) {
      unless_signed_out(cli.configuration_failures(server, &problem.last.configuration).await)?.map(|failures| {
        let runs = failures.iter().map(|failure| HistoryRun {
          build: failure.build,
          branch: failure.branch.as_deref(),
          baseline: failure.baseline,
          failed: failure.problems.iter().any(|kind| kind == COMPILATION),
        });
        history_of(runs, builds.branch).branches
      })
    } else {
      None
    };
    let verdict = triage_build(FailedBuildProblem {
      kind: &problem.kind,
      details: &problem.details,
      broken_on,
      again: seen.len() > 1,
    });
    let (told, why) = match verdict {
      // nothing to tell: the tests or the build it needs say it
      Verdict::Silent(Silent::NotTheCode) => continue,
      Verdict::Silent(silent) => (false, silent_words(silent)),
      Verdict::Wake(wake) => (true, wake_words(wake)),
    };
    let name = format!("{} ({})", problem.last.name, problem.kind);
    if told {
      happened.push(Happened::BuildFailed {
        failure: Failure {
          name: name.clone(),
          url: format!("{server}/build/{}", problem.last.id),
          why: why.clone(),
          error: error_lines(&problem.details),
        },
      });
    }
    known.insert(
      problem.key,
      Known {
        name,
        builds: seen.into_iter().collect(),
        told,
        why,
        gone: false,
      },
    );
  }
  Ok(happened)
}

fn problems_of(failed: Vec<FailedChainBuild>, with_failed_test: &BTreeSet<u64>) -> Vec<Problem> {
  let mut problems: BTreeMap<String, Problem> = BTreeMap::new();
  for mut build in failed {
    for found in std::mem::take(&mut build.problems) {
      if with_failed_test.contains(&build.id) && !is_compilation(&found.kind, &found.details) {
        continue;
      }
      let key = format!("{}|{}", family(&build.configuration), found.kind);
      let problem = problems.entry(key.clone()).or_insert_with(|| Problem {
        key,
        kind: found.kind.clone(),
        details: found.details.clone(),
        last: build.clone(),
        builds: BTreeSet::new(),
      });
      problem.builds.insert(build.id);
      if build.id > problem.last.id {
        problem.last = build.clone();
        problem.details = found.details;
      }
    }
  }
  problems.into_values().collect()
}
