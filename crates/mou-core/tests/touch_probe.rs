//! Probe AC-T03: the contact of cloth on cloth (`mou_sim::touch`, the CPU oracle of AC-T02)
//! on the reference garments, counted with the exact counter of AC-T01 (`mou_sim::cross`).
//! Measures with the stop rules A1 to A5 of `docs/plans/autocollisione.md` §6; the table
//! and what it decides are in `docs/plans/autocollisione-note.md`, "Da AC-T03".
//!
//! The configuration is the one of the product: 15 mm, equal diagonals, 30 substeps, the
//! seams solved once, the field of the skin half a step off along x (`SdfHalf`), the
//! garment as `pack_taped` packs it, Tela, 10 s from the pose with the hems hung (D80).
//!
//! One test per garment, so that they run as processes side by side, in release:
//!
//! ```text
//! TOUCH_RUNS="off v1/r10 v2/r10" cargo test -p mou-core --release --test touch_probe -- \
//!     --ignored --nocapture --exact abito_44
//! ```
//!
//! `TOUCH_RUNS` lists the runs of a garment, each on its thread: `off` (the solver of
//! today), `v1` (AC-D1: only the point moves), `v2` (the triangle gets its reaction,
//! `TouchTuning::reaction`) or `v3` (`v2` and the contact of edge on edge,
//! `TouchTuning::edges`), then the levers after a `/`: `r<n>` substeps between two
//! refreshes of the list, `rings<n>` rings left out round a vertex, `grow` the thickness
//! times the growth, `slots<n>` entries of a row, `reach<mm>` the reach of the list,
//! `stick<g>` the static friction of that many weights (`TouchTuning::stick`), `erings<n>`
//! the rings left out round the ends of an edge for the edges (`EDGE_RINGS` if not said);
//! the levers of AC-T03c `welded`, `graded<mm>`, `fade` or `fade<part>`, and `trial` (AC-D14);
//! the lever of AC-T03d `ends` (`TouchTuning::ends`); `fixed` (`TouchTuning::fixed`, AC-T02b:
//! with `v3/r10/ends/fixed` the run is the contact of the GPU, `TouchTuning::GPU`).
//! `TOUCH_TRACE=1` runs two steps more after a run and writes what every pass does to the
//! vertices awake the longest and to the ones sewn to them (rule C0 of AC-T03c).
//! `TOUCH_TWICE=1` runs every run twice and compares the bytes; `TOUCH_SECONDS` runs for
//! other than the 10 s of the rules; `TOUCH_EARLY=1` counts the crossed pairs after each
//! of the first 15 steps too (what becomes of a pose that starts crossed).
//!
//! - `poses` (rule A1): the five golden garments at 38, 44 and 54 and the dress at 42 with
//!   form 1 and ease 5 (at 44 it is the golden one), in the pose: pairs crossed, the least
//!   distance between a vertex and a triangle it may touch, how many are under the thickness.
//! - the others (rules A2 to A5): one garment, its runs, a block and a `ROW` line each.
//!
//! The thresholds are those of the plan and of the golden falls and are not to be tuned.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]

#[path = "../../mou-sim/tests/probe_common/mod.rs"]
mod probe_common;
#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;
#[allow(dead_code)]
#[path = "common/sim_probe.rs"]
mod sim_probe;

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use glam::Vec3;
use mou_core::{Command, Edit};
use mou_sim::color::{ColorOrder, ROUNDS_NONE};
use mou_sim::cpu::{
    self, BAND_JUMP, COMPRESSION_SOFT, Cloth, Csr, Fabric, Settings, State, StrainScheme, Uniforms,
};
use mou_sim::cross::{CrossWork, crossings_each, weld_classes};
use mou_sim::mesh::Diagonals;
use mou_sim::sdf::{SdfBuilder, SdfGrid};
use mou_sim::touch::{
    self, EDGE_RINGS, Near, SKIP_RINGS, TOUCH_BACK, TOUCH_CELL_SLACK, TOUCH_NONE, TOUCH_REACH_MM,
    TOUCH_SLOTS, TOUCH_THICKNESS_MM, TouchTuning, TouchUniforms,
};
use mou_sim::touch_trace::Trace;
use sim_garment::garment;
use sim_probe::{
    Build, GROW_S, REST_FRAMES, REST_SPEED_MM_S, Skin, Worn, sewn, stretch, warp_by_mesh,
};

const RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const MANICA: &str = include_str!("../../../tests/golden/corpetto-manica/project.json");
const PIEGA: &str = include_str!("../../../tests/golden/gonna-piega/project.json");
const CORPETTO: &str = include_str!("../../../tests/golden/corpetto-piega/project.json");
const ABITO: &str = include_str!("../../../tests/golden/abito/project.json");

/// Seconds simulated from the pose, as the rules say; `TOUCH_SECONDS` sets another
/// length, to see what a run that is not at rest does later (outside the rules).
const SECONDS: u32 = 10;

/// Steps of 1/60 s of a run.
fn frames() -> u32 {
    60 * std::env::var("TOUCH_SECONDS").map_or(SECONDS, |said| {
        said.parse().expect("TOUCH_SECONDS: whole seconds")
    })
}
/// The substeps of the product (`DRAPE_SUBSTEPS`).
const SUBSTEPS: u32 = 30;
/// Rule A2: the pairs crossed are counted every this many steps (0.25 s).
const SAMPLE_FRAMES: u32 = 15;
/// The growth in steps: the pose grows to the paper in [`GROW_S`].
const GROW_FRAMES: u32 = (GROW_S * 60.0) as u32;

/// Rule A4: the dress at 44 is at rest (D81) within this many steps.
const DRESS_44_REST_STEPS: u32 = 520;
/// Rule A4: no garment rests later than today by more than this.
const REST_LATER: f32 = 1.2;

/// Criterion 2 of M4, as `tests/drape_golden.rs` holds it: the widest seam pair and their
/// mean, mm; the nearest a vertex may be to the true skin, mm; the warp of the piece that
/// hangs the most stretched (rule 6 of D82).
const PAIR_MAX_MM: f32 = 1.0;
const PAIR_MEAN_MM: f32 = 0.2;
const SKIN_MM: f32 = 0.5;
const WARP_MAX: f32 = 0.02;
/// Rule 5 of D82 as D84 reads it: the rim of the waist against its paper, its height against
/// the pose, the length of the skirt (rule 1).
const RIM_SLACK_MM: f32 = 13.0;
const RIM_SLACK: f32 = 0.01;
const HOME_MM: f32 = 15.0;
const STRETCH_MAX: f32 = 0.02;
/// Rule 7 of D82: the gathered bottom against its cord, and at rest within this, s.
const CORD_MAX: f32 = 1.05;
const SLEEVE_REST_S: f32 = 5.0;

/// Steps at the end of a run in which the vertices still fast are looked at: its last
/// second.
const WATCH_FRAMES: u32 = 60;
/// Fast vertices listed one by one.
const LISTED: usize = 6;
/// Substeps traced after the run with `TOUCH_TRACE` (rule C0 of AC-T03c): two steps, the
/// last 8 written pass by pass.
const TRACE_SUBSTEPS: u32 = 60;

/// The runs of a garment when `TOUCH_RUNS` is not set: today, then the two variants at the
/// refresh AC-T02 found safe.
const DEFAULT_RUNS: &str = "off v1/r10 v2/r10";

/// The build of the product (D77, D78, D80, D87): 15 mm, equal diagonals, ascending, no
/// compaction, the hems hung from the body.
const PRODUCT: Build = Build {
    step_mm: 15.0,
    diagonals: Diagonals::Same,
    tri_order: ColorOrder::Ascending,
    tri_rounds: ROUNDS_NONE,
    hung: true,
};

/// What a garment is read on besides criterion 2, as its golden fall is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    /// Rule 5: the waist of a skirt.
    Skirt,
    /// Rule 6: the warp of the dress (criterion 2 says it already).
    Dress,
    /// Rule 7: the gathered bottom of the sleeve.
    Sleeve,
    /// Criterion 2 alone.
    Bodice,
}

/// A garment of the probe.
#[derive(Clone, Copy, Debug)]
struct Case {
    name: &'static str,
    json: &'static str,
    size: u32,
    /// Form 1 and ease 5 mm set by hand (the dress of
    /// `out/prove/M4-b/schermate/fermo-abito.png`).
    formed: bool,
    rule: Rule,
}

const fn case(name: &'static str, json: &'static str, size: u32, rule: Rule) -> Case {
    Case {
        name,
        json,
        size,
        formed: false,
        rule,
    }
}

/// The five golden garments at their three sizes, and the dress at 42: what rule A1 reads.
///
/// The document of the golden dress carries form 1 and ease 5 mm, so the dress at 44 is
/// also "the dress at 44 with form 1 and ease 5" of the plan (the one of M4-T20b); at 42
/// the two are set by hand all the same, whatever the document says by then.
const POSES: [Case; 16] = [
    case("gonna-piega", PIEGA, 38, Rule::Skirt),
    case("gonna-piega", PIEGA, 44, Rule::Skirt),
    case("gonna-piega", PIEGA, 54, Rule::Skirt),
    case("corpetto-piega", CORPETTO, 38, Rule::Bodice),
    case("corpetto-piega", CORPETTO, 44, Rule::Bodice),
    case("corpetto-piega", CORPETTO, 54, Rule::Bodice),
    case("gonna-ruota", RUOTA, 38, Rule::Skirt),
    case("gonna-ruota", RUOTA, 44, Rule::Skirt),
    case("gonna-ruota", RUOTA, 54, Rule::Skirt),
    case("corpetto-manica", MANICA, 38, Rule::Sleeve),
    case("corpetto-manica", MANICA, 44, Rule::Sleeve),
    case("corpetto-manica", MANICA, 54, Rule::Sleeve),
    case("abito", ABITO, 38, Rule::Dress),
    case("abito", ABITO, 44, Rule::Dress),
    case("abito", ABITO, 54, Rule::Dress),
    Case {
        formed: true,
        ..case("abito", ABITO, 42, Rule::Dress)
    },
];

/// A garment on its body, with the skin as the product collides with it and the true one.
struct Model {
    case: Case,
    worn: Worn,
    skin: Skin,
    /// The field of the product: half a step off along x (`SdfHalf` of M4-T14b).
    field: SdfGrid,
    /// The class of every vertex welded to others (AC-D4).
    weld: Vec<u32>,
    /// Per vertex: on a loop of free border (a hem, a neckline, an armhole); welded to
    /// another (on a seam, a dart, a centre closed).
    on_border: Vec<bool>,
    sewn: Vec<bool>,
    /// Per vertex: the seam of the table it is sewn on (the first), in words.
    seam: Vec<Option<String>>,
}

impl Model {
    fn of(case: Case) -> Self {
        let mut engine = garment(case.json, case.size);
        if case.formed {
            engine.submit(Command::Edit {
                edit: Edit::SetForm { amount: 1.0 },
                gesture: None,
            });
            engine.submit(Command::Edit {
                edit: Edit::SetEase { mm: 5.0 },
                gesture: None,
            });
            assert!(
                engine.settle() < mou_core::SETTLE_MAX_UPDATES,
                "the pattern never settles"
            );
        }
        let skin = Skin::of(&engine);
        let worn = Worn::of(&engine, &PRODUCT);
        // The lattice by name, whatever `sdf::HALF_STEP` says by the time this is run.
        let mut field = SdfGrid::new();
        let mut builder = SdfBuilder::with_half_steps([true, false, false]);
        builder.start(&skin.pos, skin.topo.triangles());
        builder.advance(&skin.pos, skin.topo.triangles(), u32::MAX);
        assert!(builder.take(&mut field), "a field of the skin");
        // The measures of `sim_probe` read the links of the garment without tapes: the
        // product packs the same, in the same order.
        assert!(
            worn.garment.links == worn.taped.links,
            "the links of the garment with its tapes"
        );
        let n = worn.taped.vertex_count();
        let mut weld = Vec::new();
        weld_classes(n, &worn.taped.links, &mut weld);
        let mut on_border = vec![false; n];
        for k in 0..worn.border.bands.len() {
            for v in worn.border.ring(k) {
                on_border[(v & !BAND_JUMP) as usize] = true;
            }
        }
        let mut members = vec![0_u32; n];
        for &class in &weld {
            members[class as usize] += 1;
        }
        let sewn = weld
            .iter()
            .map(|&class| members[class as usize] > 1)
            .collect();
        let mut seam = vec![None; n];
        for (link, &source) in worn.garment.links.iter().zip(&worn.link_seam) {
            if source == mou_sim::sew::CORD {
                continue;
            }
            let name = worn
                .seam_name
                .get(source as usize)
                .map_or("a centre closed", String::as_str);
            for v in [link.a, link.b] {
                seam[v as usize].get_or_insert_with(|| name.to_owned());
            }
        }
        Self {
            case,
            worn,
            skin,
            field,
            weld,
            on_border,
            sewn,
            seam,
        }
    }

    fn said(&self) -> String {
        format!(
            "{} {}{}",
            self.case.name,
            self.case.size,
            if self.case.formed {
                " form 1 ease 5"
            } else {
                ""
            }
        )
    }

    /// The packed mesh triangle `t` is of.
    fn mesh_of(&self, t: u32) -> usize {
        self.worn
            .meshes
            .partition_point(|(_, _, triangles)| triangles.start <= t as usize)
            - 1
    }
}

/// Which contact a run has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    /// None: the solver of today, `cpu::substep`.
    Off,
    /// AC-D1: only the point moves.
    V1,
    /// The triangle gets its reaction (`TouchTuning::reaction`).
    V2,
    /// V2 and the contact of edge on edge (`TouchTuning::edges`).
    V3,
}

/// A run of a garment.
#[allow(clippy::struct_excessive_bools)] // the levers of the probes, each on or off
#[derive(Clone, Debug, PartialEq)]
struct Spec {
    label: String,
    variant: Variant,
    /// Substeps between two refreshes of the list.
    refresh: u32,
    /// Rings round a vertex whose triangles it never touches.
    rings: u32,
    /// The thickness follows the growth (`TouchTuning::thickness_grows`).
    grows: bool,
    slots: u32,
    reach: f32,
    /// The static friction, in weights of the cloth (`TouchTuning::stick`); 0 is off.
    stick: f32,
    /// Rings round the ends of an edge whose edges it is never against
    /// (`Near::watch_edges`).
    edge_rings: u32,
    /// Lever L3 of AC-T03c (`TouchTuning::welded`).
    welded: bool,
    /// Lever L1 of AC-T03c (`TouchTuning::graded`), mm.
    graded: Option<f32>,
    /// Lever L2 of AC-T03c (`TouchTuning::fade`); 0 is off.
    fade: f32,
    /// AC-D14 (`TouchTuning::trial`).
    trial: bool,
    /// The lever of AC-T03d (`TouchTuning::ends`).
    ends: bool,
    /// AC-T02b (`TouchTuning::fixed`): what is scattered is summed in fixed point, as on
    /// the GPU.
    fixed: bool,
}

impl Spec {
    /// `off`, `v1`, `v2` or `v3`, then the levers after a `/` each (see the module).
    fn parse(said: &str) -> Self {
        let mut parts = said.split('/');
        let variant = match parts.next() {
            Some("off") => Variant::Off,
            Some("v1") => Variant::V1,
            Some("v2") => Variant::V2,
            Some("v3") => Variant::V3,
            other => panic!("{other:?}: off, v1, v2 or v3"),
        };
        let mut spec = Self {
            label: said.to_owned(),
            variant,
            refresh: 10,
            rings: SKIP_RINGS,
            grows: false,
            slots: TOUCH_SLOTS as u32,
            reach: TOUCH_REACH_MM,
            stick: 0.0,
            edge_rings: EDGE_RINGS,
            welded: false,
            graded: None,
            fade: 0.0,
            trial: false,
            ends: false,
            fixed: false,
        };
        for lever in parts {
            let number = |prefix: &str| -> f32 {
                lever[prefix.len()..]
                    .parse()
                    .unwrap_or_else(|_| panic!("{lever}: a number after {prefix}"))
            };
            if lever == "grow" {
                spec.grows = true;
            } else if lever.starts_with("rings") {
                spec.rings = number("rings") as u32;
            } else if lever.starts_with("reach") {
                spec.reach = number("reach");
            } else if lever.starts_with("slots") {
                spec.slots = number("slots") as u32;
            } else if lever.starts_with("stick") {
                spec.stick = number("stick");
            } else if lever.starts_with("erings") {
                spec.edge_rings = number("erings") as u32;
            } else if lever.starts_with("graded") {
                spec.graded = Some(number("graded"));
            } else if lever == "welded" {
                spec.welded = true;
            } else if lever == "fade" {
                spec.fade = touch::EDGE_FADE;
            } else if lever.starts_with("fade") {
                spec.fade = number("fade");
            } else if lever == "trial" {
                spec.trial = true;
            } else if lever == "ends" {
                spec.ends = true;
            } else if lever == "fixed" {
                spec.fixed = true;
            } else if lever.starts_with('r') {
                spec.refresh = number("r") as u32;
            } else {
                panic!(
                    "{lever}: r<n>, rings<n>, erings<n>, grow, slots<n>, reach<mm>, stick<g>, \
                     welded, graded<mm>, fade, trial, ends or fixed"
                );
            }
        }
        assert!(spec.refresh > 0, "a refresh of at least one substep");
        assert!(
            spec.slots as usize <= TOUCH_SLOTS,
            "at most {TOUCH_SLOTS} slots without changing the constant"
        );
        spec
    }

    fn listed() -> Vec<Self> {
        std::env::var("TOUCH_RUNS")
            .unwrap_or_else(|_| DEFAULT_RUNS.to_owned())
            .split_whitespace()
            .map(Self::parse)
            .collect()
    }
}

/// The contact of a run: the triangles each vertex never touches and the block of the
/// passes.
struct Contact {
    skip_offsets: Vec<u32>,
    skip_entries: Vec<u32>,
    /// `touch::ring_rows` at the rings the edges are excluded by; empty for a run without
    /// the edges.
    ring_offsets: Vec<u32>,
    ring_entries: Vec<u32>,
    uniforms: TouchUniforms,
}

impl Contact {
    fn of(cloth: &Cloth<'_>, weld: &[u32], rings: u32, slots: u32, reach: f32) -> Self {
        let (mut skip_offsets, mut skip_entries) = (Vec::new(), Vec::new());
        touch::skip_rows(cloth, weld, rings, &mut skip_offsets, &mut skip_entries);
        let uniforms = TouchUniforms {
            reach,
            cell: reach + TOUCH_CELL_SLACK * touch::rest_radius_max(cloth),
            slots,
            ..TouchUniforms::new(&Fabric::TELA, cloth)
        };
        Self {
            skip_offsets,
            skip_entries,
            ring_offsets: Vec::new(),
            ring_entries: Vec::new(),
            uniforms,
        }
    }

    /// With the vertices no edge of a vertex is ever against, as `Near::watch_edges` takes
    /// them.
    fn with_edge_rings(mut self, cloth: &Cloth<'_>, weld: &[u32], rings: u32) -> Self {
        touch::ring_rows(
            cloth,
            weld,
            rings,
            &mut self.ring_offsets,
            &mut self.ring_entries,
        );
        self
    }

    /// Whether the contact of edge on edge never sees triangles `t` and `u`: each of the
    /// nine pairs of their sides has an end of one within the rings of an end of the other.
    #[allow(clippy::many_single_char_names)] // two triangles, and `a b` against `c d`
    fn edge_blind(&self, tris: &[u32], t: u32, u: u32) -> bool {
        let ring = |v: u32| {
            let v = v as usize;
            &self.ring_entries[self.ring_offsets[v] as usize..self.ring_offsets[v + 1] as usize]
        };
        let corners = |t: u32| -> [u32; 3] { [0, 1, 2].map(|k| tris[3 * t as usize + k]) };
        let (of_t, of_u) = (corners(t), corners(u));
        // A pair of sides is seen when the two corners of `t` it joins are both far from
        // the two of `u`.
        let far = |x: u32, y: u32| ring(x).binary_search(&y).is_err();
        !(0..3).any(|i| {
            (0..3).any(|j| {
                let (a, b) = (of_t[i], of_t[(i + 1) % 3]);
                let (c, d) = (of_u[j], of_u[(j + 1) % 3]);
                far(a, c) && far(a, d) && far(b, c) && far(b, d)
            })
        })
    }

    fn skip(&self) -> Csr<'_> {
        Csr {
            offsets: &self.skip_offsets,
            entries: &self.skip_entries,
        }
    }
}

/// How the layers of a garment lie on each other: every vertex against the triangles it may
/// touch (those of its skip row left out) within the reach of the list.
#[derive(Clone, Copy, Debug, Default)]
struct Layers {
    /// Triangles within reach of a vertex: the most, and the 99th percentile over the
    /// vertices. Past the slots of a row only the nearest are kept.
    most: u32,
    p99: u32,
    /// Vertices with more triangles within reach than a row has slots, and the nearest
    /// triangle a row leaves out, mm (`f32::MAX` if no row is full).
    over_slots: usize,
    left_out: f32,
    /// The nearest a vertex is to such a triangle, mm; `f32::MAX` if none is within reach.
    nearest: f32,
    /// Pairs under the thickness, and under half of it.
    under: usize,
    under_half: usize,
}

/// [`Layers`] of `state`, by a search of its own: the triangles by the cell of their
/// centroid, cells of the side the list uses, the 27 round the vertex looked in. As for the
/// list, every triangle within reach is seen as long as none is stretched past the slack of
/// the cell (25%).
fn layers(state: &State, cloth: &Cloth<'_>, contact: &Contact, counts: &mut Vec<u32>) -> Layers {
    let u = &contact.uniforms;
    let cell_of = |p: Vec3| -> [i32; 3] {
        let c = (p / u.cell).floor();
        [c.x as i32, c.y as i32, c.z as i32]
    };
    let mut cells: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
    for (t, corners) in cloth.tris.as_chunks::<3>().0.iter().enumerate() {
        let centre = corners
            .iter()
            .map(|&v| state.pos[v as usize].truncate())
            .sum::<Vec3>()
            / 3.0;
        cells.entry(cell_of(centre)).or_default().push(t as u32);
    }
    let skip = contact.skip();
    let mut out = Layers {
        nearest: f32::MAX,
        left_out: f32::MAX,
        ..Layers::default()
    };
    let mut within: Vec<f32> = Vec::new();
    counts.clear();
    for v in 0..state.len() {
        let skipped = &skip.entries[skip.offsets[v] as usize..skip.offsets[v + 1] as usize];
        let home = cell_of(state.pos[v].truncate());
        let mut count = 0;
        within.clear();
        for offset in 0..27_i32 {
            let cell = [
                home[0].wrapping_add(offset % 3 - 1),
                home[1].wrapping_add(offset / 3 % 3 - 1),
                home[2].wrapping_add(offset / 9 - 1),
            ];
            let Some(items) = cells.get(&cell) else {
                continue;
            };
            for &t in items {
                if skipped.binary_search(&t).is_ok() {
                    continue;
                }
                let Some(distance) = touch::gap(state, cloth, v, t as usize) else {
                    continue;
                };
                if distance < u.reach {
                    count += 1;
                    within.push(distance);
                    out.nearest = out.nearest.min(distance);
                    out.under += usize::from(distance < u.thickness);
                    out.under_half += usize::from(distance < 0.5 * u.thickness);
                }
            }
        }
        if count > u.slots {
            out.over_slots += 1;
            within.sort_unstable_by(f32::total_cmp);
            out.left_out = out.left_out.min(within[u.slots as usize]);
        }
        counts.push(count);
    }
    counts.sort_unstable();
    out.most = counts.last().copied().unwrap_or(0);
    out.p99 = counts.get(counts.len() * 99 / 100).copied().unwrap_or(0);
    out
}

fn nearest_said(nearest: f32, reach: f32) -> String {
    if nearest < reach {
        format!("{nearest:.3}")
    } else {
        format!("> {reach}")
    }
}

/// The pairs of triangles of a state that cross (AC-D9).
#[derive(Clone, Debug, Default)]
struct Crossed {
    pairs: u32,
    /// Between which packed meshes, and with a corner on which seam, in words.
    meshes: String,
    /// Pairs the contact never sees: every corner of each triangle has the other triangle
    /// in its skip row (the rings left out round a vertex, AC-D4).
    blind: u32,
    /// Pairs the contact may see, with no corner within the thickness of the other
    /// triangle: an edge has gone through an edge (R2), or a contact was missed long ago.
    apart: u32,
    /// Pairs the contact may see with a corner within the thickness of the other triangle.
    pressed: u32,
    /// Pairs the contact of edge on edge never sees (`Contact::edge_blind`); 0 for a run
    /// without the edges.
    edge_blind: u32,
    /// Pairs with a corner on a free border, and with a corner sewn to another vertex.
    on_border: u32,
    on_seam: u32,
    /// The lowest and the highest corner of the pairs, and the lowest vertex of the
    /// garment, mm.
    low: f32,
    high: f32,
    hem: f32,
}

impl Crossed {
    fn of(
        model: &Model,
        contact: &Contact,
        state: &State,
        work: &mut CrossWork,
        scratch: &mut Vec<[f32; 4]>,
    ) -> Self {
        scratch.clear();
        scratch.extend(state.pos.iter().map(glam::Vec4::to_array));
        let cloth = model.worn.taped.cloth();
        let skip = contact.skip();
        // The least distance from a corner of `t` to triangle `u` among the corners that
        // may touch it; `None` if none may.
        let nearest = |t: u32, u: u32| -> Option<f32> {
            cloth.tris[3 * t as usize..3 * t as usize + 3]
                .iter()
                .filter(|&&v| {
                    let v = v as usize;
                    skip.entries[skip.offsets[v] as usize..skip.offsets[v + 1] as usize]
                        .binary_search(&u)
                        .is_err()
                })
                .map(|&v| touch::gap(state, &cloth, v as usize, u as usize).unwrap_or(f32::MAX))
                .reduce(f32::min)
        };
        let mut out = Self {
            low: f32::MAX,
            high: f32::MIN,
            hem: state.pos.iter().map(|p| p.y).fold(f32::MAX, f32::min),
            ..Self::default()
        };
        let corners = |t: u32, u: u32| {
            [t, u].into_iter().flat_map(|t| {
                cloth.tris[3 * t as usize..3 * t as usize + 3]
                    .iter()
                    .map(|&v| v as usize)
            })
        };
        let mut by_mesh: BTreeMap<(usize, usize), u32> = BTreeMap::new();
        let mut by_seam: BTreeMap<&str, u32> = BTreeMap::new();
        crossings_each(
            scratch,
            &model.worn.taped.indices,
            &model.weld,
            work,
            |t, u| {
                out.pairs += 1;
                let (a, b) = (model.mesh_of(t), model.mesh_of(u));
                *by_mesh.entry((a.min(b), a.max(b))).or_default() += 1;
                out.on_border += u32::from(corners(t, u).any(|v| model.on_border[v]));
                out.on_seam += u32::from(corners(t, u).any(|v| model.sewn[v]));
                if let Some(name) = corners(t, u).find_map(|v| model.seam[v].as_deref()) {
                    *by_seam.entry(name).or_default() += 1;
                }
                for v in corners(t, u) {
                    out.low = out.low.min(state.pos[v].y);
                    out.high = out.high.max(state.pos[v].y);
                }
                if !contact.ring_offsets.is_empty() {
                    out.edge_blind += u32::from(contact.edge_blind(cloth.tris, t, u));
                }
                match (nearest(t, u), nearest(u, t)) {
                    (None, None) => out.blind += 1,
                    (a, b) => {
                        let least = a.unwrap_or(f32::MAX).min(b.unwrap_or(f32::MAX));
                        if least < contact.uniforms.thickness {
                            out.pressed += 1;
                        } else {
                            out.apart += 1;
                        }
                    }
                }
            },
        );
        for ((a, b), count) in by_mesh {
            write!(out.meshes, " {a}×{b}: {count}").expect("a string");
        }
        for (name, count) in by_seam {
            write!(out.meshes, " [{name}]: {count}").expect("a string");
        }
        out
    }

    fn said(&self) -> String {
        if self.pairs == 0 {
            return "0".to_owned();
        }
        format!(
            "{} (meshes{}; {} inside the rings left out, {} with no corner within the \
             thickness, {} with one; {} with no pair of sides the edges may see; {} on a free \
             border, {} on a seam; from {:.0} to {:.0} mm over the lowest vertex)",
            self.pairs,
            self.meshes,
            self.blind,
            self.apart,
            self.pressed,
            self.edge_blind,
            self.on_border,
            self.on_seam,
            self.low - self.hem,
            self.high - self.hem,
        )
    }
}

/// The pairs crossed and the layers every [`SAMPLE_FRAMES`] steps.
#[derive(Clone, Debug)]
struct Sample {
    step: u32,
    crossed: Crossed,
    layers: Layers,
}

/// A garment as it is at rest (or at the end of the run), against the thresholds of today.
#[derive(Clone, Debug)]
struct Measures {
    step: u32,
    crossed: Crossed,
    pair_max: f32,
    pair_mean: f32,
    widest: String,
    /// Vertices under the true skin, how deep the deepest, the nearest from outside, mm.
    under: usize,
    deepest: f32,
    nearest: f32,
    /// The warp of the piece that hangs the most stretched, as a fraction over 1.
    warp: f32,
    /// The length of the garment from top to hem, as a fraction over 1, and the triangles
    /// with a thread past 20%.
    length: f32,
    over_20: usize,
    /// The waist: the rim, its paper, how far its mean height is from the pose, mm.
    waist: Option<(f32, f32, f32)>,
    /// The gathered bottom longest against its cord; NaN without one.
    bottom: f32,
    layers: Layers,
}

impl Measures {
    fn of(
        model: &Model,
        contact: &Contact,
        state: &State,
        step: u32,
        cross: &mut CrossWork,
        scratch: &mut Vec<[f32; 4]>,
    ) -> Self {
        let worn = &model.worn;
        let crossed = Crossed::of(model, contact, state, cross, scratch);
        let links = sewn(worn, state);
        let (under, deepest, nearest) = model.skin.under(state);
        let warp = warp_by_mesh(worn, state)
            .into_iter()
            .fold(f32::MIN, f32::max);
        let s = stretch(worn, state);
        let loops = &worn.loops;
        // The waist is the highest loop with a tape, as the probes of rule 5 read it.
        let waist = (0..loops.bands.len())
            .max_by(|&a, &b| loops.start_y[a].total_cmp(&loops.start_y[b]))
            .map(|k| {
                let (rim, height) = loops.now(k, state);
                (rim, loops.bands[k].rest1, height - loops.start_y[k])
            });
        let bottom = (0..loops.bands.len())
            .filter(|&k| loops.cord[k])
            .map(|k| loops.now(k, state).0 / loops.bands[k].rest1)
            .fold(f32::NAN, f32::max);
        Self {
            step,
            crossed,
            pair_max: links.seam_max,
            pair_mean: links.seam_mean,
            widest: worn
                .seam_name
                .get(links.widest_seam as usize)
                .map_or_else(|| "a centre closed".to_owned(), Clone::clone),
            under,
            deepest,
            nearest,
            warp,
            length: s.length,
            over_20: s.over_20,
            waist,
            bottom,
            layers: layers(state, &worn.taped.cloth(), contact, &mut Vec::new()),
        }
    }

    /// Criterion 2 of M4 at the thresholds of the golden falls.
    fn criterion_2(&self) -> bool {
        self.pair_max <= PAIR_MAX_MM
            && self.pair_mean <= PAIR_MEAN_MM
            && self.under == 0
            && self.nearest >= SKIN_MM
            && self.warp <= WARP_MAX
    }

    /// The rule of D82 the garment is read on; `rest` is the step it came to rest at.
    fn rule(&self, rule: Rule, rest: Option<u32>) -> bool {
        match rule {
            Rule::Skirt => self.waist.is_some_and(|(rim, paper, moved)| {
                rim <= paper * (1.0 + RIM_SLACK) + RIM_SLACK_MM
                    && moved.abs() <= HOME_MM
                    && self.length <= STRETCH_MAX
                    && self.over_20 == 0
            }),
            Rule::Dress => self.warp <= WARP_MAX,
            Rule::Sleeve => {
                rest.is_some_and(|step| step as f32 / 60.0 <= SLEEVE_REST_S)
                    && self.under == 0
                    && self.over_20 == 0
                    && self.pair_max <= PAIR_MAX_MM
                    && self.bottom <= CORD_MAX
            }
            Rule::Bodice => true,
        }
    }

    fn said(&self, rule: Rule, rest: Option<u32>, reach: f32) -> String {
        let ok = |b: bool| if b { "ok" } else { "NO" };
        let mut said = format!(
            "step {}: crossed {} | pairs {:.3} mm at most on [{}], {:.3} on the mean | skin: {} \
             under ({:.2} mm), nearest {:+.2} mm | warp of the worst piece {:+.2}% | criterion 2 \
             {} | ",
            self.step,
            self.crossed.said(),
            self.pair_max,
            self.widest,
            self.pair_mean,
            self.under,
            self.deepest,
            self.nearest,
            100.0 * self.warp,
            ok(self.criterion_2()),
        );
        match rule {
            Rule::Skirt => {
                let (rim, paper, moved) = self.waist.unwrap_or((f32::NAN, f32::NAN, f32::NAN));
                write!(
                    said,
                    "rule 5 {}: rim {rim:.1} of {paper:.1} mm, height {moved:+.1} mm, length \
                     {:+.2}%, over 20%: {}",
                    ok(self.rule(rule, rest)),
                    100.0 * self.length,
                    self.over_20,
                )
            }
            Rule::Dress => write!(said, "rule 6 {}", ok(self.rule(rule, rest))),
            Rule::Sleeve => write!(
                said,
                "rule 7 {}: bottom ×{:.3}, over 20%: {}",
                ok(self.rule(rule, rest)),
                self.bottom,
                self.over_20,
            ),
            Rule::Bodice => write!(said, "no rule of its own"),
        }
        .expect("a string");
        write!(
            said,
            " | layers: nearest {} mm, {} pairs under the thickness, {} under half; within \
             reach of a vertex {} at most, {} at the 99th, {} vertices past the slots (the \
             nearest left out at {} mm)",
            nearest_said(self.layers.nearest, reach),
            self.layers.under,
            self.layers.under_half,
            self.layers.most,
            self.layers.p99,
            self.layers.over_slots,
            nearest_said(self.layers.left_out, reach),
        )
        .expect("a string");
        said
    }
}

/// Pairs that entered the list at a refresh: how many, and how many of them were already
/// nearer than the thickness, and than half of it (A5: the list was late for them, or the
/// pose has them squashed).
#[derive(Clone, Copy, Debug, Default)]
struct Entered {
    pairs: u64,
    under: u64,
    under_half: u64,
}

/// The list of the edges over a run (V3): the pairs of edges that entered it already
/// across each other and nearer than the thickness, and than half of it (their side is
/// taken where it is no longer sure), at the pose and later; and the rows that were full
/// with an edge within reach left out, at worst, with the nearest left out, mm.
#[derive(Clone, Copy, Debug)]
struct EdgeList {
    edges: usize,
    entered: [Entered; 2],
    crowded: u32,
    left_out: f32,
}

/// A run of a garment, measured.
struct Fall {
    spec: Spec,
    samples: Vec<Sample>,
    /// The step the garment came to rest at (D81): the end of the first [`REST_FRAMES`]
    /// steps with no vertex over [`REST_SPEED_MM_S`] after the growth.
    rest: Option<u32>,
    /// Steps after the rest with a vertex over the threshold again, and the fastest in them.
    woken: (u32, f32),
    /// The fastest vertex at the end of the run, mm/s.
    top_end: f32,
    /// The step a position stopped being a number at; the run ends there.
    nan_at: Option<u32>,
    at_rest: Option<Measures>,
    at_end: Option<Measures>,
    /// The farthest a vertex goes in a step, mm, and the step: during the growth, and after.
    moved_step: [(f32, u32); 2],
    /// The farthest a vertex goes between two refreshes of the list, mm, and the step.
    moved_refresh: (f32, u32),
    /// What entered the list: at the pose, during the growth, after it.
    entered: [Entered; 3],
    /// The list of the edges, for a run that has one.
    edge_list: Option<EdgeList>,
    /// The crossed pairs after each of the first steps (`TOUCH_EARLY`).
    early: Vec<u32>,
    ms_per_step: f64,
    /// How far a vertex is at the end from where it was when the garment came to rest,
    /// mm: the farthest and the 99th percentile (rule C5 of AC-T03c).
    drift: Option<(f32, f32)>,
    /// Positions and velocities at the end.
    bytes: Vec<u8>,
    /// The fastest vertex at the end of every step, mm/s.
    tops: Vec<f32>,
    /// The vertices still fast in the last second, one line each.
    fast: String,
}

/// Per vertex over the last [`WATCH_FRAMES`] steps of a run: the steps it ends at
/// [`REST_SPEED_MM_S`] or faster, and its top speed at the end of one.
struct Watch {
    over: Vec<u32>,
    top: Vec<f32>,
}

impl Watch {
    fn see(&mut self, state: &State) {
        for (v, vel) in state.vel.iter().enumerate() {
            let speed = vel.truncate().length();
            self.over[v] += u32::from(speed >= REST_SPEED_MM_S);
            self.top[v] = self.top[v].max(speed);
        }
    }

    /// How many vertices were fast in the last second, and the fastest: where each is, on
    /// which mesh, whether it is sewn, how far the nearest triangle it may touch and how
    /// many it presses on, how many pairs of edges with an end on its welded class are
    /// across each other within the thickness (when the edges are watched), and how far
    /// the true skin.
    fn said(&self, model: &Model, contact: &Contact, near: &Near, state: &State) -> String {
        let cloth = model.worn.taped.cloth();
        let mut fast: Vec<usize> = (0..state.len()).filter(|&v| self.over[v] > 0).collect();
        fast.sort_unstable_by(|&a, &b| {
            self.over[b]
                .cmp(&self.over[a])
                .then(self.top[b].total_cmp(&self.top[a]))
        });
        let mut said = format!(
            "    {} vertices over {REST_SPEED_MM_S} mm/s at the end of a step of the last \
             {WATCH_FRAMES}, {} in half of them or more\n",
            fast.len(),
            fast.iter()
                .filter(|&&v| 2 * self.over[v] >= WATCH_FRAMES)
                .count(),
        );
        let skip = contact.skip();
        for &v in fast.iter().take(LISTED) {
            let p = state.pos[v].truncate();
            let skipped = &skip.entries[skip.offsets[v] as usize..skip.offsets[v + 1] as usize];
            let (mut nearest, mut pressed) = (f32::MAX, 0);
            for t in 0..cloth.tris.len() / 3 {
                if skipped.binary_search(&(t as u32)).is_ok() {
                    continue;
                }
                if let Some(distance) = touch::gap(state, &cloth, v, t) {
                    nearest = nearest.min(distance);
                    pressed += u32::from(distance < 1.01 * contact.uniforms.thickness);
                }
            }
            let mesh = model
                .worn
                .taped
                .vertex_base
                .partition_point(|&base| base as usize <= v)
                - 1;
            let welded = model.weld[v] as usize != v
                || model
                    .weld
                    .iter()
                    .filter(|&&class| class as usize == v)
                    .count()
                    > 1;
            let edges = edges_pressed(near, state, &model.weld, v, contact.uniforms.thickness);
            writeln!(
                said,
                "      v{v}: {} of {WATCH_FRAMES} steps, top {:.1} mm/s | ({:+.0}, {:.0}, {:+.0}) \
                 mesh {mesh}{} | nearest triangle it may touch at {nearest:.2} mm, presses on \
                 {pressed}{} | true skin at {}",
                self.over[v],
                self.top[v],
                p.x,
                p.y,
                p.z,
                if welded { ", sewn" } else { "" },
                if near.edges() > 0 {
                    format!("; {edges} pairs of edges of it pressed")
                } else {
                    String::new()
                },
                model
                    .skin
                    .signed(p, sim_probe::REACH_MM, |_| true)
                    .map_or_else(|| "> 30 mm".to_owned(), |(d, ..)| format!("{d:+.2} mm")),
            )
            .expect("a string");
        }
        said
    }
}

/// The farthest a vertex of `state` is from where it was in `from`, mm.
fn farthest(state: &State, from: &[Vec3]) -> f32 {
    state
        .pos
        .iter()
        .zip(from)
        .map(|(p, q)| p.truncate().distance(*q))
        .fold(0.0, f32::max)
}

/// Where the contact works over the substeps traced (rule C0 of AC-T03c): per vertex what
/// the contact moves it by, and its three parts; over the garment, how many pairs of
/// edges push, where on the edges, and how many switch between pushing and not.
struct ContactWork {
    thickness: f32,
    graded: Option<f32>,
    /// Where every vertex was before the contact of the substep.
    before: Vec<Vec3>,
    /// Per vertex, the sum over the substeps of the length of what the contact moved it
    /// by, and of its own contacts, its reactions and its edges, mm.
    moved: Vec<[f32; 4]>,
    /// Whether each pair of edges pushed in the substep before.
    pushed: HashMap<(u32, u32), bool>,
    substeps: u32,
    /// Sums over the substeps: pairs pushing; of those, closest within [`END_PART`] of an
    /// end of both edges, and of one; pairs that switched.
    pushing: u64,
    at_ends: [u64; 2],
    switched: u64,
}

/// A pair of edges is closest "at an end" of an edge within this part of its length.
const END_PART: f32 = 0.05;

impl ContactWork {
    fn new(n: usize, thickness: f32, graded: Option<f32>) -> Self {
        Self {
            thickness,
            graded,
            before: vec![Vec3::ZERO; n],
            moved: vec![[0.0; 4]; n],
            pushed: HashMap::new(),
            substeps: 0,
            pushing: 0,
            at_ends: [0; 2],
            switched: 0,
        }
    }

    fn see(&mut self, pass: touch::Pass, state: &State, near: &Near) {
        match pass {
            touch::Pass::Bands => {
                for (before, p) in self.before.iter_mut().zip(&state.pos) {
                    *before = p.truncate();
                }
                self.see_pairs(state, near);
            }
            touch::Pass::Touch => {
                self.substeps += 1;
                let Some(parts) = near.parts() else { return };
                for (v, moved) in self.moved.iter_mut().enumerate() {
                    moved[0] += (state.pos[v].truncate() - self.before[v]).length();
                    let sums = [&parts.own, &parts.reaction, &parts.edges]
                        .map(|part| part.get(v).copied().unwrap_or_default());
                    let count: f32 = sums.iter().map(|sum| sum.w).sum();
                    if count > 0.0 {
                        for (k, sum) in sums.into_iter().enumerate() {
                            moved[k + 1] += sum.truncate().length() / count;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// The pairs of edges as the contact that follows finds them.
    fn see_pairs(&mut self, state: &State, near: &Near) {
        let at = |v: u32| state.pos[v as usize].truncate();
        for edge in 0..near.edges() {
            let one = near.edge_ends(edge);
            for &entry in near.edge_row(edge) {
                if entry == TOUCH_NONE {
                    break;
                }
                let other_edge = touch::edge_of(entry);
                let other = near.edge_ends(other_edge as usize);
                let now = touch::across(
                    at(one[1]) - at(one[0]),
                    at(other[1]) - at(other[0]),
                    at(one[0]) - at(other[0]),
                );
                let thickness = match self.graded {
                    Some(graded) if entry & touch::TOUCH_NEAR != 0 => graded,
                    _ => self.thickness,
                };
                let side = if entry & TOUCH_BACK != 0 { -1.0 } else { 1.0 };
                let pushes = now.over
                    && entry & touch::TOUCH_TRIAL == 0
                    && thickness - side * now.height > 0.0;
                if pushes {
                    self.pushing += 1;
                    let at_end = |part: f32| part < END_PART || part > 1.0 - END_PART;
                    match (at_end(now.s), at_end(now.t)) {
                        (true, true) => self.at_ends[0] += 1,
                        (true, false) | (false, true) => self.at_ends[1] += 1,
                        (false, false) => {}
                    }
                }
                let was = self.pushed.insert((edge as u32, other_edge), pushes);
                self.switched += u64::from(was.is_some_and(|was| was != pushes));
            }
        }
    }

    fn said(&self, model: &Model, state: &State) -> String {
        let substeps = f64::from(self.substeps.max(1));
        let per = |sum: u64| sum as f64 / substeps;
        let mut said = format!(
            "    CONTACT over the {} substeps traced: {:.1} pairs of edges push in a substep, \
             {:.1} of them closest within {END_PART} of an end of both edges and {:.1} of one; \
             {:.2} pairs a substep switch between pushing and not\n",
            self.substeps,
            per(self.pushing),
            per(self.at_ends[0]),
            per(self.at_ends[1]),
            per(self.switched),
        );
        let mut most: Vec<usize> = (0..self.moved.len()).collect();
        most.sort_unstable_by(|&a, &b| self.moved[b][0].total_cmp(&self.moved[a][0]));
        let um = |sum: f32| f64::from(sum) * 1000.0 / substeps;
        for &v in most.iter().take(LISTED) {
            let p = state.pos[v].truncate();
            let mesh = model
                .worn
                .taped
                .vertex_base
                .partition_point(|&base| base as usize <= v)
                - 1;
            writeln!(
                said,
                "      v{v}: the contact moves it {:.1} µm a substep (own {:.1}, reactions {:.1}, \
                 edges {:.1}) | ({:+.0}, {:.0}, {:+.0}) mesh {mesh}{} | {:.1} mm/s",
                um(self.moved[v][0]),
                um(self.moved[v][1]),
                um(self.moved[v][2]),
                um(self.moved[v][3]),
                p.x,
                p.y,
                p.z,
                if model.weld[v] as usize != v
                    || model.weld.iter().filter(|&&c| c as usize == v).count() > 1
                {
                    ", sewn"
                } else {
                    ""
                },
                state.vel[v].truncate().length(),
            )
            .expect("a string");
        }
        said
    }
}

/// Pairs of edges in the list of `near` that are across each other within 1.01
/// `thickness` and have an end in the welded class of vertex `v`.
fn edges_pressed(near: &Near, state: &State, weld: &[u32], v: usize, thickness: f32) -> u32 {
    let ends = |edge: usize| near.edge_ends(edge);
    let at = |v: u32| state.pos[v as usize].truncate();
    let of_it = |edge: [u32; 2]| edge.iter().any(|&end| weld[end as usize] == weld[v]);
    let mut pressed = 0;
    for edge in 0..near.edges() {
        let one = ends(edge);
        for &entry in near.edge_row(edge) {
            if entry == TOUCH_NONE {
                break;
            }
            let other = ends(touch::edge_of(entry) as usize);
            if !of_it(one) && !of_it(other) {
                continue;
            }
            let now = touch::across(
                at(one[1]) - at(one[0]),
                at(other[1]) - at(other[0]),
                at(one[0]) - at(other[0]),
            );
            pressed += u32::from(now.over && now.height.abs() < 1.01 * thickness);
        }
    }
    pressed
}

/// Adds to `entered` the pairs of edges that are in the list of `near` and were not in
/// `old_rows`, the rows of before the refresh: how many, and how many of them are across
/// each other already nearer than the thickness, and than half of it.
fn edges_entered(near: &Near, state: &State, old_rows: &[u32], entered: &mut Entered) {
    let ends = |edge: usize| {
        near.edge_ends(edge)
            .map(|v| state.pos[v as usize].truncate())
    };
    for (edge, old) in old_rows.as_chunks::<TOUCH_SLOTS>().0.iter().enumerate() {
        let [from, to] = ends(edge);
        for &entry in near.edge_row(edge) {
            if entry == TOUCH_NONE {
                break;
            }
            let other = touch::edge_of(entry);
            if old
                .iter()
                .any(|&was| was != TOUCH_NONE && touch::edge_of(was) == other)
            {
                continue;
            }
            entered.pairs += 1;
            let [other_from, other_to] = ends(other as usize);
            let now = touch::across(to - from, other_to - other_from, from - other_from);
            if now.over {
                let height = now.height.abs();
                entered.under += u64::from(height < TOUCH_THICKNESS_MM);
                entered.under_half += u64::from(height < 0.5 * TOUCH_THICKNESS_MM);
            }
        }
    }
}

/// Drapes the garment of `model` for [`frames`] steps from its pose as the product does,
/// with the contact of `spec`.
///
/// The step is `touch::step` written out, so that every refresh is seen: with the contact,
/// the list is made again every `spec.refresh` substeps counted across the steps, first of
/// all before the first substep; without, a substep is `cpu::substep`.
fn fall(model: &Model, spec: &Spec) -> Fall {
    let garment = &model.worn.taped;
    let cloth = garment.cloth();
    let edge_rings = spec.edge_rings;
    let mut contact = Contact::of(&cloth, &model.weld, spec.rings, spec.slots, spec.reach);
    if spec.variant == Variant::V3 {
        contact = contact.with_edge_rings(&cloth, &model.weld, edge_rings);
    }
    let tuning = TouchTuning {
        reaction: matches!(spec.variant, Variant::V2 | Variant::V3),
        thickness_grows: spec.grows,
        edges: spec.variant == Variant::V3,
        stick: spec.stick,
        welded: spec.welded,
        graded: spec.graded,
        fade: spec.fade,
        trial: spec.trial,
        ends: spec.ends,
        fixed: spec.fixed,
        // The probes measured the contact that gives speed back.
        inelastic: false,
        deep: false,
        split: false,
    };
    let mut state = garment.state();
    let n = state.len();
    let mut near = Near::new(n);
    if tuning.edges {
        near.watch_edges(&cloth, &model.weld, edge_rings);
    }
    near.weld(&model.weld);
    // Where every vertex was when the garment came to rest (rule C5).
    let mut rest_at: Vec<Vec3> = Vec::new();
    let mut old_edge_rows = vec![TOUCH_NONE; near.edges() * TOUCH_SLOTS];
    let early = std::env::var_os("TOUCH_EARLY").is_some();
    let mut age = u32::MAX;
    let mut old_rows = vec![TOUCH_NONE; n * TOUCH_SLOTS];
    let at = |state: &State| -> Vec<Vec3> { state.pos.iter().map(|p| p.truncate()).collect() };
    let (mut step_from, mut refresh_from) = (at(&state), at(&state));
    let (mut work, mut scratch, mut counts) = (CrossWork::new(), Vec::new(), Vec::new());

    let mut out = Fall {
        spec: spec.clone(),
        samples: Vec::new(),
        rest: None,
        woken: (0, 0.0),
        top_end: 0.0,
        nan_at: None,
        at_rest: None,
        at_end: None,
        moved_step: [(0.0, 0); 2],
        moved_refresh: (0.0, 0),
        entered: [Entered::default(); 3],
        edge_list: tuning.edges.then(|| EdgeList {
            edges: near.edges(),
            entered: [Entered::default(); 2],
            crowded: 0,
            left_out: f32::MAX,
        }),
        early: Vec::new(),
        ms_per_step: 0.0,
        drift: None,
        bytes: Vec::new(),
        tops: Vec::new(),
        fast: String::new(),
    };
    let mut watch = Watch {
        over: vec![0; n],
        top: vec![0.0; n],
    };
    out.samples.push(Sample {
        step: 0,
        crossed: Crossed::of(model, &contact, &state, &mut work, &mut scratch),
        layers: layers(&state, &cloth, &contact, &mut counts),
    });

    let started = std::time::Instant::now();
    let mut quiet = 0_u32;
    let mut done = 0;
    let last = frames();
    for frame in 1..=last {
        let s = (frame as f32 / 60.0 / GROW_S).min(1.0);
        let settings = Settings {
            substeps: SUBSTEPS,
            scheme: StrainScheme::Colored,
            growth: s,
            ramp: s,
            compression: COMPRESSION_SOFT,
            ..Settings::default()
        };
        let uniforms = Uniforms::new(&Fabric::TELA, &settings);
        for _ in 0..SUBSTEPS {
            if spec.variant == Variant::Off {
                cpu::substep(&mut state, &cloth, &uniforms, settings.scheme, &model.field);
                continue;
            }
            if age >= spec.refresh {
                let first = age == u32::MAX;
                if !first {
                    let moved = farthest(&state, &refresh_from);
                    if moved > out.moved_refresh.0 {
                        out.moved_refresh = (moved, frame);
                    }
                }
                old_rows.copy_from_slice(near.rows());
                for (e, old) in old_edge_rows
                    .as_chunks_mut::<TOUCH_SLOTS>()
                    .0
                    .iter_mut()
                    .enumerate()
                {
                    old.copy_from_slice(near.edge_row(e));
                }
                touch::refresh_tuned(
                    &mut near,
                    &state,
                    &cloth,
                    contact.skip(),
                    &contact.uniforms,
                    &tuning,
                );
                if let Some(list) = &mut out.edge_list {
                    let (crowded, left_out) = near.edges_left_out();
                    list.crowded = list.crowded.max(crowded);
                    list.left_out = list.left_out.min(left_out);
                    edges_entered(
                        &near,
                        &state,
                        &old_edge_rows,
                        &mut list.entered[usize::from(!first)],
                    );
                }
                let entered = &mut out.entered[if first {
                    0
                } else if frame <= GROW_FRAMES {
                    1
                } else {
                    2
                }];
                for v in 0..n {
                    let old = &old_rows[v * TOUCH_SLOTS..(v + 1) * TOUCH_SLOTS];
                    for &entry in near.row(v) {
                        if entry == TOUCH_NONE {
                            break;
                        }
                        let tri = entry & !TOUCH_BACK;
                        if old
                            .iter()
                            .any(|&e| e != TOUCH_NONE && e & !TOUCH_BACK == tri)
                        {
                            continue;
                        }
                        entered.pairs += 1;
                        if let Some(distance) = touch::gap(&state, &cloth, v, tri as usize) {
                            entered.under += u64::from(distance < TOUCH_THICKNESS_MM);
                            entered.under_half += u64::from(distance < 0.5 * TOUCH_THICKNESS_MM);
                        }
                    }
                }
                for (from, p) in refresh_from.iter_mut().zip(&state.pos) {
                    *from = p.truncate();
                }
                age = 0;
            }
            touch::substep_tuned(
                &mut state,
                &cloth,
                &uniforms,
                settings.scheme,
                &model.field,
                &mut near,
                (&contact.uniforms, &tuning),
            );
            age += 1;
        }
        done = frame;
        if !state.is_finite() {
            out.nan_at = Some(frame);
            break;
        }
        let moved = farthest(&state, &step_from);
        let phase = usize::from(frame > GROW_FRAMES);
        if moved > out.moved_step[phase].0 {
            out.moved_step[phase] = (moved, frame);
        }
        for (from, p) in step_from.iter_mut().zip(&state.pos) {
            *from = p.truncate();
        }
        let top = state
            .vel
            .iter()
            .map(|v| v.truncate().length())
            .fold(0.0, f32::max);
        out.top_end = top;
        out.tops.push(top);
        if frame > last - WATCH_FRAMES {
            watch.see(&state);
        }
        if out.rest.is_some() && top >= REST_SPEED_MM_S {
            out.woken = (out.woken.0 + 1, out.woken.1.max(top));
        }
        if s >= 1.0 && top < REST_SPEED_MM_S {
            quiet += 1;
            if quiet == REST_FRAMES && out.rest.is_none() {
                out.rest = Some(frame);
                rest_at = at(&state);
                out.at_rest = Some(Measures::of(
                    model,
                    &contact,
                    &state,
                    frame,
                    &mut work,
                    &mut scratch,
                ));
            }
        } else {
            quiet = 0;
        }
        if early && frame <= SAMPLE_FRAMES {
            out.early
                .push(Crossed::of(model, &contact, &state, &mut work, &mut scratch).pairs);
        }
        if frame % SAMPLE_FRAMES == 0 {
            out.samples.push(Sample {
                step: frame,
                crossed: Crossed::of(model, &contact, &state, &mut work, &mut scratch),
                layers: layers(&state, &cloth, &contact, &mut counts),
            });
        }
    }
    out.ms_per_step = started.elapsed().as_secs_f64() * 1000.0 / f64::from(done.max(1));
    if out.nan_at.is_none() {
        out.at_end = Some(Measures::of(
            model,
            &contact,
            &state,
            last,
            &mut work,
            &mut scratch,
        ));
        out.fast = watch.said(model, &contact, &near, &state);
    }
    if !rest_at.is_empty() {
        let mut moved: Vec<f32> = state
            .pos
            .iter()
            .zip(&rest_at)
            .map(|(p, from)| (p.truncate() - *from).length())
            .collect();
        moved.sort_unstable_by(f32::total_cmp);
        out.drift = Some((moved[moved.len() - 1], moved[moved.len() * 99 / 100]));
    }
    let (pos, vel) = state.bytes();
    out.bytes.extend_from_slice(pos);
    out.bytes.extend_from_slice(vel);
    // The trace of rule C0, after the bytes: two steps more on the vertices awake the
    // longest and the ones sewn to them, pass by pass.
    if std::env::var_os("TOUCH_TRACE").is_some()
        && spec.variant != Variant::Off
        && out.nan_at.is_none()
    {
        let mut awake: Vec<usize> = (0..n).filter(|&v| watch.over[v] > 0).collect();
        awake.sort_unstable_by(|&a, &b| {
            watch.over[b]
                .cmp(&watch.over[a])
                .then(watch.top[b].total_cmp(&watch.top[a]))
        });
        awake.truncate(LISTED);
        let mut trace = Trace::new(&awake, &model.weld, contact.uniforms.thickness);
        near.watch_parts();
        let settings = Settings {
            substeps: SUBSTEPS,
            scheme: StrainScheme::Colored,
            compression: COMPRESSION_SOFT,
            ..Settings::default()
        };
        let uniforms = Uniforms::new(&Fabric::TELA, &settings);
        let mut work = ContactWork::new(n, contact.uniforms.thickness, spec.graded);
        for _ in 0..TRACE_SUBSTEPS {
            if age >= spec.refresh {
                touch::refresh_tuned(
                    &mut near,
                    &state,
                    &cloth,
                    contact.skip(),
                    &contact.uniforms,
                    &tuning,
                );
                age = 0;
            }
            trace.begin(&state);
            touch::substep_seen(
                &mut state,
                &cloth,
                &uniforms,
                settings.scheme,
                &model.field,
                &mut near,
                (&contact.uniforms, &tuning),
                &mut |pass, state, near| {
                    trace.see(pass, state, near);
                    work.see(pass, state, near);
                },
            );
            age += 1;
        }
        out.fast.push_str(&work.said(model, &state));
        out.fast.push_str(&trace.said(&state, &cloth, &near, 8));
    }
    out
}

/// The verdicts of the stop rules on a run; `None` where the rule cannot be read (A4
/// without the run of today next to it).
struct Verdict {
    a2: bool,
    a3: bool,
    a4: Option<bool>,
    a4_said: String,
}

impl Fall {
    /// The sample with the most pairs crossed, and the step of the first sample with any.
    fn crossed(&self) -> (&Sample, Option<u32>) {
        let most = self
            .samples
            .iter()
            .rev()
            .max_by_key(|s| s.crossed.pairs)
            .expect("the sample of the pose");
        (
            most,
            self.samples
                .iter()
                .find(|s| s.crossed.pairs > 0)
                .map(|s| s.step),
        )
    }

    /// The garment as the product would show it: at rest, or at the end if it never rests.
    fn shown(&self) -> Option<&Measures> {
        self.at_rest.as_ref().or(self.at_end.as_ref())
    }

    fn verdict(&self, case: &Case, today: Option<&Self>) -> Verdict {
        let at_rest = self.at_rest.as_ref().map_or(0, |m| m.crossed.pairs);
        let at_end = self.at_end.as_ref().map_or(u32::MAX, |m| m.crossed.pairs);
        let a2 = self.nan_at.is_none()
            && self.crossed().0.crossed.pairs == 0
            && at_rest == 0
            && at_end == 0;
        let a3 = self.nan_at.is_none()
            && self
                .shown()
                .is_some_and(|m| m.criterion_2() && m.rule(case.rule, self.rest))
            && self
                .at_end
                .as_ref()
                .is_some_and(|m| m.criterion_2() && m.rule(case.rule, self.rest));
        let (a4, a4_said) = match (today, self.rest) {
            (None, _) => (None, "today not run here".to_owned()),
            (Some(_), None) => (Some(false), "never at rest".to_owned()),
            (Some(today), Some(step)) => {
                let mut ok = true;
                let mut said = String::new();
                if case.name == "abito" && case.size == 44 && step > DRESS_44_REST_STEPS {
                    ok = false;
                    write!(said, "over {DRESS_44_REST_STEPS} steps; ").expect("a string");
                }
                match today.rest {
                    Some(was) => {
                        let later = step as f32 / was as f32;
                        ok &= later <= REST_LATER;
                        write!(said, "{:+.0}% on today", 100.0 * (later - 1.0)).expect("a string");
                    }
                    None => said.push_str("today never at rest"),
                }
                if self.woken.0 > 0 {
                    ok &= today.woken.0 > 0;
                    write!(
                        said,
                        "; woken {} steps (today {})",
                        self.woken.0, today.woken.0
                    )
                    .expect("a string");
                }
                (Some(ok), said)
            }
        };
        Verdict {
            a2,
            a3,
            a4,
            a4_said,
        }
    }

    /// The block of a run and its `ROW` line.
    fn said(&self, model: &Model, today: Option<&Self>) -> String {
        let case = &model.case;
        let ok = |b: bool| if b { "ok" } else { "NO" };
        let reach = self.spec.reach;
        let verdict = self.verdict(case, today);
        let (most, first) = self.crossed();
        let rest = self
            .rest
            .map_or_else(|| "never".to_owned(), |step| format!("step {step}"));
        let mut said = format!("{} | {}\n", model.said(), self.spec.label);
        if let Some(step) = self.nan_at {
            writeln!(said, "    NOT A NUMBER at step {step}: the run ends there")
                .expect("a string");
        }
        writeln!(
            said,
            "    crossed by sample of 0.25 s: {}",
            self.samples
                .iter()
                .map(|s| s.crossed.pairs.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        )
        .expect("a string");
        if !self.early.is_empty() {
            writeln!(
                said,
                "    crossed after each of the first steps: {}",
                self.early
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(" ")
            )
            .expect("a string");
        }
        if most.crossed.pairs > 0 {
            writeln!(
                said,
                "    the most at step {}: {}",
                most.step,
                most.crossed.said()
            )
            .expect("a string");
        }
        let pose = &self.samples[0].layers;
        writeln!(
            said,
            "    pose: layers nearest {} mm, {} pairs under the thickness, {} under half; within \
             reach of a vertex {} at most, {} at the 99th",
            nearest_said(pose.nearest, reach),
            pose.under,
            pose.under_half,
            pose.most,
            pose.p99,
        )
        .expect("a string");
        let worst = |pick: fn(&Layers) -> u32| {
            self.samples
                .iter()
                .map(|s| pick(&s.layers))
                .max()
                .unwrap_or(0)
        };
        let nearest = self
            .samples
            .iter()
            .map(|s| s.layers.nearest)
            .fold(f32::MAX, f32::min);
        writeln!(
            said,
            "    over the samples: within reach of a vertex {} at most, {} at the 99th at worst, \
             {} vertices past the slots at worst (the nearest left out at {} mm); layers nearest \
             {} mm",
            worst(|l| l.most),
            worst(|l| l.p99),
            worst(|l| l.over_slots as u32),
            nearest_said(
                self.samples
                    .iter()
                    .map(|s| s.layers.left_out)
                    .fold(f32::MAX, f32::min),
                reach
            ),
            nearest_said(nearest, reach),
        )
        .expect("a string");
        writeln!(
            said,
            "    rest (D81): {rest}; after it {} steps with a vertex over {REST_SPEED_MM_S} mm/s \
             (top {:.1}); {:.1} mm/s at the end; from the rest to the end a vertex moves {}",
            self.woken.0,
            self.woken.1,
            self.top_end,
            self.drift.map_or_else(
                || "-".to_owned(),
                |(most, most_99)| format!("{most:.3} mm at most, {most_99:.3} at the 99th")
            ),
        )
        .expect("a string");
        // The fastest vertex of every half second, and the longest quiet run after the growth.
        let (mut longest, mut quiet) = (0_u32, 0_u32);
        for (k, &top) in self.tops.iter().enumerate() {
            quiet = if k as u32 + 1 >= GROW_FRAMES && top < REST_SPEED_MM_S {
                quiet + 1
            } else {
                0
            };
            longest = longest.max(quiet);
        }
        writeln!(
            said,
            "    fastest vertex by half second, mm/s: {} | longest quiet run {longest} steps",
            self.tops
                .chunks(30)
                .map(|half| format!("{:.0}", half.iter().copied().fold(0.0, f32::max)))
                .collect::<Vec<_>>()
                .join(" ")
        )
        .expect("a string");
        if self.rest.is_none() || self.woken.0 > 0 {
            said.push_str(&self.fast);
        }
        writeln!(
            said,
            "    a vertex goes at most {:.2} mm in a step during the growth (step {}), {:.2} \
             after (step {}); {:.2} mm between two refreshes (step {})",
            self.moved_step[0].0,
            self.moved_step[0].1,
            self.moved_step[1].0,
            self.moved_step[1].1,
            self.moved_refresh.0,
            self.moved_refresh.1,
        )
        .expect("a string");
        if self.spec.variant != Variant::Off {
            let [pose, growth, after] = self.entered;
            writeln!(
                said,
                "    entered the list: at the pose {} ({} under the thickness, {} under half); \
                 during the growth {} ({}, {}); after {} ({}, {})",
                pose.pairs,
                pose.under,
                pose.under_half,
                growth.pairs,
                growth.under,
                growth.under_half,
                after.pairs,
                after.under,
                after.under_half,
            )
            .expect("a string");
        }
        if let Some(list) = &self.edge_list {
            let [pose, later] = list.entered;
            writeln!(
                said,
                "    EDGES {} edges; pairs that entered the list: at the pose {} ({} across and \
                 under the thickness, {} under half); later {} ({}, {}); {} rows full with an \
                 edge within reach left out at worst, the nearest at {} mm",
                list.edges,
                pose.pairs,
                pose.under,
                pose.under_half,
                later.pairs,
                later.under,
                later.under_half,
                list.crowded,
                nearest_said(list.left_out, reach),
            )
            .expect("a string");
        }
        if let Some(m) = &self.at_rest {
            writeln!(said, "    at rest, {}", m.said(case.rule, self.rest, reach))
                .expect("a string");
        }
        if let Some(m) = &self.at_end {
            writeln!(
                said,
                "    at the end, {}",
                m.said(case.rule, self.rest, reach)
            )
            .expect("a string");
        }
        let shown = self.shown();
        let entered_late = self.entered[1].under_half + self.entered[2].under_half;
        writeln!(
            said,
            "ROW | {} | {} | crossed: pose {}, most {} (first at step {}; {} blind, {} apart, {} \
             pressed), rest {}, end {} | A2 {} | criterion 2 and rule {} (pairs {:.2}/{:.2} mm, skin {:+.2} mm, warp {:+.2}%) | \
             rest {rest} ({}) A4 {} | move {:.1}/{:.1} mm a step, {:.1} a refresh | within reach \
             {}/{} | entered under half: pose {}, later {} | layers at rest {} mm | {:.0} ms a \
             step",
            model.said(),
            self.spec.label,
            self.samples[0].crossed.pairs,
            most.crossed.pairs,
            first.map_or_else(|| "-".to_owned(), |s| s.to_string()),
            most.crossed.blind,
            most.crossed.apart,
            most.crossed.pressed,
            self.at_rest
                .as_ref()
                .map_or_else(|| "-".to_owned(), |m| m.crossed.pairs.to_string()),
            self.at_end
                .as_ref()
                .map_or_else(|| "-".to_owned(), |m| m.crossed.pairs.to_string()),
            ok(verdict.a2),
            ok(verdict.a3),
            shown.map_or(f32::NAN, |m| m.pair_max),
            shown.map_or(f32::NAN, |m| m.pair_mean),
            shown.map_or(f32::NAN, |m| m.nearest),
            shown.map_or(f32::NAN, |m| 100.0 * m.warp),
            verdict.a4_said,
            verdict.a4.map_or("?", ok),
            self.moved_step[0].0,
            self.moved_step[1].0,
            self.moved_refresh.0,
            worst(|l| l.most),
            worst(|l| l.p99),
            self.entered[0].under_half,
            entered_late,
            shown.map_or_else(
                || "-".to_owned(),
                |m| nearest_said(m.layers.nearest, reach)
            ),
            self.ms_per_step,
        )
        .expect("a string");
        said
    }
}

/// The runs of `TOUCH_RUNS` on one garment, each on its thread, printed in their order.
fn probe(case: Case) {
    let started = std::time::Instant::now();
    let model = Model::of(case);
    let specs = Spec::listed();
    let twice = std::env::var("TOUCH_TWICE").as_deref() == Ok("1");
    let cloth = model.worn.taped.cloth();
    println!(
        "{}: {} vertices, {} triangles, {} links, {} tapes, {} welded vertices; Tela, {} s \
         from the pose, {SUBSTEPS} substeps, seams once, SdfHalf, pack_taped; thickness \
         {TOUCH_THICKNESS_MM} mm; built in {:.0} s",
        model.said(),
        model.worn.taped.vertex_count(),
        model.worn.taped.triangle_count(),
        cloth.links.len(),
        cloth.bands.len(),
        model
            .weld
            .iter()
            .enumerate()
            .filter(|&(v, &class)| class as usize != v)
            .count(),
        frames() / 60,
        started.elapsed().as_secs_f64(),
    );
    for (k, (piece, copy, triangles)) in model.worn.meshes.iter().enumerate() {
        println!(
            "    mesh {k}: piece {piece}{}, {} triangles",
            if *copy { " mirrored" } else { "" },
            triangles.len()
        );
    }
    let falls: Vec<(Fall, Option<bool>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = specs
            .iter()
            .map(|spec| {
                let model = &model;
                scope.spawn(move || {
                    let first = fall(model, spec);
                    let same = twice.then(|| fall(model, spec).bytes == first.bytes);
                    (first, same)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("a run"))
            .collect()
    });
    let today = falls
        .iter()
        .map(|(fall, _)| fall)
        .find(|fall| fall.spec.variant == Variant::Off);
    for (fall, same) in &falls {
        print!("{}", fall.said(&model, today));
        if let Some(same) = same {
            println!(
                "    twice: {}",
                if *same {
                    "the same bytes"
                } else {
                    "DIFFERENT BYTES"
                }
            );
        }
    }
    println!("{:.0} s", started.elapsed().as_secs_f64());
}

/// Rule A1: the poses. Per garment: pairs crossed (zero, or the premise of AC-D2 falls),
/// the least distance between a vertex and a triangle it may touch with one and with two
/// rings left out, and how many pairs start under the thickness.
#[test]
#[ignore = "a probe: prints a table, a minute"]
fn poses() {
    let rows: Vec<String> = std::thread::scope(|scope| {
        let handles: Vec<_> = POSES
            .iter()
            .map(|&case| {
                scope.spawn(move || {
                    let model = Model::of(case);
                    let cloth = model.worn.taped.cloth();
                    let state = model.worn.taped.state();
                    let ring = Contact::of(
                        &cloth,
                        &model.weld,
                        SKIP_RINGS,
                        TOUCH_SLOTS as u32,
                        TOUCH_REACH_MM,
                    );
                    let crossed = Crossed::of(
                        &model,
                        &ring,
                        &state,
                        &mut CrossWork::new(),
                        &mut Vec::new(),
                    );
                    let mut said = format!(
                        "POSE | {} | {} triangles | crossed {}",
                        model.said(),
                        model.worn.taped.triangle_count(),
                        crossed.said(),
                    );
                    for rings in [1, 2] {
                        let contact = Contact::of(
                            &cloth,
                            &model.weld,
                            rings,
                            TOUCH_SLOTS as u32,
                            TOUCH_REACH_MM,
                        );
                        let l = layers(&state, &cloth, &contact, &mut Vec::new());
                        write!(
                            said,
                            " | rings {rings}: nearest {} mm, {} pairs under {TOUCH_THICKNESS_MM} \
                             mm, {} under half, within reach {} at most and {} at the 99th",
                            nearest_said(l.nearest, TOUCH_REACH_MM),
                            l.under,
                            l.under_half,
                            l.most,
                            l.p99,
                        )
                        .expect("a string");
                    }
                    said
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("a pose"))
            .collect()
    });
    for row in rows {
        println!("{row}");
    }
}

#[test]
#[ignore = "a probe: prints a table, minutes"]
fn abito_42() {
    probe(Case {
        formed: true,
        ..case("abito", ABITO, 42, Rule::Dress)
    });
}

#[test]
#[ignore = "a probe: prints a table, minutes"]
fn abito_38() {
    probe(case("abito", ABITO, 38, Rule::Dress));
}

#[test]
#[ignore = "a probe: prints a table, minutes"]
fn abito_44() {
    probe(case("abito", ABITO, 44, Rule::Dress));
}

#[test]
#[ignore = "a probe: prints a table, minutes"]
fn abito_54() {
    probe(case("abito", ABITO, 54, Rule::Dress));
}

#[test]
#[ignore = "a probe: prints a table, minutes"]
fn ruota_38() {
    probe(case("gonna-ruota", RUOTA, 38, Rule::Skirt));
}

#[test]
#[ignore = "a probe: prints a table, minutes"]
fn ruota_44() {
    probe(case("gonna-ruota", RUOTA, 44, Rule::Skirt));
}

#[test]
#[ignore = "a probe: prints a table, minutes"]
fn ruota_54() {
    probe(case("gonna-ruota", RUOTA, 54, Rule::Skirt));
}

#[test]
#[ignore = "a probe: prints a table, minutes"]
fn manica_44() {
    probe(case("corpetto-manica", MANICA, 44, Rule::Sleeve));
}

/// Not one of the garments of the rules A2 to A5: the one pose of rule A1 that crosses.
#[test]
#[ignore = "a probe: prints a table, minutes"]
fn manica_54() {
    probe(case("corpetto-manica", MANICA, 54, Rule::Sleeve));
}

#[test]
#[ignore = "a probe: prints a table, minutes"]
fn piega_44() {
    probe(case("gonna-piega", PIEGA, 44, Rule::Skirt));
}

#[test]
#[ignore = "a probe: prints a table, minutes"]
fn corpetto_54() {
    probe(case("corpetto-piega", CORPETTO, 54, Rule::Bodice));
}
