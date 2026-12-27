//! [`SystemFacts`]: where a window is and what it fills, held between the events that change them.

use std::num::NonZeroU32;

use glam::{IVec2, UVec2};
use winit::window::Window as WinitWindow;

use crate::display::system_scale::SystemScale;
use crate::host::winit::native::{self, MonitorArea};
use crate::primitives::geometry::size::Size;
use crate::window::window_placement::WindowPlacement;

/// Where the window is and what it fills, asked of the windowing system: each answer is an X11
/// round trip, and the monitor's allocates. A trait so [`SystemFacts`] runs on a test's window, as
/// `Paced` does for pacing.
pub(super) trait FactsSource {
    /// The frame's top-left in the unit the desktop places windows in; `None` where the system
    /// tells none, as on Wayland.
    fn pos(&self) -> Option<IVec2>;
    fn fill(&self) -> ScreenFill;
    /// The monitor the window is on; `None` where it is on none yet.
    fn monitor(&self) -> Option<MonitorFacts>;
}

impl FactsSource for WinitWindow {
    fn pos(&self) -> Option<IVec2> {
        native::frame_pos(self)
    }

    fn fill(&self) -> ScreenFill {
        ScreenFill {
            maximized: self.is_maximized(),
            fullscreen: self.fullscreen().is_some(),
        }
    }

    fn monitor(&self) -> Option<MonitorFacts> {
        self.current_monitor().map(|monitor| MonitorFacts {
            area: MonitorArea::of(&monitor),
            refresh_millihertz: monitor.refresh_rate_millihertz().and_then(NonZeroU32::new),
        })
    }
}

/// Whether the window fills its screen, maximized or full screen, as the macOS green button makes
/// it: a rect it does not return to. macOS calls a full-screen window maximized too, a moment
/// after it fills the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ScreenFill {
    pub(super) maximized: bool,
    pub(super) fullscreen: bool,
}

impl ScreenFill {
    const fn is_normal(self) -> bool {
        !self.maximized && !self.fullscreen
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MonitorFacts {
    pub(super) area: MonitorArea,
    pub(super) refresh_millihertz: Option<NonZeroU32>,
}

/// The rect a window returns to from maximized or full screen: its own at the last frame it was
/// neither, or the one it opened with, as Qt's `saveGeometry` keeps it.
#[derive(Clone, Copy, Debug)]
struct NormalRect {
    /// The frame's top-left; `None` where the system tells none, or placed the window itself.
    pos: Option<IVec2>,
    /// The content in logical px, at the scale it had there; `None` where the system sized it.
    inner_size: Option<Size>,
}

/// How much of what is held an event has put in doubt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stale {
    Fresh,
    /// The fill alone, after a resize, which comes each frame of a drag.
    Fill,
    All,
}

#[derive(Clone, Copy, Debug)]
struct Held {
    pos: Option<IVec2>,
    fill: ScreenFill,
    monitor: Option<MonitorFacts>,
    stale: Stale,
}

impl Held {
    fn ask(source: &impl FactsSource) -> Self {
        Self {
            pos: source.pos(),
            fill: source.fill(),
            monitor: source.monitor(),
            stale: Stale::Fresh,
        }
    }

    /// These facts with what is stale asked again, and the monitor while there is none: Wayland
    /// names one only once the window shows, and sends no event of it.
    fn refreshed(self, source: &impl FactsSource) -> Self {
        let fill = match self.stale {
            Stale::All => return Self::ask(source),
            Stale::Fill => source.fill(),
            Stale::Fresh => self.fill,
        };
        Self {
            fill,
            monitor: self.monitor.or_else(|| source.monitor()),
            stale: Stale::Fresh,
            ..self
        }
    }
}

/// A window's facts, the one reader of its position, fill and monitor. A minimized window is asked
/// nothing, as Windows puts one at -32000 and calls it neither maximized nor full screen.
#[derive(Debug)]
pub(super) struct SystemFacts {
    /// `None` until the first read that asks.
    held: Option<Held>,
    normal: NormalRect,
    /// Whether the window was maximized when last not full screen, or opened so.
    maximized: bool,
}

/// What a frame reads of [`SystemFacts`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FrameFacts {
    /// Where the window sits, or returns to while it fills its screen, and whether it is maximized,
    /// or returns to that from full screen.
    pub(super) placement: WindowPlacement,
    /// The content size the window returns to, logical px; `None` where none is known.
    pub(super) restored_size: Option<Size>,
    pub(super) refresh_millihertz: Option<NonZeroU32>,
}

impl SystemFacts {
    /// The facts of a window that opened at `placement`, its content `inner_size` logical px.
    pub(super) const fn new(placement: WindowPlacement, inner_size: Option<Size>) -> Self {
        Self {
            held: None,
            normal: NormalRect {
                pos: placement.desktop_pos,
                inner_size,
            },
            maximized: placement.maximized,
        }
    }

    /// Ask for everything again: at each event that can move the window or change its monitor, a
    /// superset being safe and a missed one not. Wayland sends no `Moved` and no `Occluded`, so
    /// the pointer entering and the focus coming count too.
    pub(super) const fn invalidate(&mut self) {
        if let Some(held) = &mut self.held {
            held.stale = Stale::All;
        }
    }

    /// Ask for the fill again: a resize that moves the window sends its move too.
    pub(super) const fn note_resized(&mut self) {
        if let Some(held) = &mut self.held
            && matches!(held.stale, Stale::Fresh)
        {
            held.stale = Stale::Fill;
        }
    }

    /// The facts of a frame of a window whose content is `inner` physical px at `scale`, as large
    /// as it was before a minimize.
    pub(super) fn read(
        &mut self,
        source: &impl FactsSource,
        inner: UVec2,
        scale: SystemScale,
        minimized: bool,
    ) -> FrameFacts {
        if !minimized {
            let held = match self.held {
                Some(held) => held.refreshed(source),
                None => Held::ask(source),
            };
            self.held = Some(held);
            if !held.fill.fullscreen {
                self.maximized = held.fill.maximized;
            }
            if held.fill.is_normal() {
                let scale = scale.get();
                self.normal = NormalRect {
                    pos: held.pos,
                    inner_size: Some(Size::new(inner.x as f32 / scale, inner.y as f32 / scale)),
                };
            }
        }
        FrameFacts {
            placement: WindowPlacement {
                desktop_pos: self.return_pos(),
                maximized: self.maximized,
            },
            restored_size: self.normal.inner_size,
            refresh_millihertz: self
                .held
                .and_then(|held| held.monitor)
                .and_then(|monitor| monitor.refresh_millihertz),
        }
    }

    /// Where the window returns to: the normal rect's place, or its live one where that is unknown
    /// or its title bar shows on another monitor alone, so a window maximized on one reopens there.
    fn return_pos(&self) -> Option<IVec2> {
        let NormalRect { pos, inner_size } = self.normal;
        let Some(held) = self.held else {
            return pos;
        };
        let on_this_monitor = |&pos: &IVec2| {
            held.monitor.is_none_or(|monitor| {
                native::title_bar_reaches(pos, inner_size.map(|size| size.w), [monitor.area])
            })
        };
        pos.filter(on_this_monitor).or(held.pos)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::num::NonZeroU32;

    use glam::{IVec2, UVec2};

    use crate::display::system_scale::SystemScale;
    use crate::host::winit::native::MonitorArea;
    use crate::host::winit::native_window::system_facts::{
        FactsSource, FrameFacts, MonitorFacts, ScreenFill, SystemFacts,
    };
    use crate::primitives::geometry::size::Size;
    use crate::window::window_placement::WindowPlacement;

    const INNER: UVec2 = UVec2::new(1600, 1200);
    const NORMAL: ScreenFill = ScreenFill {
        maximized: false,
        fullscreen: false,
    };
    const MAXIMIZED: ScreenFill = ScreenFill {
        maximized: true,
        fullscreen: false,
    };
    const FULLSCREEN: ScreenFill = ScreenFill {
        maximized: false,
        fullscreen: true,
    };

    /// A full-screen window as macOS comes to call it.
    const ZOOMED_FULLSCREEN: ScreenFill = ScreenFill {
        maximized: true,
        fullscreen: true,
    };
    const UNPLACED: WindowPlacement = WindowPlacement {
        desktop_pos: None,
        maximized: false,
    };

    /// A window that answers what a test sets and counts what it is asked.
    #[derive(Debug)]
    struct Asked {
        pos: Option<IVec2>,
        fill: ScreenFill,
        monitor: Option<MonitorFacts>,
        /// How often the position, the fill and the monitor were asked.
        calls: Cell<[u32; 3]>,
    }

    impl Asked {
        fn at(x: i32, y: i32, fill: ScreenFill, monitor: impl Into<Option<MonitorFacts>>) -> Self {
            Self {
                pos: Some(IVec2::new(x, y)),
                fill,
                monitor: monitor.into(),
                calls: Cell::new([0; 3]),
            }
        }

        fn count(&self, asked: usize) {
            let mut calls = self.calls.get();
            calls[asked] += 1;
            self.calls.set(calls);
        }
    }

    impl FactsSource for Asked {
        fn pos(&self) -> Option<IVec2> {
            self.count(0);
            self.pos
        }

        fn fill(&self) -> ScreenFill {
            self.count(1);
            self.fill
        }

        fn monitor(&self) -> Option<MonitorFacts> {
            self.count(2);
            self.monitor
        }
    }

    /// A 2560 × 1440 monitor whose left edge is at `x`, refreshing at `hz`.
    fn monitor(x: i32, hz: u32) -> MonitorFacts {
        MonitorFacts {
            area: MonitorArea {
                at: IVec2::new(x, 0),
                size: IVec2::new(2560, 1440),
                scale: 1.0,
            },
            refresh_millihertz: NonZeroU32::new(hz * 1000),
        }
    }

    fn scale(scale: f32) -> SystemScale {
        SystemScale::new(scale).unwrap()
    }

    fn facts(pos: Option<(i32, i32)>, maximized: bool, size: Option<Size>, hz: u32) -> FrameFacts {
        FrameFacts {
            placement: WindowPlacement {
                desktop_pos: pos.map(IVec2::from),
                maximized,
            },
            restored_size: size,
            refresh_millihertz: NonZeroU32::new(hz * 1000),
        }
    }

    /// Windows moves a minimized window to -32000 and calls it neither maximized nor full screen.
    /// A minimized read asks nothing and answers what was held; the first after it asks again,
    /// and the place to return to is the one from before. One minimized from the start answers
    /// what it opened with.
    #[test]
    fn a_minimized_window_is_asked_nothing() {
        let opened = |maximized| WindowPlacement {
            desktop_pos: Some(IVec2::new(100, 50)),
            maximized,
        };
        let size = Some(Size::new(800.0, 600.0));
        let held = facts(Some((100, 50)), true, size, 60);
        let mut system = SystemFacts::new(opened(false), size);
        let open = Asked::at(-8, -8, MAXIMIZED, monitor(0, 60));
        assert_eq!(system.read(&open, INNER, scale(1.0), false), held);

        system.invalidate();
        let away = Asked::at(-32000, -32000, NORMAL, monitor(0, 60));
        for _ in 0..2 {
            assert_eq!(system.read(&away, INNER, scale(1.0), true), held);
        }
        assert_eq!(away.calls.get(), [0, 0, 0]);
        let back = Asked::at(-8, -8, MAXIMIZED, monitor(0, 60));
        assert_eq!(system.read(&back, INNER, scale(1.0), false), held);
        assert_eq!(back.calls.get(), [1, 1, 1], "asked again once shown");

        for maximized in [false, true] {
            let mut unread = SystemFacts::new(opened(maximized), size);
            assert_eq!(
                unread.read(&away, INNER, scale(1.0), true),
                facts(Some((100, 50)), maximized, size, 0),
                "minimized from the start"
            );
        }
        assert_eq!(away.calls.get(), [0, 0, 0]);
    }

    /// A window at (200, 100), 1600 × 1200 px at scale 2, is 800 × 600 and returns there from
    /// maximized and from full screen. Maximized on a monitor its title bar does not reach, it is
    /// placed by its live corner, with the size it returns to unchanged at that monitor's scale.
    /// Full screen, it is maximized only if it was before, whatever the system calls it.
    #[test]
    fn a_window_that_fills_its_screen_keeps_the_rect_it_returns_to() {
        let size = Some(Size::new(800.0, 600.0));
        let mut system = SystemFacts::new(UNPLACED, None);
        for (asked, at_scale, want) in [
            (
                Asked::at(200, 100, NORMAL, monitor(0, 60)),
                2.0,
                facts(Some((200, 100)), false, size, 60),
            ),
            (
                Asked::at(-8, -8, MAXIMIZED, monitor(0, 60)),
                2.0,
                facts(Some((200, 100)), true, size, 60),
            ),
            (
                Asked::at(0, 0, ZOOMED_FULLSCREEN, monitor(0, 60)),
                2.0,
                facts(Some((200, 100)), true, size, 60),
            ),
            (
                Asked::at(200, 100, NORMAL, monitor(0, 60)),
                2.0,
                facts(Some((200, 100)), false, size, 60),
            ),
            (
                Asked::at(0, 0, FULLSCREEN, monitor(0, 60)),
                2.0,
                facts(Some((200, 100)), false, size, 60),
            ),
            (
                Asked::at(0, 0, ZOOMED_FULLSCREEN, monitor(0, 60)),
                2.0,
                facts(Some((200, 100)), false, size, 60),
            ),
            (
                Asked::at(2552, -8, MAXIMIZED, monitor(2560, 144)),
                1.0,
                facts(Some((2552, -8)), true, size, 144),
            ),
            (
                Asked::at(0, 0, MAXIMIZED, None),
                2.0,
                facts(Some((200, 100)), true, size, 0),
            ),
        ] {
            system.invalidate();
            assert_eq!(
                system.read(&asked, INNER, scale(at_scale), false),
                want,
                "{asked:?}"
            );
        }

        let placed = WindowPlacement {
            desktop_pos: Some(IVec2::new(100, 50)),
            maximized: true,
        };
        assert_eq!(
            SystemFacts::new(placed, None).read(
                &Asked::at(-8, -8, MAXIMIZED, monitor(0, 60)),
                INNER,
                scale(2.0),
                false
            ),
            facts(Some((100, 50)), true, None, 60),
            "opened maximized with a place and no size asked for"
        );
        let mut unplaced = SystemFacts::new(UNPLACED, None);
        assert_eq!(
            unplaced.read(
                &Asked::at(-8, -8, MAXIMIZED, monitor(0, 60)),
                INNER,
                scale(2.0),
                false
            ),
            facts(Some((-8, -8)), true, None, 60),
            "opened maximized with no rect asked for"
        );
        assert_eq!(
            unplaced
                .read(
                    &Asked::at(0, 0, NORMAL, None),
                    UVec2::new(641, 361),
                    scale(2.0),
                    false
                )
                .restored_size,
            None,
            "nothing stale, so still maximized"
        );
        unplaced.note_resized();
        assert_eq!(
            unplaced
                .read(
                    &Asked::at(0, 0, NORMAL, None),
                    UVec2::new(641, 361),
                    scale(2.0),
                    false
                )
                .restored_size,
            Some(Size::new(320.5, 180.5)),
        );
    }

    /// A read asks for what is stale alone: everything at first and once invalidated, the fill
    /// after a resize, and nothing between. A monitor the system names late is asked for until
    /// it does.
    #[test]
    fn a_read_asks_only_for_what_is_stale() {
        let mut system = SystemFacts::new(UNPLACED, None);
        let mut asked = Asked::at(0, 0, NORMAL, None);
        let read = |system: &mut SystemFacts, asked: &Asked| {
            asked.calls.set([0; 3]);
            let facts = system.read(asked, INNER, scale(1.0), false);
            let hz = facts.refresh_millihertz.map_or(0, NonZeroU32::get) / 1000;
            (hz, asked.calls.get())
        };
        assert_eq!(read(&mut system, &asked), (0, [1, 1, 1]));
        assert_eq!(read(&mut system, &asked), (0, [0, 0, 1]));
        asked.monitor = Some(monitor(0, 144));
        assert_eq!(read(&mut system, &asked), (144, [0, 0, 1]));
        asked.monitor = Some(monitor(0, 60));
        assert_eq!(read(&mut system, &asked), (144, [0, 0, 0]));
        system.note_resized();
        assert_eq!(read(&mut system, &asked), (144, [0, 1, 0]));
        assert_eq!(read(&mut system, &asked), (144, [0, 0, 0]));
        system.invalidate();
        system.note_resized();
        assert_eq!(read(&mut system, &asked), (60, [1, 1, 1]));
        assert_eq!(read(&mut system, &asked), (60, [0, 0, 0]));
    }
}
