//! Threads: the one route to starting one in this crate, as `clippy.toml` holds. Every thread has
//! a name, so a debugger, a profiler and a panic message say whose it is. The OS failing to start
//! one is no case a caller handles: it panics, naming the thread, as `std::thread::spawn` does.

use std::num::NonZeroUsize;
use std::panic;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};

/// The longest name every system keeps whole: Linux cuts one at 15 bytes
/// ([pthread_setname_np(3)](https://man7.org/linux/man-pages/man3/pthread_setname_np.3.html)).
const NAME_LEN_MAX: usize = 15;

/// Run `body` on a new thread named `name`, of at most [`NAME_LEN_MAX`] bytes.
#[expect(
    clippy::disallowed_types,
    reason = "the one route the ban sends every other file through"
)]
#[cfg_attr(
    all(not(feature = "winit"), not(test)),
    expect(dead_code, reason = "only a window's host keeps a thread")
)]
pub(crate) fn spawn<T: Send + 'static>(
    name: &'static str,
    body: impl FnOnce() -> T + Send + 'static,
) -> JoinHandle<T> {
    assert!(
        name.len() <= NAME_LEN_MAX,
        "Linux cuts the thread name {name:?}"
    );
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(body)
        .unwrap_or_else(|error| panic!("the OS starts thread {name}: {error}"))
}

/// `f` of each of `items`, in their order, worked out on as many threads named `name` as the
/// machine runs at once and there are items for, the calling one among them. It returns when all
/// have ended; a panic of `f` goes on in the caller.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the one route the ban sends every other file through"
)]
pub(crate) fn map_each<T: Sync, R: Send>(
    name: &'static str,
    items: &[T],
    f: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    assert!(
        name.len() <= NAME_LEN_MAX,
        "Linux cuts the thread name {name:?}"
    );
    let threads = thread::available_parallelism()
        .map_or(1, NonZeroUsize::get)
        .min(items.len());
    if threads <= 1 {
        return items.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let take = || {
        let mut done = Vec::new();
        loop {
            let idx = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(idx) else {
                return done;
            };
            done.push((idx, f(item)));
        }
    };
    let mut done = thread::scope(|scope| {
        let others: Vec<_> = (1..threads)
            .map(|_| {
                thread::Builder::new()
                    .name(name.to_owned())
                    .spawn_scoped(scope, take)
                    .unwrap_or_else(|error| panic!("the OS starts thread {name}: {error}"))
            })
            .collect();
        let mut done = take();
        for other in others {
            done.extend(
                other
                    .join()
                    .unwrap_or_else(|payload| panic::resume_unwind(payload)),
            );
        }
        done
    });
    done.sort_unstable_by_key(|&(idx, _)| idx);
    done.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use crate::common::thread::{map_each, spawn};
    use crate::internals::panic_probe::assert_panics_with;

    /// Every item is worked out once, its result at its place, whatever thread took it; none, one
    /// and more than any machine's threads. A panic of one keeps its message.
    #[test]
    fn a_map_keeps_the_order_of_its_items() {
        for count in [0_usize, 1, 2, 1000] {
            let items: Vec<usize> = (0..count).collect();
            let squares: Vec<usize> = items.iter().map(|item| item * item).collect();
            assert_eq!(
                map_each("palantir-map", &items, |&item| item * item),
                squares
            );
        }
        // The calling thread goes past its first item once another has taken one, which waits for
        // the caller's second: the caller ends an item later than one a thread after it holds.
        if thread::available_parallelism().is_ok_and(|threads| threads.get() > 1) {
            let items: Vec<usize> = (0..1000).collect();
            let (taken, ended) = (AtomicUsize::new(0), AtomicUsize::new(0));
            let caller = thread::current().id();
            let kept = map_each("palantir-map", &items, |&item| {
                if thread::current().id() == caller {
                    while taken.load(Ordering::Relaxed) == 0 {
                        thread::yield_now();
                    }
                    ended.fetch_add(1, Ordering::Relaxed);
                } else {
                    taken.fetch_add(1, Ordering::Relaxed);
                    while ended.load(Ordering::Relaxed) < 2 {
                        thread::yield_now();
                    }
                }
                item
            });
            assert_eq!(kept, items);
        }
        assert_panics_with("item 7", || {
            map_each("palantir-map", &[1, 7, 3], |&item| {
                assert!(item != 7, "item 7");
            })
        });
    }

    /// A thread runs under its name, 15 bytes at most: a longer one is refused on every system.
    #[test]
    fn a_thread_runs_under_a_name_every_system_keeps() {
        let name = spawn("fifteen-letters", || {
            thread::current().name().map(str::to_owned)
        });
        assert_eq!(name.join().unwrap().as_deref(), Some("fifteen-letters"));
        assert_panics_with("sixteen--letters", || spawn("sixteen--letters", || ()));
    }
}
