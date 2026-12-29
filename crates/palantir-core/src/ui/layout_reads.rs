//! [`LayoutReads`]: what a record pass took from the layout before it, checked against its own.

use std::any::Any;
use std::fmt;

use glam::Vec2;

use crate::primitives::identity::widget_id::WidgetId;
use crate::ui::window::Window;

/// How far, in logical px, a widget may stand from where a pass took it to be with nothing to record
/// again: a center is a difference of two places on the surface, which an `f32` holds to 1/128 px at
/// 100,000 px, so a widget that moves with its base rounds apart by that much. A 32nd of a pixel
/// does not show.
const PLACE_SLACK: f32 = 1.0 / 32.0;

/// What this pass took from the layout before it that its own layout may leave false. Cleared as a
/// pass opens, capacity kept. At most one list a pair of types a widget tracks, each with a read a
/// widget made, and one center a widget that something is drawn to.
#[derive(Default)]
pub(crate) struct LayoutReads {
    tracked: Vec<Box<dyn ReadList>>,
    centers: Vec<CenterRead>,
}

// Manual: a `dyn ReadList` has no `Debug`; the counts are the shape worth reporting.
impl fmt::Debug for LayoutReads {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LayoutReads")
            .field("tracked", &self.tracked.len())
            .field("centers", &self.centers.len())
            .finish()
    }
}

/// The reads of one pair of props and value, whatever the types.
trait ReadList: Any {
    fn clear(&mut self);
    fn is_stale(&self, window: &Window) -> bool;
}

/// What `read` gave of `props`.
struct TrackedRead<P, T> {
    props: P,
    read: fn(&P, &Window) -> T,
    value: T,
}

impl<P: 'static, T: PartialEq + 'static> ReadList for Vec<TrackedRead<P, T>> {
    fn clear(&mut self) {
        self.clear();
    }

    fn is_stale(&self, window: &Window) -> bool {
        self.iter()
            .any(|tracked| (tracked.read)(&tracked.props, window) != tracked.value)
    }
}

/// Where the pass took `widget` to stand in `within`; `None` where it did not know.
#[derive(Clone, Copy, Debug)]
struct CenterRead {
    widget: WidgetId,
    within: WidgetId,
    center: Option<Vec2>,
}

impl LayoutReads {
    pub(crate) fn clear(&mut self) {
        for list in &mut self.tracked {
            list.clear();
        }
        self.centers.clear();
    }

    /// Note that `read` gave `value` of `props`.
    pub(crate) fn track<P: 'static, T: PartialEq + 'static>(
        &mut self,
        props: P,
        read: fn(&P, &Window) -> T,
        value: T,
    ) {
        let tracked = TrackedRead { props, read, value };
        for list in &mut self.tracked {
            let list: &mut dyn Any = list.as_mut();
            if let Some(list) = list.downcast_mut::<Vec<TrackedRead<P, T>>>() {
                list.push(tracked);
                return;
            }
        }
        self.tracked.push(Box::new(vec![tracked]));
    }

    pub(crate) fn center(&mut self, widget: WidgetId, within: WidgetId, center: Option<Vec2>) {
        self.centers.push(CenterRead {
            widget,
            within,
            center,
        });
    }

    /// Whether the layout `window` now holds leaves any of them false. Compared exactly, as the next
    /// pass reads the same values, but for a center ([`PLACE_SLACK`]).
    pub(crate) fn is_stale(&self, window: &Window) -> bool {
        self.tracked.iter().any(|list| list.is_stale(window))
            || self.centers.iter().any(|read| read.is_stale(window))
    }
}

impl CenterRead {
    /// A widget the layout does not hold stands nowhere else.
    fn is_stale(self, window: &Window) -> bool {
        window
            .parts
            .input
            .arranged
            .center_in(self.widget, self.within)
            .is_some_and(|now| {
                self.center
                    .is_none_or(|taken| (now - taken).abs().max_element() > PLACE_SLACK)
            })
    }
}
