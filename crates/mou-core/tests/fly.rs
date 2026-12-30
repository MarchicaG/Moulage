//! The pieces of the fly on the table, on the fabric and in the sewing (M8,
//! `docs/plans/M8-patta.md`, T3), at the nine sizes of the trousers.

#[path = "common/fly.rs"]
#[allow(dead_code)]
mod fly;

use fly::{FRONT, SIZES, band, close, edit, far, load, points, view};
use mou_core::scene::fly::{FLY_BAND_MM, FlyPart};
use mou_core::{
    ClosureKind, EdgeKey, Edit, ExtraKind, FabricView, FlyProblem, PatternView, SewingStepKind,
};

/// The facing and the shield are cut, shown and counted; the facing fits the front it is sewn to,
/// along the centre and at the waist.
#[test]
fn the_two_pieces_at_every_size() {
    for size in SIZES {
        let mut engine = load("pantaloni", size);
        close(&mut engine, ClosureKind::Zip, 160.0);
        let zip = view(&engine).clone();
        assert!(zip.flies.is_empty() && zip.extras.is_empty(), "{size}");
        close(&mut engine, ClosureKind::Fly, 160.0);
        let pattern = &engine.scene().pattern;
        let set = pattern.flies();
        assert_eq!((set.flies().len(), set.held().count()), (1, 1), "{size}");
        let own = &set.flies()[0];
        let open = pattern.closures().closures[0].total_mm;
        assert!((open - 160.0).abs() < 1.0, "{size}: {open}");

        let shown = view(&engine);
        let kinds: Vec<_> = shown.extras.iter().map(|e| e.kind).collect();
        assert_eq!(
            kinds,
            [ExtraKind::FlyFacing, ExtraKind::FlyShield],
            "{size}"
        );
        let (facing, shield) = (&set.parts()[0], &set.parts()[1]);
        assert_eq!(
            (facing.part, shield.part),
            (FlyPart::Facing, FlyPart::Shield)
        );
        let long = facing.piece.edges[0].len_mm;
        assert!((long - open).abs() < 0.5, "{size}: {long}");
        let [a, b] = shield.cut.bbox;
        let sides = (b - a).to_array();
        let want = [100.0, open + 55.0];
        assert!((sides[0] - want[0]).abs() < 0.1, "{size}: {sides:?}");
        assert!((sides[1] - want[1]).abs() < 0.6, "{size}: {sides:?}");
        assert!(!facing.marks.is_empty() && shield.fold.is_some());

        // Drawn on the front whose copy lies over, the facing lies on it: so do their cut lines,
        // but along the free side and at the bottom of the facing.
        assert!(own.over_is_copy, "{size}");
        let front = shown.pieces.iter().find(|p| p.id == shown.flies[0].piece);
        let front = front.expect("the front");
        let slot = set.flies()[0].piece as usize;
        let id = pattern.seam_pieces().nth(slot);
        assert_eq!(id, Some(front.id));
        let origin = {
            // The view is from the corner of the room: the same vertex tells where that is.
            let edge = &front.edges[own.edge as usize];
            let line = points(&engine, edge.span);
            let sewn = facing.piece.edge_points(0);
            let top = facing.anchor;
            assert!(sewn.contains(&top));
            let at = [line[0], line[line.len() - 1]];
            // The upper end is the one the facing is measured from: the nearer after the shift.
            at.map(|p| top - p)
        };
        let cut = points(&engine, front.cut_line);
        let mut closed = cut.clone();
        closed.push(cut[0]);
        let off = origin.map(|by| {
            let line = &facing.cut.points;
            let near = line.iter().filter(|p| far(**p - by, &closed) < 0.05);
            near.count()
        });
        assert!(off.iter().any(|&n| n >= 3), "{size}: {off:?}");

        let need = |view: &PatternView| match view.fabric {
            Some(FabricView::Need {
                length_mm,
                interfacing_mm,
                ..
            }) => (length_mm, interfacing_mm),
            _ => panic!("{size}: no fabric"),
        };
        assert!(need(shown).0 >= need(&zip).0, "{size}");
        assert_eq!(need(&zip).1, None, "{size}");
        assert!(need(shown).1.is_some_and(|mm| mm > open), "{size}");
    }
}

/// The step of the fly is where that of the zip was: after the crotch, before the waistband.
#[test]
fn the_fly_is_sewn_where_the_zip_was() {
    let mut engine = load("pantaloni", 44);
    band(&mut engine);
    close(&mut engine, ClosureKind::Zip, 160.0);
    let kinds = |engine: &mou_core::Engine| -> Vec<SewingStepKind> {
        view(engine).sewing.iter().map(|s| s.kind).collect()
    };
    let zip = kinds(&engine);
    close(&mut engine, ClosureKind::Fly, 160.0);
    let own = kinds(&engine);
    let as_fly = |k: &SewingStepKind| match k {
        SewingStepKind::Zip => SewingStepKind::Fly,
        k => *k,
    };
    assert_eq!(own, zip.iter().map(as_fly).collect::<Vec<_>>());
    let at = |kind| own.iter().position(|&k| k == kind);
    assert!(at(SewingStepKind::Fly).expect("the fly") < at(SewingStepKind::Band).expect("band"));
    let step = &view(&engine).sewing[at(SewingStepKind::Fly).expect("the fly")];
    assert_eq!(step.label, view(&engine).flies[0].label);
}

/// The centre of a jumpsuit starts at the neck: the zip stays, and the reason is told.
#[test]
fn a_jumpsuit_keeps_its_zip() {
    let mut engine = load("tuta", 44);
    close(&mut engine, ClosureKind::Zip, 160.0);
    let zip = view(&engine).clone();
    close(&mut engine, ClosureKind::Fly, 160.0);
    let own = view(&engine);
    assert_eq!(own.flies.len(), 1);
    assert_eq!(own.flies[0].problem, Some(FlyProblem::NotWaist));
    assert_eq!(own.flies[0].stitch.count, 0);
    assert_eq!((&own.extras, &own.sewing), (&zip.extras, &zip.sewing));
    assert_eq!(own.closure_marks, zip.closure_marks);
    assert_eq!(engine.scene().pattern.closures().closures[0].problem, None);
}

/// A margin of the centre narrower than the fly takes gives way along it; a wider one is that of
/// the facing too. The left front folds all of it but 5 mm, and the shield, its cut edge on that of
/// the fold, ends where the waistband does.
#[test]
fn the_margin_of_the_centre() {
    for (mm, want) in [(10.0, 15.0), (20.0, 20.0)] {
        let mut engine = load("pantaloni", 44);
        close(&mut engine, ClosureKind::Fly, 160.0);
        let piece = view(&engine).flies[0].piece;
        let curve = FRONT;
        let (edge, mm) = (EdgeKey { piece, curve }, Some(mm));
        edit(&mut engine, Edit::SetEdgeAllowance { edge, mm });
        let pattern = &engine.scene().pattern;
        let own = &pattern.flies().flies()[0];
        assert!((own.margin_mm - want).abs() < 1e-9, "{}", own.margin_mm);
        let shown = view(&engine);
        let front = shown.pieces.iter().find(|p| p.id == piece).expect("it");
        let line = points(&engine, front.edges[own.edge as usize].span);
        let mut cut = points(&engine, front.cut_line);
        cut.push(cut[0]);
        // Half way down the opening, from the upper end: 80 mm.
        let down = pattern.closures().edges_of(own.closure).next();
        let down = down.expect("an edge").chain_mm;
        let mut line = line;
        if down[0] > down[1] {
            line.reverse();
        }
        let at = line.iter().find(|p| p.distance(line[0]) > 80.0);
        let depth = far(*at.expect("a point"), &cut);
        assert!((depth - want).abs() < 0.1, "{depth} for {want}");
        let [a, b] = pattern.flies().parts()[1].cut.bbox;
        let (fold, folded) = (want - 5.0, 0.5 * (b.x - a.x));
        let shield_ends = 5.0 - fold + folded;
        assert!((shield_ends - FLY_BAND_MM).abs() < 0.1, "{shield_ends}");
    }
}
