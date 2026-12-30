//! Several sheets as one garment for the tests of the contact of cloth on cloth (AC-T02), and
//! the scenes of the plan: two sheets stacked, a sheet on a sloping sheet, a strip folded in
//! a U, the "book", a sheet thrown at another, two ridges that cross. The GPU pass is
//! checked on the same scenes (AC-T06).
//!
//! The test that uses it declares `mod cpu_common;` first.

#![allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation
)]

use std::ops::Range;

use glam::{DVec2, DVec3, Vec3};
use mou_sim::cpu::{Cloth, ClothBuffers, Collider, Csr, Fabric, Link, Settings, State, Uniforms};
use mou_sim::cross::{CrossWork, crossings, weld_classes};
use mou_sim::touch::{
    Contact, EDGE_RINGS, Near, SKIP_RINGS, TouchTuning, TouchUniforms, gap, refresh_tuned,
    skip_rows, step, touch_tuned,
};

use crate::cpu_common::{Diagonals, Sheet};

/// Sheets being put together: each keeps its own paper, they share nothing.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub uv: Vec<DVec2>,
    pub tris: Vec<u32>,
    pub place: Vec<Vec3>,
    /// The vertices and the triangles of each sheet.
    pub sheets: Vec<(Range<usize>, Range<usize>)>,
}

impl Scene {
    /// Adds a mesh with the paper `uv`, placed at `place`. Returns its first vertex.
    pub fn add(&mut self, uv: &[DVec2], tris: &[u32], place: &[Vec3]) -> usize {
        assert_eq!(uv.len(), place.len());
        let first = self.uv.len();
        let first_tri = self.tris.len() / 3;
        self.uv.extend_from_slice(uv);
        self.place.extend_from_slice(place);
        self.tris.extend(tris.iter().map(|&v| v + first as u32));
        self.sheets
            .push((first..self.uv.len(), first_tri..first_tri + tris.len() / 3));
        first
    }

    /// Adds a sheet whose paper is its lattice.
    pub fn add_sheet(&mut self, sheet: &Sheet, place: &[Vec3]) -> usize {
        self.add(&sheet.xy, &sheet.tris, place)
    }

    /// The garment: buffers, welded classes, exclusions, an empty list and the uniforms of
    /// the contact as decided.
    pub fn rig(self, links: &[Link], fabric: &Fabric) -> Rig {
        let buffers =
            ClothBuffers::build(&self.uv, &self.tris, links).expect("few colours on a lattice");
        let n = self.uv.len();
        buffers
            .view()
            .check(n, &mut Vec::new())
            .expect("the builders make a valid cloth");
        let mut weld = Vec::new();
        weld_classes(n, &buffers.links, &mut weld);
        let (mut skip_offsets, mut skip_entries) = (Vec::new(), Vec::new());
        skip_rows(
            &buffers.view(),
            &weld,
            SKIP_RINGS,
            &mut skip_offsets,
            &mut skip_entries,
        );
        let uniforms = TouchUniforms::new(fabric, &buffers.view());
        // The classes are there for the lever that reads them; nothing else does.
        let mut near = Near::new(n);
        near.weld(&weld);
        Rig {
            buffers,
            place: self.place,
            sheets: self.sheets,
            weld,
            skip_offsets,
            skip_entries,
            near,
            uniforms,
            tuning: TouchTuning::OFF,
            work: CrossWork::new(),
        }
    }
}

/// A garment of several sheets with all the contact needs.
#[derive(Debug)]
pub struct Rig {
    pub buffers: ClothBuffers,
    pub place: Vec<Vec3>,
    pub sheets: Vec<(Range<usize>, Range<usize>)>,
    pub weld: Vec<u32>,
    pub skip_offsets: Vec<u32>,
    pub skip_entries: Vec<u32>,
    pub near: Near,
    pub uniforms: TouchUniforms,
    /// The contact as specified, unless a test says otherwise.
    pub tuning: TouchTuning,
    pub work: CrossWork,
}

impl Rig {
    /// At rest where the sheets were placed.
    pub fn state(&self) -> State {
        State::new(&self.place, &self.buffers.inv_area)
    }

    pub fn cloth(&self) -> Cloth<'_> {
        self.buffers.view()
    }

    pub fn skip(&self) -> Csr<'_> {
        Csr {
            offsets: &self.skip_offsets,
            entries: &self.skip_entries,
        }
    }

    /// Variant V3: the edges are watched from now on and their contact is on.
    pub fn with_edges(self) -> Self {
        self.with_edges_at(EDGE_RINGS)
    }

    /// [`Rig::with_edges`] with `rings` rings left out round the ends of an edge.
    pub fn with_edges_at(mut self, rings: u32) -> Self {
        self.near
            .watch_edges(&self.buffers.view(), &self.weld, rings);
        self.tuning.edges = true;
        self
    }

    /// The index of the edge between vertices `a` and `b` in the list of the edges.
    pub fn edge(&self, a: usize, b: usize) -> usize {
        let ends = [a.min(b) as u32, a.max(b) as u32];
        (0..self.near.edges())
            .find(|&e| self.near.edge_ends(e) == ends)
            .expect("an edge of the garment")
    }

    /// The list made again where the garment is now, with the variations of the rig.
    pub fn refresh(&mut self, state: &State) {
        let skip = Csr {
            offsets: &self.skip_offsets,
            entries: &self.skip_entries,
        };
        refresh_tuned(
            &mut self.near,
            state,
            &self.buffers.view(),
            skip,
            &self.uniforms,
            &self.tuning,
        );
    }

    /// The pass of the contact alone, with the variations of the rig, in a substep of
    /// `settings`.
    pub fn touch(&mut self, state: &mut State, fabric: &Fabric, settings: &Settings) {
        let u = Uniforms::new(fabric, settings);
        touch_tuned(
            state,
            &self.buffers.view(),
            &mut self.near,
            &u,
            &self.uniforms,
            &self.tuning,
        );
    }

    /// One step with the list made again every `refresh` substeps; 0 is the contact off.
    pub fn step<C: Collider + ?Sized>(
        &mut self,
        state: &mut State,
        fabric: &Fabric,
        settings: &Settings,
        collider: &C,
        refresh: u32,
    ) {
        let mut contact = Contact {
            near: &mut self.near,
            skip: Csr {
                offsets: &self.skip_offsets,
                entries: &self.skip_entries,
            },
            uniforms: self.uniforms,
            refresh,
            tuning: self.tuning,
        };
        step(
            state,
            &self.buffers.view(),
            fabric,
            settings,
            collider,
            &mut contact,
        );
    }

    /// Pairs of triangles that cross, exactly (AC-T01), welded ones left out.
    pub fn crossings(&mut self, state: &State) -> u32 {
        let positions: &[[f32; 4]] = bytemuck::cast_slice(&state.pos);
        crossings(positions, &self.buffers.tris, &self.weld, &mut self.work).pairs
    }

    /// The least distance between a vertex of one of the sheets `a`, `b` and a triangle of
    /// the other, mm.
    pub fn layer_gap(&self, state: &State, a: usize, b: usize) -> f32 {
        let cloth = self.cloth();
        let mut least = f32::MAX;
        for (from, to) in [(a, b), (b, a)] {
            for v in self.sheets[from].0.clone() {
                for t in self.sheets[to].1.clone() {
                    if let Some(d) = gap(state, &cloth, v, t) {
                        least = least.min(d);
                    }
                }
            }
        }
        least
    }

    /// The least distance between a vertex that moves and a triangle it may touch (not in
    /// its exclusions), over the whole garment, mm.
    pub fn free_gap(&self, state: &State) -> f32 {
        let cloth = self.cloth();
        let skip = self.skip();
        let mut least = f32::MAX;
        for v in 0..state.len() {
            if state.pos[v].w <= 0.0 {
                continue;
            }
            let skipped = &skip.entries[skip.offsets[v] as usize..skip.offsets[v + 1] as usize];
            for t in 0..cloth.tris.len() / 3 {
                if skipped.binary_search(&(t as u32)).is_ok() {
                    continue;
                }
                if let Some(d) = gap(state, &cloth, v, t) {
                    least = least.min(d);
                }
            }
        }
        least
    }

    /// Sets the start metric of the triangles of sheet `sheet` to the one of where they
    /// were placed (D61): `JᵀJ` with `J` the map from the paper to the place, so that at
    /// growth 0 the sheet is at rest as placed and at growth 1 it wants its paper.
    pub fn start_from_place(&mut self, sheet: usize) {
        for t in self.sheets[sheet].1.clone() {
            let [p0, p1, p2] =
                [0, 1, 2].map(|k| self.place[self.buffers.tris[3 * t + k] as usize].as_dvec3());
            let (e1, e2): (DVec3, DVec3) = (p1 - p0, p2 - p0);
            let [a, b, c, d] = self.buffers.tri_rest[t].inv.map(f64::from);
            let fu = e1 * a + e2 * c;
            let fv = e1 * b + e2 * d;
            self.buffers.tri_rest[t].metric0 =
                [fu.dot(fu) as f32, fu.dot(fv) as f32, fv.dot(fv) as f32];
        }
    }

    /// Mean position of the vertices of sheet `sheet`.
    pub fn centre(&self, state: &State, sheet: usize) -> Vec3 {
        let range = self.sheets[sheet].0.clone();
        let n = range.len() as f32;
        range.map(|v| state.pos[v].truncate()).sum::<Vec3>() / n
    }
}

/// Two sheets lying one on the other on the floor `y = 0` (a [`PlaneCollider`] with the
/// normal up): the lower of `12 × 12` squares of 10 mm at the thickness of the skin,
/// `floor_gap` mm, the upper of `7 × 7` inside it, off the lattice, `lift` mm higher.
///
/// [`PlaneCollider`]: mou_sim::cpu::PlaneCollider
pub fn stacked(floor_gap: f32, lift: f32, fabric: &Fabric) -> Rig {
    stacked_of(12, 7, floor_gap, lift, fabric)
}

/// [`stacked`] with a lower sheet of `lower × lower` squares and an upper one of
/// `upper × upper`, which must be 4 squares smaller at least to lie inside it.
pub fn stacked_of(lower: usize, upper: usize, floor_gap: f32, lift: f32, fabric: &Fabric) -> Rig {
    assert!(upper + 4 <= lower);
    let lower = Sheet::new(lower, lower, 10.0, Diagonals::Alternate);
    let upper = Sheet::new(upper, upper, 10.0, Diagonals::Same);
    let mut scene = Scene::default();
    scene.add_sheet(&lower, &lower.lying(floor_gap));
    let place: Vec<Vec3> = upper
        .lying(floor_gap + lift)
        .iter()
        .map(|p| *p + Vec3::new(23.7, 0.0, -17.3))
        .collect();
    scene.add_sheet(&upper, &place);
    scene.rig(&[], fabric)
}

/// A sheet of `3 × 3` squares of 10 mm lying `lift` mm over a sheet of `long × 9` that is
/// pinned on a slope of `degrees`, with no skin: sheet 0 is the slope, sheet 1 the one that
/// may slide. Returns the rig, the state with the slope pinned and the unit vector down the
/// slope.
pub fn slope(degrees: f32, long: usize, lift: f32, fabric: &Fabric) -> (Rig, State, Vec3) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let normal = Vec3::new(sin, cos, 0.0);
    let down = Vec3::new(cos, -sin, 0.0);
    let on = |sheet: &Sheet, at: Vec3| -> Vec<Vec3> {
        sheet
            .xy
            .iter()
            .map(|p| at + down * p.x as f32 + Vec3::Z * p.y as f32)
            .collect()
    };
    let lower = Sheet::new(long, 9, 10.0, Diagonals::Alternate);
    let upper = Sheet::new(3, 3, 10.0, Diagonals::Same);
    let mut scene = Scene::default();
    scene.add_sheet(&lower, &on(&lower, Vec3::ZERO));
    scene.add_sheet(
        &upper,
        &on(&upper, normal * lift + down * 13.3 + Vec3::Z * 26.7),
    );
    let rig = scene.rig(&[], fabric);
    let mut state = rig.state();
    for v in rig.sheets[0].0.clone() {
        state.pin(v);
    }
    (rig, state, down)
}

/// A strip of `24 × 4` squares of 10 mm folded in a U on the floor `y = 0`: the first
/// 120 mm lie at `floor_gap`, then half a circle of radius `radius`, then the rest (about
/// 100 mm) comes back over the first part, `2·radius` higher. One sheet: the contact is of the strip
/// with itself.
pub fn u_fold(floor_gap: f32, radius: f32, fabric: &Fabric) -> Rig {
    const STRAIGHT_MM: f32 = 120.0;
    let strip = Sheet::new(24, 4, 10.0, Diagonals::Alternate);
    let arc = std::f32::consts::PI * radius;
    let place: Vec<Vec3> = strip
        .xy
        .iter()
        .map(|p| {
            let (s, z) = (p.x as f32, p.y as f32);
            let (x, y) = if s <= STRAIGHT_MM {
                (s, 0.0)
            } else if s <= STRAIGHT_MM + arc {
                let angle = (s - STRAIGHT_MM) / radius;
                (
                    STRAIGHT_MM + radius * angle.sin(),
                    radius - radius * angle.cos(),
                )
            } else {
                (STRAIGHT_MM - (s - STRAIGHT_MM - arc), 2.0 * radius)
            };
            Vec3::new(x, floor_gap + y, z)
        })
        .collect();
    let mut scene = Scene::default();
    scene.add_sheet(&strip, &place);
    scene.rig(&[], fabric)
}

/// Squares of the two pages of the [`book`], each way.
pub const BOOK_SQUARES: usize = 10;
/// Width at the top and height of the two pages of the [`book`], mm.
pub const BOOK_MM: f64 = 150.0;
/// Distance between the two pages of the [`book`] at the start, mm.
pub const BOOK_GAP_MM: f32 = 4.0;

/// The "book": two pages hanging from their top row, which is pinned, [`BOOK_GAP_MM`]
/// apart, sewn to each other down one side. Sheet 0 (behind, at `z = −gap/2`) is a square
/// of [`BOOK_MM`]; sheet 1 (in front) is a fan, a ring sector whose top is as long as the
/// square and whose hem is twice that, placed squashed onto the same square with the
/// start metric of that place: as the growth goes to 1 its hem doubles and has to fold.
/// It is the side seam of a flared skirt (M4-T20b). Returns the rig and the state with the
/// top rows pinned.
pub fn book(fabric: &Fabric) -> (Rig, State) {
    let n = BOOK_SQUARES;
    let pitch = BOOK_MM / n as f64;
    let page = Sheet::new(n, n, pitch, Diagonals::Alternate);
    // Row 0 is the top: the lattice hangs down from it.
    let hanging = |z: f32| -> Vec<Vec3> {
        page.xy
            .iter()
            .map(|p| Vec3::new(p.x as f32, -p.y as f32, z))
            .collect()
    };
    // The fan on the paper: radius from `BOOK_MM` to twice that, one radian wide.
    let radius0 = BOOK_MM;
    let fan: Vec<DVec2> = page
        .xy
        .iter()
        .map(|p| {
            let (angle, radius) = (p.x / radius0 - 0.5, radius0 + p.y);
            DVec2::new(radius * angle.sin(), -radius * angle.cos())
        })
        .collect();
    let mut scene = Scene::default();
    let back = scene.add_sheet(&page, &hanging(-0.5 * BOOK_GAP_MM));
    let front = scene.add(&fan, &page.tris, &hanging(0.5 * BOOK_GAP_MM));
    // The seam: column 0 of the two pages, row by row.
    let links: Vec<Link> = (0..=n)
        .map(|j| Link {
            a: (back + page.index(0, j)) as u32,
            b: (front + page.index(0, j)) as u32,
            rest0: BOOK_GAP_MM,
            rest1: 0.0,
        })
        .collect();
    let mut rig = scene.rig(&links, fabric);
    rig.start_from_place(1);
    let mut state = rig.state();
    for i in 0..=n {
        state.pin(back + page.index(i, 0));
        state.pin(front + page.index(i, 0));
    }
    (rig, state)
}

/// A wall of `10 × 10` squares of 10 mm standing in the plane `z = 0` (sheet 0) and a
/// sheet of `5 × 5` in front of its middle, off the lattice, at `z = distance` (sheet 1),
/// moving towards it at `speed` mm/s. The whole wall is pinned, or its rim only. No weight
/// is meant: the settings of the test say so.
pub fn thrown(distance: f32, speed: f32, wall_rim_only: bool, fabric: &Fabric) -> (Rig, State) {
    let wall = Sheet::new(10, 10, 10.0, Diagonals::Alternate);
    let sheet = Sheet::new(5, 5, 10.0, Diagonals::Same);
    let mut scene = Scene::default();
    scene.add_sheet(&wall, &wall.upright());
    let place: Vec<Vec3> = sheet
        .upright()
        .iter()
        .map(|p| *p + Vec3::new(23.7, 26.3, distance))
        .collect();
    scene.add_sheet(&sheet, &place);
    let rig = scene.rig(&[], fabric);
    let mut state = rig.state();
    for v in rig.sheets[0].0.clone() {
        if !wall_rim_only || wall.on_rim(v) {
            state.pin(v);
        }
    }
    for v in rig.sheets[1].0.clone() {
        state.vel[v] = Vec3::new(0.0, 0.0, -speed).extend(0.0);
    }
    (rig, state)
}

/// Squares along each of the two [`ridges`]: odd, so that the middle of a ridge is the
/// middle of an edge.
pub const RIDGE_SQUARES: usize = 5;

/// Two strips of [`RIDGE_SQUARES`] `× 2` squares of 10 mm, each folded along its middle
/// row by `degrees` either side, that cross at right angles ridge on ridge: sheet 0 is a
/// roof along `z` with its ridge on the axis, pinned; sheet 1 is a gutter along `x` with
/// its bottom `lift` mm over the ridge of the roof, moving down at `speed` mm/s. The two
/// ridges meet at the middle of an edge of each, 5 mm from its ends, and the slopes take
/// every vertex away from the other sheet: with slopes of 45° the ridges can pass through
/// each other with no vertex within 3.5 mm of a triangle of the other sheet. No weight is
/// meant: the settings of the test say so. Returns the rig, the state, and the ends of
/// the edge of the gutter and of that of the roof that cross.
pub fn ridges(
    lift: f32,
    degrees: f32,
    speed: f32,
    fabric: &Fabric,
) -> (Rig, State, [usize; 2], [usize; 2]) {
    let strip = Sheet::new(RIDGE_SQUARES, 2, 10.0, Diagonals::Alternate);
    let (sin, cos) = degrees.to_radians().sin_cos();
    let middle = 0.5 * (RIDGE_SQUARES as f32) * 10.0;
    // Along the ridge, across it, and how far down the slope.
    let folded = |p: &DVec2| {
        let across = p.y as f32 - 10.0;
        (p.x as f32 - middle, across * cos, across.abs() * sin)
    };
    let roof: Vec<Vec3> = strip
        .xy
        .iter()
        .map(|p| {
            let (along, across, down) = folded(p);
            Vec3::new(across, -down, along)
        })
        .collect();
    let gutter: Vec<Vec3> = strip
        .xy
        .iter()
        .map(|p| {
            let (along, across, up) = folded(p);
            Vec3::new(along, lift + up, across)
        })
        .collect();
    let mut scene = Scene::default();
    let below = scene.add_sheet(&strip, &roof);
    let above = scene.add_sheet(&strip, &gutter);
    let rig = scene.rig(&[], fabric);
    let mut state = rig.state();
    for v in rig.sheets[0].0.clone() {
        state.pin(v);
    }
    for v in rig.sheets[1].0.clone() {
        state.vel[v] = Vec3::new(0.0, -speed, 0.0).extend(0.0);
    }
    let half = RIDGE_SQUARES / 2;
    let ridge = |first: usize| {
        [
            first + strip.index(half, 1),
            first + strip.index(half + 1, 1),
        ]
    };
    (rig, state, ridge(above), ridge(below))
}
