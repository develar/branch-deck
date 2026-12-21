## MODIFIED Requirements

### Requirement: run: The command line of run

`brd-host run` MUST take the alias of a host or the name of a set of hosts, the options of its synopsis and, after `--`, the command with its
arguments. `--fetch` MUST be repeatable, `--nice` MUST take 0 to 19, `--max` and `--max-queue` a duration as `brd-host
wait` takes it, and `--cwd` MUST come only with `--no-repo`.

#### Scenario: The synopsis of run
- **WHEN** a caller runs `brd-host run`
- **THEN** it takes this command line

```sh
brd-host run <alias|set> [--no-repo [--cwd <dir>]] [--head] [--apply] [--fetch <dir>]... [--no-outputs] [--heavy] [--exclusive]
                  [--measure-as <class>] [--group <group>] [--priority high|normal|low] [--nice <0-19>] [--repo <path>]
                  [--affinity <key>] [--no-pin] [--max <duration>] [--max-queue <duration>] [--artifacts <manifest>]
                  [--expect-commit <commit>] [--report-fd <n>] -- <command> <args>
brd-host snapshot
```

### Requirement: version, schema, skill: schema prints the machine contract

`brd-host schema` MUST print one JSON object: the protocol schema and port, every refusal code of the table below with
its exit code and words, the exit codes, and the JSON schemas of the report, the hello and the hosts report.

#### Scenario: brd-host schema
- **WHEN** `brd-host schema` runs
- **THEN** it prints one JSON object with the protocol schema and port, every refusal code with its exit code and
  words, the exit codes, and the JSON schemas of the report, the hello and the hosts report
  [@test] crates/bd-host/src/schema_test.rs (`schema_lists_every_code_and_the_shapes_of_the_report_and_the_hello`)
  [@test] crates/bd-host/tests/cli.rs (`schema_and_version_answer_one_json_object`)

## ADDED Requirements

### Requirement: hello: The agent reports its hardware and profile.toml in hello

`Reply::Hello` MUST carry an optional `profile` (`feature::PROFILE`) with auto-detected `cores` and `memory_mib` plus
`summary`, `capabilities` and `notes` from `~/.config/brd-host/agent/profile.toml`, reloaded on every `Hello` without
restarting the agent. A missing or malformed `profile.toml` MUST NOT fail `Hello`, falling back to hardware facts only.

#### Scenario: Valid profile.toml is validated, normalized, and reloaded without restart
- **WHEN** `~/.config/brd-host/agent/profile.toml` is created or edited on the host
- **THEN** `HostProfile` normalizes and deduplicates valid capability tags (`[a-z0-9][a-z0-9._-]*`), rejects unknown
  TOML keys, invalid tags, and `notes` over 32 KiB, and the next `Hello` returns the updated profile without restart
  [@test] crates/host-link/src/profile_test.rs (`valid_profile_toml_normalizes_and_deduplicates`, `empty_profile_and_whitespace_fields_become_none`, `unknown_toml_key_is_rejected`, `invalid_capability_tags_are_rejected`, `notes_limit_is_enforced_at_32_kib`)
  [@test] crates/host-link/src/proto_test.rs (`a_hello_round_trips_an_optional_host_profile`)
  [@test] crates/host-agent/tests/serve/link.rs (`hello_reports_hardware_and_reloads_profile_toml_without_restart`)

#### Scenario: Malformed profile.toml falls back to hardware facts
- **WHEN** `~/.config/brd-host/agent/profile.toml` has invalid TOML or fails validation
- **THEN** the agent logs a warning and still answers `Hello` with its auto-detected `cores` and `memory_mib`
  [@test] crates/host-agent/tests/serve/link.rs (`hello_reports_hardware_and_reloads_profile_toml_without_restart`)

### Requirement: hello: The client caches host profiles separately from host files

On every successful `Hello`, the client MUST cache `os`, `arch`, `version` and `profile` in
`~/.config/brd-host/profiles/<alias>.json` (mode 0600), writing only when the cached data changed and never modifying
`hosts/<alias>.json`. Older agents without `profile` MUST still succeed.

#### Scenario: Profile cache writes only on change and leaves host files untouched
- **WHEN** the client connects to a host and receives `Reply::Hello`
- **THEN** it writes `~/.config/brd-host/profiles/<alias>.json` with mode 0600 only when changed, leaves
  `hosts/<alias>.json` untouched, and works when an older agent omits `profile`
  [@test] crates/host-client/src/config_test.rs (`cached_profile_reads_writes_with_0600_and_skips_unchanged_writes`)
  [@test] crates/host-client/src/host_test.rs (`hello_caches_profile_without_touching_host_file_and_works_with_older_agent`)

### Requirement: hosts: hosts lists registered sets and hosts from cache or via parallel refresh

`brd-host hosts [--refresh] [--json]` MUST list registered host sets and hosts with OS/arch, cores/RAM, capabilities and
notes from local cache without network calls by default. With `--refresh`, it and other multi-host commands MUST probe
all hosts concurrently in deterministic alias order, marking unreachable hosts without interrupting the others.

#### Scenario: Local cached overview without network
- **WHEN** `brd-host hosts [--json]` runs without `--refresh`
- **THEN** it reads sets, host files and cached profiles locally without contacting any host
  [@test] crates/host-client/src/hosts_test.rs (`hosts_cached_reads_sets_and_profiles_without_network`)
  [@test] crates/bd-host/src/cli_test.rs (`hosts_command_parses_flags_and_formats_report_and_hello_profile`)

#### Scenario: Parallel refresh and multi-host fan-out tolerate unreachable hosts
- **WHEN** `brd-host hosts --refresh [--json]` or `for_each_host` polls multiple hosts and one is unreachable
- **THEN** all hosts are polled concurrently in deterministic sorted alias order, reachable caches update, and an
  unreachable host keeps its prior cached profile with its refusal reported
  [@test] crates/host-client/src/hosts_test.rs (`for_each_host_runs_in_parallel_and_preserves_order`, `hosts_refreshed_updates_reachable_and_marks_unreachable`)
  [@test] crates/bd-host/tests/cli.rs (`hosts_lists_cached_and_refreshed_profiles_with_partial_unreachability`)

### Requirement: run: --no-repo runs commands without a git repository or host slot

`brd-host run <alias> --no-repo [--cwd <dir>] -- <command>` (`feature::NO_REPO`) MUST run on the host without a git
pack or host slot from any local directory, defaulting to `~` when `--cwd` is omitted. It MUST preserve mTLS, login
environment, streaming, `--max`, `wait`/`follow`/`cancel`/`withdraw`, `--heavy`/`--exclusive`, `--artifacts`, `--fetch`,
`Runs`, `Stats`, and keeper restarts.

#### Scenario: Running outside git with default home, explicit cwd, fetch, wait, and heavy turn
- **WHEN** `brd-host run <alias> --no-repo [--cwd <dir>]` runs from a directory outside any git repository
- **THEN** the command runs in `~` or `<dir>` with `BD_HOST_RUN`/`BD_HOST_AFFINITY` (without `BD_HOST_COMMIT`/`BD_HOST_SLOT`),
  supports `--fetch`, `--heavy`, `Cancel`, `Runs`, `Stats`, and lookup by run id from another directory, and the keeper
  ignores `no_repo` runs on restart
  [@test] crates/host-link/src/proto_test.rs (`no_repo_and_cwd_are_optional_fields_of_a_start_and_a_spec_without_them_parses`)
  [@test] crates/host-agent/tests/serve/no_repo.rs (`no_repo_run_executes_in_home_or_cwd_with_fetch_runs_and_stats`, `no_repo_heavy_run_takes_heavy_turn_and_can_be_cancelled`, `keeper_restart_with_existing_no_repo_run_does_not_open_empty_repo`)
  [@test] crates/host-agent/src/keeper_test.rs (`seed_repos_ignores_no_repo_and_empty_repo_runs`)
  [@test] crates/host-client/src/run_test.rs (`no_repo_run_works_outside_git_fetches_finds_from_another_dir_and_refuses_older_agent`)
  [@test] crates/bd-host/tests/cli.rs (`no_repo_runs_outside_git_supports_cwd_fetch_wait_and_hints_without_flag`)

### Requirement: run: --no-repo enforces host, flag, and compatibility rules

`--no-repo` MUST refuse host sets and repository-only flags (`--head`, `--apply`, `--repo`, `--no-pin`, `--expect-commit`)
with `usage` (exit 2), and `run <alias>` outside a git repository without `--no-repo` MUST refuse with a hint naming
`--no-repo`. An agent without `feature::NO_REPO` MUST refuse with `predates` (exit 75), and invalid agent specs with
`bad_request`.

#### Scenario: Invalid flags, sets, missing flag outside git, and older agents are refused
- **WHEN** `--no-repo` is used on a set or with repository-only flags, `--cwd` is passed without `--no-repo`, `run` is
  called outside git without `--no-repo`, or the agent lacks `feature::NO_REPO`
- **THEN** the client refuses with `usage` (with a `--no-repo` hint outside git) or `predates` (exit 75), and the agent
  refuses invalid `no_repo`/`cwd` specs with `bad_request`
  [@test] crates/host-agent/tests/serve/no_repo.rs (`no_repo_run_rejects_invalid_combinations`)
  [@test] crates/host-client/src/run_test.rs (`no_repo_refuses_host_set_and_incompatible_options`, `no_repo_run_works_outside_git_fetches_finds_from_another_dir_and_refuses_older_agent`)
  [@test] crates/bd-host/src/cli_test.rs (`no_repo_and_cwd_flags_validate_combinations_and_hint_outside_git`)
  [@test] crates/bd-host/tests/cli.rs (`no_repo_runs_outside_git_supports_cwd_fetch_wait_and_hints_without_flag`)
