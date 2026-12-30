//! A waved lattice packed as a garment, for the tests of the grab: one sheet, or two
//! copies of it on the same paper a hand apart, as a piece and its mirrored copy are.
//!
//! The test that uses it declares `mod cpu_common;` first.

#![allow(
    dead_code,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

use glam::{DVec2, Vec3};
use mou_sim::color::{ColorOrder, ROUNDS_COMPACT};
use mou_sim::mesh::SimMesh;
use mou_sim::pack::{Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack};

use crate::cpu_common::{Diagonals, Sheet};

/// Squares a side of the lattice and their side, mm.
pub const SQUARES: usize = 20;
pub const PITCH_MM: f64 = 15.0;
/// How far behind the first copy the second is, mm.
pub const COPY_BEHIND_MM: f32 = 80.0;

/// `copies` sheets of [`SQUARES`] squares of [`PITCH_MM`], waved, round the origin and
/// facing `+z`, the second [`COPY_BEHIND_MM`] behind the first; the top row of each
/// pinned if `hung`.
pub fn lattice(copies: usize, hung: bool) -> Garment {
    let sheet = Sheet::new(SQUARES, SQUARES, PITCH_MM, Diagonals::Alternate);
    let mesh = SimMesh {
        rest: sheet.xy.iter().map(|p| DVec2::new(p.x, -p.y)).collect(),
        fabric: sheet.xy.clone(),
        triangles: sheet.tris.as_chunks::<3>().0.to_vec(),
        ..SimMesh::default()
    };
    let half = (SQUARES as f64 * PITCH_MM / 2.0) as f32;
    let start: Vec<Vec3> = (0..copies)
        .flat_map(|copy| {
            sheet.xy.iter().map(move |p| {
                let z = 6.0 * (p.x / 40.0).sin() * (p.y / 55.0).cos();
                Vec3::new(
                    p.x as f32 - half,
                    p.y as f32 - half,
                    z as f32 - COPY_BEHIND_MM * copy as f32,
                )
            })
        })
        .collect();
    let pieces: Vec<PackPiece<'_>> = (0..copies)
        .map(|_| PackPiece {
            mesh: &mesh,
            piece: 0,
        })
        .collect();
    let mut garment = Garment::new();
    pack(
        &PackInput {
            pieces: &pieces,
            positions: Positions::F32(&start),
            metric0: Metric::Paper,
            links: &[],
            tri_order: ColorOrder::Ascending,
            tri_rounds: ROUNDS_COMPACT,
        },
        &mut PackWorkspace::new(),
        &mut garment,
    )
    .expect("a garment");
    if hung {
        let per_copy = sheet.xy.len();
        for copy in 0..copies {
            for i in 0..=SQUARES {
                garment.positions[copy * per_copy + sheet.index(i, SQUARES)][3] = 0.0;
            }
        }
    }
    garment
}

/// Numbers in `[0, 1)` that are the same at every run.
pub struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self) -> f32 {
        // Knuth's MMIX multiplier; the top 24 bits.
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f32 / (1_u64 << 24) as f32
    }

    /// In `[-reach, reach)`.
    pub fn around(&mut self, reach: f32) -> f32 {
        (2.0 * self.roll() - 1.0) * reach
    }
}
