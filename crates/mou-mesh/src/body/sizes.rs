//! The Italian women's sizes 38 to 54.
//!
//! **Provisional.** There is no single Italian size table: every pattern
//! house has its own. The bust of sizes 40 to 54 is the one of Marfy; the
//! rest follows a rule of ours (docs/plans/M1.md, task T17): waist = bust −
//! 200, hips = bust + 60, underbust = bust − 120 up to size 46 and − 130
//! beyond, shoulders + 10 per size; size 38 continues the series downwards.
//! The table is to be confirmed or replaced by the user.
//!
//! A size sets five of the eight measurements. Stature, arm length and rise
//! do not change with the size: they stay as the user set them, or at
//! [`DEFAULT_HEIGHT_MM`], [`DEFAULT_ARM_LENGTH_MM`] and [`DEFAULT_RISE_MM`].

use super::refs::MeasureKey;

/// The measurements a size sets, mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SizeRow {
    /// The Italian size: 38, 40, … 54.
    pub size: u32,
    pub bust_mm: f64,
    pub underbust_mm: f64,
    pub waist_mm: f64,
    pub hips_mm: f64,
    pub shoulders_mm: f64,
}

/// The size table, in increasing order of size. Provisional: see the
/// [module docs](self).
pub const SIZES_IT: [SizeRow; 9] = [
    row(38, 800.0, 680.0, 600.0, 860.0, 370.0),
    row(40, 840.0, 720.0, 640.0, 900.0, 380.0),
    row(42, 880.0, 760.0, 680.0, 940.0, 390.0),
    row(44, 920.0, 800.0, 720.0, 980.0, 400.0),
    row(46, 960.0, 840.0, 760.0, 1020.0, 410.0),
    row(48, 1020.0, 890.0, 820.0, 1080.0, 420.0),
    row(50, 1060.0, 930.0, 860.0, 1120.0, 430.0),
    row(52, 1100.0, 970.0, 900.0, 1160.0, 440.0),
    row(54, 1140.0, 1010.0, 940.0, 1200.0, 450.0),
];

const fn row(
    size: u32,
    bust: f64,
    underbust: f64,
    waist: f64,
    hips: f64,
    shoulders: f64,
) -> SizeRow {
    SizeRow {
        size,
        bust_mm: bust,
        underbust_mm: underbust,
        waist_mm: waist,
        hips_mm: hips,
        shoulders_mm: shoulders,
    }
}

/// The size a new document starts from.
pub const DEFAULT_SIZE: u32 = 42;

/// Stature, arm length and rise a new document starts from, mm: the ones of
/// the neutral body (1589.8, 461.2 and 291.6 mm) rounded to 5 mm, so that
/// the default body keeps the proportions the base mesh was drawn with.
pub const DEFAULT_HEIGHT_MM: f64 = 1590.0;
pub const DEFAULT_ARM_LENGTH_MM: f64 = 460.0;
pub const DEFAULT_RISE_MM: f64 = 290.0;

impl SizeRow {
    /// The row of `size`, if the table has it.
    pub fn of(size: u32) -> Option<&'static Self> {
        SIZES_IT.iter().find(|row| row.size == size)
    }

    /// Sets in `measurements_mm` (indexed by [`MeasureKey::index`]) the five
    /// measurements of the size; stature, arm length and rise stay.
    pub fn apply(&self, measurements_mm: &mut [f64; MeasureKey::COUNT]) {
        for (key, value) in self.entries() {
            measurements_mm[key.index()] = value;
        }
    }

    /// The five measurements of the size, with their keys.
    pub fn entries(&self) -> [(MeasureKey, f64); 5] {
        [
            (MeasureKey::Bust, self.bust_mm),
            (MeasureKey::Underbust, self.underbust_mm),
            (MeasureKey::Waist, self.waist_mm),
            (MeasureKey::Hips, self.hips_mm),
            (MeasureKey::Shoulders, self.shoulders_mm),
        ]
    }

    /// All eight measurements of a body of this size with the default
    /// stature, arm length and rise, indexed by [`MeasureKey::index`].
    pub fn measurements(&self) -> [f64; MeasureKey::COUNT] {
        let mut out = [0.0; MeasureKey::COUNT];
        out[MeasureKey::Height.index()] = DEFAULT_HEIGHT_MM;
        out[MeasureKey::ArmLength.index()] = DEFAULT_ARM_LENGTH_MM;
        out[MeasureKey::Rise.index()] = DEFAULT_RISE_MM;
        self.apply(&mut out);
        out
    }

    /// The size whose five measurements are exactly the ones in
    /// `measurements_mm`, if any: what the size selector shows.
    pub fn matching(measurements_mm: &[f64; MeasureKey::COUNT]) -> Option<&'static Self> {
        SIZES_IT.iter().find(|row| {
            row.entries()
                .iter()
                // Exact on purpose: the values come from this table.
                .all(|(key, value)| measurements_mm[key.index()].to_bits() == value.to_bits())
        })
    }
}
