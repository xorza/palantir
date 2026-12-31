//! [`PageStates`]: what each page keeps.

use std::cell::RefCell;
use std::rc::Rc;

use crate::pages::clip;
use crate::pages::colors;
use crate::pages::containers;
use crate::pages::controls;
use crate::pages::custom_widget;
use crate::pages::dock;
use crate::pages::focus;
use crate::pages::gpu_view;
use crate::pages::gradients;
use crate::pages::icons;
use crate::pages::images;
use crate::pages::materials;
use crate::pages::motion;
use crate::pages::overlays;
use crate::pages::scroll;
use crate::pages::shadows;
use crate::pages::shapes;
use crate::pages::sizing;
use crate::pages::strokes;
use crate::pages::tabs;
use crate::pages::text;
use crate::pages::text_input;

/// What the pages keep, in the order of the rail. Each type's fields are private to its page.
#[derive(Debug, Default)]
pub(crate) struct PageStates {
    pub(crate) controls: controls::State,
    pub(crate) colors: colors::State,
    pub(crate) tabs: tabs::State,
    pub(crate) dock: dock::State,
    pub(crate) custom_widget: custom_widget::State,
    pub(crate) overlays: overlays::State,
    pub(crate) text_input: text_input::Page,
    pub(crate) focus: focus::State,
    pub(crate) sizing: sizing::Playground,
    pub(crate) containers: containers::WrapKnobs,
    pub(crate) text: text::State,
    pub(crate) clip_transform: clip::TransformKnobs,
    pub(crate) clip_live: clip::LiveClip,
    pub(crate) scroll: scroll::State,
    pub(crate) shapes: shapes::LiveTriangle,
    pub(crate) strokes: strokes::LiveStroke,
    pub(crate) gradients: gradients::LiveGradient,
    pub(crate) shadows: shadows::LiveShadow,
    pub(crate) materials: materials::LiveBackdrop,
    pub(crate) icons: icons::LiveIcon,
    pub(crate) images: images::LiveImage,
    pub(crate) motion_bars: motion::Bars,
    pub(crate) motion_cards: motion::Cards,
    pub(crate) motion_repeats: motion::Repeats,
    pub(crate) gpu_view: Rc<RefCell<gpu_view::Cube>>,
}
