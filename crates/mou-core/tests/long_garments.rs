//! The trousers, the bodice with a long sleeve, the jumpsuit and the long dress (M7,
//! `tests/golden/pantaloni`, `corpetto-manica-lunga`, `tuta`, `abito-lungo`; recipes in
//! `common/long_garments.rs`):
//!
//! - the files are what the recipes write, byte for byte;
//! - at the nine sizes every seam is under 1 mm, no piece is refused, nothing has a warning,
//!   nothing stops the print on A4 or on A0, and the foot and the hand go through the hems;
//! - the grain of the trousers runs down the leg, not along the chord of the crotch;
//! - the legs are straight, on the table and worn: no corner at the knee (`common/leg_shape.rs`);
//! - the shirt (M10, `tests/golden/camicia`) with them: its cuff is a cuff, its hem goes round the hips;
//! - worn, at the sizes 38, 44 and 54, they come to rest sewn and outside the skin.

#[allow(dead_code)]
#[cfg(feature = "gpu")]
#[path = "common/drape_app.rs"]
mod drape_app;
#[path = "common/last_digits.rs"]
mod last_digits;
#[allow(dead_code)]
#[path = "common/leg_shape.rs"]
mod leg_shape;
#[path = "common/long_garments.rs"]
mod long_garments;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use glam::DVec2;
use long_garments::{
    FOOT_MM, JUMPSUIT_DIR, LONG_DRESS_DIR, LONG_SLEEVE_DIR, LegCut, SHIRT_DIR, TROUSERS_DIR,
    briefs, foot, hand, jumpsuit, long_dress, long_sleeve, shirt, trousers, trousers_cut,
    trousers_unmirrored,
};
use make_golden::{apply_size, document_json, golden_dir};
use mou_core::{Command, CurveId, Engine, FlattenIssueKind, Measurement, Paper, SizeState};
use mou_pattern::outline::PatternPiece;

const ALL_SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// A seam whose sides differ by this much or more cannot be sewn, mm (as `golden.rs`).
const SEAM_TOL_MM: f64 = 1.0;
/// The trousers: side in two, inside, dart, centre front of the front and of the back, centre
/// back. The bodice: as `corpetto-piega` (8), the sleeve in the armhole in three, its two seams.
const TROUSERS_SEAMS: usize = 7;
const SLEEVE_SEAMS: usize = 13;
/// Those of the bodice and of the legs, and the waist cut by the mouths of the darts.
const JUMPSUIT_SEAMS: usize = 20;
/// Those of the bodice with the sleeve, the waist, the sides and the centres of the skirt.
const LONG_DRESS_SEAMS: usize = 21;
/// Those of `corpetto-manica-lunga` without the two darts of the waist.
const SHIRT_SEAMS: usize = 11;
/// The cuff of a shirt at the size 44, finished, mm: closed, and a hand passes.
const CUFF_MM: std::ops::RangeInclusive<f64> = 210.0..=240.0;
/// What the hem of the shirt has over the hips at least, mm.
const HIP_EASE_MM: f64 = 80.0;
/// The leg of a piece, from the middle of its hem to its middle this far above it (the knee),
/// follows the grain within this, degrees. With the up of the body as the grain the back is 12
/// off, with the chord of the centre 22 and more (D156).
const KNEE_MM: f64 = 400.0;
const GRAIN_DEG: f64 = 3.0;
/// The sides of a leg are read from the hem to this far above it, mm: the thigh.
const STRAIGHT_MM: f32 = 500.0;
/// The largest corner in them, degrees: at most 1.7 measured, from 19 to 28 with the sides that
/// followed the knee and the calf (before D164).
const PAPER_CORNER_DEG: f32 = 6.0;
/// The largest corner in the outside of the leg once worn, degrees: at most 7.6 measured (54, on
/// the hip), from 14 to 26 before D164.
#[cfg(feature = "gpu")]
const WORN_CORNER_DEG: f32 = 10.0;
/// How creased the front may be at the crotch, radians per metre: at 38, 44 and 54 at most 17.3
/// measured; before D164 31, 18 and 24 in the trousers, 41, 34 and 38 in the jumpsuit.
#[cfg(feature = "gpu")]
const CREASED_PER_M: f32 = 22.0;
/// More round the waist than any ease adds, mm: nothing is held there (`scene::hang`).
#[cfg(feature = "gpu")]
const WHOLE_EASE_MM: f32 = 1000.0;
/// The same of shorts, whose short legs bend with the seat: measured 3.1 at most with the hem 400
/// mm from the ground, 4.6 at 520 (the back at size 54).
const SHORTS_DEG: f64 = 5.0;

fn settle(e: &mut Engine) {
    assert!(e.settle() < mou_core::SETTLE_MAX_UPDATES, "never settles");
}

/// The file `dir` is what `e` has.
fn check_file(e: &Engine, dir: &str) {
    let path = golden_dir().join(dir).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let apart = last_digits::differs(&document_json(e.document()), &text);
    assert_eq!(
        apart, None,
        "tests/golden/{dir}/project.json differs from the recipe; \
         run `cargo run -p mou-core --release --example make_garments`"
    );
}

/// What the hem of a leg has to let through: the foot of the body, and that of a woman.
fn a_foot(e: &Engine) -> f32 {
    foot(e).max(FOOT_MM)
}

/// `e` at the nine sizes: it sews and prints, and what goes through `hem` (`through`, mm)
/// goes through it as it is printed.
fn check_sizes(e: &mut Engine, hem: CurveId, seams: usize, through: fn(&Engine) -> f32) {
    let mut bad = Vec::new();
    for (gesture, size) in (300..).zip(ALL_SIZES) {
        apply_size(e, size, gesture);
        settle(e);
        let (scene, doc) = (e.scene(), e.document());
        let state = scene.pattern.print_state(&scene.pieces, &doc.pieces);
        if state != Some(SizeState::Ok) {
            bad.push(format!("{size}: state {state:?}"));
        }
        let view = scene.pattern.view();
        if view.seams.len() != seams {
            bad.push(format!("{size}: {} seams, not {seams}", view.seams.len()));
        }
        for (k, seam) in view.seams.iter().enumerate() {
            let sewn = (seam.sewn_mm[1] - seam.sewn_mm[0]).abs();
            let off = sewn.max(seam.diff_mm.map_or(0.0, f64::abs));
            if off >= SEAM_TOL_MM {
                bad.push(format!("{size}: seam {k} is {off:.3} mm off"));
            }
        }
        for piece in &view.pieces {
            let name = doc.pieces.get(piece.id).map_or("?", |p| p.name);
            if let Some(refused) = piece.refused {
                bad.push(format!("{size} {name}: refused, {refused:?}"));
            }
            match piece.issue {
                None | Some(FlattenIssueKind::Snug | FlattenIssueKind::Loose) => {}
                Some(issue) => bad.push(format!("{size} {name}: {issue:?}")),
            }
        }
        // What is cut: the hems of the pieces as printed.
        let hems = view.pieces.iter().flat_map(|p| p.edges.iter());
        let hems = hems.filter(|x| x.hem && x.curve == hem);
        let round: f64 = hems.map(|x| x.len_mm).sum();
        println!("{size}: a hem of {round:.1} mm");
        let needed = f64::from(through(e));
        if round < needed {
            bad.push(format!(
                "{size}: a hem of {round:.0} mm, {needed:.0} go through"
            ));
        }
        for paper in [Paper::A4, Paper::A0] {
            e.submit(Command::PreviewPrint {
                paper: Some(paper),
                sizes: Box::default(),
            });
            settle(e);
            let pages = e.scene().pattern.view().pages.clone().expect("a preview");
            if let Some(why) = pages.blocked {
                bad.push(format!("{size} {paper:?}: blocked, {why:?}"));
            }
            for warning in pages.warnings.iter().filter(|w| !w.is_note()) {
                bad.push(format!("{size} {paper:?}: {warning:?}"));
            }
        }
        e.submit(Command::PreviewPrint {
            paper: None,
            sizes: Box::default(),
        });
        settle(e);
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_trousers_sew_and_print_at_the_nine_sizes() {
    let (mut e, hem) = trousers();
    check_file(&e, TROUSERS_DIR);
    check_sizes(&mut e, hem, TROUSERS_SEAMS, a_foot);
}

#[test]
fn the_long_sleeve_sews_and_prints_at_the_nine_sizes() {
    let (mut e, hem) = long_sleeve();
    check_file(&e, LONG_SLEEVE_DIR);
    check_sizes(&mut e, hem, SLEEVE_SEAMS, hand);
}

#[test]
fn the_jumpsuit_sews_and_prints_at_the_nine_sizes() {
    let (mut e, hem) = jumpsuit();
    check_file(&e, JUMPSUIT_DIR);
    check_sizes(&mut e, hem, JUMPSUIT_SEAMS, a_foot);
}

#[test]
fn the_long_dress_sews_and_prints_at_the_nine_sizes() {
    let (mut e, [cuff, _]) = long_dress();
    check_file(&e, LONG_DRESS_DIR);
    check_sizes(&mut e, cuff, LONG_DRESS_SEAMS, hand);
}

#[test]
fn the_shirt_sews_and_prints_at_the_nine_sizes() {
    let (mut e, end) = shirt();
    check_file(&e, SHIRT_DIR);
    check_sizes(&mut e, end, SHIRT_SEAMS, hand);
}

/// The cuff of the shirt lets the hand through closed, is that of a shop at the size 44 and is as long
/// as the sleeve gathered into it; the collar and the buttons hold; the hem goes round the hips.
#[test]
fn the_shirt_has_a_real_cuff_and_goes_round_the_hips() {
    let (mut e, end) = shirt();
    for (gesture, size) in (300..).zip(ALL_SIZES) {
        apply_size(&mut e, size, gesture);
        settle(&mut e);
        let view = e.scene().pattern.view();
        let [cuff] = view.cuffs[..] else {
            panic!("{size}: {:?}", view.cuffs);
        };
        assert_eq!((cuff.problem, cuff.opens_mm), (None, None), "{size}");
        assert!(
            cuff.len_mm >= f64::from(hand(&e)) + 20.0,
            "{size}: {cuff:?}"
        );
        assert!(size != 44 || CUFF_MM.contains(&cuff.len_mm), "{cuff:?}");
        let edges = || view.pieces.iter().flat_map(|p| &p.edges);
        let sleeve: f64 = edges()
            .filter(|x| x.curve == end)
            .map(|x| x.gather.expect("gathered").to_mm)
            .sum();
        assert!((sleeve - cuff.len_mm).abs() < 0.01, "{size}: {sleeve}");
        assert!(
            view.collars.iter().all(|c| c.problem.is_none()) && view.collars.len() == 1,
            "{size}: {:?}",
            view.collars
        );
        assert!(
            view.laps.iter().all(|l| l.problem.is_none()) && view.laps.len() == 1,
            "{size}: {:?}",
            view.laps
        );
        // Half the garment on the table.
        let hem: f64 = edges()
            .filter(|x| x.hem && x.curve != end)
            .map(|x| 2.0 * x.len_mm)
            .sum();
        let hips = e.document().avatar.measurements.get(Measurement::Hips);
        println!(
            "{size}: cuff {:.1}, hem {hem:.0}, hips {hips:.0}",
            cuff.len_mm
        );
        assert!(hem >= hips + HIP_EASE_MM, "{size}: {hem} round {hips}");
    }
}

/// The sides of the legs of `e` have no corner on the table, at the nine sizes: a leg that goes
/// in at the knee and out at the calf is a bell with a corner once it is worn.
fn check_straight(e: &mut Engine, hem: CurveId, what: &str) {
    let mut bad = Vec::new();
    for (gesture, size) in (300..).zip(ALL_SIZES) {
        apply_size(e, size, gesture);
        settle(e);
        for piece in e.document().pieces.iter() {
            let outline = e.scene().pattern.outline(piece.id).expect("flat");
            if !outline.edges.iter().any(|edge| edge.curve == hem.0) {
                continue;
            }
            let (corner, at) = leg_shape::paper_corner(outline, hem.0, STRAIGHT_MM);
            let line = format!(
                "{what} {size} {}: {corner:.1} degrees, {at:.0} mm up",
                piece.name
            );
            println!("{line}");
            if corner.is_nan() || corner >= PAPER_CORNER_DEG {
                bad.push(line);
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_legs_of_the_trousers_are_straight_on_the_table() {
    let (mut e, hem) = trousers();
    check_straight(&mut e, hem, "trousers");
}

#[test]
fn the_legs_of_the_jumpsuit_are_straight_on_the_table() {
    let (mut e, hem) = jumpsuit();
    check_straight(&mut e, hem, "jumpsuit");
}

/// The angle, degrees, between the grain and the leg of `piece`: the line from the middle of its
/// hem, along `hem`, to its middle `knee_mm` above.
fn off_grain(piece: &PatternPiece, hem: CurveId, knee_mm: f64) -> f64 {
    let (mut sum, mut length) = (DVec2::ZERO, 0.0);
    for (k, edge) in piece.edges.iter().enumerate() {
        if edge.curve == hem.0 {
            for w in piece.edge_points(k).windows(2) {
                let len = w[0].distance(w[1]);
                sum += (w[0] + w[1]) * (0.5 * len);
                length += len;
            }
        }
    }
    let hem = sum / length;
    let y = hem.y - knee_mm;
    let next = piece.points.iter().cycle().skip(1);
    let (mut left, mut right) = (f64::MAX, f64::MIN);
    for (a, b) in piece.points.iter().zip(next) {
        if (a.y - y) * (b.y - y) < 0.0 {
            let x = a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
            (left, right) = (left.min(x), right.max(x));
        }
    }
    let leg = DVec2::new(f64::midpoint(left, right), y) - hem;
    (leg.x / leg.y).atan().to_degrees()
}

/// Legs at the sizes 38, 44 and 54 follow the grain within `most` degrees.
fn check_grain(e: &mut Engine, hem: CurveId, what: &str, knee_mm: f64, most: f64) {
    let mut bad = Vec::new();
    for (gesture, size) in (300..).zip([38, 44, 54]) {
        apply_size(e, size, gesture);
        settle(e);
        for piece in e.document().pieces.iter() {
            let outline = e.scene().pattern.outline(piece.id).expect("flat");
            if !outline.edges.iter().any(|edge| edge.curve == hem.0) {
                continue;
            }
            let off = off_grain(outline, hem, knee_mm);
            println!(
                "{what} {size} {}: the leg {off:.1} degrees off the grain",
                piece.name
            );
            if off.is_nan() || off.abs() >= most {
                bad.push(format!("{what} {size} {}: {off:.1}", piece.name));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The grain of a leg is its axis, wherever the fork is on the middle line.
#[test]
fn the_grain_of_the_trousers_runs_down_the_leg() {
    for fork_mm in [0.0, 35.0, 70.0, 110.0] {
        let cut = LegCut {
            fork_mm,
            ..LegCut::TROUSERS
        };
        let (mut e, hem) = trousers_cut(cut);
        check_grain(&mut e, hem, &format!("fork {fork_mm}"), KNEE_MM, GRAIN_DEG);
    }
}

#[test]
fn the_grain_of_shorts_runs_down_the_leg() {
    for (hem_y, knee_mm) in [(400.0, 220.0), (520.0, 140.0)] {
        let (mut e, hem) = trousers_cut(LegCut {
            hem_y,
            ..LegCut::TROUSERS
        });
        check_grain(&mut e, hem, &format!("hem at {hem_y}"), knee_mm, SHORTS_DEG);
    }
}

#[test]
fn the_grain_of_the_jumpsuit_runs_down_the_leg() {
    let (mut e, hem) = jumpsuit();
    check_grain(&mut e, hem, "jumpsuit", KNEE_MM, GRAIN_DEG);
}

#[test]
fn the_grain_of_trousers_without_the_mirror_runs_down_the_leg() {
    let (mut e, hem) = trousers_unmirrored();
    check_grain(&mut e, hem, "no mirror", KNEE_MM, GRAIN_DEG);
}

/// The angle of the waist of each piece on the table, degrees: it turns as the grain does.
fn waists(e: &Engine) -> Vec<f64> {
    let waist = e.document().lines.curve_ids()[0];
    let pieces = e.document().pieces.iter();
    pieces
        .map(|p| {
            let outline = e.scene().pattern.outline(p.id).expect("flat");
            let mut along = DVec2::ZERO;
            for (k, edge) in outline.edges.iter().enumerate() {
                if edge.curve == waist.0 {
                    let points = outline.edge_points(k);
                    along += *points.last().expect("points") - points[0];
                }
            }
            (along.y / along.x).atan().to_degrees()
        })
        .collect()
}

/// Briefs have no leg: their grain is the up of the body wherever the fork is, and as the line
/// round the leg goes down until they are shorts it turns without a jump.
#[test]
fn the_grain_does_not_jump_from_briefs_to_shorts() {
    let mut bad = Vec::new();
    let mut follow = |what: &str, steps: Vec<(f32, Engine)>, most: f64| {
        let mut before: Option<Vec<f64>> = None;
        for (at, e) in steps {
            let now = waists(&e);
            println!("{what} {at}: waists at {now:.1?} degrees");
            if let Some(before) = before {
                for (a, b) in before.iter().zip(&now) {
                    if (a - b).abs() > most {
                        bad.push(format!("{what} {at}: from {a:.1} to {b:.1}"));
                    }
                }
            }
            before = Some(now);
        }
    };
    let forks = (0..12u8).map(|k| 10.0 * f32::from(k));
    follow("fork", forks.map(|mm| (mm, briefs(0.0, mm))).collect(), 3.0);
    let downs = (0..14u8).map(|k| 10.0 * f32::from(k));
    follow(
        "down",
        downs.map(|mm| (mm, briefs(mm, 35.0))).collect(),
        6.0,
    );
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// `dir` (with `legs` or not) worn at the sizes 38, 44, 54: at rest, every pair of the seams
/// within 1 mm, no vertex nearer than 0.5 mm to the true skin (the criteria of `fabric_garments.rs`).
#[cfg(feature = "gpu")]
fn check_worn(dir: &str, legs: bool) {
    use mou_render::PhysicalSize;
    let path = golden_dir().join(dir).join("project.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    for size in [38, 44, 54] {
        let Some(gpu) = drape_app::gpu_or_skip() else {
            return;
        };
        let mut app = drape_app::app_sized(gpu, &json, PhysicalSize::new(64, 64), size);
        app.engine_mut().submit(Command::SetWorn { on: true });
        drape_app::Clock(0.0).until_still(&mut app);
        let pos = drape_app::positions(&app);
        let scene = app.engine().scene();
        let garment = scene.drape.garment().expect("worn");
        let pairs = scene.drape.sewing().pairs;
        let widest = garment
            .links
            .iter()
            .zip(&garment.link_source)
            .filter(|(_, source)| **source < pairs)
            .map(|(l, _)| pos[l.a as usize].distance(pos[l.b as usize]))
            .fold(0.0, f32::max);
        let body = &scene.body;
        let skin = drape_app::Skin {
            topo: body.topology(),
            pos: body.skin_positions(),
            normals: body.skin_normals(),
            bvh: mou_mesh::bvh::Bvh::build(body.topology(), body.skin_positions()),
        };
        let nearest = pos
            .iter()
            .filter_map(|&p| skin.signed(p))
            .fold(f32::MAX, f32::min);
        println!("{dir} {size}: seams {widest:.2} mm, skin {nearest:.2} mm");
        assert!(widest <= 1.0, "{dir} {size}: a seam {widest} mm open");
        assert!(nearest >= 0.5, "{dir} {size}: {nearest} mm from the skin");
        if legs {
            let crotch = body.landmark(mou_core::LandmarkKey::Crotch).y;
            let (corner, at) = leg_shape::silhouette_corner(&pos);
            let creased = leg_shape::creased_at_crotch(&pos, &garment.indices, crotch);
            println!("{dir} {size}: corner {corner:.1} degrees at {at:.0}, crotch {creased:.1}");
            assert!(
                corner < WORN_CORNER_DEG,
                "{dir} {size}: {corner} degrees at {at} mm"
            );
            assert!(creased < CREASED_PER_M, "{dir} {size}: creased {creased}");
        }
    }
}

/// The trousers with the ease held at the waist (D191) are where they are cut to be, with their
/// fork at the body: as straight, and no more creased at their fork than with the whole ease, when
/// they hang from the hips some 60 mm lower. [`CREASED_PER_M`] is of the cloth in front of the
/// crotch of the body, and so of the belly of trousers that slid: it cannot say this.
#[cfg(feature = "gpu")]
#[test]
fn the_trousers_that_hold_at_the_waist_are_straight() {
    use mou_core::scene::body::test_util::set_waist_girth;
    use mou_render::PhysicalSize;
    let path = golden_dir().join(TROUSERS_DIR).join("project.json");
    let json = std::fs::read_to_string(&path).expect("the trousers");
    for size in [38, 44, 54] {
        let read = |girth: Option<f32>| {
            set_waist_girth(girth);
            let gpu = drape_app::gpu_or_skip()?;
            let mut app = drape_app::app_sized(gpu, &json, PhysicalSize::new(64, 64), size);
            app.engine_mut().submit(Command::SetWorn { on: true });
            drape_app::Clock(0.0).until_still(&mut app);
            let pos = drape_app::positions(&app);
            let garment = app.engine().scene().drape.garment().expect("worn");
            let fork = leg_shape::fork(&pos);
            let creased = leg_shape::creased_at_crotch(&pos, &garment.indices, fork);
            Some((leg_shape::silhouette_corner(&pos), fork, creased))
        };
        let (Some(held), Some(whole)) = (read(None), read(Some(WHOLE_EASE_MM))) else {
            return;
        };
        println!("{size}: held {held:.1?}, whole ease {whole:.1?}");
        let ((corner, at), ..) = held;
        assert!(corner < WORN_CORNER_DEG, "{size}: {corner} degrees at {at}");
        assert!(held.1 > whole.1 + 30.0, "{size}: it slid");
        assert!(held.2 < 1.15 * whole.2, "{size}: creased {}", held.2);
    }
}

/// With the whole ease at the waist, as the limits of the crotch were measured; the trousers as
/// they are have [`the_trousers_that_hold_at_the_waist_are_straight`].
#[cfg(feature = "gpu")]
#[test]
fn the_trousers_are_worn() {
    mou_core::scene::body::test_util::set_waist_girth(Some(WHOLE_EASE_MM));
    check_worn(TROUSERS_DIR, true);
}

#[cfg(feature = "gpu")]
#[test]
fn the_long_sleeve_is_worn() {
    check_worn(LONG_SLEEVE_DIR, false);
}

#[cfg(feature = "gpu")]
#[test]
fn the_jumpsuit_is_worn() {
    check_worn(JUMPSUIT_DIR, true);
}

#[cfg(feature = "gpu")]
#[test]
fn the_long_dress_is_worn() {
    check_worn(LONG_DRESS_DIR, false);
}

#[cfg(feature = "gpu")]
#[test]
fn the_shirt_is_worn() {
    check_worn(SHIRT_DIR, false);
}
