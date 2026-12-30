//! Seams and notches (M2-T21, D36): what `seams` gives for the pieces of a
//! cut, against what the cut says and against the outlines.
//!
//! [`check`] holds for every table: every side of a piece that has a piece
//! across it is in one seam and one only, and so are the two legs of a dart
//! drawn as a V whose wedge is not a piece ([`legs_by_cut`], an oracle
//! that reads the cut), and no other is; the letters are
//! the order of (greater id, arc); the runs add up; every notch is on its
//! edge where it says, points out of the piece, has room, and its mate is
//! at the same distance from the start of the seam to within the
//! difference of the two sides; the same input gives the same table.
//!
//! Cases by hand: on a plane of 300 mm cut by lines of known lengths (two
//! pieces along a line; a dart that divides the line for one piece only;
//! three pieces at a node; darts drawn as a V, with a stem and without,
//! askew, too wide, at a corner, two on one piece, with one line through
//! three nodes; a piece on its own) and
//! on rims written point by point (an open dart, two sides that do not
//! match, a piece without outline, a twin).
//!
//! Fullness (M3-T22, D52): with no ratio, or every ratio 1, [`check`] holds
//! that the table is the same and that sewn and printed lengths are the
//! same bits. With ratios, cases by hand and at random on two rims sewn
//! along a side: a side opened by the ratio said matches, one opened by
//! another does not, the notches are at the same fraction of both, darts
//! are never gathered.
//!
//! The centre (M3-T14, D49): [`check_centre`] holds for every table of
//! pieces with edges along the centre line. Without those edges the table
//! is the one [`check`] has passed; with them, the edges said to be sewn
//! to the mirrored copy of their piece are one more seam each, with two
//! sides equal to the bit, and nothing else changes but the letters after
//! them.

// a, b, d, e, f, i, j, k, p, s, x, y are the usual names of points,
// indices and coordinates; lengths made by hand are compared exactly.
#![allow(clippy::many_single_char_names, clippy::float_cmp)]

#[path = "../../mou-mesh/tests/cut_common/mod.rs"]
mod cut_common;
mod outline_common;

use cut_common::{Rng, canon};
use glam::{DVec2, DVec3};
use mou_mesh::cut::{CutCurve, CutMesh, CutWorkspace, Overlay, cut, overlay};
use mou_mesh::shapes::{self, Shape};
use mou_mesh::{FaceId, PathPoint, SurfacePath, SurfacePoint, Topology};
use mou_pattern::allowance::{AllowanceWorkspace, Allowances, CutLine, Sewing, cut_line_with};
use mou_pattern::flatten::{FlatPiece, FlattenJob};
use mou_pattern::outline::{
    CentreKind, Contact, OutlineWorkspace, PatternPiece, fold_line, outline,
};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, RimArc, RimKind, extract};
use mou_pattern::seams::{
    GATHER_MIN_RATIO, Gather, NO_NOTCH, NOTCH_CLEARANCE_MM, NOTCH_SPACING_MM, NotchKind,
    SEAM_TOL_MM, Seam, SeamFit, SeamInput, SeamKind, SeamTable, V_DART_MOUTH_MAX, letters, seams,
};
use outline_common::inside;
use proptest::prelude::*;

/// The two sides of a seam of a plane, on what is printed, mm.
const SIDES_MM: f64 = 0.1;

// ---------------------------------------------------------------------------
// A plane cut by lines
// ---------------------------------------------------------------------------

/// Cells per side of [`plane`].
const CELLS: u32 = 30;
/// Side of [`plane`], mm.
const SIDE: f64 = 300.0;

/// A square of 300 mm in cells of 10 mm, normal +Z.
fn plane() -> Shape {
    shapes::grid(CELLS, CELLS)
}

/// The point of [`plane`] at `(x, y)` mm.
fn plane_point(topo: &Topology, x: f64, y: f64) -> PathPoint {
    let cell = f64::from(shapes::GRID_CELL_MM);
    let last = f64::from(CELLS - 1);
    let (i, j) = (
        (x / cell).floor().clamp(0.0, last),
        (y / cell).floor().clamp(0.0, last),
    );
    let (fx, fy) = (x / cell - i, y / cell - j);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let first = 2 * (j as u32 * CELLS + i as u32);
    let (face, u, v) = if fx >= fy {
        (first, fx - fy, fy)
    } else {
        (first + 1, fx, fy - fx)
    };
    #[allow(clippy::cast_possible_truncation)]
    let p = SurfacePoint::new(FaceId(face), [u as f32, v as f32]).expect("a point of the plane");
    PathPoint::from_surface_point(topo, p)
}

/// The polyline through `corners` (mm) on [`plane`], with a point wherever
/// it crosses an edge of the mesh.
fn plane_line(topo: &Topology, corners: &[(f64, f64)], closed: bool) -> SurfacePath {
    let cell = f64::from(shapes::GRID_CELL_MM);
    let mut points: Vec<PathPoint> = Vec::new();
    let legs = if closed {
        corners.len()
    } else {
        corners.len() - 1
    };
    for leg in 0..legs {
        let (p, q) = (corners[leg], corners[(leg + 1) % corners.len()]);
        // Where the leg crosses the lines x = 10 k, y = 10 k, x - y = 10 k.
        let mut stops = vec![0.0, 1.0];
        for (from, to) in [(p.0, q.0), (p.1, q.1), (p.0 - p.1, q.0 - q.1)] {
            if from == to {
                continue;
            }
            let (lo, hi) = (from.min(to), from.max(to));
            let mut k = (lo / cell).ceil();
            while k * cell <= hi {
                let t = (k * cell - from) / (to - from);
                if t > 0.0 && t < 1.0 {
                    stops.push(t);
                }
                k += 1.0;
            }
        }
        stops.sort_by(f64::total_cmp);
        for t in stops {
            let point = plane_point(topo, p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
            if points
                .last()
                .is_none_or(|last| canon(topo, last) != canon(topo, &point))
            {
                points.push(point);
            }
        }
    }
    if closed
        && points.len() > 1
        && canon(topo, &points[0]) == canon(topo, &points[points.len() - 1])
    {
        points.pop();
    }
    let path = SurfacePath { points, closed };
    assert_eq!(path.validate(topo), Ok(()), "the line of the test");
    path
}

/// A cut and, for every region that is a disk, its mesh and its outline.
struct Cloth {
    shape: Shape,
    cut: CutMesh,
    /// Per region.
    parts: Vec<Option<(PieceMesh, PatternPiece)>>,
}

impl Cloth {
    /// The plane cut along `lines`, line `i` with key `i`: the first is the
    /// oldest.
    fn new(lines: &[Vec<(f64, f64)>]) -> Self {
        let shape = plane();
        let topo = &shape.topology;
        let paths: Vec<SurfacePath> = lines
            .iter()
            .map(|line| plane_line(topo, line, false))
            .collect();
        Self::of_paths(shape, &paths)
    }

    fn of_paths(shape: Shape, paths: &[SurfacePath]) -> Self {
        let (topo, pos) = (&shape.topology, shape.positions.as_slice());
        let curves: Vec<CutCurve<'_>> = paths
            .iter()
            .zip(0..)
            .map(|(path, key)| CutCurve { key, path })
            .collect();
        let mut ws = CutWorkspace::new();
        let mut ov = Overlay::new();
        overlay(topo, &curves, &mut ws, &mut ov);
        assert!(ov.defects().is_empty(), "lines that do not cut");
        let mut mesh = CutMesh::new();
        assert_eq!(cut(topo, pos, &ov, &mut ws, &mut mesh), Ok(()));

        let mut piece_ws = PieceWorkspace::new();
        let mut job = FlattenJob::new();
        let mut outline_ws = OutlineWorkspace::new();
        let mut at: Vec<DVec3> = Vec::new();
        let parts = (0..mesh.region_count)
            .map(|region| {
                let mut piece = PieceMesh::new();
                extract(&mesh, region, &mut piece_ws, &mut piece).ok()?;
                piece.positions(topo, pos, &mut at);
                let mut printed = PatternPiece::new();
                if job.start(&piece, &at, None).is_ok() && job.advance(u32::MAX) {
                    outline(&piece, job.flat(), &mut outline_ws, &mut printed);
                }
                Some((piece, printed))
            })
            .collect();
        Self {
            shape,
            cut: mesh,
            parts,
        }
    }

    /// The region at `(x, y)` mm.
    fn region(&self, x: f64, y: f64) -> u32 {
        let PathPoint::Face(p) = plane_point(&self.shape.topology, x, y) else {
            panic!("({x}, {y}) is on an edge of the mesh");
        };
        self.cut.region_at(p).expect("a point of the plane")
    }

    /// The region at `(x, y)` mm, or a third of a millimetre beside it if
    /// that is on an edge of the mesh.
    fn region_near(&self, x: f64, y: f64) -> u32 {
        [(0.0, 0.0), (0.37, 0.11), (-0.23, 0.31), (0.19, -0.29)]
            .into_iter()
            .find_map(
                |(dx, dy)| match plane_point(&self.shape.topology, x + dx, y + dy) {
                    PathPoint::Face(p) => self.cut.region_at(p),
                    _ => None,
                },
            )
            .expect("a point of the plane inside a face")
    }

    /// The pieces `(id, region)` as the input of `seams`.
    fn inputs(&self, chosen: &[(u32, u32)]) -> Vec<SeamInput<'_>> {
        chosen
            .iter()
            .map(|&(id, region)| {
                let (mesh, outline) = self.parts[region as usize]
                    .as_ref()
                    .expect("a region that is a disk");
                SeamInput {
                    id,
                    region,
                    mesh,
                    outline,
                    base: outline,
                    centre: &[],
                    fullness: &[],
                }
            })
            .collect()
    }

    /// The table of the pieces `(id, region)`, checked.
    fn table(&self, chosen: &[(u32, u32)]) -> SeamTable {
        let inputs = self.inputs(chosen);
        let mut table = SeamTable::new();
        seams(&inputs, &mut table);
        check(&inputs, &table, Some(&self.cut));
        table
    }
}

// ---------------------------------------------------------------------------
// What holds for every table
// ---------------------------------------------------------------------------

/// The point at `s` mm along the polyline `line`.
fn along(line: &[DVec2], s: f64) -> DVec2 {
    let mut cum = 0.0;
    for w in line.windows(2) {
        let step = w[0].distance(w[1]);
        if s <= cum + step {
            return w[0].lerp(w[1], ((s - cum) / step.max(1e-300)).clamp(0.0, 1.0));
        }
        cum += step;
    }
    *line.last().expect("an edge has points")
}

/// The seams of `table` by arc: `(arc, label)`.
fn by_arc(table: &SeamTable) -> Vec<(u32, u32)> {
    let mut all: Vec<(u32, u32)> = table.seams.iter().map(|s| (s.arc, s.label)).collect();
    all.sort_unstable();
    all
}

/// The darts drawn as a V of the pieces, read from the cut and not from
/// the kinds of the rims: `(piece, first leg, last leg)` for every piece
/// that counts and every region that is not a piece, when exactly two arcs
/// of the cut have the piece on one side and that region on the other, the
/// rim of the piece goes from one to the other over nothing but arcs with
/// the piece on both sides, the arcs of the rim on either side of the two
/// are stretches of one line walked the same way, and on paper the two
/// are a notch into the piece whose mouth is no wider than the legs are
/// long, on the outline before the hems.
fn legs_by_cut(pieces: &[SeamInput<'_>], cut: &CutMesh) -> Vec<(usize, usize, usize)> {
    let mut found = Vec::new();
    for (p, piece) in pieces.iter().enumerate() {
        if pieces[..p].iter().any(|o| o.region == piece.region) {
            continue;
        }
        let rim = &piece.mesh.rim_arcs;
        let count = rim.len();
        // Of an edge of the plane: nothing on either side.
        let sides = |e: usize| {
            cut.arcs
                .get(rim[e].arc as usize)
                .map_or([u32::MAX; 2], |arc| arc.sides)
        };
        for wedge in 0..cut.region_count {
            if pieces.iter().any(|o| o.region == wedge) {
                continue;
            }
            let legs: Vec<usize> = (0..count)
                .filter(|&e| {
                    let s = sides(e);
                    s == [piece.region, wedge] || s == [wedge, piece.region]
                })
                .collect();
            let &[a, b] = legs.as_slice() else { continue };
            // From which of the two the rim reaches the other over the lips
            // of the piece alone.
            let reaches = |from: usize, to: usize| {
                let mut e = (from + 1) % count;
                while e != to && sides(e) == [piece.region; 2] {
                    e = (e + 1) % count;
                }
                e == to
            };
            let (first, last) = match (reaches(a, b), reaches(b, a)) {
                (true, false) => (a, b),
                (false, true) => (b, a),
                _ => continue,
            };
            let (before, after) = ((first + count - 1) % count, (last + 1) % count);
            let one_line = piece.mesh.arc_curves(before).any(|c| {
                piece
                    .mesh
                    .arc_curves(after)
                    .any(|d| d.curve == c.curve && d.reversed == c.reversed)
            });
            if !one_line {
                continue;
            }
            // On the outline before the hems.
            let outline = piece.base;
            // A notch into the piece: walking the first leg, the end of the
            // second is on the right as seen on the table (y is down).
            let narrow = outline.edges.len() != count || {
                let (a, x) = (
                    outline.edge_points(first)[0],
                    *outline.edge_points(first).last().expect("an edge"),
                );
                let b = *outline.edge_points(last).last().expect("an edge");
                let reach = f64::midpoint(outline.edges[first].len_mm, outline.edges[last].len_mm);
                (x - a).perp_dot(b - a) > 0.0 && a.distance(b) <= V_DART_MOUTH_MAX * reach
            };
            if narrow {
                found.push((p, first, last));
            }
        }
    }
    found
}

/// Checks `table` against the pieces it was made from; with the cut, also
/// that the seams are those the cut says. See the top of the file.
#[allow(clippy::too_many_lines)]
fn check(pieces: &[SeamInput<'_>], table: &SeamTable, cut: Option<&CutMesh>) {
    // The same bytes again, into a table that held something else and into
    // a new one.
    let mut again = table.clone();
    seams(&pieces[..pieces.len().min(1)], &mut again);
    seams(pieces, &mut again);
    let mut fresh = SeamTable::new();
    seams(pieces, &mut fresh);
    // No ratio given, and every ratio 1: the same table (M3-T22), in which
    // sewn and printed lengths are the same bits and nothing is gathered.
    if pieces.iter().all(|piece| piece.fullness.is_empty()) {
        let most = pieces.iter().map(|piece| piece.mesh.rim_arcs.len()).max();
        let ones = vec![1.0; most.unwrap_or(0)];
        let said: Vec<SeamInput<'_>> = pieces
            .iter()
            .map(|piece| SeamInput {
                fullness: &ones[..piece.mesh.rim_arcs.len()],
                ..*piece
            })
            .collect();
        let mut neutral = SeamTable::new();
        seams(&said, &mut neutral);
        // As text: a length that is not measured is NaN in both.
        assert_eq!(
            format!("{neutral:?}"),
            format!("{fresh:?}"),
            "ratios of 1 change the table"
        );
        let bits = |v: [f64; 2]| v.map(f64::to_bits);
        for seam in &table.seams {
            assert_eq!(seam.fullness, [1.0; 2]);
            assert_eq!(bits(seam.sewn_mm()), bits(seam.len_mm));
            assert_eq!(seam.gather(), None);
        }
        for run in &table.runs {
            assert_eq!(bits(run.sewn_mm), bits(run.len_mm));
        }
    }
    let same = |a: &SeamTable, b: &SeamTable| {
        let bits = |t: &SeamTable| -> Vec<u64> {
            t.seams
                .iter()
                .flat_map(|s| {
                    let [a, b] = s.len_mm.map(f64::to_bits);
                    let [c, d] = s.fullness.map(f64::to_bits);
                    [a, b, c, d]
                })
                .chain(t.notches.iter().flat_map(|n| {
                    [n.s_mm, n.from_start_mm, n.at.x, n.at.y, n.dir.x, n.dir.y].map(f64::to_bits)
                }))
                .chain(t.runs.iter().flat_map(|r| {
                    let [a, b] = r.len_mm.map(f64::to_bits);
                    let [c, d] = r.sewn_mm.map(f64::to_bits);
                    [a, b, c, d]
                }))
                .collect()
        };
        let plain = |t: &SeamTable| -> Vec<[u32; 8]> {
            t.seams
                .iter()
                .map(|s| {
                    [
                        s.arc,
                        s.curve,
                        s.sides[0].piece,
                        s.sides[0].edge,
                        s.sides[1].piece,
                        s.sides[1].edge,
                        s.label,
                        s.run,
                    ]
                })
                .chain(
                    t.notches
                        .iter()
                        .map(|n| [n.seam, n.piece, n.edge, n.mate, n.kind as u32, 0, 0, 0]),
                )
                .collect()
        };
        bits(a) == bits(b) && plain(a) == plain(b) && a.runs.len() == b.runs.len()
    };
    assert!(same(table, &again), "not the same from a used table");
    assert!(same(table, &fresh), "not the same from a new table");

    // A piece given twice counts the first time.
    let counts = |p: usize| !pieces[..p].iter().any(|o| o.region == pieces[p].region);

    // Letters: the index, in the order of (greater id, arc); the two
    // seams along the halves of one arc, in the order of the line.
    let key = |seam: &Seam| {
        let ids = seam.sides.map(|side| pieces[side.piece as usize].id);
        (ids[0].max(ids[1]), seam.arc)
    };
    // The vertex of the cut at the start or at the end of side 0 of a
    // seam, which runs with the line.
    let node = |seam: &Seam, end: bool| {
        let mesh = pieces[seam.sides[0].piece as usize].mesh;
        let arc = &mesh.rim_arcs[seam.sides[0].edge as usize];
        let k = if end { arc.rim.end } else { arc.rim.start } as usize;
        mesh.source[mesh.rim[k % mesh.rim.len()] as usize]
    };
    for (i, seam) in table.seams.iter().enumerate() {
        assert_eq!(seam.label as usize, i);
        if i > 0 {
            let before = &table.seams[i - 1];
            let halves = key(before) == key(seam)
                && before.kind == SeamKind::Join
                && seam.kind == SeamKind::Join
                && node(before, true) == node(seam, false);
            assert!(key(before) < key(seam) || halves, "seam {i} out of order");
        }
        assert!(!seam.sides[0].reversed && seam.sides[1].reversed);
        let rim_arc = |side: usize| {
            let side = seam.sides[side];
            &pieces[side.piece as usize].mesh.rim_arcs[side.edge as usize]
        };
        // The legs of a V: two stretches of the rim of one piece towards
        // one other region (two arcs, or the two halves of one).
        let legs = seam.sides[0].piece == seam.sides[1].piece
            && matches!(rim_arc(0).kind, RimKind::Seam { .. });
        if legs {
            assert_eq!(seam.kind, SeamKind::Dart);
            assert_eq!(seam.sides[0].piece, seam.sides[1].piece);
            assert_eq!((rim_arc(0).arc, rim_arc(0).curve), (seam.arc, seam.curve));
            assert!(matches!(rim_arc(0).kind, RimKind::Seam { .. }));
            assert_eq!(rim_arc(0).kind, rim_arc(1).kind);
        }
        for (side, len) in seam.sides.iter().zip(seam.len_mm) {
            let piece = &pieces[side.piece as usize];
            let arc = &piece.mesh.rim_arcs[side.edge as usize];
            if !legs {
                assert_eq!((arc.arc, arc.reversed), (seam.arc, side.reversed));
                assert_eq!(arc.curve, seam.curve);
            }
            assert_eq!(
                table.seam_of(side.piece as usize, side.edge as usize),
                Some(seam.label)
            );
            assert_eq!(
                table.label_of(side.piece as usize, side.edge as usize),
                Some(seam.label)
            );
            match piece.outline.edges.get(side.edge as usize) {
                Some(edge) => assert_eq!(len.to_bits(), edge.len_mm.to_bits()),
                None => assert!(len.is_nan()),
            }
        }
        // A dart is of one piece: its lips, which meet along the rim with
        // nothing but lips between them, or the legs of a V. Two lips that
        // do not meet are a piece sewn to itself: a seam.
        let same_piece = seam.sides[0].piece == seam.sides[1].piece;
        let rim = &pieces[seam.sides[0].piece as usize].mesh.rim_arcs;
        let lips_only = |from: u32, to: u32| {
            let count = rim.len();
            let mut at = (from as usize + 1) % count;
            while at != to as usize && rim[at].kind == RimKind::Dart {
                at = (at + 1) % count;
            }
            at == to as usize
        };
        let [a, b] = seam.sides.map(|side| side.edge);
        let meet = same_piece && (lips_only(a, b) || lips_only(b, a));
        assert_eq!(seam.kind == SeamKind::Dart, legs || meet);
        // What is read of the ratios: 1 or more, and 1 on a dart; the
        // gathered side is the one opened more.
        assert!(seam.fullness.iter().all(|&ratio| ratio >= 1.0));
        assert!(seam.kind == SeamKind::Join || seam.fullness == [1.0; 2]);
        let sewn = seam.sewn_mm();
        let want = [0, 1].map(|k| seam.len_mm[k] / seam.fullness[k]);
        assert_eq!(sewn.map(f64::to_bits), want.map(f64::to_bits));
        assert_eq!(seam.diff_mm().to_bits(), (sewn[1] - sewn[0]).to_bits());
        match seam.gather() {
            Some(gather) => {
                let (side, other) = (gather.side, 1 - gather.side);
                assert!(seam.fullness[side] > seam.fullness[other]);
                assert_eq!(gather.from_mm, seam.len_mm[side]);
                assert_eq!(gather.to_mm, seam.len_mm[other]);
                assert_eq!(gather.ratio, seam.fullness[side] / seam.fullness[other]);
                assert_eq!(gather.is_ease(), gather.ratio < GATHER_MIN_RATIO);
            }
            None => {
                assert!(seam.fullness[0] == seam.fullness[1] || seam.fit() == SeamFit::Unmeasured);
            }
        }
        assert_eq!(seam.fit(), seam.fit_within(SEAM_TOL_MM));
        match seam.fit() {
            SeamFit::Matched => assert!(seam.diff_mm().abs() <= SEAM_TOL_MM),
            SeamFit::Off { mm } => {
                assert!(mm.abs() > SEAM_TOL_MM);
                assert_eq!(mm, seam.diff_mm());
            }
            SeamFit::Unmeasured => assert!(seam.diff_mm().is_nan()),
        }
    }

    // The legs of the V darts are those the cut gives, and they are listed.
    let legs = cut.map(|cut| legs_by_cut(pieces, cut));
    let is_leg = |p: usize, e: usize| {
        legs.as_ref()
            .is_some_and(|legs| legs.iter().any(|&(q, a, b)| q == p && (e == a || e == b)))
    };
    for p in 0..=pieces.len() {
        let listed: Vec<[u32; 2]> = table.legs_of(p).collect();
        let sewn: Vec<[u32; 2]> = table
            .seams
            .iter()
            .filter(|seam| {
                let [a, b] = seam.sides;
                a.piece as usize == p
                    && b.piece as usize == p
                    && p < pieces.len()
                    && matches!(
                        pieces[p].mesh.rim_arcs[a.edge as usize].kind,
                        RimKind::Seam { .. }
                    )
            })
            .map(|seam| seam.sides.map(|side| side.edge))
            .collect();
        assert_eq!(listed, sewn, "the legs of piece {p}");
        if let Some(legs) = &legs {
            let mut want: Vec<[u32; 2]> = legs
                .iter()
                .filter(|leg| leg.0 == p)
                .map(|&(_, a, b)| [a, b].map(|e| u32::try_from(e).expect("small")))
                .collect();
            let mut got = listed.clone();
            want.sort_unstable();
            got.sort_unstable();
            assert_eq!(got, want, "the V darts of piece {p}");
        }
    }

    // Every side of every piece: in one seam if there is a piece across or
    // it is a leg of a V, in none otherwise.
    for (p, piece) in pieces.iter().enumerate() {
        for (e, arc) in piece.mesh.rim_arcs.iter().enumerate() {
            let times = table
                .seams
                .iter()
                .flat_map(|seam| seam.sides)
                .filter(|side| (side.piece as usize, side.edge as usize) == (p, e))
                .count();
            assert_eq!(times, usize::from(table.seam_of(p, e).is_some()));
            let Some(cut) = cut else { continue };
            let sewn = counts(p)
                && match arc.kind {
                    RimKind::Dart => true,
                    RimKind::Free => false,
                    RimKind::Seam { region } => {
                        assert_eq!(cut.arcs[arc.arc as usize].sides[1 - arc.side()], region);
                        (0..pieces.len()).any(|q| counts(q) && pieces[q].region == region)
                            || is_leg(p, e)
                    }
                };
            assert_eq!(times, usize::from(sewn), "piece {p} edge {e}");
        }
        assert_eq!(table.seam_of(p, piece.mesh.rim_arcs.len()), None);
    }
    assert_eq!(table.seam_of(pieces.len(), 0), None);

    // Runs: every seam in one, in order, with the sums.
    let mut next = 0;
    for (r, run) in table.runs.iter().enumerate() {
        assert_eq!(run.seams.start, next);
        assert!(run.seams.end > run.seams.start);
        next = run.seams.end;
        let (mut sum, mut sewn) = ([0.0, 0.0], [0.0, 0.0]);
        let first = table.seams[run.seams.start as usize];
        for seam in &table.seams[run.seams.start as usize..run.seams.end as usize] {
            assert_eq!(seam.run as usize, r);
            assert_eq!(seam.curve, run.curve);
            assert_eq!(seam.sides.map(|s| s.piece), first.sides.map(|s| s.piece));
            assert!(run.seams.len() == 1 || seam.kind == SeamKind::Join);
            sum[0] += seam.len_mm[0];
            sum[1] += seam.len_mm[1];
            sewn[0] += seam.sewn_mm()[0];
            sewn[1] += seam.sewn_mm()[1];
        }
        for (sum, len) in sum.iter().zip(run.len_mm) {
            assert!((sum - len).abs() < 1e-9 || (sum.is_nan() && len.is_nan()));
        }
        for (sum, len) in sewn.iter().zip(run.sewn_mm) {
            assert!((sum - len).abs() < 1e-9 || (sum.is_nan() && len.is_nan()));
        }
        let apart = run.sewn_mm[1] - run.sewn_mm[0];
        assert_eq!(run.diff_mm().to_bits(), apart.to_bits());
    }
    assert_eq!(next as usize, table.seams.len());

    // Notches.
    let mut listed = 0;
    for p in 0..pieces.len() {
        let of = table.notches_of(p);
        assert!(of.iter().all(|n| n.piece as usize == p));
        assert!(
            of.windows(2)
                .all(|w| (w[0].edge, w[0].s_mm) < (w[1].edge, w[1].s_mm))
        );
        listed += of.len();
    }
    assert_eq!(listed, table.notches.len());
    assert_eq!(table.notches_of(pieces.len()).len(), 0);
    for (i, notch) in table.notches.iter().enumerate() {
        let seam = &table.seams[notch.seam as usize];
        let side = seam
            .sides
            .iter()
            .position(|s| (s.piece, s.edge) == (notch.piece, notch.edge))
            .expect("a notch is on a side of its seam");
        let piece = pieces[notch.piece as usize].outline;
        let edge = &piece.edges[notch.edge as usize];
        let line = piece.edge_points(notch.edge as usize);
        let len = seam.len_mm[side];
        // Where it says, measured from either end.
        assert!((0.0..=len).contains(&notch.s_mm));
        assert!(along(line, notch.s_mm).distance(notch.at) < 1e-9);
        let from_start = if seam.sides[side].reversed {
            len - notch.s_mm
        } else {
            notch.s_mm
        };
        assert!((from_start - notch.from_start_mm).abs() < 1e-9);
        // Across the edge, away from the piece.
        assert!((notch.dir.length() - 1.0).abs() < 1e-12);
        if piece.contact == Contact::None {
            assert!(!inside(&piece.points, notch.at + 0.01 * notch.dir));
            assert!(inside(&piece.points, notch.at - 0.01 * notch.dir));
        }
        // Not near a welded point.
        let mut cum = 0.0;
        for (k, q) in (edge.line.start..edge.line.end).enumerate() {
            if k > 0 {
                cum += line[k - 1].distance(line[k]);
            }
            let q = if q as usize + 1 == piece.points.len() {
                0
            } else {
                q
            };
            let welded = piece.welds.iter().any(|w| w.contains(&q));
            assert!(
                !welded || (cum - notch.s_mm).abs() >= NOTCH_CLEARANCE_MM,
                "notch {i} is {} mm from a weld",
                (cum - notch.s_mm).abs()
            );
        }
        match notch.kind {
            NotchKind::Along => {
                assert!(notch.s_mm >= NOTCH_CLEARANCE_MM - 1e-9);
                assert!(len - notch.s_mm >= NOTCH_CLEARANCE_MM - 1e-9);
                // A centre sewn to the mirrored copy has its notches once (M3-T14).
                assert!(seam.sides[1].twin || notch.mate != NO_NOTCH);
            }
            NotchKind::Split => {
                assert!(notch.s_mm == 0.0 || notch.s_mm == len);
            }
        }
        if notch.mate != NO_NOTCH {
            let mate = &table.notches[notch.mate as usize];
            assert_eq!(mate.mate as usize, i, "the mate of the mate");
            assert_eq!(mate.kind, notch.kind);
            assert_ne!((mate.piece, mate.edge), (notch.piece, notch.edge));
            if notch.kind == NotchKind::Along {
                assert_eq!(mate.seam, notch.seam);
                // The same distance from the common end as it is sewn, to
                // within the difference between the two sides.
                let apart = (mate.from_start_mm / seam.fullness[1 - side]
                    - notch.from_start_mm / seam.fullness[side])
                    .abs();
                assert!(apart <= seam.diff_mm().abs() + 1e-9, "{apart} mm apart");
                // The same fraction of both.
                let other = seam.len_mm[1 - side];
                assert!((mate.from_start_mm / other - notch.from_start_mm / len).abs() < 1e-12);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Cases on the plane
// ---------------------------------------------------------------------------

/// The x of the line that divides the plane in the cases.
const MID: f64 = 143.7;

/// The notches of piece `p` as `(edge, distance from the start, kind)`.
fn notches(table: &SeamTable, p: usize) -> Vec<(u32, f64, NotchKind)> {
    table
        .notches_of(p)
        .iter()
        .map(|n| (n.edge, n.from_start_mm, n.kind))
        .collect()
}

#[test]
fn two_pieces_along_a_line_are_one_seam_with_a_notch_every_100_mm() {
    let cloth = Cloth::new(&[vec![(MID, 0.0), (MID, SIDE)]]);
    assert_eq!(cloth.cut.region_count, 2);
    let (left, right) = (cloth.region(50.3, 150.6), cloth.region(250.3, 150.6));

    let table = cloth.table(&[(5, left), (9, right)]);
    assert_eq!(table.seams.len(), 1);
    let seam = table.seams[0];
    assert_eq!(seam.kind, SeamKind::Join);
    assert_eq!((seam.label, seam.curve), (0, 0));
    assert_eq!(letters(seam.label).as_str(), "A");
    // The line runs towards +y: the piece on its left is the left one.
    assert_eq!(seam.sides.map(|s| s.piece), [0, 1]);
    for len in seam.len_mm {
        assert!((len - SIDE).abs() < SIDES_MM, "{len}");
    }
    assert!(seam.diff_mm().abs() < SIDES_MM);
    assert_eq!(seam.fit(), SeamFit::Matched);
    assert_eq!(table.worst().map(|w| w.0), Some(0));
    assert_eq!(table.runs.len(), 1);

    // At 100 and 200 mm from the start on both pieces, and nothing at the
    // ends; each on top of the other.
    assert_eq!(table.notches.len(), 4);
    for p in 0..2 {
        let of = table.notches_of(p);
        assert_eq!(of.len(), 2);
        let mut from_start: Vec<f64> = of.iter().map(|n| n.from_start_mm).collect();
        from_start.sort_by(f64::total_cmp);
        for (got, want) in from_start
            .iter()
            .zip([NOTCH_SPACING_MM, 2.0 * NOTCH_SPACING_MM])
        {
            assert!((got - want).abs() < SIDES_MM, "{got}");
        }
        for notch in of {
            assert_eq!(notch.kind, NotchKind::Along);
            let mate = table.notches[notch.mate as usize];
            assert_eq!(mate.piece as usize, 1 - p);
            assert!((mate.from_start_mm - notch.from_start_mm).abs() < SIDES_MM);
        }
    }
    // The rest of the two rims is free: no letter.
    let inputs = cloth.inputs(&[(5, left), (9, right)]);
    for (p, piece) in inputs.iter().enumerate() {
        let sewn = (0..piece.mesh.rim_arcs.len())
            .filter(|&e| table.label_of(p, e).is_some())
            .count();
        assert_eq!(sewn, 1);
        assert!(piece.mesh.rim_arcs.len() > 1);
    }

    // One piece alone: the line is its free edge.
    let alone = cloth.table(&[(5, left)]);
    assert!(alone.seams.is_empty() && alone.notches.is_empty() && alone.runs.is_empty());
    assert_eq!(alone.worst(), None);
}

#[test]
fn a_dart_from_one_side_divides_the_seam_and_the_other_side_gets_a_notch() {
    let fork = 150.3;
    let cloth = Cloth::new(&[
        vec![(MID, 0.0), (MID, fork), (MID, SIDE)],
        vec![(MID, fork), (100.2, fork)],
    ]);
    assert_eq!(cloth.cut.region_count, 2);
    let (left, right) = (cloth.region(50.3, 50.6), cloth.region(250.3, 150.6));
    let table = cloth.table(&[(1, left), (2, right)]);

    // The dart is of the first piece alone: A. Then the side, in the two
    // stretches the dart divides it in, along the line: B, C.
    let kinds: Vec<SeamKind> = table.seams.iter().map(|s| s.kind).collect();
    assert_eq!(kinds, [SeamKind::Dart, SeamKind::Join, SeamKind::Join]);
    assert_eq!(table.seams[0].sides.map(|s| s.piece), [0, 0]);
    let (lower, upper) = (table.seams[1], table.seams[2]);
    assert!(lower.arc < upper.arc);
    for (seam, want) in [(lower, fork), (upper, SIDE - fork)] {
        assert_eq!(seam.sides.map(|s| s.piece), [0, 1]);
        for len in seam.len_mm {
            assert!((len - want).abs() < SIDES_MM, "{len} for {want}");
        }
    }
    // One run for the side: it adds up to the whole line on both pieces.
    assert_eq!(table.runs.len(), 2);
    let run = &table.runs[1];
    assert_eq!(run.seams, 1..3);
    assert_eq!((lower.run, upper.run), (1, 1));
    for len in run.len_mm {
        assert!((len - SIDE).abs() < SIDES_MM, "{len}");
    }
    assert_eq!(run.fit(), SeamFit::Matched);
    assert!(run.diff_mm().abs() < SIDES_MM);

    // The piece with the dart: a notch at 100 mm of each stretch, none at
    // the mouth of the dart, which is a corner.
    let with_dart = notches(&table, 0);
    assert_eq!(with_dart.len(), 2, "{with_dart:?}");
    assert!(with_dart.iter().all(|n| n.2 == NotchKind::Along));
    // The other: the same two, and one where the dart arrives across the
    // line, at the start of the upper stretch.
    let plain = notches(&table, 1);
    assert_eq!(plain.len(), 3, "{plain:?}");
    let split: Vec<_> = table
        .notches_of(1)
        .iter()
        .filter(|n| n.kind == NotchKind::Split)
        .collect();
    assert_eq!(split.len(), 1);
    // Its rim runs against the line, down from the upper stretch into the
    // lower one: the notch is at the first point of the lower stretch,
    // which is the end of that seam.
    let notch = split[0];
    assert_eq!(notch.seam, lower.label);
    assert_eq!(notch.edge, lower.sides[1].edge);
    assert_eq!(notch.s_mm, 0.0);
    assert_eq!(notch.from_start_mm, lower.len_mm[1]);
    assert_eq!(notch.mate, NO_NOTCH);
    let inputs = cloth.inputs(&[(1, left), (2, right)]);
    assert_eq!(
        notch.at,
        inputs[1].outline.edge_points(notch.edge as usize)[0]
    );
    // It points away from the piece, across the line.
    assert!(!inside(
        &inputs[1].outline.points,
        notch.at + 0.01 * notch.dir
    ));
}

#[test]
fn three_pieces_at_a_node_are_three_seams_and_letters_stay_when_one_is_added() {
    let fork = 150.3;
    let cloth = Cloth::new(&[
        vec![(MID, 0.0), (MID, fork), (MID, SIDE)],
        vec![(0.0, fork), (MID, fork)],
    ]);
    assert_eq!(cloth.cut.region_count, 3);
    let below = cloth.region(50.3, 50.6);
    let above = cloth.region(50.3, 250.6);
    let right = cloth.region(250.3, 150.6);

    let two = cloth.table(&[(1, right), (2, below)]);
    assert_eq!(two.seams.len(), 1);
    // The piece sewn for half of the line has a notch where the seam ends.
    let ends: Vec<_> = two
        .notches
        .iter()
        .filter(|n| n.kind == NotchKind::Split)
        .collect();
    assert_eq!(ends.len(), 1);
    assert_eq!((ends[0].piece, ends[0].seam), (0, 0));

    let three = cloth.table(&[(1, right), (2, below), (3, above)]);
    assert_eq!(three.seams.len(), 3);
    assert!(three.seams.iter().all(|s| s.kind == SeamKind::Join));
    // The seam that was there keeps its letter; the new piece brings the
    // other two, in the order of their lines.
    assert_eq!(three.seams[0].arc, two.seams[0].arc);
    assert_eq!(three.seams[1].curve, 0);
    assert_eq!(three.seams[2].curve, 1);
    assert_eq!(three.seams[2].sides.map(|s| s.piece), [2, 1]);
    // The two stretches of the first line are sewn to two different
    // pieces: two runs, and a notch between them on the piece that has
    // both.
    assert_eq!(three.runs.len(), 3);
    let split: Vec<_> = three
        .notches
        .iter()
        .filter(|n| n.kind == NotchKind::Split)
        .collect();
    assert_eq!(split.len(), 1);
    assert_eq!(split[0].piece, 0);

    // The same letters whatever the order of the pieces.
    let shuffled = cloth.table(&[(3, above), (1, right), (2, below)]);
    assert_eq!(by_arc(&shuffled), by_arc(&three));
}

// ---------------------------------------------------------------------------
// Darts drawn as a V
// ---------------------------------------------------------------------------

/// The height of the waist the darts of the cases open on.
const WAIST: f64 = 62.3;

/// A dart drawn as a V: where its two legs reach the waist, its apex, and
/// where the two legs part if they leave the apex together.
#[derive(Debug, Clone, Copy)]
struct Vee {
    feet: [f64; 2],
    apex: (f64, f64),
    parting: Option<(f64, f64)>,
    /// Whether each leg is drawn from its foot to the apex.
    upwards: [bool; 2],
}

impl Vee {
    fn plain(feet: [f64; 2], apex: (f64, f64)) -> Self {
        Self {
            feet,
            apex,
            parting: None,
            upwards: [false; 2],
        }
    }

    /// The two lines of the legs. Each is laid from the apex and then
    /// turned, if it is drawn upwards: a stem has the same points in both
    /// lines, as the lines of the engine have (`retrace`).
    fn legs(&self, topo: &Topology) -> [SurfacePath; 2] {
        [0, 1].map(|k| {
            let mut line = vec![self.apex];
            line.extend(self.parting);
            line.push((self.feet[k], WAIST));
            let mut path = plane_line(topo, &line, false);
            if self.upwards[k] {
                path.points.reverse();
            }
            path
        })
    }

    /// Length of each leg from where the two part, mm.
    fn leg_mm(&self) -> [f64; 2] {
        let top = self.parting.unwrap_or(self.apex);
        self.feet.map(|x| f64::hypot(top.0 - x, top.1 - WAIST))
    }

    /// A point inside the wedge.
    fn inside(&self) -> (f64, f64) {
        let top = self.parting.unwrap_or(self.apex);
        (
            (self.feet[0] + self.feet[1] + top.0) / 3.0 + 0.013,
            (2.0 * WAIST + top.1) / 3.0 + 0.007,
        )
    }
}

/// The plane cut by a waist from side to side, with a node at every foot,
/// and by the legs of `darts`: the waist is line 0, the legs come after,
/// dart after dart.
fn waist_with(darts: &[Vee]) -> Cloth {
    let shape = plane();
    let mut feet: Vec<f64> = darts.iter().flat_map(|d| d.feet).collect();
    feet.sort_by(f64::total_cmp);
    let mut waist = vec![(0.0, WAIST)];
    waist.extend(feet.into_iter().map(|x| (x, WAIST)));
    waist.push((SIDE, WAIST));
    let mut lines = vec![plane_line(&shape.topology, &waist, false)];
    for dart in darts {
        lines.extend(dart.legs(&shape.topology));
    }
    Cloth::of_paths(shape, &lines)
}

/// The seam of the legs of the only V dart of piece `p`, and their edges.
fn legs_seam(table: &SeamTable, p: usize) -> Seam {
    let legs: Vec<[u32; 2]> = table.legs_of(p).collect();
    assert_eq!(legs.len(), 1, "one V dart");
    let seam = table.seams[table.seam_of(p, legs[0][0] as usize).expect("sewn") as usize];
    assert_eq!(seam.sides.map(|s| s.edge), legs[0]);
    assert_eq!(seam.kind, SeamKind::Dart);
    seam
}

#[test]
fn a_dart_drawn_as_a_v_is_sewn_along_its_stem_and_leg_to_leg() {
    let dart = Vee {
        parting: Some((141.4, 122.2)),
        ..Vee::plain([118.4, 164.7], (141.1, 163.4))
    };
    let cloth = waist_with(&[dart]);
    assert_eq!(cloth.cut.region_count, 3);
    let above = cloth.region(42.3, 201.7);
    let (x, y) = dart.inside();
    let wedge = cloth.region(x, y);

    // The piece alone: the stem is a dart, of the older of the two lines;
    // the legs border the wedge, which is not a piece, and are sewn to
    // each other: a second dart, with the next letter.
    let table = cloth.table(&[(1, above)]);
    assert_eq!(table.seams.len(), 2);
    let stem = table.seams[0];
    assert_eq!((stem.kind, stem.curve), (SeamKind::Dart, 1));
    let stem_mm = f64::hypot(141.1 - 141.4, 163.4 - 122.2);
    for len in stem.len_mm {
        assert!((len - stem_mm).abs() < SIDES_MM, "{len}");
    }
    assert_eq!(table.legs_of(0).count(), 1);
    let legs = legs_seam(&table, 0);
    assert_eq!((legs.label, letters(legs.label).as_str()), (1, "B"));
    // The outline comes along the waist to the first foot: the leg of the
    // older line, which is the one the seam is named after.
    assert_eq!(legs.curve, 1);
    for (len, want) in legs.len_mm.into_iter().zip(dart.leg_mm()) {
        assert!((len - want).abs() < SIDES_MM, "{len} for {want}");
    }
    assert_eq!(legs.fit(), SeamFit::Matched);
    assert_eq!(table.runs.len(), 2);
    // Short legs: one pair of notches at half their length, each the mate
    // of the other, both measured from the mouth.
    let on_legs: Vec<_> = table
        .notches
        .iter()
        .filter(|n| n.seam == legs.label)
        .collect();
    assert_eq!(on_legs.len(), 2);
    for (notch, len) in on_legs.iter().zip(legs.len_mm) {
        assert_eq!(notch.kind, NotchKind::Along);
        assert!((notch.from_start_mm - 0.5 * len).abs() < 1e-9);
        // At the same height on both legs: the mouth is level.
        assert!((notch.at.y - on_legs[0].at.y).abs() < 0.2);
    }
    assert_eq!(
        table.notches[on_legs[0].mate as usize].edge,
        on_legs[1].edge
    );

    // With the wedge as a piece the legs are seams with it, as they were.
    let both = cloth.table(&[(1, above), (2, wedge)]);
    let kinds: Vec<SeamKind> = both.seams.iter().map(|s| s.kind).collect();
    assert_eq!(kinds, [SeamKind::Dart, SeamKind::Join, SeamKind::Join]);
    assert_eq!(both.seams[0].arc, stem.arc);
    assert_eq!(both.legs_of(0).count() + both.legs_of(1).count(), 0);

    // The wedge alone is a triangle standing on the waist, its two other
    // sides towards a region that is not a piece: the same arcs as a
    // notch, and no dart.
    let alone = cloth.table(&[(2, wedge)]);
    assert_eq!(alone.seams.len(), 0);
    // The same piece twice counts once.
    let twins = cloth.table(&[(1, above), (5, above)]);
    assert_eq!(by_arc(&twins), by_arc(&table));
}

#[test]
fn a_v_without_a_stem_is_one_seam_whichever_way_its_legs_are_drawn() {
    let mut lengths = Vec::new();
    for upwards in [[false; 2], [true; 2], [true, false], [false, true]] {
        let dart = Vee {
            upwards,
            ..Vee::plain([118.4, 164.7], (141.1, 163.4))
        };
        let cloth = waist_with(&[dart]);
        assert_eq!(cloth.cut.region_count, 3);
        let above = cloth.region(42.3, 201.7);
        let table = cloth.table(&[(3, above)]);
        assert_eq!(table.seams.len(), 1, "{upwards:?}");
        let legs = legs_seam(&table, 0);
        assert_eq!(legs.label, 0);
        // Side 0 is the leg the outline enters the wedge along: the one at
        // the first foot along the waist, whichever way it was drawn.
        assert_eq!(legs.curve, 1);
        let inputs = cloth.inputs(&[(3, above)]);
        let points = |side: usize| {
            inputs[0]
                .outline
                .edge_points(legs.sides[side].edge as usize)
        };
        // The seam starts at the mouth on both sides and ends at the apex.
        assert!(points(0)[0].distance(*points(1).last().expect("a leg")) > 40.0);
        assert!(points(0).last().expect("a leg").distance(points(1)[0]) < 1e-9);
        for (len, want) in legs.len_mm.into_iter().zip(dart.leg_mm()) {
            assert!((len - want).abs() < SIDES_MM, "{len} for {want}");
        }
        lengths.push(legs.len_mm);
    }
    // The same V: the same lengths to what the flattening leaves.
    for len in &lengths {
        assert!((len[0] - lengths[0][0]).abs() < SIDES_MM);
        assert!((len[1] - lengths[0][1]).abs() < SIDES_MM);
    }
}

#[test]
fn a_v_drawn_askew_says_by_how_much_its_legs_differ() {
    let dart = Vee::plain([118.4, 171.3], (131.2, 163.4));
    let [short, long] = dart.leg_mm();
    assert!(long - short > 6.0);
    let cloth = waist_with(&[dart]);
    let above = cloth.region(42.3, 201.7);
    let table = cloth.table(&[(1, above)]);
    let legs = legs_seam(&table, 0);
    let SeamFit::Off { mm } = legs.fit() else {
        panic!("{:?}", legs.fit());
    };
    assert!((mm - (long - short)).abs() < 2.0 * SIDES_MM, "{mm}");
    assert_eq!(table.worst().map(|w| w.0), Some(legs.label));
    // The notches are still a pair, at the same fraction of the two legs.
    assert_eq!(table.notches.len(), 2);
    let [a, b] = [table.notches[0], table.notches[1]];
    assert_eq!((a.mate, b.mate), (1, 0));
    assert!((a.from_start_mm / legs.len_mm[0] - 0.5).abs() < 1e-12);
    assert!((b.from_start_mm / legs.len_mm[1] - 0.5).abs() < 1e-12);
}

#[test]
fn two_v_darts_on_a_piece_are_two_seams_in_the_order_of_their_lines() {
    let darts = [
        Vee::plain([60.3, 88.9], (74.2, 160.6)),
        Vee::plain([201.7, 232.4], (215.1, 171.3)),
    ];
    let cloth = waist_with(&darts);
    assert_eq!(cloth.cut.region_count, 4);
    let above = cloth.region(142.3, 201.7);
    let table = cloth.table(&[(1, above)]);
    assert_eq!(table.seams.len(), 2);
    let legs: Vec<[u32; 2]> = table.legs_of(0).collect();
    assert_eq!(legs.len(), 2);
    // Lines 1 and 2 are the first dart, 3 and 4 the second.
    assert_eq!(
        table.seams.iter().map(|s| s.curve).collect::<Vec<_>>(),
        [1, 3]
    );
    for (seam, dart) in table.seams.iter().zip(darts) {
        for (len, want) in seam.len_mm.into_iter().zip(dart.leg_mm()) {
            assert!((len - want).abs() < SIDES_MM, "{len} for {want}");
        }
    }
    // The first wedge made a piece: its legs are seams with it, and the
    // other dart is still sewn leg to leg.
    let (x, y) = darts[0].inside();
    let with = cloth.table(&[(1, above), (2, cloth.region(x, y))]);
    assert_eq!(with.legs_of(0).count(), 1);
    let kinds: Vec<SeamKind> = with.seams.iter().map(|s| s.kind).collect();
    assert_eq!(kinds, [SeamKind::Dart, SeamKind::Join, SeamKind::Join]);
}

#[test]
fn a_v_wider_than_it_is_deep_is_an_opening() {
    // A mouth of 180 mm on legs of 135: a neckline, not a dart.
    let wide = Vee::plain([60.3, 240.7], (150.2, 162.6));
    let cloth = waist_with(&[wide]);
    let above = cloth.region(22.3, 201.7);
    let table = cloth.table(&[(1, above)]);
    assert!(table.seams.is_empty() && table.notches.is_empty());
    assert_eq!(table.legs_of(0).count(), 0);
    // The same piece before it is flattened is taken for a dart: the
    // letters of a garment do not wait for the flattening.
    let empty = PatternPiece::new();
    let pending = [SeamInput {
        outline: &empty,
        base: &empty,
        ..cloth.inputs(&[(1, above)])[0]
    }];
    let mut table = SeamTable::new();
    seams(&pending, &mut table);
    assert_eq!(table.seams.len(), 1);
    assert_eq!(table.seams[0].fit(), SeamFit::Unmeasured);
    assert_eq!(table.notches.len(), 0);
}

/// The plane cut by a waist with a node at every foot of `dart`, line 0,
/// and by the V: one line from the first foot to the apex and on to the
/// second (`one`), or the same two legs as two lines, drawn the same way.
/// `back`: from the second foot to the first.
fn waist_with_line(dart: &Vee, one: bool, back: bool) -> Cloth {
    let shape = plane();
    let topo = &shape.topology;
    let mut feet = dart.feet;
    feet.sort_by(f64::total_cmp);
    let waist = [
        (0.0, WAIST),
        (feet[0], WAIST),
        (feet[1], WAIST),
        (SIDE, WAIST),
    ];
    let mut v = [(dart.feet[0], WAIST), dart.apex, (dart.feet[1], WAIST)];
    if back {
        v.reverse();
    }
    let mut lines = vec![plane_line(topo, &waist, false)];
    if one {
        lines.push(plane_line(topo, &v, false));
    } else {
        lines.push(plane_line(topo, &v[..2], false));
        lines.push(plane_line(topo, &v[1..], false));
    }
    Cloth::of_paths(shape, &lines)
}

/// The cutting line of piece 0 of `inputs` with 10 mm on every edge and
/// the legs `table` lists.
fn capped(inputs: &[SeamInput<'_>], table: &SeamTable) -> CutLine {
    let outline = inputs[0].outline;
    let widths = vec![10.0; outline.edges.len()];
    let allowances = Allowances {
        widths: &widths,
        centre_x: 150.0,
        centre: &[],
    };
    let legs: Vec<[u32; 2]> = table.legs_of(0).collect();
    let mut cut = CutLine::new();
    let mut ws = AllowanceWorkspace::new();
    assert_eq!(
        cut_line_with(
            outline,
            allowances,
            Sewing {
                legs: &legs,
                free: &[]
            },
            &mut ws,
            &mut cut
        ),
        Ok(())
    );
    cut
}

/// The V of one line against the V of two: the same piece, the same
/// outline, the same seam of the legs, the same notches and the same
/// cutting line, to the bit. Returns the seam of the legs, if the V is a
/// dart.
fn one_line_as_two(dart: &Vee, back: bool, what: &str) -> Option<Seam> {
    let [one, two] = [true, false].map(|one| waist_with_line(dart, one, back));
    assert_eq!(one.cut.region_count, 3, "{what}");
    let above = [&one, &two].map(|cloth| cloth.region(12.3, 281.7));
    let [inputs_one, inputs_two] =
        [(&one, above[0]), (&two, above[1])].map(|(cloth, region)| cloth.inputs(&[(4, region)]));
    let [table_one, table_two] =
        [(&one, above[0]), (&two, above[1])].map(|(cloth, region)| cloth.table(&[(4, region)]));
    // The piece is the same mesh, its rim the same stretches but for the
    // arcs and the lines they name.
    let (mesh_one, mesh_two) = (inputs_one[0].mesh, inputs_two[0].mesh);
    assert!(mesh_one.same_shape(mesh_two), "{what}");
    assert_eq!(mesh_one.rim, mesh_two.rim, "{what}");
    let spans =
        |mesh: &PieceMesh| -> Vec<_> { mesh.rim_arcs.iter().map(|arc| arc.rim.clone()).collect() };
    assert_eq!(spans(mesh_one), spans(mesh_two), "{what}");
    let (out_one, out_two) = (inputs_one[0].outline, inputs_two[0].outline);
    assert_eq!(out_one.points, out_two.points, "{what}: the outline");
    let edge_bits = |piece: &PatternPiece| -> Vec<u64> {
        piece.edges.iter().map(|e| e.len_mm.to_bits()).collect()
    };
    assert_eq!(edge_bits(out_one), edge_bits(out_two), "{what}");
    // The seams: what is sewn to what, how long, the notches.
    let sewn = |table: &SeamTable| -> Vec<_> {
        table
            .seams
            .iter()
            .map(|s| (s.kind, s.sides, s.label, s.len_mm.map(f64::to_bits), s.run))
            .collect()
    };
    assert_eq!(sewn(&table_one), sewn(&table_two), "{what}: the seams");
    let marks = |table: &SeamTable| -> Vec<_> {
        table
            .notches
            .iter()
            .map(|n| {
                (
                    n.seam,
                    n.edge,
                    n.s_mm.to_bits(),
                    n.at.to_array().map(f64::to_bits),
                    n.mate,
                )
            })
            .collect()
    };
    assert_eq!(marks(&table_one), marks(&table_two), "{what}: the notches");
    let legs: Vec<[u32; 2]> = table_one.legs_of(0).collect();
    assert_eq!(legs, table_two.legs_of(0).collect::<Vec<_>>(), "{what}");
    assert_eq!(
        capped(&inputs_one, &table_one),
        capped(&inputs_two, &table_two),
        "{what}: the cutting line"
    );
    // The two legs are one line, and one arc of the cut.
    let [enter, leave] = [0, 1].map(|k| {
        let edges: Vec<usize> = (0..mesh_one.rim_arcs.len())
            .filter(|&e| mesh_one.rim_arcs[e].curve == 1)
            .collect();
        assert_eq!(edges.len(), 2, "{what}: the line is two stretches");
        &mesh_one.rim_arcs[edges[k]]
    });
    assert_eq!(
        (enter.arc, enter.reversed),
        (leave.arc, leave.reversed),
        "{what}"
    );
    assert_eq!(enter.rim.end, leave.rim.start, "{what}");

    // The wedge made a piece: no dart, the two halves are two seams with
    // it, one run; the wedge alone has no seam.
    let (x, y) = dart.inside();
    let wedge = one.region_near(x, y);
    let both = one.table(&[(4, above[0]), (9, wedge)]);
    assert_eq!(both.legs_of(0).count(), 0, "{what}");
    let kinds: Vec<SeamKind> = both.seams.iter().map(|s| s.kind).collect();
    assert_eq!(kinds, [SeamKind::Join; 2], "{what}");
    assert_eq!(both.runs.len(), 1, "{what}: one run of two seams");
    assert_eq!(both.seams[0].arc, both.seams[1].arc, "{what}");
    for seam in &both.seams {
        assert_eq!(seam.fit(), SeamFit::Matched, "{what}");
    }
    assert_eq!(one.table(&[(9, wedge)]).seams.len(), 0, "{what}");

    match legs[..] {
        [] => None,
        [_] => {
            let seam = legs_seam(&table_one, 0);
            assert_eq!(
                capped(&inputs_one, &table_one).darts.len(),
                1,
                "{what}: a cap"
            );
            Some(seam)
        }
        _ => panic!("{what}: {legs:?}"),
    }
}

#[test]
fn a_v_drawn_with_one_line_is_the_dart_of_two_lines() {
    for back in [false, true] {
        // Upright, with legs as long as each other.
        let dart = Vee::plain([118.4, 164.7], (141.1, 163.4));
        let seam = one_line_as_two(&dart, back, "upright").expect("a dart");
        assert_eq!(
            (seam.label, seam.curve, seam.fit()),
            (0, 1, SeamFit::Matched)
        );
        let want = dart.leg_mm();
        // Side 0 is the leg at the first foot along the waist.
        for (len, want) in seam.len_mm.into_iter().zip(want) {
            assert!((len - want).abs() < SIDES_MM, "{len} for {want}");
        }
        // Askew: it says by how much, as the V of two lines does.
        let askew = Vee::plain([118.4, 171.3], (131.2, 163.4));
        let seam = one_line_as_two(&askew, back, "askew").expect("a dart");
        let [short, long] = askew.leg_mm();
        let SeamFit::Off { mm } = seam.fit() else {
            panic!("{:?}", seam.fit());
        };
        assert!((mm - (long - short)).abs() < 2.0 * SIDES_MM, "{mm}");
        // Wider than it is deep: an opening, two free edges with a corner
        // between them.
        let wide = Vee::plain([60.3, 240.7], (150.2, 162.6));
        assert_eq!(one_line_as_two(&wide, back, "wide"), None);
    }
}

#[test]
fn a_line_with_a_node_on_the_mesh_or_with_two_nodes_is_not_divided() {
    // The apex on a vertex of the mesh, and on one of its edges: the node
    // is not a point inside a face, and the line stays one stretch. Not a
    // dart: the limit `piece.rs` declares.
    for apex in [(140.0, 160.0), (141.1, 160.0)] {
        let dart = Vee::plain([118.4, 164.7], apex);
        let cloth = waist_with_line(&dart, true, false);
        let above = cloth.region(12.3, 281.7);
        let inputs = cloth.inputs(&[(4, above)]);
        let along = |mesh: &PieceMesh| mesh.rim_arcs.iter().filter(|a| a.curve == 1).count();
        assert_eq!(along(inputs[0].mesh), 1, "{apex:?}");
        assert_eq!(cloth.table(&[(4, above)]).seams.len(), 0, "{apex:?}");
    }
    // Two nodes between the feet: a notch with a flat bottom.
    let shape = plane();
    let topo = &shape.topology;
    let lines = [
        plane_line(
            topo,
            &[(0.0, WAIST), (118.4, WAIST), (164.7, WAIST), (SIDE, WAIST)],
            false,
        ),
        plane_line(
            topo,
            &[
                (118.4, WAIST),
                (131.3, 163.4),
                (151.2, 163.4),
                (164.7, WAIST),
            ],
            false,
        ),
    ];
    let cloth = Cloth::of_paths(shape, &lines);
    let above = cloth.region(12.3, 281.7);
    let inputs = cloth.inputs(&[(4, above)]);
    assert_eq!(
        inputs[0]
            .mesh
            .rim_arcs
            .iter()
            .filter(|a| a.curve == 1)
            .count(),
        1
    );
    assert_eq!(cloth.table(&[(4, above)]).seams.len(), 0);
}

/// A random V of one line against the same V of two (`one_line_as_two`).
/// Says whether it is a dart.
fn one_line_case(seed: u64) -> bool {
    let mut rng = Rng(seed);
    // Off the lines of the mesh: the nodes are inside faces.
    let off = |rng: &mut Rng, lo: f64, hi: f64| {
        (rng.range(lo, hi) / 10.0).floor() * 10.0 + rng.range(1.3, 3.4)
    };
    let left = off(&mut rng, 40.0, 140.0);
    let width = rng.range(14.0, 110.0);
    let right = ((left + width) / 10.0).floor() * 10.0 + rng.range(4.1, 6.2);
    let apex_x = off(&mut rng, left - 20.0, right + 20.0);
    // Not on a diagonal of the mesh either: x is 1.3 to 3.4 mm past a line of the
    // mesh, y 6.3 to 7.4.
    let apex_y = WAIST + (rng.range(12.0, 110.0) / 10.0).floor() * 10.0 + rng.range(4.0, 5.1);
    let mut dart = Vee::plain([left, right], (apex_x, apex_y));
    if rng.chance(0.5) {
        dart.feet.reverse();
    }
    let want = dart.leg_mm();
    let spread = (right - left) / f64::midpoint(want[0], want[1]);
    if (spread - V_DART_MOUTH_MAX).abs() < 0.02 {
        return false;
    }
    let what = format!("seed {seed}");
    let seam = one_line_as_two(&dart, rng.chance(0.5), &what);
    assert_eq!(seam.is_some(), spread < V_DART_MOUTH_MAX, "{what}");
    let Some(seam) = seam else { return false };
    // Side 0 is the leg at the first foot along the waist.
    let mut want = want;
    if dart.feet[0] > dart.feet[1] {
        want.reverse();
    }
    for (len, want) in seam.len_mm.into_iter().zip(want) {
        assert!((len - want).abs() < SIDES_MM, "{what}: {len} for {want}");
    }
    true
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn a_v_of_one_line_is_the_v_of_two_lines(seed in any::<u64>()) {
        one_line_case(seed);
    }
}

#[test]
fn the_random_v_of_one_line_cover_darts_and_openings() {
    let darts = (0..60).filter(|&seed| one_line_case(seed)).count();
    println!("V of one line: {darts} darts of 60");
    assert!((15..=50).contains(&darts), "{darts} darts of 60");
}

#[test]
fn a_wedge_across_a_corner_of_the_piece_is_not_a_dart() {
    // A waist that ends where a side starts, and two lines from one point
    // inside the piece, one to each: the wedge holds the corner. What is
    // before the first leg and after the second are two different lines.
    let corner = (200.4, WAIST);
    // Narrow enough for a dart: 43 mm of mouth on legs of 115.
    let (on_waist, on_side) = ((170.4, WAIST), (200.4, 92.6));
    let apex = (110.3, 160.6);
    let cloth = Cloth::new(&[
        vec![(0.0, WAIST), on_waist, corner],
        vec![corner, on_side, (200.4, SIDE)],
        vec![apex, on_waist],
        vec![apex, on_side],
    ]);
    assert_eq!(cloth.cut.region_count, 3);
    let piece = cloth.region(42.3, 201.7);
    let table = cloth.table(&[(1, piece)]);
    assert_eq!(table.seams.len(), 0);
}

#[test]
fn a_notch_in_a_piece_bounded_by_one_closed_line_is_a_dart() {
    // An island, the line around it with a node at each foot: its rim is
    // the long way round and the two legs.
    let shape = plane();
    let ring = plane_line(
        &shape.topology,
        &[
            (60.3, 70.4),
            (220.6, 70.4),
            (220.6, 210.7),
            (160.9, 210.7),
            (120.2, 210.7),
            (60.3, 210.7),
        ],
        true,
    );
    let apex = (140.5, 140.3);
    let legs = [(120.2, 210.7), (160.9, 210.7)]
        .map(|foot| plane_line(&shape.topology, &[apex, foot], false));
    let cloth = Cloth::of_paths(shape, &[ring, legs[0].clone(), legs[1].clone()]);
    assert_eq!(cloth.cut.region_count, 3);
    let island = cloth.region(90.3, 100.6);
    let table = cloth.table(&[(4, island)]);
    assert_eq!(cloth.inputs(&[(4, island)])[0].mesh.rim_arcs.len(), 3);
    assert_eq!(table.seams.len(), 1);
    let seam = legs_seam(&table, 0);
    let want = f64::hypot(20.3, 70.4);
    for len in seam.len_mm {
        assert!((len - want).abs() < SIDES_MM, "{len}");
    }
}

/// A V dart at random on the waist of the plane, askew or not, with a stem
/// or without, its lines drawn any way and of any age, the wedge a piece
/// or not: the legs are a seam exactly when the wedge is not a piece, with
/// the lengths the lines have.
fn vee_case(seed: u64) -> (bool, f64) {
    let mut rng = Rng(seed);
    // Never on a line of the mesh: the cells are 10 mm wide.
    let odd = |rng: &mut Rng, lo: f64, hi: f64| rng.range(lo, hi).floor() + 0.31;
    let left = odd(&mut rng, 50.0, 180.0);
    let width = odd(&mut rng, 8.0, 60.0);
    let depth = odd(&mut rng, 70.0, 190.0);
    let apex = (left + rng.range(-0.3, 1.3) * width, WAIST + depth + 0.36);
    let feet = [left, left + width];
    let parting = rng.chance(0.5).then(|| {
        let t = rng.range(0.1, 0.6);
        let middle = left + 0.5 * width;
        (
            apex.0 + t * (middle - apex.0) + 0.0017,
            apex.1 - t * depth + 0.0023,
        )
    });
    let dart = Vee {
        feet,
        apex,
        parting,
        upwards: [rng.chance(0.5), rng.chance(0.5)],
    };
    // Any order of age: the waist need not be the oldest.
    let shape = plane();
    let mut waist = vec![(0.0, WAIST)];
    waist.extend(feet.map(|x| (x, WAIST)));
    waist.push((SIDE, WAIST));
    let mut lines = vec![plane_line(&shape.topology, &waist, false)];
    lines.extend(dart.legs(&shape.topology));
    for i in (1..lines.len()).rev() {
        lines.swap(i, rng.below(i + 1));
    }
    let cloth = Cloth::of_paths(shape, &lines);
    assert_eq!(cloth.cut.region_count, 3, "seed {seed}");
    let above = cloth.region(12.3, 281.7);
    let (x, y) = dart.inside();
    let wedge = cloth.region_near(x, y);
    let below = cloth.region(12.3, 21.7);
    assert!(above != wedge && wedge != below);

    let mut chosen = vec![(7, above)];
    if rng.chance(0.3) {
        chosen.push((2, below));
    }
    let table = cloth.table(&chosen);
    let want = dart.leg_mm();
    // A mouth wider than the legs are long, from where they part, is an
    // opening; near the limit the case says nothing.
    let spread = width / f64::midpoint(want[0], want[1]);
    if (spread - V_DART_MOUTH_MAX).abs() < 0.02 {
        return (false, 0.0);
    }
    if spread > V_DART_MOUTH_MAX {
        assert_eq!(table.legs_of(0).count(), 0, "seed {seed}");
        return (false, 0.0);
    }
    let legs = legs_seam(&table, 0);
    for (len, want) in legs.len_mm.into_iter().zip(want) {
        assert!(
            (len - want).abs() < SIDES_MM,
            "seed {seed}: {len} for {want}"
        );
    }
    let diff = want[1] - want[0];
    assert!(
        (legs.diff_mm() - diff).abs() < 2.0 * SIDES_MM,
        "seed {seed}"
    );
    if diff.abs() > SEAM_TOL_MM + 2.0 * SIDES_MM {
        assert!(matches!(legs.fit(), SeamFit::Off { .. }), "seed {seed}");
    } else if diff.abs() < SEAM_TOL_MM - 2.0 * SIDES_MM {
        assert_eq!(legs.fit(), SeamFit::Matched, "seed {seed}");
    }
    // The pair of notches of the legs is there, unless the legs are too
    // short for one.
    let pair = table
        .notches
        .iter()
        .filter(|n| n.seam == legs.label)
        .count();
    assert!(pair == 2 || pair == 0 && want[0].min(want[1]) < 2.5 * NOTCH_CLEARANCE_MM);

    // The wedge a piece: no V dart, two seams with it.
    chosen.push((9, wedge));
    let made = cloth.table(&chosen);
    assert_eq!(made.legs_of(0).count(), 0, "seed {seed}");
    let joins = made
        .seams
        .iter()
        .filter(|s| {
            s.sides
                .iter()
                .any(|side| side.piece as usize == chosen.len() - 1)
        })
        .count();
    assert_eq!(joins, 2 + usize::from(chosen.len() == 3), "seed {seed}");
    (parting.is_some(), diff.abs())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn a_v_dart_is_sewn_leg_to_leg_unless_its_wedge_is_a_piece(seed in any::<u64>()) {
        vee_case(seed);
    }
}

#[test]
fn the_random_v_darts_cover_stems_and_askew_legs() {
    let (mut stems, mut off) = (0, 0);
    for seed in 0..60 {
        let (stem, diff) = vee_case(seed);
        stems += u32::from(stem);
        off += u32::from(diff > SEAM_TOL_MM);
    }
    assert!(stems > 15 && off > 15, "{stems} stems, {off} askew");
}

#[test]
fn a_piece_on_its_own_has_no_seams() {
    let shape = plane();
    let ring = plane_line(
        &shape.topology,
        &[(60.3, 70.4), (220.6, 70.4), (220.6, 210.7), (60.3, 210.7)],
        true,
    );
    let cloth = Cloth::of_paths(shape, &[ring]);
    let island = cloth.region(150.3, 150.6);
    let table = cloth.table(&[(4, island)]);
    assert!(table.seams.is_empty() && table.runs.is_empty() && table.notches.is_empty());
    let inputs = cloth.inputs(&[(4, island)]);
    assert!(!inputs[0].outline.is_empty());
    assert!((0..inputs[0].mesh.rim_arcs.len()).all(|e| table.seam_of(0, e).is_none()));
    // The same piece twice: still nothing, and no panic.
    let twins = cloth.table(&[(4, island), (6, island)]);
    assert_eq!(twins.seams.len(), 0);
    // No pieces at all.
    let none = cloth.table(&[]);
    assert_eq!((none.seams.len(), none.notches_of(0).len()), (0, 0));
}

// ---------------------------------------------------------------------------
// Rims written by hand
// ---------------------------------------------------------------------------

/// A stretch of a rim written by hand.
struct Stretch {
    /// The rim vertex it starts at.
    start: u32,
    arc: u32,
    curve: u32,
    reversed: bool,
    kind: RimKind,
}

/// A piece that is only a rim: the polygon `uv` (y up, counter-clockwise)
/// in `stretches`. `darts`: pairs of stretches that are the two lips of a
/// dart, the points of the first being those of the second in opposite
/// order.
fn rim_piece(
    uv: &[DVec2],
    stretches: &[Stretch],
    darts: &[[usize; 2]],
) -> (PieceMesh, PatternPiece) {
    let count = u32::try_from(uv.len()).expect("a short rim");
    let mut mesh = PieceMesh::new();
    mesh.rim = (0..count).collect();
    mesh.source = (0..count).collect();
    mesh.rim_arcs = stretches
        .iter()
        .enumerate()
        .map(|(i, s)| RimArc {
            arc: s.arc,
            curve: s.curve,
            reversed: s.reversed,
            rim: s.start..stretches.get(i + 1).map_or(count, |next| next.start),
            kind: s.kind,
            sharers: 0..0,
        })
        .collect();
    for &[a, b] in darts {
        let (first, second) = (mesh.rim_arcs[a].rim.clone(), mesh.rim_arcs[b].rim.clone());
        assert_eq!(first.len(), second.len());
        for k in first.start..=first.end {
            let other = second.start + first.end - k;
            mesh.source[(other % count) as usize] = mesh.source[(k % count) as usize];
        }
    }
    let flat = FlatPiece {
        uv: uv.to_vec(),
        ..FlatPiece::default()
    };
    let mut printed = PatternPiece::new();
    outline(&mesh, &flat, &mut OutlineWorkspace::new(), &mut printed);
    assert!(!printed.is_empty());
    (mesh, printed)
}

/// A region that is not a piece.
const NOBODY: u32 = 99;

fn free(start: u32, arc: u32) -> Stretch {
    Stretch {
        start,
        arc,
        curve: arc,
        reversed: false,
        kind: RimKind::Seam { region: NOBODY },
    }
}

/// A piece `width` × 200 with a dart from the middle of its top side,
/// `depth` mm deep and open 10 mm on each side at the mouth, each lip of
/// 12 edges. Stretches: bottom and right sides, top right, first lip,
/// second lip, top left and left side. Region 10.
fn darted(depth: f64) -> (PieceMesh, PatternPiece) {
    let steps = 12;
    let lip = |side: f64, k: u32| {
        let t = f64::from(k) / f64::from(steps);
        DVec2::new(100.0 + side * 10.0 * (1.0 - t), 200.0 - depth * t)
    };
    let mut uv = vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(200.0, 0.0),
        DVec2::new(200.0, 200.0),
    ];
    uv.extend((0..steps).map(|k| lip(1.0, k)));
    uv.push(DVec2::new(100.0, 200.0 - depth));
    uv.extend((0..steps).rev().map(|k| lip(-1.0, k)));
    uv.push(DVec2::new(0.0, 200.0));
    let lip_of = |start: u32, reversed: bool| Stretch {
        start,
        arc: 7,
        curve: 50,
        reversed,
        kind: RimKind::Dart,
    };
    rim_piece(
        &uv,
        &[
            free(0, 1),
            free(2, 2),
            lip_of(3, false),
            lip_of(3 + steps, true),
            free(3 + 2 * steps, 3),
        ],
        &[[2, 3]],
    )
}

#[test]
fn the_lips_of_an_open_dart_get_a_pair_of_notches() {
    for (depth, want) in [(60.0, 0.5), (120.0, NOTCH_SPACING_MM / 120.416)] {
        let (mesh, printed) = darted(depth);
        assert_eq!(printed.contact, Contact::None);
        let input = [SeamInput {
            id: 0,
            region: 10,
            mesh: &mesh,
            outline: &printed,
            base: &printed,
            centre: &[],
            fullness: &[],
        }];
        let mut table = SeamTable::new();
        seams(&input, &mut table);
        check(&input, &table, None);
        assert_eq!(table.seams.len(), 1);
        let dart = table.seams[0];
        assert_eq!(dart.kind, SeamKind::Dart);
        assert_eq!(dart.sides.map(|s| s.edge), [2, 3]);
        assert!(dart.diff_mm().abs() < 0.01);
        let lip = f64::hypot(depth, 10.0);
        assert!((dart.len_mm[0] - lip).abs() < 0.05);
        // A short dart: one pair at half its lips. A long one: at 100 mm
        // from the mouth, where the line starts.
        assert_eq!(table.notches.len(), 2);
        let [a, b] = [table.notches[0], table.notches[1]];
        assert_eq!((a.edge, b.edge), (2, 3));
        assert_eq!((a.mate, b.mate), (1, 0));
        for notch in [a, b] {
            assert!((notch.from_start_mm / lip - want).abs() < 1e-3);
        }
        // The first lip starts at the mouth, the second ends there.
        assert!((a.s_mm - a.from_start_mm).abs() < 1e-9);
        assert!((b.s_mm - (dart.len_mm[1] - b.from_start_mm)).abs() < 1e-9);
        // The two are at the same height, across the dart from each other,
        // each pointing into it.
        assert!((a.at.y - b.at.y).abs() < 1e-6);
        assert!(a.at.x > b.at.x && a.dir.x < 0.0 && b.dir.x > 0.0);
    }
}

/// A rectangle `[x0, x0 + 200] × [0, height]`, whose side at `x0 + 200`
/// (if `right`) or at `x0` is side `reversed` of arc 1 towards `across`,
/// with `per_side` points to a side.
fn sided(
    x0: f64,
    height: f64,
    right: bool,
    reversed: bool,
    across: u32,
) -> (PieceMesh, PatternPiece) {
    let per_side = 8;
    let corners = [
        DVec2::new(x0, 0.0),
        DVec2::new(x0 + 200.0, 0.0),
        DVec2::new(x0 + 200.0, height),
        DVec2::new(x0, height),
    ];
    let uv: Vec<DVec2> = (0..4)
        .flat_map(|c| {
            (0..per_side).map(move |k| {
                corners[c].lerp(corners[(c + 1) % 4], f64::from(k) / f64::from(per_side))
            })
        })
        .collect();
    let seam = |start: u32| Stretch {
        start,
        arc: 1,
        curve: 3,
        reversed,
        kind: RimKind::Seam { region: across },
    };
    let stretches = if right {
        vec![free(0, 10), seam(per_side), free(2 * per_side, 11)]
    } else {
        vec![free(0, 20), seam(3 * per_side)]
    };
    rim_piece(&uv, &stretches, &[])
}

#[test]
fn two_sides_that_do_not_match_say_by_how_much() {
    let (mesh_a, out_a) = sided(0.0, 200.0, true, false, 20);
    let (mesh_b, out_b) = sided(300.0, 203.0, false, true, 10);
    let empty = PatternPiece::new();
    let a = SeamInput {
        id: 0,
        region: 10,
        mesh: &mesh_a,
        outline: &out_a,
        base: &out_a,
        centre: &[],
        fullness: &[],
    };
    let b = SeamInput {
        id: 1,
        region: 20,
        mesh: &mesh_b,
        outline: &out_b,
        base: &out_b,
        centre: &[],
        fullness: &[],
    };
    let mut table = SeamTable::new();
    seams(&[a, b], &mut table);
    check(&[a, b], &table, None);
    assert_eq!(table.seams.len(), 1);
    let seam = table.seams[0];
    assert_eq!(seam.len_mm, [200.0, 203.0]);
    assert_eq!(seam.fit(), SeamFit::Off { mm: 3.0 });
    assert_eq!(seam.fit_within(5.0), SeamFit::Matched);
    assert_eq!(table.runs[0].fit(), SeamFit::Off { mm: 3.0 });
    assert_eq!(table.worst(), Some((0, 3.0)));
    // The notches are still a pair, at the same fraction of the two sides:
    // the difference is spread along the seam.
    assert_eq!(table.notches.len(), 2);
    let [on_a, on_b] = [table.notches[0], table.notches[1]];
    assert!((on_a.from_start_mm / 200.0 - on_b.from_start_mm / 203.0).abs() < 1e-12);
    assert!((on_b.from_start_mm - on_a.from_start_mm).abs() < 3.0);
    // Side 0 runs up its piece from y = 0, side 1 down the other: both
    // notches are near the same height, pointing at each other.
    assert!((on_a.at.y - on_b.at.y).abs() < 4.0);
    assert!(on_a.dir.x > 0.0 && on_b.dir.x < 0.0);

    // A piece that has no outline yet: the seam and its letter are there,
    // its length is not, and it has no notches.
    let pending = SeamInput {
        outline: &empty,
        base: &empty,
        ..b
    };
    seams(&[a, pending], &mut table);
    check(&[a, pending], &table, None);
    assert_eq!(table.seams.len(), 1);
    assert_eq!(table.seams[0].label, 0);
    assert_eq!(table.seams[0].fit(), SeamFit::Unmeasured);
    assert_eq!(table.notches.len(), 0);
    assert_eq!(table.worst(), None);

    // Pieces that do not say the same of each other: no seam, no panic.
    let stranger = SeamInput { region: 21, ..b };
    seams(&[a, stranger], &mut table);
    assert_eq!(table.seams.len(), 0);
    // The same side of the arc twice.
    let double = SeamInput { region: 20, ..a };
    seams(&[a, double], &mut table);
    assert_eq!(table.seams.len(), 0);
}

/// A skirt in one piece, laid flat: a rectangle 300 × 200 whose two
/// upright sides are the two sides of one arc of the cut, with the same
/// points of the body in opposite order. Region 10.
fn tube() -> (PieceMesh, PatternPiece) {
    let per_side = 8;
    let corners = [
        DVec2::new(0.0, 0.0),
        DVec2::new(300.0, 0.0),
        DVec2::new(300.0, 200.0),
        DVec2::new(0.0, 200.0),
    ];
    let uv: Vec<DVec2> = (0..4)
        .flat_map(|c| {
            (0..per_side).map(move |k| {
                corners[c].lerp(corners[(c + 1) % 4], f64::from(k) / f64::from(per_side))
            })
        })
        .collect();
    let edge = |start: u32, reversed: bool| Stretch {
        start,
        arc: 7,
        curve: 50,
        reversed,
        kind: RimKind::Dart,
    };
    rim_piece(
        &uv,
        &[
            free(0, 1),
            edge(per_side, false),
            free(2 * per_side, 2),
            edge(3 * per_side, true),
        ],
        &[[1, 3]],
    )
}

#[test]
fn a_piece_that_goes_round_is_sewn_to_itself_along_the_line_that_opens_it() {
    let (mesh, printed) = tube();
    assert_eq!(printed.contact, Contact::None);
    // The two edges of the line do not meet along the rim: not a dart.
    assert_eq!(mesh.dart_mate(1), Some(3));
    assert!(!mesh.is_dart_lip(1) && !mesh.is_dart_lip(3) && !mesh.is_dart_lip(0));
    let input = [SeamInput {
        id: 0,
        region: 10,
        mesh: &mesh,
        outline: &printed,
        base: &printed,
        centre: &[],
        fullness: &[],
    }];
    let mut table = SeamTable::new();
    seams(&input, &mut table);
    check(&input, &table, None);
    assert_eq!(table.seams.len(), 1);
    let seam = table.seams[0];
    assert_eq!(seam.kind, SeamKind::Join);
    assert_eq!(seam.sides.map(|s| (s.piece, s.edge)), [(0, 1), (0, 3)]);
    assert_eq!(seam.len_mm, [200.0, 200.0]);
    assert_eq!(seam.fit(), SeamFit::Matched);
    assert_eq!(table.runs.len(), 1);
    assert_eq!(table.legs_of(0).count(), 0);
    // A pair of notches at 100 mm from the start of the line, one on each
    // edge, at the same height: one is sewn onto the other.
    assert_eq!(table.notches.len(), 2);
    let [a, b] = [table.notches[0], table.notches[1]];
    assert_eq!((a.edge, b.edge, a.mate, b.mate), (1, 3, 1, 0));
    assert_eq!((a.from_start_mm, b.from_start_mm), (100.0, 100.0));
    assert!((a.at.y - b.at.y).abs() < 1e-9 && (a.at.x - b.at.x).abs() > 299.0);
    // The lips of a dart do meet.
    let (dart, _) = darted(60.0);
    assert!(dart.is_dart_lip(2) && dart.is_dart_lip(3) && !dart.is_dart_lip(1));
}

#[test]
fn letters_go_on_after_z() {
    let text = |label: u32| letters(label).to_string();
    assert_eq!(text(0), "A");
    assert_eq!(text(25), "Z");
    assert_eq!(text(26), "AA");
    assert_eq!(text(27), "AB");
    assert_eq!(text(26 + 26 * 26 - 1), "ZZ");
    assert_eq!(text(26 + 26 * 26), "AAA");
    assert_eq!(text(u32::MAX).len(), 7);
}

// ---------------------------------------------------------------------------
// Random garments on the plane
// ---------------------------------------------------------------------------

/// Vertical and horizontal lines from side to side of the plane, sharing a
/// node where they cross, and darts that leave the vertical ones.
fn weave(rng: &mut Rng) -> Vec<Vec<(f64, f64)>> {
    let jitter = [0.0, 3.3, -4.6, 1.9];
    let xs: Vec<f64> = [70.0, 150.0, 230.0][..=rng.below(3)]
        .iter()
        .map(|x| x + jitter[rng.below(4)])
        .collect();
    let ys: Vec<f64> = [100.0, 200.0][..rng.below(3)]
        .iter()
        .map(|y| y + jitter[rng.below(4)])
        .collect();
    // Darts: on which line, at which height, how far to which side.
    let mut darts: Vec<(usize, f64, f64)> = Vec::new();
    for height in [40.9, 150.6, 262.3] {
        if rng.chance(0.5) {
            let reach = [8.2, 12.5, 25.4, 45.1][rng.below(4)];
            let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
            darts.push((
                rng.below(xs.len()),
                height + jitter[rng.below(4)],
                side * reach,
            ));
        }
    }
    let mut lines: Vec<Vec<(f64, f64)>> = Vec::new();
    for (i, &x) in xs.iter().enumerate() {
        let mut stops: Vec<f64> = ys.clone();
        stops.extend(darts.iter().filter(|d| d.0 == i).map(|d| d.1));
        stops.extend([0.0, SIDE]);
        stops.sort_by(f64::total_cmp);
        lines.push(stops.into_iter().map(|y| (x, y)).collect());
    }
    for &y in &ys {
        let mut line = vec![(0.0, y)];
        line.extend(xs.iter().map(|&x| (x, y)));
        line.push((SIDE, y));
        lines.push(line);
    }
    for &(i, y, reach) in &darts {
        lines.push(vec![(xs[i], y), (xs[i] + reach, y)]);
    }
    // Any order of age.
    for i in (1..lines.len()).rev() {
        lines.swap(i, rng.below(i + 1));
    }
    lines
}

/// Counts over the random cases.
#[derive(Debug, Default)]
struct Totals {
    seams: usize,
    darts: usize,
    runs_of_two: usize,
    along: usize,
    split: usize,
    worst_mm: f64,
}

fn weave_case(seed: u64, totals: &mut Totals) {
    let mut rng = Rng(seed);
    let cloth = Cloth::new(&weave(&mut rng));
    let mut regions: Vec<u32> = (0..cloth.cut.region_count)
        .filter(|&r| cloth.parts[r as usize].is_some())
        .collect();
    for i in (1..regions.len()).rev() {
        regions.swap(i, rng.below(i + 1));
    }
    // Some of the regions as pieces, in any order, with ids that grow.
    let count = 1 + rng.below(regions.len());
    let mut id = 0;
    let mut chosen: Vec<(u32, u32)> = regions[..count]
        .iter()
        .map(|&region| {
            id += 1 + u32::try_from(rng.below(3)).expect("small");
            (id, region)
        })
        .collect();
    let table = cloth.table(&chosen);
    for seam in &table.seams {
        totals.seams += 1;
        totals.darts += usize::from(seam.kind == SeamKind::Dart);
        // On a plane what is printed is what is on the body.
        assert!(seam.diff_mm().abs() < SIDES_MM, "{}", seam.diff_mm());
        totals.worst_mm = totals.worst_mm.max(seam.diff_mm().abs());
    }
    totals.runs_of_two += table.runs.iter().filter(|r| r.seams.len() > 1).count();
    for notch in &table.notches {
        match notch.kind {
            NotchKind::Along => {
                totals.along += 1;
                let mate = table.notches[notch.mate as usize];
                assert!((mate.from_start_mm - notch.from_start_mm).abs() < SIDES_MM);
            }
            NotchKind::Split => {
                totals.split += 1;
                assert_eq!(notch.mate, NO_NOTCH);
            }
        }
    }

    // The same pieces in another order: the same letters.
    let before = by_arc(&table);
    chosen.reverse();
    assert_eq!(by_arc(&cloth.table(&chosen)), before);

    // One more piece, anywhere: the seams that were there keep their
    // letters, and its own come after.
    if let Some(&region) = regions.get(count) {
        chosen.insert(rng.below(chosen.len() + 1), (id + 1, region));
        let more = cloth.table(&chosen);
        assert!(more.seams.len() >= before.len());
        let mut kept: Vec<(u32, u32)> = more.seams[..before.len()]
            .iter()
            .map(|s| (s.arc, s.label))
            .collect();
        kept.sort_unstable();
        assert_eq!(kept, before);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn woven_lines_give_seams_that_match(seed in any::<u64>()) {
        weave_case(seed, &mut Totals::default());
    }
}

#[test]
fn the_random_cases_cover_every_kind() {
    let mut totals = Totals::default();
    for seed in 0..40 {
        weave_case(seed, &mut totals);
    }
    println!("{totals:?}");
    assert!(totals.seams > 100 && totals.darts > 5, "{totals:?}");
    assert!(totals.runs_of_two > 5, "{totals:?}");
    assert!(totals.along > 20 && totals.split > 5, "{totals:?}");
}

// ---------------------------------------------------------------------------
// The centre
// ---------------------------------------------------------------------------

/// What the edges of `piece` are along the centre, if the centre is the
/// line `curve` and the piece has it as `kind`.
fn centre_along(
    piece: &SeamInput<'_>,
    curve: u32,
    kind: Option<CentreKind>,
) -> Vec<Option<CentreKind>> {
    piece
        .mesh
        .rim_arcs
        .iter()
        .map(|arc| {
            if arc.curve == curve && arc.kind != RimKind::Dart {
                kind
            } else {
                None
            }
        })
        .collect()
}

/// The table of the pieces `(id, region)` of `cloth` whose edges along the
/// centre are `centres`, one list for each piece, checked against the
/// table of the same pieces with no centre. See the top of the file.
#[allow(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
fn check_centre(
    cloth: &Cloth,
    chosen: &[(u32, u32)],
    centres: &[Vec<Option<CentreKind>>],
) -> SeamTable {
    let plain = cloth.inputs(chosen);
    let mut base = SeamTable::new();
    seams(&plain, &mut base);
    check(&plain, &base, Some(&cloth.cut));
    let inputs: Vec<SeamInput<'_>> = plain
        .iter()
        .zip(centres)
        .map(|(piece, centre)| SeamInput { centre, ..*piece })
        .collect();
    let mut table = SeamTable::new();
    seams(&inputs, &mut table);
    // The same from a table that held something else.
    let mut again = base.clone();
    seams(&inputs, &mut again);
    assert_eq!(again, table, "not the same from a used table");

    // The edges that are sewn to the copy of their piece: said to be, and
    // not sewn to another piece.
    let counts = |p: usize| !inputs[..p].iter().any(|o| o.region == inputs[p].region);
    let mut expected: Vec<(u32, u32)> = Vec::new();
    for (p, piece) in inputs.iter().enumerate() {
        for (e, arc) in piece.mesh.rim_arcs.iter().enumerate() {
            let said = centres[p].len() == piece.mesh.rim_arcs.len()
                && centres[p][e] == Some(CentreKind::Seam);
            if counts(p) && said && arc.kind != RimKind::Dart && base.seam_of(p, e).is_none() {
                expected.push((p as u32, e as u32));
            }
        }
    }
    let twins: Vec<&Seam> = table.seams.iter().filter(|s| s.sides[1].twin).collect();
    let mut found: Vec<(u32, u32)> = twins
        .iter()
        .map(|s| (s.sides[0].piece, s.sides[0].edge))
        .collect();
    found.sort_unstable();
    assert_eq!(found, expected, "the seams along the centre");
    if expected.is_empty() {
        // A table also knows which pieces are on the centre.
        assert_eq!(
            (&table.seams, &table.runs, &table.notches),
            (&base.seams, &base.runs, &base.notches),
            "no seam along the centre: the same seams"
        );
    }

    for (i, seam) in table.seams.iter().enumerate() {
        assert_eq!(seam.label as usize, i);
        assert!(!seam.sides[0].twin);
    }
    for seam in &twins {
        let [one, other] = seam.sides;
        let piece = &inputs[one.piece as usize];
        let arc = &piece.mesh.rim_arcs[one.edge as usize];
        assert_eq!((one.piece, one.edge), (other.piece, other.edge));
        assert!(!one.reversed && !other.reversed && other.twin);
        assert_eq!(seam.kind, SeamKind::Join);
        assert_eq!((seam.arc, seam.curve), (arc.arc, arc.curve));
        // The two sides are one edge: the same length, to the bit.
        assert_eq!(seam.len_mm[0].to_bits(), seam.len_mm[1].to_bits());
        match piece.outline.edges.get(one.edge as usize) {
            Some(edge) => {
                assert_eq!(seam.len_mm[0].to_bits(), edge.len_mm.to_bits());
                assert_eq!(seam.diff_mm(), 0.0);
                assert_eq!(seam.fit(), SeamFit::Matched);
            }
            None => assert_eq!(seam.fit(), SeamFit::Unmeasured),
        }
        let (p, e) = (one.piece as usize, one.edge as usize);
        assert_eq!(table.seam_of(p, e), Some(seam.label));
        assert_eq!(table.label_of(p, e), Some(seam.label));
        // Its run: seams along the centre of the same piece, the two sides
        // as long as each other.
        let run = &table.runs[seam.run as usize];
        assert!(run.seams.contains(&seam.label));
        assert_eq!(run.len_mm[0].to_bits(), run.len_mm[1].to_bits());
        for other in run.seams.clone() {
            let other = &table.seams[other as usize];
            assert!(other.sides[1].twin && other.sides[0].piece == one.piece);
            assert_eq!(other.curve, seam.curve);
        }

        // Its notches: each once, on the piece, every 100 mm from the
        // first point of the edge.
        let Some(edge) = piece.outline.edges.get(e) else {
            continue;
        };
        let line = piece.outline.edge_points(e);
        let of: Vec<_> = table
            .notches_of(p)
            .iter()
            .filter(|n| n.seam == seam.label && n.kind == NotchKind::Along)
            .collect();
        let room = ((edge.len_mm - NOTCH_CLEARANCE_MM) / NOTCH_SPACING_MM).floor();
        assert_eq!(of.len() as f64, room.max(0.0), "{} mm", edge.len_mm);
        for (k, notch) in of.iter().enumerate() {
            assert_eq!(notch.mate, NO_NOTCH);
            assert_eq!(notch.edge, one.edge);
            assert_eq!(notch.s_mm, notch.from_start_mm);
            assert!((notch.s_mm - NOTCH_SPACING_MM * (k + 1) as f64).abs() < 1e-9);
            assert!(notch.at.distance(along(line, notch.s_mm)) < 1e-9);
        }
    }

    // Everything else is as it was, letters apart.
    let rest: Vec<&Seam> = table.seams.iter().filter(|s| !s.sides[1].twin).collect();
    assert_eq!(rest.len(), base.seams.len());
    for (seam, was) in rest.iter().zip(&base.seams) {
        assert_eq!(
            (seam.arc, seam.curve, seam.kind, seam.sides),
            (was.arc, was.curve, was.kind, was.sides)
        );
        assert_eq!(seam.len_mm.map(f64::to_bits), was.len_mm.map(f64::to_bits));
    }
    let was_label = |label: u32| {
        rest.iter()
            .position(|s| s.label == label)
            .map(|k| base.seams[k].label)
    };
    let plain_notch = |table: &SeamTable, n: &mou_pattern::seams::Notch, label: u32| {
        let mate = table.notches.get(n.mate as usize);
        (
            label,
            (n.piece, n.edge, n.kind),
            [n.s_mm, n.from_start_mm, n.at.x, n.at.y, n.dir.x, n.dir.y].map(f64::to_bits),
            mate.map(|m| (m.piece, m.edge, m.s_mm.to_bits())),
        )
    };
    let mut kept = Vec::new();
    let mut on_twins = 0;
    for notch in &table.notches {
        if let Some(label) = was_label(notch.seam) {
            kept.push(plain_notch(&table, notch, label));
        } else {
            on_twins += 1;
            assert_eq!(notch.mate, NO_NOTCH);
            assert!(table.seams[notch.seam as usize].sides[1].twin);
        }
    }
    let mut were: Vec<_> = base
        .notches
        .iter()
        .map(|n| plain_notch(&base, n, n.seam))
        .collect();
    // A junction of the centre with a free stretch of the same line gets a
    // mark it did not have: the seam with the copy ends there.
    kept.sort_unstable();
    were.sort_unstable();
    assert_eq!(kept, were, "the notches of the other seams");
    assert_eq!(table.notches.len(), were.len() + on_twins);
    // By piece, then edge, then along the edge.
    for w in table.notches.windows(2) {
        assert!((w[0].piece, w[0].edge) <= (w[1].piece, w[1].edge));
    }
    // An edge on the fold, or left open, is in no seam.
    for (p, piece) in inputs.iter().enumerate() {
        for e in 0..piece.mesh.rim_arcs.len() {
            let kind = centres[p].get(e).copied().flatten();
            if matches!(kind, Some(CentreKind::Fold | CentreKind::Open)) {
                assert_eq!(
                    table.seam_of(p, e),
                    base.seam_of(p, e).and_then(|was| {
                        rest.iter()
                            .find(|s| {
                                let k =
                                    rest.iter().position(|r| r.label == s.label).expect("there");
                                base.seams[k].label == was
                            })
                            .map(|s| s.label)
                    })
                );
            }
        }
    }
    table
}

/// Half a garment on the plane: the centre down the middle (line 0), a
/// waist across (line 1), and the two pieces on the side `left` of it, the
/// one above the waist with id 1 and the one below with id 2.
fn halves(left: bool) -> (Cloth, [(u32, u32); 2]) {
    let cloth = Cloth::new(&[
        vec![(MID, 0.0), (MID, 150.6), (MID, SIDE)],
        vec![(0.0, 150.6), (MID, 150.6), (SIDE, 150.6)],
    ]);
    assert_eq!(cloth.cut.region_count, 4);
    let x = if left { 50.3 } else { 250.3 };
    let chosen = [(1, cloth.region(x, 60.9)), (2, cloth.region(x, 240.9))];
    (cloth, chosen)
}

#[test]
fn a_centre_seam_is_the_piece_and_its_mirrored_copy() {
    for left in [true, false] {
        let (cloth, chosen) = halves(left);
        let inputs = cloth.inputs(&chosen);
        let seam = Some(CentreKind::Seam);
        let both: Vec<_> = inputs.iter().map(|p| centre_along(p, 0, seam)).collect();
        // No centre: the waist is the only seam, with the letter A.
        let none = check_centre(&cloth, &chosen, &[vec![], vec![]]);
        assert_eq!(none.seams.len(), 1);
        assert_eq!(none.seams[0].curve, 1);

        // Both centres sewn: the centre of the first piece, then the
        // centre of the second (the older line) and the waist.
        let table = check_centre(&cloth, &chosen, &both);
        let got: Vec<_> = table
            .seams
            .iter()
            .map(|s| (letters(s.label).to_string(), s.curve, s.sides[1].twin))
            .collect();
        assert_eq!(
            got,
            [
                ("A".to_string(), 0, true),
                ("B".to_string(), 0, true),
                ("C".to_string(), 1, false)
            ]
        );
        assert_eq!(table.seams[0].sides[0].piece, 0);
        assert_eq!(table.seams[1].sides[0].piece, 1);
        // Each is 150 mm long and has one notch, 100 mm from where the
        // outline of its piece comes onto it; the waist has its pair.
        for seam in &table.seams[..2] {
            assert!((seam.len_mm[0] - 150.0).abs() < 1.0, "{:?}", seam.len_mm);
            let p = seam.sides[0].piece as usize;
            let on: Vec<_> = table
                .notches_of(p)
                .iter()
                .filter(|n| n.seam == seam.label)
                .collect();
            assert_eq!(on.len(), 1);
            assert_eq!((on[0].kind, on[0].mate), (NotchKind::Along, NO_NOTCH));
            assert!((on[0].s_mm - NOTCH_SPACING_MM).abs() < 1e-9);
            // It points out of the piece, across the centre.
            let out = if left { 1.0 } else { -1.0 };
            let flat = &inputs[p].outline;
            let inner = on[0].at - 0.5 * on[0].dir;
            assert!(inside(&flat.points, inner), "{:?}", on[0]);
            assert!(on[0].dir.x.abs() > 0.99 && out != 0.0);
        }
        // Two runs along the centre (two pieces), one along the waist.
        assert_eq!(table.runs.len(), 3);

        // The letters that are there stay when a piece is added: the first
        // piece alone, then with the second, in any order of input.
        let alone = check_centre(&cloth, &chosen[..1], &both[..1]);
        assert_eq!(alone.seams.len(), 1);
        assert_eq!(by_arc(&alone), by_arc(&table)[..1]);
        let turned = [chosen[1], chosen[0]];
        let turned_centres = [both[1].clone(), both[0].clone()];
        assert_eq!(
            by_arc(&check_centre(&cloth, &turned, &turned_centres)),
            by_arc(&table)
        );

        // On the fold, or open: no seam there, no letter.
        for kind in [CentreKind::Fold, CentreKind::Open] {
            let kinds: Vec<_> = inputs
                .iter()
                .map(|p| centre_along(p, 0, Some(kind)))
                .collect();
            let table = check_centre(&cloth, &chosen, &kinds);
            assert_eq!(table.seams.len(), 1);
        }
        // The first on the fold, the second sewn.
        let mixed = [
            centre_along(&inputs[0], 0, Some(CentreKind::Fold)),
            both[1].clone(),
        ];
        let table = check_centre(&cloth, &chosen, &mixed);
        assert_eq!(table.seams.len(), 2);
        assert!(table.seams[0].sides[1].twin && table.seams[0].sides[0].piece == 1);

        // Kinds that are not one for each edge are not read.
        let short = [vec![seam; 2], vec![seam; 1]];
        assert_eq!(check_centre(&cloth, &chosen, &short).seams.len(), 1);
    }
}

#[test]
fn a_line_sewn_to_another_piece_is_not_the_centre() {
    // Both sides of the middle line are pieces: whatever is said of it, it
    // is the seam between them.
    let cloth = Cloth::new(&[vec![(MID, 0.0), (MID, SIDE)]]);
    let chosen = [
        (1, cloth.region(50.3, 150.6)),
        (2, cloth.region(250.3, 150.6)),
    ];
    let inputs = cloth.inputs(&chosen);
    for kind in [CentreKind::Seam, CentreKind::Fold, CentreKind::Open] {
        let kinds: Vec<_> = inputs
            .iter()
            .map(|p| centre_along(p, 0, Some(kind)))
            .collect();
        let table = check_centre(&cloth, &chosen, &kinds);
        assert_eq!(table.seams.len(), 1);
        assert!(!table.seams[0].sides[1].twin);
    }
    // The second piece given twice: the first time counts.
    let twice = [chosen[0], chosen[1], (3, chosen[1].1)];
    let inputs = cloth.inputs(&twice);
    let kinds: Vec<_> = inputs
        .iter()
        .map(|p| centre_along(p, 0, Some(CentreKind::Seam)))
        .collect();
    assert_eq!(check_centre(&cloth, &twice, &kinds).seams.len(), 1);
}

#[test]
fn a_piece_that_touches_the_centre_front_and_back() {
    // Two centre lines (front, line 0; back, line 1) and the piece between
    // them, with a waist across (line 2) to the piece below.
    let cloth = Cloth::new(&[
        vec![(96.3, 0.0), (96.3, 150.6), (96.3, SIDE)],
        vec![(203.7, 0.0), (203.7, 150.6), (203.7, SIDE)],
        vec![(96.3, 150.6), (203.7, 150.6)],
    ]);
    let chosen = [
        (4, cloth.region(150.3, 60.9)),
        (7, cloth.region(150.3, 240.9)),
    ];
    let inputs = cloth.inputs(&chosen);
    let of = |front: CentreKind, back: CentreKind| -> Vec<Vec<Option<CentreKind>>> {
        inputs
            .iter()
            .map(|piece| {
                let front = centre_along(piece, 0, Some(front));
                let back = centre_along(piece, 1, Some(back));
                front.iter().zip(&back).map(|(f, b)| f.or(*b)).collect()
            })
            .collect()
    };
    // The default of the document: the front on the fold, the back sewn.
    let table = check_centre(&cloth, &chosen, &of(CentreKind::Fold, CentreKind::Seam));
    // Which piece is side 0 of the waist is a matter of the side of the
    // line: not looked at.
    let rows = |table: &SeamTable| -> Vec<(u32, u32, bool)> {
        table
            .seams
            .iter()
            .map(|s| {
                let twin = s.sides[1].twin;
                (s.curve, if twin { s.sides[0].piece } else { 9 }, twin)
            })
            .collect()
    };
    assert_eq!(rows(&table), [(1, 0, true), (1, 1, true), (2, 9, false)]);
    // Both sewn: front then back for each piece, then the waist.
    let table = check_centre(&cloth, &chosen, &of(CentreKind::Seam, CentreKind::Seam));
    assert_eq!(
        rows(&table),
        [
            (0, 0, true),
            (1, 0, true),
            (0, 1, true),
            (1, 1, true),
            (2, 9, false)
        ]
    );
    // The back open: a free edge.
    let table = check_centre(&cloth, &chosen, &of(CentreKind::Seam, CentreKind::Open));
    assert_eq!(table.seams.len(), 3);
    // On the fold on both: no seam, and the outline says that it cannot
    // be: the two are not one line.
    let kinds = of(CentreKind::Fold, CentreKind::Fold);
    assert_eq!(check_centre(&cloth, &chosen, &kinds).seams.len(), 1);
    assert!(fold_line(inputs[0].outline, &kinds[0]).is_err());
    let kinds = of(CentreKind::Fold, CentreKind::Seam);
    assert!(matches!(
        fold_line(inputs[0].outline, &kinds[0]),
        Ok(Some(_))
    ));
}

#[test]
fn a_dart_that_opens_on_the_centre() {
    for left in [true, false] {
        // The centre, and a dart from it into the piece on one side.
        let reach = if left { -70.3 } else { 70.3 };
        let cloth = Cloth::new(&[
            vec![(MID, 0.0), (MID, 150.6), (MID, SIDE)],
            vec![(MID, 150.6), (MID + reach, 150.6)],
        ]);
        assert_eq!(cloth.cut.region_count, 2);
        let chosen = [(3, cloth.region(MID + 1.3 * reach, 60.9))];
        let inputs = cloth.inputs(&chosen);
        let stretches = inputs[0]
            .mesh
            .rim_arcs
            .iter()
            .filter(|arc| arc.curve == 0)
            .count();
        assert_eq!(stretches, 2);
        // Sewn: two seams with the copy, one run, and the dart; no notch
        // where the dart arrives (it is a corner of the outline once the
        // dart is open, and the copy is divided there too).
        let kinds = [centre_along(&inputs[0], 0, Some(CentreKind::Seam))];
        let table = check_centre(&cloth, &chosen, &kinds);
        let got: Vec<_> = table
            .seams
            .iter()
            .map(|s| (s.curve, s.kind, s.sides[1].twin))
            .collect();
        assert_eq!(
            got,
            [
                (0, SeamKind::Join, true),
                (0, SeamKind::Join, true),
                (1, SeamKind::Dart, false)
            ]
        );
        assert_eq!(table.runs.len(), 2);
        assert_eq!(table.runs[0].seams, 0..2);
        assert!((table.runs[0].len_mm[0] - SIDE).abs() < SIDES_MM);
        assert!(table.notches.iter().all(|n| n.kind == NotchKind::Along));
        // On the fold: the dart alone, and the two stretches are one fold.
        let kinds = [centre_along(&inputs[0], 0, Some(CentreKind::Fold))];
        let table = check_centre(&cloth, &chosen, &kinds);
        assert_eq!(table.seams.len(), 1);
        assert_eq!(table.seams[0].kind, SeamKind::Dart);
        let fold = fold_line(inputs[0].outline, &kinds[0])
            .expect("a plane is flat: its centre is straight")
            .expect("a fold");
        assert_ne!(fold.edges[0], fold.edges[1]);
        assert!((fold.ends[0].distance(fold.ends[1]) - SIDE).abs() < SIDES_MM);
    }
}

fn centre_case(seed: u64, twins: &mut usize) {
    let mut rng = Rng(seed);
    let lines = weave(&mut rng);
    let cloth = Cloth::new(&lines);
    let mut regions: Vec<u32> = (0..cloth.cut.region_count)
        .filter(|&r| cloth.parts[r as usize].is_some())
        .collect();
    for i in (1..regions.len()).rev() {
        regions.swap(i, rng.below(i + 1));
    }
    let count = 1 + rng.below(regions.len());
    let mut id = 0;
    let chosen: Vec<(u32, u32)> = regions[..count]
        .iter()
        .map(|&region| {
            id += 1 + u32::try_from(rng.below(3)).expect("small");
            (id, region)
        })
        .collect();
    // Any line as the centre, and each piece with its own word about it.
    let centre = u32::try_from(rng.below(lines.len())).expect("small");
    let inputs = cloth.inputs(&chosen);
    let kinds: Vec<Vec<Option<CentreKind>>> = inputs
        .iter()
        .map(|piece| {
            let kind = [
                Some(CentreKind::Seam),
                Some(CentreKind::Seam),
                Some(CentreKind::Fold),
                Some(CentreKind::Open),
                None,
            ][rng.below(5)];
            centre_along(piece, centre, kind)
        })
        .collect();
    let table = check_centre(&cloth, &chosen, &kinds);
    *twins += table.seams.iter().filter(|s| s.sides[1].twin).count();

    // One more piece: the seams that were there keep their letters. (If
    // it is not across the line taken for the centre from a piece that
    // was sewn to its copy there: on a body nothing is across the centre.)
    if let Some(&region) = regions.get(count) {
        let before = by_arc(&table);
        let copies = |table: &SeamTable| -> Vec<(u32, u32)> {
            table
                .seams
                .iter()
                .filter(|s| s.sides[1].twin && (s.sides[0].piece as usize) < count)
                .map(|s| (s.sides[0].piece, s.sides[0].edge))
                .collect()
        };
        let were = copies(&table);
        let mut more = chosen.clone();
        more.push((id + 1, region));
        let inputs = cloth.inputs(&more);
        let mut kinds = kinds;
        kinds.push(centre_along(&inputs[count], centre, Some(CentreKind::Seam)));
        let table = check_centre(&cloth, &more, &kinds);
        if copies(&table) == were {
            let mut kept: Vec<(u32, u32)> = table.seams[..before.len()]
                .iter()
                .map(|s| (s.arc, s.label))
                .collect();
            kept.sort_unstable();
            assert_eq!(kept, before);
            *twins += 1000;
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// A seam along the centre has two sides equal to the bit, and takes
    /// nothing from the other seams.
    #[test]
    fn seams_along_the_centre_are_a_piece_and_its_copy(seed in any::<u64>()) {
        centre_case(seed, &mut 0);
    }
}

#[test]
fn the_random_centres_have_seams() {
    let mut twins = 0;
    for seed in 0..150 {
        centre_case(seed, &mut twins);
    }
    println!(
        "{} seams along a centre, {} garments with a piece more",
        twins % 1000,
        twins / 1000
    );
    assert!(twins % 1000 > 30 && twins / 1000 > 30, "{twins}");
}

// ---------------------------------------------------------------------------
// Fullness (M3-T22, D52)
// ---------------------------------------------------------------------------

/// Two rectangles sewn along a side: `a` on the left of the line with the
/// seam on its edge 1 of 3, `long_mm` long; `b` on the right with the seam
/// on its edge 1 of 2, `short_mm` long. The table with `ratio` said of the
/// edge of `a`, checked.
fn gathered(long_mm: f64, short_mm: f64, ratio: f64) -> SeamTable {
    let (mesh_a, out_a) = sided(0.0, long_mm, true, false, 20);
    let (mesh_b, out_b) = sided(300.0, short_mm, false, true, 10);
    let opened = [1.0, ratio, 1.0];
    let inputs = [
        SeamInput {
            id: 0,
            region: 10,
            mesh: &mesh_a,
            outline: &out_a,
            base: &out_a,
            centre: &[],
            fullness: &opened,
        },
        SeamInput {
            id: 1,
            region: 20,
            mesh: &mesh_b,
            outline: &out_b,
            base: &out_b,
            centre: &[],
            fullness: &[],
        },
    ];
    let mut table = SeamTable::new();
    seams(&inputs, &mut table);
    check(&inputs, &table, None);
    assert_eq!(table.seams.len(), 1);
    table
}

#[test]
fn a_side_opened_by_the_ratio_said_matches_and_by_another_does_not() {
    // 300 mm gathered onto 200: opened by one and a half.
    let table = gathered(300.0, 200.0, 1.5);
    let seam = table.seams[0];
    assert_eq!(seam.len_mm, [300.0, 200.0]);
    assert_eq!(seam.fullness, [1.5, 1.0]);
    assert_eq!(seam.sewn_mm(), [200.0, 200.0]);
    assert_eq!(seam.diff_mm(), 0.0);
    assert_eq!(seam.fit(), SeamFit::Matched);
    assert_eq!(table.runs[0].len_mm, [300.0, 200.0]);
    assert_eq!(table.runs[0].sewn_mm, [200.0, 200.0]);
    assert_eq!(table.runs[0].fit(), SeamFit::Matched);
    assert_eq!(table.worst(), Some((0, 0.0)));
    let gather = seam.gather().expect("a gathered side");
    assert_eq!(
        gather,
        Gather {
            side: 0,
            from_mm: 300.0,
            to_mm: 200.0,
            ratio: 1.5
        }
    );
    assert!(!gather.is_ease());
    // One pair of notches, at 100 mm of the seam as it is sewn: half way
    // on both sides, 150 mm along the gathered one.
    assert_eq!(table.notches.len(), 2);
    let [on_a, on_b] = [table.notches[0], table.notches[1]];
    assert_eq!((on_a.from_start_mm, on_b.from_start_mm), (150.0, 100.0));
    assert_eq!((on_a.mate, on_b.mate), (1, 0));

    // The same outline, said to be opened by 1.4: the document and the
    // table do not agree, and the seam says by how much as it is sewn.
    let table = gathered(300.0, 200.0, 1.4);
    let seam = table.seams[0];
    let SeamFit::Off { mm } = seam.fit() else {
        panic!("{:?}", seam.fit());
    };
    assert!((mm - (200.0 - 300.0 / 1.4)).abs() < 1e-9, "{mm}");
    assert!(matches!(table.runs[0].fit(), SeamFit::Off { .. }));
    assert_eq!(table.worst(), Some((0, mm)));
    // It is gathered all the same, and still marked at the same fraction.
    assert_eq!(seam.gather().map(|g| (g.side, g.ratio)), Some((0, 1.4)));
    let [on_a, on_b] = [table.notches[0], table.notches[1]];
    assert!((on_a.from_start_mm / 300.0 - on_b.from_start_mm / 200.0).abs() < 1e-12);

    // Not opened at all, and said to be: off by the whole of it.
    let table = gathered(200.0, 200.0, 1.5);
    assert!(matches!(table.seams[0].fit(), SeamFit::Off { mm } if (mm - 200.0 / 3.0).abs() < 1e-9));

    // The cap of a sleeve: 5% is eased in, not gathered.
    let table = gathered(210.0, 200.0, 1.05);
    let gather = table.seams[0].gather().expect("an eased side");
    assert_eq!(table.seams[0].fit(), SeamFit::Matched);
    assert!(gather.is_ease());
    assert!(
        !gathered(220.0, 200.0, GATHER_MIN_RATIO).seams[0]
            .gather()
            .expect("a gathered side")
            .is_ease()
    );

    // A ratio that is not one: read as 1.
    for ratio in [f64::NAN, f64::INFINITY, -2.0, 0.0, 0.5, 1.0] {
        let table = gathered(200.0, 200.0, ratio);
        assert_eq!(table.seams[0].fullness, [1.0; 2], "{ratio}");
        assert_eq!(table.seams[0].gather(), None);
        assert_eq!(table.seams[0].fit(), SeamFit::Matched);
    }
}

#[test]
fn ratios_that_are_not_one_for_each_edge_are_not_read() {
    let (mesh_a, out_a) = sided(0.0, 300.0, true, false, 20);
    let (mesh_b, out_b) = sided(300.0, 200.0, false, true, 10);
    let b = SeamInput {
        id: 1,
        region: 20,
        mesh: &mesh_b,
        outline: &out_b,
        base: &out_b,
        centre: &[],
        fullness: &[],
    };
    for short in [&[1.5][..], &[1.0, 1.5], &[1.0, 1.5, 1.0, 1.0]] {
        let a = SeamInput {
            id: 0,
            region: 10,
            mesh: &mesh_a,
            outline: &out_a,
            base: &out_a,
            centre: &[],
            fullness: short,
        };
        let mut table = SeamTable::new();
        seams(&[a, b], &mut table);
        assert_eq!(table.seams[0].fullness, [1.0; 2]);
        assert_eq!(table.seams[0].fit(), SeamFit::Off { mm: -100.0 });
    }
    // Both sides opened, by different ratios: the one opened more is
    // gathered onto the other.
    let a = SeamInput {
        id: 0,
        region: 10,
        mesh: &mesh_a,
        outline: &out_a,
        base: &out_a,
        centre: &[],
        fullness: &[1.0, 1.2, 1.0],
    };
    let b = SeamInput {
        fullness: &[1.0, 0.8],
        ..b
    };
    let mut table = SeamTable::new();
    seams(&[a, b], &mut table);
    check(&[a, b], &table, None);
    assert_eq!(table.seams[0].fullness, [1.2, 1.0]);
    let b = SeamInput {
        fullness: &[1.0, 2.4],
        ..b
    };
    seams(&[a, b], &mut table);
    check(&[a, b], &table, None);
    let seam = table.seams[0];
    assert_eq!(seam.fullness, [1.2, 2.4]);
    let gather = seam.gather().expect("a gathered side");
    assert_eq!(
        (gather.side, gather.from_mm, gather.to_mm),
        (1, 200.0, 300.0)
    );
    assert_eq!(gather.ratio, 2.0);
}

#[test]
fn a_dart_is_never_gathered() {
    // The lips of a cut.
    let (mesh, printed) = darted(120.0);
    let plain = SeamInput {
        id: 0,
        region: 10,
        mesh: &mesh,
        outline: &printed,
        base: &printed,
        centre: &[],
        fullness: &[],
    };
    let mut want = SeamTable::new();
    seams(&[plain], &mut want);
    for ratios in [[1.0, 1.0, 1.5, 1.0, 1.0], [1.5, 1.5, 1.5, 3.0, 1.5]] {
        let input = [SeamInput {
            fullness: &ratios,
            ..plain
        }];
        let mut table = SeamTable::new();
        seams(&input, &mut table);
        check(&input, &table, None);
        let dart = table.seams[0];
        assert_eq!(dart.kind, SeamKind::Dart);
        assert_eq!(dart.fullness, [1.0; 2]);
        assert_eq!(dart.gather(), None);
        assert_eq!(dart.sewn_mm(), dart.len_mm);
        assert_eq!(table, want);
    }

    // The legs of a V whose wedge is not a piece, and its stem.
    let dart = Vee {
        parting: Some((141.4, 122.2)),
        ..Vee::plain([118.4, 164.7], (141.1, 163.4))
    };
    let cloth = waist_with(&[dart]);
    let above = cloth.region(42.3, 201.7);
    let plain = cloth.inputs(&[(1, above)]);
    let mut want = SeamTable::new();
    seams(&plain, &mut want);
    assert_eq!(want.seams.len(), 2);
    assert_eq!(want.legs_of(0).count(), 1);
    let ratios = vec![1.5; plain[0].mesh.rim_arcs.len()];
    let input = [SeamInput {
        fullness: &ratios,
        ..plain[0]
    }];
    let mut table = SeamTable::new();
    seams(&input, &mut table);
    check(&input, &table, Some(&cloth.cut));
    assert!(table.seams.iter().all(|s| s.kind == SeamKind::Dart));
    assert!(table.seams.iter().all(|s| s.gather().is_none()));
    assert_eq!(table, want);
}

#[test]
fn a_piece_sewn_to_itself_and_a_centre_seam_read_their_ratios() {
    // The line that opens a tube: its two edges are edges like any other.
    let (mesh, printed) = tube();
    let input = [SeamInput {
        id: 0,
        region: 10,
        mesh: &mesh,
        outline: &printed,
        base: &printed,
        centre: &[],
        fullness: &[1.0, 1.25, 1.0, 1.0],
    }];
    let mut table = SeamTable::new();
    seams(&input, &mut table);
    check(&input, &table, None);
    let seam = table.seams[0];
    assert_eq!(seam.kind, SeamKind::Join);
    assert_eq!(seam.fullness, [1.25, 1.0]);
    assert_eq!(seam.fit(), SeamFit::Off { mm: 40.0 });
    assert_eq!(seam.gather().map(|g| g.side), Some(0));

    // Along the centre both sides are the same edge, opened alike: the
    // seam matches whatever the ratio, nothing is gathered, and the
    // notches are a ratio times 100 mm apart on paper.
    let (mesh, printed) = sided(0.0, 300.0, true, false, 20);
    let centre = [None, Some(CentreKind::Seam), None];
    let input = [SeamInput {
        id: 0,
        region: 10,
        mesh: &mesh,
        outline: &printed,
        base: &printed,
        centre: &centre,
        fullness: &[1.0, 1.25, 1.0],
    }];
    seams(&input, &mut table);
    assert_eq!(table.seams.len(), 1);
    let twin = table.seams[0];
    assert!(twin.sides[1].twin);
    assert_eq!(twin.fullness, [1.25; 2]);
    assert_eq!(twin.sewn_mm(), [240.0; 2]);
    assert_eq!(twin.fit(), SeamFit::Matched);
    assert_eq!(twin.gather(), None);
    let at: Vec<f64> = table.notches.iter().map(|n| n.from_start_mm).collect();
    assert_eq!(at, [125.0, 250.0]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Two sides, one opened: the seam matches when the opened side is the
    /// ratio said times the other to within the tolerance as sewn, and the
    /// pairs of notches are at the same fraction, the ratio times 100 mm
    /// apart on the gathered side.
    #[test]
    fn an_opened_side_matches_by_its_sewn_length(
        short in 40.0..900.0f64,
        ratio in 1.0..6.0f64,
        said in 1.0..6.0f64,
        slip in -2.0..2.0f64,
        truthful in any::<bool>(),
    ) {
        let said = if truthful { ratio } else { said };
        let long = ratio * short + slip;
        let table = gathered(long, short, said);
        let seam = table.seams[0];
        prop_assert_eq!(seam.len_mm.map(f64::to_bits), [long, short].map(f64::to_bits));
        prop_assert_eq!(seam.fullness, [said, 1.0]);
        let apart = short - long / said;
        prop_assert!((seam.diff_mm() - apart).abs() < 1e-9);
        match seam.fit() {
            SeamFit::Matched => prop_assert!(apart.abs() <= SEAM_TOL_MM + 1e-9),
            SeamFit::Off { mm } => {
                prop_assert!(apart.abs() >= SEAM_TOL_MM - 1e-9);
                prop_assert!((mm - apart).abs() < 1e-9);
            }
            SeamFit::Unmeasured => prop_assert!(false, "measured"),
        }
        if truthful {
            // The slip is on the opened side: it counts divided by the ratio.
            prop_assert_eq!(
                seam.fit() == SeamFit::Matched,
                (slip / ratio).abs() <= SEAM_TOL_MM,
                "{} mm", slip / ratio
            );
        }
        prop_assert_eq!(seam.gather().is_some(), said > 1.0);
        // The notches: pairs every 100 mm of the mean sewn length, which on
        // the opened side is the ratio times as much.
        let sewn = f64::midpoint(long / said, short);
        let mut on_long: Vec<f64> = Vec::new();
        for notch in table.notches_of(0) {
            let mate = table.notches[notch.mate as usize];
            prop_assert!((notch.from_start_mm / long - mate.from_start_mm / short).abs() < 1e-12);
            on_long.push(notch.from_start_mm);
        }
        on_long.sort_by(f64::total_cmp);
        for (k, at) in on_long.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let d = NOTCH_SPACING_MM * (k + 1) as f64;
            prop_assert!((at - d * long / sewn).abs() < 1e-9, "{at}");
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let want = ((sewn - NOTCH_CLEARANCE_MM) / NOTCH_SPACING_MM).floor().max(0.0) as usize;
        // A pair is dropped if it has no room on either side: the last one
        // can be, where the two sides do not match as sewn.
        prop_assert!(on_long.len() <= want.min(64));
        if truthful {
            prop_assert!(on_long.len() + 1 >= want.min(64));
        }
    }
}
