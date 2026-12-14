//! Read ahead without changing which files a sequential scan would visit.
use std::{sync::mpsc, thread};

const READERS: usize = 6;
const MIN_PARALLEL: usize = 32;

/// Consume in input order, with at most one pending result per worker.
/// The initial allowance and each subsequent return from `accept` count
/// files guaranteed to fit even if every outstanding read is maximum size.
/// Pass usize::MAX when there is no shared byte budget.
pub(crate) fn visit<T: Sync, U: Send>(
    items: &[T],
    allowance: usize,
    read: impl Fn(&T) -> U + Sync,
    accept: impl FnMut(&T, U) -> usize,
) -> usize {
    let width = if items.len() < MIN_PARALLEL || allowance < 2 {
        1
    } else {
        thread::available_parallelism().map_or(1, |n| n.get().min(READERS))
    };
    run(items, allowance, &read, accept, width)
}

/// Visit every item in order when only small results cross the worker boundary.
/// Never batch a first read with a shared byte budget or an early stop.
pub(crate) fn visit_all<T: Sync, U: Send>(
    items: &[T],
    read: impl Fn(&T) -> U + Sync,
    mut accept: impl FnMut(&T, U),
) {
    const BATCH: usize = 8;
    if items.len() < MIN_PARALLEL * BATCH {
        visit(items, usize::MAX, read, |item, result| {
            accept(item, result);
            usize::MAX
        });
        return;
    }
    // Keep one pending batch per worker. Reads still validate each path
    // independently and drop the file bytes before starting the next path.
    let batches = items.chunks(BATCH).collect::<Vec<_>>();
    visit(
        &batches,
        usize::MAX,
        |batch| batch.iter().map(&read).collect::<Vec<_>>(),
        |batch, results| {
            for (item, result) in batch.iter().zip(results) {
                accept(item, result);
            }
            usize::MAX
        },
    );
}

fn run<T: Sync, U: Send>(
    items: &[T],
    mut allowance: usize,
    read: &(impl Fn(&T) -> U + Sync),
    mut accept: impl FnMut(&T, U) -> usize,
    width: usize,
) -> usize {
    thread::scope(|scope| {
        let mut workers = Vec::new();
        if width > 1 {
            for _ in 0..width {
                let (send, tasks) = mpsc::sync_channel::<usize>(1);
                let (done, receive) = mpsc::sync_channel(1);
                let worker = thread::Builder::new().spawn_scoped(scope, move || {
                    while let Ok(i) = tasks.recv() {
                        if done.send(read(&items[i])).is_err() {
                            break;
                        }
                    }
                });
                // A constrained host can still run the same scan serially.
                if worker.is_err() {
                    break;
                }
                workers.push((send, receive));
            }
        }
        let width = workers.len();
        let mut next = 0;
        for (i, item) in items.iter().enumerate() {
            if allowance == 0 {
                return i;
            }
            let value = if width < 2 {
                read(item)
            } else {
                let end = (i + width.min(allowance)).min(items.len());
                while next < end {
                    workers[next % width].0.send(next).expect("reader exited");
                    next += 1;
                }
                workers[i % width].1.recv().expect("reader exited")
            };
            allowance = accept(item, value);
        }
        items.len()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn complete_visits_preserve_order_errors_and_short_final_batches() {
        for len in [0, 1, 31, 32, 255, 256, 257, 1023] {
            let items = (0..len).collect::<Vec<_>>();
            let reads = Mutex::new(Vec::new());
            let mut accepted = Vec::new();
            let result = |i| match i % 8 {
                0 | 7 => Err(i),
                _ => Ok(i * 2),
            };
            visit_all(
                &items,
                |&i| {
                    reads.lock().unwrap().push(i);
                    result(i)
                },
                |&i, value| {
                    assert_eq!(value, result(i));
                    accepted.push(i);
                },
            );
            let mut reads = reads.into_inner().unwrap();
            reads.sort_unstable();
            assert_eq!(reads, items);
            assert_eq!(accepted, items);
        }
    }

    #[test]
    fn second_read_can_finish_before_the_first_without_reordering_results() {
        let (signal, wait) = mpsc::channel();
        let wait = Mutex::new(wait);
        let mut accepted = Vec::new();
        let visited = run(
            &[0, 1, 2, 3],
            usize::MAX,
            &|&i| {
                if i == 0 {
                    wait.lock()
                        .unwrap()
                        .recv_timeout(std::time::Duration::from_secs(5))
                        .unwrap();
                } else if i == 1 {
                    signal.send(()).unwrap();
                }
                i * 10
            },
            |&i, result| {
                accepted.push((i, result));
                usize::MAX
            },
            2,
        );
        assert_eq!(visited, 4);
        assert_eq!(accepted, [(0, 0), (1, 10), (2, 20), (3, 30)]);
    }

    #[test]
    fn a_short_read_releases_budget_without_speculation_past_the_stop() {
        for width in [1, 2, 6] {
            let reads = Mutex::new(Vec::new());
            let mut accepted = Vec::new();
            let sizes = [0, 3, 8, 4, 8, 1, 7, 6];
            let mut remaining = 17usize;
            let visited = run(
                &[0, 1, 2, 3, 4, 5, 6, 7],
                remaining.div_ceil(8),
                &|&i| {
                    reads.lock().unwrap().push(i);
                    sizes[i]
                },
                |&i, n| {
                    accepted.push((i, n));
                    remaining = remaining.saturating_sub(n);
                    remaining.div_ceil(8)
                },
                width,
            );
            assert_eq!(visited, 5);
            assert_eq!(accepted, [(0, 0), (1, 3), (2, 8), (3, 4), (4, 8)]);
            let mut reads = reads.into_inner().unwrap();
            reads.sort_unstable();
            assert_eq!(reads, [0, 1, 2, 3, 4]);
        }
    }

    #[test]
    fn no_budget_or_no_files_never_reads() {
        for (items, budget) in [(&[1; 64][..], 0), (&[][..], usize::MAX)] {
            assert_eq!(visit(items, budget, |_| panic!(), |_, _: ()| 0), 0);
        }
    }
}
