## ADDED Requirements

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
