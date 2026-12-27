//! The desktop's settings on Linux and the BSDs, through the
//! [Settings portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html).

use std::collections::HashMap;
use std::pin::pin;
use std::time::Duration;

use zbus::{Connection, OwnedVariant, Proxy};

use crate::host::winit::platform;
use crate::host::winit::system_report::DesktopSettings;
use crate::primitives::reduction::Reduction;
use crate::theme::color_scheme::ColorScheme;

const SETTINGS: &str = "org.freedesktop.portal.Settings";

/// The namespaces read: the portal's own standard keys, two of GNOME's, and KDE's.
const APPEARANCE: &str = "org.freedesktop.appearance";
const GNOME_INTERFACE: &str = "org.gnome.desktop.interface";
const GNOME_MOUSE: &str = "org.gnome.desktop.peripherals.mouse";
/// The `KDE` group of `kdeglobals`, which Plasma's own Qt theme reads the mouse settings from
/// ([`khintssettings.cpp`](https://github.com/KDE/plasma-integration/blob/master/qt6/src/platformtheme/khintssettings.cpp)).
/// KDE's portal hands out each key the file holds, as text, so one no person changed is absent, and
/// signals no change of these: a change is read with the next report or start
/// ([`settings.cpp`](https://github.com/KDE/xdg-desktop-portal-kde/blob/master/src/settings.cpp)).
const KDE: &str = "org.kde.kdeglobals.KDE";
const NAMESPACES: [&str; 4] = [APPEARANCE, GNOME_INTERFACE, GNOME_MOUSE, KDE];

/// `ReadAll`'s answer: each namespace's keys with their values. What the desktop lacks is absent.
type Answer = HashMap<String, HashMap<String, OwnedVariant>>;

/// Report the settings, and report them again at each change in [`NAMESPACES`], until the bus
/// closes the connection or the owner stops the thread. Subscribed before the first read, so no
/// change falls between the two. Refused: `Read`, which the portal deprecates and which takes a
/// call for each key; applying a signal's own value, a second way to the same settings.
pub(super) async fn follow(
    connection: &Connection,
    on_change: &impl Fn(DesktopSettings),
) -> zbus::Result<()> {
    let portal = platform::portal_proxy(connection, SETTINGS).await?;
    let changes = portal.receive_signal("SettingChanged").await?;
    let mut changes = pin!(changes);
    on_change(read(&portal).await?);
    while let Some(message) = platform::next(changes.as_mut()).await {
        // A malformed signal or a failed read skips one report, and the next change reports again.
        let settings = match message
            .body()
            .deserialize::<(String, String, OwnedVariant)>()
        {
            Ok((namespace, ..)) if !NAMESPACES.contains(&namespace.as_str()) => continue,
            Ok(_) => read(&portal).await,
            Err(error) => Err(error),
        };
        match settings {
            Ok(settings) => on_change(settings),
            Err(error) => log::debug!("a change of the desktop's settings is not read: {error}"),
        }
    }
    Ok(())
}

async fn read(portal: &Proxy<'_>) -> zbus::Result<DesktopSettings> {
    let answer: Answer = portal.call("ReadAll", &(NAMESPACES.as_slice(),)).await?;
    Ok(settings_of(&answer))
}

/// The settings `answer` states. A key that is absent, or of another type than its schema's, states
/// nothing, and so does a value the portal does not define, as its documentation asks. Where the
/// portal has no `reduced-motion`, GNOME's `enable-animations` says it. A KDE desktop
/// answers GNOME's double-click time too, which its person never sees, so where KDE's keys answer
/// they alone state it. No portal key states a transparency setting.
fn settings_of(answer: &Answer) -> DesktopSettings {
    let value = |namespace: &str, key: &str| answer.get(namespace)?.get(key);
    let number = |key: &str| u32::try_from(value(APPEARANCE, key)?).ok();
    let kde = |key: &str| <&str>::try_from(value(KDE, key)?).ok()?.parse::<u16>().ok();
    let animates = || bool::try_from(value(GNOME_INTERFACE, "enable-animations")?).ok();
    DesktopSettings {
        color_scheme: match number("color-scheme") {
            Some(1) => Some(ColorScheme::Dark),
            Some(2) => Some(ColorScheme::Light),
            _ => None,
        },
        // Milliseconds, GNOME's as a signed number.
        double_click: if answer.contains_key(KDE) {
            kde("DoubleClickInterval").map(u64::from)
        } else {
            value(GNOME_MOUSE, "double-click")
                .and_then(|ms| i32::try_from(ms).ok())
                .and_then(|ms| u64::try_from(ms).ok())
        }
        .map(Duration::from_millis),
        motion: Reduction::of(match number("reduced-motion") {
            Some(motion) => motion == 1,
            None => animates() == Some(false),
        }),
        transparency: Reduction::Unreduced,
        wheel_lines: kde("WheelScrollLines"),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use zbus::{OwnedVariant, Str};

    use crate::host::winit::platform::desktop_portal::{
        APPEARANCE, Answer, GNOME_INTERFACE, GNOME_MOUSE, KDE, settings_of,
    };
    use crate::host::winit::system_report::DesktopSettings;
    use crate::primitives::reduction::Reduction;
    use crate::theme::color_scheme::ColorScheme;

    fn answer(entries: &[(&str, &str, OwnedVariant)]) -> Answer {
        let mut answer = Answer::new();
        for (namespace, key, value) in entries {
            answer
                .entry((*namespace).to_owned())
                .or_default()
                .insert((*key).to_owned(), value.try_clone().unwrap());
        }
        answer
    }

    /// Each key sets its own setting: the schemes the portal defines, with "no preference" and an
    /// unknown number none; the motion from the portal, over GNOME's animations, which count only
    /// where the portal has no key; the double-click time in milliseconds, KDE's alone where it
    /// answers; the lines of a wheel notch from KDE. A value of the wrong type, a negative time, or
    /// a KDE text that is no such number is as if absent, and so is everything in an empty answer.
    #[test]
    fn an_answer_gives_each_setting_it_states() {
        let none = DesktopSettings::default();
        let scheme = |value: u32| (APPEARANCE, "color-scheme", OwnedVariant::from(value));
        let motion = |value: u32| (APPEARANCE, "reduced-motion", OwnedVariant::from(value));
        let animations = |on: bool| (GNOME_INTERFACE, "enable-animations", OwnedVariant::from(on));
        let double_click = |ms: i32| (GNOME_MOUSE, "double-click", OwnedVariant::from(ms));
        let text = |namespace, key| (namespace, key, OwnedVariant::from(Str::from_static("1")));
        let kde = |key, value| (KDE, key, OwnedVariant::from(Str::from_static(value)));
        let clicks = |ms| DesktopSettings {
            double_click: Some(Duration::from_millis(ms)),
            ..none
        };
        let lines = |lines| DesktopSettings {
            wheel_lines: Some(lines),
            ..none
        };
        let dark = DesktopSettings {
            color_scheme: Some(ColorScheme::Dark),
            ..none
        };
        let light = DesktopSettings {
            color_scheme: Some(ColorScheme::Light),
            ..none
        };
        let still = DesktopSettings {
            motion: Reduction::Reduced,
            ..none
        };
        let table = [
            (vec![], none),
            (vec![scheme(0)], none),
            (vec![scheme(1)], dark),
            (vec![scheme(2)], light),
            (vec![scheme(3)], none),
            (vec![text(APPEARANCE, "color-scheme")], none),
            (vec![motion(0)], none),
            (vec![motion(1)], still),
            (vec![motion(0), animations(false)], none),
            (vec![motion(1), animations(true)], still),
            (vec![animations(false)], still),
            (vec![animations(true)], none),
            (vec![text(GNOME_INTERFACE, "enable-animations")], none),
            (
                vec![text(APPEARANCE, "reduced-motion"), animations(false)],
                still,
            ),
            (vec![double_click(250)], clicks(250)),
            (
                vec![double_click(250), kde("DoubleClickInterval", "700")],
                clicks(700),
            ),
            (
                vec![double_click(250), kde("DoubleClickInterval", "fast")],
                none,
            ),
            (
                vec![double_click(250), kde("WheelScrollLines", "5")],
                lines(5),
            ),
            (vec![kde("WheelScrollLines", "5")], lines(5)),
            (vec![kde("WheelScrollLines", "0")], lines(0)),
            (vec![kde("WheelScrollLines", "-1")], none),
            (
                vec![(KDE, "WheelScrollLines", OwnedVariant::from(5_i32))],
                none,
            ),
            (vec![double_click(-1)], none),
            (vec![text(GNOME_MOUSE, "double-click")], none),
            (
                vec![scheme(2), motion(1), double_click(600)],
                DesktopSettings {
                    color_scheme: Some(ColorScheme::Light),
                    double_click: Some(Duration::from_millis(600)),
                    motion: Reduction::Reduced,
                    transparency: Reduction::Unreduced,
                    wheel_lines: None,
                },
            ),
        ];
        for (entries, want) in table {
            assert_eq!(settings_of(&answer(&entries)), want, "{entries:?}");
        }
    }
}
