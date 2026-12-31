//! What the initial pose of a piece allocates when it is made again (M4-T04; CONTRIBUTING.md:
//! reused buffers): with a workspace and poses that have already held the pieces, nothing.
//! Also when pieces alternate in the same buffers: one as it was on the body, one
//! lengthened, one with a dart sewn for the map, one on the fold, one that is refused; and
//! when the mirrored copy is written; and when a lengthened hem is hung from the body
//! outside a skin (M4-T20a).
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
mod place_common;

use glam::{DVec2, Vec3};
use mou_pattern::hem::{HemWorkspace, drop_hem};
use mou_sim::cpu::Collider;
use mou_sim::mesh::SimMesh;
use mou_sim::place::{
    PlaceError, PlaceInput, PlaceWorkspace, Placed, part_piece, place_piece, place_piece_on,
};
use place_common::{Slit, Surface, meshed, moved, panel};

fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// A trunk of 150 mm with hips under the panel: a ball that sticks out of it.
struct Hips;

impl Collider for Hips {
    fn sample(&self, p: Vec3) -> (f32, Vec3) {
        let level = Vec3::new(p.x, 0.0, p.z);
        let from = p - Vec3::new(0.0, -150.0, 0.0);
        let (trunk, ball) = (level.length() - 150.0, from.length() - 190.0);
        if ball < trunk {
            (ball, from.normalize_or(Vec3::Y))
        } else {
            (trunk, level.normalize_or(Vec3::X))
        }
    }
}

fn main() {
    alone::run(a_pose_made_again_allocates_nothing);
}

fn a_pose_made_again_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let slit = Slit {
        column: 12,
        rows: 10,
        half_mouth: 4.0,
    };
    let size = DVec2::new(260.0, 180.0);
    let plain = panel(size, (26, 18), Surface::Cylinder(150.0), None, 0.3);
    let darted = panel(size, (26, 18), Surface::Plane, Some(slit), 0.0);
    let longer = |p: DVec2| {
        if p.y > size.y - 1e-6 {
            p + DVec2::Y * 300.0
        } else {
            p
        }
    };
    let outlines = [
        plain.base.clone(),
        moved(&plain.base, longer),
        moved(&darted.base, longer),
        moved(&plain.base, longer),
    ];
    let panels = [&plain, &plain, &darted, &plain];
    let folds = [None, None, None, Some(3)];
    let meshes: Vec<SimMesh> = (0..4).map(|k| meshed(&outlines[k], folds[k])).collect();
    let mut inputs: Vec<PlaceInput<'_>> = (0..4)
        .map(|k| panels[k].input(&meshes[k], &outlines[k]))
        .collect();
    // The hem of the plain panel lengthened as `mou_pattern` does it: hung on a skin.
    let mut hem = plain.base.clone();
    drop_hem(
        &mut hem,
        &[true, false, false, false],
        plain.piece.rim_arcs[0].curve,
        300.0,
        &mut HemWorkspace::new(),
    )
    .expect("a hem that goes down");
    let hem_mesh = meshed(&hem, None);
    let hung = plain.input(&hem_mesh, &hem);
    let mut hung_steps = 0;
    // And one that is refused: a normal short.
    inputs.push(PlaceInput {
        normals: &plain.normals[1..],
        ..inputs[1]
    });

    let mut ws = PlaceWorkspace::new();
    let (mut out, mut copy) = (Placed::new(), Placed::new());
    let mut steps = [0; 5];
    // The first round grows the buffers.
    for round in 0..4 {
        let before = blocks();
        for (k, input) in inputs.iter().enumerate() {
            match place_piece(input, &mut ws, &mut out) {
                Ok(stats) => {
                    assert!(k < 4, "piece {k} is placed");
                    assert_eq!(stats.identity, k == 0, "piece {k}");
                    assert_eq!(stats.darts, u32::from(k == 2), "piece {k}");
                    assert_eq!((stats.flipped, stats.outside), (0, 0), "piece {k}");
                    if round == 0 {
                        steps[k] = stats.steps + stats.plane_steps;
                    } else {
                        assert_eq!(stats.steps + stats.plane_steps, steps[k], "piece {k}");
                    }
                    // Taken out of itself too: one count, nothing to move.
                    assert_eq!(part_piece(input, None, &mut ws, &mut out).left, 0);
                    out.write_mirrored(&mut copy);
                }
                Err(why) => assert_eq!((k, why), (4, PlaceError::Mismatch)),
            }
        }
        let stats = place_piece_on(&hung, &Hips, &mut ws, &mut out).expect("a hung hem");
        assert_eq!((stats.hems, stats.blocked, stats.flipped), (1, 0, 0));
        if round == 0 {
            hung_steps = stats.steps + stats.plane_steps;
        } else {
            assert_eq!(stats.steps + stats.plane_steps, hung_steps, "the hung hem");
        }
        assert_eq!(part_piece(&hung, Some(&Hips), &mut ws, &mut out).left, 0);
        out.write_mirrored(&mut copy);
        if round > 0 {
            assert_eq!(blocks() - before, 0, "round {round} allocated");
        }
    }
    assert!(steps[1] > 0 && steps[2] > steps[1], "{steps:?}");
}
