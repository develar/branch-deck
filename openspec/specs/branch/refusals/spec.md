---
name: Refusals
description: Requirements for the way out of every refusal, decided by one rule in Rust and offered alike by the popover of a start, its toast, the menus and brd.
style: plain-1
targets:
  - crates/domain-policy/src/exits.rs
  - crates/domain-types/src/exit.rs
  - crates/domain-types/src/actions.rs
  - crates/domain-types/src/operation.rs
  - crates/operations/src/engine.rs
  - crates/bd-remote/src/exit_commands.rs
  - src/presenters/exits.ts
  - src/hooks/exits.ts
  - src/hooks/useSafePush.ts
  - src/components/branch/SafePushPopover.tsx
---

# Refusals

Status: Implemented
Date: 2026-12-25

## Purpose

A refusal says why an action can't run. Without the way out beside it, the user reads what to do and has to find where.
One rule names the ways out of every reason, so each surface offers the same ones, and a new reason can't be a dead end
by oversight.

## Requirements

### Requirement: Rust names the ways out of every reason

`domain_policy::exits` MUST decide the ways out (`Exit`) of every reason (`Reason`) and of every blocker of an action,
in the order a surface offers them, and none only where nothing here helps. Its matches are exhaustive: a new reason
does not compile before it says which. The page MUST only word and run them (`presentExit`, `exitItems`).

#### Scenario: A reason that names an object
- **WHEN** a parent blocks the branch, a branch is parked, or a push drops commits of a remote branch
- **THEN** the way out is that object: "Show auth", "Unpark login", "Review Remote Commits…"
  [@test] crates/domain-policy/src/exits_test.rs (`a_refusal_goes_to_the_object_it_names`)

#### Scenario: A whole stack that can't land at once
- **WHEN** the whole stack holds a parked branch, or its stack branch is not built
- **THEN** what lifts the reason comes first, then "Land in Pieces"
  [@test] crates/domain-policy/src/exits_test.rs (`a_whole_stack_that_can_t_land_at_once_lands_in_pieces`)

#### Scenario: Every reason of the catalog
- **WHEN** the catalog of the reasons has a reason
- **THEN** the catalog of the exits (`exits.json`) has its ways out, and the page words each
  [@test] crates/domain-policy/src/reason_catalog_test.rs (`every_reason_of_the_catalog_has_its_ways_out_or_none`)
  [@test] src/presenters/exits.test.ts (`words the ways out of every reason of the catalog Rust writes`)

### Requirement: A refused start offers its ways out

The popover of a start that can't run MUST offer each way out of the reason it says as a button beside it, and the toast
of a refused click the first one (`Plan.exits`, one list per blocker; of a refusal of the next step, `ActionState.exits`
of the start).

#### Scenario: The ways out are of the reason said
- **WHEN** the plan has several blockers and the popover says the second
- **THEN** the buttons are the ways out of the second
  [@test] src/presenters/land.test.ts (`refuses with the words of the first blocker and the ways out Rust names for it, none where nothing here helps`)

#### Scenario: A push first
- **WHEN** the push of the start dismisses the approvals
- **THEN** the toast offers "Push Branch"
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should refuse the click with the push alone in its toast`)

### Requirement: A start whose facts could not be read offers Retry

A start refused because a read failed (the profiles, the rights, the rules, the pull requests, the review) MUST offer
"Retry" in its popover, which reads that fact again; the popover MUST follow the answer.

#### Scenario: The profiles are read again
- **GIVEN** a popover that says the read of the profiles failed
- **WHEN** the user chooses "Retry" and the profiles are read
- **THEN** the popover offers the start
  [@test] tests/e2e/next-step/refusal-exits.spec.ts (`should read the profiles again from the popover of a start whose read of them failed, and start then`)
  [@test] src/presenters/exits.test.ts (`names the facts Retry reads again, and the sync for what it computes`)

### Requirement: A menu shows the ways out under the disabled item

The menu of a branch and of a whole stack MUST show the ways out of a disabled item as items of their own under it, each
once in the menu, under the first item it helps. It MUST NOT show one the menu offers itself, nor "Show" of the branch
whose menu it is.

#### Scenario: The parent that blocks a branch
- **GIVEN** a branch blocked by auth
- **WHEN** the user opens its menu
- **THEN** "Show auth" stands once, and goes to the row of auth
  [@test] tests/e2e/next-step/refusal-exits.spec.ts (`should offer in the menu the row of the parent that blocks a branch, once for all it holds back`)
  [@test] src/hooks/exits.test.ts (`puts the way out under the first disabled item it helps, once in the menu`)
  [@test] src/hooks/exits.test.ts (`adds none the menu offers itself: its own row, an item that can run`)

#### Scenario: A parked branch keeps the whole stack back
- **WHEN** the user chooses "Unpark side-test" in the menu of the whole stack
- **THEN** side-test is unparked, and the whole stack can start
  [@test] tests/e2e/next-step/refusal-exits.spec.ts (`should unpark from the menu of the whole stack the branch that keeps it from landing at once`)

### Requirement: brd names the same ways out as commands

A refusal of `brd safe-push` and `brd land` whose reason has no steps of its own MUST name the ways out as `next_steps`
(`exit_commands`): "brd unpark auth", "brd update", "brd sync"; one that changes the work or the remote needs approval.
A page in the browser is no step.

#### Scenario: A parked branch
- **WHEN** an agent starts the Safe Push of a branch parked with auth
- **THEN** the error has the step "brd unpark auth", which needs the approval of the user
  [@test] crates/bd-remote/src/safe_push_test.rs (`a_parked_branch_and_a_branch_built_on_it_start_nothing`)
