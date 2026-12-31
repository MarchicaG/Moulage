//! The shape of trousers pulled on by an elastic (M11, T4): wider from the waist down to the crotch, and
//! below it the trousers they were.

#[path = "common/elastic.rs"]
#[allow(dead_code)]
mod elastic;
#[path = "common/fly.rs"]
#[allow(dead_code)]
mod fly;

use elastic::{closed, elastic, shown};
use fly::{WAIST, points, view};
use glam::DVec2;
use mou_core::scene::entry::Verdict;
use mou_core::{CurveId, Engine};

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
const HEM: CurveId = CurveId(1);
const INSEAM: CurveId = CurveId(4);

/// The points of the edges along `curve`, piece by piece, each from the first point of the hem.
fn from_hem(engine: &Engine, piece: usize, curve: CurveId) -> Vec<DVec2> {
    let edges = &view(engine).pieces[piece].edges;
    let along = |curve| edges.iter().filter(move |e| e.curve == curve);
    let hem = points(engine, along(HEM).next().expect("a hem").span)[0];
    let own = along(curve).flat_map(|e| points(engine, e.span));
    own.map(|p| p - hem).collect()
}

/// How wide the piece is `up` mm above the first point of its hem.
fn width(engine: &Engine, piece: usize, up: f64) -> f64 {
    let own = &view(engine).pieces[piece];
    let hem = own.edges.iter().find(|e| e.curve == HEM).expect("a hem");
    let y = points(engine, hem.span)[0].y - up;
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for w in points(engine, own.outline).windows(2) {
        if (w[0].y <= y) != (w[1].y <= y) {
            let x = w[0].x + (y - w[0].y) / (w[1].y - w[0].y) * (w[1].x - w[0].x);
            (low, high) = (low.min(x), high.max(x));
        }
    }
    high - low
}

/// The largest angle between two steps of the waist, degrees.
fn corner(engine: &Engine, piece: usize) -> f64 {
    let edges = view(engine).pieces[piece].edges.iter();
    let bends = edges.filter(|e| e.curve == WAIST).flat_map(|e| {
        let line = points(engine, e.span);
        let bend = |w: &[DVec2]| (w[1] - w[0]).angle_to(w[2] - w[1]).to_degrees().abs();
        line.windows(3).map(bend).collect::<Vec<_>>()
    });
    bends.fold(0.0, f64::max)
}

#[test]
fn trousers_open_above_the_crotch_alone() {
    for name in ["pantaloni", "pantaloni-patta"] {
        for size in SIZES {
            let of = format!("{name} {size}");
            let mut engine = closed(name, size);
            let count = view(&engine).pieces.len();
            let shape = |engine: &Engine| -> Vec<_> {
                let leg = |k| (from_hem(engine, k, HEM), from_hem(engine, k, INSEAM));
                (0..count).map(leg).collect()
            };
            let widths = |engine: &Engine| -> Vec<_> {
                let at = |k| [100.0, 300.0, 550.0].map(|up| width(engine, k, up));
                (0..count).map(at).collect()
            };
            let lens = |engine: &Engine| -> Vec<_> {
                let edges = view(engine).pieces.iter().flat_map(|p| &p.edges);
                let others = edges.filter(|e| e.curve != WAIST);
                others.map(|e| (e.curve, e.len_mm.to_bits())).collect()
            };
            let before = (shape(&engine), widths(&engine), lens(&engine));
            elastic(&mut engine, WAIST, Some(25.0));

            // Every size opens, the darted back too, and as much as the hips below want.
            let own = shown(&engine);
            assert_eq!(own.problem, None, "{of}");
            let body = own.stretch_mm + 40.0;
            assert!((own.ring_mm - body).abs() < 2.0, "{of}: {own:?}");
            let entry = view(&engine).entry.as_ref().expect("a verdict");
            assert_eq!(entry.verdict, Verdict::Yes, "{of}");

            // The hem, the inside leg and the leg up to the crotch where they were.
            let near = |a: &[DVec2], b: &[DVec2]| {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.distance(*b) < 1e-3)
            };
            for (k, (a, b)) in before.0.iter().zip(shape(&engine)).enumerate() {
                assert!(near(&a.0, &b.0) && near(&a.1, &b.1), "{of}: piece {k}");
            }
            for (a, b) in before.1.iter().zip(widths(&engine)) {
                assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3), "{of}");
            }
            // The crotch and the sides as long as they were, to the bit: what is sewn still matches.
            assert_eq!(lens(&engine), before.2, "{of}");
            let off = view(&engine).seams.iter().filter_map(|s| s.diff_mm);
            assert!(off.fold(0.0, f64::max) < 1.0, "{of}");
            // The most is at 38, 6.15 on the front: it opens the most.
            for k in 0..count {
                assert!(corner(&engine, k) < 6.5, "{of}: {}", corner(&engine, k));
            }
        }
    }
}
