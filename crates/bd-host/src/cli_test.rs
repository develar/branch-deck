use pretty_assertions::assert_eq;

use super::*;

const SPEC: &str = include_str!("../../../openspec/specs/cli/host/spec.md");

/// The options of a run of the command line `argv`
fn options_of(argv: &[&str]) -> RunOptions {
  let Cli { command: Command::Run(args) } = Cli::try_parse_from(argv).expect("a command line") else {
    panic!("not a run: {argv:?}");
  };
  run_options(&args)
}

/// The command line of bt in the spec gives the run options that bt needs: the working tree, niceness 0, so a run of
/// bt does not yield the CPU, and no outputs, so the local copy of an output of `[host]` stays. A person gets the
/// niceness of the weight of the run, which the client decides (`host_client::run::default_nice`), and the outputs
#[test]
fn the_command_line_of_bt_gives_niceness_0_and_no_outputs() {
  let bt = "brd-host run <alias> --nice 0 --no-outputs --fetch out/bt-runs --report-fd 3 -- <command…>";
  assert!(SPEC.contains(&format!("`{bt}`")), "the spec names the command line of bt");
  let bt = bt.replace("<alias>", "studio").replace("<command…>", "bt test");
  let argv: Vec<&str> = bt.split(' ').collect();
  assert_eq!(
    options_of(&argv),
    RunOptions {
      working_tree: true,
      nice: Some(0),
      outputs: false,
      apply: false,
      repo_by_name: true,
      heavy: false,
      exclusive: false,
      max: None,
      admit_now: false,
      max_queue: None,
      no_repo: false,
      background: None,
    }
  );
  assert_eq!(
    options_of(&["brd-host", "run", "studio", "--", "make"]),
    RunOptions {
      working_tree: true,
      nice: None,
      outputs: true,
      apply: false,
      repo_by_name: true,
      heavy: false,
      exclusive: false,
      max: None,
      admit_now: false,
      max_queue: None,
      no_repo: false,
      background: None,
    }
  );
  assert!(options_of(&["brd-host", "run", "studio", "--heavy", "--", "make"]).heavy, "--heavy");
  assert!(options_of(&["brd-host", "run", "studio", "--exclusive", "--", "make"]).exclusive, "--exclusive");
  assert_eq!(
    options_of(&["brd-host", "run", "studio", "--max-queue", "30m", "--", "make"]).max_queue,
    Some(Duration::from_mins(30)),
    "--max-queue takes a duration as --max does"
  );
}

/// `--measure-as <class>` names the class of the measures of a run, which the client sends with it; it takes a value
#[test]
fn measure_as_names_the_class_of_the_measures() {
  let class_of = |argv: &[&str]| match Cli::try_parse_from(argv).map(|cli| cli.command) {
    Ok(Command::Run(args)) => Ok(args.measure_as),
    Ok(command) => panic!("not a run: {command:?}"),
    Err(error) => Err(error.kind()),
  };
  assert_eq!(
    class_of(&["brd-host", "run", "studio", "--measure-as", "accio-gate", "--", "bash", "-c", "./gate.sh 1a2b"]),
    Ok(Some("accio-gate".to_owned()))
  );
  assert_eq!(class_of(&["brd-host", "run", "studio", "--", "make"]), Ok(None));
  assert!(class_of(&["brd-host", "run", "studio", "--measure-as", "--", "make"]).is_err(), "a class is a value");
}

/// `--group <group>` names the group of a run in the heavy queue, and so does `BRD_HOST_GROUP`, which an orchestrator
/// sets once for all its agents; the flag wins over the variable, and an empty variable names none
#[test]
fn group_names_the_group_of_the_run_by_the_flag_or_the_environment() {
  let group_of = |argv: &[&str]| match Cli::try_parse_from(argv).map(|cli| cli.command) {
    Ok(Command::Run(args)) => args.group().map(str::to_owned),
    Ok(command) => panic!("not a run: {command:?}"),
    Err(error) => panic!("{error}"),
  };
  let flagged = ["brd-host", "run", "studio", "--group", "typing", "--", "make"];
  {
    let _unset = test_utils::env_vars::EnvVars::set_and_remove::<&str>(&[], &["BRD_HOST_GROUP".to_owned()]);
    assert_eq!(group_of(&flagged), Some("typing".to_owned()));
    assert_eq!(group_of(&["brd-host", "run", "studio", "--", "make"]), None, "the affinity is the group");
  }
  let _set = test_utils::env_vars::EnvVars::set(&[("BRD_HOST_GROUP", "session-7")]);
  assert_eq!(group_of(&["brd-host", "run", "studio", "--", "make"]), Some("session-7".to_owned()));
  assert_eq!(group_of(&flagged), Some("typing".to_owned()), "the flag wins");
  let _empty = test_utils::env_vars::EnvVars::set(&[("BRD_HOST_GROUP", "")]);
  assert_eq!(group_of(&["brd-host", "run", "studio", "--", "make"]), None, "an empty variable names no group");
}

/// The setup of the command line `argv`, or the error of clap
fn setup_of(argv: &[&str]) -> Result<SetupArgs, clap::Error> {
  Cli::try_parse_from(argv).map(|cli| match cli.command {
    Command::Setup(args) => args,
    command => panic!("not a setup: {command:?}"),
  })
}

/// `setup --local` takes an alias, `local` by default, and the options of `setup <alias>`; `--agent` goes alone
#[test]
fn setup_takes_an_alias_or_local_or_agent() {
  let local = setup_of(&["brd-host", "setup", "--local"]).expect("setup --local");
  assert_eq!((local.local, local.alias.as_deref(), local.port), (true, None, DEFAULT_PORT));
  let named = setup_of(&["brd-host", "setup", "--local", "laptop", "--repo", "~/projects/branch-deck", "--port", "7743"]).expect("an alias");
  assert_eq!((named.alias.as_deref(), named.repo.as_str(), named.port), (Some("laptop"), "~/projects/branch-deck", 7743));
  let ssh = setup_of(&["brd-host", "setup", "studio"]).expect("setup <alias>");
  assert_eq!((ssh.local, ssh.alias.as_deref(), ssh.via), (false, Some("studio"), None));
  let via = setup_of(&["brd-host", "setup", "studio", "--via", "ssh"]).expect("setup <alias> --via ssh");
  assert_eq!(via.via, Some(ViaArg::Ssh));
  let client = "ab".repeat(32);
  let agent = setup_of(&["brd-host", "setup", "--agent", "--client", &client, "--name", "x"]).expect("setup --agent");
  assert!(agent.agent && !agent.local);
  for argv in [
    &["brd-host", "setup"][..],
    &["brd-host", "setup", "--local", "--agent", "--client", &client, "--name", "x"],
    &["brd-host", "setup", "studio", "--agent", "--client", &client, "--name", "x"],
    &["brd-host", "setup", "--local", "--client", &client],
    &["brd-host", "setup", "--local", "--via", "ssh"],
    &["brd-host", "setup", "studio", "--via", "udp"],
  ] {
    assert!(setup_of(argv).is_err(), "{argv:?}");
  }
}

/// `--max` takes seconds, or numbers with `h`, `m` and `s` in this order, from 1 s to 24 h, and refuses the rest
#[test]
fn max_takes_seconds_minutes_and_hours_and_refuses_the_rest() {
  for (text, seconds) in [("90", 90), ("90s", 90), ("9m", 540), ("1h", 3600), ("1h30m", 5400), ("2m5s", 125), ("24h", 86_400)] {
    assert_eq!(parse_max(text), Ok(Duration::from_secs(seconds)), "{text}");
  }
  for text in ["", "0", "0s", "25h", "m", "9x", "5s2m", "1m1m", "9m30", "-1m", "1.5h"] {
    assert!(parse_max(text).is_err(), "{text}");
  }
  let Cli {
    command: Command::Wait { alias, run, max, report_fd },
  } = Cli::try_parse_from(["brd-host", "wait", "studio", "1-2", "--max", "5m"]).expect("a wait")
  else {
    panic!("not a wait");
  };
  assert_eq!(
    (alias.as_deref(), run.as_str(), max, report_fd),
    (Some("studio"), "1-2", Some(Duration::from_mins(5)), None)
  );
  Cli::try_parse_from(["brd-host", "wait", "studio", "1-2", "--max", "10x"]).expect_err("no duration");
}

/// The alias of `wait`, `follow`, `cancel`, `withdraw`, `fetch` and `forget` may go: one word is the run. `runs` takes
/// no alias, and `status` is `runs`
#[test]
fn a_run_names_its_host_without_an_alias_and_status_is_runs() {
  let parsed = |argv: &[&str]| Cli::try_parse_from(argv).map(|cli| cli.command);
  for command in ["wait", "follow", "cancel", "withdraw", "fetch", "forget"] {
    let (alias, run) = match parsed(&["brd-host", command, "1-2"]).unwrap_or_else(|error| panic!("{command}: {error}")) {
      Command::Wait { alias, run, .. }
      | Command::Follow { alias, run }
      | Command::Cancel { alias, run }
      | Command::Withdraw { alias, run, .. }
      | Command::Fetch { alias, run, .. }
      | Command::Forget { alias, run } => (alias, run),
      other => panic!("{command}: {other:?}"),
    };
    assert_eq!((alias, run.as_str()), (None, "1-2"), "{command}");
    assert!(parsed(&["brd-host", command]).is_err(), "{command} needs a run");
  }
  assert!(matches!(parsed(&["brd-host", "wait", "1-2", "--max", "4h"]), Ok(Command::Wait { alias: None, .. })));
  for argv in [&["brd-host", "runs"][..], &["brd-host", "status"]] {
    assert!(matches!(parsed(argv), Ok(Command::Runs { alias: None, json: false })), "{argv:?}");
  }
  assert!(matches!(
    parsed(&["brd-host", "status", "studio", "--json"]),
    Ok(Command::Runs { alias: Some(_), json: true })
  ));
}

/// `cancel-unfinished` says one line per run, the cancelled ones first, and one line when the checkout has no such run;
/// `--max` takes a duration as `wait --max` does
#[test]
fn cancel_unfinished_says_a_line_per_run_and_takes_a_max() {
  use host_client::unfinished::{CancelledRun, UncancelledRun};
  assert_eq!(unfinished_lines(&Unfinished::default()), ["no run of this checkout waits for its end here"]);
  let answer = Unfinished {
    unpinned: Vec::new(),
    cancelled: vec![CancelledRun {
      run: "1-1".to_owned(),
      host: "studio".to_owned(),
      answer: "the supervisor of the run 1-1 has the cancel request".to_owned(),
    }],
    not_cancelled: vec![UncancelledRun {
      run: "2-2".to_owned(),
      host: "laptop".to_owned(),
      code: Code::TimedOut,
      message: "laptop did not answer the cancel within 5.0s".to_owned(),
    }],
  };
  assert_eq!(
    unfinished_lines(&answer),
    [
      "cancelled the run 1-1 on studio: the supervisor of the run 1-1 has the cancel request",
      "cannot cancel the run 2-2 on laptop: timed_out: laptop did not answer the cancel within 5.0s",
    ]
  );
  let Cli {
    command: Command::CancelUnfinished { max, json },
  } = Cli::try_parse_from(["brd-host", "cancel-unfinished", "--json", "--max", "5s"]).expect("a command line")
  else {
    panic!("not a cancel-unfinished");
  };
  assert_eq!((max, json), (Some(Duration::from_secs(5)), true));
}

/// Without `--group` and `BRD_HOST_GROUP` the group of a run is the session that holds the lease of the checkout
/// (`host_client::session_group` of its holder, `lease_pool::lease::live_holder_of`), else none, the affinity of the
/// checkout; `--priority` names the priority of a run, of three levels, and `brd-host prioritize` takes a run and one
#[test]
fn a_run_takes_its_group_from_the_lease_and_names_its_priority() {
  let dir = tempfile::tempdir().unwrap();
  let quiet = |_: &str| {};
  assert_eq!(run_group(Some("typing"), dir.path(), &quiet).as_deref(), Some("typing"), "a named group wins");
  assert_eq!(run_group(None, dir.path(), &quiet), None, "no lease: the affinity of the checkout");
  assert_eq!(host_client::session_group(4242, 77), host_client::session_group(4242, 77), "one session, one group");
  assert!(host_client::session_group(4242, 77).starts_with("session-"));
  assert_ne!(host_client::session_group(4242, 77), host_client::session_group(4242, 78));

  match Cli::try_parse_from(["brd-host", "run", "studio", "--priority", "high", "--", "make"]).map(|cli| cli.command) {
    Ok(Command::Run(args)) => assert_eq!(args.priority, Some(PriorityArg::High)),
    other => panic!("{other:?}"),
  }
  assert!(
    Cli::try_parse_from(["brd-host", "run", "studio", "--priority", "urgent", "--", "make"]).is_err(),
    "three levels"
  );
  match Cli::try_parse_from(["brd-host", "prioritize", "studio", "1-2", "low"]).map(|cli| cli.command) {
    Ok(Command::Prioritize { alias, run, priority }) => assert_eq!((alias.as_str(), run.as_str(), priority), ("studio", "1-2", PriorityArg::Low)),
    other => panic!("{other:?}"),
  }
}

/// `brd-host hosts [--refresh] [--json]` parses flags and formats sets, cached/uncached hosts, profiles, and errors
#[test]
fn hosts_command_parses_flags_and_formats_report_and_hello_profile() {
  use host_client::config::{HostSet, SetMember};
  use host_client::hosts::{HostEntry, HostsReport};
  use host_client::report::{AgentHello, ClientHello, HelloReport};
  use host_link::profile::HostProfile;

  for (argv, expected) in [
    (&["brd-host", "hosts"][..], (false, false)),
    (&["brd-host", "list"][..], (false, false)),
    (&["brd-host", "hosts", "--refresh"][..], (true, false)),
    (&["brd-host", "hosts", "--json"][..], (false, true)),
    (&["brd-host", "hosts", "--refresh", "--json"][..], (true, true)),
  ] {
    match Cli::try_parse_from(argv).map(|cli| cli.command) {
      Ok(Command::Hosts { refresh, json }) => assert_eq!((refresh, json), expected, "{argv:?}"),
      other => panic!("{argv:?}: {other:?}"),
    }
  }

  let empty = HostsReport {
    schema: REPORT_SCHEMA,
    sets: Vec::new(),
    hosts: Vec::new(),
  };
  assert_eq!(hosts_cli::hosts_lines(&empty), ["no host: `brd-host setup <alias>` makes one ready"]);

  let report = HostsReport {
    schema: REPORT_SCHEMA,
    sets: vec![HostSet {
      name: "any".to_owned(),
      members: vec![
        SetMember {
          alias: "studio".to_owned(),
          idle_only: false,
        },
        SetMember {
          alias: "app30".to_owned(),
          idle_only: true,
        },
      ],
    }],
    hosts: vec![
      HostEntry {
        alias: "app30".to_owned(),
        hostname: "app30.example".to_owned(),
        repo: "~/projects/idea-1".to_owned(),
        via: Via::Ssh,
        os: None,
        arch: None,
        version: None,
        profile: None,
        refusal: Some(Refusal::new(Code::Unreachable, "no agent answers")),
      },
      HostEntry {
        alias: "studio".to_owned(),
        hostname: "studio.local".to_owned(),
        repo: "~/projects/idea-1".to_owned(),
        via: Via::Tcp,
        os: Some("macos".to_owned()),
        arch: Some("aarch64".to_owned()),
        version: Some("0.37.0".to_owned()),
        profile: Some(HostProfile {
          cores: Some(24),
          memory_mib: Some(196_608),
          summary: Some("Mac Studio".to_owned()),
          capabilities: vec!["macos".to_owned(), "xcode".to_owned()],
          notes: Some("line one\nline two".to_owned()),
        }),
        refusal: None,
      },
    ],
  };
  let text = hosts_cli::hosts_lines(&report).join("\n");
  assert!(text.contains("sets:\n  any: studio, app30 (only at once)"), "{text}");
  assert!(
    text.contains("  app30  (not yet probed — run `brd-host hosts --refresh`)  app30.example (via ssh)"),
    "{text}"
  );
  assert!(text.contains("    error: no agent answers"), "{text}");
  assert!(text.contains("  studio  macos/aarch64  24 cores, 192 GiB  studio.local"), "{text}");
  assert!(text.contains("    Mac Studio"), "{text}");
  assert!(text.contains("    capabilities: macos, xcode"), "{text}");
  assert!(text.contains("    notes:\n      line one\n      line two"), "{text}");

  let hello = HelloReport {
    schema: REPORT_SCHEMA,
    alias: "studio".to_owned(),
    address: "192.168.1.20:7742".to_owned(),
    agent: AgentHello {
      version: "0.37.0".to_owned(),
      build: Some("abcdef1234567890".to_owned()),
      schema: 1,
      os: "macos".to_owned(),
      arch: "aarch64".to_owned(),
      features: vec!["profile".to_owned()],
      profile: report.hosts[1].profile.clone(),
    },
    client: ClientHello {
      version: "0.37.0".to_owned(),
      build: Some("abcdef1234567890".to_owned()),
      schema: 1,
    },
    same_build: true,
  };
  let hello_out = hosts_cli::hello_text(&hello);
  assert!(hello_out.contains("hardware: 24 cores, 192 GiB"), "{hello_out}");
  assert!(hello_out.contains("capabilities: macos, xcode"), "{hello_out}");
}

#[test]
fn no_repo_and_cwd_flags_validate_combinations_and_hint_outside_git() {
  let check = |argv: &[&str]| {
    let Cli { command: Command::Run(args) } = Cli::try_parse_from(argv).expect("parsed") else {
      panic!("not run: {argv:?}");
    };
    args.check_flags()
  };

  check(&["brd-host", "run", "studio", "--no-repo", "--", "uname", "-a"]).unwrap();
  check(&["brd-host", "run", "studio", "--no-repo", "--cwd", "/tmp", "--", "pwd"]).unwrap();
  assert_eq!(check(&["brd-host", "run", "studio", "--cwd", "/tmp", "--", "pwd"]).unwrap_err().code, Code::Usage);
  for bad in [
    &["brd-host", "run", "studio", "--no-repo", "--head", "--", "true"][..],
    &["brd-host", "run", "studio", "--no-repo", "--apply", "--", "true"][..],
    &["brd-host", "run", "studio", "--no-repo", "--repo", "~/r", "--", "true"][..],
    &["brd-host", "run", "studio", "--no-repo", "--no-pin", "--", "true"][..],
    &["brd-host", "run", "studio", "--no-repo", "--expect-commit", "abc", "--", "true"][..],
  ] {
    assert_eq!(check(bad).unwrap_err().code, Code::Usage, "{bad:?}");
  }

  let outside = tempfile::tempdir().expect("tempdir");
  let refusal = checkout_root_for_run(outside.path(), "app30").unwrap_err();
  assert_eq!(refusal.code, Code::Usage);
  assert!(refusal.message.contains("pass --no-repo to run on app30 without a repository"), "{}", refusal.message);
}

#[test]
fn commit_flag_parses_disables_working_tree_and_refuses_incompatible_flags() {
  let parse = |argv: &[&str]| {
    let Cli { command: Command::Run(args) } = Cli::try_parse_from(argv).expect("parsed") else {
      panic!("not run: {argv:?}");
    };
    args
  };

  let ok = parse(&["brd-host", "run", "studio", "--commit", "abc123", "--", "make"]);
  assert_eq!(ok.commit.as_deref(), Some("abc123"));
  assert!(!run_options(&ok).working_tree);
  ok.check_flags().unwrap();

  for bad in [
    &["brd-host", "run", "studio", "--commit", "abc123", "--head", "--", "make"][..],
    &["brd-host", "run", "studio", "--commit", "abc123", "--apply", "--", "make"][..],
    &["brd-host", "run", "studio", "--commit", "abc123", "--no-repo", "--", "make"][..],
    &["brd-host", "run", "studio", "--commit", "abc123", "--expect-commit", "def456", "--", "make"][..],
    &["brd-host", "run", "studio", "--commit", "", "--", "make"][..],
  ] {
    let args = parse(bad);
    assert_eq!(args.check_flags().unwrap_err().code, Code::Usage, "{bad:?}");
  }
}

#[test]
fn run_id_flag_parses_validates_format_and_reports_usage_on_report_fd() {
  use std::os::fd::IntoRawFd as _;

  let parse = |argv: &[&str]| {
    let Cli { command: Command::Run(args) } = Cli::try_parse_from(argv).expect("parsed") else {
      panic!("not run: {argv:?}");
    };
    args
  };

  let ok = parse(&["brd-host", "run", "studio", "--run-id", "queue-item.42_a", "--", "make"]);
  assert_eq!(ok.run_id.as_deref(), Some("queue-item.42_a"));
  ok.check_flags().unwrap();

  let too_long = "a".repeat(129);
  for bad_id in ["", "-bad", ".bad", "a..b", "foo.lock", "a/b", too_long.as_str()] {
    let flag = format!("--run-id={bad_id}");
    let args = parse(&["brd-host", "run", "studio", &flag, "--", "make"]);
    assert_eq!(args.check_flags().unwrap_err().code, Code::Usage, "bad_id: {bad_id:?}");
  }

  // Invalid `--run-id` exits 2 and still writes RunReport JSON to `--report-fd`
  let dir = tempfile::tempdir().expect("tempdir");
  let report_path = dir.path().join("report.json");
  let fd = std::fs::File::create(&report_path).expect("create").into_raw_fd();
  let exit = run(["brd-host", "run", "studio", "--run-id", "bad..id", "--report-fd", &fd.to_string(), "--", "true"]);
  assert_eq!(exit, Exit::Usage.code());
  let report: RunReport = serde_json::from_str(&std::fs::read_to_string(&report_path).expect("read report")).expect("json");
  assert_eq!(report.schema, REPORT_SCHEMA);
  assert_eq!(report.exit, 2);
  assert_eq!(report.run, None);
  assert_eq!(report.refusal.as_ref().map(|r| r.code), Some(Code::Usage));
}

#[test]
fn wait_report_fd_parses_refuses_closed_fd_and_writes_report_on_refusal() {
  use std::os::fd::IntoRawFd as _;

  let Cli {
    command: Command::Wait { alias, run: id, max, report_fd },
  } = Cli::try_parse_from(["brd-host", "wait", "studio", "1-2", "--max", "5m", "--report-fd", "3"]).expect("wait with report-fd")
  else {
    panic!("not wait");
  };
  assert_eq!(
    (alias.as_deref(), id.as_str(), max, report_fd),
    (Some("studio"), "1-2", Some(Duration::from_mins(5)), Some(3))
  );

  // Closed or negative descriptor refuses with usage (exit 2)
  assert_eq!(run(["brd-host", "wait", "studio", "1-2", "--report-fd=-1"]), Exit::Usage.code());
  assert_eq!(run(["brd-host", "wait", "studio", "1-2", "--report-fd", "99"]), Exit::Usage.code());

  // Usage refusal after opening --report-fd writes one RunReport JSON line
  let dir = tempfile::tempdir().expect("tempdir");
  let report_path = dir.path().join("wait-report.json");
  let fd = std::fs::File::create(&report_path).expect("create").into_raw_fd();
  let exit = run(["brd-host", "wait", "studio", "bad..id", "--report-fd", &fd.to_string()]);
  assert_eq!(exit, Exit::Usage.code());
  let text = std::fs::read_to_string(&report_path).expect("read report");
  assert!(text.ends_with('\n'), "report must end with newline: {text:?}");
  let report: RunReport = serde_json::from_str(&text).expect("json");
  assert_eq!(report.schema, REPORT_SCHEMA);
  assert_eq!(report.alias, "studio");
  assert_eq!(report.run, None);
  assert_eq!(report.exit, 2);
  assert_eq!(report.command_exit, None);
  assert_eq!(report.refusal.as_ref().map(|r| r.code), Some(Code::Usage));
}
