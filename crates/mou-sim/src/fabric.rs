//! Fabric presets: D72.
//!
//! [`FabricPreset`] is the key a document saves (`Document.fabric` in `mou-core`, M4-T22);
//! [`FabricPreset::fabric`] gives the numbers the solver runs it with and
//! [`FabricPreset::look`] how it is shaded (M4-T21).
//!
//! **None of these fabrics is measured.** They are starting values of the right order of
//! magnitude for each kind of cloth, so that the five fall differently in the ways a
//! dressmaker expects: silk hangs, denim stands off, jersey gives on the bias. Each number
//! says where it comes from: a typical range of the textile literature (the Kawabata
//! evaluation system, KES-F, measures per unit width: tensile stiffness, shear rigidity `G`
//! in gf/(cm·deg), bending rigidity `B` in gf·cm²/cm), read at its middle, or a ratio to
//! Tela. A real cloth needs its own numbers; until it is measured, the fabric is a preset.
//!
//! Units, those of [`Fabric`]: a stiffness per width in g/s² is mN/m, so 1 kN/m is `1e6`;
//! a shear rigidity `G` of 1 gf/(cm·deg) is `0.981 N/cm · 57.3/rad`, 56 N/m, `5.6e4`; a
//! bending rigidity `B` of 1 gf·cm²/cm is `9.81e-5 N·m`, `9.81e4` g·mm²/s².
//!
//! What the solver makes of them (`docs/plans/M4-note.md`, "Da T05" and "Da T21"): at the
//! substeps of the product the solver's own compliance is larger than that of calico along
//! the threads, so the stiff fabrics (Tela, Jeans, Seta, Lana) stretch alike along the warp;
//! the weight, the bending and the shear tell them apart, and Jersey is soft enough along
//! its threads to stretch for itself.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::cpu::Fabric;

/// One of the five fabrics a garment is made of (D72). Tela, the cloth of the fitting
/// toile, is the default.
///
/// Serialized as a lowercase Italian word without accents (`"tela"`, `"jeans"`, `"seta"`,
/// `"jersey"`, `"lana"`). **These names are permanent**: they are in the saved files, and
/// renaming one asks for a migration of the file schema.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS,
)]
#[serde(rename_all = "lowercase")]
pub enum FabricPreset {
    /// Calico, the cloth of the fitting toile.
    #[default]
    Tela,
    /// Denim.
    Jeans,
    /// Silk.
    Seta,
    /// Knit.
    Jersey,
    /// Wool.
    Lana,
}

impl FabricPreset {
    /// Every preset, in the order the UI shows them.
    pub const ALL: [Self; 5] = [
        Self::Tela,
        Self::Jeans,
        Self::Seta,
        Self::Jersey,
        Self::Lana,
    ];

    /// `true` for the default, [`FabricPreset::Tela`]: what a document leaves out of its file.
    /// By reference: the signature `skip_serializing_if` wants.
    pub fn is_default(&self) -> bool {
        *self == Self::Tela
    }

    /// The numbers the solver runs this fabric with. Not measured (see the module); Tela is
    /// [`Fabric::TELA`] to the bit, the cloth every golden falls in.
    #[must_use]
    pub const fn fabric(self) -> Fabric {
        match self {
            Self::Tela => Fabric::TELA,
            Self::Jeans => JEANS,
            Self::Seta => SETA,
            Self::Jersey => JERSEY,
            Self::Lana => LANA,
        }
    }

    /// How this fabric is shaded: the four numbers of the face side of `ClothStyle` in
    /// `mou-render` (the colours stay those of the calico).
    #[must_use]
    pub const fn look(self) -> Look {
        match self {
            Self::Tela => Look::TELA,
            // Denim: a twill of rough cotton, a little less highlight than calico.
            Self::Jeans => Look {
                sheen: 0.3,
                sheen_roughness: 0.7,
                gloss: 0.15,
                roughness: 0.8,
            },
            // Silk: smooth filaments, the brightest highlight and a tight sheen.
            Self::Seta => Look {
                sheen: 0.55,
                sheen_roughness: 0.35,
                gloss: 0.8,
                roughness: 0.3,
            },
            // Jersey: a matte knit, no highlight to speak of.
            Self::Jersey => Look {
                sheen: 0.25,
                sheen_roughness: 0.8,
                gloss: 0.05,
                roughness: 0.9,
            },
            // Wool: matte, the soft halo of a hairy surface at the silhouette.
            Self::Lana => Look {
                sheen: 0.5,
                sheen_roughness: 0.8,
                gloss: 0.02,
                roughness: 0.95,
            },
        }
    }
}

/// How a fabric catches the sun (`cloth.wgsl`, M4-T25): the four numbers of `ClothStyle` that
/// are not colours. Kept here, beside the numbers of the solver, so that a fabric is one row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Strength of the sheen, 0 for none, 1 for a velvet.
    pub sheen: f32,
    /// Roughness of the sheen, in `(0, 1]`: low gathers it at the silhouette.
    pub sheen_roughness: f32,
    /// Strength of the gloss, 0 for none, 1 for a satin.
    pub gloss: f32,
    /// Roughness of the gloss, in `(0, 1]`: low is a small, bright highlight.
    pub roughness: f32,
}

impl Look {
    /// Unbleached calico: `ClothStyle::TELA` of `mou-render`, which a test of `mou-core`
    /// holds equal to this.
    pub const TELA: Self = Self {
        sheen: 0.35,
        sheen_roughness: 0.6,
        gloss: 0.25,
        roughness: 0.7,
    };
}

/// Denim, a 3/1 cotton twill of about 11 oz/yd². Not measured.
const JEANS: Fabric = Fabric {
    // 11 oz/yd² (denim is sold at 10–14).
    density: 380.0,
    // Coarse, tightly woven yarns: 2.5 times calico along the warp, twice across.
    warp: 3.0e6,
    weft: 2.0e6,
    // KES G of denim 3–6 gf/(cm·deg): about 4, 2.2e5; four times calico.
    bias: 2.2e5,
    // KES B of denim 0.5–2 gf·cm²/cm: 1.6, ten times calico, a raw denim not yet washed. A
    // choice (D205) within that range: at its lower part, 0.8, the dress stood off as calico
    // does. Its bending length, (B/w)^⅓, comes to 1.6 times calico's, near 35 mm.
    bend: 1.6e5,
    // Cotton on skin is 0.3–0.6; a twill a little rougher than calico.
    friction: 0.5,
};

/// Silk, a crêpe de Chine of about 14 momme. Not measured.
const SETA: Fabric = Fabric {
    // 14 momme is 60 g/m²; crêpe de Chine is sold at 12–16 momme.
    density: 60.0,
    // Fine continuous filaments in a light weave: half of calico along each thread.
    warp: 6.0e5,
    weft: 5.0e5,
    // KES G of light silks 0.3–0.6 gf/(cm·deg): about 0.5, 2.8e4; a quarter of calico.
    bias: 2.8e4,
    // KES B of light silks 0.01–0.04 gf·cm²/cm: 0.025, 2.5e3, its middle. Tuned on the
    // drape test of Cusick (D202): 28%, between the published georgette and satin; at
    // 1.5e3 it was 22%. Its bending length comes to 0.73 times calico's, near 16 mm.
    bend: 2.5e3,
    // Smooth filaments: slippery on skin.
    friction: 0.25,
};

/// Jersey, a cotton single knit of about 180 g/m². Not measured.
const JERSEY: Fabric = Fabric {
    // Single jersey T-shirt knits are 140–200 g/m².
    density: 180.0,
    // A knit straightens its loops before it pulls its yarn: the stiffness under the small
    // loads of its own weight is a fraction of a woven's. Along the wales (warp) an eighth of
    // calico, across the courses (weft), where a knit gives most, a twentieth.
    warp: 1.5e5,
    weft: 5.0e4,
    // KES G of knits 0.2–0.5 gf/(cm·deg): about 0.25, 1.4e4; a seventh of calico.
    bias: 1.4e4,
    // KES B of single jersey 0.02–0.06 gf·cm²/cm: about 0.03, 3e3.
    bend: 3.0e3,
    // A knit clings: the loops catch on the skin.
    friction: 0.5,
};

/// Wool, a worsted suiting of about 260 g/m². Not measured.
const LANA: Fabric = Fabric {
    // Worsted suitings are 220–300 g/m².
    density: 260.0,
    // Wool fibres stretch more than cotton: two thirds of calico along the warp, 0.6 across.
    warp: 8.0e5,
    weft: 6.0e5,
    // KES G of worsted suitings 0.6–1.2 gf/(cm·deg): about 0.8, 4.5e4; half of calico.
    bias: 4.5e4,
    // KES B of worsted suitings 0.08–0.2 gf·cm²/cm; 2.3e4 is 0.23, a sixth above that range.
    // A choice (D202, D206), not a source: it puts the hem of a worn skirt and the drape of Cusick
    // between those of calico and of silk, which 1.3e4 did not (on the dress wool fell inside
    // silk). It was 2.7e4 while a crushed thread gave way whatever the bending
    // (`cpu::BUCKLE_MM2`): wool, whose threads are soft, was crushed where calico folded, and
    // needed more bending than it has to stand as far out. With 2.7e4 it now falls as calico
    // does (Cusick 45.9 against 48.6). Its bending length is just under 21 mm, calico's 22.
    bend: 2.3e4,
    // The scales and the hair of wool hold on skin more than cotton does.
    friction: 0.55,
};

#[cfg(test)]
mod tests {
    use super::*;

    /// Tela is the calico every golden falls in, to the bit; every preset is a cloth the
    /// solver can run (positive, finite) and its look is within the ranges of `ClothStyle`.
    #[test]
    fn tela_is_the_calico_and_every_preset_is_a_cloth() {
        let bits =
            |f: Fabric| [f.density, f.warp, f.weft, f.bias, f.bend, f.friction].map(f32::to_bits);
        assert_eq!(bits(FabricPreset::Tela.fabric()), bits(Fabric::TELA));
        assert_eq!(FabricPreset::Tela.look(), Look::TELA);
        for preset in FabricPreset::ALL {
            let f = preset.fabric();
            for x in [f.density, f.warp, f.weft, f.bias, f.bend] {
                assert!(x.is_finite() && x > 0.0, "{preset:?}: {f:?}");
            }
            assert!((0.0..1.0).contains(&f.friction), "{preset:?}: {f:?}");
            let l = preset.look();
            for x in [l.sheen, l.gloss] {
                assert!((0.0..=1.0).contains(&x), "{preset:?}: {l:?}");
            }
            for x in [l.sheen_roughness, l.roughness] {
                assert!(x > 0.0 && x <= 1.0, "{preset:?}: {l:?}");
            }
        }
        // The shine of D72's table: silk the glossiest, wool and jersey matte.
        let gloss = |p: FabricPreset| p.look().gloss;
        assert!(
            FabricPreset::ALL
                .iter()
                .all(|&p| gloss(p) <= gloss(FabricPreset::Seta))
        );
        assert!(gloss(FabricPreset::Lana) < gloss(FabricPreset::Jeans));
        assert!(gloss(FabricPreset::Jersey) < gloss(FabricPreset::Jeans));
        assert!(gloss(FabricPreset::Jeans) < gloss(FabricPreset::Tela));
    }

    /// The names in the files: permanent (D72).
    #[test]
    fn the_names_are_permanent() {
        let names: Vec<String> = FabricPreset::ALL
            .iter()
            .map(|p| serde_json::to_string(p).expect("serializes"))
            .collect();
        assert_eq!(
            names,
            [
                r#""tela""#,
                r#""jeans""#,
                r#""seta""#,
                r#""jersey""#,
                r#""lana""#
            ]
        );
        for (preset, name) in FabricPreset::ALL.iter().zip(&names) {
            assert_eq!(
                serde_json::from_str::<FabricPreset>(name).ok(),
                Some(*preset)
            );
        }
        assert_eq!(FabricPreset::default(), FabricPreset::Tela);
        assert!(FabricPreset::Tela.is_default() && !FabricPreset::Seta.is_default());
        for bad in [r#""Tela""#, r#""cotone""#, "0", "null", r#""""#] {
            assert!(serde_json::from_str::<FabricPreset>(bad).is_err(), "{bad}");
        }
    }
}
