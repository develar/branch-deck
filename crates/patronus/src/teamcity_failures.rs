//! What TeamCity knows of the builds of a robot while they still run, through the `teamcity` CLI of the user
//! (`teamcity api`, the REST API): the failed tests, the failed builds with their problems, the history of a test. One
//! request reads all the builds of a robot. Read only, and every read says why it has no answer: "no failed test"
//! never stands for "TeamCity did not answer".

use crate::teamcity_cli::{TeamCityCli, TeamCityError};
use serde::Deserialize;
use std::fmt::Write;
use tracing::instrument;

/// Failed tests of one read: a robot with more has a failure of another kind
const MAX_FAILED_TESTS: usize = 300;
/// Failed builds of one read
const MAX_FAILED_BUILDS: usize = 300;
/// The runs of a test its history reads: a few days of a test that every robot runs
const HISTORY_RUNS: usize = 300;
/// The failed builds of a configuration that `configuration_failures` reads
const CONFIGURATION_BUILDS: usize = 100;
/// The queued builds of one robot
const QUEUED_BUILDS: usize = 500;

/// A failed test of a build that may still run
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailedTestRun {
  /// The id of the occurrence, which `test_error` takes
  pub occurrence: String,
  /// The id of the test in every build
  pub test: String,
  pub name: String,
  pub build: TestBuild,
}

/// The build a test ran in: a batch of a check, not the check
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestBuild {
  pub id: u64,
  pub configuration: String,
}

/// A failed build of the chain of a check, without the composite ones
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailedChainBuild {
  pub id: u64,
  pub configuration: String,
  pub name: String,
  pub url: String,
  /// Those that are not muted
  pub problems: Vec<ChainBuildProblem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainBuildProblem {
  /// e.g. `TC_COMPILATION_ERROR`, `TC_FAILED_TESTS`, `UPDATE_SOURCES`
  pub kind: String,
  pub details: String,
}

/// One run of a test on some branch
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestRun {
  pub build: u64,
  /// None without one: the default branch
  pub branch: Option<String>,
  /// On the default branch of the project (master)
  pub baseline: bool,
  pub failed: bool,
}

/// A build in the queue
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueuedBuild {
  pub id: u64,
  pub name: String,
  pub url: String,
  /// The text of `TeamCity`; empty without one
  pub wait_reason: String,
}

/// What can run a queued build; None: the answer did not say
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Runners {
  pub agents: Option<u32>,
  pub cloud_images: Option<u32>,
}

/// A failed build of a configuration on some branch
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationFailure {
  pub build: u64,
  /// None without one: the default branch
  pub branch: Option<String>,
  pub baseline: bool,
  /// The types of its problems, e.g. `TC_COMPILATION_ERROR`
  pub problems: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TestOccurrencesDto {
  #[serde(default)]
  test_occurrence: Vec<TestOccurrenceDto>,
}

#[derive(Deserialize)]
struct TestOccurrenceDto {
  id: String,
  name: String,
  test: TestRefDto,
  build: TestBuildDto,
}

#[derive(Deserialize)]
struct TestRefDto {
  id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TestBuildDto {
  id: u64,
  build_type_id: String,
}

#[derive(Deserialize)]
struct BuildsDto {
  #[serde(default)]
  build: Vec<ChainBuildDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChainBuildDto {
  id: u64,
  build_type_id: String,
  #[serde(default)]
  web_url: String,
  #[serde(default)]
  build_type: Option<BuildTypeDto>,
  #[serde(default)]
  problem_occurrences: Option<ProblemOccurrencesDto>,
}

#[derive(Deserialize)]
struct BuildTypeDto {
  name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProblemOccurrencesDto {
  #[serde(default)]
  problem_occurrence: Vec<ProblemOccurrenceDto>,
}

#[derive(Deserialize)]
struct ProblemOccurrenceDto {
  #[serde(rename = "type")]
  kind: String,
  #[serde(default)]
  details: Option<String>,
  #[serde(default)]
  muted: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryDto {
  #[serde(default)]
  test_occurrence: Vec<HistoryRunDto>,
}

#[derive(Deserialize)]
struct HistoryRunDto {
  status: String,
  build: HistoryBuildDto,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryBuildDto {
  id: u64,
  #[serde(default)]
  branch_name: Option<String>,
  #[serde(default)]
  default_branch: bool,
}

#[derive(Deserialize)]
struct ConfigurationBuildsDto {
  #[serde(default)]
  build: Vec<ConfigurationBuildDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConfigurationBuildDto {
  #[serde(flatten)]
  build: HistoryBuildDto,
  #[serde(default)]
  problem_occurrences: Option<ProblemOccurrencesDto>,
}

#[derive(Deserialize)]
struct QueueDto {
  #[serde(default)]
  build: Vec<QueuedBuildDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueuedBuildDto {
  id: u64,
  build_type_id: String,
  #[serde(default)]
  web_url: String,
  #[serde(default)]
  build_type: Option<BuildTypeDto>,
  #[serde(default)]
  wait_reason: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RunnersDto {
  #[serde(default)]
  compatible_agents: Option<CountDto>,
  #[serde(default)]
  compatible_cloud_images: Option<CountDto>,
}

#[derive(Deserialize)]
struct CountDto {
  #[serde(default)]
  count: Option<u32>,
}

#[derive(Deserialize)]
struct DetailsDto {
  #[serde(default)]
  details: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BranchDto {
  #[serde(default)]
  branch_name: Option<String>,
}

impl TeamCityCli {
  /// The branch a build runs on, `refs/patronus/<owner>-<robot>/checks` for a check of a robot; None on the default one
  ///
  /// # Errors
  /// `TeamCityError`
  #[instrument(skip(self))]
  pub async fn build_branch(&self, server: &str, build: &str) -> Result<Option<String>, TeamCityError> {
    let build: BranchDto = self.api(server, &format!("/app/rest/builds/id:{build}?fields=branchName")).await?;
    Ok(build.branch_name)
  }

  /// The failed tests of `builds` and of the chains below them, without the muted and the ignored ones, as far as the
  /// builds ran
  ///
  /// # Errors
  /// `TeamCityError`
  #[instrument(skip(self, builds), fields(builds = builds.len()))]
  pub async fn failed_tests(&self, server: &str, builds: &[&str]) -> Result<Vec<FailedTestRun>, TeamCityError> {
    if builds.is_empty() {
      return Ok(Vec::new());
    }
    let path = format!(
      "/app/rest/testOccurrences?locator=build:({}),status:FAILURE,muted:false,ignored:false,count:{MAX_FAILED_TESTS}&fields=testOccurrence(id,name,test(id),build(id,buildTypeId))",
      items(builds)
    );
    let answer: TestOccurrencesDto = self.api(server, &path).await?;
    Ok(answer.test_occurrence.into_iter().map(FailedTestRun::from).collect())
  }

  /// The runs of `tests` that passed in `builds` and the chains below them
  ///
  /// # Errors
  /// `TeamCityError`
  #[instrument(skip(self, tests, builds), fields(tests = tests.len(), builds = builds.len()))]
  pub async fn passed_tests(&self, server: &str, tests: &[&str], builds: &[&str]) -> Result<Vec<FailedTestRun>, TeamCityError> {
    if tests.is_empty() || builds.is_empty() {
      return Ok(Vec::new());
    }
    let path = format!(
      "/app/rest/testOccurrences?locator=test:({}),build:({}),status:SUCCESS,count:{MAX_FAILED_TESTS}&fields=testOccurrence(id,name,test(id),build(id,buildTypeId))",
      items(tests),
      items(builds)
    );
    let answer: TestOccurrencesDto = self.api(server, &path).await?;
    Ok(answer.test_occurrence.into_iter().map(FailedTestRun::from).collect())
  }

  /// The failed builds of `builds` and of the chains below them, running ones included
  ///
  /// # Errors
  /// `TeamCityError`
  #[instrument(skip(self, builds), fields(builds = builds.len()))]
  pub async fn failed_builds(&self, server: &str, builds: &[&str]) -> Result<Vec<FailedChainBuild>, TeamCityError> {
    if builds.is_empty() {
      return Ok(Vec::new());
    }
    let path = format!(
      "/app/rest/builds?locator=defaultFilter:false,state:any,status:FAILURE,composite:false,snapshotDependency:(to:({}),includeInitial:true),count:{MAX_FAILED_BUILDS}&fields=build(id,buildTypeId,webUrl,buildType(name),problemOccurrences(problemOccurrence(type,muted,details)))",
      items(builds)
    );
    let answer: BuildsDto = self.api(server, &path).await?;
    Ok(answer.build.into_iter().map(FailedChainBuild::from).collect())
  }

  /// The last runs of a test on every branch, in no order
  ///
  /// # Errors
  /// `TeamCityError`
  #[instrument(skip(self))]
  pub async fn test_history(&self, server: &str, test: &str) -> Result<Vec<TestRun>, TeamCityError> {
    let path =
      format!("/app/rest/testOccurrences?locator=test:(id:{test}),branch:(default:any),count:{HISTORY_RUNS}&fields=testOccurrence(status,build(id,branchName,defaultBranch))");
    let answer: HistoryDto = self.api(server, &path).await?;
    Ok(answer.test_occurrence.into_iter().map(TestRun::from).collect())
  }

  /// The last failed builds of a configuration on every branch
  ///
  /// # Errors
  /// `TeamCityError`
  #[instrument(skip(self))]
  pub async fn configuration_failures(&self, server: &str, configuration: &str) -> Result<Vec<ConfigurationFailure>, TeamCityError> {
    let path = format!(
      "/app/rest/builds?locator=buildType:(id:{configuration}),branch:(default:any),state:any,status:FAILURE,count:{CONFIGURATION_BUILDS}&fields=build(id,branchName,defaultBranch,problemOccurrences(problemOccurrence(type)))"
    );
    let answer: ConfigurationBuildsDto = self.api(server, &path).await?;
    Ok(answer.build.into_iter().map(ConfigurationFailure::from).collect())
  }

  /// The queued builds on `branch`
  ///
  /// # Errors
  /// `TeamCityError`
  #[instrument(skip(self))]
  pub async fn queued_builds(&self, server: &str, branch: &str) -> Result<Vec<QueuedBuild>, TeamCityError> {
    let path = format!(
      "/app/rest/builds?locator=defaultFilter:false,state:queued,branch:(name:{branch}),count:{QUEUED_BUILDS}&fields=build(id,buildTypeId,webUrl,buildType(name),waitReason)"
    );
    let answer: QueueDto = self.api(server, &path).await?;
    Ok(answer.build.into_iter().map(QueuedBuild::from).collect())
  }

  /// How many agents and cloud images can run a queued build
  ///
  /// # Errors
  /// `TeamCityError`, also when the build has left the queue
  #[instrument(skip(self))]
  pub async fn runners(&self, server: &str, build: u64) -> Result<Runners, TeamCityError> {
    let path = format!("/app/rest/buildQueue/id:{build}?fields=compatibleAgents(count),compatibleCloudImages(count)");
    let answer: RunnersDto = self.api(server, &path).await?;
    Ok(Runners {
      agents: answer.compatible_agents.and_then(|agents| agents.count),
      cloud_images: answer.compatible_cloud_images.and_then(|images| images.count),
    })
  }

  /// What a failed run of a test printed: its error and the stack trace, up to megabytes
  ///
  /// # Errors
  /// `TeamCityError`
  #[instrument(skip(self))]
  pub async fn test_error(&self, server: &str, occurrence: &str) -> Result<String, TeamCityError> {
    let answer: DetailsDto = self.api(server, &format!("/app/rest/testOccurrences/{occurrence}?fields=details")).await?;
    Ok(answer.details)
  }
}

/// The locator of any of `ids`
fn items(ids: &[&str]) -> String {
  ids.iter().enumerate().fold(String::new(), |mut locator, (index, id)| {
    let comma = if index == 0 { "" } else { "," };
    let _ = write!(locator, "{comma}item:(id:{id})");
    locator
  })
}

impl From<TestOccurrenceDto> for FailedTestRun {
  fn from(dto: TestOccurrenceDto) -> Self {
    Self {
      occurrence: dto.id,
      test: dto.test.id,
      name: dto.name,
      build: TestBuild {
        id: dto.build.id,
        configuration: dto.build.build_type_id,
      },
    }
  }
}

impl From<ChainBuildDto> for FailedChainBuild {
  fn from(dto: ChainBuildDto) -> Self {
    let problems = dto.problem_occurrences.map_or_default(|problems| problems.problem_occurrence);
    Self {
      id: dto.id,
      name: dto.build_type.map_or_else(|| dto.build_type_id.clone(), |build_type| build_type.name),
      configuration: dto.build_type_id,
      url: dto.web_url,
      problems: problems
        .into_iter()
        .filter(|problem| !problem.muted)
        .map(|problem| ChainBuildProblem {
          kind: problem.kind,
          details: problem.details.unwrap_or_default(),
        })
        .collect(),
    }
  }
}

impl From<QueuedBuildDto> for QueuedBuild {
  fn from(dto: QueuedBuildDto) -> Self {
    Self {
      id: dto.id,
      name: dto.build_type.map_or(dto.build_type_id, |build_type| build_type.name),
      url: dto.web_url,
      wait_reason: dto.wait_reason,
    }
  }
}

impl From<HistoryRunDto> for TestRun {
  fn from(dto: HistoryRunDto) -> Self {
    Self {
      build: dto.build.id,
      branch: dto.build.branch_name,
      baseline: dto.build.default_branch,
      failed: dto.status == "FAILURE",
    }
  }
}

impl From<ConfigurationBuildDto> for ConfigurationFailure {
  fn from(dto: ConfigurationBuildDto) -> Self {
    Self {
      build: dto.build.id,
      branch: dto.build.branch_name,
      baseline: dto.build.default_branch,
      problems: dto
        .problem_occurrences
        .map_or_default(|problems| problems.problem_occurrence.into_iter().map(|problem| problem.kind).collect()),
    }
  }
}
