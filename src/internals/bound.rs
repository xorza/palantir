//! A widget over a value, run as an app whose action is the value's next one.

use crate::ui::Ui;
use crate::ui::app::App;
use crate::ui::commands::Commands;
use crate::ui::frame::Frame;
use crate::ui::window::Window;
use std::vec;

#[derive(Debug)]
pub(crate) struct Bound<T, F> {
    pub(crate) value: T,
    show: F,
}

impl<T: 'static, F: Fn(&mut Ui<T>, &T)> Bound<T, F> {
    pub(crate) const fn new(value: T, show: F) -> Self {
        Self { value, show }
    }
}

impl<T: 'static, F: Fn(&mut Ui<T>, &T)> App for Bound<T, F> {
    type Action = T;

    fn update(&mut self, _: &Window, actions: vec::Drain<'_, T>, _: &mut Commands<T>) {
        if let Some(value) = actions.last() {
            self.value = value;
        }
    }

    fn record(&mut self, frame: Frame<'_, T>) {
        (self.show)(frame.keep(), &self.value);
    }
}
