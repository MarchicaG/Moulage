//! A hem let down is worn as long as it is sewn: with the garment on, the cloth goes down by what the
//! hem was lowered. Without it the body has only the fringe that says that the garment goes on (D98).
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use mou_core::{Command, CurveId, Edit, GestureId};
use mou_render::PhysicalSize;

const SKIRT: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");
const HEM: CurveId = CurveId(1);

/// How high the hem of the skirt hangs at rest, mm, let down by `mm`.
fn worn(mm: f64) -> Option<f32> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, SKIRT, PhysicalSize::new(320, 240), 44);
    let engine = app.engine_mut();
    let gesture = GestureId(1);
    engine.submit(Command::Edit {
        edit: Edit::SetCurveDrop { curve: HEM, mm },
        gesture: Some(gesture),
    });
    engine.submit(Command::EndGesture { gesture });
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    Clock(0.0).until_still(&mut app);
    let y = positions(&app).into_iter().map(|p| p.y);
    y.reduce(f32::min)
}

#[test]
fn a_hem_let_down_is_worn_as_long_as_it_is_sewn() {
    let [Some(short), Some(long)] = [worn(200.0), worn(500.0)] else {
        return;
    };
    let lower = short - long;
    println!("lowest at {short:.0} and {long:.0} mm: {lower:.0} mm lower for 300");
    // It widens as it goes down: the cloth leans out a little.
    assert!((270.0..=310.0).contains(&lower), "{lower} mm lower");
}
