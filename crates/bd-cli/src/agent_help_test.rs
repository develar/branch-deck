use crate::Cli;
use crate::agent_help::{AGENT_HELP, LAND_HELP, PUSH_HELP, READ_ONLY, REVIEW_PLAN_HELP, UPDATE_HELP, WORKTREES_HELP, skill_text};
use crate::fixture_test::writable_state;
use crate::fixture_test::{git, repo_with_commits, run_in, write};
use bd_core::advice::advice;
use bd_rewrite::review_plan_command::ReviewPlanOutput;
use clap::CommandFactory;
use domain_types::error::ErrorCode;
use git_ops::lease_slot::object_cache_dir;
use std::collections::{BTreeMap, BTreeSet};
use test_utils::history::HistoryCommit;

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

/// The commands a text names in backticks (`` `brd <command> ``, `` `brd lease get ``, after -C <dir> too), and each
/// `--option`: with its command inside the backticks of one, without outside of them. The options of git and gh are not
/// ours, and `--help` is an option of every command
fn named_in<'a>(text: &'a str, commands_of: &BTreeMap<String, BTreeSet<String>>) -> (BTreeSet<&'a str>, Vec<(Option<&'a str>, &'a str)>) {
  let word = |rest: &str| -> usize { rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(rest.len()) };
  let mut commands = BTreeSet::new();
  let mut named = Vec::new();
  for (index, span) in text.split('`').enumerate() {
    let quoted = index % 2 == 1;
    if quoted && (span.starts_with("git ") || span.starts_with("gh ")) {
      continue;
    }
    let mut command = None;
    if quoted && let Some(after) = span.strip_prefix("brd ") {
      // `brd -C <shared checkout> pick`
      let after = after.strip_prefix("-C <").and_then(|after| after.split_once("> ")).map_or(after, |(_, after)| after);
      if after.starts_with(|c: char| c.is_ascii_lowercase()) {
        let first = word(after);
        // a nested command: its name and the word after it
        let nested = after[first..].strip_prefix(' ').map(|next| first + 1 + word(next));
        let name = nested.filter(|end| commands_of.contains_key(&after[..*end])).map_or(&after[..first], |end| &after[..end]);
        // a nested command names its parent too
        commands.extend([&after[..first], name]);
        command = Some(name);
      }
    }
    for (at, _) in span.match_indices("--") {
      let option = &span[at + 2..];
      let option = &option[..word(option)];
      // `--allow-...` names a kind of option
      if option.starts_with(|c: char| c.is_ascii_lowercase()) && !option.ends_with('-') && option != "help" {
        named.push((command, option));
      }
    }
  }
  (commands, named)
}

/// Every text an agent reads: the topics and the skill by their name, and what follows the options of each command, a
/// nested one too
fn texts() -> Vec<(String, String)> {
  let mut texts = vec![
    ("agent".to_string(), AGENT_HELP.to_string()),
    ("update".to_string(), UPDATE_HELP.to_string()),
    ("worktrees".to_string(), WORKTREES_HELP.to_string()),
    ("skill".to_string(), skill_text("brd")),
  ];
  texts.extend(
    every_command()
      .into_iter()
      .filter_map(|(name, command)| command.get_after_long_help().map(|text| (format!("{name} --help"), text.to_string()))),
  );
  texts
}

/// Each command an agent may run, a nested one as `lease get`
fn every_command() -> Vec<(String, clap::Command)> {
  let mut root = Cli::command();
  root.build();
  let mut commands = Vec::new();
  for command in root.get_subcommands().filter(|command| !command.is_hide_set()) {
    commands.push((command.get_name().to_string(), command.clone()));
    for nested in command.get_subcommands().filter(|nested| nested.get_name() != "help") {
      commands.push((format!("{} {}", command.get_name(), nested.get_name()), nested.clone()));
    }
  }
  commands
}

/// The text named so in `texts`
fn text_of(name: &str) -> String {
  texts().into_iter().find(|(text, _)| text == name).unwrap_or_else(|| panic!("no text `{name}`")).1
}

/// A harness cuts a long output in the middle (junie-pi at 10,000 characters), and an agent reads a short text to its
/// end: each text as it is printed, the options included, has a limit. Before you raise one, say it shorter, or say it
/// where it is needed: in the `advice` of an error, in the `rules` of `brd workspace`, in the `hint` of a round
#[test]
fn every_text_for_an_agent_is_within_its_limit() {
  let limit = |name: &str| match name {
    "worktrees" => 3_000,
    "agent" | "update" => 4_000,
    "skill" => 5_000,
    "safe-push" | "push" | "land" | "check" | "agents" => 6_000,
    _ => 8_000,
  };
  let printed = every_command().into_iter().map(|(name, mut command)| (name, command.render_long_help().to_string()));
  // `brd help update` prints the topic, `brd update --help` the options
  let topics = texts().into_iter().filter(|(name, _)| !name.ends_with(" --help"));
  let long: Vec<String> = topics
    .chain(printed)
    .chain([("--help".to_string(), Cli::command().render_long_help().to_string())])
    .filter(|(name, text)| text.len() > limit(name))
    .map(|(name, text)| format!("{name}: {} of {} bytes", text.len(), limit(&name)))
    .collect();
  assert!(long.is_empty(), "{long:?}");
}

/// A text names only commands and options that exist: an option in the backticks of a command is one of that command,
/// another one of a command the text names or whose `--help` it is
#[test]
fn the_texts_name_only_commands_and_options_that_exist() {
  let (global, commands) = options_of_commands();
  let has = |command: &str, option: &str| commands.get(command).is_some_and(|options| options.contains(option));
  let mut stale = Vec::new();
  for (name, text) in texts() {
    let (mut named_commands, named) = named_in(&text, &commands);
    stale.extend(
      named_commands
        .iter()
        .filter(|command| !commands.contains_key(**command))
        .map(|command| format!("{name}: brd {command}")),
    );
    named_commands.extend(name.strip_suffix(" --help"));
    for (command, option) in named {
      let exists = command.map_or_else(|| named_commands.iter().any(|command| has(command, option)), |command| has(command, option));
      if !exists && !global.contains(option) {
        stale.push(format!("{name}: {} --{option}", command.unwrap_or("brd")));
      }
    }
  }
  assert!(stale.is_empty(), "{stale:#?}");
  for (name, command) in every_command() {
    assert!(command.get_about().is_some(), "`brd {name} --help` does not say what it is for");
  }
}

/// What only the user decides, and what an agent must never do, each with the one text that says it. A text made shorter
/// loses none of them unseen
#[test]
fn every_ban_and_every_decision_of_the_user_is_in_a_text() {
  for (name, words) in [
    ("skill", "Ask the user before you push, land, start a Safe Push, open a pull request or ask for a review"),
    ("skill", "Ask before you change or remove a commit that you did not make"),
    ("skill", "do not change `branchdeck.*`, and do not park, unpark, unapply or reapply a branch unasked"),
    ("skill", "Do not make a worktree or a clone yourself"),
    ("agent", "Only when the user asks: `brd park`, `brd unpark`, `brd unapply`, `brd reapply`, `brd need`."),
    ("agent", "Also ask before you change a commit that another session or the user made"),
    ("agent", "(`--force`, `--allow-...`, `--without-approvals`) unless the user said so"),
    ("agent", "Run git rebase, reset, stash or cherry-pick on these branches"),
    ("agent", "Commit, move or delete uncommitted files that are not yours"),
    ("agent", "Reorder, join or remove commits that nobody asked you to change"),
    ("agent", "not `git revert`: that lands both"),
    ("worktrees", "git stash, rebase, cherry-pick, reset or worktree add: all worktrees share one repository"),
    (
      "worktrees",
      "`brd update`, `brd group` or `brd fold` in the shared checkout, unless the user gave you that job",
    ),
    ("worktrees", "Return a lease that is not yours, or stop a process you did not start"),
    ("worktrees", "it is folded only when the user asks"),
    ("update", "Never run git rebase, stash, reset or checkout here"),
    ("review-plan --help", "Run `brd mark-reviewed <branch>` only\nwhen the user says that they have reviewed it"),
    ("group --help", "Replace a text that exists only when the user asks"),
    (
      "drop --help",
      "Ask the user first when the commit is not yours, or when its branch is pushed or has a robot",
    ),
    ("squash --help", "Only for commits the user asked to join"),
    ("need --help", "Only when the user asks"),
    ("unattended --help", "For the user, not for you"),
  ] {
    let text = text_of(name);
    assert!(text.contains(words), "`{name}` lost: {words}");
  }
  // and the ones that stand in the refusal, which an agent reads when it meets it
  for (code, words) in [
    (ErrorCode::UncommittedOverlap, "Never stash, reset, check out or commit them"),
    (ErrorCode::Parked, "Never unpark or push it on your own"),
    (ErrorCode::PushTooLarge, "Never raise `branchdeck.pushSizeLimit` yourself"),
    (ErrorCode::UnrelatedHistory, "Never reset, rebase or merge the branch onto the baseline"),
    (ErrorCode::LowDiskSpace, "--min-free 0 only when the user says so"),
    (ErrorCode::SlotBusy, "wait, never kill it"),
    (ErrorCode::Locked, "Never delete a lock file"),
    (ErrorCode::ApprovalsMissing, "--without-approvals only when the user says so"),
    (ErrorCode::UnlandedCommits, "loses them: only when the user says so"),
    (ErrorCode::SquashConflict, "Do not squash another way"),
  ] {
    assert!(advice(code).contains(words), "{code:?} lost: {words}");
  }
}

/// Every error code of the enum, as the output spells it
fn error_codes() -> Vec<ErrorCode> {
  let codes = schemars::schema_for!(ErrorCode).to_value();
  let codes: Vec<ErrorCode> = codes["oneOf"]
    .as_array()
    .map(|variants| variants.iter().filter_map(|variant| variant.get("const")).cloned().collect::<Vec<_>>())
    .or_else(|| codes["enum"].as_array().cloned())
    .unwrap()
    .into_iter()
    .map(|name| serde_json::from_value(name).unwrap())
    .collect();
  assert!(codes.len() > 100, "{codes:?}");
  codes
}

/// The flags that go on in spite of a refusal or lose work: an agent passes one only on the user's word
fn is_the_users(option: &str) -> bool {
  option.starts_with("allow-")
    || option.starts_with("without-")
    || matches!(
      option,
      "force" | "bypass-rules" | "min-free" | "confirm-preserved" | "keep-name" | "restart-running" | "cancel-running" | "keep-running" | "drop-empty" | "user"
    )
}

/// The refusal itself says what to do, in two or three plain sentences: no help has to list the refusals. A flag that
/// only the user's word allows never stands in a sentence without the user
#[test]
fn every_refusal_says_what_to_do_and_leaves_the_users_flags_to_the_user() {
  let (global, commands) = options_of_commands();
  let every_option: BTreeSet<&String> = commands.values().flatten().chain(&global).collect();
  for code in error_codes() {
    let text = advice(code);
    assert!(text.ends_with('.') && text.len() <= 340, "{code:?}, {} bytes: {text}", text.len());
    let (named_commands, named) = named_in(text, &commands);
    for command in named_commands {
      assert!(commands.contains_key(command) || command == "help", "{code:?} names `brd {command}`: {text}");
    }
    for (command, option) in named {
      let exists = command.map_or_else(
        || every_option.contains(&option.to_string()),
        |command| global.contains(option) || commands.get(command).is_some_and(|options| options.contains(option)),
      );
      assert!(exists, "{code:?} names {} --{option}: {text}", command.unwrap_or("brd"));
    }
    for sentence in text.split(". ") {
      let users: Vec<&str> = named_in(sentence, &commands)
        .1
        .into_iter()
        .map(|(_, option)| option)
        .filter(|option| is_the_users(option))
        .collect();
      assert!(users.is_empty() || sentence.contains("user"), "{code:?} gives {users:?} without the user: {sentence}");
    }
    // the output tells the user to decide: so does the advice
    assert!(!code.asks_user() || text.contains("user"), "{code:?}: {text}");
  }
}

/// `invalid_arguments` names the `--help` of the command that ran, a nested one too, whether clap or the command refused
#[test]
fn invalid_arguments_name_the_help_of_the_command_that_ran() {
  let directory = tempfile::tempdir().unwrap();
  let environment = crate::fixture_test::environment(directory.path());
  for (args, help) in [
    (&["push", "--nonsense"][..], "`brd push --help`"),
    (&["-C", "status", "lease", "get", "--nonsense"], "`brd lease get --help`"),
    (&["schema", "nonsense"], "`brd schema --help`"),
    (&["nonsense"], "`brd help <command>`"),
    (&["help", "lanes"], "`brd help <command>`"),
  ] {
    let (exit_code, output) = crate::fixture_test::run_json(&environment, args);
    assert_eq!(exit_code, 2, "{output}");
    assert_eq!(output["error"]["code"], "invalid_arguments", "{output}");
    let advice = output["error"]["advice"].as_str().unwrap();
    assert!(advice.contains(help), "{args:?}: {output}");
  }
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
  assert!(push_help.contains("Usage: brd push") && push_help.contains(PUSH_HELP.trim_end()), "{push_help}");
  // a nested one too, as `brd lease pick --help`
  let mut out = Vec::new();
  assert_eq!(crate::run_with(["help", "lease", "pick"].map(std::ffi::OsString::from), &environment, &mut out), 0);
  assert!(String::from_utf8(out).unwrap().contains("Usage: brd lease pick"));
  let (exit_code, output) = crate::fixture_test::run_json(&environment, &["help", "lanes"]);
  assert_eq!(exit_code, 2, "{output}");
  assert!(output["error"]["message"].as_str().unwrap().contains("`brd help worktrees`"), "{output}");
}

/// `brd help worktrees` lands commits only with a pick, takes the commits of others without a rebase, and tells by a dry
/// run, not by dates or ids, whether the shared branch still has the work
#[test]
fn the_worktrees_help_lands_with_a_pick_and_checks_by_content() {
  let place = |words: &str| WORKTREES_HELP.find(words).unwrap_or_else(|| panic!("{words}: {WORKTREES_HELP}"));
  assert!(place("`brd lease get --holder <your name>`") < place("`brd -C <path> lease pick`"));
  assert!(place("`brd -C <path> lease pick`") < place("`brd -C <path> lease pick --return`"));
  for needed in [
    "`brd -C <path> lease follow`",
    "`brd -C <shared checkout> pick --from <worktree> --follow`",
    "`brd lease pick --dry-run`: `up_to_date` means yes. Dates and ids\nprove nothing",
    "nothing reaches the remote until the branch is pushed",
    "`brd -C <shared checkout> reword <commit>",
    "`path` of `brd notes`",
  ] {
    place(needed);
  }
}

#[test_log::test]
fn read_only_commands_write_no_ref_config_index_or_working_tree() {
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
    description.starts_with("Use before the first edit, commit, stash, rebase, merge, cherry-pick or push in a Git repository: `brd workspace`"),
    "{description}"
  );
  assert!(description.chars().count() <= 1024, "{} characters", description.chars().count());
}

/// A repository needs no instructions of its own for the isolation: the skill sends the agent to `brd workspace`, whose
/// `rules` say where to work, and adds only what `brd` cannot know: how each harness works in the worktree. A lease is
/// the only worktree of the agent, also when brd fails
#[test]
fn the_skill_keeps_the_agent_to_its_lease_also_when_brd_fails_and_in_a_sandbox() {
  let skill = skill_text("brd");
  let place = |words: &str| skill.find(words).unwrap_or_else(|| panic!("{words}: {skill}"));
  let first = place("Run `brd workspace` and follow its `rules`");
  let cd = place("- Claude Code: `cd` into it once. If the shell goes back, use `EnterWorktree` with that path.");
  assert!(first < cd);
  for words in [
    "What the user says in the session wins.",
    "Run it again when the session resumes and before a full build or test run.",
    "write access to exactly that path (`request_permissions`). If refused, return\n  the lease.",
    "start each command with `cd <path> && ` and give the file tools\n  absolute paths, unless a `[branch-deck]` note says that they start there already.",
    "If brd fails, work where you are when that is safe, or ask the user. Do not make a worktree or a clone yourself.",
  ] {
    place(words);
  }
}

/// A push waits for the user but for the rule of `brd workspace` that allows it; pushed history stays, and the settings
/// are the user's: rules a repository would otherwise repeat in its own agent instructions
#[test]
fn the_skill_leaves_a_push_to_the_user_and_keeps_pushed_history() {
  let skill = skill_text("brd");
  for words in [
    "unless a rule of\n  `brd workspace` allows it. Show the result of --dry-run when you ask.",
    "Instead of git stash, rebase, cherry-pick or revert use the brd command for it",
    "A branch that is pushed gets a new commit `(branch) fixup! <subject>`. Fold it only when the user asks.",
    "Settings are the user's: do not change `branchdeck.*`",
    "`Branch Deck is in Unattended Mode` means that the user is away",
  ] {
    assert!(skill.contains(words), "{words}: {skill}");
  }
}

#[test]
fn the_skill_keeps_the_agents_plan_in_the_shared_checkout() {
  let skill = skill_text("brd");
  assert!(
    skill.contains("- A plan that your harness keeps in the shared checkout (`.junie/plans/<name>.md`) stays there. Edit it by its absolute\n  path, do not copy or commit it.")
  );
}

/// The skill says how to write the commit a review reads (docs/guide/commit-bodies.md): the form of the repository first,
/// after the `(branch) ` prefix, then why, code names in backticks that `brd review-plan` resolves, `Look closely:`
#[test]
fn the_skill_says_how_to_write_the_commit_that_a_review_reads() {
  let skill = skill_text("brd");
  let start = skill.find("## Write the commit").unwrap();
  let part = &skill[start..start + skill[start..].find("\n## Always").unwrap()];
  for words in [
    "after the `(branch) ` that `rules` ask for, as this repository writes it (its agent instructions, else `git log`)",
    "why, not what. Use the form of the repository.",
    "`Tests:` and `Left out:`",
    "`Look closely:` where the reviewer must decide",
    "names in backticks as the code spells them",
  ] {
    assert!(part.contains(words), "{words}: {part}");
  }
  assert!(part.lines().count() <= 8, "{part}");
}

/// A pick lands on the local branch only; `brd land --dry-run` names the route of the repository, so an agent off Patronus
/// takes the push or the pull request instead of retrying `not_patronus`
#[test]
fn the_help_lands_by_the_route_of_the_repository() {
  assert!(AGENT_HELP.contains("`brd land <branch>`; on Patronus this starts a Safe Push"));
  for route in ["`patronus`", "`push`", "`pull-request`"] {
    assert!(LAND_HELP.contains(route), "{route}: {LAND_HELP}");
  }
  assert!(LAND_HELP.contains("a push straight into master, without a robot and without CI"));
  assert!(LAND_HELP.contains("It is as final as a merge: wait for a yes."));
  assert!(advice(ErrorCode::NotPatronus).contains("`brd land <branch> --dry-run`"));
}

/// The skill says that stdout holds only the JSON and stderr the progress, so an agent parses stdout alone: a pipe of
/// `2>&1` into a parser reads the steps of a get as JSON and fails
#[test]
fn the_skill_says_to_parse_stdout_alone() {
  assert!(skill_text("brd").contains("Read only stdout as JSON, never with `2>&1`."));
  assert!(AGENT_HELP.contains("Stdout is one JSON object, progress is on stderr. Do not mix them with `2>&1`."));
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

/// An agent asked to review a commit, a branch or a range starts from `brd review-plan`, whose `--help` says how: its
/// `reading` says what is left to read, then its `units` in their order, the `mechanical` ones passed, no removal
/// skipped, code that moved to another file read once at its new place, and a report of the changes of behaviour alone,
/// also when there is none. The recipe names every unit kind and every mechanical kind as the schema of the output
/// spells them, so a new kind fails here until the recipe says whether it is read; every other name in backticks is a
/// field or a value of that output
#[test]
fn the_review_help_reads_the_units_of_the_plan_and_passes_only_the_mechanical_ones() {
  let description = &frontmatter(&skill_text("brd"))["description"];
  assert!(description.contains("to review a commit, a branch or a range"), "{description}");
  assert!(skill_text("brd").contains("| review a commit, a branch or a range | `brd help review-plan` |"));
  let recipe = REVIEW_PLAN_HELP;
  let step = |number: usize| {
    let at = recipe.find(&format!("\n{number}. ")).unwrap() + 1;
    &recipe[at..recipe[at..]
      .find(&format!("\n{}. ", number + 1))
      .or_else(|| recipe[at..].find("\n\n"))
      .map_or(recipe.len(), |end| at + end)]
  };
  assert!(step(1).contains("one commit is `<commit>^..<commit>`"), "{recipe}");
  assert!(
    step(2).contains("if every `toRead` is 0 and no file is `unproven`, there is nothing to read. Say so"),
    "{recipe}"
  );
  assert!(step(4).contains("Never skip a removal"), "{recipe}");
  assert!(step(5).contains("is one move: read it once, at\n   its new place"), "{recipe}");
  assert!(step(6).contains("only changes of behaviour") && step(6).contains("If there are none, say"), "{recipe}");

  let schema = schemars::schema_for!(ReviewPlanOutput).to_value();
  let (read, pass) = step(3).split_once("     pass ").unwrap();
  for kind in review_plan_values(&schema, "MechanicalKind") {
    assert!(pass.contains(&format!("`{kind}`")), "the recipe does not pass the mechanical kind `{kind}`: {pass}");
  }
  for kind in review_plan_values(&schema, "UnitKindOutput") {
    let place = if kind == "mechanical" { pass } else { read };
    assert!(place.contains(&format!("`{kind}`")), "the recipe does not say whether a unit `{kind}` is read: {recipe}");
  }

  // every other name in backticks is a field or a value of the output: `usages.outside_sites`, `verdict: breaks`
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
}

/// `brd push` pushes a virtual branch to its own remote branch: with push rights an agent must not read it as a push into
/// master, which is `brd land` (openspec/specs/cli/agent-cli/spec.md, `brd push`)
#[test]
fn the_help_of_brd_push_says_it_pushes_the_virtual_branches_never_into_master() {
  assert!(PUSH_HELP.starts_with("`brd push` pushes each branch to its own remote branch, never into master: `brd land` does that."));
  let command = Cli::command();
  let about = command.find_subcommand("push").and_then(clap::Command::get_about).map_or_default(ToString::to_string);
  assert!(about.contains("never into master: `brd land`"), "{about}");
}
