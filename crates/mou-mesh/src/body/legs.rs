//! The legs of a garment with ease: cloth does not follow the knee, the calf
//! and the folds of the groin at a constant distance. It falls straight past
//! the first two and lies across the others.
//!
//! [`apply_ease`](super::ease::apply_ease) stands the working surface off
//! the body by the same length all over. On a leg that is a stocking, only
//! looser: a leg traced on it is flattened to sides that go in at the knee
//! and out at the calf, and however wide its hem is opened afterwards
//! (`mou_pattern::spread` turns the sides as stiff pieces) the garment has
//! a corner at the knee, of 15 to 25 degrees worn. [`apply_legs`] moves the
//! legs of that surface **outwards only**, to those of a pair of trousers
//! (D164, `docs/plans/M7-capi-note.md`, "Terzo giro").
//!
//! # The straight leg
//!
//! For each leg, between a level just above the crotch
//! ([`LEG_ABOVE_CROTCH_MM`]) and one just above the foot ([`LEG_BOTTOM`]):
//!
//! - its **axis** is the straight line from the middle of the top section
//!   to the middle of the bottom one: the legs of the body stand apart;
//! - each of [`LEG_RINGS`] level sections of the half of the body becomes
//!   its convex hull, read in the directions of the lattice of
//!   [`form`](super::form) round the axis;
//! - in each direction the radii make a profile down the leg. The cloth
//!   **hangs from the calf**: at the bottom the profile is as far out as
//!   anywhere below [`LEG_CALF`]. The leg is the least **concave** profile
//!   above it, the upper convex hull of its points (one monotone chain,
//!   Andrew 1979): a string pulled taut from the hip to the hem, that
//!   touches the body only where the body sticks out. Straight strings
//!   round a straight axis are near a cone, a surface that flattens without
//!   strain, and its sides are straight on the table.
//!
//! Under the bottom level the surface goes back to the body over the top of
//! the foot, down to [`LEG_FOOT`]. Between the thighs, where the direction
//! away from the axis is across the middle of the body, a vertex moves less
//! the nearer it is to the middle ([`LEG_MIDDLE_MM`]), and one on it does
//! not move.
//!
//! # The groin
//!
//! In front of the crotch the body has folds, between the thighs and the
//! belly, sharper than a cloth can follow: traced into them a piece has
//! cloth to spare that is caught there when it is worn, and the garment,
//! which starts 2 mm outside this surface, starts across itself (up to 30
//! pairs of triangles). [`GROIN_ROUNDS`] times, each vertex there goes to
//! the mean of its neighbours **if that is further out**: hollows fill and
//! nothing else moves, the flow that smooths a surface (Taubin, "A signal
//! processing approach to fair surface design", 1995, its first half) kept
//! to one side. One round leaves a dimple beside the seam; from five to sixty the
//! garment is nearly the same.
//!
//! # How much
//!
//! At no ease a garment is a second skin and nothing moves; both parts are
//! done in proportion to the ease up to [`LEG_FULL_EASE_MM`], so that the
//! drag of the ease has no jump.
//!
//! # Guarantees
//!
//! A pure function of the positions, with `+ − × ÷ √` alone. The left leg
//! is computed and the right one is written as its mirror image, vertex by
//! vertex, to the bit. A vertex above the groin is not touched, bit for bit,
//! nor is any at no ease. Nothing is allocated once the workspace has been
//! used with the stencil.

// x and z are the level coordinates, a and b the ends of an edge.
#![allow(clippy::many_single_char_names)]

use glam::{DVec2, Vec3A};

use super::asset::BodyAsset;
use super::form::{
    Direction, FORM_DIRECTIONS, between_directions, direction, index_u32, ring_hull, sample_hull,
    smoothstep, turn,
};
use super::mirror::pair_vertices;
use super::refs::LandmarkKey;
use crate::ids::VertexId;
use crate::topology::Topology;

/// The straight leg starts this far above the crotch, mm. From 20 mm under it
/// the back of the reference trousers pulls by 11.6% at size 54 (the fold
/// under the seat is still on the leg), from 30 mm above it the front by 13.2%.
pub const LEG_ABOVE_CROTCH_MM: f64 = 5.0;

/// The level the leg goes straight down to, as a share of the height of the
/// crotch: 95 mm from the ground on the body of size 44, above the foot.
pub const LEG_BOTTOM: f64 = 0.13;

/// Under this share of the height of the crotch nothing moves: the foot.
pub const LEG_FOOT: f64 = 0.09;

/// Where the calf begins, under the knee, as a share of the height of the
/// crotch: the hem is as far out as anything below it. With the knee too the
/// hem is 40 mm wider.
pub const LEG_CALF: f64 = 0.45;

/// Above the crotch a vertex closer than this to the middle of the body, mm,
/// moves less the closer it is...
pub const LEG_MIDDLE_MM: f64 = 40.0;

/// ... and under it as well, less and less, down to this far, mm, where the
/// legs are two.
const LEG_PARTED_MM: f64 = 60.0;

/// How many times the hollows of the groin are filled.
pub const GROIN_ROUNDS: usize = 8;

/// The groin: up to so far above the crotch, below it and from the middle of
/// the body, mm, fading over the last [`GROIN_FADE_MM`].
const GROIN_ABOVE_MM: f64 = 80.0;
const GROIN_BELOW_MM: f64 = 60.0;
const GROIN_ACROSS_MM: f64 = 80.0;
const GROIN_FADE_MM: f64 = 40.0;

/// The ease from which the leg is filled in full, mm.
pub const LEG_FULL_EASE_MM: f32 = 5.0;

/// Level sections of a leg.
pub const LEG_RINGS: usize = 64;

/// On the neutral body, the edges and the vertices looked at are those this
/// far around the span, mm: on another body the levels are elsewhere.
const MARGIN_MM: f64 = 120.0;

/// Room for the points of the sections, in multiples of those of the
/// neutral body.
const SECTION_ROOM: usize = 4;

/// The fixed data of the legs of a body. Built once, when it is loaded.
#[derive(Debug, Clone, PartialEq)]
pub struct LegStencil {
    vertex_count: usize,
    /// The crotch: three vertices and their weights.
    crotch: [(u32, f64); 3],
    /// The edges of the left leg (`x > 0`).
    edges: Vec<[u32; 2]>,
    /// The vertices of the left leg that may move, each with its mirror image.
    vertices: Vec<[u32; 2]>,
    /// The vertices of the groin (`x ≥ 0`), each with its mirror image (itself
    /// in the middle). Those round vertex `k` are
    /// `ring[ring_start[k]..ring_start[k + 1]]`.
    groin: Vec<[u32; 2]>,
    ring_start: Vec<u32>,
    ring: Vec<u32>,
    directions: Vec<Direction>,
    section_points: usize,
}

/// The working memory of [`apply_legs`].
#[derive(Debug, Clone, Default)]
pub struct LegWorkspace {
    found: Vec<(u32, f64, f64)>,
    start: Vec<u32>,
    cursor: Vec<u32>,
    x: Vec<f64>,
    z: Vec<f64>,
    order: Vec<u32>,
    hull: Vec<u32>,
    /// Ring by ring, the radius in each direction, mm.
    radius: Vec<f64>,
    chain: Vec<DVec2>,
    /// The vertices of the groin after a round.
    filled: Vec<Vec3A>,
}

/// The levels of the legs of a body.
#[derive(Debug, Clone, Copy)]
struct Span {
    foot: f64,
    bottom: f64,
    calf: f64,
    top: f64,
}

impl Span {
    /// `None` if the heights are no legs.
    fn new(crotch: f64) -> Option<Self> {
        let span = Self {
            foot: LEG_FOOT * crotch,
            bottom: LEG_BOTTOM * crotch,
            calf: LEG_CALF * crotch,
            top: crotch + LEG_ABOVE_CROTCH_MM,
        };
        (crotch.is_finite() && span.top > 0.0 && crotch > 0.0).then_some(span)
    }

    #[allow(clippy::cast_precision_loss)]
    fn step(&self) -> f64 {
        (self.top - self.bottom) / (LEG_RINGS - 1) as f64
    }

    #[allow(clippy::cast_precision_loss)]
    fn level(&self, ring: usize) -> f64 {
        self.bottom + self.step() * ring as f64
    }
}

impl LegStencil {
    /// The legs of `asset`; `None` if it has no crotch or is not its own
    /// mirror image: its garments then follow the body as far as the ground.
    pub fn new(asset: &BodyAsset) -> Option<Self> {
        let (topo, pos) = (&asset.topology, asset.neutral.as_slice());
        let point = asset.refs.landmark(LandmarkKey::Crotch)?;
        let [u, v] = point.uv.map(f64::from);
        let corners = topo.face_vertices(point.face);
        let weights = [1.0 - u - v, u, v];
        let crotch = [0, 1, 2].map(|k| (corners[k].0, weights[k]));
        Self::build(topo, pos, crotch)
    }

    fn build(topo: &Topology, neutral: &[Vec3A], crotch: [(u32, f64); 3]) -> Option<Self> {
        let twins = pair_vertices(topo, neutral).ok()?;
        let span = Span::new(crotch_height(&crotch, neutral))?;
        let left = |v: u32| {
            let p = neutral[v as usize];
            let y = f64::from(p.y);
            p.x > 0.0 && y > span.foot - MARGIN_MM && y < span.top + MARGIN_MM
        };
        let edges: Vec<[u32; 2]> = topo
            .edges()
            .map(|edge| topo.edge_vertices(edge).map(|v| v.0))
            .filter(|ends| ends.iter().all(|&v| left(v)))
            .collect();
        let vertices: Vec<[u32; 2]> = (0..topo.vertex_count())
            .filter(|&v| left(v))
            .map(|v| [v, twins[v as usize]])
            .collect();
        let crotch_y = crotch_height(&crotch, neutral);
        let (mut groin, mut ring_start, mut ring) = (Vec::new(), vec![0], Vec::new());
        for v in 0..topo.vertex_count() {
            let p = neutral[v as usize];
            let up = f64::from(p.y) - crotch_y;
            if p.x < 0.0
                || f64::from(p.x) > GROIN_ACROSS_MM + MARGIN_MM
                || up.abs() > 2.0 * MARGIN_MM
            {
                continue;
            }
            groin.push([v, twins[v as usize]]);
            ring.extend(topo.outgoing(VertexId(v)).map(|h| topo.dest(h).0));
            ring_start.push(index_u32(ring.len()));
        }
        let mut stencil = Self {
            vertex_count: neutral.len(),
            crotch,
            edges,
            vertices,
            groin,
            ring_start,
            ring,
            directions: (0..FORM_DIRECTIONS).map(direction).collect(),
            section_points: 0,
        };
        let mut ws = LegWorkspace::default();
        ws.sections(&stencil, neutral, span);
        stencil.section_points = ws.found.len();
        ws.rows(&stencil, span)?;
        Some(stencil)
    }
}

fn crotch_height(crotch: &[(u32, f64); 3], pos: &[Vec3A]) -> f64 {
    crotch
        .iter()
        .map(|&(v, w)| w * f64::from(pos[v as usize].y))
        .sum()
}

/// The axis of a leg: `(x, z)` at the bottom level and at the top one.
#[derive(Debug, Clone, Copy)]
struct Axis {
    bottom: DVec2,
    top: DVec2,
}

impl Axis {
    /// `up`: 0 at the bottom level, 1 at the top.
    fn at(&self, up: f64) -> DVec2 {
        self.bottom + (self.top - self.bottom) * up
    }
}

impl LegWorkspace {
    fn fit(&mut self, stencil: &LegStencil) {
        let room = SECTION_ROOM * stencil.section_points;
        let more = |len: usize| room.saturating_sub(len);
        self.found.reserve(more(self.found.len()));
        self.x.reserve(more(self.x.len()));
        self.z.reserve(more(self.z.len()));
        self.order.clear();
        self.order.reserve(room);
        self.hull.clear();
        self.hull.reserve(2 * room + 2);
        self.chain.clear();
        self.chain.reserve(LEG_RINGS);
        self.radius.resize(LEG_RINGS * FORM_DIRECTIONS, 0.0);
        self.filled.clear();
        self.filled.reserve(stencil.groin.len());
    }

    /// Where the edges of the left leg cross each level, ring by ring.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn sections(&mut self, stencil: &LegStencil, pos: &[Vec3A], span: Span) {
        self.found.clear();
        self.start.clear();
        self.start.resize(LEG_RINGS + 1, 0);
        for &[a, b] in &stencil.edges {
            let (a, b) = (pos[a as usize], pos[b as usize]);
            let (ya, yb) = (f64::from(a.y), f64::from(b.y));
            let (low, high) = (ya.min(yb), ya.max(yb));
            let first = ((low - span.bottom) / span.step() - 1.0).max(0.0) as usize;
            for ring in first..LEG_RINGS {
                let level = span.level(ring);
                if level >= high {
                    break;
                }
                if level < low {
                    continue;
                }
                let t = (level - ya) / (yb - ya);
                let lerp = |a: f32, b: f32| f64::from(a) + (f64::from(b) - f64::from(a)) * t;
                self.found
                    .push((index_u32(ring), lerp(a.x, b.x) + 0.0, lerp(a.z, b.z) + 0.0));
                self.start[ring + 1] += 1;
            }
        }
        for ring in 0..LEG_RINGS {
            self.start[ring + 1] += self.start[ring];
        }
        self.cursor.clear();
        self.cursor.extend_from_slice(&self.start);
        self.x.resize(self.found.len(), 0.0);
        self.z.resize(self.found.len(), 0.0);
        for &(ring, x, z) in &self.found {
            let slot = self.cursor[ring as usize] as usize;
            self.cursor[ring as usize] += 1;
            self.x[slot] = x;
            self.z[slot] = z;
        }
    }

    /// The middle of the box of a ring; `None` if it has no points.
    fn middle(&self, ring: usize) -> Option<DVec2> {
        let points = self.start[ring] as usize..self.start[ring + 1] as usize;
        let (mut low, mut high) = (DVec2::MAX, DVec2::MIN);
        for (&x, &z) in self.x[points.clone()].iter().zip(&self.z[points]) {
            low = low.min(DVec2::new(x, z));
            high = high.max(DVec2::new(x, z));
        }
        (low.x <= high.x).then(|| (low + high) * 0.5)
    }

    /// The hull of every section, sampled round the axis; `None` if the axis
    /// is not inside all of them.
    #[allow(clippy::cast_precision_loss)]
    fn rows(&mut self, stencil: &LegStencil, span: Span) -> Option<Axis> {
        debug_assert!(span.step() > 0.0);
        let axis = Axis {
            bottom: self.middle(0)?,
            top: self.middle(LEG_RINGS - 1)?,
        };
        self.radius.resize(LEG_RINGS * FORM_DIRECTIONS, 0.0);
        for ring in 0..LEG_RINGS {
            let (first, end) = (self.start[ring] as usize, self.start[ring + 1] as usize);
            let c = axis.at(ring as f64 / (LEG_RINGS - 1) as f64);
            // `+ 0.0`: a −0.0 would break the order the hull relies on.
            for (x, z) in self.x[first..end].iter_mut().zip(&mut self.z[first..end]) {
                *x = *x - c.x + 0.0;
                *z = *z - c.y + 0.0;
            }
            ring_hull(
                &self.x,
                &self.z,
                first,
                end,
                &mut self.order,
                &mut self.hull,
            );
            let row = &mut self.radius[ring * FORM_DIRECTIONS..(ring + 1) * FORM_DIRECTIONS];
            let directions = &stencil.directions;
            let round = sample_hull(
                &self.x,
                &self.z,
                0.0,
                &self.hull,
                directions,
                |j, _, reach| row[j] = reach * directions[j].len,
            );
            if !round {
                return None;
            }
        }
        Some(axis)
    }

    /// The taut profile of every direction: see the [module docs](self).
    #[allow(clippy::cast_precision_loss)]
    fn columns(&mut self, span: Span) {
        for j in 0..FORM_DIRECTIONS {
            let at = |ring: usize| ring * FORM_DIRECTIONS + j;
            for ring in 1..LEG_RINGS {
                if span.level(ring) > span.calf {
                    break;
                }
                self.radius[j] = self.radius[j].max(self.radius[at(ring)]);
            }
            // The upper hull of the points (ring, radius).
            self.chain.clear();
            for ring in 0..LEG_RINGS {
                let p = DVec2::new(ring as f64, self.radius[at(ring)]);
                while let [.., a, b] = self.chain[..] {
                    if turn(a, b, p) < 0.0 {
                        break;
                    }
                    self.chain.pop();
                }
                self.chain.push(p);
            }
            let mut k = 0;
            for ring in 0..LEG_RINGS {
                let x = ring as f64;
                while k + 2 < self.chain.len() && self.chain[k + 1].x <= x {
                    k += 1;
                }
                let (a, b) = (self.chain[k], self.chain[k + 1]);
                let taut = a.y + (b.y - a.y) * ((x - a.x) / (b.x - a.x));
                self.radius[at(ring)] = self.radius[at(ring)].max(taut);
            }
        }
    }

    /// The radius of the leg in the direction of `d` at the ring place `up`
    /// (0 the bottom), mm. Between two directions the reciprocal of the
    /// radius on the diamond is interpolated: the chord (see `form`).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    #[allow(clippy::cast_precision_loss)]
    fn read(&self, stencil: &LegStencil, d: DVec2, up: f64) -> f64 {
        let ring = (up.max(0.0) as usize).min(LEG_RINGS - 2);
        let t = (up - ring as f64).clamp(0.0, 1.0);
        let (j, next, turn) = between_directions(d.x, d.y);
        let per_mm = d.length() / (d.x.abs() + d.y.abs());
        let row = |ring: usize| {
            let reach =
                |j: usize| self.radius[ring * FORM_DIRECTIONS + j] / stencil.directions[j].len;
            let (a, b) = (1.0 / reach(j), 1.0 / reach(next));
            per_mm / (a + (b - a) * turn)
        };
        let (a, b) = (row(ring), row(ring + 1));
        a + (b - a) * t
    }
}

/// How much of the leg an ease of `ease_mm` fills, in `[0, 1]`.
pub fn leg_amount(ease_mm: f32) -> f32 {
    if ease_mm.is_nan() {
        return 0.0;
    }
    (ease_mm / LEG_FULL_EASE_MM).clamp(0.0, 1.0)
}

/// Moves the legs of `surface` (the surface with the ease, `normals` those of
/// the one under it) out to those of a garment, `amount` of the way (`[0, 1]`,
/// [`leg_amount`]). Returns the largest move of the straight leg, mm: 0 if
/// nothing moved. See the [module docs](self).
///
/// # Panics
/// If `surface` or `normals` do not have one entry per vertex of the body.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub fn apply_legs(
    stencil: &LegStencil,
    amount: f32,
    ws: &mut LegWorkspace,
    normals: &[Vec3A],
    surface: &mut [Vec3A],
) -> f32 {
    let n = stencil.vertex_count;
    assert_eq!(surface.len(), n, "one position per vertex");
    assert_eq!(normals.len(), n, "one normal per vertex");
    if amount.is_nan() || amount <= 0.0 {
        return 0.0;
    }
    let crotch = crotch_height(&stencil.crotch, surface);
    let Some(span) = Span::new(crotch) else {
        return 0.0;
    };
    ws.fit(stencil);
    ws.sections(stencil, surface, span);
    let Some(axis) = ws.rows(stencil, span) else {
        return 0.0;
    };
    ws.columns(span);
    let amount = f64::from(amount.min(1.0));
    let mut most = 0.0_f32;
    for &[v, twin] in &stencil.vertices {
        let p = surface[v as usize];
        let y = f64::from(p.y);
        if y >= span.top || y <= span.foot {
            continue;
        }
        let up = ((y - span.bottom) / (span.top - span.bottom)).max(0.0);
        let d = DVec2::new(f64::from(p.x), f64::from(p.z)) - axis.at(up);
        let r = d.length();
        if r <= 0.0 {
            continue;
        }
        let out = ws.read(stencil, d, up * (LEG_RINGS - 1) as f64) - r;
        let foot = smoothstep((y - span.foot) / (span.bottom - span.foot));
        let aside = smoothstep(f64::from(p.x) / LEG_MIDDLE_MM);
        let parted = ((crotch - y) / LEG_PARTED_MM).clamp(0.0, 1.0);
        let free = aside + (1.0 - aside) * parted;
        let lift = d * (amount * foot * free * out.max(0.0) / r);
        let lift = Vec3A::new(lift.x as f32, 0.0, lift.y as f32);
        if lift == Vec3A::ZERO {
            continue;
        }
        most = most.max(lift.length());
        set_both(surface, [v, twin], p + lift);
    }
    fill_groin(stencil, amount, crotch, &mut ws.filled, normals, surface);
    most
}

/// Puts vertex `v` at `p` and its mirror image at the mirror image of `p`.
fn set_both(surface: &mut [Vec3A], [v, twin]: [u32; 2], p: Vec3A) {
    surface[twin as usize] = Vec3A::new(-p.x, p.y, p.z);
    // Last: a vertex in the middle is its own mirror image.
    surface[v as usize] = p;
}

/// Fills the hollows of the groin: see the [module docs](self).
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn fill_groin(
    stencil: &LegStencil,
    amount: f64,
    crotch: f64,
    filled: &mut Vec<Vec3A>,
    normals: &[Vec3A],
    surface: &mut [Vec3A],
) {
    let near = |far: f64| smoothstep(far / GROIN_FADE_MM);
    for _ in 0..GROIN_ROUNDS {
        filled.clear();
        for (&[v, _], ends) in stencil.groin.iter().zip(stencil.ring_start.windows(2)) {
            let p = surface[v as usize];
            let up = f64::from(p.y) - crotch;
            let much = amount
                * near(GROIN_ABOVE_MM - up)
                * near(GROIN_BELOW_MM + up)
                * near(GROIN_ACROSS_MM - f64::from(p.x));
            let ring = &stencil.ring[ends[0] as usize..ends[1] as usize];
            let sum: Vec3A = ring.iter().map(|&u| surface[u as usize]).sum();
            let normal = normals[v as usize];
            let out = (sum / ring.len() as f32 - p).dot(normal);
            let mut to = p;
            if much > 0.0 && out > 0.0 {
                to += normal * (out * much as f32);
            }
            // The two halves never meet: a vertex goes at most half of its way to the
            // middle in a round, and one in the middle stays there.
            to.x = to.x.max(0.5 * p.x);
            if p.x == 0.0 {
                to.x = p.x;
            }
            filled.push(to);
        }
        for (&ends, &to) in stencil.groin.iter().zip(filled.iter()) {
            #[allow(clippy::float_cmp)]
            if to != surface[ends[0] as usize] {
                set_both(surface, ends, to);
            }
        }
    }
}
