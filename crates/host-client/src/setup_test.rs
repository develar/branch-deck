use super::*;
use crate::testkit::{ALIAS, FakeProcesses, Said, Setup, calm, failed, ok, runs_reply, write_binary};
use host_link::proto::Request;
use pretty_assertions::assert_eq;

/// The binary of the tests
const BINARY: &[u8] = b"a brd-host binary";

/// The head of a Mach-O binary of arm64, the platform of a client Mac, and a body
const MACHO_ARM64: &[u8] = b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01 a brd-host of arm64";

/// A host whose ssh answers each call of `setup`: the probe of a Mac with `host_sum`, then the setup line of the agent
fn host(setup: &Setup, host_sum: &str) -> FakeProcesses {
  host_of(setup, &format!("uname Darwin arm64\nagent {host_sum}  .local/bin/brd-host\npackage\n"), "")
}

/// A host whose probe answers `probe`, and whose setup line ends with `line_tail` after what launchd did
fn host_of(setup: &Setup, probe: &str, line_tail: &str) -> FakeProcesses {
  let line = format!(
    "{{\"fingerprint\":\"{}\",\"port\":{},\"launchd\":\"restarted\"{line_tail}}}\n",
    setup.agent.identity.fingerprint(),
    setup.agent.address.port()
  );
  FakeProcesses::new(&[
    ("shasum -a 256", ok(probe)),
    ("brd-host setup --agent", ok(&line)),
    ("ssh -G studio", ok("user develar\nhostname 127.0.0.1\nport 22\n")),
  ])
}

fn binary_file(setup: &Setup) -> PathBuf {
  write_binary(setup, BINARY)
}

fn request(binary: &Path) -> SetupRequest<'_> {
  SetupRequest {
    alias: ALIAS,
    binary,
    named: false,
    port: 7742,
    repo: "~/projects/idea-1",
    name: "bt on dev's Mac",
    via: None,
  }
}

#[tokio::test(start_paused = true)]
async fn setup_copies_the_binary_runs_the_agent_setup_and_writes_the_host_file() {
  let setup = Setup::new(runs_reply);
  std::fs::remove_file(setup.config.host_path(ALIAS)).unwrap();
  let processes = host(&setup, "0000");
  let said = Said::default();
  let say = |line: &str| said.push(line);
  let binary = binary_file(&setup);
  let prepared = setup.client(&processes, &say, &calm).setup(&request(&binary)).await.unwrap();

  assert!(prepared.copied && !prepared.from_package);
  assert_eq!(
    (prepared.launchd.as_str(), prepared.service.as_str(), prepared.warning.as_deref()),
    ("restarted", "launchd", None)
  );
  assert_eq!(prepared.agent.address, setup.agent.address);
  let file = setup.config.read_host(ALIAS).unwrap();
  assert_eq!(file.fingerprint, setup.agent.identity.fingerprint());
  assert_eq!((file.hostname.as_str(), file.port), ("127.0.0.1", setup.agent.address.port()));
  assert_eq!(file.addresses, [setup.agent.address]);

  let calls = processes.calls();
  let ssh_prefix: Vec<String> = SSH_OPTIONS.iter().copied().chain([ALIAS]).map(str::to_owned).collect();
  let copy = calls.iter().find(|call| call.text().contains("cat > .local/bin/brd-host.new")).unwrap();
  assert_eq!(copy.args[..=SSH_OPTIONS.len()], ssh_prefix[..]);
  assert_eq!((copy.input.as_slice(), copy.deadline), (BINARY, COPY_DEADLINE));
  let client_fingerprint = setup.config.identity().unwrap().fingerprint();
  assert!(
    processes.texts().iter().any(|text| text.ends_with(&format!(
      "studio .local/bin/brd-host setup --agent --client {client_fingerprint} --name 'bt on dev'\\''s Mac' --port 7742"
    ))),
    "{:#?}",
    processes.texts()
  );
  assert!(said.lines().iter().any(|line| line.starts_with("brd-host: copying brd-host (17 B)")), "{:#?}", said.lines());
}

#[tokio::test(start_paused = true)]
async fn the_same_binary_is_not_copied_again() {
  let setup = Setup::new(runs_reply);
  let processes = host(&setup, &sha256_hex(BINARY));
  let binary = binary_file(&setup);
  let prepared = setup.client(&processes, &|_| {}, &calm).setup(&request(&binary)).await.unwrap();
  assert!(!prepared.copied);
  assert!(!processes.texts().iter().any(|text| text.contains("cat >")));
}

#[tokio::test(start_paused = true)]
async fn a_host_that_ssh_cannot_reach_or_that_cannot_run_the_binary_is_refused() {
  let setup = Setup::new(runs_reply);
  let binary = binary_file(&setup);
  let processes = FakeProcesses::new(&[("shasum", failed(255, "ssh: connect to host studio port 22: Operation timed out\n"))]);
  let refusal = setup.client(&processes, &|_| {}, &calm).setup(&request(&binary)).await.unwrap_err();
  assert_eq!(refusal.code, Code::SshFailed);
  assert!(
    refusal.message.contains("Operation timed out") && refusal.message.contains("`ssh studio true`"),
    "{}",
    refusal.message
  );

  let processes = FakeProcesses::new(&[
    ("shasum", ok("uname Linux x86_64\npackage\n")),
    ("setup --agent", failed(126, "zsh: exec format error: .local/bin/brd-host\n")),
  ]);
  let refusal = setup.client(&processes, &|_| {}, &calm).setup(&request(&binary)).await.unwrap_err();
  assert_eq!(refusal.code, Code::AgentFailed);
  assert!(refusal.message.contains("exec format error"), "{}", refusal.message);
}

/// A Linux host, a client binary of macOS: the copy is of the brd-host of the package of the host, once; the setup
/// line names systemd and its warning
#[tokio::test(start_paused = true)]
async fn a_linux_host_takes_the_brd_host_of_its_package_for_a_binary_of_another_platform() {
  let setup = Setup::new(runs_reply);
  let binary = write_binary(&setup, MACHO_ARM64);
  let (old, package) = ("1".repeat(64), "2".repeat(64));
  let warning = r#","service":"systemd","warning":"run `sudo loginctl enable-linger dev` on the host""#;
  let processes = host_of(
    &setup,
    &format!("uname Linux x86_64\nagent {old}  .local/bin/brd-host\npackage {package}  /usr/bin/brd-host\n"),
    warning,
  );
  let said = Said::default();
  let say = |line: &str| said.push(line);
  let prepared = setup.client(&processes, &say, &calm).setup(&request(&binary)).await.unwrap();
  assert!(prepared.copied && prepared.from_package);
  assert_eq!(
    (prepared.service.as_str(), prepared.warning.as_deref()),
    ("systemd", Some("run `sudo loginctl enable-linger dev` on the host"))
  );
  let texts = processes.texts();
  assert!(
    texts.iter().any(|text| text.ends_with(
      "studio mkdir -p .local/bin && cp /usr/bin/brd-host .local/bin/brd-host.new && chmod 755 .local/bin/brd-host.new && mv -f .local/bin/brd-host.new .local/bin/brd-host"
    )),
    "{texts:#?}"
  );
  assert!(!texts.iter().any(|text| text.contains("cat >")), "this executable does not go: {texts:#?}");
  assert!(
    said
      .lines()
      .iter()
      .any(|line| line == "brd-host: copying studio:/usr/bin/brd-host of its package to ~/.local/bin/brd-host"),
    "{:#?}",
    said.lines()
  );

  // the binary of the package is there: nothing is copied
  let processes = host_of(
    &setup,
    &format!("uname Linux x86_64\nagent {package}  .local/bin/brd-host\npackage {package}  /usr/bin/brd-host\n"),
    "",
  );
  let prepared = setup.client(&processes, &|_| {}, &calm).setup(&request(&binary)).await.unwrap();
  assert!(!prepared.copied && prepared.from_package);
  assert_eq!(prepared.service, "launchd", "an agent of an earlier build names no service");
  assert!(!processes.texts().iter().any(|text| text.contains("cp /usr/bin/brd-host")));

  // a link at the path of the agent, such as the one of `brd install`: the probe names no file there, and the copy goes
  let processes = host_of(&setup, &format!("uname Linux x86_64\npackage {package}  /usr/bin/brd-host\n"), "");
  assert!(setup.client(&processes, &|_| {}, &calm).setup(&request(&binary)).await.unwrap().copied);

  // `--binary` names the binary: it goes whatever its platform
  let processes = host_of(&setup, &format!("uname Linux x86_64\npackage {package}  /usr/bin/brd-host\n"), "");
  let named = SetupRequest { named: true, ..request(&binary) };
  let prepared = setup.client(&processes, &|_| {}, &calm).setup(&named).await.unwrap();
  assert!(prepared.copied && !prepared.from_package);
  assert!(processes.texts().iter().any(|text| text.contains("cat > .local/bin/brd-host.new")));
}

#[tokio::test(start_paused = true)]
async fn a_host_of_another_platform_without_a_package_is_refused_before_a_copy() {
  let setup = Setup::new(runs_reply);
  let binary = write_binary(&setup, MACHO_ARM64);
  let processes = host_of(&setup, "uname Linux aarch64\nagent\npackage\n", "");
  let refusal = setup.client(&processes, &|_| {}, &calm).setup(&request(&binary)).await.unwrap_err();
  assert_eq!(refusal.code, Code::AgentFailed);
  assert!(
    refusal.message.starts_with("studio runs linux aarch64, and ") && refusal.message.contains("install Branch Deck on studio with its install.sh"),
    "{}",
    refusal.message
  );
  assert_eq!(processes.texts().len(), 1, "only the probe ran: {:#?}", processes.texts());
}

#[test]
fn the_probe_reads_the_platform_and_the_builds_of_the_host() {
  assert_eq!(
    Probe::parse("uname Linux x86_64\nagent ab  .local/bin/brd-host\npackage cd  /usr/bin/brd-host\n"),
    Probe {
      os: Some("linux"),
      arch: Some("x86_64"),
      agent: "ab".to_owned(),
      package: "cd".to_owned(),
    }
  );
  assert_eq!(
    Probe::parse("uname Darwin arm64\nagent\npackage\n"),
    Probe {
      os: Some("macos"),
      arch: Some("aarch64"),
      ..Probe::default()
    }
  );
  assert_eq!(Probe::parse("uname FreeBSD riscv64\n"), Probe::default());
  let command = Probe::command();
  assert!(
    command.starts_with("sh -c 'echo uname $(uname -sm); [ -L .local/bin/brd-host ] || echo agent "),
    "{command}"
  );
  assert!(
    command.contains("echo package $( (shasum -a 256 /usr/bin/brd-host || sha256sum /usr/bin/brd-host) 2>/dev/null)"),
    "{command}"
  );
}

/// `--via ssh` writes `"via": "ssh"`, and the hello of the setup goes that way already: the host name resolves to no
/// address, which a hello over TCP would need. A later setup without `--via` keeps the way of the host file, and
/// `--via tcp` goes back
#[tokio::test(start_paused = true)]
async fn setup_with_via_ssh_writes_the_way_and_a_later_setup_without_via_keeps_it() {
  let setup = Setup::new(runs_reply);
  std::fs::remove_file(setup.config.host_path(ALIAS)).unwrap();
  let binary = binary_file(&setup);
  let via = |via| SetupRequest { via, ..request(&binary) };
  let line = format!(
    "{{\"fingerprint\":\"{}\",\"port\":{},\"launchd\":\"restarted\"}}\n",
    setup.agent.identity.fingerprint(),
    setup.agent.address.port()
  );
  let unresolved = FakeProcesses::new(&[("brd-host setup --agent", ok(&line)), ("ssh -G studio", ok("hostname no-such-host.invalid\n"))]);
  let client = setup.client(&unresolved, &|_| {}, &calm);

  let prepared = client.setup(&via(Some(Via::Ssh))).await.unwrap();
  let file = setup.config.read_host(ALIAS).unwrap();
  assert_eq!((file.via, file.addresses.as_slice()), (Via::Ssh, &[][..]));
  assert_eq!(prepared.agent.address, SocketAddr::from((Ipv4Addr::LOCALHOST, setup.agent.address.port())));
  client.setup(&via(None)).await.unwrap();
  assert_eq!(setup.config.read_host(ALIAS).unwrap().via, Via::Ssh, "a setup without --via keeps the way");

  let resolved = host(&setup, &sha256_hex(BINARY));
  setup.client(&resolved, &|_| {}, &calm).setup(&via(Some(Via::Tcp))).await.unwrap();
  assert_eq!(setup.config.read_host(ALIAS).unwrap().via, Via::Tcp);
}

#[test]
fn the_digest_is_lower_case_hex() {
  assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

/// The agent setup of a local host for the fake agent of `setup`: the line that `brd-host setup --agent` prints for it,
/// once the fingerprint of this client is the one of the allow list of the fake
fn local_agent(setup: &Setup) -> impl Fn(Fingerprint) -> Result<LocalAgent, Refusal> + '_ {
  move |client| {
    assert_eq!(client, setup.config.identity().unwrap().fingerprint(), "the agent setup allows this client");
    Ok(LocalAgent {
      copied: true,
      line: format!(
        "{{\"fingerprint\":\"{}\",\"port\":{},\"launchd\":\"bootstrapped\"}}\n",
        setup.agent.identity.fingerprint(),
        setup.agent.address.port()
      ),
    })
  }
}

#[tokio::test(start_paused = true)]
async fn a_local_setup_pins_the_agent_of_this_machine_on_the_loopback_without_ssh_and_a_request_goes_there() {
  let setup = Setup::new(runs_reply);
  let processes = FakeProcesses::default();
  let client = setup.client(&processes, &|_| {}, &calm);
  let request = LocalSetupRequest {
    alias: LOCAL_ALIAS,
    repo: "~/projects/idea-1",
  };
  let prepared = client.setup_local(&request, &local_agent(&setup)).await.unwrap();

  assert!(prepared.copied);
  assert_eq!((prepared.launchd.as_str(), prepared.agent.address), ("bootstrapped", setup.agent.address));
  assert_eq!(prepared.host_file, setup.config.host_path(LOCAL_ALIAS));
  let file = setup.config.read_host(LOCAL_ALIAS).unwrap();
  assert_eq!(
    file,
    HostFile {
      alias: LOCAL_ALIAS.to_owned(),
      fingerprint: setup.agent.identity.fingerprint(),
      port: setup.agent.address.port(),
      hostname: "127.0.0.1".to_owned(),
      addresses: vec![SocketAddr::from((LOCAL_BIND, setup.agent.address.port()))],
      repo: "~/projects/idea-1".to_owned(),
      via: Via::Tcp,
    }
  );
  assert!(processes.calls().is_empty(), "no ssh, no child");

  client.runs(LOCAL_ALIAS).await.unwrap();
  assert_eq!(
    setup.agent.requests().last(),
    Some(&Request::Runs { run: None }),
    "a request over the loopback with the pins of the setup"
  );
}

#[tokio::test(start_paused = true)]
async fn a_local_setup_refuses_a_bad_alias_before_the_agent_setup_and_an_agent_setup_without_its_line() {
  let setup = Setup::new(runs_reply);
  let processes = FakeProcesses::default();
  let client = setup.client(&processes, &|_| {}, &calm);
  let never = |_: Fingerprint| -> Result<LocalAgent, Refusal> { panic!("the agent setup runs after the check of the alias") };
  let refusal = client.setup_local(&LocalSetupRequest { alias: "../x", repo: "~/r" }, &never).await.unwrap_err();
  assert_eq!(refusal.code, Code::Usage);

  let silent = |_: Fingerprint| {
    Ok(LocalAgent {
      copied: false,
      line: "launchd said nothing\n".to_owned(),
    })
  };
  let refusal = client.setup_local(&LocalSetupRequest { alias: LOCAL_ALIAS, repo: "~/r" }, &silent).await.unwrap_err();
  assert_eq!(refusal.code, Code::AgentFailed);
  assert!(refusal.message.contains("printed no setup line: launchd said nothing"), "{}", refusal.message);
  assert!(setup.config.read_host(LOCAL_ALIAS).is_err(), "no host file");
}
