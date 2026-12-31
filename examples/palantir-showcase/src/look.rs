//! [`Look`]: how the app looks and what it draws over itself, and the sheet to set that on.

use palantir::{
    Align, Assets, Block, Border, Button, Checkbox, Chrome, ColorScheme, Configure, FontWeight,
    Key, OpenEdit, Palette, Panel, PopupTrigger, Preference, Reduction, Response, Sense, Separator,
    Shortcut, ShortcutMods, Size, SizeSpec, Sizing, Text, Tooltip, UiPreferences, UserScale,
    VAlign, Vsync, WidgetId, WindowSettings, fmt,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo;
use crate::style::{self, ACCENTS, Accent};

/// What the themes are built from.
#[derive(Debug)]
pub(crate) struct Look {
    /// An index into [`ACCENTS`].
    accent: usize,
    /// How wide the ring around the focus is.
    pub(crate) ring_width: f32,
    /// The size a person wants all that shows in; [`Self::fitted`] is what the window gets.
    scale: UserScale,
    /// The largest one the window has room for.
    largest: UserScale,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    Scheme(Preference<ColorScheme>),
    Accent(usize),
    RingWidth(f32),
    Larger,
    Smaller,
    PlainSize,
    Motion(Preference<Reduction>),
    Transparency(Preference<Reduction>),
    Power(Preference<Reduction>),
    FrameRate(Preference<Reduction>),
    FrameStats,
    Damage,
    DimUndamaged,
    Vsync,
}

/// What the app opens with: its effects whole, whatever the system asks, as they are what it is there
/// to show.
pub(crate) const PREFERENCES: UiPreferences = UiPreferences {
    scheme: Preference::System,
    motion: Preference::Fixed(Reduction::Unreduced),
    transparency: Preference::Fixed(Reduction::Unreduced),
    power: Preference::Fixed(Reduction::Unreduced),
    frame_rate: Preference::System,
};

/// The room the app needs at 100%.
const ROOM: Size = Size::new(1000.0, 640.0);

/// The largest text at which the app still fits a window of `window` logical px. Never under 100%, as a
/// small window is no reason to shrink what is read.
fn largest(window: Size) -> UserScale {
    let room = (window.w / ROOM.w).min(window.h / ROOM.h);
    let step = UserScale::LADDER
        .into_iter()
        .rev()
        .find(|&step| step <= room);
    step.and_then(UserScale::new)
        .filter(|&step| step > UserScale::ONE)
        .unwrap_or(UserScale::ONE)
}

impl Look {
    pub(crate) fn new(assets: &mut Assets, window: &mut WindowSettings) -> Self {
        let look = Self {
            accent: 0,
            ring_width: style::metrics().stroke.line,
            scale: UserScale::ONE,
            largest: UserScale::ONE,
        };
        window.preferences = PREFERENCES;
        look.build_themes(assets, window);
        look
    }

    const fn accent(&self) -> Accent {
        ACCENTS[self.accent]
    }

    /// The colors palantir's widgets wear in `scheme`.
    pub(crate) const fn palette(&self, scheme: ColorScheme) -> Palette {
        style::palette(scheme, self.accent())
    }

    /// The size that shows.
    fn fitted(&self) -> UserScale {
        if self.scale > self.largest {
            self.largest
        } else {
            self.scale
        }
    }

    /// Scale the window as a person wants it, as far as it has room: `size` is all of it at 100%.
    pub(crate) fn fit(&mut self, size: Size, window: &mut WindowSettings) {
        self.largest = largest(size);
        window.user_scale = self.fitted();
    }

    pub(crate) fn update(&mut self, edit: Edit, assets: &mut Assets, window: &mut WindowSettings) {
        let overlay = &mut window.debug_overlay;
        match edit {
            Edit::Scheme(scheme) => window.preferences.scheme = scheme,
            Edit::Motion(motion) => window.preferences.motion = motion,
            Edit::Transparency(transparency) => window.preferences.transparency = transparency,
            Edit::Power(power) => window.preferences.power = power,
            Edit::FrameRate(rate) => window.preferences.frame_rate = rate,
            Edit::Larger => {
                if self.scale < self.largest {
                    self.scale = self.scale.stepped_up();
                }
            }
            Edit::Smaller => self.scale = self.fitted().stepped_down(),
            Edit::PlainSize => self.scale = UserScale::ONE,
            Edit::FrameStats => overlay.frame_stats = !overlay.frame_stats,
            Edit::Damage => overlay.damage_rect = !overlay.damage_rect,
            Edit::DimUndamaged => overlay.dim_undamaged = !overlay.dim_undamaged,
            Edit::Vsync => {
                window.vsync = match window.vsync {
                    Vsync::On => Vsync::Off,
                    Vsync::Off => Vsync::On,
                };
            }
            Edit::Accent(accent) => {
                self.accent = accent;
                self.build_themes(assets, window);
            }
            Edit::RingWidth(width) => {
                self.ring_width = width;
                self.build_themes(assets, window);
            }
        }
    }

    fn build_themes(&self, assets: &mut Assets, window: &mut WindowSettings) {
        for scheme in ColorScheme::ALL {
            let theme = style::theme(scheme, self.accent(), self.ring_width);
            *window.theme_mut(scheme) = assets
                .load_theme(theme)
                .expect("a theme built from parts names no press effect");
        }
    }
}

/// The keys that work on every page: a browser's for the size, and the ones for what is drawn over the
/// window.
pub(crate) fn keys(ui: &mut Ui) {
    // A plus is another press on each keyboard: `=` on one, `+` on the next, a shifted one there.
    let shifted = Shortcut::new(ShortcutMods::CTRL | ShortcutMods::SHIFT, Key::Char('+'));
    for (shortcut, edit) in [
        (Shortcut::ctrl('='), Edit::Larger),
        (Shortcut::ctrl('+'), Edit::Larger),
        (shifted, Edit::Larger),
        (Shortcut::ctrl('-'), Edit::Smaller),
        (Shortcut::ctrl('0'), Edit::PlainSize),
        (Shortcut::key(Key::F9), Edit::FrameStats),
        (Shortcut::key(Key::F10), Edit::DimUndamaged),
        (Shortcut::key(Key::F12), Edit::Damage),
    ] {
        ui.on_shortcut_with(shortcut, OpenEdit::Keep, move |_| Action::Look(edit));
    }
}

const NAME_WIDTH: f32 = 112.0;

/// The sheet, which `button` drops.
pub(crate) fn sheet(ui: &mut Ui, app: &Showcase, button: &Response) {
    PopupTrigger::on(button)
        .size((392.0, Sizing::HUG))
        .margin((0.0, 20.0, 32.0, 0.0))
        .padding(20.0)
        .gap(12.0)
        .show(ui, |ui| {
            scheme(ui, app.window.preferences.scheme);
            accents(ui, app.look.accent);
            size(ui, &app.look);
            Separator::horizontal().show(ui);
            system(ui, app.window.preferences);
            Separator::horizontal().show(ui);
            overlays(ui, &app.window);
        });
}

fn scheme(ui: &mut Ui, picked: Preference<ColorScheme>) {
    const SCHEMES: [(Preference<ColorScheme>, &str); 3] = [
        (Preference::System, "System"),
        (Preference::Fixed(ColorScheme::Light), "Light"),
        (Preference::Fixed(ColorScheme::Dark), "Dark"),
    ];
    line(ui, "Theme", |ui| {
        demo::segments(ui, picked, &SCHEMES, |scheme| {
            Action::Look(Edit::Scheme(scheme))
        });
    });
}

pub(crate) fn accent_id(accent: usize) -> WidgetId {
    WidgetId::from_hash(("showcase::accent", accent))
}

fn accents(ui: &mut Ui, picked: usize) {
    let scheme = ui.color_scheme();
    let ink = style::colors(ui).ink;
    line(ui, "Accent", |ui| {
        for (idx, accent) in ACCENTS.into_iter().enumerate() {
            let ring = if idx == picked {
                Border::new(ink, 2.0)
            } else {
                Border::NONE
            };
            let dot = Block::new()
                .id(accent_id(idx))
                .size(26.0)
                .sense(Sense::CLICK)
                .focusable(true)
                .chrome(Chrome::rounded(accent.color(scheme), 13.0).with_border(ring))
                .show(ui)
                .on_click(ui, move |_| Action::Look(Edit::Accent(idx)));
            Tooltip::on(&dot, accent.name).show(ui);
        }
    });
}

fn size(ui: &mut Ui, look: &Look) {
    let shown = look.fitted();
    line(ui, "Text size", |ui| {
        Button::new()
            .label("−")
            .show(ui)
            .on_click(ui, |_| Action::Look(Edit::Smaller));
        Text::new(fmt!(ui, "{}%", shown.percent()))
            .size((48.0, Sizing::HUG))
            .text_align(Align::CENTER)
            .show(ui);
        Button::new()
            .label("+")
            .disabled(look.scale >= look.largest)
            .show(ui)
            .on_click(ui, |_| Action::Look(Edit::Larger));
    });
    if shown == look.largest && shown.stepped_up() != shown {
        demo::note(ui, "Larger text needs a larger window.");
    }
}

/// What a person can ask of every app at once in the settings of the system, asked of this one.
fn system(ui: &mut Ui, held: UiPreferences) {
    heading(ui, "What a person asks of the system");
    amount(ui, "Motion", held.motion, Edit::Motion);
    amount(ui, "Transparency", held.transparency, Edit::Transparency);
    amount(ui, "Power", held.power, Edit::Power);
    amount(ui, "Frame rate", held.frame_rate, Edit::FrameRate);
}

fn amount(
    ui: &mut Ui,
    name: &'static str,
    picked: Preference<Reduction>,
    edit: fn(Preference<Reduction>) -> Edit,
) {
    const AMOUNTS: [(Preference<Reduction>, &str); 3] = [
        (Preference::System, "System"),
        (Preference::Fixed(Reduction::Unreduced), "Full"),
        (Preference::Fixed(Reduction::Reduced), "Less"),
    ];
    line(ui, name, |ui| {
        demo::segments(ui, picked, &AMOUNTS, move |amount| {
            Action::Look(edit(amount))
        });
    });
}

fn overlays(ui: &mut Ui, window: &WindowSettings) {
    heading(ui, "Drawn over the window");
    let shown = window.debug_overlay;
    for boxes in [
        [
            ("Frame stats  F9", shown.frame_stats, Edit::FrameStats),
            ("Damage  F12", shown.damage_rect, Edit::Damage),
        ],
        [
            ("Dim the rest  F10", shown.dim_undamaged, Edit::DimUndamaged),
            ("Vsync", window.vsync == Vsync::On, Edit::Vsync),
        ],
    ] {
        Panel::hstack()
            .id_salt(boxes[0].0)
            .size(SizeSpec::FILL_W)
            .show(ui, |ui| {
                for (label, is_on, edit) in boxes {
                    Checkbox::new(is_on)
                        .id_salt(label)
                        .label(label)
                        .size((Sizing::FILL, Sizing::HUG))
                        .show(ui)
                        .on_change(ui, move |_| Action::Look(edit));
                }
            });
    }
}

fn heading(ui: &mut Ui, title: &'static str) {
    Text::new(title)
        .id_salt(title)
        .font_size(13.0)
        .weight(FontWeight::SEMI_BOLD)
        .color(style::colors(ui).dim)
        .show(ui);
}

fn line(ui: &mut Ui, name: &'static str, control: impl FnOnce(&mut Ui)) {
    Panel::hstack()
        .id_salt(name)
        .size(SizeSpec::FILL_W)
        .gap(8.0)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new(name).size((NAME_WIDTH, Sizing::HUG)).show(ui);
            control(ui);
        });
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{DebugOverlayConfig, Harness, WindowSettings};

    use crate::look::{Edit, Look};

    /// Each thing drawn over the window turns itself on and off, and no other.
    #[test]
    fn an_overlay_toggles_its_own_flag() {
        let h = Harness::builder(UVec2::new(16, 16)).mono().build();
        let mut assets = h.assets();
        let mut window = WindowSettings::default();
        let mut look = Look::new(&mut assets, &mut window);
        for (edit, want) in [
            (Edit::Damage, (true, false, false)),
            (Edit::DimUndamaged, (false, true, false)),
            (Edit::FrameStats, (false, false, true)),
        ] {
            look.update(edit, &mut assets, &mut window);
            let shown = window.debug_overlay;
            let flags = (shown.damage_rect, shown.dim_undamaged, shown.frame_stats);
            assert_eq!(flags, want, "{edit:?}");
            look.update(edit, &mut assets, &mut window);
            assert_eq!(window.debug_overlay, DebugOverlayConfig::default());
        }
    }
}
