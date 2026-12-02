use crate::lease_clean::parse_clean_rules;
use crate::slot_config::{Declared, ProcessRule, SlotConfig, parse_slot_config};
use pretty_assertions::assert_eq;
use sync_utils::process_scan::ProcessInfo;

const TABLE: &str = r#"
[lease]
clean = [{ delete = "out" }]

[slot]
servers = [
  { program = "language-daemon", args = ["guardian"] },
  { program = "router" },
]
ignore = [{ program = "user-host", args = ["run"] }]
"#;

fn process(argv: &[&str]) -> ProcessInfo {
  ProcessInfo {
    pid: 42,
    parent: 1,
    group: 42,
    name: argv.first().map_or("daemon", |program| program.rsplit('/').next().unwrap_or(program)).to_string(),
    cwd: None,
    argv: argv.iter().map(ToString::to_string).collect(),
    started: Some(1),
    terminal: false,
    session_leader: true,
  }
}

fn rule(program: &str, args: &[&str]) -> ProcessRule {
  ProcessRule {
    program: program.to_string(),
    args: args.iter().map(ToString::to_string).collect(),
  }
}

#[test]
fn the_slot_table_declares_servers_and_ignored_processes_beside_the_lease_rules() {
  let config = parse_slot_config(TABLE).unwrap();
  assert_eq!(
    config,
    SlotConfig {
      servers: vec![rule("language-daemon", &["guardian"]), rule("router", &[])],
      ignore: vec![rule("user-host", &["run"])],
    }
  );
  assert_eq!(parse_clean_rules(TABLE).unwrap().len(), 1);
  assert_eq!(parse_slot_config("[lease]\nclean = []\n").unwrap(), SlotConfig::default());
}

#[test]
fn an_unknown_key_or_a_program_with_a_directory_is_an_error() {
  let unknown = parse_slot_config("[slot]\nstop = []\n").unwrap_err().to_string();
  assert!(unknown.contains("unknown key slot.stop"), "{unknown}");
  let path = parse_slot_config("[slot]\nservers = [{ program = \"/opt/bin/daemon\" }]\n").unwrap_err().to_string();
  assert!(path.contains("slot.servers[0]") && path.contains("without a directory"), "{path}");
  let pattern = parse_slot_config("[slot]\nignore = [\"*daemon*\"]\n").unwrap_err().to_string();
  assert!(pattern.contains("a rule is a table"), "{pattern}");
  // the lease rules stay in force beside a table they can't read
  assert_eq!(parse_clean_rules("[slot]\nstop = []\n\n[lease]\nclean = [{ delete = \"out\" }]\n").unwrap().len(), 1);
}

#[test]
fn a_rule_matches_the_file_name_of_the_program_and_the_first_arguments_never_a_text_of_the_line() {
  let config = parse_slot_config(TABLE).unwrap();
  let guardian = process(&["/opt/tools/bin/language-daemon", "guardian", "--", "/opt/tools/bin/router"]);
  assert_eq!(config.declared(&guardian), Some(Declared::Server(&config.servers[0])));
  assert_eq!(config.declared(&process(&["/opt/tools/bin/router", "--stdio"])), Some(Declared::Server(&config.servers[1])));
  assert!(config.ignores(&process(&["/home/user/.local/bin/user-host", "run"])));
  // another subcommand of the program, a search for the text of a rule, and its log are no server
  assert_eq!(config.declared(&process(&["/opt/tools/bin/language-daemon", "embedded"])), None);
  assert_eq!(config.declared(&process(&["rg", "/language-daemon guardian ", "."])), None);
  assert_eq!(config.declared(&process(&["tail", "-f", "language-daemon guardian.log"])), None);
  assert_eq!(config.declared(&process(&["/opt/tools/bin/user-host"])), None);
  // without its argv a process is told by its command name, for a rule without arguments only
  let unread = ProcessInfo {
    argv: Vec::new(),
    name: "router".to_string(),
    ..process(&[])
  };
  assert_eq!(config.server(&unread), Some(&config.servers[1]));
  assert_eq!(rule("language-daemon", &["guardian"]).describe(), "language-daemon guardian");
}

#[test]
fn a_process_with_a_terminal_or_without_a_known_start_is_never_declared() {
  let config = parse_slot_config(TABLE).unwrap();
  let shell = ProcessInfo {
    terminal: true,
    ..process(&["/opt/tools/bin/router"])
  };
  assert_eq!(config.declared(&shell), None);
  let unknown = ProcessInfo {
    started: None,
    ..process(&["/home/user/.local/bin/user-host", "run"])
  };
  assert_eq!(config.declared(&unknown), None);
}

#[test]
fn the_table_is_read_from_the_main_worktree_of_the_pool_and_one_that_does_not_parse_declares_nothing() {
  let repo = tempfile::tempdir().unwrap();
  let git_common_dir = repo.path().join(".git");
  std::fs::create_dir_all(&git_common_dir).unwrap();
  assert_eq!(SlotConfig::of_pool(&git_common_dir), (SlotConfig::default(), None));
  std::fs::write(repo.path().join(".branchdeck.toml"), TABLE).unwrap();
  assert_eq!(SlotConfig::of_pool(&git_common_dir), (parse_slot_config(TABLE).unwrap(), None));
  std::fs::write(repo.path().join(".branchdeck.toml"), "[slot]\nstop = []\n").unwrap();
  let (config, warning) = SlotConfig::of_pool(&git_common_dir);
  assert_eq!(config, SlotConfig::default());
  assert!(warning.as_deref().is_some_and(|warning| warning.contains("unknown key slot.stop")), "{warning:?}");
  // a bare repository has no main worktree
  assert_eq!(SlotConfig::of_pool(repo.path()), (SlotConfig::default(), None));
}
