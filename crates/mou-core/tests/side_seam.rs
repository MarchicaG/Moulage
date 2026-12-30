//! The side seam of the dress hangs at the side (`scene::lattice`, D188;
//! `docs/plans/ruota-note.md`, "L'ansa al fianco dell'abito"). The seam is on the full bias of
//! the two pieces of the skirt. With the squares of the lattice of both cut the same way
//! (D78) the two directions of the bias were not alike: the diagonals ran across the seam in
//! the front and along it in the back, the seam swung to the back by 144 to 166 mm between
//! the waist and the hem at these sizes, and the back folded under the front in a tight
//! loop. With the two pieces cut like a chessboard, 66 to 73 mm.
//!
//! Without a GPU adapter the test prints a warning and passes, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use mou_core::{Command, Edit, FabricPreset, GestureId};
use mou_render::PhysicalSize;

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
/// The pieces of the skirt of the dress in its document: front and back.
const SKIRT: [u32; 2] = [2, 3];
/// The most the side seam goes to the back from the waist to the hem, mm: between the 66
/// to 73 of the lattice of today and the 144 to 166 of the one before.
const SWING_MOST_MM: f32 = 110.0;

#[test]
fn the_side_seam_of_the_dress_hangs_at_the_side() {
    for size in [44, 46, 48] {
        let Some(gpu) = gpu_or_skip() else { return };
        let mut app = app_sized(gpu, ABITO, PhysicalSize::new(640, 480), size);
        app.set_drape_speed(4.0);
        let engine = app.engine_mut();
        engine.submit(Command::Edit {
            edit: Edit::SetFabric {
                fabric: FabricPreset::Tela,
            },
            gesture: Some(GestureId(1)),
        });
        engine.submit(Command::SetWorn { on: true });
        engine.settle();
        Clock(0.0).until_still(&mut app);
        let pos = positions(&app);
        let garment = app.engine().scene().drape.garment().expect("worn");
        let piece = |v: u32| garment.rest[v as usize].piece;
        // The vertices of the front on the seam with the back, on the left of the wearer.
        let mut seam: Vec<_> = garment
            .links
            .iter()
            .filter(|l| l.rest1 == 0.0)
            .filter(|l| [piece(l.a), piece(l.b)] == SKIRT || [piece(l.b), piece(l.a)] == SKIRT)
            .map(|l| pos[l.a as usize])
            .filter(|p| p.x > 0.0)
            .collect();
        assert!(seam.len() > 20, "size {size}: {} vertices", seam.len());
        seam.sort_by(|a, b| b.y.total_cmp(&a.y));
        let (waist, hem) = (seam[0], seam[seam.len() - 1]);
        let swing = waist.z - hem.z;
        println!(
            "size {size}: the side seam goes {swing:.0} mm to the back, from {waist} to {hem}"
        );
        assert!(
            swing < SWING_MOST_MM,
            "size {size}: the side seam swings {swing:.0} mm to the back"
        );
    }
}
