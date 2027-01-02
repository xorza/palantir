use std::vec;

use palantir::{
    App, Button, Commands, Frame, Panel, Text, Window, WindowSettings, WindowToken, WinitHost,
    WinitHostError, fmt,
};

#[derive(Debug)]
struct Counter {
    clicks: u32,
}

#[derive(Debug)]
enum Action {
    Count,
}

impl App for Counter {
    type Action = Action;

    fn update(&mut self, _: &Window, actions: vec::Drain<'_, Action>, _: &mut Commands<Action>) {
        for action in actions {
            match action {
                Action::Count => self.clicks += 1,
            }
        }
    }

    fn record(&self, frame: Frame<'_, Action>) {
        let ui = frame.begin(WindowSettings::default());
        Panel::vstack().gap(8.0).show(ui, |ui| {
            // `fmt!` formats into the frame's text arena, no `String`.
            Text::new(fmt!(ui, "clicks: {}", self.clicks)).show(ui);
            Button::new("click me")
                .show(ui)
                .on_click(ui, |_| Action::Count);
        });
    }
}

fn main() -> Result<(), WinitHostError> {
    WinitHost::builder(WindowToken(0))
        .title("counter")
        .build(|_assets, _host| Ok(Counter { clicks: 0 }))?
        .run()
}
