//! [`ShellAction`], what the rail, its footer and the main window's chords give.

use palantir::{
    ColorScheme, DebugOverlayConfig, EditEnd, Preference, Reduction, UiCommands, UserScale, Vsync,
    WidgetId,
};

use crate::app_state::AppState;
use crate::route::Step;
use crate::shell::{PAGES, SEARCH};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ShellAction {
    /// Open the page at this place of [`PAGES`], picked with the pointer.
    Open(usize),
    /// Open the next page the search finds, that way.
    Step(Step),
    /// Start a new search, empty and focused.
    Search,
    /// The search says this now.
    Find(String),
    /// The search field is done: Enter opens the first page it finds and hands the focus to its
    /// item, and Escape empties it.
    EndSearch(EditEnd),
    Rescale(Rescale),
    ToggleOverlay(Overlay),
    SetVsync(Vsync),
    SetScheme(Preference<ColorScheme>),
    SetMotion(Preference<Reduction>),
    SetTransparency(Preference<Reduction>),
    SetPower(Preference<Reduction>),
    SetFrameRate(Preference<Reduction>),
}

/// What becomes of the UI scale.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rescale {
    Up,
    Down,
    Reset,
}

/// One of the diagnostics drawn over a window.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Overlay {
    DamageRects,
    DimUndamaged,
    FrameStats,
}

impl Overlay {
    pub(crate) const fn is_on(self, config: DebugOverlayConfig) -> bool {
        match self {
            Self::DamageRects => config.damage_rect,
            Self::DimUndamaged => config.dim_undamaged,
            Self::FrameStats => config.frame_stats,
        }
    }

    const fn toggle(self, config: &mut DebugOverlayConfig) {
        let on = match self {
            Self::DamageRects => &mut config.damage_rect,
            Self::DimUndamaged => &mut config.dim_undamaged,
            Self::FrameStats => &mut config.frame_stats,
        };
        *on = !*on;
    }
}

impl ShellAction {
    pub(crate) fn apply(self, app: &mut AppState, commands: &mut UiCommands) {
        let preferences = &mut app.settings.preferences;
        match self {
            Self::Open(idx) => app.open_page(idx),
            Self::Step(step) => {
                if let Some(idx) = app.route.beside(step) {
                    app.go_to_page(idx);
                }
            }
            Self::Search => {
                app.route.query.clear();
                commands.focus(WidgetId::from_hash(SEARCH));
            }
            Self::Find(query) => app.route.query = query,
            Self::EndSearch(end) => match end {
                EditEnd::Submitted => {
                    if let Some(idx) = app.route.first_found() {
                        app.go_to_page(idx);
                        commands.focus(PAGES[idx].item_id());
                    }
                }
                EditEnd::Canceled => app.route.query.clear(),
                EditEnd::Blurred => {}
            },
            Self::Rescale(rescale) => {
                let scale = app.settings.user_scale;
                app.settings.user_scale = match rescale {
                    Rescale::Up => scale.stepped_up(),
                    Rescale::Down => scale.stepped_down(),
                    Rescale::Reset => UserScale::ONE,
                };
            }
            Self::ToggleOverlay(overlay) => overlay.toggle(&mut app.settings.debug_overlay),
            Self::SetVsync(vsync) => app.settings.vsync = vsync,
            Self::SetScheme(scheme) => preferences.scheme = scheme,
            Self::SetMotion(motion) => preferences.motion = motion,
            Self::SetTransparency(transparency) => preferences.transparency = transparency,
            Self::SetPower(power) => preferences.power = power,
            Self::SetFrameRate(frame_rate) => preferences.frame_rate = frame_rate,
        }
    }
}

#[cfg(test)]
mod tests {
    use palantir::DebugOverlayConfig;

    use crate::shell_action::Overlay;

    /// Each diagnostic turns itself on and off, and no other.
    #[test]
    fn an_overlay_toggles_its_own_flag() {
        let all = [
            Overlay::DamageRects,
            Overlay::DimUndamaged,
            Overlay::FrameStats,
        ];
        for overlay in all {
            let mut config = DebugOverlayConfig::default();
            overlay.toggle(&mut config);
            for other in all {
                assert_eq!(other.is_on(config), other == overlay, "{overlay:?}");
            }
            assert_eq!(
                (config.damage_rect, config.dim_undamaged, config.frame_stats),
                match overlay {
                    Overlay::DamageRects => (true, false, false),
                    Overlay::DimUndamaged => (false, true, false),
                    Overlay::FrameStats => (false, false, true),
                }
            );
            overlay.toggle(&mut config);
            assert_eq!(config, DebugOverlayConfig::default(), "{overlay:?}");
        }
    }
}
