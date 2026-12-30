//! What the tests of the initial pose share (M4-T04): pieces made by hand on a known
//! surface, with their flattening and the outline `mou_pattern` writes of it.

use std::ops::Range;

use glam::{DVec2, DVec3};
use mou_mesh::{FaceId, PathPoint, Topology, VertexId};
use mou_pattern::flatten::FlatPiece;
use mou_pattern::outline::{OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, RimArc, RimKind};
use mou_sim::mesh::{
    Diagonals, GRAIN_UP, MeshInput, MeshWorkspace, STEP_MM, SimMesh, mesh_piece, segments,
};
use mou_sim::place::{OFFSET_MM, PlaceInput};

/// The surface a panel is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Surface {
    /// The plane `z = 50`, seen from `+z`: the point `(u, v)` of the flattening is
    /// `(u, v, 50)`.
    Plane,
    /// A cylinder of this radius about the vertical through the origin: `u` goes round it.
    Cylinder(f64),
}

impl Surface {
    /// The point of the surface at `(u, v)` of the flattening, and its normal.
    pub fn at(self, q: DVec2) -> (DVec3, DVec3) {
        match self {
            Self::Plane => (DVec3::new(q.x, q.y, 50.0), DVec3::Z),
            Self::Cylinder(r) => {
                let (sin, cos) = (q.x / r).sin_cos();
                let out = DVec3::new(sin, 0.0, cos);
                (out * r + DVec3::Y * q.y, out)
            }
        }
    }
}

/// A dart cut into a panel from its top side.
#[derive(Debug, Clone, Copy)]
pub struct Slit {
    /// The column of the lattice it runs along, and how many rows it goes down.
    pub column: usize,
    pub rows: usize,
    /// Half the width of its mouth in the flattening, mm (closed on the surface).
    pub half_mouth: f64,
}

/// A piece on a surface: a panel `w` by `h` in `nx` by `ny` cells, its flattening the
/// rectangle itself (v up), and the outline of that flattening. Its stretches, in the order
/// of the rim: bottom (0, the hem), right (1), top (2), left (3); with a slit: bottom,
/// right, top right, the two lips (3 and 4), top left, left (6).
pub struct Panel {
    pub piece: PieceMesh,
    pub flat: FlatPiece,
    pub positions: Vec<DVec3>,
    pub normals: Vec<DVec3>,
    pub base: PatternPiece,
    pub size: DVec2,
    pub surface: Surface,
}

/// See [`Panel`]. `shake` moves the inner vertices of the lattice by up to that share of a
/// cell, each its own way: the triangles are no longer alike.
#[allow(clippy::too_many_lines)]
pub fn panel(
    size: DVec2,
    cells: (usize, usize),
    surface: Surface,
    slit: Option<Slit>,
    shake: f64,
) -> Panel {
    let (nx, ny) = cells;
    let small = |k: usize| u32::try_from(k).expect("a small panel");
    let real = |k: usize| f64::from(small(k));
    let node = |i: usize, j: usize| j * (nx + 1) + i;
    let grid = (nx + 1) * (ny + 1);
    // The vertices of the slit above its apex are two: the one of the lattice on its left
    // lip, a new one on its right lip.
    let apex_row = slit.map_or(ny, |s| ny - s.rows);
    let right_lip = |j: usize| grid + (j - apex_row - 1);
    let on_slit = |i: usize, j: usize| slit.is_some_and(|s| i == s.column && j > apex_row);
    let extra = slit.map_or(0, |s| s.rows);

    let mut uv = vec![DVec2::ZERO; grid + extra];
    for j in 0..=ny {
        for i in 0..=nx {
            let mut q = DVec2::new(real(i) / real(nx) * size.x, real(j) / real(ny) * size.y);
            if i > 0 && i < nx && j > 0 && j < ny && slit.is_none_or(|s| i != s.column) {
                // A fixed scramble of the indices: the same panel at every run.
                let turn = real((i * 7919 + j * 104_729) % 1000) / 1000.0 * std::f64::consts::TAU;
                q += DVec2::from_angle(turn)
                    * shake
                    * DVec2::new(size.x / real(nx), size.y / real(ny));
            }
            uv[node(i, j)] = q;
        }
    }
    // On the surface the slit is closed; in the flattening its lips open towards the mouth.
    let (mut positions, mut normals): (Vec<DVec3>, Vec<DVec3>) =
        uv.iter().map(|&q| surface.at(q)).unzip();
    if let Some(s) = slit {
        for j in apex_row + 1..=ny {
            let open = s.half_mouth * real(j - apex_row) / real(s.rows);
            let (left, right) = (node(s.column, j), right_lip(j));
            positions[right] = positions[left];
            normals[right] = normals[left];
            uv[right] = uv[left] + DVec2::X * open;
            uv[left] -= DVec2::X * open;
        }
    }

    // Two triangles a cell, counter-clockwise with v up; right of the slit, its right lip.
    let mut faces = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let corner = |di: usize, dj: usize| {
                let (ci, cj) = (i + di, j + dj);
                small(if on_slit(ci, cj) && di == 0 {
                    right_lip(cj)
                } else {
                    node(ci, cj)
                })
            };
            faces.push([corner(0, 0), corner(1, 0), corner(1, 1)]);
            faces.push([corner(0, 0), corner(1, 1), corner(0, 1)]);
        }
    }

    // The rim, counter-clockwise from the bottom left corner, and its stretches.
    let mut rim: Vec<u32> = Vec::new();
    let mut arcs: Vec<RimArc> = Vec::new();
    let mut stretch = |rim: &mut Vec<u32>, vertices: Vec<usize>, arc: u32, kind: RimKind| {
        let start = small(rim.len());
        rim.extend(vertices.into_iter().map(small));
        arcs.push(RimArc {
            arc,
            curve: arc,
            reversed: arcs.iter().any(|a: &RimArc| a.arc == arc),
            rim: Range {
                start,
                end: small(rim.len()),
            },
            kind,
            sharers: 0..0,
        });
    };
    let seam = RimKind::Seam { region: 9 };
    stretch(
        &mut rim,
        (0..nx).map(|i| node(i, 0)).collect(),
        0,
        RimKind::Free,
    );
    stretch(&mut rim, (0..ny).map(|j| node(nx, j)).collect(), 1, seam);
    if let Some(s) = slit {
        stretch(
            &mut rim,
            (s.column + 1..=nx).rev().map(|i| node(i, ny)).collect(),
            2,
            seam,
        );
        stretch(
            &mut rim,
            (apex_row + 1..=ny).rev().map(right_lip).collect(),
            3,
            RimKind::Dart,
        );
        stretch(
            &mut rim,
            (apex_row..ny).map(|j| node(s.column, j)).collect(),
            3,
            RimKind::Dart,
        );
        stretch(
            &mut rim,
            (1..=s.column).rev().map(|i| node(i, ny)).collect(),
            4,
            seam,
        );
    } else {
        stretch(
            &mut rim,
            (1..=nx).rev().map(|i| node(i, ny)).collect(),
            2,
            seam,
        );
    }
    stretch(
        &mut rim,
        (1..=ny).rev().map(|j| node(0, j)).collect(),
        5,
        seam,
    );

    let piece = PieceMesh {
        topo: Topology::from_triangles(small(uv.len()), &faces).expect("a panel"),
        source: (0..uv.len()).map(small).collect(),
        points: (0..uv.len())
            .map(|v| PathPoint::Vertex(VertexId(small(v))))
            .collect(),
        parent: (0..faces.len()).map(|f| FaceId(small(f))).collect(),
        rim,
        rim_arcs: arcs,
        sharers: Vec::new(),
    };
    let flat = FlatPiece {
        uv,
        ..FlatPiece::default()
    };
    let mut base = PatternPiece::new();
    outline(&piece, &flat, &mut OutlineWorkspace::new(), &mut base);
    assert!(!base.is_empty(), "the panel has an outline");
    Panel {
        piece,
        flat,
        positions,
        normals,
        base,
        size,
        surface,
    }
}

/// The panel on a cylinder with a slit, turned upside down where it lies: the slit opens on
/// its bottom side, which is the hem, in two stretches of one curve (2 and 5).
pub fn hem_with_a_dart(size: DVec2, cells: (usize, usize), radius: f64, slit: Slit) -> Panel {
    let mut panel = panel(size, cells, Surface::Cylinder(radius), Some(slit), 0.0);
    for q in &mut panel.flat.uv {
        *q = size - *q;
    }
    for (p, n) in panel.positions.iter_mut().zip(&mut panel.normals) {
        let on = DVec2::new(p.x.atan2(p.z) * radius, p.y);
        (*p, *n) = panel.surface.at(size - on);
    }
    for hem in [2, 5] {
        panel.piece.rim_arcs[hem].kind = RimKind::Free;
        panel.piece.rim_arcs[hem].curve = 2;
    }
    let ws = &mut OutlineWorkspace::new();
    outline(&panel.piece, &panel.flat, ws, &mut panel.base);
    assert!(!panel.base.is_empty(), "the panel has an outline");
    panel
}

/// A round piece on the plane: a disc of radius `radius` in `rings` rings of `sectors`
/// triangles round its centre, its rim two stretches of half a turn each, which run into
/// each other at both ends: a piece without a corner.
pub fn disc(radius: f64, rings: usize, sectors: usize) -> Panel {
    let small = |k: usize| u32::try_from(k).expect("a small disc");
    let real = |k: usize| f64::from(small(k));
    let node = |ring: usize, at: usize| 1 + (ring - 1) * sectors + at % sectors;
    let mut uv = vec![DVec2::splat(radius)];
    for ring in 1..=rings {
        for at in 0..sectors {
            let turn = std::f64::consts::TAU * real(at) / real(sectors);
            uv.push(
                DVec2::splat(radius) + DVec2::from_angle(turn) * radius * real(ring) / real(rings),
            );
        }
    }
    let mut faces = Vec::new();
    for at in 0..sectors {
        faces.push([0, small(node(1, at)), small(node(1, at + 1))]);
        for ring in 1..rings {
            let (a, b) = (node(ring, at), node(ring, at + 1));
            let (c, d) = (node(ring + 1, at), node(ring + 1, at + 1));
            faces.push([small(a), small(c), small(d)]);
            faces.push([small(a), small(d), small(b)]);
        }
    }
    let half = small(sectors / 2);
    let arc = |arc: u32, rim: Range<u32>| RimArc {
        arc,
        curve: arc,
        reversed: false,
        rim,
        kind: RimKind::Seam { region: 9 },
        sharers: 0..0,
    };
    let (positions, normals): (Vec<DVec3>, Vec<DVec3>) =
        uv.iter().map(|&q| Surface::Plane.at(q)).unzip();
    let piece = PieceMesh {
        topo: Topology::from_triangles(small(uv.len()), &faces).expect("a disc"),
        source: (0..uv.len()).map(small).collect(),
        points: (0..uv.len())
            .map(|v| PathPoint::Vertex(VertexId(small(v))))
            .collect(),
        parent: (0..faces.len()).map(|f| FaceId(small(f))).collect(),
        rim: (0..sectors).map(|at| small(node(rings, at))).collect(),
        rim_arcs: vec![arc(0, 0..half), arc(1, half..small(sectors))],
        sharers: Vec::new(),
    };
    let flat = FlatPiece {
        uv,
        ..FlatPiece::default()
    };
    let mut base = PatternPiece::new();
    outline(&piece, &flat, &mut OutlineWorkspace::new(), &mut base);
    assert!(!base.is_empty(), "the disc has an outline");
    Panel {
        piece,
        flat,
        positions,
        normals,
        base,
        size: DVec2::splat(2.0 * radius),
        surface: Surface::Plane,
    }
}

/// The outline `base` with every point moved by `to`: the same stretches, the same kinds.
/// (Not what `mou_pattern` would write of a lengthened or opened piece point for point: the
/// placement reads only the points of each stretch.)
pub fn moved(base: &PatternPiece, to: impl Fn(DVec2) -> DVec2) -> PatternPiece {
    let mut piece = base.clone();
    for p in &mut piece.points {
        *p = to(*p);
    }
    for e in 0..piece.edges.len() {
        let len = piece
            .edge_points(e)
            .windows(2)
            .map(|w| w[0].distance(w[1]))
            .sum();
        piece.edges[e].len_mm = len;
    }
    piece
}

/// The simulation mesh of `outline`, each stretch with its own count, the two lips of a dart
/// with that of the first.
pub fn meshed(outline: &PatternPiece, fold: Option<usize>) -> SimMesh {
    let mut counts: Vec<u32> = outline
        .edges
        .iter()
        .map(|e| segments(e.len_mm, STEP_MM))
        .collect();
    for e in 0..counts.len() {
        let lip = |o: usize| outline.edges[o].kind == RimKind::Dart;
        if let Some(first) =
            (0..e).find(|&o| lip(o) && lip(e) && outline.edges[o].arc == outline.edges[e].arc)
        {
            counts[e] = counts[first];
        }
    }
    let centre: Vec<_> = (0..counts.len())
        .map(|e| (Some(e) == fold).then_some(mou_pattern::outline::CentreKind::Fold))
        .collect();
    let mut mesh = SimMesh::new();
    let input = MeshInput {
        piece: outline,
        counts: &counts,
        centre: if fold.is_some() { &centre } else { &[] },
        grain: GRAIN_UP,
        step_mm: STEP_MM,
        diagonals: Diagonals::Alternate,
    };
    mesh_piece(&input, &mut MeshWorkspace::new(), &mut mesh).expect("a mesh");
    mesh
}

impl Panel {
    /// What the placement reads, for the mesh `mesh` of the outline `outline`.
    pub fn input<'a>(&'a self, mesh: &'a SimMesh, outline: &'a PatternPiece) -> PlaceInput<'a> {
        PlaceInput {
            mesh,
            outline,
            base: &self.base,
            piece: &self.piece,
            flat: &self.flat,
            positions: &self.positions,
            normals: &self.normals,
            offset_mm: OFFSET_MM,
        }
    }

    /// A point of the base outline (y down) in the flattening (v up).
    pub fn flat_of(&self, p: DVec2) -> DVec2 {
        DVec2::new(p.x, self.size.y - p.y)
    }
}
