//! Trousers with a fly, for the tests of its pieces.

use glam::DVec2;
use mou_core::{
    Closure, ClosureFrom, ClosureKind, Command, CurveId, Edit, Engine, GestureId, Mode,
    PatternView, Span,
};

pub const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
pub const FRONT: CurveId = CurveId::CENTRE_FRONT;
pub const WAIST: CurveId = CurveId(0);

pub fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

pub fn load(name: &str, size: u32) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
        .join("project.json");
    let json = std::fs::read_to_string(path).expect("a golden garment");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    let gesture = GestureId(1);
    engine.submit(Command::ApplySize { size, gesture });
    settle(&mut engine);
    engine
}

pub fn edit(engine: &mut Engine, edit: Edit) {
    let gesture = None;
    engine.submit(Command::Edit { edit, gesture });
    settle(engine);
}

pub fn close(engine: &mut Engine, kind: ClosureKind, mm: f64) {
    let (curve, from, mm) = (FRONT, ClosureFrom::Start, Some(mm));
    let closure = Some(Closure { from, mm, kind });
    edit(engine, Edit::SetClosure { curve, closure });
}

pub fn band(engine: &mut Engine) {
    let (curve, mm) = (WAIST, Some(40.0));
    edit(engine, Edit::SetBand { curve, mm });
}

pub fn view(engine: &Engine) -> &PatternView {
    engine.scene().pattern.view()
}

pub fn points(engine: &Engine, span: Span) -> Vec<DVec2> {
    let from = 2 * span.offset as usize;
    let xy = engine.pattern_geometry()[from..from + 2 * span.count as usize].chunks(2);
    xy.map(|p| DVec2::new(p[0].into(), p[1].into())).collect()
}

/// From `p` to the line `line`, mm.
pub fn far(p: DVec2, line: &[DVec2]) -> f64 {
    let to = |w: &[DVec2]| {
        let along = w[1] - w[0];
        let t = (p - w[0]).dot(along) / along.length_squared().max(1e-12);
        p.distance(w[0] + along * t.clamp(0.0, 1.0))
    };
    line.windows(2).map(to).fold(f64::INFINITY, f64::min)
}
