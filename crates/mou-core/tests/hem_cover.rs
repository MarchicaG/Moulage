//! A garment that ends at the waist, let down over the hips: it goes round them, at every size, it is
//! sewn and nested as before, and worn it lies over them. What does not go round the body is a "no"
//! and keeps the pattern from being ready to print, whatever made it so.
//!
//! The garments are those of `tests/golden`, let down along their waist line; their files do not
//! change, and `pdf_bytes.rs` and the golden tables hold the garments that were let down already.

#[cfg(feature = "gpu")]
#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/entry_garment.rs"]
mod entry_garment;
#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

#[cfg(feature = "gpu")]
use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use entry_garment::EntryGarment;
use glam::DVec2;
#[cfg(feature = "gpu")]
use mou_core::DrapeState;
use mou_core::scene::entry::{Place, Verdict};
use mou_core::{
    CentreKind, Command, CurveId, EdgeKey, Edit, EditLabel, Engine, Event, GestureId, Paper,
    PieceId, PrintMissing, PrintMissingWhy, PrintWarning,
};
use mou_mesh::body::{PassageWorkspace, TrunkGirths};
use mou_pattern::hem::{
    HEM_TANGENT_SPAN_MM, HemWorkspace, copy_piece, drop_hem_folded, prolonged_mm,
};
use mou_pattern::outline::PatternPiece;
#[cfg(feature = "gpu")]
use mou_render::PhysicalSize;
use sim_garment::garment;

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// The waist line of every bodice here, where it ends.
const WAIST: CurveId = CurveId(4);
/// The side seam of [`BODICES`]`[1]` and the dart on it.
const SIDE: [u64; 2] = [3, 8];
/// Bodices with sleeves and without, with ease and without, and one as traced by hand.
const BODICES: [&str; 4] = [
    "camicetta/project.json",
    "corpetto-piega/project.json",
    "corpetto-manica/project.json",
    "corpetto-manica/tracciata.json",
];

fn json(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name);
    std::fs::read_to_string(path).expect("a garment")
}

fn edit(engine: &mut Engine, edit: Edit) {
    let gesture = None;
    engine.submit(Command::Edit { edit, gesture });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn let_down(engine: &mut Engine, mm: f64) {
    edit(engine, Edit::SetCurveDrop { curve: WAIST, mm });
}

/// The front and the back of every bodice here.
const FRONT: PieceId = PieceId(0);
const BACK: PieceId = PieceId(1);

/// The centre `curve` of `piece` made a seam: the piece is cut twice and sewn to its twin.
fn seam_down(engine: &mut Engine, piece: PieceId, curve: CurveId) {
    let edge = EdgeKey { piece, curve };
    let kind = Some(CentreKind::Seam);
    edit(engine, Edit::SetEdgeCentre { edge, kind });
}

fn seam_down_the_back(engine: &mut Engine) {
    seam_down(engine, BACK, CurveId::CENTRE_BACK);
}

/// How far the edge of `piece` along `curve` turns where it goes on under the old hem, degrees: above
/// 0 away from the piece, 0 for one that goes on as it arrives. `None` if it is not continued.
fn turn_deg(piece: &PatternPiece, curve: u32) -> Option<f64> {
    let middle = f64::midpoint(piece.bbox[0].x, piece.bbox[1].x);
    let e = piece.edges.iter().position(|e| e.curve == curve)?;
    let [first, last] = prolonged_mm(piece, e);
    // From the new end inwards.
    let mut points = piece.edge_points(e).to_vec();
    if first <= 0.0 {
        points.reverse();
    }
    if first <= 0.0 && last <= 0.0 {
        return None;
    }
    let (new, old) = (points[0], points[1]);
    // Where it was [`HEM_TANGENT_SPAN_MM`] before its old end.
    let mut left = HEM_TANGENT_SPAN_MM;
    let mut back = old;
    for pair in points[1..].windows(2) {
        let step = pair[0].distance(pair[1]);
        back = pair[0].lerp(pair[1], (left / step).min(1.0));
        left -= step;
        if left <= 0.0 {
            break;
        }
    }
    let out = (old.x - middle).signum();
    let lean = |from: DVec2, to: DVec2| ((to.x - from.x) * out).atan2(to.y - from.y);
    Some((lean(old, new) - lean(back, old)).to_degrees())
}

/// The hem along the waist line as it is cut, all round, mm.
fn hem_mm(engine: &Engine) -> f64 {
    let pattern = &engine.scene().pattern;
    let mut sum = 0.0;
    for id in pattern.seam_pieces() {
        let opened = pattern.opened(id).expect("an outline");
        let on = opened.edges.iter().filter(|e| e.curve == WAIST.0);
        sum += 2.0 * on.map(|e| e.len_mm).sum::<f64>();
    }
    sum
}

fn trunk(engine: &Engine) -> TrunkGirths {
    let body = &engine.scene().body;
    let mut trunk = TrunkGirths::default();
    let ws = &mut PassageWorkspace::default();
    trunk.measure(body.asset(), body.skin_positions(), ws);
    trunk
}

fn missing(engine: &Engine) -> Option<PrintMissing> {
    let scene = engine.scene();
    let doc = engine.document();
    scene.pattern.print_missing(&scene.pieces, &doc.pieces)
}

fn waist_y(engine: &Engine) -> f64 {
    let line = engine.scene().body.ref_line(mou_core::RefLineKey::Waist);
    f64::from(line.points[0].y)
}

#[test]
fn a_bodice_let_down_goes_round_the_body_at_every_size() {
    for name in BODICES {
        let text = json(name);
        let mut before = [0.0; 5];
        for size in SIZES {
            let mut engine = garment(&text, size);
            let (trunk, waist, line) = (trunk(&engine), waist_y(&engine), hem_mm(&engine));
            for (k, mm) in [20.0, 50.0, 100.0, 200.0, 250.0].into_iter().enumerate() {
                let what = format!("{name} {size} +{mm}");
                let_down(&mut engine, mm);
                let hem = hem_mm(&engine);
                // The body and the ease it has at the waist.
                let body = trunk.at(waist - mm).expect("the trunk");
                let ease = line - trunk.at(waist).expect("the waist");
                println!("{what}: {hem:.0} mm round a body of {body:.0}");
                assert!(hem > body + ease.max(0.0) - 10.0, "{what}: {hem}, {body}");
                assert!(hem < 1.35 * body, "{what}: no skirt was asked for, {hem}");
                let pattern = &engine.scene().pattern;
                let off = pattern.view().seams.iter().find(|s| s.diff_mm.is_some());
                assert!(off.is_none(), "{what}: {off:?}");
                let entry = pattern.entry().expect("an answer");
                assert_eq!(entry.verdict, Verdict::Yes, "{what}: {entry:?}");
                assert_eq!(missing(&engine), None, "{what}");
                // A larger size is larger.
                assert!(hem > before[k], "{what}");
                before[k] = hem;
            }
        }
    }
}

/// Dragged, back and forth and with the size changed, it is what a new engine says; short by a little
/// it moves by a little.
#[test]
fn a_drag_is_what_a_new_engine_says() {
    let mut engine = garment(&json(BODICES[0]), 38);
    let mut last: Option<f64> = None;
    for step in 0..40 {
        let_down(&mut engine, 5.0 * f64::from(step));
        let hem = hem_mm(&engine);
        if let Some(last) = last {
            assert!((hem - last).abs() < 25.0, "{step}: {last} to {hem}");
        }
        last = Some(hem);
    }
    for (size, mm) in [(54, 195.0), (44, 60.0), (38, 250.0)] {
        let gesture = GestureId(3);
        engine.submit(Command::ApplySize { size, gesture });
        engine.submit(Command::EndGesture { gesture });
        let_down(&mut engine, mm);
        let again = garment(
            &serde_json::to_string(engine.document()).expect("a document"),
            size,
        );
        for id in engine.scene().pattern.seam_pieces() {
            let of = |e: &Engine| e.scene().pattern.opened(id).expect("an outline").clone();
            assert_eq!(of(&engine), of(&again), "{size} +{mm}");
        }
    }
}

/// A fan never takes the room away in silence: small, the blouse goes round the body all the same;
/// one that the waist darts cannot open is refused, as it always was, and not ready to print.
#[test]
fn a_fan_does_not_take_the_room_away() {
    let mut opened = 0;
    for deg in [1.0, 3.0, 20.0, 90.0] {
        let mut engine = garment(&json(BODICES[0]), 44);
        let_down(&mut engine, 200.0);
        let alone = hem_mm(&engine);
        let deg = Some(deg);
        let fan = Edit::SetHemFan { curve: WAIST, deg };
        engine
            .apply_line_edit(fan, None, EditLabel::SetSpread)
            .expect("a fan in range");
        engine.settle();
        let (hem, why) = (hem_mm(&engine), missing(&engine).map(|m| m.why));
        println!("fan {deg:?}: {hem:.0} mm, {alone:.0} without; {why:?}");
        match why {
            None => {
                assert!(hem > alone - 1.0, "{deg:?}: {hem}");
                opened += 1;
            }
            Some(PrintMissingWhy::Blocked { .. }) => {}
            Some(_) => panic!("{deg:?}: {why:?}"),
        }
    }
    assert!(opened >= 2);
}

/// Every size on one sheet.
#[test]
fn let_down_the_sizes_still_nest() {
    let mut engine = garment(&json(BODICES[0]), 44);
    let_down(&mut engine, 250.0);
    let _ = engine.write_update_json();
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(SIZES.to_vec()),
    });
    engine.process();
    let update = engine.write_update_json().expect("an update").to_owned();
    let update: mou_core::UiUpdate = serde_json::from_str(&update).expect("an update");
    let ready = |e: &Event| matches!(e, Event::ExportReady { .. });
    assert!(update.events.iter().any(ready), "{:?}", update.events);
}

/// The hem as it was cut before: its sides straight on from the waist. However a hem comes to be so
/// narrow, the check says no, open all down the front or not, and says where.
#[test]
fn a_hem_too_narrow_for_the_body_is_a_no() {
    for size in [38, 44, 54] {
        let mut engine = garment(&json(BODICES[0]), size);
        let_down(&mut engine, 250.0);
        let mut read = EntryGarment::of(&engine);
        assert_eq!(read.check(&read.worn(&engine)).hem_short, None);
        let mut ws = HemWorkspace::new();
        for part in &mut read.parts {
            let edges = part.outline.edges.iter();
            let free: Vec<bool> = edges.map(|e| e.curve == WAIST.0).collect();
            copy_piece(&part.outline, &mut part.hemmed);
            let done = drop_hem_folded(&mut part.hemmed, &free, &[], WAIST.0, 250.0, &mut ws);
            done.expect("a hem");
            if free.contains(&true) {
                copy_piece(&part.hemmed, &mut part.opened);
            }
        }
        read.find_rings();
        let entry = read.check(&read.worn(&engine));
        println!("{size}: {entry:?}");
        assert_eq!((entry.verdict, entry.at), (Verdict::No, Some(Place::Hips)));
        let short = entry.hem_short.expect("too narrow");
        assert!(short.have_mm < short.need_mm - 250.0, "{short:?}");
        // No zip helps: it says what to widen.
        assert!(entry.remedy.is_none() && entry.widen[0].is_some());
        read.knit = true;
        let entry = read.check(&read.worn(&engine));
        assert_eq!(entry.verdict, Verdict::Stretch);
        assert_eq!(entry.hem_short, None, "how much a knit gives is not known");
    }
}

/// A bodice without side seams, from the centre front to the centre back in one piece, on the fold in
/// front and open behind: both its sides go on straight, so it does not go round the hips. Nothing can
/// be done for it, and it is said: a "no", and a warning that keeps the pattern from being ready.
#[test]
fn the_print_is_not_ready_with_a_hem_too_narrow() {
    // Without the side seam and the bust dart that opens on it, one region.
    let mut doc: serde_json::Value = serde_json::from_str(&json(BODICES[1])).expect("json");
    let curves = doc["lines"]["curves"].as_array_mut().expect("the lines");
    curves.retain(|c| !SIDE.contains(&c["id"].as_u64().expect("an id")));
    doc["pieces"]
        .as_array_mut()
        .expect("the pieces")
        .truncate(1);
    // Open down the back: a seam there would open as a side does.
    doc["edges"]["centres"][0]["piece"] = 0.into();
    let mut engine = garment(&doc.to_string(), 44);
    let narrow = |engine: &Engine| {
        let mut warnings = engine.scene().pattern.print_warnings().into_iter();
        warnings.find(|w| matches!(w, PrintWarning::HemNarrow { .. }))
    };
    assert_eq!(engine.scene().pattern.view().pieces.len(), 1);
    assert_eq!(narrow(&engine), None);
    let_down(&mut engine, 250.0);
    let entry = engine.scene().pattern.entry().expect("an answer");
    println!("{entry:?}");
    assert_eq!((entry.verdict, entry.at), (Verdict::No, Some(Place::Hips)));
    let found = narrow(&engine).expect("a warning");
    println!("{found:?}");
    let PrintWarning::HemNarrow {
        curve,
        piece,
        need_mm,
        have_mm,
    } = found
    else {
        unreachable!()
    };
    assert_eq!((curve, piece), (WAIST, PieceId(0)));
    assert!(have_mm < need_mm - 100.0);
    assert!(!found.is_note() && missing(&engine).is_some());
}

/// A seam down the centre back opens with the sides, by its share of what the body asks, and the bodice
/// is sewn, entered and nested as with the fold. At every size. One down the centre front does not: the
/// seat is behind.
#[test]
fn a_seam_down_the_back_opens_with_the_sides() {
    for name in [BODICES[0], BODICES[1]] {
        let text = json(name);
        for size in SIZES {
            let what = format!("{name} {size}");
            let mut engine = garment(&text, size);
            let (trunk, waist, line) = (trunk(&engine), waist_y(&engine), hem_mm(&engine));
            let turn = |engine: &Engine, piece: PieceId, curve: CurveId| {
                let outline = engine.scene().pattern.opened(piece).expect("an outline");
                turn_deg(outline, curve.0)
            };
            let_down(&mut engine, 250.0);
            // On the fold, or open: straight on.
            let fold = turn(&engine, BACK, CurveId::CENTRE_BACK).expect("continued");
            assert!(fold.abs() < 0.5, "{what}: {fold}");
            // And a seam down the front.
            seam_down(&mut engine, FRONT, CurveId::CENTRE_FRONT);
            let front = turn(&engine, FRONT, CurveId::CENTRE_FRONT).expect("continued");
            assert!(front.abs() < 0.5, "{what}: {front}");
            let mut engine = garment(&text, size);
            let_down(&mut engine, 250.0);
            seam_down_the_back(&mut engine);
            let centre = turn(&engine, BACK, CurveId::CENTRE_BACK).expect("continued");
            let hem = hem_mm(&engine);

            let body = trunk.at(waist - 250.0).expect("the trunk");
            let ease = line - trunk.at(waist).expect("the waist");
            println!(
                "{what}: the centre back turns {centre:.1} degrees out ({fold:.2} on the fold, a \
                 seam down the front {front:.2}), {hem:.0} round {body:.0}"
            );
            assert!(centre > 5.0 && centre < 30.0, "{what}: {centre}");
            assert!(hem > body + ease.max(0.0) - 10.0, "{what}: {hem}, {body}");
            assert!(hem < 1.35 * body, "{what}: no skirt was asked for, {hem}");
            let pattern = &engine.scene().pattern;
            let off = pattern.view().seams.iter().find(|s| s.diff_mm.is_some());
            assert!(off.is_none(), "{what}: {off:?}");
            // The second bodice was open down the back and now has to be pulled on: whether it
            // can is not the matter here, its hem is not what stops it.
            let entry = pattern.entry().expect("an answer");
            assert_eq!(entry.hem_short, None, "{what}: {entry:?}");
            if name == BODICES[0] {
                assert_eq!(entry.verdict, Verdict::Yes, "{what}: {entry:?}");
                assert_eq!(missing(&engine), None, "{what}");
            }
        }
    }
    // Every size on one sheet.
    let mut engine = garment(&json(BODICES[0]), 44);
    seam_down_the_back(&mut engine);
    let_down(&mut engine, 250.0);
    let _ = engine.write_update_json();
    engine.submit(Command::ExportPdf {
        paper: Paper::A0,
        title: None,
        sizes: Box::new(SIZES.to_vec()),
    });
    engine.process();
    let update = engine.write_update_json().expect("an update").to_owned();
    let update: mou_core::UiUpdate = serde_json::from_str(&update).expect("an update");
    let ready = |e: &Event| matches!(e, Event::ExportReady { .. });
    assert!(update.events.iter().any(ready), "{:?}", update.events);
}

/// Worn, a back with a seam down its centre lies over the seat: the room is where the seat is,
/// so the back hangs about as low as the front and its cloth does not fold in under the waist. On the
/// fold the same blouse rode 37, 49 and 53 mm up the seat at these sizes, with a shelf of 35 mm under
/// the waist; with the seam the hem is level at 38, 14 mm up at 44, and at 54 the seat still takes 28.
#[cfg(feature = "gpu")]
#[test]
fn worn_a_back_with_a_seam_lies_over_the_seat() {
    // The size, the most the back hem is above the front one, and the most the cloth of the centre
    // back comes in under the waist, mm.
    for (size, up, shelf) in [(38, 15.0, 12.0), (44, 25.0, 12.0), (54, 40.0, 30.0)] {
        let mut engine = garment(&json(BODICES[0]), size);
        seam_down_the_back(&mut engine);
        let_down(&mut engine, 250.0);
        let text = serde_json::to_string(engine.document()).expect("a document");
        let Some(gpu) = gpu_or_skip() else {
            return;
        };
        let mut app = app_sized(gpu, &text, PhysicalSize::new(320, 240), size);
        app.engine_mut().submit(Command::SetWorn { on: true });
        app.engine_mut().settle();
        let (_, frames) = Clock(0.0).until_still(&mut app);
        assert_eq!(app.engine().drape_view().state, DrapeState::Still {});
        #[expect(clippy::cast_possible_truncation, reason = "millimetres")]
        let waist = waist_y(app.engine()) as f32;
        let cloth = positions(&app);
        // The lowest of the cloth at the two centres, under the waist.
        let lowest = |front: bool| {
            let at = cloth
                .iter()
                .filter(|p| p.x.abs() < 40.0 && (p.z > 0.0) == front);
            at.map(|p| waist - p.y).fold(f32::MIN, f32::max)
        };
        let (front, back) = (lowest(true), lowest(false));
        // The seam of the centre back: where it is at the waist, and the furthest it comes back in
        // towards the body between there and the seat.
        let seam = |from: f32, to: f32| {
            let on = cloth.iter().filter(|p| p.x.abs() < 8.0 && p.z < 0.0);
            on.filter(move |p| waist - p.y > from && waist - p.y < to)
        };
        let out = seam(-10.0, 10.0).map(|p| p.z).fold(f32::MAX, f32::min);
        let inmost = seam(20.0, 120.0).map(|p| p.z).fold(f32::MIN, f32::max);
        println!(
            "{size}: front {front:.0}, back {back:.0} mm under the waist, the centre back comes in \
             by {:.0}, in {frames} frames",
            inmost - out
        );
        assert!(back > front - up, "{size}: {back} against {front}");
        assert!(inmost - out < shelf, "{size}: {inmost} from {out}");
        assert!(frames < 300, "{size}: {frames}");
    }
}

/// Worn, what was let down lies over the hips: it hangs as low as it was let down, but for what the
/// curve of the body takes, and it is still within five seconds. With darts that open on the hem too:
/// the second bodice started squashed beside them, and in 54 took twelve seconds to come down.
#[cfg(feature = "gpu")]
#[test]
fn worn_it_lies_over_the_hips() {
    for (name, size, mm) in [
        (BODICES[0], 38, 250.0),
        (BODICES[0], 44, 250.0),
        (BODICES[0], 54, 250.0),
        (BODICES[1], 54, 200.0),
    ] {
        let mut engine = garment(&json(name), size);
        let_down(&mut engine, mm);
        let text = serde_json::to_string(engine.document()).expect("a document");
        let Some(gpu) = gpu_or_skip() else {
            return;
        };
        let mut app = app_sized(gpu, &text, PhysicalSize::new(320, 240), size);
        app.engine_mut().submit(Command::SetWorn { on: true });
        app.engine_mut().settle();
        let (_, frames) = Clock(0.0).until_still(&mut app);
        assert_eq!(app.engine().drape_view().state, DrapeState::Still {});
        #[expect(clippy::cast_possible_truncation, reason = "millimetres")]
        let waist = waist_y(app.engine()) as f32;
        // Front, left, back and right: the lowest of each quarter.
        let mut low = [f32::MAX; 4];
        for p in positions(&app) {
            if p.x.abs() < 260.0 {
                let quarter = match (p.z > p.x.abs(), p.z < -p.x.abs(), p.x > 0.0) {
                    (true, ..) => 0,
                    (_, true, _) => 2,
                    (.., true) => 1,
                    _ => 3,
                };
                low[quarter] = low[quarter].min(p.y);
            }
        }
        let down = low.map(|y| waist - y);
        println!("{name} {size}: {down:.0?} mm under the waist in {frames} frames");
        let least = mm - 70.0;
        assert!(down.iter().all(|&y| f64::from(y) > least), "{down:?}");
        assert!(frames < 300, "{name} {size}: {frames}");
    }
}

/// The rule is for the trunk: the leg of the trousers and the long sleeve go on as their sides do,
/// until these meet.
#[test]
fn a_leg_and_a_sleeve_go_on_as_they_do() {
    for (name, curve, fits) in [
        ("pantaloni/project.json", CurveId(1), 500.0),
        ("corpetto-manica-lunga/project.json", CurveId(11), 100.0),
    ] {
        let mut engine = garment(&json(name), 44);
        let length = |engine: &Engine| -> f64 {
            let pieces = &engine.scene().pattern.view().pieces;
            let edges = pieces.iter().flat_map(|p| &p.edges);
            let hem = edges.filter(|e| e.hem && e.curve == curve);
            hem.map(|e| e.len_mm).sum()
        };
        let was = length(&engine);
        for (mm, refused) in [(fits, false), (900.0, true)] {
            edit(&mut engine, Edit::SetCurveDrop { curve, mm });
            println!("{name} +{mm}: {was:.0} to {:.0}", length(&engine));
            let pieces = &engine.scene().pattern.view().pieces;
            assert_eq!(pieces.iter().any(|p| p.refused.is_some()), refused);
            assert!(refused || length(&engine) < was, "{name}");
        }
    }
}
