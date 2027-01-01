//! [`Taking`]: an app of a state and two closures.

use crate::tests_kit::harness_kit::Ui;
use palantir_core::{App, Commands, Frame, Window, WindowSettings};
use std::cell::RefCell;
use std::marker::PhantomData;
use std::vec;

/// What a test's app does to its state with an action.
pub(crate) trait Takes<S, A>: FnMut(&mut S, A, &mut Commands<A>) {}

impl<S, A, F> Takes<S, A> for F where F: FnMut(&mut S, A, &mut Commands<A>) {}

/// What a test's app shows of its state.
pub(crate) trait Shows<S, A>: FnMut(&mut Ui<A>, &S) {}

impl<S, A, F> Shows<S, A> for F where F: FnMut(&mut Ui<A>, &S) {}

/// An app that `take`s each action into its `state` and then `record`s it, under the settings of the
/// window [`frame_taking`](crate::tests_kit::harness_kit::HarnessKit::frame_taking) runs it in.
pub(crate) struct Taking<S, A, T, R> {
    pub(crate) state: S,
    pub(crate) settings: WindowSettings,
    take: T,
    record: RefCell<R>,
    action: PhantomData<A>,
}

impl<S, A: 'static, T: Takes<S, A>, R: Shows<S, A>> Taking<S, A, T, R> {
    pub(crate) fn new(state: S, take: T, record: R) -> Self {
        Self {
            state,
            settings: WindowSettings::default(),
            take,
            record: RefCell::new(record),
            action: PhantomData,
        }
    }
}

impl<S, A: 'static, T: Takes<S, A>, R: Shows<S, A>> App for Taking<S, A, T, R> {
    type Action = A;

    fn update(&mut self, _: &Window, actions: vec::Drain<'_, A>, commands: &mut Commands<A>) {
        for action in actions {
            (self.take)(&mut self.state, action, commands);
        }
    }

    fn record(&self, frame: Frame<'_, A>) {
        let ui = frame.begin(self.settings.clone());
        (self.record.borrow_mut())(ui, &self.state);
    }
}
