//! Conversions between Palantir's window vocabulary and winit's, plus native window creation.

use std::sync::Arc;

use glam::{IVec2, UVec2};
use winit::dpi::LogicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::monitor::MonitorHandle;
use winit::window::{Icon, Window as WinitWindow};

use crate::host::winit::error::WinitHostError;
use crate::host::winit::platform;
use crate::primitives::paint::image::Image;
use crate::theme::color_scheme::ColorScheme;
use crate::window::cursor_icon::CursorIcon;
use crate::window::window_config::WindowConfig;
use crate::window::window_placement::WindowPlacement;
use crate::window::window_token::WindowToken;
use winit::window;

pub(super) const fn cursor(cursor: CursorIcon) -> window::CursorIcon {
    use winit::window::CursorIcon as W;
    match cursor {
        CursorIcon::Default => W::Default,
        CursorIcon::Pointer => W::Pointer,
        CursorIcon::Text => W::Text,
        CursorIcon::Grab => W::Grab,
        CursorIcon::Grabbing => W::Grabbing,
        CursorIcon::Move => W::Move,
        CursorIcon::Crosshair => W::Crosshair,
        CursorIcon::EwResize => W::EwResize,
        CursorIcon::NsResize => W::NsResize,
        CursorIcon::NotAllowed => W::NotAllowed,
    }
}

pub(super) const fn color_scheme(scheme: ColorScheme) -> window::Theme {
    match scheme {
        ColorScheme::Light => window::Theme::Light,
        ColorScheme::Dark => window::Theme::Dark,
    }
}

pub(super) fn icon(icon: &Image) -> Icon {
    Icon::from_rgba(icon.pixels.clone(), icon.size.x, icon.size.y)
        .expect("validated Image rejected by winit")
}

/// A window as it opened.
#[derive(Debug)]
pub(super) struct CreatedWindow {
    pub(super) window: Arc<WinitWindow>,
    /// The placement its config asked for, without a position no monitor shows.
    pub(super) placement: WindowPlacement,
}

/// Builds a winit `Window` from a [`WindowConfig`], its decorations in `scheme`; winit types stay
/// inside this module.
pub(super) fn create_window(
    event_loop: &ActiveEventLoop,
    token: WindowToken,
    config: &WindowConfig,
    scheme: ColorScheme,
) -> Result<CreatedWindow, WinitHostError> {
    let mut attrs = WinitWindow::default_attributes()
        .with_title(config.title.clone())
        .with_theme(Some(color_scheme(scheme)))
        .with_maximized(config.placement.maximized);
    if let Some(s) = config.inner_size {
        attrs = attrs.with_inner_size(LogicalSize::new(s.w, s.h));
    }
    if let Some(s) = config.min_inner_size {
        attrs = attrs.with_min_inner_size(LogicalSize::new(s.w, s.h));
    }
    if let Some(image) = &config.icon {
        attrs = attrs.with_window_icon(Some(icon(image)));
    }
    attrs = platform::with_app_id(attrs, config.app_id.as_deref());
    // Restore a saved position only where the title bar reaches a connected monitor; winit does
    // not clamp.
    let pos = config.placement.desktop_pos.filter(|&pos| {
        let monitors = event_loop.available_monitors();
        title_bar_reaches(
            pos,
            config.inner_size.map(|size| size.w),
            monitors.map(|monitor| MonitorArea::of(&monitor)),
        )
    });
    if let Some(pos) = pos {
        attrs = attrs.with_position(platform::opening_pos(pos));
    }
    let window = event_loop
        .create_window(attrs)
        .map_err(|source| WinitHostError::CreateWindow { token, source })?;
    Ok(CreatedWindow {
        window: Arc::new(window),
        placement: WindowPlacement {
            desktop_pos: pos,
            ..config.placement
        },
    })
}

/// The top-left of `window`'s frame, in the unit the desktop places windows in; `None` where the
/// system tells none.
pub(super) fn frame_pos(window: &WinitWindow) -> Option<IVec2> {
    let at = window.outer_position().ok()?;
    Some(in_desktop_units(
        IVec2::new(at.x, at.y),
        window.scale_factor(),
    ))
}

/// `physical`, as winit states a length or a place at `scale`, in the unit the desktop places
/// windows in.
fn in_desktop_units(physical: IVec2, scale: f64) -> IVec2 {
    let unit = platform::desktop_unit(scale);
    let along = |px: i32| (f64::from(px) / unit).round() as i32;
    IVec2::new(along(physical.x), along(physical.y))
}

/// The logical rows of a window's top that its title bar takes, and its width where the window's
/// is unknown: what must reach a monitor for the user to grab the window.
const TITLE_BAND: f64 = 32.0;

/// A connected monitor: its top-left and extent in the unit the desktop places windows in, and
/// how many of that unit a logical px takes there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MonitorArea {
    pub(super) at: IVec2,
    pub(super) size: IVec2,
    pub(super) scale: f64,
}

impl MonitorArea {
    pub(super) fn of(monitor: &MonitorHandle) -> Self {
        let (at, size) = (monitor.position(), monitor.size());
        let scale = monitor.scale_factor();
        let size = UVec2::new(size.width, size.height).as_ivec2();
        Self {
            at: in_desktop_units(IVec2::new(at.x, at.y), scale),
            size: in_desktop_units(size, scale),
            scale: scale / platform::desktop_unit(scale),
        }
    }
}

/// Whether the band a title bar takes, [`TITLE_BAND`] logical rows from `pos` and `inner_width`
/// logical px wide, both at a monitor's own scale, overlaps that monitor for any of `monitors`.
/// Qt's `restoreGeometry` keeps a window whose title bar shows. Refused: the frame's top-left on
/// a monitor, which a window snapped to the left edge on Windows misses, as its invisible resize
/// border starts 7 px left of the screen.
pub(super) fn title_bar_reaches(
    pos: IVec2,
    inner_width: Option<f32>,
    monitors: impl IntoIterator<Item = MonitorArea>,
) -> bool {
    let (x, y) = (i64::from(pos.x), i64::from(pos.y));
    monitors.into_iter().any(|monitor| {
        let width = inner_width.map_or(TITLE_BAND, f64::from) * monitor.scale;
        let band_end_x = x + width.ceil() as i64;
        let band_end_y = y + (TITLE_BAND * monitor.scale).ceil() as i64;
        let (at_x, at_y) = (i64::from(monitor.at.x), i64::from(monitor.at.y));
        let end_x = at_x + i64::from(monitor.size.x);
        let end_y = at_y + i64::from(monitor.size.y);
        x < end_x && at_x < band_end_x && y < end_y && at_y < band_end_y
    })
}

pub(super) fn physical_size(window: &WinitWindow) -> UVec2 {
    let size = window.inner_size();
    UVec2::new(size.width, size.height)
}

#[cfg(test)]
mod tests {
    use crate::common::platform::{PLATFORM, Platform};
    use crate::host::winit::native;
    use crate::primitives::paint::image::Image;
    use glam::{IVec2, UVec2};

    /// A restored position stands where its title bar, 32 logical rows as wide as the window,
    /// reaches a screen. Beside a 1920 × 1080 monitor at scale 1 sits a 2560 × 1440 one at scale
    /// 2, whose band is 64 rows tall. A window snapped to the left edge on Windows starts 7 px off
    /// the screen and stands; one whose title bar lies past every edge, above the top or wholly
    /// left of the screen, falls back to the platform's placement. A window of unknown width
    /// takes a 32-px band: its corner one texel off a monitor's far edge still reaches it.
    #[test]
    fn a_position_stands_where_its_title_bar_reaches_a_monitor() {
        let left = native::MonitorArea {
            at: IVec2::new(0, 0),
            size: IVec2::new(1920, 1080),
            scale: 1.0,
        };
        let right = native::MonitorArea {
            at: IVec2::new(1920, 0),
            size: IVec2::new(2560, 1440),
            scale: 2.0,
        };
        for (pos, inner_width, on, why) in [
            (IVec2::new(100, 100), Some(800.0), true, "inside"),
            (
                IVec2::new(-7, 0),
                Some(960.0),
                true,
                "snapped to the left edge",
            ),
            (
                IVec2::new(-2000, 0),
                Some(960.0),
                false,
                "wholly left of the screen",
            ),
            (
                IVec2::new(-2000, 0),
                Some(2100.0),
                true,
                "its title bar's right end shows",
            ),
            (
                IVec2::new(100, -40),
                Some(800.0),
                false,
                "above the top of the left screen",
            ),
            (
                IVec2::new(100, -20),
                Some(800.0),
                true,
                "its title bar's lower rows show",
            ),
            (
                IVec2::new(2000, -40),
                Some(800.0),
                true,
                "a 64-row band at scale 2 shows",
            ),
            (IVec2::new(4480, 0), Some(800.0), false, "past the far edge"),
            (
                IVec2::new(1919, 1079),
                None,
                true,
                "a corner texel on the left screen",
            ),
            (
                IVec2::new(-31, -31),
                None,
                true,
                "a 32-px band's last texel",
            ),
            (
                IVec2::new(-32, 0),
                None,
                false,
                "a 32-px band ending at the edge",
            ),
        ] {
            assert_eq!(
                native::title_bar_reaches(pos, inner_width, [left, right]),
                on,
                "{pos}, {why}"
            );
        }
        assert!(
            !native::title_bar_reaches(IVec2::ZERO, Some(800.0), []),
            "no monitor, no place"
        );
    }

    /// Of two monitors of a macOS desktop, 1512 × 982 points and 2560 × 1440 points to its right,
    /// each a point to the logical px whatever its scale, (1700, 100) shows on the second alone.
    #[test]
    fn a_place_in_points_reaches_the_monitor_it_is_on() {
        let pos = IVec2::new(1700, 100);
        for (x, size, on) in [
            (0, IVec2::new(1512, 982), false),
            (1512, IVec2::new(2560, 1440), true),
        ] {
            let monitor = native::MonitorArea {
                at: IVec2::new(x, 0),
                size,
                scale: 1.0,
            };
            assert_eq!(
                native::title_bar_reaches(pos, Some(800.0), [monitor]),
                on,
                "{x}"
            );
        }
    }

    /// At scale 2, (3401, −200) px is (1701, −100) points, 1700.5 rounded away from zero, where
    /// the desktop places windows in points, and itself elsewhere.
    #[test]
    fn a_place_is_kept_in_the_desktops_unit() {
        let physical = IVec2::new(3401, -200);
        let placed = match PLATFORM {
            Platform::Mac => IVec2::new(1701, -100),
            Platform::Windows | Platform::Linux => physical,
        };
        assert_eq!(native::in_desktop_units(physical, 2.0), placed);
    }

    #[test]
    fn validated_window_icon_converts_to_the_platform_type() {
        let image =
            Image::from_srgba8(UVec2::new(2, 1), vec![255, 0, 0, 255, 0, 255, 0, 128]).unwrap();
        let _ = native::icon(&image);
    }
}
