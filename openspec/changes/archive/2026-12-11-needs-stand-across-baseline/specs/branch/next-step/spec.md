## MODIFIED Requirements

### Requirement: Facts without an answer: The needs of tips that moved stand until the new ones come

While the needs of tips that moved or of a moved baseline are computed (`landingNeeds` `stale`), the answer before
MUST stand for each branch it still answers (`facts::NeedsBasis`: built on the same branches, its refusals naming only
branches the baseline lacks): its step, node and counts stay, no step is patched. A landed commit, an unknown baseline
commit, a new or restacked branch and a need of a branch gone wait as for the first answer; no word says it
(`data-landing-needs`).

#### Scenario: One more commit on one branch
- **WHEN** a sync finds one more commit on stills-codec, and the session computes the needs of the new tips
- **THEN** lane-run still says "Needs stills-codec", stills-codec "Safe Push", no step waits and none is patched
- **AND** Sync says `data-landing-needs="stale"`, the landing indicator keeps its count, `aria-busy`, until the needs come
  [@test] crates/repository-model/src/facts_test.rs (`the_needs_of_tips_that_moved_stand_for_the_branches_they_still_answer_until_the_new_ones_come`)
  [@test] crates/repository-model/src/session_test.rs (`a_sync_that_moved_a_tip_keeps_the_steps_of_the_needs_before_and_its_start_waits_for_the_new_ones`)
  [@test] crates/domain-policy/src/next_step_test.rs (`the_needs_of_tips_that_moved_keep_the_step_of_the_answer_before_and_a_branch_it_does_not_answer_waits`)
  [@test] tests/e2e/next-step/landing-needs.spec.ts (`should keep what a branch needs while the needs of a new tip are computed, its fix waiting for them and running once on the fresh ones`)

#### Scenario: A moved baseline
- **WHEN** an update beside the app built the checked out branch on a newer master, and the session computes the needs of the new baseline
- **THEN** lane-run still says "Needs stills-codec", no step waits, and Sync says `data-landing-needs="stale"` until the needs come
  [@test] crates/repository-model/src/facts_test.rs (`the_needs_of_tips_that_moved_stand_for_the_branches_they_still_answer_until_the_new_ones_come`)
  [@test] tests/e2e/next-step/landing-needs.spec.ts (`should keep what a branch needs while the needs of a baseline that an update beside the app moved are computed, and take the fresh ones`)

#### Scenario: What keeps no answer before
- **WHEN** a merged Safe Push landed a commit, or a branch is new, built on others now, or needs a branch the sync removed or the baseline has whole
- **THEN** its step waits for the new needs as for the first answer
  [@test] crates/repository-model/src/facts_test.rs (`the_needs_of_tips_that_moved_stand_for_the_branches_they_still_answer_until_the_new_ones_come`)
