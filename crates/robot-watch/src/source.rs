//! One reading of the robot: Patronus says its status and its checks, `TeamCity` through the `teamcity` CLI of the user
//! what failed in their builds

use domain_types::patronus::PatronusRobotStatus;
use patronus::client::{PatronusClient, PatronusError, TeamCityCheckDto};
use patronus::service::parse_status;
use patronus::teamcity_cli::{TeamCityCli, TeamCityError, server_of};
use patronus::token::{Token, TokenLookup};
use std::path::PathBuf;
use std::time::Duration;

/// One question to `TeamCity`: the history of a test took 10 s at worst, and nobody waits for the answer
const TEAMCITY_TIMEOUT: Duration = Duration::from_mins(1);

/// Why a reading has no answer
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError {
  /// For the user
  pub message: String,
  pub cause: ReadCause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadCause {
  /// Worth asking again
  Transient,
  /// The user has to sign in, to Patronus or to `TeamCity`
  SignedOut,
  /// Asking again answers the same: no such robot
  Permanent,
}

impl ReadError {
  pub(crate) const fn transient(message: String) -> Self {
    Self {
      message,
      cause: ReadCause::Transient,
    }
  }
}

impl From<PatronusError> for ReadError {
  fn from(error: PatronusError) -> Self {
    let cause = match &error {
      PatronusError::Unauthorized => {
        return Self {
          message: "Patronus rejected the Space token: run ./safePush.cmd once to log in".to_string(),
          cause: ReadCause::SignedOut,
        };
      }
      PatronusError::Http {
        status: 400..=407 | 409..=428 | 430..=499,
        ..
      } => ReadCause::Permanent,
      _ => ReadCause::Transient,
    };
    Self { message: error.message(), cause }
  }
}

impl From<TeamCityError> for ReadError {
  fn from(error: TeamCityError) -> Self {
    Self {
      message: error.to_string(),
      cause: match error {
        TeamCityError::SignedOut => ReadCause::SignedOut,
        TeamCityError::Failed(_) => ReadCause::Transient,
      },
    }
  }
}

/// The robot as Patronus answers it now
#[derive(Clone, Debug)]
pub struct Robot {
  pub name: String,
  pub url: String,
  pub status: PatronusRobotStatus,
  /// A required check failed: it cannot succeed any more
  pub failing: bool,
  /// The titles of its errors
  pub problems: Vec<String>,
  pub checks: Vec<TeamCityCheckDto>,
}

/// The `teamcity` CLI for the server of the builds
#[derive(Clone, Debug)]
pub enum TeamCity {
  Ready {
    cli: TeamCityCli,
    server: String,
  },
  /// Not installed, or not signed in to the server
  Unavailable {
    server: String,
  },
}

/// Where the readings come from
pub struct Sources {
  patronus: PatronusClient,
  token: Box<dyn Fn() -> TokenLookup + Send + Sync>,
  /// The `teamcity` CLI; None without it
  binary: Option<PathBuf>,
}

impl Sources {
  #[must_use]
  pub fn new(patronus: PatronusClient, token: impl Fn() -> TokenLookup + Send + Sync + 'static, binary: Option<PathBuf>) -> Self {
    Self {
      patronus,
      token: Box::new(token),
      binary,
    }
  }

  pub(crate) const fn patronus(&self) -> &PatronusClient {
    &self.patronus
  }

  /// The Space token, read anew: `safePush.cmd` renews it
  pub(crate) fn token(&self) -> Result<Token, ReadError> {
    let missing = |what: &str| ReadError {
      message: format!("{what}: run ./safePush.cmd once to log in, or set SPACE_TOKEN"),
      cause: ReadCause::SignedOut,
    };
    match (self.token)() {
      TokenLookup::Found(token) => Ok(token),
      TokenLookup::Missing => Err(missing("No Space token for Patronus")),
      TokenLookup::Expired(_) => Err(missing("The Space token for Patronus expired")),
    }
  }

  /// The robot `id` with its checks and its problems
  pub(crate) async fn robot(&self, id: &str) -> Result<Robot, ReadError> {
    let token = self.token()?.value;
    let (robot, checks, problems) = tokio::join!(
      self.patronus.get_robot(&token, id),
      self.patronus.get_teamcity_checks(&token, id),
      self.patronus.get_problems(&token, id)
    );
    let (robot, problems) = (robot?, problems?);
    Ok(Robot {
      name: robot.name,
      url: self.patronus.robot_url(id),
      status: parse_status(&robot.status),
      failing: problems.iter().any(patronus::client::ProblemDto::is_robot_failing),
      problems: problems.into_iter().filter(patronus::client::ProblemDto::is_error).map(|problem| problem.title).collect(),
      checks: checks?,
    })
  }

  /// The CLI for the server of the builds of `checks`; None before a check has a build
  pub(crate) async fn teamcity(&self, checks: &[TeamCityCheckDto]) -> Option<TeamCity> {
    let url = checks.iter().flat_map(|check| &check.attempts).find_map(|attempt| attempt.build_url.as_deref())?;
    let server = server_of(url)?;
    let cli = match &self.binary {
      Some(binary) => TeamCityCli::open(binary.clone(), TEAMCITY_TIMEOUT).await,
      None => None,
    };
    let signed_in = cli.and_then(|cli| cli.server_for(url).map(str::to_string).map(|server| (cli, server)));
    Some(match signed_in {
      Some((cli, server)) => TeamCity::Ready { cli, server },
      None => TeamCity::Unavailable { server },
    })
  }
}
