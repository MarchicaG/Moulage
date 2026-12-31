//! A facing on every border of the golden garments that takes one, on the body of a new
//! document, at the nine sizes and on bodies drawn at random within the sliders (M8,
//! `docs/plans/M8-paramontura.md`, T3): as long as the border it is sewn to, its ends as long as
//! each other, every part with its cut line and the margins of the garment, and the garment the
//! same with and without: what is worn, whether it can be put on, its outlines.

use mou_core::{
    Command, CurveId, Edit, Engine, ExtraKind, FacingProblem, GestureId, Measurement, Mode,
    PatternView,
};
use mou_pattern::facing::{FacingEnd, NARROWER_MM};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

/// The bodies drawn at random for each garment.
const BODIES: usize = 8;

/// The borders of those bodies that may be left without a facing. Measured: 3 of 121, on two
/// bodies no one has (a bust of 1134 mm over hips of 898, a bust of 1236 over an underbust of
/// 783) where the line of the garment itself is no border any more: flattened, the top of
/// `abito-monospalla` and the waist of `gonna-guidata` curl into a loop and cross themselves.
/// There no strip along the border is a piece, at any width.
const REFUSED_MAX: usize = 3;

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn view(engine: &Engine) -> &PatternView {
    engine.scene().pattern.view()
}

fn set(engine: &mut Engine, curve: CurveId, mm: Option<f64>) {
    engine.submit(Command::Edit {
        edit: Edit::SetFacing { curve, mm },
        gesture: None,
    });
    settle(engine);
}

/// The length of the points `line`, mm.
fn length(points: &[glam::DVec2]) -> f64 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The outlines of the garment, each in its own frame: on the table a piece is drawn from the
/// corner of its cut line, which moves by a mm where a border with a facing meets the wider
/// margin of a zip.
fn outlines(engine: &Engine) -> Vec<Vec<glam::DVec2>> {
    let pattern = &engine.scene().pattern;
    let opened = pattern.seam_pieces().filter_map(|id| pattern.opened(id));
    opened.map(|piece| piece.points.clone()).collect()
}

/// Checks the facings on the table; how many hold, and the problems of the others.
fn check(engine: &Engine, what: &str) -> (usize, Vec<FacingProblem>) {
    let (view, pattern) = (view(engine), &engine.scene().pattern);
    let set = pattern.facings();
    let parts = view.extras.iter().filter(|e| e.kind == ExtraKind::Facing);
    assert_eq!(parts.count(), set.parts().len(), "{what}");
    for cut in set.parts() {
        let facing = &set.facings()[cut.facing as usize];
        let part = &facing.piece.parts[cut.part as usize];
        let edge = |k: usize| {
            let line = &cut.piece.edges[k].line;
            length(&cut.piece.points[line.start as usize..line.end as usize])
        };
        let border = facing.piece.edges_of(cut.part as usize).iter();
        let border: f64 = border.map(|e| e.printed_mm).sum();
        assert!(
            (edge(0) - border).abs() <= 0.01,
            "{what} {}: {} for {border}",
            cut.name,
            edge(0)
        );
        for (end, k) in part.ends.iter().zip([3, 1]) {
            if matches!(end, FacingEnd::Sewn { .. }) {
                let by = edge(k) - facing.piece.width_mm;
                assert!(by.abs() <= 0.01, "{what} {}: {by}", cut.name);
            }
        }
        assert!(!cut.cut.is_empty(), "{what} {}", cut.name);
        let [low, high] = cut.cut.bbox;
        assert!(low.is_finite() && high.is_finite() && low.cmplt(high).all());
        // An end on the fold is on the line of the fold of the cut.
        assert_eq!(cut.cut.fold.is_some(), part.ends.contains(&FacingEnd::Fold));
    }
    // The border of the view is that of the pieces of the garment.
    for (k, facing) in (0..).zip(&view.facings) {
        let edges = view.facing_edges.iter().filter(|e| e.band == k);
        assert_eq!(edges.count() > 0, facing.problem.is_none(), "{what}");
    }
    let refused = view.facings.iter().filter_map(|f| f.problem).collect();
    (set.held().count(), refused)
}

/// The golden garments, by name, and the trousers with a fly without their waistband too: only
/// then has their waist, open at the fly, a facing. The shirt is without its collar. The two with an
/// elastic are not here: their waist takes nothing else, and without it they are two of the others.
fn garments() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut names: Vec<_> = std::fs::read_dir(&root)
        .expect("the golden garments")
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.join("project.json").exists())
        .filter(|p| !p.ends_with("gonna-elastico") && !p.ends_with("pantaloni-elastico"))
        .collect();
    // Those added later last: the bodies drawn at random for the others stay the same.
    names.sort_by_key(|p| {
        let buttoned = p.ends_with("camicetta") || p.ends_with("abito-chemisier");
        let flounced = p.ends_with("abito-volant") || p.ends_with("gonna-volant");
        let fly = p.ends_with("pantaloni-patta");
        let shirt = p.ends_with("camicia");
        let later =
            u8::from(buttoned) + 2 * u8::from(flounced) + 3 * u8::from(fly) + 4 * u8::from(shirt);
        (later, p.clone())
    });
    assert!(names.len() >= 17, "{}", names.len());
    let read = |path: &std::path::PathBuf| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let json = std::fs::read_to_string(path.join("project.json")).expect("a garment");
        (name.into_owned(), json)
    };
    let mut garments: Vec<_> = names.iter().map(read).collect();
    let at = garments
        .iter()
        .position(|(name, _)| name == "pantaloni-patta");
    let at = at.expect("the trousers with a fly");
    let (_, fly) = &garments[at];
    let mut doc: serde_json::Value = serde_json::from_str(fly).expect("json");
    let edges = doc["edges"].as_object_mut().expect("the edges");
    edges.remove("bands").expect("the waistband");
    let bare = ("pantaloni-patta, no waistband".into(), doc.to_string());
    garments.insert(at + 1, bare);
    // The neckline of the shirt has its collar: without it, it takes a facing as the others.
    let (name, shirt) = garments.last_mut().expect("the shirt");
    let mut doc: serde_json::Value = serde_json::from_str(shirt).expect("json");
    let bands = doc["edges"]["bands"].as_array_mut().expect("its bands");
    bands.retain(|b| b["kind"] != "collar");
    assert_eq!(bands.len(), 1, "the cuffs");
    (*name, *shirt) = ("camicia, no collar".into(), doc.to_string());
    garments
}

fn open(json: &str) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

/// What the facings of a garment came to.
#[derive(Default)]
struct Round {
    held: usize,
    /// Those that hold narrower than asked: where, and how wide.
    narrower: Vec<String>,
    /// Those that do not hold, but for the second line of a border: where, and why.
    refused: Vec<String>,
}

/// Takes the facings of `on` off, puts one on every border of the garment as it is now that
/// takes one, and checks them all: the garment is the same with and without.
fn face_all(engine: &mut Engine, on: &mut Vec<CurveId>, what: &str) -> Round {
    for curve in on.drain(..) {
        set(engine, curve, None);
    }
    let faceable = view(engine).faceable.clone();
    assert!(view(engine).facings.is_empty(), "{what}");
    let before = (
        engine.scene().pattern.entry().copied(),
        engine.scene().pattern.garment_revision(),
        outlines(engine),
    );
    for curve in faceable {
        set(engine, curve, Some(60.0));
        on.push(curve);
    }
    let after = (
        engine.scene().pattern.entry().copied(),
        engine.scene().pattern.garment_revision(),
        outlines(engine),
    );
    assert_eq!(before.0, after.0, "{what}");
    assert_eq!(before.2, after.2, "{what}");
    assert_eq!(before.1, after.1, "{what}: the garment falls again");
    let (held, _) = check(engine, what);
    let banded = |curve| {
        let mut bands = engine.document().edges.bands().iter();
        bands.any(|(c, _)| c == curve)
    };
    let mut round = Round {
        held,
        ..Round::default()
    };
    for facing in &view(engine).facings {
        let place = format!("{what}, {:?}", facing.at);
        match facing.problem {
            // A border drawn as two lines has the facing of one of them.
            Some(FacingProblem::Taken) => {}
            // A border under a waistband is finished already: it takes no facing, and says so.
            Some(FacingProblem::Band) if banded(facing.curve) => {}
            Some(problem) => round.refused.push(format!("{place}: {problem:?}")),
            None if NARROWER_MM.contains(&facing.width_mm) => {
                round
                    .narrower
                    .push(format!("{place}: {} mm", facing.width_mm));
            }
            None => {}
        }
    }
    round
}

#[test]
fn every_border_of_the_golden_garments_takes_a_facing() {
    let mut held = 0;
    for (name, json) in garments() {
        let mut engine = open(&json);
        let mut on: Vec<CurveId> = Vec::new();
        // The body of a new document first: the one the user sees before any size.
        for size in std::iter::once(None).chain(SIZES.map(Some)) {
            let what = match size {
                Some(size) => format!("{name} {size}"),
                None => format!("{name} as opened"),
            };
            if let Some(size) = size {
                for curve in on.drain(..) {
                    set(&mut engine, curve, None);
                }
                engine.submit(Command::ApplySize {
                    size,
                    gesture: GestureId(1),
                });
                settle(&mut engine);
            }
            let round = face_all(&mut engine, &mut on, &what);
            held += round.held;
            assert_eq!(round.refused, Vec::<String>::new(), "{what}");
            // None is narrower than the garment has room for.
            assert_eq!(round.narrower, Vec::<String>::new(), "{what}");
        }
    }
    println!("{held} facings hold on the body of a new document and at the nine sizes");
    assert!(held >= 100, "{held} facings only");
}

/// Uniform in `0..1`: the linear congruential generator of Knuth's MMIX (TAOCP 3.3.4).
fn uniform(state: &mut u64) -> f64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    // The upper 53 bits, which an f64 holds exactly.
    #[allow(clippy::cast_precision_loss)]
    let unit = (*state >> 11) as f64 / (1_u64 << 53) as f64;
    unit
}

/// Bodies drawn at random within the limits of the sliders, every measurement by itself, so
/// also bodies no one has (the least bust with the widest hips): what is given is always
/// right ([`check`]), and how many borders get no facing, or a narrower one, is counted and
/// printed with `--nocapture`.
#[test]
fn bodies_at_random_within_the_sliders() {
    let mut state = 0x4d38_u64;
    let (mut held, mut narrower, mut refused) = (0, Vec::new(), Vec::new());
    for (name, json) in garments() {
        let mut engine = open(&json);
        let mut on: Vec<CurveId> = Vec::new();
        for body in 0..BODIES {
            for curve in on.drain(..) {
                set(&mut engine, curve, None);
            }
            let mut body_mm = Vec::new();
            for key in Measurement::ALL {
                let spec = key.spec();
                let value_mm = spec.min_mm + uniform(&mut state) * (spec.max_mm - spec.min_mm);
                let value_mm = value_mm.round();
                body_mm.push(value_mm);
                engine.submit(Command::Edit {
                    edit: Edit::SetMeasurement { key, value_mm },
                    gesture: None,
                });
            }
            settle(&mut engine);
            let what = format!("{name}, body {body} {body_mm:?}");
            let round = face_all(&mut engine, &mut on, &what);
            held += round.held;
            narrower.extend(round.narrower);
            refused.extend(round.refused);
        }
    }
    println!("{held} facings hold, {} of them narrower:", narrower.len());
    for line in &narrower {
        println!("  {line}");
    }
    println!("{} borders get none:", refused.len());
    for line in &refused {
        println!("  {line}");
    }
    assert!(held >= 100, "{held} facings only");
    assert!(
        refused.len() <= REFUSED_MAX,
        "{} borders without a facing",
        refused.len()
    );
}
