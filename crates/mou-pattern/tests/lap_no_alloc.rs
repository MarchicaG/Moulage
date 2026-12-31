//! What [`lap`], [`front_facing`] and [`buttons`] allocate with buffers that
//! have held a lap: nothing (CONTRIBUTING.md: no allocation in the frame loop),
//! refusals included.
//!
//! A test binary of its own with a single test: dhat's global allocator
//! counts every block allocated by the process, so nothing else may run
//! concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
mod lap_common;

use lap_common::{Front, Neck};
use mou_pattern::lap::{
    ButtonSpec, FacingJoin, Lap, LapInput, LapWorkspace, buttons, front_facing, lap, lap_mm,
};
use mou_pattern::outline::PatternPiece;

fn main() {
    alone::run(nothing_is_allocated_once_the_buffers_have_grown);
}

fn nothing_is_allocated_once_the_buffers_have_grown() {
    let front = Front {
        width: 240.0,
        height: 600.0,
        neck: [85.0, 110.0],
        shape: Neck::Square,
        drop: 0.0,
        turn: 0.3,
    };
    let (neck, hem) = (front.neck_facing(55.0), front.hem_facing(40.0));
    let joins = [
        FacingJoin {
            part: &hem,
            top: false,
        },
        FacingJoin {
            part: &neck,
            top: true,
        },
    ];
    let piece = front.piece();
    let cut = Front::cut(&piece, 20.0);
    let input = |button: f64, edge| LapInput {
        outline: &piece,
        cut: &cut,
        edge,
        lap_mm: lap_mm(button),
    };
    let spec = |mm, seams_at_mm| ButtonSpec {
        mm,
        bust_at_mm: Some(170.0),
        to_hem: true,
        seams_at_mm,
    };
    let seams = [340.0];

    let _profiler = dhat::Profiler::builder().testing().build();
    let (mut ws, mut out, mut facing) = (LapWorkspace::new(), Lap::new(), PatternPiece::new());
    let mut row = Vec::new();
    // The widest lap and the closest buttons first: the buffers grow once.
    lap(&input(30.0, 0), &mut ws, &mut out).expect("a lap");
    front_facing(&input(30.0, 0), &out, &joins, &mut ws, &mut facing).expect("a facing");
    buttons(1400.0, &spec(8.0, &[]), &mut row).expect("buttons");
    let grown = dhat::HeapStats::get().total_blocks;
    for button in [10.0, 15.0, 22.0] {
        lap(&input(button, 0), &mut ws, &mut out).expect("a lap");
        front_facing(&input(button, 0), &out, &[], &mut ws, &mut facing).expect("a facing");
        front_facing(&input(button, 0), &out, &joins, &mut ws, &mut facing).expect("glued");
        front_facing(&input(button, 0), &out, &joins[1..], &mut ws, &mut facing).expect("glued");
        buttons(600.0, &spec(button, &seams), &mut row).expect("buttons");
        assert!(lap(&input(button, 4), &mut ws, &mut out).is_err());
        assert!(buttons(60.0, &spec(button, &seams), &mut row).is_err());
    }
    assert_eq!(dhat::HeapStats::get().total_blocks, grown);
}
