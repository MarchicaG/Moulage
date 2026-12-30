//! Lengthened hems (D37).
//!
//! A garment traced on the body ends where the body lets a line be drawn:
//! a skirt at the crotch. [`drop_hem`] takes the outline of a piece and
//! moves the free edges that run along one line (the hem) down the grain by
//! a number of millimetres; the edges that arrive at the hem (side, centre
//! front, centre back, the lips of a dart) are continued straight to the
//! new hem.
//!
//! The piece stays what [`outline`](crate::outline::outline) wrote: the
//! same edges with the same indices (one for each rim arc), a closed
//! polyline in the same frame, the same guarantees
//! ([`PatternPiece::contact`]). Nothing is added to the list of edges: a
//! prolongation is one more point at the end of the edge it continues, and
//! is counted in its length. So what comes after in the chain (seams,
//! cutting line, notches, sheets) reads the lengthened piece as it reads
//! any other.
//!
//! # Which edges are a hem
//!
//! An edge is **free** if nothing is sewn to it: across it there is no
//! piece ([`free_edges`]; the outline alone does not know, because the
//! region across may or may not have been made a piece). A free edge is a
//! **hem** ([`hem_edges`]) if the piece is above it: the outward normal of
//! its chord is within 60° of the grain towards the feet
//! ([`HEM_FACING_MIN`]). A waist, a neckline, an armhole are free and are
//! not hems; the lower edge of a skirt or of a bodice is, also where it
//! slants or curves. [`drop_hem`] moves the hems that run along the line
//! it is given, and nothing else.
//!
//! "Down" is `+y` of the frame of the piece: the outline has the grain
//! upright and the top of the body towards the top of the table.
//!
//! # The rule
//!
//! The hems of a piece along the line form **runs**: hems that follow each
//! other on the outline, with nothing between them but the lips of darts
//! (a dart that opens on the hem divides it into two edges). For each run:
//!
//! - The edge before the run and the edge after it are its **neighbours**.
//!   Each is continued past its end by a straight segment of exactly `mm`,
//!   in the direction it arrives with: that of its last
//!   [`HEM_TANGENT_SPAN_MM`], which the simplification of the outline and
//!   the flattening of a corner do not disturb as they do the last segment.
//!   A side that slants goes on slanting. A neighbour that arrives at more
//!   than 60° from the grain ([`HEM_FLARE_MAX_COS`]: a hem that turns into
//!   a slit, a free edge that runs on almost level) is continued straight
//!   down the grain instead.
//! - Every point of the hem moves along a direction that **turns evenly**,
//!   with the length of the hem, from the direction of the first neighbour
//!   to that of the second: the angle to the grain is interpolated linearly
//!   in arc length. Directions that turn one way never cross, so the new
//!   hem has its points in the order of the old one. The two ends of the
//!   hem, where the neighbours arrive, move by `mm`: they are the ends of
//!   the prolongations.
//! - Every other point moves as far as the **level** of the new hem: the
//!   place along its direction that is `mm` from the old hem, measured to
//!   the nearest point of it ([`HEM_LEVEL_TOL_MM`]). The new hem is
//!   parallel to the old one: a skirt lengthened by 500 is 500 longer all
//!   along, measured across the hem as a tape measures it. Between two
//!   upright neighbours and a hem square to them that is the translation
//!   down the grain that D37 asks for, to the bit; between two that flare
//!   it is the arc of a longer cone.
//! - **The new hem has the points it needs** (M3-T30f). Between two of its
//!   points the hem is a chord, and the level is not: about a corner of
//!   the old hem that turns away from it the level is an arc, `mm` in
//!   radius, and the points of a flattened hem are few. Where a chord is
//!   further than [`HEM_CHORD_TOL_MM`] from the level, the point half way
//!   along that segment of the old hem is taken to the level as every
//!   other, along the direction of its place, and the two halves are asked
//!   again, down to chords of [`HEM_STEP_MIN_MM`]. A hem that goes down as
//!   it is (the translation above) is level along its chords and gets no
//!   point: it is what it was before, bit for bit.
//! - **The hollows of the level are closed** (M3 review D, M1). Where the
//!   old hem is hollow towards the new one the level turns in less room
//!   than the hem did, and where the hollow turns in less room than `mm`
//!   the level comes to a point: a hollow of 3° between two points gave a
//!   hem that turned by 16° at one. The new hem is the level closed by a
//!   disc of [`HEM_ROUND_RADIUS_MM`] (of `mm`, for a shorter drop): it is
//!   the level wherever a disc of that radius can touch it from beyond,
//!   and the arc of the disc across each hollow it cannot enter. The hem
//!   is then **beyond** the level there, by [`HEM_ROUND_MM`] at the most
//!   ([`HEM_ROUND_SHARE`] of a short drop): a point of the level too sharp
//!   for that is closed by a smaller disc, down to
//!   [`HEM_ROUND_RADIUS_MIN_MM`], and one sharper still stays. Two hollows
//!   side by side that one disc bridges are closed by the two arcs and the
//!   line that touches both. A hollow that turns by less than
//!   [`HEM_ROUND_TURN`], one beside an end or in a blend, and one beside a
//!   point that did not reach the level stay as they are. A point the
//!   rounding adds within [`HEM_JOIN_MIN_MM`] of the one before or after
//!   it is left out.
//! - **A fold is no end** (M3 review, M1; [`drop_hem_folded`]). A piece cut
//!   on the fold goes on beyond the fold, turned over, and so does its
//!   hem. Where a run of hems ends on a fold the level is that of the old
//!   hem and of the old hem turned over the fold; the end goes along the
//!   fold as far as that level (by `mm` where the old hem is square to the
//!   fold or leans away, by more where it leans over), is short of
//!   nothing and has no blend; and a hollow across the fold is closed as
//!   any other, by the half of its arc that is on the piece, whose middle
//!   is on the fold. By symmetry the hem leaves the fold square: opened,
//!   the piece has no point there. Across a fold the level of a long drop
//!   comes to a point of up to 20°, so the disc is larger there
//!   ([`HEM_FOLD_RADIUS_MM`]) and the hem may be further beyond the level
//!   ([`HEM_FOLD_ROUND_MM`]): that is what keeps it within 2° of square
//!   over its first centimetre.
//! - **The seams win** (plan M3-d). A neighbour that is not square to the
//!   hem gives an end that is not on the level. Where it leans away from
//!   the piece the end is `mm` from the corner of the old hem, which is
//!   its nearest point: the new hem turns about the corner, level all the
//!   way. Where it leans over the piece the end is short of the level, by
//!   `mm × (1 − cos)` of the angle it is out of square by on a straight
//!   hem: the new hem comes up to the end over the first
//!   [`HEM_BLEND_MM`] of the old one (over [`HEM_BLEND_RUN`] times what
//!   the end is short, if that is longer), along a cubic that is level at
//!   both its ends. It is the only stretch where the hem is not at `mm`.
//!   A point whose direction runs along the hem more than away from it
//!   stops at [`HEM_REACH_MAX`] times `mm`.
//! - At a dart that opens on the hem the two ends of the mouth move by the
//!   same vector, `mm` long, and each lip is continued to its own: two
//!   parallel segments of `mm`. The dart keeps its width down to the new
//!   hem and its lips stay as long as each other. A mouth that is welded
//!   shut stays welded. The ends of a mouth are ends like those of the
//!   hem: the hem comes to them as it comes to a neighbour.
//!
//! **Every prolongation is `mm` long, whatever its direction** (but that of
//! a fold, which nothing is sewn to). The two
//! pieces on either side of a seam each continue it with the slant their
//! own outline has there, and both by `mm`: the seam is longer by exactly
//! `mm` on both sides and the difference between its sides does not
//! change. Sewn, the two hems meet at the same height.
//!
//! Sides that come together, continued as they are, make a hem narrower than
//! the one traced. Over a body that grows below the line (a bodice let down
//! over the hips) [`drop_hem_open`] continues them further apart.
//!
//! The grain line and the label stay where they were: the lengthened piece
//! contains the old one. [`PatternPiece::bbox`] is the box of the new
//! outline; a flare takes it to negative `x`, so its first corner is no
//! longer the origin (as for a cutting line).
//!
//! A point added to a hem has a rim vertex between those of the two points
//! of the old hem it is between ([`PatternPiece::rim_at`] still only
//! grows), and never that of an end of the edge: a hem does not read as
//! prolonged ([`prolonged_mm`]). A segment that is a single step of the
//! rim at an end of its edge has no such vertex and gets no point.
//!
//! # How a prolongation is told
//!
//! The point added at the end of an edge has the rim vertex of the end it
//! continues: in [`PatternPiece::rim_at`] the two are equal, where the
//! points of an outline otherwise only grow. [`prolonged_mm`] reads that.
//! The seams use it to keep the notches where they were on the body: they
//! count their 100 mm from the old start of the seam, in both directions.
//!
//! # Outcomes
//!
//! [`drop_hem`] never panics, and either lengthens the piece or leaves it
//! as it was, bit for bit. No drop (zero, negative, not a number, below
//! [`HEM_DROP_MIN_MM`]) and no hem along the line are both `Ok` with
//! nothing done ([`HemDrop::is_none`]). Sides that lean towards each other
//! meet before a hem that is asked too far down: the result is checked
//! exactly ([`mou_math::orient2d`]) with the rules of the outline, and one
//! that would touch or cross itself is [`HemError::Crossing`], never a
//! wrong outline.
//!
//! # Cost
//!
//! Linear in the outline, plus the level, a few distances from the old
//! hem for each point of the new one and seven for each of its chords
//! (the points of the old hem, some tens, times those of the new, some
//! tens for each 100 mm that turns), two more for each point and some
//! hundreds for each hollow that is closed, plus the check, `n log n` (a sweep
//! along x). Nothing is
//! allocated once the workspace and the piece have grown to the size of
//! the outline.

use glam::{DVec2, DVec3};
use mou_math::orient2d;

use crate::outline::{Contact, PatternPiece};
use crate::piece::RimKind;

/// The longest drop, mm: a longer one counts as this. What the document
/// allows (M2-T24).
pub const HEM_DROP_MAX_MM: f64 = 1500.0;

/// A drop shorter than this, mm, is none: the piece is not touched.
pub const HEM_DROP_MIN_MM: f64 = 0.01;

/// The direction an edge arrives at the hem with is that of its last
/// stretch of this length, mm (of all of it, if it is shorter).
pub const HEM_TANGENT_SPAN_MM: f64 = 30.0;

/// Cosine of the widest angle to the grain at which an edge is continued
/// in its own direction: 60°. Beyond it, straight down the grain.
pub const HEM_FLARE_MAX_COS: f64 = 0.5;

/// A free edge is a hem if the outward normal of its chord has at least
/// this much of the grain towards the feet: within 60° of straight down.
pub const HEM_FACING_MIN: f64 = 0.5;

/// The new hem is brought to its level, `mm` from the old one, to this,
/// mm: a nanometre.
pub const HEM_LEVEL_TOL_MM: f64 = 1e-6;

/// Where an edge that arrives at the hem is not square to it, its end is
/// short of the level, and the hem comes up to it over this much of its
/// length from that end, mm.
pub const HEM_BLEND_MM: f64 = 30.0;

/// ... or over this many times what the end is short of the level, if that
/// is longer: the hem never climbs to an end steeper than one in four.
pub const HEM_BLEND_RUN: f64 = 4.0;

/// A point of the hem goes at most this many times the drop along its
/// direction to reach the level: what a direction 60° out of square with
/// the hem needs.
pub const HEM_REACH_MAX: f64 = 2.0;

/// Between two of its points the new hem is a chord, and the level is not:
/// it is an arc about every corner of the old hem that turns away from it,
/// and it has a corner of its own where two stretches of the old hem face
/// each other. A chord that is further than this from the level, mm, gets
/// a point more. About a corner, `mm` away, that is a point every
/// `√(8 × mm × this)` mm, and a turn of `√(8 × this / mm)` between two
/// chords: 9 mm and 1° for a drop of 500.
pub const HEM_CHORD_TOL_MM: f64 = 0.02;

/// A chord of the new hem shorter than this, mm, gets no point more,
/// whatever its level: the points close in on a corner of the level and
/// stop here. No shorter than the segments the outline itself is made of.
pub const HEM_STEP_MIN_MM: f64 = 2.0;

/// Where the old hem is hollow towards the new one the level turns in less
/// room than the hem did, and where the hollow turns in less room than
/// `mm` the level comes to a point. The new hem is the level with its
/// hollows closed by a disc of this radius, mm: it turns in no less room
/// than this, and is the level wherever the level does. For a drop shorter
/// than this the radius is the drop.
pub const HEM_ROUND_RADIUS_MM: f64 = 100.0;

/// The new hem is no further beyond the level than this, mm, where it
/// rounds a hollow: a point the level comes to that is sharper than the
/// disc of [`HEM_ROUND_RADIUS_MM`] can close within this (16°) is closed
/// by a smaller one.
pub const HEM_ROUND_MM: f64 = 1.0;

/// ... nor than this share of the drop, for a drop of less than 100 mm.
pub const HEM_ROUND_SHARE: f64 = 0.01;

/// The arc that closes a hollow of the level has a point for each turn of
/// this, radians: 2°.
pub const HEM_ROUND_TURN: f64 = 0.034_906_585_039_886_59;

/// A point of the new hem that is short of the level by no more than
/// this, mm, where the hem comes up to an end, is rounded as one of the
/// level.
const HEM_ROUND_NEAR_MM: f64 = 0.1;

/// A point of the level is in a hollow if the disc that touches the level
/// there comes nearer to the old hem than its centre should be by more
/// than this, mm.
const HEM_ROUND_TOL_MM: f64 = 1e-3;

/// The discs at the two ends of a hollow are one disc if their centres
/// are no further apart than this, mm.
const HEM_ROUND_ONE_MM: f64 = 0.05;

/// The two ends of a hollow are found to one part in two to this of the
/// step of the hem they are in.
const HEM_ROUND_HALVINGS: u32 = 10;

/// No hollow is closed by a disc smaller than this, mm: one that takes a
/// smaller disc to stay within [`HEM_ROUND_MM`] (it turns by more than
/// 50°) is a corner of the pattern and stays, and so do the hollows of a
/// drop shorter than this.
pub const HEM_ROUND_RADIUS_MIN_MM: f64 = 10.0;

/// A hollow across a fold is closed by a disc of this radius, mm (of the
/// drop, for a shorter one): the hem, which the arc takes square to the
/// fold, is then within 2° of square over its first 10 mm too.
pub const HEM_FOLD_RADIUS_MM: f64 = 200.0;

/// ... and the hem may be this far beyond the level there, mm, or this
/// share of a drop of less than 100 mm: across a fold the level of a long
/// drop comes to a point of up to 20°, which no disc within
/// [`HEM_ROUND_MM`] takes away over the first centimetre.
pub const HEM_FOLD_ROUND_MM: f64 = 3.0;
pub const HEM_FOLD_ROUND_SHARE: f64 = 0.03;

/// A point added by the rounding that is nearer than this to the point
/// before it or to the one after, mm, is left out: an end of a hollow
/// beside a point the hem had already (M3 review, m1).
pub const HEM_JOIN_MIN_MM: f64 = 0.05;

/// The arc that closes a hollow is held to [`HEM_ROUND_MM`] less this
/// share of it: how far beyond the level it is, at the most, is looked
/// for along it, and found to some thousandths of a millimetre.
const HEM_ROUND_MARGIN: f64 = 0.02;

/// The disc that closes a hollow is tried smaller at most this many times.
const HEM_ROUND_TRIES: u32 = 6;

/// A segment of the old hem is halved at most this many times.
const HEM_HALVINGS: u32 = 10;

/// Where a chord of the new hem is asked its level: at these shares of it.
/// Close to its ends too: a corner of the level just inside an end takes
/// the chord out there and nowhere else.
const HEM_PROBES: [f64; 7] = [0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875];

/// Steps of the search of the level, at most: it takes five to eight.
const HEM_LEVEL_STEPS: u32 = 64;

/// "No value" in the `u32` tables.
const NONE: u32 = u32::MAX;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// What [`drop_hem`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HemDrop {
    /// Edges moved down: the hems along the line.
    pub hems: u32,
    /// Ends of edges continued to the new hem, the lips of the darts
    /// included.
    pub prolonged: u32,
    /// Darts that open on the hem and were taken down with it, both lips
    /// by the same length.
    pub darts: u32,
    /// Lips of darts continued alone, because the hem is on one side of
    /// the dart only: that dart no longer sews, and its seam says by how
    /// much.
    pub lone_lips: u32,
}

impl HemDrop {
    /// Whether nothing was done: the piece is as it was.
    pub fn is_none(&self) -> bool {
        self.hems == 0
    }
}

/// Why a piece was not lengthened. The piece is as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HemError {
    /// There is not one flag for each edge.
    #[error("{free} flags for {edges} edges")]
    Edges {
        /// Edges of the piece.
        edges: u32,
        /// Flags given.
        free: u32,
    },
    /// The outline is not what [`outline`](crate::outline::outline)
    /// writes: a point is not finite, the edges do not cover the points,
    /// or every edge is a hem or the lip of a dart.
    #[error("the outline of the piece is malformed")]
    Malformed,
    /// The lengthened outline would touch or cross itself: the edges that
    /// arrive at the hem lean towards each other and meet before it, or
    /// the hem folds over. A shorter drop may do.
    #[error("the lengthened outline would cross itself")]
    Crossing,
}

/// Buffers of [`drop_hem`], reused from one piece to the next.
#[derive(Debug, Default)]
pub struct HemWorkspace {
    /// Per edge: what it is for the drop.
    role: Vec<Role>,
    /// The runs of hems.
    runs: Vec<Run>,
    /// Per point of the ring: the run that moves it, or `NONE`.
    run_of: Vec<u32>,
    /// Per point of the ring: where it is along the hems of its run, mm.
    along: Vec<f64>,
    /// Per point of the ring: where it goes.
    moved: Vec<DVec2>,
    /// The points added to the new hem, segment by segment of the old one.
    extra: Vec<DVec2>,
    /// Per point added: the share of its segment of the old hem it is at.
    extra_share: Vec<f64>,
    /// Per point of the ring: the points added after it, as a range of
    /// `extra`.
    extra_of: Vec<[u32; 2]>,
    /// The points of the stretch of hems being rounded, and as rounded.
    nodes: Vec<Node>,
    rounded: Vec<Node>,
    /// Per edge: on the fold of the fabric.
    on_fold: Vec<bool>,
    /// Per point of the ring: the new index of the copy that stays, and of
    /// the copy that moves; `NONE` if there is none.
    at: Vec<[u32; 2]>,
    /// The new outline.
    points: Vec<DVec2>,
    rim_at: Vec<u32>,
    /// Per edge: its first point in the new outline, one more at the end.
    first: Vec<u32>,
    /// Per edge: its new length.
    len: Vec<f64>,
    welds: Vec<[u32; 2]>,
    /// Per point of the new ring: the point it is welded to, or `NONE`.
    partner: Vec<u32>,
    /// Segments by increasing smallest x.
    order: Vec<u32>,
}

impl HemWorkspace {
    /// An empty workspace.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many points the last [`drop_hem`] that lengthened a piece added
    /// to its hem between point `q` of the outline it was given and the
    /// next: who follows a point of the old hem into the new one counts
    /// them. Zero for a point that is not there.
    pub fn added_after(&self, q: usize) -> usize {
        self.extra_of
            .get(q)
            .map_or(0, |&[begin, end]| (end - begin) as usize)
    }
}

/// What an edge is for a drop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Stays where it is; continued if it arrives at a hem.
    Other,
    /// Moves down.
    Hem,
    /// A lip of a dart between two hems of one run.
    Gap,
}

/// What the body asks of a hem that is lengthened over it: see
/// [`drop_hem_open`].
#[derive(Clone, Copy, Debug)]
pub struct Cover<'a> {
    /// How much longer the hem must be for each mm it goes down, as a share
    /// of its length: at `d` mm under the old hem the piece is at least
    /// `1 + rate × d` times as wide as at the old hem. Below 0 it may be
    /// narrower; not a finite number asks nothing.
    pub rate: f64,
    /// Per edge: it may be continued in another direction than its own. Not
    /// so a fold, a centre or the leg of a dart. Missing flags count as
    /// `false`.
    pub moves: &'a [bool],
}

/// A stretch of hems being brought to its level: what places a point of it.
#[derive(Clone, Copy)]
struct Stretch<'a> {
    piece: &'a PatternPiece,
    run: u32,
    mm: f64,
    /// Where its two ends are along the hems of the run, mm.
    ends: [f64; 2],
    /// What its two ends are short of the level, mm.
    lack: [f64; 2],
    /// Over how much of the hem each end is come up to, mm.
    blend: [f64; 2],
    /// The fold each end is on, if it is on one.
    fold: [Option<Mirror>; 2],
}

/// The line of a fold: what is on one side of it is, turned over, on the
/// other.
#[derive(Debug, Clone, Copy)]
struct Mirror {
    /// A point of the line and its direction, a unit vector.
    on: DVec2,
    along: DVec2,
}

impl Mirror {
    /// The line through `on` and `other`. `None` if they are one point.
    fn through(on: DVec2, other: DVec2) -> Option<Self> {
        let along = (other - on).normalize_or_zero();
        (along != DVec2::ZERO && along.is_finite()).then_some(Self { on, along })
    }

    /// The point of the line nearest to `p`.
    fn onto(&self, p: DVec2) -> DVec2 {
        self.on + self.along * (p - self.on).dot(self.along)
    }

    /// `p` turned over the line.
    fn reflect(&self, p: DVec2) -> DVec2 {
        2.0 * self.onto(p) - p
    }
}

impl Stretch<'_> {
    /// The level at `along` mm of the hems of the run: `mm`, less what the
    /// ends are short of it where the hem comes up to them.
    fn level(&self, along: f64) -> f64 {
        let from = [along - self.ends[0], self.ends[1] - along];
        let lacks = (self.lack[0] * fade(from[0] / self.blend[0]))
            .max(self.lack[1] * fade(from[1] / self.blend[1]));
        self.mm - lacks
    }
}

/// A point of the new hem of a stretch.
#[derive(Debug, Clone, Copy)]
struct Node {
    at: DVec2,
    /// The edge and the segment of the old hem it comes from (the index of
    /// the first point of the segment in the outline), and the share of
    /// the segment it is at: zero for the point the old hem had there.
    edge: u32,
    seg: u32,
    share: f64,
}

impl Node {
    /// Whether it is a point the old hem had.
    #[allow(clippy::float_cmp)]
    fn is_old(&self) -> bool {
        self.share == 0.0
    }
}

/// The steps of the arc that turns by `sweep` across the hollow of
/// `nodes`: one for each [`HEM_ROUND_TURN`], and a place for each point of
/// the old hem in the hollow.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn arc_steps(sweep: f64, nodes: &[Node]) -> usize {
    let olds = nodes.iter().filter(|node| node.is_old()).count();
    // Between 1 and some hundreds: the cast is exact.
    ((sweep.abs() / HEM_ROUND_TURN).ceil() as usize).max(olds + 1)
}

/// The turn of step `step` of `steps` of an arc that turns by `sweep`.
#[allow(clippy::cast_precision_loss)]
fn arc_turn(sweep: f64, step: usize, steps: usize) -> f64 {
    sweep * step as f64 / steps as f64
}

/// What a point of the new hem is for the rounding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lie {
    /// On the level, which turns there in more room than the disc.
    Level,
    /// On the level, in a hollow the disc does not enter.
    Hollow,
    /// Not on the level (an end, a blend, a point that did not reach it):
    /// it stays where it is, and so does a hollow beside it.
    Held,
}

/// An end of a hollow: the last point of the level the disc touches.
#[derive(Debug, Clone, Copy)]
struct Brink {
    share: f64,
    at: DVec2,
    /// The centre of the disc that touches the level there.
    centre: DVec2,
}

/// A segment of the old hem, and where a point of it is along the run.
#[derive(Clone, Copy)]
struct Span {
    from: DVec2,
    to: DVec2,
    /// Where `from` is along the hems of the run, mm, and the length of
    /// the segment.
    along: f64,
    len: f64,
}

/// What closes a hollow: the arc of the disc that touches the level at
/// its two ends, or, where the discs at the two ends are not one (the
/// level touches the line between them: two hollows side by side), the
/// arc of the first, the line that touches both, and the arc of the
/// second: the edge of the two discs and of every disc between them.
#[derive(Debug, Clone, Copy)]
struct Bridge {
    first: Brink,
    last: Brink,
    /// The turn from the first end to the last, radians.
    sweep: f64,
    /// The turn from the first end at which the first disc is left for the
    /// second.
    split: f64,
}

impl Bridge {
    /// The bridge between two ends. `None` if the line that touches both
    /// discs is not between the ends.
    fn new(first: Brink, last: Brink) -> Option<Self> {
        let (from, to) = (first.at - first.centre, last.at - last.centre);
        let sweep = from.perp_dot(to).atan2(from.dot(to));
        let across = last.centre - first.centre;
        let split = if across.length() <= HEM_ROUND_ONE_MM {
            0.5 * sweep
        } else {
            // The discs are as large as each other: the line that touches
            // both is square to the line of their centres.
            let square = across.perp();
            let square = if square.dot(from + to) < 0.0 {
                -square
            } else {
                square
            };
            from.perp_dot(square).atan2(from.dot(square))
        };
        let between = split / sweep;
        (sweep != 0.0 && (0.0..=1.0).contains(&between)).then_some(Self {
            first,
            last,
            sweep,
            split,
        })
    }

    /// The point of the bridge at the turn `turn` from its first end.
    fn at(&self, turn: f64) -> DVec2 {
        if turn.abs() <= self.split.abs() {
            let arm = self.first.at - self.first.centre;
            self.first.centre + DVec2::from_angle(turn).rotate(arm)
        } else {
            let arm = self.last.at - self.last.centre;
            self.last.centre + DVec2::from_angle(turn - self.sweep).rotate(arm)
        }
    }

    /// The two ends of the line between the two discs: where the bridge
    /// leaves the first and where it comes to the second.
    fn line(&self) -> (DVec2, DVec2) {
        let (first, last) = (self.first, self.last);
        (
            first.centre + DVec2::from_angle(self.split).rotate(first.at - first.centre),
            last.centre + DVec2::from_angle(self.split - self.sweep).rotate(last.at - last.centre),
        )
    }

    /// The middle of the bridge: of the line between its two discs.
    fn middle(&self) -> DVec2 {
        let (from, to) = self.line();
        from.midpoint(to)
    }

    /// The turn from the first end at which the bridge is nearest to `p`,
    /// as seen from between the two centres.
    fn turn_of(&self, p: DVec2) -> f64 {
        let centre = self.first.centre.midpoint(self.last.centre);
        let (from, to) = (self.first.at - centre, p - centre);
        from.perp_dot(to).atan2(from.dot(to))
    }
}

/// What is done of a hollow.
#[derive(Debug, Clone, Copy)]
enum Arc {
    /// Closed by this.
    Round(Bridge),
    /// To be tried with a disc of this radius.
    Smaller(f64),
}

/// Hems that follow each other, the darts between them included.
#[derive(Debug, Clone, Copy)]
struct Run {
    /// Direction of the neighbour before the run and of the one after it:
    /// unit vectors, pointing down.
    dir: [DVec2; 2],
    /// Length of its hems, mm.
    len: f64,
    /// The fold the neighbour before it and the one after it are, if they
    /// are on the fold: the hem goes on beyond it, turned over.
    fold: [Option<Mirror>; 2],
    /// The edges of those two neighbours.
    beside: [usize; 2],
}

// ---------------------------------------------------------------------------
// Which edges
// ---------------------------------------------------------------------------

/// An index as `u32`. Outlines are far below 2³² points; one that is not
/// saturates, and then names nothing.
fn small(k: usize) -> u32 {
    u32::try_from(k).unwrap_or(NONE)
}

/// Says which edges of `piece` are free: `out[e]` is whether nothing is
/// sewn to edge `e`. `pieces` are the regions of the cut that are pieces
/// of the garment, in any order: an edge is free if the region across it
/// is not one of them. The lips of a dart are not free.
///
/// Does not allocate once `out` has the capacity.
pub fn free_edges(piece: &PatternPiece, pieces: &[u32], out: &mut Vec<bool>) {
    out.clear();
    out.extend(piece.edges.iter().map(|edge| match edge.kind {
        RimKind::Seam { region } => !pieces.contains(&region),
        RimKind::Dart => false,
        RimKind::Free => true,
    }));
}

/// How much edge `edge` of `piece` faces down: the cosine of the angle
/// between the outward normal of its chord and the grain towards the feet.
/// 1 for a level edge with the piece above it, −1 for one with the piece
/// below; −1 also for the lip of a dart and for an edge that is not there.
pub(crate) fn facing_down(piece: &PatternPiece, edge: usize) -> f64 {
    let (Some(span), [first, .., last]) = (piece.edges.get(edge), piece.edge_points(edge)) else {
        return -1.0;
    };
    // The outline keeps the piece on its left as seen on the table: with y
    // down the outside of a segment along `d` is `(−d.y, d.x)`.
    let chord = *last - *first;
    if span.kind == RimKind::Dart {
        return -1.0;
    }
    // The grain towards the feet is +y on the table.
    facing(DVec3::new(-chord.y, chord.x, 0.0), DVec3::Y)
}

/// How much a stretch of outline faces down: the cosine of the angle
/// between `normal`, its outward normal (of any length), and `down`, the
/// grain of its piece towards the feet (of length 1). −1 for a normal with
/// no length. The one measure of the rule of the hem, for an edge on the
/// table ([`hem_edges`]) and for an arc on the body (the frangia that
/// `mou-core` draws before the pattern is there, D98): with [`is_hem`]
/// the two cannot tell a different rule.
#[must_use]
pub fn facing(normal: DVec3, down: DVec3) -> f64 {
    let length = normal.length();
    if length.is_nan() || length <= 0.0 {
        return -1.0;
    }
    normal.dot(down) / length
}

/// Whether a free stretch that faces down by `facing` ([`facing`]) is a
/// hem: the piece is above it, its outward normal within 60° of the grain
/// towards the feet ([`HEM_FACING_MIN`]). See the [module docs](self).
#[must_use]
pub fn is_hem(facing: f64) -> bool {
    facing >= HEM_FACING_MIN
}

/// Whether edge `edge` of `piece` is a hem, if it is free: the piece is
/// above it. See the [module docs](self).
#[must_use]
pub fn faces_down(piece: &PatternPiece, edge: usize) -> bool {
    is_hem(facing_down(piece, edge))
}

/// Says which edges of `piece` can be lengthened: `out[e]` is whether edge
/// `e` is a hem, a free edge (`free`, from [`free_edges`]) with the piece
/// above it. See the [module docs](self). [`drop_hem`] moves those of them
/// that run along its line.
///
/// Flags that are missing count as `false`. Does not allocate once `out`
/// has the capacity.
pub fn hem_edges(piece: &PatternPiece, free: &[bool], out: &mut Vec<bool>) {
    out.clear();
    out.extend((0..piece.edges.len()).map(|e| free.get(e) == Some(&true) && faces_down(piece, e)));
}

/// How much of edge `edge` of `piece` is a prolongation, mm: at its first
/// point and at its last, in the order of the outline. Zero where the edge
/// ends where it did on the body.
pub fn prolonged_mm(piece: &PatternPiece, edge: usize) -> [f64; 2] {
    let Some(span) = piece.edges.get(edge) else {
        return [0.0; 2];
    };
    let (start, end) = (span.line.start as usize, span.line.end as usize);
    let (Some(points), Some(rim)) = (piece.points.get(start..end), piece.rim_at.get(start..end))
    else {
        return [0.0; 2];
    };
    let n = points.len();
    if n < 3 {
        return [0.0; 2];
    }
    let step = |a: usize, b: usize| {
        if rim[a] == rim[b] {
            points[a].distance(points[b])
        } else {
            0.0
        }
    };
    [step(0, 1), step(n - 2, n - 1)]
}

/// Makes `to` the same outline as `from`, keeping its buffers: what
/// `clone_from` would do if it did not allocate. For the copy of an
/// outline that [`drop_hem`] then lengthens, while the outline itself
/// stays as it was written.
///
/// Does not allocate once `to` has grown to the size of the outline.
pub fn copy_piece(from: &PatternPiece, to: &mut PatternPiece) {
    // Every field by name: a new one does not compile until it is copied.
    let PatternPiece {
        points,
        rim_at,
        edges,
        bbox,
        grain,
        label_at,
        label_room_mm,
        contact,
        welds,
    } = from;
    to.points.clear();
    to.points.extend_from_slice(points);
    to.rim_at.clear();
    to.rim_at.extend_from_slice(rim_at);
    to.edges.clear();
    to.edges.extend_from_slice(edges);
    to.bbox = *bbox;
    to.grain = *grain;
    to.label_at = *label_at;
    to.label_room_mm = *label_room_mm;
    to.contact = *contact;
    to.welds.clear();
    to.welds.extend_from_slice(welds);
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Moves the hems of `piece` that run along the line `curve` down the
/// grain by `mm`, and continues the edges that arrive at them. See the
/// [module docs](self).
///
/// `free` says which edges are free ([`free_edges`]). `mm` above
/// [`HEM_DROP_MAX_MM`] counts as that. The piece must be as
/// [`outline`](crate::outline::outline) wrote it, or lengthened along
/// other lines: the same line twice adds up.
///
/// # Errors
///
/// [`HemError`]: the flags are not one for each edge, the outline is not
/// one, or the lengthened outline would cross itself. The piece is then as
/// it was.
///
/// Never panics. When there is nothing to do the piece is as it was, bit
/// for bit. The same input gives the same bytes,
/// whatever `ws` held before. Does not allocate once `ws` and the piece
/// have grown to the size of the outline.
pub fn drop_hem(
    piece: &mut PatternPiece,
    free: &[bool],
    curve: u32,
    mm: f64,
    ws: &mut HemWorkspace,
) -> Result<HemDrop, HemError> {
    drop_hem_folded(piece, free, &[], curve, mm, ws)
}

/// [`drop_hem`] for a piece cut on the fold of the fabric: `fold` says
/// which edges are on the fold (missing flags count as `false`). The piece
/// goes on beyond a fold, turned over, and so does its hem: the new hem is
/// at `mm` from the old one and from the old one turned over the fold, its
/// hollows are closed across the fold too, and its end on the fold is
/// where that line meets the fold, which by symmetry it does square. Else
/// the half piece, opened, has a point at the fold (M3 review, M1). The
/// fold is continued straight, by what that takes: `mm` where the old hem
/// is square to it or leans away, more where it leans over.
///
/// # Errors
///
/// As [`drop_hem`].
pub fn drop_hem_folded(
    piece: &mut PatternPiece,
    free: &[bool],
    fold: &[bool],
    curve: u32,
    mm: f64,
    ws: &mut HemWorkspace,
) -> Result<HemDrop, HemError> {
    drop_hem_open(piece, free, fold, curve, mm, None, ws)
}

/// [`drop_hem_folded`] for a hem that goes down over a body wider than the
/// line it was traced on: a bodice that ends at the waist, lengthened over
/// the hips. Its sides come together at the waist, and continued as they are
/// they leave less room the further down they go.
///
/// The new hem is `mm` from the old one: between two sides that make the
/// angle `φ` with each other, opening downwards, the piece is `len + d × φ`
/// wide at `d` mm under a hem `len` long (the length of a line at a distance
/// `d` from a curve grows by `d` times what the curve turns: Steiner's
/// formula). So it has `1 + rate × d` of its width at every `d` if
/// `φ ≥ rate × len`. Where the sides open less, those that may move
/// ([`Cover::moves`]) are continued in the direction that makes it so, each
/// turned by as much, never further than 60° from the grain
/// ([`HEM_FLARE_MAX_COS`]). They are continued by `mm` as always: a seam is
/// as long on its two sides, whatever the direction each is given.
///
/// Without a cover, or where the sides open enough, the bytes are those of
/// [`drop_hem_folded`].
///
/// # Errors
///
/// As [`drop_hem`].
pub fn drop_hem_open(
    piece: &mut PatternPiece,
    free: &[bool],
    fold: &[bool],
    curve: u32,
    mm: f64,
    cover: Option<Cover<'_>>,
    ws: &mut HemWorkspace,
) -> Result<HemDrop, HemError> {
    let _span = tracing::trace_span!("drop_hem").entered();
    if mm.is_nan() || mm < HEM_DROP_MIN_MM || piece.is_empty() {
        return Ok(HemDrop::default());
    }
    let mm = mm.min(HEM_DROP_MAX_MM);
    if free.len() != piece.edges.len() {
        return Err(HemError::Edges {
            edges: small(piece.edges.len()),
            free: small(free.len()),
        });
    }
    sound(piece)?;
    let mut done = HemDrop::default();
    if !ws.roles(piece, free, curve, &mut done) {
        return Ok(HemDrop::default());
    }
    ws.on_fold.clear();
    ws.on_fold
        .extend((0..piece.edges.len()).map(|e| fold.get(e) == Some(&true)));
    ws.find_runs(piece)?;
    if let Some(cover) = cover {
        ws.open_sides(cover);
    }
    ws.displace(piece, mm);
    ws.rebuild(piece, &mut done);
    if piece.contact != Contact::Crossing && ws.contact() == Contact::Crossing {
        return Err(HemError::Crossing);
    }
    ws.commit(piece);
    Ok(done)
}

/// Whether the outline `piece` touches itself, with the rules of
/// [`outline`](crate::outline::outline): what [`PatternPiece::contact`]
/// says of an outline as it was written, worked out again from its points
/// and its welds. [`drop_hem`] asks this of every outline it returns.
///
/// An outline that is not closed, or has less than three points, counts as
/// [`Contact::Crossing`].
pub fn contact_of(piece: &PatternPiece, ws: &mut HemWorkspace) -> Contact {
    ws.points.clear();
    ws.points.extend_from_slice(&piece.points);
    ws.welds.clear();
    ws.welds.extend_from_slice(&piece.welds);
    if piece.points.len() < 4 || piece.points.first() != piece.points.last() {
        return Contact::Crossing;
    }
    ws.contact()
}

/// Checks that the points are finite and closed and that the edges cover
/// them, each starting where the one before ends.
fn sound(piece: &PatternPiece) -> Result<(), HemError> {
    let (points, edges) = (&piece.points, &piece.edges);
    let closed = points.len() >= 4 && points.first() == points.last();
    if !closed || piece.rim_at.len() != points.len() || !points.iter().all(|p| p.is_finite()) {
        return Err(HemError::Malformed);
    }
    let mut at = 0;
    for edge in edges {
        let (start, end) = (edge.line.start as usize, edge.line.end as usize);
        if start != at || end < start + 2 || end > points.len() || !edge.len_mm.is_finite() {
            return Err(HemError::Malformed);
        }
        at = end - 1;
    }
    if at != points.len() - 1 {
        return Err(HemError::Malformed);
    }
    let ring = small(points.len() - 1);
    if piece
        .welds
        .iter()
        .any(|weld| weld[0] >= ring || weld[1] >= ring)
    {
        return Err(HemError::Malformed);
    }
    Ok(())
}

/// The unit vector from the point [`HEM_TANGENT_SPAN_MM`] along `points`
/// to their first: the direction an edge arrives at its end with, the
/// points given from that end inwards. Straight down if that is more than
/// 60° from the grain, or no direction at all.
// A coordinate two points share is one number, copied.
#[allow(clippy::float_cmp)]
fn arrival(mut points: impl Iterator<Item = DVec2>) -> DVec2 {
    let down = DVec2::Y;
    let Some(end) = points.next() else {
        return down;
    };
    let mut left = HEM_TANGENT_SPAN_MM;
    let mut from = end;
    let mut back = end;
    for point in points {
        let step = from.distance(point);
        if step >= left && step > 0.0 {
            back = from.lerp(point, left / step);
            // A coordinate the two ends share is that of every point
            // between them: `lerp` weighs the two and may round it. An
            // upright edge (a centre on the fold, which the flattening
            // holds on a line to the bit) goes on upright, to the bit.
            if from.x == point.x {
                back.x = from.x;
            }
            if from.y == point.y {
                back.y = from.y;
            }
            break;
        }
        left -= step;
        from = point;
        back = point;
    }
    let dir = (end - back).normalize_or_zero();
    if dir.is_finite() && dir.y >= HEM_FLARE_MAX_COS {
        dir
    } else {
        down
    }
}

/// The rim vertices a point added on segment `q` of edge `e` may have, as
/// steps from that of the first end of the segment, least and most:
/// between those of its two ends, and never that of the first point of the
/// edge on its first segment, nor that of its last on its last, so that
/// neither reads as a prolongation ([`prolonged_mm`]; the rule of
/// [`spread`](crate::spread)). `None` if there is no such vertex: the
/// segment is a single step of the rim at an end of the edge.
fn rim_room(piece: &PatternPiece, e: usize, q: usize) -> Option<[u32; 2]> {
    let line = &piece.edges[e].line;
    let steps = piece.rim_at[q + 1].saturating_sub(piece.rim_at[q]);
    let low = u32::from(q == line.start as usize);
    let high = steps.saturating_sub(u32::from(q + 2 == line.end as usize));
    (low <= high).then_some([low, high])
}

/// The rim vertex of a point added at the share `share` of segment `q` of
/// edge `e`. See [`rim_room`].
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn rim_of(piece: &PatternPiece, e: usize, q: usize, share: f64) -> u32 {
    let (a, b) = (piece.rim_at[q], piece.rim_at[q + 1]);
    let Some([low, high]) = rim_room(piece, e, q) else {
        return a;
    };
    // Between 0 and the steps of the segment: the cast is exact.
    let along = (share * f64::from(b.saturating_sub(a))).round().max(0.0) as u32;
    a + along.clamp(low, high)
}

/// How much of what an end is short of the level is kept at `t` of the
/// way out of its blend: 1 at the end, 0 from the end of the blend on,
/// level at both (`1 − t²(3 − 2t)`, the cubic of Hermite).
fn fade(t: f64) -> f64 {
    if t >= 1.0 {
        0.0
    } else {
        let t = t.max(0.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    }
}

impl HemWorkspace {
    /// Says what every edge is. `false` if no edge is a hem along `curve`.
    fn roles(
        &mut self,
        piece: &PatternPiece,
        free: &[bool],
        curve: u32,
        done: &mut HemDrop,
    ) -> bool {
        let edges = &piece.edges;
        let count = edges.len();
        self.role.clear();
        self.role.extend((0..count).map(|e| {
            if free[e] && edges[e].curve == curve && faces_down(piece, e) {
                Role::Hem
            } else {
                Role::Other
            }
        }));
        done.hems = small(self.role.iter().filter(|&&r| r == Role::Hem).count());
        if done.hems == 0 {
            return false;
        }
        // The lips between two hems: a dart that opens on the hem.
        for e in 0..count {
            let before = (e + count - 1) % count;
            if edges[e].kind != RimKind::Dart
                || self.role[e] != Role::Other
                || self.role[before] != Role::Hem
            {
                continue;
            }
            let mut lips = 1;
            while lips < count
                && edges[(e + lips) % count].kind == RimKind::Dart
                && self.role[(e + lips) % count] == Role::Other
            {
                lips += 1;
            }
            let after = (e + lips) % count;
            if self.role[after] == Role::Hem && after != before {
                for lip in 0..lips {
                    self.role[(e + lip) % count] = Role::Gap;
                }
                done.darts += 1;
            }
        }
        true
    }

    /// Finds the runs, and for every point of a hem its run and how far
    /// along the hems of the run it is.
    fn find_runs(&mut self, piece: &PatternPiece) -> Result<(), HemError> {
        let (points, edges) = (&piece.points, &piece.edges);
        let count = edges.len();
        let ring = points.len() - 1;
        self.runs.clear();
        self.run_of.clear();
        self.run_of.resize(ring, NONE);
        self.along.clear();
        self.along.resize(ring, 0.0);
        let Some(origin) = self.role.iter().position(|&r| r == Role::Other) else {
            return Err(HemError::Malformed);
        };
        let line = |e: usize| edges[e].line.start as usize..edges[e].line.end as usize;
        let mut open = false;
        for k in 1..=count {
            let e = (origin + k) % count;
            let before = (e + count - 1) % count;
            match self.role[e] {
                Role::Hem => {
                    if !open {
                        open = true;
                        let arrives = arrival(points[line(before)].iter().rev().copied());
                        let of = line(before);
                        let fold = self.on_fold[before]
                            .then(|| Mirror::through(points[of.end - 1], points[of.start]))
                            .flatten();
                        self.runs.push(Run {
                            dir: [arrives, DVec2::Y],
                            len: 0.0,
                            fold: [fold, None],
                            beside: [before, before],
                        });
                    }
                    let run = self.runs.len() - 1;
                    let mut len = self.runs[run].len;
                    for q in line(e) {
                        if q > edges[e].line.start as usize {
                            len += points[q - 1].distance(points[q]);
                        }
                        self.run_of[q % ring] = small(run);
                        self.along[q % ring] = len;
                    }
                    self.runs[run].len = len;
                }
                Role::Gap => {}
                Role::Other => {
                    if open {
                        open = false;
                        let leaves = arrival(points[line(e)].iter().copied());
                        let of = line(e);
                        let fold = self.on_fold[e]
                            .then(|| Mirror::through(points[of.start], points[of.end - 1]))
                            .flatten();
                        if let Some(run) = self.runs.last_mut() {
                            run.dir[1] = leaves;
                            run.fold[1] = fold;
                            run.beside[1] = e;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Turns the directions the sides of each run are continued in until they
    /// open by what `cover` asks. See [`drop_hem_open`].
    fn open_sides(&mut self, cover: Cover<'_>) {
        for run in &mut self.runs {
            // Angles to the grain, positive towards +x: the outline comes down
            // the side before the hem, on the left, and goes up the one after.
            let mut lean = run.dir.map(|dir| dir.x.atan2(dir.y));
            let turn = cover.rate * run.len - (lean[1] - lean[0]);
            let moves = run.beside.map(|e| cover.moves.get(e) == Some(&true));
            let each = match moves {
                [true, true] => 0.5 * turn,
                [false, false] => continue,
                _ => turn,
            };
            if each.is_nan() || each <= 0.0 {
                continue;
            }
            let most = HEM_FLARE_MAX_COS.acos();
            for (end, away) in [(0, -1.0), (1, 1.0)] {
                if moves[end] {
                    lean[end] = (lean[end] + away * each).clamp(-most, most);
                    run.dir[end] = DVec2::new(lean[end].sin(), lean[end].cos());
                }
            }
        }
    }

    /// The direction point `q` of a hem moves along: it turns evenly, with
    /// the length of the hems of its run, from that of the neighbour before
    /// the run to that of the one after. `None` for a point no run moves.
    fn direction(&self, q: usize) -> Option<DVec2> {
        self.direction_at(self.run_of[q], self.along[q])
    }

    /// The direction a point `along` mm of the hems of run `run` moves
    /// along. `None` if there is no such run.
    fn direction_at(&self, run: u32, along: f64) -> Option<DVec2> {
        let run = self.runs.get(run as usize)?;
        let [first, last] = run.dir;
        let share = if run.len > 0.0 { along / run.len } else { 0.0 };
        // The ends exactly along their neighbours.
        Some(if share <= 0.0 {
            first
        } else if share >= 1.0 {
            last
        } else {
            // Angles to the grain, positive towards +x; both within
            // 60°, so there is no way round to choose.
            let (from, to) = (first.x.atan2(first.y), last.x.atan2(last.y));
            let angle = from + (to - from) * share;
            DVec2::new(angle.sin(), angle.cos())
        })
    }

    /// Where every point of a hem goes. The ends of a stretch (where a
    /// neighbour or the lip of a dart arrives) by `mm` along their
    /// direction; the points between them along theirs as far as the level
    /// of the new hem, `mm` from the old one.
    fn displace(&mut self, piece: &PatternPiece, mm: f64) {
        let ring = piece.points.len() - 1;
        self.moved.clear();
        self.moved.extend_from_slice(&piece.points[..ring]);
        self.extra.clear();
        self.extra_share.clear();
        self.extra_of.clear();
        self.extra_of.resize(ring, [0; 2]);
        for q in 0..ring {
            if let Some(dir) = self.direction(q) {
                self.moved[q] += mm * dir;
            }
        }
        // The stretches: hems that follow each other with nothing between
        // them, not even a dart.
        let count = piece.edges.len();
        for first in 0..count {
            if self.role[first] != Role::Hem || self.role[(first + count - 1) % count] == Role::Hem
            {
                continue;
            }
            let mut hems = 1;
            while hems < count && self.role[(first + hems) % count] == Role::Hem {
                hems += 1;
            }
            self.level(piece, first, hems, mm);
        }
    }

    /// Brings the points inside the stretch of `hems` hems from edge
    /// `first` to the level of the new hem. See the [module docs](self).
    fn level(&mut self, piece: &PatternPiece, first: usize, hems: usize, mm: f64) {
        let (points, edges) = (&piece.points, &piece.edges);
        let count = edges.len();
        let ring = points.len() - 1;
        let last = (first + hems - 1) % count;
        let head = edges[first].line.start as usize % ring;
        let tail = (edges[last].line.end as usize - 1) % ring;
        let run = self.run_of[head];
        // How far the two ends, which went by `mm` along their neighbours,
        // are short of the level: by nothing where the neighbour leans away
        // from the hem (the end is `mm` from the corner), by `mm × (1 − cos)`
        // of what it is out of square where it leans over the hem.
        //
        // An end on a fold is no end: the hem goes on beyond the fold,
        // turned over. It goes along the fold as far as the level of the
        // hem and of the hem turned over, and is short of nothing.
        let folds = self
            .runs
            .get(run as usize)
            .map_or([None; 2], |run| run.fold);
        let fold = [
            folds[0].filter(|_| self.role[(first + count - 1) % count] == Role::Other),
            folds[1].filter(|_| self.role[(last + 1) % count] == Role::Other),
        ];
        for (end, q) in [head, tail].into_iter().enumerate() {
            if let (Some(_), Some(dir)) = (fold[end], self.direction(q)) {
                let length = self.reach(piece, run, points[q], dir, mm, mm);
                #[allow(clippy::float_cmp)]
                if length != mm {
                    self.moved[q] = points[q] + length * dir;
                }
            }
        }
        let short = |end: usize, q: usize| {
            if fold[end].is_some() {
                0.0
            } else {
                (mm - self.distance(piece, run, self.moved[q])).max(0.0)
            }
        };
        let lack = [short(0, head), short(1, tail)];
        let blend = lack.map(|lack| HEM_BLEND_MM.max(HEM_BLEND_RUN * lack));
        let stretch = Stretch {
            piece,
            run,
            mm,
            ends: [self.along[head], self.along[tail]],
            lack,
            blend,
            fold,
        };
        for k in 0..hems {
            let line = edges[(first + k) % count].line.clone();
            for q in line.start as usize + 1..line.end as usize {
                let q = q % ring;
                let Some(dir) = self.direction(q) else {
                    continue;
                };
                if q == tail {
                    break;
                }
                let level = stretch.level(self.along[q]);
                let length = self.reach(piece, run, points[q], dir, mm, level);
                // `mm` itself where the hem is level already: the same
                // bits as the ends.
                #[allow(clippy::float_cmp)]
                if length != mm {
                    self.moved[q] = points[q] + length * dir;
                }
            }
        }
        // The points between: where a chord of the new hem leaves the level.
        let mut extra = std::mem::take(&mut self.extra);
        let mut shares = std::mem::take(&mut self.extra_share);
        for k in 0..hems {
            let e = (first + k) % count;
            let line = edges[e].line.clone();
            for q in line.start as usize..line.end as usize - 1 {
                let begun = small(extra.len());
                // A point more needs a rim vertex of its own (`rim_of`).
                if rim_room(piece, e, q).is_some() {
                    let span = Span {
                        from: points[q],
                        to: points[q + 1],
                        along: self.along[q % ring],
                        len: points[q].distance(points[q + 1]),
                    };
                    let ends = [
                        (0.0, self.moved[q % ring]),
                        (1.0, self.moved[(q + 1) % ring]),
                    ];
                    self.refine(&stretch, &span, ends, HEM_HALVINGS, &mut extra, &mut shares);
                }
                self.extra_of[q % ring] = [begun, small(extra.len())];
            }
        }
        self.extra = extra;
        self.extra_share = shares;
        self.round(&stretch, first, hems);
    }

    /// The segment of the old hem that starts at point `q` of the outline.
    fn span(&self, piece: &PatternPiece, q: usize) -> Span {
        let ring = piece.points.len() - 1;
        Span {
            from: piece.points[q],
            to: piece.points[q + 1],
            along: self.along[q % ring],
            len: piece.points[q].distance(piece.points[q + 1]),
        }
    }

    /// Closes the hollows of the level along the stretch of `hems` hems
    /// from edge `first`. See [`HEM_ROUND_RADIUS_MM`] and the
    /// [module docs](self).
    ///
    /// The level with its hollows closed by a disc of radius `r` is the
    /// level `mm + r` from the old hem, brought back by `r` (the closing of
    /// mathematical morphology, Serra 1982): where the level `mm + r` has a
    /// corner, a point as far from two places of the old hem, what comes
    /// back is an arc of radius `r` about it. A point of the level is on
    /// the closed line if the disc of radius `r` that touches the level
    /// there, on the side away from the old hem, has its centre `mm + r`
    /// from the old hem; the points where it does not are a hollow, and
    /// the discs at its two ends are one disc, whose arc closes it.
    fn round(&mut self, stretch: &Stretch<'_>, first: usize, hems: usize) {
        let piece = stretch.piece;
        let count = piece.edges.len();
        let ring = piece.points.len() - 1;
        let mut nodes = std::mem::take(&mut self.nodes);
        let mut rounded = std::mem::take(&mut self.rounded);
        nodes.clear();
        rounded.clear();
        // Where the points added to this stretch start among all of them.
        let mut ours = usize::MAX;
        let mut last = Node {
            at: DVec2::ZERO,
            edge: 0,
            seg: 0,
            share: 0.0,
        };
        for k in 0..hems {
            let e = (first + k) % count;
            let line = piece.edges[e].line.clone();
            for q in line.start as usize..line.end as usize - 1 {
                let node = |at: DVec2, share: f64| Node {
                    at,
                    edge: small(e),
                    seg: small(q),
                    share,
                };
                nodes.push(node(self.moved[q % ring], 0.0));
                let [begin, end] = self.extra_of[q % ring];
                ours = ours.min(begin as usize);
                for x in begin as usize..end as usize {
                    nodes.push(node(self.extra[x], self.extra_share[x]));
                }
                // The last point of the stretch: of no segment of its own.
                last = node(self.moved[(q + 1) % ring], 1.0);
            }
        }
        nodes.push(last);
        let end = nodes.len() - 1;
        rounded.push(nodes[0]);
        // A disc no larger than the drop: the level turns in that much
        // room about a corner of the old hem that turns away from it.
        let radius = HEM_ROUND_RADIUS_MM.min(stretch.mm);
        let mut changed = false;
        if radius >= HEM_ROUND_RADIUS_MIN_MM {
            // The hollows across the folds the stretch ends on, then those
            // between them.
            let (mut from, mut to) = (0, end);
            if let (Some(mirror), Some((past, bridge))) =
                (stretch.fold[0], self.fold_arc(stretch, &nodes, 0))
            {
                rounded[0].at = mirror.onto(bridge.middle());
                let window = [0.5 * bridge.sweep, bridge.sweep];
                Self::draw(
                    &nodes,
                    [0, 1, past],
                    &bridge,
                    window,
                    [false, true],
                    &mut rounded,
                );
                rounded.push(nodes[past]);
                (from, changed) = (past, true);
            }
            let last = self
                .fold_arc(stretch, &nodes, 1)
                .filter(|&(on, _)| on >= from);
            if let Some((on, _)) = last {
                to = on;
            }
            changed |= self.close(stretch, &nodes, from, to, radius, 0, &mut rounded);
            if let (Some(mirror), Some((on, bridge))) = (stretch.fold[1], last) {
                let window = [0.0, 0.5 * bridge.sweep];
                Self::draw(
                    &nodes,
                    [on, on + 1, end],
                    &bridge,
                    window,
                    [true, false],
                    &mut rounded,
                );
                let mut node = nodes[end];
                node.at = mirror.onto(bridge.middle());
                rounded.push(node);
                changed = true;
            }
        }
        if changed {
            self.take_rounded(&rounded, ours, ring);
        }
        self.nodes = nodes;
        self.rounded = rounded;
    }

    /// Takes the stretch as rounded: its points of the old hem where they
    /// went, the others after them from `ours` on, but those next to
    /// nothing from the point before or after ([`HEM_JOIN_MIN_MM`]).
    fn take_rounded(&mut self, rounded: &[Node], ours: usize, ring: usize) {
        // The stretch again, as rounded: its points of the old hem
        // where they went, the others after them.
        self.extra.truncate(ours);
        self.extra_share.truncate(ours);
        let mut kept = rounded[0].at;
        for (k, node) in rounded.iter().enumerate() {
            let q = node.seg as usize % ring;
            if k + 1 == rounded.len() {
                // The last point of the stretch: the end of its segment.
                self.moved[(node.seg as usize + 1) % ring] = node.at;
            } else if node.is_old() {
                self.moved[q] = node.at;
                self.extra_of[q] = [small(self.extra.len()); 2];
                kept = node.at;
            } else if kept.distance(node.at) >= HEM_JOIN_MIN_MM
                && rounded[k + 1].at.distance(node.at) >= HEM_JOIN_MIN_MM
            {
                self.extra.push(node.at);
                self.extra_share.push(node.share);
                self.extra_of[q][1] = small(self.extra.len());
                kept = node.at;
            }
        }
    }

    /// What the point `p` of the new hem, `along` mm of the hems of the
    /// run, is for a disc of radius `radius`, and the centre of the disc
    /// that touches the level there.
    fn lie(&self, stretch: &Stretch<'_>, p: DVec2, along: f64, radius: f64) -> (Lie, DVec2) {
        let mm = stretch.mm;
        let (from, foot) = self.nearest(stretch.piece, stretch.run, p);
        // On the level: as far as the drop, or short of it by next to
        // nothing where the hem comes up to an end.
        let level = stretch.level(along) >= mm - HEM_ROUND_NEAR_MM
            && (from - mm).abs() <= HEM_ROUND_NEAR_MM + 100.0 * HEM_LEVEL_TOL_MM;
        if !level || from <= 0.0 {
            return (Lie::Held, p);
        }
        let centre = p + (p - foot) * (radius / from);
        let room = self.distance(stretch.piece, stretch.run, centre);
        if room < from + radius - HEM_ROUND_TOL_MM {
            (Lie::Hollow, centre)
        } else {
            (Lie::Level, centre)
        }
    }

    /// What node `k` of `nodes` is for a disc of radius `radius`. The two
    /// ends of the stretch are held, but one on a fold: the hem goes on
    /// beyond it.
    fn node_lie(
        &self,
        stretch: &Stretch<'_>,
        nodes: &[Node],
        k: usize,
        radius: f64,
    ) -> (Lie, DVec2) {
        let held = (k == 0 && stretch.fold[0].is_none())
            || (k + 1 == nodes.len() && stretch.fold[1].is_none());
        if held {
            (Lie::Held, nodes[k].at)
        } else {
            self.lie_of(stretch, &nodes[k], radius)
        }
    }

    /// The hollow that starts at node `k`: the node after it, `to + 1` if
    /// it goes on as far as node `to`, and what that node is.
    fn hollow_end(
        &self,
        stretch: &Stretch<'_>,
        nodes: &[Node],
        k: usize,
        to: usize,
        radius: f64,
    ) -> (usize, (Lie, DVec2)) {
        let mut past = k + 1;
        let mut after = (Lie::Held, nodes[to].at);
        while past <= to {
            after = self.node_lie(stretch, nodes, past, radius);
            if after.0 != Lie::Hollow {
                break;
            }
            past += 1;
        }
        (past, after)
    }

    /// What node `node` is for a disc of radius `radius`.
    fn lie_of(&self, stretch: &Stretch<'_>, node: &Node, radius: f64) -> (Lie, DVec2) {
        let ring = stretch.piece.points.len() - 1;
        let q = node.seg as usize;
        let along = self.along[q % ring]
            + node.share * stretch.piece.points[q].distance(stretch.piece.points[q + 1]);
        self.lie(stretch, node.at, along, radius)
    }

    /// The end of a hollow between the share `on` of segment `seg` of the
    /// old hem, where the level is on the closed line, and the share
    /// `off`, where it is in the hollow: the last point the disc of radius
    /// `radius` touches. `None` if the level is not there.
    fn brink(
        &self,
        stretch: &Stretch<'_>,
        seg: usize,
        [mut on, mut off]: [f64; 2],
        start: (DVec2, DVec2),
        radius: f64,
    ) -> Option<Brink> {
        let span = self.span(stretch.piece, seg);
        let mut brink = Brink {
            share: on,
            at: start.0,
            centre: start.1,
        };
        for _ in 0..HEM_ROUND_HALVINGS {
            let half = on.midpoint(off);
            let at = self.place(stretch, &span, half)?;
            match self.lie(stretch, at, span.along + half * span.len, radius) {
                (Lie::Held, _) => return None,
                (Lie::Hollow, _) => off = half,
                (Lie::Level, centre) => {
                    on = half;
                    brink = Brink {
                        share: half,
                        at,
                        centre,
                    };
                }
            }
        }
        Some(brink)
    }

    /// Copies the nodes after `from` up to `to` to `out`, the hollows of
    /// the level between them closed by a disc of radius `radius`, or by a
    /// smaller one where that would take the hem more than
    /// [`HEM_ROUND_MM`] beyond the level. Whether any was.
    // The counts of an arc are small whole numbers.
    #[allow(
        clippy::too_many_arguments,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn close(
        &self,
        stretch: &Stretch<'_>,
        nodes: &[Node],
        from: usize,
        to: usize,
        radius: f64,
        tries: u32,
        out: &mut Vec<Node>,
    ) -> bool {
        let mut changed = false;
        // The last node copied, what it is, and the centre of its disc.
        let mut on = from;
        let mut before = self.node_lie(stretch, nodes, from, radius);
        let mut k = from + 1;
        while k <= to {
            let here = self.node_lie(stretch, nodes, k, radius);
            if here.0 != Lie::Hollow {
                out.push(nodes[k]);
                (on, before) = (k, here);
                k += 1;
                continue;
            }
            // A hollow: nodes `k..past`, between `on` and `past`.
            let (past, after) = self.hollow_end(stretch, nodes, k, to, radius);
            let arc = (past <= to && before.0 == Lie::Level && after.0 == Lie::Level)
                .then(|| self.arc(stretch, nodes, [on, k, past], [before.1, after.1], radius))
                .flatten();
            let mut copied = false;
            match arc {
                Some(Arc::Round(bridge)) => {
                    let window = [0.0, bridge.sweep];
                    Self::draw(nodes, [on, k, past], &bridge, window, [true, true], out);
                    changed = true;
                }
                Some(Arc::Smaller(less)) if tries < HEM_ROUND_TRIES => {
                    // The same hollow with a smaller disc, as far as the
                    // node after it; `on` is out already.
                    changed |= self.close(stretch, nodes, on, past, less, tries + 1, out);
                    copied = true;
                }
                _ => out.extend_from_slice(&nodes[k..past.min(to + 1)]),
            }
            if past > to {
                break;
            }
            if !copied {
                out.push(nodes[past]);
            }
            (on, before) = (past, after);
            k = past + 1;
        }
        changed
    }

    /// The hollow across the fold the stretch starts on (`end` 0) or ends
    /// on (1), closed: the node of the level beside it, and the bridge
    /// from the hollow turned over to the hollow (or the other way), whose
    /// middle is on the fold. With a disc of [`HEM_FOLD_RADIUS_MM`], or a
    /// smaller one where that would take the hem more than
    /// [`HEM_FOLD_ROUND_MM`] beyond the level. `None` if the stretch does
    /// not end on a fold there, or the level is not hollow across it, or
    /// the hollow is left as it is.
    fn fold_arc(
        &self,
        stretch: &Stretch<'_>,
        nodes: &[Node],
        end: usize,
    ) -> Option<(usize, Bridge)> {
        stretch.fold[end]?;
        let last = nodes.len() - 1;
        let mut radius = HEM_FOLD_RADIUS_MM.min(stretch.mm);
        for _ in 0..=HEM_ROUND_TRIES {
            // From the fold into the piece, as far as the level is hollow.
            let mut beside = 0;
            let mut level = (Lie::Held, DVec2::ZERO);
            for step in 0..last {
                beside = if end == 0 { step } else { last - step };
                level = self.lie_of(stretch, &nodes[beside], radius);
                if level.0 != Lie::Hollow {
                    break;
                }
            }
            let across = if end == 0 { beside } else { last - beside };
            if across == 0 || level.0 != Lie::Level {
                return None;
            }
            let hollow = if end == 0 {
                [0, 1, beside]
            } else {
                [beside, beside + 1, last]
            };
            match self.half_arc(stretch, nodes, hollow, level.1, radius, end)? {
                Arc::Round(bridge) => return Some((beside, bridge)),
                Arc::Smaller(less) => radius = less,
            }
        }
        None
    }

    /// The arc that closes the hollow of nodes `k..past` across the fold
    /// end `end` of the stretch (0: it starts on it, `on` is 0 and `past`
    /// the node after the hollow; 1: it ends on it, `past` is the last
    /// node): the end of the hollow on the side of the piece, found
    /// from the node beside it whose disc has the centre `centre`, and
    /// the same turned over the fold. `None` as for [`Self::arc`].
    fn half_arc(
        &self,
        stretch: &Stretch<'_>,
        nodes: &[Node],
        [on, k, past]: [usize; 3],
        centre: DVec2,
        radius: f64,
        end: usize,
    ) -> Option<Arc> {
        let mirror = stretch.fold[end]?;
        if nodes[on..past]
            .iter()
            .any(|node| rim_room(stretch.piece, node.edge as usize, node.seg as usize).is_none())
        {
            return None;
        }
        let upper = |a: &Node, b: &Node| if b.seg == a.seg { b.share } else { 1.0 };
        let brink = if end == 0 {
            let (a, b) = (&nodes[past - 1], &nodes[past]);
            let shares = [upper(a, b), a.share];
            self.brink(stretch, a.seg as usize, shares, (b.at, centre), radius)?
        } else {
            let (a, b) = (&nodes[on], &nodes[k]);
            let shares = [a.share, upper(a, b)];
            self.brink(stretch, a.seg as usize, shares, (a.at, centre), radius)?
        };
        let over = Brink {
            share: brink.share,
            at: mirror.reflect(brink.at),
            centre: mirror.reflect(brink.centre),
        };
        let bridge = if end == 0 {
            Bridge::new(over, brink)?
        } else {
            Bridge::new(brink, over)?
        };
        if bridge.sweep.abs() <= HEM_ROUND_TURN {
            return None;
        }
        let most = HEM_FOLD_ROUND_MM.min(HEM_FOLD_ROUND_SHARE * stretch.mm);
        self.judge(stretch, bridge, &nodes[k..past], radius, most)
    }

    /// The arc that closes the hollow of nodes `k..past` between the nodes
    /// `on` and `past`, whose discs have the centres `centres`. `None` if
    /// it is to be left as it is: it turns by less than
    /// [`HEM_ROUND_TURN`], its ends are not found, the two discs are not
    /// one, or a segment it is in has no rim vertex for a point more.
    fn arc(
        &self,
        stretch: &Stretch<'_>,
        nodes: &[Node],
        [on, k, past]: [usize; 3],
        centres: [DVec2; 2],
        radius: f64,
    ) -> Option<Arc> {
        let piece = stretch.piece;
        // The discs at the two nodes beside the hollow tell how much the
        // level turns across it.
        let across = (nodes[on].at - centres[0])
            .perp_dot(nodes[past].at - centres[1])
            .atan2((nodes[on].at - centres[0]).dot(nodes[past].at - centres[1]));
        if across.abs() <= HEM_ROUND_TURN {
            return None;
        }
        if nodes[on..past]
            .iter()
            .any(|node| rim_room(piece, node.edge as usize, node.seg as usize).is_none())
        {
            return None;
        }
        // The share of its segment a node is at, seen from the node before.
        let upper = |a: &Node, b: &Node| if b.seg == a.seg { b.share } else { 1.0 };
        let (a, b) = (&nodes[on], &nodes[k]);
        let first = self.brink(
            stretch,
            a.seg as usize,
            [a.share, upper(a, b)],
            (a.at, centres[0]),
            radius,
        )?;
        let (a, b) = (&nodes[past - 1], &nodes[past]);
        let last = self.brink(
            stretch,
            a.seg as usize,
            [upper(a, b), a.share],
            (b.at, centres[1]),
            radius,
        )?;
        let most = HEM_ROUND_MM.min(HEM_ROUND_SHARE * stretch.mm);
        self.judge(
            stretch,
            Bridge::new(first, last)?,
            &nodes[k..past],
            radius,
            most,
        )
    }

    /// What is done of the hollow of `nodes` that `bridge` would close
    /// with a disc of radius `radius`: closed by it, tried with a smaller
    /// disc if the bridge is further beyond the level than it may be, or
    /// (`None`) left as it is. `most`: how far beyond the level it may be.
    fn judge(
        &self,
        stretch: &Stretch<'_>,
        bridge: Bridge,
        nodes: &[Node],
        radius: f64,
        most: f64,
    ) -> Option<Arc> {
        let piece = stretch.piece;
        let sweep = bridge.sweep;
        // How far beyond the level the arc is, at the most: across the
        // point the level comes to, where the distance from the old hem
        // has its peak. Looked for among the points of the arc and half
        // way between them, then closed in on by thirds.
        let beyond = |turn: f64| self.distance(piece, stretch.run, bridge.at(turn)) - stretch.mm;
        let steps = 2 * arc_steps(sweep, nodes);
        let (mut most_at, mut furthest, mut nearest) = (0, 0.0, 0.0);
        for step in 1..steps {
            let is = beyond(arc_turn(sweep, step, steps));
            nearest = is.min(nearest);
            if is > furthest {
                (most_at, furthest) = (step, is);
            }
        }
        // Two discs with something between them that comes out of their
        // bridge: the points of the hem did not show it. Left as it is.
        if nearest < -HEM_CHORD_TOL_MM {
            return None;
        }
        let mut low = arc_turn(sweep, most_at.saturating_sub(1), steps);
        let mut high = arc_turn(sweep, (most_at + 1).min(steps), steps);
        for _ in 0..HEM_ROUND_HALVINGS {
            let third = (high - low) / 3.0;
            let (a, b) = (beyond(low + third), beyond(high - third));
            furthest = furthest.max(a).max(b);
            if a < b {
                low += third;
            } else {
                high -= third;
            }
        }
        // Between two discs the bridge is a line, from one to the other.
        let (from, to) = bridge.line();
        for t in HEM_PROBES {
            let is = self.distance(piece, stretch.run, from.lerp(to, t)) - stretch.mm;
            (nearest, furthest) = (nearest.min(is), furthest.max(is));
        }
        if nearest < -HEM_CHORD_TOL_MM {
            return None;
        }
        let beyond = furthest;
        if beyond > most * (1.0 - HEM_ROUND_MARGIN) {
            let less = 0.9 * radius * most / beyond;
            return (less >= HEM_ROUND_RADIUS_MIN_MM).then_some(Arc::Smaller(less));
        }
        Some(Arc::Round(bridge))
    }

    /// Writes to `out` the part of `bridge` between the turns `start` and
    /// `stop` from its first end, which closes the hollow of nodes
    /// `k..past`: its two ends if `ends` says so (not an end on a fold,
    /// which is a node already), a point for each turn of
    /// [`HEM_ROUND_TURN`], and on it the points of the old hem that were in
    /// the hollow, in their order.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn draw(
        nodes: &[Node],
        [on, k, past]: [usize; 3],
        bridge: &Bridge,
        [start, stop]: [f64; 2],
        ends: [bool; 2],
        out: &mut Vec<Node>,
    ) {
        let (first, last, sweep) = (bridge.first, bridge.last, stop - start);
        let old = |node: &Node| node.is_old();
        let olds = nodes[k..past].iter().filter(|node| old(node)).count();
        let steps = arc_steps(sweep, &nodes[k..past]);
        let begun = out.len();
        let mut group = (nodes[on].edge, nodes[on].seg);
        let leads = ends[0] && first.share > nodes[on].share;
        if leads {
            out.push(Node {
                at: first.at,
                edge: group.0,
                seg: group.1,
                share: first.share,
            });
        }
        // The points of the old hem in the hollow take the places of the
        // arc nearest to where they were, in order.
        let mut next = k;
        let mut taken = 0;
        let coming = |next: &mut usize| {
            while *next < past && !old(&nodes[*next]) {
                *next += 1;
            }
            (*next < past).then(|| {
                let share = (bridge.turn_of(nodes[*next].at) - start) / sweep;
                (share * steps as f64).round().max(0.0) as usize
            })
        };
        let mut wanted = coming(&mut next);
        for step in 1..steps {
            let at = bridge.at(start + arc_turn(sweep, step, steps));
            // The places left are as many as the points still to come.
            let must = steps - step <= olds - taken;
            if wanted.is_some_and(|slot| slot <= step || must) {
                group = (nodes[next].edge, nodes[next].seg);
                out.push(Node {
                    at,
                    edge: group.0,
                    seg: group.1,
                    share: 0.0,
                });
                taken += 1;
                next += 1;
                wanted = coming(&mut next);
            } else {
                // Its share is given below.
                out.push(Node {
                    at,
                    edge: group.0,
                    seg: group.1,
                    share: f64::NAN,
                });
            }
        }
        let closing = &nodes[past - 1];
        let upper = if nodes[past].seg == closing.seg {
            nodes[past].share
        } else {
            1.0
        };
        if ends[1] && last.share < upper {
            out.push(Node {
                at: last.at,
                edge: closing.edge,
                seg: closing.seg,
                share: last.share,
            });
        }
        // The shares of the points of the arc: evenly between the points
        // that have one, segment by segment.
        let mut low = if leads { first.share } else { nodes[on].share };
        let mut at = begun;
        while at < out.len() {
            if !out[at].share.is_nan() {
                low = out[at].share;
                at += 1;
                continue;
            }
            let mut end = at;
            while end < out.len() && out[end].share.is_nan() {
                end += 1;
            }
            // As far as the next point that has a share, or the end of the
            // segment if that is a point of the old hem.
            let next = out.get(end).unwrap_or(&nodes[past]);
            let here = out.get(end).is_some() || nodes[past].seg == closing.seg;
            let high = if here && !next.is_old() {
                next.share
            } else {
                1.0
            };
            let gaps = (end - at + 1) as f64;
            for (n, node) in out[at..end].iter_mut().enumerate() {
                node.share = low + (high - low) * (n + 1) as f64 / gaps;
            }
            at = end;
        }
    }

    /// Where the point at the share `share` of the segment `span` of the
    /// old hem goes: along the direction of its place in the run, as far
    /// as the level there. `None` if it has no direction.
    fn place(&self, stretch: &Stretch<'_>, span: &Span, share: f64) -> Option<DVec2> {
        let along = span.along + share * span.len;
        let dir = self.direction_at(stretch.run, along)?;
        let from = span.from.lerp(span.to, share);
        let length = self.reach(
            stretch.piece,
            stretch.run,
            from,
            dir,
            stretch.mm,
            stretch.level(along),
        );
        Some(from + length * dir)
    }

    /// Adds to `out`, in the order of the hem, the points the new hem
    /// needs between `ends`, two points of it given with the shares of
    /// `span` they come from: none if the chord between them is at its
    /// level, to [`HEM_CHORD_TOL_MM`], where it is asked
    /// ([`HEM_PROBES`]); else the point half way between the two shares,
    /// and what the two halves need, `depth` times at most and down to
    /// chords of [`HEM_STEP_MIN_MM`].
    fn refine(
        &self,
        stretch: &Stretch<'_>,
        span: &Span,
        ends: [(f64, DVec2); 2],
        depth: u32,
        out: &mut Vec<DVec2>,
        shares: &mut Vec<f64>,
    ) {
        let [(s0, a), (s1, b)] = ends;
        if depth == 0 || a.distance_squared(b) < HEM_STEP_MIN_MM * HEM_STEP_MIN_MM {
            return;
        }
        let level = HEM_PROBES.iter().all(|&t| {
            let along = span.along + (s0 + (s1 - s0) * t) * span.len;
            let is = self.distance(stretch.piece, stretch.run, a.lerp(b, t));
            (is - stretch.level(along)).abs() <= HEM_CHORD_TOL_MM
        });
        if level {
            return;
        }
        let half = s0.midpoint(s1);
        let Some(mid) = self.place(stretch, span, half) else {
            return;
        };
        self.refine(
            stretch,
            span,
            [(s0, a), (half, mid)],
            depth - 1,
            out,
            shares,
        );
        out.push(mid);
        shares.push(half);
        self.refine(
            stretch,
            span,
            [(half, mid), (s1, b)],
            depth - 1,
            out,
            shares,
        );
    }

    /// Distance of `p` from the hems of run `run` as they were, mm.
    fn distance(&self, piece: &PatternPiece, run: u32, p: DVec2) -> f64 {
        self.nearest(piece, run, p).0
    }

    /// Distance of `p` from the hems of run `run` as they were, mm, and
    /// the point of them nearest to it.
    ///
    /// Where the run ends on a fold the hems go on beyond it, turned over:
    /// the distance of `p` from the hems turned over is that of `p` turned
    /// over from the hems.
    fn nearest(&self, piece: &PatternPiece, run: u32, p: DVec2) -> (f64, DVec2) {
        let mut best = self.nearest_half(piece, run, p);
        let folds = self
            .runs
            .get(run as usize)
            .map_or([None; 2], |run| run.fold);
        for mirror in folds.into_iter().flatten() {
            let (from, foot) = self.nearest_half(piece, run, mirror.reflect(p));
            if from < best.0 {
                best = (from, mirror.reflect(foot));
            }
        }
        best
    }

    /// Distance of `p` from the hems of run `run` of the piece itself, and
    /// the point of them nearest to it.
    fn nearest_half(&self, piece: &PatternPiece, run: u32, p: DVec2) -> (f64, DVec2) {
        let ring = piece.points.len() - 1;
        let mut nearest = f64::INFINITY;
        let mut foot = p;
        for (e, edge) in piece.edges.iter().enumerate() {
            if self.role[e] != Role::Hem || self.run_of[edge.line.start as usize % ring] != run {
                continue;
            }
            for pair in piece.edge_points(e).windows(2) {
                let along = pair[1] - pair[0];
                let length = along.length_squared();
                let t = if length > 0.0 {
                    ((p - pair[0]).dot(along) / length).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let at = pair[0] + t * along;
                let apart = at.distance_squared(p);
                if apart < nearest {
                    (nearest, foot) = (apart, at);
                }
            }
        }
        (nearest.sqrt(), foot)
    }

    /// How far from `from` along `dir` the hems of run `run` are `level`
    /// mm away: `mm` if they are there, to [`HEM_LEVEL_TOL_MM`]; at most
    /// [`HEM_REACH_MAX`] times `mm`.
    ///
    /// The distance from the hem grows along a direction that leaves it, so
    /// the place is bracketed (between the hem and `mm` if `mm` is beyond
    /// the level, else from `mm` on by steps of a quarter) and found by
    /// false position in its Illinois variant (Dowell and Jarratt, "A
    /// modified regula falsi method for computing the root of an
    /// equation", BIT 11, 1971): the end kept twice in a row counts half,
    /// which keeps the step from stalling on a distance that is convex
    /// along the direction. Sums, products, quotients and square roots
    /// alone: no trigonometry beyond that of the direction.
    fn reach(
        &self,
        piece: &PatternPiece,
        run: u32,
        from: DVec2,
        dir: DVec2,
        mm: f64,
        level: f64,
    ) -> f64 {
        let over = |length: f64| self.distance(piece, run, from + length * dir) - level;
        let at_mm = over(mm);
        if at_mm.abs() <= HEM_LEVEL_TOL_MM {
            return mm;
        }
        let (mut near, mut far) = ([0.0, -level], [mm, at_mm]);
        if at_mm < 0.0 {
            let most = HEM_REACH_MAX * mm;
            near = far;
            while far[1] < 0.0 && far[0] < most {
                near = far;
                let length = (1.25 * far[0]).min(most);
                far = [length, over(length)];
            }
            if far[1] < 0.0 {
                // The direction runs along the hem more than away from it.
                return most;
            }
        }
        // `near` is short of the level, `far` is at it or beyond.
        let mut kept = 0_i8;
        for _ in 0..HEM_LEVEL_STEPS {
            let width = far[0] - near[0];
            let mut length = far[0] - far[1] * width / (far[1] - near[1]);
            if !(length > near[0] && length < far[0]) {
                length = near[0] + 0.5 * width;
            }
            let at = over(length);
            if at.abs() <= HEM_LEVEL_TOL_MM || width <= HEM_LEVEL_TOL_MM {
                return length;
            }
            if at < 0.0 {
                near = [length, at];
                if kept == 1 {
                    far[1] *= 0.5;
                }
                kept = 1;
            } else {
                far = [length, at];
                if kept == -1 {
                    near[1] *= 0.5;
                }
                kept = -1;
            }
        }
        near[0] + 0.5 * (far[0] - near[0])
    }

    /// Adds a point of the new outline.
    fn push(&mut self, point: DVec2, rim: u32) -> u32 {
        self.points.push(point);
        self.rim_at.push(rim);
        small(self.points.len() - 1)
    }

    /// Writes the new outline: points, rim vertices, where every edge
    /// starts, lengths, welds.
    fn rebuild(&mut self, piece: &PatternPiece, done: &mut HemDrop) {
        let (points, edges) = (&piece.points, &piece.edges);
        let count = edges.len();
        let ring = points.len() - 1;
        self.points.clear();
        self.rim_at.clear();
        self.first.clear();
        self.len.clear();
        self.at.clear();
        self.at.resize(ring, [NONE; 2]);
        for (e, edge) in edges.iter().enumerate() {
            let (start, end) = (edge.line.start as usize, edge.line.end as usize - 1);
            self.first.push(small(self.points.len()));
            if self.role[e] == Role::Hem {
                let mut len = 0.0;
                for q in start..end {
                    let mut from = self.moved[q % ring];
                    self.at[q % ring][1] = self.push(from, piece.rim_at[q]);
                    let [begin, finish] = self.extra_of[q % ring];
                    for k in begin as usize..finish as usize {
                        let point = self.extra[k];
                        let rim = rim_of(piece, e, q, self.extra_share[k]);
                        self.push(point, rim);
                        len += from.distance(point);
                        from = point;
                    }
                    len += from.distance(self.moved[(q + 1) % ring]);
                }
                self.len.push(len);
                continue;
            }
            let lead = self.role[(e + count - 1) % count] == Role::Hem;
            let tail = self.role[(e + 1) % count] == Role::Hem;
            let mut len = edge.len_mm;
            if lead {
                // The new end first, then the old one: the prolongation.
                self.at[start % ring][1] = self.push(self.moved[start % ring], piece.rim_at[start]);
                len += self.moved[start % ring].distance(points[start]);
            }
            let line = points.iter().zip(&piece.rim_at).enumerate();
            for (q, (&point, &rim)) in line.take(end).skip(start) {
                self.at[q % ring][0] = self.push(point, rim);
            }
            if tail {
                // The old end; the new one is the first point of the hem.
                self.at[end % ring][0] = self.push(points[end], piece.rim_at[end]);
                len += points[end].distance(self.moved[end % ring]);
            }
            self.len.push(len);
            let ends = u32::from(lead) + u32::from(tail);
            done.prolonged += ends;
            if edge.kind == RimKind::Dart && self.role[e] == Role::Other {
                done.lone_lips += ends;
            }
        }
        // Closed: the first point again.
        let first = self.points[0];
        let closing = self.push(first, piece.rim_at[ring]);
        self.first.push(closing);
        // The welds follow the copies that stay; where both ends of a
        // welded mouth went down by the same vector, the new ends are
        // welded too.
        self.welds.clear();
        for &[a, b] in &piece.welds {
            let [a, b] = [self.at[a as usize], self.at[b as usize]];
            let stays = |at: [u32; 2]| if at[0] == NONE { at[1] } else { at[0] };
            let (one, other) = (stays(a), stays(b));
            self.welds.push([one.min(other), one.max(other)]);
            let both = a[0] != NONE && b[0] != NONE && a[1] != NONE && b[1] != NONE;
            if both && self.points[a[1] as usize] == self.points[b[1] as usize] {
                self.welds.push([a[1].min(b[1]), a[1].max(b[1])]);
            }
        }
        self.welds.sort_unstable();
    }

    /// How far the sides that arrive at the hem are from parallel, degrees,
    /// above 0 where they come together: for the last drop, also one that
    /// was refused because it crosses. `None` with several runs of hems,
    /// which have a turn each.
    pub(crate) fn converging_deg(&self) -> Option<f64> {
        let [run] = &self.runs[..] else {
            return None;
        };
        let [before, after] = run.dir;
        // Both point down, within 60° of the grain; the outline comes down
        // the side before the hem, on the left, and goes up the one after.
        Some(before.perp_dot(after).atan2(before.dot(after)).to_degrees())
    }

    /// The length of the hems of the last drop as a share of what it was on
    /// `piece`, the outline before it.
    pub(crate) fn hem_share(&self, piece: &PatternPiece) -> f64 {
        let hems = || (0..piece.edges.len()).filter(|&e| self.role[e] == Role::Hem);
        let was: f64 = hems().map(|e| piece.edges[e].len_mm).sum();
        hems().map(|e| self.len[e]).sum::<f64>() / was
    }

    /// The length on `piece` of the edges that were the hems of the last drop,
    /// mm.
    pub(crate) fn hems_mm(&self, piece: &PatternPiece) -> f64 {
        let hems = (self.role.iter().zip(&piece.edges)).filter(|(role, _)| **role == Role::Hem);
        hems.map(|(_, edge)| edge.len_mm).sum()
    }

    /// Copies the new outline into the piece: the one the last drop was
    /// asked of, or a copy of it.
    pub(crate) fn commit(&mut self, piece: &mut PatternPiece) {
        piece.points.clear();
        piece.points.extend_from_slice(&self.points);
        piece.rim_at.clear();
        piece.rim_at.extend_from_slice(&self.rim_at);
        for (e, edge) in piece.edges.iter_mut().enumerate() {
            edge.line = self.first[e]..self.first[e + 1] + 1;
            edge.len_mm = self.len[e];
        }
        piece.welds.clear();
        piece.welds.extend_from_slice(&self.welds);
        let mut low = DVec2::INFINITY;
        let mut high = DVec2::NEG_INFINITY;
        for point in &piece.points {
            low = low.min(*point);
            high = high.max(*point);
        }
        piece.bbox = [low, high];
        if piece.contact != Contact::Crossing {
            piece.contact = if piece.welds.is_empty() {
                Contact::None
            } else {
                Contact::Welded
            };
        }
    }
}

// ---------------------------------------------------------------------------
// The check: the rules of the outline, on `points` and `welds`
// ---------------------------------------------------------------------------

/// The points of the new outline as a ring, the closing point left out.
#[derive(Clone, Copy)]
struct Ring<'a> {
    points: &'a [DVec2],
    partner: &'a [u32],
    count: u32,
}

impl Ring<'_> {
    fn at(self, q: u32) -> DVec2 {
        self.points[(q % self.count) as usize]
    }

    /// The point welded to point `q`, or `NONE`.
    fn partner(self, q: u32) -> u32 {
        self.partner[(q % self.count) as usize]
    }
}

impl HemWorkspace {
    /// Whether the outline in `points`, with `welds`, touches itself: the
    /// three checks of the outline (M2-T16), with the same exact
    /// predicates.
    fn contact(&mut self) -> Contact {
        let count = self.points.len().saturating_sub(1);
        if count < 3 {
            return Contact::Crossing;
        }
        self.partner.clear();
        self.partner.resize(count, NONE);
        for &[a, b] in &self.welds {
            let (Some(&NONE), Some(&NONE)) =
                (self.partner.get(a as usize), self.partner.get(b as usize))
            else {
                return Contact::Crossing;
            };
            self.partner[a as usize] = b;
            self.partner[b as usize] = a;
        }
        let ring = Ring {
            points: &self.points[..count],
            partner: &self.partner,
            count: small(count),
        };
        let fine = neighbours_fine(ring) && pairs_fine(ring, &mut self.order) && welds_fine(ring);
        match (fine, self.welds.is_empty()) {
            (false, _) => Contact::Crossing,
            (true, false) => Contact::Welded,
            (true, true) => Contact::None,
        }
    }
}

/// Neighbours share an end, and must not fold back on each other, unless
/// they are the two lips of a dart closed on each other at its apex.
fn neighbours_fine(ring: Ring<'_>) -> bool {
    (0..ring.count).all(|q| {
        let closed = ring.partner(q) == (q + 2) % ring.count;
        closed || !folded(ring.at(q + 1), ring.at(q), ring.at(q + 2))
    })
}

/// Every pair of segments that are not neighbours: they may meet only at a
/// weld. A sweep along x: a segment can only meet those that start before
/// it ends.
fn pairs_fine(ring: Ring<'_>, order: &mut Vec<u32>) -> bool {
    let min_x = |q: u32| ring.at(q).x.min(ring.at(q + 1).x);
    order.clear();
    order.extend(0..ring.count);
    order.sort_unstable_by(|&a, &b| min_x(a).total_cmp(&min_x(b)).then(a.cmp(&b)));
    for first in 0..order.len() {
        let one = order[first];
        let [from, to] = [ring.at(one), ring.at(one + 1)];
        let (right, low, high) = (from.x.max(to.x), from.y.min(to.y), from.y.max(to.y));
        for &other in &order[first + 1..] {
            let [start, end] = [ring.at(other), ring.at(other + 1)];
            if start.x.min(end.x) > right {
                break;
            }
            if start.y.min(end.y) > high || start.y.max(end.y) < low {
                continue;
            }
            let apart = one.abs_diff(other);
            if apart == 1 || apart == ring.count - 1 || !segments_meet(from, to, start, end) {
                continue;
            }
            // Meeting at a weld is what a weld is; anything more is not.
            // `joint`: the welded point, and the other end of each of the
            // two segments.
            let mut shared = 0;
            let mut joint = [from, to, end];
            let next = (other + 1) % ring.count;
            for (p, here, there) in [(one, from, to), ((one + 1) % ring.count, to, from)] {
                for (r, beyond) in [(other, end), (next, start)] {
                    if ring.partner(p) == r {
                        shared += 1;
                        joint = [here, there, beyond];
                    }
                }
            }
            let allowed = match shared {
                0 => false,
                1 => !folded(joint[0], joint[1], joint[2]),
                _ => true,
            };
            if !allowed {
                return false;
            }
        }
    }
    true
}

/// At a weld the outline passes twice through one point: the two passes
/// must not cross. Along a dart closed for a stretch the side is asked
/// where the lips part, at both ends, and must be the same.
fn welds_fine(ring: Ring<'_>) -> bool {
    let count = ring.count;
    let mut pending = None;
    for q in 0..count {
        let r = ring.partner(q);
        if r == NONE || r < q {
            continue;
        }
        let (before, after) = ((q + count - 1) % count, (q + 1) % count);
        let (r_before, r_after) = ((r + count - 1) % count, (r + 1) % count);
        let pass = [ring.at(before), ring.at(q), ring.at(after)];
        let leaves = if ring.partner(before) == r_after {
            Some(None)
        } else {
            side(pass, ring.at(r_after)).map(Some)
        };
        let arrives = if r_before == after || ring.partner(after) == r_before {
            Some(None)
        } else {
            side(pass, ring.at(r_before)).map(Some)
        };
        if leaves != Some(None) {
            // Not the continuation of a closed stretch.
            pending = None;
        }
        let fine = match (leaves, arrives) {
            (Some(Some(x)), Some(Some(y))) => x == y,
            (Some(Some(x)), Some(None)) => {
                pending = Some(x);
                true
            }
            (Some(None), Some(Some(y))) => pending.take().is_none_or(|x| x == y),
            (Some(None), Some(None)) => true,
            _ => false,
        };
        if !fine {
            return false;
        }
    }
    true
}

/// Whether the segments `joint → a` and `joint → b` lie on each other for
/// a stretch: in line, on the same side of `joint`. Exact. A segment with
/// no length counts as folded.
fn folded(joint: DVec2, a: DVec2, b: DVec2) -> bool {
    if orient2d(joint, a, b) != 0.0 {
        return false;
    }
    // In line: compare along an axis on which `a` is away from `joint`.
    let same_side = |a: f64, b: f64, joint: f64| {
        if a < joint {
            Some(b < joint)
        } else if a > joint {
            Some(b > joint)
        } else {
            None
        }
    };
    same_side(a.x, b.x, joint.x)
        .or_else(|| same_side(a.y, b.y, joint.y))
        .unwrap_or(true)
}

/// On which side of the path `pass[0] → pass[1] → pass[2]` the point `p`
/// is, seen from the corner `pass[1]`: `true` on the left. `None` if it is
/// on the path, or the path folds back on itself. Exact.
fn side(pass: [DVec2; 3], p: DVec2) -> Option<bool> {
    let [a, m, b] = pass;
    let (first, second) = (orient2d(a, m, p), orient2d(m, b, p));
    let turn = orient2d(a, m, b);
    if turn > 0.0 {
        if first > 0.0 && second > 0.0 {
            Some(true)
        } else if first < 0.0 || second < 0.0 {
            Some(false)
        } else {
            None
        }
    } else if turn < 0.0 {
        if first < 0.0 && second < 0.0 {
            Some(false)
        } else if first > 0.0 || second > 0.0 {
            Some(true)
        } else {
            None
        }
    } else if folded(m, a, b) || first == 0.0 {
        None
    } else {
        Some(first > 0.0)
    }
}

/// Whether the closed segments `ab` and `cd` have a point in common. Exact.
fn segments_meet(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let (o1, o2) = (orient2d(a, b, c), orient2d(a, b, d));
    let (o3, o4) = (orient2d(c, d, a), orient2d(c, d, b));
    let opposite = |p: f64, q: f64| (p > 0.0 && q < 0.0) || (p < 0.0 && q > 0.0);
    if opposite(o1, o2) && opposite(o3, o4) {
        return true;
    }
    // A point in line with a segment is on it when it is in its box.
    let within = |p: DVec2, q: DVec2, r: DVec2| {
        r.x >= p.x.min(q.x) && r.x <= p.x.max(q.x) && r.y >= p.y.min(q.y) && r.y <= p.y.max(q.y)
    };
    (o1 == 0.0 && within(a, b, c))
        || (o2 == 0.0 && within(a, b, d))
        || (o3 == 0.0 && within(c, d, a))
        || (o4 == 0.0 && within(c, d, b))
}
