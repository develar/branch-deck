//! What a surface offers beside a refusal: the way out of a reason (`domain_policy::exits` decides which one)

use crate::landing::Subject;
use serde::{Deserialize, Serialize};

/// A way out of a refusal, which the page words and runs: beside the refused start, in its toast and under the disabled
/// item of a menu
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Exit {
  /// The row of `branch`, which says what holds it and has the step
  ShowBranch {
    branch: String,
  },
  /// `branch` lands as any other again, with what is parked with it
  Unpark {
    branch: String,
  },
  OpenPullRequest {
    number: u32,
  },
  /// The robot whose end the subject waits for, or which landed it
  OpenRobot {
    robot_id: String,
  },
  /// The commits of the remote branch of `subject` its push drops, with the push that replaces them
  ReviewRemoteCommits {
    subject: Subject,
  },
  /// The stack of `root` lands branch by branch: the Safe Push of the last branch of its main line first
  LandInPieces {
    root: String,
  },
  /// The push of the subject alone, before what was refused
  PushAlone,
  /// The approvals it misses, where they count and how to get them
  ShowReview,
  UpdateProject,
  Sync,
}
