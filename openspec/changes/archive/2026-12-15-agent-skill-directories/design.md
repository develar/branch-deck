# Design

`sync-utils::agent_skills::skill_dirs(home)` is the shared source of user-level skill destinations. It always includes `~/.claude/skills` and `~/.agents/skills`; it includes `~/.junie/skills` only when `~/.junie` is already a directory. Looking up destinations must never create agent configuration directories.

`brd install`, its uninstall and status, `brd-host skill install` and upgrade refresh, and Settings → Tools all use this selector. `brd-host --dir` remains an explicit single-destination override. A default `brd-host skill install` attempts every selected destination even when one has local edits, then returns the first refusal.