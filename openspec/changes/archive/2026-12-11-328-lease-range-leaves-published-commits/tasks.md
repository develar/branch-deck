# Tasks

- [x] `published_refs` and `get_commit_list_beyond`: the range of a lease leaves the published refs out, in one `log`
- [x] Tests: the repro of #328 in a lease, a home branch on an upstream not named as a baseline, `main` of a remote
  without an upstream, a remote named with a slash, an upstream whose ref is gone, a clone of an empty repository, a
  home branch ahead of its upstream, a checkout outside a lease; the process budgets
- [x] `published_refs` returns only refs its last `for-each-ref` lists; the reword's history reads `Snapshot::ahead_of`
- [x] The agent help, `docs/contributing/agent-cli.md`, `docs/design/git-operations.md`
