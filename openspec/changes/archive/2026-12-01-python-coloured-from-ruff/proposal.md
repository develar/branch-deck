# Proposal

## Why

A Python file in a review was coloured by Shiki alone, while psi-syntax colours it from ruff's tree since accio's
`35aff797e` (decision 2026-12-01-python-highlighted-by-code-symbols): its declarations, parameters, `self`, keyword
arguments, decorators, docstrings and the built-ins and names of the data model, as PyCharm colours them. That
highlighting adds a role, `predefinedSymbol`, after the last one of the view, and gives `.py` and `.pyi` a grammar of
`code_tokens` that has no tokens yet.

## What Changes

- psi-syntax moves to the mirror's `a990383f`, which has the highlighting of Python.
- The view has the role `predefinedSymbol`, in the colour PyCharm gives a built-in name (`PY.BUILTIN_NAME`), and its
  Shiki rule for the same scopes of the Python grammar.
- A reader of tokens takes a grammar only when it has tokens (`diff_marks::marks::pair_grammar`): the key of a diff,
  the whitespace of a plan and its reading see a Python file as a file of no grammar, as before.

Capabilities: `commit/commit-files`.
