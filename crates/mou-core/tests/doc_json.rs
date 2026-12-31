//! The JSON of a document reads back bit for bit (`serde_json` with `float_roundtrip`, M2
//! review m5): the same document, the same bytes, after any number of saves.

use mou_core::{Anchor, CentreKind, CurveId, Document, EdgeKey, Edit, Measurement, PieceId};
use proptest::prelude::*;

/// The documents of the reference garments, as written by `examples/make_golden.rs`.
const GOLDEN: [(&str, &str); 2] = [
    (
        "gonna",
        include_str!("../../../tests/golden/gonna/project.json"),
    ),
    (
        "corpetto",
        include_str!("../../../tests/golden/corpetto/project.json"),
    ),
];

/// Pretty JSON and one final newline: how the golden documents are written.
fn pretty(doc: &Document) -> String {
    let mut json = serde_json::to_string_pretty(doc).expect("a document serializes");
    json.push('\n');
    json
}

#[test]
fn the_golden_documents_are_written_again_as_they_are() {
    for (name, text) in GOLDEN {
        let doc: Document = serde_json::from_str(text).expect("a golden document");
        assert_eq!(pretty(&doc), text, "{name}");
        let again: Document = serde_json::from_str(&pretty(&doc)).expect("reads back");
        assert_eq!(again, doc, "{name}");
    }
}

/// The document of every reference garment, those added later too: the same bytes, and neither
/// `closures` (M8-T08) nor `bands` (M8-T14) but in the trousers with a fly (D209), which have one
/// of each, nor `flounces` but in the two garments that are there for one (M8).
#[test]
fn every_golden_document_keeps_its_bytes() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let (mut seen, mut flies, mut flounced) = (0, 0, 0);
    for entry in std::fs::read_dir(&dir).expect("the golden folder") {
        let path = entry.expect("an entry").path().join("project.json");
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let name = path.display();
        let doc: Document = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(pretty(&doc), text, "{name}");
        let fly = path
            .parent()
            .is_some_and(|p| p.ends_with("pantaloni-patta"));
        let count = usize::from(fly);
        assert_eq!(doc.edges.closures().iter().count(), count, "{name}");
        assert_eq!(text.contains("closures"), fly, "{name}");
        assert_eq!(doc.edges.bands().iter().count(), count, "{name}");
        // The collar and the cuffs of the shirt are in the same list.
        let shirt = path.parent().is_some_and(|p| p.ends_with("camicia"));
        assert_eq!(doc.edges.bands().collars().count(), usize::from(shirt));
        assert_eq!(doc.edges.bands().cuffs().count(), usize::from(shirt));
        let elastic = path.parent().is_some_and(|p| {
            let dir = p.file_name().unwrap_or_default();
            dir == "gonna-elastico" || dir == "pantaloni-elastico"
        });
        assert_eq!(doc.edges.bands().elastics().count(), usize::from(elastic));
        assert_eq!(text.contains("bands"), fly || shirt || elastic, "{name}");
        flies += count;
        let flounce = path.parent().is_some_and(|p| {
            let dir = p.file_name().unwrap_or_default();
            dir == "gonna-volant" || dir == "abito-volant"
        });
        assert_eq!(doc.edges.flounces().one().is_some(), flounce, "{name}");
        assert_eq!(text.contains("flounces"), flounce, "{name}");
        flounced += usize::from(flounce);
        seen += 1;
    }
    assert!(seen >= 13, "only {seen} golden documents");
    assert_eq!(flies, 1, "the trousers with a fly");
    assert_eq!(flounced, 2, "the skirt and the dress with a flounce");
}

/// The documents of before M3-T11 have no mirror: off, and not written.
#[test]
fn the_golden_documents_have_the_mirror_off() {
    for (name, text) in GOLDEN {
        let doc: Document = serde_json::from_str(text).expect("a golden document");
        assert!(!doc.symmetry, "{name}");
        assert_eq!(doc.edges.centres().len(), 0, "{name}");
    }
}

fn centre_kind() -> impl Strategy<Value = Option<CentreKind>> {
    prop_oneof![
        Just(None),
        Just(Some(CentreKind::Fold)),
        Just(Some(CentreKind::Seam)),
        Just(Some(CentreKind::Open)),
    ]
}

proptest! {
    /// The mirror and any kinds of the centre edges, with their margins (M3-T11): written and
    /// read back, the same document and the same bytes, pretty or not.
    #[test]
    fn the_mirror_and_the_centres_read_back(
        on in any::<bool>(),
        centres in proptest::collection::vec(
            (0..4_u32, any::<bool>(), centre_kind(), proptest::option::of(0.0..=50.0_f64)),
            0..8,
        ),
    ) {
        let mut doc = Document::default();
        for id in 0..4 {
            doc.apply(&Edit::AddPiece {
                id: PieceId(id),
                seed: Anchor { face: id, u: 0.25, v: 0.25 },
                name: Box::default(),
            })
            .expect("a new piece");
        }
        doc.apply(&Edit::SetSymmetry { on: true }).expect("a switch");
        for (piece, back, kind, mm) in centres {
            let edge = EdgeKey {
                piece: PieceId(piece),
                curve: if back { CurveId::CENTRE_BACK } else { CurveId::CENTRE_FRONT },
            };
            doc.apply(&Edit::SetEdgeCentre { edge, kind }).expect("a centre");
            doc.apply(&Edit::SetEdgeAllowance { edge, mm }).expect("a margin");
        }
        doc.apply(&Edit::SetSymmetry { on }).expect("a switch");
        let text = serde_json::to_string(&doc).expect("a document serializes");
        let read: Document = serde_json::from_str(&text).expect("reads back");
        prop_assert_eq!(&read, &doc);
        prop_assert_eq!(text.contains("symmetry"), on);
        prop_assert_eq!(serde_json::to_string(&read).expect("serializes"), text);
        let read: Document = serde_json::from_str(&pretty(&doc)).expect("reads back");
        prop_assert_eq!(pretty(&read), pretty(&doc));
    }

    /// Any measurement in its range, to the last bit: written and read back, the same bits
    /// and the same bytes. (Allowances and drops: `tests/edges_model.rs`.)
    #[test]
    fn any_value_reads_back_bit_for_bit(
        fractions in proptest::collection::vec(0.0..=1.0_f64, Measurement::ALL.len()),
    ) {
        let mut doc = Document::default();
        for (key, t) in Measurement::ALL.into_iter().zip(&fractions) {
            let spec = key.spec();
            let value_mm = (spec.min_mm + t * (spec.max_mm - spec.min_mm)).clamp(spec.min_mm, spec.max_mm);
            doc.apply(&Edit::SetMeasurement { key, value_mm }).expect("in range");
        }
        let text = serde_json::to_string(&doc).expect("a document serializes");
        let read: Document = serde_json::from_str(&text).expect("reads back");
        for key in Measurement::ALL {
            prop_assert_eq!(read.avatar.measurements.get(key).to_bits(), doc.avatar.measurements.get(key).to_bits());
        }
        prop_assert_eq!(serde_json::to_string(&read).expect("serializes"), text);
    }
}
