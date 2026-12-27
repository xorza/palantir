//! [`Routes`]: where each edge of a recorded frame goes: a widget's behavior, or a row of the app.

use std::any::Any;
use std::fmt;
use std::marker::PhantomData;

use crate::common::type_slots::{Slot, TypeSlots};
use crate::input::Input;
use crate::input::key_reader::KeyReader;
use crate::input::listens::Listens;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::{KeyClass, KeyFilter};
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::pointer::{PointerButton, PointerEvent};
use crate::primitives::input::pointer_wake::PointerWake;
use crate::primitives::input::shortcut::Shortcut;
use crate::scene::plane::Plane;
use crate::ui::behavior::{Behavior, BehaviorCtx, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::window::Window;

/// What a record routed: kept until the next record, as the tree is, over paint-only frames too, so
/// an edge meets the frame on the screen. As GPUI calls the listeners of its `rendered_frame`
/// ([`window.rs`](https://docs.rs/crate/gpui/0.2.2/source/src/window.rs)). Its buffers keep their
/// capacity from record to record.
#[derive(Default)]
pub(super) struct Routes {
    /// In record order.
    list: Vec<Route>,
    /// What the [`Route::Pointer`]s of the list take, as each move of the pointer asks.
    pointer: PointerWake,
    behaviors: TypeSlots<dyn Behaving>,
}

impl fmt::Debug for Routes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Routes")
            .field("list", &self.list)
            .finish_non_exhaustive()
    }
}

/// The edge a route waits for, and who takes it: each edge holds the takers it may have, and no
/// other.
#[derive(Clone, Copy, Debug)]
pub(super) enum Route {
    /// One edge of a widget.
    Edge(WidgetId, WidgetEdge, EdgeTaker),
    /// Whatever input reaches a widget.
    Input(WidgetId, BehaviorAt),
    /// What a widget's behavior hands over.
    Event(WidgetId, Taker),
    Key(KeyMatch, KeyReader, KeyTaker),
    KeyUp(Key, Slot),
    Pointer(PointerWake, Plane, Taker),
    /// A press of any button that began and ended on `barrier` closes `overlay`, also a disabled
    /// one.
    Outside {
        barrier: WidgetId,
        overlay: WidgetId,
    },
    /// Escape closes this overlay, where it is granted to the overlay itself, also a disabled one.
    Escape(WidgetId),
    CloseRequest(Slot),
    /// The focus came to this widget or into its subtree.
    FocusIn(WidgetId, BehaviorAt),
}

/// Who takes an event of a widget, or a watched pointer event: a row, or a behavior or a hearer.
#[derive(Clone, Copy, Debug)]
pub(super) enum Taker {
    Map(Slot),
    Behave(BehaviorAt),
}

/// Who takes one edge of a widget: a row, or the overlay it asks to close.
#[derive(Clone, Copy, Debug)]
pub(super) enum EdgeTaker {
    Map(Slot),
    Close(WidgetId),
}

/// Who takes a press of a key: a row, a behavior, or the widget it clicks.
#[derive(Clone, Copy, Debug)]
pub(super) enum KeyTaker {
    Map(Slot),
    Behave(BehaviorAt),
    Click(WidgetId),
}

/// A behavior or a hearer, and the widget whose state and events it has.
#[derive(Clone, Copy, Debug)]
pub(super) struct BehaviorAt {
    slot: Slot,
    pub(super) whole: WidgetId,
}

/// An edge of one widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WidgetEdge {
    Press(PointerButton),
    Click(PointerButton),
    /// The second click of a run.
    DoubleClick,
    Drag(PointerButton),
    Scroll,
    Hover,
    Focus,
}

/// A press a route takes, where it is granted to the route's reader.
#[derive(Clone, Copy, Debug)]
pub(super) enum KeyMatch {
    /// The chord, its modifiers exactly; the open edit first does as it says.
    Shortcut(Shortcut, OpenEdit),
    /// The key, whatever the modifiers.
    Key(Key),
    /// Every press of the reader's plane, granted or not.
    Every,
    /// The chord, on the reader's plane, granted or not.
    Overheard(Shortcut),
    /// A strike of a class, no repeat, while the focus is in the widget.
    Strike(KeyFilter, WidgetId),
    /// A press of a class while the focus is in the widget.
    Within(KeyFilter, WidgetId),
}

/// What becomes of an edit in progress as a chord's row acts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenEdit {
    /// It hands over what is typed first and goes on, so what the chord saves or runs has it, as
    /// AppKit's [`commitEditing`](https://developer.apple.com/documentation/appkit/nseditor).
    #[default]
    Commit,
    /// It is left alone, for a chord that reads no value: a zoom must not apply half a number.
    Keep,
}

impl WidgetEdge {
    pub(super) const fn meets(self, input: &WidgetInput<'_>) -> bool {
        match (self, input) {
            (Self::Press(want), WidgetInput::Press(button, _))
            | (Self::Click(want), WidgetInput::Click(button, _))
            | (Self::Drag(want), WidgetInput::Drag(button, _)) => want.idx() == button.idx(),
            (Self::DoubleClick, WidgetInput::Click(PointerButton::Left, click)) => click.count == 2,
            (Self::Scroll, WidgetInput::Scroll(_))
            | (Self::Hover, WidgetInput::Hover(_))
            | (Self::Focus, WidgetInput::Focus(_)) => true,
            _ => false,
        }
    }
}

impl KeyMatch {
    /// Whether the press is one this waits for, wherever it is granted.
    pub(super) fn matches(&self, press: KeyPress) -> bool {
        match *self {
            Self::Shortcut(shortcut, _) | Self::Overheard(shortcut) => shortcut.matches(press),
            Self::Key(key) => key.same_key(press.key),
            Self::Every => true,
            Self::Strike(classes, _) => {
                !press.repeat
                    && matches!(press.class(), KeyClass::Space | KeyClass::Enter)
                    && classes.takes(press.class())
            }
            Self::Within(classes, _) => classes.takes(press.class()),
        }
    }

    /// The widget the focus has to be in, for one that asks it.
    const fn focus_holder(&self) -> Option<WidgetId> {
        match *self {
            Self::Strike(_, id) | Self::Within(_, id) => Some(id),
            Self::Shortcut(..) | Self::Key(_) | Self::Every | Self::Overheard(_) => None,
        }
    }
}

impl Listens for Routes {
    fn hears_press(&self, press: KeyPress, input: &Input) -> bool {
        self.list.iter().any(|route| match route {
            Route::Key(on, ..) => {
                on.matches(press) && on.focus_holder().is_none_or(|id| input.focus_is_in(id))
            }
            Route::Escape(_) => Shortcut::key(Key::Escape).matches(press),
            Route::Input(id, _) => input.is_granted_to(press.class(), *id),
            _ => false,
        })
    }

    fn names_press(&self, press: KeyPress) -> bool {
        self.list.iter().any(|route| match route {
            Route::Key(on, ..) => match on {
                KeyMatch::Shortcut(..) | KeyMatch::Key(_) | KeyMatch::Overheard(_) => {
                    on.matches(press)
                }
                KeyMatch::Every | KeyMatch::Strike(..) | KeyMatch::Within(..) => false,
            },
            _ => false,
        })
    }

    fn hears_release(&self, key: Key) -> bool {
        self.list
            .iter()
            .any(|route| matches!(route, Route::KeyUp(of, _) if of.same_key(key)))
    }

    fn hears_pointer(&self, event: PointerEvent) -> bool {
        self.pointer.takes(event)
    }
}

impl Routes {
    pub(super) fn clear(&mut self) {
        self.list.clear();
        self.pointer = PointerWake::NONE;
        for store in self.behaviors.iter_mut() {
            store.clear();
        }
    }

    pub(super) fn push(&mut self, route: Route) {
        if let Route::Pointer(wake, ..) = route {
            self.pointer = self.pointer.union(wake);
        }
        self.list.push(route);
    }

    /// Hold `behavior` for the route that runs it, with the state and the events of the widget
    /// `whole`.
    pub(super) fn hold<B: Behavior>(&mut self, whole: WidgetId, behavior: B) -> BehaviorAt {
        let store = self
            .behaviors
            .store_of::<Behaviors<B>>(|| Box::<Behaviors<B>>::default());
        let behaviors = (self.behaviors.get_mut(store) as &mut dyn Any)
            .downcast_mut::<Behaviors<B>>()
            .expect("the slot is of its type");
        let idx = u32::try_from(behaviors.list.len()).expect("fewer behaviors than nodes");
        behaviors.list.push(behavior);
        BehaviorAt {
            slot: Slot { store, idx },
            whole,
        }
    }

    /// Have `hears` take what the behaviors of the widget `part` make, with the state and the events
    /// of the widget `whole`.
    pub(super) fn hear<S, H, E, F>(&mut self, part: WidgetId, whole: WidgetId, hears: F)
    where
        S: Default + 'static,
        H: 'static,
        E: 'static,
        F: FnMut(&mut S, &H, &mut BehaviorCtx<'_, E>) + 'static,
    {
        let store = self
            .behaviors
            .store_of::<Hearers<S, H, E, F>>(|| Box::<Hearers<S, H, E, F>>::default());
        let hearers = (self.behaviors.get_mut(store) as &mut dyn Any)
            .downcast_mut::<Hearers<S, H, E, F>>()
            .expect("the slot is of its type");
        let idx = u32::try_from(hearers.list.len()).expect("fewer hearers than nodes");
        hearers.list.push(hears);
        let slot = Slot { store, idx };
        self.push(Route::Event(
            part,
            Taker::Behave(BehaviorAt { slot, whole }),
        ));
    }

    pub(super) fn get(&self, idx: usize) -> Option<Route> {
        self.list.get(idx).copied()
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = Route> + '_ {
        self.list.iter().copied()
    }

    /// Run the behavior `at`; its events stay in the store until the next run of its type. Returns
    /// how many it made.
    pub(super) fn run(
        &mut self,
        at: BehaviorAt,
        input: WidgetInput<'_>,
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> usize {
        self.behaviors
            .get_mut(at.slot.store)
            .run(at, Reached::Input(input), window, commands)
    }

    /// Run the hearer `at` over the `idx`th event the last run of `from` made. Returns how many
    /// events it made in turn.
    pub(super) fn run_hearer(
        &mut self,
        at: BehaviorAt,
        (from, idx): (BehaviorAt, usize),
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> usize {
        // A widget whose editor records under its own id would hear itself.
        if at.slot.store == from.slot.store {
            return 0;
        }
        let [hearer, part] = self.behaviors.get_two(at.slot.store, from.slot.store);
        hearer.run(at, Reached::Event(part.event(idx)), window, commands)
    }

    /// The `idx`th event the last run of a behavior of the type of `at` made.
    pub(super) fn event(&self, at: BehaviorAt, idx: usize) -> &dyn Any {
        self.behaviors.get(at.slot.store).event(idx)
    }
}

/// What reached a behavior or a hearer.
#[derive(Clone, Copy)]
enum Reached<'a> {
    Input(WidgetInput<'a>),
    Event(&'a dyn Any),
}

/// The behaviors, or the hearers, of one type a record made, with the type erased.
trait Behaving: Any {
    fn clear(&mut self);
    fn run(
        &mut self,
        at: BehaviorAt,
        reached: Reached<'_>,
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> usize;
    fn event(&self, idx: usize) -> &dyn Any;
}

struct Behaviors<B: Behavior> {
    list: Vec<B>,
    events: Vec<B::Event>,
}

impl<B: Behavior> Default for Behaviors<B> {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            events: Vec::new(),
        }
    }
}

impl<B: Behavior> Behaving for Behaviors<B> {
    fn clear(&mut self) {
        self.list.clear();
        self.events.clear();
    }

    fn run(
        &mut self,
        at: BehaviorAt,
        reached: Reached<'_>,
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> usize {
        let Reached::Input(input) = reached else {
            unreachable!("an event goes to a hearer");
        };
        self.events.clear();
        let behavior = &mut self.list[at.slot.idx as usize];
        let events = &mut self.events;
        window.lend_state(at.whole, |window, state| {
            let ctx = &mut BehaviorCtx {
                window,
                commands,
                events,
            };
            behavior.update(state, input, ctx);
        });
        self.events.len()
    }

    fn event(&self, idx: usize) -> &dyn Any {
        &self.events[idx]
    }
}

/// The closures `F` of one [`Recorder::hear`](crate::ui::recorder::Recorder::hear) call.
struct Hearers<S, H, E, F> {
    list: Vec<F>,
    events: Vec<E>,
    hears: PhantomData<fn(&mut S, &H)>,
}

impl<S, H, E, F> Default for Hearers<S, H, E, F> {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            events: Vec::new(),
            hears: PhantomData,
        }
    }
}

impl<S, H, E, F> Behaving for Hearers<S, H, E, F>
where
    S: Default + 'static,
    H: 'static,
    E: 'static,
    F: FnMut(&mut S, &H, &mut BehaviorCtx<'_, E>) + 'static,
{
    fn clear(&mut self) {
        self.list.clear();
        self.events.clear();
    }

    fn run(
        &mut self,
        at: BehaviorAt,
        reached: Reached<'_>,
        window: &mut Window,
        commands: &mut UiCommands,
    ) -> usize {
        let Reached::Event(event) = reached else {
            unreachable!("an edge goes to a behavior");
        };
        self.events.clear();
        if let Some(heard) = event.downcast_ref::<H>() {
            let hearer = &mut self.list[at.slot.idx as usize];
            let events = &mut self.events;
            window.lend_state(at.whole, |window, state| {
                let ctx = &mut BehaviorCtx {
                    window,
                    commands,
                    events,
                };
                hearer(state, heard, ctx);
            });
        }
        self.events.len()
    }

    fn event(&self, idx: usize) -> &dyn Any {
        &self.events[idx]
    }
}
