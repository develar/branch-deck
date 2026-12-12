# Tasks

- [x] `FailingCheck` and `AttemptFailures` of `domain_types::robot_failure`; `failing_checks_of` and
  `PatronusService::failing_checks` of `patronus::failing_checks`
- [x] `brd status` (and `--brief`) gives `failing_checks` of the running robot of each branch and whole stack, kept in
  the object cache (`bd_remote::robot_list::read_failing_checks_at`)
- [x] The tests: the rule, the service with the fake Patronus, the kept answers, the output of `brd status`
