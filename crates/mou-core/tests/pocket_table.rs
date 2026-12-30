//! The bags of the pockets on the table, on the fabric and in the print (M8,
//! `docs/plans/M8-tasche.md`, T4): which way round they are cut, their margins, where they come in
//! the lists and in the sewing, one step of undo, the garment worn as without them, and the same
//! table as a new engine after any edit.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::DVec2;
use mou_core::scene::pockets::PocketCuts;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeKey, Edit, EditLabel, Engine,
    ExtraKind, FabricView, GestureId, Mode, Paper, PatternView, PocketProblem, PocketSides,
    SewingStepKind, Slit, Span,
};
use mou_pattern::outline::PatternPiece;
use mou_pattern::pocket::PocketWorkspace;

/// Garments with a side seam that takes a pocket, with its line.
const GARMENTS: [(&str, u32); 6] = [
    ("gonna", 4),
    ("gonna-guidata", 2),
    ("pantaloni", 3),
    ("abito", 14),
    ("abito-monospalla", 14),
    ("tuta", 13),
];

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

fn load(name: &str) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = open(json);
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(1),
    });
    settle(&mut engine);
    engine
}

fn tap(engine: &mut Engine, curve: CurveId, on: bool) {
    engine.submit(Command::SetPocket {
        curve,
        on,
        gesture: GestureId(2),
    });
    settle(engine);
}

fn with_pocket(name: &str, curve: u32) -> Engine {
    let mut engine = load(name);
    tap(&mut engine, CurveId(curve), true);
    let (set, cuts) = engine.scene().pattern.pockets();
    assert_eq!(set.pockets.len(), 1, "{name}");
    assert_eq!(set.pockets[0].problem, None, "{name}");
    assert!(!cuts.parts().is_empty(), "{name}");
    engine
}

fn edit(engine: &mut Engine, edit: Edit) {
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    settle(engine);
}

fn view(engine: &Engine) -> &PatternView {
    engine.scene().pattern.view()
}

fn json(engine: &Engine) -> String {
    serde_json::to_string(engine.document()).expect("a document")
}

/// The table and its geometry.
fn table(engine: &Engine) -> (PatternView, Vec<f32>) {
    let mut shown = view(engine).clone();
    shown.revision = 0;
    (shown, engine.pattern_geometry().to_vec())
}

fn points(engine: &Engine, span: Span) -> Vec<DVec2> {
    let from = 2 * span.offset as usize;
    let xy = engine.pattern_geometry()[from..from + 2 * span.count as usize].chunks(2);
    xy.map(|p| DVec2::new(p[0].into(), p[1].into())).collect()
}

/// From `p` to the line `line`, mm.
fn far(p: DVec2, line: &[DVec2]) -> f64 {
    let to = |w: &[DVec2]| {
        let along = w[1] - w[0];
        let t = (p - w[0]).dot(along) / along.length_squared().max(1e-12);
        p.distance(w[0] + along * t.clamp(0.0, 1.0))
    };
    line.windows(2).map(to).fold(f64::INFINITY, f64::min)
}

fn inside(p: DVec2, ring: &[DVec2]) -> bool {
    let crossed = ring.windows(2).filter(|w| {
        (w[0].y > p.y) != (w[1].y > p.y)
            && p.x < w[0].x + (p.y - w[0].y) / (w[1].y - w[0].y) * (w[1].x - w[0].x)
    });
    crossed.count() % 2 == 1
}

fn length(line: &[DVec2]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// `line` from `a` to `b`, mm along it.
fn part(line: &[DVec2], [a, b]: [f64; 2]) -> [DVec2; 2] {
    [a, b].map(|mut mm| {
        for w in line.windows(2) {
            let len = w[0].distance(w[1]);
            if mm <= len {
                return w[0].lerp(w[1], mm / len.max(1e-12));
            }
            mm -= len;
        }
        line[line.len() - 1]
    })
}

/// The seam line of piece `piece` of the table along pocket 0, its one edge or its two as one, and
/// the stretch on it, mm from its start.
fn sewn_line(engine: &Engine, piece: u32) -> (Vec<DVec2>, [f64; 2]) {
    let pattern = &engine.scene().pattern;
    let id = pattern.seam_pieces().nth(piece as usize).expect("a piece");
    let shown = view(engine).pieces.iter().find(|p| p.id == id);
    let shown = shown.expect("a piece on the table");
    let edges = pattern.pockets().0.edges.iter();
    let mut own: Vec<_> = edges.filter(|e| e.piece == piece).collect();
    own.sort_by_key(|e| e.edge);
    let (mut line, mut ends) = (Vec::new(), [f64::INFINITY, 0.0]);
    for e in own {
        let before = length(&line);
        let [a, b] = e.open_mm.expect("the stretch");
        ends = [ends[0].min(before + a), before + b];
        let points = points(engine, shown.edges[e.edge as usize].span);
        line.extend(points.iter().skip(usize::from(!line.is_empty())));
    }
    (line, ends)
}

/// A bag is the garment gone on beyond the seam: as drawn its sewn edge lies on the stretch of its
/// piece and the bag on the other side, with the right side of the piece. Turned over it would lie
/// on the piece. The other piece has the seam on its other hand, and takes the mirrored bag: always
/// a pair, also of a garment cut once.
#[test]
fn a_bag_is_the_garment_gone_on_beyond_the_seam() {
    for (name, curve) in GARMENTS {
        let engine = with_pocket(name, curve);
        let pattern = &engine.scene().pattern;
        let ids: Vec<_> = pattern.seam_pieces().collect();
        let (set, cuts) = pattern.pockets();
        let pocket = &set.pockets[0];
        let seam = &pattern.seams().seams[pocket.seam as usize];
        let edges = if pocket.below.is_some() { 4 } else { 2 };
        assert_eq!(set.edges.len(), edges, "{name}");
        assert_eq!(edges == 4, ["pantaloni", "tuta"].contains(&name), "{name}");
        let garment = |piece: u32| {
            let mut pieces = view(&engine).pieces.iter();
            pieces
                .find(|p| p.id == ids[piece as usize])
                .expect("a piece")
        };
        // Down the two edges the outlines run opposite ways: one bag of the pair for each.
        let down = set.edges.iter().map(|e| e.chain_mm[0] < e.chain_mm[1]);
        let down: Vec<bool> = down.collect();
        assert_ne!(down[0], down[1], "{name}");
        let twice = pocket.sides == PocketSides::Both;
        assert_eq!(cuts.parts().len(), if twice { 2 } else { 1 }, "{name}");
        let mut lengths = Vec::new();
        for e in &set.edges[..2] {
            let (line, ends) = sewn_line(&engine, e.piece);
            lengths.push(ends[1] - ends[0]);
            // The margin is there, all along the stretch.
            let shown = garment(e.piece);
            let cut_line = points(&engine, shown.cut_line);
            for share in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let at = part(&line, [ends[0] + share * lengths[0], 0.0])[0];
                let depth = far(at, &cut_line);
                assert!(depth >= e.margin_mm - 0.05, "{name}: {depth}");
            }
        }
        assert!((lengths[0] - lengths[1]).abs() < 1.0, "{name}: {lengths:?}");
        for cut in cuts.parts() {
            let print = cut.print();
            assert!(print.mirrored_pair && print.centre.is_empty(), "{name}");
            assert_eq!(cut.of, seam.sides[0].piece, "{name}");
            let own = &set.edges[0];
            assert_eq!((own.piece, own.edge), (cut.of, seam.sides[0].edge));
            let shown = garment(cut.of);
            let (edge, ends) = sewn_line(&engine, own.piece);
            let outline = points(&engine, shown.outline);
            let stretch = part(&edge, ends);
            let line = &cut.piece.edges[0].line;
            let sewn = &cut.piece.points[line.start as usize..line.end as usize];
            assert!((length(sewn) - lengths[0]).abs() < 0.01, "{name}");
            // The upper end of the stretch, where the sizes are nested.
            let top = [sewn[sewn.len() - 1], sewn[0]][usize::from(cut.from_top)];
            assert!(cut.anchor() == top && cut.from_top != down[0], "{name}");
            assert!(sewn.iter().all(|p| p.y >= top.y - 1.0), "{name}");
            // The edge of the piece, run the other way: the frame of the bag is that of the piece.
            let shift = stretch[1] - sewn[0];
            assert!((sewn[sewn.len() - 1] + shift).distance(stretch[0]) < 0.01);
            let worst = sewn.iter().map(|p| far(*p + shift, &edge));
            assert!(worst.fold(0.0, f64::max) < 0.01, "{name}");
            // The middle of the bag, and the same turned over about the seam.
            let middle = cut.piece.label_at + shift;
            let along = (stretch[1] - stretch[0]).normalize();
            let off = middle - stretch[0];
            let over = stretch[0] + 2.0 * off.dot(along) * along - off;
            assert!(!inside(middle, &outline), "{name}");
            assert!(inside(over, &outline), "{name}");
            // A notch at each end of the opening, where the garment has its circle.
            assert_eq!(cut.marks.len(), 2, "{name}");
            let circles = view(&engine).pocket_marks.iter();
            let circles = circles.filter(|m| m.piece == shown.id);
            let circles: Vec<_> = circles.collect();
            assert_eq!(circles.len(), 2, "{name}");
            for circle in circles {
                let at = DVec2::from(circle.at_mm.map(f64::from));
                let off = cut
                    .marks
                    .iter()
                    .map(|m| far(at, &[m.from + shift, m.to + shift]));
                let across = cut.marks.iter().map(|m| {
                    // Across the seam line, from the cut edge: the line of the stroke meets the
                    // circle.
                    let way = (m.to - m.from).normalize();
                    (at - m.from - shift).perp_dot(way).abs()
                });
                let near = off.zip(across).min_by(|a, b| a.0.total_cmp(&b.0));
                assert!(near.is_some_and(|n| n.1 <= 0.01), "{name}: {near:?}");
            }
            // The same margin as the garment, so the cut edges lie together.
            let at = part(sewn, [0.5 * lengths[0], 0.0])[0];
            let depth = far(at, &cut.cut.points);
            assert!((depth - own.margin_mm).abs() < 0.5, "{name}: {depth}");
        }
    }
}

/// Garment, facings, bags, bands; the letters after theirs; the bags on the fabric and the sheets;
/// their step right before that of their seam.
#[test]
fn the_bags_come_after_the_facings_and_before_the_bands() {
    let mut engine = load("gonna-guidata");
    let paper = Some(Paper::A4);
    engine.submit(Command::PreviewPrint {
        paper,
        sizes: Box::default(),
    });
    let side = CurveId(2);
    let steps = |e: &Engine| -> Vec<_> {
        let steps = view(e).sewing.iter();
        steps.map(|s| (s.kind, s.label, s.count)).collect()
    };
    let need = |e: &Engine| match view(e).fabric {
        Some(FabricView::Need { length_mm, .. }) => length_mm,
        other => panic!("{other:?}"),
    };
    edit(
        &mut engine,
        Edit::SetBand {
            curve: CurveId(0),
            mm: Some(40.0),
        },
    );
    let (before, fabric) = (steps(&engine), need(&engine));
    tap(&mut engine, side, true);
    let shown = view(&engine);
    let kinds: Vec<_> = shown
        .extras
        .iter()
        .map(|x| (x.kind, x.band, x.part))
        .collect();
    assert_eq!(
        kinds[..3],
        [
            (ExtraKind::Pocket, 0, 0),
            (ExtraKind::Pocket, 0, 1),
            (ExtraKind::Waistband, 0, 0)
        ]
    );
    let names: Vec<_> = shown.extras.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names[0], "Sacco tasca sinistra, tagliare 2");
    assert_eq!(names[1], "Sacco tasca destra, tagliare 2");
    let pocket = shown.pockets[0];
    assert_eq!((pocket.curve, pocket.problem), (side, None));
    assert_eq!(pocket.sides, PocketSides::Both);
    assert!((pocket.open_mm - 150.0).abs() < 1e-9);
    assert_eq!(pocket.label, shown.bands[0].label + 1);
    assert!(shown.extras[..2].iter().all(|x| x.label == pocket.label));
    assert_eq!((shown.pocket_edges.len(), shown.pocket_marks.len()), (2, 4));
    // The notches of the band still name their own piece.
    assert_ne!(shown.band_notches, []);
    assert!(shown.band_notches.iter().all(|n| n.extra >= 2));
    let pages = shown.pages.as_ref().expect("the sheets");
    assert_eq!(pages.blocked, None);
    assert_eq!(pages.extras.len(), shown.extras.len());
    assert!(need(&engine) >= fabric);

    let after = steps(&engine);
    let at = after.iter().position(|s| s.0 == SewingStepKind::Pocket);
    let at = at.expect("a step");
    assert_eq!(after[at], (SewingStepKind::Pocket, pocket.label, 1));
    let seam = engine.scene().pattern.pockets().0.pockets[0].seam;
    let (_, label, count) = after[at + 1];
    assert!((label..label + count).contains(&seam), "{after:?}");
    let mut rest = after;
    rest.remove(at);
    assert_eq!(rest, before);

    // The facing before the bags.
    edit(
        &mut engine,
        Edit::SetBand {
            curve: CurveId(0),
            mm: None,
        },
    );
    edit(
        &mut engine,
        Edit::SetFacing {
            curve: CurveId(0),
            mm: Some(80.0),
        },
    );
    let shown = view(&engine);
    let kinds: Vec<_> = shown.extras.iter().map(|x| x.kind).collect();
    let bags = kinds.len() - 2;
    assert!(bags > 0 && kinds[..bags].iter().all(|k| *k == ExtraKind::Facing));
    assert!(kinds[bags..].iter().all(|k| *k == ExtraKind::Pocket));
    assert_eq!(shown.pockets[0].label, shown.facings[0].label + 1);
}

/// 15 mm at least along the stretch, the widest of what the two pieces ask, and only while the
/// pocket is there: the document keeps its margins.
#[test]
fn the_margin_along_a_pocket_is_enough_to_sew_it() {
    for (asked, given) in [(0.0, 15.0), (10.0, 15.0), (25.0, 25.0)] {
        let mut engine = load("gonna");
        let side = CurveId(4);
        let first = view(&engine).pieces[0].id;
        let edge = EdgeKey {
            piece: first,
            curve: side,
        };
        edit(
            &mut engine,
            Edit::SetEdgeAllowance {
                edge,
                mm: Some(asked),
            },
        );
        let (document, bare) = (json(&engine), table(&engine));
        tap(&mut engine, side, true);
        let set = engine.scene().pattern.pockets().0;
        assert_eq!(set.pockets[0].problem, None);
        let margins: Vec<f64> = set.edges.iter().map(|e| e.margin_mm).collect();
        assert_eq!(margins, [given; 2]);
        assert!(view(&engine).pieces.iter().all(|p| p.refused.is_none()));
        tap(&mut engine, side, false);
        assert_eq!(json(&engine), document);
        assert!(table(&engine) == bare, "{asked}");
    }
}

/// One step, and the bytes of before; the garment on the body is the same one.
#[test]
fn a_pocket_is_one_step_and_is_not_worn() {
    for (name, curve) in GARMENTS {
        let mut engine = load(name);
        let (document, bare) = (json(&engine), table(&engine));
        let revision = engine.scene().pattern.garment_revision();
        tap(&mut engine, CurveId(curve), true);
        assert_eq!(engine.history().undo_label(), Some(EditLabel::SetPocket));
        assert!(json(&engine).contains(r#""kind":"pocket""#), "{name}");
        assert_eq!(
            engine.scene().pattern.garment_revision(),
            revision,
            "{name}"
        );
        let shown = table(&engine);
        engine.submit(Command::Undo {});
        settle(&mut engine);
        assert_eq!(json(&engine), document, "{name}");
        assert!(table(&engine) == bare, "{name}");
        assert_eq!(
            engine.scene().pattern.garment_revision(),
            revision,
            "{name}"
        );
        engine.submit(Command::Redo {});
        settle(&mut engine);
        assert!(table(&engine) == shown, "{name}");
    }
}

/// A slit on the same seam as long as it can be, whose margin meets that of the pocket: the piece is
/// cut, each stretch with the wider of the two.
#[test]
fn a_slit_below_a_pocket_leaves_the_piece_whole() {
    for (name, curve) in [("gonna", 4), ("gonna-guidata", 2), ("abito-lungo", 14)] {
        let mut engine = with_pocket(name, curve);
        let curve = CurveId(curve);
        let hem = Slit {
            from: ClosureFrom::End,
            mm: 2000.0,
        };
        for from in [ClosureFrom::End, ClosureFrom::Start] {
            let slit = Some(Slit { from, ..hem });
            edit(&mut engine, Edit::SetSlit { curve, slit });
            if view(&engine).slits[0].problem.is_none() {
                break;
            }
        }
        let shown = view(&engine);
        assert_eq!(shown.slits[0].problem, None, "{name}");
        assert_eq!(shown.pockets[0].sides, PocketSides::Right, "{name}");
        assert_eq!(shown.pockets[0].problem, None, "{name}");
        assert!(shown.pieces.iter().all(|p| p.refused.is_none()), "{name}");
        let pattern = &engine.scene().pattern;
        let ids: Vec<_> = pattern.seam_pieces().collect();
        for (set, margin) in [
            (pattern.pockets().0.edges.as_slice(), 15.0),
            (&pattern.slits().edges, 35.0),
        ] {
            for e in set {
                let Some([a, b]) = e.open_mm else { continue };
                let mut pieces = shown.pieces.iter();
                let piece = pieces.find(|p| p.id == ids[e.piece as usize]);
                let piece = piece.expect("a piece");
                let line = points(&engine, piece.edges[e.edge as usize].span);
                let cut = points(&engine, piece.cut_line);
                for share in [0.1, 0.5, 0.9] {
                    let depth = far(part(&line, [a + share * (b - a), 0.0])[0], &cut);
                    assert!(depth >= margin - 0.05, "{name}: {depth} of {margin}");
                }
            }
        }
    }
}

/// Whatever comes before and after, the table is that of a new engine that opens the document.
#[test]
fn any_walk_gives_the_table_of_a_new_engine() {
    let (waist, side) = (CurveId(0), CurveId(2));
    let mut engine = load("gonna-guidata");
    let piece = view(&engine).pieces[0].id;
    let zip = Closure {
        from: ClosureFrom::Start,
        mm: Some(200.0),
        kind: ClosureKind::Zip,
    };
    let allowance = |mm| Edit::SetEdgeAllowance {
        edge: EdgeKey { piece, curve: side },
        mm: Some(mm),
    };
    let walk = [
        Edit::SetFacing {
            curve: waist,
            mm: Some(80.0),
        },
        allowance(30.0),
        Edit::SetClosure {
            curve: side,
            closure: Some(zip),
        },
        Edit::SetFacing {
            curve: waist,
            mm: None,
        },
        Edit::SetCurveDrop {
            curve: CurveId(1),
            mm: 40.0,
        },
        Edit::SetClosure {
            curve: side,
            closure: None,
        },
        Edit::SetBand {
            curve: waist,
            mm: Some(40.0),
        },
        allowance(0.0),
    ];
    tap(&mut engine, side, true);
    let mut sides = Vec::new();
    for (k, step) in walk.into_iter().enumerate() {
        edit(&mut engine, step);
        let new = open(json(&engine));
        let (mut a, mut b) = (table(&engine), table(&new));
        // Where the pieces lie on the table is held.
        for v in [&mut a.0, &mut b.0] {
            assert_eq!(v.pockets.len(), 1);
        }
        assert_eq!(a.0.pockets, b.0.pockets, "{k}");
        assert_eq!(a.0.extras, b.0.extras, "{k}");
        assert_eq!(a.0.pieces, b.0.pieces, "{k}");
        assert_eq!(a.0.sewing, b.0.sewing, "{k}");
        assert!(a.1 == b.1, "{k}: geometry");
        sides.push(a.0.pockets[0].sides);
    }
    assert!(sides.contains(&PocketSides::Right) && sides.contains(&PocketSides::Both));
}

/// A size too short for the pocket the others have is another garment: not printed with them. Each
/// alone is.
#[test]
fn sizes_with_and_without_a_pocket_do_not_nest() {
    let mut engine = load("gonna-guidata");
    let (hem, side) = (CurveId(1), CurveId(2));
    let drop = |mm| Edit::SetCurveDrop { curve: hem, mm };
    edit(&mut engine, drop(400.0));
    tap(&mut engine, side, true);
    let print = |engine: &mut Engine, sizes: &[u32]| {
        engine.submit(Command::ExportPdf {
            paper: Paper::A4,
            title: None,
            sizes: Box::new(sizes.to_vec()),
        });
        engine.process();
        let pdf = engine.take_export();
        let said = engine.write_update_json().unwrap_or_default().to_owned();
        (pdf.starts_with(b"%PDF-"), said)
    };
    let (printed, why) = print(&mut engine, &[38, 54]);
    assert!(printed, "{why}");
    let mut found = 0;
    for mm in 120..180 {
        edit(&mut engine, drop(f64::from(mm)));
        let mut holds = [38, 54].map(|size| {
            engine.submit(Command::ApplySize {
                size,
                gesture: GestureId(5),
            });
            settle(&mut engine);
            view(&engine).pockets[0].problem.is_none()
        });
        holds.sort_unstable();
        if holds != [false, true] {
            continue;
        }
        found += 1;
        let (printed, why) = print(&mut engine, &[38, 54]);
        assert!(
            !printed && why.contains(r#""type":"structure""#),
            "{mm}: {why}"
        );
        for size in [38, 54] {
            let (printed, why) = print(&mut engine, &[size]);
            assert!(printed, "{mm} {size}: {why}");
        }
        break;
    }
    assert_eq!(found, 1, "a length where one size alone has it");
}

/// The handle of a hem has room below the last row of the garment, and only there with facings or
/// bags on the table.
#[test]
fn the_rows_of_facings_and_bags_leave_room_to_the_hems() {
    let air = |engine: &Engine| {
        let shown = view(engine);
        let bottom = |at: [f32; 2], cut: Span| {
            let ys = points(engine, cut).into_iter().map(|p| p.y);
            f64::from(at[1]) + ys.fold(0.0, f64::max)
        };
        let garment = shown.pieces.iter().map(|p| bottom(p.at_mm, p.cut_line));
        let garment = garment.fold(0.0, f64::max);
        let tops = shown.extras.iter().map(|x| f64::from(x.at_mm[1]));
        let below = tops.filter(|y| *y > 1.0).fold(f64::INFINITY, f64::min);
        let ends = shown.extras.iter().map(|x| bottom(x.at_mm, x.cut_line));
        assert!(ends.fold(garment, f64::max) <= f64::from(shown.table_mm[1]) + 0.01);
        below - garment
    };
    let mut engine = with_pocket("abito", 14);
    for curve in view(&engine).faceable.clone() {
        edit(
            &mut engine,
            Edit::SetFacing {
                curve,
                mm: Some(60.0),
            },
        );
    }
    let below = air(&engine);
    // Infinite with nothing below the garment.
    assert!((139.0..1e6).contains(&below), "{below}");
}

/// The bags are printed, alone and with the other sizes.
#[test]
fn the_bags_are_printed_and_nest() {
    for (name, curve) in [("gonna", 4), ("abito-monospalla", 14)] {
        let mut engine = with_pocket(name, curve);
        for sizes in [vec![], vec![40, 44, 48]] {
            engine.submit(Command::ExportPdf {
                paper: Paper::A0,
                title: None,
                sizes: Box::new(sizes.clone()),
            });
            engine.process();
            let pdf = engine.take_export();
            let why = engine.write_update_json().unwrap_or_default();
            assert!(pdf.starts_with(b"%PDF-"), "{name} {sizes:?}: {why}");
            let words = pdf_read::read(&pdf).pages;
            let words: Vec<String> = words.into_iter().flat_map(|p| p.texts).collect();
            assert!(words.iter().any(|w| w.contains("Sacco tasca")), "{name}");
        }
    }
}

/// The bag is for both pieces of the seam: if either curves too tightly along the stretch there is
/// no pocket, whichever of the two the bag is read from. The limit is an arc of radius 150 mm.
#[test]
fn a_seam_too_curved_on_either_piece_takes_no_bag() {
    for name in ["gonna-guidata", "pantaloni"] {
        let curve = GARMENTS.iter().find(|g| g.0 == name).expect("listed").1;
        let engine = with_pocket(name, curve);
        let pattern = &engine.scene().pattern;
        let outlines: Vec<_> = pattern
            .seam_pieces()
            .map(|id| pattern.opened(id).expect("an outline").clone())
            .collect();
        let (set, _) = pattern.pockets();
        let [from, to] = set.pockets[0].span;
        let seam = &pattern.seams().seams[set.pockets[0].seam as usize];
        let cut = |outlines: &[PatternPiece]| {
            let mut set = set.clone();
            PocketCuts::default().cut(
                &mut set,
                pattern.seams(),
                |piece| outlines.get(piece as usize),
                0,
                &mut PocketWorkspace::new(),
                None,
            );
            (set.pockets[0].problem, set.edges.len())
        };
        // The side of `piece` straight down but along the stretch, an arc of radius `radius`: each
        // point as far down the side as it was, on the one edge or on the two of the stretch.
        let bent = |piece: u32, radius: f64| {
            let at = |mm: f64| {
                let turn = (mm.clamp(from, to) - from) / radius;
                let arc = radius * DVec2::new(1.0 - turn.cos(), turn.sin());
                let after = (mm - to).max(0.0) * DVec2::new(turn.sin(), turn.cos());
                DVec2::new(0.0, mm.min(from)) + arc + after
            };
            let mut bent = outlines.clone();
            let own = &mut bent[piece as usize];
            for e in set.edges.iter().filter(|e| e.piece == piece) {
                let line = own.edges[e.edge as usize].line.clone();
                let line = &mut own.points[line.start as usize..line.end as usize];
                let (len, [first, last]) = (length(line), e.chain_mm);
                let (mut mm, mut before) = (0.0, line[0]);
                for p in &mut *line {
                    mm += before.distance(*p);
                    before = *p;
                    *p = at(first + (last - first) * mm / len);
                }
                own.edges[e.edge as usize].len_mm = length(line);
            }
            bent
        };
        assert_eq!(cut(&outlines), (None, set.edges.len()), "{name}");
        for piece in seam.sides.iter().map(|side| side.piece) {
            for radius in [100.0, 130.0, -100.0, -130.0] {
                let refused = (Some(PocketProblem::Shape), 0);
                let what = format!("{name}, piece {piece}, radius {radius}");
                assert_eq!(cut(&bent(piece, radius)), refused, "{what}");
            }
            for radius in [170.0, 300.0, -170.0, -300.0] {
                let taken = (None, set.edges.len());
                let what = format!("{name}, piece {piece}, radius {radius}");
                assert_eq!(cut(&bent(piece, radius)), taken, "{what}");
            }
        }
    }
}
