//! The widgets of [`palantir`](https://docs.rs/palantir).
//!
//! Promises no stability: `palantir`, which re-exports what an app names, pins it to its own
//! version. Depend on [`palantir`](https://docs.rs/palantir).
#![cfg_attr(
    not(feature = "internals"),
    expect(
        unreachable_pub,
        reason = "what the tests and benches of other crates reach is exported under `internals` alone"
    )
)]

pub(crate) mod axis;
pub(crate) mod domain;
pub(crate) mod layouts;
pub(crate) mod widgets;

/// What only the tests and benches of other crates reach. **Not a supported API.**
#[cfg(feature = "internals")]
pub mod internals;
/// [`internals`], for what reads a value only a test build keeps.
#[cfg(feature = "suite-internals")]
pub mod suite_internals;

pub use layouts::canvas_layout::CanvasLayout;
pub use layouts::grid_cell::GridCell;
pub use layouts::grid_layout::GridLayout;
pub use layouts::justify::Justify;
pub use layouts::stack::Stack;
pub use layouts::track::Track;
pub use layouts::wrap_stack::WrapStack;
pub use widgets::block::Block;
pub use widgets::bound_num::Numeric;
pub use widgets::button::Button;
pub use widgets::canvas::{Canvas, CanvasScope};
pub use widgets::checkbox::Checkbox;
pub use widgets::color_button::ColorButton;
pub use widgets::color_field::ColorField;
pub use widgets::color_picker::ColorPicker;
pub use widgets::color_picker::swatch_row::SwatchRow;
pub use widgets::color_strip::ColorStrip;
pub use widgets::color_swatch::ColorSwatch;
pub use widgets::combo_box::ComboBox;
pub use widgets::dock::allowed_splits::AllowedSplits;
pub use widgets::dock::dock_layout::DockLayout;
pub use widgets::dock::dock_operation::{DockDrop, DockOperation};
pub use widgets::dock::dock_path::DockPath;
pub use widgets::dock::dock_state::{DockState, TabAddress};
pub use widgets::dock::dock_tab::DockTab;
pub use widgets::dock::dock_tabs::{DockTabMenu, DockTabs};
pub use widgets::dock::dock_view::DockView;
pub use widgets::dock::error::DockError;
pub use widgets::dock::split_side::SplitSide;
pub use widgets::dock::tab_group::{TabGroup, TabGroupId};
pub use widgets::drag_value::DragValue;
pub use widgets::edit::Edit;
pub use widgets::editable_label::EditableLabel;
pub use widgets::expander::Expander;
pub use widgets::glyph::GlyphPaint;
pub use widgets::gpu_view::GpuView;
pub use widgets::grid::{Grid, GridScope};
pub use widgets::menu::Menu;
pub use widgets::menu::menu_item::MenuItem;
pub use widgets::menu::menu_separator::MenuSeparator;
pub use widgets::menu_bar::{MenuBar, MenuBarMenus};
pub use widgets::modal::Modal;
pub use widgets::panel::Panel;
pub use widgets::popup::Popup;
pub use widgets::popup::menu_landing::MenuLanding;
pub use widgets::popup::popup_trigger::PopupTrigger;
pub use widgets::progress_bar::ProgressBar;
pub use widgets::radio_group::{RadioGroup, RadioLook, RadioOption, RadioOptions};
pub use widgets::scroll::Scroll;
pub use widgets::scroll::bars::BarMode;
pub use widgets::scroll::zoom_config::{ZoomConfig, ZoomModifier, ZoomPivot};
pub use widgets::separator::Separator;
pub use widgets::slider::Slider;
pub use widgets::spinner::Spinner;
pub use widgets::splitter::Splitter;
pub use widgets::splitter::split_half::SplitHalf;
pub use widgets::splitter::split_size::SplitSize;
pub use widgets::switch::Switch;
pub use widgets::tabs::tab_chip::TabChip;
pub use widgets::tabs::tab_item::TabItem;
pub use widgets::tabs::tab_key::TabKey;
pub use widgets::tabs::tab_move::TabMove;
pub use widgets::tabs::tab_operation::TabOperation;
pub use widgets::tabs::tab_strip::{TabOverflow, TabStrip};
pub use widgets::tabs::tabbed_view::TabbedView;
pub use widgets::text::Text;
pub use widgets::text_edit::TextEdit;
pub use widgets::text_edit::text_event::TextEvent;
pub use widgets::tooltip::Tooltip;
pub use widgets::tooltip::TooltipResponse;
