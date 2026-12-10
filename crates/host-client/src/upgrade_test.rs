use super::*;
use crate::Timing;
use crate::testkit::{FakeProcesses, Hello, Said, Setup, calm, write_binary};
use pretty_assertions::assert_eq;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

/// The head of a Mach-O binary of arm64, the platform of the fake agent, and a body
const MACHO_ARM64: &[u8] = b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01 a brd-host of arm64";

/// The build that the fake agent runs before an upgrade
const OLD: &str = "1111111111111111111111111111111111111111111111111111111111111111";

/// An agent of `OLD` that takes an upgrade. With `restarts`, the hellos after the upgrade name the new build, as a new
/// `serve` would; without it, the old build answers, as after the rollback of the watchdog
fn upgradable(restarts: bool) -> Setup {
  let build = Arc::new(Mutex::new(Some(OLD.to_owned())));
  let hello = Hello {
    build: Arc::clone(&build),
    ..Hello::default()
  };
  Setup::with_hello(hello, move |request, channel| {
    let build = Arc::clone(&build);
    Box::pin(async move {
      let Request::Upgrade { size, sha256, .. } = request else {
        let _ = channel.send(&Reply::refused(Code::BadRequest, "not in this script")).await;
        return;
      };
      let mut bytes = Vec::new();
      channel.recv_stream(&mut bytes).await.unwrap();
      assert_eq!((bytes.len() as u64, sha256_hex(&bytes)), (*size, sha256.clone()));
      if restarts {
        *build.lock().unwrap_or_else(PoisonError::into_inner) = Some(sha256.clone());
      }
      let _ = channel
        .send(&Reply::Upgraded {
          previous_sha256: OLD.to_owned(),
          sha256: sha256.clone(),
          version: "0.37.0".to_owned(),
        })
        .await;
    })
  })
}

/// Upgrades the host of `setup` with this executable of `bytes`: the binary, the upgrade, and the lines it said
async fn upgrade_saying(setup: &Setup, bytes: &[u8]) -> (PathBuf, Upgraded, Vec<String>) {
  let binary = write_binary(setup, bytes);
  let said = Said::default();
  let say = |line: &str| said.push(line);
  let upgraded = setup.client(&FakeProcesses::default(), &say, &calm).upgrade(&request(&binary)).await.unwrap();
  (binary, upgraded, said.lines())
}

fn request(binary: &Path) -> UpgradeRequest<'_> {
  UpgradeRequest {
    alias: "studio",
    binary,
    named: false,
    force: false,
  }
}

/// The head of an ELF binary of `machine` and a body
fn elf(machine: u16) -> Vec<u8> {
  let mut bytes = b"\x7fELF".to_vec();
  bytes.resize(18, 0);
  bytes.extend_from_slice(&machine.to_le_bytes());
  bytes.extend_from_slice(b" a brd-host of linux");
  bytes
}

/// The hello of an agent on Linux x86_64 with `features`
fn linux(features: &[&str]) -> Hello {
  Hello {
    features: features.iter().map(|feature| (*feature).to_owned()).collect(),
    os: "linux".to_owned(),
    arch: "x86_64".to_owned(),
    ..Hello::default()
  }
}

/// An agent of `OLD` on Linux under systemd that takes the brd-host of its package, the build `package`: the hellos
/// after the install name it, as a new `serve` would. A package of `OLD` is the build that runs, and nothing changes
fn linux_with_package(package: &'static str) -> Setup {
  let build = Arc::new(Mutex::new(Some(OLD.to_owned())));
  let hello = Hello {
    build: Arc::clone(&build),
    ..linux(&["upgrade", "systemd", "package_upgrade"])
  };
  Setup::with_hello(hello, move |request, channel| {
    let build = Arc::clone(&build);
    Box::pin(async move {
      let Request::UpgradeFromPackage { force } = request else {
        let _ = channel.send(&Reply::refused(Code::BadRequest, "not in this script")).await;
        return;
      };
      if package != OLD || *force {
        *build.lock().unwrap_or_else(PoisonError::into_inner) = Some(package.to_owned());
      }
      let _ = channel.send(&Reply::Heartbeat { elapsed_ms: 0 }).await;
      let _ = channel
        .send(&Reply::Upgraded {
          previous_sha256: OLD.to_owned(),
          sha256: package.to_owned(),
          version: "0.38.0".to_owned(),
        })
        .await;
    })
  })
}

/// The binary goes once to an agent with the feature, and the upgrade ends at the hello of the new build; the build
/// that the agent runs already does not go without `--force`; a binary of another platform never goes
#[tokio::test(start_paused = true)]
async fn upgrade_sends_this_executable_once_and_refuses_another_platform() {
  let setup = upgradable(true);
  let (binary, upgraded, said) = upgrade_saying(&setup, MACHO_ARM64).await;
  let processes = FakeProcesses::default();
  let sha256 = sha256_hex(MACHO_ARM64);
  assert_eq!(upgraded.way, UpgradeWay::Request);
  assert_eq!(upgraded.previous_sha256.as_deref(), Some(OLD));
  assert_eq!((upgraded.sha256.as_str(), upgraded.version.as_str()), (sha256.as_str(), "0.37.0"));
  assert_eq!(
    setup.agent.requests(),
    [Request::Upgrade {
      size: MACHO_ARM64.len() as u64,
      sha256: sha256.clone(),
      force: false,
    }]
  );
  assert_eq!(
    said,
    [
      format!("brd-host: sending brd-host ({} B) to studio", MACHO_ARM64.len()),
      format!("brd-host: studio installed brd-host {}; waiting for the new agent to answer", &sha256[..12]),
    ]
  );

  let current = setup.client(&processes, &|_| {}, &calm).upgrade(&request(&binary)).await.unwrap();
  assert_eq!(current.way, UpgradeWay::Current);
  assert_eq!(setup.agent.requests().len(), 1, "the build that the agent runs does not go again");

  let mut elf = b"\x7fELF".to_vec();
  elf.resize(18, 0);
  elf.extend_from_slice(&0xb7_u16.to_le_bytes());
  let linux = write_binary(&setup, &elf);
  let refusal = setup.client(&processes, &|_| {}, &calm).upgrade(&request(&linux)).await.unwrap_err();
  assert_eq!(refusal.code, Code::AgentFailed);
  assert!(
    refusal.message.ends_with("is a binary of linux aarch64, and the host runs macos aarch64"),
    "{}",
    refusal.message
  );
  assert_eq!(setup.agent.requests().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn the_previous_build_that_answers_at_the_end_is_a_rollback() {
  let setup = upgradable(false);
  let binary = write_binary(&setup, MACHO_ARM64);
  // the end of the wait for the new build is the subject
  let timing = Timing {
    upgrade: Duration::from_millis(500),
    ..crate::testkit::UNHURRIED
  };
  let refusal = setup
    .client(&FakeProcesses::default(), &|_| {}, &calm)
    .with_timing(timing)
    .upgrade(&request(&binary))
    .await
    .unwrap_err();
  assert_eq!(refusal.code, Code::RolledBack);
  assert!(refusal.message.contains(&OLD[..12]), "{}", refusal.message);
  assert!(refusal.message.contains("~/.cache/brd-host/upgrade.json on studio"), "{}", refusal.message);
}

/// An agent without the feature cannot read an upgrade request, so the client refuses before the binary goes
#[tokio::test(start_paused = true)]
async fn an_agent_without_the_feature_is_refused_before_the_binary_goes() {
  let hello = Hello {
    features: Vec::new(),
    ..Hello::default()
  };
  let setup = Setup::with_hello(hello, |_, _| Box::pin(async {}));
  let binary = write_binary(&setup, MACHO_ARM64);
  let refusal = setup.client(&FakeProcesses::default(), &|_| {}, &calm).upgrade(&request(&binary)).await.unwrap_err();
  assert_eq!(refusal.code, Code::AgentFailed);
  assert_eq!(
    refusal.message,
    "the agent on studio has no feature upgrade: `brd-host setup studio` installs a new one over ssh"
  );
  assert_eq!(setup.agent.requests().len(), 0);
}

/// A Linux host under systemd and a client binary of macOS: the agent takes the brd-host of its package, and the
/// upgrade ends at the hello of that build; a package of the build that runs is current; `--binary` of another platform
/// never falls back to the package
#[tokio::test(start_paused = true)]
async fn a_linux_host_takes_the_brd_host_of_its_package_for_this_executable_of_another_platform() {
  const PACKAGE: &str = "2222222222222222222222222222222222222222222222222222222222222222";
  let setup = linux_with_package(PACKAGE);
  let (binary, upgraded, said) = upgrade_saying(&setup, MACHO_ARM64).await;
  let processes = FakeProcesses::default();
  assert_eq!(upgraded.way, UpgradeWay::Package);
  assert_eq!((upgraded.previous_sha256.as_deref(), upgraded.sha256.as_str()), (Some(OLD), PACKAGE));
  assert_eq!(setup.agent.requests(), [Request::UpgradeFromPackage { force: false }]);
  assert_eq!(said[0], "brd-host: studio takes the brd-host of its package, /usr/bin/brd-host");

  let setup = linux_with_package(OLD);
  let current = setup.client(&processes, &|_| {}, &calm).upgrade(&request(&binary)).await.unwrap();
  assert_eq!((current.way, current.sha256.as_str()), (UpgradeWay::Current, OLD));
  assert_eq!(setup.agent.requests(), [Request::UpgradeFromPackage { force: false }]);

  let named = UpgradeRequest { named: true, ..request(&binary) };
  let refusal = setup.client(&processes, &|_| {}, &calm).upgrade(&named).await.unwrap_err();
  assert_eq!(refusal.code, Code::AgentFailed);
  assert!(
    refusal.message.ends_with("is a binary of macos aarch64, and the host runs linux x86_64"),
    "{}",
    refusal.message
  );
  assert_eq!(setup.agent.requests().len(), 1, "no request for a named binary");
}

/// A Linux agent without systemd starts no upgraded agent, and one without the package feature takes only a binary of
/// its platform, which goes over the link
#[tokio::test(start_paused = true)]
async fn a_linux_host_without_systemd_is_refused_and_one_without_the_package_takes_a_linux_binary() {
  let setup = Setup::with_hello(linux(&["upgrade"]), |_, _| Box::pin(async {}));
  let binary = write_binary(&setup, &elf(0x3e));
  let refusal = setup.client(&FakeProcesses::default(), &|_| {}, &calm).upgrade(&request(&binary)).await.unwrap_err();
  assert_eq!(refusal.code, Code::AgentFailed);
  assert!(refusal.message.contains("runs on linux without the feature systemd"), "{}", refusal.message);
  assert_eq!(setup.agent.requests().len(), 0);

  let setup = Setup::with_hello(linux(&["upgrade", "systemd"]), |request, channel| {
    Box::pin(async move {
      let Request::Upgrade { size, sha256, .. } = request else { return };
      let mut bytes = Vec::new();
      channel.recv_stream(&mut bytes).await.unwrap();
      assert_eq!(bytes.len() as u64, *size);
      let _ = channel.send(&Reply::refused(Code::BadBinary, format!("checked {}", &sha256[..12]))).await;
    })
  });
  let macho = write_binary(&setup, MACHO_ARM64);
  let refusal = setup.client(&FakeProcesses::default(), &|_| {}, &calm).upgrade(&request(&macho)).await.unwrap_err();
  assert!(
    refusal.message.ends_with("is a binary of macos aarch64, and the host runs linux x86_64"),
    "{}",
    refusal.message
  );
  let linux_binary = write_binary(&setup, &elf(0x3e));
  let refusal = setup.client(&FakeProcesses::default(), &|_| {}, &calm).upgrade(&request(&linux_binary)).await.unwrap_err();
  assert_eq!(refusal.code, Code::BadBinary, "{}", refusal.message);
  assert!(matches!(setup.agent.requests().as_slice(), [Request::Upgrade { .. }]), "{:?}", setup.agent.requests());
}

#[test]
fn the_header_names_the_platform_of_a_binary() {
  let elf = |machine: u16| {
    let mut bytes = b"\x7fELF".to_vec();
    bytes.resize(18, 0);
    bytes.extend_from_slice(&machine.to_le_bytes());
    bytes
  };
  assert_eq!(binary_platform(MACHO_ARM64), Platform::Of("macos", "aarch64"));
  assert_eq!(binary_platform(b"\xcf\xfa\xed\xfe\x07\x00\x00\x01"), Platform::Of("macos", "x86_64"));
  assert_eq!(binary_platform(&elf(0x3e)), Platform::Of("linux", "x86_64"));
  assert_eq!(binary_platform(&elf(0xb7)), Platform::Of("linux", "aarch64"));
  assert_eq!(binary_platform(b"\xca\xfe\xba\xbe\x00\x00\x00\x02"), Platform::Universal);
  assert!(!is_foreign(b"\xca\xfe\xba\xbe\x00\x00\x00\x02", "macos", "x86_64"));
  assert!(is_foreign(b"\xca\xfe\xba\xbe\x00\x00\x00\x02", "linux", "x86_64"), "a universal binary runs on macOS only");
  assert!(is_foreign(MACHO_ARM64, "linux", "aarch64") && !is_foreign(MACHO_ARM64, "macos", "aarch64"));
  assert!(!is_foreign(b"#!/bin/sh", "linux", "x86_64"), "a binary of no known platform is for the host to judge");
  for unknown in [&b"#!/bin/sh"[..], b"", &elf(0x28), b"\xcf\xfa\xed\xfe\x12\x00\x00\x00"] {
    assert_eq!(binary_platform(unknown), Platform::Unknown, "{unknown:?}");
  }
}
