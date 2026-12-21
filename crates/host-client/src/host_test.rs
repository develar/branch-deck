use super::*;
use crate::testkit::{ALIAS, Hello, Setup, UNHURRIED, host_file, runs_reply};
use host_link::identity::Identity;
use pretty_assertions::assert_eq;
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;

/// An address where nothing listens: a port of the system that was free a moment ago, which the net of the agent has
/// not
fn dead_address() -> SocketAddr {
  TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap()
}

fn open(setup: &Setup) -> Host {
  Host::open(&setup.config, ALIAS, "0.37.0", UNHURRIED, setup.net()).unwrap()
}

#[tokio::test(start_paused = true)]
async fn the_cached_address_answers_with_the_hello() {
  let setup = Setup::new(runs_reply);
  let (channel, info) = open(&setup).connect().await.unwrap();
  channel.close().await;
  assert_eq!(
    info,
    AgentInfo {
      version: "0.37.0".to_owned(),
      schema: SCHEMA_VERSION,
      os: "macos".to_owned(),
      arch: "aarch64".to_owned(),
      features: vec!["upgrade".to_owned()],
      build: None,
      address: setup.agent.address,
      profile: None,
    }
  );
}

/// A cached address that no longer answers costs one connect; the host name gives the new one, and the host file
/// keeps the new one alone, because every cached address failed
#[tokio::test(start_paused = true)]
async fn a_dead_cached_address_falls_back_to_the_host_name_and_the_file_keeps_the_new_one() {
  let setup = Setup::new(runs_reply);
  setup.config.write_host(&host_file(&setup.agent, vec![dead_address()])).unwrap();
  let (channel, info) = open(&setup).connect().await.unwrap();
  channel.close().await;
  assert_eq!(info.address, setup.agent.address);
  assert_eq!(setup.config.read_host(ALIAS).unwrap().addresses, [setup.agent.address]);
}

/// A cached address that answers after a dead one goes first, so the next connection does not try the dead one first
#[tokio::test(start_paused = true)]
async fn a_cached_address_that_answers_goes_before_a_cached_one_that_failed() {
  let setup = Setup::new(runs_reply);
  let (dead, other) = (dead_address(), dead_address());
  setup.config.write_host(&host_file(&setup.agent, vec![dead, setup.agent.address, other])).unwrap();
  let (channel, info) = open(&setup).connect().await.unwrap();
  channel.close().await;
  assert_eq!(info.address, setup.agent.address);
  assert_eq!(
    setup.config.read_host(ALIAS).unwrap().addresses,
    [setup.agent.address, other, dead],
    "the untried address keeps its place before the failed one"
  );
}

#[tokio::test(start_paused = true)]
async fn no_answer_names_each_address_the_host_name_and_the_setup_command() {
  let setup = Setup::new(runs_reply);
  let dead = dead_address();
  let mut file = host_file(&setup.agent, vec![dead]);
  file.port = dead.port();
  setup.config.write_host(&file).unwrap();
  let refusal = open(&setup).connect().await.unwrap_err();
  assert_eq!(refusal.code, Code::Unreachable);
  assert!(
    refusal.message.starts_with(&format!("no agent answers on studio: tried {dead} (no connection: ")),
    "{}",
    refusal.message
  );
  assert!(refusal.message.contains(&format!("127.0.0.1 resolved to {dead}")), "{}", refusal.message);
  assert!(refusal.message.contains("`brd-host setup studio`"), "{}", refusal.message);
}

#[tokio::test(start_paused = true)]
async fn an_agent_with_another_certificate_is_untrusted() {
  let setup = Setup::new(runs_reply);
  let mut file = host_file(&setup.agent, vec![setup.agent.address]);
  file.fingerprint = Identity::generate().unwrap().fingerprint();
  setup.config.write_host(&file).unwrap();
  assert_eq!(open(&setup).connect().await.unwrap_err().code, Code::Untrusted);
}

#[tokio::test(start_paused = true)]
async fn an_agent_that_does_not_allow_this_client_is_untrusted() {
  let setup = Setup::new(runs_reply);
  let stranger = Config::new(setup.dir.path().join("stranger"));
  stranger.write_host(&host_file(&setup.agent, vec![setup.agent.address])).unwrap();
  let refusal = Host::open(&stranger, ALIAS, "0.37.0", UNHURRIED, setup.net()).unwrap().connect().await.unwrap_err();
  assert_eq!(refusal.code, Code::Untrusted, "{}", refusal.message);
}

/// Another schema refuses with `schema`; another build of the same schema runs, with one line that names the upgrade
#[tokio::test(start_paused = true)]
async fn another_schema_refuses_and_another_build_runs_with_a_hint() {
  let hello = Hello {
    schema: SCHEMA_VERSION + 1,
    ..Hello::default()
  };
  let setup = Setup::with_hello(hello, runs_reply);
  let refusal = open(&setup).connect().await.unwrap_err();
  assert_eq!(refusal.code, Code::Schema);
  assert!(refusal.message.contains(&format!("speaks schema {}", SCHEMA_VERSION + 1)), "{}", refusal.message);
  assert!(refusal.message.contains("`brd-host setup studio`"), "{}", refusal.message);

  let agent = AgentInfo {
    version: "0.37.0".to_owned(),
    schema: SCHEMA_VERSION,
    os: "macos".to_owned(),
    arch: "aarch64".to_owned(),
    features: Vec::new(),
    build: Some("a".repeat(64)),
    address: dead_address(),
    profile: None,
  };
  let hint = another_build_hint("studio", &agent, Some(&"b".repeat(64))).unwrap();
  assert_eq!(
    hint,
    "brd-host: studio runs another build of brd-host (0.37.0 aaaaaaaaaaaa, this client bbbbbbbbbbbb); runs work across builds, so this is no error: `brd-host upgrade studio` sends this one, only after the user agrees"
  );
  assert_eq!(another_build_hint("studio", &agent, Some(&"a".repeat(64))), None, "the same build");
  assert_eq!(another_build_hint("studio", &agent, None), None, "a client that cannot read its own binary");
}

/// A host file of `"via": "ssh"` tries neither its cached addresses nor its host name: one connection goes to the port
/// of the agent on the loopback address of the host, and the host file stays as it is
#[tokio::test(start_paused = true)]
async fn a_host_of_via_ssh_tries_no_address_and_keeps_its_host_file() {
  let setup = Setup::new(runs_reply);
  let file = HostFile {
    hostname: "no-such-host.invalid".to_owned(),
    via: Via::Ssh,
    ..host_file(&setup.agent, vec![dead_address()])
  };
  setup.config.write_host(&file).unwrap();
  let (channel, info) = open(&setup).connect().await.unwrap();
  channel.close().await;
  assert_eq!(info.address, SocketAddr::from((Ipv4Addr::LOCALHOST, setup.agent.address.port())));
  assert_eq!(setup.config.read_host(ALIAS).unwrap(), file);
}

/// A fake ssh in `dir`: it writes its arguments to `dir/args`, then forwards its stdin and stdout to the port of its
/// `-W 127.0.0.1:<port>` on this machine, as ssh to a host whose agent listens there. bash opens the socket, as no `nc`
/// is sure to be there on Linux
fn fake_ssh(dir: &Path) -> std::ffi::OsString {
  use std::os::unix::fs::PermissionsExt as _;
  let script = dir.join("ssh");
  std::fs::write(
    &script,
    "#!/bin/bash\nprintf '%s\\n' \"$@\" > \"$(dirname \"$0\")/args\"\ntarget=\"${*: -2:1}\"\nexec 3<>\"/dev/tcp/127.0.0.1/${target##*:}\" || exit 255\ncat <&3 &\nexec cat >&3\n",
  )
  .unwrap();
  std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
  script.into_os_string()
}

/// A TCP port of this machine whose connections go to the agent of `setup` on its net in memory
async fn bridge(setup: &Setup) -> u16 {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let (net, address) = (Arc::clone(&setup.agent.net), setup.agent.address);
  tokio::spawn(async move {
    while let Ok((mut socket, _)) = listener.accept().await {
      let mut link = net.dial(address).unwrap();
      tokio::spawn(async move {
        let _ = tokio::io::copy_bidirectional(&mut socket, &mut link).await;
      });
    }
  });
  port
}

/// The real ssh child: the link through a fake ssh carries the handshake and the hello, and ssh gets the options of
/// every ssh call, then `-W 127.0.0.1:<port> <alias>`. The child runs in real time, so the clock does not pause
#[tokio::test]
async fn a_host_of_via_ssh_reaches_its_agent_through_ssh_w() {
  let setup = Setup::new(runs_reply);
  let port = bridge(&setup).await;
  let file = HostFile {
    port,
    via: Via::Ssh,
    ..host_file(&setup.agent, Vec::new())
  };
  setup.config.write_host(&file).unwrap();
  let ssh = fake_ssh(setup.dir.path());
  let mut host = Host::open(&setup.config, ALIAS, "0.37.0", UNHURRIED, Net::System { ssh }).unwrap();
  let (channel, info) = host.connect().await.unwrap();
  channel.close().await;
  assert_eq!(info.address, SocketAddr::from((Ipv4Addr::LOCALHOST, port)));
  let args = std::fs::read_to_string(setup.dir.path().join("args")).unwrap();
  let expected: Vec<String> = crate::setup::SSH_OPTIONS
    .iter()
    .map(|option| (*option).to_owned())
    .chain(["-W".to_owned(), format!("127.0.0.1:{port}"), ALIAS.to_owned()])
    .collect();
  assert_eq!(args.lines().collect::<Vec<_>>(), expected);
  assert_eq!(setup.config.read_host(ALIAS).unwrap(), file, "the host file stays as it is");
}

/// An ssh that cannot log in or forward ends before the handshake: the connection is `unreachable`, and the refusal
/// names the ssh command and what ssh said
#[tokio::test]
async fn ssh_that_fails_is_unreachable_and_the_refusal_says_what_ssh_said() {
  use std::os::unix::fs::PermissionsExt as _;
  let setup = Setup::new(runs_reply);
  let file = HostFile {
    via: Via::Ssh,
    ..host_file(&setup.agent, Vec::new())
  };
  setup.config.write_host(&file).unwrap();
  let script = setup.dir.path().join("ssh");
  std::fs::write(&script, "#!/bin/sh\necho 'ssh: connect to host studio port 22: Connection refused' >&2\nexit 255\n").unwrap();
  std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
  let net = Net::System { ssh: script.into_os_string() };
  let refusal = Host::open(&setup.config, ALIAS, "0.37.0", UNHURRIED, net).unwrap().connect().await.unwrap_err();
  assert_eq!(refusal.code, Code::Unreachable);
  let port = file.port;
  assert!(
    refusal
      .message
      .starts_with(&format!("no agent answers on studio through `ssh -W 127.0.0.1:{port} studio`: ")),
    "{}",
    refusal.message
  );
  assert!(
    refusal.message.contains("ssh said: ssh: connect to host studio port 22: Connection refused"),
    "{}",
    refusal.message
  );
  assert!(refusal.message.contains("`ssh studio true`"), "{}", refusal.message);
}

/// The resolver of the system answers in real time, so the test does not pause the clock
#[tokio::test]
async fn a_lookup_answers_ipv4_first_and_each_address_once() {
  let found = resolve("127.0.0.1", 7742, Duration::from_secs(2)).await.unwrap();
  assert_eq!(found, ["127.0.0.1:7742".parse::<SocketAddr>().unwrap()]);
  assert_ne!(resolve("no-such-host.invalid", 7742, Duration::from_secs(5)).await.unwrap_err(), "");
}

/// `Host::connect` caches the hello profile into `profiles/<alias>.json` without touching `hosts/<alias>.json`, and
/// works cleanly against older agents that send no `profile`
#[tokio::test(start_paused = true)]
async fn hello_caches_profile_without_touching_host_file_and_works_with_older_agent() {
  let profile = HostProfile {
    cores: Some(128),
    memory_mib: Some(773_120),
    summary: Some("Linux server".to_owned()),
    capabilities: vec!["fast-net".to_owned(), "windows-vm".to_owned()],
    notes: Some("SSH winvm on 127.0.0.1:2222".to_owned()),
  };
  let hello = Hello {
    os: "linux".to_owned(),
    arch: "x86_64".to_owned(),
    features: vec!["upgrade".to_owned(), "profile".to_owned()],
    profile: Some(profile.clone()),
    ..Hello::default()
  };
  let setup = Setup::with_hello(hello, runs_reply);
  let host_before = std::fs::read_to_string(setup.config.host_path(ALIAS)).unwrap();

  let (channel, info) = open(&setup).connect().await.unwrap();
  channel.close().await;
  assert_eq!(info.profile, Some(profile.clone()));
  assert_eq!(
    setup.config.read_profile(ALIAS),
    Some(CachedProfile {
      os: "linux".to_owned(),
      arch: "x86_64".to_owned(),
      version: Some("0.37.0".to_owned()),
      profile: Some(profile),
    })
  );
  assert_eq!(std::fs::read_to_string(setup.config.host_path(ALIAS)).unwrap(), host_before);

  // Older agent without `profile` field in Hello still succeeds and caches os/arch/version with profile: None
  let older_setup = Setup::with_hello(Hello::default(), runs_reply);
  let (channel, older_info) = open(&older_setup).connect().await.unwrap();
  channel.close().await;
  assert_eq!(older_info.profile, None);
  assert_eq!(
    older_setup.config.read_profile(ALIAS),
    Some(CachedProfile {
      os: "macos".to_owned(),
      arch: "aarch64".to_owned(),
      version: Some("0.37.0".to_owned()),
      profile: None,
    })
  );

  // Unwritable cache path (`profiles` is a regular file) never breaks `Host::connect`
  let unwritable_setup = Setup::with_hello(Hello::default(), runs_reply);
  std::fs::write(unwritable_setup.config.dir().join("profiles"), "not a directory").unwrap();
  let (channel, unwritable_info) = open(&unwritable_setup).connect().await.unwrap();
  channel.close().await;
  assert_eq!(unwritable_info.os, "macos");
  assert_eq!(unwritable_setup.config.read_profile(ALIAS), None);
}
