use crate::concurrency::ProcessPermits;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Threads of two parts of an operation that take their slots from one `ProcessPermits` never run more tasks at a time
/// than it has slots
#[test]
fn two_parts_share_the_slots() {
  let permits = ProcessPermits::new(3);
  let (running, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
  std::thread::scope(|scope| {
    for _ in 0..12 {
      scope.spawn(|| {
        let _permit = permits.acquire();
        let now = running.fetch_add(1, Ordering::SeqCst) + 1;
        most.fetch_max(now, Ordering::SeqCst);
        // the work of a task, which holds its slot while the others ask for one; nothing waits for it to end
        std::thread::sleep(std::time::Duration::from_millis(5));
        running.fetch_sub(1, Ordering::SeqCst);
      });
    }
  });
  let most = most.load(Ordering::SeqCst);
  assert!((1..=3).contains(&most), "{most} tasks ran at a time");
  assert_eq!(permits.capacity(), 3);
  // all slots are free again: three are held at once without waiting
  let held = [permits.acquire(), permits.acquire(), permits.acquire()];
  drop(held);
}

/// Each work waits for the other of its pair, so a map that ran one after the other would never end
#[test]
fn a_map_runs_side_by_side_and_answers_in_the_order_of_the_items() {
  let permits = ProcessPermits::new(2);
  let pair = std::sync::Barrier::new(2);
  let answers = permits.map(&[1, 2, 3, 4], |item| {
    pair.wait();
    item * 10
  });
  assert_eq!(answers, [10, 20, 30, 40]);
}

#[test]
fn the_work_of_a_map_stays_within_the_slots_that_others_leave() {
  let permits = ProcessPermits::new(3);
  let _taken = (permits.acquire(), permits.acquire());
  let running = AtomicUsize::new(0);
  let most = AtomicUsize::new(0);
  permits.map(&[(); 12], |()| {
    let _permit = permits.acquire();
    most.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
    std::thread::yield_now();
    running.fetch_sub(1, Ordering::SeqCst);
  });
  assert_eq!(most.into_inner(), 1);
  assert_eq!(permits.map(&[] as &[()], |()| ()), []);
}
