//! Threads: the one route to starting one in this crate, as `clippy.toml` holds. Every thread has
//! a name, so a debugger, a profiler and a panic message say whose it is. The OS failing to start
//! one is no case a caller handles: it panics, naming the thread, as `std::thread::spawn` does.

use std::thread::{self, JoinHandle};

/// The longest name every system keeps whole: Linux cuts one at 15 bytes
/// ([pthread_setname_np(3)](https://man7.org/linux/man-pages/man3/pthread_setname_np.3.html)).
const NAME_LEN_MAX: usize = 15;

/// Run `body` on a new thread named `name`, of at most [`NAME_LEN_MAX`] bytes.
#[expect(
    clippy::disallowed_types,
    reason = "the one route the ban sends every other file through"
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

#[cfg(test)]
mod tests {
    use std::thread;

    use crate::common::thread::spawn;
    use crate::internals::panic_probe::assert_panics_with;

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
