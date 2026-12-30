//! The waistbands of the document on the pattern (M8-T14): as long as the waist and the
//! overlap at the nine sizes, notches where the garment has them, a letter after all the
//! others, the pieces on the table, on the sheets, in the fabric and in the print; why a line
//! has none; and the same table as a new engine after any edit.
//!
//! That a garment without bands keeps its bytes is in `pdf_bytes.rs`; the geometry of the band
//! alone, in `band_golden.rs`.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_core::{
    BandMarkView, BandProblem, BandView, Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit,
    Engine, FabricView, GestureId, Mode, Paper, PatternView, PieceId, SewingStepKind,
};
use mou_pattern::allowance::NotchMarkKind;
use proptest::prelude::*;

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// The garments of the check, with the line of the waist: the first drawn in all of them.
const GARMENTS: [&str; 4] = ["gonna-piega", "gonna-guidata", "gonna-ruota", "pantaloni"];
const WAIST: CurveId = CurveId(0);
const HEM: CurveId = CurveId(1);

fn golden(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn open(json: String) -> Engine {
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

fn resize(engine: &mut Engine, size: u32) {
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(1),
    });
    settle(engine);
}

fn load(name: &str, size: u32) -> Engine {
    let mut engine = open(golden(name));
    resize(&mut engine, size);
    engine
}

fn edit(engine: &mut Engine, edit: Edit) {
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    settle(engine);
}

fn set(engine: &mut Engine, curve: CurveId, mm: Option<f64>) {
    edit(engine, Edit::SetBand { curve, mm });
}

fn view(engine: &Engine) -> &PatternView {
    engine.scene().pattern.view()
}

fn shown(engine: &Engine, curve: CurveId) -> BandView {
    let mut bands = view(engine).bands.iter();
    *bands.find(|b| b.curve == curve).expect("a band")
}

fn problem(engine: &mut Engine, curve: CurveId) -> Option<BandProblem> {
    set(engine, curve, Some(40.0));
    shown(engine, curve).problem
}

fn print(engine: &mut Engine, paper: Paper, sizes: &[u32]) -> Vec<u8> {
    engine.submit(Command::ExportPdf {
        paper,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF: {why}");
    pdf
}

/// The table and its geometry.
fn table(engine: &mut Engine) -> (PatternView, Vec<f32>) {
    settle(engine);
    let mut shown = view(engine).clone();
    shown.revision = 0;
    (shown, engine.pattern_geometry().to_vec())
}

/// The border a band is sewn to, read from the table alone: its edges from left to right as
/// the notches name them, each with the length sewn, checked against the marks of the band.
/// Gives the largest distance between a notch and its mark, mm.
fn worst_notch(engine: &Engine) -> f64 {
    let view = view(engine);
    let len = |piece: PieceId, edge: u32| {
        let piece = view.pieces.iter().find(|p| p.id == piece).expect("a piece");
        let e = &piece.edges[edge as usize];
        let sewn = e.gather.map_or(1.0, |g| g.to_mm / g.from_mm);
        (e.len_mm, sewn)
    };
    let mut worst: f64 = 0.0;
    for k in 0..view.extras.len() {
        let of = |n: &&mou_core::BandNotchView| n.extra as usize == k;
        let notches: Vec<_> = view.band_notches.iter().filter(of).collect();
        for pair in notches.windows(2) {
            let (from, to) = (pair[0].origins[1], pair[1].origins[0]);
            // Between two marks there are darts at most: the edges from one to the other are
            // those of the border on the same half of the same piece.
            assert_eq!((from.piece, from.mirrored), (to.piece, to.mirrored));
            let (first, sewn) = len(from.piece, from.edge);
            let walked = if from.edge == to.edge {
                (to.along_mm - from.along_mm).abs() * sewn
            } else {
                let rest = |o: &mou_core::BandOriginView, len: f64| {
                    if o.along_mm > 0.5 * len {
                        o.along_mm
                    } else {
                        len - o.along_mm
                    }
                };
                let (last, _) = len(to.piece, to.edge);
                let between = view
                    .band_edges
                    .iter()
                    .filter(|e| e.piece == from.piece && e.edge != from.edge && e.edge != to.edge);
                let between: f64 = between.map(|e| len(e.piece, e.edge).0).sum();
                (rest(&from, first) + between + rest(&to, last)) * sewn
            };
            worst = worst.max((pair[1].along_mm - pair[0].along_mm - walked).abs());
        }
    }
    worst
}

/// The waists of the reference garments, at the nine sizes: the length of the border read edge
/// by edge from the table, and 30 mm to button it on; the notches within a millimetre; and the
/// garment as it was, letters and seams.
#[test]
fn a_band_is_as_long_as_the_waist_at_every_size() {
    for name in GARMENTS {
        let mut engine = load(name, SIZES[0]);
        for size in SIZES {
            let what = format!("{name} {size}");
            set(&mut engine, WAIST, None);
            resize(&mut engine, size);
            let before = view(&engine).clone();
            assert!(before.bands.is_empty() && before.extras.is_empty());
            set(&mut engine, WAIST, Some(40.0));
            let after = view(&engine);

            // Every piece of a mirrored garment is there twice.
            let edges = after.pieces.iter().flat_map(|p| {
                let of = |e: &&mou_core::PatternEdgeView| {
                    e.curve == WAIST && e.kind == mou_core::PatternEdgeKind::Free
                };
                p.edges.iter().filter(of)
            });
            let waist: f64 = 2.0 * edges.map(|e| e.len_mm).sum::<f64>();
            let band = shown(&engine, WAIST);
            assert_eq!(band.problem, None, "{what}");
            assert!((band.ring_mm - waist).abs() < 0.01, "{what}: {band:?}");
            let opens = after.sewing.iter().any(|s| s.opening.is_some());
            assert!(opens, "{what}: closed behind, the zip goes there");
            assert_eq!(band.overlap_mm.to_bits(), 30.0_f64.to_bits(), "{what}");
            assert!(!band.better_shaped, "{what}");
            let [extra] = &after.extras[..] else {
                panic!("{what}: {} pieces", after.extras.len());
            };
            assert!((extra.len_mm - waist - 30.0).abs() < 0.01, "{what}");
            assert_eq!(extra.name, "Cinturino, tagliare 1 + 1 in tela adesiva");
            let worst = worst_notch(&engine);
            assert!(worst < 1.0, "{what}: a notch {worst} mm off");
            let marks: Vec<_> = after.band_notches.iter().map(|n| n.mark).collect();
            assert_eq!(
                (marks.len(), marks[0], marks[2], marks[4]),
                (
                    5,
                    BandMarkView::Opening,
                    BandMarkView::CentreFront,
                    BandMarkView::Opening
                ),
                "{what}"
            );

            // The letters of before, then that of the band.
            assert_eq!(after.seams, before.seams, "{what}");
            let last = before.seams.iter().map(|s| s.label).max().expect("seams");
            assert_eq!((band.label, extra.label), (last + 1, last + 1), "{what}");
            for (a, b) in after.pieces.iter().zip(&before.pieces) {
                assert_eq!((a.id, a.at_mm), (b.id, b.at_mm), "{what}");
                let labels = |p: &mou_core::PatternPieceView| {
                    p.edges
                        .iter()
                        .map(|e| (e.len_mm, e.kind))
                        .collect::<Vec<_>>()
                };
                assert_eq!(labels(a), labels(b), "{what}");
                assert_eq!(a.outline.count, b.outline.count, "{what}");
                assert_eq!(a.notches.count, b.notches.count, "{what}: no joint");
            }
            // After the seams, before the hem.
            let steps: Vec<_> = after.sewing.iter().map(|s| s.kind).collect();
            let hem = steps.len() - 1;
            assert_eq!(
                steps[hem - 1..],
                [SewingStepKind::Band, SewingStepKind::Hem]
            );
            assert_eq!(after.sewing[hem - 1].label, band.label);
        }
    }
}

/// The piece: a rectangle with 10 mm all round, on the table clear of the others, folded in
/// the middle, its notches cut into the margin of the edge that is sewn.
#[test]
fn the_piece_of_a_band_is_a_rectangle_with_its_margins() {
    let mut engine = load("pantaloni", 44);
    let bare = view(&engine).fabric.expect("fabric");
    set(&mut engine, WAIST, Some(35.0));
    let view = view(&engine);
    let geometry = engine.pattern_geometry();
    let points = |span: mou_core::Span| -> Vec<[f64; 2]> {
        let (from, count) = (2 * span.offset as usize, 2 * span.count as usize);
        geometry[from..from + count]
            .chunks(2)
            .map(|p| [f64::from(p[0]), f64::from(p[1])])
            .collect()
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
    let size = |span| {
        let points = points(span);
        let of = |k: usize| {
            let xs = points.iter().map(move |p| p[k]);
            (xs.clone().fold(f64::MAX, f64::min), xs.fold(0.0, f64::max))
        };
        (of(0), of(1))
    };
    let extra = &view.extras[0];
    let len = extra.len_mm;
    let ((x0, x1), (y0, y1)) = size(extra.cut_line);
    assert!(near(x0, 0.0) && near(y0, 0.0), "the frame is its box");
    assert!(near(x1, 90.0) && near(y1, len + 20.0), "{x1} x {y1}");
    assert_eq!(points(extra.cut_line).len(), 5, "square corners");
    let ((x0, x1), (y0, y1)) = size(extra.outline);
    assert!(near(x0, 10.0) && near(x1, 80.0) && near(y0, 10.0) && near(y1, len + 10.0));
    let fold = points(extra.fold);
    assert!(near(fold[0][0], 45.0) && near(fold[1][0], 45.0), "{fold:?}");
    assert!(near(fold[0][1], len + 10.0) && near(fold[1][1], 10.0));
    let grain = points(extra.grain);
    assert!(near(grain[0][0], grain[1][0]), "the grain runs along it");
    // Two sides, the centre front and the end of the garment, 30 mm from that of the band.
    let notches = points(extra.notches);
    assert_eq!(notches.len(), 8);
    assert!(near(notches[6][1], 40.0), "{notches:?}");
    assert!(notches.iter().all(|p| p[0] > 85.0));
    // Off every other piece.
    let boxed = |at: [f32; 2], span| {
        let ((_, w), (_, h)) = size(span);
        let [x, y] = at.map(f64::from);
        [x, y, x + w, y + h]
    };
    let own = boxed(extra.at_mm, extra.cut_line);
    for p in &view.pieces {
        let other = boxed(p.at_mm, p.cut_line);
        let apart =
            own[2] < other[0] || other[2] < own[0] || own[3] < other[1] || other[3] < own[1];
        assert!(apart, "{own:?} on {other:?}");
    }
    let [w, h] = view.table_mm.map(f64::from);
    assert!(own[2] <= w + 1e-3 && own[3] <= h + 1e-3);
    // More fabric than without, or as much if there was room.
    let length = |f: FabricView| match f {
        FabricView::Need { length_mm, .. } => length_mm,
        FabricView::TooWide { .. } => panic!("too wide"),
    };
    assert!(length(view.fabric.expect("fabric")) >= length(bare));
}

/// The waist of a garment is a seam once it has a band: the hem is still to be made, and the
/// lower border of a bodice with a band is not turned up any more.
#[test]
fn a_border_with_a_band_is_no_hem() {
    let mut engine = load("corpetto-piega", 44);
    let hems = |e: &Engine| {
        let steps = view(e).sewing.iter();
        steps.filter(|s| s.kind == SewingStepKind::Hem).count()
    };
    let waist = CurveId(4);
    assert_eq!(hems(&engine), 1);
    set(&mut engine, waist, Some(40.0));
    assert_eq!(shown(&engine, waist).problem, None);
    assert_eq!(hems(&engine), 0);
}

#[test]
fn why_a_line_has_no_band() {
    // The waist of a dress is sewn to its bodice, an armhole is no way round the body.
    let mut dress = load("abito", 44);
    let bare = table(&mut dress);
    assert_eq!(problem(&mut dress, CurveId(4)), Some(BandProblem::Sewn));
    assert_eq!(
        problem(&mut dress, CurveId(2)),
        Some(BandProblem::NotAround)
    );
    let (with, geometry) = table(&mut dress);
    assert_eq!((&with.pieces, &geometry), (&bare.0.pieces, &bare.1));
    assert!(with.extras.is_empty() && with.band_edges.is_empty());
    assert_eq!(with.sewing, bare.0.sewing);
    // The hem of a leg, half a garment.
    let mut trousers = load("pantaloni", 44);
    assert_eq!(problem(&mut trousers, HEM), Some(BandProblem::NotAround));
    let mut half = load("gonna", 44);
    for curve in 0..4 {
        let why = problem(&mut half, CurveId(curve));
        assert_eq!(why, Some(BandProblem::NotAround), "{curve}");
    }
    // With the mirror off a garment drawn all round has its borders: the hem, and not the
    // armhole.
    let mut whole = load("abito-monospalla", 44);
    assert_eq!(problem(&mut whole, CurveId(13)), None);
    assert_eq!(
        problem(&mut whole, CurveId(1)),
        Some(BandProblem::NotAround)
    );
    // Two lines along the same border: the first has the band.
    let mut two = load("abito-monospalla", 44);
    assert_eq!(problem(&mut two, CurveId(6)), None);
    assert!(shown(&two, CurveId(6)).better_shaped, "a neckline");
    assert_eq!(problem(&mut two, CurveId(5)), None);
    assert_eq!(shown(&two, CurveId(6)).problem, Some(BandProblem::Taken));
}

/// A line taken away leaves its band, orphaned, and the table does not speak of it; Annulla
/// gives both back.
#[test]
fn a_band_outlives_its_line() {
    let mut engine = load("gonna-guidata", 44);
    set(&mut engine, WAIST, Some(40.0));
    let with = table(&mut engine);
    engine.submit(Command::SetMode { mode: Mode::Lines });
    engine.submit(Command::SelectCurve { id: WAIST });
    engine.submit(Command::DeleteSelection {
        gesture: GestureId(7),
    });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    assert!(engine.document().lines.curve(WAIST).is_none());
    assert_eq!(engine.document().edges.bands().get(WAIST), Some(40.0));
    assert!(view(&engine).bands.is_empty() && view(&engine).extras.is_empty());
    engine.submit(Command::Undo {});
    settle(&mut engine);
    assert_eq!(table(&mut engine), with);
}

/// A zip down the left side: the band starts there, on the traced half only.
#[test]
fn a_band_starts_at_the_zip() {
    let mut engine = load("gonna-guidata", 44);
    set(&mut engine, WAIST, Some(40.0));
    let ring = shown(&engine, WAIST).ring_mm;
    let side = CurveId(2);
    let zip = |from| Edit::SetClosure {
        curve: side,
        closure: Some(Closure {
            from,
            mm: Some(200.0),
            kind: ClosureKind::Zip,
        }),
    };
    let mut starts = Vec::new();
    for from in [ClosureFrom::Start, ClosureFrom::End] {
        edit(&mut engine, zip(from));
        let band = shown(&engine, WAIST);
        assert!((band.ring_mm - ring).abs() < 1e-9);
        let first = view(&engine).band_notches[0];
        starts.push(first.mark);
        if first.mark == BandMarkView::Opening {
            assert_eq!(band.overlap_mm.to_bits(), 30.0_f64.to_bits());
            // A seam on the right of the first point, not the centre: one piece on each side,
            // both on the traced half.
            let [a, b] = first.origins;
            assert!(
                a.piece != b.piece && !a.mirrored && !b.mirrored,
                "{first:?}"
            );
        } else {
            // The zip is at the hem: the waist is closed, and the band a ring.
            assert_eq!(first.mark, BandMarkView::CentreBack);
            assert_eq!(band.overlap_mm.to_bits(), 0.0_f64.to_bits());
        }
        assert!(worst_notch(&engine) < 1.0);
    }
    starts.sort_by_key(|m| *m == BandMarkView::Opening);
    assert_eq!(starts, [BandMarkView::CentreBack, BandMarkView::Opening]);
}

/// Two zips at the waist: the band has its overlap at the longest, and at the zip of the first
/// line if they are as long.
#[test]
fn a_band_starts_at_the_longest_zip() {
    let mut engine = load("gonna-guidata", 44);
    set(&mut engine, WAIST, Some(40.0));
    let zip = |curve, mm| Edit::SetClosure {
        curve,
        closure: Some(Closure {
            from: ClosureFrom::Start,
            mm: Some(mm),
            kind: ClosureKind::Zip,
        }),
    };
    for (side, back, behind) in [
        (80.0, 200.0, true),
        (200.0, 80.0, false),
        (150.0, 150.0, false),
    ] {
        edit(&mut engine, zip(CurveId(2), side));
        edit(&mut engine, zip(CurveId::CENTRE_BACK, back));
        let band = shown(&engine, WAIST);
        assert_eq!(band.overlap_mm.to_bits(), 30.0_f64.to_bits());
        let notches = &view(&engine).band_notches;
        assert_eq!(notches[0].mark, BandMarkView::Opening);
        // Across the centre back there is the mirrored half; at the side both are traced.
        let [a, b] = notches[0].origins;
        assert_eq!(
            a.mirrored != b.mirrored,
            behind,
            "{side} {back}: {a:?} {b:?}"
        );
        assert!(worst_notch(&engine) < 1.0);
    }
}

/// A border longer than a sheet: the band is in parts, numbered, each on the table and on the
/// sheets, and they add up.
#[test]
fn a_long_band_is_cut_in_parts() {
    let mut engine = load("gonna-ruota", 54);
    set(&mut engine, HEM, Some(80.0));
    engine.submit(Command::PreviewPrint {
        paper: Some(Paper::A0),
        sizes: Box::default(),
    });
    settle(&mut engine);
    let view = view(&engine);
    let band = shown(&engine, HEM);
    let parts = view.extras.len();
    assert!(parts > 1);
    let whole: f64 = view.extras.iter().map(|e| e.len_mm).sum();
    assert!((whole - band.ring_mm - band.overlap_mm).abs() < 0.01);
    for (k, extra) in view.extras.iter().enumerate() {
        let name = format!(
            "Cinturino {} di {parts}, tagliare 1 + 1 in tela adesiva",
            k + 1
        );
        assert_eq!(extra.name, name);
        assert_eq!((extra.part as usize, extra.parts as usize), (k, parts));
    }
    let pages = view.pages.as_ref().expect("the preview");
    assert_eq!((pages.blocked, pages.extras.len()), (None, parts));
    assert_eq!(pages.pieces.len(), view.pieces.len());
    assert!(worst_notch(&engine) < 1.0);
}

/// Where a joint falls inside an edge the garment gets a notch of its own, on the seam line at
/// the place the band says.
#[test]
fn a_joint_with_nothing_to_meet_is_marked_on_the_garment() {
    let mut joints = 0;
    for (name, curve) in [
        ("gonna-ruota", HEM),
        ("gonna-guidata", HEM),
        ("abito-lungo", CurveId(11)),
        ("abito-monospalla", CurveId(13)),
    ] {
        for size in [38, 54] {
            let engine = load(name, size);
            // A hem as wide as it goes.
            for deg in [120.0, 300.0] {
                let fan = Edit::SetHemFan {
                    curve,
                    deg: Some(deg),
                };
                let mut doc = engine.document().clone();
                if doc.apply(&fan).is_err() {
                    continue;
                }
                let json = serde_json::to_string(&doc).expect("a document");
                let mut wide = open(json);
                resize(&mut wide, size);
                let count = |e: &Engine| -> usize {
                    let pattern = &e.scene().pattern;
                    let ids: Vec<_> = pattern.seam_pieces().collect();
                    ids.iter()
                        .map(|id| pattern.notches(*id).map_or(0, <[_]>::len))
                        .sum()
                };
                let before = count(&wide);
                set(&mut wide, curve, Some(40.0));
                if shown(&wide, curve).problem.is_some() {
                    continue;
                }
                let pattern = &wide.scene().pattern;
                let own = pattern.bands().joints();
                assert_eq!(count(&wide), before + own.len(), "{name} {size}");
                for joint in own {
                    let id = pattern
                        .seam_pieces()
                        .nth(joint.piece as usize)
                        .expect("a piece");
                    let marks = pattern.notches(id).expect("notches");
                    let near = marks.iter().any(|m| {
                        m.kind == NotchMarkKind::Snip
                            && (m.from - joint.at).perp_dot(joint.dir).abs() < 1e-6
                            && (m.from - joint.at).dot(joint.dir) > 0.0
                    });
                    assert!(near, "{name} {size}: {joint:?} in {marks:?}");
                }
                // Every joint the band speaks of has its mark, and every mark its joint: one for
                // the two halves of a piece cut twice or on the fold.
                let ids: Vec<_> = pattern.seam_pieces().collect();
                let same = |n: &mou_core::BandNotchView, j: &mou_pattern::seams::Notch| {
                    let o = n.origins[0];
                    (o.piece, o.edge) == (ids[j.piece as usize], j.edge)
                        && (o.along_mm - j.s_mm).abs() < 1e-6
                };
                let said = view(&wide).band_notches.iter();
                let said: Vec<_> = said.filter(|n| n.mark == BandMarkView::Joint).collect();
                assert!(said.iter().all(|n| own.iter().any(|j| same(n, j))));
                assert!(own.iter().all(|j| said.iter().any(|n| same(n, j))));
                joints += own.len();
            }
        }
    }
    assert!(
        joints > 0,
        "no garment here has a joint with nothing to meet"
    );
}

/// On the print, one size and several nested: the piece is there, and nesting lays the left
/// ends one on the other.
#[test]
fn a_band_is_printed_alone_and_nested() {
    let mut engine = load("gonna-piega", 44);
    let words = |pdf: &[u8]| {
        let pages = pdf_read::read(pdf).pages;
        pages
            .iter()
            .flat_map(|p| p.texts.clone())
            .collect::<Vec<_>>()
            .join(" ")
    };
    for paper in [Paper::A0, Paper::A4] {
        assert!(!words(&print(&mut engine, paper, &[])).contains("Cinturino"));
    }
    set(&mut engine, WAIST, Some(40.0));
    for paper in [Paper::A0, Paper::A4] {
        let said = words(&print(&mut engine, paper, &[]));
        assert!(
            said.contains("Cinturino: tagliare 1 + 1 in tela adesiva"),
            "{said}"
        );
    }
    engine.submit(Command::CheckSizes {});
    settle(&mut engine);
    for paper in [Paper::A0, Paper::A4] {
        let said = words(&print(&mut engine, paper, &[38, 44, 54]));
        assert!(
            said.contains("Cinturino: tagliare 1 + 1 in tela adesiva"),
            "{said}"
        );
    }
}

/// The band is not on the garment as worn yet (M8-T17): put, changed or taken away it does not
/// make another garment, which would fall again.
#[test]
fn a_band_makes_no_new_garment() {
    let mut engine = load("gonna-guidata", 44);
    let mut scene = DrapeScene::new();
    let mut worn = |engine: &Engine| {
        scene.update(&DrapeInput {
            body: &engine.scene().body,
            pattern: &engine.scene().pattern,
            on: true,
            curves_done: true,
            clock: None,
            hold: false,
        });
        assert_eq!(scene.status(), DrapeStatus::Ready);
        scene.revision()
    };
    let revision = worn(&engine);
    for mm in [Some(40.0), Some(65.0), None] {
        set(&mut engine, WAIST, mm);
        assert_eq!(worn(&engine), revision, "{mm:?}");
    }
}

/// An edit of the walk below.
fn walk() -> impl Strategy<Value = Edit> {
    let height =
        prop_oneof![1 => Just(None), 4 => (4..=16_u32).prop_map(|k| Some(f64::from(5 * k)))];
    let zip = proptest::option::of((any::<bool>(), 1..60_u32));
    prop_oneof![
        4 => (0..3_u32, height).prop_map(|(c, mm)| Edit::SetBand { curve: CurveId(c), mm }),
        2 => (prop_oneof![Just(2), Just(CurveId::CENTRE_BACK.0)], zip).prop_map(|(c, zip)| {
            Edit::SetClosure {
                curve: CurveId(c),
                closure: zip.map(|(end, k)| Closure {
                    from: if end { ClosureFrom::End } else { ClosureFrom::Start },
                    mm: Some(f64::from(k) * 10.0),
                    kind: ClosureKind::Zip,
                }),
            }
        }),
        1 => (0..2_u32, 0..30_u32).prop_map(|(c, k)| Edit::SetCurveDrop {
            curve: CurveId(c),
            mm: f64::from(k) * 10.0,
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 12,
        ..ProptestConfig::default()
    })]

    /// After any edits, Annulla and Ripeti the table is that of a new engine with the same
    /// document, to the bit; all undone, the one of the start.
    #[test]
    fn any_walk_gives_the_table_of_a_new_engine(
        steps in proptest::collection::vec((walk(), 0..4_u32), 1..7),
        size in proptest::sample::select(SIZES.to_vec()),
    ) {
        let mut engine = load("gonna-guidata", size);
        let start = (engine.document().clone(), table(&mut engine));
        let mut done = 0;
        for (step, back) in steps {
            let before = engine.history().undo_steps();
            edit(&mut engine, step);
            done += engine.history().undo_steps() - before;
            let after = (engine.document().clone(), table(&mut engine));
            if back == 0 && done > 0 {
                engine.submit(Command::Undo {});
                settle(&mut engine);
                engine.submit(Command::Redo {});
                let again = table(&mut engine);
                prop_assert_eq!(engine.document(), &after.0);
                prop_assert_eq!(&again, &after.1);
            }
            let json = serde_json::to_string(engine.document()).expect("a document");
            let mut fresh = open(json);
            prop_assert_eq!(&table(&mut fresh), &after.1);
        }
        for _ in 0..done {
            engine.submit(Command::Undo {});
        }
        prop_assert_eq!(&table(&mut engine), &start.1);
        prop_assert_eq!(engine.document(), &start.0);
    }
}
