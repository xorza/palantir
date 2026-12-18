//! The windowed host on Windows.

use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::UI::Color;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_CLASS_ALREADY_EXISTS, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WAIT_EVENT,
    WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    CreateMemoryResourceNotification, LowMemoryResourceNotification,
};
use windows::Win32::System::Power::{
    POWERBROADCAST_SETTING, RegisterPowerSettingNotification, UnregisterPowerSettingNotification,
};
use windows::Win32::System::SystemServices::GUID_POWER_SAVING_STATUS;
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetMessageW, MSG, PBT_POWERSETTINGCHANGE, PostMessageW, RegisterClassW,
    SPI_GETWHEELSCROLLCHARS, SPI_GETWHEELSCROLLLINES, SYSTEM_PARAMETERS_INFO_ACTION,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_APP, WM_CLOSE, WM_POWERBROADCAST, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED,
    WNDCLASSW,
};
use windows::core::{Error, GUID, PCWSTR, w};
use winit::event_loop::EventLoopBuilder;
use winit::window::WindowAttributes;

use crate::host::winit::input::wheel_steps::WheelSteps;
use crate::host::winit::platform::handoff::Handoff;
use crate::host::winit::system_preferences::DesktopSettings;
use crate::primitives::reduction::Reduction;
use crate::theme::color_scheme::ColorScheme;

mod handoff;

/// `WHEEL_PAGESCROLL`: the lines-per-notch value that means a page per notch. The value is the
/// Win32 headers'; `windows` does not declare it.
const WHEEL_PAGESCROLL: u32 = u32::MAX;

/// What the two settings hold on a stock system, kept where a read fails, as Microsoft's own wheel
/// sample keeps it (<https://devblogs.microsoft.com/oldnewthing/20030807-00/?p=42963>).
const STOCK_WHEEL_SETTING: u32 = 3;

/// Nothing to configure.
pub(super) const fn configure_event_loop<T: 'static>(_builder: &mut EventLoopBuilder<T>) {}

/// Nothing to apply: on Windows the application's identity comes from its executable.
pub(super) const fn with_app_id(
    attrs: WindowAttributes,
    _app_id: Option<&str>,
) -> WindowAttributes {
    attrs
}

/// Windows always holds a double-click time, so none is kept here.
pub(super) const DOUBLE_CLICK_FALLBACK: Option<Duration> = None;

/// The person's scroll settings, read at each wheel event, as Microsoft's sample reads them, since
/// winit reports no change of them. `SPI_GETWHEELSCROLLCHARS` is the horizontal wheel's setting, in
/// characters, which a lane counts as lines, as no character width is known here. Cost: a sideways
/// step is wider than the setting's characters.
pub(super) fn wheel_steps() -> WheelSteps {
    steps_of(
        wheel_setting(SPI_GETWHEELSCROLLLINES),
        wheel_setting(SPI_GETWHEELSCROLLCHARS),
    )
}

fn wheel_setting(setting: SYSTEM_PARAMETERS_INFO_ACTION) -> u32 {
    let mut value = STOCK_WHEEL_SETTING;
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

/// The message the watch's window posts to itself with a saver setting's new value: the value in
/// `wParam`, the setting in `lParam`.
const WM_SAVER_SETTING: u32 = WM_APP;

/// The message the watch's window posts to itself when a desktop setting may have changed.
const WM_DESKTOP_SETTINGS: u32 = WM_APP + 1;

/// The message the watch's drop posts to its window, which ends the thread. Refused: `WM_CLOSE`,
/// which another program sends to every top-level window to ask the app to close
/// (<https://learn.microsoft.com/windows-server/administration/windows-commands/taskkill>).
const WM_STOP_WATCH: u32 = WM_APP + 2;

/// The watch's window class, registered once a process.
const WINDOW_CLASS: PCWSTR = w!("PalantirSystemWatch");

/// Follows the system's settings on a thread of its own, through the messages Windows sends one
/// window: the desktop's, which [`read_desktop`] reads at first and again at each message that
/// tells of a change, and the saver mode's. The window is a hidden top-level one, as a message-only
/// window "does not receive broadcast messages"
/// (<https://learn.microsoft.com/windows/win32/winmsg/window-features#message-only-windows>).
/// Refused: `UISettings`' own events, of which `AnimationsEnabledChanged` needs Windows 10 2004 and
/// none covers the double-click time; a hook on the app's windows, which sees each message sent to
/// them.
///
/// The saver mode comes through two power settings: `GUID_ENERGY_SAVER_STATUS`, Energy saver on
/// Windows 11 24H2 and later, and `GUID_POWER_SAVING_STATUS`, battery saver before it, the route
/// Microsoft gives for battery saver
/// (<https://learn.microsoft.com/windows/win32/power/what-s-new-in-power-management>). Power is
/// reduced while either says so, so one watch serves every version with no version check.
///
/// Both are registered to the window, as Microsoft asks of an interactive app and as Chromium's
/// power monitor does, and the thread's message loop holds the settings' values
/// (<https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-registerpowersettingnotification>).
/// The watch's drop stops the thread, which unregisters both and closes the window before it ends,
/// so no notification outlives what it reads. Refused: `PowerSettingRegisterNotification`'s callback,
/// whose context no documented rule keeps from a callback still running after the unregister;
/// `PowerRegisterForEffectivePowerModeNotifications`, whose modes mix the saver with the
/// performance slider.
#[derive(Debug)]
pub(super) struct SystemWatch {
    window: Arc<Handoff<WindowHandle>>,
    /// The window's thread; `None` where no thread started, which reports nothing.
    thread: Option<JoinHandle<()>>,
}

/// The watch's window handle, which the watch's drop posts its stop to from another thread.
#[derive(Clone, Copy, Debug)]
struct WindowHandle(HWND);

// SAFETY: a window handle names the window to any thread of the process, and the watch only posts
// to it, which Windows allows from any thread.
unsafe impl Send for WindowHandle {}

/// Which saver setting a power setting notification names.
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
    /// An `ENERGY_SAVER_STATUS`.
    energy_saver: u32,
    /// 0 for battery saver off, 1 for on.
    battery_saver: u32,
}

impl SaverStatuses {
    /// These statuses with `setting` at `value`.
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

    /// Reduced while either saver is on, at any level: Energy saver's standard and high-savings
    /// levels both reduce, as palantir has one reduced level.
    const fn power(self) -> Reduction {
        Reduction::of(self.energy_saver != ENERGY_SAVER_OFF || self.battery_saver != 0)
    }
}

impl SystemWatch {
    /// Follow the settings: `on_desktop` runs on the watch's thread with the desktop's, and
    /// `on_power` with the mode as the registrations answer, which Windows does at once; then each
    /// with every change.
    pub(super) fn follow(
        on_desktop: impl Fn(DesktopSettings) + Send + Sync + 'static,
        on_power: impl Fn(Reduction) + Send + Sync + 'static,
    ) -> Self {
        let window = Arc::new(Handoff::new());
        let held = Arc::clone(&window);
        let thread = thread::Builder::new()
            .name("palantir-system-settings".to_owned())
            .spawn(move || {
                if let Err(error) = follow_settings(&held, &on_desktop, &on_power) {
                    log::debug!("the system's settings are not followed: {error}");
                }
            })
            .inspect_err(|error| log::warn!("no thread follows the system's settings: {error}"))
            .ok();
        Self { window, thread }
    }
}

impl Drop for SystemWatch {
    fn drop(&mut self) {
        if let Some(WindowHandle(window)) = self.window.close() {
            // SAFETY: the window lives until its thread reads this message.
            unsafe { PostMessageW(Some(window), WM_STOP_WATCH, WPARAM(0), LPARAM(0)) }.ok();
        }
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

/// Open the window, report the desktop's settings, register both saver settings, and report each
/// change until the watch stops. The window opens before the first read, so no change falls between
/// the two.
fn follow_settings(
    held: &Handoff<WindowHandle>,
    on_desktop: &impl Fn(DesktopSettings),
    on_power: &impl Fn(Reduction),
) -> Result<(), Error> {
    let window = open_window()?;
    if held.file(WindowHandle(window)).is_err() {
        // SAFETY: this thread made the window.
        return unsafe { DestroyWindow(window) };
    }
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
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` is a valid out-parameter; the loop reads this thread's messages.
        match unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 {
            0 => break,
            -1 => {
                log::debug!("the watch's loop failed: {}", Error::from_thread());
                break;
            }
            _ => {}
        }
        match message.message {
            WM_SAVER_SETTING => {
                let setting = SaverSetting::ALL[usize::try_from(message.lParam.0)
                    .expect("the window posts a setting's index")];
                let value =
                    u32::try_from(message.wParam.0).expect("the window posts a setting's DWORD");
                statuses = statuses.with(setting, value);
                on_power(statuses.power());
            }
            WM_DESKTOP_SETTINGS => on_desktop(read_desktop(ui.as_ref())),
            WM_STOP_WATCH => break,
            // SAFETY: `message` came from `GetMessageW`.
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

/// The desktop's settings now: the scheme, the motion and the transparency through `ui`, where it
/// started, as Microsoft has a Win32 app learn them, with each failed read stating nothing.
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

/// The window's procedure: a saver setting's notification and a broadcast that a desktop setting
/// may have changed are posted back to the window, whose message loop holds the values, as a
/// broadcast is sent past the loop, to a sender that waits. A request to close is not the watch's
/// to answer. Every other message is the default's.
unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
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
            // SAFETY: the window is this procedure's own.
            unsafe {
                PostMessageW(
                    Some(window),
                    WM_SAVER_SETTING,
                    WPARAM(usize::try_from(value).expect("a DWORD fits a WPARAM")),
                    LPARAM(setting as isize),
                )
            }
            .ok();
        }
        return LRESULT(1);
    }
    if matches!(
        message,
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED
    ) {
        // SAFETY: the window is this procedure's own.
        unsafe { PostMessageW(Some(window), WM_DESKTOP_SETTINGS, WPARAM(0), LPARAM(0)) }.ok();
        return LRESULT(0);
    }
    if message == WM_CLOSE {
        return LRESULT(0);
    }
    // SAFETY: the arguments are the procedure's own.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// How long the memory watch waits after a warning before it waits on the condition again: the
/// low-memory notification stays signaled while memory stays low, so each wait would return at
/// once, and a purge a frame would starve the app it means to save. One every ten seconds while
/// the system stays low.
const MEMORY_WARNING_COOLDOWN: Duration = Duration::from_secs(10);

/// Follows the system's memory pressure through `CreateMemoryResourceNotification`'s low-memory
/// notification, which Windows signals while available memory is low
/// (<https://learn.microsoft.com/windows/win32/api/memoryapi/nf-memoryapi-creatememoryresourcenotification>),
/// on a thread of its own that waits on it and on a stop event, which the watch's drop sets and
/// then joins the thread.
#[derive(Debug)]
pub(super) struct MemoryPressureWatch {
    stop: Option<OwnedHandle>,
    /// The waiting thread; `None` where it did not start, which reports nothing.
    thread: Option<JoinHandle<()>>,
}

/// A kernel handle the watch owns and closes on drop.
#[derive(Debug)]
struct OwnedHandle(HANDLE);

// SAFETY: a kernel handle names its object to every thread of the process; the waits and the
// close Windows allows from any thread.
unsafe impl Send for OwnedHandle {}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle is open and owned here alone.
        unsafe { CloseHandle(self.0) }.ok();
    }
}

/// The watch's stop event as its thread waits on it, which the watch owns and closes only after
/// the thread ends.
#[derive(Clone, Copy, Debug)]
struct StopEvent(HANDLE);

// SAFETY: as for `OwnedHandle`; the watch joins the thread before it closes the event.
unsafe impl Send for StopEvent {}

impl MemoryPressureWatch {
    /// Follow the pressure: `on_warning` runs on the watch's thread each time the notification is
    /// signaled, at most once a [`MEMORY_WARNING_COOLDOWN`].
    pub(super) fn follow(on_warning: impl Fn() + Send + Sync + 'static) -> Self {
        // SAFETY: both calls take no pointer but the null name, and return owned handles.
        let handles = unsafe {
            CreateMemoryResourceNotification(LowMemoryResourceNotification).and_then(|low| {
                let low = OwnedHandle(low);
                CreateEventW(None, true, false, PCWSTR::null()).map(|stop| (low, OwnedHandle(stop)))
            })
        };
        let (low, stop) = match handles {
            Ok(handles) => handles,
            Err(error) => {
                log::debug!("memory pressure is not followed: {error}");
                return Self {
                    stop: None,
                    thread: None,
                };
            }
        };
        let waits = StopEvent(stop.0);
        let thread = thread::Builder::new()
            .name("palantir-memory-pressure".to_owned())
            .spawn(move || {
                // Whole, so the closure takes the notification's owner and not its handle alone,
                // which edition 2021's disjoint capture would copy out and leave the owner to
                // close the handle under the thread.
                let (stop, low) = (waits, low);
                let cooldown =
                    u32::try_from(MEMORY_WARNING_COOLDOWN.as_millis()).expect("ten seconds in ms");
                loop {
                    // SAFETY: both handles stay open while the thread runs: the watch's drop joins
                    // it before it closes the stop event, and the thread owns the notification.
                    let woke = unsafe { WaitForMultipleObjects(&[stop.0, low.0], false, INFINITE) };
                    if woke != WAIT_EVENT(WAIT_OBJECT_0.0 + 1) {
                        break;
                    }
                    on_warning();
                    // SAFETY: as above.
                    if unsafe { WaitForSingleObject(stop.0, cooldown) } != WAIT_TIMEOUT {
                        break;
                    }
                }
            })
            .inspect_err(|error| log::warn!("no thread follows memory pressure: {error}"))
            .ok();
        Self {
            stop: Some(stop),
            thread,
        }
    }
}

impl Drop for MemoryPressureWatch {
    fn drop(&mut self) {
        if let Some(stop) = &self.stop {
            // SAFETY: the event is open until the field drops, after the join.
            unsafe { SetEvent(stop.0) }.ok();
        }
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

#[cfg(test)]
pub(super) mod internals {
    use winit::event_loop::EventLoopBuilder;
    use winit::platform::windows::EventLoopBuilderExtWindows as _;

    /// Let a test, which runs off the main thread, build an event loop.
    pub(crate) fn any_thread<T: 'static>(builder: &mut EventLoopBuilder<T>) {
        builder.with_any_thread(true);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use windows::UI::Color;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::SystemServices::GUID_POWER_SAVING_STATUS;
    use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
    use windows::Win32::UI::WindowsAndMessaging::{
        SendMessageW, WM_CLOSE, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED,
    };
    use windows::core::GUID;

    use crate::host::winit::input::wheel_steps::WheelSteps;
    use crate::host::winit::platform::{
        GUID_ENERGY_SAVER_STATUS, SaverSetting, SaverStatuses, SystemWatch, WHEEL_PAGESCROLL,
        WindowHandle, scheme_of, steps_of,
    };
    use crate::primitives::reduction::Reduction;
    use crate::theme::color_scheme::ColorScheme;

    /// The watch reports the desktop's settings as it starts, and again at each message that tells
    /// of a change; a request to close neither reports nor ends it, and its drop does, within the
    /// join. The double-click time is the system's.
    #[test]
    fn the_watch_reports_at_each_message_of_a_change() {
        let (sent, reports) = mpsc::channel();
        let watch = SystemWatch::follow(move |settings| sent.send(settings).unwrap(), |_| {});
        let wait = Duration::from_secs(5);
        let first = reports.recv_timeout(wait).unwrap();
        let double_click_ms = unsafe { GetDoubleClickTime() };
        assert_eq!(
            first.double_click,
            Some(Duration::from_millis(double_click_ms.into()))
        );
        let Some(WindowHandle(window)) = watch.window.filed() else {
            panic!("the window is open before the first report");
        };
        let send = |message| unsafe {
            SendMessageW(window, message, Some(WPARAM(0)), Some(LPARAM(0)));
        };
        send(WM_CLOSE);
        for message in [WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED] {
            send(message);
            assert_eq!(reports.recv_timeout(wait), Ok(first), "{message:#x}");
        }
        drop(watch);
        assert!(reports.recv().is_err(), "no report but the four");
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

    /// Each setting's notification sets its own status and keeps the other's: Energy saver off,
    /// standard (1) and high savings (2), with battery saver off and on. Power is full only while
    /// both are off. A GUID that is neither names no setting.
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
