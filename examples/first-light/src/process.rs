//! Process: the steps from the night's frames to one picture, wired by hand, each with what it makes.

use palantir::glam::Vec2;
use palantir::{
    Align, BarMode, Border, Button, Canvas, CanvasScope, Chrome, Configure, Corners, CubicBezier,
    Drag, DragPhase, FontWeight, ImagePaint, Justify, Key, LineCap, Menu, MenuItem, Panel,
    PointerButton, Rect, Response, RgbaF32, Scroll, Sense, Shape, Shortcut, Size, SizeSpec, Sizing,
    Slider, Stroke, Text, TextStyle, UiCommands, WidgetId, ZoomConfig, fmt,
};

use crate::app::{Action, Ui};
use crate::graph::{BOARD, CARD_W, Graph, Input, Kind, Knob, Node, NodeId, PICTURE_H, Step};
use crate::look::{self, DIM, GLASS, GLASS_EDGE, GOLD, INK, NIGHT};
use crate::night::Gathered;
use crate::pictures::{Picture, Pictures, Subject};

const CARD_RADIUS: f32 = 14.0;
/// The side of the square a port is caught in, larger than the dot it shows.
const PORT: f32 = 22.0;
/// Of the round button on a wire.
const PLUS: f32 = 20.0;

const ZOOM: ZoomConfig = ZoomConfig::new(0.25..=3.0, 1.15);

/// The graph as a person sees and moves it.
#[derive(Debug, Default)]
pub(crate) struct Board {
    pub(crate) graph: Graph,
    selected: Option<NodeId>,
    /// Where the node under way was as its drag began.
    lifted: Vec2,
    /// The view's offset as a drag of the board began.
    panned: Vec2,
    loose: Option<Loose>,
    /// The person has moved the view or a node; until then the view shows the whole graph.
    settled: bool,
}

/// A wire that hangs on the pointer.
#[derive(Clone, Copy, Debug)]
struct Loose {
    end: End,
    at: Vec2,
}

/// The end of a loose wire that holds still.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End {
    From(NodeId),
    Into(Input),
}

/// What a person does at the graph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProcessAction {
    /// A node of the kind, at this place on the board.
    Add(Kind, Vec2),
    /// A step of the kind on the wire that ends here.
    Splice(Kind, Input),
    Remove(NodeId),
    /// Bring a node to the top and select it.
    Pick(NodeId),
    /// A step of a node's drag.
    Carry(NodeId, Drag),
    /// A node's knob goes here.
    Turn(NodeId, f32),
    /// A step of a drag of the port `end`, whose square's corner is at `corner` of the board.
    Pull {
        end: End,
        corner: Vec2,
        drag: Drag,
    },
    /// A step of a drag of the board, whose view stood at `from` as the frame showed it.
    Pan {
        from: Vec2,
        zoom: f32,
        drag: Drag,
    },
    /// The wheel or a pinch moved the view.
    Scroll,
    /// Show the whole graph.
    ShowAll,
    Deselect,
}

fn view_id() -> WidgetId {
    WidgetId::from_hash("first_light::process::view")
}

fn board_id() -> WidgetId {
    WidgetId::from_hash("first_light::process::board")
}

fn node_id(node: NodeId) -> WidgetId {
    WidgetId::from_hash(("first_light::process::node", node))
}

fn output_id(node: NodeId) -> WidgetId {
    WidgetId::from_hash(("first_light::process::output", node))
}

fn input_id(input: Input) -> WidgetId {
    WidgetId::from_hash(("first_light::process::input", input))
}

fn plus_id(input: Input) -> WidgetId {
    WidgetId::from_hash(("first_light::process::plus", input))
}

/// Where a node's card lies on the board.
const fn area(node: &Node) -> Rect {
    let size = node.step.kind.card();
    Rect::new(node.at.x, node.at.y, size.w, size.h)
}

/// The ports stand at the middle of the picture.
fn output_at(node: &Node) -> Vec2 {
    node.at + Vec2::new(CARD_W, 0.5 * PICTURE_H)
}

fn input_at(node: &Node, slot: usize) -> Vec2 {
    /// Between two inputs.
    const APART: f32 = 28.0;
    let from_middle = slot as f32 - 0.5 * (node.step.kind.inputs().len() - 1) as f32;
    node.at + Vec2::new(0.0, 0.5 * PICTURE_H + APART * from_middle)
}

/// The color a node and the wires from it share.
const fn hue(kind: Kind) -> RgbaF32 {
    match kind {
        Kind::Stack(filter) => look::filter(filter),
        _ => GOLD,
    }
}

impl Board {
    /// A step of the drag of the node `id`.
    fn carry(&mut self, id: NodeId, drag: Drag) {
        if drag.phase == DragPhase::Started
            && let Some(node) = self.graph.node(id)
        {
            self.lifted = node.at;
            self.settled = true;
        }
        self.graph.place(id, self.lifted + drag.travel);
    }

    /// A step of the drag of `port`, whose square's corner is at `corner` of the board: a loose
    /// wire that hangs from it, until it is let go over a port it fits.
    fn pull(&mut self, port: End, corner: Vec2, drag: Drag) {
        let at = corner + drag.local;
        match drag.phase {
            DragPhase::Started => {
                let end = match port {
                    // A wire that is there comes off its input and hangs from what the input read.
                    End::Into(input) => self.graph.disconnect(input).map_or(port, End::From),
                    End::From(_) => port,
                };
                self.loose = Some(Loose { end, at });
            }
            DragPhase::Moved => {
                if let Some(loose) = &mut self.loose {
                    loose.at = at;
                }
            }
            DragPhase::Stopped => {
                if let (Some(loose), Some(over)) = (self.loose.take(), drag.over) {
                    self.land(loose.end, over);
                }
            }
            DragPhase::Cut => self.loose = None,
        }
    }

    /// Join the loose wire held at `end` to the port `over`, or to the first free input of the node
    /// `over`.
    fn land(&mut self, end: End, over: WidgetId) {
        let mut found = None;
        for node in self.graph.nodes() {
            match end {
                End::Into(input)
                    if over == output_id(node.step.id) || over == node_id(node.step.id) =>
                {
                    found = Some((node.step.id, input));
                }
                End::From(from) => {
                    let slots = 0..node.step.kind.inputs().len();
                    let port = slots.clone().find(|&slot| {
                        over == input_id(Input {
                            node: node.step.id,
                            slot,
                        })
                    });
                    let free = || {
                        let on_face = over == node_id(node.step.id);
                        let free = slots.clone().find(|&slot| node.step.inputs[slot].is_none());
                        free.filter(|_| on_face)
                    };
                    if let Some(slot) = port.or_else(free) {
                        found = Some((
                            from,
                            Input {
                                node: node.step.id,
                                slot,
                            },
                        ));
                    }
                }
                End::Into(_) => {}
            }
        }
        if let Some((from, input)) = found {
            self.graph.connect(from, input);
        }
    }

    pub(crate) fn update(&mut self, action: ProcessAction, commands: &mut UiCommands) {
        match action {
            ProcessAction::Add(kind, at) => {
                self.settled = true;
                self.selected = self.graph.add(kind, at);
            }
            ProcessAction::Splice(kind, input) => {
                self.selected = self.graph.splice(kind, input);
            }
            ProcessAction::Remove(id) => {
                self.graph.remove(id);
                self.selected = self.selected.filter(|&id| self.graph.node(id).is_some());
            }
            ProcessAction::Pick(id) => {
                self.graph.raise(id);
                self.selected = Some(id);
            }
            ProcessAction::Carry(id, drag) => self.carry(id, drag),
            ProcessAction::Turn(id, knob) => {
                if let Some(node) = self.graph.node_mut(id) {
                    node.step.knob = knob;
                }
            }
            ProcessAction::Pull { end, corner, drag } => self.pull(end, corner, drag),
            ProcessAction::Pan { from, zoom, drag } => {
                if drag.phase == DragPhase::Started {
                    self.panned = from;
                    self.settled = true;
                }
                Scroll::set_offset(commands, view_id(), self.panned - zoom * drag.travel);
            }
            ProcessAction::Scroll => self.settled = true,
            ProcessAction::ShowAll => self.settled = false,
            ProcessAction::Deselect => self.selected = None,
        }
    }

    pub(crate) fn show(&self, ui: &mut Ui, pictures: &Pictures, gathered: Gathered) {
        if let Some(id) = self.selected {
            for key in [Key::Delete, Key::Backspace] {
                ui.on_key(key, move |_| Action::Process(ProcessAction::Remove(id)));
            }
        }
        Panel::zstack().size(SizeSpec::FILL).show(ui, |ui| {
            let viewport = ui.tracked_size(view_id());
            self.board(ui, viewport, pictures, gathered);
            Panel::hstack()
                .align(Align::BOTTOM_RIGHT)
                .gap(8.0)
                .show(ui, |ui| self.buttons(ui, viewport));
        });
    }

    fn board(&self, ui: &mut Ui, viewport: Option<Size>, pictures: &Pictures, gathered: Gathered) {
        let mut view = Scroll::both()
            .id(view_id())
            .size(SizeSpec::FILL)
            .bar_mode(BarMode::Hidden)
            .zoom_config(ZOOM);
        if let Some(viewport) = viewport.filter(|_| !self.settled) {
            let (offset, zoom) = self.framing(viewport);
            view = view.held_at(offset, zoom);
        }
        view.show(ui, |ui| {
            let board = Canvas::new()
                .id(board_id())
                .size(BOARD)
                .sense(Sense::DRAG)
                .show(ui, |canvas| {
                    self.wires(canvas.ui());
                    for node in self.graph.nodes() {
                        let picture = pictures.of(Subject::Node(node.step.id));
                        self.node(canvas, node, picture, gathered);
                    }
                    self.pluses(canvas);
                    self.loose_wire(canvas.ui());
                })
                .response;
            pan(ui, board);
        })
        .response
        .on_scroll(ui, |_| Action::Process(ProcessAction::Scroll));
    }

    /// The offset and the zoom that show the whole graph in `viewport`, no larger than it is.
    fn framing(&self, viewport: Size) -> (Vec2, f32) {
        let nodes = self.graph.nodes().iter();
        let cards = nodes.map(area);
        let all = cards.reduce(Rect::union).expect("a graph keeps its Out");
        // Room for the ports on the first card and the last.
        let all = all.inflated(12.0);
        let zoom = (viewport.w / all.size.w)
            .min(viewport.h / all.size.h)
            .clamp(ZOOM.min(), 1.0);
        let half = 0.5 * Vec2::new(viewport.w, viewport.h);
        (zoom * all.center() - half, zoom)
    }

    fn is_full(&self) -> bool {
        self.graph.nodes().len() == Graph::NODES_MAX
    }

    /// The ways to what lies on no wire: any node, in the middle of the view, and the whole graph.
    fn buttons(&self, ui: &mut Ui, viewport: Option<Size>) {
        let add = Button::new()
            .label("Add ▾")
            .disabled(self.is_full())
            .show(ui);
        Menu::below(&add).show(ui, |ui| {
            let half = viewport.map_or(Vec2::ZERO, |size| 0.5 * Vec2::new(size.w, size.h));
            let middle = (Scroll::offset(ui, view_id()) + half) / Scroll::zoom(ui, view_id());
            for kind in Kind::ADDABLE {
                let card = kind.card();
                let at = middle - 0.5 * Vec2::new(card.w, card.h);
                MenuItem::new(kind.label())
                    .id_salt(kind.label())
                    .show(ui)
                    .on_click(ui, move |_| Action::Process(ProcessAction::Add(kind, at)));
            }
        });
        Button::new()
            .label("Show all")
            .disabled(!self.settled)
            .show(ui)
            .on_click(ui, |_| Action::Process(ProcessAction::ShowAll));
    }

    /// Each wire's end, with the node it comes from and the one it goes to.
    fn wired(&self) -> impl Iterator<Item = (&Node, &Node, Input)> {
        self.graph.nodes().iter().flat_map(move |to| {
            let inputs = to.step.inputs.iter().enumerate();
            inputs.filter_map(move |(slot, from)| {
                let node = to.step.id;
                Some((self.graph.node((*from)?)?, to, Input { node, slot }))
            })
        })
    }

    fn wires(&self, ui: &mut Ui) {
        for (from, to, input) in self.wired() {
            let color = hue(from.step.kind);
            wire(ui, output_at(from), input_at(to, input.slot), color);
        }
    }

    /// A round button in the middle of each wire, whose menu puts a step there.
    fn pluses(&self, canvas: &mut CanvasScope<'_, Ui>) {
        if self.is_full() {
            return;
        }
        for (from, to, input) in self.wired() {
            let middle = output_at(from).midpoint(input_at(to, input.slot));
            canvas.at(middle - Vec2::splat(0.5 * PLUS), |ui| {
                let plus = plus(ui, plus_id(input));
                Menu::below(&plus).show(ui, |ui| {
                    for kind in Kind::STEPS {
                        MenuItem::new(kind.label())
                            .id_salt(kind.label())
                            .show(ui)
                            .on_click(ui, move |_| {
                                Action::Process(ProcessAction::Splice(kind, input))
                            });
                    }
                });
            });
        }
    }

    fn loose_wire(&self, ui: &mut Ui) {
        let Some(loose) = self.loose else { return };
        match loose.end {
            End::From(from) => {
                if let Some(from) = self.graph.node(from) {
                    wire(ui, output_at(from), loose.at, hue(from.step.kind));
                }
            }
            End::Into(input) => {
                if let Some(node) = self.graph.node(input.node) {
                    wire(ui, loose.at, input_at(node, input.slot), DIM);
                }
            }
        }
    }

    /// A node with its ports and its menu.
    fn node(
        &self,
        canvas: &mut CanvasScope<'_, Ui>,
        node: &Node,
        picture: Picture,
        gathered: Gathered,
    ) {
        let Step { id, kind, .. } = node.step;
        let card = Chrome::rounded(GLASS.with_alpha(0.65), CARD_RADIUS)
            .with_border(Border::new(GLASS_EDGE, 1.0));
        let face = canvas.at(node.at, |ui| {
            Panel::vstack()
                .id(node_id(id))
                .size(kind.card())
                .sense(Sense::DRAG)
                .chrome(card)
                .show(ui, |ui| face(ui, node, picture, gathered))
                .response
                .on_press(ui, PointerButton::Left, move |_| {
                    Action::Process(ProcessAction::Pick(id))
                })
                .on_drag(ui, PointerButton::Left, move |drag| {
                    Action::Process(ProcessAction::Carry(id, drag))
                })
        });
        if self.selected == Some(id) {
            let ring = Border::new(GOLD, 2.0);
            canvas
                .ui()
                .add_shape(Shape::rect().at(area(node)).corners(CARD_RADIUS), ring);
        }
        if kind != Kind::Out {
            Menu::context(&face).show(canvas.ui(), |ui| {
                MenuItem::new("Remove")
                    .shortcut_hint(Shortcut::key(Key::Delete))
                    .show(ui)
                    .on_click(ui, move |_| Action::Process(ProcessAction::Remove(id)));
            });
            port(canvas, End::From(id), output_at(node), Some(hue(kind)));
        }
        for (slot, name) in kind.inputs().iter().enumerate() {
            let at = input_at(node, slot);
            let from = node.step.inputs[slot].and_then(|from| self.graph.node(from));
            let color = from.map(|from| hue(from.step.kind));
            port(canvas, End::Into(Input { node: id, slot }), at, color);
            let name = Shape::text(name, look::SMALL.font()).at_origin(at + Vec2::new(12.0, -8.0));
            canvas.ui().add_shape(name, INK);
        }
    }
}

/// What stands on a card: its picture to the edges, and under it the name and what the kind has.
fn face(ui: &mut Ui, node: &Node, shown: Picture, gathered: Gathered) {
    const NAME: TextStyle = look::BODY
        .with_font_size(14.0)
        .with_weight(FontWeight::BOLD);
    let Step { id, kind, knob, .. } = node.step;
    Panel::zstack()
        .id_salt("picture")
        .size((Sizing::FILL, Sizing::fixed(PICTURE_H)))
        .child_align(Align::CENTER)
        .show(ui, |ui| match (shown, kind) {
            (Picture::Shown(handle), _) => {
                // Inside the card's edge.
                let area = Rect::new(1.0, 1.0, CARD_W - 2.0, PICTURE_H - 1.0);
                let corners = Corners::new(CARD_RADIUS - 1.0, CARD_RADIUS - 1.0, 0.0, 0.0);
                let area = Shape::rect().at(area).corners(corners);
                ui.add_shape(area, ImagePaint::new(handle));
            }
            (Picture::Awaited, _) => say(ui, "Working…"),
            (Picture::Nothing, Kind::Stack(_)) => say(ui, "No frames yet"),
            (Picture::Nothing, _) => say(ui, "Nothing comes in"),
        });
    Panel::vstack()
        .id_salt("foot")
        .size(SizeSpec::FILL)
        .padding((12.0, 8.0))
        .gap(7.0)
        .show(ui, |ui| {
            Panel::hstack().size(SizeSpec::FILL_W).show(ui, |ui| {
                let name = Text::new(kind.label()).style(&NAME);
                name.size(SizeSpec::FILL_W).show(ui);
                if let Kind::Stack(filter) = kind {
                    let light = fmt!(ui, "{} min", gathered.seconds(filter) / 60);
                    Text::new(light).style(&look::SMALL).show(ui);
                }
            });
            if kind == Kind::Out {
                say(ui, "Behind every view");
            }
            if let Some(Knob { name, .. }) = kind.knob() {
                Panel::hstack()
                    .id_salt("knob")
                    .size(SizeSpec::FILL_W)
                    .justify(Justify::SpaceBetween)
                    .show(ui, |ui| {
                        say(ui, name);
                        let value = fmt!(ui, "{:.0}%", 100.0 * knob);
                        Text::new(value).style(&look::SMALL).show(ui);
                    });
                Slider::new(knob, 0.0..=1.0)
                    .step(0.01)
                    .show(ui)
                    .on_change(ui, move |knob| {
                        Action::Process(ProcessAction::Turn(id, knob))
                    });
            }
        });
}

fn say(ui: &mut Ui, text: &'static str) {
    Text::new(text).style(&look::SMALL).show(ui);
}

/// A press of the board lets go of the selection, and a drag of it moves the view over it.
fn pan(ui: &mut Ui, board: Response) {
    let (from, zoom) = (Scroll::offset(ui, view_id()), Scroll::zoom(ui, view_id()));
    board
        .on_press(ui, PointerButton::Left, |_| {
            Action::Process(ProcessAction::Deselect)
        })
        .on_drag(ui, PointerButton::Left, move |drag| {
            Action::Process(ProcessAction::Pan { from, zoom, drag })
        });
}

/// A wire leaves its output to the right and comes to its input from the left.
fn wire(ui: &mut Ui, from: Vec2, to: Vec2, color: RgbaF32) {
    let reach = Vec2::new((0.5 * (to.x - from.x).abs()).max(24.0), 0.0);
    let curve = CubicBezier {
        p0: from,
        p1: from + reach,
        p2: to - reach,
        p3: to,
    };
    let stroke = Stroke::new(color, 2.5).with_cap(LineCap::Round);
    ui.add_shape(Shape::cubic_bezier(curve), stroke);
}

fn plus(ui: &mut Ui, id: WidgetId) -> Response {
    let hot = ui.response_for(id).pointer_over;
    Canvas::new()
        .id(id)
        .size(PLUS)
        .sense(Sense::CLICK)
        .show(ui, |canvas| {
            let ui = canvas.ui();
            ui.add_shape(Shape::circle(), if hot { INK } else { DIM });
            let (middle, arm) = (Vec2::splat(0.5 * PLUS), 0.22 * PLUS);
            for arm in [Vec2::new(arm, 0.0), Vec2::new(0.0, arm)] {
                let stroke = Stroke::new(NIGHT, 2.0).with_cap(LineCap::Round);
                ui.add_shape(Shape::line(middle - arm, middle + arm), stroke);
            }
        })
        .response
}

/// A dot on a node's edge, filled where a wire ends in it.
fn port(canvas: &mut CanvasScope<'_, Ui>, end: End, at: Vec2, color: Option<RgbaF32>) {
    let id = match end {
        End::From(node) => output_id(node),
        End::Into(input) => input_id(input),
    };
    let corner = at - Vec2::splat(0.5 * PORT);
    let hot = canvas.ui().response_for(id).pointer_over;
    let width = if hot { 16.0 } else { 12.0 };
    canvas.at(corner, |ui| {
        Canvas::new()
            .id(id)
            .size(PORT)
            .sense(Sense::DRAG)
            .show(ui, |canvas| {
                let middle = Vec2::splat(0.5 * PORT);
                let dot = Rect::from_center_size(middle, Size::new(width, width));
                let ui = canvas.ui();
                ui.add_shape(Shape::circle().at(dot), color.unwrap_or(NIGHT));
                if color.is_none() {
                    ui.add_shape(Shape::circle().at(dot), Stroke::new(DIM, 2.0));
                }
            })
            .response
            .on_drag(ui, PointerButton::Left, move |drag| {
                Action::Process(ProcessAction::Pull { end, corner, drag })
            })
    });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use palantir::glam::{UVec2, Vec2};
    use palantir::{AgentWindow, Harness, Key, PointerButton, Shortcut, WidgetId};

    use crate::app::{Action, FirstLight, View};
    use crate::graph::{Graph, Input, Kind, Node, NodeId};
    use crate::night::NightAction;
    use crate::pictures::{Picture, Subject};
    use crate::plan::Filter;
    use crate::process::{input_id, node_id, output_id, plus_id};

    fn opened() -> (Harness<Action>, FirstLight) {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut app = FirstLight::open(View::Process, h.assets());
        h.session(&mut app).settle().unwrap();
        (h, app)
    }

    /// The first node of `kind`, as the graph has it now.
    fn node(app: &FirstLight, kind: Kind) -> Node {
        let nodes = app.board().graph.nodes();
        nodes
            .iter()
            .find(|node| node.step.kind == kind)
            .unwrap()
            .clone()
    }

    fn center(h: &Harness<Action>, id: WidgetId) -> Vec2 {
        h.shown().response_for(id).rect.unwrap().center()
    }

    fn drag(h: &mut Harness<Action>, app: &mut FirstLight, from: Vec2, to: Vec2) {
        h.press(from, PointerButton::Left);
        h.frame_app(app);
        for at in [from.midpoint(to), to] {
            h.hover(at);
            h.frame_app(app);
        }
        h.release(PointerButton::Left);
        h.session(app).settle().unwrap();
    }

    /// A wire pulled off an input and let go over nothing is gone; pulled from the output again to
    /// the input, or from the input back to the output, it is there again.
    #[test]
    fn a_wire_is_pulled_off_and_on() {
        let (mut h, mut app) = opened();
        let (denoise, stretch) = (
            node(&app, Kind::Denoise).step.id,
            node(&app, Kind::Stretch).step.id,
        );
        let input = input_id(Input {
            node: stretch,
            slot: 0,
        });
        let (from, to) = (center(&h, output_id(denoise)), center(&h, input));
        let nowhere = Vec2::new(to.x, center(&h, node_id(stretch)).y + 160.0);
        for (start, end, read) in [
            (to, nowhere, None),
            (from, to, Some(denoise)),
            (to, nowhere, None),
            (to, from, Some(denoise)),
            (to, nowhere, None),
            (
                from,
                center(&h, node_id(stretch)) - Vec2::new(0.0, 50.0),
                Some(denoise),
            ),
        ] {
            drag(&mut h, &mut app, start, end);
            let reads = node(&app, Kind::Stretch).step.inputs[0];
            assert_eq!(reads, read, "{start} to {end}");
        }
    }

    /// A node goes where it is dragged, at the view's zoom, and Delete closes the wire over it.
    #[test]
    fn a_node_moves_and_goes() {
        let (mut h, mut app) = opened();
        let before = node(&app, Kind::Denoise);
        let title = h.shown().response_for(node_id(before.step.id));
        let at = title.rect.unwrap().min + Vec2::new(60.0, 12.0);
        let zoom = title.transform.scale();
        drag(&mut h, &mut app, at, at + Vec2::new(20.0, -30.0));
        let moved = node(&app, Kind::Denoise).at - before.at;
        assert!(
            (moved - Vec2::new(20.0, -30.0) / zoom).length() < 0.01,
            "{moved}"
        );
        h.key(Key::Delete);
        h.session(&mut app).settle().unwrap();
        assert_eq!(
            node(&app, Kind::Stretch).step.inputs[0],
            Some(node(&app, Kind::Flatten).step.id)
        );
    }

    /// A node that goes by its own menu leaves another one picked, and one that goes picked leaves none.
    #[test]
    fn a_node_that_goes_leaves_the_pick_of_another() {
        let (mut h, mut app) = opened();
        let [stretch, denoise] =
            [Kind::Stretch, Kind::Denoise].map(|kind| node(&app, kind).step.id);
        let title = |h: &Harness<Action>, id| {
            h.shown().response_for(node_id(id)).rect.unwrap().min + Vec2::new(60.0, 12.0)
        };
        h.click(title(&h, stretch));
        h.session(&mut app).settle().unwrap();
        for (goes, left) in [(denoise, Some(stretch)), (stretch, None)] {
            assert_eq!(app.board().selected, Some(stretch));
            h.press(title(&h, goes), PointerButton::Right);
            h.release(PointerButton::Right);
            h.session(&mut app).settle().unwrap();
            // Each system writes the key its own way.
            let row = format!("Remove {}", Shortcut::key(Key::Delete));
            h.click(row.as_str());
            h.session(&mut app).settle().unwrap();
            assert!(app.board().graph.node(goes).is_none());
            assert_eq!(app.board().selected, left);
        }
    }

    /// The plus of a wire opens a menu, and what is picked there lands on the wire.
    #[test]
    fn a_plus_puts_a_step_on_its_wire() {
        let (mut h, mut app) = opened();
        let stretch = node(&app, Kind::Stretch).step.id;
        h.click(plus_id(Input {
            node: stretch,
            slot: 0,
        }));
        h.session(&mut app).settle().unwrap();
        h.click("Sharpen");
        h.session(&mut app).settle().unwrap();
        let sharpen = node(&app, Kind::Sharpen).step;
        assert_eq!(sharpen.inputs[0], Some(node(&app, Kind::Denoise).step.id));
        assert_eq!(node(&app, Kind::Stretch).step.inputs[0], Some(sharpen.id));
    }

    /// Whether the node of `kind` shows a picture, once it is known.
    fn shows(app: &FirstLight, kind: Kind) -> bool {
        let nodes = app.board().graph.nodes();
        let node = nodes.iter().find(|node| node.step.kind == kind).unwrap();
        match app.pictures().of(Subject::Node(node.step.id)) {
            Picture::Shown(_) => true,
            Picture::Nothing => false,
            Picture::Awaited => panic!("{kind:?} is not worked out"),
        }
    }

    /// The pictures follow the night: at 01:30 each filter has frames, a quarter past nine only the
    /// luminance, by its first at 910 s, and at nightfall there is no picture at all. The thread starts
    /// with the first frame, and a node that moves gives it no work.
    #[test]
    fn the_pictures_follow_the_night() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut app = FirstLight::open(View::Process, h.assets());
        assert!(!app.pictures().has_worker());
        h.frame_app(&mut app);
        assert!(app.is_busy());
        app.rest(&mut h);
        let green = Kind::Stack(Filter::Green);
        assert_eq!(
            [green, Kind::Out].map(|kind| shows(&app, kind)),
            [true, true]
        );

        for (hour, shown) in [(0.27, [false, true]), (0.0, [false, false])] {
            let seek = NightAction::Seek(hour);
            app.night_mut().update(seek, Duration::ZERO);
            app.rest(&mut h);
            assert_eq!(
                [green, Kind::Out].map(|kind| shows(&app, kind)),
                shown,
                "{hour}"
            );
        }

        let graph = |app: &mut FirstLight, edit: fn(&mut Graph, NodeId)| {
            let graph = &mut app.board_mut().graph;
            let out = graph.out().step.id;
            edit(graph, out);
        };
        graph(&mut app, |graph, out| {
            graph.node_mut(out).unwrap().at = Vec2::ZERO;
        });
        h.frame_app(&mut app);
        assert!(!app.is_busy(), "a move changes no picture");
        graph(&mut app, |graph, node| {
            graph.disconnect(Input { node, slot: 0 });
        });
        h.frame_app(&mut app);
        assert!(app.is_busy());
    }
}
