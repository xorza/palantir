//! Process: the steps from the night's frames to one picture, wired by hand, each with what it makes.

pub(crate) mod board;
mod dial;
mod graph;
pub(crate) mod lab;
mod pictures;
pub(crate) mod plate;
mod processor;
mod sky;

use palantir::{
    Assets, Button, ClipMode, Configure, ImageHandle, Panel, Scroll, SizeSpec, Text, UiCommands,
    VAlign, Waker, fmt,
};

use crate::action::{Action, Ui};
use crate::look::{Look, M};
use crate::night::Gathered;
use crate::process::board::{Board, ProcessAction};
use crate::process::lab::{Finished, Order, Results};
use crate::process::pictures::{Picture, Pictures};
use crate::process::processor::Processor;

/// The graph, and what comes of it.
#[derive(Debug, Default)]
pub(crate) struct Process {
    board: Board,
    /// Started by the first [order](Self::ask).
    processor: Option<Processor>,
    /// The last order, which the pictures follow.
    asked: Option<Order>,
    pictures: Pictures,
    finished: Finished,
}

impl Process {
    pub(crate) fn update(&mut self, action: ProcessAction, commands: &mut UiCommands) {
        self.board.update(action, commands);
    }

    /// Ask for the graph's pictures of the light in `gathered`, unless they are asked for already.
    /// The view shows the last ones until these come.
    pub(crate) fn ask(&mut self, gathered: Gathered, waker: impl FnOnce() -> Waker) {
        let steps = || self.board.graph.nodes().iter().map(|node| node.step);
        let stands = self.asked.as_ref().is_some_and(|asked| {
            asked.gathered == gathered && asked.steps.iter().copied().eq(steps())
        });
        if stands {
            return;
        }
        let order = Order {
            steps: steps().collect(),
            gathered,
        };
        self.asked = Some(order.clone());
        self.processor
            .get_or_insert_with(|| Processor::start(waker()))
            .ask(order);
    }

    /// Take in what the thread has made.
    pub(crate) fn follow(&mut self, assets: &mut Assets) {
        if let Some(processor) = &mut self.processor {
            let Results { pictures, finished } = processor.take();
            self.pictures.follow(assets, pictures, &self.board.graph);
            if let Some(finished) = finished {
                self.finished = finished;
            }
        }
    }

    /// What the graph's last picture is made of.
    pub(crate) const fn finished(&self) -> &Finished {
        &self.finished
    }

    /// The graph's last picture, of [`SIZE`](plate::SIZE), once there is one.
    pub(crate) fn picture(&self) -> Option<ImageHandle> {
        match self.pictures.of(self.board.graph.out().step.id) {
            Picture::Shown(handle) => Some(handle),
            Picture::Awaited | Picture::Nothing => None,
        }
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.processor.as_ref().is_some_and(Processor::is_busy)
    }
}

pub(crate) fn show(ui: &mut Ui, process: &Process, gathered: Gathered) {
    let look = ui.theme_part::<Look>();
    toolbar(ui, &look, &process.board);
    Panel::zstack()
        .size(SizeSpec::FILL)
        .chrome(look.card.clone())
        .clip(ClipMode::Rounded)
        .show(ui, |ui| {
            process.board.show(ui, &look, &process.pictures, gathered);
        });
}

fn toolbar(ui: &mut Ui, look: &Look, board: &Board) {
    Panel::hstack()
        .size(SizeSpec::FILL_W)
        .gap(M.space.sm)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            let viewport = ui.tracked_size(board::view_id());
            let add = Button::new().label("Add step ▾").show(ui);
            board.add_menu(ui, &add, viewport);
            Button::new()
                .label("Show all")
                .show(ui)
                .on_click(ui, |_| Action::Process(ProcessAction::ShowAll));
            let zoom = 100.0 * Scroll::zoom(ui, board::view_id());
            let zoom = fmt!(ui, "{zoom:.0}%");
            Text::new(zoom)
                .style(&look.text.mono.with_color(look.ink_dim))
                .show(ui);
        });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use palantir::Harness;
    use palantir::glam::{UVec2, Vec2};

    use crate::first_light::FirstLight;
    use crate::night::NightAction;
    use crate::process::graph::{Graph, Input, Kind, NodeId};
    use crate::process::pictures::Picture;
    use crate::settings::config::Filter;
    use crate::view::View;

    /// Whether the node of `kind` shows a picture, once it is known.
    fn shows(app: &FirstLight, kind: Kind) -> bool {
        let process = app.process();
        let nodes = process.board.graph.nodes();
        let node = nodes.iter().find(|node| node.step.kind == kind).unwrap();
        match process.pictures.of(node.step.id) {
            Picture::Shown(_) => true,
            Picture::Nothing => false,
            Picture::Awaited => panic!("{kind:?} is not worked out"),
        }
    }

    /// The pictures follow the night: at 01:30 no green frame is taken, at dawn some are, and at
    /// nightfall there is no picture at all. The thread starts with the first view that shows one, and
    /// a node that moves gives it no work.
    #[test]
    fn the_pictures_follow_the_night() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut app = FirstLight::open(View::Settings, h.assets());
        app.rest(&mut h);
        assert!(app.process().processor.is_none());
        h.click(View::Process.label());
        h.frame_app(&mut app);
        assert!(app.is_busy());
        app.rest(&mut h);
        let green = Kind::Stack(Filter::Green);
        assert_eq!(
            [green, Kind::Out].map(|kind| shows(&app, kind)),
            [false, true]
        );

        for (hour, shown) in [(8.0, [true, true]), (0.0, [false, false])] {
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
            let graph = &mut app.process_mut().board.graph;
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
