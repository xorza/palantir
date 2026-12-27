use palantir::{
    App, Assets, Button, Commands, Configure, Frame, HostHandle, Panel, SizeSpec, Text, Window,
    WindowSettings, WindowToken, WinitHost, WinitHostError, fmt,
};
use std::vec;

#[derive(Debug)]
struct Counter {
    clicks: u32,
}

#[derive(Debug)]
enum Action {
    Count,
}

impl Counter {
    fn new(_assets: Assets, _handle: HostHandle<Self>) -> Self {
        Self { clicks: 0 }
    }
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

    fn record(&mut self, frame: Frame<'_, Action>) {
        let ui = frame.begin(WindowSettings::default());
        Panel::vstack().gap(8.0).size(SizeSpec::HUG).show(ui, |ui| {
            // `fmt!` formats into the frame's text arena, no `String`.
            Text::new(fmt!(ui, "clicks: {}", self.clicks)).show(ui);
            Button::new()
                .label("click me")
                .show(ui)
                .on_click(ui, |_| Action::Count);
        });
    }
}

fn main() -> Result<(), WinitHostError> {
    WinitHost::builder(WindowToken(0))
        .title("counter")
        .build(Counter::new)?
        .run()
}
