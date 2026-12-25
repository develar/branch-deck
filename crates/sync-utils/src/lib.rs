//! The small utilities every crate of Branch Deck may use, with no git process and no remote service:
//! - the files: `agent_files` (the files of an install in a directory of its own, with their marker), `agent_skills` (the user skill directories of the agents), `atomic_file` (a file other processes read at
//!   any time), `private_file` (0600 in the app data directory), `secret_store` (the tokens of the sign-ins), `fs_retry`
//!   (the removals and renames Windows refuses for a while), `paths` (as the shell and git take them), `dir_watch` (the
//!   watch of a directory, a hint with a look of its own)
//! - the processes that are not git: `child_process`, `known_tools` (where each is looked for), `process_scan` (the
//!   processes inside a directory, the CPU of a process and of its reaped children), `host_cpu` (the busy cores of the
//!   whole host), `open_files` (the open-files limit every child inherits)
//! - the grammars of a commit: `commit_subject`, `commit_body` (its Markdown: `markdown_table`, `markdown_inline`,
//!   `markdown_comments`), `code_spans` (the code in a line of prose), `issue_pattern`
//! - an operation: `operation_id` (its ULID), `operation_tally` (what it cost), `clock` (the clock of its timers),
//!   `span` (the span of its caller on another thread), `single_flight` (one read for every caller of the same key),
//!   `page_writes` (the order of the writes of the pages, which a writer applies only newest first)
//! - the values as a setting or a service writes them: `cores` (a count of CPU cores in tenths), `git_bool`, `host_ref_name`, `list_cut`, `size`, `timestamp`

pub mod agent_files;
pub mod agent_skills;
pub mod atomic_file;
pub mod child_process;
pub mod clock;
pub mod code_spans;
pub mod commit_body;
pub mod commit_subject;
pub mod cores;
pub mod dir_watch;
pub mod fs_retry;
pub mod git_bool;
pub mod host_cpu;
pub mod host_ref_name;
pub mod http_error;
pub mod issue_pattern;
pub mod known_tools;
pub mod list_cut;
mod markdown_comments;
mod markdown_inline;
mod markdown_table;
pub mod open_files;
pub mod operation_id;
pub mod operation_tally;
pub mod page_writes;
pub mod paths;
pub mod private_file;
pub mod process_scan;
pub mod process_tree;
pub mod secret_store;
pub mod single_flight;
pub mod size;
pub mod span;
pub mod timestamp;

#[cfg(test)]
mod agent_files_test;
#[cfg(test)]
mod agent_skills_test;
#[cfg(test)]
mod atomic_file_test;
#[cfg(test)]
mod child_process_test;
#[cfg(test)]
mod clock_test;
#[cfg(test)]
mod code_spans_test;
#[cfg(test)]
mod dir_watch_test;
#[cfg(test)]
mod fs_retry_test;
#[cfg(test)]
mod host_ref_name_test;
#[cfg(test)]
mod http_error_test;
#[cfg(test)]
mod list_cut_test;
#[cfg(test)]
mod operation_id_test;
#[cfg(test)]
mod operation_tally_test;
#[cfg(test)]
mod page_writes_test;
#[cfg(test)]
mod paths_test;
#[cfg(test)]
mod private_file_test;
#[cfg(test)]
mod secret_store_test;
#[cfg(test)]
mod single_flight_test;
#[cfg(test)]
mod size_test;
