## ADDED Requirements

### Requirement: A build that no agent can run ends the wait

The wait MUST end when a queued build of the robot has had neither a compatible agent nor a compatible cloud image for
10 minutes, counted from the first reading that saw it. A count that TeamCity leaves out MUST count as unknown, not as
zero, and a busy agent is a compatible one. The build MUST be told once, and the time MUST start anew when it found an
agent in between.

#### Scenario: No agent for 10 minutes
- **WHEN** TeamCity counts no agent and no cloud image for a queued build in every reading of 10 minutes
- **THEN** the wait ends with the build and its URL, once
  [@test] crates/robot-watch/src/watch_test.rs (`a_build_without_an_agent_is_told_after_ten_minutes`)

#### Scenario: A missing count
- **WHEN** one of the two counts is missing or not zero
- **THEN** the build is not told
  [@test] crates/domain-policy/src/no_agent_test.rs (`a_build_has_no_agent_only_when_both_counts_are_zero`)
