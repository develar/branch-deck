## MODIFIED Requirements

### Requirement: App: The commit editor names the issue group of a key

The commit editor and "Move Back to …" MUST name the issue group of a key, as Rust decides where a move back takes a
commit (`domain_policy::move_back`).

#### Scenario: Commits that fall back to an issue group
- **WHEN** the commit editor or "Move Back to …" lists where commits fall back to
- **THEN** it names the issue group of their key
  [@test] crates/domain-policy/src/move_back_test.rs (`a_commit_goes_back_where_its_key_groups_it_without_the_prefix`)
  [@test] src/presenters/move-back.test.ts (`names the one place the commits go back to, as Rust names it, and the unassigned commits for a prefix it lists nowhere`)
