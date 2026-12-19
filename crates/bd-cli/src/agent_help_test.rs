use crate::Cli;
use crate::agent_help::{AGENT_HELP, PUSH_HELP, READ_ONLY, UPDATE_HELP, WORKTREES_HELP, skill_text};
use crate::fixture_test::writable_state;
use crate::fixture_test::{git, repo_with_commits, run_in, write};
use bd_rewrite::review_plan_command::ReviewPlanOutput;
use clap::CommandFactory;
use domain_types::error::ErrorCode;
use git_ops::lease_slot::object_cache_dir;
use std::collections::{BTreeMap, BTreeSet};
use test_utils::history::HistoryCommit;

/// Options `brd help agent` leaves to `--help` (paging, tuning, rare variants), as `<command> --<option>`, or
/// `--<option>` for a global one; `--verbose` is named by its short form `-v`
const NOT_IN_AGENT_HELP: &[&str] = &[
  "--verbose",
  "commits --branch",
  "commits --depth",
  "commits --files",
  "commits --include-generated",
  "describe --body-file",
  "describe --clear",
  "group --map",
  "install --uninstall",
  "push --remote",
  "schema --all",
  "status --branch",
  "status --include-generated",
  "status --limit",
  "status --offset",
  "status --unassigned",
  "suggest --max-commits",
  "suggest --rewrite-issues",
];

/// Commands that the help names "with the same options" as another one
const SAME_OPTIONS_AS: &[(&str, &str)] = &[
  ("rename", "group"),
  ("restack", "group"),
  ("unstack", "group"),
  ("take-out", "group"),
  ("stack-together", "group"),
];

/// The long options of the commands: the global ones, and per subcommand its own, a nested one as `lease get`; without
/// `--help`, `--version`, hidden options and hidden commands (`brd mcp`, the process of an IDE, no agent's)
fn options_of_commands() -> (BTreeSet<String>, BTreeMap<String, BTreeSet<String>>) {
  let mut command = Cli::command();
  command.build();
  let longs = |command: &clap::Command, global: bool| -> BTreeSet<String> {
    command
      .get_arguments()
      .filter(|argument| !argument.is_hide_set() && argument.is_global_set() == global && !matches!(argument.get_id().as_str(), "help" | "version"))
      .filter_map(|argument| argument.get_long().map(str::to_string))
      .collect()
  };
  let global = longs(&command, true);
  let mut commands = BTreeMap::new();
  for subcommand in command.get_subcommands().filter(|subcommand| !subcommand.is_hide_set()) {
    commands.insert(subcommand.get_name().to_string(), &longs(subcommand, false) - &global);
    for nested in subcommand.get_subcommands().filter(|nested| nested.get_name() != "help") {
      commands.insert(format!("{} {}", subcommand.get_name(), nested.get_name()), &longs(nested, false) - &global);
    }
  }
  (global, commands)
}

/// The commands the help names (`` `brd <command> ``, `` `brd lease get ``, after -C <dir> too), and each `--option` with
/// the command named last before it, `start` before the first (the command whose `--help` the text is); `--help`
/// itself is no option of a command
fn named_in<'a>(text: &'a str, start: Option<&'a str>, commands_of: &BTreeMap<String, BTreeSet<String>>) -> (BTreeSet<&'a str>, Vec<(Option<&'a str>, &'a str)>) {
  let word = |rest: &str| -> usize { rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(rest.len()) };
  let mut command = start;
  let mut commands = BTreeSet::new();
  let mut named = Vec::new();
  let mut index = 0;
  while index < text.len() {
    let rest = &text[index..];
    if let Some(after) = rest.strip_prefix("`brd ")
      && after.starts_with(|c: char| c.is_ascii_lowercase())
    {
      let first = word(after);
      // a nested command: its name and the word after it
      let nested = after[first..].strip_prefix(' ').map(|next| first + 1 + word(next));
      command = Some(match nested {
        Some(end) if commands_of.contains_key(&after[..end]) => &after[..end],
        _ => &after[..first],
      });
      // a nested command names its parent too
      commands.insert(&after[..first]);
      commands.extend(command);
      index += 5;
    } else if let Some(after) = rest.strip_prefix("--")
      && after.starts_with(|c: char| c.is_ascii_lowercase())
    {
      let option = &after[..word(after)];
      if option != "help" {
        named.push((command, option));
      }
      index += 2;
    } else {
      index += rest.chars().next().map_or(1, char::len_utf8);
    }
  }
  (commands, named)
}

#[test]
fn agent_help_names_every_command_and_option_that_exists() {
  let (global, commands) = options_of_commands();
  // `brd help update` holds the options of the session, `brd help worktrees` the work beside other sessions, the
  // `--help` of a command its outputs and refusals; together the texts name everything
  let command_helps = command_helps();
  let texts = [(None, AGENT_HELP), (None, UPDATE_HELP), (None, WORKTREES_HELP)]
    .into_iter()
    .chain(command_helps.iter().map(|(name, text)| (Some(name.as_str()), text.as_str())));
  let (mut named_commands, mut named) = (BTreeSet::new(), Vec::new());
  for (start, text) in texts {
    let (commands_of_text, named_of_text) = named_in(text, start, &commands);
    named_commands.extend(commands_of_text);
    named.extend(named_of_text);
  }
  let is_named = |command: Option<&str>, option: &str| named.iter().any(|&(c, o)| o == option && (command.is_none() || c == command));

  let mut missing = Vec::new();
  for option in &global {
    if !is_named(None, option) && !NOT_IN_AGENT_HELP.contains(&format!("--{option}").as_str()) {
      missing.push(format!("--{option}"));
    }
  }
  for (command, options) in &commands {
    if !named_commands.contains(command.as_str()) {
      missing.push(format!("brd {command}"));
    }
    let named_as = SAME_OPTIONS_AS.iter().find(|(same, _)| same == command).map_or(command.as_str(), |(_, other)| other);
    for option in options {
      if !is_named(Some(named_as), option) && !NOT_IN_AGENT_HELP.contains(&format!("{named_as} --{option}").as_str()) {
        missing.push(format!("{command} --{option}"));
      }
    }
  }
  assert!(
    missing.is_empty(),
    "neither in `brd help agent`, `brd help update`, `brd help worktrees`, the `--help` of a command nor in NOT_IN_AGENT_HELP: {missing:?}"
  );

  // every command and option the help names exists, an option for the command it follows
  let stale: Vec<String> = named
    .iter()
    .filter(|(command, option)| !global.contains(*option) && command.is_none_or(|command| !commands.get(command).is_some_and(|options| options.contains(*option))))
    .map(|(command, option)| format!("{} --{option}", command.unwrap_or("brd")))
    .chain(
      named_commands
        .iter()
        .filter(|command| !commands.contains_key(**command))
        .map(|command| format!("brd {command}")),
    )
    .collect();
  assert!(
    stale.is_empty(),
    "`brd help agent`, `brd help update`, `brd help worktrees` or the `--help` of a command names what doesn't exist: {stale:?}"
  );

  let wrong: Vec<&&str> = NOT_IN_AGENT_HELP
    .iter()
    .filter(|entry| {
      if let Some((command, option)) = entry.split_once(" --") {
        !commands.get(command).is_some_and(|options| options.contains(option)) || is_named(Some(command), option)
      } else {
        let option = entry.trim_start_matches("--");
        !global.contains(option) || is_named(None, option)
      }
    })
    .collect();
  assert!(wrong.is_empty(), "NOT_IN_AGENT_HELP lists options that are named or don't exist: {wrong:?}");
}

/// The text after the options of each subcommand's `--help` (`after_long_help`): its outputs and refusals
fn command_helps() -> Vec<(String, String)> {
  let mut command = Cli::command();
  command.build();
  command
    .get_subcommands()
    .filter_map(|subcommand| subcommand.get_after_long_help().map(|text| (subcommand.get_name().to_string(), text.to_string())))
    .collect()
}

/// Where an agent reads what a code asks of it: `help <topic>` or the `--help` of a command. Exhaustive, so that a new
/// code is placed when it is added; `&[]` for a code whose message says it all (an invalid argument, a missing repository)
const fn documented_in(code: ErrorCode) -> &'static [&'static str] {
  match code {
    ErrorCode::InvalidArguments
    | ErrorCode::PickConflict
    | ErrorCode::NotARepository
    | ErrorCode::NoBranchPrefix
    | ErrorCode::UnknownBranch
    | ErrorCode::NoBaseline
    | ErrorCode::NotAheadOfBaseline
    | ErrorCode::ParkedMoved
    | ErrorCode::NeedsMoved
    | ErrorCode::PrefixChanged
    | ErrorCode::NotParked
    | ErrorCode::DetachedHead
    | ErrorCode::ManagedBranch
    | ErrorCode::NoSession
    | ErrorCode::NoRemote
    | ErrorCode::InstallRefused
    | ErrorCode::NotPatronus
    | ErrorCode::PatronusRefused
    | ErrorCode::NoLease
    | ErrorCode::LeaseMismatch
    | ErrorCode::NotASlot
    | ErrorCode::SlotInPool
    | ErrorCode::BranchExists
    | ErrorCode::GitNotFound
    | ErrorCode::NoIdentity
    | ErrorCode::SigningFailed
    | ErrorCode::GitError
    | ErrorCode::NetworkError
    | ErrorCode::PatronusError
    | ErrorCode::Internal
    // an action of Settings → Tools in the app, no command of brd
    | ErrorCode::CliToolBusy
    // an intent of a window of the app whose session knew no lease of its slot; brd reads the lease as it starts
    | ErrorCode::LeaseReadAgain
    | ErrorCode::Canceled => &[],
    ErrorCode::InvalidPlan => &["reword"],
    ErrorCode::StackConflict
    | ErrorCode::StackNotBuilt
    | ErrorCode::TargetConflict
    | ErrorCode::PushDismissesApprovals
    | ErrorCode::PullRequestOtherBase
    | ErrorCode::ReviewUnknown
    | ErrorCode::NotLoggedIn
    | ErrorCode::ApprovalsRequired
    | ErrorCode::PullRequestOpen
    | ErrorCode::ShowNeedsPatronus
    | ErrorCode::ShowLandsStack => &["safe-push"],
    ErrorCode::ApprovalsMissing | ErrorCode::RulesUnknown => &["help agent", "safe-push"],
    ErrorCode::LostBinding => &["help agent", "safe-push", "help update"],
    ErrorCode::NoWriteAccess
    | ErrorCode::BaselineRequiresPullRequest
    | ErrorCode::BaselineRefused
    | ErrorCode::BaselineMoved
    | ErrorCode::ChecksNotPassed
    | ErrorCode::LandingRouteUnsupported
    | ErrorCode::NotMergeable
    | ErrorCode::MergeBlocked => &["land"],
    ErrorCode::HunkConflict | ErrorCode::BlockNotFound => &["move-hunk"],
    ErrorCode::HeadMoved => &["help agent", "group"],
    ErrorCode::GroupsMoved | ErrorCode::StacksMoved => &["group"],
    ErrorCode::Locked
    | ErrorCode::Busy
    | ErrorCode::PlanChanged
    | ErrorCode::BranchNotBuilt
    | ErrorCode::BranchCheckedOut
    | ErrorCode::NothingToReapply
    | ErrorCode::ReapplyConflict
    | ErrorCode::Unapplied
    | ErrorCode::UnrelatedHistory
    | ErrorCode::UndoStale => &["help agent"],
    ErrorCode::Parked | ErrorCode::LeaseRejected | ErrorCode::PushTooLarge => &["help agent", "push"],
    ErrorCode::PushRefused | ErrorCode::Landed => &["push", "safe-push"],
    ErrorCode::RobotRunning => &["help agent", "push", "safe-push"],
    ErrorCode::DanglingReference | ErrorCode::MissingDeclaration => &["help agent", "check", "safe-push"],
    ErrorCode::GeneratedMergedByWords => &["help agent", "push", "safe-push", "land"],
    ErrorCode::SquashConflict | ErrorCode::SquashEmpty => &["squash", "fold"],
    ErrorCode::DropConflict => &["help agent", "drop"],
    ErrorCode::DropInHome => &["drop", "help worktrees"],
    ErrorCode::UncommittedOverlap => &["help agent", "help update", "help worktrees"],
    ErrorCode::NothingToPick => &["pick"],
    ErrorCode::MessageFormat | ErrorCode::BaselineParent => &["pick", "help worktrees"],
    ErrorCode::OperationInProgress
    | ErrorCode::RangeUnknown
    | ErrorCode::SourceOnNewerBaseline
    | ErrorCode::HomeBranchSwitched
    | ErrorCode::NoHomeBranch
    | ErrorCode::UncheckedTree
    | ErrorCode::LeaseFollowsHome
    | ErrorCode::ResolveInProgress
    | ErrorCode::SlotBusy
    | ErrorCode::HostSlot
    | ErrorCode::UnlandedCommits
    | ErrorCode::DirtyWorktree
    | ErrorCode::OtherVolume
    | ErrorCode::LowDiskSpace
    | ErrorCode::LeaseReclaimed => &["help worktrees"],
    ErrorCode::RoundMoved
    | ErrorCode::SessionStale
    | ErrorCode::UnsupportedConflict
    | ErrorCode::UnresolvedMarkers
    | ErrorCode::ResolutionOutsideConflict
    | ErrorCode::MissingResolution
    | ErrorCode::EmptyResolution
    | ErrorCode::NotLandedRound
    | ErrorCode::LandedDiffers
    | ErrorCode::LandedNotEmpty
    | ErrorCode::FinishPending => &["help update"],
    ErrorCode::NoPullRequest | ErrorCode::NoReviewer | ErrorCode::NeedsPush | ErrorCode::ReviewRefused => &["request-review"],
    ErrorCode::ReviewNotApproved => &["close-review"],
    ErrorCode::NoShownReview => &["close-review", "request-review"],
    ErrorCode::UnlandedNeed => &["need"],
    ErrorCode::UnknownAgent | ErrorCode::AgentExists | ErrorCode::HostRunsHeld | ErrorCode::NewerState => &["agents"],
  }
}

/// Every refusal an agent must act on is named where `documented_in` says: in the core, a topic or the `--help` of its
/// command, which the error points the agent to
#[test]
fn every_refusal_is_in_the_help_of_its_command() {
  let command_helps: BTreeMap<String, String> = command_helps().into_iter().collect();
  let codes = schemars::schema_for!(ErrorCode).to_value();
  let codes: Vec<&str> = codes["oneOf"]
    .as_array()
    .map(|variants| variants.iter().filter_map(|variant| variant["const"].as_str()).collect())
    .or_else(|| codes["enum"].as_array().map(|variants| variants.iter().filter_map(serde_json::Value::as_str).collect()))
    .unwrap();
  assert!(codes.len() > 50, "{codes:?}");
  let mut missing = Vec::new();
  for name in codes {
    let code: ErrorCode = serde_json::from_value(serde_json::Value::from(name)).unwrap();
    for place in documented_in(code) {
      let text = match *place {
        "help agent" => AGENT_HELP,
        "help update" => UPDATE_HELP,
        "help worktrees" => WORKTREES_HELP,
        command => command_helps.get(command).unwrap_or_else(|| panic!("`brd {command} --help` has no outputs and refusals")),
      };
      if !text.contains(&format!("`{name}`")) {
        missing.push(format!("{name} in {place}"));
      }
    }
  }
  assert!(missing.is_empty(), "refusals that their help doesn't name: {missing:?}");
}

/// `brd help <topic>` prints its text; an unknown topic names every topic
#[test]
fn every_help_topic_prints_its_text() {
  let directory = tempfile::tempdir().unwrap();
  let environment = crate::fixture_test::environment(directory.path());
  for (topic, text) in [("agent", AGENT_HELP), ("update", UPDATE_HELP), ("worktrees", WORKTREES_HELP)] {
    let mut out = Vec::new();
    assert_eq!(crate::run_with(["help", topic].map(std::ffi::OsString::from), &environment, &mut out), 0, "{topic}");
    assert_eq!(String::from_utf8(out).unwrap(), text, "{topic}");
  }
  // a command: its `--help`, the outputs and refusals after the options
  let mut out = Vec::new();
  assert_eq!(crate::run_with(["help", "push"].map(std::ffi::OsString::from), &environment, &mut out), 0);
  let push_help = String::from_utf8(out).unwrap();
  assert!(push_help.contains("Usage: brd push") && push_help.contains("`push_too_large`"), "{push_help}");
  let (exit_code, output) = crate::fixture_test::run_json(&environment, &["help", "lanes"]);
  assert_eq!(exit_code, 2, "{output}");
  assert!(output["error"]["message"].as_str().unwrap().contains("`brd help worktrees`"), "{output}");
}

/// `brd help worktrees` puts the prefix at commit time first, lands commits only with `brd pick`, and checks by content
#[test]
fn the_worktrees_help_writes_the_prefix_first_and_checks_by_content() {
  let prefix = WORKTREES_HELP.find("write the prefix\n   when you commit, never later").unwrap();
  let pick = WORKTREES_HELP.find("`brd pick --from <your worktree> --follow`").unwrap();
  assert!(prefix < pick, "{WORKTREES_HELP}");
  for needed in [
    "never with `git cherry-pick`",
    "--dry-run",
    "Never compare by date",
    "branch-deck: pick",
    "`brd workspace` says `lease.on`",
  ] {
    assert!(WORKTREES_HELP.contains(needed), "{needed}");
  }
}

#[test_log::test]
fn read_only_commands_write_no_ref_config_index_or_working_tree() {
  assert!(AGENT_HELP.contains(READ_ONLY));
  assert!(Cli::command().render_long_help().to_string().contains(READ_ONLY));

  let (repo, [first, change]) = repo_with_commits(
    &[("README.md", "readme\n")],
    &[
      HistoryCommit::new("(a) Add shared", &[("shared.txt", "one\n")]).at(1_700_000_100),
      HistoryCommit::new("ABC-1 Change shared", &[("shared.txt", "two\n"), ("other.txt", "other\n")]).at(1_700_000_200),
    ],
  );
  // staged and untracked work, which must stay as it is
  write(&repo, "staged.txt", "staged\n");
  git(&repo, &["add", "staged.txt"]);
  write(&repo, "untracked.txt", "untracked\n");
  let plan = tempfile::NamedTempFile::new().unwrap();
  std::fs::write(plan.path(), serde_json::json!({ "branches": { "b": [change] } }).to_string()).unwrap();
  // a pool directory for the notes of a holder (`brd notes`), which write only there
  let pool_dir = tempfile::tempdir().unwrap();
  repo.set_config("branchdeck.leasePool", pool_dir.path().to_str().unwrap()).unwrap();
  let exclude = repo.path().join(".git/info/exclude");
  let exclude_before = std::fs::read_to_string(&exclude).ok();

  let before = writable_state(&repo);
  let cache = object_cache_dir(&repo.path().join(".git"));
  let commands = [
    &["status"][..],
    &["status", "--stats"],
    &["status", "--brief"],
    &["commits", "--files", "--patch"],
    &["commits", "--brief"],
    &["suggest"],
    &["suggest", "--fresh"],
    &["check", "--plan", plan.path().to_str().unwrap()],
    &["check", "--build", "echo built > built.txt"],
    &["schema"],
    &["schema", "status"],
    &["version"],
    &["update", "--dry-run"],
    &["update", "--status"],
    &["pick", &first, "--dry-run"],
    &["group", "--dry-run", "--plan", plan.path().to_str().unwrap()],
    &["rename", "a", "renamed", "--dry-run"],
    &["describe", "a"],
    &["fold", "--dry-run"],
    &["fixup", &change, "--dry-run"],
    &["drop", &change, "--dry-run"],
    &["move-hunk", &change, &first, "shared.txt", "--dry-run"],
    &["reword", &change, "--subject", "ABC-1 Change the shared file", "--dry-run"],
    &["lease", "status"],
    &["series", "list"],
    &["workspace"],
    &["notes", "--holder", "probe"],
  ];
  // with --no-cache first: no cache appears either
  for no_cache in [true, false] {
    for args in commands {
      let args: Vec<&str> = no_cache.then_some("--no-cache").into_iter().chain(args.iter().copied()).collect();
      let (_, output) = run_in(&repo, &args);
      assert_eq!(output.get("error"), None, "{args:?}: {output}");
      assert_eq!(writable_state(&repo), before, "{args:?}");
      assert!(!(no_cache && cache.exists()), "{args:?} --no-cache wrote the object cache");
    }
  }
  assert!(cache.exists(), "without --no-cache the cache is used");
  assert_eq!(std::fs::read_to_string(&exclude).ok(), exclude_before, "the notes of a holder add nothing to info/exclude");
  assert!(pool_dir.path().join("notes/holder-probe").is_dir(), "the notes are in the pool directory");
}

/// The command of `allowed-tools` is a YAML string, also when its shell quoting holds ` #`, a quote or a backslash
#[test]
fn the_skill_allows_every_brd_command_as_named() {
  assert!(skill_text("brd").contains("\nallowed-tools: \"Bash(brd:*)\"\n---\n"));
  assert!(skill_text("'/Apps/Branch #Deck.app/brd' cli").contains("\nallowed-tools: \"Bash('/Apps/Branch #Deck.app/brd' cli:*)\"\n"));
  assert!(skill_text(r#"& 'C:\Apps\a\"b\brd.exe'"#).contains(r#"allowed-tools: "Bash(& 'C:\\Apps\\a\\\"b\\brd.exe':*)""#));
  for command in ["brd", "'/Apps/Branch #Deck.app/brd' cli", r#"& 'C:\Apps\a\"b\brd.exe'"#] {
    assert_eq!(frontmatter(&skill_text(command))["allowed-tools"], format!("Bash({command}:*)"), "{command}");
  }
}

/// The frontmatter of a skill as a harness that parses it as YAML reads it, every value a string; text that is no
/// YAML, such as a plain scalar with `: `, fails here
fn frontmatter(skill: &str) -> BTreeMap<String, String> {
  let block = skill
    .strip_prefix("---\n")
    .and_then(|rest| rest.split_once("\n---\n"))
    .map(|(block, _)| block)
    .expect("a frontmatter");
  serde_saphyr::from_str(block).unwrap_or_else(|error| panic!("the frontmatter is no YAML: {error}\n{block}"))
}

/// The frontmatter is YAML that a strict parser reads (#287): the name, the description and the allowed tools as
/// strings. The description says when to load the skill, first of all before the first edit, within the 1024
/// characters of the Agent Skills format, where an agent truncates or refuses a longer one
#[test]
fn the_skill_frontmatter_is_yaml_and_its_description_starts_with_the_first_edit_and_fits_the_limit() {
  let fields = frontmatter(&skill_text("brd"));
  assert_eq!(fields.keys().map(String::as_str).collect::<Vec<_>>(), ["allowed-tools", "description", "name"]);
  assert_eq!(fields["name"], "branch-deck");
  let description = &fields["description"];
  assert!(
    description.starts_with("Use before the first edit or commit in a Git repository: `brd workspace`"),
    "{description}"
  );
  assert!(description.chars().count() <= 1024, "{} characters", description.chars().count());
}

/// A repository needs no instructions of its own for the isolation: the skill says that a lease is the only worktree
/// of the agent's own, also when brd fails, how a sandbox writes the lease, how Claude Code enters it, and how an agent
/// works there when its shell does not keep the current directory. The rule of the lease is the same for every agent:
/// it names none, and a note per agent follows it
#[test]
fn the_skill_keeps_the_agent_to_its_lease_also_when_brd_fails_and_in_a_sandbox() {
  let skill = skill_text("brd");
  assert!(skill.contains("never `git worktree add` or a clone for it on your own initiative, also not\n  when a brd command fails"));
  assert!(skill.contains("ask for write\n  access to exactly `path` (`request_permissions`), never the pool or full access. Refused, return the untouched lease."));
  // `EnterWorktree` asks on every lease, since the pool is outside `.claude/worktrees/`; a `cd` into a working
  // directory asks nothing, so it comes first
  let cd = skill.find("- In Claude Code, `cd` into `path` once").unwrap();
  let enter = skill.find("`EnterWorktree` with that `path` moves the session there").unwrap();
  assert!(cd < enter, "{skill}");
  assert!(skill.contains("`permissions.additionalDirectories`"), "{skill}");
  assert!(
    skill.contains("- When the shell does not keep the current directory (Junie, for example), give each file tool an absolute path in\n  `path`, and start each shell command with `cd <path> && `."),
    "{skill}"
  );

  let rule_start = skill.find("- `lease.on`: work in a worktree of your own.").unwrap();
  let rule_end = rule_start + 2 + skill[rule_start + 2..].find("\n- ").unwrap();
  let rule = &skill[rule_start..rule_end];
  assert!(rule.contains("`brd -C <path> lease pick`"), "{rule}");
  // the follow without landing, in place of a `git rebase` in the lease
  assert!(
    rule.contains("To bring unlanded commits onto the tip\n  without landing them: `brd -C <path> lease follow`"),
    "{rule}"
  );
  // a long session runs `brd workspace` in its lease again, so it learns that its builds use an old build config
  assert!(
    rule.contains(
      "In your lease, run `brd workspace` again when the session resumes and before a full build or test run. When its\n  `home.build_config_changed` names files, your builds use an old build config: run `brd -C <path> lease pick` before\n  the build, once your commits pass their tests, or at once when nothing is unlanded. A pick that lands nothing needs\n  no green check."
    ),
    "{rule}"
  );
  for agent_word in ["Claude", "Codex", "Junie", "EnterWorktree", "request_permissions"] {
    assert!(!rule.contains(agent_word), "the rule of the lease names `{agent_word}`: {rule}");
  }
  assert!(rule_end < cd, "{skill}");
}

/// `branchdeck.agentPullRequest` decides whether the landing of a commit includes its pull request: the skill runs the
/// push of `next` and its `gh pr create` without asking only with `pull_request.on`, and keeps what lands into master
/// waiting for the user either way; off with a reason (the Push route) it pushes nothing. A pushed branch takes a fixup that only the user folds, and a lease never a stash:
/// rules a repository would otherwise repeat in its own agent instructions
#[test]
fn the_skill_opens_the_pull_request_only_where_the_rule_says_and_keeps_pushed_history() {
  let skill = skill_text("brd");
  let rule_start = skill.find("- `pull_request.on`: the landing of a commit includes its pull request.").unwrap();
  let rule_end = rule_start + 2 + skill[rule_start + 2..].find("\n- ").unwrap();
  let rule = &skill[rule_start..rule_end];
  for words in [
    "the push of `next`",
    "`gh pr create`",
    "without asking",
    "off, ask the user first",
    "off with a `reason` (the route into master is Push), never push the branch or open a pull\n  request",
    "A Safe Push, `brd land`",
    "--force",
    "parked",
  ] {
    assert!(rule.contains(words), "the rule lacks `{words}`: {rule}");
  }
  assert!(skill.contains("`branchdeck.agentPullRequest`): never change them."), "{skill}");
  assert!(
    skill.contains("before the user approved them, except the push and the pull request of\n  `pull_request.on`"),
    "{skill}"
  );
  assert!(
    skill.contains("A change to a pushed branch (an open pull request) is a `(branch) fixup! <subject>` commit,\n  folded only when the user asks"),
    "{skill}"
  );
  assert!(skill.contains("Never `git stash` in a lease"), "{skill}");
  assert!(
    AGENT_HELP.contains("`pull_request.on`\n  approves the push and the `gh pr create` of your branch after its pick."),
    "{AGENT_HELP}"
  );
  assert!(WORKTREES_HELP.contains("folded only when the user asks"), "{WORKTREES_HELP}");
  assert!(
    WORKTREES_HELP.contains("off with a `reason` (the Push route), the pick is the landing: no push, no pull request."),
    "{WORKTREES_HELP}"
  );
}

#[test]
fn the_skill_keeps_the_agents_plan_in_the_shared_checkout() {
  let skill = skill_text("brd");
  assert!(skill.contains(
    "The plan your harness keeps in the shared checkout, ignored by git, is not\n  `local_changes`: update it there at its path, never copy it into the lease or commit it."
  ));
  assert!(skill.contains("Its plan is `.junie/plans/<name>.md` of the shared\n  checkout: update its statuses there, by that absolute path, not in `path`."));
}

/// The skill says where the notes of a session go: `brd notes`, in a lease its notes, without one those of a holder its
/// lanes share; never a directory of notes in the shared checkout nor /tmp, which no rule of the plan above allows
#[test]
fn the_skill_says_where_the_notes_of_a_session_go() {
  let skill = skill_text("brd");
  assert!(
    skill.contains(
      "- Notes, logs, patches and briefs go into the `path` of `brd notes` (in a lease that is `notes.local`, which outlives\n  the return); without a lease `brd notes --holder <your name>` (lowercase, the name of your gets), which your lanes\n  may write into too. Never a directory of notes in the shared checkout, never /tmp."
    ),
    "{skill}"
  );
  assert!(!skill.contains("(a plan,\n  notes)"), "{skill}");
}

/// Below the commit subject and its settings the skill says how to write the body a review reads
/// (docs/guide/commit-bodies.md), in six lines: why, the form of the repository first, code names in backticks that
/// `brd review-plan` resolves, `Look closely:`; with no form of the repository the lead, a paragraph per decision, the
/// labels of the verification and the trailers last
#[test]
fn the_skill_says_how_to_write_the_commit_body_a_review_reads_under_the_subject() {
  let skill = skill_text("brd");
  let subject = skill.find("- `subject_branch.on`: start each commit subject with `(branch) `").unwrap();
  let start = skill.find("- The diff shows what changed; the body says why.").unwrap();
  let end = start + 2 + skill[start + 2..].find("\n- ").unwrap();
  let body = &skill[start..=end];
  assert!(subject < start, "{skill}");
  assert_eq!(body.lines().count(), 6, "{body}");
  for words in [
    "The body has the form of the repository too: its agent\n  instructions, else its `git log`.",
    "Code names in backticks as the code spells them (`Owner.member`, a path) link to\n  the diffs",
    "`brd review-plan` lists those that resolve nothing (`target: null`)",
    "`Look closely:` where the\n  reviewer must decide",
    "With no form of the repository: a lead of 1–3 sentences with the new state and its cause",
    "paragraph per decision (what you chose, what not, why)",
    "`Tests:`, `Evidence:`, `Left out:` each right before\n  its list",
    "the trailers last",
  ] {
    assert!(body.contains(words), "{words}: {body}");
  }
  let repository_form = body.find("the form of the repository too").unwrap();
  let labels = body.find("`Tests:`").unwrap();
  assert!(repository_form < labels, "{body}");
}

/// A pick lands on the local branch only; `brd land --dry-run` names the route of the repository, and a Safe Push is
/// only its `patronus` route, so an agent off Patronus takes the push or the pull request instead of retrying
/// `not_patronus`
#[test]
fn the_skill_lands_by_the_route_of_the_repository_and_a_pick_is_local() {
  let skill = skill_text("brd");
  let local = skill.find("- `brd lease pick` and `brd pick` land on the local branch only").unwrap();
  let safe_push = skill.find("- A Safe Push only on the `patronus` route").unwrap();
  let push_route = skill.find("- `brd land` of a repository that lands by a push (`route: push`)").unwrap();
  assert!(local < safe_push && safe_push < push_route, "{skill}");
  for words in [
    "nothing reaches the remote and no CI runs until the\n  route of the repository lands it",
    "`brd land <branch> --dry-run` names that route (`route`: `patronus`, `push` or\n  `pull-request`)",
    "off Patronus it is `not_patronus`, never retried",
    "a Patronus Safe Push on Space or its GitHub mirror, else a push or a pull request",
  ] {
    assert!(skill.contains(words), "{words}: {skill}");
  }
}

/// The skill says that stdout holds only the JSON and stderr the progress, so an agent parses stdout alone: a pipe of
/// `2>&1` into a parser reads the steps of a get as JSON and fails
#[test]
fn the_skill_says_to_parse_stdout_alone() {
  let skill = skill_text("brd");
  for words in [
    "Every command prints one JSON object on stdout, with the `operation_id` of its run; its progress and logs go to\n  stderr.",
    "Parse stdout alone, never `2>&1` into a parser.",
  ] {
    assert!(skill.contains(words), "{words}: {skill}");
  }
}

/// The repository form of a subject follows the `(branch) ` prefix, also with the rule off, from the agent instructions
/// of the repository or its `git log`; the push drops the prefix, and a pick refuses what `[commit] check` rejects. A new
/// branch is `(name)`, never a stack on the baseline. `brd help worktrees` says the same for `(branch)`, `(parent/leaf)`
/// and `(leaf)`
#[test]
fn the_skill_says_that_the_repository_form_of_a_subject_follows_the_prefix() {
  let skill = skill_text("brd");
  let start = skill.find("- `subject_branch.on`: start each commit subject with `(branch) `").unwrap();
  let end = start + 2 + skill[start + 2..].find("\n- ").unwrap();
  let rule = &skill[start..=end];
  for words in [
    "a new branch is `(name)`; `(parent/leaf)` only on top of\n  an existing virtual branch, never the baseline (`baseline_parent`).",
    "Then, also off (no prefix), write the subject as\n  the repository does: its agent instructions, else its `git log`.",
    "The push drops the prefix; a pick refuses a message\n  that `[commit] check` rejects (`message_format`).",
  ] {
    assert!(rule.contains(words), "{words}: {rule}");
  }
  assert!(!skill.contains("a new stack is"), "{rule}");
  assert!(WORKTREES_HELP.contains("A subject is `(branch) ` and then the subject form of the repository (its agent\n   instructions, else its `git log`)"));
  assert!(WORKTREES_HELP.contains("A new branch is `(name) `; `(parent/leaf) ` only stacks it on an existing virtual\n   branch, never on the baseline"));
  assert!(WORKTREES_HELP.contains("once\n   the stack parents know the leaf, `(leaf) ` and then that form is enough"));
}

/// The names of a JSON schema: every property, and every value of an enum (`const` of a `oneOf`, `enum`)
fn names_of_schema(value: &serde_json::Value, names: &mut BTreeSet<String>) {
  match value {
    serde_json::Value::Object(object) => {
      for (key, child) in object {
        match (key.as_str(), child) {
          ("properties", serde_json::Value::Object(properties)) => names.extend(properties.keys().cloned()),
          ("const", serde_json::Value::String(name)) => {
            names.insert(name.clone());
          }
          ("enum", serde_json::Value::Array(values)) => names.extend(values.iter().filter_map(serde_json::Value::as_str).map(str::to_string)),
          _ => {}
        }
        names_of_schema(child, names);
      }
    }
    serde_json::Value::Array(values) => {
      for child in values {
        names_of_schema(child, names);
      }
    }
    _ => {}
  }
}

/// The values of the enum `name` of the schema of `brd review-plan`, as the output spells them
fn review_plan_values(schema: &serde_json::Value, name: &str) -> Vec<String> {
  let definition = &schema["$defs"][name];
  let values: Vec<String> = definition["oneOf"]
    .as_array()
    .map(|variants| variants.iter().filter_map(|variant| variant["const"].as_str()).map(str::to_string).collect())
    .or_else(|| {
      definition["enum"]
        .as_array()
        .map(|values| values.iter().filter_map(serde_json::Value::as_str).map(str::to_string).collect())
    })
    .unwrap_or_default();
  assert!(!values.is_empty(), "no enum `{name}` in the schema of `brd review-plan`");
  values
}

/// An agent asked to review a commit, a branch or a range starts from `brd review-plan`: its `reading` says what is left
/// to read, then its `units` in their order, the `mechanical` ones passed, a move read where it stands now (the reorder
/// inside a file `moved` told apart from a move between files), no removal skipped (a removal whose `moved_to` names the
/// other place of its code is one move between files, read once at its new place), and a report of the changes of behaviour alone, also when there is none. The recipe names every unit kind
/// and every mechanical kind as the schema of the output spells them, so a new kind fails here until the recipe says
/// whether it is read; every other name in backticks is a field or a value of that output
#[test]
fn the_skill_reviews_by_the_reading_and_the_units_of_the_plan_and_passes_only_the_mechanical_ones() {
  let skill = skill_text("brd");
  let description = &frontmatter(&skill)["description"];
  assert!(description.contains("to review a commit, a branch or a range"), "{description}");
  let start = skill
    .find("To review a commit, a branch or a range, run `brd review-plan <branch | base..head>` (`<commit>^..<commit>` for one\ncommit)")
    .unwrap();
  let recipe = &skill[start..skill[start..].find("\n\n").map_or(skill.len(), |end| start + end)];
  let bullet = |first_words: &str| {
    let at = recipe.find(first_words).unwrap_or_else(|| panic!("the recipe lacks `{first_words}`: {recipe}"));
    &recipe[at..recipe[at..].find("\n- ").map_or(recipe.len(), |end| at + end)]
  };
  let reading = bullet("- `reading`: ");
  let units = bullet("- Else read the `units` in the order printed");
  let moves = bullet("- A move is never quiet");
  let removals = bullet("- Never skip a removal");
  let report = bullet("- Report only the changes of behaviour, each with its file, its lines and what observably changes");
  let place = |part: &str| recipe.find(part).unwrap();
  assert!(
    place(reading) < place(units) && place(units) < place(moves) && place(moves) < place(removals) && place(removals) < place(report),
    "{recipe}"
  );
  assert!(reading.contains("every `toRead` 0 and no `unproven` file is nothing to read; say so"), "{reading}");
  assert!(report.contains("or say there is none"), "{report}");

  let schema = schemars::schema_for!(ReviewPlanOutput).to_value();
  // every mechanical kind is passed by name, in the sentence that passes them
  let pass = &units[units.find("Pass only the\n  `mechanical` ones").unwrap()..units.find("`shape`").unwrap()];
  for kind in review_plan_values(&schema, "MechanicalKind") {
    assert!(pass.contains(&format!("`{kind}`")), "the recipe does not pass the mechanical kind `{kind}`: {pass}");
  }
  // every kind of unit is named, the mechanical ones passed above and the others read
  for kind in review_plan_values(&schema, "UnitKindOutput") {
    assert!(recipe.contains(&format!("`{kind}`")), "the recipe does not say whether a unit `{kind}` is read: {recipe}");
  }
  for kind in ["removed", "deletedFile", "deletedFiles"] {
    assert!(removals.contains(&format!("`{kind}`")), "{removals}");
  }
  assert!(
    moves.contains(
      "read it where it stands now, against its `old` lines. The mechanical `moved` is a\n  reorder inside one file: a declaration of the same code whose place the code index proved free"
    ),
    "{moves}"
  );

  // every other name in backticks is a field or a value of the output: `api[].usages.outside_sites`, `verdict: breaks`
  let mut names = BTreeSet::new();
  names_of_schema(&schema, &mut names);
  let unknown: Vec<&str> = recipe
    .split('`')
    .skip(1)
    .step_by(2)
    .filter(|span| !span.starts_with("brd ") && !span.starts_with('<'))
    .flat_map(|span| span.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')))
    .filter(|word| !word.is_empty() && !names.contains(*word))
    .collect();
  assert!(unknown.is_empty(), "the recipe names what `brd review-plan` does not print: {unknown:?}");
  // a move between files is the two places its units name, read once: the fields as the output spells them
  for field in ["moved_to", "moved_from", "visibility", "moved_out"] {
    assert!(names.contains(field), "`brd review-plan` prints no `{field}`");
    assert!(moves.contains(&format!("`{field}`")), "the recipe does not name `{field}`: {moves}");
  }
  assert!(moves.contains("name the other file of the same code"), "{moves}");
  assert!(moves.contains("one move between files, read once at its new place; its removal is no loss"), "{moves}");
}

/// `brd push` pushes a virtual branch to its own remote branch: with push rights an agent must not read it as a push into
/// master, which is `brd land` (openspec/specs/cli/agent-cli/spec.md, `brd push`)
#[test]
fn the_help_of_brd_push_says_it_pushes_the_virtual_branches_never_into_master() {
  assert!(AGENT_HELP.contains("4. Push the branches, never into master (`brd land`)."));
  assert!(PUSH_HELP.starts_with("`brd push` pushes virtual branches, each to its own remote branch (the app's Push Branch), never into master: `brd land`\nlands a branch there."));
  let command = Cli::command();
  let about = command.find_subcommand("push").and_then(clap::Command::get_about).map_or_default(ToString::to_string);
  assert!(about.contains("never into master: `brd land`"), "{about}");
}

/// `brd help agent` is what every agent reads before grouping or pushing, so it stays a core of at most 10 KB; the
/// fields of an output go into the `--help` of its command. A rule that waits for the user never leaves it: an agent
/// acts on the error it gets and seldom reads a `--help` first
#[test]
fn the_agent_help_is_a_short_core_with_every_guard() {
  assert!(
    // 10 KiB, and the pointer to `brd agents --help`
    AGENT_HELP.len() <= 10_300,
    "`brd help agent` has {} bytes: move the fields of an output into the `after_long_help` of its command",
    AGENT_HELP.len()
  );
  for guard in [
    "never raise `branchdeck.pushSizeLimit` yourself",
    "never push, start or unpark a parked branch on your own",
    "dropped_commits`; `brd push --force --expect-remote <remote.head>` for\n  that one branch only once the user approved",
    "`--without-approvals` only\n  when the user says so",
    "only when the user says it is a false alarm",
    "never pass `brd lease get --min-free 0` on your own",
    "never reset, rebase or merge the branch onto the baseline",
    "each `error.next_steps` entry with\n  `needs_approval`",
    "Never stash, reset, check out or commit the\n  user's files",
  ] {
    assert!(AGENT_HELP.contains(guard), "{guard}");
  }
  // the core sends the agent to the `--help` of each command that has its outputs and refusals there
  for (command, _) in command_helps() {
    assert!(
      AGENT_HELP.contains(&format!("`brd {command} --help`")),
      "`brd {command} --help` is not named by `brd help agent`"
    );
  }
}
