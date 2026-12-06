## MODIFIED Requirements

### Requirement: wait: The command line of wait

`brd-host wait <alias> <run> [--max <duration>]` MUST wait for the end of a run of the host for at most `--max`, 9 min
by default, under the 10 min after which the tool of an agent ends a call. It MUST run in the checkout of the run, whose
record says which files come back, and its stdout MUST stay empty. A wait in the background with a long `--max`, such
as `4h`, MUST behave the same without a terminal or stdin.

#### Scenario: The synopsis of wait
- **WHEN** a caller runs `brd-host wait`
- **THEN** it takes this command line, and `--max` takes seconds (`90`) or numbers with `h`, `m` and `s` in this order
  (`90s`, `9m`, `1h30m`), from 1 s to 24 h
- **AND** any other duration refuses with `usage` (2)
  [@test] crates/bd-host/src/cli_test.rs (`max_takes_seconds_minutes_and_hours_and_refuses_the_rest`)

```sh
brd-host wait <alias> <run> [--max <duration>]
```

#### Scenario: A wait in the background
- **WHEN** a harness runs `brd-host wait <alias> <run> --max 4h` in the background, without stdin and with its stdout
  and stderr in one file, and the run ends within it
- **THEN** the file holds only the lines of the states of the run before the summary, and the wait exits with the exit
  code of the command
- **AND** a SIGHUP of the harness before the end leaves the wait with 130, and the run goes on
  [@test] crates/bd-host/tests/cli.rs (`a_wait_in_the_background_says_only_its_states_and_its_summary_and_exits_with_the_command`)
