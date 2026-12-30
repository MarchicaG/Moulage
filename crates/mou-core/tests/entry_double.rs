//! No garment is a "no" that says nothing of what to do (D186): every reference garment and
//! example, at the nine sizes, as it is and with its centres sewn or on the fold, and with a zip
//! put on each of its seams. One tap on the remedy, one zip or two, lets the wearer in, in one
//! step, and Annulla gives the bytes of before; where no opening is enough, it says what to
//! widen.
//!
//! With a zip put first it goes through two sizes, or all with `MOU_REMEDY_ALL=1`, which also
//! prints the cases of two zips and of none.

#[allow(dead_code)]
#[path = "common/entry_garment.rs"]
mod entry_garment;
#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use entry_garment::EntryGarment;
use mou_core::scene::entry::{Entry, Place, Verdict};
use mou_core::{
    CentreKind, Closure, ClosureFrom, ClosureKind, Command, CurveId, EdgeKey, Edit, Engine,
    GestureId, PieceId, Slit,
};
use sim_garment::garment;

const SIZES: [u32; 9] = [38, 40, 42, 44, 46, 48, 50, 52, 54];

fn settle(engine: &mut Engine) {
    assert!(engine.settle() < mou_core::SETTLE_MAX_UPDATES);
}

/// Every garment of `tests/golden`, the examples too.
fn garments() -> (PathBuf, Vec<PathBuf>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let dirs = std::fs::read_dir(&root).expect("the garments").flatten();
    let files = ["project.json", "esempio.json", "tracciata.json"];
    let mut all: Vec<PathBuf> = dirs
        .flat_map(|dir| files.map(|file| dir.path().join(file)))
        .filter(|path| path.exists())
        .collect();
    all.sort();
    assert!(all.len() >= 17, "{all:?}");
    (root, all)
}

/// The lines of the seams, and the centres.
fn lines(engine: &Engine) -> Vec<CurveId> {
    let seams = &engine.scene().pattern.seams().seams;
    let flat = seams.iter().filter(|s| !s.sides[1].twin);
    let mut out: Vec<CurveId> = flat.map(|s| CurveId(s.curve)).collect();
    out.extend([CurveId::CENTRE_BACK, CurveId::CENTRE_FRONT]);
    out.sort_unstable_by_key(|c| c.0);
    out.dedup();
    out
}

/// Both centres of every piece made `kind`.
fn centres(engine: &mut Engine, kind: CentreKind) {
    let pieces: Vec<PieceId> = engine.scene().pattern.seam_pieces().collect();
    for piece in pieces {
        for curve in [CurveId::CENTRE_BACK, CurveId::CENTRE_FRONT] {
            let edit = Edit::SetEdgeCentre {
                edge: EdgeKey { piece, curve },
                kind: Some(kind),
            };
            engine.submit(Command::Edit {
                edit,
                gesture: None,
            });
        }
    }
    settle(engine);
}

fn set_zip(engine: &mut Engine, curve: CurveId, g: u32) {
    let (on, gesture) = (true, GestureId(g));
    engine.submit(Command::SetZip { curve, on, gesture });
    settle(engine);
}

fn undo(engine: &mut Engine) {
    engine.submit(Command::Undo {});
    settle(engine);
}

fn entry(engine: &Engine) -> Entry {
    *engine.scene().pattern.entry().expect("a check")
}

fn bytes(engine: &Engine) -> String {
    serde_json::to_string(engine.document()).expect("a document")
}

/// What was found, by what is proposed.
#[derive(Default)]
struct Found {
    one: u32,
    two: BTreeMap<String, Vec<String>>,
    none: BTreeMap<String, Vec<String>>,
}

/// Taps the remedy, on each of its zips, and takes it back.
fn tap(engine: &mut Engine, what: &str, size: u32, found: &mut Found) {
    let entry = entry(engine);
    let view = engine.scene().pattern.view().entry.clone().expect("a view");
    assert_eq!(view.also.is_some(), entry.also.is_some(), "{what}");
    if entry.verdict != Verdict::No {
        assert!(entry.remedy.is_none() && view.widen.is_empty(), "{what}");
        return;
    }
    let Some(first) = entry.remedy else {
        assert!(entry.also.is_none(), "{what}");
        let widen: Vec<_> = entry.widen.iter().flatten().collect();
        assert_eq!(widen.len(), view.widen.len(), "{what}");
        assert!(!widen.is_empty(), "{what}");
        assert_eq!(view.widen_zips, entry.widen_zips, "{what}");
        assert!(widen.iter().all(|w| w.mm > 0.0), "{what}: {widen:?}");
        let said: Vec<String> = widen
            .iter()
            .map(|w| format!("{:?} {:.0}", w.at, w.mm))
            .collect();
        let list = found.none.entry(what.to_owned()).or_default();
        list.push(format!("{size}: {}", said.join(", ")));
        return;
    };
    assert!(view.widen.is_empty(), "{what}");
    let zips = [Some(first), entry.also];
    if entry.also.is_some() {
        let said = zips.iter().flatten().map(|r| format!("{:.0}", r.mm));
        let list = found.two.entry(what.to_owned()).or_default();
        list.push(format!("{size}: {}", said.collect::<Vec<_>>().join("+")));
    } else {
        found.one += 1;
    }
    let (before, steps) = (bytes(engine), engine.history().undo_steps());
    let mut after = None;
    for zip in zips.iter().flatten() {
        let curve = zip.parts[0].expect("a line").curve;
        set_zip(engine, curve, 20);
        let now = self::entry(engine);
        assert!(
            matches!(now.verdict, Verdict::Yes | Verdict::Just),
            "{what} {size}: {zips:?}\n{now:?}"
        );
        let set = engine.scene().pattern.closures();
        let part = |c: CurveId| set.closures.iter().find(|z| z.curve == c);
        for p in zips.iter().flatten().flat_map(|z| z.parts.iter().flatten()) {
            let zip = part(p.curve).expect("a zip on every line");
            assert_eq!(zip.problem, None, "{what} {size}");
        }
        assert_eq!(engine.history().undo_steps(), steps + 1, "{what}: one step");
        let doc = bytes(engine);
        assert_eq!(after.get_or_insert_with(|| doc.clone()), &doc, "{what}");
        undo(engine);
        assert_eq!(bytes(engine), before, "{what} {size}: undone");
    }
}

#[test]
fn every_no_has_a_way_out() {
    let all = std::env::var_os("MOU_REMEDY_ALL").is_some();
    let (root, paths) = garments();
    let mut found = Found::default();
    for path in paths {
        let json = std::fs::read_to_string(&path).expect("a garment");
        let name = path.strip_prefix(&root).expect("inside").display();
        let name = name.to_string().replace('\\', "/");
        for size in SIZES {
            for kind in [None, Some(CentreKind::Seam), Some(CentreKind::Fold)] {
                let mut engine = garment(&json, size);
                if let Some(kind) = kind {
                    centres(&mut engine, kind);
                }
                let what = format!("{name} {kind:?}");
                tap(&mut engine, &what, size, &mut found);
                if !all && ![38, 54].contains(&size) {
                    continue;
                }
                for curve in lines(&engine) {
                    let before = bytes(&engine);
                    set_zip(&mut engine, curve, 10);
                    if bytes(&engine) == before {
                        continue;
                    }
                    let what = format!("{what} zip {}", curve.0);
                    tap(&mut engine, &what, size, &mut found);
                    undo(&mut engine);
                }
            }
        }
    }
    if all {
        println!("one zip: {}", found.one);
        for (title, cases) in [("two", &found.two), ("none", &found.none)] {
            for (what, sizes) in cases {
                println!("{title}: {what}  {}", sizes.join(" | "));
            }
        }
    }
    // Only with sleeves and both centres on the fold, at the smallest sizes: under the armpit,
    // above any zip of the side, it is narrower than the shoulders.
    let sleeved = [
        "abito-lungo/",
        "camicetta/",
        "corpetto-manica/",
        "corpetto-manica-lunga/",
    ];
    for (what, sizes) in &found.none {
        let known = sleeved.iter().any(|name| what.starts_with(name)) && what.contains("Fold");
        assert!(known, "{what}: {sizes:?}");
        let small = |s: &String| s.starts_with("38") || s.starts_with("40");
        assert!(sizes.iter().all(small), "{what}: {sizes:?}");
    }
    assert!(!found.none.is_empty(), "what to widen is tried too");
    for name in ["abito", "corpetto-manica", "corpetto-piega", "tuta"] {
        let what = format!("{name}/project.json Some(Fold)");
        assert!(found.two.contains_key(&what), "{what}");
    }
}

fn edit(engine: &mut Engine, edit: Edit) {
    engine.submit(Command::Edit {
        edit,
        gesture: None,
    });
    settle(engine);
}

/// The garment `name` with both centres on the fold.
fn folded(name: &str, size: u32) -> Engine {
    let path = garments().0.join(name).join("project.json");
    let json = std::fs::read_to_string(path).expect("a garment");
    let mut engine = garment(&json, size);
    centres(&mut engine, CentreKind::Fold);
    engine
}

/// A slit first, on every seam that takes one: the zip put after it shortens it, and what it
/// opened there is not counted twice. The remedy still lets the wearer in.
#[test]
fn a_slit_is_not_counted_with_the_zip_on_its_line() {
    let (mut slits, mut found) = (0, Found::default());
    for name in [
        "abito",
        "corpetto-manica",
        "corpetto-piega",
        "gonna-guidata",
    ] {
        for size in [38, 46, 54] {
            for fold in [false, true] {
                let path = garments().0.join(name).join("project.json");
                let json = std::fs::read_to_string(path).expect("a garment");
                let mut engine = garment(&json, size);
                if fold {
                    centres(&mut engine, CentreKind::Fold);
                }
                for curve in lines(&engine) {
                    for from in [ClosureFrom::Start, ClosureFrom::End] {
                        let slit = Some(Slit { from, mm: 400.0 });
                        edit(&mut engine, Edit::SetSlit { curve, slit });
                        let set = engine.scene().pattern.slits();
                        if set.closures.iter().any(|c| c.problem.is_none()) {
                            slits += 1;
                            let what = format!("{name} fold {fold} slit {} {from:?}", curve.0);
                            tap(&mut engine, &what, size, &mut found);
                        }
                        undo(&mut engine);
                    }
                }
            }
        }
    }
    assert!(slits > 20 && !found.two.is_empty(), "{slits}");
}

/// With a waistband, which opens where the longest zip starts, and a zip put before.
#[test]
fn two_zips_open_a_waistband_too() {
    let mut found = Found::default();
    for name in ["corpetto-piega", "corpetto-manica"] {
        for size in [38, 46, 54] {
            let mut engine = folded(name, size);
            let band = Edit::SetBand {
                curve: CurveId(0),
                mm: Some(40.0),
            };
            edit(&mut engine, band);
            let bands = engine.scene().pattern.bands().bands();
            assert!(bands.iter().any(|b| b.problem.is_none()), "{name}");
            tap(&mut engine, &format!("{name} band"), size, &mut found);
            for curve in lines(&engine) {
                for from in [ClosureFrom::Start, ClosureFrom::End] {
                    for mm in [50.0, 100.0, 200.0] {
                        let kind = ClosureKind::Zip;
                        let mm = Some(mm);
                        let closure = Some(Closure { from, mm, kind });
                        edit(&mut engine, Edit::SetClosure { curve, closure });
                        let what = format!("{name} band zip {} {from:?} {mm:?}", curve.0);
                        tap(&mut engine, &what, size, &mut found);
                        undo(&mut engine);
                    }
                }
            }
        }
    }
    assert!(!found.two.is_empty() && found.one > 0);
}

/// Widened there by the centimetres it says, and with the zips put, the garment lets the wearer
/// in; by half as much it does not. Every piece is stretched across its grain until the section
/// that is short has what it lacked.
#[test]
fn what_to_widen_is_enough_with_the_zips_it_counts_on() {
    for name in ["abito-lungo", "corpetto-manica", "corpetto-manica-lunga"] {
        for size in [38, 40] {
            let mut engine = folded(name, size);
            let said = entry(&engine);
            let what = format!("{name} {size}: {said:?}");
            assert_eq!((said.verdict, said.widen_zips), (Verdict::No, 2), "{what}");
            // Just under the armpit, narrower than the shoulders.
            let [Some(short), None, ..] = said.widen else {
                panic!("{what}");
            };
            assert_eq!(short.at, Place::Bust, "{what}");
            let shut = EntryGarment::of(&engine);
            let stretched = |garment: &EntryGarment, share: f64| {
                let mut out = garment.clone();
                let points = out.parts.iter_mut().flat_map(|p| &mut p.uv);
                points.for_each(|p| p.x *= 1.0 + share);
                out
            };
            // How much of a hundredth that section gets: what the zip adds there is not fabric.
            let hundredth = stretched(&shut, 0.01).check(&shut.worn(&engine));
            let gets = short.mm - hundredth.widen[0].expect("still short").mm;
            assert!((6.0..12.0).contains(&gets), "{what}: {gets}");
            let wider = |garment: &EntryGarment, mm: f64| stretched(garment, 0.01 * mm / gets);
            let mm = (short.mm / 10.0).ceil() * 10.0;
            let now = wider(&shut, mm).check(&shut.worn(&engine));
            let zips = [now.remedy, now.also].map(|r| r.expect("two zips"));
            for part in zips.iter().flat_map(|r| r.parts).flatten() {
                let closure = Some(Closure {
                    from: part.from,
                    mm: part.mm,
                    kind: ClosureKind::Zip,
                });
                let curve = part.curve;
                edit(&mut engine, Edit::SetClosure { curve, closure });
            }
            let zipped = EntryGarment::of(&engine);
            let worn = zipped.worn(&engine);
            let verdict = |mm: f64| wider(&zipped, mm).check(&worn).verdict;
            assert_eq!(verdict(mm / 2.0), Verdict::No, "{what}");
            assert!(
                matches!(verdict(mm), Verdict::Yes | Verdict::Just),
                "{what}"
            );
        }
    }
}
