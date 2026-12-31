//! The pages, and what each keeps.

use palantir::Assets;

use crate::app::{Showcase, Ui};

pub(crate) mod clip;
pub(crate) mod colors;
pub(crate) mod containers;
pub(crate) mod controls;
pub(crate) mod custom_widget;
pub(crate) mod dock;
pub(crate) mod effects;
pub(crate) mod focus;
pub(crate) mod gpu_view;
pub(crate) mod gradients;
pub(crate) mod home;
pub(crate) mod icons;
pub(crate) mod images;
pub(crate) mod materials;
pub(crate) mod motion;
pub(crate) mod overlays;
pub(crate) mod scroll;
pub(crate) mod shadows;
pub(crate) mod shapes;
pub(crate) mod sizing;
pub(crate) mod strokes;
pub(crate) mod tabs;
pub(crate) mod text;
pub(crate) mod text_input;
pub(crate) mod windows;

#[derive(Debug)]
pub(crate) struct Page {
    /// Where the rail lists it. Home has none, as the app's name opens it.
    pub(crate) group: Option<Group>,
    pub(crate) name: &'static str,
    pub(crate) sentence: &'static str,
    pub(crate) show: fn(&mut Ui, &Showcase),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Group {
    Widgets,
    Input,
    Layout,
    Paint,
    Runtime,
}

impl Group {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Widgets => "Widgets",
            Self::Input => "Input",
            Self::Layout => "Layout",
            Self::Paint => "Paint",
            Self::Runtime => "Runtime",
        }
    }
}

pub(crate) const HOME: usize = 0;

/// In the order of the rail, the pages of a group together.
pub(crate) const PAGES: [Page; 25] = [
    Page {
        group: None,
        name: "Home",
        sentence: "",
        show: home::show,
    },
    Page {
        group: Some(Group::Widgets),
        name: "Controls",
        sentence: "What a person sets, picks and presses.",
        show: controls::show,
    },
    Page {
        group: Some(Group::Widgets),
        name: "Colors",
        sentence: "A picker, its parts, and the button that opens it.",
        show: colors::show,
    },
    Page {
        group: Some(Group::Widgets),
        name: "Tabs",
        sentence: "One page of many, and a strip of what is open.",
        show: tabs::show,
    },
    Page {
        group: Some(Group::Widgets),
        name: "Dock",
        sentence: "Panes that a person splits, joins and resizes.",
        show: dock::show,
    },
    Page {
        group: Some(Group::Widgets),
        name: "Custom widget",
        sentence: "A widget of your own, from the parts palantir's are made of.",
        show: custom_widget::show,
    },
    Page {
        group: Some(Group::Widgets),
        name: "Overlays",
        sentence: "Menus, popups, dialogs and tooltips, which float over the page.",
        show: overlays::show,
    },
    Page {
        group: Some(Group::Input),
        name: "Text input",
        sentence: "Fields, what an edit reports, and typing through an input method.",
        show: text_input::show,
    },
    Page {
        group: Some(Group::Input),
        name: "Focus & keyboard",
        sentence: "Where the keys go, and how Tab and the arrows move that.",
        show: focus::show,
    },
    Page {
        group: Some(Group::Layout),
        name: "Sizing & spacing",
        sentence: "How wide a widget gets, and what is left around it.",
        show: sizing::show,
    },
    Page {
        group: Some(Group::Layout),
        name: "Containers",
        sentence: "Stacks, a canvas, lines that wrap, and a grid.",
        show: containers::show,
    },
    Page {
        group: Some(Group::Layout),
        name: "Text",
        sentence: "Faces, wrapping, a font of your own, and the letter under the pointer.",
        show: text::show,
    },
    Page {
        group: Some(Group::Layout),
        name: "Clip & transform",
        sentence: "What a panel cuts off, and how it moves and scales all it holds.",
        show: clip::show,
    },
    Page {
        group: Some(Group::Layout),
        name: "Scroll & zoom",
        sentence: "A list, a wide board that zooms, and halves that resize.",
        show: scroll::show,
    },
    Page {
        group: Some(Group::Paint),
        name: "Shapes",
        sentence: "Rectangles, circles and triangles, and a mesh of your own points.",
        show: shapes::show,
    },
    Page {
        group: Some(Group::Paint),
        name: "Strokes",
        sentence: "Lines and curves, their joins, caps, dashes and colors.",
        show: strokes::show,
    },
    Page {
        group: Some(Group::Paint),
        name: "Gradients",
        sentence: "Along a line, out from a point, and around one.",
        show: gradients::show,
    },
    Page {
        group: Some(Group::Paint),
        name: "Shadows",
        sentence: "Drop and inset shadows, on a shape or on any widget.",
        show: shadows::show,
    },
    Page {
        group: Some(Group::Paint),
        name: "Materials",
        sentence: "Blur, frost and glass that bends: what a pane does to the picture under it.",
        show: materials::show,
    },
    Page {
        group: Some(Group::Paint),
        name: "Effects",
        sentence: "Drawings the GPU works out pixel by pixel, from a function you write.",
        show: effects::show,
    },
    Page {
        group: Some(Group::Paint),
        name: "Icons",
        sentence: "SVGs drawn sharp at any size, their color, and the pointer's own shapes.",
        show: icons::show,
    },
    Page {
        group: Some(Group::Paint),
        name: "Images",
        sentence: "How an image fits its box, how it is made larger and smaller, and one too large for a frame.",
        show: images::show,
    },
    Page {
        group: Some(Group::Runtime),
        name: "Motion",
        sentence: "Values that ease to where they go, drags, and drawings that turn by themselves.",
        show: motion::show,
    },
    Page {
        group: Some(Group::Runtime),
        name: "GPU view",
        sentence: "A picture your own GPU code draws, inside the page.",
        show: gpu_view::show,
    },
    Page {
        group: Some(Group::Runtime),
        name: "App & windows",
        sentence: "Two windows over one state, a thread that wakes them, and a close the app answers.",
        show: windows::show,
    },
];

/// What each page keeps.
#[derive(Debug)]
pub(crate) struct Pages {
    pub(crate) controls: controls::State,
    pub(crate) colors: colors::State,
    pub(crate) tabs: tabs::State,
    pub(crate) dock: dock::State,
    pub(crate) custom_widget: custom_widget::State,
    pub(crate) overlays: overlays::State,
    pub(crate) text_input: text_input::State,
    pub(crate) focus: focus::State,
    pub(crate) sizing: sizing::State,
    pub(crate) containers: containers::State,
    pub(crate) text: text::State,
    pub(crate) clip: clip::State,
    pub(crate) scroll: scroll::State,
    pub(crate) shapes: shapes::State,
    pub(crate) strokes: strokes::State,
    pub(crate) gradients: gradients::State,
    pub(crate) shadows: shadows::State,
    pub(crate) materials: materials::State,
    pub(crate) effects: effects::State,
    pub(crate) icons: icons::State,
    pub(crate) images: images::State,
    pub(crate) motion: motion::State,
    pub(crate) gpu_view: gpu_view::State,
    pub(crate) windows: windows::State,
}

impl Pages {
    pub(crate) fn load(assets: &mut Assets) -> Self {
        Self {
            controls: controls::State::default(),
            colors: colors::State::default(),
            tabs: tabs::State::default(),
            dock: dock::State::default(),
            custom_widget: custom_widget::State::default(),
            overlays: overlays::State::default(),
            text_input: text_input::State::default(),
            focus: focus::State::default(),
            sizing: sizing::State::default(),
            containers: containers::State::default(),
            text: text::State::load(assets),
            clip: clip::State::default(),
            scroll: scroll::State::default(),
            shapes: shapes::State::default(),
            strokes: strokes::State::default(),
            gradients: gradients::State::default(),
            shadows: shadows::State::default(),
            materials: materials::State::default(),
            effects: effects::State::load(assets),
            icons: icons::State::load(assets),
            images: images::State::load(assets),
            motion: motion::State::default(),
            gpu_view: gpu_view::State::default(),
            windows: windows::State::default(),
        }
    }
}

/// The pages with `text` in their name or their sentence. Home is not one of them, as it only leads to
/// the others.
pub(crate) fn found(text: &str) -> impl DoubleEndedIterator<Item = usize> {
    PAGES
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(move |(idx, page)| {
            (holds(page.name, text) || holds(page.sentence, text)).then_some(idx)
        })
}

/// Whether `part` is in `text`, whatever the case of its ASCII letters. It allocates nothing, as each
/// frame asks it of every page.
fn holds(text: &str, part: &str) -> bool {
    let mut parts = text.as_bytes().windows(part.len().max(1));
    part.is_empty() || parts.any(|window| window.eq_ignore_ascii_case(part.as_bytes()))
}

/// The place of the page called `name`.
pub(crate) fn named(name: &str) -> usize {
    let page = PAGES.iter().position(|page| page.name == name);
    page.expect("a page has the name")
}
