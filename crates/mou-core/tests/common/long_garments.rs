//! Recipes of the trousers, of the bodice with a long sleeve, of the jumpsuit and of the long
//! dress (M7, `docs/plans/M7-capi-note.md`), drawn with the edits of the engine as those of `examples/make_golden.rs`, whose helpers they
//! use: the file that includes this one has that one as `make_golden` at its root.
//!
//! Shared by path by `examples/make_garments.rs`, which writes their documents
//! in `tests/golden/`, and by `tests/long_garments.rs`.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use glam::Vec3A;
use mou_core::scene::anchor;
use mou_core::{
    Anchor, CentreKind, Command, CurveId, CurveKind, EdgeKey, Edit, EditLabel, Engine, GestureId,
    LandmarkKey, Mode, NodeId, PieceId, RefLineKey,
};
use mou_geodesic::Along;
use mou_math::Ray;
use mou_mesh::body::zones::FaceZone;
use mou_mesh::body::{Half, PassageGirths, PassageWorkspace, passage_girths};

use crate::make_golden::lines::landmark;
use crate::make_golden::{
    DRESS_SKIRT, Folded, WHEEL_HEM_ALLOWANCE_MM, add_curve, add_piece, along_geodesic, apply,
    below_on, build_dress, build_folded, engine_at_golden_size, following, nearest_on, nodes_of,
    on_line, on_middle_line, position, wheel_hem,
};

/// Directories under `tests/golden/`.
pub const TROUSERS_DIR: &str = "pantaloni";
pub const LONG_SLEEVE_DIR: &str = "corpetto-manica-lunga";
pub const JUMPSUIT_DIR: &str = "tuta";
pub const LONG_DRESS_DIR: &str = "abito-lungo";
pub const SHIRT_DIR: &str = "camicia";
/// The ease of all, mm ("Comoda").
pub const EASE_MM: f32 = 10.0;
/// How many times its length the hem of the sleeve is opened: closed, the hand does not go
/// through.
const CUFF_FLARE: f64 = 1.3;
/// What the hem of a leg has to measure at least, mm: the feet of real women take 300 to 320
/// from the heel over the instep, more than the foot of the body ([`foot`]). The leg falls
/// straight from the calf (`mou_mesh::body::legs`), so its hem is wide enough as it is traced.
pub const FOOT_MM: f32 = 330.0;
/// Height of the hem of the trousers, mm: above the ankle, where the foot begins (68 mm).
const HEM_Y: f32 = 110.0;
/// The inner seams of the legs start this far in front of the crotch point: with the seam at
/// the crotch point the front has the fold of the groin on it and turned over at size 38 before
/// D164, and it still pulls more. At 25 mm there is a knot of cloth at the fork at 38 and 54.
const FORK_MM: f32 = 35.0;
/// The back dart, mm from the waist.
const DART_MM: f64 = 180.0;
/// The skirt of the long dress is lengthened this far below its line, 40 mm below the waist.
const LONG_DROP_MM: f64 = 800.0;
/// The fan of each of its four panels, degrees, 152 all round: at 40 a panel does not fit a
/// sheet of A0 at size 52 with an ease of 20 mm, at 42 at size 50 with that of the dress.
const LONG_FAN_DEG: f64 = 38.0;
/// The hem of the shirt is this far below its waist line, mm: at the hips.
const SHIRT_DROP_MM: f64 = 200.0;
/// The fan of its front and of its back, degrees: opened by less the hem is tight on the hips, by 10
/// it swings out like a tent.
const SHIRT_FAN_DEG: f64 = 3.0;
/// Its margin, turned twice, mm.
const SHIRT_HEM_ALLOWANCE_MM: f64 = 20.0;
/// How many times the cuff the sleeve of the shirt is wide where it is gathered into it.
const SHIRT_FULLNESS: f64 = 1.4;
/// The cuff of the shirt, finished, mm.
const SHIRT_CUFF_MM: f64 = 60.0;
/// The hem of the sleeve is this far before the wrist, mm.
const BEFORE_WRIST_MM: f32 = 15.0;
/// The back seam of the sleeve passes this far round the arm from the point of the elbow,
/// towards the armpit, degrees: over the point the under sleeve pulls by 14.6% at size 38.
const ELBOW_TURN_DEG: f32 = 50.0;

fn node(e: &mut Engine, at: Anchor) -> NodeId {
    let id = e.new_node_id().expect("ids left");
    apply(e, Edit::AddNode { id, at }, EditLabel::DrawLine);
    id
}

/// The mean of the vertices of the left half (+X) `keep` says.
fn centre_of(e: &Engine, arm: bool, keep: impl Fn(Vec3A) -> bool) -> Vec3A {
    let body = &e.scene().body;
    let (mut sum, mut n) = (Vec3A::ZERO, 0.0_f32);
    for f in 0..body.topology().face_count() {
        let zone = body.zone(mou_mesh::FaceId(f));
        let on_arm = zone.intersects(FaceZone::ARM);
        if on_arm != arm || (!arm && zone.intersects(FaceZone::HAND)) {
            continue;
        }
        for v in body.topology().face_vertices(mou_mesh::FaceId(f)) {
            let p = body.positions()[v.index()];
            if p.x > 0.0 && keep(p) {
                sum += p;
                n += 1.0;
            }
        }
    }
    assert!(n > 0.0, "a section with vertices");
    sum / n
}

/// The point of the left leg at height `y`, `deg` round it from the outside (90: the front).
fn leg_point(e: &Engine, y: f32, deg: f32) -> Anchor {
    let mut centre = centre_of(e, false, |p| (p.y - y).abs() < 6.0);
    centre.y = y;
    let a = deg.to_radians();
    let ray = Ray::new(centre, Vec3A::new(a.cos(), 0.0, a.sin()));
    anchor(e.scene().body.raycast(&ray, 400.0).expect("the leg").point)
}

/// Gives the garment its ease and opens the pattern mode.
fn loosen(e: &mut Engine) {
    e.submit(Command::Edit {
        edit: Edit::SetEase { mm: EASE_MM },
        gesture: None,
    });
    e.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    e.settle();
}

/// [`loosen`], then opens the line `hem` of `pieces` by `ratio`.
fn flare(e: &mut Engine, pieces: [PieceId; 2], hem: CurveId, ratio: f64) {
    loosen(e);
    for piece in pieces {
        let edit = Edit::SetEdgeSpread {
            edge: EdgeKey { piece, curve: hem },
            ratio: Some(ratio),
        };
        apply(e, edit, EditLabel::SetSpread);
    }
    e.settle();
}

/// Where the legs of trousers leave the body, given the mouth `dart` of the back dart on the
/// waist: the fork on the middle line, `fork_mm` in front of the crotch point, the side at the hips, the tip of the back dart.
fn leg_tops(e: &Engine, dart: Anchor, fork_mm: f32) -> [Anchor; 3] {
    use RefLineKey as R;
    let mut scratch = engine_at_golden_size();
    let hips = nearest_on(e, R::Hips, R::SideL, Half::Any);
    // The middle line in front of the crotch point, seen from between the legs.
    let crotch = e.scene().body.landmark(LandmarkKey::Crotch);
    let from = Vec3A::new(0.0, crotch.y - 60.0, crotch.z + fork_mm);
    let hit = e.scene().body.raycast(&Ray::new(from, Vec3A::Y), 400.0);
    let fork = anchor(hit.expect("the body above").point);
    let fork = on_middle_line(e, position(e, fork));
    let below = below_on(e, R::Hips, dart, Half::Back);
    let tip = along_geodesic(&mut scratch, dart, below, Along::FromStart(DART_MM));
    [fork, hips, tip]
}

/// The legs below a waist with the nodes `side` and `dart`: a ring round the ankle, the side
/// and the inside of the leg, the back dart; the pieces `names` (front, back) of the left leg.
/// Returns them and the ring.
fn legs(
    e: &mut Engine,
    [side, dart]: [NodeId; 2],
    [fork, hips, tip]: [NodeId; 3],
    names: [&str; 2],
    cut: LegCut,
) -> ([PieceId; 2], CurveId) {
    // The nodes 0 and 4 of the ring are the ends of the seams of the leg.
    let ring = [0u8, 1, 2, 3, 4, 5, 6, 7].map(|k| {
        let deg = 45.0 * f32::from(k);
        let at = leg_point(e, cut.hem_y, deg);
        node(e, at)
    });
    let mut closed = ring.to_vec();
    closed.push(ring[0]);
    let hem = add_curve(e, CurveKind::Spline, closed);
    let hip_side = [side, hips];
    following(e, CurveKind::Geodesic, RefLineKey::SideL, &hip_side, false);
    // Straight down the outside and the inside of the leg.
    for ends in [[hips, ring[0]], [fork, ring[4]]] {
        add_curve(e, CurveKind::Geodesic, ends.to_vec());
    }
    add_curve(e, CurveKind::Geodesic, vec![dart, tip]);
    let crotch = e.scene().body.landmark(LandmarkKey::Crotch).y;
    let middle = f32::midpoint(crotch, cut.hem_y);
    let seeds = [leg_point(e, middle, 90.0), leg_point(e, middle, -90.0)];
    let front = add_piece(e, names[0], seeds[0]);
    let back = add_piece(e, names[1], seeds[1]);
    ([front, back], hem)
}

/// Sews the edge of each piece along its centre of the body to its copy.
fn sew_centres(e: &mut Engine, edges: &[(PieceId, CurveId)]) {
    for &(piece, curve) in edges {
        let edit = Edit::SetEdgeCentre {
            edge: EdgeKey { piece, curve },
            kind: Some(CentreKind::Seam),
        };
        apply(e, edit, EditLabel::SetCentre);
    }
}

/// The trousers, traced for the mirror: the waist with a back dart, the side down to the
/// ankle, the inside of the leg from the fork to the ankle, a ring round the ankle; pieces
/// "Davanti" and "Dietro", both sewn to their copy along the centres. The fork is in front
/// of the crotch point, so the back has a stretch of the centre front too: a seam as well.
/// Returns the engine, settled in the pattern mode, and the line of the hem.
pub fn trousers() -> (Engine, CurveId) {
    trousers_cut(LegCut::TROUSERS)
}

/// How legs are cut: the fork this far in front of the crotch point, the hem at this height, mm.
#[derive(Clone, Copy, Debug)]
pub struct LegCut {
    pub fork_mm: f32,
    pub hem_y: f32,
}

impl LegCut {
    pub const TROUSERS: Self = Self {
        fork_mm: FORK_MM,
        hem_y: HEM_Y,
    };
}

/// The trousers of [`trousers`], cut as `cut` says.
pub fn trousers_cut(cut: LegCut) -> (Engine, CurveId) {
    use LandmarkKey as L;
    use RefLineKey as R;
    let mut e = engine_at_golden_size();
    let middle = |e: &Engine, key| on_middle_line(e, position(e, landmark(e, key)));
    let (front, side, back) = (
        middle(&e, L::WaistFront),
        landmark(&e, L::WaistSideL),
        middle(&e, L::WaistBack),
    );
    let dart = on_line(&e, R::Waist, L::WaistSideL, L::WaistBack, 0.5);
    let [fork, hips, tip] = leg_tops(&e, dart, cut.fork_mm);
    let [front, side, back, fork, hips, dart, tip] =
        [front, side, back, fork, hips, dart, tip].map(|at| node(&mut e, at));
    let waist = [front, side, dart, back];
    following(&mut e, CurveKind::Spline, R::Waist, &waist, false);
    let names = ["Davanti", "Dietro"];
    let ([front, back], hem) = legs(&mut e, [side, dart], [fork, hips, tip], names, cut);
    e.submit(Command::Edit {
        edit: Edit::SetSymmetry { on: true },
        gesture: None,
    });
    e.process();
    sew_legs(&mut e, [front, back]);
    loosen(&mut e);
    (e, hem)
}

/// Briefs, a garment that ends at the crotch: the waist and the side of the trousers, and round
/// the top of the leg a line from the hips over the thigh, `down_mm` below the crotch point, to
/// the fork, `fork_mm` in front of it. Returns the engine, settled in the pattern mode.
pub fn briefs(down_mm: f32, fork_mm: f32) -> Engine {
    use LandmarkKey as L;
    use RefLineKey as R;
    let mut e = engine_at_golden_size();
    let middle = |e: &Engine, key| on_middle_line(e, position(e, landmark(e, key)));
    let (front, side, back) = (
        middle(&e, L::WaistFront),
        landmark(&e, L::WaistSideL),
        middle(&e, L::WaistBack),
    );
    let dart = on_line(&e, R::Waist, L::WaistSideL, L::WaistBack, 0.5);
    let [fork, hips, _] = leg_tops(&e, dart, fork_mm);
    let [front, side, back, fork, hips] =
        [front, side, back, fork, hips].map(|at| node(&mut e, at));
    following(
        &mut e,
        CurveKind::Spline,
        R::Waist,
        &[front, side, back],
        false,
    );
    following(&mut e, CurveKind::Geodesic, R::SideL, &[side, hips], false);
    let crotch = e.scene().body.landmark(L::Crotch).y;
    for deg in [90.0, -90.0] {
        let thigh = leg_point(&e, crotch - down_mm, deg);
        let thigh = node(&mut e, thigh);
        add_curve(&mut e, CurveKind::Geodesic, vec![hips, thigh, fork]);
    }
    // Between the hips and the crotch, in front and behind.
    let seeds = [Half::Front, Half::Back].map(|half| {
        let hips = nearest_on(&e, R::Hips, R::SideL, Half::Any);
        let centre = if half == Half::Front {
            R::CenterFront
        } else {
            R::CenterBack
        };
        let mid = position(&e, hips).lerp(position(&e, nearest_on(&e, R::Hips, centre, half)), 0.5);
        let out = if half == Half::Front {
            Vec3A::Z
        } else {
            -Vec3A::Z
        };
        let ray = Ray::new(mid + out * 300.0, -out);
        anchor(e.scene().body.raycast(&ray, 400.0).expect("the hips").point)
    });
    let front = add_piece(&mut e, "Davanti", seeds[0]);
    let back = add_piece(&mut e, "Dietro", seeds[1]);
    e.submit(Command::Edit {
        edit: Edit::SetSymmetry { on: true },
        gesture: None,
    });
    e.process();
    sew_legs(&mut e, [front, back]);
    e.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    e.settle();
    e
}

/// The trousers without the mirror: the left leg, closed by two lines along the middle of the
/// body that are lines as the others.
pub fn trousers_unmirrored() -> (Engine, CurveId) {
    let (mut e, hem) = trousers();
    e.submit(Command::Edit {
        edit: Edit::SetSymmetry { on: false },
        gesture: None,
    });
    e.process();
    // The nodes in the order `trousers_cut` made them.
    let nodes = e.document().lines.node_ids().to_vec();
    let [front, _, back, fork] = [nodes[0], nodes[1], nodes[2], nodes[3]];
    let crotch = e.scene().body.landmark(LandmarkKey::Crotch);
    let seat = Ray::new(Vec3A::new(0.0, crotch.y + 60.0, crotch.z - 300.0), Vec3A::Z);
    let seat = e
        .scene()
        .body
        .raycast(&seat, 400.0)
        .expect("the seat")
        .point;
    let seat = on_middle_line(&e, position(&e, anchor(seat)));
    let seat = node(&mut e, seat);
    add_curve(&mut e, CurveKind::Geodesic, vec![front, fork]);
    add_curve(&mut e, CurveKind::Geodesic, vec![fork, seat, back]);
    e.settle();
    (e, hem)
}

/// The centres of the legs `front` and `back`, all seams.
fn sew_legs(e: &mut Engine, [front, back]: [PieceId; 2]) {
    let edges = [
        (front, CurveId::CENTRE_FRONT),
        (back, CurveId::CENTRE_FRONT),
        (back, CurveId::CENTRE_BACK),
    ];
    sew_centres(e, &edges);
}

/// The piece called `name`.
fn piece_named(e: &Engine, name: &str) -> PieceId {
    let mut pieces = e.document().pieces.iter();
    pieces.find(|p| p.name == name).expect("a piece").id
}

/// The jumpsuit: the bodice of `corpetto-piega`, without sleeves, and the legs of [`trousers`]
/// below its waist, whose nodes they share; pieces "Davanti", "Dietro", "Pantalone davanti" and
/// "Pantalone dietro". The centre back is a seam from the neck to the fork, where the zip is.
/// Returns the engine, settled in the pattern mode, and the line of the hem.
pub fn jumpsuit() -> (Engine, CurveId) {
    let mut e = engine_at_golden_size();
    build_folded(&mut e, Folded::Bodice);
    let ids = e.document().lines.curve_ids().to_vec();
    let side = *nodes_of(&e, ids[3]).last().expect("the side");
    let dart = back_dart(&e, &ids);
    let mouth = e.document().lines.node(dart).expect("a node");
    let tops = leg_tops(&e, mouth, FORK_MM).map(|at| node(&mut e, at));
    let names = ["Pantalone davanti", "Pantalone dietro"];
    let (pieces, hem) = legs(&mut e, [side, dart], tops, names, LegCut::TROUSERS);
    e.process();
    sew_legs(&mut e, pieces);
    let back = piece_named(&e, "Dietro");
    sew_centres(&mut e, &[(back, CurveId::CENTRE_BACK)]);
    loosen(&mut e);
    (e, hem)
}

/// The long dress: the dress of `abito` with its skirt down to the ankle, flared to
/// [`LONG_FAN_DEG`], and the sleeves of [`long_sleeve`]. The centre front of the skirt is a seam
/// too: whole on the fold, the front does not fit a sheet of A0. Returns the engine, settled in
/// the pattern mode, and the lines of the hems of the sleeve and of the skirt.
pub fn long_dress() -> (Engine, [CurveId; 2]) {
    long_dress_of(LONG_FAN_DEG, false)
}

/// The fan of each of the eight panels of [`panelled_dress`], degrees: 180 all round, half a
/// circle.
#[allow(dead_code)]
pub const PANEL_FAN_DEG: f64 = 22.5;

/// The long dress with a skirt of eight panels, half a circle: the front and the back of the
/// skirt of [`long_dress`] divided below the darts of the waist. The sides of a panel come
/// together on the hips and would meet before the ankle: only opened is it a panel. Not among
/// the goldens. Returns what [`long_dress`] returns.
#[allow(dead_code)]
pub fn panelled_dress() -> (Engine, [CurveId; 2]) {
    long_dress_of(PANEL_FAN_DEG, true)
}

/// [`long_dress`] with a fan of `fan_deg` for each panel, the panels divided below the darts of
/// the waist if `panels`.
fn long_dress_of(fan_deg: f64, panels: bool) -> (Engine, [CurveId; 2]) {
    let mut e = engine_at_golden_size();
    build_dress(&mut e);
    // Off the ease the dress has, so that the sleeve is drawn on the body as the other one.
    e.submit(Command::Edit {
        edit: Edit::SetEase { mm: 0.0 },
        gesture: None,
    });
    e.settle();
    let hem = wheel_hem(&e);
    let front = piece_named(&e, DRESS_SKIRT[0]);
    sew_centres(&mut e, &[(front, CurveId::CENTRE_FRONT)]);
    if panels {
        divide_skirt(&mut e, hem);
    }
    let edit = Edit::SetCurveDrop {
        curve: hem,
        mm: LONG_DROP_MM,
    };
    apply(&mut e, edit, EditLabel::SetHemDrop);
    let edit = Edit::SetHemFan {
        curve: hem,
        deg: Some(fan_deg),
    };
    apply(&mut e, edit, EditLabel::SetSpread);
    let (pieces, cuff) = sleeve_in(&mut e);
    flare(&mut e, pieces, cuff, CUFF_FLARE);
    (e, [cuff, hem])
}

/// Divides the front and the back of the skirt of the dress, whose hem line is `hem`, from the
/// darts of the waist down: two more pieces, "Fianco davanti" and "Fianco dietro".
fn divide_skirt(e: &mut Engine, hem: CurveId) {
    let ids = e.document().lines.curve_ids().to_vec();
    // Both from the centre front to the centre back, a node of the hem line below each of the
    // waist.
    let (waist, below) = (nodes_of(e, ids[4]), nodes_of(e, hem));
    assert_eq!(waist.len(), below.len(), "a node below each");
    let place = |n: NodeId| waist.iter().position(|&w| w == n).expect("on the waist");
    let side = place(*nodes_of(e, ids[3]).last().expect("the side"));
    let back = place(back_dart(e, &ids));
    // The dart of the front: the other line of two nodes that starts on the waist.
    let front = e.document().lines.curves().find_map(|c| {
        let k = waist[1..side].iter().position(|&n| n == c.nodes[0])?;
        (c.nodes.len() == 2).then_some(k + 1)
    });
    let ends = [0, front.expect("the dart"), side, back, waist.len() - 1];
    let at = |e: &Engine, n: NodeId| position(e, e.document().lines.node(n).expect("a node"));
    // The middle of the band between two nodes of the waist and the two below them, on the
    // skin: where a panel is.
    let middle = |e: &Engine, k: usize| {
        let [a, b] = [ends[k], ends[k + 1]];
        let sum = at(e, waist[a]) + at(e, waist[b]) + at(e, below[a]) + at(e, below[b]);
        let middle = sum / 4.0;
        let out = Vec3A::new(middle.x, 0.0, middle.z).normalize();
        let ray = Ray::new(middle + 300.0 * out, -out);
        anchor(e.scene().body.raycast(&ray, 400.0).expect("the band").point)
    };
    let seeds = [0, 1, 2, 3].map(|k| middle(e, k));
    for k in [ends[1], ends[3]] {
        add_curve(e, CurveKind::Geodesic, vec![waist[k], below[k]]);
    }
    // Four pieces where there were two, the centres sewn as they were.
    for name in DRESS_SKIRT {
        let id = piece_named(e, name);
        apply(e, Edit::RemovePiece { id }, EditLabel::RemovePiece);
    }
    let names = [
        DRESS_SKIRT[0],
        "Fianco davanti",
        "Fianco dietro",
        DRESS_SKIRT[1],
    ];
    let panels = [0, 1, 2, 3].map(|k| add_piece(e, names[k], seeds[k]));
    sew_centres(
        e,
        &[
            (panels[0], CurveId::CENTRE_FRONT),
            (panels[3], CurveId::CENTRE_BACK),
        ],
    );
    for piece in panels {
        let edge = EdgeKey { piece, curve: hem };
        let mm = Some(WHEEL_HEM_ALLOWANCE_MM);
        apply(
            e,
            Edit::SetEdgeAllowance { edge, mm },
            EditLabel::SetAllowance,
        );
    }
    e.settle();
}

/// The node at the mouth of the back dart of a bodice drawn as that of `corpetto-piega`: its
/// line `ids[4]` is the waist, `ids[3]` the side.
fn back_dart(e: &Engine, ids: &[CurveId]) -> NodeId {
    let waist = nodes_of(e, ids[4]);
    let side = *nodes_of(e, ids[3]).last().expect("the side");
    let k = waist.iter().position(|&n| n == side).expect("the side");
    // The dart is the line that starts there and ends inside the piece.
    let starts = |n: NodeId| {
        let mut lines = e.document().lines.curves();
        lines.any(|c| c.nodes.len() == 2 && c.nodes[0] == n)
    };
    let mut back = waist[k + 1..waist.len() - 1].iter();
    *back.find(|&&n| starts(n)).expect("the dart")
}

/// The point of the left arm at `t` along shoulder to elbow (0 to 1) to wrist (1 to 2), `deg`
/// round the bone from the side of the armpit.
fn arm_at(e: &Engine, t: f32, deg: f32) -> Anchor {
    let body = &e.scene().body;
    let [shoulder, armpit, elbow, wrist] = [
        LandmarkKey::ShoulderL,
        LandmarkKey::UnderarmL,
        LandmarkKey::ElbowL,
        LandmarkKey::WristL,
    ]
    .map(|key| body.landmark(key));
    let (from, to, along) = if t <= 1.0 {
        (shoulder, elbow, t)
    } else {
        (elbow, wrist, t - 1.0)
    };
    let axis = (to - from).normalize();
    let origin = from.lerp(to, along);
    let centre = centre_of(e, true, |p| {
        (p - origin).dot(axis).abs() < 12.0 && p.distance(origin) < 120.0
    });
    // The same "down" all along the arm: towards the armpit as seen from the upper arm.
    let upper = (elbow - shoulder).normalize();
    let square = |v: Vec3A, to: Vec3A| v - to * v.dot(to);
    let down = square(square(armpit - shoulder, upper), axis).normalize();
    let a = deg.to_radians();
    let ray = Ray::new(centre, down * a.cos() + axis.cross(down) * a.sin());
    anchor(body.raycast(&ray, 400.0).expect("the arm").point)
}

/// The bodice of `corpetto-piega` with a sleeve down to the wrist, in two pieces as a tailor
/// cuts it, because the arm of the body is bent at the elbow: a seam from the armpit through
/// the hollow of the elbow, and one from the middle of the back of the armhole past the
/// point of the elbow; pieces "Manica sopra" and "Manica sotto". Returns the engine, settled
/// in the pattern mode, and the line of the hem of the sleeve.
pub fn long_sleeve() -> (Engine, CurveId) {
    let mut e = engine_at_golden_size();
    build_folded(&mut e, Folded::Bodice);
    let (pieces, hem) = sleeve_in(&mut e);
    flare(&mut e, pieces, hem, CUFF_FLARE);
    (e, hem)
}

/// The sleeve of [`long_sleeve`] in the armhole of a bodice drawn as that of `corpetto-piega`,
/// whose lines are the first of the document: its two pieces and its hem.
fn sleeve_in(e: &mut Engine) -> ([PieceId; 2], CurveId) {
    let ids = e.document().lines.curve_ids().to_vec();
    // The armhole runs from the shoulder down the front to the armpit and up the back.
    let (armhole, armpit) = (nodes_of(e, ids[2]), nodes_of(e, ids[3])[0]);
    let at = armhole.iter().position(|&n| n == armpit);
    let back = &armhole[at.expect("the armpit")..armhole.len() - 1];
    let top = back[back.len() / 2];
    let body = &e.scene().body;
    let elbow = body.landmark(LandmarkKey::ElbowL);
    let forearm = elbow.distance(body.landmark(LandmarkKey::WristL));
    let wrist = 2.0 - BEFORE_WRIST_MM / forearm;
    // Where the point of the elbow is round the arm.
    let away = |deg: f32| position(e, arm_at(e, 1.0, deg)).distance(elbow);
    let point = (0..72u8)
        .map(|k| 5.0 * f32::from(k))
        .min_by(|&a, &b| away(a).total_cmp(&away(b)))
        .expect("an angle");
    let seam = point - ELBOW_TURN_DEG;
    let ring = [0u8, 1, 2, 3, 4, 5, 6, 7].map(|k| {
        let at = arm_at(e, wrist, seam + 45.0 * f32::from(k));
        node(e, at)
    });
    let mut closed = ring.to_vec();
    closed.push(ring[0]);
    let hem = add_curve(e, CurveKind::Spline, closed);
    for (from, deg, end) in [(top, seam, ring[0]), (armpit, seam + 180.0, ring[4])] {
        let at = arm_at(e, 1.0, deg);
        let at = node(e, at);
        add_curve(e, CurveKind::Geodesic, vec![from, at, end]);
    }
    let mut seeds = [seam + 90.0, seam - 90.0].map(|deg| arm_at(e, 0.8, deg));
    if position(e, seeds[0]).y < position(e, seeds[1]).y {
        seeds.swap(0, 1);
    }
    let sleeve = [
        add_piece(e, "Manica sopra", seeds[0]),
        add_piece(e, "Manica sotto", seeds[1]),
    ];
    (sleeve, hem)
}

/// The shirt (M10): the bodice of `corpetto-piega` without its darts at the waist, so that it falls
/// straight, its waist line lengthened to the hips, and the sleeve of [`long_sleeve`] gathered into a
/// cuff; the back on the fold, a collar on the neckline and the buttons it asks for down the front.
/// Returns the engine, settled in the pattern mode, and the line of the end of the sleeve.
pub fn shirt() -> (Engine, CurveId) {
    let mut e = engine_at_golden_size();
    build_folded(&mut e, Folded::Bodice);
    // The lines of the recipe: neckline, shoulder, armhole, side, waist, darts.
    let ids = e.document().lines.curve_ids().to_vec();
    let (neck, hem) = (ids[0], ids[4]);
    remove_waist_darts(&mut e, hem, &ids[5..]);
    let (sleeve, end) = sleeve_in(&mut e);
    loosen(&mut e);
    let back = piece_named(&e, "Dietro");
    let edge = EdgeKey {
        piece: back,
        curve: CurveId::CENTRE_BACK,
    };
    let kind = Some(CentreKind::Fold);
    apply(
        &mut e,
        Edit::SetEdgeCentre { edge, kind },
        EditLabel::SetCentre,
    );
    let edit = Edit::SetCurveDrop {
        curve: hem,
        mm: SHIRT_DROP_MM,
    };
    apply(&mut e, edit, EditLabel::SetHemDrop);
    let deg = Some(SHIRT_FAN_DEG);
    apply(
        &mut e,
        Edit::SetHemFan { curve: hem, deg },
        EditLabel::SetSpread,
    );
    for piece in [piece_named(&e, "Davanti"), back] {
        let edge = EdgeKey { piece, curve: hem };
        let mm = Some(SHIRT_HEM_ALLOWANCE_MM);
        apply(
            &mut e,
            Edit::SetEdgeAllowance { edge, mm },
            EditLabel::SetAllowance,
        );
    }
    for piece in sleeve {
        let edge = EdgeKey { piece, curve: end };
        apply(
            &mut e,
            Edit::SetEdgeGathered { edge, on: true },
            EditLabel::SetGathered,
        );
        let ratio = Some(SHIRT_FULLNESS);
        apply(
            &mut e,
            Edit::SetEdgeSpread { edge, ratio },
            EditLabel::SetSpread,
        );
    }
    e.settle();
    // The two taps, as the UI sends them: the cuff takes the end of the sleeve up with it, the
    // collar brings the buttons.
    let (curve, mm, gesture) = (end, Some(SHIRT_CUFF_MM), GestureId(61));
    e.submit(Command::SetCuff { curve, mm, gesture });
    e.submit(Command::EndGesture { gesture });
    e.settle();
    let (curve, on, gesture) = (neck, true, GestureId(62));
    e.submit(Command::SetCollar { curve, on, gesture });
    e.submit(Command::EndGesture { gesture });
    e.settle();
    (e, end)
}

/// Takes away the two darts among `lines` that start on `waist`, with their points and the mouths
/// nothing else needs: the waist keeps its other nodes.
fn remove_waist_darts(e: &mut Engine, waist: CurveId, lines: &[CurveId]) {
    let on_waist = nodes_of(e, waist);
    let darts: Vec<_> = lines
        .iter()
        .map(|&id| (id, nodes_of(e, id)))
        .filter(|(_, nodes)| on_waist.contains(&nodes[0]))
        .collect();
    assert_eq!(darts.len(), 2, "one in front and one behind");
    for (id, nodes) in darts {
        apply(e, Edit::RemoveCurve { id }, EditLabel::DeleteLine);
        let id = nodes[1];
        apply(e, Edit::RemoveNode { id }, EditLabel::DeleteLine);
    }
}

/// The girths of the body a garment has to get past.
fn passage(e: &Engine) -> PassageGirths {
    let body = &e.scene().body;
    passage_girths(
        body.asset(),
        body.skin_positions(),
        &mut PassageWorkspace::default(),
    )
}

/// The girth of the foot from the heel over the instep, on the skin, mm: what a hem at the
/// ankle has to let through.
pub fn foot(e: &Engine) -> f32 {
    passage(e).foot.body_mm as f32
}

/// The girth of the hand across the knuckles, the thumb folded in, on the skin, mm: what a hem
/// at the wrist has to let through.
pub fn hand(e: &Engine) -> f32 {
    passage(e).hand.body_mm as f32
}
