//! The windowed host on Windows.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr;
use std::slice;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use glam::IVec2;
use windows::UI::Color;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_CLASS_ALREADY_EXISTS, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WAIT_EVENT,
    WAIT_FAILED, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    CreateMemoryResourceNotification, LowMemoryResourceNotification,
};
use windows::Win32::System::Power::{
    POWERBROADCAST_SETTING, RegisterPowerSettingNotification, UnregisterPowerSettingNotification,
};
use windows::Win32::System::SystemServices::GUID_POWER_SAVING_STATUS;
use windows::Win32::System::Threading::{GetCurrentThreadId, INFINITE};
use windows::Win32::UI::Input::Ime::{
    CPS_CANCEL, ImmGetContext, ImmNotifyIME, ImmReleaseContext, NI_COMPOSITIONSTR,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GWLP_USERDATA, GetWindowLongPtrW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx,
    PBT_POWERSETTINGCHANGE, PM_REMOVE, PeekMessageW, PostThreadMessageW, QS_ALLINPUT,
    RegisterClassW, SPI_GETWHEELSCROLLCHARS, SPI_GETWHEELSCROLLLINES,
    SYSTEM_PARAMETERS_INFO_ACTION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetWindowLongPtrW,
    SystemParametersInfoW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE, WM_POWERBROADCAST,
    WM_QUERYENDSESSION, WM_QUIT, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED, WNDCLASSW,
};
use windows::core::{Error, GUID, PCWSTR, w};
use winit::dpi::{PhysicalPosition, Position};
use winit::event_loop::EventLoopBuilder;
use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use winit::window::{Window as WinitWindow, WindowAttributes};

use crate::common::thread;
use crate::host::winit::input::wheel_steps::WheelSteps;
use crate::host::winit::platform::handoff::Handoff;
use crate::host::winit::quit_answer::{QuitAnswer, QuitReply};
use crate::host::winit::system_report::DesktopSettings;
use crate::primitives::reduction::Reduction;
use crate::theme::color_scheme::ColorScheme;

mod handoff;

/// `WHEEL_PAGESCROLL`: the lines-per-notch value that means a page per notch. The value is the
/// Win32 headers'; `windows` does not declare it.
const WHEEL_PAGESCROLL: u32 = u32::MAX;

/// What the two settings hold on a stock system, kept where a read fails, as Microsoft's own wheel
/// sample keeps it (<https://devblogs.microsoft.com/oldnewthing/20030807-00/?p=42963>).
const STOCK_WHEEL_SETTING: u32 = 3;

pub(super) const fn configure_event_loop<T: 'static>(_builder: &mut EventLoopBuilder<T>) {}

/// Nothing to apply: on Windows the application's identity comes from its executable.
pub(super) const fn with_app_id(
    attrs: WindowAttributes,
    _app_id: Option<&str>,
) -> WindowAttributes {
    attrs
}

/// winit's physical px in one unit of the space the desktop places windows in, at `scale`: that
/// space is in physical px.
pub(super) const fn desktop_unit(_scale: f64) -> f64 {
    1.0
}

/// The position winit opens a window's frame at `at` with.
pub(super) fn opening_pos(at: IVec2) -> Position {
    PhysicalPosition::new(at.x, at.y).into()
}

/// Windows always holds a double-click time, so none is kept here.
pub(super) const DOUBLE_CLICK_FALLBACK: Option<Duration> = None;

/// The person's scroll settings, read at each wheel event as Microsoft's sample reads them, since
/// winit reports no change of them. `SPI_GETWHEELSCROLLCHARS`, the horizontal wheel's setting in
/// characters, counts as lines here, as no character width is known. Cost: a sideways step is
/// wider than the setting's characters.
pub(super) fn wheel_steps() -> WheelSteps {
    steps_of(
        wheel_setting(SPI_GETWHEELSCROLLLINES),
        wheel_setting(SPI_GETWHEELSCROLLCHARS),
    )
}

/// End the input method's composition in `window`, committing nothing: turning winit's input method
/// off takes the window's context away with the composition still in it. On the window's thread.
pub(super) fn discard_composition(window: &WinitWindow) {
    let handle = window
        .window_handle()
        .expect("an open window has its handle on its own thread")
        .as_raw();
    let RawWindowHandle::Win32(handle) = handle else {
        unreachable!("a window on Windows is Win32's");
    };
    let hwnd = HWND(ptr::with_exposed_provenance_mut::<c_void>(
        handle.hwnd.get().cast_unsigned(),
    ));
    // SAFETY: the window is open and this thread's own, and its context is released once, after its
    // last use. A cancel that fails leaves nothing else to try.
    unsafe {
        let context = ImmGetContext(hwnd);
        if !context.is_invalid() {
            let _ = ImmNotifyIME(context, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
            let _ = ImmReleaseContext(hwnd, context);
        }
    }
}

/// Bring `window`, not minimized, before the person.
pub(super) fn bring_to_front(window: &WinitWindow) {
    window.focus_window();
}

fn wheel_setting(setting: SYSTEM_PARAMETERS_INFO_ACTION) -> u32 {
    let mut value = STOCK_WHEEL_SETTING;
    // SAFETY: `value` is a local of the `u32` the setting is read as.
    let read = unsafe {
        SystemParametersInfoW(
            setting,
            0,
            Some((&raw mut value).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if read.is_ok() {
        value
    } else {
        STOCK_WHEEL_SETTING
    }
}

const fn steps_of(lines: u32, chars: u32) -> WheelSteps {
    WheelSteps {
        vertical_lines: if lines == WHEEL_PAGESCROLL {
            None
        } else {
            Some(lines as f32)
        },
        horizontal_lines: chars as f32,
    }
}

/// `GUID_ENERGY_SAVER_STATUS` from WinNT.h, which `windows` 0.62 does not declare. Microsoft's
/// table of power setting GUIDs gives it, and Windows 11 25H2 answers a registration for it
/// (<https://learn.microsoft.com/windows/win32/power/power-setting-guids>).
const GUID_ENERGY_SAVER_STATUS: GUID = GUID::from_u128(0x550e8400_e29b_41d4_a716_446655440000);

/// `ENERGY_SAVER_OFF` of `ENERGY_SAVER_STATUS`, beside `ENERGY_SAVER_STANDARD` (1) and
/// `ENERGY_SAVER_HIGH_SAVINGS` (2).
const ENERGY_SAVER_OFF: u32 = 0;

/// The message the window's procedure posts to its thread with a saver setting's new value: the
/// value in `wParam`, the setting in `lParam`. This and the two below are thread messages, which
/// carry no window: another program's `WM_APP` broadcast reaches the window alone, so none of its
/// values are read. Refused: posting them to the window, where only a check of the values tells
/// the two apart.
const WM_SAVER_SETTING: u32 = WM_APP;

/// The message the window's procedure posts to its thread when a desktop setting may have changed.
const WM_DESKTOP_SETTINGS: u32 = WM_APP + 1;

/// The message the watch's drop posts to its thread, which ends it. Refused: `WM_CLOSE`,
/// which another program sends to every top-level window to ask the app to close
/// (<https://learn.microsoft.com/windows-server/administration/windows-commands/taskkill>).
const WM_STOP_WATCH: u32 = WM_APP + 2;

/// The watch's window class, registered once a process.
const WINDOW_CLASS: PCWSTR = w!("PalantirSystemWatch");

/// Follows the system's settings, its memory pressure and the end of the session ([`OnQuery`]) on
/// one thread of its own, which waits on the low-memory notification ([`LowMemory`]) beside its
/// messages. The desktop's settings ([`read_desktop`]) are read at first and at each message that
/// tells of a change. The window is a hidden top-level one, as a message-only window "does not
/// receive broadcast messages" (<https://learn.microsoft.com/windows/win32/winmsg/window-features#message-only-windows>).
/// Refused: `UISettings`' own events, of which `AnimationsEnabledChanged` needs Windows 10 2004
/// and none covers the double-click time; a hook on the app's windows, which sees each message
/// sent to them.
///
/// The saver mode comes through two power settings: `GUID_ENERGY_SAVER_STATUS`, Energy saver on
/// Windows 11 24H2 and later, and `GUID_POWER_SAVING_STATUS`, battery saver before it, the route
/// Microsoft gives for battery saver
/// (<https://learn.microsoft.com/windows/win32/power/what-s-new-in-power-management>). Power is
/// reduced while either says so, so one watch serves every version with no version check.
///
/// Both are registered to the window, as Microsoft asks of an interactive app and as Chromium's
/// power monitor does
/// (<https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-registerpowersettingnotification>).
/// The watch's drop stops the thread, which unregisters both and closes the window before it ends.
/// Refused: `PowerSettingRegisterNotification`'s callback, whose context no documented rule keeps
/// from a callback still running after the unregister;
/// `PowerRegisterForEffectivePowerModeNotifications`, whose modes mix the saver with the
/// performance slider.
#[derive(Debug)]
pub(super) struct SystemWatch {
    /// The thread's id, filed once it has a message queue.
    thread_id: Arc<Handoff<u32>>,
    /// Told of the stop by the drop, which ends a wait for the app's answer: the message that
    /// stops the thread comes after it.
    queries: Sender<QueryEvent>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SaverSetting {
    EnergySaver,
    BatterySaver,
}

impl SaverSetting {
    const ALL: [Self; 2] = [Self::EnergySaver, Self::BatterySaver];

    const fn guid(self) -> GUID {
        match self {
            Self::EnergySaver => GUID_ENERGY_SAVER_STATUS,
            Self::BatterySaver => GUID_POWER_SAVING_STATUS,
        }
    }

    fn of(guid: GUID) -> Option<Self> {
        Self::ALL.into_iter().find(|setting| setting.guid() == guid)
    }
}

/// The last value of each saver setting; 0, off, until its first notification.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SaverStatuses {
    energy_saver: u32,
    /// 0 for battery saver off, 1 for on.
    battery_saver: u32,
}

impl SaverStatuses {
    const fn with(self, setting: SaverSetting, value: u32) -> Self {
        match setting {
            SaverSetting::EnergySaver => Self {
                energy_saver: value,
                ..self
            },
            SaverSetting::BatterySaver => Self {
                battery_saver: value,
                ..self
            },
        }
    }

    /// Reduced while either saver is on, at any level, as palantir has one reduced level.
    const fn power(self) -> Reduction {
        Reduction::of(self.energy_saver != ENERGY_SAVER_OFF || self.battery_saver != 0)
    }
}

impl SystemWatch {
    /// Follow the settings: `on_desktop` runs on the watch's thread with the desktop's, and
    /// `on_power` with the mode as the registrations answer at once; then each with every change.
    /// `on_low_memory` runs there too while memory is low, at most once a [`LOW_MEMORY_COOLDOWN`].
    /// `on_quit` runs there as a sign-out or a shutdown asks, and the answer holds it.
    pub(super) fn follow(
        on_desktop: impl Fn(DesktopSettings) + Send + Sync + 'static,
        on_power: impl Fn(Reduction) + Send + Sync + 'static,
        on_low_memory: impl Fn() + Send + Sync + 'static,
        on_quit: impl Fn(QuitReply) + Send + 'static,
    ) -> Self {
        let thread_id = Arc::new(Handoff::new());
        let held = Arc::clone(&thread_id);
        let (queries, events) = mpsc::channel();
        let answers = queries.clone();
        let thread = thread::spawn("palantir-system", move || {
            let on_query = OnQuery {
                on_quit: Box::new(on_quit),
                answers,
                events,
                asked: Cell::new(0),
                timeout: QUERY_TIMEOUT,
            };
            if let Err(error) =
                follow_system(&held, &on_query, &on_desktop, &on_power, &on_low_memory)
            {
                log::debug!("the system's settings are not followed: {error}");
            }
        });
        Self {
            thread_id,
            queries,
            thread: Some(thread),
        }
    }
}

impl Drop for SystemWatch {
    fn drop(&mut self) {
        // Refused by a thread that ended by itself.
        self.queries.send(QueryEvent::Stopped).ok();
        if let Some(thread_id) = self.thread_id.close() {
            // A thread that ended by itself refuses the message, and its id is no other's while
            // its handle is held.
            post_to_thread(thread_id, WM_STOP_WATCH, WPARAM(0), LPARAM(0));
        }
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

/// Open the window, report the desktop's settings, register both saver settings, and report each
/// change and each low-memory warning until the watch stops. The window opens before the first
/// read, so no change falls between the two.
fn follow_system(
    held: &Handoff<u32>,
    on_query: &OnQuery,
    on_desktop: &impl Fn(DesktopSettings),
    on_power: &impl Fn(Reduction),
    on_low_memory: &impl Fn(),
) -> Result<(), Error> {
    let window = open_window()?;
    // Filed after the window, whose creation made the thread's queue.
    // SAFETY: the call takes nothing.
    if held.file(unsafe { GetCurrentThreadId() }).is_err() {
        // SAFETY: this thread made the window.
        return unsafe { DestroyWindow(window) };
    }
    // SAFETY: this thread made the window and destroys it below, while `on_query` is borrowed; the
    // procedure alone reads the pointer, on this thread.
    unsafe {
        SetWindowLongPtrW(
            window,
            GWLP_USERDATA,
            ptr::from_ref(on_query).expose_provenance().cast_signed(),
        )
    };
    let ui = UISettings::new()
        .inspect_err(|error| log::debug!("the desktop's settings are not read: {error}"))
        .ok();
    on_desktop(read_desktop(ui.as_ref()));
    let registrations = SaverSetting::ALL.map(|setting| {
        let guid = setting.guid();
        // SAFETY: the window lives until both registrations end below.
        unsafe {
            RegisterPowerSettingNotification(
                HANDLE(window.0),
                &raw const guid,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            )
        }
        .inspect_err(|error| log::debug!("the saver setting {setting:?} is not followed: {error}"))
        .ok()
    });
    let mut statuses = SaverStatuses::default();
    let mut memory = LowMemory::of_system();
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` is a valid out-parameter; the loop reads this thread's messages.
        if !unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            match memory.wait() {
                Ok(Woke::Message) => {}
                Ok(Woke::LowMemory) => on_low_memory(),
                Err(error) => {
                    log::debug!("the watch's loop failed: {error}");
                    break;
                }
            }
            continue;
        }
        let to_thread = message.hwnd.is_invalid();
        match message.message {
            WM_SAVER_SETTING if to_thread => {
                let setting = SaverSetting::ALL[usize::try_from(message.lParam.0)
                    .expect("the procedure posts a setting's index")];
                let value =
                    u32::try_from(message.wParam.0).expect("the procedure posts a setting's DWORD");
                statuses = statuses.with(setting, value);
                on_power(statuses.power());
            }
            WM_DESKTOP_SETTINGS if to_thread => on_desktop(read_desktop(ui.as_ref())),
            WM_STOP_WATCH if to_thread => break,
            WM_QUIT => break,
            // SAFETY: `message` came from `PeekMessageW`.
            _ => unsafe {
                DispatchMessageW(&raw const message);
            },
        }
    }
    for registration in registrations.into_iter().flatten() {
        // SAFETY: the handle came from `RegisterPowerSettingNotification`, unregistered once.
        unsafe { UnregisterPowerSettingNotification(registration) }.ok();
    }
    // SAFETY: this thread made the window.
    unsafe { DestroyWindow(window) }
}

/// The desktop's settings now: the scheme, the motion and the transparency through `ui`, as
/// Microsoft has a Win32 app learn them, with each failed read stating nothing.
fn read_desktop(ui: Option<&UISettings>) -> DesktopSettings {
    fn answer<T>(read: Option<Result<T, Error>>) -> Option<T> {
        read?
            .inspect_err(|error| log::debug!("a desktop setting is not read: {error}"))
            .ok()
    }
    // SAFETY: the call takes nothing and reads a setting every session has.
    let double_click_ms = unsafe { GetDoubleClickTime() };
    DesktopSettings {
        color_scheme: answer(ui.map(|ui| ui.GetColorValue(UIColorType::Foreground))).map(scheme_of),
        double_click: Some(Duration::from_millis(double_click_ms.into())),
        motion: Reduction::of(answer(ui.map(UISettings::AnimationsEnabled)) == Some(false)),
        transparency: Reduction::of(
            answer(ui.map(UISettings::AdvancedEffectsEnabled)) == Some(false),
        ),
    }
}

/// The scheme whose text is `foreground`: a light text is the dark scheme's, by the perceived
/// brightness and the threshold Microsoft gives
/// (<https://learn.microsoft.com/windows/apps/desktop/modernize/ui/apply-windows-themes#know-when-dark-mode-is-enabled>).
fn scheme_of(foreground: Color) -> ColorScheme {
    let Color { R, G, B, .. } = foreground;
    if 5 * u32::from(G) + 2 * u32::from(R) + u32::from(B) > 8 * 128 {
        ColorScheme::Dark
    } else {
        ColorScheme::Light
    }
}

/// A hidden top-level window of [`WINDOW_CLASS`], registering the class on first use.
fn open_window() -> Result<HWND, Error> {
    // SAFETY: `None` names the executable's own module.
    let instance = HINSTANCE::from(unsafe { GetModuleHandleW(None) }?);
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        lpszClassName: WINDOW_CLASS,
        ..WNDCLASSW::default()
    };
    // SAFETY: `class` names a window procedure and a class name that live for the process.
    if unsafe { RegisterClassW(&raw const class) } == 0 {
        let error = Error::from_thread();
        if error.code() != ERROR_CLASS_ALREADY_EXISTS.to_hresult() {
            return Err(error);
        }
    }
    // SAFETY: the class is registered above.
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            WINDOW_CLASS,
            PCWSTR::null(),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

/// How long a sign-out waits for the app's answer: the time Windows gives an app before it shows the
/// person that one holds the shutdown
/// (<https://learn.microsoft.com/previous-versions/windows/desktop/mpc/application-shutdown-changes-in-windows-vista>).
const QUERY_TIMEOUT: Duration = Duration::from_secs(5);

/// What the watch's window answers `WM_QUERYENDSESSION` with, which Windows sends each top-level
/// window, a hidden one too, before a sign-out or a shutdown; winit passes it to
/// `DefWindowProcW`, which agrees. A refusal has Windows name the app to the person, who then goes
/// back to it or ends it. As Qt asks the app inside the message and answers with what it said
/// ([`qwindowscontext.cpp`](https://github.com/qt/qtbase/blob/dev/src/plugins/platforms/windows/qwindowscontext.cpp)).
/// Cost: a window with nothing to keep closes as Windows asks, though another app may yet refuse, as
/// on macOS. Refused: `WM_ENDSESSION`, which comes once nothing can stop the end; a hook on the app's
/// windows, as winit's sees posted messages alone; `ShutdownBlockReasonCreate`, whose text a person
/// reads and palantir writes none.
struct OnQuery {
    on_quit: Box<dyn Fn(QuitReply)>,
    answers: Sender<QueryEvent>,
    /// At most an answer a query, and the stop.
    events: Receiver<QueryEvent>,
    /// How many queries were put to the app, the number of the last.
    asked: Cell<u32>,
    timeout: Duration,
}

/// What ends the wait for the app's answer.
#[derive(Clone, Copy, Debug)]
enum QueryEvent {
    /// The answer to the query of that number, which may come once the query has timed out.
    Answered(u32, QuitAnswer),
    /// The watch's owner drops it.
    Stopped,
}

impl OnQuery {
    /// Whether the session may end. An app that does not answer in time may hold unsaved work, so it
    /// refuses; a watch that stops has no app left to ask, so it agrees.
    fn agrees(&self) -> bool {
        let query = self.asked.get() + 1;
        self.asked.set(query);
        let answers = self.answers.clone();
        (self.on_quit)(QuitReply::new(move |answer| {
            answers.send(QueryEvent::Answered(query, answer)).ok();
        }));
        let deadline = Instant::now() + self.timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left) {
                Ok(QueryEvent::Answered(to, _)) if to != query => {}
                Ok(QueryEvent::Answered(_, answer)) => return answer == QuitAnswer::Quits,
                Ok(QueryEvent::Stopped) => {
                    // Kept for the next query, which may come before the message that ends the
                    // thread.
                    self.answers.send(QueryEvent::Stopped).ok();
                    return true;
                }
                Err(RecvTimeoutError::Timeout) => return false,
                Err(RecvTimeoutError::Disconnected) => {
                    unreachable!("`answers` is a sender of its own")
                }
            }
        }
    }
}

/// Post one of the watch's messages to its thread, `thread_id`; one that has ended takes none.
fn post_to_thread(thread_id: u32, message: u32, wparam: WPARAM, lparam: LPARAM) {
    // SAFETY: the message carries no pointer.
    unsafe { PostThreadMessageW(thread_id, message, wparam, lparam) }.ok();
}

/// The window's procedure: a saver setting's notification and a broadcast that a desktop setting
/// may have changed are posted to the thread, whose message loop holds the values, as a broadcast
/// is sent past the loop to a sender that waits. A request to close is not the watch's
/// to answer.
unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the call takes nothing; a window's procedure runs on the thread that made it.
    let thread_id = unsafe { GetCurrentThreadId() };
    if message == WM_POWERBROADCAST && wparam.0 == PBT_POWERSETTINGCHANGE as usize {
        let setting = lparam.0 as *const POWERBROADCAST_SETTING;
        // SAFETY: Windows hands a `POWERBROADCAST_SETTING` whose `Data` holds `DataLength` bytes,
        // read through the raw pointer, as the struct declares one byte of them; bytes need no
        // alignment.
        let notified = unsafe {
            ((*setting).DataLength == 4).then(|| {
                let data = (&raw const (*setting).Data).cast::<[u8; 4]>();
                ((*setting).PowerSetting, u32::from_ne_bytes(data.read()))
            })
        };
        if let Some((guid, value)) = notified
            && let Some(setting) = SaverSetting::of(guid)
        {
            post_to_thread(
                thread_id,
                WM_SAVER_SETTING,
                WPARAM(usize::try_from(value).expect("a DWORD fits a WPARAM")),
                LPARAM(setting as isize),
            );
        }
        return LRESULT(1);
    }
    if matches!(
        message,
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED
    ) {
        post_to_thread(thread_id, WM_DESKTOP_SETTINGS, WPARAM(0), LPARAM(0));
        return LRESULT(0);
    }
    if message == WM_CLOSE {
        return LRESULT(0);
    }
    if message == WM_QUERYENDSESSION {
        // SAFETY: null until `follow_system` files its `OnQuery`, which then outlives the window.
        let on_query = unsafe {
            ptr::with_exposed_provenance::<OnQuery>(
                GetWindowLongPtrW(window, GWLP_USERDATA).cast_unsigned(),
            )
            .as_ref()
        };
        return LRESULT(on_query.is_none_or(OnQuery::agrees).into());
    }
    // SAFETY: the arguments are the procedure's own.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// How long the watch leaves the low-memory notification alone after a warning: it stays signaled
/// while memory stays low, so each wait would return at once, and a purge a frame would starve the
/// app. One warning every ten seconds.
const LOW_MEMORY_COOLDOWN: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Woke {
    Message,
    LowMemory,
}

/// The system's low-memory notification, which the watch's thread waits on beside its messages.
#[derive(Debug)]
struct LowMemory {
    /// `None` where Windows gives none, which warns of nothing.
    notification: Option<OwnedHandle>,
    cooldown: Duration,
    quiet_until: Option<Instant>,
}

#[derive(Debug)]
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle is open and owned here alone.
        unsafe { CloseHandle(self.0) }.ok();
    }
}

impl LowMemory {
    /// The notification Windows signals while available memory is low
    /// (<https://learn.microsoft.com/windows/win32/api/memoryapi/nf-memoryapi-creatememoryresourcenotification>).
    fn of_system() -> Self {
        // SAFETY: the call takes no pointer and returns an owned handle.
        let notification =
            unsafe { CreateMemoryResourceNotification(LowMemoryResourceNotification) }
                .inspect_err(|error| log::debug!("memory pressure is not followed: {error}"))
                .ok()
                .map(OwnedHandle);
        Self {
            notification,
            cooldown: LOW_MEMORY_COOLDOWN,
            quiet_until: None,
        }
    }

    /// Wait for a message to this thread or, past the cooldown of the last warning, for low memory.
    fn wait(&mut self) -> Result<Woke, Error> {
        loop {
            let quiet = self
                .quiet_until
                .map(|until| until.saturating_duration_since(Instant::now()))
                .filter(|left| !left.is_zero());
            let (handles, timeout_ms) = match (&self.notification, quiet) {
                (Some(notification), None) => (slice::from_ref(&notification.0), INFINITE),
                // Rounded up, so the wait never ends just before the cooldown.
                (Some(_), Some(left)) => (
                    &[][..],
                    u32::try_from(left.as_millis() + 1).expect("a cooldown is seconds"),
                ),
                (None, _) => (&[][..], INFINITE),
            };
            // SAFETY: the one handle is open while `self` is borrowed.
            let woke = unsafe {
                MsgWaitForMultipleObjectsEx(
                    Some(handles),
                    timeout_ms,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                )
            };
            match woke {
                WAIT_TIMEOUT => {}
                WAIT_FAILED => return Err(Error::from_thread()),
                // The index past the handles is the messages'.
                WAIT_EVENT(idx) if idx as usize == handles.len() => return Ok(Woke::Message),
                _ => {
                    self.quiet_until = Some(Instant::now() + self.cooldown);
                    return Ok(Woke::LowMemory);
                }
            }
        }
    }
}

#[cfg(test)]
pub(super) mod test_internals {
    use winit::event_loop::EventLoopBuilder;
    use winit::platform::windows::EventLoopBuilderExtWindows as _;

    /// Let a test, which runs off the main thread, build an event loop.
    pub(crate) fn any_thread<T: 'static>(builder: &mut EventLoopBuilder<T>) {
        builder.with_any_thread(true);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use windows::UI::Color;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::SystemServices::GUID_POWER_SAVING_STATUS;
    use windows::Win32::System::Threading::{CreateEventW, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetWindowThreadProcessId, MSG, PM_REMOVE, PeekMessageW, PostMessageW,
        PostThreadMessageW, SendMessageW, WM_APP, WM_CLOSE, WM_QUERYENDSESSION, WM_SETTINGCHANGE,
        WM_SYSCOLORCHANGE, WM_THEMECHANGED,
    };
    use windows::core::{GUID, PCWSTR};

    use crate::host::winit::input::wheel_steps::WheelSteps;
    use crate::host::winit::platform::{
        GUID_ENERGY_SAVER_STATUS, LowMemory, OnQuery, OwnedHandle, QueryEvent, SaverSetting,
        SaverStatuses, SystemWatch, WHEEL_PAGESCROLL, WINDOW_CLASS, WM_DESKTOP_SETTINGS,
        WM_SAVER_SETTING, WM_STOP_WATCH, Woke, scheme_of, steps_of,
    };
    use crate::host::winit::quit_answer::{QuitAnswer, QuitReply};
    use crate::primitives::reduction::Reduction;
    use crate::theme::color_scheme::ColorScheme;

    /// The watch reports the desktop's settings as it starts and at each message that tells of a
    /// change; a request to close neither reports nor ends it, and its drop does. Another
    /// program's messages under the watch's own numbers, a setting past the list, one before it
    /// and a stop, leave it running. The end of the session gets the app's answer. The double-click
    /// time is the system's.
    #[test]
    fn the_watch_reports_at_each_message_of_a_change() {
        let (sent, reports) = mpsc::channel();
        let (answer, answers) = mpsc::channel();
        let watch = SystemWatch::follow(
            move |settings| sent.send(settings).unwrap(),
            |_| {},
            || {},
            move |reply| reply.give(answers.recv().unwrap()),
        );
        let wait = Duration::from_secs(5);
        let first = reports.recv_timeout(wait).unwrap();
        // SAFETY: `GetDoubleClickTime` takes no argument.
        let double_click_ms = unsafe { GetDoubleClickTime() };
        assert_eq!(
            first.double_click,
            Some(Duration::from_millis(double_click_ms.into()))
        );
        let thread_id = watch
            .thread_id
            .filed()
            .expect("the thread is filed before the first report");
        let window = window_of(thread_id);
        // SAFETY: `window` is the watch's live window, and the messages carry no pointer.
        let send =
            |message| unsafe { SendMessageW(window, message, Some(WPARAM(0)), Some(LPARAM(0))) };
        send(WM_CLOSE);
        for (said, agrees) in [(QuitAnswer::KeepsOpen, 0), (QuitAnswer::Quits, 1)] {
            answer.send(said).unwrap();
            assert_eq!(send(WM_QUERYENDSESSION), LRESULT(agrees), "{said:?}");
        }
        for message in [WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED] {
            send(message);
            assert_eq!(reports.recv_timeout(wait), Ok(first), "{message:#x}");
        }
        for (message, lparam) in [
            (WM_SAVER_SETTING, 7),
            (WM_SAVER_SETTING, -1),
            (WM_DESKTOP_SETTINGS, 0),
            (WM_STOP_WATCH, 0),
        ] {
            // SAFETY: `window` is the watch's live window, and the message carries no pointer.
            unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(lparam)) }.unwrap();
            send(WM_SETTINGCHANGE);
            assert_eq!(
                reports.recv_timeout(wait),
                Ok(first),
                "after a foreign {message:#x} of {lparam}"
            );
        }
        drop(watch);
        assert!(reports.recv().is_err(), "no report but the eight");
    }

    /// The session ends as the app agrees, and where nobody is left to answer; an app that keeps a
    /// window open, or that does not answer in time, holds it, and its late answer is no later
    /// query's. A stop ends the wait of each query after it.
    #[test]
    fn the_session_ends_unless_the_app_holds_it() {
        let short = Duration::from_millis(20);
        // Far over any stall of the machine, so an end before it is no timeout.
        let long = Duration::from_secs(60);
        let (asked, asks) = mpsc::channel();
        let (answers, events) = mpsc::channel();
        let mut query = OnQuery {
            on_quit: Box::new(|reply| reply.give(QuitAnswer::Quits)),
            answers: answers.clone(),
            events,
            asked: Cell::new(0),
            timeout: long,
        };
        assert!(query.agrees());
        query.on_quit = Box::new(|reply| reply.give(QuitAnswer::KeepsOpen));
        assert!(!query.agrees());
        query.on_quit = Box::new(drop);
        assert!(query.agrees());

        query.on_quit = Box::new(move |reply| asked.send(reply).unwrap());
        query.timeout = short;
        assert!(!query.agrees());
        // Late, so it answers no later query.
        let late: QuitReply = asks.recv().unwrap();
        late.give(QuitAnswer::Quits);
        assert!(!query.agrees());

        query.timeout = long;
        answers.send(QueryEvent::Stopped).unwrap();
        let started = Instant::now();
        for query_after in 1..=2 {
            assert!(query.agrees(), "query {query_after} after the stop");
        }
        assert!(started.elapsed() < long);
    }

    /// The watch's window that the thread `thread_id` made, as other watches of the process have
    /// windows of the class too.
    fn window_of(thread_id: u32) -> HWND {
        let mut last = None;
        loop {
            // SAFETY: `last` is a window the call found, and the class name is a constant.
            let window = unsafe { FindWindowExW(None, last, WINDOW_CLASS, PCWSTR::null()) }
                .expect("the thread has a window of the class");
            // SAFETY: the call takes a window and no out-parameter.
            if unsafe { GetWindowThreadProcessId(window, None) } == thread_id {
                return window;
            }
            last = Some(window);
        }
    }

    /// A notification that stays signaled warns at once and then once a cooldown; a message ends
    /// a wait in the cooldown, whose rest still passes before the next warning. With no
    /// notification, messages alone end a wait.
    #[test]
    fn low_memory_warns_once_a_cooldown_beside_the_messages() {
        let cooldown = Duration::from_millis(100);
        // SAFETY: every argument is null or plain data.
        let set = unsafe { CreateEventW(None, true, true, PCWSTR::null()) }.unwrap();
        let mut memory = LowMemory {
            notification: Some(OwnedHandle(set)),
            cooldown,
            quiet_until: None,
        };
        let mut message = MSG::default();
        let mut take =
            // SAFETY: `message` is a local the call writes.
            || unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool();
        // Makes the thread's queue, which a post needs.
        assert!(!take());

        let start = Instant::now();
        assert_eq!(memory.wait(), Ok(Woke::LowMemory));
        // SAFETY: the message carries no pointer.
        unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_APP, WPARAM(0), LPARAM(0)) }.unwrap();
        assert_eq!(memory.wait(), Ok(Woke::Message));
        assert!(take());
        assert_eq!(memory.wait(), Ok(Woke::LowMemory));
        assert!(start.elapsed() >= cooldown);

        memory.notification = None;
        // SAFETY: the message carries no pointer.
        unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_APP, WPARAM(0), LPARAM(0)) }.unwrap();
        assert_eq!(
            memory.wait(),
            Ok(Woke::Message),
            "no notification warns of nothing"
        );
    }

    /// A light text is the dark scheme's: white and black, and the two grays on either side of the
    /// threshold, `8 × 128 = 5G + 2R + B`. Green weighs the most: full green alone is light,
    /// `5 × 255 = 1275`, and full red with full blue is not, `3 × 255 = 765`.
    #[test]
    fn a_light_text_is_the_dark_schemes() {
        for (r, g, b, scheme) in [
            (255, 255, 255, ColorScheme::Dark),
            (0, 0, 0, ColorScheme::Light),
            (128, 128, 128, ColorScheme::Light),
            (129, 129, 129, ColorScheme::Dark),
            (0, 255, 0, ColorScheme::Dark),
            (255, 0, 255, ColorScheme::Light),
        ] {
            let text = Color {
                A: 255,
                R: r,
                G: g,
                B: b,
            };
            assert_eq!(scheme_of(text), scheme, "{r} {g} {b}");
        }
    }

    /// Each setting's notification sets its own status and keeps the other's. Power is full only
    /// while both are off. A GUID that is neither names no setting.
    #[test]
    fn either_saver_on_at_any_level_reduces_power() {
        assert_eq!(
            SaverSetting::of(GUID_ENERGY_SAVER_STATUS),
            Some(SaverSetting::EnergySaver)
        );
        assert_eq!(
            SaverSetting::of(GUID_POWER_SAVING_STATUS),
            Some(SaverSetting::BatterySaver)
        );
        assert_eq!(SaverSetting::of(GUID::zeroed()), None);
        for (energy_saver, battery_saver, power) in [
            (0, 0, Reduction::Unreduced),
            (1, 0, Reduction::Reduced),
            (2, 0, Reduction::Reduced),
            (0, 1, Reduction::Reduced),
            (2, 1, Reduction::Reduced),
        ] {
            let statuses = SaverStatuses::default()
                .with(SaverSetting::BatterySaver, battery_saver)
                .with(SaverSetting::EnergySaver, energy_saver);
            assert_eq!(
                statuses,
                SaverStatuses {
                    energy_saver,
                    battery_saver,
                },
                "each setting keeps the other's"
            );
            assert_eq!(
                statuses.power(),
                power,
                "energy saver {energy_saver}, battery saver {battery_saver}"
            );
        }
    }

    /// The stock three lines, a setting of none, and a page per notch, which only the vertical
    /// setting can state.
    #[test]
    fn each_setting_gives_its_step() {
        let rows = [
            (3, 3, Some(3.0), 3.0),
            (0, 5, Some(0.0), 5.0),
            (WHEEL_PAGESCROLL, 1, None, 1.0),
        ];
        for (lines, chars, vertical_lines, horizontal_lines) in rows {
            assert_eq!(
                steps_of(lines, chars),
                WheelSteps {
                    vertical_lines,
                    horizontal_lines,
                },
                "{lines} lines, {chars} chars",
            );
        }
    }
}
