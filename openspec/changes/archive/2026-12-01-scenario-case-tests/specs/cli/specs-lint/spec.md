## MODIFIED Requirements

### Requirement: Test links: A test link names a test file and the tests it declares

A test link MUST be a line of its own: the marker, a path that names a test file, then in parentheses names in
backticks, each a test of that file: a Rust test by its function or a module of tests by its name (`mod <name> {`),
which names the tests in it, a TypeScript test by its title as the source writes it. Under `openspec/` its path MUST
be from the root of the repository.

#### Scenario: A link names a test that is gone, a file that is gone, or stands inside a line
- **WHEN** a spec links a title its test file does not declare, a file that does not exist, or a link inside a line of
  prose
- **THEN** each is a problem at its line
  [@test] crates/spec-links/src/lib_test.rs (`a_test_link_names_a_file_and_the_tests_it_declares_on_a_line_of_its_own`)

#### Scenario: A path from the file under openspec
- **WHEN** a spec of `openspec/` links a test by a path that starts with `../`
- **THEN** the link is a problem, as `openspec archive` copies a delta two directories up
  [@test] crates/spec-links/src/lib_test.rs (`under_openspec_a_test_path_is_from_the_root_a_path_from_the_file_is_a_problem`)

#### Scenario: A link names a module of Rust tests
- **WHEN** a spec links a Rust test file by the name of a module of tests declared in it, or of a function
- **THEN** the link holds, and a module declared in another file (`mod <name>;`) is no test of the linked file
  [@test] crates/spec-links/src/lib_test.rs (`a_rust_test_link_names_a_function_or_a_module_of_tests`)
