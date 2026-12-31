//! [`Pictures`]: the pictures of the graph's nodes, on the GPU.

use palantir::{Assets, Image, ImageHandle};

use crate::process::graph::{Graph, NodeId};
use crate::process::lab::Made;

#[derive(Debug, Default)]
pub(super) struct Pictures(Vec<Shown>);

#[derive(Debug)]
struct Shown {
    id: NodeId,
    print: Option<Print>,
}

#[derive(Debug)]
struct Print {
    /// Kept, to write it again where a new device does not hold it.
    image: Image,
    handle: ImageHandle,
}

/// What stands in a node's frame.
#[derive(Clone, Debug)]
pub(super) enum Picture {
    /// Its first picture is still to come.
    Awaited,
    /// It has none, as nothing comes in.
    Nothing,
    Shown(ImageHandle),
}

impl Pictures {
    /// Take the new ones in, and let go of those whose node is gone.
    pub(super) fn follow(&mut self, assets: &mut Assets, new: Vec<Made>, graph: &Graph) {
        for Made { id, image } in new {
            let place = self.0.iter().position(|shown| shown.id == id);
            let place = place.unwrap_or_else(|| {
                self.0.push(Shown { id, print: None });
                self.0.len() - 1
            });
            let print = &mut self.0[place].print;
            // A node's pictures are of one size, so a new one takes the texture of the last.
            *print = image.map(|image| {
                let handle = if let Some(last) = print.take() {
                    assets
                        .update_image(&last.handle, &image)
                        .map(|()| last.handle)
                } else {
                    assets.load_image(&image)
                };
                let handle = handle.expect("a picture fits every supported GPU");
                Print { image, handle }
            });
        }
        self.0.retain(|shown| graph.node(shown.id).is_some());
        for print in self.0.iter().filter_map(|shown| shown.print.as_ref()) {
            if !print.handle.is_resident() {
                assets
                    .update_image(&print.handle, &print.image)
                    .expect("a picture fits every supported GPU");
            }
        }
    }

    pub(super) fn of(&self, id: NodeId) -> Picture {
        match self.0.iter().find(|shown| shown.id == id) {
            None => Picture::Awaited,
            Some(Shown { print: None, .. }) => Picture::Nothing,
            Some(Shown {
                print: Some(print), ..
            }) => Picture::Shown(print.handle.clone()),
        }
    }
}
