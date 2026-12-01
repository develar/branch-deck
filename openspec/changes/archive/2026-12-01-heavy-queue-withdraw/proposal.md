# Proposal

## Why

A gate of the accio typing program waits in the heavy queue of a host for 1 to 2 hours. Its agent learns that the
head of the gate is stale (a review asked for a fix) long before the fix has a new head to gate: 10 to 70 minutes in
the runs of 2026-11-30. The supersede of a waiting run by a later run of its checkout and measures
(`host_turn::LaterRun::supersedes`) needs that new head, so in those minutes the old gate takes the turn and runs for
an hour that nobody lands; every stale gate of that night had taken the turn before its replacement came. The policy
of the program forbids cancelling a submitted run, and the lead lowered each stale run by hand with `brd-host
prioritize … low`, which only orders it inside its group.

## What Changes

- **`brd-host withdraw <host> <run> [--reason <text>] [--affinity <affinity>]`** (`Request::Withdraw`, feature
  `withdraw`): the checkout that started a heavy run that waits in the queue takes it out. Under the lock of the table,
  the lock of every admission, the run leaves the queue for `superseded` with itself as the later run and who withdrew
  it and why (`host_turn::Withdrawal`); its supervisor ends it at its next look with the new refusal `withdrawn` (exit
  75) before its lend, so nothing of it runs, and `brd-host runs` lists it as `finished, refused withdrawn` with who and
  why.
- **A run that took the turn is never withdrawn**: a holder, a kept run that does not wait, a run of another checkout
  and an entry of an older client without one refuse with the new code `not_withdrawable` (exit 255) and change
  nothing; a run the agent does not keep refuses with `unknown_run`. A second withdraw answers that the run was
  withdrawn already.
- The line of a later run beside a waiting run of its checkout names `brd-host withdraw` instead of `brd-host cancel`.

## Decisions

- **A withdraw, not an automatic deprioritise or supersede**: no rule of the queue can know that a head is stale before
  a later run of it exists; the agent knows it the moment the review asks for a fix. A withdraw is the agent saying so,
  and it ends a run that ran nothing, which is not the cancel of a submitted run that the policy forbids.
- **Only the checkout of the run**: the request names its checkout (`RunSpec::affinity`), and the agent compares it with
  the entry of the run, as the supersede does. `--affinity` names the affinity that a run took with `run --affinity`.
  The client certificate is not the submitter: every agent of one machine shares it.
- **Superseded by itself**: a supervisor of an older build, which an upgrade keeps running, knows `superseded` and not
  the withdrawal; it ends the run as superseded and still runs nothing. A rewrite of the table by such a build drops the
  withdrawal, and an entry superseded by its own run still ends `withdrawn`, its message saying that who and why are
  lost. No side file: what makes the run stop is a field every build since 1.17 reads.

Capabilities: `cli/host`.
