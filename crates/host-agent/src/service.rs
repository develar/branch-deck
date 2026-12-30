//! The service manager that keeps `serve` running on a host (openspec/specs/cli/host/spec.md, "setup", "upgrade"):
//! launchd on macOS with the `LaunchAgent` `com.jetbrains.brd-host`, systemd on Linux with the user unit
//! `brd-host.service`. The text of each definition, its parse, and the calls of `launchctl`, `systemctl` and `loginctl`
//! do not depend on the platform of the build, so a test drives either manager with fake programs. Only
//! [`Manager::of_this_host`] reads the platform.

use crate::files::write_private;
use crate::home::Home;
use crate::{child, sys};
#[cfg(target_os = "macos")]
use host_link::proto::LEGACY_LAUNCHD_LABEL;
use host_link::proto::{LAUNCHD_LABEL, SYSTEMD_UNIT};
use host_link::refusal::{Code, Refusal};
use std::ffi::OsStr;
use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
#[cfg(target_os = "macos")]
use sync_utils::fs_retry;

/// The deadline of each call of `launchctl`, `systemctl` or `loginctl`
const CALL: Duration = Duration::from_secs(30);

/// How long a reload waits for launchd to unload the old service
const UNLOAD_WAIT: Duration = Duration::from_secs(10);

/// The directory that tells that Linux booted with systemd, as `sd_booted` reads it
const SYSTEMD_BOOTED: &str = "/run/systemd/system";

/// The service manager of a host
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manager {
  /// launchd on macOS: the `LaunchAgent` `com.jetbrains.brd-host`
  Launchd,
  /// systemd on Linux: the user unit `brd-host.service`
  Systemd,
}

impl Manager {
  /// The manager of this host: launchd on macOS, systemd on a Linux that booted with it, else none. Without a manager
  /// the agent runs only by hand (`brd-host serve`)
  pub fn of_this_host() -> Option<Self> {
    if cfg!(target_os = "macos") {
      Some(Self::Launchd)
    } else if cfg!(target_os = "linux") && Path::new(SYSTEMD_BOOTED).is_dir() {
      Some(Self::Systemd)
    } else {
      None
    }
  }

  /// The manager whose definition `file` is: a `.service` file is a unit of systemd, any other file a plist of launchd
  pub fn of_file(file: &Path) -> Self {
    if file.extension() == Some(OsStr::new("service")) {
      Self::Systemd
    } else {
      Self::Launchd
    }
  }

  /// `launchd` or `systemd`, as the setup line names it
  pub const fn name(self) -> &'static str {
    match self {
      Self::Launchd => "launchd",
      Self::Systemd => "systemd",
    }
  }

  /// The name of the definition in a message: `the LaunchAgent` or `the systemd unit`
  pub(crate) const fn definition(self) -> &'static str {
    match self {
      Self::Launchd => "the LaunchAgent",
      Self::Systemd => "the systemd unit",
    }
  }

  /// The file of the definition of the agent
  pub fn file(self, home: &Home) -> PathBuf {
    match self {
      Self::Launchd => home.launch_agent_file(),
      Self::Systemd => home.systemd_unit_file(),
    }
  }

  /// The log of `serve` under this manager
  pub fn log_file(self, home: &Home) -> PathBuf {
    match self {
      Self::Launchd => home.launchd_log_file(),
      Self::Systemd => home.systemd_log_file(),
    }
  }
}

/// The programs that drive the managers; a test gives fake ones
#[derive(Clone, Debug)]
pub struct Programs {
  pub launchctl: PathBuf,
  pub systemctl: PathBuf,
  pub loginctl: PathBuf,
}

impl Default for Programs {
  fn default() -> Self {
    Self {
      launchctl: PathBuf::from("launchctl"),
      systemctl: PathBuf::from("systemctl"),
      loginctl: PathBuf::from("loginctl"),
    }
  }
}

/// The values of the definition of the agent: what the manager runs, and how
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ServiceValues {
  pub(crate) exe: PathBuf,
  pub(crate) port: u16,
  /// The address of `--bind`: every address without it
  pub(crate) bind: Option<IpAddr>,
  pub(crate) log: PathBuf,
  /// The `PATH` of `serve`
  pub(crate) path: String,
}

impl ServiceValues {
  /// The values of the definition `text` of `manager`, or `None` when it is not of the shape of [`ServiceValues::text`]:
  /// the program, `serve`, `--port` and the port, then maybe `--bind` and an address as its arguments, a `PATH` and a log
  pub(crate) fn parse(manager: Manager, text: &str) -> Option<Self> {
    match manager {
      Manager::Launchd => parse_plist(text),
      Manager::Systemd => parse_unit(text),
    }
  }

  /// The definition that `setup` writes for these values
  pub(crate) fn text(&self, manager: Manager) -> String {
    match manager {
      Manager::Launchd => plist_text_with_label(LAUNCHD_LABEL, self),
      Manager::Systemd => self.unit_text(),
    }
  }

  /// The arguments of the binary: `serve --port <port>`, then `--bind <address>` for a bind address
  fn arguments(&self) -> Vec<String> {
    let mut arguments = vec!["serve".to_owned(), "--port".to_owned(), self.port.to_string()];
    if let Some(bind) = self.bind {
      arguments.extend(["--bind".to_owned(), bind.to_string()]);
    }
    arguments
  }

  /// The user unit: `serve` at the start of the user manager and again 1 s after each exit, with no limit of the
  /// restarts, its output appended to `log`. `KillMode=process` stops only `serve`, so a run lives on when systemd
  /// restarts the agent; each supervisor has a session of its own too. `Delegate` lets `serve` make the groups of its
  /// background runs in the group of the unit, itself in the subgroup `agent` (`crate::background`)
  fn unit_text(&self) -> String {
    let exec: Vec<String> = std::iter::once(self.exe.to_string_lossy().into_owned())
      .chain(self.arguments())
      .map(|word| unit_word(&word, true))
      .collect();
    let environment = unit_word(&format!("PATH={}", self.path), false);
    let log = self.log.to_string_lossy().replace('%', "%%");
    format!(
      "[Unit]
Description=brd-host serve, the agent of the remote runs of Branch Deck
StartLimitIntervalSec=0

[Service]
ExecStart={exec}
Environment={environment}
Restart=always
RestartSec=1
KillMode=process
Delegate=yes
DelegateSubgroup={agent}
StandardOutput=append:{log}
StandardError=append:{log}

[Install]
WantedBy=default.target
",
      exec = exec.join(" "),
      agent = crate::background::AGENT_GROUP
    )
  }
}

/// The binary, the port and the bind of the arguments `[exe, serve, --port, port]` with maybe `[--bind, address]`
fn program(arguments: &[String]) -> Option<(PathBuf, u16, Option<IpAddr>)> {
  let (exe, serve, flag, port, bind) = match arguments {
    [exe, serve, flag, port] => (exe, serve, flag, port, None),
    [exe, serve, flag, port, bind_flag, bind] if bind_flag == "--bind" => (exe, serve, flag, port, Some(bind.parse().ok()?)),
    _ => return None,
  };
  if exe.is_empty() || serve != "serve" || flag != "--port" {
    return None;
  }
  Some((PathBuf::from(exe), port.parse().ok()?, bind))
}

fn parse_unit(text: &str) -> Option<ServiceValues> {
  let value = |key: &str| text.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('='));
  let (exe, port, bind) = program(&unit_words(value("ExecStart")?, true)?)?;
  let environment = unit_words(value("Environment")?, false)?;
  let [assignment] = environment.as_slice() else { return None };
  Some(ServiceValues {
    exe,
    port,
    bind,
    log: PathBuf::from(value("StandardOutput")?.strip_prefix("append:")?.replace("%%", "%")),
    path: assignment.strip_prefix("PATH=")?.to_owned(),
  })
}

/// One word of a line of a unit: `%` doubled, as systemd reads a specifier, and `$` doubled in `ExecStart`, as systemd
/// reads a variable there; in double quotes with `\` escapes when it has a space, a quote, a backslash or a `;`
fn unit_word(word: &str, exec: bool) -> String {
  let mut escaped = word.replace('%', "%%");
  if exec {
    escaped = escaped.replace('$', "$$");
  }
  let plain = !escaped.is_empty() && !escaped.chars().any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '\\' | ';'));
  if plain {
    escaped
  } else {
    format!("\"{}\"", escaped.replace('\\', "\\\\").replace('"', "\\\""))
  }
}

/// The words of a line of a unit that [`unit_word`] wrote, or `None` for a line of another shape
fn unit_words(line: &str, exec: bool) -> Option<Vec<String>> {
  let mut words = Vec::new();
  let mut chars = line.chars().peekable();
  loop {
    while chars.next_if(|c| c.is_whitespace()).is_some() {}
    let Some(&first) = chars.peek() else { break };
    let mut word = String::new();
    if first == '"' {
      chars.next();
      loop {
        match chars.next()? {
          '\\' => word.push(chars.next()?),
          '"' => break,
          c => word.push(c),
        }
      }
      if chars.peek().is_some_and(|c| !c.is_whitespace()) {
        return None;
      }
    } else {
      while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
        if matches!(c, '"' | '\'' | '\\') {
          return None;
        }
        word.push(c);
      }
    }
    let word = word.replace("%%", "%");
    words.push(if exec { word.replace("$$", "$") } else { word });
  }
  Some(words)
}

/// What the manager did at a setup, and a warning for the person
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Started {
  /// `bootstrapped` for a service that was not loaded or not active, `restarted` for one that was
  pub(crate) step: &'static str,
  pub(crate) warning: Option<String>,
}

/// Writes the definition of `values` for `manager` and starts or restarts the service
pub(crate) fn start(home: &Home, manager: Manager, values: &ServiceValues, programs: &Programs) -> Result<Started, Refusal> {
  match manager {
    Manager::Launchd => start_launchd(home, values, &programs.launchctl).map(|step| Started { step, warning: None }),
    Manager::Systemd => start_systemd(home, values, programs),
  }
}

/// Restarts the service of the agent, as the watchdog of an upgrade does after it restored the previous binary.
/// Answers the name of the service
pub(crate) fn restart(manager: Manager, programs: &Programs) -> Result<String, String> {
  match manager {
    Manager::Launchd => {
      let (_, service) = launchd_service(LAUNCHD_LABEL);
      launchctl(&programs.launchctl, &["kickstart", "-k", &service]).map(|()| service)
    }
    Manager::Systemd => systemctl(&programs.systemctl, &["restart", SYSTEMD_UNIT]).map(|()| SYSTEMD_UNIT.to_owned()),
  }
}

/// Writes `text` to the definition `file` when the file holds another text, after the directories of the file and of
/// `log`. Answers whether it wrote
fn write_definition(file: &Path, log: &Path, text: &str) -> Result<bool, Refusal> {
  let changed = fs::read_to_string(file).ok().as_deref() != Some(text);
  if changed {
    let written = [file.parent(), log.parent()]
      .into_iter()
      .flatten()
      .try_for_each(fs::create_dir_all)
      .and_then(|()| write_private(file, text.as_bytes()));
    written.map_err(|error| Refusal::new(Code::AgentError, format!("cannot write {}: {error}", file.display())))?;
  }
  Ok(changed)
}

/// What launchd needs to run the current plist
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LaunchdStep {
  /// The service is not loaded: load it
  Bootstrap,
  /// The service is loaded with another plist: unload it, then load it
  Reload,
  /// The service is loaded with this plist: restart it, so it runs the binary on disk
  Kickstart,
}

impl LaunchdStep {
  pub(crate) const fn of(loaded: bool, plist_changed: bool) -> Self {
    match (loaded, plist_changed) {
      (false, _) => Self::Bootstrap,
      (true, true) => Self::Reload,
      (true, false) => Self::Kickstart,
    }
  }
}

fn start_launchd(home: &Home, values: &ServiceValues, launchctl_program: &Path) -> Result<&'static str, Refusal> {
  #[cfg(target_os = "macos")]
  remove_legacy_launch_agent(home, launchctl_program)?;
  let plist_file = home.launch_agent_file();
  let changed = write_definition(&plist_file, &values.log, &values.text(Manager::Launchd))?;
  let (domain, service) = launchd_service(LAUNCHD_LABEL);
  let launchctl = |args: &[&str]| launchctl(launchctl_program, args);
  let plist_arg = plist_file.to_string_lossy();
  let loaded = || launchctl(&["print", &service]).is_ok();
  let started = match LaunchdStep::of(loaded(), changed) {
    LaunchdStep::Kickstart => launchctl(&["kickstart", "-k", &service]).map(|()| "restarted"),
    LaunchdStep::Reload => launchctl(&["bootout", &service]).and_then(|()| {
      let unloading = Instant::now();
      while loaded() && unloading.elapsed() < UNLOAD_WAIT {
        std::thread::sleep(Duration::from_millis(200));
      }
      launchctl(&["bootstrap", &domain, &plist_arg]).map(|()| "bootstrapped")
    }),
    LaunchdStep::Bootstrap => launchctl(&["bootstrap", &domain, &plist_arg]).map(|()| "bootstrapped"),
  };
  started.map_err(|message| Refusal::new(Code::LaunchdFailed, message))
}

/// The launchd domain of the user, `gui/<uid>`, and the service of `label` in it
pub(crate) fn launchd_service(label: &str) -> (String, String) {
  let domain = format!("gui/{}", sys::uid());
  let service = format!("{domain}/{label}");
  (domain, service)
}

/// Runs `launchctl <args>` with the program `program` under the deadline of a call
pub(crate) fn launchctl(program: &Path, args: &[&str]) -> Result<(), String> {
  let os_args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
  let output = child::run(program, &os_args, CALL)?;
  if output.status.success() {
    Ok(())
  } else {
    Err(format!("launchctl {} failed: {} ({})", args.join(" "), output.diagnostic(), output.status))
  }
}

/// Keeps the linger of the user, then writes the unit, reloads systemd, enables the unit, and restarts it. The answer
/// is `restarted` for a unit that was active, else `bootstrapped`
fn start_systemd(home: &Home, values: &ServiceValues, programs: &Programs) -> Result<Started, Refusal> {
  let warning = keep_linger(&programs.loginctl);
  write_definition(&home.systemd_unit_file(), &values.log, &values.text(Manager::Systemd))?;
  let systemctl = |args: &[&str]| systemctl(&programs.systemctl, args).map_err(|message| Refusal::new(Code::LaunchdFailed, message));
  systemctl(&["daemon-reload"])?;
  systemctl(&["enable", SYSTEMD_UNIT])?;
  let active = systemctl(&["is-active", "--quiet", SYSTEMD_UNIT]).is_ok();
  systemctl(&["restart", SYSTEMD_UNIT])?;
  Ok(Started {
    step: if active { "restarted" } else { "bootstrapped" },
    warning,
  })
}

/// Runs `systemctl --user <args>` with the program `program` under the deadline of a call. Without `XDG_RUNTIME_DIR`
/// the call gets `/run/user/<uid>`, where the user manager listens, as an ssh session without `pam_systemd` lacks it
pub(crate) fn systemctl(program: &Path, args: &[&str]) -> Result<(), String> {
  let os_args: Vec<&OsStr> = std::iter::once("--user").chain(args.iter().copied()).map(OsStr::new).collect();
  let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
    .is_none_or(|dir| dir.is_empty())
    .then(|| PathBuf::from(format!("/run/user/{}", sys::uid())));
  let env: Vec<(&str, &OsStr)> = runtime_dir.iter().map(|dir| ("XDG_RUNTIME_DIR", dir.as_os_str())).collect();
  let output = child::run_with_env(program, &os_args, &env, CALL)?;
  if output.status.success() {
    Ok(())
  } else {
    Err(format!("systemctl --user {} failed: {} ({})", args.join(" "), output.diagnostic(), output.status))
  }
}

/// Keeps the user manager of systemd, and so the agent, alive after the last session of the user ends: `loginctl
/// enable-linger` when `loginctl show-user` does not say `yes` for the linger. Answers a warning with the command for
/// root when that fails: the setup goes on, and the agent then stops at the last logout
fn keep_linger(loginctl: &Path) -> Option<String> {
  let uid = sys::uid().to_string();
  let run = |args: &[&str]| {
    let os_args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    child::run(loginctl, &os_args, CALL)
  };
  let lingers = run(&["show-user", &uid, "--property=Linger", "--value"]).is_ok_and(|output| output.status.success() && output.stdout.trim() == "yes");
  if lingers {
    return None;
  }
  let why = match run(&["--no-ask-password", "enable-linger", &uid]) {
    Ok(output) if output.status.success() => return None,
    Ok(output) => format!("{} ({})", output.diagnostic(), output.status),
    Err(message) => message,
  };
  let user = std::env::var("USER").ok().filter(|user| !user.is_empty()).unwrap_or(uid);
  Some(format!(
    "`loginctl enable-linger` failed: {why}. Without the linger, systemd stops the agent at the last logout of {user}; run `sudo loginctl enable-linger {user}` on the host"
  ))
}

#[cfg(target_os = "macos")]
fn remove_legacy_launch_agent(home: &Home, launchctl_program: &Path) -> Result<(), Refusal> {
  let plist_file = home.legacy_launch_agent_file();
  let text = match fs::read_to_string(&plist_file) {
    Ok(text) => text,
    Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
    Err(error) => return Err(Refusal::new(Code::AgentError, format!("cannot read {}: {error}", plist_file.display()))),
  };
  if !legacy_launch_agent_matches(home, &text) {
    return Err(Refusal::new(
      Code::LaunchdFailed,
      format!(
        "the legacy LaunchAgent {} is not the plist `bd-host setup` writes; refusing to remove it",
        plist_file.display()
      ),
    ));
  }

  let (_, service) = launchd_service(LEGACY_LAUNCHD_LABEL);
  let run_launchctl = |args: &[&str]| launchctl(launchctl_program, args);
  let mut loaded = run_launchctl(&["print", &service]).is_ok();
  if loaded {
    run_launchctl(&["bootout", &service]).map_err(|message| Refusal::new(Code::LaunchdFailed, message))?;
    let unloading = Instant::now();
    while loaded && unloading.elapsed() < UNLOAD_WAIT {
      std::thread::sleep(Duration::from_millis(200));
      loaded = run_launchctl(&["print", &service]).is_ok();
    }
    if loaded {
      return Err(Refusal::new(Code::LaunchdFailed, format!("launchd did not unload {service}")));
    }
  }
  fs_retry::remove_file(&plist_file).map_err(|error| Refusal::new(Code::AgentError, format!("cannot remove {}: {error}", plist_file.display())))
}

#[cfg(target_os = "macos")]
pub(crate) fn legacy_launch_agent_matches(home: &Home, text: &str) -> bool {
  let Some(values) = parse_plist(text) else {
    return false;
  };
  if values.exe != home.legacy_binary_file() || values.log != home.legacy_launchd_log_file() {
    return false;
  }
  values.bind.is_none() && plist_text_with_label(LEGACY_LAUNCHD_LABEL, &values) == text
}

/// The `LaunchAgent`: `serve --port <port>`, with `--bind <bind>` when it has one, at login and again after each exit,
/// with its output in `log`. `AbandonProcessGroup` keeps a run alive when launchd restarts the agent; each supervisor
/// has a session of its own too
pub(crate) fn plist_text_with_label(label: &str, values: &ServiceValues) -> String {
  let arguments: String = std::iter::once(values.exe.to_string_lossy().into_owned())
    .chain(values.arguments())
    .map(|argument| format!("\n    <string>{}</string>", xml_escape(&argument)))
    .collect::<Vec<_>>()
    .concat();
  let log = xml_escape(&values.log.to_string_lossy());
  let path = xml_escape(&values.path);
  format!(
    r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{label}</string>
  <key>ProgramArguments</key>
  <array>{arguments}
  </array>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key>
    <string>{path}</string>
  </dict>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>AbandonProcessGroup</key>
  <true/>
  <key>StandardOutPath</key>
  <string>{log}</string>
  <key>StandardErrorPath</key>
  <string>{log}</string>
</dict>
</plist>
"#
  )
}

fn xml_escape(text: &str) -> String {
  text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn parse_plist(plist: &str) -> Option<ServiceValues> {
  let after = |key: &str| plist.split_once(&format!("<key>{key}</key>")).map(|(_, rest)| rest);
  let (arguments, _) = after("ProgramArguments")?.split_once("</array>")?;
  let arguments: Vec<String> = arguments.split("<string>").skip(1).filter_map(string_value).collect();
  let (exe, port, bind) = program(&arguments)?;
  let first_string = |key: &str| after(key)?.split_once("<string>").and_then(|(_, rest)| string_value(rest));
  Some(ServiceValues {
    exe,
    port,
    bind,
    log: PathBuf::from(first_string("StandardOutPath")?),
    path: first_string("PATH")?,
  })
}

/// The text of a `<string>` element from its start up to `</string>`, unescaped
fn string_value(rest: &str) -> Option<String> {
  let (value, _) = rest.split_once("</string>")?;
  Some(value.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"))
}

#[cfg(test)]
#[path = "service_test.rs"]
mod service_test;
