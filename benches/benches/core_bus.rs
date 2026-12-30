//! Command bus benchmarks: the CPU cost of the paths the UI exercises on every frame.
//!
//! `core/save_document` measures a save of the reference bodice (M3-T01): the project file,
//! its event and the hand-over.
//!
//! They measure the bus alone (`Engine::process_commands`): since M1-T20 a measurement edit
//! also reshapes the body in `Engine::update_graph`, which `scene/body_update` measures.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use mou_core::{Command, Edit, Engine, GestureId, Measurement};

fn drag(i: u32) -> Command {
    Command::Edit {
        edit: Edit::SetMeasurement {
            key: Measurement::Waist,
            value_mm: 730.0 + f64::from(i % 50),
        },
        gesture: Some(GestureId(1)),
    }
}

fn drag_json(i: u32) -> String {
    format!(
        r#"{{"type":"edit","edit":{{"type":"setMeasurement","key":"waist","valueMm":{}}},"gesture":1}}"#,
        730 + i % 50
    )
}

/// Engine past its first full update and with the gesture entry already open.
fn warm_engine() -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::SetPerfOverlay { enabled: true });
    for i in 0..10 {
        engine.submit(drag(i));
        engine.process();
        let _ = engine.write_update_json();
    }
    engine
}

fn core(c: &mut Criterion) {
    let mut group = c.benchmark_group("core");

    group.bench_function("edit_merged", |b| {
        let mut engine = warm_engine();
        let mut i = 0u32;
        // Guard: the benchmark must measure real edits, not rejected ones.
        engine.submit(drag(1));
        assert!(!engine.process().is_empty(), "edit had no effect");
        b.iter(|| {
            i = i.wrapping_add(1);
            engine.submit(drag(i));
            black_box(engine.process_commands());
        });
    });

    group.bench_function("edit_json", |b| {
        let mut engine = warm_engine();
        let jsons: Vec<String> = (0..50).map(drag_json).collect();
        let mut i = 0usize;
        b.iter(|| {
            i = (i + 1) % jsons.len();
            black_box(engine.submit_json(&jsons[i]));
            black_box(engine.process_commands());
            black_box(engine.write_update_json().is_some());
        });
    });

    group.bench_function("undo_redo", |b| {
        let mut engine = warm_engine();
        engine.submit(Command::Undo {});
        assert!(!engine.process().is_empty(), "nothing to undo");
        engine.submit(Command::Redo {});
        engine.process();
        b.iter(|| {
            engine.submit(Command::Undo {});
            black_box(engine.process_commands());
            engine.submit(Command::Redo {});
            black_box(engine.process_commands());
        });
    });

    group.bench_function("update_full", |b| {
        let mut engine = warm_engine();
        b.iter(|| {
            engine.mark_all_dirty();
            black_box(engine.process());
            black_box(engine.write_update_json().is_some());
        });
    });

    group.bench_function("save_document", |b| {
        // The reference bodice: a save, its event and the hand-over (M3-T01, D47).
        let mut engine = Engine::new();
        engine.submit(Command::LoadDocument {
            json: include_str!("../../tests/golden/corpetto/project.json").to_owned(),
        });
        engine.process();
        let _ = engine.write_update_json();
        b.iter(|| {
            engine.submit(Command::SaveDocument {});
            black_box(engine.process_commands());
            black_box(engine.write_update_json().is_some());
            black_box(engine.take_document());
        });
    });

    group.finish();
}

criterion_group!(benches, core);
criterion_main!(benches);
