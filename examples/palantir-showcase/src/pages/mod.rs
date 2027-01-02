//! The pages, and what each keeps.

use palantir::Assets;

use crate::app::{Action, Showcase, Ui};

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
        show: |ui, app| {
            ui.map(Action::Controls, |ui| {
                controls::show(ui, &app.pages.controls, &app.look);
            });
        },
    },
    Page {
        group: Some(Group::Widgets),
        name: "Colors",
        sentence: "A picker, its parts, and the button that opens it.",
        show: |ui, app| ui.map(Action::Colors, |ui| colors::show(ui, &app.pages.colors)),
    },
    Page {
        group: Some(Group::Widgets),
        name: "Tabs",
        sentence: "One page of many, and a strip of what is open.",
        show: |ui, app| ui.map(Action::Tabs, |ui| tabs::show(ui, &app.pages.tabs)),
    },
    Page {
        group: Some(Group::Widgets),
        name: "Dock",
        sentence: "Panes that a person splits, joins and resizes.",
        show: |ui, app| ui.map(Action::Dock, |ui| dock::show(ui, &app.pages.dock)),
    },
    Page {
        group: Some(Group::Widgets),
        name: "Custom widget",
        sentence: "A widget of your own, from the parts palantir's are made of.",
        show: |ui, app| {
            ui.map(Action::CustomWidget, |ui| {
                custom_widget::show(ui, &app.pages.custom_widget);
            });
        },
    },
    Page {
        group: Some(Group::Widgets),
        name: "Overlays",
        sentence: "Menus, popups, dialogs and tooltips, which float over the page.",
        show: |ui, app| {
            ui.map(Action::Overlays, |ui| {
                overlays::show(ui, &app.pages.overlays, &app.look);
            });
        },
    },
    Page {
        group: Some(Group::Input),
        name: "Text input",
        sentence: "Fields, what an edit reports, and typing through an input method.",
        show: |ui, app| {
            ui.map(Action::TextInput, |ui| {
                text_input::show(ui, &app.pages.text_input);
            });
        },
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
        show: |ui, app| ui.map(Action::Sizing, |ui| sizing::show(ui, &app.pages.sizing)),
    },
    Page {
        group: Some(Group::Layout),
        name: "Containers",
        sentence: "Stacks, a canvas, lines that wrap, and a grid.",
        show: |ui, app| {
            ui.map(Action::Containers, |ui| {
                containers::show(ui, &app.pages.containers);
            });
        },
    },
    Page {
        group: Some(Group::Layout),
        name: "Text",
        sentence: "Faces, wrapping, a font of your own, and the letter under the pointer.",
        show: |ui, app| ui.map(Action::Text, |ui| text::show(ui, &app.pages.text)),
    },
    Page {
        group: Some(Group::Layout),
        name: "Clip & transform",
        sentence: "What a panel cuts off, and how it moves and scales all it holds.",
        show: |ui, app| ui.map(Action::Clip, |ui| clip::show(ui, &app.pages.clip)),
    },
    Page {
        group: Some(Group::Layout),
        name: "Scroll & zoom",
        sentence: "A list, a wide board that zooms, and halves that resize.",
        show: |ui, app| ui.map(Action::Scroll, |ui| scroll::show(ui, &app.pages.scroll)),
    },
    Page {
        group: Some(Group::Paint),
        name: "Shapes",
        sentence: "Rectangles, circles and triangles, and a mesh of your own points.",
        show: |ui, app| ui.map(Action::Shapes, |ui| shapes::show(ui, &app.pages.shapes)),
    },
    Page {
        group: Some(Group::Paint),
        name: "Strokes",
        sentence: "Lines and curves, their joins, caps, dashes and colors.",
        show: |ui, app| ui.map(Action::Strokes, |ui| strokes::show(ui, &app.pages.strokes)),
    },
    Page {
        group: Some(Group::Paint),
        name: "Gradients",
        sentence: "Along a line, out from a point, and around one.",
        show: |ui, app| {
            ui.map(Action::Gradients, |ui| {
                gradients::show(ui, &app.pages.gradients);
            });
        },
    },
    Page {
        group: Some(Group::Paint),
        name: "Shadows",
        sentence: "Drop and inset shadows, on a shape or on any widget.",
        show: |ui, app| ui.map(Action::Shadows, |ui| shadows::show(ui, &app.pages.shadows)),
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
        show: |ui, app| ui.map(Action::Effects, |ui| effects::show(ui, &app.pages.effects)),
    },
    Page {
        group: Some(Group::Paint),
        name: "Icons",
        sentence: "SVGs drawn sharp at any size, their color, and the pointer's own shapes.",
        show: |ui, app| ui.map(Action::Icons, |ui| icons::show(ui, &app.pages.icons)),
    },
    Page {
        group: Some(Group::Paint),
        name: "Images",
        sentence: "How an image fits its box, how it is made larger and smaller, and one too large for a frame.",
        show: |ui, app| ui.map(Action::Images, |ui| images::show(ui, &app.pages.images)),
    },
    Page {
        group: Some(Group::Runtime),
        name: "Motion",
        sentence: "Values that ease to where they go, drags, and drawings that turn by themselves.",
        show: |ui, app| ui.map(Action::Motion, |ui| motion::show(ui, &app.pages.motion)),
    },
    Page {
        group: Some(Group::Runtime),
        name: "GPU view",
        sentence: "A picture your own GPU code draws, inside the page.",
        show: |ui, app| {
            ui.map(Action::GpuView, |ui| {
                gpu_view::show(ui, &app.pages.gpu_view);
            });
        },
    },
    Page {
        group: Some(Group::Runtime),
        name: "App & windows",
        sentence: "Two windows over one state, a thread that wakes them, and a close the app answers.",
        show: |ui, app| ui.map(Action::Windows, |ui| windows::show(ui, &app.pages.windows)),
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
            gpu_view: gpu_view::State::load(assets),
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
