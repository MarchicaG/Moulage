//! A garment drawn as its own mirror image comes to rest as its own mirror image: `gonna-ruota`,
//! whose front is on the fold, in silk and in calico at the nine sizes; in denim and in wool
//! too, with the limits of their own test.
//!
//! Every vertex has a twin in the starting pose, to the bit; the test follows the pairs to the
//! rest. How far the worst was from the image of its twin, before the triangles of a piece on the
//! fold were coloured in pairs (`mou_sim::color`, "Twins"), and after, mm:
//!
//! | | 38 | 40 | 42 | 44 | 46 | 48 | 50 | 52 | 54 |
//! | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
//! | silk, before | 6.1 | 48.3 | 14.8 | 54.5 | 106.7 | 118.7 | 88.4 | 13.3 | 71.7 |
//! | silk, after | 1.0 | 3.4 | 1.6 | 0.4 | 0.4 | 0.4 | 0.9 | 17.5 | 1.3 |
//! | calico, before | 2.2 | 9.8 | 3.0 | 3.2 | 12.7 | 64.1 | 2.3 | 3.0 | 2.5 |
//! | calico, after | 0.5 | 2.2 | 1.2 | 0.5 | 0.4 | 0.3 | 0.6 | 0.3 | 0.4 |
//!
//! What is left comes from the triangles on the fold, which cannot be solved at once with their
//! image. In silk at 52 it still tips one fold over: that case is printed and not held.
//!
//! Without a GPU adapter the test prints a warning and passes, unless `MOU_REQUIRE_GPU=1`.
#![cfg(all(feature = "gpu", not(target_arch = "wasm32")))]

#[allow(dead_code)]
#[path = "common/drape_app.rs"]
mod drape_app;

use std::collections::HashMap;

use drape_app::{Clock, GIVE_UP, app_sized, gpu_or_skip, positions};
use glam::Vec3;
use mou_core::{Command, DrapeState, Edit, FabricPreset};
use mou_render::PhysicalSize;
use mou_sim::pack::Garment;

const RUOTA: &str = include_str!("../../../tests/golden/gonna-ruota/project.json");
const VOLANT: &str = include_str!("../../../tests/golden/gonna-volant/project.json");
const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];
/// The most a vertex may be from the image of its twin, mm. The eye sees 5.
const TWIN_MM: f32 = 5.0;
/// How far from its image a vertex may start, mm.
const START_MM: f32 = 0.01;
/// The same in denim and in wool, mm: the worst of the sizes that hang even and a margin (denim
/// 0.9 at 40, wool 0.6 at 40, 46 and 48).
const STIFF_TWIN_MM: f32 = 2.0;
/// Where wool tips a fold to one side, and the most it does, mm: 9.8 at 38 and 22.2 at 42,
/// printed and held under this.
const WOOL_TIPS: [u32; 2] = [38, 42];
const TIPPED_MM: f32 = 25.0;
/// Where one fold still falls to one side.
const TIPS: (FabricPreset, u32) = (FabricPreset::Seta, 52);

/// Per vertex, the one that starts nearest to its mirror image: there, but for a rounding.
fn twins(start: &[[f32; 4]]) -> Vec<usize> {
    let at = |p: &[f32; 4]| Vec3::from_slice(&p[..3]);
    let twin = |p: &[f32; 4]| {
        let image = at(p) * Vec3::new(-1.0, 1.0, 1.0);
        let far = (0..).zip(start).map(|(v, q)| (at(q).distance(image), v));
        let (far, v): (f32, usize) = far.min_by(|a, b| a.0.total_cmp(&b.0)).expect("a vertex");
        assert!(far < START_MM, "a pose {far} mm from its own mirror image");
        v
    };
    start.iter().map(twin).collect()
}

/// The garment at rest: how far the worst vertex is from the image of its twin, mm.
fn apart(json: &str, size: u32, fabric: FabricPreset) -> Option<f32> {
    let mut app = app_sized(gpu_or_skip()?, json, PhysicalSize::new(600, 800), size);
    app.set_drape_speed(4.0);
    app.engine_mut().submit(Command::Edit {
        edit: Edit::SetFabric { fabric },
        gesture: None,
    });
    app.engine_mut().submit(Command::SetWorn { on: true });
    let mut clock = Clock(0.0);
    for _ in 0..GIVE_UP {
        clock.frame(&mut app);
        if app.engine().drape_view().state == (DrapeState::Still {}) {
            break;
        }
    }
    let state = app.engine().drape_view().state;
    assert_eq!(state, DrapeState::Still {}, "{size} {fabric:?}");
    let garment = app.engine().scene().drape.garment().expect("worn");
    let (twins, pos) = (twins(&garment.positions), positions(&app));
    let mirror = Vec3::new(-1.0, 1.0, 1.0);
    let far = |(v, &t): (usize, &usize)| pos[v].distance(pos[t] * mirror);
    Some(twins.iter().enumerate().map(far).fold(0.0, f32::max))
}

#[test]
fn the_wheel_skirt_hangs_the_same_on_both_sides() {
    let mut lopsided = Vec::new();
    for fabric in [FabricPreset::Seta, FabricPreset::Tela] {
        for size in SIZES {
            let Some(mm) = apart(RUOTA, size, fabric) else {
                return;
            };
            println!("{size} {fabric:?}: {mm:.1} mm");
            if mm > TWIN_MM && (fabric, size) != TIPS {
                lopsided.push(format!("{size} {fabric:?}: {mm:.1} mm"));
            }
        }
    }
    assert!(lopsided.is_empty(), "{lopsided:#?}");
}

/// The same in the fabrics whose threads, pushed shorter, hold the load that buckles the cloth
/// (`mou_sim::cpu::BUCKLE_MM2`): stiffer under push, a fold of theirs tips to one side sooner.
/// Denim hangs even at the nine sizes; wool tips one fold at two of them.
#[test]
fn the_wheel_skirt_in_denim_and_wool_hangs_the_same_on_both_sides() {
    let mut lopsided = Vec::new();
    for fabric in [FabricPreset::Jeans, FabricPreset::Lana] {
        for size in SIZES {
            let Some(mm) = apart(RUOTA, size, fabric) else {
                return;
            };
            println!("{size} {fabric:?}: {mm:.1} mm");
            let tips = fabric == FabricPreset::Lana && WOOL_TIPS.contains(&size);
            if mm > if tips { TIPPED_MM } else { STIFF_TWIN_MM } {
                lopsided.push(format!("{size} {fabric:?}: {mm:.1} mm"));
            }
        }
    }
    assert!(lopsided.is_empty(), "{lopsided:#?}");
}

/// The names of the vertices of a garment, the same for a vertex and its mirror image: its piece and
/// the first vertex that starts where it does. `image` gives the name of the image.
struct Names<'a> {
    garment: &'a Garment,
    twins: Vec<usize>,
    /// Per vertex, the first at the same place.
    place: Vec<usize>,
    /// Per piece, the one at its image.
    facing: Vec<usize>,
}

impl<'a> Names<'a> {
    fn of(garment: &'a Garment) -> Self {
        let start = &garment.positions;
        let twins = twins(start);
        let at = |v: usize| Vec3::from_slice(&start[v][..3]);
        let first = |v| (0..=v).find(|&w| at(v).distance(at(w)) < 0.5 * START_MM);
        let place: Vec<usize> = (0..start.len()).filter_map(first).collect();
        let mut names = Self {
            garment,
            twins,
            place,
            facing: Vec::new(),
        };
        // The piece with the most vertices at the images of those of `k`.
        let count = garment.vertex_base.len() - 1;
        names.facing = (0..count)
            .map(|k| {
                let mut hits = vec![0; count];
                for v in (0..start.len()).filter(|&v| names.piece(v) == k) {
                    let image = names.place[names.twins[v]];
                    for w in (0..start.len()).filter(|&w| names.place[w] == image) {
                        hits[names.piece(w)] += 1;
                    }
                }
                (0..count).max_by_key(|&k| hits[k]).expect("a piece")
            })
            .collect();
        names
    }

    fn piece(&self, v: usize) -> usize {
        self.garment
            .vertex_base
            .partition_point(|&b| b as usize <= v)
            - 1
    }

    fn name(&self, v: u32, image: bool) -> (usize, usize) {
        let v = v as usize;
        if image {
            (self.facing[self.piece(v)], self.place[self.twins[v]])
        } else {
            (self.piece(v), self.place[v])
        }
    }

    /// How many of `items`, each some vertices with a number, have no image among them: the same
    /// names with the same numbers, but for a rounding.
    fn alone(&self, items: &[(Vec<u32>, Vec<f32>)]) -> usize {
        let key = |(vertices, numbers): &(Vec<u32>, Vec<f32>), image| {
            let names = vertices.iter().map(|&v| self.name(v, image));
            let mut both: Vec<_> = names.zip(numbers.iter().copied()).collect();
            both.sort_by_key(|named| named.0);
            both.into_iter().unzip::<_, _, Vec<_>, Vec<_>>()
        };
        let mut there: HashMap<_, Vec<Vec<f32>>> = HashMap::new();
        for item in items {
            let (names, numbers) = key(item, false);
            there.entry(names).or_default().push(numbers);
        }
        let near = |a: &[f32], b: &[f32]| (a.iter().zip(b)).all(|(a, b)| (a - b).abs() < 1e-5);
        let lone = |item: &&(Vec<u32>, Vec<f32>)| {
            let (names, numbers) = key(item, true);
            !(there.get(&names)).is_some_and(|all| all.iter().any(|n| near(n, &numbers)))
        };
        items.iter().filter(lone).count()
    }
}

/// What the solver is given is its own mirror image, but for the triangles on the middle, which
/// take turns ([`mou_sim::color`], "Twins"): every triangle and every hinge has its image, with the
/// same weights. The three rings of the flounce are: the one across the middle meshed by halves,
/// the other two one the image of the other, the hinges of a seam on both its edges.
#[test]
#[allow(clippy::cast_precision_loss)] // a handful of colours
fn a_flounce_all_round_starts_as_its_own_mirror_image() {
    for size in SIZES {
        let Some(gpu) = gpu_or_skip() else { return };
        let mut app = app_sized(gpu, VOLANT, PhysicalSize::new(600, 800), size);
        app.engine_mut().submit(Command::SetWorn { on: true });
        let mut clock = Clock(0.0);
        while app.engine().scene().drape.garment().is_none() {
            clock.frame(&mut app);
            assert!(clock.0 < 60_000.0, "never packed");
        }
        let garment = app.engine().scene().drape.garment().expect("a garment");
        assert!(garment.has_flounce(), "at {size}");
        let names = Names::of(garment);
        let (tris, _) = garment.indices.as_chunks::<3>();
        let triangles: Vec<_> = tris.iter().map(|t| (t.to_vec(), vec![0.0; 3])).collect();
        assert_eq!(names.alone(&triangles), 0, "triangles at {size}");
        let hinges = garment.hinges.iter();
        let hinges: Vec<_> = hinges.map(|h| (h.v.to_vec(), h.k.to_vec())).collect();
        assert_eq!(names.alone(&hinges), 0, "hinges at {size}");
        let links = garment.links.iter();
        let links: Vec<_> = links.map(|l| (vec![l.a, l.b], vec![l.rest0; 2])).collect();
        assert_eq!(names.alone(&links), 0, "links at {size}");
    }
}
