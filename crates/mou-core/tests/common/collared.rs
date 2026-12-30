//! Garments with a neckline, for the tests of the collars (M10): loaded, tapped as the UI does, with
//! the neckline opened or closed on the body and measured on it.

use glam::{DVec3, Quat, Vec3A};
use mou_core::scene::collars::GarmentCollar;
use mou_core::{
    CentreKind, CollarChip, CollarView, Command, CurveId, EdgeKey, Edit, EditLabel, Engine,
    GestureId, Mode, NodeId, PatternView, PieceId,
};
use mou_math::Ray;
use mou_mesh::body::{LandmarkKey, RefLineKey};

pub const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// The neckline of every golden garment that has one, traced along the base of the neck.
pub const NECK: CurveId = CurveId(0);
/// The golden garments with a neckline.
pub const NECKED: [&str; 10] = [
    "abito",
    "abito-chemisier",
    "abito-lungo",
    "abito-volant",
    "camicetta",
    "camicia",
    "corpetto-manica",
    "corpetto-manica-lunga",
    "corpetto-piega",
    "tuta",
];

pub fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

pub fn golden(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    std::fs::read_to_string(path).expect("a golden garment")
}

pub fn open(json: String) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

pub fn resize(engine: &mut Engine, size: u32) {
    let gesture = GestureId(1);
    engine.submit(Command::ApplySize { size, gesture });
    settle(engine);
}

pub fn load(name: &str, size: u32) -> Engine {
    let mut engine = open(golden(name));
    resize(&mut engine, size);
    engine
}

/// [`load`], without the collar the file has.
pub fn load_plain(name: &str, size: u32) -> Engine {
    let mut engine = load(name, size);
    let collars: Vec<_> = engine.document().edges.bands().collars().collect();
    for (curve, _) in collars {
        tap(&mut engine, curve, false, None);
    }
    engine
}

pub fn edit(engine: &mut Engine, edit: Edit) {
    let gesture = None;
    engine.submit(Command::Edit { edit, gesture });
    settle(engine);
}

/// A cuff on the end of a sleeve as it is, without the command, which moves it up the sleeve.
pub fn cuff(engine: &mut Engine, curve: CurveId, mm: Option<f64>) {
    let edit = Edit::SetCuff { curve, mm };
    let put = engine.apply_line_edit(edit, None, EditLabel::SetCuff);
    put.expect("a cuff");
    settle(engine);
}

/// The finish of a neckline as a tap chooses it: the facing goes, or comes, in the same gesture.
pub fn tap(engine: &mut Engine, curve: CurveId, collar: bool, facing: Option<f64>) {
    let gesture = GestureId(77);
    let mm = facing;
    engine.submit(Command::Edit {
        edit: Edit::SetFacing { curve, mm },
        gesture: Some(gesture),
    });
    let on = collar;
    engine.submit(Command::SetCollar { curve, on, gesture });
    engine.submit(Command::EndGesture { gesture });
    settle(engine);
}

pub fn put(engine: &mut Engine) {
    tap(engine, NECK, true, None);
}

pub fn undo(engine: &mut Engine) {
    engine.submit(Command::Undo {});
    settle(engine);
}

pub fn view(engine: &Engine) -> &PatternView {
    engine.scene().pattern.view()
}

/// What the chip says of the line `curve`, selected.
pub fn chip(engine: &mut Engine, curve: CurveId) -> Option<CollarChip> {
    engine.submit(Command::SelectCurve { id: curve });
    settle(engine);
    engine.interaction().collar
}

/// The collar of the view, the only one.
pub fn shown(engine: &Engine) -> CollarView {
    let [own] = view(engine).collars[..] else {
        panic!("{:?}", view(engine).collars);
    };
    own
}

/// The collar of the scene, which holds.
pub fn held(engine: &Engine) -> &GarmentCollar {
    let mut all = engine.scene().pattern.collars().held();
    let own = all.next().expect("a collar");
    assert!(all.next().is_none());
    own
}

/// Gives every piece along `curve`, a centre, the kind `kind`.
pub fn centre(engine: &mut Engine, curve: CurveId, kind: CentreKind) {
    let pieces: Vec<PieceId> = view(engine)
        .pieces
        .iter()
        .filter(|p| p.edges.iter().any(|e| e.curve == curve))
        .map(|p| p.id)
        .collect();
    for piece in pieces {
        let (edge, kind) = (EdgeKey { piece, curve }, Some(kind));
        edit(engine, Edit::SetEdgeCentre { edge, kind });
    }
}

/// Opens the neckline all round, turning its points about the middle of the chest `degrees` away from
/// the neck; up the neck with less than 0.
pub fn open_neck(engine: &mut Engine, degrees: f32) {
    let nodes: Vec<NodeId> = {
        let line = engine.document().lines.curve(NECK).expect("a neckline");
        line.nodes.to_vec()
    };
    let at = |engine: &Engine, id: NodeId| {
        let body = &engine.scene().body;
        let node = engine.document().lines.node(id).expect("a node");
        let surface = body.surface();
        let point = body.surface_point(node).expect("on the body");
        point.position(surface.topo, surface.pos)
    };
    let points: Vec<Vec3A> = nodes.iter().map(|id| at(engine, *id)).collect();
    let [front, back] = [points[0], points[points.len() - 1]];
    let from = Vec3A::new(
        0.0,
        front.y.min(back.y) - 40.0,
        f32::midpoint(front.z, back.z),
    );
    for (id, p) in nodes.into_iter().zip(points) {
        let out = (p - from).normalize();
        let axis = Vec3A::Y.cross(out).normalize();
        let out = Quat::from_axis_angle(axis.into(), degrees.to_radians()) * out;
        let ray = Ray::new(from + out * 600.0, -out);
        let hit = engine.scene().body.raycast(&ray, f32::INFINITY);
        let at = mou_core::scene::anchor(hit.expect("the body").point);
        let moved = engine.apply_line_edit(Edit::MoveNode { id, at }, None, EditLabel::MoveNode);
        moved.expect("a node of the neckline");
    }
    settle(engine);
}

/// The neckline on the neutral body, read here on the mesh of the pieces: how long it is and how far
/// from the base of the neck, on the average and at the most, mm; with the length of that.
pub fn on_the_neck(engine: &Engine) -> [f64; 4] {
    let asset = engine.scene().body.asset();
    let line = asset.refs.line(RefLineKey::NeckBase).expect("a neck");
    let place = |p: &mou_mesh::PathPoint| p.position_f64(&asset.topology, &asset.neutral);
    let base: Vec<DVec3> = line.points.iter().map(place).collect();
    assert!(asset.refs.landmark(LandmarkKey::NeckFront).is_some());
    let next = |k: usize| base[(k + 1) % base.len()];
    let away = |p: DVec3| {
        let to = (0..base.len()).map(|k| {
            let (a, along) = (base[k], next(k) - base[k]);
            let t = (p - a).dot(along) / along.length_squared().max(1e-12);
            p.distance(a + along * t.clamp(0.0, 1.0))
        });
        to.fold(f64::INFINITY, f64::min)
    };
    let (mut long, mut sum, mut most) = (0.0, 0.0, 0.0_f64);
    for piece in view(engine).pieces.iter().map(|p| p.id) {
        let mesh = engine.scene().pattern.mesh(piece).expect("a mesh");
        for (arc, edge) in mesh.rim_arcs.iter().enumerate() {
            if edge.curve != NECK.0 {
                continue;
            }
            let own: Vec<DVec3> = mesh
                .arc_vertices(arc)
                .map(|v| place(&mesh.points[v as usize]))
                .collect();
            for side in own.windows(2) {
                let len = side[0].distance(side[1]);
                let off = away(side[0].midpoint(side[1]));
                long += len;
                sum += len * off;
                most = most.max(off);
            }
        }
    }
    // The pieces are of the left half, and the neck is symmetric.
    let base_mm: f64 = (0..base.len()).map(|k| base[k].distance(next(k))).sum();
    [2.0 * long, base_mm, sum / long, most]
}

/// The end of the sleeve of the two shirts below.
pub const WRIST: CurveId = CurveId(11);

/// A shirt: the one of the table (`camicetta`), or the bodice with the long sleeve in two pieces,
/// its back sewn. `whole`: with the sleeve gathered into a cuff and the collar, with the buttons it
/// brings, put by a tap.
pub fn shirt(name: &str, size: u32, whole: bool) -> Engine {
    let mut engine = load(name, size);
    centre(&mut engine, CurveId::CENTRE_BACK, CentreKind::Seam);
    if whole {
        let pieces = view(&engine).pieces.iter();
        let sleeves = pieces.filter(|p| p.edges.iter().any(|e| e.curve == WRIST));
        for piece in sleeves.map(|p| p.id).collect::<Vec<_>>() {
            let (edge, on) = (
                EdgeKey {
                    piece,
                    curve: WRIST,
                },
                true,
            );
            edit(&mut engine, Edit::SetEdgeGathered { edge, on });
        }
        cuff(&mut engine, WRIST, Some(60.0));
        put(&mut engine);
    }
    engine
}
