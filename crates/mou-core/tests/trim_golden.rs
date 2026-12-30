//! Where the seams and the finished edges of a garment are, for the renderer (M7, "cuciture"):
//! `scene::trim` on the dress and on the bodice with darts at size 44.

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use glam::DVec2;
use mou_core::Engine;
use mou_core::scene::trim::{EDGE, HEM, REACH_MM, SEAM_A, SEAM_B, Sewn, TrimVertex, TrimWork};
use mou_core::scene::{DrapeInput, DrapeScene, DrapeStatus};
use mou_pattern::outline::CentreKind;
use mou_pattern::seams::SeamKind;
use mou_sim::mesh::{MeshWorkspace, NO_EDGE, SimMesh};
use sim_garment::{Pieces, garment};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const CORPETTO: &str = include_str!("../../../tests/golden/corpetto-piega/project.json");

struct Trimmed {
    mesh: SimMesh,
    centre: Vec<Option<CentreKind>>,
    sewn: Vec<Sewn>,
    trim: Vec<TrimVertex>,
}

fn trimmed(engine: &Engine) -> Vec<Trimmed> {
    let pieces = Pieces::of(engine);
    let meshes = pieces.meshes(engine, &mut MeshWorkspace::new());
    let mut work = TrimWork::new();
    meshes
        .into_iter()
        .enumerate()
        .map(|(i, mesh)| {
            let mut sewn = vec![Sewn::No; mesh.edges as usize];
            for seam in &engine.scene().pattern.seams().seams {
                for side in seam.sides.iter().filter(|s| s.piece as usize == i) {
                    sewn[side.edge as usize] = match seam.kind {
                        SeamKind::Dart => Sewn::Dart,
                        SeamKind::Join => Sewn::Seam,
                    };
                }
            }
            let centre = pieces.centres[i].clone();
            let mut trim = Vec::new();
            work.write(&mesh, &centre, &sewn, &mut trim);
            assert_eq!(trim.len(), mesh.rest.len());
            Trimmed {
                mesh,
                centre,
                sewn,
                trim,
            }
        })
        .collect()
}

fn distance(v: &TrimVertex, channel: usize) -> f32 {
    REACH_MM - v[0][channel]
}

fn seam(v: &TrimVertex) -> f32 {
    distance(v, SEAM_A).min(distance(v, SEAM_B))
}

/// By brute force: how far `p` is from the stretches `which` picks, up to the reach.
fn far(t: &Trimmed, p: DVec2, which: impl Fn(usize) -> bool) -> f32 {
    let mut best = f64::from(REACH_MM);
    for e in (0..t.mesh.edges as usize).filter(|&e| which(e)) {
        for w in t.mesh.edge(e).windows(2) {
            let [from, to] = [w[0], w[1]].map(|v| t.mesh.rest[v as usize]);
            let share = (p - from).dot(to - from) / (to - from).length_squared();
            best = best.min(p.distance(from.lerp(to, share.clamp(0.0, 1.0))));
        }
    }
    #[allow(clippy::cast_possible_truncation)]
    let best = best as f32;
    best
}

#[test]
fn every_vertex_knows_the_nearest_seam_and_the_nearest_edge() {
    for json in [ABITO, CORPETTO] {
        let engine = garment(json, 44);
        for t in trimmed(&engine) {
            let sewn = |e: usize| match t.centre.get(e).copied().flatten() {
                Some(CentreKind::Fold) => false,
                Some(_) => true,
                None => t.sewn[e] != Sewn::No,
            };
            let free =
                |e: usize| t.centre.get(e).copied().flatten().is_none() && t.sewn[e] == Sewn::No;
            for v in 0..t.mesh.mirrored_from as usize {
                let (p, trim) = (t.mesh.rest[v], &t.trim[v]);
                let edge = distance(trim, HEM).min(distance(trim, EDGE));
                assert!((seam(trim) - far(&t, p, sewn)).abs() < 1e-3, "vertex {v}");
                assert!((edge - far(&t, p, free)).abs() < 1e-3, "vertex {v}");
            }
            // The other half says what the first does.
            for (v, &image) in t.mesh.mirror.iter().enumerate() {
                assert_eq!(t.trim[v], t.trim[image as usize]);
            }
        }
    }
}

/// The skirt of the dress and the front of the bodice are cut on the fold: down the middle of
/// the cloth nothing is sewn.
#[test]
fn the_fold_is_no_seam() {
    let mut folds = 0;
    for json in [ABITO, CORPETTO] {
        let engine = garment(json, 44);
        for t in trimmed(&engine) {
            for (e, _) in t
                .centre
                .iter()
                .enumerate()
                .filter(|(_, c)| **c == Some(CentreKind::Fold))
            {
                folds += 1;
                let fold = t.mesh.edge(e);
                let ends = [fold[0], fold[fold.len() - 1]].map(|v| t.mesh.rest[v as usize]);
                let mut clear = 0;
                for &v in fold {
                    let p = t.mesh.rest[v as usize];
                    // Away from the lines the fold ends on.
                    if ends.iter().all(|end| end.distance(p) > 80.0) {
                        assert_eq!(t.trim[v as usize][0], [0.0; 4], "at {p}");
                        clear += 1;
                    }
                }
                assert!(clear > 3, "{clear} vertices in the middle of the fold");
            }
        }
    }
    assert!(folds >= 3, "{folds} pieces on the fold");
}

/// The value inside a triangle is right only if a side that crosses the cloth never has both
/// ends on lines of one channel: it would draw a seam where there is none.
#[test]
fn no_triangle_joins_two_seams_of_one_channel() {
    for json in [ABITO, CORPETTO] {
        let engine = garment(json, 44);
        for t in trimmed(&engine) {
            let mut on = vec![Vec::new(); t.mesh.rest.len()];
            for e in 0..t.mesh.edges as usize {
                for &v in t.mesh.edge(e) {
                    on[v as usize].push(e);
                }
            }
            for tri in t.mesh.triangles.iter().take(t.mesh.first_half as usize) {
                for [a, b] in [[0, 1], [1, 2], [2, 0]].map(|k| k.map(|i: usize| tri[i] as usize)) {
                    if on[a].iter().any(|e| on[b].contains(e)) {
                        continue;
                    }
                    for channel in [SEAM_A, SEAM_B, HEM, EDGE] {
                        let ends = [a, b].map(|v| distance(&t.trim[v], channel));
                        assert!(
                            ends[0] > 1e-3 || ends[1] > 1e-3,
                            "channel {channel}: {} to {}",
                            t.mesh.rest[a],
                            t.mesh.rest[b]
                        );
                    }
                }
            }
        }
    }
}

/// A hem is told from a neckline, and a dart from the seam it starts at.
#[test]
fn hems_edges_and_darts_are_told_apart() {
    let engine = garment(CORPETTO, 44);
    let (mut hems, mut edges, mut darts) = (0, 0, 0);
    for t in trimmed(&engine) {
        for (e, sewn) in t.sewn.iter().enumerate() {
            let vertices = t.mesh.edge(e);
            let inside = &vertices[1..vertices.len() - 1];
            for &v in inside {
                let trim = &t.trim[v as usize];
                assert_ne!(t.mesh.vertex_edge[v as usize], NO_EDGE);
                match (t.centre.get(e).copied().flatten(), sewn) {
                    (None, Sewn::No) => {
                        hems += u32::from(distance(trim, HEM) < 1e-3);
                        edges += u32::from(distance(trim, EDGE) < 1e-3);
                    }
                    (None, Sewn::Dart) => {
                        darts += 1;
                        let channel = usize::from(distance(trim, SEAM_A) > 1e-3);
                        assert!(trim[1][channel] < 0.0, "a dart has no row of stitches");
                    }
                    (None, Sewn::Seam) => {
                        let channel = usize::from(distance(trim, SEAM_A) > 1e-3);
                        assert!(trim[1][channel] > 0.0, "a seam has one");
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(
        hems > 10 && edges > 10 && darts > 10,
        "{hems}, {edges}, {darts}"
    );
}

/// The garment of the scene has one element per vertex, and its seams are closed by triangles
/// between vertices that are on a seam and start (as sewn) where their partner does.
#[test]
fn the_scene_trims_the_whole_garment_and_closes_its_seams() {
    let engine = garment(ABITO, 44);
    let mut scene = DrapeScene::new();
    scene.update(&DrapeInput {
        body: &engine.scene().body,
        pattern: &engine.scene().pattern,
        on: true,
        curves_done: true,
        clock: None,
        hold: false,
    });
    assert_eq!(scene.status(), DrapeStatus::Ready);
    let garment = scene.garment().expect("ready");
    let trim = scene.trim();
    assert_eq!(trim.len(), garment.vertex_count());
    for link in scene.sewing().pair_links() {
        for v in [link.a, link.b] {
            assert!(seam(&trim[v as usize]) < 1e-3, "sewn vertex {v}");
        }
    }
    let closing = scene.closing().as_chunks::<3>().0;
    // Two triangles for each segment of a seam, about as many as pairs, and the corners.
    let pairs = scene.sewing().pairs as usize;
    assert!(closing.len() > pairs, "{} for {pairs} pairs", closing.len());
    assert!(closing.len() <= 2 * pairs + 60, "{}", closing.len());
    for t in closing {
        assert!(t[0] != t[1] && t[1] != t[2] && t[2] != t[0]);
        assert!(t.iter().all(|&v| seam(&trim[v as usize]) < 1e-3));
    }
}

/// The two sides of a strap too thin for a vertex between them are in different channels, the
/// one in that of the hems marked as an edge: the middle of the strap is on neither.
#[test]
fn the_two_edges_of_a_thin_strap_are_apart() {
    // 14 mm wide, 60 long, counter-clockwise on the table (y down); its ends are sewn.
    let left = (0..5).map(|k| DVec2::new(0.0, 15.0 * f64::from(k)));
    let right = (0..5).map(|k| DVec2::new(14.0, 60.0 - 15.0 * f64::from(k)));
    let mut mesh = SimMesh::new();
    mesh.rest = left.chain(right).collect();
    mesh.vertex_edge = vec![0, 0, 0, 0, 1, 2, 2, 2, 2, 3];
    mesh.edges = 4;
    mesh.edge_vertices = vec![0, 1, 2, 3, 4, 4, 5, 5, 6, 7, 8, 9, 9, 0];
    mesh.edge_at = vec![0, 5, 7, 12, 14];
    for k in 0..4 {
        mesh.triangles.push([k, k + 1, 8 - k]);
        mesh.triangles.push([k, 8 - k, 9 - k]);
    }
    mesh.first_half = 8;
    mesh.mirrored_from = 10;
    let sewn = [Sewn::No, Sewn::Seam, Sewn::No, Sewn::Seam];
    let mut trim = Vec::new();
    TrimWork::new().write(&mesh, &[], &sewn, &mut trim);
    let (first, second) = (&trim[2], &trim[7]);
    assert_eq!([distance(first, EDGE), distance(first, HEM)], [0.0, 14.0]);
    assert_eq!([distance(second, EDGE), distance(second, HEM)], [14.0, 0.0]);
    assert!(trim.iter().all(|v| v[1][HEM] < 0.0), "not a hem");
    // The ends too: 60 mm from one to the other.
    assert_eq!([seam(&trim[0]), seam(&trim[4])], [0.0, 0.0]);
}
