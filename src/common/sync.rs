//! Locks that panic on poison: a poisoned lock means a panic left its data half-changed, so the
//! thread that takes it panics too, as the Darkroom workspace's `common::MutexExt` does.
#![expect(
    clippy::disallowed_methods,
    reason = "the one place a std lock is taken and its poison checked"
)]

use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

pub(crate) const POISONED: &str =
    "a holder of this lock panicked: the panic above left its data half-changed";

/// [`Mutex`]'s calls, each panicking on a poisoned lock.
pub(crate) trait MutexExt<T: ?Sized> {
    /// [`Mutex::lock`].
    ///
    /// # Panics
    ///
    /// When a panic poisoned the lock.
    fn lock_unpoisoned(&self) -> MutexGuard<'_, T>;
}

impl<T: ?Sized> MutexExt<T> for Mutex<T> {
    fn lock_unpoisoned(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|_| panic!("{POISONED}"))
    }
}

/// [`Condvar`]'s wait, panicking on the poisoned lock it takes back.
pub(crate) trait CondvarExt {
    /// [`Condvar::wait_timeout_while`], which the guard's value tells met or timed out.
    ///
    /// # Panics
    ///
    /// When a panic poisoned the lock.
    fn wait_timeout_while_unpoisoned<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
        condition: impl FnMut(&mut T) -> bool,
    ) -> MutexGuard<'a, T>;
}

impl CondvarExt for Condvar {
    fn wait_timeout_while_unpoisoned<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
        condition: impl FnMut(&mut T) -> bool,
    ) -> MutexGuard<'a, T> {
        let (guard, _) = self
            .wait_timeout_while(guard, timeout, condition)
            .unwrap_or_else(|_| panic!("{POISONED}"));
        guard
    }
}

#[cfg(test)]
mod tests {
    use crate::common::sync::{CondvarExt, MutexExt, POISONED};
    use crate::common::thread;
    use crate::internals::panic_probe;
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::Duration;

    /// A healthy lock gives its value, and a timed wait with no wake gives back the guard
    /// unchanged. Once a holder panics, a wait that takes the lock back panics with [`POISONED`],
    /// and so does a lock: the other thread gets the lock only once the wait has let it go, so
    /// the wait is under way when the panic comes.
    #[test]
    fn a_poisoned_lock_panics_on_every_call() {
        let shared = Arc::new((Mutex::new(3), Condvar::new()));
        let (m, wake) = &*shared;
        assert_eq!(*m.lock_unpoisoned(), 3);
        let guard =
            wake.wait_timeout_while_unpoisoned(m.lock_unpoisoned(), Duration::ZERO, |_| true);
        assert_eq!(*guard, 3);

        let theirs = Arc::clone(&shared);
        let holder = thread::spawn("lock-poisoner", move || {
            let (m, wake) = &*theirs;
            panic_probe::caught(|| {
                let _held = m.lock_unpoisoned();
                wake.notify_all();
                panic!("poison the lock");
            })
        });
        panic_probe::assert_panics_with(POISONED, || {
            drop(wake.wait_timeout_while_unpoisoned(guard, Duration::from_secs(30), |_| true));
        });
        assert_eq!(
            holder.join().unwrap(),
            Err::<(), _>("poison the lock".to_owned())
        );
        panic_probe::assert_panics_with(POISONED, || drop(m.lock_unpoisoned()));
    }
}
