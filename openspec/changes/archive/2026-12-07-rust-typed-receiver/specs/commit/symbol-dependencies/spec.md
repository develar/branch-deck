## ADDED Requirements

### Requirement: Summaries: A Rust method call on a typed name has the type of its receiver

A Rust method call whose receiver is the whole name of a parameter or of a `let` with a type MUST have that type as
its receiver type, the path as written without `&`, `&mut`, a lifetime and the type arguments. `impl Trait`, `dyn
Trait`, a slice, a tuple, a path with `Self`, a primitive, a type parameter, a part of a pattern, a name a later binding
without a type hides and a field MUST have none.

#### Scenario: The type of the receiver of a method call
- **WHEN** a file calls methods on a parameter `parts: &'a crate_a::table::Table`, on a `let` with a type, and on
  a type parameter, `Self`, `impl Trait`, a primitive, a part of a pattern, a hidden name and a field
- **THEN** the first two calls have the path of the type as their receiver type, the others none
  [@test] psi-syntax:crates/code-symbols/src/rust/summary_test.rs (`a_method_call_on_a_typed_name_has_the_type_of_its_receiver`)

### Requirement: Edges: A Rust method call on a receiver of a known type is an edge

A Rust method call on a parameter or a `let` of a type (`parts.part("status")` of
`parts: &crate_a::table::Table`) MUST be an edge, `receiver`, to the method of the `impl` of that type, also from
another crate and for a method the range adds: the path of the type resolves to the receiver of the impl as the
qualifier of `Type::method(&x)` does, and the method's reach lets the use see it.

#### Scenario: A method call on a typed parameter of another crate
- **WHEN** a commit adds a method to a type of one crate, and a later commit calls it on a parameter or a `let` of that
  type in another crate, the type by its path or through a `use`
- **THEN** the call depends on that commit, by `receiver`
- **AND** `brd check` of the branch of the call alone finds a missing declaration
  [@test] crates/trial-check/src/symbol_dependencies_test.rs (`a_rust_method_call_on_a_typed_parameter_of_another_crate_is_an_edge`)
  [@test] crates/bd-rewrite/src/check_test.rs (`a_rust_method_call_on_a_typed_parameter_of_a_method_another_branch_adds_is_a_missing_declaration`)

#### Scenario: A receiver of another type
- **WHEN** a later commit calls a method of the name on a parameter of another type, of a type of the name in another
  module, or on a name that a later binding without a type hides
- **THEN** the call is no edge
  [@test] crates/trial-check/src/symbol_dependencies_test.rs (`a_rust_method_call_on_a_receiver_of_another_type_is_no_edge`)

#### Scenario: A method the use's crate does not see
- **WHEN** the method is `pub(crate)`, and the call is in another crate
- **THEN** the call is no edge
  [@test] crates/trial-check/src/symbol_dependencies_test.rs (`a_rust_pub_crate_method_on_a_typed_parameter_of_another_crate_is_no_edge`)

## MODIFIED Requirements

### Requirement: Edges: A Rust member on a value is no edge

A member on a value of no known type (`manifest.stills`, `self.stills`), a field on any value, and a member through
`Self` MUST be no edge. Only a Rust method call on a value of no known type
(`runner.world.apps.connect_page(APPS, "review:2")`) of a method of the use's own crate that its reach lets the use see
MUST be an edge, `method_arity`, to a step of the method whose form before rejected the count of the call's arguments
and whose form accepts it.

#### Scenario: A field on a value
- **WHEN** a commit reads `manifest.stills` or `self.stills` of a field another commit adds, or a member through `Self`
- **THEN** it is no edge
  [@test] crates/trial-check/src/symbol_dependencies_test.rs (`a_rust_field_on_a_value_is_no_edge`)

#### Scenario: A method call on a value that only a new arity takes
- **WHEN** a commit gives a method another parameter, and a later commit calls it on a value with the new count of
  arguments
- **THEN** the call depends on that commit, by `method_arity`
  [@test] crates/trial-check/src/symbol_dependencies_test.rs (`a_rust_method_call_on_a_value_that_only_a_new_arity_takes_is_an_edge`)

#### Scenario: A method call on a value that both forms accept
- **WHEN** a commit renames or retypes a parameter of a method, or a later call on a value has the old count of
  arguments, or a commit adds the method
- **THEN** a call on a value is no edge
  [@test] crates/trial-check/src/symbol_dependencies_test.rs (`a_rust_method_call_on_a_value_that_both_forms_accept_is_no_edge`)
