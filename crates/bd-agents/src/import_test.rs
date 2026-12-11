use crate::agents_command::{AgentsAnswer, ImportOutput, WaitOutput};
use crate::records::{RunKind, read_agent, runs};
use crate::test_support::{Fixture, Reaped};
use pretty_assertions::assert_eq;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// A directory of the scripts in `fixture` with the files of `name`: its session, a transcript whose init record
/// names the checkout, and its log
fn scripts(fixture: &Fixture, name: &str, session: &str, log: &str) -> PathBuf {
  let dir = fixture.root().join("scripts");
  std::fs::create_dir_all(&dir).unwrap();
  std::fs::write(dir.join(format!("{name}.session")), format!("{session}\n")).unwrap();
  let init = serde_json::json!({"type": "system", "subtype": "init", "cwd": fixture.checkout, "session_id": session});
  std::fs::write(dir.join(format!("{name}.jsonl")), format!("{init}\n")).unwrap();
  std::fs::write(dir.join(format!("{name}.log")), log).unwrap();
  dir
}

/// The session id `sid-<label>-<the temporary directory of fixture>`: the import and the supervisor look for the claude
/// of a session among all processes of the machine, so each fixture has session ids of its own
fn session(fixture: &Fixture, label: &str) -> String {
  format!("sid-{label}-{}", fixture.root().file_name().unwrap().to_string_lossy().trim_start_matches('.'))
}

fn import(fixture: &Fixture, dir: &Path, extra: &[&str]) -> ImportOutput {
  let from = dir.display().to_string();
  let fake = format!("FAKE_CLAUDE={}", fixture.fake("w1").ctl.display());
  let mut args = vec!["import", "--from", &from, "--env", &fake];
  args.extend_from_slice(extra);
  match fixture.run(&args).unwrap() {
    AgentsAnswer::Import(output) => output,
    answer => panic!("{answer:?}"),
  }
}

/// Every file of `dir` with its text
fn files(dir: &Path) -> Vec<(String, String)> {
  let mut files: Vec<(String, String)> = std::fs::read_dir(dir)
    .unwrap()
    .map(|entry| entry.unwrap().path())
    .map(|path| (path.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&path).unwrap()))
    .collect();
  files.sort();
  files
}

#[test_log::test]
fn the_import_adopts_an_idle_agent_with_its_generations_and_changes_nothing_of_the_scripts() {
  let fixture = Fixture::new();
  let log = "=== 2026-12-10T17:19:27Z start w1 effort=high prompt=/p/w1.brief.md\n=== 2026-12-10T17:57:12Z end w1\n\
             === 2026-12-11T05:37:52Z start w1 effort=medium model=claude-x prompt=/p/w1.resume.md\n=== 2026-12-11T06:27:18Z end w1\n";
  let (now, old) = (session(&fixture, "now"), session(&fixture, "old"));
  let dir = scripts(&fixture, "w1", &now, log);
  std::fs::write(dir.join("w1.gen1.session"), format!("{old}\n")).unwrap();
  std::fs::write(dir.join("w1.gen1.jsonl"), "").unwrap();
  std::fs::write(dir.join("w1.handoff.md"), "the handoff").unwrap();
  let before = files(&dir);

  let output = import(&fixture, &dir, &[]);
  assert_eq!(files(&dir), before, "nothing of the scripts changed");
  let imported = &output.imported[0];
  assert_eq!(
    (imported.name.as_str(), imported.generation, imported.session_id.as_str(), imported.running),
    ("w1", 2, now.as_str(), false)
  );
  let agent = read_agent(&fixture.agents.agent("w1")).unwrap().unwrap();
  assert_eq!(
    (agent.checkout.as_path(), agent.effort.as_str(), agent.model.as_deref()),
    (fixture.checkout.as_path(), "medium", Some("claude-x"))
  );
  let generations: Vec<(u32, &str, &Path)> = agent
    .generations
    .iter()
    .map(|generation| (generation.n, generation.session_id.as_str(), generation.transcript.as_path()))
    .collect();
  assert_eq!(
    generations,
    [(1, old.as_str(), dir.join("w1.gen1.jsonl").as_path()), (2, now.as_str(), dir.join("w1.jsonl").as_path())]
  );
  assert_eq!(agent.generations[0].handoff.as_deref(), Some(dir.join("w1.handoff.md").as_path()));
  assert_eq!(agent.imported_from.as_deref(), Some(dir.as_path()));
  assert!(AgentsAnswer::Import(output).text().starts_with(&format!("imported w1: generation 2, session {now}, in ")));

  fixture.queue_and_run("w1", "next");
  let fake = fixture.fake("w1");
  assert_eq!(fake.args(1)[..3], ["-p", "--resume", now.as_str()].map(str::to_string));
  assert_eq!(fake.cwd(1), fixture.checkout);
  assert!(
    std::fs::read_to_string(dir.join("w1.jsonl")).unwrap().contains("done 1: next"),
    "the run appends to the transcript of the script"
  );

  let again = import(&fixture, &dir, &["w1", "w1.gen1"]);
  let skipped: Vec<(&str, &str)> = again.skipped.iter().map(|agent| (agent.name.as_str(), agent.reason.as_str())).collect();
  assert_eq!(
    (again.imported.len(), skipped),
    (0, vec![("w1", "imported before"), ("w1.gen1", "an earlier generation of an agent, imported with it")])
  );
}

#[test_log::test]
fn a_run_in_flight_is_adopted_and_ends_when_the_log_of_its_script_says_so() {
  let fixture = Fixture::new();
  let log = "=== 2026-12-11T06:45:41Z start w1 effort=high model=default prompt=/p/w1.resume6.md\n";
  let now = session(&fixture, "now");
  let dir = scripts(&fixture, "w1", &now, log);
  // the claude that the script started: run 1 of the fake, held, its output the transcript of the script
  let fake = fixture.fake("w1");
  let held = fake.hold(1);
  let transcript = std::fs::OpenOptions::new().append(true).open(dir.join("w1.jsonl")).unwrap();
  let mut script_claude = sync_utils::child_process::windowless_command(fixture.root().join("bin/claude"));
  script_claude
    .args(["-p", "--resume", &now, "the task of the script"])
    .env("FAKE_CLAUDE", &fake.ctl)
    .current_dir(&fixture.checkout)
    .stdin(Stdio::null())
    .stdout(transcript);
  let mut child = Reaped(script_claude.spawn().unwrap());
  held.reached();

  let output = import(&fixture, &dir, &[]);
  assert!(output.imported[0].running);
  let adopted = runs(&fixture.agents.agent("w1")).unwrap().remove(0);
  assert_eq!(
    (adopted.run, adopted.kind, adopted.pid, adopted.end.is_none()),
    (1, RunKind::Adopted, Some(child.id()), true)
  );
  let wait = |args: &[&str]| -> WaitOutput {
    match fixture.run(args).unwrap() {
      AgentsAnswer::Wait(output) => output,
      answer => panic!("{answer:?}"),
    }
  };
  assert!(wait(&["wait", "--cursor", "lead", "--timeout", "0s"]).timed_out, "the adopted run goes on");
  let prompt = fixture.file("queued.md", "queued meanwhile").display().to_string();
  fixture.run(&["resume", "w1", "--prompt", &prompt]).unwrap();

  held.release();
  child.wait().unwrap();
  writeln!(
    std::fs::OpenOptions::new().append(true).open(dir.join("w1.log")).unwrap(),
    "=== 2026-12-11T07:00:00Z end w1"
  )
  .unwrap();
  let waited = wait(&["wait", "w1", "--cursor", "lead", "--timeout", "120s"]);
  let end = &waited.ended[0];
  assert_eq!((end.name.as_str(), end.run.run, end.run.exit_code), ("w1", 1, Some(0)));
  assert_eq!(end.run.result.as_deref(), Some("done 1: the task of the script\nsecond line"));
  fixture.threads.join();
  assert_eq!(fake.args(2)[..3], ["-p", "--resume", now.as_str()].map(str::to_string), "the queued prompt ran after it");
}

#[test]
fn the_exit_of_a_script_run_is_its_claude_exit_line() {
  assert_eq!(crate::import::end_of("claude exit 143\n=== 2026-12-11T07:00:00Z end w1\n", "w1"), Some(143));
  assert_eq!(crate::import::end_of("=== 2026-12-11T07:00:00Z end w1\n", "w1"), Some(0));
  assert_eq!(crate::import::end_of("=== 2026-12-11T07:00:00Z end w10\n", "w1"), None);
}

#[test_log::test]
fn an_agent_in_the_rotation_of_its_script_is_skipped_until_its_next_run_started() {
  let fixture = Fixture::new();
  let log = "=== 2026-12-11T05:53:30Z start w1 effort=high prompt=/p/w1.resume1.md\n=== 2026-12-11T07:01:43Z end w1\n\
             === 2026-12-11T07:19:57Z rotate w1 ctx=459850 gen=1: handoff first\n";
  let dir = scripts(&fixture, "w1", &session(&fixture, "old"), log);
  let output = import(&fixture, &dir, &[]);
  assert_eq!(output.imported.len(), 0);
  assert!(output.skipped[0].reason.starts_with("rotating: "), "{:?}", output.skipped);
  assert!(read_agent(&fixture.agents.agent("w1")).unwrap().is_none(), "nothing imported");

  // the script moved the files of generation 1 aside and its next run ended
  std::fs::rename(dir.join("w1.session"), dir.join("w1.gen1.session")).unwrap();
  std::fs::rename(dir.join("w1.jsonl"), dir.join("w1.gen1.jsonl")).unwrap();
  let dir = scripts(
    &fixture,
    "w1",
    &session(&fixture, "new"),
    &format!("{log}=== 2026-12-11T07:20:30Z start w1 effort=high prompt=/p/w1.resume2.md\n=== 2026-12-11T08:25:13Z end w1\n"),
  );
  let output = import(&fixture, &dir, &[]);
  assert_eq!(
    (output.imported[0].generation, output.imported[0].session_id.as_str()),
    (2, session(&fixture, "new").as_str())
  );
}

#[test_log::test]
fn a_run_whose_script_died_is_closed_as_lost_and_the_agent_imported_idle() {
  let fixture = Fixture::new();
  let started = sync_utils::timestamp::format_utc_timestamp(u32::try_from(crate::records::now()).unwrap());
  let died = session(&fixture, "died");
  let dir = scripts(&fixture, "w1", &died, &format!("=== {started} start w1 effort=high prompt=/p/w1.resume6.md\n"));
  let output = import(&fixture, &dir, &[]);
  assert_eq!(
    (output.imported.len(), output.skipped[0].reason.as_str()),
    (0, "its run is starting: import it again in a moment"),
    "a script starts its claude after its start line"
  );

  // a start line of yesterday without an end line, and no claude of the session: the script died
  std::fs::write(dir.join("w1.log"), "=== 2026-12-10T06:45:41Z start w1 effort=high model=default prompt=/p/w1.resume6.md\n").unwrap();
  let output = import(&fixture, &dir, &[]);
  let imported = output.imported.first().unwrap_or_else(|| panic!("{output:?}"));
  assert_eq!((imported.running, imported.lost), (false, true));
  assert!(AgentsAnswer::Import(output).text().contains("closed as lost"));
  let dir_of = fixture.agents.agent("w1");
  let records = runs(&dir_of).unwrap();
  assert_eq!(
    (records.len(), records[0].kind, records[0].end.as_ref().map(|end| end.lost)),
    (1, RunKind::Adopted, Some(true))
  );
  let AgentsAnswer::List(list) = fixture.run(&["list"]).unwrap() else { panic!() };
  assert_eq!(list.agents[0].state, crate::agents_command::AgentState::Idle);

  fixture.queue_and_run("w1", "next");
  assert_eq!(fixture.fake("w1").args(1)[..3], ["-p", "--resume", died.as_str()].map(str::to_string), "a resume runs");
}

#[test_log::test]
fn an_agent_with_a_waiting_run_after_script_is_skipped() {
  let fixture = Fixture::new();
  // a name of its own: the processes are those of the machine, which the imports of the other tests read too
  let dir = scripts(&fixture, "waiter1", &session(&fixture, "waits"), "=== 2026-12-11T06:27:18Z end waiter1\n");
  let fifo = fixture.root().join("never.fifo");
  assert!(sync_utils::child_process::windowless_command("mkfifo").arg(&fifo).status().unwrap().success());
  // a builtin read that blocks on the FIFO, so the shell has no child to leave behind
  let mut waiter = sync_utils::child_process::windowless_command("bash")
    .args(["-c", "read -r _ < \"$2\"", "/p/run-after.sh", "waiter1"])
    .arg(&fifo)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .spawn()
    .unwrap();
  let output = import(&fixture, &dir, &["waiter1"]);
  waiter.kill().unwrap();
  waiter.wait().unwrap();
  assert_eq!(output.imported.len(), 0);
  assert!(output.skipped[0].reason.starts_with("a run-after.sh of it waits (pid "), "{:?}", output.skipped);
}
