//! Probe of the sleeve (M3-T19): does a short sleeve traced on the arm of the body come out
//! as a usable piece? Not a feature and not a check of the build: what it prints decides the
//! content of T34 (plan M3, section 2.5 and task T19).
//!
//! On the golden bodice the sleeve is drawn with the edits of the engine
//! (`common/garments.rs`, [`garments::sleeve`]): the armhole of the bodice is its crown, a
//! ring round the arm halfway between the armpit and the elbow its hem, a line under the arm
//! opens the tube. At the sizes 38, 44 and 54, with "Manichino" on and off, it reads from
//! the protocol: the status of the pieces, the problems of the lines, the issue of the
//! flattening with "tira" and "avanza", the crown against the armhole of the bodice (front
//! and back), the turns of the outline in the plane round the armpit, the measures of the
//! flat sleeve, whether the line under the arm falls back to a taut stretch, and whether the
//! PDF exports.
//!
//! ```text
//! cargo test -p mou-core --release --test sleeve_probe -- --ignored --nocapture
//! ```

// Geometry in short names (points `a`, `b`, `p`, the garment `s`), as in the other probes.
#![allow(clippy::many_single_char_names, clippy::similar_names)]

#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

#[allow(clippy::duplicate_mod)]
#[path = "common/lines.rs"]
mod lines;

#[allow(dead_code)]
#[path = "common/garments.rs"]
mod garments;

use garments::{SIZES, Sleeve, SleeveRecipe};
use glam::DVec2;
use mou_core::{
    Command, CurveId, Engine, Event, Mode, Paper, PatternPieceView, PieceId, PieceStatus, UiUpdate,
};

/// The stopping rule of T19: the crown against the armhole, mm, and the largest turn of the
/// outline, degrees.
const CROWN_MM: f64 = 0.5;
const TURN_DEG: f64 = 15.0;
/// How far from the armpit, along the outline, the turns count as "round the armpit", mm.
const NEAR_ARMPIT_MM: f64 = 50.0;

/// The saddle vertex next to the armhole (M3-T03).
const SADDLE_VERTEX: usize = 8340;

/// A full update after one more frame.
fn full(engine: &mut Engine) -> UiUpdate {
    engine.mark_all_dirty();
    engine.process();
    let json = engine
        .write_update_json()
        .expect("a full update")
        .to_owned();
    serde_json::from_str(&json).expect("an update")
}

/// The points of a span of the geometry buffer, mm.
fn points(geometry: &[f32], span: mou_core::Span) -> Vec<DVec2> {
    (span.offset..span.offset + span.count)
        .map(|i| {
            let i = 2 * i as usize;
            DVec2::new(f64::from(geometry[i]), f64::from(geometry[i + 1]))
        })
        .collect()
}

/// The turn between two directions in the plane, degrees, 0 to 180.
fn turn(a: DVec2, b: DVec2) -> f64 {
    a.perp_dot(b).atan2(a.dot(b)).to_degrees().abs()
}

/// The polyline without points closer than 1 µm to the previous one.
fn clean(p: &[DVec2]) -> Vec<DVec2> {
    let mut out: Vec<DVec2> = Vec::with_capacity(p.len());
    for &q in p {
        if out.last().is_none_or(|l| l.distance(q) > 1e-3) {
            out.push(q);
        }
    }
    out
}

/// The largest turn at the inner points of an edge, and the largest within `near` mm of
/// its end `at_end` (true: the last point; false: the first), degrees; with where the
/// largest is: mm from that end, the lengths of its two segments, and the turn of the
/// outline over the 4 mm round it (a corner keeps it, a tight curve sampled sparsely
/// spreads it).
fn edge_turns(p: &[DVec2], near: f64, at_end: bool) -> (f64, f64, [f64; 4]) {
    let p = clean(p);
    let mut arc = vec![0.0];
    for w in p.windows(2) {
        arc.push(arc[arc.len() - 1] + w[0].distance(w[1]));
    }
    let total = arc[arc.len() - 1];
    let (mut all, mut close, mut at) = (0.0_f64, 0.0_f64, [0.0; 4]);
    for i in 1..p.len().saturating_sub(1) {
        let t = turn(p[i] - p[i - 1], p[i + 1] - p[i]);
        let from = if at_end { total - arc[i] } else { arc[i] };
        if t > all {
            all = t;
            let (mut a, mut b) = (i, i);
            while a > 0 && arc[i] - arc[a - 1] <= 2.0 {
                a -= 1;
            }
            while b + 1 < p.len() && arc[b + 1] - arc[i] <= 2.0 {
                b += 1;
            }
            let window = if a < i && b > i {
                turn(p[a + 1] - p[a], p[b] - p[b - 1])
            } else {
                t
            };
            at = [
                from,
                p[i].distance(p[i - 1]),
                p[i].distance(p[i + 1]),
                window,
            ];
        }
        if from <= near {
            close = close.max(t);
        }
    }
    (all, close, at)
}

/// What the probe reads at one size, with the form on or off.
#[derive(Debug, Default)]
struct Reading {
    size: u32,
    form: bool,
    status: Vec<(String, PieceStatus)>,
    /// Lines with a problem: id and problem.
    problems: Vec<String>,
    issue: String,
    refused: String,
    tight: f32,
    loose: f32,
    /// Crown front and back: the sleeve, the bodice, mm.
    crown: [[f64; 2]; 2],
    /// The same stretches of the armhole on the body, mm.
    on_body: [f64; 2],
    /// Largest inner turn of the crown, of the crown within [`NEAR_ARMPIT_MM`] of the
    /// armpit, of the armhole of the bodice there, degrees.
    turns: [f64; 3],
    /// Where the largest turn of the crown is: mm from the armpit, its two segments, mm,
    /// and the turn over 4 mm round it, degrees.
    worst: [f64; 4],
    where_worst: String,
    /// The corners of the sleeve where the crown meets the line under the arm, degrees of
    /// turn.
    corners: [f64; 2],
    /// Height of the crown, width at the biceps, the two sides under the arm, the hem, mm.
    cap_mm: f64,
    biceps_mm: f64,
    underarm_mm: [f64; 2],
    hem_mm: f64,
    /// Stretches of the soft lines that fall back to taut: under the arm, armhole.
    fallback: [u32; 2],
    export: String,
}

impl Reading {
    fn passes(&self) -> bool {
        self.status.iter().all(|(_, s)| *s == PieceStatus::Ok)
            && self.problems.is_empty()
            && self.issue != "Flipped"
            && self.issue != "Overlap"
            && self.issue != "Failed"
            && self.issue != "-"
            && self
                .crown
                .iter()
                .all(|[s, b]| (s - b).abs() <= CROWN_MM && s.is_finite())
            && self.turns[0] <= TURN_DEG
    }

    fn row(&self) -> String {
        let status: Vec<String> = self
            .status
            .iter()
            .map(|(n, s)| format!("{n}={s:?}"))
            .collect();
        format!(
            "{} {}: {} | lines {:?} | flat {} refused {} tira {:.1}% avanza {:.1}% | crown front \
             {:.2}/{:.2} (body {:.2}) back {:.2}/{:.2} (body {:.2}) | turns crown {:.1}°, \
             near armpit {:.1}°, bodice {:.1}° (worst at {:.1} mm from the armpit, segments \
             {:.2}/{:.2} mm, {:.1}° over 4 mm; {}) | corners {:.0}°/{:.0}° | cap {:.0} biceps {:.0} \
             underarm {:.1}/{:.1} hem {:.0} mm | fallback under arm {} armhole {} | pdf {}",
            self.size,
            if self.form { "form" } else { "skin" },
            status.join(" "),
            self.problems,
            self.issue,
            self.refused,
            self.tight,
            self.loose,
            self.crown[0][0],
            self.crown[0][1],
            self.on_body[0],
            self.crown[1][0],
            self.crown[1][1],
            self.on_body[1],
            self.turns[0],
            self.turns[1],
            self.turns[2],
            self.worst[0],
            self.worst[1],
            self.worst[2],
            self.worst[3],
            self.where_worst,
            self.corners[0],
            self.corners[1],
            self.cap_mm,
            self.biceps_mm,
            self.underarm_mm[0],
            self.underarm_mm[1],
            self.hem_mm,
            self.fallback[0],
            self.fallback[1],
            self.export,
        )
    }
}

/// Stretches of soft curve `id`, as drawn on the current working surface, that fall back
/// to taut.
fn fallback_spans(engine: &Engine, id: CurveId) -> u32 {
    let doc = engine.document();
    let curve = doc.lines.curve(id).expect("a curve");
    let body = &engine.scene().body;
    let mut nodes: Vec<_> = curve
        .nodes
        .iter()
        .map(|&n| {
            body.surface_point(doc.lines.node(n).expect("a node"))
                .expect("on the body")
        })
        .collect();
    let closed = curve.nodes.len() > 2 && curve.nodes.first() == curve.nodes.last();
    if closed {
        nodes.pop();
    }
    let mut evaluator = mou_geodesic::CurveEvaluator::new(body.topology());
    let mut out = mou_geodesic::CurvePath::new();
    evaluator
        .evaluate(
            &body.surface(),
            &nodes,
            mou_geodesic::CurveKind::Spline,
            closed,
            &mut out,
        )
        .expect("the curve evaluates")
        .fallback_spans
}

/// The two stretches of the armhole on the body, front then back, mm.
fn armhole_on_body(s: &Sleeve) -> [f64; 2] {
    let engine = &s.engine;
    let derived = engine.scene().curves.get(s.armhole).expect("derived");
    let nodes = &engine
        .document()
        .lines
        .curve(s.armhole)
        .expect("a curve")
        .nodes;
    let points = derived.polyline().points;
    let index = |id| {
        let k = nodes.iter().position(|&n| n == id).expect("on the armhole");
        derived.path().node_index[k] as usize
    };
    let (a, b) = (index(s.shoulder), index(s.armpit));
    let n = points.len();
    let run = |from: usize, to: usize| {
        let (mut len, mut z) = (0.0_f64, 0.0_f32);
        let mut i = from;
        while i != to {
            let j = (i + 1) % n;
            len += f64::from(points[i].distance(points[j]));
            z += points[j].z;
            i = j;
        }
        (len, z)
    };
    let (one, z_one) = run(a.min(b), a.max(b));
    let (other, _) = run(a.max(b), a.min(b));
    if z_one > 0.0 {
        [one, other]
    } else {
        [other, one]
    }
}

/// What is on the armhole `mm` from the armpit along its front or back: the point of the
/// path (vertex, edge or face of the body), and how far along the line the nearest node of
/// the armhole is, mm.
fn locate(s: &Sleeve, front: bool, mm: f64) -> String {
    let engine = &s.engine;
    let derived = engine.scene().curves.get(s.armhole).expect("derived");
    let nodes = &engine
        .document()
        .lines
        .curve(s.armhole)
        .expect("a curve")
        .nodes;
    let points = derived.polyline().points;
    let path = &derived.path().path.points;
    let n = points.len();
    let node_at: Vec<usize> = (0..derived.path().node_index.len())
        .map(|k| derived.path().node_index[k] as usize % n)
        .collect();
    let pit = node_at[nodes
        .iter()
        .position(|&id| id == s.armpit)
        .expect("on the armhole")];
    // Walk from the armpit the way whose first steps go to the front (z > 0) or back.
    let step = if (points[(pit + 3) % n].z > points[pit].z) == front {
        1
    } else {
        n - 1
    };
    let (mut i, mut arc) = (pit, 0.0_f64);
    let mut stops = vec![];
    loop {
        if node_at.contains(&i) {
            stops.push(arc);
        }
        let j = (i + step) % n;
        let d = f64::from(points[i].distance(points[j]));
        if arc + d >= mm {
            break;
        }
        arc += d;
        i = j;
    }
    let mut j = i;
    let mut ahead = arc;
    for _ in 0..n {
        j = (j + step) % n;
        ahead += f64::from(points[(j + n - step) % n].distance(points[j]));
        if node_at.contains(&j) {
            stops.push(ahead);
            break;
        }
    }
    let nearest = stops
        .iter()
        .map(|a| a - mm)
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
        .unwrap_or(f64::NAN);
    // The saddle vertex of M3-T03 (`docs/DECISIONS.md`), where the outline of the bodice
    // has its corner.
    let saddle = engine.scene().body.positions()[SADDLE_VERTEX];
    format!(
        "{:?} then {:?}, nearest node {nearest:+.1} mm, {:.0} mm from vertex {SADDLE_VERTEX}",
        path[i],
        path[(i + step) % n],
        points[i].distance(saddle),
    )
}

fn pattern_piece(update: &UiUpdate, id: PieceId) -> Option<PatternPieceView> {
    update
        .pattern
        .as_ref()?
        .pieces
        .iter()
        .find(|p| p.id == id)
        .cloned()
}

/// Exports on A4: `ok` with the pages, or why not.
fn export(engine: &mut Engine) -> String {
    let _ = full(engine);
    engine.submit(Command::ExportPdf {
        paper: Paper::A4,
        title: Some("Manica".into()),
        sizes: Box::default(),
    });
    engine.process();
    let json = engine.write_update_json().expect("an update").to_owned();
    let update: UiUpdate = serde_json::from_str(&json).expect("an update");
    let bytes = engine.take_export();
    match update
        .events
        .into_iter()
        .find(|e| matches!(e, Event::ExportReady { .. } | Event::CommandRejected { .. }))
    {
        Some(Event::ExportReady { pages, .. }) => format!("ok ({pages} pages, {} B)", bytes.len()),
        Some(Event::CommandRejected { print, .. }) => format!("refused {print:?}"),
        _ => "no outcome".to_owned(),
    }
}

/// The sleeve of `recipe` at `size`, with the form on or off, in the pattern mode, settled.
fn sleeve_at(recipe: SleeveRecipe, size: u32, form: bool) -> Sleeve {
    let mut s = garments::sleeve(recipe);
    if !form {
        make_golden::set_form(&mut s.engine, 0.0);
    }
    make_golden::apply_size(&mut s.engine, size, 50);
    s.engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    garments::settle(&mut s.engine);
    s
}

/// The crown of the sleeve against the armhole of the bodice, its turns and corners, and
/// the height of the crown and the width at the biceps.
fn read_crown(
    s: &Sleeve,
    update: &UiUpdate,
    sleeve: &PatternPieceView,
    geometry: &[f32],
    r: &mut Reading,
) {
    // The crown: the edges of the sleeve along the armhole, and the bodice sewn to each.
    let seams = &update.pattern.as_ref().expect("the table").seams;
    let mut crown_edges = Vec::new();
    for (k, e) in sleeve.edges.iter().enumerate() {
        if e.curve != s.armhole {
            continue;
        }
        let other = seams.iter().find_map(|seam| {
            let [a, b] = seam.sides;
            if a.piece == s.piece && a.edge as usize == k {
                Some(b)
            } else if b.piece == s.piece && b.edge as usize == k {
                Some(a)
            } else {
                None
            }
        });
        let (front, bodice_len) = match other {
            Some(side) => {
                let piece = pattern_piece(update, side.piece).expect("the bodice on the table");
                (
                    side.piece == s.bodice[0],
                    piece.edges[side.edge as usize].len_mm,
                )
            }
            None => (crown_edges.is_empty(), f64::NAN),
        };
        crown_edges.push((k, front, e.len_mm, bodice_len));
    }
    for &(_, front, sleeve_len, bodice_len) in &crown_edges {
        r.crown[usize::from(!front)] = [sleeve_len, bodice_len];
    }
    // Corners: the shoulder is where the two crown edges meet; the armpits are their other
    // ends.
    let edge_points = |k: usize| points(geometry, sleeve.edges[k].span);
    let n_edges = sleeve.edges.len();
    let mut armpits = Vec::new();
    let mut shoulder = None;
    for &(k, front, _, _) in &crown_edges {
        let p = edge_points(k);
        let prev_is_crown = crown_edges
            .iter()
            .any(|&(j, _, _, _)| j == (k + n_edges - 1) % n_edges);
        let next_is_crown = crown_edges
            .iter()
            .any(|&(j, _, _, _)| j == (k + 1) % n_edges);
        // The armpit end is the one next to the line under the arm.
        let at_end = prev_is_crown || !next_is_crown;
        let (armpit, top) = if at_end {
            (p[p.len() - 1], p[0])
        } else {
            (p[0], p[p.len() - 1])
        };
        shoulder = Some(top);
        let (all, near, at) = edge_turns(&p, NEAR_ARMPIT_MM, at_end);
        if all > r.turns[0] {
            r.worst = at;
            r.where_worst = format!(
                "{} {}",
                if front { "front" } else { "back" },
                locate(s, front, at[0])
            );
        }
        r.turns[0] = r.turns[0].max(all);
        r.turns[1] = r.turns[1].max(near);
        // The corner with the neighbouring edge on the armpit side.
        let p = clean(&p);
        let (here, there) = if at_end {
            let q = clean(&edge_points((k + 1) % n_edges));
            (p[p.len() - 1] - p[p.len() - 2], q[1] - q[0])
        } else {
            let q = clean(&edge_points((k + n_edges - 1) % n_edges));
            (q[q.len() - 1] - q[q.len() - 2], p[1] - p[0])
        };
        r.corners[usize::from(!front)] = turn(here, there);
        armpits.push(armpit);
    }
    if let (Some(top), [a, b]) = (shoulder, armpits.as_slice()) {
        r.biceps_mm = a.distance(*b);
        let along = (*b - *a).normalize();
        r.cap_mm = (top - *a).perp_dot(along).abs();
    }
}

fn read(s: &mut Sleeve, size: u32, form: bool) -> Reading {
    let mut r = Reading {
        size,
        form,
        ..Reading::default()
    };
    r.fallback = [
        fallback_spans(&s.engine, s.underarm),
        fallback_spans(&s.engine, s.armhole),
    ];
    r.on_body = armhole_on_body(s);
    let update = full(&mut s.engine);
    let pieces = update.pieces.as_ref().expect("the pieces");
    r.status = pieces
        .pieces
        .iter()
        .map(|p| (p.name.clone(), p.status))
        .collect();
    for c in &update.lines.as_ref().expect("the lines").curves {
        if let Some(p) = c.problem {
            r.problems.push(format!("{}:{p:?}", c.id.0));
        }
    }
    let geometry = s.engine.pattern_geometry().to_vec();
    let Some(sleeve) = pattern_piece(&update, s.piece) else {
        "-".clone_into(&mut r.issue);
        "-".clone_into(&mut r.refused);
        r.crown = [[f64::NAN; 2]; 2];
        r.export = export(&mut s.engine);
        return r;
    };
    r.issue = sleeve
        .issue
        .map_or_else(|| "none".to_owned(), |i| format!("{i:?}"));
    r.refused = sleeve
        .refused
        .map_or_else(|| "none".to_owned(), |i| format!("{i:?}"));
    r.tight = sleeve.tight_pct;
    r.loose = sleeve.loose_pct;
    read_crown(s, &update, &sleeve, &geometry, &mut r);
    let mut under = Vec::new();
    for e in &sleeve.edges {
        if e.curve == s.underarm {
            under.push(e.len_mm);
        } else if e.curve == s.ring {
            r.hem_mm += e.len_mm;
        }
    }
    if let [a, b] = under.as_slice() {
        r.underarm_mm = [*a, *b];
    }
    // The armhole of the bodice near the armpit.
    for id in s.bodice {
        let Some(piece) = pattern_piece(&update, id) else {
            continue;
        };
        for (k, e) in piece.edges.iter().enumerate() {
            if e.curve != s.armhole {
                continue;
            }
            let p = points(&geometry, piece.edges[k].span);
            // The armpit end of the bodice armhole is its lower end (y grows downwards).
            let at_end = p[p.len() - 1].y > p[0].y;
            let (_, near, _) = edge_turns(&p, NEAR_ARMPIT_MM, at_end);
            r.turns[2] = r.turns[2].max(near);
        }
    }
    r.export = export(&mut s.engine);
    r
}

/// Reads `recipe` at the three sizes, form on and off; prints the rows and returns whether
/// the stopping rule holds at every one.
fn probe(name: &str, recipe: SleeveRecipe) -> bool {
    println!("== {name}: {recipe:?}");
    let mut all = true;
    for form in [true, false] {
        for size in SIZES {
            let mut s = sleeve_at(recipe, size, form);
            let r = read(&mut s, size, form);
            let passes = r.passes();
            all &= passes;
            println!("{} {}", if passes { "PASS" } else { "FAIL" }, r.row());
        }
    }
    println!("== {name}: {}", if all { "holds" } else { "does not hold" });
    all
}

/// The sleeve as the plan draws it, and the fallbacks of the stopping rule in their order
/// (the third, a wider zone of fairing, has no parameter outside the production code and
/// is not measured here).
#[test]
#[ignore = "a probe: prints what it finds"]
fn the_sleeve_traced_on_the_arm() {
    let base = probe("as planned", SleeveRecipe::default());
    if base {
        println!("STOP RULE: holds, T34 needs no correction");
        return;
    }
    for drop in [15.0, 20.0] {
        probe(
            &format!("armpit {drop} mm lower"),
            SleeveRecipe {
                armpit_drop_mm: drop,
                ..SleeveRecipe::default()
            },
        );
    }
    for clear in [40.0, 60.0] {
        probe(
            &format!("armhole without nodes within {clear} mm of the armpit"),
            SleeveRecipe {
                armhole_clear_mm: clear,
                ..SleeveRecipe::default()
            },
        );
    }
}

/// Pictures to look at, not a check, in `target/manica/`: the garment on the body in the
/// pieces mode from the front, the left and from under the arm, and the table with the
/// pieces flat (the crown red, the line under the arm blue, the hem green), at the three
/// sizes on the form.
///
/// ```text
/// cargo test -p mou-core --release --test sleeve_probe pictures -- --ignored
/// ```
#[cfg(feature = "gpu")]
#[test]
#[ignore = "writes pictures to look at"]
fn pictures_of_the_sleeve() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/manica");
    std::fs::create_dir_all(&dir).expect("a directory for the pictures");
    for size in SIZES {
        let mut s = sleeve_at(SleeveRecipe::default(), size, true);
        let json = serde_json::to_string(s.engine.document()).expect("a document");
        picture::on_the_body(&json, size, &dir);
        let update = full(&mut s.engine);
        let geometry = s.engine.pattern_geometry().to_vec();
        let file = dir.join(format!("manica-{size}-piano.png"));
        picture::flat(&s, &update, &geometry, &file);
        println!("wrote {}", file.display());
    }
}

#[cfg(feature = "gpu")]
mod picture {
    use std::path::Path;

    use glam::{DVec2, Vec3};
    use mou_core::{App, Command, Mode, UiUpdate, ViewPreset};
    use mou_render::wgpu;
    use mou_render::{FrameTarget, Gpu, GpuRequest, OffscreenTarget, PhysicalSize};

    use super::{Sleeve, points};

    const SIZE: (u32, u32) = (900, 1100);
    /// Pixels per mm of the table.
    const SCALE: f64 = 2.0;

    /// The garment of `json` at `size` from the front, the left and under the arm.
    pub fn on_the_body(json: &str, size: u32, dir: &Path) {
        let px = PhysicalSize::new(SIZE.0, SIZE.1);
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let gpu = pollster::block_on(Gpu::request(&instance, None, &GpuRequest::default()))
            .expect("a gpu");
        let target = FrameTarget::Offscreen(OffscreenTarget::new(&gpu, px));
        let mut app = App::new(gpu.clone(), target, px);
        app.engine_mut().submit(Command::LoadDocument {
            json: json.to_owned(),
        });
        app.engine_mut()
            .submit(Command::SetMode { mode: Mode::Pieces });
        settle(&mut app);
        for (view, orbit, name) in [
            (ViewPreset::Front, 0.0, "front"),
            (ViewPreset::Left, 0.0, "left"),
            (ViewPreset::Left, -200.0, "under"),
        ] {
            app.engine_mut().submit(Command::CameraView { view });
            settle(&mut app);
            if orbit != 0.0 {
                app.engine_mut().submit(Command::CameraOrbit {
                    dx_px: 0.0,
                    dy_px: orbit,
                });
                settle(&mut app);
            }
            let middle = Vec3::new(150.0, 1250.0, 0.0);
            let centre = app.engine().viewport().size_css() * 0.5;
            let engine = app.engine_mut();
            let camera = engine.camera();
            let viewport = engine.viewport();
            let view_proj = camera.proj(viewport.aspect()) * camera.view();
            let (at, _) = mou_math::project_to_px(view_proj, middle, viewport.size_css())
                .expect("the sleeve is in front of the camera");
            engine.submit(Command::CameraPan {
                dx_px: centre.x - at.x,
                dy_px: centre.y - at.y,
            });
            settle(&mut app);
            app.engine_mut().submit(Command::CameraZoom {
                factor: 3.0,
                x_px: centre.x,
                y_px: centre.y,
            });
            let out = dir.join(format!("manica-{size}-{name}.png"));
            draw(&mut app, &gpu, px, &out);
            println!("wrote {}", out.display());
        }
    }

    fn draw(app: &mut App, gpu: &Gpu, size: PhysicalSize, out: &Path) {
        settle(app);
        let FrameTarget::Offscreen(target) = app.target() else {
            unreachable!("offscreen target")
        };
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        target.copy_to_readback(&mut encoder);
        gpu.queue.submit([encoder.finish()]);
        let pixels = pollster::block_on(target.read_pixels(gpu)).expect("the pixels");
        write_png(out, size.width, size.height, &pixels);
    }

    /// Draws frames until the curves are exact on the current body, then until a frame is
    /// drawn (a nudge of the camera asks for one if none comes).
    fn settle(app: &mut App) {
        let mut t = 0.0;
        let mut rendered = false;
        while app.engine().curves_pending() > 0 || !rendered {
            t += 16.0;
            rendered = app.frame(t).rendered;
            if app.engine().curves_pending() == 0 && !rendered {
                app.engine_mut().submit(Command::CameraZoom {
                    factor: 1.000_01,
                    x_px: 1.0,
                    y_px: 1.0,
                });
            }
            assert!(t < 60_000.0, "the frame was not drawn");
        }
    }

    /// The table: every piece flat, its outline grey, the crown red, the line under the arm
    /// blue, the hem green.
    pub fn flat(s: &Sleeve, update: &UiUpdate, geometry: &[f32], out: &Path) {
        let table = update.pattern.as_ref().expect("the table");
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (w, h) = (
            (f64::from(table.table_mm[0]) * SCALE) as u32 + 20,
            (f64::from(table.table_mm[1]) * SCALE) as u32 + 20,
        );
        let mut rgba = vec![255_u8; (w * h * 4) as usize];
        for piece in &table.pieces {
            let at = DVec2::new(f64::from(piece.at_mm[0]), f64::from(piece.at_mm[1]));
            for e in &piece.edges {
                let colour = if e.curve == s.armhole {
                    [220, 30, 30]
                } else if e.curve == s.underarm {
                    [30, 60, 220]
                } else if e.curve == s.ring {
                    [20, 160, 40]
                } else {
                    [90, 90, 90]
                };
                let p = points(geometry, e.span);
                for seg in p.windows(2) {
                    line(&mut rgba, w, h, at + seg[0], at + seg[1], colour);
                }
            }
            let p = points(geometry, piece.notches);
            for seg in p.as_chunks::<2>().0 {
                line(&mut rgba, w, h, at + seg[0], at + seg[1], [0, 0, 0]);
            }
        }
        write_png(out, w, h, &rgba);
    }

    fn line(rgba: &mut [u8], w: u32, h: u32, a: DVec2, b: DVec2, colour: [u8; 3]) {
        let (a, b) = (a * SCALE + 10.0, b * SCALE + 10.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = (a.distance(b).ceil() as usize).max(1) * 2;
        for k in 0..=steps {
            #[allow(clippy::cast_precision_loss)]
            let p = a.lerp(b, k as f64 / steps as f64);
            for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let (x, y) = ((p.x + dx) as u32, (p.y + dy) as u32);
                if x < w && y < h {
                    let i = ((y * w + x) * 4) as usize;
                    rgba[i..i + 3].copy_from_slice(&colour);
                }
            }
        }
    }

    /// RGBA8 pixels as a PNG with stored deflate blocks, as `examples/make_golden.rs` writes
    /// them.
    fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
        use std::io::Write;
        let row = width as usize * 4;
        let mut raw = Vec::with_capacity((row + 1) * height as usize);
        for line in rgba.chunks_exact(row) {
            raw.push(0);
            raw.extend_from_slice(line);
        }
        let mut zlib = vec![0x78, 0x01];
        let mut blocks = raw.chunks(0xffff).peekable();
        while let Some(block) = blocks.next() {
            zlib.push(u8::from(blocks.peek().is_none()));
            let len = u16::try_from(block.len()).expect("block of at most 65535 bytes");
            zlib.extend_from_slice(&len.to_le_bytes());
            zlib.extend_from_slice(&(!len).to_le_bytes());
            zlib.extend_from_slice(block);
        }
        zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        let mut file = Vec::new();
        file.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        chunk(&mut file, *b"IHDR", &ihdr);
        chunk(&mut file, *b"sRGB", &[0]);
        chunk(&mut file, *b"IDAT", &zlib);
        chunk(&mut file, *b"IEND", &[]);
        std::fs::File::create(path)
            .and_then(|mut f| f.write_all(&file))
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }

    fn chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
        let len = u32::try_from(data.len()).expect("a chunk under 4 GB");
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&kind);
        out.extend_from_slice(data);
        let mut crc = crc32_update(0xffff_ffff, &kind);
        crc = crc32_update(crc, data);
        out.extend_from_slice(&(!crc).to_be_bytes());
    }

    fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
        for &byte in data {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        crc
    }

    fn adler32(data: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for chunk in data.chunks(5552) {
            for &byte in chunk {
                a += u32::from(byte);
                b += a;
            }
            a %= 65_521;
            b %= 65_521;
        }
        (b << 16) | a
    }
}

/// The defect the probe found (on `d785e61`: a corner on the front of the crown of the sleeve
/// flat, 35–40 mm from the armpit, of 24° at 44 and 50° at 54, where the sleeve was `flipped`
/// and the print refused) is gone since the flattening takes the pieces to where they
/// settle and its rim resists being bent (M3-T13b): at 38, 44 and 54, form on and off, the
/// crown turns by 8.1°, 13.1° and 14.6° at the most, the armhole of the bodice by 11.5°,
/// 8.7° and 14.4°, nothing is turned over and the sleeve prints. Crown and armhole still
/// match within 0.02 mm and the line under the arm does not fall back. This is the
/// counter-proof of the stiffness of the rim (`RIM_BENDING_MM3`): if it fails, read the
/// probe again.
#[test]
#[ignore = "a probe: pins the crown of the sleeve at 38, 44 and 54"]
fn the_crown_of_the_sleeve_is_smooth_and_prints() {
    for form in [true, false] {
        for size in [38, 44, 54] {
            let mut s = sleeve_at(SleeveRecipe::default(), size, form);
            let r = read(&mut s, size, form);
            assert!(
                r.status.iter().all(|(_, s)| *s == PieceStatus::Ok),
                "{}",
                r.row()
            );
            assert!(r.problems.is_empty(), "{}", r.row());
            for [sleeve, bodice] in r.crown {
                assert!((sleeve - bodice).abs() <= CROWN_MM, "{}", r.row());
            }
            assert_eq!(r.fallback, [0, 0], "{}", r.row());
            // The crown, and the armhole of the bodice near the armpit.
            assert!(r.turns[0] <= TURN_DEG, "{}", r.row());
            assert!(r.turns[2] <= TURN_DEG, "{}", r.row());
            assert_ne!(r.issue, "Flipped", "{}", r.row());
            assert!(r.export.starts_with("ok"), "{}", r.row());
        }
    }
}
