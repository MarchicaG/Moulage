//! "Can it be put on?" (M8-T04, `docs/plans/M8.md` §3.1): whether the garment on the table lets
//! the body in, from which side, and which seam to open if it does not.
//!
//! [`check`] reads the pattern as printed, the cut of the body and the rings of free border
//! ([`mou_pattern::rings`]) and gives an [`Entry`]. Derived data: never in the file.
//!
//! # The rule
//!
//! One way in is enough. What must pass where:
//!
//! - **By the feet** ([`Way::Feet`]): whatever is worn at the hips or above lets the hips
//!   through (at the bust and above, the larger of hips and bust); a leg, the foot.
//! - **Over the head** ([`Way::Head`]): the neckline lets the head through; what is worn at
//!   the bust or below, the bust; what is worn more than [`BELOW_HIPS_MM`] below the hips, the
//!   hips too. Not with a leg: the legs are joined at the fork.
//!   And whatever is worn under the armpits goes over the **shoulders** first. Their girth is
//!   reckoned from the bust and of hanging arms, which can go in one at a time: up to
//!   [`SHOULDERS_SHORT_MM`] short the way is just enough, beyond that it is shut. A garment with
//!   bare shoulders has no holes for the arms, which go through it together with the rest: over
//!   the head it is just enough at best.
//! - **Undone** ([`Way::Undone`]): an opening goes from the border at the top to the border
//!   at the bottom, so the trunk asks for nothing.
//! - Always: sleeves and armholes let the hand through.
//!
//! The room of a place is the girth of the garment less what goes through. Under
//! [`NO_ROOM_MM`] it does not pass, up to [`JUST_ROOM_MM`] it is just enough; a way is worth
//! its tightest place. The way with the best verdict is named; between equals undone, then the
//! feet if the shoulders are bare or are what holds the garment over the head, or if the neckline opens
//! (a dress with a zip down to the hips is stepped into), else the head.
//!
//! # What a ring goes round
//!
//! The regions of the cut that are not of the garment, joined across the arcs between them
//! (union-find, Tarjan 1975), are the **bare parts** of the body, and a ring of border goes
//! round the part on its other side. The part is known by the tips it holds: the head alone
//! is a neckline; head and one hand, a garment on one shoulder; head and hands, the top of a
//! skirt; both feet, a hem; one foot, a leg; one hand, a sleeve or an armhole. No tip: a
//! hole, which is no way in. Anything else is half a garment.
//!
//! With the mirror the cut has the lines on the left half only: the right half is one region,
//! which is left out. A part that touches it goes on across the middle and holds the mirror
//! images of its tips; any other is there twice.
//!
//! # Sections
//!
//! Between the borders the girth is measured every [`LEVEL_MM`] and at bust, waist and hips:
//! the triangles of the pieces are cut at that level **on the body** and the segments
//! measured **on the pattern**. A level curve is at least as long as the shortest loop there,
//! so this never makes a garment tighter than it is. A level crossed by a free border does
//! not go all round and is left out. The forearm is cut across the line from elbow to wrist.
//! Above the armpit there are no sections. Below the crotch each leg has its own, against the
//! foot; a garment without legs is one ring down to the ground, and what is asked of it there is
//! what is asked of the trunk: narrow at the knee, the hips do not come out over the head.
//!
//! # Fans, gathers and lengthened hems
//!
//! No point of an opened edge is tied to the mesh of the piece. A slit of
//! [`mou_pattern::spread`] turns about its hinge on the far side, so what it adds grows in
//! proportion to the distance from there: a section has that share of what the edge gained. A
//! gathered edge is all let out a little way from its seam, and nothing is said within
//! [`GATHER_MM`] of it. A lengthened hem hangs straight down: its girth goes evenly from the
//! line traced to the border.
//!
//! This is the one number that is reckoned, not read. So it has a bound: the section with
//! **all** that the piece gained, but near the hinges, where it cannot be more than the turn of the
//! piece makes of so short a way ([`Gain::at`]). A place that stops the garment as reckoned but not at the
//! bound stops nothing, and the check is silent ([`Silence::Unsure`]), but for the zip with which the
//! wearer surely gets in, if there is one ([`Entry::remedy`]).
//!
//! # Worn
//!
//! What is put on must also be **round** the body where it stays, and there an opening is of no help:
//! a zip is closed again. The pieces are cut on the body, so only what was let down under the line can
//! be too narrow: between the line and the hem the garment is never more than [`NO_ROOM_MM`] short of
//! the trunk at that height ([`TrunkGirths`]; from the waist down no more than the hips by the tape, the
//! measure the garment is made for), whatever the way in, or it is a "no" ([`Entry::hem_short`]). A slit
//! that starts from the hem stays open, and nothing is asked beside it.
//!
//! # Openings
//!
//! An opening `L` long that reaches a border makes its ring `2 L` longer; a section it crosses
//! gains twice the length from there to the stop. One that goes from border to border takes
//! the limit off all it crosses. So opening more never turns a "yes" into a "no". A centre open
//! above and below and sewn between is two openings.
//!
//! A **waistband** opens in one place, at the longest opening that reaches its border
//! ([`BandStart::before`], the rule of `scene::bands`), and is sewn over the others, which open
//! nothing there. So a shorter zip more never turns a "yes" into a "no".
//!
//! A **cuff** (M10) opens where [`cuff_opening`] left the seam of the sleeve open and nowhere else:
//! any other opening there is sewn into it. A sleeve the garment has twice is open on both sides,
//! unlike a seam with a zip. No zip proposed takes its place.
//!
//! # What is proposed with a "no"
//!
//! One zip, on the seam where it is enough ([`Entry::remedy`]). If there is none, one more beside
//! the zips that stay; if that is not enough either, two ([`Entry::also`]): a bodice with both
//! centres on the fold is tight at the neck and at the waist, and no seam goes from one to the
//! other. If two are not enough, what to widen and by how much ([`Entry::widen`]) so that they, or
//! fewer ([`Entry::widen_zips`]), are.
//!
//! None starts from a hem ([`Entry::hems`]), where no body goes in: the side of a dress with sleeves
//! opens from under the arm down.
//!
//! # When it is silent
//!
//! A wrong "no" does more harm than none ([`Verdict::Unknown`], with a [`Silence`]): pieces
//! still to be flattened, borders that do not close, half a garment, two garments at once. A
//! knit never gets a "no" but [`Verdict::Stretch`]: no measure of its stretch is known. The
//! border over the head and one shoulder has no measure either: it stops nothing by itself,
//! and [`Entry::one_shoulder`] says so.
//!
//! Nothing is allocated once the buffers have grown.

use std::f64::consts::TAU;

use glam::{DVec2, DVec3};
use mou_io::pdf::Opening;
use mou_mesh::FaceId;
use mou_mesh::VertexId;
use mou_mesh::body::passage::ADULT_SHOULDERS_SD_MM;
use mou_mesh::body::zones::FaceZone;
use mou_mesh::body::{PassageGirths, PassageWorkspace, TrunkGirths, passage_girths};
use mou_mesh::cut::CutMesh;
use mou_pattern::hem::prolonged_mm;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::piece::{PieceMesh, RimKind};
use mou_pattern::rings::{Place as RingPlace, RingEdge, Rings};
use mou_pattern::seams::{Seam, SeamKind, SeamSide, SeamTable};
use mou_pattern::sheet::{CentreSide, PrintCentre};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::bands::{BandSet, BandStart, GarmentCuff, StartKind};
use super::body::BodyScene;
use super::closures::{CLOSURE_CLEAR_MM, ClosureSet};
use super::elastics::ElasticAt;
use crate::closures::{CLOSURE_STEP_MM, ClosureFrom, ClosureKind};
use crate::lines::CurveId;
use crate::refs::{LandmarkKey, RefLineKey};
use crate::update::ClosurePlace;

/// Under this room, mm, it does not pass (M8 §3.1; to be confirmed on cloth).
pub const NO_ROOM_MM: f64 = -10.0;
/// Up to this room, mm, it is just enough (M8 §3.1; to be confirmed on cloth).
pub const JUST_ROOM_MM: f64 = 20.0;
/// A garment narrower than the shoulders by more than this does not go over them, mm: two
/// standard deviations of that girth.
pub const SHOULDERS_SHORT_MM: f64 = 2.0 * ADULT_SHOULDERS_SD_MM;
/// Distance between the sections, mm.
pub const LEVEL_MM: f64 = 10.0;
/// Over the head, what is worn this far below the hips or more lets the hips through, mm: a
/// skirt without ease is as wide as the hips at the hips, and rests there.
pub const BELOW_HIPS_MM: f64 = 30.0;
/// Within this distance of a gathered edge nothing is said of the fullness, mm.
pub const GATHER_MM: f64 = 15.0;

/// Two heights, or two places along an edge, closer than this are the same, mm.
const SAME_MM: f64 = 0.5;
/// An edge or a section wider than it was by less than this is not opened, mm.
const OPENED_MM: f64 = 1.0;
/// The stretches of one opening follow each other within this, mm of height.
const GAP_MM: f64 = 5.0;
/// The parts of a centre open above and below and sewn between: more than any garment has.
const MAX_STRETCHES: usize = 8;
/// From the ground to the top.
const ALL_HEIGHTS: [f64; 2] = [f64::NEG_INFINITY, f64::INFINITY];
/// Cosine of the turn at which a seam goes on into the next: 60 degrees.
const GOES_ON_COS: f64 = 0.5;
/// Most seams a proposed opening runs along.
const MAX_CHAIN: usize = 6;
/// Most lines a proposed opening is on.
pub const MAX_PARTS: usize = 3;

/// The places there are.
pub const PLACES: usize = 9;

const NONE: u32 = u32::MAX;

// The tips of the body, as bits.
const HEAD: u8 = 1;
const HANDS: [u8; 2] = [2, 4];
const FEET: [u8; 2] = [8, 16];
const BOTH_HANDS: u8 = 6;
const BOTH_FEET: u8 = 24;

/// Whether the body passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EntryVerdict")]
pub enum Verdict {
    Yes,
    /// It passes, or nearly: [`NO_ROOM_MM`] to [`JUST_ROOM_MM`].
    Just,
    /// A knit that would not pass if it did not stretch.
    Stretch,
    No,
    /// Nothing can be said: see [`Entry::silence`].
    Unknown,
}

impl Verdict {
    /// It is known that the wearer gets in.
    pub const fn lets_in(self) -> bool {
        matches!(self, Self::Yes | Self::Just | Self::Stretch)
    }
}

/// How the garment is put on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Feet,
    Head,
    /// Open from the border at the top to the one at the bottom, as a jacket.
    Undone(OpenSide),
}

/// Where the garment opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum OpenSide {
    Back,
    Front,
    /// A seam the garment has on both sides: only the left one opens.
    Left,
    /// A seam the garment has once.
    Line,
}

/// A place of the garment something has to pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EntryPlace")]
pub enum Place {
    Neckline,
    /// The border over the head and one shoulder.
    Top,
    Bust,
    Waist,
    Hips,
    Hem,
    Leg,
    Sleeve,
    /// The border of a garment without a sleeve.
    Armhole,
}

/// Why nothing is said.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EntrySilence")]
pub enum Silence {
    /// There is no piece.
    NoPieces,
    /// A piece is still to be flattened, or the body has no measure.
    NotReady,
    /// A border does not close.
    OpenBorder,
    /// The rings do not go round a head, arms and legs: half a garment, or more than one.
    Shape,
    /// It stops the garment as reckoned, not at the bound.
    Unsure,
}

/// A line of the opening proposed: what `Edit::SetClosure` asks.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EntryRemedyPart")]
pub struct RemedyPart {
    pub curve: CurveId,
    pub from: ClosureFrom,
    /// `None`: all of the line, the opening goes on into the next.
    pub mm: Option<f64>,
}

/// The seam to open so that the body passes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Remedy {
    pub side: OpenSide,
    /// How much of it at least, mm, in steps of 10.
    pub mm: f64,
    /// The seam it starts along: an index into `SeamTable::seams`.
    pub seam: u32,
    /// The lines it is on, from the border.
    pub parts: [Option<RemedyPart>; MAX_PARTS],
}

/// A place to make wider, and by how much.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "EntryWiden")]
pub struct Widen {
    pub at: Place,
    /// What its girth is short of, mm: with so much more, the wearer just passes there.
    pub mm: f64,
}

/// Most borders of [`Entry::finish`]: the top and two armholes.
pub const MAX_FINISH: usize = 3;
/// The borders of a garment that take an elastic: a waist, two sleeves, two legs.
pub const MAX_ELASTICS: usize = 5;

/// A border no hem finishes: a strip or a waistband does, as long as it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FinishBorder {
    /// [`Place::Neckline`], [`Place::Top`], [`Place::Waist`], [`Place::Armhole`], or
    /// [`Place::Bust`]: the top of a garment without shoulders.
    pub at: Place,
    /// Its girth as sewn, without what an opening adds, mm.
    pub mm: f64,
    /// An opening reaches it: it does not go all round.
    pub open: bool,
    /// The ring it is in [`Rings::rings`].
    pub ring: u32,
    /// The edges of the centres left open that end at it, one for each centre: `[piece, edge]`.
    /// One with buttons has a facing of its own there (M8).
    pub centres: [Option<[u32; 2]>; 2],
}

/// A hem let down over a body wider than it is, where it is most short.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HemShort {
    /// Its ring in [`Rings::rings`].
    pub ring: u32,
    /// The girth of the body and of the garment there, mm.
    pub need_mm: f64,
    pub have_mm: f64,
}

/// The answer. See the [module docs](self).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub verdict: Verdict,
    /// The way named; `None` if nothing is said.
    pub way: Option<Way>,
    /// The tightest place of that way, what goes through and the girth there, mm; `None` if
    /// no place asks for anything.
    pub at: Option<Place>,
    pub need_mm: f64,
    pub have_mm: f64,
    /// What goes through there is the shoulders with the arms: `need_mm` is theirs.
    pub shoulders: bool,
    /// The ring of that place in [`Rings::rings`]; `None` for a section.
    pub ring: Option<u32>,
    /// The height of that place on the body, mm, if it is a section of the trunk or of a leg.
    pub section_y: Option<f64>,
    /// With a "no", the seam to open; `None` if no opening is enough. Where it is [`Silence::Unsure`],
    /// the one with which the wearer surely gets in.
    pub remedy: Option<Remedy>,
    /// The second seam to open, where one is not enough; never without [`Self::remedy`].
    pub also: Option<Remedy>,
    /// With a "no" and no remedy, all there is to widen, the most first, for the garment to
    /// let the wearer in with [`Self::widen_zips`] more zips.
    pub widen: [Option<Widen>; PLACES],
    /// How many zips [`Self::widen`] counts on, 0 to 2: as few as leave the least to widen.
    pub widen_zips: u8,
    /// A border goes over the head and one shoulder: there is no measure of that.
    pub one_shoulder: bool,
    /// The hem let down that is narrower than the body it hangs over; `None` for a knit, which
    /// stretches.
    pub hem_short: Option<HemShort>,
    /// With bare shoulders, the room the tightest place leaves by the feet, mm, whatever the way named:
    /// over the head it is just enough at best.
    pub by_feet_mm: Option<f64>,
    /// The garment has no opening at all, neither chosen nor found.
    pub nowhere_open: bool,
    /// The borders to finish with a strip or a waistband, the top first (M8-T06); none if the
    /// borders cannot be told.
    pub finish: [Option<FinishBorder>; MAX_FINISH],
    /// The ends of the sleeves in [`Rings::rings`], where a cuff can go (M10); none as `finish`.
    pub sleeves: [Option<u32>; 2],
    /// The borders in [`Rings::rings`] an elastic can go on (M11), as [`elastic_places`] says them: a
    /// waist, the ends of the sleeves, those of the legs.
    pub elastics: [Option<(u32, ElasticAt)>; MAX_ELASTICS],
    /// The hems in [`Rings::rings`], one or one for each leg: no zip starts there. None as `finish`.
    pub hems: [Option<u32>; 2],
    pub silence: Option<Silence>,
}

impl Entry {
    /// Nothing said, for this reason.
    pub const fn silent(why: Silence) -> Self {
        Self {
            verdict: Verdict::Unknown,
            way: None,
            at: None,
            need_mm: 0.0,
            have_mm: 0.0,
            shoulders: false,
            ring: None,
            section_y: None,
            remedy: None,
            also: None,
            widen: [None; PLACES],
            widen_zips: 0,
            one_shoulder: false,
            hem_short: None,
            by_feet_mm: None,
            nowhere_open: false,
            finish: [None; MAX_FINISH],
            sleeves: [None; 2],
            elastics: [None; MAX_ELASTICS],
            hems: [None; 2],
            silence: Some(why),
        }
    }
}

/// The line a forearm is cut across.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Forearm {
    elbow: DVec3,
    /// Unit, from the elbow to the wrist.
    along: DVec3,
    len: f64,
}

/// A face of the body per tip: they are fixed on the topology, the same at every size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tips {
    head: FaceId,
    /// Left, right.
    hands: [FaceId; 2],
    feet: [FaceId; 2],
}

impl Tips {
    fn of(body: &BodyScene) -> Option<Self> {
        let (topo, neutral) = (body.topology(), &body.asset().neutral);
        // The face of `zone` that is furthest by `far`, on one side of the body.
        let tip = |zone: FaceZone, side: f32, far: fn(glam::Vec3A) -> f32| {
            (0..topo.face_count())
                .map(FaceId)
                .filter(|&f| body.zone(f) == zone)
                .map(|f| {
                    let [a, b, c] = topo.face_vertices(f).map(|v| neutral[v.index()]);
                    (f, (a + b + c) / 3.0)
                })
                .filter(|(_, c)| c.x * side > 0.0)
                .max_by(|a, b| far(a.1).total_cmp(&far(b.1)))
                .map(|(f, _)| f)
        };
        let hand = |side| tip(FaceZone::HAND, side, |p| p.x.abs());
        let foot = |side| tip(FaceZone::FOOT, side, |p| -p.y);
        Some(Self {
            head: tip(FaceZone::HEAD, 1.0, |p| p.y)?,
            hands: [hand(1.0)?, hand(-1.0)?],
            feet: [foot(1.0)?, foot(-1.0)?],
        })
    }
}

/// What [`check`] needs of the body: computed when the body changes, not at every check.
#[derive(Clone, Debug, PartialEq)]
pub struct EntryBody {
    pub girths: PassageGirths,
    /// Heights on the working surface, mm.
    bust_y: f64,
    pub waist_y: f64,
    hips_y: f64,
    crotch_y: f64,
    armpit_y: f64,
    /// Left, right.
    arms: [Forearm; 2],
    tips: Tips,
}

impl EntryBody {
    /// Reads `body`. `None` if it has no head, hands or feet, or a line is missing.
    pub fn of(body: &BodyScene, ws: &mut PassageWorkspace) -> Option<Self> {
        Self::read(body, Tips::of(body)?, ws)
    }

    /// The same body at another size. Allocates nothing once `ws` has been used.
    pub fn resized(&self, body: &BodyScene, ws: &mut PassageWorkspace) -> Option<Self> {
        Self::read(body, self.tips, ws)
    }

    fn read(body: &BodyScene, tips: Tips, ws: &mut PassageWorkspace) -> Option<Self> {
        let height = |key: RefLineKey| {
            let points = body.ref_line(key).points;
            #[expect(clippy::cast_precision_loss, reason = "hundreds of points")]
            let n = points.len() as f64;
            let y = points.iter().map(|p| f64::from(p.y)).sum::<f64>() / n;
            y.is_finite().then_some(y)
        };
        let at = |key: LandmarkKey| body.landmark(key).as_dvec3();
        let arm = |elbow, wrist| {
            let (elbow, wrist) = (at(elbow), at(wrist));
            let along = (wrist - elbow).try_normalize()?;
            Some(Forearm {
                elbow,
                along,
                len: elbow.distance(wrist),
            })
        };
        let armpit = |key| at(key).y;
        Some(Self {
            girths: passage_girths(body.asset(), body.skin_positions(), ws),
            bust_y: height(RefLineKey::Bust)?,
            waist_y: height(RefLineKey::Waist)?,
            hips_y: height(RefLineKey::Hips)?,
            crotch_y: at(LandmarkKey::Crotch).y,
            armpit_y: armpit(LandmarkKey::UnderarmL).min(armpit(LandmarkKey::UnderarmR)),
            arms: [
                arm(LandmarkKey::ElbowL, LandmarkKey::WristL)?,
                arm(LandmarkKey::ElbowR, LandmarkKey::WristR)?,
            ],
            tips,
        })
    }

    /// The part of the trunk nearest to height `y`.
    fn place_at(&self, y: f64) -> Place {
        [
            (Place::Bust, self.bust_y),
            (Place::Waist, self.waist_y),
            (Place::Hips, self.hips_y),
        ]
        .into_iter()
        .min_by(|a, b| (a.1 - y).abs().total_cmp(&(b.1 - y).abs()))
        .map_or(Place::Waist, |p| p.0)
    }

    /// The same for a section of a garment without legs, which goes on below the trunk.
    fn section_at(&self, y: f64) -> Place {
        if y < self.crotch_y {
            Place::Hem
        } else {
            self.place_at(y)
        }
    }

    /// What passes, by the feet, what is worn at height `y` of the trunk, mm; 0 for nothing.
    fn by_feet(&self, y: f64) -> f64 {
        if y >= self.bust_y - SAME_MM {
            self.girths
                .hips
                .needed_mm()
                .max(self.girths.bust.needed_mm())
        } else if y >= self.hips_y - SAME_MM {
            self.girths.hips.needed_mm()
        } else if y < self.crotch_y {
            self.girths.foot.needed_mm()
        } else {
            0.0
        }
    }

    /// The same over the head, but for the shoulders ([`Tally::over`]).
    fn by_head(&self, y: f64) -> f64 {
        if y < self.hips_y - BELOW_HIPS_MM {
            self.girths
                .hips
                .needed_mm()
                .max(self.girths.bust.needed_mm())
        } else if y <= self.bust_y + SAME_MM {
            self.girths.bust.needed_mm()
        } else {
            0.0
        }
    }

    /// What is worn at height `y` of `trunk` goes round, mm; `None` off it.
    fn round_at(&self, trunk: &TrunkGirths, y: f64) -> Option<f64> {
        let tape = trunk.at(y)?;
        Some(if y < self.waist_y {
            tape.min(self.girths.hips.needed_mm())
        } else {
            tape
        })
    }

    fn is_whole(&self) -> bool {
        let g = &self.girths;
        [g.head, g.hand, g.foot, g.bust, g.shoulders, g.hips]
            .iter()
            .all(|g| g.needed_mm().is_finite())
    }
}

/// A piece of the garment, in the order of the seam table.
#[derive(Clone, Copy)]
pub struct EntryPiece<'a> {
    /// Its region of the cut.
    pub region: u32,
    pub mesh: &'a PieceMesh,
    /// Its vertices on the body and on the pattern.
    pub pos: &'a [DVec3],
    pub uv: &'a [DVec2],
    /// The outline as traced, then lengthened by the hems, then opened: as printed.
    pub outline: &'a PatternPiece,
    pub hemmed: &'a PatternPiece,
    pub opened: &'a PatternPiece,
    /// What its edges on the centre are, one per edge, or empty.
    pub centre: &'a [Option<PrintCentre>],
    /// Per edge the ratio a free edge is gathered by, or empty, as [`Rings`] was given.
    pub gather: &'a [f64],
}

/// A stretch of an edge that stays open, mm along the printed edge from its first point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpenSpan {
    pub piece: u32,
    pub edge: u32,
    pub mm: [f64; 2],
}

/// The openings of a garment: each on one side, along one or more edges. A seam is given by one
/// of its two sides.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntryOpenings {
    list: Vec<Listed>,
    spans: Vec<OpenSpan>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Listed {
    side: OpenSide,
    /// The end of its spans.
    end: u32,
    /// Both its ends are open.
    ends_open: bool,
    kind: Opens,
    /// On the mirrored copy of its pieces.
    copy: bool,
}

/// What keeps an opening open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opens {
    /// A zip, or a centre left open.
    Closure,
    /// Found by itself: any zip takes its place.
    Found,
    /// Nothing: a slit.
    Slit,
    /// The button of a cuff: the end of the seam of a sleeve (M10).
    Cuff,
}

impl EntryOpenings {
    pub fn clear(&mut self) {
        self.list.clear();
        self.spans.clear();
    }

    /// Whether the garment opens nowhere: the ends of its sleeves are not counted.
    pub fn is_empty(&self) -> bool {
        self.list.iter().all(|o| o.kind == Opens::Cuff)
    }

    /// Adds an opening; one without a span is none.
    pub fn push(&mut self, side: OpenSide, spans: impl IntoIterator<Item = OpenSpan>) {
        let before = self.spans.len();
        self.spans.extend(spans);
        if self.spans.len() > before {
            self.list.push(Listed {
                side,
                end: small(self.spans.len()),
                ends_open: false,
                kind: Opens::Closure,
                copy: false,
            });
        }
    }

    /// The ends of the sleeves left open above the cuffs of `set`, on both sleeves of a pair.
    pub fn push_cuffs(&mut self, set: &BandSet) {
        for cuff in set.held_cuffs() {
            let Some(open) = &cuff.opening else {
                continue;
            };
            for copy in [false, true].into_iter().take(1 + usize::from(cuff.pair())) {
                self.push(OpenSide::Line, [open.span()]);
                if let Some(last) = self.list.last_mut() {
                    (last.kind, last.copy) = (Opens::Cuff, copy);
                }
            }
        }
    }

    /// The centres left open, whole, front and back.
    /// With both the first is the one named: that with buttons (`front_buttoned`: the front has
    /// them and the back has not), or the back.
    pub fn push_open_centres(&mut self, pieces: &[EntryPiece<'_>], front_buttoned: bool) {
        let mut centres = [
            (CentreSide::Back, OpenSide::Back),
            (CentreSide::Front, OpenSide::Front),
        ];
        if front_buttoned {
            centres.reverse();
        }
        for (centre, side) in centres {
            let open = PrintCentre {
                kind: CentreKind::Open,
                side: centre,
            };
            self.push(
                side,
                (0..).zip(pieces).flat_map(|(p, piece)| {
                    (0..)
                        .zip(piece.centre)
                        .filter(move |(_, c)| **c == Some(open))
                        .filter_map(move |(e, _)| {
                            let len = piece.opened.edges.get(e as usize)?.len_mm;
                            Some(OpenSpan {
                                piece: p,
                                edge: e,
                                mm: [0.0, len],
                            })
                        })
                }),
            );
        }
    }

    /// The centre front opened from its upper end down: `most_mm` of it, over the edges for which
    /// `takes` says how much of them can open, mm. What buttons or a zip put there would open.
    pub fn push_front(
        &mut self,
        pieces: &[EntryPiece<'_>],
        takes: impl Fn(u32, u32) -> f64,
        most_mm: f64,
    ) {
        // Of each edge the height of its upper end, whether it is the first one, and the edge.
        let mut edges: Vec<(f64, bool, OpenSpan)> = Vec::new();
        for (p, piece) in (0..).zip(pieces) {
            for (e, centre) in (0..).zip(piece.centre) {
                if centre.is_none_or(|c| c.side != CentreSide::Front) {
                    continue;
                }
                let len = piece.opened.edges.get(e as usize).map_or(0.0, |e| e.len_mm);
                let span = OpenSpan {
                    piece: p,
                    edge: e,
                    mm: [0.0, len],
                };
                if let Some([a, b]) = piece.ends(&span) {
                    edges.push((a.y.max(b.y), a.y >= b.y, span));
                }
            }
        }
        edges.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut left = most_mm;
        let spans = edges.into_iter().map_while(|(_, from_first, span)| {
            let len = span.mm[1];
            let mm = takes(span.piece, span.edge).min(len).min(left);
            // Past an edge that does not open whole nothing goes on.
            left = if mm < len { 0.0 } else { left - mm };
            let mm = if from_first {
                [0.0, mm]
            } else {
                [len - mm, len]
            };
            (mm[1] > mm[0]).then_some(OpenSpan { mm, ..span })
        });
        self.push(OpenSide::Front, spans);
    }

    /// The opening found by itself down a centre (D116).
    pub fn push_found(&mut self, found: &[Opening], seams: &SeamTable, pieces: &[EntryPiece<'_>]) {
        let Some(first) = found.first() else {
            return;
        };
        let side = if first.back {
            OpenSide::Back
        } else {
            OpenSide::Front
        };
        let before = self.list.len();
        self.push(
            side,
            found.iter().flat_map(|o| {
                let run = move |s: &&Seam| {
                    seams.runs.get(s.run as usize).map(|r| r.seams.start) == Some(o.run)
                };
                // Every seam of the run with its upper end, and what is open above it.
                let tops = move || {
                    seams.seams.iter().filter(run).filter_map(move |s| {
                        let side = s.sides[0];
                        let piece = pieces.get(side.piece as usize)?;
                        let len = piece.opened.edges.get(side.edge as usize)?.len_mm;
                        let [a, b] = piece
                            .ends(&OpenSpan {
                                piece: side.piece,
                                edge: side.edge,
                                mm: [0.0, len],
                            })?
                            .map(|p| p.y);
                        Some((side, len, a.max(b), a >= b))
                    })
                };
                tops().filter_map(move |(side, len, top, from_first)| {
                    let above: f64 = tops().filter(|t| t.2 > top).map(|t| t.1).sum();
                    let mm = (o.open_mm - above).min(len);
                    (mm > 0.0).then_some(OpenSpan {
                        piece: side.piece,
                        edge: side.edge,
                        mm: if from_first {
                            [0.0, mm]
                        } else {
                            [len - mm, len]
                        },
                    })
                })
            }),
        );
        for listed in &mut self.list[before..] {
            listed.kind = Opens::Found;
        }
    }

    /// The closures the user chose: one opening per group of them.
    pub fn push_closures(&mut self, set: &ClosureSet) {
        for (g, first) in (0..).zip(&set.closures) {
            if first.problem.is_some() || first.group != g {
                continue;
            }
            let side = match first.place {
                ClosurePlace::CentreBack => OpenSide::Back,
                ClosurePlace::CentreFront => OpenSide::Front,
                ClosurePlace::Left => OpenSide::Left,
                ClosurePlace::Right | ClosurePlace::Line => OpenSide::Line,
            };
            let before = self.spans.len();
            let edges = &set.edges;
            self.push(
                side,
                edges.iter().enumerate().filter_map(|(i, e)| {
                    let of = set.closures.get(e.closure as usize)?;
                    // The other side of the same seam has been given already.
                    let again =
                        i > 0 && edges[i - 1].closure == e.closure && edges[i - 1].seam == e.seam;
                    (of.group == g && !again).then_some(OpenSpan {
                        piece: e.piece,
                        edge: e.edge,
                        mm: e.open_mm?,
                    })
                }),
            );
            if let Some(last) = self.list.last_mut().filter(|_| self.spans.len() > before) {
                // All round only if every line of it is open to both ends: two zips that meet at the
                // armpit are not.
                let mut group = set.closures.iter().filter(|c| c.group == g);
                last.ends_open = group.all(|c| c.reaches == [true; 2]);
                if first.asked.kind == ClosureKind::Slit {
                    last.kind = Opens::Slit;
                }
            }
        }
    }
}

/// What [`check`] reads.
#[derive(Clone, Copy)]
pub struct EntryInput<'a> {
    pub body: &'a EntryBody,
    /// Its trunk at every height, on the skin.
    pub trunk: &'a TrunkGirths,
    /// Per face of the body, its zone.
    pub zones: &'a [FaceZone],
    pub cut: &'a CutMesh,
    /// The garment is traced on the left half and mirrored.
    pub mirror: bool,
    pub pieces: &'a [EntryPiece<'a>],
    pub seams: &'a SeamTable,
    /// The rings of these pieces with these seams.
    pub rings: &'a Rings,
    /// Its waistbands.
    pub bands: &'a BandSet,
    pub openings: &'a EntryOpenings,
    /// The fabric is a knit.
    pub knit: bool,
}

/// A tube of the garment whose sections are measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Limb {
    Trunk,
    /// Left, right.
    Leg(usize),
    Arm(usize),
}

impl Limb {
    const ALL: [Self; 5] = [
        Self::Trunk,
        Self::Leg(0),
        Self::Leg(1),
        Self::Arm(0),
        Self::Arm(1),
    ];

    fn index(self) -> usize {
        match self {
            Self::Trunk => 0,
            Self::Leg(s) => 1 + s,
            Self::Arm(s) => 3 + s,
        }
    }
}

/// The sections of a limb in [`EntryWork::levels`]: an even grid, then a few more.
#[derive(Clone, Copy, Debug, Default)]
struct Grid {
    first: usize,
    count: usize,
    extra: usize,
    low: f64,
}

/// A section.
#[derive(Clone, Copy, Debug, Default)]
struct Level {
    h: f64,
    /// Girth as reckoned, and with all that the pieces gained, mm.
    have: f64,
    most: f64,
    /// A free border crosses it.
    broken: bool,
}

/// How much longer than it is high a cloth on the body may be, at most.
const SLOPE: f64 = 1.25;

/// What an opened edge adds to the sections of its piece.
#[derive(Clone, Copy, Debug)]
struct Gain {
    /// Heights of the edge as traced, and of the far side as printed; how much lower the hem is.
    edge_h: f64,
    far_h: f64,
    /// The height of the point of the piece farthest from the edge: no slit hinges beyond it.
    end_h: f64,
    drop: f64,
    mm: f64,
    most: f64,
    /// By how much the side after the edge turned from the side before it, radians.
    turn: f64,
    gathered: bool,
}

impl Gain {
    /// What is added at height `h`: as reckoned, at most.
    fn at(&self, h: f64) -> [f64; 2] {
        if self.gathered {
            let near = (h - self.edge_h).abs() < GATHER_MM;
            return if near { [0.0; 2] } else { [self.most; 2] };
        }
        let whole = (self.far_h - self.edge_h).abs() + self.drop;
        let share = ((self.far_h - h).abs() / whole.max(SAME_MM)).clamp(0.0, 1.0);
        let mm = self.mm * share;
        // Near where the slits hinge there is not all of it: what turns goes sideways by the turn times
        // how far it is, along a cloth that may slope.
        let turn = self.turn.max(self.most / whole.max(SAME_MM));
        let turned = turn * (self.end_h - h).abs() * SLOPE;
        [mm, self.most.min(turned.max(mm))]
    }

    /// What is added along the line traced of the far side, at height `h`, where that side was let
    /// down. The slits hinge on the hem, or above it, and what turns about a point goes sideways by
    /// the turn times how far up it is: so no more than the whole turn of the piece about the hem.
    fn at_far_line(&self, h: f64) -> [f64; 2] {
        let [mm, _] = self.at(h);
        let most = self.most;
        if self.gathered {
            return [0.0, most];
        }
        let turned = (self.turn * (self.far_h - h).abs()).min(most);
        [mm.min(turned), turned]
    }
}

/// What a ring goes round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Round {
    /// Nothing that goes through it.
    Hole,
    Neck,
    Shoulder,
    /// Head and hands: the top of a skirt.
    Top,
    /// Both feet.
    Hem,
    Leg,
    /// One hand: whether there is a sleeve.
    Hand(bool),
}

/// A ring, read.
#[derive(Clone, Copy, Debug)]
struct Border {
    round: Round,
    have: f64,
    /// Mean height of its edges as traced and as printed.
    h: [f64; 2],
    /// The girth along the line traced, for a lengthened hem: reckoned, at most.
    traced: Option<[f64; 2]>,
}

impl Border {
    /// Nearer the waist than the bust: the top of a skirt or of trousers.
    fn at_waist(&self, body: &EntryBody) -> bool {
        self.h[0] < f64::midpoint(body.waist_y, body.bust_y)
    }
}

/// A stretch of an opening, on the body.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    limb: Limb,
    /// The line it is on.
    curve: CurveId,
    /// Heights, increasing.
    h: [f64; 2],
    len: f64,
}

/// An opening, on the body.
#[derive(Clone, Copy, Debug)]
struct Open {
    side: OpenSide,
    /// Its stretches in [`EntryWork::stretches`].
    first: usize,
    end: usize,
    len: f64,
    reach: [Option<Reach>; 2],
    kind: Opens,
    /// Left out while a longer one is tried in its place.
    off: bool,
}

/// An end of an opening on a border.
#[derive(Clone, Copy, Debug)]
struct Reach {
    ring: u32,
    /// It is the upper end.
    upper: bool,
    /// The opening as a place for a waistband to start; `len_mm` is [`Open::len`]. None for a
    /// slit: a band is sewn over it.
    start: Option<BandStart>,
    /// The edge it ends with, `[piece, edge]`, if that is a centre left open.
    centre: Option<[u32; 2]>,
}

/// The buffers of [`check`].
#[derive(Default)]
pub struct EntryWork {
    /// Per region of the cut: another of its bare part; whether it is of the garment; whether
    /// it touches the right half; the tips it holds.
    root: Vec<u32>,
    dressed: Vec<bool>,
    middle: Vec<bool>,
    tips: Vec<u8>,
    /// The bare parts met so far.
    seen: Vec<(u32, bool)>,
    borders: Vec<Border>,
    grids: [Grid; 5],
    levels: Vec<Level>,
    /// Per level, the girth of the piece being read.
    own: Vec<f64>,
    gains: Vec<Gain>,
    /// Per piece, whether it is a sleeve.
    sleeve: Vec<bool>,
    stretches: Vec<Stretch>,
    opens: Vec<Open>,
    /// Per ring, whether a waistband is sewn to it, and whether a cuff is.
    banded: Vec<bool>,
    cuffed: Vec<bool>,
    /// Per piece, whether it is of the sleeve of the cuff being opened.
    joined: Vec<bool>,
    /// The ways a zip can go, for a remedy of more than one.
    chains: Vec<Chain>,
    /// What is missing, per place, with the openings tried that leave the least, and how many
    /// they are.
    least: ([f64; PLACES], u8),
}

fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn find(root: &mut [u32], mut r: u32) -> u32 {
    while root[r as usize] != r {
        root[r as usize] = root[root[r as usize] as usize];
        r = root[r as usize];
    }
    r
}

fn worth(room: f64) -> Verdict {
    if room < NO_ROOM_MM {
        Verdict::No
    } else if room <= JUST_ROOM_MM {
        Verdict::Just
    } else {
        Verdict::Yes
    }
}

/// The better, the greater.
const fn rank(verdict: Verdict) -> u8 {
    match verdict {
        Verdict::Yes => 4,
        Verdict::Just => 3,
        Verdict::Stretch => 2,
        Verdict::Unknown => 1,
        Verdict::No => 0,
    }
}

/// Something that must pass somewhere.
#[derive(Clone, Copy, Debug)]
struct Ask {
    at: Place,
    need: f64,
    have: f64,
    most: f64,
    ring: Option<u32>,
    /// Its height, for a section that is not of an arm.
    y: Option<f64>,
    /// Named only if it is what stops the garment: a place an opening makes wider.
    minor: bool,
    /// `need` is that of the shoulders.
    shoulders: bool,
}

/// The tightest places of a way.
#[derive(Clone, Copy, Debug, Default)]
struct Tally {
    /// By the girth as reckoned: of all, and of those that are named.
    worst: Option<Ask>,
    named: Option<Ask>,
    /// By the bound.
    sure: Option<Ask>,
    /// The tightest of what goes over the shoulders, and whether it has no holes for the arms.
    over: Option<Ask>,
    over_sure: Option<Ask>,
    bare: bool,
    /// Per place, how much is missing where it does not pass, mm.
    short: [f64; PLACES],
}

impl Tally {
    /// The room at the tightest place, mm.
    fn room(&self) -> f64 {
        self.worst.map_or(f64::INFINITY, |a| a.have - a.need)
    }

    fn ask(&mut self, ask: Ask) {
        if ask.need <= 0.0 || ask.have == f64::INFINITY {
            return;
        }
        let less =
            |old: Option<Ask>, room: fn(&Ask) -> f64| old.is_none_or(|old| room(&ask) < room(&old));
        let reckoned = |a: &Ask| a.have - a.need;
        if less(self.worst, reckoned) {
            self.worst = Some(ask);
        }
        if !ask.minor && less(self.named, reckoned) {
            self.named = Some(ask);
        }
        if less(self.sure, |a| a.most - a.need) {
            self.sure = Some(ask);
        }
        if worth(ask.most - ask.need) == Verdict::No {
            self.lacks(&ask, ask.need);
        }
    }

    /// `ask` stops the garment until it is `least` wide.
    fn lacks(&mut self, ask: &Ask, least: f64) {
        let short = &mut self.short[ask.at as usize];
        *short = short.max(least - ask.have);
    }

    /// `ask` goes over the shoulders too.
    fn over(&mut self, ask: Ask, girth: f64) {
        if ask.have == f64::INFINITY {
            return;
        }
        let ask = Ask {
            need: girth,
            shoulders: true,
            ..ask
        };
        if ask.need - ask.most > SHOULDERS_SHORT_MM {
            self.lacks(&ask, ask.need - SHOULDERS_SHORT_MM);
        }
        if self.over.is_none_or(|old| ask.have < old.have) {
            self.over = Some(ask);
        }
        if self.over_sure.is_none_or(|old| ask.most < old.most) {
            self.over_sure = Some(ask);
        }
    }

    /// What goes over the shoulders if it is just enough at best, whatever the rest says.
    fn held(&self) -> Option<Ask> {
        self.over
            .filter(|a| self.bare || worth(a.have - a.need) != Verdict::Yes)
    }

    /// The verdict and the place to name.
    fn verdict(&self) -> (Verdict, Option<Ask>) {
        let found = self.without_shoulders();
        let short = |have: f64, a: &Ask| a.need - have > SHOULDERS_SHORT_MM;
        if found.0 == Verdict::No {
            return found;
        }
        if let Some(shut) = self.over_sure.filter(|a| short(a.most, a)) {
            return (Verdict::No, Some(shut));
        }
        if let Some(unsure) = self.over.filter(|a| short(a.have, a)) {
            return (Verdict::Unknown, Some(unsure));
        }
        let room = |a: Ask| a.have - a.need;
        match (self.held(), found) {
            (Some(held), (Verdict::Yes, _)) => (Verdict::Just, Some(held)),
            (Some(held), (Verdict::Just, Some(at))) if room(held) < room(at) => {
                (Verdict::Just, Some(held))
            }
            _ => found,
        }
    }

    fn without_shoulders(&self) -> (Verdict, Option<Ask>) {
        if let Some(sure) = self.sure.filter(|a| worth(a.most - a.need) == Verdict::No) {
            return (Verdict::No, Some(sure));
        }
        match self.worst.map(|a| (worth(a.have - a.need), a)) {
            None => (Verdict::Yes, None),
            Some((Verdict::No, a)) => (Verdict::Unknown, Some(a)),
            Some((Verdict::Yes, _)) => (Verdict::Yes, self.named),
            Some((v, a)) => (v, Some(a)),
        }
    }
}

/// The best way, its verdict and its tightest place; per place, what is missing; and
/// [`Entry::by_feet_mm`].
type Best = (Verdict, Way, Option<Ask>, [f64; PLACES], Option<f64>);

/// Whether a piece is a sleeve: most of its faces are on an arm.
pub(super) fn is_sleeve(mesh: &PieceMesh, zones: &[FaceZone]) -> bool {
    let on_arm = |f: &&FaceId| {
        let zone = zones.get(f.index());
        zone.is_some_and(|z| z.intersects(FaceZone::ARM))
    };
    2 * mesh.parent.iter().filter(on_arm).count() > mesh.parent.len()
}

/// The height of a point on a limb: its own, or, on an arm, how far before the elbow it is.
fn height(body: &EntryBody, limb: Limb, p: DVec3) -> f64 {
    match limb {
        Limb::Arm(s) => -(p - body.arms[s].elbow).dot(body.arms[s].along),
        _ => p.y,
    }
}

impl EntryPiece<'_> {
    fn vertex(&self, q: usize) -> Option<(u32, DVec3)> {
        let rim = &self.mesh.rim;
        let at = *self.opened.rim_at.get(q)? as usize % rim.len().max(1);
        let v = *rim.get(at)?;
        Some((v, *self.pos.get(v as usize)?))
    }

    /// Walks the stretch `span` of an edge as printed: `step` gets, segment after segment, its
    /// two ends on the body and its length. Below the body (a hem lengthened past it: two
    /// points of one vertex) the fabric hangs straight down.
    fn walk(&self, span: &OpenSpan, mut step: impl FnMut([DVec3; 2], f64)) -> Option<()> {
        let line = &self.opened.edges.get(span.edge as usize)?.line;
        let (first, last) = (line.start as usize, (line.end as usize).checked_sub(1)?);
        let place = |q: usize| -> Option<DVec3> {
            let (v, p) = self.vertex(q)?;
            let beside = if q == first { q + 1 } else { q - 1 };
            if (q == first || q == last) && last - first >= 2 && self.vertex(beside)?.0 == v {
                let down = self.opened.points[q].distance(self.opened.points[beside]);
                return Some(p - DVec3::Y * down);
            }
            Some(p)
        };
        let [from, to] = span.mm;
        let mut walked = 0.0;
        for q in first..last {
            let len = self
                .opened
                .points
                .get(q)?
                .distance(*self.opened.points.get(q + 1)?);
            let (low, high) = (from.max(walked), to.min(walked + len));
            if low < high {
                let (a, b) = (place(q)?, place(q + 1)?);
                let at = |mm: f64| a.lerp(b, (mm - walked) / len);
                step([at(low), at(high)], high - low);
            }
            walked += len;
        }
        Some(())
    }

    /// The first and the last point of the stretch `span` on the body.
    fn ends(&self, span: &OpenSpan) -> Option<[DVec3; 2]> {
        let mut ends: Option<[DVec3; 2]> = None;
        self.walk(span, |[a, b], _| {
            ends = Some(ends.map_or([a, b], |[first, _]| [first, b]));
        })?;
        ends
    }

    /// The mean of the ends and the middle of edge `edge` as traced.
    fn middle_of(&self, edge: usize) -> Option<DVec3> {
        let arc = self.mesh.rim_arcs.get(edge)?;
        let n = self.mesh.rim.len().max(1);
        let (mut sum, mut len) = (DVec3::ZERO, 0.0);
        for k in arc.rim.clone() {
            let at = |k: usize| {
                let v = *self.mesh.rim.get(k % n)?;
                self.pos.get(v as usize).copied()
            };
            let (a, b) = (at(k as usize)?, at(k as usize + 1)?);
            let d = a.distance(b);
            sum += (a + b) * (0.5 * d);
            len += d;
        }
        (len > 0.0).then(|| sum / len)
    }

    /// Whether the face beside edge `edge` is on an arm.
    fn on_arm(&self, edge: usize, zones: &[FaceZone]) -> bool {
        let n = self.mesh.rim.len().max(1);
        let Some(arc) = self.mesh.rim_arcs.get(edge) else {
            return false;
        };
        // The half-edge along the middle of the edge.
        let k = arc.rim.start as usize + arc.rim.len() / 2;
        let (Some(&a), Some(&b)) = (self.mesh.rim.get(k % n), self.mesh.rim.get((k + 1) % n))
        else {
            return false;
        };
        let topo = &self.mesh.topo;
        topo.outgoing(VertexId(a))
            .find(|&h| topo.dest(h) == VertexId(b))
            .and_then(|h| self.mesh.parent.get(topo.face_of(h).index()))
            .and_then(|f| zones.get(f.index()))
            .is_some_and(|z| z.intersects(FaceZone::ARM))
    }

    fn centre_of(&self, edge: usize) -> Option<PrintCentre> {
        self.centre.get(edge).copied().flatten()
    }

    /// The line of an edge.
    fn curve_of(&self, edge: usize) -> CurveId {
        match self.centre_of(edge).map(|c| c.side) {
            Some(CentreSide::Front) => CurveId::CENTRE_FRONT,
            Some(CentreSide::Back) => CurveId::CENTRE_BACK,
            None => CurveId(self.mesh.rim_arcs.get(edge).map_or(NONE, |a| a.curve)),
        }
    }

    fn gathered(&self, edge: usize) -> bool {
        self.gather.get(edge).is_some_and(|r| *r > 1.0)
    }
}

impl EntryWork {
    /// The bare parts of the body, with the tips they hold.
    fn read_parts(&mut self, input: &EntryInput<'_>) -> Result<(), Silence> {
        let (cut, body) = (input.cut, input.body);
        let regions = cut.region_count as usize;
        self.root.clear();
        self.root.extend(0..cut.region_count);
        for flags in [&mut self.dressed, &mut self.middle] {
            flags.clear();
            flags.resize(regions, false);
        }
        self.tips.clear();
        self.tips.resize(regions, 0);
        for piece in input.pieces {
            let at = self.dressed.get_mut(piece.region as usize);
            *at.ok_or(Silence::NotReady)? = true;
        }
        let region = |face: FaceId| {
            let child = cut.children(face).start as usize;
            cut.region.get(child).copied().ok_or(Silence::NotReady)
        };
        // With the mirror, the right half of the body.
        let right = if input.mirror {
            let r = region(body.tips.feet[1])?;
            if self.dressed[r as usize] || region(body.tips.hands[1])? != r {
                return Err(Silence::Shape);
            }
            r
        } else {
            NONE
        };
        for arc in &cut.arcs {
            let [a, b] = arc.sides;
            if self.dressed[a as usize] || self.dressed[b as usize] {
                continue;
            }
            if a == right || b == right {
                self.middle[a as usize] = true;
                self.middle[b as usize] = true;
            } else {
                let (a, b) = (find(&mut self.root, a), find(&mut self.root, b));
                self.root[a.max(b) as usize] = a.min(b);
            }
        }
        for r in 0..cut.region_count {
            let root = find(&mut self.root, r);
            self.root[r as usize] = root;
            if r != right && self.middle[r as usize] {
                self.middle[root as usize] = true;
            }
        }
        let sides = if input.mirror { 1 } else { 2 };
        let tips = [(body.tips.head, HEAD)]
            .into_iter()
            .chain(body.tips.hands.into_iter().zip(HANDS).take(sides))
            .chain(body.tips.feet.into_iter().zip(FEET).take(sides));
        for (face, tip) in tips {
            let r = region(face)? as usize;
            self.tips[self.root[r] as usize] |= tip;
        }
        Ok(())
    }

    fn read_sleeves(&mut self, input: &EntryInput<'_>) {
        self.sleeve.clear();
        let sleeves = input.pieces.iter().map(|p| is_sleeve(p.mesh, input.zones));
        self.sleeve.extend(sleeves);
    }

    /// Keeps in [`EntryWork::sleeve`] the sleeve `piece` is of alone: the pieces of sleeves sewn to it,
    /// one after the other. A document may have two garments, with a sleeve each on the same arm.
    fn keep_sleeve(&mut self, input: &EntryInput<'_>, piece: u32) {
        let count = self.sleeve.len();
        self.joined.clear();
        self.joined.resize(count, false);
        if let Some(own) = self.joined.get_mut(piece as usize) {
            *own = true;
        }
        let mut more = true;
        while more {
            more = false;
            for seam in &input.seams.seams {
                let [a, b] = seam.sides.map(|s| s.piece as usize);
                let sleeve = |p: usize| self.sleeve.get(p) == Some(&true);
                if sleeve(a) && sleeve(b) && self.joined[a] != self.joined[b] {
                    (self.joined[a], self.joined[b]) = (true, true);
                    more = true;
                }
            }
        }
        std::mem::swap(&mut self.sleeve, &mut self.joined);
    }

    /// What each ring goes round.
    fn read_borders(&mut self, input: &EntryInput<'_>) -> Result<(), Silence> {
        self.seen.clear();
        self.borders.clear();
        self.read_sleeves(input);
        if input.rings.missing > 0 {
            return Err(Silence::NotReady);
        }
        for (r, ring) in input.rings.rings.iter().enumerate() {
            if !ring.closed {
                return Err(Silence::OpenBorder);
            }
            if !ring.sewn_mm.is_finite() {
                return Err(Silence::NotReady);
            }
            let edges = input.rings.edges_of(r);
            let mut part = None;
            for e in edges {
                let arc = (input.pieces.get(e.piece as usize))
                    .and_then(|p| p.mesh.rim_arcs.get(e.edge as usize));
                let Some(RimKind::Seam { region }) = arc.map(|a| a.kind) else {
                    return Err(Silence::Shape);
                };
                if self.dressed.get(region as usize) != Some(&false) {
                    return Err(Silence::Shape);
                }
                let root = self.root[region as usize];
                let across = input.mirror && !self.middle[root as usize] && e.place.across();
                if *part.get_or_insert((root, across)) != (root, across) {
                    return Err(Silence::Shape);
                }
            }
            let part = part.ok_or(Silence::Shape)?;
            // Two rings on one bare part: two garments, or one with a gap all round.
            if self.seen.contains(&part) {
                return Err(Silence::Shape);
            }
            self.seen.push(part);
            let mut tips = self.tips[part.0 as usize];
            if input.mirror && self.middle[part.0 as usize] {
                // Its mirror image is the same part: a hand or a foot is two.
                tips |= (tips & (HANDS[0] | FEET[0])) << 1;
            } else if part.1 {
                tips = (tips & (HANDS[0] | FEET[0])) << 1;
            }
            let round = match tips {
                0 => Round::Hole,
                HEAD => Round::Neck,
                t if t == HEAD | HANDS[0] || t == HEAD | HANDS[1] => Round::Shoulder,
                t if t == HEAD | BOTH_HANDS => Round::Top,
                BOTH_FEET => Round::Hem,
                t if FEET.contains(&t) => Round::Leg,
                t if HANDS.contains(&t) => {
                    Round::Hand(edges.iter().any(|e| self.sleeve[e.piece as usize]))
                }
                _ => return Err(Silence::Shape),
            };
            self.borders
                .push(border(input, r, round).ok_or(Silence::NotReady)?);
        }
        let any = |of: fn(Round) -> bool| self.borders.iter().any(|b| of(b.round));
        let top = any(|r| matches!(r, Round::Neck | Round::Shoulder | Round::Top));
        let bottom = any(|r| matches!(r, Round::Hem | Round::Leg));
        if top && bottom {
            Ok(())
        } else {
            Err(Silence::Shape)
        }
    }

    /// The sections of the garment, or with `sleeves` those of its sleeves alone.
    fn read_sections(&mut self, input: &EntryInput<'_>, sleeves: bool) {
        let body = input.body;
        let legs = self.borders.iter().any(|b| b.round == Round::Leg);
        self.levels.clear();
        for limb in Limb::ALL {
            let (low, high) = match limb {
                Limb::Trunk | Limb::Leg(_) if sleeves => (0.0, -1.0),
                Limb::Trunk if legs => (body.crotch_y + LEVEL_MM, body.armpit_y - LEVEL_MM),
                // From the ground, which nothing is under.
                Limb::Trunk => (0.0, body.armpit_y - LEVEL_MM),
                Limb::Leg(s) if legs && (s == 0 || !input.mirror) => {
                    (0.0, body.crotch_y - LEVEL_MM)
                }
                Limb::Arm(s) if s == 0 || !input.mirror => (-body.arms[s].len, 0.0),
                Limb::Leg(_) | Limb::Arm(_) => (0.0, -1.0),
            };
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a body is under 3 m: a few hundred"
            )]
            let count = ((high - low) / LEVEL_MM + 1.0).clamp(0.0, 1000.0) as usize;
            let first = self.levels.len();
            let level = |h| Level {
                h,
                ..Level::default()
            };
            #[expect(clippy::cast_precision_loss, reason = "a few hundred")]
            self.levels
                .extend((0..count).map(|k| level(low + k as f64 * LEVEL_MM)));
            if limb == Limb::Trunk {
                let lines = [body.hips_y, body.waist_y, body.bust_y];
                self.levels.extend(
                    lines
                        .into_iter()
                        .filter(|h| (low..=high).contains(h))
                        .map(level),
                );
            }
            self.grids[limb.index()] = Grid {
                first,
                count,
                extra: self.levels.len() - first - count,
                low,
            };
        }
        // Each piece is on the trunk twice with the mirror.
        let twice = if input.mirror { 2.0 } else { 1.0 };
        for (p, piece) in input.pieces.iter().enumerate() {
            if sleeves && !self.sleeve[p] {
                continue;
            }
            self.own.clear();
            self.own.resize(self.levels.len(), 0.0);
            self.cut_piece(input, piece);
            self.read_gains(input, piece, self.sleeve[p]);
            for limb in Limb::ALL {
                let grid = self.grids[limb.index()];
                let times = if limb == Limb::Trunk { twice } else { 1.0 };
                for i in grid.first..grid.first + grid.count + grid.extra {
                    if self.own[i] <= 0.0 {
                        continue;
                    }
                    let level = &mut self.levels[i];
                    let mut more = [0.0; 2];
                    for gain in &self.gains {
                        let [mm, most] = gain.at(level.h);
                        more[0] += mm;
                        more[1] += most;
                    }
                    level.have += times * (self.own[i] + more[0]);
                    level.most += times * (self.own[i] + more[1]);
                }
            }
            self.mark_broken(input, p, piece);
        }
    }

    /// Adds to [`EntryWork::own`] what the triangles of `piece` have at each level.
    ///
    /// A corner on a level counts as above it: every triangle that spans the level then has
    /// exactly two edges across it, and a triangle flat in it has none.
    fn cut_piece(&mut self, input: &EntryInput<'_>, piece: &EntryPiece<'_>) {
        let faces = piece.mesh.topo.triangles().iter().zip(&piece.mesh.parent);
        for (tri, parent) in faces {
            let corner = |k: usize| {
                let v = tri[k] as usize;
                Some((*piece.pos.get(v)?, *piece.uv.get(v)?))
            };
            let (Some(a), Some(b), Some(c)) = (corner(0), corner(1), corner(2)) else {
                continue;
            };
            let side = usize::from(a.0.x + b.0.x + c.0.x < 0.0);
            let arm =
                (input.zones.get(parent.index())).is_some_and(|z| z.intersects(FaceZone::ARM));
            let limbs = if arm {
                [Some(Limb::Arm(side)), None]
            } else {
                [Some(Limb::Trunk), Some(Limb::Leg(side))]
            };
            for limb in limbs.into_iter().flatten() {
                let grid = self.grids[limb.index()];
                if grid.count == 0 {
                    continue;
                }
                let h = [a, b, c].map(|p| height(input.body, limb, p.0));
                let (low, high) = (h[0].min(h[1]).min(h[2]), h[0].max(h[1]).max(h[2]));
                let from = ((low - grid.low) / LEVEL_MM).floor().max(0.0);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a level of the grid; NaN and what is below it are 0"
                )]
                let from = grid.first + from as usize;
                let end = grid.first + grid.count;
                let uv = [a.1, b.1, c.1];
                for (own, level) in self.own[from.min(end)..end]
                    .iter_mut()
                    .zip(&self.levels[from.min(end)..end])
                    .take_while(|(_, level)| level.h <= high)
                {
                    *own += segment(h, uv, level.h);
                }
                for i in end..end + grid.extra {
                    self.own[i] += segment(h, uv, self.levels[i].h);
                }
            }
        }
    }

    /// What the opened edges of `piece` gained.
    fn read_gains(&mut self, input: &EntryInput<'_>, piece: &EntryPiece<'_>, sleeve: bool) {
        self.gains.clear();
        for e in 0..piece.opened.edges.len() {
            self.gains.extend(gain_of(input, piece, e, sleeve));
        }
    }

    /// Marks the levels a free border of `piece` crosses, and those of the trunk where a
    /// sleeve is sewn: the section there does not go round.
    fn mark_broken(&mut self, input: &EntryInput<'_>, p: usize, piece: &EntryPiece<'_>) {
        for (e, arc) in piece.mesh.rim_arcs.iter().enumerate() {
            let sewn = input.seams.seam_of(p, e);
            let free = sewn.is_none() && piece.centre_of(e).is_none();
            let armhole = sewn
                .and_then(|s| input.seams.seams.get(s as usize))
                .is_some_and(|s| {
                    let [a, b] = s.sides.map(|s| self.sleeve[s.piece as usize]);
                    a != b
                });
            if !free && !armhole {
                continue;
            }
            let arm = free && piece.on_arm(e, input.zones);
            let n = piece.mesh.rim.len().max(1);
            let points = || {
                (arc.rim.start..=arc.rim.end).filter_map(|k| {
                    let v = *piece.mesh.rim.get(k as usize % n)?;
                    piece.pos.get(v as usize).copied()
                })
            };
            let side = usize::from(points().map(|p| p.x).sum::<f64>() < 0.0);
            for limb in Limb::ALL {
                let here = match limb {
                    Limb::Trunk => !arm,
                    Limb::Leg(s) => !arm && s == side,
                    Limb::Arm(s) => s == side && (arm || armhole),
                };
                if !here {
                    continue;
                }
                let (low, high) = points()
                    .map(|p| height(input.body, limb, p))
                    .fold((f64::MAX, f64::MIN), |(l, h), y| (l.min(y), h.max(y)));
                let grid = self.grids[limb.index()];
                for level in &mut self.levels[grid.first..grid.first + grid.count + grid.extra] {
                    level.broken |= low - SAME_MM <= level.h && level.h <= high + SAME_MM;
                }
            }
        }
    }

    /// Adds the opening along those of `spans` whose middle is between the heights `within`. `false`
    /// if there is a gap in it.
    fn open(
        &mut self,
        input: &EntryInput<'_>,
        side: OpenSide,
        (kind, copy): (Opens, bool),
        spans: impl Iterator<Item = OpenSpan>,
        within: [f64; 2],
    ) -> bool {
        let place = RingPlace { copy, half: false };
        // The copy is on the other side of the body, where nothing of it is measured.
        let across = |p: DVec3| if copy { DVec3::new(-p.x, p.y, p.z) } else { p };
        let first = self.stretches.len();
        let mut reach: [Option<Reach>; 2] = [None; 2];
        for span in spans {
            let Some(piece) = input.pieces.get(span.piece as usize) else {
                continue;
            };
            let edges = &piece.opened.edges;
            let (Some(edge), Some(ends)) = (edges.get(span.edge as usize), piece.ends(&span))
            else {
                continue;
            };
            let ends = ends.map(across);
            let half = usize::from(ends[0].x + ends[1].x < 0.0);
            let limb = if piece.on_arm(span.edge as usize, input.zones) {
                Limb::Arm(half)
            } else {
                // On the trunk or on the leg below it: the heights are the same.
                Limb::Leg(half)
            };
            let h = ends.map(|p| height(input.body, limb, p));
            let middle = f64::midpoint(h[0], h[1]);
            if middle <= within[0] || middle > within[1] {
                continue;
            }
            let curve = piece.curve_of(span.edge as usize);
            let stretches = &mut self.stretches;
            let read = piece.walk(&span, |ends, len| {
                let h = ends.map(|p| height(input.body, limb, across(p)));
                stretches.push(Stretch {
                    limb,
                    curve,
                    h: [h[0].min(h[1]), h[0].max(h[1])],
                    len,
                });
            });
            if read.is_none() {
                continue;
            }
            let next = (span.edge as usize + 1) % edges.len();
            for (at_corner, corner, upper) in [
                (span.mm[0] <= SAME_MM, span.edge as usize, h[0] > h[1]),
                (span.mm[1] >= edge.len_mm - SAME_MM, next, h[1] >= h[0]),
            ] {
                let ring = (input.rings).through(span.piece as usize, corner, place);
                let (true, Some(ring)) = (at_corner, ring) else {
                    continue;
                };
                let ring = small(ring);
                if reach.iter().flatten().all(|r| r.ring != ring)
                    && let Some(free) = reach.iter_mut().find(|r| r.is_none())
                {
                    let centre = piece.centre_of(span.edge as usize);
                    let left_open = centre.is_some_and(|c| c.kind == CentreKind::Open);
                    *free = Some(Reach {
                        ring,
                        upper,
                        centre: left_open.then_some([span.piece, span.edge]),
                        start: matches!(kind, Opens::Closure | Opens::Found).then(|| BandStart {
                            len_mm: 0.0,
                            kind: match centre {
                                Some(c) if c.kind == CentreKind::Open => match c.side {
                                    CentreSide::Back => StartKind::CentreBack,
                                    CentreSide::Front => StartKind::CentreFront,
                                },
                                _ if kind == Opens::Found => StartKind::Found,
                                _ => StartKind::Zip,
                            },
                            curve: piece.curve_of(span.edge as usize),
                        }),
                    });
                }
            }
        }
        let run = &mut self.stretches[first..];
        if run.is_empty() {
            return true;
        }
        run.sort_unstable_by(|a, b| a.h[0].total_cmp(&b.h[0]));
        let (mut whole, mut high) = (true, run[0].h[1]);
        for s in run.iter() {
            whole &= s.h[0] - high < GAP_MM;
            high = high.max(s.h[1]);
        }
        let len = run.iter().map(|s| s.len).sum();
        for start in reach.iter_mut().flatten().filter_map(|r| r.start.as_mut()) {
            start.len_mm = len;
        }
        self.opens.push(Open {
            side,
            first,
            end: first + run.len(),
            len,
            reach,
            kind,
            off: false,
        });
        whole
    }

    /// Puts in place of the opening just added, which has gaps, one for each of its parts: open above and
    /// below and sewn between, a centre is two openings, and each opens the border it is at. `false` if
    /// they are too many.
    fn part(
        &mut self,
        input: &EntryInput<'_>,
        side: OpenSide,
        kind: (Opens, bool),
        spans: &(impl Iterator<Item = OpenSpan> + Clone),
    ) -> bool {
        let Some(whole) = self.opens.pop() else {
            return true;
        };
        // The top of each part.
        let (mut tops, mut n) = ([f64::INFINITY; MAX_STRETCHES], 0);
        let run = &self.stretches[whole.first..whole.end];
        let mut high = run.first().map_or(f64::INFINITY, |s| s.h[1]);
        for s in run {
            if s.h[0] - high >= GAP_MM {
                if n + 1 == MAX_STRETCHES {
                    return false;
                }
                tops[n] = high;
                n += 1;
            }
            high = high.max(s.h[1]);
        }
        self.stretches.truncate(whole.first);
        let mut from = f64::NEG_INFINITY;
        for &top in &tops[..=n] {
            self.open(input, side, kind, spans.clone(), [from, top]);
            from = top;
        }
        true
    }

    /// The rings `open` reaches, and whether at its upper end: not one whose waistband starts
    /// at another opening, nor one with a cuff, which opens at its own alone.
    fn reach_of(&self, open: &Open) -> [Option<(u32, bool)>; 2] {
        open.reach.map(|end| {
            let end = end?;
            if self.cuffed.get(end.ring as usize) == Some(&true) {
                return (open.kind == Opens::Cuff).then_some((end.ring, end.upper));
            }
            let banded = self.banded.get(end.ring as usize) == Some(&true);
            let mut others = self.opens.iter().filter(|o| !o.off);
            let sewn = banded
                && end.start.is_none_or(|own| {
                    others.any(|o| {
                        let ends = o.reach.iter().flatten().filter(|e| e.ring == end.ring);
                        ends.filter_map(|e| e.start).any(|s| s.before(&own))
                    })
                });
            (!sewn).then_some((end.ring, end.upper))
        })
    }

    /// Which rings have a waistband, and which a cuff.
    fn read_bands(&mut self, input: &EntryInput<'_>) {
        self.cuffed.clear();
        self.cuffed.resize(input.rings.rings.len(), false);
        for ring in input.bands.held_cuffs().flat_map(GarmentCuff::rings) {
            if let Some(cuffed) = self.cuffed.get_mut(ring as usize) {
                *cuffed = true;
            }
        }
        self.banded.clear();
        self.banded.resize(input.rings.rings.len(), false);
        for band in input.bands.bands().iter().filter(|b| b.problem.is_none()) {
            let Some(first) = band.edges.first() else {
                continue;
            };
            let same =
                |e: &RingEdge| (e.piece, e.edge, e.place) == (first.piece, first.edge, first.place);
            for (r, banded) in self.banded.iter_mut().enumerate() {
                *banded |= input.rings.edges_of(r).iter().any(same);
            }
        }
    }

    /// How much wider the openings make a section, mm; 0 where none crosses it.
    fn spread_at(&self, limb: Limb, h: f64) -> f64 {
        let mut more = 0.0;
        for open in self.opens.iter().filter(|o| !o.off) {
            let run = &self.stretches[open.first..open.end];
            let here = |s: &Stretch| match (limb, s.limb) {
                (Limb::Trunk, l) => matches!(l, Limb::Leg(_)),
                (a, b) => a == b,
            };
            if !run.iter().any(here) {
                continue;
            }
            // Along the seam, from this height to its two ends.
            let (mut below, mut above) = (0.0, 0.0);
            for s in run.iter().filter(|s| here(s)) {
                let tall = (s.h[1] - s.h[0]).max(1e-9);
                let share = ((h - s.h[0]) / tall).clamp(0.0, 1.0);
                below += s.len * share;
                above += s.len * (1.0 - share);
            }
            if below <= 0.0 || above <= 0.0 {
                continue;
            }
            more += match self.reach_of(open) {
                [Some(_), Some(_)] => f64::INFINITY,
                [Some((_, true)), None] | [None, Some((_, true))] => 2.0 * below,
                [Some((_, false)), None] | [None, Some((_, false))] => 2.0 * above,
                [None, None] => 2.0 * below.min(above),
            };
        }
        more
    }

    /// How much longer the openings make ring `r`, mm.
    fn spread_of(&self, r: u32) -> f64 {
        self.opens
            .iter()
            .filter(|o| !o.off)
            .map(|o| (o, self.reach_of(o)))
            .filter(|(_, reach)| reach.iter().flatten().any(|x| x.0 == r))
            .map(|(o, reach)| {
                if reach.iter().flatten().count() == 2 {
                    f64::INFINITY
                } else {
                    2.0 * o.len
                }
            })
            .sum()
    }

    /// The best way in with the openings read.
    fn best(&self, input: &EntryInput<'_>) -> Best {
        let body = input.body;
        let girths = &body.girths;
        let has = |of: fn(Round) -> bool| self.borders.iter().any(|b| of(b.round));
        let legs = has(|r| r == Round::Leg);
        let bare_shoulders = has(|r| r == Round::Top);

        // Sleeves and legs, whatever the way.
        let (mut arms, mut leg) = (Tally::default(), Tally::default());
        for (r, b) in (0..).zip(&self.borders) {
            let more = self.spread_of(r);
            let (tally, at, need) = match b.round {
                Round::Hand(true) => (&mut arms, Place::Sleeve, girths.hand.needed_mm()),
                Round::Hand(false) => (&mut arms, Place::Armhole, girths.hand.needed_mm()),
                Round::Leg => (&mut leg, Place::Leg, girths.foot.needed_mm()),
                _ => continue,
            };
            let ask = Ask {
                at,
                need,
                have: b.have + more,
                most: b.have + more,
                ring: Some(r),
                y: None,
                minor: at == Place::Armhole || more > OPENED_MM,
                shoulders: false,
            };
            tally.ask(ask);
            if let Some([have, most]) = b.traced {
                tally.ask(Ask {
                    have: have + more,
                    most: most + more,
                    ring: None,
                    ..ask
                });
            }
        }
        for limb in Limb::ALL {
            match limb {
                Limb::Trunk => {}
                Limb::Leg(_) => self.along_limb(limb, girths.foot.needed_mm(), &mut leg),
                Limb::Arm(_) => self.along_limb(limb, girths.hand.needed_mm(), &mut arms),
            }
        }

        let mut best: Option<Best> = None;
        let mut offer = |way: Way, tally: &Tally| {
            let (verdict, at) = tally.verdict();
            if best.is_none_or(|b| rank(verdict) > rank(b.0)) {
                best = Some((verdict, way, at, tally.short, None));
            }
        };
        // Round the body once it is on, whatever the way: no opening makes it wider.
        if let Some((short, h)) = self.hem_short(input) {
            arms.ask(Ask {
                at: body.place_at(h),
                need: short.need_mm,
                have: short.have_mm,
                most: short.have_mm,
                ring: None,
                y: Some(h),
                minor: false,
                shoulders: false,
            });
        }

        // Undone from top to bottom.
        for open in self.opens.iter().filter(|o| !o.off) {
            let [Some(a), Some(b)] = self.reach_of(open) else {
                continue;
            };
            let [a, b] = [a.0, b.0].map(|r| self.borders[r as usize].round);
            let top = |r| matches!(r, Round::Neck | Round::Shoulder | Round::Top);
            let bottom = |r| matches!(r, Round::Hem | Round::Leg);
            if top(a) && bottom(b) || top(b) && bottom(a) {
                let mut tally = arms;
                for ask in [leg.worst, leg.named, leg.sure].into_iter().flatten() {
                    tally.ask(ask);
                }
                offer(Way::Undone(open.side), &tally);
            }
        }
        let (mut feet, mut head) = (arms, arms);
        for ask in [leg.worst, leg.named, leg.sure].into_iter().flatten() {
            feet.ask(ask);
        }
        head.bare = bare_shoulders;
        self.trunk(input, &mut feet, &mut head);
        // Just enough over the shoulders is no better than just enough by the feet.
        let by_shoulders = head.verdict().0 == Verdict::Just && head.held().is_some();
        let stepped_in = feet.verdict().0.lets_in() && self.neck_opens();
        let feet_first = bare_shoulders || legs || by_shoulders || stepped_in;
        if feet_first {
            offer(Way::Feet, &feet);
        }
        if !legs {
            offer(Way::Head, &head);
        }
        if !feet_first {
            offer(Way::Feet, &feet);
        }
        // One of the two ways has always been offered.
        let unknown = (Verdict::Unknown, Way::Feet, None, [0.0; PLACES], None);
        let mut best = best.unwrap_or(unknown);
        best.4 = bare_shoulders.then(|| feet.room());
        best
    }

    /// An opening goes down from the neckline: where it lets the hips through, nobody pulls the garment
    /// over the head.
    fn neck_opens(&self) -> bool {
        let neck = |r: u32| {
            matches!(
                self.borders[r as usize].round,
                Round::Neck | Round::Shoulder
            )
        };
        let mut opens = self.opens.iter().filter(|o| !o.off);
        opens.any(|o| self.reach_of(o).iter().flatten().any(|&(r, _)| neck(r)))
    }

    /// What the sections of a leg or of an arm ask, for something `need` mm round.
    fn along_limb(&self, limb: Limb, need: f64, tally: &mut Tally) {
        let leg = matches!(limb, Limb::Leg(_));
        for level in self.sections(limb) {
            let more = self.spread_at(limb, level.h);
            tally.ask(Ask {
                at: if leg { Place::Leg } else { Place::Sleeve },
                need,
                have: level.have + more,
                most: level.most + more,
                ring: None,
                y: leg.then_some(level.h),
                minor: more > OPENED_MM,
                shoulders: false,
            });
        }
    }

    /// The sections of a limb that go all round.
    fn sections(&self, limb: Limb) -> impl Iterator<Item = &Level> + '_ {
        let grid = self.grids[limb.index()];
        self.levels[grid.first..grid.first + grid.count + grid.extra]
            .iter()
            .filter(|l| !l.broken && l.have > 0.0)
    }

    /// What the trunk of the garment asks, by the feet and over the head.
    fn trunk(&self, input: &EntryInput<'_>, feet: &mut Tally, head: &mut Tally) {
        let body = input.body;
        let shoulders = body.girths.shoulders.needed_mm();
        for level in self.sections(Limb::Trunk) {
            let more = self.spread_at(Limb::Trunk, level.h);
            let low = level.h < body.hips_y - BELOW_HIPS_MM;
            let ask = Ask {
                at: body.section_at(level.h),
                need: body.by_feet(level.h),
                have: level.have + more,
                most: level.most + more,
                ring: None,
                y: Some(level.h),
                minor: more > OPENED_MM,
                shoulders: false,
            };
            feet.ask(ask);
            head.over(ask, shoulders);
            head.ask(Ask {
                need: body.by_head(level.h),
                minor: ask.minor || low,
                ..ask
            });
        }
        for (r, b) in (0..).zip(&self.borders) {
            let more = self.spread_of(r);
            let ask = Ask {
                at: Place::Neckline,
                need: body.by_feet(b.h[1]),
                have: b.have + more,
                most: b.have + more,
                ring: Some(r),
                y: None,
                minor: more > OPENED_MM,
                shoulders: false,
            };
            match b.round {
                Round::Neck => {
                    feet.ask(ask);
                    head.ask(Ask {
                        need: body.girths.head.needed_mm(),
                        ..ask
                    });
                }
                // No measure of a head with a shoulder; and never a "no" from it.
                Round::Shoulder => feet.ask(Ask {
                    at: Place::Top,
                    most: f64::INFINITY,
                    ..ask
                }),
                Round::Top | Round::Hem => {
                    let hem = b.round == Round::Hem && b.h[1] < body.hips_y - BELOW_HIPS_MM;
                    let at = if hem {
                        Place::Hem
                    } else {
                        body.place_at(b.h[1])
                    };
                    feet.ask(Ask { at, ..ask });
                    head.over(Ask { at, ..ask }, shoulders);
                    head.ask(Ask {
                        at,
                        need: body.by_head(b.h[1]),
                        ..ask
                    });
                    if let Some(traced) = b.traced {
                        self.hanging(body, b, traced, feet, head);
                    }
                }
                Round::Hole | Round::Leg | Round::Hand(_) => {}
            }
        }
    }

    /// The hem let down that comes shortest of the trunk under the line, by the bound: `None` if none
    /// is short by more than [`NO_ROOM_MM`].
    fn hem_short(&self, input: &EntryInput<'_>) -> Option<(HemShort, f64)> {
        let mut worst: Option<(HemShort, f64)> = None;
        for (ring, b) in (0..).zip(&self.borders) {
            let (Round::Hem, Some(traced)) = (b.round, b.traced) else {
                continue;
            };
            let [from, to] = b.h;
            // Beside a slit the hem is open.
            let slit = |o: &Open| {
                let here = self
                    .reach_of(o)
                    .iter()
                    .flatten()
                    .any(|reach| reach.0 == ring);
                if here && o.kind == Opens::Slit {
                    o.len
                } else {
                    0.0
                }
            };
            let closed = to + self.opens.iter().map(slit).fold(0.0, f64::max);
            let levels = input.trunk.below(from).map(|(h, _)| h);
            for h in levels.take_while(|&h| h > to).chain([to]) {
                if h < closed - SAME_MM {
                    continue;
                }
                let Some(need) = input.body.round_at(input.trunk, h) else {
                    continue;
                };
                let share = ((from - h) / (from - to).max(SAME_MM)).clamp(0.0, 1.0);
                let at = |line: f64| line + (b.have - line) * share;
                let (have, most) = (at(traced[0]), at(traced[1].max(b.have)));
                let short = HemShort {
                    ring,
                    need_mm: need,
                    have_mm: have,
                };
                let room = |s: &HemShort| s.have_mm - s.need_mm;
                if worth(most - need) == Verdict::No
                    && worst.is_none_or(|(old, _)| room(&short) < room(&old))
                {
                    worst = Some((short, h));
                }
            }
        }
        worst
    }

    /// The sections of a hem between the line traced and the border it was lengthened to. The
    /// girth goes evenly from one to the other and what must pass changes at the hips and a
    /// little below: those heights are enough.
    fn hanging(
        &self,
        body: &EntryBody,
        b: &Border,
        traced: [f64; 2],
        feet: &mut Tally,
        head: &mut Tally,
    ) {
        let [from, to] = b.h;
        let low = body.hips_y - BELOW_HIPS_MM;
        for (h, below) in [
            (from, from < low),
            (body.bust_y, false),
            (body.hips_y, false),
            (low - SAME_MM, true),
        ] {
            // The line itself always; the others between the two.
            if h > from || h < to {
                continue;
            }
            let share = (from - h) / (from - to).max(SAME_MM);
            let more = self.spread_at(Limb::Trunk, h);
            let ask = Ask {
                at: body.place_at(h),
                need: body.by_feet(h),
                have: traced[0] + (b.have - traced[0]) * share + more,
                // The line itself is where it was traced, whatever hangs from it.
                most: more
                    + if share > 0.0 {
                        traced[1].max(b.have)
                    } else {
                        traced[1]
                    },
                ring: None,
                y: Some(h),
                minor: more > OPENED_MM,
                shoulders: false,
            };
            feet.ask(ask);
            head.over(ask, body.girths.shoulders.needed_mm());
            head.ask(Ask {
                need: body.by_head(h),
                minor: ask.minor || below,
                ..ask
            });
        }
    }
}

/// The length on the pattern of the segment where the plane `level` cuts a triangle with its
/// corners at heights `h` on the body and `uv` on the pattern.
fn segment(h: [f64; 3], uv: [DVec2; 3], level: f64) -> f64 {
    let up = h.map(|y| y >= level);
    // The corner alone on its side.
    let k = match up {
        [a, b, c] if a == b && b == c => return 0.0,
        [a, b, c] if b == c && a != b => 0,
        [a, _, c] if a == c => 1,
        _ => 2,
    };
    let to = |j: usize| uv[k].lerp(uv[j], (level - h[k]) / (h[j] - h[k]));
    to((k + 1) % 3).distance(to((k + 2) % 3))
}

/// What edge `e` of `piece` gained by being opened, if it was.
fn gain_of(input: &EntryInput<'_>, piece: &EntryPiece<'_>, e: usize, sleeve: bool) -> Option<Gain> {
    let len = |of: &PatternPiece| of.edges.get(e).map(|e| e.len_mm);
    let (traced, hemmed, opened) = (len(piece.outline)?, len(piece.hemmed)?, len(piece.opened)?);
    if opened - hemmed < OPENED_MM {
        return None;
    }
    let middle = piece.middle_of(e)?;
    let limb = if sleeve {
        Limb::Arm(usize::from(middle.x < 0.0))
    } else {
        Limb::Trunk
    };
    let edge_h = height(input.body, limb, middle);
    // The far side is the edge furthest from it, where it is printed.
    let mut far_h = edge_h;
    for k in 0..piece.mesh.rim_arcs.len() {
        let Some(middle) = piece.middle_of(k) else {
            continue;
        };
        let h = height(input.body, limb, middle);
        let h = if k == e { h } else { h - drop_of(piece, k) };
        if (h - edge_h).abs() > (far_h - edge_h).abs() {
            far_h = h;
        }
    }
    let rim = piece.mesh.rim.iter();
    let rim = rim.filter_map(|&v| Some(height(input.body, limb, *piece.pos.get(v as usize)?)));
    let far = |a: f64, b: f64| {
        if (b - edge_h).abs() > (a - edge_h).abs() {
            b
        } else {
            a
        }
    };
    // The two sides of the edge are stiff, and only turn.
    let turn = corner_turn(piece.opened, e)? - corner_turn(piece.hemmed, e)?;
    let turn = turn.rem_euclid(TAU);
    let sewn = input
        .pieces
        .iter()
        .position(|p| p.region == piece.region)
        .is_some_and(|p| input.seams.seam_of(p, e).is_some());
    Some(Gain {
        edge_h,
        far_h,
        end_h: rim.fold(far_h, far),
        drop: drop_of(piece, e),
        mm: opened - hemmed,
        most: (opened - traced).max(opened - hemmed),
        turn: turn.min(TAU - turn),
        gathered: sewn || piece.gathered(e),
    })
}

/// The angle from the way the outline of `piece` comes to edge `e` to the way it goes on after it,
/// radians.
fn corner_turn(piece: &PatternPiece, e: usize) -> Option<f64> {
    let n = piece.edges.len();
    let of = |e: usize| {
        let line = &piece.edges.get(e % n.max(1))?.line;
        piece.points.get(line.start as usize..line.end as usize)
    };
    let way = |pair: &[DVec2]| (pair[1] - pair[0]).try_normalize();
    let before = of(e + n - 1)?.windows(2).rev().find_map(way)?;
    let after = of(e + 1)?.windows(2).find_map(way)?;
    Some(before.angle_to(after))
}

/// How much edge `e` of `piece` was lowered, mm: what a hem adds to the edges it is between,
/// the lips of a dart included. 0 for an edge that is where it was traced.
fn drop_of(piece: &EntryPiece<'_>, e: usize) -> f64 {
    let n = piece.hemmed.edges.len().max(1);
    let before = prolonged_mm(piece.hemmed, (e + n - 1) % n)[1];
    before.max(prolonged_mm(piece.hemmed, (e + 1) % n)[0])
}

/// Reads ring `r`.
fn border(input: &EntryInput<'_>, r: usize, round: Round) -> Option<Border> {
    let ring = input.rings.rings.get(r)?;
    let (mut length, mut high, mut low) = (0.0, 0.0, 0.0);
    let mut traced = [0.0; 2];
    let (mut dropped, mut gathered) = (false, false);
    let edges = input.rings.edges_of(r);
    for (i, e) in edges.iter().enumerate() {
        let piece = input.pieces.get(e.piece as usize)?;
        let edge = e.edge as usize;
        let own = piece.outline.edges.get(edge)?.len_mm;
        let middle = piece.middle_of(edge)?;
        let y = middle.y;
        let drop = drop_of(piece, edge);
        dropped |= drop > OPENED_MM;
        gathered |= piece.gathered(edge);
        high += y * own;
        low += (y - drop) * own;
        length += own;
        let sleeve = matches!(round, Round::Hand(true));
        let limb = if sleeve {
            Limb::Arm(usize::from(middle.x < 0.0))
        } else {
            Limb::Trunk
        };
        let of_piece = |o: &&RingEdge| (o.piece, o.place) == (e.piece, e.place);
        // What the other edges of the piece gained is counted once.
        let first = !edges[..i].iter().any(|o| of_piece(&o));
        let mut more = [0.0; 2];
        for k in 0..piece.opened.edges.len() {
            let on_ring = |o: &RingEdge| of_piece(&o) && o.edge as usize == k;
            if k != edge && (!first || edges.iter().any(on_ring)) {
                continue;
            }
            if let Some(gain) = gain_of(input, piece, k, sleeve) {
                let [mm, most] = if k == edge {
                    gain.at(gain.edge_h)
                } else {
                    gain.at_far_line(height(input.body, limb, middle))
                };
                more[0] += mm;
                more[1] += most;
            }
        }
        traced[0] += own + more[0];
        traced[1] += own + more[1];
    }
    Some(Border {
        round,
        have: ring.sewn_mm,
        h: [high / length, low / length],
        // A gathered hem is let out just above: nothing to say of the line traced.
        traced: (dropped && !gathered).then_some(traced),
    })
}

/// A seam that can be opened from a border on, and those it goes on into.
#[derive(Clone, Copy)]
struct Chain {
    side: OpenSide,
    /// Per seam: which, its edge, its length, and whether the chain runs as the outline does.
    links: [Option<ChainLink>; MAX_CHAIN],
    len: f64,
    /// It ends on a border too.
    through: bool,
    /// Where the opening starts: 0 on a border, [`CLOSURE_CLEAR_MM`] past another seam. The
    /// lengths along the chain are counted from its start.
    from: f64,
}

#[derive(Clone, Copy)]
struct ChainLink {
    seam: u32,
    piece: u32,
    edge: u32,
    len: f64,
    forward: bool,
}

impl Chain {
    /// How much a zip of `mm` opens: one that would stop within [`CLOSURE_CLEAR_MM`] of the end
    /// of a link, where another seam may cross, stops before it (`scene::closures`).
    fn opened_mm(&self, mm: f64) -> f64 {
        let (mut end, mut out) = (0.0, mm);
        for link in self.links.iter().flatten() {
            end += link.len;
            if end < self.len - SAME_MM && (mm - end).abs() < CLOSURE_CLEAR_MM {
                out = out.min(end - CLOSURE_CLEAR_MM).max(0.0);
            }
        }
        out
    }

    /// The most whole steps of a zip that stops short of the end.
    fn steps(&self) -> u32 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a seam is metres at most"
        )]
        let steps = ((self.len - CLOSURE_CLEAR_MM) / CLOSURE_STEP_MM).max(0.0) as u32;
        steps
    }

    /// The same, ended where it would go on from the body of the garment into the seam of a
    /// sleeve: no zip goes round an armhole.
    fn short_of_armhole(mut self, input: &EntryInput<'_>, sleeve: &[bool]) -> Self {
        let on_sleeve = |link: &ChainLink| {
            let sides = &input.seams.seams[link.seam as usize].sides;
            sides.iter().any(|s| sleeve[s.piece as usize])
        };
        let mut links = self.links.iter().flatten();
        if links.next().is_some_and(on_sleeve) {
            return self;
        }
        if let Some(n) = links.position(on_sleeve) {
            self.links[n + 1..].fill(None);
            self.len = self.links.iter().flatten().map(|l| l.len).sum();
            self.through = false;
        }
        self
    }

    /// The lines it is along.
    fn curves<'a>(&'a self, input: &'a EntryInput<'_>) -> impl Iterator<Item = CurveId> + 'a {
        let links = self.links.iter().flatten();
        links.map(|l| input.pieces[l.piece as usize].curve_of(l.edge as usize))
    }

    /// The spans of an opening that ends `mm` along.
    fn spans(&self, mm: f64) -> impl Iterator<Item = OpenSpan> + '_ {
        let mut start = 0.0;
        self.links.iter().flatten().filter_map(move |link| {
            let (low, high) = ((self.from - start).max(0.0), (mm - start).min(link.len));
            start += link.len;
            (low < high).then_some(OpenSpan {
                piece: link.piece,
                edge: link.edge,
                mm: if link.forward {
                    [low, high]
                } else {
                    [link.len - high, link.len - low]
                },
            })
        })
    }
}

/// Side 0 of seam `s`, if a zip can go into it: joined to another piece or to the copy, flat.
fn openable(input: &EntryInput<'_>, s: usize) -> Option<ChainLink> {
    let seam = input.seams.seams.get(s)?;
    if seam.kind != SeamKind::Join || seam.gather().is_some() {
        return None;
    }
    let side = seam.sides[0];
    let piece = input.pieces.get(side.piece as usize)?;
    Some(ChainLink {
        seam: small(s),
        piece: side.piece,
        edge: side.edge,
        len: piece.opened.edges.get(side.edge as usize)?.len_mm,
        forward: true,
    })
}

/// The vertices of the cut at the start and at the end of a link, and where they are.
fn link_ends(input: &EntryInput<'_>, link: &ChainLink) -> Option<[(u32, DVec3); 2]> {
    let piece = input.pieces.get(link.piece as usize)?;
    let arc = piece.mesh.rim_arcs.get(link.edge as usize)?;
    let at = |k: u32| {
        let v = *piece
            .mesh
            .rim
            .get(k as usize % piece.mesh.rim.len().max(1))? as usize;
        Some((*piece.mesh.source.get(v)?, *piece.pos.get(v)?))
    };
    let (a, b) = (at(arc.rim.start)?, at(arc.rim.end)?);
    Some(if link.forward { [a, b] } else { [b, a] })
}

/// The ring that passes the start of a link, or its end.
fn ring_at(input: &EntryInput<'_>, link: &ChainLink, end: bool) -> Option<usize> {
    let count = (input.pieces.get(link.piece as usize)?).opened.edges.len();
    let corner = if link.forward == end {
        (link.edge as usize + 1) % count.max(1)
    } else {
        link.edge as usize
    };
    (input.rings).through(link.piece as usize, corner, RingPlace::default())
}

/// The chain that starts with `first`.
fn chain_of(input: &EntryInput<'_>, first: ChainLink) -> Option<Chain> {
    let twin = |s: u32| input.seams.seams[s as usize].sides[1].twin;
    let seam = &input.seams.seams[first.seam as usize];
    let side = if twin(first.seam) {
        match input.pieces[first.piece as usize].centre_of(first.edge as usize) {
            Some(c) if c.side == CentreSide::Front => OpenSide::Front,
            _ => OpenSide::Back,
        }
    } else if input.mirror {
        OpenSide::Left
    } else {
        OpenSide::Line
    };
    let mut chain = Chain {
        side,
        links: [None; MAX_CHAIN],
        len: first.len,
        through: ring_at(input, &first, true).is_some(),
        from: 0.0,
    };
    chain.links[0] = Some(first);
    let (mut last, mut run) = (first, seam.run);
    for n in 1..MAX_CHAIN {
        if chain.through {
            break;
        }
        let [from, to] = link_ends(input, &last)?;
        let along = (to.1 - from.1).normalize_or_zero();
        let next = (0..input.seams.seams.len())
            .filter(|&s| chain.links.iter().flatten().all(|l| l.seam as usize != s))
            .filter(|&s| twin(small(s)) == twin(first.seam))
            .filter_map(|s| openable(input, s))
            .flat_map(|l| [true, false].map(|forward| ChainLink { forward, ..l }))
            .filter_map(|l| {
                let [a, b] = link_ends(input, &l)?;
                // The same point of the body; or, over the mouth of a dart, the same run.
                let same_run = input.seams.seams[l.seam as usize].run == run
                    && a.1.distance(to.1) < b.1.distance(to.1);
                let cos = (b.1 - a.1).normalize_or_zero().dot(along);
                ((a.0 == to.0 || same_run) && cos >= GOES_ON_COS).then_some((cos, l))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, link)) = next else {
            break;
        };
        chain.links[n] = Some(link);
        chain.len += link.len;
        chain.through = ring_at(input, &link, true).is_some();
        run = input.seams.seams[link.seam as usize].run;
        last = link;
    }
    Some(chain)
}

/// A zip down `link` from the seam that ends it above, with no border there: the side of a
/// garment with sleeves, sewn above and below the zip. Not along an armhole, nor down a sleeve.
fn side_below(input: &EntryInput<'_>, sleeve: &[bool], link: ChainLink) -> Option<Chain> {
    let on_sleeve = |s: &SeamSide| sleeve.get(s.piece as usize) == Some(&true);
    let seam = &input.seams.seams[link.seam as usize];
    let [from, to] = link_ends(input, &link)?;
    let falls = -(to.1 - from.1).normalize_or_zero().y >= GOES_ON_COS;
    if !falls || seam.sides[1].twin || seam.sides.iter().any(on_sleeve) {
        return None;
    }
    // Not the middle of a seam that goes on above.
    let goes_on = (0..input.seams.seams.len())
        .filter(|&s| small(s) != link.seam)
        .filter_map(|s| openable(input, s))
        .flat_map(|l| [true, false].map(|forward| ChainLink { forward, ..l }))
        .filter(|l| {
            !input.seams.seams[l.seam as usize]
                .sides
                .iter()
                .any(on_sleeve)
        })
        .filter_map(|l| link_ends(input, &l))
        .any(|[a, b]| {
            let along = (b.1 - a.1).normalize_or_zero();
            b.0 == from.0 && along.dot((to.1 - from.1).normalize_or_zero()) >= GOES_ON_COS
        });
    (!goes_on).then_some(Chain {
        from: CLOSURE_CLEAR_MM,
        ..chain_of(input, link)?
    })
}

/// The lines an opening that ends `mm` along `chain` is on, as the document asks for them: each
/// but the last whole.
fn parts_of(input: &EntryInput<'_>, chain: &Chain, mm: f64) -> [Option<RemedyPart>; MAX_PARTS] {
    let mut parts = [None; MAX_PARTS];
    let mut n = 0;
    let mut left = mm;
    for link in chain.links.iter().flatten() {
        if left <= 0.0 {
            break;
        }
        let piece = &input.pieces[link.piece as usize];
        let (curve, from_start) = if let Some(c) = piece.centre_of(link.edge as usize) {
            // The start of a centre is its top.
            let down = link_ends(input, link).is_some_and(|[a, b]| a.1.y >= b.1.y);
            let curve = match c.side {
                CentreSide::Front => CurveId::CENTRE_FRONT,
                CentreSide::Back => CurveId::CENTRE_BACK,
            };
            (curve, down)
        } else {
            let arc = &piece.mesh.rim_arcs[link.edge as usize];
            (CurveId(arc.curve), link.forward != arc.reversed)
        };
        let here = left.min(link.len);
        let whole = left >= link.len;
        left -= link.len;
        let last: Option<&mut RemedyPart> = parts[..n].last_mut().and_then(Option::as_mut);
        if let Some(part) = last.filter(|p| p.curve == curve) {
            part.mm = part.mm.map(|mm| mm + here);
            continue;
        }
        if n == MAX_PARTS {
            break;
        }
        // The line before goes on into this one: all of it is open.
        if let Some(part) = n.checked_sub(1).and_then(|k| parts[k].as_mut()) {
            part.mm = None;
        }
        parts[n] = Some(RemedyPart {
            curve,
            from: if from_start {
                ClosureFrom::Start
            } else {
                ClosureFrom::End
            },
            mm: (!(whole && chain.through && left <= 0.0)).then_some(here),
        });
        n += 1;
    }
    // A zip is as long as it opens.
    if let Some(part) = parts[0].as_mut() {
        part.mm = part.mm.map(|mm| mm - chain.from);
    }
    // The document takes whole steps: on the last line up, or it would be too short.
    if let Some(part) = n.checked_sub(1).and_then(|k| parts[k].as_mut()) {
        part.mm = part
            .mm
            .map(|mm| ((mm - 1e-6) / CLOSURE_STEP_MM).ceil().max(1.0) * CLOSURE_STEP_MM);
    }
    parts
}

impl EntryWork {
    /// The verdict with an opening `mm` long along `chain` in place of those on its side, and of
    /// the one found by itself. With a waistband the worse of that and of the garment with the
    /// zips on other lines still there: a longer one of them is where the band starts.
    fn with(&mut self, input: &EntryInput<'_>, chain: &Chain, mm: f64) -> Verdict {
        let alone = self.try_on(input, chain, mm, |o| o.side == chain.side);
        if !self.banded.contains(&true) {
            return alone;
        }
        let on = |curve: CurveId| chain.curves(input).any(|c| c == curve);
        let beside = self.try_on(input, chain, mm, |o| {
            o.reach
                .iter()
                .flatten()
                .any(|end| end.start.is_some_and(|s| on(s.curve)))
        });
        if rank(beside) < rank(alone) {
            beside
        } else {
            alone
        }
    }

    /// The verdict with an opening `mm` long along `chain` in place of those `gone`.
    fn try_on(
        &mut self,
        input: &EntryInput<'_>,
        chain: &Chain,
        mm: f64,
        gone: impl Fn(&Open) -> bool,
    ) -> Verdict {
        for open in &mut self.opens {
            open.off = open.kind == Opens::Found || open.kind != Opens::Cuff && gone(open);
        }
        self.best_with(input, &[(*chain, mm)]).0
    }

    /// The best way in with the openings `puts` beside those that are not off; none is off after.
    fn best_with(&mut self, input: &EntryInput<'_>, puts: &[(Chain, f64)]) -> Best {
        let (opens, stretches) = (self.opens.len(), self.stretches.len());
        for (chain, mm) in puts {
            let spans = chain.spans(chain.opened_mm(*mm));
            let kind = (Opens::Closure, false);
            self.open(input, chain.side, kind, spans, ALL_HEIGHTS);
        }
        let best = self.best(input);
        self.opens.truncate(opens);
        self.stretches.truncate(stretches);
        for open in &mut self.opens {
            open.off = false;
        }
        best
    }

    /// The seam to open, and how much of it at least: one on the side that is open already but
    /// too little, so that the garment has one opening and not two; else the centre back if it
    /// is enough, else the centre front, else a side; of two alike the shorter opening. An opening that is
    /// only just enough is proposed if no longer one on the seam does better.
    fn remedy(&mut self, input: &EntryInput<'_>) -> Option<Remedy> {
        let mut found: Option<Remedy> = None;
        let opened: [bool; 4] = [
            OpenSide::Back,
            OpenSide::Front,
            OpenSide::Left,
            OpenSide::Line,
        ]
        .map(|side| {
            let mut opens = self.opens.iter();
            opens.any(|o| o.side == side && o.kind != Opens::Cuff)
        });
        let order = |side: OpenSide| (!opened[side as usize], side);
        for s in 0..input.seams.seams.len() {
            let Some(link) = openable(input, s) else {
                continue;
            };
            for forward in [true, false] {
                let link = ChainLink { forward, ..link };
                if ring_at(input, &link, false).is_none() || self.starts_on_hem(input, &link) {
                    continue;
                }
                let Some(chain) = chain_of(input, link) else {
                    continue;
                };
                if found.is_some_and(|f| order(f.side) < order(chain.side)) {
                    continue;
                }
                let Some(mm) = self.shortest(input, &chain) else {
                    continue;
                };
                if found.is_none_or(|f| (order(chain.side), mm) < (order(f.side), f.mm)) {
                    found = Some(Remedy {
                        side: chain.side,
                        mm,
                        seam: link.seam,
                        parts: parts_of(input, &chain, mm),
                    });
                }
            }
        }
        found
    }

    /// The shortest opening along `chain` that is enough, mm. The verdict never gets worse as
    /// it grows, so it is found by halves.
    fn shortest(&mut self, input: &EntryInput<'_>, chain: &Chain) -> Option<f64> {
        let steps = chain.steps();
        let mm = |k: u32| f64::from(k) * CLOSURE_STEP_MM;
        let most = if steps == 0 {
            Verdict::No
        } else {
            self.with(input, chain, mm(steps))
        };
        if rank(most) < rank(Verdict::Just) {
            // Nothing short of the whole seam.
            let whole =
                chain.through && rank(self.with(input, chain, chain.len)) >= rank(Verdict::Just);
            return whole.then_some(chain.len);
        }
        let (mut low, mut high) = (0, steps);
        while high - low > 1 {
            let k = u32::midpoint(low, high);
            if rank(self.with(input, chain, mm(k))) >= rank(most) {
                high = k;
            } else {
                low = k;
            }
        }
        Some(mm(high))
    }

    /// The seams to open: one ([`Self::remedy`]); else one more beside the zips that stay; else
    /// the two that are enough together, by the same order of the sides and then the shortest.
    fn remedies(&mut self, input: &EntryInput<'_>) -> [Option<Remedy>; 2] {
        if let Some(one) = self.remedy(input) {
            return [Some(one), None];
        }
        let mut chains = std::mem::take(&mut self.chains);
        chains.clear();
        for s in 0..input.seams.seams.len() {
            let ways = openable(input, s).into_iter();
            let ways = ways.flat_map(|l| [true, false].map(|forward| ChainLink { forward, ..l }));
            chains.extend(
                ways.filter(|l| !self.starts_on_hem(input, l))
                    .filter_map(|l| match ring_at(input, &l, false) {
                        Some(_) => chain_of(input, l),
                        None => side_below(input, &self.sleeve, l),
                    })
                    .map(|c| c.short_of_armhole(input, &self.sleeve))
                    .filter(|c| c.through || c.steps() > 0),
            );
        }
        let mut one: Option<(Chain, f64)> = None;
        for &chain in &chains {
            let mut puts = [(chain, 0.0)];
            if self.fit(input, &mut puts)
                && one.is_none_or(|b| (chain.side, puts[0].1) < (b.0.side, b.1))
            {
                one = Some(puts[0]);
            }
        }
        let mut two: Option<[(Chain, f64); 2]> = None;
        if one.is_none() {
            let key = |p: &[(Chain, f64); 2]| {
                let [a, b] = [p[0].0.side, p[1].0.side];
                (a.min(b), a.max(b), p[0].1 + p[1].1)
            };
            for (i, a) in chains.iter().enumerate() {
                for b in &chains[i + 1..] {
                    // A line takes one zip.
                    if a.curves(input).any(|c| b.curves(input).any(|d| c == d)) {
                        continue;
                    }
                    let mut puts = [(*a, 0.0), (*b, 0.0)];
                    if self.fit(input, &mut puts) && two.is_none_or(|t| key(&puts) < key(&t)) {
                        two = Some(puts);
                    }
                }
            }
        }
        self.chains = chains;
        let remedy = |(chain, mm): (Chain, f64)| {
            Some(Remedy {
                side: chain.side,
                mm: mm - chain.from,
                seam: chain.links[0]?.seam,
                parts: parts_of(input, &chain, mm),
            })
        };
        match (one, two) {
            (Some(one), _) => [remedy(one), None],
            (None, Some(two)) => two.map(remedy),
            (None, None) => [None; 2],
        }
    }

    /// Gives `puts` the shortest lengths that are enough together, the first of them first, with
    /// the zips on other lines still there: the garment as it is after the tap. `false` if no
    /// lengths are.
    fn fit(&mut self, input: &EntryInput<'_>, puts: &mut [(Chain, f64)]) -> bool {
        let step = |k: u32| f64::from(k) * CLOSURE_STEP_MM;
        for (chain, mm) in &mut *puts {
            *mm = step(chain.steps());
        }
        let mut most = self.beside(input, puts).0;
        if rank(most) < rank(Verdict::Just) {
            // Nothing short of the whole seam.
            for (chain, mm) in puts.iter_mut().filter(|p| p.0.through) {
                *mm = chain.len;
            }
            let best = self.beside(input, puts);
            most = best.0;
            // A millimetre less is not worth one zip more.
            let sum = |short: &[f64; PLACES]| short.iter().sum::<f64>();
            if most == Verdict::No && sum(&best.3) < sum(&self.least.0) - 1.0 {
                self.least = (best.3, u8::try_from(puts.len()).unwrap_or(u8::MAX));
            }
        }
        if rank(most) < rank(Verdict::Just) {
            return false;
        }
        for i in 0..puts.len() {
            let (longest, steps) = (puts[i].1, puts[i].0.steps());
            // One step too many stands for the length it has.
            let (mut low, mut high) = (0, steps + 1);
            while high - low > 1 {
                let k = u32::midpoint(low, high);
                puts[i].1 = step(k);
                if rank(self.beside(input, puts).0) >= rank(most) {
                    high = k;
                } else {
                    low = k;
                }
            }
            puts[i].1 = if high > steps { longest } else { step(high) };
        }
        true
    }

    /// The best way in with the openings `puts` in place of the zips on their lines, and of the
    /// opening found by itself. Nor is a slit on those lines counted: it gives way to the zip,
    /// and how much of it is left only `scene::closures` knows.
    fn beside(&mut self, input: &EntryInput<'_>, puts: &[(Chain, f64)]) -> Best {
        let on = |s: &Stretch| {
            let mut lines = puts.iter().flat_map(|(chain, _)| chain.curves(input));
            lines.any(|c| c == s.curve)
        };
        for open in &mut self.opens {
            open.off = match open.kind {
                Opens::Found => true,
                Opens::Cuff => false,
                Opens::Slit | Opens::Closure => self.stretches[open.first..open.end].iter().any(on),
            };
        }
        self.best_with(input, puts)
    }

    /// The borders of [`Entry::finish`].
    fn finish(&self, body: &EntryBody) -> [Option<FinishBorder>; MAX_FINISH] {
        let mut out = [None; MAX_FINISH];
        let kinds = (0..).zip(&self.borders).filter_map(|(r, b)| {
            let at = match b.round {
                Round::Neck => Place::Neckline,
                Round::Shoulder => Place::Top,
                Round::Top if b.at_waist(body) => Place::Waist,
                Round::Top => Place::Bust,
                Round::Hand(false) => Place::Armhole,
                Round::Hand(true) | Round::Hem | Round::Leg | Round::Hole => return None,
            };
            let ends = || {
                let ends = self.opens.iter().flat_map(|o| o.reach.iter().flatten());
                ends.filter(|end| end.ring == r)
            };
            let mut open = ends().filter_map(|end| end.centre);
            Some(FinishBorder {
                at,
                mm: b.have,
                open: ends().next().is_some(),
                ring: r,
                centres: [open.next(), open.next()],
            })
        });
        let top = kinds.clone().filter(|b| b.at != Place::Armhole);
        let arms = kinds.filter(|b| b.at == Place::Armhole);
        for (slot, border) in out.iter_mut().zip(top.chain(arms)) {
            *slot = Some(border);
        }
        out
    }

    /// Per border, whether an elastic can go there.
    fn elastics<'a>(&'a self, body: &'a EntryBody) -> impl Iterator<Item = Option<ElasticAt>> + 'a {
        self.borders.iter().map(move |b| match b.round {
            Round::Top if b.at_waist(body) => Some(ElasticAt::Waist),
            Round::Hand(true) => Some(ElasticAt::Sleeve),
            Round::Leg => Some(ElasticAt::Leg),
            Round::Top
            | Round::Neck
            | Round::Shoulder
            | Round::Hand(false)
            | Round::Hem
            | Round::Hole => None,
        })
    }

    /// [`Entry::sleeves`].
    fn sleeves(&self) -> [Option<u32>; 2] {
        let ends = (0..).zip(&self.borders);
        let mut ends = ends.filter(|(_, b)| b.round == Round::Hand(true));
        [(); 2].map(|()| Some(ends.next()?.0))
    }

    /// [`Entry::hems`]: the borders of the legs, and that round both where the garment hangs below
    /// the hips. The body does not go in there: a border at the waist, of a bodice, is no hem.
    fn hems(&self, body: &EntryBody) -> [Option<u32>; 2] {
        let below = body.hips_y - BELOW_HIPS_MM;
        let ends = (0..).zip(&self.borders);
        let mut ends = ends.filter(|(_, b)| match b.round {
            Round::Leg => true,
            Round::Hem => b.h[1] < below,
            _ => false,
        });
        [(); 2].map(|()| Some(ends.next()?.0))
    }

    /// Whether a zip along `link` would start from a hem.
    fn starts_on_hem(&self, input: &EntryInput<'_>, link: &ChainLink) -> bool {
        let ring = ring_at(input, link, false).map(small);
        ring.is_some() && self.hems(input.body).contains(&ring)
    }

    /// What the borders of the garment go round.
    fn read_rounds(&mut self, input: &EntryInput<'_>) -> Result<(), Silence> {
        if input.pieces.is_empty() {
            return Err(Silence::NoPieces);
        }
        let ready = input.pieces.iter().all(|p| {
            let edges = p.mesh.rim_arcs.len();
            edges > 0
                && [p.outline, p.hemmed, p.opened]
                    .iter()
                    .all(|o| o.edges.len() == edges)
                && p.uv.len() == p.pos.len()
        });
        if !ready || !input.body.is_whole() {
            return Err(Silence::NotReady);
        }
        self.read_parts(input)?;
        self.read_borders(input)
    }

    fn read(&mut self, input: &EntryInput<'_>) -> Result<(), Silence> {
        self.read_rounds(input)?;
        self.read_sections(input, false);
        self.read_bands(input);
        self.stretches.clear();
        self.opens.clear();
        let mut first = 0;
        for listed in &input.openings.list {
            let (side, end) = (listed.side, listed.end as usize);
            let spans = input.openings.spans[first..end].iter().copied();
            first = end;
            let kind = (listed.kind, listed.copy);
            let whole = self.open(input, side, kind, spans.clone(), ALL_HEIGHTS);
            let reach = self.opens.last().map_or([None; 2], |o| o.reach);
            // All round a closed line, away from any border: the garment comes in two.
            if listed.ends_open && reach[0].is_none() {
                return Err(Silence::Shape);
            }
            let both = reach[1].is_some();
            // Open above and below, sewn between.
            if !whole
                && both
                && matches!(side, OpenSide::Back | OpenSide::Front)
                && !self.part(input, side, kind, &spans)
            {
                return Err(Silence::Unsure);
            }
        }
        Ok(())
    }
}

/// The places something is missing at, the most first.
fn widen(short: &[f64; PLACES]) -> [Option<Widen>; PLACES] {
    let mut out = [
        Place::Neckline,
        Place::Top,
        Place::Bust,
        Place::Waist,
        Place::Hips,
        Place::Hem,
        Place::Leg,
        Place::Sleeve,
        Place::Armhole,
    ]
    .map(|at| {
        let mm = short[at as usize];
        (mm > 0.0).then_some(Widen { at, mm })
    });
    let mm = |w: &Option<Widen>| w.map_or(0.0, |w| w.mm);
    out.sort_unstable_by(|a, b| mm(b).total_cmp(&mm(a)));
    out
}

/// Whether the garment of `input` can be put on. See the [module docs](self).
///
/// A pure function of the input, whatever `work` held. Allocates nothing once `work` has been
/// used with the garment.
pub fn check(input: &EntryInput<'_>, work: &mut EntryWork) -> Entry {
    let _span = tracing::trace_span!("entry").entered();
    if let Err(why) = work.read(input) {
        return Entry::silent(why);
    }
    let (verdict, way, at, short, by_feet_mm) = work.best(input);
    let one_shoulder = work.borders.iter().any(|b| b.round == Round::Shoulder);
    let (finish, sleeves) = (work.finish(input.body), work.sleeves());
    let elastics = {
        let places = (0..).zip(work.elastics(input.body));
        let mut places = places.filter_map(|(ring, at)| Some((ring, at?)));
        [(); MAX_ELASTICS].map(|()| places.next())
    };
    let hems = work.hems(input.body);
    if verdict == Verdict::Unknown {
        // Whether it can be put on is not known; with which zip it surely can, is.
        work.least = (short, 0);
        let [remedy, also] = work.remedies(input);
        return Entry {
            remedy,
            also,
            one_shoulder,
            finish,
            sleeves,
            elastics,
            hems,
            ..Entry::silent(Silence::Unsure)
        };
    }
    let knit = verdict == Verdict::No && input.knit;
    let shut = verdict == Verdict::No && !knit;
    work.least = (short, 0);
    let [remedy, also] = if shut {
        work.remedies(input)
    } else {
        [None; 2]
    };
    let (widen, widen_zips) = if shut && remedy.is_none() {
        (widen(&work.least.0), work.least.1)
    } else {
        ([None; PLACES], 0)
    };
    Entry {
        verdict: if knit { Verdict::Stretch } else { verdict },
        way: Some(way),
        at: at.map(|a| a.at),
        need_mm: at.map_or(0.0, |a| a.need),
        have_mm: at.map_or(0.0, |a| a.have),
        shoulders: at.is_some_and(|a| a.shoulders),
        ring: at.and_then(|a| a.ring),
        section_y: at.and_then(|a| a.y),
        remedy,
        also,
        widen,
        widen_zips,
        one_shoulder,
        hem_short: work
            .hem_short(input)
            .filter(|_| !input.knit)
            .map(|found| found.0),
        by_feet_mm,
        nowhere_open: input.openings.is_empty(),
        finish,
        sleeves,
        elastics,
        hems,
        silence: None,
    }
}

/// Per ring of `input.rings`, the border it is for an elastic (M11), into `out`; `None` for the others.
///
/// `input.bands` and `input.openings` are not read. Allocates nothing once `work` has been used with
/// the garment.
///
/// # Errors
///
/// Why the borders cannot be told apart: half a garment, two of them, a piece still to flatten.
pub fn elastic_places(
    input: &EntryInput<'_>,
    work: &mut EntryWork,
    out: &mut Vec<Option<ElasticAt>>,
) -> Result<(), Silence> {
    out.clear();
    work.read_rounds(input)?;
    out.extend(work.elastics(input.body));
    Ok(())
}

/// The middle of border `r` of `input.rings` on the body, as traced, and how far below it the garment ends,
/// mm.
pub fn border_end(input: &EntryInput<'_>, r: usize) -> Option<(DVec3, f64)> {
    let (mut at, mut drop, mut len) = (DVec3::ZERO, 0.0, 0.0);
    for e in input.rings.edges_of(r) {
        let (piece, edge) = (input.pieces.get(e.piece as usize)?, e.edge as usize);
        let own = piece.outline.edges.get(edge)?.len_mm;
        at += piece.middle_of(edge)? * own;
        drop += drop_of(piece, edge) * own;
        len += own;
    }
    (len > 0.0).then(|| (at / len, drop / len))
}

/// The least of the seam of a sleeve left open above a cuff, mm; the most, if the hand needs it.
pub const CUFF_OPENS_MM: f64 = 80.0;
/// See [`CUFF_OPENS_MM`].
pub const CUFF_OPENS_MAX_MM: f64 = 120.0;

/// The seam of a sleeve to leave open above a cuff.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CuffSeam {
    /// The girth of the end of the sleeve, as sewn, mm.
    pub ring_mm: f64,
    /// A side of the seam: its piece and edge, and how long that is.
    pub piece: u32,
    pub edge: u32,
    pub edge_mm: f64,
    /// The seam ends at the cuff where the edge starts, not where it ends.
    pub from_start: bool,
}

impl CuffSeam {
    /// The end `mm` long of the seam, on that side.
    pub fn span(&self, mm: f64) -> OpenSpan {
        OpenSpan {
            piece: self.piece,
            edge: self.edge,
            mm: if self.from_start {
                [0.0, mm]
            } else {
                [self.edge_mm - mm, self.edge_mm]
            },
        }
    }
}

/// How much of `seam` to leave open for the hand to pass, mm, and what the hand then finds from
/// there up: the least from [`CUFF_OPENS_MM`] to [`CUFF_OPENS_MAX_MM`], in steps of
/// [`CLOSURE_STEP_MM`], that no longer one does better than. It never sews less than
/// [`CLOSURE_CLEAR_MM`] of the seam: `None` if there is no room for the least.
///
/// Read on the pieces alone, not on what they go round, so that it does not depend on the rest of
/// the garment being whole; `input.openings` and `input.bands` are not read. Allocates nothing once
/// `work` has been used with the garment.
pub fn cuff_opening(
    input: &EntryInput<'_>,
    seam: &CuffSeam,
    work: &mut EntryWork,
) -> Option<(f64, Verdict)> {
    let room = seam.edge_mm - CLOSURE_CLEAR_MM;
    if room < CUFF_OPENS_MM {
        return None;
    }
    work.borders.clear();
    work.stretches.clear();
    work.opens.clear();
    // No band and no cuff: the opening is the only one.
    work.banded.clear();
    work.cuffed.clear();
    work.read_sleeves(input);
    work.keep_sleeve(input, seam.piece);
    work.read_sections(input, true);
    let need = input.body.girths.hand.needed_mm();
    let mut best: Option<(f64, Verdict)> = None;
    let mut mm = CUFF_OPENS_MM;
    while mm <= room.min(CUFF_OPENS_MAX_MM) {
        work.open(
            input,
            OpenSide::Line,
            (Opens::Cuff, false),
            std::iter::once(seam.span(mm)),
            ALL_HEIGHTS,
        );
        let mut tally = Tally::default();
        tally.ask(Ask {
            at: Place::Sleeve,
            need,
            have: seam.ring_mm + 2.0 * mm,
            most: seam.ring_mm + 2.0 * mm,
            ring: None,
            y: None,
            minor: true,
            shoulders: false,
        });
        // On the arm it is on, and on no other: the garment may have two sleeves.
        if let Some(limb) = work.stretches.first().map(|s| s.limb) {
            work.along_limb(limb, need, &mut tally);
        }
        work.opens.clear();
        work.stretches.clear();
        let found = tally.verdict().0;
        if best.is_none_or(|b| rank(found) > rank(b.1)) {
            best = Some((mm, found));
        }
        mm += CLOSURE_STEP_MM;
    }
    best
}
