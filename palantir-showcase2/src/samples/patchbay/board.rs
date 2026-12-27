//! [`Board`]: the patch as a person sees and moves it.

use palantir::glam::Vec2;
use palantir::{
    BarMode, Border, Configure, CubicBezier, Drag, DragPhase, Key, LineCap, LineJoin, Menu,
    MenuItem, MenuSeparator, Panel, PointerButton, Rect, Response, RgbaF32, Scroll, Sense, Shape,
    Shortcut, Size, SizeSpec, Sizing, Stroke, TextStyle, WidgetId, ZoomConfig, fmt,
};

use crate::action::{Action, Ui};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::samples::patchbay::Patchbay;
use crate::samples::patchbay::dial::Dial;
use crate::samples::patchbay::patch::{Input, Kind, Node, NodeId, Patch, SAMPLES};

/// Between two lines of the board's grid.
const GRID: f32 = 100.0;
const COLS: u8 = 26;
const ROWS: u8 = 17;
/// The room nodes lie on; a view may look past its edges.
const BOARD: Size = Size::new(GRID * COLS as f32, GRID * ROWS as f32);
const NODE_W: f32 = 188.0;
/// Where a node's signal is drawn in it, right of its inputs' names.
const TRACE: Rect = Rect::new(54.0, 32.0, 122.0, 50.0);
const DIAL: f32 = 36.0;
const DIAL_AT: Vec2 = Vec2::new(12.0, 92.0);
/// The side of the square a port is caught in, larger than the dot it shows.
const PORT: f32 = 22.0;

const ZOOM: ZoomConfig = ZoomConfig::new(0.25..=3.0, 1.15);

#[derive(Debug, Default)]
pub(super) struct Board {
    pub(super) patch: Patch,
    /// Every node's signal this frame, in the patch's order; kept, so a frame allocates none.
    signals: Vec<f32>,
    line: Vec<Vec2>,
    selected: Option<NodeId>,
    /// Where the node under way was as its drag began.
    lifted: Vec2,
    /// The view's offset as a drag of the board began.
    panned: Vec2,
    loose: Option<Loose>,
    /// Where on the board its menu was asked for.
    asked_at: Vec2,
    /// The person has moved the view or the patch; until then the view shows the whole patch.
    pub(super) settled: bool,
}

/// A wire that hangs on the pointer.
#[derive(Clone, Copy, Debug)]
struct Loose {
    end: End,
    at: Vec2,
}

/// The end of a loose wire that holds still.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum End {
    From(NodeId),
    Into(Input),
}

/// What a menu asks of the patch.
#[derive(Clone, Copy, Debug)]
enum Ask {
    /// A node of the kind, at this place on the board.
    Add(Kind, Vec2),
    Duplicate(NodeId),
    Remove(NodeId),
}

fn change(change: impl FnOnce(&mut Board) + 'static) -> Action {
    Action::page(|page: &mut Patchbay| change(&mut page.board))
}

fn ask(ask: Ask) -> Action {
    change(move |board| board.ask(ask))
}

pub(super) fn view_id() -> WidgetId {
    WidgetId::from_hash("showcase::patchbay::view")
}

fn board_id() -> WidgetId {
    WidgetId::from_hash("showcase::patchbay::board")
}

fn node_id(node: NodeId) -> WidgetId {
    WidgetId::from_hash(("showcase::patchbay::node", node))
}

fn output_id(node: NodeId) -> WidgetId {
    WidgetId::from_hash(("showcase::patchbay::output", node))
}

fn input_id(input: Input) -> WidgetId {
    WidgetId::from_hash(("showcase::patchbay::input", input))
}

const fn height(kind: Kind) -> f32 {
    match kind {
        // Its knob is the monitor's.
        Kind::Out => 94.0,
        Kind::Wave | Kind::Noise | Kind::Mix | Kind::Fold => 140.0,
    }
}

fn output_at(node: &Node) -> Vec2 {
    node.at + Vec2::new(NODE_W, TRACE.center().y)
}

fn input_at(node: &Node, slot: usize) -> Vec2 {
    let first = if node.kind.inputs().len() == 1 {
        TRACE.center().y
    } else {
        TRACE.min.y + 12.0
    };
    node.at + Vec2::new(0.0, first + 26.0 * slot as f32)
}

/// The color a node and the wires from it share.
const fn hue(k: Kit, kind: Kind) -> RgbaF32 {
    match kind {
        Kind::Wave => k.swatch.teal,
        Kind::Noise => k.swatch.orange,
        Kind::Mix => k.swatch.lime,
        Kind::Fold => k.swatch.violet,
        Kind::Out => k.t.ink,
    }
}

impl Board {
    /// Out's signal of the last [`Self::show`].
    pub(super) fn out(&self) -> &[f32] {
        let nodes = self.patch.nodes();
        let idx = nodes.iter().position(|node| node.kind == Kind::Out);
        let idx = idx.expect("a patch keeps its Out");
        self.signals
            .get(idx * SAMPLES..(idx + 1) * SAMPLES)
            .unwrap_or_default()
    }

    /// A step of the drag of the node `id`.
    fn carry(&mut self, id: NodeId, drag: Drag) {
        let Some(node) = self.patch.node_mut(id) else {
            return;
        };
        if drag.phase == DragPhase::Started {
            self.lifted = node.at;
        }
        let far = Vec2::new(BOARD.w - NODE_W, BOARD.h - height(node.kind));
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
                    End::Into(input) => self.patch.disconnect(input).map_or(port, End::From),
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
        for node in self.patch.nodes() {
            match end {
                End::Into(input) if over == output_id(node.id) || over == node_id(node.id) => {
                    found = Some((node.id, input));
                }
                End::From(from) => {
                    let slots = 0..node.kind.inputs().len();
                    let port = slots.clone().find(|&slot| {
                        over == input_id(Input {
                            node: node.id,
                            slot,
                        })
                    });
                    let free = || {
                        let on_face = over == node_id(node.id);
                        let free = slots.clone().find(|&slot| node.inputs[slot].is_none());
                        free.filter(|_| on_face)
                    };
                    if let Some(slot) = port.or_else(free) {
                        found = Some((
                            from,
                            Input {
                                node: node.id,
                                slot,
                            },
                        ));
                    }
                }
                End::Into(_) => {}
            }
        }
        if let Some((from, input)) = found {
            self.patch.connect(from, input);
        }
    }

    fn ask(&mut self, ask: Ask) {
        self.settled = true;
        match ask {
            Ask::Add(kind, at) => self.selected = self.patch.add(kind, at),
            Ask::Duplicate(id) => {
                let Some(node) = self.patch.node(id).cloned() else {
                    return;
                };
                let Some(copy) = self.patch.add(node.kind, node.at + Vec2::splat(24.0)) else {
                    return;
                };
                let twin = self.patch.node_mut(copy).expect("just added");
                // It reads what the first reads, which can close no ring.
                (twin.knob, twin.inputs) = (node.knob, node.inputs);
                self.selected = Some(copy);
            }
            Ask::Remove(id) => {
                self.patch.remove(id);
                self.selected = None;
            }
        }
    }

    /// The items that add a node at `at`, for the board's menu and the toolbar's.
    fn add_items(&self, ui: &mut Ui, at: Vec2) {
        let full = self.patch.nodes().len() == Patch::NODES_MAX;
        for kind in Kind::ADDABLE {
            MenuItem::new(kind.label())
                .id_salt(kind.label())
                .disabled(full)
                .show(ui)
                .on_click(ui, move |_| ask(Ask::Add(kind, at)));
        }
    }

    /// A menu under `button` that puts a node in the middle of what `viewport` shows.
    pub(super) fn add_menu(&self, ui: &mut Ui, button: &Response, viewport: Option<Size>) {
        Menu::below(button).show(ui, |ui| {
            let half = viewport.map_or(Vec2::ZERO, |size| 0.5 * Vec2::new(size.w, size.h));
            let middle = (Scroll::offset(ui, view_id()) + half) / Scroll::zoom(ui, view_id());
            self.add_items(ui, middle - 0.5 * Vec2::new(NODE_W, height(Kind::Wave)));
        });
    }

    /// The offset and the zoom that show the whole patch in `viewport`, no larger than it is.
    fn framing(&self, viewport: Size) -> (Vec2, f32) {
        let nodes = self.patch.nodes().iter().map(|node| {
            let size = Size::new(NODE_W, height(node.kind));
            Rect::new(node.at.x, node.at.y, size.w, size.h)
        });
        let all = nodes.reduce(Rect::union).expect("a patch keeps its Out");
        let all = all.inflated(36.0);
        let zoom = (viewport.w / all.size.w)
            .min(viewport.h / all.size.h)
            .clamp(ZOOM.min(), 1.0);
        let half = 0.5 * Vec2::new(viewport.w, viewport.h);
        (zoom * all.center() - half, zoom)
    }

    pub(super) fn show(&mut self, ui: &mut Ui, k: Kit) {
        self.patch.signals(&mut self.signals);
        if let Some(id) = self.selected {
            for key in [Key::Delete, Key::Backspace] {
                ui.on_key(key, move |_| ask(Ask::Remove(id)));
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
            let board = Panel::canvas()
                .id(board_id())
                .size((Sizing::fixed(BOARD.w), Sizing::fixed(BOARD.h)))
                .sense(Sense::DRAG)
                .show(ui, |ui| {
                    grid(ui, k);
                    self.wires(ui, k);
                    for idx in 0..self.patch.nodes().len() {
                        self.node(ui, k, idx);
                    }
                    self.loose_wire(ui, k);
                })
                .response;
            Self::pan(ui, board);
            Menu::context(&board).show(ui, |ui| self.add_items(ui, self.asked_at));
        })
        .response
        .on_scroll(ui, |_| change(|board| board.settled = true));
    }

    /// A press of the board lets go of the selection, and a drag of it moves the view over it.
    fn pan(ui: &mut Ui, board: Response) {
        let (from, zoom) = (Scroll::offset(ui, view_id()), Scroll::zoom(ui, view_id()));
        board
            .on_press(ui, PointerButton::Left, |_| {
                change(|board| board.selected = None)
            })
            .on_press(ui, PointerButton::Right, |press| {
                change(move |board| board.asked_at = press.local)
            })
            .on_drag(ui, PointerButton::Left, move |drag| {
                Action::asking(move |app, commands| {
                    let board = &mut app.pages.state::<Patchbay>().board;
                    if drag.phase == DragPhase::Started {
                        board.panned = from;
                        board.settled = true;
                    }
                    Scroll::set_offset(commands, view_id(), board.panned - zoom * drag.travel);
                })
            });
    }

    fn wires(&self, ui: &mut Ui, k: Kit) {
        for node in self.patch.nodes() {
            for (slot, from) in node.inputs.iter().enumerate() {
                if let Some(from) = from.and_then(|from| self.patch.node(from)) {
                    wire(ui, output_at(from), input_at(node, slot), hue(k, from.kind));
                }
            }
        }
    }

    fn loose_wire(&self, ui: &mut Ui, k: Kit) {
        let Some(loose) = self.loose else { return };
        match loose.end {
            End::From(from) => {
                if let Some(from) = self.patch.node(from) {
                    wire(ui, output_at(from), loose.at, hue(k, from.kind));
                }
            }
            End::Into(input) => {
                if let Some(node) = self.patch.node(input.node) {
                    wire(ui, loose.at, input_at(node, input.slot), k.t.ink_dim);
                }
            }
        }
    }

    /// The node at `idx` with its ports and its menu.
    fn node(&mut self, ui: &mut Ui, k: Kit, idx: usize) {
        let Self {
            patch,
            signals,
            line,
            selected,
            ..
        } = self;
        let node = patch.nodes()[idx].clone();
        let Node { id, kind, .. } = node;
        let picked = *selected == Some(id);
        let edge = if picked { k.t.ink } else { k.t.border };
        let card = k.t.card().with_fill(k.t.ground);
        let face = Panel::canvas()
            .id(node_id(id))
            .at(node.at)
            .size((Sizing::fixed(NODE_W), Sizing::fixed(height(kind))))
            .sense(Sense::DRAG)
            .chrome(card.with_border(Border::new(edge, M.stroke.fine)))
            .show(ui, |ui| {
                let say = |ui: &mut Ui, text, x, y, style: TextStyle| {
                    let text = Shape::text(text, style.font()).at_origin(Vec2::new(x, y));
                    ui.add_shape(text, style.color);
                };
                let title = ui.intern(kind.label());
                say(ui, title, 12.0, 8.0, k.t.strong());
                for (slot, name) in kind.inputs().iter().enumerate() {
                    let y = input_at(&node, slot).y - node.at.y - 8.0;
                    let name = ui.intern(name);
                    say(ui, name, 12.0, y, k.t.caption());
                }
                let samples = &signals[idx * SAMPLES..][..SAMPLES];
                trace(ui, line, samples, TRACE, Stroke::new(hue(k, kind), 1.5));
                if kind != Kind::Out {
                    Dial::new(node.knob, DIAL)
                        .id(node_id(id).with("dial"))
                        .at(DIAL_AT)
                        .show(ui, k)
                        .on_event(ui, move |&knob| {
                            change(move |board| {
                                if let Some(node) = board.patch.node_mut(id) {
                                    node.knob = knob;
                                }
                            })
                        });
                    let percent = 100.0 * node.knob;
                    let name = ui.intern(kind.knob());
                    let x = DIAL_AT.x + DIAL + 10.0;
                    say(ui, name, x, DIAL_AT.y + 2.0, k.t.caption());
                    let value = fmt!(ui, "{percent:.0}%");
                    say(ui, value, x, DIAL_AT.y + 18.0, k.t.mono(k.t.ink));
                }
            })
            .response
            .on_press(ui, PointerButton::Left, move |_| {
                change(move |board| {
                    board.patch.raise(id);
                    board.selected = Some(id);
                    board.settled = true;
                })
            })
            .on_drag(ui, PointerButton::Left, move |drag| {
                change(move |board| board.carry(id, drag))
            });
        let full = patch.nodes().len() == Patch::NODES_MAX;
        let kept = kind == Kind::Out;
        Menu::context(&face).show(ui, |ui| {
            MenuItem::new("Duplicate")
                .disabled(full || kept)
                .show(ui)
                .on_click(ui, move |_| ask(Ask::Duplicate(id)));
            MenuSeparator::new().show(ui);
            MenuItem::new("Remove")
                .shortcut_hint(Shortcut::key(Key::Delete))
                .disabled(kept)
                .show(ui)
                .on_click(ui, move |_| ask(Ask::Remove(id)));
        });
        for slot in 0..kind.inputs().len() {
            let from = node.inputs[slot].and_then(|from| self.patch.node(from));
            let ink = from.map(|from| hue(k, from.kind));
            let input = Input { node: id, slot };
            port(ui, k, End::Into(input), input_at(&node, slot), ink);
        }
        if kind != Kind::Out {
            port(ui, k, End::From(id), output_at(&node), Some(hue(k, kind)));
        }
    }
}

fn grid(ui: &mut Ui, k: Kit) {
    let fine = Stroke::new(k.t.hairline.with_alpha(0.35 * k.t.hairline.a), 1.0);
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
fn port(ui: &mut Ui, k: Kit, end: End, at: Vec2, ink: Option<RgbaF32>) {
    let id = match end {
        End::From(node) => output_id(node),
        End::Into(input) => input_id(input),
    };
    let corner = at - Vec2::splat(0.5 * PORT);
    let hot = ui.response_for(id).pointer_over;
    let width = if hot { 15.0 } else { 11.0 };
    Panel::canvas()
        .id(id)
        .at(corner)
        .size(PORT)
        .sense(Sense::DRAG)
        .show(ui, |ui| {
            let middle = Vec2::splat(0.5 * PORT);
            let round = Rect::from_center_size(middle, Size::new(width, width));
            ui.add_shape(Shape::circle().at(round), ink.unwrap_or(k.t.ground));
            let edge = Stroke::new(ink.map_or(k.t.ink_dim, |_| k.t.ground), 2.0);
            ui.add_shape(Shape::circle().at(round), edge);
        })
        .response
        .on_drag(ui, PointerButton::Left, move |drag| {
            change(move |board| {
                board.settled = true;
                board.pull(end, corner, drag);
            })
        });
}

/// `samples` of −1 to 1 as a line across `area`.
pub(super) fn trace(
    ui: &mut Ui,
    line: &mut Vec<Vec2>,
    samples: &[f32],
    area: Rect,
    stroke: Stroke,
) {
    if samples.len() < 2 {
        return;
    }
    let step = area.size.w / (samples.len() - 1) as f32;
    let half = 0.5 * area.size.h;
    line.clear();
    line.extend(
        samples
            .iter()
            .enumerate()
            .map(|(idx, value)| area.min + Vec2::new(step * idx as f32, half * (1.0 - value))),
    );
    ui.add_shape(Shape::polyline(line), stroke.with_join(LineJoin::Round));
}

#[cfg(test)]
mod tests {
    use crate::action::Action;

    use palantir::glam::{UVec2, Vec2};
    use palantir::{AgentWindow, Harness, Key, PointerButton, WidgetId};

    use crate::page::Page;
    use crate::samples::patchbay::Patchbay;
    use crate::samples::patchbay::board::{Input, Kind, Node, input_id, node_id, output_id};
    use crate::shell::Shell;

    fn opened() -> (Harness<Action>, Shell) {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Patchbay, h.assets());
        h.session(&mut shell).settle().unwrap();
        (h, shell)
    }

    /// The first node of `kind`, as the patch has it now.
    fn node(shell: &mut Shell, kind: Kind) -> Node {
        let nodes = shell.app.pages.state::<Patchbay>().board.patch.nodes();
        nodes.iter().find(|node| node.kind == kind).unwrap().clone()
    }

    fn center(h: &Harness<Action>, id: WidgetId) -> Vec2 {
        h.ui().response_for(id).rect.unwrap().center()
    }

    fn drag(h: &mut Harness<Action>, shell: &mut Shell, from: Vec2, to: Vec2) {
        h.press(from, PointerButton::Left);
        h.frame_app(shell);
        for at in [from.midpoint(to), to] {
            h.hover(at);
            h.frame_app(shell);
        }
        h.release(PointerButton::Left);
        h.session(shell).settle().unwrap();
    }

    /// A wire pulled off an input and let go over nothing is gone; pulled from the output again to
    /// the input, or from the input back to the output, it is there again.
    #[test]
    fn a_wire_is_pulled_off_and_on() {
        let (mut h, mut shell) = opened();
        let (mix, fold) = (
            node(&mut shell, Kind::Mix).id,
            node(&mut shell, Kind::Fold).id,
        );
        let input = input_id(Input {
            node: fold,
            slot: 0,
        });
        let (from, to) = (center(&h, output_id(mix)), center(&h, input));
        let nowhere = Vec2::new(to.x, center(&h, node_id(fold)).y + 160.0);
        for (start, end, read) in [
            (to, nowhere, None),
            (from, to, Some(mix)),
            (to, nowhere, None),
            (to, from, Some(mix)),
            (to, nowhere, None),
            (
                from,
                center(&h, node_id(fold)) - Vec2::new(0.0, 50.0),
                Some(mix),
            ),
        ] {
            drag(&mut h, &mut shell, start, end);
            let reads = node(&mut shell, Kind::Fold).inputs[0];
            assert_eq!(reads, read, "{start} to {end}");
        }
    }

    /// A node goes where it is dragged, at the view's zoom, and Delete takes it away with its wires.
    #[test]
    fn a_node_moves_and_goes() {
        let (mut h, mut shell) = opened();
        let before = node(&mut shell, Kind::Mix);
        let title = h.ui().response_for(node_id(before.id));
        let at = title.rect.unwrap().min + Vec2::new(60.0, 12.0);
        let zoom = title.transform.scale();
        drag(&mut h, &mut shell, at, at + Vec2::new(20.0, -30.0));
        let moved = node(&mut shell, Kind::Mix).at - before.at;
        assert!(
            (moved - Vec2::new(20.0, -30.0) / zoom).length() < 0.01,
            "{moved}"
        );
        h.key(Key::Delete);
        h.session(&mut shell).settle().unwrap();
        assert_eq!(node(&mut shell, Kind::Fold).inputs[0], None);
    }
}
