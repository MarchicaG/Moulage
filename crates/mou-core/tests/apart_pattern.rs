//! A top and a skirt that do not touch, in one document: the pattern of each is the one it has
//! alone, to the bit, whatever the ease (`docs/plans/M8-agio-vita.md`, "Due capi in un
//! documento"), and so is the place of every vertex of it posed on the body. Each garment has its
//! own body with the ease (`scene::hang`, "Garments apart"): the ease of the skirt is held at its
//! waist as if the top were not there, and the top keeps its own.
#![cfg(not(target_arch = "wasm32"))]

#[allow(dead_code)]
#[path = "common/apart.rs"]
mod apart;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use apart::{Top, alone, two, two_with_shoulders};
use mou_core::{Command, Edit, Engine, GestureId, Mode, PieceId};

/// The seam line of every piece, as bits.
type Outlines = Vec<(PieceId, Vec<[u64; 2]>)>;

/// What is derived from a document at a size and an ease.
struct Derived {
    pattern: Outlines,
    /// Whether the ease is held at the waist, and at the bust.
    held: [bool; 2],
    /// Where every vertex of the garment is posed on the body, as bits, sorted.
    posed: Vec<[u32; 3]>,
}

/// The pattern and the pose of `json` at `size` with `ease` mm.
fn derived(json: &str, size: u32, ease: f32) -> Derived {
    let mut e = Engine::new();
    e.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    e.submit(Command::Edit {
        edit: Edit::SetEase { mm: ease },
        gesture: None,
    });
    e.submit(Command::ApplySize {
        size,
        gesture: GestureId(3),
    });
    e.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    e.submit(Command::SetWorn { on: true });
    e.settle();
    let scene = e.scene();
    let outline = |id: PieceId| {
        let piece = scene.pattern.outline(id).expect("a piece of the pattern");
        assert!(piece.points.len() > 3, "{id:?} is not flattened");
        let bits = |p: &glam::DVec2| [p.x.to_bits(), p.y.to_bits()];
        (id, piece.points.iter().map(bits).collect())
    };
    let pieces = e.document().pieces.ids().iter().map(|&id| outline(id));
    let garment = scene.drape.garment().expect("a garment to wear");
    let at = |p: &[f32; 4]| [p[0], p[1], p[2]].map(f32::to_bits);
    let mut posed: Vec<_> = garment.positions.iter().map(at).collect();
    posed.sort_unstable();
    Derived {
        pattern: pieces.collect(),
        held: [scene.body.waist_held(), scene.body.bust_held()],
        posed,
    }
}

/// The garments of `json`, whose top is `top`: each as in the document of the two and alone, on
/// paper and as it is posed on the body.
fn each_as_alone(name: &str, json: &str, top: Top, eases: &[f32]) {
    let [upper, lower] = [true, false].map(|keep_top| alone(json, top, keep_top));
    for size in [38, 44, 54] {
        for &ease in eases {
            let both = derived(json, size, ease);
            let (upper, lower) = (derived(&upper, size, ease), derived(&lower, size, ease));
            let what = format!("{name} {size}, {ease} mm");
            assert_eq!(
                both.pattern.len(),
                upper.pattern.len() + lower.pattern.len(),
                "{what}"
            );
            for (id, alone) in upper.pattern.iter().chain(&lower.pattern) {
                let here = both.pattern.iter().find(|(other, _)| other == id);
                let (_, here) = here.expect("a piece");
                assert!(here == alone, "{what}: piece {id:?} is not as alone");
            }
            let mut posed = [upper.posed, lower.posed].concat();
            posed.sort_unstable();
            assert!(
                both.posed == posed,
                "{what}: the pose is not that of each alone"
            );
            // The skirt alone hangs from the waist: with ease, that is where it is held.
            assert_eq!(lower.held, [ease > 0.0, false], "{what}: the skirt alone");
            let or = |k: usize| upper.held[k] || lower.held[k];
            assert_eq!(both.held, [or(0), or(1)], "{what}: what is held");
        }
    }
}

#[test]
fn under_a_top_without_straps_each_is_as_alone() {
    let (json, top) = two();
    each_as_alone("fascia", &json, top, &[0.0, 5.0, 10.0, 20.0]);
}

#[test]
fn under_a_bodice_each_is_as_alone() {
    let (json, top) = two_with_shoulders();
    each_as_alone("corpetto", &json, top, &[0.0, 10.0, 20.0]);
}
