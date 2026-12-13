## ADDED Requirements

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
