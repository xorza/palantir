//! An image the showcase makes in code, kept with the function that makes it, so a device that
//! holds none of its texels gets them again from that function rather than from a CPU copy.

use palantir::{Assets, Image, ImageHandle, ImageState};

/// A registered image and the function that makes its texels.
#[derive(Clone, Debug)]
pub(crate) struct MadeImage {
    handle: ImageHandle,
    make: fn() -> Image,
}

impl MadeImage {
    pub(crate) fn new(assets: &mut Assets, make: fn() -> Image) -> Self {
        let handle = assets
            .load_image(&make())
            .expect("a showcase image fits every supported GPU");
        Self { handle, make }
    }

    pub(crate) const fn handle(&self) -> &ImageHandle {
        &self.handle
    }

    /// Write the texels again when the device attached now does not hold them.
    pub(crate) fn refill(&self, assets: &mut Assets) {
        if self.handle.state() == ImageState::Lost {
            assets
                .update_image(&self.handle, &(self.make)())
                .expect("a showcase image fits every supported GPU");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::app::Ui;
    use palantir::glam::UVec2;
    use palantir::internals::headless_test_gpu;
    use palantir::{Harness, HarnessDepth, Image, ImagePaint, ImageState, Shape};

    use crate::made_image::MadeImage;

    fn two_texels() -> Image {
        Image::from_srgba8(
            UVec2::new(2, 1),
            [[255, 0, 0, 255], [0, 0, 255, 255]].concat(),
        )
        .unwrap()
    }

    /// A new device holds none of the image, and a [`MadeImage::refill`] writes its texels again from
    /// the function that made them: the next frame paints as it did on the old device.
    #[test]
    fn a_new_device_gets_the_texels_again_from_the_function() {
        let gpu = headless_test_gpu();
        let mut h = Harness::builder(UVec2::new(8, 4))
            .depth(HarnessDepth::gpu(gpu.handles()))
            .actions()
            .build();
        let mut assets = h.assets();
        let made = MadeImage::new(&mut assets, two_texels);
        let mut record = |ui: &mut Ui| {
            ui.add_shape(Shape::rect(), ImagePaint::new(made.handle().clone()));
        };
        h.frame(&mut record);
        let before = h.read_back();
        let image = made.handle().clone();
        assert_eq!(image.state(), ImageState::Ready);

        h.recover(gpu.handles());
        assert_eq!(
            image.state(),
            ImageState::Lost,
            "a new device holds none of it"
        );
        made.refill(&mut assets);
        assert_eq!(image.state(), ImageState::Ready, "written again");
        h.frame(&mut record);
        assert!(h.read_back() == before, "it paints as on the old device");
    }
}
