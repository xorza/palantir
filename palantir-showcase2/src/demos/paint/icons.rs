//! Icons: a toolbar of four, each an SVG drawn into the texture at the very size it shows at.

use palantir::{
    Align, Configure, IconHandle, IconPaint, IconSet, IconTable, Panel, RgbaF32, Shape, Sizing,
    Text, Ui, WidgetId,
};

use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage::inspector::{Inspector, Number};
use crate::stage::{self, Demo, Preset};

/// A diskette: flat fills over a vertical gradient, inside a clip path.
const SAVE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<defs>
<linearGradient id="b" x1="0" y1="0" x2="0" y2="1">
<stop offset="0" stop-color="#5b9cf8"/><stop offset="1" stop-color="#1b4fa8"/>
</linearGradient>
<clipPath id="c"><rect x="2" y="2" width="20" height="20" rx="2.5"/></clipPath>
</defs>
<g clip-path="url(#c)">
<path d="M2 4a2 2 0 0 1 2-2h13l5 5v13a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2Z" fill="url(#b)"/>
<rect x="7" y="2" width="10" height="7" fill="#e8eefc"/>
<rect x="13" y="3" width="2" height="5" fill="#31456b"/>
<rect x="6" y="13" width="12" height="9" fill="#f7faff"/>
<rect x="8" y="15.5" width="8" height="1.4" fill="#9fb4d8"/>
<rect x="8" y="18" width="8" height="1.4" fill="#9fb4d8"/>
</g></svg>"##;

/// A folder with a radial gradient and a soft drop shadow. The filter case: 10-20x the raster cost
/// of the others, paid on the frame that first draws each size.
const FOLDER_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<defs>
<filter id="s" x="-40%" y="-40%" width="180%" height="180%">
<feGaussianBlur in="SourceAlpha" stdDeviation="0.7"/><feOffset dy="0.7" result="o"/>
<feMerge><feMergeNode in="o"/><feMergeNode in="SourceGraphic"/></feMerge>
</filter>
<radialGradient id="g" cx="35%" cy="28%" r="85%">
<stop offset="0" stop-color="#ffdc93"/><stop offset="1" stop-color="#e08a1f"/>
</radialGradient>
</defs>
<g filter="url(#s)">
<path d="M3 6a2 2 0 0 1 2-2h4.5l2 2H19a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z" fill="url(#g)"/>
<path d="M3 18.2 6.2 11H22l-3.2 7.2Z" fill="#ffefcb"/>
</g></svg>"##;

/// A single-color outline: marked tintable, so it takes a shape's full tint, not only its alpha.
const NEW_FILE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<path d="M6 2h8l5 5v15H6Z" fill="none" stroke="#fff" stroke-width="1.8" stroke-linejoin="round"/>
<path d="M14 2v5h5" fill="none" stroke="#fff" stroke-width="1.8" stroke-linejoin="round"/>
<path d="M12 11v7M8.5 14.5h7" fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round"/>
</svg>"##;

/// A 2:1 artwork, so `Contain` has an aspect ratio to preserve.
const WIDE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 16">
<rect width="32" height="16" rx="3" fill="#2b3c5e"/>
<circle cx="8" cy="8" r="4" fill="#6ee7c8"/><circle cx="20" cy="8" r="4" fill="#f0a5d0"/>
<rect x="26" y="4" width="3" height="8" rx="1.5" fill="#facc15"/>
</svg>"##;

const NAMES: [&str; 4] = ["new file", "folder", "save", "wide"];
const SVGS: [&str; 4] = [NEW_FILE_SVG, FOLDER_SVG, SAVE_SVG, WIDE_SVG];
const AMBER: RgbaF32 = RgbaF32::hex(0xf59e0b);

#[derive(Debug)]
pub(crate) struct Icons {
    size: f32,
    tint: RgbaF32,
    alpha: f32,
    gray: bool,
}

impl Default for Icons {
    fn default() -> Self {
        Self {
            size: 96.0,
            tint: AMBER,
            alpha: 1.0,
            gray: false,
        }
    }
}

impl Demo for Icons {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Paint,
            seen_in: &[],
            apis: &[
                api!(type IconTable),
                api!(Ui::load_icons as fn(&Ui, IconTable) -> IconSet),
                api!(IconSet::by_name),
                api!(IconPaint::tint),
                api!(IconPaint::desaturate),
            ],
        }),
        label: "Icons",
        blurb: "SVGs drawn anew at each size they show at, never scaled, so an edge stays exact at 16 px and at 160.",
        gestures: &[],
        source: source!("src/demos/paint/icons.rs"),
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Large",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Toolbar",
            set: |d| {
                *d = Self {
                    size: 24.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Small",
            set: |d| {
                *d = Self {
                    size: 16.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Teal",
            set: |d| {
                *d = Self {
                    tint: RgbaF32::hex(0x2a9d8f),
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Faded",
            set: |d| {
                *d = Self {
                    alpha: 0.4,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Disabled",
            set: |d| {
                *d = Self {
                    alpha: 0.5,
                    gray: true,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&mut self, inspector: &mut Inspector<'_>) {
        let size = Number {
            range: 12.0..=160.0,
            step: 1.0,
            unit: " px",
        };
        let share = Number {
            range: 0.0..=1.0,
            step: 0.05,
            unit: "",
        };
        inspector.number("size", &mut self.size, size);
        inspector.color("tint", &mut self.tint);
        inspector.number("alpha", &mut self.alpha, share);
        inspector.flag("gray", &mut self.gray);
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, k: Kit) {
        let icons = loaded(ui);
        Panel::wrap_hstack()
            .gap(24.0)
            .line_gap(24.0)
            .margin(16.0)
            .show(ui, |ui| {
                for (icon, name) in icons.into_iter().zip(NAMES) {
                    let paint = IconPaint::new(icon)
                        .tint(self.tint.with_alpha(self.alpha))
                        .desaturate(self.gray);
                    tile(ui, k, name, self.size, paint);
                }
            });
    }
}

fn tile(ui: &mut Ui, k: Kit, name: &'static str, size: f32, paint: IconPaint) {
    Panel::vstack()
        .id_salt(name)
        .min_size((56.0, 0.0))
        .gap(M.space.sm)
        .child_align(Align::CENTER)
        .show(ui, |ui| {
            Panel::canvas()
                .size((Sizing::fixed(size), Sizing::fixed(size)))
                .show(ui, |ui| {
                    ui.add_shape(Shape::rect(), paint);
                });
            Text::new(name).style(&k.t.caption()).show(ui);
        });
}

/// The set with its handles, which own nothing: dropping the set unloads its icons.
#[derive(Debug)]
struct Loaded {
    #[expect(dead_code, reason = "held so its icons stay loaded")]
    set: IconSet,
    icons: [IconHandle; 4],
}

/// The bundled icons in the order of [`NAMES`], loaded once a window.
fn loaded(ui: &mut Ui) -> [IconHandle; 4] {
    ui.with_state_or_insert_with(
        WidgetId::from_hash("showcase::icons::set"),
        |ui| {
            let table = IconTable::from_svgs(NAMES.into_iter().zip(SVGS))
                .expect("the bundled icons are readable SVGs with distinct names");
            let set = ui.load_icons(table);
            let icons = NAMES.map(|name| set.by_name(name).expect("a bundled icon"));
            Loaded { set, icons }
        },
        |_, loaded: &mut Loaded| loaded.icons,
    )
}
