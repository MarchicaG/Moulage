//! A buttoned centre and the facings of the borders that end at it (M8,
//! `docs/plans/M8-bottoni.md`, T4): one piece from the shoulder to the hem.

#[path = "common/lang.rs"]
mod lang;
#[path = "common/pdf_read.rs"]
mod pdf_read;

use glam::Vec3A;
use mou_core::scene::FacingCut;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, ClosureProblem, Command, CurveId, Edit, EditLabel, Engine,
    ExtraKind, GestureId, LapProblem, Mode, NodeId, Paper, Slit,
};
use mou_math::Ray;
use mou_pattern::lap::{LAP_DART_CLEAR_MM, LAP_FACING_IN_MM, LAP_FACING_PAST_MM};
use mou_pattern::piece::RimKind;

const NECK: CurveId = CurveId(0);
const FRONT: CurveId = CurveId::CENTRE_FRONT;

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn load(name: &str) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut engine = Engine::new();
    lang::italian(&mut engine);
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.submit(Command::ApplySize {
        size: 44,
        gesture: GestureId(1),
    });
    settle(&mut engine);
    engine
}

fn edit(engine: &mut Engine, edit: Edit) {
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    settle(engine);
}

fn buttons(engine: &mut Engine, mm: Option<u8>) {
    engine.submit(Command::SetButtons {
        curve: FRONT,
        mm,
        gesture: GestureId(2),
    });
    settle(engine);
}

/// The words of a print of `sizes`.
fn print(engine: &mut Engine, sizes: &[u32]) -> String {
    engine.submit(Command::CheckSizes {});
    settle(engine);
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: None,
        sizes: Box::new(sizes.to_vec()),
    });
    engine.process();
    let pdf = engine.take_export();
    let why = engine.write_update_json().unwrap_or_default();
    assert!(pdf.starts_with(b"%PDF-"), "no PDF: {why}");
    let pages = pdf_read::read(&pdf).pages;
    let words: Vec<String> = pages.iter().flat_map(|p| p.texts.clone()).collect();
    words.join(" ")
}

/// The facing of the neckline loses its front part, which is cut in one with the facing of the
/// front; without buttons it has it back.
#[test]
fn the_front_of_the_neckline_is_cut_with_the_facing_of_the_front() {
    let mut engine = load("corpetto-piega");
    let mm = Some(60.0);
    edit(&mut engine, Edit::SetFacing { curve: NECK, mm });
    let cuts = |e: &Engine| -> Vec<FacingCut> { e.scene().pattern.facings().parts().to_vec() };
    let before = cuts(&engine);

    buttons(&mut engine, Some(12));
    let scene = &engine.scene().pattern;
    let laps = scene.laps();
    assert_eq!(laps.held().count(), 1, "{:?}", laps.laps());
    let front = laps.laps()[0].piece;
    let own = &laps.parts()[0];
    assert!(own.name.starts_with("Paramontura davanti"), "{}", own.name);
    assert!(own.print().mirrored_pair);
    // The border, two ends, the inner edge and the shoulder.
    assert_eq!(own.piece.edges.len(), 5);
    let (facings, parts) = (scene.facings(), cuts(&engine));
    assert!(!parts.is_empty() && parts.iter().all(|p| p.of != front));
    assert_eq!(facings.held().count(), 1);
    let whole = facings.held().next().expect("one").piece.parts.len();
    assert_eq!(parts.len() + 1, whole);
    assert_eq!((0..2).filter(|&p| facings.glued(0, p)).count(), 1);

    let said = print(&mut engine, &[44]);
    assert!(said.contains("Paramontura davanti"), "{said}");
    assert!(said.contains("Paramontura scollo"), "{said}");

    buttons(&mut engine, None);
    let after = cuts(&engine);
    assert_eq!(after.len(), before.len());
    for (a, b) in after.iter().zip(&before) {
        assert_eq!((&a.name, &a.piece, &a.cut), (&b.name, &b.piece, &b.cut));
    }
}

/// Without a facing the neckline keeps its strip on the bias, which ends where the facings of the
/// two fronts do.
#[test]
fn the_strip_of_the_neckline_ends_at_the_facings_of_the_fronts() {
    let long = |engine: &mut Engine, sizes: &[u32]| -> i32 {
        let said = print(engine, sizes);
        let (_, after) = said
            .split_once("Scollo: una striscia in sbieco larga 4 cm e lunga ")
            .unwrap_or_else(|| panic!("no strip: {said}"));
        let cm = after.split(' ').next().expect("a length");
        cm.parse().expect("whole centimetres")
    };
    // One size, and two one on the other.
    for sizes in [&[][..], &[44, 46]] {
        let mut engine = load("corpetto-piega");
        let before = long(&mut engine, sizes);
        buttons(&mut engine, Some(12));
        assert_eq!(engine.scene().pattern.laps().held().count(), 1);
        assert_eq!(long(&mut engine, sizes), before - 9, "{sizes:?}");
    }
}

/// Moves `nodes` to `share` of their distance from the plane of the centre.
fn towards_the_centre(engine: &mut Engine, nodes: &[u32], share: f32) {
    for id in nodes.iter().copied().map(NodeId) {
        let body = &engine.scene().body;
        let surface = body.surface();
        let node = engine.document().lines.node(id).expect("a node");
        let mut from = body
            .surface_point(node)
            .expect("on the body")
            .position(surface.topo, surface.pos);
        let side = from.z.signum();
        (from.x, from.z) = (from.x * share, 1000.0 * side);
        let ray = Ray::new(from, Vec3A::Z * -side);
        let hit = body.raycast(&ray, f32::INFINITY).expect("the body");
        let at = mou_core::scene::anchor(hit.point);
        let moved = engine.apply_line_edit(Edit::MoveNode { id, at }, None, EditLabel::MoveNode);
        moved.expect("a node of the line");
    }
}

/// The skirt with a dart at the back, its waist faced and its centre back buttoned, the dart
/// moved to `share` of its distance from the centre.
fn darted(share: f32) -> Engine {
    let mut engine = load("gonna-piega");
    // The waist from the centre to the dart, then the dart.
    if share < 1.0 {
        towards_the_centre(&mut engine, &[15, 14, 6, 49], share);
    }
    settle(&mut engine);
    let mm = Some(60.0);
    edit(&mut engine, Edit::SetFacing { curve: NECK, mm });
    engine.submit(Command::SetButtons {
        curve: CurveId::CENTRE_BACK,
        mm: Some(12),
        gesture: GestureId(2),
    });
    settle(&mut engine);
    engine
}

/// How far the dart of the back is from its centre: along the waist to its mouth, and the least
/// straight across.
fn dart_mm(engine: &Engine) -> [f64; 2] {
    let scene = &engine.scene().pattern;
    let lap = &scene.laps().laps()[0];
    let id = scene
        .seam_pieces()
        .nth(lap.piece as usize)
        .expect("a piece");
    let outline = scene.opened(id).expect("an outline");
    let centre = outline.edge_points(lap.edge as usize);
    let (a, b) = (centre[0], centre[centre.len() - 1]);
    let inward = (b - a).normalize().perp() * -1.0;
    let count = outline.edges.len();
    let (mut along, mut k) = (0.0, lap.edge as usize);
    loop {
        // The waist comes before a centre that runs down the table, after one that runs up.
        k = (k + if a.y < b.y { count - 1 } else { 1 }) % count;
        if outline.edges[k].kind == RimKind::Dart {
            break;
        }
        along += outline.edges[k].len_mm;
    }
    let darts = (0..count).filter(|&k| outline.edges[k].kind == RimKind::Dart);
    let points = darts.flat_map(|k| outline.edge_points(k));
    let across = points.map(|p| (*p - a).dot(inward).abs());
    [along, across.fold(f64::INFINITY, f64::min)]
}

/// The dart of the garment has its notch on the facing of the front, as far from the centre as its
/// mouth is; and a dart near the centre makes that facing narrower, until there is no room.
#[test]
fn a_dart_has_its_notch_and_its_room() {
    let mut widths = Vec::new();
    for share in [1.0, 0.45, 0.15] {
        let engine = darted(share);
        let scene = &engine.scene().pattern;
        let lap = &scene.laps().laps()[0];
        let [along, across] = dart_mm(&engine);
        println!("{share}: {along} {across} {:?}", lap.problem);
        if across < 15.0 + LAP_FACING_PAST_MM + LAP_DART_CLEAR_MM {
            assert_eq!(lap.problem, Some(LapProblem::Shape));
            widths.push(0.0);
            continue;
        }
        assert_eq!(lap.problem, None);
        let wide = lap.lap.facing_in_mm;
        let want = (across - LAP_DART_CLEAR_MM).min(LAP_FACING_IN_MM);
        assert!((wide - want).abs() < 1e-9, "{wide} for {want}");
        widths.push(wide);

        let part = &scene.laps().parts()[0];
        assert_eq!(
            part.piece.edges.len(),
            5,
            "the facing of the waist is glued"
        );
        let [mark] = part.marks.as_slice() else {
            panic!("{:?}", part.marks);
        };
        // From the notch to the centre along the waist: over the lap it goes on past it.
        let id = scene
            .seam_pieces()
            .nth(lap.piece as usize)
            .expect("a piece");
        let outline = scene.opened(id).expect("an outline");
        let centre = outline.edge_points(lap.edge as usize);
        let (first, last) = (centre[0], centre[centre.len() - 1]);
        // The waist of the facing, from its side to the centre.
        let (centre, waist) = if first.y < last.y {
            (first, part.piece.edge_points(4).to_vec())
        } else {
            let back = part.piece.edge_points(1).iter().rev();
            (last, back.copied().collect())
        };
        // Its notch is where the line of the mark crosses the waist.
        let way = mark.to - mark.from;
        let cross = |k: usize| {
            let (a, d) = (waist[k], waist[k + 1] - waist[k]);
            let t = (mark.to - a).perp_dot(way) / d.perp_dot(way);
            (-1e-6..=1.0 + 1e-6).contains(&t).then(|| (k, a + d * t))
        };
        let crossings = (0..waist.len() - 1).filter_map(cross);
        let (first, at) = crossings
            .min_by(|a, b| a.1.distance(mark.to).total_cmp(&b.1.distance(mark.to)))
            .expect("across the waist");
        let last = waist.iter().position(|p| *p == centre).expect("the centre");
        let long: f64 = waist[first + 1..=last]
            .windows(2)
            .map(|w| w[0].distance(w[1]))
            .sum();
        let long = long + at.distance(waist[first + 1]);
        assert!((long - along).abs() < 0.05, "{long} for {along}");
        assert!(
            engine
                .scene()
                .pattern
                .view()
                .extras
                .iter()
                .any(|e| { e.kind == ExtraKind::FrontFacing && e.notches.count == 2 })
        );
    }
    assert!((widths[0] - LAP_FACING_IN_MM).abs() < 1e-9, "{widths:?}");
    assert!(widths[1] > 20.0 && widths[1] < 44.0, "{widths:?}");
    assert!(widths[2] < 1.0, "{widths:?}");
}

/// A dress whose bodice alone has a dart near the centre: the facing of the skirt is as narrow as
/// that of the bodice, and the inner edges meet at the waist.
#[test]
fn a_row_over_two_pieces_has_one_width_of_facing() {
    let mut engine = load("abito");
    // The waist from the centre to the dart of the bodice, then the tip of the dart.
    towards_the_centre(&mut engine, &[31, 32, 33, 8, 59], 0.35);
    settle(&mut engine);
    buttons(&mut engine, Some(12));

    let scene = &engine.scene().pattern;
    let laps = scene.laps().laps();
    let held: Vec<_> = laps.iter().map(|l| (l.row, l.problem)).collect();
    assert_eq!(held, [(0, None); 2]);
    // The room that the darts leave on each piece.
    let room = |piece: u32, edge: u32| {
        let id = scene.seam_pieces().nth(piece as usize).expect("a piece");
        let outline = scene.opened(id).expect("an outline");
        let centre = outline.edge_points(edge as usize);
        let (a, b) = (centre[0], centre[centre.len() - 1]);
        let across = (b - a).normalize().perp();
        let darts = (0..outline.edges.len()).filter(|&k| outline.edges[k].kind == RimKind::Dart);
        let points = darts.flat_map(|k| outline.edge_points(k));
        let near = points.map(|p| (*p - a).dot(across).abs());
        near.fold(f64::INFINITY, f64::min) - LAP_DART_CLEAR_MM
    };
    let rooms: Vec<f64> = laps.iter().map(|l| room(l.piece, l.edge)).collect();
    println!("{rooms:?}");
    let least = rooms.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(least < LAP_FACING_IN_MM - 1.0, "{rooms:?}");
    assert_eq!(rooms.iter().filter(|&&r| r > LAP_FACING_IN_MM).count(), 1);
    for (lap, part) in laps.iter().zip(scene.laps().parts()) {
        assert!((lap.lap.facing_in_mm - least).abs() < 1e-6);
        // As it is cut: from the border to the inner edge.
        assert_eq!(part.piece.edges.len(), 4);
        let border = part.piece.edge_points(0);
        let (a, b) = (border[0], border[border.len() - 1]);
        let across = (b - a).normalize().perp();
        for p in part.piece.edge_points(2) {
            let wide = (*p - a).dot(across).abs();
            assert!((wide - 15.0 - least).abs() < 0.01, "{wide} for {least}");
        }
    }
    let extras = scene.view().extras.iter();
    let fronts = extras.filter(|e| e.kind == ExtraKind::FrontFacing);
    let heights: Vec<f64> = fronts.map(|e| e.height_mm).collect();
    assert_eq!(heights.len(), 2);
    assert!((heights[0] - heights[1]).abs() < 1e-9, "{heights:?}");
}

/// The facing and the front are sewn edge on edge along the border: at the neckline the facing is
/// cut with the corner of the front, point for point.
#[test]
fn the_corner_of_the_facing_is_that_of_the_front() {
    for name in ["corpetto-piega", "abito"] {
        for faced in [false, true] {
            let mut engine = load(name);
            let mm = faced.then_some(60.0);
            edit(&mut engine, Edit::SetFacing { curve: NECK, mm });
            buttons(&mut engine, Some(12));
            let laps = engine.scene().pattern.laps();
            let mut held = laps.held();
            let lap = held.find(|l| l.buttons_mm[0] < 20.0);
            let lap = lap.expect("the upper lap");
            let part = laps.parts().iter();
            let part = part
                .zip(laps.laps())
                .find(|(_, l)| l.piece == lap.piece)
                .expect("its facing")
                .0;
            let ends = lap.lap.edge;
            let upper = if ends[0].y < ends[1].y {
                ends[0]
            } else {
                ends[1]
            };
            // Beyond the border, the point of the cutting line of the front nearest its end.
            let out = (upper.x - part.piece.label_at.x).signum();
            let points = lap.lap.cut.points.iter().copied();
            let beyond = points.filter(|p| (p.x - upper.x) * out > 9.0);
            let corner = beyond
                .min_by(|a, b| a.distance(upper).total_cmp(&b.distance(upper)))
                .expect("a corner");
            let least = part.cut.points.iter().map(|p| p.distance(corner));
            let least = least.fold(f64::INFINITY, f64::min);
            assert!(least < 1e-9, "{name} {faced}: {least}");
            assert_eq!(part.cut.points.first(), part.cut.points.last());
            // And the neckline between the corner and the centre is the same line.
            let own = part.cut.points.iter().filter(|p| {
                let along = (upper.x - p.x) * out;
                p.distance(upper) < 28.0 && along < 14.0 && along > -9.0
            });
            assert!(own.clone().count() > 1, "{name}");
            for p in own {
                let points = lap.lap.cut.points.iter();
                let least = points.map(|q| q.distance(*p)).fold(f64::INFINITY, f64::min);
                assert!(least < 1e-3, "{name} {faced}: {p} is {least} off");
            }
        }
    }
}

/// The centre is closed by its buttons: neither a zip nor a slit, which say why.
#[test]
fn a_buttoned_centre_takes_no_zip_and_no_slit() {
    let mut engine = load("corpetto-piega");
    buttons(&mut engine, Some(12));
    let closure = Some(Closure {
        from: ClosureFrom::Start,
        mm: Some(200.0),
        kind: ClosureKind::Zip,
    });
    let slit = Some(Slit {
        from: ClosureFrom::End,
        mm: 100.0,
    });
    let curve = FRONT;
    edit(&mut engine, Edit::SetClosure { curve, closure });
    let refused = |set: &mou_core::scene::ClosureSet| -> Vec<_> {
        set.closures.iter().map(|c| (c.curve, c.problem)).collect()
    };
    let want = [(FRONT, Some(ClosureProblem::Buttons))];
    assert_eq!(refused(engine.scene().pattern.closures()), want);
    edit(
        &mut engine,
        Edit::SetClosure {
            curve,
            closure: None,
        },
    );
    edit(&mut engine, Edit::SetSlit { curve, slit });
    assert_eq!(refused(engine.scene().pattern.slits()), want);
    // The buttons stay.
    assert_eq!(engine.scene().pattern.laps().held().count(), 1);
}
