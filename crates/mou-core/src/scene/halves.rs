//! What a line cut off a piece: the regions of the cut that were part of the region of a piece
//! before the line was drawn or moved, and hold no piece now.
//!
//! The piece is the region its seed is in (D32), so of two halves one has it and the other had
//! nothing. [`PieceScene`] keeps the cut from before the step of the user ([`Before`], swapped with
//! the new one, or copied once at the start of a change of the body), and [`PieceScene::cut_off`] looks up
//! in it where each free region comes from. Who makes pieces of them is [`engine::halves`](crate::engine).
//!
//! # A notch is no half
//!
//! What a line cuts out of **one** other line is an opening, not a half: the wedge of a dart drawn as a
//! V, whose legs are sewn to each other only while the wedge is no piece (`mou_pattern::seams`), or a
//! lower neckline drawn from the neckline and back, or down to the centre. A half has at least two lines
//! round it besides the one that cut it off, the centres of the body not counted; or, with the mirror
//! on, it goes from one centre to the other, as what is under the waist of a dress without a side seam.

use glam::Vec3A;
use mou_mesh::cut::CutMesh;
use mou_mesh::{FaceId, SurfacePoint, Topology};

use super::pieces::PieceScene;
use crate::lines::CurveId;
use crate::pieces::PieceId;

/// A region smaller than this is the gap between two lines drawn almost along each other, not a
/// piece, mm²: 10 cm².
pub const HALF_MIN_MM2: f64 = 1000.0;
/// How much of a region was of the piece for it to be a half of it. Under it the line only moved: it
/// gave what was free beside the piece some more of it.
const OF_PIECE: f64 = 0.98;
/// A free area with less than this of the cloth of a piece is a gap beside it, not where its seed goes.
const SEED_AREA: f64 = 0.1;
/// A seed nearer to a line than this may be on the other side of it at another size, mm.
const SEED_CLEAR_MM: f32 = 20.0;
/// It is moved only where it is farther from the lines by this at least, mm.
const SEED_BETTER_MM: f32 = 2.0;

/// The cut before the last step of the user, and whose its regions were.
#[derive(Debug, Default)]
pub(super) struct Before {
    pub mesh: CutMesh,
    pub owners: Vec<Option<PieceId>>,
    /// There was a cut, with the middle line cutting or not as now.
    pub centre: Option<bool>,
    /// The user began to move the lines: the last cut is put aside before the next one.
    pub wanted: bool,
    /// Copied, not swapped: the body changes under the same lines, and the frames after the first find the
    /// buffers of the cut as large as they were.
    pub copied: bool,
    /// It was, and the next cuts leave it there.
    pub held: bool,
}

/// A region cut off a piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutOff {
    pub of: PieceId,
    pub region: u32,
    /// A point well inside it.
    pub seed: SurfacePoint,
}

impl PieceScene {
    /// The user moves the lines, or, with `body`, changes the body under them: what they cut off, and the
    /// seeds they went over, are looked up in the cut as it is now, until [`PieceScene::settle_halves`].
    pub(crate) fn watch_halves(&mut self, body: bool) {
        (self.before.wanted, self.before.copied) = (true, body);
    }

    /// The step of the user is over.
    pub(crate) fn settle_halves(&mut self) {
        (self.before.wanted, self.before.held) = (false, false);
    }

    /// The regions without a piece that were of a piece before the step of the user, by region. On
    /// the current cut: nothing without one.
    pub(crate) fn cut_off(&self, body: &Topology) -> Vec<CutOff> {
        let before = &self.before;
        let Some(mesh) = self.mesh() else {
            return Vec::new();
        };
        if !before.held || before.centre != Some(self.cuts_centre()) {
            return Vec::new();
        }
        let owned = |region: u32| *before.owners.get(region as usize)?;
        (0..mesh.region_count)
            .filter(|&r| self.free_region(r).is_some_and(|mm2| mm2 >= HALF_MIN_MM2))
            .filter_map(|region| {
                let faces = mesh.region_faces(region);
                // The middle of a face on the line may fall on the other side of it: not the first
                // piece found, the one most of the region was of.
                let mut of: Vec<(PieceId, f64)> = Vec::new();
                let mut all = 0.0;
                for &face in faces {
                    let mm2 = self.face_area(face);
                    all += mm2;
                    let was = middle_of(mesh, body, face).and_then(|p| before.mesh.region_at(p));
                    let Some(piece) = was.and_then(owned) else {
                        continue;
                    };
                    match of.iter_mut().find(|(id, _)| *id == piece) {
                        Some((_, own)) => *own += mm2,
                        None => of.push((piece, mm2)),
                    }
                }
                let most = of.into_iter().max_by(|a, b| a.1.total_cmp(&b.1));
                let (of, _) = most.filter(|&(_, own)| own >= OF_PIECE * all)?;
                if self.region(of).is_none_or(|of| self.is_notch(region, of)) {
                    return None;
                }
                let seed = middle_of(mesh, body, self.deepest(region)?)?;
                Some(CutOff { of, region, seed })
            })
            .collect()
    }

    /// Where the seed of piece `id` goes, if it is too near to a line at `seed`: a line and a place of
    /// the skin do not move alike from a size to another, and a seed left on the other side of the line
    /// is a second one of the piece there ([`PieceStatus::Twin`](crate::PieceStatus)), its own area
    /// without a piece. `None` where it is well, or no place is better.
    pub(crate) fn clear_seed(
        &self,
        (body, pos): (&Topology, &[Vec3A]),
        region: u32,
        seed: SurfacePoint,
    ) -> Option<SurfacePoint> {
        let mesh = self.mesh()?;
        let near = self.off_lines(region, seed.position(body, pos))?;
        if near >= SEED_CLEAR_MM {
            return None;
        }
        let deep = self.deepest(region)?;
        let there = mesh.topo.triangles().get(deep.index())?;
        let [a, b, c] = there.map(|v| self.cut_position(v));
        let far = self.off_lines(region, (a? + b? + c?) / 3.0)?;
        let better = far > near + SEED_BETTER_MM;
        better.then(|| middle_of(mesh, body, deep)).flatten()
    }

    /// The seeds a line went over when the body changed, and where they go: a piece that shares its area with
    /// another now, while most of a free area was its own in the cut before. Its area is that one, or the
    /// garment has a hole there; a sliver of a large piece is none. An area that was of no piece, as that of a piece taken away, is given to none.
    pub(crate) fn seeds_passed(&self, body: &Topology) -> Vec<(PieceId, SurfacePoint)> {
        let before = &self.before;
        let Some(mesh) = self.mesh() else {
            return Vec::new();
        };
        if !before.held || before.centre != Some(self.cuts_centre()) || !self.has_twins() {
            return Vec::new();
        }
        let owned = |region: u32| *before.owners.get(region as usize)?;
        let mut out: Vec<(PieceId, SurfacePoint)> = Vec::new();
        // Of each piece, how much of its cloth there is on this body, wherever it went.
        let mut cloth: Vec<(PieceId, f64)> = Vec::new();
        for face in (0..mesh.region_count).flat_map(|r| mesh.region_faces(r)) {
            let was = middle_of(mesh, body, *face).and_then(|p| before.mesh.region_at(p));
            let Some(piece) = was.and_then(owned) else {
                continue;
            };
            let mm2 = self.face_area(*face);
            match cloth.iter_mut().find(|(id, _)| *id == piece) {
                Some((_, all)) => *all += mm2,
                None => cloth.push((piece, mm2)),
            }
        }
        let sliver = |id: PieceId, own: f64| {
            let mut all = cloth.iter();
            all.any(|&(of, all)| of == id && own < SEED_AREA * all)
        };
        for region in (0..mesh.region_count).filter(|&r| self.free_region(r).is_some()) {
            let mut of: Vec<(PieceId, f64)> = Vec::new();
            let mut all = 0.0;
            for &face in mesh.region_faces(region) {
                let mm2 = self.face_area(face);
                all += mm2;
                let was = middle_of(mesh, body, face).and_then(|p| before.mesh.region_at(p));
                let Some(piece) = was.and_then(owned) else {
                    continue;
                };
                match of.iter_mut().find(|(id, _)| *id == piece) {
                    Some((_, own)) => *own += mm2,
                    None => of.push((piece, mm2)),
                }
            }
            let most = of.into_iter().max_by(|a, b| a.1.total_cmp(&b.1));
            let most = most
                .filter(|&(id, own)| own > 0.5 * all && self.shares_area(id) && !sliver(id, own));
            let Some((id, _)) = most.filter(|(id, _)| out.iter().all(|o| o.0 != *id)) else {
                continue;
            };
            let deep = self.deepest(region);
            if let Some(seed) = deep.and_then(|face| middle_of(mesh, body, face)) {
                out.push((id, seed));
            }
        }
        out
    }

    /// How far `at` is from the lines round `region`, mm; the centres of the body are none of them,
    /// and stay where they are at every size.
    fn off_lines(&self, region: u32, at: Vec3A) -> Option<f32> {
        let mesh = self.mesh()?;
        let round = mesh.arcs.iter().filter(|arc| {
            !arc.ignored && arc.sides.contains(&region) && !CurveId(arc.curve).is_centre()
        });
        let edges = round.flat_map(|arc| arc.edges.clone());
        let near = edges.filter_map(|e| {
            let from = mesh.topo.origin(*mesh.arc_halfedges.get(e as usize)?);
            Some(self.cut_position(from.0)?.distance(at))
        });
        Some(near.fold(f32::INFINITY, f32::min))
    }

    /// Whether `region` is cut out of one line of the piece whose area is `piece`: see the [module docs](self).
    fn is_notch(&self, region: u32, piece: u32) -> bool {
        if [CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK]
            .iter()
            .all(|&centre| self.region_borders(region, centre))
        {
            return false;
        }
        let Some(mesh) = self.last_cut() else {
            return true;
        };
        let round = mesh.arcs.iter().filter(|arc| {
            let [a, b] = arc.sides;
            !arc.ignored
                && (a == region) != (b == region)
                && a != piece
                && b != piece
                && !CurveId(arc.curve).is_centre()
        });
        let mut lines = round.map(|arc| arc.curve);
        let first = lines.next();
        !lines.any(|line| Some(line) != first)
    }

    /// Whether line or centre `curve` borders `region` on the current cut.
    pub(crate) fn region_borders(&self, region: u32, curve: CurveId) -> bool {
        self.last_cut().is_some_and(|mesh| {
            (0..).zip(&mesh.arcs).any(|(a, arc)| {
                let own = arc.curve == curve.0;
                !arc.ignored
                    && arc.sides.contains(&region)
                    && (own || mesh.arc_sharers(a).iter().any(|s| s.curve == curve.0))
            })
        })
    }

    fn face_area(&self, face: FaceId) -> f64 {
        let corners = self
            .last_cut()
            .and_then(|mesh| mesh.topo.triangles().get(face.index()));
        let [a, b, c] = corners.map_or([Vec3A::ZERO; 3], |tri| {
            tri.map(|v| self.cut_position(v).unwrap_or(Vec3A::ZERO))
        });
        0.5 * f64::from((b - a).cross(c - a).length())
    }

    /// The face of `region` the most faces away from its border, the largest of those alike.
    fn deepest(&self, region: u32) -> Option<FaceId> {
        let mesh = self.mesh()?;
        let faces = mesh.region_faces(region);
        let topo = &mesh.topo;
        // Of a corner of a face, the face of the region across its edge.
        let across = |face: FaceId, corner: u8| {
            let h = topo.halfedge(face, corner);
            let next = topo.face_of(topo.twin(h)?);
            let same = mesh.region.get(next.index()) == Some(&region);
            (same && !mesh.is_cut(h)).then_some(next)
        };
        let at = |face: FaceId| faces.binary_search(&face).ok();
        let mut seen: Vec<bool> = faces
            .iter()
            .map(|&f| (0..3).any(|c| across(f, c).is_none()))
            .collect();
        let mut ring: Vec<FaceId> = (faces.iter().zip(&seen))
            .filter_map(|(&f, &seen)| seen.then_some(f))
            .collect();
        let mut last = Vec::new();
        while !ring.is_empty() {
            let mut next = Vec::new();
            for &face in &ring {
                for to in (0..3).filter_map(|c| across(face, c)) {
                    if let Some(i) = at(to).filter(|&i| !seen[i]) {
                        seen[i] = true;
                        next.push(to);
                    }
                }
            }
            last = std::mem::replace(&mut ring, next);
        }
        let area = |f: &FaceId| self.face_area(*f);
        last.into_iter().max_by(|a, b| area(a).total_cmp(&area(b)))
    }
}

/// The middle of `face` of `mesh`, on the body it was cut from.
fn middle_of(mesh: &CutMesh, body: &Topology, face: FaceId) -> Option<SurfacePoint> {
    let parent = *mesh.parent.get(face.index())?;
    let mut uv = [0.0; 2];
    for v in mesh.topo.triangles().get(face.index())? {
        let corner = mesh.origin.get(*v as usize)?.on_face(body, parent)?;
        for (sum, x) in uv.iter_mut().zip(corner.uv) {
            *sum += x / 3.0;
        }
    }
    SurfacePoint::new(parent, uv)
}
