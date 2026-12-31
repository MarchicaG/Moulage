//! Garments with an elastic, for the tests of it.

use mou_core::{CurveId, Edit, EditLabel, ElasticView, Engine};

use crate::fly::{load, settle, view};

pub const BACK: CurveId = CurveId::CENTRE_BACK;

/// `edit` as the document takes it, whatever the UI may send.
pub fn put(engine: &mut Engine, edit: Edit) {
    let done = engine.apply_line_edit(edit, None, EditLabel::SetElastic);
    done.expect("an edit");
    settle(engine);
}

pub fn elastic(engine: &mut Engine, curve: CurveId, mm: Option<f64>) {
    put(engine, Edit::SetElastic { curve, mm });
}

/// `name` without its closures.
pub fn closed(name: &str, size: u32) -> Engine {
    let mut engine = load(name, size);
    let closures = engine.document().edges.closures().iter();
    let closures: Vec<_> = closures.map(|(curve, _)| curve).collect();
    for curve in closures {
        let closure = None;
        put(&mut engine, Edit::SetClosure { curve, closure });
    }
    engine
}

/// The only elastic on the table.
pub fn shown(engine: &Engine) -> ElasticView {
    let all = &view(engine).elastics;
    assert_eq!(all.len(), 1, "{all:?}");
    all[0]
}
