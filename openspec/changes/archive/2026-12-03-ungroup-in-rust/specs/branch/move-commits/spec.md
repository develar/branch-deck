## MODIFIED Requirements

### Requirement: Context menus: The branch menu offers Ungroup

The branch menu of a prefix branch and of an issue group MUST offer "Ungroup": it moves all its commits back, the
prefixes go and the issues leave the issue group. Rust MUST decide where a move back takes each commit
(`domain_policy::move_back`) and offer Ungroup only of a branch a move back of whose commits moves something, never of
an issue branch. Its label MUST name the one place its commits go ("Ungroup: Move to Unassigned"), else be "Ungroup".

#### Scenario: A prefix branch ungrouped
- **WHEN** the user chooses "Ungroup" in the menu of a prefix branch
- **THEN** all its commits move back and their prefixes go
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should build a child on the baseline once its parent has no commits, and unstack it`)

#### Scenario: An issue group ungrouped
- **WHEN** the user chooses "Ungroup" in the menu of an issue group
- **THEN** its issues leave the issue group

#### Scenario: Ungroup only where it moves something
- **GIVEN** an issue branch, and a branch whose commits are all where their keys group them
- **WHEN** their menus open
- **THEN** neither offers "Ungroup"; a prefix branch and an issue group do
  [@test] crates/domain-policy/src/move_back_test.rs (`ungroup_is_offered_only_of_a_branch_whose_commits_have_a_way_back`)
  [@test] crates/repository-model/src/derive_test.rs (`a_grouping_says_where_a_move_back_takes_the_commits_and_offers_ungroup_only_where_it_moves_something`)

#### Scenario: The label says where the commits go
- **WHEN** the menu of a branch whose commits go back to one place opens, and of one whose commits go to several
- **THEN** the first names that place ("Ungroup: Move Back to parser", "Ungroup: Move to Unassigned"), the second is
  "Ungroup"
  [@test] src/presenters/move-back.test.ts (`is Ungroup of a branch whose commits go back to several places, and names the one place of one whose commits go to one`)
  [@test] src/hooks/useBranchContextActions.test.ts (`is offered where Rust offers it, named by where a move back takes the commits, as Rust names it`)

### Requirement: Context menus: The commit menu offers Move to…, Move to Existing and the way back

The commit menu MUST offer "Move to…" with the key `M` (the label of the selection button, for one commit or many), a
"Move to Existing" submenu with the branches and "New Branch…", and the way back of the commits, named by where Rust
says a move back takes them (`domain_policy::move_back`): "Move Back to ‹branch›" or "Move to Unassigned" when they all
go to one place, else "Move Back" when one leaves an issue group and "Remove Prefix" when only prefixes go.

#### Scenario: A commit moves to an existing branch from its menu
- **WHEN** the user opens the menu of a commit
- **THEN** it offers "Move to…" with the key `M`, and a "Move to Existing" submenu with the branches and "New Branch…"
- **AND** a branch of the submenu moves the commit there
  [@test] tests/e2e/move-commits/move-commits.spec.ts (`should move a commit to an existing branch from the context menu and undo it`)

#### Scenario: The way back of the commits
- **WHEN** the user opens the menu of a split commit or of a prefix commit
- **THEN** it offers their way back, which moves them back to their issue or to the unassigned commits
  [@test] tests/e2e/move-commits/move-commits.spec.ts (`should move a split commit back to its issue and a prefix commit to the unassigned commits`)
  [@test] crates/domain-policy/src/move_back_test.rs (`a_commit_goes_back_where_its_key_groups_it_without_the_prefix`)
  [@test] src/presenters/move-back.test.ts (`says what goes of commits that go back to several places: the prefixes, or a move back when one leaves an issue group`)

#### Scenario: One commit or many
- **WHEN** the user opens the menu of a selected row, or of a row that is not selected
- **THEN** the menu acts on all selected commits, or on that commit only
  [@test] tests/e2e/unassigned-commits/unassigned-commits.spec.ts (`should act on all selected commits from the context menu of a selected row`, `should act on that commit only from the context menu of a row that is not selected`)
