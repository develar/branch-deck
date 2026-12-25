//! Which of the searched names each file has, so that a search reads only the files that can have a use. A check of a
//! large range searches thousands of names in thousands of files: a scan of every text for every name took 12 of the
//! 33 s of `landing_needs` in idea-1 (2026-12-25), one scan of every text for all names a fraction of a second.
//!
//! An index only leaves out: it may name a file that has no use (a comment, a longer name around a `$`), never miss one.

use code_symbols::summary::FileSummary;
use std::collections::{BTreeSet, HashMap};

/// A searched name, by its place in `WordIndex`
pub(crate) type WordId = usize;

/// The searched names
#[derive(Default)]
pub(crate) struct WordIndex {
  ids: HashMap<String, WordId>,
  /// The names with a character that no token of `in_text` has, a Kotlin name in backticks (thousands of tests) or
  /// `größe`, by their longest token: looked for as substrings, only in a text that has that token
  phrases: HashMap<String, Vec<(String, WordId)>>,
}

impl WordIndex {
  pub(crate) fn new<'w>(words: impl IntoIterator<Item = &'w str>) -> Self {
    let mut index = Self::default();
    for word in words {
      if index.ids.contains_key(word) {
        continue;
      }
      let id = index.ids.len();
      index.ids.insert(word.to_string(), id);
      if !word.bytes().all(is_token_byte) {
        let longest = tokens(word).max_by_key(|token| token.len()).unwrap_or_default();
        index.phrases.entry(longest.to_string()).or_default().push((word.to_string(), id));
      }
    }
    index
  }

  pub(crate) fn id(&self, word: &str) -> Option<WordId> {
    self.ids.get(word).copied()
  }

  /// The names that `text` has, each once: as a whole token, `$` a part of a name (JVM) or a border of it (`"$name"` in
  /// a Kotlin string)
  pub(crate) fn in_text(&self, text: &str) -> Vec<WordId> {
    let mut found = Vec::new();
    if self.ids.is_empty() {
      return found;
    }
    // a name without a token is looked for in every text
    let mut phrases: BTreeSet<&str> = self.phrases.get_key_value("").map(|(key, _)| key.as_str()).into_iter().collect();
    let mut add = |token: &str| {
      found.extend(self.id(token));
      phrases.extend(self.phrases.get_key_value(token).map(|(key, _)| key.as_str()));
    };
    for token in tokens(text) {
      add(token);
      if token.contains('$') {
        token.split('$').for_each(&mut add);
        // `$$name`, `$a$b`: from each `$` on, and up to each
        for (at, _) in token.match_indices('$') {
          add(&token[at..]);
          add(&token[at + 1..]);
          add(&token[..at]);
        }
      }
    }
    let phrases = phrases.into_iter().filter_map(|key| self.phrases.get(key)).flatten();
    found.extend(phrases.filter(|(word, _)| text.contains(word.as_str())).map(|(_, id)| *id));
    found.sort_unstable();
    found.dedup();
    found
  }

  /// The names that `summary` has
  pub(crate) fn in_summary(&self, summary: &FileSummary) -> Vec<WordId> {
    summary.names.iter().filter_map(|name| self.id(name)).collect()
  }
}

/// The runs of ASCII letters, digits, `_` and `$` in `text`
fn tokens(text: &str) -> impl Iterator<Item = &str> {
  text.split(|c: char| !u8::try_from(c).is_ok_and(is_token_byte)).filter(|token| !token.is_empty())
}

const fn is_token_byte(byte: u8) -> bool {
  byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

/// The places (`T`, the index of a file) that have each name, in the order they were added
#[derive(Default)]
pub(crate) struct Places {
  by_word: HashMap<WordId, Vec<usize>>,
}

impl Places {
  pub(crate) fn add(&mut self, place: usize, words: &[WordId]) {
    for word in words {
      self.by_word.entry(*word).or_default().push(place);
    }
  }

  /// The places that have one of `words`, each once, in their order
  pub(crate) fn of(&self, words: impl IntoIterator<Item = Option<WordId>>) -> Vec<usize> {
    let mut lists = words.into_iter().flatten().filter_map(|word| self.by_word.get(&word));
    let mut places = lists.next().cloned().unwrap_or_default();
    for list in lists {
      places.extend(list);
    }
    places.sort_unstable();
    places.dedup();
    places
  }
}

#[cfg(test)]
#[path = "word_index_test.rs"]
mod word_index_test;
