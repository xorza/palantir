//! [`Quiet`]: the neutral controls the tour sets a page with.

use palantir::{
    Border, ButtonTheme, Chrome, Corners, Palette, RgbaF32, SegmentedTheme, SliderTheme,
    StatefulLook, TextStyleOverrides, WidgetLook,
};

use crate::look::tokens::M;

/// The looks of the inspector's controls and the presets, with no accent in them: it marks the
/// value changed last and nothing beside it. A stock widget on a stage keeps its stock look.
#[derive(Debug)]
pub(crate) struct Quiet {
    pub(crate) slider: SliderTheme,
    pub(crate) segmented: SegmentedTheme,
    pub(crate) preset: ButtonTheme,
}

impl Quiet {
    pub(crate) fn from_parts(p: &Palette) -> Self {
        let mut slider = SliderTheme::from_parts(p, &M);
        slider.enabled.track = p.element_strong;
        slider.enabled.fill = p.text_muted;
        slider.knob_diameter = 14.0;

        let mut segmented = SegmentedTheme::from_parts(p, &M);
        segmented.pill = segmented
            .pill
            .with_fill(p.window_bg)
            .with_border(Border::new(p.text_muted, M.stroke.hairline));
        for look in segmented.segment.selected.each_mut() {
            look.text = look.text.with_color(p.text);
        }
        segmented.segment.selected.disabled.text =
            TextStyleOverrides::NONE.with_color(p.text_disabled);
        for pack in [
            &mut segmented.segment.selected,
            &mut segmented.segment.unselected,
        ] {
            for look in pack.each_mut() {
                look.text = look.text.with_font_size(M.text.caption);
            }
        }

        let look = |fill: RgbaF32, border: RgbaF32| {
            WidgetLook::new(
                Chrome::rounded(fill, Corners::all(M.radius.control))
                    .with_border(Border::new(border, M.stroke.hairline)),
            )
            .with_text(TextStyleOverrides::NONE.with_color(p.text))
        };
        let picked = look(p.element_mid, p.text_muted);
        let mut preset = ButtonTheme::from_parts(p, &M);
        preset.unselected = StatefulLook {
            normal: look(RgbaF32::TRANSPARENT, p.border_mid()),
            hovered: look(p.element, p.border_mid()),
            active: look(p.element_strong, p.border_mid()),
            disabled: preset.unselected.disabled,
        };
        preset.selected = StatefulLook {
            normal: picked.clone(),
            hovered: picked,
            active: look(p.element_strong, p.text_muted),
            disabled: preset.selected.disabled,
        };
        Self {
            slider,
            segmented,
            preset,
        }
    }
}

#[cfg(test)]
mod tests {
    use palantir::{ColorScheme, Palette, RgbaF32};

    use crate::look::quiet::Quiet;

    /// What says where a control stands holds WCAG 1.4.11's 3:1 on the inspector's ground, and a
    /// segment's label 1.4.3's 4.5:1 on what is under it; none of them is the accent.
    #[test]
    fn quiet_controls_read_in_both_schemes_without_the_accent() {
        for scheme in ColorScheme::ALL {
            let p = Palette::stock(scheme);
            let quiet = Quiet::from_parts(p);
            let slider = &quiet.slider.enabled;
            let pill = &quiet.segmented.pill.paint;
            let picked = &quiet.preset.selected.normal.chrome.paint;
            for mark in [
                slider.knob,
                slider.fill,
                pill.border.color,
                picked.border.color,
            ] {
                let ratio = mark.contrast_ratio(p.surround);
                assert!(ratio >= 3.0, "{scheme:?} {mark:?}: {ratio}");
            }
            let ink =
                |look: &palantir::StatefulLook| look.normal.text.color.expect("an ink is set");
            let selected = ink(&quiet.segmented.segment.selected);
            let unselected = ink(&quiet.segmented.segment.unselected);
            let under = pill.fill.as_solid().expect("a plain pill");
            let track = quiet
                .segmented
                .track
                .paint
                .fill
                .as_solid()
                .expect("a plain track");
            assert!(selected.contrast_ratio(under) >= 4.5, "{scheme:?}");
            assert!(unselected.contrast_ratio(track) >= 4.5, "{scheme:?}");
            let worn: [RgbaF32; 8] = [
                slider.track,
                slider.fill,
                slider.knob,
                under,
                pill.border.color,
                selected,
                unselected,
                picked.border.color,
            ];
            assert!(!worn.contains(&p.accent), "{scheme:?}");
        }
    }
}
