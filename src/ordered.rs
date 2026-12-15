//! Read ahead without changing which files a sequential scan would visit.
use std::{sync::mpsc, thread};

const READERS: usize = 6;
const MIN_PARALLEL: usize = 32;
const MIN_BATCHED: usize = 256;

/// Consume in input order, with at most one pending result per worker.
fn visit<T: Sync, U: Send>(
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

/// The initial allowance and each return from `accept` count files guaranteed
/// to start in budget even if every outstanding read is maximum size. This
/// count can drop by at most one per accepted item. Charge buffer capacity
/// separately so a single batch never accumulates multiple large files.
pub(crate) fn visit_reads<T: Sync, U: Send>(
    items: &[T],
    allowance: usize,
    read: impl Fn(&T) -> U + Sync,
    size: impl Fn(&U) -> usize + Sync,
    accept: impl FnMut(&T, U) -> usize,
) -> usize {
    if items.len() < MIN_BATCHED || allowance < 2 {
        return visit(items, allowance, read, accept);
    }
    let width = thread::available_parallelism().map_or(1, |n| n.get().min(READERS));
    run_reads(items, allowance, &read, &size, accept, width)
}

const CHUNK: usize = 4;
pub(crate) const SMALL: usize = 64 * 1024;
#[cfg(windows)]
pub(crate) const FULL_ROUND: usize = CHUNK * READERS;

// A granted range can arrive in pieces. Stop accumulating at the first
// large buffer and wait for the consumer before opening the next file.
fn read_group<U>(
    range: std::ops::Range<usize>,
    read: impl Fn(usize) -> U,
    capacity: &impl Fn(&U) -> usize,
) -> (usize, Vec<U>, bool) {
    let end = range.end;
    let mut bytes = 0usize;
    let mut results = Vec::with_capacity(range.len());
    for i in range {
        let value = read(i);
        bytes = bytes.saturating_add(capacity(&value));
        results.push(value);
        if bytes >= SMALL {
            break;
        }
    }
    (end, results, bytes >= SMALL)
}

fn run_reads<T: Sync, U: Send>(
    items: &[T],
    mut allowance: usize,
    read: &(impl Fn(&T) -> U + Sync),
    size: &(impl Fn(&U) -> usize + Sync),
    mut accept: impl FnMut(&T, U) -> usize,
    width: usize,
) -> usize {
    with_workers(
        width,
        |range| read_group(range, |i| read(&items[i]), size),
        |workers| {
            let width = workers.len();
            if width < 2 {
                return run(items, allowance, read, accept, 1);
            }
            // Probe a full round of small inputs before grouping. Dense large
            // files must continue in parallel, one file per worker.
            let warmup = width * CHUNK;
            let mut small = 0usize;
            // Ranges are assigned round-robin. Only the oldest range can be
            // consumed. Its unreturned suffix is still charged against allowance.
            let (mut submitted, mut completed) = (0usize, 0usize);
            let (mut next, mut taken) = (0usize, 0usize);
            while taken < items.len() && allowance > 0 {
                let limit = items.len().min(taken.saturating_add(allowance));
                let batch = if small >= warmup { CHUNK } else { 1 };
                while next < limit && submitted - completed < width {
                    let id = submitted % width;
                    let end = (next + batch).min(limit);
                    workers[id].tasks.send(next..end).expect("reader exited");
                    next = end;
                    submitted += 1;
                }
                let id = completed % width;
                let worker = &workers[id];
                loop {
                    let (end, results, full) = worker.results.recv().expect("reader exited");
                    small = if full { 0 } else { small + results.len() };
                    for value in results {
                        debug_assert!(allowance > 0);
                        let remaining = accept(&items[taken], value);
                        debug_assert!(remaining >= allowance - 1);
                        allowance = remaining;
                        taken += 1;
                    }
                    debug_assert!(next - taken <= allowance);
                    if taken == end {
                        break;
                    }
                    worker.tasks.send(taken..end).expect("reader exited");
                }
                completed += 1;
            }
            taken
        },
    )
}

/// Visit every item in order when only small results cross the worker boundary.
/// Use visit_reads for buffers or a shared byte budget.
pub(crate) fn visit_all<T: Sync, U: Send>(
    items: &[T],
    read: impl Fn(&T) -> U + Sync,
    mut accept: impl FnMut(&T, U),
) {
    const BATCH: usize = 8;
    if items.len() < MIN_BATCHED {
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

struct Worker<T, U> {
    tasks: mpsc::SyncSender<T>,
    results: mpsc::Receiver<U>,
}

// Both schedulers use the number of threads actually started. A constrained
// host may still read serially. Drop all senders before joining the workers.
fn with_workers<T: Send, U: Send>(
    width: usize,
    work: impl Fn(T) -> U + Sync,
    drive: impl FnOnce(&[Worker<T, U>]) -> usize,
) -> usize {
    thread::scope(|scope| {
        let mut workers = Vec::new();
        let work = &work;
        if width > 1 {
            for _ in 0..width {
                let (send, tasks) = mpsc::sync_channel(1);
                let (done, receive) = mpsc::sync_channel(1);
                let worker = thread::Builder::new().spawn_scoped(scope, move || {
                    while let Ok(task) = tasks.recv() {
                        if done.send(work(task)).is_err() {
                            break;
                        }
                    }
                });
                if worker.is_err() {
                    break;
                }
                workers.push(Worker {
                    tasks: send,
                    results: receive,
                });
            }
        }
        drive(&workers)
    })
}

fn run<T: Sync, U: Send>(
    items: &[T],
    mut allowance: usize,
    read: &(impl Fn(&T) -> U + Sync),
    mut accept: impl FnMut(&T, U) -> usize,
    width: usize,
) -> usize {
    with_workers(
        width,
        |i: usize| read(&items[i]),
        |workers| {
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
                        workers[next % width]
                            .tasks
                            .send(next)
                            .expect("reader exited");
                        next += 1;
                    }
                    workers[i % width].results.recv().expect("reader exited")
                };
                allowance = accept(item, value);
            }
            items.len()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn first_read_batches_obey_all_reservations_and_exact_stop() {
        for width in [0, 1, 2, 3, 5, 6] {
            for (len, budget) in [
                (0, 0),
                (41, 0),
                (41, 1),
                (41, 12),
                (290, 41),
                (343, 511),
                (257, 4000),
            ] {
                let items: Vec<usize> = (0..len).collect();
                let calls = Mutex::new(Vec::new());
                let mut accepted = Vec::new();
                let size = |i: usize| {
                    if i % 9 == 4 {
                        Err("missing")
                    } else {
                        Ok((i * 13) % 9)
                    }
                };
                let mut left: usize = budget;
                let n = run_reads(
                    &items,
                    left.div_ceil(8),
                    &|&i| {
                        calls.lock().unwrap().push(i);
                        size(i)
                    },
                    // All results are small enough for grouping, including
                    // the last reservations before the byte budget expires.
                    &|v| v.unwrap_or(0),
                    |&i, result| {
                        assert!(left > 0);
                        assert_eq!(result, size(i));
                        accepted.push(i);
                        left = left.saturating_sub(result.unwrap_or(0));
                        left.div_ceil(8)
                    },
                    width,
                );
                let mut expected = Vec::new();
                let mut rest = budget;
                for i in items {
                    if rest == 0 {
                        break;
                    }
                    expected.push(i);
                    rest = rest.saturating_sub(size(i).unwrap_or(0));
                }
                let mut calls = calls.into_inner().unwrap();
                calls.sort_unstable();
                assert_eq!(calls, expected);
                assert_eq!(accepted, expected);
                assert_eq!(n, expected.len());
            }
        }
    }

    #[test]
    fn a_split_range_keeps_its_reservation_through_the_last_file() {
        for width in [2, 3, 5, 6] {
            // Warm up on empty files, then alternate large and tiny buffers.
            // The last byte belongs to file 90. File 91 must never be opened.
            let items: Vec<usize> = (0..300).collect();
            let bytes = |i| match i {
                0..=63 => 0,
                n if n % 2 == 0 => SMALL,
                _ => 1,
            };
            let mut left: usize = (0..=90).map(bytes).sum();
            let read = Mutex::new(Vec::new());
            let mut order = Vec::new();
            let n = run_reads(
                &items,
                left.div_ceil(SMALL),
                &|&i| {
                    read.lock().unwrap().push(i);
                    (i, bytes(i))
                },
                &|v| v.1,
                |&i, (actual, len)| {
                    assert_eq!(i, actual);
                    order.push(i);
                    left -= len;
                    left.div_ceil(SMALL)
                },
                width,
            );
            assert_eq!(left, 0);
            assert_eq!(n, 91);
            assert_eq!(order, items[..n]);
            let mut read = read.into_inner().unwrap();
            read.sort_unstable();
            assert_eq!(read, order);
        }
    }

    #[test]
    fn grouped_reads_stop_at_the_buffer_limit_even_mid_range() {
        let sizes = [1, SMALL - 1, 0, SMALL, 1];
        let group = |range| read_group(range, |i| i, &|&i| sizes[i]);
        assert_eq!(group(0..4), (4, vec![0, 1], true));
        assert_eq!(group(2..4), (4, vec![2, 3], true));
        assert_eq!(group(3..5), (5, vec![3], true));
        assert_eq!(group(4..5), (5, vec![4], false));
    }

    #[test]
    fn large_files_and_partial_batches_bound_pending_bytes() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        const WIDTH: usize = 6;
        let pending = AtomicUsize::new(0);
        let sizes = (0..411)
            .map(|i| match i {
                0..=99 => 1,
                100..=205 => SMALL / 2,
                206..=299 => 8 * 1024 * 1024,
                _ => 64,
            })
            .collect::<Vec<usize>>();
        let n = run_reads(
            &sizes,
            usize::MAX,
            &|&size| {
                let bytes = pending.fetch_add(size, Ordering::SeqCst) + size;
                assert!(bytes < WIDTH * (SMALL + 8 * 1024 * 1024));
                size
            },
            &|&size| size,
            |&size, result| {
                assert_eq!(size, result);
                pending.fetch_sub(size, Ordering::SeqCst);
                usize::MAX
            },
            WIDTH,
        );
        assert_eq!(n, sizes.len());
        assert_eq!(pending.load(Ordering::SeqCst), 0);
    }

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
