# Proposal

## Why

Under a load of 100–150 on the 18 cores of this Mac, the five process tests of `brd-host` that cancel a run of
`sh -c "trap 'exit 130' INT; echo started; sleep 60"` ended with 137, not 130, after the grace time. The fork of the
shell for `sleep` got the SIGINT of the cancel before its `exec`. It took the signal as the shell's own trap, which
the `exec` drops. When the agent looked again a second later, the fork still ran the program of the shell; the second
SIGINT went the same way, `sleep` never saw one, and the shell waited for it until the SIGKILL. The run log said `SIGINT again to the
processes that started as the SIGINT came: <pid> (/bin/sh -c trap …)`. A real command of a shell can lose its cancel
the same way.

## What Changes

- The supervisor notes the program of each process of the command group just before the SIGINT and of each process
  that gets it again. At the look a second after the SIGINT, and at each look a second apart after it until the
  command ends, a process of the group whose program is another than the one a SIGINT reached gets SIGINT again. The
  run log says `brd-host: SIGINT again to the processes that started a program after the SIGINT reached them: <pid>
  (<command>)`. A newcomer still gets one at the first look alone, so a process that a trap starts later gets none.
- The process tests of the CLI cancel a command that ends on SIGINT whenever it comes (`echo started; exec sleep 60`).

Capabilities: `cli/host`.
