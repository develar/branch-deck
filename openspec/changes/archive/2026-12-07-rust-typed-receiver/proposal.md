# Proposal

## Why

A branch called `parts.part("status")` on a parameter `parts: &crate_a::table::Table` in one crate, and a commit of
another branch added `Table::part` to another crate. git merged cleanly, `brd check` said `ok`, and the build failed
with E0599. The only evidence of a Rust method call on a value was `method_arity`, which needs the same crate and a
new arity of a method that exists before. The summary of psi-syntax now gives such a call the type of its receiver.

## What Changes

- A Rust method call on the whole name of a parameter or of a `let` with a type is an edge, `receiver`, to the method
  of the `impl` of that type, also in another crate and for a method the range adds. The path of the type resolves to
  the receiver of the impl as the qualifier of `Type::method(&x)` does.
- `method_arity` stays the evidence of a call on a value of no known type only.

Capabilities: `commit/symbol-dependencies`.
