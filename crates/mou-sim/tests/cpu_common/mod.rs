//! Sheets of cloth on a regular lattice for the tests of the reference solver (M4-T05): made
//! here, without the triangulation of the pieces (M4-T01), so that the solver is tested on
//! meshes whose answers are known.

#![allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::many_single_char_names
)]

use glam::{DVec2, Vec3};
use mou_sim::cpu::{
    Cloth, ClothBuffers, Collider, Fabric, Link, Settings, State, step, stretch_of,
};

/// The cloth of the tests that measure the solver and not a fabric, held still on purpose:
/// it is `Fabric::TELA` as it was until D182 (bending 8.0e3), the cloth their fingerprints
/// and thresholds were taken with. Tela may change with what is learnt about calico; a
/// number that says "the solver is the one of before" must not move with it. What the
/// product promises is asserted with `Fabric::TELA` itself.
pub const TRIAL_CLOTH: Fabric = Fabric {
    density: 150.0,
    warp: 1.2e6,
    weft: 1.0e6,
    bias: 1.0e5,
    bend: 8.0e3,
    friction: 0.4,
};

/// How the squares of the lattice are cut in two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Diagonals {
    /// All the same way: every vertex in six triangles.
    Same,
    /// A chequerboard: vertices in four and in eight triangles, mirror-symmetric.
    Alternate,
}

/// A rectangle of `nx × ny` squares of side `pitch`, mm.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub nx: usize,
    pub ny: usize,
    pub pitch: f64,
    /// Lattice points, `(i·pitch, j·pitch)` at `index(i, j)`: where the sheet lies in the
    /// tests, not necessarily its fabric coordinates.
    pub xy: Vec<DVec2>,
    pub tris: Vec<u32>,
}

impl Sheet {
    pub fn new(nx: usize, ny: usize, pitch: f64, diagonals: Diagonals) -> Self {
        let mut xy = Vec::with_capacity((nx + 1) * (ny + 1));
        for j in 0..=ny {
            for i in 0..=nx {
                xy.push(DVec2::new(i as f64 * pitch, j as f64 * pitch));
            }
        }
        let at = |i: usize, j: usize| (j * (nx + 1) + i) as u32;
        let mut tris = Vec::with_capacity(6 * nx * ny);
        for j in 0..ny {
            for i in 0..nx {
                let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
                if diagonals == Diagonals::Same || (i + j) % 2 == 0 {
                    tris.extend([a, b, c, a, c, d]);
                } else {
                    tris.extend([a, b, d, b, c, d]);
                }
            }
        }
        Self {
            nx,
            ny,
            pitch,
            xy,
            tris,
        }
    }

    pub fn index(&self, i: usize, j: usize) -> usize {
        j * (self.nx + 1) + i
    }

    pub fn vertex_count(&self) -> usize {
        self.xy.len()
    }

    /// Whether `v` is on the rim of the rectangle.
    pub fn on_rim(&self, v: usize) -> bool {
        let (i, j) = (v % (self.nx + 1), v / (self.nx + 1));
        i == 0 || j == 0 || i == self.nx || j == self.ny
    }

    /// The lattice points as fabric coordinates turned by `angle` (radians): the warp, which
    /// is `v`, makes that angle with the `y` of the lattice.
    pub fn uv_turned(&self, angle: f64) -> Vec<DVec2> {
        let (s, c) = angle.sin_cos();
        self.xy
            .iter()
            .map(|p| DVec2::new(c * p.x + s * p.y, c * p.y - s * p.x))
            .collect()
    }

    /// The lattice standing in the plane `z = 0`: `y` up, so row `ny` is the top.
    pub fn upright(&self) -> Vec<Vec3> {
        self.xy
            .iter()
            .map(|p| Vec3::new(p.x as f32, p.y as f32, 0.0))
            .collect()
    }

    /// The lattice lying flat at height `y`, its `y` towards `−z`.
    pub fn lying(&self, y: f32) -> Vec<Vec3> {
        self.xy
            .iter()
            .map(|p| Vec3::new(p.x as f32, y, -p.y as f32))
            .collect()
    }

    /// Mean height of row `j`.
    pub fn row_height(&self, state: &State, j: usize) -> f64 {
        let sum: f64 = (0..=self.nx)
            .map(|i| f64::from(state.pos[self.index(i, j)].y))
            .sum();
        sum / (self.nx + 1) as f64
    }
}

/// The buffers of a sheet whose fabric coordinates are its lattice (warp along `y`), checked.
pub fn buffers(sheet: &Sheet, links: &[Link]) -> ClothBuffers {
    buffers_uv(&sheet.xy, &sheet.tris, links)
}

/// The buffers of a mesh on the paper, checked.
pub fn buffers_uv(uv: &[DVec2], tris: &[u32], links: &[Link]) -> ClothBuffers {
    let buffers = ClothBuffers::build(uv, tris, links).expect("few colours on a lattice");
    buffers
        .view()
        .check(uv.len(), &mut Vec::new())
        .expect("the builders make a valid cloth");
    buffers
}

/// Fastest vertex, mm/s.
pub fn top_speed(state: &State) -> f32 {
    state
        .vel
        .iter()
        .map(|v| v.truncate().length())
        .fold(0.0, f32::max)
}

/// Steps until nothing moves faster than `speed` (mm/s), at most `max_steps`. Returns the
/// steps taken, `None` if it never came to rest.
pub fn settle<C: Collider>(
    state: &mut State,
    cloth: &Cloth<'_>,
    fabric: &Fabric,
    settings: &Settings,
    collider: &C,
    speed: f32,
    max_steps: usize,
) -> Option<usize> {
    for n in 1..=max_steps {
        step(state, cloth, fabric, settings, collider);
        assert!(state.is_finite(), "not a number at step {n}");
        if top_speed(state) < speed {
            return Some(n);
        }
    }
    None
}

/// The largest and the smallest of each of the three stretches over the triangles.
pub fn stretch_range(state: &State, cloth: &Cloth<'_>) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for t in 0..cloth.tris.len() / 3 {
        let s = stretch_of(state, cloth, t);
        for k in 0..3 {
            lo[k] = lo[k].min(s[k]);
            hi[k] = hi[k].max(s[k]);
        }
    }
    (lo, hi)
}

/// A fabric with the same stiffness `k` (g/s²) along both threads, `bias` in shear, no
/// bending stiffness to speak of and the weight of calico.
pub fn plain(k: f32, bias: f32) -> Fabric {
    Fabric {
        density: 150.0,
        warp: k,
        weft: k,
        bias,
        bend: 1.0,
        friction: 0.4,
    }
}

/// Areal density of [`plain`] and of the calico, g/mm².
pub const DENSITY_G_MM2: f64 = 150.0e-6;
