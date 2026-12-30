//! The slits of the document on the garment as worn (M8, "Tappa spacco"): below its end a seam
//! is not sewn, and its two sides are finished edges.
//!
//! The garment is sewn as if there were none, then [`WornSlits::cut`] takes out of the
//! [`Sewing`] the pairs under every slit. Nothing else has to know: without its pairs a seam
//! has no hinge across it and no triangles that close it, the crossings and the contact of
//! cloth on cloth see two edges, and the border of the garment, which the slit cuts open, is
//! no loop there (a hem has no tape).
//!
//! The end of a slit is on the vertex of the seam nearest to it, at least one segment from
//! either end: at most half a step of the mesh from where the paper has it. The number of the
//! vertex is found once per seam, on its first side, so the two sides end together.
//!
//! The two sides of a seam are posed one on the other, which says nothing of which side of
//! the other each is on: under a slit they are posed [`APART_MM`] into their pieces
//! ([`WornSlits::part`]), past the thickness of the contact, and so they stay.
//!
//! A slit of a seam that is there twice is on the traced side of the body alone (the left of
//! the wearer with the mirror on), as a zip is; one on a centre is between the two halves.

use glam::Vec3;
use mou_pattern::seams::SeamTable;
use mou_sim::mesh::SimMesh;
use mou_sim::sew::Sewing;

use super::closures::ClosureSet;
use super::trim::{HEM_MM, HEM_TIMES, OpenStretch, stiffen_beside};

/// How far into its piece each side of a slit is posed, mm; [`APART_FIRST_MM`] for the vertex
/// next to the end.
const APART_MM: f32 = 3.0;
const APART_FIRST_MM: f32 = 2.0;

/// A vertex under a slit, and those before and after it on its edge (itself at the end).
#[derive(Clone, Copy, Debug)]
struct Lip {
    v: u32,
    beside: [u32; 2],
    apart_mm: f32,
}

/// A stretch of the border of a piece that is a slit.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cut {
    piece: u32,
    /// The seam it is cut out of: its index in the seam table.
    seam: u32,
    stretch: OpenStretch,
    /// Which end of the stretch is where the sewing starts: its first vertex, its last.
    stop: [bool; 2],
    /// Between the two halves of the garment, and not on the traced side alone.
    centre: bool,
}

/// The slits of the garment being built, and the buffers that cut them.
#[derive(Debug, Default)]
pub struct WornSlits {
    cuts: Vec<Cut>,
    /// Per vertex of the garment, the seam it is cut out of, plus 1; 0 on none.
    open: Vec<u32>,
    lips: Vec<Lip>,
    /// The triangles of the garment with a corner under a slit.
    near: Vec<[u32; 3]>,
    /// Per vertex of `lips`, which way its piece is.
    into: Vec<Vec3>,
    stretches: Vec<OpenStretch>,
}

impl WornSlits {
    pub fn is_empty(&self) -> bool {
        self.cuts.is_empty()
    }

    /// Reads the slits of `set` on the meshes of the pieces, and takes their pairs out of
    /// `sewing`.
    pub fn cut<'a>(
        &mut self,
        set: &ClosureSet,
        table: &SeamTable,
        mesh: impl Fn(usize) -> Option<&'a SimMesh>,
        sewing: &mut Sewing,
    ) {
        self.read(set, table, &mesh);
        if self.cuts.is_empty() {
            return;
        }
        self.mark(&mesh, sewing);
        self.unsew(sewing);
    }

    /// The slits of `set` on the edges of the meshes.
    fn read<'a>(
        &mut self,
        set: &ClosureSet,
        table: &SeamTable,
        mesh: &impl Fn(usize) -> Option<&'a SimMesh>,
    ) {
        self.cuts.clear();
        for e in &set.edges {
            let (Some(open), Some(seam)) = (e.open_mm, table.seams.get(e.seam as usize)) else {
                continue;
            };
            let Some(side) = (0..2).find(|&k| {
                let side = &seam.sides[k];
                !side.twin && (side.piece, side.edge) == (e.piece, e.edge)
            }) else {
                continue;
            };
            let len = seam.len_mm[side];
            let Some(mesh) = mesh(e.piece as usize) else {
                continue;
            };
            let Some(last) = mesh.edge(e.edge as usize).len().checked_sub(1) else {
                continue;
            };
            let [from, to] = open;
            let stop = [from > 1e-6, to < len - 1e-6];
            let stretch = |[from, to]: [usize; 2]| OpenStretch {
                edge: e.edge,
                first: from,
                last: to,
            };
            // The other side of the seam was read just before: the same vertices.
            let before = self.cuts.last().filter(|c| c.seam == e.seam && side == 1);
            let ends = if let Some(before) = before {
                let OpenStretch {
                    first, last: end, ..
                } = before.stretch;
                if before.stop == stop {
                    [first, end]
                } else {
                    [last - end, last - first]
                }
            } else {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    clippy::cast_precision_loss,
                    reason = "between 0 and the vertices of an edge"
                )]
                let near = |mm: f64| (mm / len * last as f64).round().max(0.0) as usize;
                let inside = |k: usize| k.clamp(1.min(last), last.saturating_sub(1).max(1));
                [
                    if stop[0] { inside(near(from)) } else { 0 },
                    if stop[1] { inside(near(to)) } else { last },
                ]
            };
            if ends[0] < ends[1] && ends[1] <= last {
                self.cuts.push(Cut {
                    piece: e.piece,
                    seam: e.seam,
                    stretch: stretch(ends),
                    stop,
                    centre: seam.sides[1].twin,
                });
            }
        }
    }

    /// The vertices of the garment under the slits, and the triangles beside them.
    fn mark<'a>(&mut self, mesh: &impl Fn(usize) -> Option<&'a SimMesh>, sewing: &Sewing) {
        self.lips.clear();
        self.near.clear();
        self.open.clear();
        self.open.resize(sewing.vertices as usize, 0);
        for cut in &self.cuts {
            let p = cut.piece as usize;
            let Some(mesh) = mesh(p) else { continue };
            let (first, copy) = (sewing.piece_first[p], sewing.copy_first[p]);
            let e = cut.stretch.edge as usize;
            // The traced half, the mirrored one, and the same of the copy.
            for (base, edge, traced) in [
                (first, mesh.edge(e), true),
                (first, mesh.mirrored_edge(e), false),
                (copy, mesh.edge(e), false),
                (copy, mesh.mirrored_edge(e), true),
            ] {
                if base == mou_sim::sew::NO_COPY || !(traced || cut.centre) {
                    continue;
                }
                // The vertex where the sewing starts stays sewn.
                let from = cut.stretch.first + usize::from(cut.stop[0]);
                let to = (cut.stretch.last + 1).saturating_sub(usize::from(cut.stop[1]));
                for k in from..to.min(edge.len()) {
                    let v = base + edge[k];
                    if let Some(open) = self.open.get_mut(v as usize) {
                        *open = cut.seam + 1;
                    }
                    let first = cut.stop[0] && k == from || cut.stop[1] && k + 1 == to;
                    self.lips.push(Lip {
                        v,
                        beside: [k.saturating_sub(1), (k + 1).min(edge.len() - 1)]
                            .map(|k| base + edge[k]),
                        apart_mm: if first { APART_FIRST_MM } else { APART_MM },
                    });
                }
            }
        }
        for (p, (&first, &copy)) in sewing
            .piece_first
            .iter()
            .zip(&sewing.copy_first)
            .enumerate()
        {
            let Some(mesh) = mesh(p) else { continue };
            for base in [first, copy] {
                if base == mou_sim::sew::NO_COPY {
                    continue;
                }
                let of_garment = mesh.triangles.iter().map(|t| t.map(|v| base + v));
                let open = |v: &u32| self.open.get(*v as usize).is_some_and(|&s| s != 0);
                self.near
                    .extend(of_garment.filter(|t: &[u32; 3]| t.iter().any(open)));
            }
        }
    }

    /// Takes the pairs between two vertices under a slit of their seam out of `sewing`.
    fn unsew(&self, sewing: &mut Sewing) {
        let open = |v: u32| self.open.get(v as usize).copied().unwrap_or(0);
        let (mut at, mut kept) = (0, 0);
        for k in 0..sewing.links.len() {
            let (link, source) = (sewing.links[k], sewing.source[k]);
            let pair = k < sewing.pairs as usize;
            let cut = open(link.a);
            if pair && cut == source.saturating_add(1) && cut == open(link.b) {
                continue;
            }
            kept += u32::from(pair);
            (sewing.links[at], sewing.source[at]) = (link, source);
            at += 1;
        }
        sewing.links.truncate(at);
        sewing.source.truncate(at);
        sewing.pairs = kept;
    }

    /// Poses the two sides of every slit apart: `positions` are those of the garment, xyz.
    pub fn part(&mut self, positions: &mut [[f32; 3]]) {
        if self.cuts.is_empty() {
            return;
        }
        let at = |v: u32| {
            let p = positions.get(v as usize).copied();
            p.map_or(Vec3::ZERO, Vec3::from_array)
        };
        self.into.clear();
        for lip in &self.lips {
            let mut into = Vec3::ZERO;
            for t in self.near.iter().filter(|t| t.contains(&lip.v)) {
                into += t.iter().map(|&v| at(v) - at(lip.v)).sum::<Vec3>();
            }
            let along = (at(lip.beside[1]) - at(lip.beside[0])).normalize_or_zero();
            self.into
                .push((into - along * into.dot(along)).normalize_or_zero());
        }
        for (lip, &into) in self.lips.iter().zip(&self.into) {
            if let Some(p) = positions.get_mut(lip.v as usize) {
                *p = (Vec3::from_array(*p) + into * lip.apart_mm).to_array();
            }
        }
    }

    /// The slits of piece `i`: all of them on its traced side, those of a centre on the other.
    pub fn on_piece(&mut self, i: usize, traced: bool) -> &[OpenStretch] {
        self.stretches.clear();
        let own = self.cuts.iter().filter(|c| c.piece as usize == i);
        let here = own.filter(|c| traced || c.centre);
        self.stretches.extend(here.map(|c| c.stretch));
        &self.stretches
    }
}

/// Per vertex of the traced half of `mesh`, and the same on its image, how many times as stiff
/// as its cloth it is beside one of `slits`: a hem ([`HEM_TIMES`]), turned back as one.
pub fn stiffness_beside(mesh: &SimMesh, slits: &[OpenStretch], step_mm: f32, out: &mut Vec<f32>) {
    out.clear();
    out.resize(mesh.rest.len(), 1.0);
    for slit in slits {
        let edge = mesh.edge(slit.edge as usize);
        let line = edge.get(slit.first..=slit.last).unwrap_or(&[]);
        stiffen_beside(mesh, line, (HEM_TIMES, HEM_MM), step_mm, out);
    }
}
