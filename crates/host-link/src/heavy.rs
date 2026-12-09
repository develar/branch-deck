//! What the command of a remote run runs, for `heavy` of `[host]` ([`crate::config::RepoConfig::heavy_reason`]): the
//! command itself; the commands of the script of a shell that it starts with `-c` (`zsh -c '…; pnpm e2e …'`, `bash
//! -lc`, `env FOO=1 zsh -c`, a shell in that script too); the commands of a script file that a shell runs (`zsh
//! probe/run.sh`) or that the command runs by its path, a file of the working tree whose first line names a shell
//! (`./probe/run.sh` with `#!/bin/zsh`) or a text without a first line `#!`, which a shell runs itself, and of one that
//! a script sources (`. ./lib.sh`, `source lib.sh`), which the client reads from its checkout. A script file of a shell
//! that it cannot read, and a shell nested deeper than `MAX_DEPTH`, are [`Ran::Unread`], which counts as a heavy run: a
//! wrapper is how a heavy run of an agent slipped beside the one that held the turn (2026-11-15). The command itself
//! comes before what it runs, so a pattern that names the wrapper matches; each path is read once a classification and
//! expanded once, `MAX_READS` paths at most, past which a script counts as heavy. A file run by its path that is no
//! script (a binary of the tree, a script of another interpreter) and a file sourced from outside the tree (`source
//! ~/.cargo/env`) run nothing that counts. `$0` (`${0}`) as the script of a shell names what the shell names: in a
//! script file that file, which a polyglot wrapper runs again under bash (`exec /bin/bash "$0" "$@"`) and which adds
//! nothing, as a file is expanded once; in a sourced file the `$0` of the script that sources it; in the script of `-c`
//! the word after that script, as a shell sets it, the `$0` around it for `"$0"`, and the name of the shell without
//! one. The name of a shell and the command of the run name no file: there `$0` is a script that cannot be read.
//!
//! The script is split as a shell splits it, as far as a heavy command shows: at `;`, `&`, `&&`, `|`, `||`, a newline,
//! `(`, `)`, a backquote and `$(`, outside quotes, and the substitutions in double quotes (`"$(pnpm e2e)"`) are scripts
//! of their own; each command into its words, the quotes taken out, a backslash escaping one character, a comment
//! dropped; a redirection (`> e2e.log`, `2>&1`) is no word of its command. The keywords, assignments and wrappers
//! before a command (`do`, `then`, `!`, `time`, `exec`, `nohup`, `command`, `nice`, `timeout`, `env` without options)
//! are no word of it either. Text in quotes stays the word of its command: `echo 'pnpm e2e'` runs `echo`. `eval`,
//! `xargs`, `sudo`, `$'…'` and `caffeinate` are not read: a run through them names its weight with `--heavy`.

use std::path::Path;

/// The shells whose `-c` script and script file count
const SHELLS: [&str; 5] = ["sh", "bash", "zsh", "dash", "ksh"];

/// How deep a shell in the script of a shell is read
const MAX_DEPTH: usize = 4;

/// The largest script file that the client reads: a larger one counts as one it cannot read
pub const MAX_SCRIPT_BYTES: u64 = 256 * 1024;

/// The keywords and the wrappers that may stand before the command of a line of a script
const PREFIXES: [&str; 14] = [
  "if", "then", "else", "elif", "while", "until", "do", "!", "{", "time", "exec", "nohup", "command", "builtin",
];

/// What a command runs, as far as `heavy` matches it
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ran {
  /// A simple command, its words without the keywords, wrappers and redirections before or in it; `scripted` when it
  /// comes from a script that was read, not from the command of the run itself
  Command { words: Vec<String>, scripted: bool },
  /// A script file of a shell that the reader could not give (its path as the command names it), or a shell nested
  /// deeper than `MAX_DEPTH` (its words)
  Unread(String),
}

/// The reads of script files of one classification at most: past them a script counts as heavy, as one not read
pub const MAX_READS: usize = 64;

/// The commands that `words` runs: itself, then, for a shell with `-c`, the commands of its script, and for a script file
/// (of a shell, run by its path with the first line of a shell, or sourced) the commands of the file that `read` gives
/// for its path without `./` before it, else [`Ran::Unread`]. The command itself comes first, so a pattern that names the
/// wrapper (`zsh -c *`, `./probe/run.sh*`) matches it. Each path is read once, at most `MAX_READS` paths in all: a script
/// that sources itself or calls itself again reads nothing new
pub fn commands_of(words: &[String], read: &dyn Fn(&str) -> Option<String>) -> Vec<Ran> {
  let mut reading = Reading {
    read,
    texts: std::collections::HashMap::new(),
    expanded: std::collections::HashSet::new(),
    dollar_zero: Vec::new(),
    ran: Vec::new(),
  };
  reading.collect(words.to_vec(), 0);
  reading.ran
}

/// One classification: the reader of the working tree, the paths it read, and what the command runs so far
struct Reading<'a> {
  read: &'a dyn Fn(&str) -> Option<String>,
  /// The text of each path read, once: `None` for one the reader could not give
  texts: std::collections::HashMap<String, Option<String>>,
  /// The paths whose script was expanded, once whatever runs it again
  expanded: std::collections::HashSet<String>,
  /// What `$0` names in the scripts that are being expanded, the innermost last: a script file of a shell or run by its
  /// path is itself, the script of `-c` the word after it, `None` the name of a shell; a sourced file keeps the `$0` of
  /// the script that sources it
  dollar_zero: Vec<Option<String>>,
  ran: Vec<Ran>,
}

/// A script file that a command may run: of a shell (read or not, it runs), run by its path (a script only with the
/// first line of a shell), or sourced
#[derive(Clone, Copy, PartialEq, Eq)]
enum FileKind {
  Shell,
  ByPath,
  Sourced,
}

impl Reading<'_> {
  fn collect(&mut self, words: Vec<String>, depth: usize) {
    let words = without_prefixes(words);
    if words.is_empty() {
      return;
    }
    self.ran.push(Ran::Command {
      words: words.clone(),
      scripted: depth > 0,
    });
    match shell_input(&words) {
      // past the depth a shell may run anything: not read, it counts as heavy
      Some(ShellInput::Script(..) | ShellInput::File(_)) if depth >= MAX_DEPTH => self.ran.push(Ran::Unread(words.join(" "))),
      Some(ShellInput::Script(text, arg0)) => {
        let named = match arg0.as_deref() {
          Some("$0" | "${0}") => self.dollar_zero.last().cloned().flatten(),
          Some(word) => Some(word.to_owned()),
          None => None,
        };
        self.dollar_zero.push(named);
        self.script(&text, depth);
        self.dollar_zero.pop();
      }
      Some(ShellInput::File(path)) => self.file(&path, FileKind::Shell, depth),
      Some(ShellInput::Nothing) => {}
      None => {
        // a file of the tree run by its path whose first line names a shell, and one that a script sources, are scripts
        // too; a binary of the tree and a file sourced from elsewhere run nothing that counts
        let program = words[0].as_str();
        if matches!(program, "." | "source") {
          if let Some(path) = words.get(1) {
            self.file(path, FileKind::Sourced, depth);
          }
        } else if program.contains('/') {
          self.file(program, FileKind::ByPath, depth);
        }
      }
    }
  }

  fn script(&mut self, text: &str, depth: usize) {
    for command in script_commands(text) {
      self.collect(command, depth + 1);
    }
  }

  /// The commands of the script file at `path`, once a classification: a file read before adds nothing. A file of a
  /// shell that cannot be read, a script past the reads or past the depth may run anything and is [`Ran::Unread`]
  fn file(&mut self, path: &str, kind: FileKind, depth: usize) {
    // a script file that starts itself again: `exec /bin/bash "$0" "$@"`
    let path = match self.dollar_zero.last() {
      Some(Some(own)) if matches!(path, "$0" | "${0}") => own.clone(),
      _ => path.to_owned(),
    };
    let path = path.as_str();
    let inner = inner_script_path(path).to_owned();
    let text = if let Some(text) = self.texts.get(&inner) {
      text.clone()
    } else {
      if self.texts.len() >= MAX_READS {
        self.ran.push(Ran::Unread(path.to_owned()));
        return;
      }
      let text = (self.read)(&inner);
      self.texts.insert(inner.clone(), text.clone());
      text
    };
    let is_script = match (&text, kind) {
      // run by its path: a script of a shell, or a text that a shell runs itself, as it has no first line `#!`
      (Some(text), FileKind::ByPath) => runs_a_shell(text) || (!text.starts_with("#!") && !text.contains('\0')),
      (_, FileKind::Shell) | (Some(_), FileKind::Sourced) => true,
      (None, _) => false,
    };
    if !is_script {
      return;
    }
    match text {
      // a shell's script that is not there runs anyway
      None => self.ran.push(Ran::Unread(path.to_owned())),
      // expanded once: what runs it again adds nothing
      Some(_) if self.expanded.contains(&inner) => {}
      // a script on the limit of the depth is not read
      Some(_) if depth >= MAX_DEPTH => self.ran.push(Ran::Unread(path.to_owned())),
      Some(text) => {
        self.expanded.insert(inner.clone());
        let own = kind != FileKind::Sourced;
        if own {
          self.dollar_zero.push(Some(inner));
        }
        self.script(&text, depth);
        if own {
          self.dollar_zero.pop();
        }
      }
    }
  }
}

/// Whether a script file starts with the line of a shell of `SHELLS`: `#!/bin/zsh`, `#!/usr/bin/env bash -e`
fn runs_a_shell(text: &str) -> bool {
  let Some(line) = text.lines().next().and_then(|line| line.strip_prefix("#!")) else {
    return false;
  };
  let mut words = line.split_whitespace();
  let program = words.next().unwrap_or_default();
  let program = if program.rsplit('/').next() == Some("env") {
    words.next().unwrap_or_default()
  } else {
    program
  };
  SHELLS.contains(&program.rsplit('/').next().unwrap_or(program))
}

/// What a shell runs
enum ShellInput {
  /// The script of `-c` and the word after it, which the shell sets as `$0`
  Script(String, Option<String>),
  /// A script file, the first word after its options
  File(String),
  /// Nothing that a run gives it: an interactive shell, `-s` reading its input
  Nothing,
}

/// What `words` runs when it is a shell (`zsh`, `/bin/bash`), `None` for any other command
fn shell_input(words: &[String]) -> Option<ShellInput> {
  let program = words.first()?;
  let name = program.rsplit('/').next().unwrap_or(program);
  if !SHELLS.contains(&name) {
    return None;
  }
  let mut script = false;
  let mut stdin = false;
  let mut rest = words[1..].iter();
  while let Some(word) = rest.next() {
    if word == "--" {
      break;
    }
    if word == "--rcfile" || word == "--init-file" {
      rest.next();
    } else if word.starts_with("--") {
      // a long option without an argument: `--login`, `--norc`
    } else if (word.starts_with('-') || word.starts_with('+')) && word.len() > 1 {
      script |= word.contains('c');
      stdin |= word.contains('s');
      if word.contains('o') || word.contains('O') {
        // `-o pipefail`: the option names the next word
        rest.next();
      }
    } else {
      return Some(if script {
        ShellInput::Script(word.clone(), rest.next().cloned())
      } else {
        ShellInput::File(word.clone())
      });
    }
  }
  // the words after `--`
  match rest.next() {
    Some(word) if script => Some(ShellInput::Script(word.clone(), rest.next().cloned())),
    Some(word) if !stdin => Some(ShellInput::File(word.clone())),
    _ => Some(ShellInput::Nothing),
  }
}

/// `words` without the keywords, assignments and wrappers before its command, the options and the argument of `nice`
/// and `timeout`, and an `env` (`/usr/bin/env`) that keeps the environment (`env_end`); `env -i` stays, as a command
/// of its own
fn without_prefixes(words: Vec<String>) -> Vec<String> {
  let mut at = 0;
  while at < words.len() {
    if let Some(end) = crate::config::env_end(&words[at..]) {
      at += end;
    } else if crate::config::is_assignment(&words[at]) {
      at += 1;
    } else {
      let end = wrapper_end(&words[at..]);
      if end == 0 {
        break;
      }
      at += end;
    }
  }
  words.into_iter().skip(at).collect()
}

/// The count of the words at the start of `words` of a keyword or a wrapper that changes nothing its command runs: one
/// of `PREFIXES`, `nice` with its option (`nice -n 10`, `nice -10`), `timeout` with its options and its duration; 0 for
/// none
fn wrapper_end(words: &[String]) -> usize {
  let Some(word) = words.first() else {
    return 0;
  };
  let end = if PREFIXES.contains(&word.as_str()) {
    1
  } else if word == "nice" {
    match words.get(1) {
      Some(option) if option == "-n" => 3,
      Some(option) if option.starts_with('-') => 2,
      _ => 1,
    }
  } else if word == "timeout" {
    let options = words[1..].iter().take_while(|word| word.starts_with('-')).count();
    // the duration
    1 + options + 1
  } else {
    0
  };
  end.min(words.len())
}

/// The words of `command` by what it runs, for a later heavy run that supersedes a waiting one of its checkout
/// (openspec/specs/cli/host/spec.md, "A later run of the same checkout and command"): without the keywords and the
/// wrappers before it that change nothing it runs, as the classification drops them (`time`, `nohup`, `exec`, `command`,
/// `nice -n 10`, `timeout 1h`), but with its environment (`env`, `FOO=1`), which can change what it checks. A run that
/// differs in any other word is another run
pub fn run_words(command: &[String]) -> Vec<String> {
  let mut words = Vec::with_capacity(command.len());
  let mut at = 0;
  while at < command.len() {
    let rest = &command[at..];
    let wrapper = wrapper_end(rest);
    if wrapper > 0 {
      at += wrapper;
    } else if let Some(end) = crate::config::env_end(rest) {
      words.extend_from_slice(&rest[..end]);
      at += end;
    } else if crate::config::is_assignment(&rest[0]) {
      words.push(rest[0].clone());
      at += 1;
    } else {
      break;
    }
  }
  words.extend_from_slice(command.get(at..).unwrap_or_default());
  words
}

/// The key of `command` by what it runs ([`run_words`]): the SHA-256 of its words, each ended by a zero byte, as 64 hex
/// digits. Two runs of one key run the same command
pub fn run_key(command: &[String]) -> String {
  let mut digest = crate::digest::Sha256::default();
  for word in run_words(command) {
    digest.update(word.as_bytes());
    digest.update(&[0]);
  }
  digest.hex()
}

/// The word that stands for a directory that the run fetches in [`measure_key`]
const FETCH_WORD: &str = "<fetch>";

/// The word before the class of `brd-host run --measure-as` in [`measure_key`]: no command has this name, so a class
/// never has the key of a command
const CLASS_WORD: &str = "<measure-as>";

/// Whether `class` may name the measures of `brd-host run --measure-as`: the rule of a host ref name, 1 to 128
/// characters of `A-Z a-z 0-9 . _ -`, the first a letter or a digit
pub fn is_measure_class(class: &str) -> bool {
  sync_utils::host_ref_name::is_host_ref_name(class)
}

/// Whether the class of measures `class` (`brd-host run --measure-as`) is of the lane of a host whose
/// `branchdeck.hostLaneClasses` is `classes`: patterns apart by spaces or commas, each `*` any run of characters
/// (`accio-land*`). A run of no class is of no lane, as nothing names the lane of a bare command
pub fn is_lane_class(classes: &str, class: Option<&str>) -> bool {
  class.is_some_and(|class| {
    classes
      .split(|char: char| char == ',' || char.is_whitespace())
      .filter(|pattern| !pattern.is_empty())
      .any(|pattern| crate::config::glob_matches(pattern, class))
  })
}

/// Whether `group` may name a group of the heavy queue (`brd-host run --group`, `RunSpec::group`): the rule of a host
/// ref name, as of a class of measures
pub fn is_group_name(group: &str) -> bool {
  sync_utils::host_ref_name::is_host_ref_name(group)
}

/// The key of the measures of `command` (`lease_pool::host_cores`), a run that fetches the directories `fetch`, of the
/// class `measure_as` (`RunSpec::measure_as`). With a class, the [`run_key`] of `<measure-as> <class>`, whatever the
/// command and its environment: a command whose text changes every run, such as a script with the commits of the run
/// in it, measures for its class. Without one, the [`run_key`] of its words with each path of a fetched directory, in
/// a word or in the script of a shell (`zsh -lc "mkdir -p out/air/light1 && … > out/air/light1/run.json"`), put as
/// `<fetch>`. So a run that writes its outputs to another directory of its own measures for the same command; a path
/// that the run does not fetch stays, as no word tells an output from an input. A command that names no fetched
/// directory has the key of [`run_key`]. The one key of the measures: the admission, the record of a measure, the
/// estimate and the history all take it here
pub fn measure_key(command: &[String], fetch: &[String], measure_as: Option<&str>) -> String {
  if let Some(class) = measure_as {
    return run_key(&[CLASS_WORD.to_owned(), class.to_owned()]);
  }
  let mut dirs: Vec<&str> = fetch.iter().map(|dir| trimmed_dir(dir)).filter(|dir| !dir.is_empty() && *dir != ".").collect();
  // the longer first, so a directory inside another one is put as one
  dirs.sort_by_key(|dir| std::cmp::Reverse(dir.len()));
  let words: Vec<String> = command.iter().map(|word| dirs.iter().fold(word.clone(), |word, dir| put_fetched(&word, dir))).collect();
  run_key(&words)
}

/// The word before the program of a command in [`program_key`]: no command has this name, so the key of a program is
/// never the key of a command or of a class
const PROGRAM_WORD: &str = "<program>";

/// The commands that set a script up rather than do its work, which [`program_key`] passes over in a script of a shell
/// (`mkdir -p out && ./tools/vm.cmd run x` is of `./tools/vm.cmd`)
const SETUP_COMMANDS: &[&str] = &[
  "cd", "mkdir", "rm", "cp", "mv", "echo", "printf", "export", "set", "true", ":", "test", "[", "ls", "cat", "df", "tail", "head", "date", "uptime", "sleep",
];

/// The key of the measures of the program of `command` (`lease_pool::host_cores::expected_of`): the [`run_key`] of
/// `<program>`, its first word and a subcommand (`cargo nextest`, `pnpm e2e`, `scripts/bench gate`), the command of a
/// script of a shell (`zsh -c "T=$1; ./tools/bt.cmd //x:$T"` is of `./tools/bt.cmd`) past its setup, a script file of a
/// shell (`bash ./gate.sh`). A run without a measure of its own command takes the measure of its program, so a command
/// whose text changes every run, as a script with the commits of the run in it, gets one from the runs before it.
/// `None` with a class of `--measure-as`, which names its measures itself, and for a shell that runs nothing a run
/// gives it
pub fn program_key(command: &[String], measure_as: Option<&str>) -> Option<String> {
  if measure_as.is_some() {
    return None;
  }
  let words = without_prefixes(command.to_vec());
  let words = match shell_input(&words) {
    Some(ShellInput::Script(script, _)) => script_commands(&script)
      .into_iter()
      .map(without_prefixes)
      .find(|words| words.first().is_some_and(|first| !SETUP_COMMANDS.contains(&first.as_str())))?,
    Some(ShellInput::File(file)) => vec![file],
    Some(ShellInput::Nothing) => return None,
    None => words,
  };
  let first = words.first()?;
  let mut program = vec![PROGRAM_WORD.to_owned(), first.clone()];
  program.extend(words.get(1).filter(|word| is_subcommand(word)).cloned());
  Some(run_key(&program))
}

/// Whether `word` after a program names its subcommand (`nextest`, `e2e`, `lint:backend`, `gate`), not an option, a
/// path or an argument of a script
fn is_subcommand(word: &str) -> bool {
  word.chars().next().is_some_and(|char| char.is_ascii_alphabetic()) && word.chars().all(|char| char.is_ascii_alphanumeric() || matches!(char, '-' | '_' | ':' | '.'))
}

/// A fetched directory as a run names it, without `./` before it and `/` after it
fn trimmed_dir(dir: &str) -> &str {
  inner_script_path(dir).trim_end_matches('/')
}

/// `word` with each path of the directory `dir` in it put as `<fetch>`: the directory itself or a path inside it, with
/// `./` before it or not, where no character of a path name goes on before or after it
fn put_fetched(word: &str, dir: &str) -> String {
  let mut out = String::with_capacity(word.len());
  let mut rest = word;
  while let Some(at) = rest.find(dir) {
    let (before, after) = (&rest[..at], &rest[at + dir.len()..]);
    let start = before.strip_suffix("./").unwrap_or(before);
    let starts = start.chars().next_back().is_none_or(|char| !is_path_char(char));
    let ends = after.chars().next().is_none_or(|char| char == '/' || !is_path_char(char));
    if starts && ends {
      out.push_str(start);
      out.push_str(FETCH_WORD);
    } else {
      out.push_str(&rest[..at + dir.len()]);
    }
    rest = after;
  }
  out.push_str(rest);
  out
}

/// A character of a name of a path, which goes on the path it stands beside
const fn is_path_char(char: char) -> bool {
  char.is_ascii_alphanumeric() || matches!(char, '_' | '-' | '.' | '/' | '~' | '+' | '@')
}

/// The simple commands of a shell script, each as its words (see the header of the module)
pub fn script_commands(script: &str) -> Vec<Vec<String>> {
  let mut commands = Vec::new();
  let mut words: Vec<String> = Vec::new();
  let mut word = String::new();
  // whether the word holds something, an empty pair of quotes too
  let mut in_word = false;
  // the next word is the target of a redirection, which no command runs
  let mut target = false;
  let mut chars = script.chars().peekable();
  // the scripts of the substitutions in double quotes, split after the script
  let mut nested: Vec<String> = Vec::new();
  while let Some(char) = chars.next() {
    match char {
      '\\' => match chars.next() {
        // a line that goes on
        Some('\n') | None => {}
        Some(escaped) => {
          word.push(escaped);
          in_word = true;
        }
      },
      '\'' => {
        in_word = true;
        for quoted in chars.by_ref() {
          if quoted == '\'' {
            break;
          }
          word.push(quoted);
        }
      }
      '"' => {
        in_word = true;
        while let Some(quoted) = chars.next() {
          match quoted {
            '"' => break,
            '\\' if chars.peek().is_some_and(|next| matches!(next, '"' | '\\' | '$' | '`' | '\n')) => {
              let escaped = chars.next().unwrap_or_default();
              if escaped != '\n' {
                word.push(escaped);
              }
            }
            // a substitution in the quotes runs a script of its own: `out="$(pnpm e2e 2>&1)"`
            '$' if chars.peek() == Some(&'(') => {
              chars.next();
              nested.push(substitution(&mut chars));
            }
            '`' => {
              let mut inner = String::new();
              for char in chars.by_ref() {
                if char == '`' {
                  break;
                }
                inner.push(char);
              }
              nested.push(inner);
            }
            _ => word.push(quoted),
          }
        }
      }
      '#' if !in_word => {
        for skipped in chars.by_ref() {
          if skipped == '\n' {
            break;
          }
        }
        end_word(&mut word, &mut in_word, &mut words, &mut target);
        end_command(&mut words, &mut commands);
      }
      // a redirection of an output (`>&2`, `&>`, `2>&1`) is a word, not a command that goes on in the background
      '&' if word.ends_with('>') || word.ends_with('<') || chars.peek() == Some(&'>') => {
        word.push(char);
        in_word = true;
      }
      '$' if chars.peek() == Some(&'(') => {
        chars.next();
        end_word(&mut word, &mut in_word, &mut words, &mut target);
        end_command(&mut words, &mut commands);
      }
      ';' | '&' | '|' | '\n' | '(' | ')' | '`' => {
        end_word(&mut word, &mut in_word, &mut words, &mut target);
        end_command(&mut words, &mut commands);
      }
      ' ' | '\t' | '\r' => end_word(&mut word, &mut in_word, &mut words, &mut target),
      _ => {
        word.push(char);
        in_word = true;
      }
    }
  }
  end_word(&mut word, &mut in_word, &mut words, &mut target);
  end_command(&mut words, &mut commands);
  for inner in nested {
    commands.extend(script_commands(&inner));
  }
  commands
}

/// The script of a substitution `$(…)` after its `$(`, up to its `)`: the parentheses in it counted, those in quotes not
fn substitution(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
  let mut inner = String::new();
  let mut depth = 1;
  let mut quote: Option<char> = None;
  while let Some(char) = chars.next() {
    match (quote, char) {
      (Some(open), _) if char == open => quote = None,
      (None, '\'' | '"') => quote = Some(char),
      (None, '\\') => {
        inner.push(char);
        if let Some(escaped) = chars.next() {
          inner.push(escaped);
        }
        continue;
      }
      (None, '(') => depth += 1,
      (None, ')') => {
        depth -= 1;
        if depth == 0 {
          break;
        }
      }
      _ => {}
    }
    inner.push(char);
  }
  inner
}

/// Ends the word that `word` holds: a word of the command, or a redirection and its target, which are none
fn end_word(word: &mut String, in_word: &mut bool, words: &mut Vec<String>, target: &mut bool) {
  if *in_word {
    if *target {
      *target = false;
    } else if is_redirection(word) {
      // `>file` and `2>&1` hold their target, `>` and `2>` name the next word
      *target = !redirection_has_target(word);
    } else {
      words.push(std::mem::take(word));
    }
    word.clear();
    *in_word = false;
  }
}

fn end_command(words: &mut Vec<String>, commands: &mut Vec<Vec<String>>) {
  if !words.is_empty() {
    commands.push(std::mem::take(words));
  }
}

/// A word that redirects: digits, then `>`, `>>`, `<`, `<<`, `&>`, `>&` or `<&`, maybe with its target after it
fn is_redirection(word: &str) -> bool {
  let rest = word.trim_start_matches(|char: char| char.is_ascii_digit());
  rest.starts_with('>') || rest.starts_with('<') || rest.starts_with("&>")
}

/// Whether a redirection holds its target (`>e2e.log`, `2>&1`), so no next word is its target
fn redirection_has_target(word: &str) -> bool {
  let rest = word.trim_start_matches(|char: char| char.is_ascii_digit());
  let operator = rest.trim_start_matches(['>', '<', '&']);
  !operator.is_empty()
}

/// A path of a script file as a command names it, as the reader takes it: without `./` before it
fn inner_script_path(path: &str) -> &str {
  let mut path = path;
  while let Some(rest) = path.strip_prefix("./") {
    path = rest;
  }
  path
}

/// The script file at `path` inside the working tree `root` that a run ships, as the shell of its command reads it
/// in the slot: `None` for a path outside of it (absolute, with `..`), a file it does not hold, or one larger than
/// `MAX_SCRIPT_BYTES`
pub fn script_in(root: &Path, path: &str) -> Option<String> {
  if !crate::config::is_inner_path(path) {
    return None;
  }
  let file = root.join(path);
  let size = std::fs::metadata(&file).ok()?.len();
  if size > MAX_SCRIPT_BYTES {
    return None;
  }
  std::fs::read_to_string(file).ok()
}
