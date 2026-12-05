//! [`PresentDamage`]: what a painted frame changed on its target since the last frame it showed.

use crate::gpu::frame::submission::FrameOverlay;
use crate::renderer::repaint_scissors::{RepaintScissors, SCISSOR_CAP};
use tinyvec::ArrayVec;

/// What a painted frame changed on its target since the frame before it, which a swapchain's
/// present hands the compositor as a hint, as GTK hands it the region it painted: Vulkan's
/// `VkPresentRegionKHR` and EGL's `eglSwapBuffersWithDamageKHR`, which Mesa passes on as a Wayland
/// buffer damage or an X11 Present update area. The target still holds the whole frame, as both
/// specs ask, so a rect too many costs the compositor work and one too few leaves stale pixels on
/// screen. Refused: the frame's damage rects, which miss the backdrop footprints a partial frame
/// also repaints; no hint, which makes the compositor take every pixel of every frame.
#[derive(Debug, PartialEq, Eq)]
#[expect(
    clippy::large_enum_variant,
    reason = "made once a frame on the stack; boxing it would allocate per frame"
)]
pub(crate) enum PresentDamage {
    /// Any pixel may have changed.
    Whole,
    /// Only pixels inside these rects changed: the frame's repaint scissors, in physical pixels
    /// from the top left, disjoint and inside the target, as `present_with_damage` takes them.
    Within(ArrayVec<[wgpu::Rect<u32>; SCISSOR_CAP]>),
}

impl PresentDamage {
    /// The damage of a frame that repaints inside `scissors` and draws `overlay`, after a frame
    /// that left the damage outline on the target if `was_outlined`. A partial frame changes its
    /// scissors alone, unless an overlay reaches past them: the dim darkens every pixel the frame
    /// keeps, and an outline is drawn on the target or wiped from it by the frame after.
    pub(crate) fn of(
        scissors: &RepaintScissors,
        overlay: FrameOverlay,
        was_outlined: bool,
    ) -> Self {
        match scissors {
            RepaintScissors::Partial(scissors)
                if !overlay.dim_undamaged && overlay.damage.is_none() && !was_outlined =>
            {
                Self::Within(
                    scissors
                        .iter()
                        .map(|rect| wgpu::Rect {
                            x: rect.min.x,
                            y: rect.min.y,
                            w: rect.size.x,
                            h: rect.size.y,
                        })
                        .collect(),
                )
            }
            RepaintScissors::Partial(_) | RepaintScissors::Full => Self::Whole,
        }
    }
}

#[cfg(test)]
pub(crate) mod internals {
    use crate::gpu::frame::submission::FrameOverlay;
    use crate::gpu::surface::present_damage::PresentDamage;
    use crate::primitives::geometry::urect::URect;
    use crate::renderer::repaint_scissors::RepaintScissors;

    impl PresentDamage {
        /// The damage of a partial frame that repaints inside `rects` and draws no overlay.
        pub(crate) fn within(rects: &[URect]) -> Self {
            let bare = FrameOverlay {
                dim_undamaged: false,
                damage: None,
            };
            Self::of(&RepaintScissors::partial(rects), bare, false)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::damage::Damage;
    use crate::damage::region::DamageRegion;
    use crate::gpu::frame::submission::FrameOverlay;
    use crate::gpu::surface::present_damage::PresentDamage;
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::geometry::urect::URect;
    use crate::renderer::repaint_scissors::RepaintScissors;

    /// A partial frame with no overlay changes its two scissors alone, each as x, y, width and
    /// height; a whole frame changes the whole target, and so does a partial one that dims,
    /// outlines its damage, or follows a frame that outlined it: each of the three alone turns the
    /// same scissors whole.
    #[test]
    fn a_partial_frame_changes_its_scissors_unless_an_overlay_reaches_past_them() {
        let scissors =
            RepaintScissors::partial(&[URect::new(8, 18, 6, 4), URect::new(40, 0, 3, 2)]);
        let bare = FrameOverlay {
            dim_undamaged: false,
            damage: None,
        };
        let outline =
            Damage::Partial(DamageRegion::from(Rect::new(10.0, 20.0, 4.0, 4.0)).unmeasured());
        assert_eq!(
            PresentDamage::of(&scissors, bare, false),
            PresentDamage::Within(
                [
                    wgpu::Rect {
                        x: 8,
                        y: 18,
                        w: 6,
                        h: 4,
                    },
                    wgpu::Rect {
                        x: 40,
                        y: 0,
                        w: 3,
                        h: 2,
                    },
                ]
                .into_iter()
                .collect()
            ),
        );
        assert_eq!(
            PresentDamage::of(&RepaintScissors::Full, bare, false),
            PresentDamage::Whole
        );
        for (overlay, was_outlined, what) in [
            (
                FrameOverlay {
                    dim_undamaged: true,
                    damage: None,
                },
                false,
                "dims",
            ),
            (
                FrameOverlay {
                    dim_undamaged: false,
                    damage: Some(outline),
                },
                false,
                "outlines",
            ),
            (bare, true, "follows an outline"),
        ] {
            assert_eq!(
                PresentDamage::of(&scissors, overlay, was_outlined),
                PresentDamage::Whole,
                "{what}"
            );
        }
    }
}
