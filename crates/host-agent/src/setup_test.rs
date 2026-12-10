use std::path::PathBuf;

use pretty_assertions::assert_eq;

use super::*;
use crate::service::launchd_service;
#[cfg(target_os = "macos")]
use crate::service::plist_text_with_label;
#[cfg(target_os = "macos")]
use host_link::proto::LEGACY_LAUNCHD_LABEL;
use host_link::proto::{LAUNCHD_LABEL, SYSTEMD_UNIT};
use serde_json::json;
use std::path::Path;
use std::time::{Duration, Instant};

#[test]
fn the_agent_path_puts_the_tool_directories_first_once() {
  assert_eq!(
    agent_path(Path::new("/Users/me"), "/usr/bin:/Users/me/.local/bin:/opt/x::/bin"),
    "/Users/me/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/opt/x:/bin:/usr/sbin:/sbin"
  );
}

#[test]
fn a_setup_line_has_the_json_shape_of_the_spec() {
  let line = SetupLine {
    fingerprint: "ab".to_owned(),
    port: 7741,
    launchd: "restarted",
    service: "launchd",
    warning: None,
  };
  assert_eq!(
    serde_json::to_string(&line).expect("json"),
    r#"{"fingerprint":"ab","port":7741,"launchd":"restarted","service":"launchd"}"#
  );
  let warned = SetupLine {
    service: "systemd",
    warning: Some("no linger".to_owned()),
    ..line
  };
  assert_eq!(
    serde_json::to_string(&warned).expect("json"),
    r#"{"fingerprint":"ab","port":7741,"launchd":"restarted","service":"systemd","warning":"no linger"}"#
  );
}

#[test]
fn the_listen_wait_ends_when_the_port_takes_connections_and_refuses_after_its_time() {
  let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
  let port = listener.local_addr().expect("the address").port();
  assert_eq!(wait_for_listen(port, Duration::from_secs(5)), Ok(()));
  drop(listener);
  // on macOS a child of another test thread can get the listening socket before its close-on-exec flag is set, and
  // the socket then lives as long as that child. The check starts once the port refuses.
  let closed = Instant::now();
  while TcpStream::connect(("127.0.0.1", port)).is_ok() {
    assert!(closed.elapsed() < Duration::from_secs(60), "the port still takes connections");
    std::thread::sleep(Duration::from_millis(50));
  }
  // nothing listens again, so only the end of the wait ends it: the refusal is its word
  let started = Instant::now();
  let refused = wait_for_listen(port, Duration::from_millis(300)).expect_err("nothing listens");
  assert!(refused.contains("nothing listens on 127.0.0.1"), "{refused}");
  assert!(started.elapsed() >= Duration::from_millis(300), "{:?}", started.elapsed());
}

fn fake_launchctl_with_script(dir: &Path, script: &str) -> (std::path::PathBuf, std::path::PathBuf) {
  let calls = dir.join("launchctl-calls");
  let program = dir.join("launchctl");
  fs::write(&program, format!("#!/bin/sh\necho \"$*\" >>'{}'\n{script}\n", calls.display())).expect("the fake");
  fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("executable");
  (program, calls)
}

/// A fake launchctl that appends its arguments to `calls`: `print` answers that no service is loaded
fn fake_launchctl(dir: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
  fake_launchctl_with_script(dir, "[ \"$1\" != print ]")
}

#[cfg(target_os = "macos")]
fn fake_launchctl_with_legacy_loaded(dir: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
  let unloaded = dir.join("legacy-unloaded");
  let script = format!(
    "if [ \"$1\" = print ]; then\n  case \"$2\" in */{LEGACY_LAUNCHD_LABEL}) [ ! -e '{}' ];; *) exit 1;; esac\n  exit $?\nelif [ \"$1\" = bootout ]; then\n  touch '{}'\nfi\nexit 0",
    unloaded.display(),
    unloaded.display()
  );
  fake_launchctl_with_script(dir, &script)
}

/// The programs of the managers with `launchctl` as the fake one
fn with_launchctl(launchctl: &Path) -> Programs {
  Programs {
    launchctl: launchctl.to_path_buf(),
    ..Programs::default()
  }
}

#[cfg(target_os = "macos")]
fn migration_setup<'a>(exe: &'a Path, programs: &'a Programs) -> Setup<'a> {
  Setup {
    client: Identity::generate().expect("a client").fingerprint(),
    name: "laptop",
    port: 7742,
    bind: None,
    exe,
    binary: None,
    manager: Some(Manager::Launchd),
    programs,
    path: "/usr/bin",
    listen_wait: Duration::ZERO,
  }
}

#[cfg(target_os = "macos")]
fn legacy_plist(home: &Home) -> String {
  let values = ServiceValues {
    exe: home.legacy_binary_file(),
    port: 7742,
    bind: None,
    log: home.legacy_launchd_log_file(),
    path: "/usr/bin".to_owned(),
  };
  plist_text_with_label(LEGACY_LAUNCHD_LABEL, &values)
}

#[cfg(target_os = "macos")]
fn write_legacy_plist(home: &Home, text: &str) -> PathBuf {
  let file = home.legacy_launch_agent_file();
  fs::create_dir_all(file.parent().unwrap()).expect("the launch agent directory");
  fs::write(&file, text).expect("the legacy launch agent");
  file
}

#[cfg(target_os = "macos")]
fn migration_executable(dir: &Path) -> PathBuf {
  let exe = dir.join("brd-host");
  fs::write(&exe, "the build of the setup").expect("the executable");
  exe
}

fn read(path: &Path) -> String {
  fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn the_agent_setup_writes_the_identity_the_allow_list_and_the_launch_agent() {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let home = Home::new(dir.path().join("home"));
  let (launchctl, calls) = fake_launchctl(dir.path());
  let programs = with_launchctl(&launchctl);
  let client = Identity::generate().expect("a client").fingerprint();
  let exe = dir.path().join("brd-host");
  fs::write(&exe, "the build of the setup").expect("the executable");
  let setup = Setup {
    client,
    name: "laptop",
    port: 7742,
    bind: None,
    exe: &exe,
    binary: None,
    manager: Some(Manager::Launchd),
    programs: &programs,
    path: "/usr/bin",
    listen_wait: Duration::ZERO,
  };
  let mut out = Vec::new();
  setup_agent(&home, &setup, &mut out).expect("set up");
  let fingerprint = Identity::load(&home.identity_dir()).expect("the identity").fingerprint();
  assert_eq!(
    String::from_utf8(out).expect("UTF-8"),
    format!("{{\"fingerprint\":\"{fingerprint}\",\"port\":7742,\"launchd\":\"bootstrapped\",\"service\":\"launchd\"}}\n")
  );
  assert_eq!(AllowList::read(&home.allow_file()).expect("the allow list").name(&client), Some("laptop"));
  let plist = read(&home.launch_agent_file());
  assert_eq!(
    ServiceValues::parse(Manager::Launchd, &plist).map(|values| (values.exe, values.port, values.log)),
    Some((home.binary_file(), 7742, home.launchd_log_file()))
  );
  assert_eq!(read(&home.binary_file()), "the build of the setup", "launchd runs a copy, never the file of a build");
  let (domain, service) = launchd_service(LAUNCHD_LABEL);
  assert_eq!(read(&calls), format!("print {service}\nbootstrap {domain} {}\n", home.launch_agent_file().display()));
  fs::write(&exe, "another build").expect("the executable");
  setup_agent(&home, &setup, &mut Vec::new()).expect("set up again");
  assert_eq!(read(&home.binary_file()), "the build of the setup", "the binary of an upgrade stays");
  let refused = setup_agent(&home, &Setup { name: "bad\nname", ..setup }, &mut Vec::new()).expect_err("a control character");
  assert_eq!(refused.code, Code::BadRequest);

  // a host without a manager: the identity and the allow list, and no agent starts
  let bare = Home::new(dir.path().join("bare"));
  let mut out = Vec::new();
  setup_agent(&bare, &Setup { manager: None, ..setup }, &mut out).expect("set up");
  let fingerprint = Identity::load(&bare.identity_dir()).expect("the identity").fingerprint();
  assert_eq!(
    String::from_utf8(out).expect("UTF-8"),
    format!("{{\"fingerprint\":\"{fingerprint}\",\"port\":7742,\"launchd\":\"none\",\"service\":\"none\"}}\n")
  );
  assert!(!bare.launch_agent_file().exists() && !bare.systemd_unit_file().exists() && !bare.binary_file().exists());
}

#[test]
fn a_link_at_the_path_of_the_service_gives_way_to_a_copy() {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let home = Home::new(dir.path().join("home"));
  let package = dir.path().join("package-brd-host");
  fs::write(&package, "the build of the package").expect("the package binary");
  // `brd install` links the client of a host to its package
  fs::create_dir_all(home.binary_file().parent().expect("a parent")).expect("the bin directory");
  std::os::unix::fs::symlink(&package, home.binary_file()).expect("the link of brd install");
  assert_eq!(agent_binary(&home, &package).expect("a copy"), home.binary_file());
  let metadata = fs::symlink_metadata(home.binary_file()).expect("the binary");
  assert!(!metadata.file_type().is_symlink(), "the service runs a file of its own, never the file of the package");
  assert_eq!(read(&home.binary_file()), "the build of the package");
}

/// A temporary home with a fake systemctl and a fake loginctl, and the executable of a setup. systemctl appends its
/// arguments and its `XDG_RUNTIME_DIR` to `systemctl-calls`, `is-active` answers whether `active` exists, and a call
/// whose arguments hold the text of `fail` fails. loginctl appends its arguments to `loginctl-calls`, and
/// `loginctl_script` answers
struct Systemd {
  dir: tempfile::TempDir,
  home: Home,
  exe: PathBuf,
  programs: Programs,
}

impl Systemd {
  fn new(loginctl_script: &str) -> Self {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let systemctl = dir.path().join("systemctl");
    let systemctl_text = format!(
      "#!/bin/sh\necho \"$* XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR\" >>'{calls}'\ncase \"$*\" in *\"$(cat '{fail}' 2>/dev/null || echo none-fails)\"*) echo 'Failed to connect to bus' >&2; exit 1;; esac\n[ \"$2\" != is-active ] || [ -e '{active}' ]\n",
      calls = dir.path().join("systemctl-calls").display(),
      fail = dir.path().join("fail").display(),
      active = dir.path().join("active").display(),
    );
    let loginctl = dir.path().join("loginctl");
    let exe = dir.path().join("brd-host");
    fs::write(&exe, "the build of the setup").expect("the executable");
    let systemd = Self {
      home: Home::new(dir.path().join("home")),
      exe,
      programs: Programs {
        launchctl: dir.path().join("no-launchctl"),
        systemctl: systemctl.clone(),
        loginctl,
      },
      dir,
    };
    fs::write(&systemctl, systemctl_text).expect("the fake");
    fs::set_permissions(&systemctl, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("executable");
    systemd.answer_loginctl(loginctl_script);
    systemd
  }

  /// The fake loginctl answers `script` from now on
  fn answer_loginctl(&self, script: &str) {
    let text = format!("#!/bin/sh\necho \"$*\" >>'{}'\n{script}\n", self.dir.path().join("loginctl-calls").display());
    fs::write(&self.programs.loginctl, text).expect("the fake");
    fs::set_permissions(&self.programs.loginctl, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("executable");
  }

  /// The calls of `program` since the last look
  fn calls(&self, program: &str) -> String {
    let file = self.dir.path().join(format!("{program}-calls"));
    let calls = read(&file);
    let _ = fs_retry::remove_file(file);
    calls
  }

  fn setup(&self) -> Setup<'_> {
    Setup {
      client: Identity::generate().expect("a client").fingerprint(),
      name: "laptop",
      port: 7742,
      bind: None,
      exe: &self.exe,
      binary: None,
      manager: Some(Manager::Systemd),
      programs: &self.programs,
      path: "/usr/bin",
      listen_wait: Duration::ZERO,
    }
  }

  /// The setup line of `setup --agent` of this home, or its refusal
  fn set_up(&self) -> Result<serde_json::Value, Refusal> {
    let mut out = Vec::new();
    setup_agent(&self.home, &self.setup(), &mut out)?;
    serde_json::from_slice(&out).map_err(|error| Refusal::new(Code::AgentError, format!("no setup line: {error}")))
  }
}

/// The `XDG_RUNTIME_DIR` that a systemctl call gets: the one of this process, else the one of the user manager
fn runtime_dir() -> String {
  std::env::var("XDG_RUNTIME_DIR")
    .ok()
    .filter(|dir| !dir.is_empty())
    .unwrap_or_else(|| format!("/run/user/{}", crate::sys::uid()))
}

#[test]
fn the_agent_setup_under_systemd_turns_the_linger_on_writes_the_unit_and_starts_it() {
  // the linger is off, and enable-linger turns it on
  let systemd = Systemd::new("[ \"$1\" != show-user ] || echo no");
  let home = &systemd.home;
  let line = systemd.set_up().expect("set up");
  assert_eq!(
    (&line["launchd"], &line["service"], &line["warning"]),
    (&json!("bootstrapped"), &json!("systemd"), &json!(null))
  );
  let uid = crate::sys::uid();
  assert_eq!(
    systemd.calls("loginctl"),
    format!("show-user {uid} --property=Linger --value\n--no-ask-password enable-linger {uid}\n")
  );
  let unit = read(&home.systemd_unit_file());
  assert_eq!(
    ServiceValues::parse(Manager::Systemd, &unit).map(|values| (values.exe, values.port, values.log)),
    Some((home.binary_file(), 7742, home.systemd_log_file()))
  );
  assert_eq!(read(&home.binary_file()), "the build of the setup", "systemd runs a copy, never the file of a build");
  assert!(
    home.systemd_log_file().parent().expect("a parent").is_dir(),
    "systemd appends to the log in a directory that exists"
  );
  let runtime = runtime_dir();
  assert_eq!(
    systemd.calls("systemctl"),
    format!(
      "--user daemon-reload XDG_RUNTIME_DIR={runtime}\n--user enable {SYSTEMD_UNIT} XDG_RUNTIME_DIR={runtime}\n--user is-active --quiet {SYSTEMD_UNIT} XDG_RUNTIME_DIR={runtime}\n--user restart {SYSTEMD_UNIT} XDG_RUNTIME_DIR={runtime}\n"
    )
  );
  assert!(!home.launch_agent_file().exists());

  // a setup again of an active unit restarts it, and a linger that is on stays
  fs::write(systemd.dir.path().join("active"), "").expect("an active unit");
  systemd.answer_loginctl("echo yes");
  assert_eq!(systemd.set_up().expect("set up again")["launchd"], json!("restarted"));
  assert_eq!(systemd.calls("loginctl"), format!("show-user {uid} --property=Linger --value\n"));
  assert!(systemd.calls("systemctl").ends_with(&format!("--user restart {SYSTEMD_UNIT} XDG_RUNTIME_DIR={runtime}\n")));
}

#[test]
fn a_linger_that_does_not_turn_on_is_a_warning_and_a_failed_systemctl_refuses() {
  let systemd = Systemd::new("[ \"$1\" = show-user ] && echo no && exit 0\necho 'Access denied' >&2\nexit 1");
  let line = systemd.set_up().expect("the setup goes on");
  assert_eq!(line["launchd"], json!("bootstrapped"));
  let warning = line["warning"].as_str().expect("a warning");
  assert!(warning.contains("Access denied"), "{warning}");
  assert!(warning.contains("systemd stops the agent at the last logout"), "{warning}");
  let user = std::env::var("USER").ok().filter(|user| !user.is_empty()).unwrap_or_else(|| crate::sys::uid().to_string());
  assert!(warning.ends_with(&format!("run `sudo loginctl enable-linger {user}` on the host")), "{warning}");

  fs::write(systemd.dir.path().join("fail"), "restart").expect("a restart that fails");
  let refused = systemd.set_up().expect_err("a failed systemctl");
  assert_eq!(refused.code, Code::LaunchdFailed);
  assert!(
    refused
      .message
      .starts_with(&format!("systemctl --user restart {SYSTEMD_UNIT} failed: Failed to connect to bus")),
    "{}",
    refused.message
  );
}

#[test]
fn a_local_setup_runs_a_copy_of_its_own_outside_the_path_binds_the_loopback_address_and_leaves_the_client_alone() {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let home = Home::new(dir.path().join("home"));
  let exe = dir.path().join("brd-host");
  fs::write(&exe, "this build").expect("the executable");
  // `brd install` links the client of this machine to the bundle of the app
  fs::create_dir_all(home.binary_file().parent().expect("a parent")).expect("the bin directory");
  std::os::unix::fs::symlink(&exe, home.binary_file()).expect("the link of brd install");
  let client_link = || fs::read_link(home.binary_file()).expect("the link of the client stays");

  let local = home.local_binary_file();
  assert_eq!(put_binary(&home, &exe).expect("a copy"), (local.clone(), true), "no binary there");
  assert_eq!(read(&local), "this build");
  assert!(!fs::symlink_metadata(&local).expect("the binary").file_type().is_symlink(), "a file of its own");
  assert_eq!(put_binary(&home, &exe).expect("no copy"), (local.clone(), false), "the same build stays");
  fs::write(&exe, "the next build").expect("the executable");
  assert_eq!(put_binary(&home, &exe).expect("a copy"), (local.clone(), true), "another build");
  assert_eq!(read(&local), "the next build");
  assert_eq!(client_link(), exe);

  let (launchctl, _) = fake_launchctl(dir.path());
  let programs = with_launchctl(&launchctl);
  let setup = Setup {
    client: Identity::generate().expect("a client").fingerprint(),
    name: "this Mac",
    port: 7742,
    bind: Some(IpAddr::V4(Ipv4Addr::LOCALHOST)),
    exe: &exe,
    binary: Some(&local),
    manager: Some(Manager::Launchd),
    programs: &programs,
    path: "/usr/bin",
    listen_wait: Duration::ZERO,
  };
  setup_agent(&home, &setup, &mut Vec::new()).expect("set up");
  let values = ServiceValues::parse(Manager::Launchd, &read(&home.launch_agent_file())).expect("the plist");
  assert_eq!((values.exe.as_path(), values.bind), (local.as_path(), setup.bind));
  assert_eq!(client_link(), exe, "the client of this machine stays the link of brd install");
}

#[cfg(target_os = "macos")]
#[test]
fn setup_removes_the_legacy_launch_agent_before_starting_the_new_one() {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let home = Home::new(dir.path().join("home"));
  let legacy_file = write_legacy_plist(&home, &legacy_plist(&home));
  let (launchctl, calls) = fake_launchctl_with_legacy_loaded(dir.path());
  let exe = migration_executable(dir.path());
  let programs = with_launchctl(&launchctl);
  let setup = migration_setup(&exe, &programs);

  setup_agent(&home, &setup, &mut Vec::new()).expect("set up");
  assert!(!legacy_file.exists(), "the old plist is removed");
  let (_, old_service) = launchd_service(LEGACY_LAUNCHD_LABEL);
  let (domain, new_service) = launchd_service(LAUNCHD_LABEL);
  assert_eq!(
    read(&calls),
    format!(
      "print {old_service}\nbootout {old_service}\nprint {old_service}\nprint {new_service}\nbootstrap {domain} {}\n",
      home.launch_agent_file().display()
    )
  );
}

#[cfg(target_os = "macos")]
#[test]
fn setup_refuses_to_remove_an_unrecognized_legacy_launch_agent() {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let home = Home::new(dir.path().join("home"));
  let legacy = legacy_plist(&home).replace("com.jetbrains.bd-host", "com.example.other");
  let legacy_file = write_legacy_plist(&home, &legacy);
  let (launchctl, calls) = fake_launchctl(dir.path());
  let exe = migration_executable(dir.path());
  let programs = with_launchctl(&launchctl);
  let setup = migration_setup(&exe, &programs);

  let refused = setup_agent(&home, &setup, &mut Vec::new()).expect_err("an unrecognized plist");
  assert_eq!(refused.code, Code::LaunchdFailed);
  assert_eq!(read(&legacy_file), legacy);
  assert_eq!(read(&calls), "");
}
