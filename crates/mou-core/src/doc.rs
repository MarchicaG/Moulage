//! Source data of a project: what is saved, edited and undone.
//!
//! Everything here is source data. Derived data (meshes, BVH, patterns) never lives in
//! [`Document`]: it is recomputed from it.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use mou_mesh::body::MeasureKey;
use mou_sim::fabric::FabricPreset;

use crate::edit::EditError;
use crate::lines::Lines;
use crate::pieces::{Edges, Mirrored, Pieces};

/// A body measurement driving the avatar morphs.
///
/// Crosses the bridge as a camelCase string (`"armLength"`), not as a tagged object:
/// it is a key, not a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Measurement {
    Height,
    Bust,
    Underbust,
    Waist,
    Hips,
    Shoulders,
    ArmLength,
    Rise,
}

impl Measurement {
    /// Number of measurements.
    pub const COUNT: usize = 8;

    /// All measurements, in index order.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Height,
        Self::Bust,
        Self::Underbust,
        Self::Waist,
        Self::Hips,
        Self::Shoulders,
        Self::ArmLength,
        Self::Rise,
    ];

    /// Dense index in `0..COUNT`.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Accepted range and initial value.
    pub const fn spec(self) -> MeasurementSpec {
        SPECS[self.index()]
    }

    /// The same measurement in `mou-mesh`: same names, same order (a test checks it).
    pub const fn to_mesh(self) -> MeasureKey {
        MeasureKey::ALL[self.index()]
    }

    /// The same measurement in the core.
    pub const fn from_mesh(key: MeasureKey) -> Self {
        Self::ALL[key.index()]
    }
}

const _: () = assert!(Measurement::COUNT == MeasureKey::COUNT);

/// Accepted range (inclusive) and initial value of a measurement, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasurementSpec {
    pub min_mm: f64,
    pub max_mm: f64,
    pub initial_mm: f64,
}

impl MeasurementSpec {
    /// `true` if `value_mm` is finite and inside the range.
    pub fn contains(&self, value_mm: f64) -> bool {
        (self.min_mm..=self.max_mm).contains(&value_mm)
    }
}

// Ranges and initial values (T17). Initial values: the Italian women's size 42 of
// `mou_mesh::body::SIZES_IT` with the stature, arm length and rise of the neutral body rounded
// to 5 mm (`DEFAULT_SIZE`, `DEFAULT_*_MM`). Ranges: a 5 mm grid around every size of the
// table, inside what the body can reach at all (`reachable_ranges`). Not every combination is
// reachable: the fitted body says so with its residual (`MeasurementView::reached`).

/// Height.
pub const HEIGHT_MM: MeasurementSpec = MeasurementSpec {
    min_mm: 1450.0,
    max_mm: 1800.0,
    initial_mm: 1590.0,
};
/// Bust girth.
pub const BUST_MM: MeasurementSpec = MeasurementSpec {
    min_mm: 760.0,
    max_mm: 1250.0,
    initial_mm: 880.0,
};
/// Underbust girth.
pub const UNDERBUST_MM: MeasurementSpec = MeasurementSpec {
    min_mm: 640.0,
    max_mm: 1100.0,
    initial_mm: 760.0,
};
/// Waist girth.
pub const WAIST_MM: MeasurementSpec = MeasurementSpec {
    min_mm: 560.0,
    max_mm: 1050.0,
    initial_mm: 680.0,
};
/// Hip girth.
pub const HIPS_MM: MeasurementSpec = MeasurementSpec {
    min_mm: 800.0,
    max_mm: 1300.0,
    initial_mm: 940.0,
};
/// Shoulder width, across the back.
pub const SHOULDERS_MM: MeasurementSpec = MeasurementSpec {
    min_mm: 350.0,
    max_mm: 470.0,
    initial_mm: 390.0,
};
/// Arm length, shoulder point to wrist over the elbow.
pub const ARM_LENGTH_MM: MeasurementSpec = MeasurementSpec {
    min_mm: 400.0,
    max_mm: 560.0,
    initial_mm: 460.0,
};
/// Rise: height of the waist above the crotch.
pub const RISE_MM: MeasurementSpec = MeasurementSpec {
    min_mm: 240.0,
    max_mm: 340.0,
    initial_mm: 290.0,
};

/// Indexed by [`Measurement::index`].
const SPECS: [MeasurementSpec; Measurement::COUNT] = [
    HEIGHT_MM,
    BUST_MM,
    UNDERBUST_MM,
    WAIST_MM,
    HIPS_MM,
    SHOULDERS_MM,
    ARM_LENGTH_MM,
    RISE_MM,
];

/// Base body used by a new document: the built-in female body (D17).
pub const DEFAULT_BASE_BODY: u32 = mou_mesh::body::BODY_FEMALE_V1;

/// Values of all measurements, in millimetres, indexed by [`Measurement`].
///
/// Invariant: every value is finite and inside its [`MeasurementSpec`]. Serialized as a map
/// keyed by measurement name, so that reordering or adding measurements does not silently
/// shift values in saved data.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(into = "MeasurementsRepr", try_from = "MeasurementsRepr")]
pub struct Measurements([f64; Measurement::COUNT]);

impl Measurements {
    /// Value of `key` in millimetres.
    pub const fn get(&self, key: Measurement) -> f64 {
        self.0[key.index()]
    }

    /// Every value in index order: also the order of `mou_mesh::body::MeasureKey`.
    pub const fn values(&self) -> [f64; Measurement::COUNT] {
        self.0
    }

    /// `(key, value_mm)` pairs in index order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (Measurement, f64)> + '_ {
        Measurement::ALL.iter().map(|&key| (key, self.get(key)))
    }

    /// Builds from values in index order, checking every range.
    ///
    /// # Errors
    /// [`EditError::NotFinite`] or [`EditError::OutOfRange`] for the first invalid value.
    pub fn from_array(values: [f64; Measurement::COUNT]) -> Result<Self, EditError> {
        for key in Measurement::ALL {
            validate(key, values[key.index()])?;
        }
        Ok(Self(values))
    }

    /// Sets a value already checked with [`validate`].
    pub(crate) fn set_unchecked(&mut self, key: Measurement, value_mm: f64) {
        self.0[key.index()] = value_mm;
    }
}

impl Default for Measurements {
    fn default() -> Self {
        Self(SPECS.map(|s| s.initial_mm))
    }
}

/// Checks that `value_mm` is an acceptable value for `key`.
///
/// # Errors
/// [`EditError::NotFinite`] for NaN and infinities, [`EditError::OutOfRange`] outside the spec.
pub fn validate(key: Measurement, value_mm: f64) -> Result<(), EditError> {
    if !value_mm.is_finite() {
        Err(EditError::NotFinite)
    } else if !key.spec().contains(value_mm) {
        Err(EditError::OutOfRange)
    } else {
        Ok(())
    }
}

/// Serialized form of [`Measurements`].
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MeasurementsRepr {
    height: f64,
    bust: f64,
    underbust: f64,
    waist: f64,
    hips: f64,
    shoulders: f64,
    arm_length: f64,
    rise: f64,
}

impl From<Measurements> for MeasurementsRepr {
    fn from(m: Measurements) -> Self {
        Self {
            height: m.get(Measurement::Height),
            bust: m.get(Measurement::Bust),
            underbust: m.get(Measurement::Underbust),
            waist: m.get(Measurement::Waist),
            hips: m.get(Measurement::Hips),
            shoulders: m.get(Measurement::Shoulders),
            arm_length: m.get(Measurement::ArmLength),
            rise: m.get(Measurement::Rise),
        }
    }
}

impl TryFrom<MeasurementsRepr> for Measurements {
    type Error = EditError;

    fn try_from(r: MeasurementsRepr) -> Result<Self, EditError> {
        let mut values = [0.0; Measurement::COUNT];
        values[Measurement::Height.index()] = r.height;
        values[Measurement::Bust.index()] = r.bust;
        values[Measurement::Underbust.index()] = r.underbust;
        values[Measurement::Waist.index()] = r.waist;
        values[Measurement::Hips.index()] = r.hips;
        values[Measurement::Shoulders.index()] = r.shoulders;
        values[Measurement::ArmLength.index()] = r.arm_length;
        values[Measurement::Rise.index()] = r.rise;
        Self::from_array(values)
    }
}

/// Form of a new document, and of a document written before M2-F03 (which has no `form`):
/// the full tailoring form, the body as a dress form (D42).
pub const DEFAULT_FORM: f32 = 1.0;

/// Checks that `amount` is an acceptable [`AvatarSpec::form`] and gives it back as stored:
/// `-0.0` becomes `0.0`, so that "on the skin" has one bit pattern.
///
/// # Errors
/// [`EditError::NotFinite`] for NaN and infinities, [`EditError::OutOfRange`] outside
/// `[0, 1]`.
pub fn validate_form(amount: f32) -> Result<f32, EditError> {
    if !amount.is_finite() {
        Err(EditError::NotFinite)
    } else if !(0.0..=1.0).contains(&amount) {
        Err(EditError::OutOfRange)
    } else {
        Ok(amount + 0.0)
    }
}

fn default_form() -> f32 {
    DEFAULT_FORM
}

fn deserialize_form<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let amount = f32::deserialize(d)?;
    validate_form(amount).map_err(serde::de::Error::custom)
}

/// Avatar source data: base body id, measurements and tailoring form.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvatarSpec {
    pub base: u32,
    pub measurements: Measurements,
    /// How much the working surface (lines, cut, pieces, flattening) bridges the hollows of
    /// the torso, in `[0, 1]` (D42): 0 is the skin, 1 the tailoring form. Missing in the
    /// documents written before M2-F03, which are read with [`DEFAULT_FORM`]: no migration.
    #[serde(default = "default_form", deserialize_with = "deserialize_form")]
    pub form: f32,
}

impl Default for AvatarSpec {
    fn default() -> Self {
        Self {
            base: DEFAULT_BASE_BODY,
            measurements: Measurements::default(),
            form: DEFAULT_FORM,
        }
    }
}

/// The largest ease of a document, mm ([`Fit::ease_mm`]): the reach of the ease field
/// ([`mou_mesh::body::EASE_MAX_MM`], M3-T30). A file with more is refused, not clamped.
pub const EASE_MAX_MM: f32 = mou_mesh::body::EASE_MAX_MM;

/// Checks that `mm` is an acceptable [`Fit::ease_mm`] and gives it back as stored: `-0.0`
/// becomes `0.0`, so that "no ease" has one bit pattern.
///
/// # Errors
/// [`EditError::NotFinite`] for NaN and infinities, [`EditError::OutOfRange`] outside
/// `[0, EASE_MAX_MM]`.
pub fn validate_ease(mm: f32) -> Result<f32, EditError> {
    if !mm.is_finite() {
        Err(EditError::NotFinite)
    } else if !(0.0..=EASE_MAX_MM).contains(&mm) {
        Err(EditError::OutOfRange)
    } else {
        Ok(mm + 0.0)
    }
}

fn deserialize_ease<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let mm = f32::deserialize(d)?;
    validate_ease(mm).map_err(|err| {
        serde::de::Error::custom(format_args!("easeMm {mm}: {err} (0 to {EASE_MAX_MM} mm)"))
    })
}

/// How the garment sits on the body (M3-d, section 2): a measure of fit, not a remedy.
///
/// `ease_mm` is how far the working surface stands off the form, in `[0, EASE_MAX_MM]`
/// ([`validate_ease`]): every line, cut and piece is on the
/// surface with the ease. 0, the default, is the form itself, bit for bit. Missing in the
/// documents written before M3-T31a, which are read without ease: no migration, and a
/// document without ease leaves the field out ([`Document::fit`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fit {
    #[serde(deserialize_with = "deserialize_ease")]
    pub ease_mm: f32,
}

impl Fit {
    /// `true` for no ease (`+0.0`, the only zero a document holds).
    pub const fn is_none(&self) -> bool {
        self.ease_mm.to_bits() == 0
    }
}

/// All source data of a project. Changed only through [`Document::apply`](crate::edit).
///
/// Deserialization checks every invariant of every part; `lines`, `pieces`, `edges`,
/// `mirrored`, `symmetry`, `fit` and `fabric` may be missing (documents written before M1,
/// M2, M2-T24, M3-T11, M3-T31a and M4-T22 had none) and are then empty, off or the default.
/// `edges`, `mirrored`, `symmetry`, `fit` and `fabric` are left out when they hold nothing
/// (the default), so those documents keep their bytes.
///
/// Pieces and lines are independent: a seed refers to a point of the body, not to a curve,
/// so no edit of one checks the other (D32). The settings of the cutting name pieces and
/// lines; they are set only on existing ones and survive their removal (D39, [`Edges`],
/// [`Mirrored`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub avatar: AvatarSpec,
    #[serde(default)]
    pub lines: Lines,
    #[serde(default)]
    pub pieces: Pieces,
    #[serde(default, skip_serializing_if = "Edges::is_empty")]
    pub edges: Edges,
    #[serde(default, skip_serializing_if = "Mirrored::is_empty")]
    pub mirrored: Mirrored,
    /// The mirror (D48): lines drawn on one half of the body, the other half its reflection,
    /// the centres of the body lines of the cut. `false` when missing and left out when
    /// `false`: the documents written before M3-T11 (the reference garments, the examples)
    /// are read without it and keep their bytes and their behaviour. A new document of the
    /// user has it on ([`Document::new_project`]).
    #[serde(default, skip_serializing_if = "is_off")]
    pub symmetry: bool,
    /// The ease of the garment ([`Fit`]): none when missing, left out when none.
    #[serde(default, skip_serializing_if = "Fit::is_none")]
    pub fit: Fit,
    /// The fabric of the garment (D72): only the key of its preset, Tela when missing and
    /// left out when Tela, so the files of before M4-T22 and those with the default fabric
    /// keep their bytes (schema 1). An unknown key makes the document invalid.
    #[serde(default, skip_serializing_if = "FabricPreset::is_default")]
    pub fabric: FabricPreset,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "the signature serde wants"
)]
fn is_off(on: &bool) -> bool {
    !*on
}

impl Document {
    /// The document a user starts from (D48): the default one with the mirror on. The
    /// default document ([`Document::default`], what a document without `symmetry` reads as)
    /// has it off.
    pub fn new_project() -> Self {
        Self {
            symmetry: true,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_matches_all() {
        for (i, key) in Measurement::ALL.iter().enumerate() {
            assert_eq!(key.index(), i);
        }
    }

    #[test]
    fn specs_are_consistent() {
        for key in Measurement::ALL {
            let s = key.spec();
            assert!(s.min_mm < s.max_mm, "{key:?}");
            assert!(s.contains(s.initial_mm), "{key:?}");
        }
    }

    #[test]
    fn keys_match_the_ones_of_mou_mesh() {
        for key in Measurement::ALL {
            assert_eq!(format!("{key:?}"), format!("{:?}", key.to_mesh()));
            assert_eq!(Measurement::from_mesh(key.to_mesh()), key);
        }
    }

    /// The initial values are the default size of the size table, and every size of the
    /// table is inside the ranges.
    #[test]
    fn initial_values_are_the_default_size() {
        use mou_mesh::body::{DEFAULT_SIZE, SIZES_IT, SizeRow};
        let default = SizeRow::of(DEFAULT_SIZE)
            .expect("in the table")
            .measurements();
        assert_eq!(Measurements::default().values(), default);
        for row in &SIZES_IT {
            assert!(
                Measurements::from_array(row.measurements()).is_ok(),
                "{}",
                row.size
            );
        }
    }

    /// Every range is on the 5 mm grid of the sliders and inside what the body can reach.
    #[test]
    fn ranges_are_inside_the_reachable_ranges() {
        let bytes = crate::assets::base_body(DEFAULT_BASE_BODY).expect("built in");
        let asset = mou_mesh::body::BodyAsset::decode(bytes).expect("valid asset");
        let reachable = mou_mesh::body::reachable_ranges(&asset);
        for key in Measurement::ALL {
            let spec = key.spec();
            let (low, high) = reachable[key.to_mesh().index()];
            assert!(
                low <= spec.min_mm && spec.max_mm <= high,
                "{key:?}: {low}..{high}"
            );
            for v in [spec.min_mm, spec.max_mm, spec.initial_mm] {
                assert_eq!(v % 5.0, 0.0, "{key:?}: {v}");
            }
        }
    }

    #[test]
    fn measurement_key_is_camel_case_string() {
        assert_eq!(
            serde_json::to_string(&Measurement::ArmLength).unwrap(),
            "\"armLength\""
        );
        let back: Measurement = serde_json::from_str("\"underbust\"").unwrap();
        assert_eq!(back, Measurement::Underbust);
    }

    #[test]
    fn document_round_trips_as_named_map() {
        let doc = Document::default();
        let json = serde_json::to_string(&doc).unwrap();
        assert!(json.contains("\"armLength\":460.0"), "{json}");
        let back: Document = serde_json::from_str(&json).unwrap();
        assert_eq!(back, doc);
    }

    /// A document written by M1 has no `pieces`: it is read with none, no migration.
    #[test]
    fn m1_document_has_no_pieces() {
        let m1 = r#"{"avatar":{"base":1,"measurements":{"height":1590.0,"bust":880.0,"underbust":760.0,"waist":680.0,"hips":940.0,"shoulders":390.0,"armLength":460.0,"rise":290.0}},"lines":{"nodes":[{"id":0,"face":7,"u":0.25,"v":0.5}],"curves":[]}}"#;
        let doc: Document = serde_json::from_str(m1).unwrap();
        assert!(doc.pieces.is_empty());
        assert_eq!(doc.lines.node_count(), 1);
        assert_eq!(doc.avatar.form.to_bits(), DEFAULT_FORM.to_bits());
        let json = serde_json::to_string(&doc).unwrap();
        assert!(json.ends_with(r#","pieces":[]}"#), "{json}");
    }

    /// A document without `form` (M1, M2 up to F02, the golden garments of today) is read
    /// with the full form; one with it keeps it, and writes it back.
    #[test]
    fn document_without_form_has_the_default_form() {
        let json = serde_json::to_string(&Document::default()).unwrap();
        assert!(json.contains("\"form\":1.0"), "{json}");
        let old = json.replace(",\"form\":1.0", "");
        assert!(!old.contains("form"), "{old}");
        let doc: Document = serde_json::from_str(&old).unwrap();
        assert_eq!(doc.avatar.form.to_bits(), DEFAULT_FORM.to_bits());
        assert_eq!(doc, Document::default());
        // The reference garments as they were written before the form: the same documents.
        for golden in [
            include_str!("../../../tests/golden/gonna/project.json"),
            include_str!("../../../tests/golden/corpetto/project.json"),
        ] {
            let field = "},\n    \"form\": 1.0\n";
            assert!(golden.contains(field));
            let old: Document = serde_json::from_str(&golden.replace(field, "}\n")).unwrap();
            assert_eq!(old, serde_json::from_str::<Document>(golden).unwrap());
            assert_eq!(old.avatar.form.to_bits(), DEFAULT_FORM.to_bits());
        }
        let skin: Document =
            serde_json::from_str(&json.replace("\"form\":1.0", "\"form\":0.25")).unwrap();
        assert_eq!(skin.avatar.form, 0.25);
        let back = serde_json::to_string(&skin).unwrap();
        assert!(back.contains("\"form\":0.25"), "{back}");
    }

    /// A form outside `[0, 1]`, or not a number, makes the whole document invalid; `-0.0`
    /// is read as `0.0`.
    #[test]
    fn document_rejects_a_malformed_form() {
        let json = serde_json::to_string(&Document::default()).unwrap();
        for bad in ["1.5", "-0.1", "1e39", "null", "\"1\"", "true", "[1]"] {
            let text = json.replace("\"form\":1.0", &format!("\"form\":{bad}"));
            assert!(serde_json::from_str::<Document>(&text).is_err(), "{text}");
        }
        let doc: Document =
            serde_json::from_str(&json.replace("\"form\":1.0", "\"form\":-0.0")).unwrap();
        assert_eq!(doc.avatar.form.to_bits(), 0.0_f32.to_bits());
    }

    /// A document without `fit` (every file before M3-T31a) has no ease and is written again
    /// without it; one with an ease keeps it; a hostile `fit` makes the document invalid.
    #[test]
    fn the_fit_is_none_when_missing_and_written_only_with_an_ease() {
        let json = serde_json::to_string(&Document::default()).unwrap();
        assert!(!json.contains("fit"), "{json}");
        assert_eq!(Document::default().fit.ease_mm.to_bits(), 0);
        let mut doc = Document::default();
        doc.fit.ease_mm = 12.5;
        let with = serde_json::to_string(&doc).unwrap();
        assert!(with.ends_with(r#","fit":{"easeMm":12.5}}"#), "{with}");
        assert_eq!(serde_json::from_str::<Document>(&with).unwrap(), doc);
        // An ease of zero written by hand is read as none, and left out again.
        let zero: Document = serde_json::from_str(&with.replace("12.5", "-0.0")).unwrap();
        assert_eq!(zero, Document::default());
        for bad in ["41", "-1", "1e39", "null", "\"10\"", "true", "[10]", "{}"] {
            let text = with.replace("12.5", bad);
            assert!(serde_json::from_str::<Document>(&text).is_err(), "{text}");
        }
        for bad in [
            r#""fit":null"#,
            r#""fit":10"#,
            r#""fit":{}"#,
            r#""fit":{"easeMm":10,"extra":1}"#,
            r#""fit":{"ease":10}"#,
            r#""fit":{"easeMm":10},"fit":{"easeMm":10}"#,
        ] {
            let text = with.replace(r#""fit":{"easeMm":12.5}"#, bad);
            assert!(serde_json::from_str::<Document>(&text).is_err(), "{text}");
        }
    }

    /// A document without `fabric` (every file before M4-T22) is in Tela and is written again
    /// without it (D72, criterion 6 of M4); any other preset is written last and read back;
    /// an unknown key makes the document invalid with a readable reason.
    #[test]
    fn the_fabric_is_tela_when_missing_and_written_only_when_another() {
        let json = serde_json::to_string(&Document::default()).unwrap();
        assert!(!json.contains("fabric"), "{json}");
        assert_eq!(Document::default().fabric, FabricPreset::Tela);
        let doc = Document {
            fabric: FabricPreset::Seta,
            ..Document::default()
        };
        let with = serde_json::to_string(&doc).unwrap();
        assert!(with.ends_with(r#","fabric":"seta"}"#), "{with}");
        assert_eq!(serde_json::from_str::<Document>(&with).unwrap(), doc);
        // Tela written by hand is read, and left out again.
        let tela: Document = serde_json::from_str(&with.replace(r#""seta""#, r#""tela""#)).unwrap();
        assert_eq!(serde_json::to_string(&tela).unwrap(), json);
        let err = serde_json::from_str::<Document>(&with.replace(r#""seta""#, r#""cotone""#))
            .expect_err("an unknown fabric")
            .to_string();
        assert!(err.contains("unknown variant `cotone`"), "{err}");
        assert!(err.contains("`tela`") && err.contains("`lana`"), "{err}");
        for bad in [r#""Seta""#, r#""""#, "null", "1", "[]", "{}"] {
            let text = with.replace(r#""seta""#, bad);
            assert!(serde_json::from_str::<Document>(&text).is_err(), "{text}");
        }
    }

    #[test]
    fn validate_ease_takes_zero_to_twenty() {
        assert_eq!(validate_ease(0.0), Ok(0.0));
        assert_eq!(validate_ease(EASE_MAX_MM), Ok(20.0));
        assert_eq!(validate_ease(-0.0).map(f32::to_bits), Ok(0));
        assert_eq!(validate_ease(20.001), Err(EditError::OutOfRange));
        assert_eq!(validate_ease(35.0), Err(EditError::OutOfRange));
        assert_eq!(
            validate_ease(-f32::MIN_POSITIVE),
            Err(EditError::OutOfRange)
        );
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(validate_ease(v), Err(EditError::NotFinite));
        }
    }

    #[test]
    fn validate_form_takes_the_unit_interval() {
        assert_eq!(validate_form(0.0), Ok(0.0));
        assert_eq!(validate_form(1.0), Ok(1.0));
        assert_eq!(validate_form(-0.0).map(f32::to_bits), Ok(0));
        assert_eq!(validate_form(1.0001), Err(EditError::OutOfRange));
        assert_eq!(
            validate_form(-f32::MIN_POSITIVE),
            Err(EditError::OutOfRange)
        );
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(validate_form(v), Err(EditError::NotFinite));
        }
    }

    /// The documents written before M2-T24 have no settings of the cutting: they are read
    /// with none and written back byte for byte. The bodice of reference (M2-T30) has only its
    /// pieces cut as mirrored pairs; without that key it is such a document. The skirt carries
    /// its hem and the margin of the hem (M2 review, geometry): it is taken without them, and
    /// with them it round-trips too.
    #[test]
    fn documents_without_cutting_settings_keep_their_bytes() {
        const MIRRORED: &str = ",\n  \"mirrored\": [\n    0,\n    1\n  ]\n}\n";
        const EDGES: &str = ",\n  \"edges\": {";
        let skirt = include_str!("../../../tests/golden/gonna/project.json");
        let doc: Document = serde_json::from_str(skirt).unwrap();
        assert!(!doc.edges.is_empty());
        let mut back = serde_json::to_string_pretty(&doc).unwrap();
        back.push('\n');
        assert_eq!(back, skirt);
        let from = skirt.find(EDGES).unwrap();
        let to = from + skirt[from..].find(MIRRORED).unwrap();
        let bare_skirt = [&skirt[..from], &skirt[to..]].concat();
        for golden in [
            bare_skirt.as_str(),
            include_str!("../../../tests/golden/corpetto/project.json"),
        ] {
            let doc: Document = serde_json::from_str(golden).unwrap();
            assert!(doc.edges.is_empty());
            assert_eq!(
                doc.mirrored.ids(),
                [crate::pieces::PieceId(0), crate::pieces::PieceId(1)]
            );
            let mut back = serde_json::to_string_pretty(&doc).unwrap();
            back.push('\n');
            assert_eq!(back, golden);
            let old = golden.replace(MIRRORED, "\n}\n");
            assert_ne!(old, golden);
            let doc: Document = serde_json::from_str(&old).unwrap();
            assert!(doc.edges.is_empty() && doc.mirrored.is_empty());
            let mut back = serde_json::to_string_pretty(&doc).unwrap();
            back.push('\n');
            assert_eq!(back, old);
        }
        let json = serde_json::to_string(&Document::default()).unwrap();
        assert!(
            !json.contains("edges") && !json.contains("mirrored"),
            "{json}"
        );
    }

    /// Settings of the cutting round-trip; a setting equal to the default is read as none.
    #[test]
    fn cutting_settings_round_trip() {
        use crate::pieces::{Copies, EdgeKey, PieceId};
        let base = serde_json::to_string(&Document::default()).unwrap();
        let base = base.strip_suffix('}').unwrap();
        let text = format!(
            r#"{base},"edges":{{"allowances":[{{"piece":1,"curve":3,"mm":15.0}},{{"piece":1,"curve":4,"mm":10.0}},{{"piece":2,"curve":3,"mm":-0.0}}],"drops":[{{"curve":3,"mm":400.0}},{{"curve":4,"mm":0.0}}]}},"mirrored":[2,7]}}"#
        );
        let doc: Document = serde_json::from_str(&text).unwrap();
        let key = |piece, curve| EdgeKey {
            piece: PieceId(piece),
            curve: crate::lines::CurveId(curve),
        };
        assert_eq!(doc.edges.allowance(key(1, 3)), 15.0);
        assert_eq!(doc.edges.allowance_setting(key(1, 4)), None, "the default");
        assert_eq!(
            doc.edges.allowance_setting(key(2, 3)).map(f64::to_bits),
            Some(0)
        );
        assert_eq!(doc.edges.drops().count(), 1);
        assert_eq!(doc.mirrored.copies(PieceId(7)), Copies::MirroredPair);
        assert_eq!(doc.mirrored.copies(PieceId(1)), Copies::One);
        let json = serde_json::to_string(&doc).unwrap();
        assert!(
            json.ends_with(r#","edges":{"allowances":[{"piece":1,"curve":3,"mm":15.0},{"piece":2,"curve":3,"mm":0.0}],"drops":[{"curve":3,"mm":400.0}]},"mirrored":[2,7]}"#),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<Document>(&json).unwrap(), doc);
        // Only drops: the empty list is left out.
        let drops = format!(r#"{base},"edges":{{"drops":[{{"curve":3,"mm":5.0}}]}}}}"#);
        let doc: Document = serde_json::from_str(&drops).unwrap();
        assert!(
            serde_json::to_string(&doc)
                .unwrap()
                .ends_with(r#","edges":{"drops":[{"curve":3,"mm":5.0}]}}"#)
        );
    }

    /// Malformed settings of the cutting make the whole document invalid.
    #[test]
    fn document_rejects_malformed_cutting_settings() {
        let base = serde_json::to_string(&Document::default()).unwrap();
        let base = base.strip_suffix('}').unwrap();
        for bad in [
            r#""edges":{"allowances":[{"piece":1,"curve":3,"mm":50.5}]}"#,
            r#""edges":{"allowances":[{"piece":1,"curve":3,"mm":-1}]}"#,
            r#""edges":{"allowances":[{"piece":1,"curve":3,"mm":1e999}]}"#,
            r#""edges":{"allowances":[{"piece":1,"curve":3,"mm":null}]}"#,
            r#""edges":{"allowances":[{"piece":1,"curve":3}]}"#,
            r#""edges":{"allowances":[{"piece":1,"curve":3,"mm":5,"side":0}]}"#,
            r#""edges":{"allowances":[{"piece":2,"curve":3,"mm":5},{"piece":1,"curve":3,"mm":5}]}"#,
            r#""edges":{"allowances":[{"piece":1,"curve":3,"mm":5},{"piece":1,"curve":3,"mm":6}]}"#,
            r#""edges":{"allowances":[{"piece":4294967295,"curve":3,"mm":5}]}"#,
            r#""edges":{"drops":[{"curve":3,"mm":1500.5}]}"#,
            r#""edges":{"drops":[{"curve":4,"mm":5},{"curve":3,"mm":5}]}"#,
            r#""edges":{"drops":[{"curve":3,"mm":"5"}]}"#,
            r#""edges":{"hems":[]}"#,
            r#""edges":null"#,
            r#""mirrored":[3,2]"#,
            r#""mirrored":[2,2]"#,
            r#""mirrored":[4294967295]"#,
            r#""mirrored":[-1]"#,
            r#""mirrored":{}"#,
        ] {
            let text = format!("{base},{bad}}}");
            assert!(serde_json::from_str::<Document>(&text).is_err(), "{text}");
        }
    }

    /// The mirror (M3-T11): missing is off and off is left out, so the documents of before
    /// (the reference garments among them) read as they were and keep their bytes; on is
    /// written last. A new project has it on, the default document off.
    #[test]
    fn the_mirror_is_off_when_missing_and_written_only_when_on() {
        assert!(!Document::default().symmetry);
        assert!(Document::new_project().symmetry);
        assert_eq!(
            Document {
                symmetry: false,
                ..Document::new_project()
            },
            Document::default()
        );
        let json = serde_json::to_string(&Document::default()).unwrap();
        assert!(!json.contains("symmetry"), "{json}");
        for golden in [
            include_str!("../../../tests/golden/gonna/project.json"),
            include_str!("../../../tests/golden/corpetto/project.json"),
        ] {
            assert!(!golden.contains("symmetry"));
            let doc: Document = serde_json::from_str(golden).unwrap();
            assert!(!doc.symmetry);
        }
        let on = serde_json::to_string(&Document::new_project()).unwrap();
        assert!(on.ends_with(r#""pieces":[],"symmetry":true}"#), "{on}");
        assert_eq!(
            serde_json::from_str::<Document>(&on).unwrap(),
            Document::new_project()
        );
        // Written as `false` by hand: read, and left out again.
        let off = on.replace("true", "false");
        let doc: Document = serde_json::from_str(&off).unwrap();
        assert_eq!(doc, Document::default());
        assert_eq!(serde_json::to_string(&doc).unwrap(), json);
        for bad in ["1", "0", "null", "\"true\"", "[]"] {
            let text = on.replace("true", bad);
            assert!(serde_json::from_str::<Document>(&text).is_err(), "{text}");
        }
    }

    /// The kinds of the centre edges round-trip by increasing key; the fold on the centre
    /// front is read as no setting; a kind on a line that is not a centre, out of order,
    /// repeated or unknown makes the document invalid. Margins may name the centres.
    #[test]
    fn centre_kinds_round_trip() {
        use crate::lines::CurveId;
        use crate::pieces::{CentreKind, EdgeKey, PieceId};
        let base = serde_json::to_string(&Document::default()).unwrap();
        let base = base.strip_suffix('}').unwrap();
        let (front, back) = (CurveId::CENTRE_FRONT.0, CurveId::CENTRE_BACK.0);
        let text = format!(
            r#"{base},"edges":{{"allowances":[{{"piece":1,"curve":{back},"mm":15.0}}],"centres":[{{"piece":1,"curve":{front},"kind":"fold"}},{{"piece":1,"curve":{back},"kind":"seam"}},{{"piece":2,"curve":{front},"kind":"open"}},{{"piece":2,"curve":{back},"kind":"fold"}}]}},"symmetry":true}}"#
        );
        let doc: Document = serde_json::from_str(&text).unwrap();
        let key = |piece, curve| EdgeKey {
            piece: PieceId(piece),
            curve: CurveId(curve),
        };
        assert!(doc.symmetry);
        assert_eq!(doc.edges.centre(key(1, front)), None, "the default");
        assert_eq!(doc.edges.centre(key(1, back)), Some(CentreKind::Seam));
        assert_eq!(doc.edges.centre(key(2, front)), Some(CentreKind::Open));
        assert_eq!(doc.edges.centre(key(2, back)), Some(CentreKind::Fold));
        assert_eq!(doc.edges.allowance(key(1, back)), 15.0);
        assert_eq!(
            doc.edges.max_curve_id(),
            None,
            "the centres are not lines of the user"
        );
        assert_eq!(doc.edges.max_piece_id(), Some(PieceId(2)));
        let json = serde_json::to_string(&doc).unwrap();
        assert!(
            json.ends_with(&format!(
                r#","edges":{{"allowances":[{{"piece":1,"curve":{back},"mm":15.0}}],"centres":[{{"piece":1,"curve":{back},"kind":"seam"}},{{"piece":2,"curve":{front},"kind":"open"}},{{"piece":2,"curve":{back},"kind":"fold"}}]}},"symmetry":true}}"#
            )),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<Document>(&json).unwrap(), doc);
        // Only a fold on the centre front: no settings at all.
        let only = format!(
            r#"{base},"edges":{{"centres":[{{"piece":1,"curve":{front},"kind":"fold"}}]}}}}"#
        );
        let doc: Document = serde_json::from_str(&only).unwrap();
        assert!(doc.edges.is_empty());
        assert_eq!(serde_json::to_string(&doc).unwrap(), format!("{base}}}"));
        for bad in [
            r#""edges":{"centres":[{"piece":1,"curve":3,"kind":"seam"}]}"#.to_owned(),
            format!(
                r#""edges":{{"centres":[{{"piece":1,"curve":{},"kind":"seam"}}]}}"#,
                u32::MAX
            ),
            format!(
                r#""edges":{{"centres":[{{"piece":1,"curve":{back},"kind":"seam"}},{{"piece":1,"curve":{front},"kind":"seam"}}]}}"#
            ),
            format!(
                r#""edges":{{"centres":[{{"piece":1,"curve":{back},"kind":"seam"}},{{"piece":1,"curve":{back},"kind":"open"}}]}}"#
            ),
            format!(
                r#""edges":{{"centres":[{{"piece":4294967295,"curve":{back},"kind":"seam"}}]}}"#
            ),
            format!(r#""edges":{{"centres":[{{"piece":1,"curve":{back},"kind":"cut"}}]}}"#),
            format!(r#""edges":{{"centres":[{{"piece":1,"curve":{back},"kind":null}}]}}"#),
            format!(r#""edges":{{"centres":[{{"piece":1,"curve":{back}}}]}}"#),
            format!(r#""edges":{{"centres":[{{"piece":1,"curve":{back},"kind":"seam","x":0}}]}}"#),
            r#""edges":{"centres":{}}"#.to_owned(),
            format!(
                r#""edges":{{"allowances":[{{"piece":1,"curve":{},"mm":15.0}}]}}"#,
                u32::MAX
            ),
            format!(r#""edges":{{"drops":[{{"curve":{back},"mm":15.0}}]}}"#),
        ] {
            let text = format!("{base},{bad}}}");
            assert!(serde_json::from_str::<Document>(&text).is_err(), "{text}");
        }
    }

    #[test]
    fn document_rejects_out_of_range_values() {
        let json = serde_json::to_string(&Document::default())
            .unwrap()
            .replace("\"waist\":680.0", "\"waist\":5.0");
        assert!(serde_json::from_str::<Document>(&json).is_err());
    }

    #[test]
    fn from_array_validates() {
        let mut values = Measurements::default().0;
        assert!(Measurements::from_array(values).is_ok());
        values[Measurement::Rise.index()] = f64::NAN;
        assert_eq!(Measurements::from_array(values), Err(EditError::NotFinite));
    }
}
