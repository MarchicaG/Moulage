//! What the check "can it be put on?" proposes to open is enough (M8-T04): on the reference
//! garments with short zips on every seam that takes one, one or two at a time, with and without
//! a waistband, the garment with the zips of the remedy is never a "no". And the check of the
//! program is that of the garment as it stands, whatever changed last.
//!
//! With `MOU_REMEDY_ALL=1` it goes through the nine sizes, also with the centres on the fold or
//! sewn, and prints which garments are a "no" without a remedy.

#[allow(dead_code)]
#[path = "common/entry_garment.rs"]
mod entry_garment;
#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use std::collections::BTreeMap;
use std::path::Path;

use entry_garment::EntryGarment;
use mou_core::scene::closures::SeamClosure;
use mou_core::scene::entry::{Entry, Verdict};
use mou_core::{
    CentreKind, Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeKey, Edit, Engine, PieceId,
};
use sim_garment::garment;

const SIZES: [u32; 9] = [38, 54, 40, 42, 44, 46, 48, 50, 52];
const GARMENTS: [&str; 11] = [
    "abito",
    "abito-lungo",
    "abito-monospalla",
    "corpetto-manica",
    "corpetto-manica-lunga",
    "corpetto-piega",
    "gonna-guidata",
    "gonna-piega",
    "gonna-ruota",
    "pantaloni",
    "tuta",
];
/// Lengths of the zips tried, mm.
const ZIPS_MM: [f64; 2] = [80.0, 200.0];
const WAIST: CurveId = CurveId(0);

fn edit(engine: &mut Engine, edit: Edit) {
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

fn zip(engine: &mut Engine, curve: CurveId, from: ClosureFrom, mm: Option<f64>) {
    let kind = ClosureKind::Zip;
    let closure = Some(Closure { from, mm, kind });
    edit(engine, Edit::SetClosure { curve, closure });
}

fn worn(engine: &Engine, what: &str) -> Entry {
    let found = *engine.scene().pattern.entry().expect("a check");
    let read = EntryGarment::of(engine);
    let fresh = read.check(&read.worn(engine));
    let same = |e: &Entry| (e.verdict, e.way, e.at, e.shoulders);
    assert_eq!(same(&found), same(&fresh), "{what}: {found:?}\n{fresh:?}");
    // The order of a sum may differ.
    assert!((found.have_mm - fresh.have_mm).abs() < 1e-6, "{what}");
    found
}

/// The lines of the seams, and the centres.
fn lines(engine: &Engine) -> Vec<CurveId> {
    let seams = &engine.scene().pattern.seams().seams;
    let mut out: Vec<CurveId> = seams
        .iter()
        .filter(|s| !s.sides[1].twin)
        .map(|s| CurveId(s.curve))
        .collect();
    out.push(CurveId::CENTRE_BACK);
    out.push(CurveId::CENTRE_FRONT);
    out.sort_unstable_by_key(|c| c.0);
    out.dedup();
    out
}

/// Both centres of every piece made `kind`.
fn centres(engine: &mut Engine, kind: Option<CentreKind>) {
    let pieces: Vec<PieceId> = engine.scene().pattern.seam_pieces().collect();
    for piece in pieces {
        for curve in [CurveId::CENTRE_BACK, CurveId::CENTRE_FRONT] {
            let edge = EdgeKey { piece, curve };
            edit(engine, Edit::SetEdgeCentre { edge, kind });
        }
    }
}

/// With a waistband, a zip that is no longer than the one that lets the wearer in never takes the
/// opening from it, on whichever seam. Not of the opening found by itself: any zip takes its
/// place, with a band or without.
#[test]
fn a_short_zip_more_never_shuts_a_waistband() {
    let rank = |verdict| match verdict {
        Verdict::No => 0,
        Verdict::Unknown => 1,
        Verdict::Stretch => 2,
        Verdict::Just => 3,
        Verdict::Yes => 4,
    };
    let mut open = 0;
    for name in GARMENTS {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/golden")
            .join(name)
            .join("project.json");
        let json = std::fs::read_to_string(path).expect("a garment");
        for size in [38, 44, 54] {
            let mut engine = garment(&json, size);
            let lines = lines(&engine);
            let mm = Some(40.0);
            edit(&mut engine, Edit::SetBand { curve: WAIST, mm });
            for &long in &lines {
                zip(&mut engine, long, ClosureFrom::Start, Some(200.0));
                let before = worn(&engine, name);
                // How long the zip of a line is, if it is not refused.
                let opened = |engine: &Engine, curve: CurveId| {
                    let all = &engine.scene().pattern.closures().closures;
                    let zip = all.iter().find(|c| c.curve == curve && c.problem.is_none());
                    zip.map(SeamClosure::open_mm)
                };
                let Some(most) = opened(&engine, long) else {
                    let closure = None;
                    edit(
                        &mut engine,
                        Edit::SetClosure {
                            curve: long,
                            closure,
                        },
                    );
                    continue;
                };
                for &short in lines.iter().filter(|&&l| l != long) {
                    if !matches!(before.verdict, Verdict::Yes | Verdict::Just) {
                        break;
                    }
                    let what = format!("{name} {size} {long:?} {short:?}");
                    zip(&mut engine, short, ClosureFrom::Start, Some(80.0));
                    let after = worn(&engine, &what);
                    if opened(&engine, short).is_some_and(|mm| mm <= most) {
                        assert!(
                            rank(after.verdict) >= rank(before.verdict),
                            "{what}: {before:?}\n{after:?}"
                        );
                        open += 1;
                    }
                    let closure = None;
                    edit(
                        &mut engine,
                        Edit::SetClosure {
                            curve: short,
                            closure,
                        },
                    );
                }
                let closure = None;
                edit(
                    &mut engine,
                    Edit::SetClosure {
                        curve: long,
                        closure,
                    },
                );
            }
        }
    }
    assert!(open > 100, "{open}");
}

#[test]
fn a_remedy_is_never_a_no() {
    let all = std::env::var_os("MOU_REMEDY_ALL").is_some();
    let kinds = [None, Some(CentreKind::Fold), Some(CentreKind::Seam)];
    let cases: Vec<(u32, Option<CentreKind>)> = if all {
        let of = |size| kinds.map(|kind| (size, kind));
        SIZES.into_iter().flat_map(of).collect()
    } else {
        SIZES[..2].iter().map(|&size| (size, None)).collect()
    };
    let mut proposed = 0;
    let mut without: BTreeMap<String, u32> = BTreeMap::new();
    for name in GARMENTS {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/golden")
            .join(name)
            .join("project.json");
        let json = std::fs::read_to_string(path).expect("a garment");
        for (size, centre) in cases.iter().copied() {
            let mut engine = garment(&json, size);
            if centre.is_some() {
                centres(&mut engine, centre);
            }
            let lines = lines(&engine);
            let mut sets: Vec<Vec<(CurveId, f64)>> = vec![Vec::new()];
            for (i, &a) in lines.iter().enumerate() {
                sets.extend(ZIPS_MM.map(|mm| vec![(a, mm)]));
                sets.extend(lines[..i].iter().map(|&b| vec![(b, 80.0), (a, 80.0)]));
            }
            for band in [None, Some(40.0)] {
                for set in &sets {
                    let what = format!("{name} {size} {centre:?} {band:?} {set:?}");
                    edit(
                        &mut engine,
                        Edit::SetBand {
                            curve: WAIST,
                            mm: band,
                        },
                    );
                    for &(curve, mm) in set {
                        zip(&mut engine, curve, ClosureFrom::Start, Some(mm));
                    }
                    let found = worn(&engine, &what);
                    if let Some(remedy) = found.remedy {
                        assert_eq!(found.verdict, Verdict::No, "{what}");
                        let zips = [Some(remedy), found.also].into_iter().flatten();
                        for part in zips.flat_map(|r| r.parts).flatten() {
                            zip(&mut engine, part.curve, part.from, part.mm);
                        }
                        let after = worn(&engine, &what);
                        assert!(
                            !matches!(after.verdict, Verdict::No | Verdict::Unknown),
                            "{what}: {found:?}\n{after:?}"
                        );
                        proposed += 1;
                    } else if found.verdict == Verdict::No {
                        let key =
                            format!("{name} {centre:?} {band:?} {:?} {:?}", found.way, found.at);
                        *without.entry(key).or_default() += 1;
                    }
                    let zips: Vec<CurveId> = {
                        let zips = engine.document().edges.closures().iter();
                        zips.map(|(curve, _)| curve).collect()
                    };
                    for curve in zips {
                        let closure = None;
                        edit(&mut engine, Edit::SetClosure { curve, closure });
                    }
                }
            }
        }
    }
    if all {
        println!("{proposed} proposed, {without:#?}");
    }
    assert!(proposed > 100, "{proposed}");
}
