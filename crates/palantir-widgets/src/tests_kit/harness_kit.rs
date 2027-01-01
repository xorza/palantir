//! [`HarnessKit`]: a window as this crate's tests set it up and drive it.

use crate::tests_kit::face::Face;
use crate::tests_kit::taking::{Shows, Takes, Taking};
use crate::tests_kit::words::Words;
use crate::theme::Theme;
use glam::{UVec2, Vec2};
use palantir_core::{Border, ColorScheme, Commands, Corners, TextShaper, Ui as AppUi, WidgetId};
use palantir_host::Harness;
use palantir_render::Drawn;
use std::convert::Infallible;
use std::time::Duration;

/// The `Ui` of a screen that gives no action unless it names one.
pub(crate) type Ui<A = Infallible> = AppUi<A>;

/// The dark stock theme with its text at 16 pt, which the tests work their text metrics out at, so
/// the stock size can move without them.
pub(crate) fn theme() -> Theme {
    let mut theme = Theme::stock(ColorScheme::Dark);
    theme.base.text.font_size = 16.0;
    theme
}

/// A window of `size` in [`theme`] and the mono face, whose metrics a test works out by hand.
pub(crate) fn mono(size: UVec2) -> Harness {
    acting(size)
}

/// [`mono`], whose records give `A`.
pub(crate) fn acting<A: 'static>(size: UVec2) -> Harness<A> {
    themed(size, theme())
}

/// [`acting`], in `theme`.
pub(crate) fn themed<A: 'static>(size: UVec2, theme: Theme) -> Harness<A> {
    let shaper = TextShaper::mono();
    dressed(
        Harness::builder(size).actions().shaper(shaper).build(),
        theme,
    )
}

/// `h`, in `theme`.
pub(crate) fn dressed<A: 'static>(mut h: Harness<A>, theme: Theme) -> Harness<A> {
    let theme = h.assets().load_theme(theme).expect("a theme that loads");
    h.edit_settings(|settings| *settings.theme_mut(ColorScheme::Dark) = theme);
    h
}

/// What an action of a test's app does to its state.
pub(crate) trait Moves<S> {
    fn apply(&self, state: &mut S);
}

/// The steps a test takes that are more than one call of [`Harness`].
pub(crate) trait HarnessKit<A: 'static> {
    /// Focus `id`, as an app's command does.
    fn focus(&mut self, id: WidgetId);

    /// A frame of `record`, and the actions it took: of the input since the last, by the rows the
    /// last recorded.
    fn frame_actions(&mut self, record: impl FnMut(&mut Ui<A>)) -> Vec<A>;

    /// A frame of an app that moves `state` by its actions and then shows it; the actions.
    fn frame_moving<S>(&mut self, state: &mut S, record: impl Shows<S, A>) -> Vec<A>
    where
        A: Moves<S>;

    /// A frame of `app` under this window's settings.
    fn frame_taking<S, T: Takes<S, A>, R: Shows<S, A>>(&mut self, app: &mut Taking<S, A, T, R>);

    /// What the last record of a frame of `record` returned.
    fn record_value<R>(&mut self, record: impl FnMut(&mut Ui<A>) -> R) -> R;

    /// A frame of `record`, and how many times it recorded: once, or twice where the first asked
    /// for another layout.
    fn count_passes(&mut self, record: impl FnMut(&mut Ui<A>)) -> u32;

    /// `frames` frames of `record`, the clock moving `dt` before each.
    fn run_frames(&mut self, frames: u32, dt: Duration, record: impl FnMut(&mut Ui<A>));

    /// The center of `id`, in the window.
    fn center(&self, id: WidgetId) -> Vec2;

    /// What the widget `id` itself drew, its children's draws left out.
    fn drawn_by(&self, id: WidgetId) -> Vec<Drawn>;

    /// The first box of one color the widget `id` itself drew.
    fn face(&self, id: WidgetId) -> Option<Face>;

    /// The one text the widget `id` and its children drew.
    fn words(&self, id: WidgetId) -> Words;

    /// The corners of the focus ring the widget `id` wears, or `None` where it wears none.
    fn ring(&self, id: WidgetId) -> Option<Corners>;
}

impl<A: 'static> HarnessKit<A> for Harness<A> {
    fn focus(&mut self, id: WidgetId) {
        self.command(|commands| commands.focus(id));
    }

    fn frame_actions(&mut self, record: impl FnMut(&mut Ui<A>)) -> Vec<A> {
        self.frame(record);
        self.take_actions()
    }

    fn frame_moving<S>(&mut self, state: &mut S, mut record: impl Shows<S, A>) -> Vec<A>
    where
        A: Moves<S>,
    {
        let mut app = Taking::new(
            (state, Vec::new()),
            |(state, taken), action: A, _: &mut Commands<A>| {
                action.apply(state);
                taken.push(action);
            },
            |ui: &mut Ui<A>, (state, _): &(&mut S, Vec<A>)| record(ui, state),
        );
        self.frame_taking(&mut app);
        app.state.1
    }

    fn frame_taking<S, T: Takes<S, A>, R: Shows<S, A>>(&mut self, app: &mut Taking<S, A, T, R>) {
        // An app says its settings at each record, so one with its own would undo the window's.
        self.edit_settings(|settings| app.settings.clone_from(settings));
        self.frame_app(app);
    }

    fn record_value<R>(&mut self, mut record: impl FnMut(&mut Ui<A>) -> R) -> R {
        let mut last = None;
        self.frame(|ui| last = Some(record(ui)));
        last.expect("a frame that recorded")
    }

    fn count_passes(&mut self, mut record: impl FnMut(&mut Ui<A>)) -> u32 {
        let mut passes = 0;
        self.frame(|ui| {
            passes += 1;
            record(ui);
        });
        passes
    }

    fn run_frames(&mut self, frames: u32, dt: Duration, mut record: impl FnMut(&mut Ui<A>)) {
        for _ in 0..frames {
            self.advance(dt);
            self.frame(&mut record);
        }
    }

    fn center(&self, id: WidgetId) -> Vec2 {
        self.rect(id).expect("an arranged widget").center()
    }

    fn drawn_by(&self, id: WidgetId) -> Vec<Drawn> {
        let mut drawn = self.drawn(id);
        drawn.retain(|draw| draw.by == id);
        drawn
    }

    fn face(&self, id: WidgetId) -> Option<Face> {
        self.drawn_by(id).iter().find_map(Face::read)
    }

    fn words(&self, id: WidgetId) -> Words {
        let mut words: Vec<_> = self.drawn(id).iter().filter_map(Words::read).collect();
        let only = words.pop().expect("a drawn text");
        assert_eq!(words, [], "one text alone");
        only
    }

    fn ring(&self, id: WidgetId) -> Option<Corners> {
        let ring = self.window().theme().focus_ring.clone();
        // The ring is its outer band, as wide as the theme says, over its inner one.
        let bands = [Border::new(ring.color, ring.width), ring.inner];
        let faces: Vec<_> = self.drawn_by(id).iter().filter_map(Face::read).collect();
        let [.., outer, inner] = faces[..] else {
            return None;
        };
        let worn = [outer, inner].map(|face| (face.fill.a, face.border, face.border_width));
        let want = bands.map(|band| (0, band.color.to_srgba8(), band.width));
        (worn == want).then_some(outer.corners)
    }
}

#[cfg(test)]
mod tests {
    use crate::tests_kit::harness_kit::{self, HarnessKit as _, Moves, Ui};
    use glam::UVec2;

    struct Add(u32);

    impl Moves<u32> for Add {
        fn apply(&self, state: &mut u32) {
            *state += self.0;
        }
    }

    /// A frame that moves a state runs under the window's settings, as one that moves none.
    #[test]
    fn a_moving_frame_keeps_the_windows_theme() {
        let mut theme = harness_kit::theme();
        theme.base.text.font_size = 31.0;
        let mut h = harness_kit::themed::<Add>(UVec2::new(100, 100), theme);
        let size = |ui: &mut Ui<Add>| ui.theme().text.font_size;
        assert_eq!(h.record_value(size), 31.0);
        let mut moved = 0.0;
        h.frame_moving(&mut 0, |ui, _| moved = size(ui));
        assert_eq!(moved, 31.0);
    }
}
