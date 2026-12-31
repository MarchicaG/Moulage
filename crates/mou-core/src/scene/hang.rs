//! Whether the garment hangs from the waist (a skirt, trousers, a high-waisted skirt:
//! `docs/plans/M8-agio-vita.md`, T3) or from the bust (a bodice or a dress without straps). The
//! ease of such a garment is held back there, or it would slide down to where the body is wide
//! enough. One with straps or sleeves hangs from the shoulders and has its whole ease.
//!
//! # Read from the document alone
//!
//! The answer decides the working surface, which decides where the lines run, the cut and the
//! pieces: read from any of those it would go round in a circle. So it is read from the
//! **anchors** of the lines and of the seeds of the pieces. An anchor is a face of the base
//! topology and a place in it, the same on every size and at every ease, and it is looked at on
//! the **neutral body** of the asset, which no measurement, form or ease moves. The same document
//! gives the same answer in the engine of the UI, in those of the sizes, of the sketch and of the
//! print, without any of them being up to date.
//!
//! # The rule
//!
//! The garment hangs from the waist if a line goes all round the trunk with every piece under it:
//!
//! - every node of it is above the crotch, and its mean height is nearer to the waist than to the
//!   bust: a waist with a peak is still a waist, a top cut low at the back still a top;
//! - it goes round: from the centre front to the centre back when half a garment is drawn (the
//!   mirror, or pieces all cut twice on one half of the body), otherwise once about the axis of
//!   the trunk. More curves may make it up, joined at nodes they share. Of more such lines the
//!   lowest is the top of the garment: no piece is between them;
//! - the seed of every piece is under it. A line that goes all round is a cut, so a piece with its
//!   seed under it is under it whole. A piece on an arm is above.
//!
//! Between two nodes the line is taken straight in angle and height: the real one is on the
//! working surface. Only a seed in the few millimetres between the two could be misread. Curves
//! that cross without a shared node are not joined, and the garment then keeps its whole ease.
//!
//! It hangs from the bust if such a line is nearer to the bust than to the waist, and no node of it
//! is higher than half way from the underarm to the shoulder: with straps or a sleeve the top of
//! the garment goes over the shoulders.
//!
//! **One shoulder** is held at the bust too: a line drawn whole that is over that height where it
//! crosses one side of the body, a quarter of the way round, and under it where it crosses the
//! other. A garment tied round the neck is bare on both and keeps its ease. On the bare side
//! nothing carries the garment but its rim, and an ease lifts that rim off the body and lengthens
//! it: the whole of it sank round the one strap, by 2.4 mm for each mm of ease
//! (`tests/strapless_rest.rs`).
//!
//! With it goes how low the line is ([`Hang::hold_at`]): the ease is held down to there, or a
//! garment that starts under the waist of the body would have, at its top, a part of the ease
//! already.
//!
//! # Garments apart
//!
//! A skirt and a top that do not touch, in one document, are two garments: each hangs from its own
//! place, and each has its own body with the ease (`docs/plans/M8-agio-vita.md`, via B). Held at
//! the waist on one body for both, the ease of the skirt would be held in the top as well; with
//! its whole ease the skirt went down by 18 to 138 mm (`tests/apart_rest.rs`, before).
//!
//! Two garments are apart if a strip of the trunk without pieces is between them: a line all
//! round with pieces under it and none over it up to another line all round, which is higher
//! than the first by [`APART_MM`] at least, node by node. A line all round is a cut, so the pieces
//! under the first are under it whole and those over the second over it whole: nothing is in the
//! strip, and no line is of both. A dress with a seam at the waist has no such strip and is one
//! garment, as before.
//!
//! [`Hang::under`] lists the garments under the one on top, from the lowest: where the ease of
//! each is held, read as [`Hang::hold_at`] reads it of the one on top, from the top line of the
//! garment and with the pieces of the garments under it, and where its strip is. The garment on
//! top is read with every piece, as a document of one garment is, so it has the answer it had
//! when the garments under it had none. A piece on an arm is of the garment on top.
//!
//! The seeds are sorted by height and a strip is looked for between each two that have nodes
//! between them, [`APART_MM`] apart: the highest node of the line under the strip and the lowest
//! of the line over it are there. Lines that are higher on one side than the other, with the hem
//! of the top lower at the back than the rim of the skirt is high at the front, are not told
//! apart, and the skirt then has the ease of the garment on top, as before.
//!
//! # In a gesture
//!
//! [`Hang::update`] keeps its answer while a gesture is open: a waist dragged up to the bust does
//! not change the body under the pointer. It is read again when the gesture ends. Only another
//! document in a gesture (the garment of a sketch, shown until it is kept) is read at once.
//!
//! # A sketch
//!
//! The points of a sketch are placed on the body before there is a document to read. The garment
//! is planned on the body with the whole ease; if it turns out to hang from the waist it is
//! planned once more, with [`Hang::suppose`], on the body it will be cut on.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::Vec3A;
use mou_mesh::body::zones::FaceZone;
use mou_mesh::body::{BodyAsset, HoldAt, LandmarkKey, RefLineKey, bust_and_waist, waist_and_hips};
use mou_mesh::{FaceId, SurfacePoint};

use crate::doc::Document;
use crate::edit::Dirty;
use crate::lines::Anchor;
use crate::pieces::Copies;

/// Whether the ease of a garment that hangs from the waist is held there (D191). Off, every
/// garment has the whole ease everywhere, as before.
pub const HOLD_WAIST: bool = true;

/// The same for a garment without straps, at the bust.
pub const HOLD_BUST: bool = true;

/// And for one over one shoulder alone. Off, it has the whole ease everywhere, as before.
pub const HOLD_ONE_SHOULDER: bool = true;

/// `at` if the ease is held there at all.
pub fn held(at: Option<HoldAt>) -> Option<HoldAt> {
    at.filter(|at| match at {
        HoldAt::Waist(_) => HOLD_WAIST,
        HoldAt::Bust(_) => HOLD_BUST,
    })
}

/// A node this near to the middle of the neutral body is on it, mm.
const MIDDLE_MM: f32 = 1.0;

/// The least height of the strip without pieces between two garments, mm, from the highest node
/// of the line under it to the lowest of the line over it: between their nodes the two lines
/// then do not meet.
pub const APART_MM: f32 = 10.0;

/// A garment under another and apart from it (module docs, "Garments apart").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Under {
    /// Where its ease is held, as [`Hang::hold_at`] says it of the garment on top.
    pub hold: Option<HoldAt>,
    /// The height of the highest node of its top line on the neutral body, mm.
    pub top: f32,
    /// The height of the lowest node of the line all round over it, mm: no piece is between the
    /// two, and what is at this height or above is of the garments above.
    pub above: f32,
}

/// The seed of a piece on the trunk.
#[derive(Clone, Copy, Debug)]
struct Seed {
    place: Place,
    /// Its piece is cut twice, mirrored.
    twice: bool,
}

/// Where a point is about the trunk of the neutral body.
#[derive(Clone, Copy, Debug)]
struct Place {
    /// From the centre front, by the left of the body, in `(-π, π]`.
    angle: f32,
    height: f32,
    /// The left of the body is positive, mm.
    x: f32,
    /// On an arm, a hand or the head.
    off_trunk: bool,
}

/// The heights of the neutral body the rule needs; `None` for a body without its references.
#[derive(Clone, Copy, Debug)]
struct Levels {
    /// The depth of the axis of the trunk.
    axis_z: f32,
    crotch: f32,
    /// Half way from the waist to the bust.
    top: f32,
    /// The lowest point of the waist line and the highest of the hip line.
    waist: f32,
    hips: f32,
    /// The lowest point of the bust line.
    bust: f32,
    /// Half way from the underarm to the shoulder: over it a line goes over the shoulder.
    straps: f32,
}

impl Levels {
    fn of(asset: &BodyAsset) -> Option<Self> {
        let (topo, pos) = (&asset.topology, &asset.neutral);
        let mean = |key| {
            let ring = asset.refs.line(key)?;
            let sum: Vec3A = ring.points.iter().map(|p| p.position(topo, pos)).sum();
            #[expect(clippy::cast_precision_loss, reason = "some hundreds of points")]
            let count = ring.points.len() as f32;
            (count > 0.0).then(|| sum / count)
        };
        let (waist, bust) = (mean(RefLineKey::Waist)?, mean(RefLineKey::Bust)?);
        let crotch = asset.refs.landmark(LandmarkKey::Crotch)?;
        let height = |key| Some(asset.refs.landmark(key)?.position(topo, pos).y);
        let (under_arm, shoulder) = (
            height(LandmarkKey::UnderarmL)?,
            height(LandmarkKey::ShoulderL)?,
        );
        let (low, high) = waist_and_hips(asset, pos)?;
        Some(Self {
            axis_z: waist.z,
            crotch: crotch.position(topo, pos).y,
            top: f32::midpoint(waist.y, bust.y),
            waist: low,
            hips: high,
            bust: bust_and_waist(asset, pos)?.0,
            straps: f32::midpoint(under_arm, shoulder),
        })
    }
}

impl Levels {
    /// Where a garment with the top line `top` hangs from (module docs, "The rule").
    fn hold(&self, top: Top) -> Option<HoldAt> {
        let Top {
            mean,
            low,
            high,
            sides,
        } = top;
        let bare = sides.map(|side| side <= self.straps);
        let one_shoulder = HOLD_ONE_SHOULDER && bare[0] != bare[1];
        if mean <= self.top {
            let drop = (self.waist - low) / (self.waist - self.hips);
            Some(HoldAt::Waist(drop.max(0.0)))
        } else if high <= self.straps || one_shoulder {
            let drop = (self.bust - low) / (self.bust - self.waist);
            Some(HoldAt::Bust(drop.max(0.0)))
        } else {
            None
        }
    }
}

/// How the line must go round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Round {
    /// From the centre front to the centre back, on one half.
    Half,
    /// Once about the axis.
    Whole,
}

impl Round {
    /// The way from one angle to another.
    fn way(self, from: f32, to: f32) -> f32 {
        match self {
            Self::Half => to.abs() - from.abs(),
            Self::Whole => {
                let way = to - from;
                if way > PI {
                    way - TAU
                } else if way <= -PI {
                    way + TAU
                } else {
                    way
                }
            }
        }
    }
}

/// A node of the forest the segments make as they are taken: the one it hangs from, and the way
/// round from that one.
#[derive(Clone, Copy, Debug)]
struct Link {
    up: u32,
    way: f32,
}

const NONE: u32 = u32::MAX;

/// A segment of a line over every seed.
#[derive(Clone, Copy, Debug)]
struct Segment {
    ends: [u32; 2],
    way: f32,
    /// The height of its lower end.
    low: f32,
}

/// The heights of a line all round: the mean by the way round, the lowest and the highest.
#[derive(Clone, Copy, Debug)]
struct Top {
    mean: f32,
    low: f32,
    high: f32,
    /// Its height where it crosses the left side of the body and the right: of a line drawn on one
    /// half, its highest, on both.
    sides: [f32; 2],
}

/// Where the garment hangs from, kept from one update to the next. See the
/// [module docs](self).
pub struct Hang {
    levels: Option<Levels>,
    at: Option<HoldAt>,
    /// The document changed since the answer was read.
    behind: bool,
    /// It is another document: read even in a gesture.
    another: bool,
    /// The garments under the one of `at`, from the lowest.
    under: Vec<Under>,
    /// Those the last [`Hang::read`] found.
    found: Vec<Under>,
    nodes: Vec<Option<Place>>,
    /// The seeds of the garment being read.
    seeds: Vec<Place>,
    /// The seeds on the trunk, from the lowest.
    sorted: Vec<Seed>,
    segments: Vec<Segment>,
    /// The nodes, then the centre front and the centre back.
    links: Vec<Link>,
}

impl Hang {
    /// For the body of `asset`; no garment yet.
    pub fn new(asset: &BodyAsset) -> Self {
        Self {
            levels: Levels::of(asset),
            at: None,
            behind: true,
            another: false,
            under: Vec::new(),
            found: Vec::new(),
            nodes: Vec::new(),
            seeds: Vec::new(),
            sorted: Vec::new(),
            segments: Vec::new(),
            links: Vec::new(),
        }
    }

    /// Where the ease is held, by the last [`Hang::update`]: `None` for a garment that hangs from
    /// the shoulders, otherwise with how far under the waist, or the bust, of the body it starts, as
    /// a share of the way to the hips, or to the waist (`mou_mesh::body::WaistHold`); 0 there and
    /// above. Of more garments apart, the one on top.
    pub fn hold_at(&self) -> Option<HoldAt> {
        held(self.at)
    }

    /// The garments under the one of [`Hang::hold_at`] and apart from it, from the lowest, by the
    /// last [`Hang::update`] (module docs, "Garments apart"). Empty for one garment, and when
    /// the ease of every garment is held as that of the one on top is.
    pub fn under(&self) -> &[Under] {
        &self.under
    }

    /// Takes note of a change of the document.
    pub fn note(&mut self, dirty: Dirty) {
        self.behind |= [Dirty::LINES, Dirty::PIECES, Dirty::SYMMETRY]
            .into_iter()
            .any(|d| dirty.contains(d));
        self.another |= dirty.contains(Dirty::ALL);
    }

    /// The answer is taken to be one garment that hangs from `at`, whatever the document, until
    /// the next change of it.
    pub fn suppose(&mut self, at: HoldAt) {
        self.at = Some(at);
        self.under.clear();
        self.behind = false;
        self.another = false;
    }

    /// Reads the answer again if a change was noted; in a gesture, only once it is over. `true`
    /// if the answer is another. `asset` is that of [`Hang::new`].
    pub fn update(&mut self, asset: &BodyAsset, doc: &Document, in_gesture: bool) -> bool {
        if !self.behind || (in_gesture && !self.another) {
            return false;
        }
        self.behind = false;
        self.another = false;
        let now = self.read(asset, doc);
        let same = self.under == self.found;
        std::mem::swap(&mut self.under, &mut self.found);
        let on_top = std::mem::replace(&mut self.at, now);
        on_top != now || !same
    }

    /// Where the garment of `doc` hangs from, held there or not ([`held`]): a function of `doc` and `asset`
    /// alone. Of more garments apart, the one on top; [`Hang::update`] keeps the others. Allocates
    /// only for more nodes, lines or pieces than ever before.
    pub fn read(&mut self, asset: &BodyAsset, doc: &Document) -> Option<HoldAt> {
        self.found.clear();
        let levels = self.levels?;
        let place = |at: Anchor| place(asset, &levels, at);
        self.sorted.clear();
        let twice = |id| doc.mirrored.copies(id) == Copies::MirroredPair;
        for (&seed, &id) in doc.pieces.seeds().iter().zip(doc.pieces.ids()) {
            let (place, twice) = (place(seed)?, twice(id));
            if !place.off_trunk {
                self.sorted.push(Seed { place, twice });
            }
        }
        // A piece on an arm: the garment on top hangs from the shoulders.
        let sleeve = self.sorted.len() < doc.pieces.seeds().len();
        self.nodes.clear();
        self.nodes.extend(
            doc.lines
                .node_anchors()
                .iter()
                .map(|&at| place(at).filter(|p| !p.off_trunk && p.height > levels.crotch)),
        );
        // The garment on top, with every piece and in the order of the document, as one garment
        // alone is read.
        self.seeds.clear();
        self.seeds.extend(self.sorted.iter().map(|seed| seed.place));
        let all_twice = self.sorted.iter().all(|seed| seed.twice);
        let on_top = if sleeve {
            None
        } else {
            let top = self.top(doc, all_twice, false);
            top.and_then(|top| levels.hold(top))
        };
        self.read_under(doc, &levels);
        if self.found.iter().all(|under| under.hold == held(on_top)) {
            // One body with the ease is that of every garment.
            self.found.clear();
        }
        on_top
    }

    /// The garments under another and apart from it, into `found`.
    fn read_under(&mut self, doc: &Document, levels: &Levels) {
        // By height, then by what tells two seeds at one height apart: the order is that of the
        // document alone. In place: nothing is allocated.
        let key = |seed: &Seed| [seed.place.height, seed.place.x, seed.place.angle];
        let order = |a: &Seed, b: &Seed| {
            let (a, b) = (key(a), key(b));
            (a[0].total_cmp(&b[0]))
                .then(a[1].total_cmp(&b[1]))
                .then(a[2].total_cmp(&b[2]))
        };
        self.sorted.sort_unstable_by(order);
        for k in 1..self.sorted.len() {
            // The strip is between two seeds, and so are the highest node of the line under it
            // and the lowest node of the line over it: without two nodes that far apart there
            // is none, and no line is looked for (the seam at the waist of a dress).
            let (below, over) = (self.sorted[k - 1].place.height, self.sorted[k].place.height);
            let between = self.nodes.iter().flatten().map(|node| node.height);
            let (low, high) = between
                .filter(|&height| height > below && height < over)
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), height| {
                    (low.min(height), high.max(height))
                });
            if high - low < APART_MM {
                continue;
            }
            let take = |seeds: &mut Vec<Place>, of: &[Seed]| {
                seeds.clear();
                seeds.extend(of.iter().map(|seed| seed.place));
                of.iter().all(|seed| seed.twice)
            };
            let twice = take(&mut self.seeds, &self.sorted[..k]);
            let Some(top) = self.top(doc, twice, false) else {
                continue;
            };
            let twice = take(&mut self.seeds, &self.sorted[k..]);
            let Some(above) = self.top(doc, twice, true) else {
                continue;
            };
            if above.low - top.high >= APART_MM {
                self.found.push(Under {
                    hold: held(levels.hold(top)),
                    top: top.high,
                    above: above.low,
                });
            }
        }
    }

    /// The top line of the garment of `seeds`, whose pieces are all cut twice or not: the lowest
    /// of the lines all round over every seed. With `lowest`, the line all round under every
    /// seed whose lowest node is the highest.
    fn top(&mut self, doc: &Document, all_twice: bool, lowest: bool) -> Option<Top> {
        let first = *self.seeds.first()?;
        let one_half = self.seeds.iter().all(|p| p.x * first.x > 0.0);
        let half = doc.symmetry || (one_half && all_twice);
        let line = |hang: &mut Self, round| {
            if lowest {
                hang.take_segments(doc, round, true);
                hang.highest_line(round, f32::INFINITY)
            } else {
                hang.top_line(doc, round)
            }
        };
        let mut top = half.then(|| line(self, Round::Half)).flatten();
        if top.is_none() && !doc.symmetry {
            top = line(self, Round::Whole);
        }
        top
    }

    /// The top of the garment: the lowest of the lines that go
    /// all round over every seed.
    fn top_line(&mut self, doc: &Document, round: Round) -> Option<Top> {
        self.take_segments(doc, round, false);
        let (mut top, mut under) = (None, f32::INFINITY);
        // The highest line first, then the highest of what is lower than all of it.
        while let Some(line) = self.highest_line(round, under) {
            top = Some(line);
            under = line.low;
        }
        top
    }

    /// The segments over every seed, the highest first; with `lower`, those under every seed.
    fn take_segments(&mut self, doc: &Document, round: Round, lower: bool) {
        self.segments.clear();
        // With half a garment every segment is on the half of the pieces.
        let side = self.seeds[0].x.signum();
        for curve in doc.lines.curves() {
            for pair in curve.nodes.windows(2) {
                let ends = (doc.lines.node_index(pair[0]), doc.lines.node_index(pair[1]));
                let (Some(i), Some(j)) = ends else { continue };
                let (Some(a), Some(b)) = (self.nodes[i], self.nodes[j]) else {
                    continue;
                };
                if round == Round::Half && (a.x * side).min(b.x * side) < -MIDDLE_MM {
                    continue;
                }
                let way = round.way(a.angle, b.angle);
                let clear = |s: &Place| {
                    if lower {
                        over(*s, a, b, way, round)
                    } else {
                        under(*s, a, b, way, round)
                    }
                };
                if self.seeds.iter().all(clear) {
                    self.segments.push(Segment {
                        ends: [index(i), index(j)],
                        way,
                        low: a.height.min(b.height),
                    });
                }
            }
        }
        self.segments
            .sort_unstable_by(|s, t| t.low.total_cmp(&s.low).then(s.ends.cmp(&t.ends)));
    }

    /// The line all round whose lowest point is the highest,
    /// among the segments that reach lower than `under`.
    fn highest_line(&mut self, round: Round, under: f32) -> Option<Top> {
        let count = self.nodes.len();
        let (front, back) = (index(count), index(count + 1));
        self.links.clear();
        self.links.resize(count + 2, Link { up: NONE, way: 0.0 });
        if round == Round::Half {
            for i in 0..count {
                let on = self.nodes[i].filter(|p| p.x.abs() <= MIDDLE_MM);
                if let Some(p) = on {
                    let centre = if p.angle.abs() < 1.0 { front } else { back };
                    self.join(centre, index(i), 0.0);
                }
            }
        }
        for k in 0..self.segments.len() {
            let Segment { ends, way, low } = self.segments[k];
            if low >= under {
                continue;
            }
            let [(root, to_a), (other, to_b)] = ends.map(|i| self.root(i));
            if root != other {
                self.join(ends[0], ends[1], way);
                if round == Round::Half && self.root(front).0 == self.root(back).0 {
                    return self.heights(front, back, None);
                }
            } else if round == Round::Whole && (to_a + way - to_b).abs() > PI {
                // Back where it was, a whole turn later.
                return self.heights(ends[0], ends[1], Some(way));
            }
        }
        None
    }

    /// Hangs the tree of `j` from `i`, `way` away from it, turning it so that `j` is its root.
    fn join(&mut self, i: u32, j: u32, way: f32) {
        let (mut from, mut link) = (j, Link { up: i, way });
        loop {
            let old = std::mem::replace(&mut self.links[from as usize], link);
            if old.up == NONE {
                return;
            }
            link = Link {
                up: from,
                way: -old.way,
            };
            from = old.up;
        }
    }

    /// The root of the tree of `i`, and the way round from it to `i`.
    fn root(&self, mut i: u32) -> (u32, f32) {
        let mut way = 0.0;
        while self.links[i as usize].up != NONE {
            way += self.links[i as usize].way;
            i = self.links[i as usize].up;
        }
        (i, way)
    }

    /// The heights of the line from `i` to `j` in their
    /// tree, closed by a segment of `closing`.
    fn heights(&self, i: u32, j: u32, closing: Option<f32>) -> Option<Top> {
        let place = |i: u32| self.nodes.get(i as usize).copied().flatten();
        let (mut sum, mut round) = (0.0, 0.0);
        let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut sides = [f32::NEG_INFINITY; 2];
        let mut take = |i: u32, j: u32, way: f32| {
            for p in [i, j].into_iter().filter_map(place) {
                low = low.min(p.height);
                high = high.max(p.height);
            }
            if let (Some(a), Some(b)) = (place(i), place(j)) {
                sum += way.abs() * f32::midpoint(a.height, b.height);
                round += way.abs();
                let whole = Round::Whole;
                let across = whole.way(a.angle, b.angle);
                for (side, at) in sides.iter_mut().zip([FRAC_PI_2, -FRAC_PI_2]) {
                    // Not a number, and in no segment, for an upright one.
                    let share = whole.way(a.angle, at) / across;
                    if (0.0..=1.0).contains(&share) {
                        *side = side.max(a.height + share * (b.height - a.height));
                    }
                }
            }
        };
        let depth = |mut i: u32| {
            let mut depth = 0;
            while self.links[i as usize].up != NONE {
                i = self.links[i as usize].up;
                depth += 1;
            }
            depth
        };
        // Up from the deeper of the two until they meet.
        let (mut a, mut b) = (i, j);
        while a != b {
            let deeper = if depth(a) >= depth(b) { &mut a } else { &mut b };
            let link = self.links[*deeper as usize];
            take(*deeper, link.up, link.way);
            *deeper = link.up;
        }
        if let Some(way) = closing {
            take(i, j, way);
        }
        (round > 0.0).then(|| Top {
            mean: sum / round,
            low,
            high,
            sides: if closing.is_some() { sides } else { [high; 2] },
        })
    }
}

/// The index of a node; a document has fewer than `u32::MAX`.
fn index(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(NONE)
}

/// Whether `seed` is not over the segment from `a` to `b`: under it, or at another angle.
fn under(seed: Place, a: Place, b: Place, way: f32, round: Round) -> bool {
    let to = round.way(a.angle, seed.angle);
    // Upright: over the seed whole.
    let share = if way == 0.0 {
        if to != 0.0 {
            return true;
        }
        if a.height < b.height { 0.0 } else { 1.0 }
    } else {
        to / way
    };
    !(0.0..=1.0).contains(&share) || seed.height < a.height + share * (b.height - a.height)
}

/// Whether `seed` is not under the segment from `a` to `b`: over it, or at another angle.
fn over(seed: Place, a: Place, b: Place, way: f32, round: Round) -> bool {
    let to = round.way(a.angle, seed.angle);
    // Upright: under the seed whole.
    let share = if way == 0.0 {
        if to != 0.0 {
            return true;
        }
        if a.height > b.height { 0.0 } else { 1.0 }
    } else {
        to / way
    };
    !(0.0..=1.0).contains(&share) || seed.height > a.height + share * (b.height - a.height)
}

/// Where `at` is on the neutral body; `None` if it is not on it.
fn place(asset: &BodyAsset, levels: &Levels, at: Anchor) -> Option<Place> {
    let point = SurfacePoint::new(FaceId(at.face), [at.u, at.v])?;
    if !point.is_on(&asset.topology) {
        return None;
    }
    let p = point.position(&asset.topology, &asset.neutral);
    let zone = asset.zones.get(point.face.index()).copied();
    let away = FaceZone::HEAD.union(FaceZone::HAND).union(FaceZone::ARM);
    Some(Place {
        angle: p.x.atan2(p.z - levels.axis_z),
        height: p.y,
        x: p.x,
        off_trunk: zone.unwrap_or(FaceZone::NONE).intersects(away),
    })
}
