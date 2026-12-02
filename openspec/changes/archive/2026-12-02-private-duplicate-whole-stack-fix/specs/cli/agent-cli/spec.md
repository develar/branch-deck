## MODIFIED Requirements

### Requirement: `brd check`: A type declared again in the same package is a duplicate

A JVM type or Kotlin top-level function a commit of the branch adds while the branch's tree, but not HEAD's, declares
the key in another file of the same package and module MUST be `duplicate_declaration`; a private Kotlin function or
property beside a public, internal or protected one of the key too (kotlinc: "conflicting overloads").

#### Scenario: A type declared again in the same package
- **WHEN** a commit of the branch adds a type that the branch's tree, but not HEAD's, declares in another file of the same package and module
- **THEN** it is a `duplicate_declaration`
  [@test] crates/trial-check/src/declaration_checks_test.rs (`a_type_declared_again_in_the_same_package_is_a_duplicate`)

#### Scenario: A private function beside a public one
- **WHEN** a commit of the branch adds a private top-level Kotlin function whose key another file of the package declares public in the branch's tree, but not in HEAD's
- **THEN** it is a `duplicate_declaration`
  [@test] crates/trial-check/src/declaration_checks_test.rs (`a_private_kotlin_top_level_function_declared_again_beside_a_public_one_is_a_duplicate`)

### Requirement: `brd check`: Changes and uses that are no changed or duplicate declaration

A change of the body alone, a use the new form takes, an argument of no literal type, a call on a receiver of another
type, a bare call of a name in another class, a use the branch's own commits wrote (by the lines of their hunks, not
the text), a member that moves with its type, a change of a Rust or TypeScript signature, a declaration of another
package, a single declaration in a file another branch deletes and a private Kotlin top-level function or property
beside a private one of another file (each seen in its own file only) MUST NOT count.

#### Scenario: A use the new form takes
- **WHEN** the use is a parameter with a default, a call in a suspend function or a coroutine builder, a `var` for a `val`, an explicit type of a property, `operator`
- **THEN** it is no changed declaration
  [@test] crates/trial-check/src/declaration_checks_test.rs (`a_function_made_suspend_fits_a_coroutine`)

#### Scenario: The body alone, another receiver
- **WHEN** a commit changes the body alone, or the use is a call on a receiver of another type
- **THEN** it is no changed declaration
  [@test] crates/trial-check/src/declaration_checks_test.rs (`a_change_of_the_body_alone_changes_no_form`, `a_call_on_a_receiver_of_another_type_is_no_use`)

#### Scenario: A use the branch's own commits wrote
- **WHEN** the branch's own commits wrote the use, by the lines of their hunks
- **THEN** it does not count
  [@test] crates/trial-check/src/declaration_checks_test.rs (`a_use_the_branch_writes_is_told_by_its_line_not_its_text`, `a_use_the_branch_writes_fits_its_form`)

#### Scenario: A Rust or TypeScript signature
- **WHEN** a commit changes a Rust or TypeScript signature
- **THEN** it does not count: the form is judged in the JVM languages only
  [@test] crates/trial-check/src/declaration_checks_test.rs (`a_changed_form_is_judged_in_the_jvm_languages_only`)

#### Scenario: Another package, a file another branch deletes
- **WHEN** the other declaration is of another package, or is a single declaration in a file another branch deletes
- **THEN** it is no duplicate
  [@test] crates/trial-check/src/declaration_checks_test.rs (`a_type_of_the_same_name_in_another_package_is_no_duplicate`, `a_declaration_another_branch_deletes_is_no_duplicate`)

#### Scenario: Two private functions of two files
- **WHEN** a commit of the branch adds a private top-level Kotlin function whose key another file of the package declares private too (the Safe Push of the air-fast-lane-slow stack, 2026-12-02)
- **THEN** it is no duplicate
  [@test] crates/trial-check/src/declaration_checks_test.rs (`a_private_kotlin_top_level_function_declared_again_in_another_file_beside_a_private_one_is_no_duplicate`)
