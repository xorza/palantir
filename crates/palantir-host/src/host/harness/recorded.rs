//! [`Recorded`], the closure a harness records as an app.

use std::cell::RefCell;
use std::vec;

use palantir_core::parts::UiParts;
use palantir_core::{App, Commands, Frame, Ui, Window};

/// A closure as the app of a window whose rows give an `A`, whose `update` keeps the actions for the
/// caller. The closure may count its records or keep what a `show` gave, as a test does, so it sits
/// in a cell.
pub struct Recorded<F, A> {
    record: RefCell<F>,
    pub(crate) actions: Vec<A>,
}

impl<A, F: FnMut(&mut Ui<A>)> Recorded<F, A> {
    pub const fn new(record: F, actions: Vec<A>) -> Self {
        Self {
            record: RefCell::new(record),
            actions,
        }
    }
}

impl<A: 'static, F: FnMut(&mut Ui<A>)> App for Recorded<F, A> {
    type Action = A;

    fn update(&mut self, _: &Window, actions: vec::Drain<'_, A>, _: &mut Commands<A>) {
        self.actions.extend(actions);
    }

    fn record(&self, frame: Frame<'_, A>) {
        (self.record.borrow_mut())(UiParts::of_frame(frame));
    }
}
