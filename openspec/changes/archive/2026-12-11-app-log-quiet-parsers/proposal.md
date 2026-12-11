# Proposal

## Why

The parsers of rust-analyzer open an INFO span for each step of each file they parse. One landing check of a large
repository parsed 2810 files and wrote 17 000 lines, most of the log, so the four files of 10 MB held three hours
instead of days. And the log wrote a span only when it opened: a step that took 40 seconds showed as a gap.

## What Changes

- The spans and events of `ra_ap_syntax` and `ra_ap_parser` below WARN write no line.
- A span open a second or longer writes a line when it closes, named as the line of its start, with `elapsed_ms`.

Capabilities: `repository/activity`.
