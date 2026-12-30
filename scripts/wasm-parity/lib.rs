//! The engine without a GPU in a wasm module, to export a PDF under node (M3-T07). Not part
//! of the workspace: `scripts/wasm-parity.mjs` builds it. The steps are those of
//! `print_document` in `crates/mou-core/tests/garments_pdf.rs`: keep them in step.

use mou_core::{Command, Engine, GestureId, Mode, Paper};
use wasm_bindgen::prelude::*;

/// What a print gave: the PDF (empty if the print is blocked), the full update after the table
/// settled and the geometry buffer of the table.
#[wasm_bindgen]
pub struct Printed {
    pdf: Vec<u8>,
    update: String,
    geometry: Vec<f32>,
}

#[wasm_bindgen]
impl Printed {
    #[wasm_bindgen(getter)]
    pub fn pdf(&self) -> Vec<u8> {
        self.pdf.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn update(&self) -> String {
        self.update.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn geometry(&self) -> Vec<f32> {
        self.geometry.clone()
    }
}

/// The document `json` at `size` printed on A0 or A4.
#[wasm_bindgen]
pub fn print(json: &str, size: u32, a0: bool) -> Printed {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.process();
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(50),
    });
    engine.process();
    while engine.curves_pending() > 0 {
        engine.update_graph();
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    engine.process();
    let mut frames = 0;
    while engine.curves_pending() > 0 || engine.pattern_pending() > 0 {
        engine.process();
        frames += 1;
        assert!(frames < 100_000, "the pattern never settles");
    }
    engine.process();
    engine.mark_all_dirty();
    engine.process();
    let update = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    let geometry = engine.pattern_geometry().to_vec();
    engine.submit(Command::ExportPdf {
        paper: if a0 { Paper::A0 } else { Paper::A4 },
        title: Some("Prova".to_owned()),
    });
    engine.process();
    Printed {
        pdf: engine.take_export(),
        update,
        geometry,
    }
}
