//! [`Board`]: the graph as a person sees and moves it.

use palantir::glam::Vec2;
use palantir::{
    BarMode, Border, Canvas, CanvasScope, Configure, CubicBezier, Drag, DragPhase, ImagePaint, Key,
    LineCap, Menu, MenuItem, MenuSeparator, PointerButton, Rect, Response, RgbaF32, Scroll, Sense,
    Shape, Shortcut, Size, SizeSpec, Stroke, TextStyle, UiCommands, WidgetId, ZoomConfig, fmt,
};

use crate::action::{Action, Ui};
use crate::look::{Look, M};
use crate::night::Gathered;
use crate::pictures::{Picture, Pictures, Subject};
use crate::process::dial::Dial;
use crate::process::graph::{Graph, Input, Kind, Knob, Node, NodeId, Step};
use crate::settings::config::Filter;

/// Between two lines of the board's grid.
const GRID: f32 = 100.0;
const COLS: u8 = 26;
const ROWS: u8 = 17;
/// The room nodes lie on; a view may look past its edges.
const BOARD: Size = Size::new(GRID * COLS as f32, GRID * ROWS as f32);
/// Where a node's picture lies in it, right of its inputs' names, and Out's own, a larger one.
const PICTURE: Rect = Rect::new(28.0, 34.0, 162.0, 108.0);
const PICTURE_OUT: Rect = Rect::new(14.0, 34.0, 450.0, 300.0);
const DIAL: f32 = 36.0;
/// What stands under a node's picture: its dial, or a line of text.
const FOOT_Y: f32 = PICTURE.max().y + 10.0;
/// The side of the square a port is caught in, larger than the dot it shows.
const PORT: f32 = 22.0;

const ZOOM: ZoomConfig = ZoomConfig::new(0.25..=3.0, 1.15);

#[derive(Debug, Default)]
pub(crate) struct Board {
    pub(crate) graph: Graph,
    selected: Option<NodeId>,
    /// Where the node under way was as its drag began.
    lifted: Vec2,
    /// The view's offset as a drag of the board began.
    panned: Vec2,
    loose: Option<Loose>,
    /// Where on the board its menu was asked for.
    asked_at: Vec2,
    /// The person has moved the view or the graph; until then the view shows the whole graph.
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
    Duplicate(NodeId),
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
    /// The board's menu is asked for here.
    AskMenu(Vec2),
}

pub(super) fn view_id() -> WidgetId {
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

/// A node's picture, in it.
const fn picture(kind: Kind) -> Rect {
    match kind {
        Kind::Out => PICTURE_OUT,
        _ => PICTURE,
    }
}

const fn size(kind: Kind) -> Size {
    let picture = picture(kind);
    let foot = match kind {
        Kind::Out => 14.0,
        Kind::Stack(_) => 32.0,
        _ => DIAL + 20.0,
    };
    Size::new(picture.max().x + 14.0, picture.max().y + foot)
}

fn output_at(node: &Node) -> Vec2 {
    let kind = node.step.kind;
    node.at + Vec2::new(size(kind).w, picture(kind).center().y)
}

fn input_at(node: &Node, slot: usize) -> Vec2 {
    /// Between two inputs.
    const APART: f32 = 27.0;
    let kind = node.step.kind;
    let from_middle = slot as f32 - 0.5 * (kind.inputs().len() - 1) as f32;
    node.at + Vec2::new(0.0, picture(kind).center().y + APART * from_middle)
}

/// The color a node and the wires from it share.
const fn hue(look: &Look, kind: Kind) -> RgbaF32 {
    match kind {
        Kind::Stack(Filter::Luminance) => look.ink_dim,
        Kind::Stack(Filter::Red) => look.swatch.red,
        Kind::Stack(Filter::Green) => look.swatch.lime,
        Kind::Stack(Filter::Blue) => look.swatch.teal,
        Kind::Combine => look.swatch.orange,
        Kind::Flatten | Kind::Denoise | Kind::Sharpen | Kind::Stretch => look.swatch.violet,
        Kind::Out => look.ink,
    }
}

impl Board {
    /// A step of the drag of the node `id`.
    fn carry(&mut self, id: NodeId, drag: Drag) {
        let Some(node) = self.graph.node_mut(id) else {
            return;
        };
        if drag.phase == DragPhase::Started {
            self.lifted = node.at;
        }
        let size = size(node.step.kind);
        let far = Vec2::new(BOARD.w - size.w, BOARD.h - size.h);
        node.at = (self.lifted + drag.travel).clamp(Vec2::ZERO, far);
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
            ProcessAction::Duplicate(id) => {
                self.settled = true;
                self.duplicate(id);
            }
            ProcessAction::Remove(id) => {
                self.settled = true;
                self.graph.remove(id);
                self.selected = None;
            }
            ProcessAction::Pick(id) => {
                self.settled = true;
                self.graph.raise(id);
                self.selected = Some(id);
            }
            ProcessAction::Carry(id, drag) => self.carry(id, drag),
            ProcessAction::Turn(id, knob) => {
                if let Some(node) = self.graph.node_mut(id) {
                    node.step.knob = knob;
                }
            }
            ProcessAction::Pull { end, corner, drag } => {
                self.settled = true;
                self.pull(end, corner, drag);
            }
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
            ProcessAction::AskMenu(at) => self.asked_at = at,
        }
    }

    fn duplicate(&mut self, id: NodeId) {
        let Some(node) = self.graph.node(id).cloned() else {
            return;
        };
        let Some(copy) = self.graph.add(node.step.kind, node.at + Vec2::splat(24.0)) else {
            return;
        };
        let twin = self.graph.node_mut(copy).expect("just added");
        // It reads what the first reads, which can close no ring.
        twin.step = Step {
            id: copy,
            ..node.step
        };
        self.selected = Some(copy);
    }

    /// The items that add a node at `at`, for the board's menu and the toolbar's.
    fn add_items(&self, ui: &mut Ui, at: Vec2) {
        let full = self.graph.nodes().len() == Graph::NODES_MAX;
        for kind in Kind::ADDABLE {
            MenuItem::new(kind.label())
                .id_salt(kind.label())
                .disabled(full)
                .show(ui)
                .on_click(ui, move |_| Action::Process(ProcessAction::Add(kind, at)));
        }
    }

    /// A menu under `button` that puts a node in the middle of what `viewport` shows.
    pub(super) fn add_menu(&self, ui: &mut Ui, button: &Response, viewport: Option<Size>) {
        Menu::below(button).show(ui, |ui| {
            let half = viewport.map_or(Vec2::ZERO, |size| 0.5 * Vec2::new(size.w, size.h));
            let typical = size(Kind::Combine);
            let middle = (Scroll::offset(ui, view_id()) + half) / Scroll::zoom(ui, view_id());
            self.add_items(ui, middle - 0.5 * Vec2::new(typical.w, typical.h));
        });
    }

    /// The offset and the zoom that show the whole graph in `viewport`, no larger than it is.
    fn framing(&self, viewport: Size) -> (Vec2, f32) {
        let nodes = self.graph.nodes().iter().map(|node| {
            let size = size(node.step.kind);
            Rect::new(node.at.x, node.at.y, size.w, size.h)
        });
        let all = nodes.reduce(Rect::union).expect("a graph keeps its Out");
        let all = all.inflated(36.0);
        let zoom = (viewport.w / all.size.w)
            .min(viewport.h / all.size.h)
            .clamp(ZOOM.min(), 1.0);
        let half = 0.5 * Vec2::new(viewport.w, viewport.h);
        (zoom * all.center() - half, zoom)
    }

    pub(super) fn show(&self, ui: &mut Ui, look: &Look, pictures: &Pictures, gathered: Gathered) {
        if let Some(id) = self.selected {
            for key in [Key::Delete, Key::Backspace] {
                ui.on_key(key, move |_| Action::Process(ProcessAction::Remove(id)));
            }
        }
        let viewport = ui.tracked_size(view_id());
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
                    let ui = canvas.ui();
                    grid(ui, look);
                    self.wires(ui, look);
                    for node in self.graph.nodes() {
                        let picture = pictures.of(Subject::Node(node.step.id));
                        self.node(canvas, look, node, picture, gathered);
                    }
                    self.loose_wire(canvas.ui(), look);
                })
                .response;
            Self::pan(ui, board);
            Menu::context(&board).show(ui, |ui| self.add_items(ui, self.asked_at));
        })
        .response
        .on_scroll(ui, |_| Action::Process(ProcessAction::Scroll));
    }

    /// A press of the board lets go of the selection, and a drag of it moves the view over it.
    fn pan(ui: &mut Ui, board: Response) {
        let (from, zoom) = (Scroll::offset(ui, view_id()), Scroll::zoom(ui, view_id()));
        board
            .on_press(ui, PointerButton::Left, |_| {
                Action::Process(ProcessAction::Deselect)
            })
            .on_press(ui, PointerButton::Right, |press| {
                Action::Process(ProcessAction::AskMenu(press.local))
            })
            .on_drag(ui, PointerButton::Left, move |drag| {
                Action::Process(ProcessAction::Pan { from, zoom, drag })
            });
    }

    fn wires(&self, ui: &mut Ui, look: &Look) {
        for node in self.graph.nodes() {
            for (slot, from) in node.step.inputs.iter().enumerate() {
                if let Some(from) = from.and_then(|from| self.graph.node(from)) {
                    wire(
                        ui,
                        output_at(from),
                        input_at(node, slot),
                        hue(look, from.step.kind),
                    );
                }
            }
        }
    }

    fn loose_wire(&self, ui: &mut Ui, look: &Look) {
        let Some(loose) = self.loose else { return };
        match loose.end {
            End::From(from) => {
                if let Some(from) = self.graph.node(from) {
                    wire(ui, output_at(from), loose.at, hue(look, from.step.kind));
                }
            }
            End::Into(input) => {
                if let Some(node) = self.graph.node(input.node) {
                    wire(ui, loose.at, input_at(node, input.slot), look.ink_dim);
                }
            }
        }
    }

    /// A node with its ports and its menu.
    fn node(
        &self,
        canvas: &mut CanvasScope<'_, Ui>,
        look: &Look,
        node: &Node,
        picture: Picture,
        gathered: Gathered,
    ) {
        let Step { id, kind, .. } = node.step;
        let picked = self.selected == Some(id);
        let edge = if picked { look.ink } else { look.border };
        let card = look.card.clone();
        let face = canvas.at(node.at, |ui| {
            Canvas::new()
                .id(node_id(id))
                .size(size(kind))
                .sense(Sense::DRAG)
                .chrome(card.with_border(Border::new(edge, M.stroke.fine)))
                .show(ui, |canvas| face(canvas, look, node, picture, gathered))
                .response
                .on_press(ui, PointerButton::Left, move |_| {
                    Action::Process(ProcessAction::Pick(id))
                })
                .on_drag(ui, PointerButton::Left, move |drag| {
                    Action::Process(ProcessAction::Carry(id, drag))
                })
        });
        let full = self.graph.nodes().len() == Graph::NODES_MAX;
        let kept = kind == Kind::Out;
        Menu::context(&face).show(canvas.ui(), |ui| {
            MenuItem::new("Duplicate")
                .disabled(full || kept)
                .show(ui)
                .on_click(ui, move |_| Action::Process(ProcessAction::Duplicate(id)));
            MenuSeparator::new().show(ui);
            MenuItem::new("Remove")
                .shortcut_hint(Shortcut::key(Key::Delete))
                .disabled(kept)
                .show(ui)
                .on_click(ui, move |_| Action::Process(ProcessAction::Remove(id)));
        });
        for slot in 0..kind.inputs().len() {
            let from = node.step.inputs[slot].and_then(|from| self.graph.node(from));
            let ink = from.map(|from| hue(look, from.step.kind));
            let input = Input { node: id, slot };
            port(canvas, look, End::Into(input), input_at(node, slot), ink);
        }
        if kind != Kind::Out {
            port(
                canvas,
                look,
                End::From(id),
                output_at(node),
                Some(hue(look, kind)),
            );
        }
    }
}

/// What stands in a node: its name, its picture, and its dial or the light it holds.
fn face(
    canvas: &mut CanvasScope<'_, Ui>,
    look: &Look,
    node: &Node,
    shown: Picture,
    gathered: Gathered,
) {
    let Step { id, kind, knob, .. } = node.step;
    let say = |ui: &mut Ui, text, x, y, style: TextStyle| {
        let text = Shape::text(text, style.font()).at_origin(Vec2::new(x, y));
        ui.add_shape(text, style.color);
    };
    let ui = canvas.ui();
    let title = ui.intern(kind.label());
    say(ui, title, 14.0, 8.0, look.text.strong);
    for (slot, name) in kind.inputs().iter().enumerate() {
        let y = input_at(node, slot).y - node.at.y - 8.0;
        let name = ui.intern(name);
        say(ui, name, 12.0, y, look.text.caption);
    }
    let area = picture(kind);
    if let Picture::Shown(handle) = shown {
        ui.add_shape(Shape::rect().at(area), ImagePaint::new(handle));
    } else {
        ui.add_shape(Shape::rect().at(area), Border::new(look.border, 1.0));
        let why = match (shown, kind) {
            (Picture::Nothing, Kind::Stack(_)) => "No frames yet",
            (Picture::Nothing, _) => "Nothing comes in",
            _ => "Working…",
        };
        let why = ui.intern(why);
        say(
            ui,
            why,
            area.min.x + 10.0,
            area.min.y + 8.0,
            look.text.caption,
        );
    }
    if let Kind::Stack(filter) = kind {
        let light = fmt!(ui, "{} min of light", gathered.seconds(filter) / 60);
        say(ui, light, PICTURE.min.x, FOOT_Y, look.text.caption);
    }
    if let Some(Knob { name, .. }) = kind.knob() {
        canvas.at(Vec2::new(PICTURE.min.x, FOOT_Y), |ui| {
            Dial::new(knob, DIAL)
                .id(node_id(id).with("dial"))
                .show(ui, look)
                .on_event(ui, move |knob| {
                    Action::Process(ProcessAction::Turn(id, knob))
                })
        });
        let ui = canvas.ui();
        let name = ui.intern(name);
        let x = PICTURE.min.x + DIAL + 10.0;
        say(ui, name, x, FOOT_Y + 2.0, look.text.caption);
        let value = fmt!(ui, "{:.0}%", 100.0 * knob);
        say(ui, value, x, FOOT_Y + 18.0, look.text.mono);
    }
}

fn grid(ui: &mut Ui, look: &Look) {
    let fine = Stroke::new(look.hairline.with_alpha(0.35 * look.hairline.a), 1.0);
    let lines = |count: u8| (0..=count).map(|line| GRID * f32::from(line));
    for x in lines(COLS) {
        ui.add_shape(Shape::line(Vec2::new(x, 0.0), Vec2::new(x, BOARD.h)), fine);
    }
    for y in lines(ROWS) {
        ui.add_shape(Shape::line(Vec2::new(0.0, y), Vec2::new(BOARD.w, y)), fine);
    }
}

/// A wire leaves its output to the right and comes to its input from the left.
fn wire(ui: &mut Ui, from: Vec2, to: Vec2, ink: RgbaF32) {
    let reach = Vec2::new((0.5 * (to.x - from.x).abs()).max(40.0), 0.0);
    let curve = CubicBezier {
        p0: from,
        p1: from + reach,
        p2: to - reach,
        p3: to,
    };
    let stroke = Stroke::new(ink, 2.5).with_cap(LineCap::Round);
    ui.add_shape(Shape::cubic_bezier(curve), stroke);
}

/// A dot on a node's edge, filled where a wire ends in it.
fn port(canvas: &mut CanvasScope<'_, Ui>, look: &Look, end: End, at: Vec2, ink: Option<RgbaF32>) {
    let id = match end {
        End::From(node) => output_id(node),
        End::Into(input) => input_id(input),
    };
    let corner = at - Vec2::splat(0.5 * PORT);
    let hot = canvas.ui().response_for(id).pointer_over;
    let width = if hot { 15.0 } else { 11.0 };
    canvas.at(corner, |ui| {
        Canvas::new()
            .id(id)
            .size(PORT)
            .sense(Sense::DRAG)
            .show(ui, |canvas| {
                let middle = Vec2::splat(0.5 * PORT);
                let round = Rect::from_center_size(middle, Size::new(width, width));
                let ui = canvas.ui();
                ui.add_shape(Shape::circle().at(round), ink.unwrap_or(look.ground));
                let edge = Stroke::new(ink.map_or(look.ink_dim, |_| look.ground), 2.0);
                ui.add_shape(Shape::circle().at(round), edge);
            })
            .response
            .on_drag(ui, PointerButton::Left, move |drag| {
                Action::Process(ProcessAction::Pull { end, corner, drag })
            })
    });
}

#[cfg(test)]
mod tests {
    use crate::action::Action;

    use palantir::glam::{UVec2, Vec2};
    use palantir::{AgentWindow, Harness, Key, PointerButton, WidgetId};

    use crate::first_light::FirstLight;
    use crate::process::board::{Input, Kind, Node, input_id, node_id, output_id};
    use crate::view::View;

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

    /// A node goes where it is dragged, at the view's zoom, and Delete takes it away with its wires.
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
        assert_eq!(node(&app, Kind::Stretch).step.inputs[0], None);
    }
}
