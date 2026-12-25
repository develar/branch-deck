//! Dangling references: a branch removes a declaration that its virtual tree still uses, because the commit that
//! changes the use is in another branch. Git merges such a branch cleanly, and it fails only when it is compiled
//! (`brd check`, `brd suggest`, `brd safe-push`).
//!
//! - **Declarations by the lines.** A removed line of a commit is a declaration when it declares a name that other files
//!   can use: a top-level type or function, a static member (used as `Stem.NAME`, the file's stem). Instance members and
//!   locals are not searched. Language by extension: JVM (Java, Kotlin, Groovy, Scala), C#, Rust, TypeScript and
//!   JavaScript, Python, Go. A C# type is searched by its name wherever it is declared: a block namespace indents the
//!   types of a file, so an indentation tells no nested type from a top-level one.
//! - **Only where the trees differ.** A use that the virtual tree of a branch has and HEAD's tree lacks can only be in a
//!   path where the two trees differ: the paths of the other branches' commits, a few hundred, not the whole tree. One
//!   `diff-tree --stdin` for all branches, one `cat-file --batch` for the blobs; the search runs in Rust.
//! - **Counts, not lines.** A path dangles when the virtual tree has more lines that use the name than HEAD's tree has,
//!   so a use another commit only reformatted is no dangling reference.
//! - **Evidence.** `fixed_by` is the commit outside the branch whose patch removes the use; without one the reference is
//!   only possible. The uses that landed on the baseline after the base (`<base> <baseline tip>`) are possible too:
//!   Patronus merges onto the baseline tip.
//! - The changed lines of each commit are the lines of the blocks of the diff views (`file_diffs::patch`), from one
//!   `log -z --raw --no-renames` and one `cat-file --batch` of the blobs, and are cached by commit id (`commit_lines`).
//! - **By the summaries** (`declaration_checks`, with `branchdeck.symbols on`): an instance or static member a branch
//!   removes, a form it changes and a declaration it adds again, on the same `diff-tree` and `cat-file` (`TreeSearch`),
//!   each a reference of its `DanglingKind`.
//! - **Rust scope** (`RustScope`): a name after a single `.` is a field or a method, never an item; with
//!   `branchdeck.symbols on`, which knows the crates (`SymbolInput::crates`), a file of another crate uses an item only
//!   through that crate (`Reached`), and a `pub(crate)` one not at all.

use crate::check::{BranchCheck, CheckOutcome};
use crate::diff_scan::{Renames, blob_pair, read_commit_changes};
use crate::symbol_dependencies::declaration_checks::{DeclarationFacts, DeclarationSearch, Fit, TreeForm, searches_of};
use crate::symbol_scan::SymbolInput;
use crate::word_index::{Places, WordId, WordIndex};
use anyhow::{Result, anyhow};
use code_symbols::extract::summarize;
use code_symbols::language::language_of as symbols_language_of;
use code_symbols::summary::{FileSummary, Role};
use file_diffs::blocks::BlobPair;
use file_diffs::patch::ChangedLines;
use file_diffs::service::FileDiffs;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::object_texts::read_texts;
use object_cache::cache::ObjectCache;
use object_cache::commit_diff::FileChange;
use object_cache::commit_lines::FileLines;
use regex::Regex;
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};
use tracing::{debug, instrument};

/// What a branch does to the declaration of a dangling reference
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DanglingKind {
  /// It removes the declaration
  Removed,
  /// It changes the form of the declaration (`declaration_checks`): its header, its parameters, its reach or the
  /// constructors of its type, and the use may not fit the new form
  Changed,
  /// It declares the key again (`declaration_checks`): the use is the other declaration, in a file its tree has and
  /// HEAD's lacks
  Duplicate,
}

/// A use of a name that a branch removes or changes, or a declaration of a name it adds again, in its virtual tree but
/// not in HEAD's tree (or on the baseline tip)
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "independent facts of a reference")]
pub struct DanglingReference {
  pub kind: DanglingKind,
  pub identifier: String,
  /// The path of the use
  pub file: String,
  /// The first line of the use in the tree that has it, 1-based
  pub line: u32,
  /// The commit of the branch that removes the declaration, changes it or declares it again
  pub removed_by: String,
  /// The commit outside the branch whose patch removes the use; `None` makes the reference only possible
  pub fixed_by: Option<String>,
  /// The use is on the baseline tip, which got it after the base of the branch
  pub on_baseline: bool,
  /// The summary can't tell that the use breaks (`declaration_checks::Fit::Unknown`: a changed return type or
  /// nullability, new type parameters, a suspend call in the lambda of an unknown function): only possible, with
  /// `fixed_by` too
  pub possible: bool,
  /// The lines `fixed_by` adds in `file` use a name the branch declares (the fix needs the branch): stacking one
  /// branch on the other can't help, moving the fix into `removed_by` does
  pub mutual: bool,
  /// The syntax trees of both sides confirmed the uses (`code_symbols`); `false` where the lines alone found them: a
  /// language without a grammar, or a file the parser can't read well
  pub by_syntax: bool,
  /// Where the declaration is that `removed_by` removes, changes or adds
  pub declared_in: DeclaredIn,
}

/// The place of the declaration of a dangling reference
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredIn {
  pub file: String,
  /// 1-based, in the file before `removed_by` (after it for a duplicate); `None` when that file can't be read
  pub line: Option<u32>,
}

/// The syntax summaries of the blobs the checks of a session read, by their `cat-file` name, parsed once per session
/// and never written to the object cache: the blobs of a virtual tree are new in every trial
#[derive(Debug, Default)]
pub struct SyntaxMemo {
  summaries: Mutex<HashMap<String, Option<Arc<FileSummary>>>>,
}

impl SyntaxMemo {
  /// The summary of `text`, the blob `name` of `path`; `None` for a language without a grammar and a file the parser
  /// can't read well (a twentieth of its bytes in errors, or cut by the budget)
  fn summary(&self, name: &str, path: &str, text: &str) -> Option<Arc<FileSummary>> {
    if let Some(known) = self.summaries.lock().ok()?.get(name) {
      return known.clone();
    }
    let summary = symbols_language_of(path)
      .map(|language| summarize(language, path, text.as_bytes()))
      .filter(|summary| !summary.is_degraded() && !summary.truncated)
      .map(Arc::new);
    self.summaries.lock().ok()?.insert(name.to_string(), summary.clone());
    summary
  }
}

/// The uses of a path on the side with the uses and on the other side, as `Search::uses` gives them, and whether the
/// syntax trees filtered them
type SidesUses<'a> = (Vec<(usize, &'a str)>, Vec<(usize, &'a str)>, bool);

/// The candidate lines of `uses` on which the syntax tree has a use of `name`: a comment, a string, a local of the
/// same name, a key or a named argument and an `override` member are none, nor, for a function without a receiver
/// (`receiverless`), a call on an expression (`x.name()`). A subtraction only: what the tree can't place stays out,
/// what the lines missed is not added
fn on_syntax<'a>(uses: Vec<(usize, &'a str)>, summary: &FileSummary, name: &str, receiverless: bool) -> Vec<(usize, &'a str)> {
  // `override fun name` declares a member: the line search takes it for a use, the syntax tree must not confirm it
  let lines: HashSet<usize> = summary
    .references_to(name)
    .filter(|reference| reference.role != Role::Override)
    // an empty qualifier is an expression or a local before `.name`: a member or an extension, not this function
    .filter(|reference| !(receiverless && reference.qualifier.as_ref().is_some_and(Vec::is_empty)))
    .filter_map(|reference| usize::try_from(reference.line).ok())
    .collect();
  uses.into_iter().filter(|(index, _)| lines.contains(&(index + 1))).collect()
}

impl DanglingReference {
  /// Whether a commit proves it: one outside the branch changed the use
  pub const fn is_confirmed(&self) -> bool {
    self.fixed_by.is_some() && !self.on_baseline && !self.possible
  }
}

/// The source languages whose declarations are read; a use is searched in the files of the same language
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Language {
  Jvm,
  CSharp,
  Rust,
  Script,
  Python,
  Go,
}

fn language_of(path: &str) -> Option<Language> {
  let extension = path.rsplit_once('.')?.1;
  Some(match extension {
    "java" | "kt" | "kts" | "groovy" | "scala" => Language::Jvm,
    "cs" => Language::CSharp,
    "rs" => Language::Rust,
    "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => Language::Script,
    "py" => Language::Python,
    "go" => Language::Go,
    _ => return None,
  })
}

/// How other files use a declared name
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
  /// A top-level type, function or constant: by its name
  TopLevel,
  /// A static member or a nested type: qualified by the stem of its file (`AcpScenarioAgent.CONTROL_URL_ENV`)
  Member,
  /// A Rust item of `pub(crate)`, `pub(super)` or `pub(in …)`: by its name, in its own crate only
  Crate,
  /// Visible in its own file only
  Private,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Declaration {
  name: String,
  reach: Reach,
  /// A Kotlin top-level function that is no extension: no expression calls it (`x.name()`)
  receiverless: bool,
}

/// An annotation before a declaration (`@Deprecated`, `@JvmStatic`, `#[inline]`)
const ANNOTATIONS: &str = r"(?:@[\w.]+(?:\([^)]*\))?\s+)*";

static JVM_TYPE: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(&format!(
    r"^(?P<indent>\s*){ANNOTATIONS}(?P<mods>(?:(?:public|protected|private|internal|static|final|abstract|sealed|non-sealed|open|data|value|inline|enum|annotation|inner|expect|actual|strictfp|fun)\s+)*)(?:class|interface|enum|record|object|@interface|typealias)\s+(?P<name>[A-Za-z_$][\w$]*)"
  ))
  .expect("valid regex")
});
static KOTLIN_FUN: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(&format!(
    r"^(?P<indent>\s*){ANNOTATIONS}(?P<mods>(?:(?:public|protected|private|internal|open|override|abstract|final|inline|suspend|tailrec|operator|infix|external|expect|actual)\s+)*)fun\s+(?:<[^>]*>\s*)?(?P<receiver>[\w$.<>?, ]+\.)?(?P<name>[A-Za-z_$][\w$]*)\s*\("
  ))
  .expect("valid regex")
});
static KOTLIN_PROPERTY: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(&format!(
    r"^(?P<indent>\s*){ANNOTATIONS}(?P<mods>(?:(?:public|protected|private|internal|const|lateinit|override|open|expect|actual)\s+)*)(?:val|var)\s+(?:[\w$.<>?, ]+\.)?(?P<name>[A-Za-z_$][\w$]*)\b"
  ))
  .expect("valid regex")
});
static JAVA_MEMBER: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(&format!(
    r"^(?P<indent>\s*){ANNOTATIONS}(?P<mods>(?:(?:public|protected|private|static|final|abstract|synchronized|native|transient|volatile|default)\s+)+)(?:<[^>]*>\s*)?[\w$.<>\[\], ?]+?\s+(?P<name>[A-Za-z_$][\w$]*)\s*[=;(]"
  ))
  .expect("valid regex")
});
/// A constant of an interface, implicitly static: `String CONTROL_URL_ENV = "…";`
static JAVA_INTERFACE_CONSTANT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?P<indent>\s+)[\w$.<>\[\]]+\s+(?P<name>[A-Z][A-Z0-9_]+)\s*=").expect("valid regex"));
/// The attributes before a C# declaration on its line (`[Obsolete] `, `[Fact, Trait("a", "b")] `)
const CSHARP_ATTRIBUTES: &str = r"(?:\[[^\]]*\]\s*)*";
static CSHARP_TYPE: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(&format!(
    r"^(?P<indent>\s*){CSHARP_ATTRIBUTES}(?P<mods>(?:(?:public|protected|private|internal|static|sealed|abstract|partial|unsafe|new|file|readonly|ref)\s+)*)(?:(?:class|struct|interface|enum|record(?:\s+(?:struct|class))?)\s+|delegate\s+[\w.<>\[\],? ]+?\s+)(?P<name>[A-Za-z_]\w*)"
  ))
  .expect("valid regex")
});
/// A C# member with a modifier: a method, a property, a field, a constant, an event
static CSHARP_MEMBER: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(&format!(
    r"^(?P<indent>\s*){CSHARP_ATTRIBUTES}(?P<mods>(?:(?:public|protected|private|internal|static|readonly|const|virtual|override|abstract|sealed|new|extern|unsafe|async|volatile|required|partial|event)\s+)+)[\w.<>\[\],? ]+?\s+(?P<name>[A-Za-z_]\w*)\s*(?:<[^>]*>\s*)?[=;({{]"
  ))
  .expect("valid regex")
});
static RUST_ITEM: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(
    r#"^(?P<indent>\s*)(?P<pub>pub(?:\([^)]*\))?\s+)?(?:(?:async|const|unsafe|extern\s+"[^"]*")\s+)*(?:fn|struct|enum|trait|const|static|type|union|mod)\s+(?P<name>[A-Za-z_]\w*)"#,
  )
  .expect("valid regex")
});
/// A name in a Rust `use` tree
static RUST_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z_]\w*").expect("valid regex"));
static RUST_MACRO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?P<indent>\s*)macro_rules!\s+(?P<name>[A-Za-z_]\w*)").expect("valid regex"));
static SCRIPT_EXPORT: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(r"^(?P<indent>\s*)(?P<export>export\s+(?:default\s+)?)?(?:declare\s+)?(?:abstract\s+)?(?:async\s+)?(?:function\*?|class|const|let|var|interface|type|enum|namespace)\s+(?P<name>[A-Za-z_$][\w$]*)").expect("valid regex")
});
static PYTHON_DEFINITION: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"^(?:(?:async\s+)?def\s+(?P<function>\w+)\s*\(|class\s+(?P<class>\w+)|(?P<constant>[A-Z][A-Z0-9_]+)\s*(?::[^=]*)?=)").expect("valid regex"));
static GO_DEFINITION: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"^(?:func\s+(?P<function>\w+)\s*[\[(]|type\s+(?P<type>\w+)|(?:var|const)\s+(?P<value>\w+))").expect("valid regex"));
static JVM_PACKAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*package\s+(?P<name>[\w.]+)").expect("valid regex"));

/// The shortest name searched: shorter ones are everywhere
const MIN_NAME_LENGTH: usize = 3;
/// The largest blob searched
const MAX_BLOB_BYTES: usize = 1 << 20;
/// The most paths of the baseline after the base that are searched; a baseline far ahead is left out
const MAX_BASELINE_PATHS: usize = 2000;

/// The declaration a line of a file in `language` makes, if other files (or its own) can use it
fn declaration_of(language: Language, line: &str) -> Option<Declaration> {
  let indented = |captures: &regex::Captures| captures.name("indent").is_some_and(|indent| !indent.as_str().is_empty());
  let has_mod = |captures: &regex::Captures, modifier: &str| captures.name("mods").is_some_and(|mods| mods.as_str().split_whitespace().any(|m| m == modifier));
  let declaration = |name: &str, reach: Reach| {
    (name.len() >= MIN_NAME_LENGTH).then(|| Declaration {
      name: name.to_string(),
      reach,
      receiverless: false,
    })
  };
  match language {
    Language::Jvm => {
      if let Some(captures) = JVM_TYPE.captures(line) {
        let reach = if has_mod(&captures, "private") {
          Reach::Private
        } else if indented(&captures) {
          Reach::Member
        } else {
          Reach::TopLevel
        };
        return declaration(&captures["name"], reach);
      }
      for (regex, function) in [(&*KOTLIN_FUN, true), (&*KOTLIN_PROPERTY, false)] {
        if let Some(captures) = regex.captures(line) {
          return match (has_mod(&captures, "private"), indented(&captures), has_mod(&captures, "const")) {
            (true, _, _) => declaration(&captures["name"], Reach::Private),
            (false, false, _) => declaration(&captures["name"], Reach::TopLevel).map(|declaration| Declaration {
              receiverless: function && captures.name("receiver").is_none(),
              ..declaration
            }),
            // a constant of an object or a companion; other members are instance members
            (false, true, true) => declaration(&captures["name"], Reach::Member),
            (false, true, false) => None,
          };
        }
      }
      if let Some(captures) = JAVA_MEMBER.captures(line) {
        return match (has_mod(&captures, "private"), has_mod(&captures, "static")) {
          (true, _) => declaration(&captures["name"], Reach::Private),
          (false, true) => declaration(&captures["name"], Reach::Member),
          (false, false) => None,
        };
      }
      let captures = JAVA_INTERFACE_CONSTANT.captures(line)?;
      declaration(&captures["name"], Reach::Member)
    }
    Language::CSharp => {
      if let Some(captures) = CSHARP_TYPE.captures(line) {
        let reach = if has_mod(&captures, "private") || has_mod(&captures, "file") {
          Reach::Private
        } else {
          Reach::TopLevel
        };
        return declaration(&captures["name"], reach);
      }
      let captures = CSHARP_MEMBER.captures(line)?;
      // an extension method is called on its receiver (`x.Name()`), by its name; another static member or a constant
      // by its type, the file's stem by convention (`Defaults.Limit`); an instance member is not searched
      let extension = line.contains("(this ");
      match (has_mod(&captures, "private"), has_mod(&captures, "static") || has_mod(&captures, "const")) {
        (true, _) => declaration(&captures["name"], Reach::Private),
        (false, true) if extension => declaration(&captures["name"], Reach::TopLevel),
        (false, true) => declaration(&captures["name"], Reach::Member),
        (false, false) => None,
      }
    }
    Language::Rust => {
      let captures = RUST_ITEM.captures(line).or_else(|| RUST_MACRO.captures(line))?;
      if indented(&captures) {
        return None;
      }
      let visibility = captures.name("pub").map(|visibility| visibility.as_str().trim_end());
      let reach = match visibility.and_then(|visibility| visibility.strip_prefix("pub(")) {
        // `pub(self)` is private; `pub(crate)`, `pub(super)` and `pub(in path)` end at the crate
        Some(scope) if scope.trim_start().starts_with("self") => Reach::Private,
        Some(_) => Reach::Crate,
        None if visibility.is_some() || captures.get(0).is_some_and(|m| m.as_str().contains("macro_rules!")) => Reach::TopLevel,
        None => Reach::Private,
      };
      declaration(&captures["name"], reach)
    }
    Language::Script => {
      let captures = SCRIPT_EXPORT.captures(line)?;
      if indented(&captures) {
        return None;
      }
      let reach = if captures.name("export").is_some() { Reach::TopLevel } else { Reach::Private };
      declaration(&captures["name"], reach)
    }
    Language::Python => {
      let captures = PYTHON_DEFINITION.captures(line)?;
      let name = ["function", "class", "constant"].iter().find_map(|group| captures.name(group))?.as_str();
      declaration(name, if name.starts_with('_') { Reach::Private } else { Reach::TopLevel })
    }
    Language::Go => {
      let captures = GO_DEFINITION.captures(line)?;
      let name = ["function", "type", "value"].iter().find_map(|group| captures.name(group))?.as_str();
      declaration(name, if name.starts_with(char::is_uppercase) { Reach::TopLevel } else { Reach::Private })
    }
  }
}

/// The stem of a path: `AcpScenarioAgent` of `src/acp/AcpScenarioAgent.java`
fn stem(path: &str) -> &str {
  let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
  name.split_once('.').map_or(name, |(stem, _)| stem)
}

/// `pattern` as a whole word: no identifier character (a JVM name may have `$`) before or after it
fn whole_word(pattern: &str) -> Regex {
  Regex::new(&format!("(?:^|[^A-Za-z0-9_$]){pattern}(?:$|[^A-Za-z0-9_$])")).expect("an escaped pattern is a valid regex")
}

/// How a removed declaration is searched
struct Search<'a> {
  name: String,
  /// The file it was removed from
  file: String,
  language: Language,
  removed_by: String,
  /// The uses in the files of `language`; `None` searches only `file`
  pattern: Option<Regex>,
  /// The unqualified uses in `file` itself, for a private declaration or a member: a top-level one is found by
  /// `pattern`, and one moved within its package still resolves there
  local_pattern: Option<Regex>,
  /// A top-level JVM declaration moved to other files: searched as `<old package>.<name>` once the packages are read,
  /// when they differ
  moved: Option<Moved>,
  /// A Kotlin top-level function that is no extension: by the syntax trees, a call on an expression is none
  receiverless: bool,
  /// A Rust item of a known crate (`branchdeck.symbols on`, `rust_crate_of`): which files of other crates reach it
  rust: Option<RustScope<'a>>,
}

/// The crate of a removed Rust item, which a file of another crate must name to use it
struct RustScope<'a> {
  symbols: &'a SymbolInput,
  /// The directory of its crate (`rust_crate_of`)
  home: String,
  /// The name of its crate, as Rust code names it
  crate_name: String,
  /// `pub(crate)`, `pub(super)`, `pub(in …)`: no file of another crate uses it
  crate_only: bool,
  /// A `use` of the crate, its tree in `tree`
  use_of_crate: Regex,
}

/// How a file reaches a removed Rust item
enum Reached {
  /// It is in the item's crate, or its crate is not known: every use counts
  Anywhere,
  /// A file of another crate: a path that starts with the crate's name, or with a name its `use` trees of the crate
  /// bind (`names`), counts, and a bare name where one of them names the item or a glob (`bare`)
  Through { bare: bool, names: HashSet<String> },
  /// A file of another crate, and the item is visible in its own crate only
  Nowhere,
}

/// The `cat-file` names of the old file of a moved declaration and of the files it moved to
struct Moved {
  old_file: String,
  new_files: Vec<String>,
}

impl Search<'_> {
  /// The regex for a use in `path`, or `None` when the path isn't searched
  fn pattern_for(&self, path: &str) -> Option<&Regex> {
    if path == self.file
      && let Some(local) = &self.local_pattern
    {
      return Some(local);
    }
    self.pattern.as_ref().filter(|_| language_of(path) == Some(self.language))
  }

  /// The lines of `text` that use the name, without the lines that declare it
  fn uses<'t>(&self, path: &str, text: &'t str) -> Vec<(usize, &'t str)> {
    // most blobs don't name it at all: one substring search instead of one per line
    if !text.contains(self.name.as_str()) {
      return Vec::new();
    }
    let Some(pattern) = self.pattern_for(path) else { return Vec::new() };
    let reached = self.reached(path, text);
    if matches!(reached, Reached::Nowhere) {
      return Vec::new();
    }
    let language = language_of(path);
    text
      .lines()
      .enumerate()
      .filter(|(_, line)| line.contains(self.name.as_str()) && pattern.is_match(line) && self.names_it(line, &reached))
      .filter(|(_, line)| {
        language
          .and_then(|language| declaration_of(language, line))
          .is_none_or(|declaration| declaration.name != self.name)
      })
      .collect()
  }

  /// How many of `lines` use the name, in a file `reached` as its text in the branch's tree is
  fn count_in<'l>(&self, path: &str, lines: impl IntoIterator<Item = &'l String>, reached: &Reached) -> usize {
    let Some(pattern) = self.pattern_for(path) else { return 0 };
    lines
      .into_iter()
      .filter(|line| line.contains(self.name.as_str()) && pattern.is_match(line) && self.names_it(line, reached))
      .count()
  }

  /// How the file `path` of `text` reaches the removed item: of another crate only for a Rust item of a known crate,
  /// and a file whose crate is known (`rust_crate_of`)
  fn reached(&self, path: &str, text: &str) -> Reached {
    let Some(rust) = &self.rust else { return Reached::Anywhere };
    match rust_crate_of(rust.symbols, path) {
      Some(home) if home != rust.home => {}
      _ => return Reached::Anywhere,
    }
    if rust.crate_only {
      return Reached::Nowhere;
    }
    let mut bare = false;
    let mut names = HashSet::new();
    for captures in rust.use_of_crate.captures_iter(text) {
      let tree = &captures["tree"];
      bare |= tree.contains('*');
      // `self`, `super` and `crate` before `::` name the file's own modules
      for word in RUST_WORD
        .find_iter(tree)
        .map(|word| word.as_str())
        .filter(|word| !matches!(*word, "self" | "super" | "crate" | "as"))
      {
        bare |= word == self.name;
        names.insert(word.to_string());
      }
    }
    Reached::Through { bare, names }
  }

  /// Whether `line`, which the pattern matches, names the declaration where it can mean it. In Rust a name after a
  /// single `.` is a field or a method (`.collect()`), never an item (`..` is a range), and a file of another crate
  /// names the item through its crate (`reached`)
  fn names_it(&self, line: &str, reached: &Reached) -> bool {
    if self.language != Language::Rust {
      return true;
    }
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    line.match_indices(self.name.as_str()).any(|(start, _)| {
      let (before, after) = (&line[..start], &line[start + self.name.len()..]);
      if before.ends_with(is_word) || after.starts_with(is_word) {
        return false;
      }
      let before = before.trim_end();
      if before.ends_with('.') && !before.ends_with("..") {
        return false;
      }
      match reached {
        Reached::Anywhere => true,
        Reached::Nowhere => false,
        Reached::Through { bare, names } => match path_head(before) {
          None => *bare,
          Some(head) => self.rust.as_ref().is_some_and(|rust| head == rust.crate_name) || names.contains(head),
        },
      }
    })
  }
}

/// The first segment of the Rust path that ends at the end of `before` (`a` of `x = a::b::`), `None` for a bare name; a
/// segment that is no name (`<T as Trait>::`, a leading `::`) ends the path
fn path_head(before: &str) -> Option<&str> {
  let mut rest = before.trim_end();
  let mut head = None;
  while let Some(path) = rest.strip_suffix("::") {
    let path = path.trim_end();
    let start = path
      .char_indices()
      .rev()
      .take_while(|(_, c)| c.is_ascii_alphanumeric() || *c == '_')
      .last()
      .map_or(path.len(), |(index, _)| index);
    if start == path.len() {
      break;
    }
    head = Some(&path[start..]);
    rest = path[..start].trim_end();
  }
  head
}

/// Whether an added line of `remaining` uses a name that the added lines of `moved` declare for other files (a top-level
/// declaration by its name, a member as `<stem>.<name>`): a move of `moved` alone would leave that use without its
/// declaration. A heuristic by the lines, as the dangling references are; a declaration line itself is no use
pub(crate) fn uses_added_declarations<'a>(moved: impl IntoIterator<Item = &'a FileLines>, remaining: impl IntoIterator<Item = &'a FileLines>) -> bool {
  let mut searches: Vec<(Language, String, Regex)> = Vec::new();
  for file in moved {
    let Some(language) = language_of(&file.path) else { continue };
    for line in &file.added {
      match declaration_of(language, line) {
        Some(Declaration {
          name,
          reach: Reach::TopLevel | Reach::Crate,
          ..
        }) => searches.push((language, name.clone(), whole_word(&regex::escape(&name)))),
        Some(Declaration { name, reach: Reach::Member, .. }) => {
          let pattern = whole_word(&format!(r"{}\s*\.\s*{}", regex::escape(stem(&file.path)), regex::escape(&name)));
          searches.push((language, name, pattern));
        }
        _ => {}
      }
    }
  }
  if searches.is_empty() {
    return false;
  }
  remaining.into_iter().any(|file| {
    let Some(language) = language_of(&file.path) else { return false };
    file.added.iter().any(|line| {
      searches.iter().any(|(searched, name, pattern)| {
        *searched == language && line.contains(name.as_str()) && pattern.is_match(line) && declaration_of(language, line).is_none_or(|declaration| declaration.name != *name)
      })
    })
  })
}

/// The changed lines of `ids` in the files of the known languages, from the cache, then one `git log` and the blocks
/// of `file_diffs` for the rest
#[instrument(skip(git, ids, cache, file_diffs), fields(commits = ids.len()))]
pub fn read_commit_lines(git: &GitCommandExecutor, repository_path: &str, ids: &[String], cache: &ObjectCache, file_diffs: &FileDiffs) -> Result<HashMap<String, Vec<FileLines>>> {
  let mut lines = cache.get_commit_lines(ids);
  let missing: Vec<String> = ids.iter().filter(|id| !lines.contains_key(*id)).cloned().collect();
  if missing.is_empty() {
    return Ok(lines);
  }
  // without renames, a moved file removes its declarations from the old path and adds them at the new one
  let diffs = read_commit_changes(git, repository_path, &missing, Renames::Off)?;
  // a file of a known language with a text on one side at least: a symlink side has none, and is empty
  let read_lines = |change: &FileChange| language_of(&change.path).is_some() && (change.old_blob.is_some() || change.new_blob.is_some());
  let pairs: Vec<BlobPair<'_>> = diffs.iter().flat_map(|diff| &diff.files).filter(|change| read_lines(change)).map(blob_pair).collect();
  let mut changed = file_diffs.changed_lines_of(git, repository_path, cache, &pairs)?.into_iter();
  let mut read: HashMap<String, Vec<FileLines>> = HashMap::with_capacity(diffs.len());
  for diff in &diffs {
    let files = read.entry(diff.id.clone()).or_default();
    for change in diff.files.iter().filter(|change| read_lines(change)) {
      let Some(ChangedLines { mut removed, mut added }) = changed.next().flatten() else {
        continue;
      };
      if removed.is_empty() && added.is_empty() {
        continue;
      }
      removed.truncate(MAX_LINES_PER_FILE);
      added.truncate(MAX_LINES_PER_FILE);
      files.push(FileLines {
        path: change.path.clone(),
        removed,
        added,
      });
    }
  }
  cache.put_commit_lines(read.iter().map(|(id, files)| (id.as_str(), files)));
  lines.extend(read);
  Ok(lines)
}

/// The most lines kept per file and side: a generated file of thousands of lines declares nothing anyone looks for
const MAX_LINES_PER_FILE: usize = 5000;

/// What a dangling-reference check needs besides the trial builds
pub struct DanglingInput<'a> {
  /// HEAD, whose tree has every commit
  pub head: &'a str,
  /// The commit the root branches are built on
  pub base: Option<&'a str>,
  /// The baseline tip, when it is ahead of `base`
  pub baseline_tip: Option<&'a str>,
  /// Every commit ahead of the baseline, oldest first
  pub commits: &'a [String],
  /// The changed lines of `commits`
  pub lines: &'a HashMap<String, Vec<FileLines>>,
  /// Only the references of these branches; `None` for every built branch
  pub of: Option<&'a [String]>,
  /// The syntax trees that filter the uses the lines find; `None` with `branchdeck.symbols` off
  pub syntax: Option<&'a SyntaxMemo>,
  /// The summaries and changes of `commits` for the checks by the declarations (`declaration_checks`); `None` unless
  /// `branchdeck.symbols` is `on` and a commit changes a source file of a grammar
  pub declarations: Option<DeclarationFacts<'a>>,
}

/// One pair of trees that `diff-tree` compares: `(the side with the uses, the other side)`, and per path the blobs
struct TreeDiff {
  paths: BTreeMap<String, SideBlobs>,
}

/// The blob of a path on the side with the uses and on the other side; `None` for a side without the path
type SideBlobs = (Option<String>, Option<String>);

/// The dangling references of each built branch of a check, by branch
#[instrument(skip_all, fields(branches = branches.len()))]
pub fn find_dangling_references(
  git: &GitCommandExecutor,
  repository_path: &str,
  input: &DanglingInput<'_>,
  branches: &[BranchCheck],
) -> Result<BTreeMap<String, Vec<DanglingReference>>> {
  let position: HashMap<&str, usize> = input.commits.iter().enumerate().map(|(index, id)| (id.as_str(), index)).collect();
  let by_name: HashMap<&str, &BranchCheck> = branches.iter().map(|branch| (branch.name.as_str(), branch)).collect();

  // per built branch: the searches of the declarations it removes, and what its virtual tree holds
  struct Built<'a> {
    name: &'a str,
    head: &'a str,
    searches: Vec<Search<'a>>,
    /// The commits in the virtual tree: the branch's and its ancestors'
    members: HashSet<&'a str>,
    /// The names its commits and its ancestors' declare
    declared: HashSet<String>,
    /// What its commits remove, change or declare again, searched by the syntax trees
    declarations: Vec<DeclarationSearch<'a>>,
  }
  let mut built: Vec<Built> = Vec::new();
  let mut packages_needed: Vec<String> = Vec::new();
  for branch in branches {
    let CheckOutcome::Ok { head } = &branch.outcome else { continue };
    if input.of.is_some_and(|of| !of.contains(&branch.name)) {
      continue;
    }
    let mut members: HashSet<&str> = branch.commits.iter().map(String::as_str).collect();
    let mut ancestor = branch.built_on.as_deref();
    // bounded: a broken stack can't loop
    for _ in 0..branches.len() {
      let Some(name) = ancestor else { break };
      let Some(parent) = by_name.get(name) else { break };
      members.extend(parent.commits.iter().map(String::as_str));
      ancestor = parent.built_on.as_deref();
    }

    // the declarations the members add, by name -> files
    let mut added: HashMap<String, HashSet<String>> = HashMap::new();
    for id in &members {
      for file in input.lines.get(*id).into_iter().flatten() {
        let Some(language) = language_of(&file.path) else { continue };
        for line in &file.added {
          if let Some(declaration) = declaration_of(language, line) {
            added.entry(declaration.name).or_default().insert(file.path.clone());
          }
        }
      }
    }

    let mut removed: BTreeMap<(String, String), (Declaration, &str)> = BTreeMap::new();
    let mut own: Vec<&String> = branch.commits.iter().collect();
    own.sort_by_key(|id| position.get(id.as_str()).copied().unwrap_or(usize::MAX));
    let declarations = input.declarations.map_or_else(Vec::new, |facts| {
      let own: Vec<&str> = own.iter().map(|id| id.as_str()).collect();
      searches_of(facts, &own, &members)
    });
    for id in own {
      for file in input.lines.get(id).into_iter().flatten() {
        let Some(language) = language_of(&file.path) else { continue };
        for line in &file.removed {
          let Some(declaration) = declaration_of(language, line) else { continue };
          removed.insert((declaration.name.clone(), file.path.clone()), (declaration, id.as_str()));
        }
      }
    }

    let mut searches = Vec::new();
    for ((name, file), (declaration, removed_by)) in removed {
      let language = language_of(&file).expect("a file with a declaration has a language");
      let moved_to: Vec<&String> = added.get(&name).map_or_default(|files| files.iter().filter(|other| **other != file).collect());
      let escaped = regex::escape(&name);
      let by_name = matches!(declaration.reach, Reach::TopLevel | Reach::Crate);
      let (pattern, moved) = match declaration.reach {
        // a private declaration made visible elsewhere: its file imports it from there
        Reach::Private if !moved_to.is_empty() => continue,
        Reach::Private => (None, None),
        // a member moved with its class (a file of the same stem elsewhere) keeps its qualified name
        Reach::Member if moved_to.iter().any(|other| stem(other) == stem(&file)) => continue,
        Reach::Member => (Some(whole_word(&format!(r"{}\s*\.\s*(?:Companion\s*\.\s*)?{escaped}", regex::escape(stem(&file))))), None),
        Reach::TopLevel | Reach::Crate if moved_to.is_empty() => (Some(whole_word(&escaped)), None),
        // a moved top-level declaration breaks the imports of its old package only
        Reach::TopLevel if language == Language::Jvm => {
          let moved = Moved {
            old_file: format!("{removed_by}^:{file}"),
            new_files: moved_to.iter().map(|other| format!("{head}:{other}")).collect(),
          };
          packages_needed.push(moved.old_file.clone());
          packages_needed.extend(moved.new_files.iter().cloned());
          (None, Some(moved))
        }
        Reach::TopLevel | Reach::Crate => continue,
      };
      let rust = if language == Language::Rust && by_name {
        input.declarations.and_then(|facts| rust_scope(facts.input, &file, declaration.reach == Reach::Crate))
      } else {
        None
      };
      searches.push(Search {
        local_pattern: (!by_name).then(|| whole_word(&escaped)),
        name,
        file,
        language,
        removed_by: removed_by.to_string(),
        pattern,
        moved,
        receiverless: declaration.receiverless,
        rust,
      });
    }
    if searches.is_empty() && declarations.is_empty() {
      continue;
    }
    built.push(Built {
      name: &branch.name,
      head,
      searches,
      members,
      declared: added.into_keys().collect(),
      declarations,
    });
  }
  if built.is_empty() {
    return Ok(BTreeMap::new());
  }

  // one diff-tree: each virtual tree against HEAD's tree, and the baseline tip against the base
  let mut pairs: Vec<(String, String)> = built.iter().map(|branch| (branch.head.to_string(), input.head.to_string())).collect();
  // the baseline tip ahead of the base; on the local baseline branch the tip is HEAD itself
  let baseline = input.baseline_tip.zip(input.base).filter(|(tip, base)| tip != base && *tip != input.head);
  if let Some((tip, base)) = baseline {
    pairs.push((tip.to_string(), base.to_string()));
  }
  let diffs = diff_trees(git, repository_path, &pairs)?;

  // the searched names, and which of them each summary of the commits has: a search reads only the files with its name
  let words = WordIndex::new(built.iter().flat_map(|branch| {
    let declarations = branch.declarations.iter().flat_map(|search| search.words().iter().map(String::as_str));
    branch.searches.iter().map(|search| search.name.as_str()).chain(declarations)
  }));
  let mut summary_words: HashMap<&str, Vec<WordId>> = HashMap::new();
  if let Some(facts) = input.declarations {
    for blob in diffs.iter().flat_map(|(_, diff)| diff.paths.values()).filter_map(|(ours, _)| ours.as_deref()) {
      if let Some(summary) = facts.input.summaries.get(blob) {
        summary_words.entry(blob).or_insert_with(|| words.in_summary(summary));
      }
    }
  }

  // one cat-file: the blobs of the searched paths, the removing files in each virtual tree, and the packages
  let mut names: Vec<String> = Vec::new();
  let mut index_of: HashMap<String, usize> = HashMap::new();
  let mut want = |name: String, names: &mut Vec<String>| {
    if !index_of.contains_key(&name) {
      index_of.insert(name.clone(), names.len());
      names.push(name);
    }
  };
  for (branch, (_, diff)) in built.iter().zip(&diffs) {
    let mut declarations_of: HashMap<WordId, Vec<&DeclarationSearch<'_>>> = HashMap::new();
    for search in &branch.declarations {
      for word in search.words().iter().filter_map(|word| words.id(word)) {
        declarations_of.entry(word).or_default().push(search);
      }
    }
    for (path, (ours, theirs)) in &diff.paths {
      // a declaration search reads a blob whose summary the commits don't have, or one that names it
      let declarations_want = || {
        input.declarations.is_some_and(|facts| {
          let searches = |search: &DeclarationSearch<'_>| search.searches(facts.input, path);
          match ours.as_deref().and_then(|blob| summary_words.get(blob)) {
            Some(named) => named.iter().filter_map(|word| declarations_of.get(word)).flatten().any(|search| searches(search)),
            None => branch.declarations.iter().any(searches),
          }
        })
      };
      if branch.searches.iter().any(|search| search.pattern_for(path).is_some()) || declarations_want() {
        ours.iter().chain(theirs).for_each(|blob| want(blob.clone(), &mut names));
      }
    }
    for search in &branch.searches {
      want(format!("{}:{}", branch.head, search.file), &mut names);
      // the file the declaration was removed from, for its line
      want(format!("{}^:{}", search.removed_by, search.file), &mut names);
    }
    if let Some(facts) = input.declarations {
      for search in &branch.declarations {
        let name = branch_file(facts, diff, branch.head, search.file);
        if !facts.input.summaries.contains_key(&name) {
          want(name, &mut names);
        }
      }
    }
  }
  let baseline_diff = baseline.and_then(|_| diffs.last()).map(|(_, diff)| diff).filter(|diff| {
    let fits = diff.paths.len() <= MAX_BASELINE_PATHS;
    if !fits {
      debug!(paths = diff.paths.len(), "the baseline is far ahead of the base: its uses are not searched");
    }
    fits
  });
  if let Some(diff) = baseline_diff {
    for (path, (ours, theirs)) in &diff.paths {
      if built
        .iter()
        .any(|branch| branch.searches.iter().any(|search| search.pattern.is_some() && search.pattern_for(path).is_some()))
      {
        ours.iter().chain(theirs).for_each(|blob| want(blob.clone(), &mut names));
      }
    }
  }
  for name in &packages_needed {
    want(name.clone(), &mut names);
  }
  let texts = read_texts(git, repository_path, &names, MAX_BLOB_BYTES)?;
  let text = |name: &str| index_of.get(name).and_then(|index| texts[*index].as_deref());
  // which of the searched names each text has, scanned once however many branches have the blob
  let text_words: Vec<OnceCell<Vec<WordId>>> = vec![OnceCell::new(); texts.len()];
  let words_of_text = |name: &str| -> &[WordId] {
    index_of
      .get(name)
      .and_then(|index| texts[*index].as_deref().map(|text| text_words[*index].get_or_init(|| words.in_text(text))))
      .map_or_default(Vec::as_slice)
  };
  let line_places = |diff: &TreeDiff| {
    let mut places = Places::default();
    for (place, (ours, _)) in diff.paths.values().enumerate() {
      places.add(place, ours.as_deref().map_or_default(words_of_text));
    }
    places
  };
  let syntax = |name: &str, path: &str| input.syntax.and_then(|memo| memo.summary(name, path, text(name)?));
  // the uses of both sides of a path, by the syntax trees when both can be read (one method for both: a side the parser
  // can't read keeps the lines on both); `true` when the trees filtered them
  let uses_of = |search: &Search, path: &str, ours: &str, theirs: Option<&str>| -> Option<SidesUses<'_>> {
    let ours_text = text(ours)?;
    let theirs_text = theirs.and_then(text).unwrap_or_default();
    let (uses, their_uses) = (search.uses(path, ours_text), search.uses(path, theirs_text));
    if uses.is_empty() {
      return Some((uses, their_uses, false));
    }
    let Some(ours_syntax) = syntax(ours, path) else {
      return Some((uses, their_uses, false));
    };
    let theirs_syntax = match theirs {
      Some(theirs) => match syntax(theirs, path) {
        Some(summary) => Some(summary),
        None => return Some((uses, their_uses, false)),
      },
      None => None,
    };
    let their_uses = theirs_syntax.map_or_else(Vec::new, |summary| on_syntax(their_uses, &summary, &search.name, search.receiverless));
    Some((on_syntax(uses, &ours_syntax, &search.name, search.receiverless), their_uses, true))
  };
  let package_of = |name: &str| text(name).and_then(|text| text.lines().find_map(|line| JVM_PACKAGE.captures(line).map(|c| c["name"].to_string())));

  let mut result: BTreeMap<String, Vec<DanglingReference>> = BTreeMap::new();
  let baseline_paths = baseline_diff.map(|diff| (diff.paths.iter().collect::<Vec<_>>(), line_places(diff)));
  for (branch, (_, diff)) in built.iter_mut().zip(&diffs) {
    let paths: Vec<_> = diff.paths.iter().collect();
    let places = line_places(diff);
    for search in &mut branch.searches {
      if let Some(moved) = search.moved.take()
        && let Some(old_package) = package_of(&moved.old_file)
        && moved.new_files.iter().all(|new_file| package_of(new_file).as_deref() != Some(old_package.as_str()))
      {
        search.pattern = Some(whole_word(&format!(r"{}\.{}", regex::escape(&old_package), regex::escape(&search.name))));
      }
    }
    let mut found: Vec<DanglingReference> = Vec::new();
    for search in &branch.searches {
      // still declared in its file (an overload, a change in place, a later commit), or the file is the old one; a
      // `use` or an import alias that binds the name keeps it too
      let in_branch = format!("{}:{}", branch.head, search.file);
      let redeclared = text(&in_branch).is_some_and(|content| {
        content
          .lines()
          .any(|line| declaration_of(search.language, line).is_some_and(|declaration| declaration.name == search.name))
      }) || syntax(&in_branch, &search.file).is_some_and(|summary| summary.declares(&search.name));
      if redeclared {
        continue;
      }
      let declared_in = DeclaredIn {
        file: search.file.clone(),
        line: text(&format!("{}^:{}", search.removed_by, search.file))
          .and_then(|content| {
            content
              .lines()
              .position(|line| declaration_of(search.language, line).is_some_and(|declaration| declaration.name == search.name))
          })
          .and_then(|index| u32::try_from(index + 1).ok()),
      };
      let word = words.id(&search.name);
      for (path, (ours, theirs)) in places.of([word]).into_iter().map(|place| paths[place]) {
        let Some((uses, their_uses, by_syntax)) = ours.as_deref().and_then(|ours| uses_of(search, path, ours, theirs.as_deref())) else {
          continue;
        };
        if uses.len() <= their_uses.len() {
          continue;
        }
        let their_lines: HashSet<&str> = their_uses.iter().map(|(_, line)| line.trim()).collect();
        let (line, _) = uses.iter().find(|(_, line)| !their_lines.contains(line.trim())).unwrap_or(&uses[0]);
        // the oldest commit outside the virtual tree whose patch removes the use
        let reached = ours.as_deref().and_then(text).map_or(Reached::Anywhere, |ours| search.reached(path, ours));
        let fixed_by = input.commits.iter().filter(|id| !branch.members.contains(id.as_str())).find_map(|id| {
          let file = input.lines.get(id)?.iter().find(|file| file.path == *path)?;
          (search.count_in(path, &file.removed, &reached) > search.count_in(path, &file.added, &reached)).then_some((id, file))
        });
        let mutual = fixed_by.is_some_and(|(_, file)| {
          file.added.iter().any(|line| {
            branch
              .declared
              .iter()
              .any(|name| line.contains(name.as_str()) && whole_word(&regex::escape(name)).is_match(line))
          })
        });
        found.push(DanglingReference {
          kind: DanglingKind::Removed,
          identifier: search.name.clone(),
          file: path.clone(),
          line: u32::try_from(line + 1).unwrap_or(u32::MAX),
          removed_by: search.removed_by.clone(),
          fixed_by: fixed_by.map(|(id, _)| id.clone()),
          on_baseline: false,
          possible: false,
          mutual,
          by_syntax,
          declared_in: declared_in.clone(),
        });
      }
      if let Some((paths, places)) = &baseline_paths {
        for (path, (tip, base)) in places.of([word]).into_iter().map(|place| paths[place]) {
          let Some((uses, base_uses, by_syntax)) = tip.as_deref().and_then(|tip| uses_of(search, path, tip, base.as_deref())) else {
            continue;
          };
          if uses.len() <= base_uses.len() || found.iter().any(|known| known.file == *path && known.identifier == search.name) {
            continue;
          }
          found.push(DanglingReference {
            kind: DanglingKind::Removed,
            identifier: search.name.clone(),
            file: path.clone(),
            line: u32::try_from(uses[0].0 + 1).unwrap_or(u32::MAX),
            removed_by: search.removed_by.clone(),
            fixed_by: None,
            on_baseline: true,
            possible: false,
            mutual: false,
            by_syntax,
            declared_in: declared_in.clone(),
          });
        }
      }
    }
    if let Some(facts) = input.declarations {
      let mut places = Places::default();
      for (place, (ours, _)) in diff.paths.values().enumerate() {
        if let Some(blob) = ours.as_deref() {
          places.add(place, summary_words.get(blob).map_or_else(|| words_of_text(blob), Vec::as_slice));
        }
      }
      let context = TreeSearch {
        words: &words,
        paths: &paths,
        places: &places,
        written: RefCell::default(),
        facts,
        input,
        branch_head: branch.head,
        members: &branch.members,
        declared: &branch.declared,
        diff,
        text: &text,
        syntax: &syntax,
      };
      for search in &branch.declarations {
        for reference in context.references(search) {
          // the line search found it already: a static member by its qualified name
          if !found.iter().any(|known| known.file == reference.file && known.identifier == reference.identifier) {
            found.push(reference);
          }
        }
      }
    }
    if !found.is_empty() {
      found.sort_by(|a, b| (&a.file, a.line, &a.identifier).cmp(&(&b.file, b.line, &b.identifier)));
      result.insert(branch.name.to_string(), found);
    }
  }
  Ok(result)
}

/// The crate of the Rust item a commit removed from `file` (`rust_crate_of`), named by its manifest, else by its
/// directory, as Bazel names a crate by its target
fn rust_scope<'a>(symbols: &'a SymbolInput, file: &str, crate_only: bool) -> Option<RustScope<'a>> {
  let home = rust_crate_of(symbols, file)?;
  let crate_name = match symbols.crates.get(home) {
    Some(name) => name.clone(),
    None => home.rsplit('/').next().unwrap_or(home).replace('-', "_"),
  };
  // a virtual manifest of the workspace root names no crate
  if crate_name.is_empty() {
    return None;
  }
  Some(RustScope {
    symbols,
    use_of_crate: Regex::new(&format!(r"\buse\s+(?:::\s*)?{}\s*::(?P<tree>[^;]*);", regex::escape(&crate_name))).expect("an escaped name is a valid regex"),
    home: home.to_string(),
    crate_name,
    crate_only,
  })
}

/// The crate directory of the Rust file `path`: of its manifest, when the commits read the directories above it
/// (`ModuleRoots::read`), else the directory above its `src`, the layout of a crate Bazel builds without a manifest;
/// `None` for a file outside a `src` of no known crate
fn rust_crate_of<'a>(symbols: &'a SymbolInput, path: &'a str) -> Option<&'a str> {
  symbols.roots.read_crate_of(path).or_else(|| {
    if path.starts_with("src/") {
      Some("")
    } else {
      path.rfind("/src/").map(|end| &path[..end])
    }
  })
}

/// The `cat-file` name of the branch's version of `file`: its blob where the branch's tree differs from HEAD's there,
/// else HEAD's, the blob the newest commit that changes the file leaves, whose summary the commits have; else
/// `<head>:<file>`
fn branch_file(facts: DeclarationFacts<'_>, diff: &TreeDiff, head: &str, file: &str) -> String {
  let blob = match diff.paths.get(file) {
    Some((ours, _)) => ours.clone(),
    None => facts
      .diffs
      .iter()
      .rev()
      .flat_map(|diff| &diff.files)
      .find(|change| change.path == file)
      .and_then(|change| change.new_blob.clone()),
  };
  blob.unwrap_or_else(|| format!("{head}:{file}"))
}

/// What the searches by the declarations of one branch read (`declaration_checks`)
struct TreeSearch<'p, 's, 'a> {
  words: &'p WordIndex,
  /// The paths of `diff`, in their order
  paths: &'p [(&'s String, &'s SideBlobs)],
  /// Which of `paths` have each name: by the summary of the commits, else by the text
  places: &'p Places,
  /// `written_lines` of each path a search asked for: many searches find uses in one file
  written: RefCell<HashMap<&'s str, Option<Rc<HashSet<u32>>>>>,
  facts: DeclarationFacts<'a>,
  input: &'s DanglingInput<'a>,
  branch_head: &'s str,
  /// The commits in its virtual tree
  members: &'s HashSet<&'a str>,
  /// The names its commits and its ancestors' declare, for `mutual`
  declared: &'s HashSet<String>,
  diff: &'s TreeDiff,
  /// The text of a `cat-file` name
  text: &'s dyn Fn(&str) -> Option<&'s str>,
  /// The summary of a `cat-file` name, the blob of a path
  syntax: &'s dyn Fn(&str, &str) -> Option<Arc<FileSummary>>,
}

impl<'s> TreeSearch<'_, 's, '_> {
  /// The dangling references of `search` in the paths where the branch's tree differs from HEAD's
  fn references(&self, search: &DeclarationSearch<'_>) -> Vec<DanglingReference> {
    let symbols = self.facts.input;
    let Some(current) = self.summary(&branch_file(self.facts, self.diff, self.branch_head, search.file), search.file) else {
      return Vec::new();
    };
    let Some(form) = search.in_tree(symbols, search.file, &current) else {
      return Vec::new();
    };
    let words = search.words();
    let mut found = Vec::new();
    // a duplicate: the declarations of its key in the paths where the trees differ, and in its own file
    let mut declared = if self.diff.paths.contains_key(search.file) {
      0
    } else {
      search.uses(symbols, &form, search.file, &current).len()
    };
    for (path, (ours, theirs)) in self.places.of(words.iter().map(|word| self.words.id(word))).into_iter().map(|place| self.paths[place]) {
      let Some(ours) = ours.as_deref().filter(|_| search.searches(symbols, path)) else {
        continue;
      };
      let Some(ours_text) = (self.text)(ours) else { continue };
      let Some(ours_summary) = self.summary(ours, path) else { continue };
      // both sides by the trees, or the path is not judged
      let theirs_summary = match theirs.as_deref() {
        Some(theirs) => match self.summary(theirs, path) {
          Some(summary) => Some(summary),
          None => continue,
        },
        None => None,
      };
      let mut uses = search.uses(symbols, &form, path, &ours_summary);
      if search.kind == DanglingKind::Changed {
        // a use the branch's own commits wrote is written against the form they gave the declaration: by the lines of
        // their hunks, where they lead from the base to the branch's blob, else by the text of their added lines
        if let Some(written) = self.written_in(path, ours) {
          uses.retain(|(line, _)| !written.contains(line));
        } else {
          let written: HashSet<&str> = self.written_by_branch(path);
          let lines: Vec<&str> = ours_text.lines().collect();
          uses.retain(|(line, _)| !lines.get(*line as usize - 1).is_some_and(|text| written.contains(text.trim())));
        }
      }
      declared += uses.len();
      let their_uses = theirs_summary.as_ref().map_or_else(Vec::new, |summary| search.uses(symbols, &form, path, summary));
      // the file of an added declaration has a second one only when it declares the key twice
      if uses.len() <= their_uses.len() || (search.kind == DanglingKind::Duplicate && path == search.file && uses.len() < 2) {
        continue;
      }
      let their_lines: HashSet<&str> = theirs.as_deref().and_then(|theirs| (self.text)(theirs)).map_or_default(|text| {
        let lines: Vec<&str> = text.lines().collect();
        their_uses.iter().filter_map(|(line, _)| lines.get(*line as usize - 1)).map(|line| line.trim()).collect()
      });
      let ours_lines: Vec<&str> = ours_text.lines().collect();
      let (line, _) = uses
        .iter()
        .copied()
        .find(|(line, _)| ours_lines.get(*line as usize - 1).is_none_or(|text| !their_lines.contains(text.trim())))
        .unwrap_or(uses[0]);
      // proven only by more uses the summary tells break than HEAD has
      let breaking = |uses: &[(u32, Fit)]| uses.iter().filter(|(_, fit)| *fit == Fit::Breaks).count();
      let possible = breaking(&uses) <= breaking(&their_uses);
      let (fixed_by, needs_branch) = self.fixed_by(search, &form, path);
      let mutual = needs_branch
        || fixed_by.is_some_and(|id| {
          self.input.lines.get(id).into_iter().flatten().filter(|file| file.path == *path).any(|file| {
            file.added.iter().any(|line| {
              self
                .declared
                .iter()
                .any(|name| line.contains(name.as_str()) && whole_word(&regex::escape(name)).is_match(line))
            })
          })
        });
      found.push(DanglingReference {
        kind: search.kind,
        identifier: search.name.to_string(),
        file: path.clone(),
        line,
        removed_by: search.commit.to_string(),
        fixed_by: fixed_by.map(str::to_string),
        on_baseline: false,
        possible,
        mutual,
        by_syntax: true,
        declared_in: DeclaredIn {
          file: search.file.to_string(),
          line: search.declared_line(),
        },
      });
    }
    if search.kind == DanglingKind::Duplicate && declared < 2 {
      found.clear();
    }
    found
  }

  /// The summary of the blob `id` of `path`: the one of a commit's file when a commit has the blob, which the object
  /// cache holds, else parsed in the session (`SyntaxMemo`)
  fn summary(&self, id: &str, path: &str) -> Option<Arc<FileSummary>> {
    match self.facts.input.summaries.get(id) {
      Some(summary) => Some(Arc::clone(summary)).filter(|summary| !summary.is_degraded() && !summary.truncated),
      None => (self.syntax)(id, path),
    }
  }

  /// `written_lines` of `ours`, the branch's blob of `path`, computed once
  fn written_in(&self, path: &'s str, ours: &str) -> Option<Rc<HashSet<u32>>> {
    self.written.borrow_mut().entry(path).or_insert_with(|| self.written_lines(path, ours).map(Rc::new)).clone()
  }

  /// The lines of `ours`, the branch's blob of `path`, that its commits wrote: their added lines, followed through the
  /// hunks of the later ones. `None` where the hunks don't lead from the base to `ours`: a commit of the branch whose
  /// old blob of the path is not the one before it in the branch's tree (another commit, outside, came between)
  fn written_lines(&self, path: &str, ours: &str) -> Option<HashSet<u32>> {
    let changes = self.facts.diffs.iter().flat_map(|diff| diff.files.iter().map(move |change| (diff, change)));
    // the base's blob, before the first commit of the range that changes the path
    let mut blob = changes
      .clone()
      .find(|(_, change)| change.path == path || change.old_path.as_deref() == Some(path))?
      .1
      .old_blob
      .clone();
    let mut written: HashSet<u32> = HashSet::new();
    for (_, change) in changes.filter(|(diff, change)| self.members.contains(diff.id.as_str()) && change.path == path) {
      if change.old_blob != blob || change.old_path.as_deref().is_some_and(|old| old != path) {
        return None;
      }
      written = written
        .into_iter()
        .filter_map(|line| {
          let mut shift: i64 = 0;
          for hunk in &change.hunks {
            let end = hunk.old_start + hunk.old_lines;
            if hunk.old_lines > 0 && (hunk.old_start..end).contains(&line) {
              return None;
            }
            let before = if hunk.old_lines == 0 { hunk.old_start < line } else { end <= line };
            if before {
              shift += i64::from(hunk.new_lines) - i64::from(hunk.old_lines);
            }
          }
          u32::try_from(i64::from(line) + shift).ok()
        })
        .collect();
      written.extend(change.hunks.iter().flat_map(|hunk| hunk.new_start..hunk.new_start + hunk.new_lines));
      blob.clone_from(&change.new_blob);
    }
    (blob.as_deref() == Some(ours)).then_some(written)
  }

  /// The trimmed lines the commits of the branch's tree add to `path`
  fn written_by_branch(&self, path: &str) -> HashSet<&str> {
    self
      .members
      .iter()
      .filter_map(|id| self.input.lines.get(*id))
      .flatten()
      .filter(|file| file.path == path)
      .flat_map(|file| file.added.iter().map(|line| line.trim()))
      .collect()
  }

  /// The oldest commit outside the branch's tree whose change of `path` removes uses the search counts, and whether
  /// that change uses what only the branch's form of the declaration takes
  fn fixed_by(&self, search: &DeclarationSearch<'_>, form: &TreeForm<'_>, path: &str) -> (Option<&str>, bool) {
    let symbols = self.facts.input;
    let summary_of = |blob: Option<&String>| blob.and_then(|blob| symbols.summaries.get(blob)).filter(|summary| !summary.is_degraded());
    for diff in self.facts.diffs.iter().filter(|diff| !self.members.contains(diff.id.as_str())) {
      for change in &diff.files {
        let old_path = change.old_path.as_deref().unwrap_or(&change.path);
        if old_path != path {
          continue;
        }
        let Some(before) = summary_of(change.old_blob.as_ref()) else { continue };
        let after = summary_of(change.new_blob.as_ref()).map(|summary| (change.path.as_str(), summary.as_ref()));
        if search.removes_use(symbols, form, (old_path, before), after) {
          let needs = after.is_some_and(|after| search.needs_new_form(symbols, form, Some((old_path, before)), after));
          return (Some(diff.id.as_str()), needs);
        }
      }
    }
    (None, false)
  }
}

/// One `diff-tree --stdin -r -z --raw` for `pairs` of commits `(the side with the uses, the other side)`
fn diff_trees(git: &GitCommandExecutor, repository_path: &str, pairs: &[(String, String)]) -> Result<Vec<(String, TreeDiff)>> {
  let input = pairs.iter().fold(String::new(), |mut input, (ours, theirs)| {
    // `<commit> <parent>`: the diff from the parent to the commit
    input.push_str(ours);
    input.push(' ');
    input.push_str(theirs);
    input.push('\n');
    input
  });
  // full blob ids: `diff-tree` abbreviates only when asked, and `--abbrev=40` would cut a SHA-256 id
  let output = git
    .cmd(&["diff-tree", "--stdin", "-r", "-z", "--raw", "--no-renames"], repository_path)
    .stdin(input.as_bytes())
    .bytes()?;
  let output = String::from_utf8_lossy(&output);
  let mut diffs: HashMap<String, TreeDiff> = HashMap::new();
  let mut fields = output.split('\0');
  let mut current: Option<String> = None;
  while let Some(field) = fields.next() {
    if field.is_empty() {
      continue;
    }
    if let Some(raw) = field.strip_prefix(':') {
      // `:<old mode> <new mode> <old blob> <new blob> <status>`, then the path
      let path = fields.next().ok_or_else(|| anyhow!("diff-tree output ends after {field:?}"))?;
      let parts: Vec<&str> = raw.split(' ').collect();
      let [_, _, theirs, ours, _] = parts.as_slice() else {
        return Err(anyhow!("Unexpected diff-tree line {field:?}"));
      };
      let blob = |id: &str| (!id.bytes().all(|byte| byte == b'0')).then(|| id.to_string());
      let commit = current.clone().ok_or_else(|| anyhow!("diff-tree line before its commit: {field:?}"))?;
      diffs
        .entry(commit)
        .or_insert_with(|| TreeDiff { paths: BTreeMap::new() })
        .paths
        .insert(path.to_string(), (blob(ours), blob(theirs)));
    } else {
      current = Some(field.trim().to_string());
    }
  }
  Ok(
    pairs
      .iter()
      .map(|(ours, _)| (ours.clone(), diffs.remove(ours).unwrap_or(TreeDiff { paths: BTreeMap::new() })))
      .collect(),
  )
}

#[cfg(test)]
#[path = "dangling_references_test.rs"]
mod dangling_references_test;
