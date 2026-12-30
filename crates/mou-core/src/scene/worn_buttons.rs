//! The buttoned centres on the garment as worn (M8, `docs/plans/M8-bottoni.md`): the buttons, the
//! buttonholes and the edge of the lap that is above, of the renderer alone. The garment is sewn
//! up at the centre as an open centre is; the solver only finds it stiffer there.
//!
//! # What the renderer gets
//!
//! Everything is said by the vertices of the garment: a [`WornButton`] by the two of the centre it
//! is between, on both halves; every vertex of a ribbon ([`RibbonVertex`]) by the triangle it lies
//! on, how far up from the cloth drawn there, and what the shader draws. Where they are is read on the GPU,
//! from the positions and the normals of the solver: this module does not know.
//!
//! # Which side is above
//!
//! The right one of the wearer, as the paper says: it has the buttonholes, and its lap goes past
//! the centre over the other half. There its edge is drawn, [`lap_mm`] from the
//! centre, as a strip of cloth that stands off the half below. What is under it, the lap
//! of the other half, is not seen and is not drawn.
//!
//! # The fly
//!
//! With a fly (`docs/plans/M8-patta.md`) the line of its topstitching is one more ribbon, on the
//! half that lies over alone: a row of stitches on the cloth, that changes nothing under it.
//!
//! # Cost
//!
//! Every point is looked for in the triangle of the one before it, then in those near the lap.
//! Nothing is allocated once the buffers have grown.

use glam::DVec2;
use mou_pattern::lap::lap_mm;
use mou_sim::mesh::SimMesh;

use super::fly::GarmentFly;
use super::laps::GarmentLap;
use super::trim::{REACH_MM, strip};

/// How many times as stiff to bend as its cloth alone the garment is where two laps lie one on
/// the other, each with its facing: four layers, that slide as those of [`super::trim`] do.
pub const LAP_TIMES: f32 = 4.0;

/// How high the edge of the lap above stands off the half below, mm: two layers.
pub const LAP_LIFT_MM: f32 = 0.8;
/// The rows of the strip along it: from the edge towards the centre, and how high each stands. The
/// first is the foot of the edge; past the last the cloth of the garment goes on alone.
pub const EDGE_ROWS: [[f32; 2]; 6] = [
    [0.0, 0.0],
    [0.0, LAP_LIFT_MM],
    [2.5, LAP_LIFT_MM],
    [5.5, 0.6],
    [8.5, 0.35],
    [12.0, 0.1],
];
/// From one line across a ribbon to the next, mm: less than half a triangle.
const EDGE_STEP_MM: f64 = 5.0;
const HOLE_STEP_MM: f64 = 3.0;
/// How far a buttonhole and its stitches reach to either side and past its ends, mm.
const HOLE_HALF_MM: f64 = 2.5;
/// How high a buttonhole stands off its cloth, mm.
const HOLE_LIFT_MM: f32 = 0.25;
/// How far the ribbon of a topstitching reaches to either side of it, mm: its stitches and the shade
/// they throw.
const STITCH_HALF_MM: f64 = 3.0;
/// From one line across it to the next, mm: it bends with a radius of 30.
const STITCH_STEP_MM: f64 = 3.0;
/// How high it stands off its cloth, mm.
const STITCH_LIFT_MM: f32 = 0.2;
/// What [`RibbonVertex::half_mm`] says of a topstitching.
pub const TOPSTITCH: f32 = -1.0;
/// A point is on a triangle if its shares are at least this.
const ON: f64 = -1e-6;

/// A button: the fields of `mou_render::ClothButton`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WornButton {
    /// Two vertices of the centre on one half, the upper first, and the two sewn to them.
    pub at: [u32; 4],
    /// How much of each: together 1.
    pub share: [f32; 4],
    /// How wide it is, mm.
    pub size_mm: f32,
}

/// A vertex of a ribbon: the fields of `mou_render::RibbonVertex`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RibbonVertex {
    /// The triangle it lies on, and how much of each corner.
    pub at: [u32; 3],
    pub share: [f32; 3],
    /// The piece, as the garment says it.
    pub piece: u32,
    /// How far it stands off the cloth drawn there (D204), mm.
    pub lift_mm: f32,
    /// Where that point of the triangle is on the cloth, mm: weft and warp, for the weave.
    pub rest: [f32; 2],
    /// On the edge of a lap: the distance from it, and the place along it from 1 mm on. On a
    /// buttonhole: from its middle, along it and across. On a topstitching: the distance from it,
    /// with a sign, and the place along it.
    pub on: [f32; 2],
    /// Half the length of the buttonhole, mm; 0 on the edge of a lap, [`TOPSTITCH`] on that.
    pub half_mm: f32,
}

/// The buttons of a garment and what is drawn with them, the topstitching of its fly too.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WornButtons {
    pub buttons: Vec<WornButton>,
    pub vertices: Vec<RibbonVertex>,
    /// Three vertices of `vertices` per triangle.
    pub indices: Vec<u32>,
}

/// A piece of the garment as [`ButtonWork::write`] reads it, in the order of the seam table.
#[derive(Clone, Copy)]
pub struct ButtonedPiece<'a> {
    pub mesh: &'a SimMesh,
    /// Its number in the garment.
    pub piece: u32,
    /// Its first vertex in the garment, and that of its mirrored copy.
    pub first: u32,
    pub copy: Option<u32>,
    /// Where it is posed, mm: only which side of the body it is on is read.
    pub posed: &'a [[f32; 3]],
}

/// Buffers of [`ButtonWork::write`], kept from one garment to the next.
#[derive(Debug, Default)]
pub struct ButtonWork {
    /// The triangles near the lap, or the topstitching, being written.
    near: Vec<[u32; 3]>,
    /// The last one a point was found in.
    last: usize,
}

/// The frame of a lap on its flat piece, and its two halves in the garment.
struct Frame<'a> {
    piece: ButtonedPiece<'a>,
    /// The upper end of the centre, the unit vectors down it and into the piece.
    top: DVec2,
    down: DVec2,
    inside: DVec2,
    /// First vertex of the half above and of the one below.
    above: u32,
    below: u32,
}

impl Frame<'_> {
    /// Whether the half above is the mirrored copy.
    fn copy_above(&self) -> bool {
        self.above != self.piece.first
    }

    /// The point `along` mm down the centre and `depth` mm into the piece.
    fn point(&self, along: f64, depth: f64) -> DVec2 {
        self.top + self.down * along + self.inside * depth
    }
}

impl ButtonWork {
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes into `out` what the laps and the flies that hold have on the garment made of the pieces
    /// `piece(k)`, of `vertices` vertices, and into `stiff` how many times as stiff each vertex
    /// is for the laps (empty without one). `step_mm` is the side of the lattice.
    pub fn write<'a>(
        &mut self,
        laps: impl Iterator<Item = &'a GarmentLap>,
        flies: impl Iterator<Item = &'a GarmentFly>,
        piece: impl Fn(usize) -> Option<ButtonedPiece<'a>>,
        (vertices, step_mm): (usize, f32),
        out: &mut WornButtons,
        stiff: &mut Vec<f32>,
    ) {
        out.buttons.clear();
        out.vertices.clear();
        out.indices.clear();
        stiff.clear();
        for lap in laps {
            let Some(frame) = piece(lap.piece as usize).and_then(|p| frame(p, lap)) else {
                continue;
            };
            stiff.resize(vertices, 1.0);
            stiffen(&frame, lap, step_mm, stiff);
            self.gather(&frame, lap);
            for (&at, hole) in lap.buttons.iter().zip(&lap.holes) {
                out.buttons.extend(button(&frame, lap, at));
                self.hole(&frame, *hole, out);
            }
            self.edge(&frame, lap, out);
        }
        for fly in flies {
            if let Some(piece) = piece(fly.piece as usize) {
                self.topstitch(piece, fly, out);
            }
        }
    }

    /// The triangles of the traced half that anything of the lap can be on.
    fn gather(&mut self, frame: &Frame<'_>, lap: &GarmentLap) {
        let mesh = frame.piece.mesh;
        let deep = lap_mm(lap.button_mm).max(lap.button_mm) + 2.0 * HOLE_HALF_MM;
        self.near.clear();
        self.last = 0;
        let triangles = mesh.triangles.iter().take(mesh.first_half as usize);
        self.near.extend(triangles.filter(|t| {
            t.iter()
                .any(|&v| (mesh.rest[v as usize] - frame.top).dot(frame.inside) <= deep)
        }));
    }

    /// The triangle `p` is on and its shares; beyond the border, the nearest it is to being on,
    /// and `false`.
    fn find(&mut self, mesh: &SimMesh, p: DVec2) -> Option<([u32; 3], [f64; 3], bool)> {
        let shares = |t: &[u32; 3]| shares(t.map(|v| mesh.rest[v as usize]), p);
        let least = |s: [f64; 3]| s[0].min(s[1]).min(s[2]);
        if let Some(t) = self.near.get(self.last) {
            let s = shares(t);
            if least(s) >= ON {
                return Some((*t, s, true));
            }
        }
        let mut best = (f64::NEG_INFINITY, 0, [0.0; 3]);
        for (k, t) in self.near.iter().enumerate() {
            let s = shares(t);
            if least(s) > best.0 {
                best = (least(s), k, s);
                if best.0 >= ON {
                    break;
                }
            }
        }
        self.last = best.1;
        Some((*self.near.get(best.1)?, best.2, best.0 >= ON))
    }

    /// A vertex on the garment where the lap above has the point `along` mm down the centre and
    /// `depth` mm into the piece: beyond the centre, below 0, it lies on the other half.
    fn vertex(&mut self, frame: &Frame<'_>, [along, depth]: [f64; 2]) -> Option<RibbonVertex> {
        let (t, share, _) = self.find(frame.piece.mesh, frame.point(along, depth.abs()))?;
        let copy = frame.copy_above() != (depth < 0.0);
        on_half(&frame.piece, copy, t, share)
    }

    /// The topstitching of `fly`, on the half of `piece` that lies over.
    fn topstitch(&mut self, piece: ButtonedPiece<'_>, fly: &GarmentFly, out: &mut WornButtons) {
        let (line, mesh) = (&fly.stitch, piece.mesh);
        let around = DVec2::splat(STITCH_HALF_MM);
        let (min, max) = line
            .iter()
            .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(min, max), &p| {
                (min.min(p - around), max.max(p + around))
            });
        self.near.clear();
        self.last = 0;
        let triangles = mesh.triangles.iter().take(mesh.first_half as usize);
        self.near.extend(triangles.filter(|t| {
            let [a, b, c] = t.map(|v| mesh.rest[v as usize]);
            a.min(b).min(c).cmple(max).all() && a.max(b).max(c).cmpge(min).all()
        }));
        let length: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
        if length <= STITCH_STEP_MM {
            return;
        }
        let steps = count(length / STITCH_STEP_MM);
        let first = out.vertices.len();
        for i in 0..=steps {
            let along = length * f64::from(i) / f64::from(steps);
            // The way it goes there, over a step: its bend is made of short segments.
            let [before, at, after] = [-0.5, 0.0, 0.5]
                .map(|k| on_line(line, (along + k * STITCH_STEP_MM).clamp(0.0, length)));
            let across = (after - before).normalize_or_zero().perp();
            for off in [-STITCH_HALF_MM, 0.0, STITCH_HALF_MM] {
                let found = self.find(mesh, at + across * off);
                let Some(v) = found.and_then(|(t, s, _)| on_half(&piece, fly.over_is_copy, t, s))
                else {
                    out.vertices.truncate(first);
                    return;
                };
                out.vertices.push(RibbonVertex {
                    lift_mm: STITCH_LIFT_MM,
                    on: [narrow(off), narrow(along)],
                    half_mm: TOPSTITCH,
                    ..v
                });
            }
        }
        weave(first, 3, steps, &mut out.indices);
    }

    /// The buttonhole from `inside`, in the piece, to `beyond` the centre, on the half above.
    fn hole(&mut self, frame: &Frame<'_>, [inside, beyond]: [DVec2; 2], out: &mut WornButtons) {
        let from = beyond - frame.top;
        let to = inside - frame.top;
        let along = from.dot(frame.down);
        let [from, to] = [from, to].map(|p| p.dot(frame.inside));
        let half = 0.5 * (to - from);
        let ends = [from - HOLE_HALF_MM, to + HOLE_HALF_MM];
        let steps = count((ends[1] - ends[0]) / HOLE_STEP_MM);
        let first = out.vertices.len();
        for i in 0..=steps {
            let depth = ends[0] + (ends[1] - ends[0]) * f64::from(i) / f64::from(steps);
            for across in [-HOLE_HALF_MM, 0.0, HOLE_HALF_MM] {
                let Some(v) = self.vertex(frame, [along + across, depth]) else {
                    out.vertices.truncate(first);
                    return;
                };
                out.vertices.push(RibbonVertex {
                    lift_mm: HOLE_LIFT_MM,
                    on: [narrow(depth - from - half), narrow(across)],
                    half_mm: narrow(half),
                    ..v
                });
            }
        }
        weave(first, 3, steps, &mut out.indices);
    }

    /// The edge of the lap above, from border to border of the half below: the lap is the mirror
    /// of the piece, and ends where that does.
    fn edge(&mut self, frame: &Frame<'_>, lap: &GarmentLap, out: &mut WornButtons) {
        let e = lap_mm(lap.button_mm);
        let line = frame.piece.mesh.edge(lap.edge as usize);
        let [Some(&a), Some(&b)] = [line.first(), line.last()] else {
            return;
        };
        let length = frame.piece.mesh.rest[a as usize].distance(frame.piece.mesh.rest[b as usize]);
        let mut inside = |along: f64| {
            let found = self.find(frame.piece.mesh, frame.point(along, e));
            found.is_some_and(|f| f.2)
        };
        // From the middle to either end: the border may rise or fall away from the centre.
        let mut end = |way: f64| {
            let mut near = 0.5 * length;
            if !inside(near) {
                return None;
            }
            let mut far = near;
            while inside(far) {
                near = far;
                far += way * EDGE_STEP_MM;
            }
            for _ in 0..8 {
                let middle = f64::midpoint(near, far);
                if inside(middle) {
                    near = middle;
                } else {
                    far = middle;
                }
            }
            Some(near)
        };
        let (Some(top), Some(bottom)) = (end(-1.0), end(1.0)) else {
            return;
        };
        let steps = count((bottom - top) / EDGE_STEP_MM);
        let first = out.vertices.len();
        for i in 0..=steps {
            let along = top + (bottom - top) * f64::from(i) / f64::from(steps);
            for [from_edge, lift_mm] in EDGE_ROWS {
                // Never past the centre, where the garment is one layer to the eye.
                let from_edge = f64::from(from_edge).min(e);
                let Some(v) = self.vertex(frame, [along, (from_edge - e).min(-1e-9)]) else {
                    out.vertices.truncate(first);
                    return;
                };
                out.vertices.push(RibbonVertex {
                    lift_mm,
                    on: [narrow(from_edge), narrow(along - top + 1.0)],
                    ..v
                });
            }
        }
        weave(first, EDGE_ROWS.len(), steps, &mut out.indices);
    }
}

/// A vertex at `share` of the corners `t` of the flat piece, on its mirrored copy or not; `None` if
/// it has none.
fn on_half(
    piece: &ButtonedPiece<'_>,
    copy: bool,
    t: [u32; 3],
    share: [f64; 3],
) -> Option<RibbonVertex> {
    let base = if copy { piece.copy? } else { piece.first };
    let fabric = &piece.mesh.fabric;
    let each = t.iter().zip(share);
    let mut rest: DVec2 = each.map(|(&v, w)| fabric[v as usize] * w).sum();
    if copy {
        rest.x = -rest.x;
    }
    Some(RibbonVertex {
        at: t.map(|v| base + v),
        share: share.map(narrow),
        piece: piece.piece,
        rest: rest.to_array().map(narrow),
        ..RibbonVertex::default()
    })
}

/// The point `along` mm down `line`; its last one beyond.
fn on_line(line: &[DVec2], mut along: f64) -> DVec2 {
    for w in line.windows(2) {
        let long = w[0].distance(w[1]);
        if along <= long && long > 0.0 {
            return w[0].lerp(w[1], along / long);
        }
        along -= long;
    }
    line.last().copied().unwrap_or_default()
}

/// Where the lap is on the flat piece and which half is above; `None` for an edge of no length, or
/// a piece without a copy.
fn frame<'a>(piece: ButtonedPiece<'a>, lap: &GarmentLap) -> Option<Frame<'a>> {
    let mesh = piece.mesh;
    let line = mesh.edge(lap.edge as usize);
    let [a, b] = [*line.first()?, *line.last()?].map(|v| mesh.rest[v as usize]);
    let (top, bottom) = if lap.downward { (a, b) } else { (b, a) };
    let down = (bottom - top).try_normalize()?;
    // Towards the cloth: the piece is on one side of its centre.
    let side: f64 = mesh.rest.iter().map(|&p| down.perp_dot(p - top)).sum();
    let inside = down.perp() * side.signum();
    let x: f32 = piece.posed.iter().map(|p| p[0]).sum();
    let copy = piece.copy?;
    // The body looks at +z: the right of the wearer is at -x.
    let (above, below) = if x > 0.0 {
        (copy, piece.first)
    } else {
        (piece.first, copy)
    };
    Some(Frame {
        piece,
        top,
        down,
        inside,
        above,
        below,
    })
}

/// The button at `at`, a point of the flat piece on the centre.
fn button(frame: &Frame<'_>, lap: &GarmentLap, at: DVec2) -> Option<WornButton> {
    let rest = &frame.piece.mesh.rest;
    let place = |v: u32| (rest[v as usize] - frame.top).dot(frame.down);
    let along = (at - frame.top).dot(frame.down);
    let line = frame.piece.mesh.edge(lap.edge as usize);
    let off = |w: &[u32]| {
        let (a, b) = (place(w[0]), place(w[1]));
        (a.min(b) - along).max(along - a.max(b))
    };
    let segment = line
        .windows(2)
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .map(|w| {
            if lap.downward {
                [w[0], w[1]]
            } else {
                [w[1], w[0]]
            }
        })?;
    let [a, b] = segment.map(place);
    let t = narrow(((along - a) / (b - a).max(1e-6)).clamp(0.0, 1.0));
    let [up, down] = segment;
    Some(WornButton {
        at: [
            frame.above + up,
            frame.above + down,
            frame.below + up,
            frame.below + down,
        ],
        share: [0.5 * (1.0 - t), 0.5 * t, 0.5 * (1.0 - t), 0.5 * t],
        size_mm: narrow(lap.button_mm),
    })
}

/// Makes `stiff` at least [`LAP_TIMES`] on both halves within the lap: for the share of every
/// vertex that is in it, as [`super::trim::stiffness`].
fn stiffen(frame: &Frame<'_>, lap: &GarmentLap, step_mm: f32, stiff: &mut [f32]) {
    let e = narrow(lap_mm(lap.button_mm));
    for (v, &p) in (0..).zip(&frame.piece.mesh.rest) {
        let d = narrow((p - frame.top).dot(frame.inside)).max(0.0);
        let times = 1.0 + (LAP_TIMES - 1.0) * strip(REACH_MM - d, REACH_MM, e, step_mm);
        for half in [frame.above, frame.below] {
            if let Some(own) = stiff.get_mut((half + v) as usize) {
                *own = own.max(times);
            }
        }
    }
}

/// The triangles of a ribbon of `rows` vertices a line and `steps` steps, from vertex `first` on.
fn weave(first: usize, rows: usize, steps: u32, indices: &mut Vec<u32>) {
    let small = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let (first, rows) = (small(first), small(rows));
    for line in 0..steps {
        for row in 0..rows - 1 {
            let a = first + line * rows + row;
            let [b, c, d] = [a + 1, a + rows, a + rows + 1];
            indices.extend([a, b, d, a, d, c]);
        }
    }
}

/// The shares of the corners `t` at `p`; far below 0 for a triangle of no area.
fn shares([a, b, c]: [DVec2; 3], at: DVec2) -> [f64; 3] {
    let (ab, ac, ap) = (b - a, c - a, at - a);
    let area = ab.perp_dot(ac);
    if area.abs() < 1e-9 {
        return [f64::NEG_INFINITY; 3];
    }
    let [second, third] = [ap.perp_dot(ac) / area, ab.perp_dot(ap) / area];
    [1.0 - second - third, second, third]
}

/// How many steps `x` is, rounded up: at least 1.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few hundred
fn count(x: f64) -> u32 {
    x.ceil().clamp(1.0, 1e4) as u32
}

#[allow(clippy::cast_possible_truncation)] // f64 → f32 is the point
fn narrow(x: f64) -> f32 {
    x as f32
}
