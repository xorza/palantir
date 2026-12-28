//! A composition that loses its field, on Windows: text half composed in one field never reaches
//! the other, whichever moves the focus. A person's click or Tab has the input method commit it where
//! it was composed; a move by the app discards it. The clicks and keys are the system's own, by
//! `SendInput`, and the input method Microsoft's Korean one, which composes with no language pack.

use std::thread;
use std::time::{Duration, Instant};

use palantir_host::AgentWindow as _;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Input::Ime::{
    IME_CMODE_NATIVE, IME_SMODE_NONE, ImmGetContext, ImmReleaseContext, ImmSetConversionStatus,
    ImmSetOpenStatus,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HKL, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK,
    MOUSEINPUT, MapVirtualKeyW, SendInput, VIRTUAL_KEY, VK_G, VK_K, VK_R, VK_RETURN, VK_S, VK_TAB,
};
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr, TF_INPUTPROCESSORPROFILE,
    TF_IPP_FLAG_ENABLED, TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_FORPROCESS,
    TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetForegroundWindow, GetSystemMetrics, HWND_TOPMOST, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    WindowFromPoint,
};
use windows::core::{BOOL, Error, GUID, HSTRING, PCWSTR, Result, w};

use crate::two_fields::{Desk, Shown, TITLE, WAIT, field};

const KOREAN: u16 = 0x0412;
const KOREAN_METHOD: GUID = GUID::from_u128(0xA028_AE76_01B1_46C2_99C4_ACD9_858A_E02F);
const KOREAN_PROFILE: GUID = GUID::from_u128(0xB5FE_1F02_D5F2_4445_9C03_C568_F23C_99A1);
/// The three above, as [`InstallLayoutOrTip`] reads them.
const KOREAN_LISTED: PCWSTR =
    w!("0412:{A028AE76-01B1-46C2-99C4-ACD9858AE02F}{B5FE1F02-D5F2-4445-9C03-C568F23C99A1}");

/// What the first field composes, by its keys, and what the second does.
const FIRST: [(VIRTUAL_KEY, &str); 3] = [(VK_G, "ㅎ"), (VK_K, "하"), (VK_S, "한")];
const SECOND: [(VIRTUAL_KEY, &str); 2] = [(VK_R, "ㄱ"), (VK_K, "가")];

#[link(name = "input", kind = "raw-dylib")]
unsafe extern "system" {
    /// Lists an input method for this user, or with [`UNINSTALL`] takes it off
    /// (<https://learn.microsoft.com/en-us/windows/win32/tsf/installlayoutortip>).
    fn InstallLayoutOrTip(profile: PCWSTR, flags: u32) -> BOOL;
}

/// How long the input method gets to turn on before it is asked again.
const RETRY: Duration = Duration::from_millis(100);

/// `ILOT_UNINSTALL`, which `windows` does not declare.
const UNINSTALL: u32 = 1;

/// What moves the focus from the first field to the second.
#[derive(Clone, Copy, Debug)]
enum Move {
    Click,
    Tab,
    App,
    /// The app, to neither, and then a click.
    AppThenClick,
}

/// When the second field's first key comes: once the window shows the move, or right behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum NextKey {
    Waits,
    AtOnce,
}

pub(crate) fn check(mut desk: Desk) {
    let window = open_window();
    // SAFETY: the window is open until the check ends.
    unsafe {
        SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE,
        )
    }
    .unwrap();
    // A click brings the window to the front, where the keys go.
    click(&mut desk, 0);
    desk.expect(
        "a click",
        &Shown {
            focused: Some(0),
            ..Shown::default()
        },
    );
    let _listed = KoreanListed::new(&mut desk);
    turn_korean_on(&mut desk);
    for (by, stays, next_key) in [
        (Move::Click, "한", NextKey::Waits),
        (Move::Click, "한", NextKey::AtOnce),
        (Move::Tab, "한", NextKey::Waits),
        (Move::Tab, "한", NextKey::AtOnce),
        (Move::App, "", NextKey::Waits),
        (Move::AppThenClick, "", NextKey::Waits),
        (Move::AppThenClick, "", NextKey::AtOnce),
    ] {
        // The input method answers in its own time, so once is no proof.
        for round in 0..3 {
            let step = format!("{by:?}, the next key {next_key:?}, round {round}");
            desk.start(Some(0), &[]);
            assert!(desk.remote.read(|_, _| write_hangul()).unwrap(), "{step}");
            let mut shown = Shown {
                focused: Some(0),
                ..Shown::default()
            };
            compose(&mut desk, &step, &shown, &FIRST);
            match by {
                Move::Click => click(&mut desk, 1),
                Move::Tab => press(VK_TAB),
                Move::App => desk
                    .remote
                    .query(|_, _, commands| commands.focus(field(1)))
                    .unwrap(),
                Move::AppThenClick => {
                    desk.remote
                        .query(|_, _, commands| commands.clear_focus())
                        .unwrap();
                    desk.expect(&format!("{step}, unfocused"), &Shown::default());
                    click(&mut desk, 1);
                }
            }
            shown.focused = Some(1);
            stays.clone_into(&mut shown.texts[0]);
            if next_key == NextKey::Waits {
                desk.expect(&format!("{step}, moved"), &shown);
            }
            compose(&mut desk, &step, &shown, &SECOND);
            press(VK_RETURN);
            "가".clone_into(&mut shown.texts[1]);
            desk.expect(&format!("{step}, committed"), &shown);
        }
    }
}

/// Turn the input method on for this process, and wait until the first field composes with it: while
/// Windows takes in one just listed, it refuses it or puts the one before back, and nothing tells
/// when it is done.
fn turn_korean_on(desk: &mut Desk) {
    let from = Instant::now();
    loop {
        let asked = desk.remote.read(|_, _| activate_korean()).unwrap();
        let mut typed = type_first(desk);
        if let Some(composed) = typed.composing.take() {
            press(VK_RETURN);
            typed.texts[0] = composed;
            desk.expect("the first commit", &typed);
            return;
        }
        assert!(
            from.elapsed() < WAIT,
            "Korean stays off: {asked:?}, {typed:?}"
        );
        thread::sleep(RETRY);
    }
}

/// What the first key of [`FIRST`] makes of the first field, composed or not.
fn type_first(desk: &mut Desk) -> Shown {
    desk.start(Some(0), &[]);
    let empty = desk.shown();
    desk.remote.read(|_, _| write_hangul()).unwrap();
    press(FIRST[0].0);
    let from = Instant::now();
    loop {
        let shown = desk.shown();
        if shown != empty {
            return shown;
        }
        assert!(from.elapsed() < WAIT, "a key changes nothing");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Type `keys`, each of which composes the text beside it and changes nothing else of `shown`.
fn compose(desk: &mut Desk, step: &str, shown: &Shown, keys: &[(VIRTUAL_KEY, &str)]) {
    for &(key, composing) in keys {
        press(key);
        desk.expect(
            &format!("{step}, composing"),
            &Shown {
                composing: Some(composing.to_owned()),
                ..shown.clone()
            },
        );
    }
}

/// The Korean input method on the user's list, which it must be on to turn on; off it again on the
/// drop, unless it was there.
#[derive(Debug)]
struct KoreanListed {
    was_listed: bool,
}

impl KoreanListed {
    fn new(desk: &mut Desk) -> Self {
        let was_listed = desk
            .remote
            .read(|_, _| is_korean_listed())
            .unwrap()
            .expect("Windows comes with the Korean input method");
        if !was_listed {
            // SAFETY: a string that lives for the program.
            let listed = unsafe { InstallLayoutOrTip(KOREAN_LISTED, 0) };
            assert!(listed.as_bool(), "the Korean input method is listed");
        }
        Self { was_listed }
    }
}

impl Drop for KoreanListed {
    #[expect(
        clippy::print_stdout,
        reason = "a drop may not panic, and the setting left on is the person's to know of"
    )]
    fn drop(&mut self) {
        if !self.was_listed {
            // SAFETY: a string that lives for the program.
            let gone = unsafe { InstallLayoutOrTip(KOREAN_LISTED, UNINSTALL) };
            if !gone.as_bool() {
                println!("the Korean input method stays on the user's list");
            }
        }
    }
}

/// On the window's thread, which has COM.
fn profiles() -> Result<ITfInputProcessorProfileMgr> {
    // SAFETY: COM is up on this thread, as winit's window takes drops.
    unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) }
}

fn is_korean_listed() -> Result<bool> {
    let mut profile = TF_INPUTPROCESSORPROFILE::default();
    // SAFETY: every pointer is to a value that outlives the call.
    unsafe {
        profiles()?.GetProfile(
            TF_PROFILETYPE_INPUTPROCESSOR,
            KOREAN,
            &KOREAN_METHOD,
            &KOREAN_PROFILE,
            HKL::default(),
            &raw mut profile,
        )?;
    }
    Ok(profile.dwFlags & TF_IPP_FLAG_ENABLED != 0)
}

/// For this process alone, so it ends with the test.
fn activate_korean() -> Result<()> {
    // SAFETY: every pointer is to a value that outlives the call.
    unsafe {
        profiles()?.ActivateProfile(
            TF_PROFILETYPE_INPUTPROCESSOR,
            KOREAN,
            &KOREAN_METHOD,
            &KOREAN_PROFILE,
            HKL::default(),
            TF_IPPMF_FORPROCESS | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
        )
    }
}

/// Hangul in the focused field, as its key on a Korean keyboard turns it on: the method starts on
/// Latin letters; whether it took it. On the window's thread, whose context it is.
fn write_hangul() -> bool {
    let window = open_window();
    // SAFETY: a live window of this thread, and its own context, released here.
    unsafe {
        let context = ImmGetContext(window);
        let set = ImmSetOpenStatus(context, true).as_bool()
            && ImmSetConversionStatus(context, IME_CMODE_NATIVE, IME_SMODE_NONE).as_bool();
        ImmReleaseContext(window, context).as_bool() && set
    }
}

fn open_window() -> HWND {
    // SAFETY: a string that outlives the call.
    unsafe { FindWindowW(None, &HSTRING::from(TITLE)) }.expect("the window is open")
}

fn send(input: INPUT) {
    // SAFETY: a whole `INPUT`, of the size given.
    let sent = unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
    assert_eq!(sent, 1, "Windows refuses input: {}", Error::from_thread());
}

fn press(key: VIRTUAL_KEY) {
    // SAFETY: no argument to uphold.
    let front = unsafe { GetForegroundWindow() };
    assert_eq!(
        front,
        open_window(),
        "the key would go to another app's window"
    );
    // SAFETY: as above.
    let scan = unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) } as u16;
    for flags in [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP] {
        send(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    wScan: scan,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        });
    }
}

/// A click of the real pointer on a field of the window, which must be the one there.
fn click(desk: &mut Desk, idx: usize) {
    let (rect, scale) = desk
        .remote
        .read(move |_, frame| (frame.rect(field(idx)), frame.display().scale_factor()))
        .unwrap();
    let at = rect.expect("the field shows").center();
    let window = open_window();
    let mut point = POINT {
        x: (at.x * scale) as i32,
        y: (at.y * scale) as i32,
    };
    // SAFETY: a live window and a point that outlives the calls.
    let [left, top, width, height] = unsafe {
        assert!(ClientToScreen(window, &raw mut point).as_bool());
        assert_eq!(
            WindowFromPoint(point),
            window,
            "another window covers the test's"
        );
        [
            SM_XVIRTUALSCREEN,
            SM_YVIRTUALSCREEN,
            SM_CXVIRTUALSCREEN,
            SM_CYVIRTUALSCREEN,
        ]
        .map(|metric| GetSystemMetrics(metric))
    };
    // A screen is 65536 units a side, and half of one more lands inside the pixel.
    let units = |px: i32, from: i32, size: i32| ((px - from) * 65536 + 32768) / size;
    let mouse = |dx, dy, flags: MOUSE_EVENT_FLAGS| {
        send(INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        });
    };
    mouse(
        units(point.x, left, width),
        units(point.y, top, height),
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
    );
    mouse(0, 0, MOUSEEVENTF_LEFTDOWN);
    mouse(0, 0, MOUSEEVENTF_LEFTUP);
}
