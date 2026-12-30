use super::*;
use pretty_assertions::assert_eq;

#[test]
fn only_a_process_of_the_agent_group_of_a_delegated_unit_has_groups() {
  let unit = "/user.slice/user-1000.slice/user@1000.service/app.slice/brd-host.service";
  assert_eq!(
    Groups::of_membership(&format!("0::{unit}/agent\n")),
    Some(Groups {
      unit: PathBuf::from(format!("/sys/fs/cgroup{unit}")),
    })
  );
  for text in [format!("0::{unit}\n"), "0::/\n".to_owned(), "4:cpu:/agent\n".to_owned(), String::new()] {
    assert_eq!(Groups::of_membership(&text), None, "{text}");
  }
}

#[test]
fn a_host_short_of_memory_or_disk_starts_no_background_run() {
  assert_eq!(lack_of(Some((100, 1000)), Some((50, 50))), None);
  assert_eq!(lack_of(None, None), None);
  assert_eq!(lack_of(Some((99, 1000)), None).as_deref(), Some("99 MiB of its 1000 MiB of memory are available"));
  assert_eq!(
    lack_of(None, Some((49, 50))).as_deref(),
    Some("its disk has 49 bytes free, below the 50 of branchdeck.leaseMinFree")
  );
}

#[test]
fn a_background_run_has_a_weight_and_takes_no_turn_and_no_slot() {
  let of = |weight: u16, key: &str| RunSpec {
    no_repo: true,
    background: Some(Box::new(BackgroundRun {
      weight,
      key: Some(key.to_owned()),
    })),
    ..RunSpec::default()
  };
  check(&of(200, "review-4711")).unwrap();
  check(&RunSpec::default()).unwrap();
  let bad = [
    of(0, "a"),
    of(10_001, "a"),
    of(200, "a/b"),
    RunSpec { no_repo: false, ..of(200, "a") },
    RunSpec { heavy: true, ..of(200, "a") },
  ];
  for spec in bad {
    assert_eq!(check(&spec).map_err(|refusal| refusal.code), Err(Code::BadRequest), "{spec:?}");
  }
}
