//! What a follow and a fetch send: a follow from an offset in the middle of a run, the bytes of the pieces of a long
//! line, and the TLS records of a fetch of many small files

use super::{ALL_PHASES, Agent, DEADLINE, TestChannel, World, wait_for};
use host_link::channel::ClientTls;
use host_link::proto::{Piece, Reply, Request, Stream};
use pretty_assertions::assert_eq;
use std::fs;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

impl Agent<'_> {
  /// Follows a run from `offset` until the line `text`, and answers each line with the offset after it
  fn lines_until(&self, run: &str, offset: u64, text: &str) -> Vec<(Stream, String, u64)> {
    let mut channel = self.ask(&Request::Follow { run: run.to_owned(), offset });
    let mut lines = Vec::new();
    loop {
      match channel.recv::<Reply>().unwrap_or_else(|error| panic!("{error}; {}", self.dump(run))) {
        Reply::Output { stream, piece, end } => {
          let line = piece.text;
          let seen = line == text;
          lines.push((stream, line, end));
          if seen {
            return lines;
          }
        }
        Reply::Heartbeat { .. } | Reply::Phases { .. } => {}
        other => panic!("{other:?} before {text}; {}", self.dump(run)),
      }
    }
  }

  /// Follows a run from `offset` to its end with the exit code 0, and answers each piece with the offset after it
  fn pieces_from(&self, run: &str, offset: u64) -> Vec<(Stream, Piece, u64)> {
    let mut channel = self.ask(&Request::Follow { run: run.to_owned(), offset });
    let mut pieces = Vec::new();
    loop {
      match channel.recv::<Reply>().unwrap_or_else(|error| panic!("{error}; {}", self.dump(run))) {
        Reply::Output { stream, piece, end } => pieces.push((stream, piece, end)),
        Reply::Heartbeat { .. } | Reply::Phases { .. } => {}
        Reply::Exit { code: 0 } => return pieces,
        other => panic!("{other:?}; {}", self.dump(run)),
      }
    }
  }
}

/// The bytes of `stream` in `pieces`: each piece, then its line end unless it is partial
fn stream_bytes(pieces: &[(Stream, Piece, u64)], stream: Stream) -> Vec<u8> {
  pieces
    .iter()
    .filter(|(of, ..)| *of == stream)
    .flat_map(|(_, piece, _)| piece.clone().into_stream_bytes().expect("the bytes of a piece"))
    .collect()
}

/// A line of 100 KiB without a line end is partial pieces of at most 64 KiB in the log, and a follow of the ended run
/// gives the bytes of each stream as the command wrote them: a carriage return, a byte that is not UTF-8, a last line
/// without a line end. A follow from the offset after the first piece goes on inside its line
#[test]
fn a_follow_of_an_ended_run_gives_the_bytes_of_each_stream() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  agent.start(world.spec("4-1", r"head -c 102400 /dev/zero | tr '\0' a; printf 'x\r\n\377\n'; printf 'no end' >&2"));
  let pieces = agent.pieces_from("4-1", 0);
  let mut stdout = vec![b'a'; 102_400];
  stdout.extend(b"x\r\n\xff\n");
  assert_eq!(stream_bytes(&pieces, Stream::Stdout), stdout, "{}", agent.dump("4-1"));
  let stderr = stream_bytes(&pieces, Stream::Stderr);
  let text = String::from_utf8_lossy(&stderr);
  assert!(
    text.contains("\nno end\nbrd-host: the command used ") && text.ends_with(" of the host\n"),
    "the lines of the agent are whole, and the last piece of the command is partial: {}",
    String::from_utf8_lossy(&stderr)
  );
  let stdout_pieces: Vec<(usize, bool, bool)> = pieces
    .iter()
    .filter(|(stream, ..)| *stream == Stream::Stdout)
    .map(|(_, piece, _)| (piece.text.len(), piece.partial, piece.base64.is_some()))
    .collect();
  // the second piece ends the line with `x\r`; the byte 0xFF is U+FFFD in the text, and itself in base64
  assert_eq!(stdout_pieces, [(64 * 1024, true, false), (102_400 - 64 * 1024 + 2, false, false), (3, false, true)]);

  let first = pieces.iter().find(|(stream, ..)| *stream == Stream::Stdout).expect("the first piece").2;
  let rest = agent.pieces_from("4-1", first);
  assert_eq!(stream_bytes(&rest, Stream::Stdout), stdout[64 * 1024..], "{}", agent.dump("4-1"));
}

/// A follow from the offset after a line in the middle of a run goes on from the next line. The steps before the
/// command have ended while it runs, a follow after the end gets the steps too, and an offset inside a line refuses
/// with `bad_request`
#[test]
fn a_follow_from_an_offset_in_the_middle_of_a_run_goes_on_from_there() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let gate = world.home.path().join("gate");
  agent.start(world.spec("3-1", &format!("echo first; echo second; {}; echo third", wait_for(&gate))));
  let seen = agent.lines_until("3-1", 0, "second");
  let after_first = seen.iter().find(|(_, text, _)| text == "first").expect("the first line").2;
  // The command goes on, so the steps before it have ended
  let Reply::Runs { runs, .. } = agent.reply(&Request::Runs { run: None }) else {
    panic!("not runs");
  };
  let names: Vec<&str> = runs[0].phases.iter().map(|phase| phase.name.as_str()).collect();
  assert_eq!(names, ALL_PHASES[..4]);
  assert_eq!(runs[0].exit, None);

  fs::write(&gate, "").expect("the gate");
  let followed = agent.follow_from("3-1", after_first);
  assert_eq!(followed.of(Stream::Stdout), ["second", "third"]);
  assert_eq!(followed.end, Reply::Exit { code: 0 }, "{}", agent.dump("3-1"));
  assert_eq!(followed.phase_names(), ALL_PHASES);

  // A follow that comes after the end gets the steps too
  let again = agent.follow("3-1");
  assert_eq!(again.of(Stream::Stdout), ["first", "second", "third"]);
  assert_eq!((again.phases, again.end), (followed.phases, Reply::Exit { code: 0 }));

  let refused = agent.reply(&Request::Follow {
    run: "3-1".to_owned(),
    offset: after_first - 1,
  });
  assert!(matches!(&refused, Reply::Refused { code, .. } if code == "bad_request"), "{refused:?}");
}

/// A TCP proxy on a loopback port to `target` that counts the TLS records from `target` to the client. A TLS 1.3
/// record has a header of 5 bytes, with the length in the last two
fn record_counter(target: SocketAddr) -> (SocketAddr, Arc<AtomicUsize>) {
  let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
  let address = listener.local_addr().expect("the address");
  let records = Arc::new(AtomicUsize::new(0));
  let counted = Arc::clone(&records);
  thread::spawn(move || {
    let (mut client, _) = listener.accept().expect("the client");
    let mut agent = TcpStream::connect(target).expect("the agent");
    let (mut to_agent, mut from_client) = (agent.try_clone().expect("a clone"), client.try_clone().expect("a clone"));
    thread::spawn(move || {
      let _ = std::io::copy(&mut from_client, &mut to_agent);
      let _ = to_agent.shutdown(Shutdown::Write);
    });
    let mut head = [0u8; 5];
    while agent.read_exact(&mut head).is_ok() {
      let mut body = vec![0u8; usize::from(u16::from_be_bytes([head[3], head[4]]))];
      if agent.read_exact(&mut body).is_err() {
        break;
      }
      counted.fetch_add(1, Ordering::SeqCst);
      if client.write_all(&head).and_then(|()| client.write_all(&body)).is_err() {
        break;
      }
    }
    let _ = client.shutdown(Shutdown::Write);
  });
  (address, records)
}

/// The files of a fetch go into the buffer of the channel, so 300 small files take a few TLS records and not three per
/// file
#[test]
fn a_fetch_of_many_small_files_takes_few_tls_records() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let script = "mkdir -p out/bt-runs && i=0 && while [ $i -lt 300 ]; do echo $i >out/bt-runs/$i.txt; i=$((i+1)); done";
  agent.start(world.spec("31-1", script));
  assert_eq!(agent.follow("31-1").end, Reply::Exit { code: 0 }, "{}", agent.dump("31-1"));

  let (proxy, records) = record_counter(agent.address);
  let tls = ClientTls::new(agent.fingerprint, &world.client).expect("the TLS setup");
  let mut channel = TestChannel::connect(proxy, &tls, DEADLINE).expect("connected");
  channel.send(&Request::hello("test")).expect("the hello");
  assert!(matches!(channel.recv::<Reply>().expect("the hello reply"), Reply::Hello { .. }));
  let before = records.load(Ordering::SeqCst);
  channel.send(&Request::Fetch { run: "31-1".to_owned() }).expect("the request");
  let mut files = 0;
  loop {
    match channel.recv::<Reply>().expect("a reply") {
      Reply::File { .. } => {
        channel.recv_stream(&mut std::io::sink()).expect("the bytes");
        files += 1;
      }
      Reply::Fetched { files: count, .. } => {
        assert_eq!(count, 300);
        break;
      }
      other => panic!("{other:?}"),
    }
  }
  assert_eq!(files, 300);
  let fetched = records.load(Ordering::SeqCst) - before;
  assert!(fetched <= 10, "the fetch took {fetched} TLS records");
}

/// A staged file larger than a read of the agent (256 KiB) and than a frame (64 KiB) comes whole: the agent sends its
/// reads as frames of at most 64 KiB, the limit of the client
#[test]
fn a_fetch_of_a_file_larger_than_a_frame_brings_it_whole() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let script = "mkdir -p out/bt-runs && head -c 600000 /dev/zero | tr '\\0' x >out/bt-runs/large.log";
  agent.start(world.spec("32-1", script));
  assert_eq!(agent.follow("32-1").end, Reply::Exit { code: 0 }, "{}", agent.dump("32-1"));

  let tls = ClientTls::new(agent.fingerprint, &world.client).expect("the TLS setup");
  let mut channel = TestChannel::connect(agent.address, &tls, DEADLINE).expect("connected");
  channel.send(&Request::hello("test")).expect("the hello");
  assert!(matches!(channel.recv::<Reply>().expect("the hello reply"), Reply::Hello { .. }));
  channel.send(&Request::Fetch { run: "32-1".to_owned() }).expect("the request");
  let mut bytes = Vec::new();
  loop {
    match channel.recv::<Reply>().expect("a reply") {
      Reply::File { .. } => {
        channel.recv_stream(&mut bytes).expect("the bytes");
      }
      Reply::Fetched { files, .. } => {
        assert_eq!(files, 1);
        break;
      }
      other => panic!("{other:?}"),
    }
  }
  assert_eq!(bytes.len(), 600_000);
  assert!(bytes.iter().all(|byte| *byte == b'x'));
}

/// The lines of the stdout of `pieces`, each with the offset after it
fn stdout_lines(pieces: &[(Stream, Piece, u64)]) -> Vec<(String, u64)> {
  pieces
    .iter()
    .filter(|(stream, _, _)| *stream == Stream::Stdout)
    .map(|(_, piece, end)| (piece.text.clone(), *end))
    .collect()
}

/// A forget cuts a log of more than 1 MiB and renames the cut log over it. A follow that opened the log before reads it
/// whole with its offsets; a follow again from an offset of that follow goes on where it was, past the cut with the same
/// offsets, and from inside the part that went at the note of the agent, which says that bytes are missing, as a follow
/// from the start does
#[test]
fn a_follow_across_the_forget_that_cuts_the_log_keeps_its_bytes_and_its_offsets() {
  let world = World::new(1, &[]);
  let hold = world.home.path().join("hold");
  let agent = world.serve_with(&[("BD_HOST_TEST_HEARTBEAT_MS", "100"), ("BD_HOST_TEST_FOLLOW_HOLD", hold.to_str().expect("a text path"))]);
  agent.start(world.spec("30-1", "seq 1 60000"));
  let whole = stdout_lines(&agent.pieces_from("30-1", 0));
  let numbers: Vec<String> = (1..=60_000).map(|n: u32| n.to_string()).collect();
  assert_eq!(whole.iter().map(|(line, _)| line.clone()).collect::<Vec<_>>(), numbers);

  // a follow that opened the log, held before its first read while the forget cuts the log
  fs::write(&hold, "").expect("the hold");
  let mut channel = agent.ask(&Request::Follow {
    run: "30-1".to_owned(),
    offset: 0,
  });
  assert!(matches!(channel.recv::<Reply>(), Ok(Reply::Heartbeat { .. })), "the follow opened the log");
  assert!(matches!(agent.reply(&Request::Forget { run: "30-1".to_owned() }), Reply::Done { .. }));
  assert!(fs::metadata(world.run_dir("30-1").join("events.log")).expect("the cut log").len() < 2 << 20);
  sync_utils::fs_retry::remove_file(&hold).expect("the hold released");
  let mut live = Vec::new();
  loop {
    match channel.recv::<Reply>().expect("a reply") {
      Reply::Output {
        stream: Stream::Stdout,
        piece,
        end,
      } => live.push((piece.text, end)),
      Reply::Output { .. } | Reply::Heartbeat { .. } | Reply::Phases { .. } => {}
      Reply::Exit { code } => {
        assert_eq!(code, 0);
        break;
      }
      other => panic!("{other:?}"),
    }
  }
  assert_eq!(live, whole, "the follow read the log that it opened, whole");

  // again from an offset past the cut: the same lines with the same offsets
  let at = whole.len() - 1000;
  assert_eq!(stdout_lines(&agent.pieces_from("30-1", whole[at - 1].1)), whole[at..]);
  // again from an offset in the part that went: the note first, its end past that offset, then the kept lines with their
  // offsets
  let resumed = agent.pieces_from("30-1", whole[9].1);
  assert!(
    resumed[0].1.text.starts_with("brd-host: the run was forgotten, and its log keeps its last 1024 KiB"),
    "{:?}",
    resumed[0]
  );
  assert!(resumed[0].2 > whole[9].1, "the end of the note is past the offset of the client");
  let kept = stdout_lines(&resumed);
  let first = whole.iter().position(|line| *line == kept[0]).expect("the first kept line is a line of the run");
  assert!(first > 10, "the start went: {}", kept[0].0);
  assert_eq!(kept, whole[first..]);
  // from the start: the same
  assert_eq!(agent.pieces_from("30-1", 0), resumed);
}

/// A `Runs` that a slow disk holds never holds the follows beside it: on an agent of one worker thread, a follow of a
/// quiet run gets its heartbeats while a `Runs` waits for its hold, and the `Runs` answers once it is released. An answer
/// that read the disk on the worker held the one worker, and no heartbeat of the follow went out until it ended, as 120 s
/// of a loaded host cut the follows of its clients
#[test]
fn a_follow_keeps_its_heartbeats_while_a_runs_waits_for_the_disk() {
  let world = World::new(1, &[]);
  let hold = world.home.path().join("runs-hold");
  let agent = world.serve_with(&[
    ("BD_HOST_TEST_WORKERS", "1"),
    ("BD_HOST_TEST_HEARTBEAT_MS", "100"),
    ("BD_HOST_TEST_RUNS_HOLD", hold.to_str().expect("a text path")),
  ]);
  let gate = world.home.path().join("gate");
  agent.start(world.spec("40-1", &format!("echo started; {}", wait_for(&gate))));
  let mut follow = agent.ask(&Request::Follow {
    run: "40-1".to_owned(),
    offset: 0,
  });
  loop {
    if let Reply::Output { piece, .. } = follow.recv::<Reply>().expect("a reply")
      && piece.text == "started"
    {
      break;
    }
  }
  fs::write(&hold, "").expect("the hold");
  let runs = thread::scope(|scope| {
    let held = scope.spawn(|| agent.reply_beating(&Request::Runs { run: None }, &mut |_| {}));
    let started = std::time::Instant::now();
    let mut beats = 0;
    while beats < 10 {
      match follow.recv::<Reply>().expect("a heartbeat while the Runs waits") {
        Reply::Heartbeat { .. } => beats += 1,
        other => panic!("{other:?}"),
      }
    }
    assert!(!held.is_finished(), "the Runs still waits for its hold after {} ms", started.elapsed().as_millis());
    sync_utils::fs_retry::remove_file(&hold).expect("the hold released");
    held.join().expect("the Runs")
  });
  assert!(runs.0 > 0, "the held Runs got heartbeats too");
  assert!(matches!(runs.1, Reply::Runs { .. }), "{:?}", runs.1);
  fs::write(&gate, "").expect("the gate opens");
  assert_eq!(exit_of(&mut follow), 0);
}

/// A heartbeat that goes out late says so in the log of the agent: a `serve` that a SIGSTOP holds for 2.5 s past the due
/// time of the heartbeat of a follow logs `late heartbeats` with the run, the client and how late it went out, so a cut
/// link of a client tells the agent that held it from the link or the client
#[test]
fn a_heartbeat_that_goes_out_late_says_so_in_the_log_of_the_agent() {
  let world = World::new(1, &[]);
  let agent = world.serve_with(&[("BD_HOST_TEST_HEARTBEAT_MS", "100"), ("BD_HOST_TEST_LATE_HEARTBEAT_MS", "1000")]);
  let gate = world.home.path().join("gate");
  agent.start(world.spec("41-1", &format!("echo started; {}", wait_for(&gate))));
  let mut follow = agent.ask(&Request::Follow {
    run: "41-1".to_owned(),
    offset: 0,
  });
  // the last output of the run before the gate: one that comes while the agent is held goes out instead of the heartbeat
  while !matches!(follow.recv::<Reply>().expect("the output"), Reply::Output { piece, .. } if piece.text == "started") {}
  let pid = agent.child.id().to_string();
  assert!(std::process::Command::new("kill").args(["-STOP", &pid]).status().expect("kill").success());
  thread::sleep(std::time::Duration::from_millis(2500));
  assert!(std::process::Command::new("kill").args(["-CONT", &pid]).status().expect("kill").success());
  super::eventually("the late heartbeat is in the log", || world.serve_log().contains("late heartbeats: "));
  let log = world.serve_log();
  assert!(
    log.contains(" since the last line, the last the heartbeat of the follow of the run 41-1 by ") && log.contains(" ms late"),
    "{log}"
  );
  fs::write(&gate, "").expect("the gate opens");
  assert_eq!(exit_of(&mut follow), 0);
}

/// A watch says the state of a run on one connection until its end: its `Runs` at once, again at least every watch
/// interval while it goes on, and once with its end, after which the agent closes the connection; a run that the agent
/// does not keep refuses with `unknown_run`
#[test]
fn a_watch_says_the_state_of_a_run_on_one_connection_until_its_end() {
  let world = World::new(1, &[]);
  let agent = world.serve_with(&[("BD_HOST_TEST_WATCH_EVERY_MS", "200")]);
  let gate = world.home.path().join("gate");
  agent.start(world.spec("42-1", &format!("echo started; {}", wait_for(&gate))));
  let mut watch = agent.ask(&Request::Watch { run: "42-1".to_owned() });
  let mut going = 0;
  let ended = loop {
    match watch.recv::<Reply>().expect("a state") {
      Reply::Runs { runs, heavy, .. } => {
        assert_eq!(runs.len(), 1, "the run alone");
        assert!(heavy.is_some(), "with the heavy turn");
        if runs[0].exit.is_some() {
          break runs.into_iter().next().expect("the run");
        }
        going += 1;
        if going == 3 {
          fs::write(&gate, "").expect("the gate opens");
        }
      }
      Reply::Heartbeat { .. } => {}
      other => panic!("{other:?}"),
    }
  };
  assert!(going >= 3, "the states of a run that goes on come again: {going}");
  assert_eq!((ended.run.as_str(), ended.exit), ("42-1", Some(0)));
  assert!(watch.recv::<Reply>().is_err(), "the agent closes the watch after the end");
  let mut unknown = agent.ask(&Request::Watch { run: "42-9".to_owned() });
  assert!(
    matches!(unknown.recv::<Reply>(), Ok(Reply::Refused { code, .. }) if code == "unknown_run"),
    "a run that the agent does not keep"
  );
}

/// The exit code at the end of a follow, past its other replies
fn exit_of(follow: &mut TestChannel) -> i32 {
  loop {
    if let Reply::Exit { code } = follow.recv::<Reply>().expect("a reply") {
      return code;
    }
  }
}
