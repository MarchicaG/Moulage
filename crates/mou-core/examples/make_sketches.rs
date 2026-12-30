//! The reference garments written as sketches (M6-T04): what the model would answer for each,
//! made from the recipes of `make_golden.rs` with only what a sketch can say (landmarks,
//! fractions of reference lines, crossings, points along taut lines; `docs/plans/M6.md` §3),
//! and written to `tests/sketches/<garment>.json` as answers of the model.
//!
//! ```text
//! cargo run -p mou-core --release --example make_sketches                 # writes tests/sketches/
//! cargo run -p mou-core --release --example make_sketches -- --out DIR    # writes elsewhere
//! ```
//!
//! Six of the garments of `tests/golden/` and the one-shoulder dress; `corpetto-manica` (a
//! sleeve) and `gonna-guidata` (the steps of the guide, the same skirt as `gonna-piega`) are
//! not among them. The numbers are those of the recipes; where a recipe places a point in a
//! way a sketch cannot (a ray at a height, straight below a point, the waist under the bust
//! point) the sketch says the nearest thing it can, and the garment it gives is checked
//! against the tolerances of the golden ones by `tests/sketch_plan.rs`, which also checks
//! that the files are what this writes.
//!
//! The file is also included as a module by `tests/sketch_plan.rs` and by the benchmarks.

#[allow(dead_code)]
#[path = "make_golden.rs"]
pub mod make_golden;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use make_golden::{
    BACK_DART_AT, BLADE_ALONG, BLADE_CLEARANCE_MM, BODICE_SEED_AT, BUST_CLEARANCE_MM,
    DRESS_EASE_MM, FRONT_DART_AT, Folded, NECKLINE_BELOW_NECK_MM, ONE_SHOULDER,
    ONE_SHOULDER_EASE_MM, SHOULDER_DART_MM, SIDE_DART_AT, SKIRT_BACK_DARTS, SKIRT_HEM_DROP_MM,
    STRAP_AT, WHEEL_GOLDEN, WHEEL_HEM_DROP_MM, WHEEL_LINE_MM,
};
use mou_core::sketch::{
    Along, AnswerKind, DartTarget, HemTo, PointAt, Sketch, SketchAnswer, SketchCentre, SketchDart,
    SketchHem, SketchLine, SketchPiece, SketchPoint, SketchSide, Wheel,
};
use mou_core::{CentreKind, LandmarkKey as L, RefLineKey as R};

/// The garments, by the name of their file under `tests/sketches/` (the folder of the golden
/// one under `tests/golden/`).
pub const SKETCHES: [&str; 7] = [
    "gonna",
    "corpetto",
    "gonna-piega",
    "corpetto-piega",
    "gonna-ruota",
    "abito",
    "abito-monospalla",
];

/// The back dart of the skirt stops this far above the hip line, mm: 180 mm long at size 44,
/// the hip line about 210 mm below the waist there (`tests/golden/README.md`).
pub const SKIRT_DART_STOP_MM: u32 = 30;

/// `tests/sketches/` of the repository.
pub fn sketches_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/sketches")
}

/// The sketch of the garment `name` (one of [`SKETCHES`]), as the model answers it.
///
/// # Panics
/// For a name that is not one of them.
pub fn answer(name: &str) -> SketchAnswer {
    let sketch = match name {
        "gonna" => skirt(false),
        "corpetto" => bodice(false).finish(0),
        "gonna-piega" => skirt(true),
        "corpetto-piega" => bodice(true).finish(0),
        "gonna-ruota" => wheel_skirt(),
        "abito" => dress(),
        "abito-monospalla" => one_shoulder(),
        _ => panic!("no sketch {name}"),
    };
    SketchAnswer {
        answer: AnswerKind::Draw,
        sketch: Some(sketch),
        reason: None,
    }
}

/// The answer as written in `tests/sketches/<name>.json`: pretty JSON, one final newline.
///
/// # Panics
/// Never: an answer always serializes.
pub fn answer_json(answer: &SketchAnswer) -> String {
    let mut json = serde_json::to_string_pretty(answer).expect("an answer serializes");
    json.push('\n');
    json
}

/// A sketch being written.
struct Draft {
    symmetric: bool,
    points: Vec<SketchPoint>,
    lines: Vec<SketchLine>,
    darts: Vec<SketchDart>,
    pieces: Vec<SketchPiece>,
    hems: Vec<SketchHem>,
    centres: Vec<SketchCentre>,
}

impl Draft {
    fn new(symmetric: bool) -> Self {
        Self {
            symmetric,
            points: Vec::new(),
            lines: Vec::new(),
            darts: Vec::new(),
            pieces: Vec::new(),
            hems: Vec::new(),
            centres: Vec::new(),
        }
    }

    fn finish(self, ease_mm: u32) -> Sketch {
        Sketch {
            symmetric: self.symmetric,
            ease_mm,
            points: self.points,
            lines: self.lines,
            darts: self.darts,
            pieces: self.pieces,
            hems: self.hems,
            centres: self.centres,
        }
    }

    fn point(&mut self, id: &str, at: PointAt) {
        self.points.push(SketchPoint {
            id: id.to_owned(),
            at,
        });
    }

    fn landmark(&mut self, id: &str, key: L) {
        self.point(id, PointAt::Landmark { key });
    }

    fn on_line(&mut self, id: &str, line: R, from: L, to: L, t: f32) {
        let t = f64::from(t);
        self.point(id, PointAt::OnLine { line, from, to, t });
    }

    fn cross(&mut self, id: &str, a: R, b: R) {
        self.point(id, PointAt::Cross { a, b });
    }

    fn toward(&mut self, id: &str, from: &str, to: &str, along: Along) {
        let (from, to) = (from.to_owned(), to.to_owned());
        self.point(id, PointAt::Toward { from, to, along });
    }

    fn fraction(&mut self, id: &str, from: &str, to: &str, t: f64) {
        self.toward(id, from, to, Along::Fraction { t });
    }

    fn mm(&mut self, id: &str, from: &str, to: &str, mm: f64) {
        self.toward(id, from, to, Along::Mm { mm: whole_mm(mm) });
    }

    fn trace(&mut self, id: &str, line: R, ends: Option<(&str, &str)>) {
        let (from, to) = ends.map_or((None, None), |(a, b)| {
            (Some(a.to_owned()), Some(b.to_owned()))
        });
        self.lines.push(SketchLine::Trace {
            id: id.to_owned(),
            line,
            from,
            to,
        });
    }

    fn soft(&mut self, id: &str, through: &[&str]) {
        let through = through.iter().map(|&s| s.to_owned()).collect();
        self.lines.push(SketchLine::Soft {
            id: id.to_owned(),
            through,
        });
    }

    fn taut(&mut self, id: &str, through: &[&str]) {
        let through = through.iter().map(|&s| s.to_owned()).collect();
        self.lines.push(SketchLine::Taut {
            id: id.to_owned(),
            through,
        });
    }

    fn dart(&mut self, from: &str, toward: DartTarget, stop_mm: f64) {
        self.darts.push(SketchDart {
            from: from.to_owned(),
            toward,
            stop_mm: whole_mm(stop_mm),
        });
    }

    fn piece(&mut self, id: &str, inside: &str) {
        self.pieces.push(SketchPiece {
            id: id.to_owned(),
            inside: inside.to_owned(),
            // A half garment without the mirror is cut twice; with the mirror the copy is
            // the mirror's.
            mirrored: false,
        });
    }

    fn hem(&mut self, line: &str, mm: f64, wheel: Option<Wheel>) {
        self.hems.push(SketchHem {
            line: line.to_owned(),
            to: HemTo::Mm { mm: whole_mm(mm) },
            wheel,
        });
    }

    fn centre(&mut self, piece: &str, side: SketchSide, kind: CentreKind) {
        self.centres.push(SketchCentre {
            piece: piece.to_owned(),
            side,
            kind,
        });
    }

    /// Every piece cut twice, the second in mirror: the half garments without the mirror.
    fn mirrored(mut self) -> Self {
        for piece in &mut self.pieces {
            piece.mirrored = true;
        }
        self
    }
}

/// Whole millimetres of a length of a recipe.
fn whole_mm(mm: f64) -> u32 {
    assert!(
        mm >= 0.0 && mm.fract() == 0.0 && mm <= f64::from(u32::MAX),
        "{mm} is not whole mm"
    );
    // Checked just above.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let mm = mm as u32;
    mm
}

/// A dart towards a landmark.
const fn to_landmark(key: L) -> DartTarget {
    DartTarget::Landmark { key }
}

/// A dart towards a point of the sketch.
fn to_point(id: &str) -> DartTarget {
    DartTarget::Point {
        point: id.to_owned(),
    }
}

/// The skirt (`gonna`, and with the mirror `gonna-piega`): waist, hip line, side seam and,
/// without the mirror, the centre front and back; the back dart from the middle of the back
/// waist towards the hip line below it; the hem lengthened by [`SKIRT_HEM_DROP_MM`].
fn skirt(symmetric: bool) -> Sketch {
    let mut d = Draft::new(symmetric);
    d.landmark("waistFront", L::WaistFront);
    d.landmark("waistSide", L::WaistSideL);
    d.landmark("waistBack", L::WaistBack);
    d.cross("hipsFront", R::Hips, R::CenterFront);
    d.cross("hipsSide", R::Hips, R::SideL);
    d.cross("hipsBack", R::Hips, R::CenterBack);
    let dart = SKIRT_BACK_DARTS[0];
    d.on_line("dart", R::Waist, L::WaistSideL, L::WaistBack, dart.at);
    d.fraction("dartBelow", "hipsSide", "hipsBack", f64::from(dart.at));
    // Inside each piece, away from the dart.
    d.fraction("inFront", "waistFront", "hipsSide", 0.5);
    d.fraction("inBack", "waistBack", "hipsSide", 0.25);
    d.trace("waist", R::Waist, Some(("waistFront", "waistBack")));
    d.trace("hem", R::Hips, Some(("hipsFront", "hipsBack")));
    if !symmetric {
        d.trace(
            "centreFront",
            R::CenterFront,
            Some(("waistFront", "hipsFront")),
        );
        d.trace("centreBack", R::CenterBack, Some(("waistBack", "hipsBack")));
    }
    d.trace("side", R::SideL, Some(("waistSide", "hipsSide")));
    d.dart("dart", to_point("dartBelow"), f64::from(SKIRT_DART_STOP_MM));
    d.piece("front", "inFront");
    d.piece("back", "inBack");
    d.hem("hem", SKIRT_HEM_DROP_MM, None);
    if symmetric {
        d.centre("back", SketchSide::Back, Folded::Skirt.centre_back());
        d.finish(0)
    } else {
        d.mirrored().finish(0)
    }
}

/// The bodice (`corpetto`, and with the mirror `corpetto-piega`): neckline, shoulder seam,
/// armhole, side seam, waist and, without the mirror, the centre front and back; two darts
/// towards the bust point and two towards the shoulder blade.
fn bodice(symmetric: bool) -> Draft {
    let mut d = Draft::new(symmetric);
    d.landmark("neckFront", L::NeckFront);
    d.landmark("neckSide", L::NeckSideL);
    d.landmark("neckBack", L::NeckBack);
    d.landmark("shoulder", L::ShoulderL);
    d.landmark("underarm", L::UnderarmL);
    d.landmark("waistFront", L::WaistFront);
    d.landmark("waistSide", L::WaistSideL);
    d.landmark("waistBack", L::WaistBack);
    d.on_line(
        "frontDart",
        R::Waist,
        L::WaistFront,
        L::WaistSideL,
        FRONT_DART_AT,
    );
    d.on_line(
        "sideDart",
        R::SideL,
        L::UnderarmL,
        L::WaistSideL,
        SIDE_DART_AT,
    );
    d.on_line(
        "backDart",
        R::Waist,
        L::WaistSideL,
        L::WaistBack,
        BACK_DART_AT,
    );
    d.fraction("shoulderDart", "neckSide", "shoulder", 0.5);
    d.fraction("blade", "neckBack", "underarm", BLADE_ALONG);
    d.mm("shoulderDartTip", "shoulderDart", "blade", SHOULDER_DART_MM);
    // Inside each piece: the upper chest and the upper back, above the darts.
    d.fraction("inFront", "neckFront", "underarm", BODICE_SEED_AT);
    d.fraction("inBack", "neckBack", "underarm", BLADE_ALONG / 2.0);
    d.trace("neckline", R::NeckBase, Some(("neckFront", "neckBack")));
    d.taut("shoulderSeam", &["neckSide", "shoulderDart", "shoulder"]);
    d.trace("armhole", R::ArmholeL, None);
    d.trace("side", R::SideL, Some(("underarm", "waistSide")));
    d.trace("waist", R::Waist, Some(("waistFront", "waistBack")));
    if !symmetric {
        d.trace(
            "centreFront",
            R::CenterFront,
            Some(("neckFront", "waistFront")),
        );
        d.trace("centreBack", R::CenterBack, Some(("neckBack", "waistBack")));
    }
    d.dart("frontDart", to_landmark(L::BustApexL), BUST_CLEARANCE_MM);
    d.dart("sideDart", to_landmark(L::BustApexL), BUST_CLEARANCE_MM);
    d.dart("backDart", to_point("blade"), BLADE_CLEARANCE_MM);
    d.dart("shoulderDart", to_point("shoulderDartTip"), 0.0);
    d.piece("front", "inFront");
    d.piece("back", "inBack");
    if symmetric {
        d.centre("back", SketchSide::Back, Folded::Bodice.centre_back());
        d
    } else {
        d.mirrored()
    }
}

/// How far below the waist the line of the hem of the circle skirt is, mm.
fn wheel_line_mm() -> f64 {
    WHEEL_LINE_MM.expect("the line of the circle skirt below the waist")
}

/// The skirt below the waist of `d` down to its line [`WHEEL_LINE_MM`] below it, with the
/// mirror: points of that line under the centre front, the dart points `front` and `back` of
/// the waist, the side and the centre back; the line, the side seam and the pieces
/// `pieces`, the hem lengthened and opened to half a circle, the centre back a seam.
fn skirt_below(d: &mut Draft, front: &str, back: &str, pieces: [&str; 2]) {
    let line_mm = wheel_line_mm();
    d.cross("hipsFront", R::Hips, R::CenterFront);
    d.cross("hipsSide", R::Hips, R::SideL);
    d.cross("hipsBack", R::Hips, R::CenterBack);
    d.fraction(
        "hipsFrontMid",
        "hipsFront",
        "hipsSide",
        f64::from(FRONT_DART_AT),
    );
    d.fraction(
        "hipsBackMid",
        "hipsSide",
        "hipsBack",
        f64::from(BACK_DART_AT),
    );
    for (id, from, to) in [
        ("lineFront", "waistFront", "hipsFront"),
        ("lineFrontMid", front, "hipsFrontMid"),
        ("lineSide", "waistSide", "hipsSide"),
        ("lineBackMid", back, "hipsBackMid"),
        ("lineBack", "waistBack", "hipsBack"),
    ] {
        d.mm(id, from, to, line_mm);
    }
    d.mm("inSkirtFront", front, "lineFrontMid", line_mm / 2.0);
    d.mm("inSkirtBack", back, "lineBackMid", line_mm / 2.0);
    d.soft(
        "hem",
        &[
            "lineFront",
            "lineFrontMid",
            "lineSide",
            "lineBackMid",
            "lineBack",
        ],
    );
    d.taut("skirtSide", &["waistSide", "lineSide"]);
    d.piece(pieces[0], "inSkirtFront");
    d.piece(pieces[1], "inSkirtBack");
    d.hem(
        "hem",
        WHEEL_HEM_DROP_MM,
        Some(wheel(WHEEL_GOLDEN.wheel_deg())),
    );
    d.centre(pieces[1], SketchSide::Back, CentreKind::Seam);
}

/// The circle skirt (`gonna-ruota`): the waist and the skirt below it, half a circle.
fn wheel_skirt() -> Sketch {
    let mut d = Draft::new(true);
    d.landmark("waistFront", L::WaistFront);
    d.landmark("waistSide", L::WaistSideL);
    d.landmark("waistBack", L::WaistBack);
    d.on_line("waistFrontMid", R::Waist, L::WaistFront, L::WaistSideL, 0.5);
    d.on_line("waistBackMid", R::Waist, L::WaistSideL, L::WaistBack, 0.5);
    d.trace("waist", R::Waist, Some(("waistFront", "waistBack")));
    skirt_below(&mut d, "waistFrontMid", "waistBackMid", ["front", "back"]);
    d.finish(0)
}

/// The dress (`abito`): the bodice of `corpetto-piega` and below its waist the skirt of
/// `gonna-ruota`, the centre back a seam on both.
fn dress() -> Sketch {
    let mut d = bodice(true);
    d.centres.clear();
    d.centre("back", SketchSide::Back, CentreKind::Seam);
    skirt_below(&mut d, "frontDart", "backDart", ["skirtFront", "skirtBack"]);
    // Whole mm of a short list.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    d.finish(DRESS_EASE_MM as u32)
}

/// The turn of a wheel, degrees, as a sketch says it.
fn wheel(deg: f64) -> Wheel {
    [
        (90.0, Wheel::Quarter),
        (180.0, Wheel::Half),
        (270.0, Wheel::ThreeQuarters),
        (360.0, Wheel::Full),
    ]
    .into_iter()
    .find(|&(turn, _)| (turn - deg).abs() < 1e-9)
    .map_or_else(|| panic!("no wheel of {deg}°"), |(_, wheel)| wheel)
}

/// The one-shoulder dress (`abito-monospalla`, M6-T01): its recipe point by point
/// (`docs/plans/M6-note.md`, "Da M6-T01").
#[allow(clippy::too_many_lines)]
fn one_shoulder() -> Sketch {
    let mut d = Draft::new(false);
    for (id, key) in [
        ("neckFront", L::NeckFront),
        ("neckBack", L::NeckBack),
        ("shoulder", L::ShoulderL),
        ("underarmL", L::UnderarmL),
        ("underarmR", L::UnderarmR),
        ("waistFront", L::WaistFront),
        ("waistSideL", L::WaistSideL),
        ("waistBack", L::WaistBack),
        ("waistSideR", L::WaistSideR),
    ] {
        d.landmark(id, key);
    }
    // On the shoulder line rather than on the taut line from the side of the neck (as the
    // recipe): the same point within a hair, and one point fewer than the 40 of a sketch.
    #[allow(clippy::cast_possible_truncation)]
    let strap_at = STRAP_AT as f32;
    d.on_line(
        "strap",
        R::ShoulderLineL,
        L::NeckSideL,
        L::ShoulderL,
        strap_at,
    );
    d.mm(
        "necklineFront",
        "neckFront",
        "waistFront",
        NECKLINE_BELOW_NECK_MM[0],
    );
    d.mm(
        "necklineBack",
        "neckBack",
        "waistBack",
        NECKLINE_BELOW_NECK_MM[1],
    );
    // The mouths of the darts. The waist runs from the centre front to the left side, the
    // centre back and the right side.
    d.on_line(
        "frontDartL",
        R::Waist,
        L::WaistFront,
        L::WaistSideL,
        FRONT_DART_AT,
    );
    d.on_line(
        "frontDartR",
        R::Waist,
        L::WaistSideR,
        L::WaistFront,
        1.0 - FRONT_DART_AT,
    );
    d.on_line(
        "backDartL",
        R::Waist,
        L::WaistSideL,
        L::WaistBack,
        BACK_DART_AT,
    );
    d.on_line(
        "backDartR",
        R::Waist,
        L::WaistBack,
        L::WaistSideR,
        1.0 - BACK_DART_AT,
    );
    d.on_line(
        "sideDartL",
        R::SideL,
        L::UnderarmL,
        L::WaistSideL,
        SIDE_DART_AT,
    );
    d.on_line(
        "sideDartR",
        R::SideR,
        L::UnderarmR,
        L::WaistSideR,
        SIDE_DART_AT,
    );
    d.fraction("bladeL", "neckBack", "underarmL", BLADE_ALONG);
    d.fraction("bladeR", "neckBack", "underarmR", BLADE_ALONG);
    // The hip line under the four corners of the waist and under its darts.
    d.cross("hipsFront", R::Hips, R::CenterFront);
    d.cross("hipsSideL", R::Hips, R::SideL);
    d.cross("hipsBack", R::Hips, R::CenterBack);
    d.cross("hipsSideR", R::Hips, R::SideR);
    let front_at = f64::from(FRONT_DART_AT);
    let back_at = f64::from(BACK_DART_AT);
    d.fraction("hipsFrontL", "hipsFront", "hipsSideL", front_at);
    d.fraction("hipsBackL", "hipsSideL", "hipsBack", back_at);
    d.fraction("hipsBackR", "hipsBack", "hipsSideR", 1.0 - back_at);
    d.fraction("hipsFrontR", "hipsSideR", "hipsFront", 1.0 - front_at);
    // The ring of the skirt, under each point of the waist.
    let line_mm = wheel_line_mm();
    let under = [
        ("ring0", "waistFront", "hipsFront"),
        ("ring1", "frontDartL", "hipsFrontL"),
        ("ring2", "waistSideL", "hipsSideL"),
        ("ring3", "backDartL", "hipsBackL"),
        ("ring4", "waistBack", "hipsBack"),
        ("ring5", "backDartR", "hipsBackR"),
        ("ring6", "waistSideR", "hipsSideR"),
        ("ring7", "frontDartR", "hipsFrontR"),
    ];
    for (id, from, to) in under {
        d.mm(id, from, to, line_mm);
    }
    // Inside the pieces: on the centres for the bodice, halfway down the band for the skirt.
    d.fraction("inFront", "waistFront", "neckFront", BODICE_SEED_AT);
    d.fraction("inBack", "waistBack", "neckBack", BODICE_SEED_AT);
    d.mm("inSkirtFront", "waistFront", "hipsFront", line_mm / 2.0);
    d.mm("inSkirtBack", "waistBack", "hipsBack", line_mm / 2.0);

    d.taut("shoulderSeam", &["strap", "shoulder"]);
    d.trace("armhole", R::ArmholeL, None);
    d.trace("sideL", R::SideL, Some(("underarmL", "waistSideL")));
    d.trace("sideR", R::SideR, Some(("underarmR", "waistSideR")));
    d.trace("waist", R::Waist, None);
    d.soft("necklineF", &["strap", "necklineFront", "underarmR"]);
    d.soft("necklineB", &["strap", "necklineBack", "underarmR"]);
    for (from, apex) in [
        ("frontDartL", L::BustApexL),
        ("frontDartR", L::BustApexR),
        ("sideDartL", L::BustApexL),
        ("sideDartR", L::BustApexR),
    ] {
        d.dart(from, to_landmark(apex), BUST_CLEARANCE_MM);
    }
    d.dart("backDartL", to_point("bladeL"), BLADE_CLEARANCE_MM);
    d.dart("backDartR", to_point("bladeR"), BLADE_CLEARANCE_MM);
    d.piece("front", "inFront");
    d.piece("back", "inBack");
    let mut ring: Vec<&str> = under.iter().map(|u| u.0).collect();
    ring.push(under[0].0);
    d.soft("hem", &ring);
    d.taut("skirtSideL", &["waistSideL", "ring2"]);
    d.taut("skirtSideR", &["waistSideR", "ring6"]);
    d.piece("skirtFront", "inSkirtFront");
    d.piece("skirtBack", "inSkirtBack");
    d.hem(
        "hem",
        ONE_SHOULDER.hem_drop_mm,
        Some(wheel(ONE_SHOULDER.wheel_deg)),
    );
    // Whole mm of a short list.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    d.finish(ONE_SHOULDER_EASE_MM as u32)
}

// ---------------------------------------------------------------------------------------
// Broken sketches (M6-T05): one per problem of the verification.

/// The largest sketch the limits allow that the plan has the most work for (review M6-a-1
/// M5, `scene/sketch_plan_worst`): a skirt of six flounces without the mirror, 40 points,
/// 11 lines (the waist, six rings, four columns), 8 pieces and a full wheel on every line.
/// Not a garment of the files: the wheels on the waist and the columns turn nothing.
pub fn flounced_skirt() -> Sketch {
    const COLUMNS: [(&str, L, R); 4] = [
        ("f", L::WaistFront, R::CenterFront),
        ("l", L::WaistSideL, R::SideL),
        ("b", L::WaistBack, R::CenterBack),
        ("r", L::WaistSideR, R::SideR),
    ];
    const RINGS: usize = 6;
    const PIECES: usize = 8;
    let mut d = Draft::new(false);
    for (c, landmark, line) in COLUMNS {
        d.landmark(&format!("w{c}"), landmark);
        d.cross(&format!("h{c}"), R::Hips, line);
    }
    for k in 1..=RINGS {
        for (c, ..) in COLUMNS {
            #[allow(clippy::cast_precision_loss)]
            let mm = 28.0 * k as f64;
            d.mm(&format!("r{k}{c}"), &format!("w{c}"), &format!("h{c}"), mm);
        }
    }
    d.trace("waist", R::Waist, None);
    for k in 1..=RINGS {
        let through: Vec<String> = ["f", "l", "b", "r", "f"]
            .iter()
            .map(|c| format!("r{k}{c}"))
            .collect();
        let through: Vec<&str> = through.iter().map(String::as_str).collect();
        d.soft(&format!("ring{k}"), &through);
    }
    for (c, ..) in COLUMNS {
        let through: Vec<String> = std::iter::once(format!("w{c}"))
            .chain((1..=RINGS).map(|k| format!("r{k}{c}")))
            .collect();
        let through: Vec<&str> = through.iter().map(String::as_str).collect();
        d.taut(&format!("col{c}"), &through);
    }
    for n in 0..PIECES {
        let (k, j) = (n / COLUMNS.len(), n % COLUMNS.len());
        let column = |j: usize| COLUMNS[j % COLUMNS.len()].0;
        let from = if k == 0 {
            format!("w{}", column(j))
        } else {
            format!("r{k}{}", column(j))
        };
        let to = format!("r{}{}", k + 1, column(j + 1));
        d.fraction(&format!("in{n}"), &from, &to, 0.5);
        d.piece(&format!("z{n}"), &format!("in{n}"));
    }
    let lines: Vec<String> = d.lines.iter().map(|l| l.id().to_owned()).collect();
    for line in &lines {
        let mm = if *line == format!("ring{RINGS}") {
            300.0
        } else {
            0.0
        };
        d.hem(line, mm, Some(Wheel::Full));
    }
    d.finish(5)
}

/// The sketches with the most work for one slice of the plan (review M6-a-2 m13,
/// `scene/sketch_plan_worst`): a band under the waist without the mirror, 16 columns from 16
/// points of the waist to 16 points of the hip line. With `soft` false, the waist traced,
/// the hip line a soft ring, taut columns, 7 pieces (every other zone) and a full wheel on
/// the waist and the ring: 40 points, 18 lines, the work of a hem slice. With `soft` true,
/// the work of the lines: 24 soft lines of 16 and 24 points on 38 points (6 pieces), each
/// down a column, along the ring to the next, up it, along the waist and so on from its own
/// column; the second runs along the first, `overlaps` once every line is drawn. Not
/// garments of the files.
pub fn banded_skirt(soft: bool) -> Sketch {
    const QUARTERS: [(L, R); 4] = [
        (L::WaistFront, R::CenterFront),
        (L::WaistSideL, R::SideL),
        (L::WaistBack, R::CenterBack),
        (L::WaistSideR, R::SideR),
    ];
    const COLUMNS: usize = 16;
    let per = COLUMNS / QUARTERS.len();
    let mut d = Draft::new(false);
    for (q, &(landmark, centre)) in QUARTERS.iter().enumerate() {
        let next = QUARTERS[(q + 1) % QUARTERS.len()].0;
        d.landmark(&format!("w{}", q * per), landmark);
        for i in 1..per {
            #[allow(clippy::cast_precision_loss)]
            let t = i as f32 / per as f32;
            d.on_line(&format!("w{}", q * per + i), R::Waist, landmark, next, t);
        }
        d.cross(&format!("h{}", q * per), R::Hips, centre);
    }
    for q in 0..QUARTERS.len() {
        let (from, to) = (q * per, ((q + 1) * per) % COLUMNS);
        for i in 1..per {
            #[allow(clippy::cast_precision_loss)]
            let t = i as f64 / per as f64;
            d.fraction(
                &format!("h{}", from + i),
                &format!("h{from}"),
                &format!("h{to}"),
                t,
            );
        }
    }
    let ring = |c: char| -> Vec<String> {
        (0..=COLUMNS)
            .map(|j| format!("{c}{}", j % COLUMNS))
            .collect()
    };
    if soft {
        for k in 0..24 {
            let len = if k < COLUMNS { 16 } else { 24 };
            let mut through = Vec::with_capacity(len);
            for column in k % COLUMNS.. {
                if through.len() >= len {
                    break;
                }
                let (a, b) = if (column - k % COLUMNS).is_multiple_of(2) {
                    ('w', 'h')
                } else {
                    ('h', 'w')
                };
                through.push(format!("{a}{}", column % COLUMNS));
                through.push(format!("{b}{}", column % COLUMNS));
            }
            d.soft(&format!("s{k}"), &refs(&through));
        }
    } else {
        d.trace("waist", R::Waist, None);
        d.soft("ring", &refs(&ring('h')));
        for j in 0..COLUMNS {
            d.taut(
                &format!("col{j}"),
                &refs(&[format!("w{j}"), format!("h{j}")]),
            );
        }
    }
    // The zone `j` lies between the columns `j` and `j + 1`.
    let zones: Vec<usize> = (0..if soft { 12 } else { 14 }).step_by(2).collect();
    for &j in &zones {
        d.fraction(
            &format!("in{j}"),
            &format!("w{j}"),
            &format!("h{}", j + 1),
            0.5,
        );
        d.piece(&format!("z{j}"), &format!("in{j}"));
    }
    if !soft {
        // The 40th point: a target no line passes through.
        d.fraction("spare", "w0", "h0", 0.5);
        d.hem("waist", 0.0, Some(Wheel::Full));
        d.hem("ring", 0.0, Some(Wheel::Full));
    }
    d.finish(5)
}

/// The ids of `v` as `&str`, for [`Draft::soft`] and [`Draft::taut`].
fn refs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

/// The broken sketches, by the key of the problem each gives first (`SketchProblem`), the name
/// of its file under `tests/sketches/broken/`.
pub const BROKEN: [&str; 21] = [
    "malformed",
    "outOfRange",
    "unknownRef",
    "duplicate",
    "offBody",
    "rightSide",
    "unreachable",
    "lineInvalid",
    "overlaps",
    "pieceOpen",
    "pieceNotWearable",
    "twin",
    "edgeOff",
    "hemRefused",
    "seamOff",
    "tight",
    "closedAround",
    "blocked",
    "wheelOff",
    "copiesMismatch",
    "halfGarment",
];

/// More broken sketches for the copies of the pieces without `symmetric` (review M6-a-2 M1):
/// the name of the file under `tests/sketches/broken/` and the key of the problem it must
/// give (not necessarily first).
pub const BROKEN_MORE: [(&str, &str); 4] = [
    ("halfGarment-corpetto", "halfGarment"),
    ("copiesMismatch-sliver05", "copiesMismatch"),
    ("copiesMismatch-sliver10", "copiesMismatch"),
    ("copiesMismatch-threeQuarter", "copiesMismatch"),
];

/// The skirts without the mirror of the checks of the copies (review M6-a-2 M1): waist, hip
/// line and the left side as `gonna`, the back dart, the hem lengthened as `gonna`; the rest
/// as each says.
#[derive(Clone, Copy, Debug)]
pub enum CopiesSkirt {
    /// A front cut once that crosses the centre front to `t` of the right quarter of the
    /// waist (a taut line down to the centre front at the hip line), the half back cut twice:
    /// the right front is missing.
    Sliver(f32),
    /// The whole front and the right half of the back, one piece cut once, the left half of
    /// the back cut twice: its copy falls where the garment already is.
    ThreeQuarter,
    /// The two halves of the front, cut once each and different (a dart on the left one
    /// only), the half back cut twice: whole.
    TwoFronts,
    /// The whole front cut once, the half back cut twice: whole.
    WholeFront,
}

/// The skirt `kind` ([`CopiesSkirt`]).
pub fn copies_skirt(kind: CopiesSkirt) -> Sketch {
    let mut d = Draft::new(false);
    d.landmark("waistFront", L::WaistFront);
    d.landmark("waistSide", L::WaistSideL);
    d.landmark("waistBack", L::WaistBack);
    d.landmark("waistSideR", L::WaistSideR);
    d.cross("hipsFront", R::Hips, R::CenterFront);
    d.cross("hipsSide", R::Hips, R::SideL);
    d.cross("hipsBack", R::Hips, R::CenterBack);
    d.cross("hipsSideR", R::Hips, R::SideR);
    let dart = SKIRT_BACK_DARTS[0];
    d.on_line("dart", R::Waist, L::WaistSideL, L::WaistBack, dart.at);
    d.fraction("dartBelow", "hipsSide", "hipsBack", f64::from(dart.at));
    d.fraction("inFront", "waistFront", "hipsSide", 0.5);
    d.fraction("inBack", "waistBack", "hipsSide", 0.25);
    d.trace("side", R::SideL, Some(("waistSide", "hipsSide")));
    d.trace("centreBack", R::CenterBack, Some(("waistBack", "hipsBack")));
    d.dart("dart", to_point("dartBelow"), f64::from(SKIRT_DART_STOP_MM));
    match kind {
        CopiesSkirt::Sliver(t) => {
            d.on_line("waistOver", R::Waist, L::WaistFront, L::WaistSideR, t);
            d.trace("waist", R::Waist, None);
            d.trace("hem", R::Hips, None);
            d.taut("frontEdge", &["waistOver", "hipsFront"]);
        }
        CopiesSkirt::ThreeQuarter => {
            d.trace("waist", R::Waist, None);
            d.trace("hem", R::Hips, None);
        }
        CopiesSkirt::TwoFronts => {
            d.trace("waist", R::Waist, None);
            d.trace("hem", R::Hips, None);
            d.trace("sideR", R::SideR, Some(("waistSideR", "hipsSideR")));
            d.trace(
                "centreFront",
                R::CenterFront,
                Some(("waistFront", "hipsFront")),
            );
            d.on_line("frontDart", R::Waist, L::WaistFront, L::WaistSideL, 0.5);
            d.fraction("frontDartBelow", "hipsFront", "hipsSide", 0.5);
            d.dart("frontDart", to_point("frontDartBelow"), 90.0);
            d.fraction("inFrontR", "waistFront", "hipsSideR", 0.5);
            d.piece("frontR", "inFrontR");
        }
        CopiesSkirt::WholeFront => {
            d.trace("waist", R::Waist, None);
            d.trace("hem", R::Hips, None);
            d.trace("sideR", R::SideR, Some(("waistSideR", "hipsSideR")));
        }
    }
    d.piece("front", "inFront");
    d.piece("back", "inBack");
    let back = d.pieces.len() - 1;
    d.pieces[back].mirrored = true;
    d.hem("hem", SKIRT_HEM_DROP_MM, None);
    d.finish(0)
}

/// `tests/sketches/broken/` of the repository.
pub fn broken_dir() -> PathBuf {
    sketches_dir().join("broken")
}

/// The sketch of the garment `name`.
fn sketch_of(name: &str) -> Sketch {
    answer(name).sketch.expect("a sketch")
}

fn draw(sketch: Sketch) -> String {
    answer_json(&SketchAnswer {
        answer: AnswerKind::Draw,
        sketch: Some(sketch),
        reason: None,
    })
}

fn point_at<'a>(sketch: &'a mut Sketch, id: &str) -> &'a mut PointAt {
    &mut sketch
        .points
        .iter_mut()
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("no point {id}"))
        .at
}

fn line_mut<'a>(sketch: &'a mut Sketch, id: &str) -> &'a mut SketchLine {
    sketch
        .lines
        .iter_mut()
        .find(|l| l.id() == id)
        .unwrap_or_else(|| panic!("no line {id}"))
}

fn without_lines(sketch: &mut Sketch, ids: &[&str]) {
    sketch.lines.retain(|l| !ids.contains(&l.id()));
    sketch.hems.retain(|h| !ids.contains(&h.line.as_str()));
}

/// The text of the broken sketch `name` (one of [`BROKEN`]): a good sketch with one thing
/// wrong, as the model could answer it.
///
/// # Panics
/// For a name that is not one of them.
#[allow(clippy::too_many_lines)]
pub fn broken(name: &str) -> String {
    let mut skirt = sketch_of("gonna");
    match name {
        // Cut short, as a stream stopped half way.
        "malformed" => {
            let mut text = answer_json(&answer("gonna"));
            text.truncate(text.len() / 2);
            return text;
        }
        // An ease that is not one of 0, 5, 10, 20.
        "outOfRange" => skirt.ease_mm = 7,
        // A piece inside a point that is not declared.
        "unknownRef" => "nowhere".clone_into(&mut skirt.pieces[0].inside),
        // Two points with one id.
        "duplicate" => {
            let first = skirt.points[0].id.clone();
            skirt.points[1].id = first;
        }
        // A fraction of the waist towards a landmark that is not on it.
        "offBody" => {
            *point_at(&mut skirt, "dart") = PointAt::OnLine {
                line: R::Waist,
                from: L::WaistSideL,
                to: L::NeckFront,
                t: 0.5,
            };
        }
        // With the mirror, the side seam on the right side.
        "rightSide" => {
            let mut folded = sketch_of("gonna-piega");
            *point_at(&mut folded, "waistSide") = PointAt::Landmark { key: L::WaistSideR };
            return draw(folded);
        }
        // A point farther along a taut line than the line is long.
        "unreachable" => {
            *point_at(&mut skirt, "inFront") = PointAt::Toward {
                from: "waistFront".to_owned(),
                to: "hipsSide".to_owned(),
                along: Along::Mm { mm: 1500 },
            };
        }
        // The side seam traced along the side line from a point that is not on it.
        "lineInvalid" => {
            if let SketchLine::Trace { from, .. } = line_mut(&mut skirt, "side") {
                *from = Some("waistFront".to_owned());
            }
        }
        // A second line along a stretch of the waist.
        "overlaps" => skirt.lines.push(SketchLine::Trace {
            id: "waistAgain".to_owned(),
            line: R::Waist,
            from: Some("waistFront".to_owned()),
            to: Some("waistSide".to_owned()),
        }),
        // The whole waist and the whole hip line, nothing between them: the skirt is a
        // tube, its zone goes all around the body.
        "pieceOpen" => {
            skirt.lines = vec![
                SketchLine::Trace {
                    id: "waist".to_owned(),
                    line: R::Waist,
                    from: None,
                    to: None,
                },
                SketchLine::Trace {
                    id: "hem".to_owned(),
                    line: R::Hips,
                    from: None,
                    to: None,
                },
            ];
            skirt.pieces.truncate(1);
        }
        // No hem line: the pieces go down to the feet.
        "pieceNotWearable" => without_lines(&mut skirt, &["hem"]),
        // A third piece in the zone of the front.
        "twin" => {
            skirt.points.push(SketchPoint {
                id: "inFrontToo".to_owned(),
                at: PointAt::Toward {
                    from: "waistFront".to_owned(),
                    to: "hipsSide".to_owned(),
                    along: Along::Fraction { t: 0.3 },
                },
            });
            skirt.pieces.push(SketchPiece {
                id: "frontToo".to_owned(),
                inside: "inFrontToo".to_owned(),
                mirrored: true,
            });
        }
        // A centre on the fold without the mirror.
        "edgeOff" => skirt.centres.push(SketchCentre {
            piece: "front".to_owned(),
            side: SketchSide::Front,
            kind: CentreKind::Fold,
        }),
        // A bodice lengthened along its side seam, which is no hem.
        "hemRefused" => {
            let mut bodice = sketch_of("corpetto");
            bodice.hems.push(SketchHem {
                line: "side".to_owned(),
                to: HemTo::Mm { mm: MAX_HEM },
                wheel: None,
            });
            return draw(bodice);
        }
        // The hip line in two, the front half lengthened and the back not: the side seam
        // of the front comes down below that of the back.
        "seamOff" => {
            if let SketchLine::Trace { to, .. } = line_mut(&mut skirt, "hem") {
                *to = Some("hipsSide".to_owned());
            }
            skirt.lines.push(SketchLine::Trace {
                id: "hemBack".to_owned(),
                line: R::Hips,
                from: Some("hipsSide".to_owned()),
                to: Some("hipsBack".to_owned()),
            });
        }
        // The bodice without its darts.
        "tight" => {
            let mut bodice = sketch_of("corpetto");
            bodice.darts.clear();
            return draw(bodice);
        }
        // The skirt with the mirror, both halves on the fold: no seam, no opening.
        "closedAround" => {
            let mut folded = sketch_of("gonna-piega");
            for centre in &mut folded.centres {
                centre.kind = CentreKind::Fold;
            }
            return draw(folded);
        }
        // Lines and no piece.
        "blocked" => {
            skirt.pieces.clear();
            skirt.centres.clear();
        }
        // A quarter wheel asked of the waist, where no piece has a hem: nothing can turn.
        "wheelOff" => skirt.hems.insert(
            0,
            SketchHem {
                line: "waist".to_owned(),
                to: HemTo::Mm { mm: 0 },
                wheel: Some(Wheel::Quarter),
            },
        ),
        // Without the mirror, the half front cut once and the half back twice: the right
        // half of the skirt has no front.
        "copiesMismatch" => skirt.pieces[0].mirrored = false,
        // Without the mirror and every piece cut once: half a skirt, half a bodice.
        "halfGarment" => skirt.pieces.iter_mut().for_each(|p| p.mirrored = false),
        "halfGarment-corpetto" => {
            skirt = sketch_of("corpetto");
            skirt.pieces.iter_mut().for_each(|p| p.mirrored = false);
        }
        // A front cut once that crosses the centre by a sliver (9 mm at `t = 0.05`), and one
        // that is whole and the half back on the right.
        "copiesMismatch-sliver05" => skirt = copies_skirt(CopiesSkirt::Sliver(0.05)),
        "copiesMismatch-sliver10" => skirt = copies_skirt(CopiesSkirt::Sliver(0.1)),
        "copiesMismatch-threeQuarter" => skirt = copies_skirt(CopiesSkirt::ThreeQuarter),
        _ => panic!("no broken sketch {name}"),
    }
    draw(skirt)
}

/// The longest hem drop of a sketch, mm.
const MAX_HEM: u32 = mou_core::sketch::MAX_HEM_MM;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let out = match (args.next().as_deref(), args.next()) {
        (None, _) => sketches_dir(),
        (Some("--out"), Some(dir)) => PathBuf::from(dir),
        _ => {
            eprintln!("usage: make_sketches [--out DIR]");
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = std::fs::create_dir_all(&out) {
        eprintln!("{}: {e}", out.display());
        return ExitCode::FAILURE;
    }
    for name in SKETCHES {
        let path = out.join(format!("{name}.json"));
        if let Err(e) = std::fs::write(&path, answer_json(&answer(name))) {
            eprintln!("{}: {e}", path.display());
            return ExitCode::FAILURE;
        }
        println!("{}", path.display());
    }
    let broken_out = out.join("broken");
    if let Err(e) = std::fs::create_dir_all(&broken_out) {
        eprintln!("{}: {e}", broken_out.display());
        return ExitCode::FAILURE;
    }
    for name in BROKEN.into_iter().chain(BROKEN_MORE.map(|(name, _)| name)) {
        let path = broken_out.join(format!("{name}.json"));
        if let Err(e) = std::fs::write(&path, broken(name)) {
            eprintln!("{}: {e}", path.display());
            return ExitCode::FAILURE;
        }
        println!("{}", path.display());
    }
    ExitCode::SUCCESS
}
