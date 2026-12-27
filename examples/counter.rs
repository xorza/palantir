use palantir::{
    App, Assets, Button, Configure, Frame, HostHandle, Panel, SizeSpec, Text, WindowSettings,
    WindowToken, WinitHost, WinitHostError, fmt,
};
use std::convert::Infallible;

#[derive(Debug)]
struct Counter {
    clicks: u32,
}

impl Counter {
    fn new(_assets: Assets, _handle: HostHandle<Self>) -> Self {
        Self { clicks: 0 }
    }
}

impl App for Counter {
    type Action = Infallible;

    fn record(&mut self, frame: Frame<'_, Infallible>) {
        let ui = frame.begin(WindowSettings::default());
        Panel::vstack().gap(8.0).size(SizeSpec::HUG).show(ui, |ui| {
            // `fmt!` formats into the frame's text arena, no `String`.
            Text::new(fmt!(ui, "clicks: {}", self.clicks)).show(ui);
            if Button::new().label("click me").show(ui).clicked() {
                self.clicks += 1;
            }
        });
    }
}

fn main() -> Result<(), WinitHostError> {
    WinitHost::builder(WindowToken(0))
        .title("counter")
        .build(Counter::new)?
        .run()
}
