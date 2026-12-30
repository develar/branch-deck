use std::net::Ipv4Addr;

use pretty_assertions::assert_eq;

use super::*;

/// The values of an agent of `home` on 7742 under `manager`, without a bind
fn values(home: &str, manager: Manager) -> ServiceValues {
  let log = match manager {
    Manager::Launchd => format!("{home}/Library/Logs/brd-host.log"),
    Manager::Systemd => format!("{home}/.local/state/brd-host/brd-host.log"),
  };
  ServiceValues {
    exe: PathBuf::from(format!("{home}/.local/bin/brd-host")),
    port: 7742,
    bind: None,
    log: PathBuf::from(log),
    path: "/usr/bin".to_owned(),
  }
}

#[test]
fn launchd_loads_restarts_or_reloads() {
  assert_eq!(LaunchdStep::of(false, true), LaunchdStep::Bootstrap);
  assert_eq!(LaunchdStep::of(false, false), LaunchdStep::Bootstrap);
  assert_eq!(LaunchdStep::of(true, false), LaunchdStep::Kickstart);
  assert_eq!(LaunchdStep::of(true, true), LaunchdStep::Reload);
}

#[test]
fn the_plist_runs_serve_on_the_port_and_escapes_its_strings() {
  let values = values("/Users/a&b", Manager::Launchd);
  let plist = values.text(Manager::Launchd);
  assert!(plist.contains("<string>com.jetbrains.brd-host</string>"), "{plist}");
  assert!(
    plist.contains("<string>/Users/a&amp;b/.local/bin/brd-host</string>\n    <string>serve</string>\n    <string>--port</string>\n    <string>7742</string>"),
    "{plist}"
  );
  assert!(plist.contains("<key>KeepAlive</key>\n  <true/>"), "{plist}");
  assert!(plist.contains("<key>RunAtLoad</key>\n  <true/>"), "{plist}");
  assert!(!plist.contains("a&b"), "{plist}");
  assert_eq!(ServiceValues::parse(Manager::Launchd, &plist), Some(values));
  assert_eq!(ServiceValues::parse(Manager::Launchd, "<plist><dict></dict></plist>"), None);
  let other = plist.replace("<string>serve</string>", "<string>serve</string>\n    <string>--bind</string>");
  assert_eq!(ServiceValues::parse(Manager::Launchd, &other), None, "another argument list");
}

#[test]
fn the_plist_of_a_bind_runs_serve_on_that_address_only() {
  let loopback = Some(IpAddr::V4(Ipv4Addr::LOCALHOST));
  let plist = ServiceValues {
    bind: loopback,
    ..values("/Users/me", Manager::Launchd)
  }
  .text(Manager::Launchd);
  assert!(
    plist.contains("<string>--port</string>\n    <string>7742</string>\n    <string>--bind</string>\n    <string>127.0.0.1</string>\n  </array>"),
    "{plist}"
  );
  let values = ServiceValues::parse(Manager::Launchd, &plist).expect("the values");
  assert_eq!((values.port, values.bind), (7742, loopback));
  assert_eq!(values.text(Manager::Launchd), plist, "an upgrade finds the plist of its setup the same");
  let unparsed = plist.replace("<string>127.0.0.1</string>", "<string>the loopback</string>");
  assert_eq!(ServiceValues::parse(Manager::Launchd, &unparsed), None, "no address after --bind");
}

#[cfg(target_os = "macos")]
#[test]
fn only_the_old_setup_plist_is_eligible_for_migration() {
  let dir = tempfile::tempdir().expect("a temporary home");
  let home = Home::new(dir.path().join("home"));
  let legacy_values = ServiceValues {
    exe: home.legacy_binary_file(),
    log: home.legacy_launchd_log_file(),
    ..values("/unused", Manager::Launchd)
  };
  let legacy = plist_text_with_label(LEGACY_LAUNCHD_LABEL, &legacy_values);
  assert!(legacy_launch_agent_matches(&home, &legacy));
  assert!(!legacy_launch_agent_matches(&home, &legacy.replace("com.jetbrains.bd-host", "com.example.other")));
  assert!(!legacy_launch_agent_matches(
    &home,
    &legacy.replace("<true/>\n  <key>KeepAlive", "<false/>\n  <key>KeepAlive")
  ));
}

#[test]
fn the_unit_runs_serve_on_the_port_again_after_each_exit_and_keeps_the_runs_of_a_restart() {
  let values = values("/home/me", Manager::Systemd);
  let unit = values.text(Manager::Systemd);
  assert_eq!(
    unit,
    "[Unit]
Description=brd-host serve, the agent of the remote runs of Branch Deck
StartLimitIntervalSec=0

[Service]
ExecStart=/home/me/.local/bin/brd-host serve --port 7742
Environment=PATH=/usr/bin
Restart=always
RestartSec=1
KillMode=process
Delegate=yes
DelegateSubgroup=agent
StandardOutput=append:/home/me/.local/state/brd-host/brd-host.log
StandardError=append:/home/me/.local/state/brd-host/brd-host.log

[Install]
WantedBy=default.target
"
  );
  assert_eq!(ServiceValues::parse(Manager::Systemd, &unit), Some(values.clone()));
  let bound = ServiceValues {
    bind: Some(IpAddr::V4(Ipv4Addr::LOCALHOST)),
    ..values
  };
  let unit = bound.text(Manager::Systemd);
  assert!(unit.contains("\nExecStart=/home/me/.local/bin/brd-host serve --port 7742 --bind 127.0.0.1\n"), "{unit}");
  assert_eq!(ServiceValues::parse(Manager::Systemd, &unit), Some(bound), "an upgrade reads the bind back");
}

#[test]
fn the_unit_quotes_a_path_with_a_space_and_escapes_the_specifiers_and_the_variables() {
  let values = ServiceValues {
    exe: PathBuf::from("/home/a b/100%/$HOME/brd-host"),
    path: "/home/a b/bin:/usr/bin".to_owned(),
    log: PathBuf::from("/home/a b/100%/brd-host.log"),
    ..values("/home/a b", Manager::Systemd)
  };
  let unit = values.text(Manager::Systemd);
  assert!(unit.contains("\nExecStart=\"/home/a b/100%%/$$HOME/brd-host\" serve --port 7742\n"), "{unit}");
  assert!(unit.contains("\nEnvironment=\"PATH=/home/a b/bin:/usr/bin\"\n"), "{unit}");
  assert!(unit.contains("\nStandardOutput=append:/home/a b/100%%/brd-host.log\n"), "{unit}");
  assert_eq!(ServiceValues::parse(Manager::Systemd, &unit), Some(values));
}

#[test]
fn a_unit_of_another_shape_has_no_values_and_a_file_names_its_manager() {
  let unit = values("/home/me", Manager::Systemd).text(Manager::Systemd);
  for other in [
    unit.replace(" serve --port", " run --port"),
    unit.replace("Environment=PATH=", "Environment=HOME="),
    unit.replace("append:", "journal:"),
    unit.replace("ExecStart=/home", "ExecStart=\"/home"),
    unit.replace("ExecStart=", "ExecStartPre="),
  ] {
    assert_eq!(ServiceValues::parse(Manager::Systemd, &other), None, "{other}");
  }
  assert_eq!(ServiceValues::parse(Manager::Launchd, &unit), None, "a unit is no plist");
  assert_eq!(Manager::of_file(Path::new("/home/me/.config/systemd/user/brd-host.service")), Manager::Systemd);
  assert_eq!(Manager::of_file(Path::new("/Users/me/Library/LaunchAgents/com.jetbrains.brd-host.plist")), Manager::Launchd);
}
