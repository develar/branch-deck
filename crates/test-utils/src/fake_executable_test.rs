use crate::fake_executable::{fake_executable, shell_path, wait_for_file};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// What the fakes of the tests are given: an empty argument (`--tools ""`), JSON (`--json-schema`), text with quotes,
/// a backtick and a `$` (`--system-prompt`), Windows paths, and what a shell would glob or split
const ARGUMENTS: [&str; 8] = [
  "",
  "two words",
  r#"{"type":"object","required":["names"],"properties":{"names":{"type":"array"}}}"#,
  "it's `git show --format=%s%n%b` of $HOME",
  r"C:\Users\me\answer.json",
  "*.rs",
  "{a,b}",
  "line\nbreak",
];

#[test]
fn the_script_gets_the_arguments_stdin_and_environment_and_gives_its_output_and_exit_code() {
  let dir = tempfile::tempdir().unwrap();
  let fake = fake_executable(
    dir.path(),
    "tool",
    "printf '%s\\n' \"$#\" \"$@\"\ncat\necho \"$FAKE_TEST_VALUE\"\necho to-stderr >&2\nexit 7",
  );
  let mut child = Command::new(&fake)
    .args(ARGUMENTS)
    .env("FAKE_TEST_VALUE", "from the environment")
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .unwrap();
  child.stdin.take().unwrap().write_all(b"from stdin\n").unwrap();
  let output = child.wait_with_output().unwrap();

  let mut expected = format!("{}\n", ARGUMENTS.len());
  for argument in ARGUMENTS {
    expected.push_str(argument);
    expected.push('\n');
  }
  expected.push_str("from stdin\nfrom the environment\n");
  assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
  assert_eq!(String::from_utf8_lossy(&output.stderr).trim(), "to-stderr");
  assert_eq!(output.status.code(), Some(7));

  // a fake written again is the new script
  let fake = fake_executable(dir.path(), "tool", "echo second");
  let output = Command::new(&fake).output().unwrap();
  assert_eq!(String::from_utf8_lossy(&output.stdout), "second\n");
  assert!(output.status.success());
}

/// A caller that kills a hanging fake after a timeout gets the end of its output at once: no process of the fake
/// (on Windows its sh and the `sleep`) lives on with the pipe
#[test]
fn a_killed_fake_leaves_no_process_that_holds_its_output() {
  let dir = tempfile::tempdir().unwrap();
  // a process of the fake that outlived the kill would hold the output for two minutes, past the wait of a minute
  let fake = fake_executable(dir.path(), "hang", "echo started\nexec sleep 120");
  let mut child = Command::new(&fake).stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap();
  let mut stdout = child.stdout.take().unwrap();
  let mut started = [0; 8];
  stdout.read_exact(&mut started).unwrap();
  assert_eq!(&started, b"started\n");

  child.kill().unwrap();
  child.wait().unwrap();
  let (sender, receiver) = mpsc::channel();
  std::thread::spawn(move || {
    let mut rest = Vec::new();
    let _ = stdout.read_to_end(&mut rest);
    let _ = sender.send(rest);
  });
  let rest = receiver.recv_timeout(Duration::from_mins(1)).expect("a process of the killed fake still holds its stdout");
  assert_eq!(rest, b"");
}

/// A fake held by `wait_for_file` goes on once its `go` exists, and ends once the directory of `go` is gone, as a test
/// that failed before it wrote `go` removes its temporary directory: no held fake outlives its test
#[test]
fn a_held_fake_goes_on_at_its_go_and_ends_once_the_directory_of_its_go_is_gone() {
  let dir = tempfile::tempdir().unwrap();
  for let_go in [true, false] {
    let marks = tempfile::tempdir().unwrap();
    let (started, go) = (marks.path().join("started"), marks.path().join("go"));
    let body = format!(": > {}\n{}\necho went on", shell_path(&started), wait_for_file(&shell_path(&go)));
    let fake = fake_executable(dir.path(), "held", &body);
    let child = Command::new(&fake).stdout(Stdio::piped()).spawn().unwrap();
    while !started.exists() {
      std::thread::sleep(Duration::from_millis(10));
    }
    if let_go {
      std::fs::write(&go, "").unwrap();
    } else {
      drop(marks);
    }
    let output = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "went on\n", "let go: {let_go}");
  }
}
