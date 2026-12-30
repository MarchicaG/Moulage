//! The photographs of the comparison sheet of the fabrics (T6 of
//! `docs/plans/M8-tessuti-riconoscibili.md`): the wheel skirt and the dress at 44, fallen from
//! the pose in every preset, at rest, all seen from the same place. For the eye: it asserts
//! only that they rest. Each is taken three times: `forma-` in one grey and one look, so that
//! only the fall differs; `grigio-` in one grey but with the look of the fabric (D205: weave,
//! shine, seams, edges); `colori-` as the product shows it. `-vicino` is the same from
//! nearer.
//!
//! ```text
//! MOU_SHEET_DUMP=<folder> cargo test -p mou-core --release --test fabric_sheet -- --ignored
//! ```
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use drape_app::{Clock, app_sized, gpu_or_skip};
use mou_core::{Command, Edit, FabricPreset, GestureId, ViewPreset};
use mou_render::{ClothStyle, PhysicalSize};
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, greyed, shot, write_bmp};

const GONNA_RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

#[test]
#[ignore = "photographs to look at, written to MOU_SHEET_DUMP"]
fn the_fabrics_are_photographed_at_rest() {
    let dir = std::env::var("MOU_SHEET_DUMP").expect("MOU_SHEET_DUMP=<folder>");
    // A little from the side and from above: the waves of the hem show as well as the folds.
    let eye = |zoom, y| Eye {
        turn: [90.0, 40.0],
        ..Eye::near(ViewPreset::Front, zoom, [0.5, y])
    };
    for (name, json, eye) in [
        ("gonna-ruota", GONNA_RUOTA, eye(2.2, 0.62)),
        ("abito", ABITO, eye(1.7, 0.42)),
    ] {
        for fabric in FabricPreset::ALL {
            let Some(gpu) = gpu_or_skip() else {
                return;
            };
            let mut app = app_sized(gpu, json, PhysicalSize::new(WIDTH, HEIGHT), 44);
            app.set_drape_speed(4.0);
            if fabric != FabricPreset::default() {
                app.engine_mut().submit(Command::Edit {
                    edit: Edit::SetFabric { fabric },
                    gesture: Some(GestureId(1)),
                });
            }
            app.engine_mut().submit(Command::SetWorn { on: true });
            let mut clock = Clock(0.0);
            clock.until_still(&mut app);
            assert!(!app.cloth_given_up(), "{name} {fabric:?}: given up");
            let key = format!("{fabric:?}").to_lowercase();
            let own = app.cloth_style();
            let plain = greyed(ClothStyle::TELA);
            let near = Eye {
                zoom: 2.4 * eye.zoom,
                ..eye
            };
            for (kind, style) in [("forma", plain), ("grigio", greyed(own)), ("colori", own)] {
                app.set_trial_style(style);
                for (suffix, eye) in [("", eye), ("-vicino", near)] {
                    let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
                    write_bmp(&format!("{dir}/{kind}-{name}-{key}{suffix}.bmp"), &pixels);
                }
            }
        }
    }
}
