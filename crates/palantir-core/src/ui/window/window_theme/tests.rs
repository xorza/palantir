use std::rc::Rc;
use std::time::Duration;

use crate::animation::animation_spec::AnimationSpec;
use crate::animation::easing::Easing;
use crate::primitives::color::RgbaF32;
use crate::theme::base_theme::BaseTheme;
use crate::theme::color_scheme::ColorScheme::{Dark, Light};
use crate::theme::loaded_theme::LoadedTheme;
use crate::theme::theme_part::ThemePart as _;
use crate::theme::theme_part::test_internals::{Badge, Hinge};
use crate::theme::theme_set::ThemeSet;
use crate::ui::window::window_theme::{Motion, WindowTheme};

/// A base neither stock theme equals, so a set of it is a change on either scheme.
fn base() -> BaseTheme {
    BaseTheme {
        window_bg: RgbaF32::new(0.25, 0.5, 0.75, 1.0),
        ..BaseTheme::stock(Dark)
    }
}

fn theme() -> LoadedTheme {
    LoadedTheme::new(ThemeSet::new(base()))
}

fn badge(width: f32) -> Badge {
    Badge {
        width,
        ..Badge::stock(Dark)
    }
}

/// A theme set on the shown scheme lands at once under `Snap` and moves the epoch; one set on the
/// other scheme is held and changes nothing shown; the theme a slot holds already, or an equal one
/// loaded anew, changes nothing. Each set that takes a theme hands both out once, for their press
/// effects, and a kept one hands out nothing.
#[test]
fn a_snapped_set_moves_the_epoch_only_for_the_shown_scheme() {
    let mut window = WindowTheme::new(Dark);
    let other = theme();
    assert!(!window.set(Light, &other, Motion::Snap), "not shown");
    assert_eq!(window.get(Light), other.get().unwrap());
    assert_eq!(window.epoch(), 0);
    assert_eq!(window.take_replaced().unwrap()[0], other.get().unwrap());
    assert!(window.take_replaced().is_none(), "once");
    assert!(!window.set(Light, &other, Motion::Snap), "held already");
    assert!(window.take_replaced().is_none());

    let stock = LoadedTheme::new(ThemeSet::new(BaseTheme::stock(Dark)));
    assert!(!window.set(Dark, &stock, Motion::Snap), "an equal theme");
    assert_eq!(window.epoch(), 0);
    assert!(window.take_replaced().is_none());

    let new = theme();
    assert!(window.set(Dark, &new, Motion::Snap));
    assert_eq!(window.shown(), new.get().unwrap());
    assert_eq!(window.take_replaced().unwrap()[1], new.get().unwrap());
    assert_eq!(window.epoch(), 1);
    assert!(!window.is_moving());
}

/// The default [`LoadedTheme`] is the stock theme of the scheme whose slot takes it, each part a
/// widget has read included.
#[test]
fn the_default_theme_is_the_stock_one_of_its_scheme() {
    let mut window = WindowTheme::new(Dark);
    window.part::<Badge>();
    for scheme in [Light, Dark] {
        let own = LoadedTheme::new(ThemeSet::new(base()).with(badge(9.0)));
        window.set(scheme, &own, Motion::Snap);
        assert_eq!(window.get(scheme), own.get().unwrap());
        assert_eq!(
            window.set(scheme, &LoadedTheme::default(), Motion::Snap),
            scheme == Dark
        );
        assert_eq!(
            *window.get(scheme),
            ThemeSet::new(BaseTheme::stock(scheme)).with(Badge::stock(scheme))
        );
    }
}

/// A window knows the parts of each theme given and those a widget read, and shows the stock look
/// of the scheme where the theme given lacks one. A part's first read hands both themes out once
/// more, for the effects the part names, and shows nothing new, so the epoch stays. A theme that
/// brings an equal part keeps the held one.
#[test]
fn a_window_learns_a_part_with_a_theme_or_as_it_is_first_read() {
    let mut window = WindowTheme::new(Dark);
    let given = LoadedTheme::new(ThemeSet::new(base()).with(badge(9.0)));
    window.set(Light, &given, Motion::Snap);
    let [light, dark] = window.take_replaced().expect("a theme is new");
    assert_eq!(light, given.get().unwrap());
    let stock = ThemeSet::new(BaseTheme::stock(Dark)).with(Badge::stock(Dark));
    assert_eq!(*dark, stock);
    let held = window.part::<Badge>();
    assert!(window.take_replaced().is_none(), "known with the theme");

    assert_eq!(*window.part::<Hinge>(), Hinge::stock(Dark));
    let [light, dark] = window.take_replaced().expect("a part is new");
    assert_eq!(
        *light,
        given.get().unwrap().clone().with(Hinge::stock(Light))
    );
    assert_eq!(*dark, stock.with(Hinge::stock(Dark)));
    window.part::<Hinge>();
    assert!(window.take_replaced().is_none(), "known by now");
    assert_eq!(window.epoch(), 0);

    let equal = LoadedTheme::new(ThemeSet::new(base()).with(badge(2.0)));
    assert!(window.set(Dark, &equal, Motion::Snap), "another base");
    assert!(Rc::ptr_eq(&held, &window.part()));
    let wide = LoadedTheme::new(ThemeSet::new(base()).with(badge(5.0)));
    assert!(window.set(Dark, &wide, Motion::Snap));
    assert_eq!(window.part::<Badge>().width, 5.0);
    assert!(window.set(Dark, &theme(), Motion::Snap));
    assert_eq!(*window.part::<Badge>(), Badge::stock(Dark));
}

/// The base and each part blend at one phase, so a window fades as one: a quarter of the way both
/// widths are at 2 + 4·¼ = 3 of their 2 to 6. A part first read mid-way shows the look the run
/// heads for from the start, and the run lands all the same. One that comes with the theme blends
/// from its stock look: halfway a hinge is at 3 + 4·½ = 5 of its 3 to 7.
#[test]
fn every_part_blends_with_the_base() {
    let spec = AnimationSpec::duration(Duration::from_millis(125), Easing::Linear);
    let at = |width: f32| {
        let mut base = BaseTheme::stock(Dark);
        base.focus_ring.width = width;
        base.transition = spec;
        ThemeSet::new(base).with(badge(width))
    };
    let mut window = WindowTheme::new(Dark);
    window.set(Dark, &LoadedTheme::new(at(2.0)), Motion::Snap);
    let hinge = Hinge::stock(Dark);
    let end = LoadedTheme::new(at(6.0));
    window.set(Dark, &end, Motion::Animate);
    window.advance(0.03125, Motion::Animate);
    assert_eq!(window.shown().base().focus_ring.width, 3.0);
    assert_eq!(window.part::<Badge>().width, 3.0);
    let epoch = window.epoch();
    assert_eq!(*window.part::<Hinge>(), hinge);
    assert_eq!(window.epoch(), epoch, "nothing shown before is new");
    window.advance(0.03125, Motion::Animate);
    // Halfway: 2 + 4·½ = 4.
    assert_eq!(window.part::<Badge>().width, 4.0);
    assert_eq!(*window.part::<Hinge>(), hinge);
    window.advance(1.0, Motion::Animate);
    assert!(!window.is_moving());
    assert_eq!(*window.shown(), at(6.0).with(hinge));

    let mut window = WindowTheme::new(Dark);
    let end = LoadedTheme::new(at(6.0).with(Hinge { width: 7.0 }));
    window.set(Dark, &end, Motion::Animate);
    window.advance(0.0625, Motion::Animate);
    assert_eq!(window.part::<Hinge>().width, 5.0);
}

/// Under `Animate` a set shows the old theme on its frame, so the epoch holds; each step after
/// shows a new blend and moves it, and the step that lands shows the new theme and moves it once
/// more. A 300 ms transition is under way at 100 ms and done by a further second.
#[test]
fn an_animated_set_moves_the_epoch_with_each_blend() {
    let mut window = WindowTheme::new(Dark);
    let old = window.get(Dark).clone();
    let new = theme();
    assert!(window.set(Dark, &new, Motion::Animate));
    assert!(window.is_moving());
    assert_eq!(window.epoch(), 0, "the set's frame shows the old theme");
    assert_eq!(*window.shown(), old);

    window.advance(0.1, Motion::Animate);
    assert_eq!(window.epoch(), 1);
    assert_ne!(*window.shown(), old);
    assert_ne!(window.shown(), new.get().unwrap());

    window.advance(1.0, Motion::Animate);
    assert_eq!(window.epoch(), 2);
    assert_eq!(window.shown(), new.get().unwrap());
    assert!(!window.is_moving());

    window.advance(0.1, Motion::Animate);
    assert_eq!(window.epoch(), 2, "a frame with no run moves nothing");
}

/// A running transition ends, moving the epoch, when a theme under no transition lands, when a
/// frame snaps motion, and when the shown theme is edited in place.
#[test]
fn every_end_of_a_run_moves_the_epoch() {
    let ends: [fn(&mut WindowTheme); 3] = [
        |window| {
            let still = BaseTheme {
                transition: AnimationSpec::SNAP,
                ..BaseTheme::stock(Dark)
            };
            let still = LoadedTheme::new(ThemeSet::new(still));
            assert!(window.set(Dark, &still, Motion::Animate));
        },
        |window| window.advance(0.1, Motion::Snap),
        |window| _ = window.edit(),
    ];
    for (at, end) in ends.into_iter().enumerate() {
        let mut window = WindowTheme::new(Dark);
        let new = theme();
        window.set(Dark, &new, Motion::Animate);
        let before = window.epoch();
        end(&mut window);
        assert!(!window.is_moving(), "end {at}");
        assert_eq!(window.epoch(), before + 1, "end {at}");
    }
}

/// A scheme change shows the other scheme's theme, moving the epoch under `Snap`; two schemes that
/// hold equal themes change nothing shown, so the epoch holds.
#[test]
fn a_scheme_change_moves_the_epoch_only_when_the_theme_differs() {
    let mut window = WindowTheme::new(Dark);
    window.adopt(Light, Motion::Snap);
    assert_eq!(window.scheme(), Light);
    assert_eq!(window.epoch(), 1);

    window.set(Light, &theme(), Motion::Snap);
    window.set(Dark, &theme(), Motion::Snap);
    let before = window.epoch();
    window.adopt(Dark, Motion::Snap);
    assert_eq!(window.scheme(), Dark);
    assert_eq!(window.epoch(), before, "one look for both schemes");
}
