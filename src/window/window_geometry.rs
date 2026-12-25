//! A window's size and placement, as the app persists it.

use crate::primitives::geometry::size::Size;
use crate::window::window_placement::WindowPlacement;

/// A window's geometry, assembled by [`Ui::window_geometry`](crate::Ui::window_geometry) for
/// persisting and restoring through any serde format. Shares [`WindowPlacement`] with
/// [`WindowConfig`](crate::window::window_config::WindowConfig), so restore is a copy.
/// Reading one refuses an inner size that is not positive on both axes, which no window has. As egui-winit
/// derives serde on its
/// [`WindowSettings`](https://docs.rs/egui-winit/latest/egui_winit/struct.WindowSettings.html).
/// Refused: a doc that sends each app to a copy of its own.
#[derive(Clone, Copy, Debug, PartialEq, ::serde::Serialize, ::serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowGeometry {
    /// Inner (content) size in logical pixels; of a window maximized or full screen, the one it
    /// returns to.
    #[serde(deserialize_with = "crate::primitives::file::window_size")]
    pub inner_size: Size,
    /// Where the window sits, or returns to from maximized or full screen.
    pub placement: WindowPlacement,
}

#[cfg(test)]
mod tests {
    use crate::primitives::geometry::size::Size;
    use crate::primitives::math::domain;
    use crate::window::window_geometry::WindowGeometry;
    use crate::window::window_placement::WindowPlacement;
    use glam::IVec2;
    use ron::ser;

    /// A geometry reads back as it was written, placed or not, and a width no window has is an
    /// error, as is one left out.
    #[test]
    fn a_geometry_reads_back_as_written() {
        for desktop_pos in [None, Some(IVec2::new(-1920, 40))] {
            let geometry = WindowGeometry {
                inner_size: Size::new(1280.5, 720.0),
                placement: WindowPlacement {
                    desktop_pos,
                    maximized: true,
                },
            };
            let text = ser::to_string(&geometry).unwrap();
            assert_eq!(ron::from_str::<WindowGeometry>(&text), Ok(geometry));
        }

        let read = |size: &str| {
            ron::from_str::<WindowGeometry>(&format!(
                "(inner_size:({size}),placement:(desktop_pos:None,maximized:false))"
            ))
        };
        assert!(read("w:Some(640.0),h:Some(480.0)").is_ok());
        for size in ["w:Some(0.0),h:Some(480.0)", "h:Some(480.0)"] {
            let error = read(size).unwrap_err().to_string();
            assert!(error.contains(domain::POSITIVE_RULE), "{size}: {error}");
        }
        for size in ["w:Some(-1.0),h:Some(480.0)", "w:Some(NaN),h:Some(480.0)"] {
            assert!(read(size).is_err(), "{size}");
        }
    }
}
