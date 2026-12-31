//! The closures the user chose (M8-T09, [`ClosureSet`]) as the PDF says them (M8-T11): those
//! that go on into each other are one [`Zip`], those that do not hold are left out.

use mou_pattern::lap::lap_mm;
use mou_pattern::sheet::CentreSide;

use mou_io::pdf::{
    Edging, EntryNote, EntryPlace, EntryRemedy, EntryVerdict, EntryWay, Zip, ZipEdge, ZipPlace,
    ZipStop, ZipTouch, Zips,
};

use super::bands::BandSet;
use super::closures::ClosureSet;
use super::collars::CollarSet;
use super::entry::{Entry, FinishBorder, OpenSide, Place, Remedy, Verdict, Way};
use super::facings::{FacingSet, edging_kind};
use super::flounces::FlounceSet;
use super::laps::{GarmentLap, LapSet};
use crate::closures::CLOSURE_STEP_MM;
use crate::update::{ClosureEnd, ClosureNote, ClosurePlace};

/// A chain that falls or climbs less than this ([`super::SeamClosure::fall`]; about 20° from
/// level) lies across the body: its ends are not a top and a bottom.
const UPRIGHT_FALL: f64 = 0.35;
/// Two centres whose lengths differ less are as long, mm.
const SAME_MM: f64 = 1.0;
/// An edge open but for less than this is open whole, mm.
const WHOLE_MM: f64 = 0.01;
/// More than this is no length to write, cm: a file can ask for anything.
const MOST_CM: f64 = 1000.0;

/// The zips of `set` for the PDF, pieces and seams by their index in the seam table.
pub(crate) fn print_zips(set: &ClosureSet) -> Zips {
    let mut out = Zips::NONE;
    // The zip of each closure.
    let mut zip_of = vec![None; set.closures.len()];
    for (k, first) in set.closures.iter().enumerate() {
        if first.problem.is_some() || first.group as usize != k {
            continue;
        }
        let group = || {
            set.closures
                .iter()
                .enumerate()
                .filter(|(_, c)| c.problem.is_none() && c.group as usize == k)
        };
        let short = |c: &super::SeamClosure| c.note == Some(ClosureNote::Short);
        let asked: f64 = group()
            .map(|(_, c)| c.asked.mm.filter(|_| short(c)).unwrap_or(c.open_mm()))
            .sum();
        let asked = (asked / CLOSURE_STEP_MM).round();
        let mut stops = [false; 2];
        for (i, c) in group() {
            zip_of[i] = Some(u32::try_from(out.zips.len()).unwrap_or(u32::MAX));
            for (end, reached) in [ClosureEnd::From, ClosureEnd::To]
                .into_iter()
                .zip(c.reaches)
            {
                stops[usize::from(lower(c.fall, end))] |= !reached;
            }
        }
        let zip = u32::try_from(out.zips.len()).unwrap_or(u32::MAX);
        let touched = set.touched(first.group).map(|seam| ZipTouch { zip, seam });
        out.touches.extend(touched);
        out.zips.push(Zip {
            id: first.curve.0,
            place: match first.place {
                ClosurePlace::CentreFront => ZipPlace::CentreFront,
                ClosurePlace::CentreBack => ZipPlace::CentreBack,
                ClosurePlace::Left => ZipPlace::Left,
                ClosurePlace::Right => ZipPlace::Right,
                ClosurePlace::Line => ZipPlace::Line,
            },
            cm: first.label_cm(),
            short: group().any(|(_, c)| short(c)),
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "whole, between 0 and a thousand"
            )]
            asked_cm: (0.0..=MOST_CM).contains(&asked).then_some(asked as u32),
            upright: group().all(|(_, c)| c.fall.abs() >= UPRIGHT_FALL),
            stops,
        });
    }
    let zip = |closure: u32| zip_of.get(closure as usize).copied().flatten();
    for e in &set.edges {
        let (Some(zip), Some(open_mm)) = (zip(e.closure), e.open_mm) else {
            continue;
        };
        let span = set.closures[e.closure as usize].span;
        let [a, b] = e.chain_mm;
        out.edges.push(ZipEdge {
            zip,
            seam: e.seam,
            piece: e.piece,
            edge: e.edge,
            open_mm,
            margin_mm: e.margin_mm,
            whole: span[0] <= a.min(b) + WHOLE_MM && span[1] >= a.max(b) - WHOLE_MM,
        });
    }
    for m in set.marks.iter().filter(|m| m.stop) {
        let Some(zip) = zip(m.closure) else { continue };
        let seam = set
            .edges
            .iter()
            .find(|e| (e.closure, e.piece, e.edge) == (m.closure, m.piece, m.edge));
        let Some(seam) = seam.map(|e| e.seam) else {
            continue;
        };
        out.stops.push(ZipStop {
            zip,
            seam,
            piece: m.piece,
            at: m.at,
            lower: lower(set.closures[m.closure as usize].fall, m.end),
        });
    }
    out
}

const fn side_place(side: OpenSide) -> ZipPlace {
    match side {
        OpenSide::Back => ZipPlace::CentreBack,
        OpenSide::Front => ZipPlace::CentreFront,
        OpenSide::Left => ZipPlace::Left,
        OpenSide::Line => ZipPlace::Line,
    }
}

const fn print_place(at: Place) -> EntryPlace {
    match at {
        Place::Neckline => EntryPlace::Neckline,
        Place::Top => EntryPlace::Top,
        Place::Bust => EntryPlace::Bust,
        Place::Waist => EntryPlace::Waist,
        Place::Hips => EntryPlace::Hips,
        Place::Hem => EntryPlace::Hem,
        Place::Leg => EntryPlace::Leg,
        Place::Sleeve => EntryPlace::Sleeve,
        Place::Armhole => EntryPlace::Armhole,
    }
}

/// Whole centimetres that are enough for `mm`.
fn whole_cm(mm: f64) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a garment is metres at most"
    )]
    let cm = (mm / 10.0 - 1e-6).ceil() as u32;
    cm
}

fn print_remedy(r: Remedy) -> EntryRemedy {
    EntryRemedy {
        place: side_place(r.side),
        cm: whole_cm(r.mm),
        seam: r.seam,
    }
}

/// How the garment is put on, for the cover (M8-T06); `None` where the check says nothing.
pub(crate) fn print_entry(entry: Option<&Entry>) -> Option<EntryNote> {
    let entry = entry?;
    Some(EntryNote {
        verdict: match entry.verdict {
            Verdict::Yes => EntryVerdict::Yes,
            Verdict::Just => EntryVerdict::Just,
            Verdict::Stretch => EntryVerdict::Stretch,
            Verdict::No => EntryVerdict::No,
            Verdict::Unknown => return None,
        },
        way: match entry.way? {
            Way::Feet => EntryWay::Feet,
            Way::Head => EntryWay::Head,
            Way::Undone(side) => EntryWay::Undone(side_place(side)),
        },
        at: entry.at.map(print_place),
        need_mm: entry.need_mm,
        have_mm: entry.have_mm,
        shoulders: entry.shoulders,
        opened: !entry.nowhere_open,
        remedy: entry.remedy.map(print_remedy),
        also: entry.also.map(print_remedy),
        widen: entry
            .widen
            .map(|w| w.map(|w| (print_place(w.at), whole_cm(w.mm)))),
        widen_zips: entry.widen_zips,
    })
}

/// The borders the cover says how to finish (M8-T06), without those that have one of `bands`, of
/// `facings`, one of `collars` or the flounce: it is a piece already. A strip stops at the facings of the fronts of `laps`.
pub(crate) fn print_edging<'a>(
    entry: Option<&'a Entry>,
    bands: &'a BandSet,
    facings: &'a FacingSet,
    laps: &'a LapSet,
    (flounces, collars): (&'a FlounceSet, &'a CollarSet),
) -> impl Iterator<Item = Edging> + 'a {
    let borders = entry.into_iter().flat_map(|e| e.finish.iter().flatten());
    let banded = |ring: u32| {
        let held = bands.bands().iter().filter(|b| b.problem.is_none());
        held.chain(bands.casings()).any(|b| b.ring == ring)
    };
    borders
        .filter(move |b| !banded(b.ring) && !facings.faced(b.ring) && !flounces.on(b.ring))
        .filter(move |b| !collars.collared(b.ring))
        .filter_map(move |b| {
            let (lap_mm, buttoned) = waist_laps(b, laps);
            Some(Edging {
                kind: edging_kind(b.at)?,
                mm: b.mm - strip_ends(b, laps),
                open: b.open,
                lap_mm,
                laps: buttoned,
            })
        })
}

/// The buttoned centres that end at the waist `b`, the longer first, or the back: there the band
/// opens, as one that is a piece does; and how far it goes past that centre at each end, mm.
fn waist_laps(b: &FinishBorder, laps: &LapSet) -> (f64, [Option<[u32; 2]>; 2]) {
    if b.at != Place::Waist {
        return (0.0, [None; 2]);
    }
    let long = |l: &GarmentLap| {
        let row = laps.held().filter(|o| o.side == l.side);
        row.map(|o| o.lap.edge[0].distance(o.lap.edge[1]))
            .sum::<f64>()
    };
    let held = |c: &[u32; 2]| laps.held().find(|l| [l.piece, l.edge] == *c);
    let mut found = b.centres.map(|c| c.as_ref().and_then(held));
    let back = |l: &GarmentLap| l.side == CentreSide::Back;
    let swap = match found {
        [None, Some(_)] => true,
        [Some(a), Some(b)] => {
            let more = long(b) - long(a);
            more > SAME_MM || more.abs() <= SAME_MM && back(b) && !back(a)
        }
        _ => false,
    };
    if swap {
        found.swap(0, 1);
    }
    let lap = found[0].map_or(0.0, |l| lap_mm(l.button_mm));
    (lap, found.map(|l| l.map(|l| [l.piece, l.edge])))
}

/// What a strip on the border `b` is shorter by where its buttoned centres are, mm: the facing of
/// each front covers a stretch of it ([`LapSet::facing_in`], M8). A waistband goes on to the edge of the lap.
fn strip_ends(b: &FinishBorder, laps: &LapSet) -> f64 {
    if b.at == Place::Waist {
        return 0.0;
    }
    let centres = b.centres.iter().flatten();
    centres
        .filter_map(|[piece, edge]| laps.facing_in(*piece, *edge))
        .map(|mm| 2.0 * mm)
        .sum()
}

/// Whether end `end` of a chain that falls as `fall` says is the lower one.
fn lower(fall: f64, end: ClosureEnd) -> bool {
    (end == ClosureEnd::To) == (fall >= 0.0)
}
