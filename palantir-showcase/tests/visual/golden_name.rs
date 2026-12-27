//! The suite's golden names as a type, so a golden with no fixture fails a test.

use std::env;
use std::fs;

use palantir::glam::UVec2;
use palantir::internals::Ui;
use palantir::{Assets, Image, UiCommands};

use crate::goldens;
use crate::visual_rig::VisualRig;

/// Declares [`GoldenName`] from one `Variant => "file_stem"` list, so the variants, [`GoldenName::ALL`] and [`GoldenName::name`] cannot drift apart.
macro_rules! golden_names {
    ($($variant:ident => $file:literal,)*) => {
        /// One golden the suite draws. A golden file no variant names is an orphan
        /// ([`every_golden_file_belongs_to_a_fixture`]); remove a variant with its fixture.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum GoldenName {
            $($variant,)*
        }

        impl GoldenName {
            pub(crate) const ALL: &[Self] = &[$(Self::$variant,)*];

            /// The golden's file stem under `golden/`.
            pub(crate) const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $file,)*
                }
            }
        }
    };
}

impl GoldenName {
    #[track_caller]
    pub(crate) fn assert_matches(self, actual: &Image) {
        goldens::suite().assert_matches(self.name(), actual);
    }

    /// One frame of `scene` at `size` on a fresh [`VisualRig`] matches this golden.
    #[track_caller]
    pub(crate) fn assert_scene(self, size: UVec2, scene: impl FnMut(&mut Ui)) {
        self.assert_settled_scene(size, 0, scene);
    }

    /// [`Self::assert_scene`] on the frame after `settle` discarded ones, for state that builds over frames.
    #[track_caller]
    pub(crate) fn assert_settled_scene(self, size: UVec2, settle: u32, scene: impl FnMut(&mut Ui)) {
        let image = VisualRig::new(size).settled_frame(settle, scene).image;
        self.assert_matches(&image);
    }

    /// [`Self::assert_settled_scene`] of what `open` loads through the rig's assets, after `ready`
    /// asked the rig's window for what it shows open.
    #[track_caller]
    pub(crate) fn assert_page<A: 'static, S: FnMut(&mut palantir::Ui<A>)>(
        self,
        size: UVec2,
        settle: u32,
        ready: impl FnOnce(&mut UiCommands),
        open: impl FnOnce(Assets) -> S,
    ) {
        let mut rig = VisualRig::acting(size);
        let scene = open(rig.host.assets());
        rig.host.command(ready);
        let image = rig.settled_frame(settle, scene).image;
        self.assert_matches(&image);
    }
}

golden_names! {
    AddShapeRoundedRectLinearGradient => "add_shape_rounded_rect_linear_gradient",
    ArcShapes => "arc_shapes",
    ButtonHello => "button_hello",
    ClipEdgeDraws => "clip_edge_draws",
    ColorFieldAndBars => "color_field_and_bars",
    ColorPickerPanel => "color_picker_panel",
    ComboBoxClosed => "combo_box_closed",
    CurveCaps => "curve_caps",
    DashboardHidpi => "dashboard_hidpi",
    DockSplitPanes => "dock_split_panes",
    DragValue => "drag_value",
    ExpanderOpenAndClosed => "expander_open_and_closed",
    FocusRing => "focus_ring",
    FocusRingOverContent => "focus_ring_over_content",
    FrameFilledWithBorder => "frame_filled_with_border",
    GridMixedTracks => "grid_mixed_tracks",
    GridTwoHugColsLabelNotClipped => "grid_two_hug_cols_label_not_clipped",
    InterleavedShapesPaintOrder => "interleaved_shapes_paint_order",
    LightThemeWidgets => "light_theme_widgets",
    LineDiagonalAa => "line_diagonal_aa",
    MaterialGlass => "material_glass",
    MaterialTurned => "material_turned",
    Materials => "materials",
    ModalDialog => "modal_dialog",
    PolylineBevelJoin => "polyline_bevel_join",
    PolylineGradient => "polyline_gradient",
    PolylineRoundCaps => "polyline_round_caps",
    PolylineRoundJoin => "polyline_round_join",
    PolylineTranslucentJoins => "polyline_translucent_joins",
    ProgressBarHalf => "progress_bar_half",
    RoundedClipPartiallyOffscreen => "rounded_clip_partially_offscreen",
    RoundedImages => "rounded_images",
    ScrollHorizontalOverflow => "scroll_horizontal_overflow",
    ScrollNoBarWhenFits => "scroll_no_bar_when_fits",
    ScrollVerticalOverflow => "scroll_vertical_overflow",
    ScrollWithUserPadding => "scroll_with_user_padding",
    ScrollXyOverflow => "scroll_xy_overflow",
    Showcase2GradientsPage => "showcase2_gradients_page",
    Showcase2MaterialsPage => "showcase2_materials_page",
    ShowcaseGradientsPage => "showcase_gradients_page",
    ShowcaseMaterialsPage => "showcase_materials_page",
    SliderThirtyPercent => "slider_thirty_percent",
    Spinner => "spinner",
    SurfaceRoundedClipsFullFillChild => "surface_rounded_clips_full_fill_child",
    TabStrip => "tab_strip",
    TabbedView => "tabbed_view",
    TextParagraph => "text_paragraph",
    TextRowListBatched => "text_row_list_batched",
    ToggleSwitchStates => "toggle_switch_states",
    Triangle => "triangle",
    TriangleGradients => "triangle_gradients",
    TriangleImages => "triangle_images",
    TriangleMaterials => "triangle_materials",
    TurnedImages => "turned_images",
    TurnedQuads => "turned_quads",
    TurnedTextAndIcon => "turned_text_and_icon",
    TurnedTriangleAndMesh => "turned_triangle_and_mesh",
    VstackFillWeights => "vstack_fill_weights",
    ZstackCenteredButton => "zstack_centered_button",
}

/// No golden file lies in the directory without a fixture that draws it. Under `UPDATE_GOLDEN`, orphans are deleted.
#[test]
#[ignore = "its golden is local to an adapter: cargo visual"]
fn every_golden_file_belongs_to_a_fixture() {
    let orphans = goldens::suite().orphans(GoldenName::ALL.iter().map(|golden| golden.name()));
    if env::var_os("UPDATE_GOLDEN").is_some_and(|value| !value.is_empty()) {
        for orphan in &orphans {
            fs::remove_file(orphan).expect("delete an orphaned golden");
        }
        return;
    }
    assert!(
        orphans.is_empty(),
        "goldens no fixture draws: {orphans:?}\nRe-run with UPDATE_GOLDEN=1 to delete them.",
    );
}
