# Proposal

## Why

PyCharm colours a built-in name (`PY.BUILTIN_NAME`, `#000080` light, `#8888c6` dark) and a name of the data model
(`PY.PREDEFINED_USAGE`, `#B200B2`) apart; the highlighting of Python gave both the role `predefinedSymbol`, so `__init__`
had the colour of `len`. accio's `42d611db7` adds the role `specialName` after it.

## What Changes

- psi-syntax moves to the mirror's `c104610f`.
- The view has the role `specialName` (`.t32`, `--syntax-special-name`), and the Shiki rule of the magic scopes of the
  Python grammar takes it.

Capabilities: `commit/commit-files`.
