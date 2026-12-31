//! Theme sharing, and a subtree disabled between frames.

use std::rc::Rc;
use std::time::Duration;

use glam::Vec2;

use crate::ui::tests::support::{self, SURFACE};
use palantir_core::parts::RgbaF16;
use palantir_core::{Chrome, ColorScheme, Configure, RgbaF32, ThemeSet, WidgetId};
use palantir_host::Harness;
use palantir_widgets::{Button, Panel, WidgetsTheme};

/// `response_for`'s interaction half routes against the one-frame-stale cascade, so on the frame a
/// subtree becomes disabled a widget could see `hovered`/`clicked` with `disabled == true`, which
/// steady state never produces (disabled entries carry `Sense::NONE`).
#[test]
fn freshly_disabled_subtree_masks_stale_interactions() {
    use palantir_core::parts::LoweredBrush;

    let target = WidgetId::from_hash("target");
    let mut h = Harness::mono(SURFACE);
    let run = |h: &mut Harness, disabled: bool| {
        h.frame_value(|ui| {
            Panel::zstack()
                .id(WidgetId::from_hash("wrap"))
                .disabled(disabled)
                .show(ui, |ui| {
                    let response = ui.response_for(target);
                    Button::new().label("hi").id(target).show(ui);
                    response
                })
                .inner
        })
    };
    run(&mut h, false);
    h.hover(Vec2::new(10.0, 10.0));
    let enabled = run(&mut h, false);
    assert!(enabled.is_hovered(), "sanity: pointer hovers the button");
    assert!(!enabled.disabled);
    // Disable frame: the stale cascade still routes the hover; the read must mask it.
    let disabled = run(&mut h, true);
    assert!(disabled.disabled, "ancestor-disabled ORs in lag-free");
    assert!(
        !disabled.is_hovered(),
        "interactions must mask on the disable frame"
    );

    let self_id = WidgetId::from_hash("self-disabled");
    let disabled_fill = RgbaF32::srgb(0.8, 0.1, 0.2);
    let mut style = h.ui_mut().theme_part::<WidgetsTheme>().button.clone();
    style.unselected.disabled.chrome = Chrome::new(disabled_fill);
    let response = h.frame_value(|ui| {
        Button::new()
            .id(self_id)
            .label("disabled")
            .style(&style)
            .disabled(true)
            .show(ui)
    });
    assert!(
        response.disabled,
        "a self-disabled widget reports disabled on its own first frame, \
         before the cascade has seen it",
    );
    let endpoint = h.ui().cascade().endpoint(self_id).unwrap();
    let chrome = h.ui().forest().trees[endpoint.plane]
        .chrome(endpoint.node)
        .expect("disabled button chrome");
    let LoweredBrush::Solid(actual_fill) = chrome.fill else {
        panic!("disabled button must retain its solid test fill");
    };
    assert_eq!(
        actual_fill,
        RgbaF16::of(disabled_fill),
        "fresh self-disable must pick disabled visuals before cascade catches up",
    );
}

/// A theme part's `Rc` sharing: reads hand back a handle (a refcount bump, not a copy) and writes
/// are copy-on-write, so a live handle keeps its values. A copy per read would be a deep one per
/// widget per frame.
#[test]
fn part_reads_share_and_writes_copy_on_write() {
    let mut h = Harness::mono(SURFACE);
    let read = |h: &mut Harness| h.ui_mut().theme_part::<WidgetsTheme>();
    let write = |h: &mut Harness, period: Duration| {
        h.ui_mut().theme_part_mut::<WidgetsTheme>().spinner.period = period;
    };
    let [old, new] = [Duration::from_secs(7), Duration::from_secs(9)];
    write(&mut h, old);
    let handle = read(&mut h);
    assert!(Rc::ptr_eq(&handle, &read(&mut h)), "a read copies nothing");

    // Write with the handle alive: the window moves, the handle doesn't.
    write(&mut h, new);
    assert_eq!(read(&mut h).spinner.period, new);
    assert_eq!(handle.spinner.period, old);
    assert!(!Rc::ptr_eq(&handle, &read(&mut h)));

    // A theme an app loads is shown by its own part, not by a copy.
    let swapped = ThemeSet::from(support::still_theme(ColorScheme::Dark));
    h.set_scheme_theme(ColorScheme::Dark, swapped.clone())
        .unwrap();
    assert!(Rc::ptr_eq(&read(&mut h), &swapped.part().unwrap()));
}
