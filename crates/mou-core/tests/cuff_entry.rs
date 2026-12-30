//! "Does the hand pass?" with a cuff on the sleeve (M10, `docs/plans/M10-colletto.md`, T3), against
//! a count by hand at the nine sizes: the end of the sleeve and its sections are measured on the
//! paper, with nothing of `scene::entry`. The check never says no where the count passes, and a cuff
//! that holds can always be put on.

#[path = "common/cuffed.rs"]
#[allow(dead_code, reason = "shared by the tests of the cuffs")]
mod cuffed;

use cuffed::{
    DRESS, DRESS_GATHERED, EASY_MM, HAND_MM, LONG, LONG_GATHERED, SHIRT, SIZES, Sleeved, cuff,
    girth, load, resize, shown, sleeves, view,
};
use glam::DVec2;
use mou_core::scene::entry::Verdict as EntryVerdict;
use mou_core::{Closure, ClosureFrom, ClosureKind, CuffProblem, CurveId, Edit, Engine};
use mou_pattern::outline::PatternPiece;

/// As far up as the count goes, mm: to about the elbow of a long sleeve.
const UP_MM: u32 = 200;

/// The point `mm` along the outline of `piece` from corner `corner`, onwards or backwards.
fn walk(piece: &PatternPiece, corner: usize, onwards: bool, mm: f64) -> Option<DVec2> {
    let edge = if onwards {
        corner
    } else {
        (corner + piece.edges.len() - 1) % piece.edges.len()
    };
    let span = piece.edges[edge].line.clone();
    let n = piece.points.len();
    let mut line: Vec<DVec2> = (span.start..=span.end)
        .map(|k| piece.points[k as usize % n])
        .collect();
    if !onwards {
        line.reverse();
    }
    let mut left = mm;
    for w in line.windows(2) {
        let long = w[0].distance(w[1]);
        if left <= long {
            return Some(w[0].lerp(w[1], left / long));
        }
        left -= long;
    }
    None
}

/// The width of the sleeve on the paper `mm` up its seams from the end along `end`, mm; `None` above
/// the shortest of them.
fn width(engine: &Engine, end: CurveId, mm: f64) -> Option<f64> {
    let pattern = &engine.scene().pattern;
    let mut sum = 0.0;
    for id in sleeves(engine, end) {
        let piece = pattern.opened(id).expect("flat");
        let edges = piece.edges.iter();
        let own = edges
            .enumerate()
            .filter(|(_, e)| e.curve == end.0)
            .map(|(k, _)| k);
        let own: Vec<usize> = own.collect();
        let [edge] = own[..] else {
            panic!("one edge at the end of the sleeve: {own:?}");
        };
        let a = walk(piece, edge, false, mm)?;
        let b = walk(piece, (edge + 1) % piece.edges.len(), true, mm)?;
        sum += a.distance(b);
    }
    Some(sum)
}

/// The tightest girth a hand meets from the end of the sleeve up, by hand, mm: `opens` of the seam are
/// open. Where the sleeve is gathered it is taken as tight as at the end until the opening stops.
fn by_hand(engine: &Engine, end: CurveId, opens: f64) -> f64 {
    let sewn = girth(engine, end);
    let ratio = sewn / width_at_end(engine, end);
    let mut least = sewn + 2.0 * opens;
    for mm in (10..=UP_MM).step_by(10).map(f64::from) {
        let Some(paper) = width(engine, end, mm) else {
            break;
        };
        let open = (opens - mm).max(0.0);
        let cloth = if open > 0.0 {
            paper * ratio.min(1.0)
        } else {
            paper
        };
        least = least.min(cloth + 2.0 * open);
    }
    least
}

fn width_at_end(engine: &Engine, end: CurveId) -> f64 {
    let pieces = view(engine).pieces.iter().flat_map(|p| &p.edges);
    pieces.filter(|e| e.curve == end).map(|e| e.len_mm).sum()
}

fn verdict(engine: &Engine) -> EntryVerdict {
    let entry = view(engine).entry.as_ref().expect("an entry");
    assert_eq!(entry.silence, None);
    entry.verdict
}

#[test]
fn the_hand_passes_as_by_hand_at_every_size() {
    let all: [(Sleeved, bool); 5] = [
        (SHIRT, false),
        (LONG, false),
        (LONG_GATHERED, true),
        (DRESS, false),
        (DRESS_GATHERED, true),
    ];
    for (garment, opens) in all {
        let mut engine = load(garment, 44);
        for size in SIZES {
            resize(&mut engine, size);
            let what = format!("{garment:?} {size}");
            let bare = girth(&engine, garment.end);
            assert_eq!(bare < EASY_MM, opens, "{what}: {bare}");
            cuff(&mut engine, garment.end, Some(60.0));
            let own = shown(&engine);
            assert_eq!(own.problem, None, "{what}");
            assert_eq!(own.opens_mm, opens.then_some(80.0), "{what}");
            let least = by_hand(&engine, garment.end, own.opens_mm.unwrap_or(0.0));
            println!(
                "{what}: end {bare:.1}, opens {:?}, tightest by hand {least:.1}",
                own.opens_mm
            );
            assert!(least >= EASY_MM, "{what}: {least}");
            assert_eq!(verdict(&engine), EntryVerdict::Yes, "{what}");
            // What the check names is no more than what there is on the paper at the end.
            let entry = view(&engine).entry.clone().expect("an entry");
            let end = bare + 2.0 * own.opens_mm.unwrap_or(0.0);
            assert!(
                entry.have_mm <= end + 0.1,
                "{what}: {} of {end}",
                entry.have_mm
            );
            assert!(
                entry.have_mm >= least - 5.0,
                "{what}: {} of {least}",
                entry.have_mm
            );
            assert!(entry.need_mm <= HAND_MM + 0.1, "{what}");
            cuff(&mut engine, garment.end, None);
        }
    }
}

/// At any ease a cuff that is held opens if the hand is not at ease in it closed, and can be put on;
/// where the pattern has none, it says why and the check is that of the sleeve without.
#[test]
fn a_cuff_that_holds_can_be_put_on() {
    let end = LONG_GATHERED.end;
    let mut engine = load(LONG_GATHERED, 44);
    let mut seen = [0; 3];
    for ease in (0..=30_u8).map(|k| f32::from(k) * 0.5) {
        cuff(&mut engine, end, None);
        cuffed::edit(&mut engine, Edit::SetEase { mm: ease });
        let (bare, before) = (girth(&engine, end), verdict(&engine));
        cuff(&mut engine, end, Some(60.0));
        let own = shown(&engine);
        let what = format!("ease {ease}, end {bare}");
        if let Some(problem) = own.problem {
            assert_eq!(problem, CuffProblem::Length, "{what}");
            assert!(bare < 150.0, "{what}");
            assert_eq!(verdict(&engine), before, "{what}");
            seen[0] += 1;
        } else {
            assert!(bare >= 150.0, "{what}");
            assert_eq!(own.opens_mm.is_some(), bare < EASY_MM, "{what}");
            let least = by_hand(&engine, end, own.opens_mm.unwrap_or(0.0));
            if least >= EASY_MM {
                assert_eq!(verdict(&engine), EntryVerdict::Yes, "{what}: {least}");
            }
            assert_ne!(verdict(&engine), EntryVerdict::No, "{what}: {least}");
            seen[1 + usize::from(own.opens_mm.is_none())] += 1;
        }
    }
    println!("refused, open, closed: {seen:?}");
    assert!(seen.iter().all(|&n| n > 0), "{seen:?}");
}

/// A seam with a zip is not opened again: the other one is; with both taken, a cuff the hand just
/// passes stays closed, and one it does not is refused.
#[test]
fn the_opening_leaves_the_zips_alone() {
    let zip = |curve: u32| Edit::SetClosure {
        curve: CurveId(curve),
        closure: Some(Closure {
            from: ClosureFrom::Start,
            mm: Some(200.0),
            kind: ClosureKind::Zip,
        }),
    };
    let (outer, under) = (12, 13);
    let mut engine = load(LONG_GATHERED, 44);
    cuff(&mut engine, LONG_GATHERED.end, Some(60.0));
    let opened = |engine: &Engine| {
        let gap = engine.scene().pattern.bands().cuffs()[0].opening;
        gap.map(|g| engine.scene().pattern.seams().seams[g.seam as usize].curve)
    };
    assert_eq!(opened(&engine), Some(outer), "the one furthest back");
    cuffed::edit(&mut engine, zip(outer));
    assert_eq!(opened(&engine), Some(under));
    assert_eq!(verdict(&engine), EntryVerdict::Yes);
    cuffed::edit(&mut engine, zip(under));
    let own = shown(&engine);
    assert_eq!((own.opens_mm, own.problem), (None, None));
    assert_eq!(verdict(&engine), EntryVerdict::Just);
    cuffed::edit(&mut engine, Edit::SetEase { mm: 5.0 });
    assert!(girth(&engine, LONG_GATHERED.end) < HAND_MM - 10.0);
    assert_eq!(shown(&engine).problem, Some(CuffProblem::NoSeam));
}
