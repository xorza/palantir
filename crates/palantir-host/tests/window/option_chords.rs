//! Option chords on macOS, on the US layouts and a German one. With no text focused, a press fires
//! the chord on the character its key types without Option; in a focused field it fires none and
//! types what Option composes. The keys are events CoreGraphics makes from the layout, put in the
//! app's own queue, so they reach no other app and need no permission.

use std::ffi::c_void;
use std::time::{Duration, Instant};
use std::{ptr, thread};

use objc2::encode::{Encoding, RefEncode};
use objc2::rc::Retained;
use objc2::{ClassType as _, MainThreadMarker, msg_send};
use objc2_app_kit::{NSApplication, NSEvent};
use palantir_core::{Key, Shortcut, ShortcutMods};
use palantir_host::AgentWindow as _;

use crate::input_source::InputSource;
use crate::two_fields::{Desk, Shown, WAIT};

const ALT: ShortcutMods = ShortcutMods::ALT;
const ALT_SHIFT: ShortcutMods = ShortcutMods::ALT.union(ShortcutMods::SHIFT);

const fn chord(mods: ShortcutMods, key: char) -> Shortcut {
    Shortcut::new(mods, Key::Char(key))
}

/// Every chord a case fires and those it must not: the character Option composes, and the key of
/// another layout.
const CHORDS: &[Shortcut] = &[
    chord(ALT, 'z'),
    chord(ALT, 'y'),
    chord(ALT, 'Ω'),
    chord(ALT, '¥'),
    chord(ALT_SHIFT, '?'),
    chord(ALT_SHIFT, '_'),
    chord(ALT_SHIFT, '&'),
    chord(ALT_SHIFT, '/'),
    chord(ALT_SHIFT, '7'),
    chord(ALT_SHIFT, 'e'),
    chord(ALT_SHIFT, '¿'),
    chord(ALT_SHIFT, '‡'),
    chord(ALT_SHIFT, '´'),
    chord(ALT_SHIFT, '—'),
    chord(ALT_SHIFT, '\\'),
    chord(ALT_SHIFT, '‰'),
];

/// A key by its place on the keyboard, as macOS numbers them.
#[derive(Clone, Copy, Debug)]
struct Press {
    code: u16,
    shift: bool,
}

/// Right of the left Shift, `Z` on a US keyboard.
const Z_PLACE: Press = Press {
    code: 6,
    shift: false,
};
/// Right of `T`, `Y` on a US keyboard.
const Y_PLACE: Press = Press {
    code: 16,
    shift: false,
};
/// Left of the right Shift, `/` on a US keyboard.
const SLASH_PLACE: Press = Press {
    code: 44,
    shift: true,
};
const SEVEN: Press = Press {
    code: 26,
    shift: true,
};
const E: Press = Press {
    code: 14,
    shift: true,
};

#[derive(Debug)]
struct Case {
    press: Press,
    fires: &'static [Shortcut],
    types: &'static str,
}

const fn case(press: Press, fires: &'static [Shortcut], types: &'static str) -> Case {
    Case {
        press,
        fires,
        types,
    }
}

/// A digit's key fires its digit too, whatever Shift types on it.
const US: [Case; 5] = [
    case(Z_PLACE, &[chord(ALT, 'z')], "Ω"),
    case(Y_PLACE, &[chord(ALT, 'y')], "¥"),
    case(SLASH_PLACE, &[chord(ALT_SHIFT, '?')], "¿"),
    case(SEVEN, &[chord(ALT_SHIFT, '&'), chord(ALT_SHIFT, '7')], "‡"),
    case(E, &[chord(ALT_SHIFT, 'e')], "´"),
];

const GERMAN: [Case; 5] = [
    case(Z_PLACE, &[chord(ALT, 'y')], "¥"),
    case(Y_PLACE, &[chord(ALT, 'z')], "Ω"),
    case(SLASH_PLACE, &[chord(ALT_SHIFT, '_')], "—"),
    case(SEVEN, &[chord(ALT_SHIFT, '/'), chord(ALT_SHIFT, '7')], "\\"),
    case(E, &[chord(ALT_SHIFT, 'e')], "‰"),
];

pub(crate) fn check(mut desk: Desk) {
    bring_to_front(&mut desk);
    for (id, cases) in [
        ("com.apple.keylayout.ABC", &US),
        ("com.apple.keylayout.US", &US),
        ("com.apple.keylayout.German", &GERMAN),
    ] {
        let mut on = LayoutOn::new(&mut desk, id);
        for case in cases {
            let step = format!("{id}, {:?}", case.press);
            on.desk.start(None, CHORDS);
            on.press(case.press);
            on.desk.expect(
                &format!("{step}, nothing focused"),
                &Shown {
                    fired: case.fires.to_vec(),
                    ..Shown::default()
                },
            );
            on.desk.start(Some(0), CHORDS);
            on.press(case.press);
            on.desk.expect(
                &format!("{step}, in a field"),
                &Shown {
                    focused: Some(0),
                    texts: [case.types.to_owned(), String::new()],
                    ..Shown::default()
                },
            );
        }
    }
}

/// Make the window the one that takes keys, and wait until it is: macOS moves the focus in its own
/// time.
fn bring_to_front(desk: &mut Desk) {
    desk.remote
        .read(|_, _| {
            #[expect(deprecated, reason = "`activate` gives way to the app in front")]
            app().activateIgnoringOtherApps(true);
        })
        .unwrap();
    let from = Instant::now();
    while !desk.remote.read(|_, _| takes_keys()).unwrap() {
        assert!(from.elapsed() < WAIT, "another app keeps the focus");
        thread::sleep(Duration::from_millis(5));
    }
}

/// The application, on the main thread.
fn app() -> Retained<NSApplication> {
    let mtm = MainThreadMarker::new().expect("a window's thread is the main one");
    NSApplication::sharedApplication(mtm)
}

fn takes_keys() -> bool {
    app().keyWindow().is_some()
}

/// A layout selected for the whole login session, as macOS has no other way; the one before is
/// back on the drop, and the layout off again if it was.
#[derive(Debug)]
struct LayoutOn<'a> {
    desk: &'a mut Desk,
    before: InputSource,
    layout: InputSource,
    was_enabled: bool,
}

impl<'a> LayoutOn<'a> {
    fn new(desk: &'a mut Desk, id: &'static str) -> Self {
        let (before, layout) = desk
            .remote
            .read(move |_, _| {
                let layout = InputSource::installed(id);
                let layout = layout.map(|layout| (layout, layout.is_enabled()));
                (InputSource::current(), layout)
            })
            .unwrap();
        let (layout, was_enabled) = layout.unwrap_or_else(|| panic!("macOS comes with {id}"));
        let on = Self {
            desk,
            before,
            layout,
            was_enabled,
        };
        let selected = on.desk.remote.read(move |_, _| {
            let selected = (was_enabled || layout.set_enabled(true)) && layout.select();
            selected.then(|| InputSource::current().id())
        });
        assert_eq!(selected.unwrap().as_deref(), Some(id));
        on
    }

    /// The modifiers down, the key down and up, the modifiers up.
    fn press(&mut self, Press { code, shift }: Press) {
        let front = self
            .desk
            .remote
            .read(move |_, _| {
                if !takes_keys() {
                    return false;
                }
                let held = if shift { OPTION | SHIFT } else { OPTION };
                if shift {
                    post(SHIFT_KEY, FLAGS_CHANGED, true, SHIFT);
                }
                post(OPTION_KEY, FLAGS_CHANGED, true, held);
                post(code, KEY_DOWN, true, held);
                post(code, KEY_UP, false, held);
                post(OPTION_KEY, FLAGS_CHANGED, false, 0);
                true
            })
            .unwrap();
        assert!(front, "another app took the focus");
    }
}

impl Drop for LayoutOn<'_> {
    #[expect(
        clippy::print_stdout,
        reason = "a drop may not panic, and the setting left on is the person's to know of"
    )]
    fn drop(&mut self) {
        let Self {
            before,
            layout,
            was_enabled,
            ..
        } = *self;
        let restored = self
            .desk
            .remote
            .read(move |_, _| before.select() && (was_enabled || layout.set_enabled(false)));
        if !matches!(restored, Ok(true)) {
            println!("a keyboard layout stays as the test set it: {restored:?}");
        }
    }
}

const SHIFT_KEY: u16 = 56;
const OPTION_KEY: u16 = 58;
const KEY_DOWN: u32 = 10;
const KEY_UP: u32 = 11;
const FLAGS_CHANGED: u32 = 12;
/// The left key's bit beside the modifier's own, as a keyboard sends both.
const SHIFT: u64 = 0x2_0000 | 0x2;
const OPTION: u64 = 0x8_0000 | 0x20;

/// `CGEvent`, which `eventWithCGEvent:` takes.
#[repr(C)]
struct CgEvent([u8; 0]);

// SAFETY: the encoding of a `CGEventRef`.
unsafe impl RefEncode for CgEvent {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateKeyboardEvent(source: *const c_void, code: u16, down: bool) -> *mut CgEvent;
    fn CGEventSetFlags(event: *mut CgEvent, flags: u64);
    fn CGEventSetType(event: *mut CgEvent, kind: u32);
}

/// Put a key event at the end of the app's queue, on the main thread.
fn post(code: u16, kind: u32, down: bool, flags: u64) {
    // SAFETY: a null source is allowed, and the event stays live: a test never releases it.
    let event: Retained<NSEvent> = unsafe {
        let event = CGEventCreateKeyboardEvent(ptr::null(), code, down);
        CGEventSetType(event, kind);
        CGEventSetFlags(event, flags);
        msg_send![NSEvent::class(), eventWithCGEvent: event]
    };
    app().postEvent_atStart(&event, false);
}
