## MODIFIED Requirements

### Requirement: Recording: The app's log keeps the lines for days

The app's log MUST keep the lines for days (the retention as the comment of `LOG_FILE_BYTES` in
`src-tauri/src/lib.rs` describes it): the spans and events of the parsers of rust-analyzer (`ra_ap_syntax`,
`ra_ap_parser`) below WARN MUST write no line, as each file they parse would write dozens. A span open a second or longer
MUST write a line when it closes, named as the line of its start, with the time it was open (`elapsed_ms`).

#### Scenario: The retention comment matches the plugin
- **WHEN** the lockfile pins the log plugin
- **THEN** the retention comment of `LOG_FILE_BYTES` describes that version
  [@test] src-tauri/src/log_rotation_test.rs (`the_log_retention_comment_describes_the_plugin_version_the_lockfile_pins`)

#### Scenario: The parsers write no line
- **WHEN** a parser of rust-analyzer opens a span and logs inside it
- **THEN** neither its span nor its info writes a line, its warning does
- **AND** the lines of a command stay
  [@test] src-tauri/src/tracing_log_test.rs (`the_spans_of_the_parsers_write_no_line_and_their_warnings_stay`)

#### Scenario: A slow span writes when it closes
- **WHEN** a span closes that was open at least the threshold
- **THEN** it writes a line named as the line of its start, `: closed elapsed_ms=<ms>`, its parents first
- **AND** a span of a parser writes none
  [@test] src-tauri/src/tracing_log_test.rs (`a_slow_span_writes_a_line_when_it_closes_with_the_time_it_was_open`)
