//! [`Print`]: the picture as a [`Recipe`] develops it, on the GPU, and the count of its tones.

use palantir::{Assets, Image, ImageHandle};

use crate::develop::recipe::{self, RawTexel, Recipe, Tables};
use crate::process::plate::SIZE;

/// The steps a histogram counts tones in.
pub(super) const TONES: usize = 64;

/// The developed picture. It is worked out again when its recipe or its raw light changes.
#[derive(Debug)]
pub(super) struct Print {
    tables: Tables,
    /// What it shows; `None` once its raw light is another.
    recipe: Option<Recipe>,
    image: Image,
    handle: ImageHandle,
    /// How many texels each channel holds of each tone.
    tones: [[u32; TONES]; 3],
}

impl Print {
    /// A blank one, for [`Self::follow`] to develop.
    pub(super) fn new(assets: &mut Assets) -> Self {
        let image = Image::blank(SIZE);
        let handle = assets
            .load_image(&image)
            .expect("the picture fits every supported GPU");
        Self {
            tables: Tables::new(),
            recipe: None,
            image,
            handle,
            tones: [[0; TONES]; 3],
        }
    }

    /// The raw light it was developed from is another now.
    pub(super) const fn spoil(&mut self) {
        self.recipe = None;
    }

    /// Develop `raw` by `recipe`, and write it again where a new device does not hold it.
    pub(super) fn follow(&mut self, assets: &mut Assets, raw: &[RawTexel], recipe: &Recipe) {
        if self.recipe.as_ref() != Some(recipe) {
            self.recipe = Some(*recipe);
            self.develop(raw, recipe);
        } else if self.handle.is_resident() {
            return;
        }
        assets
            .update_image(&self.handle, &self.image)
            .expect("the picture fits every supported GPU");
    }

    pub(super) const fn handle(&self) -> &ImageHandle {
        &self.handle
    }

    pub(super) const fn tones(&self) -> &[[u32; TONES]; 3] {
        &self.tones
    }

    fn develop(&mut self, raw: &[RawTexel], recipe: &Recipe) {
        self.tables.set(recipe);
        self.tones = [[0; TONES]; 3];
        for (texel, &raw) in self.image.texels_mut().iter_mut().zip(raw) {
            let shown = recipe::bytes(self.tables.print(raw));
            *texel = shown;
            for (tones, byte) in self.tones.iter_mut().zip([shown.r, shown.g, shown.b]) {
                tones[usize::from(byte) * TONES / 256] += 1;
            }
        }
    }
}

/// What the tests of the view read of a print.
#[cfg(test)]
mod test_internals {
    use palantir::Image;

    use crate::develop::print::Print;

    impl Print {
        pub(crate) const fn image(&self) -> &Image {
            &self.image
        }
    }
}

#[cfg(test)]
mod tests {
    use palantir::glam::{UVec2, Vec3};
    use palantir::{Harness, SrgbaU8};

    use crate::develop::print::{Print, TONES};
    use crate::develop::recipe::{RawTexel, Recipe};
    use crate::process::plate::SIZE;

    /// A gray of a quarter over half of the picture and black over the rest, as it is and two stops
    /// up. Encoded, a quarter is `1.055 · 0.25^(1/2.4) − 0.055 = 0.5371`, the byte 137 and the tone
    /// `137 · 64 / 256 = 34`; two stops up it is white. A plate's change alone develops nothing until
    /// the print is spoiled.
    #[test]
    fn a_print_follows_its_recipe_and_its_light() {
        const HALF: usize = (SIZE.x * SIZE.y / 2) as usize;
        let h = Harness::builder(UVec2::new(8, 8)).mono().build();
        let mut assets = h.assets();
        let mut print = Print::new(&mut assets);
        let light = |light: f32| {
            let mut raw = vec![RawTexel::of(Vec3::splat(light)); HALF];
            raw.resize(2 * HALF, RawTexel::of(Vec3::ZERO));
            raw
        };
        let counts = |tone: usize| {
            let mut counts = [0; TONES];
            counts[0] = HALF as u32;
            counts[tone] += HALF as u32;
            [counts; 3]
        };
        let as_it_is = Recipe::default();
        print.follow(&mut assets, &light(0.25), &as_it_is);
        assert_eq!(print.image.texels()[0], SrgbaU8::rgb(137, 137, 137));
        assert_eq!(*print.tones(), counts(34));
        print.follow(&mut assets, &light(0.0), &as_it_is);
        assert_eq!(*print.tones(), counts(34));
        let brighter = Recipe {
            exposure: 2.0,
            ..as_it_is
        };
        print.follow(&mut assets, &light(0.25), &brighter);
        assert_eq!(*print.tones(), counts(63));
        print.spoil();
        print.follow(&mut assets, &light(0.0), &brighter);
        assert_eq!(*print.tones(), counts(0));
    }
}
