//! A container hands over handlers of the same types whatever its body, as each type has a store of
//! its own that lives as long as the window.

use glam::UVec2;

use crate::host::harness::Harness;
use crate::primitives::identity::widget_id::WidgetId;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::expander::Expander;
use crate::widgets::menu_bar::MenuBar;
use crate::widgets::modal::Modal;
use crate::widgets::popup::Popup;
use crate::widgets::radio_group::RadioGroup;
use crate::widgets::scroll::Scroll;
use crate::widgets::splitter::Splitter;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::tabs::tabbed_view::TabbedView;

#[derive(Clone, Copy, Debug)]
enum Container {
    Expander,
    MenuBar,
    Modal,
    Popup,
    RadioGroup,
    Scroll,
    Splitter,
    /// With a `TabStrip` in it.
    TabbedView,
}

impl Container {
    const ALL: [Self; 8] = [
        Self::Expander,
        Self::MenuBar,
        Self::Modal,
        Self::Popup,
        Self::RadioGroup,
        Self::Scroll,
        Self::Splitter,
        Self::TabbedView,
    ];

    /// Record it with a body of a type of its own for each `B`, as each closure is one in the
    /// generic fn it is written in.
    fn show<B: Default>(self, ui: &mut Ui, id: WidgetId) {
        match self {
            Self::Expander => {
                Expander::new("a").id(id).show(ui, |_| B::default());
            }
            Self::MenuBar => {
                MenuBar::new().id(id).show(ui, |menus| {
                    menus.menu("a", |_| B::default());
                });
            }
            Self::Modal => {
                Modal::new().id(id).show(ui, |_| B::default());
            }
            Self::Popup => {
                Popup::new().id(id).show(ui, |_| B::default());
            }
            Self::RadioGroup => {
                RadioGroup::new(&0).id(id).show(ui, |ui, options| {
                    options.option(0).show(ui);
                    B::default();
                });
            }
            Self::Scroll => {
                Scroll::both().id(id).show(ui, |_| B::default());
            }
            Self::Splitter => {
                Splitter::row(SplitSize::HALF).id(id).show(ui, |_, _| {
                    B::default();
                });
            }
            Self::TabbedView => {
                TabbedView::new(0, &["a", "b"], |name| name)
                    .id(id)
                    .show(ui, |_, _| B::default());
            }
        }
    }
}

#[test]
fn a_container_s_handlers_are_of_the_same_types_for_each_body() {
    for container in Container::ALL {
        let mut passes = Vec::new();
        Harness::new(UVec2::new(400, 300)).frame(|ui| {
            container.show::<u8>(ui, WidgetId::from_hash("first"));
            let first = ui.handler_types();
            container.show::<u16>(ui, WidgetId::from_hash("second"));
            passes.push((first, ui.handler_types()));
        });
        // The first pass of a new window: a later one finds the stores of both.
        let (first, both) = passes[0];
        assert_ne!(first, 0, "{container:?}");
        assert_eq!(both, first, "{container:?}");
    }
}
