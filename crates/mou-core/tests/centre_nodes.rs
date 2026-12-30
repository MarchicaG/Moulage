//! The nodes the garments traced for the mirror keep on the centre are where they were in
//! the half garment (review of M3 stage B, M1).
//!
//! The recipe (`trace_for_mirror`) takes the lines along the centres away and leaves their
//! nodes on the middle line of the mesh. It used to move each onto the nearest **vertex** of
//! that line, up to 9 mm along it: a waist 7 mm lower at the centre back, a line that
//! arrives at the centre 2 degrees off square for each millimetre. A node belongs on the
//! nearest **point**, inside an edge of the ring.

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use make_golden::{Folded, GOLDEN_SIZE, apply_size, engine_at_golden_size, golden_dir, replay};
use mou_core::{Command, Engine, NodeId};

/// How far a node of the centre may be from its height in the half garment, mm.
const HEIGHT_TOL_MM: f32 = 0.5;

/// The nine sizes of the table.
const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

fn height(engine: &Engine, id: NodeId) -> f32 {
    let body = &engine.scene().body;
    let surface = body.surface();
    let at = engine.document().lines.node(id).expect("a node");
    body.surface_point(at)
        .expect("on the body")
        .position(surface.topo, surface.pos)
        .y
}

#[test]
fn a_node_of_the_centre_keeps_its_height() {
    for garment in Folded::ALL {
        let dir = golden_dir();
        let text = std::fs::read_to_string(dir.join(garment.half().dir()).join("project.json"))
            .expect("the half garment");
        let half_doc = serde_json::from_str(&text).expect("a document");
        let json = std::fs::read_to_string(dir.join(garment.dir()).join("project.json"))
            .expect("the folded garment");
        let mut worst = 0.0_f32;
        for size in SIZES {
            let mut half = engine_at_golden_size();
            replay(&mut half, &half_doc);
            let mut folded = Engine::new();
            folded.submit(Command::LoadDocument { json: json.clone() });
            folded.process();
            if size != GOLDEN_SIZE {
                apply_size(&mut half, size, 50);
                apply_size(&mut folded, size, 50);
            }
            half.settle();
            folded.settle();
            let ids: Vec<NodeId> = folded
                .document()
                .lines
                .curves()
                .flat_map(|c| c.nodes.iter().copied())
                .collect();
            assert!(ids.len() > 10, "the nodes of the garment");
            for id in ids {
                if half.document().lines.node(id).is_none() {
                    continue;
                }
                let d = (height(&folded, id) - height(&half, id)).abs();
                worst = worst.max(d);
            }
        }
        println!("{}: worst {worst:.3} mm", garment.dir());
        assert!(
            worst < HEIGHT_TOL_MM,
            "{}: a node is {worst:.2} mm off its height",
            garment.dir()
        );
    }
}
