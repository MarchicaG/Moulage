//! The golden halves traced for the mirror (M3-T16), shared by path (`#[path =
//! "common/mirrored.rs"] mod mirrored;`) by tests that also declare `mod make_golden;`
//! (`examples/make_golden.rs`) at their root.
//!
//! The golden halves draw their centres along the centre lines of the body, which are not
//! the middle line of the mesh: opened with the mirror on, the outline of a piece goes in and
//! out between the two (T20 makes their versions for the mirror). Here their lines along the
//! centres go, the nodes they leave on the centre move onto the nearest point of the middle
//! line, and the document says the mirror is on: the middle line closes the zones, every
//! piece touches one centre and is on the fold by default.

use mou_core::{Document, Engine};

use crate::make_golden::{self, Garment, golden_dir, replay};

/// The golden document of `garment`.
pub fn golden(garment: Garment) -> Document {
    let path = golden_dir().join(garment.dir()).join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The document of the golden half `garment` traced for the mirror, at the golden size.
pub fn document(garment: Garment) -> Document {
    let mut engine = Engine::new();
    replay(&mut engine, &golden(garment));
    engine.settle();
    make_golden::trace_for_mirror(&mut engine);
    let mut doc = engine.document().clone();
    doc.symmetry = true;
    doc
}

/// [`document`] as JSON.
pub fn document_json(garment: Garment) -> String {
    serde_json::to_string(&document(garment)).expect("a document")
}
