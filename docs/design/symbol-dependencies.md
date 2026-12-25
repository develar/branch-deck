# Symbol Dependencies

**Status:** Implemented (`branchdeck.symbols on` by default)
**Updated:** 2026-11-22
**Tags:** [dependencies, psi-syntax, rust-syntax, js-syntax, bd, check, suggest, conflict-fix]

## Problem

Branch Deck decides that commits belong together, or that one branch must stack on another, from text: a commit
depends on an older one when its hunks touch the lines that commit added (`dependencies.rs`), clusters are scored by
issue keys, scopes and shared paths (`brd suggest`), and the dangling-reference check finds the uses of a removed
declaration by per-language regular expressions. git's three-way merge is the only exact oracle, and it sees lines,
not names: a commit that calls a function another commit added in another file merges cleanly into a branch without
it, and the branch fails only when it is compiled.

The regular expressions also see too much. Regrouping 217 commits of the IntelliJ checkout (2026-10-17), the check
reported a Rust `pub(crate) use …::ControlOwner` as the removal of `ControlOwner` (four false uses), a word in a KDoc
comment as a use of a removed member, and a local `val turnId` as a use of a private property of another class. The
false references became repair edges of `brd suggest`, closed a cycle, and stacked a branch on the wrong parent; a
proposed `brd move-hunk` would have broken a branch.

## Solution Overview

`psi-syntax:crates/code-symbols` summarizes one source file (Kotlin, Java, C#, Starlark, Rust, TypeScript and
JavaScript; Kotlin on the compiler's own parser, decision 21, Java on IntelliJ's own parser, decision 20, C# on
Roslyn's, decision 23, Starlark on the Bazel plugin's, decision 25, Rust on rust-analyzer's, decision 26, TypeScript
and JavaScript on oxc's, decision 27): its package, its imports (Rust `use` and `pub use`, Kotlin aliases, TypeScript imports and re-exports), its declarations
with their containers and reach, and its references, without comments, strings (but with interpolations), locally
bound names, labels and keys. Of Kotlin and Java it also holds the parameter types of each function, whether a member
overrides and whether a subtype may override it, the supertypes of each type and the constructors of each class, per
`override` member one reference to the member it overrides in each supertype of the class around it, and per call,
`new` and constructor invocation of a supertype the shape of its arguments (named, spread, a text, a number, a
boolean, a lambda or another expression) and whether a Kotlin lambda, an object expression or an anonymous class
around it may bring a receiver of its own. A summary depends only on the bytes of the blob, so it is cached by blob id.

The crate is psi-syntax's since 2026-11-14 (accio's decision 2026-11-14-code-symbols-in-psi-syntax), beside the
parsers it reads and the marks of a diff, whose names it binds for `accio diff` too: Branch Deck links it by the
revision of develar/psi-syntax it links the parsers by (`file_diffs::PSI_SYNTAX_REVISION`), and a change of a rule of
the summaries, the highlighting or the navigation is a commit of accio, then the mirror, then that revision, which makes
every cached summary again ([Rust Rules → The crates of psi-syntax](../contributing/rust-rules.md#the-crates-of-psi-syntax)).

Three consumers use the summaries. The lost bindings (`lost_bindings`, decision 28) compare one file before and after
a commit: an import or a `private` declaration gone while the file still names it bare. The dangling-reference check keeps finding candidate lines and only subtracts the
ones the tree places in a comment, a string or a local scope, the name of an `override` member, and the names an
import still binds; beside it, the checks of a branch's tree (decision 15) find by the summaries alone the uses of an
instance member a branch removes, the uses a branch's change of a form may break (`suspend`, a new parameter, a
narrower reach) and a declaration a branch adds that its tree already has. `symbol_dependencies` adds edges of a new class, `Order`, to the line dependencies: a commit uses a
declaration another commit of the range adds or gives a new form, with evidence that the use means it. Of a Kotlin or
Java type a declaration is each overload and each constructor, so an override, a call that its arguments select and a
use that only a new form accepts (a wider reach, `open`, a default, a new or renamed parameter, a type made public)
need the commit of that overload or form. A bare use of a name that a plain Kotlin or Java import of another commit
binds in the same file needs the commit of the import, whatever declares the name (decision 30).

## Design

### Architecture

```mermaid
flowchart TD
    D[diff_scan: one log --raw --no-abbrev, blocks] -->|blob ids, hunks| S[symbol_scan]
    R[module_roots: one cat-file of the trees at HEAD] --> S
    S -->|cache misses + Cargo.toml + tsconfig| C[one cat-file --batch of the blobs]
    C -->|tsconfig extends| E[js_syntax::tsconfig: one cat-file --batch a level of what the chains still lack]
    E --> S
    C --> P[code_symbols::extract::summarize, one thread per core]
    P -->|not truncated| O[(object cache: blob_summary)]
    O --> S
    S --> G[symbol_dependencies: Order edges, entities]
    G --> B[brd commits: via, symbols]
    G --> F[conflict fix, stack independence]
    G --> U[brd suggest: Order edges, entity features]
    S2[check session: blobs of the trials] --> M[SyntaxMemo, memory only] --> X[dangling references: subtraction]
    S --> T[declaration checks: removed members, changed forms, duplicates]
    M --> T
```

### Key Decisions

1. **Decision**: an edge by symbols is of its own class, `Order`, not a line dependency.
   **Rationale**: a line dependency means the two commits can't be cherry-picked apart without a conflict, and a
   trial build refutes a wrong one. A symbol dependency means the later commit doesn't compile without the earlier
   one; a stack or the order of two Safe Pushes satisfies it, and `merge-tree` can never refute it. Joining units by
   it would fuse every issue that uses a shared helper into one branch.

2. **Decision**: the index is the declarations the range adds or changes, the names its imports bind among them
   (decision 19), and the plain Kotlin and Java imports it adds (decision 30), not the repository.
   **Rationale**: only those can make one commit of the range need another, and they are a few hundred even in a
   monorepo of 1.4 million files; no build, no language server and no index of the tree is needed. A member key a
   commit changes brings the overloads its file had before the range along (decision 7).

3. **Decision**: a use links only with evidence: an import or alias, a qualified name, the same file, the same Rust
   module, a wildcard import or the same package and module for a type, an override in a subtype whose supertype
   resolves (`override`, decision 8), a call in a subclass of a member its supertype has (`inherited`, decision 12), a
   use on a receiver of the member's type (`receiver`, decision 13), or a Java use through the class of a Kotlin file
   (`facade`, decision 14). In the same file a name that a type other than the declaration's own qualifies
   (`Registry.register(id)` in a `register` of the file) means that type's member, not the file's; a type by its
   capital, the convention of every language here, unless the file declares a value of that name (`DEFAULT.register(id)`
   of a `val DEFAULT`, an `INSTANCE`, an enum constant). A name in capitals that the file only imports counts as a type
   (`JBUI`, or a constant): an import doesn't say which it is. A Kotlin extension of the file is a use only by a bare
   name, `this`, `super` or its receiver's type (`AirAuthoredScope::openGlobalPrompt`), of every key, one the range adds
   too (`on_unknown_receiver`): a call on a local, an expression or another name (`prompt.openGlobalPrompt()` on a
   `val prompt = AirComposerInIdeDriver(…)` beside a `fun AirAuthoredScope.openGlobalPrompt()`) is none. Any other
   declaration of the file is no use by a name on a receiver of a type the summary doesn't know
   (`on_unknown_expression`): an expression or a local (`JBPanelWithEmptyText().emptyText.text` is no use of a
   `fun text(value: String)` of the class around it, the false edge of the test of `genui-flakes`, 2026-11-22), or a
   name that the file neither declares nor imports. A qualifier that names the package, a declaration of the file or an
   imported value (`plugin.register(id)`) stays a use, and a receiver of a known type is `receiver`'s rule. A private
   member is a use only where the compiler lets the file see it (`private_scope`): in Java the whole top-level class,
   nested classes included, for a qualified use (`Inner.helper()`), but its own type for a bare name, `this.name` or
   `super.name`, which outside it mean a member of the class around it, an inherited one or a static import; in Kotlin
   its own type, and the class around a companion for the companion's (`private const val TAG`). A static member is
   named by the path of its type (`static_paths`): in full (`a.b.Owner.create()`), or from its head, which an import
   binds (an alias, a nested type: `import a.b.Owner.Factory` and `Factory.create()`) or, without an import of its name,
   the same package does when the file declares nothing of it. A member of a Kotlin companion without a name of its own
   is a member of the class around it too (`Owner.create()` beside `Owner.Companion.create()`), from Java only a
   `@JvmStatic` function or a `const val` (`Owner.create()`, `import static a.b.Owner.create`), and Java calls a
   function of a Kotlin object through its `INSTANCE` (`Registry.INSTANCE.register()`), by the top-level object itself
   only a `@JvmStatic` one (`Registry.register()`). A companion with a name of its own is named only by its path
   (`Owner.Factory.create()` of a `companion object Factory`).
   **Rationale**: a Kotlin call without a qualifier may mean an implicit receiver's member, an extension or a function
   of the package; only a compiler knows. The JVM has the members of a companion as instance methods of its class, and
   on the class around it only a `@JvmStatic` method or a `const` (or `@JvmField`, which the summary doesn't read)
   field, so Java's `Owner.plain()` of any other doesn't compile. The summary doesn't tell a companion with a name of
   its own from a nested object (decision 10), whose members the class around it doesn't have, and a nested type is no
   name of its package: `Nested.create()` in another file of it means a type the file imports or, in Java, inherits. A
   nested type of the head's name that a class around the use inherits from a supertype
   (`class B : Base() { fun f() = Owner.create() }` beside a `Base.Owner`) takes the name first, which the file doesn't
   show: a limit. Java has a property of an object or a companion by its getter, and the summary doesn't read
   `@JvmField`, so a Java use of a property by its name links to none. A call of an extension on a value means a member
   of the value's type first, since a member always wins over an extension, and only a compiler knows that type: the
   summary drops locals and has no types of expressions. A bare name or `this` keeps the evidence of the file, as for
   every declaration of it (`with(scope) { openGlobalPrompt() }`, another extension of the receiver). A wrong hard edge
   costs more than a missed one, which the trial build and `--build` still catch.

4. **Decision**: the line search of the dangling-reference check subtracts by the tree and adds nothing; what the lines
   can't find (an instance member, a changed form, a second declaration) the checks of decision 15 find by the trees
   alone, with the evidence of the edges.
   **Rationale**: its recall comes from matching names in any position (a Kotlin extension call, a Java accessor); the
   tree is good at saying what is not a use (a comment, a string, a local), and bad at saying everything that is. A name
   that is everywhere (`cleanup` of an instance member) has no candidate lines worth reading, only uses that resolve.

5. **Decision**: a walk of the tree, not tree-sitter queries: of Kotlin and Java a walk of the PSI by its `NodeKind`s
   (decisions 20, 21), of Rust a walk of rust-analyzer's tree by its `SyntaxKind`s (decision 26), of TypeScript and
   JavaScript a walk of oxc's typed tree (decision 27); the tree-sitter walks before them were driven by tables of
   their grammars' node kinds.
   **Rationale**: shadowing needs a walk of the scopes anyway, the shipped `tags.scm` files are too thin, and a test
   checks every node kind of the tables against the grammar, so a grammar upgrade can't silently break a rule; the
   kinds of the PSI are constants of psi-syntax, which a renamed one fails to compile.

6. **Decision**: TypeScript and JavaScript are read in the dialect of the file's extension (decision 27): `.ts`,
   `.mts` and `.cts` as TypeScript, `.tsx` as TSX, `.js`, `.mjs`, `.cjs` and `.jsx` as JavaScript with JSX. Until
   decision 27 one TSX grammar of tree-sitter read the summary of all of them. (Kotlin was read by fwcd's tree-sitter
   grammar with the commits of fwcd/tree-sitter-kotlin#329, pinned at `develar/tree-sitter-kotlin` `3dacb0e`, until
   decision 21 replaced it with the compiler's parser; tree-sitter-java went with decision 20; decision 22 removed both
   grammars.)
   **Rationale**: TSX misreads the `<T>expr` casts of a `.ts` file, which made it degraded and sent it back to the
   lines, and JavaScript has no types; the highlighting of the diffs (`code_symbols::highlight`, [Diff
   View](diff-view.md#syntax-highlighting)) always read `.ts`, `.mts` and `.cts` by the TypeScript grammar, as a
   colour that changes at a cast is visible. The same bytes summarize otherwise in two dialects, so the cache keys a
   summary by its dialect (`language::summary_key`).

7. **Decision**: the key (namespace, containers and name) of a JVM type or a member of one holds entries, not one
   declaration. An entry is one declaration of the key, an overload of a member or a constructor of a type (decision
   11); its identity is the kind, the extension receiver and the parameter types (the last names of each type, `?`
   kept, and the dimensions of an array, a vararg counted as one). Its origin is the baseline, or the commit that
   created it or changed its form (decision 10), with the entries that commit removed as its predecessors: one removed
   and one added is the same entry in a new form, and a change of its body alone keeps its origin. A use that tells the
   entries apart (an override, decision 8; a call by its arguments, decision 9; an import of a member of a type without
   a supertype but `Any` or `Object`, decision 10) looks at the entries that accept it at its commit; for each, the
   latest step back along its predecessors at which no form before accepted the use and the form after did is the step
   it needs (`steps_of`). A step needs its own commit and, back along the forms of its entry, those of the steps whose
   form it changed, to the one that created the entry (`lineage`). The use links to the newest commit before its own
   that every entry it may mean needs: none (the baseline), or two entries that need no commit in common, is no edge.
   Entries get steps only on clean sides. On any other commit the key is only present or absent: a side is degraded, a
   declaration of the key is in a parse error (`in_error`), two declarations of one side are the same entry
   (`stamp(java.sql.Date)` beside `stamp(java.util.Date)`, two constructors too), or one side knows the type's
   constructors and the other doesn't. A top-level function or property, as every key of Rust and TypeScript, is only
   present or absent, with the entries of each file of the range that adds it, which follow their declarations: a
   commit that edits or renames the file gives them the declarations of their key there, and one that moves the
   declaration to another file those of that file, each entry with its origin to a declaration of its identity, else
   to one of an identity none of them has (a changed signature); a declaration left over is as old as the oldest of
   them, and an entry left over keeps its form there. Where the parser can't read those declarations (a degraded file,
   a parse error in the declaration or one that swallows it), the entries keep their forms and origins in the file the
   commit renames or moves them to, until a commit reads it again. A removal drops the entries of its file (of a type
   or a member the whole key, the functions of its name aside).
   **Rationale**: a new overload of a name its type already declares, `buttons(paneId: String)` beside
   `buttons(window: Window)`, is the declaration an override needs (the Safe Push of IJAI-9012 that failed on
   2026-10-17), but a key of the name alone sees it on both sides of the file, so it is neither added nor looked up.
   Only a JVM type and its members have entries: all their overloads, and all the constructors of the type, are in the
   file of the type, which the commit that changes them changes too, as a package has one type of a name. A top-level
   function may have overloads in files the range doesn't change, so a call of an overload that two files of the range
   add is ambiguous, and the removal of an overload of the baseline keeps those that other files of the range add. A
   move must not change that: one origin for all the entries a commit moves into one file would make the call of
   either an edge to the commit of the first. An entry left on a path that no longer declares its key outlives the
   removal from its new file, and a later call of the name would link to the commit of a function that is gone.
   "Accepts" errs on purpose toward accepting where a wrong match only adds an origin (decision 8 says where for an
   override): a form that accepts a use it in fact rejects takes the step further back, or keeps an old overload a
   candidate, toward no edge, while a wrong rejection makes one. A new form changes a declaration that a commit before
   it made, so a step needs that commit too: `Registry.place(id)` that `place(id: String)` and
   `place(id: Int, flag: Boolean)` of one commit accept, the second once a later commit gives `flag` a default, needs
   the first commit whichever it means, and `Registry.place(flag = true)`, which only the default its own commit gives
   `id` accepts, needs the commit that added `flag`. A declaration the parser recovered around, or a degraded file, may
   be misread, and a misread form would look new; twins can't be matched across the sides. The entries keep their forms
   then, but a type loses the constructors the range gave it, which may miss what the commit gave them (a parameter
   that comes with the parse error), and takes any call with its own steps; an overload of a member keeps its entries,
   as a use of an overload that such a commit adds may not need the commit that added another. A use that its own
   commit's declarations may mean is no edge either: without that rule, a use that a type of its own commit shadows
   would link to a wildcard import. A bare name outside the type of a member its own commit adds or changes is no use
   of that member, though: only an implicit receiver, which the file doesn't show, makes it one, and counting it would
   cost the edge of the function of that name the file imports.

8. **Decision**: a Kotlin `override` or Java `@Override` member is a use, `override`, of the member it overrides in a
   supertype of the class around it: a subclass, an object expression, an anonymous class, an enum entry's body.
   **Rationale**: an override of nothing doesn't compile, so a resolved supertype is evidence as strong as `Type.member`
   with a resolved type. The member must be an instance member a subtype may override (`open`, `abstract` or of an
   interface, never `final` or private) with the same receiver and parameter types, must not be one every class has from
   `Any` or `Object` (`equals`, `hashCode`, `toString`, `clone`, `finalize`), and must override nothing itself: an
   override of an override compiles without the commit that adds it, because the supertype of its type has the member.
   Where the member's type has no supertypes, the override must mean one of its members, each overload of which is an
   entry, so the parameter types match generously (a type parameter fits any type, two types of the same last names are
   the same): a wrong match only adds an origin, which costs an edge and never adds one. Where it has supertypes, whose
   members are unknown, only the same form counts: every type known, each name resolved by its file's imports, its own
   types or its package to the same type. Two names neither file resolves are the same when equal only in one package,
   or when they are of the common default imports (`String`, `int`, `StringBuilder`, `IllegalStateException`, Kotlin's
   `HashMap`; a list of the types a project rarely names anew, so `Module` or `Result` is left out): in two packages
   each may mean a type of its own package or of a wildcard import, also when both files have the same wildcard import,
   so such a name is unknown and the override is no edge. The supertype resolves by the same file, its full path, an
   import (an alias, a nested type) or the same package in the same module without a type of that name in the file,
   never by a wildcard import, and its path must be the containers of the member. A type of the name nested in a
   declaration around the override (`Outer.Base` inside `Outer`) may be the one it means, and so may, in Java, a member
   type that a class around the overriding class inherits: no edge. Kotlin also reaches the nested classes of a
   supertype by their names; that is left out, because an object expression in a class with supertypes is everywhere and
   such a shadow is rare. A class with several supertypes, a function type among them, is no edge: its member may come
   from any, and the members of a type outside the range are unknown. Nor is an override of a Java method whose class
   has supertypes: that method may itself override one without `@Override`. A declaration in a lambda overrides nothing
   of the class around it. An override that an earlier commit removed is a removed use: the commit that then removes the
   member it overrides depends on that one (`removes_after`).

9. **Decision**: a call of a member is judged by its arguments where they tell the overloads apart (`accepts_call`).
   An entry accepts a call whose positional arguments fill its parameters in order (a vararg, the last, the rest),
   whose named ones fill parameters of their names, whose last lambda fills the last parameter or its place, and whose
   parameters left have a default or are a vararg; a text, a number or a boolean fits no parameter of another of these
   families (`String` and `CharSequence`, the number types and `Number`, `Boolean`) and no class, interface, object or
   enum that the member's file declares and doesn't shadow by an import of its name. A spread, a named argument before
   a positional one, a vararg before the last parameter and an entry without a signature (a type, a property) accept
   any call. The arguments tell the overloads apart only of a type without a supertype but `Any` or `Object`
   (`all_entries`), not for a name every class has (`toString`), and not for a bare name that an import brings in when
   its file shows something that may take it first (`import_decides`): an enclosed call (in a Kotlin lambda or
   anonymous function, an object expression, an anonymous class or a local declaration, which the summary marks), a
   declaration of its name in the file, another import that may bring the name (a second one of it, a wildcard
   import, in Kotlin a function of the default imports), or a type or a Kotlin extension around it with a supertype or
   a receiver of its own. A use that tells no overloads apart (a type, a value, a call of a type with a supertype)
   needs the oldest step of the entries that accept it: for a function the commit that added the key, and none when
   one entry is of the baseline; for a value or a type the step whose reach let it in (decision 10). In the file of a
   key of the baseline a use means it only where it can mean only a member of its type (`means_its_type`): a bare
   name, `this` or `super` whose innermost type is that type, not in an enclosed call nor in a Kotlin member extension
   (a function, or an accessor of a property, with a receiver of its own), and in Kotlin without a function or value
   of its name in the receivers further out (a type around it, the companion of one) or at the top level of the file,
   without a supertype of any of these receivers, and without a function of another file that the file may bring in
   by the name: an import of the name, a wildcard import, or a function of the default imports
   (`is_default_function`, the common ones: `error`, `require`, `println`, `listOf`, `let`). A top-level type of the
   baseline is meant in its file by a bare name, not in an enclosed call, that no other declaration of the file has (a
   factory beside it) and, in Kotlin, no import may bring. A key the range adds keeps the same file as evidence
   anywhere in it (a bare call in an extension of its type at the top level).
   **Rationale**: only a literal judges a type, and only against a family no compiler converts it across (Java widens
   an `int` to a `double`, so a number fits every number type) or a class of the member's file, which a literal never
   is: `buttons("x")` selects `buttons(paneId: String)`, not `buttons(window: Window)` with `Window` of the same file.
   A supertype may declare overloads that the range doesn't show (`Base.buttons(Long)` takes `buttons(1)`), and every
   class has those of `Any` or `Object`, so such a call needs only the key: the call of a name with an overload of the
   baseline is no edge, and a call of a name whose overloads two commits of the range add needs the first. Where the
   arguments decide, a call that the overloads of two commits both accept is no edge, where the key alone would link it
   to the first. Once a call can select a new overload of a key of the baseline, a use in its file that means a member
   of another receiver would link to it, `list.add(0, item)` of a `MutableList` beside a new `Lanes.add(index, item)`,
   and so would `buildList { add(0, item) }` in the type, whose lambda's receiver is the list, an `add(0, item)` in an
   object expression or a Java double-brace initializer that extends `ArrayList`, or in a member extension
   `fun MutableList<String>.fill()` of the type, whose extension receiver comes before the type, or a `foo(1)` in a
   Kotlin inner class whose old `foo(x: String)` rejects it, which Kotlin then gives to the outer class's
   `foo(x: Int)`. Past the receivers Kotlin falls back to the top level: the functions the file declares or imports by
   name, those of its package, of its wildcard imports and of the default imports, so `error("boom")` beside an old
   member `error(code: Int)` is `kotlin.error`, and `add(0, "x")` in a file with `import q.add` is that one. So such
   a key takes a use of its file only where nothing can come before its type: no receiver the summary doesn't show (an
   enclosed call, a member extension) and no other declaration of the name, import or supertype that the call falls
   back to. The same holds for a bare name an import brings in: a method `add(int)` the class inherits from `Base`
   comes before `import static p.Util.add` (JLS 6.4.1), a member of a Kotlin implicit receiver before an import, and
   Java weighs every static import of a name together (`import static p.Util.add` shadows the `add` of
   `import static q.Other.*` only for the same signature, so `Other.add(int)` takes `add(1)`), while Kotlin falls back
   from the import to the wildcard and the default imports. A wildcard import counts in either language, as the
   summary doesn't mark a static one. What the range doesn't show stays a limit: an extension of the member's type
   declared elsewhere (`fun Registry.register(id: Int)`) takes a call that the old member overloads reject, and so does
   a top-level function of the package in another file for a bare name, or a function of the default imports that the
   list leaves out, so such a call links to a new overload it doesn't need.

10. **Decision**: the form of an entry is the names of its parameters, their defaults and varargs, its reach, whether a
    subtype may override it and whether it is `@JvmStatic` (`same_form`); a commit that keeps the identity of an entry
    and changes its form makes a step of it, with the old form as its predecessor. An older form is judged by the
    attributes of its form as they were and by the rest as the entry is now (`older_form`): whether it is static and
    whether it overrides; an older form whose type had supertypes then and has none now, or the other way round,
    accepts. It is never stricter than the compiler (`Site.older`): a private one reaches the class around a nested
    Kotlin object or class, and in Java the whole top-level class for a bare name too; an `internal` one reaches a file
    whose module no build file tells. An older form judges a use only where nothing the range doesn't show may take it
    instead: a call that its arguments judge (decision 9), an override, an import of a member of a type without a
    supertype but `Any` or `Object`, which links only when all its entries need one commit, and a use of a value or a
    type; any other use of a function needs only the key. Top-level functions and properties have no forms.
    **Rationale**: a changed form is an addition for the uses that didn't compile before, as the incremental builds of
    IntelliJ count it (`KotlinMeta` of the JPS dependency graph lists visibility, modality, parameter names and defaults
    among what changes the API of a source): `private fun helper()` made `@VisibleForTesting internal` for a test of
    another file, `fun` made `open` for an override, a default for a call that leaves the argument out, a Java array
    made a vararg for a call that passes the elements, a renamed parameter for a call by its new name, `@JvmStatic` for
    a Java call of a member of a companion by the class around it (`Owner.create()`); the other uses compile with the
    older form and need no commit. An older form's rejection is what makes the edge, so it must follow the compiler or
    be more generous. The summary doesn't tell a companion with a name of its own from a nested object or class, whose
    private members the class around doesn't see: the current form of such a member is of its own type (decision 3), but
    an older form reaches the class around it too. A Java older form reaches the whole top-level class for a bare name
    too, which the current form reaches only by a qualifier, and an `internal` older form a file whose module
    `module_roots` doesn't know, as the compiler may see one module. The form leaves out what rejects a use that
    compiles all the same: `Outer.Inner` names an inner class as a type, which no qualified use of an instance member
    resolves, so an inner class made a public nested one is judged by its reach, and an override of an override compiles
    without the member; an override judges a member by the supertypes of its type, and a Java method may override
    without `@Override`. A use of a function that its arguments don't judge (a call of a type with a supertype, of a
    name of `Any`, or of a bare name an import brings in that its file may take first, an import of a member of a type
    with a supertype) may mean an overload the range doesn't show while the member of its name is private
    (`Base.helper(id: Any)` takes `Panes.helper("x")`), so only the key decides it. An import of a member of a type
    without one names all its overloads, the entries, and compiles only when one of them is visible (JLS 7.5.3 for
    `import static`; Kotlin rejects an import of a private member of an object). A value or a type hides the
    declarations of its name in the supertypes, so the step decides its use. What the range doesn't show stays a limit
    here too: an extension `fun Panes.helper(id: String)` or `val Panes.size` of another file takes the use while the
    member is private (Kotlin prefers an extension it can see to a member it can't), so the use links to the commit that
    widens the member. Other files of the package may declare overloads of a top-level function, or a private property
    of its name (a private one is of its file), that the range doesn't show, so a changed form of one is no addition of
    its key.

11. **Decision**: the key of a JVM type holds the type itself and an entry per constructor, the implicit `()` included
    (`with_constructors`). A call of the type, a Kotlin constructor invocation of a supertype, Java's `new` and the
    `this(…)` and `super(…)` of a constructor included, means a constructor; a type position, an import and any other
    use mean the type itself, whose origin a constructor doesn't change (`takes`). A constructor's form is its
    parameters, its reach and the reach of its type, which a call needs both of. The arguments tell the constructors
    apart also of a type with supertypes (`constructors_tell_apart`): of Java's `new` where its file declares nothing
    else of the name (a nested type of it), and of a Kotlin call of a bare name where its file declares nothing else of
    the name and no other import (a wildcard beside the import of the type) may bring one (`names_only_its_type`); else
    the call needs the key, its older forms accepting as a function's. The type itself takes the call too, with its own
    steps, where its file declares an `invoke` of its companion that accepts the arguments (`invokes`), where it has no
    constructors (an interface, an object, an enum) and where a parse error in the class makes them unknown. A top-level
    function or property of the name of a type, a factory beside its class, shares the key as entries of its own kind
    (`KeyState`), only present or absent per file, also in the file of the type: a commit that adds, changes or removes
    one of the two kinds keeps the other's entries. A factory takes no type position, and a call only when its
    parameters accept it, judged by the arguments that tell the constructors apart: a call that a constructor and the
    factory accept needs what both need, and one that only the factory accepts its commit. The type stands for each
    factory that the use sees, with the factory's commit (`sees_function`): by an import, its qualified name or its
    file, or as one of the package in the use's module that its reach lets in; never a private one of another file, one
    of another module or language, nor any for a Java `new`. A use through a wildcard import needs the type as it came,
    its oldest step, never a constructor or a form of a type of the baseline. Two constructors that the summary can't
    tell apart (`Stamp(java.util.Date)` beside `Stamp(java.sql.Date)`, `Box(value: T)` beside `Box(list: List<T>)`) are
    twins as overloads are, and only the canonical constructor of a record, compact or declared again with its
    components, replaces the one of its header. A constructor that a later commit on clean sides finds after an unclean
    one (decision 7) is as old as the type (`oldest_step`). Java sees an `internal` Kotlin type and its constructors
    from any module, and an `internal` constructor reaches a file or a use of no known module as its type does.
    `this(…)` calls the class around the constructor; Java's `super(…)` the type of `extends`, none without it; Kotlin's
    `super(…)` the supertype of a class without a primary constructor only where it is the class's one supertype and is
    named without arguments or a delegate (`: Base`).
    **Rationale**: a new parameter, a new constructor or an explicit one in place of the implicit `()` is what a call
    needs that only that form accepts (the test of IJAI-9012, `object : ToolWindowManagerImpl(project, isNewUi = false,
    isEdtRequired = false, …)`, needs the commit that adds `isEdtRequired`). A Kotlin implicit `()` is public whatever
    its class, so only the type's reach makes `Lane()` of an `internal class Lane` made public a step. Constructors are
    not inherited, so no supertype declares more of them, which the overloads of a member can't say. Java's `new` means
    a constructor of the type its name resolves to, while a Kotlin call of a type falls back from its constructors to
    the functions of its name (a factory `fun Lane(id: Int, flag: Boolean)`); a constructor invocation of a supertype
    doesn't, but the summary doesn't tell it from a call. A member of a receiver of the name (a capitalized function, a
    nested class of a supertype) is left out, as decision 8 leaves out the nested classes of a supertype: a type and a
    function are rarely named alike but for a factory, which is top-level. The summary ties an `invoke` of the companion
    to no commit of its own, so the type stands for it. A function of the name in a file of the package that the range
    doesn't change, which needs no import, and an `invoke` of the companion declared in another file may take such a
    call too: a limit. No evidence links a factory of another file of the package, so the type stands for one the range
    adds, which keeps the edge of a call of a new type that no constructor accepts; one that the use can't see (a
    `private fun Lane(name: String)` of another file, a factory of a fixtures module of the same package) would make a
    call that a constructor accepts ambiguous. A type of the baseline that the range doesn't change is no entry, so a
    call that only such a factory accepts is no edge: a limit. A wildcard import brings a type only where no type of its
    name in the package of the use takes the name first, which another file of that package may declare (`q.Pane` beside
    `import p.*`). The JVM has an `internal` Kotlin type and its constructors public under their own names, so their
    `internal` older forms reject no Java use; an `internal` constructor of a file or a use of no known module reaches
    it as its type does, where an `internal` member wouldn't, since the type takes no call for it. A delegation call
    names no type: `this` is the class around it, and Java's `extends` names one class among the interfaces, but the
    summary doesn't tell a Kotlin class from an interface, so beside a second supertype `super(…)` may call either, and
    with an interface only it calls `Any()`; with one supertype a wrong match only adds the type's commits, which the
    supertype's own reference in the header already brings.

12. **Decision**: a call in a subclass, by a bare name, `this.name` or `super.name`, of a member its supertype has is a
    use of it, `inherited` (`inherited`), when the class has exactly one supertype, which is not `Any` or `Object` and
    resolves to the type of the member as an override's does (`supertype_resolves`, decision 8). The member must be an
    instance function that overrides nothing, no extension (a member extension of the supertype takes no bare call of a
    plain member), not one every class has (`ROOT_MEMBERS`), and of a type without supertypes, in Kotlin as in Java.
    Nothing else of the file may take the name: the call is not enclosed (a lambda, an object expression, an anonymous
    class, a local declaration) nor in a member extension, the file declares nothing of the name (a member of the class,
    of a class or companion around it, a function of the file), no import may bring it (`imports_of_function`, a
    wildcard import and Kotlin's default imports included), and no receiver further out (`receivers`: a class around it,
    a companion) has a supertype of its own. The arguments tell its overloads apart (`calls_tell_apart`), as for a
    qualified call (decision 9). A type of the supertype's name nested in a declaration around the use wins over its
    import (`nested_shadows`), for an override too, and in Java the class around the override or call is the innermost
    type, so an override in an anonymous class of the supertype inside a subclass is one (`scope_may_shadow`).
    **Rationale**: a bare call in a class means a member of the class first, its inherited ones included, and a class of
    one resolved supertype inherits that supertype's members; this is the same evidence as an override's. A member of
    the supertype's own supertype is no member the range shows on that path, and an override, or a Java method that may
    be one, compiles the call with the member of the type above: no commit is needed. What may take the name before the
    inherited member, or took it before the member came, makes the edge false: a member or a function of the file, an
    import (Java's inherited method shadows a static import, JLS 6.4.1, but the call compiled with the import before the
    commit), a receiver of a lambda or of a member extension, and a receiver further out whose supertypes the file
    doesn't show: Java compiled the call through `Outer.this` before the member came (JLS 15.12.1), and Kotlin falls
    back to the outer receivers when the members of the class reject a call. A supertype of the member's type may have
    an overload of the name that the range doesn't show (`Disposable.fresh(Int)` takes `fresh(1)`), in Kotlin as a Java
    method may override without `@Override`, and the rule gained no link on the measured range either way: no edge for
    such a member. A function of the package in another file, which Kotlin falls back to past the receivers, a call
    where no `this` exists (the argument of a supertype initializer, `class Sub : Base(open(1))`, a default of a
    primary-constructor parameter) and a Kotlin `context(…)` receiver, which the summary doesn't read, stay a limit.

13. **Decision**: a use of an instance member on a receiver of its type is a use of it, `receiver` (`through_receiver`).
    The summary knows the type of a receiver (`Reference::receiver_type`) that a name is in full (`m.foo()`, `m?.foo()`,
    `m!!.foo()`): a parameter, a local or a typed lambda parameter by its declared type, without type arguments, else by
    the type its initializer constructs (a call of a capitalized name, Kotlin's `Manager(…)`, Java's `new Manager(…)`
    without a body, `var` included); and a property or field of a class around the use (`m`, `this.m`, by its
    `Declaration::value_type`), not in an enclosed use, the innermost class first, not past a class with a supertype, a
    nested class that isn't inner, a companion or an extension function or property of another receiver, and only of the
    innermost class, with no extension between, for `this.m`. A parameter of a primary constructor has its type in the
    initializers of the class only (`init`, a property initializer), not in a function or an accessor, where its name
    means a property. A type parameter, a function type, a vararg, a delegate, a destructuring declaration and any other
    expression give none, and so does a name that its scope or function casts (Kotlin `is`, `!is`, `as`, a `when`
    subject with an `is` branch, Java `instanceof` and casts; not `in`). The type resolves to the member's type as a
    supertype does (`supertype_resolves`). The bare call or `this.name()` in an extension function, not enclosed, means
    a member of its extension receiver when nothing else of the file may take the name, no receiver further out has
    supertypes and the member's type has none (`implicit_receiver`). The member must override nothing and not be one
    every class has; a Java one only of a type without supertypes; a Kotlin one of a type with supertypes needs only its
    key, and none then with a declaration of the name in the file, an import that may bring it, or a call that the
    entry's parameters reject (an overload of the supertype may take it). A type that a constructor call gave
    (`Reference::receiver_constructed`) gives no evidence where its file declares an `invoke` of its companion or a
    top-level function of its name; a declared type keeps it. An extension of the receiver's type of the name that the
    use sees (its package, an import of its name, a wildcard import of its package) makes the use no evidence
    (`sees_extension`). In the file of the member a use on a receiver of another type is no use of it
    (`of_another_receiver`), unless that type is a subtype of the file whose supertype names the member's type.
    **Rationale**: a member call on a value means a member of the value's static type first, and that type is what a
    parameter, a local or a property declares; the round 3 measurement found every use of a changed form on such a
    receiver. Only a compiler infers the type of an expression, and a smart cast narrows a name to a subtype whose
    members the range doesn't show, so the summary keeps no type for either; a capitalized call may be a factory of
    another type, which the file of the type may show (`constructed_otherwise`). A property of the name inherited from a
    supertype, a nested class or a companion of the class around the use take the name before a property further out. A
    member the receiver's type inherits is no member of that type on the path the range shows; an override compiles the
    use with the member it overrides. A Kotlin extension on a typed receiver is not linked by its receiver: a member of
    the type takes the call first (decision 3), and only a file of the type in the range would show that member. The
    bare calls in the extension functions of the generated test bodies (`step`, `call` of `AirAuthoredScope`) mean the
    members of their receiver as a `this.` would. A same-file use whose receiver has another type means that type's
    member: `migration.awaitMigrated()` beside the class's own `awaitMigrated`. The summary judges the arguments of a
    call generously (decision 7), so a member may seem to accept a call that an extension of its type takes
    (`chat.send(claim, key, text)` beside a member `send(text: String, …)` and a
    `fun AirAgentChatInIdeDriver.send(session, key, text)` of the package, false links of the first measurement); an
    extension in a file the range doesn't change stays a limit, as for a qualified call (decision 9). Limits: Kotlin
    narrows a `var` by an assignment and a name by a contract (`requireNotNull`, `check(m is Sub)` in a called function)
    beyond the casts the summary reads, and a `this is Sub` in an extension function narrows its implicit receiver,
    which `implicit_receiver` doesn't check.

14. **Decision**: Java and Kotlin name each other's declarations as the JVM does: a Java call of an accessor of a Kotlin
    property is a use of the property (`m.getSize()`, `m.setLabel(text)`, `m.isReady()` of `isReady`), a Kotlin property
    access on a receiver is a use of a Java getter (`m.count` of `getCount()`), each by the rules of its receiver,
    inheritance or static path (decisions 3, 12 and 13: `Owner.getSize()` of a `@JvmStatic` property of a companion,
    `Owner.Companion.getCount()`, `Registry.INSTANCE.getName()`, `UtilKt.getName()` of a top-level property), and a Java
    use of a top-level Kotlin function, `const` or `@JvmField` property through the class of its file is `facade`
    (`through_facade`): `UtilKt.helper()` with the class imported or of the package, `a.UtilKt.helper()`, or a bare
    `helper()` that `import static a.UtilKt.helper` or `a.UtilKt.*` brings in where the file shows nothing that comes
    first (`import_decides`). The class is the file's `@file:JvmName`, else its name with a capital and `Kt`, and `_`
    before a digit (`_1utilKt` of `1util.kt`); a script (`.kts`) has none (`facade_of`). The keys stay the declarations'
    own: a use looks its accessor names up (`accessor_names`) only when its own name finds nothing, and an accessor
    matches only a property that has it (`accessor_fits`): not an extension property, a `@JvmField` or `const` one,
    which Java sees as a field of its name (of the class around a companion only), nor one that `@get:JvmName` or
    `@set:JvmName` renames, nor a private one or an `internal` member, whose accessors Java names by a mangled name (an
    `internal` top-level one keeps its name), nor one beside a function of the accessor's name; a getter with no
    argument, a setter with one of a `var` whose setter Java sees (not `private set`); on the Kotlin side a Java
    instance method without parameters beside no field of the property's name, which Kotlin reads first. The `is` names
    are the property's own (`isReady()` of `isReady`, `setReady(…)` of it, never `getIsReady()`), as Kotlin names only a
    property that starts with `is` and a capital so (`issue` has `getIssue()`), and a direct Java call of a Kotlin
    property by its own name passes the same checks of a getter (`java_sees`). A Java use of a declaration that
    `@JvmName` renames, or that `@JvmSynthetic` hides, is none, and Java reads a Kotlin property as a field only where
    it has one (`@JvmField`, `lateinit`); a `@JvmMultifileClass` file shares the facade its `@file:JvmName` names.
    **Rationale**: Java sees a Kotlin property only through its accessors and a top-level declaration only through the
    class of its file, and Kotlin sees a Java getter as a property, so without these names a Java use of Kotlin code
    links to nothing. The name of an accessor is the property's with a capital and `get`, `set` (`is` for a property
    named `isX`), so it tells the property apart, but a renamed accessor (`@JvmName`) or a field (`@JvmField`, `const`)
    has no accessor of that name: such a use is of something else. Limits: a renamed accessor by its new name, and a
    Kotlin write `m.name = v` of a Java setter, which the summary doesn't tell from a read, are not linked.

15. **Decision**: the checks of a branch's tree by the summaries (`declaration_checks.rs`) report what the branch
    removes, changes or declares again, with the oracle of the dangling-reference check: HEAD compiles, and the
    branch's tree differs from it only in the paths of the other branches' commits. A use there that HEAD's tree lacks
    may not compile, and `fixed_by` is the commit outside the branch, older or newer, whose change of the path removes
    it; a proven one is a dangling reference of its own `kind`, repaired by the same edge in `brd suggest`. Three kinds,
    each counted per path like the lines (more such uses in the branch's tree than in HEAD's):
    - `removed`: an instance or static member of a JVM type, or an enum entry, that a commit removes with all its
      overloads and whose key (its type and name) no commit of the tree declares again, used where a use resolves to
      it (a receiver of its type, `this`, an override, an inherited call, its static path; in its own file only inside
      its type). The lines search the top-level declarations, and a use by a bare name of an instance member is no
      evidence.
    - `changed`: a Kotlin or Java function, property or constant whose header (`Declaration::header`), parameters
      (their names, defaults, varargs and types with `?`), reach, modality, `@JvmStatic`, `@JvmField` or `@JvmName` a
      commit changes, a type whose constructors it changes, or a key of which it removes an overload while another
      stays, its name kept. A use counts where the old form takes it (it resolves, and its call fits, `accepts_call`)
      and no declaration of the key in the branch's tree does by the same rules; of those that take it, the header
      decides as a token diff (`header_fit`): a changed extension receiver breaks it, an added `suspend` breaks it
      outside a coroutine (`Reference::coroutine`: a non-suspend function, an initializer, an accessor, the lambda of
      `sequence`, Java) and fits it inside one (a `suspend` function, the lambda of `runBlocking`, `launch`, `async`,
      `withContext`, `coroutineScope`, `flow`, …), `var` for `val`, `const`, `operator`, `infix`, an explicit type of a
      property and Java's `throws` fit, and anything else (a return type, nullability, type parameters, `suspend` in
      the lambda of another function) may break it: such a reference is `possible`, a warning with its `fixed_by` and
      no repair edge. A use the branch's own commits wrote is written against the new form: the lines of their hunks,
      followed through the later ones, where they lead from the base to the branch's blob, else their added lines by
      their text; an import compiles with any form. Rust and TypeScript have no signature, so their parameter lists,
      defaults included, are in the header, and their forms are not judged.
    - `duplicate`: a JVM type, or a Kotlin top-level function or property (its parameter types told apart), that a
      commit adds while the branch's tree has a second declaration of the key in another file of the same package and
      module, or twice in one file, that HEAD's tree lacks: a move whose deletion is in another branch. A private
      Kotlin function or property beside a private one of another file is none: each is seen in its own file only, and
      kotlinc compiles them, while one beside a declaration the other file can see is "conflicting overloads" (the
      refused Safe Push of the air-fast-lane-slow stack, 2026-12-02, two private `textsOf`); a private type still
      clashes by its JVM class name. The landing gate refuses no dangling reference whose `fixed_by` lands in the same
      start, a branch above the one that dangles: the tree the robot builds has the change of the use.
    **Rationale**: the Safe Push of IJAI-9018 failed on `ledger.cleanup()` in a test that HEAD no longer has, because
    a commit of another branch deleted it, while the branch made `cleanup` suspend: no line dependency, no edge (the
    form of decision 10 has no `suspend`, and `removes_after` needs the whole key gone), no dangling reference (only a
    removed declaration was searched, and no instance member). A proven reference fails `brd check`, refuses a Safe
    Push and adds a repair edge, so it is one only where the summary sees the break: a call the new parameters reject
    (a literal of another family, `fits_literal`), a call only a removed overload took, a suspend call outside a
    coroutine, an extension called on its old receiver. The header leaves out what no use depends on (the body,
    annotations, comments, `inline`, `final`, `synchronized`) and what the summary judges itself (the reach, the
    overriding, the parameters of a signature). A changed return type breaks only a use that needs the old one, which
    the summary has no types for, and a lambda of a function the range doesn't show may be a suspend one (a
    `suspend () -> Unit` parameter): those are for the user to judge. The resolution of decision 13 makes an instance
    member searchable at all: `cleanup` by its name alone is everywhere. A wrong report costs a repair edge, so
    `accepts_call` errs toward fitting, and an old form that rejects a use counts it nowhere (the summary misjudges
    it); a member removed from one type and added to another is still removed, as a use on the old type's receiver
    doesn't find it there. Limits: a changed parameter type that an argument other than a literal doesn't show
    (`foo(x)`) fits; a type's header (`abstract`, `sealed`, its supertypes) is not compared; a use on the baseline after
    the base is not searched; a coroutine builder the list leaves out makes its lambda unknown, a possible reference;
    Rust and TypeScript have no `changed` and no duplicates (a `#[cfg]` pair and the overload signatures of TypeScript
    declare a name twice on purpose); a narrower reach of theirs is an edge to the commit that removed the use instead
    (decision 29).

16. **Decision**: the line search of the dangling-reference check scopes a Rust item by the syntax of a use and by the
    crates, and a Kotlin top-level function by its receiver. A Rust name after a single `.` is a field or a method,
    never an item (`..` is a range), a rule of the lines that holds with the symbols off. With `branchdeck.symbols on`
    the module roots know the crate of each path of the commits (`ModuleRoots::read_crate_of`, the nearest
    `Cargo.toml`; a module a commit deletes, which HEAD lacks, is in the crate of its nearest directory HEAD has) and
    `SymbolInput::crates` its name; a path of no known `Cargo.toml` is in the crate of the directory above its `src`,
    named by that directory (`rust_crate_of`): a `pub(crate)`, `pub(super)` or `pub(in …)` item is searched in
    its own crate only, `pub(self)` as a private one, and a file of another crate uses a `pub` item only through its
    crate (`Reached`): a path that starts with the crate's name or with a name a `use` of the crate binds, or a bare
    name where such a `use` names the item or a glob. A Kotlin top-level function that is no extension (no receiver
    in `KOTLIN_FUN`) counts, by the syntax trees, no call on an expression: an empty `qualifier`. Each reference names
    its declaration (`declared_in`: the file and the line before `removed_by`), read in the same `cat-file`.
    **Rationale**: a `brd check` of the IntelliJ checkout (2026-10-19) reported `.collect()` of an iterator in a test of
    `avl-vm` as a use of a `fn collect` another branch removed from `avl-guest`: the whole word matched, and nothing
    else said what the name was. A free function is never called on a receiver, and a crate sees another's items only
    through its name, which the `use` trees show without a resolver; the crates are the module roots the summaries
    read already, so the rule costs no process. The dot rule is Rust's only: `com.x.f()` in the JVM languages and
    `pkg.f()` in Go are calls of `f`, and Kotlin's receiver is told by the tree, where an expression has an empty
    qualifier, not by the text. A Rust qualifier in the summary doesn't tell `self.collect()` from `module::collect`
    (both have segments), so the dot rule is of the text. A crate Bazel builds without a `Cargo.toml` has the layout of
    Cargo's, its target named as its directory: #346 was a `pub(crate) fn check` that a branch deleted from such a crate
    (`community/tools/code-gates`), searched in every Rust file, so the calls of another crate's `check`, in files a
    branch outside moved away from HEAD, were taken for its uses and that branch for their fix, a build edge between
    branches that share no symbol; the directory above `src` costs no read. Limits: a crate renamed in `Cargo.toml`
    (`package = …`), a Bazel `crate_name` other than its directory and `extern crate … as …` are not followed; without
    the symbols, or for a path of no known crate (outside a `src`, of no `Cargo.toml`), every file of the language is
    searched, the dot rule kept.

17. **Decision**: the body of a Rust macro in item position (in a file, a module or an impl, never in a function)
    declares the `pub` items at its top level by their tokens: `pub`, its `(…)`, the modifiers and the keyword
    (`enum`, `struct`, `union`, `trait`, `type`, `fn`, `const`, `static`, `mod`; `static ref` of `lazy_static!`), the
    name, up to the `;` or the `{…}` body, with the doc comments and attributes above, and the variants of an enum by
    the names at the start of its body and after each `,`. The header of a function, a value or a constant is its
    tokens up to the body or the `=`, as decision 15 compares it.
    **Rationale**: the IntelliJ checkout's `avl-trace` declares its vocabularies by `vocabulary! { pub enum
    StillEncoding { Lossless = "lossless", … } }`, and a parser reads a macro's body as a token tree, so the enum was
    no declaration: a commit of `avl-guest` that imports `StillEncoding` linked only by `Stills`, the struct outside the
    macro (2026-10-21). A macro may expand to anything, but one that takes a `pub enum E` declares `E` in the common
    macros of that shape (`bitflags!`, `lazy_static!`, `thread_local!`, the vocabularies), and only a `pub` item is used
    from another file, which an edge needs; a private item of a macro would only stand for a name its own file uses. A
    macro in a function body declares locals, which decision 2 leaves out. Limits: the fields of a struct and an item
    nested in another token tree stay tokens; a macro that renames what it takes (`paste!`) or expands a `pub` item into
    something else misleads; the variants of an enum whose body the macro's own syntax shapes (`A => "a"`) are found
    only where a name starts the body or follows a `,`.

18. **Decision**: a Rust instance member, a field or a method with `self`, is a use of it in another file through its
    owner type, as a static member is (`Type::new()`): a field of a struct expression or a struct pattern
    (`Manifest { stills }`, `let Manifest { stills, .. } = …`, the shorthand qualified by the struct too) and
    `Type::method(&x)`, the path of the type resolved through the imports and the crates. A member on a value
    (`manifest.stills`, `self.stills`) and one through `Self` resolve nowhere, but a method call on a value through the
    step of its arity (decision 31), and one on a parameter or a `let` of a type through that type (decision 32).
    **Rationale**: the same commit of `avl-guest` builds `Manifest { …, stills: Stills { encoding }, … }`, and the
    summary had `Manifest.stills` since fields are declared, but `resolve_rust` resolved no instance member: the field
    another commit added to `Manifest` was no edge. A struct expression, a struct pattern and a path call name the type
    in the syntax; a value's type needs a compiler, and the Rust summary keeps none (no `value_type`, decision 13 is of
    Kotlin and Java), and `Self` means the type only in its own impl, the same file. The checks of decision 15 resolve
    the same way, so a removed field or method used by its type in another file is found there too.

19. **Decision**: the name that a private import of the range binds (a Rust `use`, a TypeScript import, a Kotlin
    alias; a `Binding` of the summary) is an entry of its own. A bare use links to it where the import reaches: its file,
    and in Rust its module and the modules below it (a glob `use super::*`, `use super::Path`, `super::Path`); a
    qualified path names the item, not the import. It is needed beside the declaration the import names, never instead
    of it: the private bindings are resolved apart from the declarations and the re-exports (`of_kind`), because the
    entries of one name are alternatives (decision 7), and a use needs the commit of the item and the commit of the
    import. In Rust a name the module binds itself (an item or an import of its file) wins over a glob import, and an
    import of the parent reached through a glob import is no edge beside a second glob import, which may bring the same
    item.
    **Rationale**: the Safe Push of `bt-remote-host` (robot `3ce3d8d4`, 2026-10-23) failed on
    `//tools/bt/bins/bt:bt_test`: its commit added `fn create_dir_all(&self, path: &Path)` to `execute/tests.rs`, whose
    `Path` came through `use super::*` from the `use std::path::{Path, PathBuf}` that a commit of `lane-sharding`
    below it had given `execute.rs`. Only a `pub use` was an entry then, so the branch had no edge and was built alone on
    master; its insertion next to the lines that commit rewrote conflicted, the conflict resolved by words, and the
    landing gate found no missing declaration. With the import an entry, the gate refuses such a start as it refuses any
    `MissingDeclaration`. A Java import and a Kotlin import without an alias bind no name in the summary: decision 30
    follows them apart.

20. **Decision**: a Java file is read by psi-syntax's `java-syntax`, a port of IntelliJ's own Java parser whose tree is
    IntelliJ's PSI, at the highest language level, and summarized by a walk of that tree (`java/summary.rs`) by the
    rules of the tree-sitter walk before it, the oracle of the move: every fact that moved on the 68 263 Java files of
    intellij-community (`examples/facts.rs`) is a construct tree-sitter-java 0.23.5 misread. A member of a call's
    result (`Hosts.getInstance().known()`) has an empty qualifier, as any expression's, where tree-sitter's walk took
    the callee's path (14 408 files) and, for `this.items().add()`, a field of the callee's name for the receiver's
    type. 959 files with a parse error of tree-sitter's only read whole: 799 of them for an annotated vararg
    (`Object @NotNull ... params`, which lost the parameter and the class its constructors), the others for flexible
    constructor bodies, `_`, record patterns, string templates and `(x) = …`. And `default` of `case null, default`
    is no name, a module import (`import module java.base;`) imports no package, a compact source file's field has a
    field's header, the receiver parameter `@A T this` is no parameter, an annotated supertype (`extends @A List`) is
    a supertype, a string literal is one token of a header, only the doc comment right above a declaration (not
    one above another comment) starts it, a vararg component of a record is a public field with its type in its header
    (tree-sitter's walk read a field of the package without one; 20 files), and `Foo a[]` has no `value_type` (an
    array; 4 files). Files that IntelliJ parses with an error, at the highest level, are read as its error recovery
    leaves them (592 test data files of intellij-community). A path is at most 64 segments (`MAX_PATH`; the longest of
    intellij-community has 11), a longer qualifier empty: each segment of a chain `a.b.c…` is a reference qualified by
    those before it, so a chain of 20 000 segments took 4 s and 1.7 GB, and one at the size limit would exhaust memory.
    **Rationale**: tree-sitter's Java grammar lags the language (it has no annotated varargs, which every message bundle
    of IntelliJ has) and reads a method of a compact source file, a guarded record pattern or `case X -> y -> …`
    otherwise than javac; IntelliJ's parser is the reference of the code Branch Deck mostly reads, and its walk takes
    30 to 40 % of the time (24.9 s to 9.9 s of the corpus on 18 threads, one thread 1.53 s to 0.46 s on 5 000 files).

21. **Decision**: the summary of a Kotlin file is a walk of its PSI (`kotlin/summary.rs`), the tree of psi-syntax's
    `kotlin-syntax`, a port of the Kotlin compiler's parser, by the rules of the tree-sitter walk before it (those of
    `extract.rs` and the JVM rules now in `jvm.rs`); never a tree-sitter view of it. A summary is asked by language alone, without the file's name, so the file is parsed as a
    `.kt` and, when that has an error element at its top level (a statement, which only a script has), as a `.kts`
    script too, and the parse with fewer error bytes is kept; a script's statements are its top level.
    **Rationale**: the tree is the one the compiler reads. On the 55 501 Kotlin files of intellij-community (3caa0bf)
    the summary moved in 2 848, each line by a reading tree-sitter got wrong: the target of an assignment `a.b.c = x`
    is the member `c` of `a.b` (not a bare `c`, nor `rows.value` of `rows[i].value`), a call with type arguments
    (`emptyList<T>()`) is a call, a context parameter is a local, `$this` names nothing, `A::b.name` is a member of
    the reference, `Foo::class` and `String::length` name a type, the variable of a `for` without braces is bound in
    the statement below, a type after `is` and `as` is a type, a lambda on the line after a call is its argument, an
    `enum class` without a body is an enum, a backquoted name with spaces is one name; and 617 files the compiler
    rejects (test data and templates) recover otherwise. The walk takes a seventh of tree-sitter's time (5 000 files on
    one thread: 0.54 s against 3.98 s). No `.kts` of the corpus has an error, and no `.kt` with context receivers
    reads as a script. PSI's error elements hold the tokens the parser skipped, never a declaration: a Kotlin
    declaration is never `in_error`. The scopes are the compiler's: a context parameter is a local of its function or
    property alone, with its declared type as a function's parameter has, the type parameters of a property are its
    names as a function's are, the variable of a `for` is a name of its body and not of its range, the blocks of a
    `try` and a `finally` are scopes, and the condition of a `do … while` sees the locals of its body; `m!!.foo` names
    `m` as `m?.foo` does, so a property `m` gives the receiver its type (570 more files moved on the corpus).

22. **Decision**: Kotlin and Java have one parser each, psi-syntax's, for the summary, the highlighting and the
    navigation of the diffs ([Diff View](diff-view.md#syntax-highlighting)), as Rust and TypeScript have since
    decisions 26 and 27, after which no reader of Branch Deck is tree-sitter's. tree-sitter-kotlin and tree-sitter-java are no dependency, the JVM rules both walks share are one module
    (`jvm.rs`: the containers, the stack of supertypes and `enclosed`, the JVM facts of a declaration, the receivers'
    types, the smart casts), and `extractor_version` hashes the revision of psi-syntax for Kotlin and Java
    (`file_diffs::PSI_SYNTAX_REVISION`, which a test checks against `Cargo.lock`) where it hashed their grammars'
    node types.
    **Rationale**: two parsers of one language give two readings of one file, the summary's and the view's. Against the
    tree-sitter baseline (intellij-community 3caa0bf, `examples/facts.rs`) the moved facts are the sums of the readings
    decisions 20 and 21 and the view's specs accept, no more: of the 55 501 Kotlin files the summary of 3 229, the
    highlighting of 12 422 and the navigation of 5 843; of the 68 263 Java files 16 228, 6 344 and 3 590; of the 2 289
    Rust and TypeScript files of Branch Deck none. On one thread, the first 5 000 files of each language (18.6 MB):
    Kotlin's summary 2.07 s to 0.49 s, highlighting 1.53 s to 0.34 s, navigation 25.0 s to 3.3 s; Java's 1.49 s to
    0.47 s, 1.26 s to 0.37 s, 19.2 s to 3.3 s.

23. **Decision**: a C# file is read by psi-syntax's `csharp-syntax`, a port of Roslyn's own lexer and parser
    (`Microsoft.CodeAnalysis.CSharp` 5.9.0) whose tree is Roslyn's syntax tree, for the summary (`csharp/summary.rs`),
    the highlighting and the navigation, on the JVM model of the summary (`jvm.rs`: the containers, the stack of
    supertypes an `override` overrides, the constructors, the receivers' types), and resolved by C#'s own lookup
    (`trial-check/src/dotnet_resolution.rs`, `Family::Dotnet`): a namespace sees the types of itself and of the
    namespaces around it, whatever the assembly; `using N;` the types of `N`; `using static N.T;` the static members of
    `T`; an alias its target; `internal` reaches its assembly, the nearest `*.csproj`; an extension method links only
    on a receiver of its type where the use sees its class's namespace. What a node answers of its slots
    (`ClassDeclarationSyntax.Identifier`, `UsingDirectiveSyntax.Alias`) comes from `csharp_syntax::syntax_getters`,
    Roslyn's properties ported in psi-syntax and checked against Roslyn itself, which accio reads too, so the two
    consumers share one reading of the tree.
    **Rationale**: C# names a type by its namespace and its `using`s alone, so most uses are by a wildcard (`using N;`)
    or by a namespace around the use, which the JVM rules count as weak evidence (a Kotlin or Java wildcard import is
    rare, and a package does not see its parent's types); a `partial` type spreads its members over files, so the keys
    of a C# type are only present or absent; C# has no smart casts, so a receiver's declared type stands. A file is
    read without preprocessor symbols, as `CSharpSyntaxTree.ParseText` reads it: a branch of `#if` is the code of no
    configuration the summary knows, and a `global using` of another file is not seen.

24. **Decision**: what is trivia, what is a doc comment and where a declaration's own text ends are answers of the
    language, asked of the tree (`Tree::is_trivia`, `is_doc_comment`, `in_doc_comment`, `declaration_range`,
    `declaration_end`, `composite_children`), never a list of token kinds in `code-symbols`. A declaration keeps a
    trailing token that is its own and drops one that separates it from the next element, which only a Kotlin enum
    entry has (`TreeLanguage::is_separator_of`): a Java and a C# field and an abstract method keep their `;`, a Kotlin
    property keeps its `;`, a Kotlin enum entry drops its `,`, and a Java enum constant and a C# enum member have
    nothing to drop, their `,` being the list's. The name a C# token spells and the byte that writes it come from
    `csharp_syntax::read::word_at`, past a `@` and through a `\u` escape.

    [@test] psi-syntax:crates/code-symbols/src/java/summary_test.rs (`a_declaration_ends_at_the_semicolon_that_is_its_own`)
    [@test] psi-syntax:crates/code-symbols/src/kotlin/summary_test.rs (`an_enum_entry_drops_its_separator_and_a_property_keeps_its_semicolon`)
    [@test] psi-syntax:crates/code-symbols/src/csharp/summary_test.rs (`no_separator_is_cut_from_a_declaration`)

    **Rationale**: these questions have one answer per language and two consumers, Branch Deck and accio, which gave
    different ones: both cut a trailing `;` from every Java and C# declaration, against the PSI, while accio's rule
    for a Java enum constant could never fire. A list of comment tokens in a consumer is also right only until the
    language grows one. The summaries did not move (every golden holds): a declaration's `;` is almost always on its
    last line, so the fix is visible only where it is written on a line of its own, and the new tests are that case.
    `extractor_version` hashes the revision of psi-syntax, so the summaries cached by an older parser are made again.

25. **Decision**: a Bazel file (`BUILD`, `MODULE.bazel`, a `.bzl`) is read by psi-syntax's `starlark-syntax`, a port of
    the IntelliJ Bazel plugin's lexer and parser, and the rules of that plugin's PSI live in `starlark_syntax::psi`,
    not in the consumer: what a top-level call declares (`is_bazel_file_top_level_call`, `rule_target`), what a `load`
    binds, what a string literal means, and which file kinds declare targets (`FileKind::top_level_calls_declare`).
    A target is `DeclKind::Target` with the rule it calls as its `value_type`, a kind no rule of callable code
    mentions, so it is no overload, no dangling reference and no candidate of Go to Declaration. A label in a string
    is no reference. A `load` is an import whose `specifier` is the label as written, which `bazel_resolution.rs`
    turns into the file it means: a path from the root of the repository, with a tail match for a Bazel workspace
    below it.

    [@test] psi-syntax:crates/code-symbols/src/starlark/summary_test.rs (`a_top_level_call_with_a_literal_name_is_a_target_of_its_rule`, `only_a_build_file_declares_targets_from_its_top_level_calls`)
    [@test] ../../crates/trial-check/src/symbol_dependencies_test.rs (`a_bazel_load_of_a_macro_another_commit_adds_is_an_edge`, `a_bazel_target_is_no_declaration_a_use_can_mean`)

    **Rationale**: the same rules have two consumers, accio's extractor and Branch Deck, and they had already drifted:
    accio read targets of `BUILD` and `BUILD.bazel`, Branch Deck's highlighting also of `MODULE.bazel`, and the list
    of Bazel file names was written three times. One home for the plugin's PSI rules (accio's decision
    2026-11-08-starlark-psi-rules) settles such a question once for both. A separate `DeclKind` makes "a target is no
    code" the default: every `match` over the kinds is exhaustive, so the compiler names each place that must decide,
    and none of them took a target for a function.

26. **Decision**: a Rust file is read by psi-syntax's `rust-syntax`, rust-analyzer's own lexer and parser
    (`ra_ap_syntax` 0.0.360, edition 2021), the parse accio reads Rust with (its decision
    2026-11-08-rust-and-js-parse-entries): the summary is one walk of its rowan tree (`rust/summary.rs`) by the rules
    of the tree-sitter walk before it, named through the crate's re-exports, never a dependency of Branch Deck's own on
    `ra_ap_*` or `rowan`. The parse, the walk and the drop of the tree run in `rust_syntax::guarded`, which parses a
    deep file on a thread with a stack for it and gives none past `nesting::MAX_LEVELS`, a `truncated` summary; no
    parse budget. `extractor_version` hashes the revision of psi-syntax for Rust, where it hashed tree-sitter-rust's
    node types; with TypeScript's move (decision 27) no summary is tree-sitter's, and its walk (`Walk`, `Spec`, the
    tables of node kinds) is gone from `extract.rs`. An item's attributes and doc comments are in its node, so a declaration starts at the first of them
    and an attribute's references are of the declaration around its item. The header is the tokens rust-analyzer
    lexes (a lifetime one token), before the body or the item's own `=`; a declaration is `in_error` when an error
    (an `ERROR` node, an expected token) lies between the start of its node after its attributes and its name, as of
    C#; `error_bytes` are the outermost `ERROR` nodes' bytes and one per error of no bytes.

    [@test] psi-syntax:crates/code-symbols/src/rust/summary_test.rs (`a_header_is_the_tokens_of_the_item_as_lexed`, `a_member_after_a_group_in_a_macro_is_of_an_expression`, `the_tokens_of_a_macro_that_are_no_names`, `a_capitalized_pattern_of_an_arm_is_a_reference`, `a_typed_self_makes_an_instance_member`, `a_path_from_the_root_keeps_its_segments`, `the_references_of_an_attribute_are_of_the_container_around_its_item`, `the_types_of_paths`, `an_error_marks_the_declarations_it_lies_before_the_name_of`, `deep_nesting_is_summarized_on_a_small_stack`)
    [@test] ../../crates/review-plan/src/api_test.rs (`a_rust_header_reads_as_code`)

    **Rationale**: two parsers of one language gave two readings of one file, the review's and accio's; rust-analyzer's
    grammar is the language's own, published every week, where tree-sitter-rust lags it (`use<>` bounds, `gen`
    blocks, unsafe attributes, a typed `self`). Against the tree-sitter baseline (`examples/facts.rs`) the summary
    moved in 977 of the 1 332 `.rs` files of Branch Deck (8f97fffef) and in 9 272 of the 21 092 of the IntelliJ
    checkout (2a216f53), every line by a reading tree-sitter's walk got wrong or by a header's tokens: a lifetime is
    one token (`& 'a str`, was `& ' a str`), the `;` of `[T; N]`, the `=` of `impl Iterator<Item = &str>` (where
    tree-sitter's header ended) and an ABI string (`extern "C"`, was `" C "`) are the header's, the `,` that ends a
    `where` is not; among the tokens of a macro a member after a group is of an expression (`?.unwrap` of
    `f(x).unwrap()`, 4 842 references of the checkout, was `f.unwrap`), and keywords (`in`, `else`, `dyn`, `ref`,
    `yield`, 620 references), lifetimes, literals (`1f16`), `_` (1 913, 1 759 of them as a type) and metavariables name
    nothing; `None =>` and a constant alone as an arm's pattern are references (848; tree-sitter's walk bound them);
    `self: &Arc<Self>` makes a method an instance member and `Arc` a reference (695 functions); a path from the crate
    root (`::core::ffi::c_uint`, 1 736 references) and `use super::super::x` keep their segments; an attribute of a `use` is
    read. Of the checkout's 17 854 files without a parse error on either side nothing else moved; the 3 238 with one
    are fixtures but two IDE resources (rustc's UI tests that expect an error, lexer and typing fixtures of RustRover
    and Fleet), which the two parsers recover otherwise: 1 402 had an error only for tree-sitter, 312 only for
    rust-analyzer. Against accio (`examples/accio_facts.rs --parse-only`) the declarations did not move: Branch Deck's
    2 526 differences of declaration sets and 5 of end lines are the modelling the list of 2026-11-08 below names, the
    same before and after. On one thread the checkout's Rust files take 7.3 to 7.7 s against tree-sitter's 8.0 s,
    rust-analyzer's validation included.

    The navigation of the diffs (`rust/navigate.rs`, [Symbol Navigation](../../openspec/specs/commit/symbol-navigation/spec.md))
    reads the same tree by the scopes of the tree-sitter one (a block, a function, a closure, an `impl`, a trait, a
    module, a match arm, a `for`): a binding of any pattern is a declaration (tree-sitter's read only a `let`'s and a
    typed parameter's), a capitalized name alone in a pattern is a value (tree-sitter's took `Some` of `let Some(x)` for
    a declaration), an item's attributes are in its scopes (`skip(ctx)` of `#[instrument]` names the parameter), and a
    lifetime, a label, `Self`, `_`, a `#[cfg]` predicate, a metavariable or fragment of a macro and a keyword among its
    tokens are no names (tree-sitter's read `'a` as the value `a`); an associated type is a declaration, a generic
    callee (`transmute::<A, B>(x)`) a call, the crate of `extern crate` a value, and a word that edition 2021 reserves
    (`async`, `try`, `dyn` of 2015 code) no name. On Branch Deck's 1 332 `.rs` files the probes of 414 moved, on the
    checkout's 21 092 those of 6 045, each by one of these readings (3 472 probes that were values are no names now,
    lifetimes, `Self`, `#[cfg]` predicates and keywords; 934 values and 371 types are declarations, pattern bindings and
    associated types); the navigation takes 25.9 s summed against tree-sitter's 82.4 s on Branch Deck, 25.9 s against
    966 s on the checkout (tree-sitter's spent over 300 s on one file, a type nested a thousand generics deep).

    [@test] psi-syntax:crates/code-symbols/src/rust/navigate_test.rs (`a_binding_of_any_pattern_is_a_declaration`, `a_variant_in_a_pattern_is_no_declaration`, `the_names_of_an_attribute_are_in_the_scopes_of_its_item`, `what_is_no_name`, `the_kinds_of_paths_and_calls`, `deep_nesting_is_navigated_on_a_small_stack`)

    The highlighting (`rust/highlight.rs`, [Diff View](diff-view.md#syntax-highlighting)) paints rust-analyzer's tokens
    by the rules of tree-sitter's (`RsColor` of RustRover): a keyword by its kind, `Self` and a keyword among the tokens
    of a macro too (tree-sitter's read `Self`, `else`, `in` as names), a metavariable plain and its fragment a keyword,
    an attribute one colour but its literals (tree-sitter's coloured the keywords in it), a raw string without escapes,
    the last binding of a name the one its uses see, a `let`'s after it (tree-sitter's took the first of a block), a
    `mut` shorthand of a struct pattern a mutable binding, a variant in a tuple-struct pattern a constant, a type's name
    never one. On Branch Deck's 1 332 `.rs` files the runs of 565 moved (`Self` 2 933 pieces, attributes about 3 000);
    of the checkout's 21 092 those of 5 573, 2 170 of them files with a parse error; the highlighting takes 1.3 s summed
    against 2.7 s on Branch Deck, 5.0 s against 7.0 s on the checkout. tree-sitter-rust is no dependency.

    [@test] psi-syntax:crates/code-symbols/src/rust/highlight_test.rs (`self_type_is_a_keyword`, `an_attribute_is_one_colour_but_its_literals`, `the_tokens_of_a_macro_are_lexed`, `the_escapes_of_a_string`, `a_binding_shadows_the_ones_before_it`, `the_names_of_patterns_and_declarations`, `deep_nesting_is_highlighted_on_a_small_stack`)

27. **Decision**: a TypeScript, TSX or JavaScript file is read by psi-syntax's `js-syntax`, oxc's parser with what every
    reader of psi-syntax shares of its parse (the dialect of the extension, decision 6, the options, the recovery of a
    fatal parse by blanking the region of its error, the stack of a parse and its walks; accio decision
    2026-11-08-rust-and-js-parse-entries), the parse accio's extractor reads these files with, and summarized by one
    walk of oxc's typed tree (`js/summary.rs`) inside `js_syntax::with_program`, by the rules of the tree-sitter walk
    before it (`typescript.rs`, gone with it). The header is the parse's tokens: a string literal is one token, a
    template literal its pieces (`` `x-${ name }` ``), which the review plan's `as_written` writes as code, and a type
    parameter keeps its default, where tree-sitter's walk
    cut the header at its `=`. The errors are the bytes a recovery blanked and the labels of the parse's syntax errors,
    never an early error (`const x;`, a modifier where it may not stand), after which the tree is whole: which is which
    is `js_syntax::is_syntax_error`, the rule accio reads a file's syntax errors by too (since 2026-11-09; 654 of the
    monorepo's 54 656 script files read fewer error bytes and declarations in error); a declaration with one between its start and its name is `in_error`, a file no
    recovery saves is read with every byte in error, and one nested deeper than the parse reads (a gibibyte of stack)
    is `truncated`. Any nesting below that is read on a 2 MiB thread: the parse, the walk and the drop of the tree run
    on a thread of the stack the file needs.

    [@test] psi-syntax:crates/code-symbols/src/js/summary_test.rs (`the_extension_chooses_the_dialect`, `a_header_is_the_tokens_of_the_parse`, `errors_are_what_the_parse_recovered_from`, `deep_nesting_is_read_on_a_small_stack`)

    **Rationale**: two parsers of one file gave two readings of it, the review's and accio's. Against the tree-sitter
    baseline (`examples/facts.rs`), of the 1 032 TypeScript and JavaScript files of Branch Deck the summary moved in
    333: the tokens of a header (1 354 lines), a call with type arguments (`read<T>()`, `this.load<T>()`: 59), the
    default of a type parameter or a default value with a block in a header (10), and readings tree-sitter's TSX got
    wrong (`typeof import("m")` in type arguments, the labels of a named tuple member, a call in a template); against
    accio's extractor (`examples/accio_facts.rs --parse-only`) no declaration moved, and on the monorepo below the
    declarations only one side has went from 425 531 to 410 493 and the pairs that end on other lines from 1 554 to 90;
    the one class that grew is a constructor signature of a `.d.ts` (4 083 in the files without an error), which accio
    declares as a method and the summary, as every constructor, as none. Of the 54 142 files of the
    IntelliJ monorepo (the 514 changed since the baseline left out) the summary moved in 23 697, 14 705 of them files
    one of the two parses has an error in (test data, and `.ts` test cases of JSX, which TypeScript reads as type
    assertions). In the 8 992 others every moved fact is a reading the walk now makes as the language does: a header's
    tokens (25 894 declarations), `export declare` exports (17 009; tree-sitter's walk read `declare` as a wrapper
    that hid the `export`), the references of a decorator are of the declaration it decorates and no constructor
    signature holds the references of its parameters (18 822 references with another container), a declaration starts
    at the doc comment above its decorators, its `export` or its `declare`, and at no `///` directive (15 187), a
    constructor signature declares nothing (4 085) and an accessor signature is a value (2 747), the default of a type
    parameter is in the header (861), a call with type arguments is a call (207), `namespace a.b.c` is one module
    named `c`, as accio's (tree-sitter's walk declared `a`, and nothing of `module a.b`), a member is named by no
    computed key but an identifier (`[Symbol.iterator]` declared `Symbol`), a type of `import("m").T` is a type, and
    these name nothing (6 499 references): the parameter of an index signature (`[key: string]`), the label of a named
    tuple member, the parameter of a type predicate, `bigint` and `intrinsic`, the type parameters of a generic
    function type, the name of a class expression, the alias of `import x = a.b`. A summary takes a sixth of
    tree-sitter's time (5 000 files, 28.9 MB, on one thread: 1.15 s against 6.89 s).
    The navigation of the diffs (`js/navigate.rs`) reads the same parse in the dialect of the view's grammar
    (`Grammar::JavaScript` for `.js`, `.mjs`, `.cjs`, `.jsx`) with the scopes as the language has them: a `var` in all of
    its function, a `let`, a `const`, a class and a function in all of their block, a bare name never a member of the
    class around it. Against the tree-sitter baseline its answers moved in 236 of Branch Deck's 1 032 files: the names
    of a destructuring are declarations, a `new` and a call with type arguments are calls, a JSX attribute and a
    lowercase tag bind to no variable of their name, the type of `a.B` has the qualifier `a`; of the monorepo's 54 142
    in 21 240, 13 206 of them with an error in one parse (a name in a region a recovery blanked, or in a file none
    saves, is none), the 8 034 others by the same classes and these: a parameter of a function type or a signature is
    a local of it, a private name (`#count`) is a name, the parameter of an index signature none. One thread, 4 945
    files: 2.64 s against 21.7 s.

    [@test] psi-syntax:crates/code-symbols/src/js/navigate_test.rs (`a_bare_name_is_no_member_of_the_class_around_it`, `a_var_is_seen_in_its_function_and_a_let_in_its_block`, `deep_nesting_is_navigated_on_a_small_stack`)

    The highlighting (`js/highlight.rs`) is the last reader: a walk of the tree marks the names by the start of their
    token, a pass over the parse's tokens and the comments paints them, so a contextual word (`type`, `as`, `infer`) is
    a keyword only where it names nothing, and `tree-sitter-typescript` is no dependency. Against the tree-sitter
    baseline the colours moved in 65 of Branch Deck's files and in 18 737 of the monorepo's, 13 299 of them with an
    error in one parse (455 have no tree and keep Shiki's colours), the 5 438 others by the classes of the summary
    (`export declare` global, a call with type arguments a call, a tuple label plain) and these: the parts of a member
    tag are components, a decorator is coloured from its `@` to its arguments, which are code, a template literal type
    is a string, the type `this` a keyword, the key of a mapped type and what `infer` declares type parameters, the
    parameters of a function type and of a signature parameters, the escapes of a string JavaScript's (`\x1f`,
    `\u{1F600}`). One thread, 5 000 files: 0.93 s against 9.41 s.

    [@test] psi-syntax:crates/code-symbols/src/js/highlight_test.rs (`a_decorator_is_coloured_to_its_arguments`, `names_by_what_they_name`, `deep_nesting_is_highlighted_on_a_small_stack`)

28. **Decision**: a lost binding is what a move of a commit brings, not what one file shows: the copy of a commit
    (a branch built without a commit before it, a replay onto another parent) removes the import or the `private`
    declaration of a name that its file still names bare, and the original of the commit has no such use
    (`trial_check::lost_bindings`, the landing gate). Kotlin and Java, whose summaries hold the reach of a member; a
    name bound by any declaration, an import, its alias or a star import of its package after the commit is none, and
    so is an import of a default package (`kotlin.collections`, `java.lang`) or of the file's own package, a name the
    commit adds to another file of the package, an `override`, and a use on a receiver (`x.name()`).
    **Rationale**: the robot of 2026-11-20 (1137287182) failed on `backend` and `rethrowControlFlowException`: a commit
    removed a private constructor property and an import with their last use, an update replayed it onto a baseline
    commit that used both again in other hunks, and git merged it; no line search sees an import, and the dangling
    references compare with HEAD, which was broken the same way. One file can't tell a lost binding from a name that
    resolves another way: over the 11741 commits of two weeks of the monorepo's master, each built where it was
    authored, the rule of one file found 68 (18 s with summaries parsed, the rig `lost_bindings_of_a_range`): extensions
    called in a lambda with a receiver (`put`, `add`, `coroutineContext`), Kotlin's own `HashMap` and `emptyList`, a
    changed `package`, helpers of the package and of a test base class. Each of them is a finding of its original too, so
    the difference of a copy and its original drops them all and keeps the incident, whose original had no use left.
    A branch is built on the merge base of HEAD with the baseline, so the gate sees what the build of a branch without
    the other branches brings; a replay onto a newer baseline is the update's to check: Update Project and `brd update`
    read the copies of their replay against the local commits (`replay_lost_bindings`, both ranges from one `log`, the
    summaries only of a file both change from other blobs) and count a finding only while the file at the tip still
    lacks the binding (docs/design/git-operations.md, "Update project", "Resolve session").

29. **Decision**: a key only present or absent has a step of its reach where its name binds one declaration
    (`binds_one`): a Rust item of a module or a field, a TypeScript declaration, with one declaration of the key on each
    side of the commit (`reach_changes` for a key of the baseline, `follow_entries` for one the range holds). The older
    form judges every use of such a key, a function's too, by psi-syntax's one rule of Rust's visibility
    (`rust_syntax::visibility::Visibility::reaches_path` between the module of the item and that of the use, inline
    modules included; accio's decision 2026-11-21-rust-visibility-in-rust-syntax), never stricter than rustc: a bare
    name a glob of the item's module would bring may come from a second glob or the preludes. A narrower reach, of these
    steps and of a JVM member's new form, is a removal for the uses it forbids: the commit needs the older commits that
    removed a use that the old form took and the new one rejects (`removed_uses` with `still`, `RemovesAfter`).
    **Rationale**: the Safe Push of `a2ui-v1` (develar/branch-deck#251, TeamCity 1139203174) failed with E0603: a commit
    of `native-webview`, stacked on it, made the existing `const TOO_BIG` of `air-page/src/socket.rs` `pub`, and a later
    commit of `a2ui-v1` used it from the module of a test; the key had been present all along, so no edge, and
    `brd check` said `ok`. A path or a glob of Rust names one item of a name per namespace of a module, and a TypeScript
    file binds a name once, so the step decides the use; a member of an `impl` may lose to a trait of the same name the
    range doesn't show, which rustc takes while the inherent one can't be seen, and a JVM top-level declaration to a
    file of the package the range doesn't show (decision 10), so neither has a step; a key with two declarations on one
    side (`#[cfg]`) is the build's to choose. The rule of visibility is psi-syntax's, which accio's index reads too:
    code-symbols read `pub(in crate::a)` as `pub(crate)` and `pub(in super::super)` as `pub(super)`, which as an older
    form would have made false edges. In `brd check` such an edge of a parent to its child's commit is an inverted
    stack (`trial_check::inverted_stack`), whose fixes are proven by the missing declarations of a trial: the use into
    the child, the parent on the child, the child's commit into the parent where it changes only the file, else that
    change into the commit of the use (`brd move-hunk`, on a rewritten history whose new blobs a session of
    `with_rewrite` summarizes; before, it shared the summaries of the history it came from, and a rewritten file read as
    new or deleted). Limits: the trait methods and the JVM top-level declarations above, a reach given by a macro that
    renames what it takes, and `#[path]` modules, whose path disagrees with the one `module_roots` gives (a `Depth` past
    it reads as the crate).
    [@test] crates/trial-check/src/symbol_dependencies_test.rs (`a_rust_item_made_pub_is_an_edge_for_a_use_its_old_reach_forbids`, `a_restricted_rust_reach_is_the_ancestor_it_names`, `a_glob_use_of_an_item_made_pub_needs_it_only_where_nothing_else_may_give_the_name`, `a_narrowed_rust_item_needs_the_commit_that_removed_the_uses_it_forbids`)
    [@test] crates/bd-rewrite/src/check_test.rs (`a_parent_that_needs_its_childs_visibility_is_an_inverted_stack_with_a_hunk_to_move`)

    [@test] crates/trial-check/src/lost_bindings_test.rs (`the_replayed_commit_of_the_incident_loses_the_property_and_the_import`, `the_lost_bindings_of_commits_in_two_processes`)
    [@test] crates/trial-check/src/lost_bindings_test.rs (`a_replay_brings_the_lost_bindings_of_its_copy_in_two_processes`, `a_replay_that_changes_no_file_of_a_copy_reads_no_summary`)
    [@test] crates/trial-check/src/landing_gate_test.rs (`a_commit_whose_branch_keeps_a_use_of_what_it_removes_refuses_the_start`)

30. **Decision**: a plain import of Kotlin or Java (a name without an alias, Java's `import static` too) that a commit
    of the range adds to a file is needed by a later commit that adds a bare use of the name in that file
    (`jvm_imports`, `Evidence::Import`), whatever declares the name: the platform outside the range too. The commit of
    the import is the one that added it to the file or changed the path it imports the name from; an import of the
    baseline, or of a file the commit adds (a later change of it needs the commit by its lines already), has none. A
    commit that removes the import removes the name, a rename takes it along, and a side the summary can't read drops
    what the file had. A use is a type, a value or a call by the bare name, or the head of a qualified name with a
    capital (`JBUI.scale`, `TimeUnit.SECONDS`), on an added line of a commit that doesn't add the import itself. It is
    none where the file gives the name another way: a declaration of the name, a wildcard import of the import's own
    package, an import of the file's own package or of a default one (`is_default_package`), and for a function or a
    property by a lower-case name a scope where the import doesn't decide it (`import_decides`: a lambda's receiver, a
    supertype, another import that may bring the name).
    **Rationale**: the Safe Push of `genui-flakes` (2026-11-22) failed with `Unresolved reference
    'JBPanelWithEmptyText'`: a commit of `a2ui-v1` gave `AgentSessionGenUiRendererServiceImplTest.kt` the import of
    `com.intellij.ui.components.JBPanelWithEmptyText` with uses, and a later commit of `genui-flakes`, a root branch of
    its own, added a bare use in another hunk of the file. git applied it onto master without the import, and
    `brd check` said `ok`: the index holds only the declarations of the range (decision 2), and the platform's type is
    none of them. The summary binds no name for a plain import, so the import is no `Binding` entry of decision 19;
    `jvm_imports` follows the imports of each file of the range beside the index, from the summaries the range has read,
    with no git process of its own. The other side, a commit that removes an import a later use of another branch needs,
    is no edge: the later commit, authored after the removal, adds the import itself, and a move that brings the use
    under the removal is a lost binding of the copy (decision 28). Limits: a wildcard import binds no name the summary
    knows, so a use through a wildcard import of another commit is no edge; an inherited nested type or field of the
    name that shadows an import of a capitalized name is left out.
    [@test] crates/trial-check/src/symbol_dependencies_test.rs (`a_bare_use_of_a_name_a_plain_jvm_import_of_another_commit_binds_is_an_edge`, `a_use_that_a_plain_jvm_import_of_another_commit_does_not_decide_is_no_edge`)
    [@test] crates/bd-rewrite/src/check_test.rs (`a_branch_that_uses_a_plain_import_another_branch_adds_is_a_missing_declaration`)

31. **Decision**: a Rust function has its parameters in the summary, without the `self` of a method, and a Rust call
    has the shape of its arguments, a method call with `method` (psi-syntax's `code-symbols`). A call of a Rust
    function is judged by the count of its arguments (`accepts_call`, `rust_arguments`): a method call fills `self` by
    its receiver, a path call (`Type::f(x, a)`) by its first argument. A new count of parameters or a new vararg of a
    Rust function is a step of its key (`new_step`). For a member of an `impl` it is a step only in the same reach, as
    decision 29 says why. A method call on a value (`runner.world.apps.connect_page(APPS, "review:2")`) links to a
    method of its own crate that it sees only through such a step: the form before rejects the call, and the form of
    the step accepts it (`method_on_value`, `MethodArity`). A method that the range adds has no form before, so a call
    on a value of it is no edge, and neither is a call that every form accepts. The review keeps the Rust header with
    its parameters as the form (`form_signature`), so its view and its comparison stay as before.
    **Rationale**: the Safe Push of `open-url-gate` (IJAI-9033, 2026-11-23) failed with E0061. A commit of another
    branch gave `Apps::connect_page` of `air-apps` a second parameter, and a commit of `open-url-gate` called it with
    two arguments on `runner.world.apps`, a field of a local. git merged cleanly, and `brd check` said `ok`: the Rust
    summary had no signature, so no call was judged by its arguments, and a member on a value resolved nowhere
    (decision 18). The summary knows no type of a value, so the name alone is weak evidence: another type of the crate
    or a trait of a dependency may have a method of that name. The step narrows it: a call written against the old form
    fits the old count, and only a call written against the new form fits the new one. Limits: a method of that name of
    another type, which the range doesn't change and which takes the new count, makes a false edge; a change of a
    parameter type or of the return type alone is no step, as the summary keeps no Rust type.
    [@test] crates/trial-check/src/symbol_dependencies_test.rs (`a_rust_method_call_on_a_value_that_only_a_new_arity_takes_is_an_edge`, `a_rust_method_call_on_a_value_that_both_forms_accept_is_no_edge`, `a_rust_path_call_that_only_a_new_arity_takes_is_an_edge`)
    [@test] crates/bd-rewrite/src/check_test.rs (`a_rust_method_call_that_only_another_branchs_arity_takes_is_a_missing_declaration`)

32. **Decision**: a Rust method call whose receiver is the whole name of a parameter or of a `let` with a type has
    that type in the summary (`Reference::receiver_type` of psi-syntax's `code-symbols`): the path as written, without
    `&`, `&mut`, a lifetime and the type arguments. The path resolves to the receiver of the method's `impl` as the
    qualifier of `Type::method(&x)` does (`rust_type_is_owner`): its last name is the receiver, and the names before it
    resolve through the crates of the workspace and the `use` bindings of the file to the module of the impl; a bare
    name is the receiver that the file imports, or that the use's own module declares. Such a call is an edge,
    `Receiver`, also from another crate and for a method the range adds, where the method's reach lets the use see it
    (a `pub(crate)` method is not visible from another crate). `method_on_value` (decision 31) judges only a call on a
    value of no known type. The summary gives no type for `impl Trait`, `dyn Trait`, a slice, a tuple, a path with
    `Self`, a primitive, a type parameter, a local item or `use`, a part of a pattern, a name that a later binding
    without a type hides, and a field (`self.x`).
    **Rationale**: a branch called `parts.part("status")` on a parameter `parts: &crate_a::table::Table` in one crate,
    and a commit of another branch added `impl Table { pub fn part(…) }` to another crate. `brd plan` showed no edge,
    git merged cleanly, `brd check` let the first branch go alone, and the build failed with E0599 (no method named
    `part`): `method_arity` needs the same crate and a new arity of a method that exists before, and the summary knew
    no type of a Rust value. The type that the code writes on a parameter is the evidence that the JVM languages use
    already (`through_receiver`). Limits: an impl in another module than its type resolves to its own module; a type
    that a `type` alias or a `use … as` names under another name and a receiver through `Self` are no edge.
    [@test] crates/trial-check/src/symbol_dependencies_test.rs (`a_rust_method_call_on_a_typed_parameter_of_another_crate_is_an_edge`, `a_rust_method_call_on_a_receiver_of_another_type_is_no_edge`, `a_rust_pub_crate_method_on_a_typed_parameter_of_another_crate_is_no_edge`)
    [@test] crates/bd-rewrite/src/check_test.rs (`a_rust_method_call_on_a_typed_parameter_of_a_method_another_branch_adds_is_a_missing_declaration`)


### Implementation Notes

- `psi-syntax:crates/code-symbols`: `summarize`, `FileSummary`, `extractor_version` (the rules and a revision of
  psi-syntax; the `blob_summary` store is keyed by `file_diffs::summaries_version`, that of the revision the workspace
  links).
  Kotlin (`kotlin/summary.rs`) and Java (`java/summary.rs`) are walks of
  their PSI on the JVM rules of `jvm.rs` (decision 22): the `JvmFields` of a declaration (the signatures,
  `overrides`, `overridable`, `jvm_static`, `jvm_field`, `jvm_name`, `lateinit` and the `setter` of a `var`, `test`,
  `entry_point`, and `unstable` by `SummaryBuilder::unstable_annotation` and the imports, a Kotlin `@file:` one by
  `Walk::file_annotation_list`), the `@file:JvmName` (`FileSummary::jvm_name`), the `value_type` of a property or a
  field and whether a constructor call gave it (`Typed`), the supertypes and the `Role::Override` references with
  their `Shape::Override` (`Classes::overridden`, `override_shape`), and the constructors of a class (of its header, of
  its body by `SummaryBuilder::add_constructor`, the implicit `()` by `SummaryBuilder::finish`); the arguments of a call
  (`Walk::call_shape` of each), for the `Shape::Call` on the reference of its callee, `enclosed` by the depth of the
  stack of supertypes (`Classes::enclosed`), of `this(…)` and `super(…)` on the type they call (Kotlin's
  `Walk::constructor_delegation`), and of a `new` (Java's `Walk::creation`) and a Kotlin constructor invocation of a
  supertype on the type, before an object expression or an anonymous class pushes its supertypes. Rust
  (`rust/summary.rs`, one walk of rust-analyzer's tree under `rust_syntax::guarded`, decision 26): the items of the
  body of a macro in item position (`macro_items`, `macro_item`, `enum_variants`, `add_token_declaration` with a
  `TokenItem`, `tokens_header` gluing the punctuation rust-analyzer splits, decision 17), the names of the tokens of a
  macro (`tree_token`, a `Tokens` per token tree), a field of a struct expression or pattern as a reference qualified
  by the struct (`field`), and `in_error` decided after the walk against the errors' spans (`finish`).
  TypeScript and JavaScript (`js/summary.rs`): one recursive walk of oxc's tree (`Visit`) inside `js::with_program`,
  the hoisting of a block (`hoist_block`) and of a function's `var`s (`hoist_vars`), the names of a pattern
  (`pattern_names`), the containers by `Holder`, the header by the tokens of the parse (`Walk::header`), the doc
  comments by the token they are attached to (`js::doc_lines`), the errors by `js::Errors`.
  Starlark (`starlark/summary.rs`): one pass over the PSI, reading it only through `starlark_syntax::psi`, with the
  file kind from the path (`summarize` takes it; `language::summary_key` keys the cache by it, as the same bytes are
  one summary as a `BUILD` and another as a `.bzl`).
- `crates/trial-check/src/symbol_scan.rs`: the summaries through the cache, the crate names and the TypeScript aliases
  (`ts_aliases`): each `tsconfig*.json` of the directories above the files read by `js_syntax::tsconfig::aliases`, as
  tsc reads it, with its `extends` chain; a configuration a chain names that the batch of the summaries lacks (any but
  a `tsconfig*.json` above the files) is read in one more `cat-file --batch` a level, by its blob when
  `ModuleRoots::file_at` lists it, else by its path at the revision, and a name tried that those directories lack
  (without `.json`) costs nothing; the mode (`branchdeck.symbols`, `SymbolMode`) is `crates/sync-core/src/config_snapshot.rs`.
- `crates/trial-check/src/module_roots.rs`: the nearest directory with a build file (Kotlin `internal`, Rust crates,
  TypeScript packages); the review plan shows accio's modules (`accio modules`), not these (see "accio's modules for
  the module roots of a sync" below).
- `crates/trial-check/src/symbol_dependencies.rs`: the `Order` edges with their evidence (a TypeScript import names the
  files of `ts_targets`: a relative specifier from its directory, any other by `Aliases::candidates` of each
  configuration of the nearest directory with one, the targets of the pattern with the longest prefix, then the
  specifier under `baseUrl`), what a use needs
  (`resolve_use`; a Rust member, static or instance, through its owner type in `resolve_rust`, decision 18, and a method
  call on a typed receiver by `rust_type_is_owner`, decision 32), the entries of a member key and their origins (`member_entries` by `same_entry` and `same_form`,
  `steps_of` and `lineage`, the older forms judged by `older_form` with `Site.older`, those of a function only for a use
  that tells its overloads apart), the keys only present or absent (`KeyState::present`, which follow their files by
  `kept_entries` and `follow_entries`, with `Entry::file` where the parser can't read them), the constructors of a type
  key (`with_constructors`, `Site.constructor`; `takes` for what a use means, `invokes`, `constructor_reaches`,
  `constructors_tell_apart` with `names_only_its_type`, `knows_constructors`, `has_twins` and the constructors that an
  unclean commit drops in `compute_symbol_dependencies`, `oldest_step` for one it finds again, a use through a wildcard
  import by `Evidence::StarImport`), the functions of the name of a type beside it (`KeyState::present`, which stand in
  for the type in a call the use sees, `sees_function`), the overrides (`resolve_override`, `override_fits`,
  `has_supertypes`, `supertype_resolves`, `scope_may_shadow`, `nested_shadows`), the inherited calls (`inherited`), the
  accessors and the facade of the other JVM language (`accessor_names`, `accessor_fits`, `java_sees`, `boolean_name`,
  `through_facade`, `facade_of`), the receivers (`through_receiver`, `implicit_receiver`, `constructed_otherwise`,
  `of_another_receiver`), the calls (`all_entries`, `calls_tell_apart`, `accepts_call`, `fits_literal`,
  `inherits_unseen`, `import_decides`), the plain imports of Kotlin and Java that the range adds (`jvm_imports.rs`,
  a child module, `JvmImports::follow` and `JvmImports::resolve`, decision 30), the paths of a static member (`static_paths`), the same-file rule
  (`names_another_type`, `on_unknown_receiver`, `on_unknown_expression`, `private_scope`, and `of_baseline` with `means_its_type` for a key of
  the baseline; `receivers` and `imports_of_function` with `is_default_function` for both), the removals that need the
  removal of the uses (`NamedUses`: the files whose side before uses the name and those uses with their qualifiers,
  read once for each name), the entities each commit changes.
- `crates/trial-check/src/dangling_references.rs`: `SyntaxMemo` and the subtraction; the name of an `override` member
  and a call on an expression of a function without a receiver are no use (`on_syntax`); the Rust scope of decision 16
  (`Search::names_it`, `Search::reached`, `RustScope`, `rust_scope`, `path_head`) and `DeclaredIn`; `DanglingKind`, and `TreeSearch`, which runs the declaration searches on the same
  `diff-tree` and `cat-file` (`branch_file`, the summaries of the commits' blobs before `SyntaxMemo`, `fixed_by`).
- `crates/trial-check/src/word_index.rs`: which of the searched names each file has. Every text is scanned once for all
  names (`WordIndex::in_text`), a file whose summary the commits have is told by its names (`in_summary`), and a search
  reads only the files with its name (`Places`), of the branch's tree and of the baseline. In idea-1 (212 commits, 16
  branches, 5 352 blobs, 2026-12-25) each search looked through every text and each removal read every older use again:
  `landing_needs` took 33 s with nothing to read from git, 12 to 13 s with the index and `NamedUses`, the same answer
  to the byte.
- `crates/trial-check/src/declaration_checks.rs`, a child module of `symbol_dependencies` (decision 15):
  `searches_of` (the declarations on the changed lines of a branch's commits, `changed_form`, `constructor_forms`,
  `push_duplicates`), `DeclarationSearch::in_tree`, `uses` (`resolved`, `fit` with `header_fit`, `calls`),
  `removes_use` and `needs_new_form` for `fixed_by` and `mutual`; `TreeSearch::written_lines` of
  `dangling_references.rs` for the uses the branch wrote; `psi-syntax:crates/code-symbols`: `Walk::header` of each walk (of
  Rust by its node's tokens, of TypeScript by the tokens of the parse), and `Reference::coroutine` by `Walk::coroutine` and `COROUTINE_BUILDERS`
  of `kotlin/summary.rs`.
- `crates/trial-check/src/dependencies.rs`: `with_symbols` merges the edges into the line dependencies (`Dependency::lines`,
  `symbols`) for `brd commits`.
- `crates/trial-check/src/check.rs`: `CheckSession::symbol_graph`, read once per session with `on`, for the conflict fix
  (`dependents_in`, `movable`), `missing_declarations` (`crates/trial-check/src/missing_declarations.rs`) and
  `stack_independence` (`Builds.uses`).
- `crates/commit-clustering/src/clustering.rs`: `ClusterInput.symbol_dependencies`, an order of the clusters, never a join;
  `crates/bd-rewrite/src/suggest.rs`: the `symbol_dependency` warning.

## Alternatives Considered

- **SCIP, rust-analyzer, Kythe, scip-java**: exact names. Why not: each needs a build of the user's project (a Gradle
  or Bazel model, minutes to hours on a monorepo) that Branch Deck can't run or wait for.
- **GitHub stack-graphs**: name resolution on tree-sitter. Why not: archived in 2025 and never had Kotlin.
- **sem-core**: entity diffs and an impact graph in Rust. Why not: its API breaks every few releases, and it resolves
  neither Kotlin nor Java imports.
- **Regular expressions per language** (as before): Why not: they can't tell a comment, a string or a local from a use.
- **The entities two commits change as features of P** (the functions and types around their hunks): Why not: in the
  IDF-weighted Jaccard of `brd suggest` a shared function adds 0.1–0.2 to P, short of the threshold, and commits of
  one function already share its file. `brd commits --symbol-stats` still counts the pairs (`entity_pairs`).
- **accio's modules for the module roots of a sync** (`accio modules --no-build --ref <tree> --paths-from -`, which the
  review plan reads its modules from since 2026-11-14): the roots, crates and packages of `FileCtx::module_root` and
  `crate_root` (`symbol_dependencies.rs`) from the index instead of the walk of `module_roots`. Why not: a sync checks
  a new tree after every rewrite (HEAD, a trial), and the first query at a tree costs seconds where the walk costs a
  `cat-file` of tens of milliseconds and an unchanged sync of idea-1 0.45 s in all ([Measurements](#measurements),
  2026-11-14). The trial-check keeps its walk.

  Measured 2026-11-14 on idea-1 (read only, its index at 555666a1e5, the installed accio 0.29.0, load average 30–35):
  the source files of the 50 commits before a commit of the first-parent chain at a distance from the index's commit,
  three runs of `accio modules` one after another, then one `cat-file --batch` of the trees above the same files (what
  `ModuleRoots::read` runs):

  | Distance | Paths | accio first / second / third | `cat-file` of the trees |
  |---|---|---|---|
  | 0 (the index's commit) | 266 | 1.68 / 0.50 / 0.34 s | 0.22 s |
  | 1 | 267 | 0.40 / 0.34 / 0.67 s | 1.26 s (cold pack) |
  | 4 | 246 | 3.22 / 0.74 / 0.90 s | 1.34 s (cold pack) |
  | 14 | 155 | 3.49 / 0.67 / 0.77 s | 1.12 s (cold pack) |
  | 29 | 152 | 4.97 / 0.97 / 1.72 s | 1.85 s (cold pack) |
  | 59 | 95 | 3.24 / 0.31 / 0.32 s | 0.05 s |
  | 99 | 226 | 4.11 / 0.56 / 0.53 s | 0.10 s |
  | 199 | 437 | 3.82 / 0.32 / 0.32 s | 0.08 s |
  | 299 | 208 | 3.75 / 0.60 / 0.67 s | 0.16 s |
  | 699 | 318 | 5.92 / 0.37 / 2.90 s | 0.30 s |

  The first query at a tree, the one a sync after a rewrite asks, takes 1.7–5.9 s (0.4 s one commit from a tree asked
  before), a warm one 0.3–0.9 s with outliers to 2.9 s under the load; the walk 0.05–0.3 s warm. accio answers more
  roots than the walk (a `go.mod`, a `pyproject.toml`; none of the test data of a JPS module since
  JetBrains/accio#782), which a sync would not need: Kotlin's `internal`, a Rust crate and a TypeScript package end
  where the walk says.

  Measured again the same day with the accio of answers `modules` 1, `moves` 2 (built from JetBrains/accio main with
  the `final` renames, the proven `references --at` and the tsconfig paths), at trees no query had asked, load average
  46–49:

  | Distance | Paths | accio first / second / third | `cat-file` of the trees |
  |---|---|---|---|
  | 2 | 261 | 10.71 / 0.42 / 0.44 s | 0.45 s |
  | 9 | 203 | 2.48 / 0.87 / 0.69 s | 1.40 s (cold pack) |
  | 44 | 98 | 4.31 / 0.52 / 0.35 s | 0.06 s |
  | 149 | 104 | 3.37 / 0.53 / 0.32 s | 0.06 s |
  | 449 | 76 | 5.73 / 0.94 / 0.64 s | 0.26 s |

  The first query at a new tree took 2.5–10.7 s, a warm one 0.3–0.9 s: still seconds where a sync has the 0.45 s of
  an unchanged sync in all, so the trial-check keeps its walk.
- **More checks of a branch's tree beside those of decision 15** (`unimplemented_member`, `non_exhaustive_when`):
  the branch's tree has a class that doesn't override an abstract member of its one supertype while HEAD does, or a
  `when` over an enum without `else` that lacks a branch HEAD has for an entry the tree declares. The oracle is the
  dangling check's: HEAD builds, the branch's tree is compared with HEAD, and `brd suggest` repairs it with the same
  edge.
  Why not now: on `86be3572..7dfac19d` 13 commits add 50 abstract members and 8 commits add 15 enum entries; on the
  real pair `f0596b09` 4 commits add 5 members and 4 commits add 7 entries. Every override and every `when` branch
  is in the commit of its member or entry, so neither check fires on a branch of the current grouping or of the
  plan of `brd suggest`.

## Measurements

Round 1, 2026-10-17, release build, a machine at a load average of 30–60 (wall times are noisy; the CPU times agree):

| Range | Commits | Blobs (MiB) | Read cold / warm | Parse | Graph | Edges by lines / symbols / both / symbols only |
|---|---|---|---|---|---|---|
| IntelliJ checkout, the IJAI air work | 225 | 2647 (52.6: Kotlin 1827, Rust 629, TS 169, Java 22) | 4.8 s / 0.15–0.29 s | 0.64 s | 0.56–0.61 s | 891 / 738 / 454 / 284 |
| branch-deck, its last 200 commits | 200 | 3453 (33.8: Rust 1261, TS 2183) | 1.06 s / 0.37 s | 0.41 s | 0.69 s | 1286 / 654 / 529 / 125 |

- No file of either range is degraded or cut by the budget; 45 error bytes in one Kotlin file of branch-deck.
- The symbols-only edges of the IntelliJ range by evidence: same file 177, removal after the removal of the uses 38,
  import 48, qualified 11, type of the same package and module 10. A read of the sample found each a real compile
  dependency: an import of what the older commit adds, a registry line that names an object the older commit declares
  in the same file, a removal of `AirJourneySuites` after the commits that moved the suites off it.
- Peak memory: `brd commits --brief` alone takes 530 MB on the IntelliJ checkout (the mapped object cache); the scan adds
  about 160 MB cold and nothing warm.
- The dangling-reference check on the IntelliJ range at 7dfac19d: by the lines 6 confirmed references (`ControlOwner`
  four times behind a `pub(crate) use`, `scenarios` in a KDoc, the local `turnId`) and two inverted stacks without a
  fix; with the subtraction none, and no other reference changed. The current IntelliJ grouping (28 branches) and
  branch-deck's 200 commits: the same references either way.
- Precision of the edges by symbols only (the IntelliJ range at 7dfac19d, 246 without the removals): for 101 the name
  occurs nowhere in the scope before the commit that adds it (`git grep -w` at its parent), so the use can mean only
  that declaration; a read of 40 of the other 145 (the name occurs in a `BUILD.bazel`, an `.iml`, another crate's
  file, or is an import whose path names the adding module) found no false one either: 141 of 141, a Wilson lower
  bound of 0.97. No compiler checked them.
- Round 2, `brd suggest` on the same range: with the symbols on and off the same plan, `check.ok`, no repair round;
  the edges by symbols are all satisfied by the stacks the lines already make. Warm, the symbols add 0.5–0.7 s of
  CPU (+20–28 %).
- Binary: the four grammars add 9.4 MiB to the app (Kotlin 6.2, TSX 2.0, Rust 1.6, Java 0.9; the app is 24.3 MB, was
  15.0); the user accepted it.
- Round 3, 2026-10-17–18, release build, one bullet per step: the entries of a key and the `override` evidence
  (decisions 7 and 8), the call shapes, the forms and the constructors (decisions 9, 10 and 11):
  - The repro of the IJAI-9012 failure: an override of a new overload, of a new name, through an import and in the same
    file each make exactly one edge by symbols; a call of an overload added in the same file was still none in this
    build, before calls carried their arguments (decision 9 now links it). On the kept
    override-overload case `brd check` is `ok` with one `missing_declarations` (`buttons`, evidence `override`, the
    override of the new `paneId` overload); `brd suggest` stacks XYZ-2 on ABC-1 (then with `branchdeck.stacks true`;
    stacked branches are always on since), and the check of that plan is `ok`.
  - The IntelliJ range at 1d7255a6 (60 commits on 596ffa8e): 0 edges by symbols, as before; the file-overlap edges, the
    `brd commits` and `--brief` output, `brd check` (`ok`, 16 branches, no `missing_declarations`, no dangling
    reference) and the `brd suggest` plan are the same as the old build's. The range has no edge by symbols to compare,
    so it says little about precision.
  - Of its overrides 120 (reference, entry) pairs reach `resolve_override`, 9 distinct references pass the kind, the
    overridability and the reach; one is skipped for its class of 5 supertypes. A read of each found its missing edge right:
    the member is of the baseline or of the overriding commit (`getButtonManager` of `ToolWindowUnregisterTest`, after
    the user's fixup, overrides only the overload of the baseline: the precision the fix needs, on the real case); the
    skip loses nothing.
  - The changed `extractor_version` invalidates the cached summaries: the first run parses all 429 again (0.62 s read,
    0.61 s parse, on a heavily loaded machine); warm 429 cached, graph 11–14 ms (was 90); entities 937 and pairs 19
    unchanged.
  - The IntelliJ range 86be3572..7dfac19d (217 commits, the air work of round 1), without the cache (the extractor
    versions differ), against brd 0.17.0; each new and each lost link (from, to, name, file of the use) read in the
    commits. With the override entries (decision 8): 3601 links by symbols (was 3604), 728 edges by symbols (445 both,
    283 symbols only; was 732: 448, 284). The 60 new links are all right: 45 `override`, among them
    `getButtonManager(paneId)` of IJAI-9012 on IJPL-900006, the one new symbols-only edge and the failure of
    2026-10-17; 14 top-level names that several files of a package or module declare, of which a key held one site,
    the last file's (a Rust key has no crate name, so `testing::run_stream` of one crate hid another's); one
    `LaneIdentity::new` that `names_another_type` tells from the file's `Stream::new`. Of the 63 lost, 45 were false:
    31 a name its own commit declares too (a split, a rename, a move), which the rule before dropped and linked to
    another member of the file, and 14 by `names_another_type` (`Vec::new`, `Box::new` to the file's `fn new`;
    `Script::default()`, which removes the two false symbols-only edges of `default`). 18 were right, each in an edge
    that keeps 2–40 other links: a module or function of another commit beside a field or method of the name that its
    own commit adds (`registry::start`, `use super::services::codex`).
  - The same range with the call shapes (decision 9, 2026-10-17): 3596 links, 729 edges (446 both, 283 symbols only).
    Against 0.17.0 the same 60 new links; against the build before 4 more, all right: `lane`, `codex` and `call` (a bare
    name outside the type of a member its own commit adds is no use of it) and `agents`, a removal after the removal of
    `document.agents`, which the read above judged false. Lost against the build before 9, all false: 7 calls whose own
    commit changes the signature of a private function and calls the new form, which the arguments tell from the older
    commit's (`runProgram`, `executeAuthored`), and 2 `findings.run(…)` of a type of their own commit. Against 0.17.0 53
    of the 68 lost were false; the 15 right ones are each in an edge that keeps 6–40 other links. The edges against
    0.17.0: one right symbols-only edge more, the two false ones fewer, 3 by lines only instead of both (their lost
    links false), 1 both instead of lines; the same `units`. New links right: 60 of 60, and 4 of 4.
  - `brd check` on that range is byte for byte the same in all three builds (today's `refs/branch-deck/*` break the
    grouping of the clone: 16 conflicts, 15 blocked, IJAI-9012 among them, so no `missing_declarations` is reached).
    `brd suggest` differs from 0.17.0's in one place, the same in both builds: `air-lane-document` stacks on
    IJPL-900006 ("because a branch above needs both"), by the right edge of IJAI-9012, though the whole stack now
    waits on a platform branch for one test commit; `check.ok`. At a low load the three builds take the same time:
    about 1.4 s wall, 130 ms read, 350–380 ms parse, 410–460 ms graph.
  - With the call shapes each of the five repro cases makes exactly one edge by symbols: the call of an overload added
    in the same file links with `same_file`, and `brd check` reports it as the override case. On the real pair (the
    IntelliJ checkout at f0596b09) `brd check` names IJAI-9012's `getButtonManager` (evidence `override`, declared in
    IJPL-900006), the one edge by symbols of 18 in `brd commits --brief`; both outputs byte for byte those of the build
    before.
  - The same range with the forms (decision 10, 2026-10-18): the links, 3596, and the edges, 1143 (729 by symbols: 446
    both, 283 symbols only), are byte for byte those of the call shapes, so no new or lost link to read. Of the steps of
    its entries 12 keep their identity and change their form (the reach 6, parameter names 3, `open` 3, no default or
    vararg), besides 56 that replace one entry by one of other parameters (the call shapes' path); every use of the 12
    is in the commit that makes the change, in the same file, or through a typed receiver, so the range has no use
    across commits that only the new form accepts, and no new edge is what it should give. `brd check` (7 ok, 16
    conflicts, 15 blocked) and `brd suggest` (35 clusters, `check.ok`, no repair round) are byte for byte the same; the
    five repro cases make one edge by symbols each, and on the real pair `brd check` names the same `getButtonManager`.
    At a load average of 27–31, without the cache, interleaved with the build before (the minimum of 6 runs): 688 ms
    read, 412 ms parse, 523 ms graph, against 678, 376 and 488; the graph about 7 % slower, within the noise.
  - The same range with the constructors (decision 11, 2026-10-18): 3574 links, 3564 by (from, to, name, file of the
    use) (the forms 3586, 0.17.0 3595); 1150 edges (were 1143), 735 by symbols: 445 both, 290 symbols only (were 729:
    446, 283). Of the entries 473 constructors get a step: 365 of 361 new types, 108 of 91 types of the baseline, of
    which 104 replace one constructor by another and 4 keep their identity and change their form (3 by the reach of
    the type), none added beside the old ones; only two take new links across commits. The 38 new links are all right:
    37 `AirAuthoredScope(bridges, request, flagKeys = …, agentKeys = …, stepBudgetMs = …)` on e20b1f88, which adds
    `agentKeys` (35 in `AirAuthoredBodies.generated.kt`, 2 `runHostJourney` calls), and one
    `AgentHostSettingsApiImpl(publication = …, runtimePolicy = …, …)` on 95e34960, which adds the four parameters of a
    class that had none. They make 7 new symbols-only edges, each right, and turn one edge from both to lines only, as
    its commit now needs e20b1f88, which needs the old target. Of the 60 lost links 36 moved to the later constructor
    step that needs the old target (35 `AirAuthoredScope` from a4bf2a2d to e20b1f88, one `AgentHostSettingsApiImpl`),
    23 need a form or a reach that their own commit adds (new parameters of a constructor it calls, an interface it
    makes public for another module), and one was false: a call of a private function its own commit deletes and
    declares again in another file. Every pair of a lost link keeps its edge, so no order is lost. `brd check` (7 ok,
    16 conflicts, 15 blocked) and `brd suggest` (35 clusters, `check.ok`, no repair round) are byte for byte those of
    the forms; the five repro cases make one edge by symbols each; on the real pair `brd check` and `brd commits
    --brief` are byte for byte the same (in that clone the baseline's `ToolWindowManagerImpl` has `isEdtRequired`
    already). The cache of the summaries grows by 1.3 % (410 KB for 2573); without it 618 ms read, 387 ms parse,
    436 ms graph, parse and graph within the noise of the build before.
  - The final review (2026-10-18): moves keep each entry's origin, a factory or a Kotlin extension needs a visible,
    bare use or one qualified by its receiver's type (decision 3, `on_unknown_receiver`). The same range: 3632 links
    by (from, to, name, file of the use) (154 new and 117 lost against 0.17.0); 737 edges by symbols, 291 symbols
    only. Against the same build without the rule 0 new and 15 lost links (same file 11, removal after the removal of the uses
    4). Two were false, the two `openGlobalPrompt` links to 3975ae73, calls on a value that the baseline member
    `AirComposerInIdeDriver.openGlobalPrompt` takes: one false symbols-only edge goes, the other edge keeps
    `awaitMakeDefault` and other links. The 13 others were right, each read at its use and declaration, with no member
    of the name on the receiver's type: 9 calls on a local, a lambda parameter or an expression (`toEnumOrNull`,
    `writeLaunch`, `withLegacyValues`), 4 removals after removed uses on a local (`activateNativeSessionWindow`,
    `changeCounter`). Each of their pairs keeps its edge; one turns from both to lines only. The 6 callable
    references qualified by the extension's receiver type (`AirAcpAgentFixture::toInstall`,
    `SettingsState::withLegacyValues`) stay. New links against 0.17.0 right: 154 of 154 (37 `AirAuthoredScope` with
    `agentKeys =` on e20b1f88, the `AgentHostSettingsApiImpl` call on 95e34960, 116 judged in the steps above). The
    rule trades 13 right links for 2 false ones and no right edge; suppressing a call on a value only when a member of
    the name is known would keep the 13, but only for members of files the range changes. `brd check` and
    `brd suggest` are byte for byte those of the constructors, `--brief` differs only in the two edges; the five repro
    cases make one edge by symbols each; on the real pair `brd check` names the same `getButtonManager`, and on the
    clone `brd commits`, `--brief`, `brd check` and `brd suggest` are byte for byte the baseline's.
- Round 4, 2026-10-18, one bullet per step, each step's release build against the build before it:
  - The checks of a branch's tree (see Alternatives Considered): a throwaway tree-sitter scan of both sides of 1411
    Kotlin and Java file changes on `86be3572..7dfac19d` and 188 on the real pair found 0 overrides and 0 `when`
    branches outside the commit of their member or entry, and no `is` branch of the 23 new sealed subtypes is outside
    its commit either.
  - The members of a companion through the class around it, Java's `INSTANCE` and `@JvmStatic` (decision 3,
    `static_paths`): the IntelliJ range 86be3572..7dfac19d has 3647 links by (from, to, name, file of the use), 15 new
    and none lost; the edges are the same, 1151 (737 by symbols, 291 symbols only). Each new link was read at its use
    and its declaration, and each is right: a Kotlin call of a member of a companion through its class, imported or of
    the same package, which the commit adds: `getInstance` 8 (`AgentHostSettingsApi` on 34a34ec6,
    `AirAcpControlService` on 40744a15, `AirUiTraceAttachmentQueue` on 0a763208), `file` 2 (`AcpControlLaunchFile`,
    `AirLaneServicesFile`), the `const val WHEEL_INTERVAL_MS`, and `AirComposerAcpLaunch.complete` 4, whose commit
    1c4c867a moves the class to the package the uses import. Each is in an edge the import of its class already
    makes, so `brd commits --brief`, `brd check` and `brd suggest` are byte for byte those of the build before. The range
    adds no Java use of a companion or an `INSTANCE`. The five repro cases make one edge by symbols each; on the real
    pair `brd check` names the same `getButtonManager`, byte for byte. At a load average of 35–43, with the object
    cache off on that machine (no System V semaphore set was left, a leak a023d008 fixes), so both builds parse all
    2573 blobs, the minimum of 4 interleaved runs is 317 ms read, 612 ms parse, 1372 ms graph, against 156, 597 and
    1990: within the noise. The review's fixes (a top-level object names a function for Java only when it is
    `@JvmStatic`, Kotlin names no type nested in a companion by the class around it, `@JvmStatic()`) change no link,
    edge or output of the range.
  - `this(…)` and `super(…)` as calls of a constructor (decision 11), against the build of the step before: the range
    adds 11 Kotlin `: this(…)` delegations, no Kotlin `super(…)` and no Java one. 3648 links, one new and none lost;
    the edges are the same. The new one is right by the lineage of decision 7: `this(coroutineScope, source,
    legacyInput)` in `AgentHostSettingsStateImpl`, whose own commit 0997e182 adds `legacyInput` to the primary
    constructor that 95e34960 gave `firstPullRetryDelay`, links to 95e34960, in the edge the lines of that file
    already make. `brd commits --brief`, `brd check` and `brd suggest` are byte for byte those of the build before; the
    five repro cases make one edge by symbols each, and on the real pair `brd check` names the same
    `getButtonManager`. At a load average of 38–57 the wall times say nothing (graph 0.9–10 s for either build); the
    CPU of `brd commits --brief` is 7.5–8.0 s, against 7.3–7.6 s, both parsing all 2573 blobs.
  - A call in a subclass of a member its one supertype has (decision 12, `inherited`), against the build before: no new
    link and none lost, and `brd commits --brief`, `brd check` and `brd suggest` are byte for byte the same, as on the real
    pair. A probe of the rule on the range: the bare calls of an instance function the range adds or changes, not
    enclosed and in another file than the function, make 3190 (use, key) pairs in 166 files; in 71 files the file
    declares the name and in 15 an import may bring it, and every other one is in an extension function (80 files:
    `step`, `scenario` and `call` of `AirAuthoredScope` in the generated bodies, a receiver's member, which decision 12
    doesn't link) or at the top level. No call in a class reaches the supertype, so the range has nothing for the rule
    to link. The five repro cases make one edge by symbols each. The review's fixes (no edge for a member of a type with
    supertypes in Kotlin either, the receivers further out in Java too, no member extension, a nested type of the name
    before an import), measured after the receivers of decision 13, change no link, edge or output of the range.
  - The receivers of a type (decision 13, `receiver`), against the build before: the range has 4015 links, 379 new and
    12 lost; 1165 edges, 755 by symbols and 305 symbols only (were 1151, 737, 291), 14 new edges, all symbols only, and
    4 lines-only edges now both. Every link of the 18 new or changed edges was read (19), and a random sample of 76 of
    the 360 other new links: all right, 95 of 95, a Wilson lower bound of 0.95 for the sample. They are calls on a
    parameter, a constructed local or a property of their type (`prompt.setDraft(…)` on an `AirComposerInIdeDriver`
    parameter, `scope.metric(…)` on a property `scope: AirAuthoredScope`, `migration.awaitMigrated()` on a
    `LegacySettingsMigration`), bare calls in the extension functions of the generated bodies (`step`, `call`, `note`,
    `agent` of `AirAuthoredScope`, `assertAndCapture` of `AirDynamicSession`), and removals after the removal of uses on
    such receivers (`scope.step` of `AirJourneyScope`, which 3fbb6f08 removes). The 12 lost were false: same-file uses
    on a receiver of another type (`ledger.own(…)` on an `AcpOwnershipLedger` beside the file's own `own`,
    `identity.threadId` beside a `SessionHandle.threadId`), 8 of them now linked to the right declaration
    (`of_another_receiver`). The first build linked `chat.send(claim, key, text)` to the member `send(text: String, …)`
    of `AirAgentChatInIdeDriver`, which the arguments seemed to fit, while an extension
    `AirAgentChatInIdeDriver.send(session, key, text)` of the package takes the call; such links are none now
    (`sees_extension`), which took 5 links and 3 symbols-only edges. `brd check` and `brd suggest` are byte for byte those
    of the build before, as is `brd check` on the real pair; the five repro cases make one edge by symbols each. At a
    load average of 105–115 the CPU of `brd commits --brief` is 8.7 s against 8.4 s, both parsing all 2573 blobs. The
    review's fixes (no property behind an extension receiver, a primary-constructor parameter only in initializers, no
    destructured type, `in` no cast, a constructed type only for the factory rule, a call no key entry accepts, a
    same-file subtype) change no link, edge or output of the range.
  - The checks of a branch's tree by the summaries (decision 15), against master: on the real case (idea-1 at 1b037aff,
    33 commits, IJAI-9018 not stacked on IJAI-9016) `brd check` reports the one `changed_declaration` `cleanup` at
    `AcpJourneyLifecycleTest.kt:199`, `removed_by` c372cb86, `fixed_by` aa0fb473, and nothing else, where master says
    ok; `brd suggest` stacks IJAI-9018 on IJAI-9016 (`IJAI-9016/IJAI-9018`) with `check.ok`. On `86be3572..7dfac19d`
    `brd check` of the current grouping, of it with every branch unstacked, and of the plan of `brd suggest` (37
    branches built) report nothing new, and the plan of `brd suggest` is the master's; on the real pair `f0596b09` `brd
    check` is byte for byte the master's. The first build reported 4 false duplicates in air-lane-document: a
    declaration added in a file that another branch deletes later (`userModeDefaults`, `AirLaneJourneySuiteDocument`),
    which the tree declares once; a duplicate needs two declarations now. The CPU of `brd suggest` on the range was +5–6
    s (10.5 → 16 s) until the searches took the declarations on the changed lines only, looked uses up by name
    (`references_to`), read the summaries of the commits' blobs before parsing a tree's, and read a blob only where its
    summary names a search (or is unknown) and, for a duplicate, in its module; then 10.3–11.0 s against 10.4–10.9 s,
    and `brd check` 9.3–10.2 s against 8.9–9.1 s, at a load average of 40–60. The processes are the same: the searches
    run on the `diff-tree` and the `cat-file` of the check. The review's fixes (a proven `changed` only where the
    summary sees the break, else `possible`; `Reference::coroutine`; the types of the parameters; a removed overload
    judged by those left; the keys, not the names, of what the tree adds; a removed member's use that the file imports
    otherwise is none; the lines of the branch's hunks; the summaries shared with the sessions of a rewrite; the added
    keys once per commit) keep the real case a proven `cleanup` with `fixed_by` aa0fb473 (both uses at lines 199 and 216
    are outside a coroutine, 199 in the lambda of `assertThrows`, which makes it unknown) and the stack of `brd
    suggest`; the range and the pair report nothing new and plan as master. The keys first made `dynamicAgentOptions` of
    `AcpDynamicFakeAgentUiTest.kt` a false removed member of IJAI-9010 in the plan of `brd suggest`: eaf5d15d moves a
    member extension to the top level of another file and imports it there, which the rule of imports now answers. `brd
    suggest` 10.5–12.1 s CPU against 10.0–11.5 s, `brd check` 9.2–10.4 s against 8.8–9.8 s (load average 27–37, the
    object cache off, so every run parses all 2573 blobs; the coroutine context costs 40 ms of that parse).
  - The accessors and the facade (decision 14, `facade`), against the build before: no link, edge or output changes, as
    on the real pair, and the five repro cases make one edge by symbols each. The range adds 249 lines of Java, two of
    them a call of an accessor or a facade: `variable.getKey()` of a `Map.Entry` and
    `PluginInfoDetectorKt.getPluginInfoByDescriptor(plugin)`, a top-level function of a file the range doesn't change,
    so neither has a declaration of the range to mean. The review's fixes (no Java use of a `@JvmName` or
    `@JvmSynthetic` declaration, no `getIsReady()`, a setter only of a `var` with a visible setter, no accessor of an
    `internal` member, a Java field read only of `@JvmField` and `lateinit`, the checks of a getter for a direct call,
    `_` before a digit and no facade of a script) change no link, edge or output of the range.

- The two readers of Rust and TypeScript against each other (`examples/accio_facts.rs`, 2026-11-07, the 2 041 `.rs` and
  `.ts` files of branch-deck, 189 466 facts: 85 043 of the summaries, 16 320 local probes, 6 129 symbols of accio with
  the review's answer at each, 21 982 reference queries and 53 862 references). The name a jump lands on is at the
  same place in both for every symbol of the index but one: `impl IntoApiError for &str`
  (`crates/app-api/src/api_error.rs:90`), which accio indexes as a symbol named `str` while inside the review `str`
  there is a primitive type, a keyword of the grammar, and no reference at all — two questions, not two readings.
  The column of the name the two sides answer (`declaration-column-diff`: the column of accio against the columns the
  summary writes for that name on that line) differs for one symbol of the 6 129, and again because the two sides
  declare different things: `line?: { side: number; line: number }` (`src/lib/diff/layout.ts:78`) has a symbol of the
  inner property in the index, which the summary of the review writes no declaration of. So the parsers agree on
  where names are; what differs is what the two sides make of the same declaration:
  - the kind word of a Rust method in an `impl` is `function` (nine words inside) and `method` (`HitKind`,
    twenty-nine, outside). Since 2026-11-07 one list of nine words (`SymbolGroup`, accio's `group`) filters a
    candidate on both sides, and the word of the index is read where it answers one; the text of `kind` keeps the
    language's own word, which an agent reads. Since 2026-11-08 the review keeps no copy of accio's fold of its kinds
    (`SymbolGroup::of_kind` is gone): a hit of an accio older than the word is kept, not judged.
  - the column inside used to be the first occurrence of the word on the line (`column_of`), so
    `#[doc(alias = "needle")] pub fn needle(…)` jumped into the attribute inside the review and onto the method's name
    outside. Since 2026-11-07 a summary carries the column its parser read (`Declaration::name_column`), the one the
    walk counts from the offset of the name node, and both sides answer the same place.

  Both are tests that need no accio, as is the TypeScript overload, whose signatures and implementation the review
  answers one by one.

  [@test] ../../crates/file-diffs/src/declarations_test.rs (`finds_the_rust_impl_method_at_one_column_inside_and_outside_the_review`)
  [@test] ../../crates/file-diffs/src/declarations_test.rs (`returns_the_typescript_overload_signatures_and_implementation`)

- The declarations of the two readers of Rust and TypeScript, whole (`examples/accio_facts.rs`, 2026-11-08, the 2 364
  `.rs`, `.ts`, `.tsx`, `.mjs` and `.js` files of branch-deck: every declaration `accio parse` reads of a file set
  against the summary's by name and line). Of the 67 744 declarations of accio's extractor 55 073 meet one of the
  summary, and no pair ends on another line (`end-line-diff` 0). Their kinds meet as one fold: a field and a property
  are `Value`, a method is `Function` with its member kind, an `interface`, `struct`, `enum` and `trait` are `Type`,
  a TypeScript `const` is a `Constant` or a `Value` by its name. The rest (`declaration-set-diff` 12 799) are what the
  two sides model apart, not where they read a name:
  - accio declares what a test framework runs (`describe` a namespace, `it` a function named by its title) and the
    locals of those callbacks (4 493 variables, 2 525 functions, 569 namespaces), the members of an object literal and
    of an inline type (2 377 fields, 1 064 methods) and a constructor (a method); a summary keeps no such declaration;
  - accio declares a Rust `impl` (1 414) and the `const` of a function body (61), which a summary reads as the holder
    of its members and as a local;
  - a summary declares what a TypeScript destructuring binds at the top level (`const { a, b } = vi.hoisted(…)`), a
    parameter property of a constructor (`private readonly texts`) and a quoted member (`"data-testid"`), 113 values
    in all, and of Rust an associated type without a value (`type Args: Send;`), the items of `lazy_static!` and the
    variants of an enum in an item macro (decision 17), 14 in all; the extractor of accio declares none of them.

  This was the reference the move of Rust and TypeScript onto the parsers of accio was judged by
  ([#198](https://github.com/develar/branch-deck/issues/198), decisions 26 and 27): a moved declaration either joins a
  pair or is one of these classes.
- The same comparison after the move, on the IntelliJ monorepo (`examples/accio_facts.rs --parse-only`, 2026-11-09,
  the 75 748 `.rs`, `.ts`, `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`, `.mjs` and `.cjs` files of a snapshot of
  `~/projects/idea-1`, the summary of tree-sitter against that of rust-analyzer and oxc): of the 1 597 355
  declarations of accio's extractor 657 860 met one of the summary before and 662 860 after, the declarations only one
  side has went from 972 184 to 954 964 and the pairs that end on other lines from 1 904 to 104. Of the 5 774
  differences the move added, 4 728 are a constructor signature of a `.d.ts` (`constructor(x: T);`), which accio
  declares as a method and a summary never declares (a constructor is one of its class's), where tree-sitter's walk
  had declared one without a body; the others are the classes above (a parameter property, a quoted member), a
  function nested in a function of the TypeScript compiler's own sources (`module ts { … createTypeChecker(…) {
  function addDiagnostic … } }`), which tree-sitter's walk had read at the top level and is a local now, and the enum
  members of 87 files whose fatal parse the two walks read otherwise after the same recovery. The two oracles of the
  readers' moves are in decisions 26 and 27.
  [@test] psi-syntax:crates/code-symbols/src/navigate_test.rs (`finds_the_rust_impl_method_name_before_its_same_named_parameter_and_body_use`)
  [@test] psi-syntax:crates/code-symbols/src/navigate_test.rs (`finds_each_typescript_overload_signature_and_implementation_at_its_name`)

### The gate

| Measure | Threshold | Measured |
|---|---|---|
| Precision of the edges by symbols only | ≥ 0.95 | 141 / 141 (by `git grep` and reading, no compiler) |
| `brd suggest` plan with them | not worse | the same plan, `check.ok`, no repair round |
| Degraded Kotlin files | ≤ 3 % | 0 of 1827 |
| Symbol phase, warm | ≤ 0.3 s | 0.15 s read + 0.5 s graph |
| `brd suggest` slowdown, warm | ≤ 25 % | +20–28 % CPU |
| Peak memory | ≤ +250 MB | +160 MB cold, nothing warm |
| Binary | accepted by the user | +9.4 MiB |

The two times miss their thresholds, and the measured range gains nothing in `brd suggest`; the user chose `on` as the
default anyway (2026-10-17): the precision holds, no plan got worse, and the cost is a fraction of a second warm. `on`
adds the conflict fix by the edges, `missing_declarations` of `brd check`, the `symbol_dependency` warnings and the
stacking of `brd suggest`, and the uses the Safe Push popover warns of before the unstack of a stacked branch.
`git config branchdeck.symbols report` keeps only what decides nothing (`brd commits` names the edges, the
dangling-reference check subtracts by the trees); `off` reads no summary.

A missing declaration first only reported (`brd check`, outside `ok`: names, not a compiler). Two robots failed on one
anyway: an override of another branch's overload (2026-10-17), and `lane-run`, which used `StillEncoding`, `Stills` and
`Manifest.stills` of `stills-codec` while `brd check` named `Stills` and said `ok` (2026-10-21). The precision of the
edges (141 of 141) is the precision of a refusal, so since 2026-10-21 a missing declaration fails `brd check` (result
`missing_declaration`) and refuses the start of a Safe Push, in `brd` and in the app (the landing gate,
[Git Operations](git-operations.md#landing-gate)), and the user overrides it for a false alarm (`--allow-missing`, Start
Anyway). The gate is a blocker of the plan of the start (`Reason::LandingRefused`, `domain_policy::land::decide`),
which the run of the start (`operations::land_execute`) refuses before its first effect; `--allow-missing`,
`--allow-dangling` and Start Anyway are allowances of the intent, so the plan lifts it, never the run.

A refusal at the press came too late on 2026-10-22: the robot of `stills-codec` ran, the user started
`ui-perf-nightly` (built on `lane-run`) beside it, and nothing on the row had said that `lane-run` needs
`stills-codec`. So the gate has a second consumer: the landing needs, a fact the session of the repository computes
through its host after a sync ([Git Operations](git-operations.md#session-facts)), run the same rule for every
branch, from one trial check and one symbol graph of the check session, and the row says "Needs stills-codec" with the restack
before any press ([Next Step](../../openspec/specs/branch/next-step/spec.md#what-the-safe-push-needs)); `brd status` lists them
(`landing_needs`). The edges are the same, so the precision is: a false alarm shows on the row too, and the popover
starts anyway.

## References

- [Git Operations](git-operations.md): "Symbol summaries", "Dangling references (check)"
- [Symbol Dependencies spec](../../openspec/specs/commit/symbol-dependencies/spec.md)
