//! [`Print`]: a plate as a [`Recipe`] develops it, and the count of its tones.

use palantir::Image;

use crate::develop::recipe::{self, Recipe, Tables};
use crate::pictures::plate::{Plate, SIZE};

/// The steps a histogram counts tones in.
pub(crate) const TONES: usize = 64;

/// How many texels each channel holds of each tone.
pub(crate) type Tones = [[u32; TONES]; 3];

#[derive(Debug)]
pub(super) struct Print {
    pub(super) image: Image,
    pub(super) tones: Tones,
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

    use crate::develop::recipe::Recipe;
    use crate::pictures::plate::{Plate, TEXELS};
    use crate::pictures::print::{Print, TONES};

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
}
