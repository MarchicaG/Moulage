//! The buttoned centre seen on the garment as worn (M8, T7 and T8).
//!
//! `MOU_BUTTONS_DUMP=<folder>` writes the views to look at as BMPs.
//!
//! Without a GPU adapter the tests print a warning and pass, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;
#[allow(dead_code)]
#[path = "common/shot.rs"]
mod shot;

use drape_app::{Clock, app_sized, gpu_or_skip, positions};
use glam::Vec3;
use mou_core::{App, Command, CurveId, DrapeState, Edit, FabricPreset, GestureId, ViewPreset};
use mou_render::PhysicalSize;
use shot::{BODY_GREY, Eye, HEIGHT, WIDTH, read_pixels, shot, write_bmp};

const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");
const GUIDATA: &str = include_str!("../../../tests/golden/gonna-guidata/project.json");

fn buttons(app: &mut App, curve: CurveId, mm: u8) {
    let engine = app.engine_mut();
    engine.submit(Command::SetButtons {
        curve,
        mm: Some(mm),
        gesture: GestureId(1),
    });
    engine.settle();
    assert!(engine.scene().pattern.laps().held().count() > 0);
}

fn edit(app: &mut App, edit: Edit) {
    let engine = app.engine_mut();
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    engine.settle();
}

/// `json`, with buttons of so many mm `along` a centre, worn and at rest.
fn worn(json: &str, size: u32, along: Option<(CurveId, u8)>) -> Option<(App, Clock)> {
    let gpu = gpu_or_skip()?;
    let mut app = app_sized(gpu, json, PhysicalSize::new(WIDTH, HEIGHT), size);
    app.set_drape_speed(4.0);
    app.engine_mut().submit(Command::SetWorn { on: true });
    if let Some((curve, mm)) = along {
        buttons(&mut app, curve, mm);
    }
    let mut clock = Clock(0.0);
    clock.frame(&mut app);
    clock.until_still(&mut app);
    Some((app, clock))
}

/// The shader and the data agree on how high the lap above stands.
#[test]
fn the_lap_of_the_shader_is_as_high_as_that_of_the_data() {
    let shader = include_str!("../../mou-render/src/shaders/buttons.wgsl");
    let mm = mou_core::scene::worn_buttons::LAP_LIFT_MM;
    let line = format!("const LAP_LIFT: f32 = {mm:.1};");
    assert!(shader.contains(&line), "{line}");
}

/// The mean angle, degrees, of the garment of `app` across its centre front, over a hinge every
/// edge on it.
fn across_the_centre(app: &App) -> f32 {
    let at = positions(app);
    let garment = app.engine().scene().drape.garment().expect("worn");
    let on = |v: u32| at[v as usize].x.abs() < 0.5 && at[v as usize].z > 0.0;
    let beyond = |h: &[u32; 4]| at[h[2] as usize].x * at[h[3] as usize].x < 0.0;
    let across = garment.hinges.iter().map(|h| h.v);
    let angles: Vec<f32> = across
        .filter(|v| on(v[0]) && on(v[1]) && beyond(v))
        .map(|v| {
            let [a, b, c, d] = v.map(|v| at[v as usize]);
            let side = |p: Vec3| (b - a).normalize().cross(p - a).normalize();
            (-side(c)).dot(side(d)).clamp(-1.0, 1.0).acos().to_degrees()
        })
        .collect();
    assert!(angles.len() > 20, "{} hinges", angles.len());
    #[allow(clippy::cast_precision_loss)] // a few dozen
    let count = angles.len() as f32;
    angles.iter().sum::<f32>() / count
}

/// Fallen, the garment is closed on its centre where every button is, and the cloth goes across
/// it as smoothly as where it is on the fold: what is left is how round the body is.
#[test]
fn the_centre_stays_closed_and_flat() {
    for (name, json, size) in [
        ("abito", ABITO, 38),
        ("abito", ABITO, 46),
        ("guidata", GUIDATA, 38),
        ("guidata", GUIDATA, 46),
    ] {
        let Some((app, _)) = worn(json, size, None) else {
            return;
        };
        let fold = across_the_centre(&app);
        let buttoned = Some((CurveId::CENTRE_FRONT, 18));
        let Some((app, _)) = worn(json, size, buttoned) else {
            return;
        };
        let at = positions(&app);
        let mut gap = 0.0_f32;
        for b in &app.engine().scene().drape.buttons().buttons {
            let [p, q, r, s] = b.at.map(|v| at[v as usize]);
            gap = gap.max(p.distance(r)).max(q.distance(s));
        }
        let own = across_the_centre(&app);
        println!("{name} {size}: {gap:.2} mm apart, {own:.1} degrees, {fold:.1} on the fold");
        assert!(gap < 1.0, "{name} {size}: {gap} mm apart");
        assert!(own < fold + 1.0, "{name} {size}: {own} degrees, {fold}");
    }
}

/// The colours of the image differ where the buttons are and nowhere far from the centre; the
/// buttons put on a garment at rest are seen in the next frame.
#[test]
fn the_buttons_are_seen_on_the_centre() {
    let Some((mut app, mut clock)) = worn(ABITO, 44, Some((CurveId::CENTRE_FRONT, 12))) else {
        return;
    };
    let eye = Eye::of(ViewPreset::Front);
    shot(&mut app, &mut clock, eye, BODY_GREY);
    let small = clock.steady(&mut app, BODY_GREY, read_pixels);
    let rest = positions(&app);
    buttons(&mut app, CurveId::CENTRE_FRONT, 30);
    clock.frame(&mut app);
    let wide = read_pixels(&app);
    let moved = positions(&app);
    let most = rest.iter().zip(&moved).map(|(a, b)| a.distance(*b));
    assert!(
        most.fold(0.0_f32, f32::max) < 1.0,
        "it starts from where it was"
    );
    let (mut near, mut far) = (0, 0);
    for (i, (a, b)) in small
        .as_chunks::<4>()
        .0
        .iter()
        .zip(wide.as_chunks::<4>().0)
        .enumerate()
    {
        if a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 24) {
            let x = u32::try_from(i).expect("small") % WIDTH;
            if x.abs_diff(WIDTH / 2) < 40 {
                near += 1;
            } else {
                far += 1;
            }
        }
    }
    println!("{near} pixels changed at the centre, {far} elsewhere");
    assert!(near > 200 && far * 20 < near, "{near} {far}");
    clock.until_still(&mut app);
    assert_eq!(app.engine().drape_view().state, DrapeState::Still {});
}

/// The images to look at, only when they are asked for.
#[test]
fn views_to_look_at() {
    let Ok(dir) = std::env::var("MOU_BUTTONS_DUMP") else {
        return;
    };
    let near = |view, zoom: f32, spot: [f32; 2]| {
        Eye::near(view, zoom, spot.map(|s| (s * zoom - 0.5) / (zoom - 1.0)))
    };
    for (name, json, curve, view) in [
        (
            "abito-davanti",
            ABITO,
            CurveId::CENTRE_FRONT,
            ViewPreset::Front,
        ),
        (
            "gonna-davanti",
            GUIDATA,
            CurveId::CENTRE_FRONT,
            ViewPreset::Front,
        ),
        (
            "gonna-dietro",
            GUIDATA,
            CurveId::CENTRE_BACK,
            ViewPreset::Back,
        ),
    ] {
        let Some((mut app, mut clock)) = worn(json, 44, Some((curve, 18))) else {
            return;
        };
        if json == GUIDATA {
            let waist = CurveId(0);
            let mm = Some(40.0);
            edit(&mut app, Edit::SetBand { curve: waist, mm });
        }
        for fabric in [FabricPreset::Tela, FabricPreset::Jeans, FabricPreset::Seta] {
            edit(&mut app, Edit::SetFabric { fabric });
            clock.frame(&mut app);
            clock.until_still(&mut app);
            let key = format!("{fabric:?}").to_lowercase();
            for (what, eye) in [
                ("intero", Eye::of(view)),
                ("vicino", near(view, 4.0, [0.5, 0.36])),
                ("vita", near(view, 6.0, [0.5, 0.42])),
                ("macro", near(view, 14.0, [0.5, 0.46])),
            ] {
                let pixels = shot(&mut app, &mut clock, eye, BODY_GREY);
                write_bmp(&format!("{dir}/{name}-{key}-{what}.bmp"), &pixels);
            }
        }
    }
}
