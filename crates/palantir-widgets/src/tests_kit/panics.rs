//! The check that a call panics for the reason it states, and where, which
//! `catch_unwind(…).is_err()` leaves open.

#![expect(
    clippy::disallowed_types,
    reason = "a panic's place reaches the hook alone, which takes no user data to carry it by"
)]

use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Once;

thread_local! {
    /// Where this thread last panicked, as `file:line`.
    static SITE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Run `f` and assert it panics with a message that holds `fragment`.
#[track_caller]
#[expect(
    clippy::disallowed_methods,
    reason = "std hands a panic's payload over with its type erased"
)]
pub(crate) fn assert_with<R>(fragment: &str, f: impl FnOnce() -> R) {
    let Err(payload) = panic::catch_unwind(AssertUnwindSafe(f)) else {
        panic!("expected a panic with {fragment:?}, but the call returned");
    };
    let text = payload.downcast_ref::<&str>().copied();
    let message = text.or_else(|| payload.downcast_ref::<String>().map(String::as_str));
    let message = message.expect("a panic with a message");
    assert!(
        message.contains(fragment),
        "expected a panic with {fragment:?}, got {message:?}"
    );
}

/// [`assert_with`], returning where the panic was raised as `file:line`, which shows that
/// `#[track_caller]` reaches the call.
#[track_caller]
pub(crate) fn site<R>(fragment: &str, f: impl FnOnce() -> R) -> String {
    // std gives a panic's place to its hook alone.
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let earlier = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let site = info
                .location()
                .map(|at| format!("{}:{}", at.file(), at.line()));
            SITE.with(|last| *last.borrow_mut() = site);
            earlier(info);
        }));
    });
    assert_with(fragment, f);
    let site = SITE.with(|last| last.borrow_mut().take());
    site.expect("the hook keeps the place of each panic")
}

#[cfg(test)]
mod tests {
    use crate::tests_kit::panics;

    #[test]
    fn a_matching_message_passes_and_others_fail() {
        panics::assert_with("needle", || panic!("hay needle hay"));
        panics::assert_with("formatted 7", || panic!("formatted {}", 7));
        panics::assert_with(r#"with "needle", got "hay""#, || {
            panics::assert_with("needle", || panic!("hay"));
        });
        panics::assert_with("but the call returned", || {
            panics::assert_with("needle", || 1);
        });
    }

    #[test]
    fn a_panic_is_placed_at_its_line() {
        let line = line!() + 1;
        let site = panics::site("needle", || panic!("needle"));
        assert_eq!(site, format!("{}:{line}", file!()));
    }
}
