//! The cut of the lattice of the pieces (`scene::lattice`, D188) while a gesture is open: it
//! is read where a build of the garment starts, and nothing is built in a gesture (D68). So
//! the cut each piece has stays the one read before, whatever is dragged, and is read again
//! from the table when the gesture ends: the garment at rest has the lattice a new engine
//! gives the same document.
#![cfg(not(target_arch = "wasm32"))]

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use mou_core::edit::Edit;
use mou_core::scene::drape::DrapeStatus;
use mou_core::scene::lattice::{BIAS_DIAGONALS, PLAIN_DIAGONALS};
use mou_core::{Command, Engine, GestureId, Measurement};
use sim_garment::{Pieces, garment};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

/// How much the hips grow in the gesture, mm, and in how many updates.
const DRAG_MM: f64 = 40.0;
const DRAG_UPDATES: u8 = 20;

fn hips(engine: &Engine) -> f64 {
    engine.document().avatar.measurements.get(Measurement::Hips)
}

fn wear(engine: &mut Engine) {
    engine.submit(Command::SetWorn { on: true });
    engine.settle();
    assert_eq!(engine.scene().drape.status(), DrapeStatus::Ready);
}

#[test]
fn the_cut_stays_in_a_gesture_and_is_read_again_at_its_end() {
    let mut engine = garment(ABITO, 44);
    wear(&mut engine);
    // At rest: the bodice as it was, the two pieces of the skirt like a chessboard, which is
    // what the table says.
    let before = engine.scene().drape.cuts().to_vec();
    assert_eq!(
        before,
        [
            PLAIN_DIAGONALS,
            PLAIN_DIAGONALS,
            BIAS_DIAGONALS,
            BIAS_DIAGONALS
        ]
    );
    assert_eq!(before, Pieces::of(&engine).cuts(&engine));
    let builds = engine.scene().drape.builds();

    // A measurement dragged: the table changes at every update, and nothing is built.
    let gesture = GestureId(700);
    let from = hips(&engine);
    for k in 1..=DRAG_UPDATES {
        engine.submit(Command::Edit {
            edit: Edit::SetMeasurement {
                key: Measurement::Hips,
                value_mm: from + DRAG_MM * f64::from(k) / f64::from(DRAG_UPDATES),
            },
            gesture: Some(gesture),
        });
        engine.settle();
        let drape = &engine.scene().drape;
        assert_eq!(drape.status(), DrapeStatus::Preparing, "update {k}");
        assert_eq!(drape.builds(), builds, "update {k}: built in the gesture");
        assert_eq!(
            drape.cuts(),
            before,
            "update {k}: the cut read in the gesture"
        );
    }

    // The end: built once more, with the cut the table says now.
    engine.submit(Command::EndGesture { gesture });
    engine.settle();
    let drape = &engine.scene().drape;
    assert_eq!(drape.status(), DrapeStatus::Ready);
    assert!(drape.builds().0 > builds.0, "not built at the end");
    assert_eq!(drape.cuts(), Pieces::of(&engine).cuts(&engine));

    // And it is the cut, and the garment, of a new engine with the same body.
    let mut other = garment(ABITO, 44);
    other.submit(Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Hips,
            value_mm: from + DRAG_MM,
        },
        gesture: None,
    });
    other.settle();
    wear(&mut other);
    assert_eq!(other.scene().drape.cuts(), drape.cuts());
    let (worn, new) = (
        drape.garment().expect("worn"),
        other.scene().drape.garment().expect("worn"),
    );
    assert_eq!(worn.vertex_count(), new.vertex_count());
    assert!(worn.indices == new.indices, "the lattice of a new engine");
}
