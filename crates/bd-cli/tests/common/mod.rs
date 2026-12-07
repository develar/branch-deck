//! What the process tests of `brd` share

/// The binary under test: nextest's of the run, which it remaps for a build run elsewhere, else cargo's of the build
pub(crate) static BRD: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| std::env::var("NEXTEST_BIN_EXE_brd").unwrap_or_else(|_| env!("CARGO_BIN_EXE_brd").to_owned()));
