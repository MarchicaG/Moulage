//! Recipes of the reference garments (M2-T09): builds the documents of `tests/golden/` from
//! the body's landmarks and reference lines, with the edits of the engine, and writes them as
//! JSON of the [`Document`].
//!
//! ```text
//! cargo run -p mou-core --release --example make_golden                  # writes tests/golden/
//! cargo run -p mou-core --release --example make_golden -- --out DIR     # writes elsewhere
//! cargo run -p mou-core --release --example make_golden -- --png DIR     # also control PNGs
//! ```
//!
//! Both garments are half garments on the left side of the body (+X), cut twice in mirror
//! (every piece is a mirrored pair: "Tagliare 2: uno in specchio" in print), with no ease, traced on the tailoring form (`avatar.form` 1, as a user traces them with
//! "Manichino" on) of the body of the Italian size 44:
//!
//! - **Skirt** (`gonna`): waist and hip line from centre front to centre back, centre front,
//!   centre back, side seam; a 180 mm back dart from the waist, down, and none in front;
//!   pieces "Davanti" and "Dietro"; the hem lengthened by 400 mm below the hip line, with a
//!   margin of 30 mm: the garment of the physical test.
//! - **Bodice** (`corpetto`): neckline, shoulder seam, armhole, side seam, waist, centre
//!   front, centre back; two front darts towards the bust point, from the waist and from the
//!   side seam, stopping 15 mm short of it; two back darts towards the shoulder blade, from
//!   the waist and from the middle of the shoulder seam; pieces "Davanti" and "Dietro".
//!
//! From M3 the same garments traced for the mirror (`gonna-piega`, `corpetto-piega`), the
//! circle skirt (`gonna-ruota`) and the bodice with a puffed sleeve (`corpetto-manica`, M3-T35:
//! [`build_sleeve`], with the sleeve as traced beside it in [`SLEEVE_TRACED_FILE`]), and the
//! dress (`abito`, M3-T41: [`build_dress`], the bodice and the half circle on one waist).
//! From M5 the guided skirt (`gonna-guidata`, M5-T03: [`build_guided`]), made only of the steps
//! the guide of the first start asks ([`GUIDED_STEPS`]).
//!
//! Lines meet only at shared nodes; darts are internal cuts starting at a node of the rim.
//! Every choice is a function of the body asset, so the output is the same bytes on every
//! run (`tests/golden_recipes.rs` regenerates the files and compares them).
//!
//! The file is also included as a module by `tests/golden_recipes.rs`: [`build`], [`replay`],
//! [`replay_edges`] and [`document_json`] are what tests and benchmarks use.

#[path = "../tests/common/lines.rs"]
pub(crate) mod lines;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use glam::Vec3A;
use mou_core::scene::{anchor, path_point_anchor};
use mou_core::{
    Anchor, CentreKind, Command, Copies, CurveId, CurveKind, Document, EdgeKey, Edit, EditLabel,
    Engine, FlounceSpec, GestureId, LandmarkKey, NodeId, PieceId, RefLineKey,
};
use mou_geodesic::{Along, TautPlacer};
use mou_math::Ray;
use mou_mesh::body::Half;

/// The size of the documents (plan M2, section 9).
pub const GOLDEN_SIZE: u32 = 44;
/// Sizes every recipe is checked at: the smallest, the document's and the largest.
pub const CHECK_SIZES: [u32; 3] = [38, 44, 54];

// Where the darts are was chosen by flattening the pieces at the sizes 38 to 54 and reading
// where the fabric is strained (`docs/DECISIONS.md`, "M2 — pince dei capi di riferimento").
// The lengths are measured along the form (M2-F06).

/// A dart of the skirt, from the waist straight down towards the hip line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaistDart {
    /// Where it starts: fraction of its half of the waist, the front from the centre front
    /// to the side, the back from the side to the centre back.
    pub at: f32,
    /// Its length along the body, mm, at size 44.
    pub mm: f64,
}

/// The front darts of the skirt: none. On the form the front between the waist and the hip
/// line is nearly developable, and the difference between waist and hips goes into the
/// side seam: a dart there, wherever it starts and however long it is, stays closed at the
/// mouth and opens by 1 to 5 mm halfway down (`tests/golden_recipes.rs` measures the one
/// the recipe had). A dart with no width takes nothing in and misleads whoever sews.
pub const SKIRT_FRONT_DARTS: &[WaistDart] = &[];
/// The back dart of the skirt: from the middle of the back waist, above the fullest part of
/// the seat, 180 mm down, to 30 mm above the hip line, where the seat is fullest (the back
/// of the form is deepest 200 mm below the waist). Measured flat, at the mouth: 7 mm at
/// 38 and 44, closed from 48, where the hollow under the waist of the form is deeper than
/// the seat is round and the dart is widest halfway down (9 mm). Shorter, or nearer the
/// side, it is closed at the mouth at 44 too; 20 mm longer it nearly cuts the piece in two.
pub const SKIRT_BACK_DARTS: &[WaistDart] = &[WaistDart { at: 0.5, mm: 180.0 }];
/// How far the hem of the skirt is lengthened below the hip line, mm: the skirt of the
/// physical test ends above the knee.
pub const SKIRT_HEM_DROP_MM: f64 = 400.0;
/// The margin of the hem of the skirt, mm: what is turned up.
pub const SKIRT_HEM_ALLOWANCE_MM: f64 = 30.0;
/// The front darts of the bodice stop this far from the bust point, mm, at size 44.
pub const BUST_CLEARANCE_MM: f64 = 15.0;
/// The side dart of the bodice starts this far below the underarm point (height), mm.
const SIDE_DART_BELOW_UNDERARM_MM: f32 = 50.0;
/// The shoulder blade: fraction of the shoulder point's x, and of the height from the bust
/// point to the nape.
const BLADE_AT: (f32, f32) = (0.4, 0.6);
/// The back waist dart of the bodice stops this far below the shoulder blade, mm, at size 44.
pub const BLADE_CLEARANCE_MM: f64 = 80.0;
/// Length of the shoulder dart of the bodice back along the body, mm, at size 44.
pub const SHOULDER_DART_MM: f64 = 80.0;
/// Target spacing of the nodes along a line that follows a reference line, mm.
const NODE_STEP_MM: f32 = 30.0;
/// Size of the control images.
#[cfg(feature = "gpu")]
const PNG_SIZE: (u32, u32) = (900, 1100);

/// A reference garment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Garment {
    Skirt,
    Bodice,
}

impl Garment {
    pub const ALL: [Self; 2] = [Self::Skirt, Self::Bodice];

    /// Directory under `tests/golden/`.
    pub const fn dir(self) -> &'static str {
        match self {
            Self::Skirt => "gonna",
            Self::Bodice => "corpetto",
        }
    }
}

/// A reference garment traced for the mirror (M3-T20): the same lines, darts, margins and hem
/// as the half garment, with the mirror on, the lines along the centres gone (the middle line
/// of the body gives the centre) and the nodes that were on them on the middle line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folded {
    Skirt,
    Bodice,
}

impl Folded {
    pub const ALL: [Self; 2] = [Self::Skirt, Self::Bodice];

    /// Directory under `tests/golden/`.
    pub const fn dir(self) -> &'static str {
        match self {
            Self::Skirt => "gonna-piega",
            Self::Bodice => "corpetto-piega",
        }
    }

    /// The half garment it is made from.
    pub const fn half(self) -> Garment {
        match self {
            Self::Skirt => Garment::Skirt,
            Self::Bodice => Garment::Bodice,
        }
    }

    /// What the centre back is: a dressmaker closes a skirt behind (a seam, the top left
    /// open when it is sewn for the zip); a bodice is worn through its back opening.
    pub const fn centre_back(self) -> CentreKind {
        match self {
            Self::Skirt => CentreKind::Seam,
            Self::Bodice => CentreKind::Open,
        }
    }
}

/// The circle skirt (M3-T27, D56, D59): no parametric piece, a skirt traced on the body and
/// opened. The waist and a line [`WHEEL_LINE_MM`] below it, no dart (the flare takes in what
/// a dart would), the mirror on, the front on the fold and the back with a seam at the centre
/// (the zip): four half pieces of fabric. The hem lengthened by [`WHEEL_HEM_DROP_MM`] and
/// opened to the fan of its line (`SetHemFan`) at which the garment is a whole circle or half
/// a circle (the garment of the physical test, `tests/golden/gonna-ruota/`: less fabric,
/// fewer sheets); the ratio of each piece is derived at each size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wheel {
    Full,
    Half,
}

impl Wheel {
    pub const ALL: [Self; 2] = [Self::Full, Self::Half];

    /// How far the garment turns along its hem, degrees (D59-bis): "una ruota intera" or
    /// "mezza ruota".
    pub const fn wheel_deg(self) -> f64 {
        match self {
            Self::Full => 360.0,
            Self::Half => 180.0,
        }
    }

    /// The fan of each piece, degrees (D59): the turn of the garment over its four half
    /// pieces of fabric, from the centre to the side.
    pub const fn fan_deg(self) -> f64 {
        self.wheel_deg() / WHEEL_FABRIC_PIECES
    }
}

/// The pieces of fabric of the circle skirt along its hem: the two halves of the front on the
/// fold and the back cut twice.
pub const WHEEL_FABRIC_PIECES: f64 = 4.0;

/// The circle skirt of `tests/golden/`: half a circle, the garment of the physical test.
pub const WHEEL_GOLDEN: Wheel = Wheel::Half;
/// Directory of [`WHEEL_GOLDEN`] under `tests/golden/`.
pub const WHEEL_GOLDEN_DIR: &str = "gonna-ruota";

/// How far the hem of the circle skirt is lengthened below the hip line, mm (D56).
pub const WHEEL_HEM_DROP_MM: f64 = 500.0;
/// The margin of the hem of the circle skirt, mm: a hem cut on a circle is turned up narrow,
/// or its fullness does not lie flat on the inside.
pub const WHEEL_HEM_ALLOWANCE_MM: f64 = 10.0;

/// Where the line of the hem of the circle skirt is (D56): `None` on the hip line, or this far
/// below the waist along the body, mm. The hip line keeps the curve of the hip in the side
/// seam, the first 200 mm below the waist: more than 3 mm of sagitta there and the line goes
/// up (`tests/wheel_golden.rs` measures both).
pub const WHEEL_LINE_MM: Option<f64> = Some(40.0);

/// `tests/golden/` of the repository.
pub fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

/// A new engine with the body of [`GOLDEN_SIZE`], the mirror off.
pub fn engine_at_golden_size() -> Engine {
    let mut engine = Engine::new();
    mirror_off(&mut engine);
    apply_size(&mut engine, GOLDEN_SIZE, 1);
    engine
}

/// Turns the mirror off: the reference garments are half garments traced on the left half
/// with the mirror off, as before M3-T15, and a new engine has it on.
pub fn mirror_off(engine: &mut Engine) {
    if engine.document().symmetry {
        engine.submit(Command::Edit {
            edit: Edit::SetSymmetry { on: false },
            gesture: None,
        });
        engine.process();
    }
}

/// Applies the size `size` of the table as the size chips do, and brings every curve to its
/// exact path on the new body.
pub fn apply_size(engine: &mut Engine, size: u32, gesture: u32) {
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(gesture),
    });
    engine.process();
    // Without a clock the update of `process` leaves no curve stale; with one, each update
    // evaluates at least one stale curve (D27).
    while engine.curves_pending() > 0 {
        engine.update_graph();
    }
}

/// The document as written in `tests/golden/<garment>/project.json`: pretty JSON, one final
/// newline.
///
/// # Panics
/// Never: a document always serializes.
pub fn document_json(doc: &Document) -> String {
    let mut json = serde_json::to_string_pretty(doc).expect("a document serializes");
    json.push('\n');
    json
}

/// Rebuilds `doc` on `engine` with the edits of the engine (the mirror, sizes, form, nodes,
/// curves, pieces with their ids and copies), for the tests and benchmarks that want the edits
/// and not `loadDocument`. `engine` must be new. A new engine has the mirror on (M3-T15): it
/// takes the switch of `doc` first, off for the reference garments.
///
/// Not the settings of the edges (the hem of the skirt and its margin): the garment is as
/// it is traced on the body, and a test that wants it finished gives it its own settings,
/// or those of the document with [`replay_edges`].
pub fn replay(engine: &mut Engine, doc: &Document) {
    use mou_core::Measurement;
    if engine.document().symmetry != doc.symmetry {
        engine.submit(Command::Edit {
            edit: Edit::SetSymmetry { on: doc.symmetry },
            gesture: None,
        });
    }
    for key in Measurement::ALL {
        let value_mm = doc.avatar.measurements.get(key);
        if engine.document().avatar.measurements.get(key).to_bits() != value_mm.to_bits() {
            engine.submit(Command::Edit {
                edit: Edit::SetMeasurement { key, value_mm },
                gesture: None,
            });
        }
    }
    engine.process();
    set_form(engine, doc.avatar.form);
    let lines = &doc.lines;
    for (&id, &at) in lines.node_ids().iter().zip(lines.node_anchors()) {
        apply(engine, Edit::AddNode { id, at }, EditLabel::DrawLine);
    }
    for curve in lines.curves() {
        let edit = Edit::AddCurve {
            id: curve.id,
            kind: curve.kind,
            nodes: curve.nodes.to_vec(),
        };
        apply(engine, edit, EditLabel::DrawLine);
    }
    for piece in doc.pieces.iter() {
        let edit = Edit::AddPiece {
            id: piece.id,
            seed: piece.seed,
            name: Box::new(piece.name.to_owned()),
        };
        apply(engine, edit, EditLabel::AddPiece);
    }
    // Orphan settings (D39) name pieces that are not there: the edit would refuse them.
    for &id in doc
        .mirrored
        .ids()
        .iter()
        .filter(|&&id| doc.pieces.get(id).is_some())
    {
        let edit = Edit::SetPieceCopies {
            id,
            copies: Copies::MirroredPair,
        };
        apply(engine, edit, EditLabel::SetCopies);
    }
    engine.update_graph();
}

/// Gives `engine`, which has the lines and the pieces of `doc` ([`replay`]), the settings
/// of the edges of `doc`: margins and lengthened hems. Orphan settings (D39) are left out,
/// as the edits would refuse them.
pub fn replay_edges(engine: &mut Engine, doc: &Document) {
    let lines = &doc.lines;
    for (edge, mm) in doc.edges.allowances() {
        if doc.pieces.get(edge.piece).is_some() && lines.curve(edge.curve).is_some() {
            let edit = Edit::SetEdgeAllowance { edge, mm: Some(mm) };
            apply(engine, edit, EditLabel::SetAllowance);
        }
    }
    for (curve, mm) in doc.edges.drops() {
        if lines.curve(curve).is_some() {
            apply(
                engine,
                Edit::SetCurveDrop { curve, mm },
                EditLabel::SetHemDrop,
            );
        }
    }
    engine.update_graph();
}

/// Builds `garment` on `engine`, which must be new and at [`GOLDEN_SIZE`].
///
/// The recipe places its points **on the tailoring form**, the working surface of a new
/// document (`avatar.form` 1, "Manichino" on): the garments are traced as a user traces
/// them, the rays of the seeds hit the form, the reference lines are the tape drawn tight
/// and the darts are measured along the form (M2-F06).
///
/// # Panics
/// If `engine` already has lines or is not on the form, or if the body lacks a reference
/// the recipe uses.
pub fn build(engine: &mut Engine, garment: Garment) {
    assert!(engine.document().lines.is_empty(), "a new engine");
    assert!(engine.scene().body.on_form(), "a new engine is on the form");
    mirror_off(engine);
    let mut scratch = engine_at_golden_size();
    set_form(&mut scratch, engine.document().avatar.form);
    match garment {
        Garment::Skirt => build_skirt(engine, &mut scratch, SKIRT_FRONT_DARTS, SKIRT_BACK_DARTS),
        Garment::Bodice => {
            build_bodice(engine, &mut scratch);
        }
    }
    engine.update_graph();
}

/// The skirt with other darts than those of the recipe: for the tests that measure what a
/// dart does where the recipe has none. `engine` as for [`build`].
///
/// # Panics
/// As [`build`].
pub fn build_skirt_with(engine: &mut Engine, front: &[WaistDart], back: &[WaistDart]) {
    assert!(engine.document().lines.is_empty(), "a new engine");
    mirror_off(engine);
    let mut scratch = engine_at_golden_size();
    set_form(&mut scratch, engine.document().avatar.form);
    build_skirt(engine, &mut scratch, front, back);
    engine.update_graph();
}

/// Builds `garment` traced for the mirror on `engine`, which must be new and at
/// [`GOLDEN_SIZE`]: the half garment, then [`trace_for_mirror`], the mirror on, the centre
/// front on the fold (the default) and the centre back what [`Folded::centre_back`] says.
///
/// # Panics
/// As [`build`].
pub fn build_folded(engine: &mut Engine, garment: Folded) {
    build(engine, garment.half());
    engine.settle();
    trace_for_mirror(engine);
    engine.submit(Command::Edit {
        edit: Edit::SetSymmetry { on: true },
        gesture: None,
    });
    engine.process();
    let edit = Edit::SetEdgeCentre {
        edge: EdgeKey {
            piece: back_piece(engine),
            curve: CurveId::CENTRE_BACK,
        },
        kind: Some(garment.centre_back()),
    };
    apply(engine, edit, EditLabel::SetCentre);
    engine.update_graph();
}

/// Builds the circle skirt `wheel` on `engine`, which must be new and at [`GOLDEN_SIZE`]: the
/// skirt without darts traced for the mirror (as [`build_folded`]), its hem line
/// [`WHEEL_LINE_MM`] below the waist, lengthened by [`WHEEL_HEM_DROP_MM`] with a margin of
/// [`WHEEL_HEM_ALLOWANCE_MM`], and opened to the fan [`Wheel::fan_deg`] (`SetHemFan`, a value
/// of the line: each piece derives its ratio at each size). Leaves `engine` in the pattern
/// mode.
///
/// # Panics
/// As [`build`].
pub fn build_wheel(engine: &mut Engine, wheel: Wheel) {
    assert!(engine.document().lines.is_empty(), "a new engine");
    assert!(engine.scene().body.on_form(), "a new engine is on the form");
    build_wheel_with(engine, wheel, WHEEL_LINE_MM);
}

/// [`build_wheel`] with the line of the hem `line_mm` below the waist (along the body), or on
/// the hip line with `None`: for the test that measures both (the rule of D56).
///
/// # Panics
/// As [`build_wheel`].
pub fn build_wheel_with(engine: &mut Engine, wheel: Wheel, line_mm: Option<f64>) {
    use mou_core::Mode;
    mirror_off(engine);
    let mut scratch = engine_at_golden_size();
    set_form(&mut scratch, engine.document().avatar.form);
    let short_hem = match line_mm {
        None => {
            build_skirt(engine, &mut scratch, &[], &[]);
            None
        }
        Some(mm) => Some(build_short_skirt(engine, &mut scratch, mm)),
    };
    engine.update_graph();
    engine.settle();
    trace_for_mirror(engine);
    engine.submit(Command::Edit {
        edit: Edit::SetSymmetry { on: true },
        gesture: None,
    });
    engine.process();
    let back = back_piece(engine);
    let front = front_piece(engine);
    let edit = Edit::SetEdgeCentre {
        edge: EdgeKey {
            piece: back,
            curve: CurveId::CENTRE_BACK,
        },
        kind: Some(CentreKind::Seam),
    };
    apply(engine, edit, EditLabel::SetCentre);
    let hem = short_hem.unwrap_or_else(|| wheel_hem(engine));
    for piece in [front, back] {
        let edit = Edit::SetEdgeAllowance {
            edge: EdgeKey { piece, curve: hem },
            mm: Some(WHEEL_HEM_ALLOWANCE_MM),
        };
        apply(engine, edit, EditLabel::SetAllowance);
    }
    let edit = Edit::SetCurveDrop {
        curve: hem,
        mm: WHEEL_HEM_DROP_MM,
    };
    apply(engine, edit, EditLabel::SetHemDrop);
    let edit = Edit::SetHemFan {
        curve: hem,
        deg: Some(wheel.fan_deg()),
    };
    apply(engine, edit, EditLabel::SetSpread);
    engine.update_graph();
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.settle();
}

/// The line of the hem of the skirt: the one lengthened, the only line with a drop.
///
/// # Panics
/// If the document has no drop.
pub fn wheel_hem(engine: &Engine) -> CurveId {
    let mut drops = engine.document().edges.drops().map(|(curve, _)| curve);
    let hem = drops.next().expect("a lengthened hem");
    assert!(drops.next().is_none(), "one lengthened hem");
    hem
}

/// Directory of the dress under `tests/golden/` (M3-T41).
pub const DRESS_GOLDEN_DIR: &str = "abito";
/// The ease of the dress, mm.
pub const DRESS_EASE_MM: f32 = 5.0;
/// The pieces of the bodice of the dress, front and back.
pub const DRESS_BODICE: [&str; 2] = ["Davanti", "Dietro"];
/// The pieces of the skirt of the dress, front and back.
pub const DRESS_SKIRT: [&str; 2] = ["Gonna davanti", "Gonna dietro"];

/// The dress of `tests/golden/abito/` (M3-T41) on `engine`, which must be new and at
/// [`GOLDEN_SIZE`]: the bodice of `corpetto-piega` with its four darts and no sleeves, and
/// below its waist the skirt of the half circle (`gonna-ruota`: its line [`WHEEL_LINE_MM`]
/// below the waist, lengthened by [`WHEEL_HEM_DROP_MM`] with a margin of
/// [`WHEEL_HEM_ALLOWANCE_MM`], opened to the fan of [`Wheel::Half`]). The two share the line of
/// the waist and its nodes, the side ones too. The mirror on, the front on the fold, the centre
/// back a seam on the bodice and on the skirt (the zip), an ease of [`DRESS_EASE_MM`]. Leaves
/// `engine` in the pattern mode.
///
/// # Panics
/// As [`build`].
pub fn build_dress(engine: &mut Engine) {
    use mou_core::Mode;
    assert!(engine.document().lines.is_empty(), "a new engine");
    assert!(engine.scene().body.on_form(), "a new engine is on the form");
    mirror_off(engine);
    let mut scratch = engine_at_golden_size();
    set_form(&mut scratch, engine.document().avatar.form);
    let waist = build_bodice(engine, &mut scratch);
    let line_mm = WHEEL_LINE_MM.expect("the line of the circle skirt below the waist");
    let hem = skirt_below(engine, &mut scratch, waist, line_mm, DRESS_SKIRT);
    engine.update_graph();
    engine.settle();
    // The centre front and back of the bodice and of the skirt.
    trace_lines_for_mirror(engine, 4);
    engine.submit(Command::Edit {
        edit: Edit::SetSymmetry { on: true },
        gesture: None,
    });
    engine.process();
    let named = |engine: &Engine, name: &str| {
        engine
            .document()
            .pieces
            .iter()
            .find(|p| p.name == name)
            .expect("a piece of the dress")
            .id
    };
    for name in [DRESS_BODICE[1], DRESS_SKIRT[1]] {
        let edit = Edit::SetEdgeCentre {
            edge: EdgeKey {
                piece: named(engine, name),
                curve: CurveId::CENTRE_BACK,
            },
            kind: Some(CentreKind::Seam),
        };
        apply(engine, edit, EditLabel::SetCentre);
    }
    for name in DRESS_SKIRT {
        let edit = Edit::SetEdgeAllowance {
            edge: EdgeKey {
                piece: named(engine, name),
                curve: hem,
            },
            mm: Some(WHEEL_HEM_ALLOWANCE_MM),
        };
        apply(engine, edit, EditLabel::SetAllowance);
    }
    let edit = Edit::SetCurveDrop {
        curve: hem,
        mm: WHEEL_HEM_DROP_MM,
    };
    apply(engine, edit, EditLabel::SetHemDrop);
    let edit = Edit::SetHemFan {
        curve: hem,
        deg: Some(Wheel::Half.fan_deg()),
    };
    apply(engine, edit, EditLabel::SetSpread);
    engine.update_graph();
    engine.submit(Command::Edit {
        edit: Edit::SetEase { mm: DRESS_EASE_MM },
        gesture: None,
    });
    engine.process();
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.settle();
}

/// Directory of the blouse under `tests/golden/` (M8, `docs/plans/M8-bottoni.md`, T6).
pub const BLOUSE_GOLDEN_DIR: &str = "camicetta";
/// Directory of the shirt dress under `tests/golden/` (M8-bottoni, T6).
pub const SHIRT_DRESS_GOLDEN_DIR: &str = "abito-chemisier";
/// The buttons of the blouse and of the shirt dress, mm.
pub const BLOUSE_BUTTON_MM: u8 = 12;
/// See [`BLOUSE_BUTTON_MM`].
pub const SHIRT_DRESS_BUTTON_MM: u8 = 15;
/// Buttons of `mm` on the centre front.
fn button_up(engine: &mut Engine, mm: u8) {
    engine.submit(Command::SetButtons {
        curve: CurveId::CENTRE_FRONT,
        mm: Some(mm),
        gesture: GestureId(60),
    });
    engine.settle();
}

/// The blouse of `tests/golden/camicetta/`: the bodice with its puffed short sleeve
/// (`corpetto-manica`), buttoned in front, the centre back on the fold since the front opens.
///
/// # Panics
/// As [`build_sleeve`].
pub fn build_blouse() -> Sleeve {
    let mut s = build_sleeve(true);
    let back = back_piece(&s.engine);
    let edit = Edit::SetEdgeCentre {
        edge: EdgeKey {
            piece: back,
            curve: CurveId::CENTRE_BACK,
        },
        kind: Some(CentreKind::Fold),
    };
    apply(&mut s.engine, edit, EditLabel::SetCentre);
    s.engine.settle();
    button_up(&mut s.engine, BLOUSE_BUTTON_MM);
    s
}

/// The shirt dress of `tests/golden/abito-chemisier/`: the dress ([`build_dress`]) buttoned in
/// front from the neck to the hem.
///
/// # Panics
/// As [`build_dress`].
pub fn build_shirt_dress(engine: &mut Engine) {
    build_dress(engine);
    button_up(engine, SHIRT_DRESS_BUTTON_MM);
}

/// Directory of the one-shoulder dress under `tests/golden/` (M6-T01).
pub const ONE_SHOULDER_GOLDEN_DIR: &str = "abito-monospalla";
/// The ease of the one-shoulder dress, mm ("Giusta").
pub const ONE_SHOULDER_EASE_MM: f32 = 5.0;
/// The pieces of the bodice of the one-shoulder dress, front and back.
pub const ONE_SHOULDER_BODICE: [&str; 2] = ["Davanti", "Dietro"];
/// The front of the skirt of the one-shoulder dress.
pub const ONE_SHOULDER_SKIRT_FRONT: &str = "Gonna davanti";
/// The back of the skirt of the one-shoulder dress in one piece.
pub const ONE_SHOULDER_SKIRT_BACK: &str = "Gonna dietro";
/// The back of the skirt in two panels ([`OneShoulder::back_seam`]): the left, the right.
pub const ONE_SHOULDER_SKIRT_PANELS: [&str; 2] = ["Gonna dietro sinistra", "Gonna dietro destra"];

/// Where the strap starts on the shoulder: fraction of the taut line from the side of the neck
/// to the shoulder point. The neckline leaves the shoulder there, clear of the neck.
pub const STRAP_AT: f64 = 0.3;
/// Where the necklines cross the centres: this far down the taut line from the base of the
/// neck to the waist, in front and behind, mm at size 44.
pub const NECKLINE_BELOW_NECK_MM: [f64; 2] = [70.0, 90.0];
/// The mouth of a front waist dart: fraction of the waist from the centre front to the side
/// (under the bust point, where `corpetto` has it).
pub const FRONT_DART_AT: f32 = 0.5;
/// The mouth of a side dart: fraction of the side line from the underarm point to the waist
/// (50 mm below the underarm at size 44, as `corpetto`).
pub const SIDE_DART_AT: f32 = 0.25;
/// The mouth of a back waist dart: fraction of the waist from the side to the centre back.
pub const BACK_DART_AT: f32 = 0.5;
/// The shoulder blade, where a back dart points: fraction of the taut line from the nape to
/// the underarm point.
pub const BLADE_ALONG: f64 = 0.5;
/// The seeds of the pieces of the bodice: fraction of the taut line from the waist to the
/// base of the neck, on the centre front and on the centre back.
pub const BODICE_SEED_AT: f64 = 0.4;

/// How the one-shoulder dress is built (M6-T01): the garment the plan asks, and the fallbacks
/// of its risk R1, in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OneShoulder {
    /// How far the skirt turns along its hem, degrees: 360 a whole circle, 180 half (R1, the
    /// first fallback).
    pub wheel_deg: f64,
    /// The back of the skirt in two panels sewn at the centre back (R1, the second).
    pub back_seam: bool,
    /// A line of the hem for each piece of the skirt, instead of one ring all round (R1, the
    /// third): each piece then has its own fan.
    pub hem_per_piece: bool,
    /// How far the hem of the skirt is lengthened below its line, mm.
    pub hem_drop_mm: f64,
}

impl OneShoulder {
    /// The pieces of fabric of the skirt along its hem.
    pub const fn skirt_pieces(self) -> usize {
        if self.back_seam { 3 } else { 2 }
    }
}

/// The one-shoulder dress of `tests/golden/abito-monospalla/`: the skirt half a circle (R1, the
/// first fallback), as the skirt of `gonna-ruota`. A whole circle sews at the nine sizes but
/// no piece of its skirt fits a sheet of A0 (1402 mm wide at size 38 with a drop of 500 mm,
/// against 1169), and a pattern that cannot be printed on A0 is blocked.
pub const ONE_SHOULDER: OneShoulder = OneShoulder {
    wheel_deg: 180.0,
    back_seam: false,
    hem_per_piece: false,
    hem_drop_mm: ONE_SHOULDER_HEM_DROP_MM,
};

/// How far the hem of the skirt of the one-shoulder dress is lengthened below its line, mm:
/// the front of the skirt must fit a sheet of A0 at size 54 with room to spare, also with the
/// ease of a loose dress (review M6-a-1, M6). Measured at size 54 on A0: with 5 mm of ease
/// blocked at 430; with 20 mm of ease blocked already at 400 (so 400, as `gonna`, is not
/// enough) and fitting at 380. The hem is then 420 mm below the waist, above the knee.
pub const ONE_SHOULDER_HEM_DROP_MM: f64 = 380.0;

/// What [`build_one_shoulder_with`] drew: the lines a test measures.
#[derive(Clone, Debug)]
pub struct OneShoulderLines {
    /// The waist, all round: the seam between the bodice and the skirt.
    pub waist: CurveId,
    /// The lines of the hem of the skirt with the fan asked of each, degrees: one ring, or one
    /// line per piece.
    pub hems: Vec<(CurveId, f64)>,
    /// The necklines, front and back, from the strap to the right underarm.
    pub necklines: [CurveId; 2],
    /// The six darts: front waist, front side and back waist, left then right.
    pub darts: [CurveId; 6],
}

/// The one-shoulder dress of `tests/golden/abito-monospalla/` (M6-T01) on `engine`, which must
/// be new and at [`GOLDEN_SIZE`]: [`build_one_shoulder_with`] with [`ONE_SHOULDER`].
///
/// # Panics
/// As [`build`].
pub fn build_one_shoulder(engine: &mut Engine) -> OneShoulderLines {
    build_one_shoulder_with(engine, ONE_SHOULDER)
}

/// The one-shoulder dress as `recipe` says (M6-T01): the first garment that is not the same on
/// the two sides of the body, so the mirror is off and every piece is traced whole and cut
/// once.
///
/// - **Bodice.** A strap over the left shoulder (the shoulder seam from [`STRAP_AT`] of the
///   way from the neck to the shoulder point), the left armhole, the two side seams, the waist
///   all round, and two necklines from the strap down to the right underarm, in front and
///   behind, each through a point of its centre. Six darts: from the waist and from the side
///   towards each bust point, from the waist towards each shoulder blade. Pieces "Davanti" and
///   "Dietro".
/// - **Skirt.** A ring [`WHEEL_LINE_MM`] below the waist through eight points, each that far
///   down the taut line from a point of the waist towards the hip line; the two side seams;
///   the hem lengthened and opened to a fan.
///
/// Every point is placed with what a sketch can say (M6, section 3): a landmark, a fraction of
/// a reference line between two landmarks ([`on_line`]), the crossing of two reference lines
/// ([`nearest_on`]), a point along the taut line between two points ([`along_geodesic`]).
/// Leaves `engine` in the pattern mode.
///
/// # Panics
/// As [`build`].
#[allow(clippy::too_many_lines)]
pub fn build_one_shoulder_with(engine: &mut Engine, recipe: OneShoulder) -> OneShoulderLines {
    use LandmarkKey as L;
    use RefLineKey as R;
    use mou_core::Mode;
    assert!(engine.document().lines.is_empty(), "a new engine");
    assert!(engine.scene().body.on_form(), "a new engine is on the form");
    mirror_off(engine);
    let mut scratch = engine_at_golden_size();
    set_form(&mut scratch, engine.document().avatar.form);
    let scratch = &mut scratch;

    // Landmarks.
    let [
        neck_front,
        neck_back,
        neck_side,
        shoulder,
        underarm_l,
        underarm_r,
        waist_front,
        waist_side_l,
        waist_back,
        waist_side_r,
        apex_l,
        apex_r,
    ] = [
        L::NeckFront,
        L::NeckBack,
        L::NeckSideL,
        L::ShoulderL,
        L::UnderarmL,
        L::UnderarmR,
        L::WaistFront,
        L::WaistSideL,
        L::WaistBack,
        L::WaistSideR,
        L::BustApexL,
        L::BustApexR,
    ]
    .map(|key| lines::landmark(engine, key));

    // The strap and where the necklines cross the centres.
    let strap = along_geodesic(scratch, neck_side, shoulder, Along::Fraction(STRAP_AT));
    let [neckline_front, neckline_back] = [
        (neck_front, waist_front, NECKLINE_BELOW_NECK_MM[0]),
        (neck_back, waist_back, NECKLINE_BELOW_NECK_MM[1]),
    ]
    .map(|(from, to, mm)| along_geodesic(scratch, from, to, Along::FromStart(mm)));

    // The mouths of the darts: on the waist and on the side lines, left and right. The waist
    // runs from the centre front to the left side, the centre back and the right side.
    let front_dart_l = on_line(
        engine,
        R::Waist,
        L::WaistFront,
        L::WaistSideL,
        FRONT_DART_AT,
    );
    let front_dart_r = on_line(
        engine,
        R::Waist,
        L::WaistSideR,
        L::WaistFront,
        1.0 - FRONT_DART_AT,
    );
    let back_dart_l = on_line(engine, R::Waist, L::WaistSideL, L::WaistBack, BACK_DART_AT);
    let back_dart_r = on_line(
        engine,
        R::Waist,
        L::WaistBack,
        L::WaistSideR,
        1.0 - BACK_DART_AT,
    );
    let side_dart_l = on_line(engine, R::SideL, L::UnderarmL, L::WaistSideL, SIDE_DART_AT);
    let side_dart_r = on_line(engine, R::SideR, L::UnderarmR, L::WaistSideR, SIDE_DART_AT);
    // Their tips: short of the bust point in front, well below the shoulder blade behind.
    let blade_l = along_geodesic(scratch, neck_back, underarm_l, Along::Fraction(BLADE_ALONG));
    let blade_r = along_geodesic(scratch, neck_back, underarm_r, Along::Fraction(BLADE_ALONG));
    let tips = [
        (front_dart_l, apex_l, BUST_CLEARANCE_MM),
        (front_dart_r, apex_r, BUST_CLEARANCE_MM),
        (side_dart_l, apex_l, BUST_CLEARANCE_MM),
        (side_dart_r, apex_r, BUST_CLEARANCE_MM),
        (back_dart_l, blade_l, BLADE_CLEARANCE_MM),
        (back_dart_r, blade_r, BLADE_CLEARANCE_MM),
    ]
    .map(|(from, to, stop)| along_geodesic(scratch, from, to, Along::BeforeEnd(stop)));

    // The hip line under the four corners of the waist, and the ring of the skirt: a point
    // under each corner and under each waist dart.
    let hips_front = nearest_on(engine, R::Hips, R::CenterFront, Half::Front);
    let hips_side_l = nearest_on(engine, R::Hips, R::SideL, Half::Any);
    let hips_back = nearest_on(engine, R::Hips, R::CenterBack, Half::Back);
    let hips_side_r = nearest_on(engine, R::Hips, R::SideR, Half::Any);
    let line_mm = WHEEL_LINE_MM.expect("the line of the circle skirt below the waist");
    let between = |scratch: &mut Engine, from: Anchor, to: Anchor, t: f32| {
        along_geodesic(scratch, from, to, Along::Fraction(f64::from(t)))
    };
    let under = [
        (waist_front, hips_front),
        (
            front_dart_l,
            between(scratch, hips_front, hips_side_l, FRONT_DART_AT),
        ),
        (waist_side_l, hips_side_l),
        (
            back_dart_l,
            between(scratch, hips_side_l, hips_back, BACK_DART_AT),
        ),
        (waist_back, hips_back),
        (
            back_dart_r,
            between(scratch, hips_back, hips_side_r, 1.0 - BACK_DART_AT),
        ),
        (waist_side_r, hips_side_r),
        (
            front_dart_r,
            between(scratch, hips_side_r, hips_front, 1.0 - FRONT_DART_AT),
        ),
    ];
    let ring = under.map(|(from, to)| along_geodesic(scratch, from, to, Along::FromStart(line_mm)));
    // The seeds: on the centres for the bodice, halfway down the band for the skirt.
    let seed_front = along_geodesic(
        scratch,
        waist_front,
        neck_front,
        Along::Fraction(BODICE_SEED_AT),
    );
    let seed_back = along_geodesic(
        scratch,
        waist_back,
        neck_back,
        Along::Fraction(BODICE_SEED_AT),
    );
    let half_band = |scratch: &mut Engine, k: usize| {
        along_geodesic(
            scratch,
            under[k].0,
            under[k].1,
            Along::FromStart(line_mm / 2.0),
        )
    };
    let seed_skirt_front = half_band(scratch, 0);
    let seeds_skirt_back = if recipe.back_seam {
        vec![half_band(scratch, 3), half_band(scratch, 5)]
    } else {
        vec![half_band(scratch, 4)]
    };

    // Nodes, then the lines through them.
    let [st, sh, ua_l, ua_r, wf, ws_l, wb, ws_r, nf, nb] = [
        strap,
        shoulder,
        underarm_l,
        underarm_r,
        waist_front,
        waist_side_l,
        waist_back,
        waist_side_r,
        neckline_front,
        neckline_back,
    ]
    .map(|at| lines::add_node(engine, at));
    let [fd_l, fd_r, sd_l, sd_r, bd_l, bd_r] = [
        front_dart_l,
        front_dart_r,
        side_dart_l,
        side_dart_r,
        back_dart_l,
        back_dart_r,
    ]
    .map(|at| lines::add_node(engine, at));
    add_curve(engine, CurveKind::Geodesic, vec![st, sh]);
    following(engine, CurveKind::Spline, R::ArmholeL, &[sh, ua_l], true);
    following(
        engine,
        CurveKind::Geodesic,
        R::SideL,
        &[ua_l, sd_l, ws_l],
        false,
    );
    following(
        engine,
        CurveKind::Geodesic,
        R::SideR,
        &[ua_r, sd_r, ws_r],
        false,
    );
    let waist = following(
        engine,
        CurveKind::Spline,
        R::Waist,
        &[wf, fd_l, ws_l, bd_l, wb, bd_r, ws_r, fd_r],
        true,
    );
    let necklines = [
        add_curve(engine, CurveKind::Spline, vec![st, nf, ua_r]),
        add_curve(engine, CurveKind::Spline, vec![st, nb, ua_r]),
    ];
    let mut darts = [CurveId(0); 6];
    for (k, (start, tip)) in [fd_l, fd_r, sd_l, sd_r, bd_l, bd_r]
        .into_iter()
        .zip(tips)
        .enumerate()
    {
        let tip = lines::add_node(engine, tip);
        darts[k] = add_curve(engine, CurveKind::Geodesic, vec![start, tip]);
    }
    add_piece_once(engine, ONE_SHOULDER_BODICE[0], seed_front);
    add_piece_once(engine, ONE_SHOULDER_BODICE[1], seed_back);

    // The skirt: its ring (or a line per piece), the side seams, the centre back if sewn.
    let ring = ring.map(|at| lines::add_node(engine, at));
    let (ls_l, lb, ls_r) = (ring[2], ring[4], ring[6]);
    let pieces = recipe.skirt_pieces();
    #[allow(clippy::cast_precision_loss)]
    let hems: Vec<(CurveId, f64)> = if recipe.hem_per_piece {
        // The front between the sides, then the back: whole, or a panel on each side of the
        // centre. Each piece has the share of the circle of its share of the waist.
        let front = vec![ring[6], ring[7], ring[0], ring[1], ring[2]];
        let mut lines = vec![(front, recipe.wheel_deg / 2.0)];
        if recipe.back_seam {
            lines.push((ring[2..=4].to_vec(), recipe.wheel_deg / 4.0));
            lines.push((ring[4..=6].to_vec(), recipe.wheel_deg / 4.0));
        } else {
            lines.push((ring[2..=6].to_vec(), recipe.wheel_deg / 2.0));
        }
        lines
            .into_iter()
            .map(|(nodes, deg)| (add_curve(engine, CurveKind::Spline, nodes), deg))
            .collect()
    } else {
        let mut closed = ring.to_vec();
        closed.push(ring[0]);
        let line = add_curve(engine, CurveKind::Spline, closed);
        // One fan for the line: every piece along it takes the same.
        vec![(line, recipe.wheel_deg / pieces as f64)]
    };
    add_curve(engine, CurveKind::Geodesic, vec![ws_l, ls_l]);
    add_curve(engine, CurveKind::Geodesic, vec![ws_r, ls_r]);
    add_piece_once(engine, ONE_SHOULDER_SKIRT_FRONT, seed_skirt_front);
    if recipe.back_seam {
        add_curve(engine, CurveKind::Geodesic, vec![wb, lb]);
        for (name, seed) in ONE_SHOULDER_SKIRT_PANELS.into_iter().zip(seeds_skirt_back) {
            add_piece_once(engine, name, seed);
        }
    } else {
        add_piece_once(engine, ONE_SHOULDER_SKIRT_BACK, seeds_skirt_back[0]);
    }
    engine.update_graph();

    for &(curve, deg) in &hems {
        let edit = Edit::SetCurveDrop {
            curve,
            mm: recipe.hem_drop_mm,
        };
        apply(engine, edit, EditLabel::SetHemDrop);
        let edit = Edit::SetHemFan {
            curve,
            deg: Some(deg),
        };
        apply(engine, edit, EditLabel::SetSpread);
    }
    engine.update_graph();
    engine.submit(Command::Edit {
        edit: Edit::SetEase {
            mm: ONE_SHOULDER_EASE_MM,
        },
        gesture: None,
    });
    engine.process();
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.settle();
    OneShoulderLines {
        waist,
        hems,
        necklines,
        darts,
    }
}

/// Directory of the trousers with a fly under `tests/golden/` (M8, `docs/plans/M8-patta.md`, T5).
pub const FLY_GOLDEN_DIR: &str = "pantaloni-patta";
/// The height of their waistband, mm.
pub const FLY_BAND_MM: f64 = 40.0;

/// The trousers of `tests/golden/pantaloni/` (`make_garments` writes them) with the two gestures
/// of the user: "Cerniera" on the centre front, which makes the fly, and a waistband.
///
/// # Panics
/// If there is no such garment, or it does not settle.
pub fn build_fly_trousers() -> Engine {
    use mou_core::Mode;
    let path = golden_dir().join("pantaloni/project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine.submit(Command::SetZip {
        curve: CurveId::CENTRE_FRONT,
        on: true,
        gesture: GestureId(1),
    });
    engine.submit(Command::Edit {
        edit: Edit::SetBand {
            curve: CurveId(0),
            mm: Some(FLY_BAND_MM),
        },
        gesture: None,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    engine
}

/// The two garments with a cascading flounce under `tests/golden/` (M8, `docs/plans/M8-volant.md`,
/// T9): directory, the garment it is put on, its line, and what is asked of it. One takes the
/// place of the hem of a skirt; the other is caught in the side seams of a dress, in a pair.
pub const FLOUNCED: [(&str, &str, CurveId, FlounceSpec); 2] = [
    (
        "gonna-volant",
        GUIDED_GOLDEN_DIR,
        CurveId(1),
        FlounceSpec {
            depth_mm: 50.0,
            fullness: 1.5,
        },
    ),
    (
        "abito-volant",
        DRESS_GOLDEN_DIR,
        CurveId(14),
        FlounceSpec {
            depth_mm: 80.0,
            fullness: 2.0,
        },
    ),
];

/// A garment of [`FLOUNCED`]: the document of the one under it, which is written before, with the
/// gesture of the user.
///
/// # Panics
/// If there is no such garment, or it does not settle, or the flounce does not hold.
pub fn build_flounced(base: &str, curve: CurveId, spec: FlounceSpec) -> Engine {
    use mou_core::Mode;
    let path = golden_dir().join(base).join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let gesture = GestureId(1);
    engine.submit(Command::SetFlounce {
        curve,
        flounce: Some(spec),
        gesture,
    });
    engine.submit(Command::EndGesture { gesture });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    assert!(engine.scene().pattern.flounces().held().is_some(), "{base}");
    engine
}

/// The two garments pulled on by an elastic at the waist under `tests/golden/` (M11,
/// `docs/plans/M11-elastico.md`, T10): directory, and the garment it is put on.
pub const PULLED_ON: [(&str, &str); 2] = [
    ("gonna-elastico", GUIDED_GOLDEN_DIR),
    ("pantaloni-elastico", "pantaloni"),
];
/// Their elastic, mm: the one a tap puts.
pub const PULLED_ON_MM: f64 = 25.0;

/// A garment of [`PULLED_ON`]: the document of the one under it, which is written before, with the
/// gesture of the user.
///
/// # Panics
/// If there is no such garment, or it does not settle, or the elastic does not hold.
pub fn build_pulled_on(base: &str) -> Engine {
    use mou_core::Mode;
    let path = golden_dir().join(base).join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let (curve, mm, gesture) = (CurveId(0), Some(PULLED_ON_MM), GestureId(1));
    engine.submit(Command::SetElastic { curve, mm, gesture });
    engine.submit(Command::EndGesture { gesture });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
    let held = engine.scene().pattern.bands().held_elastics().count();
    assert_eq!(held, 1, "{base}");
    engine
}

/// Directory of the guided skirt under `tests/golden/` (M5-T03, D106).
pub const GUIDED_GOLDEN_DIR: &str = "gonna-guidata";
/// How far the guided skirt goes on below the hip line, mm: dragged down on the table in
/// steps of 5 mm, as long as the skirt of the physical test (`gonna`, `gonna-piega`).
pub const GUIDED_HEM_DROP_MM: u32 = 400;

/// What the guide asks for the guided skirt, in order (M5-T03): every step is one gesture a
/// user who is not a patternmaker can repeat, with nothing to place by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuidedStep {
    /// "Ricalca" on a reference line of the body (`traceReference`), in the lines mode.
    Trace(RefLineKey),
    /// A tap on the zone between the waist and the hip line, in the pieces mode: in front of
    /// the side line (`front`) or behind it. Only where the tap lands is the recipe's: any
    /// point inside the zone makes the same piece.
    Piece { front: bool },
    /// The hem (the traced hip line) dragged down on the table by `mm` (steps of 5 mm; the
    /// recipe: [`GUIDED_HEM_DROP_MM`]).
    Hem { mm: u32 },
    /// The centre back of the back piece tapped on the table and made a seam ("Cucitura"):
    /// the opening of the skirt, where the zip goes.
    CentreBackSeam,
    /// A chip of "Vestibilità" (`setEase`), mm: "Giusta" 5, "Comoda" 10, "Morbida" 20.
    Ease { mm: u32 },
}

/// The guided skirt: the steps the guide asks, after the size (the chips of the sizes) and
/// with the mirror on (the default of a new document).
pub const GUIDED_STEPS: [GuidedStep; 7] = [
    GuidedStep::Trace(RefLineKey::Waist),
    GuidedStep::Trace(RefLineKey::Hips),
    GuidedStep::Trace(RefLineKey::SideL),
    GuidedStep::Piece { front: true },
    GuidedStep::Piece { front: false },
    GuidedStep::Hem {
        mm: GUIDED_HEM_DROP_MM,
    },
    GuidedStep::CentreBackSeam,
];

/// The guided skirt of `tests/golden/gonna-guidata/` (M5-T03, D106) on `engine`, which must be
/// new (the mirror on, on the form) and at [`GOLDEN_SIZE`]: [`GUIDED_STEPS`], each with the
/// command the UI sends for it. Leaves `engine` in the pattern mode.
///
/// # Panics
/// If the engine is not new, or a step is refused.
pub fn build_guided(engine: &mut Engine) {
    build_guided_steps(engine, &GUIDED_STEPS);
}

/// A new engine as a new document is, the mirror on, at [`GOLDEN_SIZE`], with the guided skirt
/// ([`build_guided`]).
pub fn guided_engine() -> Engine {
    let mut engine = Engine::new();
    apply_size(&mut engine, GOLDEN_SIZE, 1);
    build_guided(&mut engine);
    engine
}

/// [`build_guided`] with other steps: for the tests that measure what a step changes.
///
/// # Panics
/// As [`build_guided`].
pub fn build_guided_steps(engine: &mut Engine, steps: &[GuidedStep]) {
    use mou_core::Mode;
    assert!(engine.document().lines.is_empty(), "a new engine");
    assert!(engine.scene().body.on_form(), "a new engine is on the form");
    assert!(engine.document().symmetry, "a new engine has the mirror on");
    let mut hem = None;
    let mut back = None;
    for &step in steps {
        match step {
            GuidedStep::Trace(line) => {
                engine.submit(Command::SetMode { mode: Mode::Lines });
                let before = engine.document().lines.curve_ids().len();
                engine.submit(Command::TraceReference { line });
                engine.process();
                let ids = engine.document().lines.curve_ids();
                assert_eq!(ids.len(), before + 1, "Ricalca {line:?} refused");
                if line == RefLineKey::Hips {
                    hem = ids.last().copied();
                }
                engine.update_graph();
            }
            GuidedStep::Piece { front } => {
                engine.submit(Command::SetMode { mode: Mode::Pieces });
                engine.process();
                // Halfway down from the waist to the hip line, 70 mm from the centre: inside
                // the zone, clear of every line, at every size.
                let body = &engine.scene().body;
                let waist = body.landmark(LandmarkKey::WaistFront).y;
                let hips = lines::line_height(engine, RefLineKey::Hips);
                let half = if front { Half::Front } else { Half::Back };
                let at = seed(engine, 70.0, f32::midpoint(waist, hips), half);
                let id = engine.new_piece_id().expect("ids left");
                let edit = Edit::AddPiece {
                    id,
                    seed: at,
                    name: Box::default(),
                };
                apply(engine, edit, EditLabel::AddPiece);
                if !front {
                    back = Some(id);
                }
                engine.update_graph();
            }
            GuidedStep::Hem { mm } => {
                engine.submit(Command::SetMode {
                    mode: Mode::Pattern,
                });
                engine.process();
                let curve = hem.expect("the hip line traced before the hem");
                let edit = Edit::SetCurveDrop {
                    curve,
                    mm: f64::from(mm),
                };
                apply(engine, edit, EditLabel::SetHemDrop);
                engine.update_graph();
            }
            GuidedStep::CentreBackSeam => {
                engine.submit(Command::SetMode {
                    mode: Mode::Pattern,
                });
                engine.process();
                let edit = Edit::SetEdgeCentre {
                    edge: EdgeKey {
                        piece: back.expect("the back piece made before its centre"),
                        curve: CurveId::CENTRE_BACK,
                    },
                    kind: Some(CentreKind::Seam),
                };
                apply(engine, edit, EditLabel::SetCentre);
                engine.update_graph();
            }
            GuidedStep::Ease { mm } => {
                #[allow(clippy::cast_precision_loss)]
                let mm = mm as f32;
                engine.submit(Command::Edit {
                    edit: Edit::SetEase { mm },
                    gesture: None,
                });
                engine.process();
            }
        }
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.settle();
}

/// Directory of the bodice with a puffed sleeve under `tests/golden/` (M3-T35).
pub const SLEEVE_GOLDEN_DIR: &str = "corpetto-manica";
/// The bodice with the sleeve as traced, beside the golden one: the example "Corpetto con
/// manica" (not a golden garment of its own: the same lines, pieces and ease, no opening).
pub const SLEEVE_TRACED_FILE: &str = "tracciata.json";
/// The ease of the bodice with a sleeve, mm ("Comoda").
pub const SLEEVE_EASE_MM: f32 = 10.0;
/// The crown of the puffed sleeve is opened by this and gathered into the armhole.
pub const SLEEVE_CROWN_RATIO: f64 = 1.4;
/// The hem of the puffed sleeve is opened by this, with "Arriccia" on.
pub const SLEEVE_HEM_RATIO: f64 = 1.6;

/// How the sleeve of the probe (M3-T19) is drawn: as the plan asks, and the fallbacks of
/// its stopping rule.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SleeveRecipe {
    /// How far the node of the armpit (where the armhole, the side seam and the line under
    /// the arm meet) is moved down the side seam of the bodice, mm: 0 at the armpit.
    pub armpit_drop_mm: f32,
    /// The nodes of the armhole closer than this to the node of the armpit are taken away,
    /// so that the soft line turns round the armpit with a larger radius, mm: 0 keeps them.
    pub armhole_clear_mm: f32,
}

/// The bodice of the recipe with a short sleeve (M3-T19): what was drawn and the ids.
pub struct Sleeve {
    pub engine: Engine,
    /// The armhole of the bodice, shared with the crown of the sleeve.
    pub armhole: CurveId,
    /// The ring round the arm, halfway between the armpit and the elbow: the hem.
    pub ring: CurveId,
    /// The line under the arm, from the armpit to the ring: the seam of the sleeve.
    pub underarm: CurveId,
    pub shoulder: NodeId,
    pub armpit: NodeId,
    /// The piece "Manica".
    pub piece: PieceId,
    /// "Davanti" and "Dietro" of the bodice.
    pub bodice: [PieceId; 2],
}

/// The cross-section of the left arm at `along` mm from the shoulder point down the line
/// from the shoulder point to the elbow: its centre (the mean of the vertices of the arm
/// near the plane), the axis, and the unit vector in the plane towards the armpit.
///
/// # Panics
/// If the arm does not cross the plane.
pub fn arm_section(engine: &Engine, along: f32) -> (Vec3A, Vec3A, Vec3A) {
    let body = &engine.scene().body;
    let shoulder = body.landmark(LandmarkKey::ShoulderL);
    let elbow = body.landmark(LandmarkKey::ElbowL);
    let armpit = body.landmark(LandmarkKey::UnderarmL);
    let axis = (elbow - shoulder).normalize();
    let origin = shoulder + axis * along;
    let topo = body.topology();
    let pos = body.positions();
    let (mut sum, mut n) = (Vec3A::ZERO, 0.0_f32);
    for f in 0..topo.face_count() {
        let face = mou_mesh::FaceId(f);
        if !body
            .zone(face)
            .intersects(mou_mesh::body::zones::FaceZone::ARM)
        {
            continue;
        }
        for v in topo.face_vertices(face) {
            let p = pos[v.index()];
            if p.x > 0.0 && (p - origin).dot(axis).abs() < 3.0 {
                sum += p;
                n += 1.0;
            }
        }
    }
    assert!(n > 0.0, "the arm crosses the plane");
    let centre = sum / n;
    let inward = armpit - centre;
    let inward = (inward - axis * inward.dot(axis)).normalize();
    (centre, axis, inward)
}

/// Where the line from the shoulder point to the elbow is `fraction` of the way from the
/// armpit to the elbow, mm from the shoulder point.
pub fn arm_along(engine: &Engine, fraction: f32) -> f32 {
    let body = &engine.scene().body;
    let shoulder = body.landmark(LandmarkKey::ShoulderL);
    let axis = (body.landmark(LandmarkKey::ElbowL) - shoulder).normalize();
    let at = |p: Vec3A| (p - shoulder).dot(axis);
    let (armpit, elbow) = (
        at(body.landmark(LandmarkKey::UnderarmL)),
        at(body.landmark(LandmarkKey::ElbowL)),
    );
    armpit + (elbow - armpit) * fraction
}

/// The point of the arm seen from the centre of its section at `along`, at `angle_deg`
/// round the axis from the side of the armpit.
///
/// # Panics
/// If the ray misses the arm.
pub fn arm_point(engine: &Engine, along: f32, angle_deg: f32) -> Anchor {
    let (centre, axis, inward) = arm_section(engine, along);
    let across = axis.cross(inward);
    let a = angle_deg.to_radians();
    let dir = inward * a.cos() + across * a.sin();
    let hit = engine
        .scene()
        .body
        .raycast(&Ray::new(centre, dir), 400.0)
        .expect("the ray hits the arm");
    anchor(hit.point)
}

/// The golden bodice (on the form of size 44) with a short sleeve drawn with the edits of
/// the engine: the armhole of the bodice is the crown, a soft ring of eight nodes round the
/// arm halfway between the armpit and the elbow is the hem, a soft line under the arm from
/// the armpit to the ring (through the middle of the taut line between them) opens the
/// tube, and the piece "Manica", cut as a mirrored pair, has its seed on the outside of the
/// arm. `recipe` moves the armpit and thins the armhole round it.
pub fn sleeve(recipe: SleeveRecipe) -> Sleeve {
    let mut engine = engine_at_golden_size();
    build(&mut engine, Garment::Bodice);
    sleeve_on(engine, recipe)
}

/// The golden bodice traced for the mirror (`corpetto-piega`: the mirror on, the front on the
/// fold, the back open) with the short sleeve of [`sleeve`] (M3-T34).
pub fn sleeve_folded() -> Sleeve {
    let mut engine = engine_at_golden_size();
    build_folded(&mut engine, Folded::Bodice);
    sleeve_on(engine, SleeveRecipe::default())
}

/// The bodice with a sleeve of `tests/golden/` (M3-T35): [`sleeve_folded`] with an ease of
/// [`SLEEVE_EASE_MM`], in the pattern mode; if `puffed` (the golden `corpetto-manica`), the
/// crown opened by [`SLEEVE_CROWN_RATIO`] and gathered into the armhole, and the hem gathered
/// and opened by [`SLEEVE_HEM_RATIO`] (gathered first, then opened: the opening of a gathered
/// edge is the one T34 checked). Without, the sleeve as traced ([`SLEEVE_TRACED_FILE`]).
pub fn build_sleeve(puffed: bool) -> Sleeve {
    use mou_core::Mode;
    let mut s = sleeve_folded();
    s.engine.submit(Command::Edit {
        edit: Edit::SetEase { mm: SLEEVE_EASE_MM },
        gesture: None,
    });
    s.engine.process();
    s.engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    s.engine.settle();
    if puffed {
        let crown = EdgeKey {
            piece: s.piece,
            curve: s.armhole,
        };
        let hem = EdgeKey {
            piece: s.piece,
            curve: s.ring,
        };
        let edits = [
            Edit::SetEdgeSpread {
                edge: crown,
                ratio: Some(SLEEVE_CROWN_RATIO),
            },
            Edit::SetEdgeGathered {
                edge: hem,
                on: true,
            },
            Edit::SetEdgeSpread {
                edge: hem,
                ratio: Some(SLEEVE_HEM_RATIO),
            },
        ];
        for edit in edits {
            let label = edit.label();
            apply(&mut s.engine, edit, label);
            s.engine.settle();
        }
    }
    s
}

/// The fallbacks of `recipe` on the armhole of the bodice: the node of the armpit moved down
/// the side seam, the nodes of the armhole round it taken away.
fn reshape_armhole(
    engine: &mut Engine,
    recipe: SleeveRecipe,
    armhole: CurveId,
    shoulder: NodeId,
    armpit: NodeId,
) {
    if recipe.armpit_drop_mm > 0.0 {
        let at = engine.document().lines.node(armpit).expect("a node");
        let y = position(engine, at).y - recipe.armpit_drop_mm;
        let side_line = engine.scene().body.ref_line(RefLineKey::SideL).points;
        let index = side_line
            .iter()
            .enumerate()
            .filter(|(_, p)| p.x > 0.0)
            .min_by(|(_, a), (_, b)| (a.y - y).abs().total_cmp(&(b.y - y).abs()))
            .map(|(i, _)| i)
            .expect("the side line");
        let at = lines::line_point(engine, RefLineKey::SideL, index);
        apply(
            engine,
            Edit::MoveNode { id: armpit, at },
            EditLabel::MoveNode,
        );
    }
    if recipe.armhole_clear_mm > 0.0 {
        let at = |engine: &Engine, id: NodeId| {
            position(engine, engine.document().lines.node(id).expect("a node"))
        };
        let pit = at(engine, armpit);
        let nodes = nodes_of(engine, armhole);
        let (keep, gone): (Vec<NodeId>, Vec<NodeId>) = nodes.iter().partition(|&&id| {
            id == armpit || id == shoulder || at(engine, id).distance(pit) > recipe.armhole_clear_mm
        });
        apply(
            engine,
            Edit::SetCurveNodes {
                id: armhole,
                nodes: keep,
            },
            EditLabel::BendLine,
        );
        let mut gone = gone;
        gone.sort_unstable_by_key(|n| n.0);
        gone.dedup();
        for id in gone {
            apply(engine, Edit::RemoveNode { id }, EditLabel::DeleteNode);
        }
    }
}

/// The nodes of curve `id`.
pub(crate) fn nodes_of(engine: &Engine, id: CurveId) -> Vec<NodeId> {
    engine
        .document()
        .lines
        .curve(id)
        .expect("a curve")
        .nodes
        .to_vec()
}

/// Draws the sleeve of [`sleeve`] on `engine`, which has the bodice of the recipe (as a half
/// or traced for the mirror: the lines along the centres are the only ones that differ).
fn sleeve_on(mut engine: Engine, recipe: SleeveRecipe) -> Sleeve {
    let ids = engine.document().lines.curve_ids().to_vec();
    // The lines of the recipe: neckline, shoulder, armhole, side, waist, centres, darts.
    let (shoulder_seam, armhole, side) = (ids[1], ids[2], ids[3]);
    let shoulder = *nodes_of(&engine, shoulder_seam).last().expect("a node");
    let armpit = nodes_of(&engine, side)[0];
    let pieces: Vec<PieceId> = engine.document().pieces.iter().map(|p| p.id).collect();
    reshape_armhole(&mut engine, recipe, armhole, shoulder, armpit);
    engine.update_graph();
    let along = arm_along(&engine, 0.5);
    let ring_nodes: Vec<NodeId> = (0..8)
        .map(|k| {
            #[allow(clippy::cast_precision_loss)]
            let at = arm_point(&engine, along, 45.0 * k as f32);
            lines::add_node(&mut engine, at)
        })
        .collect();
    let mut closed = ring_nodes.clone();
    closed.push(ring_nodes[0]);
    let ring = add_curve(&mut engine, CurveKind::Spline, closed);
    // The line under the arm: soft, through the middle of the taut line.
    let taut = add_curve(
        &mut engine,
        CurveKind::Geodesic,
        vec![armpit, ring_nodes[0]],
    );
    engine.update_graph();
    let middle = {
        let derived = engine.scene().curves.get(taut).expect("derived");
        let points = derived.polyline().points;
        let mut arc = vec![0.0_f32];
        for w in points.windows(2) {
            arc.push(arc[arc.len() - 1] + w[0].distance(w[1]));
        }
        let half = arc[arc.len() - 1] * 0.5;
        let k = arc.iter().position(|&s| s >= half).expect("a middle");
        let body = &engine.scene().body;
        path_point_anchor(body.topology(), &derived.path().path.points[k])
            .expect("a point of the body")
    };
    apply(
        &mut engine,
        Edit::RemoveCurve { id: taut },
        EditLabel::DeleteLine,
    );
    let middle = lines::add_node(&mut engine, middle);
    let underarm = add_curve(
        &mut engine,
        CurveKind::Spline,
        vec![armpit, middle, ring_nodes[0]],
    );
    let seed = arm_point(&engine, arm_along(&engine, 0.25), 180.0);
    let sleeve = add_piece(&mut engine, "Manica", seed);
    engine.update_graph();
    Sleeve {
        engine,
        armhole,
        ring,
        underarm,
        shoulder,
        armpit,
        piece: sleeve,
        bodice: [pieces[0], pieces[1]],
    }
}

/// The piece named "Davanti".
fn front_piece(engine: &Engine) -> PieceId {
    engine
        .document()
        .pieces
        .iter()
        .find(|p| p.name == "Davanti")
        .expect("the front piece")
        .id
}

/// The piece named "Dietro".
fn back_piece(engine: &Engine) -> PieceId {
    engine
        .document()
        .pieces
        .iter()
        .find(|p| p.name == "Dietro")
        .expect("the back piece")
        .id
}

/// Turns a half garment with the mirror off into one traced for the mirror: the lines along
/// the centres of the body go (the middle line closes the zones, and gives the centre), and
/// the nodes they leave on the centre move onto the nearest point of the middle line. `engine`
/// must be settled; the mirror stays as it is.
///
/// # Panics
/// If the garment has not exactly two lines on the centre, or a node is more than 10 mm from
/// the middle line.
pub fn trace_for_mirror(engine: &mut Engine) {
    trace_lines_for_mirror(engine, 2);
}

/// [`trace_for_mirror`] for a garment with `count` lines on the centres (the dress: those of
/// the bodice and of the skirt, which share their nodes at the waist).
///
/// # Panics
/// As [`trace_for_mirror`], with `count` lines on the centre.
fn trace_lines_for_mirror(engine: &mut Engine, count: usize) {
    let centre_lines: Vec<CurveId> = {
        let scene = engine.scene();
        let surface = scene.body.surface();
        scene
            .curves
            .curves()
            .iter()
            .filter(|c| {
                let points = &c.path().path.points;
                !points.is_empty()
                    && points
                        .iter()
                        .all(|p| p.position(surface.topo, surface.pos).x.abs() < 2.0)
            })
            .map(mou_core::DerivedCurve::id)
            .collect()
    };
    assert_eq!(centre_lines.len(), count, "the lines on the centre");
    let mut nodes: Vec<NodeId> = Vec::new();
    for &id in &centre_lines {
        let curve = engine.document().lines.curve(id).expect("a line");
        // A node shared by two lines on the centre (the waist of the dress) moves once.
        for &node in curve.nodes {
            if !nodes.contains(&node) {
                nodes.push(node);
            }
        }
        apply(engine, Edit::RemoveCurve { id }, EditLabel::DeleteLine);
        engine.update_graph();
    }
    for id in nodes {
        let used = engine
            .document()
            .lines
            .curves()
            .any(|c| c.nodes.contains(&id));
        if !used {
            if engine.document().lines.node(id).is_some() {
                apply(engine, Edit::RemoveNode { id }, EditLabel::DeleteLine);
                engine.update_graph();
            }
            continue;
        }
        let at = on_middle_line(engine, node_position(engine, id));
        apply(engine, Edit::MoveNode { id, at }, EditLabel::MoveNode);
        engine.update_graph();
    }
}

fn node_position(engine: &Engine, id: NodeId) -> Vec3A {
    let body = &engine.scene().body;
    let surface = body.surface();
    let at = engine.document().lines.node(id).expect("a node");
    body.surface_point(at)
        .expect("on the body")
        .position(surface.topo, surface.pos)
}

/// The point of the middle line nearest to `p`, as an anchor: inside an edge of the ring, or
/// at a vertex when it is within the snap of one ([`MirrorScene::centre_point`]).
pub(crate) fn on_middle_line(engine: &Engine, p: Vec3A) -> Anchor {
    let scene = engine.scene();
    let topo = scene.body.topology();
    let mirror = &scene.mirror;
    let mut best: Option<(f32, usize, usize, f32)> = None; // distance, centre, segment, along
    for centre in 0..mirror.centre_paths().len() {
        for (k, w) in mirror.polyline(centre).points.windows(2).enumerate() {
            let ab = w[1] - w[0];
            let t = ((p - w[0]).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
            let d = (w[0] + ab * t).distance(p);
            if best.is_none_or(|(b, ..)| d < b) {
                best = Some((d, centre, k, t));
            }
        }
    }
    let (dist, centre, segment, along) = best.expect("a middle line");
    assert!(dist < 10.0, "{dist} mm from the middle line");
    let segment = u32::try_from(segment).expect("a short path");
    let at = mirror
        .centre_point(topo, centre, segment, along)
        .expect("a segment of the centre");
    anchor(at)
}

/// Gives `engine` the tailoring form `amount` (`avatar.form`), with the body brought up to it.
pub fn set_form(engine: &mut Engine, amount: f32) {
    if engine.document().avatar.form.to_bits() != amount.to_bits() {
        engine.submit(Command::Edit {
            edit: Edit::SetForm { amount },
            gesture: None,
        });
        engine.process();
    }
}

fn build_skirt(engine: &mut Engine, scratch: &mut Engine, front: &[WaistDart], back: &[WaistDart]) {
    use LandmarkKey as L;
    use RefLineKey as R;
    // Corners: waist on the centre lines and the side line (landmarks on the waist ring),
    // hip line where it meets the same three lines.
    let waist_front = lines::landmark(engine, L::WaistFront);
    let waist_side = lines::landmark(engine, L::WaistSideL);
    let waist_back = lines::landmark(engine, L::WaistBack);
    let hips_front = nearest_on(engine, R::Hips, R::CenterFront, Half::Front);
    let hips_side = nearest_on(engine, R::Hips, R::SideL, Half::Any);
    let hips_back = nearest_on(engine, R::Hips, R::CenterBack, Half::Back);

    // Darts: each from a point of the waist straight down, towards the hip line. Where
    // they start, in the order of the waist; where they end.
    let mut darts: Vec<(Anchor, Anchor)> = Vec::new();
    for (from, to, half, list) in [
        (L::WaistFront, L::WaistSideL, Half::Front, front),
        (L::WaistSideL, L::WaistBack, Half::Back, back),
    ] {
        assert!(list.windows(2).all(|w| w[0].at < w[1].at), "darts in order");
        for dart in list {
            let start = on_line(engine, RefLineKey::Waist, from, to, dart.at);
            let below = below_on(engine, R::Hips, start, half);
            let end = along_geodesic(scratch, start, below, Along::FromStart(dart.mm));
            darts.push((start, end));
        }
    }

    // Nodes of the corners and darts, then the lines through them.
    let [wf, ws, wb, hf, hs, hb] = [
        waist_front,
        waist_side,
        waist_back,
        hips_front,
        hips_side,
        hips_back,
    ]
    .map(|at| lines::add_node(engine, at));
    let starts: Vec<NodeId> = darts
        .iter()
        .map(|&(start, _)| lines::add_node(engine, start))
        .collect();
    let mut waist = vec![wf];
    waist.extend_from_slice(&starts[..front.len()]);
    waist.push(ws);
    waist.extend_from_slice(&starts[front.len()..]);
    waist.push(wb);
    following(engine, CurveKind::Spline, R::Waist, &waist, false);
    let hem = following(engine, CurveKind::Spline, R::Hips, &[hf, hs, hb], false);
    following(engine, CurveKind::Spline, R::CenterFront, &[wf, hf], false);
    following(engine, CurveKind::Spline, R::CenterBack, &[wb, hb], false);
    following(engine, CurveKind::Geodesic, R::SideL, &[ws, hs], false);
    for (&start, &(_, end)) in starts.iter().zip(&darts) {
        let end = lines::add_node(engine, end);
        add_curve(engine, CurveKind::Geodesic, vec![start, end]);
    }

    // Seeds: below the darts, halfway between the centre and the side, in front and behind.
    let pieces = [
        add_piece(engine, "Davanti", seed(engine, 70.0, 860.0, Half::Front)),
        add_piece(engine, "Dietro", seed(engine, 70.0, 860.0, Half::Back)),
    ];

    // The garment of the physical test: traced on the body it ends at the hip line, so
    // its hem is lengthened to above the knee and has the margin of a hem that is turned
    // up. Both are settings of the document (M2-T24), as a user leaves them on the table.
    for piece in pieces {
        let edge = EdgeKey { piece, curve: hem };
        let edit = Edit::SetEdgeAllowance {
            edge,
            mm: Some(SKIRT_HEM_ALLOWANCE_MM),
        };
        apply(engine, edit, EditLabel::SetAllowance);
    }
    let edit = Edit::SetCurveDrop {
        curve: hem,
        mm: SKIRT_HEM_DROP_MM,
    };
    apply(engine, edit, EditLabel::SetHemDrop);
}

/// The skirt of the circle skirt with the line of its hem `line_mm` below the waist: waist,
/// that line, centre front, centre back and side seam, no dart; pieces "Davanti" and "Dietro"
/// between the waist and the line. Every node of the line is `line_mm` along the taut line
/// from a node of the waist straight down towards the hip line.
fn build_short_skirt(engine: &mut Engine, scratch: &mut Engine, line_mm: f64) -> CurveId {
    use LandmarkKey as L;
    use RefLineKey as R;
    let waist_front = lines::landmark(engine, L::WaistFront);
    let waist_side = lines::landmark(engine, L::WaistSideL);
    let waist_back = lines::landmark(engine, L::WaistBack);
    let [wf, ws, wb] = [waist_front, waist_side, waist_back].map(|at| lines::add_node(engine, at));
    let waist = following(engine, CurveKind::Spline, R::Waist, &[wf, ws, wb], false);
    let waist = Waist::new(waist, [wf, ws, wb]);
    skirt_below(engine, scratch, waist, line_mm, ["Davanti", "Dietro"])
}

/// The waist of a garment: its line and its nodes at the centre front, the side and the centre
/// back.
#[derive(Clone, Copy)]
struct Waist {
    curve: CurveId,
    front: NodeId,
    side: NodeId,
    back: NodeId,
}

impl Waist {
    /// The line `curve` with its nodes at the centre front, the side and the centre back.
    const fn new(curve: CurveId, [front, side, back]: [NodeId; 3]) -> Self {
        Self {
            curve,
            front,
            side,
            back,
        }
    }
}

/// The skirt below `waist`, down to its line `line_mm` below it: that line, centre front,
/// centre back and side seam, the pieces `names` (front, back) between the two lines.
fn skirt_below(
    engine: &mut Engine,
    scratch: &mut Engine,
    waist: Waist,
    line_mm: f64,
    names: [&str; 2],
) -> CurveId {
    use LandmarkKey as L;
    use RefLineKey as R;
    let Waist {
        curve: waist,
        front: wf,
        side: ws,
        back: wb,
    } = waist;
    let waist_front = lines::landmark(engine, L::WaistFront);
    let waist_back = lines::landmark(engine, L::WaistBack);
    // The line below: one node under every node of the waist.
    let waist_nodes = engine
        .document()
        .lines
        .curve(waist)
        .expect("the waist")
        .nodes
        .to_vec();
    let side_at = waist_nodes
        .iter()
        .position(|&n| n == ws)
        .expect("the side on the waist");
    let mut below = Vec::with_capacity(waist_nodes.len());
    for (k, &node) in waist_nodes.iter().enumerate() {
        let from = engine.document().lines.node(node).expect("a node");
        let half = match k.cmp(&side_at) {
            std::cmp::Ordering::Less => Half::Front,
            std::cmp::Ordering::Equal => Half::Any,
            std::cmp::Ordering::Greater => Half::Back,
        };
        let hips = match (k, k == side_at, k + 1 == waist_nodes.len()) {
            (0, ..) => nearest_on(engine, R::Hips, R::CenterFront, Half::Front),
            (_, true, _) => nearest_on(engine, R::Hips, R::SideL, Half::Any),
            (_, _, true) => nearest_on(engine, R::Hips, R::CenterBack, Half::Back),
            _ => below_on(engine, R::Hips, from, half),
        };
        let at = along_geodesic(scratch, from, hips, Along::FromStart(line_mm));
        below.push(lines::add_node(engine, at));
    }
    let (lf, ls, lb) = (below[0], below[side_at], below[below.len() - 1]);
    let hem = add_curve(engine, CurveKind::Spline, below);
    following(engine, CurveKind::Spline, R::CenterFront, &[wf, lf], false);
    following(engine, CurveKind::Spline, R::CenterBack, &[wb, lb], false);
    add_curve(engine, CurveKind::Geodesic, vec![ws, ls]);
    // Seeds halfway down the band, halfway between the centre and the side.
    #[allow(clippy::cast_possible_truncation)]
    let half_band = (line_mm / 2.0) as f32;
    for (name, at, half) in [
        (names[0], waist_front, Half::Front),
        (names[1], waist_back, Half::Back),
    ] {
        let y = position(engine, at).y - half_band;
        add_piece(engine, name, seed(engine, 70.0, y, half));
    }
    hem
}

fn build_bodice(engine: &mut Engine, scratch: &mut Engine) -> Waist {
    use LandmarkKey as L;
    use RefLineKey as R;
    let [
        neck_front,
        neck_side,
        neck_back,
        shoulder,
        underarm,
        waist_front,
        waist_side,
        waist_back,
        apex,
    ] = [
        L::NeckFront,
        L::NeckSideL,
        L::NeckBack,
        L::ShoulderL,
        L::UnderarmL,
        L::WaistFront,
        L::WaistSideL,
        L::WaistBack,
        L::BustApexL,
    ]
    .map(|key| lines::landmark(engine, key));

    // Front darts, both towards the bust point and stopping short of it: one from the waist
    // under it, one from the side seam below the underarm.
    let front_dart = lines::waist_under_bust(engine, true);
    let front_end = along_geodesic(
        scratch,
        front_dart,
        apex,
        Along::BeforeEnd(BUST_CLEARANCE_MM),
    );
    let side_dart = {
        let y = engine.scene().body.landmark(L::UnderarmL).y - SIDE_DART_BELOW_UNDERARM_MM;
        best_on_line(engine, R::SideL, Half::Any, |p| (p.y - y).abs())
    };
    let side_end = along_geodesic(
        scratch,
        side_dart,
        apex,
        Along::BeforeEnd(BUST_CLEARANCE_MM),
    );
    // Back darts, both towards the shoulder blade: one from halfway along the back waist,
    // stopping well below it, one from the middle of the shoulder seam.
    let blade = shoulder_blade(engine);
    let back_dart = on_line(engine, R::Waist, L::WaistSideL, L::WaistBack, 0.5);
    let back_end = along_geodesic(
        scratch,
        back_dart,
        blade,
        Along::BeforeEnd(BLADE_CLEARANCE_MM),
    );
    let shoulder_dart = along_geodesic(scratch, neck_side, shoulder, Along::Fraction(0.5));
    let shoulder_end = along_geodesic(
        scratch,
        shoulder_dart,
        blade,
        Along::FromStart(SHOULDER_DART_MM),
    );

    let [nf, ns, nb, sh, ua, wf, ws, wb, fd, bd, sm, sd] = [
        neck_front,
        neck_side,
        neck_back,
        shoulder,
        underarm,
        waist_front,
        waist_side,
        waist_back,
        front_dart,
        back_dart,
        shoulder_dart,
        side_dart,
    ]
    .map(|at| lines::add_node(engine, at));
    following(engine, CurveKind::Spline, R::NeckBase, &[nf, ns, nb], false);
    // The shoulder seam is straight: a taut line, through the point of it where the dart
    // starts.
    add_curve(engine, CurveKind::Geodesic, vec![ns, sm, sh]);
    following(engine, CurveKind::Spline, R::ArmholeL, &[sh, ua], true);
    following(engine, CurveKind::Geodesic, R::SideL, &[ua, sd, ws], false);
    let waist = following(
        engine,
        CurveKind::Spline,
        R::Waist,
        &[wf, fd, ws, bd, wb],
        false,
    );
    following(engine, CurveKind::Spline, R::CenterFront, &[nf, wf], false);
    following(engine, CurveKind::Spline, R::CenterBack, &[nb, wb], false);
    for (start, end) in [
        (fd, front_end),
        (sd, side_end),
        (bd, back_end),
        (sm, shoulder_end),
    ] {
        let end = lines::add_node(engine, end);
        add_curve(engine, CurveKind::Geodesic, vec![start, end]);
    }

    // Seeds: on the upper chest and the upper back, away from darts and seams.
    let _ = add_piece(engine, "Davanti", seed(engine, 60.0, 1250.0, Half::Front));
    let _ = add_piece(engine, "Dietro", seed(engine, 60.0, 1250.0, Half::Back));
    Waist::new(waist, [wf, ws, wb])
}

/// The fullest point of the left shoulder blade, where the back darts of the bodice point:
/// the point of the back at [`BLADE_AT`] of the way out to the shoulder point and up from
/// the bust line to the nape.
fn shoulder_blade(engine: &Engine) -> Anchor {
    let body = &engine.scene().body;
    let x = body.landmark(LandmarkKey::ShoulderL).x * BLADE_AT.0;
    let low = body.landmark(LandmarkKey::BustApexL).y;
    let high = body.landmark(LandmarkKey::NeckBack).y;
    seed(engine, x, low + (high - low) * BLADE_AT.1, Half::Back)
}

/// Applies a line or piece edit as the tools do.
pub(crate) fn apply(engine: &mut Engine, edit: Edit, label: EditLabel) {
    engine
        .apply_line_edit(edit, None, label)
        .unwrap_or_else(|reason| panic!("a valid edit: {reason:?}"));
}

/// A new soft or taut curve through `nodes`.
pub(crate) fn add_curve(engine: &mut Engine, kind: CurveKind, nodes: Vec<NodeId>) -> CurveId {
    let id = engine.new_curve_id().expect("ids left");
    apply(
        engine,
        Edit::AddCurve { id, kind, nodes },
        EditLabel::DrawLine,
    );
    id
}

/// A piece named `name` with its seed at `seed`, as the piece tool makes it: a new piece,
/// then its name; cut as a mirrored pair, the other half of the garment.
pub(crate) fn add_piece(engine: &mut Engine, name: &str, seed: Anchor) -> PieceId {
    let id = engine.new_piece_id().expect("ids left");
    let edit = Edit::AddPiece {
        id,
        seed,
        name: Box::default(),
    };
    apply(engine, edit, EditLabel::AddPiece);
    let edit = Edit::SetPieceName {
        id,
        name: name.to_owned(),
    };
    apply(engine, edit, EditLabel::RenamePiece);
    let edit = Edit::SetPieceCopies {
        id,
        copies: Copies::MirroredPair,
    };
    apply(engine, edit, EditLabel::SetCopies);
    id
}

/// A piece named `name` with its seed at `seed`, cut once: a piece traced whole, on both
/// sides of the body.
fn add_piece_once(engine: &mut Engine, name: &str, seed: Anchor) -> PieceId {
    let id = engine.new_piece_id().expect("ids left");
    let edit = Edit::AddPiece {
        id,
        seed,
        name: Box::default(),
    };
    apply(engine, edit, EditLabel::AddPiece);
    let edit = Edit::SetPieceName {
        id,
        name: name.to_owned(),
    };
    apply(engine, edit, EditLabel::RenamePiece);
    id
}

/// The point of the body hit by a horizontal ray at `x`, height `y`, from the front or the
/// back.
fn seed(engine: &Engine, x: f32, y: f32, half: Half) -> Anchor {
    let z = if half == Half::Back { -1.0 } else { 1.0 };
    let ray = Ray::new(Vec3A::new(x, y, 1000.0 * z), Vec3A::new(0.0, 0.0, -z));
    let hit = engine
        .scene()
        .body
        .raycast(&ray, f32::INFINITY)
        .expect("the ray hits the body");
    assert!(hit.front_facing, "the seed is on the outside of the body");
    anchor(hit.point)
}

/// A curve of `kind` through `corners` (existing nodes, all on or next to the reference line
/// `key`, in order along it) with new nodes on the line between them, about every
/// [`NODE_STEP_MM`]. `closed` closes the curve after the last corner, also through new
/// nodes.
pub(crate) fn following(
    engine: &mut Engine,
    kind: CurveKind,
    key: RefLineKey,
    corners: &[NodeId],
    closed: bool,
) -> CurveId {
    let body = &engine.scene().body;
    let line = body.ref_line(key);
    let arc = arc_lengths(line.points, line.closed);
    let total = *arc.last().expect("a line has points");
    let mut params: Vec<f32> = corners
        .iter()
        .map(|&id| {
            let at = engine.document().lines.node(id).expect("a node");
            param_of(line.points, line.closed, &arc, position(engine, at))
        })
        .collect();
    // Round a closed line the corners may pass its first point once: from there on they are
    // counted one turn further.
    if line.closed {
        for k in 1..params.len() {
            if params[k] < params[k - 1] {
                params[k] += total;
            }
        }
    }
    let mut spans: Vec<(f32, f32)> = params.windows(2).map(|w| (w[0], w[1])).collect();
    if closed {
        spans.push((params[params.len() - 1], params[0] + total));
    }
    let mut nodes = vec![corners[0]];
    for (k, &(from, to)) in spans.iter().enumerate() {
        assert!(from < to, "{key:?}: corners in order along the line");
        for index in between(&arc, total, from, to) {
            let at = lines::line_point(engine, key, index);
            nodes.push(lines::add_node(engine, at));
        }
        nodes.push(if k + 1 < corners.len() {
            corners[k + 1]
        } else {
            corners[0]
        });
    }
    add_curve(engine, kind, nodes)
}

/// Cumulative arc length at every point of a polyline, plus the total (closing segment
/// included for a closed one) as the last entry.
fn arc_lengths(points: &[Vec3A], closed: bool) -> Vec<f32> {
    let mut arc = Vec::with_capacity(points.len() + 1);
    let mut s = 0.0;
    arc.push(s);
    for w in points.windows(2) {
        s += w[0].distance(w[1]);
        arc.push(s);
    }
    if closed {
        s += points[points.len() - 1].distance(points[0]);
    }
    arc.push(s);
    arc
}

/// Arc length along the polyline of the point of it nearest to `p` (only the points, then
/// the segments next to the nearest one).
fn param_of(points: &[Vec3A], closed: bool, arc: &[f32], p: Vec3A) -> f32 {
    let (best, _) = nearest_segment(points, closed, p);
    let (a, b) = (points[best], points[(best + 1) % points.len()]);
    let along = b - a;
    let t = ((p - a).dot(along) / along.length_squared()).clamp(0.0, 1.0);
    arc[best] + t * (arc[best + 1] - arc[best])
}

/// Index of the segment of a polyline (segment `i` from point `i` to `i + 1`, wrapping if
/// `closed`) nearest to `p`, and the distance; the first one on a tie.
fn nearest_segment(points: &[Vec3A], closed: bool, p: Vec3A) -> (usize, f32) {
    let segments = if closed {
        points.len()
    } else {
        points.len() - 1
    };
    (0..segments)
        .map(|i| {
            (
                i,
                segment_distance(points[i], points[(i + 1) % points.len()], p),
            )
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("a line has points")
}

fn segment_distance(a: Vec3A, b: Vec3A, p: Vec3A) -> f32 {
    let along = b - a;
    let t = ((p - a).dot(along) / along.length_squared().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
    p.distance(a + along * t)
}

/// Indices of the points of a line strictly between the arc lengths `from` and `to` (which
/// may pass `total` on a closed line), about every [`NODE_STEP_MM`], none closer than half a
/// step to either end.
fn between(arc: &[f32], total: f32, from: f32, to: f32) -> Vec<usize> {
    let count = arc.len() - 1;
    // A few hundred mm in steps of tens: small positive counts.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let spans = ((to - from) / NODE_STEP_MM).round().max(1.0) as u16;
    let step = (to - from) / f32::from(spans);
    let mut out = Vec::new();
    for k in 1..spans {
        let target = from + step * f32::from(k);
        let index = (0..count)
            .min_by(|&i, &j| {
                let d = |i: usize| {
                    let s = arc[i];
                    (s - target).abs().min((s + total - target).abs())
                };
                d(i).total_cmp(&d(j))
            })
            .expect("a line has points");
        let s = if arc[index] < from {
            arc[index] + total
        } else {
            arc[index]
        };
        let clear = step * 0.5;
        if s > from + clear && s < to - clear && out.last() != Some(&index) {
            out.push(index);
        }
    }
    out
}

/// Position of an anchor on the current body.
pub(crate) fn position(engine: &Engine, at: Anchor) -> Vec3A {
    let body = &engine.scene().body;
    let surface = body.surface();
    body.surface_point(at)
        .expect("an anchor of the body")
        .position(surface.topo, surface.pos)
}

/// The point of the reference line `on` nearest to the reference line `to`, within `half`:
/// where the two lines cross, as a point of `on` ([`mou_mesh::body::Placer::crossing`]).
pub(crate) fn nearest_on(engine: &Engine, on: RefLineKey, to: RefLineKey, half: Half) -> Anchor {
    let at = engine
        .scene()
        .body
        .placer()
        .crossing(
            on.to_mesh().expect("a line of the asset"),
            to.to_mesh().expect("a line of the asset"),
            half,
        )
        .expect("the lines cross");
    anchor(at)
}

/// The point of the reference line `on`, within `half`, with the same `x` as `from`: where a
/// vertical line through it meets `on`.
pub(crate) fn below_on(engine: &Engine, on: RefLineKey, from: Anchor, half: Half) -> Anchor {
    let x = position(engine, from).x;
    best_on_line(engine, on, half, |p| (p.x - x).abs())
}

/// The point of the reference line `key`, within `half`, that minimises `cost`, as an anchor
/// exactly on the line ([`mou_mesh::body::Placer::best_on_line`]).
fn best_on_line(
    engine: &Engine,
    key: RefLineKey,
    half: Half,
    cost: impl Fn(Vec3A) -> f32,
) -> Anchor {
    let at = engine
        .scene()
        .body
        .placer()
        .best_on_line(key.to_mesh().expect("a line of the asset"), half, cost)
        .expect("the line has a point in that half");
    anchor(at)
}

/// The point of the reference line `key` at `fraction` of the way, along the line, from the
/// landmark `from` to the landmark `to` (both on the line; round a closed one, `from` first
/// the way the line runs): a point of the line ([`mou_mesh::body::Placer::on_ref_line`]).
pub(crate) fn on_line(
    engine: &Engine,
    key: RefLineKey,
    from: LandmarkKey,
    to: LandmarkKey,
    fraction: f32,
) -> Anchor {
    let at = engine
        .scene()
        .body
        .placer()
        .on_ref_line(
            key.to_mesh().expect("a line of the asset"),
            from.to_mesh(),
            to.to_mesh(),
            fraction,
        )
        .expect("the landmarks are on the line");
    anchor(at)
}

/// The point of the taut line from `from` to `to`, measured as `along` says, on the body of
/// `scratch` (an engine at the golden size used only for this; [`TautPlacer::point_along`]).
pub(crate) fn along_geodesic(
    scratch: &mut Engine,
    from: Anchor,
    to: Anchor,
    along: Along,
) -> Anchor {
    let body = &scratch.scene().body;
    let point = |at: Anchor| body.surface_point(at).expect("an anchor of the body");
    let at = TautPlacer::new(body.topology())
        .point_along(&body.surface(), point(from), point(to), along)
        .unwrap_or_else(|| panic!("the point is on the taut line: {along:?}"));
    anchor(at)
}

// ---------------------------------------------------------------------------------------
// The command line.

struct Args {
    out: PathBuf,
    png: Option<PathBuf>,
}

const USAGE: &str = "usage: make_golden [--out DIR] [--png DIR]";

fn parse_args() -> Result<Args, String> {
    let mut out = golden_dir();
    let mut png = None;
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--out" => out = PathBuf::from(value()?),
            "--png" => png = Some(PathBuf::from(value()?)),
            "-h" | "--help" => return Err(USAGE.into()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(Args { out, png })
}

#[allow(dead_code)]
fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(msg) => {
            eprintln!("{msg}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args) -> Result<(), String> {
    for garment in Garment::ALL {
        let mut engine = engine_at_golden_size();
        build(&mut engine, garment);
        write_project(args, garment.dir(), &mut engine)?;
        if let Some(png) = &args.png {
            #[cfg(feature = "gpu")]
            render::pngs(garment, png)?;
            #[cfg(not(feature = "gpu"))]
            return Err(format!("--png {} needs the gpu feature", png.display()));
        }
    }
    for garment in Folded::ALL {
        let mut engine = engine_at_golden_size();
        build_folded(&mut engine, garment);
        write_project(args, garment.dir(), &mut engine)?;
    }
    let mut engine = engine_at_golden_size();
    build_wheel(&mut engine, WHEEL_GOLDEN);
    write_project(args, WHEEL_GOLDEN_DIR, &mut engine)?;
    let mut traced = build_sleeve(false);
    write_file(
        args,
        SLEEVE_GOLDEN_DIR,
        SLEEVE_TRACED_FILE,
        &mut traced.engine,
    )?;
    let mut puffed = build_sleeve(true);
    write_project(args, SLEEVE_GOLDEN_DIR, &mut puffed.engine)?;
    let mut engine = engine_at_golden_size();
    build_dress(&mut engine);
    write_project(args, DRESS_GOLDEN_DIR, &mut engine)?;
    let mut blouse = build_blouse();
    write_project(args, BLOUSE_GOLDEN_DIR, &mut blouse.engine)?;
    let mut engine = engine_at_golden_size();
    build_shirt_dress(&mut engine);
    write_project(args, SHIRT_DRESS_GOLDEN_DIR, &mut engine)?;
    let mut engine = guided_engine();
    write_project(args, GUIDED_GOLDEN_DIR, &mut engine)?;
    let mut engine = engine_at_golden_size();
    build_one_shoulder(&mut engine);
    write_project(args, ONE_SHOULDER_GOLDEN_DIR, &mut engine)?;
    write_project(args, FLY_GOLDEN_DIR, &mut build_fly_trousers())?;
    for (dir, base, curve, spec) in FLOUNCED {
        write_project(args, dir, &mut build_flounced(base, curve, spec))?;
    }
    for (dir, base) in PULLED_ON {
        write_project(args, dir, &mut build_pulled_on(base))?;
    }
    Ok(())
}

/// Writes the document of `engine` as `<out>/<dir>/project.json` and prints its lengths.
fn write_project(args: &Args, dir: &str, engine: &mut Engine) -> Result<(), String> {
    write_file(args, dir, "project.json", engine)
}

/// Writes the document of `engine` as `<out>/<dir>/<name>` and prints its lengths.
fn write_file(args: &Args, dir: &str, name: &str, engine: &mut Engine) -> Result<(), String> {
    let dir = args.out.join(dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = dir.join(name);
    std::fs::write(&file, document_json(engine.document()))
        .map_err(|e| format!("{}: {e}", file.display()))?;
    println!("wrote {}", file.display());
    print_lengths(engine);
    Ok(())
}

/// Prints the length of every curve at every size of [`CHECK_SIZES`].
fn print_lengths(engine: &mut Engine) {
    let ids = engine.document().lines.curve_ids().to_vec();
    let mut rows = vec![String::new(); ids.len()];
    for (k, &size) in CHECK_SIZES.iter().enumerate() {
        apply_size(engine, size, 100 + u32::try_from(k).expect("three sizes"));
        for (row, id) in rows.iter_mut().zip(&ids) {
            let curve = engine.scene().curves.get(*id).expect("derived");
            write!(row, "  {size}: {:6.1}", curve.length_mm()).expect("a string");
        }
    }
    for (row, id) in rows.iter().zip(&ids) {
        let nodes = engine
            .document()
            .lines
            .curve(*id)
            .expect("a curve")
            .nodes
            .len();
        println!("  curve {:2} ({nodes:2} nodes) mm{row}", id.0);
    }
}

#[cfg(feature = "gpu")]
pub(crate) mod render {
    //! Control images: the garment on the body at the smallest, the reference and the largest
    //! size, from the front, the left and the back, framed on the torso, in the pieces mode:
    //! the pieces in their colours.

    use std::fs::File;
    use std::io::{BufWriter, Write};
    use std::path::Path;

    use glam::Vec3;
    use mou_core::{App, Command, Mode, ViewPreset};
    use mou_render::wgpu;
    use mou_render::{FrameTarget, Gpu, GpuRequest, OffscreenTarget, PhysicalSize};

    use super::{Garment, PNG_SIZE, apply_size, build};

    pub fn pngs(garment: Garment, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let size = PhysicalSize::new(PNG_SIZE.0, PNG_SIZE.1);
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let gpu = pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default()))
            .map_err(|e| e.to_string())?;
        for taglia in [38, super::GOLDEN_SIZE, 54] {
            let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, size));
            let mut app = App::new(gpu.clone(), target, size);
            apply_size(app.engine_mut(), super::GOLDEN_SIZE, 1);
            build(app.engine_mut(), garment);
            apply_size(app.engine_mut(), taglia, 2);
            app.engine_mut()
                .submit(Command::SetMode { mode: Mode::Pieces });
            for (view, name) in [
                (ViewPreset::Front, "front"),
                (ViewPreset::Left, "left"),
                (ViewPreset::Back, "back"),
            ] {
                app.engine_mut().submit(Command::CameraView { view });
                settle(&mut app)?;
                // Zoom on the garment: closer, then the middle of its height to the middle
                // of the image.
                let middle = match garment {
                    Garment::Skirt => Vec3::new(0.0, 930.0, 60.0),
                    Garment::Bodice => Vec3::new(0.0, 1180.0, 60.0),
                };
                let centre = app.engine().viewport().size_css() * 0.5;
                app.engine_mut().submit(Command::CameraZoom {
                    factor: 3.5,
                    x_px: centre.x,
                    y_px: centre.y,
                });
                settle(&mut app)?;
                let engine = app.engine_mut();
                let camera = engine.camera();
                let viewport = engine.viewport();
                let view_proj = camera.proj(viewport.aspect()) * camera.view();
                let (at, _) = mou_math::project_to_px(view_proj, middle, viewport.size_css())
                    .ok_or("the garment is in front of the camera")?;
                engine.submit(Command::CameraPan {
                    dx_px: 0.0,
                    dy_px: centre.y - at.y,
                });
                let out = dir.join(format!("{}-{taglia}-{name}.png", garment.dir()));
                draw(&mut app, &gpu, size, &out)?;
                println!("wrote {}", out.display());
            }
        }
        Ok(())
    }

    fn draw(app: &mut App, gpu: &Gpu, size: PhysicalSize, out: &Path) -> Result<(), String> {
        settle(app)?;
        let FrameTarget::Offscreen(target) = app.target() else {
            unreachable!("offscreen target")
        };
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        target.copy_to_readback(&mut encoder);
        gpu.queue.submit([encoder.finish()]);
        let pixels = pollster::block_on(target.read_pixels(gpu)).map_err(|e| e.to_string())?;
        write_png(out, size, &pixels).map_err(|e| format!("{}: {e}", out.display()))
    }

    /// Draws frames until the curves are exact on the current body and a frame is drawn.
    fn settle(app: &mut App) -> Result<(), String> {
        let mut t = 0.0;
        loop {
            let outcome = app.frame(t);
            if let Some(json) = outcome.update_json
                && json.contains("commandRejected")
            {
                return Err(format!("a command was rejected: {json}"));
            }
            let rendered = outcome.rendered;
            if app.engine().curves_pending() == 0 && rendered {
                break;
            }
            t += 16.0;
            if t > 60_000.0 {
                return Err("the frame was not drawn".into());
            }
        }
        Ok(())
    }

    /// RGBA8 pixels as a PNG with stored deflate blocks, as `examples/snapshot.rs` writes
    /// them.
    pub(crate) fn write_png(path: &Path, size: PhysicalSize, rgba: &[u8]) -> std::io::Result<()> {
        let row = size.width as usize * 4;
        let mut raw = Vec::with_capacity((row + 1) * size.height as usize);
        for line in rgba.chunks_exact(row) {
            raw.push(0);
            raw.extend_from_slice(line);
        }
        let mut zlib = vec![0x78, 0x01];
        let mut blocks = raw.chunks(0xffff).peekable();
        while let Some(block) = blocks.next() {
            zlib.push(u8::from(blocks.peek().is_none()));
            let len = u16::try_from(block.len()).expect("block of at most 65535 bytes");
            zlib.extend_from_slice(&len.to_le_bytes());
            zlib.extend_from_slice(&(!len).to_le_bytes());
            zlib.extend_from_slice(block);
        }
        zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&size.width.to_be_bytes());
        ihdr.extend_from_slice(&size.height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        let mut file = BufWriter::new(File::create(path)?);
        file.write_all(b"\x89PNG\r\n\x1a\n")?;
        chunk(&mut file, *b"IHDR", &ihdr)?;
        chunk(&mut file, *b"sRGB", &[0])?;
        chunk(&mut file, *b"IDAT", &zlib)?;
        chunk(&mut file, *b"IEND", &[])?;
        file.flush()
    }

    fn chunk(out: &mut impl Write, kind: [u8; 4], data: &[u8]) -> std::io::Result<()> {
        let len = u32::try_from(data.len()).map_err(std::io::Error::other)?;
        out.write_all(&len.to_be_bytes())?;
        out.write_all(&kind)?;
        out.write_all(data)?;
        let mut crc = crc32_update(0xffff_ffff, &kind);
        crc = crc32_update(crc, data);
        out.write_all(&(!crc).to_be_bytes())
    }

    fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
        for &byte in data {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        crc
    }

    fn adler32(data: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for chunk in data.chunks(5552) {
            for &byte in chunk {
                a += u32::from(byte);
                b += a;
            }
            a %= 65_521;
            b %= 65_521;
        }
        (b << 16) | a
    }
}
