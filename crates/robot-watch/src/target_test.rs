use crate::target::{next_command, robot_id};
use pretty_assertions::assert_eq;
use std::path::Path;

/// A robot URL and a bare id name the same robot
#[test]
fn a_robot_is_named_by_its_id_or_by_the_url_of_its_page() {
  let id = "5b618e83-4554-4683-9333-91e5594da5e9";
  for target in [
    id.to_string(),
    format!("https://patronus.labs.jb.gg/robot/{id}"),
    format!("https://patronus.labs.jb.gg/robot/{id}?tab=checks#top"),
    id.to_uppercase(),
  ] {
    assert_eq!(robot_id(&target), Ok(id.to_string()), "{target}");
  }
  assert_eq!(
    robot_id("feature").unwrap_err(),
    "Not a Patronus robot: feature. Name it by its id or by the URL of its page"
  );
}

/// A wrapper names itself: the binary it downloaded is in no `PATH`
#[test]
fn the_next_wait_runs_the_command_of_the_wrapper() {
  assert_eq!(
    next_command("bash ./tools/patronus-watch.cmd", "id", Path::new("/a home/state.json")),
    "bash ./tools/patronus-watch.cmd id --after \"/a home/state.json\""
  );
}
