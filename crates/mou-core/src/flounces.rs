//! The flounce of the garment (M8, `docs/plans/M8-volant.md`): "a flounce on this line, 80 mm
//! deep, its outer edge twice the line".
//!
//! Everything the document knows of it is here: value, checks, JSON. [`Edges`](crate::Edges)
//! only holds a [`Flounces`] and forwards to it, as it does with the closures and the bands. The
//! rings to cut, how many they are and whether the line can take them are derived and never
//! checked here.
//!
//! It is in `edges` and not beside it because of the versions already out: they ignore a field
//! they do not know at the top of the document, and would open the garment without its flounce and
//! save it so; one in `edges` they refuse, as they do a fly or a facing.
//!
//! A garment has at most one, on a line of the user or on a centre of the body. In the file it is
//! a list all the same, so that a second one would not need another shape.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::edit::EditError;
use crate::lines::CurveId;

/// The limits of the depth of a flounce, mm, from the seam to the outer edge.
pub const FLOUNCE_DEPTH_MIN_MM: f64 = 50.0;
pub const FLOUNCE_DEPTH_MAX_MM: f64 = 150.0;
/// The limits of the fullness: outer edge over inner edge.
pub const FLOUNCE_FULLNESS_MIN: f64 = 1.5;
pub const FLOUNCE_FULLNESS_MAX: f64 = 3.0;
/// Step of the depth set by a command, mm. A depth read from a file is kept as it is.
pub const FLOUNCE_DEPTH_STEP_MM: f64 = 5.0;

/// How a flounce is, wherever it is sewn.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FlounceSpec {
    /// From the seam to the outer edge, mm, the same at every size: from 50 to 150.
    pub depth_mm: f64,
    /// Outer edge over inner edge, the same at every size: from 1.5 to 3.
    pub fullness: f64,
}

impl FlounceSpec {
    /// The one a tap puts: the middle of what a beginner would choose, well inside the limits.
    pub const FIRST: Self = Self {
        depth_mm: 80.0,
        fullness: 2.0,
    };

    /// This flounce with its depth at the nearest multiple of [`FLOUNCE_DEPTH_STEP_MM`]. The
    /// limits are multiples too; a depth outside them stays, for [`validate_flounce`] to refuse.
    /// For the commands: [`Document::apply`](crate::Document::apply) takes any valid depth, or
    /// an undo could not give back one read from a file.
    #[must_use]
    pub fn stepped(self) -> Self {
        if validate_flounce(self).is_ok() {
            let depth_mm = (self.depth_mm / FLOUNCE_DEPTH_STEP_MM).round() * FLOUNCE_DEPTH_STEP_MM;
            Self { depth_mm, ..self }
        } else {
            self
        }
    }
}

/// Checks the depth and the fullness of a flounce.
///
/// # Errors
/// [`EditError::NotFinite`], or [`EditError::OutOfRange`] outside their limits.
pub fn validate_flounce(spec: FlounceSpec) -> Result<(), EditError> {
    if !spec.depth_mm.is_finite() || !spec.fullness.is_finite() {
        Err(EditError::NotFinite)
    } else if (FLOUNCE_DEPTH_MIN_MM..=FLOUNCE_DEPTH_MAX_MM).contains(&spec.depth_mm)
        && (FLOUNCE_FULLNESS_MIN..=FLOUNCE_FULLNESS_MAX).contains(&spec.fullness)
    {
        Ok(())
    } else {
        Err(EditError::OutOfRange)
    }
}

/// Checks that `curve` can be the id of a line with a flounce: one of the user or a centre.
pub(crate) fn validate_line(curve: CurveId) -> Result<(), EditError> {
    if curve > CurveId::MAX && !curve.is_centre() {
        return Err(EditError::OutOfRange);
    }
    Ok(())
}

/// A flounce, and the line it is sewn on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flounce {
    pub on: CurveId,
    pub spec: FlounceSpec,
}

/// Why a [`Flounces`] value breaks an invariant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FlouncesError {
    #[error("a garment has at most one flounce, not {count}")]
    TooMany { count: usize },
    #[error("flounce along line {curve}: {error}")]
    Flounce { curve: u32, error: EditError },
}

/// The flounce of a document, if it has one. It outlives its line, orphaned, as the other
/// settings of [`Edges`](crate::Edges) do (D39).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<FlounceRepr>", into = "Vec<FlounceRepr>")]
pub struct Flounces {
    one: Option<Flounce>,
}

impl Flounces {
    pub const fn is_empty(&self) -> bool {
        self.one.is_none()
    }

    /// The flounce of the garment, on a line that may be gone.
    pub const fn one(&self) -> Option<Flounce> {
        self.one
    }

    /// The flounce of `curve`, if it has one.
    pub fn get(&self, curve: CurveId) -> Option<FlounceSpec> {
        self.one.filter(|r| r.on == curve).map(|r| r.spec)
    }

    /// Checks the line and the values.
    ///
    /// # Errors
    /// The first broken invariant.
    pub fn check_invariants(&self) -> Result<(), FlouncesError> {
        let Some(Flounce { on, spec }) = self.one else {
            return Ok(());
        };
        let fail = |error| FlouncesError::Flounce { curve: on.0, error };
        validate_line(on).map_err(fail)?;
        validate_flounce(spec).map_err(fail)
    }

    /// Makes `new`, already checked, the flounce of the garment, and returns the one that was.
    pub(crate) fn replace(&mut self, new: Option<Flounce>) -> Option<Flounce> {
        std::mem::replace(&mut self.one, new)
    }
}

// JSON (D8): `[{"curve":4,"depthMm":80.0,"fullness":2.0}]`, the list left out of `edges` when
// empty: the files without a flounce keep their bytes.

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FlounceRepr {
    curve: CurveId,
    depth_mm: f64,
    fullness: f64,
}

impl TryFrom<Vec<FlounceRepr>> for Flounces {
    type Error = FlouncesError;

    fn try_from(repr: Vec<FlounceRepr>) -> Result<Self, FlouncesError> {
        let count = repr.len();
        if count > 1 {
            return Err(FlouncesError::TooMany { count });
        }
        let one = repr.first().map(|r| Flounce {
            on: r.curve,
            spec: FlounceSpec {
                depth_mm: r.depth_mm,
                fullness: r.fullness,
            },
        });
        let flounces = Self { one };
        flounces.check_invariants()?;
        Ok(flounces)
    }
}

impl From<Flounces> for Vec<FlounceRepr> {
    fn from(flounces: Flounces) -> Self {
        let repr = |r: Flounce| FlounceRepr {
            curve: r.on,
            depth_mm: r.spec.depth_mm,
            fullness: r.spec.fullness,
        };
        flounces.one.into_iter().map(repr).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn spec(depth_mm: f64, fullness: f64) -> FlounceSpec {
        FlounceSpec { depth_mm, fullness }
    }

    #[test]
    fn the_limits_are_in_and_what_is_beyond_is_refused() {
        for (depth, fullness, is) in [
            (50.0, 1.5, Ok(())),
            (150.0, 3.0, Ok(())),
            (49.9, 2.0, Err(EditError::OutOfRange)),
            (150.1, 2.0, Err(EditError::OutOfRange)),
            (80.0, 1.49, Err(EditError::OutOfRange)),
            (80.0, 3.01, Err(EditError::OutOfRange)),
            (f64::NAN, 2.0, Err(EditError::NotFinite)),
            (80.0, f64::INFINITY, Err(EditError::NotFinite)),
        ] {
            assert_eq!(validate_flounce(spec(depth, fullness)), is);
        }
        assert_eq!(spec(82.4, 2.2).stepped(), spec(80.0, 2.2));
        assert_eq!(spec(149.0, 2.0).stepped(), spec(150.0, 2.0));
        assert_eq!(spec(49.0, 2.0).stepped(), spec(49.0, 2.0));
    }

    #[test]
    fn the_file_says_one_flounce_and_why_it_is_refused() {
        let json = r#"[{"curve":4,"depthMm":82.5,"fullness":2.0}]"#;
        let read: Flounces = serde_json::from_str(json).expect("reads");
        assert_eq!(read.get(CurveId(4)), Some(spec(82.5, 2.0)));
        assert_eq!(read.get(CurveId(5)), None);
        assert_eq!(serde_json::to_string(&read).expect("writes"), json);
        for (bad, why) in [
            (
                r#"[{"curve":4,"depthMm":80,"fullness":2},{"curve":5,"depthMm":80,"fullness":2}]"#,
                "at most one flounce, not 2",
            ),
            (
                r#"[{"curve":4,"depthMm":151,"fullness":2}]"#,
                "flounce along line 4: value outside the accepted range",
            ),
            (
                r#"[{"curve":4,"depthMm":80,"fullness":1}]"#,
                "flounce along line 4: value outside the accepted range",
            ),
            (
                r#"[{"curve":4294967295,"depthMm":80,"fullness":2}]"#,
                "outside the accepted range",
            ),
            (r#"[{"curve":4,"depthMm":80}]"#, "missing field `fullness`"),
            (
                r#"[{"curve":4,"depthMm":80,"fullness":2,"rings":3}]"#,
                "unknown field `rings`",
            ),
        ] {
            let err = serde_json::from_str::<Flounces>(bad).expect_err(bad);
            assert!(err.to_string().contains(why), "{bad}: {err}");
        }
    }
}
