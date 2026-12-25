use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use sync_utils::span::in_current_span;

/// Upper bound for git processes one operation runs at the same time (per-branch sync, integration detection).
/// Git work is mostly process startup and disk I/O, so more processes than cores only add contention.
pub fn max_parallel_git_processes() -> usize {
  std::thread::available_parallelism().map_or(4, std::num::NonZero::get).min(8)
}

/// The slots for the parallel git work of one operation, shared by all its parts: a sync builds its branches and
/// detects the integration of the archived ones at the same time, and both take their slots from one `ProcessPermits`,
/// so together they stay within `max_parallel_git_processes()`. A slot is one task's git work (a build, a detection
/// job), not one process. Blocking: a thread waits for a free slot
#[derive(Debug, Clone)]
pub struct ProcessPermits {
  inner: Arc<Permits>,
}

#[derive(Debug)]
struct Permits {
  capacity: usize,
  free: Mutex<usize>,
  released: Condvar,
}

impl ProcessPermits {
  /// `capacity` slots, at least one
  pub fn new(capacity: usize) -> Self {
    let capacity = capacity.max(1);
    Self {
      inner: Arc::new(Permits {
        capacity,
        free: Mutex::new(capacity),
        released: Condvar::new(),
      }),
    }
  }

  /// The slots of one operation: `max_parallel_git_processes()`
  pub fn for_operation() -> Self {
    Self::new(max_parallel_git_processes())
  }

  /// How many slots there are, free or not
  pub fn capacity(&self) -> usize {
    self.inner.capacity
  }

  /// Waits for a free slot; it is free again when the permit drops
  pub fn acquire(&self) -> ProcessPermit {
    let mut free = self.inner.free.lock().unwrap_or_else(PoisonError::into_inner);
    while *free == 0 {
      free = self.inner.released.wait(free).unwrap_or_else(PoisonError::into_inner);
    }
    *free -= 1;
    ProcessPermit { permits: self.clone() }
  }

  /// `work` of each of `items` on as many threads as there are slots, and the answers in the order of `items`. The work
  /// takes its slot itself (`acquire`), only where it runs git, so what needs none waits for no other part of the
  /// operation. The caller holds no slot: it waits for the work of all
  pub fn map<T: Sync, R: Send>(&self, items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let worker = || {
      let mut answers = Vec::new();
      while let Some((index, item)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|index| Some((index, items.get(index)?))) {
        answers.push((index, work(item)));
      }
      answers
    };
    let helpers = items.len().min(self.capacity()).saturating_sub(1);
    let mut answers = std::thread::scope(|scope| {
      let helpers: Vec<_> = (0..helpers).map(|_| scope.spawn(in_current_span(worker))).collect();
      let mut answers = worker();
      for helper in helpers {
        answers.extend(helper.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
      }
      answers
    });
    answers.sort_unstable_by_key(|(index, _)| *index);
    answers.into_iter().map(|(_, answer)| answer).collect()
  }
}

/// A slot of `ProcessPermits`, held while the task runs its git work
#[derive(Debug)]
pub struct ProcessPermit {
  permits: ProcessPermits,
}

impl Drop for ProcessPermit {
  fn drop(&mut self) {
    let inner = &self.permits.inner;
    *inner.free.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    inner.released.notify_one();
  }
}

#[cfg(test)]
#[path = "concurrency_test.rs"]
mod concurrency_test;
