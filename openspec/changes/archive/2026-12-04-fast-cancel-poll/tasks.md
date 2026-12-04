## Tasks

- [x] `robots_poll_at` and `robots_poll_due` poll a cancel every five seconds for three minutes (`canceling_seen_at`)
- [x] `robots_failing_read_due` asks the robots asked before at most every 50 s
- [x] The scheduler keeps when it saw a cancel start and whether the last poll was answered; an earlier poll replaces
  a later one
- [x] Tests of the rules and of the scheduler
