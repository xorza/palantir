//! The state that turns a stream of winit events into Palantir's input.

use std::mem;

use glam::Vec2;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, Touch, TouchPhase, WindowEvent};
use winit::keyboard::{ModifiersState, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;

use crate::common::platform::Platform;
use crate::host::winit::input::wheel_steps::WheelSteps;
use crate::host::winit::input::{
    KeyDownFacts, Press, ime_event, key_down, logical_key, normalize_modifiers, sideways,
    wheel_lines,
};
use crate::host::winit::platform;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::primitives::input::zoom_factor::ZoomFactor;

/// What translation carries from one event to the next.
///
/// A touchscreen reports no mouse events: Windows promotes a touch to mouse messages only in
/// `DefWindowProc`, which winit does not call, and Wayland keeps touch apart from the pointer. So
/// one finger drives the pointer as the left button. While it is down, other fingers and the
/// mouse's position and left button are ignored, as either would move or end its press.
#[derive(Debug)]
pub(crate) struct Translator {
    /// Whose conventions apply: `PLATFORM` in a build, any in a test.
    platform: Platform,
    /// The modifiers winit last reported; key events carry none, and text and
    /// wheel translation read them.
    modifiers: ModifiersState,
    finger: Option<u64>,
    /// The keys down, by the physical key each press came from, with the logical key it
    /// reported: a release's own logical key can differ, as Shift pressed in between turns `a`
    /// into `A`, and `KeyUp` names its press's. A few at a time, so a scan.
    held: Vec<(PhysicalKey, Key)>,
    /// Whether Shift was down as the touchpad's scroll began, `None` between two or where no start
    /// was told. macOS glides on after the fingers lift, a scroll of its own to winit, and Shift let
    /// go on the way must not turn it.
    swiped_under_shift: Option<bool>,
}

impl Translator {
    pub(crate) const fn new(platform: Platform) -> Self {
        Self {
            platform,
            modifiers: ModifiersState::empty(),
            finger: None,
            held: Vec::new(),
            swiped_under_shift: None,
        }
    }

    /// Note that `physical` went down as `key`. A key already down lost its release, which ends
    /// here as the `KeyUp` returned, so no press is held twice.
    fn hold(&mut self, physical: PhysicalKey, key: Key) -> Option<InputEvent<'static>> {
        if let Some(entry) = self.held.iter_mut().find(|(held, _)| *held == physical) {
            return Some(InputEvent::KeyUp {
                key: mem::replace(&mut entry.1, key),
            });
        }
        self.held.push((physical, key));
        None
    }

    fn release(&mut self, physical: PhysicalKey) -> Option<InputEvent<'static>> {
        let idx = self.held.iter().position(|(held, _)| *held == physical)?;
        Some(InputEvent::KeyUp {
            key: self.held.swap_remove(idx).1,
        })
    }

    /// Whether Shift counts for a touchpad's event in `phase`, with Shift `held` now.
    fn swipe_shift(&mut self, phase: TouchPhase, held: bool) -> bool {
        match phase {
            TouchPhase::Started => *self.swiped_under_shift.insert(held),
            TouchPhase::Moved => self.swiped_under_shift.unwrap_or(held),
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.swiped_under_shift.take().unwrap_or(held)
            }
        }
    }

    /// `scale_factor` is physical pixels per logical pixel in the current frame's layout space.
    /// `wheel_steps` reads the system's scroll settings, at a wheel event alone.
    pub(crate) fn translate<'e>(
        &mut self,
        event: &'e WindowEvent,
        scale_factor: f32,
        wheel_steps: impl FnOnce() -> WheelSteps,
        mut emit: impl FnMut(InputEvent<'e>),
    ) {
        match event {
            WindowEvent::CursorMoved { .. }
            | WindowEvent::CursorLeft { .. }
            | WindowEvent::MouseInput {
                button: MouseButton::Left,
                ..
            } if self.finger.is_some() => {}
            WindowEvent::Touch(touch) => self.touch(touch, scale_factor, emit),
            WindowEvent::CursorMoved { position, .. } => {
                let physical = Vec2::new(position.x as f32, position.y as f32);
                emit(InputEvent::PointerMoved(physical / scale_factor));
            }
            WindowEvent::CursorLeft { .. } => {
                // Wayland tells the end of a scroll to the window under the pointer alone.
                self.swiped_under_shift = None;
                emit(InputEvent::PointerLeft);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                // A fourth [`PointerButton`] costs every app per-widget state and a capture slot.
                // Name each button so adding one is a decision.
                let button = match button {
                    MouseButton::Left => PointerButton::Left,
                    MouseButton::Right => PointerButton::Right,
                    MouseButton::Middle => PointerButton::Middle,
                    MouseButton::Back | MouseButton::Forward | MouseButton::Other(_) => {
                        return;
                    }
                };
                emit(match state {
                    ElementState::Pressed => InputEvent::PointerPressed {
                        button,
                        kind: PointerKind::Mouse,
                    },
                    ElementState::Released => InputEvent::PointerReleased(button),
                });
            }
            // A pinch delta is a displacement, so the factor is `1 + delta`; one no zoom can be,
            // not finite or not above 0, is dropped here.
            WindowEvent::PinchGesture { delta, .. } => {
                if let Some(factor) = ZoomFactor::new(1.0 + *delta as f32) {
                    emit(InputEvent::Pinch(factor));
                }
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                let modifiers = normalize_modifiers(self.modifiers, self.platform);
                let held = modifiers.contains(Modifiers::SHIFT);
                let (scrolled, shift) = match *delta {
                    MouseScrollDelta::LineDelta(x, y) => {
                        (wheel_lines(Vec2::new(-x, -y), wheel_steps()), held)
                    }
                    MouseScrollDelta::PixelDelta(pos) => (
                        WheelDelta::pixels(Vec2::new(-pos.x as f32, -pos.y as f32) / scale_factor),
                        self.swipe_shift(*phase, held),
                    ),
                };
                // The command key zooms, by the vertical travel.
                let turns = shift && !modifiers.contains(Modifiers::CTRL);
                emit(InputEvent::Scroll(if turns {
                    sideways(scrolled)
                } else {
                    scrolled
                }));
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } if event.state == ElementState::Pressed => {
                let shifted = (self.platform.option_composes()
                    && self
                        .modifiers
                        .contains(ModifiersState::ALT | ModifiersState::SHIFT))
                .then(|| platform::key_under_shift(event.physical_key))
                .flatten();
                if let Some(Press {
                    key_down: press,
                    committed,
                }) = key_down(
                    KeyDownFacts {
                        logical: &event.logical_key,
                        unmodified: shifted
                            .unwrap_or_else(|| logical_key(&event.key_without_modifiers())),
                        physical: &event.physical_key,
                        text: event.text.as_deref(),
                        repeat: event.repeat,
                        is_synthetic: *is_synthetic,
                    },
                    self.modifiers,
                    self.platform,
                ) {
                    if let InputEvent::KeyDown {
                        key, repeat: false, ..
                    } = press
                        && let Some(lost) = self.hold(event.physical_key, key)
                    {
                        emit(lost);
                    }
                    emit(press);
                    if let Some(text) = committed {
                        emit(InputEvent::ImeCommit(text));
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let Some(release) = self.release(event.physical_key) {
                    emit(release);
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
                emit(InputEvent::ModifiersChanged(normalize_modifiers(
                    self.modifiers,
                    self.platform,
                )));
            }
            // Only the loss is forwarded; regaining focus is learned from the next event.
            WindowEvent::Focused(false) => {
                emit(InputEvent::SurfaceFocusLost);
                // The recorder releases every held key with the focus.
                self.held.clear();
                // The recorder drops the press with the focus, and an unfocused
                // surface may never see this finger lift: forget it, so the next
                // touch is not ignored.
                if self.finger.take().is_some() {
                    emit(InputEvent::PointerLeft);
                }
            }
            WindowEvent::Ime(ime) => {
                if let Some(event) = ime_event(ime) {
                    emit(event);
                }
            }
            _ => {}
        }
    }

    fn touch<'e>(
        &mut self,
        touch: &Touch,
        scale_factor: f32,
        mut emit: impl FnMut(InputEvent<'e>),
    ) {
        let logical = Vec2::new(touch.location.x as f32, touch.location.y as f32) / scale_factor;
        let held = self.finger == Some(touch.id);
        match touch.phase {
            // Moved before pressed, as the press hit-tests where the pointer is and
            // a finger has no hover to have put it there.
            TouchPhase::Started if self.finger.is_none() || held => {
                // A start from the held finger means its end was lost: nothing says
                // where it lifted, so its press ends as a cancel does.
                if held {
                    emit(InputEvent::PointerLeft);
                    emit(InputEvent::PointerCanceled(PointerButton::Left));
                }
                self.finger = Some(touch.id);
                emit(InputEvent::PointerMoved(logical));
                emit(InputEvent::PointerPressed {
                    button: PointerButton::Left,
                    kind: PointerKind::Touch,
                });
            }
            TouchPhase::Moved if held => {
                emit(InputEvent::PointerMoved(logical));
            }
            // Released where the finger lifted, so a tap is a click; then left, as a
            // lifted finger hovers nothing.
            TouchPhase::Ended if held => {
                self.finger = None;
                emit(InputEvent::PointerMoved(logical));
                emit(InputEvent::PointerReleased(PointerButton::Left));
                emit(InputEvent::PointerLeft);
            }
            // Left first, as an end holds a move behind it for a frame.
            TouchPhase::Cancelled if held => {
                self.finger = None;
                emit(InputEvent::PointerLeft);
                emit(InputEvent::PointerCanceled(PointerButton::Left));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
