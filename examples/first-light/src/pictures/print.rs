//! [`Print`]: a plate as a [`Recipe`] develops it, and the count of its tones.

use palantir::Image;
use palantir::glam::UVec2;

use crate::pictures::plate::{Plate, SIZE};
use crate::recipe::{self, Recipe, Tables};

/// The steps a histogram counts tones in.
pub(crate) const TONES: usize = 64;

/// How many texels each channel holds of each tone.
pub(crate) type Tones = [[u32; TONES]; 3];

#[derive(Debug)]
pub(super) struct Print {
    pub(super) image: Image,
    pub(super) tones: Tones,
}

/// A preset's picture, small as it is shown.
pub(super) fn thumbnail(plate: &Plate, recipe: &Recipe) -> Image {
    /// How many texels of a plate in a row it takes one of.
    const EACH: u32 = 8;
    let tables = Tables::of(recipe);
    let mut image = Image::blank(SIZE / EACH);
    image.fill_with(|at| {
        let UVec2 { x, y } = at * EACH;
        recipe::bytes(tables.print(plate.color((y * SIZE.x + x) as usize)))
    });
    image
}

impl Print {
    pub(super) fn of(plate: &Plate, recipe: &Recipe) -> Self {
        let tables = Tables::of(recipe);
        let mut image = Image::blank(SIZE);
        let mut tones = [[0; TONES]; 3];
        for (texel, light) in image.texels_mut().iter_mut().zip(plate.colors()) {
            let shown = recipe::bytes(tables.print(light));
            *texel = shown;
            for (tones, byte) in tones.iter_mut().zip([shown.r, shown.g, shown.b]) {
                tones[usize::from(byte) * TONES / 256] += 1;
            }
        }
        Self { image, tones }
    }
}

#[cfg(test)]
mod tests {
    use palantir::SrgbaU8;

    use crate::pictures::plate::{Plate, SIZE, TEXELS};
    use crate::pictures::print::{Print, TONES, thumbnail};
    use crate::recipe::Recipe;

    /// A gray of a quarter over half of the picture and black over the rest, as it is and two stops
    /// up. Encoded, a quarter is `1.055 · 0.25^(1/2.4) − 0.055 = 0.5371`, the byte 137 and the tone
    /// `137 · 64 / 256 = 34`; two stops up it is white, the last tone.
    #[test]
    fn a_print_follows_its_recipe() {
        const HALF: usize = TEXELS / 2;
        let mut light = vec![0.25; HALF];
        light.resize(TEXELS, 0.0);
        let plate = Plate::mono(light);
        for (exposure, byte, tone) in [(0.0, 137, 34), (2.0, 255, 63)] {
            let recipe = Recipe {
                exposure,
                ..Recipe::default()
            };
            let print = Print::of(&plate, &recipe);
            assert_eq!(print.image.texels()[0], SrgbaU8::rgb(byte, byte, byte));
            assert_eq!(print.image.texels()[HALF], SrgbaU8::rgb(0, 0, 0));
            let mut counts = [0; TONES];
            counts[0] = HALF as u32;
            counts[tone] = HALF as u32;
            assert_eq!(print.tones, [counts; 3]);
        }
    }

    /// A thumbnail is the print of every eighth texel each way.
    #[test]
    fn a_thumbnail_is_a_small_print() {
        let light = (0..TEXELS).map(|idx| idx as f32 / TEXELS as f32);
        let plate = Plate::mono(light.collect());
        let recipe = Recipe {
            contrast: 0.5,
            ..Recipe::default()
        };
        let print = Print::of(&plate, &recipe).image;
        let small = thumbnail(&plate, &recipe);
        assert_eq!(small.size(), SIZE / 8);
        for (idx, texel) in small.texels().iter().enumerate() {
            let (col, row) = (idx % 150, idx / 150);
            assert_eq!(*texel, print.texels()[8 * (row * 1200 + col)]);
        }
    }
}
