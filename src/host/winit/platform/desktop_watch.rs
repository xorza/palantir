//! [`DesktopWatch`]: the desktop's settings on macOS, through AppKit.

use std::ffi::c_void;
use std::fmt;
use std::ptr;
use std::sync::Mutex;
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{
    AllocAnyThread as _, DeclaredClass as _, MainThreadMarker, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSEvent,
    NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSKeyValueChangeKey, NSKeyValueChangeNewKey, NSKeyValueObservingOptions,
    NSObject, NSObjectNSKeyValueObserverRegistration as _, NSString, ns_string,
};

use crate::common::sync::MutexExt as _;
use crate::host::winit::system_report::DesktopSettings;
use crate::primitives::reduction::Reduction;
use crate::theme::color_scheme::ColorScheme;

/// Follows the desktop's settings with one observer: the scheme through key-value observing of
/// `NSApplication.effectiveAppearance`, and the motion and the transparency at each
/// `NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification`. macOS tells of no change of the
/// double-click time, so it is read once. The observer leaves both on drop. AppKit keeps the
/// application to the main thread, and this holds it, so the watch stays and drops there.
#[derive(Debug)]
pub(super) struct DesktopWatch {
    application: Retained<NSApplication>,
    observer: Retained<DesktopObserver>,
}

impl DesktopWatch {
    /// Follow the settings, on the main thread: `on_change` runs with them before this returns,
    /// then on the thread that posts each change. The observer joins before the first read, so no
    /// change falls between the two.
    pub(super) fn follow(on_change: impl Fn(DesktopSettings) + Send + Sync + 'static) -> Self {
        let main = MainThreadMarker::new().expect("the event loop runs on the main thread");
        let application = NSApplication::sharedApplication(main);
        let observer = DesktopObserver::alloc().set_ivars(ObserverIvars {
            held: Mutex::default(),
            on_change: Box::new(on_change),
        });
        // SAFETY: the instance is allocated and its ivars are set.
        let observer: Retained<DesktopObserver> = unsafe { msg_send![super(observer), init] };
        // SAFETY: the observer answers the key path's method and the selector, and leaves both
        // before the watch drops its share (`Drop`).
        unsafe {
            application.addObserver_forKeyPath_options_context(
                &observer,
                effective_appearance(),
                NSKeyValueObservingOptions::New,
                ptr::null_mut(),
            );
            NSWorkspace::sharedWorkspace()
                .notificationCenter()
                .addObserver_selector_name_object(
                    &observer,
                    sel!(accessibilityDisplayOptionsDidChange),
                    Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                    None,
                );
        }
        observer.update(|held| {
            let DisplayReductions {
                motion,
                transparency,
            } = DisplayReductions::read();
            *held = DesktopSettings {
                color_scheme: scheme_of(&application.effectiveAppearance()),
                double_click: Duration::try_from_secs_f64(NSEvent::doubleClickInterval()).ok(),
                motion,
                transparency,
                wheel_lines: None,
            };
        });
        Self {
            application,
            observer,
        }
    }
}

impl Drop for DesktopWatch {
    fn drop(&mut self) {
        // SAFETY: the observer joined both in `follow`.
        unsafe {
            self.application
                .removeObserver_forKeyPath(&self.observer, effective_appearance());
            NSWorkspace::sharedWorkspace()
                .notificationCenter()
                .removeObserver(&self.observer);
        }
    }
}

struct ObserverIvars {
    /// The settings as the last change left them. Held through each report, so two threads'
    /// reports arrive in the order of their changes.
    held: Mutex<DesktopSettings>,
    on_change: Box<dyn Fn(DesktopSettings) + Send + Sync>,
}

impl fmt::Debug for ObserverIvars {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ObserverIvars")
            .field("held", &self.held)
            .finish_non_exhaustive()
    }
}

define_class! {
    // SAFETY: `NSObject` has no subclassing requirements, and the class implements no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "PalantirDesktopObserver"]
    #[ivars = ObserverIvars]
    #[derive(Debug)]
    struct DesktopObserver;

    impl DesktopObserver {
        #[unsafe(method(accessibilityDisplayOptionsDidChange))]
        fn accessibility_display_options_did_change(&self) {
            self.update(|held| {
                let DisplayReductions { motion, transparency } = DisplayReductions::read();
                held.motion = motion;
                held.transparency = transparency;
            });
        }

        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe_value(
            &self,
            _key_path: Option<&NSString>,
            _object: Option<&AnyObject>,
            change: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
            _context: *mut c_void,
        ) {
            // SAFETY: the constant is Foundation's own.
            let new = unsafe { NSKeyValueChangeNewKey };
            let new = change.and_then(|change| change.objectForKey(new));
            let appearance = new
                .as_deref()
                .and_then(AnyObject::downcast_ref::<NSAppearance>)
                .expect("the one key path observed has an appearance, asked for with each change");
            let color_scheme = scheme_of(appearance);
            self.update(|held| held.color_scheme = color_scheme);
        }
    }
}

impl DesktopObserver {
    /// Change the settings held, and report them. `change` reads the system under the lock, so an
    /// older read never replaces a newer one.
    fn update(&self, change: impl FnOnce(&mut DesktopSettings)) {
        let ObserverIvars { held, on_change } = self.ivars();
        let mut held = held.lock_unpoisoned();
        change(&mut held);
        on_change(*held);
    }
}

/// The two reductions a person asks of the display.
#[derive(Debug)]
struct DisplayReductions {
    motion: Reduction,
    transparency: Reduction,
}

impl DisplayReductions {
    fn read() -> Self {
        let workspace = NSWorkspace::sharedWorkspace();
        Self {
            motion: Reduction::of(workspace.accessibilityDisplayShouldReduceMotion()),
            transparency: Reduction::of(workspace.accessibilityDisplayShouldReduceTransparency()),
        }
    }
}

fn effective_appearance() -> &'static NSString {
    ns_string!("effectiveAppearance")
}

/// The scheme nearest `appearance`, which may be one of the high-contrast or vibrant ones.
fn scheme_of(appearance: &NSAppearance) -> Option<ColorScheme> {
    // SAFETY: the constants are AppKit's own.
    let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    let nearest =
        appearance.bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[light, dark]))?;
    Some(if &*nearest == dark {
        ColorScheme::Dark
    } else {
        ColorScheme::Light
    })
}

#[cfg(test)]
mod tests {
    use objc2_app_kit::{
        NSAppearance, NSAppearanceName, NSAppearanceNameAccessibilityHighContrastDarkAqua,
        NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSAppearanceNameVibrantLight,
    };

    use crate::host::winit::platform::desktop_watch::scheme_of;
    use crate::theme::color_scheme::ColorScheme;

    /// Each appearance is its nearest scheme: the two plain ones, a high-contrast one and a
    /// vibrant one.
    #[test]
    fn an_appearance_is_its_nearest_scheme() {
        // SAFETY: the appearance names are immutable AppKit constants.
        let names: [(&NSAppearanceName, ColorScheme); 4] = unsafe {
            [
                (NSAppearanceNameAqua, ColorScheme::Light),
                (NSAppearanceNameDarkAqua, ColorScheme::Dark),
                (
                    NSAppearanceNameAccessibilityHighContrastDarkAqua,
                    ColorScheme::Dark,
                ),
                (NSAppearanceNameVibrantLight, ColorScheme::Light),
            ]
        };
        for (name, scheme) in names {
            let appearance = NSAppearance::appearanceNamed(name).unwrap();
            assert_eq!(scheme_of(&appearance), Some(scheme), "{name}");
        }
    }
}
