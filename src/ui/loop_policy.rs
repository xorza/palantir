//! [`LoopPolicy`]: what becomes of an app that keeps its window running frames for nothing.

use std::fmt;

/// What a window does once it finds that the app keeps it running frames for nothing, the same in
/// every build. Set by [`WinitHostBuilder::loop_policy`](crate::WinitHostBuilder::loop_policy); a
/// headless host panics.
///
/// Four loops count, each the app's own error:
///
/// - An **idle loop**: the app asks for a frame in every frame, through
///   [`Recorder::request_repaint`](crate::widget::Recorder::request_repaint) or a
///   [`Recorder::request_repaint_after`](crate::widget::Recorder::request_repaint_after) shorter than one refresh, and
///   for 600 frames and 10 s records what it recorded before and paints nothing, while no other
///   window changes either, no key or button is held and [`App::is_busy`](crate::App::is_busy) is
///   false. A paint animation's own steps, as a caret's blink, neither count nor end it. An app that
///   waits for work says so through `is_busy`, and one that polls asks for a later frame. Only a
///   window on screen looks for it: a headless host runs the frames its caller asks for.
/// - A **relayout loop**: the last pass of each of 9 frames in a row asks for another, by
///   a layout that moves what the pass read, as
///   [`Recorder::tracked_size`](crate::widget::Recorder::tracked_size) tracks it, or a widget whose
///   content each pass changes, as the options of a radio group.
/// - A **hover loop**: what each of 9 frames in a row records moves another widget under the pointer.
/// - An **action loop**: in each of 9 frames in a row [`App::update`](crate::App::update) has sent
///   itself another action by the last of its 8 runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopPolicy {
    /// Panic with what loops, so the bug is found where it is written.
    #[default]
    Panic,
    /// Log one error for each loop. A relayout or a hover loop asks for no more frames, and an idle
    /// one runs on, at most at the display's rate. For an app that would rather waste power than end
    /// with a person's work unsaved.
    Log,
}

impl LoopPolicy {
    pub(crate) fn found(self, what: fmt::Arguments<'_>) {
        match self {
            Self::Panic => panic!("{what}"),
            Self::Log => log::error!("{what}"),
        }
    }
}
