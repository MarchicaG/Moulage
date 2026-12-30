//! `body/place_point` (M6-T03, budget 0.2 ms in `benches/budgets.json`): one point of a
//! sketch placed on the body, as the check of a sketch places each of up to 40 points. The
//! body is the tailoring form of size 44, the surface the lines of a document lie on; the
//! placements cycled through are those of the sketches of M6 (`docs/plans/M6-note.md`,
//! "Da M6-T01"): six on a reference line, four crossings, seven along a taut line. The
//! mean is what 40 such points cost, divided by 40. The slowest are a crossing with a side
//! line (the whole ring is sampled) and a long taut line, about 30 µs each (Apple M-series).
//!
//! With `MOU_BENCH_NOTES` set, the time of each placement is printed too.

#[path = "../tests/common/body.rs"]
mod body;

use std::hint::black_box;
use std::time::Instant;

use body::{Body, asset};
use criterion::{Criterion, criterion_group, criterion_main};
use mou_geodesic::{Along, TautPlacer};
use mou_mesh::body::{FormStencil, Half, LandmarkKey as L, Placer, RefLineKey as R, RefPoints};

/// A placement of a sketch.
#[derive(Clone, Copy, Debug)]
enum Place {
    OnLine(R, L, L, f32),
    Cross(R, R, Half),
    Toward(L, L, Along),
}

const PLACES: [Place; 17] = [
    Place::OnLine(R::Waist, L::WaistFront, L::WaistSideL, 0.5),
    Place::OnLine(R::Waist, L::WaistSideL, L::WaistBack, 0.5),
    Place::OnLine(R::Waist, L::WaistBack, L::WaistSideR, 0.5),
    Place::OnLine(R::Waist, L::WaistSideR, L::WaistFront, 0.5),
    Place::OnLine(R::SideL, L::UnderarmL, L::WaistSideL, 0.25),
    Place::OnLine(R::SideR, L::UnderarmR, L::WaistSideR, 0.25),
    Place::Cross(R::Hips, R::CenterFront, Half::Front),
    Place::Cross(R::Hips, R::SideL, Half::Any),
    Place::Cross(R::Hips, R::CenterBack, Half::Back),
    Place::Cross(R::Hips, R::SideR, Half::Any),
    Place::Toward(L::NeckSideL, L::ShoulderL, Along::Fraction(0.3)),
    Place::Toward(L::NeckFront, L::WaistFront, Along::FromStart(70.0)),
    Place::Toward(L::NeckBack, L::WaistBack, Along::FromStart(90.0)),
    Place::Toward(L::NeckBack, L::UnderarmL, Along::Fraction(0.5)),
    Place::Toward(L::NeckBack, L::UnderarmR, Along::Fraction(0.5)),
    Place::Toward(L::WaistSideL, L::BustApexL, Along::BeforeEnd(15.0)),
    Place::Toward(L::WaistFront, L::BustApexR, Along::BeforeEnd(80.0)),
];

fn place_point(c: &mut Criterion) {
    let asset = asset();
    let stencil = FormStencil::new(&asset).expect("a form");
    let body = Body::of_size(&asset, 44).form(&stencil);
    let mut points = RefPoints::new();
    points.refresh(&asset.refs, &body.topo, &body.pos);
    let placer = Placer::new(&body.topo, &asset.refs, &points);
    let mut taut = TautPlacer::new(&body.topo);
    let surface = body.surface();
    let landmark = |key| asset.refs.landmark(key).expect("the landmark");
    let mut place = |p: Place| match p {
        Place::OnLine(line, from, to, t) => placer.on_ref_line(line, from, to, t),
        Place::Cross(a, b, half) => placer.crossing(a, b, half),
        Place::Toward(from, to, along) => {
            taut.point_along(&surface, landmark(from), landmark(to), along)
        }
    };
    // Guard: the benchmark must measure placements that are found.
    for p in PLACES {
        assert!(place(p).is_some(), "{p:?}");
    }
    if std::env::var_os("MOU_BENCH_NOTES").is_some() {
        for p in PLACES {
            let start = Instant::now();
            for _ in 0..100 {
                black_box(place(p));
            }
            eprintln!("body/place_point: {p:?} {:?}", start.elapsed() / 100);
        }
    }
    let mut group = c.benchmark_group("body");
    let mut i = 0;
    group.bench_function("place_point", |b| {
        b.iter(|| {
            i = (i + 1) % PLACES.len();
            black_box(place(black_box(PLACES[i])))
        });
    });
    group.finish();
}

criterion_group!(benches, place_point);
criterion_main!(benches);
