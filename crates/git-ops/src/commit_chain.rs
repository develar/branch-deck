//! The merges and the commits of one branch of a sync, each in one git process for the whole branch instead of one per
//! commit (docs/design/git-operations.md, "Sync: one merge and one commit process per branch").
//!
//! - `merge-tree --write-tree --stdin` gets one line per cherry-pick, `<base tree> -- <target tree> <commit tree>`, and
//!   answers it before the next line comes: the target of a merge is the tree the merge before it wrote.
//! - `fast-import` writes each commit and answers its id (`get-mark`), so the next commit and the reuse checks of
//!   `create_or_update_commit` have it at once. The commit object has the bytes `commit-tree` would write (`ident`,
//!   the message completed with a newline), so a commit copied again has the id it had.
//!
//! The commits of the writer are readable by other git processes only after `flush`. The chain flushes before a
//! conflict is analysed and at `finish`, before the branch's head goes to the branches built on it; an id it answered
//! goes nowhere another process reads it before then (the sync tells its copies after the flush, `ToldCopies`). The writer's
//! commits stay on no ref: the sync's ref transaction makes them reachable, as it did the commits of `commit-tree`.
//! Each chain writes on a temporary ref of its own (`unique_temp_ref`): the branches of a sync build in parallel, and
//! the app's sync, `brd sync` and the trial builds of `brd check` run at the same time. A `checkpoint` (a resolve by
//! words) writes the ref to disk, so the end of such a writer deletes it (`reset` from the null id); without a
//! checkpoint the ref only ever lived in the memory of `fast-import` (`reset` without `from`).

use crate::commit_signing::{Signing, map_signing_error, push_signature_placeholder, signed_commits_arg};
use crate::commit_writer::{complete_line, quote_path, unique_temp_ref};
use crate::merge_memo::MergeOutcome;
use crate::merge_tree_output::parse_batch_merge;
use crate::word_resolve::WordResolution;
use anyhow::{Result, bail};
use git_executor::git_command_executor::GitCommandExecutor;
use git_executor::interactive_command::InteractiveCommand;
use std::collections::HashMap;
use std::time::Duration;
use tracing::{debug, instrument, warn};

/// How long a merge or a commit of the chain may take: a merge of a large tree takes seconds, never minutes
const REPLY_TIMEOUT: Duration = Duration::from_mins(10);

/// A commit to write: what `commit-tree` gets from its arguments and the `GIT_AUTHOR_*` and `GIT_COMMITTER_*`
/// variables
#[derive(Debug, Clone, Copy)]
pub struct ChainCommit<'a> {
  pub tree: &'a str,
  pub parent: &'a str,
  pub author_name: &'a str,
  pub author_email: &'a str,
  pub author_timestamp: u32,
  /// `+hhmm`; empty for UTC
  pub author_timezone: &'a str,
  pub committer_name: &'a str,
  pub committer_email: &'a str,
  pub committer_timestamp: u32,
  pub committer_timezone: &'a str,
  pub message: &'a str,
  /// The resolve by words whose `tree` is `tree` and does not exist yet (`word_resolve`): the commit writes the
  /// resolved files onto the tree of the merge, and with them the trees that hold them
  pub resolution: Option<&'a WordResolution>,
}

pub struct CommitChain {
  git_executor: GitCommandExecutor,
  repo_path: String,
  signing: Signing,
  merger: Option<InteractiveCommand>,
  writer: Option<InteractiveCommand>,
  /// The temporary ref the commits of the running writer are written on
  writer_ref: String,
  /// The commits of the running writer by id, with their marks: a commit of the same stream is a parent by its mark
  marks: HashMap<String, usize>,
  /// The length of an object id, once a `checkpoint` of the running writer wrote its ref to disk: the end of the writer
  /// deletes the ref with the null id of that length
  checkpointed: Option<usize>,
}

impl CommitChain {
  pub fn new(git_executor: &GitCommandExecutor, repo_path: &str, signing: Signing) -> Self {
    Self {
      git_executor: git_executor.clone(),
      repo_path: repo_path.to_string(),
      signing,
      merger: None,
      writer: None,
      writer_ref: unique_temp_ref(),
      marks: HashMap::new(),
      checkpointed: None,
    }
  }

  /// Merge `commit` (a tree) into `target` (a tree) with `base` (a tree) as the merge base, as
  /// `merge-tree --write-tree --merge-base <base> <target> <commit>` does with the commits of these trees
  #[instrument(skip(self))]
  pub fn merge(&mut self, base: &str, target: &str, commit: &str) -> Result<MergeOutcome> {
    let merger = match &mut self.merger {
      Some(merger) => merger,
      None => self.merger.insert(
        self
          .git_executor
          .cmd(&["merge-tree", "--write-tree", "--stdin", "-z", "--no-messages"], &self.repo_path)
          .interactive(b'\0')?,
      ),
    };
    merger.send(&format!("{base} -- {target} {commit}"))?;
    // the merge is answered a field at a time, before the next line comes
    parse_batch_merge(|| merger.read_record(REPLY_TIMEOUT)).map(MergeOutcome::from)
  }

  /// Write `commit` and return its id
  #[instrument(skip(self, commit), fields(tree = commit.tree, parent = commit.parent))]
  pub fn write_commit(&mut self, commit: &ChainCommit<'_>) -> Result<String> {
    let author = ident(commit.author_name, commit.author_email, commit.author_timestamp, commit.author_timezone)?;
    let committer = ident(commit.committer_name, commit.committer_email, commit.committer_timestamp, commit.committer_timezone)?;
    let mark = self.marks.len() + 1;
    let from = self
      .marks
      .get(commit.parent)
      .map_or_else(|| commit.parent.to_string(), |parent_mark| format!(":{parent_mark}"));
    let message = complete_line(commit.message);

    let mut stream = Vec::with_capacity(320 + message.len());
    stream.extend_from_slice(format!("commit {}\nmark :{mark}\nauthor {author}\ncommitter {committer}\n", self.writer_ref).as_bytes());
    push_signature_placeholder(&mut stream, self.signing);
    stream.extend_from_slice(format!("data {}\n", message.len()).as_bytes());
    stream.extend_from_slice(&message);
    // the tree of the merge, whose files with the markers the resolved files replace
    let base_tree = commit.resolution.map_or(commit.tree, |resolution| resolution.merge_tree.as_str());
    let resolved_files = commit.resolution.map_or(&[][..], |resolution| resolution.files.as_slice());
    // a tree at the empty path replaces the whole tree of the commit
    stream.extend_from_slice(format!("\nfrom {from}\nM 040000 {base_tree} \"\"\n").as_bytes());
    for file in resolved_files {
      stream.extend_from_slice(format!("M {} inline {}\ndata {}\n", file.mode, quote_path(&file.path), file.content.len()).as_bytes());
      stream.extend_from_slice(&file.content);
      stream.push(b'\n');
    }
    stream.extend_from_slice(format!("\nget-mark :{mark}\n").as_bytes());
    if commit.resolution.is_some() {
      // the tree fast-import built must be the one the resolve computed, which the next merge of the chain reads
      stream.extend_from_slice(format!("ls :{mark} \"\"\n").as_bytes());
    }

    let writer = match &mut self.writer {
      Some(writer) => writer,
      None => self.writer.insert(
        self
          .git_executor
          .cmd(
            &["fast-import", "--quiet", "--done", "--date-format=raw", signed_commits_arg(self.signing)],
            &self.repo_path,
          )
          .interactive(b'\n')
          .map_err(|e| map_signing_error(e.context(format!("fast-import of {}", self.writer_ref)), self.signing))?,
      ),
    };
    writer.send_bytes(&stream).map_err(|error| map_signing_error(error, self.signing))?;
    let id = writer.read_line(REPLY_TIMEOUT).map_err(|error| map_signing_error(error, self.signing))?;
    if id.len() < 40 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
      bail!("fast-import answered {id:?} for a commit");
    }
    if commit.resolution.is_some() {
      // `040000 tree <id>\t`
      let listed = writer.read_line(REPLY_TIMEOUT)?;
      if listed.split_whitespace().nth(2) != Some(commit.tree) {
        bail!("fast-import built the tree {listed:?} for a resolve by words of the tree {}", commit.tree);
      }
      // the next merge of the chain, another process, reads the tree: the objects so far go to a pack it finds. The
      // commands run in order, so the answer to `progress` comes once the pack is written. The checkpoint also writes
      // the ref, which `flush` deletes
      self.checkpointed = Some(id.len());
      writer.send("checkpoint\nprogress checkpointed\n").map_err(|error| map_signing_error(error, self.signing))?;
      let progress = writer.read_line(REPLY_TIMEOUT).map_err(|error| map_signing_error(error, self.signing))?;
      if progress != "progress checkpointed" {
        bail!("fast-import answered {progress:?} to a checkpoint");
      }
    }
    self.marks.insert(id.clone(), mark);
    Ok(id)
  }

  /// End the writer, so other git processes read its commits; a later commit starts a new one
  pub fn flush(&mut self) -> Result<()> {
    self.marks.clear();
    let Some(mut writer) = self.writer.take() else {
      return Ok(());
    };
    debug!(writer_ref = %self.writer_ref, "ending the commit writer of the chain");
    let delete = self.checkpointed.take().map_or_else(String::new, |id_len| format!("from {}\n", "0".repeat(id_len)));
    let ended = writer.send(&format!("reset {}\n{delete}\ndone", self.writer_ref)).and_then(|()| writer.finish());
    // the next writer of the chain gets a fresh ref: a failed end may leave this one behind (the sync sweeps it)
    let writer_ref = std::mem::replace(&mut self.writer_ref, unique_temp_ref());
    ended.map_err(|e| map_signing_error(e.context(format!("fast-import of {writer_ref}")), self.signing))
  }

  /// Flush the commits and end both processes
  pub fn finish(mut self) -> Result<()> {
    let flushed = self.flush();
    if let Some(merger) = self.merger.take() {
      merger.finish()?;
    }
    flushed
  }
}

impl Drop for CommitChain {
  /// A chain left on an error still ends its writer with `done`: without it, `fast-import` dies on the early end of its
  /// stream and leaves a crash report in the git directory
  fn drop(&mut self) {
    if let Err(e) = self.flush() {
      warn!(error = %e, "cannot end the commit writer of the chain");
    }
  }
}

/// An identity line as `commit-tree` writes it from `GIT_*_NAME`, `GIT_*_EMAIL` and `GIT_*_DATE`: `Name <email>
/// <seconds> <tz>`, name and email without git's "crud" (`strbuf_addstr_without_crud` in `ident.c`); an empty name is an
/// error, as for `commit-tree`. A date without a timezone is UTC
fn ident(name: &str, email: &str, timestamp: u32, timezone: &str) -> Result<String> {
  let name = without_crud(name);
  if name.is_empty() {
    bail!("empty ident name (for <{email}>) not allowed");
  }
  let timezone = if timezone.is_empty() { "+0000" } else { timezone };
  Ok(format!("{name} <{}> {timestamp} {timezone}", without_crud(email)))
}

/// git's `crud`: control characters, the space and `,:;<>"\'`
const fn is_crud(c: u8) -> bool {
  c <= 32 || matches!(c, b',' | b':' | b';' | b'<' | b'>' | b'"' | b'\\' | b'\'')
}

/// `strbuf_addstr_without_crud`: crud cut at both ends, then `\n`, `<` and `>` dropped
fn without_crud(text: &str) -> String {
  let bytes = text.as_bytes();
  let start = bytes.iter().position(|&c| !is_crud(c)).unwrap_or(bytes.len());
  let end = bytes.iter().rposition(|&c| !is_crud(c)).map_or(start, |last| last + 1);
  let kept: Vec<u8> = bytes[start..end.max(start)].iter().copied().filter(|c| !matches!(c, b'\n' | b'<' | b'>')).collect();
  // only ASCII bytes are cut, so the rest is still UTF-8
  String::from_utf8(kept).unwrap_or_default()
}

#[cfg(test)]
#[path = "commit_chain_test.rs"]
mod commit_chain_test;
