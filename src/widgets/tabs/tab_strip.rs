//! The chip row on its own: geometry, selection cap, close button, overflow, keyboard travel and
//! drag sensing.

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::drag_state::DragState;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::shortcut::{Shortcut, ShortcutMods};
use crate::primitives::layout::align::{Align, VAlign};
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::math::domain;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::line_style::LineCap;
use crate::primitives::paint::stroke::Stroke;
use crate::scene::layer::Layer;
use crate::shape::Shape;
use crate::theme::close_shown::CloseShown;
use crate::theme::look::engagement::Engagement;
use crate::theme::look::theme_slot::ThemeSlot;
use crate::theme::menu::MenuTheme;
use crate::theme::selection::Selection;
use crate::theme::tabs::TabsTheme;
use crate::theme::text_style::TextStyle;
use crate::ui::layout_reads::RowFit;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::menu_landing::MenuLanding;
use crate::widget_core::widget::Widget;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::scroll::Scroll;
use crate::widgets::tabs::tab_carry::TabCarry;
use crate::widgets::tabs::tab_chip::TabChip;
use crate::widgets::tabs::tab_item::TabItem;
use crate::widgets::tabs::tab_key::TabKey;
use crate::widgets::tabs::tab_move::TabMove;
use glam::Vec2;
use std::hash::Hash;
use std::rc::Rc;

/// What a strip does with more chips than fit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabOverflow {
    /// Chips pan under the wheel. The default; no chrome of its own.
    #[default]
    Scroll,
    /// [`Self::Scroll`] plus a trailing chevron listing every chip; a pick reports as
    /// [`TabStripResponse::activated`], as a click does.
    Menu,
}

/// What one pass over a strip found: the chip acted on, by slot. Every field is a one-frame edge.
#[derive(Clone, Copy, Debug)]
pub struct TabStripResponse {
    /// The strip's own [`Response`].
    pub response: Response,
    /// The chip a click, a keyboard move or an overflow-menu pick activated.
    pub activated: Option<usize>,
    /// The chip whose close button was clicked; the press activates nothing.
    pub closed: Option<usize>,
    /// A chip a drag moved onto another slot: move the item in the collection, as
    /// [`TabMove::apply`] does.
    pub reordered: Option<TabMove>,
    /// The chip a drag carries, from the frame it starts to the frame before it drops or Escape
    /// ends it, so the app can show its own drop targets meanwhile. `None` when the strip
    /// belongs to a dock, which carries its chips itself.
    pub dragging: Option<usize>,
    /// The activation a scan of last frame's chip responses cannot see, a keyboard move or a
    /// menu pick, for the dock, whose scan acts on clicks a phase earlier.
    pub(crate) unscanned: Option<usize>,
}

/// Who carries a dragged chip.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ChipDrag {
    /// The strip: a drag reorders its own chips.
    Reorder,
    /// The dock, which moves a tab across panes.
    Dock {
        /// The slot the dock shows the carried tab would drop into, from [`TabStrip::drop_slot`],
        /// for the strip to mark; one past the end marks the append.
        caret: Option<usize>,
        /// The dock carries a chip of this strip.
        carrying: bool,
    },
}

/// A row of tab chips, the shared half of [`TabbedView`](crate::TabbedView) and
/// [`DockView`](crate::DockView), with the same [`TabsTheme`], chip ids and overflow. Alone it is a
/// plain segmented selector.
///
/// ```
/// # use palantir::{TabItem, TabStrip, Ui};
/// # fn demo<A>(ui: &mut Ui<A>, items: &[TabItem], active: usize) {
/// let hit = TabStrip::new(items).selected_idx(active).show(ui, |ui, chip| chip.show_label(ui));
/// if let Some(i) = hit.activated {
///     // activate items[i]
/// }
/// # }
/// ```
///
/// **Chip ids come from [`TabItem::key`], never the slot.** Derive them outside `show` with
/// [`Self::chip_id`] and [`Self::close_id`].
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct TabStrip<'a> {
    widget: Widget,
    items: &'a [TabItem],
    selected: Option<usize>,
    focused: bool,
    overflow: TabOverflow,
    drag: ChipDrag,
    style: Option<&'a TabsTheme>,
    menu_style: Option<&'a MenuTheme>,
}

impl<'a> TabStrip<'a> {
    /// A strip over `items`. Writes nothing back; outcomes arrive through [`TabStripResponse`].
    #[track_caller]
    pub fn new(items: &'a [TabItem]) -> Self {
        Self {
            // Focusable so a press lands the keyboard here; the scope takes only what
            // `keyboard_travel` acts on, so bare Tab reaches the app's traversal.
            widget: Widget::vstack()
                .focusable(true)
                .input_scope(KeyFilter::CARET | KeyFilter::CYCLE),
            items,
            selected: None,
            focused: true,
            overflow: TabOverflow::default(),
            drag: ChipDrag::Reorder,
            style: None,
            menu_style: None,
        }
    }

    /// Which chip wears the selection cap; unset caps nothing. An index past the end is coerced to
    /// the last chip.
    pub fn selected_idx(mut self, idx: impl Into<Option<usize>>) -> Self {
        self.selected = idx.into();
        self
    }

    /// Whether this strip's view holds focus; `false` dims the cap to [`TabsTheme::cap_unfocused`]. Default `true`.
    pub const fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// What the strip does with chips that do not fit. Default [`TabOverflow::Scroll`].
    pub const fn overflow(mut self, overflow: TabOverflow) -> Self {
        self.overflow = overflow;
        self
    }

    /// Per-instance override of [`Theme::tabs`](crate::Theme::tabs).
    pub fn style(mut self, s: impl Into<Option<&'a TabsTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Per-instance override of [`Theme::menu`](crate::Theme::menu) for the overflow menu.
    pub fn menu_style(mut self, s: impl Into<Option<&'a MenuTheme>>) -> Self {
        self.menu_style = s.into();
        self
    }

    /// Who carries a dragged chip; the strip unless set.
    pub(crate) const fn drag(mut self, drag: ChipDrag) -> Self {
        self.drag = drag;
        self
    }

    /// The chip id for `key` under a strip with id `strip`; the one derivation.
    pub fn chip_id(strip: WidgetId, key: TabKey) -> WidgetId {
        strip.with(("tab", key))
    }

    /// The close-button id for `key`. See [`Self::chip_id`].
    pub fn close_id(strip: WidgetId, key: TabKey) -> WidgetId {
        strip.with(("tab_close", key))
    }

    /// The scrolling band the chips pan inside: the clipped viewport the overflow chevron measures
    /// against.
    fn band_id(strip: WidgetId) -> WidgetId {
        strip.with("band")
    }

    /// What the chips keyed `keys` under `strip` reported last frame, read before the strip records,
    /// as a caller that acts a phase early does. The same fold as [`TabStripResponse`]'s.
    pub(crate) fn scan(
        ui: &Recorder,
        strip: WidgetId,
        keys: impl IntoIterator<Item = TabKey>,
    ) -> ChipHits {
        let mut hits = ChipHits::default();
        for (slot, key) in keys.into_iter().enumerate() {
            let close = ui.response_for(Self::close_id(strip, key));
            hits.add(
                slot,
                &ui.response_for(Self::chip_id(strip, key)),
                Some(&close),
            );
        }
        hits
    }

    /// The drag of the chip keyed `key`, for the [`TabCarry`] that follows it.
    pub(crate) fn chip_drag(ui: &Recorder, strip: WidgetId, key: TabKey) -> DragState {
        ui.response_for(Self::chip_id(strip, key)).left.drag
    }

    /// Where the chip keyed `key` would be uncut: its arranged rect under its transform, so a chip
    /// the band pans out of sight keeps its whole extent.
    fn chip_extent(ui: &Recorder, strip: WidgetId, key: TabKey) -> Option<Rect> {
        let chip = ui.response_for(Self::chip_id(strip, key));
        chip.layout_rect.map(|rect| chip.transform.apply_rect(rect))
    }

    /// The slot a drop at `x` addresses among the chips keyed `keys`, from last frame's uncut
    /// extents: a chip the band clips still counts at its true center.
    pub(crate) fn drop_slot(
        ui: &Recorder,
        strip: WidgetId,
        keys: impl IntoIterator<Item = TabKey>,
        x: f32,
    ) -> usize {
        insertion_slot(
            keys.into_iter()
                .filter_map(|key| Self::chip_extent(ui, strip, key)),
            x,
        )
    }

    /// Records the strip, and its overflow menu when open. `content` records what each chip shows
    /// between its padding and its close button, [`TabChip::show_label`] for the name alone: the
    /// app draws a tab, the strip keeps its frame, as Zed's `Item::tab_content` splits it.
    pub fn show<U: Recording>(
        self,
        ui: &mut U,
        mut content: impl FnMut(&mut U, &TabChip),
    ) -> TabStripResponse {
        let theme = Rc::clone(ui.recorder().theme());
        let t = self.style.unwrap_or(&theme.tabs);
        let ambient = theme.text;
        let Self {
            mut widget,
            items,
            selected,
            focused,
            overflow,
            drag,
            style: _,
            menu_style,
        } = self;
        let selected = selected.and_then(|i| domain::idx(i, items.len()));
        widget.configure().default_size(SizeSpec::FILL_W);
        let response = widget.response(ui.recorder());
        let id = response.id;
        let last = ui
            .recorder()
            .state::<StripState>(id)
            .copied()
            .unwrap_or_default();
        // A dock carries its chips itself, so this stays empty under one.
        let mut carry = last.carried;
        carry.cancel(ui.recorder(), Some(id));
        let keys = || items.iter().map(|item| item.key);
        let slot_of = |key: TabKey| keys().position(|kept| kept == key);
        // A strip disabled this frame says so before its chips do.
        let released = carry.follow(|key| {
            if response.disabled || slot_of(key).is_none() {
                return DragState::None;
            }
            Self::chip_drag(ui.recorder(), id, key)
        });
        let caret = match drag {
            ChipDrag::Reorder => carry
                .carried()
                .or(released)
                .and_then(|_| dropped_slot(ui.recorder(), id, keys())),
            ChipDrag::Dock { caret, .. } => caret,
        };
        let carrying = match drag {
            ChipDrag::Reorder => {
                if carry.carried().is_none() && !response.disabled {
                    carry.begin(
                        keys().find(|&key| Self::chip_drag(ui.recorder(), id, key).started()),
                    );
                }
                carry.carried().is_some()
            }
            ChipDrag::Dock { carrying, .. } => carrying,
        };
        // Escape gives the drag up, and is not left to a dialog around the strip.
        if carrying {
            let takes = widget.authored().input_scope() | KeyFilter::ESCAPE;
            widget.configure().input_scope(takes);
        }
        let mut order = Hasher::new();
        for key in keys() {
            key.hash(&mut order);
        }
        let order = ContentHash::finish(&order);
        // Beside chips that do not fit without it, or while its menu is open. The room is the whole
        // row's, so whether it shows cannot turn on whether it did.
        let chevron = overflow == TabOverflow::Menu
            && (ui.recorder().hold_fit(RowFit {
                content: Scroll::viewport_id(Self::band_id(id)),
                room: id.with("row"),
                inset: t.strip_padding.sums().w,
            }) || Menu::is_open(ui.recorder(), id.with("overflow")));
        let selected_key = selected.map(|slot| items[slot].key);
        // A chip whoever selected it is revealed until it was, once, so a wheel away from it stays.
        let reveal = selected_key.filter(|_| selected_key != last.shown);
        let mut shown = selected_key;
        if let Some(key) = reveal {
            let chip = ui
                .recorder()
                .response_for(Self::chip_id(id, key))
                .layout_rect;
            // The last pass's rects are another list's where a tab came, went or moved with the
            // selection, and another band's where the chevron came or went beside it.
            let settled = chip.is_some() && last.order == order && last.chevron == chevron;
            if !settled || chip.is_some_and(|chip| chip.size.w <= 0.0) {
                shown = last.shown;
            }
            // A strip mounts at its first chip, which needs no pass to come into sight.
            let mounts_shown = response.layout_rect.is_none() && selected == Some(0);
            if !settled && !mounts_shown {
                ui.recorder().request_relayout();
            }
        }
        let strip_chrome = t.strip.clone();
        let rule = Chrome::new(t.rule);
        let rule_thickness = t.rule_thickness;

        let mut pass = StripPass {
            theme: t,
            menu_style,
            ambient,
            strip: id,
            items,
            selected,
            cap: if focused {
                t.cap_focused
            } else {
                t.cap_unfocused
            },
            chips: ChipHits::default(),
            keyed: None,
            menu_picked: None,
        };
        widget.record(ui, Some(&strip_chrome), |ui| {
            let row = Widget::hstack()
                .id(id.with("row"))
                .size(SizeSpec::FILL_W)
                .gap(t.gap)
                .child_align(VAlign::Bottom);
            row.record(ui, None, |ui| {
                let band = Scroll::horizontal().id(Self::band_id(id));
                match reveal {
                    Some(key) => band.reveal(Self::chip_id(id, key)),
                    None => band,
                }
                .size(SizeSpec::FILL_W)
                .hidden_bars()
                .padding(t.strip_padding)
                .gap(t.gap)
                .child_align(VAlign::Bottom)
                .show(ui, |ui| {
                    for slot in 0..items.len() {
                        pass.chip(ui, slot, &mut content);
                    }
                });
                if chevron {
                    pass.overflow_menu(ui.recorder());
                }
            });
            if rule_thickness > 0.0 {
                let rule_leaf = Widget::leaf()
                    .id(id.with("rule"))
                    .size((Sizing::FILL, Sizing::fixed(rule_thickness)));
                rule_leaf.record(ui, Some(&rule), |_| {});
            }
            if let Some(slot) = caret {
                pass.caret(ui.recorder(), slot);
            }
            if !response.disabled {
                pass.keyboard_travel(ui.recorder());
            }
        });
        let StripPass {
            chips: ChipHits {
                clicked, closed, ..
            },
            keyed,
            menu_picked,
            ..
        } = pass;
        let reordered = if matches!(drag, ChipDrag::Reorder)
            && let Some(from) = released.and_then(slot_of)
            && let Some(to) = caret
            && to != from
            && to != from + 1
        {
            Some(TabMove { from, to })
        } else {
            None
        };
        let state = StripState {
            carried: carry,
            shown,
            order,
            chevron,
        };
        if state != last {
            ui.recorder().set_state(id, state);
        }
        let unscanned = keyed.or(menu_picked);
        let dragging = carry.carried().and_then(slot_of);
        TabStripResponse {
            response,
            activated: clicked.or(unscanned),
            closed,
            reordered,
            dragging,
            unscanned,
        }
    }
}

/// The slot the pointer is over, from last frame's extents of the chips keyed `keys`; `None`
/// unless over the strip.
fn dropped_slot(
    ui: &mut Recorder,
    strip: WidgetId,
    keys: impl IntoIterator<Item = TabKey>,
) -> Option<usize> {
    let pointer = ui.pointer_pos()?;
    if !ui.response_for(strip).rect?.contains(pointer) {
        return None;
    }
    Some(TabStrip::drop_slot(ui, strip, keys, pointer.x))
}

impl Configure for TabStrip<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

/// What a strip keeps on its id between frames, each part on its own clock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct StripState {
    /// The chip a reorder drag is carrying.
    carried: TabCarry<TabKey>,
    /// The selected chip last panned into sight.
    shown: Option<TabKey>,
    /// The chips last recorded, by key and in order.
    order: ContentHash,
    /// Whether the overflow chevron was recorded beside them, which narrows their band.
    chevron: bool,
}

/// The slot an insertion at `x` addresses: the count of chips whose center it has passed; `chips.len()` appends.
fn insertion_slot(chips: impl IntoIterator<Item = Rect>, x: f32) -> usize {
    chips.into_iter().filter(|c| c.center().x < x).count()
}

/// What a strip's chips reported, by slot. Every field is a one-frame edge, and the first chip to
/// report an edge keeps it.
#[derive(Debug, Default)]
pub(crate) struct ChipHits {
    pub(crate) clicked: Option<usize>,
    pub(crate) closed: Option<usize>,
    pub(crate) drag_started: Option<usize>,
}

impl ChipHits {
    /// Fold in the chip at `slot`. The close button wins over the click the same press reads as.
    fn add(&mut self, slot: usize, chip: &Response, close: Option<&Response>) {
        if close.is_some_and(Response::clicked) {
            self.closed.get_or_insert(slot);
        } else if chip.clicked() {
            self.clicked.get_or_insert(slot);
        }
        if chip.left.drag.started() {
            self.drag_started.get_or_insert(slot);
        }
    }
}

/// One record of a strip: what every chip reads, and what the chips and keys did.
#[derive(Debug)]
struct StripPass<'a> {
    theme: &'a TabsTheme,
    menu_style: Option<&'a MenuTheme>,
    ambient: TextStyle,
    strip: WidgetId,
    items: &'a [TabItem],
    selected: Option<usize>,
    /// The selection cap's color, as the strip's focus picks it.
    cap: RgbaF32,
    chips: ChipHits,
    keyed: Option<usize>,
    menu_picked: Option<usize>,
}

impl StripPass<'_> {
    /// The part of the band a chip can be seen in: its rect clipped by ancestors and deflated by
    /// the band's padding.
    fn band_clip(&self, ui: &Recorder) -> Option<Rect> {
        let band = ui.response_for(TabStrip::band_id(self.strip)).rect?;
        Some(band.deflated_by(self.theme.strip_padding))
    }

    /// A small glyph button wearing [`TabsTheme::close`], from its last frame's state.
    fn glyph_button(&self, ui: &Recorder, id: WidgetId) -> GlyphButton {
        let response = ui.response_for(id);
        let look = self.theme.close.pick(&response, Engagement::Pressed);
        GlyphButton {
            chrome: look.chrome.clone(),
            ink: look.text.apply(&self.ambient).color,
            response,
        }
    }

    /// The chip at `slot`: its filled box, the selection cap as a band across its top, clipped to
    /// the box's corners, and the content and close button below the cap.
    ///
    /// The cap is a node of its own, the width of the box by layout, so it covers the top band
    /// whatever the width floor and fill. Refused: a cap-colored box under an inner fill inset by
    /// the cap, which shows the cap down a side and through a translucent fill.
    fn chip<U: Recording>(
        &mut self,
        ui: &mut U,
        slot: usize,
        content: &mut impl FnMut(&mut U, &TabChip),
    ) {
        let t = self.theme;
        let item = self.items[slot];
        let selected = self.selected == Some(slot);
        let chip_id = TabStrip::chip_id(self.strip, item.key);
        let close_id = TabStrip::close_id(self.strip, item.key);
        let sense = if item.draggable {
            Sense::CLICK | Sense::DRAG
        } else {
            Sense::CLICK
        };
        let cap = if selected { t.cap_thickness } else { 0.0 };
        let mut widget = Widget::vstack()
            .id(chip_id)
            .size(SizeSpec::HUG)
            .min_size(Size::new(t.min_width, 0.0))
            .max_size(Size::new(t.max_width, f32::INFINITY))
            .sense(sense);
        if selected {
            widget = widget.clip_rounded();
        }
        let state = widget.response(ui.recorder());
        let plan = t.plan(&state, Selection::from(selected), self.ambient);
        let look = widget.wear(ui.recorder(), plan);
        let chip_chrome = look.chrome;
        // The selected chip lifts its inner top inset by the cap, so height is unchanged; a close
        // button trades the right inset for its box (`TabsTheme::trailing_inset`).
        let [pad_l, pad_t, pad_r, pad_b] = t.chip_padding.to_array();
        let trailing = if item.closable {
            t.trailing_inset
        } else {
            pad_r
        };
        let padding = Spacing::new(pad_l, (pad_t - cap).max(0.0), trailing, pad_b);

        let chip = TabChip {
            idx: slot,
            key: item.key,
            label: item.label,
            selected,
            text: look.text,
            id: chip_id,
        };
        let closable = item.closable;
        // A chip that hides its button keeps the button's box, so the chip's width does not change
        // as the button comes and goes; the box senses nothing, so the pointer there reaches the
        // chip, which then shows the button.
        let close_shown = match t.close_shown {
            CloseShown::Always => true,
            // Within, not on: the pointer on the button or on a widget of the content's
            // still holds the chip.
            CloseShown::SelectedOrHovered => selected || ui.recorder().is_hover_within(chip_id),
        };
        let close = (closable && close_shown).then(|| self.glyph_button(ui.recorder(), close_id));
        let close_slot = closable && !close_shown;

        // Every chip is at least as tall as a close button, closable or not, so the strip keeps
        // its height as a closable tab comes and goes beside a pinned one.
        let inner = Widget::hstack()
            .id(chip_id.with("content"))
            .size(SizeSpec::HUG)
            .min_size(Size::new(0.0, t.close_size + padding.sums().h))
            .padding(padding)
            .gap(t.label_gap)
            .child_align(VAlign::Center);
        widget.record(ui, Some(&chip_chrome), |ui| {
            if selected {
                Widget::leaf()
                    .id(chip_id.with("cap"))
                    .size((Sizing::FILL, Sizing::fixed(cap)))
                    .record(ui, Some(&Chrome::new(self.cap)), |_| {});
            }
            inner.record(ui, None, |ui| {
                content(ui, &chip);
                if let Some(close) = &close {
                    let button = Widget::zstack()
                        .id(close_id)
                        .size((Sizing::fixed(t.close_size), Sizing::fixed(t.close_size)))
                        .sense(Sense::CLICK)
                        .align(VAlign::Center)
                        .child_align(Align::CENTER);
                    button.record(ui, Some(&close.chrome), |ui| {
                        close.cross(
                            ui.recorder(),
                            t.close_size,
                            t.close_glyph_span,
                            t.close_glyph_width,
                        );
                    });
                }
                if close_slot {
                    Widget::leaf()
                        .id(close_id.with("slot"))
                        .size((Sizing::fixed(t.close_size), Sizing::fixed(t.close_size)))
                        .record(ui, None, |_| {});
                }
            });
        });

        self.chips
            .add(slot, &state, close.as_ref().map(|c| &c.response));
    }

    /// The insertion mark at the boundary of `slot`: centered in the gutter before its chip, or
    /// after the last chip for the append, and held inside the band where that boundary is panned
    /// out of sight. Recorded in the tooltip layer, over whatever the drag crosses.
    fn caret(&self, ui: &mut Recorder, slot: usize) {
        let t = self.theme;
        let strip = self.strip;
        let Some(clip) = self.band_clip(ui) else {
            return;
        };
        let extent = |slot: usize| {
            let item = self.items.get(slot)?;
            TabStrip::chip_extent(ui, strip, item.key)
        };
        let slot = slot.min(self.items.len());
        let half_gap = domain::length_at_least(t.gap, 0.0) * 0.5;
        let x = match (extent(slot), slot.checked_sub(1).and_then(extent)) {
            (Some(next), _) => next.min.x - half_gap,
            (None, Some(prev)) => prev.max().x + half_gap,
            (None, None) => clip.min.x,
        };
        let width = domain::length_at_least(t.drop_mark_width, 0.0);
        let x = x.clamp(clip.min.x, clip.max().x.max(clip.min.x));
        let mark = Rect::new(x - width * 0.5, clip.min.y, width, clip.size.h.max(0.0));
        let fill = Chrome::new(t.drop_mark);
        ui.layer(Layer::Tooltip)
            .at(mark.min)
            .max_size(mark.size)
            .show(|ui| {
                Widget::leaf()
                    .id(strip.with("caret"))
                    .size(SizeSpec::FILL)
                    .record(ui, Some(&fill), |_| {});
            });
    }

    /// The trailing chevron and its menu, recorded only while the chips overflow ([`RowFit`]). The
    /// menu lists every chip: visibility comes from the last pass's rects, so listing only hidden
    /// ones would add and drop rows under the open menu.
    fn overflow_menu(&mut self, ui: &mut Recorder) {
        let strip = self.strip;
        let items = self.items;
        let button_id = strip.with("overflow");
        let chevron = self.glyph_button(ui, button_id);
        let t = self.theme;
        let [_, _, band_r, band_b] = t.strip_padding.to_array();
        let button = Widget::zstack()
            .id(button_id)
            .size((Sizing::fixed(t.close_size), Sizing::fixed(t.close_size)))
            .margin(Spacing::new(0.0, 0.0, band_r, band_b))
            .sense(Sense::CLICK)
            .align(VAlign::Bottom)
            .child_align(Align::CENTER);
        button.record(ui, Some(&chevron.chrome), |ui| {
            chevron.ellipsis(ui, t.close_size, t.close_glyph_span, t.close_glyph_width);
        });
        // A menu button: the chevron's click toggles a menu below it, which marks the selected
        // chip and opens on it from the keyboard.
        let selected = self.selected;
        let landing = selected.map_or(MenuLanding::First, |slot| {
            MenuLanding::Row(button_id.with(items[slot].key))
        });
        let row_style = self.menu_style.map(|menu| &menu.item);
        let picked = Menu::below(&chevron.response)
            .style(self.menu_style)
            .landing(landing)
            .size(SizeSpec::HUG)
            .show(ui, |ui| {
                let mut picked = None;
                for (i, item) in items.iter().enumerate() {
                    if MenuItem::new(item.label)
                        .id(button_id.with(item.key))
                        .style(row_style)
                        .selected(selected == Some(i))
                        .show(ui)
                        .left
                        .clicked()
                    {
                        picked = Some(i);
                    }
                }
                picked
            });
        if let Some(slot) = picked.and_then(|picked| picked.inner) {
            self.menu_picked = Some(slot);
        }
    }

    /// Keyboard travel on the WAI-ARIA tab pattern: arrows step, `Home`/`End` jump, `Ctrl+Tab`
    /// cycles; each activates what it lands on. Only while focus is in the strip, read in its own
    /// record so its scope grants the press.
    fn keyboard_travel(&mut self, ui: &mut Recorder) {
        let len = self.items.len();
        let selected = self.selected;
        if len == 0 || !ui.holds_keys(self.strip) {
            return;
        }
        let step = |forward: bool| match selected.map(|here| here.min(len - 1)) {
            Some(here) if forward => (here + 1) % len,
            Some(here) => (here + len - 1) % len,
            None if forward => 0,
            None => len - 1,
        };
        // Every chord is sampled, not short-circuited, so `shortcut_pressed` keeps each subscribed
        // for the wake gate. Modifier sets match exactly: `Ctrl+Tab` never fires on
        // `Ctrl+Shift+Tab`.
        let back = ui.shortcut_pressed(Key::ArrowLeft);
        let forward = ui.shortcut_pressed(Key::ArrowRight);
        let first = ui.shortcut_pressed(Key::Home);
        let last = ui.shortcut_pressed(Key::End);
        let cycle = ui.shortcut_pressed(Shortcut::new(ShortcutMods::CTRL, Key::Tab));
        let cycle_back = ui.shortcut_pressed(Shortcut::new(
            ShortcutMods::CTRL | ShortcutMods::SHIFT,
            Key::Tab,
        ));
        let target = if back || cycle_back {
            Some(step(false))
        } else if forward || cycle {
            Some(step(true))
        } else if first {
            Some(0)
        } else if last {
            Some(len - 1)
        } else {
            None
        };
        if let Some(target) = target
            && Some(target) != selected
        {
            self.keyed = Some(target);
        }
    }
}

/// A small glyph button: a chip's close cross and the overflow chevron, both wearing [`TabsTheme::close`].
///
/// Each glyph is drawn shapes in the look's text color, not a font's "×" or "⋯": a font glyph
/// sits on its baseline at the font's own weight, so it would ride below the button's center.
#[derive(Debug)]
struct GlyphButton {
    response: Response,
    chrome: Chrome,
    ink: RgbaF32,
}

impl GlyphButton {
    /// A cross `extent` wide with `stroke` arms, centered in the `side` box.
    fn cross(&self, ui: &mut Recorder, side: f32, extent: f32, stroke: f32) {
        let center = Vec2::splat(side * 0.5);
        let half = extent * 0.5;
        for (from, to) in [
            (center - Vec2::splat(half), center + Vec2::splat(half)),
            (
                center + Vec2::new(half, -half),
                center + Vec2::new(-half, half),
            ),
        ] {
            ui.add_shape(
                Shape::line(from, to),
                Stroke::new(self.ink, stroke).with_cap(LineCap::Round),
            );
        }
    }

    /// Three dots centered in the `side` box, in the proportions of the cross they sit beside, as
    /// Lucide's and Feather's `ellipsis` sit beside their `x`: where the cross spans 12 grid units
    /// at a 2-unit stroke, the dots are 7 units apart and 4 across, a 1-unit circle stroked 2.
    fn ellipsis(&self, ui: &mut Recorder, side: f32, extent: f32, stroke: f32) {
        let pitch = extent * 7.0 / 12.0;
        let diameter = 2.0 * stroke;
        let radius = stroke;
        for step in [-1.0, 0.0, 1.0] {
            let x = side * 0.5 + step * pitch;
            let y = side * 0.5;
            ui.add_shape(
                Shape::rect()
                    .at(Rect::new(x - radius, y - radius, diameter, diameter))
                    .corners(radius),
                self.ink,
            );
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::primitives::geometry::rect::Rect;

    pub(crate) fn insertion_slot(chips: impl IntoIterator<Item = Rect>, x: f32) -> usize {
        super::insertion_slot(chips, x)
    }
}
