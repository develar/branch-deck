# Change Review

**Status:** Experimental
**Updated:** 2026-11-11
**Tags:** [review, review-plan, units, concerns, agents]

The vision of how Branch Deck reviews a change, what landed, what failed and what is next. The contracts are the
specs ([Review Plan](../../openspec/specs/branch/review-plan/spec.md), [Review Units](../../openspec/specs/branch/review-units/spec.md));
this document keeps the direction, the progress ledger and the rounds of polish, so that a later round, or another
team building a review, starts from what was learned.

## Problem

The work of one local branch lands in master in pieces ([Landing](landing.md)), and more and more of it is written by
agents: a branch gets a round of commits, the reviewer reads them, the agent lands another round. A review that lists
files in tree order with a diff each throws away what the tool knows. A file with one real change and one change of
imports is read whole. A change of a body of a public function is no line of anything. An edit that 30 files repeat
is read 30 times. One task, such as dropping a server from six configs in five directories, is scattered across the
tree. After each round the whole branch is read again.

The market (2026-10) mostly adds AI reviewer bots that comment on a pull request (CodeRabbit, Greptile, Graphite
Diamond, Copilot review, Cursor Bugbot). The presentation layer is barely touched: CodeRabbit's semantic view groups
moves and token edits, Amp's review panel adds an AI tour of the files, VS Code keeps a list of files with Keep/Undo.
Nobody ships an order by real symbol dependencies, a summary of the changed forms of the API, an interdiff of agent
rounds on a local branch, or folding with a correctness guarantee.

## Vision

A review is the story of a change, not a list of files:

0. **The shape comes first, then the story in the words of its author.** A developer who opens a change asks what it
   is, what shape it has (the modules it adds and changes, how large each part is, how it plugs into the platform),
   what changes for its user, why, how, whether it is proven, what can break and what is noise, in this order. The map
   answers the first questions on one screen (decision 18); the story the rest. The review is one document: an
   overview (the brief: the issue, the rules of the specs and the docs the change adds; the contents of the steps;
   what can break) and then the steps of the change, each opening above its diffs with the body of its commit, the units that carry it and the tests that reach its code; the files are an index, never the
   spine ([Review Tour](../../openspec/specs/branch/review-tour/spec.md)). The body is written for it: a lead that says the new
   state, a paragraph per decision, code names in backticks that resolve to the diffs, labels of one vocabulary
   ([The Commit Body a Review Reads](../guide/commit-bodies.md)).
1. **Each change is read once.** The diff is cut into the changes a reviewer reads (units): a changed form of a
   declaration, a changed body, a new or removed declaration, a new or deleted file, one repeated edit over all of its
   files.
2. **What can break is told, and only what can.** The API whose uses the change left outside, with the places that
   use them; a use a change cannot break (a call that still binds the parameters it bound) is no alarm, and a use
   only the name ties is no use and no proof of none.
3. **Noise is folded with its reason, and a fold is never wrong.** Imports, whitespace, declarations that moved
   where their place has no meaning, renames, build entries, generated files fold into one group with a stated
   reason. The budget of false folds is about zero: a fold that hides
   real work is the worst defect of the review.
4. **The changes are grouped into concerns.** The tasks a branch does, each with its files, in an order where a
   declaration comes before its uses: the left side of the window and the right side tell the same story.
5. **A second review shows only what is new.** Mark Reviewed remembers the reviewed pair; after a rewrite, a sync or a
   new round of an agent, the review shows the diff since then.
6. **No switches.** One setting turns the review plan on, and whoever turns it on gets the finished review at once.
   No "Order: Tree / Dependencies", no modes to learn: the product decides how the review looks.
7. **Measured, not guessed.** Every rule is printed by `brd review-plan` as JSON and measured on real ranges before
   the window shows it.

## Model

```mermaid
flowchart LR
  R[commits of the range] --> P[review plan<br/>crates/review-plan]
  P --> F[facts per file<br/>links, mechanical, generated,<br/>repeated edit, breaks, untested]
  P --> A[API changes<br/>with uses left outside]
  P --> M[modules<br/>at the head reviewed]
  P --> G[registrations<br/>from accio]
  M --> K
  G --> K
  M --> W[groups of a large step]
  W --> T
  P --> U[units<br/>every block in one]
  U --> C[concerns<br/>units joined by evidence]
  C --> S[story<br/>order of the diffs]
  F --> T[tree of the window]
  C --> T
  A --> K[overview of the document]
  P --> B[brd review-plan JSON]
```

The plan is computed in Rust once for `brd` and the app, from the git processes the review reads already (its
budget is a test, `process_budget_test.rs`), and the registrations from accio (`accio parse --descriptor --resolve
--ref`). The window only words it: one document, the overview at its top (`ReviewPrologue.tsx`, `presentPrologue`)
opening on the map (`ReviewMap.tsx`, `presentMap`: the modules, what each registers, the contract in one line, the
API) and the opening of each step above its first card (`ChapterOpening.tsx`, `presentOpenings`, its contract folded
past 8 blocks), the divider of each group of a large step (`groupHeadings`) and the bar above the diffs with the group
of the reader and its part seen, the one mark of a row and its card (`FileRowMark.tsx`, `presentRowFacts`) and the groups of the
tree (`file-tree.ts`), the story of the diffs (`presentNarrative`). The concerns are the next part
([Next](#next)).

### Equal by tokens

"Only the formatting changed" is the one fold a reader takes on trust, in the plan (`whitespace`) and in the diffs (a
block of formatting), so both ask one rule that proves its answer
([Equal by Tokens](../../openspec/specs/commit/equal-by-tokens/spec.md), `code_tokens`): two pieces of two
texts are the same when their tokens are, and two texts with the same tokens parse to the same tree.

- **A token is a leaf of the tree the parser made**, not a role of the highlighting (its runs hold only the changes of
  style) and not a lexer's token where the parser decides: psi-syntax's builders join `?.`, `?:`, `!!` (Kotlin) and
  `>>` (Java, C#) only when nothing stands between the characters, oxc lexes a `/` and a `}` by the parse.
- **The tree is in the token.** A token carries the nodes that open before it (`Token::opens`) and those that close
  after it (`closes`), by their names: the events of the tree between two tokens are cut after the last close of a
  node that was open at the first one. A sequence of tokens with their shapes is the tree written out, so the proof
  holds by construction and no rule names a grammar's line breaks or brackets: `return⏎foo()` closes the `return`
  before `foo`, a line break inside `()` changes no node. A statement carries its own nodes whole, so a body wrapped
  into `if {}` and indented keeps its tokens; what a token does not carry is where its statement hangs, which only the
  tokens around it change.
- **The errors are in the tokens.** A tree alone is no proof where the parser keeps its errors beside it: oxc reads
  a line break before the `=>` of an arrow function and after a `throw` into the same nodes and reports a syntax error
  in a list, Roslyn does so for `#line (1, 2) - (3, 4)"a.cs"` without the space (CS9028), and an error node of PSI has
  a message its kind does not say. So every error the parser reported is an event of the tree at its place, by its
  message: of oxc and rust-analyzer before the token it stands at, of psi-syntax and Roslyn at its node, one on a
  comment (the XML of a documentation comment of C# that does not close) part of what that comment compares by. Two
  texts with the same tokens are the same tree with the same errors: broken alike. Not where the tree stops being
  the parser's: past the nesting limit of psi-syntax the leaves are the lexer's (`> >` and `>>` alike), Roslyn gives
  the text up as one token, and a script oxc reads only after a recovery has blanked regions; such a text has no
  tokens and is never the same. rust-analyzer and oxc read as deep as a text nests, on a stack of its size.
- **What the tree does not say is said by the lexer's own rule**: the indent of a logical line of Starlark is part of
  its first token (the plugin's lexer reads a tab as up to 8 columns, Bazel refuses it), counted by the brackets as
  its lexer counts them; a mark of the input of a Rust macro compares by what follows it (`Spacing::Joint`); a
  directive of C# and a branch of `#if` not taken are code, trivia only to Roslyn.
- **Text**: a token compares by its bytes; the text of a JSX element as Babel and TypeScript both read it; a comment
  by its text without the indent it shares with its line, so a block comment that moved with its code is the same.
- **Only blanks stand between two tokens**, checked for every text (`build::Builder`): whitespace, or one of the five
  characters a parser skips as such and Unicode does not call whitespace (`is_blank`: a byte order mark, the zero
  width space oxc skips, the two direction marks of Rust, the Ctrl-Z of C#; found by asking every parser about every
  character). A text where anything else stands there has no tokens: a C# token Roslyn cut inside a character of two
  UTF-16 units, whitespace of Java written as a Unicode escape. The `\` that continues a line of Starlark is a token
  for that reason, though its lexer calls it whitespace. So texts with the same tokens are the same text without its
  blanks (`same_without_blanks`), the cheap question a reader asks before it reads tokens, and the plan and the diffs
  cannot answer one change two ways: before, a byte order mark removed was the same by tokens and real work by
  characters.
- **A blank is not always whitespace of the language.** Each parser was asked about each blank against the rule of
  its language: Kotlin, Java, Starlark, Rust and C# skip what their languages call whitespace (Roslyn and rustc's
  lexer are the reference of theirs). oxc skips two characters more, U+0085 and the zero width space (U+200B), its
  "irregular whitespace", as the scanner of TypeScript does; ECMAScript calls neither whitespace, so V8, esbuild
  and Babel refuse the file, a `.ts` one too. A parser that reports no error there says nothing of it, so such a
  blank is an error of the text at its place (`Builder::irregular`, in what opens before the next token of the
  code): the text with it is another than the text without it, in every dialect, since a TypeScript file is read
  by more than `tsc`.
- **A range of lines is asked with the code around it** (`equal_by_tokens`). A line without a token can change the
  tokens of the lines around it, which no range of changed lines holds: a blank line after the `\` that continues a
  line of Starlark ends the statement, one before a `#!` makes code of it. So the last token of the code before the
  range must close the same nodes (`same_before`) and the first one after it be the same token with the same nodes
  opening before it (`same_after`); two ranges without a token are the same only then. A lexer reads forward: what
  stands before a token can change what it is, what stands after it only what closes after it; a comment is outside
  the tree and is not asked. The price is a block of formatting right before or after another changed block, with
  only blank lines or comments between them: when that block changed the token next to it, the first one is
  `Different`, a stop more and never one less. A part of a changed block (the lines of a body wrapped into `if {}`)
  is asked by `compare`, the runs alone: its neighbours changed with it.
- **Hashes of names**: a shape hashes the names of the kinds, not their numbers, and a text its bytes, so the keys are
  the same in every run and a parser that gains a kind moves none.
- **The content of a run** (`content`) is what the fingerprint of a unit reads: each token by its kind and its text
  and the tree between the tokens, without what opens before the first token and closes after the last, which the
  code around the run decides (a declaration that becomes the last of its file closes the file). So a fingerprint
  follows the rule: the same after a change of formatting and wherever the lines stand, another after a line break
  that ends a statement, which the texts of the tokens alone did not see.

Measured (release, one thread, load 30 to 45): the tokens of a Kotlin or Java file of idea-1's `platform-impl` (910
tokens on average) in 0.3 ms, of a TypeScript file of this repository in 0.2 ms, of a Rust file of it (13 KiB on
average) in 0.7 ms, a quarter of it the errors of rust-analyzer's validation; so the pair of each of 141 files of a
plan in about 0.1 s. `cargo run --release -p code-tokens --example tokens` (accio's checkout) checks the rule on real files: formatted
again (indents, spaces at line ends, blank lines), 2 474 files of this repository, 7 388 Kotlin and Java files of
idea-1, 61 447 files of the test data of its Java and Kotlin plugins, 8 124 of psi-syntax's C#, Java and Starlark
test data and 4 460 of JavaScript and TypeScript packages have the same tokens, the same content and the same text
without its blanks, each token is in the lines it names, and a renamed name is another one. Without tokens among
them: two scripts over 1 MiB, one Java file nested too deeply and three whose whitespace is a Unicode escape.

### Prefetch after a rewrite

On `develar/virtual/terminal-file-hyperlinks` at HEAD `1994e826` (34 places; accio `0.16.0`), the warm
`accio tests --tests` query took `1.99 s real / 2.23 s user CPU / 2.61 s system CPU` at load `16.67`; a warm full
`brd review-plan` took `3.58 s real / 10.49 s user CPU / 6.36 s system CPU` at load `18.51` on an 18-CPU machine.
The original issue measured 52 places at `19.7 s real / 99 s CPU` under load ~59, so these runs are not the same
range. A cold time for the current HEAD was not recorded before its tree was warmed; JetBrains/accio#440,
JetBrains/accio#471 and JetBrains/accio#480
explain the improvement in the warm query, but do not supply a cold measurement. Every rewrite of Branch Deck
(`brd update`, a pick, a fold) replaces the commits of a branch, so the first plan after it is the cold one. The app
pays it ahead (`app_api::reads::review_prefetch`): once a sync commits the
table of a repository (`SessionHost::table_committed`, on the actor of the session, before the windows get the patch),
it reads again the plan of each branch a review window asked since the app started whose head the table moved, the most
recently asked first and one at a time, its queries of accio at nice 19 (the below-normal class on Windows). What it
reads is what the window will ask: the window names the base of a stacked branch by the head of its parent, which the
rewrite moved, so the read ahead names the parent itself (`ResolvedSubject::stack_parent`), else the baseline of the
table, and the subject resolves to the key the window asks the memory of the plans by. The plan goes into that memory,
the only one of Branch Deck ([decision 16](#decisions-and-reversals)); accio's own store of the resolved edges warms
for the new tree with it (JetBrains/accio#348). A branch an open window shows is left to that window, which reads its
plan as it sees the new head, at the priority of the app. A newer commit supersedes the read ahead in flight, and a
window that asks the plan being read ahead joins that reading (`sync_utils::single_flight`), which then yields to it
(`Stage::yields` of `review_plan.rs`): its queries are killed, it ends without a plan, and the window, the first of
its joiners, reads the plan itself at the priority of the app. accio keeps what a killed query finished: the forward
entries of its closure (on idea-1 24.3 s cold, 0.56 s again) and, since accio `0.61.0`, its caller scans, written once
10 s of work waits or at once for a scan that cost more (JetBrains/accio#1832: a scan of 72 s that each kill lost is
now kept 8 ms after it ends). A kill of the read ahead stops and kills the process tree at once (`ProcessTree::kill`),
so nothing is written on a signal.

Only a commit that moved a watched branch no open window shows, or whose table lost one, supersedes it
(`Watch::seen`, the head of each watched branch in the last table the read ahead saw); one that moved nothing reads
nothing and leaves the read ahead in flight. Before, every commit superseded it, also the sync on each focus of a window,
and the head counted as read only once the plan was: the same commit started the killed query again. On idea-1 on
2026-12-01 the cold `accio tests --resolved` of `develar/virtual/jb-light-hang` (31 places, 2 given tests; accio
`0.59.0`) held 13.8 GB at 400 to 600 % CPU for more than 3 minutes, and was killed and started again on the same head
at 18:00, 18:04 and 18:07. The cost of that first query of a new tree is JetBrains/accio#725: measured on the Studio,
a query of that shape did not end in 50 minutes (23.6 GB, a caller scan that stays in the receivers of Kotlin lambdas,
JetBrains/accio#1831). With accio `0.61.0` the same query of the laptop, cold, ends in 53 s (197 s of CPU) and still
holds 24.1 GB, the heap of the query (JetBrains/accio#725). Since JetBrains/accio#1862 the closure and each set of
caller scans read through a query of their own moment, replaced every 32 MB of source read, and since
JetBrains/accio#1867 a caller scan of a `--tests` batch reads each candidate file in a query of its own, freed once the
file is decided: the cold query of a later head of the laptop, as Branch Deck runs it (29 places, 303 tests, the same
answer), has a peak footprint of 6.5 GB instead of 23.3 GB (13.0 GB of RSS instead of 28.3 GB), in the same wall time
for 23 % more CPU; about 2 GB left are the name memos of the batch.

It watches the 4 branches of a repository asked last: `brd update` moves every branch at once, so a day of reviews read
again on each update. At the measured warm cost, 15 full plans would use about 2.6 min of user CPU at nice 19
(`15 × 10.49 s`); the cold cost was not recorded. The watch remains at 4 branches.

### Read ahead of the waiting requests

A reviewer with 12 to 30 waiting pull requests drops the refactorings and the layers that change nothing first, so Your
Turn says what each leaves to read before any window opens ([decision 29](#decisions-and-reversals);
[Review Requests → Read ahead](../../openspec/specs/repository/review-requests/spec.md#requirement-read-ahead-one-read-for-every-waiting-request)).
Each listing of the review requests names the waiting requests the session has no last reading of
(`repository_model::review_readings`), and the app reads them in one read (`app_api::reads::review_prefetch`,
`read_ahead_requests`), a phase a process: one `cat-file` and one `rev-parse` of the merge bases of those whose commits
are here, those memory or the store of the readings has told at once and the others "Checking…"; one fetch of every
missing head into `refs/branch-deck/review/<n>/ahead/` (two for a mirror); one `diff-tree --stdin` and one `cat-file
--batch` of every diff (`review_plan::reading::ahead_readings`). On the IntelliJ monorepo one batched read of 20 pull
requests took about 1 s wall, 0.5 s CPU and 2 git processes warm, 2 s and 5 s CPU cold; one read per pull request cost 4
to 5 times more, 20 to 41 processes. It asks no index: `accio renames` of a tree far from the index took 20 to 28 s and
about 140 s CPU a call, and accio keeps the last pair of trees only (JetBrains/accio#777, fixed in accio, not worked
around here), so a rename across files says "checking renames" until a review window of the request asks the index;
the next listing reads that window's reading from memory. It waits only for an index of the repository (`accio stats
--no-build`, tens of milliseconds without one, kept ten minutes): a repository without one leaves the rename not proven,
and that reading is final, read by no later listing, until the repository has an index. A final reading is kept on
disk too (`object_cache::range_reading`, by the version of the readings), the one reading Branch Deck keeps beside the
memory of the plans: a reading is a few hundred bytes and costs a read of every diff, so the next start shows it at once.
The session words nothing of it: the readings are the part `facts.reviewReadings` of its view, derived by
`domain_policy::range_reading::request_readings`, which no frame keeps.

## Research

What other work offers for the parts that are not done, read on 2026-10-31. These are claims of the papers and the
READMEs; the lab reproduces the ones we build on.

**Untangling a change into concerns, without a language model.**

| Work | How it groups | Result as published | For us |
|---|---|---|---|
| ClusterChanges (Barnett et al., ICSE 2015) | def-use and use-use of names declared inside the change, same method; transitive closure | no spurious merge in 50 hand-checked changesets, weak recall | the hard edges, and the rule that a name declared outside the change links nothing |
| SmartCommit (Shen et al., FSE 2021) | a graph of hunks: hard (AST, data, calls), similar (text ≥ 0.618), proximate, refactoring, test; Kruskal edge shrinking cut at 0.6 | Rand index 71–84% synthetic, 75% in the field | the edge shrinking with a cut and the test edge; it joins every non-Java file by its extension, a false merge we must avoid |
| EpiceaUntangler (Dias et al., 2015) | a random forest over pairs, agglomerative clustering | pairwise precision 0.96 | the order and the adjacency of edits are the strongest features, a tie-breaker for us |
| Herzig & Zeller (MSR 2013) | voters (distance, calls, co-change, data), single linkage | precision 0.80 for 2 tasks | single linkage chains everything through a hub, our guide.md case |
| Flexeme (Pârțachi et al., FSE 2020) | a multi-version dependency graph with names on its edges, graph kernels | accuracy 0.81 on C# | shared names carry the link |
| UTango, HD-GNN | trained graph networks | Java accuracy 34–38% | datasets only |

No published method groups a change across config and doc files: the only token-based baseline (TF-IDF of
AtomicCommitBench) reaches ARI 0.33 on real diffs. An edge of a shared rare identifier in the changed lines (the
`ijproxy` that six configs drop) is unpublished: our opening, and our risk.

**Rust tools.** `sem-core` (MIT/Apache) matches entities across a diff by identity, structural hash, signature and
similarity, finds moved and renamed ones, and addresses JSON and TOML keys by path. `inspect` (Ataraxy Labs, a
restrictive license) joins changed entities by union-find over dependency edges, the nearest baseline. `kodama`
clusters agglomeratively, `probminhash` and `gaoya` give MinHash. mergiraf (GumTree-style matching on tree-sitter) and
HyperAST (subtrees hash-consed over a whole history: a move is the same id under another parent) are GPL: their ideas
only. RefactoringMiner 3.1 (Java, Kotlin) is the oracle for moves and renames.

**Datasets.** tangled-ccs-commits (1750 tangled commits, docs, build and ci concerns among them), UTango's Java set,
AtomicCommitBench (Python, which our summaries do not parse). UTango's set holds tensors only, no source, so the lab tangles
jsoup, gson and commons-lang the same way. And our own: the branches of idea-1, where a commit is a
weak label only (an agent round mixes concerns, a follow-up splits one), and the history of this repository, whose
atomic conventional commits tangle into labelled cases.

**Order of a review.** Baum et al. (2017): the best order is a grouping by relatedness, declarations before uses.
Fregnan et al. (2022): the files at the top get more comments. Google's Rosie splits a large change along directories
and owners and keeps dependent pieces together.

## Progress Ledger

From the handoff of 2026-10-29 (seven experiments) and what the work added. A row changes in the commit that changes
the review.

| Part | Status | Commits | What worked | What did not, or is open |
|---|---|---|---|---|
| Mark Reviewed, Since Your Review of a local branch | Landed | 1db3d3d4f, 4c0986ecb | the reviewed pair in `refs/branch-deck/reviewed/`; after a rebase with an amend the diff from the carried change shows the amend alone | a carry that conflicts falls back to the commits one at a time; a drop alone offers nothing |
| Review Summary: API surface, what can break first | Landed | bfe628d8d, 8365b3951, baa953080 | the uses left outside by accio, a lower bound never read as safe | uses of a changed body are not asked |
| Many names in one accio query | Landed in accio | JetBrains/accio#74, 1df601e | the names of one call answered in parallel | |
| Folding: imports, whitespace, renames, build entries | Landed | 576095873, e93f1e954, 739a18b56, 116cbd179 | a line wrapped or joined is whitespace; whitespace of a file of a grammar is told by its tokens ([Equal by tokens](#equal-by-tokens)), an indent that has a meaning is none; a declaration that stands at another place of its file with the same code (every line of it deleted in blocks of old lines alone and added in blocks of new lines alone, the same content of its tokens) is `moved` where its place has no meaning (a function or a type that crossed declarations alone; decision 26) and a change of behaviour elsewhere, never whitespace; "Moved" is the word a diff has for the lines that moved ([Diff View](diff-view.md#marks)) | a declaration moved whole to another file with the same code says where it went and came from (`moved_from`, `moved_to`; decision 33) and is read once, at its new place, its old place one row where it holds the move alone (`moved_out`, decision 36), still two units; a move whose body changed and "rename A→B, N sites" as one unit of the plan not started; a diff has both now, for the lines and the names of its subject ([Diff View](diff-view.md#marks)): the lines that moved between two files are a label at both ends, and a name one file declares and others use is a rename in each, proven where accio lists every use of its declaration in both trees (`accio renames`, the oracle the unit of the plan will ask); no second oracle yet |
| Folding: generated files | Landed | 46faf0108, b57c2e95b | by name, attributes or the header a tool wrote; the renderer's echo is no repeated edit | |
| Deletion as real work | Landed | c60b21a1b | a deleted file is a unit of its own; 3 or more of one directory one unit | |
| Dependency order of the files | Partial | 1db3d3d4f, d61bd2446 | lives in the story of the diffs | the Order toggle was reverted: no switches |
| Units and the story of the diffs | Landed | 7658a56f7, 9734e000b, a75281f1d | every block in one unit; about a third of the units, 39 to 46 % of those of a declaration, are a change of a body alone, which no part showed before ([Facts of a changed body](#facts-of-a-changed-body)); it says nothing beyond its lines and its tests (decision 38) | a file of no parsed language (Markdown, JSON, TOML, Python) is one unit as a whole |
| Concerns (untangling) | Landed: in the plan, `brd` and the window | 97e92369, v4 of 2026-10-31, the window (this change) | on four labelled corpora (the lab, [Review Concerns → Measurements](../../openspec/specs/branch/review-concerns/spec.md#measurements)) purer than a group per file on three (idea-1 85.4 vs 84.7, Java 95.3 vs 89.9) and than `inspect`; build files and imports follow their concern; a server dropped from six configs is one concern; the tree lists the concerns, a file of two of them has its row in the one of most of its lines and a row "also in" the other, the story follows them; a step of a concern is titled by what it does to the declaration of its name ("Add probe", "Change the parameters of open"; `change`, schema 34, this change) | a concern of a token no declaration is named by keeps the bare name (`ijproxy`): a verb from the tokens alone was wrong most of the time ("Add over"); recall below a group per file (idea-1 67.0 vs 77.8), though scored as the window shows Other changes (a file's parts together) Java is 75.8 vs 81.4 and this repository above a group per file on recall and purity; four edges for more recall (a test that adds a use of a changed body, any added use, the added uses of a hub, a cut weak bridge) measured and rejected on 2026-11-12 ([Measurements](../../openspec/specs/branch/review-concerns/spec.md#measurements)); the rest buys recall back and costs purity, so it is off; a declaration two tasks change joins them; a module whose files are in concerns has no directory row, its dependency badge is on its build file, in the Mechanical group |
| The story: the brief and the steps | Landed in the plan and `brd` (schema 10), and in the window | 3b9fb5275, this change | a step per commit whose body tells it, the units that land by the commit of their lines, rounds and rewritten commits glued, mechanical parts with the commit that wrote them; every block in one stop on 38 real ranges; the brief quotes the rules of the specs with the tests their test links name | a commit that owns a non-mechanical unit its earlier step did not change starts its own step, even when its old-side lines meet the follow-up ratio |
| The window, round two: one mark per row | Landed | b94b51243 | up to four badges a row (links, `+1 new`, breaks, same edit) and a dependency badge became one mark, warning only when the file breaks uses left outside; its hover card lists Breaks, Uses, Used by, Same edit, Dependencies, a link selects its file; the description of the row keeps every fact; `I` on the focused row opens the card, the focus on its first file, Escape gives it back to the row (round three) | the card opened by the pointer only until round three: the mark is still no tab stop, the keyboard reaches it from its row |
| The window, round two: owner chips mark | Landed | 580ed48b1 | a chip hides no file: the files of other owners and the steps without the chosen owner's files are muted, a step with them says "Design 2", J/K and N/P move through the owner's sections only; a link of a mark selects a file of another owner without dropping the chip, so the reveal that undid the filter is gone (only the search keeps one); a chip at 0 mutes nothing and says so | the footer counted every file ("File 3 / 12") until round three added the part of the chip ("· Design 2 / 5") |
| The window, round two: the commits in their steps | Landed | b19eaea2f | with the plan, a scope of two commits or more lists its commits in the groups of their steps, above the files: the one that starts a step, those that follow it up, those without a story; the column above keeps the scopes; a commit of several concerns is listed once, one of no step in Other commits; a click shows the step, Enter, Show Commit Alone and ⌥↑/⌥↓ the commit alone with its own plan; in the windows of a branch, a stack and a pull request | until the plan of a scope is read the column lists every commit, then they move into the tree; the plan names its commits short, matched by prefix; the first cut listed every commit of a pull request in its Since Your Review, kept commit rows of steps a search had emptied, took the commits out of the column while no tree showed (a search that keeps nothing), and lost the branch heading and the review boundary of the column: a scope lists its own commits, a search keeps the commits of the groups it keeps, the column has them back while the tree lists none, and a row says its branch and "Your review" |
| The window, round three: the owner path, the groups of a request | Landed | 413e3ca25, 39696f0aa, b7a59c088 | while a review window shows a pull request of someone else into the default branch, the session asks Patronus about it (`request:<n>`) once its review fetch brought the head the listing names, cached as a branch's answer by its reviews; the row `pull:<n>` gets its reviewer groups with `approved` and `yours` (the GitHub login of the app's sign-in, an approval that can count) | a token of `gh` or the environment has no login, so no group is yours without the app's sign-in; the review requests now read the reviewers of each request (2 points a listing, not 1); a pull request that comes back to a window is asked again (the schedule forgets what it read of `request:<n>` once it leaves), the cache still saves the call |
| The window, round three: owner chips in the pull request window, the remembered chip | Landed | 942179549, d6812dd20 | the pull request window has the chips of the branch window: All, the groups of the request (the user's first, "· You", a check once approved), the owners by the `OWNERSHIP` files of the baseline, No Owner, marking as round two; one chip remembered per repository (`reviewOwnerChip`), All forgets it; the pull request window opens on it where it marks files, else on the user's group that still needs an approval, else on All, and moves from All to that group when the groups come later unless the user chose All; the branch window opens on it where it marks files; a group and an owner of one name are one chip, the group's, also for a chip held as the owner before the groups came | one chip per repository, not per pull request or per window; the footer and Approve came in the next row |
| The window, round three: the owner's part in the footer, what Approve counts for | Landed | this change | with a chip that marks files the footer of the branch and pull request windows adds its part: "All Changes · File 3 / 12 · Design 2 / 5" on a file of the owner's, "· Design 5" on another, every file for a branch-wide group (the commit window has no chips); Approve, on hover, and the confirmation of Approve and Safe Push… say "Counts for Design · You opened 1 of its 2 files": the user's groups that still need an approval, whatever chip is chosen, and how many of their files the window showed of each request, kept while the window is open, from zero on a new head; "Counts for no group that still needs an approval"; nothing without groups or while the sign-in names no login (`yours` is null then, not false) | "opened" is the file the review selected (the footer's), not one scrolled past in the story; the count lives in the window and is lost when it closes; Approve informs and never blocks, so an owner can still approve unread files |
| The window, round four: the review is one document | Landed | this change | the panel of the Review Summary (45% of the height, a line of counts, seven sections) became the overview at the top of the document of the diffs: the headline, What Changes one header per file, the contents of the steps (each its full title, the lead of its body, one line of facts, the Look closely of its author), Possible Breakage, Since your review; each step opens above its first card with the body of its commit by Rust's grammar, the fold Rust sets, the verification sections folded always, its follow-ups as disclosures; the bar of the step is one line; J and K walk overview, openings and cards; the commit shown alone heads the document whole | the overview and the openings are not reached by ⌘F; the dependency changes and the repeated edits left the overview for the rows and the dividers |
| The window, round four: anchors from a body to its code and back | Landed | this change | a code name of a body that resolves is a link wherever the document shows its line (`StoryText`), its hover the unit, its line and its step, a click the declaration with its name selected; the header of a section a body names carries a mark of the story, its hover the line that names it, a click that line in its opening, outlined, its fold opened | a follow-up's body, folded under its step, marks no section; the outline plays once, a story that mounts later (the commit alone, the story again) outlines nothing |
| The window, round four: the row of a step is its commit | Landed | this change | the group of a step of the commits is the commit that starts it: no row under it repeats its title, its hash on hover, what it is since the review and its branch on it, its menu, ⌘C and Enter are the commit's; a click and the focus show its opening, a click on a folded step opens it, the chevron, Space, → and ← fold it; the rows of its follow-ups and its commits of no story drop the issue key the brief names; a step of the concerns keeps its commit rows and folds by a click | the step of the commits folds by a click no more, a directory and a concern still do |
| Fan-in by place: what breaks, by the arguments a call passes | Landed | this change | every removed or changed declaration asked by its place (`accio references --at`, JetBrains/accio#114) in one process, no cap, no stop list, no guess at an owner; a use only the name ties (`resolved: name`, JetBrains/accio#115) is counted apart, never as a use and never as none; a call is inside by any of its lines (`end_line`); a call left outside that fits the new form (`fits`) and whose every argument binds a parameter of the same name and type as before (`parameter`, JetBrains/accio#106) still binds: the four `ProjectFrameUiPolicy(…)` calls of `startup-tool-window-place` read "4 calls left outside still bind", not a possible break | a Rust or TypeScript function keeps its parameters in its header, so its calls are never known to still bind; a `string` or `config` hit counts once accio ties a qualified name to the declaration |
| A widening is no break, one verdict | Landed | this change | a change of the reach alone to a wider one, of a declaration no subtype may override, is an addition (`widened`): on #1512 (IJAI-9025) the two entries of Possible Breakage, `internal fun mediaDuration` → `fun mediaDuration` and `private fun isNightlyBuild` → `fun isNightlyBuild`, whose forms read the same as the reach was dropped, became "Opens wider" facts; the forms write the reach as their language does; the plan says once whether a use left outside breaks (`verdict`), and "No use left outside breaks" leads the muted line only on a complete answer; the names a step shows in another step are code at their places, its tests counted, not named by their sentences | the summary holds a `protected` member as public and reads no modality of a Kotlin class, so an `open` member of a final class stays a change, and the public word (`public`, `pub`, `export`) is written only where the reach changed |
| The tests that reach the code of a step | Landed; its cost waits for accio (#191) and holds no other fact of the plan | this change | one `accio tests --at <code of every step> --tests <test files of the range>` (JetBrains/accio#212): the step names the files of the tests of the change that reach it at any depth (a test of a new file is one, a new file's declarations its code), each test's way in the hover (calls it, through the test code, end to end), "No test of the change reaches show" only where accio walked every way (`complete`); the step of the tests says which steps it proves | On current HEAD `1994e826`, 34 places, the complete warm plan took `3.58 s real / 10.49 s user CPU / 6.36 s system CPU` at load `18.51` (18 CPUs); the separate warm tests query took `1.99 s real / 2.23 s user / 2.61 s system` at load `16.67`. The issue's original 52-place run was `19.7 s real / 99 s CPU` at load ~59; the current cold cost was not recorded. Accio #376's ≤1.5 s 52-place gate was met after #480, warm. The query is still cold after each new tree of a branch, a minute or more on a loaded machine: #191 waits for JetBrains/accio#716 (the key of accio's store) and for the cost of a new tree, no longer for #490–#492. The plan does not wait for it with its other facts (the row below). |
| The plan in stages: a fact shows when its query answered | Landed | this change | the plan waited for its four queries of the index together, so the uses left outside and the verdict, which answer in seconds, waited for the tests of the steps; `review_plan_of` now sends the plan of git alone (`PlanWait::Index`), then the plan with the usages, the registrations and the entry points while the tests are still asked (`PlanWait::Tests`, each step whose code is asked `awaited`: "Finding its tests…"), then the plan whole; the tests query runs beside the others for the whole reading; a window that joins a reading gets each stage it published; the read ahead yields to a window that asks its plan | no cap, no deadline and no cache of accio's answers: the tests of a new tree still take what accio takes; a window that joins the read ahead starts the queries again (accio keeps what the killed query finished: JetBrains/accio#1832); the plan read again after Mark Reviewed stays whole until the next one is whole, so it shows no stage |
| Since Your Review: how the message changed | Landed | this change (#171) | the messages the interdiff reads already compared by the blocks of the grammar of a body, an LCS of whole blocks, no process: a `rewritten` commit says "message changed" and a commit whose lines are as reviewed is `reworded`, unread, in Since Your Review without a line of its code; its story marks what its body added and shows what it removed where it stood, the part of a change unfolded (Rust places both), in the openings of All Changes and the heading of a commit shown alone (its plan reads the reviewed message, one `rev-list`); the overview's line of the commit opens to the change, the one place Since Your Review as one diff shows it; the overview said "Only its message changed" of a rewritten commit whose lines moved, never having read a message | a paragraph edited is a block removed and a block added, no word diff; a subject reworded with an amend stays added and dropped |
| Steps of the message of one commit | Landed | this change | a commit alone whose paragraphs name the code they tell is told by them: a step per labelled section or paragraph (a list under it one part), in the order of the body, titled by its label, its first sentence or its first code name; a concern one part names goes whole to it, one two parts name is cut by its own evidence (a use the change adds nearer than one it keeps), test code joins the step of `Tests:`, a concern no part names stays a step after them; on 31 commits of idea-1 10 switch, 68 concerns now 48 steps, every block in one stop | a body that lists its changes in one list stays on the concerns (a list is one part); a concern no paragraph names (a DTO field the prose calls "the state DTO") stays a step named by its evidence |
| What Changes: the changed sentences, no bookkeeping | Landed | this change | a changed paragraph of two sentences or more shows the sentences of its change first, whatever its length; the front matter of a file, a thematic break and a line of metadata (`refs: flow:x, spec:y`) are no prose; a table is a paragraph per row under the cells of its header, compared by its own cells, so a table one row is added to is that row; a spec, a decision and a guide quote their changed rows as one compact table, a doc none (its table is bookkeeping, its diff card shows it); the filter of prose reads every kind of file | a paragraph changed in every sentence still shows whole; a table of a guide (the Verification table of AGENTS.md) quotes every changed row; a `---` under a line of text (a setext heading) reads as a break |
| The description of a pull request is its Markdown | Landed | this change | GitHub's `body` in place of its plain `bodyText`, which had glued "goal Basically: …" and flattened the tables, read by the one grammar of a body: headings, lists and code stay what they are, a table of GitHub is a table (`CommitBodyBlock::Table`, a cell a line of prose with its code); the hints of a template (HTML comments) are no text, an image is its alt text, a link its text, `**strong**` its words, so `**Why:**` is a label; a table of a commit body is a table of the pull request Branch Deck writes; `CommitBody.summary` names the line that sums up a description that opens with `## Goal` | the page links no URL of a link; `*emphasis*` keeps its marks; a nested list stays flattened |
| Modules of the change | Landed in the plan and `brd` (schema 23) | bb996b13a, this change | the module of each file at the head reviewed, not of the checkout (a pull request adds a module no other tree has); a module added, changed or deleted with its files by role, its lines, its directories, the modules it newly uses (links and build files), the plugins that hold it as content; a list of module directories that only names a new module is its wiring (`moduleList`), at the end of its step; a step names "view.gui.media → view.gui, 32 links", not 38 pairs of files. On idea-1 IJAI-9025 (141 files): view.gui.media added (39 code, 17 tests), view.gui, view.gui.showcase, shared/code changed | the window does not show them yet: the map of the review is the next round; a plan of build files alone runs one `cat-file` more, for the trees above them |
| The window, round five: the groups of a large step in the tree, what the reader saw | Landed | this change | a step Rust cut lists its groups as headings of the step at the indent of its files, which stick below the row of the step: Contract, each module by its label ("New module", "also shared/code"), the folders of one module, the Wiring folded at the end; their files flat in the order of the stops, the name first, then the directory below what the files of the module share in their source directory (`embeds`, not `src/com/example/player/gui/embeds`), the tests last under "Tests"; the dependency changes of a module's build file on its group; "3 / 13 seen" on the step and its groups, a file seen when the window showed it on purpose or its card passed entirely through the diffs (the edges of the cards in view at each scroll). On the template `review_modules` 27 files read as Contract 2, view.gui 7, view.gui.media 13, Wiring 5 | the card at the top as the diffs scroll is not "seen" (a long card would count when its header passes); the count lives in the window, as Approve's; the Map and the openings of the groups are the next part of the round |
| The overview of a pull request is its cover | Landed | this change | on #1512 (IJAI-9025) the Overview tab told the document of the changes a second time beside 141 file rows whose names were drawn over their directories; it is now the description whole, its headings and tables, beside the shape of the plan in the rail (the rows of the map without their bars, the badge of a new module on the line under it, a click its first file in the changes), then the commits; the changes lead with the summary of the description (`CommitBody.summary`) and "Description", which shows the overview; without a shape the rail lists the files, each name whole before its directory, which gives way down to its last folder and below that wraps out of sight, in every list of changed files (`FilePathLabel`); a row of the map goes to the first file of its module in the story, no longer in the dependency order of the plan (`order`), which put the bundle and the descriptors first | while the plan is read the rail lists the files, then the shape takes their place |
| Registrations of a change | Landed in the plan and `brd` (schema 25) | this change, JetBrains/accio#539 | what the plugin descriptors of a change register, read by accio's port of the platform's reader at the base and the head (`accio parse --descriptor --resolve --ref`, one process per side, at once with the usages and the tests), paired by what identifies each registration to the platform, every class it names as accio resolved it at that side; on idea-1 IJAI-9025 (#1512): `applicationService` TranscriptEmbedPlayers → TranscriptEmbedPlayersImpl in view.gui.media, `applicationService` TranscriptEmbedPlayerWindowService → TranscriptEmbedPlayerWindowServiceImpl in view.gui, the registry key `air.chat.media.inline.playback.enabled` (`NIGHTLY_ENABLED` of three options) and view.gui.media an optional content module of the plugin, each class declared; the plan no slower (best of six 2.9 s against 3.4 s, at a load of 17 to 27) | the map names them under the row of their module (`+ applicationService TranscriptEmbedPlayers → TranscriptEmbedPlayersImpl`, a click the class), a content module none; Since Your Review whose carry conflicts lists none, no two revisions hold its sides; a `registry.properties`, which accio reads too, is not asked |
| UI texts of the change | Landed in the plan and `brd` (schema 26), the line "UI texts" of the map | this change | the keys the commits add to, remove from or change in the message bundles (a `*.properties` file in a `messages` directory or named `*Bundle` or `*Messages`; `gradle.properties` and a registry are none), read as `java.util.Properties` reads them (the three separators, continuation lines, `\uXXXX`), before the first commit and after the last, each with its values, its line and its module; a comment, a value broken over other lines, a value changed and changed back is no text; the texts come with the text of the hunks, no process more. On idea-1 IJAI-9025 the 14 texts the review showed only as diff cards: 13 of view.gui ("Play", …, "The chat cannot play this file") and "Media Clips" of view.gui.showcase The map quotes the first two and opens all of them under its line ("4 new: “Video: {0}”, “Sound: {0}” and 2 more") | the texts of each module group wait for the openings of the groups; where a text is shown waits for accio (JetBrains/accio#542); a bundle in ISO-8859-1 reads with U+FFFD from the memory of the diffs and has no text from the batch of the summaries |
| The map says each thing once | Landed | this change | the last look at the map on the template of #1512 and the plan of #1512 itself: the folders of a module are those its code and tests share, its resources apart (view.gui read "com/example 7 · messages 1" on the template, then "ui/embeds 22 … embeds 7" on #1512 while split per source directory; now "ui/embeds 29 · ui/markdown 11 · ui/util 2"); "No use left outside breaks" stood on the API line and again in the fold under it, now the changes it covers fold under the verdict on the line, and the line names only what no row opens wider; the opening of a step named the new declarations of a new module on three lines, now "New module view.gui.media: 8 declarations", their names in the hover; a pair of modules counts its links in parentheses; a JSON list of the module names a change adds (`*.dev-plan.json`, its `{` and `},`) is wiring, so the step of #1512 has no group of one file | the openings of the groups (a group's uses, registrations and new API above its first card) are the next round |
| Openings of the groups | Landed | this change | each group of a module or a folder of a large step opens above its first card, in place of its divider: its name, "New module", "also shared/code", the tests of the change that reach its code and its code none reaches (`StepGroup.tested`, from the same answer of accio as the step, schema 28), its new API by name, what it opens wider, its new uses between modules by direction ("Now uses view.gui (32 links)", "Now used by view.gui.media"), what its module registers, its texts of the UI; the opening of the step keeps its story and its contract, the wall of 26 test files and 50 names of step 1 of IJAI-9025 goes to the groups where that code is | the entry points of a new module (JetBrains/accio#541) are not named yet, nor do they order its group |
| What enters a new module | Landed | this change, JetBrains/accio#541 | the declarations of a module the change adds that something outside it uses, from `accio surface` at the head (one process for every new module, a budget of 15 s, beside the usages and the tests; `ModuleShape.entries`, schema 29): its group opens with "Entered by TranscriptEmbedPlayersImpl (applicationService of TranscriptEmbedPlayers)" and reads from that file on; on idea-1 IJAI-9025 (#1512) the one entry of view.gui.media, complete; a module nothing enters says so | a module the change changes is not asked, and the nearest registered entries of a step's code were measured and not built (decision 39); the budget can cut a large new module (`complete: false`, said in the opening) |
| What a range leaves to read, read ahead in Your Turn | Landed | 316b12d76, this change | each row and stack header says what its request leaves to read before any window opens, one read of every waiting request a listing names (one fetch, one `rev-parse`, one `diff-tree`), the final readings on disk | the read ahead asks no index (JetBrains/accio#777): a rename across files waits for a window |
| A Rust re-export keeps the path of the API | Landed | this change, develar/branch-deck#281 | the split of accio's `crates/search/src/lib.rs` into modules the root passes on (`mod scope; pub use scope::*;`) listed 40 public functions as removed from the root and added to their modules, `breaks`, as the key of a Rust declaration is the module path of its file; a public declaration is now keyed at the path its crate passes it on at, through each `pub use` of its module, whole or by its name (`RustReexports`), carried from commit to commit of the range, and the four plans of the split say `noUseBreaks` with no entry; the reach of a glob `use` comes from psi-syntax (`Import::exported`), so a `pub(crate) use x::*` passes nothing on | a re-export in a file no commit of the range changes is not known (the summaries are of the blobs of the diffs alone); a public declaration of a private module that nothing re-exports still reads as API of its module path |
| An agent reviews by the plan | Landed in `brd review-plan --help` | this change | the skill `branch-deck` sends an agent there, and the help teaches one asked to review a commit, a branch or a range the order of the plan: `reading` first (nothing to read is the report), the `units` in their order, the mechanical ones passed, a move read where it stands now, no removal skipped, the changes of behaviour alone reported, or that there is none; its test reads the kinds of the units from the schema of the output | `reading` is summed by role: a unit whose every line the reading passes (a body changed in a rename the index proved) is read all the same; the marks of each line are no output of `brd` |
| LLM tour with a hard coverage gate | Not started: the author's tour (`brd tour`) first | | | |
| Corpus evaluation (ranks of the hunks reviewers needed, false folds) | Not started | | | the main debt |

## Decisions and Reversals

1. **The Order: Tree / Dependencies toggle was removed** (d61bd2446). Whoever wants this review gets it at once, without
   switches to think about; the dependency order went into the story of the diffs.
2. **The plan was on by default, then off again the same day** (c9ddf2ba7, 45884cfe0): it is not ready yet.
3. **The renderer's echo became a generated file** (b57c2e95b): a guide and its two rendered copies were a "Same edit
   ×3"; the copies are generated by their header and fold with their reason.
4. **A deletion is real work** (2026-10-31). A deleted file was folded as "Deleted" in the Mechanical group. In a
   branch that drops a server from six configs, the sixth config held nothing else and was deleted: the same change
   as the other five, hidden as noise. A deletion is a decision of its author, like a new file; only a deleted
   generated file or build model by name folds.
5. **No concern by file or by commit** (2026-10-31). In the same branch one guide is changed by all five commits: a
   union over files or commits joins everything into one concern. Concerns join units, and a file of no parsed
   language must be cut into its blocks first.
6. **The file tree is no longer the spine of the window** (2026-10-31). The units and the concerns changed the order
   of the file cards and the folders of the tree, and the review still opened on a card of an API and line 485 of a
   file, the bodies of the commits four truncated subjects in the sidebar. The window opens on the story; the files
   are an index ([Review Tour](../../openspec/specs/branch/review-tour/spec.md)).
7. **Steps by commit where the commits tell them, the concerns where they do not** (2026-10-31). Reviews differ: in
   idea-1 every commit of 6 branches has a body that says what and why, and the concerns of `startup-tool-window-place`
   put the code of three of its commits into one and cut its restart story into three; a branch of one commit, or of
   commits without a body, has no such story. The plan decides per commit, no switch; a long branch keeps its commits,
   since its concerns were no shorter a list. This narrows "a commit is a weak unit when agents work": a commit is a
   weak unit to join a concern by, and the strongest unit of the why.
8. **Details on demand, one mark per row** (2026-10-31). A row of the tree carried up to four badges (`uses 1+1 new`,
   `breaks 3`, `same edit ×3`, `+2 deps`), each its own popover or tooltip: a third spine of counts that competed with
   the story for the eye. A row now shows at most one mark, its links, breaks, same edit and dependency changes in
   the card of its hover. Only what can break keeps a tone of its own (warning), so it still stands out at a glance;
   the rest is one hover away, and the description of the row says it all in words.
9. **A filter cuts the story; a mark keeps it** (2026-10-31). An owner chip used to filter the tree and the diffs to
   the owner's files. In a story ordered as "a declaration before its uses" and "every block in one stop", that cut
   the owner's part out of its context: Design approved a stylesheet without the component that uses it, and a link
   of a mark to a hidden file had to drop the filter first (a reveal of its own). A chip now marks: every file stays,
   the others are muted, a step says how many of the owner's files it shows, and the keys skip the rest. Focus comes
   from the keys and the weight of the rows, not from removing anything; the same holds with and without the plan.
10. **The commits live in their steps** (2026-10-31). The sidebar listed the commits in a column above the tree of
   steps: two lists of the same work, the column newest first, the steps in the order of the story, and an agent's
   follow-up stood apart from the step it rewrote. The commits now are rows of the groups of their steps, above the
   files, the round says "follows up"; the column keeps the scopes. A click on a commit scrolls the story to its step,
   as a step of the brief does, so the story stays the spine; the commit alone (its own plan, its heading) is an
   explicit Enter, Show Commit Alone or ⌥↑/⌥↓. Without the plan, and for a commit shown alone, the column stays. What
   the column said by its place moved onto the row: the heading of a branch became the branch of each row, the line of
   the user's last review the "Your review" of its commit. A commit is never out of reach: while the tree lists none
   (no tree, a search that keeps no step) the column lists them again.
11. **Remember the chip, not a review state; Approve informs, never blocks** (2026-10-31). Round three let the code
   owner read their part of someone else's pull request. A "Reviewed" mark per owner, kept in refs, was rejected: the
   GitHub approval already is the reviewer's mark, Since Your Review already starts from it, and a second mark would
   disagree with it after every new head. What is remembered is the chip alone, one per repository, so the next
   window opens on the owner's part; a window without one opens on the user's group that still needs an approval.
   Approve says which of the user's groups it counts for and how many of their files the window showed, but never
   blocks: a GitHub approval covers the whole pull request, and Patronus counts it for every group of the user, so the
   decision of what was read enough stays with the person.
12. **What accio can answer, the review never guesses** (2026-11-01). The fan-in asked accio by a name it built
   (`Owner.name`, `package.name`, the bare name), skipped 32 names every type declares, kept a hit only when its line
   named the owner, dropped a hit of another family of languages, cut the plan at 20 queries and counted a use by the
   line of its name; a step named the tests whose changed lines spelled a name of its code. Each was a guess at what
   accio knows: which declaration a hit resolves to, which tests call the code. accio now answers by the
   place of a declaration and says what ties each hit to it, so every guess was deleted rather than kept beside the
   answer; what the review still needs goes into accio, never into a heuristic here.
13. **The panel went, the story is in the flow** (2026-11-01). The Review Summary was a muted panel of 45% of the
   height above the diffs: a line of counts ("2 possible breaks · 2 new links between modules · 4 new declarations"),
   seven sections of different kinds, the body of each step a cut first paragraph with raw backticks, its title cut by
   the divider in the diffs. A reviewer could not read the author's words beside the code they explain (Gerrit shows
   the commit message as the first file of a change for the same reason). The right column is now one document: the
   overview first, then each step's opening (its full title and the author's body, its lead a step larger, its labels
   as captions, the fold where Rust sets it) right above the card of its first section. What the rows of the tree and
   the dividers say already (the dependency changes, the repeated edits) left the overview; the new API and the new
   links between modules became facts of their steps. Nothing is muted of the author's words, nothing is cut silently.
14. **A commit alone is told by its paragraphs** (2026-11-02). Decision 7 held that a branch of one commit has no
   story, so its concerns were its steps. In idea-1, IJAI-9026 (`terminal-split-url`, one commit of 23 files) has a body
   that tells the fix part by part, each paragraph naming its code: the marker of the emulator, the way of the
   markers, the joiner and its Look closely, the batches of the frontend, the tests. Its 12 concerns put the joiner
   under the token `TerminalOffset`, cut the way of the markers into three and made 7 steps of tests and their
   helpers; a reviewer could not tell how the fix works from them. The parts of such a body are now the steps, each
   with the concerns its code names, a concern two parts name cut by its own evidence; nothing is guessed, a concern
   no part names stays a step of its own. Until the author's tour (`brd tour`, Next 0) exists, the body is the tour of
   a commit alone, and the tour will share this model of chapters.
15. **What the author left out shows** (2026-11-03). `Left out:` was a verification label, folded always, beside
   `Tests:` and `Evidence:`. In `terminal-split-url` it held the one honest answer to "is it proven": "The tests of the
   pending-task merge and the trim depend on timing, so they can pass without a merge", while the opening of a step
   listed 20 declarations "no test reaches", most of them a walk accio cut or a field it does not index. What the
   change does not do or prove is what a reviewer needs before approving: `Left out:` is a label of its own
   (`leftOut`), shown wherever it is and costing no line of the fold, like `Look closely:`. The proof of a step by
   the change's own tests waits for accio to answer it (JetBrains/accio#212, #213, #214).
16. **A step is proven by the tests of the change** (2026-11-06). The opening of a step asked which tests of the
   repository reach its code within 3 calls: reachability, the impact of the change, and blind past the depth (an
   end-to-end test of the change 17 calls away). It now gives accio the test files of the change
   (`accio tests --tests`) and names only them, however deep, each with its way; the tests the change did not touch
   and "No test found within 3 calls" went, and a negative stands only on a complete answer. The graph stays accio's:
   the original issue measured 52 places at `19.7 s real / 99 s CPU`; on 2026-11-08 the warm plan on current HEAD
   `1994e826` took `3.58 s real / 10.49 s user CPU / 6.36 s system CPU` for 34 places. The cold value was not
   recorded. The review still takes accio's uncapped answer rather than adding a depth cap or a cache of its own;
   #191 remains open: it waits for JetBrains/accio#716 (the key of accio's store) and for the cost of the first query
   after a new tree, no longer for #490–#492 (JetBrains/accio#376, #191). That cost holds no other fact of the plan
   since decision 27.
17. **The plan is read ahead after a rewrite** (2026-11-07). A rewrite replaces every commit of a branch, so the plan
   the user opens next was cold. A commit of the table reads ahead the plans of the branches a review window asked in
   this run of the app, the 4 asked last, not of every branch the sync moved: it costs only what the user reviews.
   Below the app (nice 19), superseded by a newer commit, and with no store of Branch Deck's own: decision 16 stands,
   the memory of the plans keeps what it read, and accio's store (JetBrains/accio#348) makes the next plan fast. The
   branch of an open window is left to it: a window that joined a reading at nice 19 would wait for the plan on screen
   as long as the machine is busy, and a process cannot take its niceness back
   ([Prefetch after a rewrite](#prefetch-after-a-rewrite)). For the same reason a window that asks a plan the read
   ahead reads now does not wait for it either: that reading yields (decision 27).
18. **Three levels, each with its budget** (2026-11-08). On idea-1 IJAI-9025 (pull request #1512, 141 files) the
   reviewer read eight screens before the first diff: the description flattened, every rule of four specs whole, a
   table of a doc as pipes, 38 pairs of files, two "possible breaks" that were widenings. Every fact was there, each at
   its full detail at the top. The review now has three levels: the map (one screen: the shape, the contract in one
   line, what can break, the steps and their leads), the opening of a step or a group (its words, its contract, folded
   past 8 blocks, its facts), and the code. What a level has no room for folds with a count and a name, never silently.
   This narrows decision 13 ("nothing is muted of the author's words"): the words stay, each on its level, and the
   description of a pull request is whole on its Overview tab.
19. **A module is a fact of the plan, at the head reviewed** (2026-11-08). The new module of #1512 (69 files) showed
   as one line of a generated list and a badge inside the folded build files, while the plan knew it
   (`dependencies[kind=newModule]`). The module of every file is the nearest build file above it at the head reviewed:
   `ModuleRoots` read the checkout's HEAD, which a pull request is not, so the files of its new module fell into the
   module above. The plan names each module added, changed or deleted, its files by role, its lines, its folders below
   the packages its files share, the modules it newly uses and the plugins that hold it; a list of module directories
   whose every changed line names the new module is that module's wiring, at the end of its step.
20. **A large step reads as its groups** (2026-11-08). Step 1 of #1512 was one commit of 125 files and 232 stops, a
   flat list of names; its concerns joined 114 parts by the token `playbackState`. The groups of a step are a reading
   order, never a task: the contract first, a group per module in the order of their uses (a module another newly uses
   first), its tests at its end, a small module in the group of the module that uses it, the mechanical stops last; of
   one module of more than 25 files its folders. A step of the concerns keeps its evidence. The tree, the dividers of
   the diffs and the bar above them tell the same groups, with the part of each the reader saw.
21. **Markdown is Markdown** (2026-11-08). The window read GitHub's plain `bodyText`, so a description's headings ran
   into its sentences and its tables into lines; the brief quoted front matter and `refs:` lines as rules. The body is
   GitHub's Markdown, read by the one grammar of a body, which has tables; front matter, thematic breaks and lines of
   metadata are no prose, a table is a row per paragraph under its header.
22. **A break is a break** (2026-11-08). The two entries of Possible Breakage of #1512 opened `internal` and `private`
   functions to public, and their forms before and after read the same because the header had no reach. A change of
   the reach alone to a wider one, of a declaration no subtype may override, breaks no use: an addition, `widened`,
   "Opens wider"; the forms write the reach as the language does; "No use left outside breaks" stands only on Rust's
   verdict, muted, and why accio did not answer is one line above the map, since without it the whole review is less.
23. **How a change plugs in is a fact of the plan** (2026-11-08). On #1512 the review could not tell that the change
   adds two application services, a registry key and a content module: they sat in descriptors folded as build files,
   and the plan read only the dependencies of a descriptor. A reader of registrations here would be a second parser
   beside accio's port of the platform's reader, measured equal to the platform, so accio reads it (decision 12):
   `accio parse --descriptor --resolve --ref` at the base and at the head, one process per side, at once with the
   usages and the tests (JetBrains/accio#539). The plan pairs the two sides by what identifies each registration to the
   platform and keeps accio's answer for every class it names, a class the head lacks included; without an index the
   registrations still show with their classes unknown, without accio there are none, never a guess.
24. **A form says what the change did** (2026-11-10). On idea-1 `jna-one-copy` (d4913cec04b2a) the entry of
   `PluginClassLoader` read `PluginClassLoader(classPath: ClassPath, parents, pluginDescriptor: PluginDescriptor, …,
   libDirectories)`: a summary kept a type only as its last names (`List/Path`), so a generic type showed none, and the
   reader compared two lines of seven parameters to find `jnaModule`. A parameter keeps its type as the source writes
   it, for showing only: the forms still compare by the names, so a type written in other words is no change. The forms
   are structures and a change marks each parameter `added`, `removed` or `typeChanged`: a Kotlin one by its name, as a
   call may name it, a Java one by its place, as a call binds it, overloads by the most parameters they keep and one
   without a pair whole; the card tints them, says them to a screen reader and keeps a name on the line of its type.
   The text costs one rebuild of the summaries (`RULES_VERSION` 29), measured under a load of 28 to 59: the 12 blobs of
   that review (0.27 MiB) parse in 21 to 32 ms, lost in the noise of a 0.2 to 0.6 s plan; the 2707 blobs of a sync of
   217 commits of idea-1 (52 MiB) in 0.14 to 0.30 s, plus up to 1.2 s of blob reads, beside a graph of 1 to 9 s. So
   the summary keeps the text: a byte range into the blob would need the same rebuild.
25. **Whitespace is told by the tokens** (2026-11-11). The plan folded a change whose text without whitespace was the
   same: a space inside a string, `a - -b` turned into `a--b`, a `return` joined with the call of the next line of
   Kotlin went to the mechanical group, and the fingerprint of a unit, which keeps a reader's mark across plans, did
   not see a string's spaces change. A file of a grammar is compared by its tokens ([Equal by tokens](#equal-by-tokens)),
   the rule the diffs mark formatting by; the fingerprint reads the content of the tokens, their texts and the tree
   between them, so a line break that ends a statement is another change to it too. The first design named the
   places a line break counts (Kotlin, JavaScript, Starlark, never inside `()` and `[]`); the parsers answered
   otherwise: Kotlin reads a lambda on the line after `foo()` as its argument and one after `foo` not, a label only
   without a space before its `@`, JavaScript a `static` over a line break and an `async` not. So the tree of the
   parse went into the tokens and no rule of line breaks stayed. The review of that design found what a tree does not
   hold: the errors oxc and Roslyn report beside it (a line break before `=>` is a syntax error of the same nodes), so
   the errors went into the tokens as well; and that "the same without whitespace", asked before the tokens are read,
   was no consequence of "the same tokens" (a byte order mark), so what may stand between two tokens became a rule of
   its own, checked for every text. A Starlark file can now be `whitespace`: a call wrapped inside its brackets. A
   file of no grammar keeps the rule of characters. The second review found three ways a proof of the lines of a
   hunk said nothing of the change. Lines without a token had no tokens to differ, while the blank line they added
   changed the tokens around it (after the `\` of Starlark, before a `#!`): a range is asked with the code around it
   now. A hunk is a block of the diffs, whose lines end at a lone `\r` too, and was read by the lines of git, so
   below a lone `\r` the plan compared the line after the change: the plan reads the lines of the diffs everywhere
   (`line_diff::text_lines::TextLines`, which the diffs of the views read the scopes and the imports by too) and translates the lines of a summary, which are git's. And a blank oxc skips is not
   whitespace to an engine of JavaScript (U+0085, U+200B): it is an error in the tokens. A declaration paired with
   itself is whitespace only with every line its blocks change, which may reach past it.
26. **A declaration that moved is moved, and folded only where its place means nothing** (2026-11-11). A function
   that stands at another place of its file with the same code had no name: it was a change of behaviour that a
   reviewer read line by line to find nothing (before the whitespace of a declaration was asked of every line of
   its blocks it was folded as "Whitespace only", which it is not either). A paired declaration of the same form
   moved when every line of it was deleted in blocks of old lines alone and added in blocks of new lines alone, with
   the same content of its tokens on both sides (`Sides::same_code`: the tokens and the tree between them, without
   what opens before the first and closes after the last, which the place changes). It is asked before whitespace
   and is never whitespace. A statement that moved inside its function is another sequence of tokens, a change of
   behaviour; a function that moved with a changed line too.
   The move is the mechanical kind `moved`, folded as "Moved only", only where the place of the declaration has no
   meaning (by the rules below, the index's since 2026-11-14); elsewhere it is a unit `behaviour`, read. The first version folded
   every such pair, and the review of the lane found what principle 3 forbids: a Kotlin property moved below the
   property that reads it (a null in the constructor), an enum entry (its ordinal), a `const` of TypeScript below
   its use (a `ReferenceError` as the module loads), a Rust function above the `macro_rules!` it calls, all "Moved
   only" with no stop. So the fold asks two things. The lines that moved are whole declarations whose place has no
   meaning and no other code: a function, a type or a type alias of Kotlin, Java, C# and Rust, which name their
   declarations whatever their order; of TypeScript and JavaScript a type alias and a hoisted function, never a
   function a `const` holds, a class or an enum, which exist only from their line on; nothing of Starlark, whose
   file runs from its first line to its last; never a value, a constant, an enum entry, a macro. And between the two
   places stand only whole declarations beside them that they may cross (not a macro or a module of Rust, an enum
   entry, an overload of the same name of TypeScript), with blank lines and comments: an initializer block, a
   statement, the end of an `impl` and the start of the next are code a fold does not cross. Where the rule does
   not know, the answer is a stop: a function of Kotlin across an `init` block is read though no order of the two
   means anything.
   A decorator of TypeScript and JavaScript gives a place a meaning of its own (the second round of the review): the decorators of a class are evaluated and applied in the order of its members, each a
   call of the program's code, and a framework that registers what they see keeps that order. The route `:id` of a
   NestJS controller moved above `search` and `stats` takes their requests, and the plan folded it as "Moved only"
   where the released `brd` read it. So lines that moved with a decorator (`@` is no other token of the two
   languages), of a method or of one of its parameters, are read; a method without one may cross decorated
   methods, whose order among themselves stays. No such order is defined for the annotations of Kotlin, Java and C#
   or the attributes of Rust. A method named by an expression (`[key()]() {}`) is no declaration of a summary, so
   its lines are a change of its class.
   The kind is of a unit alone, never of a file, and stays in the mechanical group. The word is the one a diff has
   for the lines that moved ([Diff View](diff-view.md#marks)), found there from the lines alone and never quiet;
   the plan asks its declarations, by their tokens.
   Since 2026-11-14 the rules are accio's (`accio moves`, `reordered`: each declaration a change put in another order
   among those of its owner, `order: "free"` or `"matters"` and the rule that decides it, `extract::order`), ported
   from the ones above, so every tool reads one answer: the plan folds a pair that moved where a declaration of free
   order holds its name on both sides and its blocks add no other code (`units::FreeOrder`). The plan of git alone
   reads the pair; the index is asked beside its other queries, only where a pair moved, in the query the diffs of the
   pair ask, and the plan it answered tells its story again with the fold. The cases of the rules above, asked of the
   accio of a machine, fold the same pairs (`a_moved_declaration_is_folded_only_where_the_index_says_its_place_has_no_meaning`).
   On idea-1 the plans of 91 ranges of a commit or of five (the commits of e8b5bb3d..008a0a18 and of the history
   before it whose files move lines, and the six where accio answers reorders) have the same units with either
   build, and neither folds a pair: a declaration that moved as it was is rare there, and where accio says one moved
   freely its lines changed with other code.
   A diff names such a move too: "Moved total from line 4 · order does not matter" ([Diff View](diff-view.md#marks)).
27. **A fact of the plan shows when its query answered** (2026-11-12). The plan asked the index four queries at once
   and waited for all of them: the usages, the registrations and the entry points answer in seconds, the tests of the
   steps are cold after each new tree of a branch and then take a minute or more on a loaded machine. The reviewer
   waited that long for the uses left outside, which the tests have nothing to do with. A cap, a deadline or a cache
   of accio's answers would hide the cost and give a plan that depends on the load (decision 16 stands). So the plan
   is sent as it stands, each time with what it still waits for (`PlanWait`): before the index answered (first
   without the modules, a query of the index since decision 30, then with them), once every answer but the tests is
   in, and whole. The tests query starts with the others, on a thread of its own for the whole reading, and is
   applied last; a reading whose tests are no query of the index (no test in the range) has no such stage, decided by
   what is asked, never by which thread ended first. Rust marks each step whose code is asked (`StepTests::awaited`),
   so the page says "Finding its tests…" only where an answer will come: a step of prose says nothing. Only the plan a
   reading ends with is kept in the memory or printed by `brd`.
   Two readers of one plan: the leader of a reading publishes each stage beside its flight, and a window that joins
   it gets the latest at once and each later one as it comes, where it used to get nothing until the end. And the
   read ahead, which asks accio at nice 19, yields to a window that asks its plan: the window would otherwise wait
   for the slow query at the lowest priority while it is on screen. The reading ends without a plan, as one whose
   caller went away, and the rule that the first joiner reads again makes the window the leader at the priority of
   the app.

28. **What is left to read is proven, the author's word is the author's** (2026-11-13). A reviewer with twelve
   overnight pull requests of one author wanted to drop the refactorings first. The kind of a pull request could be
   guessed from its title, its labels or an LLM, and a guess is wrong where it matters: a "refactor" that changes one
   body. What a diff leaves to read can be proven, and was already, file by file: the marks pass formatting, renamed
   names, imports and moves, and each file counts its stops (`DiffReading`). So a range sums those counts by the role
   of each file (`RangeReading`, the same count as the badges of its files, never a second model of the diff), names
   what no proof can be made of (binary, no grammar, a rename the index did not prove), and says the kinds of proof
   that passed the rest. The verdict is a fact: nothing to read, tests only, docs only, or what is left; never
   "feature" or "fix". Labels and the conventional type of a title are words of people: shown as such, read from a
   closed list (refactor, tests, docs), and checked in the one case a diff proves: a refactoring that leaves code to
   read. A fix or a feature is never checked; "; unchanged" at the end of a title says nothing. No setting, no LLM,
   nothing written to GitHub.
   The reading is under the default whitespace policy, as the plan reads its pair: a window on another policy may count
   its badges otherwise. The layers of a stack are one read, one process a phase (a `diff-tree --stdin` of their
   lists, one `cat-file`), then the index layer by layer; a plan per layer would read each layer's symbols and ask the
   index four queries each. The plan asks the index of its renames last, after its own queries: the window asked them
   already as its diffs ended, and the memory of the answers (`ANSWERS_CACHE_BYTES`) answers the plan without a query.
   A stack opens on its first layer to read; a layer with nothing to read folds in the overview of All Changes with its
   proofs and its Approve, and ↑/↓ pass it; the column says what each layer leaves to read, so it shows why. A label the
   diff proves wrong is said by its own chip in the warning tone, never by a second chip that repeats the count the
   verdict already says.

29. **What the waiting requests leave to read is read ahead** (2026-11-13). Decision 28 proved what a pull request
   leaves to read, but only once its window fetched it, and the reviewer of a morning of requests chooses before
   opening any. Each listing now reads the waiting requests ahead in one read for all of them: one fetch of every
   missing head, one `rev-parse` of the merge bases, one `diff-tree` of every diff; a read per request cost 4 to 5
   times more. It asks no index, whose query of a tree far from it costs tens of seconds (JetBrains/accio#777): a
   rename across files waits for a review window instead of a workaround here. Its refs are apart from a window's
   (`ahead/`), so the two never wait for each other's lock, and the prunes keep the refs of the requests that wait. No
   row moves by its verdict: the order is how long each waits, and a list that reorders as answers come is read twice.
   A final reading is kept on disk as well as in memory ([Read ahead of the waiting requests](#read-ahead-of-the-waiting-requests)).
30. **The modules of a review are accio's** (2026-11-14). The module of a file was the nearest directory with a build
   file in a walk of Branch Deck over the trees of the head (`ModuleRoots`, decision 19), its state by the build files
   the commits touched. accio reads the build files of a revision for every tool (`accio modules --paths`, answer
   revision 1), by the readers of JPS, Bazel, Cargo, npm, Go, Python, Maven, Gradle and MSBuild, so the plan asks it at
   the head and at the base, one process a side beside the reads of git: the module of a file is its root at the head,
   or the deeper root of the base (a module the commits delete); a root of the head alone is added, of both changed, a
   build file renamed included; the name is the one the build files give. Without both answers every file is of the root
   of the repository: accio is installed, no walk of Branch Deck stands in for it. On idea-1 `e8b5bb3dd..008a0a1848`
   (2801 files) the two agreed on 2747 paths at the head; accio was deeper for 52: 23 under the Python project of
   `pydevd` and 1 under that of `helpersTests` (right), 28 under a `go.mod` of test data, which split the test data of a
   module into modules, and shallower for 2 under `node_modules` (right: a dependency). accio fixed the 28 in its own
   reader, with no filter here (decision 2026-11-14-fixture-manifest-no-root of accio, JetBrains/accio#782, 0702f80c0,
   `answers.modules` still 1): a build file read for its name alone in the test data of a JPS module is no root. They
   answer their module (21 `goland/intellij-go/impl`, 7 `language-server/lsp.test`), and the plan of the range
   (`brd review-plan --no-cache` with the accio before and after) has 427 modules instead of 441, 38 added instead of 52;
   of its 270 steps, "the new type system replaces GoForStatementSpecChecker" has 3 groups instead of 7 (the two modules
   and a mechanical one), "restore the version fixes of a range over an integer or a function" one module instead of 7;
   its units, concerns, brief and order are the same.
   The two queries run at once with the git reads of the plan (their times below). The base of Since Your Review is the
   start of its scope, and the reviewed tip where its carry conflicts: the plan reads the new and rewritten commits one
   at a time then, and the branch base would add again a module the reviewer read. **The plan of git does not wait for
   the modules.** The first cut sent its first stage once both answered. Measured on idea-1 with `brd review-plan
   --no-cache`, 25-commit ranges of trees accio had not read, at a load of 27–46 on 18 CPUs: git read the plan in
   1.2–2.7 s, the modules answered cold in 13–52 s, so the first plan came at 15–53 s; warm they answered in 1.0–4.8 s.
   So the plan of git is sent at once with no module (`PlanWait::Index`), then again with them: the units are read once,
   and only the concerns, the brief and the steps are told again, which costs 0.02–0.5 s on those ranges (the first plan
   at 1.4–3.1 s cold). On the 2801 files of `e8b5bb3dd..008a0a1848`, at a load of 56–62, git took 22–37 s and the
   telling 23–50 s each time: the first plan comes no later, the plan with the modules one telling later, of a reading
   of about 500 s. A plan that tells its story once by which thread ended first was rejected: the stages would depend on
   the load, and the same range give two kinds of first plan. The usages and the moves need no module, so they are asked
   as soon as git read the plan, beside the modules; the tests, the registrations and the entry points are of the
   modules (the steps are), so they are asked once those answered. Measured on six other cold 25-commit ranges of
   `e8b5bb3dd..008a0a1848` at a load of 45–71: while the usages waited for the modules, the plan with them
   (`PlanWait::Tests`) came 0.2–46 s after the modules answered (46 s where `accio references` was cold: the modules at
   24 s, that plan at 70 s); asked beside the modules, 0.03–1.8 s after them (a cold usages query answered at 8 s, the
   modules at 22 s). The plan whole still waits for the tests, asked after the modules, and came at 15–88 s on those
   ranges.
31. **A body changed in a rename no index proved says the rename** (2026-11-14). On a pull request that only renamed a
   private helper (`return sumOf(entries)` to `return totalOf(entries)` in two functions), without an index each call
   stood under "balance — body changed" while the header of the same review said "4 changes to read in 1 file · 1 file
   not proven": "body changed" reads as a change of behaviour, and the only change there is a name whose rename the
   index did not prove. A unit `behaviour` whose every changed line is a run `Renamed` of a name that is not local, not
   proven, now carries the renames and what they wait on (`ReviewUnit::renamed`, `checking` while the index is asked,
   `notProven` where none answered), read from the marks the reading of the plan proves (`renamed_uses.rs`), so the
   heading says what the header says of the same file: "balance — only renamed sumOf → totalOf, not proven". It is a
   word of the unit, never another kind: the concerns, the brief and the steps read the body as they did, and a plan
   the index answers drops the word without telling the story again. A rename the index confirmed makes its lines quiet
   and leaves the heading as it was; any other answer (uses outside, another meaning) and any other change of the body
   keep "body changed": more than a proven rename is read.
   The declaration of the helper itself still stood as two units, "totalOf — new · sumOf — removed". Where the file
   declares the rename and the index has not proven it, the two are now one unit named by the new name with its old
   one (`ReviewUnit::renamed_from`, "totalOf — renamed from sumOf, not proven"): the keys of the old side read as
   renamed (`units::renamed_key`), so a class renamed pairs its members too, and only where the code is the same but
   for the names the diff renamed (`same_but_names`), since the diff calls a container renamed whose member changed a
   rename all the same. That is a change of the units, not a word on one, so the plan reads the renames again with the
   answer of the index, while the tests are asked, and tells the story again where the pairs changed (the index proved
   one: the two are added and removed, as with an index before). A function removed and another of the same code added
   in its place is a rename to the diff, and so one unit.

31. **An approval of a layer counts once it goes into master** (2026-11-14). Your Turn groups a chain of someone else's
   pull requests into one stack, and Review Stack approves the layer shown; the real case is a chain of 12 in the
   monorepo, `parts/33-…` into `parts/34-…`, only the bottom into master. Read in the sources of Patronus (8d0c5c42d,
   `service/service-patronus/services-impl/…/service/`): a Safe Push from a comment goes into the base of its pull
   request (`github/impl/GitHubCommandExecutorImpl.kt:148`); a base that no protected group of the repository names
   refuses the start, "does not have checks configured" (`robot/impl/RobotServiceImpl.kt:1646`, `:1470`), and no group
   of the monorepo names a `parts/…` branch (`settings_global/instances/repositories/RepositorySettings.kt`). The
   approvals are those of that pull request alone (`review_check/impl/OwnershipReviewApprovalCheck.kt:113`,
   `GitHubOwnershipReviewDetailsLoader.kt:16`), checked once at the start on the paths of all it lands, `target..head`
   (`orchestrator/impl/core/OrchestratorContextBuilder.kt:741`, `:770`), and the latest review of each reviewer counts
   whatever commit it was on (`GitHubOwnershipReviewDetailsLoader.kt:47`); only GitHub's dismissal of stale reviews
   takes one back. So the approval of the bottom counts for its own Safe Push and for no layer above it, and the
   approval of a layer above counts for nothing until its base is master, then for all its Safe Push lands, the layers
   below it not yet landed too. Approve says so (`domain_policy::approval_landing`) and stays enabled: the approval
   waits on the pull request. Refusing it, or retargeting the layer, was rejected: the approval is the reviewer's
   judgement of that layer's own diff, still true once it goes into master, and the base is the author's.
32. **An agent reviews by the plan, never line by line** (2026-11-21). The skill taught no review: an agent asked to
   review a commit had its patch alone, where a wrapped call and a function at another place read as changes, and
   nothing asked it to say that a change holds no change of behaviour. The skill now teaches the review by
   `brd review-plan`: its `reading` first, its `units` in their order, the mechanical ones passed, the rest read, a move
   read where it stands now, no removal skipped, and a report of the changes of behaviour alone, or that there is none.
   It adds no fact and no second model of the diff: it reads what the plan proves of each unit, and the marks of each
   line stay out of the output of `brd`
   ([Quiet Changes](../../openspec/specs/commit/quiet-changes/spec.md), non-goal), so the skill names no tool beside
   brd. Its test reads the kinds from the schema of the output: a new kind of unit fails until the recipe says whether
   it is read. What the recipe cannot say yet is what is left to read in one unit: `reading` sums by role, so a unit of
   a rename the index proved is read all the same.
33. **A declaration moved to another file says where, before anything folds it** (2026-11-21). A function moved to
   another file was two units, "formatTotal — removed" in one file and "formatTotal — new" in the other, each read
   whole; a function extracted into a new file a removal beside the new file, one moved out of a file the commits
   delete an addition beside the deleted file. Nothing in the plan tied them, so neither an agent reading `brd
   review-plan` nor the window could (JetBrains/patch-splitter, a splitter by lines, shows a block moved verbatim as
   one move). Now the unit of each says the other place (`ReviewUnit::moved_to` of the removal, `moved_from` of the
   addition: the file and the line of the name there) where exactly one declaration of one side alone before the
   commits and one after them, in two files, have the same content of their tokens, the comparison a pair moved inside
   its file gets (`Sides::same_code`). A new or a deleted file is a place by its outermost declarations, as a file
   that stays is by the outermost declaration of one side; its unit, taken whole, says nothing. The pairing is pure,
   from the tokens the fingerprints read: `accio moves` lists the declarations it found moved whole (`moved`), but
   asking it of every plan with a removal would add a query to plans that ask none, its answer comes after the plan of
   git, and a plan without an index would know no move; what the plan of git can prove needs no oracle. A code of two
   places on a side says nothing (a word on two files must not guess), nor a move with a changed line, nor a move
   inside one file, which the diff of the file marks already. It is a word, not one unit: the units, their order and
   fingerprints, the story and what is left to read (decision 28) are those without it; one unit read at its new
   place, then a move whose body changed with the diff of its body, are the next steps. Measured
   ([Review Units → Measurements](../../openspec/specs/branch/review-units/spec.md#measurements)): of 539 removals in
   the 94 ranges of idea-1 of the lab 5 are such moves (42 lines), 4 of them into a new file; of 154 in 10 commits of
   this repository that move code between crates 80 (700 lines); all 85 are moves, 11 read by hand, and the units are
   those of the plan before.
34. **One unit of an exact move comes next; a move with a changed body waits** (2026-11-21). In ordinary history an
   exact move between files is rare ([Measurements → Moves between files](#moves-between-files)): 15 of 600 commits of
   idea-1 hold one, 46 of 981 removed units, 41 of the 46 into a new file, and a declaration of the same name with
   other code in another file is about a third as common (16, a lower bound). So the next step is the window: the two
   places of an exact move read as one unit, at the new place. A move whose body changed, read as the diff of its
   body, and a positional bridge of the marks over the lines between two runs of a move wait: they serve a case rarer
   than the exact move, which is rare already.
35. **No signal of lost work** (2026-11-21). A body replaced by a marker of no implementation, a test removed while its
   subject stays and a test disabled were measured ([Measurements → What was lost](#what-was-lost)) and are not built,
   a decision of the user. The first never fired true. The naive forms of the other two are false nearly every time
   (none of 20, 3 of 24), and their forms that are true fire 3 times in 3000 commits, each the declared purpose of its
   commit, which its message says already. The monorepo mutes its tests mostly on CI, outside the code: a silent
   signal would not mean that nothing was muted.
36. **A move is read once, at its new place** (2026-11-21). The window showed an exact move twice, "formatTotal —
   removed" in red and "formatTotal — new" in green, the same code read twice, and a function extracted into a new file
   was a removal beside a new file that said nothing. Now the new place says where the code came from ("formatTotal —
   moved from Orders.kt"; a new file, above its lines, what came into it, each other file once: "parseTotal and parseSum —
   moved from Orders.kt", past four names the first three and a count whose hover lists the rest, as every list of the
   app is cut; the measured top case moves ten in one commit), and the old place, where it
   holds the move alone, is one row of the kind "Shown in Imports only" already is: "Moved formatTotal to Report.kt",
   which opens the section of the new place, another step by its number ("in step 1"), in a fold the words of the row,
   a cut list in full in its hover.
   Rust decides what holds the move alone (`UnitSlice::moved_out`): the blocks of a unit `removed` change the old side
   as removing the declarations that moved would, blank lines aside, so a deletion the comparison slid by a closing
   brace counts too; a deleted file holds only its moved declarations and its imports and package line, its comments
   going with it. Anything more at the old place (a constant that moved nowhere beside the function, a block that adds
   the code that came in) keeps its lines under "formatTotal — moved to Report.kt": in a file that stays the row stands
   for no line but blank ones that the new place does not show. One unit in the plan was checked and rejected: the
   removed unit's id and fingerprint, which a tour and a mark of the reviewed key on, would go; a section shows one
   slice of a unit, so a unit of two files has none; and a move into a new file would fold every removed declaration
   into the unit of that file. So the units, their order, the concerns, the steps and their coverage are those without
   the move, and each place stays in the step of the commit that wrote it: a copy in step 1 and the removal of the
   original in step 2 is a row in step 2 that names step 1. A range that holds one place alone (the commit of the copy
   shown alone, Since Your Review of the removal) has no move in its plan, and its removal is read. What is left to read
   counts as the diffs count it (decision 28), no second count: the header still counts the block of the old place,
   which the marks of its diff keep a stop (a move between files is a label at both ends,
   [Quiet Changes](../../openspec/specs/commit/quiet-changes/spec.md)), while N and P pass the row as any row of a block
   another section shows. The place of a move names the unit that shows it (`MovedPlace::unit`), so the row finds the
   section of the new place without a guess by its lines. Where the note of the marks of the move starts the block of
   the heading, it names the line of the other end alone ("legacyTotal — moved from Legacy.kt · line 4"), as a rename
   the heading names says its sites alone; the card of a name says "Moved from Orders.kt". `brd review-plan` prints
   both facts, schema 40. A section of rows alone (the place two functions left beside blocks another section shows)
   shows rows side by side of the same words and section as one, and the row of the place a move left is its section's
   own (`SectionUnits.held`): the jump from the note of the move at its new place lands on it, never on a row of
   another section of the file that names that one. Measured on the 15 idea-1 commits of an exact move, 19 of 46
   removals read as a row ([Moves between files](#moves-between-files)).
37. **A file split into modules is moves** (2026-11-27, issue #281). The split of `crates/search/src/lib.rs` of accio
   into modules (`mod x; pub use x::*;` in the root, `use super::*;` atop each module) read as 62, 35 and 75 removals
   beside new files, of which 56, 35 and 71 said where they went, and no place it left was nothing to read. An agent
   looked for the kind `moved`, which is the reorder inside a file; the skill now tells the two apart. The causes, each
   fixed where the plan decides it:
   - `pub fn files` and the new `mod files;` were one pair of the key `.files`: Rust keeps a function and a module of one
     name in two namespaces, so a module pairs only with a module (units and API).
   - The lines `impl X {` and `}` belong to no declaration (the summaries declare no `impl`), so the removal of a type
     with its `impl` held "something else". The plan reads the `impl` blocks of Rust from the tokens
     (`Sides::impls`); one whose members all go goes with them, and a member moves with the code of the header of its
     `impl` (`MoveEnd::within`): from `impl Area for Shape` to `impl Shape` is no move. A module whose members all go
     (an inline `mod tests` made `mod tests;`) goes with them too, and the methods of a removed type go with it.
   - A block that removes the moved code and adds `mod answer; pub use answer::*;` belonged to the added module, and
     the removed declarations had no block. Such lines are the skeleton of the move (a module whose file is one of the
     change, an import, a name passed on), and the block is the move alone held by the module's unit. A `pub use` the
     block removes goes with the move only where a file the change adds holds it, as a call of a macro does: it may be
     API, and one that went nowhere is read.
   - A test of `mod tests` was no place of a move in a new or deleted file: the places are now the declarations that
     stand in modules alone, the members of a type still part of it, and a deleted file holds a module of no code of
     its own by its members.
   - Two places of one code (`fn total` of `impl WideAnswer for SearchAnswer` and of `FilesAnswer`) were no move: the
     header of the `impl` tells them apart, and else what each is a member of (`MoveEnd::member`).
   - The 22 declarations that a commit made `pub(crate)` before the split were moves of the split alone. The user
     decided that a move whose reach changed is a move that says so: the same code but the modifiers of the reach
     (`Sides::code_but_reach`: `pub(…)` of Rust, the modifier keywords of Kotlin, Java and C#, never `export`, which
     is no reach of a declaration), paired only among the places left after the same code and by their member, is
     `visibility: true` at both places, "moved from scope.rs, visibility changed".
   - Three calls of `answer_metadata!` beside the moved code are code of no declaration: a line that is an item of its
     own (its brackets close on it, it ends with `;`) goes with the move where a file the change adds holds the same
     code as often.
   A new file of moved code alone is still read once, at its new place (decision 36); the decision of the user. What
   stays read: a module renamed on the way (`scope_shape_tests`); the API follows `pub use` since (decision "A Rust
   re-export keeps the path of the API" of the table above). Measured in
   [A file split into modules](#a-file-split-into-modules).
38. **A changed body says nothing beyond its lines and its tests** (2026-12-02). What a unit `behaviour` could tell
   beside its lines was measured before anything was built, by the gate of decision 35: a fact is built only where at
   least 12 of 20 firings read at random tell the reader what the red and green lines do not
   ([Measurements → Facts of a changed body](#facts-of-a-changed-body)). None passed, and none is built, the decision of
   the user and the lead on the measurement:
   - **The calls of the body by name** (the callee names of its calls in the summaries of both sides): a change fires
     in 44 % of the `behaviour` units of 600 commits and 62 % of the 94 ranges of the lab, but a name of a callee
     changes only on a changed line, so the fact repeats a line the reader sees; 1 of 20 told more, a body lost in a
     rewritten block of 637 lines. Decided by name it was a guess besides (decision 12).
   - **The same line, another callee**, by accio's resolver (`accio dump --types` at the parent and at the commit, the
     call sites of the lines the diff leaves paired by line and column): what it finds is a migration (an inherited
     member replaced by a field of the class, JUnit 6), a move of the callee or of its owner, or a callee whose
     parameters the commit changed, the fan-in of its new form. A real change of target, through the type of a
     receiver another file changed, came out once in 35 random commits, and in none of 14 that change the import of a
     called name; 3 of 20 read told more, 2 of them that fan-in, which the API has where the callee is API. The two
     dumps cost 21 s of wall and 32 s of CPU per commit (median, a commit of two files), 54 s and 42 s for one of a
     dozen, and 18 minutes for one side of a commit of 672 files.
   - **Contract annotations** (`@RequiresEdt` and the other thread and lock annotations, `@Nullable` and `@NotNull`,
     `@Deprecated`, `@Throws`, Rust `#[must_use]`), planned as a change of form asked of the fan-in: 12 units in 9 of
     600 commits change one, and 1 unit in the 94 ranges. Of the 12, `@Deprecated` added to a base class in the commit
     that migrates its subclasses is the one whose uses left outside would say more; the others are private functions,
     overrides, a contract made weaker, or a unit already `shape` by its parameters. Every other change of annotations
     (15 % of the `behaviour` units of the commits) is a mass edit, `@Test` of JUnit 6 and `@ChecklistItems` first: 0
     of 20 told more. A Rust contract would need a field of the summaries besides: they hold no reference of a built-in
     attribute (`#[must_use]`, `#[inline]`; `BUILTIN_ATTRIBUTES` of psi-syntax), by design.
   The measurement met four wrong answers of accio's types, filed: a local of a `try` whose `catch` returns has no type
   (JetBrains/accio#1917), a tie of overloads drops the inherited one the argument takes (JetBrains/accio#1918), a loop
   variable over `mapTo(mutableSetOf()) { … }` is `Long` (JetBrains/accio#1919), the members the compiler generates
   (`copy`, `entries`) have no callee (JetBrains/accio#1920).
39. **No "entered by" of a step's changed code** (2026-12-02). The plan names what enters a module the change adds
   ("What enters a new module" of the Ledger); for the code a step changes, the nearest declarations a plugin descriptor
   registers (a service, an extension, an action, a listener) were measured before anything was built, by the gate of
   decision 38 ([Measurements → Entries of a step's code](#entries-of-a-steps-code)). In 40 commits a walk up the callers
   (`accio impact`, depth 4) finds such an entry for 25 steps, but 6 of 20 read name a way to try the code (Go to Test,
   the inlays of an editor, a startup activity, a row provider, a diff tool); 7 were hubs, a service everything goes
   through or any consumer of shared code, and 4 the unit's own class, which the diff names. Cut by rules that need no
   guess (the unit's own class is none; a walk cut at its limit or reaching more than 6 entries is shared code; a
   service whose interface more than 20 files outside tests use is a hub), the entries keep 19 steps and every one of
   the 7 hubs goes, but 7 of 20 fresh firings name a way to try the code: what is left is mostly a service of the same
   module, which tells no way in. Not built, the decision of the user and the lead on the measurement; the entries of
   a new module stay. A place written `<commit>:community/…` lost its `:c` (JetBrains/accio#1921); the census asked
   `--ref <commit> --at <path>:<line>`.

## Review Rounds

A round of polish: a real review, what looked wrong, the class of the defect, the change that fixed the class.

| Date | Range | What looked wrong | Class | Fix |
|---|---|---|---|---|
| 2026-10-31 | idea-1 `accio-search-policy`, 5 commits | `dotnet/.codex/config.toml` under Mechanical → Deleted, though it is the change of five other configs | a deletion folded as noise | c60b21a1b |
| 2026-10-31 | the same | the tree lists folders while the diffs tell the story; one task is scattered over five folders | the two sides of the window disagree | concerns ([Next](#next)) |
| 2026-10-31 | idea-1 virtual branches | the first concerns joined a branch into one: single tokens chained singletons, prose blocks shared words | soft evidence chains (single linkage) | cosine of rare tokens without the unchanged words, a token bridges no two concerns ([Review Concerns](../../openspec/specs/branch/review-concerns/spec.md#measurements)) |
| 2026-10-31 | the lab: 739 tangled ranges of four corpora | purity below a group per file: `uses` from a body change, words of prose and comments, names of libraries joined tasks; 28 ranges crashed | evidence that is no evidence; a loop in the Rust path resolver | `uses` from a changed form only, tokens from code the change declares, the rest off; 5c20eed6 |
| 2026-10-31 | the `review_concerns` template | the guide, cut by two concerns, showed whole in the first one: its unit of a file of no language is a slice the story shows whole | a whole slice ignores the blocks a concern holds of it | a part with its blocks lays them out as a section, the other blocks one row "Shown in grep → accio" ([Review Concerns](../../openspec/specs/branch/review-concerns/spec.md#in-the-review-window)) |
| 2026-10-31 | the screenshots of the window of ec08de74 | a guide with its two renderings was the concern "Root"; a block of a Markdown file in a concern got the heading "guide.md" under the header that names it | names that say nothing | a concern of one file is named by it (`file`), a file of no parsed language gets no heading (this change) |
| 2026-10-31 | the dependency badge in the window of ec08de74 | the files of a module sat in a concern, so the badge of its new dependency fell to the build file inside the collapsed Mechanical group | a consequence filed away from its cause | a build file follows the code that needs the new dependency, a file of imports alone the declaration it imports, as a generated file its source; the badge shows on the row of the concern, else on the Mechanical group (e0afac588) |
| 2026-10-31 | idea-1 `startup-tool-window-place`, 4 commits | the restart story cut into the concerns "again" (joined by `does`) and "side" (`kept`, `answers`), the first concern named `activatesprojectviewonstartup` | the words of prose and the fields of a schema taken for names; a token named in lowercase | of a config no key of a field, of a sentence a config or a string quotes only its compound names, an indented line of a text file prose; a token named as written, a whole identifier before a part ([Review Concerns → Measurements](../../openspec/specs/branch/review-concerns/spec.md#measurements), this change) |
| 2026-11-02 | idea-1 `terminal-split-url`, 1 commit | the Look closely callout asks about "the guards against a false merge", the guards themselves sit in the overview's "More: The rest" without their question | a list written right under a run-in Look closely taken for the story again | the question keeps the list or code right under it, no blank line between ([Commit Row](../../openspec/specs/commit/commit-row/spec.md), this change) |
| 2026-11-02 | the same | 12 steps named by identifiers: the joiner, the core of the fix, under `TerminalOffset`, the way of the markers in three steps, 7 steps of tests and helpers; the facts of a step in the contents 6 lines of names | the author's parts of a commit alone ignored: its concerns were its steps | the steps of the message (decision 14, [Review Tour → Steps of the Message](../../openspec/specs/branch/review-tour/spec.md#steps-of-the-message), this change) |
| 2026-11-02 | the same, the window | the message of the commit lay on the grey gap between the file cards under a white band of the bar of the step, "sawn in half"; while the diffs loaded it lay on white; its chips and its Look closely callout had no surface | words of the author on the canvas, not on an island | the overview and each opening are cards of prose, the column of the diffs one canvas with the bar on it, the overview's card from the first frame ([UI Theme](ui-theme.md), this change) |
| 2026-11-02 | 194 steps of 46 one-commit ranges (idea-1, this repository) | after the tests became one count, the new API of a step still listed every name in the contents: 8 steps add 5 to 19 public declarations | a list in the contents cut by no rule | the new API and the new links between modules follow the rule of every list there ("Cache, Reader, Store and 16 more"), the opening names them whole (this change) |
| 2026-11-03 | idea-1 `terminal-split-url`, the opening of step 2 | "No test reaches" named the four data-class fields the step adds, which four test files of the change read; `tests --at` of a primary-constructor `val` answers `unavailable` (JetBrains/accio#189), `references --at` complete with no hit (#215) | an answer accio could not give read as "none" | a place accio finds no declaration at is neither reached nor unreached, its usages unknown (this change); the proof of a step by the change's own tests waits for accio (#212, #213, #214) |
| 2026-11-04 | the same, the openings of its steps | step 2 named 55 declarations and "215 existing tests" through hubs; the core of the fix, a new file, had no fact; its new test file counted as tests it did not touch | a walk of reachability shown as the proof of a step; a new file no code and no test of the change | the opening names the test files of the change (step 2: three), counts only the tests it did not touch that call the code, names no code a cut walk left unknown, asks a new file's declarations; the step of the tests proves step 2 (this change) |
| 2026-11-06 | the same | the proof of a step was the tests of the repository within 3 calls: the joiner's 97 tests of the change, 23 of them end to end, were not seen past the depth | reachability shown as the proof of a step | the step asks accio with the test files of the change given, at any depth, each test with its way; untouched tests and the depth went (decision 16, this change) |
| 2026-11-08 | idea-1 IJAI-9025, pull request #1512, 2 commits, 141 files, in the app through Peekaboo | eight screens of prose before the first diff; the new module `view.gui.media` (69 files) visible only as a line of `bazel-generated-file-list.txt` and a badge in "Build files (11)"; step 1 a flat list of 125 names; 38 pairs of files as "New links between modules"; two widenings as Possible Breakage, their forms alike; "Adds window, windows, `…`" of test names; the description flattened; two application services and a registry key nowhere | full detail at the top; the shape and the plugging in of a change no fact of the plan | the map, the modules at the head reviewed, the groups of a large step, the module edges, widenings as additions, the Markdown body, the registrations from accio (decisions 18–23, this round) |
| 2026-11-08 | idea-1 IJAI-9025, pull request #1512, 2 commits, 141 files | What Changes was a wall of text: the front matter of a spec (`---`, `targets:`, `- ../../path.kt`) quoted as a rule, its `---` visible; a map of the specs that own a topic, a table of a doc with one added row, quoted as one paragraph of pipes; a line `refs: flow:x, spec:y, flag:z` quoted whole for one added reference; whole paragraphs where one sentence changed | metadata and tables read as prose; a whole paragraph shown for one sentence of it | the front matter no part of a block, a thematic break and a line of metadata no paragraph, a table a paragraph per row under its header (none of a doc), the filter of prose for every kind of file, the excerpt of every changed paragraph of two sentences or more ([Review Tour → Brief](../../openspec/specs/branch/review-tour/spec.md#brief), this change) |
| 2026-11-10 | idea-1 `jna-one-copy`, 2 commits, in the app | Possible Breakage showed the constructor of `PluginClassLoader` without its generic types (`parents`, `libDirectories`) and nothing marked of the added `jnaModule`; a name wrapped apart from its type; the line of its place left a `·` at its end; "No use left outside found, the search stopped early" | a type kept only by its names; a diff of two long lines left to the reader | the types as written, a mark per parameter, each `·` bound to the part after it (decision 24, this change) |
| 2026-11-12 | the `review_parts` template, the lab | the step of the concern of a function a commit adds and calls titled `probe`; a concern the uses of `has_mutual_reference` joined three times named `mutual` | a name says which identifier joined, not what was done to it | what the concern does to the declaration of its name the verb of its title ("Add probe", [Review Concerns](../../openspec/specs/branch/review-concerns/spec.md#requirement-order-identity-name-a-concern-says-what-it-does-to-its-name)); naming by the declaration of more joins and a verb from the tokens alone were measured and rejected ([Measurements](../../openspec/specs/branch/review-concerns/spec.md#measurements), this change) |
| 2026-11-17 | idea-1 `air-declared-tree`, step 4, in the app; 3000 commits of idea-1 that change a `BUILD.bazel` | the hand-written `rust_tool_binary` of `jscpd-test/BUILD.bazel`, whose new dependency is what the step does, folded as "Build file" with nothing to read, though its owner is a reviewer group the code-owner check asks for; of 24 421 changes of `BUILD.bazel`, 87 % lie in the sections a generator writes from the `*.iml`, 9 % in code a person wrote, 4 % in both; 1227 of 8489 such files hold no section at all | a fold by the name of a file | a `BUILD` file by its content: its sections a tool writes `generated` and quiet runs of its diff, its `load` lines imports, its labels the entries of a manifest read by psi-syntax's `bazel_build` as accio reads them, the rest real work ([Review Plan → Mechanical Changes](../../openspec/specs/branch/review-plan/spec.md), this change) |

## Measurements

The units of three ranges of idea-1: [Review Units → Measurements](../../openspec/specs/branch/review-units/spec.md#measurements).
The plan: [Review Plan → Measurements](../../openspec/specs/branch/review-plan/spec.md#measurements).

### Moves between files

A declaration moved whole to another file with the same code (`moved_from`, `moved_to`, decision 33), counted by `brd
review-plan` of each commit against its parent on every 5th of the last 3000 non-merge commits of idea-1 (600 commits,
2026-11-18 to 2026-11-21): 15 commits hold such a move, 5 of them one, 9 two to five, 1 more than five (ten). They are
46 of the 981 removed units and 296 of the 12 424 lines of those units (from the line of the name to the end); 41 of
the 46 go into a new file. At least 16 removed units in 12 commits have a declaration of the same name in another file
whose code differs: a lower bound, the declarations of a new file not counted. The ranges of the lab and the
refactorings of this repository: [Review Units → Measurements](../../openspec/specs/branch/review-units/spec.md#measurements).

What the window reads once (decision 36), by `brd review-plan` of the lease of 2026-11-22 (schema 40) on a shared clone
of idea-1 without an index, on the 15 commits above: of the 46 `removed` units with `moved_to`, 16 hold a block of their
own and 11 of those slices are `moved_out`, one row each; 30 have no block of their own, their lines in the block of
another unit, and 8 of those are in a block that is `moved_out`, named in its row. So 19 of 46 removals read as a row,
175 removed lines the window no longer shows. 4 declarations moved out of a deleted file, all of one commit
(2b0b1da63e, `AirProductModeRules.kt`), whose file holds more than them: no deleted file is `moved_out`. Of the places
that keep their lines five were read, and each holds beside the move a removal that is no exact move: the moved
`RELOAD_WAITS` of `AirAppPageLink.kt` with four imports and `LOG` (c93b4947ad); `GroupHeaderRow` and `captionInsets` of
`PyModuleDetailsPane.kt` with `ComboSource` and `ComboRenderer` (ec92f2b765); `serverClasspath` of
`ExternalProcessBuildToolDriver.kt` with `pluginClasspath` (669fb55fd4); `findSdkToAdopt` of `PythonInterpreterRegistry.kt`
with `ownerDirectory` and `makeSureNameIsUnique`, and `setPythonSdkForTests` of `ModuleEx.kt` with 16 imports
(0f58317059); five constants of `MermaidSource.kt` joined to the block of `SEQUENCE_DIAGRAM` (307f6fe7e5). A row never
stands for such a block: the rest of it is read where it was.

### A file split into modules

The split of `crates/search/src/lib.rs` of accio (issue #281, decision 37), by `brd review-plan --no-cache` (a debug
build of the change) on `~/projects/accio`, before the change (`brd` 1.29.0) and after it: the `removed` units, those
with `moved_to`, the units with a slice `moved_out`, and the moves with `visibility`.

| Range | `removed` | with `moved_to` before → after | units `moved_out` before → after | `visibility` |
|---|---|---|---|---|
| `297a67b7f^..297a67b7f` (scope, files, notes) | 62 → 63 | 56 → 62 | 1 → 3 | 0 |
| `4d26fd859^..4d26fd859` (answer, grouped, lines) | 35 → 36 | 35 → 36 | 1 → 3 | 0 |
| `bab548b10^..bab548b10` (scan, locate, regex, tests) | 75 → 77 | 71 → 77 | 0 → 2 | 0 |
| `3385e6c8b..bab548b10` (the three and `pub(crate)` before them) | 167 → 171 | 137 → 170 | 0 → 1 | 22 |

The one removal of `297a67b7f` and of the range without `moved_to` is the module `scope_shape_tests`, renamed on the
way, whose block is read. The removals more than before are the functions that a module of their name took the place
of (`fn files`, `fn lines`, `fn scan` and `fn candidates_answer`), units of their own now, which the pair with the
module hid, and the modules are `added` units beside them. Every other block of `lib.rs` is the move alone but the first block of `297a67b7f`, which adds the
`mod x; pub use x::*;` lines alone and is read once there; in the range, the block of `scope_shape_tests`. With the API
that follows `pub use`, the four plans say `noUseBreaks` with no entry of `api`.

### What was lost

Signals of lost work, measured on the 94 ranges of idea-1 of the review-concerns lab and on the last 3000 non-merge
commits of idea-1 (2026-11-18 to 2026-11-21); none is built (decision 35):

- **A body replaced by a marker of no implementation** (`TODO()`, `todo!()`, `unimplemented!()`, `throw
  NotImplementedError`): 6 candidate lines in 5 commits, none in the ranges, none true; with a paired old declaration
  required, none.
- **A test removed while its subject stays**: the naive rule (a test declaration removed, its name not added again in
  the range) gives 1435 candidates in 216 commits and 82 in 25 ranges; of 20 read at random none is true, 12 renamed
  in place, 6 whose subject the same range removes, 2 replaced by other tests. With the renames paired and the tests of
  a removed subject dropped, 3 of 13 read are true, each the declared purpose of its commit.
- **A test disabled**: the unconditional markers (`@Ignore`, `@Disabled`, `#[ignore]`, `it.skip`, …) give 90 candidates
  in 47 commits and 4 in 2 ranges; of 24 read 3 are true, 11 are new tests added disabled, 8 change only the form of a
  marker (JUnit 4 to 5). Required that the test existed before, was not disabled before in another form, and that a
  skip call stands inside an old test, the rule keeps 3 of 4: 3 firings in 3000 commits, none in the 94 ranges, two of
  them named in the message of their commit.

The monorepo mutes its tests mostly on CI, outside the code, so a silent signal would not mean that nothing was muted;
the volume of the mutes on CI was not measured.

### Facts of a changed body

What a unit `behaviour` could say beside its lines (decision 38), 2026-12-02: `review_plan_of` of a release build
without an index on every 5th of the last 3000 non-merge commits of idea-1 (600 commits, 2026-11-29 to 2026-12-02, each
against its parent) and on the 94 ranges of idea-1 of the review-concerns lab; the facts from the summaries the plan
reads. The data, the scripts and the firings read: `call-delta-census/` of the lab.

| | All units | `behaviour` | of the units of a declaration (`behaviour`, `shape`, `added`, `removed`) |
|---|---|---|---|
| 600 commits | 12 613 | 4 015 (31.8 %) | 46.0 % |
| 94 ranges | 6 121 | 2 050 (33.5 %) | 39.0 % |

A change of a body alone is about a third of the units, 39 to 46 % of those of a declaration; without an index a
declaration moved inside its file is `behaviour` too, so these are upper bounds.

| Fact of a `behaviour` unit | 600 commits | 94 ranges | Read: tells more than the diff |
|---|---|---|---|
| The names of its callees changed | 1 746 of 4 008 (43.6 %) | 1 281 of 2 049 (62.5 %) | 1 of 20 |
| … a callee removed | 757 (18.9 %) | 769 (37.5 %) | |
| … of it, a callee a new declaration it calls now calls | 140 | 103 | |
| Its annotations changed | 609 (15.2 %) | 8 (0.4 %) | 0 of 20 |
| … a contract annotation | 3 (and 9 units `shape`) | 0 (and 1 `shape`) | |

The 20 changes of the callees read: 9 removals (6 a call replaced on the same changed line), 5 additions, 3 calls
moved into a new helper, 1 change of a count, 1 callee renamed, 1 body lost in a rewritten block. The 20 changes of
annotations: 15 `@Test`, 3 `@ChecklistItems`, 1 `@TestApplication`, 1 `@Volatile`, each a line `+@X` above the name;
685 such firings fall in 61 commits, 547 of them in 5 commits of mass edits.

The same line, another callee, by accio 0.61.0 (`accio dump --types --ref` of the parent and of the commit over the
files it changes, the sites of unchanged lines paired by line and column), on the 15 commits where an import of a called
name changed (14 measured; one of 672 files left out) and on 50 random of the 600 (35 change source code):

| | Paired sites | Typed sites of another callee | in commits | Real change of target, read | Two dumps, wall / CPU (median) |
|---|---|---|---|---|---|
| 14 commits of a changed import | 33 038 | 513 | 11 | 1, its type written two lines above | 54 s / 42 s |
| 35 random commits | 50 574 | 50 | 11 | 1, the type of a receiver another file changed | 21 s / 32 s |

The rest is the same declaration or a known change: a package or an owner moved, a member made top-level, an inherited
member replaced by one of the class (JUnit 6), a callee whose parameters the commit changed (45 of the 50 random sites,
in 9 commits: a call over several lines, a new parameter with a default). Ties of several callees and sites without one
on a side are left out (629 and 26).

A second run of a dump at the same revision gives the same bytes (17 of 17) and takes about half the CPU; a dump of the
672 files of one side took 18 minutes and 362 MB.

### Entries of a step's code

The nearest registered entries of the units a step changes (decision 39), 2026-12-02, on 40 random of the 600 commits
above that change Kotlin or Java code outside tests: 557 units `behaviour`, `shape` and `added`. Per commit one `accio
impact --ref <commit> --no-tests --depth 4 --limit 100` with an `--at` per unit, and one `accio references --ref <commit>
--scope '*.xml'` over the classes of every caller; a class is registered where a line of a descriptor names it in full.

| | Steps with an entry | Units with one | Nearest at depth 0 / 1 / 2 / 3 / 4 | Read: names a way to try the code |
|---|---|---|---|---|
| Every entry, up to 3 nearest | 25 of 40 | 203 of 557 | 39 / 29 / 36 / 33 / 66 | 6 of 20 (7 hubs, 4 the unit's own class) |
| Hubs and the own class cut | 19 of 40 | 90 of 557 | – / 16 / 23 / 25 / 26 | 7 of 20, fresh |

The rules of the cut, read off the corpus:
- A walk cut at its limit (74 units) or reaching more than 6 entries (the 75th percentile of the units with one; the
  median is 1) is shared code.
- A service is a hub where its interface is used in more than 20 files outside tests: twice the median of the 70
  services the walks reached, at the first gap of their counts (18 to 27). One `accio references --no-tests --files`
  over their 66 interfaces took 0.7 s.
- An entry reached from more than K steps was no rule: every one is reached from one or two of the 40.
- Nor the uses of the class itself: an implementation of a service has 2 to 4, as it is asked by its interface.

76 units have no caller. The walk and the descriptors cost 10 s of wall and 25 s of CPU per commit (median); one walk of
8 units took 525 s. The data, the rules and both sets of firings read: `call-delta-census/` of the review-concerns lab.

## Lessons for Other Review Tools

- A commit is a weak unit of review when agents work: one round mixes tasks, and a follow-up splits one.
- A generated file is a consequence of its source, not noise at the end: its header often names the source.
- A deletion is a decision; folding it as mechanical hides the change it belongs to.
- Every fold needs a stated reason and a budget of false folds near zero; a count of uses is a lower bound and must
  never read as safe.
- A switch between views pushes the product's decision onto the reviewer.
- Merge precision alone flatters a grouper: one group over a whole range scores 91–98%. Measure the purity of the
  groups next to the recall, against a group per file.
- A change of a body forces no caller to change; only a changed form is evidence that its uses belong to it.
- A word of prose, a comment or a name of a library is no evidence of a task; a name the change itself declares is.
- The best explanation of a change is often already written: the bodies of its commits, the rule it adds to a spec,
  the names of its tests. A review that shows files and badges first throws it away.
- A consequence belongs to its cause, not to the noise at the end: a generated file to its source, a new dependency to
  the code that needs it, an import to the declaration it brings in.
- Mark a reviewer's part, never filter to it: a filter by owner or path cuts the declarations and the uses around the
  part, and an approval of a part read without its context approves less than it seems. Mute the rest and let the
  keys skip it.
- Show the shape before the words: which modules a change adds and changes, how large each part is and how it plugs
  into the platform. A reviewer who meets the author's prose first cannot place it; one who meets the shape reads the
  prose as the story of parts already seen.
- Give each level a budget and fold past it with a count: a fact at its full detail at the top of a review hides the
  others as surely as a missing one.
- A widening of a declaration breaks no use; listing it as a possible break teaches the reviewer to skip the list.
- One spine: a list of commits beside a list of steps makes the reviewer join them in the head. Put each commit in
  the step it tells or follows up, and the commits and the story are one list.
- Measure a signal on ordinary commits, not on the commits that show it: a move between files is half the removals of
  a refactoring and 5 % of those of feature work.
- A check for muted tests in the code sees only the mutes the code holds; where tests are muted on CI, its silence
  proves nothing.

## Next

0. **The author's tour** (`brd tour write`): the agent that wrote the change writes its decisions to approve and the
   places to look closely, by the ids of the units, gated by the plan (every unit in one chapter), kept by the
   fingerprints across a rebase; then "Write Tour" in the window by a model for a range without one.
1. **Concerns**: units joined by static evidence (names declared in the change and their uses, a test and its subject,
   a generated file and the source its header names, a shared rare identifier, a near-repeated edit), now listed by
   the tree and followed by the story; next measured on four corpora against SmartCommit, inspect and sem.
2. Renames as one unit ("rename A→B, 37 sites") and moves between files, with RefactoringMiner as the oracle; a
   declaration moved within its file is `moved` already, and a diff marks the names renamed and the lines moved
   within a file and across the files of its subject ([Diff View](diff-view.md#marks), the pass over a subject,
   with accio's `renames` for the uses of a declaration and its `moves` for a declaration moved whole, in another
   layout too, and for the owner in front of its uses where it moved under another owner, which the window of a diff
   asks after its rows). What is left is the unit of the plan: the same facts read by `review-plan`, which reads the
   blocks of the scans and, since schemas 35, 37 and 38, the marks of its reading (`reading`, `renamed_uses`: a body
   changed in a rename no index proved says so, a declaration renamed so is one unit); since schema 39 a declaration
   moved whole to another file says where it went and came from (decision 33), and since schema 40 it is read once, at
   its new place, its old place one row (decision 36), still two units; a move whose body changed and a positional
   bridge of the marks come after it (decision 34);
   and the uses a move made the change update in another way (an import of another path, a receiver of another
   expression), which a diff still reads.
3. The corpus evaluation of the handoff: where the hunks reviewers commented on rank, how many hunks a fold hid.
4. Names of concerns by a language model, behind the same gate as the tour: since the verb of `change` (2026-11-12) a
   model would word the task over the evidence, never in place of it.
5. An LLM tour, rejected unless every hunk is covered exactly once.
