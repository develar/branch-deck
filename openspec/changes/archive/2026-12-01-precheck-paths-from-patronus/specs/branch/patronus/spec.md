## MODIFIED Requirements

### Requirement: Code-owner review: Each reviewer group names the files it has to review

Each group MUST name the files it has to review as Patronus names them: `paths` of the group, sorted, or every file
of the branch for a branch-wide group (`branchWide`, which comes without `paths`). A group Patronus names neither of
(a legacy review rule) MUST stay without files: nothing guesses them.

#### Scenario: Patronus sent no paths
- **WHEN** Patronus sends a group with neither `paths` nor `branchWide`
- **THEN** the group has no files: the popover names no count, and its chip marks none
  [@test] crates/patronus/src/review_test.rs (`a_group_has_the_paths_patronus_names_all_for_a_branch_wide_one_none_when_it_does_not_say`)

#### Scenario: A branch-wide group
- **WHEN** Patronus sends a branch-wide group
- **THEN** it comes without `paths` and reviews every file of the branch
  [@test] crates/patronus/src/review_test.rs (`a_group_has_the_paths_patronus_names_all_for_a_branch_wide_one_none_when_it_does_not_say`)
