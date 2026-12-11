# Proposal

## Why

`a_declared_server_that_does_not_exit_or_comes_back_keeps_the_slot_busy` failed once under a load average of about
229 (#307): the router that a guardian started again as it ended was named `other`, not `slot_server`. The cause is in
the process scan, not in the test. On macOS `sysctl(KERN_PROCARGS2)` fails (`EIO`, then `EINVAL`) from the start of an
exec until the new program has its arguments; a probe of 300 execs saw that window in each. A scan that reads a
process in it gets no argv, and a rule of `[slot]` then compares the name of the executable, which is the target of a
link (`sleep` for `fake-router`, the program of a tool for its launcher). So a declared server in its exec is
`other`: a return or a get refuses a slot it would free, and names the server wrong. Load makes the window long.

## What Changes

- The scan of macOS reads the argv of a process again when the read failed and the scan read its working directory
  (a process of the user, so one in its exec), until it reads, the process is gone or another one has its pid, or the
  wait of the scan runs out (1 s for all of them). A process of another user, whose argv never reads, costs no wait.
- A test seam makes an argv read fail as one in an exec does.

Capabilities: `cli/lease`.
