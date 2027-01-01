//! The chip row on its own: geometry, selection cap, close button, overflow, keyboard travel and
//! drag sensing.

use crate::layouts::stack::Stack;

use glam::Vec2;

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::menu::menu_theme::MenuTheme;
use crate::widgets::popup::menu_landing::MenuLanding;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::bars::BarMode;
use crate::widgets::tabs::tab_carry::{self, TabCarry};
use crate::widgets::tabs::tab_chip::TabChip;
use crate::widgets::tabs::tab_item::TabItem;
use crate::widgets::tabs::tab_key::TabKey;
use crate::widgets::tabs::tab_move::TabMove;
use crate::widgets::tabs::tab_operation::TabOperation;
use crate::widgets::tabs::tabs_theme::CloseShown;
use crate::widgets::tabs::tabs_theme::TabsTheme;
use crate::widgets::valid;
use palantir_core::widget::domain::EPS;
use palantir_core::widget::{
    ConfigureDefaults, HandlerCtx, Leaf, On, Recorder, Selection, Widget, WidgetInput,
};
use palantir_core::{
    Align, Chrome, ClipMode, Configure, Engagement, Key, KeyFilter, KeyPress, Layer, Layers,
    LineCap, PointerButton, Recording, Rect, Response, RgbaF32, Sense, Shape, Shortcut,
    ShortcutMods, Sizing, Spacing, Stroke, TextStyle, VAlign, WidgetId, Window,
};

/// What a strip does with more chips than fit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabOverflow {
    /// Chips pan under the wheel. The default; no chrome of its own.
    #[default]
    Scroll,
    /// [`Self::Scroll`] plus a trailing chevron listing every chip; a pick activates its tab, as a
    /// click does.
    Menu,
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
/// # use palantir_core::Ui;
/// # use palantir_widgets::{TabItem, TabStrip};
/// enum Action { Show(usize) }
///
/// fn views(ui: &mut Ui<Action>, items: &[TabItem], active: usize) {
///     TabStrip::new(items)
///         .selected_idx(active)
///         .show(ui, |ui, chip| chip.show_label(ui))
///         .on_change(ui, Action::Show);
/// }
/// ```
///
/// Tabs that close and move are the app's to close and move: it takes each [`TabOperation`] by
/// [`on_event`](Response::on_event).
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
    /// A strip over `items`. Fills the width by default.
    #[track_caller]
    pub fn new(items: &'a [TabItem]) -> Self {
        Self {
            // Focusable so a press lands the keyboard here; the scope takes only what `Travels`
            // acts on, so bare Tab reaches the app's traversal.
            widget: Widget::new()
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

    /// Whether this strip's view holds focus; `false` dims the cap to [`TabsTheme::cap_unfocused`].
    /// Default `true`.
    pub const fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// What the strip does with chips that do not fit. Default [`TabOverflow::Scroll`].
    pub const fn overflow(mut self, overflow: TabOverflow) -> Self {
        self.overflow = overflow;
        self
    }

    /// Per-instance override of [`WidgetsTheme::tabs`].
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a TabsTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Per-instance override of [`WidgetsTheme::menu`] for the overflow menu.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn menu_style(mut self, s: impl Into<Option<&'a MenuTheme>>) -> Self {
        self.menu_style = valid::style(s);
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

    /// The tab of the strip `strip` a drag carries, from the frame it starts to the one it drops in
    /// or Escape ends it, and not while the strip is disabled, so the app can show its own drop
    /// targets meanwhile. `None` for a dock's strip, as the dock carries its tabs itself.
    pub fn dragging(window: &Window, strip: WidgetId) -> Option<TabKey> {
        let carried = window.state::<StripState>(strip)?.carry.carried();
        carried.filter(|&key| !window.response_for(Self::chip_id(strip, key)).disabled)
    }

    /// Where the chip keyed `key` would be uncut: its arranged rect under its transform, so a chip
    /// the band pans out of sight keeps its whole extent.
    fn chip_extent(window: &Window, strip: WidgetId, key: TabKey) -> Option<Rect> {
        let chip = window.response_for(Self::chip_id(strip, key));
        Some(chip.transform.apply_rect(chip.layout_rect?))
    }

    /// The slot a drop at `x` addresses among the chips keyed `keys`, from their uncut extents: a
    /// chip the band clips still counts at its true center.
    pub(crate) fn drop_slot(
        window: &Window,
        strip: WidgetId,
        keys: impl IntoIterator<Item = TabKey>,
        x: f32,
    ) -> usize {
        insertion_slot(
            keys.into_iter()
                .filter_map(|key| Self::chip_extent(window, strip, key)),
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
    ) -> Response<TabOperation> {
        let theme = ui.recorder().theme_part::<WidgetsTheme>();
        let t = self.style.unwrap_or(&theme.tabs);
        let ambient = ui.recorder().theme().text;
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
        widget.configure().default_width(Sizing::FILL);
        let response = widget.response(ui.recorder());
        let id = response.id;
        let keys = || items.iter().map(|item| item.key);
        let recorder = ui.recorder();
        let last = recorder.state::<StripState>(id);
        let last_selected = last.and_then(|last| last.selected);
        let last_reveal = last.and_then(|last| last.reveal);
        let (carrying, caret) = match drag {
            ChipDrag::Reorder => {
                let carrying = !response.disabled
                    && Self::dragging(recorder, id)
                        .is_some_and(|carried| keys().any(|key| key == carried));
                let at = recorder.pointer_pos().filter(|_| carrying);
                let caret = at.and_then(|at| dropped_slot(recorder, id, keys(), at));
                (carrying, caret)
            }
            ChipDrag::Dock { caret, carrying } => (carrying, caret),
        };
        // Escape gives the drag up, and is not left to a dialog around the strip.
        if carrying {
            let takes = widget.authored().input_scope().union(KeyFilter::ESCAPE);
            widget.configure().input_scope(takes);
        }
        // Beside chips that do not fit without it, or while its menu is open. The room is the whole
        // row's, so whether it shows cannot turn on whether it did.
        let chevron = overflow == TabOverflow::Menu
            && (ui.recorder().tracked(
                RowFit {
                    content: Scroll::viewport_id(Self::band_id(id)),
                    room: id.with("row"),
                    inset: t.strip_padding.sums().w,
                },
                RowFit::overflows,
            ) || Menu::is_open(ui.recorder(), id.with("overflow")));
        // A chip whoever selected it is revealed until the layout leaves it where a reveal took it
        // to be, and not again, so a wheel away from it stays.
        let selected_key = selected.map(|slot| items[slot].key);
        let mut under_way = if selected_key == last_selected {
            last_reveal
        } else {
            selected_key.map(|_| Reveal::default())
        };
        let mut reveal = None;
        if let (Some(key), Some(Reveal { taken })) = (selected_key, under_way) {
            let chip = Self::chip_id(id, key);
            let place = (chip, Self::band_id(id));
            // A strip mounts at its first chip, which needs no pass to come into sight, and one out
            // of sight reveals its chip once it is back.
            let in_sight = widget.authored().visibility().is_visible()
                && response
                    .layout_rect
                    .map_or_else(|| selected != Some(0), |rect| rect.size.w > 0.0);
            let at = if in_sight {
                ui.recorder().tracked(place, chip_in_band)
            } else {
                chip_in_band(&place, ui.recorder())
            };
            if at.is_some() && at == taken {
                under_way = None;
            } else if at.is_some() {
                reveal = Some(chip);
                under_way = Some(Reveal { taken: at });
            }
        }
        let strip_chrome = t.strip.clone();
        let rule = Chrome::new(t.rule);
        let rule_thickness = t.rule_thickness;

        let strip = response.making();
        let pass = StripPass {
            theme: t,
            menu_style,
            ambient,
            strip,
            items,
            selected,
            cap: if focused {
                t.cap_focused
            } else {
                t.cap_unfocused
            },
            drag,
        };
        widget.record(ui, Some(&strip_chrome), Stack::col(), |ui| {
            let row = Widget::new().id(id.with("row")).width(Sizing::FILL);
            let layout = Stack::row().gap(t.gap).child_align(VAlign::Bottom);
            row.record(ui, None, layout, |ui| {
                Scroll::horizontal()
                    .id(Self::band_id(id))
                    .revealing(reveal)
                    .width(Sizing::FILL)
                    .bar_mode(BarMode::Hidden)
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
                let rule_leaf = Widget::new()
                    .id(id.with("rule"))
                    .size((Sizing::FILL, rule_thickness));
                rule_leaf.record(ui, Some(&rule), Leaf, |_| {});
            }
            if let Some(slot) = caret {
                pass.caret(ui.recorder(), slot);
            }
        });
        let ui = ui.recorder();
        ui.with_state::<StripState, _>(id, |_, state| {
            state.selected = selected_key;
            state.reveal = under_way;
            state.keys.clear();
            state.keys.extend(keys());
        });
        let travels = Travels {
            len: items.len(),
            selected,
        };
        strip.handle(ui, On::Input(id), travels, Travels::update);
        if carrying && matches!(drag, ChipDrag::Reorder) {
            tab_carry::give_up_on_escape(ui, id, response, |state: &mut StripState| {
                state.carry.give_up();
            });
        }
        strip
    }
}

/// The slot `at` is over, from the extents of the chips keyed `keys`; `None` unless over the strip.
fn dropped_slot(
    window: &Window,
    strip: WidgetId,
    keys: impl IntoIterator<Item = TabKey>,
    at: Vec2,
) -> Option<usize> {
    window
        .rect(strip)?
        .contains(at)
        .then(|| TabStrip::drop_slot(window, strip, keys, at.x))
}

impl Configure for TabStrip<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

/// What a strip keeps on its id between frames.
#[derive(Debug, Default)]
struct StripState {
    /// The chip a reorder drag carries.
    carry: TabCarry<TabKey>,
    /// The chip last recorded as selected.
    selected: Option<TabKey>,
    /// The reveal of that chip, while it is under way.
    reveal: Option<Reveal>,
    /// The chips last recorded, in order.
    keys: Vec<TabKey>,
}

/// A pan of the band to the selected chip, and where it took the chip to be; `None` before a layout
/// held it.
#[derive(Clone, Copy, Debug, Default)]
struct Reveal {
    taken: Option<ChipPlace>,
}

/// Where a chip stands in its band, wherever the band is panned.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ChipPlace {
    start: f32,
    width: f32,
    band: f32,
}

/// Where the layout holds a chip in its band; `None` where it gave the chip no width.
fn chip_in_band(&(chip, band): &(WidgetId, WidgetId), window: &Window) -> Option<ChipPlace> {
    let chip = window.layout_rect(chip).filter(|rect| rect.size.w > 0.0)?;
    let band = window.layout_rect(band)?;
    Some(ChipPlace {
        start: chip.min.x - band.min.x,
        width: chip.size.w,
        band: band.size.w,
    })
}

/// Chips that scroll along x in a room of another widget's width.
#[derive(Clone, Copy, Debug)]
struct RowFit {
    /// The scroll viewport whose content they are.
    content: WidgetId,
    room: WidgetId,
    /// What the room keeps for itself of its width.
    inset: f32,
}

impl RowFit {
    /// Whether the chips are wider than their room; not before the room's first layout.
    fn overflows(&self, window: &Window) -> bool {
        let content = window.scroll_content(self.content);
        let room = window.layout_rect(self.room);
        // Compared at `EPS` so an exact fit can't flicker.
        content
            .zip(room)
            .is_some_and(|(content, room)| content.w > (room.size.w - self.inset).max(0.0) + EPS)
    }
}

/// Have a click of `part` of `strip` give `operation`: of a chip, a close button, a row of the
/// overflow menu.
fn give_on_click(
    ui: &mut Recorder,
    part: WidgetId,
    strip: Response<TabOperation>,
    operation: TabOperation,
) {
    strip.handle(
        ui,
        On::Input(part),
        operation,
        |operation, (): &mut (), input, ctx| {
            if let WidgetInput::Click(PointerButton::Left, _) = input {
                ctx.events.push(*operation);
            }
        },
    );
}

/// Carries the chip `key`, at `slot` of `strip`, to where its drag lets it go.
#[derive(Debug)]
struct Carries {
    strip: WidgetId,
    slot: usize,
    key: TabKey,
}

impl Carries {
    fn update(
        &mut self,
        state: &mut StripState,
        input: WidgetInput<'_>,
        ctx: &mut HandlerCtx<'_, TabOperation>,
    ) {
        let WidgetInput::Drag(PointerButton::Left, drag) = input else {
            return;
        };
        let Self { strip, slot, key } = *self;
        let chip = TabStrip::chip_id(strip, key);
        if !state.carry.follow(key, drag, chip, ctx.window) {
            return;
        }
        let keys = state.keys.iter().copied();
        // The gaps on both sides of a chip are where it is.
        if let Some(to) = dropped_slot(ctx.window, strip, keys, drag.at)
            && to != slot
            && to != slot + 1
        {
            ctx.events
                .push(TabOperation::Move(TabMove { from: slot, to }));
        }
    }
}

/// Keyboard travel on the WAI-ARIA tab pattern: arrows step, `Home` and `End` jump, `Ctrl+Tab`
/// cycles; each activates what it lands on.
#[derive(Debug)]
struct Travels {
    len: usize,
    selected: Option<usize>,
}

impl Travels {
    /// The chip `press` lands on; `None` for a key that is none of the strip's.
    fn target(&self, press: KeyPress) -> Option<usize> {
        let last = self.len.checked_sub(1)?;
        let back = || self.selected.map_or(last, |here| (here + last) % self.len);
        let forward = || self.selected.map_or(0, |here| (here + 1) % self.len);
        let is = |mods, key| Shortcut::new(mods, key).matches(press);
        let (plain, cycle) = (ShortcutMods::NONE, ShortcutMods::CTRL);
        if is(plain, Key::ArrowLeft) || is(cycle | ShortcutMods::SHIFT, Key::Tab) {
            Some(back())
        } else if is(plain, Key::ArrowRight) || is(cycle, Key::Tab) {
            Some(forward())
        } else if is(plain, Key::Home) {
            Some(0)
        } else if is(plain, Key::End) {
            Some(last)
        } else {
            None
        }
    }

    fn update(
        &mut self,
        (): &mut (),
        input: WidgetInput<'_>,
        ctx: &mut HandlerCtx<'_, TabOperation>,
    ) {
        if let WidgetInput::Key(&press) = input
            && let Some(target) = self.target(press)
            && self.selected != Some(target)
        {
            self.selected = Some(target);
            ctx.events.push(TabOperation::Activate(target));
        }
    }
}

/// The slot an insertion at `x` addresses: the count of chips whose center it has passed;
/// `chips.len()` appends.
fn insertion_slot(chips: impl IntoIterator<Item = Rect>, x: f32) -> usize {
    chips.into_iter().filter(|c| c.center().x < x).count()
}

/// One record of a strip: what every chip reads.
#[derive(Debug)]
struct StripPass<'a> {
    theme: &'a TabsTheme,
    menu_style: Option<&'a MenuTheme>,
    ambient: TextStyle,
    strip: Response<TabOperation>,
    items: &'a [TabItem],
    selected: Option<usize>,
    /// The selection cap's color, as the strip's focus picks it.
    cap: RgbaF32,
    drag: ChipDrag,
}

impl StripPass<'_> {
    /// The part of the band a chip can be seen in: its rect clipped by ancestors and deflated by
    /// the band's padding.
    fn band_clip(&self, ui: &Recorder) -> Option<Rect> {
        let band = ui.response_for(TabStrip::band_id(self.strip.id)).rect?;
        Some(band.deflated_by(self.theme.strip_padding))
    }

    /// A small glyph button wearing [`TabsTheme::close`], from its last frame's state.
    fn glyph_button(&self, ui: &mut Recorder, id: WidgetId) -> GlyphButton {
        let response = Widget::new().id(id).response(ui);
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
        &self,
        ui: &mut U,
        slot: usize,
        content: &mut impl FnMut(&mut U, &TabChip),
    ) {
        let t = self.theme;
        let item = self.items[slot];
        let selected = self.selected == Some(slot);
        let chip_id = TabStrip::chip_id(self.strip.id, item.key);
        let close_id = TabStrip::close_id(self.strip.id, item.key);
        let sense = if item.draggable {
            Sense::CLICK | Sense::DRAG
        } else {
            Sense::CLICK
        };
        let cap = if selected { t.cap_thickness } else { 0.0 };
        let mut widget = Widget::new()
            .id(chip_id)
            .min_width(t.min_width)
            .max_width(t.max_width)
            .sense(sense);
        if selected {
            widget = widget.clip(ClipMode::Rounded);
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
        let inner = Widget::new()
            .id(chip_id.with("content"))
            .min_height(t.close_size + padding.sums().h)
            .padding(padding);
        widget.record(ui, Some(&chip_chrome), Stack::col(), |ui| {
            if selected {
                Widget::new()
                    .id(chip_id.with("cap"))
                    .size((Sizing::FILL, cap))
                    .record(ui, Some(&Chrome::new(self.cap)), Leaf, |_| {});
            }
            let row = Stack::row().gap(t.label_gap).child_align(VAlign::Center);
            inner.record(ui, None, row, |ui| {
                content(ui, &chip);
                if let Some(close) = &close {
                    let button = Widget::new()
                        .id(close_id)
                        .size(t.close_size)
                        .sense(Sense::CLICK)
                        .align(VAlign::Center);
                    let centered = Layers::new().child_align(Align::CENTER);
                    button.record(ui, Some(&close.chrome), centered, |ui| {
                        close.cross(
                            ui.recorder(),
                            t.close_size,
                            t.close_glyph_span,
                            t.close_glyph_width,
                        );
                    });
                }
                if close_slot {
                    Widget::new()
                        .id(close_id.with("slot"))
                        .size(t.close_size)
                        .record(ui, None, Leaf, |_| {});
                }
            });
        });

        let (ui, strip) = (ui.recorder(), self.strip);
        give_on_click(ui, chip_id, strip, TabOperation::Activate(slot));
        if close.is_some() {
            give_on_click(ui, close_id, strip, TabOperation::Close(slot));
        }
        if item.draggable && matches!(self.drag, ChipDrag::Reorder) {
            let key = item.key;
            let carries = Carries {
                strip: strip.id,
                slot,
                key,
            };
            strip.handle(ui, On::Input(chip_id), carries, Carries::update);
        }
    }

    /// The insertion mark at the boundary of `slot`: centered in the gutter before its chip, or
    /// after the last chip for the append, and held inside the band where that boundary is panned
    /// out of sight. Recorded in the tooltip layer, over whatever the drag crosses.
    fn caret(&self, ui: &mut Recorder, slot: usize) {
        let t = self.theme;
        let strip = self.strip.id;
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
                Widget::new()
                    .id(strip.with("caret"))
                    .size(Sizing::FILL)
                    .record(ui, Some(&fill), Leaf, |_| {});
            });
    }

    /// The trailing chevron and its menu, recorded only while the chips overflow ([`RowFit`]). The
    /// menu lists every chip: visibility comes from the last pass's rects, so listing only hidden
    /// ones would add and drop rows under the open menu.
    fn overflow_menu(&self, ui: &mut Recorder) {
        let strip = self.strip;
        let items = self.items;
        let button_id = strip.id.with("overflow");
        let chevron = self.glyph_button(ui, button_id);
        let t = self.theme;
        let [_, _, band_r, band_b] = t.strip_padding.to_array();
        let button = Widget::new()
            .id(button_id)
            .size(t.close_size)
            .margin(Spacing::new(0.0, 0.0, band_r, band_b))
            .sense(Sense::CLICK)
            .align(VAlign::Bottom);
        let centered = Layers::new().child_align(Align::CENTER);
        button.record(ui, Some(&chevron.chrome), centered, |ui| {
            chevron.ellipsis(ui, t.close_size, t.close_glyph_span, t.close_glyph_width);
        });
        // A menu button: the chevron's click toggles a menu below it, which marks the selected
        // chip and opens on it from the keyboard.
        let selected = self.selected;
        let landing = selected.map_or(MenuLanding::First, |slot| {
            MenuLanding::Row(button_id.with(items[slot].key))
        });
        let row_style = self.menu_style.map(|menu| &menu.item);
        Menu::below(&chevron.response)
            .style(self.menu_style)
            .landing(landing)
            .show(ui, |ui| {
                for (i, item) in items.iter().enumerate() {
                    let row = button_id.with(item.key);
                    give_on_click(ui, row, strip, TabOperation::Activate(i));
                    MenuItem::new(item.label)
                        .id(row)
                        .style(row_style)
                        .selected(selected == Some(i))
                        .show(ui);
                }
            });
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
    use palantir_core::Rect;

    pub(crate) fn insertion_slot(chips: impl IntoIterator<Item = Rect>, x: f32) -> usize {
        super::insertion_slot(chips, x)
    }
}
