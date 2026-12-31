use std::cell::RefCell;

use glam::UVec2;

use crate::ui::tests::support;
use palantir_core::ColorScheme::{Dark, Light};
use palantir_core::internals::Ui;
use palantir_core::parts::{UiResources, WindowParts};
use palantir_core::suite_internals::Under;
use palantir_core::{
    ColorScheme, Configure, FramePaint, Preference, Reduction, Reductions, RgbaF32, ThemeSet,
    UiPreferences, WindowSettings,
};
use palantir_host::Harness;
use palantir_widgets::{Button, Theme, WidgetsTheme};

const SURFACE: UVec2 = UVec2::new(200, 100);

fn record(ui: &mut Ui) {
    Button::new("Apply").id_salt("apply").show(ui);
}

fn edited(scheme: ColorScheme) -> Theme {
    let mut theme = support::still_theme(scheme);
    theme.base.window_bg = RgbaF32::new(0.25, 0.5, 0.75, 1.0);
    theme
}

/// The window's whole theme for `scheme`, the stock widgets' part known.
fn held(h: &mut Harness, scheme: ColorScheme) -> ThemeSet {
    h.ui_mut().theme_part::<WidgetsTheme>();
    h.ui().scheme_theme(scheme).clone()
}

/// The whole theme it shows.
fn shown_theme(h: &mut Harness) -> ThemeSet {
    h.ui_mut().theme_part::<WidgetsTheme>();
    h.ui().shown_theme().clone()
}

/// The settings the window holds, with the scheme picked by hand.
fn picks(h: &Harness, scheme: ColorScheme) -> WindowSettings {
    WindowSettings {
        preferences: UiPreferences {
            color_scheme: Preference::Fixed(scheme),
            ..UiPreferences::default()
        },
        ..WindowParts::of(h.ui()).look.held_settings()
    }
}

/// With no transition, a pick shows in the frame whose record says it: its record reads the picked
/// scheme and its theme, the frame repaints whole and asks for no other.
#[test]
fn a_pick_shows_in_the_frame_that_says_it() {
    let mut h = Harness::mono(SURFACE);
    support::set_still_themes(&mut h);
    h.frame(record);
    assert_eq!(h.ui().color_scheme(), Dark, "nothing reports a scheme");

    let shown = RefCell::new(None);
    let settings = picks(&h, Light);
    let report = h.frame_app(&mut Under {
        settings,
        record: |ui: &mut Ui| {
            record(ui);
            shown.replace(Some((ui.color_scheme(), ui.shown_theme().clone())));
        },
    });
    assert_eq!(
        shown.take(),
        Some((Light, support::still_theme(Light).into()))
    );
    assert_eq!(report.paint, FramePaint::Full, "another ground everywhere");
    assert!(!report.repaint_requested, "the frame shows the pick whole");
    assert_eq!(h.ui().shown_theme(), h.ui().scheme_theme(Light));

    let report = h.frame(record);
    assert_eq!(h.ui().color_scheme(), Light, "the window holds it");
    assert_eq!(report.paint, FramePaint::Skip);
}

/// `System` follows what the host reports, a pick by hand ignores it, and the report stays
/// readable either way.
#[test]
fn the_system_scheme_shows_under_system_only() {
    let mut h = Harness::mono(SURFACE);
    assert_eq!(h.ui().system_color_scheme(), None);

    h.set_system_color_scheme(Some(Light)).frame(record);
    assert_eq!(h.ui().color_scheme(), Light);

    // The host tells each window, so the frame that shows a report leads none of the others.
    let shown = h.set_system_color_scheme(Some(Dark)).frame_recorded(record);
    assert_eq!(h.ui().color_scheme(), Dark);
    assert_eq!(shown.leads, None);

    h.edit_settings(|settings| settings.preferences.color_scheme = Preference::Fixed(Light))
        .frame(record);
    assert_eq!(h.ui().color_scheme(), Light);
    assert_eq!(h.ui().system_color_scheme(), Some(Dark));
}

/// A pick holds for the window whose record says it: another window of the host keeps its own
/// scheme, and one opened after shows the system's.
#[test]
fn a_pick_holds_for_the_window_that_says_it() {
    let shared = UiResources::isolated_mono();
    let mut first = Harness::from_resources(shared.clone(), SURFACE);
    let mut second = Harness::from_resources(shared.clone(), SURFACE);
    first
        .edit_settings(|settings| settings.preferences.color_scheme = Preference::Fixed(Light))
        .frame(record);
    second.frame(record);
    assert_eq!(first.ui().color_scheme(), Light);
    assert_eq!(second.ui().color_scheme(), Dark);

    let third = Harness::from_resources(shared, SURFACE);
    assert_eq!(third.ui().color_scheme(), Dark);
}

/// The theme epoch moves only when the shown theme does: a write to the hidden slot and a pick
/// that resolves to the shown scheme leave it, a write to the shown slot moves it at once.
#[test]
fn the_theme_epoch_moves_only_with_the_shown_theme() {
    let mut h = Harness::mono(SURFACE);
    support::set_still_themes(&mut h);
    h.frame(record);
    let epoch = WindowParts::of(h.ui()).look.theme.epoch();

    h.set_scheme_theme(Light, edited(Light)).unwrap();
    assert_eq!(
        WindowParts::of(h.ui()).look.theme.epoch(),
        epoch,
        "the light slot is hidden"
    );
    assert_eq!(*h.ui().scheme_theme(Light), edited(Light).into());

    h.edit_settings(|settings| settings.preferences.color_scheme = Preference::Fixed(Dark))
        .frame(record);
    assert_eq!(
        WindowParts::of(h.ui()).look.theme.epoch(),
        epoch,
        "dark resolves to dark again"
    );

    let held = h.ui().scheme_theme(Dark).clone();
    h.set_scheme_theme(Dark, held).unwrap();
    assert_eq!(
        WindowParts::of(h.ui()).look.theme.epoch(),
        epoch,
        "an equal theme moves nothing"
    );
    h.set_scheme_theme(Dark, edited(Dark)).unwrap();
    assert_eq!(
        WindowParts::of(h.ui()).look.theme.epoch(),
        epoch.wrapping_add(1)
    );
}

/// A changed theme of the shown scheme shows in the frame whose record says it, which asks for no
/// other; one of the hidden scheme, the theme held, or an equal one in a new handle, as an app that
/// loads its theme for each record says, changes nothing. With no transition.
#[test]
fn a_changed_theme_shows_in_the_frame_that_says_it() {
    let mut h = Harness::mono(SURFACE);
    support::set_still_themes(&mut h);
    h.frame(record);
    let mut settings = WindowParts::of(h.ui()).look.held_settings();
    settings.dark = h.assets().load_theme(edited(Dark)).unwrap();
    let mut app = Under { settings, record };
    let report = h.frame_app(&mut app);
    assert_eq!(report.paint, FramePaint::Full);
    assert!(!report.repaint_requested);
    assert_eq!(shown_theme(&mut h), edited(Dark).into());

    let epoch = WindowParts::of(h.ui()).look.theme.epoch();
    let same = app.settings.dark.clone();
    let equal = h.assets().load_theme(edited(Dark)).unwrap();
    let hidden = h.assets().load_theme(edited(Light)).unwrap();
    for (dark, light) in [
        (same.clone(), app.settings.light.clone()),
        (equal, app.settings.light.clone()),
        (same, hidden),
    ] {
        app.settings.dark = dark;
        app.settings.light = light;
        let report = h.frame_app(&mut app);
        assert!(!report.repaint_requested);
        assert_eq!(WindowParts::of(h.ui()).look.theme.epoch(), epoch);
        assert_eq!(report.paint, FramePaint::Skip);
    }
}

/// The stock settings are the stock themes and the system's preferences, so a window that held
/// others returns to them.
#[test]
fn the_default_settings_return_to_the_stock_themes() {
    let mut h = Harness::mono(SURFACE);
    h.edit_settings(|settings| settings.preferences.color_scheme = Preference::Fixed(Light));
    h.set_scheme_theme(Light, edited(Light)).unwrap();
    h.frame(record);
    assert_eq!(shown_theme(&mut h), edited(Light).into());
    h.set_system_reductions(Reductions {
        motion: Reduction::Reduced,
        ..Reductions::NONE
    });
    h.frame_app(&mut Under {
        settings: WindowSettings::default(),
        record,
    });
    assert_eq!(h.ui().color_scheme(), Dark);
    assert_eq!(shown_theme(&mut h), Theme::stock(Dark).into());
    assert_eq!(held(&mut h, Light), Theme::stock(Light).into());
}
