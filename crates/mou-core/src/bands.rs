//! What finishes a border of the garment: a waistband (M8-T14), "a straight band on this line,
//! 40 mm high", a facing (M8, `docs/plans/M8-paramontura.md`), "a facing 60 mm wide", a shirt
//! collar on a neckline or a cuff on the end of a sleeve (M10, `docs/plans/M10-colletto.md`), an
//! elastic at a waist or in the hem of a sleeve or a leg (M11, `docs/plans/M11-elastico.md`).
//!
//! Everything the document knows of them is here: height or width, checks, order and JSON. [`Edges`](crate::Edges) only holds a [`Bands`] and forwards to it, as it does with the
//! closures (D162: the format is not final yet).
//!
//! A band belongs to a **line**, one of the user. Which border runs along it, whether that
//! border closes round the body and how long it is are derived (`scene::bands`) and never
//! checked here. So a line can have more than one: which one holds is said there too.

use mou_pattern::band::{BAND_HEIGHT_MAX_MM, BAND_HEIGHT_MIN_MM};
use serde::{Deserialize, Serialize};

use crate::edit::EditError;
use crate::lines::CurveId;

/// Step of the height of a band set by a command, mm. A height read from a file is kept as it
/// is.
pub const BAND_STEP_MM: f64 = 5.0;

/// `mm` at the nearest multiple of [`BAND_STEP_MM`]: the limits of the height are multiples
/// too, so a valid height stays valid; one that is not stays refused by [`validate_band`]. For
/// the commands: [`Document::apply`](crate::Document::apply) takes any valid height, or an
/// undo could not give back one read from a file.
#[must_use]
pub fn stepped_band(mm: f64) -> f64 {
    if validate_band(mm).is_ok() {
        (mm / BAND_STEP_MM).round() * BAND_STEP_MM
    } else {
        mm
    }
}

/// The same for the height of a cuff, whose limits are multiples of the step too.
#[must_use]
pub fn stepped_cuff(mm: f64) -> f64 {
    if validate_cuff(mm).is_ok() {
        (mm / BAND_STEP_MM).round() * BAND_STEP_MM
    } else {
        mm
    }
}

/// The same for the width of an elastic, whose limits are multiples of the step too.
#[must_use]
pub fn stepped_elastic(mm: f64) -> f64 {
    if validate_elastic(mm).is_ok() {
        (mm / BAND_STEP_MM).round() * BAND_STEP_MM
    } else {
        mm
    }
}

fn within(mm: f64, least: f64, most: f64) -> Result<(), EditError> {
    if !mm.is_finite() {
        Err(EditError::NotFinite)
    } else if (least..=most).contains(&mm) {
        Ok(())
    } else {
        Err(EditError::OutOfRange)
    }
}

/// Checks the height of a band, folded: finite and in
/// [`BAND_HEIGHT_MIN_MM`]..=[`BAND_HEIGHT_MAX_MM`].
///
/// # Errors
/// [`EditError::NotFinite`], or [`EditError::OutOfRange`].
pub fn validate_band(mm: f64) -> Result<(), EditError> {
    within(mm, BAND_HEIGHT_MIN_MM, BAND_HEIGHT_MAX_MM)
}

/// The limits of the width of a facing, mm.
pub const FACING_WIDTH_MIN_MM: f64 = 30.0;
pub const FACING_WIDTH_MAX_MM: f64 = 80.0;
/// The width the UI asks for: it has no control of it.
pub const FACING_DEFAULT_MM: f64 = 60.0;

/// Checks the width of a facing: finite and in
/// [`FACING_WIDTH_MIN_MM`]..=[`FACING_WIDTH_MAX_MM`].
///
/// # Errors
/// [`EditError::NotFinite`], or [`EditError::OutOfRange`].
pub fn validate_facing(mm: f64) -> Result<(), EditError> {
    within(mm, FACING_WIDTH_MIN_MM, FACING_WIDTH_MAX_MM)
}

/// The limits of the fall of a shirt collar at the centre back, mm.
pub const COLLAR_FALL_MIN_MM: f64 = 40.0;
pub const COLLAR_FALL_MAX_MM: f64 = 60.0;
/// The fall [`Command::SetCollar`](crate::Command::SetCollar) puts: the UI has no control of it.
pub const COLLAR_DEFAULT_MM: f64 = 45.0;

/// Checks the fall of a collar at the centre back: finite and in
/// [`COLLAR_FALL_MIN_MM`]..=[`COLLAR_FALL_MAX_MM`].
///
/// # Errors
/// [`EditError::NotFinite`], or [`EditError::OutOfRange`].
pub fn validate_collar(mm: f64) -> Result<(), EditError> {
    within(mm, COLLAR_FALL_MIN_MM, COLLAR_FALL_MAX_MM)
}

/// The limits of the height of a cuff, folded, mm.
pub const CUFF_HEIGHT_MIN_MM: f64 = 30.0;
pub const CUFF_HEIGHT_MAX_MM: f64 = 100.0;
/// The height a cuff is put with.
pub const CUFF_DEFAULT_MM: f64 = 60.0;

/// Checks the height of a cuff, folded: finite and in
/// [`CUFF_HEIGHT_MIN_MM`]..=[`CUFF_HEIGHT_MAX_MM`].
///
/// # Errors
/// [`EditError::NotFinite`], or [`EditError::OutOfRange`].
pub fn validate_cuff(mm: f64) -> Result<(), EditError> {
    within(mm, CUFF_HEIGHT_MIN_MM, CUFF_HEIGHT_MAX_MM)
}

/// The limits of the width of an elastic, mm. At a waist it is read as [`ELASTIC_WAIST_MIN_MM`] at
/// least, in the hem of a sleeve or of a leg as [`ELASTIC_END_MAX_MM`] at most: which of the two it
/// is only the garment knows.
pub const ELASTIC_MIN_MM: f64 = 10.0;
pub const ELASTIC_MAX_MM: f64 = 50.0;
/// See [`ELASTIC_MIN_MM`].
pub const ELASTIC_WAIST_MIN_MM: f64 = 15.0;
/// See [`ELASTIC_MIN_MM`].
pub const ELASTIC_END_MAX_MM: f64 = 20.0;
/// The width an elastic is put with at a waist, and in the hem of a sleeve or of a leg.
pub const ELASTIC_WAIST_MM: f64 = 25.0;
pub const ELASTIC_END_MM: f64 = 10.0;

/// Checks the width of an elastic: finite and in [`ELASTIC_MIN_MM`]..=[`ELASTIC_MAX_MM`].
///
/// # Errors
/// [`EditError::NotFinite`], or [`EditError::OutOfRange`].
pub fn validate_elastic(mm: f64) -> Result<(), EditError> {
    within(mm, ELASTIC_MIN_MM, ELASTIC_MAX_MM)
}

/// Why a [`Bands`] value breaks an invariant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BandsError {
    #[error("bands must be by strictly increasing line; line {curve} breaks the order")]
    Order { curve: u32 },
    #[error("band along line {curve}: {error}")]
    Band { curve: u32, error: EditError },
    #[error("facing along line {curve}: {error}")]
    Facing { curve: u32, error: EditError },
    #[error("collar along line {curve}: {error}")]
    Collar { curve: u32, error: EditError },
    #[error("cuff along line {curve}: {error}")]
    Cuff { curve: u32, error: EditError },
    #[error("elastic along line {curve}: {error}")]
    Elastic { curve: u32, error: EditError },
    #[error("inconsistent internal layout")]
    Layout,
}

/// The bands of a document, at most one per line of the user, by increasing line; a band
/// outlives its line, orphaned, as the other settings of [`Edges`](crate::Edges) do (D39).
/// Beside them the facings, the collars, the cuffs and the elastics, each a list of its own: who reads
/// the bands does not see them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<BandRepr>", into = "Vec<BandRepr>")]
pub struct Bands {
    curves: Vec<CurveId>,
    heights: Vec<f64>,
    /// The facings and their widths.
    facings: Settings,
    /// The collars and their falls at the centre back.
    collars: Settings,
    /// The cuffs and their heights.
    cuffs: Settings,
    /// The elastics and their widths.
    elastics: Settings,
}

/// The lines with one kind of finish and its millimetres, by strictly increasing line.
type Settings = Vec<(CurveId, f64)>;

fn mm_of(all: &Settings, curve: CurveId) -> Option<f64> {
    let i = all.binary_search_by_key(&curve, |f| f.0).ok()?;
    Some(all[i].1)
}

/// Sets `curve` to `mm`, already checked (`None` takes it away), and returns what was there.
fn put(all: &mut Settings, curve: CurveId, mm: Option<f64>) -> Option<f64> {
    match (all.binary_search_by_key(&curve, |f| f.0), mm) {
        (Ok(i), Some(new)) => Some(std::mem::replace(&mut all[i].1, new)),
        (Ok(i), None) => Some(all.remove(i).1),
        (Err(i), Some(new)) => {
            all.insert(i, (curve, new));
            None
        }
        (Err(_), None) => None,
    }
}

/// The order, the ids and the values of `all`; `fail` says which kind they are.
fn check(
    all: &Settings,
    validate: fn(f64) -> Result<(), EditError>,
    fail: fn(u32, EditError) -> BandsError,
) -> Result<(), BandsError> {
    for (i, &(curve, mm)) in all.iter().enumerate() {
        if i > 0 && all[i - 1].0 >= curve {
            return Err(BandsError::Order { curve: curve.0 });
        }
        if curve > CurveId::MAX {
            return Err(fail(curve.0, EditError::OutOfRange));
        }
        validate(mm).map_err(|error| fail(curve.0, error))?;
    }
    Ok(())
}

impl Bands {
    /// No line has any finish.
    pub fn is_empty(&self) -> bool {
        self.curves.is_empty()
            && self.facings.is_empty()
            && self.collars.is_empty()
            && self.cuffs.is_empty()
            && self.elastics.is_empty()
    }

    /// The height of the band of `curve`, mm, if it has one.
    pub fn get(&self, curve: CurveId) -> Option<f64> {
        let i = self.curves.binary_search(&curve).ok()?;
        Some(self.heights[i])
    }

    /// Every band, by increasing line, orphans included.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (CurveId, f64)> + '_ {
        self.curves
            .iter()
            .copied()
            .zip(self.heights.iter().copied())
    }

    /// Every line with a band, by increasing id.
    pub fn curves(&self) -> &[CurveId] {
        &self.curves
    }

    /// The width of the facing of `curve`, mm, if it has one.
    pub fn facing(&self, curve: CurveId) -> Option<f64> {
        mm_of(&self.facings, curve)
    }

    /// Every facing, by increasing line, orphans included.
    pub fn facings(&self) -> impl ExactSizeIterator<Item = (CurveId, f64)> + '_ {
        self.facings.iter().copied()
    }

    /// The fall at the centre back of the collar of `curve`, mm, if it has one.
    pub fn collar(&self, curve: CurveId) -> Option<f64> {
        mm_of(&self.collars, curve)
    }

    /// Every collar, by increasing line, orphans included.
    pub fn collars(&self) -> impl ExactSizeIterator<Item = (CurveId, f64)> + '_ {
        self.collars.iter().copied()
    }

    /// The height of the cuff of `curve`, mm, if it has one.
    pub fn cuff(&self, curve: CurveId) -> Option<f64> {
        mm_of(&self.cuffs, curve)
    }

    /// Every cuff, by increasing line, orphans included.
    pub fn cuffs(&self) -> impl ExactSizeIterator<Item = (CurveId, f64)> + '_ {
        self.cuffs.iter().copied()
    }

    /// The width of the elastic of `curve`, mm, if it has one.
    pub fn elastic(&self, curve: CurveId) -> Option<f64> {
        mm_of(&self.elastics, curve)
    }

    /// Every elastic, by increasing line, orphans included.
    pub fn elastics(&self) -> impl ExactSizeIterator<Item = (CurveId, f64)> + '_ {
        self.elastics.iter().copied()
    }

    /// Largest line with any of them.
    pub(crate) fn last_curve(&self) -> Option<CurveId> {
        let others = [&self.facings, &self.collars, &self.cuffs, &self.elastics];
        let others = others.into_iter().filter_map(|all| all.last());
        others.map(|f| f.0).chain(self.curves.last().copied()).max()
    }

    /// Checks the order, the ids, the heights and the widths.
    ///
    /// # Errors
    /// The first broken invariant.
    pub fn check_invariants(&self) -> Result<(), BandsError> {
        if self.heights.len() != self.curves.len() {
            return Err(BandsError::Layout);
        }
        for (i, (curve, mm)) in self.iter().enumerate() {
            if i > 0 && self.curves[i - 1] >= curve {
                return Err(BandsError::Order { curve: curve.0 });
            }
            let fail = |error| BandsError::Band {
                curve: curve.0,
                error,
            };
            if curve > CurveId::MAX {
                return Err(fail(EditError::OutOfRange));
            }
            validate_band(mm).map_err(fail)?;
        }
        check(&self.facings, validate_facing, |curve, error| {
            BandsError::Facing { curve, error }
        })?;
        check(&self.collars, validate_collar, |curve, error| {
            BandsError::Collar { curve, error }
        })?;
        check(&self.cuffs, validate_cuff, |curve, error| {
            BandsError::Cuff { curve, error }
        })?;
        check(&self.elastics, validate_elastic, |curve, error| {
            BandsError::Elastic { curve, error }
        })
    }

    /// Puts a band `mm` high, already checked, on `curve` (`None` takes it away) and returns
    /// the height that was there. Setting a line that already has one allocates nothing.
    pub(crate) fn set(&mut self, curve: CurveId, mm: Option<f64>) -> Option<f64> {
        match (self.curves.binary_search(&curve), mm) {
            (Ok(i), Some(new)) => Some(std::mem::replace(&mut self.heights[i], new)),
            (Ok(i), None) => {
                self.curves.remove(i);
                Some(self.heights.remove(i))
            }
            (Err(i), Some(new)) => {
                self.curves.insert(i, curve);
                self.heights.insert(i, new);
                None
            }
            (Err(_), None) => None,
        }
    }

    /// The same with a facing `mm` wide.
    pub(crate) fn set_facing(&mut self, curve: CurveId, mm: Option<f64>) -> Option<f64> {
        put(&mut self.facings, curve, mm)
    }

    /// The same with a collar whose fall is `mm` at the centre back.
    pub(crate) fn set_collar(&mut self, curve: CurveId, mm: Option<f64>) -> Option<f64> {
        put(&mut self.collars, curve, mm)
    }

    /// The same with a cuff `mm` high.
    pub(crate) fn set_cuff(&mut self, curve: CurveId, mm: Option<f64>) -> Option<f64> {
        put(&mut self.cuffs, curve, mm)
    }

    /// The same with an elastic `mm` wide.
    pub(crate) fn set_elastic(&mut self, curve: CurveId, mm: Option<f64>) -> Option<f64> {
        put(&mut self.elastics, curve, mm)
    }
}

// JSON (D8): `[{"curve":4,"mm":40.0},{"curve":4,"mm":60.0,"kind":"facing"}]`, by line and then
// by kind, the list left out of `edges` when empty. A band does not say its kind: the files of
// before the facings keep their bytes. Those versions refuse a file with a facing, and those before
// the collars one with `"kind":"collar"` or `"kind":"cuff"`, those before the elastics one with
// `"kind":"elastic"`.

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum BandKind {
    #[default]
    Band,
    Facing,
    Collar,
    Cuff,
    Elastic,
}

impl BandKind {
    #[allow(clippy::trivially_copy_pass_by_ref)] // The signature serde calls.
    fn is_band(&self) -> bool {
        *self == Self::Band
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BandRepr {
    curve: CurveId,
    mm: f64,
    #[serde(default, skip_serializing_if = "BandKind::is_band")]
    kind: BandKind,
}

impl TryFrom<Vec<BandRepr>> for Bands {
    type Error = BandsError;

    fn try_from(repr: Vec<BandRepr>) -> Result<Self, BandsError> {
        let mut bands = Self::default();
        for (i, b) in repr.iter().enumerate() {
            if i > 0 && (repr[i - 1].curve, repr[i - 1].kind) >= (b.curve, b.kind) {
                return Err(BandsError::Order { curve: b.curve.0 });
            }
            match b.kind {
                BandKind::Band => {
                    bands.curves.push(b.curve);
                    bands.heights.push(b.mm);
                }
                BandKind::Facing => bands.facings.push((b.curve, b.mm)),
                BandKind::Collar => bands.collars.push((b.curve, b.mm)),
                BandKind::Cuff => bands.cuffs.push((b.curve, b.mm)),
                BandKind::Elastic => bands.elastics.push((b.curve, b.mm)),
            }
        }
        bands.check_invariants()?;
        Ok(bands)
    }
}

impl From<Bands> for Vec<BandRepr> {
    fn from(bands: Bands) -> Self {
        let of = |kind| move |(curve, mm)| BandRepr { curve, mm, kind };
        let mut all: Self = (bands.iter().map(of(BandKind::Band)))
            .chain(bands.facings().map(of(BandKind::Facing)))
            .chain(bands.collars().map(of(BandKind::Collar)))
            .chain(bands.cuffs().map(of(BandKind::Cuff)))
            .chain(bands.elastics().map(of(BandKind::Elastic)))
            .collect();
        all.sort_by_key(|b| (b.curve, b.kind));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_keeps_the_order_and_violations_are_reported() {
        let mut b = Bands::default();
        for curve in [7, 9, 2] {
            assert_eq!(b.set(CurveId(curve), Some(40.0)), None);
        }
        assert_eq!(b.curves(), [CurveId(2), CurveId(7), CurveId(9)]);
        assert_eq!(b.set(CurveId(7), Some(55.0)), Some(40.0));
        assert_eq!(b.get(CurveId(7)), Some(55.0));
        assert_eq!(b.set(CurveId(3), None), None);
        assert_eq!(b.set(CurveId(9), None), Some(40.0));
        assert_eq!(b.check_invariants(), Ok(()));

        let mut bad = b.clone();
        bad.curves.swap(0, 1);
        assert_eq!(bad.check_invariants(), Err(BandsError::Order { curve: 2 }));
        for (mm, error) in [
            (19.9, EditError::OutOfRange),
            (80.1, EditError::OutOfRange),
            (f64::NAN, EditError::NotFinite),
        ] {
            let mut bad = b.clone();
            bad.heights[0] = mm;
            let curve = 2;
            assert_eq!(
                bad.check_invariants(),
                Err(BandsError::Band { curve, error })
            );
        }
        let mut bad = b.clone();
        bad.curves[1] = CurveId::CENTRE_FRONT;
        assert!(bad.check_invariants().is_err(), "a centre has no band");
        b.heights.pop();
        assert_eq!(b.check_invariants(), Err(BandsError::Layout));
    }

    #[test]
    fn a_facing_is_beside_the_band_of_its_line() {
        let mut b = Bands::default();
        assert_eq!(b.set_facing(CurveId(7), Some(60.0)), None);
        assert!(!b.is_empty() && b.curves().is_empty());
        assert_eq!(b.set_facing(CurveId(2), Some(30.0)), None);
        assert_eq!(b.set(CurveId(7), Some(40.0)), None);
        assert_eq!(
            (b.get(CurveId(2)), b.facing(CurveId(2))),
            (None, Some(30.0))
        );
        assert_eq!(b.last_curve(), Some(CurveId(7)));
        let json = r#"[{"curve":2,"mm":30.0,"kind":"facing"},{"curve":7,"mm":40.0},{"curve":7,"mm":60.0,"kind":"facing"}]"#;
        assert_eq!(serde_json::to_string(&b).unwrap(), json);
        assert_eq!(serde_json::from_str::<Bands>(json).unwrap(), b);
        assert_eq!(b.set_facing(CurveId(7), Some(80.0)), Some(60.0));
        assert_eq!(b.set_facing(CurveId(7), None), Some(80.0));
        assert_eq!(b.set_facing(CurveId(7), None), None);

        for bad in [
            r#"[{"curve":2,"mm":60.0,"kind":"facing"},{"curve":2,"mm":60.0,"kind":"facing"}]"#,
            r#"[{"curve":2,"mm":60.0,"kind":"facing"},{"curve":2,"mm":40.0}]"#,
            r#"[{"curve":3,"mm":60.0,"kind":"facing"},{"curve":2,"mm":60.0,"kind":"facing"}]"#,
            r#"[{"curve":2,"mm":29.9,"kind":"facing"}]"#,
            r#"[{"curve":2,"mm":80.1,"kind":"facing"}]"#,
            r#"[{"curve":2,"mm":null,"kind":"facing"}]"#,
            r#"[{"curve":2,"mm":60.0,"kind":"hem"}]"#,
            r#"[{"curve":4294967293,"mm":60.0,"kind":"facing"}]"#,
        ] {
            assert!(serde_json::from_str::<Bands>(bad).is_err(), "{bad}");
        }
        assert_eq!(validate_facing(f64::NAN), Err(EditError::NotFinite));
        for mm in [29.9, 80.1] {
            assert_eq!(validate_facing(mm), Err(EditError::OutOfRange));
        }
    }

    /// The entry as every version before the facings reads it, copied and never changed: a file
    /// with a facing is refused whole, not opened without it.
    #[test]
    fn a_version_before_the_facings_refuses_them() {
        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[allow(dead_code)]
        struct Before {
            curve: CurveId,
            mm: f64,
        }
        let mut b = Bands::default();
        b.set(CurveId(2), Some(40.0));
        let json = serde_json::to_string(&b).unwrap();
        assert_eq!(json, r#"[{"curve":2,"mm":40.0}]"#);
        assert!(serde_json::from_str::<Vec<Before>>(&json).is_ok());
        b.set_facing(CurveId(3), Some(60.0));
        let json = serde_json::to_string(&b).unwrap();
        assert!(
            serde_json::from_str::<Vec<Before>>(&json).is_err(),
            "{json}"
        );
    }

    #[test]
    fn collars_and_cuffs_are_beside_the_others() {
        let mut b = Bands::default();
        assert_eq!(b.set_cuff(CurveId(9), Some(60.0)), None);
        assert_eq!(b.last_curve(), Some(CurveId(9)));
        assert_eq!(b.set_collar(CurveId(4), Some(45.0)), None);
        assert_eq!(b.set_cuff(CurveId(4), Some(30.0)), None);
        assert_eq!(b.set_facing(CurveId(4), Some(60.0)), None);
        assert!(b.curves().is_empty() && !b.is_empty());
        assert_eq!(b.collars().collect::<Vec<_>>(), [(CurveId(4), 45.0)]);
        assert_eq!(b.cuffs().len(), 2);
        assert_eq!(
            (b.collar(CurveId(9)), b.cuff(CurveId(9))),
            (None, Some(60.0))
        );
        // By line, then in the order of the kinds.
        let json = r#"[{"curve":4,"mm":60.0,"kind":"facing"},{"curve":4,"mm":45.0,"kind":"collar"},{"curve":4,"mm":30.0,"kind":"cuff"},{"curve":9,"mm":60.0,"kind":"cuff"}]"#;
        assert_eq!(serde_json::to_string(&b).unwrap(), json);
        assert_eq!(serde_json::from_str::<Bands>(json).unwrap(), b);
        assert_eq!(b.set_collar(CurveId(4), Some(60.0)), Some(45.0));
        assert_eq!(b.set_collar(CurveId(4), None), Some(60.0));
        assert_eq!(b.set_cuff(CurveId(3), None), None);

        for bad in [
            r#"[{"curve":2,"mm":45.0,"kind":"collar"},{"curve":2,"mm":45.0,"kind":"collar"}]"#,
            r#"[{"curve":2,"mm":60.0,"kind":"cuff"},{"curve":2,"mm":45.0,"kind":"collar"}]"#,
            r#"[{"curve":2,"mm":45.0,"kind":"collar"},{"curve":2,"mm":60.0,"kind":"facing"}]"#,
            r#"[{"curve":3,"mm":60.0,"kind":"cuff"},{"curve":2,"mm":60.0,"kind":"cuff"}]"#,
            r#"[{"curve":2,"mm":39.9,"kind":"collar"}]"#,
            r#"[{"curve":2,"mm":60.1,"kind":"collar"}]"#,
            r#"[{"curve":2,"mm":29.9,"kind":"cuff"}]"#,
            r#"[{"curve":2,"mm":100.1,"kind":"cuff"}]"#,
            r#"[{"curve":2,"mm":null,"kind":"cuff"}]"#,
            r#"[{"curve":4294967293,"mm":45.0,"kind":"collar"}]"#,
            r#"[{"curve":4294967293,"mm":60.0,"kind":"cuff"}]"#,
        ] {
            assert!(serde_json::from_str::<Bands>(bad).is_err(), "{bad}");
        }
        for mm in [39.9, 60.1] {
            assert_eq!(validate_collar(mm), Err(EditError::OutOfRange), "{mm}");
        }
        for mm in [29.9, 100.1] {
            assert_eq!(validate_cuff(mm), Err(EditError::OutOfRange), "{mm}");
        }
        for validate in [validate_collar, validate_cuff] {
            assert_eq!(validate(f64::NAN), Err(EditError::NotFinite));
        }
    }

    /// The entry as every version before the collars reads it, copied and never changed: a file
    /// with a collar or a cuff is refused whole, not opened without it.
    #[test]
    fn a_version_before_the_collars_refuses_them() {
        #[derive(Debug, Default, Deserialize)]
        #[serde(rename_all = "camelCase")]
        enum KindBefore {
            #[default]
            Band,
            Facing,
        }
        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[allow(dead_code)]
        struct Before {
            curve: CurveId,
            mm: f64,
            #[serde(default)]
            kind: KindBefore,
        }
        let mut plain = Bands::default();
        plain.set(CurveId(2), Some(40.0));
        plain.set_facing(CurveId(3), Some(60.0));
        let json = serde_json::to_string(&plain).unwrap();
        assert_eq!(
            json,
            r#"[{"curve":2,"mm":40.0},{"curve":3,"mm":60.0,"kind":"facing"}]"#
        );
        assert_eq!(serde_json::from_str::<Vec<Before>>(&json).unwrap().len(), 2);
        let (mut collar, mut cuff) = (plain.clone(), plain);
        collar.set_collar(CurveId(3), Some(45.0));
        cuff.set_cuff(CurveId(5), Some(60.0));
        for new in [collar, cuff] {
            let json = serde_json::to_string(&new).unwrap();
            assert!(
                serde_json::from_str::<Vec<Before>>(&json).is_err(),
                "{json}"
            );
        }
    }

    #[test]
    fn elastics_are_beside_the_others() {
        let mut b = Bands::default();
        assert_eq!(b.set_elastic(CurveId(4), Some(25.0)), None);
        assert!(b.curves().is_empty() && !b.is_empty());
        assert_eq!(b.last_curve(), Some(CurveId(4)));
        assert_eq!(b.set_elastic(CurveId(2), Some(10.0)), None);
        assert_eq!(b.set_cuff(CurveId(4), Some(30.0)), None);
        assert_eq!(
            b.elastics().collect::<Vec<_>>(),
            [(CurveId(2), 10.0), (CurveId(4), 25.0)]
        );
        assert_eq!(
            (b.elastic(CurveId(4)), b.cuff(CurveId(2))),
            (Some(25.0), None)
        );
        // By line, then in the order of the kinds: the elastic last.
        let json = r#"[{"curve":2,"mm":10.0,"kind":"elastic"},{"curve":4,"mm":30.0,"kind":"cuff"},{"curve":4,"mm":25.0,"kind":"elastic"}]"#;
        assert_eq!(serde_json::to_string(&b).unwrap(), json);
        assert_eq!(serde_json::from_str::<Bands>(json).unwrap(), b);
        assert_eq!(b.set_elastic(CurveId(4), Some(50.0)), Some(25.0));
        assert_eq!(b.set_elastic(CurveId(4), None), Some(50.0));
        assert_eq!(b.set_elastic(CurveId(4), None), None);

        for bad in [
            r#"[{"curve":2,"mm":25.0,"kind":"elastic"},{"curve":2,"mm":25.0,"kind":"elastic"}]"#,
            r#"[{"curve":2,"mm":25.0,"kind":"elastic"},{"curve":2,"mm":60.0,"kind":"cuff"}]"#,
            r#"[{"curve":3,"mm":25.0,"kind":"elastic"},{"curve":2,"mm":25.0,"kind":"elastic"}]"#,
            r#"[{"curve":2,"mm":9.9,"kind":"elastic"}]"#,
            r#"[{"curve":2,"mm":50.1,"kind":"elastic"}]"#,
            r#"[{"curve":2,"mm":null,"kind":"elastic"}]"#,
            r#"[{"curve":2,"mm":25.0,"kind":"elastic","ratio":1.4}]"#,
            r#"[{"curve":4294967293,"mm":25.0,"kind":"elastic"}]"#,
        ] {
            assert!(serde_json::from_str::<Bands>(bad).is_err(), "{bad}");
        }
        assert_eq!(validate_elastic(f64::NAN), Err(EditError::NotFinite));
        for mm in [ELASTIC_WAIST_MM, ELASTIC_END_MM, ELASTIC_WAIST_MIN_MM] {
            assert_eq!(validate_elastic(mm), Ok(()));
        }
    }

    /// The entry as every version before the elastics reads it, copied and never changed: a file
    /// with one is refused whole, not opened without it.
    #[test]
    fn a_version_before_the_elastics_refuses_them() {
        #[derive(Debug, Default, Deserialize)]
        #[serde(rename_all = "camelCase")]
        enum KindBefore {
            #[default]
            Band,
            Facing,
            Collar,
            Cuff,
        }
        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[allow(dead_code)]
        struct Before {
            curve: CurveId,
            mm: f64,
            #[serde(default)]
            kind: KindBefore,
        }
        let mut b = Bands::default();
        b.set(CurveId(2), Some(40.0));
        b.set_facing(CurveId(3), Some(60.0));
        b.set_collar(CurveId(4), Some(45.0));
        b.set_cuff(CurveId(5), Some(60.0));
        let json = serde_json::to_string(&b).unwrap();
        assert_eq!(
            json,
            r#"[{"curve":2,"mm":40.0},{"curve":3,"mm":60.0,"kind":"facing"},{"curve":4,"mm":45.0,"kind":"collar"},{"curve":5,"mm":60.0,"kind":"cuff"}]"#
        );
        assert_eq!(serde_json::from_str::<Vec<Before>>(&json).unwrap().len(), 4);
        b.set_elastic(CurveId(6), Some(25.0));
        let json = serde_json::to_string(&b).unwrap();
        assert!(
            serde_json::from_str::<Vec<Before>>(&json).is_err(),
            "{json}"
        );
    }

    #[test]
    fn commands_step_by_five_millimetres() {
        for (mm, stepped) in [
            (40.0, 40.0),
            (42.4, 40.0),
            (42.5, 45.0),
            (20.0, 20.0),
            (79.9, 80.0),
            (12.0, 12.0),
            (81.0, 81.0),
        ] {
            assert!((stepped_band(mm) - stepped).abs() < 1e-12, "{mm}");
        }
        assert!(stepped_band(f64::NAN).is_nan());
        for (mm, stepped) in [(62.4, 60.0), (97.6, 100.0), (30.0, 30.0), (29.0, 29.0)] {
            assert!((stepped_cuff(mm) - stepped).abs() < 1e-12, "{mm}");
        }
        for (mm, stepped) in [(22.4, 20.0), (47.6, 50.0), (10.0, 10.0), (9.0, 9.0)] {
            assert!((stepped_elastic(mm) - stepped).abs() < 1e-12, "{mm}");
        }
    }
}
