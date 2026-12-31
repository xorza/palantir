//! Process: the steps from the night's frames to one picture, wired by hand, each with what it makes.

pub(crate) mod board;
mod dial;
pub(crate) mod graph;

use palantir::{Button, ClipMode, Configure, Panel, Scroll, SizeSpec, Text, VAlign, fmt};

use crate::action::{Action, Ui};
use crate::look::{Look, M};
use crate::night::Gathered;
use crate::pictures::Pictures;
use crate::process::board::{Board, ProcessAction};

pub(crate) fn show(ui: &mut Ui, board: &Board, pictures: &Pictures, gathered: Gathered) {
    let look = ui.theme_part::<Look>();
    toolbar(ui, &look, board);
    Panel::zstack()
        .size(SizeSpec::FILL)
        .chrome(look.card.clone())
        .clip(ClipMode::Rounded)
        .show(ui, |ui| board.show(ui, &look, pictures, gathered));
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
    use crate::pictures::{Picture, Subject};
    use crate::process::graph::{Graph, Input, Kind, NodeId};
    use crate::settings::config::Filter;
    use crate::view::View;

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
    /// luminance, by its first at 910 s, and at nightfall there is no picture at all. The thread starts with the first view that shows one, and
    /// a node that moves gives it no work.
    #[test]
    fn the_pictures_follow_the_night() {
        let mut h = Harness::builder(UVec2::new(1440, 900))
            .mono()
            .actions()
            .build();
        let mut app = FirstLight::open(View::Settings, h.assets());
        app.rest(&mut h);
        assert!(!app.pictures().has_worker());
        h.click(View::Process.label());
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
