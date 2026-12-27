//! [`Print`]: the picture as a [`Recipe`] develops it, on the GPU, and the count of its tones.

use palantir::{Assets, Image, ImageHandle};

use crate::samples::develop::recipe::{self, RawTexel, Recipe, Tables};
use crate::samples::develop::scene;

/// The steps a histogram counts tones in.
pub(super) const TONES: usize = 64;

/// The developed picture. It is worked out again when its recipe changes.
#[derive(Debug)]
pub(super) struct Print {
    raw: Vec<RawTexel>,
    tables: Tables,
    recipe: Recipe,
    image: Image,
    handle: ImageHandle,
    /// How many texels each channel holds of each tone.
    tones: [[u32; TONES]; 3],
}

impl Print {
    pub(super) fn new(assets: &mut Assets, recipe: &Recipe) -> Self {
        let image = Image::blank(scene::SIZE);
        let handle = assets
            .load_image(&image)
            .expect("a showcase image fits every supported GPU");
        let mut print = Self {
            raw: scene::raw().into_iter().map(RawTexel::of).collect(),
            tables: Tables::new(),
            recipe: *recipe,
            image,
            handle,
            tones: [[0; TONES]; 3],
        };
        print.develop();
        print.upload(assets);
        print
    }

    /// Develop it by `recipe`, and write it again where a new device does not hold it.
    pub(super) fn follow(&mut self, assets: &mut Assets, recipe: &Recipe) {
        if self.recipe != *recipe {
            self.recipe = *recipe;
            self.develop();
            self.upload(assets);
        } else if !self.handle.is_resident() {
            self.upload(assets);
        }
    }

    pub(super) const fn handle(&self) -> &ImageHandle {
        &self.handle
    }

    pub(super) const fn tones(&self) -> &[[u32; TONES]; 3] {
        &self.tones
    }

    fn develop(&mut self) {
        self.tables.set(&self.recipe);
        self.tones = [[0; TONES]; 3];
        for (texel, &raw) in self.image.texels_mut().iter_mut().zip(&self.raw) {
            let shown = recipe::bytes(self.tables.print(raw));
            *texel = shown;
            for (tones, byte) in self.tones.iter_mut().zip([shown.r, shown.g, shown.b]) {
                tones[usize::from(byte) * TONES / 256] += 1;
            }
        }
    }

    fn upload(&self, assets: &mut Assets) {
        assets
            .update_image(&self.handle, &self.image)
            .expect("a showcase image fits every supported GPU");
    }
}

#[cfg(test)]
mod tests {
    use palantir::Harness;
    use palantir::glam::UVec2;

    use crate::samples::develop::print::Print;
    use crate::samples::develop::recipe::Recipe;
    use crate::samples::develop::scene::SIZE;

    /// Each channel counts every texel once, and more light moves the count up.
    #[test]
    fn the_tones_count_every_texel() {
        let h = Harness::builder(UVec2::new(8, 8)).mono().build();
        let mut assets = h.assets();
        let mut print = Print::new(&mut assets, &Recipe::default());
        let middle = |print: &Print| {
            print.tones().map(|tones| {
                assert_eq!(tones.iter().sum::<u32>(), SIZE.x * SIZE.y);
                let sum: u64 = (0..).zip(tones).map(|(tone, n)| tone * u64::from(n)).sum();
                sum / u64::from(SIZE.x * SIZE.y)
            })
        };
        let before = middle(&print);
        let brighter = Recipe {
            exposure: 1.5,
            ..Recipe::default()
        };
        print.follow(&mut assets, &brighter);
        let after = middle(&print);
        assert!(
            before.iter().zip(after).all(|(&b, a)| b < a),
            "{before:?} {after:?}"
        );
    }
}
