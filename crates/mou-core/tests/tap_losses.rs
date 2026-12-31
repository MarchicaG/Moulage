//! What each of the things sewn to a line does to those already there (zip, fly, slit, pocket,
//! buttons, waistband, facing, flounce, collar, cuff, elastic): nothing goes off the pattern without a
//! word before the tap.

#[path = "common/fly.rs"]
#[allow(dead_code)]
mod common;

use std::collections::BTreeSet;

use common::{load, settle, view};
use mou_core::{
    BandEdgeView, CentreKind, Command, CurveId, EdgeKey, Edit, Engine, FlounceSpec, GestureId,
    Lost, PatternTarget, PieceId, PointerPhase, TapLosses,
};

const KINDS: [&str; 11] = [
    "zip", "fly", "slit", "pocket", "buttons", "band", "facing", "flounce", "collar", "cuff",
    "elastic",
];

/// Every golden garment.
const ALL: [&str; 21] = [
    "abito",
    "abito-chemisier",
    "abito-lungo",
    "abito-monospalla",
    "abito-volant",
    "camicetta",
    "camicia",
    "corpetto",
    "corpetto-manica",
    "corpetto-manica-lunga",
    "corpetto-piega",
    "gonna",
    "gonna-elastico",
    "gonna-guidata",
    "gonna-piega",
    "gonna-ruota",
    "gonna-volant",
    "pantaloni",
    "pantaloni-elastico",
    "pantaloni-patta",
    "tuta",
];

/// What the pattern has: kind and line.
fn held(engine: &Engine) -> BTreeSet<(&'static str, u32)> {
    let v = view(engine);
    let mut out = BTreeSet::new();
    let mut put = |kind, curve: CurveId| {
        out.insert((kind, curve.0));
    };
    for c in v.closures.iter().filter(|c| c.problem.is_none()) {
        put("zip", c.curve);
    }
    for c in v.flies.iter().filter(|c| c.problem.is_none()) {
        put("fly", v.closures[c.closure as usize].curve);
    }
    for c in v.slits.iter().filter(|c| c.problem.is_none()) {
        put("slit", c.curve);
    }
    for c in v.pockets.iter().filter(|c| c.problem.is_none()) {
        put("pocket", c.curve);
    }
    for c in v.bands.iter().filter(|c| c.problem.is_none()) {
        put("band", c.curve);
    }
    for c in v.facings.iter().filter(|c| c.problem.is_none()) {
        put("facing", c.curve);
    }
    for c in v.flounces.iter().filter(|c| c.problem.is_none()) {
        put("flounce", c.curve);
    }
    for c in v.collars.iter().filter(|c| c.problem.is_none()) {
        put("collar", c.curve);
    }
    for c in v.cuffs.iter().filter(|c| c.problem.is_none()) {
        put("cuff", c.curve);
    }
    for c in v.elastics.iter().filter(|c| c.problem.is_none()) {
        put("elastic", c.curve);
    }
    for c in v.laps.iter().filter(|c| c.problem.is_none()) {
        let piece = v.pieces.iter().find(|p| p.id == c.piece).expect("a piece");
        put("buttons", piece.edges[c.edge as usize].curve);
    }
    out
}

fn put(engine: &mut Engine, kind: &str, curve: CurveId, gesture: u32) {
    let gesture = GestureId(gesture);
    let on = true;
    let edit = |edit| Command::Edit {
        edit,
        gesture: Some(gesture),
    };
    // One finish for a neckline: its choice takes away the one there is, in the same tap.
    let beside = |edges: &[BandEdgeView]| {
        let line = |e: &BandEdgeView| {
            let piece = view(engine).pieces.iter().find(|p| p.id == e.piece);
            piece.expect("a piece").edges[e.edge as usize].curve
        };
        let on = edges.iter().find(|e| line(e) == curve);
        on.map(|e| e.band as usize)
    };
    let collar = beside(&view(engine).collar_edges).map(|k| view(engine).collars[k].curve);
    let facing = beside(&view(engine).facing_edges).map(|k| view(engine).facings[k].curve);
    // A waistband, a facing or a cuff takes the place of the elastic of its border.
    let elastic = beside(&view(engine).elastic_edges).map(|k| view(engine).elastics[k].curve);
    let instead = match kind {
        "band" | "facing" => true,
        "cuff" => engine.interaction().cuff.is_some(),
        _ => false,
    };
    let instead = elastic
        .filter(|_| instead)
        .map(|curve| Command::SetElastic {
            curve,
            mm: None,
            gesture,
        });
    // Nor is a flounce offered where a collar or a cuff is: the switch is off, and says why.
    let refused = |c: mou_core::FlounceChip| c.curve == curve && c.problem.is_some();
    if kind == "flounce" && engine.interaction().flounce.is_some_and(refused) {
        return;
    }
    let cmds = match kind {
        "collar" => (facing
            .map(|curve| edit(Edit::SetFacing { curve, mm: None }))
            .into_iter())
        .chain([Command::SetCollar { curve, on, gesture }])
        .collect(),
        "facing" if collar.is_some() => vec![
            Command::SetCollar {
                curve: collar.expect("it"),
                on: false,
                gesture,
            },
            edit(Edit::SetFacing {
                curve,
                mm: Some(50.0),
            }),
        ],
        "cuff" => vec![Command::SetCuff {
            curve,
            mm: Some(60.0),
            gesture,
        }],
        "elastic" => vec![Command::SetElastic {
            curve,
            mm: Some(25.0),
            gesture,
        }],
        "zip" => vec![Command::SetZip { curve, on, gesture }],
        "fly" => vec![Command::SetFly { curve, on, gesture }],
        "slit" => vec![Command::SetSlit { curve, on, gesture }],
        "pocket" => vec![Command::SetPocket { curve, on, gesture }],
        "buttons" => vec![Command::SetButtons {
            curve,
            mm: Some(15),
            gesture,
        }],
        "band" => vec![edit(Edit::SetBand {
            curve,
            mm: Some(40.0),
        })],
        "facing" => vec![edit(Edit::SetFacing {
            curve,
            mm: Some(50.0),
        })],
        _ => vec![Command::SetFlounce {
            curve,
            flounce: Some(FlounceSpec::FIRST),
            gesture,
        }],
    };
    for cmd in instead.into_iter().chain(cmds) {
        engine.submit(cmd);
    }
    engine.submit(Command::EndGesture { gesture });
    settle(engine);
}

/// What is gone of `before`, as the program says it.
fn lost(before: &BTreeSet<(&'static str, u32)>, after: &BTreeSet<(&'static str, u32)>) -> Lost {
    let mut out = Lost::default();
    for &(kind, curve) in before.difference(after) {
        match kind {
            "zip" => out.zip |= !before.contains(&("fly", curve)),
            "fly" => out.fly = true,
            "slit" => out.slit = true,
            "pocket" => out.pocket = true,
            "band" => out.band = true,
            "facing" => out.facing = true,
            "flounce" => out.flounce = true,
            "collar" => out.collar = true,
            "cuff" => out.cuff = true,
            "elastic" => out.elastic = true,
            "buttons" => out.buttons = true,
            _ => panic!("{kind} is gone, and nothing says so"),
        }
    }
    out
}

/// What the program says that `kind` on `curve` takes away, with that line selected: on the piece where
/// the tap is offered, if it is not on all those along it.
fn announced(engine: &mut Engine, kind: &str, curve: CurveId) -> Lost {
    let along = view(engine).pieces.iter().filter(|p| {
        let mut edges = p.edges.iter();
        edges.any(|e| e.curve == curve)
    });
    let along: Vec<PieceId> = along.map(|p| p.id).collect();
    assert!(!along.is_empty(), "the line is on the table");
    let said = along.into_iter().find_map(|piece| {
        let all = losses(engine, piece, curve);
        match kind {
            "zip" | "fly" => all.zip,
            "slit" => all.slit,
            "pocket" => all.pocket,
            "buttons" => all.buttons,
            "band" => all.band,
            "facing" => all.facing,
            "collar" => all.collar,
            "cuff" => all.cuff,
            "elastic" => all.elastic,
            // One put after the others is refused, with its reason.
            _ => None,
        }
    });
    said.unwrap_or_default()
}

/// What the program says of every tap, with the edge of `piece` along `curve` selected.
fn losses(engine: &mut Engine, piece: PieceId, curve: CurveId) -> TapLosses {
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        engine.submit(Command::PatternPointer {
            phase,
            gesture: GestureId(5000),
            at_mm: [0.0, 0.0],
            target: PatternTarget::Edge { piece, curve },
        });
    }
    settle(engine);
    engine.interaction().losses.unwrap_or_default()
}

/// Whether the wearer cannot get in.
fn shut(engine: &Engine) -> bool {
    let entry = view(engine).entry.as_ref();
    entry.is_some_and(|e| e.verdict == mou_core::scene::entry::Verdict::No)
}

fn undo(engine: &mut Engine) {
    engine.submit(Command::Undo {});
    settle(engine);
}

/// Each on every line that takes it, and what is on the garment before; those that took something of the
/// garment itself away said so.
fn singles(engine: &mut Engine) -> Vec<(&'static str, CurveId)> {
    let base = held(engine);
    let mut curves: Vec<CurveId> = engine.document().lines.curves().map(|c| c.id).collect();
    curves.extend([CurveId::CENTRE_BACK, CurveId::CENTRE_FRONT]);
    let on_table = |engine: &Engine, curve: CurveId| {
        let mut edges = view(engine).pieces.iter().flat_map(|p| &p.edges);
        edges.any(|e| e.curve == curve)
    };
    curves.retain(|&curve| on_table(engine, curve));
    let mut out = Vec::new();
    for kind in KINDS {
        for &curve in &curves {
            let said = announced(engine, kind, curve);
            let step = engine.history().step();
            put(engine, kind, curve, 1000);
            let now = held(engine);
            let done = engine.history().step() != step;
            // What is said of the zip is of a fly only where one goes.
            if done || kind != "fly" {
                assert_eq!(lost(&base, &now), said, "{kind} {curve:?}");
            }
            if done {
                if now.contains(&(kind, curve.0)) && !base.contains(&(kind, curve.0)) {
                    out.push((kind, curve));
                }
                undo(engine);
            }
            assert_eq!(held(engine), base, "{kind} {curve:?}");
        }
    }
    out
}

/// Every two things sewn to the lines of the golden garments, one after the other: what the second takes
/// off the pattern is what the program said before the tap, and one undo gives it back. A zip that would
/// shut the wearer out is not among them: it is refused (`zip_way_in.rs`).
#[test]
fn nothing_goes_without_a_word() {
    let (mut pairs, mut losing, mut wrong) = (0, 0, Vec::new());
    let mut shuts = Vec::new();
    let mut kinds = BTreeSet::new();
    for name in ALL {
        let mut engine = load(name, 44);
        let singles = singles(&mut engine);
        kinds.extend(singles.iter().map(|&(kind, _)| kind));
        for &(a, ca) in &singles {
            put(&mut engine, a, ca, 2000);
            let before = held(&engine);
            let open = !shut(&engine);
            for &(b, cb) in singles.iter().filter(|&&own| own != (a, ca)) {
                let said = announced(&mut engine, b, cb);
                let table = view(&engine).clone();
                let step = engine.history().step();
                put(&mut engine, b, cb, 3000);
                let after = held(&engine);
                let is = lost(&before, &after);
                // In the place of an elastic it needs a zip, and the table offers it.
                let entry = view(&engine).entry.as_ref();
                let offered = entry.is_some_and(|e| e.remedy.is_some());
                let instead = is.elastic && ["band", "facing", "cuff"].contains(&b) && offered;
                if open && shut(&engine) && !instead {
                    shuts.push(format!("{name}: {a}@{} then {b}@{}", ca.0, cb.0));
                }
                pairs += 1;
                losing += u32::from(!is.is_empty());
                if said != is {
                    wrong.push(format!(
                        "{name}: {a}@{} then {b}@{}: said {said:?}, is {is:?}",
                        ca.0, cb.0
                    ));
                }
                if engine.history().step() != step {
                    undo(&mut engine);
                }
                assert_eq!(held(&engine), before);
                assert_eq!(view(&engine).closures, table.closures);
                assert_eq!(view(&engine).flounces, table.flounces);
                assert_eq!(view(&engine).collars, table.collars);
                assert_eq!(view(&engine).cuffs, table.cuffs);
            }
            undo(&mut engine);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(kinds, BTreeSet::from(KINDS));
    println!("{pairs} pairs, {losing} losing");
    // Nor does any tap shut out the wearer who could get in.
    assert!(shuts.is_empty(), "{}", shuts.join("\n"));
    assert!(
        pairs > 3800 && losing > 280,
        "{pairs} pairs, {losing} losing"
    );
}

/// The strip on the bias says that the collar goes, or the facing, as a facing does; the step is named
/// after it, and one undo gives the finish back.
#[test]
fn a_bias_strip_says_what_it_takes_the_place_of() {
    let label = |engine: &Engine| engine.history().undo_label();
    for (name, collar) in [("camicia", true), ("camicetta", true), ("abito", false)] {
        let mut engine = load(name, 44);
        if held(&engine).iter().all(|h| h.0 != "collar") {
            let curve = view(&engine).collarable[0];
            put(
                &mut engine,
                if collar { "collar" } else { "facing" },
                curve,
                1,
            );
        }
        let before = held(&engine);
        let own = if collar { "collar" } else { "facing" };
        let on = before.iter().find(|h| h.0 == own).expect("a finish").1;
        let said = |engine: &mut Engine| {
            let curve = CurveId(on);
            let mut pieces = view(engine).pieces.iter();
            let piece = pieces.find(|p| p.edges.iter().any(|e| e.curve == curve));
            let piece = piece.expect("on the table").id;
            losses(engine, piece, curve).bias
        };
        let lost = said(&mut engine).expect("it says so");
        let only = Lost {
            collar,
            facing: !collar,
            ..Lost::default()
        };
        assert_eq!(lost, only, "{name}");
        let gesture = GestureId(77);
        let curve = CurveId(on);
        engine.submit(Command::SetBias { curve, gesture });
        engine.submit(Command::EndGesture { gesture });
        settle(&mut engine);
        assert_eq!(self::lost(&before, &held(&engine)), only, "{name}");
        assert_eq!(label(&engine), Some(mou_core::EditLabel::SetBias));
        assert_eq!(said(&mut engine), None, "{name}: nothing is there");
        undo(&mut engine);
        assert_eq!(held(&engine), before, "{name}");
    }
}

/// The zip that lets the wearer in is offered whatever is selected, and says what it takes away too.
#[test]
fn the_zip_of_the_remedy_says_what_it_takes() {
    let (mut offered, mut losing) = (0, 0);
    for name in ["abito", "abito-monospalla", "corpetto", "pantaloni", "tuta"] {
        let mut engine = load(name, 44);
        for (kind, curve) in singles(&mut engine) {
            put(&mut engine, kind, curve, 2000);
            engine.submit(Command::PatternPointer {
                phase: PointerPhase::Down,
                gesture: GestureId(5000),
                at_mm: [-1e4, -1e4],
                target: PatternTarget::None {},
            });
            engine.submit(Command::EndGesture {
                gesture: GestureId(5000),
            });
            settle(&mut engine);
            let entry = view(&engine).entry.clone();
            let remedy = entry
                .and_then(|e| e.remedy)
                .and_then(|r| r.parts.first().copied());
            let all = engine.interaction().losses.unwrap_or_default();
            if let Some(part) = remedy {
                offered += 1;
                let before = held(&engine);
                put(&mut engine, "zip", part.curve, 3000);
                let is = lost(&before, &held(&engine));
                losing += u32::from(!is.is_empty());
                assert_eq!(
                    all.remedy.unwrap_or_default(),
                    is,
                    "{name}: {kind} {curve:?}"
                );
                undo(&mut engine);
            } else {
                assert_eq!(all.remedy, None);
            }
            undo(&mut engine);
        }
    }
    assert!(
        offered > 0 && losing > 0,
        "{offered} offered, {losing} losing"
    );
}

/// The zip down the front of the jumpsuit, offered where its collar is refused, says what it takes away
/// after each of the things sewn to the lines; and it lets the wearer in.
#[test]
fn the_zip_offered_for_a_collar_says_what_it_takes() {
    let neck = CurveId(0);
    let (mut offered, mut losing) = (0, 0);
    let mut engine = load("tuta", 44);
    let mut all = singles(&mut engine);
    all.push(("nothing", neck));
    for (kind, curve) in all {
        if kind != "nothing" {
            put(&mut engine, kind, curve, 2000);
        }
        engine.submit(Command::SelectCurve { id: neck });
        settle(&mut engine);
        let chip = engine.interaction().collar;
        let said = engine.interaction().losses.unwrap_or_default().front_zip;
        if chip.is_some_and(|c| c.zip_mm.is_some()) {
            offered += 1;
            let before = held(&engine);
            let gesture = GestureId(3000);
            let curve = neck;
            engine.submit(Command::SetFrontZip { curve, gesture });
            engine.submit(Command::EndGesture { gesture });
            settle(&mut engine);
            let after = held(&engine);
            assert!(after.contains(&("zip", CurveId::CENTRE_FRONT.0)));
            let is = lost(&before, &after);
            losing += u32::from(!is.is_empty());
            assert_eq!(said.unwrap_or_default(), is, "{kind} {curve:?}");
            let entry = view(&engine).entry.as_ref().expect("a garment");
            assert_ne!(entry.verdict, mou_core::scene::entry::Verdict::No, "{kind}");
            undo(&mut engine);
            assert_eq!(held(&engine), before);
        } else {
            assert_eq!(said, None, "{kind} {curve:?}");
        }
        if kind != "nothing" {
            undo(&mut engine);
        }
    }
    println!("{offered} offered, {losing} losing");
    assert!(
        offered > 0 && losing > 0,
        "{offered} offered, {losing} losing"
    );
}

/// The chips of a centre: laid on the fold, sewn or left open, each after each of the things sewn to
/// the lines.
#[test]
fn a_centre_says_what_goes_with_its_seam() {
    let (mut taps, mut losing, mut wrong) = (0, 0, Vec::new());
    for name in ALL {
        let mut engine = load(name, 44);
        let base = held(&engine);
        let mut all = singles(&mut engine);
        all.push(("nothing", CurveId(0)));
        for &(a, ca) in &all {
            if a != "nothing" {
                put(&mut engine, a, ca, 2000);
            }
            let before = held(&engine);
            let centres: Vec<EdgeKey> = (view(&engine).pieces.iter())
                .flat_map(|p| p.edges.iter().map(|e| (p.id, e.curve)))
                .filter(|(_, curve)| curve.is_centre())
                .map(|(piece, curve)| EdgeKey { piece, curve })
                .collect();
            for edge in centres {
                let said = losses(&mut engine, edge.piece, edge.curve);
                for (kind, said) in [
                    (CentreKind::Fold, said.fold),
                    (CentreKind::Seam, said.seam),
                    (CentreKind::Open, said.open),
                ] {
                    let step = engine.history().step();
                    let edit = Edit::SetEdgeCentre {
                        edge,
                        kind: Some(kind),
                    };
                    let gesture = Some(GestureId(3000));
                    engine.submit(Command::Edit { edit, gesture });
                    settle(&mut engine);
                    let mut before = before.clone();
                    // The chip of the buttons goes off by the tap itself.
                    before.remove(&("buttons", edge.curve.0));
                    let is = lost(&before, &held(&engine));
                    taps += 1;
                    losing += u32::from(!is.is_empty());
                    let said = said.unwrap_or_default();
                    if said != is {
                        wrong.push(format!(
                            "{name}: {a}@{} then {kind:?} on {edge:?}: said {said:?}, is {is:?}",
                            ca.0
                        ));
                    }
                    if engine.history().step() != step {
                        undo(&mut engine);
                    }
                }
            }
            if a != "nothing" {
                undo(&mut engine);
            }
            assert_eq!(held(&engine), base);
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
    println!("{taps} taps, {losing} losing");
    assert!(taps > 2000 && losing > 80, "{taps} taps, {losing} losing");
}
