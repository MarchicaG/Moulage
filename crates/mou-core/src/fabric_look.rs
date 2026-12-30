//! How each fabric preset (D72) is drawn: the one place where a preset becomes a
//! [`ClothStyle`] (M7, "tessuti").
//!
//! The shine comes from `mou_sim::fabric::Look`, beside the numbers of the solver; the colours,
//! the weave and how the garment is sewn are here. The colours keep clear of [`crate::pieces::PIECE_PALETTE`], which
//! tints the marked pieces, and of the grey of the body. They are those a dressmaker expects
//! of each cloth, not a choice of the document.

use mou_render::{BandStyle, ClothStyle, TrimStyle, Weave, ZipStyle};
use mou_sim::fabric::FabricPreset;

/// How the garment is shaded in `preset`. Tela is [`ClothStyle::TELA`].
pub(crate) fn cloth_style(preset: FabricPreset) -> ClothStyle {
    let look = preset.look();
    let shine = ClothStyle {
        sheen: look.sheen,
        sheen_roughness: look.sheen_roughness,
        gloss: look.gloss,
        roughness: look.roughness,
        trim: trim_style(preset),
        zip: zip_style(preset),
        band: band_style(preset),
        ..ClothStyle::TELA
    };
    match preset {
        FabricPreset::Tela => shine,
        // Indigo warp over a white weft.
        FabricPreset::Jeans => ClothStyle {
            face: [0.022, 0.045, 0.125, 1.0],
            back: [0.019, 0.037, 0.098, 1.0],
            fuzz: 0.05,
            weave: Weave::Twill,
            thread_mm: 1.3,
            relief: 0.4,
            mottle: 0.28,
            // The seams and the hem stand out light from afar (D205, by eye).
            wear: 0.45,
            yarn: [0.42, 0.50, 0.62, 0.17],
            ..shine
        },
        // Wine satin: the highlight runs along the folds.
        FabricPreset::Seta => ClothStyle {
            face: [0.34, 0.035, 0.075, 1.0],
            back: [0.27, 0.030, 0.060, 1.0],
            // Much wider than the preset's: a satin glows, a vinyl shines. A choice, by eye
            // (D205): at 0.52 the streaks on the folds were still those of a vinyl, at 0.68 the
            // silk was gone.
            gloss: 0.9,
            roughness: 0.6,
            anisotropy: 0.75,
            fuzz: 0.0,
            weave: Weave::Satin,
            thread_mm: 0.7,
            relief: 0.1,
            mottle: 0.06,
            yarn: [0.0; 4],
            ..shine
        },
        // Heathered sage knit.
        FabricPreset::Jersey => ClothStyle {
            face: [0.22, 0.33, 0.29, 1.0],
            back: [0.18, 0.27, 0.24, 1.0],
            fuzz: 0.4,
            weave: Weave::Knit,
            thread_mm: 2.6,
            relief: 0.5,
            mottle: 0.15,
            yarn: [0.55, 0.62, 0.58, 0.25],
            ..shine
        },
        // Grey flannel, a herringbone with light flecks.
        FabricPreset::Lana => ClothStyle {
            face: [0.105, 0.098, 0.098, 1.0],
            back: [0.085, 0.080, 0.080, 1.0],
            fuzz: 0.8,
            weave: Weave::Herringbone,
            thread_mm: 2.2,
            relief: 0.3,
            mottle: 0.22,
            yarn: [0.42, 0.39, 0.36, 0.3],
            ..shine
        },
    }
}

/// How the seams, the hems and the other finished edges look in `preset`.
fn trim_style(preset: FabricPreset) -> TrimStyle {
    match preset {
        FabricPreset::Tela => TrimStyle::TELA,
        // Felled seams, and stitches meant to be seen: thick ochre thread.
        FabricPreset::Jeans => TrimStyle {
            seam_mm: 1.1,
            seam_depth: 0.8,
            seam_shade: 0.55,
            seam_stitch_mm: 3.5,
            hem_mm: 14.0,
            edge_mm: 7.0,
            fold: 0.7,
            stitch_mm: 3.6,
            thread_mm: 0.85,
            thread: [0.60, 0.27, 0.055, 0.95],
            pucker: 0.55,
        },
        // A rolled edge and a hem sewn by hand: next to nothing to see.
        FabricPreset::Seta => TrimStyle {
            seam_mm: 0.6,
            seam_depth: 0.35,
            seam_shade: 0.35,
            seam_stitch_mm: 0.0,
            hem_mm: 8.0,
            edge_mm: 4.0,
            fold: 0.2,
            stitch_mm: 2.0,
            thread_mm: 0.3,
            thread: [0.30, 0.03, 0.065, 0.3],
            pucker: 0.25,
        },
        // The machine for knits, tone on tone.
        FabricPreset::Jersey => TrimStyle {
            seam_mm: 1.0,
            seam_depth: 0.55,
            seam_shade: 0.4,
            seam_stitch_mm: 0.0,
            hem_mm: 18.0,
            edge_mm: 9.0,
            fold: 0.4,
            stitch_mm: 2.6,
            thread_mm: 0.55,
            thread: [0.30, 0.43, 0.38, 0.8],
            pucker: 0.2,
        },
        // Pressed seams, a deep hem, the thread sunk in the nap.
        FabricPreset::Lana => TrimStyle {
            seam_mm: 1.3,
            seam_depth: 0.5,
            seam_shade: 0.4,
            seam_stitch_mm: 0.0,
            hem_mm: 30.0,
            edge_mm: 7.0,
            fold: 0.5,
            stitch_mm: 3.2,
            thread_mm: 0.5,
            thread: [0.060, 0.055, 0.055, 0.5],
            pucker: 0.15,
        },
    }
}

/// The zip a dressmaker would put in `preset`: brass on jeans, one that does not show in silk,
/// a coil of the colour of the cloth in the others.
fn zip_style(preset: FabricPreset) -> ZipStyle {
    match preset {
        FabricPreset::Tela => ZipStyle::TELA,
        FabricPreset::Jeans => ZipStyle {
            half_mm: 2.4,
            pitch_mm: 2.1,
            metal: 1.0,
            stitch_mm: 7.0,
            teeth: [0.78, 0.55, 0.24],
            tape: [0.012, 0.018, 0.040],
            slider: [0.70, 0.47, 0.19],
            slider_size: 1.0,
        },
        // The two edges meet over the teeth: a line, and a small pull at the top.
        FabricPreset::Seta => ZipStyle {
            half_mm: 0.0,
            pitch_mm: 1.0,
            metal: 0.0,
            stitch_mm: 0.0,
            teeth: [0.27, 0.030, 0.060],
            tape: [0.20, 0.022, 0.045],
            slider: [0.36, 0.045, 0.085],
            slider_size: 0.5,
        },
        FabricPreset::Jersey => ZipStyle {
            half_mm: 1.6,
            pitch_mm: 1.3,
            metal: 0.0,
            stitch_mm: 6.0,
            teeth: [0.19, 0.29, 0.25],
            tape: [0.12, 0.19, 0.165],
            slider: [0.24, 0.35, 0.31],
            slider_size: 0.7,
        },
        FabricPreset::Lana => ZipStyle {
            half_mm: 1.6,
            pitch_mm: 1.4,
            metal: 0.0,
            stitch_mm: 7.0,
            teeth: [0.085, 0.080, 0.080],
            tape: [0.045, 0.042, 0.042],
            slider: [0.17, 0.16, 0.16],
            slider_size: 0.75,
        },
    }
}

/// The waistband of `preset`: as thick as its two layers and what stiffens them; a tack button
/// on jeans, one covered in its satin on silk, plain ones on the others.
fn band_style(preset: FabricPreset) -> BandStyle {
    let (thick_mm, button_mm) = match preset {
        FabricPreset::Tela => return BandStyle::TELA,
        FabricPreset::Jeans => (2.8, 17.0),
        FabricPreset::Seta => (1.2, 10.0),
        FabricPreset::Jersey => (2.0, 14.0),
        FabricPreset::Lana => (2.6, 16.0),
    };
    BandStyle {
        thick_mm,
        button_mm,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pieces::PIECE_PALETTE;
    use crate::theme::CLOTH_TINT_HOVER;

    /// Perceived distance is judged on the square root of the linear channels.
    fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
        let d = [0, 1, 2].map(|i| (a[i].sqrt() - b[i].sqrt()).powi(2));
        (d[0] + d[1] + d[2]).sqrt()
    }

    fn rgb(c: [f32; 4]) -> [f32; 3] {
        [c[0], c[1], c[2]]
    }

    #[test]
    fn the_fabrics_are_apart_and_their_back_is_a_little_darker() {
        for (i, a) in FabricPreset::ALL.into_iter().enumerate() {
            let style = cloth_style(a);
            for k in 0..3 {
                let ratio = style.back[k] / style.face[k];
                assert!((0.7..1.0).contains(&ratio), "{a:?} channel {k}: {ratio}");
            }
            for b in &FabricPreset::ALL[..i] {
                let d = distance(rgb(style.face), rgb(cloth_style(*b).face));
                assert!(d > 0.2, "{a:?} and {b:?}: {d}");
            }
        }
    }

    /// The piece under the pointer is told from the fabric whatever its colour.
    #[test]
    fn a_mark_shows_on_every_fabric() {
        for fabric in FabricPreset::ALL {
            let face = rgb(cloth_style(fabric).face);
            for id in 0..PIECE_PALETTE.len() {
                #[allow(clippy::cast_possible_truncation)] // ten colours
                let mark = crate::pieces::PieceId(id as u32).color_linear();
                let tinted = [0, 1, 2].map(|k| face[k] + (mark[k] - face[k]) * CLOTH_TINT_HOVER);
                let d = distance(face, tinted);
                assert!(d > 0.08, "{fabric:?}, colour {id}: {d}");
            }
        }
    }
}
