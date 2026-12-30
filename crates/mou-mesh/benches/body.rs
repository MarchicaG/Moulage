//! Benchmarks of the chain that turns measurements into a body (decision
//! D27), on the real asset: fitting, morph, normals, tailoring form, ease.
//! Budgets in `benches/budgets.json` (docs/plans/M1.md, section 7;
//! docs/plans/M2-forma.md, section 4; docs/plans/M3-d.md for the ease).
//!
//! The four steps run once per frame while a measurement is dragged, so
//! each is measured on what a drag does: one call, from the measurements of
//! a size to the body of that size. The fit always starts from the neutral
//! body, so its cost does not depend on the call before; the sizes are
//! cycled so that the numbers are an average over small and large bodies.
//! The stencil of the form is built once, when the body is loaded.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use glam::Vec3A;
use mou_mesh::body::{
    BodyAsset, EASE_MAX_MM, EaseField, EaseWorkspace, Fitter, FormStencil, FormWorkspace,
    LegStencil, LegWorkspace, MorphWeights, PassageWorkspace, SIZES_IT, SizeRow, WaistHold,
    apply_ease, apply_ease_held, apply_form, apply_legs, apply_morph, passage_girths,
};
use mou_mesh::vertex_normals;

/// The asset under version control.
const ASSET: &[u8] = include_bytes!("../../../assets/body/female-v1.moubody");

fn body(c: &mut Criterion) {
    let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
    let targets = SIZES_IT.map(|row| row.measurements());
    let mut fitter = Fitter::new(&asset);

    // The weights and the bodies of the nine sizes.
    let weights: Vec<MorphWeights> = targets
        .iter()
        .map(|target| {
            let mut weights = MorphWeights::zero();
            let fit = fitter.fit(target, &mut weights);
            // Guard: the benchmark must measure fits that end where they should.
            assert!(fit.converged, "{target:?}");
            weights
        })
        .collect();
    let bodies: Vec<Vec<Vec3A>> = weights
        .iter()
        .map(|weights| {
            let mut positions = vec![Vec3A::ZERO; asset.neutral.len()];
            apply_morph(&asset, weights, &mut positions);
            positions
        })
        .collect();

    let mut group = c.benchmark_group("body");

    group.bench_function("fit", |b| {
        let mut out = MorphWeights::zero();
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % targets.len();
            black_box(fitter.fit(black_box(&targets[i]), &mut out))
        });
    });

    group.bench_function("morph_apply", |b| {
        let mut positions = vec![Vec3A::ZERO; asset.neutral.len()];
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % weights.len();
            apply_morph(&asset, black_box(&weights[i]), &mut positions);
            black_box(positions[0]);
        });
    });

    group.bench_function("normals", |b| {
        let mut normals = vec![Vec3A::ZERO; asset.neutral.len()];
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % bodies.len();
            vertex_normals(&asset.topology, black_box(&bodies[i]), &mut normals);
            black_box(normals[0]);
        });
    });

    group.bench_function("form", |b| {
        let stencil = FormStencil::new(&asset).expect("the body has a form");
        let mut ws = FormWorkspace::default();
        let mut form = vec![Vec3A::ZERO; asset.neutral.len()];
        // Guard: the benchmark must measure a form that does its work.
        let stats = apply_form(&stencil, &bodies[3], 1.0, &mut ws, &mut form);
        assert!(stats.lifted > 300 && stats.max_lift_mm > 10.0, "{stats:?}");
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % bodies.len();
            black_box(apply_form(
                &stencil,
                black_box(&bodies[i]),
                1.0,
                &mut ws,
                &mut form,
            ))
        });
    });

    // The girths a garment has to get past (M8-T01): once per body.
    group.bench_function("passage", |b| {
        let mut ws = PassageWorkspace::default();
        // Guard: the benchmark must measure girths that are there.
        let girths = passage_girths(&asset, &bodies[3], &mut ws);
        assert!(
            girths.head.body_mm > 500.0 && girths.foot.body_mm > 240.0,
            "{girths:?}"
        );
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % bodies.len();
            black_box(passage_girths(&asset, black_box(&bodies[i]), &mut ws))
        });
    });

    group.bench_function("form_stencil", |b| {
        b.iter(|| black_box(FormStencil::new(black_box(&asset))).is_ok());
    });

    group.finish();
}

/// The ease (M3-T30): the field of a form, and the surface at an ease from
/// it.
fn ease(c: &mut Criterion) {
    let asset = BodyAsset::decode(ASSET).expect("the versioned asset decodes");
    // The forms of the nine sizes: what the ease is taken from.
    let forms: Vec<Vec<Vec3A>> = {
        let stencil = FormStencil::new(&asset).expect("the body has a form");
        let mut fitter = Fitter::new(&asset);
        let mut ws = FormWorkspace::default();
        let form_of = |row: &SizeRow| {
            let mut weights = MorphWeights::zero();
            assert!(fitter.fit(&row.measurements(), &mut weights).converged);
            let mut skin = vec![Vec3A::ZERO; asset.neutral.len()];
            apply_morph(&asset, &weights, &mut skin);
            let mut form = vec![Vec3A::ZERO; skin.len()];
            apply_form(&stencil, &skin, 1.0, &mut ws, &mut form);
            form
        };
        SIZES_IT.iter().map(form_of).collect()
    };
    let mut group = c.benchmark_group("body");

    // A frame of the drag of the ease slider: the field is that of the form,
    // the ease goes up and down the slider.
    group.bench_function("ease", |b| {
        let mut ws = EaseWorkspace::default();
        let mut field = EaseField::new();
        let form = &forms[3];
        let found = field.rebuild(&asset, form, &mut ws);
        let mut out = vec![Vec3A::ZERO; form.len()];
        // Guard: the benchmark must measure an ease that holds vertices back.
        let stats = apply_ease(&field, form, EASE_MAX_MM, &mut out);
        assert!(
            found.held > 300 && stats.held == found.held,
            "{found:?} {stats:?}"
        );
        let mut i = 0_u8;
        b.iter(|| {
            i = (i + 1) % 16;
            let mm = EASE_MAX_MM * f32::from(i + 1) / 16.0;
            black_box(apply_ease(&field, black_box(form), mm, &mut out))
        });
    });

    // The same frame on a garment that hangs from the waist (M8): the hold is
    // found again at every frame, as the scene does.
    group.bench_function("ease_held", |b| {
        let mut field = EaseField::new();
        let form = &forms[3];
        field.rebuild(&asset, form, &mut EaseWorkspace::default());
        let mut out = vec![Vec3A::ZERO; form.len()];
        let mut i = 0_u8;
        b.iter(|| {
            i = (i + 1) % 16;
            let mm = EASE_MAX_MM * f32::from(i + 1) / 16.0;
            let hold = WaistHold::new(&asset, form, 10.0, 0.0).expect("a waist");
            black_box(apply_ease_held(
                &field,
                black_box(form),
                mm,
                &hold,
                &mut out,
            ))
        });
    });

    // The legs of the garment on that surface (M7, D164): part of the same frame.
    group.bench_function("legs", |b| {
        let mut field = EaseField::new();
        field.rebuild(&asset, &forms[3], &mut EaseWorkspace::default());
        let mut eased = vec![Vec3A::ZERO; forms[3].len()];
        apply_ease(&field, &forms[3], 10.0, &mut eased);
        let legs = LegStencil::new(&asset).expect("the body has legs");
        let mut ws = LegWorkspace::default();
        let mut out = eased.clone();
        // Guard: the benchmark must measure legs that move.
        assert!(apply_legs(&legs, 1.0, &mut ws, field.normals(), &mut out) > 20.0);
        b.iter(|| {
            out.copy_from_slice(&eased);
            black_box(apply_legs(
                &legs,
                1.0,
                &mut ws,
                field.normals(),
                black_box(&mut out),
            ))
        });
    });

    // What a frame of a drag of a measurement would add if the field
    // followed the form: one rebuild per form, the sizes in turn.
    group.bench_function("ease_field", |b| {
        let mut ws = EaseWorkspace::default();
        let mut field = EaseField::new();
        let mut i = 0;
        b.iter(|| {
            i = (i + 1) % forms.len();
            black_box(field.rebuild(&asset, black_box(&forms[i]), &mut ws))
        });
    });

    group.finish();
}

// The cut benchmarks use the same asset and live here until they have a
// target of their own (M2-T04, M2-T05).
#[cfg(feature = "cut")]
#[path = "cut/overlay.rs"]
mod cut_overlay;

#[cfg(feature = "cut")]
#[path = "cut/mesh.rs"]
mod cut_mesh;

#[cfg(feature = "cut")]
criterion_group!(
    benches,
    body,
    ease,
    cut_overlay::cut_overlay,
    cut_mesh::cut_mesh
);
#[cfg(not(feature = "cut"))]
criterion_group!(benches, body, ease);
criterion_main!(benches);
