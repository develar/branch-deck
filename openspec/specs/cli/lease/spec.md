---
name: brd lease
description: Requirements for brd lease, the pool of worktrees that agent sessions lease, one session per slot: get moves a free slot to the HEAD of the source, else takes over an idle lease whose work landed, else adds one and names where its commits land, pick lands them on the branch of the source, follow moves the lease onto its tip without landing, return frees it and applies the clean rules of .branchdeck.toml, status reads the state, adopt adds existing worktrees, clean applies the rules on demand, trim deletes the free slots past branchdeck.leaseMaxSlots of every pool of the machine with their Bazel output bases; below the minimum free space a get deletes the output bases of gone workspaces, prunes the stale build output of the leased slots and deletes the build output of the free slots of every pool by their clean rules, the ones returned longest ago first, and then free slots, keeping the one it reuses, disk reports what the pool of the repository holds on disk, or with --all every pool of the machine; the host slots are leases of the pool that a lend table lends to one run at a time, which the agent of brd-host drives in process.
style: plain-1
targets:
  - crates/bd-lease/src/lease_command.rs
  - crates/bd-cli/src/lib.rs
  - crates/bd-cli/src/lease_pick.rs
  - crates/bd-update/src/pick_command.rs
  - crates/update-core/src/pick.rs
  - crates/git-ops/src/pick.rs
  - crates/bd-cli/src/agent_help.rs
  - crates/domain-types/src/error.rs
  - crates/bd-cli/src/schema.rs
  - crates/lease-pool/src/lease.rs
  - crates/lease-pool/src/lease_at.rs
  - crates/lease-pool/src/slot_config.rs
  - crates/lease-pool/src/slot_choice.rs
  - crates/lease-pool/src/series.rs
  - crates/lease-pool/src/host_cancel.rs
  - crates/lease-pool/src/get_queue.rs
  - crates/lease-pool/src/landed_work.rs
  - crates/lease-pool/src/idle_changes.rs
  - crates/lease-pool/src/agent_workspace.rs
  - crates/bd-lease/src/workspace_command.rs
  - crates/git-ops/src/landed_pairing.rs
  - crates/git-ops/src/autosquash_targets.rs
  - crates/git-ops/src/object_texts.rs
  - crates/lease-pool/src/host_slots.rs
  - crates/lease-pool/src/host_refs.rs
  - crates/lease-pool/src/host_git.rs
  - crates/git-ops/src/host_objects.rs
  - crates/git-ops/src/deferred_maintenance.rs
  - crates/git-ops/src/worktree_snapshot.rs
  - crates/git-ops/src/host_client.rs
  - crates/lease-pool/src/state_file.rs
  - crates/lease-pool/src/lease_clean.rs
  - crates/lease-pool/src/trash_sweep.rs
  - crates/lease-pool/src/lease_notes.rs
  - crates/bd-lease/src/notes_command.rs
  - crates/lease-pool/src/check_record.rs
  - crates/git-ops/src/carried_check.rs
  - crates/lease-pool/src/clone_dir.rs
  - crates/git-ops/src/cloned_index.rs
  - crates/lease-pool/src/free_space.rs
  - crates/lease-pool/src/bazel_servers.rs
  - crates/lease-pool/src/output_bases.rs
  - crates/lease-pool/src/trim.rs
  - crates/lease-pool/src/shrink.rs
  - crates/bd-lease/src/trim_command.rs
  - crates/bd-lease/src/disk_command.rs
  - crates/pool-disk/src/lib.rs
  - crates/pool-disk/src/report.rs
  - crates/pool-disk/src/step.rs
  - crates/pool-disk/src/report_test.rs
  - crates/fs-walk/src/lib.rs
  - crates/fs-walk/src/changes.rs
  - crates/bd-core/src/error.rs
  - .branchdeck.toml
  - crates/sync-utils/src/process_scan.rs
  - crates/sync-utils/src/process_tree.rs
  - crates/sync-utils/src/size.rs
  - crates/history-rewrite/src/repository_lock.rs
  - crates/git-ops/src/lease_slot.rs
  - crates/git-executor/src/worktree_safety_test.rs
  - crates/git-ops/src/lfs.rs
---

# brd lease

Status: Implemented
Date: 2026-10-19

## Purpose

Agent sessions that share a checkout each work in a worktree of their own and land their commits with `brd lease pick`
([brd pick](../pick/spec.md)). `brd lease` keeps the pool of those worktrees. `brd lease get` leases a slot at the HEAD of
the source checkout: a free slot is moved there, so only the diff between the two commits is written, and a new slot
is added only when no slot is free and no idle lease, one whose holder process is gone, holds only landed work. Its
answer names where the commits of the lease land (`home`) and what the session runs (`next`), so an agent never works
out the landing itself. `brd lease pick` in the lease lands each commit on that
branch, onto its tip as it is then, and the lease follows. `brd lease return` frees the slot once its commits landed. The state in
`$GIT_COMMON_DIR/branch-deck/leases.json` is the authority. A free slot is pool property, and the next get replaces
its content, so no ancestry check decides whether a slot is free. How it works: "Lease" in
[Git Operations](../../../../docs/design/git-operations.md). Working beside other sessions: `brd help worktrees`
([Agent CLI](../agent-cli/spec.md)). Whether an agent leases at all, `branchdeck.agentLease`, says
[brd workspace](../workspace/spec.md), which it runs before its first edit.

## Goals

- A get in a repository of 1.4M files takes seconds when a slot is free: one `status` and a move of the slot by the
  diff, never a full checkout and never a scan of the other slots.
- A slot whose last commit a rewrite of master made unreachable is reused as any other free slot.
- `brd lease status` answers from the state in milliseconds: no `git status` of any slot.
- Concurrent gets never get the same slot and never wait for a `brd update`; a get that reuses a slot never waits for
  another's checkout, and a pool adds one slot at a time, so a burst of gets never clones a large checkout many times
  at once and a slot freed meanwhile wins over a new one; the gets that wait take their slots in the order they asked.
- A return never loses work silently: unlanded commits, local changes and a process of another session in the slot
  refuse it. Nothing that cannot hurt the slot refuses it: the session that returns it, git's background maintenance,
  the Bazel servers of the slot, which the return stops itself.
- A get never starts on a volume that the builds of the slot would fill (`branchdeck.leaseMinFree`), and a new slot
  never carries the build output of the checkout it was cloned from.
- A pool gives its space back: it grows while sessions need slots, and below the minimum free space it deletes the
  Bazel output bases outside its slots, then the build output that its free slots keep for leases that rarely come,
  the slot returned longest ago first, and only then free slots, never the next one it would lease: a warm slot is
  worth more than its bytes, and on 2026-11-18 a trim to `branchdeck.leaseMaxSlots` below the minimum deleted every
  free idea-1 slot under 12 leases, so each get cloned for 25 minutes. On 2026-11-02 the pools of this
  machine held 12 slots of idea-1, 11 of branch-deck and 6 of accio, all free; the output bases of the idea-1 slots
  took 380 GB and the `target/` dirs of the branch-deck slots 410 GB, and nothing ever deleted a slot.
- A session that died costs the pool no clone: its lease goes to the next get once every commit of it is on its home
  branch, and never while it holds work that branch lacks. Below the minimum free space a get returns such a lease
  itself. On 2026-10-29 a get cloned a 16 GB slot of idea-1 (its
  checkout alone took more than 15 minutes) while six slots had a lease of a dead holder, four of them with nothing
  unlanded. A session that died with only local changes costs the pool no slot either: once no changed path moved for
  twelve hours, its changes become patches in its notes and its slot goes to the next get. On 2026-11-25 two slots of
  idea-1 kept the probe changes of a gone research agent (41 paths and 2 paths, no commit) while gets cloned beside
  them.

## Non-goals

- A fetch: the slot moves to the HEAD of the source as it is.
- A reset of a returned slot to master: the next get moves it.
- A walk of the tree for `.worktreeinclude`: only literal paths and globs in one directory are seeded.
- The scan of the working directories on Windows: there the processes in a slot are reported as not checked, and a
  lease never waits for them; only the Bazel servers of a slot (by their output base) and the ancestors of brd (the
  holder of a lease, from a snapshot of the process list) are found there.

## Concepts

### Host slots

The slots that the agent of `brd-host` keeps for the runs of other machines (openspec/specs/cli/host/spec.md): it calls the
functions of `lease_pool::host_slots` in process on the host. A remote slot holds no state of its own, since the commit
comes from the client and the outputs go back to it, so a slot is lent to one run for the duration of that run only.

### Host objects

The git of the runs on the host goes through these functions too (`lease_pool::host_refs`, `git_ops::host_objects`),
so the agent starts no git of its own: which commits the host has, the packs of the clients, the refs that keep their
commits, and what a commit holds.

### Host runs

The files of a run: on the host the scans of the slot before and after its command, on the client (`brd-host run`,
`git_ops::host_client`) the commit the run ships, its pack and the apply of its changes. A commit of the files of a
worktree (`worktree_commit`) is what `git add --all` stages, on HEAD, as the requirements of Host runs below say. Its
author and committer stayed `bd-host <bd-host@bd-host.invalid>` through the rename to brd-host, so the same tree on the
same HEAD stays the same commit.

### Measurements

- On 2026-10-24 fourteen gets cloned the idea-1 checkout at once: several ran past the deadline of their caller, and
  the disk stalled for 1.5 h: the reason a pool adds one slot at a time under the clones lock.
- On 2026-11-02 each slot of idea-1 held 14 to 16 GB of its own worktree (`worktree_bytes`), the files its moves by
  the diff rewrote since the clone it came from.
- On 2026-11-03 each free slot of branch-deck held 50 to 59 GiB, mostly `target/`, and the volume had 227 GiB against
  a minimum of 200 GiB: the rules of a return keep the 8 newest units of every group, warm output that the next lease
  of a slot rarely reuses, as a get takes the slot returned last, and no trim deleted a slot of pools within their
  limit; `brd lease clean --free --keep 0 --age 1m` freed about 600 GiB: the reason a get below the minimum shrinks
  the free slots.
- On the user's Mac a report of `brd lease disk` from the file takes half a second, a walk of every slot with its
  worktree (32 slots, 12 of them of idea-1 with 1.4M files each, 860 GB) five minutes.
- On 2026-11-15 a report of every pool of the user's Mac ran more than 12 minutes and printed nothing: the reason the
  report measures the pool of its repository unless `--all` is given. A `--cached` report of branch-deck then took
  0.14 to 0.78 s with 1 pool and 3 git processes, against 0.54 to 1.07 s with 5 pools and 7 git processes.
- On 2026-11-25 the gets of the idea-1 pool waited for the clones lock in no order: a get that came 2 min later passed
  two gets that waited, and one get waited 56 min 34 s while three later gets added slots: the reason the gets that
  wait take their slots in the order they asked.
- On 2027-01-02 the fleet of accio on app30 had 361 leases in a day, 237 of them a later round of a series, and 10 of
  those got the slot of their series. Replayed over 37 slots: 11 with the slot returned last, 4 with the one returned
  longest ago, 70 when a round takes the slot of its series and every other get the one returned last, 190 when the
  others take the one returned longest ago; over 26 slots, all leased at the peak, 129. So both halves of the rule are
  needed. The replay used each of the 37 slots, the order of the returns 33: more slots stay warm, and hold more disk.

## Requirements

### Requirement: Get: The answer names the home of the lease and the next commands

The answer of a get MUST name where the commits of the lease land, `home`: `checkout` (the source checkout, its top
level) and `branch` (the branch it had checked out, `null` for a detached HEAD), its `notes` ("Notes" below), and
`next`, what the session runs in order.

#### Scenario: A lease with a home branch
- **WHEN** a get leases a slot from a checkout with a branch checked out
- **THEN** `next` is `brd -C <path> lease pick` after each commit that builds and passes its tests, then
  `brd -C <path> lease pick --return` once the task is done, then `brd lease notes --lease-id <id>`, which finds the
  notes of the lease after the return
  [@test] crates/bd-lease/src/lease_pick_test.rs (`the_get_names_the_home_of_the_lease_and_the_commands_of_the_session`)

#### Scenario: No branch in home
- **WHEN** `home` has no branch
- **THEN** there is nothing to pick onto, and `next` is `brd lease return --lease-id <id>` and the notes command
  [@test] crates/bd-lease/src/lease_pick_test.rs (`the_get_names_the_home_of_the_lease_and_the_commands_of_the_session`)

### Requirement: Get: A get leases a free slot at the HEAD of the source

`brd lease get` MUST lease a free slot of the pool of this repository, moved to the exact HEAD commit of `-C` (or the
current directory), detached, and print `path`, `lease_id` (a UUID), `holder` (`--holder`, default `agent-<uuid>`),
`slot` (the worktree id), `source_head`, `leased_at`, `reused`, `seeded` and `processes_checked`.

#### Scenario: A get of a free slot
- **GIVEN** a free slot in the pool of this repository
- **WHEN** `brd lease get` runs
- **THEN** the slot is leased, detached at the exact HEAD commit of `-C` (or the current directory)
- **AND** the answer prints the fields of the lease

### Requirement: Get: A slot whose commit master no longer holds is reused

A slot whose commit master no longer holds, after a rewrite of master, MUST be reused like any free slot.

#### Scenario: Master was rewritten past the commit of a free slot
- **GIVEN** a free slot whose commit master no longer holds, after a rewrite of master
- **WHEN** a get runs
- **THEN** it reuses that slot like any free slot
  [@test] crates/bd-lease/src/lease_test.rs (`a_free_slot_is_reused_after_master_was_rewritten_past_its_commit`)

### Requirement: Get: A get below the minimum free space refuses before it reserves

With a minimum free space, `--min-free <size>` or else `branchdeck.leaseMinFree` of the git config, a get MUST refuse
before it reserves anything when the volume of the pool has less free space (`f_bavail` of `statfs`):
`low_disk_space` (exit 4), the message naming the free space and the minimum in GiB, the free slots and the leases
whose holder process is gone.

#### Scenario: The volume has less free space than the minimum
- **GIVEN** a minimum free space of `--min-free <size>` or of `branchdeck.leaseMinFree`
- **WHEN** a get finds less free space on the volume of the pool (`f_bavail` of `statfs`)
- **THEN** it refuses with `low_disk_space` (exit 4) before it reserves anything
- **AND** the message names the free space and the minimum in GiB, the free slots and the leases whose holder process
  is gone
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_below_the_minimum_free_space_refuses_and_names_it`)

### Requirement: Get: The minimum free space is a size of the git config of the machine

The minimum MUST be a number and a binary unit, `200G` or `200GiB`, K to P, as `df -h` counts; `0` and no setting
check nothing. A size that does not parse MUST be `invalid_arguments`. The minimum is the machine's, so it MUST be git
config, never `.branchdeck.toml`.

#### Scenario: A size is a number and a binary unit
- **WHEN** the minimum is `200G` or `200GiB`, K to P
- **THEN** it counts as `df -h` counts
  [@test] crates/sync-utils/src/size_test.rs (`a_size_is_a_number_and_a_binary_unit`)

#### Scenario: No minimum
- **WHEN** the minimum is `0` or there is no setting
- **THEN** the get checks nothing

#### Scenario: A size that does not parse
- **WHEN** `--min-free` or `branchdeck.leaseMinFree` does not parse
- **THEN** the get fails with `invalid_arguments`

### Requirement: Get: A get may place the slot at a revision, fetched first

`--at <rev>`, else `branchdeck.leaseAt` of the git config, MUST place the slot at the commit `<rev>` names in the
source instead of its HEAD, and `source_head` of the output MUST be that commit. A rev that names a remote-tracking ref
MUST be fetched first, before any lock of the pool; `--at HEAD` MUST skip the fetch and the setting.

#### Scenario: A remote-tracking ref is fetched and the slot placed at its tip
- **GIVEN** a checkout behind `origin/master`, whose remote has a newer commit
- **WHEN** `brd lease get --at origin/master` runs
- **THEN** `origin/master` is fetched and the slot is at its new tip, which `source_head` names
- **AND** the HEAD of the checkout does not move
  [@test] crates/bd-lease/src/lease_at_test.rs (`a_get_at_a_remote_tracking_ref_fetches_it_and_places_the_slot_at_its_tip`)

#### Scenario: The setting is the default and HEAD ignores it
- **GIVEN** `branchdeck.leaseAt` is `origin/master`
- **WHEN** a get runs without `--at`, and another with `--at HEAD`
- **THEN** the first places the slot at the tip of `origin/master`, the second at the HEAD of the checkout
  [@test] crates/bd-lease/src/lease_at_test.rs (`a_get_reads_branchdeck_lease_at_and_at_head_ignores_it`)

#### Scenario: `origin/HEAD` and a remote with a slash
- **WHEN** `--at` is `origin/HEAD`, or names a branch of a remote whose name has a `/`
- **THEN** the branch behind it is fetched and the slot placed at its tip
  [@test] crates/bd-lease/src/lease_at_test.rs (`a_get_at_the_head_of_a_remote_or_a_remote_with_a_slash_fetches_its_branch`)

#### Scenario: The work above the fetched tip
- **GIVEN** a lease placed at a fetched tip, which its home branch lacks
- **WHEN** the holder commits and returns
- **THEN** the return refuses with that commit alone, never with the commits of the tip
- **AND** an idle lease with no commit of its own is taken over as landed
  [@test] crates/bd-lease/src/lease_at_test.rs (`a_return_and_a_takeover_count_only_the_work_above_the_fetched_tip`)

#### Scenario: The first pick above a newer baseline
- **GIVEN** a lease at a fetched tip that its home branch, which has an upstream, lacks
- **WHEN** the holder runs `brd lease pick` before `brd update` ran in the home checkout
- **THEN** it refuses with `source_on_newer_baseline`, naming `brd update`
  [@test] crates/bd-lease/src/lease_at_test.rs (`a_pick_of_a_lease_at_a_newer_baseline_than_its_home_branch_asks_for_an_update_first`)

#### Scenario: The processes of the placement
- **WHEN** a get places the slot at a remote-tracking ref
- **THEN** it runs one `fetch` of that branch, one `remote` and two `rev-parse` more than a plain get
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_at_a_remote_tracking_ref`)

### Requirement: Get: A get at a revision that cannot be placed leases nothing

A rev that names no commit MUST refuse the get as `invalid_arguments`, and a fetch that fails MUST refuse it as
`git_error` naming `--at HEAD`; the slot MUST NOT be placed at a stale copy, and no slot is leased.

#### Scenario: A rev that cannot be placed
- **WHEN** `--at` names no commit, or its remote cannot be fetched
- **THEN** the get refuses with `invalid_arguments`, or `git_error` naming `--at HEAD`, and leases no slot
  [@test] crates/bd-lease/src/lease_at_test.rs (`a_get_at_a_rev_that_cannot_be_placed_refuses_and_leases_nothing`)

### Requirement: Get: A host slot ignores branchdeck.leaseAt

A host slot of `brd-host` MUST be placed at the HEAD of the checkout and fetch nothing, whatever `branchdeck.leaseAt` says.

#### Scenario: A fill with the setting
- **GIVEN** `branchdeck.leaseAt` is `origin/master`, whose tip is newer than the checkout's HEAD
- **WHEN** the host slots are filled
- **THEN** the slot is at the HEAD of the checkout and `origin/master` is not fetched
  [@test] crates/bd-lease/src/lease_at_test.rs (`a_host_slot_ignores_branchdeck_lease_at`)

### Requirement: Get: A get in a lease takes the home of that lease

A get that runs in a lease whose HEAD is detached MUST give the new lease the home of the first one, its checkout and its
branch. It MUST NOT when the commit of the new lease holds a commit of the first that is not on the home branch: a pick
would land the work of the other session. The new lease then has no home, and `no_home_branch` MUST name the commands
that land the first lease, then this one.

#### Scenario: Nothing of the first lease is in the new one
- **GIVEN** a lease without commits of its own, or with some and a get with `--at master`
- **WHEN** `brd lease get` runs in it
- **THEN** `home` is the one of the first lease, and `brd lease follow` and `brd lease pick --return` work in the new one
- **AND** the commits of the first lease stay there
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_of_a_lease_lands_on_the_home_branch_of_the_first`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_in_a_lease`)

#### Scenario: The new lease holds unlanded commits of the first
- **WHEN** a lease has commits that have not landed, and `brd lease get` runs in it
- **THEN** `home.branch` of the new one is null, and its follow and its pick are `no_home_branch`
- **AND** the two commands of the message land the commits of both
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_of_the_unlanded_commits_of_a_lease_has_no_home_and_says_what_lands_it`)

### Requirement: Get: A successful get prints the free space

A successful get MUST print `free_bytes`; where the system does not tell it (Windows) nothing is checked.

#### Scenario: The free space of a successful get
- **WHEN** a get succeeds
- **THEN** its answer prints `free_bytes`

#### Scenario: A system that does not tell the free space
- **WHEN** the system does not tell the free space (Windows)
- **THEN** nothing is checked

### Requirement: Get: A get that adds a slot checks the minimum again under the clones lock

A get that adds a slot MUST check again under the clones lock (below), before its reserve there, so a queue of gets
never adds slots past the minimum.

#### Scenario: A get that waited for the clones lock
- **WHEN** a get waited for the clones lock to add a slot
- **THEN** it reads `branchdeck.leaseMinFree` again
- **AND** below the minimum it releases the lock for the trash, the trim, the shrink and the eviction below, takes its
  turn again after each, and still below the minimum after them it refuses with nothing reserved
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_get_that_waited_for_the_clones_lock_checks_the_minimum_free_space_under_it`)

### Requirement: Get: A free slot is a linked worktree no other session works in

A free slot MUST be a linked worktree of the same git common dir whose directory exists, and no process of another
session may work in it; a busy free slot MUST be skipped (`skipped`, `reason: "busy"`, `processes` [{`pid`, `command`,
`argv`, `kind`, `workspace`?}]). A get SHALL allow the source to be itself a leased slot.

#### Scenario: A process of another session works in a free slot
- **GIVEN** a process of another session works in a free slot
- **WHEN** a get runs
- **THEN** it skips the slot as busy and names the processes
  [@test] crates/bd-lease/src/lease_test.rs (`a_busy_free_slot_is_skipped`)

#### Scenario: Only a linked worktree of this repository is a slot
- **WHEN** a worktree is not a linked worktree of the same git common dir, or its directory does not exist
- **THEN** it is no free slot
  [@test] crates/bd-lease/src/lease_test.rs (`adopt_adds_clean_linked_worktrees_and_refuses_the_rest`)

### Requirement: Get: A get stops the Bazel servers of a free slot it reserved

A get MUST stop the Bazel servers of a free slot it reserved (`--workspace_directory` in the slot, wherever their
working directory is) with SIGTERM, wait up to 30 s, name them in `stopped_servers` and lease the slot: the slot is
the pool's, a server serves only it, and a `--watchfs` server could miss the events of the checkout and build stale.

#### Scenario: A Bazel server of the slot exits
- **GIVEN** a Bazel server whose `--workspace_directory` is in a free slot the get reserved
- **WHEN** the get runs
- **THEN** it stops the server with SIGTERM, names it in `stopped_servers` and leases the slot
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_stops_the_bazel_server_of_a_free_slot_and_leases_it`)

#### Scenario: A server that does not exit
- **WHEN** a server does not exit within 30 s
- **THEN** the get gives the slot back free and skips it as busy

#### Scenario: Windows
- **WHEN** the get runs on Windows
- **THEN** it finds and stops the servers by their output base, as the return does ([Return](#return))

### Requirement: Get: A get records the process it runs for

A get MUST record the process it runs for, the nearest ancestor that is no shell or wrapper (the coding agent, the
terminal), with its start time (`holder_pid`, `holder_started`): the `pid` of a lease is of the get, which exits at
once. On Windows the ancestors MUST come from one snapshot of the process list (the pid, the parent and the exe of
each), a parent that started after its child or a shell whose parent is gone ending the chain.

#### Scenario: The holder of a lease
- **WHEN** a get records its lease
- **THEN** the lease names the nearest ancestor that is no shell or wrapper with its start time
- **AND** the status tells whether that holder is alive
  [@test] crates/bd-lease/src/lease_test.rs (`the_status_tells_whether_the_holder_of_a_lease_is_alive`)

#### Scenario: On Windows
- **WHEN** a get runs on Windows, under a `bash` or a `cmd` of the agent
- **THEN** the lease names the agent, read from the snapshot of the process list
- **AND** a parent pid that a younger process got since ends the chain there, as does a shell or wrapper whose parent
  is gone (a bash script of Git for Windows), and a process whose start the system won't tell (a service of another
  user) is no holder
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_chain_skips_the_runners_of_windows_and_ends_at_a_younger_parent_or_a_runner_whose_parent_is_gone`)
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_ancestors_of_this_process_are_read_on_every_platform`)

### Requirement: Get: A gone holder alone frees no lease

A gone holder alone MUST free no lease: its slot may hold unlanded work, and a resumed session runs as another
process, which becomes the holder once it runs brd in the slot. A get that adds a new slot MUST name the `ready` leases
whose holder process is gone (`idle_leases`, each with its `lease_id` and `idle`), and so MUST `low_disk_space`.

#### Scenario: A get adds a slot beside a lease whose holder is gone
- **GIVEN** a `ready` lease whose holder process is gone
- **WHEN** a get adds a new slot, or refuses with `low_disk_space`
- **THEN** the lease stays and the answer names it in `idle_leases`
  [@test] crates/bd-lease/src/lease_test.rs (`the_status_tells_whether_the_holder_of_a_lease_is_alive`)

#### Scenario: A resumed session
- **WHEN** a resumed session of the lease runs `brd workspace` or a command that writes in the slot
- **THEN** it becomes the holder, and the lease is no longer idle
  [@test] crates/bd-lease/src/lease_test.rs (`brd_workspace_and_a_write_in_the_slot_rebind_the_holder_and_a_read_does_not`)

### Requirement: Get: A session that runs brd in its slot becomes the holder of its lease

`brd workspace` and a write of the worktree or the branch of a slot, run inside it, MUST make the session of brd
(`holder_pid`, `holder_started`) the holder of a `ready` lease of an agent whose holder is gone, by a compare-and-swap
under the pool lock, unless a get takes it over, the slot has a `reclaimed` record, or a process between the session
and brd leads its session with a controlling terminal. A read and a command of the pool MUST change no holder.

#### Scenario: A resumed session in its slot
- **GIVEN** a lease whose holder is gone
- **WHEN** its resumed session runs brd in the slot or below it, a shell between them that leads no session, with the
  terminal of the session or none, and the session itself with one or not (an agent with a TUI in a tab of a terminal)
- **THEN** the session is the holder, `holder_alive` is true, and the lease is no longer idle
- **AND** a get passes over the lease and takes over another idle one
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_in_its_slot_becomes_the_holder_of_a_lease_whose_holder_is_gone`, `brd_workspace_and_a_write_in_the_slot_rebind_the_holder_and_a_read_does_not`, `a_get_passes_over_a_rebound_lease_and_takes_over_an_idle_one`)

#### Scenario: A live holder costs one read
- **WHEN** the holder of the lease of the slot lives
- **THEN** brd reads the state once, with no list of the processes and no pool lock
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_in_its_slot_becomes_the_holder_of_a_lease_whose_holder_is_gone`)

#### Scenario: A shell that owns a terminal
- **WHEN** a shell that leads its session with a controlling terminal (a tab of a terminal, a pane of tmux, the
  terminal of an IDE) runs brd below the session, or no session is below the init process
- **THEN** the holder stays as it was
  [@test] crates/bd-lease/src/lease_test.rs (`a_shell_that_owns_a_terminal_between_the_session_and_brd_rebinds_nothing`)
  [@test] crates/sync-utils/src/process_scan_test.rs (`a_process_leads_its_session_only_when_it_started_it`)

#### Scenario: A coordinator, a takeover and a host slot
- **WHEN** brd runs outside the slot with `-C` into it, a get takes the lease over, before the read of brd or between
  its read and its write, the slot has the `reclaimed` record of a takeover, or the lease is of a host slot
- **THEN** the holder stays as it was
  [@test] crates/bd-lease/src/lease_test.rs (`a_brd_outside_the_slot_a_takeover_a_reclaimed_slot_and_a_host_slot_rebind_nothing`, `brd_workspace_and_a_write_in_the_slot_rebind_the_holder_and_a_read_does_not`, `a_command_of_the_pool_and_a_write_from_outside_rebind_nothing`)

#### Scenario: A command of the pool
- **WHEN** a get, a reclaim, a clean, a trim, an adopt or a return by `--lease-id` or `--holder` runs in the slot
- **THEN** the holder stays as it was, and `brd lease reclaim --idle` treats the lease as idle
  [@test] crates/bd-lease/src/lease_test.rs (`a_command_of_the_pool_and_a_write_from_outside_rebind_nothing`)

#### Scenario: A rebind that fails
- **WHEN** the state of the pool cannot be written
- **THEN** the command goes on, and the holder stays as it was
  [@test] crates/bd-lease/src/lease_test.rs (`a_failed_rebind_fails_no_command`)

#### Scenario: A read
- **WHEN** a read runs in the slot (`brd lease status`)
- **THEN** the holder stays as it was
  [@test] crates/bd-lease/src/lease_test.rs (`brd_workspace_and_a_write_in_the_slot_rebind_the_holder_and_a_read_does_not`)

#### Scenario: The known limits
- **GIVEN** a lease that a get got by a takeover, whose slot keeps the `reclaimed` record, or a session that runs brd
  only through `-C` from outside the slot
- **WHEN** its holder is gone and the session runs brd again
- **THEN** the session never becomes the holder, and the lease stays idle
- **AND** on Windows, where the scan tells no terminal, a shell of a person in the slot rebinds as a coding agent does
- **AND** a wrapper that a person types in a terminal (`just`, `pnpm`, `cargo run`) is the session and becomes the
  holder for a moment, until it exits
- **AND** a harness that runs each command in a pseudo terminal of its own, whose shell leads that session, is not
  rebound

### Requirement: Get: A get takes over an idle lease before it adds a slot

After the free slots, before it adds a slot, a get MUST take over an idle lease, the oldest first: `ready`, its holder
process gone, no host slot, a linked worktree of this repository, no process in it but its Bazel servers, and quiet
for an hour, its get and the last move of its HEAD (the last entry of the slot's
`logs/HEAD`).

#### Scenario: An idle lease whose work landed
- **GIVEN** no free slot and an idle lease, quiet for an hour, whose commits landed
- **WHEN** a get runs
- **THEN** it takes the idle lease over instead of adding a slot
  [@test] crates/bd-lease/src/takeover_test.rs (`a_get_takes_over_an_idle_lease_whose_commits_landed`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_that_takes_over_an_idle_lease`)

#### Scenario: A holder recorded as a wrapper that exits at once
- **GIVEN** a holder recorded as a wrapper that exits at once (`cargo run`)
- **WHEN** a get runs within the hour of the get of that lease or of the last move of its HEAD
- **THEN** it does not take it over, since the agent of the lease just began it
  [@test] crates/bd-lease/src/lease_test.rs (`the_status_tells_whether_the_holder_of_a_lease_is_alive`)

#### Scenario: A `git gc` after the last move of the HEAD of an idle lease
- **GIVEN** an idle lease, quiet for an hour, whose commits landed, and a `git gc` that wrote its reflog again just now
- **WHEN** a get runs
- **THEN** it takes the idle lease over, since the last entry of the reflog is older than an hour
  [@test] crates/bd-lease/src/takeover_test.rs (`a_reflog_that_git_gc_wrote_again_does_not_keep_an_idle_lease_from_a_get`)

### Requirement: Get: A get takes over only a lease whose work is on its home branch

A get MUST take the lease over only when every commit of the lease that its home branch lacks (`HEAD
^refs/heads/<home> ^<leased commit>`, whatever other branch, its own `-b` one too, holds it) is proven on that branch
by the landed rule of the return ([Return](#return)), the slot has no local changes but quiet ones that the get
preserved, no git operation in progress and no open resolve session. A lease without a home branch MUST be taken over
only without commits of its own.

#### Scenario: Commits landed, one with a conflict resolution
- **WHEN** every commit the home branch lacks is proven on it by the landed rule of the return
- **THEN** the get takes the lease over
  [@test] crates/bd-lease/src/takeover_test.rs (`a_get_takes_over_an_idle_lease_whose_commits_landed`, `a_get_takes_over_an_idle_lease_whose_commit_landed_with_a_conflict_resolution`)

#### Scenario: An idle lease on its own branch
- **GIVEN** the commits of the lease are held by its own `-b` branch
- **WHEN** a get checks it
- **THEN** it takes it over only when home has its commits
  [@test] crates/bd-lease/src/takeover_test.rs (`an_idle_lease_on_its_own_branch_is_taken_over_only_when_home_has_its_commits`)

#### Scenario: A git operation in progress
- **WHEN** the git dir of the slot holds `rebase-merge`, `rebase-apply`, `MERGE_HEAD`, `CHERRY_PICK_HEAD`,
  `REVERT_HEAD`, `sequencer` or `BISECT_LOG`, or the slot has local changes that are not preserved or an open resolve
  session
- **THEN** the get does not take the lease over

#### Scenario: A lease without a home branch
- **GIVEN** a lease without a home branch
- **WHEN** a get checks it
- **THEN** it takes it over only without commits of its own

### Requirement: Get: The answer of a takeover names the lease it took over

The answer of a takeover MUST name the lease it took over (`took_over`: `lease_id`, `holder`, `leased_at`, its
`branch`, which stays, and `landed`, each commit with its proof) and the slot MUST keep its record (`reclaimed` of
`brd lease status`) until the next get of the free slot.

#### Scenario: The answer and the record of a takeover
- **WHEN** a get takes over an idle lease
- **THEN** its answer names it in `took_over` with the proof of each commit in `landed`, and its branch stays
- **AND** `brd lease status` shows the record as `reclaimed` until the next get of the free slot
  [@test] crates/bd-lease/src/takeover_test.rs (`a_get_takes_over_an_idle_lease_whose_commits_landed`)

### Requirement: Get: A takeover is a return of the old lease by the pool

The takeover MUST be a return of the old lease by the pool: the runs of brd-host that it leaves cancelled, its seeded
paths removed, HEAD detached, the clean rules of the source applied into the trash, which the get leaves for the next
return or clean to delete (the trash of a run that is gone), then the move of a reused slot.

#### Scenario: The slot of a takeover
- **WHEN** a get takes over an idle lease
- **THEN** the runs of brd-host of the slot without an end are cancelled, the seeded paths are removed, HEAD is
  detached and the clean rules of the source go into the trash
- **AND** the get leaves the trash for the next return or clean and moves the slot as a reused one
  [@test] crates/bd-lease/src/lease_host_runs_test.rs (`a_takeover_and_a_reclaim_cancel_the_runs_that_the_old_lease_leaves`)

### Requirement: Get: An idle lease with work its home branch lacks is never taken over

An idle lease with work its home branch lacks MUST NOT be taken over: commits, a git operation, or local changes that
are not quiet or that a patch can't carry. The get skips it (`skipped`, `reason: "idle_with_work"`, `idle` with its
`commits`, `paths` or `operation`, and for local changes `quiet_at` or `not_preserved`), records the check in the lease
(`idle_check`) and adds a slot, and `brd lease status` shows it as `idle_with_work`.

#### Scenario: An idle lease with unlanded work
- **GIVEN** an idle lease with commits its home branch lacks, fresh local changes or a git operation in progress
- **WHEN** a get runs
- **THEN** it skips the lease, records `idle_check` and adds a slot
- **AND** `brd lease status` shows it as `idle_with_work`
  [@test] crates/bd-lease/src/takeover_test.rs (`an_idle_lease_with_unlanded_work_is_kept_and_named`)

### Requirement: Get: The quiet local changes of an idle lease are preserved in its notes

A get and `brd lease reclaim` MUST preserve the local changes of an idle lease as patches in its notes and take its
slot when the changes are its only work (every commit landed, no git operation, no resolve session) and quiet. A get
MUST give the clones lock up before the preserve and keep its place in the queue. Each answer that names the lease MUST
name the patches and when the notes expire (`preserved`), and so MUST the message of `lease_reclaimed`.

#### Scenario: Quiet local changes are the only work
- **GIVEN** an idle lease whose commits landed, with a staged, an unstaged and an untracked change, a deletion, a
  binary file, a path with a space and other than ASCII, a link and a mode, all quiet
- **WHEN** a get runs
- **THEN** it takes the lease over, and `took_over.preserved` names the directory, the base commit, the number of the
  changes and `staged`
- **AND** the slot is clean at the HEAD of the source, and the record of the slot and of the notes names the patches
- **AND** `changes.patch` on its base gives the whole tree of the files of the slot before, and `staged.patch` the
  tree of its index
  [@test] crates/bd-lease/src/preserve_test.rs (`a_get_preserves_the_quiet_local_changes_of_an_idle_lease_and_takes_its_slot`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_that_preserves_the_quiet_changes_of_an_idle_lease`)

#### Scenario: The patch on a fresh checkout
- **WHEN** `git apply` of `changes.patch` runs in a fresh checkout of its base commit
- **THEN** every file there is the file of the slot before, byte for byte, with its mode and its links, the untracked
  files too
  [@test] crates/bd-lease/src/preserve_test.rs (`the_patch_applied_to_a_fresh_checkout_of_its_base_gives_every_file_of_the_slot`)

#### Scenario: The known limits
- **GIVEN** an idle lease with quiet local changes
- **THEN** the patches hold no ignored file; the discard keeps the ignored files, as a return does, and the clean rules
  of the source apply to them
- **AND** a file that only `info/exclude` or `core.excludesFile` ignores is in no patch either, and a change of those
  files is no change that a check sees
- **AND** a slot with a `reclaimed` record, whose resumed session never becomes the holder, is preserved too: the quiet
  time without a change, no process in the slot and the patches in the notes stand for that session

### Requirement: Get: Local changes are quiet once no changed path moved for the quiet time

The local changes of an idle lease MUST be quiet once no changed path moved for `branchdeck.leaseIdleChangesAfter` (git
config, `12h` by default, `0` never, `0s` at once): the later of the mtime and the ctime of each path, a link not
followed, of a deleted one the nearest directory above it that exists, each untracked file listed by itself
(`--untracked-files=all`). A lease whose changes are not quiet MUST name when they are (`quiet_at`).

#### Scenario: Fresh changes, a commit beside them, the preserve off
- **WHEN** a changed path was touched within the quiet time, the lease has a commit its home branch lacks, or the
  key is `0`
- **THEN** the lease stays `idle_with_work`; fresh changes name when they are quiet (`quiet_at`)
  [@test] crates/bd-lease/src/preserve_test.rs (`the_local_changes_of_an_idle_lease_stay_while_fresh_beside_a_commit_or_with_the_preserve_off`)
  [@test] crates/lease-pool/src/idle_changes_test.rs (`the_quiet_time_and_the_bound_of_a_preserve_come_from_the_config`, `the_latest_change_of_a_path_is_its_ctime_too_and_of_a_deleted_one_its_nearest_directory`)

### Requirement: Get: Local changes that a patch can't carry stay in the slot

Quiet local changes MUST stay in the slot, the lease `idle_with_work` with why (`not_preserved`), for an unmerged entry,
a gitlink or a nested repository, a changed `.gitignore`, a deletion or a type change that something else stands in
for, a `filter` attribute, an index entry with assume-unchanged or skip-worktree, a lease without notes, or changed
files past `branchdeck.leasePreserveMax` (`64M`), told before `add --all` writes their objects.

#### Scenario: Changes that a patch can't carry
- **WHEN** the quiet changes hold an unmerged entry, a staged gitlink, a nested repository, a path with a filter or an
  entry with skip-worktree, or the lease has no notes
- **THEN** the lease stays `idle_with_work` with `not_preserved`, and the slot keeps its changes
  [@test] crates/bd-lease/src/preserve_test.rs (`quiet_local_changes_that_a_patch_cannot_carry_keep_the_lease`)

#### Scenario: Changes of the ignore rules and a file that leaves the index
- **WHEN** a tracked `.gitignore` gains a rule for a new file, an untracked `.gitignore` ignores a file beside it, or a
  file left the index by `git rm --cached` and stays, edited, ignored by `info/exclude`
- **THEN** the lease stays with `not_preserved`, and the file stays as it was: the discard would delete or overwrite
  it, and no patch holds it
  [@test] crates/bd-lease/src/preserve_test.rs (`a_changed_tracked_gitignore_keeps_the_lease_and_the_file_it_ignores`, `an_untracked_gitignore_keeps_the_lease_and_the_file_it_ignores`, `a_staged_deletion_of_a_file_that_stays_keeps_the_lease_and_the_file`)

#### Scenario: A deleted path that something else stands in for
- **WHEN** a deletion or a type change (`D` or `T` in either column) has its path in another form on disk, or under a
  parent that is no directory now: a directory with an ignored file in place of a tracked file, an ignored file in
  place of a tracked directory
- **THEN** the lease stays with `not_preserved`, and what stands there stays
  [@test] crates/bd-lease/src/preserve_test.rs (`a_deleted_path_that_an_ignored_file_or_directory_stands_in_for_keeps_the_lease`)

#### Scenario: Changed files past the bound
- **WHEN** the changed files have more bytes than `branchdeck.leasePreserveMax`
- **THEN** the lease stays with `not_preserved`, which names the largest file, and no object of them is written
  [@test] crates/bd-lease/src/preserve_test.rs (`changes_past_the_bound_keep_the_lease_before_any_object_is_written`)

### Requirement: Get: The patches of local changes carry the files and the index

The patches MUST be `changes.patch`, the tree of HEAD to the tree of `add --all` (`core.safecrlf=true`) on a copy of the
index of the slot, and `staged.patch`, the tree of HEAD to the tree of that index where it is neither, in `.branch-deck-preserved/`
of the notes of the lease, found by its id. The proof of each MUST be an `apply --cached` on a new index of HEAD that
gives its tree. Every git of a private index MUST run with `core.splitIndex=false`.

#### Scenario: A split index and a staged version
- **GIVEN** a slot with a split index, a file whose index holds another version than the file, and an untracked file
- **WHEN** its changes are preserved
- **THEN** `changes.patch` carries the file and the untracked file, `staged.patch` the version of the index, and the
  index of the slot and its git dir stay as they were
- **AND** patches past the bound write no file
  [@test] crates/git-ops/src/lease_slot_test.rs (`the_patches_of_a_slot_carry_its_files_and_its_index_and_leave_its_split_index_as_it_was`)

### Requirement: Get: A preserve stops at a change and marks the slot dirty before the discard

Until its commit point a preserve MUST change no file and no index entry of the slot, and stop when a `status` after
the patches finds a path, its stat or the slot moved, or a process of another session works in the slot. The record of
the notes MUST come before the commit point, a compare-and-swap that names the patches in the record of the slot and
marks it dirty; an outcome that keeps the lease MUST leave no patch and no record. Then the discard, and the lease MUST
never come back.

#### Scenario: An edit while the patches are written
- **WHEN** a changed file is edited between the first `status` and the second
- **THEN** the get keeps the lease and adds a slot, the reclaim names it `failed`, and the files stay
  [@test] crates/bd-lease/src/preserve_test.rs (`an_edit_while_the_changes_are_preserved_keeps_the_lease_and_its_files`)

#### Scenario: A process in the slot at the commit point
- **WHEN** a process of another session works in the slot after the patches
- **THEN** the get keeps the lease and adds a slot, and no patch and no record stay
- **AND** the check records the failure (`preserve_error`), and the gets of the next hour try no preserve again
  [@test] crates/bd-lease/src/preserve_test.rs (`a_process_in_the_slot_at_the_commit_point_keeps_the_lease_and_the_next_get_waits`)

#### Scenario: A discard that fails after the commit point
- **WHEN** the discard of a get or of a reclaim fails, as a process killed there leaves it
- **THEN** the slot is free and dirty, its record and the notes name the patches, the files stay
- **AND** the next get passes over the slot as dirty without a `status`
  [@test] crates/bd-lease/src/preserve_test.rs (`a_discard_that_fails_after_the_commit_point_leaves_a_dirty_slot_and_the_patches`)

### Requirement: Get: A kept idle lease is checked again only when its verdict moved

A later get MUST check a kept idle lease again only when what its verdict rests on moved: the slot (`HEAD`, the
length and mtime of its reflog), for commits the home tip too, for local changes the stat of their first 8 paths
(of a refusing path alone), their `quiet_at` and the preserve keys; else it costs one `rev-parse`. One get MUST check at most two idle
leases in full for its takeover and two for its reclaim below the minimum, the ones checked longest ago first; the
keeper checks every one.

#### Scenario: Neither the slot nor home moved
- **WHEN** a later get finds the slot and the home tip as the check found them
- **THEN** it keeps the verdict for one `rev-parse`
  [@test] crates/bd-lease/src/takeover_test.rs (`a_kept_idle_lease_is_checked_again_only_when_its_slot_or_home_moved`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_that_passes_over_an_idle_lease_it_checked`)

#### Scenario: Local changes restored by hand
- **GIVEN** an idle lease whose fresh local changes a get found
- **WHEN** they are restored by hand, which moves the stat of their paths but not the slot, and a get runs
- **THEN** it checks the lease again and takes it over
  [@test] crates/bd-lease/src/preserve_test.rs (`local_changes_restored_by_hand_are_checked_again_and_the_slot_is_taken_over`)

#### Scenario: The path that refuses is fixed, or the keys change
- **GIVEN** an idle lease whose quiet changes a path refuses past the first 8 changes, or that a get kept with the key
  at `0`
- **WHEN** that path is fixed by hand, or the key turns on, and a get runs
- **THEN** it checks the lease again and takes it over
  [@test] crates/bd-lease/src/preserve_test.rs (`the_fix_of_the_path_that_refuses_ends_the_verdict_past_the_first_eight_changes`, `the_local_changes_of_an_idle_lease_stay_while_fresh_beside_a_commit_or_with_the_preserve_off`)

#### Scenario: A refusal of the index is lifted
- **GIVEN** an idle lease whose quiet changes an index entry with skip-worktree refuses
- **WHEN** the bit is lifted, which writes the index and moves no file, and a get runs
- **THEN** it checks the lease again, as the proof of a refusal holds the stat of the index, and takes it over
  [@test] crates/bd-lease/src/preserve_test.rs (`a_refusal_of_the_index_ends_with_a_write_of_the_index`)

#### Scenario: Many idle leases
- **WHEN** a get finds more than two idle leases to check
- **THEN** it checks at most two of them in full

#### Scenario: The reclaim below the minimum
- **GIVEN** an idle lease whose work a get before found
- **WHEN** a later get below the minimum free space reclaims, and neither the slot nor home moved
- **THEN** it keeps the verdict for one `rev-parse`
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_below_the_minimum_passes_over_an_idle_lease_it_checked`)

#### Scenario: Many idle leases below the minimum
- **WHEN** a get below the minimum free space finds more than two idle leases whose verdict moved
- **THEN** it checks two of them in full, the ones checked longest ago first, and a later get checks the rest
  [@test] crates/bd-lease/src/takeover_test.rs (`a_get_below_the_minimum_checks_two_idle_leases_in_full_and_the_next_get_the_rest`)

### Requirement: Get: A failed reclaim waits an hour

A reclaim that fails after the check in full (the check fails, the lease changed, a Bazel server does not exit, the
return fails) MUST record its time in the lease (`reclaim_failed_at`), which counts as a check for the order of the
reclaim of a get. The reclaim of a get MUST pass over the lease for an hour after it; the keeper and `brd lease
reclaim` try it each time.

#### Scenario: A reclaim below the minimum that failed
- **GIVEN** two idle leases whose work landed but whose return fails, and an idle lease with work
- **WHEN** a get below the minimum free space checks the two in full and their returns fail
- **THEN** it records each failure, and the leases stay `ready`
- **AND** the next get passes over them and checks the lease with work
- **AND** a get an hour after a failure checks that lease again
  [@test] crates/bd-lease/src/takeover_test.rs (`a_get_below_the_minimum_passes_over_an_idle_lease_whose_reclaim_failed_and_checks_the_next`)

### Requirement: Get: A get holds the slot it checks by a preparing lease

While it checks, the get MUST hold the slot by a `preparing` lease that keeps the idle one (`taking_over`); a check
that finds work, an error and a get whose process is gone MUST give it back (from the copy of the get, so a brd that
wrote the state without the field loses nothing), in the reserve of the next get, the mark of `brd lease clean`, a
return and the status alike.

#### Scenario: A get killed while it checks
- **WHEN** the get that checks an idle lease is killed
- **THEN** the next reader of the state gives the idle lease back
  [@test] crates/bd-lease/src/takeover_test.rs (`a_get_killed_while_it_checks_an_idle_lease_gives_the_lease_back`)

### Requirement: Get: A takeover commits under the pool lock

The commit point of a takeover MUST be under the pool lock: the lease still the get's and the slot as the check found
it. From there a get that dies leaves the slot free, as its work landed.

#### Scenario: A commit during the check
- **WHEN** a resumed session commits in the slot during the check
- **THEN** the takeover stops
  [@test] crates/lease-pool/src/lease_test.rs (`a_commit_during_the_check_stops_the_takeover`)

### Requirement: Get: A get below the minimum deletes the trash of gone runs first

A get whose volume is below the minimum free space with trash in the pool MUST delete the trash of runs that are gone
first (what a takeover left there) and measure again; `low_disk_space` MUST name what the trash of a running process
keeps.

#### Scenario: Trash of gone runs below the minimum
- **GIVEN** trash in the pool that a takeover left there
- **WHEN** a get finds the volume below the minimum free space
- **THEN** it deletes the trash of runs that are gone first and measures again
  [@test] crates/bd-lease/src/takeover_test.rs (`a_get_below_the_minimum_free_space_deletes_the_trash_of_gone_runs_first`)

### Requirement: Get: The trash is never deleted under the clones lock

The delete of the trash MUST NOT run under the clones lock: a get whose turn at the lock finds the volume below the
minimum and such a trash releases the lock, deletes the trash (`deleting the trash of runs that are gone`) and takes
its turn again; it deletes the trash once per wait for the lock.

#### Scenario: A turn at the clones lock below the minimum
- **WHEN** a get's turn at the clones lock finds the volume below the minimum and trash of gone runs
- **THEN** it releases the lock, deletes the trash and takes its turn again
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_get_deletes_the_trash_without_the_clones_lock`)

### Requirement: Get: A get below the minimum waits for a sweeper on its volume

A get below the minimum free space after the trash MUST wait while a sweeper holds the lock of a trash of a pool on its
volume (`waiting for the sweeper of the trash`), once, never under the clones lock, up to 2 minutes or until the volume
has the minimum, before it reclaims, trims, shrinks or evicts. The keeper MUST end its relief and its prune ahead there.

#### Scenario: A sweeper frees the volume
- **GIVEN** a sweeper deletes the trash of a return on the volume of the pool
- **WHEN** a get finds the volume below the minimum free space
- **THEN** it waits for the sweeper, gets the slot once the volume has the minimum, and reclaims, trims, shrinks and
  evicts nothing
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_get_below_the_minimum_waits_for_the_sweeper_before_any_other_relief`)

### Requirement: Get: A get still below the minimum after the trash reclaims the idle leases

A get whose volume is still below the minimum free space after the trash MUST return the idle leases of every pool of
the machine whose work landed, by the rule of `brd lease reclaim --idle`, once, before the trim, only of the slots on
its volume, under the lock of the shrink and never under the clones lock; its answer MUST name them (`reclaimed`), and a
`low_disk_space` after it how many it returned and the bytes their clean rules freed.

#### Scenario: Idle leases below the minimum
- **GIVEN** a free slot, an idle lease whose work landed and an idle lease with unlanded work
- **WHEN** a get finds the volume below the minimum free space after the trash
- **THEN** it returns the lease whose work landed, its slot free with its record (`reclaimed`)
- **AND** it keeps the lease with work and records its check (`idle_with_work`)
- **AND** a `low_disk_space` after it names the returned lease
  [@test] crates/bd-lease/src/takeover_test.rs (`a_get_below_the_minimum_free_space_reclaims_the_idle_leases_whose_work_landed`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_below_the_minimum_that_reclaims_an_idle_lease`)

#### Scenario: The shrink takes the reclaimed slot first
- **GIVEN** a free slot returned after an idle lease whose work landed went quiet, and build output in both slots
- **WHEN** a get below the minimum returns the idle lease
- **THEN** the shrink cleans the returned slot first
- **AND** the get leases the other free slot, warm
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_below_the_minimum_reclaims_an_idle_lease_and_shrinks_its_slot_before_the_hot_one`)

#### Scenario: No idle lease on the volume
- **WHEN** no pool of the machine holds an idle lease on the volume of the get
- **THEN** the get tells no step for it, takes no lock and runs no git for it
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_get_deletes_the_trash_without_the_clones_lock`)

### Requirement: Get: A get still below the minimum after the trash trims the pools

A get whose volume is still below the minimum free space after the trash MUST trim the pools of the machine once
without their slots (`deleting the Bazel output bases of gone workspaces …`): the output bases of gone workspaces and
the expired notes go, never a slot, never under the clones lock, and it measures again; its answer MUST name what went
(`trimmed`, the output of `brd lease trim`), and a `low_disk_space` after it the bytes it freed.

#### Scenario: The trim of a get
- **GIVEN** three free slots, a limit of one and an output base of a gone workspace
- **WHEN** a get is still below the minimum free space after the trash
- **THEN** it deletes the output base of the gone workspace and measures again
- **AND** every free slot stays with its output bases: with more leases than `branchdeck.leaseMaxSlots` every free
  slot is past it, the one the get would reuse too
- **AND** a `low_disk_space` after it names the bytes it freed
  [@test] crates/bd-lease/src/trim_test.rs (`a_get_below_the_minimum_free_space_keeps_the_free_slots_past_the_limit_and_deletes_the_output_bases_of_gone_workspaces`)

### Requirement: Get: A get still below the minimum after the trim shrinks the free slots

A get still below the minimum free space after the trim MUST shrink the pools of the machine once
(`pruning the stale build output of the leased slots …`), never under the clones lock, and measure again: first each
`ready` agent lease of the volume by the cargo rules of its lease with their own `keep` and `age`, the largest build
output first; then each free slot by its own rules with `keep` 0 and `age` 0 under the `cleaning` marker, the worktree
staying. It stops at the target across both.

#### Scenario: The shrink of a get
- **WHEN** a get is still below the minimum free space after the trim
- **THEN** it deletes the build output of the free slots by their clean rules with `keep` 0 and `age` 0, the
  worktrees staying
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_below_the_minimum_free_space_deletes_the_build_output_of_the_free_slots_returned_longest_ago_first`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_that_shrinks_and_evicts`)

#### Scenario: The shrink prunes a leased slot first
- **GIVEN** a leased slot with stale and kept units and a `notes.local`, and free slots with a unit
- **WHEN** a get below the minimum shrinks, and the prune of the leased slot lifts the volume past the target
- **THEN** the leased slot loses its stale units only, keeps its lease, its kept units and `notes.local`, and the free
  slots keep their units
- **AND** `shrunk.leased` names the slot with its holder, and the lease has `pruned_at`
  [@test] crates/bd-lease/src/lease_test.rs (`a_shrink_prunes_the_leased_slots_by_their_own_keep_and_age_before_the_free_slots`)

#### Scenario: Never under the clones lock
- **WHEN** a get that waited for the clones lock is below the minimum
- **THEN** it checks the minimum free space under the lock, and shrinks only after it released it
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_get_that_waited_for_the_clones_lock_checks_the_minimum_free_space_under_it`)

### Requirement: Get: The shrink prunes a leased slot at most once in its age

The shrink MUST pass over a leased slot that a prune of the same lease stamped (`pruned_at`) less than the smallest
`age` of its cargo rules ago, a leased slot in another state than `ready`, and a host slot.

#### Scenario: A second shrink within the age
- **GIVEN** a leased slot that a shrink pruned
- **WHEN** a second get below the minimum shrinks within its age
- **THEN** it leaves that slot as it is, a stale unit that came since included, and goes on to the free slots
  [@test] crates/bd-lease/src/lease_test.rs (`a_second_shrink_within_the_age_passes_over_a_pruned_leased_slot`)

#### Scenario: The order of the leased slots
- **WHEN** the shrink orders the leased slots
- **THEN** the largest build output as `disk/` last measured it goes first, then the slots without a size, leased
  longest ago first
  [@test] crates/lease-pool/src/shrink_test.rs (`the_leased_slots_go_largest_first_then_by_leased_at`)

### Requirement: Get: The shrink passes over a leased slot in which cargo builds

A leased slot whose locks of cargo are held in every profile dir its cargo rules find MUST stay as it is, named in
`shrunk.building` with its holder and those profile dirs.

#### Scenario: A build in a leased slot
- **GIVEN** a process holds `.cargo-build-lock` of the profile dir of a leased slot
- **WHEN** a get below the minimum shrinks
- **THEN** the slot keeps every unit and is named in `shrunk.building`, and the shrink goes on to the free slots
  [@test] crates/bd-lease/src/lease_test.rs (`a_shrink_passes_over_a_leased_slot_whose_cargo_lock_is_held`)

### Requirement: Get: The shrink takes the free slots returned longest ago first

The shrink MUST take the free slots of every pool, the ones returned longest ago first (`returned_at`; a slot never
returned, then one returned before that field, first of all), and the slot each pool keeps for its next get only
after every other: clean before dirty, the slot of the series of the get, else the one returned last of those no series
worked in, else the one returned last.

#### Scenario: Free slots of several pools
- **GIVEN** free slots of several pools, returned at different times
- **WHEN** a get shrinks them
- **THEN** it takes them in the order of `returned_at` across pools, and each pool's next slot last
  [@test] crates/lease-pool/src/shrink_test.rs (`the_shrink_takes_the_free_slots_returned_longest_ago_across_pools_and_each_pools_next_one_last`, `the_next_slot_of_a_pool_is_the_one_its_get_would_take`)

#### Scenario: The slot of the series of the get
- **GIVEN** a get of a series below the minimum, whose slot was returned before the others
- **WHEN** the get shrinks the free slots
- **THEN** it takes the slot of the series last
  [@test] crates/lease-pool/src/shrink_test.rs (`the_shrink_of_a_get_of_a_series_takes_the_slot_of_the_series_last`)
  [@test] crates/lease-pool/src/slot_choice_test.rs (`the_slot_kept_for_the_next_get_is_the_one_of_its_series_else_the_warmest`)

### Requirement: Get: The shrink cleans only the free slots of the volume the get measures

Only the free slots on the volume the get measures (the device of its pool directory) MUST be candidates of the
shrink: a pool of `branchdeck.leasePool` or a worktree adopted where it was can live on another disk, whose deletes
would not raise that free space.

#### Scenario: A slot on another device
- **WHEN** a free slot lives on another disk, or on another APFS volume of the same container, which shares its free
  space but not its device
- **THEN** the shrink passes over its slots
  [@test] crates/lease-pool/src/free_space_test.rs (`a_volume_holds_the_paths_of_its_own_device_only`)

### Requirement: Get: The shrink passes over busy slots and cleans dirty ones

A free slot with a process in it MUST stay (`busy`), as MUST one without rules. A free slot marked dirty and one never
returned MUST be cleaned as well: their rules name build output, never the changes in their worktree.

#### Scenario: A process in a slot and a slot without rules
- **WHEN** the shrink comes to a free slot with a process in it, or one without rules
- **THEN** the slot stays as it is
  [@test] crates/bd-lease/src/lease_test.rs (`a_shrink_passes_over_a_free_slot_with_a_process_in_it_and_one_without_rules`)

#### Scenario: A dirty slot and one never returned
- **WHEN** the shrink comes to a free slot marked dirty, or one never returned
- **THEN** it cleans the build output its rules name and leaves the changes in its worktree

### Requirement: Get: The shrinks and evictions of the machine take turns under one lock

The shrinks and the evictions of the gets of the machine MUST take turns under one lock
(`~/.branch-deck/pressure.lock`; without a home, beside the state of the pool): a get that waits tells it and
measures again after its turn, or as soon as the volume has its minimum, without the turn, so gets side by side clean
no slot that the volume did not need and none waits for deletes it needs no more.

#### Scenario: A get that waited for the shrink of another
- **WHEN** a get waited for the shrink of another get and the volume has the target after it
- **THEN** it cleans nothing
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_that_waited_for_the_shrink_of_another_cleans_nothing_once_the_volume_has_the_target`)

#### Scenario: The volume has the minimum before the turn
- **WHEN** a get waits for the shrink of another get and the slots that one deleted give the volume the minimum
- **THEN** the get stops waiting, cleans nothing and leases while the other still holds the lock
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_that_waits_for_the_shrink_of_another_goes_on_once_the_volume_has_the_minimum_before_the_turn`)

#### Scenario: A wait of minutes
- **WHEN** a get waits for the shrink or the eviction of another get
- **THEN** it says so (`waiting for the shrink or the eviction of another get …`), whose, for how long that one holds
  the lock, and the free space of the volume against its minimum, and says it again once a minute
  [@test] crates/lease-pool/src/lease_test.rs (`the_wait_for_the_shrink_of_another_names_the_holder_its_time_and_the_free_space`)

### Requirement: Get: The shrink stops at the minimum and a tenth of it

Before each slot, and every 256 entries of the delete of a slot, the get MUST measure (one `statfs`) and stop once the
volume has the minimum and a tenth of it, what it did not delete left to a later sweep: without the margin every
later get would find the volume just below the minimum again and clean one more slot, and a slot of a large
repository takes minutes to delete, the volume past the target needing none of it.

#### Scenario: One slot lifts the volume past the minimum
- **WHEN** the shrink of one slot lifts the volume past the minimum and a tenth of it
- **THEN** the shrink cleans only that slot
  [@test] crates/bd-lease/src/lease_test.rs (`a_shrink_that_one_slot_lifts_past_the_minimum_cleans_only_that_slot`)

#### Scenario: The volume has the target within the delete of a slot
- **WHEN** the volume has the minimum and a tenth of it while the shrink deletes the build output of a slot
- **THEN** the delete stops at its next measure, the rest stays in the trash for the next get below the minimum, and
  the get leases at once
  [@test] crates/bd-lease/src/lease_test.rs (`a_shrink_stops_inside_the_delete_of_a_slot_once_the_volume_has_the_target`)
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_delete_stops_at_the_ask_its_stop_holds_and_leaves_the_rest`)
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_trash_whose_delete_stopped_is_left_to_the_next_sweep`)

### Requirement: Get: The answer names the slots the shrink cleaned

The answer of a get that shrank MUST name each slot it cleaned with what its rules freed (`shrunk`), and a
`low_disk_space` after it MUST name how many of these slots freed bytes and the bytes they freed.

#### Scenario: Still below the minimum after the shrink and the eviction
- **WHEN** a get is still below the minimum after the shrink and the eviction
- **THEN** its `low_disk_space` names how many slots it cleaned and the bytes they freed
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_still_below_the_minimum_after_the_shrink_and_the_eviction_refuses_and_names_what_it_freed`)

#### Scenario: A leased slot that freed nothing
- **GIVEN** a leased slot with no stale unit and two free slots with their build output
- **WHEN** a get is still below the minimum after the shrink, which pruned all three
- **THEN** its `low_disk_space` counts the two free slots only
  [@test] crates/bd-lease/src/lease_test.rs (`the_refusal_counts_only_the_shrunk_slots_that_freed_bytes`)

### Requirement: Get: A get still below the minimum after the shrink evicts free slots

A get whose volume is still below the minimum free space after the shrink MUST evict free slots once (`deleting free
slots of the pools …`), never under the clones lock, in the order of the shrink across every pool of the machine, each
as the trim deletes a slot, deleted before the next is chosen.

#### Scenario: The eviction of a get
- **WHEN** a get is still below the minimum free space after the shrink
- **THEN** it deletes free slots, returned longest ago first
- **AND** each goes as the trim deletes a slot: the `cleaning` marker, its Bazel servers stopped, its directory and
  its output bases through the trash, its registration and its entry dropped
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_still_below_the_minimum_after_the_shrink_deletes_free_slots_below_the_limit_returned_longest_ago_first`)

#### Scenario: The trim, the shrink and the eviction run without the clones lock
- **WHEN** a get trims, shrinks or evicts
- **THEN** it holds no clones lock
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_get_deletes_the_trash_without_the_clones_lock`)
  [@test] crates/bd-lease/src/trim_test.rs (`a_get_below_the_minimum_free_space_keeps_the_free_slots_past_the_limit_and_deletes_the_output_bases_of_gone_workspaces`)

### Requirement: Get: The eviction stops at the minimum without the margin of the shrink

The eviction MUST measure (one `statfs`) before each slot, and while the delete of a slot runs, and stop once the
volume has the minimum, without the margin of the shrink: a slot is a whole worktree, and with slots of 15 GiB a margin
of 20 GiB would delete one more after the volume is already above the minimum.

#### Scenario: The volume reaches the minimum
- **WHEN** an evicted slot brings the volume to the minimum
- **THEN** the eviction stops
  [@test] crates/bd-lease/src/lease_test.rs (`the_eviction_stops_at_the_minimum_without_the_margin_of_the_shrink`)

#### Scenario: The volume reaches the minimum within the delete of a slot
- **WHEN** the volume has the minimum while the eviction deletes a slot
- **THEN** its deletes stop at their next look, and the rest stays in the trash for a later sweep
  [@test] crates/lease-pool/src/trim_test.rs (`a_delete_side_by_side_stops_when_its_stop_holds_and_leaves_the_paths`)

### Requirement: Get: The eviction keeps leased, busy and three kinds of free slots

Only the slots on the volume the get measures MUST be candidates, as for the shrink. A slot with a lease of any state
(a host slot too) and one with a process in it but its Bazel servers MUST stay, and so MUST three free slots: the one
its own pool keeps for the get, as the shrink takes it last, one marked dirty, and one never returned.

#### Scenario: The next slot of the pool
- **WHEN** the eviction comes to the free slot its own pool keeps for the get
- **THEN** it stays, as the get reuses it warm where an eviction would make it clone the same worktree again

#### Scenario: A dirty slot and one never returned
- **WHEN** the eviction comes to a free slot marked dirty, whose changes made without a lease may be their only copy,
  or one never returned, such as a worktree that `brd lease adopt` kept where it was
- **THEN** it stays
  [@test] crates/bd-lease/src/lease_test.rs (`the_eviction_keeps_dirty_and_never_returned_free_slots`)

#### Scenario: A leased or busy slot
- **WHEN** a slot has a lease of any state (a host slot too), or a process in it but its Bazel servers
- **THEN** it stays

### Requirement: Get: The answer names the slots the eviction deleted

The answer of a get that evicted MUST name the slots it deleted (`evicted`, as `brd lease trim` prints them), and a
`low_disk_space` after it MUST name how many and the bytes they freed. A free slot is pool property: after its build
output, what is left of it is its worktree, which a later get clones again, and the user, told only `low_disk_space`,
would delete the slots by hand.

#### Scenario: Still below the minimum after the eviction
- **WHEN** a get is still below the minimum after the shrink and the eviction
- **THEN** its `low_disk_space` names how many slots it deleted and the bytes they freed
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_still_below_the_minimum_after_the_shrink_and_the_eviction_refuses_and_names_what_it_freed`, `a_get_below_the_minimum_free_space_refuses_and_names_it`)

### Requirement: Get: A minimum above the size of the volume neither shrinks nor evicts

A get whose minimum free space is more than the volume holds in all (`f_blocks` of the same `statfs`) MUST neither
shrink nor evict: nothing they delete could reach it, and one mistaken `branchdeck.leaseMinFree` or `--min-free` would
delete every free slot of every pool. Its `low_disk_space` MUST say that the volume holds less than the minimum.

#### Scenario: A minimum of more than the volume
- **WHEN** the minimum free space is more than the volume holds in all
- **THEN** the get deletes no build output and no free slot
- **AND** its `low_disk_space` says that the volume holds less than the minimum
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_below_the_minimum_free_space_refuses_and_names_it`)
  [@test] crates/bd-lease/src/trim_test.rs (`a_get_below_the_minimum_free_space_keeps_the_free_slots_past_the_limit_and_deletes_the_output_bases_of_gone_workspaces`)

### Requirement: Get: A free slot with local changes is skipped and marked dirty

A free slot with local changes (one `status --porcelain=v1`; the repository's own `core.fsmonitor` applies, or the
daemon the pool keeps) MUST be skipped (`skipped`, `reason: "dirty"`, `paths`), stay free, and be marked dirty; later
gets MUST try a dirty slot after the clean ones. With no free slot left, the get MUST add a new slot (`reused: false`).

#### Scenario: A dirty free slot
- **GIVEN** a free slot with local changes
- **WHEN** a get runs
- **THEN** it skips the slot as dirty with its `paths`, the slot stays free and is marked dirty
- **AND** with no free slot left the get adds a new slot (`reused: false`)
  [@test] crates/bd-lease/src/lease_test.rs (`a_dirty_free_slot_is_skipped_and_a_new_slot_is_added`)

### Requirement: Get: The dirty verdict is recorded with its proof

The verdict MUST be recorded with the proof of it, no git: the slot's mark (its HEAD and reflog), the stat (exists,
length, modification time, inode) of up to 8 of the dirty paths, and the stat of the slot's top-level `.gitignore` and
of `info/exclude`.

#### Scenario: The record of a dirty slot
- **WHEN** a get finds a free slot dirty
- **THEN** it records the mark of the slot, the stat of up to 8 of the dirty paths and of the two ignore files

### Requirement: Get: A later get skips a slot its files prove dirty without a status

A later get MUST skip the slot as dirty without a `status`, naming the paths found then, only while the mark and the two
ignore files are unchanged and at least one recorded path has exactly its stat of then: a file whose stat did not move
kept its content, so the slot is dirty still. Otherwise it MUST run one `status` again.

#### Scenario: A recorded path keeps its stat
- **GIVEN** the mark and the two ignore files are unchanged and a recorded path has exactly its stat of then
- **WHEN** a later get comes to the slot
- **THEN** it skips the slot as dirty without a `status`, naming the paths found then
  [@test] crates/bd-lease/src/lease_test.rs (`a_dirty_slot_that_its_files_prove_dirty_is_skipped_without_a_status`)
  [@test] crates/lease-pool/src/lease_test.rs (`a_dirty_verdict_holds_while_one_dirty_path_has_its_stat`)

#### Scenario: The proof moved
- **WHEN** a path was deleted, reverted or edited, as a clean by hand does, or the slot moved
- **THEN** the get runs one `status` again

### Requirement: Get: A return that finds the slot clean records its proof

On macOS a return whose `status` found nothing MUST record a proof of the clean slot: the mark of the event log of the
volume taken before that `status`, the mark of the slot, the stat of its index after the `status` and of `info/exclude`
before it, and the paths it changes itself (its clean rules, the seeded paths, `notes.local`) that git ignores, from
one `check-ignore`. A return that found changes, a host slot and a write of the index meanwhile MUST record none.

#### Scenario: The proof of a clean return
- **WHEN** a return finds the slot clean and deletes an ignored tree by its clean rules
- **THEN** the proof names that tree as `out/dev-run/` and the link of the notes as `notes.local`
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_free_slot_proven_clean_since_its_return_is_leased_without_a_status`)
  [@test] crates/lease-pool/src/lease_test.rs (`a_return_names_what_git_ignores_of_what_it_changes`)

#### Scenario: A return that discards changes
- **WHEN** a return with `--confirm-preserved` discards the changes of the slot
- **THEN** it records no proof, and the next get runs the `status`
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_return_that_discards_changes_records_no_proof`)

### Requirement: Get: A free slot proven clean since its return is leased without a status

A get MUST skip the `status` of a reserved free slot when the proof of its return holds: no file event under the slot
since the mark falls outside the paths the proof names as ignored, no ignore file changed, and the marks of the slot,
its index and `info/exclude` are as the proof recorded them. The replay MUST run outside the pool lock, as the step
`ProveClean` ("looking for file events in <slot> since its clean return").

#### Scenario: No event since the return
- **WHEN** a get reserves a free slot whose return recorded a proof and nothing changed since
- **THEN** the get runs no `status`: its steps are the reserve, `ProveClean` and the checkout
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_free_slot_proven_clean_since_its_return_is_leased_without_a_status`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_and_return`)

#### Scenario: Elsewhere than macOS
- **WHEN** a get reuses a free slot on Linux or Windows, which keep no event log
- **THEN** the return recorded no proof, and the get runs the `status`
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_free_slot_proven_clean_since_its_return_is_leased_without_a_status`)

### Requirement: Get: A change the proof does not cover runs the status

The proof MUST NOT hold, and the get MUST run the `status`, after a file event outside the ignored paths, an event on a
`.gitignore` outside an ignored tree, a lost subtree or a mount under the slot, a move of HEAD or its reflog, a change
of the index, `info/exclude` or the global ignore file, a refusal of the history or its deadline, and at once for a
mark more than 15 million events old. An event under an ignored tree, a `.gitignore` there too, MUST refuse nothing.

#### Scenario: Each change by its reason
- **WHEN** a write outside the ignored paths, a `.gitignore`, a `git add`, a commit, a change of `info/exclude` or of
  the global ignore file, or a mark from the future comes after the return
- **THEN** the proof refuses with that reason and the get runs the `status`
- **AND** a write under the ignored tree, a `.gitignore` there too, refuses nothing: git reads no file in an ignored
  directory
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_change_since_the_return_runs_the_status`)
  [@test] crates/lease-pool/src/lease_test.rs (`an_event_refuses_the_proof_unless_the_return_left_its_path_ignored`)

#### Scenario: A mark too old to replay
- **GIVEN** the mark of the proof lies more than 15 million events behind the event log, whose replay would take longer
  than its deadline of 2 s
- **WHEN** a get reserves the slot
- **THEN** the proof refuses at once, with no replay, and the get runs the `status`
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_change_since_the_return_runs_the_status`)

### Requirement: Get: The proof records the global ignore file of git

The return MUST record in the proof the path and the stat of the global ignore file of git, as its one read of the
config names it: `core.excludesFile`, else `$XDG_CONFIG_HOME/git/ignore`, else `~/.config/git/ignore`. The get MUST
compare only that stat, read no config, and run the `status` when it moved.

#### Scenario: The global ignore file of the config
- **GIVEN** the config names a file as `core.excludesFile`
- **WHEN** a return records its proof
- **THEN** the proof names that file with its stat, and a change of it makes the next get run the `status`
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_free_slot_proven_clean_since_its_return_is_leased_without_a_status`, `a_change_since_the_return_runs_the_status`)

### Requirement: Get: The replay of a proof reads the events up to a cookie

The replay MUST read on after the history until the event of a cookie file that it writes in `.cookies` of the pool
directory once its stream runs, and delete the cookie after it. The log names the events of a stream in the order of
their ids, so a write that returned before the get is named even when the log had not shown it as the history ended.
No cookie by the deadline is a late history.

#### Scenario: A write right before the get
- **WHEN** a file of a free slot is written right before the get
- **THEN** the replay names it, and the get runs the `status`
  [@test] crates/fs-walk/src/changes_test.rs (`a_replay_up_to_now_names_a_write_right_before_it`)
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_change_since_the_return_runs_the_status`)

### Requirement: Get: The proof lives until the next get of the slot

The reserve of a free slot MUST take its proof out of the state, whether it holds or not, so a leased slot has none and
every return writes its own; a clean of a free slot MUST drop it too.

#### Scenario: The get takes the proof
- **WHEN** a get reserves a free slot with a proof
- **THEN** the state holds no proof of the slot after it
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_free_slot_proven_clean_since_its_return_is_leased_without_a_status`)

### Requirement: Get: A slot whose add never finished is removed by the next get that adds a slot

A free slot whose add never finished (no name, never returned, no live lease) holds no work: a get that failed or died
after it registered the slot left it, its tree half written perhaps. No get MUST reserve it as free, run a `status` in
it, end a wait for the clones lock for it, or clone it. A get that holds the clones lock MUST remove each one as the
trim removes a free slot and name it (`removed_unfinished`), its own whose add failed too; one with a process in it
MUST stay (`busy`).

#### Scenario: No free slot but an unfinished one
- **WHEN** a get finds no free slot but one whose add never finished
- **THEN** it runs no `status` in that slot, removes it (its directory, its registration and its entry), names it in
  `removed_unfinished`, and adds a slot
  [@test] crates/bd-lease/src/unfinished_test.rs (`a_slot_whose_add_never_finished_is_removed_by_the_next_get_that_adds_a_slot`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_that_removes_an_unfinished_slot`)

#### Scenario: An add that fails under the clones lock
- **WHEN** the add of a new slot fails after its registration (its checkout, its clean)
- **THEN** the get removes the slot, its registration and its entry, fails with "the add of <path> failed, and the slot
  was removed", and leaves no branch of `-b`, so the same get passes once the cause is gone
- **AND** a get that fails after the clones lock (the pull of Git LFS, the seed, the branch) leaves the slot to the
  next get that adds a slot
  [@test] crates/bd-lease/src/unfinished_test.rs (`a_get_whose_add_fails_removes_its_slot_and_leaves_no_branch`)

#### Scenario: A process in the unfinished slot
- **WHEN** a process works in the unfinished slot
- **THEN** the slot stays, skipped as `busy`, and the new slot is not cloned from it
  [@test] crates/bd-lease/src/unfinished_test.rs (`an_unfinished_slot_with_a_process_in_it_stays_and_is_no_template`)

#### Scenario: The next slot of the pool
- **WHEN** the shrink or the eviction looks for the slot the next get takes
- **THEN** it passes over a slot whose add never finished
  [@test] crates/lease-pool/src/lease_test.rs (`a_slot_whose_add_never_finished_is_not_the_next_free_slot`)

#### Scenario: An adopt killed during its move
- **WHEN** `brd lease adopt --move` dies during the move of a worktree
- **THEN** the slot it recorded has the name of the worktree already, so no get removes it; an adopt of an older brd
  left it without one, and the get removes it
  [@test] crates/bd-lease/src/lease_test.rs (`the_first_record_of_an_adopt_with_move_names_its_slot`)

### Requirement: Get: The state keeps the first 100 local changes of a slot

The verdict of a dirty free slot and the check of an idle lease MUST keep their first 100 local changes in the state and
the count of the rest (`paths_omitted`); a state of an older brd MUST be read cut. A pool of 30 slots MUST keep its
state under 1 MB with a whole tree dirty in a slot: two half-written slots of idea-1 listed 3.3 million paths, and each
change of the pool read and wrote 380 MB under its lock, longer than a return waited for it.

#### Scenario: A whole tree dirty
- **GIVEN** a pool of 30 slots, a free slot of them dirty and an idle lease with work, 100,000 local changes each
- **WHEN** the state is written
- **THEN** it is under 1 MB, and each keeps the first 100 paths and the count of the rest
  [@test] crates/lease-pool/src/lease_test.rs (`the_state_of_thirty_slots_stays_small_with_a_whole_tree_dirty`)
  [@test] crates/bd-lease/src/takeover_test.rs (`the_check_of_an_idle_lease_keeps_the_first_hundred_local_changes`)

#### Scenario: A state of an older brd
- **WHEN** a state lists every local change of a slot
- **THEN** it is read with the first 100 and the count of the rest, and the next change of the pool writes it small
  [@test] crates/lease-pool/src/lease_test.rs (`a_state_written_before_the_cut_is_read_cut_and_written_small`)

### Requirement: Get: Every status of the pool lists untracked files in the configured mode

Every `status` of the pool (a get, the check of a clone, a return, an adopt) MUST list untracked files with
`--untracked-files=all` when the repository's `status.showUntrackedFiles` is `all`, else with `normal`, also for `no`:
git's untracked cache answers only in the mode it was built for, and git builds it only in the configured mode.

#### Scenario: The mode of the repository
- **WHEN** a `status` of the pool runs
- **THEN** it lists untracked files with `--untracked-files=all` for `all`, else with `normal`, also for `no`
  [@test] crates/bd-lease/src/lease_test.rs (`every_status_of_the_pool_lists_untracked_files_in_the_mode_the_repository_configures`)

### Requirement: Get: Every status of the pool may write the index of the slot

Every `status` of the pool MUST be allowed to write the slot's index (`GIT_OPTIONAL_LOCKS=1`), so its refreshed stat
data, fsmonitor token and untracked cache stay. A get that adds a slot by a clone MUST run one `status` of the slot
when nothing untracked is left: the `status` of its clean also finds the local changes.

#### Scenario: The untracked cache stays warm
- **WHEN** a get and its return ran in a slot
- **THEN** a `status` that may not write finds the untracked cache filled
  [@test] crates/bd-lease/src/lease_test.rs (`the_status_of_a_slot_leaves_its_untracked_cache_warm`)

#### Scenario: The clean of a clone and a discard
- **WHEN** the clean of a clone or the discard of a return removes the untracked files of a slot
- **THEN** its `status` writes the index, and a `status` that may not write finds the untracked cache filled
- **AND** the clean answers the local changes of its last `status`, so the add of a clone runs no other `status`
  [@test] crates/git-ops/src/lease_slot_test.rs (`the_clean_of_a_clone_and_a_discard_leave_the_untracked_cache_warm`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_of_a_new_slot_by_a_clone`)

### Requirement: Get: The pool keeps git's fsmonitor daemon in the slots of a large repository

With `branchdeck.leaseFsmonitor` `auto` (the default) the pool MUST keep git's fsmonitor daemon on macOS in the slots
of a repository of 100 000 index entries or more, with `true` in every slot, with `false` in none; a repository's
`core.fsmonitor` decides. The end of a get and of a return MUST start the daemon when none watches the slot,
without waiting for it. While it watches, the gits of the pool there MUST name it with `-c`, else run as
configured. The pool MUST write no git config.

#### Scenario: A slot of a large repository
- **GIVEN** `branchdeck.leaseFsmonitor` true, or `auto` (also a value that is no git boolean) and 100 000 index entries
- **WHEN** no daemon watches the slot, and then one does (`fsmonitor--daemon status`)
- **THEN** its gits run as configured first, as a git that names a daemon that is not up starts one and waits for it
- **AND** then the `status` and the move name it (`-c core.fsmonitor=true`, and `-c core.untrackedCache=true` where
  the repository leaves `core.untrackedCache` unset)
- **AND** the `status` that names it finds an edit and a new file and leaves the token and the untracked cache in the
  index
- **AND** with the repository's `core.fsmonitor` set, or with `auto` in a small repository, the pool keeps no daemon
  [@test] crates/git-ops/src/lease_slot_test.rs (`the_daemon_of_a_slot_is_named_with_c_once_it_watches_and_leaves_its_token_in_the_index`)

#### Scenario: A get and a return
- **GIVEN** `branchdeck.leaseFsmonitor` true
- **WHEN** a get leases a slot that no daemon watches, and the slot is returned and leased again once it watches
- **THEN** the end of the get starts the daemon once (`fsmonitor--daemon start --start-timeout=0`, which returns at
  once and never fails the get), and no git of the get names it
- **AND** the `status` of the return names it and starts no other, and the move of the next get names it
- **AND** the daemon is no process of the slot that holds the return
- **AND** with the daemon watching, the return and the get each ask it once (`fsmonitor--daemon status`) and start none
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_starts_the_fsmonitor_daemon_of_its_slot_and_the_gits_of_the_pool_name_it_once_it_watches`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_return_and_get_beside_the_fsmonitor_daemon_of_the_slot`)

#### Scenario: auto on Linux and Windows
- **GIVEN** `branchdeck.leaseFsmonitor` `auto` and a slot of 100 000 index entries or more
- **WHEN** a get or a return ends on Linux or Windows
- **THEN** the pool starts no daemon: on Linux each daemon is another inotify group of about one watch for each four
  index entries, whose fdinfo readers can block, and Windows is untested; `true` keeps it there too
- **AND** on macOS (FSEvents, no inotify group) `auto` keeps it
  [@test] crates/git-ops/src/lease_slot_test.rs (`auto_keeps_the_daemon_only_on_a_platform_without_inotify_and_in_a_large_repository`)

### Requirement: Get: A get of a series takes the slot of that series

The state MUST record the series each slot worked on last (`series`): the one the get was placed at, `--at
refs/branch-deck/series/<name>`, then the last one its lease parked; none for a lease of no series. Among the clean free
slots a get placed at a series MUST take a slot of that series first, the one returned last first, whoever holds the
lease: the name of a holder says nothing of its work.

#### Scenario: The next round of a series
- **GIVEN** free slots that a series parked from, and slots of others returned later
- **WHEN** a get runs with `--at refs/branch-deck/series/<name>` under any holder
- **THEN** it takes the slot of that series returned last, then the next one of the series
- **AND** once all of them are leased it takes a slot as a get of another series does
  [@test] crates/bd-lease/src/series_test.rs (`the_next_round_of_a_series_takes_its_own_slot_back`)
  [@test] crates/lease-pool/src/slot_choice_test.rs (`a_get_takes_the_slot_of_its_series_then_the_slot_that_costs_the_least`)
  [@test] crates/git-ops/src/series_test.rs (`only_the_active_ref_of_a_series_names_it`)

#### Scenario: The slot of the series is gone
- **WHEN** the directory of the slot of the series was deleted
- **THEN** the get takes another free slot
  [@test] crates/bd-lease/src/series_test.rs (`a_round_whose_slot_is_gone_takes_another`)

#### Scenario: Two gets of a series at once
- **WHEN** two gets of one series run at once and one slot of it is free
- **THEN** one takes that slot, and the other takes another free slot
  [@test] crates/bd-lease/src/series_test.rs (`two_gets_of_a_series_at_once_share_no_slot`)

#### Scenario: The series a slot records
- **WHEN** a lease placed at a series is returned without a park, or parks another series
- **THEN** the slot names the series of its get, or the one it parked last; a park with `--dry-run` records nothing
  [@test] crates/bd-lease/src/series_test.rs (`a_slot_names_the_series_of_its_get_then_the_one_it_parked_last`)

### Requirement: Get: A get leaves the slot of another series for last

A get MUST take a slot that another series worked in last only when no other clean slot is free, and then the one
returned longest ago: the series that parked a moment ago is the most likely to come back. A pool without series keeps
the order of its returns.

#### Scenario: A get of no series
- **GIVEN** free slots of series, and one that no series worked in
- **WHEN** gets of no series run
- **THEN** the first takes the slot no series worked in, the next one the slot of the series parked longest ago
- **AND** the series that parked last finds its slot
  [@test] crates/bd-lease/src/series_test.rs (`a_get_of_no_series_leaves_the_slot_parked_last_to_its_series`)

### Requirement: Get: The clean free slot returned last is leased first

Among the clean free slots that no series worked in last (`Slot::series` below) a get MUST take the one returned last
first (by its number in the pool, `returned`, never by the clock), then the ones never returned in the order they joined
the pool: the slot returned last has the warmest index and caches and the commit closest to the source.

#### Scenario: Several clean free slots
- **WHEN** a get chooses among clean free slots that no series worked in
- **THEN** it takes the one returned last first, also when a step back of the clock gave it an earlier time
  [@test] crates/bd-lease/src/lease_test.rs (`the_free_slot_returned_last_is_leased_first`)

#### Scenario: A reclaimed slot
- **GIVEN** a reclaimed slot and two free slots returned after its lease went quiet
- **WHEN** three gets choose among them
- **THEN** they take the free slot returned last, then the other, then the reclaimed slot
  [@test] crates/bd-lease/src/takeover_test.rs (`the_gets_take_a_reclaimed_slot_after_the_free_slots_returned_after_its_lease_went_quiet`)

### Requirement: Get: Each return records its number and its time

Each return MUST record the number of the return in the pool (`returned`, one past the highest number the pool gave,
`last_returned`) and its time (`returned_at`, Unix seconds, never before the last return of the pool). The number orders
the free slots of one pool; the time orders the free slots of different pools for the shrink, and within one pool it
follows the number. A state without the time reads as returned before every slot that has one, across pools.

#### Scenario: A state without the time of a return
- **WHEN** a free slot has `returned` but no `returned_at`
- **THEN** its number orders it in its pool, and the shrink reads it as returned before every slot that has a time

#### Scenario: A return after a step back of the clock
- **GIVEN** a clock that went back since the last return of the pool
- **WHEN** a slot is returned
- **THEN** its `returned_at` is the time of the last return of the pool
- **AND** a get takes it first, and the trim and the shrink take it last, as before the step
  [@test] crates/lease-pool/src/lease_test.rs (`a_return_after_a_step_back_of_the_clock_is_the_warmest_free_slot_of_its_pool`)

#### Scenario: A return after a reclaim took the highest number
- **GIVEN** a reclaim gave the slot of the highest number of the pool a number below the other free slots
- **WHEN** a slot is returned later
- **THEN** its `returned` is one past that highest number, so no free period of a slot repeats the number of an
  earlier one
  [@test] crates/lease-pool/src/lease_test.rs (`no_free_period_of_a_slot_has_the_epoch_of_an_earlier_one`)

### Requirement: Get: Every checkout of the pool runs with a worker per core

Every checkout and move of the pool (a reused slot, a clone, a new slot after its registration) MUST run with
`-c checkout.workers=0` (one worker per core), unless the repository config sets `checkout.workers`.

#### Scenario: The workers of a checkout
- **WHEN** the pool checks out or moves a slot
- **THEN** it runs with `-c checkout.workers=0`, unless the repository sets `checkout.workers`
  [@test] crates/bd-lease/src/lease_test.rs (`every_checkout_of_the_pool_runs_with_a_worker_per_core_unless_the_repository_sets_it`)

### Requirement: Get: A reused slot moves to the source HEAD by the diff

A get of a reused slot, after its clean `status`, MUST move the slot to the source HEAD by the diff of the two commits:
`reset --merge` of its detached HEAD (a HEAD on a branch is detached first, the branch stays), which reads and writes
only the paths of the diff; a slot at the source HEAD writes nothing. The move MUST keep the repository's
`core.fsmonitor`, or name the daemon the pool keeps.

#### Scenario: A clean slot at another commit and one at the commit
- **WHEN** a get moves a clean slot
- **THEN** a slot at another commit moves by the diff, and one at the source HEAD writes nothing
  [@test] crates/git-ops/src/lease_slot_test.rs (`a_clean_slot_moves_by_the_diff_and_one_at_the_commit_stays`)

#### Scenario: A slot on a branch
- **WHEN** the HEAD of the slot is on a branch
- **THEN** it is detached before the move, and the branch stays
  [@test] crates/git-ops/src/lease_slot_test.rs (`a_slot_on_a_branch_is_detached_before_the_move_and_its_branch_stays`)

#### Scenario: The fsmonitor token
- **WHEN** the move writes the index
- **THEN** it keeps `core.fsmonitor`, or names the daemon the pool keeps, as a git that writes the index without it
  drops the token, and the next `status` walks every file

### Requirement: Get: The new branch is attached in one transaction

The new branch of `-b` MUST be created and HEAD attached to it in one ref transaction, which reads no file.

#### Scenario: A new branch and an existing one
- **WHEN** the get creates the branch of `-b`
- **THEN** it creates the branch and attaches HEAD in one transaction, and an existing branch fails it
  [@test] crates/git-ops/src/lease_slot_test.rs (`a_new_branch_is_attached_in_one_transaction_and_an_existing_one_fails_it`)

### Requirement: Get: Every file is checked out only when git refuses the diff

Every file MUST be checked out (`checkout --force`) only when git refuses the diff (an untracked file or a local change
in a path of it), with git's reason among the steps on stderr.

#### Scenario: An untracked file in a path of the diff
- **WHEN** an untracked file is in a path of the diff
- **THEN** git refuses the move, and the get checks out every file, telling git's reason on stderr
  [@test] crates/git-ops/src/lease_slot_test.rs (`an_untracked_file_in_a_path_of_the_diff_refuses_the_move`)

### Requirement: Get: A checkout of every file ends with a status that writes the index

After a checkout of every file (a new slot without a clone, or a reused slot whose diff git refused) and after the seed,
without the clones lock, a get MUST run one `status` that writes the index (`WarmIndex`): the token of the checkout is
older than the files it wrote, and its index has no untracked cache. A failure of that `status` MUST NOT fail the get.

#### Scenario: A new slot by a full checkout
- **WHEN** a get adds a slot by a full checkout
- **THEN** its last step is the `status` that writes the index
- **AND** a later get that moves the slot by the diff runs no such `status`
  [@test] crates/bd-lease/src/lease_test.rs (`a_new_slot_by_a_full_checkout_writes_a_status_into_its_index`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_that_removes_an_unfinished_slot`)

### Requirement: Get: A get ends with a status where the fsmonitor does not vouch for the index

Where the gits of the slot ask an fsmonitor (the daemon the pool keeps, once it watches, or a `core.fsmonitor` that is
no false), a get MUST ask it after the checkout and the seed whether it vouches for the index (one `ls-files -f` of the
top-level files), and when it does not, run one `status` that writes the index (`WarmIndex`). Elsewhere it MUST start no
process for this. A failure of either MUST NOT fail the get.

#### Scenario: The daemon drops its tokens during the checkout
- **WHEN** git's fsmonitor daemon loses events as the get checks out the slot, and gives a new token
- **THEN** the last step of the get is the `status` that writes the index, also where the slot was at the commit already
- **AND** the daemon vouches for the index of the lease, so a `status` that may not write it stats only what changed
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_whose_checkout_outdates_the_fsmonitor_token_writes_a_status_into_the_index`)
  [@test] crates/git-ops/src/lease_slot_test.rs (`the_fsmonitor_vouches_for_the_index_until_the_daemon_gives_a_new_token`)

#### Scenario: A token that died since the return
- **GIVEN** the proof of the return holds
- **WHEN** the daemon dropped its tokens since the return, or stopped, and the check of the get starts another
- **THEN** the get runs one `status`, after the checkout, and none before it
- **AND** the next get, whose daemon knows the token, runs none
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_token_the_fsmonitor_daemon_forgot_since_the_return_costs_a_proven_slot_one_status`)

#### Scenario: A daemon that knows the token
- **WHEN** the daemon vouches for one top-level file of the slot
- **THEN** the get runs the one `ls-files` and no `status` for it
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_return_and_get_beside_the_fsmonitor_daemon_of_the_slot`)

#### Scenario: No top-level file is tracked
- **WHEN** no top-level file of the slot is tracked, so none can tell
- **THEN** the index counts as one the fsmonitor does not vouch for
  [@test] crates/git-ops/src/lease_slot_test.rs (`an_index_without_a_top_level_file_is_not_vouched_for`)

#### Scenario: A slot without an fsmonitor
- **WHEN** the repository sets no `core.fsmonitor` or a false one, and no daemon of the pool watches the slot
- **THEN** the get runs no `ls-files`
  [@test] crates/git-ops/src/lease_slot_test.rs (`the_gits_of_a_slot_ask_an_fsmonitor_by_the_config`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_and_return`)

### Requirement: Get: An index lock no process owns is removed

An `index.lock` that no process owns (a git killed in the slot) MUST be removed before each `status` of the pool, which
would write no index beside it, and by a get, also where the slot is at the commit already. The checkout MUST wait for
the lock of a live process; a `status` MUST wait for it at most 3 s and go on.

#### Scenario: A killed git left the index lock
- **WHEN** a git killed in the slot left its `index.lock`
- **THEN** the get removes it and moves the slot
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_removes_the_index_lock_a_killed_git_left_in_the_slot`)

#### Scenario: A killed git left the index lock where nothing moves
- **WHEN** a git killed in the slot left its `index.lock`, and the slot is returned, or leased at the commit it is at
- **THEN** the return and the get remove it, so their `status` and the gits of the holder can write the index
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_and_a_get_that_moves_nothing_remove_the_index_lock_a_killed_git_left`)

#### Scenario: The index lock of a live process
- **WHEN** a live process holds the `index.lock` of the slot
- **THEN** the get waits for it

#### Scenario: A return beside the index lock of a live process
- **WHEN** a live process holds the `index.lock` of the slot for the whole return
- **THEN** the return goes on, and the lock stays
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_leaves_the_index_lock_of_a_live_process_in_place`)

### Requirement: Get: On macOS a new slot is an APFS clone of a template

On macOS a new slot MUST be an APFS clone (`created_by: "clone"`, `cloned_from`) of a template: a free slot of this
repository that the get passed over (one without a process first, among those a clean one first), marked `templating`
while it is cloned, else the source checkout. The template MUST be free again afterwards, and the source unchanged.

#### Scenario: A clone of the source
- **WHEN** no free slot was passed over
- **THEN** the new slot is a clone of the source checkout, and the source is unchanged
  [@test] crates/bd-lease/src/lease_test.rs (`a_new_slot_is_a_clone_of_the_source_without_its_local_work`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_of_a_new_slot_by_a_clone`)

#### Scenario: A clone of a free slot
- **WHEN** the get passed over a free slot
- **THEN** that slot is the template, marked `templating` while it is cloned, and free again afterwards
  [@test] crates/bd-lease/src/lease_test.rs (`a_new_slot_is_a_clone_of_a_free_slot`)

### Requirement: Get: A clone keeps only the ignored files of its template

The clone MUST get the `.git` file of a `worktree add --no-checkout --lock`, the template's index with the stat data of
the cloned files and refreshed with the default check, then `checkout --force --detach` to the source HEAD, the removal
of the untracked files and nested repositories (`clean -ffd`) and a clean `status`: of the template only its ignored
files reach the lease. The checkout MUST NOT write a tracked file that the clone kept unchanged.

#### Scenario: The local work of the template
- **GIVEN** a template with local changes, staged files, untracked files and ignored files
- **WHEN** the get clones it
- **THEN** only its ignored files reach the lease
  [@test] crates/bd-lease/src/lease_test.rs (`a_new_slot_is_a_clone_of_the_source_without_its_local_work`)

#### Scenario: A nested repository of the template
- **GIVEN** a template with an untracked nested repository (a `git init` inside it)
- **WHEN** the get clones it
- **THEN** the clean of the clone removes its copy, the slot is clean, and the template keeps its own
  [@test] crates/bd-lease/src/lease_test.rs (`a_clone_removes_a_nested_repository_of_its_source`)

#### Scenario: An unchanged tracked file
- **GIVEN** a tracked file of the template that the source HEAD does not change
- **WHEN** the get clones the template
- **THEN** the file of the slot keeps the birth time of the template, and a `status` that may write the index writes
  nothing
  [@test] crates/bd-lease/src/lease_test.rs (`a_clone_keeps_the_cloned_files_that_the_checkout_does_not_change`)

#### Scenario: The stat data without a hash
- **WHEN** the clone kept the mtime, the size and the mode of the file of an entry, and the entry is not racy
- **THEN** the entry takes the ctime, the device, the inode, the owner and the group of the file without a hash
- **AND** a symbolic link takes the stat data of the link itself, not of its target
- **AND** the index of a SHA-256 repository is read with its object ids of 32 bytes and its SHA-256 checksum
- **AND** a racy entry, an entry of another size, a split index, a sparse index or an unknown extension is left to the
  refresh, which hashes it; the extensions that cache stat data are dropped
  [@test] crates/git-ops/src/cloned_index_test.rs (`the_stat_data_of_the_copied_files_goes_into_the_index_without_a_hash`, `a_symbolic_link_takes_the_stat_data_of_the_link_and_not_of_its_target`, `a_sha256_index_takes_the_stat_data_of_the_copied_files`, `a_racy_entry_and_a_changed_file_are_left_to_the_refresh`, `a_stat_cache_goes_and_an_index_it_does_not_know_stays`)

#### Scenario: A prune while the clone is away
- **WHEN** a `worktree prune` runs beside the clone, the user's or a gc's
- **THEN** it never deletes the registration, which is unlocked once the clone is at its path
  [@test] crates/git-ops/src/lease_slot_test.rs (`a_prune_while_a_cloned_slot_is_away_keeps_its_registration_until_the_unlock`)

### Requirement: Get: A clone leaves out what the delete rules of the source delete

A clone MUST leave out the paths that the `delete` clean rules of the source delete, but for their `except` entries (a
rule below a kept entry applies too), a link among them as the link, and the `.git` of the template with them, so a new
slot starts as a returned one and a clone of a main checkout never copies its build output.

#### Scenario: The build output of a main checkout
- **WHEN** the get clones a main checkout whose `delete` rules name its build output (in idea-1 188 GB and 760,000
  files of `out/`, its `bazel-*` links into the output base of the main checkout among them)
- **THEN** the clone leaves those paths out
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_cloned_slot_leaves_out_what_the_delete_rules_delete`)

#### Scenario: The kept entries and the rules below them
- **WHEN** a left-out path has `except` entries, or a rule lies below a kept entry
- **THEN** the kept entries are cloned, and the rule below applies too
- **AND** the directories on the way to a left-out path are made anew and the rest of each is cloned entry by entry
  (`clonefile` with `CLONE_NOFOLLOW`); without such rules the whole tree is one `clonefile`
  [@test] crates/lease-pool/src/clone_dir_test.rs (`a_clone_leaves_out_the_skipped_paths_but_for_their_kept_entries`, `a_rule_below_a_kept_entry_applies_too`)

#### Scenario: A tracked file under a left-out path, and rules that can't be read
- **WHEN** a tracked file lies under a left-out path, or the rules file can't be read
- **THEN** the tracked file comes back with the checkout, and a rules file that can't be read clones everything

### Requirement: Get: A clone leaves out the linked worktrees and the pool inside its template

A clone MUST leave out whole, untracked or ignored, the linked worktrees of the repository inside its template, as the
`gitdir` files of the admin directories name them (read without git, for each clone), and the pool when it lies inside
the template: the copy of a linked worktree names the admin directory of the original, so a git in it would write the
index and HEAD of that worktree. A path left out whole MUST win over the `except` entries of a rule.

#### Scenario: A linked worktree inside the source
- **WHEN** the source holds a linked worktree of the repository, untracked (`.claude/worktrees/<name>`, where Claude
  Code makes them) or ignored
- **THEN** the clone leaves it out, the get passes, the slot is clean, and the worktree of the source stays registered
  with its index
- **AND** a worktree whose directory is gone, one outside the template and the template itself are none
  [@test] crates/bd-lease/src/lease_test.rs (`a_clone_leaves_out_the_linked_worktrees_inside_its_source`)
  [@test] crates/git-ops/src/lease_slot_test.rs (`the_worktrees_under_a_directory_are_those_its_admin_directories_name_below_it`)

#### Scenario: A path left out whole and by a rule
- **WHEN** a path is left out whole and by a rule with `except` entries
- **THEN** it is left out whole, in either order
  [@test] crates/lease-pool/src/clone_dir_test.rs (`a_path_left_out_whole_wins_over_its_kept_entries_in_either_order`)

#### Scenario: Another nested repository
- **WHEN** the template holds a nested repository that is no worktree of the repository
- **THEN** it is cloned, and the clean of the clone removes it when it is untracked; an ignored one stays as warm output,
  as an ignored worktree of another repository does

### Requirement: Get: A clone that fails falls back to a checkout

A clone that fails (another volume, no APFS, a file it can't read, not macOS) MUST leave nothing behind and fall back
to `git worktree add --no-checkout` and a full checkout (`created_by: "checkout"`).

#### Scenario: A failed clone
- **WHEN** the clone of a new slot fails
- **THEN** it leaves nothing behind and the slot is a full checkout
  [@test] crates/bd-lease/src/lease_test.rs (`a_clone_that_fails_falls_back_to_a_checkout`)

### Requirement: Get: A new slot keeps the name of the repository

A new slot MUST be `<pool>/<n>/<repository name>`, so the leaf directory keeps the name of the repository. The pool
directory MUST be `~/.branch-deck/pool/<repository name>-<8 hex digits of the SHA-256 of the canonical common dir>`,
or `branchdeck.leasePool` of the git config.

#### Scenario: The path of a new slot
- **WHEN** a get adds a slot
- **THEN** its path is `<pool>/<n>/<repository name>`
  [@test] crates/bd-lease/src/lease_test.rs (`a_free_slot_is_reused_after_master_was_rewritten_past_its_commit`)

#### Scenario: The name of the repository
- **WHEN** the pool names the repository
- **THEN** it takes the directory of its main worktree
  [@test] crates/lease-pool/src/lease_test.rs (`the_repository_name_is_the_directory_of_its_main_worktree`)

### Requirement: Get: Two gets never lease the same slot

Two gets at the same time MUST never lease the same slot: each records its lease as `preparing` under the pool lock
(`leases.lock`, not the repository lock), then moves its slot without the lock.

#### Scenario: Two gets at once
- **WHEN** two gets run at the same time
- **THEN** they lease different slots
  [@test] crates/bd-lease/src/lease_test.rs (`two_leases_never_get_the_same_slot`)

### Requirement: Get: A pool adds one slot at a time under the clones lock

A pool MUST add one slot at a time: a get that finds no free slot takes the clones lock (`clones.lock` beside the
state), reserves again under it, and holds it until its new slot is checked out or given back, never across the seed.
A get that holds the lock MUST keep it across the checks of each slot that its reserve under the lock gives it, so it
keeps its turn, and MUST release it once the slot is its own, before its checkout.

#### Scenario: Two gets that must add a slot
- **WHEN** a get must add a slot while another adds one
- **THEN** it waits for the clones lock and reserves again under it, so a slot a return freed meanwhile wins over a
  new one (`reused: true`)
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_get_that_must_add_a_slot_waits_for_the_one_that_adds_a_slot`)
  [@test] crates/bd-lease/src/lease_test.rs (`two_leases_never_get_the_same_slot`)

#### Scenario: The seed runs without the lock
- **WHEN** the new slot is checked out
- **THEN** the get releases the clones lock before it seeds the slot
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_get_seeds_its_new_slot_without_the_clones_lock`)

#### Scenario: A check under the lock finds work
- **GIVEN** a get that holds the clones lock and waits for the return of a slot under it
- **WHEN** the return frees the slot with a local change
- **THEN** the get keeps the lock across the `status` of that slot and adds a slot with no second wait
- **AND** the get behind it takes neither that slot nor the lock first
- **AND** under the lock a get runs one stop of the Bazel servers and one `status` for each free slot it is given, and
  at most two full checks of an idle lease (`IDLE_CHECKS_PER_GET`), each with the stop of the servers of its slot
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_dirty_slot_that_a_return_frees_under_the_lock_leaves_the_head_its_turn`)

### Requirement: Get: The files of Git LFS of a new slot are downloaded after the clones lock

Where the smudge of Git LFS downloads, the checkout of a new slot under the clones lock MUST write the pointers of its
files of LFS, so no filter of LFS runs under a lock of the pool, and the get MUST pull their content (`git lfs pull`,
killed after 10 min without progress) after the release of the clones lock, where the repository keeps objects of LFS.
A failed pull MUST fail the get and leave the slot unfinished, unless the repository skips download errors: then
`git lfs checkout` MUST follow.

#### Scenario: A new slot in a repository of Git LFS
- **GIVEN** a repository whose smudge filter of LFS downloads and that keeps objects of LFS
- **WHEN** a get adds a slot
- **THEN** no smudge filter runs while the clones lock, the lock of the pool's `worktree` commands or the pool lock is
  held, and `git lfs pull` runs once, after the release of the clones lock, before the seed
- **AND** a get that reuses the slot runs the smudge filter in its move, without a lock of the pool, and no pull
  [@test] crates/bd-lease/src/lfs_test.rs (`a_new_slot_gets_the_content_of_its_lfs_files_after_the_clones_lock`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_of_a_new_slot_with_files_of_git_lfs`)

#### Scenario: A pull that fails
- **WHEN** the `git lfs pull` of a new slot fails
- **THEN** the get fails, deletes the index of the slot and gives it back unfinished, so no get moves it by the diff,
  which would keep the pointers as the content, and the next get that adds a slot removes it
  [@test] crates/bd-lease/src/lfs_test.rs (`a_new_slot_whose_lfs_pull_failed_is_never_reused`)

#### Scenario: A repository without objects of Git LFS
- **GIVEN** the filter of LFS is configured for every repository (the system config of Git for Windows), and the
  repository keeps no objects of LFS
- **WHEN** a get adds a slot
- **THEN** its checkout runs no filter of LFS and no pull follows
  [@test] crates/bd-lease/src/lfs_test.rs (`a_repository_without_objects_of_git_lfs_pulls_nothing`)

#### Scenario: A filter that skips
- **WHEN** neither `filter.lfs.process` nor, without it, `filter.lfs.smudge` names a command, the command has
  `--skip`, or git's environment has a `GIT_LFS_SKIP_SMUDGE` that is true
- **THEN** the smudge of LFS does not download, and the checkout of a new slot runs the filter as git does
  [@test] crates/git-ops/src/lfs_test.rs (`the_smudge_of_git_lfs_downloads_unless_it_skips`)
  [@test] crates/git-ops/src/lfs_test.rs (`the_objects_of_git_lfs_are_where_lfs_storage_puts_them`)

#### Scenario: A repository that skips download errors
- **GIVEN** `lfs.skipdownloaderrors` is true, so the smudge writes the pointer of an object it can not download
- **WHEN** the `git lfs pull` of a new slot fails
- **THEN** the get logs the failure, `git lfs checkout` writes the content of what the store has, no lock of the pool
  held, the get goes on with the pointers of the rest, and the slot is reused, not dirty
  [@test] crates/bd-lease/src/lfs_test.rs (`a_repository_that_skips_download_errors_keeps_the_pointers_of_a_failed_pull`)
  [@test] crates/git-ops/src/lfs_test.rs (`a_repository_skips_download_errors_by_its_config_or_the_environment`)

#### Scenario: A pull that hangs
- **WHEN** a `git lfs pull` writes no line of progress for 10 minutes
- **THEN** it is killed with the processes it started, and the get fails as for a pull that failed
- **AND** a slow pull that writes its progress runs to its end, however long
  [@test] crates/git-ops/src/lfs_test.rs (`a_hung_lfs_pull_is_killed_once_it_makes_no_progress`)
  [@test] crates/git-ops/src/lfs_test.rs (`a_slow_lfs_pull_that_makes_progress_is_not_killed`)

### Requirement: Get: A slot freed while a get waits for the clones lock ends the wait

A slot freed while gets wait (by a return, or a get or a clean whose process is gone) MUST end the wait of the first
waiting get that has not tried it within about a second, while the holder still clones: that get reserves the slot
without the lock. A slot the get already tried (dirty, busy) MUST end no wait again: a dirty one freed meanwhile ends
it once, and the get marks it dirty and waits again.

#### Scenario: A slot freed during the wait
- **WHEN** a return frees a slot while a get waits for the clones lock
- **THEN** the get reserves that slot without the lock
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_slot_freed_while_a_get_waits_for_the_clones_lock_ends_the_wait`)

#### Scenario: A dirty slot freed during the wait
- **WHEN** a dirty slot is freed while a get waits
- **THEN** it ends the wait once, and the get marks it dirty and waits again
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_dirty_slot_freed_while_a_get_waits_ends_the_wait_once`)

### Requirement: Get: The gets that wait take their slots in the order they asked

A get that finds no free slot MUST enter a queue in the state of the pool. A free slot MUST go to the first waiting get
that has not tried it, an idle lease to the first waiting get that takes idle leases over and has not tried it, and a
get without a ticket MUST come after every waiting get. Only the first waiting get MUST wait for the clones lock. A
busy get and one without a heartbeat for 60 s MUST be passed over and keep their place.

#### Scenario: Three gets that wait
- **GIVEN** a get that adds a slot under the clones lock
- **WHEN** three gets start one after the other and find no free slot, in one process or in processes of their own
- **THEN** they take the clones lock and add their slots in the order they started
- **AND** a get behind another says so on stderr, `waiting behind the get of <holder> (pid <pid>, in the queue for
  <time>), <n> get(s) ahead`, when the wait starts, when the get right ahead changes and once a minute
  [@test] crates/bd-lease/src/clones_lock_test.rs (`three_gets_that_wait_take_the_clones_lock_in_the_order_they_asked`, `gets_of_other_processes_take_the_clones_lock_in_the_order_they_asked`)
  [@test] crates/lease-pool/src/get_queue_test.rs (`the_tickets_wait_in_the_order_they_entered_and_a_get_without_one_comes_last`)

#### Scenario: A freed slot
- **WHEN** a return frees a slot while gets wait
- **THEN** the first waiting get takes it at once, also while another get adds a slot, and the get behind it waits on
- **AND** a new get takes no free slot that a waiting get has not tried: it waits behind that get
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_slot_freed_while_the_head_adds_goes_to_the_next_waiting_get_at_once`, `a_new_get_does_not_pass_a_get_that_waits`)
  [@test] crates/lease-pool/src/get_queue_test.rs (`a_free_slot_goes_to_the_first_ticket_that_has_not_tried_it_and_an_idle_lease_to_one_that_takes_it_over`)

#### Scenario: An idle lease that turns quiet
- **WHEN** an idle lease turns quiet while gets wait and another get adds a slot
- **THEN** the first waiting get that takes idle leases over ends its wait and takes the lease over at once
- **AND** the get behind it does not take that lease
  [@test] crates/bd-lease/src/clones_lock_test.rs (`an_idle_lease_that_turns_quiet_while_gets_wait_goes_to_the_first_waiting_get_at_once`)

#### Scenario: A busy, a stale and a killed get
- **WHEN** a get ahead checks a slot it reserved, frees space without the clones lock, wrote no heartbeat for 60 s, or
  its process is gone
- **THEN** the queue passes it over
- **AND** the ticket of a gone process leaves the queue at the next write of a get, and the others wait at their place
  again by their time of entry once they wait and write their heartbeat
- **AND** a get that waits for a return or a clean under the clones lock is no busy get: it stays waiting and writes
  its heartbeat, so no get behind it takes the slot it waits for
  [@test] crates/bd-lease/src/clones_lock_test.rs (`the_ticket_of_a_killed_get_and_a_stale_one_are_passed_over`, `a_dirty_slot_that_a_return_frees_under_the_lock_leaves_the_head_its_turn`)
  [@test] crates/lease-pool/src/get_queue_test.rs (`a_busy_a_stale_and_a_gone_ticket_are_passed_over_and_only_a_gone_one_leaves`)

#### Scenario: A get that fails in the queue
- **WHEN** a get fails while it waits in the queue
- **THEN** its ticket leaves the queue
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_get_that_fails_while_it_waits_leaves_no_ticket`)

#### Scenario: A phase of a later brd
- **WHEN** a later brd writes a ticket with a phase that this brd does not know
- **THEN** this brd reads the state and passes that ticket over as a busy one
  [@test] crates/lease-pool/src/get_queue_test.rs (`a_ticket_of_a_phase_that_a_later_brd_wrote_is_passed_over_as_a_busy_one`)

#### Scenario: A brd without the queue
- **WHEN** a brd that knows no queue writes the state
- **THEN** it drops the queue and takes a free slot past the gets that wait
- **AND** each waiting get writes its ticket again at its next look, with its time of entry
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_waiting_get_writes_its_ticket_again_once_a_brd_without_the_queue_dropped_it`)

### Requirement: Get: A running return or clean keeps a get from adding a slot

Under the clones lock, with no free slot, a slot whose return or clean runs (a live process, `returning` or `cleaning`)
MUST NOT make the get add a slot: the get says so (`waiting for the return of <slot> (pid <pid>)`) and waits until that
return or clean ends, then reserves again: the slot it freed, else (the return failed, its process died) a new one. It
waits for each return or clean once.

#### Scenario: A running return
- **WHEN** a get finds no free slot and a return runs on a slot
- **THEN** it waits for the return and reserves the slot it freed
  [@test] crates/bd-lease/src/lease_test.rs (`a_running_return_reserves_the_slot_against_a_get`)

#### Scenario: A running clean
- **WHEN** `brd lease clean` cleans a slot
- **THEN** the slot is reserved against a get
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_slot_that_clean_cleans_is_reserved_against_a_get`)

#### Scenario: A failed return
- **WHEN** the return the get waited for failed, or its process died
- **THEN** the get adds a new slot
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_get_that_waited_for_a_failed_return_adds_a_slot`)

### Requirement: Get: A get that waits for the clones lock tells it

A get that waits MUST say so on stderr when the wait starts, when the holder or the slot it adds changes and once a
minute, naming the holder's command, pid and how long it holds the lock, and the new slot and the holder of its lease
once it reserved one, and MUST print how long it waited (`waited_for_clone_ms`, omitted when it waited for none).

#### Scenario: The messages of a wait
- **WHEN** a get waits for the clones lock
- **THEN** stderr names the holder's command, pid and how long it holds the lock, at the start, on a change and once a
  minute
- **AND** the answer prints `waited_for_clone_ms`
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_get_that_must_add_a_slot_waits_for_the_one_that_adds_a_slot`)

### Requirement: Get: A get that takes the clones lock moves the leftovers of killed clones into the trash

A get that takes the clones lock MUST move into the trash every number directory of its pool that no state of a pool
of the machine names and that holds only `<repository>.cloning`, which a get killed during its clone leaves; under that
lock no clone of the repository runs, so such a directory is no slot. It MUST tell the step and leave the trash to a
later sweep, never deleting it under the lock. An empty number directory, one that holds more, and every slot stay.

#### Scenario: The leftover of a killed clone
- **GIVEN** a number directory of the pool that holds only `<repository>.cloning`, an empty one and one that holds more
- **WHEN** a get takes the clones lock to add a slot
- **THEN** it moves the first into the trash and tells the step, and the others stay
- **AND** a get that reuses a free slot takes no clones lock and sweeps nothing
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_get_that_adds_a_slot_moves_the_leftovers_of_killed_clones_into_the_trash`)

### Requirement: Get: The wait for the clones lock lasts while its holder lives

The wait MUST last while the record of the holder (`clones.lock.holder`, as the repository lock writes it) names a live
process: a holder that is killed frees the lock with its process, on every platform; a lock no record names a live
holder of MUST be `locked` after the lock timeout.

#### Scenario: A killed holder
- **WHEN** the holder of the clones lock is killed
- **THEN** the lock is free with its process
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_killed_holder_frees_the_clones_lock_with_its_process`)

#### Scenario: A lock without a live holder
- **WHEN** no record names a live holder of the lock
- **THEN** the get is `locked` after the lock timeout

### Requirement: Get: The locks of the pool are taken in one order

The order of the locks MUST be `clones.lock`, `leases.lock`, `worktrees.lock`; a return and a clean MUST never take
the clones lock.

#### Scenario: A return beside a get that adds a slot
- **WHEN** a return or a clean runs while a get holds the clones lock
- **THEN** it does not wait for the clones lock

### Requirement: Get: A get prints each step on stderr as it starts

A get MUST print each step on stderr as it starts, with the time since the get began (`brd lease get: [<time>]
<step>`): the reserves, the waits, the stop of the Bazel servers, the replay of the file events of a slot, the `status`
of a slot, the delete of the trash, the clone, the refresh of its index, the checkout, the download of the files of
Git LFS, the seed and the `status` after a full checkout. The JSON goes to stdout at the end, its `steps` each with
when it started (`at_ms`).

#### Scenario: The steps of a get
- **WHEN** a get runs
- **THEN** its steps arrive on stderr in order and the JSON on stdout at the end
- **AND** the core tells the same steps to its caller (`LeaseGetParams::progress`)
- **AND** the answer lists them in that order, each with when it started
  [@test] crates/bd-lease/src/clones_lock_test.rs (`the_steps_of_a_get_arrive_in_order`)

#### Scenario: A step names when it started
- **WHEN** a step starts 3 min 12 s after the get began
- **THEN** its line is `brd lease get: [3 min 12 s] <step>`, so a slow step shows in the gap to the next line
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_step_on_stderr_names_when_it_started`)

### Requirement: Get: The worktree commands of the pool run one at a time

The `worktree` commands of the pool (the registration of a new slot, its unlock, the move of an adopt) MUST run one at
a time, under `worktrees.lock` beside the state, and without the pool lock, which no git holds for a get: git writes
the admin directory of a new worktree in several files, and a `worktree` command beside it reads them half written (an
empty `commondir`) and fails.

#### Scenario: A worktree command beside the registration of a new slot
- **WHEN** a get registers a new slot with `worktree add --no-checkout` and another `worktree` command of the pool runs
- **THEN** that command waits for `worktrees.lock`, and the slot gets its files after the lock, by a checkout or a
  clone
- **AND** two gets never register beside each other: the clones lock comes first
  [@test] crates/bd-lease/src/lease_test.rs (`two_leases_never_get_the_same_slot`, `no_worktree_command_of_the_pool_runs_beside_the_registration_of_a_new_slot`)

#### Scenario: An adopt that can't wait for the lock
- **WHEN** the move of an adopt can't wait for the lock
- **THEN** it is refused, naming it

### Requirement: Get: A get runs no worktree prune

A get MUST run no `worktree prune`: run beside the `worktree add` of another get, it deletes the admin directory that
add has just made, before git locks it, and that get fails. A new slot MUST be registered with `worktree add --force`,
which drops only a registration of its own path whose directory is gone (a slot deleted by hand).

#### Scenario: A slot deleted by hand
- **WHEN** a slot was deleted by hand
- **THEN** the next new slot takes that path
  [@test] crates/bd-lease/src/lease_test.rs (`a_slot_deleted_by_hand_gives_its_path_to_the_next_new_slot`)
  [@test] crates/git-ops/src/lease_slot_test.rs (`a_new_slot_takes_over_the_registration_of_a_slot_deleted_by_hand`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_of_a_new_slot_by_a_clone`)

### Requirement: Get: A get and a return take no repository lock

A get and a return MUST take no repository lock: a sync of the repository beside them (another agent's `brd sync`,
the app's) neither waits for them nor holds them, and the lease is cut at the HEAD that sync reads.

#### Scenario: A held sync
- **WHEN** a sync holds the repository beside a get and a return
- **THEN** they do not wait for it
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_and_a_return_beside_a_held_sync_do_not_wait_for_it`)

### Requirement: Get: The branch option creates the branch in the slot

`--branch <name>` (`-b`) MUST create the branch at the source HEAD and check it out in the slot, as the last git of the
get, after its detached checkout and its seed, in one ref transaction with HEAD (`attach_new_branch`), so a get that
fails leaves none; a branch that exists, also one made beside the get since its check, MUST be `branch_exists` (exit
4), an invalid name `invalid_arguments` (exit 2).

#### Scenario: A lease on a new branch
- **WHEN** a get runs with `-b` and a new name
- **THEN** the slot has the branch checked out at the source HEAD, and the branch stays after the return
  [@test] crates/bd-lease/src/lease_test.rs (`a_lease_on_a_new_branch_keeps_the_branch_after_the_return`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_of_a_new_slot_by_a_clone_on_a_new_branch`)

#### Scenario: A get that fails
- **WHEN** a get with `-b` fails after it reserved its slot (the add of a new slot, the pull of Git LFS)
- **THEN** no branch of that name exists
  [@test] crates/bd-lease/src/unfinished_test.rs (`a_get_whose_add_fails_removes_its_slot_and_leaves_no_branch`)
  [@test] crates/bd-lease/src/lfs_test.rs (`a_new_slot_whose_lfs_pull_failed_is_never_reused`)

#### Scenario: A branch that exists or an invalid name
- **WHEN** the branch exists, or its name is invalid
- **THEN** the get fails with `branch_exists` (exit 4), or `invalid_arguments` (exit 2)

### Requirement: Get: A get seeds the ignored files that worktreeinclude names

The get MUST copy into the slot the ignored files and directories that `.worktreeinclude` at the root of the source
names (`#` comments; a literal path, or a glob of `*`, `?` and `[…]` in its last component; always relative to the
root), and record them in the lease (`seeded`). A tracked file or one that git does not ignore MUST NOT be seeded.

#### Scenario: The seed and the return
- **WHEN** `.worktreeinclude` names ignored files
- **THEN** the get copies them and records them in `seeded`, and the return removes them
  [@test] crates/bd-lease/src/lease_test.rs (`the_seed_copies_the_included_ignored_files_and_the_return_removes_them`)

#### Scenario: Literal paths and globs
- **WHEN** a line is a literal path, or a glob of `*`, `?` and `[…]` in its last component
- **THEN** it names the paths it matches in that one directory
  [@test] crates/lease-pool/src/lease_test.rs (`the_seed_candidates_are_literal_paths_and_globs_of_one_directory`, `a_glob_matches_by_stars_question_marks_and_classes`)

### Requirement: Get: A failed get gives the slot back

A get that fails after it recorded the lease MUST give the slot back (free, or dropped when it was never added) and say
so in the message; it MUST never leave the lease `preparing`. A `preparing` lease whose process (its pid and start
time) is gone MUST be taken as free by the next get, on Windows too, which has no process scan but tells the start of a
process.

#### Scenario: A get that fails
- **WHEN** a get fails after it recorded the lease
- **THEN** the slot is free again, or dropped when it was never added, and the message says so
  [@test] crates/bd-lease/src/lease_test.rs (`a_failed_get_rolls_the_lease_back`)

#### Scenario: A preparing lease of a gone process
- **WHEN** the process of a `preparing` lease is gone
- **THEN** the next get takes the slot as free
  [@test] crates/bd-lease/src/lease_test.rs (`a_preparing_lease_of_a_gone_process_is_taken_by_the_next_get`)

### Requirement: Get: A get of a free slot runs a fixed number of git processes

A get of a free slot MUST run a fixed number of git processes: the repository, the source HEAD, the pool config, one
`status` unless the proof of the return spares it, one `fsmonitor--daemon status` when the proof recorded a daemon,
and the HEAD of the slot, plus one `reset` when the slot is at another commit. A return that finds the slot clean MUST
run one `check-ignore` more on macOS, for its proof.

#### Scenario: The git of a get and a return
- **WHEN** a get leases a free slot and its return runs
- **THEN** they run the fixed processes
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_and_return`)

#### Scenario: A slot written since its return
- **WHEN** a tracked file of a free slot was written since its return, with the same content
- **THEN** the get runs the one `status` on macOS too, finds the slot clean and reuses it
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_of_a_slot_written_since_its_return`)

### Requirement: Get: The process scan finds a process by its directory

The process scan MUST find a process by its working directory, compared by path components, or by the
`--workspace_directory` of a Bazel server, and leave out the session that runs `brd`: `brd`, its ancestors and every
process of a process group one of them is in (not the group of the init process). A recorded start time MUST tell a
process from a later one with the same pid, and the scan MUST tell a controlling terminal.

#### Scenario: A process in a directory and this process
- **WHEN** the scan looks into a directory
- **THEN** a process whose working directory is inside it is found, and this process and its group are left out
- **AND** a process runs only with the start time it was recorded with
  [@test] crates/sync-utils/src/process_scan_test.rs (`a_process_in_a_directory_is_inside_it_and_this_process_and_its_group_are_left_out`, `a_process_runs_only_with_the_start_time_it_was_recorded_with`)

#### Scenario: The session of brd
- **WHEN** a process is in a group of `brd` or one of its ancestors (the `jq` of `brd lease return | jq`, the
  `caffeinate` of the agent)
- **THEN** it does not keep the slot busy
- **AND** a background task of the agent leads a group of its own and still counts, as a command of the holder
  [@test] crates/bd-lease/src/lease_test.rs (`a_process_of_the_group_of_bd_does_not_keep_the_slot_busy`)

#### Scenario: A terminal and the path to an ancestor
- **WHEN** the scan reads a process in a session with a controlling terminal, one in a session without one, and the
  chain of parents of a process
- **THEN** only the first has a terminal
- **AND** the path to an ancestor names the processes between them, the parent first, and none for a process below
  another one with the pid of the ancestor
  [@test] crates/sync-utils/src/process_scan_test.rs (`a_process_has_a_terminal_only_when_its_session_has_one`, `the_path_to_an_ancestor_names_the_processes_between_them`)

### Requirement: Get: Background git, the fsmonitor daemon and caffeinate do not work in a slot

Three more processes MUST never count as working in a slot: git's background maintenance (a `git maintenance` or a
`git gc --auto` and every git below it in the parent chain, told by argv), which writes only the shared object store;
git's fsmonitor daemon (`git fsmonitor--daemon`, told by argv), which only watches the worktree; and `caffeinate`,
which holds a power assertion and opens no file.

#### Scenario: The ancestors, their groups and the three
- **WHEN** the scan finds git's maintenance, the fsmonitor daemon or `caffeinate` in a directory
- **THEN** they do not work in it, and a command `caffeinate` wraps is a process of its own and counts
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_session_is_the_ancestors_and_their_groups`, `git_maintenance_the_fsmonitor_daemon_and_caffeinate_do_not_work_in_a_directory`)

### Requirement: Get: The epoch of a slot is the lease it holds

The epoch of a worktree (`worktree_epoch`) MUST be the id of the lease its slot holds (`returned <n>` while free),
`NotASlot` for a worktree that is no slot, and `Unknown` when the files that tell cannot be read or parsed; it MUST be
read without git and without the lock of the pool, of each slot only its path, lease id, last return and reclaimed
lease. The app keeps what it records of a slot under it ([Onboarding](../../repository/onboarding/spec.md)).

#### Scenario: A slot leased again
- **WHEN** a slot is leased, returned and leased again
- **THEN** its epoch is each lease in turn, and that of its return between them; the main checkout has none
  [@test] crates/bd-lease/src/lease_test.rs (`the_epoch_of_a_slot_is_its_lease_and_changes_with_each_return_and_get`)

#### Scenario: A reclaim gives a number of an earlier free period
- **GIVEN** a slot returned with a number, leased, returned and leased again
- **WHEN** a reclaim gives it that first number again
- **THEN** its epoch is `returned <n> reclaimed <lease id>`, with the reclaimed lease, and none of its earlier free
  periods
  [@test] crates/lease-pool/src/lease_test.rs (`no_free_period_of_a_slot_has_the_epoch_of_an_earlier_one`)

#### Scenario: A state of a later build, and one that cannot be parsed
- **GIVEN** a later build wrote the state of the pool, with a state of a lease and a field this build does not know
- **THEN** the epoch of the slot is still its lease
- **AND** a state that cannot be parsed makes it `Unknown`, never `NotASlot`
  [@test] crates/bd-lease/src/lease_test.rs (`the_epoch_reads_a_state_of_a_later_build_and_is_unknown_for_one_it_cannot_parse`)

#### Scenario: A submodule, a separate git directory, a `.git` file that cannot be read
- **GIVEN** a submodule and a checkout of `git init --separate-git-dir`, whose `.git` files name a git directory without
  a `commondir`
- **THEN** their epoch is `NotASlot`, as the main checkout's, and a `.git` file that cannot be read makes it `Unknown`
  [@test] crates/bd-lease/src/lease_test.rs (`a_submodule_and_a_separate_git_directory_are_no_slot_and_an_unreadable_git_file_is_unknown`)

#### Scenario: A state of the same size and time
- **WHEN** a state of the pool is written over the one before with its size and its time
- **THEN** the epoch is read from the new state
  [@test] crates/bd-lease/src/lease_test.rs (`the_epoch_reads_a_state_anew_that_keeps_the_size_and_the_time_of_the_one_before`)

### Requirement: Return: A return frees the lease of the worktree

`brd lease return` MUST free the lease of the worktree of `--workspace` (default: of `-C`, else of the current
directory): remove the seeded paths (`removed`, each moved into the trash as a whole), detach HEAD when it is on a
branch (`detached_branch`, the branch stays), take out the mark of a sync in its git directory, first, and leave the
slot at its commit. A get that reuses a free slot MUST take out the mark too (an older build may have left it).

#### Scenario: The seeded paths go
- **WHEN** a lease with seeded paths is returned
- **THEN** the return removes them and names them in `removed`
  [@test] crates/bd-lease/src/lease_test.rs (`the_seed_copies_the_included_ignored_files_and_the_return_removes_them`)

#### Scenario: A lease on a branch
- **WHEN** the HEAD of the returned slot is on a branch
- **THEN** the return detaches it (`detached_branch`) and the branch stays
  [@test] crates/bd-lease/src/lease_test.rs (`a_lease_on_a_new_branch_keeps_the_branch_after_the_return`)

#### Scenario: A lease a sync marked
- **GIVEN** a sync in the lease marked its worktree synced
- **WHEN** the lease is returned and the slot leased again
- **THEN** the slot has no mark: a window that opens the new lease shows the Ready to Sync card
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_takes_out_the_mark_of_a_sync_in_the_lease`)

#### Scenario: A free slot an older return left marked
- **GIVEN** a free slot whose git directory still has the mark of a sync
- **WHEN** a get reuses it
- **THEN** the new lease has no mark: a window that opens it shows the Ready to Sync card
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_takes_out_the_mark_of_a_sync_in_the_lease`)

#### Scenario: Everything a lease left in the git directory of the slot
- **GIVEN** a lease left every file of its own in the git directory of its slot (`lease_state::LeasePaths::all`: the mark
  of a sync, of this build and of the build before, and the landed state)
- **WHEN** the lease is returned and the slot leased again, or a get reuses a free slot that still has them
- **THEN** the new lease inherits none of them, and their locks stay
  [@test] crates/bd-lease/src/lease_test.rs (`a_new_lease_of_a_slot_inherits_nothing_the_lease_before_left_in_its_git_directory`)
  [@test] crates/sync-core/src/lease_state_test.rs (`every_file_of_the_lease_goes_and_the_locks_stay`)

#### Scenario: A write of the lease before during the forget
- **GIVEN** a work of the lease before checked that the slot holds its lease and is about to write a file of the lease
- **WHEN** the return or the get of the next lease forgets the files of the lease right then
- **THEN** the forget waits for the write under the lock of the lease and takes out what it wrote, and a write after the
  forget sees the next lease and writes nothing
  [@test] crates/sync-core/src/lease_state_test.rs (`a_forget_between_the_check_of_a_write_and_the_write_takes_out_what_the_write_wrote`)

#### Scenario: A command that started under the lease before
- **GIVEN** `brd -C <slot>` started under one lease of the slot, from a directory outside the slot, which the process
  check of a return does not see
- **WHEN** the slot is returned and leased again before its sync writes
- **THEN** it writes nothing into the files of the next lease: no mark of a sync, no landed state; a command that
  starts under the next lease writes them
  [@test] crates/bd-lease/src/lease_test.rs (`a_command_in_a_slot_writes_nothing_of_the_lease_once_the_slot_holds_another`)

#### Scenario: A reclaim and a takeover that fails
- **GIVEN** a sync in an idle lease marked its worktree synced
- **WHEN** `brd lease reclaim --idle` returns it, or a get takes it over and its return fails, which gives the slot back
- **THEN** the slot has no mark
  [@test] crates/bd-lease/src/takeover_test.rs (`reclaim_takes_out_the_mark_of_a_sync_in_the_slot`, `a_takeover_that_fails_leaves_no_mark_of_a_sync_in_the_slot`)

### Requirement: Return: A lease id returns the slot that holds that lease

`--lease-id` without `--workspace` MUST return the slot that holds that lease when the worktree of `-C` (or of the
current directory) holds no lease or another one, so a coordinator returns the lease of another session from the
shared checkout. When no slot holds that lease, the return MUST be `no_lease` (exit 2) whose message names the lease,
not the checkout it ran in.

#### Scenario: A return by lease id from another checkout
- **WHEN** a coordinator runs `brd lease return --lease-id <id>` in the shared checkout
- **THEN** the slot that holds that lease is returned
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_by_lease_id_from_another_checkout_returns_the_slot_of_the_lease`)

#### Scenario: An id that no slot holds
- **WHEN** no slot holds the lease id: a lease returned already, or an id of no lease
- **THEN** the return is `no_lease`, and its message says that no slot of the pool holds the lease and that it was
  returned already or is no lease of this pool
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_by_lease_id_from_another_checkout_returns_the_slot_of_the_lease`, `a_return_refuses_unlanded_commits_a_dirty_tree_and_a_busy_slot`)

### Requirement: Return: A holder returns its one lease from any checkout

`brd lease return --holder <name>` MUST return the one lease of that holder (`--holder` of its get), from any checkout
of the repository, as `--lease-id` of it does. A holder of several leases MUST be refused (`invalid_arguments`, exit 2),
the message naming each id and slot and `next_steps` the return of each by its id; a holder of none is `no_lease`.

#### Scenario: One lease, several and none
- **WHEN** `brd lease return --holder <name>` runs in the shared checkout
- **THEN** the one lease of the holder is returned; several are refused with the return of each in `next_steps`, and
  none is `no_lease`
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_by_holder_returns_the_one_lease_of_the_holder`)

### Requirement: Return: A return refuses what the slot still holds

The return MUST refuse, with nothing changed: a worktree without a lease (`no_lease`, exit 2), another `--lease-id`
(`lease_mismatch`, exit 2), a process in the worktree (`slot_busy`, exit 4), HEAD with commits that no branch, tag or
remote branch holds (`unlanded_commits`, exit 4), an open resolve session of the slot (`resolve_in_progress`, exit 4),
and local changes (`dirty_worktree`, exit 4, `paths`). A refusal after `--stop-own` ended the commands of the holder
names them in its message.

#### Scenario: A busy slot
- **WHEN** a process of another session works in the worktree
- **THEN** the return refuses with `slot_busy`, `processes` [{`pid`, `command`, `argv` (at most 200 characters),
  `kind`: `bazel_server`, `holder` or `other`, `workspace`?}]
- **AND** the message names each with its argv, so no `ps` is needed to tell them

#### Scenario: Unlanded commits
- **WHEN** HEAD has commits that no branch, tag or remote branch holds
- **THEN** the return refuses with `unlanded_commits` and `commits`, the message naming `brd -C <dir> lease pick`

#### Scenario: An open resolve session
- **WHEN** the slot has an open resolve session
- **THEN** the return refuses with `resolve_in_progress`, as the next lease of the slot would find it
- **AND** the message names `brd update --continue` and `--abort`, and `--confirm-preserved` does not pass it

### Requirement: Return: The commits of the leased commit never count as unlanded

The commits of the commit the slot was leased at MUST never count as unlanded, also after a rewrite of master made them
unreachable.

#### Scenario: Master rewritten past the leased commit
- **GIVEN** a rewrite of master made the commit the slot was leased at unreachable
- **WHEN** the lease is returned
- **THEN** its commits do not count as unlanded
  [@test] crates/bd-lease/src/lease_test.rs (`a_free_slot_is_reused_after_master_was_rewritten_past_its_commit`)

### Requirement: Return: The unlanded check asks whether the source branch has every change

The question of the unlanded check is whether the branch of the source has every change of the slot. The get MUST
record the source checkout and its branch (none for a detached HEAD). When reachability finds commits, each MUST be
proven on the tip of that branch, on git objects only, without the lock and without the index of the shared checkout
(`lease_pool::landed_work`, the one rule of the return, the takeover and the reclaim), and only the commits no proof
finds are unlanded.

#### Scenario: A follow and a rewrite of master
- **WHEN** the work of the lease landed by a follow and master was rewritten
- **THEN** the return finds the work landed by content
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_after_a_follow_and_a_rewrite_of_master_finds_the_work_landed_by_content`)

#### Scenario: Only the commit the source branch lacks
- **WHEN** one commit of the lease is not on the source branch
- **THEN** the return refuses only that commit
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_refuses_only_the_commit_that_the_source_branch_lacks`)
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_refuses_unlanded_commits_a_dirty_tree_and_a_busy_slot`)

#### Scenario: The git of a return proven by the ladder
- **WHEN** the commit of a lease landed and a proof finds it
- **THEN** the return runs the git of the proofs
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_return_whose_commit_landed_by_the_ladder`)

### Requirement: Return: The proofs of the unlanded check

Each proof MUST run for the commits the one before left, in this order: the dry run of the pick, the patch id, the
same identity, the twin of `brd update`, the same author and subject, the folded fixup, the mapping note of a sync.

#### Scenario: The dry run of the pick
- **WHEN** a commit is of the range of a dry run of the pick (the fork point in the reflog of the branch, `git replay`
  onto its tip) that it would not pick
- **THEN** it is landed
  [@test] crates/git-ops/src/pick_test.rs (`a_dry_run_names_its_range_and_the_commits_it_would_pick`)
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_that_conflicts_opens_a_resolve_session_in_the_lease_and_lands_after_it`)

#### Scenario: A commit outside the range of the pick
- **WHEN** a fast-forward that a reset took back leaves the commit as its own fork point
- **THEN** the commit is outside the range of the pick and no commit the pick proved
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_after_a_pick_that_rolled_back_refuses_the_commit`, `a_lease_whose_home_was_reset_past_its_commits_is_not_landed`)

#### Scenario: The patch id
- **WHEN** a commit of the branch's side has the patch id of the commit
- **THEN** it is landed
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_rewords_its_landed_commit_from_its_lease`, `a_pick_without_follow_finds_the_reworded_commit_present_by_patch_id`)

#### Scenario: The same identity
- **WHEN** a commit of the branch of the same identity (author, author time, subject without the prefix) is its
  cherry-pick or changes the same lines
- **THEN** it is landed
  [@test] crates/git-ops/src/landed_pairing_test.rs (`interdiffs_compare_multiple_local_commits_to_the_same_upstream`)

#### Scenario: The twin of brd update
- **WHEN** a commit of the branch of the same identity has every changed line of the commit with its fixups (a
  conflict resolution, an autosquash), or every line it adds while the lines it removes and the twin does not are in no
  line of the file of the twin's parent (a removal of lines that another commit had rewritten or removed already:
  nothing is lost)
- **THEN** it is the twin of `brd update`, and the commit is landed
- **AND** a file there that is gone, binary or over 8 MiB proves nothing
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_finds_a_commit_that_landed_with_a_conflict_resolution`)
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_finds_a_commit_whose_twin_lacks_only_a_removal_master_made_before`)

#### Scenario: The same author and subject at another author time
- **WHEN** a commit of the branch of the same author and subject at another author time (made anew, a rebase that
  reset the author; the three newest) has a change that passes that twin check
- **THEN** it is landed, the subject only picking it
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_finds_a_commit_made_anew_by_its_author_and_subject`)

#### Scenario: A folded fixup
- **WHEN** a remaining autosquash commit (`fixup!`, `squash!`, or `amend!`, before or after a `(prefix)`, including
  chained markers, stacked prefixes whose leaf agrees, subject prefixes, and hash-prefix fixups whose pre-fold target is
  in `HEAD ^tip`) has a newest matching non-autosquash target on the branch after the lease source head
- **AND** that target covers every changed line of the fixup (or of a group of 2+ unproven fixups targeting it, none
  empty and requiring exact counts on lines touched in both directions or reverted modes) relative to its pre-fold
  target in `HEAD ^tip` when present, or by direct containment with unmatched removals on paths the target touched
  absent from both the target and its parent (when readable text up to 8 MiB, the parent allowed missing for a new file)
- **THEN** it is landed as `folded_fixup`, as `brd fold` leaves it
- **AND** an unfolded fixup that edits or deletes lines of its target, or an older target with the line when a newer
  matching target lacks it, stays unlanded; when no remaining commit is an autosquash commit the check runs no git
  process
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_counts_two_folded_fixups_as_landed_without_confirmation`, `a_folded_fixup_stays_unlanded_when_its_target_lacks_a_changed_line`, `a_folded_fixup_proof_is_named_in_the_return_output`, `a_return_counts_a_prefixed_fixup_picked_and_folded_into_its_target_as_landed`, `a_return_refuses_an_unfolded_prefixed_fixup_that_deletes_a_target_line`)
  [@test] crates/lease-pool/src/landed_work.rs (`newest_target_that_holds_every_changed_line_proves_a_folded_fixup`, `a_target_missing_a_changed_line_does_not_prove_a_folded_fixup`, `an_older_target_with_the_fixup_line_does_not_override_a_newer_target`, `prefixed_and_stacked_fixups_match_their_folded_target`, `hash_prefix_chained_squash_and_amend_fixups_resolve_and_prove`, `folded_fixup_editing_or_deleting_target_lines_and_shared_lines_is_proven`, `unfolded_deletion_or_edit_of_target_lines_stays_unlanded`, `partial_multi_fixup_folding_proves_only_the_folded_fixup`, `combined_multi_fixup_proves_when_second_fixup_edits_first_fixups_lines`, `multi_fixup_group_rejects_unfolded_cancellations_reverted_mode_and_empty_fixups`, `no_pre_fold_target_proves_removal_absent_from_target_and_parent`, `non_fixup_candidates_run_no_git_processes`)
  [@test] crates/git-ops/src/autosquash_targets_test.rs (`fixup_targets_by_subject_resolves_markers_prefixes_hashes_and_chains`, `fixup_targets_by_subject_requires_unique_four_digit_hash_prefix`, `find_folded_target_prefers_newest_matching_priority_and_skips_autosquash_commits`)
  [@test] crates/git-ops/src/landed_pairing_test.rs (`folded_fixup_diffs_with_pre_fold_target_handles_edits_deletions_shared_lines_and_groups`, `folded_fixup_diffs_without_pre_fold_distinguishes_covered_unmatched_removals_and_missing`, `folded_fixup_diffs_handles_mode_binary_and_empty_commits_conservatively`, `folded_fixup_diffs_handles_edge_cases_for_t_old`, `folded_fixup_diffs_rejects_multi_fixup_cancellations_reverted_modes_and_empty_piggybacks`)
  [@test] crates/git-ops/src/object_texts_test.rs (`blobs_by_id_or_by_path_and_only_text_ones`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_return_whose_prefixed_fixup_was_folded`)

#### Scenario: The mapping note of a sync
- **WHEN** the mapping note of a sync names a virtual copy of the commit on the branch, or one proven there so
- **THEN** it is landed
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_finds_a_commit_that_landed_by_its_virtual_copy`)

### Requirement: Return: Reachability decides alone where there is nothing to prove

Reachability MUST decide alone when it finds nothing (the fast path), when the source had no branch and when the branch
is gone; the output MUST say which check decided (`landed_check`, `landed_branch`) and name each commit the proofs
found landed with its proof (`landed`), and the refusal MUST say which check refused.

#### Scenario: The fast path, no branch and a branch that is gone
- **WHEN** reachability finds nothing, the source had no branch or the branch is gone
- **THEN** reachability decides alone, and `landed_check` says so

#### Scenario: The output of the proofs
- **WHEN** the proofs found commits landed
- **THEN** `landed` names each with its proof, and `landed_branch` the branch

### Requirement: Return: A return stops the Bazel servers of the slot

The return MUST find the Bazel servers of the slot (a process whose argv has `--workspace_directory=<dir>`, `<dir>` the
slot or inside it, such as `<slot>/community`), ask each to exit with SIGTERM once nothing else refuses, wait up to
30 s, and name them in `stopped_servers` (pid, workspace, output base). There MUST be no flag to keep a server: with
one, a return under a running server could never pass, the trap agents fell into.

#### Scenario: A server of the slot
- **WHEN** a Bazel server of the slot runs and nothing else refuses
- **THEN** the return stops it with SIGTERM and names it in `stopped_servers`
- **AND** the output base stays on disk: Bazel derives it from the workspace path, so a server serves only its slot,
  and the next lease of the slot gets the same one, with its disk action cache
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_stops_the_bazel_servers_of_the_slot`)
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_argv_comes_from_the_procargs_buffer_without_the_environment`)

### Requirement: Return: The repository declares the daemons of a slot

A repository MAY declare the daemons of its tools in a slot in `[slot]` of `.branchdeck.toml`: `servers`, which serve
only the slot, and `ignore`, which keep no slot busy. A rule `{ program = "<file name>", args = [...] }` MUST match a
process whose `argv[0]` has that file name (its command name without an argv) and whose other arguments start with
`args`, never a pattern of the command line. A process with a controlling terminal or an unknown start MUST match no
rule.

#### Scenario: A rule matches the program and its first arguments
- **GIVEN** `servers = [{ program = "language-daemon", args = ["guardian"] }]`
- **WHEN** a process runs `/opt/tools/bin/language-daemon guardian -- …`, another runs `language-daemon embedded`, and
  a third is `rg '/language-daemon guardian ' .`
- **THEN** only the first is a server of the slot
  [@test] crates/lease-pool/src/slot_config_test.rs (`a_rule_matches_the_file_name_of_the_program_and_the_first_arguments_never_a_text_of_the_line`)

#### Scenario: A shell of the user
- **WHEN** a process that a rule names has a controlling terminal, or its start is unknown
- **THEN** no rule declares it
  [@test] crates/lease-pool/src/slot_config_test.rs (`a_process_with_a_terminal_or_without_a_known_start_is_never_declared`)

### Requirement: Return: A declared server in its exec is told by its argv

The process scan MUST read again the argv of a process of the user that it could not read, as of one in its exec,
until it reads, the process is gone or another one has its pid, or the wait of the scan (1 s in all) runs out. A rule
of `[slot]` MUST then tell the process by its argv, never by the name of its executable while its argv did not read.

#### Scenario: A server in its exec
- **WHEN** a scan reads a process of the slot in its exec, whose argv does not read yet on macOS
- **THEN** the scan reads its argv again until it reads, so a declared server is a server of the slot, not `other`
- **AND** a process that is gone meanwhile is read no more
  [@test] crates/sync-utils/src/process_scan_test.rs (`a_process_whose_argv_does_not_read_in_its_exec_is_read_again`, `a_process_gone_while_its_argv_does_not_read_is_read_no_more`)

### Requirement: Return: The daemons of a slot are read from the main worktree

The `[slot]` table MUST be read from the main worktree of the repository of the pool, never from a slot, whose file the
last lease may have changed; a bare repository declares nothing. A table that does not parse (an unknown key, a rule
that is no table, a `program` with a directory) MUST declare nothing, the return naming why in `config_warning`; the
`[lease]` rules stay in force, and another table stays unread.

#### Scenario: Where the table is read
- **WHEN** `.branchdeck.toml` of the main worktree has `[slot]` beside `[lease]`, or a `[slot]` that does not parse
- **THEN** the first declares its rules and the `[lease]` rules stay in force; the second declares nothing, with the
  reason as the warning
  [@test] crates/lease-pool/src/slot_config_test.rs (`the_slot_table_declares_servers_and_ignored_processes_beside_the_lease_rules`, `an_unknown_key_or_a_program_with_a_directory_is_an_error`, `the_table_is_read_from_the_main_worktree_of_the_pool_and_one_that_does_not_parse_declares_nothing`)

### Requirement: Return: A return stops the servers the repository declares

The return, the get of a free slot, the takeover, the reclaim and the trim MUST stop a process of the slot that
`[slot] servers` declares as a Bazel server of it: SIGTERM once nothing else refuses, while its pid has the start of
the scan, a wait of up to 30 s for every declared server, its `rule` and `argv` in `stopped_servers`. Only one whose
parent is no declared server MUST be signalled. A process below it that no rule declares MUST keep the slot busy.

#### Scenario: A guardian with its router
- **WHEN** a declared guardian with a declared router below it works in the slot, and nothing else refuses the return
- **THEN** the return signals the guardian, which ends the router, names both in `stopped_servers` with their rules,
  and frees the slot
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_stops_the_declared_servers_of_the_slot_and_leaves_an_ignored_daemon`)

#### Scenario: The work of a declared server
- **WHEN** a process that no rule declares runs below a declared server in the slot
- **THEN** the return refuses as `slot_busy`, the server `kind: slot_server`, and no process is signalled
  [@test] crates/bd-lease/src/lease_test.rs (`the_work_of_a_declared_server_keeps_the_slot_busy_and_nothing_is_signalled`)

#### Scenario: A declared server that does not exit
- **WHEN** a declared server ignores SIGTERM
- **THEN** the return refuses as `slot_busy` after the wait, each server `kind: slot_server`, the message saying it did
  not exit on SIGTERM
  [@test] crates/bd-lease/src/lease_test.rs (`a_declared_server_that_does_not_exit_or_comes_back_keeps_the_slot_busy`)

#### Scenario: A free slot
- **WHEN** a get reuses a free slot, or a trim deletes one, with a declared server and an ignored daemon in it
- **THEN** it stops the server and leases or deletes the slot; the daemon gets no signal
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_stops_the_declared_server_of_a_free_slot_and_leases_it`)
  [@test] crates/bd-lease/src/trim_test.rs (`a_free_slot_with_only_declared_daemons_in_it_goes`)

### Requirement: Return: An ignored daemon keeps no slot busy

A process that `[slot] ignore` declares MUST keep no slot busy and MUST never be signalled. A listing of the processes
of a slot (`brd lease status --processes`, a refusal) MUST name it `kind: ignored`, and a declared server `kind:
slot_server`, each with its `rule`. Without a process scan (Windows) no declared process is found.

#### Scenario: An ignored host
- **WHEN** a host of the user that `[slot] ignore` declares works in the slot beside a declared server
- **THEN** `brd lease status --processes` names it `ignored` and the server `slot_server`, and the return frees the
  slot and leaves the host running
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_stops_the_declared_servers_of_the_slot_and_leaves_an_ignored_daemon`)

### Requirement: Return: A return scans the slot again after it stopped servers

A return that stopped a server of the slot MUST scan the processes once more before it acts on the slot, and refuse as
`slot_busy` with any process there but an ignored one: a supervisor may start a server again as it ends, and the reset
of the slot would run under it.

#### Scenario: A server that comes back
- **WHEN** a declared server ends on SIGTERM and another one starts in the slot as it ends
- **THEN** the return refuses as `slot_busy`, naming the new one `kind: slot_server`, and the lease stays `ready`
  [@test] crates/bd-lease/src/lease_test.rs (`a_declared_server_that_does_not_exit_or_comes_back_keeps_the_slot_busy`)

### Requirement: Return: A return signals no other process

The return MUST NOT signal any other process than the servers of the slot (its Bazel servers and the roots of `[slot]
servers`): any other process in the slot refuses as `slot_busy` before a server is signalled, and the message says
that the return stops the servers itself. Only `--stop-own` MUST end a process, and only a command of the holder. A
server that does not exit MUST keep the slot busy (`slot_busy`, the message saying it did not exit on SIGTERM, on
`bazel shutdown` on Windows).

#### Scenario: Another process and a server that does not exit
- **WHEN** another process is in the slot, or a server does not exit within 30 s
- **THEN** the return refuses as `slot_busy`, and no other process is signalled
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_signals_no_other_process_and_a_server_that_does_not_exit_keeps_the_slot_busy`)

### Requirement: Return: A refusal names where a daemon of the slot is declared

When a process that is no command of the holder, no server and not ignored keeps the slot busy, the message MUST say
that a daemon that serves only the slot is declared in `[slot]` of `.branchdeck.toml` in the main worktree, to ask the
user, and never to kill it.

#### Scenario: A process of another session
- **WHEN** a process of another session is in the slot
- **THEN** the message names `[slot]` and tells to ask the user, never to kill it
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_signals_no_other_process_and_a_server_that_does_not_exit_keeps_the_slot_busy`)

### Requirement: Return: A command of the holder is told from another session's

A process in the slot MUST be a command of the holder when the `brd` of the return and the process both run below the
holder process of the lease (`holder_pid`, `holder_started`), its start is known, and the root of its tree (the
farthest process of the slot below the holder) has no controlling terminal, as an agent's command has none. Every other
process MUST be `other`: another session's, an orphan, a tab of a terminal, or seen by a coordinator or a resumed
session.

#### Scenario: A background command of the holder
- **WHEN** a background command of the agent that holds the lease works in the slot, and the return runs without
  `--stop-own`
- **THEN** it refuses as `slot_busy`, the command `kind: holder`, the message naming `--stop-own` once its output is no
  longer needed, nothing signalled
  [@test] crates/bd-lease/src/lease_test.rs (`a_background_command_of_the_holder_is_named_holder_and_keeps_the_slot_without_stop_own`)

#### Scenario: A terminal and a caller that is not the holder
- **WHEN** a command whose session has a controlling terminal is in the slot, or a `brd` that the holder does not run
  returns the lease
- **THEN** each process is `kind: other`
  [@test] crates/bd-lease/src/lease_test.rs (`a_command_with_a_terminal_stays_other`, `a_caller_that_is_not_the_holder_sees_other`)

### Requirement: Return: A slot busy only with commands of the holder names the return that ends them

A `slot_busy` of a return whose processes are commands of the holder (`kind: holder`) beside only servers of the slot
and ignored processes MUST name `brd lease return --workspace <slot> --stop-own` as the first of `next_steps`; with a
process of another session it MUST name none.

#### Scenario: Only commands of the holder
- **WHEN** a background command of the holder is the only process in the slot, and the return runs without `--stop-own`
- **THEN** `next_steps` starts with the return with `--stop-own`
  [@test] crates/bd-lease/src/lease_test.rs (`a_background_command_of_the_holder_is_named_holder_and_keeps_the_slot_without_stop_own`)

#### Scenario: A process of another session
- **WHEN** a process of another session is in the slot beside them
- **THEN** `next_steps` is empty
  [@test] crates/bd-lease/src/lease_test.rs (`stop_own_never_ends_a_process_of_another_session`)

### Requirement: Return: `--stop-own` ends the commands of the holder

`brd lease return --stop-own` MUST end each tree of the commands of the holder in the slot, its root last, only once
nothing else refuses the return, then check the slot again without them, ending nothing more, and name what it ended
in `stopped_processes` [{`pid`, `command`, `argv`}]. With a process of another session in the slot it MUST end nothing.

#### Scenario: The return ends the command
- **WHEN** the return runs with `--stop-own`
- **THEN** the shell of the command and what it started end, and the slot is free, `stopped_processes` naming them
- **AND** the return checks the slot again after the kill, its git once more
  [@test] crates/bd-lease/src/lease_test.rs (`stop_own_ends_the_trees_of_the_holder_and_returns_the_slot`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_return_that_stops_a_command_of_the_holder`)
  [@test] crates/sync-utils/src/process_tree_test.rs (`a_running_tree_of_another_parent_is_killed_with_its_root`)

#### Scenario: What `--stop-own` never ends
- **WHEN** a process of another session is in the slot, or another check refuses the return
- **THEN** the return refuses, and no process is signalled
  [@test] crates/bd-lease/src/lease_test.rs (`stop_own_never_ends_a_process_of_another_session`, `stop_own_stops_nothing_when_a_check_refuses`)

### Requirement: Return: Without a process scan the servers are found by their output base

Where no process scan runs (Windows), the return, the get of a free slot, the takeover and the reclaim MUST find the
Bazel servers of the slot by their output base; other processes MUST stay unchecked (`processes_checked: false`), and
no server that `[slot] servers` declares is found.

#### Scenario: A server told by its output base
- **GIVEN** a workspace that is the slot or a directory right in it with `MODULE.bazel`, `WORKSPACE.bazel` or
  `WORKSPACE`
- **WHEN** its `bazel-out` link (`<ws>/bazel-out`, or `<ws>/out/bazel-out` with `--symlink_prefix=out/bazel-`; a
  junction or a symlink, never a directory) names `<output base>/execroot/<name>/bazel-out`
- **AND** the pid in `<output base>/server/server.pid.txt` runs and started before the file was written
- **THEN** that pid is a server of the slot
  [@test] crates/lease-pool/src/bazel_servers_test.rs (`a_server_is_told_by_the_pid_file_of_the_output_base_its_bazel_out_link_leads_to`)

#### Scenario: No running pid or no link
- **WHEN** the pid is gone, or the system gave it to a later process, or the link of a workspace is missing or named
  otherwise
- **THEN** there is no server, and a server of that workspace keeps running
  [@test] crates/lease-pool/src/bazel_servers_test.rs (`no_server_is_told_without_a_running_pid_of_the_pid_file`)

### Requirement: Return: A server told by its output base is asked to shut down

Each server told by its output base MUST be asked to exit with `bazel --output_base=<output base> shutdown` in its
workspace, without a console window and killed after the 30 s, the shutdowns of the servers of the slot side by side,
each with the whole 30 s, then waited for as SIGTERM is elsewhere; the pid itself MUST never be signalled.

#### Scenario: A server that exits
- **WHEN** a server exits on its shutdown
- **THEN** `stopped_servers` names it (pid, workspace, output base)
  [@test] crates/lease-pool/src/bazel_servers_test.rs (`the_stop_of_a_server_told_by_its_output_base_names_it_stopped`)

#### Scenario: A server that does not exit
- **WHEN** a server does not exit when asked
- **THEN** it is not stopped and keeps the slot busy
  [@test] crates/lease-pool/src/bazel_servers_test.rs (`a_server_that_does_not_exit_when_asked_is_not_stopped`)

#### Scenario: Several servers
- **WHEN** the slot has several servers
- **THEN** their shutdowns run side by side
  [@test] crates/lease-pool/src/bazel_servers_test.rs (`the_bazel_shutdowns_of_the_servers_run_side_by_side`)

### Requirement: Return: Bazel is found as cmd finds it

`bazel` MUST be found as `cmd` finds it: by the directories of the `PATH` and, on Windows, the extensions of `PATHEXT`
(`bazel.exe`, a `bazel.cmd` of an npm Bazelisk, a `bazel.bat`), which `CreateProcess` alone does not try.

#### Scenario: A bare program
- **WHEN** the stop runs `bazel`
- **THEN** it is found by the path and the extensions of `PATHEXT`
  [@test] crates/lease-pool/src/bazel_servers_test.rs (`a_bare_program_is_found_by_the_path_and_the_extensions_of_pathext`, `the_stop_of_a_server_told_by_its_output_base_names_it_stopped`)

### Requirement: Return: A bazel shutdown that can't run or fails is not waited for

A `bazel shutdown` that can't run (no `bazel` there, a program that does not start) or that fails (a non-zero exit,
killed at the timeout) MUST NOT be waited for: its server, unless it exited anyway, keeps the slot busy as one that
does not exit. Its pid MUST still never be signalled.

#### Scenario: A shutdown that cannot run or fails
- **WHEN** the shutdown of a server cannot run or fails
- **THEN** its process in the refusal (`slot_busy` of a return; the `busy` skip of a get or a reclaim) has
  `stop_error`, the error naming the program, which the message words too
  [@test] crates/lease-pool/src/bazel_servers_test.rs (`a_bazel_shutdown_that_cannot_run_or_fails_says_why_and_names_the_program`, `a_server_whose_bazel_shutdown_cannot_run_or_fails_is_named_running_with_why`)

### Requirement: Return: Background maintenance of git keeps no slot busy

git's background maintenance in the slot MUST keep neither a return nor a get from it, and the return names its pids
(`maintenance`): a commit in a slot starts `git maintenance run --auto --detach`, whose repack keeps the slot as its
working directory for minutes in a large repository (2 to 17 minutes in idea-1) and writes only the shared object
store.

#### Scenario: A repack in the slot
- **WHEN** a `git maintenance run --auto --detach` runs in the slot
- **THEN** the slot is not busy, and the return names its pids in `maintenance`
  [@test] crates/bd-lease/src/lease_test.rs (`git_maintenance_keeps_no_slot_busy_and_is_named`)

### Requirement: Return: The detach of HEAD is retried while gc holds HEAD.lock

While a `gc --auto` holds `HEAD.lock` of the slot (`pack-refs`, `reflog expire`), the detach of HEAD MUST be retried
for up to 10 s; the lock MUST be told by its file, never by the words of git's error.

#### Scenario: A gc holds HEAD.lock
- **WHEN** a `gc --auto` holds `HEAD.lock` of the slot as the return detaches HEAD
- **THEN** the return retries the detach for up to 10 s

### Requirement: Return: The return starts the maintenance the git config asks for

With `branchdeck.leaseMaintenance` true in the git config, the return MUST start `git maintenance run --auto --detach`
in the common dir once the slot is free, before it empties the trash, and say so (`maintenance_started`); a failed
start never fails the return. Without the setting the return MUST start none.

#### Scenario: A return with the setting
- **GIVEN** `branchdeck.leaseMaintenance` true, for a repository whose `maintenance.auto` is false, so that no commit
  or fetch in a slot starts a repack while a session works there (idea-1)
- **WHEN** a return frees the slot
- **THEN** it starts the maintenance in the common dir, and the repack runs between leases, only when its thresholds
  passed (`--auto`)
- **AND** the detached run keeps no slot as its working directory
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_starts_the_maintenance_that_branchdeck_lease_maintenance_asks_for`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_return_that_starts_the_maintenance`)
  [@test] crates/sync-utils/src/process_scan_test.rs (`git_maintenance_is_the_maintenance_and_the_gits_it_starts`)

### Requirement: Return: A maintenance lock that a killed run left does not turn the maintenance off

Before a return, a give-back or an ingest starts git's maintenance, it MUST remove an `objects/maintenance.lock` older
than 24 h that no process owns (none has it open, no `git maintenance` and no `git gc` runs), as git's own run finds it,
does nothing and exits with 0. Every other lock MUST stay, and then no maintenance is started or told as started.

#### Scenario: The lock of a killed run
- **WHEN** the lock is older than 24 h and no process owns it
- **THEN** it is removed (`maintenance_lock` has the state `removed`), and the maintenance starts
  [@test] crates/git-ops/src/deferred_maintenance_test.rs (`a_maintenance_lock_older_than_a_day_that_no_process_owns_goes_and_the_maintenance_starts`)

#### Scenario: The lock of a run that goes on
- **WHEN** the lock is younger than 24 h
- **THEN** it stays, no other maintenance starts, and `maintenance_lock` is not set
  [@test] crates/git-ops/src/deferred_maintenance_test.rs (`a_maintenance_lock_younger_than_a_day_stays_and_nothing_starts`)

### Requirement: Return: An old maintenance lock is named

The return MUST name a maintenance lock older than 24 h in `maintenance_lock` (`path`, `age_s`, and `state`: `removed`,
`kept`, or `unchecked` where the processes can't be told), and the supervisor of a run of `brd-host` MUST log it.

#### Scenario: An old lock that a process may own
- **WHEN** the lock is older than 24 h and a process has it open, or a git maintenance of any repository runs
- **THEN** it stays (`kept`), and no maintenance starts
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_names_an_old_maintenance_lock_and_starts_none_while_a_maintenance_may_own_it`)
  [@test] crates/git-ops/src/deferred_maintenance_test.rs (`an_open_maintenance_lock_is_owned`)

#### Scenario: The processes can't be told
- **WHEN** the system tells no list of the processes (Windows, a sandbox)
- **THEN** the lock stays (`unchecked`), and no maintenance starts
  [@test] crates/git-ops/src/deferred_maintenance_test.rs (`an_old_maintenance_lock_that_a_process_owns_or_that_can_not_be_checked_stays`)

### Requirement: Return: A return reserves the slot before it changes anything

Once its checks passed, the return MUST reserve the slot before it changes anything: under the pool lock, with CAS on
the lease id, the lease becomes `returning`, and a get MUST pass the slot over. A failed return gives the lease back as
`ready`; a `returning` lease whose process is gone is abandoned.

#### Scenario: A get beside a running return
- **WHEN** a get runs while a return acts on the slot
- **THEN** the get passes the slot over
  [@test] crates/bd-lease/src/lease_test.rs (`a_running_return_reserves_the_slot_against_a_get`)

### Requirement: Return: A repeated return joins the first

A repeat MUST join, never fail: a second return of the lease meanwhile waits for the first and answers `joined: true`
once it freed the slot (it returns the lease itself once the first failed or its process died); a return whose lease
another return gave back meanwhile answers `joined: true` and MUST change nothing of the next lease.

#### Scenario: A retry while the first acts on the slot
- **WHEN** a return is retried while the first acts on the slot
- **THEN** it waits for the first and answers `joined: true`
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_retried_while_the_first_acts_on_the_slot_waits_for_it_and_answers_joined`)

#### Scenario: A return that a retry overtook
- **WHEN** another return gave the lease back meanwhile (a get may have leased the slot again)
- **THEN** the return answers `joined: true` and changes nothing of the next lease, also when one of its checks refused
  the next holder's slot
- **AND** a `joined` answer has empty lists, and no `landed_check` when the return checked nothing
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_that_a_retry_overtook_answers_joined_and_leaves_the_next_lease_of_the_slot_alone`)

### Requirement: Return: Confirm preserved gives up the commits and discards the changes

`--confirm-preserved` MUST give up the unlanded commits (`given_up`) and discard the local changes (`discarded`) with
`reset --hard HEAD` and the removal of the untracked files: the ignored files stay. The slot MUST hold its commit's tree
and what the commit's own ignore rules ignore, so an untracked `.gitignore` goes before the `clean -fd`, which would
delete it and keep the file it hid.

#### Scenario: A confirmed return
- **WHEN** a return refused for unlanded commits or local changes runs again with `--confirm-preserved`
- **THEN** it gives up the commits and discards the changes, the ignored files staying
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_refuses_unlanded_commits_a_dirty_tree_and_a_busy_slot`)

#### Scenario: An untracked gitignore
- **WHEN** an untracked `.gitignore` hides a file
- **THEN** the discard removes the file it hid too
  [@test] crates/bd-lease/src/lease_test.rs (`a_confirmed_return_discards_the_file_an_untracked_gitignore_hid`)

### Requirement: Return: Every discard of a slot removes the untracked files in passes

Every discard of a slot (a return, a takeover, a reclaim, the give-back of a host slot) and the clean of a clone MUST
remove the untracked files so: a `status` in the untracked mode of the repository lists them, with none no `clean`
runs, and after a `clean` one more `status` MUST find none (at most four passes), else it fails naming a path. The
clean of a clone MUST run `clean -ffd`, which removes its nested repositories; a discard `clean -fd`, which keeps the
holder's, which no patch keeps.

#### Scenario: The clean of a clone
- **WHEN** a template has an untracked `.gitignore`
- **THEN** the clone is clean
  [@test] crates/bd-lease/src/lease_test.rs (`a_clone_of_a_template_with_an_untracked_gitignore_is_clean`)

#### Scenario: A nested repository in a clone and in a discard
- **WHEN** a cloned slot or a discarded one holds an untracked nested repository
- **THEN** the clean of the clone removes it, and the discard keeps it and fails naming its path
  [@test] crates/git-ops/src/lease_slot_test.rs (`the_clean_of_a_clone_removes_a_nested_repository_and_a_discard_names_it`)

#### Scenario: The git of a discard
- **WHEN** a host slot is given back, or a new slot is cloned
- **THEN** the discard runs its `status` and runs no `clean` when it lists none
  [@test] crates/bd-cli/src/process_budget_test.rs (`the_host_slots_lend_give_back_and_shrink`, `a_lease_get_of_a_new_slot_by_a_clone`)

### Requirement: Return: A return cancels the runs of brd-host that the lease leaves

Every end of a lease (a return, `pick --return`, a takeover, a reclaim) MUST cancel each run of brd-host of the slot
without an end (`<run>.host` without `<run>.end.json` in its run records) before it changes the slot, through
`brd-host cancel-unfinished --json --max 5s` beside the binary. A host that does not answer MUST hold the end for at
most 8 s; the end MUST go on and name the runs in `cancelled_runs` and `uncancelled_runs`.

#### Scenario: A return with runs that have no end
- **GIVEN** the slot of a lease has a run that ended and two runs without an end
- **WHEN** the lease is returned, alone or by `brd lease pick --return`
- **THEN** the return runs `brd-host cancel-unfinished --json --max 5s` in the slot before it takes the notes out of it
- **AND** `cancelled_runs` names each cancelled run with its host and the answer of its agent, and `uncancelled_runs`
  each other run with its host, its code and its message, and the slot is free
  [@test] crates/bd-lease/src/lease_host_runs_test.rs (`a_return_cancels_the_runs_of_brd_host_that_the_lease_leaves_before_it_changes_the_slot`, `a_pick_with_return_cancels_the_runs_that_the_lease_leaves`)
  [@test] crates/lease-pool/src/host_cancel_test.rs (`the_unfinished_runs_are_the_records_of_a_host_without_an_end`, `the_cancel_runs_brd_host_in_the_slot_only_for_a_run_without_an_end`)

#### Scenario: Only the runs without an end are cancelled on a real agent
- **GIVEN** a lease whose slot has a run that ended, a run that waits on an agent with no client, and a run of a host
  that takes the connection and never answers
- **WHEN** the lease is returned
- **THEN** only the waiting run is cancelled, and it ends on its host; the record of the ended run stays
- **AND** the silent host keeps its run with `timed_out`, and the return ends within the bound of the cancel
  [@test] crates/bd-host/tests/cli.rs (`a_return_of_a_lease_cancels_only_its_runs_without_an_end_and_a_silent_host_holds_it_within_the_bound`)

#### Scenario: A takeover and a reclaim
- **WHEN** a get takes over an idle lease, or `brd lease reclaim --idle` returns one, whose slot has runs without an end
- **THEN** the end cancels them as a return does, and `took_over` of the get or the entry of `reclaimed` names them in
  `cancelled_runs` and `uncancelled_runs`
  [@test] crates/bd-lease/src/lease_host_runs_test.rs (`a_takeover_and_a_reclaim_cancel_the_runs_that_the_old_lease_leaves`)

#### Scenario: A slot without such a run
- **WHEN** the runs of the slot all ended, or the slot has no run records
- **THEN** the end starts no `brd-host`, and its answer has no `cancelled_runs` and no `uncancelled_runs`
  [@test] crates/bd-lease/src/lease_host_runs_test.rs (`a_return_cancels_the_runs_of_brd_host_that_the_lease_leaves_before_it_changes_the_slot`)
  [@test] crates/lease-pool/src/host_cancel_test.rs (`the_cancel_runs_brd_host_in_the_slot_only_for_a_run_without_an_end`)

#### Scenario: No brd-host, or one that fails
- **WHEN** no `brd-host` is beside the binary, the child does not end within its `--max` and 3 s, or it answers no
  JSON
- **THEN** each run without an end stays in `uncancelled_runs` with `no_brd_host`, `timed_out` or `brd_host_failed`
  and the command `brd-host cancel <host> <run>`, and the end goes on
  [@test] crates/lease-pool/src/host_cancel_test.rs (`without_a_brd_host_the_runs_stay_with_the_command_that_cancels_each`, `a_brd_host_that_hangs_or_answers_no_json_leaves_each_run`)

#### Scenario: A process that inherits the pipes of the child
- **WHEN** the child exits while a process that it or another thread of the caller started holds its stdout open
- **THEN** the end reads the pipes for a moment after the exit, not to their end, and goes on
  [@test] crates/lease-pool/src/host_cancel_test.rs (`a_process_that_inherits_the_pipes_of_brd_host_holds_no_end_of_a_lease`)

#### Scenario: A record that cannot be read
- **WHEN** the run directory of the slot, or a `<run>.host` in it, cannot be read
- **THEN** the end does not count the slot as one without runs: `uncancelled_runs` names it with `records_unreadable`
  (the run and the host empty when the directory cannot be read), and the readable records are cancelled beside it
- **AND** a slot without the run directory has no runs
  [@test] crates/lease-pool/src/host_cancel_test.rs (`an_unreadable_record_stays_as_records_unreadable`, `the_unfinished_runs_are_the_records_of_a_host_without_an_end`)

#### Scenario: The brd-host of a binary
- **WHEN** brd, the app or the agent of a host ends a lease
- **THEN** the `brd-host` is the running binary when it is `brd-host`, else the `brd-host` beside its real path
  [@test] crates/lease-pool/src/host_cancel_test.rs (`the_brd_host_of_a_binary_is_itself_or_the_one_beside_it`)

### Requirement: Pick: A lease pick lands the commits on the home branch and follows

`brd lease pick` inside a lease MUST be `brd pick --from <lease> --follow` run in the `home.checkout` of the lease, onto
`home.branch`: the commits the lease has and the branch lacks replayed onto its tip as it is then (whatever other
sessions landed meanwhile; no test runs again), and the lease moved onto the new tip, its answer that of `brd pick`
(`state`, `picked`, `followed`, `undo_token`).

#### Scenario: Commits to land
- **WHEN** `brd lease pick` runs in a lease with commits its home branch lacks
- **THEN** they are replayed onto the tip of `home.branch` as it is then, and the lease follows onto the new tip
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_lands_the_commits_on_the_home_branch_and_the_lease_follows`)

#### Scenario: Nothing to land
- **WHEN** the lease has nothing to land
- **THEN** the lease only follows (`state: up_to_date`, `followed.state: moved`), so it gets what the other sessions
  landed

#### Scenario: A dry run
- **WHEN** `brd lease pick` runs with --dry-run
- **THEN** it writes nothing but git objects

### Requirement: Pick: Return lands the commits and returns the lease in one call

`brd lease pick --return` MUST be the pick without the follow and, once it landed the commits or found them all on the
branch, the return of the lease in the same process (`returned`), after the pick released the repository lock. The
commits of the pick's range MUST be landed by it (`proof: picked`). A refusal of the return MUST keep the lease
(`return_refused`, the exit code of its code), a conflict too; `source_head` names the HEAD the pick read.

#### Scenario: Commits to land
- **WHEN** `brd lease pick --return` runs in a lease with commits its home branch lacks
- **THEN** they land, the lease does not follow (no `followed`: no check of its paths, refresh or move of its index), and the slot
  is free at `source_head`, the return naming each commit landed by `picked`
- **AND** the undo token has no `+follow`: `brd undo <undo_token>` moves only the home branch back, and `source_head`
  holds the commits
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_with_return_lands_the_commits_and_frees_the_slot`)

#### Scenario: A return that refuses, a conflict
- **WHEN** the lease has local changes, or its commits conflict with the tip of the home branch
- **THEN** the commits land and `return_refused` is `dirty_worktree` (exit 4), its message starting "The commits landed,
  the lease stays", the lease kept; or nothing lands and the conflict comes back to the lease, nothing returned
- **AND** `--dry-run` with `--return` is `invalid_arguments`, and `--stop-own` passes to the return
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_with_return_keeps_the_lease_on_local_changes_and_on_a_conflict`)

#### Scenario: A commit made after the pick
- **WHEN** the HEAD of the lease has a commit beyond the range of the pick
- **THEN** the return checks it as any return does and refuses it as `unlanded_commits`
  [@test] crates/bd-lease/src/lease_pick_test.rs (`the_return_after_a_pick_checks_a_commit_made_after_the_pick`)

#### Scenario: The git of a pick with return
- **WHEN** `brd lease pick --return` lands two commits
- **THEN** it runs the git of the pick without the follow, then the git of a return and no proof
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_pick_that_returns`)

### Requirement: Pick: The home branch is checked under the repository lock

The branch MUST be checked under the repository lock with the rest of the pick's witness: when the home checkout has
another branch checked out, nothing lands, `home_branch_switched` (exit 4) names both branches, and the agent asks the
user. A lease cut from a detached HEAD that is no lease has no branch to land on: `no_home_branch` (exit 4). Outside a leased slot:
`no_lease` (exit 2).

#### Scenario: A home that switched its branch
- **WHEN** the home checkout has another branch checked out
- **THEN** nothing lands and `home_branch_switched` names both branches
- **AND** inside the lease `brd workspace` shows the switch (`home.switched_to`)
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_refuses_a_home_that_switched_its_branch`)

#### Scenario: No home branch, or no lease
- **WHEN** the lease was cut from a detached HEAD that is no lease, or `brd lease pick` runs outside a leased slot
- **THEN** it is refused with `no_home_branch` (exit 4), or `no_lease` (exit 2)
  [@test] crates/bd-lease/src/lease_pick_test.rs (`the_get_names_the_home_of_the_lease_and_the_commands_of_the_session`, `a_lease_pick_outside_a_lease_is_refused`)

### Requirement: Pick: A conflict lands nothing and comes back to the lease

A conflict MUST land nothing (exit 1, `state: conflict`) and come back to the lease: the lease is updated onto the tip
of its home branch without a fetch (`update`, what `brd update` prints, [brd update](../update/spec.md)), and the
conflict there opens a resolve session in the lease. While the session is open a `brd lease pick` MUST refuse
(`resolve_in_progress`, exit 4). The output is `lease_pick` of `brd schema`. Only an update that resolved no content
MUST be picked again at once.

#### Scenario: A pick that conflicts
- **WHEN** the commits of the lease conflict with the tip of the home branch
- **THEN** nothing lands, and a resolve session opens in the lease, `conflict.next` saying so
- **AND** the lease moves only when `brd update --continue` finishes it, whose `next` is `brd -C <lease> lease pick`
  again, and `brd update --abort` closes it
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_that_conflicts_opens_a_resolve_session_in_the_lease_and_lands_after_it`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_pick_that_conflicts`)

#### Scenario: An update that applies at once
- **WHEN** the update applies at once and resolved no content: it dropped the conflicting commit as present
- **THEN** it is picked again at once and the rest lands in the same call
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_whose_update_drops_the_conflicting_commit_lands_in_one_call`)

### Requirement: Pick: A follow moves the lease onto the tip and lands nothing

`brd lease follow` inside a lease MUST update the lease onto the tip of `home.branch` without a fetch and land nothing:
the update that a conflict of `brd lease pick` runs, the commits the branch lacks replayed onto the tip. Its answer
MUST be what `brd update` prints (`lease_follow` of `brd schema`), `next` the `brd lease pick` that lands them. The
home checkout MUST NOT be written. Outside a leased slot it is `no_lease` (exit 2).

#### Scenario: Unlanded commits onto a tip that moved
- **WHEN** `brd lease follow` runs in a lease with a commit its home branch lacks, after another session landed one
- **THEN** the commit is replayed onto the tip (`state: rebase`), the branch of the lease too, and the home branch did
  not move
- **AND** a follow again is `up_to_date`, a lease with nothing of its own is `fast_forward`, and `brd lease pick` lands
  the replayed commit
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_follow_moves_the_lease_onto_the_tip_and_lands_nothing`)

#### Scenario: The git of a follow
- **WHEN** `brd lease follow` replays two commits onto one new commit of the home branch
- **THEN** it reads the lease from the state of the pool with one `rev-parse` and one `show-ref`, then runs the git of
  the update onto the home branch, which holds the repository lock only for its witness and the move
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_follow`)

### Requirement: Pick: A follow that conflicts opens a resolve session in the lease

A conflict of `brd lease follow` MUST move nothing (exit 1, `state: conflict`) and open a resolve session in the
lease, as the conflict of a pick does; while it is open a follow MUST refuse (`resolve_in_progress`, exit 4).

#### Scenario: A follow that conflicts
- **WHEN** the commit of the lease conflicts with the tip of the home branch
- **THEN** nothing moves, a resolve session opens in the lease, and a follow while it is open is `resolve_in_progress`
- **AND** `brd update --continue` finishes it, whose `next` is `brd lease pick`, and the home branch did not move;
  outside a lease the follow is `no_lease`
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_follow_that_conflicts_opens_a_resolve_session_in_the_lease`)

### Requirement: Pick: An update that the words resolved lands nothing

An update after a conflict that applies at once because its words resolved a conflict of git (`update.resolved`) MUST
land nothing, with or without `pick_requires_check`: a merge of words is a guess that no build saw. The answer stays
`state: conflict` (exit 1) with the `update`, and its `conflict.next` MUST name the files the words merged
(`update.verify.paths`) and say to build and run the tests in the lease, then `brd lease pick` again.

#### Scenario: An update that the words resolved
- **WHEN** the update applies at once because its words resolved the conflict
- **THEN** nothing lands, the lease is on the tip with the merged files, and `conflict.next` names them and says to
  build and test, then pick again
- **AND** the next `brd lease pick` lands the merged tree
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_whose_update_resolves_by_words_lands_nothing_and_names_the_files`)

### Requirement: Pick: The update of a conflict names the message of its commit by its patch

The `update` of a conflict of `brd lease pick` MUST leave out the `body` of the commit of its round: its `patch` file
holds the message, and `brd update --status` in the lease names the body.

#### Scenario: A commit with a body
- **WHEN** the commit of a lease that conflicts has a body
- **THEN** `update.session.commit` has no `body`, its `patch` has it
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_that_conflicts_opens_a_resolve_session_in_the_lease_and_lands_after_it`)

### Requirement: Pick: A lease pick runs the git of the pick

Its git processes MUST be those of the pick (`a_pick`); the lease itself comes from the state of the pool, without git,
and one `show-ref` asks whether its resolve session is open.

#### Scenario: The git of a lease pick
- **WHEN** `brd lease pick` runs
- **THEN** it runs the git of the pick and one `show-ref`
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_pick`)

### Requirement: Pick: A repository may require a green check of the tree

A repository whose committed `.branchdeck.toml` sets `pick_requires_check = true` in `[lease]` (false by default) MUST
land only a tree that a green build or test ran on. The gate is the pick's ([brd pick](../pick/spec.md#the-check-of-the-tree)):
`brd pick --from <lease>`, what `brd lease pick` runs, passes it too, so no path around it lands an unchecked tree.

#### Scenario: The setting of the lease table
- **WHEN** `.branchdeck.toml` sets `pick_requires_check` in `[lease]`
- **THEN** it is a boolean, false by default
  [@test] crates/lease-pool/src/check_record_test.rs (`pick_requires_check_is_a_boolean_of_the_lease_table`)

### Requirement: Pick: A check tool records its green runs in the git dir

A check tool (`bt` of the IntelliJ monorepo) appends one JSON line per green run to `bd-checks.jsonl` in the git dir
of the worktree (`git rev-parse --git-path`): `{"schema":1,"tree","head","tool","command","patterns","exit":0,"at"}`,
with `host` for a run on another machine. The tree is `HEAD^{tree}` of a clean worktree, else the tree of the worktree
with its local changes. brd MUST only read the file.

#### Scenario: Records that do not count
- **WHEN** a line is of another schema, has an `exit` other than 0 or does not parse
- **THEN** it counts as no record
  [@test] crates/lease-pool/src/check_record_test.rs (`only_green_records_of_schema_one_count`)

### Requirement: Pick: The pick reads the setting from the home checkout

The pick MUST read the setting from the home checkout, the file of the branch the commits land on, as the return reads
its clean rules; a file that does not parse is `invalid_arguments` (exit 2).

#### Scenario: A file that does not parse
- **WHEN** `.branchdeck.toml` of the home checkout does not parse
- **THEN** the pick fails with `invalid_arguments` (exit 2)

### Requirement: Pick: A tree no record names lands nothing

When no record names `HEAD^{tree}` of the lease and none carries over onto it, nothing MUST land: `unchecked_tree`
(exit 4), whose message names the tree and HEAD, the last check (its tree, time and command, how many files changed
since and the first 10 of them, left out when git no longer has that tree) and both ways on. A lease with nothing to
land MUST follow its home branch without a record ([brd pick](../pick/spec.md#the-check-of-the-tree)).

#### Scenario: An unchecked tree
- **GIVEN** `pick_requires_check = true`
- **WHEN** no record names `HEAD^{tree}` of the lease
- **THEN** the pick refuses with `unchecked_tree` and names the last check
- **AND** the message names both ways on: build and test, then `brd -C <lease> lease pick` again, or
  `brd -C <lease> lease pick --allow-unchecked '<reason>'`
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_refuses_a_tree_that_no_green_check_recorded`)

#### Scenario: A lease with nothing to land
- **GIVEN** `pick_requires_check = true`, and a lease with no commit that its home branch lacks
- **WHEN** no record names `HEAD^{tree}` of the lease, and `brd lease pick` runs
- **THEN** the lease follows its home branch onto the tip, with `check` in the answer
  [@test] crates/bd-lease/src/workspace_test.rs (`a_lease_with_nothing_to_land_follows_a_build_config_change_without_a_check`)

### Requirement: Pick: A check carries over a clean update

A stale record MUST count for HEAD when it carries over a clean update onto the home branch: its tree (which may hold
changes uncommitted then), merged by `git merge-tree --merge-base=<B>` onto the base of HEAD on the home branch, B the
base of the record's HEAD on it, is `HEAD^{tree}`. `check.state` MUST then be `carried_over`, with the record and
`untested_master_commits`, the commits of the home branch from B to the base of HEAD.

#### Scenario: A clean update of the lease
- **GIVEN** `pick_requires_check = true`, and a green record of the lease's tree
- **WHEN** the home branch gets a commit, the lease is updated onto it without a conflict, and `brd lease pick` runs
- **THEN** the tree lands, and `check` says `carried_over` with `untested_master_commits: 1`
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_lands_a_check_that_carries_over_a_clean_update`)
  [@test] crates/lease-pool/src/check_record_test.rs (`a_record_carries_over_a_clean_update_onto_the_target`)

#### Scenario: The changes uncommitted at the record's HEAD
- **GIVEN** a record whose tree holds changes that were uncommitted at its HEAD, committed since
- **WHEN** the lease is updated onto the home branch without a conflict
- **THEN** the record carries over
  [@test] crates/lease-pool/src/check_record_test.rs (`a_record_carries_over_a_clean_update_onto_the_target`)

### Requirement: Pick: A carry is exact by the tree

The carry MUST compare trees, exact for binaries and whitespace: an update that needed a resolution, a change after
the update, an edit on the base of the record, a record without its HEAD, or a merge that conflicts carries nothing,
and the record stays `stale`.

#### Scenario: A tree the merge of git does not make
- **WHEN** the update needed a resolution, a binary byte or a whitespace changed after the update, the lease was edited
  on the base of the record, or the record names no HEAD
- **THEN** the record stays `stale`
  [@test] crates/lease-pool/src/check_record_test.rs (`a_record_carries_over_a_clean_update_onto_the_target`)

### Requirement: Pick: The carry can be turned off

`check_carries_over = false` in `[lease]` of `.branchdeck.toml` of the home checkout MUST turn the carry off; it is
true by default.

#### Scenario: The carry turned off
- **WHEN** `.branchdeck.toml` sets `check_carries_over = false` in `[lease]`
- **THEN** no record carries over; without the key it is true, and a value that is no boolean is an error of the file
  [@test] crates/lease-pool/src/check_record_test.rs (`check_carries_over_is_a_boolean_true_by_default`, `a_record_carries_over_a_clean_update_onto_the_target`)

### Requirement: Pick: The pick expects the HEAD it checked

The pick MUST expect the lease's HEAD to be the commit it checked (`expect_source_head`, held under the lock by the
recheck of the pick): a lease that moved between the check and the lock is `head_moved` (exit 3), and the pick runs
again.

#### Scenario: A lease that moved after the check
- **WHEN** the lease moved between the check and the lock
- **THEN** the pick is refused with `head_moved` (exit 3)
  [@test] crates/git-ops/src/pick_test.rs (`a_source_that_moved_from_the_expected_head_is_refused`)

### Requirement: Pick: The gate stops a stale claim, not a merge break

The gate MUST stop a stale claim, a check that ran before the last edit; it does not stop a merge break, and it does
not judge coverage: any green build or test of the tree counts, whatever it built.

#### Scenario: A pick onto a tip that moved
- **WHEN** a pick lands onto a tip that moved, without a conflict
- **THEN** it lands a tree that no record saw

### Requirement: Pick: Allow unchecked lands the tree without a check

`--allow-unchecked <reason>` MUST land the tree without a check: the reason is required (a blank one is
`invalid_arguments`), and only the pick that landed commits repeats it (`unchecked`) and names it once on stderr, not a
conflict, a dry run or a pick with nothing to land. `--unchecked`, its name before, MUST be the same flag. Without the
setting the pick reads no record and prints no `check`.

#### Scenario: A pick with a reason
- **WHEN** `brd lease pick --allow-unchecked <reason>` runs
- **THEN** the tree lands without a check, the output repeats the reason in `unchecked` and stderr names it
- **AND** a dry run, a pick with nothing to land and a conflict leave `unchecked` out
  [@test] crates/bd-lease/src/lease_pick_test.rs (`allow_unchecked_lands_without_a_check_and_says_why`)

### Requirement: Pick: A dry run reports the check of the tree

`--dry-run` MUST report the check of the tree in `check` and never refuse for it, with or without the setting. With
the setting, a pick MUST report `check` too.

#### Scenario: The check of a dry run
- **WHEN** a pick runs with `--dry-run`
- **THEN** `check` has `state`: `ok`, a record names the tree; `carried_over`, the newest record carries over a clean
  update onto it, with `untested_master_commits`; `stale`, records exist and none names it or carries over; `missing`,
  no record
- **AND** `record`: the newest record of the tree, else the newest one, with `changed_files` and the first 10 of them
  in `changed_paths` for a stale tree
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_refuses_a_tree_that_no_green_check_recorded`, `a_lease_pick_lands_a_check_that_carries_over_a_clean_update`)

### Requirement: Pick: An update that applies after a conflict waits for a check of the new tree

With the setting, an update after a conflict that applies at once without a merge of words (which lands nothing in any
case) moves the lease onto a new tree: the pick again MUST run only when a record names that tree too or carries over
onto it, else the answer stays `state: conflict` (exit 1) with the `update`, the `check` of the new tree, and a
`conflict.next` that says to build and test in the lease, then pick again.

#### Scenario: A new tree without a record
- **WHEN** an update that applies at once after a conflict leaves a tree no record names
- **THEN** the answer stays `state: conflict` with the `check` of the new tree
  [@test] crates/bd-lease/src/lease_pick_test.rs (`an_update_that_applies_after_a_conflict_waits_for_a_check_of_the_new_tree`)

### Requirement: Pick: The check costs one rev-parse

The check MUST cost one `rev-parse` (HEAD and its tree). For a stale tree whose newest record names its HEAD, with the
carry on, it MUST add two `merge-base` (of the record's HEAD and of HEAD with the home branch) and, when they differ,
one `merge-tree`; then one `rev-list --count` when the record carries over, else one `diff-tree`, as for any other
stale tree. Without the setting and without --dry-run the pick MUST run none of them.

#### Scenario: The git of the check
- **WHEN** a lease pick checks its tree, or runs without the setting
- **THEN** it runs one `rev-parse` and for a stale tree one `diff-tree`, or neither
- **AND** for a record that carries over two `merge-base`, one `merge-tree` and one `rev-list --count`, and no
  `diff-tree`
  [@test] crates/bd-cli/src/process_budget_test.rs (`the_tree_check_of_a_lease_pick`, `a_lease_pick`)

### Requirement: Clean rules: The rules are the clean array of the lease table

The rules MUST be the `clean` array of the `[lease]` table of `.branchdeck.toml` at the root of the checkout (beside
`pick_requires_check` of [Pick](#pick)), committed with the build layout they clean (not git config, and not
`.worktreeinclude`, which Treehouse and Claude Code read too). There MUST be two kinds and no command, since a return
must not run arbitrary code.

#### Scenario: The two kinds and their defaults
- **WHEN** `.branchdeck.toml` names a `cargo` rule and a `delete` rule
- **THEN** they read with their defaults, `{ cargo = "<dir>", keep = 8, age = "1h" }`
  [@test] crates/lease-pool/src/lease_clean_test.rs (`the_rules_are_cargo_and_delete_with_their_defaults`)

### Requirement: Clean rules: A cargo rule prunes the stale units of its profile dirs

`{ cargo = "<dir>", keep = 8, age = "1h" }` MUST prune the profile dirs under `<dir>` (a dir with `.cargo-lock`, at
most 4 levels down, also of a cross target, `<triple>/debug`): a unit stays when it is among the `keep` newest of its
group (its package and the target its fingerprint names) or younger than `age` (`s`, `m`, `h`, `d`), an incremental
dir by its own rule below, and the files of a unit go together. Each profile dir MUST be pruned in the layout it has.

#### Scenario: The newest and the young units stay
- **WHEN** a cargo rule prunes a profile dir
- **THEN** the `keep` newest units of each group and the units younger than `age` stay
  [@test] crates/lease-pool/src/lease_clean_test.rs (`the_cargo_rule_keeps_the_newest_and_the_young_units`)

#### Scenario: Each target of a package
- **GIVEN** a package with more current targets than `keep`: its library, its check, its test harness and its build
  script
- **WHEN** a cargo rule prunes the profile dir
- **THEN** the `keep` newest units of each target stay, as its fingerprint names it (`lib-bd_cli`, `test-bin-brd`)
  [@test] crates/lease-pool/src/lease_clean_test.rs (`each_target_of_a_package_keeps_its_own_newest_units`)

#### Scenario: The build-dir layout
- **WHEN** the profile dir has the build-dir layout
- **THEN** a unit is `build/<package>/<hash>/`, built at the newest mtime of the dir and of the children of its
  `fingerprint` dir

#### Scenario: The classic layout
- **WHEN** the profile dir has the classic layout
- **THEN** a unit is the hash of `<name>-<16 hex digits>`, its group the package that its dir in `.fingerprint/` names
  (`-` and `_` the same) and the target of that dir; without that dir, `<name>` without the `lib` of a library file
- **AND** its files are all of that hash in `deps/` (`lib<name>-<hash>.rlib` and `.rmeta`, `<name>-<hash>.d`, the
  object files, the test or bin executable and its `.dSYM`, `.pdb` or `.exe`), `.fingerprint/` and `build/` (a build
  script and its run, `out/`), built at the newest mtime of its files
  [@test] crates/lease-pool/src/lease_clean_test.rs (`the_cargo_rule_prunes_the_classic_layout_by_units_of_name_and_hash`, `a_classic_unit_is_its_name_and_its_hash`)

#### Scenario: A bin named apart from its package
- **GIVEN** the classic layout with a bin `pbrd` of the package `probe-app`: `deps/pbrd-<hash>` beside
  `.fingerprint/probe-app-<hash>/`, two builds of the bin and one of its test harness
- **WHEN** a cargo rule with `keep` 1 prunes the profile dir
- **THEN** the old build of the bin goes whole, and the files of the test harness stay beside its fingerprint dir
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_bin_named_apart_from_its_package_is_one_unit_with_its_fingerprint`)

#### Scenario: Incremental units
- **WHEN** the profile dir has `incremental/<crate>-<id>/`, in either layout
- **THEN** it is a unit of its own, grouped by crate, and only the newest dir of the crate and the young ones stay by
  themselves
- **AND** it also stays while a current unit of its crate (the last built of its group, or one younger than `age`)
  wrote its newest session: the lock of the session (`s-<id>.lock`) is not older than `invoked.timestamp` of the unit
  and not newer than the newest file of its fingerprint dir
- **AND** an older unit that `keep` holds keeps no dir
  [@test] crates/lease-pool/src/lease_clean_test.rs (`an_incremental_dir_stays_while_the_current_unit_that_wrote_it_stays`, `a_target_names_the_crate_of_its_incremental_dir`, `the_cargo_rule_keeps_the_newest_and_the_young_units`)

#### Scenario: The uplifted artifacts
- **WHEN** the profile dir has uplifted artifacts at its top (`debug/libavl_vm.rlib`, `debug/<bin>`) and `.cargo-lock`
- **THEN** they are never touched

### Requirement: Clean rules: A cargo rule prunes a profile dir only under the locks of cargo

A cargo rule that deletes MUST take `.cargo-build-lock` and `.cargo-lock` of each profile dir exclusive, open to read
and never created or deleted, and under them move each stale unit that no build wrote since its read. A held lock MUST
skip that profile dir with the error `the lock of cargo is held (a build or another clean)`: a return waits for it up
to 30 s first, a takeover and a reclaim do not wait. A dry run takes no lock.

#### Scenario: A build works in a profile dir
- **GIVEN** a process holds `.cargo-build-lock` of one profile dir, or its `.cargo-lock`
- **WHEN** the cargo rule prunes the target dir
- **THEN** that profile dir stays whole and the error names it, and the other profile dir is pruned
- **AND** the lock files stay, free once the rule ends
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_profile_dir_whose_cargo_lock_is_held_stays_whole`)

#### Scenario: A build between the read and the locks
- **GIVEN** a unit that the read found stale
- **WHEN** a build writes it before the rule takes the locks
- **THEN** it stays
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_unit_that_a_build_wrote_after_the_walk_is_built_again`)

#### Scenario: A return meets a held lock
- **GIVEN** another clean holds the locks of cargo of a slot
- **WHEN** the slot is returned
- **THEN** the return waits for the lock, takes it when the holder lets it go, and else frees the slot with that
  profile dir as it is, its `cleaned` naming the held lock
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_cargo_lock_that_is_released_during_the_wait_is_taken`)
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_return_that_meets_a_held_cargo_lock_frees_the_slot_and_names_it`)

#### Scenario: Another volume
- **GIVEN** the trash is on another volume than the profile dir
- **WHEN** the cargo rule prunes it
- **THEN** the stale units go into `.brd-trash/` of the profile dir under the locks, and are deleted after the release
- **AND** a dir of `.brd-trash/` that a gone run left is deleted
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_cargo_rule_on_another_volume_moves_its_units_beside_them`)

### Requirement: Clean rules: A cargo rule deletes the stale objects of rustc in its kept units

After the release of the locks of cargo, the cargo rule MUST delete in a kept unit each incremental object
(`*.rcgu.o`) older than `age` and than the newest rlib, rmeta or executable of the unit, whose inode no session holds:
in a unit that links only an rlib, each one; in another, each one that no name of the invocation of its newest object
holds. Other objects MUST stay. They go in place, never through the trash, when the caller empties its trash, also in a leased slot.

#### Scenario: A unit that links only an rlib
- **GIVEN** a kept unit with an rlib, old objects of two invocations, one of them held by a session, and a young one
- **WHEN** the cargo rule prunes
- **THEN** the old objects outside the session go, and the held and the young one stay
  [@test] crates/lease-pool/src/lease_clean_test.rs (`the_cargo_rule_deletes_the_objects_of_a_unit_that_links_only_an_rlib`)

#### Scenario: An executable unit
- **GIVEN** a kept test unit with objects of an older invocation and of the newest one, one inode named by both
- **WHEN** the cargo rule prunes
- **THEN** the old names go but the one of the shared inode, and the names of the newest invocation stay
  [@test] crates/lease-pool/src/lease_clean_test.rs (`the_cargo_rule_keeps_the_objects_of_the_newest_invocation_of_an_executable`)

#### Scenario: Two units of one incremental dir
- **GIVEN** two test units of one crate that share one incremental dir, whose session holds a few objects of the first
  and every object of the second
- **WHEN** the cargo rule prunes
- **THEN** the newest invocation of each unit keeps all its objects
  [@test] crates/lease-pool/src/lease_clean_test.rs (`sibling_units_of_one_incremental_dir_keep_their_newest_objects`)

#### Scenario: The classic layout
- **GIVEN** a kept classic unit with objects `deps/<name>-<hash>.<cgu>.<invocation>.rcgu.o` of two invocations
- **WHEN** the cargo rule prunes
- **THEN** the objects of the old invocation go and the newest stay
  [@test] crates/lease-pool/src/lease_clean_test.rs (`the_cargo_rule_deletes_the_stale_objects_of_a_classic_unit`)

#### Scenario: Objects of a compile without incremental
- **GIVEN** a registry build script named `build_script_build` beside `incremental/build_script_build-<id>/`, a
  registry library and a release executable, each with old objects `<crate>-<hash>.<crate>.<hex>-cgu.<n>.rcgu.o`
- **WHEN** the cargo rule prunes
- **THEN** every object of the three stays
  [@test] crates/lease-pool/src/lease_clean_test.rs (`the_cargo_rule_keeps_the_objects_of_units_with_other_names`)

#### Scenario: An object of a compile under way
- **GIVEN** a kept unit that links only an rlib, with an object older than the rlib and two objects newer than it but
  older than `age`, and a unit with objects of two invocations and no output yet
- **WHEN** the cargo rule prunes after the release of the locks of cargo
- **THEN** only the object older than the rlib goes
  [@test] crates/lease-pool/src/lease_clean_test.rs (`an_object_newer_than_the_outputs_of_its_unit_stays_whatever_its_age`)

#### Scenario: Stale objects through a clean with the trash
- **WHEN** a clean with the trash finds stale objects
- **THEN** they stay in place until the trash is deleted, then go in place with their bytes counted
- **AND** a stop of the delete leaves the rest in place for the next clean
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_clean_with_the_trash_deletes_the_stale_objects_in_place_once_it_empties`)

### Requirement: Clean rules: The object pass keeps what a running build reads

A build may run during the object pass of a cargo rule, after the release of the locks of cargo. `age`, measured from
the start of the run, MUST keep each object that it compiles. The sessions of every dir of `incremental/` at the pass,
kept or stale, MUST keep each object that it links again from one, with the old mtime of its inode. A session that
vanishes during the read MUST be read again by a new list. When a read fails at each try, every object of the profile
dir MUST stay.

#### Scenario: A stale incremental dir that a build wrote after the walk
- **GIVEN** a stale incremental dir whose session holds an old object of a kept unit that links only an rlib, and an
  old object that no session holds
- **WHEN** a build writes the dir between the walk and the locks of cargo, and the cargo rule prunes
- **THEN** the dir stays, as built again, and so does the object that its session holds
- **AND** the object that no session holds goes
  [@test] crates/lease-pool/src/lease_clean_test.rs (`an_object_that_a_stale_incremental_dir_built_again_holds_stays`)

#### Scenario: A session that rustc renames during the read
- **WHEN** rustc renames its working session and deletes the old one between the list of the sessions and their read
- **THEN** a new list reads the renamed session, and its inodes are held
- **AND** a session that cannot be read at each try gives no answer, so the objects stay
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_session_that_rustc_renames_during_the_read_is_read_under_its_new_name`)

### Requirement: Clean rules: A prune of a leased slot checks its lease under the locks of cargo

A prune of a leased slot MUST take the locks of cargo of a profile dir first, then read the slot under the pool lock,
and go on only while it holds the same lease in state `ready`; else it MUST leave the slot as it is. It MUST apply no
`delete` rule and set no marker, and a prune that pruned a profile dir MUST stamp the lease (`pruned_at`).

#### Scenario: The lease changed
- **GIVEN** a return and a new get came after the shrink read the lease
- **WHEN** the prune holds the locks of cargo
- **THEN** it finds another lease, prunes nothing and stamps nothing
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_lease_that_changed_once_the_locks_are_held_leaves_the_profile_dir_as_it_is`)
  [@test] crates/lease-pool/src/lease_test.rs (`the_prune_of_a_leased_slot_whose_lease_changed_prunes_nothing`)

### Requirement: Clean rules: A delete rule removes a path or every entry but the kept ones

`{ delete = "<path>" }` MUST remove a path, a file, a directory or a symlink (the link, never its target);
`{ delete = "<dir>", except = ["<name>", …] }` MUST remove every entry of the directory but the named ones (names of
direct entries, no path), a whitelist: a new entry goes without an edit of the rules. A rule below a kept entry applies
to it (`out` but for `dev-run`, then `out/dev-run` but for `jar-cache`).

#### Scenario: A delete with kept entries and a link
- **WHEN** a `delete` with `except` runs on a directory with a link among its entries
- **THEN** it keeps the kept entries and removes the link as the link
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_delete_keeps_its_kept_entries_removes_a_link_and_goes_through_the_trash`)

#### Scenario: Nested deletes
- **WHEN** a rule lies below a kept entry of another
- **THEN** only the whitelist of each stays
  [@test] crates/lease-pool/src/lease_clean_test.rs (`nested_deletes_keep_only_the_whitelist`)

#### Scenario: A link of Windows
- **WHEN** the path is a junction or a directory symlink of Windows, such as Bazel's `out/bazel-*`
- **THEN** the removal neither goes into it nor takes it for a file held by a process
  [@test] crates/sync-utils/src/fs_retry_test.rs (`remove_entry_removes_a_directory_link_as_the_link_and_keeps_its_target`, `remove_entry_removes_a_file_an_empty_directory_and_a_file_symlink_as_themselves`)

### Requirement: Clean rules: A delete of the dir of a cargo rule names what it keeps

A `delete` of the dir of a `cargo` rule MUST name what it keeps in `except`
(`{ delete = "target", except = ["debug", "release", "CACHEDIR.TAG"] }`): it removes every other entry of the target
dir whole (the scratch an agent puts there: a second target dir, a log, a patch, a link as the link), which the cargo
rule at most prunes, never removes. The two rules MUST never take the same path, whatever their order in the file.

#### Scenario: A delete of a target dir
- **WHEN** a `delete` of a target dir keeps its profile dirs
- **THEN** the cargo rule of that dir prunes only the profile dirs at and below the kept entries that are directories,
  not links, at most 4 levels below the target dir as before
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_delete_of_a_target_dir_keeps_its_profile_dirs_for_the_cargo_rule`, `a_delete_of_the_dir_of_a_cargo_rule_needs_its_kept_entries`)

#### Scenario: A delete of a profile dir
- **WHEN** that dir is a profile dir itself (`{ cargo = "target/debug" }` with
  `{ delete = "target/debug", except = ["deps", "build", ".fingerprint", "incremental", ".cargo-lock"] }`, which drops
  the uplifted artifacts)
- **THEN** the cargo rule prunes the units in its kept dirs alone
- **AND** the except keeps `.cargo-lock`, without which the dir is no profile dir once the delete ran
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_delete_of_a_profile_dir_keeps_its_unit_dirs_for_the_cargo_rule`)

### Requirement: Clean rules: A kept entry is its exact name

A kept entry MUST be the one whose name is the `except` name byte for byte, for both rules.

#### Scenario: A volume that ignores case
- **WHEN** on a volume that ignores case (APFS, NTFS) the `except` name is `Debug`
- **THEN** it keeps no `debug`, so the delete removes it whole and the cargo rule prunes nothing of it
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_kept_entry_of_a_target_dir_is_its_exact_name`)

### Requirement: Clean rules: The delete and the cargo rule of a dir report on their own

Each of the delete and the cargo rule of a dir MUST be a rule of its own in `cleaned`, its `freed_bytes` its own paths,
which a dry run measures as the clean then frees them. Both MUST go through the trash of the run, under the `cleaning`
marker of a free slot, also in the shrink of a get, where the cargo rule keeps no unit of the kept profile dirs; a get
leaves the removed entries out of a clone.

#### Scenario: The report of the two rules
- **WHEN** a clean or a dry run applies a delete and a cargo rule of one dir
- **THEN** `cleaned` names each with the bytes of its own paths

### Requirement: Clean rules: A delete removes a link in place

A `delete` MUST remove a link (a symlink, a junction or a directory symlink of Windows) in place, as the link and never
its target, also in a return and `brd lease clean`, which move every other path into the trash: a link is no cheaper to
move than to delete, and a junction moved there stayed ("Access is denied"). It MUST go only once every other path
removed with it is moved, so a failed move never leaves a link lost, and its own bytes count in `freed_bytes` at once.

#### Scenario: Bazel links through the trash
- **WHEN** a delete through the trash comes to the `bazel-*` links
- **THEN** it deletes them in place and keeps their targets
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_delete_through_the_trash_deletes_bazel_links_in_place_and_keeps_their_targets`, `a_delete_keeps_its_kept_entries_removes_a_link_and_goes_through_the_trash`)

#### Scenario: A link an earlier version left in the trash
- **WHEN** the trash of a gone run holds a link an earlier version left there
- **THEN** it goes as the link with the trash of its run, and the trash holds no links
  [@test] crates/lease-pool/src/lease_clean_test.rs (`the_sweep_deletes_a_link_left_in_the_trash_of_a_gone_run`)

### Requirement: Clean rules: A bad file is an error of the file

An unknown key, an unknown kind, a wrong type or a file that does not parse MUST be an error of the file.

#### Scenario: Unknown keys and kinds
- **WHEN** the file has an unknown key, an unknown kind or a wrong type, or does not parse
- **THEN** it is an error of the file
  [@test] crates/lease-pool/src/lease_clean_test.rs (`unknown_keys_and_kinds_are_errors`)

### Requirement: Clean rules: The host table of the remote runs stays unread

The table `[host]` belongs to the remote runs of `brd-host` (openspec/specs/cli/host/spec.md), which checks its keys.
The rules and `pick_requires_check` MUST read past it, whatever it holds.

#### Scenario: A host table
- **WHEN** `.branchdeck.toml` has a `[host]` table
- **THEN** the rules read past it, whatever it holds
  [@test] crates/lease-pool/src/lease_clean_test.rs (`the_host_table_of_the_remote_runs_stays_unread`)

### Requirement: Clean rules: An unknown table leaves the rules in force

The rules and `pick_requires_check` MUST read past every other top-level table too (a table of another reader or of a
later version): its reader checks it, and a new table must not turn off the rules of an older brd. An unknown key
inside `[lease]` MUST stay an error of the file.

#### Scenario: An unknown table
- **WHEN** `.branchdeck.toml` has a top-level table that brd does not know
- **THEN** the lease rules stay in force
  [@test] crates/lease-pool/src/lease_clean_test.rs (`an_unknown_table_leaves_the_lease_rules_in_force`)

### Requirement: Clean rules: An unsafe rule is skipped and reported

A rule MUST be skipped and reported (`error`), never applied, when its path is absolute, leaves the checkout with `..`,
names `.git`, names the checkout itself, has a symlink on its way (a `cargo` dir that is one too), holds a file that
git tracks (one `ls-files -z` of the paths of all rules), or has an `except` entry that is no name of an entry. The
walk of a rule MUST never follow a symlink.

#### Scenario: An unsafe path
- **WHEN** a rule has an unsafe path
- **THEN** it is skipped and reported, never applied
  [@test] crates/lease-pool/src/lease_clean_test.rs (`an_unsafe_path_is_a_rule_that_is_reported`)
  [@test] crates/bd-lease/src/lease_clean_test.rs (`an_unsafe_rule_is_skipped_and_reported`)

### Requirement: Clean rules: A delete that would remove what a cargo rule keeps is reported

A `delete` whose path holds the dir of a `cargo` rule without naming the entry on its way in `except`, or is that dir
without `except` (no key or an empty array), MUST be skipped and reported, as it would remove what the cargo rule keeps.

#### Scenario: A delete over the dir of a cargo rule
- **WHEN** a `delete` holds the dir of a `cargo` rule and does not keep it, or is that dir without `except`
- **THEN** it is skipped and reported
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_delete_names_its_kept_entries_and_keeps_the_dirs_of_cargo_rules`, `a_delete_of_the_dir_of_a_cargo_rule_needs_its_kept_entries`)

### Requirement: Clean rules: A second delete of a path is reported

A `delete` of a path that an earlier `delete` has (normalized) MUST be skipped and reported, since a path has one
whitelist: two would both measure in a dry run an entry that the first then removes, and a clone would keep what the
last one keeps.

#### Scenario: Two deletes of one path
- **WHEN** two `delete` rules name the same path
- **THEN** the second is skipped and reported
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_second_delete_of_a_path_is_reported`)

### Requirement: Clean rules: The return applies the rules of the source checkout

The return MUST read the file once, from the source checkout that the lease recorded (the slot's own when the source
is gone), and apply the rules after all its checks passed, before it frees the slot: `cleaned` [{`rule`,
`freed_bytes`, `ms`, `error`?}]. A file that can't be read or parsed (`clean_error`) and a failed rule MUST never fail
the return.

#### Scenario: The rules of the source
- **WHEN** a return passed its checks
- **THEN** it applies the rules of the source and reports them in `cleaned`
  [@test] crates/bd-lease/src/lease_clean_test.rs (`the_return_applies_the_clean_rules_of_the_source`)

#### Scenario: A bad file
- **WHEN** the file can't be read or parsed
- **THEN** the return reports `clean_error` and does not fail
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_bad_file_does_not_fail_the_return`)

### Requirement: Clean rules: What a rule removes goes into the trash first

What a rule removes MUST go into the trash first, a rename into `$GIT_COMMON_DIR/branch-deck/trash/<pid>-<start
time>-<uuid>/` (on another volume a `delete` in place, a cargo rule into `.brd-trash/` of the profile dir): the paths
of a `delete` but a link, and a stale unit of a `cargo` rule as a whole, so a return frees the slot before the long
delete of a build output and a timeout of the caller never leaves a lease `returning` while files go.

#### Scenario: A return through the trash
- **WHEN** a return applies its rules
- **THEN** what they remove goes into the trash, and is deleted once the slot is free
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_return_deletes_through_the_trash_and_what_a_gone_run_left_there`)
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_delete_keeps_its_kept_entries_removes_a_link_and_goes_through_the_trash`)

### Requirement: Clean rules: What a process keeps stays whole in the checkout

What a process keeps MUST stay whole in the checkout, never be deleted in place: on Windows a rename fails while a
process works in the path or has a file of it open. The other paths of the rule MUST go on.

#### Scenario: A held unit or entry
- **WHEN** a rename still fails after a retry of about a second (`sync_utils::fs_retry`, which every removal and rename
  of the app goes through)
- **THEN** the files of the unit moved before it go back, and the `error` of the rule names the path and says that a
  process holds it (Windows has no process scan to name it)
- **AND** once the process let go, the next `brd lease clean` deletes it
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_held_unit_and_a_held_entry_stay_whole_and_the_next_clean_takes_them`)
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_held_entry_of_a_free_slot_stays_whole_until_its_process_exits`)

#### Scenario: The retry of a removal or a rename
- **WHEN** a removal or a rename meets a holder on Windows, or a read-only attribute, which fails a call with the same
  "Access is denied"
- **THEN** it waits out the holder for about a second, and the read-only attribute is cleared instead, as git clears it
  [@test] crates/sync-utils/src/fs_retry_test.rs (`a_process_whose_current_directory_is_in_the_directory_delays_its_removal_until_it_exits`, `a_program_that_keeps_a_file_open_fails_the_removal_on_windows_after_a_second`, `a_read_only_file_and_directory_are_renamed_and_removed_at_once`)
  [@test] crates/git-executor/src/fs_retry_scan_test.rs (`every_removal_and_rename_waits_out_a_holder_on_windows`)

### Requirement: Clean rules: The trash is deleted once the slots are free

Once the slot is free the return, `brd lease clean` once every slot it marked is free again, and `brd lease reclaim`
once every slot it reclaimed is free, MUST delete their trash, counting `freed_bytes` in the same walk, and the trash of
a run whose process is gone; a path that can't be deleted stays and is named in `trash_left`. A return with a sweeper
leaves both to it. `freed_bytes` MUST count what each unlink frees, never more than the volume gains.

#### Scenario: The trash of a gone run
- **WHEN** the trash of a run whose process is gone is in the pool
- **THEN** the return deletes it with its own
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_return_deletes_through_the_trash_and_what_a_gone_run_left_there`)

#### Scenario: The bytes freed
- **WHEN** the trash is deleted
- **THEN** an unlink counts nothing while another hard link keeps the file, else on macOS the private size of the file
  (`ATTR_CMNEXT_PRIVATESIZE`, read once a directory by `getattrlistbulk` before its deletes), else its blocks
- **AND** `brd lease clean` also prints `volume_freed_bytes`, what the volume gained (`statfs` before and after)
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_clone_frees_only_the_blocks_it_shares_with_no_other_file`, `a_hard_link_frees_nothing_while_another_link_keeps_the_file`)

### Requirement: Clean rules: A return leaves its trash to a sweeper

A return of `brd` MUST leave its trash and that of the gone runs to `brd sweep-trash`, a process it does not wait for,
at the lowest priority, its disk I/O throttled on macOS until the volume has less free space than 1.5 times
`branchdeck.leaseMinFree`, and name its pid (`trash_sweeper`). One sweeper per trash, by a lock beside it. A sweep MUST
claim a directory by a rename before it deletes it. A sweeper that cannot start leaves the delete to the return.

#### Scenario: The return answers before the delete
- **WHEN** a return applies its rules and its sweeper starts
- **THEN** it answers with the pid of the sweeper, its trash is a `left-…` directory, and only what its rules defer in
  the slot went before the answer
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_return_leaves_its_trash_to_a_sweeper_and_answers_before_the_delete`)
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`a_return_leaves_its_trash_to_the_sweeper_and_deletes_only_what_its_rules_defer`)

#### Scenario: The sweep
- **WHEN** the sweeper runs
- **THEN** it deletes the trash that runs left and that of the gone runs, keeps the trash of a run that lives, and exits
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`a_sweeper_deletes_the_left_and_the_gone_trash_and_keeps_a_live_one`)
  [@test] crates/bd-cli/tests/sweep_trash.rs (`the_sweeper_deletes_the_gone_and_the_left_trash_and_exits`)

#### Scenario: A second sweeper
- **WHEN** a sweeper starts while another holds the lock of the trash
- **THEN** it deletes nothing and exits
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`a_second_sweeper_does_not_start_while_one_runs`)

#### Scenario: A sweeper that cannot start
- **WHEN** the sweeper of a return cannot start
- **THEN** the return deletes its trash and that of the gone runs before it answers, with their bytes
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`a_sweeper_that_cannot_start_leaves_the_delete_to_the_return`)

#### Scenario: A sweep that stops
- **WHEN** a sweep that stops at the minimum free space claimed a directory
- **THEN** the rest of it goes back to the sweep of any run as a `left-…` directory
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`a_stopped_sweep_gives_back_what_it_claimed`)

#### Scenario: The disk I/O of the sweeper
- **WHEN** the sweeper starts on macOS
- **THEN** its disk I/O is throttled (`IOPOL_THROTTLE`); elsewhere its niceness lowers its I/O
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`the_sweeper_throttles_its_disk_io_on_macos`)

#### Scenario: The sweeper on a volume low on space
- **WHEN** the volume of the trash has less free space than 1.5 times `branchdeck.leaseMinFree`
- **THEN** the sweeper ends its throttle at its next look, once every 256 entries
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`the_sweeper_takes_its_full_io_below_one_and_a_half_of_the_minimum`)

### Requirement: Clean rules: A read-only directory to delete is widened first

A directory the walk deletes that the owner may not read, write and search MUST be widened before it goes into it:
Bazel takes those rights from every directory of an output it wrote (`dr-xr-xr-x`), and without them no entry of it
goes ("Permission denied"), which left the trash of gone runs of such a repository growing unseen, a `WARN` its only
word. Only a directory that is to be deleted MUST be widened, never one that stays.

#### Scenario: A read-only directory of a Bazel output
- **WHEN** a delete comes to a read-only directory of a Bazel output
- **THEN** it goes with its entries, and the bytes it frees count once
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_read_only_directory_of_a_bazel_output_goes_with_the_bytes_it_freed`, `the_sweep_deletes_the_read_only_trash_of_a_gone_run`)

### Requirement: Clean rules: A path of a protected app bundle names its removal in Finder

If macOS refuses to remove a path inside a protected `.app` bundle with `EPERM`, the clean error and `trash_left` MUST
name the refused path and bundle, and tell the user to move the whole bundle to the Trash in Finder.

#### Scenario: EPERM in an app bundle
- **WHEN** macOS refuses to remove a path inside a protected `.app` bundle with `EPERM`
- **THEN** `trash_left` names the path and the bundle and tells the user to move the bundle to the Trash in Finder
  [@test] crates/lease-pool/src/lease_clean_test.rs (`an_eperm_in_an_app_bundle_names_finder_removal_in_trash_left`)

### Requirement: Clean rules: brd lease clean applies the rules of its checkout

`brd lease clean [--free] [--leased] [--dry-run] [--keep <n>] [--age <duration>] [<dir>...]` MUST apply the rules of
the checkout it runs in, read once, to the free slots (`--free`), the given worktrees, or that checkout. A slot with a
`ready` agent lease, by `--leased` or named, MUST get only the cargo rules of its lease with their own `keep` and
`age`, no marker, named by `leased_by`. A free slot with a process in it is skipped (`skipped`).

#### Scenario: A busy slot, and a dry run
- **WHEN** `brd lease clean` comes to a free slot with a process in it, or runs with `--dry-run`
- **THEN** it skips the slot, and `--dry-run` deletes nothing and says what the rules would free
  [@test] crates/bd-lease/src/lease_clean_test.rs (`clean_skips_a_busy_slot_and_a_dry_run_deletes_nothing`)

#### Scenario: The leased slots on demand
- **GIVEN** a leased slot with a stale unit and `tests/results` of a `delete` rule
- **WHEN** `brd lease clean --leased` runs, first with `--dry-run`
- **THEN** the dry run deletes nothing and names what the cargo rule would free
- **AND** the run prunes the stale unit, keeps `tests/results` and the lease, and names the holder (`leased_by`)
  [@test] crates/bd-lease/src/lease_clean_test.rs (`clean_leased_applies_only_the_cargo_rules_of_a_leased_slot`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_clean_of_the_leased_slots`)

#### Scenario: A file that does not parse
- **WHEN** the rules file does not parse
- **THEN** `brd lease clean` fails with `invalid_arguments` (exit 2)
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_bad_file_does_not_fail_the_return`)

### Requirement: Clean rules: A free slot in a clean carries the cleaning marker

A free slot `brd lease clean` cleans MUST carry a `cleaning` marker under the pool lock until the clean of it ends, so
no get leases it.

#### Scenario: A get beside a clean
- **WHEN** a get runs while `brd lease clean` cleans a free slot
- **THEN** the get does not lease that slot
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_slot_that_clean_cleans_is_reserved_against_a_get`)

### Requirement: Clean rules: Sizes are measured by the shared walk

`CleanMode::Measure` and `Pool::trash_bytes` MUST use `fs_walk::tree_size`, the shared filesystem walk rather than a
second recursive size implementation; its result includes directory blocks and counts links as themselves. A dry run
MUST count the stale objects by their inodes: the blocks of an inode whose every link is a stale object, once.

#### Scenario: The size of a tree
- **WHEN** a dry run measures a rule, or the pool measures its trash
- **THEN** the size comes from the walk, with directory blocks, each run of the trash measured
  [@test] crates/fs-walk/src/walk_test.rs (`tree_size_uses_the_walk_and_counts_directory_bytes`)
  [@test] crates/lease-pool/src/lease_clean_test.rs (`trash_bytes_measure_each_run_with_the_shared_walk`, `the_cargo_rule_keeps_the_newest_and_the_young_units`)

#### Scenario: The size of stale objects
- **GIVEN** stale objects, two of them names of one inode
- **WHEN** a dry run measures the cargo rule
- **THEN** it counts what the delete then frees, the shared inode once
  [@test] crates/lease-pool/src/lease_clean_test.rs (`the_cargo_rule_deletes_the_objects_of_a_unit_that_links_only_an_rlib`)

### Requirement: Clean rules: The rules apply by default with two overrides

The rules are configured on purpose, so they MUST apply by default: the return and `brd lease clean` delete what they
name, as the user decided. `brd lease return --no-clean` MUST apply none. `--keep <n>` and `--age <duration>`, on both
commands, MUST set `keep` and `age` of every cargo rule for that call, but never of a leased slot; a bad `--age` is
`invalid_arguments`. These are the only overrides: `except` of a `delete` rule is the file's.

#### Scenario: No clean and the overrides
- **WHEN** a return runs with `--no-clean`, or a call with `--keep <n>` or `--age <duration>`
- **THEN** the return cleans nothing, and the call prunes by the given `keep` and `age`
  [@test] crates/bd-lease/src/lease_clean_test.rs (`no_clean_and_the_overrides_change_what_a_call_cleans`)

#### Scenario: No override of a leased slot
- **GIVEN** a leased slot
- **WHEN** `brd lease clean <slot> --keep 0` runs, or `brd lease clean --leased --age 0s`
- **THEN** the first skips the slot and says why, and the second is `invalid_arguments`
  [@test] crates/bd-lease/src/lease_clean_test.rs (`the_overrides_never_apply_to_a_leased_slot`)

### Requirement: Status: The status lists every slot from the state alone

`brd lease status` MUST list every slot from the state alone, with its `path`, `state` (`free`, `preparing`, `ready`,
`templating`, `returning`, `cleaning`, `abandoned`, `unfinished`), `dirty`, `missing`, `lease` and `reclaimed`, the `free_bytes` of
the volume of the pool and the `trash_bytes` a killed run left; it MUST run no `git status`. `--processes` MUST add the
processes in each slot. It writes nothing.

#### Scenario: The status of the pool
- **WHEN** `brd lease status` runs
- **THEN** it lists every slot from the state without a `git status`
  [@test] crates/bd-lease/src/lease_test.rs (`the_status_reads_the_state_without_a_git_status`)

#### Scenario: A slot whose add never finished
- **WHEN** a free slot has no name and was never returned
- **THEN** its `state` is `unfinished`
  [@test] crates/bd-lease/src/unfinished_test.rs (`a_slot_whose_add_never_finished_is_removed_by_the_next_get_that_adds_a_slot`)

#### Scenario: The holder of a lease
- **WHEN** a slot has a lease
- **THEN** `lease` has `holder_pid`, `holder_alive`, `idle` for a ready lease whose holder is gone (`idle`,
  `idle_with_work` with what a check found, or `busy` with the processes of another session in its slot), and
  `taking_over` while a get checks one
  [@test] crates/bd-lease/src/lease_test.rs (`the_status_tells_whether_the_holder_of_a_lease_is_alive`, `an_idle_lease_with_a_process_of_another_session_in_its_slot_is_busy`)

#### Scenario: A read
- **WHEN** `brd lease status` runs, with or without `--processes`
- **THEN** it writes no ref, config, index or working tree
  [@test] crates/bd-cli/src/agent_help_test.rs (`read_only_commands_write_no_ref_config_index_or_working_tree`)

### Requirement: Status: List is the status

`brd lease list` MUST be `brd lease status`, a hidden alias, as agents call it.

#### Scenario: Lease list
- **WHEN** `brd lease list` runs
- **THEN** it prints what `brd lease status` prints
  [@test] crates/bd-lease/src/lease_test.rs (`the_status_reads_the_state_without_a_git_status`)

### Requirement: Status: The brief status is one flat object per slot

`brd lease status --brief` MUST print one flat object per slot (`lease_status_brief`): its `slot`, `state` and `path`
and, for a slot with a lease, the `holder`, `branch`, `lease_id` and `holder_alive` of the lease, small enough to read
whole without a script. `--holder <name>` MUST keep only the slots of the leases of that holder, with and without
`--brief`. `--brief` conflicts with `--processes`. It MUST walk no trash: a script asks it every few seconds.

#### Scenario: The brief status of the pool
- **WHEN** `brd lease status --brief` runs
- **THEN** each slot is one flat object: `slot`, `state`, `path`, and of a lease `holder`, `branch`, `lease_id`,
  `holder_alive`
- **AND** with `--holder <name>` only the slots of that holder, in both forms; a holder of none lists none
- **AND** what a gone run left in the trash is measured by the whole status alone
  [@test] crates/bd-lease/src/lease_test.rs (`the_brief_status_is_one_flat_object_per_slot_and_holder_keeps_the_slots_of_a_holder`)

### Requirement: Status: An idle lease is busy while another session works in its slot

The status MUST name a `ready` lease whose holder is gone `busy`, with the `processes` in its slot, while a process
other than its Bazel servers works there, and keep the work a check found: a resumed session runs as another process.
It MUST scan the processes once, only when such a lease exists; a slot with only its Bazel servers MUST stay as it was.

#### Scenario: A resumed session works in the slot
- **GIVEN** a lease whose holder is gone, with local changes a get found
- **WHEN** a process of another session works in its slot and `brd lease status` runs
- **THEN** its `idle` is `busy` with that process in `processes` (`kind: other`), and `paths` and `checked_at` stay
  [@test] crates/bd-lease/src/lease_test.rs (`an_idle_lease_with_a_process_of_another_session_in_its_slot_is_busy`)

#### Scenario: Its Bazel server alone
- **WHEN** only a Bazel server of the slot runs there
- **THEN** its `idle` stays `idle` or `idle_with_work`, since a get stops the server itself
  [@test] crates/bd-lease/src/lease_test.rs (`an_idle_lease_with_a_process_of_another_session_in_its_slot_is_busy`)

#### Scenario: No lease whose holder is gone
- **WHEN** every holder of the pool runs
- **THEN** the status scans no process
  [@test] crates/bd-lease/src/lease_test.rs (`the_status_scans_the_processes_only_for_a_lease_whose_holder_is_gone`)

### Requirement: Reclaim: Reclaim applies the rule of the takeover to every idle lease

`brd lease reclaim --idle [--dry-run] [--keep <n>] [--age <duration>]` MUST apply the rule of the takeover to every idle
lease of the pool, each checked anew: one whose work landed is returned as the takeover returns it, its quiet local
changes preserved first, under a CAS on its lease, its holder still gone and its slot as the check found it, its slot
free with its record, returned as the coldest free slot of its pool. The output is `lease_reclaim` of `brd schema`,
exit 0.

#### Scenario: An idle lease whose work landed
- **WHEN** reclaim finds an idle lease whose work landed
- **THEN** it returns it as the takeover returns it (`reclaimed`, each with `landed`, `stopped_servers`, `cleaned`)
  [@test] crates/bd-lease/src/takeover_test.rs (`reclaim_returns_the_idle_leases_whose_work_landed_and_keeps_the_rest`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_reclaim`)

#### Scenario: An idle lease whose only work is quiet local changes
- **WHEN** reclaim finds an idle lease whose only work is quiet local changes, with `--dry-run` or not
- **THEN** it preserves them and returns the lease (`reclaimed` with `preserved`), the slot free and clean
- **AND** a dry run names the directory and the number of the changes, writes nothing and no patch
  [@test] crates/bd-lease/src/preserve_test.rs (`reclaim_preserves_the_quiet_local_changes_of_an_idle_lease_and_a_dry_run_names_them`)

#### Scenario: An idle lease with work
- **WHEN** reclaim finds an idle lease with work
- **THEN** it keeps the lease and records its check (`kept`, as `idle_with_work`)
  [@test] crates/bd-lease/src/takeover_test.rs (`reclaim_returns_the_idle_leases_whose_work_landed_and_keeps_the_rest`)

#### Scenario: The other free slots after a reclaim
- **GIVEN** free slots returned after an idle lease went quiet, measured by `brd lease disk`
- **WHEN** reclaim returns the idle lease
- **THEN** each of them keeps its `returned` and its epoch
- **AND** the next `brd lease disk` takes their bytes from its cache and measures only the reclaimed slot
  [@test] crates/pool-disk/src/disk_test.rs (`a_reclaim_leaves_the_measures_of_the_other_free_slots_valid`)

#### Scenario: A lease it cannot judge
- **WHEN** a lease is not quiet for an hour, busy, changed meanwhile or its check failed
- **THEN** it is `skipped` with its reason

#### Scenario: A lease whose holder is unknown
- **GIVEN** a `ready` lease whose get recorded no holder process
- **WHEN** reclaim runs, with `--dry-run` or not
- **THEN** it is `skipped` as `holder_unknown`, checked by nothing, and stays `ready`
  [@test] crates/bd-lease/src/takeover_test.rs (`reclaim_names_a_lease_without_a_holder_as_holder_unknown`)

#### Scenario: A dry run
- **WHEN** reclaim runs with `--dry-run`
- **THEN** it checks the same and writes nothing

#### Scenario: The return time of a reclaimed slot
- **GIVEN** free slots of the pool, some returned before an idle lease went quiet and some after
- **WHEN** reclaim returns the idle lease
- **THEN** its `returned` is below that of every other free slot of the pool and is not its number before the lease
- **AND** `last_returned` keeps the highest number of the pool
- **AND** its `returned_at` is the earliest of the time its lease went quiet (the later of its get and the last change
  of the reflog of the slot) and the times of the other free slots, none when one of them has none
- **AND** a brd that orders by the number alone and a brd that orders by the time first both take it last for a get
  and first for the trim and the shrink
  [@test] crates/lease-pool/src/lease_test.rs (`a_reclaimed_slot_is_the_coldest_free_slot_of_its_pool_by_number_and_by_time`)
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_below_the_minimum_reclaims_an_idle_lease_and_shrinks_its_slot_before_the_hot_one`)

#### Scenario: A number of an earlier free period
- **GIVEN** a reclaim gave its slot a number that a measure of `brd lease disk` of an earlier free period has
- **WHEN** `brd lease disk` runs
- **THEN** it measures the reclaimed slot again, as its measure names the reclaimed lease
- **AND** the other free slots keep their measures
  [@test] crates/pool-disk/src/disk_test.rs (`a_reclaimed_slot_with_the_number_of_an_earlier_free_period_is_measured_again`)

#### Scenario: No number left below the other free slots
- **GIVEN** a pool whose lowest free slot has the number 0, or 1 while the reclaimed slot had 0
- **WHEN** reclaim returns an idle lease
- **THEN** the other free slots move up by `RECLAIM_ROOM`, and the reclaimed slot takes the number below them
- **AND** a leased slot keeps its number
  [@test] crates/lease-pool/src/lease_test.rs (`a_reclaim_with_no_number_left_below_moves_the_free_slots_up_once`)

### Requirement: Reclaim: The trash is deleted once the last reclaimed slot is free

The trash of every reclaimed lease MUST be deleted once the last one is free (`trash_left`), so none waits for the
delete of another's build output.

#### Scenario: Several reclaimed leases
- **WHEN** reclaim returns several leases
- **THEN** it deletes their trash once every reclaimed slot is free
  [@test] crates/bd-lease/src/takeover_test.rs (`reclaim_deletes_the_trash_once_every_reclaimed_slot_is_free`)

### Requirement: Trim: Trim keeps every pool of the machine within its limit

`brd lease trim [--max <n>] [--plan]` MUST trim every pool of this machine: the pool of `-C`, wherever it lives, and
each pool under `~/.branch-deck/pool` whose slots name their repository (the `.git` file of a slot). A pool keeps
`--max`, else `branchdeck.leaseMaxSlots` of its repository's git config (a whole number, the machine's, so never
`.branchdeck.toml`), else 10 slots; a value that does not parse is the default, named as `config_error`.

#### Scenario: The limit
- **WHEN** `branchdeck.leaseMaxSlots` is set, or does not parse
- **THEN** the pool keeps that whole number of slots, or the default with `config_error`
  [@test] crates/lease-pool/src/trim_test.rs (`the_limit_is_a_whole_number_of_slots`)

### Requirement: Trim: Past the limit the free slots a get would take last go first

Past the limit, the free slots of a pool MUST go one by one, the ones a get would take last first: the ones whose add
never finished in reverse order of joining, then the ones returned longest ago. A leased slot, a host slot and a slot
with a lease of any state MUST count and stay, and so MUST a free slot marked dirty, whose changes made without a lease
may be their only copy, and a named one never returned, such as a worktree that `brd lease adopt` kept where it was,
as the eviction keeps them.

#### Scenario: A pool past its limit
- **WHEN** a pool has more slots than its limit
- **THEN** its free slots past the limit go, the ones returned longest ago first, with their output bases
  [@test] crates/bd-lease/src/trim_test.rs (`a_trim_deletes_the_free_slots_past_the_limit_returned_longest_ago_first_with_their_output_bases`)

#### Scenario: A reclaimed slot past the limit
- **GIVEN** a reclaimed slot and two free slots returned after its lease went quiet
- **WHEN** a trim keeps two slots
- **THEN** the reclaimed slot goes, and the two free slots stay
  [@test] crates/bd-lease/src/takeover_test.rs (`the_trim_deletes_a_reclaimed_slot_before_the_free_slots_returned_after_its_lease_went_quiet`)

#### Scenario: A dirty slot and one never returned
- **WHEN** a trim comes to a free slot marked dirty, or a named one never returned
- **THEN** it stays, and the pool stays past its limit
  [@test] crates/bd-lease/src/trim_test.rs (`a_trim_keeps_a_dirty_free_slot_and_one_never_returned`)

### Requirement: Trim: A slot goes only under the cleaning marker

A slot MUST go only under the `cleaning` marker, set under the pool lock while it is free, so no get reserves it: its
Bazel servers stopped as a get stops them, and git's fsmonitor daemon of its worktree (`stop_fsmonitor_daemon`, where its
git dir holds the socket). Then its directory moves into the trash of its pool, `git worktree remove
--force` drops its admin directory (`forget_slot`, refused while the directory is there), and its entry leaves the
state.

#### Scenario: The fsmonitor daemon of a slot
- **GIVEN** git's fsmonitor daemon watches two free slots
- **WHEN** a trim removes one of them
- **THEN** the daemon of the removed slot no longer listens, as it outlives the move and the delete of its worktree on
  Linux, and the daemon of the kept slot watches on
  [@test] crates/bd-lease/src/trim_test.rs (`a_trim_stops_the_fsmonitor_daemon_of_each_slot_it_removes`)

#### Scenario: A busy slot
- **WHEN** a slot has another process in it, or its server does not exit
- **THEN** it stays free and is named (`busy`, with the processes) and the next one goes instead
  [@test] crates/bd-lease/src/trim_test.rs (`a_free_slot_with_a_process_in_it_stays_and_the_next_one_goes`)

#### Scenario: The number directory of a slot
- **WHEN** the slot is the only directory of `<pool>/<n>`
- **THEN** `<pool>/<n>` moves into the trash, a log left beside it included; else the slot
  [@test] crates/lease-pool/src/trim_test.rs (`the_number_directory_of_a_slot_goes_with_it_when_the_slot_is_its_only_directory`)

### Requirement: Trim: Only a directory of the pool's repository goes

The removal of a slot (the trim, the eviction, the removal of the slots whose add never finished) MUST move only a
directory of the pool's repository: a linked worktree of it, its `.git` and its admin directory naming each other, or,
for a slot whose add never finished, a directory with no `.git`. Another directory at the path of a slot, such as a
worktree of another repository or a checkout a person made there, MUST stay as it is.

#### Scenario: A directory that is no worktree of the repository
- **WHEN** the `.git` of a free slot names no admin directory of the pool's repository
- **THEN** the slot stays as it is, with what is in it, and the next one goes instead
  [@test] crates/bd-lease/src/trim_test.rs (`a_free_slot_that_is_no_worktree_of_its_repository_stays`)

### Requirement: Trim: The Bazel output bases of a slot go with it

The Bazel output bases of a slot that goes MUST go with it: the output user roots are found by the `bazel-out` link (or
`out/bazel-out`) of the workspaces of the source checkouts and of every slot (the checkout and each directory right in
it with a workspace file), and each output base of a root names its workspace in `DO_NOT_BUILD_HERE`; every one whose
workspace is in the slot goes (`output_bases`).

#### Scenario: The roots and the output bases
- **WHEN** the trim looks for the output bases of a slot
- **THEN** it finds the roots by the `bazel-out` links and reads the workspace of each output base
  [@test] crates/lease-pool/src/output_bases_test.rs (`the_roots_are_found_by_the_bazel_out_links_of_the_workspaces_of_a_checkout`, `the_output_bases_of_a_root_name_their_workspace_and_the_gone_ones_of_a_pool_are_orphans`)

### Requirement: Trim: An output base whose slot is gone goes too

An output base whose slot is gone (its workspace in a pool directory, `<pool>/<n>/<name>` missing) MUST go too
(`orphans`), unless its server runs; one of a slot that is there MUST stay, also when the commit of the slot lacks its
workspace.

#### Scenario: A pool within its limit
- **WHEN** a pool is within its limit and an output base names a workspace that is gone
- **THEN** no slot goes, but that output base does
  [@test] crates/bd-lease/src/trim_test.rs (`a_pool_within_its_limit_is_not_trimmed_but_the_output_bases_of_gone_workspaces_go`)

### Requirement: Trim: The deletes run side by side once every pool is done

The deletes MUST run once every pool is done, side by side (8 threads over the entries of what the trash holds): each
slot names the bytes its directory and its output bases freed (`freed_bytes`), the output the sum and the volume what
it gained (`volume_freed_bytes`, `statfs` before and after) and has free now (`free_bytes`). The output is `lease_trim`
of `brd schema`, exit 0.

#### Scenario: The deletes and their bytes
- **WHEN** the trim deletes
- **THEN** every path is deleted side by side and its bytes counted
  [@test] crates/lease-pool/src/trim_test.rs (`every_path_is_deleted_side_by_side_and_its_bytes_counted`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_trim`)

### Requirement: Trim: A plan names what would go and deletes nothing

`--plan` MUST name the same slots and output bases and write and measure nothing.

#### Scenario: A trim plan
- **WHEN** `brd lease trim --plan` runs
- **THEN** it names what would go and deletes nothing
  [@test] crates/bd-lease/src/trim_test.rs (`a_trim_plan_names_what_would_go_and_deletes_nothing`)

### Requirement: Disk: The disk report names the bytes of every slot of the pool of the repository

`brd lease disk [--all] [--cached] [--fresh]` MUST report the pool of the repository it runs in (`-C`, else the
current directory) and its orphans. With `--all` it MUST report every pool and every orphan of this machine, as the
trim finds them. Without a `du`, per slot it MUST name `state`, `holder`, `returned`, the bytes its builds wrote
(`build`, `output_bases`), their sum (`bytes`), `measured_at` and `cached`.

#### Scenario: The bytes of each slot
- **WHEN** `brd lease disk` runs
- **THEN** each slot names its build directories and output bases with their bytes, and keeps them until the slot is
  leased
  [@test] crates/bd-lease/src/trim_test.rs (`the_disk_report_names_the_bytes_of_each_slot_and_keeps_them_until_the_slot_is_leased`)

#### Scenario: The build directories
- **WHEN** the clean rules of a slot name nested directories
- **THEN** the report names the outermost of them, `build`
  [@test] crates/pool-disk/src/disk_test.rs (`the_build_dirs_of_a_slot_are_the_outermost_dirs_its_clean_rules_name`)

#### Scenario: The pool of the repository and every pool
- **WHEN** `brd lease disk` runs in a repository, and the machine also has the pool of another repository
- **THEN** the report names the pool of the repository and its orphans only
- **AND** `--all` names every pool and every orphan of the machine, and `--all --cached` the latest measure of each
  orphan
  [@test] crates/bd-lease/src/trim_test.rs (`the_disk_report_names_the_pool_of_the_repository_and_with_all_every_pool`)

### Requirement: Disk: The report names what each pool holds and what a trim deletes next

Per pool the report MUST name `max_slots`, `past_limit` (the free slots a trim would delete now), `bytes`,
`trash_bytes` and the output bases of its main worktree (`checkout_bases`), which no trim deletes; each free slot a trim
deletes now is `trims_next`, by the order of the trim itself (`trim_order`); then the `orphans`, the `free_bytes` of the
volume and `min_free`.

#### Scenario: The pools of the report
- **WHEN** `brd lease disk` reports a pool past its limit
- **THEN** the free slots a trim deletes now are `trims_next`, in `trim_order`
  [@test] crates/bd-lease/src/trim_test.rs (`the_disk_report_names_the_bytes_of_each_slot_and_keeps_them_until_the_slot_is_leased`)

### Requirement: Disk: Each slot names what its worktree holds of its own

Each slot MUST also have `worktree_bytes`, what its worktree holds of its own beside its build directories, which its
walk skips: its files rewritten since the clone it came from (each move by the diff writes the files it changes, which
then share no block with the template).

#### Scenario: The worktree and the build directories count apart
- **WHEN** the report measures a slot
- **THEN** `worktree_bytes` counts the files of its worktree, not its build directories, which count apart
  [@test] crates/bd-lease/src/trim_test.rs (`the_disk_report_names_the_bytes_of_each_slot_and_keeps_them_until_the_slot_is_leased`)

### Requirement: Disk: Every byte counted is what a delete frees

Every byte counted MUST be what a delete frees: on macOS the private size of a file (`ATTR_CMNEXT_PRIVATESIZE` of
`getattrlistbulk`, the blocks no APFS clone shares), elsewhere its blocks (Linux) or its length (Windows). A file of `n`
hard links counts `1/n` of its bytes at each link; a link counts as itself, a directory nothing of its own; the walks of
a call run side by side, 8 threads over one queue taken from the earliest walk.

#### Scenario: A clone
- **WHEN** a file of a slot is an APFS clone
- **THEN** it counts only the blocks it shares with no other file
  [@test] crates/pool-disk/src/walk_test.rs (`a_clone_counts_only_the_blocks_it_shares_with_no_other_file`)

#### Scenario: Roots side by side and hard links
- **WHEN** the walks of a call run
- **THEN** each root is counted side by side, what counts apart is skipped, and a file of two links counts half at each,
  once in a root that holds both
  [@test] crates/fs-walk/src/walk_test.rs (`a_walk_counts_each_root_side_by_side_skips_what_counts_apart_and_a_hard_link_its_share`, `the_parts_of_a_tree_are_the_subtrees_of_at_most_the_node_entries_and_the_directories_above_them`)

### Requirement: Disk: Each thread of a walk reads every directory into one buffer of its own

On macOS each thread of a walk MUST read every directory into one buffer of its own for `getattrlistbulk` (128 KiB).
The thread MUST make this buffer when it takes its first directory, not once per directory.

#### Scenario: A walk of many directories
- **WHEN** a walk reads 201 directories
- **THEN** it allocates at most one read buffer for each of its 8 threads
- **AND** a walk of one directory allocates at most one read buffer
  [@test] crates/fs-walk/tests/walk_buffer.rs (`a_walk_allocates_one_read_buffer_per_thread_not_per_directory`)

### Requirement: Disk: The bytes of a slot are kept and refreshed by what changed

The bytes of a slot MUST be kept in `$GIT_COMMON_DIR/branch-deck/disk/`, a file a slot, with its `returned`, its
reclaimed lease, whether it was leased, its mark of the history and the parts of its roots; `pool.json` there keeps the
output bases of the main worktree, the orphans and the trash. On macOS the default refresh MUST ask the history what
changed since that mark and walk only the changed parts. A slot that left the pool leaves `disk/`; the `disk.json` of
brd before 1.20 MUST stay.

#### Scenario: A changed file
- **WHEN** the history names a changed file of a slot
- **THEN** the refresh walks its deepest saved part, and a path no saved part holds selects its root
- **AND** the report streams the cached overview, then each finished slot
  [@test] crates/pool-disk/src/disk_test.rs (`disk_usage_streams_the_saved_report_then_each_finished_slot`, `a_changed_path_selects_the_deepest_saved_part_of_the_deepest_root`)

#### Scenario: A full walk
- **WHEN** the history lost events, the mark is none or of another volume, nothing was saved, or `--fresh` is given
- **THEN** the full slot is walked; a new root alone is walked whole

#### Scenario: A host slot cleaned after its measure
- **WHEN** the keeper cleaned a host slot after its saved measure (`cleaned_at` of the lend table)
- **THEN** the report walks the slot in full before every other walk, whatever the history says, and says `in full,
  first: the keeper cleaned it since its measure`; its saved bytes never show as what it holds
  [@test] crates/pool-disk/src/disk_test.rs (`a_host_slot_cleaned_after_its_measure_is_walked_again_first`)

#### Scenario: Linux, Windows and the output bases of the main worktree
- **WHEN** the report runs on Linux or Windows
- **THEN** a slot keeps its returned/leased cache policy, with 15 minutes for a leased slot, and the output bases of the
  main worktree and the orphans hold for 15 minutes
- **AND** on macOS the history checks the output bases of the main worktree, the orphans and the trash as it checks a
  slot

#### Scenario: The saved slots for a shrink
- **WHEN** a shrink orders the leased slots by the bytes of their build dirs
- **THEN** it reads them from `disk/` without a lock or a walk
  [@test] crates/pool-disk/src/disk_test.rs (`cached_build_bytes_are_the_build_roots_of_the_saved_slots`)

#### Scenario: The bytes of brd before 1.20
- **WHEN** a slot that `disk/` has not saved has bytes in the `disk.json` of brd before 1.20
- **THEN** it shows them with their age until its first walk, which they cannot spare, and the file stays
  [@test] crates/pool-disk/src/disk_test.rs (`the_bytes_of_brd_before_show_until_the_first_walk_of_a_slot`)

### Requirement: Disk: Cached reads the saved sizes without a walk

`--cached` MUST read the saved slot, trash and orphan sizes without a walk and conflict with `--fresh`; normal output
MUST name where the bytes of each slot come from (`walk`), their measurement age and the elapsed milliseconds. The
report writes nothing else, and counts as a read (`brd help`).

#### Scenario: Cached and fresh together
- **WHEN** `brd lease disk --cached --fresh` runs
- **THEN** it is refused, as the flags are mutually exclusive
  [@test] crates/bd-lease/src/disk_command.rs (`cached_and_fresh_disk_flags_are_mutually_exclusive`)

#### Scenario: The lines of the report
- **WHEN** the report prints a slot
- **THEN** its line names the cache source, the measurement age and the elapsed time
  [@test] crates/pool-disk/src/report_test.rs (`lines_name_the_slot_cache_source_age_and_elapsed_time`)

### Requirement: Disk: The report tells each step on stderr

`brd lease disk` MUST print a line on stderr when the report from `disk/` is ready, with the count of slots to check or
measure; on macOS a line after the check of the history, with its time and the slots it left late; a line for each
walked slot with its bytes, its count and why it was walked (`2 changed part(s) again`, `in full: nothing saved`); and
a last line naming the slots the budget or another report left saved. Stdout MUST stay one JSON object.

#### Scenario: The lines of a walk
- **WHEN** `brd lease disk --fresh` walks the three slots of a pool
- **THEN** the steps are the start with three slots to check or measure, one walked step for each slot, counted 1 to
  3, then the end
- **AND** a run with `--cached` tells only the start, with no slot to check or measure, and the end
  [@test] crates/bd-lease/src/trim_test.rs (`the_disk_report_tells_each_step_on_stderr`)

#### Scenario: The count after the FSEvents check
- **WHEN** the check of the history finds one of two measured slots changed
- **THEN** the check tells one slot to walk, and the walked step of that slot counts 1 of 1
  [@test] crates/pool-disk/src/disk_test.rs (`a_slot_event_counts_the_slots_that_the_history_check_left`)

### Requirement: Reclaimed: A command of another session in a taken-over slot is refused

A command of brd in a slot whose lease a get or a reclaim took over MUST be refused as `lease_reclaimed` (exit 4),
nothing changed, when another session than the one that holds it now runs it: the message names the old lease and
holder, the new one, the home branch and the old branch, which stays, and `next_steps` names
`brd lease get --holder <old holder> -C <home>`.

#### Scenario: The session of the old lease
- **WHEN** the session of the old lease runs a command of brd in the slot
- **THEN** it is refused as `lease_reclaimed`, nothing changed, and `next_steps` names a new get
  [@test] crates/bd-lease/src/takeover_test.rs (`a_command_of_another_session_in_a_taken_over_slot_is_refused_as_lease_reclaimed`)

### Requirement: Reclaimed: The session that holds the slot is told by its process

The session that holds it MUST be told by its process: refused unless the holder (pid and start time) is an ancestor of
bd, on Windows too. The check MUST read the state, no git, with a process scan only in such a slot; a chain of
ancestors cut below the init process MUST refuse nothing.

#### Scenario: The holder is an ancestor
- **WHEN** the holder recorded with its pid and start time is an ancestor of bd
- **THEN** the command is not refused
  [@test] crates/sync-utils/src/process_scan_test.rs (`an_ancestor_is_a_process_above_this_one_with_its_start_time`)

#### Scenario: A chain cut below the init process
- **WHEN** the chain of the ancestors ends at a parent younger than its child, past a link whose start the system
  won't tell or not, or on Windows at a shell or wrapper whose parent is no longer in the list (bd run by a bash
  script of Git for Windows)
- **THEN** the holder is neither found nor denied, and the command is not refused
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_chain_skips_the_runners_of_windows_and_ends_at_a_younger_parent_or_a_runner_whose_parent_is_gone`)

#### Scenario: A chain that ends at a program whose parent is gone
- **WHEN** on Windows the chain ends at a program that is no shell or wrapper whose parent is no longer in the list
  (`explorer` under the `userinit` that started it)
- **THEN** the chain is whole, and a live holder of another session is not an ancestor, so the command is refused
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_chain_skips_the_runners_of_windows_and_ends_at_a_younger_parent_or_a_runner_whose_parent_is_gone`)

### Requirement: Reclaimed: Reads pass and a coordinator may return the current lease

A read MUST pass, but `brd workspace`, the first command of a session; `brd lease status` MUST never refuse, and
`brd lease return --lease-id <current lease>` MUST pass, for a coordinator. A free slot with the record MUST refuse
every write, and a lease that a get is taking over every command.

#### Scenario: A read and the status
- **WHEN** another session runs a read, `brd workspace` or `brd lease status` in the slot
- **THEN** the read passes, `brd workspace` is refused, and `brd lease status` never refuses

#### Scenario: A free slot with the record and a slot being taken over
- **WHEN** a command runs in a free slot with the record, or in a lease that a get is taking over
- **THEN** every write is refused in the first, and every command in the second

### Requirement: Adopt: Adopt adds clean linked worktrees as free slots

`brd lease adopt <dir>...` MUST add each clean linked worktree of this repository as a free slot, where it is
(`adopted`), and list the refused ones with their code (`refused`, exit 4): not a linked worktree of this repository
(`not_a_slot`), held by the pool already (`slot_in_pool`), a process in it (`slot_busy`), local changes
(`dirty_worktree`).

#### Scenario: Clean worktrees and the rest
- **WHEN** `brd lease adopt` is given clean linked worktrees and others
- **THEN** it adds the clean ones and refuses the rest with their code
  [@test] crates/bd-lease/src/lease_test.rs (`adopt_adds_clean_linked_worktrees_and_refuses_the_rest`)

### Requirement: Adopt: Adopt with move moves each worktree into the pool

`brd lease adopt --move <dir>...` MUST, after the same checks, move each worktree to the next slot path
`<pool>/<n>/<repository name>` with `git worktree move` (never a plain rename), report `moved_from`, and remove the old
parent directory when it is left empty (`<treehouse pool>/<n>/`). Before the move it MUST stop git's fsmonitor daemon of
the worktree (`stop_fsmonitor_daemon`). The state file of Treehouse is not touched; Treehouse sees the old path as
missing.

#### Scenario: A move into the pool
- **WHEN** `brd lease adopt --move` moves a worktree
- **THEN** it is at the next slot path and the old empty parent directory is gone
  [@test] crates/bd-lease/src/lease_test.rs (`adopt_with_move_moves_the_worktree_into_the_pool`)

#### Scenario: The fsmonitor daemon of a moved worktree
- **WHEN** git's fsmonitor daemon watches the worktree that `brd lease adopt --move` moves
- **THEN** the daemon no longer listens after the move, as it would watch the old path until a reboot
  [@test] crates/bd-lease/src/lease_test.rs (`adopt_with_move_stops_the_fsmonitor_daemon_of_the_worktree`)

#### Scenario: The output base of a moved slot
- **WHEN** a slot was moved
- **THEN** it starts with a new, cold output base, as Bazel derives the output base from the workspace path
- **AND** the old one stays on disk until the user deletes it

### Requirement: Adopt: A worktree on another volume is refused

A worktree on another volume than the pool directory (`st_dev`) MUST be refused as `other_volume` (exit 4): a move
there copies every file.

#### Scenario: Another volume
- **WHEN** `brd lease adopt --move` is given a worktree on another volume
- **THEN** it is refused as `other_volume`

### Requirement: Adopt: The move holds no pool lock

The move MUST hold no pool lock: the target path is reserved first by a `preparing` entry of the adopt, so no get takes
it, and the free slot replaces the entry once the move is done (the entry goes when it failed).

#### Scenario: A get during the move
- **WHEN** a get runs while an adopt moves a worktree
- **THEN** the get does not wait for the move and does not take its target path
  [@test] crates/bd-lease/src/lease_test.rs (`adopt_with_move_holds_no_pool_lock_across_the_move`)

### Requirement: Host slots: The functions of the lend table

The functions of the table MUST be `lend` (a run, the pid of its process with its start, an affinity: `Lent` with the
slot, its lease id, `cleaned_at` and `generation`, or `Queued` with `ahead`, the lent runs and the slots in quarantine;
a repeat answers the same slot), `lend_waiting`, `checkout`, `give_back_run` (the slot of the run, else the run leaves
the queue), `fill`, `reclaim`, `shrink`, `set_limit`, and `read_host_slots`.

#### Scenario: The answers of a lend
- **WHEN** a run asks for a slot
- **THEN** `lend` answers `Lent` with the slot, or `Queued` with its place, and a repeat answers the same slot
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_run_gets_the_slot_of_its_affinity_else_the_one_used_longest_ago_else_waits_in_line`)

#### Scenario: The read of the table
- **WHEN** `read_host_slots` runs
- **THEN** it answers each slot, its state, the queue, the limit (`lend_waiting` and `checkout` below); `describe_state`
  and `is_abandoned` say a state in words

### Requirement: Host slots: A pid whose start a sandbox hides counts as alive

A pid whose start a sandbox hides MUST count as alive while it exists.

#### Scenario: A sandboxed process
- **WHEN** a sandbox hides the start of the process of a run
- **THEN** the run counts as alive while its pid exists

### Requirement: Host slots: The generation of a slot grows before each removal of files

The `generation` of a slot MUST grow by one with each give-back that discards changes and each clean, before their
removal of files, so also before a retry after a crash. So an agent that keys what its prepare steps made in the slot
by it never reuses a result that a give-back or a clean removed.

#### Scenario: A give-back after an abandoned lend
- **WHEN** `reclaim` gives back an abandoned lend before another run gets the slot
- **THEN** the `generation` of the slot grows, and the next run sees it
  [@test] crates/bd-lease/src/host_slots_test.rs (`an_abandoned_lend_is_given_back_by_reclaim_before_another_run_gets_the_slot`)

### Requirement: Host slots: A refusal of the table is a HostSlotRefusal

A refusal of the table MUST be a `HostSlotRefusal`: `UnknownSlot`, `NoSlot` or `NotLent` (no such slot, or not this
run's), `Busy` (another process acts on it) or `InvalidConfig` (a bad `branchdeck.hostSlots`).

#### Scenario: A refused call
- **WHEN** a call of the table names no such slot, a slot not this run's, a slot another process acts on, or the config
  is bad
- **THEN** it is refused with the matching `HostSlotRefusal`

### Requirement: Host slots: A waiting lend answers as soon as it gets a slot

`lend_waiting` MUST wait while the run is queued, as long as its process lives, and answer as soon as it gets a slot,
without a second call. It watches `branch-deck/` of the common dir before its first look, so no give-back between the
look and the wait is lost, wakes only on a change of `host-slots.json` or `leases.json`, and looks again at least every
5 s, as the end of a process makes no file event. A wait of many calls MUST keep one watch (`watch_lends`,
`lend_watching`).

#### Scenario: A slot given back during the wait
- **WHEN** a slot is given back while a run waits in `lend_waiting`
- **THEN** the run gets it without a second call
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_lend_that_waits_gets_the_slot_once_it_is_given_back`)

#### Scenario: A long wait
- **WHEN** the run waits
- **THEN** it gives its caller the queue once a minute (`host_runs::queue_line`: `run <id> waits <s> s: <n> runs ahead, …`)
- **AND** once the time is up it answers `Queued` with its place, and the ticket stays while the process lives

#### Scenario: A process that ends while it waits
- **WHEN** the process of the run ends while it waits
- **THEN** the answer is `ProcessGone`, and its ticket leaves the queue

#### Scenario: A wait in short looks
- **WHEN** a supervisor waits for a slot in looks of 2 s, so a cancel ends its wait
- **THEN** the whole wait starts one watch of the table, before its first look
  [@test] crates/host-agent/src/slots_test.rs (`a_wait_for_a_slot_keeps_one_watch_of_the_table_for_all_its_looks`)

#### Scenario: An event that may be a change of the table
- **WHEN** the watch tells an event of another name of its directory (the temporary file of a rename over the table),
  of the directory itself, a lost event or an error
- **THEN** the wait looks again at once, as at a change of the table; an event below the directory does not end it
- **AND** an event of the lock of the table or of the pool (`host-slots.lock`, `leases.lock`), of its holder record or
  of the temporary file of the record does not end it: a take of a lock changes neither file, and the take of each
  look of the wait itself would else wake it again at once
  [@test] crates/lease-pool/src/table_wake_test.rs (`a_wait_ends_at_an_event_of_its_table_and_at_any_event_that_may_be_one`, `a_take_of_the_lock_of_the_table_ends_no_wait`)

### Requirement: Host slots: A waiting lend gives back an abandoned slot itself

A queued `lend_waiting` MUST give back itself a slot that no process acts on (an abandoned lend or give-back, a
quarantine whose processes are gone), as `reclaim` gives it back and under the same CAS on its state, then look again at
once: the end of a process makes no file event, and the keeper's `reclaim` comes only once a minute.

#### Scenario: An abandoned slot during the wait
- **WHEN** a run waits and a slot is abandoned
- **THEN** the waiting lend gives it back itself and looks again
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_waiting_lend_gives_back_an_abandoned_slot_itself`)

#### Scenario: An upgrade of git or a failed give-back
- **WHEN** a live process upgrades git, or the give-back fails
- **THEN** the waiting lend skips this, and a give-back that fails is left to `reclaim`

### Requirement: Host slots: A give-back starts the maintenance the git config asks for

With `branchdeck.leaseMaintenance` true, a give-back MUST start `git maintenance run --auto --detach` in the common dir,
as a return does, also for a run without a slot, and say so (`maintenance_started`); a failed start never fails the
give-back. Without the setting it MUST start none.

#### Scenario: The maintenance of a give-back
- **GIVEN** `branchdeck.leaseMaintenance` true
- **WHEN** a run gives its slot back
- **THEN** the give-back starts the maintenance and says so
  [@test] crates/bd-cli/src/process_budget_test.rs (`the_host_slots_lend_give_back_and_shrink`)

### Requirement: Host slots: A fill leases the host slots as plain ready leases

A fill MUST lease the missing host slots up to `branchdeck.hostSlots` (git config of the host, 4 by default) as plain
`ready` leases of the holders `brd-host/1`, `brd-host/2`, … at the HEAD of the host checkout, detached, through the get
of the pool. `leases.json` MUST keep its format, so another brd and the app read the pool as before.

#### Scenario: The leases of a fill and the other commands
- **WHEN** a fill leased the host slots
- **THEN** a plain `brd lease get` never takes a host slot, `brd lease clean --free` skips it, the hint at idle leases
  does not name it, and a get with a holder `brd-host/…` is refused as `invalid_arguments`
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_fill_leases_the_host_slots_as_ready_leases_that_the_other_commands_leave_alone`)

#### Scenario: The format of the leases
- **WHEN** another brd or the app reads `leases.json`
- **THEN** a host slot lease reads in the format of before
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_host_slot_lease_keeps_the_format_of_leases_json`)

### Requirement: Host slots: A fill keeps a slot for each pin and one beside them

A fill MUST keep the live pins and one unpinned slot beside them, at least `branchdeck.hostSlots` and at most
`branchdeck.hostSlotsMax` (unset: none past `branchdeck.hostSlots`), and never past the limit of the last shrink. It
MUST add a slot only while the volume keeps `branchdeck.leaseMinFree` and one `branchdeck.hostSlotReserve` (60 GiB
without it) beside each new slot and one more.

#### Scenario: Two pins of a pool of one slot
- **WHEN** a pool of `branchdeck.hostSlots` 1 and `branchdeck.hostSlotsMax` 3 gets one pin, then two, then three
- **THEN** a fill keeps 2, then 3 slots, and none past 3; a volume without room for a new slot gets none
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_fill_keeps_a_slot_for_each_pin_and_one_beside_them_up_to_the_max_while_the_volume_has_room`)

#### Scenario: Pins under the limit of a shrink
- **WHEN** the same pool has the limit 2 of a shrink and gets one pin, then two
- **THEN** a fill keeps 2 slots for the first pin, and none past 2 for the second
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_fill_under_the_limit_of_a_shrink_keeps_a_slot_for_each_pin_up_to_the_limit`)

### Requirement: Host slots: The gets of a fill run side by side

The gets of a fill MUST run side by side: a free slot is reused at once, and the clones lock makes the clones one at a
time. A get that fails frees its number, and the first failure is the error; the slots got stay.

#### Scenario: A fill of several slots
- **WHEN** a fill leases several slots
- **THEN** its gets run side by side, and the clones run one at a time
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_gets_of_a_fill_run_side_by_side`)

### Requirement: Host slots: The lend table is written only under a leaf lock

The lend table is `$GIT_COMMON_DIR/branch-deck/host-slots.json`, which MUST be written only under `host-slots.lock`, a
leaf lock: held while the table changes, never across git, a clone, a process scan or another lock of the pool. Every
state of a slot but `idle` and `quarantined` MUST name the process that acts on it (`lent`, `filling`, `giving_back`,
`cleaning`, `shrinking`).

#### Scenario: The process of a state is gone
- **WHEN** the process that a state of a slot names is gone
- **THEN** the state is abandoned

### Requirement: Host slots: A lend gives the slot of the affinity, else the one used longest ago

A lend MUST give the run the idle slot that its affinity (`checkout-<12 hex>` of the client's checkout) used last, else
the idle slot used longest ago, else put the run in a first-come queue; a run gets a slot when fewer runs wait before it
than slots are idle. A repeat of a lend MUST get the same slot. A ticket of a gone process leaves the queue.

#### Scenario: The affinity, the slot used longest ago and the queue
- **WHEN** runs ask for slots
- **THEN** each gets the slot of its affinity, else the one used longest ago, else waits in line
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_run_gets_the_slot_of_its_affinity_else_the_one_used_longest_ago_else_waits_in_line`)

#### Scenario: An abandoned lend and a waiting run
- **WHEN** a lend is abandoned, or a run waits
- **THEN** the abandoned slot is not lent again before a give-back (of `reclaim` or of a waiting lend)
- **AND** each waiting run is a process of its own (the supervisor of the run), since its ticket lasts as long as its
  process
  [@test] crates/bd-lease/src/host_slots_test.rs (`an_abandoned_lend_is_given_back_by_reclaim_before_another_run_gets_the_slot`)

### Requirement: Host slots: A pin keeps one slot for the runs of its lease

A lend that asks for a pin (`LendRequest::pin`) MUST take the slot pinned to its checkout and wait for it while it is
lent, else take an idle slot and pin it. A lend without a pin of its own MUST take an idle unpinned slot first, else
the idle pinned slot whose pin was used longest ago that no queued run of the pin waits for and that is not the pin of
its checkout, and take that pin away. A run that waits for its pinned slot MUST wait for nobody's slot, until the
pin goes.

#### Scenario: The gate of a lease and its next run
- **WHEN** the gate of a lease holds its pinned slot and the next run of the lease asks for a slot
- **THEN** that run waits for the pinned slot alone (`Queued::pinned` names the slot and the run of the lease that
  holds it), a run of another checkout takes another slot, and the idle pinned slot that the run of the pin waits for
  is no slot for it: its `Queued::held` names the slot and the waiting run
- **AND** at the give-back of the gate the waiting run gets the pinned slot, ahead of runs that waited longer
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_pin_keeps_one_slot_for_the_runs_of_its_lease_that_wait_for_it`)

#### Scenario: Every idle slot pinned
- **WHEN** every idle slot is pinned to other leases and a run of another checkout asks for a slot
- **THEN** it takes the slot whose pin was used longest ago and says `SlotChoice::Yielded` with the pin it took; a
  pinning run pins it to its own lease, a run that pins nothing leaves it unpinned and its give-back refreshes no pin
- **AND** an idle unpinned slot goes first, and the next run of the lease that lost its pin takes another slot, cold,
  and pins it
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_run_of_another_checkout_takes_the_idle_pin_used_longest_ago_once_no_unpinned_slot_is_idle`, `a_pin_lapses_six_hours_after_its_last_run_and_the_end_of_its_lease_unpins_it`)

#### Scenario: A pin that does not yield
- **WHEN** a pinned slot is lent, or a run that asked for no pin finds only the idle pin of its own lease
- **THEN** neither yields: the run waits, `Queued::held` names the pin of its own lease, and a run behind it waits
  until a slot is given back, as `position` counts the run ahead as one that could take the same slots
- **AND** two runs that wait take two idle pins in the order of the queue, as each comes free
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_pinned_slot_yields_to_no_run_while_lent_or_to_a_run_of_its_own_lease`)

#### Scenario: A pin that went while its run waited
- **WHEN** a run waits for the slot of its pin and the pin is gone at its next ask (its lease ended)
- **THEN** it leaves its wait (`pin_waits`): `Queued::pinned` is none, and it counts as a run ahead of the runs behind it
- **AND** the slot given back goes to it first, and it pins it anew
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_run_whose_pin_went_while_it_waited_leaves_its_wait_and_counts_as_a_run_ahead`)

### Requirement: Host slots: A pin lives 6 hours after its last run or until its lease ends

A pin MUST live while its slot is lent and for 6 hours after its last run gave the slot back; a lend MUST take a pin
past its life away, and an unpin of its checkout (`unpin`) MUST take it at once.

#### Scenario: A lapsed pin and an unpin
- **WHEN** a pin waited 6 hours since its last run, or the end of its lease unpins its checkout
- **THEN** any run takes its slot, and a second unpin finds none
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_pin_lapses_six_hours_after_its_last_run_and_the_end_of_its_lease_unpins_it`)

### Requirement: Host slots: A give-back stops the processes of the run

A give-back MUST stop the processes in the slot that started after the lend and those that its run detached and that work
there (SIGTERM, up to 10 s, then SIGKILL, each only while its pid has its start), and leave its Bazel servers and older
processes. Then it MUST discard the changes (`reset --hard`, `clean -fd`, only when `status` shows any; ignored files
stay as the warm cache). Without a process scan (Windows) it goes on with `processes_checked: false`.

#### Scenario: A process of the run and an older one
- **WHEN** a process of the run and a process older than the lend are in the slot
- **THEN** the give-back stops the process of the run and leaves the older one
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_give_back_stops_the_processes_of_the_run_and_quarantines_the_slot_for_an_older_one`)

#### Scenario: A process that the run detached to another directory
- **WHEN** a process whose environment names the run (`BD_HOST_RUN`) works in `/` and names the slot or a path in it in
  an argument (`--project <slot>`)
- **THEN** the give-back stops it before the slot is cleaned, and one that outlives SIGKILL quarantines the slot
- **AND** a process of the run that works elsewhere and names no path of the slot goes on, and so does a process that
  names the slot without the variable
  [@test] crates/host-agent/tests/serve/detached.rs (`the_give_back_ends_a_detached_process_that_works_in_the_slot`)
  [@test] crates/sync-utils/src/process_scan_test.rs (`an_argument_names_a_directory_and_the_paths_below_it`)

### Requirement: Host slots: A process left after the give-back quarantines the slot

A process left after the stop MUST quarantine the slot: no run gets it, the queue answer names the process, and
`reclaim` gives the slot back once the process is gone.

#### Scenario: An older process in the slot
- **WHEN** a process is left in the slot after the give-back
- **THEN** the slot is in quarantine
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_give_back_stops_the_processes_of_the_run_and_quarantines_the_slot_for_an_older_one`)

#### Scenario: The process is gone
- **WHEN** the process of a quarantine is gone
- **THEN** `reclaim` gives the slot back, and the next run gets it
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_give_back_stops_the_processes_of_the_run_and_quarantines_the_slot_for_an_older_one`)

### Requirement: Host slots: The fsmonitor daemon of a host slot outlives the give-back

The `status` of a give-back MUST use the repository's own `core.fsmonitor` and `core.untrackedCache`. git's fsmonitor
daemon of the slot MUST outlive the give-back and never quarantine the slot, also when it started after the lend with
its working directory in the slot. With it, the `status` of the next give-back MUST still find every change of its run.

#### Scenario: The daemon started during the run
- **WHEN** git's fsmonitor daemon started in the slot after the lend
- **THEN** it outlives the give-back, and the next give-back finds every change of its run
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_fsmonitor_daemon_of_a_host_slot_outlives_the_give_back_and_the_changes_of_a_run_are_still_found`)

### Requirement: Host slots: The clean rules of a host slot run when they are due

After a give-back, the clean rules of the slot's own `.branchdeck.toml` MUST run when they are due: with
`branchdeck.hostSlotMaxSize`, when what they would free passes it (the stale objects of the kept units count), or when
the volume has less free space than `branchdeck.leaseMinFree` plus it; without it, after 50 runs or 7 days since the
last clean, or when the volume has less than `branchdeck.leaseMinFree`.

#### Scenario: By size, by free space and after fifty runs
- **WHEN** a give-back ends and the rules are due by size, by free space or by the number of runs
- **THEN** the clean rules of the slot run
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_host_slot_is_cleaned_by_size_by_free_space_and_after_fifty_runs`)

#### Scenario: By the stale objects
- **GIVEN** an idle host slot whose stale objects alone pass `branchdeck.hostSlotMaxSize`, and no stale unit
- **WHEN** a give-back ends
- **THEN** its clean rules run and the objects go
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_host_slot_is_due_by_the_stale_objects_of_its_kept_units`)

### Requirement: Host slots: An idle host slot is cleaned once it waited after its last run

The keeper MUST apply the clean rules of the slot's own `.branchdeck.toml` to an idle host slot that waited
`branchdeck.hostSlotIdleClean` (6 hours without it; `0` never) since its last run gave it back, when no clean came after
that run; a slot never lent, one that is not idle, one with a process of a run in it and the slot of a live pin stay
as they are.

#### Scenario: A slot idle after its run
- **WHEN** a host slot waited idle the time of `branchdeck.hostSlotIdleClean` since its last run, or 6 hours without it
- **THEN** its clean rules run once, not sooner, and never with `0`
  [@test] crates/bd-lease/src/host_slots_test.rs (`an_idle_host_slot_is_cleaned_once_it_waited_after_its_last_run`)

#### Scenario: The slot of a live pin
- **WHEN** an idle host slot is pinned to the checkout of a lease whose pin lives
- **THEN** the idle clean leaves it as it is, whatever `branchdeck.hostSlotIdleClean`, and cleans it once the pin lapsed
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_idle_clean_keeps_the_slot_of_a_live_pin_hot`)

### Requirement: Host slots: Clean host cleans every idle host slot now

`brd lease clean --host` MUST clean every idle host slot now (`--dry-run` only measures) and skip a slot that is not
idle or has a process in it, with the reason; it MUST conflict with `--free` and `DIR`.

#### Scenario: A clean of the host slots
- **WHEN** `brd lease clean --host` runs
- **THEN** it cleans the idle host slots and skips the others with the reason

### Requirement: Host slots: The keeper keeps the minimum free space without a get

`host_slots::keep_free`, which the keeper of brd-host runs once a minute, MUST keep the minimum free space of the volume
of the pool without a get: below `branchdeck.leaseMinFree` the trash, the reclaim of the idle leases, the trim of every
pool of the machine without its slots, the shrink and the eviction, each when the one before left the volume below it,
as a get takes them ("Get"). A host slot is no idle lease, and the shrink takes only the agent leases and the free
slots: it stays.

#### Scenario: The keeper below the minimum
- **WHEN** the volume of the pool is below `branchdeck.leaseMinFree` at a round of the keeper
- **THEN** it trims the pools of the machine without a get, and a free slot past `branchdeck.leaseMaxSlots` stays
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_keeper_keeps_the_free_slots_past_the_limit_below_the_minimum_free_space_without_a_get`)

#### Scenario: No minimum, no free space or an upgrade of git
- **WHEN** there is no minimum, the system tells no free space, or a live process upgrades git
- **THEN** the keeper deletes nothing

#### Scenario: The keeper reclaims idle leases
- **GIVEN** an idle lease whose work landed
- **WHEN** the volume of the pool is below `branchdeck.leaseMinFree` at a round of the keeper
- **THEN** it returns the lease without a get, its slot free with its record, and names it (`reclaimed`)
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_keeper_reclaims_the_idle_leases_whose_work_landed_without_a_get`)

### Requirement: Host slots: The keeper prunes ahead of the minimum

When the volume of the pool has `branchdeck.leaseMinFree` but less than one and a half of it, `host_slots::keep_free`
MUST run the shrink alone, up to one and a half of the minimum (`Relieved::ahead`): the `ready` agent leases of the
volume by the cargo rules of their leases, then the free slots with `keep` 0 and `age` 0, but the free slot each pool's
next get takes, and stop at the threshold. It MUST take the lock of the shrink of the machine only when no get holds
it.

#### Scenario: The prune ahead
- **GIVEN** a leased slot with stale units and two free slots with their build output
- **WHEN** the volume has the minimum but less than one and a half of it at a round of the keeper
- **THEN** the leased slot loses its stale units only, and the shrink stops once the volume has the threshold
- **AND** at a later round below the threshold the free slot returned longest ago loses its build output
- **AND** the free slot of the next get keeps its output, though the volume is still below the threshold
- **AND** no reclaim, trim, eviction or relief of a host slot runs
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_keeper_prunes_ahead_of_the_minimum_and_keeps_the_free_slot_of_the_next_get`)

#### Scenario: Above the threshold, or a get shrinks
- **WHEN** the volume has one and a half of the minimum, or a get holds the lock of the shrink of the machine
- **THEN** the keeper deletes nothing
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_keeper_prunes_ahead_of_the_minimum_and_keeps_the_free_slot_of_the_next_get`)

### Requirement: Host slots: A prune ahead deletes the left trash first

Before its shrink, a prune ahead of the minimum MUST delete the trash that earlier deletes left in the pools of the
machine on the volume: the rest of a stopped delete and the trash of gone runs, up to the threshold. It MUST run no
shrink when the volume has the threshold after it.

#### Scenario: The trash that earlier deletes left
- **GIVEN** the trash of a pool holds what a stopped delete left
- **WHEN** the keeper prunes ahead of the minimum
- **THEN** it deletes that trash first, and runs no shrink when the volume has the threshold after it
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_keeper_prunes_ahead_of_the_minimum_and_keeps_the_free_slot_of_the_next_get`)

### Requirement: Host slots: A prune ahead relieves no host slot

A prune ahead that ends below the minimum MUST relieve no host slot in its round (`ReliefRound`), as the volume had the
minimum at its measure. The next round measures the volume again and runs the whole relief.

#### Scenario: A prune ahead that ends below the minimum
- **GIVEN** an idle host slot with build output
- **WHEN** the volume has the minimum at the measure of a round, and a prune ahead ends below it
- **THEN** no host slot is relieved in that round
- **AND** the next round measures the volume below the minimum and runs the whole relief, the idle host slot among it
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_prune_ahead_that_ends_below_the_minimum_leaves_the_host_slots_to_the_next_round`)

### Requirement: Host slots: The keeper relieves the idle host slots used longest ago first

Below the minimum still, the keeper MUST relieve the idle host slots of every pool of the volume (`relieve_across`),
one by one, used longest ago first whatever its repository, a live pin's last and only below half of the minimum: in each,
`cleaning` meanwhile so no run gets it, its clean rules with keep 0 and age 0 as the shrink applies them, then, below
the minimum still, its Bazel output bases, its Bazel servers stopped first, as the trim removes them with a slot.

#### Scenario: The relief of the host slots
- **WHEN** the volume is below the minimum after the steps of the free slots
- **THEN** the keeper relieves the idle host slots, the one used longest ago first, until the volume has its minimum
- **AND** each relief moves the `generation` of the slot
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_keeper_relieves_the_idle_host_slots_used_longest_ago_first_until_the_volume_has_its_minimum`)

#### Scenario: A busy host slot and a server that does not exit
- **WHEN** a host slot is not idle, or a process of a run works in it, or a server of it does not exit
- **THEN** the slot is not touched, and a server that does not exit keeps every base

#### Scenario: The coldest slot of any pool and the slot of a pin
- **WHEN** the volume of several pools is below the minimum
- **THEN** the idle host slot used longest ago goes first, whatever its repository, and the slot of a live pin only
  below half of the minimum, after every other slot
- **AND** the line of the keeper names each slot with the rule that took it: `<repository> <n> <bytes> (the coldest
  idle slot)` or `(pinned, below half of the minimum)`
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_relief_across_the_pools_takes_the_coldest_slot_first_whatever_its_repository`, `a_relief_takes_the_slot_of_a_live_pin_last_and_only_below_half_of_the_minimum`, `a_relief_across_the_pools_takes_a_pinned_slot_last_and_only_below_half_and_names_each_rule`)
  [@test] crates/host-agent/tests/serve/lend.rs (`the_keeper_keeps_the_minimum_free_space_once_per_volume_and_waits_after_a_relief_that_left_it_low`)

### Requirement: Host slots: The keeper answers what went, not low disk space

Below the minimum after every step the keeper MUST answer what went and the free space, not the `low_disk_space` of a
get, whose advice is for an agent that asked for a slot.

#### Scenario: Still below the minimum
- **WHEN** the volume is below the minimum after every step of the keeper
- **THEN** it answers what went and the free space

### Requirement: Host slots: A relief round takes each volume once

One `ReliefRound` MUST take each volume once for the steps of the pools: a pool of the round on a volume that it took
measures nothing for them, and relieves only its own host slots. `host_slots::trim` is the trim of `brd-host trim`
([brd-host](../host/spec.md#trim)), with the same guard.

#### Scenario: Two pools on one volume
- **WHEN** a round comes to a second pool on a volume it took
- **THEN** that pool measures nothing for the steps of the pools and relieves only its own host slots

### Requirement: Host slots: Only the measure of the rules runs while a slot is given back

Only the git of that measure (one `ls-files` of the paths of the rules) MAY run while the slot is `giving_back`, so an
upgrade of git waits for it; the walk of the sizes MUST run once the slot is idle, and the clean then takes the slot only
while it is still idle. A clean MUST leave the slot idle before it deletes its trash, as a return of the pool frees the
slot first.

#### Scenario: The walk and the clean of a give-back
- **WHEN** a give-back measures and cleans its slot
- **THEN** it walks the sizes and deletes the trash of the clean once the slot is idle
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_give_back_walks_the_sizes_and_a_clean_deletes_its_trash_once_the_slot_is_idle`)

### Requirement: Host slots: A shrink gives the host slots past a count back to the pool

A shrink to a count MUST give the host slots past it back to the pool and keep the count as the limit of later fills
until it is lifted. It takes a slot that is idle, in quarantine or abandoned, also without a running agent, and MUST
refuse a slot that a live process has. It signals no process (a process in the slot refuses it).

#### Scenario: A shrink without the agent
- **WHEN** a shrink runs while no agent runs
- **THEN** it returns the host slots past the count
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_shrink_returns_the_host_slots_past_the_count_also_without_the_agent`)

### Requirement: Host slots: A shrink returns the slots through the return of the pool

A shrink MUST discard the changes, check the slot out at the commit it was leased at, so the snapshot commits of the
runs count as landed, and return it through the return of the pool without `--confirm-preserved` and without a second
`status`. It MUST delete the trash of all the slots it returned once the last one is free.

#### Scenario: The trash of a shrink
- **WHEN** a shrink returned several slots
- **THEN** it deletes their trash once every slot it returns is free
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_shrink_deletes_the_trash_once_every_slot_it_returns_is_free`)

### Requirement: Host slots: Reclaim takes up what no process acts on

`reclaim` MUST take up what no process acts on: drop the record of a fill that died before its get, give back an
abandoned lend or give-back, run an abandoned clean or shrink again, and return a `brd-host/<n>` lease that the table
does not name and whose number no live fill holds.

#### Scenario: A dead fill and a lease the table does not name
- **WHEN** `reclaim` finds the record of a fill that died before its get, and a `brd-host/<n>` lease the table does not
  name
- **THEN** it drops the record and returns the lease
  [@test] crates/bd-lease/src/host_slots_test.rs (`reclaim_drops_a_dead_fill_and_returns_a_lease_the_table_does_not_name`)

### Requirement: Host slots: The steps of reclaim run side by side

The steps of `reclaim` MUST run side by side, each on a slot of its own under the CAS of its state: a give-back waits up
to 10 s for the processes of its run, and no other slot waits for it.

#### Scenario: Several abandoned slots
- **WHEN** `reclaim` finds several slots to take up
- **THEN** their steps run side by side
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_steps_of_reclaim_run_side_by_side`)

### Requirement: Host slots: A hand return of a host slot is refused

A hand `brd lease return` of a host slot (its holder is `brd-host/<n>`, or the table names its lease id) MUST be refused
as `host_slot` (exit 4, `paths`) before any check or git; the refusal names `brd-host slots --local --shrink`.

#### Scenario: A return of a host slot by hand
- **WHEN** `brd lease return` runs in a host slot
- **THEN** it is refused as `host_slot`, naming `brd-host slots --local --shrink`
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_hand_return_of_a_host_slot_is_refused`)

### Requirement: Host slots: A checkout moves the lent slot to the commit by the diff

`checkout` of a run and a commit MUST move the slot lent to that run to the commit, detached, by the diff, as the get of
a reused slot does but without a `status`: a give-back, a fill and a clean leave the slot clean (its index, HEAD and
files agree, the ignored files aside). It answers `moved`: `Kept`, `Switched`, or `Forced` with git's reason. A run
without a slot is `NoSlot`, another run's slot `NotLent`.

#### Scenario: A run checks out its commit
- **WHEN** a run checks out its commit in its slot
- **THEN** the slot moves by the diff and the answer says how
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_run_checks_out_its_commit_in_its_slot_by_the_diff`)

#### Scenario: Git refuses the diff
- **WHEN** git refused the diff (exit 128, never after a signal)
- **THEN** every file is checked out, only while the table still lends the slot to the same run with the same lend: a
  call of a supervisor that died may still run, and the slot may be another run's by then

### Requirement: Host slots: The git of the host slots is fixed

A lend MUST run no git, a checkout the config, HEAD and one `reset`, a give-back one `status` (plus `reset` and `clean`
for a dirty slot, and the `maintenance` of `branchdeck.leaseMaintenance`), a shrink one config read, one `status`, HEAD,
a `reset` when the slot is not at the commit it was leased at, and the processes of a return but its config read and
its `status`.

#### Scenario: The git of a lend, a give-back and a shrink
- **WHEN** a run is lent a slot, gives it back, and a shrink returns it
- **THEN** they run the fixed processes, and a kill signals only the process that has the start time
  [@test] crates/bd-cli/src/process_budget_test.rs (`the_host_slots_lend_give_back_and_shrink`)
  [@test] crates/sync-utils/src/process_scan_test.rs (`a_kill_signals_only_the_process_that_has_the_start_time`)

### Requirement: Host objects: Have answers the commits the host has

`have` MUST answer the full ids of the commits that the repository has as commit objects, in their order, from one
`cat-file --batch-check`.

#### Scenario: The commits a host has
- **WHEN** `have` is asked for commits
- **THEN** it answers those the repository has as commit objects, in order
  [@test] crates/git-ops/src/host_objects_test.rs (`the_commits_a_host_has_are_its_commit_objects_in_order`)
  [@test] crates/bd-lease/src/host_objects_test.rs (`a_pack_lands_under_the_ref_of_its_run_until_the_give_back_of_the_run`)

### Requirement: Host objects: Ingest writes a pack and points the ref of the host at its commit

`ingest` of a ref (`HostRef::parse`: `run:<id>` or `base:<name>`) and a commit MUST write the pack of its input into the
object store and point `refs/branch-deck/host/run/<id>` or `refs/branch-deck/host/base/<name>` at the commit, in one ref
transaction. It answers the full ref, `objects` and `stored` (`Loose` or `Pack`). The pack MUST stream through, never
whole in memory.

#### Scenario: A small pack and a large one
- **WHEN** a pack has fewer objects than `receive.unpackLimit`, else `transfer.unpackLimit`, else 100
- **THEN** it goes to `unpack-objects`, which resolves the bases of a thin pack from the object store, as
  `receive-pack` does, and a larger one to `index-pack --stdin --fix-thin`
- **AND** it reads the 12-byte header across short reads
  [@test] crates/git-ops/src/host_objects_test.rs (`a_small_pack_lands_as_loose_objects_and_a_large_one_as_a_pack`)
  [@test] crates/git-ops/src/host_objects_test.rs (`the_unpack_limit_is_the_one_of_receive_else_transfer_else_100`)

#### Scenario: A stream that is no pack
- **WHEN** the stream is no pack, or git refuses the pack
- **THEN** it fails with git's words after the rest of the stream was read, so the sender is never blocked
  [@test] crates/git-ops/src/host_objects_test.rs (`a_stream_that_is_no_pack_is_refused_and_read_to_its_end`)

### Requirement: Host objects: The name of a host ref is one safe component

A name of 1 to 128 characters of `A-Z a-z 0-9 . _ -`, the first one a letter or a digit, without `..` and not ending in
`.lock`, and a full commit id MUST be required (`HostRefRefusal`).

#### Scenario: An unsafe name or a short id
- **WHEN** `ingest` gets another name or a commit id that is not full
- **THEN** it is refused with `HostRefRefusal`
  [@test] crates/sync-utils/src/host_ref_name_test.rs (`a_host_ref_name_is_one_safe_component`)

### Requirement: Host objects: The refs of the host go when no run needs them

When a pack last moved each ref of the host MUST be kept in `$GIT_COMMON_DIR/branch-deck/host-refs.json` (its lock a
leaf, as the one of the lend table). The give-back of a run MUST delete the run ref of its pack (`deleted_ref`), also
for a run that had no slot; a run that sent no pack costs no git. With `branchdeck.leaseMaintenance` true, an ingest
MUST start the maintenance after the ref (`maintenance_started`).

#### Scenario: The give-back of a run
- **WHEN** a run that sent a pack gives its slot back
- **THEN** the run ref of its pack is deleted
  [@test] crates/bd-lease/src/host_objects_test.rs (`a_pack_lands_under_the_ref_of_its_run_until_the_give_back_of_the_run`)
  [@test] crates/git-ops/src/host_objects_test.rs (`the_refs_of_the_host_move_and_go_in_one_transaction`)

#### Scenario: Refs that no run needs
- **WHEN** a run ref has no lend and no ticket of a live process an hour after its pack, or a base ref was moved by no
  pack for 14 days
- **THEN** `reclaim` deletes it (`deleted_refs`)
  [@test] crates/bd-lease/src/host_objects_test.rs (`reclaim_deletes_the_refs_that_no_run_needs`)

### Requirement: Host objects: Show answers the text of a file and the ids of paths

`show` of a commit, a blob path and id paths MUST answer the text of the file of the blob path (its path, id and text;
none when the commit has no file there) and the object id of each id path (a blob, the tree of a directory, the commit
of a gitlink; none for no object), from one `cat-file --batch`.

#### Scenario: A file and paths
- **WHEN** `show` is asked for a file and paths of a commit
- **THEN** it answers the text of the file and the ids of the paths
  [@test] crates/git-ops/src/host_objects_test.rs (`show_answers_the_text_of_a_file_and_the_ids_of_paths`)

#### Scenario: A refused show
- **WHEN** the repository lacks the commit, a path has an empty, `.` or `..` component, or the file is over 1 MiB
- **THEN** it is refused (`ShowRefusal`)

### Requirement: Host objects: The git of the runs is the one their PATH finds first

`find_git` of `run_path` MUST find the git that the `PATH` of the runs finds first, the `bin` of Homebrew before
`/usr/bin`, with its version. The floor of a host is `HOST_MIN_VERSION` (2.56.0, above the 2.54 of brd itself, a
constant of the code).

#### Scenario: The bin of Homebrew and the version
- **WHEN** `find_git` looks for git
- **THEN** the `bin` of Homebrew comes before `/usr/bin`
- **AND** a version parses as git prints it (`2.50.1 (Apple Git-155)`, `2.45.1.windows.1`), and a release candidate
  comes before its release
  [@test] crates/lease-pool/src/host_git_test.rs (`a_version_parses_releases_candidates_and_the_apple_git`, `the_bin_of_homebrew_comes_before_usr_bin`)

### Requirement: Host objects: The ensure brings the git of the host to the floor

`ensure_host_git` MUST bring that git to the floor: nothing at the floor; below it `brew install git` when the `bin` of
Homebrew has no git, else `brew upgrade git` (in `/`, `HOMEBREW_AUTO_UPDATE_SECS=0`, `HOMEBREW_NO_INSTALL_CLEANUP=1`,
at most 30 min), and `upgraded: true`. Its waits and Homebrew go to the progress of its caller.

#### Scenario: Below the floor
- **WHEN** the git of the host is below the floor
- **THEN** the ensure installs or upgrades git with Homebrew
  [@test] crates/bd-lease/src/host_git_test.rs (`ensure_installs_or_upgrades_git_with_homebrew_below_the_floor`)
  [@test] crates/lease-pool/src/host_git_test.rs (`the_plan_installs_upgrades_or_refuses_with_a_hint`)

#### Scenario: Another Homebrew process holds the lock of git
- **WHEN** another Homebrew process holds the lock of git (`has already locked`, `already in progress`)
- **THEN** the ensure tries again every 10 s and takes a git that meets the floor meanwhile as the end of that process
  [@test] crates/lease-pool/src/host_git_test.rs (`a_lock_of_another_homebrew_process_is_told_by_its_words`)

#### Scenario: No way to the floor
- **WHEN** the host has no Homebrew, a git comes before the one of Homebrew in the `PATH`, or an upgrade fails or
  leaves the git below the floor
- **THEN** the ensure refuses as `OldGit` with the hint: the install of Homebrew on macOS, a newer source of packages
  elsewhere

#### Scenario: A test
- **WHEN** a test sets `BD_TEST_HOST_BREW` or `BD_TEST_HOST_MIN_VERSION`
- **THEN** the first names a fake Homebrew (`none`: none), the second another floor

### Requirement: Host objects: No run uses git while Homebrew replaces it

A run MUST NOT use git while Homebrew replaces it, and the lend table is the lock: the ensure records the upgrade in the
table first (`git`: `upgrading`, its process and command), then waits until no slot is lent, filled, cleaned, shrunk or
given back by a live process and no host-object call of a live process runs (`users`, below), then runs Homebrew. The
wait MUST have no limit: Homebrew never starts under a live user of git, and a gone one does not count.

#### Scenario: Lent slots and lends during an upgrade
- **WHEN** an upgrade waits for the lent slots
- **THEN** Homebrew runs once they are given back
- **AND** while a live process upgrades, a lend only queues and answers `git_upgrading` with the command, and the queue
  line of a waiting lend says that git is upgrading
  [@test] crates/bd-lease/src/host_git_test.rs (`the_upgrade_waits_for_the_lent_slots_and_the_lends_queue_while_it_runs`)

#### Scenario: A live and a gone host-object call
- **WHEN** an upgrade finds a host-object call of a live process and one of a gone process
- **THEN** it waits for the live one only
- **AND** once a minute it says the busy slots, the host-object calls with their processes and the seconds it waited
  (`… waits for the users of git (<s> s so far): 1 is lent to …, 2 host-object calls of the processes …`)
  [@test] crates/bd-lease/src/host_git_test.rs (`the_upgrade_waits_for_a_live_host_object_call_and_not_for_a_gone_one`)

#### Scenario: A failed upgrade and a refusal
- **WHEN** an upgrade fails or panics before the end of Homebrew, or the ensure refuses
- **THEN** the failed upgrade removes its record, and a refusal stays in the table (`git`: `refused`): every lend
  refuses with it as `OldGit` until a later ensure finds the floor
  [@test] crates/bd-lease/src/host_git_test.rs (`without_homebrew_ensure_and_the_lends_refuse_until_git_meets_the_floor`)

### Requirement: Host objects: Each host-object call is a git user of the table

Each host-object call (`have`, `ingest`, `show`, and `snapshot` and `changes` of Host runs) MUST be a git user of the
table while it runs: it adds its process to `users` under the lock and removes it at its end, also on an error or a
panic. The library functions do this, so each caller gets it.

#### Scenario: A call during an upgrade
- **WHEN** a live process records an upgrade and no slot is busy
- **THEN** the call waits, without a limit, until the upgrade ends or its process is gone: a change of the table wakes
  it, and it looks again every 5 s
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_host_object_call_waits_for_an_upgrade_of_git_but_a_scan_of_a_lent_run_goes_on`)

#### Scenario: A scan of a lent run
- **WHEN** a slot is busy, as the scans and the `show` of a run come while its slot is lent
- **THEN** the call adds itself, since Homebrew can't start then, and the run and the upgrade would else wait for each
  other

### Requirement: Host objects: The steps of the keeper skip while git is upgrading

While a live process upgrades git, a step that would take a slot or run git for the keeper MUST skip, with the refusal
"The git of the host is upgrading" with the command (`GitUpgrading`). The give-back of a lent run MUST still run, as
Homebrew waits for it, but its run ref stays for `reclaim`, and `reclaim` deletes no ref meanwhile.

#### Scenario: A fill, a clean, a shrink and reclaim
- **WHEN** a fill, a clean, a shrink or `reclaim` runs while git is upgrading
- **THEN** a fill adds no slot and runs no git, a clean and the clean after a give-back skip, a shrink sets its limit
  and refuses each slot past it
- **AND** each step of `reclaim` but the queue and the dead fills has the refusal as its `error`, so a later `reclaim`
  takes it up
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_fill_a_clean_a_shrink_and_reclaim_skip_while_git_is_upgrading`)

#### Scenario: Clean host during an upgrade
- **WHEN** `brd lease clean --host` runs while git is upgrading
- **THEN** it skips every host slot with that reason, before any git

### Requirement: Host objects: Two ensures never both run Homebrew

The ensure MUST record its upgrade, its refusal or the ready git under the lock of the table, and only while no live
process records an upgrade, also another call of its own process. Else it leaves that record as it is, says once a
minute that another upgrade runs and its command, waits for its end and plans the git again.

#### Scenario: A second ensure
- **WHEN** an ensure runs while a live process records an upgrade
- **THEN** it never records over it, and waits for its end
  [@test] crates/bd-lease/src/host_git_test.rs (`a_second_ensure_never_records_over_the_upgrade_of_a_live_process`)

### Requirement: Host objects: The git of the host objects is fixed

`have` and `show` MUST run one `cat-file` each, `ingest` of a small pack the config, `unpack-objects` and one
`update-ref`, and the give-back of a run that sent a pack one more `update-ref`.

#### Scenario: The git of have, ingest and show
- **WHEN** `have`, `ingest` and `show` run
- **THEN** they run the fixed processes
  [@test] crates/bd-cli/src/process_budget_test.rs (`the_host_objects_have_ingest_and_show`)

### Requirement: Host runs: A commit of the files of a worktree is what add all stages

A commit of the files of a worktree (`worktree_commit`) MUST be what `git add --all` stages, on HEAD, without a write of
the index, the files or the refs of the worktree: one `status --porcelain=v1 -z --no-renames` of its index, read only,
in the untracked mode of the repository (its `core.fsmonitor` and `core.untrackedCache` apply).

#### Scenario: The paths the status names
- **WHEN** the status names paths of the worktree
- **THEN** a file is written by `hash-object -w --stdin-paths` (its clean filter and end of line apply) with the mode
  of its executable bit, a link by its target, a directory with `.git` as the gitlink of its HEAD, a missing file as a
  deletion, an untracked directory by its files (`ls-files --others --exclude-standard`)
- **AND** one `fast-import` writes the commit from the tree of HEAD, and one ref transaction deletes its temporary ref
  [@test] crates/git-ops/src/worktree_snapshot_test.rs (`the_commit_of_a_worktree_is_what_add_all_stages_from_its_files_or_a_copy_of_its_index`)

#### Scenario: An edited file whose blob holds CRLF
- **WHEN** a tracked file that holds a CRLF, whose blob in the index is text with CRLF, is edited under `text=auto`,
  where `git add` keeps its bytes as they are (the safer autocrlf)
- **THEN** it is written as it is (`hash-object -w --no-filters`), with its CRLF, after one `check-attr` and one
  `cat-file --batch` of its index blob; a file under `text` or the old `crlf`, and a new file, take the conversion,
  and a file under `-text` its bytes, neither reading the index blob; a binary file with a lone CR costs no `check-attr`;
  a CRLF that the chunks of the read split is a CRLF
  [@test] crates/git-ops/src/worktree_snapshot_test.rs (`a_crlf_blob_edited_under_text_auto_keeps_its_crlf_as_add_does`, `the_old_crlf_attribute_and_text_off_take_the_filters_as_add_does`, `a_crlf_split_by_the_chunks_of_the_read_is_kept_as_add_keeps_it`)

#### Scenario: `ident` beside a kept CRLF blob
- **WHEN** such a file has `ident`, a `filter` or a `working-tree-encoding` too, whose bytes only `git add` gives
- **THEN** the commit takes the copy of the index, and is what `git add` stages
  [@test] crates/git-ops/src/worktree_snapshot_test.rs (`ident_beside_a_kept_crlf_blob_takes_the_index_copy`)

#### Scenario: A wide change
- **WHEN** the change of the worktree is wide
- **THEN** the objects of the commit are loose (no pack file per run)
  [@test] crates/git-ops/src/worktree_snapshot_test.rs (`a_wide_change_leaves_loose_objects_and_no_pack`)

### Requirement: Host runs: Some worktrees take a copy of the index instead

A repository with `core.fileMode` or `core.symlinks` false, a path with a newline and a nested repository without a
commit MUST take a copy of the index instead (in a private directory of the git dir, removed afterwards): one add of the
paths, or of every path above 256 paths or when a path went away meanwhile, and one `write-tree`. Both MUST give the
same commit for the same tree.

#### Scenario: The copy of the index
- **WHEN** the repository has `core.fileMode` false, or many paths changed
- **THEN** the copy of the index gives the same commit for the same tree, and adds many paths at once
  [@test] crates/git-ops/src/worktree_snapshot_test.rs (`the_commit_of_a_worktree_is_what_add_all_stages_from_its_files_or_a_copy_of_its_index`, `a_clean_worktree_is_head_and_the_copy_adds_many_paths_at_once`)

### Requirement: Host runs: The snapshot of a run answers the tree of its slot

`snapshot_run` of a run MUST answer the tree of the files of the slot lent to the run as `git add --all` stages them
(`tree`: the tracked and the untracked files that git does not ignore, a deletion, a staged deletion and rename, a mode,
a link, a gitlink, a filtered file), with `n`, `path`, `head` and `changed` (the count of the status entries); the slot
index MUST stay byte for byte. A run without a slot is `NoSlot`.

#### Scenario: The scans of a slot
- **WHEN** a run scans its slot before and after its command
- **THEN** each scan names the tree of the slot, and the index of the slot stays
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_scans_of_a_slot_name_its_tree_and_the_patch_of_its_command`)
  [@test] crates/git-ops/src/worktree_snapshot_test.rs (`the_commit_of_a_worktree_is_what_add_all_stages_from_its_files_or_a_copy_of_its_index`, `a_clean_worktree_is_head_and_the_copy_adds_many_paths_at_once`)
  [@test] crates/git-ops/src/worktree_snapshot_test.rs (`a_wide_change_leaves_loose_objects_and_no_pack`)

### Requirement: Host runs: The changes of a run stream a patch beside the patch file

`changes_run` of a run, a base tree and a patch file MUST answer the tree as `snapshot_run` does and, when it differs
from the base, stream `diff-tree -r -p --binary --full-index --no-renames <base> <tree>` into a new file beside the
patch file, then rename it onto the patch file, so a link there is replaced, never followed (`patch_bytes`). A tree
equal to the base MUST write no file.

#### Scenario: The patch of a command
- **WHEN** the command of a run changed the slot
- **THEN** `changes_run` writes the patch between the two trees
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_scans_of_a_slot_name_its_tree_and_the_patch_of_its_command`)

#### Scenario: A link at the path of the patch
- **WHEN** a link lies at the path of the patch file
- **THEN** the patch replaces it and applies
  [@test] crates/git-ops/src/worktree_snapshot_test.rs (`the_patch_between_two_trees_applies_and_replaces_a_link_at_its_path`)

### Requirement: Host runs: The git of a scan is fixed

A scan MUST run the config, HEAD and its tree (one `log`) and one `status`; when something changed, one `hash-object`,
one `fast-import` and one `update-ref`.

#### Scenario: The git of the scans of a lend
- **WHEN** a run scans its slot
- **THEN** it runs the fixed processes
  [@test] crates/bd-cli/src/process_budget_test.rs (`the_host_slots_lend_give_back_and_shrink`)

### Requirement: Host runs: The snapshot of the client answers its commit and its candidates

`git_ops::host_client::snapshot` MUST answer `commit`, `head`, `changed` (the status entries; none for `Scan::Head`,
which reads no status), `candidates` and the `base` (the tip of `origin/master`, else of `master`, absent without both).
`repository_name` answers the directory of the main worktree without `.git`. The index, the files and the refs MUST
stay.

#### Scenario: The commit of the working tree
- **WHEN** the snapshot runs with `Scan::WorkingTree`
- **THEN** `commit` is HEAD when the tree is that of HEAD, else a commit on HEAD by
  `bd-host <bd-host@bd-host.invalid>`, dated as the committer of HEAD, so the same tree on the same HEAD is the same
  commit
- **AND** with another scan `commit` is HEAD
  [@test] crates/git-ops/src/host_client_test.rs (`the_commit_of_the_working_tree_is_head_or_the_same_commit_on_head_for_the_same_tree`)

#### Scenario: The candidates
- **WHEN** the snapshot names its candidates
- **THEN** they are HEAD and its first-parent ancestors at the distances 1, 2, 4 … up to the farthest distance
  (`FARTHEST`, 65536), then the merge bases of HEAD with `origin/master` and `master`, each once
  [@test] crates/git-ops/src/host_client_test.rs (`the_candidates_are_the_powers_of_two_and_the_merge_bases`)

#### Scenario: The name of the repository
- **WHEN** `repository_name` runs
- **THEN** it answers the directory of the main worktree
  [@test] crates/git-ops/src/host_client_test.rs (`the_name_of_a_repository_is_the_directory_of_its_main_worktree`)

#### Scenario: A snapshot of brd-host
- **WHEN** `brd-host run` takes the snapshot of its checkout
- **THEN** it reads what its scan names and ships its own commit
  [@test] crates/git-ops/src/host_client_test.rs (`a_snapshot_of_bd_host_reads_what_its_scan_names_and_ships_its_own_commit`)

### Requirement: Host runs: The pack of a commit is a private file

`pack_commit_until` MUST stream `pack-objects --revs --thin --no-use-bitmap-index --stdout --progress` into a new file of mode 0600 in the
directory of its caller (mode 0700; `<git_dir>/branch-deck/host/packs/` for `brd-host run`), never a name of the shared
temporary directory, and answer its `path` and `bytes`; `commit_count` answers the commits (`rev-list --count`). Every
id MUST be full. The host takes the pack with `lease_pool::host_refs::ingest`.

#### Scenario: The thin pack
- **WHEN** the client packs a commit
- **THEN** the pack is a private file that the host takes
- **AND** each progress line of git goes to the caller, and a minute without a line kills git
- **AND** the caller removes the file; a pack file there older than a day goes at the next pack
  [@test] crates/git-ops/src/host_client_test.rs (`the_thin_pack_is_a_private_file_that_the_host_takes`)

#### Scenario: A shallow host
- **WHEN** the client has a bitmap index, and the host has a shallow clone
- **THEN** each delta of the pack has its base in the pack or in the trees of the commits that the host has
  [@test] crates/git-ops/src/host_client_test.rs (`a_shallow_host_takes_the_pack_of_a_client_with_a_bitmap_index`)

#### Scenario: A stop of the caller
- **WHEN** the caller stops the pack
- **THEN** git is killed, the pack fails as cancelled and leaves no file
  [@test] crates/git-ops/src/host_client_test.rs (`a_cancelled_pack_fails_and_leaves_no_file`)

### Requirement: Host runs: The patch of a run applies to the files all or nothing

`apply_patch` MUST apply the patch of `changes_run` to the files of the worktree, not its index, all or nothing
(`apply --whitespace=nowarn`), and answer the count of the files (`apply --numstat`). It is the one write of the user's
working tree beside the guarded update: what the user asked a run for (`brd-host run --apply`).

#### Scenario: A patch that applies and one that does not
- **WHEN** the client applies the patch of a run
- **THEN** a patch that applies changes the files, and one that does not fails and changes nothing
  [@test] crates/git-ops/src/host_client_test.rs (`the_patch_of_a_run_applies_to_the_files_all_or_nothing`)

#### Scenario: The only write of the working tree beside the guarded update
- **WHEN** the safety scan reads the production code
- **THEN** the apply of `apply_patch` is the one write of the working tree beside the guarded update
  [@test] crates/git-executor/src/worktree_safety_test.rs (`production_code_never_writes_the_working_tree`)

### Requirement: Host runs: The git of the snapshot and the pack is fixed

The snapshot of a clean checkout MUST run HEAD (`log`), one `rev-list`, one `for-each-ref` and a `merge-base` per base
ref; `Scan::Status` adds the config and one `status`, and `Scan::WorkingTree` with changes the writes of a scan. The
pack MUST run one `pack-objects`, and the count one `rev-list`.

#### Scenario: The git of a snapshot and a pack
- **WHEN** `brd-host run` takes a snapshot and packs its commit
- **THEN** it runs the fixed processes
  [@test] crates/git-ops/src/host_client_test.rs (`a_snapshot_of_bd_host_reads_what_its_scan_names_and_ships_its_own_commit`, `the_thin_pack_is_a_private_file_that_the_host_takes`)

### Requirement: Error codes: Each error code has its exit code

The errors of `brd lease` MUST exit with the exit code of their code as the table of the scenario gives it.

#### Scenario: The exit of each code
- **WHEN** a command of `brd lease` fails with a code
- **THEN** it exits with the exit of its row

  | Exit | Codes |
  |---|---|
  | 2 | `invalid_arguments`, `no_lease`, `lease_mismatch`, `not_a_slot`, `slot_in_pool` |
  | 3 | `locked` (the pool lock, the lock of the `worktree` commands, a clones lock no record names a live holder of; retryable) |
  | 4 | `slot_busy`, `host_slot`, `unlanded_commits`, `dirty_worktree`, `branch_exists`, `other_volume`, `low_disk_space`, `no_baseline` (a source without commits), `resolve_in_progress`, `lease_reclaimed`; `brd lease pick`: `home_branch_switched`, `no_home_branch`, `unchecked_tree` and the refusals of `brd pick` |

### Requirement: Error codes: The outputs match brd schema

The outputs MUST match `brd schema` (`lease_get`, `lease_pick`, `lease_return`, `lease_status`, `lease_adopt`,
`lease_clean`, `lease_reclaim`, `lease_trim`, `lease_disk`, `lease_notes`, and `notes` of `brd notes`).

#### Scenario: The outputs of the lease commands
- **WHEN** a command of `brd lease` prints its output
- **THEN** it matches its output of `brd schema`
  [@test] crates/bd-lease/src/lease_test.rs (`lease_outputs_match_the_schema`)
  [@test] crates/bd-lease/src/takeover_test.rs (`a_get_takes_over_an_idle_lease_whose_commits_landed`, `reclaim_returns_the_idle_leases_whose_work_landed_and_keeps_the_rest`)
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_get_that_must_add_a_slot_waits_for_the_one_that_adds_a_slot`)
  [@test] crates/bd-lease/src/lease_clean_test.rs (`clean_skips_a_busy_slot_and_a_dry_run_deletes_nothing`, `clean_leased_applies_only_the_cargo_rules_of_a_leased_slot`)
  [@test] crates/bd-lease/src/notes_test.rs (`a_session_without_a_lease_gets_notes_of_its_holder_that_its_lanes_share`)

#### Scenario: Every output in the schema
- **WHEN** `brd schema` runs
- **THEN** it lists every output
  [@test] crates/bd-cli/src/schema_test.rs (`schema_lists_every_output`)

### Requirement: Error codes: The slot writes stay in lease_slot.rs

The slot writes (`checkout` twice, `reset`, `clean` twice) MUST stay in `crates/git-ops/src/lease_slot.rs`, with their
exact counts in the worktree safety scan.

#### Scenario: The worktree safety scan
- **WHEN** the worktree safety scan reads the production code
- **THEN** it finds the slot writes only in `crates/git-ops/src/lease_slot.rs`, with their exact counts
  [@test] crates/git-executor/src/worktree_safety_test.rs (`production_code_never_writes_the_working_tree`)

### Requirement: Notes: A lease has notes outside its worktree that outlive the return

The get of an agent's lease MUST make its notes in the pool directory (`notes/<lease id>/`, the record `<lease
id>.json` beside) and link `notes.local` of the worktree to them. A return MUST take the link out first and keep the
notes; a get MUST set aside what an earlier lease left at `notes.local` (`left-<uuid>`). A clone leaves `notes.local`
out; a get whose notes fail MUST leave none. No slot scan, trim, disk report or status MAY take `notes/` for a slot.

#### Scenario: The get links the notes
- **WHEN** an agent gets a lease
- **THEN** `notes.local` of its worktree links to the notes of the lease in the pool directory, which the answer names
  (`notes`), and what the agent writes there is in that directory
  [@test] crates/bd-lease/src/notes_test.rs (`the_notes_of_a_lease_outlive_its_return_and_the_next_holder_of_the_slot_starts_empty`)
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_notes_of_a_lease_outlive_its_return_and_the_next_lease_starts_empty`)

#### Scenario: The return keeps the notes
- **WHEN** the lease is returned and the slot leased again
- **THEN** the link left the worktree, the notes stay with the return in their record, and the next holder's
  `notes.local` is an empty one of its own
  [@test] crates/bd-lease/src/notes_test.rs (`the_notes_of_a_lease_outlive_its_return_and_the_next_holder_of_the_slot_starts_empty`)

#### Scenario: What an earlier lease left
- **GIVEN** a `notes.local` that an earlier lease left in a slot (a brd before the notes, a return that could not move
  it)
- **WHEN** a get leases the slot
- **THEN** it goes into notes of its own, returned, and the new `notes.local` is empty
  [@test] crates/lease-pool/src/lease_notes_test.rs (`what_an_earlier_lease_left_in_notes_local_is_set_aside`)

#### Scenario: A get whose notes fail
- **GIVEN** a get whose notes fail after their directory is made (their record can't be written)
- **THEN** neither the directory nor the link stays, and the get goes on without notes
  [@test] crates/lease-pool/src/lease_notes_test.rs (`a_get_whose_notes_fail_leaves_none`)

#### Scenario: The notes are no slot
- **GIVEN** the notes of a returned lease beside the slots, and a worktree an agent made in notes
- **WHEN** a trim deletes every free slot of the pool, and the pools of the machine are listed
- **THEN** the notes stay whole and listed, no status names a slot in them, and the worktree in them names no pool
  [@test] crates/bd-lease/src/notes_test.rs (`a_trim_of_every_slot_keeps_the_notes_in_the_pool_directory`)
  [@test] crates/lease-pool/src/trim_test.rs (`a_worktree_in_the_notes_of_a_pool_directory_names_no_pool`)
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_expiry_deletes_nothing_beside_the_notes_in_the_pool_directory`)

### Requirement: Notes: The notes are no change of the worktree

The get MUST add `/notes.local` to `info/exclude` of the repository where the file lacks that line, once, after what it
holds, and no status of the pool (the return, the takeover, the dirty check of a get) MAY count an untracked
`notes.local`, or a file in it, as a local change, also where `info/exclude` lost the line.

#### Scenario: The exclude
- **WHEN** gets lease slots of a repository
- **THEN** `info/exclude` holds `/notes.local` once, after its own lines
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_notes_are_excluded_once`)

#### Scenario: A return without the exclude
- **GIVEN** a lease with notes whose `info/exclude` lost the line
- **WHEN** the lease is returned
- **THEN** the return succeeds without a discard, and the notes stay
  [@test] crates/bd-lease/src/notes_test.rs (`the_notes_are_no_local_change_of_the_worktree`)

#### Scenario: Every untracked file shown
- **GIVEN** `notes.local` is a directory (no link), `info/exclude` lost the line, and `status.showUntrackedFiles=all`,
  so git names each file in it
- **WHEN** the lease is returned
- **THEN** the return succeeds without a discard, and the files are in the notes of the lease
  [@test] crates/bd-lease/src/notes_test.rs (`a_directory_of_notes_is_no_local_change_with_every_untracked_file_shown`)

### Requirement: Notes: brd lease notes finds the notes of a lease

`brd lease notes` MUST name the notes of `--lease-id`, of every lease of `--holder` (got last first), else of the lease
of the worktree of `-C`, else of every lease of the pool: holder, slot, branch, directory, the times of the get and the
return, whether it is held, when it expires, its bytes, with `--list` its files (the first 1000). It is read only.
`brd lease status` and the return MUST name the notes of each lease, wherever they are.

#### Scenario: The notes of the own lease and of a returned one
- **WHEN** `brd lease notes` runs in a leased worktree, and `brd lease notes --holder <name> --list` after its return
- **THEN** the first names the held lease, which never expires; the second the returned one, with its files and when
  it expires; the status and the return name the directory
  [@test] crates/bd-lease/src/notes_test.rs (`the_notes_of_a_lease_outlive_its_return_and_the_next_holder_of_the_slot_starts_empty`)
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_files_of_the_notes_are_listed_by_path`)

### Requirement: Notes: The notes of a returned lease expire

The notes of a returned lease MUST expire `branchdeck.leaseNotesKeep` (`14d` by default, `0` for ever) after the later
of the return (else the get) and a preserve of its changes, deleted by `brd lease trim` (`expired_notes`; `--plan`
only names them) and the keeper of a host in every place of the notes, never while the pool holds the lease or where
its state can't be read. A directory without a record MUST expire by its modification time. `brd lease disk` MUST
count them.

#### Scenario: The trim deletes expired notes
- **GIVEN** the notes of a lease returned 15 days ago and of a lease held for 15 days
- **WHEN** `brd lease trim` runs, after a `--plan`, and with `branchdeck.leaseNotesKeep` `0` or `30d` before
- **THEN** only the trim with the default deletes the notes of the returned lease; the plan names them, and the held
  lease keeps its notes
  [@test] crates/bd-lease/src/notes_test.rs (`the_notes_of_a_returned_lease_expire_through_the_trim_and_never_while_held`)
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_notes_expire_after_the_return_and_never_while_the_lease_is_held`)

#### Scenario: The notes of preserved changes
- **GIVEN** the notes of a lease whose changes were preserved, returned or not
- **THEN** they expire `branchdeck.leaseNotesKeep` after the later of the return and the preserve
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_notes_of_preserved_changes_expire_after_the_preserve_too`)

#### Scenario: The disk report
- **WHEN** a lease has notes and `brd lease disk` runs
- **THEN** its pool counts them in `notes_bytes`
  [@test] crates/bd-lease/src/notes_test.rs (`the_disk_report_counts_the_notes_of_the_pool`)

#### Scenario: A directory without a record
- **GIVEN** a directory of the notes without a record (a get that stopped before it wrote one)
- **THEN** it expires `branchdeck.leaseNotesKeep` after its modification time, never with `0` nor for a held lease
  [@test] crates/lease-pool/src/lease_notes_test.rs (`a_directory_without_a_record_expires_by_its_age`)

#### Scenario: The state can't be read
- **GIVEN** the notes of a lease past their keep, and a state of the pool that can't be read
- **WHEN** the keeper expires the notes
- **THEN** it deletes none, since no lease is known to be held; without the state file it deletes them
  [@test] crates/lease-pool/src/lease_notes_test.rs (`no_notes_expire_where_the_state_of_the_pool_cannot_be_read`)

### Requirement: Notes: Without a link the notes are a directory the return moves

Where the system makes no link (Windows without the right to make one), `notes.local` MUST be a directory of the
worktree, the record MUST say so (`linked: false`), and the return MUST move its entries into the notes of the lease.

#### Scenario: No link
- **GIVEN** a system that makes no link
- **WHEN** a lease writes into `notes.local` and is returned
- **THEN** `notes.local` leaves the worktree and its files are in the notes of the lease
  [@test] crates/lease-pool/src/lease_notes_test.rs (`without_a_link_the_return_moves_the_notes_out_of_the_worktree`)

### Requirement: Notes: The notes move across volumes

Where the slot and the notes are on two volumes (a worktree that `brd lease adopt` kept where it was, on another disk
than the pool directory), every move of the notes (the set-aside of a get, the return of a directory) MUST copy
what no rename moves, then remove the source; a copy that fails MUST be removed, the source kept whole.

#### Scenario: Two volumes
- **GIVEN** a slot on another volume than the notes, which no rename crosses
- **WHEN** a get sets aside what an earlier lease left, and a return moves a directory of notes
- **THEN** the files are copied into the notes with their content, permissions and modification time, the slot keeps
  no `notes.local`, and no copy is left beside the notes; a copy that cannot be put in place is removed and the source
  stays
  [@test] crates/lease-pool/src/lease_notes_test.rs (`what_an_earlier_lease_left_in_notes_local_is_set_aside`)
  [@test] crates/lease-pool/src/lease_notes_test.rs (`without_a_link_the_return_moves_the_notes_out_of_the_worktree`)
  [@test] crates/sync-utils/src/fs_retry_test.rs (`a_move_across_two_volumes_copies_the_tree_and_removes_the_source`)
  [@test] crates/sync-utils/src/fs_retry_test.rs (`a_move_across_two_volumes_that_fails_keeps_the_source_whole`)

### Requirement: Notes: The notes of a brd before are read where they are

The root of a new lease MUST follow from its slot, `<pool dir>/<n>/<name>` → `<pool dir>/notes`, in a pool directory of
Branch Deck (the config's, one of `~/.branch-deck/pool`, a marked root), else `notes` of the get's pool directory. A
reader MUST look there, then in `branch-deck/notes/` of the common dir of a brd before, read and expired, never moved.
A fetch of brd-host MUST write through `notes.local` only into notes whose record names its checkout as the slot.

#### Scenario: The root of a slot
- **WHEN** a get leases a slot `<pool dir>/<n>/<name>`, or a worktree outside the pool directory
- **THEN** the notes are in `notes` of that pool directory, or of the pool directory of the get
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_root_of_the_notes_follows_from_a_slot_of_a_pool_directory_only`)

#### Scenario: The notes of a brd before
- **GIVEN** the notes of a lease in `branch-deck/notes/` of the common dir
- **WHEN** `brd lease notes --lease-id` runs, the lease is returned, and its notes pass their keep
- **THEN** they are named there with their files, nothing moves them, the return closes them where the link points,
  and the trim deletes them there
  [@test] crates/bd-lease/src/notes_test.rs (`the_notes_of_a_brd_before_are_named_where_they_are_and_expire_there`)
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_notes_of_a_brd_before_are_read_where_they_are_and_expire_there`)

#### Scenario: A fetch of brd-host
- **WHEN** a fetch of brd-host writes through `notes.local` to notes of a lease in the pool directory
- **THEN** it writes there while their record names the checkout as the slot, and takes no write while it names
  another
  [@test] crates/host-client/src/fetch_test.rs (`a_fetch_writes_through_notes_local_only_into_the_notes_of_the_lease_of_its_checkout`)

### Requirement: Notes: The expiry deletes only the notes of Branch Deck of its repository

The expiry MUST delete a directory without a record only in a root Branch Deck made (its marker `.branch-deck-notes`,
the old place in the common dir), and only the notes of its own repository (`repository` of the record, else the one
of its slot), so neither a user's `notes` beside an adopted worktree nor the held lease of another repository that
shares the pool directory loses a file. `brd lease notes` lists only the notes of its repository.

#### Scenario: A user's notes beside an adopted worktree
- **GIVEN** a worktree adopted where it is, `~/work/2026/repo-wt`, and a `~/work/notes` of the user with old files
- **WHEN** the notes are read and expired
- **THEN** that directory is no place of the notes, and nothing in it is deleted
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_notes_of_a_user_beside_an_adopted_worktree_are_never_read_nor_deleted`)

#### Scenario: Two repositories in one pool directory
- **GIVEN** a pool directory that two repositories share, a returned lease of one and a held lease of the other
- **WHEN** the first expires its notes past their keep
- **THEN** only its own returned notes go; the held notes of the other stay, and it lists none of them
  [@test] crates/lease-pool/src/lease_notes_test.rs (`a_shared_pool_directory_expires_only_the_notes_of_its_own_repository`)

### Requirement: Notes: brd notes names where the notes of a session go

`brd notes --holder <name>` MUST make the notes of that holder without a lease once, `holder-<name>/` with its record
in `notes` of the pool directory, and find them again from the shared checkout or any lease, moving `touched_at`, with
no link and nothing written in a checkout or `info/exclude`. Without `--holder` it MUST name the notes of the lease of
-C, and elsewhere be `invalid_arguments` that names `brd notes --holder <your name>`.

#### Scenario: The notes of a lead and its lanes
- **GIVEN** a lead in the shared checkout without a lease, and a lane in a lease
- **WHEN** the lead runs `brd notes --holder lead`, and the lane `brd notes --holder lead` in its lease
- **THEN** the first makes the notes in the pool directory, nothing changes in the shared checkout, and the second
  names the same `path` with `made: false`
- **AND** `brd notes` without `--holder` in the shared checkout is `invalid_arguments`
  [@test] crates/bd-lease/src/notes_test.rs (`a_session_without_a_lease_gets_notes_of_its_holder_that_its_lanes_share`)
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_notes_of_a_holder_are_made_once_and_found_again`)

#### Scenario: brd notes in a lease
- **WHEN** `brd notes` runs in a leased worktree without `--holder`
- **THEN** it names the notes of the lease, which `notes.local` links to
  [@test] crates/bd-lease/src/notes_test.rs (`brd_notes_in_a_lease_names_the_notes_of_the_lease`)

#### Scenario: brd notes writes no ref, config, index or working tree
- **WHEN** `brd notes --holder probe` runs
- **THEN** no ref, config, index, working tree or `info/exclude` changes, and the notes are in the pool directory
  [@test] crates/bd-cli/src/agent_help_test.rs (`read_only_commands_write_no_ref_config_index_or_working_tree`)

### Requirement: Notes: No brd before reads the notes of a holder

The record of the notes of a holder MUST have no `slot`, which every brd before requires, so none lists them or expires
them by the time of their first run.

#### Scenario: A brd before
- **GIVEN** the notes of a holder
- **THEN** their record has no `slot` and does not parse as the record a brd before requires, and the directory has
  its record beside it
  [@test] crates/lease-pool/src/lease_notes_test.rs (`a_brd_before_reads_no_record_of_the_notes_of_a_holder`)

### Requirement: Notes: brd lease notes lists the notes of a holder apart

`brd lease notes` MUST list the notes of holders without a lease in `holder_notes`, apart from `notes` of the leases,
found by `--holder`, by `--lease-id holder-<name>` and in the list of every note, with `--list` their files.

#### Scenario: The notes of a holder beside those of the leases
- **GIVEN** the notes of the holder `lead` and a lease of another holder
- **WHEN** `brd lease notes --holder lead --list`, `--lease-id holder-lead` and `brd lease notes` run
- **THEN** the first two name them in `holder_notes` with their files and `notes` empty; the last lists the lease in
  `notes` and them in `holder_notes`
  [@test] crates/bd-lease/src/notes_test.rs (`a_session_without_a_lease_gets_notes_of_its_holder_that_its_lanes_share`)

### Requirement: Notes: The holder of notes has a plain name

The holder of notes MUST be 1 to 64 lowercase ASCII letters, digits, `.`, `_` or `-`, a letter or a digit first and
last, else `invalid_arguments` and nothing made: no path, no flag, one spelling on a file system that ignores case.
Notes of that holder of another repository, in a pool directory that two share (`branchdeck.leasePool`), MUST be
refused (`invalid_arguments`) and kept as they are.

#### Scenario: A name that is no plain name
- **WHEN** `brd notes --holder` runs with `../up`, `Lead`, `two words` or a name of 65 characters
- **THEN** it is `invalid_arguments`, and no notes are made
  [@test] crates/lease-pool/src/lease_notes_test.rs (`a_holder_name_that_is_no_plain_name_makes_no_notes`)
  [@test] crates/bd-lease/src/notes_test.rs (`brd_notes_refuses_a_holder_that_is_no_plain_name`)

#### Scenario: Notes of that holder of another repository
- **GIVEN** a pool directory that two repositories share, and the notes of the holder `lead` of the other one
- **WHEN** `brd notes --holder lead` runs
- **THEN** it is refused, and the notes of the other stay as they are
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_notes_of_a_holder_of_another_repository_are_refused`)

### Requirement: Notes: The notes of a holder expire after their last use

The notes of a holder MUST expire `branchdeck.leaseNotesKeep` after their last use, the later of their last `brd notes`
and the newest write in them, deleted by `brd lease trim` (`expired_notes`, `returned_at` that last use; `--plan` only
names them) and the keeper of a host, never with `0`. The expiry MUST walk the notes only once their last
`brd notes` is past the keep, and stop at the first write that holds them. `brd lease disk` MUST count them.

#### Scenario: A write holds the notes
- **GIVEN** the notes of a holder whose last `brd notes` is past the keep, with a newer write in them
- **WHEN** they are expired before and after the keep of that write, and after a later `brd notes`
- **THEN** the write and the run each hold them for the keep, a plan deletes nothing, and then they go
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_notes_of_a_holder_expire_after_their_last_use`)
  [@test] crates/bd-lease/src/notes_test.rs (`the_notes_of_a_holder_expire_through_the_trim_after_their_last_use`)

#### Scenario: The disk report counts the notes of a holder
- **WHEN** a holder has notes and `brd lease disk` runs
- **THEN** its pool counts them in `notes_bytes`
  [@test] crates/bd-lease/src/notes_test.rs (`the_disk_report_counts_the_notes_of_a_holder`)

### Requirement: Series materialize replays ordered series in memory into a candidate ref

`brd series materialize --ref <ref> [--base <ref>] [--strip-branch-prefix] [--no-hooks] <series>...` MUST replay
linear non-merge commits of active series names, SHAs, or `<from>..<to>` ranges onto `--base` via `CommitChain` without
touching the working tree or running git commit hooks, skipping patch-equivalent commits, and pin `<ref>` under
`refs/branch-deck/queue-candidates/` in one CAS ref transaction.

#### Scenario: Named series, SHAs, ranges, prefix stripping, and dirty tree
- **GIVEN** an active series, a standalone commit SHA, a patch-equivalent commit already on `--base`, a `<from>..<to>`
  range, failing commit hooks, and a dirty working tree
- **WHEN** `brd series materialize --base <base> --ref refs/branch-deck/queue-candidates/<name> --strip-branch-prefix --no-hooks` runs
- **THEN** it exits 0 with `status: "ok"`, skips the patch-equivalent commit, strips `(<branch>) ` prefixes, writes the
  ref via CAS, leaves the working tree untouched, and runs no commit hook
  [@test] crates/git-ops/src/series_test.rs (`materialize_series_replays_linearly_strips_prefix_handles_conflict_and_drops_ref`)
  [@test] crates/bd-lease/src/series_test.rs (`series_materialize_replays_named_series_and_shas_skips_patch_equivalent_and_never_runs_hooks`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`series_materialize_and_drop_ref`)

### Requirement: Series materialize reports conflicts without writing the ref and drops candidate refs idempotently

On a merge conflict, `brd series materialize` MUST exit 1 with `status: "conflict"`, `applied_series`, `failed_series`,
and `conflicts`, leaving `--ref` untouched. `brd series materialize --drop-ref <ref>` MUST idempotently delete `<ref>`
under `refs/branch-deck/queue-candidates/` via CAS. Any `--ref` or `--drop-ref` outside that prefix MUST be refused as
`invalid_arguments` (exit 2).

#### Scenario: Conflict and foreign ref refusal
- **GIVEN** two series that modify the same file with conflicting changes
- **WHEN** `brd series materialize` runs on them, or runs with `--ref` / `--drop-ref` outside `refs/branch-deck/queue-candidates/`
- **THEN** a conflict exits 1 with `status: "conflict"`, `applied_series`, `failed_series`, and `conflicts` without
  writing `--ref`, and any foreign ref is refused with `invalid_arguments` (exit 2)
  [@test] crates/git-ops/src/series_test.rs (`validates_candidate_refs`)
  [@test] crates/bd-lease/src/series_test.rs (`series_materialize_conflict_exits_1_leaves_ref_untouched_and_refuses_foreign_refs`)

#### Scenario: Idempotent --drop-ref
- **WHEN** `brd series materialize --drop-ref refs/branch-deck/queue-candidates/<name>` runs twice
- **THEN** the first call deletes the ref (`deleted: true`) and the second succeeds idempotently (`deleted: false`)
  [@test] crates/bd-lease/src/series_test.rs (`series_materialize_replays_named_series_and_shas_skips_patch_equivalent_and_never_runs_hooks`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`series_materialize_and_drop_ref`)

## Testing / Local Run

- `cargo nextest run -p bd-lease lease_test` (and `takeover_test`, the idle leases) runs the commands end to end on `TestRepo` fixtures, the pool in a
  temporary home directory, `cargo nextest run -p bd-lease clones_lock_test` the gets beside a get that adds a slot
  (one held at its registration by a wrapped git, one holder a child process that the test kills),
  `cargo nextest run -p bd-lease host_slots_test` the host slots;
  `cargo nextest run -p lease-pool lease_test` runs the seed patterns and `cargo nextest run -p sync-utils
  process_scan_test` the process scan.

## Open Questions / Risks

- A git outside the pool that reads every worktree (the user's `git worktree list` or `git checkout` of a branch, the
  `worktree list` of `brd pick` and of a resolve session) beside the registration of a new slot can read its admin
  directory half written and fail once: git takes no lock for it, and `worktrees.lock` covers only the pool's own
  commands.

- A clone copies what the template has at that moment: an ignored file that the template writes during the clone can
  be copied half written, and the checkout and the clean keep ignored files. A free slot is the preferred template
  for this reason; the source checkout, where the user and the IDE write, is the last one.

- On Windows the scan of the processes is not available: a slot with a shell in it can be leased, and a Bazel server
  whose workspace has no `bazel-out` link where the return looks (another `--symlink_prefix`) keeps running.
- The clones lock is per pool: two repositories whose pools share a volume clone at the same time, and the minimum
  free space of one does not count the clone of the other until it is done.
- A get that waits behind a queue of clones can still run past the deadline of its caller; the queue makes the clones
  finish one after the other instead of all failing together, and a freed slot ends the wait of the next get.
- A seeded path that a later commit tracks is removed by the return, and the slot shows a deletion; the next get skips
  it as dirty.
- A free slot left dirty stays in the pool, also through the eviction of a get below the minimum free space (its build
  output goes in the shrink); a get that needs it pays one `status` of it once something touched it.
- The proof of a dirty slot reads only the top-level `.gitignore` and `info/exclude`: a nested `.gitignore` or a
  global `core.excludesFile` that comes to ignore the stray file, the file itself untouched, keeps the slot skipped
  until something touches a recorded path or the slot moves.
- A takeover can't tell a resumed session of the old holder from one of the new holder once the new holder is gone
  too, nor any session whose chain of ancestors is cut below the init process: there `lease_reclaimed` refuses
  nothing.
- A brd older than the queue of the gets drops it when it writes the state, and its get takes a free slot or the clones
  lock past the gets that wait; they write their tickets again at their next look.
- A brd older than `taking_over`, `idle_check` and `reclaimed` drops them when it writes the state: the get gives the
  idle lease back from its own copy, but a get that dies meanwhile beside such a brd leaves the slot free.
- The trash of a takeover stays until the next return or clean, or a get below the minimum free space; `brd lease
  status` names it (`trash_bytes`).
- The trim finds an output user root only through a `bazel-out` link that some checkout still has: a return deletes
  the links of a slot (`out/` of the clean rules), so with no source checkout or leased slot that built, the output
  bases of the free slots stay. A get below the minimum trims the pools of every volume, not only its own.
- A brd older than `series` of a slot drops it when it writes the state: the next round takes a slot by the order of
  the returns, until its next park records the series again.
- A slot the trim deletes takes its warm build state with it; the next get past the limit clones a new one, cold.
- A resumed session that commits between the commit point of a takeover and its move loses the commit from HEAD; the
  reflog of the slot keeps it, and its next command is refused.

## References

- [Git Operations](../../../../docs/design/git-operations.md): "Lease" and "Pick".
- [Agent CLI guide](../../../../docs/contributing/agent-cli.md): `brd lease`.
