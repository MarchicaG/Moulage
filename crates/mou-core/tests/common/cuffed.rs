//! Garments with sleeves, for the tests of the cuffs (M10): loaded, gathered at the wrist, with the
//! end of a sleeve measured on the table alone.

use mou_core::{
    Command, CuffView, CurveId, EdgeKey, Edit, EditLabel, Engine, GestureId, Mode, PatternView,
    PieceId,
};

pub const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// What a hand needs to pass, and to pass with ease, mm.
pub const HAND_MM: f64 = 187.0;
pub const EASY_MM: f64 = HAND_MM + 20.0;

/// A garment with sleeves: its line at the end of them, and whether it is gathered there.
#[derive(Clone, Copy, Debug)]
pub struct Sleeved {
    pub name: &'static str,
    pub end: CurveId,
    pub gathered: bool,
}

const fn of(name: &'static str, end: u32, gathered: bool) -> Sleeved {
    let end = CurveId(end);
    Sleeved {
        name,
        end,
        gathered,
    }
}

/// Wide at the end, in one piece.
pub const SHIRT: Sleeved = of("camicetta", 11, false);
/// Long, in two pieces: 241 mm at the wrist, or 186 gathered.
pub const LONG: Sleeved = of("corpetto-manica-lunga", 11, false);
pub const LONG_GATHERED: Sleeved = of("corpetto-manica-lunga", 11, true);
/// The same sleeve on a dress.
pub const DRESS: Sleeved = of("abito-lungo", 15, false);
pub const DRESS_GATHERED: Sleeved = of("abito-lungo", 15, true);

pub fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

pub fn open(json: String) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    settle(&mut engine);
    engine
}

pub fn resize(engine: &mut Engine, size: u32) {
    let gesture = GestureId(1);
    engine.submit(Command::ApplySize { size, gesture });
    settle(engine);
}

pub fn edit(engine: &mut Engine, edit: Edit) {
    let gesture = None;
    engine.submit(Command::Edit { edit, gesture });
    settle(engine);
}

pub fn load(garment: Sleeved, size: u32) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(garment.name)
        .join("project.json");
    let mut engine = open(std::fs::read_to_string(path).expect("a golden garment"));
    resize(&mut engine, size);
    if garment.gathered {
        for piece in sleeves(&engine, garment.end) {
            let (curve, on) = (garment.end, true);
            let edge = EdgeKey { piece, curve };
            edit(&mut engine, Edit::SetEdgeGathered { edge, on });
        }
    }
    engine
}

/// A cuff on the line as it is, without the command, which moves it up the sleeve.
pub fn cuff(engine: &mut Engine, curve: CurveId, mm: Option<f64>) {
    let edit = Edit::SetCuff { curve, mm };
    let put = engine.apply_line_edit(edit, None, EditLabel::SetCuff);
    put.expect("a cuff");
    settle(engine);
}

pub fn view(engine: &Engine) -> &PatternView {
    engine.scene().pattern.view()
}

pub fn shown(engine: &Engine) -> CuffView {
    let [cuff] = view(engine).cuffs[..] else {
        panic!("one cuff: {:?}", view(engine).cuffs);
    };
    cuff
}

/// The pieces with an edge along `end`.
pub fn sleeves(engine: &Engine, end: CurveId) -> Vec<PieceId> {
    let pieces = view(engine).pieces.iter();
    let has = |p: &&mou_core::PatternPieceView| p.edges.iter().any(|e| e.curve == end);
    pieces.filter(has).map(|p| p.id).collect()
}

/// The girth of the end of a sleeve once sewn, mm, by the edges the table shows along `end`.
pub fn girth(engine: &Engine, end: CurveId) -> f64 {
    let edges = view(engine).pieces.iter().flat_map(|p| &p.edges);
    let own = edges.filter(|e| e.curve == end);
    own.map(|e| e.len_mm * e.gather.map_or(1.0, |g| g.to_mm / g.from_mm))
        .sum()
}
