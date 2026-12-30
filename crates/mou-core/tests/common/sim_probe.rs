//! A reference garment worn and draped by the CPU reference solver, for the probes of
//! M4-T07 (`tests/sim_probe.rs`): the garment packed from the pose of M4-T04, the skin as a
//! collider answered by the BVH (slow but exact, as the plan asks of the probes), and the
//! measures the stop rules read.
//!
//! Nothing here holds the engine: a [`Worn`] and a [`Skin`] are plain data, so that the
//! cases of a probe run on threads.

use glam::{DVec2, Vec3, Vec3A, Vec4};
use mou_core::{Engine, PatternEdgeKind};
use mou_mesh::body::zones::FaceZone;
use mou_mesh::{Bvh, FaceId, Topology};
use mou_sim::color::ColorOrder;
use mou_sim::cpu::{
    BAND_CLOTH_MM, BAND_JUMP, Band, Cloth, Collider, Fabric, Settings, State, StrainScheme, Tuning,
    Uniforms, band_areas, inv_area_with,
};
use mou_sim::mesh::{Diagonals, MeshWorkspace, SimMesh};
use mou_sim::pack::{
    Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack, pack_taped,
};
use mou_sim::place::{PlaceWorkspace, Placed, place_piece, place_piece_on};
use mou_sim::sew::{CORD, LoopClass, Sewing, sew};

use super::probe_common::{Reversed, Sweep, step_tuned};
use super::sim_garment::{OnBody, Pieces, skin_field};

/// How far from the skin the collider looks, mm. Farther, a vertex is free: it would have
/// to cross this in one substep to be missed (27 m/s at 15 substeps).
pub const REACH_MM: f32 = 30.0;

/// Under this distance from the skin, mm, the direction to the nearest point is noise and
/// the normal of the skin is used instead.
pub const ON_SKIN_MM: f32 = 1e-4;

/// A garment is at rest when no vertex moves faster than this, mm/s (0.17 mm per frame),
/// for [`REST_FRAMES`] frames: the sleep of D70. The solver's own noise at rest is 0.03 to
/// 0.22 mm/s (M4-T05).
pub const REST_SPEED_MM_S: f32 = 10.0;
pub const REST_FRAMES: u32 = 30;

/// Seconds the growth and the closing of the seams take (D61, D63).
pub const GROW_S: f32 = 1.5;

/// How far above and below the height a rim starts at its home is looked for, mm
/// ([`Skin::home`]): from under the bust to above the crotch.
pub const HOME_UP_MM: f32 = 100.0;
pub const HOME_DOWN_MM: f32 = 200.0;

/// The skin of a body as the reference solver collides with it.
pub struct Skin {
    pub topo: Topology,
    pub pos: Vec<Vec3A>,
    /// One unit normal per vertex.
    pub normals: Vec<Vec3A>,
    pub zones: Vec<FaceZone>,
    pub bvh: Bvh,
    /// Faces the cloth goes through (R5: hands and forearms), per face; empty = none.
    pub open: Vec<bool>,
}

impl Skin {
    pub fn of(engine: &Engine) -> Self {
        let body = &engine.scene().body;
        let topo = body.topology().clone();
        let pos = body.skin_positions().to_vec();
        let zones = (0..topo.face_count())
            .map(|f| body.zone(FaceId(f)))
            .collect();
        Self {
            bvh: Bvh::build(&topo, &pos),
            normals: body.skin_normals().to_vec(),
            zones,
            topo,
            pos,
            open: Vec::new(),
        }
    }

    /// Signed distance of `p` from the faces `accept` takes (negative inside), the unit
    /// direction it grows along and the nearest face; `None` past `reach`.
    ///
    /// The sign is taken against the normal of the skin interpolated at the nearest point,
    /// not against the normal of the nearest face: when the nearest point is on an edge or
    /// a vertex, the face normal gives the wrong side for points beyond a concave crease
    /// (Bærentzen and Aanæs 2005, "Signed distance computation using the angle weighted
    /// pseudonormal"); the interpolated vertex normal is the same idea, continuous.
    #[allow(clippy::many_single_char_names)]
    pub fn signed(
        &self,
        p: Vec3,
        reach: f32,
        accept: impl FnMut(FaceId) -> bool,
    ) -> Option<(f32, Vec3, FaceId)> {
        let at = Vec3A::from(p);
        let hit = self
            .bvh
            .closest_point(&self.topo, &self.pos, at, reach, accept)?;
        let [a, b, c] = self.topo.face_vertices(hit.point.face);
        let [w0, w1, w2] = hit.point.barycentric();
        let normal = self.normals[a.0 as usize] * w0
            + self.normals[b.0 as usize] * w1
            + self.normals[c.0 as usize] * w2;
        let normal = Vec3::from(normal).normalize_or_zero();
        let d = Vec3::from(at - hit.position);
        let inside = d.dot(normal) < 0.0;
        let grad = if hit.dist > ON_SKIN_MM {
            d / if inside { -hit.dist } else { hit.dist }
        } else {
            normal
        };
        Some((
            if inside { -hit.dist } else { hit.dist },
            grad,
            hit.point.face,
        ))
    }

    /// Length round the trunk at height `y`, mm: the faces of no zone (trunk and legs) cut
    /// by the horizontal plane. Above the crotch it is one closed line.
    #[allow(clippy::many_single_char_names)]
    pub fn girth(&self, y: f32) -> f32 {
        let mut sum = 0.0_f32;
        for f in 0..self.topo.face_count() {
            if self.zones[f as usize] != FaceZone::NONE {
                continue;
            }
            let Some(p) = self.topo.face_positions(FaceId(f), &self.pos) else {
                continue;
            };
            // Where the sides of the triangle cross the plane: none or two.
            let mut cut = [Vec3A::ZERO; 2];
            let mut n = 0;
            for k in 0..3 {
                let (a, b) = (p[k], p[(k + 1) % 3]);
                if (a.y >= y) != (b.y >= y) && n < 2 {
                    cut[n] = a + (b - a) * ((y - a.y) / (b.y - a.y));
                    n += 1;
                }
            }
            if n == 2 {
                sum += cut[0].distance(cut[1]);
            }
        }
        sum
    }

    /// Length of a band pulled taut round the trunk at height `y`, mm: the convex hull of
    /// the line [`Skin::girth`] measures (a tape bridges the hollows of the back and of the
    /// belly instead of following them).
    #[allow(clippy::many_single_char_names)]
    pub fn girth_taut(&self, y: f32) -> f32 {
        let mut points: Vec<(f32, f32)> = Vec::new();
        for f in 0..self.topo.face_count() {
            if self.zones[f as usize] != FaceZone::NONE {
                continue;
            }
            let Some(p) = self.topo.face_positions(FaceId(f), &self.pos) else {
                continue;
            };
            for k in 0..3 {
                let (a, b) = (p[k], p[(k + 1) % 3]);
                if (a.y >= y) != (b.y >= y) {
                    let c = a + (b - a) * ((y - a.y) / (b.y - a.y));
                    points.push((c.x, c.z));
                }
            }
        }
        points.sort_by(|p, q| p.0.total_cmp(&q.0).then(p.1.total_cmp(&q.1)));
        points.dedup();
        if points.len() < 3 {
            return 0.0;
        }
        // Andrew's monotone chain: the lower hull, then the upper.
        let cross = |o: (f32, f32), a: (f32, f32), b: (f32, f32)| {
            (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
        };
        let mut hull: Vec<(f32, f32)> = Vec::new();
        for pass in 0..2 {
            let start = hull.len();
            let walk: Box<dyn Iterator<Item = &(f32, f32)>> = if pass == 0 {
                Box::new(points.iter())
            } else {
                Box::new(points.iter().rev())
            };
            for &p in walk {
                while hull.len() >= start + 2
                    && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0
                {
                    hull.pop();
                }
                hull.push(p);
            }
            hull.pop();
        }
        (0..hull.len())
            .map(|k| {
                let (a, b) = (hull[k], hull[(k + 1) % hull.len()]);
                (a.0 - b.0).hypot(a.1 - b.1)
            })
            .sum()
    }

    /// The height at which the trunk is narrowest round between [`HOME_UP_MM`] above
    /// `start_y` and [`HOME_DOWN_MM`] below, mm: the waist. Where [`Skin::home`] has no
    /// answer because the skin is everywhere longer than the rim, this is the limit of its
    /// answer as the rim gets as long as the shortest place (M4-T07c).
    pub fn narrowest(&self, start_y: f32) -> f32 {
        let mut best = (f32::MAX, start_y);
        let mut y = (start_y + HOME_UP_MM).ceil();
        while y > start_y - HOME_DOWN_MM {
            let around = self.girth(y);
            if around < best.0 {
                best = (around, y);
            }
            y -= 1.0;
        }
        best.1
    }

    /// Where a rim of `paper` mm that cannot get longer comes to rest going down from a
    /// waist (rule 5 of D82): the height, mm, at which the skin `off` mm thicker is as long
    /// round as the rim, on the side where the body widens downwards (the hips); the one
    /// nearest to `start_y` if there are several within [`HOME_UP_MM`] above it and
    /// [`HOME_DOWN_MM`] below. The skin made thicker is longer by `2π·off` whatever its
    /// shape, as long as it is one closed line. `None` if the body is nowhere that long
    /// there, or everywhere longer.
    pub fn home(&self, paper: f32, off: f32, start_y: f32) -> Option<f32> {
        let around = |y: f32| self.girth(y) + std::f32::consts::TAU * off;
        let mut best: Option<f32> = None;
        let mut y = (start_y + HOME_UP_MM).ceil();
        let mut above = around(y);
        while y > start_y - HOME_DOWN_MM {
            let below = around(y - 1.0);
            if above <= paper && paper < below {
                let at = y - (paper - above) / (below - above);
                if best.is_none_or(|b| (at - start_y).abs() < (b - start_y).abs()) {
                    best = Some(at);
                }
            }
            (y, above) = (y - 1.0, below);
        }
        best
    }

    /// Vertices of `state` under the skin (all of it, hands included): how many and the
    /// deepest, mm; and the nearest any vertex is to the skin from outside.
    pub fn under(&self, state: &State) -> (usize, f32, f32) {
        let (mut count, mut deepest, mut nearest) = (0, 0.0_f32, f32::MAX);
        for p in &state.pos {
            if let Some((d, ..)) = self.signed(p.truncate(), REACH_MM, |_| true) {
                if d < 0.0 {
                    count += 1;
                    deepest = deepest.max(-d);
                } else {
                    nearest = nearest.min(d);
                }
            }
        }
        (count, deepest, nearest)
    }
}

impl Collider for Skin {
    fn sample(&self, p: Vec3) -> (f32, Vec3) {
        let open = &self.open;
        self.signed(p, REACH_MM, |f| open.is_empty() || !open[f.0 as usize])
            .map_or((f32::MAX, Vec3::Y), |(d, n, _)| (d, n))
    }
}

/// How a garment is meshed and packed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Build {
    pub step_mm: f64,
    pub diagonals: Diagonals,
    pub tri_order: ColorOrder,
    pub tri_rounds: u32,
    /// The pose of M4-T20a (D80): `place_piece_on` with the field of the product, so that
    /// the lengthened hems start hung from the body and no vertex starts under the skin.
    /// `false` is the pose of M4-T04, the hems squashed onto the piece.
    pub hung: bool,
}

/// A garment on the body in the pose of M4-T04, packed.
pub struct Worn {
    pub garment: Garment,
    /// Per triangle: the unit direction on the paper, `(weft, warp)`, from the top stretch
    /// of its piece to the triangle (the way a skirt hangs), and that distance, mm.
    pub down: Vec<[f32; 2]>,
    pub from_top: Vec<f32>,
    /// Per triangle, the area on the paper, mm².
    pub area: Vec<f32>,
    /// Links that are pieces of cord, and their rest length as given; seam pairs.
    pub cords: usize,
    pub pairs: usize,
    /// Per link of the garment: whether it is a piece of cord.
    pub is_cord: Vec<bool>,
    /// Per link of the garment: the seam of the table it comes from (`sew::OPEN` for a
    /// centre closed, `sew::CORD` for a cord).
    pub link_seam: Vec<u32>,
    /// Per seam of the table, the lengths of its two sides on the paper, mm.
    pub seam_len: Vec<[f64; 2]>,
    /// The segments of the top stretches of every piece (the waist of a skirt): the two
    /// vertices of the garment and the length on the paper, mm.
    pub top: Vec<(u32, u32, f32)>,
    /// Per segment of `top`: whether its stretch is a free edge (sewn to nothing).
    pub top_free: Vec<bool>,
    /// The tapes of the garment (D76, D83): since M4-T06b the loops `mou_sim::sew::loops`
    /// finds on the garment sewn that have a tape, the high ones (the waist of a skirt, a
    /// neckline) and the cords (the bottom of a gathered sleeve), in its order. Until then
    /// they were made by hand from the free top stretches ([`Loops::of`]).
    pub loops: Loops,
    /// The garment as the product packs it (`pack_taped`): the tapes of `loops` in it and
    /// the weight of the high ones in `pos.w`. [`drape_seen`] checks that the run D83
    /// decides starts from these bytes.
    pub taped: Garment,
    /// Every loop of free border of the garment, bare ones too, with its class and cosine.
    pub border: mou_sim::sew::Loops,
    /// M4-T07c, a diagnosis: the loops of the sewn top stretches that are a waist seam (the
    /// top of a skirt sewn to a bodice), walked like those of [`Worn::loops`]. D76 puts no
    /// tape there.
    pub seam_loops: Loops,
    /// Per packed mesh: the piece of the table it is of, whether it is the mirrored copy,
    /// and its triangles in the garment.
    pub meshes: Vec<(u32, bool, std::ops::Range<usize>)>,
    /// Per packed mesh: the lowest and the highest of its vertices at the start, mm, and
    /// its area on the paper, mm².
    pub mesh_span: Vec<(f32, f32, f64)>,
    /// Per seam of the table: its letter, its kind and the two pieces it sews.
    pub seam_name: Vec<String>,
    /// The triangle that starts most squashed, in area.
    pub area_min: f64,
    /// The side that starts most stretched.
    pub side_max: f64,
    /// Lengthened hems that start hung from the body ([`Build::hung`]).
    pub hems: u32,
}

/// Stretches of a rim whose mean height at the start is within this of the highest are
/// "the top" of a piece, mm (a waist cut by darts is several stretches). Small: a skirt
/// opened to a wheel starts with its whole length on a band of 40 mm, its side seams 20 mm
/// under the waist on the mean and its hem 40.
const TOP_BAND_MM: f32 = 8.0;

/// A sewn top stretch that starts this far under the highest top of the garment, mm, is a
/// waist seam ([`Worn::seam_loops`]): a bodice is 350 mm and more from shoulder to waist.
const WAIST_UNDER_TOP_MM: f32 = 200.0;

impl Worn {
    #[allow(clippy::too_many_lines, clippy::cast_possible_truncation)]
    pub fn of(engine: &Engine, build: &Build) -> Self {
        let pattern = &engine.scene().pattern;
        let pieces = Pieces::of(engine);
        let mut mesh_ws = MeshWorkspace::new();
        let meshes = pieces.meshes_with(engine, &mut mesh_ws, build.step_mm, build.diagonals);
        let on_body = OnBody::of(engine, &pieces);
        let sew_pieces = pieces.sewn(engine);
        let mut sewing = Sewing::new();
        sew(&sew_pieces, &meshes, &pattern.seams().seams, &mut sewing);
        assert!(sewing.unsewn.is_empty(), "seams not sewn");

        // The garment: each piece, then its mirrored copy (the numbering of `sew`).
        let mut worn_meshes: Vec<(SimMesh, u32)> = Vec::new();
        let mut start: Vec<[f32; 3]> = Vec::new();
        let mut metric: Vec<[f32; 3]> = Vec::new();
        let mut place_ws = PlaceWorkspace::new();
        let (mut placed, mut copy) = (Placed::new(), Placed::new());
        let (mut area_min, mut side_max) = (1.0_f64, 1.0_f64);
        // The skin as the product has it when it places a garment: its field.
        let field = build.hung.then(|| skin_field(engine));
        let mut hems = 0;
        for (i, mesh) in meshes.iter().enumerate() {
            let input = on_body.input(engine, &pieces, &meshes, i);
            let stats = match &field {
                Some(field) => place_piece_on(&input, field, &mut place_ws, &mut placed),
                None => place_piece(&input, &mut place_ws, &mut placed),
            }
            .unwrap_or_else(|e| panic!("{:?}: {e}", pieces.ids[i]));
            assert_eq!(
                (stats.flipped, stats.outside, stats.blocked),
                (0, 0, 0),
                "{:?}: a pose turned over, outside its piece or through the skin",
                pieces.ids[i]
            );
            hems += stats.hems;
            area_min = area_min.min(stats.area_min);
            side_max = side_max.max(stats.side_max);
            assert_eq!(sewing.piece_first[i] as usize, start.len(), "the numbering");
            start.extend_from_slice(&placed.positions);
            metric.extend_from_slice(&placed.metric0);
            worn_meshes.push((mesh.clone(), i as u32));
            if pieces.copies[i] {
                placed.write_mirrored(&mut copy);
                assert_eq!(sewing.copy_first[i] as usize, start.len(), "the numbering");
                start.extend_from_slice(&copy.positions);
                metric.extend_from_slice(&copy.metric0);
                let mut mirrored = SimMesh::new();
                mesh.write_mirrored(&mut mirrored);
                worn_meshes.push((mirrored, i as u32));
            }
        }
        assert_eq!(start.len(), sewing.vertices as usize, "the vertices");
        let start4: Vec<Vec4> = start
            .iter()
            .map(|p| Vec3::from_array(*p).extend(0.0))
            .collect();
        sewing.set_start(&start4);

        let pack_pieces: Vec<PackPiece<'_>> = worn_meshes
            .iter()
            .map(|(mesh, piece)| PackPiece {
                mesh,
                piece: *piece,
            })
            .collect();
        let mut garment = Garment::new();
        pack(
            &PackInput {
                pieces: &pack_pieces,
                positions: Positions::Xyz(&start),
                metric0: Metric::F32(&metric),
                links: &sewing.links,
                tri_order: build.tri_order,
                tri_rounds: build.tri_rounds,
            },
            &mut PackWorkspace::new(),
            &mut garment,
        )
        .expect("a garment");
        garment
            .cloth()
            .check(garment.vertex_count(), &mut Vec::new())
            .expect("a cloth");

        // The way each piece hangs on the paper: from its top stretches.
        let (mut down, mut from_top, mut area) = (Vec::new(), Vec::new(), Vec::new());
        let mut top_rim = Vec::new();
        let mut top_free = Vec::new();
        let view = pattern.view();
        for (k, (mesh, piece)) in worn_meshes.iter().enumerate() {
            let edges = &view
                .pieces
                .iter()
                .find(|p| p.id == pieces.ids[*piece as usize])
                .expect("a piece of the view")
                .edges;
            let base = garment.vertex_base[k] as usize;
            let height = |v: u32| start[base + v as usize][1];
            let (stretches, free): (Vec<&[u32]>, Vec<bool>) = (0..mesh.edges as usize)
                .flat_map(|e| {
                    let free = edges[e].kind == PatternEdgeKind::Free;
                    [(mesh.edge(e), free), (mesh.mirrored_edge(e), free)]
                })
                .filter(|(s, _)| !s.is_empty())
                .unzip();
            let mean = |s: &[u32]| s.iter().map(|&v| height(v)).sum::<f32>() / s.len() as f32;
            let highest = stretches.iter().map(|s| mean(s)).fold(f32::MIN, f32::max);
            let top: Vec<DVec2> = stretches
                .iter()
                .filter(|s| mean(s) >= highest - TOP_BAND_MM)
                .flat_map(|s| s.iter().map(|&v| mesh.fabric[v as usize]))
                .collect();
            for (stretch, free) in stretches
                .iter()
                .zip(&free)
                .filter(|(s, _)| mean(s) >= highest - TOP_BAND_MM)
            {
                for w in stretch.windows(2) {
                    let len = mesh.fabric[w[0] as usize].distance(mesh.fabric[w[1] as usize]);
                    top_rim.push((base as u32 + w[0], base as u32 + w[1], len as f32));
                    top_free.push(*free);
                }
            }
            for t in &mesh.triangles {
                let [a, b, c] = t.map(|v| mesh.fabric[v as usize]);
                let centre = (a + b + c) / 3.0;
                let nearest = top
                    .iter()
                    .copied()
                    .min_by(|p, q| {
                        p.distance_squared(centre)
                            .total_cmp(&q.distance_squared(centre))
                    })
                    .expect("a top");
                let d = centre - nearest;
                let len = d.length();
                let dir = if len > 1e-9 { d / len } else { DVec2::Y };
                down.push([dir.x as f32, dir.y as f32]);
                from_top.push(len as f32);
                area.push((0.5 * (b - a).perp_dot(c - a).abs()) as f32);
            }
        }
        assert_eq!(down.len(), garment.triangle_count(), "the triangles");

        let is_cord: Vec<bool> = garment
            .link_source
            .iter()
            .map(|&k| sewing.source[k as usize] == CORD)
            .collect();
        let link_seam = garment
            .link_source
            .iter()
            .map(|&k| sewing.source[k as usize])
            .collect();
        // The loops of the garment and their classes from the pose (M4-T06b), and the
        // garment packed with them as the product does.
        let mut border = mou_sim::sew::Loops::new();
        mou_sim::sew::loops(&sew_pieces, &meshes, &sewing, &mut border);
        border.classify(&start);
        let mut taped = Garment::new();
        pack_taped(
            &PackInput {
                pieces: &pack_pieces,
                positions: Positions::Xyz(&start),
                metric0: Metric::F32(&metric),
                links: &sewing.links,
                tri_order: build.tri_order,
                tri_rounds: build.tri_rounds,
            },
            &border,
            &mut PackWorkspace::new(),
            &mut taped,
        )
        .expect("a garment with its tapes");
        let loops = Loops::taped(&border, &garment);
        assert_eq!(loops.bands, taped.bands, "the tapes packed");
        assert_eq!(loops.vertices, taped.band_vertices, "their loops");
        // A waist seam: the sewn top stretches that start well under the highest top of the
        // garment (the shoulders of its bodice).
        let height = |v: u32| garment.positions[v as usize][1];
        let highest = top_rim
            .iter()
            .map(|&(a, _, _)| height(a))
            .fold(f32::MIN, f32::max);
        let at_waist: Vec<bool> = top_rim
            .iter()
            .zip(&top_free)
            .map(|(&(a, _, _), free)| !free && height(a) < highest - WAIST_UNDER_TOP_MM)
            .collect();
        let no_cords = vec![false; is_cord.len()];
        let seam_loops = Loops::of(&garment, &no_cords, &top_rim, &at_waist);
        let meshes = worn_meshes
            .iter()
            .enumerate()
            .map(|(k, (mesh, piece))| {
                let first = garment.triangle_base[k] as usize;
                let copy = k > 0 && worn_meshes[k - 1].1 == *piece;
                (*piece, copy, first..first + mesh.triangles.len())
            })
            .collect();
        let mesh_span = worn_meshes
            .iter()
            .enumerate()
            .map(|(k, (mesh, _))| {
                let base = garment.vertex_base[k] as usize;
                let ys = (0..mesh.rest.len()).map(|v| start[base + v][1]);
                (
                    ys.clone().fold(f32::MAX, f32::min),
                    ys.fold(f32::MIN, f32::max),
                    mesh.area(),
                )
            })
            .collect();
        let seam_name = pattern
            .seams()
            .seams
            .iter()
            .enumerate()
            .map(|(k, seam)| {
                format!(
                    "{} ({:?}, pieces {} and {}{})",
                    char::from(b'A' + (k % 26) as u8),
                    seam.kind,
                    seam.sides[0].piece,
                    seam.sides[1].piece,
                    if seam.sides[1].twin { " mirrored" } else { "" },
                )
            })
            .collect();
        Self {
            loops,
            taped,
            border,
            seam_loops,
            meshes,
            mesh_span,
            seam_name,
            top_free,
            link_seam,
            seam_len: pattern.seams().seams.iter().map(|s| s.len_mm).collect(),
            cords: sewing.cord_links().len(),
            pairs: sewing.pair_links().len(),
            is_cord,
            top: top_rim,
            garment,
            down,
            from_top,
            area,
            area_min,
            side_max,
            hems,
        }
    }
}

/// Closed loops with a tape, as the probes read them. [`Worn::loops`] are those of the
/// garment ([`Loops::taped`], M4-T06b). [`Loops::of`] makes loops by hand from two things
/// the probe has, the top stretches of the pieces and the pieces of cord: it is how the
/// probes of M4-T07b made the tapes of D76, and what is left of it is the diagnosis of
/// [`Worn::seam_loops`].
#[derive(Clone, Debug, Default)]
pub struct Loops {
    pub bands: Vec<Band>,
    /// The loops one after the other, [`BAND_JUMP`] set where the next step is a seam.
    pub vertices: Vec<u32>,
    /// Per loop: whether it is made of cord (else of top stretches), how many seams it
    /// crosses and the mean height it starts at, mm.
    pub cord: Vec<bool>,
    /// Per loop: whether its tape has the weight of a finished edge when the run weighs
    /// tapes. Of the garment: the high loops and the cords with the cloth under them (D90,
    /// as `pack_taped` decides it); by hand: the loops that are not cords.
    pub weighs: Vec<bool>,
    /// Per loop: its length on the paper, mm: what its weight is counted on. `rest0` of the
    /// band of a cord is the length of the loop in the pose instead (D93).
    pub paper: Vec<f32>,
    pub seams: Vec<usize>,
    pub start_y: Vec<f32>,
    /// Segments left out because they are on no closed loop: a chain with an end that is
    /// sewn to nothing of the kind, or a point where more than two of them meet.
    pub open: usize,
}

impl Loops {
    /// The loops of `border` that have a tape, in its order: what `pack_taped` packs.
    /// `cord` is the class [`LoopClass::Cord`]; the others are high.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn taped(border: &mou_sim::sew::Loops, garment: &Garment) -> Self {
        let mut out = Self::default();
        for (k, band) in border.bands.iter().enumerate() {
            if !border.class[k].taped() {
                continue;
            }
            let ring = border.ring(k);
            out.start_y.push(
                ring.iter()
                    .map(|&v| garment.positions[(v & !BAND_JUMP) as usize][1])
                    .sum::<f32>()
                    / ring.len() as f32,
            );
            // D93: the tape of a cord starts as long as its loop is posed, summed as
            // `pack_taped` sums it.
            let at = |i: usize| {
                let [x, y, z, _] = garment.positions[(ring[i % ring.len()] & !BAND_JUMP) as usize];
                Vec3::new(x, y, z)
            };
            let posed: f32 = (0..ring.len())
                .filter(|&i| ring[i] & BAND_JUMP == 0)
                .map(|i| at(i).distance(at(i + 1)))
                .sum();
            let cord = border.class[k] == LoopClass::Cord;
            out.bands.push(Band {
                first: out.vertices.len() as u32,
                rest0: if cord { posed } else { band.rest0 },
                ..*band
            });
            out.paper.push(band.rest0);
            out.vertices.extend_from_slice(ring);
            out.cord.push(cord);
            out.weighs.push(
                border.class[k] == LoopClass::High || border.cosine[k] >= mou_sim::sew::HIGH_COSINE,
            );
            out.seams.push(border.jumps(k));
        }
        out.open = border.open_edges as usize;
        out
    }

    /// Walks the segments (cord first, then free top; a segment that is both is cord) from
    /// vertex to vertex; where a chain ends, it goes on from the vertex a seam pair sews
    /// its end to, if that is the end of another chain.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn of(garment: &Garment, is_cord: &[bool], top: &[(u32, u32, f32)], free: &[bool]) -> Self {
        use std::collections::{BTreeMap, BTreeSet};
        // (a, b, rest0, rest1, cord)
        let mut segments: Vec<(u32, u32, f32, f32, bool)> = Vec::new();
        let mut have = BTreeSet::new();
        for (link, _) in garment.links.iter().zip(is_cord).filter(|(_, c)| **c) {
            have.insert((link.a.min(link.b), link.a.max(link.b)));
            segments.push((link.a, link.b, link.rest0, link.rest1, true));
        }
        for (&(a, b, len), _) in top.iter().zip(free).filter(|(_, f)| **f) {
            if have.insert((a.min(b), a.max(b))) {
                segments.push((a, b, len, len, false));
            }
        }
        let mut at: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (k, s) in segments.iter().enumerate() {
            at.entry(s.0).or_default().push(k);
            at.entry(s.1).or_default().push(k);
        }
        // The ends of the chains, and what each is sewn to among them.
        let ends: BTreeSet<u32> = at
            .iter()
            .filter(|(_, s)| s.len() == 1)
            .map(|(&v, _)| v)
            .collect();
        let mut across: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for (link, _) in garment.links.iter().zip(is_cord).filter(|(_, c)| !**c) {
            if ends.contains(&link.a) && ends.contains(&link.b) {
                across.entry(link.a).or_default().push(link.b);
                across.entry(link.b).or_default().push(link.a);
            }
        }
        let mut out = Self::default();
        let mut used = vec![false; segments.len()];
        for first in 0..segments.len() {
            if used[first] {
                continue;
            }
            let (mut ring, mut rest, mut jumps) = (Vec::new(), [0.0_f64; 2], 0);
            let (mut segment, mut from) = (first, segments[first].0);
            let closed = loop {
                used[segment] = true;
                let s = segments[segment];
                rest[0] += f64::from(s.2);
                rest[1] += f64::from(s.3);
                ring.push(from);
                let to = if s.0 == from { s.1 } else { s.0 };
                let here = &at[&to];
                let (next, start) = if here.len() == 2 {
                    (here[usize::from(here[0] == segment)], to)
                } else if here.len() == 1 {
                    // The end of a chain: over the seam, if exactly one chain goes on there.
                    let Some(&[other]) = across.get(&to).map(Vec::as_slice) else {
                        break false;
                    };
                    ring.push(to | BAND_JUMP);
                    jumps += 1;
                    (at[&other][0], other)
                } else {
                    break false;
                };
                if next == first && start == segments[first].0 {
                    break true;
                }
                if used[next] {
                    break false;
                }
                (segment, from) = (next, start);
            };
            let cord = segments[first].4;
            if !closed || ring.len() < 3 {
                out.open += ring.iter().filter(|v| **v & BAND_JUMP == 0).count();
                continue;
            }
            out.start_y.push(
                ring.iter()
                    .map(|&v| garment.positions[(v & !BAND_JUMP) as usize][1])
                    .sum::<f32>()
                    / ring.len() as f32,
            );
            out.bands.push(Band {
                first: out.vertices.len() as u32,
                count: ring.len() as u32,
                rest0: rest[0] as f32,
                rest1: rest[1] as f32,
            });
            out.paper.push(rest[0] as f32);
            out.vertices.extend(&ring);
            out.cord.push(cord);
            out.weighs.push(!cord);
            out.seams.push(jumps);
        }
        out
    }

    /// The vertices of loop `k`, with their marks.
    pub fn ring(&self, k: usize) -> &[u32] {
        let band = self.bands[k];
        &self.vertices[band.first as usize..(band.first + band.count) as usize]
    }

    /// Loop `k` as it is in `state`: its length, the seams it crosses left out, and the
    /// mean height of its vertices, mm.
    #[allow(clippy::cast_precision_loss)]
    pub fn now(&self, k: usize, state: &State) -> (f32, f32) {
        let ring = self.ring(k);
        let at = |i: usize| state.pos[(ring[i % ring.len()] & !BAND_JUMP) as usize].truncate();
        let length = (0..ring.len())
            .filter(|&i| ring[i] & BAND_JUMP == 0)
            .map(|i| at(i).distance(at(i + 1)))
            .sum();
        let height = (0..ring.len()).map(|i| at(i).y).sum::<f32>() / ring.len() as f32;
        (length, height)
    }
}

/// How a worn garment is draped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub substeps: u32,
    pub scheme: StrainScheme,
    pub sweep: Sweep,
    pub tuning: Tuning,
    /// [`Settings::compression`]: 1 is off, D79 takes `cpu::COMPRESSION_SOFT`.
    pub compression: f32,
    pub fabric: Fabric,
    /// Seconds the metric takes to grow and the seams to close; 0 = at once.
    pub grow_s: f32,
    /// The top of every piece held where it starts (a diagnosis: a skirt whose waist cannot
    /// slide nor open, to tell the stretch of its length from the sliding of its waist).
    pub pin_top: bool,
    /// The tapes of D76 on the loops of [`Worn::loops`].
    pub taped: bool,
    /// A diagnosis: the tapes of the top loops this much longer than the paper, mm (D76
    /// says 0).
    pub tape_slack_mm: f32,
    /// A diagnosis: the free top loops held where they start for this long, s, then let go
    /// (0 = never held): what the tape does once the garment has grown, without what the
    /// growth does to the waist.
    pub hold_top_s: f32,
    /// What the tape of a free top loop weighs (D83), as the width of cloth that weighs as
    /// much, mm: `cpu::BAND_CLOTH_MM` is what is decided, 0 is the tape of D76, without
    /// weight. Added to the nodal areas of the vertices of the loop by `cpu::band_areas`;
    /// the loops of the cords have none.
    pub tape_cloth_mm: f32,
    /// M4-T07c, a diagnosis: a tape as the others on the loops of [`Worn::seam_loops`] too
    /// (the waist seam of a dress).
    pub tape_seams: bool,
    pub seconds: u32,
}

/// What a drape looked like while it ran.
#[derive(Clone, Debug)]
pub struct Trace {
    /// At the end of each second: fastest vertex and mean speed, mm/s.
    pub speeds: Vec<(f32, f32)>,
    /// When the garment came to rest (the end of the first [`REST_FRAMES`] frames under
    /// [`REST_SPEED_MM_S`] after the growth), s.
    pub rest_s: Option<f32>,
    /// The fastest vertex at the end of every frame, mm/s (M4-T14b: D81 read to the letter).
    pub tops: Vec<f32>,
    /// Wall-clock milliseconds per step.
    pub ms_per_step: f64,
}

/// Drapes `worn` on `skin` from its pose. `each_second` sees the state at the end of every
/// simulated second.
pub fn drape<C: Collider>(
    worn: &Worn,
    skin: &C,
    run: &Run,
    each_second: impl FnMut(u32, &State),
) -> (State, Trace) {
    drape_seen(worn, skin, run, each_second, None)
}

/// Adds the weight of a tape `cloth_mm` of cloth wide to the vertices of the loop `ring`,
/// `length` mm long on the paper: `cpu::band_areas` says how much to each, and it goes in
/// `pos.w` as M4-T06b will pack it.
fn weigh(state: &mut State, ring: &[u32], length: f32, cloth_mm: f32) {
    band_areas(ring, length, cloth_mm, |v, mm2| {
        state.pos[v].w = inv_area_with(state.pos[v].w, mm2);
    });
}

/// What [`drape_seen`] shows every pass to: the frame from 1, the pass, the state after it.
pub type EachPass<'a> = &'a mut dyn FnMut(u32, Pass, &State);

/// A pass of a substep, as [`drape_seen`] shows the state after it. `Start` is the state
/// before the substep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    Start,
    Predict,
    Strain,
    Bend,
    Links,
    Bands,
    Collide,
}

/// One substep as `cpu::substep_tuned` runs it, pass by pass, `seen` looking at the state
/// after each (M4-T07c). The same calls in the same order: the same bytes.
fn substep_seen<C: Collider>(
    state: &mut State,
    cloth: &Cloth<'_>,
    u: &Uniforms,
    scheme: StrainScheme,
    tuning: &Tuning,
    collider: &C,
    seen: &mut dyn FnMut(Pass, &State),
) {
    use mou_sim::cpu;
    seen(Pass::Start, state);
    cpu::predict(state, u);
    seen(Pass::Predict, state);
    match scheme {
        StrainScheme::Colored => cpu::strain_colored_tuned(state, cloth, u, tuning),
        StrainScheme::Jacobi => cpu::strain_jacobi_tuned(state, cloth, u, tuning),
    }
    seen(Pass::Strain, state);
    for _ in 0..tuning.bend_passes {
        cpu::bend(state, cloth, u);
    }
    seen(Pass::Bend, state);
    for _ in 0..tuning.link_passes {
        cpu::links(state, cloth, u);
    }
    seen(Pass::Links, state);
    cpu::bands(state, cloth, u);
    seen(Pass::Bands, state);
    for _ in 0..cpu::SKIN_PASSES {
        cpu::collide(state, collider, u);
    }
    seen(Pass::Collide, state);
    cpu::velocity(state, u);
}

/// [`drape`], and with `each_pass` the state after every pass of every substep (the frame
/// from 1, the pass, the state). Without it the steps are the solver's own.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn drape_seen<C: Collider>(
    worn: &Worn,
    skin: &C,
    run: &Run,
    mut each_second: impl FnMut(u32, &State),
    mut each_pass: Option<EachPass<'_>>,
) -> (State, Trace) {
    let mut bands = worn.loops.bands.clone();
    let mut band_vertices = worn.loops.vertices.clone();
    let mut cord = worn.loops.cord.clone();
    if run.tape_seams {
        let first = band_vertices.len() as u32;
        bands.extend(worn.seam_loops.bands.iter().map(|b| Band {
            first: b.first + first,
            ..*b
        }));
        band_vertices.extend(&worn.seam_loops.vertices);
        cord.extend(&worn.seam_loops.cord);
    }
    for (band, cord) in bands.iter_mut().zip(&cord) {
        if !cord {
            band.rest0 += run.tape_slack_mm;
            band.rest1 += run.tape_slack_mm;
        }
    }
    let cloth = Cloth {
        bands: if run.taped { &bands } else { &[] },
        band_vertices: &band_vertices,
        ..worn.garment.cloth()
    };
    cloth
        .check(worn.garment.vertex_count(), &mut Vec::new())
        .expect("a cloth with its tapes");
    let reversed = Reversed::of(&cloth);
    let back = reversed.view(&cloth);
    let mut state = worn.garment.state();
    if run.taped && run.tape_cloth_mm > 0.0 {
        for (k, band) in worn.loops.bands.iter().enumerate() {
            if worn.loops.weighs[k] {
                let ring = &band_vertices[band.first as usize..(band.first + band.count) as usize];
                weigh(&mut state, ring, worn.loops.paper[k], run.tape_cloth_mm);
            }
        }
        for band in bands.iter().skip(worn.loops.bands.len()) {
            let ring = &band_vertices[band.first as usize..(band.first + band.count) as usize];
            weigh(
                &mut state,
                ring,
                band.rest0 - run.tape_slack_mm,
                run.tape_cloth_mm,
            );
        }
    }
    // The run D83 decides is the garment the product packs, to the bit (M4-T06b): the same
    // tapes, the same weight in `pos.w`.
    #[allow(clippy::float_cmp)]
    if run.taped
        && run.tape_cloth_mm == BAND_CLOTH_MM
        && run.tape_slack_mm == 0.0
        && !run.tape_seams
    {
        assert_eq!(bands, worn.taped.bands, "the tapes of the packed garment");
        assert_eq!(band_vertices, worn.taped.band_vertices, "their loops");
        let bits = |s: &State| -> Vec<[u32; 4]> {
            s.pos
                .iter()
                .map(|p| p.to_array().map(f32::to_bits))
                .collect()
        };
        assert!(
            bits(&state) == bits(&worn.taped.state()),
            "pos.w of the packed garment"
        );
    }
    if run.pin_top {
        for &(a, b, _) in &worn.top {
            state.pin(a as usize);
            state.pin(b as usize);
        }
    }
    // Held with the weight they have now, the one of their tape included.
    let held: Vec<(usize, f32)> = if run.hold_top_s > 0.0 {
        (0..worn.loops.bands.len())
            .filter(|&k| !worn.loops.cord[k])
            .flat_map(|k| worn.loops.ring(k).iter().map(|v| (v & !BAND_JUMP) as usize))
            .map(|v| (v, state.pos[v].w))
            .collect()
    } else {
        Vec::new()
    };
    for &(v, _) in &held {
        state.pin(v);
    }
    let mut trace = Trace {
        speeds: Vec::new(),
        rest_s: None,
        tops: Vec::new(),
        ms_per_step: 0.0,
    };
    let (mut done, mut quiet) = (0_u64, 0_u32);
    let started = std::time::Instant::now();
    let frames = 60 * run.seconds;
    for frame in 1..=frames {
        let t = frame as f32 / 60.0;
        if !held.is_empty() && frame == (run.hold_top_s * 60.0).round() as u32 + 1 {
            for &(v, w) in &held {
                state.pos[v].w = w;
            }
        }
        let s = if run.grow_s > 0.0 {
            (t / run.grow_s).min(1.0)
        } else {
            1.0
        };
        let settings = Settings {
            substeps: run.substeps,
            scheme: run.scheme,
            growth: s,
            ramp: s,
            compression: run.compression,
            ..Settings::default()
        };
        if let Some(each_pass) = each_pass.as_deref_mut() {
            let uniforms = Uniforms::new(&run.fabric, &settings);
            for _ in 0..settings.substeps.max(1) {
                let turned = run.sweep == Sweep::Alternate && done % 2 == 1;
                substep_seen(
                    &mut state,
                    if turned { &back } else { &cloth },
                    &uniforms,
                    settings.scheme,
                    &run.tuning,
                    skin,
                    &mut |pass, state| each_pass(frame, pass, state),
                );
                done += 1;
            }
        } else {
            step_tuned(
                &mut state,
                &cloth,
                &back,
                &run.fabric,
                &settings,
                &run.tuning,
                run.sweep,
                &mut done,
                skin,
            );
        }
        assert!(state.is_finite(), "not a number at frame {frame}");
        let (mut top, mut sum) = (0.0_f32, 0.0_f64);
        for v in &state.vel {
            let speed = v.truncate().length();
            top = top.max(speed);
            sum += f64::from(speed);
        }
        trace.tops.push(top);
        if s >= 1.0 && top < REST_SPEED_MM_S {
            quiet += 1;
            if quiet == REST_FRAMES && trace.rest_s.is_none() {
                trace.rest_s = Some(t);
            }
        } else {
            quiet = 0;
        }
        if frame % 60 == 0 {
            #[allow(clippy::cast_possible_truncation)]
            trace.speeds.push((top, (sum / state.len() as f64) as f32));
            each_second(frame / 60, &state);
        }
    }
    trace.ms_per_step = started.elapsed().as_secs_f64() * 1000.0 / f64::from(frames);
    (state, trace)
}

/// The deformation gradient of triangle `t`: the images of the weft and of the warp.
#[allow(clippy::many_single_char_names)]
fn gradient(state: &State, cloth: &Cloth<'_>, t: usize) -> (Vec3, Vec3) {
    let [i0, i1, i2] = [0, 1, 2].map(|k| cloth.tris[3 * t + k] as usize);
    let p0 = state.pos[i0].truncate();
    let e1 = state.pos[i1].truncate() - p0;
    let e2 = state.pos[i2].truncate() - p0;
    let [a, b, c, d] = cloth.tri_rest[t].inv;
    (e1 * a + e2 * c, e1 * b + e2 * d)
}

/// How much a garment has stretched.
#[derive(Clone, Copy, Debug)]
pub struct Stretch {
    /// How much longer a line from the top of a piece to its hem is, as a fraction: the
    /// mean over rings of 10 mm of the stretch along the hang, each ring weighted alike
    /// (R1: "a skirt of 550 mm gets 3% longer").
    pub length: f32,
    /// The same for the ring that stretches most.
    pub ring_max: f32,
    /// Mean over the area of the stretch along the warp, less one (criterion 2).
    pub warp: f32,
    /// The thread most stretched and most squashed among the triangles, as factors, and
    /// the 99th percentile of the larger of the two threads.
    pub thread_max: f32,
    pub thread_min: f32,
    pub thread_p99: f32,
    /// Triangles with a thread over 1.2 (rule 2: "no triangle beyond 20%"), and with one
    /// under 0.8.
    pub over_20: usize,
    pub under_20: usize,
}

/// Width of the rings of [`Stretch::length`], mm.
const RING_MM: f32 = 10.0;

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn stretch(worn: &Worn, state: &State) -> Stretch {
    let cloth = worn.garment.cloth();
    let n = cloth.tris.len() / 3;
    let rings = worn
        .from_top
        .iter()
        .fold(0.0_f32, |m, &d| m.max(d))
        .div_euclid(RING_MM) as usize
        + 1;
    let mut ring = vec![(0.0_f64, 0.0_f64); rings];
    let (mut warp, mut total) = (0.0_f64, 0.0_f64);
    let mut larger = Vec::with_capacity(n);
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    let (mut over, mut under) = (0, 0);
    for t in 0..n {
        if cloth.tri_rest[t].inv_area <= 0.0 {
            continue;
        }
        let (fu, fv) = gradient(state, &cloth, t);
        let [du, dv] = worn.down[t];
        let along = (fu * du + fv * dv).length();
        let area = f64::from(worn.area[t]);
        let r = &mut ring[(worn.from_top[t] / RING_MM) as usize];
        r.0 += area * f64::from(along);
        r.1 += area;
        warp += area * f64::from(fv.length());
        total += area;
        let (u, v) = (fu.length(), fv.length());
        lo = lo.min(u.min(v));
        hi = hi.max(u.max(v));
        over += usize::from(u.max(v) > 1.2);
        under += usize::from(u.min(v) < 0.8);
        larger.push(u.max(v));
    }
    larger.sort_unstable_by(f32::total_cmp);
    let means: Vec<f64> = ring
        .iter()
        .filter(|r| r.1 > 0.0)
        .map(|r| r.0 / r.1)
        .collect();
    Stretch {
        length: (means.iter().sum::<f64>() / means.len() as f64 - 1.0) as f32,
        ring_max: (means.iter().copied().fold(f64::MIN, f64::max) - 1.0) as f32,
        warp: (warp / total - 1.0) as f32,
        thread_max: hi,
        thread_min: lo,
        thread_p99: larger[(larger.len() * 99) / 100],
        over_20: over,
        under_20: under,
    }
}

/// Per packed mesh of the garment ([`Worn::meshes`]): how much longer its warp is, the mean
/// over its area of the stretch along the warp, less one (rule 6 of D82).
#[allow(clippy::cast_possible_truncation)]
pub fn warp_by_mesh(worn: &Worn, state: &State) -> Vec<f32> {
    let cloth = worn.garment.cloth();
    worn.meshes
        .iter()
        .map(|(_, _, triangles)| {
            let (mut warp, mut total) = (0.0_f64, 0.0_f64);
            for t in triangles.clone() {
                if cloth.tri_rest[t].inv_area <= 0.0 {
                    continue;
                }
                let (_, fv) = gradient(state, &cloth, t);
                let area = f64::from(worn.area[t]);
                warp += area * f64::from(fv.length());
                total += area;
            }
            (warp / total - 1.0) as f32
        })
        .collect()
}

/// The links of a garment as they are: seam pairs (mean and widest gap, mm) and cords
/// (their length over the length they are gathered to, summed).
#[derive(Clone, Copy, Debug)]
pub struct Sewn {
    pub seam_mean: f32,
    pub seam_max: f32,
    /// Length of all the cords over their rest; NaN without cords.
    pub cord: f32,
    /// Their length over what the edge measures on the paper (`rest0`).
    pub cord_of_paper: f32,
    /// The seam of the widest pair ([`Worn::link_seam`]).
    pub widest_seam: u32,
}

#[allow(clippy::cast_precision_loss)]
pub fn sewn(worn: &Worn, state: &State) -> Sewn {
    let (mut sum, mut widest, mut pairs) = (0.0_f32, 0.0_f32, 0_usize);
    let (mut cord, mut rest, mut paper) = (0.0_f32, 0.0_f32, 0.0_f32);
    let mut widest_seam = u32::MAX;
    for (k, (link, &is_cord)) in worn.garment.links.iter().zip(&worn.is_cord).enumerate() {
        let len = state.pos[link.a as usize]
            .truncate()
            .distance(state.pos[link.b as usize].truncate());
        if is_cord {
            cord += len;
            rest += link.rest1;
            paper += link.rest0;
        } else {
            sum += len;
            if len > widest {
                widest_seam = worn.link_seam[k];
            }
            widest = widest.max(len);
            pairs += 1;
        }
    }
    Sewn {
        seam_mean: sum / pairs.max(1) as f32,
        seam_max: widest,
        cord: cord / rest,
        cord_of_paper: cord / paper,
        widest_seam,
    }
}

/// Lowest vertex, mm.
pub fn lowest(state: &State) -> f32 {
    state.pos.iter().map(|p| p.y).fold(f32::MAX, f32::min)
}

/// Where the top of the garment is against where it started: how far its vertices have
/// dropped on the mean, mm, and its length over its length on the paper (the waist of a
/// skirt that slides down the hips opens).
#[allow(clippy::cast_precision_loss)]
pub fn waist(worn: &Worn, state: &State) -> (f32, f32) {
    let (mut drop, mut len, mut paper) = (0.0_f32, 0.0_f32, 0.0_f32);
    for &(a, b, rest) in &worn.top {
        let (a, b) = (a as usize, b as usize);
        drop += worn.garment.positions[a][1] - state.pos[a].y;
        len += state.pos[a].truncate().distance(state.pos[b].truncate());
        paper += rest;
    }
    (drop / worn.top.len().max(1) as f32, len / paper)
}
