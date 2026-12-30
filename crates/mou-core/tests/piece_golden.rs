//! The pieces of the reference garments as meshes with a rim (M2-T13): skirt and bodice of
//! `tests/golden/` at the sizes 38, 44 and 54, cut by the engine, each piece extracted with
//! `mou_pattern::piece::extract` and measured on the body of that size.
//!
//! What is pinned: every piece is a disk; the stretches of its rim, line by line; the seams
//! front and back share (side, shoulder) are the same arc seen from its two sides, with the
//! same length to the bit; the two lips of every dart measure the same to the bit; the
//! lengths are those of the lines on the body; the same document gives the same mesh.
//!
//! Kept here because this crate is the first that has the documents, the engine and the
//! pieces together (`mou-pattern` cannot depend on it).

// Exact comparisons are the point: two sides of one line measure the same to the last bit.
#![allow(clippy::float_cmp)]

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use glam::DVec3;
use make_golden::{CHECK_SIZES, GOLDEN_SIZE, Garment, apply_size, golden_dir, replay};
use mou_core::{CurveId, Document, Engine, PieceId, PieceStatus};
use mou_mesh::cut::CutMesh;
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimKind, extract};

fn document(garment: Garment) -> Document {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A new engine with `garment` on the body of `size`, every curve exact and the cut made.
fn garment_at(garment: Garment, size: u32) -> Engine {
    let mut engine = Engine::new();
    replay(&mut engine, &document(garment));
    if size != GOLDEN_SIZE {
        apply_size(&mut engine, size, 50);
    }
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
    engine
}

/// The names of the lines of a garment, in document order.
fn line_names(garment: Garment) -> &'static [&'static str] {
    match garment {
        Garment::Skirt => &[
            "waist",
            "hips",
            "centre front",
            "centre back",
            "side",
            "back dart",
        ],
        Garment::Bodice => &[
            "neck",
            "shoulder",
            "armhole",
            "side",
            "waist",
            "centre front",
            "centre back",
            "front dart",
            "side dart",
            "back dart",
            "shoulder dart",
        ],
    }
}

/// What the other side of a stretch is, for the tables below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Beyond {
    /// The other piece of the garment.
    Piece,
    /// A region that is not a piece: a free edge.
    Body,
    /// The piece itself: a lip of a dart.
    Dart,
}

/// A piece of a garment on the body of a size.
struct Piece {
    name: String,
    mesh: PieceMesh,
    pos: Vec<DVec3>,
    /// Per stretch of the rim: the line, what is beyond, the length, mm.
    rim: Vec<(&'static str, Beyond, f64)>,
}

/// The pieces of the document, in the order of their ids, extracted from the cut of `engine`.
fn pieces_of(engine: &Engine, garment: Garment) -> Vec<Piece> {
    let scene = engine.scene();
    let cut: &CutMesh = scene.pieces.mesh().expect("the cut of the current lines");
    let body = &scene.body;
    let names = line_names(garment);
    let curves: Vec<CurveId> = engine.document().lines.curve_ids().to_vec();
    assert_eq!(curves.len(), names.len());
    let line = |key: u32| {
        let at = curves
            .iter()
            .position(|c| c.0 == key)
            .expect("a line of the document");
        names[at]
    };
    let regions: Vec<(PieceId, String, u32)> = engine
        .document()
        .pieces
        .iter()
        .map(|piece| {
            let seed = body.surface_point(piece.seed).expect("a seed on the body");
            let region = cut.region_at(seed).expect("a region under the seed");
            (piece.id, piece.name.to_owned(), region)
        })
        .collect();
    let mut ws = PieceWorkspace::new();
    regions
        .iter()
        .map(|(id, name, region)| {
            let (status, area) = scene.pieces.status(*id);
            assert_eq!(status, PieceStatus::Ok, "{name}");
            let mut mesh = PieceMesh::new();
            assert_eq!(extract(cut, *region, &mut ws, &mut mesh), Ok(()), "{name}");
            assert_eq!(mesh.topo.check_invariants(), Ok(()));
            assert_eq!(
                (mesh.topo.boundary_loops(), mesh.topo.euler_characteristic()),
                (1, 1),
                "{name}: a disk"
            );
            let mut pos = Vec::new();
            mesh.positions(body.topology(), body.positions(), &mut pos);
            assert!(pos.iter().all(|p| p.is_finite()));
            // The area of the region the scene shows (from `f32` positions).
            let mine: f64 = mesh
                .topo
                .triangles()
                .iter()
                .map(|t| {
                    let [a, b, c] = t.map(|v| pos[v as usize]);
                    0.5 * (b - a).cross(c - a).length()
                })
                .sum();
            assert!(
                (mine - area).abs() < 1e-5 * area,
                "{name}: {mine} mm², the scene says {area}"
            );
            let rim = mesh
                .rim_arcs
                .iter()
                .enumerate()
                .map(|(i, arc)| {
                    let beyond = match arc.kind {
                        RimKind::Dart => Beyond::Dart,
                        RimKind::Seam { region } if regions.iter().any(|r| r.2 == region) => {
                            Beyond::Piece
                        }
                        RimKind::Seam { .. } => Beyond::Body,
                        RimKind::Free => panic!("the body is closed"),
                    };
                    assert_eq!(arc.sharers.len(), 0, "{name}: no line runs along another");
                    // Not the length the cut remembers by chance: the sum over the rim.
                    let vertices: Vec<u32> = mesh.arc_vertices(i).collect();
                    let sum: f64 = vertices
                        .windows(2)
                        .map(|w| pos[w[0] as usize].distance(pos[w[1] as usize]))
                        .sum();
                    let length = mesh.arc_length(i, &pos);
                    assert!((length - sum).abs() < 1e-9, "{name}: {length} and {sum}");
                    (line(arc.curve), beyond, length)
                })
                .collect();
            Piece {
                name: name.clone(),
                mesh,
                pos,
                rim,
            }
        })
        .collect()
}

/// The stretches of a rim as a cycle that starts at the first stretch of `first`.
fn from_line(rim: &[(&'static str, Beyond, f64)], first: &str) -> Vec<(&'static str, Beyond, f64)> {
    let n = rim.len();
    let start = (0..n)
        .find(|&i| rim[i].0 == first && rim[(i + n - 1) % n].0 != first)
        .unwrap_or_else(|| panic!("no stretch along {first}"));
    (0..n).map(|i| rim[(start + i) % n]).collect()
}

/// Smallest angle of a triangle, degrees.
fn smallest_angle_deg(p: [DVec3; 3]) -> f64 {
    (0..3)
        .map(|k| {
            let (u, v) = (p[(k + 1) % 3] - p[k], p[(k + 2) % 3] - p[k]);
            u.cross(v).length().atan2(u.dot(v)).to_degrees()
        })
        .fold(f64::INFINITY, f64::min)
}

/// The rim of each piece, line by line and counter-clockwise seen from outside, from its
/// first stretch along the waist: the line and what is beyond it.
fn expected_rim(garment: Garment, piece: &str) -> &'static [(&'static str, Beyond)] {
    use Beyond::{Body, Dart, Piece};
    match (garment, piece) {
        // Half garments on the left of the body. A skirt piece hangs below the waist, so
        // its rim runs along the waist from the side to the centre front (front) or from
        // the centre back to the side (back, around its dart on the way); a bodice piece
        // stands on the waist, and its rim runs along it the other way.
        (Garment::Skirt, "Davanti") => &[
            ("waist", Body),
            ("centre front", Body),
            ("hips", Body),
            ("side", Piece),
        ],
        (Garment::Skirt, "Dietro") => &[
            ("waist", Body),
            ("back dart", Dart),
            ("back dart", Dart),
            ("waist", Body),
            ("side", Piece),
            ("hips", Body),
            ("centre back", Body),
        ],
        // The side seam and the shoulder seam are two stretches each on both pieces: the
        // side dart and the shoulder dart start in the middle of them.
        (Garment::Bodice, "Davanti") => &[
            ("waist", Body),
            ("front dart", Dart),
            ("front dart", Dart),
            ("waist", Body),
            ("side", Piece),
            ("side dart", Dart),
            ("side dart", Dart),
            ("side", Piece),
            ("armhole", Body),
            ("shoulder", Piece),
            ("shoulder", Piece),
            ("neck", Body),
            ("centre front", Body),
        ],
        (Garment::Bodice, "Dietro") => &[
            ("waist", Body),
            ("back dart", Dart),
            ("back dart", Dart),
            ("waist", Body),
            ("centre back", Body),
            ("neck", Body),
            ("shoulder", Piece),
            ("shoulder dart", Dart),
            ("shoulder dart", Dart),
            ("shoulder", Piece),
            ("armhole", Body),
            ("side", Piece),
            ("side", Piece),
        ],
        _ => panic!("no piece {piece} in {garment:?}"),
    }
}

/// Largest difference between the lengths of the two sides of a line on the body, mm (task
/// M2-T13). They are the same sum, so the difference measured is zero; the constant is what
/// is asked of them.
const SIDES_MM: f64 = 1e-6;

/// The triangles of a piece (none without area, though many are slivers: M2-A coda) and
/// the stretches of its rim, printed and compared with [`expected_rim`].
fn check_triangles_and_rim(what: &str, garment: Garment, piece: &Piece) {
    let mesh = &piece.mesh;
    let angles: Vec<f64> = mesh
        .topo
        .triangles()
        .iter()
        .map(|t| smallest_angle_deg(t.map(|v| piece.pos[v as usize])))
        .collect();
    let slivers = angles.iter().filter(|&&a| a < 1.0).count();
    let smallest = angles.iter().copied().fold(f64::INFINITY, f64::min);
    let shortest = (0..mesh.topo.halfedge_count())
        .map(mou_mesh::HalfEdgeId)
        .map(|h| {
            piece.pos[mesh.topo.origin(h).index()].distance(piece.pos[mesh.topo.dest(h).index()])
        })
        .fold(f64::INFINITY, f64::min);
    println!(
        "{what}: {} triangles, {} vertices, {} rim edges, {} stretches; {slivers} triangles \
         under 1°, smallest angle {smallest:.4}°, shortest edge {shortest:.6} mm",
        mesh.topo.face_count(),
        mesh.topo.vertex_count(),
        mesh.rim.len(),
        mesh.rim_arcs.len(),
    );
    let rim = from_line(&piece.rim, "waist");
    for (line, beyond, length) in &rim {
        println!("    {line:<13} {beyond:<6?} {length:9.4} mm");
    }
    assert!(smallest > 0.0, "{what}: a triangle without area");
    assert!(shortest > 0.0, "{what}: an edge without length");
    assert!(
        (300..2000).contains(&mesh.topo.face_count()),
        "{what}: {} triangles",
        mesh.topo.face_count()
    );
    let lines: Vec<(&str, Beyond)> = rim.iter().map(|r| (r.0, r.1)).collect();
    assert_eq!(lines, expected_rim(garment, &piece.name), "{what}");
}

/// The lips of the darts of a piece, two by two: the same points the other way, one vertex
/// at the apex and two at the mouth, the same length to the bit. Returns how many darts.
fn check_darts(what: &str, piece: &Piece) -> usize {
    let mesh = &piece.mesh;
    let mut darts = 0;
    for first in 0..mesh.rim_arcs.len() {
        if mesh.rim_arcs[first].kind != RimKind::Dart {
            continue;
        }
        let second = mesh.dart_mate(first).expect("a lip has a mate");
        assert_eq!(mesh.dart_mate(second), Some(first));
        // Each dart once, from the lip that leads to its apex.
        if second != (first + 1) % mesh.rim_arcs.len() {
            continue;
        }
        darts += 1;
        let (a, b) = (
            mesh.arc_length(first, &piece.pos),
            mesh.arc_length(second, &piece.pos),
        );
        println!(
            "    dart: lips {a:.6} and {b:.6} mm, difference {:e}",
            a - b
        );
        assert!((a - b).abs() <= SIDES_MM, "{what}: lips of {a} and {b} mm");
        assert_eq!(a, b, "{what}: the same sum in the same order");
        let up: Vec<u32> = mesh.arc_vertices(first).collect();
        let down: Vec<u32> = mesh.arc_vertices(second).collect();
        assert_eq!(up.last(), down.first(), "{what}: one vertex at the apex");
        assert_ne!(up.first(), down.last(), "{what}: two vertices at the mouth");
        let sources =
            |vs: &[u32]| -> Vec<u32> { vs.iter().map(|&v| mesh.source[v as usize]).collect() };
        let mut back = sources(&down);
        back.reverse();
        assert_eq!(sources(&up), back);
    }
    darts
}

/// The seams `front` and `back` share: the same arc of the cut from its two sides, the same
/// length on the body. Returns how many they are.
fn check_seams(what: &str, front: &Piece, back: &Piece) -> usize {
    let mut seams = 0;
    for (i, arc) in front.mesh.rim_arcs.iter().enumerate() {
        if front.rim[i].1 != Beyond::Piece {
            continue;
        }
        let j = back
            .mesh
            .rim_arcs
            .iter()
            .position(|other| other.arc == arc.arc)
            .expect("the seam is on the rim of the back");
        assert_ne!(back.mesh.rim_arcs[j].reversed, arc.reversed);
        assert_eq!(back.rim[j].1, Beyond::Piece);
        let (a, b) = (
            front.mesh.arc_length(i, &front.pos),
            back.mesh.arc_length(j, &back.pos),
        );
        println!(
            "{what} seam along {}: front {a:.6}, back {b:.6} mm, difference {:e}",
            front.rim[i].0,
            a - b
        );
        assert!((a - b).abs() <= SIDES_MM, "{what}: {a} and {b}");
        assert_eq!(a, b, "{what}: the same sum in the same order");
        seams += 1;
    }
    assert_eq!(
        back.rim.iter().filter(|r| r.1 == Beyond::Piece).count(),
        seams
    );
    seams
}

#[test]
fn the_pieces_of_the_reference_garments_are_disks_with_matching_seams() {
    for garment in Garment::ALL {
        for size in CHECK_SIZES {
            let engine = garment_at(garment, size);
            let pieces = pieces_of(&engine, garment);
            let [front, back] = &pieces[..] else {
                panic!("two pieces");
            };
            assert_eq!(
                (front.name.as_str(), back.name.as_str()),
                ("Davanti", "Dietro")
            );
            for piece in &pieces {
                let what = format!("{garment:?} {size} {}", piece.name);
                check_triangles_and_rim(&what, garment, piece);
                // One dart on the back of the skirt and none on its front, two per piece
                // of the bodice.
                let darts = match garment {
                    Garment::Skirt => usize::from(piece.name == "Dietro"),
                    Garment::Bodice => 2,
                };
                assert_eq!(check_darts(&what, piece), darts, "{what}");
            }
            // Side seam; for the bodice, the shoulder too, and each of the two in two
            // stretches: a dart starts in the middle of it.
            let expected = match garment {
                Garment::Skirt => 1,
                Garment::Bodice => 4,
            };
            let what = format!("{garment:?} {size}");
            assert_eq!(check_seams(&what, front, back), expected, "{what}");
        }
    }
}

/// The same document gives the same meshes, from a new engine and after a trip through
/// another size: the pieces are a function of the lines.
#[test]
fn the_same_garment_gives_the_same_pieces() {
    for garment in Garment::ALL {
        let first = pieces_of(&garment_at(garment, GOLDEN_SIZE), garment);
        let mut engine = garment_at(garment, 38);
        apply_size(&mut engine, GOLDEN_SIZE, 60);
        engine.process();
        engine.process();
        let again = pieces_of(&engine, garment);
        for (a, b) in first.iter().zip(&again) {
            assert_eq!(a.mesh, b.mesh, "{garment:?} {}", a.name);
            assert_eq!(a.pos, b.pos);
            assert!(a.mesh.same_shape(&b.mesh));
        }
        // At another size the lines are traced again and cross other edges: other pieces.
        let other = pieces_of(&garment_at(garment, 54), garment);
        for (a, b) in first.iter().zip(&other) {
            assert!(!a.mesh.same_shape(&b.mesh));
        }
    }
}
