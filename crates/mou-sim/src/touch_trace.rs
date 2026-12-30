//! What every pass of a substep does to a few vertices, for the probes of the contact
//! (AC-T03c, rule C0: why a garment with the contact of the edges does not come to rest).
//! It only looks: [`crate::touch::substep_seen`] shows it the state after each pass and
//! [`crate::touch::Near::parts`] what the contact summed. Nothing of the frame runs it.
//!
//! For the vertices it watches, and the vertices sewn to them (the welded class is
//! watched whole), a [`Trace`] keeps per substep:
//!
//! - the correction of every pass, and that of the contact split into the vertex's own
//!   contacts, the reactions it got as a corner (V2) and what it got as an end of an edge
//!   (V3), each already divided by the count of the mean;
//! - how far each sewn pair is open after the seams, after the contact and after the skin;
//! - for every pair of edges of the list with an end on a watched class: whether it is
//!   across, where (`s`, `t`), the sine of the two edges, the height and the side it is
//!   remembered on, as the contact of that substep finds them.
//!
//! [`Trace::said`] writes it, with the angle of the fold of the cloth along each seam edge
//! at a watched vertex.

use std::fmt::Write as _;

use glam::Vec3;

use crate::cpu::{Cloth, State};
use crate::touch::{Near, Pass, TOUCH_BACK, TOUCH_NONE, across, edge_of};

/// Micrometres in a millimetre: the corrections of a substep are written in µm.
const UM: f32 = 1000.0;

/// One watched vertex in one substep.
#[derive(Clone, Copy, Debug, Default)]
struct Moved {
    /// The correction of each [`Pass`], in the order of the substep, mm.
    by: [Vec3; 8],
    /// Of the contact: own contacts, reactions, edges, each over the count of the mean.
    parts: [Vec3; 3],
    /// How many corrections each of the three is the sum of.
    counts: [f32; 3],
    /// Distance to its twin after the seams, the contact and the skin, mm.
    open: [f32; 3],
    /// Speed at the end of the substep, mm/s.
    speed: f32,
}

/// One pair of edges as the contact of a substep finds it.
#[allow(clippy::struct_excessive_bools)] // four things a pair is or is not
#[derive(Clone, Copy, Debug, Default)]
struct Pair {
    listed: bool,
    over: bool,
    s: f32,
    t: f32,
    sine: f32,
    height: f32,
    back: bool,
    pushes: bool,
}

/// See the module.
#[derive(Debug)]
pub struct Trace {
    watched: Vec<usize>,
    /// For each watched vertex, another vertex of its welded class, if it has one.
    twin: Vec<Option<usize>>,
    weld: Vec<u32>,
    thickness: f32,
    /// Where each watched vertex was after the pass before.
    last: Vec<Vec3>,
    /// The substep being seen, per watched vertex.
    now: Vec<Moved>,
    /// Every substep seen, per watched vertex.
    substeps: Vec<Vec<Moved>>,
    /// The pairs of edges seen with an end on a watched class, and each in every substep.
    pairs: Vec<([usize; 2], Vec<Pair>)>,
}

impl Trace {
    /// A trace of `vertices` and of every vertex welded to one of them (`weld` as
    /// [`crate::touch::skip_rows`] takes it), for a contact of `thickness` mm.
    #[must_use]
    pub fn new(vertices: &[usize], weld: &[u32], thickness: f32) -> Self {
        let mut watched: Vec<usize> = Vec::new();
        for &v in vertices {
            for (other, &class) in weld.iter().enumerate() {
                if class == weld[v] && !watched.contains(&other) {
                    watched.push(other);
                }
            }
        }
        let twin = watched
            .iter()
            .map(|&v| {
                watched
                    .iter()
                    .copied()
                    .find(|&other| other != v && weld[other] == weld[v])
            })
            .collect();
        Self {
            last: vec![Vec3::ZERO; watched.len()],
            now: vec![Moved::default(); watched.len()],
            twin,
            watched,
            weld: weld.to_vec(),
            thickness,
            substeps: Vec::new(),
            pairs: Vec::new(),
        }
    }

    /// The vertices watched: those asked for and the ones sewn to them.
    #[must_use]
    pub fn watched(&self) -> &[usize] {
        &self.watched
    }

    /// Before a substep: where the watched vertices are.
    pub fn begin(&mut self, state: &State) {
        for (last, &v) in self.last.iter_mut().zip(&self.watched) {
            *last = state.pos[v].truncate();
        }
        self.now.fill(Moved::default());
    }

    /// After a pass of the substep begun: to be called from the observer of
    /// [`crate::touch::substep_seen`].
    pub fn see(&mut self, pass: Pass, state: &State, near: &Near) {
        // The passes are numbered in the order of the substep.
        let which = pass as usize;
        let open = |v: usize, twin: Option<usize>| {
            twin.map_or(0.0, |twin| {
                (state.pos[v].truncate() - state.pos[twin].truncate()).length()
            })
        };
        for (k, &v) in self.watched.iter().enumerate() {
            let p = state.pos[v].truncate();
            let moved = &mut self.now[k];
            moved.by[which] = p - self.last[k];
            self.last[k] = p;
            match pass {
                Pass::Links => moved.open[0] = open(v, self.twin[k]),
                Pass::Touch => {
                    moved.open[1] = open(v, self.twin[k]);
                    if let Some(parts) = near.parts() {
                        let all = [&parts.own, &parts.reaction, &parts.edges]
                            .map(|part| part.get(v).copied().unwrap_or_default());
                        let count: f32 = all.iter().map(|sum| sum.w).sum();
                        for (i, sum) in all.into_iter().enumerate() {
                            moved.counts[i] = sum.w;
                            if count > 0.0 {
                                moved.parts[i] = sum.truncate() / count;
                            }
                        }
                    }
                }
                Pass::Skin => moved.open[2] = open(v, self.twin[k]),
                Pass::Velocity => moved.speed = state.vel[v].truncate().length(),
                _ => {}
            }
        }
        // The contact reads the positions the bands leave.
        if pass == Pass::Bands {
            self.see_pairs(state, near);
        }
        if pass == Pass::Velocity {
            self.substeps.push(self.now.clone());
        }
    }

    /// The pairs of edges of the list with an end on a watched class, as the contact that
    /// follows will find them.
    fn see_pairs(&mut self, state: &State, near: &Near) {
        let seen = self.substeps.len();
        let at = |v: u32| state.pos[v as usize].truncate();
        let ours = |ends: [u32; 2]| {
            ends.iter().any(|&end| {
                self.watched
                    .iter()
                    .any(|&v| self.weld[v] == self.weld[end as usize])
            })
        };
        let mut found: Vec<([usize; 2], Pair)> = Vec::new();
        for edge in 0..near.edges() {
            let one = near.edge_ends(edge);
            for &entry in near.edge_row(edge) {
                if entry == TOUCH_NONE {
                    break;
                }
                let other_edge = edge_of(entry) as usize;
                let other = near.edge_ends(other_edge);
                if !ours(one) && !ours(other) {
                    continue;
                }
                let (u, v) = (at(one[1]) - at(one[0]), at(other[1]) - at(other[0]));
                let now = across(u, v, at(one[0]) - at(other[0]));
                let back = entry & TOUCH_BACK != 0;
                let side = if back { -1.0 } else { 1.0 };
                found.push((
                    [edge, other_edge],
                    Pair {
                        listed: true,
                        over: now.over,
                        s: now.s,
                        t: now.t,
                        sine: u.cross(v).length() / (u.length() * v.length()),
                        height: now.height,
                        back,
                        pushes: now.over && self.thickness - side * now.height > 0.0,
                    },
                ));
            }
        }
        for (key, pair) in found {
            let at = self
                .pairs
                .iter()
                .position(|(k, _)| *k == key)
                .unwrap_or_else(|| {
                    self.pairs.push((key, Vec::new()));
                    self.pairs.len() - 1
                });
            let history = &mut self.pairs[at].1;
            history.resize(seen, Pair::default());
            history.push(pair);
        }
        for (_, history) in &mut self.pairs {
            history.resize(seen + 1, Pair::default());
        }
    }

    /// The angle between the two sides of the cloth along each seam edge at vertex `v`
    /// and its twin, degrees: 180 is flat, 0 is folded shut. A seam edge is a border edge
    /// `v x` of the mesh of `v` whose other end is welded to an end `y` of a border edge
    /// of the twin; the angle is that of the third corners of the two triangles, seen
    /// along the edge. Returns `(x, y, degrees)`.
    #[must_use]
    pub fn folds(
        &self,
        state: &State,
        cloth: &Cloth<'_>,
        v: usize,
        twin: usize,
    ) -> Vec<(usize, usize, f32)> {
        // The border edges at a vertex: (other end, third corner of the one triangle).
        let border = |v: usize| -> Vec<(usize, usize)> {
            let rows = cloth.vert_tris;
            let mut wings: Vec<(usize, usize, u32)> = Vec::new();
            for &corner in &rows.entries[rows.offsets[v] as usize..rows.offsets[v + 1] as usize] {
                let t = 3 * (corner as usize / 3);
                let tri = [0, 1, 2].map(|k| cloth.tris[t + k] as usize);
                for &x in tri.iter().filter(|&&x| x != v) {
                    // A triangle with a corner twice has no third: it is flat anyway.
                    let third = tri.into_iter().find(|&y| y != v && y != x).unwrap_or(x);
                    match wings.iter_mut().find(|(other, ..)| *other == x) {
                        Some(wing) => wing.2 += 1,
                        None => wings.push((x, third, 1)),
                    }
                }
            }
            wings
                .into_iter()
                .filter(|&(.., count)| count == 1)
                .map(|(x, third, _)| (x, third))
                .collect()
        };
        let at = |v: usize| state.pos[v].truncate();
        let mut out = Vec::new();
        for (x, wing_x) in border(v) {
            for &(y, wing_y) in &border(twin) {
                if x == y || self.weld[x] != self.weld[y] {
                    continue;
                }
                let along = (at(x) - at(v)).normalize_or_zero();
                let across_of = |from: usize, wing: usize| {
                    let to = at(wing) - at(from);
                    (to - along * to.dot(along)).normalize_or_zero()
                };
                let cosine = across_of(v, wing_x).dot(across_of(twin, wing_y));
                out.push((x, y, cosine.clamp(-1.0, 1.0).acos().to_degrees()));
            }
        }
        out
    }

    /// The trace written out: the last `detail` substeps pass by pass, then every
    /// substep seen in short (means per vertex, the pairs of edges), then the folds as
    /// `state` has them.
    #[must_use]
    pub fn said(&self, state: &State, cloth: &Cloth<'_>, near: &Near, detail: usize) -> String {
        let mut said = String::new();
        let seen = self.substeps.len();
        let um = |v: Vec3| format!("({:+.1}, {:+.1}, {:+.1})", UM * v.x, UM * v.y, UM * v.z);
        let name = |k: usize| match self.twin[k] {
            Some(twin) => format!("v{} (sewn to v{twin})", self.watched[k]),
            None => format!("v{}", self.watched[k]),
        };
        writeln!(
            said,
            "    TRACE of {seen} substeps, the last {detail} pass by pass; corrections in µm \
             (lengths, vectors where it says), openings of the sewn pair in µm"
        )
        .expect("a string");
        for (n, substep) in self
            .substeps
            .iter()
            .enumerate()
            .skip(seen.saturating_sub(detail))
        {
            writeln!(said, "      substep {} of {seen}", n + 1).expect("a string");
            for (k, moved) in substep.iter().enumerate() {
                let length = |pass: Pass| UM * moved.by[pass as usize].length();
                let net: Vec3 = moved.by.iter().sum();
                writeln!(
                    said,
                    "        {}: predict {:.1} strain {:.1} bend {:.1} links {:.1} {} bands {:.1} | \
                     touch {:.1} {} = own {}×{} + reactions {}×{} + edges {}×{} | skin {:.1} | \
                     open {:.1} → {:.1} → {:.1} | net {} at {:.1} mm/s",
                    name(k),
                    length(Pass::Predict),
                    length(Pass::Strain),
                    length(Pass::Bend),
                    length(Pass::Links),
                    um(moved.by[3]),
                    length(Pass::Bands),
                    length(Pass::Touch),
                    um(moved.by[5]),
                    um(moved.parts[0]),
                    moved.counts[0],
                    um(moved.parts[1]),
                    moved.counts[1],
                    um(moved.parts[2]),
                    moved.counts[2],
                    length(Pass::Skin),
                    UM * moved.open[0],
                    UM * moved.open[1],
                    UM * moved.open[2],
                    um(net),
                    moved.speed,
                )
                .expect("a string");
            }
        }
        self.say_means(&mut said, &name);
        self.say_pairs(&mut said, near, detail);
        for (k, &v) in self.watched.iter().enumerate() {
            let Some(twin) = self.twin[k] else { continue };
            if twin < v {
                continue;
            }
            for (x, y, degrees) in self.folds(state, cloth, v, twin) {
                writeln!(
                    said,
                    "      fold along the seam edge v{v}–v{x} / v{twin}–v{y}: {degrees:.1}° \
                     (180 flat, 0 shut)"
                )
                .expect("a string");
            }
        }
        said
    }

    /// Per watched vertex over every substep seen: the mean length of the correction of
    /// each pass and of the three parts of the contact, how far the contact moves it from
    /// its twin, and the opening of the pair.
    #[allow(clippy::cast_precision_loss)] // a count of substeps
    fn say_means(&self, said: &mut String, name: &dyn Fn(usize) -> String) {
        let seen = self.substeps.len().max(1) as f32;
        writeln!(
            said,
            "      means over the {} substeps (µm): predict strain bend links bands touch skin | \
             own reactions edges | contact of the vertex less that of its twin | open after \
             links, touch, skin (mean, max)",
            self.substeps.len()
        )
        .expect("a string");
        for k in 0..self.watched.len() {
            let mean = |of: &dyn Fn(&Moved) -> f32| {
                UM * self.substeps.iter().map(|s| of(&s[k])).sum::<f32>() / seen
            };
            let most = |of: &dyn Fn(&Moved) -> f32| {
                UM * self.substeps.iter().map(|s| of(&s[k])).fold(0.0, f32::max)
            };
            let other = self.twin[k].and_then(|twin| self.watched.iter().position(|&v| v == twin));
            let apart = other.map_or(0.0, |other| {
                UM * self
                    .substeps
                    .iter()
                    .map(|s| (s[k].by[5] - s[other].by[5]).length())
                    .sum::<f32>()
                    / seen
            });
            let passes: Vec<String> = (0..7)
                .map(|which| format!("{:.1}", mean(&|m: &Moved| m.by[which].length())))
                .collect();
            let parts: Vec<String> = (0..3)
                .map(|which| format!("{:.1}", mean(&|m: &Moved| m.parts[which].length())))
                .collect();
            let open: Vec<String> = (0..3)
                .map(|which| {
                    format!(
                        "{:.1} ({:.1})",
                        mean(&|m: &Moved| m.open[which]),
                        most(&|m: &Moved| m.open[which])
                    )
                })
                .collect();
            writeln!(
                said,
                "        {}: {} | {} | {apart:.1} | {}",
                name(k),
                passes.join(" "),
                parts.join(" "),
                open.join(", ")
            )
            .expect("a string");
        }
    }

    /// Every pair of edges seen: in how many substeps it was in the list, across, and
    /// pushing; how many times it went from pushing to not or back; and what it was in
    /// each of the last `detail` substeps.
    fn say_pairs(&self, said: &mut String, near: &Near, detail: usize) {
        writeln!(
            said,
            "      pairs of edges with an end on a watched class: {}; per substep `s t sine \
             height side`, `-` not across, `.` not in the list, `!` pushing",
            self.pairs.len()
        )
        .expect("a string");
        for ([edge, other], history) in &self.pairs {
            let count = |of: &dyn Fn(&Pair) -> bool| history.iter().filter(|p| of(p)).count();
            let switched = history
                .windows(2)
                .filter(|w| w[0].pushes != w[1].pushes)
                .count();
            let crossed = history
                .windows(2)
                .filter(|w| w[0].over != w[1].over)
                .count();
            let [a, b] = near.edge_ends(*edge);
            let [c, d] = near.edge_ends(*other);
            write!(
                said,
                "        v{a}–v{b} × v{c}–v{d}: listed {} across {} pushing {} of {}; pushing \
                 switched {switched} times, across {crossed} |",
                count(&|p| p.listed),
                count(&|p| p.over),
                count(&|p| p.pushes),
                history.len(),
            )
            .expect("a string");
            for pair in history.iter().skip(history.len().saturating_sub(detail)) {
                if !pair.listed {
                    said.push_str(" .");
                } else if !pair.over {
                    write!(said, " -({:.2} {:.2} {:.2})", pair.s, pair.t, pair.sine)
                        .expect("a string");
                } else {
                    write!(
                        said,
                        " {:.2} {:.2} {:.2} {:+.3} {}{}",
                        pair.s,
                        pair.t,
                        pair.sine,
                        pair.height,
                        if pair.back { "back" } else { "front" },
                        if pair.pushes { "!" } else { "" },
                    )
                    .expect("a string");
                }
                said.push(';');
            }
            said.push('\n');
        }
    }
}
