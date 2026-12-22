//! The results of many series computed side by side, on every core.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, sync_channel};
use std::thread::{Scope, available_parallelism};

/// Finished results waiting for the reader, so that a slow one does not fill the memory.
const WAITING: usize = 64;

/// `f` of every item, in the order of the items. Dropping the iterator stops the work.
pub fn in_parallel<'scope, T: Sync, R: Send + 'scope>(
    scope: &'scope Scope<'scope, '_>,
    items: &'scope [T],
    f: impl Fn(&T) -> R + Send + Sync + 'scope,
) -> InOrder<R> {
    let (sender, results) = sync_channel(WAITING);
    let shared = Arc::new((AtomicUsize::new(0), f));
    let digits = crate::digits();
    let workers = available_parallelism().map_or(1, |n| n.get()).min(items.len());
    for _ in 0..workers {
        let (sender, shared) = (sender.clone(), shared.clone());
        scope.spawn(move || {
            crate::set_digits(digits);
            let (next, f) = &*shared;
            loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = items.get(index) else { return };
                if sender.send((index, f(item))).is_err() {
                    return;
                }
            }
        });
    }
    InOrder { results, early: HashMap::new(), next: 0, total: items.len() }
}

pub struct InOrder<R> {
    results: Receiver<(usize, R)>,
    /// Finished before the ones that come first.
    early: HashMap<usize, R>,
    next: usize,
    total: usize,
}

impl<R> Iterator for InOrder<R> {
    type Item = R;

    fn next(&mut self) -> Option<R> {
        if self.next == self.total {
            return None;
        }
        let result = loop {
            if let Some(result) = self.early.remove(&self.next) {
                break result;
            }
            // Closed too soon only if a computation panicked: never a shorter list in silence.
            let (index, result) = self.results.recv().expect("a computation stopped");
            self.early.insert(index, result);
        };
        self.next += 1;
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn results_come_in_order_with_the_digits_of_the_caller() {
        let items: Vec<usize> = (0..500).collect();
        crate::set_digits(crate::FULL_PRECISION);
        let texts: Vec<String> = std::thread::scope(|scope| {
            let f = |i: &usize| {
                // The first ones finish last.
                std::thread::sleep(Duration::from_micros(if *i < 4 { 3000 } else { 10 }));
                crate::num(*i as f64 + 1.0 / 3.0)
            };
            in_parallel(scope, &items, f).collect()
        });
        assert_eq!(texts.len(), 500);
        assert_eq!((texts[0].as_str(), texts[41].as_str()), ("0.3333333333", "41.33333333"));
        assert!(std::thread::scope(|scope| in_parallel(scope, &[0u8; 0], |_| 1).next()).is_none());
    }

    #[test]
    fn a_dropped_iterator_stops_the_work() {
        let done = AtomicUsize::new(0);
        let items = vec![0; 100_000];
        std::thread::scope(|scope| {
            let mut results = in_parallel(scope, &items, |_| done.fetch_add(1, Ordering::Relaxed));
            results.next();
        });
        assert!(done.into_inner() < 10_000);
    }
}
