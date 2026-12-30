//! The closures of the seams (M8-T08): "a zip on this line, from this end, 220 mm long".
//!
//! Everything the document knows of a closure is here: its value, its checks, its order and
//! its JSON. [`Edges`](crate::Edges) only holds a [`Closures`] and forwards to it, so another
//! shape of the datum changes this file and `Edit::SetClosure` (see D162: the format is not
//! final yet).
//!
//! A closure belongs to a **line**, not to a piece: a seam is of two pieces, and a centre
//! runs across a bodice and its skirt. Whether the line is sewn, and whether the closure fits
//! along it at a size, is derived and never checked here.
//!
//! A **slit** at the hem is the other kind ("Tappa spacco"): the seam stays open from the free
//! border up. A line has at most one closure of each kind, so a centre back can have its zip
//! at the top and its slit at the bottom. In memory the slits are a list of their own
//! ([`Closures::slits`]): who asks for the closures of a line gets its zip. So are the pockets
//! in a side seam ([`Closures::pockets`]), which close nothing: the seam goes round their bag.
//!
//! A **fly** (`docs/plans/M8-patta.md`) is a zip with something over it, so it is in the list of
//! the zips: a line has a zip or a fly, never both, and who asks for the zip of a line gets either.
//! Opening, stops, entry and waistband do not ask which.

use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

use crate::edit::EditError;
use crate::lines::CurveId;

/// Step of the length of a closure set by a command, mm: zips are sold by the centimetre.
/// A length read from a file is kept as it is.
pub const CLOSURE_STEP_MM: f64 = 10.0;

/// The end of its line a closure starts from: the first or the last node of the line, as it
/// was drawn. For a centre of the body the start is the top. Explicit, so it depends on
/// neither the size nor the pose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ClosureFrom {
    Start,
    End,
}

/// What closes the opening. A key: the UI turns it into words.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS,
)]
#[serde(rename_all = "camelCase")]
pub enum ClosureKind {
    /// What an entry of a file that does not say is.
    #[default]
    Zip,
    /// Nothing: a slit, open also when worn. Set with `Edit::SetSlit`.
    Slit,
    /// Nothing: a pocket, its bag inside the garment. Set with `Edit::SetPocket`.
    Pocket,
    /// A zip covered by the fly of the trousers. Set with `Edit::SetClosure`, as a zip. Last: the
    /// order of the kinds is that of the entries of a line in the file.
    Fly,
}

/// The least and the most a fly can be open, mm.
pub const FLY_OPEN_MIN_MM: f64 = 100.0;
pub const FLY_OPEN_MAX_MM: f64 = 200.0;
/// The opening of a new fly, mm.
pub const FLY_OPEN_MM: f64 = 160.0;

/// The closure of a line.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Closure {
    pub from: ClosureFrom,
    /// Length along the seam, mm, the same at every size; `None` (`null`) is the whole line,
    /// whatever its length at a size. Above 0, with no upper bound: a length beyond the seam
    /// is for the scene to judge.
    pub mm: Option<f64>,
    pub kind: ClosureKind,
}

impl Closure {
    /// This closure with its length at the nearest multiple of [`CLOSURE_STEP_MM`], at least
    /// one step. Lengths that are not valid stay, for [`validate_closure`] to refuse. For the
    /// commands: [`Document::apply`](crate::Document::apply) takes any valid length, or an
    /// undo could not give back one read from a file.
    #[must_use]
    pub fn stepped(self) -> Self {
        let step = |mm: f64| {
            if mm.is_finite() && mm > 0.0 {
                (mm / CLOSURE_STEP_MM).round().max(1.0) * CLOSURE_STEP_MM
            } else {
                mm
            }
        };
        Self {
            mm: self.mm.map(step),
            ..self
        }
    }

    /// This zip as a fly, if a fly can be that long; otherwise the plain zip it is.
    #[must_use]
    pub fn covered(self) -> Self {
        let fly = Self {
            kind: ClosureKind::Fly,
            ..self
        };
        if validate_closure(fly).is_ok() {
            fly
        } else {
            self
        }
    }
}

/// The slit of a line: open from the end of it that is on the free border, up.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Slit {
    pub from: ClosureFrom,
    /// Length along the seam from the border, mm, the same at every size. Above 0, with no
    /// upper bound: how far a slit can go is for the scene to judge.
    pub mm: f64,
}

impl Slit {
    /// This slit as the scene and the file read the closures.
    pub fn closure(self) -> Closure {
        Closure {
            from: self.from,
            mm: Some(self.mm),
            kind: ClosureKind::Slit,
        }
    }

    /// As [`Closure::stepped`].
    #[must_use]
    pub fn stepped(self) -> Self {
        let mm = self.closure().stepped().mm.unwrap_or(self.mm);
        Self { mm, ..self }
    }
}

/// The least and the most the opening of a pocket can be for the hand, mm.
pub const POCKET_OPEN_MIN_MM: f64 = 120.0;
pub const POCKET_OPEN_MAX_MM: f64 = 200.0;
/// The opening of a new pocket, mm.
pub const POCKET_OPEN_MM: f64 = 150.0;

/// The pocket in the seam of a line.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pocket {
    /// The upper end of the line: how far down the pocket is counts from there.
    pub from: ClosureFrom,
    /// The opening for the hand, mm along the seam, the same at every size: from
    /// [`POCKET_OPEN_MIN_MM`] to [`POCKET_OPEN_MAX_MM`].
    pub mm: f64,
}

impl Pocket {
    /// This pocket as the file writes the closures.
    fn closure(self) -> Closure {
        Closure {
            from: self.from,
            mm: Some(self.mm),
            kind: ClosureKind::Pocket,
        }
    }
}

/// Checks the opening of a pocket.
///
/// # Errors
/// [`EditError::NotFinite`], or [`EditError::OutOfRange`] outside its bounds.
pub fn validate_pocket(pocket: Pocket) -> Result<(), EditError> {
    validate_mm(Some(pocket.mm))?;
    if (POCKET_OPEN_MIN_MM..=POCKET_OPEN_MAX_MM).contains(&pocket.mm) {
        Ok(())
    } else {
        Err(EditError::OutOfRange)
    }
}

/// Checks the length of a slit: finite and above 0.
///
/// # Errors
/// [`EditError::NotFinite`], or [`EditError::OutOfRange`] for 0 and below.
pub fn validate_slit(slit: Slit) -> Result<(), EditError> {
    validate_mm(Some(slit.mm))
}

/// Checks a zip: its length is the whole line, or finite and above 0. Or a fly: from
/// [`FLY_OPEN_MIN_MM`] to [`FLY_OPEN_MAX_MM`], never the whole line.
///
/// # Errors
/// [`EditError::NotFinite`], or [`EditError::OutOfRange`] for 0 and below, for a fly outside its
/// bounds, and for another kind.
pub fn validate_closure(closure: Closure) -> Result<(), EditError> {
    match closure.kind {
        ClosureKind::Zip => validate_mm(closure.mm),
        ClosureKind::Fly => {
            validate_mm(closure.mm)?;
            let fits = |mm| (FLY_OPEN_MIN_MM..=FLY_OPEN_MAX_MM).contains(&mm);
            if closure.mm.is_some_and(fits) {
                Ok(())
            } else {
                Err(EditError::OutOfRange)
            }
        }
        ClosureKind::Slit | ClosureKind::Pocket => Err(EditError::OutOfRange),
    }
}

fn validate_mm(mm: Option<f64>) -> Result<(), EditError> {
    match mm {
        Some(mm) if !mm.is_finite() => Err(EditError::NotFinite),
        Some(mm) if mm <= 0.0 => Err(EditError::OutOfRange),
        _ => Ok(()),
    }
}

/// Why a [`Closures`] value breaks an invariant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ClosuresError {
    #[error("closures must be by strictly increasing line and kind; line {curve} breaks the order")]
    Order { curve: u32 },
    #[error("the slit along line {curve} must have a length")]
    SlitLength { curve: u32 },
    #[error("the pocket along line {curve} must have an opening")]
    PocketLength { curve: u32 },
    #[error("closure along line {curve}: {error}")]
    Closure { curve: u32, error: EditError },
    #[error("inconsistent internal layout")]
    Layout,
}

/// The closures of a document, at most one of each kind per line, by increasing line. The line is one of
/// the user or a centre of the body; a closure outlives its line, orphaned, as the other
/// settings of [`Edges`](crate::Edges) do (D39).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<ClosureRepr>", into = "Vec<ClosureRepr>")]
pub struct Closures {
    curves: Vec<CurveId>,
    values: Vec<Closure>,
    /// The slits, by strictly increasing line.
    slits: Vec<(CurveId, Slit)>,
    /// The pockets, by strictly increasing line.
    pockets: Vec<(CurveId, Pocket)>,
}

impl Closures {
    /// Neither zips nor flies nor slits nor pockets.
    pub fn is_empty(&self) -> bool {
        self.curves.is_empty() && self.slits.is_empty() && self.pockets.is_empty()
    }

    /// The slit of `curve`, if it has one.
    pub fn slit(&self, curve: CurveId) -> Option<Slit> {
        let i = self.slits.binary_search_by_key(&curve, |s| s.0).ok()?;
        Some(self.slits[i].1)
    }

    /// Every slit, by increasing line, orphans included.
    pub fn slits(&self) -> impl ExactSizeIterator<Item = (CurveId, Slit)> + '_ {
        self.slits.iter().copied()
    }

    /// The pocket of `curve`, if it has one.
    pub fn pocket(&self, curve: CurveId) -> Option<Pocket> {
        let i = self.pockets.binary_search_by_key(&curve, |p| p.0).ok()?;
        Some(self.pockets[i].1)
    }

    /// Every pocket, by increasing line, orphans included.
    pub fn pockets(&self) -> impl ExactSizeIterator<Item = (CurveId, Pocket)> + '_ {
        self.pockets.iter().copied()
    }

    /// The zip of `curve`, if it has one, or its fly.
    pub fn get(&self, curve: CurveId) -> Option<Closure> {
        let i = self.curves.binary_search(&curve).ok()?;
        Some(self.values[i])
    }

    /// Every zip and fly, by increasing line, orphans included.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (CurveId, Closure)> + '_ {
        self.curves.iter().copied().zip(self.values.iter().copied())
    }

    /// Every line with a zip or a fly, by increasing id.
    pub fn curves(&self) -> &[CurveId] {
        &self.curves
    }

    /// Checks the order, the ids and the lengths.
    ///
    /// # Errors
    /// The first broken invariant.
    pub fn check_invariants(&self) -> Result<(), ClosuresError> {
        if self.values.len() != self.curves.len() {
            return Err(ClosuresError::Layout);
        }
        for (i, (curve, closure)) in self.iter().enumerate() {
            if i > 0 && self.curves[i - 1] >= curve {
                return Err(ClosuresError::Order { curve: curve.0 });
            }
            let fail = |error| ClosuresError::Closure {
                curve: curve.0,
                error,
            };
            if curve > CurveId::MAX && !curve.is_centre() {
                return Err(fail(EditError::OutOfRange));
            }
            validate_closure(closure).map_err(fail)?;
        }
        for (i, &(curve, slit)) in self.slits.iter().enumerate() {
            if i > 0 && self.slits[i - 1].0 >= curve {
                return Err(ClosuresError::Order { curve: curve.0 });
            }
            let fail = |error| ClosuresError::Closure {
                curve: curve.0,
                error,
            };
            if curve > CurveId::MAX && !curve.is_centre() {
                return Err(fail(EditError::OutOfRange));
            }
            validate_slit(slit).map_err(fail)?;
        }
        for (i, &(curve, pocket)) in self.pockets.iter().enumerate() {
            if i > 0 && self.pockets[i - 1].0 >= curve {
                return Err(ClosuresError::Order { curve: curve.0 });
            }
            let fail = |error| ClosuresError::Closure {
                curve: curve.0,
                error,
            };
            if curve > CurveId::MAX && !curve.is_centre() {
                return Err(fail(EditError::OutOfRange));
            }
            validate_pocket(pocket).map_err(fail)?;
        }
        Ok(())
    }

    /// Makes these the closures of `other`, keeping the buffers.
    pub(crate) fn copy_from(&mut self, other: &Self) {
        self.curves.clear();
        self.curves.extend_from_slice(&other.curves);
        self.values.clear();
        self.values.extend_from_slice(&other.values);
        self.slits.clear();
        self.slits.extend_from_slice(&other.slits);
        self.pockets.clear();
        self.pockets.extend_from_slice(&other.pockets);
    }

    /// Puts `slit`, already checked, on `curve` (`None` takes it away) and returns the one that
    /// was there. Setting a line that already has one allocates nothing.
    pub(crate) fn set_slit(&mut self, curve: CurveId, slit: Option<Slit>) -> Option<Slit> {
        match (self.slits.binary_search_by_key(&curve, |s| s.0), slit) {
            (Ok(i), Some(new)) => Some(std::mem::replace(&mut self.slits[i].1, new)),
            (Ok(i), None) => Some(self.slits.remove(i).1),
            (Err(i), Some(new)) => {
                self.slits.insert(i, (curve, new));
                None
            }
            (Err(_), None) => None,
        }
    }

    /// Puts `pocket`, already checked, on `curve` (`None` takes it away) and returns the one that
    /// was there. Setting a line that already has one allocates nothing.
    pub(crate) fn set_pocket(&mut self, curve: CurveId, pocket: Option<Pocket>) -> Option<Pocket> {
        match (self.pockets.binary_search_by_key(&curve, |p| p.0), pocket) {
            (Ok(i), Some(new)) => Some(std::mem::replace(&mut self.pockets[i].1, new)),
            (Ok(i), None) => Some(self.pockets.remove(i).1),
            (Err(i), Some(new)) => {
                self.pockets.insert(i, (curve, new));
                None
            }
            (Err(_), None) => None,
        }
    }

    /// Puts `closure`, already checked, on `curve` (`None` takes it away) and returns the one
    /// that was there. Setting a line that already has one allocates nothing.
    pub(crate) fn set(&mut self, curve: CurveId, closure: Option<Closure>) -> Option<Closure> {
        match (self.curves.binary_search(&curve), closure) {
            (Ok(i), Some(new)) => Some(std::mem::replace(&mut self.values[i], new)),
            (Ok(i), None) => {
                self.curves.remove(i);
                Some(self.values.remove(i))
            }
            (Err(i), Some(new)) => {
                self.curves.insert(i, curve);
                self.values.insert(i, new);
                None
            }
            (Err(_), None) => None,
        }
    }
}

// JSON (D8): `[{"curve":7,"from":"start","mm":220.0,"kind":"zip"}]`, the list left out of
// `edges` when empty. The zip of a line comes before its slit, that before its pocket, and that
// before its fly. The versions before the pockets refuse a file with one, and those before the
// flies a file with a fly.

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClosureRepr {
    curve: CurveId,
    from: ClosureFrom,
    /// `null` means the whole line, so a missing length is an error and not a `null`.
    #[serde(deserialize_with = "present")]
    mm: Option<f64>,
    #[serde(default)]
    kind: ClosureKind,
}

/// An `Option` that must be written: with `deserialize_with` a missing field is refused.
fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    Option::deserialize(deserializer)
}

impl TryFrom<Vec<ClosureRepr>> for Closures {
    type Error = ClosuresError;

    fn try_from(repr: Vec<ClosureRepr>) -> Result<Self, ClosuresError> {
        let mut closures = Self::default();
        for (i, c) in repr.iter().enumerate() {
            let (curve, from) = (c.curve, c.from);
            if i > 0 && (repr[i - 1].curve, repr[i - 1].kind) >= (curve, c.kind) {
                return Err(ClosuresError::Order { curve: curve.0 });
            }
            match (c.kind, c.mm) {
                // With a zip and a fly the line is there twice: `check_invariants` refuses it.
                (ClosureKind::Zip | ClosureKind::Fly, mm) => {
                    closures.curves.push(curve);
                    let kind = c.kind;
                    closures.values.push(Closure { from, mm, kind });
                }
                (ClosureKind::Slit, Some(mm)) => closures.slits.push((curve, Slit { from, mm })),
                (ClosureKind::Slit, None) => {
                    return Err(ClosuresError::SlitLength { curve: curve.0 });
                }
                (ClosureKind::Pocket, Some(mm)) => {
                    closures.pockets.push((curve, Pocket { from, mm }));
                }
                (ClosureKind::Pocket, None) => {
                    return Err(ClosuresError::PocketLength { curve: curve.0 });
                }
            }
        }
        closures.check_invariants()?;
        Ok(closures)
    }
}

impl From<Closures> for Vec<ClosureRepr> {
    fn from(closures: Closures) -> Self {
        let slits = closures.slits().map(|(curve, s)| (curve, s.closure()));
        let pockets = closures.pockets().map(|(curve, p)| (curve, p.closure()));
        let mut all: Self = closures
            .iter()
            .chain(slits)
            .chain(pockets)
            .map(|(curve, c)| ClosureRepr {
                curve,
                from: c.from,
                mm: c.mm,
                kind: c.kind,
            })
            .collect();
        all.sort_by_key(|c| (c.curve, c.kind));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zip(mm: Option<f64>) -> Closure {
        Closure {
            from: ClosureFrom::Start,
            mm,
            kind: ClosureKind::Zip,
        }
    }

    #[test]
    fn set_keeps_the_order_and_violations_are_reported() {
        let mut c = Closures::default();
        for curve in [CurveId::CENTRE_BACK, CurveId(7), CurveId(2)] {
            assert_eq!(c.set(curve, Some(zip(Some(220.0)))), None);
        }
        assert_eq!(c.curves(), [CurveId(2), CurveId(7), CurveId::CENTRE_BACK]);
        assert_eq!(c.set(CurveId(7), Some(zip(None))), Some(zip(Some(220.0))));
        assert_eq!(c.get(CurveId(7)), Some(zip(None)));
        assert_eq!(c.set(CurveId(3), None), None);
        assert_eq!(c.check_invariants(), Ok(()));

        let mut bad = c.clone();
        bad.curves.swap(0, 1);
        assert_eq!(
            bad.check_invariants(),
            Err(ClosuresError::Order { curve: 2 })
        );
        let mut bad = c.clone();
        bad.values[0].mm = Some(0.0);
        assert_eq!(
            bad.check_invariants(),
            Err(ClosuresError::Closure {
                curve: 2,
                error: EditError::OutOfRange
            })
        );
        let mut bad = c.clone();
        bad.curves[2] = CurveId(u32::MAX);
        assert!(bad.check_invariants().is_err());
        c.values.pop();
        assert_eq!(c.check_invariants(), Err(ClosuresError::Layout));
    }

    /// A zip and a slit on one line, in the file by line and kind; an entry without a kind is
    /// a zip; a slit has a length.
    #[test]
    fn a_line_can_have_a_zip_and_a_slit() {
        let slit = Slit {
            from: ClosureFrom::End,
            mm: 200.0,
        };
        let mut c = Closures::default();
        assert_eq!(c.set_slit(CurveId(7), Some(slit)), None);
        assert!(!c.is_empty() && c.get(CurveId(7)).is_none());
        c.set(CurveId(9), Some(zip(None)));
        c.set(CurveId(7), Some(zip(Some(220.0))));
        let text = serde_json::to_string(&c).expect("writes");
        assert_eq!(
            text,
            r#"[{"curve":7,"from":"start","mm":220.0,"kind":"zip"},{"curve":7,"from":"end","mm":200.0,"kind":"slit"},{"curve":9,"from":"start","mm":null,"kind":"zip"}]"#
        );
        let read: Closures = serde_json::from_str(&text).expect("reads");
        assert_eq!(read, c);
        let without = r#"[{"curve":7,"from":"start","mm":220.0}]"#;
        let read: Closures = serde_json::from_str(without).expect("an entry without a kind");
        assert_eq!(read.get(CurveId(7)), Some(zip(Some(220.0))));
        for bad in [
            r#"[{"curve":7,"from":"end","mm":null,"kind":"slit"}]"#,
            r#"[{"curve":7,"from":"end","mm":0.0,"kind":"slit"}]"#,
            r#"[{"curve":7,"from":"end","mm":9.0,"kind":"slit"},{"curve":7,"from":"end","mm":9.0}]"#,
            r#"[{"curve":7,"from":"end","mm":9.0,"kind":"slit"},{"curve":7,"from":"start","mm":9.0,"kind":"slit"}]"#,
        ] {
            assert!(serde_json::from_str::<Closures>(bad).is_err(), "{bad}");
        }
        assert!(validate_closure(slit.closure()).is_err());
        assert_eq!(c.set_slit(CurveId(7), None), Some(slit));
        assert_eq!(c.slits().len(), 0);
    }

    /// A line can have all three, in the file by kind; the opening of a pocket has its bounds.
    #[test]
    fn a_line_can_have_a_pocket_too() {
        let pocket = |mm| Pocket {
            from: ClosureFrom::Start,
            mm,
        };
        let slit = Slit {
            from: ClosureFrom::End,
            mm: 200.0,
        };
        let mut c = Closures::default();
        assert_eq!(c.set_pocket(CurveId(7), Some(pocket(150.0))), None);
        assert!(!c.is_empty() && c.get(CurveId(7)).is_none() && c.slit(CurveId(7)).is_none());
        c.set_slit(CurveId(7), Some(slit));
        c.set(CurveId(7), Some(zip(Some(220.0))));
        c.set_pocket(CurveId(2), Some(pocket(120.0)));
        let text = serde_json::to_string(&c).expect("writes");
        assert_eq!(
            text,
            r#"[{"curve":2,"from":"start","mm":120.0,"kind":"pocket"},{"curve":7,"from":"start","mm":220.0,"kind":"zip"},{"curve":7,"from":"end","mm":200.0,"kind":"slit"},{"curve":7,"from":"start","mm":150.0,"kind":"pocket"}]"#
        );
        let read: Closures = serde_json::from_str(&text).expect("reads");
        assert_eq!(read, c);
        let mut copy = Closures::default();
        copy.copy_from(&c);
        assert_eq!(copy, c);
        for bad in [
            r#"[{"curve":7,"from":"end","mm":null,"kind":"pocket"}]"#,
            r#"[{"curve":7,"from":"end","mm":119.0,"kind":"pocket"}]"#,
            r#"[{"curve":7,"from":"end","mm":201.0,"kind":"pocket"}]"#,
            r#"[{"curve":7,"from":"end","mm":150.0,"kind":"pocket"},{"curve":7,"from":"end","mm":9.0,"kind":"slit"}]"#,
            r#"[{"curve":7,"from":"end","mm":150.0,"kind":"pocket"},{"curve":7,"from":"end","mm":150.0,"kind":"pocket"}]"#,
        ] {
            assert!(serde_json::from_str::<Closures>(bad).is_err(), "{bad}");
        }
        for (mm, is) in [
            (119.0, Err(EditError::OutOfRange)),
            (120.0, Ok(())),
            (200.0, Ok(())),
            (201.0, Err(EditError::OutOfRange)),
            (f64::NAN, Err(EditError::NotFinite)),
        ] {
            assert_eq!(validate_pocket(pocket(mm)), is, "{mm}");
        }
        assert!(validate_closure(pocket(150.0).closure()).is_err());
        assert_eq!(c.set_pocket(CurveId(7), None), Some(pocket(150.0)));
        assert_eq!(c.pockets().len(), 1);
    }

    /// The entry as every version before the pockets reads it, copied and never changed: a file
    /// with a pocket is refused whole, not opened without it.
    #[test]
    fn a_version_before_the_pockets_refuses_them() {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        enum Kind {
            Zip,
            Slit,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Before {
            curve: CurveId,
            kind: Kind,
            from: ClosureFrom,
            mm: Option<f64>,
        }
        let mut c = Closures::default();
        c.set(CurveId(3), Some(zip(None)));
        let text = serde_json::to_string(&c).expect("writes");
        let read: Vec<Before> = serde_json::from_str(&text).expect("a zip is as it was");
        assert!(matches!(
            read[..],
            [Before {
                curve: CurveId(3),
                kind: Kind::Zip,
                from: ClosureFrom::Start,
                mm: None,
            }]
        ));
        let slit = r#"[{"curve":3,"from":"end","mm":200.0,"kind":"slit"}]"#;
        let read: Vec<Before> = serde_json::from_str(slit).expect("a slit is as it was");
        assert!(matches!(read[0].kind, Kind::Slit));
        let pocket = Pocket {
            from: ClosureFrom::Start,
            mm: 150.0,
        };
        c.set_pocket(CurveId(3), Some(pocket));
        let text = serde_json::to_string(&c).expect("writes");
        assert!(serde_json::from_str::<Vec<Before>>(&text).is_err());
    }

    fn fly(mm: Option<f64>) -> Closure {
        Closure {
            kind: ClosureKind::Fly,
            ..zip(mm)
        }
    }

    /// A fly is the zip of its line, last of the line in the file; with a zip on the same line the
    /// file is refused, whatever is between the two.
    #[test]
    fn a_line_has_a_zip_or_a_fly() {
        let mut c = Closures::default();
        c.set(CurveId(7), Some(zip(Some(160.0))));
        let old = c.set(CurveId(7), Some(fly(Some(160.0))));
        assert_eq!(old, Some(zip(Some(160.0))));
        assert_eq!(
            (c.get(CurveId(7)), c.iter().len()),
            (Some(fly(Some(160.0))), 1)
        );
        let slit = Slit {
            from: ClosureFrom::End,
            mm: 200.0,
        };
        c.set_slit(CurveId(7), Some(slit));
        let text = serde_json::to_string(&c).expect("writes");
        assert_eq!(
            text,
            r#"[{"curve":7,"from":"end","mm":200.0,"kind":"slit"},{"curve":7,"from":"start","mm":160.0,"kind":"fly"}]"#
        );
        let read: Closures = serde_json::from_str(&text).expect("reads");
        assert_eq!(read, c);
        for bad in [
            r#"[{"curve":7,"from":"start","mm":160.0,"kind":"zip"},{"curve":7,"from":"start","mm":160.0,"kind":"fly"}]"#,
            r#"[{"curve":7,"from":"start","mm":160.0,"kind":"fly"},{"curve":7,"from":"start","mm":160.0,"kind":"zip"}]"#,
            r#"[{"curve":7,"from":"start","mm":160.0},{"curve":7,"from":"end","mm":200.0,"kind":"slit"},{"curve":7,"from":"start","mm":160.0,"kind":"fly"}]"#,
            r#"[{"curve":7,"from":"start","mm":null,"kind":"fly"}]"#,
            r#"[{"curve":7,"from":"start","kind":"fly"}]"#,
        ] {
            assert!(serde_json::from_str::<Closures>(bad).is_err(), "{bad}");
        }
    }

    /// The bounds of a fly, and what is no fly stays a zip.
    #[test]
    fn a_fly_has_its_bounds() {
        for (mm, is) in [
            (Some(99.0), Err(EditError::OutOfRange)),
            (Some(100.0), Ok(())),
            (Some(200.0), Ok(())),
            (Some(201.0), Err(EditError::OutOfRange)),
            (Some(f64::NAN), Err(EditError::NotFinite)),
            (None, Err(EditError::OutOfRange)),
        ] {
            assert_eq!(validate_closure(fly(mm)), is, "{mm:?}");
            let kind = zip(mm).covered().kind;
            assert_eq!(kind == ClosureKind::Fly, is.is_ok(), "{mm:?}");
        }
    }

    /// The entry as the version before the flies reads it, copied and never changed: the files of
    /// today are as they were, one with a fly is refused whole, not opened with a plain zip.
    #[test]
    fn a_version_before_the_flies_refuses_them() {
        #[derive(Debug, PartialEq, Deserialize)]
        #[serde(rename_all = "camelCase")]
        enum Kind {
            Zip,
            Slit,
            Pocket,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        #[expect(dead_code, reason = "read, to be refused if they were not there")]
        struct Before {
            curve: CurveId,
            kind: Kind,
            from: ClosureFrom,
            mm: Option<f64>,
        }
        let today = r#"[{"curve":3,"from":"start","mm":160.0,"kind":"zip"},{"curve":3,"from":"end","mm":200.0,"kind":"slit"},{"curve":3,"from":"start","mm":150.0,"kind":"pocket"}]"#;
        let mut c: Closures = serde_json::from_str(today).expect("reads");
        assert_eq!(serde_json::to_string(&c).expect("writes"), today);
        let read: Vec<Before> = serde_json::from_str(today).expect("as it was");
        let kinds = read.iter().map(|e| &e.kind);
        assert!(kinds.eq(&[Kind::Zip, Kind::Slit, Kind::Pocket]));
        c.set(CurveId(3), Some(fly(Some(160.0))));
        let text = serde_json::to_string(&c).expect("writes");
        assert!(serde_json::from_str::<Vec<Before>>(&text).is_err());
    }

    #[test]
    fn commands_step_by_the_centimetre() {
        for (mm, stepped) in [
            (220.0, 220.0),
            (224.9, 220.0),
            (225.0, 230.0),
            (0.1, 10.0),
            (-3.0, -3.0),
            (0.0, 0.0),
        ] {
            assert_eq!(zip(Some(mm)).stepped(), zip(Some(stepped)), "{mm}");
        }
        assert_eq!(zip(None).stepped(), zip(None));
        let nan = zip(Some(f64::NAN)).stepped();
        assert_eq!(validate_closure(nan), Err(EditError::NotFinite));
    }
}
