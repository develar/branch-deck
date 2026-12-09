use super::*;
use pretty_assertions::assert_eq;
use std::io::Read;

/// The tokens that a client of the FIFO at `path` takes before it would wait: it opens it as cargo does, for reading and
/// writing, and reads without blocking
fn tokens_in(path: &Path) -> usize {
  take_all(&mut client(path))
}

/// The FIFO at `path` opened as cargo opens it: for reading and writing, without blocking
fn client(path: &Path) -> File {
  std::fs::OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(path).unwrap()
}

fn take_all(fifo: &mut File) -> usize {
  let mut taken = 0;
  let mut buffer = [0u8; 64];
  loop {
    match fifo.read(&mut buffer) {
      Ok(0) => return taken,
      Ok(read) => {
        assert!(buffer[..read].iter().all(|&byte| byte == TOKEN));
        taken += read;
      }
      Err(error) if error.kind() == io::ErrorKind::WouldBlock => return taken,
      Err(error) => panic!("{error}"),
    }
  }
}

/// `serve` makes a generation with its tokens and points the link at it: a client of the link takes exactly that many
/// tokens and then would wait, and the tokens it gives back are there for the next one
#[test]
fn the_link_names_a_generation_with_its_tokens() {
  let dir = tempfile::tempdir().unwrap();
  let jobserver = start(dir.path(), 11, Some(4)).unwrap().unwrap();
  assert_eq!((jobserver.link.clone(), jobserver.tokens), (dir.path().join(LINK), 4));
  assert_eq!(std::fs::read_link(dir.path().join(LINK)).unwrap(), PathBuf::from("jobserver.11.0"));
  assert!(std::fs::symlink_metadata(dir.path().join("jobserver.11.0")).unwrap().file_type().is_fifo());
  let mut client = client(&dir.path().join(LINK));
  assert_eq!(take_all(&mut client), 4, "exactly the tokens of the setting");
  client.write_all(&[TOKEN, TOKEN]).unwrap();
  drop(client);
  assert_eq!(tokens_in(&dir.path().join(LINK)), 2, "the buffer keeps what a client gave back while serve keeps it open");
  assert_eq!(makeflags(&jobserver.link), format!("--jobserver-auth=fifo:{}", dir.path().join(LINK).display()));
}

/// A restart of `serve` makes a new generation and points the link at it; the old FIFO's path goes, and a build that
/// holds it keeps its tokens there, so no generation gets a token that it did not give out
#[test]
fn a_restart_makes_a_new_generation_and_an_old_build_keeps_its_own() {
  let dir = tempfile::tempdir().unwrap();
  let first = start(dir.path(), 11, Some(3)).unwrap().unwrap();
  let mut old_build = client(&dir.path().join(LINK));
  let mut held = [0u8; 1];
  assert_eq!(old_build.read(&mut held).unwrap(), 1, "the old build holds a token");
  drop(first);
  let second = start(dir.path(), 12, Some(3)).unwrap().unwrap();
  assert_eq!(std::fs::read_link(dir.path().join(LINK)).unwrap(), PathBuf::from("jobserver.12.0"));
  assert!(std::fs::symlink_metadata(dir.path().join("jobserver.11.0")).is_err(), "the path of the old FIFO goes");
  assert_eq!(tokens_in(&second.link), 3, "the new generation has its own tokens, no more");
  old_build.write_all(&held).unwrap();
  assert_eq!(take_all(&mut old_build), 3, "the old build gives its token back to its own generation");
}

/// Without the key `serve` makes nothing, and the link of a generation before goes with its FIFO, so no client names a
/// dead pool; a failed start (a file that is no FIFO where its generation goes) removes the link too, and a count
/// above [`MAX_TOKENS`] is that many
#[test]
fn no_key_and_a_failed_start_remove_the_link() {
  let dir = tempfile::tempdir().unwrap();
  drop(start(dir.path(), 11, Some(2)).unwrap());
  assert!(start(dir.path(), 12, None).unwrap().is_none());
  assert!(std::fs::symlink_metadata(dir.path().join(LINK)).is_err(), "the link goes");
  assert!(std::fs::symlink_metadata(dir.path().join("jobserver.11.0")).is_err(), "and its FIFO");

  drop(start(dir.path(), 13, Some(2)).unwrap().unwrap());
  std::fs::write(dir.path().join("jobserver.14.0"), "not a FIFO").unwrap();
  start(dir.path(), 14, Some(2)).unwrap_err();
  assert!(std::fs::symlink_metadata(dir.path().join(LINK)).is_err(), "no link names the generation that nobody keeps");
  assert!(std::fs::symlink_metadata(dir.path().join("jobserver.13.0")).is_err(), "nor its FIFO");

  assert_eq!(tokens_of(Some(" 12 ")), Some(12));
  assert_eq!(tokens_of(Some("10000000")), Some(MAX_TOKENS));
  assert_eq!((tokens_of(Some("0")), tokens_of(Some("many")), tokens_of(None)), (None, None, None));
}

/// A client killed while it holds tokens never gives them back. While the host is busy with fewer cores than the tokens
/// out, `watch` counts the checks, and the third in a row makes a new generation with all the tokens; a check that finds
/// the host busy enough for the tokens out, or every token in, starts the count again
#[test]
fn tokens_a_killed_client_held_come_back_in_a_new_generation() {
  let dir = tempfile::tempdir().unwrap();
  let mut jobserver = start(dir.path(), 11, Some(4)).unwrap().unwrap();
  let mut killed = client(&jobserver.link);
  let mut held = [0u8; 3];
  assert_eq!(killed.read(&mut held).unwrap(), 3);
  drop(killed);
  assert_eq!(jobserver.watch(Some(Cores::whole(1))).unwrap(), None);
  assert_eq!(
    jobserver.watch(Some(Cores::whole(3))).unwrap(),
    None,
    "3 busy cores can hold the 3 tokens out: the count starts again"
  );
  assert_eq!(jobserver.watch(None).unwrap(), None, "no sample of the host: again");
  assert_eq!(jobserver.watch(Some(Cores(25))).unwrap(), None);
  assert_eq!(jobserver.watch(Some(Cores(25))).unwrap(), None);
  let line = jobserver.watch(Some(Cores(25))).unwrap().unwrap();
  assert!(line.contains("3 of its 4 tokens out"), "{line}");
  assert_eq!(std::fs::read_link(dir.path().join(LINK)).unwrap(), PathBuf::from("jobserver.11.1"));
  assert!(
    std::fs::symlink_metadata(dir.path().join("jobserver.11.0")).is_err(),
    "the path of the short generation goes"
  );
  assert_eq!(tokens_in(&jobserver.link), 4, "the new generation holds every token");
  assert_eq!(jobserver.watch(Some(Cores(0))).unwrap(), None, "every token in: nothing to make");
}
