//! [`pointed`]: where a held press points, off the surface too.

use crate::primitives::input::interaction::response::Response;
use crate::ui::recorder::Recorder;
use glam::Vec2;

/// Where the press last pointed, as [`Response::press_fraction`] answers it: a state row of the
/// widget while its press lasts.
#[derive(Clone, Copy, Debug)]
struct PressPoint(Vec2);

/// [`Response::press_fraction`], and where the pointer has left the surface, which leaves a held
/// press and its release no position, the last one the press had: a caller that puts its own value
/// back each frame reads the gesture's on every frame of it. Refused: `Response::pointer_local`
/// that answers off the surface, which every other reader of it would see.
pub(crate) fn pointed(ui: &mut Recorder, response: &Response, band: f32) -> Option<Vec2> {
    let id = response.id;
    let at = response.press_fraction(band);
    if response.disabled || response.left.released() {
        let kept = ui.remove_state::<PressPoint>(id);
        return at.or_else(|| kept.filter(|_| !response.disabled).map(|kept| kept.0));
    }
    if !response.left.held() {
        return at;
    }
    if let Some(at) = at {
        ui.set_state(id, PressPoint(at));
    } else if response.pointer_local.is_none() {
        return ui.state::<PressPoint>(id).map(|kept| kept.0);
    }
    at
}
